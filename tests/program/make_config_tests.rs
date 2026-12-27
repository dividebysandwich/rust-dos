//! `rust-dos make-config` on a game's folder with a CD image: the profile
//! it writes for the installer it finds or is given.

use crate::cdimage::{file, iso};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A Windows 95 program: an MZ header whose `e_lfanew` points at a PE
/// signature.
fn pe_program() -> Vec<u8> {
    let mut bytes = vec![0u8; 0x80];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
    bytes
}

/// A DOS program: an MZ header and nothing a Windows program has.
fn dos_program() -> Vec<u8> {
    let mut bytes = vec![0u8; 0x80];
    bytes[..2].copy_from_slice(b"MZ");
    bytes
}

/// A game folder holding a CD image whose `AUTORUN.INF` opens a DOS menu
/// program, `AUTO.EXE`, with the Windows setup, `SETUP.EXE`, beside it,
/// as on Enemy Infestation's disc.
fn game_folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("make-config-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let game = root.join("Some Game (1998)");
    fs::create_dir_all(&game).unwrap();
    fs::create_dir_all(root.join("config")).unwrap();
    let (pe, dos) = (pe_program(), dos_program());
    let image = iso(
        "GAME",
        &[
            file("AUTORUN.INF", b"[autorun]\r\nopen=AUTO.EXE\r\n"),
            file("AUTO.EXE", &dos),
            file("SETUP.EXE", &pe),
        ],
    );
    fs::write(game.join("disc.iso"), image).unwrap();
    root
}

