#!/usr/bin/env python3
"""Offline tests of run.py, compare.py and glquake/prep.py:

    python fixtures/test_tools.py

They need the xxhash package, and no emulator or game: fake_emulator.py
gives the replies. tests/program/fixture_runner_tests.rs runs the tools
with the real emulator. Nothing here is a result of a real run.
"""

import base64
import contextlib
import http.client
import importlib.util
import io
import json
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import unittest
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


CONFIG = """# Ours.
[emulator]
keyboard_layout=us
machine=svga_toadforce
renderer=opengl

[autoexec]
CLS
C:
GAME.EXE
"""


png, chunk = (getattr(load("fake_emulator"), name) for name in ("png", "chunk"))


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
                    "renderer": ["video.toadforce.renderer", "OpenGL"],
                    "answers": {"/api/status": ["activity.flips"]},
                }
            },
            "stops": [
                {"ms": 1000, "shot": "first"},
                {"ms": 2000, "input": [{"type": "key", "key": "enter"}]},
                {"ms": 3000, "shot": "last"},
            ],
        }
        game = self.run.hash_file(self.root / "game" / "GAME.EXE")
        self.files = {"args": {"game": {"GAME.EXE": game, "OPENGL32.DLL": None}}}
        self.arguments = {"game": self.root / "game"}

    @contextlib.contextmanager
    def case(self, **params):
        """A subTest with a scene and work folder of its own. A run that
        is wrongly accepted can't make the next case fail."""
        with self.subTest(**params):
            self.setUp()
            yield

    def play(self, name="a", exe="main", extra=(), **faults):
        """Run the plan. Returns the exit code and what it printed."""
        scene = self.root / "scene"
        (scene / "gl.conf").write_text(self.conf, encoding="utf-8")
        (scene / "plan.json").write_text(json.dumps(self.plan), encoding="utf-8")
        (scene / "files.json").write_text(json.dumps(self.files), encoding="utf-8")
        spawn = self.run.spawn

        def fake_spawn(command, env, run):
            self.command, self.child_env = command, env
            me = [sys.executable, "-B", str(HERE / "fake_emulator.py"), json.dumps(faults)]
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

    def edit(self, change, name="b"):
        """Change a run's records as if the run had written them so."""
        folder = self.root / "work" / name
        result = self.result(name)
        change(result)
        text = json.dumps(result).encode()
        (folder / "result.json").write_bytes(text)
        finished = json.dumps({"result": self.compare.hash_bytes(text)})
        (folder / "finished.json").write_text(finished, encoding="utf-8")


