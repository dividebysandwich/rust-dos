#!/usr/bin/env python3
"""Tests of build_origin.py on made-up logs. They need no cargo or build:

    python tools/test_build_origin.py
"""

import contextlib
import importlib.util
import io
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("build_origin", HERE / "build_origin.py")
build_origin = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build_origin)

PACKAGES = {"app": ("", "app"), "app-sound": ("crates/sound", "app_sound")}
TREE, TARGET = "/work/tree", "/out/slot"
DEPS = f"{TARGET}/debug/deps"
LIB, MAIN = ("app", "src/lib.rs", False), ("app", "src/main.rs", False)
SOUND = ("app_sound", "crates/sound/src/lib.rs", False)
FINISHED = "    Finished `dev` profile [unoptimized] target(s) in 1s"


def status(state, name, folder=None):
    folder = folder or (TREE if name == "app" else f"{TREE}/crates/sound")
    return f"   {state} {name} v1.0.0 ({folder})"


def rustc(name, source, unit="", externs=(), out=DEPS, extra=""):
    unit = f" -C extra-filename=-{unit}" if unit else ""
    used = "".join(
        f" --extern {crate}={out}/lib{crate}-{used}.rmeta" for crate, used in externs)
    return (f"     Running `rustc --crate-name {name} --edition=2024 {source} --emit=link"
            f"{extra}{unit} --out-dir {out}{used}`")


def good():
    """A build of the library and the program, and one crate that they use."""
    return [
        "       Fresh serde v1.0.0",
        status("Compiling", "app-sound"),
        rustc("app_sound", "crates/sound/src/lib.rs", "aa11"),
        status("Compiling", "app"),
        rustc("app", "src/lib.rs", "bb22", [("app_sound", "aa11")]),
        rustc("app", "src/main.rs", "", [("app", "bb22"), ("app_sound", "aa11")]),
        FINISHED,
    ]


def later():
    """A later test build, which uses the crate that the first one made."""
    return [
        status("Fresh", "app-sound"),
        status("Compiling", "app"),
        rustc("app", "src/lib.rs", "cc33", [("app_sound", "aa11")], extra=" --test"),
        FINISHED,
    ]


def problems(*logs, parts=(LIB, MAIN), packages=None, tree=TREE, target=TARGET):
    checker = build_origin.Checker(packages or PACKAGES, tree, target)
    with contextlib.redirect_stdout(io.StringIO()):
        for number, log in enumerate(logs, 1):
            text = log if isinstance(log, str) else "\n".join(log) + "\n"
            checker.read(f"log{number}", text)
        for wanted in parts:
            checker.part(wanted)
    return checker.problems + checker.last


class Case(unittest.TestCase):
    def passes(self, *logs, **options):
        self.assertEqual(problems(*logs, **options), [])

    def fails(self, expected, *logs, **options):
        found = problems(*logs, **options)
        self.assertTrue(any(expected in problem for problem in found), found)


