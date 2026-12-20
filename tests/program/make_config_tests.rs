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
