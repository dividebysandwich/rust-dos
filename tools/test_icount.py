#!/usr/bin/env python3
"""Tests of icount.py's own logic, with no cargo, Valgrind or WSL:

    python tools/test_icount.py
"""

import argparse
import importlib.util
import json
import os
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("icount", HERE / "icount.py")
icount = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(icount)

# One line of gungraun's --output-format=json, cut to what icount reads.
SUMMARY = {
    "module_path": "icount::cpu::slice",
    "id": "interpreter",
    "profiles": [
        {
            "tool": "Callgrind",
            "data": {
                "total": {
                    "metrics": {
                        "Ir": {
                            "change": {"diff_pct": "0", "factor": "1"},
                            "values": {"new": 1234567, "old": 1234500},
                        }
                    }
                }
            },
        }
    ],
}


class Sync(unittest.TestCase):
    def test_writes_changed_files_only_and_removes_others(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            src, dst = tmp / "src", tmp / "dst"
            (src / "a").mkdir(parents=True)
            (src / "a" / "x.rs").write_text("x")
            (src / "y.rs").write_text("y")
            files = {"a/x.rs": src / "a" / "x.rs", "y.rs": src / "y.rs"}
            self.assertEqual(icount.sync(files, dst), 2)
            nested = dst / "a" / "x.rs"
            self.assertEqual(nested.read_bytes(), b"x")
            self.assertEqual((dst / "y.rs").read_bytes(), b"y")
            # Cargo sees a rewritten source even if the bytes match.
            # Give it an old time so this also works on coarse clocks.
            os.utime(nested, (946684800, 946684800))
            before = nested.stat().st_mtime_ns
            self.assertEqual(icount.sync(files, dst), 0)
            self.assertEqual(nested.stat().st_mtime_ns, before)
            (src / "y.rs").write_text("Y")
            self.assertEqual(icount.sync(files, dst), 1)
            self.assertEqual((dst / "y.rs").read_bytes(), b"Y")
            self.assertEqual(nested.stat().st_mtime_ns, before)
            (src / "y.rs").write_text("y2")
            self.assertEqual(icount.sync(files, dst), 1)
            self.assertEqual((dst / "y.rs").read_text(), "y2")
            (dst / "old").mkdir()
            (dst / "old" / "z.rs").write_text("z")
            icount.sync({"y.rs": src / "y.rs"}, dst)
            self.assertEqual(sorted(p.name for p in dst.rglob("*")), ["y.rs"])
            self.assertEqual((dst / "y.rs").read_bytes(), b"y2")


class Summaries(unittest.TestCase):
    def test_name_and_count(self):
        line = json.loads(json.dumps(SUMMARY))
        self.assertEqual(icount.bench_name(line), "cpu/slice/interpreter")
        self.assertEqual(icount.total_ir(line), 1234567)

class Table(unittest.TestCase):
    def test_change_and_missing_sides(self):
        out = icount.table("0123456789ab", {"a": 1000, "gone": 5}, {"a": 990, "new": 7}, True)
        self.assertIn("| a | 1,000 | 990 | -10 (-1.000%) |", out)
        self.assertIn("| gone | 5 |  |  |", out)
        self.assertIn("| new |  | 7 |  |", out)
        self.assertIn("Base 012345678", out)

    def test_base_without_benchmarks(self):
        out = icount.table("0123456789ab", None, {"a": 1}, False)
        self.assertIn("The base has no instruction-count benchmarks.", out)


class Trees(unittest.TestCase):
    def test_runner_version_and_bench(self):
        with tempfile.TemporaryDirectory() as tmp:
            tree = pathlib.Path(tmp)
            (tree / "Cargo.lock").write_text(
                '[[package]]\nname = "gungraun-runner"\nversion = "0.20.1"\n'
            )
            (tree / "Cargo.toml").write_text('[[bench]]\nname = "icount"\nharness = false\n')
            self.assertEqual(icount.runner_version(tree), "0.20.1")
            self.assertTrue(icount.has_icount(tree))
            (tree / "Cargo.toml").write_text('[[bench]]\nname = "cpu"\n')
            self.assertFalse(icount.has_icount(tree))

    def test_a_program_has_the_gravis_patches(self):
        # A base from before the feature has them without it, and cargo
        # refuses to build it with a feature it doesn't know.
        with tempfile.TemporaryDirectory() as tmp:
            tree = pathlib.Path(tmp)
            (tree / "Cargo.toml").write_text('[features]\nsdl = []\n')
            self.assertEqual(icount.program_features(tree), "sdl")
            (tree / "Cargo.toml").write_text('[features]\nsdl = []\ngravis-patches = []\n')
            self.assertEqual(icount.program_features(tree), "sdl,gravis-patches")

    def test_wsl_path(self):
        if sys.platform != "win32":
            self.skipTest("Windows paths")
        self.assertEqual(icount.to_wsl(r"C:\src\rust-dos"), "/mnt/c/src/rust-dos")

    def test_rust_dos_arguments(self):
        if sys.platform != "win32":
            self.skipTest("Windows paths")
        self.assertEqual(icount.arg_to_wsl(r"D:\games\DOOM (1993)"), "/mnt/d/games/DOOM (1993)")
        self.assertEqual(icount.arg_to_wsl("C:/Program Files/Git/mnt/d/g"), "/mnt/d/g")
        self.assertEqual(icount.arg_to_wsl("--cycles"), "--cycles")
        self.assertEqual(icount.arg_to_wsl("/mnt/d/g"), "/mnt/d/g")
        self.assertEqual(icount.arg_to_wsl("C:/Program Files/Git/home/me/o"), "/home/me/o")
        self.assertEqual(icount.arg_to_wsl("C:/Program Files/Git/root/o"), "/root/o")

    def test_script_paths(self):
        if sys.platform != "win32":
            self.skipTest("Windows paths")
        here = icount.to_wsl(".")
        self.assertEqual(icount.path_to_wsl(r"fixtures\x.conf"), here + "/fixtures/x.conf")
        self.assertEqual(icount.path_to_wsl("/home/me/o"), "/home/me/o")
        self.assertEqual(icount.path_to_wsl(r"D:\o"), "/mnt/d/o")


class Fresh(unittest.TestCase):
    def refused(self, folder, work="/nowhere/at/all/work"):
        args = argparse.Namespace(fresh=[folder], repo=None)
        with self.assertRaises(SystemExit):
            icount.fresh_folders(args, pathlib.Path(work))

    @unittest.skipIf(sys.platform == "win32", "Linux paths")
    def test_refuses_folders_near_the_root_or_a_home(self):
        for folder in ("/", "/home", "/home/me", "/mnt/c", "/mnt/c/Users", "/mnt/c/Users/me"):
            with self.subTest(folder=folder):
                self.refused(folder)

    @unittest.skipIf(sys.platform == "win32", "Linux paths")
    def test_refuses_a_folder_that_holds_the_work_folder(self):
        self.refused("/nowhere/at/all", work="/nowhere/at/all/work")

    def test_empties_each_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp).resolve()
            folders = [root / name / "overlay" for name in ("a", "b", "new")]
            for folder in folders[:2]:
                (folder / "sub").mkdir(parents=True)
                (folder / "sub" / "f").write_text("x")
            sibling = root / "a" / "keep"
            sibling.write_bytes(b"original")
            args = argparse.Namespace(fresh=list(map(str, folders)), repo=None)
            found = icount.fresh_folders(args, root / "work")
            self.assertEqual(found, folders)
            icount.empty_folders(found)
            for folder in folders:
                with self.subTest(folder=folder):
                    self.assertTrue(folder.is_dir())
                    self.assertEqual(list(folder.iterdir()), [])
            self.assertEqual(sibling.read_bytes(), b"original")


