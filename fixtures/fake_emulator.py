#!/usr/bin/env python3
"""A fake emulator for test_tools.py, which starts it as a process.

It gives only the fields of the debug server's replies that run.py reads.
The comment at each reply names the emulator's code that it follows. Its
times, counts and pictures are made up.

It imports little, because every test starts it.
"""

import http.server
import json
import os
import pathlib
import socketserver
import struct
import sys
import threading
import time
import zlib

MS = 1_000_000
WAITS = ("wait_address", "wait_text", "wait_mode", "wait_frame", "wait_poll")
LOCKS = {"capslock": 0x40, "numlock": 0x20}
CODES = {0x3A: 0x40, 0x45: 0x20}


def toggled(event):
    """The lock bit that the event toggles (src/keyboard.rs)."""
    key, code = str(event.get("key", "")).lower(), event.get("scancode")
    if key in LOCKS:
        return LOCKS[key]
    if code in CODES and not event.get("extended"):
        return CODES[code] if event.get("action", "press") in ("press", "down") else 0
    return 0


def schedule(events, now_ns, faults):
    """When a batch's waits end and its input is delivered: from the next
    input point, each wait takes faults["waits"][label] ms (100 unless
    given), and one in faults["timeouts"] fails at its timeout_ms. The
    wait_met entries, the delivery's time, and the failure (time, error)
    or None. process_input and wait_over in src/debug/."""
    at, met = (now_ns // (10 * MS) + 1) * 10 * MS, []
    for number, event in enumerate(events):
        if event.get("type") not in WAITS:
            continue
        label = event.get("label")
        if label in faults.get("timeouts", ()):
            timeout = event.get("timeout_ms", 60000)
            error = f"wait_timeout: {event['type']} '{label}' (event {number}) not met within"
            return met, None, ((at // MS + timeout) * MS, f"{error} {timeout} ms", label)
        waited = faults.get("waits", {}).get(label, 100)
        entry = {"type": "wait_met", "event": event["type"], "label": label, "waited_ms": waited}
        at += waited * MS
        met.append({**entry, "emu_ns": at, "icount": at // 10})
    return met, at, None


def chunk(kind, body):
    crc = zlib.crc32(kind + body)
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", crc)


def png(width, height, raw, level=1, form=(8, 6, 0, 0, 0), split=False):
    """A PNG of rows that have their filter bytes already."""
    packed = zlib.compress(raw, level)
    parts = [packed[:5], packed[5:]] if split else [packed]
    header = chunk(b"IHDR", struct.pack(">II5B", width, height, *form))
    body = b"".join(chunk(b"IDAT", part) for part in parts)
    return b"\x89PNG\r\n\x1a\n" + header + body + chunk(b"IEND", b"")


class Fake(http.server.BaseHTTPRequestHandler):
    """The fake emulator's debug server. `faults` changes what it does."""

    faults, args = {}, []
    ns, icount, locks, reason = 750, 15, 0x60, "startup"
    breakpoints, inputs, stops, done = [], {}, 0, False
    operation, peak, exit_code = 0, 5, None
    # The waits' entries still to come, the journal, the failed inputs
    # {op: (time, error, label)}, and the wait of the last stop.
    coming, journal, failures, ended = [], [], {}, None
    # The journal's state_saved entries, and whether a state was loaded.
    saved, loaded = [], False

    @classmethod
    def reach(cls, ns):
        """Emulated time is `ns`: the entries up to it are in the journal."""
        cls.ns = ns
        due = sorted((e for e in cls.coming if e["emu_ns"] <= ns), key=lambda e: e["emu_ns"])
        cls.coming = [e for e in cls.coming if e["emu_ns"] > ns]
        for entry in due:
            cls.journal.append({"seq": len(cls.journal) + 1, **entry})

    def log_message(self, *args):
        pass

    def log_request(self, *args):
        if "requests" in Fake.faults:
            with open(Fake.faults["requests"], "a", encoding="utf-8") as file:
                file.write(f"{self.requestline}\n")

    def answer(self, value, status=200, kind="application/json"):
        data = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        fake, faults, path = Fake, Fake.faults, self.path
        if path.startswith("/api/control/wait"):
            if faults.get("exit_at") == fake.stops and fake.stops:
                os._exit(3)
            if fake.stops and faults.get("never_stops"):
                # finish_op in src/debug/server.rs, when its time is over.
                time.sleep(0.2)
                return self.answer({"error": "timed out waiting for the stop"}, 504)
            # stop_fields in src/debug/status.rs.
            eip, base = faults.get("eip", "00001000"), faults.get("base", "00400000")
            segments = {"segments": {"cs": {"base": base}}}
            registers = {"eip": eip, "system": segments}
            stop = {"paused": True, "reason": fake.reason, "registers": registers}
            if fake.reason == "wait":
                # flush_stop in src/debug/events.rs.
                stop["wait"] = fake.ended
            return self.answer(stop)
        if path.startswith("/api/journal?"):
            # journal_page in src/debug/server.rs, for after= and type=.
            query = dict(part.split("=", 1) for part in path.split("?", 1)[1].split("&"))
            if query["type"] == "state_saved":
                return self.answer({"next": len(fake.saved), "entries": fake.saved})
            assert query["type"] == "wait_met", path
            after = int(query["after"])
            entries = [e for e in fake.journal if e["seq"] > after]
            if faults.get("journal_gone"):
                return self.answer({"error": "the entries after it are gone"}, 410)
            return self.answer({"next": len(fake.journal), "entries": entries})
        if path in ("/api/status", "/api/status?reset_peak=true"):
            # DebugHub::status in src/debug/status.rs.
            renderer = "OpenGL"
            if faults.get("software_at") == fake.stops:
                renderer = "software"
            card = {"model": faults["card"]} if "card" in faults else None
            if faults.get("clear_takes_time") and fake.stops == 0:
                fake.ns += 1
            # Cmd::Status in src/debug/dispatch.rs sets the peak back to 0
            # when asked. Builds from before reset_peak did at every read,
            # and their audio_json in src/debug/status.rs had no
            # peak_reset.
            peak, old = fake.peak, faults.get("every_read")
            if old or path.endswith("reset_peak=true"):
                fake.peak = 0
            audio = {"peak": peak} if old else {"peak": peak, "peak_reset": "on_request"}
            flips = faults.get("flips_at", {}).get(str(fake.stops), faults.get("flips", 7))
            return self.answer(
                {
                    "audio": {} if faults.get("no_peak") else audio,
                    "paused": not faults.get("not_paused"),
                    "warnings": faults.get("status_warnings", []),
                    "icount": "5" if faults.get("bad_icount") else fake.icount + faults.get("icount", 0),
                    "deterministic": None if faults.get("live") else {"emulated_ms": fake.ns // MS},
                    "activity": {"emulated_ns": fake.ns, "flips": flips},
                    "video": {"toadforce": {"renderer": renderer}, "voodoo": card},
                    # The log's [DISPLAY] line (src/debug/status.rs).
                    "display": faults.get("display", "OpenGL 4.6 core, 1.0, Test GPU, Tester"),
                }
            )
        if path == "/api/screenshot":
            if faults.get("text_picture"):
                return self.answer({})
            # src/capture/png.rs: 8-bit RGBA.
            blue = faults.get("blue_at", {}).get(str(fake.stops), faults.get("blue", 3))
            if fake.loaded and "blue_after_load" in faults:
                blue = faults["blue_after_load"]
            row = bytes([0, 1, 2, blue, 255])
            return self.answer(png(1, 1, row, faults.get("level", 1)), kind="image/png")
        if path.startswith("/api/memory?addr=phys:417&"):
            # mem_get in src/debug/server.rs, with hex_bytes of trace.rs.
            byte = fake.locks | faults.get("locks_at_end", 0) * (fake.stops > 1)
            value = faults.get("lock_hex", f"{byte:02X}")
            return self.answer({"addr": "00417", "len": 1, "hex": value})
        if path.startswith("/api/memory?addr=lin:00401000&"):
            return self.answer({"addr": "01000", "len": 2, "hex": faults.get("code", "55 8B")})
        if path.startswith("/api/ops/"):
            # op_json in src/debug/server.rs.
            number = int(path.rsplit("/", 1)[1])
            at = fake.inputs[number]
            failed = fake.failures.get(number)
            if failed and failed[0] <= fake.ns:
                return self.answer({"op": number, "state": "failed", "error": failed[1]})
            if at is None or at > fake.ns or faults.get("undelivered"):
                return self.answer({"op": number, "state": "pending", "end": None})
            kind = faults.get("end", "input_delivered")
            at += faults.get("delivered", 0)
            return self.answer(
                {"op": number, "state": "done", "end": {"type": kind, "emu_ns": at}}
            )
        if path == "/api/breakpoints":
            # breakpoints_json in src/debug/status.rs. A spot's name can be
            # another than the address that was asked for.
            if faults.get("other_breakpoint"):
                return self.answer({"breakpoints": ["00500"], "once": []})
            return self.answer({"breakpoints": fake.breakpoints, "once": fake.breakpoints})
        return self.answer({"error": "not found"}, 404)

    def do_PUT(self):
        body = self.body()
        # write_memory in src/debug/dispatch.rs.
        if int(body["expect"], 16) != Fake.locks:
            return self.answer({"error": "the memory holds something else"}, 409)
        if not Fake.faults.get("locks_stay"):
            Fake.locks = int(body["hex"], 16)
        return self.answer({"ok": True})

    def do_DELETE(self):
        Fake.breakpoints = []
        self.answer({"breakpoints": [], "once": []})

    def do_POST(self):
        fake, faults, body = Fake, Fake.faults, self.body()
        if self.path == "/api/control/quit":
            # Cmd::Quit in src/debug/dispatch.rs. main() ends the process
            # once this connection is closed.
            if faults.get("bad_quit"):
                return self.answer([])
            Fake.exit_code = faults.get("exit_code", 0)
            return self.answer({"ok": True, "shutting_down": True})
        if self.path == "/api/breakpoints":
            fake.breakpoints = ["01000"]
            return self.answer({"breakpoints": ["01000"], "once": ["01000"]})
        if self.path.startswith("/api/state/"):
            return self.state(self.path.rsplit("/", 1)[1], body)
        Fake.operation += 1
        if self.path == "/api/input/batch?wait=false":
            # Cmd::Input in src/debug/dispatch.rs.
            events = body.get("events", ())
            met, at, failed = schedule(events, fake.ns, faults)
            fake.inputs[fake.operation] = at
            fake.coming += [{**entry, "cause": fake.operation} for entry in met]
            if failed:
                fake.failures[fake.operation] = failed
            # Each press of a lock key toggles its bit (src/keyboard.rs).
            for event in events:
                if faults.get("sticky_locks"):
                    Fake.locks |= toggled(event)
                else:
                    Fake.locks ^= toggled(event)
            held = not faults.get("not_held")
            return self.answer({"ok": True, "queued": 1, "held": held, "op": fake.operation})
        # Cmd::Resume in src/debug/dispatch.rs, which refuses a time that
        # has passed, and time_stop in src/debug/run.rs.
        planned = body["until_ms"] * MS
        if planned <= fake.ns:
            return self.answer({"error": "until_ms has passed"}, 400)
        if "until_wait" in body:
            return self.to_wait(body, planned)
        fake.stops += 1
        if faults.get("late_warning"):
            # config_warning in src/config_file.rs, for CONFIG -SET.
            print("[CONFIG] Warning: CONFIG -SET: it isn't a setting", flush=True)
        fake.reason = faults.get("reason", {}).get(str(fake.stops), "time")
        if fake.breakpoints and not faults.get("not_hit"):
            fake.reason, planned = "breakpoint", planned - 5 * MS
            if not faults.get("stays"):
                fake.breakpoints = []
        fake.reach(planned + faults.get("late", {}).get(str(fake.stops), 0))
        fake.icount = fake.ns // 10
        # pump_audio in src/audio.rs keeps the loudest until a status sets
        # it back to 0 (above). From 0, any value a test gives is taken, so that
        # it can be one that the emulator never gives.
        peaks = faults.get("peaks", [])
        peak = peaks[fake.stops - 1] if fake.stops <= len(peaks) else 0
        fake.peak = max(fake.peak, peak) if fake.peak else peak
        return self.answer({"ok": True, "paused": False, "op": fake.operation})

    def to_wait(self, body, planned):
        """Cmd::ResumeToWait in src/debug/dispatch.rs, and wait_ended and
        wait_stop_due in src/debug/wait.rs."""
        fake, faults, label = Fake, Fake.faults, body["until_wait"]
        failed = [f for f in fake.failures.values() if f[2] == label and f[0] > fake.ns]
        coming = [e for e in fake.coming if e["label"] == label]
        if faults.get("not_queued") or not (failed or coming):
            return self.answer({"error": f"until_wait: no wait labelled '{label}'"}, 400)
        fake.stops += 1
        late = faults.get("late", {}).get(str(fake.stops), 0)
        ended, met = (failed[0][0], False) if failed else (coming[0]["emu_ns"], True)
        at = (ended // MS + (body.get("after_ms", 0) if met else 0)) * MS
        if at > planned:
            fake.reason = "time"
            fake.reach(planned + late)
        else:
            fake.reason = faults.get("wait_reason", "wait")
            fake.ended = {"label": label, "met": met, "ended_ns": ended}
            fake.ended["after_ms"] = body.get("after_ms", 0)
            fake.reach(max(at, ended) + late)
        fake.icount = fake.ns // 10
        return self.answer({"ok": True, "paused": False, "op": fake.operation})

    def state(self, action, body):
        """save_state and load_state in src/debug/dispatch.rs. The state
        file holds the machine's time, count and lock byte; a save writes
        an overlay's copy beside it (a.C.overlay)."""
        fake, faults = Fake, Fake.faults
        if "bodies" in faults:
            with open(faults["bodies"], "a", encoding="utf-8") as file:
                file.write(json.dumps({"action": action, **body}) + "\n")
        state = pathlib.Path(body["path"])
        if action == "save":
            if faults.get("save_fails"):
                return self.answer({"error": "the save failed"}, 400)
            saved = {"ns": fake.ns, "icount": fake.icount, "locks": fake.locks}
            state.write_text(json.dumps(saved), encoding="utf-8")
            (state.parent / f"{state.stem}.C.overlay").mkdir()
            if faults.get("save_504"):
                # Cmd::SaveState's journal entry, after the request's 504.
                request = self.headers.get("X-Request-Id")
                fake.saved.append({"seq": 1, "type": "state_saved", "request_id": request})
                return self.answer({"error": "timed out, the save may still finish"}, 504)
            return self.answer({"saved": str(state), "header": {}})
        if faults.get("load_refused"):
            return self.answer({"error": "drive C: a file changed"}, 400)
        saved = json.loads(state.read_text(encoding="utf-8"))
        fake.ns, fake.icount, fake.loaded = saved["ns"], saved["icount"], True
        fake.locks = saved["locks"]
        fake.ns += faults.get("load_moves", 0)
        # reset_after_load in src/debug/state.rs: what a strict load
        # cleared.
        cleared = {"breakpoints": 0, "watchpoints": 0, "overrides": 0, "break_on": []}
        cleared |= {"run_to": False, "step": False, "pause_waits": 0, "run": False}
        cleared |= {"input": 0, "held_keys": 0, "until_ms": False, "until_wait": False}
        cleared |= faults.get("cleared", {})
        reply = {"loaded": str(state), "header": {}, "debugger_reset": cleared}
        if faults.get("unchecked"):
            reply["unchecked"] = ["drive C: wasn't checked"]
        return self.answer(reply)

    def body(self):
        return json.loads(self.rfile.read(int(self.headers["Content-Length"])))


def main(faults, args):
    """Start as the emulator does, and say where the server listens."""
    # A test that is stopped can't leave this process behind.
    end = threading.Timer(60, os._exit, (4,))
    end.daemon = True
    end.start()
    Fake.faults = json.loads(faults)
    Fake.reason = Fake.faults.get("reason", {}).get("0", "startup")
    Fake.args = args
    if "run_file" in Fake.faults:
        pathlib.Path(Fake.faults["run_file"]).write_text("changed by the run", encoding="utf-8")
    # HTTPServer would look up this host's name first, which is slow.
    server = socketserver.TCPServer(("127.0.0.1", 0), Fake)
    if Fake.faults.get("warning"):
        print("[CONFIG] Warning: line 1: drive D: it isn't there", flush=True)
    # DebugHub::start in src/debug/mod.rs.
    port = server.server_address[1]
    print(f"[DEBUG] Debug server listening on http://127.0.0.1:{port}/", flush=True)
    # A quit ends the process only after handle_request has closed the
    # connection with its reply, as the emulator's shutdown waits for the
    # requests in flight (DebugHub::shutdown in src/debug/events.rs). On
    # Windows, a process that ends with a connection open resets it, and
    # the client loses the part of the reply that it hasn't read yet.
    while Fake.exit_code is None:
        server.handle_request()
    os._exit(Fake.exit_code)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
