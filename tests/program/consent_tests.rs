//! What rust-dos sends by itself, and when: the check for a newer version
//! and the lookup of a program in the almanac, each against a stand-in on a
//! local port. Nobody watches these runs, so the check that nobody agreed
//! to isn't made. The lookup needs no agreement with a stand-in.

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

/// The folder of the player's own configuration file in the home `home`.
fn own_folder(home: &Path) -> PathBuf {
    match cfg!(target_os = "macos") {
        true => home.join("Library/Application Support/rust-dos"),
        false => home.join("rust-dos"),
    }
}

/// Run a program with a configuration of the `[emulator]` lines `conf`,
/// that `--config` names: whether the check for a newer version and the
/// lookup went out. It starts from the prompt, or from a game's profile
/// with the lines `profile`. The player's own file has the lines `own`.
fn sent(name: &str, own: &str, conf: &str, profile: Option<&str>) -> (bool, bool) {
    sent_after(name, own, conf, profile, |_| ())
}

/// `sent`, once `prepare` had the path of the game's profile.
fn sent_after(
    name: &str,
    own: &str,
    conf: &str,
    profile: Option<&str>,
    prepare: impl FnOnce(&Path),
) -> (bool, bool) {
    let dir = std::path::absolute(PathBuf::from("target/test_consent").join(name)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (c, home) = (dir.join("c"), dir.join("home"));
    std::fs::create_dir_all(&c).unwrap();
    let own_folder = own_folder(&home);
    std::fs::create_dir_all(&own_folder).unwrap();
    let own = format!("[emulator]\n{own}\n");
    std::fs::write(own_folder.join("rust-dos.conf"), own).unwrap();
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
        // A game is looked up by the program that [launch] names.
        let start = "[launch]\ngame=C:\\GAME.COM\nexit=true\n";
        let text = format!("[game]\nname=Game\n[emulator]\n{lines}\n[drives]\nC=game\n{start}");
        let path = dir.join("games/game.conf");
        std::fs::write(&path, text).unwrap();
        prepare(&path);
    }
    std::fs::write(dir.join("game.conf"), conf).unwrap();
    let ((versions, checked), (almanac, asked)) = (server(), server());
    let run = |home: &Path| {
        Command::new(env!("CARGO_BIN_EXE_rust-dos"))
            .args(["--mute", "--config"])
            .arg(dir.join("game.conf"))
            .args(profile.map(|_| ["--game", "game"]).into_iter().flatten())
            .envs(["HOME", "XDG_CONFIG_HOME", "APPDATA"].map(|name| (name, home)))
            // A window needs a display, even a hidden one.
            .env("SDL_VIDEO_DRIVER", "dummy")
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

/// The player agreed to both, in their own file.
const AGREED: &str = "version_check=true\nalmanac_auto_lookup=ask";

/// What the player switched on goes out: without this, the tests below
/// would pass with no request ever. A game's profile can turn the check
/// off.
#[test]
fn what_the_player_agreed_to_is_sent() {
    assert_eq!(sent("agreed", AGREED, "", None), (true, true));
    let profile = Some("version_check=false");
    assert_eq!(sent("agreed-profile", AGREED, "", profile), (false, true));
}

/// The check for a newer version doesn't go out before the player agreed,
/// also where another file than their own, which can be a game's, switches
/// it on.
#[test]
fn what_nobody_agreed_to_is_not_sent() {
    for (name, conf) in [("unanswered", ""), ("another-file", AGREED)] {
        assert!(!sent(name, "", conf, None).0, "{name}");
    }
}

/// A copy sold with a game sends nothing, with either line alone too,
/// whatever the player agreed to elsewhere.
#[test]
fn a_shipped_copy_sends_nothing() {
    for (name, conf) in [
        ("both", "version_check=never\nalmanac_auto_lookup=never"),
        ("version", "version_check=never"),
        ("almanac", "almanac_auto_lookup=never"),
    ] {
        assert_eq!(sent(name, AGREED, conf, None), (false, false), "{name}");
        // Whatever a player's own profile of the game says.
        let name = format!("{name}-profile");
        let sent = sent(&name, AGREED, conf, Some(AGREED));
        assert_eq!(sent, (false, false), "{name}");
    }
}

/// A game with the settings somebody validated isn't looked up, and is
/// again once its settings aren't those any more.
#[test]
fn a_validated_game_is_looked_up_only_after_a_change() {
    let conf = "version_check=false\nalmanac_auto_lookup=ask";
    let validate = |profile: &Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rust-dos"));
        let out = command.arg("known-good").arg(profile).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
    };
    let profile = Some("memsize=16");
    let looked_up = |name, prepare: &dyn Fn(&Path)| sent_after(name, "", conf, profile, prepare).1;
    assert!(looked_up("not-validated", &|_| ()));
    assert!(!looked_up("validated", &validate));
    assert!(looked_up("changed-since", &|profile| {
        validate(profile);
        let text = std::fs::read_to_string(profile).unwrap();
        let changed = text.replace("memsize=16", "memsize=32");
        assert_ne!(changed, text);
        std::fs::write(profile, changed).unwrap();
    }));
}
