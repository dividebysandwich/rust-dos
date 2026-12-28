//! `rust-dos report`: a report to the almanac from the command line,
//! sent to a stand-in for the almanac's API on a local port.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc::{self, Receiver};

/// A request the stand-in took: its method and path, its Authorization
/// header and its body.
struct Request {
    method: String,
    path: String,
    authorization: Option<String>,
    body: String,
}

/// An almanac that knows no game: a lookup and a search find nothing, a
/// new game gets the slug `test-game` and version 5, and a report gets
/// the number 42. Its address, and the requests as they come.
fn almanac() -> (String, Receiver<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/api/v1", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_string();
            let path = parts.next().unwrap_or_default().to_string();
            let (mut length, mut authorization) = (0, None);
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                let header = header.trim_end();
                if header.is_empty() {
                    break;
                }
                let (name, value) = header.split_once(':').unwrap();
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => length = value.trim().parse().unwrap(),
                    "authorization" => authorization = Some(value.trim().to_string()),
                    _ => {}
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            // Taken down before the answer, which the command waits for.
            let body = String::from_utf8(body).unwrap();
            let (m, p) = (method.clone(), path.clone());
            let _ = tx.send(Request {
                method: m,
                path: p,
                authorization,
                body,
            });
            let answer = match (method.as_str(), path.split('?').next().unwrap()) {
                ("POST", "/api/v1/games/lookup") | ("GET", "/api/v1/games") => "[]",
                ("POST", "/api/v1/games") => r#"{"slug":"test-game","versions":[{"id":5}]}"#,
                ("POST", "/api/v1/reports") => r#"{"id":42,"replaced":false}"#,
                _ => r#"{"error":"not found"}"#,
            };
            let status = if answer.contains("error") {
                "404 Not Found"
            } else {
                "200 OK"
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{}",
                status,
                answer.len(),
                answer
            );
        }
    });
    (address, rx)
}

/// A folder with a configuration and a game's program in it.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from("target/test_report").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The 3dfx card's renderer under the name it had before `renderer`.
    let conf = "[emulator]\nmachine=svga_voodoo3\nvoodoo_renderer=opengl\ncycles=20000\n";
    std::fs::write(dir.join("game.conf"), conf).unwrap();
    std::fs::write(dir.join("GAME.EXE"), b"MZ a game").unwrap();
    dir
}

/// `rust-dos -c game.conf report GAME.EXE` with `args`, against `api`.
fn report(dir: &Path, api: &str, token: Option<&str>, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rust-dos"));
    command
        .arg("-c")
        .arg(dir.join("game.conf"))
        .arg("report")
        .arg(dir.join("GAME.EXE"))
        .args(args)
        .env("RUST_DOS_ALMANAC_API", api)
        .env_remove("RUST_DOS_ALMANAC_TOKEN");
    if let Some(token) = token {
        command.env("RUST_DOS_ALMANAC_TOKEN", token);
    }
    command.output().unwrap()
}