class Run(Tools):
    def test_a_complete_run_saves_its_records(self):
        result = self.complete()
        self.assertEqual(result["status"], "complete")
        self.assertIs(result["deterministic"], True)
        self.assertEqual(result["captures"], "samples")
        self.assertEqual(result["other_files"], "files not hashed")
        self.assertEqual(result["screens_checked"], 0)
        self.assertEqual([s["ns"] for s in result["stops"]], [s * MS for s in (1000, 2000, 3000)])
        self.assertEqual([s["planned_ms"] for s in result["stops"]], [1000, 2000, 3000])
        self.assertEqual([s["icount"] for s in result["stops"]], [10**8, 2 * 10**8, 3 * 10**8])
        self.assertEqual(result["inputs"][0]["sent_ns"], 2000 * MS)
        self.assertEqual(result["inputs"][0]["delivered_ns"], 2010 * MS)
        for name in ("manifest.json", "first.png", "last.png", "answers-001.json", "output.txt"):
            self.assertTrue((self.root / "work" / "a" / name).is_file(), name)
        self.assertEqual(sorted(os.listdir(self.root / "work")), ["a"])

    def test_a_run_whose_plan_checks_no_picture_says_so(self):
        code, text = self.play()
        self.assertEqual(code, 0, text)
        self.assertIn("played, nothing checked", text)

    def test_the_time_of_the_lock_clear_is_saved(self):
        self.assertEqual(self.complete()["same"]["locks_cleared_ns"], 750)

    def test_the_lock_clear_takes_no_emulated_time(self):
        self.incomplete("emulated time passed", clear_takes_time=True)

    def test_locks_that_stay_on_stop_the_run(self):
        self.incomplete("the locks are still on", locks_stay=True)

    def test_locks_on_at_the_end_stop_the_run(self):
        for bit in (0x20, 0x40):
            with self.case(bit=bit):
                self.incomplete("is on at the end", locks_at_end=bit)

    def test_caps_lock_stuck_after_two_presses_stops_the_run(self):
        caps = {"type": "key", "key": "capslock"}
        self.plan["stops"][0]["input"] = [caps]
        self.plan["stops"][1]["input"].append(caps)
        self.incomplete("is on at the end", sticky_locks=True)

    def test_clicks_settle_as_the_plan_says(self):
        click = {"type": "mouse", "action": "click", "x": 1, "y": 2, "button": "right"}
        move = {"type": "mouse", "action": "move", "x": 1, "y": 2}
        press = {"type": "mouse", "action": "click", "button": "right"}
        own = {**click, "settle_ms": 30}
        up = {"type": "mouse", "action": "up", "dx": 5}
        down = {"type": "mouse", "action": "down"}
        key = {"type": "key", "key": "a"}
        # Plans without click_settle_ms press in the frame of the move,
        # as they were recorded, with no settle_ms that older builds
        # refuse.
        self.assertEqual(self.run.settled([click, key], 0), [move, press, key])
        wait = {"type": "wait", "ms": 50}
        self.assertEqual(
            self.run.settled([click, own, up, down], 50), [move, wait, press, own, up, down]
        )
        relative = {"type": "mouse", "action": "down", "dx": 3, "dy": -1}
        self.assertEqual(
            self.run.settled([relative], 50),
            [{"type": "mouse", "action": "move", "dx": 3, "dy": -1}, wait, down],
        )
        self.plan["click_settle_ms"] = 50
        self.plan["stops"][0]["input"] = [click]
        self.complete()

    def test_an_answer_can_read_memory_at_a_linear_address(self):
        # A program's own counters, such as a game's frames, are read
        # through its address space: "lin:" has a colon, which the
        # runner refused as a request before.
        request = "/api/memory?addr=lin:00401000&len=2&format=json"
        self.plan["setups"]["gl"]["answers"][request] = ["hex"]
        self.complete()

    def test_a_plan_can_press_each_lock_an_even_number_of_times(self):
        # Opened and closed again, as a game's inventory is.
        caps = {"type": "key", "key": "capslock"}
        self.plan["stops"][0]["input"] = [caps, {"type": "wait", "ms": 100}, caps]
        self.plan["stops"][1]["input"].append({"type": "key", "key": "NumLock"})
        self.plan["stops"][1]["input"].append({"type": "key", "key": "numlock", "action": "press"})
        self.complete()

    def test_a_plan_can_press_each_lock_by_its_scan_code(self):
        # As --record-input writes the keys: down and up, one scan code
        # each. Caps Lock goes down twice, Num Lock once as a press.
        caps = [{"type": "key", "scancode": 58, "action": action} for action in ("down", "up")]
        num = {"type": "key", "scancode": 69}
        self.plan["stops"][0]["input"] = [*caps, *caps, num]
        self.plan["stops"][1]["input"].append({**num, "action": "press"})
        # E0h 3Ah isn't Caps Lock.
        self.plan["stops"][1]["input"].append({"type": "key", "scancode": 58, "extended": True})
        self.complete()

    def test_a_run_needs_the_startup_pause(self):
        self.incomplete("there was no startup pause", reason={"0": "request"})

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

    def test_a_warning_after_the_server_started_makes_the_run_incomplete(self):
        self.incomplete("the emulator warned", late_warning=True)

    def test_a_warning_in_the_status_makes_the_run_incomplete(self):
        # /api/status's warnings (src/debug/status.rs), which a warning
        # that only reached the log has too.
        warning = "[DISK] Warning: the host folder D:\\GAME can't be listed"
        self.incomplete("the emulator warns: [DISK]", status_warnings=[warning])

    def test_an_allowed_warning_lets_the_run_through(self):
        warning = "[DISK] Warning: the host folder D:\\GAME can't be listed"
        extra = ["--allow-warning", "it isn't there", "--allow-warning", "can't be listed"]
        code, text = self.play(extra=extra, warning=True, status_warnings=[warning])
        self.assertEqual(code, 0, text)
        allowed = self.result()["allowed_warnings"]
        self.assertEqual(allowed, ["it isn't there", "can't be listed"])

    def test_a_renderer_that_is_not_there_stops_the_run(self):
        self.plan["setups"]["gl"]["renderer"][0] = "video.nothing"
        self.incomplete("there is no video.nothing")

    def test_an_emulator_that_ended_is_not_asked(self):
        child = mock.Mock()
        child.poll.return_value = 3
        with self.assertRaisesRegex(self.run.Incomplete, "ended by itself"):
            self.run.Server(child, "", float("inf")).left()

    def test_odd_replies_stop_the_run(self):
        for fault, why in (
            ({"bad_icount": True}, "the status has no time"),
            ({"lock_hex": "6"}, "can't be read"),
        ):
            with self.case(fault=fault):
                self.incomplete(why, **fault)

    def test_a_failed_request_says_what_ended_the_run(self):
        server = self.run.Server(None, "", 0)
        over = self.run.Incomplete("over")
        link = mock.patch.object(self.run.http.client, "HTTPConnection")
        with link as made, mock.patch.object(server, "left", side_effect=[1, over]):
            made.return_value.request.side_effect = TimeoutError
            with self.assertRaisesRegex(self.run.Incomplete, "^over$"):
                server.ask("GET", "/api/status")
        made.return_value.close.assert_called_once_with()

    def test_an_emulator_that_ends_early_stops_the_run(self):
        self.incomplete("", exit_at=2)

    def test_an_emulator_that_fails_as_it_quits_stops_the_run(self):
        self.incomplete("didn't quit when asked", exit_code=1)

    def test_the_reply_to_quit_outlives_the_emulator(self):
        # The emulator can end before the runner reads the reply. On
        # Windows, an end that leaves the connection open resets it, and
        # the reply is lost (#2519).
        ask, begin = self.run.Server.ask, http.client.HTTPResponse.begin
        read_late = []

        def late(response):
            read_late.append(self.child.wait(10))
            begin(response)

        def asked(server, method, path, *rest, **keys):
            if not path.endswith("/quit"):
                return ask(server, method, path, *rest, **keys)
            with mock.patch.object(http.client.HTTPResponse, "begin", late):
                return ask(server, method, path, *rest, **keys)

        with mock.patch.object(self.run.Server, "ask", asked):
            self.complete()
        # The quit's reply was read after the emulator had ended.
        self.assertEqual(read_late, [0])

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
        self.incomplete(
            "a file's name, size or time changed in the run (1): ['game:OTHER.DAT']",
            run_file=str(self.root / "game" / "OTHER.DAT"),
        )

    def test_a_changed_tool_stops_the_run(self):
        for path in (self.root / "scene" / "plan.json", self.root / "main" / "rust-dos"):
            with self.subTest(path=path):
                self.incomplete("changed during the run", run_file=str(path))
                os.rename(self.root / "work" / "a", self.root / f"old-{path.name}")
                (self.root / "main" / "rust-dos").write_bytes(b"main")

    def test_the_command_and_the_environment(self):
        self.env |= {"RUST_DOS_CORE": "dynamic", "sdl_audio_driver": "dummy"}
        self.env["RUST_DOS_VOODOO_THREADS"] = "4"
        self.env |= {"RUST_DOS_RUN_LOCK_HELD": "held", "RUST_DOS_RUN_LOCK_DIR": "lock"}
        result = self.complete()
        run = self.root / "work" / "run"
        self.assertEqual(self.command[0], str(self.root / "main" / "rust-dos"))
        self.assertEqual(
            self.command[1:],
            ["--config", str(run / "run.conf"), "--log", str(run / "emulator.log")]
            + ["--debug-server", "127.0.0.1:0", "--deterministic", "--mute", "--cycles", "1000"]
            + ["--start-time", "1999-06-01 12:00:00", "--hidden"]
            + ["--exit-with-parent", str(os.getpid())],
        )
        upper = {key.upper(): value for key, value in self.child_env.items()}
        self.assertNotIn("RUST_DOS_CORE", upper)
        self.assertNotIn("SDL_AUDIO_DRIVER", upper)
        self.assertEqual(upper["RUST_DOS_RUN_LOCK_HELD"], "held")
        self.assertEqual(upper["RUST_DOS_RUN_LOCK_DIR"], "lock")
        self.assertEqual(upper["RUST_DOS_VOODOO_THREADS"], "0")
        self.assertEqual(upper["RUST_DOS_TOADFORCE_GL_DETERMINISTIC"], "1")
        added = {"RUST_DOS_VOODOO_THREADS": "0"}
        added["RUST_DOS_TOADFORCE_GL_DETERMINISTIC"] = "1"
        self.assertEqual(result["same"]["environment"], added)
        manifest = self.root / "work" / "a" / "manifest.json"
        manifest = json.loads(manifest.read_text(encoding="utf-8"))
        self.assertEqual(manifest["environment"], added)

    def test_only_a_3d_card_and_opengl_need_a_renderer(self):
        self.conf = CONFIG.replace("svga_toadforce\nrenderer=opengl", "svga_s3")
        self.complete("a")
        self.conf = CONFIG.replace("renderer=opengl\n", "")
        self.plan["setups"]["gl"]["window"] = "none"
        self.complete("b")

    def test_the_old_key_for_a_toadforce_on_opengl_does_nothing(self):
        self.plan["setups"]["gl"]["toadforce_gl"] = False
        added = self.complete()["same"]["environment"]
        self.assertEqual(added["RUST_DOS_TOADFORCE_GL_DETERMINISTIC"], "1")

    def test_only_a_toadforce_on_opengl_gets_the_variable_of_older_builds(self):
        for renderer in (["video.voodoo.renderer", "opengl"], ["video.toadforce.renderer", "x"]):
            setup = {"window": "hidden", "renderer": renderer}
            _, added = self.run.environment(setup, "0")
            self.assertEqual(added, {"RUST_DOS_VOODOO_THREADS": "0"})

    def test_a_run_with_no_window(self):
        self.plan["setups"]["gl"]["window"] = "none"
        added = self.complete()["same"]["environment"]
        expected = {"RUST_DOS_VOODOO_THREADS": "0", "SDL_VIDEO_DRIVER": "dummy"}
        self.assertEqual(added, expected)
        self.assertEqual(self.child_env["RUST_DOS_VOODOO_THREADS"], "0")
        self.assertNotIn("--hidden", self.command)
        self.assertNotIn("RUST_DOS_TOADFORCE_GL_DETERMINISTIC", self.child_env)

    def test_the_default_workers_are_never_inherited(self):
        key = "RUST_DOS_VOODOO_THREADS"
        for name, inherited in (("a", {}), ("b", {key: "4"}), ("c", {key.lower(): "0"})):
            with self.subTest(name=name):
                self.env = {**self.env, **inherited}
                result = self.complete(name, extra=("--voodoo-workers", "default"))
                self.assertNotIn(key, {inside.upper() for inside in self.child_env})
                environment = result["same"]["environment"]
                self.assertIsNone(environment[key])
                manifest = self.root / "work" / name / "manifest.json"
                manifest = json.loads(manifest.read_text(encoding="utf-8"))
                self.assertEqual(manifest["environment"], environment)

    def test_0_workers_can_be_asked_for(self):
        self.env["RUST_DOS_VOODOO_THREADS"] = "4"
        result = self.complete(extra=("--voodoo-workers", "0"))
        self.assertEqual(self.child_env["RUST_DOS_VOODOO_THREADS"], "0")
        self.assertEqual(result["same"]["environment"]["RUST_DOS_VOODOO_THREADS"], "0")

    def test_other_numbers_of_workers_are_refused(self):
        for value in ("4", "", "Default"):
            with self.subTest(value=value):
                self.refused("--voodoo-workers", extra=("--voodoo-workers", value))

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
                f'mt32roms={run / "no-roms"}',
                f'sc55roms={run / "no-roms"}',
                f'awe32rom={run / "no-roms"}',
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

    def cue_drive(self, sheet):
        """Make D: a CUE sheet with this text, and list its one file."""
        self.plan["drives"]["D"] = {"arg": "disc", "how": "read-only", "options": "cdrom"}
        folder = self.root / "cd"
        folder.mkdir(exist_ok=True)
        (folder / "Disc.cue").write_bytes(sheet)
        (folder / "DISC.BIN").write_bytes(b"sectors")
        self.arguments["disc"] = folder / "Disc.cue"
        self.files["args"]["disc"] = {
            ".": self.run.hash_file(folder / "Disc.cue"),
            "Disc.bin": self.run.hash_file(folder / "DISC.BIN"),
        }

    def test_a_cue_sheet_and_the_file_it_names(self):
        for name, sheet in (
            ("a", b'FILE "Disc.bin" BINARY\r\n  TRACK 01 MODE1/2352\r\n'),
            ("b", b"\xef\xbb\xbf file disc.BIN binary\n  TRACK 01 MODE1/2352\n"),
        ):
            with self.subTest(name=name):
                self.cue_drive(sheet)
                same = self.complete(name)["same"]
                text = (self.root / "work" / name / "run.conf").read_text("utf-8")
                self.assertIn(f'D="{self.arguments["disc"]}" cdrom\n', text)
                listed = self.files["args"]["disc"]["Disc.bin"]
                self.assertEqual(same["inputs"]["disc:Disc.bin"], listed)
                self.assertEqual(same["listing"]["disc:disc.bin"][0], len(b"sectors"))

    def test_a_file_of_a_cue_sheet_that_differs_is_refused(self):
        self.cue_drive(b'FILE "Disc.bin" BINARY\n')
        (self.root / "cd" / "DISC.BIN").write_bytes(b"others")
        self.refused("disc:Disc.bin is ")

    def test_a_cue_sheet_needs_all_of_its_files_listed_and_no_others(self):
        self.cue_drive(b'FILE "Disc.bin" BINARY\n')
        listed = self.files["args"]["disc"]
        for names in (
            {".": listed["."]},
            {"Disc.bin": listed["Disc.bin"]},
            {**listed, "other.bin": None},
            {**listed, "DISC.BIN": listed["Disc.bin"]},
        ):
            with self.subTest(names=names):
                self.files["args"]["disc"] = names
                self.refused("has to list disc's CUE sheet")

    def test_a_kelvin_sign_in_a_listed_file_of_a_cue_sheet_is_refused(self):
        self.cue_drive(b'FILE "k.bin" BINARY\n')
        (self.root / "cd" / "k.bin").write_bytes(b"sectors")
        listed = self.files["args"]["disc"]
        listed[f"{chr(0x212A)}.bin"] = listed.pop("Disc.bin")
        self.refused("isn't ASCII")

    def test_a_cue_sheet_is_only_for_a_read_only_cdrom(self):
        self.cue_drive(b'FILE "Disc.bin" BINARY\n')
        for how, options in (("read-only", ""), ("overlay", "cdrom"), ("copy", "cdrom")):
            with self.subTest(how=how, options=options):
                self.plan["drives"]["D"] = {"arg": "disc", "how": how, "options": options}
                self.refused("drive D: ")

    def test_a_file_of_a_cue_sheet_that_changes_in_the_run_stops_it(self):
        self.cue_drive(b'FILE "Disc.bin" BINARY\n')
        changed = str(self.root / "cd" / "DISC.BIN")
        self.incomplete("an input changed during the run: disc:Disc.bin is ", run_file=changed)

    def test_a_cue_sheet_refused_after_the_last_check_stops_the_run(self):
        self.cue_drive(b'FILE "Disc.bin" BINARY\n')
        listing, calls = self.run.listing, []

        def late(args):
            calls.append(args)
            if len(calls) > 1:
                (self.root / "cd" / "Disc.sub").write_bytes(bytes(96))
            return listing(args)

        with mock.patch.object(self.run, "listing", late):
            self.incomplete("an input changed during the run: Disc.cue: subchannel files")

    def test_cue_sheets_that_could_be_read_differently_are_refused(self):
        for sheet, why in (
            (b"REM nothing\n", "names no files"),
            (b'FILE "none.bin" BINARY\n', "none.bin is missing"),
            (b'FILE "cd/Disc.bin" BINARY\n', "isn't a plain ASCII name"),
            (b'FILE "..\\Disc.bin" BINARY\n', "isn't a plain ASCII name"),
            (b'FILE "D\xc3\xafsc.bin" BINARY\n', "isn't a plain ASCII name"),
            (b'"FILE" "Disc.bin" BINARY\n', "isn't a FILE line in the usual form"),
            (b'FILE "Disc.bin"\n', "isn't a FILE line in the usual form"),
        ):
            with self.subTest(sheet=sheet):
                self.cue_drive(sheet)
                self.refused(why)

    def test_a_cue_sheet_with_the_usual_lines(self):
        lines = (
            'REM GENRE "Game"',
            "",
            " \t",
            "catalog 0000000000000",
            "Title\t\"Gäme\"",
            'PERFORMER "Us"',
            'SONGWRITER "Us"',
            '\tFILE\t"Disc.bin"\tBINARY ',
            "  TRACK 01 MODE1/2352",
            "    FLAGS DCP",
            "    ISRC ABCDE0000000",
            "    PREGAP 00:02:00",
            "    INDEX 01 00:00:00",
            "    POSTGAP 00:02:00",
        )
        self.cue_drive("\r\n".join(lines).encode("utf-8"))
        self.complete()

    def test_a_line_of_a_cue_sheet_that_could_be_read_differently_is_refused(self):
        file = b'FILE "Disc.bin" BINARY\n'
        for line, sheet in (
            # The emulator reads these as other kinds of image.
            (1, b"[CloneCD]\n" + file),
            (2, b"\n [clonecd]\n" + file),
            (1, b"\xef\xbb\xbf\xef\xbb\xbf[CloneCD]\n" + file),
            (1, b"BWT5 STREAM SIGN\n" + file),
            (1, b"MEDIA DESCRIPTOR\n" + file),
            # Quotes: its words can have them anywhere.
            (2, file + b'F"ILE" other.bin BINARY\n'),
            (2, file + b'FI""LE other.bin BINARY\n'),
            (2, file + b'REM"" nothing\n'),
            (2, file + b'REM "nothing\n'),
            (1, b'FILE "Disc.bin"x BINARY\n'),
            (1, b'FILE "Di"sc.bin BINARY\n'),
            (1, b'FILE Di"sc.bin" BINARY\n'),
            (1, b'FILE ""Disc.bin BINARY\n'),
            # Only LF and CR LF end a line.
            (2, file + b"REM nothing\rFILE other.bin BINARY\n"),
            (1, b'FILE "Disc.bin" BINARY\r'),
            # NUL, UTF-16 and other control characters.
            (2, file + b"REM \0\n"),
            (1, file.decode("ascii").encode("utf-16")),
            (2, file + b"REM \x0cnothing\n"),
            # White space: U+001C is it only in Python, the others in both.
            (1, b"\x1c" + file),
            (1, b'FILE\x1c"Disc.bin"\x1cBINARY\n'),
            (2, file + b"\xc2\xa0REM nothing\n"),
            (2, file + b"REM\xc2\x85nothing\n"),
            (1, b'FILE\xe3\x80\x80"Disc.bin" BINARY\n'),
            # The Kelvin sign is a "k" only in Python.
            (2, file + b"  TRAC\xe2\x84\xaa 01 AUDIO\n"),
            # Nothing after the word, and words that aren't known.
            (1, b"FILE\n"),
            (2, file + b"TRACK\n"),
            (2, file + b"REM\n"),
            (2, file + b'CDTEXTFILE "Disc.cdt"\n'),
            (2, file + b"FILES other.bin BINARY\n"),
        ):
            with self.case(sheet=sheet):
                self.cue_drive(sheet)
                self.refused(f"Disc.cue, line {line}: ")

    def test_a_name_in_a_cue_sheet_that_hosts_read_differently_is_refused(self):
        for name in (b"Disc.", b"Disc.bin.", b"Disc.bin ", b" Disc.bin", b"Di\tsc.bin"):
            with self.case(name=name):
                self.cue_drive(b'FILE "' + name + b'" BINARY\n')
                self.refused("isn't a plain ASCII name")

    def test_a_subchannel_file_that_only_the_host_finds_is_refused(self):
        # Windows takes U+03C3 for U+03A3. At the end of a word, lower()
        # makes U+03C2 of that. Without the 1, "sub" would go on the word.
        self.cue_drive(b'FILE "Disc.bin" BINARY\n')
        folder = self.root / "cd"
        sheet = (folder / "Disc.cue").rename(folder / "ΑΣ1.cue")
        self.arguments["disc"] = sheet
        (folder / "ασ1.sub").write_bytes(bytes(96))
        self.assertNotEqual("ΑΣ1.sub".lower(), "ασ1.sub".lower())
        if not sheet.with_suffix(".sub").exists():
            self.skipTest("this host tells the two names apart")
        self.refused("subchannel files aren't supported")

    def test_a_subchannel_file_of_a_name_with_a_backslash_is_refused(self):
        # An image can have such a name, except on Windows. The emulator
        # takes only what follows the backslash. It's a track's name here,
        # so that the test runs on Windows too.
        (self.root / "Game.sub").write_bytes(bytes(96))
        with self.assertRaisesRegex(self.run.Refused, "subchannel files aren't supported"):
            self.run.no_subchannel_files(self.root / "disc.iso", ["old\\Game.bin"])

    def test_a_subchannel_file_of_a_name_that_starts_with_dots_is_refused(self):
        self.cue_drive(b'FILE "..bin" BINARY\n')
        (self.root / "cd" / "..bin").write_bytes(b"sectors")
        listed = self.files["args"]["disc"]
        listed["..bin"] = listed.pop("Disc.bin")
        # The emulator (Rust's file_stem) takes off only the last part.
        (self.root / "cd" / "..sub").write_bytes(bytes(96))
        self.refused("subchannel files aren't supported")

    def test_a_subchannel_file_next_to_a_cue_sheet_is_refused(self):
        for name in ("disc.SUB", "Disc.subcode"):
            with self.subTest(name=name):
                self.cue_drive(b'FILE "Disc.bin" BINARY\n')
                (self.root / "cd" / name).write_bytes(bytes(96))
                self.refused("subchannel files aren't supported")
                (self.root / "cd" / name).unlink()

    def test_cue_requires_companion_pregap_files_to_be_listed(self):
        names = ("disc (Track 0).bin", "DISC (TRACK 00).BIN", "Disc.pregap.json")
        for run_name, name in zip("abc", names):
            with self.subTest(name=name):
                self.cue_drive(b'FILE "Disc.bin" BINARY\n')
                lead = self.root / "cd" / name
                lead.write_bytes(b"pregap")
                self.refused("has to list disc's CUE sheet and its files", name=run_name)
                self.files["args"]["disc"][name] = self.run.hash_file(lead)
                self.complete(run_name)
                listed = self.run.listing(self.arguments)
                self.assertIn(f"disc:{name.lower()}", listed)
                shutil.rmtree(self.root / "work" / run_name)
                lead.unlink()

    def blindwrite_drive(self, name="Disc.B6I", file="Disc.B6I"):
        """Make D: a BlindWrite descriptor whose one data block is in the
        file `name`, with the file `file` beside it, and list both."""
        sheet = self.root / "disc.b6t"
        header = bytearray(260)
        header[:16] = b"BWT5 STREAM SIGN"
        struct.pack_into("<H", header, 48, 8)
        encoded = name.encode("utf-16-le") + b"\0\0"
        block = bytes(48) + struct.pack("<I", len(encoded)) + encoded + bytes(4)
        sheet.write_bytes(
            header + struct.pack("<2I", 1, 0) + block + bytes(4) + b"BWT5 STREAM FOOT"
        )
        track = self.root / file
        track.write_bytes(b"sectors")
        self.plan["drives"]["D"] = {"arg": "disc", "how": "read-only", "options": "cdrom"}
        self.arguments["disc"] = sheet
        self.files["args"]["disc"] = {
            ".": self.run.hash_file(sheet),
            track.name: self.run.hash_file(track),
        }

    def test_blindwrite_mount_checks_its_descriptor_and_backing_file(self):
        self.blindwrite_drive("disc.b6i")
        self.complete()

    def test_blindwrite_requires_its_backing_file_and_optional_bwa_to_be_listed(self):
        self.blindwrite_drive()
        names = self.files["args"]["disc"]
        expected = names.pop("Disc.B6I")
        self.refused("has to list disc's BlindWrite descriptor and its files")
        names["Disc.B6I"] = expected
        bwa = self.root / "DISC.BWA"
        bwa.write_bytes(b"DPM")
        self.refused("has to list disc's BlindWrite descriptor and its files")
        names["DISC.BWA"] = self.run.hash_file(bwa)
        self.complete()

    def test_blindwrite_takes_a_data_file_named_as_a_player_names_an_image(self):
        # BlindWrite names the data file after the image.
        name = "Game (Disc 1) [v1.1] & more.B6I"
        self.blindwrite_drive(name, file=name)
        self.complete()

    def test_blindwrite_rejects_names_outside_the_descriptors_folder(self):
        self.blindwrite_drive(r"..\Disc.B6I")
        self.refused("isn't a plain ASCII name")

    def test_blindwrite_rejects_names_that_hosts_read_differently(self):
        for name in ("Disc.B6I.", "Disc.B6I ", " Disc.B6I", "D:Disc.B6I", "Di\tsc.B6I"):
            with self.case(name=name):
                self.blindwrite_drive(name)
                self.refused("isn't a plain ASCII name")

    def test_blindwrite_refuses_a_truncated_descriptor(self):
        self.blindwrite_drive()
        sheet = self.arguments["disc"]
        data = sheet.read_bytes()
        sheet.write_bytes(data[:310] + data[-20:])
        self.refused("invalid or oversized BlindWrite descriptor")

    def test_blindwrite_refuses_a_data_file_that_changes_during_the_run(self):
        self.blindwrite_drive()
        track = self.root / "Disc.B6I"
        self.incomplete("an input changed during the run: disc:Disc.B6I is ", run_file=str(track))

    def alcohol_drive(self, name="Disc.bin", file="Disc.bin", wide=True):
        """Make D: an Alcohol 120% descriptor of one track in the file
        `name` (in its *.mdf if None), with the file `file` beside it, and
        list both."""
        sheet = self.root / "disc.mds"
        header = bytearray(88)
        header[:16] = b"MEDIA DESCRIPTOR"
        header[16] = 1
        struct.pack_into("<H", header, 20, 1)
        struct.pack_into("<2I", header, 80, 88, 0)
        session = bytearray(24)
        session[10] = 2  # The track's block and one of point A0h.
        struct.pack_into("<I", session, 20, 112)
        extra_at, footer_at, name_at = 272, 280, 296
        tracks = bytearray(160)
        tracks[0], tracks[4] = 0xAA, 1
        struct.pack_into("<IH", tracks, 12, extra_at, 2352)
        if name is not None:
            struct.pack_into("<2I", tracks, 48, 1, footer_at)
        tracks[80 + 4] = 0xA0
        encoded = name.encode("utf-16-le" if wide else "ascii") if name else b""
        footer = struct.pack("<2I", name_at, int(wide)) + bytes(8)
        rest = struct.pack("<2I", 0, 1) + footer + encoded + bytes(2)
        sheet.write_bytes(header + session + tracks + rest)
        track = self.root / file
        track.write_bytes(bytes(2352))
        self.plan["drives"]["D"] = {"arg": "disc", "how": "read-only", "options": "cdrom"}
        self.arguments["disc"] = sheet
        self.files["args"]["disc"] = {
            ".": self.run.hash_file(sheet),
            track.name: self.run.hash_file(track),
        }

    def test_alcohol_mount_checks_its_descriptor_and_data_file(self):
        for wide in (True, False):
            with self.case(wide=wide):
                self.alcohol_drive("disc.bin", file="disc.bin", wide=wide)
                self.complete()

    def test_alcohol_takes_a_track_without_a_footer_to_be_in_its_mdf(self):
        self.alcohol_drive(None, file="disc.mdf")
        self.complete()

    def test_alcohol_requires_its_data_file_to_be_listed(self):
        self.alcohol_drive()
        del self.files["args"]["disc"]["Disc.bin"]
        self.refused("has to list disc's Alcohol 120% descriptor and its files")

    def test_alcohol_requires_its_subchannel_file_to_be_listed(self):
        for sub in ("DISC.SUB", "Disc.subcode"):
            with self.case(sub=sub):
                self.alcohol_drive()
                path = self.root / sub
                path.write_bytes(bytes(96))
                self.refused("has to list disc's Alcohol 120% descriptor and its files")
                self.files["args"]["disc"][sub] = self.run.hash_file(path)
                self.complete()

    def test_alcohol_rejects_names_that_hosts_read_differently(self):
        for name in (r"..\Disc.bin", "Disc.bin.", " Disc.bin", "D:Disc.bin"):
            with self.case(name=name):
                self.alcohol_drive(name)
                self.refused("isn't a plain ASCII name")

    def test_alcohol_refuses_a_missing_data_file(self):
        self.alcohol_drive("Other.bin")
        self.refused("disc.mds: Other.bin is missing")

    def test_alcohol_refuses_a_truncated_descriptor(self):
        self.alcohol_drive()
        sheet = self.arguments["disc"]
        sheet.write_bytes(sheet.read_bytes()[:150])
        self.refused("invalid or oversized Alcohol 120% descriptor")

    def test_alcohol_refuses_a_data_file_that_changes_during_the_run(self):
        self.alcohol_drive()
        track = self.root / "Disc.bin"
        self.incomplete("an input changed during the run: disc:Disc.bin is ", run_file=str(track))

    def iso_drive(self, data):
        """Make D: an .iso with these bytes, and list it."""
        self.plan["drives"]["D"] = {"arg": "disc", "how": "read-only", "options": "cdrom"}
        self.arguments["disc"] = self.root / "disc.iso"
        self.arguments["disc"].write_bytes(data)
        self.files["args"]["disc"] = {".": self.run.hash_file(self.arguments["disc"])}

    def disc_list(self, *names):
        """Make D: a list of .iso discs, one argument each, and list them."""
        self.plan["drives"]["D"] = {"arg": list(names), "how": "read-only", "options": "cdrom"}
        for name in names:
            path = self.root / f"{name}.iso"
            path.write_bytes(name.encode())
            self.arguments[name] = path
            self.files["args"][name] = {".": self.run.hash_file(path)}

    def test_a_list_of_discs_goes_on_one_drive_line_in_order(self):
        self.disc_list("disc2", "disc1", "disc3")
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        discs = " ".join(f'"{self.root / name}.iso"' for name in ("disc2", "disc1", "disc3"))
        self.assertIn(f"\nD={discs} cdrom\n", text)

    def test_a_list_of_discs_needs_a_read_only_cd_drive_of_images(self):
        for how, options in (
            ("overlay", "cdrom"),
            ("read-only", ""),
            ("copy", "cdrom"),
            ("read-only", "cdrom -label DISC"),
            ("read-only", 7),
        ):
            with self.case(how=how, options=options):
                self.disc_list("disc1", "disc2")
                self.plan["drives"]["D"] |= {"how": how, "options": options}
                self.refused("drive D: a list of discs needs read-only and cdrom, with no -label")
        for arg, why in (
            (["disc1"], "isn't a name or a list of two or more names"),
            (["disc1", "disc1"], "names a disc twice"),
        ):
            with self.case(arg=arg):
                self.disc_list("disc1", "disc2")
                self.plan["drives"]["D"]["arg"] = arg
                self.refused(why)
        with self.case(folder=True):
            self.disc_list("disc1", "disc2")
            self.arguments["disc2"] = self.root / "game"
            game = self.run.hash_file(self.root / "game" / "GAME.EXE")
            self.files["args"]["disc2"] = {"GAME.EXE": game}
            self.refused("drive D: game isn't an .iso, .cue, .b5t, .b6t or .mds")

    def test_a_swap_goes_to_the_emulator_with_the_input(self):
        self.disc_list("disc1", "disc2")
        swaps = [{"type": "swap"}, {"type": "swap", "drive": "D"}]
        self.plan["stops"][1]["input"] = [*swaps, {"type": "key", "key": "enter"}]
        self.complete()

    def test_a_swap_that_would_change_nothing_is_refused(self):
        with self.case(lists=False):
            self.plan["stops"][1]["input"].append({"type": "swap"})
            self.refused("a swap in a plan with no drive that has a list of discs")
        for drive in ("C", "E", "d", 3):
            with self.case(drive=drive):
                self.disc_list("disc1", "disc2")
                self.plan["stops"][1]["input"].append({"type": "swap", "drive": drive})
                self.refused(f"a swap of drive {drive!r}: the plan's drives with a list are ['D']")
        with self.case(field=True):
            self.disc_list("disc1", "disc2")
            self.plan["stops"][1]["input"].append({"type": "swap", "disc": 2})
            self.refused("a swap has an unknown 'disc'")

    def test_a_subchannel_file_next_to_an_iso_is_refused(self):
        for name in ("DISC.SUB", "disc.subcode"):
            with self.case(name=name):
                self.iso_drive(b"disc")
                (self.root / name).write_bytes(bytes(96))
                self.refused("disc.iso: subchannel files aren't supported")

    def test_an_iso_that_is_another_kind_of_image_is_refused(self):
        for data in (
            b"BWT5 STREAM SIGN" + bytes(4096),
            b"MEDIA DESCRIPTOR" + bytes(4096),
            b"[CloneCD]\r\nVersion=3\r\n",
            b"\xef\xbb\xbf\xef\xbb\xbf\r\n\t [clonecd] \r\n",
            b"\xc2\xa0\n" * 10000 + b"[CLONECD]",
        ):
            with self.case(data=data[:16]):
                self.iso_drive(data)
                self.refused("disc.iso: the emulator could read it as another kind of image")

    def test_an_iso_of_a_disc_is_accepted(self):
        # A name that isn't its own, and the signatures in other places.
        (self.root / "other.sub").write_bytes(bytes(96))
        data = bytes(0x8000) + b"\x01CD001\x01\0" + bytes(2040)
        self.iso_drive(data + b"BWT5 STREAM SIGN MEDIA DESCRIPTOR\n[CloneCD]\n")
        self.complete()

    def test_a_small_iso_that_could_be_a_cue_sheet_is_refused(self):
        sheet = b'FILE "other.bin" BINARY\n  TRACK 01 AUDIO\n'
        for name, data in (
            ("a sheet", sheet),
            ("a byte order mark", b"\xef\xbb\xbf" + sheet),
            ("quotes", b'""F"IL"E other.bin BINARY\r\n"track" 01 AUDIO'),
            ("spaces", b"\xc2\xa0file\xe3\x80\x80other.bin BINARY\n\xc2\x85TRACK\x0b01 AUDIO"),
            ("after a line of NULs", bytes(0x8000) + b"\n" + sheet),
            ("the longest sheet", sheet.ljust(0x10000)),
        ):
            with self.case(name=name):
                self.iso_drive(data)
                self.refused("disc.iso: the emulator could read it as another kind of image")

    def test_an_iso_that_cannot_be_a_cue_sheet_is_accepted(self):
        disc = bytes(0x8000) + b"\x01CD001\x01\0" + bytes(2040)
        sheet = b'\nFILE "other.bin" BINARY\n  TRACK 01 AUDIO\n'
        for name, data in (
            ("no FILE", disc + b"\nTRACK 01 AUDIO\nREM FILE\n"),
            ("no TRACK", disc + b"\nFILE other.bin BINARY\nTRACKS\n"),
            ("a longer file", (disc + sheet).ljust(0x10001, b"\0")),
        ):
            with self.case(name=name):
                self.iso_drive(data)
                self.complete()

    def test_drive_options_that_can_write_to_the_original_are_refused(self):
        for options in ("-inplace", "-boot", "hdd", "cdrom -inplace"):
            with self.subTest(options=options):
                self.plan["drives"]["C"]["options"] = options
                self.refused("options aren't supported")

    def test_drive_options_that_run_together_are_refused(self):
        self.plan["drives"]["C"]["options"] = "cdrom-label GAME"
        self.refused("options aren't supported")

    def test_a_cd_drive_s_pregap_can_be_unreadable(self):
        disc = bytes(0x8000) + b"\x01CD001\x01\0" + bytes(2040)
        for options in ("-pregap unreadable", "cdrom -pregap zeros", "-pregap unreadable cdrom"):
            with self.subTest(options=options):
                self.iso_drive(disc)
                self.plan["drives"]["D"]["options"] = options
                self.refused("options aren't supported")
        self.iso_drive(disc)
        self.plan["drives"]["D"]["options"] = "cdrom -pregap unreadable"
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        self.assertIn(f'\nD="{self.root / "disc.iso"}" cdrom -pregap unreadable\n', text)

    def test_a_list_of_discs_can_have_an_unreadable_pregap(self):
        self.disc_list("disc1", "disc2")
        self.plan["drives"]["D"]["options"] = "cdrom -pregap unreadable"
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        discs = " ".join(f'"{self.root / name}.iso"' for name in ("disc1", "disc2"))
        self.assertIn(f"\nD={discs} cdrom -pregap unreadable\n", text)

    def test_a_label_alone_is_an_option(self):
        self.plan["drives"]["C"]["options"] = "-label GAME"
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        self.assertIn(f'-overlay "{self.root / "work" / "run" / "overlay-C"}" -label GAME\n', text)

    def test_the_drives_are_added_however_autoexec_is_spaced(self):
        self.conf = CONFIG.replace("[autoexec]", "[\tAutoexec ]")
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        self.assertIn("[drives]\nC=", text.split("[\tAutoexec ]")[0])

    def test_a_rom_argument_replaces_the_empty_folder(self):
        (self.root / "roms").mkdir()
        (self.root / "roms" / "AWE32.RAW").write_bytes(b"rom")
        self.arguments["awe32rom"] = self.root / "roms"
        rom = self.run.hash_file(self.root / "roms" / "AWE32.RAW")
        self.files["args"]["awe32rom"] = {"AWE32.RAW": rom}
        self.complete()
        text = (self.root / "work" / "a" / "run.conf").read_text("utf-8")
        self.assertIn(f"awe32rom={self.root / 'roms'}\n", text)

    def test_a_launch_section_has_the_machine_s_paths(self):
        launch = "[launch]\ngame=C:\\GAME\\G.EXE\npatch=D:\\P.EXE /S\n"
        self.run.check_config(CONFIG + launch, "hidden")

    def test_a_configuration_that_is_not_portable_is_refused(self):
        for old, new, why in (
            ("machine=", "screenshots=C:/pictures\nmachine=", "host path"),
            ("machine=", "screenshots=pictures\\new\nmachine=", "host path"),
            ("machine=", "screenshots=~\nmachine=", "host path"),
            ("[autoexec]", "[drives]\nD=disc\n[autoexec]", "has [drives]"),
            ("[autoexec]", "[ DRIVES ]\nD=disc\n[autoexec]", "has [drives]"),
            ("# Ours.\n", chr(0xFEFF) + "[drives]\nD=disc\n", "has a byte order mark"),
            ("keyboard_layout=us\n", "", "keyboard_layout isn't set"),
            ("keyboard_layout=us", "keyboard_layout=us\nkeyboard_layout=Auto", "is auto"),
            ("[emulator]\nkey", "[shell]\nkey", "keyboard_layout isn't set"),
            ("renderer=opengl\n", "", "whether it draws the 3D card"),
            ("renderer=opengl", "renderer=auto", "whether it draws the 3D card"),
            ("svga_toadforce\nrenderer=opengl", "svga_s3\nvoodoo=true", "draws the 3D card"),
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

    def test_a_scene_with_a_list_of_its_own_uses_it(self):
        own = json.dumps(self.files)
        self.files = {"args": {"game": {"GAME.EXE": "0" * 32}}}
        self.refused("game:GAME.EXE is ")
        scene = self.root / "scene" / "plan.files.json"
        scene.write_text(own, encoding="utf-8")
        result = self.complete()
        self.assertEqual(result["same"]["files"], self.run.hash_file(scene))

    def test_a_scene_list_is_named_after_its_plan(self):
        folder = self.root / "scene"
        for plan in ("intro.plan.json", "intro.json"):
            with self.subTest(plan=plan):
                self.assertEqual(self.run.scene_files(folder / plan), folder / "files.json")
                own = folder / "intro.files.json"
                own.write_text("{}", encoding="utf-8")
                self.assertEqual(self.run.scene_files(folder / plan), own)
                own.unlink()

    def test_a_refusal_names_the_scene_list(self):
        scene = self.root / "scene" / "plan.files.json"
        scene.write_text(json.dumps({"args": []}), encoding="utf-8")
        self.refused("args in plan.files.json isn't an object")

    def test_a_listed_file_is_found_in_any_case(self):
        (self.root / "game" / "Data").mkdir()
        (self.root / "game" / "Data" / "Maps.dat").write_bytes(b"maps")
        maps = self.run.hash_file(self.root / "game" / "Data" / "Maps.dat")
        self.files["args"]["game"]["DATA/MAPS.DAT"] = maps
        self.assertEqual(self.complete()["same"]["inputs"]["game:DATA/MAPS.DAT"], maps)

    def test_a_file_that_must_not_be_there_is_found_in_any_case(self):
        (self.root / "game" / "OpenGL32.dll").write_bytes(b"one")
        self.refused("game:OPENGL32.DLL is ")

    def test_a_listed_file_in_two_cases_is_refused(self):
        (self.root / "game" / "game.exe").write_bytes(b"game")
        if len(os.listdir(self.root / "game")) == 2:
            self.skipTest("this file system doesn't tell cases apart")
        self.refused("game:GAME.EXE: GAME.EXE is there more than once")

    def test_a_listed_file_whose_folder_is_there_in_two_cases_is_refused(self):
        (self.root / "game" / "Data").mkdir()
        (self.root / "game" / "DATA").mkdir(exist_ok=True)
        if len(os.listdir(self.root / "game")) == 3:
            self.skipTest("this file system doesn't tell cases apart")
        # Only one of the folders has the file.
        (self.root / "game" / "DATA" / "MAPS.DAT").write_bytes(b"maps")
        maps = self.run.hash_file(self.root / "game" / "DATA" / "MAPS.DAT")
        for value in (maps, None):
            with self.subTest(value=value):
                self.files["args"]["game"]["DATA/MAPS.DAT"] = value
                self.refused("game:DATA/MAPS.DAT: DATA is there more than once")

    def test_two_names_that_differ_only_in_case_are_refused(self):
        # As the two tests above, on a file system that can't have both.
        game = self.root / "game"
        both = mock.patch.object(
            pathlib.Path, "iterdir", lambda _: iter([game / "Data", game / "DATA"])
        )
        with both, self.assertRaisesRegex(self.run.Refused, "game: DATA is there more than once"):
            self.run.in_any_case(game, "DATA/MAPS.DAT", "game")

    def test_a_listed_name_that_is_not_ascii_is_refused(self):
        self.files["args"]["game"] = {chr(0xE9) + ".DAT": None}
        self.refused("isn't ASCII")

    def test_a_kelvin_sign_is_not_a_k(self):
        game = self.root / "game"
        names = [game / f"{chr(0x212A)}.DAT"]
        with mock.patch.object(pathlib.Path, "iterdir", lambda _: iter(names)):
            self.assertIsNone(self.run.in_any_case(game, "K.DAT", "game"))

    def test_a_rom_in_another_case_is_refused(self):
        roms = self.root / "roms"
        roms.mkdir()
        (roms / "awe32.raw").write_bytes(b"rom")
        rom = self.run.hash_file(roms / "awe32.raw")
        listed = {"awe32.raw": rom, "other.raw": None}
        found = self.run.check_files({"args": {"awe32rom": listed}}, {"awe32rom": roms})
        self.assertEqual(found, {"awe32rom:awe32.raw": rom, "awe32rom:other.raw": None})
        for expected in (rom, None):
            files = {"args": {"awe32rom": {"AWE32.RAW": expected}}}
            with self.subTest(expected=expected):
                with self.assertRaisesRegex(self.run.Refused, "is there in another case"):
                    self.run.check_files(files, {"awe32rom": roms})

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

    def test_a_configuration_that_is_not_utf_8_is_refused(self):
        check = self.run.check_config
        self.run.check_config = None
        read = pathlib.Path.read_text

        def bad(path, *args, **keys):
            if path.suffix == ".conf":
                return b"\xff".decode("utf-8")
            return read(path, *args, **keys)

        with mock.patch.object(pathlib.Path, "read_text", bad):
            self.refused("gl.conf: ")
        self.run.check_config = check

    def test_a_file_error_before_the_emulator_starts_exits_with_20(self):
        self.plan["drives"]["C"]["how"] = "copy"
        broken = mock.patch.object(self.run.shutil, "copytree", side_effect=OSError("full"))
        with broken:
            code, text = self.play()
        self.assertEqual((code, self.command), (20, None), text)
        self.assertIn("refused: full", text)

    def test_an_emulator_that_cannot_start_exits_with_20(self):
        with mock.patch.object(self.run, "spawn", side_effect=OSError("not a program")):
            code, text = self.play()
        self.assertEqual(code, 20, text)
        self.assertIn("refused: not a program", text)
        self.assertEqual(os.listdir(self.root / "work"), ["run"])

    def test_a_file_error_after_the_run_exits_with_21(self):
        listing, calls = self.run.listing, []

        def fails(args):
            calls.append(args)
            if len(calls) > 1:
                raise OSError("gone")
            return listing(args)

        with mock.patch.object(self.run, "listing", fails):
            self.incomplete("gone")

    def test_result_json_that_cannot_be_written_exits_with_21(self):
        write = self.run.write_json

        def fails(path, value):
            if path.name == "result.json":
                raise OSError("full")
            write(path, value)

        with mock.patch.object(self.run, "write_json", fails):
            code, text = self.play()
        self.assertEqual(code, 21, text)
        self.assertIn("incomplete: full", text)

    def test_an_odd_reply_to_quit_still_ends_the_emulator(self):
        self.incomplete("didn't quit when asked", bad_quit=True)

    def test_a_files_json_with_mistakes_is_refused(self):
        game = self.files["args"]["game"]
        for files, why in (
            ({"args": []}, "args in files.json isn't an object"),
            ({"args": {"game": {"GAME.EXE": "0"}}}, "isn't an XXH3-128 or null"),
            ({"args": {"game": ["GAME.EXE"]}}, "game in files.json isn't an object"),
            ({"args": {"game": game, "disc": {".": None}}}, "--arg disc=PATH is missing"),
            ({"args": {"game": game}, "glide": {"X.OVL": None}}, "isn't a Glide overlay"),
        ):
            with self.subTest(why=why):
                self.files = files
                self.refused(why)

    def test_a_path_in_an_argument_that_is_a_file_is_refused(self):
        options = {"how": "read-only", "options": "cdrom"}
        self.plan["drives"]["D"] = {"arg": "disc", **options}
        self.arguments["disc"] = self.root / "disc.iso"
        self.files["args"]["disc"] = {"X": None}
        self.refused("--arg disc isn't a folder")

    def test_a_quote_in_a_path_is_refused(self):
        for path in ('a"b', "a\nb"):
            with self.assertRaisesRegex(self.run.Refused, "has a quote"):
                self.run.quoted(path)

    def test_an_emulator_that_is_not_there_is_refused(self):
        self.refused("isn't a file", exe="none")

    def test_a_work_folder_that_is_not_there_is_refused(self):
        self.refused("isn't a folder", extra=("--work", str(self.root / "none")))

    def test_a_setup_without_a_configuration_is_refused(self):
        self.plan["setups"]["other"] = self.plan["setups"]["gl"]
        self.refused("other.conf is missing", extra=("--setup", "other"))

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

    def test_a_rename_never_replaces_a_folder(self):
        old, new = self.root / "work" / "run", self.root / "work" / "a"
        old.mkdir()
        new.mkdir()
        with mock.patch.object(self.run.time, "sleep"):
            with self.assertRaisesRegex(self.run.Incomplete, " exists$"):
                self.run.rename(old, new)
        self.assertTrue(old.is_dir() and new.is_dir())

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
        code = [{"type": "key", "scancode": 58}]
        wait = {"type": "wait_text", "text": "Menu", "label": "menu"}
        waited = [{"ms": 5, "input": [wait]}]
        after = {"wait": "menu", "ms": 0, "limit_ms": 900}
        for change, why in (
            (lambda plan: plan.update(folders={}), "unknown 'folders'"),
            (lambda plan: plan["setups"]["gl"].pop("answers"), "has no 'answers'"),
            (lambda plan: plan.update(answers={}), "each setup has its own instead"),
            (lambda plan: plan.update(start_time=5), "start_time"),
            (lambda plan: plan["drives"].pop("C"), "no drive C"),
            (lambda plan: plan.update(click_settle_ms=-1), "click_settle_ms"),
            (lambda plan: plan.update(click_settle_ms=50.0), "click_settle_ms"),
            (lambda plan: plan["drives"]["C"].update(how="write"), "overlay, copy or read-only"),
            (lambda plan: plan["setups"]["gl"].update(window="shown"), "hidden or none"),
            (
                lambda plan: plan["setups"]["gl"]["answers"].update({"http://x": ["a"]}),
                "isn't a request",
            ),
            (
                lambda plan: plan["setups"]["gl"]["answers"].update(
                    {"/api/status?reset_peak=true": ["audio.peak"]}
                ),
                "an answer can't reset the audio peak",
            ),
            (stops(), "no stops"),
            (stops({"ms": 0}), "stop 0 isn't"),
            (stops({"ms": 5}, {"ms": 5}), "stop 5 isn't a number after 5"),
            (stops({"ms": 5, "break": spot}), "one of ms, break or after"),
            (stops({"ms": 5, "after": after}), "one of ms, break or after"),
            (stops(*waited, {"after": {**after, "wait": "later"}}), "no earlier stop's input"),
            (stops({"after": after}), "no earlier stop's input"),
            (stops(*waited, {"after": {**after, "wait": ["menu"]}}), "no earlier stop's input"),
            (
                stops(*waited, {"after": {**after, "ms": 5}}, {"after": {**after, "ms": 5}}),
                "the stop after 'menu' isn't after 5 ms",
            ),
            (stops(*waited, {"after": {**after, "ms": -1}}), "ms isn't 0 or more"),
            (stops(*waited, {"after": {**after, "ms": True}}), "ms isn't 0 or more"),
            (stops(*waited, {"after": {"wait": "menu", "ms": 0}}), "has no 'limit_ms'"),
            (stops(*waited, {"after": {**after, "limit_ms": 5}}), "stop 5 isn't a number after 5"),
            (stops({"ms": 5, "input": [{"type": "wait_mode"}]}, {"ms": 6}), "needs a label"),
            (stops({"ms": 5, "input": [{**wait, "label": "A b"}]}, {"ms": 6}), "needs a label"),
            (stops({"ms": 5, "input": [wait, wait]}, {"ms": 6}), "two waits have the label"),
            (
                stops({"ms": 5, "input": [wait]}, {"ms": 6, "input": [wait]}, {"ms": 7}),
                "two waits have the label",
            ),
            (stops({"break": {**spot, "code": "558b"}}), "code isn't upper case hex"),
            (stops({"break": {**spot, "host_s": 0}}), "host_s isn't a number"),
            (stops({"break": {**spot, "lin": 5}}), "lin isn't"),
            (stops({"ms": 5, "shot": "../a"}), "isn't a new name"),
            (stops({"ms": 5, "shot": "a"}, {"ms": 6, "shot": "a"}), "isn't a new name"),
            (stops({"ms": 5, "input": [{}]}), "the last stop has input"),
            (stops({"ms": 5, "input": key}, {"ms": 6}), "presses Caps Lock an odd number"),
            (
                stops({"ms": 5, "input": key + [{**key[0], "action": "down"}]}, {"ms": 6}),
                "only as a plain key event or scan code",
            ),
            (
                stops({"ms": 5, "input": key + [{**key[0], "mods": ["shift"]}]}, {"ms": 6}),
                "only as a plain key event or scan code",
            ),
            (stops({"ms": 5, "input": code}, {"ms": 6}), "presses Caps Lock an odd number"),
            (
                stops({"ms": 5, "input": code + [{**code[0], "mods": ["alt"]}]}, {"ms": 6}),
                "only as a plain key event or scan code",
            ),
            (stops({"ms": 5, "input": {}}, {"ms": 6}), "isn't a list of events"),
            (stops(5), "a stop isn't an object"),
            (lambda plan: plan.update(setups={}), "no setup 'gl'"),
            (lambda plan: plan["setups"]["gl"].update(answers=[]), "answers isn't an object"),
            (lambda plan: plan["drives"].update({"DD": {}}), "isn't a letter"),
            (lambda plan: plan["drives"]["C"].update(arg="Game"), "arg isn't a name"),
            (lambda plan: plan["drives"]["C"].update(arg="awe32rom"), "is a ROM's"),
            (lambda plan: plan["setups"].update({"GL": {}}), "'GL' isn't a name"),
            (
                lambda plan: plan["setups"]["gl"].update(audio_peak=1),
                "audio_peak isn't a bool",
            ),
            (lambda plan: plan["setups"]["gl"].update(renderer="x"), "[PATH, VALUE]"),
            (
                lambda plan: plan["setups"]["gl"]["answers"].update({"/api/stats": []}),
                "has no paths",
            ),
        ):
            with self.subTest(why=why):
                self.plan, saved = json.loads(json.dumps(self.plan)), self.plan
                change(self.plan)
                self.refused(why)
                self.plan = saved


class AudioPeak(Tools):
    def test_each_stop_saves_the_peak_since_the_stop_before(self):
        # The answers ask for the status too, in the same pause, and see
        # the same value. The fake's peak of 5 from before the startup
        # pause doesn't count.
        setup = self.plan["setups"]["gl"]
        setup["audio_peak"] = True
        setup["answers"] = {"/api/status": ["audio.peak"]}
        result = self.complete(peaks=[3, 0, 32768])
        self.assertEqual(result["audio_peak_reset"], "on_request")
        self.assertEqual([stop["audio_peak"] for stop in result["stops"]], [3, 0, 32768])
        run = self.compare.Run(self.root / "work" / "a")
        named = [run.named(stop)[("/api/status", "audio.peak")] for stop in run.result["stops"]]
        self.assertEqual(named, [3, 0, 32768])

    def test_a_build_that_resets_at_every_read_gives_the_same_peaks(self):
        # Its window ends at the stop's first status, so the answers read
        # 0, and the run says how its build resets.
        setup = self.plan["setups"]["gl"]
        setup["audio_peak"] = True
        setup["answers"] = {"/api/status": ["audio.peak"]}
        result = self.complete(peaks=[3, 0, 32768], every_read=True)
        self.assertEqual(result["audio_peak_reset"], "every_read")
        self.assertEqual([stop["audio_peak"] for stop in result["stops"]], [3, 0, 32768])
        run = self.compare.Run(self.root / "work" / "a")
        named = [run.named(stop)[("/api/status", "audio.peak")] for stop in run.result["stops"]]
        self.assertEqual(named, [0, 0, 0])

    def test_a_build_that_resets_at_every_read_is_named(self):
        code, text = self.compare_peaks([1, 2, 3], [1, 2, 3], every_read=True)
        self.assertEqual(code, 0, text)
        self.assertIn("a: its build sets the audio peak back to 0 at every /api/status", text)
        self.assertNotIn("b: its build", text)

    def test_a_breakpoints_stop_saves_its_peak(self):
        spot = {"lin": "00401000", "code": "558B", "limit_ms": 2500, "host_s": 5}
        self.plan["stops"][1] = {"break": spot}
        self.plan["setups"]["gl"]["audio_peak"] = True
        result = self.complete(peaks=[7, 8, 9])
        self.assertEqual([stop["audio_peak"] for stop in result["stops"]], [7, 8, 9])

    def test_the_requests_are_the_same_without_it(self):
        # Their paths, in order, but not their bodies. The plan has each
        # kind of stop, and the answers ask for the status again.
        spot = {"lin": "00401000", "code": "558B", "limit_ms": 2500, "host_s": 5}
        self.plan["stops"][1] = {"break": spot, "input": [{"type": "key", "key": "enter"}]}
        requests = []
        for name, value in (("a", None), ("b", False), ("c", True)):
            if value is not None:
                self.plan["setups"]["gl"]["audio_peak"] = value
            log = self.root / f"requests-{name}.txt"
            stops = self.complete(name, peaks=[1, 2, 3], requests=str(log))["stops"]
            saved = [stop.get("audio_peak") for stop in stops]
            self.assertEqual(saved, [1, 2, 3] if value else [None] * 3)
            self.assertEqual(["audio_peak" in stop for stop in stops], [value is True] * 3)
            requests.append(log.read_text("utf-8").splitlines())
        # Three at the startup pause, then each stop's and its answers',
        # and a reset at the end of each pause.
        self.assertEqual(requests[0].count("GET /api/status HTTP/1.1"), 3 + 2 * 3)
        reset = "GET /api/status?reset_peak=true HTTP/1.1"
        self.assertEqual(requests[0].count(reset), 1 + 3)
        self.assertIn("POST /api/breakpoints HTTP/1.1", requests[0])
        self.assertEqual(requests[0], requests[1])
        self.assertEqual(requests[0], requests[2])

    def test_a_peak_that_is_not_a_level_stops_the_run(self):
        self.plan["setups"]["gl"]["audio_peak"] = True
        for name, peak in (("a", None), ("b", True), ("c", -1), ("d", 32769), ("e", 0.5)):
            with self.subTest(peak=peak):
                code, text = self.play(name, peaks=[peak, 0, 0])
                self.assertEqual(code, 21, text)
                self.assertIn("stop 0: audio.peak is", text)

    def test_a_missing_peak_stops_only_a_run_that_saves_it(self):
        self.complete("off", no_peak=True)
        self.plan["setups"]["gl"]["audio_peak"] = True
        self.incomplete("there is no audio.peak", no_peak=True)

    def compare_peaks(self, a, b, every_read=False):
        self.plan["setups"]["gl"]["audio_peak"] = True
        self.complete("a", peaks=a, every_read=every_read)
        self.complete("b", exe="branch", peaks=b)
        return self.compared()

    def test_peaks_that_are_the_same(self):
        code, text = self.compare_peaks([1, 2, 3], [1, 2, 3])
        self.assertEqual(code, 0, text)
        self.assertIn("Audio peaks: 0 of 3 stops differ.", text)
        self.assertNotIn("its build sets", text)

    def test_only_a_peak_differs(self):
        code, text = self.compare_peaks([0, 2, 3], [1, 2, 3])
        self.assertEqual(code, 22, text)
        self.assertIn("stop 0 (1000000000 ns): audio peak: 0 and 1", text)
        self.assertIn("Machine's results: 0 of 3 stops differ.", text)
        self.assertIn("Audio peaks: 1 of 3 stops differ.", text)

    def test_a_peak_that_only_one_run_has(self):
        self.complete("a", peaks=[1, 2, 3])
        self.complete("b", exe="branch", peaks=[1, 2, 3])
        for name in ("a", "b"):
            with self.subTest(name=name):
                saved = self.result(name)
                self.edit(lambda result: [s.update(audio_peak=2) for s in result["stops"]], name)
                code, text = self.compared()
                self.assertEqual(code, 21, text)
                self.assertIn("only one run has stop 0's audio peak", text)
                self.edit(lambda result: (result.clear(), result.update(saved)), name)

    def test_a_peak_at_only_some_stops(self):
        code, text = self.compare_peaks([1, 2, 3], [1, 2, 3])
        self.assertEqual(code, 0, text)
        for name in ("b", "a"):  # First one run lacks it, then both do.
            self.edit(lambda result: result["stops"][1].pop("audio_peak"), name)
            code, text = self.compared()
            self.assertEqual(code, 21, text)
            self.assertIn("only some stops have an audio peak", text)
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 21, text)
        self.assertIn("only some stops have an audio peak", text)

    def test_nothing_is_printed_about_peaks_without_them(self):
        self.complete("a", peaks=[1, 2, 3])
        self.complete("b", exe="branch", peaks=[4, 5, 6])
        code, text = self.compared()
        self.assertEqual(code, 0, text)
        self.assertNotIn("peak", text.lower())
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 0, text)
        self.assertNotIn("peak", text.lower())

    def test_the_table_has_the_peaks(self):
        self.plan["setups"]["gl"]["audio_peak"] = True
        self.complete(peaks=[1, 2, 3])
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 0, text)
        rows = text.splitlines()
        self.assertTrue(rows[0].endswith("| Named answers | Audio peak |"), rows[0])
        self.assertEqual(rows[1], "|---|---|---|---|---|---|")
        ends = [row.rsplit("|", 2)[1] for row in rows[2:]]
        self.assertEqual(ends, [" 1 ", " 2 ", " 3 "])


