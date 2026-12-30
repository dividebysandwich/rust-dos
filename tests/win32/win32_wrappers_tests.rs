//! Known wrappers beside a game (`rust_dos::wrappers`): the built-in
//! Windows gives a program its own DLL in place of one, or none where the
//! machine has none, and makes the music files of one a CD. The wrapper
//! here is a small DLL of the tests', put on the list for them.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::disk::{DriveKind, MountOptions};
use rust_dos::exec::{NoHook, StopReason, run_batch, run_program};
use rust_dos::wrappers::Wrapper;
use rust_dos_pe::{self as pe, Builder, Imp};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const PROGRAM: u32 = 0x40_0000;

/// The program's exit codes: no DLL, one without the export `Marker` (the
/// built-in Windows' own) and the one beside it.
const NONE: u8 = 1;
const BUILT_IN: u8 = 2;
const BESIDE: u8 = 3;

/// A DLL called `name` that exports `Marker`.
fn library(name: &str) -> Vec<u8> {
    let mut b = Builder::dll(0x1000_0000, name);
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let rva = b.section(".text", &[0xC3], flags);
    b.export(Some("Marker"), 1, rva);
    b.build()
}

/// A program that loads the DLL `load` and ends with one of the codes.
fn program(load: &str) -> Vec<u8> {
    let mut b = Builder::exe(PROGRAM);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let names = ["LoadLibraryA", "GetProcAddress", "ExitProcess"];
    let iat = b
        .imports(&[("KERNEL32.dll", &names.map(Imp::Name))])
        .concat();
    let text = format!("Marker\0{load}\0");
    let data = b.section(
        ".data",
        text.as_bytes(),
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ,
    );
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut code = || -> Result<(), IcedError> {
        let mut end = a.create_label();
        a.mov(esi, u32::from(NONE))?;
        a.push((PROGRAM + data + 7) as i32)?;
        a.call(dword_ptr(u64::from(iat[0])))?;
        a.test(eax, eax)?;
        a.jz(end)?;
        a.mov(esi, u32::from(BUILT_IN))?;
        a.push((PROGRAM + data) as i32)?;
        a.push(eax)?;
        a.call(dword_ptr(u64::from(iat[1])))?;
        a.test(eax, eax)?;
        a.jz(end)?;
        a.mov(esi, u32::from(BESIDE))?;
        a.set_label(&mut end)?;
        a.push(esi)?;
        a.call(dword_ptr(u64::from(iat[2])))
    };
    code().unwrap();
    let code = a.assemble(u64::from(PROGRAM + rva)).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    b.section(".text", &code, flags);
    b.entry(rva);
    b.build()
}

/// `file` as an entry of the list.
fn entry(name: &'static str, file: &[u8], music: bool) -> Wrapper {
    let hash = Sha256::digest(file);
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    Wrapper {
        name,
        size: file.len() as u64,
        sha256: hash.leak(),
        what: "a wrapper of the tests",
        music,
    }
}

/// The folder of the test `test`, empty.
fn folder(test: &str) -> PathBuf {
    let dir = PathBuf::from("target/test_win32").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("GAME")).unwrap();
    dir
}

/// A machine with `dir` as C: that knows the wrappers `list`, and the
/// lines it logs about them.
fn machine(dir: &Path, list: &[Wrapper]) -> (Box<Cpu>, Arc<Mutex<Vec<String>>>) {
    let mut cpu = Cpu::new(dir.to_path_buf());
    cpu.bus.win32.enabled = true;
    cpu.bus.wrappers = list.to_vec().leak();
    cpu.host_console = Some(HostConsole::default());
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        if line.contains("[wrapper]") {
            sink.lock().unwrap().push(line.to_string());
        }
    }));
    cpu.load_shell();
    (cpu, lines)
}

/// Run the program at `path` to its end: its exit code.
fn run(cpu: &mut Cpu, path: &str) -> u8 {
    assert!(cpu.load_executable(path, None));
    let ended = (0..200).any(|_| {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded
    });
    assert!(ended, "{path} didn't end");
    crate::assert_ended_by_itself(cpu);
    cpu.errorlevel
}

/// What a program gets that loads `load` with the DLL `name` beside it,
/// on the list or not, and with the setting at `bypass`; and the log.
fn loaded(
    test: &str,
    name: &'static str,
    load: &str,
    listed: bool,
    bypass: bool,
) -> (u8, Vec<String>) {
    let dir = folder(test);
    let dll = library(name);
    fs::write(dir.join("GAME").join(name), &dll).unwrap();
    fs::write(dir.join("GAME/T.EXE"), program(load)).unwrap();
    // Another file of the name on the list stands for an unknown one.
    let known = if listed { dll } else { library("OTHER.DLL") };
    let (mut cpu, lines) = machine(&dir, &[entry(name, &known, false)]);
    cpu.bus.bypass_wrappers = bypass;
    let code = run(&mut cpu, "C:\\GAME\\T.EXE");
    let lines = lines.lock().unwrap().clone();
    (code, lines)
}

