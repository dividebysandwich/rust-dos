//! `[launch]`'s patches (PATCHONCE): the commands a configuration makes,
//! run at the prompt with batch files in the place of the installer, the
//! patches and the game. Each adds a line to C:\RAN.TXT.

use rust_dos::boot::{Startup, StartupItem};
use rust_dos::cpu::Cpu;
use rust_dos::disk::{DiskController, MountOptions};
use rust_dos::diskimage::DiskImage;
use rust_dos::exec::{self, NoHook};
use std::fs;
use std::path::{Path, PathBuf};

const LIST: &str = "C:\\MY GAME\\RDPATCH.TXT";

/// The drives' folders: C:, empty, and D:, with the installer and the
/// patches. INSTALL.BAT leaves without the game when C:\CANCEL is there.
fn scratch(name: &str) -> PathBuf {
    let base = PathBuf::from("target/test_patch_once").join(name);
    let _ = fs::remove_dir_all(&base);
    for dir in ["c", "saves", "d/My Patches"] {
        fs::create_dir_all(base.join(dir)).unwrap();
    }
    let ran = |name: &str| format!("@ECHO {name} %1>>C:\\RAN.TXT\r\n");
    let install = format!(
        "{}IF EXIST C:\\CANCEL GOTO END\r\nC:\r\n\
         CD \"\\MY GAME\"\r\nCOPY D:\\GAME.BAT GAME.BAT\r\n:END\r\n",
        ran("INSTALL")
    );
    for (file, text) in [
        ("INSTALL.BAT", install),
        ("GAME.BAT", ran("GAME")),
        ("P1.BAT", ran("P1")),
        // It finds what is beside it.
        ("My Patches/P 2.BAT", format!("{}@TYPE P2.TXT>>C:\\RAN.TXT\r\n", ran("P2"))),
        ("My Patches/P2.TXT", "own folder\r\n".to_string()),
        ("P3.BAT", ran("P3")),
    ] {
        fs::write(base.join("d").join(file), text).unwrap();
    }
    base
}

const PATCHES: &str = "patch=D:\\P1.BAT\npatch=D:\\My Patches\\P 2.bat /S\n";

/// The commands of a [launch] with the lines `patches`.
fn commands(patches: &str) -> Vec<String> {
    let text = format!(
        "[launch]\ngame=C:\\My Game\\GAME.BAT\ninstaller=D:\\INSTALL.BAT\n\
         installer_args=/Q\nargs=/G\n{patches}"
    );
    let config = rust_dos::config::parse(&text, Path::new("/"), None);
    assert!(config.warnings.is_empty() && config.errors.is_empty(), "{:?}", config.errors);
    config.autoexec
}

fn machine(base: &Path) -> Box<Cpu> {
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.mount_drive(3, &base.join("d"), MountOptions::default(), false).unwrap();
    cpu.start_dos();
    settle(&mut cpu);
    cpu
}

fn settle(cpu: &mut Cpu) {
    for _ in 0..20_000 {
        if !cpu.batch.is_active() && cpu.pending_command.is_none() && cpu.shell_idle() {
            return;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 1000);
        exec::run_batch(cpu, &mut NoHook, false);
    }
    panic!("the commands don't end");
}

fn read(disk: &mut DiskController, path: &str) -> Option<String> {
    let data = disk.long_name_call(|disk| {
        disk.is_file(path).then(|| disk.file_data(path)?.read().ok().map(|data| data.to_vec()))?
    })?;
    Some(String::from_utf8(data).unwrap())
}

/// Start the game with the lines `patches`, and return what ran.
fn start(cpu: &mut Cpu, patches: &str) -> Vec<String> {
    let _ = cpu.bus.disk.delete_file("C:\\RAN.TXT");
    cpu.queue_batch_lines(commands(patches));
    settle(cpu);
    let ran = read(&mut cpu.bus.disk, "C:\\RAN.TXT").unwrap_or_default();
    ran.lines().map(|line| line.trim_end().to_string()).collect()
}

fn screen(cpu: &Cpu) -> String {
    let rows = cpu.bus.vga.vram_text.chunks(160).take(25);
    // Without the rows' ends, where a long line wraps.
    rows.flat_map(|row| row.iter().step_by(2).map(|&b| if b == 0 { ' ' } else { b as char }))
        .collect()
}

const FIRST: [&str; 5] = ["INSTALL /Q", "P1", "P2 /S", "own folder", "GAME /G"];

