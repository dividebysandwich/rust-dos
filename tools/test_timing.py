#!/usr/bin/env python3
"""Offline tests of timing.py: its maths, its rules and each stop. They
start no emulator and take no lock:

    python tools/test_timing.py

Every number here is made up. The tests of Windows' own calls run only
on Windows.
"""

import contextlib
import importlib.util
import io
import json
import os
import pathlib
import shutil
import socket
import struct
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("timing", HERE / "timing.py")
t = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(t)
DAY = 133_000_000_000_000_000
ENTER = [{"type": "key", "key": "enter"}]
WINDOWS = sys.platform == "win32"


def scene(**more):
    s = {"builds": {side: {"exe": "x", "exe_sha256": "", "sdl3_sha256": ""}
                    for side in ("main", "branch")},
         "cycles": 150000, "start_time": "1999-06-01 12:00:00", "mode": "check",
         "measure": "cpu", "warm_ms": 5000, "window_ms": 12000, "limit_s": 600, "save_ms": 1000,
         "status": {"video.voodoo.opengl": False}, "work": {"icount": 1}, "differences": [],
         "frame_limit": {"what": "none", "below": None}, "reaches": "a counter", "env": {},
         "env_reason": None, "files": []}
    s.update(more)
    return s


def plan(*stops, **more):
    """A plan in fixtures/run.py's format. One input is before save_ms."""
    stops = stops or ({"ms": 500, "shot": "a", "input": ENTER}, {"ms": 900, "shot": "b"},
                      {"ms": 2000, "input": ENTER})
    return {"cycles": 150000, "start_time": "1999-06-01 12:00:00", "drives": {}, "setups": {},
            "stops": list(stops), **more}


def run(side, speed=0.5, cpu=2.0, icount=1000.0, other_cpu=0.1, guest_fps=None):
    return {"side": side, "speed": speed, "cpu": cpu, "other_cpu": other_cpu,
            "guest_fps": guest_fps,
            "work": {"icount": icount}, "plan_cycles": 100000,
            "frame.cpu_use at the ends": [90, 91]}


def pair(main, other, kind="real", swap=False):
    runs = [run("main", **main), run("control" if kind == "control" else "branch", **other)]
    return {"scene": "a", "pair": kind, "runs": runs[::-1] if swap else runs}


def proc(pid, name, parent=1, start=DAY, cpu=0.0):
    return {"pid": pid, "parent": parent, "name": name, "start": start, "cpu": cpu}


class Maths(unittest.TestCase):
    def test_a_plus_is_better_in_both_measures_and_both_orders(self):
        for swap in (False, True):
            j = [pair({"speed": 0.5, "cpu": 2.0}, {"speed": 0.6, "cpu": 1.8}, swap=swap)]
            self.assertAlmostEqual(t.changes(j, "speed", "real")[0], 20)
            self.assertAlmostEqual(t.changes(j, "cpu", "real")[0], 10)
            self.assertEqual(t.changes(j, "cpu", "control"), [])

    def test_interval(self):
        mean, low, high = t.interval([1, 2, 3, 4])  # SD 1.2910, half 3.182 * 1.2910 / 2
        self.assertEqual(mean, 2.5)
        self.assertAlmostEqual(high - mean, 2.0540, 3)
        self.assertAlmostEqual(mean - low, 2.0540, 3)

    def test_measure(self):
        a = {"ms": 5000, "wall": 10, "cpu": 4, "busy": 20, "cpu_use": 90,
             "frames_drawn": 300, "work": {"icount": 100, "x": 2**32 - 5}}
        b = {"ms": 15000, "wall": 30, "cpu": 24, "busy": 50, "cpu_use": 91,
             "frames_drawn": 540, "work": {"icount": 1100, "x": 5}}
        out = t.measure(a, b, True)
        self.assertEqual((out["speed"], out["cpu"], out["other_cpu"]), (0.5, 2.0, 0.5))
        self.assertEqual((out["host_seconds"], out["host_cpu_seconds"]), (20, 20))
        self.assertEqual((out["guest_frames_drawn"], out["guest_fps"]), (240, 12))
        self.assertEqual(out["work"], {"icount": 100, "x": 1})
        self.assertEqual((out["from_ms"], out["to_ms"]), (5000, 15000))
        self.assertEqual(set(t.measure(a, b, False)), {"from_ms", "to_ms", "work"})
        with self.assertRaisesRegex(t.Stop, "didn't move"):
            t.measure(a, dict(b, work={"icount": 100, "x": 5}), True)
        with self.assertRaisesRegex(t.Stop, "positive"):
            t.measure(a, dict(b, cpu=4), True)

    def test_guest_fps_is_optional(self):
        a = {"ms": 0, "wall": 10, "cpu": 4, "busy": 20, "cpu_use": 90,
             "frames_drawn": 300, "work": {"icount": 100}}
        b = {"ms": 10000, "wall": 30, "cpu": 24, "busy": 50, "cpu_use": 91,
             "work": {"icount": 1100}}
        for other, frames in ((b, None), (dict(b, frames_drawn=299), None),
                              (dict(b, frames_drawn=300), 0)):
            out = t.measure(a, other, True)
            self.assertEqual(out["guest_frames_drawn"], frames)
            self.assertIsNone(out["guest_fps"])
            self.assertEqual(out["cpu"], 2.0)


