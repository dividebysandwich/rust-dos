#!/usr/bin/env python3
"""Tests of tools/web_dir_index.py, on a directory made for each test."""

import datetime
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import web_dir_index  # noqa: E402


class WebDirIndexTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, path, data, when=None):
        full = os.path.join(self.root, *path.split("/"))
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "wb") as f:
            f.write(data)
        if when:
            stamp = when.timestamp()
            os.utime(full, (stamp, stamp))

    def test_lists_files_with_size_and_local_time(self):
        when = datetime.datetime(1993, 5, 12, 14, 30, 8)
        self.write("GO.BAT", b"type readme.txt\r\n", when)
        self.write("PQ3/Read me first.txt", b"hello", when)
        index = web_dir_index.make_index(self.root)
        self.assertEqual(
            index["files"],
            [
                {"path": "GO.BAT", "size": 17, "time": "1993-05-12T14:30:08"},
                {"path": "PQ3/Read me first.txt", "size": 5, "time": "1993-05-12T14:30:08"},
            ],
        )
        self.assertEqual(index["dirs"], [])

    def test_lists_empty_directories_and_leaves_out_the_index_and_dot_files(self):
        self.write("rust-dos-index.json", b"{}")
        self.write(".htaccess", b"x")
        self.write("Saves/.keep", b"")
        self.write("A/B/C/.keep", b"")
        self.write("Sub/rust-dos-index.json", b"{}")
        index = web_dir_index.make_index(self.root)
        self.assertEqual([f["path"] for f in index["files"]], ["Sub/rust-dos-index.json"])
        self.assertEqual(index["dirs"], ["A/B/C", "Saves"])

    def test_the_json_has_a_line_for_each_file_and_reads_back(self):
        self.write("Ärger/Spiel.exe", b"MZ", datetime.datetime(1995, 1, 2, 3, 4, 6))
        self.write("Leer/.keep", b"")
        index = web_dir_index.make_index(self.root)
        text = web_dir_index.to_json(index)
        self.assertEqual(json.loads(text), index)
        self.assertIn('{"path": "Ärger/Spiel.exe", "size": 2, "time": "1995-01-02T03:04:06"}\n', text)
        empty = {"files": [], "dirs": []}
        self.assertEqual(json.loads(web_dir_index.to_json(empty)), empty)

    def test_main_writes_the_index_in_the_directory(self):
        self.write("GAME.EXE", b"MZ")
        with open(os.devnull, "w") as quiet:
            stdout, sys.stdout = sys.stdout, quiet
            try:
                self.assertEqual(web_dir_index.main([self.root]), 0)
            finally:
                sys.stdout = stdout
        with open(os.path.join(self.root, "rust-dos-index.json"), encoding="utf-8") as f:
            index = json.load(f)
        self.assertEqual([f["path"] for f in index["files"]], ["GAME.EXE"])
        # A second run doesn't list the index it wrote.
        self.assertEqual(web_dir_index.make_index(self.root)["files"], index["files"])

    @unittest.skipUnless(sys.platform.startswith("linux"), "needs names of any bytes")
    def test_names_that_are_not_utf8_are_left_out(self):
        self.write("GOOD.TXT", b"x")
        os.makedirs(os.path.join(os.fsencode(self.root), b"BAD\x9aDIR"))
        with open(os.path.join(os.fsencode(self.root), b"\x9aBER.TXT"), "wb") as f:
            f.write(b"x")
        with open(os.devnull, "w") as quiet:
            stderr, sys.stderr = sys.stderr, quiet
            try:
                index = web_dir_index.make_index(self.root)
            finally:
                sys.stderr = stderr
        self.assertEqual(index, {"files": [{"path": "GOOD.TXT", "size": 1, "time": index["files"][0]["time"]}], "dirs": []})
        web_dir_index.to_json(index).encode("utf-8")

    def test_a_write_that_fails_leaves_the_old_index(self):
        self.write("rust-dos-index.json", b"old index")
        self.write("GAME.EXE", b"MZ")
        to_json = web_dir_index.to_json
        web_dir_index.to_json = lambda index: 1 / 0
        try:
            with self.assertRaises(ZeroDivisionError):
                web_dir_index.main([self.root])
        finally:
            web_dir_index.to_json = to_json
        with open(os.path.join(self.root, "rust-dos-index.json"), "rb") as f:
            self.assertEqual(f.read(), b"old index")
        self.assertEqual(sorted(os.listdir(self.root)), ["GAME.EXE", "rust-dos-index.json"])


if __name__ == "__main__":
    unittest.main()