/// Everything that happens to a game with patches, on the drive C: of
/// `cpu`.
fn plays_through(cpu: &mut Cpu, drive: &str) {
    cpu.bus.disk.long_name_call(|disk| disk.create_directory("C:\\MY GAME")).unwrap();
    // The installer is cancelled: no patch runs, and nothing is noted.
    cpu.bus.disk.write_whole_file("C:\\CANCEL", b"", None).unwrap();
    assert_eq!(start(cpu, PATCHES), ["INSTALL /Q"], "{drive}");
    assert_eq!(read(&mut cpu.bus.disk, LIST), None, "{drive}");
    cpu.bus.disk.delete_file("C:\\CANCEL").unwrap();
    // Installed, patched in the lines' order, and played.
    assert_eq!(start(cpu, PATCHES), FIRST, "{drive}");
    let list = read(&mut cpu.bus.disk, LIST).expect(drive);
    assert!(list.starts_with("rust-dos wrote this file."), "{drive}: {list}");
    assert!(
        list.ends_with(
            "\r\n\r\nGAME.BAT: D:\\P1.BAT\r\nGAME.BAT: \"D:\\MY PATCHES\\P 2.BAT\" /S\r\n"
        ),
        "{drive}: {list}"
    );
    // Then only played.
    assert_eq!(start(cpu, PATCHES), ["GAME /G"], "{drive}");
    // A patch added later runs at the next start, alone.
    let more = format!("patch=D:\\P3.BAT\n{PATCHES}");
    assert_eq!(start(cpu, &more), ["P3", "GAME /G"], "{drive}");
    assert_eq!(start(cpu, &more), ["GAME /G"], "{drive}");
    // One whose line the player deletes from the list runs again.
    let list = read(&mut cpu.bus.disk, LIST).unwrap().replace("GAME.BAT: D:\\P1.BAT\r\n", "");
    cpu.bus
        .disk
        .long_name_call(|disk| disk.write_whole_file(LIST, list.as_bytes(), None))
        .unwrap();
    assert_eq!(start(cpu, &more), ["P1", "GAME /G"], "{drive}");
    // Uninstalled, with the list left behind, and installed again.
    let game = "C:\\MY GAME\\GAME.BAT";
    cpu.bus.disk.long_name_call(|disk| disk.delete_file(game)).unwrap();
    assert_eq!(start(cpu, PATCHES), FIRST, "{drive}");
}

#[test]
fn patches_run_once_on_a_folder() {
    let base = scratch("folder");
    let mut cpu = machine(&base);
    plays_through(&mut cpu, "folder");
    // Another session finds the list too.
    let mut cpu = machine(&base);
    assert_eq!(start(&mut cpu, PATCHES), ["GAME /G"]);
}

#[test]
fn patches_run_once_on_an_overlay() {
    let base = scratch("overlay");
    let mut cpu = machine(&base);
    let opts = MountOptions { overlay: Some(base.join("saves")), ..Default::default() };
    cpu.bus.mount_drive(2, &base.join("c"), opts, true).unwrap();
    plays_through(&mut cpu, "overlay");
    assert_eq!(fs::read_dir(base.join("c")).unwrap().count(), 0, "the folder stays as it was");
}

#[test]
fn patches_run_once_on_a_disk_image() {
    let base = scratch("image");
    let image = DiskImage::blank_hard_disk("patches.img", 8 << 20, None).unwrap();
    let mut cpu = machine(&base);
    cpu.bus.mount_disk_image(2, image, MountOptions::default()).unwrap();
    plays_through(&mut cpu, "image");
}

/// A patch whose file is gone is told of and not noted, and the game
/// starts all the same. The patch runs once the file is there.
#[test]
fn a_missing_patch_leaves_the_game_to_start() {
    let base = scratch("missing");
    fs::create_dir(base.join("c/My Game")).unwrap();
    let mut cpu = machine(&base);
    let patches = "patch=E:\\GONE.EXE\npatch=D:\\LATER.BAT\npatch=D:\\P1.BAT\n";
    assert_eq!(start(&mut cpu, patches), ["INSTALL /Q", "P1", "GAME /G"]);
    let shown = screen(&cpu);
    for path in ["E:\\GONE.EXE", "D:\\LATER.BAT"] {
        assert!(shown.contains(&format!("{path} isn't there")), "{shown}");
    }
    fs::write(base.join("d/LATER.BAT"), "@ECHO LATER>>C:\\RAN.TXT\r\n").unwrap();
    assert_eq!(start(&mut cpu, patches), ["LATER", "GAME /G"]);
}

/// Two programs in one folder, each started by a configuration of its own
/// with the same patches: these run once, and a start of the program that
/// isn't there yet doesn't make them run again.
#[test]
fn programs_in_one_folder_share_their_patches() {
    let base = scratch("shared");
    fs::create_dir(base.join("c/My Game")).unwrap();
    let mut cpu = machine(&base);
    assert_eq!(start(&mut cpu, PATCHES), FIRST);
    let other = "game=C:\\My Game\\OTHER.BAT\ninstaller=\ninstaller_args=\n";
    let other = format!("{other}{PATCHES}");
    assert_eq!(start(&mut cpu, &other), Vec::<String>::new());
    assert_eq!(start(&mut cpu, PATCHES), ["GAME /G"]);
    let program = b"@ECHO OTHER %1>>C:\\RAN.TXT\r\n";
    cpu.bus
        .disk
        .long_name_call(|disk| disk.write_whole_file("C:\\MY GAME\\OTHER.BAT", program, None))
        .unwrap();
    assert_eq!(start(&mut cpu, &other), ["OTHER /G"]);
}