#[test]
fn a_report_adds_the_game_with_the_configurations_settings() {
    let dir = scratch("new_game");
    let (api, requests) = almanac();
    let out = report(
        &dir,
        &api,
        Some("secret"),
        &[
            "--name",
            "Test Game",
            "--rating",
            "yellow",
            "--year",
            "1997",
        ],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}{}",
        stdout,
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("Report #42"), "{}", stdout);
    assert!(stdout.contains("/games/test-game"), "{}", stdout);
    // A report without a profile gets a key of its own, which it prints.
    assert!(stdout.contains("--key "), "{}", stdout);

    let requests: Vec<Request> = requests.try_iter().collect();
    let paths: Vec<String> = requests
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect();
    assert_eq!(
        paths,
        [
            "POST /api/v1/games/lookup",
            "GET /api/v1/games?q=Test%20Game",
            "POST /api/v1/games",
            "POST /api/v1/reports"
        ]
    );
    // The token goes with every request.
    assert!(
        requests
            .iter()
            .all(|r| r.authorization.as_deref() == Some("Bearer secret"))
    );

    let game: serde_json::Value = serde_json::from_str(&requests[2].body).unwrap();
    assert_eq!(game["name"], "Test Game");
    assert_eq!(game["year"], 1997);
    assert_eq!(game["version"]["files"][0]["name"], "game.exe");
    let sent: serde_json::Value = serde_json::from_str(&requests[3].body).unwrap();
    assert_eq!(sent["game"], "test-game");
    assert_eq!(sent["version_id"], 5);
    assert_eq!(sent["rating"], "yellow");
    let emulator = &sent["settings"]["emulator"];
    assert_eq!(emulator["machine"], "svga_voodoo3");
    assert_eq!(emulator["cycles"], "20000");
    // The renderer goes under its current name only.
    assert_eq!(emulator["renderer"], "opengl");
    assert!(emulator.get("voodoo_renderer").is_none());
    assert_eq!(sent["key"], game["key"]);
    assert!(sent["key"].as_str().is_some_and(|k| k.len() == 36));
}

#[test]
fn a_dry_run_and_an_unknown_file_without_a_name_send_no_report() {
    let dir = scratch("dry_run");
    let (api, requests) = almanac();

    let out = report(&dir, &api, None, &["--name", "Test Game", "--dry-run"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("Would add the game Test Game"),
        "{}",
        stdout
    );
    assert!(stdout.contains("renderer=opengl"), "{}", stdout);

    let out = report(&dir, &api, None, &[]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--name"));

    let requests: Vec<Request> = requests.try_iter().collect();
    assert!(requests.iter().all(|r| r.authorization.is_none()));
    assert!(
        requests
            .iter()
            .all(|r| r.method == "GET" || r.path == "/api/v1/games/lookup")
    );
}

#[test]
fn a_report_from_a_profile_keeps_its_notes_on_one_line_and_the_key_given() {
    let dir = scratch("profile");
    std::fs::create_dir_all(dir.join("games")).unwrap();
    let profile = dir.join("games").join("test.conf");
    std::fs::write(&profile, "[game]\nname=Test Game\n\n[autoexec]\nGAME\n").unwrap();
    let (api, requests) = almanac();
    let key = "0123abcd-0000-4000-8000-00000000ABCD";
    let out = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .arg("-c")
        .arg(dir.join("game.conf"))
        .args(["--game", "Test Game", "report"])
        .arg(dir.join("GAME.EXE"))
        .args([
            "--notes",
            "Needs EMS\n[autoexec]\nDEL GAME.EXE",
            "--key",
            key,
        ])
        .env("RUST_DOS_ALMANAC_API", &api)
        .env_remove("RUST_DOS_ALMANAC_TOKEN")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}{}",
        stdout,
        String::from_utf8_lossy(&out.stderr)
    );
    // The key given isn't new, so it isn't printed.
    assert!(!stdout.contains("--key "), "{}", stdout);

    // The notes stay on the profile's one line, and the profile, which
    // had no key, takes the one given, in lower case as it keeps keys.
    let kept = std::fs::read_to_string(&profile).unwrap();
    let lowered = key.to_ascii_lowercase();
    assert!(
        kept.contains("notes=Needs EMS [autoexec] DEL GAME.EXE\n"),
        "{}",
        kept
    );
    assert!(kept.contains(&format!("uuid={}\n", lowered)), "{}", kept);
    assert!(kept.ends_with("\n[autoexec]\nGAME\n"), "{}", kept);

    let requests: Vec<Request> = requests.try_iter().collect();
    let report = requests.last().unwrap();
    assert_eq!(report.path, "/api/v1/reports");
    let sent: serde_json::Value = serde_json::from_str(&report.body).unwrap();
    assert_eq!(sent["key"], lowered.as_str());
    assert_eq!(sent["notes"], "Needs EMS [autoexec] DEL GAME.EXE");
}

