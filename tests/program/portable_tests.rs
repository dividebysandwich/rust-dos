//! A launcher with its own configuration and a separate data folder.

use std::fs;
use std::process::Command;

#[test]
fn shared_library_survives_a_move() {
    let root = std::env::temp_dir().join(format!("portable-library-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let first = root.join("first");
    let second = root.join("different location");
    let exe = format!("player/rust-dos{}", std::env::consts::EXE_SUFFIX);
    for folder in ["player", "launchers", "content/Game Files"] {
        fs::create_dir_all(first.join(folder)).unwrap();
    }
    fs::copy(env!("CARGO_BIN_EXE_rust-dos"), first.join(&exe)).unwrap();
    fs::write(
        first.join("player/portable.ini"),
        "[portable]\ndata_dir=../data\ncollection_root=..\n",
    )
    .unwrap();
    fs::write(first.join("launchers/start.conf"), "[emulator]\nscale=2\n").unwrap();
    let generate = |tree: &std::path::Path| {
        Command::new(tree.join(&exe))
            .current_dir(tree.join("launchers"))
            .args([
                "-c",
                "start.conf",
                "make-config",
                "rust-dos",
                "../content/Game Files",
                "--game-program",
                r"C:\PLAY.EXE",
                "--offline",
            ])
            .output()
            .unwrap()
    };
    let result = generate(&first);
    assert!(result.status.success(), "{result:?}");
    assert_eq!(fs::read_dir(first.join("launchers")).unwrap().count(), 1);
    fs::rename(&first, &second).unwrap();
    let games = second.join("data/games");
    let profile = fs::read_dir(&games)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = fs::read_to_string(&profile).unwrap();
    let parsed = rust_dos::config::parse(&text, &games, None);
    assert_eq!(
        parsed.drive(2).unwrap().path,
        second.join("content/Game Files/installed")
    );
    // The generator must find the same profile and ask for --force.
    let again = generate(&second);
    assert!(
        String::from_utf8_lossy(&again.stderr).contains("--force"),
        "{again:?}"
    );
    assert_eq!(fs::read_dir(games).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}
