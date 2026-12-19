"""Play a plan with fixtures/run.py, and keep the mixed sound it makes.

    python fixtures/sound_capture.py PLAN --setup NAME --exe FILE \
        --work DIR --name NAME [--arg KEY=PATH]... [--limit SECONDS]
    python fixtures/sound_capture.py --compare RUN_A RUN_B

The first form plays PLAN as run.py does, with the same arguments. At the
startup pause, before the machine runs, it opens /ws/audio, which gives
the sound the mixer makes as the emulator hands it to the output device
(44.1 kHz, 16-bit stereo), and keeps every block in sound.raw, which goes
in the run's folder once the emulator has quit. After a complete run it
writes sound.json there:

  "frames"           the frames received
  "mixed"            the frames the machine mixed from the startup pause
                     to the last stop (audio.frames of /api/status at
                     both), which "frames" has to equal: a block that
                     the server dropped, or that the mixer let go
                     because nobody took it, makes them differ
  "first_frame"      the mixer's frame count at the startup pause
  "hash"             the XXH3-128 of all of it
  "seconds"          the XXH3-128 of each second (44100 frames) from the
                     startup pause, the last one shorter
  "peak"             the loudest sample, 0 to 32768

The second form compares the sound.json of two runs, after compare.py has
compared the runs themselves, and names the first second that differs.
Exit codes are run.py's, 22 when the frame counts don't match, and for
--compare 0 when the sound is the same, 22 when it differs and 20 when a
run has no sound.json that can be read.

It doesn't take run.py's --state-at: the sound it keeps starts at the
startup pause, and a run from a state starts with the mixer's count of
the run that saved it.

sound.raw is the program's sound: don't commit or publish it.
"""

import argparse
import base64
import json
import os
import pathlib
import socket
import struct
import sys
import threading

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import run as runner  # noqa: E402  fixtures/run.py

RATE = 44100
FRAME = 4  # bytes: two 16-bit samples