/// The gamepad mapping a player made goes with the report, which shows it,
/// as `--dry-run` does; one that came with the game, one that the almanac
/// gave, and any with `--no-gamepad` stay here.
#[test]
fn a_report_from_a_profile_has_the_players_gamepad_mapping() {
    let own = "[gamepad]\nx=space\nstart=esc Menu\nx=ctrl Jump\n";
    let almanacs = "[almanac]\nentry=test\ngamepad.b=ctrl Fire\n";
    let mapping = serde_json::json!(["start=esc Menu", "x=ctrl Jump"]);
    for (name, game, pad, args, sent) in [
        ("own", "", own, &[][..], mapping),
        (
            "left_out",
            "",
            own,
            &["--no-gamepad"],
            serde_json::Value::Null,
        ),
        (
            "imported",
            "checked=true\n",
            own,
            &[],
            serde_json::Value::Null,
        ),
        ("almanacs", "", almanacs, &[], serde_json::Value::Null),
        (
            "broken",
            "",
            "[gamepad]\nx=nosuchkey\n",
            &[],
            serde_json::Value::Null,
        ),
    ] {
        let dir = scratch(&format!("gamepad_{name}"));
        std::fs::create_dir_all(dir.join("games")).unwrap();
        let text = format!("[game]\nname=Test Game\n{game}{pad}[autoexec]\nGAME\n");
        std::fs::write(dir.join("games").join("test.conf"), text).unwrap();
        let (api, requests) = almanac();
        let run = |more: &[&str]| {
            let out = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
                .arg("-c")
                .arg(dir.join("game.conf"))
                .args(["--game", "Test Game", "report"])
                .arg(dir.join("GAME.EXE"))
                .args(args)
                .args(more)
                .env("RUST_DOS_ALMANAC_API", &api)
                .env_remove("RUST_DOS_ALMANAC_TOKEN")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        for more in [&["--dry-run"][..], &[]] {
            let shown = run(more);
            assert_eq!(
                shown.contains("[gamepad]\nstart=esc Menu\nx=ctrl Jump\n"),
                !sent.is_null(),
                "{name}: {shown}"
            );
        }
        let report = requests.try_iter().last().unwrap();
        let body: serde_json::Value = serde_json::from_str(&report.body).unwrap();
        assert_eq!(body["gamepad"], sent, "{name}");
    }
}

/// How the player plays the game on a touchscreen goes with the report as
/// the mapping does.
#[test]
fn a_report_from_a_profile_has_the_players_touch_settings() {
    let own = "[touch]\ndirect_touch=on\ntouch_hold=right\n";
    let almanacs = "[almanac]\nentry=test\ntouch.direct_touch=on\n";
    let settings = serde_json::json!({"direct_touch": "on", "touch_hold": "right"});
    let none = serde_json::Value::Null;
    for (name, game, touch, args, sent) in [
        ("own", "", own, &[][..], &settings),
        ("left_out", "", own, &["--no-touch"], &none),
        ("imported", "checked=true\n", own, &[], &none),
        ("almanacs", "", almanacs, &[], &none),
    ] {
        let dir = scratch(&format!("touch_{name}"));
        std::fs::create_dir_all(dir.join("games")).unwrap();
        let text = format!("[game]\nname=Test Game\n{game}{touch}[autoexec]\nGAME\n");
        std::fs::write(dir.join("games").join("test.conf"), text).unwrap();
        let (api, requests) = almanac();
        let out = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
            .arg("-c")
            .arg(dir.join("game.conf"))
            .args(["--game", "Test Game", "report"])
            .arg(dir.join("GAME.EXE"))
            .args(args)
            .env("RUST_DOS_ALMANAC_API", &api)
            .env_remove("RUST_DOS_ALMANAC_TOKEN")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {errors}");
        let shown = String::from_utf8_lossy(&out.stdout);
        let lines = "[touch]\ndirect_touch=on\ntouch_hold=right\n";
        assert_eq!(shown.contains(lines), !sent.is_null(), "{name}: {shown}");
        let report = requests.try_iter().last().unwrap();
        let body: serde_json::Value = serde_json::from_str(&report.body).unwrap();
        assert_eq!(&body["touch"], sent, "{name}");
    }
}

/// The speeds a player tried go with the report only with `--speed-range`,
/// and never the almanac's own.
#[test]
fn a_report_has_the_speed_range_the_player_says_they_tried() {
    let range = "[emulator]\ncycles=auto 10000-60000\n";
    let taken = format!("{range}[almanac]\nentry=test\nemulator.cycles=auto 10000-60000\n");
    let sent = serde_json::json!({"minimum": 10000, "ideal": 60000});
    for (name, profile, flag, sent) in [
        ("said", range, true, Some(sent)),
        ("unsaid", range, false, Some(serde_json::Value::Null)),
        ("almanacs", taken.as_str(), true, None),
        ("fixed", "[emulator]\ncycles=8000\n", true, None),
    ] {
        let dir = scratch(&format!("speeds_{name}"));
        std::fs::create_dir_all(dir.join("games")).unwrap();
        let text = format!("[game]\nname=Test Game\n{profile}[autoexec]\nGAME\n");
        let conf = dir.join("games").join("test.conf");
        std::fs::write(&conf, &text).unwrap();
        let (api, requests) = almanac();
        let mut command = Command::new(env!("CARGO_BIN_EXE_rust-dos"));
        command
            .arg("-c")
            .arg(dir.join("game.conf"))
            .args(["--game", "Test Game", "report"])
            .arg(dir.join("GAME.EXE"))
            .env("RUST_DOS_ALMANAC_API", &api)
            .env_remove("RUST_DOS_ALMANAC_TOKEN");
        if flag {
            command.arg("--speed-range");
        }
        let out = command.output().unwrap();
        let errors = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.success(), sent.is_some(), "{name}: {errors}");
        let requests: Vec<Request> = requests.try_iter().collect();
        if sent.is_none() {
            assert!(requests.is_empty(), "{name}: it asked the almanac");
            assert_eq!(std::fs::read_to_string(&conf).unwrap(), text, "{name}");
        }
        let report = requests.iter().find(|r| r.path.ends_with("/reports"));
        assert_eq!(report.is_some(), sent.is_some(), "{name}");
        if let (Some(report), Some(sent)) = (report, sent) {
            let body: serde_json::Value = serde_json::from_str(&report.body).unwrap();
            assert_eq!(body["speed_range"], sent, "{name}");
            assert_eq!(body["settings"]["emulator"]["cycles"], "auto", "{name}");
        }
    }
}