class Rules(unittest.TestCase):
    def test_check(self):
        one = "not over 2% slower in one pair (indicative)"
        self.assertEqual([t.judge_check([x]) for x in (3, -2, -2.01)], [one, one, None])
        self.assertIsNone(t.judge_check([-3, -3]))
        self.assertIsNone(t.judge_check([-3] * 5))
        self.assertEqual(t.judge_check([-3, -3.1, -2.9, -3]), "over 2% slower")
        self.assertEqual(t.judge_check([1, 1.1, 0.9, 1]), "not over 2% slower")
        self.assertEqual(t.judge_check([-1, -1.1, -0.9, -1]), "slower, but not over 2%")
        self.assertEqual(t.judge_check([-0.5, 0.3, -0.5, 0.3]),
                         "not over 2% slower, but the mean is slower")
        wide = [-9, 5, -9, 5, -9, 5, -9, 5]
        self.assertEqual([t.judge_check(wide[:n]) for n in (4, 6, 8)], [None, None, "can't tell"])

    def test_series(self):
        good = [5, 5.1, 4.9, 5, 5.1, 4.9]
        self.assertEqual(t.judge_series(good, [0.1] * 6), "faster")
        # The control moved as much.
        self.assertEqual(t.judge_series(good, [-6] * 6), "not over 2% slower")
        self.assertEqual(t.judge_series([-x for x in good], [0] * 6), "over 2% slower")
        self.assertEqual(t.judge_series([-9, 9] * 3, [0] * 6), "can't tell")
        with self.assertRaises(t.Stop):
            t.judge_series(good[:5], [0] * 6)

    def test_check_order_and_its_end(self):
        s, jobs, sides = scene(), [], []
        slow = [({"cpu": 2.0}, {"cpu": 2.3}), ({"cpu": 2.0}, {"cpu": 1.8})]
        while (j := t.next_job("run", "a", s, jobs, None)) is not None:
            sides.append(j["sides"])
            jobs.append(pair(*slow[len(jobs) % 2]))
        self.assertEqual(sides, [["main", "branch"], ["branch", "main"]] * 4)
        self.assertEqual(t.verdict(s, jobs, 0.5, [])["verdict"], "can't tell")
        self.assertIsNone(t.next_job("run", "a", s, [pair({}, {})], None))
        self.assertIsNone(t.next_job("run", "a", s, [pair({}, {"cpu": 9.0, "icount": 2000.0})],
                                     None))

    def test_series_order(self):
        s, jobs = scene(mode="series"), []
        while (j := t.next_job("run", "a", s, jobs, None)) is not None:
            jobs.append(j)
        for kind in ("real", "control"):
            mine = [j["sides"] for j in jobs if j["pair"] == kind]
            self.assertEqual([x[0] == "main" for x in mine], [True, False] * 3)
        self.assertEqual([j["pair"][0] for j in jobs], list("rcrccrcrrcrc"))

    def test_a_first_pair_is_one_real_pair_with_the_branch_first_in_either_mode(self):
        for mode in ("check", "series"):
            s = scene(mode=mode)
            self.assertEqual(t.next_job("run", "a", s, [], None, True),
                             {"scene": "a", "sides": ["branch", "main"], "pair": "real"})
            # A pair that a check would run on from ends it too.
            slow = pair({"cpu": 2.0}, {"cpu": 2.5}, swap=True)
            self.assertIsNone(t.next_job("run", "a", s, [slow], None, True))
            self.assertIsNotNone(t.next_job("run", "a", scene(), [slow], None))

    def test_a_first_pairs_verdict_is_its_figure(self):
        for mode in ("check", "series"):
            s = scene(mode=mode)
            ahead = t.verdict(s, [pair({"cpu": 2.0}, {"cpu": 1.9}, swap=True)], 0.5, [], True)
            self.assertEqual(ahead["verdict"], "the branch is ahead in the first pair: +5.00%")
            self.assertAlmostEqual(ahead["first pair (%)"], 5.0)
            self.assertIs(ahead["first_pair"], True)
            for other in (2.0, 2.1):  # 0 isn't ahead
                v = t.verdict(s, [pair({"cpu": 2.0}, {"cpu": other})], 0.5, [], True)
                self.assertTrue(v["verdict"].startswith("the branch isn't ahead"), v["verdict"])
        self.assertIs(t.verdict(scene(), [pair({}, {})], 0.5, [])["first_pair"], False)
        s = scene(measure="speed", frame_limit={"what": "60", "below": "it runs at 40"})
        self.assertIn("full speed",
                      t.verdict(s, [pair({"speed": 0.995}, {})], 0.5, [], True)["verdict"])
        differs = [pair({"icount": 1000.0}, {"icount": 1010.1})]
        self.assertIn("work differs", t.verdict(s, differs, 0.5, [], True)["verdict"])
        self.assertNotIn("first pair (%)", t.verdict(s, differs, 0.5, [], True))

    def test_trial_and_prepare_have_one_job(self):
        self.assertEqual(t.next_job("trial", "a", scene(), [], None)["sides"], ["main", "branch"])
        self.assertEqual(t.next_job("prepare", "a", scene(), [], "branch")["sides"], ["branch"])
        self.assertIsNone(t.next_job("trial", "a", scene(), [{}], None))

    def test_verdict(self):
        s = scene(measure="speed", frame_limit={"what": "60", "below": "it runs at 40"})
        out = t.verdict(s, [pair({}, {"cpu": 2.2})], 0.5, [])
        self.assertIn("indicative", out["verdict"])
        self.assertIn("cpu", out["flag"])
        self.assertEqual((out["cycles"], out["plan_cycles"]), (150000, 100000))
        self.assertEqual((out["warm_ms"], out["window_ms"]), (5000, 12000))
        self.assertEqual(out["frame.cpu_use at the ends"][0], ["main", 90, 91])
        self.assertIn("full speed", t.verdict(s, [pair({"speed": 0.995}, {})], 0.5, [])["verdict"])
        self.assertNotIn("full speed",
                         t.verdict(scene(), [pair({"speed": 1.0}, {})], 0.5, [])["verdict"])
        differs = [pair({"icount": 1000.0}, {"icount": 1010.1})]
        self.assertIn("work differs", t.verdict(s, differs, 0.5, [])["verdict"])
        self.assertNotIn("differs",
                         t.verdict(scene(work={"icount": None}), differs, 0.5, [])["verdict"])
        both = [pair({}, {}), pair({}, {"icount": 900.0}, "control")]
        self.assertIn("work differs", t.verdict(s, both, 0.5, [])["verdict"])

    def test_build_metrics_use_counted_real_pairs_in_either_order(self):
        jobs = [
            pair({"cpu": 2.0, "guest_fps": 18}, {"cpu": 1.8, "guest_fps": 32}, swap=True),
            pair({"cpu": 20, "guest_fps": 999}, {"cpu": 20, "guest_fps": 999}, "control"),
            pair({"cpu": 2.4, "guest_fps": 22}, {"cpu": 1.6, "guest_fps": 28}),
        ]
        dropped = [pair({"cpu": 50, "guest_fps": 900}, {"cpu": 50, "guest_fps": 900})]
        key = "performance by build (median of counted real runs)"
        out = t.verdict(scene(), jobs, 0.5, dropped)
        self.assertAlmostEqual(out[key]["main"]["host CPU seconds per emulated second"], 2.2)
        self.assertAlmostEqual(out[key]["branch"]["host CPU seconds per emulated second"], 1.7)
        self.assertEqual(out[key]["main"]["game-drawn frames per wall second"], 20)
        self.assertEqual(out[key]["branch"]["game-drawn frames per wall second"], 30)
        jobs[0]["runs"][0]["guest_fps"] = None
        without_fps = t.verdict(scene(), jobs, 0.5, dropped)
        self.assertEqual(without_fps["verdict"], out["verdict"])
        for side in ("main", "branch"):
            self.assertIsNone(without_fps[key][side]["game-drawn frames per wall second"])

    def test_a_verdict_reports_the_pairs_not_counted_but_not_their_figures(self):
        dropped = [pair({"other_cpu": 0.9}, {"cpu": 9.0})]
        out = t.verdict(scene(), [pair({}, {})], 0.5, dropped)
        self.assertEqual(out["pairs not counted (other_cpu of each run)"],
                         [[["main", 0.9], ["branch", 0.1]]])
        self.assertEqual(out["cpu, real pairs (%)"]["pairs"], [0.0])
        self.assertEqual((out["other_cpu limit (cores)"], out["most other_cpu (cores)"]),
                         (0.5, 0.1))


class Scenes(unittest.TestCase):
    def refuse(self, **more):
        with self.assertRaises(t.Stop):
            t.check_scene(scene(**more))

    def test_fields(self):
        t.check_scene(scene())
        self.refuse(extra=1)
        self.refuse(mode="other")
        self.refuse(measure="fps")
        self.refuse(window_ms=0)
        self.refuse(cycles="auto")
        self.refuse(status={})
        self.refuse(work={"x": 1})
        self.refuse(work={"icount": 1.5})
        self.refuse(reaches="")
        self.refuse(measure="speed")  # nothing says that the host is below the frame limit
        t.check_scene(scene(measure="speed", frame_limit={"what": "60", "below": "40 counted"}))
        with self.assertRaises(t.Stop):
            t.name_ok("../x")

    def test_threads_need_a_reason(self):
        for name in ("RUST_DOS_VOODOO_THREADS", "rust_dos_voodoo_threads"):
            self.refuse(env={name: "0"})
            t.check_scene(scene(env={name: "0"}, env_reason="why"))
        self.refuse(env={"SDL_AUDIO_DRIVER": "dummy"})
        self.refuse(env={"PATH": "x"})
        self.refuse(env={"RUST_DOS_RUN_LOCK_DIR": "x"})

    def test_environment_keeps_only_the_locks_and_the_scenes(self):
        inherited = {"PATH": "p", "RUST_DOS_VOODOO_THREADS": "0", "RUST_DOS_OTHER": "1",
                     "SDL_AUDIO_DRIVER": "dummy", "RUST_DOS_RUN_LOCK_HELD": "h",
                     "RUST_DOS_RUN_LOCK_DIR": "d", "RUST_DOS_RUN_LOCK_X": "x",
                     "RUST_DOS_TIMING_DIR": "w", "RUST_DOS_QUIET_FLAG": "f"}
        with mock.patch.dict(t.os.environ, inherited, clear=True):
            for saving in (True, False):
                env = t.environment(scene(), "C:/b/rust-dos.exe", saving)
                self.assertEqual({k for k in env if k.startswith("RUST_DOS_")},
                                 {"RUST_DOS_RUN_LOCK_HELD", "RUST_DOS_RUN_LOCK_DIR"})
                self.assertEqual(env.get("SDL_AUDIO_DRIVER"), None if saving else "wasapi")
                self.assertTrue(env["PATH"].startswith("C:/b"))
            env = t.environment(scene(env={"RUST_DOS_A": "2"}), "C:/b/rust-dos.exe", False)
            self.assertEqual(env["RUST_DOS_A"], "2")

    def test_folders(self):
        with mock.patch.dict(t.os.environ, {}, clear=True):
            with self.assertRaisesRegex(t.Stop, "RUST_DOS_TIMING_DIR"):
                t.folders()
            got = t.folders("/w")
            self.assertEqual([got[k].rsplit("/", 1)[1] for k in ("scenes", "live", "out")],
                             ["scenes", "live", "out"])
            self.assertTrue(got["out"].endswith("/w/out"))
            self.assertTrue(t.folders(None, "/s", "/l", "/o")["live"].endswith("/l"))
            with self.assertRaisesRegex(t.Stop, "differ"):
                t.folders("/w", live="/w/out")
            for first, second in [("scenes", "live"), ("scenes", "out"), ("live", "out")]:
                with self.subTest(first=first, second=second):
                    paths = {first: "same", second: "temp/../same"}
                    with self.assertRaisesRegex(t.Stop, "differ"):
                        t.folders("work", **paths)
        with mock.patch.dict(t.os.environ, {"RUST_DOS_TIMING_DIR": "/e",
                                            "RUST_DOS_TIMING_LIVE": "/v"}, clear=True):
            got = t.folders()
            self.assertTrue(got["scenes"].endswith("/e/scenes"))
            self.assertTrue(got["live"].endswith("/v"))
            self.assertTrue(t.folders(live="/x")["live"].endswith("/x"))  # an option wins

    def test_each_folder_option_overrides_only_its_own_environment_setting(self):
        root = pathlib.Path.cwd()
        env = {
            "RUST_DOS_TIMING_DIR": "work",
            "RUST_DOS_TIMING_SCENES": "plans",
            "RUST_DOS_TIMING_LIVE": "live",
            "RUST_DOS_TIMING_OUT": "results",
        }
        expected = {
            "scenes": (root / "plans").as_posix(),
            "live": (root / "live").as_posix(),
            "out": (root / "results").as_posix(),
        }
        with mock.patch.dict(t.os.environ, env, clear=True):
            self.assertEqual(t.folders(), expected)
            for name in expected:
                with self.subTest(name=name):
                    self.assertEqual(
                        t.folders(**{name: "chosen"}),
                        {**expected, name: (root / "chosen").as_posix()},
                    )


