#!/usr/bin/env python3
"""Offline tests of run.py and compare.py:

    python fixtures/test_tools.py

They need the xxhash package, and no emulator or game. A fake emulator, a
process of this file, gives the replies. They have only the fields that the
tools read. The comment at each one names the emulator's code that it
follows. tests/program/fixture_runner_tests.rs runs the tools with the real
emulator. Nothing here is a result of a real run.
"""

import contextlib
import http.server
import importlib.util
import io
import json
import os
import pathlib
import re
import socketserver
import struct
import subprocess
import sys
import tempfile
import time
import unittest
import zlib
from unittest import mock

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
MS = 1_000_000


def load(name):
    """A tool of this folder, which needn't be on the import path."""
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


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
    operation = 0

    def log_message(self, *args):
        pass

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
            return self.answer(
                {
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
            # Cmd::Quit in src/debug/dispatch.rs.
            self.answer({"ok": True, "shutting_down": True})
            os._exit(faults.get("exit_code", 0))
        if self.path == "/api/breakpoints":
            fake.breakpoints = ["01000"]
            return self.answer({"breakpoints": ["01000"], "once": ["01000"]})
        Fake.operation += 1
        if self.path == "/api/input/batch?wait=false":
            # Cmd::Input in src/debug/dispatch.rs.
            fake.inputs[fake.operation] = None
            held = not faults.get("not_held")
            return self.answer({"ok": True, "queued": 1, "held": held, "op": fake.operation})
        # Cmd::Resume in src/debug/dispatch.rs, which refuses a time that
        # has passed, and time_stop in src/debug/run.rs.
        planned = body["until_ms"] * MS
        if planned <= fake.ns:
            return self.answer({"error": "until_ms has passed"}, 400)
        fake.stops += 1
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
        return self.answer({"ok": True, "paused": False, "op": fake.operation})

    def body(self):
        return json.loads(self.rfile.read(int(self.headers["Content-Length"])))


def fake_main(faults, args):
    """Start as the emulator does, and say where the server listens."""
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
    server.serve_forever()


CONFIG = """# Ours.
[emulator]
keyboard_layout=us
machine=svga_toadforce

[autoexec]
CLS
C:
GAME.EXE
"""


class Tools(unittest.TestCase):
    """A scene in a temporary folder, for the fake emulator."""

    def setUp(self):
        self.run, self.compare = load("run"), load("compare")
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = pathlib.Path(temporary.name).resolve()
        for name in ("scene", "game", "work"):
            (self.root / name).mkdir()
        (self.root / "game" / "GAME.EXE").write_bytes(b"game")
        (self.root / "game" / "OTHER.DAT").write_bytes(b"other")
        (self.root / "disc.iso").write_bytes(b"disc")
        for name in ("main", "branch"):
            (self.root / name).mkdir()
            (self.root / name / "rust-dos").write_bytes(name.encode())
        self.conf = CONFIG
        self.env = {"APPDATA": str(self.root / "user"), "XDG_CONFIG_HOME": str(self.root / "user")}
        self.plan = {
            "cycles": 1000,
            "start_time": "1999-06-01 12:00:00",
            "drives": {"C": {"arg": "game", "how": "overlay"}},
            "setups": {
                "gl": {
                    "window": "hidden",
                    "toadforce_gl": True,
                    "renderer": ["video.toadforce.renderer", "OpenGL"],
                }
            },
            "answers": {"/api/status": ["activity.flips"]},
            "stops": [
                {"ms": 1000, "shot": "first"},
                {"ms": 2000, "input": [{"type": "key", "key": "enter"}]},
                {"ms": 3000, "shot": "last"},
            ],
        }
        game = self.run.hash_file(self.root / "game" / "GAME.EXE")
        self.files = {"args": {"game": {"GAME.EXE": game, "OPENGL32.DLL": None}}}
        self.arguments = {"game": self.root / "game"}

    def play(self, name="a", exe="main", extra=(), **faults):
        """Run the plan. Returns the exit code and what it printed."""
        scene = self.root / "scene"
        (scene / "gl.conf").write_text(self.conf, encoding="utf-8")
        (scene / "plan.json").write_text(json.dumps(self.plan), encoding="utf-8")
        (scene / "files.json").write_text(json.dumps(self.files), encoding="utf-8")
        spawn = self.run.spawn

        def fake_spawn(command, env, run):
            self.command, self.child_env = command, env
            me = [sys.executable, "-B", str(HERE / "test_tools.py"), "--fake", json.dumps(faults)]
            self.child = spawn([*me, *command], env, run)
            return self.child

        args = [str(scene / "plan.json"), "--setup", "gl", "--name", name]
        args += ["--exe", str(self.root / exe / "rust-dos"), "--work", str(self.root / "work")]
        for key, path in self.arguments.items():
            args += ["--arg", f"{key}={path}"]
        self.command = None
        fake = mock.patch.object(self.run, "spawn", fake_spawn)
        with fake, mock.patch.dict(os.environ, self.env):
            return self.call(self.run, [*args, *extra])

    def call(self, tool, args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            try:
                code = tool.main(args)
            except SystemExit as stop:
                code = stop.code
        return code, out.getvalue()

    def result(self, name="a"):
        return json.loads((self.root / "work" / name / "result.json").read_text("utf-8"))

    def refused(self, why, **keys):
        """The run is refused before it starts, and leaves nothing."""
        code, text = self.play(**keys)
        self.assertEqual(code, 20, text)
        self.assertIn(why, text)
        self.assertIsNone(self.command, "the emulator started")
        self.assertEqual(os.listdir(self.root / "work"), [])

    def incomplete(self, why, **faults):
        code, text = self.play(**faults)
        self.assertEqual(code, 21, text)
        self.assertIn(why, text)
        self.assertEqual(self.result()["status"], "incomplete")
        self.assertFalse((self.root / "work" / "a" / "finished.json").exists())
        self.assertIsNotNone(self.child.poll(), "the emulator still runs")

    def complete(self, name="a", **keys):
        code, text = self.play(name, **keys)
        self.assertEqual(code, 0, text)
        return self.result(name)

    def compared(self, *extra):
        runs = [str(self.root / "work" / name) for name in ("a", "b")]
        return self.call(self.compare, [*runs, *extra])


class Run(Tools):
    def test_a_complete_run_saves_its_records(self):
        result = self.complete()
        self.assertEqual(result["status"], "complete")
        self.assertIs(result["deterministic"], True)
        self.assertEqual(result["captures"], "samples")
        self.assertEqual(result["other_files"], "files not hashed")
        self.assertEqual([s["ns"] for s in result["stops"]], [s * MS for s in (1000, 2000, 3000)])
        self.assertEqual([s["planned_ms"] for s in result["stops"]], [1000, 2000, 3000])
        self.assertEqual([s["icount"] for s in result["stops"]], [10**8, 2 * 10**8, 3 * 10**8])
        self.assertEqual(result["inputs"][0]["sent_ns"], 2000 * MS)
        self.assertEqual(result["inputs"][0]["delivered_ns"], 2010 * MS)
        for name in ("manifest.json", "first.png", "last.png", "answers-001.json", "output.txt"):
            self.assertTrue((self.root / "work" / "a" / name).is_file(), name)
        self.assertEqual(sorted(os.listdir(self.root / "work")), ["a"])

    def test_the_time_of_the_lock_clear_is_saved(self):
        self.assertEqual(self.complete()["same"]["locks_cleared_ns"], 750)

    def test_the_lock_clear_takes_no_emulated_time(self):
        self.incomplete("emulated time passed", clear_takes_time=True)

    def test_locks_that_stay_on_stop_the_run(self):
        self.incomplete("the locks are still on", locks_stay=True)

    def test_locks_on_at_the_end_stop_the_run(self):
        self.incomplete("is on at the end", locks_at_end=0x20)

    def test_a_run_needs_the_startup_pause(self):
        def started(server, plan, *rest):
            with mock.patch.object(server, "wait", return_value={"reason": "request"}):
                return play(server, plan, *rest)

        play = self.run.play
        with mock.patch.object(self.run, "play", started):
            self.incomplete("there was no startup pause")

    def test_a_live_run_is_refused(self):
        for cycles in ("auto", "max", True, 0):
            with self.subTest(cycles=cycles):
                self.plan["cycles"] = cycles
                self.refused("doesn't do live runs")

    def test_a_run_that_is_not_deterministic_stops(self):
        self.incomplete("isn't deterministic", live=True)

    def test_a_machine_that_runs_on_stops_the_run(self):
        self.incomplete("isn't paused", not_paused=True)

    def test_a_late_stop_within_the_limit_passes_and_is_saved(self):
        late = {"1": 2_546_783, "2": self.run.LATE_MS * MS}
        result = self.complete(late=late)
        self.assertEqual(
            [s["ns"] for s in result["stops"]],
            [1_002_546_783, (2000 + self.run.LATE_MS) * MS, 3000 * MS],
        )
        # Its input is sent at the late time.
        self.assertEqual(result["inputs"][0]["sent_ns"], (2000 + self.run.LATE_MS) * MS)

    def test_a_stop_past_the_limit_stops_the_run(self):
        self.incomplete("ms late", late={"2": self.run.LATE_MS * MS + 1})

    def test_an_early_stop_stops_the_run(self):
        self.incomplete("was early", late={"2": -1})

    def test_a_stop_for_another_reason_stops_the_run(self):
        self.incomplete("stopped for 'request'", reason={"2": "request"})

    def test_a_stop_that_has_passed_is_not_asked_for(self):
        self.plan["stops"][1]["ms"] = 1100
        self.incomplete("had already passed", late={"1": 150 * MS})

    def test_the_renderer_is_checked_at_every_stop(self):
        for stop in (1, 2, 3):
            with self.subTest(stop=stop):
                self.incomplete("'software', not 'OpenGL'", software_at=stop)
                os.rename(self.root / "work" / "a", self.root / f"old-{stop}")

    def test_input_that_is_not_held_stops_the_run(self):
        self.incomplete("wasn't held", not_held=True)

    def test_input_that_is_not_delivered_stops_the_run(self):
        self.incomplete("wasn't delivered", undelivered=True)

    def test_input_that_ends_otherwise_stops_the_run(self):
        self.incomplete("isn't its delivery", end="input_cleared")

    def test_a_reply_of_another_type_stops_the_run(self):
        self.incomplete("/api/screenshot: 200", text_picture=True)

    def test_a_warning_about_the_configuration_stops_the_run(self):
        self.incomplete("the emulator warns", warning=True)

    def test_an_emulator_that_ends_early_stops_the_run(self):
        self.incomplete("", exit_at=2)

    def test_an_emulator_that_fails_as_it_quits_stops_the_run(self):
        self.incomplete("didn't quit when asked", exit_code=1)

    def test_the_run_has_a_time_limit(self):
        code, text = self.play(extra=("--limit", "2"), never_stops=True)
        self.assertEqual(code, 21, text)
        self.assertIn("longer than --limit", text)
        self.assertIsNotNone(self.child.poll(), "the emulator still runs")

    def test_an_unexpected_error_ends_the_emulator_and_the_run(self):
        with mock.patch.object(self.run, "clear_locks", side_effect=ValueError("odd")):
            self.incomplete("ValueError: odd")

    def test_only_its_own_emulator_is_stopped(self):
        other = subprocess.Popen(
            [sys.executable, "-c", "import time; time.sleep(60)"], stdin=subprocess.DEVNULL
        )
        try:
            self.incomplete("longer than --limit", extra=("--limit", "2"), never_stops=True)
            self.assertIsNone(other.poll())
        finally:
            other.kill()
            other.wait()

    def test_a_changed_input_stops_the_run(self):
        for name in ("GAME.EXE", "OPENGL32.DLL"):
            with self.subTest(name=name):
                self.incomplete("an input changed", run_file=str(self.root / "game" / name))
                os.rename(self.root / "work" / "a", self.root / f"old-{name}")
                (self.root / "game" / "GAME.EXE").write_bytes(b"game")

    def test_another_changed_file_stops_the_run(self):
        self.incomplete("name, size or time", run_file=str(self.root / "game" / "OTHER.DAT"))

    def test_a_changed_tool_stops_the_run(self):
        for path in (self.root / "scene" / "plan.json", self.root / "main" / "rust-dos"):
            with self.subTest(path=path):
                self.incomplete("changed during the run", run_file=str(path))
                os.rename(self.root / "work" / "a", self.root / f"old-{path.name}")
                (self.root / "main" / "rust-dos").write_bytes(b"main")

    def test_the_command_and_the_environment(self):
        self.env |= {"RUST_DOS_CORE": "dynamic", "sdl_audio_driver": "dummy"}
        self.env |= {"RUST_DOS_RUN_LOCK_HELD": "held", "RUST_DOS_RUN_LOCK_DIR": "lock"}
        result = self.complete()
        run = self.root / "work" / "run"
        self.assertEqual(self.command[0], str(self.root / "main" / "rust-dos"))
        self.assertEqual(
            self.command[1:],
            ["--config", str(run / "run.conf"), "--log", str(run / "emulator.log")]
            + ["--debug-server", "127.0.0.1:0", "--deterministic", "--cycles", "1000"]
            + ["--start-time", "1999-06-01 12:00:00", "--hidden"]
            + ["--exit-with-parent", str(os.getpid())],
        )
        upper = {key.upper(): value for key, value in self.child_env.items()}
        self.assertNotIn("RUST_DOS_CORE", upper)
        self.assertNotIn("SDL_AUDIO_DRIVER", upper)
        self.assertEqual(upper["RUST_DOS_RUN_LOCK_HELD"], "held")
        self.assertEqual(upper["RUST_DOS_RUN_LOCK_DIR"], "lock")
        self.assertEqual(upper["RUST_DOS_TOADFORCE_GL_DETERMINISTIC"], "1")
        added = {"RUST_DOS_TOADFORCE_GL_DETERMINISTIC": "1"}
        self.assertEqual(result["same"]["environment"], added)

    def test_a_run_with_no_window(self):
        self.plan["setups"]["gl"] |= {"window": "none", "toadforce_gl": False}
        added = self.complete()["same"]["environment"]
        self.assertEqual(added, {"SDL_VIDEO_DRIVER": "dummy"})
        self.assertNotIn("--hidden", self.command)
        self.assertNotIn("RUST_DOS_TOADFORCE_GL_DETERMINISTIC", self.child_env)

    def test_the_configuration_that_the_run_uses(self):
        self.plan["drives"]["D"] = {
            "arg": "disc",
            "how": "read-only",
            "options": "cdrom -label GAME",
        }
        self.arguments["disc"] = self.root / "disc.iso"
        self.files["args"]["disc"] = {".": self.run.hash_file(self.root / "disc.iso")}
        self.complete()
        run = self.root / "work" / "run"
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        before, after = text.split("[autoexec]\n")
        self.assertEqual(before.split("[drives]\n")[0], CONFIG.split("[autoexec]\n")[0])
        self.assertEqual(after, CONFIG.split("[autoexec]\n")[1])
        self.assertEqual(
            before.split("[drives]\n")[1].splitlines(),
            [
                f'C="{self.root / "game"}" -overlay "{run / "overlay-C"}"',
                f'D="{self.root / "disc.iso"}" cdrom -label GAME',
                "[shell]",
                "save_history=false",
                "[emulator]",
                f'capture_dir="{run / "capture"}"',
                "[sound]",
                f'mt32roms="{run / "no-roms"}"',
                f'sc55roms="{run / "no-roms"}"',
                f'awe32rom="{run / "no-roms"}"',
            ],
        )

    def test_a_copied_drive_and_a_read_only_folder(self):
        self.plan["drives"] = {
            "C": {"arg": "game", "how": "copy"},
            "D": {"arg": "game", "how": "read-only"},
        }
        self.complete()
        run, saved = self.root / "work" / "run", self.root / "work" / "a"
        text = (saved / "run.conf").read_text("utf-8")
        self.assertIn(f'C="{run / "copy-C"}"\nD="{self.root / "game"}" -ro\n', text)
        copy, original = saved / "copy-C" / "GAME.EXE", self.root / "game" / "GAME.EXE"
        self.assertEqual(copy.read_bytes(), b"game")
        self.assertEqual(copy.stat().st_mtime_ns, original.stat().st_mtime_ns)

    def test_disk_images_that_a_run_could_write_to_are_refused(self):
        (self.root / "disk.img").write_bytes(b"disk")
        self.arguments["disc"] = self.root / "disk.img"
        self.files["args"]["disc"] = {".": self.run.hash_file(self.root / "disk.img")}
        for how, options in (("read-only", ""), ("read-only", "cdrom"), ("overlay", "")):
            with self.subTest(how=how, options=options):
                self.plan["drives"]["D"] = {"arg": "disc", "how": how, "options": options}
                self.refused("drive D: ")

    def test_drive_options_that_can_write_to_the_original_are_refused(self):
        for options in ("-inplace", "-boot", "hdd", "cdrom -inplace"):
            with self.subTest(options=options):
                self.plan["drives"]["C"]["options"] = options
                self.refused("options aren't supported")

    def test_a_rom_argument_replaces_the_empty_folder(self):
        (self.root / "roms").mkdir()
        (self.root / "roms" / "AWE32.RAW").write_bytes(b"rom")
        self.arguments["awe32rom"] = self.root / "roms"
        rom = self.run.hash_file(self.root / "roms" / "AWE32.RAW")
        self.files["args"]["awe32rom"] = {"AWE32.RAW": rom}
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        self.assertIn(f'awe32rom="{self.root / "roms"}"\n', text)

    def test_a_configuration_that_is_not_portable_is_refused(self):
        for old, new, why in (
            ("machine=", "screenshots=C:/pictures\nmachine=", "host path"),
            ("machine=", "screenshots=pictures\\new\nmachine=", "host path"),
            ("machine=", "screenshots=~\nmachine=", "host path"),
            ("[autoexec]", "[drives]\nD=disc\n[autoexec]", "has [drives]"),
            ("[autoexec]", "[ DRIVES ]\nD=disc\n[autoexec]", "has [drives]"),
            ("keyboard_layout=us\n", "", "keyboard_layout isn't set"),
            ("keyboard_layout=us", "keyboard_layout=us\nkeyboard_layout=Auto", "is auto"),
            ("[emulator]\nkey", "[shell]\nkey", "keyboard_layout isn't set"),
            ("CLS\n", "", "doesn't start with CLS"),
            ("CLS\n", "SET A=B\nCLS\n", "doesn't start with CLS"),
            ("GAME.EXE", "@mount d .", "has MOUNT"),
            ("GAME.EXE", "IMGMOUNT D GAME.ISO", "has IMGMOUNT"),
            ("[autoexec]", "[shell]\nsave_history=true\n[autoexec]", "sets save_history"),
            ("machine=", "capture_dir=shots\nmachine=", "sets capture_dir"),
            ("[autoexec]", "[sound]\nAWE32ROM=rom\n[autoexec]", "sets awe32rom"),
        ):
            with self.subTest(new=new):
                self.conf = CONFIG.replace(old, new)
                self.assertNotEqual(self.conf, CONFIG)
                self.refused(why)

    def test_files_that_differ_from_the_list_are_refused(self):
        listed = self.files["args"]["game"]
        for name, value in (("GAME.EXE", "0" * 32), ("OTHER.DAT", None), ("NONE.DAT", "0" * 32)):
            with self.subTest(name=name):
                self.files["args"]["game"] = {**listed, name: value}
                self.refused(f"game:{name} is ")

    def test_a_list_that_reaches_outside_its_folder_is_refused(self):
        for name in ("../main/rust-dos", "/GAME.EXE", "a\\b", "C:GAME.EXE"):
            with self.subTest(name=name):
                self.files["args"]["game"] = {name: None}
                self.refused("isn't a path in")

    def test_arguments_have_no_defaults(self):
        self.arguments = {}
        self.refused("--arg game=PATH is missing")

    def test_an_argument_without_listed_files_is_refused(self):
        self.files["args"] = {}
        self.refused("lists no files of --arg game")

    def test_an_argument_that_the_plan_does_not_use_is_refused(self):
        self.arguments["disc"] = self.root / "disc.iso"
        self.refused("doesn't use --arg disc")

    def test_wrong_arguments_exit_with_20(self):
        for extra in (("--limit", "x"), ("--nothing",), ("--arg", "game"), ("--limit", "0")):
            with self.subTest(extra=extra):
                self.refused("", extra=extra)
        self.assertEqual(self.call(self.run, [])[0], 20)

    def test_a_work_folder_in_a_checkout_is_refused(self):
        (self.root / ".git").write_text("gitdir: elsewhere", encoding="utf-8")
        self.refused("is in the checkout")

    def test_a_work_folder_in_an_argument_is_refused(self):
        self.arguments["game"] = self.root
        self.refused("are in each other")

    def test_a_name_that_is_taken_is_refused(self):
        self.complete()
        code, text = self.play()
        self.assertEqual((code, self.command), (20, None), text)

    def test_a_name_is_not_the_run_folder(self):
        self.refused("--name", name="run")

    def test_a_run_folder_left_behind_is_not_touched(self):
        run = self.root / "work" / "run"
        run.mkdir()
        (run / "theirs").write_text("theirs", encoding="utf-8")
        code, text = self.play()
        self.assertEqual((code, self.command), (20, None), text)
        self.assertIn("Its owner decides", text)
        self.assertEqual(os.listdir(run), ["theirs"])
        self.assertEqual(os.listdir(self.root / "work"), ["run"])

    def test_a_rename_that_fails_does_not_count(self):
        broken = mock.patch.object(pathlib.Path, "rename", side_effect=PermissionError("held"))
        with broken, mock.patch.object(self.run.time, "sleep"):
            code, text = self.play()
        self.assertEqual(code, 21, text)
        self.assertIn("can't be renamed", text)
        run = self.root / "work" / "run"
        saved = json.loads((run / "result.json").read_text("utf-8"))
        self.assertEqual(saved["status"], "complete")
        # Nor does it under its name.
        for folder in (run, run.with_name("a")):
            if folder != run:
                os.rename(run, folder)
            code, text = self.call(self.compare, ["--table", str(folder)])
            self.assertEqual(code, 21, text)

    def test_a_missing_xxhash_is_named(self):
        with mock.patch.dict(sys.modules, {"xxhash": None}):
            self.refused("python -m pip install xxhash")
            code, text = self.call(self.compare, ["--table", "x"])
        self.assertEqual(code, 20)
        self.assertIn("python -m pip install xxhash", text)

    def test_a_plan_with_mistakes_is_refused(self):
        def stops(*value):
            return lambda plan: plan.update(stops=list(value))

        spot = {"lin": "00401000", "code": "558B", "limit_ms": 900, "host_s": 5}
        key = [{"type": "key", "key": "CapsLock"}]
        for change, why in (
            (lambda plan: plan.update(folders={}), "unknown 'folders'"),
            (lambda plan: plan.pop("answers"), "has no 'answers'"),
            (lambda plan: plan.update(start_time=5), "start_time"),
            (lambda plan: plan["drives"].pop("C"), "no drive C"),
            (lambda plan: plan["drives"]["C"].update(how="write"), "overlay, copy or read-only"),
            (lambda plan: plan["setups"]["gl"].update(window="shown"), "hidden or none"),
            (lambda plan: plan["answers"].update({"http://x": ["a"]}), "isn't a request"),
            (stops(), "no stops"),
            (stops({"ms": 0}), "stop 0 isn't"),
            (stops({"ms": 5}, {"ms": 5}), "stop 5 isn't a number after 5"),
            (stops({"ms": 5, "break": spot}), "either ms or break"),
            (stops({"break": {**spot, "lin": 5}}), "lin isn't"),
            (stops({"ms": 5, "shot": "../a"}), "isn't a new name"),
            (stops({"ms": 5, "shot": "a"}, {"ms": 6, "shot": "a"}), "isn't a new name"),
            (stops({"ms": 5, "input": [{}]}), "the last stop has input"),
            (stops({"ms": 5, "input": key}, {"ms": 6}), "can't press Caps Lock"),
        ):
            with self.subTest(why=why):
                self.plan, saved = json.loads(json.dumps(self.plan)), self.plan
                change(self.plan)
                self.refused(why)
                self.plan = saved


class Breakpoint(Tools):
    def setUp(self):
        super().setUp()
        spot = {"lin": "00401000", "code": "558B", "limit_ms": 2500, "host_s": 5}
        self.plan["stops"][1] = {"break": spot}

    def test_a_breakpoint_that_is_hit(self):
        stops = self.complete()["stops"]
        self.assertEqual((stops[1]["planned_ms"], stops[1]["ns"]), (None, 2495 * MS))

    def test_other_code_there_stops_the_run(self):
        self.incomplete("the code at lin:00401000", code="90 90")

    def test_another_place_stops_the_run(self):
        self.incomplete("stopped at 00401001", eip="00001001")
        os.rename(self.root / "work" / "a", self.root / "old")
        self.incomplete("stopped at 00501000", base="00500000")

    def test_a_breakpoint_that_is_not_reached_is_removed(self):
        removed = mock.Mock()
        ask = self.run.Server.ask

        def asked(server, method, *rest, **keys):
            if method == "DELETE":
                removed(*rest)
            return ask(server, method, *rest, **keys)

        with mock.patch.object(self.run.Server, "ask", asked):
            self.incomplete("stopped for 'time'", not_hit=True)
        removed.assert_called_once_with("/api/breakpoints?addr=lin:00401000")

    def test_a_breakpoint_that_stays_stops_the_run(self):
        self.incomplete("is still there", stays=True)

    def test_another_breakpoint_stops_the_run(self):
        ask = self.run.Server.ask

        def asked(server, method, path, *rest, **keys):
            reply = ask(server, method, path, *rest, **keys)
            return {"breakpoints": ["00500"]} if path == "/api/breakpoints" else reply

        with mock.patch.object(self.run.Server, "ask", asked):
            self.incomplete("there is another breakpoint")

    def test_a_breakpoint_has_a_host_time_limit(self):
        self.plan["stops"] = [{**self.plan["stops"][1]}, {"ms": 3000}]
        self.plan["stops"][0]["break"]["host_s"] = 1
        self.incomplete("longer than host_s", never_stops=True)

    def test_a_limit_that_has_passed_is_not_asked_for(self):
        self.plan["stops"][1]["break"]["limit_ms"] = 1100
        self.incomplete("limit has passed", late={"1": 150 * MS})


class Glide(Tools):
    def setUp(self):
        super().setUp()
        self.folder = self.root / "user" / "rust-dos"
        if sys.platform == "darwin":
            # emulator_folder takes no variable there.
            self.folder = self.root / "main"
            (self.folder / "rust-dos.conf").write_text("", encoding="utf-8")
        self.folder.mkdir(parents=True, exist_ok=True)

    def test_each_card_has_its_overlay(self):
        for card, name in (("voodoo1", "GLIDE2X.OVL"), ("voodoo2", "GLIDE2X-VOODOO2.OVL")):
            with self.subTest(card=card):
                (self.folder / name).write_bytes(card.encode())
                self.files["glide"] = {name: self.run.hash_file(self.folder / name)}
                result = self.complete(card, card=card)
                self.assertEqual(result["same"]["glide"], self.files["glide"])

    def test_a_card_without_one_needs_none(self):
        self.assertIsNone(self.complete(card="banshee")["same"]["glide"])

    def test_an_overlay_that_is_not_listed_stops_the_run(self):
        self.incomplete("has no glide GLIDE2X.OVL", card="voodoo1")

    def test_an_overlay_where_there_should_be_none_stops_the_run(self):
        (self.folder / "GLIDE2X.OVL").write_bytes(b"one")
        self.files["glide"] = {"GLIDE2X.OVL": None}
        self.incomplete("GLIDE2X.OVL is ", card="voodoo1")

    def test_an_overlay_that_changes_in_the_run_stops_it(self):
        self.files["glide"] = {"GLIDE2X.OVL": None}
        clear = self.run.check_inputs

        def changed(*args):
            (self.folder / "GLIDE2X.OVL").write_bytes(b"one")
            return clear(*args)

        with mock.patch.object(self.run, "check_inputs", changed):
            self.incomplete("GLIDE2X.OVL is ", card="voodoo1")

    def test_a_portable_emulator_has_its_own_folder(self):
        (self.root / "main" / "rust-dos.conf").write_text("", encoding="utf-8")
        exe = self.root / "main" / "rust-dos"
        self.assertEqual(self.run.emulator_folder(exe), self.root / "main")


class Compare(Tools):
    def pair(self, a=None, b=None, exes=("main", "branch")):
        self.complete("a", exe=exes[0], **(a or {}))
        self.complete("b", exe=exes[1], **(b or {}))

    def edit(self, change, name="b"):
        """Change a run's records as if the run had written them so."""
        folder = self.root / "work" / name
        result = self.result(name)
        change(result)
        text = json.dumps(result).encode()
        (folder / "result.json").write_bytes(text)
        finished = json.dumps({"result": self.compare.hash_bytes(text)})
        (folder / "finished.json").write_text(finished, encoding="utf-8")

    def differs(self, *lines):
        code, text = self.compared()
        self.assertEqual(code, 22, text)
        for line in lines:
            self.assertIn(line, text)

    def not_comparable(self, why, *extra):
        code, text = self.compared(*extra)
        self.assertEqual(code, 21, text)
        self.assertIn(why, text)

    def test_identical_runs_of_two_programs(self):
        # Another compression of the same pixels is the same picture.
        self.pair(b={"level": 0})
        code, text = self.compared()
        self.assertEqual(code, 0, text)
        self.assertIn("Machine's results: 0 of 3 stops differ. The inputs' times are the", text)
        self.assertIn("Named answers: 0 of 3 stops differ.", text)
        self.assertIn("Files not hashed", text)
        self.assertTrue(text.endswith("identical\n"))

    def test_a_different_pixel(self):
        self.pair(b={"blue": 13})
        self.differs(
            "stop 0 (1000000000 ns): picture: 1 pixels, by up to 10 in a channel",
            "Machine's results: 2 of 3 stops differ.",
            "Named answers: 0 of 3 stops differ.",
        )

    def test_only_a_named_answer_differs(self):
        self.pair(b={"flips": 8})
        self.differs(
            "/api/status activity.flips: 7 and 8",
            "Machine's results: 0 of 3 stops differ.",
            "Named answers: 3 of 3 stops differ.",
        )

    def test_a_named_answer_that_both_lack_is_a_difference(self):
        self.plan["answers"] = {"/api/status": ["activity.nothing"]}
        self.pair()
        self.differs("activity.nothing: missing and missing")

    def test_a_different_instruction_count(self):
        self.pair(b={"icount": 1})
        self.differs("icount: 100000000 and 100000001", "Machine's results: 3 of 3 stops differ.")

    def test_only_the_time_of_a_stop_with_input_alone_differs(self):
        self.pair(b={"late": {"2": 1}})
        # Not its count or its input, so that the stop's time counts alone.
        one = self.result("a")

        def change(result):
            result["stops"][1]["icount"] = one["stops"][1]["icount"]
            result["inputs"] = one["inputs"]

        self.edit(change)
        self.differs(
            "stop 1 (2000000000 ns): ns: 2000000000 and 2000000001",
            "Machine's results: 1 of 3 stops differ.",
        )

    def test_only_the_count_of_a_stop_with_input_alone_differs(self):
        self.pair()
        self.edit(lambda result: result["stops"][1].update(icount=5))
        self.differs(
            "stop 1 (2000000000 ns): icount: 200000000 and 5",
            "Machine's results: 1 of 3 stops differ.",
        )

    def test_only_an_inputs_time_differs(self):
        for key in ("sent_ns", "delivered_ns"):
            with self.subTest(key=key):
                self.pair()
                self.edit(lambda result: result["inputs"][0].update({key: 5}))
                self.differs("Machine's results: 0 of 3", "The inputs' times differ.")
                for name in ("a", "b"):
                    os.rename(self.root / "work" / name, self.root / f"old-{key}-{name}")

    def test_lock_keys_cleared_at_other_times(self):
        self.pair()
        self.edit(lambda result: result["same"].update(locks_cleared_ns=1500))
        self.not_comparable("different locks_cleared_ns: 750 and 1500")

    def test_lock_keys_without_a_time(self):
        self.pair()
        for name in ("a", "b"):
            self.edit(lambda result: result["same"].pop("locks_cleared_ns"), name)
        self.not_comparable("no time at which the lock keys were cleared")

    def test_different_setups_are_not_comparable(self):
        self.pair()
        for key in ("runner", "plan", "config", "files", "inputs", "listing", "run", "sdl"):
            with self.subTest(key=key):
                old = self.result("b")["same"][key]
                self.edit(lambda result: result["same"].update({key: "other"}))
                self.not_comparable(f"different {key}")
                self.edit(lambda result: result["same"].update({key: old}))

    def test_an_unknown_sdl_is_reported(self):
        self.pair()
        for name in ("a", "b"):
            self.edit(lambda result: result["same"].update(sdl="unknown"), name)
        code, text = self.compared()
        self.assertEqual(code, 0, text)
        self.assertIn("SDL: not checked", text)

    def test_one_program_needs_repeat(self):
        self.pair(exes=("main", "main"))
        self.not_comparable("both runs are of the same program")
        self.assertEqual(self.compared("--repeat")[0], 0)

    def test_repeat_needs_one_program(self):
        self.pair()
        self.not_comparable("--repeat needs", "--repeat")

    def test_different_stops(self):
        self.pair()
        self.edit(lambda result: result["stops"].pop())
        self.not_comparable("different stops: [1000, 2000, 3000] and [1000, 2000]")

    def test_a_picture_that_only_one_run_has(self):
        self.pair()
        self.edit(lambda result: result["stops"][2].pop("shot"))
        self.not_comparable("only one run has stop 2's picture")

    def test_a_run_that_does_not_count(self):
        self.pair()
        for change, why in (
            (lambda result: result.update(status="incomplete"), "isn't complete"),
            (lambda result: result.update(deterministic=False), "live runs aren't compared yet"),
            (lambda result: result.update(name="c"), "isn't the run's own folder"),
        ):
            with self.subTest(why=why):
                saved = self.result("b")
                self.edit(change)
                self.not_comparable(why)
                self.edit(lambda result: (result.clear(), result.update(saved)))

    def test_a_run_that_was_changed(self):
        self.pair()
        folder = self.root / "work" / "b"
        for name, why in (
            ("first.png", "first.png has changed"),
            ("answers-001.json", "answers-001.json has changed"),
            ("result.json", "isn't the one that the run finished with"),
        ):
            with self.subTest(name=name):
                data = (folder / name).read_bytes()
                (folder / name).write_bytes(data + b" ")
                self.not_comparable(why)
                (folder / name).write_bytes(data)
        (folder / "finished.json").rename(folder / "old.json")
        self.not_comparable("The run isn't complete")

    def test_one_folder_twice(self):
        self.complete()
        folder = str(self.root / "work" / "a")
        self.assertEqual(self.call(self.compare, [folder, folder, "--repeat"])[0], 21)

    def test_wrong_arguments_exit_with_20(self):
        for args in ([], ["a"], ["a", "b", "c"], ["a", "b", "--table"], ["a", "--x"]):
            with self.subTest(args=args):
                self.assertEqual(self.call(self.compare, args)[0], 20)

    def test_the_table(self):
        self.complete()
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 0, text)
        rows = text.splitlines()
        picture = self.compare.hash_bytes(b"1x1\n" + bytes([1, 2, 3, 255]))
        named = self.compare.hash_bytes(b'[["/api/status", "activity.flips", 7]]')
        self.assertEqual(rows[2], f"| 1000 | 1000000000 | 100000000 | `{picture}` | `{named}` |")
        self.assertEqual(rows[3], f"| 2000 | 2000000000 | 200000000 | none | `{named}` |")
        self.assertEqual(len(rows), 5)


class Pictures(unittest.TestCase):
    """The PNG decoder, with pictures made by hand."""

    def setUp(self):
        self.compare = load("compare")

    def decode(self, *args, **keys):
        return self.compare.decode_png(png(*args, **keys))

    def test_every_filter(self):
        first = bytes([10, 20, 30, 40, 50, 60, 70, 80])
        second = bytes([200, 100, 50, 25, 12, 6, 3, 1])
        # The filtered bytes, worked out by hand from the specification of
        # PNG ("Filter algorithms"), modulo 256.
        rows = {
            0: second,
            1: bytes([200, 100, 50, 25, 68, 162, 209, 232]),
            2: bytes([190, 80, 20, 241, 218, 202, 189, 177]),
            3: bytes([195, 90, 35, 5, 143, 182, 199, 205]),
            4: bytes([190, 80, 20, 241, 68, 162, 189, 177]),
        }
        for kind, row in rows.items():
            with self.subTest(filter=kind):
                raw = b"\0" + first + bytes([kind]) + row
                self.assertEqual(self.decode(2, 2, raw), (2, 2, first + second))

    def test_every_choice_of_the_paeth_filter(self):
        # A row of zeroes after the filter shows which neighbour it took:
        # the left one, the one above or the corner.
        above = bytes([9, 5, 5, 0]) + bytes([1, 9, 3, 0])
        raw = b"\0" + above + b"\4" + bytes([0, 4, 252, 0]) + bytes(4)
        _, _, pixels = self.decode(2, 2, raw)
        self.assertEqual(pixels[8:12], bytes([9, 9, 1, 0]))
        expected = []
        for i in range(4):
            a, b, c = pixels[8 + i], above[4 + i], above[i]
            distances = [abs(b - c), abs(a - c), abs(a + b - 2 * c)]
            expected.append((a, b, c)[distances.index(min(distances))])
        self.assertEqual(list(pixels[12:]), expected)
        self.assertEqual(expected, [1, 9, 1, 0])

    def test_data_in_several_chunks(self):
        raw = b"\0" + bytes(range(16))
        self.assertEqual(self.decode(4, 1, raw, split=True)[2], bytes(range(16)))

    def test_damaged_and_other_pictures_are_refused(self):
        good = png(1, 1, bytes([0, 1, 2, 3, 4]))
        cases = {
            "isn't a PNG": b"GIF89a" + good,
            "is cut off": good[:-6],
            "has a wrong CRC": good[:20] + b"\x09" + good[21:],
            "something after its end": good + b"x",
            "plain 8-bit RGBA": png(1, 1, bytes([0, 1, 2, 3]), form=(8, 2, 0, 0, 0)),
            "has the wrong length": png(1, 2, bytes([0, 1, 2, 3, 4])),
            "unknown filter 5": png(1, 1, bytes([5, 1, 2, 3, 4])),
        }
        for why, data in cases.items():
            with self.subTest(why=why):
                with self.assertRaisesRegex(self.compare.NotComparable, re.escape(why)):
                    self.compare.decode_png(data)
        interlaced = png(1, 1, bytes([0, 1, 2, 3, 4]), form=(8, 6, 0, 0, 1))
        with self.assertRaises(self.compare.NotComparable):
            self.compare.decode_png(interlaced)

    def test_sizes_differ(self):
        one, other = (2, 1, bytes(8)), (1, 2, bytes(8))
        self.assertEqual(self.compare.compare_pictures(one, other), "sizes 2x1 and 1x2")
        self.assertNotEqual(self.compare.picture_hash(one), self.compare.picture_hash(other))

    def test_a_difference_in_alpha_counts(self):
        one, other = (2, 1, bytes(8)), (2, 1, bytes(7) + b"\x05")
        found = self.compare.compare_pictures(one, other)
        self.assertEqual(found, "1 pixels, by up to 5 in a channel")


class Started(unittest.TestCase):
    """Both tools as commands, from another folder."""

    def test_each_way_to_start_a_tool(self):
        for flags in ([], ["-E", "-P"]):
            for tool in ("run.py", "compare.py"):
                with self.subTest(flags=flags, tool=tool), tempfile.TemporaryDirectory() as folder:
                    command = [sys.executable, "-B", *flags, str(HERE / tool)]
                    shown = subprocess.run(
                        [*command, "--help"], cwd=folder, capture_output=True, text=True
                    )
                    self.assertEqual(shown.returncode, 0, shown.stderr)
                    self.assertIn("Exit codes:", shown.stdout)
                    refused = subprocess.run(command, cwd=folder, capture_output=True, text=True)
                    self.assertEqual(refused.returncode, 20, refused.stderr)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--fake"]:
        fake_main(sys.argv[2], sys.argv[3:])
    else:
        unittest.main()