class Passes(Case):
    def test_a_build_with_its_parts(self):
        self.passes(good())
        self.passes(good(), parts=[LIB, MAIN, SOUND])

    def test_colours_and_windows_line_ends(self):
        text = "\r\n".join(good()).replace("Compiling", "\x1b[1m\x1b[32mCompiling\x1b[0m")
        # Cargo's link to the profile's documentation.
        text = text.replace("`dev`", "`\x1b]8;;https://host/dev\x1b\\dev\x1b]8;;\x1b\\`")
        self.passes(text)

    def test_other_packages_and_build_scripts(self):
        log = good()
        log[5] = log[5][:-1] + f" --extern memchr={DEPS}/libmemchr-ff00.rmeta`"
        log[1:1] = [
            "      Adding memchr v2.8.0 (available: v3.0.0)",
            "  Downloaded memchr v2.8.0",
            "   Compiling memchr v2.8.0",
            rustc("memchr", "/registry/memchr-2.8.0/src/lib.rs", "ff00"),
            "   Compiling other v1.0.0 (https://host/other#12345678)",
            f"     Running `{TARGET}/debug/build/app-ab12/build-script-build`",
        ]
        self.passes(log)

    def test_doc_tests_are_not_a_part(self):
        for program in ("rustdoc", r"'C:\My tools\rustdoc.exe'"):
            log = good() + [
                "   Doc-tests app",
                f"     Running `{program} --edition=2024 --crate-type lib"
                " --crate-name app --test src/lib.rs`",
            ]
            self.passes(log)
            self.fails("app:src/lib.rs:test: 0 commands", log, parts=[("app", "src/lib.rs", True)])

    def test_clippy_and_check(self):
        log = [line.replace("Compiling", "Checking").replace("`rustc", "`clippy-driver rustc")
               for line in good()]
        self.passes(log)

    def test_windows_paths_with_both_kinds_of_quotes(self):
        for quote in "'\"":
            log = [
                "   Compiling app v1.0.0 (C:\\My Work\\tree)",
                "     Running `C:\\My tools\\rustc.exe --crate-name app --edition=2024"
                f" {quote}src\\lib.rs{quote} -C extra-filename=-bb22"
                f" --out-dir {quote}c:/out\\slot\\debug\\deps{quote}`",
                f"     Running `rustc --crate-name app {quote}src\\main.rs{quote}"
                f" --out-dir {quote}C:\\out\\slot\\debug\\deps{quote}"
                f" --extern {quote}app=C:\\OUT\\slot\\debug\\deps\\libapp-bb22.rlib{quote}`",
                FINISHED,
            ]
            self.passes(log, packages={"app": ("", "app")},
                        tree="c:/my work/Tree", target="C:\\out\\slot")

    def test_network_paths(self):
        share = "\\\\server\\share"
        log = [
            f"   Compiling app v1.0.0 ({share}\\tree)",
            "     Running `rustc --crate-name app 'src\\lib.rs' -C extra-filename=-bb22"
            f" --out-dir '{share}\\out\\debug\\deps'`",
            FINISHED,
        ]
        options = {"parts": [LIB], "packages": {"app": ("", "app")}, "target": share + "\\out"}
        self.passes(log, tree=share + "\\tree", **options)
        self.fails("not the package's folder", log, tree="\\\\other\\share\\tree", **options)

    def test_a_library_made_by_an_earlier_command(self):
        self.passes(good(), later(), parts=[("app", "src/lib.rs", True), SOUND])
        # Only the earlier library uses app_sound here.
        test = ("video", "tests/video/main.rs", True)
        log = [status("Fresh", "app-sound"), status("Compiling", "app"),
               rustc(*test[:2], "dd44", [("app", "bb22")], extra=" --test"), FINISHED]
        self.passes(good(), log, parts=[test, LIB, SOUND])

    def test_a_library_made_again(self):
        log = good()[1:5] + [FINISHED]
        self.passes(good(), log, parts=[LIB, SOUND])
        self.passes(good(), log, later(), parts=[SOUND])

    def test_a_log_in_the_middle_with_fresh_packages(self):
        fresh = [status("Fresh", "app-sound"), status("Fresh", "app"), FINISHED]
        self.passes(good(), fresh, later(), parts=[SOUND])
        # One with a command that doesn't link the Fresh package.
        fresh = [status("Fresh", "app-sound"), status("Compiling", "app"),
                 rustc("build_script_build", "build.rs", "ee55"), FINISHED]
        self.fails("nothing shows which app-sound is Fresh", good(), fresh, parts=[])
        self.passes(good(), fresh, later(), parts=[SOUND])

    def test_a_dirty_reason_can_name_another_worktree(self):
        log = good()
        log[1:1] = [status("Dirty", "app-sound") + ": the file `/work/other/a.rs` has changed"]
        self.passes(log)

    def test_the_known_gaps_pass(self):
        # The crate's sources are another checkout's, with nothing in the
        # log to show it.
        stale = good()
        stale.insert(1, status("Dirty", "app-sound") + ": one touched file has changed")
        self.passes(stale)
        # A cut can remove a Fresh line of a crate that nothing here links.
        cut = [status("Compiling", "app"), rustc("app", "src/lib.rs", "bb22"), FINISHED]
        self.passes(cut, parts=[LIB])
        # Another checkout may have used the directory between the two.
        self.passes(good(), later(), parts=[SOUND])


