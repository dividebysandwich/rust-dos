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
            return self.answer({"paused": True, "reason": fake.reason, "registers": registers})
        if path == "/api/status":
            # DebugHub::status in src/debug/status.rs.
            renderer = "OpenGL"
            if faults.get("software_at") == fake.stops:
                renderer = "software"
            card = {"model": faults["card"]} if "card" in faults else None
            if faults.get("clear_takes_time") and fake.stops == 0:
                fake.ns += 1
            # Cmd::Status in src/debug/dispatch.rs sets the peak back to 0.
            peak, fake.peak = fake.peak, 0
            return self.answer(
                {
                    "audio": {} if faults.get("no_peak") else {"peak": peak},
                    "paused": not faults.get("not_paused"),
                    "icount": fake.icount + faults.get("icount", 0),
                    "deterministic": None if faults.get("live") else {"emulated_ms": fake.ns // MS},
                    "activity": {"emulated_ns": fake.ns, "flips": faults.get("flips", 7)},
                    "video": {"toadforce": {"renderer": renderer}, "voodoo": card},
                }
            )
        if path == "/api/screenshot":
            if faults.get("text_picture"):
                return self.answer({})
            # src/capture/png.rs: 8-bit RGBA.
            row = bytes([0, 1, 2, faults.get("blue", 3), 255])
            return self.answer(png(1, 1, row, faults.get("level", 1)), kind="image/png")
        if path.startswith("/api/memory?addr=phys:417&"):
            # mem_get in src/debug/server.rs, with hex_bytes of trace.rs.
            byte = fake.locks | faults.get("locks_at_end", 0) * (fake.stops > 1)
            return self.answer({"addr": "00417", "len": 1, "hex": f"{byte:02X}"})
        if path.startswith("/api/memory?addr=lin:00401000&"):
            return self.answer({"addr": "01000", "len": 2, "hex": faults.get("code", "55 8B")})
        if path.startswith("/api/ops/"):
            # op_json in src/debug/server.rs.
            number = int(path.rsplit("/", 1)[1])
            at = fake.inputs[number]
            if at is None or faults.get("undelivered"):
                return self.answer({"op": number, "state": "pending", "end": None})
            kind = faults.get("end", "input_delivered")
            at += faults.get("delivered", 0)
            return self.answer(
                {"op": number, "state": "done", "end": {"type": kind, "emu_ns": at}}
            )
        if path == "/api/breakpoints":
            # breakpoints_json in src/debug/status.rs. A spot's name can be
            # another than the address that was asked for.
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
            Fake.exit_code = faults.get("exit_code", 0)
            return self.answer({"ok": True, "shutting_down": True})
        if self.path == "/api/breakpoints":
            fake.breakpoints = ["01000"]
            return self.answer({"breakpoints": ["01000"], "once": ["01000"]})
        Fake.operation += 1
        if self.path == "/api/input/batch?wait=false":
            # Cmd::Input in src/debug/dispatch.rs.
            fake.inputs[fake.operation] = None
            # Each press of a lock key toggles its bit (src/keyboard.rs).
            for event in body.get("events", ()):
                key = str(event.get("key", "")).lower()
                Fake.locks ^= {"capslock": 0x40, "numlock": 0x20}.get(key, 0)
            held = not faults.get("not_held")
            return self.answer({"ok": True, "queued": 1, "held": held, "op": fake.operation})
        # Cmd::Resume in src/debug/dispatch.rs, which refuses a time that
        # has passed, and time_stop in src/debug/run.rs.
        planned = body["until_ms"] * MS
        if planned <= fake.ns:
            return self.answer({"error": "until_ms has passed"}, 400)
        fake.stops += 1
        if faults.get("late_warning"):
            # config_warning in src/config_file.rs, for CONFIG -SET.
            print("[CONFIG] Warning: CONFIG -SET: it isn't a setting", flush=True)
        fake.reason = faults.get("reason", {}).get(str(fake.stops), "time")
        if fake.breakpoints and not faults.get("not_hit"):
            fake.reason, planned = "breakpoint", planned - 5 * MS
            if not faults.get("stays"):
                fake.breakpoints = []
        for number, at in fake.inputs.items():
            # process_input in src/debug/input.rs: at the next 10 ms.
            fake.inputs[number] = at or (fake.ns // (10 * MS) + 1) * 10 * MS
        fake.ns = planned + faults.get("late", {}).get(str(fake.stops), 0)
        fake.icount = fake.ns // 10
        # pump_audio in src/audio.rs keeps the loudest until a status sets
        # it back to 0. From 0, any value a test gives is taken, so that
        # it can be one that the emulator never gives.
        peak = faults.get("peaks", [0, 0, 0])[fake.stops - 1]
        fake.peak = max(fake.peak, peak) if fake.peak else peak
        return self.answer({"ok": True, "paused": False, "op": fake.operation})

    def body(self):
        return json.loads(self.rfile.read(int(self.headers["Content-Length"])))


def main(faults, args):
    """Start as the emulator does, and say where the server listens."""
    # A test that is stopped can't leave this process behind.
    end = threading.Timer(60, os._exit, (4,))
    end.daemon = True
    end.start()
    Fake.faults = json.loads(faults)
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