CALLGRIND = """# callgrind format
version: 1
positions: line
events: Ir
summary: 1000

fl=(1) a.rs
fn=(1) main
0 60
+2 40
cfl=(1)
cfn=(2) helper
calls=1 0
0 800
fn=(2)
0 790
* 10
fn=(3) other
0 100
totals: 1000
"""


class Program(unittest.TestCase):
    def test_costs_leave_out_calls(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "out"
            path.write_text(CALLGRIND)
            total, own = icount.callgrind_costs(path)
        self.assertEqual(total, 1000)
        self.assertEqual(own, {"main": 100, "helper": 800, "other": 100})

    def test_report(self):
        base = (1000, {"main": 100, "helper": 800, "other": 100})
        head = (900, {"main": 100, "helper": 690, "other": 110})
        out = icount.program_report("0123456789ab", base, head, 5)
        self.assertIn("change -100 (-10.000%)", out)
        self.assertIn("Functions with more: +10 in all; with fewer: -110 in all.", out)
        lines = out.splitlines()
        self.assertTrue(lines[3].endswith("helper"), lines[3])
        self.assertTrue(lines[4].endswith("other"), lines[4])

    def test_counted_function_exists(self):
        # Callgrind finds COUNTED_FN by its name: renaming it, or letting
        # it be inlined, would leave a run with nothing counted.
        self.assertIn("--collect-atstart=no", icount.COUNTED)
        self.assertIn(f"--toggle-collect={icount.COUNTED_FN}", icount.COUNTED)
        src = (HERE.parent / "src" / "deterministic.rs").read_text()
        self.assertEqual(icount.COUNTED_FN, "<rust_dos::deterministic::Deterministic>::step")
        self.assertIn("impl Deterministic {", src)
        self.assertIn("    #[inline(never)]\n    pub fn step(", src)

    def test_a_run_waits_again_while_the_server_times_out(self):
        # The debug server ends a wait after ten minutes at most, with
        # "timed out waiting for the stop"; a run under Callgrind takes
        # longer, so the script waits again.
        class Proc:
            stdout = iter(["[DEBUG] Debug server listening on http://127.0.0.1:4321/\n"])
            returncode = 0

            def poll(self):
                return self.returncode

            def wait(self, timeout=None):
                return self.returncode

        timed_out = {"error": "timed out waiting for the stop", "op": 7}
        replies = iter([{"op": 7}, timed_out, timed_out, {"reason": "time"}, {}])
        calls = []

        def api(address, method, path, body=None, timeout=3600):
            calls.append((method, path.split("?")[0]))
            return next(replies)

        with mock.patch.object(icount.subprocess, "Popen", return_value=Proc()), \
                mock.patch.object(icount, "api", api):
            icount.run_program("vg", "rust-dos", 3000, [], "out", {})
        self.assertEqual(calls, [("POST", "/api/control/resume")]
                         + [("GET", "/api/control/wait")] * 3
                         + [("POST", "/api/control/quit")])

    def test_a_config_takes_no_configs_place(self):
        class Proc:
            stdout = iter(["[DEBUG] Debug server listening on http://127.0.0.1:4321/\n"])
            returncode = 0

            def poll(self):
                return self.returncode

            def wait(self, timeout=None):
                return self.returncode

        replies = iter([{"op": 7}, {"reason": "time"}, {}])
        popen = mock.Mock(return_value=Proc())
        with mock.patch.object(icount.subprocess, "Popen", popen), \
                mock.patch.object(icount, "api", lambda *a, **k: next(replies)):
            icount.run_program("vg", "rust-dos", 3000, ["-x"], "out", {}, "/w/g.conf")
        cmd = popen.call_args[0][0]
        self.assertNotIn("--no-config", cmd)
        i = cmd.index("rust-dos")
        self.assertEqual(cmd[i + 1:i + 3], ["--config", "/w/g.conf"])
        self.assertEqual(cmd[-1], "-x")
        for arg in icount.PROGRAM_ARGS[1:]:
            self.assertIn(arg, cmd)

    def test_report_unchanged(self):
        same = (5, {"main": 5})
        self.assertIn("No function's own count changed.",
                      icount.program_report("0123456789ab", same, same, 5))


if __name__ == "__main__":
    unittest.main()