class Failures(Case):
    def test_another_folder(self):
        for folder in (TREE + "-2", "/work", "/work/other", TREE + "/../tree"):
            log = good()
            log[3] = status("Compiling", "app", folder)
            self.fails("not the package's folder", log)
        log = good()
        log[0] = "       Fresh app v1.0.0"
        self.fails("not the package's folder", log)

    def test_fresh_in_the_first_log(self):
        log = good()
        log[1:3] = [status("Fresh", "app-sound")]
        self.fails("app-sound is Fresh in the first log", log)
        self.fails(f"no command for {DEPS}/app_sound-aa11", log)

    def test_fresh_in_a_later_log(self):
        release = [status("Fresh", "app-sound"), status("Fresh", "app"), FINISHED]
        self.fails("nothing shows which app is Fresh", good(), release)
        self.fails("app:src/lib.rs: 0 commands", good(), release)
        # Another profile's library, which no command here made.
        other = [line.replace("aa11", "dd44") for line in later()]
        self.fails(f"no command for {DEPS}/app_sound-dd44", good(), other, parts=[])
        # One with the same file name, in another profile's folder.
        other = [line.replace(DEPS, f"{TARGET}/release/deps") for line in later()]
        self.fails(f"no command for {TARGET}/release/deps/app_sound-aa11",
                   good(), other, parts=[])

    def test_a_log_that_is_not_the_last(self):
        # A good log after it doesn't make up for the first one's problems.
        self.fails("log1: no rustc command", [FINISHED], good())
        self.fails("app-sound is Fresh in the first log",
                   [status("Fresh", "app-sound"), FINISHED], good())
        fresh = [status("Fresh", "app-sound"), FINISHED]
        quiet = [status("Fresh", "app-sound"), status("Compiling", "app"), FINISHED]
        for middle, expected in (
            (quiet, "log2:2: no rustc command for app"),
            (fresh[:1], "log2: 0 Finished"),
            (fresh + ["error: a problem"], "log2:3: an error"),
            ([status("Fresh", "app", "/work/other"), FINISHED], "log2:1: not the package's"),
        ):
            with self.subTest(expected):
                self.fails(expected, good(), middle, later(), parts=[SOUND])
        # The last log still needs a command for each library it links.
        other = [line.replace("aa11", "dd44") for line in later()]
        self.fails(f"log3:3: no command for {DEPS}/app_sound-dd44",
                   good(), fresh, other, parts=[])

    def test_two_target_directories_under_the_one_named(self):
        other = [line.replace(TARGET, "/out/slot-2") for line in later()]
        self.fails("no command for /out/slot-2/debug/deps/app_sound-aa11",
                   good(), other, parts=[], target="/out")

    def test_a_missing_part(self):
        self.fails("app:src/lib.rs:test: 0 commands", good(), parts=[("app", "src/lib.rs", True)])
        self.fails("app:build.rs: 0 commands", good(), parts=[("app", "build.rs", False)])
        # The program is only in the earlier log.
        self.fails("app:src/main.rs: 0 commands", good(), later())
        script = [status("Compiling", "app"), rustc("build_script_build", "build.rs"), FINISHED]
        self.fails("app:src/lib.rs: 0 commands", script)

    def test_two_possible_parts(self):
        log = good()
        log.insert(5, rustc("app", "src/lib.rs", "ee55"))
        self.fails("app:src/lib.rs: 2 commands", log)
        log[5] = log[4]
        self.fails(f"two commands for {DEPS}/app-bb22", log)

    def test_no_v(self):
        quiet = [line for line in good() if "Running" not in line and "Fresh" not in line]
        self.fails("was -v used?", quiet, parts=[])
        quiet.append("     Running unittests src/lib.rs (/out/slot/debug/deps/app-cc33)")
        self.fails("no rustc command for app-sound", quiet, parts=[])

    def test_missing_and_cut_lines(self):
        self.fails("0 Finished", "", parts=[])
        self.fails("no rustc command", "", parts=[])
        self.fails("0 Finished", good()[:-1])
        # A script's own line, after a build that was stopped.
        self.fails("0 Finished", good()[:-1] + ["Finished the build in 1s"])
        self.fails("2 Finished", good() + [FINISHED])
        self.fails("no Compiling or Checking line for app", good()[:3] + good()[4:])
        self.fails(f"no command for {DEPS}/app_sound-aa11", good()[:1] + good()[3:])
        # No other line here is about app-sound.
        log = [status("Compiling", "app"), rustc("app", "src/lib.rs", "bb22"), FINISHED]
        self.fails("after Finished", log + [status("Compiling", "app-sound")])
        self.fails("after Finished", good()[:5] + [FINISHED, good()[5]])
        log = good()
        log[4] = log[4][:-1]
        self.fails("a command is cut off", log)
        for quote in "'\"":
            log[4] = rustc("app", quote + "src/lib.rs", "bb22")
            self.fails("a quote isn't closed", log)

    def test_dirty_is_not_enough(self):
        log = good()
        log[1] = status("Dirty", "app-sound") + ": the file `a.rs` has changed"
        self.fails("no Compiling or Checking line for app-sound", log)
        log[1] = status("Dirty", "app-sound", "/work/other") + ": a reason"
        self.fails("not the package's folder", log)

    def test_unclear_lines_about_packages(self):
        for line, expected in (
            (status("Reused", "app"), "an unknown line"),
            (status("Compiling", "app"), "a second line"),
            (status("Compiling", "stranger"), "isn't in the workspace"),
            ("   Compiling app", "can't be read"),
            ("error: could not compile `app`", "an error"),
        ):
            with self.subTest(line):
                self.fails(expected, good()[:-1] + [line, FINISHED])
        # A progress line must not hide the line that follows it.
        log = "\n".join(good()).replace("   Compiling", "Building 1/3\r   Fresh")
        self.fails("is Fresh in the first log", log)
        # Other text before a line on the same line must not hide it either.
        for before in ("12:00:01 ", "building... ", "\x1b(B"):
            with self.subTest(before):
                line = before + status("Fresh", "app-sound")
                self.fails("can't be read", [line] + good())

    def test_unclear_commands(self):
        def with_command(command):
            return good()[:-1] + [command, FINISHED]

        for command, expected in (
            (rustc("app", "src/a.rs src/b.rs", "ff66"), "not one source"),
            (rustc("app", "/work/other/src/lib.rs", "ff66"), "source isn't relative"),
            (rustc("app", "src/a.rs", "ff66", extra=" --crate-name x"), "not one crate name"),
            (rustc("app", "src/a.rs", "ff66", out="/out/slot-2/deps"), "not one --out-dir"),
            (rustc("app", "src/a.rs", "ff66", out="/out/slot/../x"), "not one --out-dir"),
            (rustc("app", "src/a.rs", "ff66", extra=" --out-dir /out/slot/x"), "--out-dir"),
            (rustc("app", "src/a.rs", "f6", extra=" -C extra-filename=-f7"), "extra-filename"),
            (rustc("app", "src/a.rs", extra=" --extern app_sound"), "which library"),
            (rustc("app", "src/a.rs", extra=" --extern x=/out/slot/libapp.rlib"), "library"),
            (rustc("app", "src/a.rs", extra=" --extern x=/o/libapp-bb22.rlib"), "library"),
        ):
            with self.subTest(command):
                self.fails(expected, with_command(command), parts=[])


