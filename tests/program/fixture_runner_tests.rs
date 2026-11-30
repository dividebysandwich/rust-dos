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

#[test]
fn two_runs_of_a_plan_are_identical_and_their_pictures_decode() {
    let Some(python) = python() else {
        eprintln!("skipped: python has no Python 3.11 with the xxhash package");
        return;
    };
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let dir = std::env::temp_dir().join(format!("rust-dos-fixtures-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let _cleanup = RemoveDir(dir.clone());
    for name in ["scene", "program", "work"] {
        std::fs::create_dir(dir.join(name)).unwrap();
    }
    let file = dir.join("program").join("PROGRAM.COM");
    std::fs::write(&file, PROGRAM).unwrap();
    let hash =
        "import sys, xxhash; print(xxhash.xxh3_128(open(sys.argv[1], 'rb').read()).hexdigest())";
    let hashed = Command::new(&python)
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
    let plan = dir.join("scene").join("program.plan.json");
    std::fs::write(&plan, PLAN).unwrap();
    std::fs::write(dir.join("scene").join("svga.conf"), CONFIG).unwrap();
    std::fs::write(dir.join("scene").join("files.json"), files).unwrap();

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