/// The profile `make-config --dry-run --offline` prints for the folder,
/// with `extra` options.
fn profile(root: &std::path::Path, extra: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .args(["make-config", "rust-dos"])
        .arg(root.join("Some Game (1998)"))
        .arg("--config-dir")
        .arg(root.join("config"))
        .args(["--offline", "--dry-run"])
        .args(extra)
        .output()
        .unwrap();
    assert!(output.status.success(), "{extra:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// `--installer` naming the disc's Windows setup gives the profile the
/// built-in Windows, as the setup found on the disc does. Before, a given
/// installer was never read, so the profile had no Windows settings and
/// the setup ran as a DOS program.
#[test]
fn a_windows_setup_given_on_the_disc_gets_windows_settings() {
    let root = game_folder("installer");
    let cases: [(&[&str], bool); 4] = [
        // The menu program AUTORUN.INF opens: DOS.
        (&[], false),
        (&["--installer", r"D:\SETUP.EXE"], true),
        // In any case, as the profile's lines take it.
        (&["--installer", r"d:\setup.exe"], true),
        (&["--installer", r"D:\AUTO.EXE"], false),
    ];
    for (extra, windows) in cases {
        let text = profile(&root, extra);
        assert_eq!(text.contains("builtin_windows=true"), windows, "{extra:?}:\n{text}");
        assert_eq!(
            text.contains("windows_version=98se"),
            windows,
            "{extra:?}:\n{text}"
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn replacing_a_generated_installer_does_not_launch_the_old_one_as_the_game() {
    let root = game_folder("reselect");
    let output = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .args(["make-config", "rust-dos"])
        .arg(root.join("Some Game (1998)"))
        .arg("--config-dir")
        .arg(root.join("config"))
        .arg("--offline")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = profile(&root, &["--installer", r"D:\SETUP.EXE"]);
    assert!(
        text.contains("builtin_windows=true") && text.contains("SETUP.EXE"),
        "{text}"
    );
    assert!(!text.contains("AUTO.EXE") && !text.lines().any(|l| l == "[launch]"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

/// The lines that say `default` where the almanac named no machine make way
/// for the Windows machine once the disc's Windows setup is given.
#[test]
fn a_machine_that_nothing_named_makes_way_for_the_windows_one() {
    let root = game_folder("default-machine");
    let output = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .args(["make-config", "rust-dos"])
        .arg(root.join("Some Game (1998)"))
        .arg("--config-dir")
        .arg(root.join("config"))
        .arg("--offline")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let path = root.join("config/games/some-game.conf");
    let mut saved = fs::read_to_string(&path).unwrap();
    let at = saved.find("[drives]").unwrap();
    saved.insert_str(at, "[emulator]\nmachine=default\ncpu=default\nmemsize=default\n\n");
    fs::write(&path, saved).unwrap();
    let text = profile(&root, &["--installer", r"D:\SETUP.EXE"]);
    assert!(text.contains("cpu=pentium_ii") && !text.contains("=default"), "{text}");
    // Without it they stay.
    let text = profile(&root, &["--force"]);
    assert!(text.contains("machine=default") && text.contains("cpu=default"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn remaking_a_profile_keeps_the_chosen_installer_and_detects_its_platform() {
    let root = game_folder("keep-installer");
    let output = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .args(["make-config", "rust-dos"])
        .arg(root.join("Some Game (1998)"))
        .arg("--config-dir")
        .arg(root.join("config"))
        .args(["--offline", "--installer", r"D:\SETUP.EXE"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let path = root.join("config/games/some-game.conf");
    let mut saved = fs::read_to_string(&path).unwrap();
    // Require detection from the saved choice, without an old emulator
    // section to supply the Windows settings.
    let start = saved.find("[emulator]").unwrap();
    let end = saved.find("[drives]").unwrap();
    saved.replace_range(start..end, "");
    fs::write(&path, saved).unwrap();
    let text = profile(&root, &["--force"]);
    assert!(
        text.contains("builtin_windows=true") && text.contains("SETUP.EXE"),
        "{text}"
    );
    assert!(!text.contains("AUTO.EXE"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

/// `--game-program` completes a `[launch]` that lacks its `game=` line and
/// keeps its patches. It stops at what would lose a patch or make a
/// profile that rust-dos doesn't start with: a `patch=` line that doesn't
/// read, and a program without its extension, which no patch can wait for.
#[test]
fn a_program_given_for_a_broken_launch_keeps_its_patches() {
    let root = game_folder("keep-patches");
    let make = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rust-dos"))
            .args(["make-config", "rust-dos"])
            .arg(root.join("Some Game (1998)"))
            .arg("--config-dir")
            .arg(root.join("config"))
            .arg("--offline")
            .args(extra)
            .output()
            .unwrap()
    };
    let output = make(&["--game-program", r"C:\GAME\GAME.EXE"]);
    assert!(output.status.success(), "{output:?}");
    let path = root.join("config/games/some-game.conf");
    let saved = fs::read_to_string(&path).unwrap();
    let with = |patch: &str| {
        let broken = saved.replace(r"game=C:\GAME\GAME.EXE", &format!("patch={patch}"));
        assert_ne!(broken, saved);
        fs::write(&path, broken).unwrap();
    };
    with(r"D:\PATCH.EXE /S");
    let text = profile(&root, &["--force", "--game-program", r"C:\GAME\GAME.EXE"]);
    let has = |line: &str| text.lines().any(|l| l == line);
    assert!(has(r"game=C:\GAME\GAME.EXE") && has(r"patch=D:\PATCH.EXE /S"), "{text}");
    let refused = |program: &str, why: &str| {
        let output = make(&["--dry-run", "--force", "--game-program", program]);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success() && err.contains(why), "{output:?}");
    };
    refused(r"C:\GAME\GAME", "needs its extension");
    with(r"D:\PATCH");
    refused(r"C:\GAME\GAME.EXE", r"D:\PATCH");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_unreadable_image_is_reported_even_when_the_game_path_is_invalid() {
    let root = game_folder("unreadable");
    let game = root.join("Some Game (1998)");
    fs::write(game.join("disc.iso"), b"").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rust-dos"))
        .args(["make-config", "rust-dos"])
        .arg(game)
        .arg("--config-dir")
        .arg(root.join("config"))
        .args(["--offline", "--dry-run", "--game-program", "BAD.EXE"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{output:?}");
    assert!(err.contains("disc.iso") && err.contains("BAD.EXE"), "{err}");
    fs::remove_dir_all(root).unwrap();
}