class Arguments(unittest.TestCase):
    def test_splits_both_kinds_of_quoting(self):
        for text, words in (
            (r"""a 'b c' 'it'\''s' 'x'\!''  d""", ["a", "b c", "it's", "x!", "d"]),
            (r"""C:\a\b 'src\lib.rs' 'k="v"'""", [r"C:\a\b", r"src\lib.rs", 'k="v"']),
            (r'''"k=\"v\"" "a b\\" "C:\x\\\"z" "" e''', ['k="v"', "a b\\", r'C:\x\"z', "", "e"]),
        ):
            self.assertEqual(build_origin.split(text), words)

    def run_main(self, folder, *arguments, manifest="[package]\nname = \"app\"\n",
                 workspace="members = [\"crates/*\"]\n", log=None):
        folder = pathlib.Path(folder)
        (folder / "crates" / "sound").mkdir(parents=True)
        workspace = "[workspace]\n" + workspace
        (folder / "Cargo.toml").write_text(manifest + workspace, encoding="utf-8")
        (folder / "crates" / "sound" / "Cargo.toml").write_text(
            "[package]\nname = \"app-sound\"\n[lib]\nname = \"noise\"\n", encoding="utf-8")
        target = folder / "target"
        lines = [status("Compiling", "app", folder),
                 rustc("app", "src/lib.rs", "bb22", out=f"'{target}'/deps"), FINISHED]
        (folder / "log").write_bytes(log if log is not None else "\n".join(lines).encode())
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = build_origin.main([
                "--worktree", str(folder), "--target-dir", str(target),
                *(arguments or ["--part", "app:src/lib.rs"]), str(folder / "log")])
        return code, out.getvalue() + err.getvalue()

    def test_exit_codes_and_the_pass_line(self):
        with tempfile.TemporaryDirectory() as folder:
            code, text = self.run_main(folder)
            self.assertEqual(code, 0, text)
            self.assertIn("PASS: only AGENTS.md's two log checks", text)
            self.assertEqual(build_origin.read_packages(pathlib.Path(folder)),
                             {"app": ("", "app"), "app-sound": ("crates/sound", "noise")})
        for expected, options in (
            (1, {"log": b""}),
            (2, {"log": b"\xff\xfe"}),
            (2, {"manifest": "[package\n"}),
            (2, {"manifest": ""}),
            (2, {"manifest": "[package]\nname = \"app-sound\"\n"}),
            (2, {"workspace": ""}),
            (2, {"workspace": "members = [\"parts/*\"]\n"}),
        ):
            with self.subTest(options), tempfile.TemporaryDirectory() as folder:
                code, text = self.run_main(folder, **options)
                self.assertEqual(code, expected, text)
                self.assertNotIn("PASS", text)

    def test_an_excluded_folder_and_a_vendored_path_dependency(self):
        # A member that the workspace's exclude names isn't a package; a
        # path dependency of the root outside the workspace, as a crate
        # copied into vendor/, is one, built from the worktree.
        manifest = ("[package]\nname = \"app\"\n[dependencies]\n"
                    "codec = { path = \"vendor/codec\" }\n")
        workspace = "members = [\"crates/*\"]\nexclude = [\"crates/sound\", \"vendor/codec\"]\n"
        with tempfile.TemporaryDirectory() as folder:
            (pathlib.Path(folder) / "vendor" / "codec").mkdir(parents=True)
            (pathlib.Path(folder) / "vendor" / "codec" / "Cargo.toml").write_text(
                "[package]\nname = \"codec\"\n", encoding="utf-8")
            code, text = self.run_main(folder, manifest=manifest, workspace=workspace)
            self.assertEqual(code, 0, text)
            self.assertEqual(build_origin.read_packages(pathlib.Path(folder)),
                             {"app": ("", "app"), "codec": ("vendor/codec", "codec")})

    def test_path_dependencies_of_members_and_of_vendored_crates(self):
        # A member names a crate in vendor/, which names another one there
        # and, as its tests can, the root.
        crates = {
            "crates/midi": ("midi", "synth = { path = \"../../vendor/synth\" }"),
            "vendor/synth": ("synth", "font = { path = \"../font\" }\napp = { path = \"../..\" }"),
            "vendor/font": ("font", ""),
        }
        with tempfile.TemporaryDirectory() as folder:
            for path, (name, dependencies) in crates.items():
                crate = pathlib.Path(folder, path)
                crate.mkdir(parents=True)
                (crate / "Cargo.toml").write_text(
                    f"[package]\nname = \"{name}\"\n[dependencies]\n{dependencies}\n",
                    encoding="utf-8")
            workspace = "members = [\"crates/*\"]\nexclude = [\"vendor/synth\", \"vendor/font\"]\n"
            code, text = self.run_main(folder, workspace=workspace)
            self.assertEqual(code, 0, text)
            packages = build_origin.read_packages(pathlib.Path(folder))
        self.assertEqual({name: path for name, (path, _) in packages.items()}, {
            "app": "", "app-sound": "crates/sound", "midi": "crates/midi",
            "synth": "vendor/synth", "font": "vendor/font"})

    def test_text_that_the_output_cannot_take(self):
        error = "error: " + chr(0x141)
        with tempfile.TemporaryDirectory() as folder:
            self.run_main(folder, log=error.encode())
            found = subprocess.run(
                [sys.executable, "-B", str(HERE / "build_origin.py"), "--worktree", folder,
                 "--target-dir", str(pathlib.Path(folder, "target")),
                 "--part", "app:src/lib.rs", str(pathlib.Path(folder, "log"))],
                env={**os.environ, "PYTHONIOENCODING": "ascii", "PYTHONUTF8": "0"},
                capture_output=True, check=False)
        self.assertEqual(found.returncode, 1, found.stderr)
        self.assertIn(error.encode("ascii", "backslashreplace"), found.stdout)

    def test_bad_parts(self):
        for bad in ("app", "app:", "app:/src/lib.rs", "app:../a.rs", "app:src/lib.rs:tests",
                    "app:src/lib.rs:", "app:src\\lib.rs"):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as stop:
                build_origin.main(["--worktree", "/x", "--target-dir", "/y", "--part", bad, "log"])
            self.assertEqual(stop.exception.code, 2)

    def test_paths_have_to_be_full(self):
        for tree, target in (("tree", TARGET), (TREE, "out"), (TREE + "/../x", TARGET)):
            with self.assertRaises(ValueError):
                build_origin.Checker(PACKAGES, tree, target)


if __name__ == "__main__":
    unittest.main()