class Waits(Tools):
    """Input that waits for the machine, and stops after a wait. The fake
    meets each wait 100 ms after the one before it, or after the input
    point that starts its batch, unless the faults say otherwise."""

    def setUp(self):
        super().setUp()
        menu = {"type": "wait_text", "text": "Menu", "label": "menu"}
        self.plan["stops"][0]["input"] = [menu, {"type": "key", "key": "enter"}]
        self.plan["stops"][1] = {
            "after": {"wait": "menu", "ms": 500, "limit_ms": 2500},
            "shot": "menu",
            "input": [{"type": "wait_mode", "label": "game"}, {"type": "key", "key": "space"}],
        }

    def test_the_waits_and_a_stop_after_one(self):
        result = self.complete()
        # Sent at 1000 ms: the first input point is at 1010 ms.
        menu_ns = 1110 * MS
        game_ns = 1720 * MS
        menu = {"label": "menu", "stop": 0, "event": "wait_text", "ns": menu_ns}
        game = {"label": "game", "stop": 1, "event": "wait_mode", "ns": game_ns}
        menu |= {"icount": menu_ns // 10, "waited_ms": 100}
        game |= {"icount": game_ns // 10, "waited_ms": 100}
        self.assertEqual(result["waits"], [menu, game])
        self.assertEqual(result["screens_checked"], 1)
        stop = result["stops"][1]
        self.assertEqual(stop["after"], {"wait": "menu", "ms": 500})
        times = (stop["planned_ms"], stop["target_ms"], stop["ns"])
        self.assertEqual(times, (None, 1610, 1610 * MS))
        self.assertEqual([i["delivered_ns"] for i in result["inputs"]], [menu_ns, 1720 * MS])

    def test_a_stop_at_the_wait(self):
        self.plan["stops"][1]["after"]["ms"] = 0
        self.assertEqual(self.complete()["stops"][1]["ns"], 1110 * MS)

    def test_the_journal_is_read_at_each_stop(self):
        log = self.root / "requests.txt"
        self.complete(requests=str(log))
        lines = log.read_text("utf-8").splitlines()
        journal = "GET /api/journal?after={}&type=wait_met&limit=1000 HTTP/1.1"
        self.assertEqual(lines.count(journal.format(0)), 2)
        self.assertIn(journal.format(1), lines)
        self.assertIn("POST /api/control/resume HTTP/1.1", lines)

    def test_a_stop_after_a_wait_met_before_the_stop_before(self):
        # Met at 1110 ms, before the stop at 1500: the stop after it is a
        # timed one at 1110 + 800 ms.
        stops = self.plan["stops"]
        stops[1]["after"]["ms"] = 800
        stops.insert(1, {"ms": 1500})
        result = self.complete()
        self.assertEqual(result["stops"][2]["ns"], 1910 * MS)
        self.assertEqual(result["stops"][2]["target_ms"], 1910)

    def test_a_stop_after_a_wait_that_has_passed(self):
        self.plan["stops"][1]["after"]["ms"] = 100
        self.plan["stops"].insert(1, {"ms": 1500})
        self.incomplete("stop 1210 had already passed")

    def test_a_wait_not_met_by_the_limit(self):
        self.incomplete("the stop after 'menu' didn't come by 2500 ms", waits={"menu": 2000})

    def test_a_stop_after_a_wait_past_the_limit(self):
        self.plan["stops"][1]["after"]["ms"] = 1490
        self.incomplete("the stop after 'menu' didn't come by 2500 ms")

    def test_a_wait_that_times_out_names_the_wait(self):
        self.plan["stops"][0]["input"][0]["timeout_ms"] = 300
        self.incomplete(
            "the input of stop 0 failed: wait_timeout: wait_text 'menu' (event 0) not met",
            timeouts=["menu"],
        )

    def test_a_wait_that_times_out_before_a_timed_stop(self):
        self.plan["stops"][1] = {"ms": 2000}
        self.plan["stops"][0]["input"][0]["timeout_ms"] = 300
        self.incomplete(
            "the input of stop 0 failed: wait_timeout: wait_text 'menu' (event 0) not met"
            " within 300 ms",
            timeouts=["menu"],
        )

    def test_a_late_or_another_stop_after_a_wait(self):
        for faults, why in (
            ({"late": {"2": 201 * MS}}, "the stop after 'menu' was over 200 ms late"),
            ({"wait_reason": "breakpoint"}, "the machine stopped for 'breakpoint'"),
            ({"not_queued": True}, "until_wait: no wait labelled"),
            ({"journal_gone": True}, "410"),
        ):
            with self.case(why=why):
                self.incomplete(why, **faults)

    def test_a_plan_without_waits_asks_the_journal_nothing(self):
        self.plan["stops"][0].pop("input")
        self.plan["stops"][1] = {"ms": 2000, "input": [{"type": "key", "key": "enter"}]}
        log = self.root / "requests.txt"
        self.assertEqual(self.complete(requests=str(log))["waits"], [])
        self.assertNotIn("journal", log.read_text("utf-8"))

    def test_a_wait_without_its_stop(self):
        self.plan["stops"][1] = {"ms": 2000}
        self.plan["stops"][0]["input"].append({"type": "wait_mode", "label": "later"})
        # Met at 1210 ms, and the input is delivered with it.
        self.assertEqual([w["label"] for w in self.complete()["waits"]], ["menu", "later"])

    def compare_waits(self, change):
        self.complete("a", exe="main")
        self.complete("b", exe="branch")
        self.edit(change)
        return self.call(self.compare, [str(self.root / "work" / n) for n in ("a", "b")])

    def test_compare_identical_waits(self):
        code, text = self.compare_waits(lambda result: None)
        self.assertEqual(code, 0, text)
        self.assertIn("wait menu: met at 1110000000 and 1110000000 ns, shift +0 ns", text)
        self.assertIn("Waits: 0 of 2 met at other times.", text)

    def test_compare_waits_that_shift(self):
        # The second build meets "menu" 30 ms later, and runs the same after
        # it: only the waits and the timed stops differ.
        def later(result):
            shift = 30 * MS
            for wait in result["waits"]:
                wait["ns"] += shift
                wait["icount"] += 7
            stop = result["stops"][1]
            stop["ns"] += shift
            stop["icount"] += 7
            for entry in result["inputs"]:
                entry["delivered_ns"] += shift
            result["inputs"][1]["sent_ns"] += shift

        code, text = self.compare_waits(later)
        self.assertEqual(code, 22, text)
        self.assertIn(
            "wait menu: met at 1110000000 and 1140000000 ns, shift +30000000 ns (+30.000 ms), "
            "+7 instructions",
            text,
        )
        self.assertIn("Waits: 2 of 2 met at other times.", text)
        self.assertIn("Machine's results: 0 of 3 stops differ.", text)
        self.assertIn("The inputs' times differ.", text)
        self.assertIn("inputs (stop, sent ns, delivered ns): [(0, 1000000000, 1110000000)", text)

    def test_compare_a_stop_that_differs_after_its_wait(self):
        code, text = self.compare_waits(lambda result: result["stops"][1].update(icount=5))
        self.assertEqual(code, 22, text)
        self.assertIn(
            "stop 1 (menu+500, 1610000000 and 1610000000 ns): icount since the wait: 50000000 and"
            " -110999995",
            text,
        )

    def test_compare_a_wait_that_one_run_lacks(self):
        def lacks(result):
            result["waits"].pop()

        code, text = self.compare_waits(lacks)
        self.assertEqual(code, 22, text)
        self.assertIn("wait game: met only in the first run", text)

    def test_compare_a_stop_after_a_wait_that_was_not_met(self):
        code, text = self.compare_waits(lambda result: result["waits"].pop(0))
        self.assertEqual(code, 21, text)
        self.assertIn("a stop after 'menu', which wasn't met", text)

    def test_the_table_of_waits(self):
        self.complete()
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 0, text)
        rows = text.splitlines()
        self.assertTrue(rows[3].startswith("| menu+500 | 1610000000 | 161000000 |"), rows[3])
        header = "| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |"
        self.assertEqual(rows[6], header)
        self.assertEqual(rows[8], "| menu | wait_text | 1110000000 | 111000000 | 100 |")
        self.assertEqual(rows[9], "| game | wait_mode | 1720000000 | 172000000 | 100 |")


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
        log = self.root / "requests.txt"
        self.incomplete("stopped for 'time'", not_hit=True, requests=str(log))
        requests = log.read_text("utf-8").splitlines()
        deleted = [line.split()[1] for line in requests if line.startswith("DELETE ")]
        self.assertEqual(deleted, ["/api/breakpoints?addr=lin:00401000"])

    def test_a_breakpoint_that_stays_stops_the_run(self):
        self.incomplete("is still there", stays=True)

    def test_another_breakpoint_stops_the_run(self):
        self.incomplete("there is another breakpoint", other_breakpoint=True)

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

    def test_an_unknown_folder_of_the_emulator_stops_the_run(self):
        self.files["glide"] = {"GLIDE2X.OVL": None}
        with mock.patch.object(self.run, "emulator_folder", return_value=None):
            self.incomplete("own folder is unknown", card="voodoo1")

    def test_a_portable_emulator_has_its_own_folder(self):
        (self.root / "main" / "rust-dos.conf").write_text("", encoding="utf-8")
        exe = self.root / "main" / "rust-dos"
        self.assertEqual(self.run.emulator_folder(exe), self.root / "main")

    def test_a_relative_folder_of_the_user_is_not_taken_on_linux(self):
        exe = self.root / "main" / "rust-dos"
        (self.root / "main" / "rust-dos.conf").unlink(missing_ok=True)
        linux = mock.patch.object(self.run.sys, "platform", "linux")
        with linux, mock.patch.dict(os.environ, {"XDG_CONFIG_HOME": "user"}):
            folder = self.run.emulator_folder(exe)
        self.assertEqual(folder, pathlib.Path.home() / ".config" / "rust-dos")


class StateCache(Tools):
    """The cache of save states (docs/test-resources.md, "Save states").
    The fake's state file holds its time and count."""

    def setUp(self):
        super().setUp()
        self.cache = self.root / "cache"
        self.cache.mkdir()
        sdl = self.root / "SDL3.dll"
        sdl.write_bytes(b"sdl")
        patch = mock.patch.object(self.run, "loaded_sdl", return_value=[str(sdl)])
        patch.start()
        self.addCleanup(patch.stop)
        # A cache that the machine names mustn't take these runs' states.
        environment = mock.patch.dict(os.environ)
        environment.start()
        self.addCleanup(environment.stop)
        os.environ.pop(self.run.CACHE_ENV, None)

    def cached(self, name="a", exe="main", extra=(), at=1, **faults):
        args = ["--state-at", str(at), "--state-cache", str(self.cache), *extra]
        code, text = self.play(name, exe, args, **faults)
        self.assertEqual(code, 0, text)
        return self.result(name)

    def entries(self):
        return sorted(p.name for p in self.cache.glob("*/host-*"))

    def test_the_first_run_makes_the_state_and_the_next_starts_from_it(self):
        made = self.cached("a")
        self.assertEqual(made["same"]["start"], "power-on")
        self.assertEqual(
            made["cache"], {"state_at": 1, "used": False, "made": True, "why": None}
        )
        [entry] = self.entries()
        self.assertTrue(entry.startswith("host-"), entry)
        used = self.cached("b")
        self.assertEqual(used["same"]["start"], {"state_at": 1})
        self.assertEqual(used["cache"]["used"], True)
        self.assertEqual([s["planned_ms"] for s in used["stops"]], [2000, 3000])
        # The stops it plays are the power-on run's.
        plain = [(s["ns"], s["icount"], s.get("shot")) for s in made["stops"][1:]]
        self.assertEqual([(s["ns"], s["icount"], s.get("shot")) for s in used["stops"]], plain)
        # The input of the stop of the save is sent after the load.
        sent = [(i["stop"], i["sent_ns"], i["delivered_ns"]) for i in made["inputs"]]
        self.assertEqual(
            [(i["stop"], i["sent_ns"], i["delivered_ns"]) for i in used["inputs"]], sent
        )
        self.assertEqual(used["same"]["locks_cleared_ns"], made["same"]["locks_cleared_ns"])
        self.assertEqual(self.entries(), [entry])

    def test_a_state_at_the_first_stop_is_used(self):
        extra = ["--state-at", "0", "--state-cache", str(self.cache)]
        code, text = self.play("a", extra=extra)
        self.assertEqual(code, 0, text)
        self.assertTrue(self.result("a")["cache"]["made"], self.result("a")["cache"])
        code, text = self.play("b", extra=extra)
        self.assertEqual(code, 0, text)
        used = self.result("b")
        self.assertEqual(used["same"]["start"], {"state_at": 0})
        self.assertEqual([s["planned_ms"] for s in used["stops"]], [1000, 2000, 3000])
        self.assertEqual(used["stops_before"], [])

    def test_a_check_that_fails_to_run_costs_only_the_state(self):
        def broken(run_, cache):
            raise OSError("the check's folder can't be made")

        with mock.patch.object(self.run, "check_state", broken):
            made = self.cached("a")
        self.assertEqual(made["status"], "complete")
        self.assertEqual(made["cache"]["made"], False)
        self.assertIn("can't be kept", made["cache"]["why"])
        self.assertEqual(list(self.cache.glob("*/*")), [])

    def test_another_roms_folder_makes_its_own(self):
        rom = self.run.hash_file(self.root / "game" / "GAME.EXE")
        self.files["args"]["awe32rom"] = {"GAME.EXE": rom}
        self.arguments["awe32rom"] = self.root / "game"
        self.cached("a")
        # The same files, with the same sizes and times, in another folder.
        other = self.root / "roms"
        shutil.copytree(self.root / "game", other)
        self.arguments["awe32rom"] = other
        moved = self.cached("b")
        self.assertEqual(moved["same"]["start"], "power-on")
        self.assertTrue(moved["cache"]["made"], moved["cache"])

    def test_the_load_names_the_runs_folders_and_has_the_checks_on(self):
        self.cached("a")
        bodies = self.root / "bodies.txt"
        self.cached("b", bodies=str(bodies))
        [load] = [json.loads(line) for line in bodies.read_text("utf-8").splitlines()]
        self.assertEqual(load["action"], "load")
        self.assertIs(load["strict_match"], True)
        self.assertIs(load["check_files"], True)
        self.assertEqual(load["folders"], {"C": str(self.root / "game")})
        run = self.root / "work" / "run"
        self.assertEqual(load["overlays"], {"C": str(run / "state-overlay-C")})

    def test_the_save_has_the_checks_on(self):
        bodies = self.root / "bodies.txt"
        self.cached("a", bodies=str(bodies))
        save, load = [json.loads(line) for line in bodies.read_text("utf-8").splitlines()]
        self.assertEqual((save["action"], load["action"]), ("save", "load"))
        self.assertIs(save["strict_match"], True)
        self.assertIs(save["check_files"], True)
        # The check loads it in a fresh emulator, in a folder beside it.
        self.assertTrue(load["path"].endswith("scene.state"))
        self.assertIn("tmp-", load["path"])

    def test_a_copied_drive_is_kept_with_the_state_and_copied_again(self):
        self.plan["drives"]["C"]["how"] = "copy"
        self.cached("a")
        [entry] = self.cache.glob("*/host-*")
        self.assertEqual((entry / "copies" / "C" / "GAME.EXE").read_bytes(), b"game")
        # Marked, to show which copy the run from the state has.
        (entry / "copies" / "C" / "SAVED.DAT").write_bytes(b"saved")
        bodies = self.root / "bodies.txt"
        self.cached("b", bodies=str(bodies))
        [load] = [json.loads(line) for line in bodies.read_text("utf-8").splitlines()]
        # A strict-match load compares the folder it takes with the one
        # mounted, so it names the run's own copy-C, which the run mounted.
        copy = self.root / "work" / "run" / "copy-C"
        self.assertEqual(load["folders"], {"C": str(copy)})
        self.assertEqual(load["overlays"], {})
        copied = self.root / "work" / "b" / "copy-C"
        self.assertEqual((copied / "SAVED.DAT").read_bytes(), b"saved")
        self.assertEqual((copied / "GAME.EXE").read_bytes(), b"game")

    def test_a_stop_with_a_key_held_down_before_it_is_refused(self):
        down = {"type": "key", "key": "a", "action": "down"}
        up = {"type": "key", "key": "a", "action": "up"}
        self.plan["stops"][0]["input"] = [down]
        extra = ["--state-at", "1", "--state-cache", str(self.cache)]
        self.refused("leaves key a held down", extra=extra)
        button = {"type": "mouse", "action": "down", "button": "right"}
        self.plan["stops"][0]["input"] = [button]
        self.refused("leaves mouse right held down", extra=extra)
        self.plan["stops"][0]["input"] = [down, up]
        self.assertTrue(self.cached("a")["cache"]["made"])

    def test_a_breakpoints_stop_is_refused_as_the_save(self):
        spot = {"lin": "00401000", "code": "558B", "limit_ms": 2500, "host_s": 5}
        self.plan["stops"][1] = {"break": spot}
        extra = ["--state-at", "1", "--state-cache", str(self.cache)]
        self.refused("a breakpoint's stop isn't one", extra=extra)

    def test_a_load_that_cleared_something_starts_again_from_power_on(self):
        self.cached("a")
        again = self.cached("b", cleared={"held_keys": 1})
        self.assertEqual(again["same"]["start"], "power-on")
        self.assertIn("cleared what the run had set: ['held_keys']", again["cache"]["why"])

    def test_a_wait_not_met_by_the_save_makes_no_state(self):
        # The fake delivers a batch's input only once its waits are met,
        # so a run can't reach this with its input delivered: save() is
        # called as play() would call it.
        wait = [{"type": "wait_text", "text": "x", "label": "late"}]
        self.plan["stops"][0]["input"] = wait
        cache = self.run.StateCache(self.cache, self.plan, "gl", 1, {}, {})
        result = {"inputs": [{"stop": 0, "delivered_ns": 5}], "waits": []}
        cache.save(None, None, result, {"ns": 1, "icount": 1})
        self.assertIn("the wait 'late' wasn't met by the save", cache.why)
        self.assertIsNone(cache.tmp)
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_the_wrappers_refuse_a_cached_state(self):
        sound_capture = load("sound_capture")
        rand_override = load("civilization/rand_override")
        self.assertEqual(sound_capture.play(["plan", "--state-at", "1"]), 20)
        self.assertEqual(rand_override.main(["--mode", "original", "--state-at=1"]), 20)

    def test_a_wait_met_before_the_save_is_kept_for_a_stop_after_it(self):
        self.plan["stops"][0]["input"] = [{"type": "wait_text", "text": "x", "label": "menu"}]
        self.plan["stops"][2] = {"ms": 2500, "shot": "last"}
        self.plan["stops"].append({"after": {"wait": "menu", "ms": 1500, "limit_ms": 3000}})
        made = self.cached("a")
        self.assertTrue(made["cache"]["made"], made["cache"])
        used = self.cached("b")
        self.assertEqual(used["same"]["start"], {"state_at": 1})
        self.assertEqual(used["waits"], made["waits"])
        self.assertEqual(used["stops"][-1]["ns"], made["stops"][-1]["ns"])

    def test_two_runs_from_the_state_compare_with_a_stop_after_a_wait_before_it(self):
        wait = [{"type": "wait_text", "text": "x", "label": "menu"}]
        key = [{"type": "key", "key": "a"}]
        self.plan["stops"][0:1] = [
            {"ms": 500, "input": wait},
            {"after": {"wait": "menu", "ms": 100, "limit_ms": 1000}, "input": key},
        ]
        self.cached("x", at=2)
        a, b = self.cached("a", at=2), self.cached("b", at=2)
        self.assertEqual(a["stops_before"], [{}, {"after": {"wait": "menu", "ms": 100}}])
        self.assertEqual(b["same"]["start"], {"state_at": 2})
        code, text = self.compared("--repeat")
        self.assertEqual(code, 0, text)
        self.assertIn("The inputs' times are the same.", text)

    def test_a_state_at_a_stop_after_a_wait_keeps_what_counts_from_it(self):
        # The save is at a stop after a wait, and the check plays on to
        # another one; a run from the state compares with one like it.
        wait = [{"type": "wait_text", "text": "x", "label": "menu"}]
        key = [{"type": "key", "key": "a"}]
        self.plan["stops"] = [
            {"ms": 500, "input": wait},
            {"after": {"wait": "menu", "ms": 100, "limit_ms": 1000}, "input": key, "shot": "s"},
            {"after": {"wait": "menu", "ms": 900, "limit_ms": 2000}, "shot": "t"},
            {"ms": 3000},
        ]
        made = self.cached("x")
        self.assertTrue(made["cache"]["made"], made["cache"])
        a, b = self.cached("a"), self.cached("b")
        self.assertEqual(a["same"]["start"], {"state_at": 1})
        self.assertEqual(a["stops_before"], [{}])
        # The first stop has what the run from power-on saved of it.
        keys = ("ns", "icount", "after", "target_ms")
        self.assertEqual(
            [{k: s[k] for k in keys if k in s} for s in a["stops"]],
            [{k: s[k] for k in keys if k in s} for s in made["stops"][1:]],
        )
        self.assertIn("after", a["stops"][0])
        code, text = self.compared("--repeat")
        self.assertEqual(code, 0, text)

    def test_the_check_plays_on_to_a_wait_its_own_input_sends(self):
        late = [{"type": "wait_text", "text": "x", "label": "late"}]
        self.plan["stops"][1]["input"] = late
        self.plan["stops"][2] = {"after": {"wait": "late", "ms": 50, "limit_ms": 3000}}
        self.plan["stops"].append({"ms": 4000})
        made = self.cached("a", waits={"late": 300})
        self.assertTrue(made["cache"]["made"], made["cache"])
        used = self.cached("b", waits={"late": 300})
        self.assertEqual(used["cache"]["used"], True)
        self.assertEqual(used["waits"], made["waits"])
        plain = [(s["ns"], s["icount"]) for s in made["stops"][1:]]
        self.assertEqual([(s["ns"], s["icount"]) for s in used["stops"]], plain)

    def test_the_check_plays_on_to_a_breakpoint(self):
        spot = {"lin": "00401000", "code": "558B", "limit_ms": 2500, "host_s": 5}
        self.plan["stops"][2] = {"break": spot, "shot": "last"}
        self.plan["stops"].append({"ms": 4000})
        made = self.cached("a")
        self.assertTrue(made["cache"]["made"], made["cache"])
        used = self.cached("b")
        self.assertEqual(used["cache"]["used"], True)
        plain = [(s["ns"], s["icount"]) for s in made["stops"][1:]]
        self.assertEqual([(s["ns"], s["icount"]) for s in used["stops"]], plain)

    def test_each_build_has_its_own(self):
        self.cached("a", "main")
        branch = self.cached("b", "branch")
        self.assertEqual(branch["same"]["start"], "power-on")
        self.assertTrue(branch["cache"]["made"])
        self.assertEqual(len(list(self.cache.glob("*/host-*"))), 2)

    def test_another_host_makes_its_own(self):
        self.cached("a")
        other = self.cached("b", display="OpenGL 4.6 core, 2.0, Other GPU, Tester")
        self.assertEqual(other["same"]["start"], "power-on")
        self.assertTrue(other["cache"]["made"])
        self.assertEqual(len(self.entries()), 2)

    def test_the_gpu_is_the_host_only_where_opengl_draws(self):
        # A state of a run that OpenGL drew holds that GPU's pixels.
        for path, value, drawn in (
            ("video.toadforce.renderer", "OpenGL", True),
            ("video.toadforce.renderer", "software", False),
            ("video.voodoo.renderer", "opengl", True),
            ("video.voodoo.renderer", "software", False),
            ("video.voodoo.opengl", True, True),
            ("video.voodoo.opengl", False, False),
        ):
            with self.subTest(path=path, value=value):
                setup = {"renderer": [path, value]}
                self.assertIs(self.run.draws_with_opengl(setup), drawn)

    def test_a_changed_input_makes_a_new_state(self):
        self.cached("a")
        (self.root / "game" / "OTHER.DAT").write_bytes(b"changed")
        changed = self.cached("b")
        self.assertEqual(changed["same"]["start"], "power-on")
        self.assertEqual(len(list(self.cache.glob("*/host-*"))), 2)

    def test_a_refused_load_starts_again_from_power_on(self):
        self.cached("a")
        [entry] = self.cache.glob("*/host-*")
        before = sorted(p.relative_to(entry) for p in entry.rglob("*"))
        for fault in ("load_refused", "unchecked"):
            with self.subTest(fault=fault):
                name = f"b-{fault.replace('_', '-')}"
                again = self.cached(name, **{fault: True})
                self.assertEqual(again["same"]["start"], "power-on")
                self.assertEqual(again["cache"]["used"], False)
                self.assertEqual(again["cache"]["made"], False)
                self.assertIn("load", again["cache"]["why"])
                self.assertEqual([s["planned_ms"] for s in again["stops"]], [1000, 2000, 3000])
                after = sorted(p.relative_to(entry) for p in entry.rglob("*"))
                self.assertEqual(after, before)

    def test_a_state_whose_load_differs_is_not_kept(self):
        made = self.cached("a", blue_after_load=9)
        self.assertEqual(made["cache"]["made"], False)
        self.assertIn("a load of the new state reached", made["cache"]["why"])
        self.assertEqual(list(self.cache.glob("*/*")), [])

    def test_a_load_at_another_time_is_not_kept(self):
        made = self.cached("a", load_moves=1)
        self.assertEqual(made["cache"]["made"], False)
        self.assertEqual(list(self.cache.glob("*/*")), [])

    def test_a_failed_save_leaves_nothing(self):
        made = self.cached("a", save_fails=True)
        self.assertEqual(made["cache"]["made"], False)
        self.assertIn("the save failed", made["cache"]["why"])
        self.assertEqual(list(self.cache.glob("*/*")), [])

    def test_a_save_that_answers_504_counts_once_the_journal_has_it(self):
        made = self.cached("a", save_504=True)
        self.assertTrue(made["cache"]["made"], made["cache"])

    def test_an_interrupted_run_leaves_nothing_a_later_run_uses(self):
        extra = ["--state-at", "1", "--state-cache", str(self.cache)]
        code, text = self.play("a", extra=extra, exit_at=3)
        self.assertEqual(code, 21, text)
        self.assertEqual(list(self.cache.glob("*/*")), [])
        # A tmp-* folder that another run left behind is neither used nor
        # touched.
        key = self.cache / "k"
        (key / "tmp-other").mkdir(parents=True)
        self.cached("b")
        self.assertTrue((key / "tmp-other").is_dir())

    def test_a_state_made_meanwhile_by_another_run_is_kept_as_it_is(self):
        keep = self.run.StateCache.keep

        def raced(cache, check):
            target = cache.folder / cache.hash / f"host-{cache.host}"
            target.mkdir()
            (target / "theirs").write_text("theirs", encoding="utf-8")
            return keep(cache, check)

        with mock.patch.object(self.run.StateCache, "keep", raced):
            made = self.cached("a")
        self.assertEqual(made["cache"]["made"], False)
        self.assertIn("made by another run first", made["cache"]["why"])
        [entry] = self.cache.glob("*/host-*")
        self.assertEqual(os.listdir(entry), ["theirs"])
        self.assertEqual(list(self.cache.glob("*/tmp-*")), [])

    def test_input_not_delivered_by_the_save_makes_no_state(self):
        self.plan["stops"][0]["input"] = [{"type": "wait_text", "text": "x", "label": "late"}]
        made = self.cached("a", waits={"late": 1500})
        self.assertEqual(made["cache"]["made"], False)
        self.assertIn("wasn't delivered by the save", made["cache"]["why"])

    def test_the_cache_folder_comes_from_the_environment(self):
        self.env[self.run.CACHE_ENV] = str(self.cache)
        code, text = self.play("a", extra=["--state-at", "1"])
        self.assertEqual(code, 0, text)
        self.assertTrue(self.result()["cache"]["made"])
        code, text = self.play("b", extra=["--state-at", "1", "--no-state-cache"])
        self.assertEqual(code, 0, text)
        self.assertNotIn("cache", self.result("b"))
        self.assertEqual(self.result("b")["same"]["start"], "power-on")

    def test_without_a_cache_folder_the_plan_is_played(self):
        code, text = self.play("a", extra=["--state-at", "1"])
        self.assertEqual(code, 0, text)
        self.assertNotIn("cache", self.result())

    def test_a_stop_that_cannot_be_saved_at_is_refused(self):
        for at in ("2", "3", "-1"):
            with self.case(at=at):
                extra = ["--state-at", at, "--state-cache", str(self.root / "cache")]
                self.refused("isn't the number of a stop", extra=extra)

    def test_a_cache_folder_in_the_work_folder_is_refused(self):
        inside = self.root / "work" / "cache"
        inside.mkdir()
        code, text = self.play("a", extra=["--state-at", "1", "--state-cache", str(inside)])
        self.assertEqual(code, 20, text)
        self.assertIn("are in each other", text)

    def test_runs_that_start_differently_are_not_compared(self):
        self.cached("a")
        self.cached("b")
        code, text = self.compared("--repeat")
        self.assertEqual(code, 21, text)
        self.assertIn("different start", text)


class Compare(Tools):
    recorded = None

    def pair(self, a=None, b=None, exes=("main", "branch")):
        self.complete("a", exe=exes[0], **(a or {}))
        self.complete("b", exe=exes[1], **(b or {}))

    def same_pair(self):
        """Two runs that differ only in their program, recorded once. Each
        test that asks for them gets its own copy."""
        if Compare.recorded is None:
            self.pair()
            temporary = tempfile.TemporaryDirectory()
            self.addClassCleanup(temporary.cleanup)
            Compare.recorded = pathlib.Path(temporary.name) / "work"
            shutil.copytree(self.root / "work", Compare.recorded)
        else:
            shutil.copytree(Compare.recorded, self.root / "work", dirs_exist_ok=True)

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

    def test_each_setup_names_the_counters_of_its_own_card(self):
        setups = self.plan["setups"]
        setups["other"] = {**setups["gl"], "answers": {"/api/status": ["video.voodoo.x"]}}
        self.pair()
        code, text = self.compared()
        self.assertEqual(code, 0, text)
        self.assertIn("Named answers: 0 of 3 stops differ.", text)
        self.assertEqual(self.result("a")["answers"], setups["gl"]["answers"])

    def test_a_named_answer_that_both_lack_is_a_difference(self):
        self.plan["setups"]["gl"]["answers"] = {"/api/status": ["activity.nothing"]}
        self.pair()
        self.differs("activity.nothing: missing and missing")

    def test_a_named_answer_that_one_run_lacks_is_a_difference(self):
        self.plan["setups"]["gl"]["answers"] = {"/api/status": ["video.voodoo.model"]}
        self.pair(b={"card": "banshee"})
        self.differs("video.voodoo.model: missing and banshee")

    def test_a_named_answer_can_be_the_word_missing(self):
        self.pair(a={"flips": "missing"}, b={"flips": "missing"})
        code, text = self.compared()
        self.assertEqual(code, 0, text)
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 0, text)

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
        self.same_pair()
        self.edit(lambda result: result["stops"][1].update(icount=5))
        self.differs(
            "stop 1 (2000000000 ns): icount: 200000000 and 5",
            "Machine's results: 1 of 3 stops differ.",
        )

    def test_only_an_inputs_time_differs(self):
        for key in ("sent_ns", "delivered_ns"):
            with self.subTest(key=key):
                self.same_pair()
                self.edit(lambda result: result["inputs"][0].update({key: 5}))
                self.differs("Machine's results: 0 of 3", "The inputs' times differ.")
                for name in ("a", "b"):
                    os.rename(self.root / "work" / name, self.root / f"old-{key}-{name}")

    def test_lock_keys_cleared_at_other_times(self):
        self.same_pair()
        self.edit(lambda result: result["same"].update(locks_cleared_ns=1500))
        self.not_comparable("different locks_cleared_ns: 750 and 1500")

    def test_lock_keys_without_a_time(self):
        self.same_pair()
        for name in ("a", "b"):
            self.edit(lambda result: result["same"].pop("locks_cleared_ns"), name)
        self.not_comparable("no time at which the lock keys were cleared")

    def test_voodoo_threads_that_differ(self):
        self.same_pair()
        key = "RUST_DOS_VOODOO_THREADS"
        self.edit(lambda result: result["same"]["environment"].update({key: "4"}))
        self.not_comparable("different environment")

    def workers_pair(self, exes=("main", "main")):
        """Run a with 0 workers, and b with the emulator's default."""
        self.env["RUST_DOS_VOODOO_THREADS"] = "4"
        self.pair(b={"extra": ("--voodoo-workers", "default")}, exes=exes)

    def test_only_the_workers_can_differ(self):
        self.workers_pair()
        self.not_comparable("different environment")
        self.not_comparable("different environment", "--repeat")
        code, text = self.compared("--workers-differ")
        self.assertEqual(code, 0, text)
        self.assertIn("a: RUST_DOS_VOODOO_THREADS 0 (no workers)\n", text)
        self.assertIn("b: RUST_DOS_VOODOO_THREADS not set (the emulator's default)\n", text)
        self.assertTrue(text.endswith("identical\n"))
        saved = self.result("b")
        for change, why in (
            (lambda same: same["environment"].update(SDL_VIDEO_DRIVER="dummy"), "environment"),
            (lambda same: same.update(plan="other"), "plan"),
            (lambda same: same.update(sdl="other"), "sdl"),
        ):
            with self.subTest(why=why):
                self.edit(lambda result: change(result["same"]))
                self.not_comparable(f"different {why}", "--workers-differ")
                self.edit(lambda result: (result.clear(), result.update(saved)))
        self.edit(lambda result: result["stops"][1].update(icount=5))
        self.assertEqual(self.compared("--workers-differ")[0], 22)

    def test_workers_differ_needs_one_program(self):
        self.workers_pair(exes=("main", "branch"))
        self.not_comparable("needs two runs of the same program", "--workers-differ")

    def test_workers_differ_needs_0_and_the_default(self):
        self.pair(exes=("main", "main"))
        self.not_comparable("needs two values", "--workers-differ")
        key = "RUST_DOS_VOODOO_THREADS"
        for value in ("4", 0, False, ""):
            with self.subTest(value=value):
                self.edit(lambda result: result["same"]["environment"].update({key: value}))
                self.not_comparable(f"{key} is {value!r}", "--workers-differ")

    def test_workers_other_than_0_and_the_default_are_refused(self):
        self.same_pair()
        key = "RUST_DOS_VOODOO_THREADS"
        for name in ("a", "b"):
            self.edit(lambda result: result["same"]["environment"].update({key: "4"}), name)
        self.not_comparable(f"{key} is '4'")

    def test_two_programs_with_the_default_workers(self):
        default = {"extra": ("--voodoo-workers", "default")}
        self.pair(a=default, b=default)
        code, text = self.compared()
        self.assertEqual(code, 0, text)
        self.assertEqual(text.count("not set (the emulator's default)"), 2)

    def test_the_kinds_of_comparison_exclude_each_other(self):
        for extra in ("--repeat", "--table"):
            with self.subTest(extra=extra):
                self.assertEqual(self.compared("--workers-differ", extra)[0], 20)
        self.assertEqual(self.compared("--repeat", "--table")[0], 20)

    def test_voodoo_threads_that_are_missing(self):
        self.same_pair()
        key = "RUST_DOS_VOODOO_THREADS"
        for name in ("b", "a"):  # First one run lacks it, then both do.
            self.edit(lambda result: result["same"]["environment"].pop(key), name)
            self.not_comparable(f"no {key}")

    def test_a_table_of_a_run_without_voodoo_threads(self):
        self.same_pair()
        key = "RUST_DOS_VOODOO_THREADS"
        self.edit(lambda result: result["same"]["environment"].pop(key), "a")
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 21, text)
        self.assertIn(f"no {key}", text)

    def test_different_setups_are_not_comparable(self):
        self.same_pair()
        for key in ("runner", "plan", "config", "files", "inputs", "listing", "run", "sdl"):
            with self.subTest(key=key):
                old = self.result("b")["same"][key]
                self.edit(lambda result: result["same"].update({key: "other"}))
                self.not_comparable(f"different {key}")
                self.edit(lambda result: result["same"].update({key: old}))

    def test_a_different_listing_names_only_what_differs(self):
        self.same_pair()
        self.edit(lambda result: result["same"]["listing"].update({"game:OTHER.DAT": [5, 5]}))
        code, text = self.compared()
        self.assertEqual(code, 21, text)
        self.assertIn("and {'game:OTHER.DAT': [5, 5]}", text)
        self.assertNotIn("GAME.EXE", text)
        many = {f"game:{number}": [0, 0] for number in range(9)}
        self.edit(lambda result: result["same"]["listing"].update(many))
        self.not_comparable("(the first 5 of 10 differences)")

    def test_an_unknown_sdl_is_reported(self):
        self.same_pair()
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
        self.same_pair()
        self.not_comparable("--repeat needs", "--repeat")

    def test_different_stops(self):
        self.same_pair()
        self.edit(lambda result: result["stops"].pop())
        self.not_comparable("different stops: [1000, 2000, 3000] and [1000, 2000]")

    def test_a_picture_that_only_one_run_has(self):
        self.same_pair()
        self.edit(lambda result: result["stops"][2].pop("shot"))
        self.not_comparable("only one run has stop 2's picture")

    def test_a_run_that_does_not_count(self):
        self.same_pair()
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

    def test_a_run_without_one_of_its_records(self):
        self.same_pair()
        saved = self.result("b")
        for group in ("same", "stops", "inputs", "answers"):
            with self.subTest(group=group):
                self.edit(lambda result: result.pop(group))
                self.not_comparable(f"has no {group}")
                self.edit(lambda result: result.update(saved))

    def test_a_run_that_was_changed(self):
        self.same_pair()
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

    def test_records_of_another_form_are_not_comparable(self):
        self.same_pair()
        folder = self.root / "work" / "b"
        for text in (b"[]", b"{", b"\xff"):
            with self.subTest(finished=text):
                old = (folder / "finished.json").read_bytes()
                (folder / "finished.json").write_bytes(text)
                self.not_comparable("")
                (folder / "finished.json").write_bytes(old)
        self.edit(lambda result: result.pop("exe"))
        self.not_comparable("isn't as run.py writes it")

    def test_numbers_and_truth_values_differ(self):
        self.pair(a={"flips": 1}, b={"flips": True})
        self.differs("activity.flips: 1 and True")

    def test_one_folder_twice(self):
        self.complete()
        folder = str(self.root / "work" / "a")
        self.assertEqual(self.call(self.compare, [folder, folder, "--repeat"])[0], 21)

    def test_wrong_arguments_exit_with_20(self):
        for args in ([], ["a"], ["a", "b", "c"], ["a", "b", "--table"], ["a", "--x"]):
            with self.subTest(args=args):
                self.assertEqual(self.call(self.compare, args)[0], 20)

    def test_the_table(self):
        import xxhash

        self.complete(blue_at={"3": 4}, flips_at={"2": 8, "3": 9})
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 0, text)
        first = xxhash.xxh3_128_hexdigest(b"1x1\n\x01\x02\x03\xff")
        last = xxhash.xxh3_128_hexdigest(b"1x1\n\x01\x02\x04\xff")
        a = xxhash.xxh3_128_hexdigest(b'[["/api/status", "activity.flips", 7]]')
        b = xxhash.xxh3_128_hexdigest(b'[["/api/status", "activity.flips", 8]]')
        c = xxhash.xxh3_128_hexdigest(b'[["/api/status", "activity.flips", 9]]')
        self.assertEqual(text.splitlines(), [
            "| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |",
            "|---|---|---|---|---|",
            f"| 1000 | 1000000000 | 100000000 | `{first}` | `{a}` |",
            f"| 2000 | 2000000000 | 200000000 | none | `{b}` |",
            f"| 3000 | 3000000000 | 300000000 | `{last}` | `{c}` |",
        ])

    def test_a_run_without_a_named_answer_has_no_table(self):
        self.plan["setups"]["gl"]["answers"] = {"/api/status": ["activity.nothing"]}
        self.complete()
        code, text = self.call(self.compare, ["--table", str(self.root / "work" / "a")])
        self.assertEqual(code, 21, text)
        self.assertIn("/api/status has no activity.nothing", text)
        self.assertNotIn("| Stop", text)