/// Two lines that differ in the case of their arguments are two patches,
/// as the program they start may tell them apart.
#[test]
fn arguments_in_another_case_are_another_patch() {
    let base = scratch("case");
    fs::create_dir(base.join("c/My Game")).unwrap();
    let mut cpu = machine(&base);
    let patches = "patch=D:\\P1.BAT -a\npatch=D:\\P1.BAT -A\n";
    assert_eq!(start(&mut cpu, patches), ["INSTALL /Q", "P1 -a", "P1 -A", "GAME /G"]);
    assert_eq!(start(&mut cpu, patches), ["GAME /G"]);
}

/// A patch that can't be loaded, here one with a header that is longer
/// than its file, is told of and not noted: a good copy in its place runs.
#[test]
fn a_patch_that_cannot_be_loaded_runs_later() {
    let base = scratch("unloadable");
    fs::create_dir(base.join("c/My Game")).unwrap();
    let mut bad = [0u8; 0x40];
    bad[..2].copy_from_slice(b"MZ");
    bad[8..10].copy_from_slice(&[0xFF, 0xFF]);
    fs::write(base.join("d/BAD.EXE"), bad).unwrap();
    let mut cpu = machine(&base);
    let patches = "patch=D:\\BAD.EXE\npatch=D:\\P1.BAT\n";
    assert_eq!(start(&mut cpu, patches), ["INSTALL /Q", "P1", "GAME /G"]);
    let shown = screen(&cpu);
    assert!(shown.contains("D:\\BAD.EXE can't be started"), "{shown}");
    let list = read(&mut cpu.bus.disk, LIST).unwrap();
    assert!(!list.contains("BAD.EXE") && list.contains("P1.BAT"), "{list}");
}

/// A disk too full for a longer list keeps the one it had, so that the
/// patches in it don't run again.
#[test]
fn a_full_disk_keeps_its_list() {
    let base = scratch("full");
    let image = DiskImage::blank_hard_disk("full.img", 8 << 20, None).unwrap();
    let mut cpu = machine(&base);
    cpu.bus.mount_disk_image(2, image, MountOptions::default()).unwrap();
    cpu.bus.disk.long_name_call(|disk| disk.create_directory("C:\\MY GAME")).unwrap();
    let first = "patch=D:\\P1.BAT\n";
    assert_eq!(start(&mut cpu, first), ["INSTALL /Q", "P1", "GAME /G"]);
    let (sectors, free, bytes, _) = cpu.bus.disk.get_disk_free_space32(3).unwrap();
    let cluster = (sectors * bytes) as usize;
    let rest = vec![0; free as usize * cluster];
    cpu.bus.disk.write_whole_file("C:\\FULL.DAT", &rest, None).unwrap();
    // The new list takes more clusters than the old one and RAN.TXT had.
    let more = format!("{first}patch=D:\\P3.BAT {}\n", "x".repeat(4 * cluster));
    assert_eq!(start(&mut cpu, &more), ["GAME /G"]);
    assert_eq!(start(&mut cpu, first), ["GAME /G"]);
}

/// A file of the game's by the list's name stays as it is.
#[test]
fn a_file_of_the_games_isnt_written() {
    let base = scratch("other");
    let mut cpu = machine(&base);
    fs::create_dir_all(base.join("c/My Game")).unwrap();
    let file = base.join("c/My Game/RDPATCH.TXT");
    fs::write(&file, "level data").unwrap();
    assert_eq!(start(&mut cpu, PATCHES), ["INSTALL /Q", "GAME /G"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "level data");
    assert!(screen(&cpu).contains("isn't rust-dos's list of patches"), "{}", screen(&cpu));
}

/// A patch that restarts the machine isn't run again by the commands that
/// the restart runs, and the patches after it run then.
#[test]
fn a_patch_that_restarts_the_machine_runs_once() {
    let base = scratch("restart");
    fs::create_dir(base.join("c/My Game")).unwrap();
    // OUT 64h, FEh: the keyboard controller resets the CPU.
    fs::write(base.join("d/RESET.COM"), [0xB0, 0xFE, 0xE6, 0x64, 0xCD, 0x20]).unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.mount_drive(3, &base.join("d"), MountOptions::default(), false).unwrap();
    let patches = "patch=D:\\P1.BAT\npatch=D:\\RESET.COM\npatch=D:\\P3.BAT\n";
    cpu.startup = Startup {
        commands: vec![StartupItem::Lines(commands(patches))],
        ..Default::default()
    };
    cpu.start_dos();
    settle(&mut cpu);
    let ran = read(&mut cpu.bus.disk, "C:\\RAN.TXT").unwrap();
    let ran: Vec<&str> = ran.lines().map(str::trim_end).collect();
    assert_eq!(ran, ["INSTALL /Q", "P1", "P3", "GAME /G"]);
}