class Replies(unittest.TestCase):
    """One small server, which sends `reply` as it is, or nothing."""

    def ask(self, reply, limit=5, parse=False):
        listener = socket.create_server(("127.0.0.1", 0))
        seen = []

        def serve():
            with contextlib.suppress(OSError):
                while True:
                    c, _ = listener.accept()
                    with c:
                        seen.append(c.recv(65536))
                        if reply is None:
                            time.sleep(1)
                        else:
                            c.sendall(reply)

        threading.Thread(target=serve, daemon=True).start()
        server = t.Server(listener.getsockname()[1], time.monotonic() + 30)
        try:
            call = server.json if parse else server.ask
            result = call("GET", "/api/status", limit=limit)
        except t.Stop as e:
            result = e
            with self.assertRaisesRegex(t.Stop, "not sent"):
                server.ask("GET", "/api/status")
        finally:
            listener.close()
        self.assertEqual(len(seen), 1)  # sent once, and nothing after a failure
        return result

    def test_replies(self):
        def http(code, body, length=None):
            return b"HTTP/1.1 %d x\r\nContent-Length: %d\r\n\r\n%s" % (
                code, len(body) if length is None else length, body)

        self.assertEqual(self.ask(http(200, b'{"a":1}'), parse=True), {"a": 1})
        for bad in (http(504, b"{}"), http(409, b"{}"), http(500, b"{}"), http(200, b"{}", 9),
                    b"HTTP/1.1 200 x\r\n\r\n{}", b"", b"junk\r\n\r\n"):
            self.assertIsInstance(self.ask(bad), t.Stop, bad)
        for bad in (b"[]", b"{"):
            self.assertIsInstance(self.ask(http(200, bad), parse=True), t.Stop, bad)
        self.assertIsInstance(self.ask(None, limit=0.2), t.Stop)  # a timeout

    def test_no_server_and_the_runs_limit(self):
        with socket.create_server(("127.0.0.1", 0)) as s:
            port = s.getsockname()[1]
        with self.assertRaises(t.Stop):
            t.Server(port, time.monotonic() + 5).ask("GET", "/")
        with self.assertRaisesRegex(t.Stop, "not sent"):
            t.Server(port, time.monotonic() - 1).ask("GET", "/")

    def test_port(self):
        line = b"[DEBUG] Debug server listening on http://127.0.0.1:%d/\r\n"
        self.assertEqual(t.find_port(b"x\r\n" + line % 4000), 4000)
        self.assertIsNone(t.find_port((line % 4000)[:-2]))
        with self.assertRaises(t.Stop):
            t.find_port(line % 4000 + line % 4001)
        with tempfile.TemporaryDirectory() as home:
            t.save_new(home + "/stdout.txt", line % 4000)
            p = types.SimpleNamespace(pid=77, poll=lambda: None)
            with mock.patch.object(t, "powershell", return_value=("77\r\n", 1)):
                self.assertEqual(t.wait_port(p, home, time.monotonic() + 5), 4000)
                with self.assertRaisesRegex(t.Stop, "in time"):
                    t.wait_port(p, home, time.monotonic() - 1)
                p.poll = lambda: 1
                with self.assertRaisesRegex(t.Stop, "ended"):
                    t.wait_port(p, home, time.monotonic() + 5)
            p.poll = lambda: None
            for owner in ("78", "", "77 78"):
                with mock.patch.object(t, "powershell", return_value=(owner, 1)), \
                        self.assertRaisesRegex(t.Stop, "isn't our"):
                    t.wait_port(p, home, time.monotonic() + 5)

    def test_setup_and_load(self):
        s, good = scene(), {"video": {"fps_cap": None, "voodoo": {"opengl": False}}}
        t.check_setup(s, good, {"audio_driver": "wasapi"})
        wasapi = {"audio_driver": "wasapi"}
        for status, stats in (
                (good, {"audio_driver": "dummy"}), (good, {}),
                ({"video": {"fps_cap": "auto", "voodoo": {"opengl": False}}}, wasapi),
                ({"video": {"voodoo": {"opengl": False}}}, wasapi),
                ({"video": {"fps_cap": None, "voodoo": {"opengl": True}}}, wasapi),
                ({"video": {"fps_cap": None, "voodoo": {"opengl": 0}}}, wasapi),
                ({"video": {"fps_cap": None, "voodoo": None}}, wasapi)):
            with self.assertRaises(t.Stop):
                t.check_setup(s, status, stats)
        t.check_load(scene(), {"loaded": "x"})  # no differences: the field is left out
        s = scene(differences=["a"])
        t.check_load(s, {"differences": ["a"]})
        for reply in ({}, {"differences": ["a", "b"]}, {"differences": ["a"], "warnings": ["w"]},
                      {"differences": ["a"], "missing": ["m"]}):
            with self.assertRaises(t.Stop):
                t.check_load(s, reply)


class FakeServer:
    """The replies of a run whose time moves 1 s a status."""
    frame = {"cpu_use": 95}

    def __init__(self, *, frames_per_tick=None, **changed):
        self.ms, self.sent, self.changed = 1000, [], changed
        self.frames_per_tick = frames_per_tick

    def ask(self, method, path, body=None, limit=30):
        self.sent.append((method, path))
        return b"png"

    def json(self, method, path, body=None, limit=30):
        self.sent.append((method, path))
        if path == "/api/status":
            self.ms += 1000
            activity = {"emulated_ns": self.ms * 1_000_000}
            if self.frames_per_tick is not None:
                activity["frames_drawn"] = self.ms // 1000 * self.frames_per_tick
            return {"activity": activity, "icount": self.ms * 10,
                    "paused": True, "deterministic": {"start_time": "1999-06-01 12:00:00"},
                    "video": {"fps_cap": None, "voodoo": {"opengl": False}}, **self.changed}
        return {"/api/stats": {"audio_driver": "wasapi", "frame": self.frame},
                "/api/speed": {"cycles": self.changed.get("cycles", "150000")},
                "/api/state/load": {"loaded": "x.state"},
                "/api/control/resume": {"op": 1}}.get(path, {"reason": "time"})


class SaveServer:
    """The replies of a save's run, which stops `late` ns after each time."""

    def __init__(self, **changed):
        self.ns, self.byte, self.sent, self.asked = 3, 0xE0, [], 0
        self.c = dict({"startup": "startup", "paused": True, "start_time": "1999-06-01 12:00:00",
                       "late": 0, "reason": "time", "held": True, "state": "done",
                       "end": "input_delivered"}, **changed)

    def ask(self, method, path, body=None, limit=30):
        self.sent.append((method, path, body))
        return b"png"

    def json(self, method, path, body=None, limit=30):
        self.sent.append((method, path, body))
        c = self.c
        if path == "/api/status":
            self.asked += 1
            if c.get("start_moves") and self.asked == 3:
                self.ns += 1
            return {"activity": {"emulated_ns": self.ns}, "icount": self.ns // 1_000_000,
                    "paused": c["paused"], "deterministic": {"start_time": c["start_time"]}}
        if path.startswith("/api/memory"):
            if method == "PUT":
                self.byte = self.byte if c.get("stuck") else int(body["hex"], 16)
            on = c.get("lock_at_end") and self.ns >= 1_000_000_000
            return {"hex": None if "byte" in c else "%02X" % (self.byte | (0x20 if on else 0))}
        if path == "/api/control/resume":
            self.ns = body["until_ms"] * 1_000_000 + c["late"]
            return {"op": 1}
        if path == "/api/control/wait?timeout_ms=20000":
            return {"reason": c["startup"]}
        if path.startswith("/api/control/wait?op=1&"):
            return {"reason": c["reason"]}
        if path.startswith("/api/input/batch"):
            return {"ok": True, "held": c["held"], "op": 7}
        if path == "/api/ops/7":
            return {"state": c["state"], "end": {"type": c["end"], "emu_ns": 600_000_000}}
        if path == "/api/state/save":
            return {}
        raise AssertionError(path)


EMULATOR = types.SimpleNamespace(pid=77)