/// Without the list a program that names its folder gets the wrapper.
#[test]
fn a_known_wrapper_loaded_by_its_path_is_the_built_in_dll() {
    let path = "C:\\GAME\\DDRAW.DLL";
    let (code, lines) = loaded("wrapper_path", "DDRAW.DLL", path, true, true);
    assert_eq!(code, BUILT_IN);
    assert!(lines.iter().any(|l| l.contains(path)), "{lines:?}");
    for (test, listed, bypass) in [
        ("wrapper_path_unknown", false, true),
        ("wrapper_path_off", true, false),
    ] {
        let (code, lines) = loaded(test, "DDRAW.DLL", path, listed, bypass);
        assert_eq!((code, lines.len()), (BESIDE, 0), "{test}");
    }
}

/// A relative path is looked for beside the program too. The program's
/// current folder is C:\ here, where there is no such file. Windows 98
/// loads a file so whose name isn't one of its own DLLs'
/// (fixtures/probe-loadlibrary-relative); a DDRAW.DLL wasn't probed. A
/// known wrapper gives way on purpose.
#[test]
fn a_known_wrapper_in_a_folder_beside_the_program_is_the_built_in_dll() {
    let dir = folder("wrapper_relative");
    let dll = library("DDRAW.DLL");
    fs::create_dir_all(dir.join("GAME/BIN")).unwrap();
    fs::write(dir.join("GAME/BIN/DDRAW.DLL"), &dll).unwrap();
    fs::write(dir.join("GAME/T.EXE"), program("BIN\\DDRAW.DLL")).unwrap();
    let (mut cpu, _) = machine(&dir, &[entry("DDRAW.DLL", &dll, false)]);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
}

/// The machine has no 3dfx card, so the game must not find a Glide DLL.
#[test]
fn a_glide_wrapper_is_no_dll_without_a_3dfx_card() {
    let name = "GLIDE2X.DLL";
    let (code, lines) = loaded("wrapper_glide", name, name, true, true);
    assert_eq!(code, NONE);
    // The log doesn't promise a DLL that isn't there.
    let says = |l: &String| l.contains("has no GLIDE2X.DLL");
    assert!(lines.iter().any(says), "{lines:?}");
    let (code, _) = loaded("wrapper_glide_unknown", name, name, false, true);
    assert_eq!(code, BESIDE);
}

/// The path names the wrapper: another file of its name, in the Windows
/// directory, isn't what the game asked for.
#[test]
fn a_path_to_a_wrapper_gives_no_other_file() {
    let name = "GLIDE2X.DLL";
    let dir = folder("wrapper_path_other");
    let dll = library(name);
    fs::create_dir_all(dir.join("GAME")).unwrap();
    fs::create_dir_all(dir.join("WINDOWS")).unwrap();
    fs::write(dir.join("GAME").join(name), &dll).unwrap();
    // Other bytes, so not a listed file.
    let mut other = dll.clone();
    other.push(0);
    fs::write(dir.join("WINDOWS").join(name), other).unwrap();
    fs::write(dir.join("GAME/T.EXE"), program("C:\\GAME\\GLIDE2X.DLL")).unwrap();
    let (mut cpu, _) = machine(&dir, &[entry(name, &dll, false)]);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), NONE);
}

/// A second of silence as CD audio.
fn wave() -> Vec<u8> {
    let data = 44_100u32 * 4;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    file.extend(44_100u32.to_le_bytes());
    file.extend(data.to_le_bytes());
    file.extend(b"\x04\0\x10\0data");
    file.extend(data.to_le_bytes());
    file.resize(file.len() + data as usize, 0);
    file
}

/// Two games in folders of their own, each with the music wrapper, one of
/// them where GOG's download keeps it, and a track with another number.
fn two_games(test: &str) -> (PathBuf, Vec<Wrapper>) {
    let dir = folder(test);
    let dll = library("WINMM.DLL");
    let support = dir.join("GAME2/gog-support/7/add");
    fs::create_dir_all(&support).unwrap();
    for (game, wrapper, track) in [
        ("GAME", dir.join("GAME/winmm.dll"), "Track02.wav"),
        ("GAME2", support.join("winmm.dll"), "Track03.wav"),
    ] {
        fs::write(wrapper, &dll).unwrap();
        fs::write(dir.join(game).join("T.EXE"), program("WINMM.DLL")).unwrap();
        fs::create_dir_all(dir.join(game).join("Music")).unwrap();
        fs::write(dir.join(game).join("Music").join(track), wave()).unwrap();
    }
    let list = vec![entry("WINMM.DLL", &dll, true)];
    (dir, list)
}