class Listener(threading.Thread):
    """Reads /ws/audio's messages into a file until the server closes."""

    def __init__(self, address, path):
        super().__init__(daemon=True)
        host, port = address.split(":")
        self.sock = socket.create_connection((host, int(port)), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(
            (
                f"GET /ws/audio HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\n"
                f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n"
                "Sec-WebSocket-Version: 13\r\n\r\n"
            ).encode()
        )
        self.buffer = b""
        while b"\r\n\r\n" not in self.buffer:
            self.buffer += self.recv()
        head, self.buffer = self.buffer.split(b"\r\n\r\n", 1)
        upgraded = head.startswith(b"HTTP/1.1 101")
        runner.need(upgraded, f"/ws/audio: {head[:100]!r}", runner.Incomplete)
        # The format comes first, once the server has subscribed this
        # socket: from then on no block is missed.
        opcode, header = self.message()
        runner.need(opcode == 1, "/ws/audio sent no format first", runner.Incomplete)
        header = json.loads(header)
        want = {"sample_rate": RATE, "channels": 2, "format": "s16le"}
        same = all(header.get(k) == v for k, v in want.items())
        runner.need(same, f"/ws/audio: {header}", runner.Incomplete)
        self.out = open(path, "xb")
        self.error = None
        self.sock.settimeout(None)

    def recv(self):
        data = self.sock.recv(1 << 16)
        if not data:
            raise EOFError
        return data

    def take(self, n):
        while len(self.buffer) < n:
            self.buffer += self.recv()
        data, self.buffer = self.buffer[:n], self.buffer[n:]
        return data

    def message(self):
        """The next whole message's opcode and payload."""
        opcode, payload = None, b""
        while True:
            first, second = self.take(2)
            if opcode is None:
                opcode = first & 0x0F
            size = second & 0x7F
            if size == 126:
                size = struct.unpack(">H", self.take(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.take(8))[0]
            mask = self.take(4) if second & 0x80 else None
            data = self.take(size)
            if mask:
                data = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
            payload += data
            if first & 0x80:
                return opcode, payload

    def run(self):
        try:
            while True:
                opcode, payload = self.message()
                if opcode == 8:
                    return
                if opcode == 2:
                    self.out.write(payload)
        except (EOFError, OSError):
            pass
        except Exception as error:  # Reported after the run.
            self.error = repr(error)
        finally:
            self.out.close()


def frames_now(server):
    frames = runner.at_path(server.ask("GET", "/api/status"), "audio.frames")
    runner.need(type(frames) is int, "/api/status has no audio.frames", runner.Incomplete)
    return frames


def summary(path, first, mixed):
    data = path.read_bytes()
    seconds, peak = [], 0
    step = RATE * FRAME
    for at in range(0, len(data), step):
        part = data[at : at + step]
        hash = runner.new_hash()
        hash.update(part)
        seconds.append(hash.hexdigest())
        samples = struct.unpack(f"<{len(part) // 2}h", part[: len(part) // 2 * 2])
        peak = max([peak, *(abs(s) for s in samples)])
    whole = runner.new_hash()
    whole.update(data)
    return {
        "driver": runner.hash_file(pathlib.Path(__file__)),
        "frames": len(data) // FRAME,
        "mixed": mixed,
        "first_frame": first,
        "hash": whole.hexdigest(),
        "seconds": seconds,
        "peak": peak,
    }


def play(argv):
    if any(arg == "--state-at" or arg.startswith("--state-at=") for arg in argv):
        print("refused: a run from a cached state has no sound from power-on", file=sys.stderr)
        return 20
    options = runner.Arguments(add_help=False, allow_abbrev=False)
    options.add_argument("--work", type=pathlib.Path, required=True)
    options.add_argument("--name", required=True)
    known, _ = options.parse_known_args(argv)
    # Beside the run's folder, which run.py renames once the emulator has
    # quit, maybe before the last block is written.
    raw = known.work.resolve() / f"{known.name}.sound.raw"
    state = {}
    original = runner.play

    def play_and_listen(server, *args, **kwargs):
        start = server.wait("")
        paused = start.get("reason") == "startup"
        runner.need(paused, "there was no startup pause", runner.Incomplete)
        state["first"] = frames_now(server)
        state["listener"] = Listener(server.address, raw)
        state["listener"].start()
        original(server, *args, **kwargs)
        state["last"] = frames_now(server)

    runner.play = play_and_listen
    code = runner.main(argv)
    listener = state.get("listener")
    if listener is not None:
        listener.join(60)
    target = known.work.resolve() / known.name
    # Into the run's folder, a failed run's too, so that none is left
    # beside it to stop the next run of that name from opening its own.
    if listener is not None and not listener.is_alive() and raw.exists() and target.is_dir():
        os.replace(raw, target / "sound.raw")
    if code != 0:
        return code
    if listener is None or listener.is_alive() or listener.error:
        why = "still running" if listener and listener.is_alive() else listener and listener.error
        print(f"incomplete: the sound wasn't kept whole: {why}", file=sys.stderr)
        return 21
    result = summary(target / "sound.raw", state["first"], state["last"] - state["first"])
    runner.write_json(target / "sound.json", result)
    print(json.dumps({k: v for k, v in result.items() if k != "seconds"}, indent=1))
    if result["frames"] != result["mixed"]:
        print("the frames received aren't those mixed", file=sys.stderr)
        return 22
    return 0


def compare(first, second):
    keys = ("first_frame", "frames", "mixed", "hash", "peak", "seconds")
    try:
        a, b = (json.loads((run / "sound.json").read_text("utf-8")) for run in (first, second))
        missing = [k for k in keys for s in (a, b) if not isinstance(s, dict) or k not in s]
        if missing:
            raise ValueError(f"sound.json has no {missing[0]}")
    except (OSError, ValueError) as error:
        print(f"not comparable: {error}", file=sys.stderr)
        return 20
    same = True
    for key in ("first_frame", "frames", "mixed", "hash", "peak"):
        if a[key] != b[key]:
            print(f"{key}: {a[key]!r} != {b[key]!r}")
            same = False
    for n, (x, y) in enumerate(zip(a["seconds"], b["seconds"])):
        if x != y:
            print(f"the first second that differs: {n}")
            break
    print(f"the same: {a['frames']} frames, {a['hash']}" if same else "different")
    return 0 if same else 22


def main():
    if sys.argv[1:2] == ["--compare"]:
        raw = argparse.RawDescriptionHelpFormatter
        parser = argparse.ArgumentParser(description=__doc__, formatter_class=raw)
        parser.add_argument("--compare", nargs=2, type=pathlib.Path, metavar="RUN", required=True)
        return compare(*parser.parse_args().compare)
    if sys.argv[1:2] in (["-h"], ["--help"]):
        print(__doc__)
        return 0
    return play(sys.argv[1:])


if __name__ == "__main__":
    sys.exit(main())
