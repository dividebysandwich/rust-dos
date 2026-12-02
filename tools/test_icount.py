#!/usr/bin/env python3
"""Tests of icount.py's own logic, with no cargo, Valgrind or WSL:

    python tools/test_icount.py
"""

import importlib.util
import json
import pathlib
import sys
import tempfile
import unittest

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
            self.assertEqual(icount.sync(files, dst), 0)
            (src / "y.rs").write_text("y2")
            self.assertEqual(icount.sync(files, dst), 1)
            self.assertEqual((dst / "y.rs").read_text(), "y2")
            (dst / "old").mkdir()
            (dst / "old" / "z.rs").write_text("z")
            icount.sync({"y.rs": src / "y.rs"}, dst)
            self.assertEqual(sorted(p.name for p in dst.rglob("*")), ["y.rs"])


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

    def test_wsl_path(self):
        if sys.platform != "win32":
            self.skipTest("Windows paths")
        self.assertEqual(icount.to_wsl(r"C:\src\rust-dos"), "/mnt/c/src/rust-dos")


if __name__ == "__main__":
    unittest.main()