class Prep(unittest.TestCase):
    """glquake/prep.py, copied to a folder with a files.json of our own."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = pathlib.Path(temporary.name).resolve()
        self.installed, self.new = self.root / "installed", self.root / "new"
        (self.installed / "Id1").mkdir(parents=True)
        for name in ("game.exe", "Id1/pak", "left.dll", "other"):
            (self.installed / name).write_text(name, encoding="utf-8")
        shutil.copyfile(HERE / "glquake/prep.py", self.root / "prep.py")
        spec = importlib.util.spec_from_file_location("prep", self.root / "prep.py")
        self.prep = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.prep)
        listed = {n: self.prep.hash_file(self.installed / n) for n in ("game.exe", "Id1/pak")}
        files = {"args": {"game": {**listed, "left.dll": None}}}
        (self.root / "files.json").write_text(json.dumps(files), encoding="utf-8")

    def make(self):
        with contextlib.redirect_stdout(io.StringIO()):
            self.prep.main(self.installed, self.new)

    def refused(self, why):
        with self.assertRaises(SystemExit) as stopped:
            self.make()
        self.assertIn(why, str(stopped.exception.code))

    def test_only_the_listed_files_are_copied(self):
        self.make()
        found = {p.relative_to(self.new).as_posix() for p in self.new.rglob("*") if p.is_file()}
        self.assertEqual(found, {"game.exe", "Id1/pak"})
        for name in found:
            self.assertEqual((self.new / name).read_text("utf-8"), name)

    def test_a_folder_that_exists_is_left_alone(self):
        self.new.mkdir()
        (self.new / "game.exe").write_text("mine", encoding="utf-8")
        self.refused("exists")
        self.assertEqual((self.new / "game.exe").read_text("utf-8"), "mine")
        self.assertEqual([p.name for p in self.new.iterdir()], ["game.exe"])

    def test_a_new_folder_in_the_installed_one_is_refused(self):
        self.new = self.installed / "new"
        self.refused("is in")
        self.assertFalse(self.new.exists())

    def test_a_new_folder_in_a_path_that_differs_only_in_case_is_refused(self):
        self.new = self.root / "INSTALLED" / "new"
        # As on a host that keeps the case that a path is given in.
        with mock.patch.object(pathlib.Path, "resolve", lambda path: path):
            self.refused("is in")
        self.assertFalse(self.new.exists())

    def test_every_source_is_checked_before_the_copy(self):
        (self.installed / "Id1/pak").write_text("changed", encoding="utf-8")
        self.refused("is missing or differs")
        self.assertFalse(self.new.exists())
        (self.installed / "Id1/pak").unlink()
        self.refused("is missing or differs")
        self.assertFalse(self.new.exists())

    def test_a_copy_that_differs_is_an_error(self):
        def copy(source, target):
            pathlib.Path(target).write_text("damaged", encoding="utf-8")

        with mock.patch.object(self.prep.shutil, "copyfile", copy):
            self.refused("differs from files.json")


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
            "has the wrong end": good[:-12] + chunk(b"IDAT", b"x") + good[-12:],
            "doesn't start with its header": good[:8] + chunk(b"IDAT", b"") + good[8:],
            "has an unknown b'ABCD'": good[:-12] + chunk(b"ABCD", b"") + good[-12:],
            "plain 8-bit RGBA": png(1, 1, bytes([0, 1, 2, 3]), form=(8, 2, 0, 0, 0)),
            "has the wrong length": png(1, 2, bytes([0, 1, 2, 3, 4])),
            "unknown filter 5": png(1, 1, bytes([5, 1, 2, 3, 4])),
        }
        for why, data in cases.items():
            with self.subTest(why=why):
                with self.assertRaisesRegex(self.compare.NotComparable, re.escape(why)):
                    self.compare.decode_png(data)
        # Cut inside the data, whose chunk says that more follows.
        with self.assertRaisesRegex(self.compare.NotComparable, "is cut off"):
            self.compare.decode_png(good[:50])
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


class Workflow(unittest.TestCase):
    """The path filter of CI's Rust workflow, by GitHub's rules as this
    test knows them: the last pattern that matches a file decides, and
    `*` doesn't match a slash. It isn't GitHub's own code."""

    def test_which_changes_to_the_fixtures_run_it(self):
        workflow = HERE.parent / ".github" / "workflows" / "rust.yml"
        text = workflow.read_text("utf-8")
        paths = text.split("  pull_request:\n", 1)[1].split("    paths:\n", 1)[1]
        patterns = []
        for line in paths.splitlines():
            found = re.fullmatch(r'      - "(.+)"', line)
            if not found:
                break
            patterns.append(found[1])
        self.assertIn("!fixtures/**", patterns)

        def runs(name):
            included = False
            for pattern in patterns:
                rule = re.escape(pattern.lstrip("!")).replace(r"\*\*", ".*")
                if re.fullmatch(rule.replace(r"\*", "[^/]*"), name):
                    included = not pattern.startswith("!")
            return included

        own = [path.name for path in HERE.iterdir() if path.is_file()]
        self.assertIn("requirements.txt", own)
        for name in (*own, "glquake/prep.py"):
            with self.subTest(name=name):
                self.assertTrue(runs(f"fixtures/{name}"))
        for name in ("alice/run.conf", "alice/prep.py", "glquake/files.json"):
            with self.subTest(name=name):
                self.assertFalse(runs(f"fixtures/{name}"))
        self.assertTrue(runs("src/main.rs"))
        self.assertFalse(runs("docs/test-resources.md"))


