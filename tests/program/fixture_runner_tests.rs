//! `fixtures/run.py` and `fixtures/compare.py` with the emulator itself: a
//! small program of our own is played twice and compared, and the pictures
//! are decoded against the server's raw ones. `fixtures/test_tools.py`
//! tests the scripts without the emulator. It needs Python 3.11 with the
//! xxhash package: `FIXTURE_PYTHON` names the one to use, and the test
//! fails without it. Where that isn't set, the test is skipped if `python`
//! doesn't have them.
#![cfg(feature = "sdl")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Mode 13h with a byte of its own for each pixel, then a key, and the
/// screen in the key's character:
/// MOV AX,0013h; INT 10h; MOV AX,A000h; MOV ES,AX; XOR DI,DI;
/// MOV CX,64000; L: MOV AX,DI; STOSB; LOOP L; MOV AH,0; INT 16h;
/// XOR DI,DI; MOV CX,64000; REP STOSB; JMP $.
const PROGRAM: [u8; 33] = [
    0xB8, 0x13, 0x00, 0xCD, 0x10, 0xB8, 0x00, 0xA0, 0x8E, 0xC0, 0x31, 0xFF, 0xB9, 0x00, 0xFA, 0x89,
    0xF8, 0xAA, 0xE2, 0xFB, 0xB4, 0x00, 0xCD, 0x16, 0x31, 0xFF, 0xB9, 0x00, 0xFA, 0xF3, 0xAA, 0xEB,
    0xFE,
];

const CONFIG: &str = "[emulator]
version_check=never
machine=svga
keyboard_layout=us

[autoexec]
CLS
C:
PROGRAM.COM
";

const PLAN: &str = r#"{
 "cycles": 3000,
 "start_time": "1999-06-01 12:00:00",
 "drives": {"C": {"arg": "program", "how": "overlay"}},
 "setups": {
  "svga": {
   "window": "none", "toadforce_gl": false, "renderer": ["video.adapter", "svga"],
   "answers": {"/api/status": ["video.width", "activity.polls"]}
  }
 },
 "stops": [
  {"ms": 2000, "shot": "before"},
  {"ms": 2500, "input": [{"type": "key", "key": "enter"}]},
  {"ms": 4000, "shot": "after"}
 ]
}
"#;

/// Like PLAN, with the key sent 300 ms after the program sets its video
/// mode. `{STOP}` is the second stop: after that wait, or at a time.
const PLAN_WAITS: &str = r#"{
 "cycles": 3000,
 "start_time": "1999-06-01 12:00:00",
 "drives": {"C": {"arg": "program", "how": "overlay"}},
 "setups": {
  "svga": {
   "window": "none", "toadforce_gl": false, "renderer": ["video.adapter", "svga"],
   "answers": {"/api/status": ["video.width", "activity.polls"]}
  }
 },
 "stops": [
  {"ms": 1, "input": [
   {"type": "wait_mode", "label": "mode", "timeout_ms": 5000},
   {"type": "wait", "ms": 300},
   {"type": "key", "key": "enter"}]},
  {STOP, "shot": "after"},
  {"ms": 6000}
 ]
}
"#;