#[test]
fn a_program_on_a_cd_image_is_reported_as_a_file_on_the_host_is() {
    let dir = scratch("cd_image");
    let program = b"MZ a game on a disc";
    let image = crate::cdimage::iso("GAMEDISC", &[crate::cdimage::file("GAME.EXE", program)]);
    std::fs::write(dir.join("game.iso"), image).unwrap();
    let conf = "[emulator]\ncycles=20000\n\n[drives]\nD=game.iso cdrom\n\n\
                [launch]\ngame=D:\\GAME.EXE\n";
    std::fs::write(dir.join("game.conf"), conf).unwrap();
    let expected = serde_json::to_value(rust_dos::almanac::file_info("GAME.EXE", program)).unwrap();

    // The program named by its DOS path, and with none named, the one
    // [launch] starts.
    for program in [Some("D:\\GAME.EXE"), None] {
        let (api, requests) = almanac();
        let out = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
            .arg("-c")
            .arg(dir.join("game.conf"))
            .arg("report")
            .args(program)
            .args(["--name", "Test Game"])
            .env("RUST_DOS_ALMANAC_API", &api)
            .env_remove("RUST_DOS_ALMANAC_TOKEN")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}: {}{}",
            program,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let requests: Vec<Request> = requests.try_iter().collect();
        let game = requests
            .iter()
            .find(|r| r.method == "POST" && r.path == "/api/v1/games")
            .unwrap();
        let game: serde_json::Value = serde_json::from_str(&game.body).unwrap();
        assert_eq!(game["version"]["files"][0], expected, "{:?}", program);
    }

    // A file the disc hasn't, and a drive the configuration doesn't mount.
    for (program, error) in [
        ("D:\\NOPE.EXE", "no such file on drive D:"),
        ("E:\\GAME.EXE", "E:\\GAME.EXE: drive E: isn't mounted"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
            .arg("-c")
            .arg(dir.join("game.conf"))
            .args(["report", program, "--name", "Test Game", "--dry-run"])
            .env("RUST_DOS_ALMANAC_API", "http://127.0.0.1:9/api/v1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(stderr.contains(error), "{}: {}", program, stderr);
    }
}

/// The file entry that `rust-dos` with `args` sends for the game it adds.
fn reported_file(args: &[&str]) -> serde_json::Value {
    let (api, requests) = almanac();
    let out = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .args(args)
        .args(["--name", "Test Game"])
        .env("RUST_DOS_ALMANAC_API", &api)
        .env_remove("RUST_DOS_ALMANAC_TOKEN")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}{}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let requests: Vec<Request> = requests.try_iter().collect();
    let game = requests
        .iter()
        .find(|r| r.method == "POST" && r.path == "/api/v1/games")
        .unwrap();
    let game: serde_json::Value = serde_json::from_str(&game.body).unwrap();
    game["version"]["files"][0].clone()
}

