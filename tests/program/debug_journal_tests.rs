//! The debug server's journal in the emulator itself: the binary with no
//! window (`SDL_VIDEO_DRIVER=dummy`), on a free port, driven over HTTP from
//! a program's entry to `quit`. The binary needs the `sdl` feature.
#![cfg(feature = "sdl")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// A .COM program: MOV AX,1234h; MOV BX,5678h; MOV AX,[0110h];
/// MOV AX,4C00h; INT 21h; and the word ABCDh at 0110h.
const PROBE: [u8; 18] = [
    0xB8, 0x34, 0x12, 0xBB, 0x78, 0x56, 0xA1, 0x10, 0x01, 0xB8, 0x00, 0x4C, 0xCD, 0x21, 0x00, 0x00, 0xCD, 0xAB,
];

/// A response's status and JSON body.
fn http(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    let mut request = format!("{method} {path} HTTP/1.0\r\nHost: x\r\nContent-Length: {}\r\n", body.len());
    for (k, v) in headers {
        request.push_str(&format!("{k}: {v}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(&body);
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, rest) = raw.split_once("\r\n\r\n").expect("a response");
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(rest).unwrap_or(Value::Null))
}

/// The emulator, killed if the test fails before it quits.
struct Emulator(Child);

impl Drop for Emulator {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct RemoveTestDir(std::path::PathBuf);

impl Drop for RemoveTestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The emulator with `dir`'s `c` folder as C:, and where its debug server
/// listens.
fn start(dir: &std::path::Path) -> (Emulator, SocketAddr) {
    start_with_config(dir, None, false, &[])
}

fn start_with_config(
    dir: &std::path::Path,
    config: Option<&std::path::Path>,
    capture_log: bool,
    args: &[&str],
) -> (Emulator, SocketAddr) {
    let exe = env!("CARGO_BIN_EXE_rust-dos");
    // What the emulator says on stderr, shown if it doesn't come up.
    let stderr_path = dir.join("stderr.txt");
    let mut command = Command::new(exe);
    if let Some(config) = config {
        command.arg("--config").arg(config).env("SDL_VIDEO_DRIVER", "x11");
    } else {
        command.arg("--no-config").env("SDL_VIDEO_DRIVER", "dummy");
    }
    if capture_log {
        command.arg("--log").arg(dir.join("emulator.log"));
    }
    let mut child = command
        .arg("-d")
        .arg(dir.join("c"))
        .args(["--debug-server", "127.0.0.1:0", "--audio-output", "null"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(&stderr_path).unwrap())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut emulator = Emulator(child);
    // The address is on the line that says where the server listens.
    let (found, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(at) = line.split("listening on http://").nth(1) {
                let _ = found.send(at.trim_end_matches('/').to_string());
            }
        }
    });
    let at = match lines.recv_timeout(Duration::from_secs(60)) {
        Ok(at) => at,
        Err(e) => {
            // A closed stdout means the emulator is ending: its exit code
            // (a DLL it can't load, a stack overflow) comes a moment later.
            let deadline = Instant::now() + Duration::from_secs(5);
            let exited = loop {
                match emulator.0.try_wait() {
                    Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
                    status => break status.ok().flatten(),
                }
            };
            let stderr = std::fs::read_to_string(&stderr_path).unwrap_or_default();
            let why = match e {
                std::sync::mpsc::RecvTimeoutError::Timeout => "didn't start its debug server within 60 s",
                std::sync::mpsc::RecvTimeoutError::Disconnected => "closed its output before starting its debug server",
            };
            panic!("the emulator {why} (exit: {exited:?}); stderr:\n{stderr}");
        }
    };
    (emulator, at.parse().unwrap())
}

#[test]
#[cfg(all(feature = "gl", target_os = "linux"))]
#[ignore = "requires X11, desktop OpenGL, xdotool and xte"]
fn xbrz_window_screenshots_use_the_selected_shader() {
    let dir = std::env::temp_dir().join(format!("rust-dos-shader-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let _cleanup = RemoveTestDir(dir.clone());
    std::fs::create_dir(dir.join("c")).unwrap();
    let config = dir.join("rust-dos.conf");
    std::fs::write(
        &config,
        format!(
            "[emulator]\nshader=xbrz\nscale=1\nrecord_shader=true\ncapture_dir={}\n",
            dir.join("captures").display(),
        ),
    )
    .unwrap();
    let (mut emulator, addr) = start_with_config(&dir, Some(&config), true, &[]);
    let deadline = Instant::now() + Duration::from_secs(30);
    let window = loop {
        let found = Command::new("xdotool")
            .args([
                "search",
                "--onlyvisible",
                "--pid",
                &emulator.0.id().to_string(),
            ])
            .output()
            .unwrap();
        if found.status.success() {
            break String::from_utf8(found.stdout)
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_string();
        }
        assert!(Instant::now() < deadline, "the shader test window opens");
        std::thread::sleep(Duration::from_millis(50));
    };
    // xte presses the keys it is given. `xdotool key ctrl+F5` doesn't on
    // Ubuntu 26.04 (xdotool 3.20160805, xkb-data 2.46): it holds Alt down
    // as well, and the window gets Ctrl and Alt but no F5, as SDL's event
    // log shows. Ctrl+Alt+F5 is the key's console switch in that keymap,
    // which the X server keeps for itself.
    assert!(
        Command::new("xdotool")
            .args(["windowfocus", "--sync", &window])
            .status()
            .unwrap()
            .success()
    );
    // `--sync` gives up after 15 s and still exits with 0, and xte types
    // into whichever window has the focus. `-f` gives the window the X
    // server reports, the one `--sync` compares.
    let focused = Command::new("xdotool")
        .args(["getwindowfocus", "-f"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&focused.stdout).trim(),
        window,
        "the shader test window takes the focus"
    );
    assert!(
        Command::new("xte")
            .args(["keydown Control_L", "key F5", "keyup Control_L"])
            .status()
            .expect("xte (from xautomation) runs")
            .success()
    );
    let capture = loop {
        if let Ok(entries) = std::fs::read_dir(dir.join("captures"))
            && let Some(path) = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|ext| ext == "png"))
        {
            break path;
        }
        assert!(
            Instant::now() < deadline,
            "Ctrl+F5 saves a shader screenshot"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(
        http(addr, "POST", "/api/control/quit", &[], Some(json!({}))).0,
        200
    );
    assert!(emulator.0.wait().unwrap().success());
    assert_eq!(&std::fs::read(capture).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    let log = std::fs::read_to_string(dir.join("emulator.log")).unwrap();
    assert!(log.contains("[DISPLAY] OpenGL"));
    assert!(!log.contains("shader doesn't work"));
}

#[test]
fn the_journal_follows_a_session_to_its_shutdown() {
    let dir = std::env::temp_dir().join(format!("rust-dos-journal-bin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("c")).unwrap();
    std::fs::write(dir.join("c").join("PROBE.COM"), PROBE).unwrap();
    let (mut emulator, addr) = start(&dir);
    let get = |path: &str| http(addr, "GET", path, &[], None);
    let post = |path: &str, body: Value| http(addr, "POST", path, &[], Some(body));

    // At the prompt, then at the probe's first instruction.
    let deadline = Instant::now() + Duration::from_secs(60);
    while !get("/api/status").1["program"].as_str().is_some_and(str::is_empty) {
        assert!(Instant::now() < deadline, "the shell starts");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (status, stop) = post("/api/control/run", json!({"command": "PROBE.COM", "stop_at_entry": true}));
    assert_eq!(status, 200, "{}", stop);
    let cs = stop["registers"]["cs"].as_str().unwrap().to_string();
    let first = stop["stop"]["seq"].as_u64().unwrap();

    // A breakpoint once, and the resume's operation that ends there.
    let (status, listed) = post("/api/breakpoints", json!({"addr": format!("{}:0103", cs), "once": true}));
    assert_eq!((status, listed["once"].as_array().map(Vec::len)), (200, Some(1)), "{}", listed);
    let (_, resumed) = post("/api/control/resume", json!({}));
    let (_, op) = get(&format!("/api/ops/{}?wait=30000", resumed["op"]));
    assert_eq!(op["state"], "stopped", "{}", op);
    assert_eq!((op["stop"]["reason"].as_str(), op["stop"]["once"].as_bool()), (Some("breakpoint"), Some(true)));
    assert_eq!(get("/api/breakpoints").1["breakpoints"], json!([]));

    // A guarded write.
    let (_, status_now) = get("/api/status");
    let seq = status_now["state_seq"].as_u64().unwrap().to_string();
    let write = json!({"addr": "0200:0000", "hex": "12 34"});
    let (status, written) = http(addr, "PUT", "/api/memory", &[("If-State-Seq", &seq)], Some(write.clone()));
    assert_eq!(status, 200, "{}", written);
    let (status, refused) = http(addr, "PUT", "/api/memory", &[("If-State-Seq", &seq)], Some(write));
    assert_eq!((status, refused["precondition"].as_str()), (409, Some("state")), "{}", refused);

    // A strict-match save and load.
    let state = dir.join("probe.state").display().to_string();
    let (status, saved) = post("/api/state/save", json!({"path": state, "strict_match": true}));
    assert_eq!(status, 200, "{}", saved);
    let (status, loaded) = post("/api/state/load", json!({"path": state, "strict_match": true}));
    assert_eq!(status, 200, "{}", loaded);
    let (_, journal) = get(&format!("/api/journal?after={}", first));
    let types: Vec<&str> = journal["entries"].as_array().unwrap().iter().filter_map(|e| e["type"].as_str()).collect();
    let tail = &types[types.len() - 4..];
    assert_eq!(tail, ["state_saved", "state_loaded", "debugger_reset", "paused"], "{:?}", types);

    // Quit: a long poll in flight gets `shutdown`, and the emulator ends.
    let last = journal["last"].as_u64().unwrap();
    let poll = std::thread::spawn(move || http(addr, "GET", &format!("/api/journal?after={}&type=paused&wait=30000", last), &[], None));
    std::thread::sleep(Duration::from_millis(200));
    let (status, quit) = post("/api/control/quit", json!({}));
    assert_eq!((status, quit["shutting_down"].as_bool()), (200, Some(true)));
    let (_, polled) = poll.join().unwrap();
    let entries = polled["entries"].as_array().unwrap();
    assert_eq!(entries.last().unwrap()["type"], "shutdown", "{}", polled);
    assert_eq!(entries.last().unwrap()["reason"], "quit");
    let deadline = Instant::now() + Duration::from_secs(30);
    let code = loop {
        if let Some(code) = emulator.0.try_wait().unwrap() {
            break code;
        }
        assert!(Instant::now() < deadline, "the emulator ends");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(code.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_check_files_load_names_the_files_changed_since_the_save_and_one_without_it_reads_none() {
    let dir = std::env::temp_dir().join(format!("rust-dos-contents-bin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("c").join("SAVES")).unwrap();
    std::fs::write(dir.join("c").join("CONFIG.DAT"), "sound=1").unwrap();
    let (_emulator, addr) = start(&dir);
    let get = |path: &str| http(addr, "GET", path, &[], None);
    let post = |path: &str, body: Value| http(addr, "POST", path, &[], Some(body));
    let deadline = Instant::now() + Duration::from_secs(60);
    while !get("/api/status").1["program"].as_str().is_some_and(str::is_empty) {
        assert!(Instant::now() < deadline, "the shell starts");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(post("/api/control/pause", json!({})).0, 200);
    // The states go beside C:'s folder, out of it.
    let state = |name: &str| dir.join(name).display().to_string();
    let checked = |name: &str, strict: bool| json!({"path": state(name), "strict_match": strict, "check_files": true});
    let (status, saved) = post("/api/state/save", checked("a.state", true));
    assert_eq!(status, 200, "{}", saved);
    let c = &saved["header"]["media"][0];
    assert_eq!((c["drive"].as_str(), c["files_recorded"].as_u64()), (Some("C"), Some(2)), "{}", saved);
    let (status, loaded) = post("/api/state/load", checked("a.state", true));
    assert_eq!(status, 200, "{}", loaded);
    assert!(loaded.get("differences").is_none() && loaded.get("unchecked").is_none(), "{}", loaded);
    // A save without check_files, strict or not, records no files.
    for (name, strict) in [("b.state", true), ("c.state", false)] {
        let (status, saved) = post("/api/state/save", json!({"path": state(name), "strict_match": strict}));
        assert_eq!(status, 200, "{}", saved);
        assert!(saved["header"]["media"][0].get("files_recorded").is_none(), "{}", saved);
    }

    // A save game written and the configuration changed after the save.
    std::fs::write(dir.join("c").join("SAVES").join("GAME1.SAV"), "saved game").unwrap();
    std::fs::write(dir.join("c").join("CONFIG.DAT"), "sound=0").unwrap();
    let (status, refused) = post("/api/state/load", checked("a.state", true));
    assert_eq!((status, refused["loaded"].as_bool()), (409, Some(false)), "{}", refused);
    let expected = json!([
        "drive C: file CONFIG.DAT: its contents differ from when it was saved",
        "drive C: file SAVES/GAME1.SAV: new since the save",
    ]);
    assert_eq!(refused["differences"], expected, "{}", refused);
    // Without strict_match it goes through and lists them.
    let (status, loaded) = post("/api/state/load", checked("a.state", false));
    assert_eq!((status, &loaded["differences"]), (200, &expected), "{}", loaded);
    // Without check_files no file is compared, even for a state with the
    // record and a strict match.
    for strict in [true, false] {
        let (status, loaded) = post("/api/state/load", json!({"path": state("a.state"), "strict_match": strict}));
        assert_eq!(status, 200, "{}", loaded);
        assert!(loaded.get("differences").is_none() && loaded.get("unchecked").is_none(), "{}", loaded);
    }

    // A state saved without check_files: a check_files load says it
    // couldn't check C: and goes through.
    let (status, loaded) = post("/api/state/load", checked("b.state", true));
    assert_eq!(status, 200, "{}", loaded);
    let unchecked = loaded["unchecked"].as_array().unwrap();
    assert!(unchecked.len() == 1 && unchecked[0].as_str().unwrap().starts_with("drive C: wasn't checked"), "{}", loaded);
    assert_eq!(post("/api/control/quit", json!({})).0, 200);
}

/// A host folder as the emulator shows it: canonical, without Windows'
/// `\\?\` prefix.
fn shown(path: &std::path::Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap().display().to_string();
    canonical.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(canonical)
}

/// The shell started and the machine paused, on the emulator at `addr`.
fn paused_at_the_prompt(addr: SocketAddr) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !http(addr, "GET", "/api/status", &[], None).1["program"].as_str().is_some_and(str::is_empty) {
        assert!(Instant::now() < deadline, "the shell starts");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(http(addr, "POST", "/api/control/pause", &[], Some(json!({}))).0, 200);
}

/// The lines logged at start-up before the debug server starts (which
/// renderer draws the window, the configuration's warnings) are in its log
/// as in the log file, ahead of the shell's, numbered from 1.
#[test]
fn the_log_has_the_lines_logged_before_the_debug_server_started() {
    let dir = std::env::temp_dir().join(format!("rust-dos-early-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("c")).unwrap();
    let _cleanup = RemoveTestDir(dir.clone());
    let (mut emulator, addr) = start_with_config(&dir, None, true, &[]);
    paused_at_the_prompt(addr);
    let (status, display) = http(addr, "GET", "/api/log?grep=DISPLAY", &[], None);
    assert_eq!(status, 200, "{}", display);
    let lines = display["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "{}", display);
    assert!(
        lines[0]["line"].as_str().unwrap().starts_with("[DISPLAY] "),
        "{}",
        display
    );
    // The oldest lines: without `after_n` the log gives the newest.
    let (_, log) = http(addr, "GET", "/api/log?after_n=0&limit=1000", &[], None);
    assert_eq!(log["lines"][0]["n"], 1, "{}", log);
    let served: Vec<String> = log["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l["line"].as_str().map(str::to_string))
        .collect();
    assert_eq!(
        http(addr, "POST", "/api/control/quit", &[], Some(json!({}))).0,
        200
    );
    let _ = emulator.0.wait();

    // Up to the shell's line, the same lines in the same order as the log
    // file, after its own first line, which says which rust-dos started.
    let file = std::fs::read_to_string(dir.join("emulator.log")).unwrap();
    let shell = |lines: &[&str]| {
        lines
            .iter()
            .position(|l| l.starts_with("[SYSTEM] Shell Loaded"))
    };
    let logged: Vec<&str> = file.lines().skip(1).collect();
    let served: Vec<&str> = served.iter().map(String::as_str).collect();
    let (in_file, in_log) = (shell(&logged).unwrap(), shell(&served).unwrap());
    assert!(in_log > 0, "{:?}", served);
    assert_eq!(served[..in_log], logged[..in_file]);
}

/// A load keeps the speed the emulator runs at, whatever speed the state
/// was saved at: `--cycles`, or the last one `/api/speed` set.
#[test]
fn a_load_keeps_the_speed_the_emulator_runs_at() {
    let dir = std::env::temp_dir().join(format!("rust-dos-load-speed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("c")).unwrap();
    let (_emulator, addr) = start_with_config(&dir, None, false, &["--cycles", "7000"]);
    paused_at_the_prompt(addr);
    let get = |path: &str| http(addr, "GET", path, &[], None);
    let post = |path: &str, body: Value| http(addr, "POST", path, &[], Some(body));
    let rate = || get("/api/status").1["cycles_per_ms"].as_u64();
    let state = dir.join("a.state").display().to_string();
    assert_eq!(rate(), Some(7000));
    let (status, saved) = post("/api/state/save", json!({"path": state}));
    assert_eq!(status, 200, "{}", saved);
    let load = |strict: bool| {
        let body = json!({"path": state, "strict_match": strict});
        let (status, loaded) = post("/api/state/load", body);
        assert_eq!(status, 200, "{}", loaded);
        // The speed isn't a difference: the load doesn't bring it.
        assert!(loaded.get("differences").is_none(), "{}", loaded);
    };

    // --cycles 7000 when saved, 20000 when loaded.
    assert_eq!(post("/api/speed", json!({"cycles": "20000"})).0, 200);
    load(true);
    assert_eq!(rate(), Some(20000));
    // At max, the load goes on at the rate max had (paused, it has had
    // no frames to tune it from 20000).
    assert_eq!(post("/api/speed", json!({"cycles": "max"})).0, 200);
    load(false);
    assert_eq!(rate(), Some(20000));
    // At auto, the search starts from the state's rate.
    assert_eq!(post("/api/speed", json!({"cycles": "auto"})).0, 200);
    load(false);
    assert_eq!(rate(), Some(7000));
    // No load changed the speed setting: the journal's speed changes are
    // the three /api/speed calls.
    let changes = get("/api/journal?after=0&type=speed_changed").1;
    let sources: Vec<&str> = changes["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["source"].as_str())
        .collect();
    assert_eq!(sources, ["debugger", "debugger", "debugger"], "{}", changes);
    assert_eq!(post("/api/control/quit", json!({})).0, 200);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_load_takes_a_folder_drive_from_a_copy_of_its_folder_in_another_run() {
    let root = std::env::temp_dir().join(format!("rust-dos-load-folders-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (first, second) = (root.join("first"), root.join("second"));
    std::fs::create_dir_all(first.join("c").join("SAVES")).unwrap();
    std::fs::write(first.join("c").join("CONFIG.DAT"), "sound=1").unwrap();
    let state = root.join("a.state").display().to_string();

    // The first run saves its machine, with a record of the files on C:.
    let (emulator, addr) = start(&first);
    paused_at_the_prompt(addr);
    let save = json!({"path": state, "strict_match": true, "check_files": true});
    let (status, saved) = http(addr, "POST", "/api/state/save", &[], Some(save));
    assert_eq!(status, 200, "{}", saved);
    assert_eq!(http(addr, "POST", "/api/control/quit", &[], Some(json!({}))).0, 200);
    drop(emulator);

    // The second run's C: is a copy of the first's folder, in another place.
    std::fs::create_dir_all(second.join("c").join("SAVES")).unwrap();
    std::fs::write(second.join("c").join("CONFIG.DAT"), "sound=1").unwrap();
    let (_emulator, addr) = start(&second);
    paused_at_the_prompt(addr);
    let post = |path: &str, body: Value| http(addr, "POST", path, &[], Some(body));
    let copy = second.join("c").display().to_string();
    let load = |folders: Value| json!({"path": state, "strict_match": true, "check_files": true, "folders": folders});

    // Without folders the state's C: is another folder: refused.
    let (status, refused) = post("/api/state/load", json!({"path": state, "strict_match": true, "check_files": true}));
    assert_eq!(status, 409, "{}", refused);
    assert!(refused["differences"][0].as_str().unwrap().starts_with("drive C: folder: the state has"), "{}", refused);

    // A drive the state hasn't, a relative path, and folders on a save are refused.
    let (status, refused) = post("/api/state/load", load(json!({"D": copy})));
    assert_eq!((status, refused["unchanged"].as_bool()), (400, Some(true)), "{}", refused);
    let (status, refused) = post("/api/state/load", load(json!({"C": "c"})));
    assert_eq!(status, 400, "{}", refused);
    let missing = root.join("missing").display().to_string();
    let (status, refused) = post("/api/state/load", load(json!({"C": missing})));
    assert_eq!((status, refused["unchanged"].as_bool()), (400, Some(true)), "{}", refused);
    let (status, refused) = post("/api/state/load", load(json!({"C": copy, "c": copy})));
    assert_eq!(status, 400, "{}", refused);
    let (status, refused) = post("/api/state/save", json!({"path": state, "folders": {"C": copy}}));
    assert_eq!(status, 400, "{}", refused);

    // A file of the copy that differs from the record is named, and nothing is loaded.
    std::fs::write(second.join("c").join("CONFIG.DAT"), "sound=0").unwrap();
    let (status, refused) = post("/api/state/load", load(json!({"C": copy})));
    assert_eq!(status, 409, "{}", refused);
    assert_eq!(refused["differences"], json!(["drive C: file CONFIG.DAT: its contents differ from when it was saved"]));
    std::fs::write(second.join("c").join("CONFIG.DAT"), "sound=1").unwrap();

    // With the copy as it was, the state loads and C: stays the copy.
    let (status, loaded) = post("/api/state/load", load(json!({"c": copy})));
    assert_eq!(status, 200, "{}", loaded);
    assert_eq!(loaded["folders"], json!({"C": copy}), "{}", loaded);
    assert_eq!(loaded["header"]["media"][0]["folder"].as_str(), Some(shown(&first.join("c")).as_str()));
    let drives = http(addr, "GET", "/api/drive", &[], None).1;
    assert_eq!(drives["drives"]["C"]["path"].as_str(), Some(shown(&second.join("c")).as_str()), "{}", drives);
    let entries = http(addr, "GET", "/api/journal?after=0&type=state_loaded", &[], None).1;
    assert_eq!(entries["entries"][0]["folders"], json!({"C": copy}), "{}", entries);
    assert_eq!(post("/api/control/quit", json!({})).0, 200);
    let _ = std::fs::remove_dir_all(&root);
}

/// The files of the folder `dir`, by path with `/` between names, and
/// their contents.
fn tree(dir: &std::path::Path) -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, prefix: &str, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.map(Result::unwrap) {
            let name = format!("{}{}", prefix, entry.file_name().to_string_lossy());
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), &format!("{}/", name), out);
            } else {
                out.push((name, std::fs::read_to_string(entry.path()).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out.sort();
    out
}

/// Make the state file at `path` one that a rust-dos from before states
/// kept their overlays could have saved: its header without
/// `overlay_files`.
fn without_overlay_record(path: &std::path::Path) {
    let data = std::fs::read(path).unwrap();
    // The magic and the format's version, then the header's length and
    // the header, then the picture's and the state.
    let len = u32::from_le_bytes(data[10..14].try_into().unwrap()) as usize;
    let mut header: Value = serde_json::from_slice(&data[14..14 + len]).unwrap();
    for medium in header["media"].as_array_mut().unwrap() {
        medium.as_object_mut().unwrap().remove("overlay_files");
    }
    let json = serde_json::to_vec(&header).unwrap();
    let mut out = data[..10].to_vec();
    out.extend((json.len() as u32).to_le_bytes());
    out.extend(&json);
    out.extend(&data[14 + len..]);
    std::fs::write(path, out).unwrap();
}

#[test]
fn a_state_carries_its_overlay_and_a_load_puts_it_where_it_says() {
    let root = std::env::temp_dir().join(format!("rust-dos-load-overlays-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let _cleanup = RemoveTestDir(root.clone());
    let (first, second) = (root.join("first"), root.join("second"));
    // C: is a folder left as it is, under an overlay that holds what a
    // program changed: a new save game and a changed configuration.
    std::fs::create_dir_all(first.join("c")).unwrap();
    std::fs::write(first.join("c").join("CONFIG.DAT"), "sound=1").unwrap();
    let upper = first.join("up");
    std::fs::create_dir_all(upper.join("SAVES")).unwrap();
    std::fs::write(upper.join("SAVES").join("GAME1.SAV"), "level 3").unwrap();
    std::fs::write(upper.join("CONFIG.DAT"), "sound=0").unwrap();
    let state_path = root.join("states").join("a.state");
    let state = state_path.display().to_string();
    let side = root.join("states").join("a.C.overlay");

    let (emulator, addr) = start(&first);
    paused_at_the_prompt(addr);
    let lower = first.join("c").display().to_string();
    let mount = json!({"path": lower, "overlay": upper.display().to_string()});
    let (status, drives) = http(addr, "PUT", "/api/drive/C", &[], Some(mount));
    assert_eq!(status, 200, "{}", drives);
    let upper_text = upper.display().to_string();
    assert_eq!(drives["drives"]["C"]["overlay"].as_str(), Some(upper_text.as_str()), "{}", drives);
    let save = json!({"path": state, "strict_match": true, "check_files": true});
    let (status, saved) = http(addr, "POST", "/api/state/save", &[], Some(save));
    assert_eq!(status, 200, "{}", saved);
    // The reply counts the files and folders of the overlay the state keeps.
    assert_eq!(saved["header"]["media"][0]["overlay_files_recorded"], json!(3), "{}", saved);
    // `overlays` is for a load.
    let body = json!({"path": state, "overlays": {"C": lower}});
    let (status, refused) = http(addr, "POST", "/api/state/save", &[], Some(body));
    assert_eq!(status, 400, "{}", refused);
    assert_eq!(http(addr, "POST", "/api/control/quit", &[], Some(json!({}))).0, 200);
    drop(emulator);
    // The copy beside the state holds the overlay's files.
    let saved_files = vec![
        ("CONFIG.DAT".to_string(), "sound=0".to_string()),
        ("SAVES/GAME1.SAV".to_string(), "level 3".to_string()),
    ];
    assert_eq!(tree(&side), saved_files);

    // The overlay of the run that saved it goes: the state stands alone.
    std::fs::remove_dir_all(&upper).unwrap();
    std::fs::create_dir_all(second.join("c")).unwrap();
    std::fs::write(second.join("c").join("CONFIG.DAT"), "sound=1").unwrap();
    let (_emulator, addr) = start(&second);
    paused_at_the_prompt(addr);
    let post = |path: &str, body: Value| http(addr, "POST", path, &[], Some(body));
    let copy = second.join("c").display().to_string();
    let load = |overlays: Value| {
        json!({"path": state, "strict_match": true, "check_files": true, "folders": {"C": copy}, "overlays": overlays})
    };

    // A folder that holds other files isn't written, and nothing is loaded.
    let other = second.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("X.DAT"), "x").unwrap();
    let (status, refused) = post("/api/state/load", load(json!({"C": other.display().to_string()})));
    assert_eq!((status, refused["unchanged"].as_bool()), (400, Some(true)), "{}", refused);
    assert_eq!(tree(&other), [("X.DAT".to_string(), "x".to_string())]);
    // A relative path, and a drive the state hasn't, are refused.
    let (status, refused) = post("/api/state/load", load(json!({"C": "up"})));
    assert_eq!(status, 400, "{}", refused);
    let (status, refused) = post("/api/state/load", load(json!({"D": other.display().to_string()})));
    assert_eq!(status, 400, "{}", refused);

    // Onto a folder that isn't there yet: it is made and gets the files.
    let target = second.join("up");
    let target_text = target.display().to_string();
    let (status, loaded) = post("/api/state/load", load(json!({"C": target_text})));
    assert_eq!(status, 200, "{}", loaded);
    assert_eq!(loaded["overlays"], json!({"C": target_text}), "{}", loaded);
    assert_eq!(tree(&target), saved_files);
    assert!(!upper.exists(), "the overlay folder the state records isn't made again");
    let drives = http(addr, "GET", "/api/drive", &[], None).1;
    assert_eq!(drives["drives"]["C"]["path"].as_str(), Some(shown(&second.join("c")).as_str()), "{}", drives);
    assert_eq!(drives["drives"]["C"]["overlay"].as_str(), Some(target_text.as_str()), "{}", drives);
    let entries = http(addr, "GET", "/api/journal?after=0&type=state_loaded", &[], None).1;
    assert_eq!(entries["entries"][0]["overlays"], json!({"C": target_text}), "{}", entries);

    // Onto a folder that holds the same files: taken as it is.
    let (status, loaded) = post("/api/state/load", load(json!({"C": target_text})));
    assert_eq!(status, 200, "{}", loaded);
    assert_eq!(tree(&target), saved_files);

    // Without a mapping, into a new folder of this run's.
    let plain = json!({"path": state, "strict_match": true, "check_files": true, "folders": {"C": copy}});
    let (status, loaded) = post("/api/state/load", plain.clone());
    assert_eq!(status, 200, "{}", loaded);
    let fresh = std::path::PathBuf::from(loaded["overlays"]["C"].as_str().unwrap());
    assert_ne!(fresh, target);
    assert_eq!(tree(&fresh), saved_files);
    assert!(!upper.exists(), "the overlay folder the state records isn't made again");

    // A copy beside the state that changed since the save is refused.
    std::fs::write(side.join("CONFIG.DAT"), "sound=2").unwrap();
    let (status, refused) = post("/api/state/load", plain.clone());
    assert_eq!((status, refused["unchanged"].as_bool()), (400, Some(true)), "{}", refused);
    std::fs::write(side.join("CONFIG.DAT"), "sound=0").unwrap();
    // So is a state whose copy isn't beside it, and the error names it.
    let moved = root.join("states").join("moved");
    std::fs::rename(&side, &moved).unwrap();
    let (status, refused) = post("/api/state/load", plain.clone());
    assert_eq!(status, 400, "{}", refused);
    assert!(refused["error"].as_str().unwrap().contains("a.C.overlay"), "{}", refused);
    std::fs::rename(&moved, &side).unwrap();

    // A state saved before states kept their overlays mounts the overlay
    // folder it records, as it did.
    without_overlay_record(&state_path);
    let (status, loaded) = post("/api/state/load", json!({"path": state}));
    assert_eq!(status, 200, "{}", loaded);
    assert!(loaded.get("overlays").is_none(), "{}", loaded);
    let drives = http(addr, "GET", "/api/drive", &[], None).1;
    assert_eq!(drives["drives"]["C"]["overlay"].as_str(), Some(upper_text.as_str()), "{}", drives);
    assert_eq!(post("/api/control/quit", json!({})).0, 200);
}