/// Runs run.py with the arguments after the first two, the folder of the
/// tools and the number of pictures. For each picture it also gets the raw
/// one at the same stop, whose colours compare.py's decoder has to give.
const CHECK_PICTURES: &str = r#"
import importlib.util, pathlib, sys
sys.dont_write_bytecode = True
def load(name):
    spec = importlib.util.spec_from_file_location(name, pathlib.Path(sys.argv[1]) / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module
run, compare = load("run"), load("compare")
ask, seen = run.Server.ask, []
def checked(server, method, path, *rest, **keys):
    reply = ask(server, method, path, *rest, **keys)
    if path == "/api/screenshot":
        raw = ask(server, "GET", "/api/screenshot?format=raw", kind="application/octet-stream")
        width, height, pixels = compare.decode_png(reply)
        colours = bytes(b for i, b in enumerate(pixels) if i % 4 != 3)
        assert len(raw) == width * height * 3 and colours == raw, "another picture"
        seen.append(raw)
    return reply
run.Server.ask = checked
code = run.main(sys.argv[3:])
assert len(set(seen)) == int(sys.argv[2]), "not the expected pictures"
assert len(set(seen[0])) > 16, "a picture with few colours"
sys.exit(code)
"#;

struct RemoveDir(PathBuf);

impl Drop for RemoveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The Python to use, or None to skip the test.
fn python() -> Option<String> {
    let named = std::env::var("FIXTURE_PYTHON").ok();
    let python = named.clone().unwrap_or_else(|| "python".into());
    let check = "import sys, xxhash; sys.exit(sys.version_info < (3, 11))";
    let works = Command::new(&python).args(["-c", check]).output();
    let works = works.is_ok_and(|output| output.status.success());
    assert!(
        works || named.is_none(),
        "{python} has no Python 3.11 with xxhash"
    );
    works.then_some(python)
}

/// Check the exit code, and show the output if it is another.
fn expect(code: i32, output: &Output) {
    let (out, err) = (&output.stdout, &output.stderr);
    let (out, err) = (String::from_utf8_lossy(out), String::from_utf8_lossy(err));
    assert_eq!(output.status.code(), Some(code), "\n{out}\n{err}");
}

/// A folder with the scene, the program and the work folder, removed when
/// it is dropped.
fn scene(python: &str, name: &str) -> (PathBuf, RemoveDir) {
    let dir = std::env::temp_dir().join(format!("rust-dos-{name}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let cleanup = RemoveDir(dir.clone());
    for name in ["scene", "program", "work"] {
        std::fs::create_dir(dir.join(name)).unwrap();
    }
    let file = dir.join("program").join("PROGRAM.COM");
    std::fs::write(&file, PROGRAM).unwrap();
    let hash =
        "import sys, xxhash; print(xxhash.xxh3_128(open(sys.argv[1], 'rb').read()).hexdigest())";
    let hashed = Command::new(python)
        .args(["-c", hash])
        .arg(&file)
        .output()
        .unwrap();
    expect(0, &hashed);
    let hash = String::from_utf8(hashed.stdout).unwrap();
    let files = format!(
        r#"{{"args": {{"program": {{"PROGRAM.COM": "{}"}}}}}}"#,
        hash.trim()
    );
    std::fs::write(dir.join("scene").join("svga.conf"), CONFIG).unwrap();
    std::fs::write(dir.join("scene").join("files.json"), files).unwrap();
    (dir, cleanup)
}

#[test]
fn two_runs_of_a_plan_are_identical_and_their_pictures_decode() {
    let Some(python) = python() else {
        eprintln!("skipped: python has no Python 3.11 with the xxhash package");
        return;
    };
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let (dir, _cleanup) = scene(&python, "fixtures");
    let plan = dir.join("scene").join("program.plan.json");
    std::fs::write(&plan, PLAN).unwrap();

    let program = format!("program={}", dir.join("program").display());
    let play = |command: &mut Command, name: &str| {
        command
            .arg(&plan)
            .args(["--setup", "svga", "--name", name, "--limit", "300"])
            .args(["--exe", env!("CARGO_BIN_EXE_rust-dos"), "--arg", &program])
            .arg("--work")
            .arg(dir.join("work"));
        expect(0, &command.output().unwrap());
    };
    play(
        Command::new(&python).arg("-B").arg(tools.join("run.py")),
        "a",
    );
    let check = ["-B", "-c", CHECK_PICTURES];
    play(Command::new(&python).args(check).arg(&tools).arg("2"), "b");

    let compare = |flag: &[&str]| {
        Command::new(&python)
            .arg("-B")
            .arg(tools.join("compare.py"))
            .args([dir.join("work").join("a"), dir.join("work").join("b")])
            .args(flag)
            .output()
            .unwrap()
    };
    let repeated = compare(&["--repeat"]);
    expect(0, &repeated);
    let report = String::from_utf8_lossy(&repeated.stdout);
    assert!(
        report.contains("Machine's results: 0 of 3 stops differ."),
        "{report}"
    );
    // Both records have the number of Voodoo workers that was set.
    for name in ["a", "b"] {
        let text = std::fs::read(dir.join("work").join(name).join("result.json")).unwrap();
        let result: serde_json::Value = serde_json::from_slice(&text).unwrap();
        let environment = &result["same"]["environment"];
        assert_eq!(environment["RUST_DOS_VOODOO_THREADS"], "0", "{environment}");
    }
    // One program isn't two builds.
    expect(21, &compare(&[]));
}

/// Runs `plan` with run.py as `name`, and returns its result.json.
fn play_plan(python: &str, dir: &Path, plan: &str, name: &str) -> serde_json::Value {
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let path = dir.join("scene").join(format!("{name}.plan.json"));
    std::fs::write(&path, plan).unwrap();
    let program = format!("program={}", dir.join("program").display());
    let output = Command::new(python)
        .arg("-B")
        .arg(tools.join("run.py"))
        .arg(&path)
        .args(["--setup", "svga", "--name", name, "--limit", "300"])
        .args(["--exe", env!("CARGO_BIN_EXE_rust-dos"), "--arg", &program])
        .arg("--work")
        .arg(dir.join("work"))
        .output()
        .unwrap();
    expect(0, &output);
    let text = std::fs::read(dir.join("work").join(name).join("result.json")).unwrap();
    serde_json::from_slice(&text).unwrap()
}

#[test]
fn a_stop_after_a_wait_is_the_stop_at_its_time() {
    let Some(python) = python() else {
        eprintln!("skipped: python has no Python 3.11 with the xxhash package");
        return;
    };
    let (dir, _cleanup) = scene(&python, "fixture-waits");
    let after = r#""after": {"wait": "mode", "ms": 700, "limit_ms": 5000}"#;
    let waited = play_plan(&python, &dir, &PLAN_WAITS.replace("{STOP}", after), "waits");
    let waits = waited["waits"].as_array().unwrap();
    assert_eq!(waits.len(), 1, "{waited}");
    assert_eq!(
        (&waits[0]["label"], &waits[0]["event"]),
        (&"mode".into(), &"wait_mode".into())
    );
    let met_ms = waits[0]["ns"].as_u64().unwrap() / 1_000_000;
    let stop = &waited["stops"][1];
    assert_eq!(stop["target_ms"], met_ms + 700, "{stop}");

    // The same stop at a fixed time: the same machine and picture.
    let fixed = format!(r#""ms": {}"#, met_ms + 700);
    let timed = play_plan(
        &python,
        &dir,
        &PLAN_WAITS.replace("{STOP}", &fixed),
        "timed",
    );
    assert_eq!(timed["waits"], waited["waits"]);
    for number in 0..3 {
        let (a, b) = (&waited["stops"][number], &timed["stops"][number]);
        assert_eq!(
            (&a["ns"], &a["icount"]),
            (&b["ns"], &b["icount"]),
            "stop {number}"
        );
    }
    assert_eq!(waited["saved"]["after.png"], timed["saved"]["after.png"]);
    assert_eq!(
        waited["inputs"][0]["delivered_ns"],
        timed["inputs"][0]["delivered_ns"]
    );
}