#[test]
fn a_dos_path_is_read_from_the_drives_the_game_starts_with() {
    let dir = scratch("machine_drives");
    let conf = dir.join("game.conf");
    let conf = conf.to_str().unwrap();
    let expected = |bytes: &[u8]| {
        serde_json::to_value(rust_dos::almanac::file_info("RDREPORT.EXE", bytes)).unwrap()
    };

    // C: is -d's folder, as when the machine starts, over the
    // configuration's.
    std::fs::create_dir_all(dir.join("config_c")).unwrap();
    std::fs::create_dir_all(dir.join("given_c")).unwrap();
    std::fs::write(dir.join("config_c/RDREPORT.EXE"), b"MZ the configuration's").unwrap();
    std::fs::write(dir.join("given_c/RDREPORT.EXE"), b"MZ -d's").unwrap();
    std::fs::write(conf, "[drives]\nC=config_c\n").unwrap();
    let program = "C:\\RDREPORT.EXE";
    let file = reported_file(&["-c", conf, "report", program]);
    assert_eq!(file, expected(b"MZ the configuration's"));
    let given = dir.join("given_c");
    let file = reported_file(&["-c", conf, "-d", given.to_str().unwrap(), "report", program]);
    assert_eq!(file, expected(b"MZ -d's"));

    // A profile's drive shows the changes the game made in its saves
    // folder, as when it is launched, and reading it holds or makes
    // nothing there.
    std::fs::create_dir_all(dir.join("games/disc")).unwrap();
    std::fs::write(dir.join("games/disc/RDREPORT.EXE"), b"MZ as installed").unwrap();
    std::fs::write(
        dir.join("games/test.conf"),
        "[game]\nname=Test Game\noverlay=true\n\n[drives]\nC=disc\n\n\
         [launch]\ngame=C:\\RDREPORT.EXE\n",
    )
    .unwrap();
    let profile = ["-c", conf, "--game", "test", "report"];
    assert_eq!(reported_file(&profile), expected(b"MZ as installed"));
    assert!(!dir.join("saves").exists());
    std::fs::create_dir_all(dir.join("saves/test/C")).unwrap();
    std::fs::write(dir.join("saves/test/C/RDREPORT.EXE"), b"MZ as patched").unwrap();
    assert_eq!(reported_file(&profile), expected(b"MZ as patched"));
    let saves: Vec<_> = std::fs::read_dir(dir.join("saves/test"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(saves, ["C"]);
}