class Runs(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.mkdtemp().replace("\\", "/")
        self.addCleanup(shutil.rmtree, self.folder)
        dirs = {k: "%s/%s" % (self.folder, k) for k in ("scenes", "live", "out")}
        for patch in (mock.patch.dict(t.DIRS, dirs), mock.patch.object(t.time, "sleep"),
                      mock.patch.object(t, "processes", return_value=[])):
            patch.start()
            self.addCleanup(patch.stop)
        for sub in ("live", "out", "scenes/a/seed/overlay"):
            os.makedirs("%s/%s" % (self.folder, sub))
        self.home, self.state = self.folder + "/scenes/a", self.folder + "/x.state"
        builds = {}
        for side in ("main", "branch"):
            exe = "%s/bin-%s/rust-dos.exe" % (self.folder, side)
            os.mkdir(os.path.dirname(exe))
            t.save_new(exe, side.encode())
            t.save_new(os.path.dirname(exe) + "/SDL3.dll", b"sdl")
            builds[side] = {"exe": exe, "exe_sha256": t.sha(exe),
                            "sdl3_sha256": t.sha(os.path.dirname(exe) + "/SDL3.dll")}
        t.save_new(self.home + "/scene.json", scene(builds=builds))
        t.save_new(self.home + "/time.conf", b"mount c {live}/overlay")
        t.save_new(self.home + "/save.conf", b"save")
        t.save_new(self.home + "/plan.json", plan())
        t.save_new(self.home + "/seed/overlay/file", b"file")
        for side in ("main", "branch"):
            made = "%s/states/%s" % (self.home, side)
            shutil.copytree(self.home + "/seed", made + "/seed")
            t.save_new(made + "/scene.state", b"state")
            t.save_new(made + "/inputs.json", t.base_inputs("a"))
        t.save_new(self.home + "/pins.json", t.all_inputs("a"))

    def write(self, path, data):
        with open(path, "wb") as f:
            f.write(data)

    def read(self, path):
        with open(path, "rb") as f:
            return f.read()

    def test_a_changed_input_stops_it(self):
        t.check_pins("a")
        for path in ("scenes/a/time.conf", "scenes/a/states/main/scene.state",
                     "scenes/a/states/branch/seed/new", "scenes/a/seed/new",
                     "bin-main/rust-dos.exe", "bin-branch/SDL3.dll"):
            path = "%s/%s" % (self.folder, path)
            old = self.read(path) if os.path.exists(path) else None
            self.write(path, b"changed")
            with self.assertRaises(t.Stop, msg=path):
                t.check_pins("a")
            if old is None:
                os.remove(path)
            else:
                self.write(path, old)
        t.check_pins("a")

    def test_a_link_stops_it(self):
        attributes = types.SimpleNamespace(st_mode=0o40755, st_file_attributes=0x400)
        with mock.patch.object(t.os, "lstat", return_value=attributes), \
                self.assertRaisesRegex(t.Stop, "a link"):
            t.contents(self.home)
        attributes = types.SimpleNamespace(st_mode=0o120777)  # a symbolic link elsewhere
        with mock.patch.object(t.os, "lstat", return_value=attributes), \
                self.assertRaisesRegex(t.Stop, "a link"):
            t.contents(self.home)

    def timed(self, server, timed):
        with mock.patch.object(t, "cpu_s", side_effect=[1.0 * i for i in range(1, 40)]) as cpu, \
                mock.patch.object(t, "busy_s",
                                  side_effect=[2.0 * i for i in range(1, 40)]) as busy, \
                mock.patch.object(t.time, "perf_counter",
                                  side_effect=[3.0 * i for i in range(1, 40)]) as wall:
            out = t.time_scene(EMULATOR, server, scene(), self.state, self.folder, timed)
        os.remove(self.folder + "/end.png")
        return out, (cpu.called, busy.called, wall.called)

    def test_a_trial_makes_the_calls_and_has_no_figures(self):
        with mock.patch.object(t, "measure", wraps=t.measure) as measure:
            out, read = self.timed(FakeServer(), False)
        self.assertEqual((set(out), read),
                         ({"from_ms", "to_ms", "work", "processes"}, (True, True, False)))
        for end in measure.call_args[0][:2]:
            self.assertEqual(set(end), {"ms", "work"})
        for name in ("cpu_s", "busy_s"):
            with mock.patch.object(t, name, side_effect=t.Stop("no processor times")), \
                    mock.patch.object(t, "busy_s" if name == "cpu_s" else "cpu_s",
                                      return_value=1.0), \
                    self.assertRaisesRegex(t.Stop, "no processor times"):
                t.time_scene(EMULATOR, FakeServer(), scene(), self.state, self.folder, False)
        with mock.patch.object(FakeServer, "frame", {}), \
                self.assertRaisesRegex(t.Stop, "frame.cpu_use"):
            self.timed(FakeServer(), False)
        server = FakeServer()
        out, read = self.timed(server, True)
        self.assertEqual((out["frame.cpu_use at the ends"], read), ([95, 95], (True, True, True)))
        self.assertLess(server.sent.index(("POST", "/api/fps_cap")),
                        server.sent.index(("POST", "/api/control/resume")))

    def test_a_timed_window_reads_game_frames_from_status(self):
        out, _ = self.timed(FakeServer(frames_per_tick=30), True)
        self.assertEqual((out["from_ms"], out["to_ms"]), (5000, 17000))
        self.assertEqual((out["host_seconds"], out["host_cpu_seconds"]), (36, 12))
        self.assertEqual((out["guest_frames_drawn"], out["guest_fps"]), (360, 10))
        missing, _ = self.timed(FakeServer(), True)
        self.assertIsNone(missing["guest_frames_drawn"])
        self.assertIsNone(missing["guest_fps"])

    def test_a_window_records_the_other_processes(self):
        # The window runs from 5 to 17 s and status moves 1 s a call, so
        # the lists are at 5 s (the mark) and then once a host second.
        lists = [[proc(77, "rust-dos.exe", cpu=1), proc(8, "TiWorker.exe", cpu=10)],
                 [proc(77, "rust-dos.exe", cpu=5), proc(8, "TiWorker.exe", cpu=13),
                  proc(9, "sleep.exe", parent=8, start=DAY + 5, cpu=0.01)],
                 [proc(77, "rust-dos.exe", cpu=9), proc(9, "sleep.exe", 8, DAY + 5, cpu=0.02)]]
        clock = iter(range(0, 1000, 2))  # 2 s between two calls: a list at each poll
        with mock.patch.object(t, "processes", side_effect=lists + [lists[-1]] * 20) as listed, \
                mock.patch.object(t.time, "monotonic", lambda: next(clock)):
            out, _ = self.timed(FakeServer(), True)
        self.assertEqual(listed.call_count, 13)  # at 5 s, and at 6 to 17 s
        self.assertEqual(out["processes"], {
            "started": [["sleep.exe", 9, "TiWorker.exe", 0.02]],
            "ended": [["TiWorker.exe", 8, 3]],
            "cpu": [["TiWorker.exe", 8, 3]], "cpu_s": 3.02})

    def test_timed_run_stops(self):
        for changed in ({"cycles": "max"}, {"video": {"fps_cap": 60, "voodoo": {"opengl": False}}}):
            with self.assertRaisesRegex(t.Stop, "other cycles|not as the scene says"), \
                    mock.patch.object(t, "cpu_s", return_value=1.0), \
                    mock.patch.object(t, "busy_s", return_value=1.0):
                t.time_scene(EMULATOR, FakeServer(**changed), scene(), self.state, self.folder,
                             False)

    def save(self, server):
        if os.path.exists(self.folder + "/saved.png"):
            os.remove(self.folder + "/saved.png")
        return t.save_state(server, scene(), "a", self.folder)

    def test_save_plays_the_plan(self):
        server = SaveServer()
        out = self.save(server)
        self.assertEqual(out["stops"], [[ms, ms * 1_000_000, ms] for ms in (500, 900, 1000)])
        self.assertEqual(out["inputs"], [{"ms": 500, "op": 7, "sent_ns": 500_000_000,
                                          "delivered_ns": 600_000_000}])
        self.assertEqual(out["locks_cleared_ns"], 3)
        bodies = [x for x in server.sent if x[0] != "GET"]
        self.assertEqual(bodies[0],
                         ("PUT", "/api/memory", {"addr": "phys:417", "hex": "80", "expect": "E0"}))
        self.assertEqual([x[2]["until_ms"] for x in bodies if x[1] == "/api/control/resume"],
                         [500, 900, 1000])
        self.assertEqual([x[1:] for x in bodies if "input" in x[1]],
                         [("/api/input/batch?wait=false", {"events": ENTER})])
        self.assertEqual(bodies[-1][1], "/api/state/save")
        pictures = [x for x in server.sent if x[1] == "/api/screenshot"]
        self.assertEqual(len(pictures), 1)  # the plan's shots aren't taken

    def test_save_settles_clicks_as_the_plan_says(self):
        click = {"type": "mouse", "action": "click", "x": 1, "y": 2}
        move = {"type": "mouse", "action": "move", "x": 1, "y": 2}
        press = {"type": "mouse", "action": "click"}
        own = dict(click, settle_ms=30)
        for more, waits in (({}, []), ({"click_settle_ms": 50}, [{"type": "wait", "ms": 50}])):
            os.remove(self.home + "/plan.json")
            t.save_new(self.home + "/plan.json",
                       json.dumps(plan({"ms": 500, "input": [click, own]}, **more)).encode())
            server = SaveServer()
            self.save(server)
            sent = [x[2] for x in server.sent if "input" in x[1]]
            self.assertEqual(sent, [{"events": [move, *waits, press, own]}])

    def test_save_stops(self):
        for text, changed in (
                ("no startup pause", {"startup": "time"}), ("not paused", {"paused": False}),
                ("not paused", {"start_time": "other"}), ("can't be read", {"byte": None}),
                ("locks are still on", {"stuck": True}),
                ("emulated time passed", {"start_moves": True}),
                ("isn't there", {"late": 200_000_001}), ("isn't there", {"late": -1}),
                ("isn't there", {"reason": "breakpoint"}), ("wasn't held", {"held": False}),
                ("wasn't held", {"held": None}), ("wasn't delivered", {"state": "pending"}),
                ("wasn't delivered", {"state": "cancelled"}),
                ("isn't its delivery", {"end": "paused"}),
                ("is on at the save", {"lock_at_end": True})):
            server = SaveServer(**changed)
            with self.assertRaisesRegex(t.Stop, text, msg=changed):
                self.save(server)
            self.assertNotIn("/api/state/save", [x[1] for x in server.sent], changed)
        self.save(SaveServer(late=200_000_000))

    def test_the_committed_plans_format(self):
        s = scene()
        self.assertEqual([x["ms"] for x in t.plan_stops(plan(), s)], [500, 900])
        # At save_ms, so not sent.
        self.assertEqual(t.plan_stops(plan({"ms": 1000, "input": ENTER}), s), [])
        self.assertEqual(t.plan_stops(plan({"ms": 1000}, {"break": {}}), s), [])
        # Another speed than the scene's.
        self.assertEqual(len(t.plan_stops(plan(cycles=100000), s)), 2)
        for text, bad in (
                ("no stops", {"cycles": 150000, "start_time": s["start_time"],
                              "events": [[500, "key", "enter"]]}),
                *(("plan's cycles", plan(cycles=x)) for x in (0, -1, "auto", 1.5, True, None)),
                ("its start time", plan(start_time="x")),
                ("break stop", plan({"break": {"limit_ms": 5000}}, {"ms": 2000})),
                ("not a stop", plan({"ms": 500, "send": ENTER})),
                ("not a stop", plan({"ms": 500.0})),
                ("not a stop", plan({"shot": "a"})),
                ("not after 500", plan({"ms": 500}, {"ms": 500})),
                ("list of events", plan({"ms": 500, "input": []})),
                ("list of events", plan({"ms": 500, "input": ENTER[0]})),
                ("can't press", plan({"ms": 500, "input": [{"type": "key", "key": "CapsLock"}]})),
                ("can't press", plan({"ms": 500, "input": [{"type": "key", "scancode": 58}]}))):
            with self.assertRaisesRegex(t.Stop, text):
                t.plan_stops(bad, s)

    def test_nothing_is_held_at_the_save(self):
        def ok(*events):
            second = {"ms": 600, "input": list(events[1:])} if events[1:] else {"ms": 600}
            return t.plan_stops(plan({"ms": 500, "input": list(events[:1])}, second,
                                     {"ms": 2000, "input": ENTER}), scene())

        w, left = {"type": "key", "key": "w"}, {"type": "mouse", "action": "down"}
        ok(dict(w, hold_ms=6000))  # its delivery is checked instead
        ok({"type": "mouse", "dx": 1, "dy": 0})  # a move without its action
        ok(dict(w, action="down"), dict(w, key="W", action="up"))
        ok(dict(w, action="down", mods=["ctrl"]), dict(w, action="up", mods=["ctrl"]))
        ok(left, dict(left, action="up", button="left"))
        ok(left, {"type": "mouse", "action": "click"})
        for events in ([dict(w, action="down")], [left],
                       [left, {"type": "mouse", "dx": 1, "dy": 0}],
                       [left, dict(left, action="up", button="right")],
                       [dict(w, action="down", mods=["ctrl"]), dict(w, action="up")],
                       [dict(w, action="up"), dict(w, action="down")]):
            with self.assertRaisesRegex(t.Stop, "still held"):
                ok(*events)

    def test_a_bad_plan_stops_before_the_session_starts(self):
        self.write(self.home + "/plan.json", json.dumps(plan({"break": {}})).encode())
        shutil.rmtree(self.home + "/states")
        with self.assertRaisesRegex(t.Stop, "break stop"):
            t.session("prepare", "p", ["a"], "main")
        self.assertEqual(os.listdir(self.folder + "/out"), [])

    def test_a_missing_folder_stops_it_and_isnt_made(self):
        shutil.rmtree(self.folder + "/live")
        with self.assertRaisesRegex(t.Stop, "no folder .*/live"):
            t.session("trial", "p", ["a"])
        self.assertFalse(os.path.exists(self.folder + "/live"))

    def test_one_run_moves_its_folder_only_after_a_good_run(self):
        p = mock.Mock(pid=77)
        p.poll.side_effect = [None, None]
        os.mkdir(self.folder + "/out/s")
        with mock.patch.object(t.subprocess, "Popen", return_value=p) as popen, \
                mock.patch.object(t, "wait_port", return_value=1), \
                mock.patch.object(t, "time_scene", return_value={"work": {}}) as timed:
            out = t.one_run(self.folder + "/out/s", "run", "a", "control", "00-control")
            self.assertEqual(popen.call_args[0][0][0], self.folder + "/bin-main/rust-dos.exe")
            self.assertIn("--fps-cap", popen.call_args[0][0])
            self.assertEqual((out["side"], out["pid"], os.listdir(self.folder + "/live")),
                             ("control", 77, []))
            self.assertIn("env", out)
            self.assertEqual(self.read(self.folder + "/out/s/00-control/run.conf"),
                             ("mount c %s/live/a/overlay" % self.folder).encode())
            p.kill.assert_called_once_with()
            p.reset_mock()
            p.poll.side_effect = [None]
            timed.side_effect = t.Stop("504")
            with self.assertRaisesRegex(t.Stop, "504"):
                t.one_run(self.folder + "/out/s", "run", "a", "main", "01-main")
            p.kill.assert_called_once_with()
            self.assertEqual(os.listdir(self.folder + "/live"), ["a"])
            with self.assertRaisesRegex(t.Stop, "left in"):
                t.one_run(self.folder + "/out/s", "run", "a", "main", "02-main")
        self.assertFalse(os.path.exists(self.folder + "/out/s/01-main"))

    def test_a_state_keeps_its_overlays_and_a_load_puts_them_in_the_live_folder(self):
        """A state saved since #2597 has its drives' overlays beside it
        (scene.C.overlay). prepare keeps them with the state. A timed run
        loads the state where it is, and names a folder in its live folder
        for each overlay, so that the load doesn't put it in the system's
        temporary folder and the run's kept folder shows what it wrote."""
        shutil.rmtree(self.home + "/states/branch")
        os.mkdir(self.folder + "/out/s")

        def save(server, s, name, home):
            t.save_new(home + "/scene.state", b"state")
            os.makedirs(home + "/scene.C.overlay/WINDOWS")
            t.save_new(home + "/scene.C.overlay/WINDOWS/SYSTEM.DAT", b"saved")
            return {"stops": []}

        loaded = []

        def timed(p, server, s, state, home, timing):
            loaded.append(t.load_request(state, home))
            return {"work": {}}

        for kind, side in (("prepare", "branch"), ("trial", "branch"), ("run", "branch")):
            p = mock.Mock(pid=77)
            p.poll.side_effect = [None, None]
            with mock.patch.object(t.subprocess, "Popen", return_value=p), \
                    mock.patch.object(t, "wait_port", return_value=1), \
                    mock.patch.object(t, "save_state", save), \
                    mock.patch.object(t, "time_scene", timed):
                t.one_run(self.folder + "/out/s", kind, "a", side, kind)
        made = self.home + "/states/branch"
        self.assertEqual(t.state_overlays(made), ["scene.C.overlay"])
        self.assertEqual(self.read(made + "/scene.C.overlay/WINDOWS/SYSTEM.DAT"), b"saved")
        live = "%s/live/a" % self.folder
        want = {"path": (made + "/scene.state").replace("/", "\\"),
                "overlays": {"C": (live + "/loaded-C").replace("/", "\\")}}
        self.assertEqual(loaded, [want, want])
        # A state without overlays (from before #2597) names none.
        loaded.clear()
        p = mock.Mock(pid=77)
        p.poll.side_effect = [None, None]
        with mock.patch.object(t.subprocess, "Popen", return_value=p), \
                mock.patch.object(t, "wait_port", return_value=1), \
                mock.patch.object(t, "time_scene", timed):
            t.one_run(self.folder + "/out/s", "run", "a", "main", "old")
        self.assertEqual(loaded, [{"path": (self.home + "/states/main/scene.state")
                                   .replace("/", "\\")}])

    def test_live_and_out_on_two_drives_stop_it(self):
        real = os.stat

        def stat(path, *a, **k):
            st = real(path, *a, **k)
            if str(path).replace("\\", "/").endswith("/out"):
                # Keep the other fields: os.path.isdir reads st_mode
                # through os.stat on Linux and macOS.
                fields = list(st)
                fields[2] = st.st_dev + 1
                return os.stat_result(fields)
            return st

        with mock.patch.object(t.os, "stat", stat), \
                self.assertRaisesRegex(t.Stop, "one drive"):
            t.session("trial", "p", ["a"])
        self.assertEqual(os.listdir(self.folder + "/out"), [])

    def test_a_save_takes_the_plans_cycles_and_a_timed_run_the_scenes(self):
        self.write(self.home + "/plan.json", json.dumps(plan(cycles=100000)).encode())
        shutil.rmtree(self.home + "/states/branch")
        os.mkdir(self.folder + "/out/s")

        def save(server, s, name, home):
            t.save_new(home + "/scene.state", b"state")
            return {"stops": []}

        for kind, side, cycles in (("prepare", "branch", "100000"), ("trial", "main", "150000"),
                                   ("run", "main", "150000")):
            p = mock.Mock(pid=77)
            p.poll.side_effect = [None, None]
            with mock.patch.object(t.subprocess, "Popen", return_value=p) as popen, \
                    mock.patch.object(t, "wait_port", return_value=1), \
                    mock.patch.object(t, "save_state", save), \
                    mock.patch.object(t, "time_scene", return_value={"work": {}}):
                out = t.one_run(self.folder + "/out/s", kind, "a", side, kind)
            args = popen.call_args[0][0]
            self.assertEqual([args[i + 1] for i, a in enumerate(args) if a == "--cycles"],
                             [cycles], kind)
            self.assertEqual((out["cycles"], out["plan_cycles"]), (150000, 100000))

    def test_the_speed_after_the_load_is_the_scenes(self):
        server = mock.Mock(wraps=FakeServer())
        with mock.patch.object(t, "cpu_s", return_value=1.0), \
                mock.patch.object(t, "busy_s", return_value=1.0):
            t.time_scene(EMULATOR, server, scene(), self.state, self.folder, False)
        sent = [c.args for c in server.json.call_args_list]
        self.assertEqual(sent[1:4:2], [sent[1], ("POST", "/api/speed", {"cycles": "150000"})])
        self.assertEqual(sent[1][1], "/api/state/load")

    def test_one_run_stops_before_it_starts_anything(self):
        with mock.patch.object(t.subprocess, "Popen") as popen:
            self.write(self.home + "/states/main/seed/new", b"x")
            with self.assertRaisesRegex(t.Stop, "seed"):
                t.one_run(self.folder, "run", "a", "main", "x")
            self.write(self.folder + "/bin-main/rust-dos.exe", b"other")
            with self.assertRaisesRegex(t.Stop, "pinned program"):
                t.one_run(self.folder, "run", "a", "main", "x")
        popen.assert_not_called()

    def session(self, hold, name="s", kind="run", clock=None, procs=None, **more):
        """What a session prints. `hold` takes the place of the lock."""
        me = proc(os.getpid(), "python.exe")
        out = io.StringIO()
        more.setdefault("settle_s", 0)
        with mock.patch.object(t, "processes", return_value=procs or [me]), \
                mock.patch.object(t, "hold", hold), \
                mock.patch.object(t, "clocks", side_effect=clock or (
                    lambda: {"wall": 0, "with_sleep": 0, "without": 0})), \
                contextlib.redirect_stdout(out):
            t.session(kind, name, ["a"], **more)
        return out.getvalue()

    def good(self, folder, index, kind, j, limit_s, other_cpu=0.1):
        results = t.read_json(folder + "/results.json")
        runs = [run(side, other_cpu=other_cpu) for side in j["sides"]]
        if kind == "run":
            limit = t.read_json(folder + "/session.json")["other_cpu_limit"]
            j = dict(j, over=[r["side"] for r in runs if r["other_cpu"] > limit])
            j["counted"] = not j["over"]
        results["jobs"].append(dict(j, runs=runs))
        t.replace(folder + "/results.json", results)

    def test_a_whole_session(self):
        printed = self.session(self.good)
        results = t.read_json(self.folder + "/out/s/results.json")
        self.assertIs(results["complete"], True)
        self.assertIn("indicative", results["verdicts"]["a"]["verdict"])
        self.assertIn("One pair at -2% or better is only an indication", printed)
        self.assertNotIn("cpu", self.session(self.good, "s2", "trial"))
        session = t.read_json(self.folder + "/out/s/session.json")
        self.assertEqual((session["dirs"]["live"], session["other_cpu_limit"]),
                         (self.folder + "/live", 0.5))
        with self.assertRaises(t.Stop):
            self.session(self.good)  # the session exists

    def test_a_first_pair_then_a_check_on_the_same_pinned_scene(self):
        pins = self.read(self.home + "/pins.json")
        loads = iter([0.7, 0.1])  # the first try is over 0.5 cores

        def hold(folder, index, kind, j, limit_s):
            self.good(folder, index, kind, j, limit_s, next(loads))

        printed = self.session(hold, "first", first_pair=True)
        results = t.read_json(self.folder + "/out/first/results.json")
        self.assertIs(results["complete"], True)
        self.assertEqual([(j["sides"], j["counted"]) for j in results["jobs"]],
                         [(["branch", "main"], False), (["branch", "main"], True)])
        v = results["verdicts"]["a"]
        self.assertEqual((v["verdict"], v["first pair (%)"], v["first_pair"]),
                         ("the branch isn't ahead in the first pair: +0.00%", 0.0, True))
        self.assertIn("a: the branch isn't ahead in the first pair", printed)
        self.assertIn("A first pair is one pair, the branch first", printed)
        self.assertNotIn("looks at its pairs", printed)
        self.assertIs(t.read_json(self.folder + "/out/first/session.json")["first_pair"], True)
        # The scene and its pins are as they were, and its check runs.
        self.assertEqual(self.read(self.home + "/pins.json"), pins)
        t.check_pins("a")
        printed = self.session(self.good, "check")
        v = t.read_json(self.folder + "/out/check/results.json")["verdicts"]["a"]
        self.assertEqual((v["verdict"], v["first_pair"]),
                         ("not over 2% slower in one pair (indicative)", False))
        self.assertIn("looks at its pairs", printed)
        with self.assertRaisesRegex(t.Stop, "only a run"):
            self.session(self.good, "trial", "trial", first_pair=True)

    def test_the_command_line(self):
        work = ["--work", self.folder]
        with mock.patch.object(t, "session") as session:
            t.main(work + ["run", "--first-pair", "--settle", "0", "x", "a"])
            self.assertIs(session.call_args.kwargs["first_pair"], True)
            t.main(work + ["run", "x", "a"])
            self.assertIs(session.call_args.kwargs["first_pair"], False)
        pins = self.read(self.home + "/pins.json")
        with self.assertRaisesRegex(t.Stop, "a is pinned already"):
            t.main(work + ["pin", "a"])
        self.assertEqual(self.read(self.home + "/pins.json"), pins)
        os.remove(self.home + "/pins.json")
        with contextlib.redirect_stdout(io.StringIO()) as out:
            t.main(work + ["pin", "a"])
        self.assertIn("pinned: ", out.getvalue())
        self.assertEqual(self.read(self.home + "/pins.json"), pins)

    def test_no_process_stops_it_by_its_name(self):
        """Servicing, builds and other emulators are judged by the processor
        time that other processes use in the windows, and not by name."""
        procs = [proc(os.getpid(), "python.exe")] + [
            proc(9 + i, name) for i, name in enumerate(
                ("TiWorker.exe", "TrustedInstaller.exe", "rustc.exe", "cargo.exe",
                 "rust-dos.exe", "git.exe", "bash.exe"))]
        self.session(self.good, procs=procs)
        self.assertIs(t.read_json(self.folder + "/out/s/results.json")["complete"], True)

    def test_a_pair_over_the_other_cpu_limit_is_run_again_in_the_same_order(self):
        loads = iter([0.1, 0.7, 0.1])  # the second pair is over 0.5 cores

        def hold(folder, index, kind, j, limit_s):
            self.good(folder, index, kind, j, limit_s, next(loads))

        def two(xs):  # a check that ends after two counted pairs
            return "not over 2% slower" if len(xs) == 2 else None

        with mock.patch.object(t, "judge_check", two):
            printed = self.session(hold)
        results = t.read_json(self.folder + "/out/s/results.json")
        jobs = results["jobs"]
        self.assertEqual([j["counted"] for j in jobs], [True, False, True])
        self.assertEqual([j["sides"] for j in jobs],
                         [["main", "branch"], ["branch", "main"], ["branch", "main"]])
        self.assertIn("pair 1 isn't counted", printed)
        v = results["verdicts"]["a"]
        self.assertEqual(v["pairs not counted (other_cpu of each run)"],
                         [[["branch", 0.7], ["main", 0.7]]])
        self.assertEqual(len(v["cpu, real pairs (%)"]["pairs"]), 2)
        # A higher limit counts the same pair.
        loads = iter([0.1, 0.7])
        with mock.patch.object(t, "judge_check", two):
            self.session(hold, "s2", other_cpu=0.75)
        self.assertEqual([j["counted"] for j in t.read_json(
            self.folder + "/out/s2/results.json")["jobs"]], [True, True])

    def test_too_many_pairs_over_the_limit_stop_the_session(self):
        def busy(*a):
            self.good(*a, other_cpu=0.9)

        with self.assertRaisesRegex(t.Stop, "over 0.5 cores in 4 pairs"):
            self.session(busy)
        results = t.read_json(self.folder + "/out/s/results.json")
        self.assertEqual(len(results["jobs"]), t.MAX_RERUNS + 1)
        self.assertIs(results["complete"], False)

    def test_a_stopped_session_has_no_result(self):
        def bad(*a):
            self.good(*a)
            raise t.Stop("the job ended with 1")

        with self.assertRaises(t.Stop):
            self.session(bad, "s3")
        self.assertIs(t.read_json(self.folder + "/out/s3/results.json")["complete"], False)
        with open(self.folder + "/out/s3/stopped.txt", encoding="utf-8") as f:
            self.assertIn("the job ended with 1", f.read())
        slept = [{"wall": 0, "with_sleep": 0, "without": 0},
                 {"wall": 9, "with_sleep": 9, "without": 0}]
        with self.assertRaisesRegex(t.Stop, "sleep"):
            self.session(self.good, "s4", clock=slept)

        def leaves(*a):
            self.good(*a)
            os.mkdir(self.folder + "/live/a")

        with self.assertRaisesRegex(t.Stop, "left in"):
            self.session(leaves, "s6")
        with self.assertRaises(t.Stop):
            self.session(self.good, "s7")
        os.rmdir(self.folder + "/live/a")
        for bad_limit in ({"other_cpu": 0}, {"other_cpu": float("nan")}, {"settle_s": -1}):
            with self.assertRaisesRegex(t.Stop, "limit"):
                self.session(self.good, "s8", **bad_limit)

    def test_the_quiet_flag(self):
        flag = self.folder + "/quiet"
        seen = []

        def hold(*a):
            seen.append(os.path.exists(flag))
            self.good(*a)

        self.session(hold, flag=flag)
        self.assertEqual((seen, os.path.exists(flag)), ([True], False))
        self.assertEqual(t.read_json(self.folder + "/out/s/session.json")["quiet_flag"],
                         [flag, True])

        def fails(*a):
            raise t.Stop("the job ended with 1")

        with self.assertRaises(t.Stop):
            self.session(fails, "s2", flag=flag)
        self.assertFalse(os.path.exists(flag))  # removed after a stop too
        # Someone else's flag stays.
        self.write(flag, b"the coordinator's")
        self.session(self.good, "s3", flag=flag)
        self.assertEqual(self.read(flag), b"the coordinator's")
        self.assertEqual(t.read_json(self.folder + "/out/s3/session.json")["quiet_flag"],
                         [flag, False])
        os.remove(flag)
        self.session(self.good, "s4", "trial", flag=flag)  # a trial makes none
        self.assertEqual(t.read_json(self.folder + "/out/s4/session.json")["quiet_flag"], None)

    def test_the_settle_time_comes_before_the_first_pair(self):
        order = []
        with mock.patch.object(t, "settle",
                               lambda folder, s, cpu: order.append(("settle", s, cpu))):
            self.session(lambda *a: order.append("hold") or self.good(*a), settle_s=120,
                         other_cpu=0.4)
            self.session(lambda *a: order.append("trial") or self.good(*a), "s2", "trial")
            self.session(lambda *a: order.append("hold") or self.good(*a), "s3", settle_s=0)
        self.assertEqual(order, [("settle", 120, 0.4), "hold", "trial", "hold"])

    def test_the_locks_exit_codes(self):
        j = {"sides": ["main", "branch"]}
        for i, (code, text) in enumerate(((3, "wasn't free"), (1, "ended with 1"))):
            with mock.patch.object(t.subprocess, "run",
                                   return_value=types.SimpleNamespace(returncode=code)), \
                    self.assertRaisesRegex(t.Stop, text):
                t.hold(self.folder, i, "run", j, 60)
        with mock.patch.object(t.subprocess, "run",
                               return_value=types.SimpleNamespace(returncode=0)) as ran:
            t.hold(self.folder, 2, "run", j, 60)
            self.assertEqual(ran.call_args[0][0][:2], ["rust-dos-lock", "exclusive"])
            t.hold(self.folder, 3, "trial", j, 60)
            self.assertEqual(ran.call_args[0][0][:2], ["rust-dos-lock", "shared"])
        with mock.patch.object(t.subprocess, "run",
                               side_effect=t.subprocess.TimeoutExpired("x", 1)), \
                self.assertRaisesRegex(t.Stop, "too long"):
            t.hold(self.folder, 4, "run", j, 60)

    def test_a_job_needs_its_session_and_the_same_script(self):
        folder, me = self.folder + "/out/j", os.getpid()
        os.mkdir(folder)
        t.save_new(folder + "/session.json", {
            "kind": "run", "script": t.sha(t.SELF), "driver": [5, DAY - 2],
            "dirs": dict(t.DIRS), "other_cpu_limit": 0.5})
        t.save_new(folder + "/job-00.json", {"scene": "a", "sides": ["main"], "pair": "real"})
        t.save_new(folder + "/results.json", {"complete": False, "jobs": [], "verdicts": {}})
        ours = [proc(me, "python.exe", 6, DAY), proc(6, "rust-dos-lock.exe", 5, DAY - 1),
                proc(5, "python.exe", 1, DAY - 2)]
        other = [ours[0], proc(6, "bash.exe", 5, DAY - 1), ours[2]]
        with mock.patch.object(t, "one_run", return_value=run("main")):
            with mock.patch.object(t, "processes", return_value=ours):
                t.job(folder, 0)
            for procs in (other, ours[:2], [ours[0], ours[1], proc(5, "python.exe", 1, DAY - 3)]):
                with mock.patch.object(t, "processes", return_value=procs), \
                        self.assertRaisesRegex(t.Stop, "wasn't"):
                    t.job(folder, 0)
            # A process that starts during the pair doesn't stop it.
            with mock.patch.object(t, "processes",
                                   side_effect=[ours, ours + [proc(9, "git.exe")]]):
                t.job(folder, 0)
            jobs = t.read_json(folder + "/results.json")["jobs"]
            self.assertEqual([(j["counted"], j["over"]) for j in jobs], [(True, [])] * 2)
            with mock.patch.object(t, "processes", return_value=ours), \
                    mock.patch.object(t, "one_run", return_value=run("main", other_cpu=0.6)):
                t.job(folder, 0)
            self.assertEqual(t.read_json(folder + "/results.json")["jobs"][-1]["over"], ["main"])
            with mock.patch.object(t, "sha", return_value="x"), \
                    self.assertRaisesRegex(t.Stop, "script"):
                t.job(folder, 0)


def system_process_information(entries, base):
    """A buffer laid out as NtQuerySystemInformation's, at address `base`."""
    size, raw = 96, bytearray()
    names = b"".join(e[2].encode("utf-16-le") for e in entries)
    at = base + size * len(entries)
    for i, (pid, parent, name, start, user, kernel) in enumerate(entries):
        entry = bytearray(size)
        struct.pack_into("<I", entry, 0, size if i + 1 < len(entries) else 0)
        struct.pack_into("<qqq", entry, 32, start, user, kernel)
        length = len(name.encode("utf-16-le"))
        struct.pack_into("<HHxxxxQ", entry, 56, length, length, at if name else 0)
        struct.pack_into("<QQ", entry, 80, pid, parent)
        raw += entry
        at += length
    return bytes(raw + names)


class Processes(unittest.TestCase):
    def test_the_list_is_read_from_windows_layout(self):
        base = 0x10000
        raw = system_process_information([
            (0, 0, "", DAY, 0, 50_000_000_000),  # idle: its time is the idle time
            (4, 0, "System", DAY + 1, 0, 30_000_000),
            (812, 4, "TiWorker.exe", DAY + 2, 20_000_000, 5_000_000)], base)
        self.assertEqual(t.parse_processes(raw, base), [
            proc(4, "System", 0, DAY + 1, 3.0), proc(812, "TiWorker.exe", 4, DAY + 2, 2.5)])

    @unittest.skipUnless(WINDOWS, "Windows' own call")
    def test_this_machines_list(self):
        procs = t.processes()
        me = [p for p in procs if p["pid"] == os.getpid()]
        self.assertEqual(len(me), 1)
        self.assertTrue(me[0]["name"].lower().startswith("python"))
        self.assertGreater(me[0]["cpu"], 0)
        self.assertNotIn(0, [p["pid"] for p in procs])

    def test_chain(self):
        procs = [proc(3, "a", 2, DAY), proc(2, "b", 1, DAY - 5), proc(1, "c", 9, DAY + 5)]
        # 1 is younger than 2: a reused PID.
        self.assertEqual([p["pid"] for p in t.chain(procs, 3)], [3, 2])

    def test_command_lines_need_the_same_start(self):
        found = [{"pid": 8, "line": "bash -c 'while :; do sleep 30; done'", "start": DAY + 7},
                 {"pid": 9, "line": "reused", "start": DAY + 99}]
        with mock.patch.object(t, "powershell", return_value=(json.dumps(found), 1)) as ps:
            lines = t.command_lines([proc(8, "bash.exe", start=DAY), proc(9, "x", start=DAY)])
        self.assertIn("ProcessId=8 or ProcessId=9", ps.call_args[0][0])
        self.assertEqual(lines, {(8, DAY): found[0]["line"]})
        with mock.patch.object(t, "powershell", return_value=("", 1)):
            self.assertEqual(t.command_lines([proc(8, "bash.exe")]), {})

    def settle(self, folder, look, seconds=120, lines=None):
        """settle() on a made-up machine. `look(n)` gives the process list
        and the other processes' busy time (s) of the nth look; what
        settle printed and returned, and the looks, are returned. Only
        the sleeps move the clock, which self.clock holds after it."""
        n, out, self.clock = [-1], io.StringIO(), [1000.0]

        def procs():
            n[0] += 1
            return look(n[0])[0]

        def sleep(s):
            self.clock[0] += s

        with mock.patch.object(t, "processes", procs), \
                mock.patch.object(t, "others_busy_s", lambda: look(n[0])[1]), \
                mock.patch.object(t, "command_lines", lines or (lambda procs: {})) as cl, \
                mock.patch.object(t.time, "sleep", sleep), \
                mock.patch.object(t.time, "monotonic", lambda: self.clock[0]), \
                contextlib.redirect_stdout(out):
            found = t.settle(folder, seconds, 0.5)
        return found, out.getvalue(), n[0] + 1, cl

    def test_settle_passes_short_commands_and_a_loops_sleep(self):
        """Other agents' one-second commands, a loop's `sleep` and
        Windows' small tasks start in it, and it passes."""
        me, host = proc(os.getpid(), "python.exe"), proc(5, "host.exe", start=DAY - 99)
        loop = proc(8, "bash.exe", start=DAY - 9)

        def look(n):
            # A new short process every 10 looks, and host.exe busy
            # at a fifth of a core.
            short = [proc(100 * i + n, name, parent=parent, start=DAY + n, cpu=0.2)
                     for i, (name, parent) in enumerate( (("sleep.exe", 8), ("git.exe", 5),
                                          ("taskhostw.exe", 700), ("Defrag.exe", 701)), 1)
                     if n % 10 == 3]
            return ([me, dict(host, cpu=0.05 * n), loop] + short, 0.05 * n + 0.01 * n)

        with tempfile.TemporaryDirectory() as folder:
            found, printed, looks, _ = self.settle(folder, look)
            record = t.read_json(folder + "/settle.json")
        self.assertEqual((found, printed, looks), ([], "", 481))
        self.assertEqual((record["quiet"], record["disturbances"], record["other_cpu_limit"]),
                         (True, [], 0.4))

    def test_a_process_over_its_budget_starts_the_settle_time_again(self):
        me, loop = proc(os.getpid(), "python.exe"), proc(8, "bash.exe", start=DAY - 9)
        build = proc(30, "cargo.exe", parent=8, start=DAY + 1)

        def look(n):
            # cargo appears in look 4 and uses 0.5 s a look until look 8.
            # It reaches NEW_CPU in look 5, and the stretch starts again
            # at look 6, where cargo is no longer new.
            procs = [me, loop] + ([dict(build, cpu=0.5 * (n - 3))] if 4 <= n < 9 else [])
            return procs, 0.5 * (min(n, 8) - 3) if n > 3 else 0

        with tempfile.TemporaryDirectory() as folder:
            found, printed, looks, _ = self.settle(folder, look)
            record = t.read_json(folder + "/settle.json")
        self.assertEqual(looks, 6 + 1 + 480)
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["processes"], [
            {"name": "cargo.exe", "pid": 30, "start": DAY + 1, "new": True,
             "parent": ["bash.exe", 8], "cpu_s": 1.0}])
        self.assertEqual(found[0]["after_s"], 1.25)
        self.assertIn("cargo.exe (30) (new), started by bash.exe (8), used 1.00 s. Starting the "
                      "120 s again.", printed)
        self.assertIs(record["quiet"], True)

    def test_the_others_total_starts_it_again(self):
        """An existing process, here another agent's emulator, is judged
        by the processor time that all of them use together."""
        me, emu = proc(os.getpid(), "python.exe"), proc(40, "rust-dos.exe", start=DAY - 99)

        def look(n):
            # A whole core until look 200, when the emulator ends.
            return ([me] + ([dict(emu, cpu=0.25 * n)] if n < 200 else []),
                    0.25 * min(n, 200))

        with tempfile.TemporaryDirectory() as folder:
            found, printed, looks, _ = self.settle(folder, look)
        # 48 s (0.4 cores over 120 s) is passed in look 193.
        self.assertEqual([d["after_s"] for d in found], [48.25])
        self.assertEqual(found[0]["processes"][0]["name"], "rust-dos.exe")
        self.assertIs(found[0]["processes"][0]["new"], False)
        self.assertIn("the other processes used 48.2 s of processor time, over 48.0 s",
                      printed)
        self.assertEqual(looks, 194 + 1 + 480)

    def test_with_no_quiet_stretch_it_stops_at_its_deadline(self):
        me, loop = proc(os.getpid(), "python.exe"), proc(8, "bash.exe", start=DAY - 9)

        def look(n):
            # A new busy process every 4 looks, which passes NEW_CPU
            # in its 4th.
            busy = proc(1000 + n // 4, "node.exe", parent=8, start=DAY + n // 4,
                        cpu=0.3 * (n % 4 + 1))
            return [me, loop, busy], 0

        line = {(8, DAY - 9): "bash -c 'while :; do node x.js; done'"}
        with tempfile.TemporaryDirectory() as folder:
            with self.assertRaisesRegex(
                    t.Stop, r"no quiet 120 s in 720 s.*node.exe \(\d+\) \(new\), started by "
                            r"bash.exe \(8\).*8: bash -c 'while"):
                self.settle(folder, look, lines=lambda procs: line)
            # It stops once a whole stretch can't end by the deadline,
            # 720 s after the start, without waiting for it.
            self.assertTrue(600 < self.clock[0] - 1000 <= 601, self.clock[0])
            record = t.read_json(folder + "/settle.json")
            self.assertIs(record["quiet"], False)
            self.assertGreater(len(record["disturbances"]), 100)
            # A PowerShell that fails still names the process.
            with self.assertRaisesRegex(t.Stop, r"node.exe .*Parents' command lines: none"):
                os.remove(folder + "/settle.json")
                self.settle(folder, look, lines=mock.Mock(side_effect=t.Stop("failed")))

    def test_a_disturbance_with_no_process_to_name(self):
        """Processes that start and end between two looks are still
        counted, by the machine's busy time."""
        me = proc(os.getpid(), "python.exe")
        d = t.disturbance({t.key(me): me}, {t.key(me): 0}, 31, 30)
        self.assertEqual(d["processes"], [])
        self.assertIn("no process is named", t.told(d))
        self.assertIsNone(t.disturbance({t.key(me): me}, {t.key(me): 0}, 29, 30))

    def test_a_disturbance_names_the_parent_under_a_reused_pid(self):
        """The processes seen in a stretch include ended ones whose PIDs
        Windows gave again: of those, the parent is the one that started
        last before the child. A parent that isn't seen has ended."""
        old, bash = proc(8, "git.exe", start=DAY - 50), proc(8, "bash.exe", start=DAY - 9)
        cargo = proc(30, "cargo.exe", parent=8, start=DAY + 1, cpu=2)
        orphan = proc(31, "node.exe", parent=9, start=DAY + 1, cpu=1.5)
        seen = {t.key(p): p for p in (old, bash, cargo, orphan)}
        d = t.disturbance(seen, {t.key(old): 0, t.key(bash): 0}, 4, 30)
        self.assertEqual([p["parent"] for p in d["processes"]], [["bash.exe", 8], [None, 9]])
        self.assertIn("node.exe (31) (new), started by a process that has ended (9)",
                      t.told(d))
        watch = t.Watch(99)
        watch.see([old])
        watch.see([bash, cargo])
        self.assertEqual(watch.report()["started"][1], ["cargo.exe", 30, "bash.exe", 2])

    @unittest.skipUnless(WINDOWS, "Windows' own call")
    def test_others_busy_s(self):
        self.assertGreaterEqual(t.others_busy_s(), 0)

    @unittest.skipUnless(WINDOWS, "Windows' own call")
    def test_clocks(self):
        zero = {"wall": 0, "with_sleep": 0, "without": 0}
        self.assertEqual(set(t.clocks()), set(zero))

    def test_check_clocks(self):
        zero = {"wall": 0, "with_sleep": 0, "without": 0}
        t.check_clocks(zero, zero, {"wall": 10.4, "with_sleep": 10, "without": 9.6})
        for now in ({"wall": 10, "with_sleep": 10, "without": 9.4},
                    {"wall": 10.6, "with_sleep": 10, "without": 10},
                    {"wall": 9.4, "with_sleep": 10, "without": 10}):
            with self.assertRaises(t.Stop):
                t.check_clocks(zero, zero, now)

    def test_powershell_stops(self):
        p = mock.Mock(pid=5, returncode=1)
        p.communicate.return_value = (b"", b"")
        with mock.patch.object(t.subprocess, "Popen", return_value=p), \
                self.assertRaisesRegex(t.Stop, "failed"):
            t.powershell("x")
        p.communicate.side_effect = [t.subprocess.TimeoutExpired("x", 60), (b"", b"")]
        with mock.patch.object(t.subprocess, "Popen", return_value=p), \
                self.assertRaisesRegex(t.Stop, "60 s"):
            t.powershell("x")


if __name__ == "__main__":
    unittest.main(verbosity=1)
