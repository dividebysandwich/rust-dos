//! What rust-dos sends by itself, and when: the check for a newer version
//! and the lookup of a program in the almanac, each against a stand-in on a
//! local port. Nobody watches these runs, so an unanswered setting is off.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// A web server that knows nothing, and says when somebody asks it.
fn server() -> (String, Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let _ = tx.send(());
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
            );
        }
    });
    (address, rx)
}

/// Run a program with the `[emulator]` lines `conf`, in a home without any
/// file of rust-dos's: whether the check for a newer version and the lookup
/// went out. It starts from the prompt, or from a game's profile with the
/// lines `profile`.
fn sent(name: &str, conf: &str, profile: Option<&str>) -> (bool, bool) {
    let dir = std::path::absolute(PathBuf::from("target/test_consent").join(name)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (c, home) = (dir.join("c"), dir.join("home"));
    std::fs::create_dir_all(&c).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    // INT 20h.
    std::fs::write(c.join("GAME.COM"), [0xCD, 0x20]).unwrap();
    let start = "[autoexec]\nC:\nGAME\nEXIT\n";
    let conf = format!(
        "[emulator]\n{conf}\n[drives]\nC=c\n{}",
        profile.map_or(start, |_| "")
    );
    if let Some(lines) = profile {
        let game = dir.join("games/game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::copy(c.join("GAME.COM"), game.join("GAME.COM")).unwrap();
        let text = format!("[game]\nname=Game\n[emulator]\n{lines}\n[drives]\nC=game\n{start}");
        std::fs::write(dir.join("games/game.conf"), text).unwrap();
    }
    std::fs::write(dir.join("game.conf"), conf).unwrap();
    let ((versions, checked), (almanac, asked)) = (server(), server());
    let run = |home: &Path| {
        Command::new(env!("CARGO_BIN_EXE_rust-dos"))
            .args(["--hidden", "--mute", "--config"])
            .arg(dir.join("game.conf"))
            .args(profile.map(|_| ["--game", "game"]).into_iter().flatten())
            .envs(["HOME", "XDG_CONFIG_HOME", "APPDATA"].map(|name| (name, home)))
            .env("RUST_DOS_VERSION_URL", &versions)
            .env("RUST_DOS_ALMANAC_API", &almanac)
            .env_remove("RUST_DOS_ALMANAC_TOKEN")
            .output()
            .unwrap()
    };
    let out = run(&home);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{name}: {said}");
    let came = |requests: Receiver<()>| requests.recv_timeout(Duration::from_millis(500)).is_ok();
    (came(checked), came(asked))
}

/// What the player switched on goes out: without this, the test below
/// would pass with no request ever.
#[test]
fn what_the_player_agreed_to_is_sent() {
    let sent = sent("agreed", "version_check=true\nalmanac=ask", None);
    assert_eq!(sent, (true, true));
}

/// A copy sold with a game sends nothing, with either line alone too. Nor
/// does a check for a newer version that nobody agreed to go out.
#[test]
fn a_shipped_copy_sends_nothing() {
    for (name, conf) in [
        ("both", "version_check=never\nalmanac=never"),
        ("version", "version_check=never"),
        ("almanac", "almanac=never"),
    ] {
        assert_eq!(sent(name, conf, None), (false, false), "{name}");
        // Whatever a player's own profile of the game says.
        let profile = Some("version_check=true\nalmanac=ask");
        let name = format!("{name}-profile");
        assert_eq!(sent(&name, conf, profile), (false, false), "{name}");
    }
    assert!(!sent("unanswered", "", None).0);
}