/// The CD drives, each with the number of its disc's last track.
fn discs(cpu: &Cpu) -> Vec<(u8, u8)> {
    let disk = &cpu.bus.disk;
    let drives = disk.drives_of_kind(DriveKind::CdRom).into_iter();
    drives
        .map(|d| (d, disk.cd_image(d).unwrap().tracks().last().unwrap().number))
        .collect()
}

#[test]
fn a_games_music_files_are_its_cd() {
    let (dir, list) = two_games("wrapper_music");
    let (mut cpu, _) = machine(&dir, &list);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(3, 2)]);
    // The next game's takes its place.
    assert_eq!(run(&mut cpu, "C:\\GAME2\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(3, 3)]);
}

/// The built-in Windows opens the first CD drive: the music CD can't stay
/// before the disc that the player mounted since.
#[test]
fn a_cd_mounted_later_takes_the_music_cds_place() {
    let (dir, list) = two_games("wrapper_music_later");
    let (mut cpu, _) = machine(&dir, &list);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(3, 2)]);
    let cd = MountOptions {
        kind: DriveKind::CdRom,
        ..Default::default()
    };
    let own = dir.join("GAME2/Music");
    cpu.bus.mount_drive(4, &own, cd, false).unwrap();
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(4, 3)]);
}

/// The next program from another folder would find the last game's music
/// in the first CD drive, in place of its own disc.
#[test]
fn the_music_cd_goes_when_the_prompt_starts_another_program() {
    let (dir, list) = two_games("wrapper_music_goes");
    fs::create_dir_all(dir.join("OTHER")).unwrap();
    fs::write(dir.join("OTHER/T.EXE"), program("WINMM.DLL")).unwrap();
    let (mut cpu, _) = machine(&dir, &list);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(3, 2)]);
    assert!(run_program(&mut cpu, "C:\\OTHER\\T.EXE", "", false));
    assert!(discs(&cpu).is_empty());
}

/// The player mounts a disc in the letter that the last game's music has,
/// as before that game, and it is theirs from then on: the next game
/// doesn't take it out.
#[test]
fn a_mount_takes_the_letter_of_the_music_cd() {
    let (dir, list) = two_games("wrapper_music_letter");
    let (mut cpu, _) = machine(&dir, &list);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(cpu.bus.music_drive(), Some(3));
    let cd = MountOptions {
        kind: DriveKind::CdRom,
        ..Default::default()
    };
    let own = dir.join("GAME2/Music");
    cpu.bus.mount_drive(3, &own, cd, false).unwrap();
    assert_eq!(cpu.bus.music_drive(), None);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(3, 3)]);
}

/// Moved or put back by REMOUNT, the music CD would count as the player's:
/// the settings would keep it, and the next game would get no music.
#[test]
fn a_music_cd_that_remount_moves_is_still_the_games() {
    let (dir, list) = two_games("wrapper_music_remount");
    let (mut cpu, _) = machine(&dir, &list);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    // A CD can't be a floppy drive.
    assert!(cpu.bus.remount_drive(3, 0).is_err());
    assert_eq!(cpu.bus.music_drive(), Some(3));
    cpu.bus.remount_drive(3, 4).unwrap();
    assert_eq!(cpu.bus.music_drive(), Some(4));
    assert_eq!(run(&mut cpu, "C:\\GAME2\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(3, 3)]);
}

/// Another run that loads a state has the game's disc from it, which gives
/// way to the next game's as in the run that saved it.
#[test]
fn a_music_cd_from_a_state_is_still_the_games() {
    let (dir, list) = two_games("wrapper_music_state");
    let (mut cpu, _) = machine(&dir, &list);
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    let state = rust_dos::savestate::machine::save(&cpu);
    let (mut other, _) = machine(&dir, &list);
    rust_dos::savestate::machine::load(&mut other, &state).unwrap();
    assert_eq!(
        (discs(&other), other.bus.music_drive()),
        (vec![(3, 2)], Some(3))
    );
    assert_eq!(run(&mut other, "C:\\GAME2\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&other), [(3, 3)]);
}

/// A player's disc stays the one that the game finds.
#[test]
fn a_mounted_cd_stays_the_games_cd() {
    let (dir, list) = two_games("wrapper_music_cd");
    let own = dir.join("GAME2/Music");
    let (mut cpu, _) = machine(&dir, &list);
    let cd = MountOptions {
        kind: DriveKind::CdRom,
        ..Default::default()
    };
    cpu.bus.mount_drive(4, &own, cd, false).unwrap();
    assert_eq!(run(&mut cpu, "C:\\GAME\\T.EXE"), BUILT_IN);
    assert_eq!(discs(&cpu), [(4, 3)]);
}