class SoundCapture(unittest.TestCase):
    """sound_capture.py's reading of /ws/audio, its summary and its
    comparison, without an emulator."""

    def setUp(self):
        self.capture = load("sound_capture")
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = pathlib.Path(temporary.name)

    def listener(self, data):
        """A Listener that reads `data` and then finds the socket closed."""
        listener = object.__new__(self.capture.Listener)
        listener.buffer = b""
        chunks = [data[i : i + 7] for i in range(0, len(data), 7)]
        listener.sock = mock.Mock()
        listener.sock.recv.side_effect = lambda size: chunks.pop(0) if chunks else b""
        return listener

    def test_messages_in_pieces_masked_and_long(self):
        long = bytes(range(256)) * 2
        mask = b"\x01\x02\x03\x04"
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(b"abc"))
        data = (
            b"\x02\x03xyz"  # binary, not final
            + b"\x80\x83" + mask + masked  # its continuation, masked
            + b"\x82\x7e" + len(long).to_bytes(2, "big") + long
            + b"\x88\x00"
        )
        listener = self.listener(data)
        self.assertEqual(listener.message(), (2, b"xyzabc"))
        self.assertEqual(listener.message(), (2, long))
        self.assertEqual(listener.message(), (8, b""))
        with self.assertRaises(EOFError):
            listener.message()

    def test_the_summary_counts_hashes_and_peaks(self):
        rate = self.capture.RATE
        samples = [0, -32768, 5, 7] * rate + [100, -3] * 3
        raw = self.folder / "sound.raw"
        raw.write_bytes(b"".join(s.to_bytes(2, "little", signed=True) for s in samples))
        summary = self.capture.summary(raw, 40, rate + 3)
        self.assertEqual(summary["frames"], 2 * rate + 3)
        self.assertEqual((summary["mixed"], summary["first_frame"]), (rate + 3, 40))
        self.assertEqual(summary["peak"], 32768)
        self.assertEqual(len(summary["seconds"]), 3)
        self.assertEqual(summary["seconds"][0], summary["seconds"][1])
        self.assertNotEqual(summary["seconds"][1], summary["seconds"][2])

    def compared(self, first, second):
        runs = []
        for name, sound in (("a", first), ("b", second)):
            run = self.folder / name
            shutil.rmtree(run, ignore_errors=True)
            run.mkdir()
            if sound is not None:
                (run / "sound.json").write_text(json.dumps(sound), "utf-8")
            runs.append(run)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            with contextlib.redirect_stderr(io.StringIO()):
                code = self.capture.compare(*runs)
        return code, out.getvalue()

    def test_compare(self):
        sound = {"first_frame": 0, "frames": 3, "mixed": 3, "hash": "h", "peak": 9}
        same = dict(sound, seconds=["x", "y"])
        self.assertEqual(self.compared(same, same)[0], 0)
        other = dict(sound, hash="g", seconds=["x", "z"])
        code, out = self.compared(same, other)
        self.assertEqual(code, 22)
        self.assertIn("the first second that differs: 1", out)

    def test_compare_refuses_a_run_without_sound(self):
        sound = {"first_frame": 0, "frames": 3, "mixed": 3, "hash": "h", "peak": 9}
        self.assertEqual(self.compared(dict(sound, seconds=[]), None)[0], 20)
        # One whose sound.json lacks a field can't be compared either.
        self.assertEqual(self.compared(dict(sound, seconds=[]), sound)[0], 20)


class ReleasePlans(unittest.TestCase):
    """release_plans.py, with a program that makes up runs as run.py."""

    # Beside the emulator EXE, EXE.json has the run it makes: its pictures
    # by name, its loudest samples, why it stops, and the plan's hash.
    RUNNER = """
import base64, json, pathlib, sys
given = dict(zip(sys.argv[2::2], sys.argv[3::2]))
play = json.loads(pathlib.Path(given["--exe"] + ".json").read_text("utf-8"))
work = pathlib.Path(given["--work"])
(work / "run" / "copy-c").mkdir(parents=True)
if play.get("breaks"):
    sys.exit("no space left")
run = work / given["--name"]
(work / "run").rename(run)
stops = [{"shot": name} for name in play["shots"]]
for stop, peak in zip(stops, play.get("peaks", ())):
    stop["audio_peak"] = peak
same = {"plan": play.get("plan", "1"), "path": sys.argv[1]}
result = json.dumps({"stops": stops, "same": same})
(run / "result.json").write_text(result, encoding="utf-8")
for name, data in play["shots"].items():
    (run / name).write_bytes(base64.b64decode(data))
if play.get("why"):
    print(play["why"], file=sys.stderr)
    sys.exit(4)
print("complete:", run)
"""

    # Two pixels of one color, and of two.
    BLACK, GRAY, RED = [0, 0, 0, 255], [9, 9, 9, 255], [7, 0, 0, 255]
    BLANK = png(2, 1, bytes([0, *BLACK, *BLACK]))
    DRAWN = png(2, 1, bytes([0, *BLACK, *GRAY]))
    OTHER = png(2, 1, bytes([0, *RED, *GRAY]))

    def setUp(self):
        self.tool = load("release_plans")
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = pathlib.Path(temporary.name).resolve()
        (self.root / "runner.py").write_text(self.RUNNER, encoding="utf-8")
        self.enterContext(mock.patch.object(self.tool, "RUNNER", self.root / "runner.py"))
        self.entry = {"plan": "doom/waits", "setup": "svga", "seconds": 1, "covers": "a game"}
        self.entries, self.args, self.works = [self.entry], {"doom/waits": {}}, 0
        (self.root / "fixtures" / "doom").mkdir(parents=True)
        (self.root / "fixtures" / "doom" / "waits.plan.json").write_text("{}", encoding="utf-8")

    def go(self, old, new, *extra):
        """Run the tool on two builds that make the runs `old` and `new`: a
        dictionary as EXE.json has, or its pictures."""
        for name, run in (("old.exe", old), ("new.exe", new)):
            run = run if "shots" in run else {"shots": run}
            shots = {key: base64.b64encode(data).decode() for key, data in run["shots"].items()}
            (self.root / name).write_bytes(name.encode())
            text = json.dumps({**run, "shots": shots})
            (self.root / f"{name}.json").write_text(text, encoding="utf-8")
        (self.root / "plans.json").write_text(json.dumps({"plans": self.entries}), "utf-8")
        (self.root / "args.json").write_text(json.dumps(self.args), encoding="utf-8")
        self.works += 1
        self.work = self.root / f"work{self.works}"
        given = {"old": "old.exe", "new": "new.exe", "old-fixtures": "fixtures"}
        given |= {"args": "args.json", "list": "plans.json", "work": self.work.name}
        args = [text for key, name in given.items() for text in (f"--{key}", str(self.root / name))]
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = self.tool.main([*args, *extra])
        return code, out.getvalue()

    def page(self):
        return (self.work / "report.html").read_text("utf-8")

    def expect(self, word, why, old, new):
        code, text = self.go(old, new)
        self.assertEqual(code, int(word == "FAILED"), text)
        self.assertIn(f"{word} doom-waits-svga: ", text)
        self.assertIn(why, text)

    def test_equal_pictures_are_ok(self):
        self.expect("ok", "no picture differs", {"a.png": self.DRAWN}, {"a.png": self.DRAWN})
        self.assertEqual(self.page().count("<img "), 0)

    def test_a_difference_is_worth_a_look(self):
        old = {"a.png": self.DRAWN, "b.png": self.DRAWN}
        self.expect("LOOK", "1 of 2 pictures differ", old, {**old, "b.png": self.OTHER})
        self.assertEqual(self.page().count("<img "), 2)

    def test_a_picture_of_one_color_fails_on_the_new_side(self):
        drawn = {"a.png": self.DRAWN, "b.png": self.DRAWN}
        blank = {**drawn, "b.png": self.BLANK}
        self.expect("FAILED", "b.png is of one color on the new side alone", drawn, blank)
        self.expect("LOOK", "b.png is of one color on the old side alone", blank, drawn)
        self.expect("ok", "", blank, blank)

    def test_a_run_of_one_color_fails_whatever_the_old_one_shows(self):
        blank = {"a.png": self.BLANK}
        self.expect("FAILED", "every picture is of one color", blank, blank)
        self.entry["compare"] = False
        self.expect("FAILED", "every picture is of one color", {}, blank)

    def test_lost_sound_fails(self):
        shots = {"a.png": self.DRAWN, "b.png": self.DRAWN}
        old, silent = ({"shots": shots, "peaks": peaks} for peaks in ([0, 900], [0, 0]))
        self.expect("FAILED", "silent up to b.png on the new side alone", old, silent)
        self.expect("ok", "", silent, silent)
        self.assertIn("<td>yes", self.page())
        # Sound that stops midway is lost too, and other loudness isn't.
        whole, half = ({"shots": shots, "peaks": peaks} for peaks in ([800, 900], [800, 0]))
        self.expect("FAILED", "silent up to b.png on the new side alone", whole, half)
        self.expect("ok", "", whole, {"shots": shots, "peaks": [700, 1]})
        self.expect("ok", "", {"shots": shots}, half)
        self.assertIn("<td>no", self.page())

    def test_a_new_run_that_stops_fails_and_an_old_one_is_worth_a_look(self):
        shots = {"a.png": self.DRAWN}
        stopped = {"shots": shots, "why": "incomplete: a wait timed out"}
        self.expect("FAILED", "the new build: incomplete: a wait timed out", shots, stopped)
        # The page has what both runs showed.
        self.assertEqual(self.page().count("<img "), 2)
        self.expect("LOOK", "the old build: incomplete: a wait timed out", stopped, shots)

    def test_other_stops_fail_unless_the_plan_changed(self):
        old, new = {"a.png": self.DRAWN}, {"b.png": self.DRAWN}
        self.expect("FAILED", "the stops differ", old, new)
        self.expect("LOOK", "the stops differ", old, {"shots": new, "plan": "2"})
        # A new stop's picture is on the page beside those that differ.
        new = {"shots": {"a.png": self.OTHER, "b.png": self.BLANK}, "plan": "2"}
        self.expect("LOOK", "b.png, which the old run hasn't, is of one color", old, new)
        self.assertEqual(self.page().count("<img "), 3)

    def test_each_build_plays_its_own_versions_plan(self):
        shots = {"a.png": self.DRAWN}
        self.go(shots, shots)
        for side, fixtures in (("old", self.root / "fixtures"), ("new", HERE)):
            result = json.loads((self.work / "doom-waits-svga" / side / "result.json").read_text())
            self.assertEqual(pathlib.Path(result["same"]["path"]), fixtures / "doom/waits.plan.json")
        (self.root / "fixtures" / "doom" / "waits.plan.json").unlink()
        self.expect("LOOK", "the old version has no such plan", shots, shots)

    def test_an_error_fails_its_plan_and_leaves_the_report(self):
        self.entries.append({**self.entry, "plan": "doom/other"})
        self.args["doom/other"] = {}
        shots = {"a.png": self.DRAWN}
        with mock.patch.object(self.tool, "read_entries", lambda options: self.entries):
            for entry in self.entries:
                entry["waits"] = 1
            other = self.root / "fixtures" / "doom" / "other.plan.json"
            other.write_text("{}", encoding="utf-8")
            code, text = self.go(shots, {"a.png": self.DRAWN[:40]})
        self.assertEqual(code, 1, text)
        self.assertEqual(text.count("FAILED doom-"), 2, text)
        self.assertIn("2 plans, 2 failed", text)
        self.assertIn("doom-other-svga", self.page())

    def test_the_copies_of_drives_go(self):
        shots = {"a.png": self.DRAWN}
        self.go(shots, shots)
        self.assertEqual([p for p in self.work.rglob("copy-c")], [])
        self.expect("FAILED", "no space left", shots, {"shots": shots, "breaks": True})
        self.assertEqual([p for p in self.work.rglob("copy-c")], [])

    def test_the_report_is_there_after_each_plan(self):
        self.entries.append({**self.entry, "setup": "other"})
        for entry in self.entries:
            entry["waits"] = 1
        check, seen = self.tool.check_entry, []

        def stopped(entry, options, args):
            if entry["setup"] == "other":
                page = options.work / "report.html"
                text, deadline = "", time.monotonic() + 20
                while "</table>" not in text and time.monotonic() < deadline:
                    time.sleep(0.01)
                    text = page.read_text("utf-8") if page.exists() else ""
                seen.append(text)
            return check(entry, options, args)

        shots = {"a.png": self.DRAWN}
        with mock.patch.object(self.tool, "read_entries", lambda options: self.entries):
            with mock.patch.object(self.tool, "check_entry", stopped):
                self.go(shots, shots)
        self.assertIn("plans still to come: 1", seen[0])
        self.assertIn("doom-waits-svga", seen[0])
        self.assertNotIn("still to come", self.page())

    def test_text_that_the_console_cant_show_is_no_error(self):
        shots = {"a.png": self.DRAWN}
        console = io.TextIOWrapper(io.BytesIO(), encoding="cp1252")
        with mock.patch.object(contextlib, "redirect_stdout", lambda _: contextlib.nullcontext()):
            with mock.patch.object(sys, "stdout", console):
                code, _ = self.go(shots, {"shots": shots, "why": "refused: D:/\u65e5/x"})
        console.flush()
        self.assertEqual(code, 1)
        self.assertIn(b"FAILED doom-waits-svga", console.buffer.getvalue())
        self.assertIn("\u65e5", self.page())

    def refused(self, why, *extra):
        code, text = self.go({}, {}, *extra)
        self.assertEqual(code, 20, text)
        self.assertIn(why, text)
        self.assertFalse(self.work.exists())

    def test_wrong_arguments_are_refused_before_a_plan_plays(self):
        self.refused("no plan is left", "--core")
        self.refused("isn't in plans.json", "--only", "doom/none")
        self.args = {}
        self.refused("args.json has no paths for doom/waits")
        self.args = {"doom/waits": {"disc": str(self.root / "gone")}}
        self.refused("doesn't exist")
        self.args = {"doom/waits": {}}
        self.entry["covers"] = ""
        self.refused("doesn't say what it covers")
        self.entry["covers"] = "a game"
        self.entries.append(self.entry)
        self.refused("in plans.json twice: doom-waits-svga")

    def test_the_same_program_twice_is_refused(self):
        with mock.patch.object(self.tool, "digest", lambda exe: "1"):
            self.refused("are the same program")

    def test_the_committed_list_fits_the_plans(self):
        options = mock.Mock(only=[], core=False, list=HERE / "release-plans.json")
        for entry in self.tool.read_entries(options):
            self.assertTrue(entry["covers"], entry["plan"])


class Started(unittest.TestCase):
    """Both tools as commands, from another folder."""

    def test_each_way_to_start_a_tool(self):
        for flags in ([], ["-E", "-P"]):
            for tool in ("run.py", "compare.py", "release_plans.py"):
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
    unittest.main()
