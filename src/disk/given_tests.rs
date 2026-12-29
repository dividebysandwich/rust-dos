//! What a batch file or a program reaches of the host, through the commands
//! and the files that lie beside an image (host_guard.rs).

use super::tests::{PSP, cdrom, scratch};
use super::*;
use crate::beside::Opening;
use crate::bus::NextDisc;
use crate::cpu::Cpu;
use crate::host_guard::{Access, Actor, HostGuard};
use crate::hostfs::tests::{link_file, link_folder};
use crate::savestate::machine::{load, save};
use crate::savestate::owners::as_another_session;
use std::fs;

/// Run `line` as one of a batch file.
fn guest(cpu: &mut Cpu, line: &str) {
    cpu.actor = Actor::Guest;
    crate::exec::run_command_line(cpu, line);
}

/// A machine with `c` of `base` as its C:, mounted with `opts`.
fn machine(base: &Path, opts: MountOptions) -> Box<Cpu> {
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    cpu.bus
        .mount_drive(DRIVE_C, &base.join("c"), opts, true)
        .unwrap();
    cpu.bus.disk.forget_unmounted();
    cpu
}

fn overlaid(dir: PathBuf) -> MountOptions {
    MountOptions {
        overlay: Some(dir),
        ..MountOptions::default()
    }
}

/// A small hard disk image at `path`, with a file system.
fn hard_disk(path: &Path) {
    let disk = DiskImage::blank_hard_disk("hd.img", 8 << 20, None).unwrap();
    disk.copy_to(path).unwrap();
}

/// Make `name` on a drive, and whether it could be.
fn makes(cpu: &mut Cpu, name: &str) -> bool {
    match cpu.bus.disk.create_file(name, PSP) {
        Ok(file) => cpu.bus.disk.close_file(file),
        Err(_) => false,
    }
}

fn files_in(dir: &Path) -> Vec<String> {
    let names = fs::read_dir(dir).unwrap().flatten();
    names
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// A drive with its changes kept apart has a view of its own that rust-dos
/// names `layerN:/`. No typed path names one, and nothing is above it.
#[test]
fn a_typed_path_names_no_drives_own_view() {
    let base = scratch("typed_view");
    for folder in ["c/SUB", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("outside/x.img"), vec![0; 368_640]).unwrap();
    let mut cpu = machine(&base, overlaid(base.join("up")));
    let view = cpu
        .bus
        .disk
        .host_root(DRIVE_C)
        .unwrap()
        .display()
        .to_string();
    let view = view.trim_end_matches(['/', '\\']);
    guest(&mut cpu, &format!("MOUNT E {view}/../outside"));
    guest(&mut cpu, &format!("MOUNT F {view}/SUB"));
    guest(
        &mut cpu,
        &format!("MOUNT G C:\\SUB -overlay {view}/../outside/changes"),
    );
    guest(&mut cpu, &format!("MOUNT B {view}/../outside/x.img"));
    let mounted: Vec<u8> = [1, 4, 5, 6]
        .into_iter()
        .filter(|&d| cpu.bus.disk.is_mounted(d))
        .collect();
    assert_eq!(mounted, [0u8; 0]);
    let image = format!("{view}/../outside/new.img -t fd_160kb");
    guest(&mut cpu, &format!("MAKEIMG {image}"));
    crate::makeimg_command::answer(&mut cpu, &image, b'y');
    assert_eq!(files_in(&base.join("outside")), ["x.img"]);
}

#[test]
fn nothing_is_above_a_drives_own_view() {
    let base = scratch("above_view");
    for folder in ["c", "up", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("outside/A.TXT"), "a").unwrap();
    let cpu = machine(&base, overlaid(base.join("up")));
    let view = cpu.bus.disk.host_root(DRIVE_C).unwrap().to_path_buf();
    assert!(!hostfs::exists(view.join("../outside/A.TXT")));
    assert!(hostfs::write(view.join("../outside/B.TXT"), "b").is_err());
    assert!(hostfs::write(view.join("B.TXT"), "b").is_ok());
    #[cfg(windows)]
    {
        let whole = std::path::absolute(base.join("outside/A.TXT")).unwrap();
        let whole = whole.display().to_string().replace('\\', "/");
        let named = PathBuf::from(format!("{}{whole}", view.display()));
        assert!(!hostfs::exists(named));
    }
    assert_eq!(files_in(&base.join("outside")), ["A.TXT"]);
}

/// The disk that an image has the changes to is the machine's to read, and
/// nothing else that its header names.
#[test]
fn an_image_gives_only_the_disk_it_is_over() {
    let base = scratch("vhd_names");
    // A folder that has the parent's name, elsewhere.
    for folder in ["c", "outside/base.vhd"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let disk = base.join("raw.img");
    hard_disk(&disk);
    let mut vhd = fs::read(&disk).unwrap();
    vhd.extend(crate::vhd::fixed_footer(vhd.len() as u64));
    fs::write(base.join("c/base.vhd"), &vhd).unwrap();
    let id = crate::vhd::image_id(&vhd[vhd.len() - 512..]);
    let over = |name: &str| crate::vhd::make_differencing(8 << 20, 1 << 20, id, name);
    let outside = std::path::absolute(base.join("outside")).unwrap();

    let named = outside.join("base.vhd");
    fs::write(base.join("c/one.vhd"), over(&named.display().to_string())).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    let options = MountOptions {
        kind: DriveKind::HardDisk,
        ..MountOptions::default()
    };
    cpu.bus
        .mount_drive(4, &base.join("c/one.vhd"), options.clone(), false)
        .unwrap();
    assert_eq!(cpu.bus.disk.guard.access(&named), None);

    // A program writes another disk's name into an image that is mounted.
    fs::write(outside.join("private.vhd"), &vhd).unwrap();
    fs::write(base.join("c/two.vhd"), over("base.vhd")).unwrap();
    cpu.bus
        .mount_drive(5, &base.join("c/two.vhd"), options, false)
        .unwrap();
    let private = outside.join("private.vhd");
    fs::write(base.join("c/two.vhd"), over(&private.display().to_string())).unwrap();
    guest(&mut cpu, "REMOUNT F G");
    assert_eq!(cpu.bus.disk.guard.access(&private), None);
    guest(&mut cpu, "COMMIT G");
    guest(&mut cpu, "COMMIT F");
    assert_eq!(cpu.bus.disk.guard.access(&private), None);
}

/// COMMIT in a batch file writes no image that the player has read-only or
/// with its changes kept apart, and still writes the player's own disk.
#[test]
fn a_batch_files_commit_writes_only_what_the_machine_may_write() {
    let base = scratch("guest_commit");
    for folder in ["c", "images"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    for name in ["ro.img", "kept.img", "own.img"] {
        hard_disk(&base.join("images").join(name));
    }
    let bytes = |name: &str| fs::read(base.join("images").join(name)).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    let hdd = || MountOptions {
        kind: DriveKind::HardDisk,
        ..MountOptions::default()
    };
    let read_only = MountOptions {
        read_only: true,
        ..hdd()
    };
    cpu.bus
        .mount_drive(3, &base.join("images"), read_only, false)
        .unwrap();
    let changes = base.join("c/X");
    guest(
        &mut cpu,
        &format!("MOUNT E D:\\RO.IMG -t hdd -overlay {}", changes.display()),
    );
    assert!(makes(&mut cpu, "E:\\NEW.TXT"));
    let before = bytes("ro.img");
    guest(&mut cpu, "COMMIT E");
    assert!(bytes("ro.img") == before, "an image on a read-only drive");

    let kept = MountOptions {
        overlay: Some(base.join("kept")),
        ..hdd()
    };
    cpu.bus
        .mount_drive(5, &base.join("images/kept.img"), kept, false)
        .unwrap();
    assert!(makes(&mut cpu, "F:\\NEW.TXT"));
    let before = bytes("kept.img");
    guest(&mut cpu, "COMMIT F");
    assert!(
        bytes("kept.img") == before,
        "an image with its changes kept apart"
    );

    cpu.bus
        .mount_drive(6, &base.join("images/own.img"), hdd(), false)
        .unwrap();
    assert!(makes(&mut cpu, "G:\\NEW.TXT"));
    let before = bytes("own.img");
    guest(&mut cpu, "COMMIT G");
    assert!(bytes("own.img") != before, "the player's own disk");
}

/// What lies beside an image can be a link: where it leads out of the
/// machine's folders, nothing is read or written there.
#[test]
fn a_link_beside_an_image_leads_nowhere_else() {
    let base = scratch("beside_links");
    for folder in ["c", "up", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    hard_disk(&base.join("c/GAME.IMG"));
    let link = |to: &str, name: &str| link_file(&base.join(to), &base.join(name));
    if !link("outside/new", "c/GAME.IMG.rdelta") {
        return;
    }
    let mut cpu = machine(&base, MountOptions::default());
    guest(&mut cpu, "IMGMOUNT E C:\\GAME.IMG -t hdd");
    makes(&mut cpu, "E:\\NEW.TXT");
    cpu.bus.disk.unmount(4).ok();
    assert_eq!(
        files_in(&base.join("outside")),
        [""; 0],
        "the changes to an image"
    );

    // The archive that one goes over, and the changes to one.
    let zip = |files: &[(&str, &[u8], bool)]| rust_dos_zip::tests::zip(files);
    let over = zip(&[("base.dosz.parent", b"", false), ("X.TXT", b"x", false)]);
    fs::write(base.join("c/X.DOSZ"), over).unwrap();
    fs::write(
        base.join("outside/base.dosz"),
        zip(&[("HIDDEN.TXT", b"h", false)]),
    )
    .unwrap();
    assert!(link("outside/base.dosz", "c/base.dosz"));
    guest(&mut cpu, "MOUNT E C:\\X.DOSZ");
    assert!(
        cpu.bus.disk.open_file("E:\\HIDDEN.TXT", 0, PSP).is_err(),
        "an archive's parent"
    );
    cpu.bus.disk.unmount(4).ok();
    fs::write(base.join("c/Y.ZIP"), zip(&[("Y.TXT", b"y", false)])).unwrap();
    assert!(link("outside/base.dosz", "c/Y.DOSC"));
    guest(&mut cpu, "MOUNT E C:\\Y.ZIP");
    assert!(
        cpu.bus.disk.open_file("E:\\HIDDEN.TXT", 0, PSP).is_err(),
        "an archive's changes"
    );
    cpu.bus.disk.unmount(4).ok();

    // The list of what was deleted.
    fs::create_dir_all(base.join("c/SUB")).unwrap();
    fs::write(base.join("c/SUB/A.TXT"), "a").unwrap();
    assert!(link("outside/list", "up/.rust-dos-deleted.partial"));
    let up = base.join("up");
    cpu.bus
        .mount_drive(4, &base.join("c/SUB"), overlaid(up), false)
        .unwrap();
    let _ = cpu.bus.disk.delete_file("E:\\A.TXT");
    assert_eq!(
        files_in(&base.join("outside")),
        ["base.dosz"],
        "the list of what was deleted"
    );
}

/// Writing to a link that leads nowhere yet would make what it names.
#[test]
fn a_link_that_leads_nowhere_is_no_place_to_write() {
    let base = scratch("nowhere_link");
    for folder in ["c", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    if !link_folder(&base.join("outside/none"), &base.join("c/LINK")) {
        return;
    }
    let guard = HostGuard::default();
    guard.mounted(DRIVE_C, &base.join("c"), &MountOptions::default(), &[]);
    assert!(guard.check_write(&base.join("c/NEW")).is_ok());
    assert!(guard.check_write(&base.join("c/LINK")).is_err());
    assert!(guard.check_write(&base.join("c/LINK/NEW")).is_err());
    if link_file(&base.join("outside/new.img"), &base.join("c/OUT.IMG")) {
        let mut cpu = machine(&base, MountOptions::default());
        let image = base.join("c/OUT.IMG").display().to_string();
        for args in [
            format!("{image} -t fd_160kb -force"),
            "OUT.IMG -d -t fd_160kb -force".to_string(),
        ] {
            guest(&mut cpu, &format!("MAKEIMG {args}"));
            crate::makeimg_command::answer(&mut cpu, &args, b'y');
            assert_eq!(files_in(&base.join("outside")), [""; 0], "{args}");
        }
    }
}

/// A folder that the player mounts again read-only isn't written through a
/// link to it that was seen before.
#[test]
fn a_link_loses_the_right_that_its_target_loses() {
    let base = scratch("narrowed_link");
    for folder in ["c", "music"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    if !link_folder(&base.join("music"), &base.join("c/MUSIC")) {
        return;
    }
    let mut cpu = machine(&base, MountOptions::default());
    let music = base.join("music");
    cpu.bus
        .mount_drive(12, &music, MountOptions::default(), false)
        .unwrap();
    assert!(makes(&mut cpu, "C:\\MUSIC\\A.TXT"));
    let read_only = MountOptions {
        read_only: true,
        ..MountOptions::default()
    };
    cpu.bus.mount_drive(12, &music, read_only, true).unwrap();
    assert!(!makes(&mut cpu, "C:\\MUSIC\\B.TXT"));
}

/// A disc that the front end adds to a drive's list is the machine's too.
#[test]
fn a_disc_added_to_a_list_is_given() {
    let base = scratch("added_disc");
    for folder in ["c", "one", "two"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    for name in ["one/A.ISO", "two/B.ISO"] {
        fs::write(base.join(name), &disc).unwrap();
    }
    let mut cpu = machine(&base, MountOptions::default());
    cpu.bus
        .mount_drive(3, &base.join("one/A.ISO"), cdrom(), false)
        .unwrap();
    cpu.bus.disk.add_image(3, &base.join("two/B.ISO")).unwrap();
    let access = |cpu: &Cpu| cpu.bus.disk.guard.access(&base.join("two/B.ISO"));
    assert_eq!(access(&cpu), Some(Access::Read));
    cpu.bus.disk.remove_image(3, 1).unwrap();
    cpu.bus.disk.forget_unmounted();
    assert_eq!(access(&cpu), None);
}

/// Before a game's own mounts kept their changes in its saves, those to a
/// disk image went beside it. They are there still.
#[test]
fn changes_made_beside_an_image_go_along_to_the_saves() {
    let base = scratch("older_changes");
    fs::create_dir_all(base.join("c")).unwrap();
    let image = base.join("c/HD.IMG");
    hard_disk(&image);
    let mut cpu = machine(&base, MountOptions::default());
    let hdd = MountOptions {
        kind: DriveKind::HardDisk,
        ..MountOptions::default()
    };
    cpu.bus.mount_drive(4, &image, hdd, false).unwrap();
    assert!(makes(&mut cpu, "E:\\SAVED.TXT"));
    drop(cpu);
    let delta = crate::diskdelta::beside(&image);
    let before = fs::read(&delta).unwrap();

    let mut cpu = machine(&base, overlaid(base.join("saves/C")));
    cpu.bus.disk.guard.keep_changes_in(Some(base.join("saves")));
    for round in 0..2 {
        guest(&mut cpu, &format!("IMGMOUNT E {} -t hdd", image.display()));
        assert!(
            cpu.bus.disk.open_file("E:\\SAVED.TXT", 0, PSP).is_ok(),
            "{round}"
        );
        assert_eq!(
            cpu.bus.disk.open_file("E:\\NEW.TXT", 0, PSP).is_ok(),
            round == 1
        );
        assert!(makes(&mut cpu, "E:\\NEW.TXT"));
        cpu.bus.disk.unmount(4).unwrap();
    }
    assert!(
        fs::read(&delta).unwrap() == before,
        "the package stays as it was"
    );
}

/// No two folders of a game have one place for their changes.
#[test]
fn each_folder_has_a_place_of_its_own_for_changes() {
    let base = scratch("places");
    for folder in ["c/A+/B", "c/A/+B", "c/A++B", "c/A/B"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let guard = HostGuard::default();
    guard.mounted(
        DRIVE_C,
        &base.join("c"),
        &overlaid(base.join("saves/C")),
        &[],
    );
    guard.keep_changes_in(Some(base.join("saves")));
    let place = |folder: &str| {
        let checked = guard.check_mount(4, &base.join(folder), MountOptions::default());
        checked.unwrap().overlay.unwrap()
    };
    let mut places = ["c/A+/B", "c/A/+B", "c/A++B", "c/A/B"].map(place).to_vec();
    places.sort();
    places.dedup();
    assert_eq!(places.len(), 4, "{places:?}");
    let long = format!("c/{}", "long".repeat(30));
    fs::create_dir_all(base.join(&long)).unwrap();
    assert!(place(&long).file_name().unwrap().len() < 100);
}

/// Lines of the player's own configuration that wait as a state of this
/// session is loaded stay the player's, and so does the prompt. From a
/// state of somewhere else, they are anyone's.
#[test]
fn a_loaded_state_keeps_whose_lines_wait() {
    let base = scratch("waiting_lines");
    for folder in ["c", "music"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let line = format!("MOUNT E {}", base.join("music").display());
    let run = |cpu: &mut Cpu| {
        for _ in 0..200 {
            let end = cpu.bus.clock.icount + 1000;
            cpu.bus.start_batch(end);
            crate::exec::run_batch(cpu, &mut crate::exec::NoHook, false);
        }
    };
    let mut cpu = machine(&base, MountOptions::default());
    cpu.queue_host_lines([line.clone()]);
    let state = save(&cpu);
    let theirs = as_another_session(|| save(&cpu));
    let mut other = machine(&base, MountOptions::default());
    // Rewind, and what a libretro front end does at each frame.
    for foreign in [false, true] {
        cpu.bus.disk.foreign_state = foreign;
        load(&mut cpu, &state).unwrap();
        cpu.bus.disk.foreign_state = false;
        assert!(!cpu.guest_ran);
        run(&mut cpu);
        assert!(cpu.bus.disk.is_mounted(4), "foreign: {foreign}");
        cpu.bus.disk.unmount(4).unwrap();
        cpu.bus.disk.forget_unmounted();
    }
    // One whose lines this session's player never gave.
    let theirs = String::from_utf8_lossy(&theirs)
        .contains("MOUNT E")
        .then_some(theirs)
        .unwrap();
    crate::batch::forget_host_lines();
    load(&mut other, &theirs).unwrap();
    run(&mut other);
    assert!(!other.bus.disk.is_mounted(4) && other.guest_ran);
}

/// MOUNT of a folder of a drive that isn't there says so: the line for
/// `[drives]` would stop the next start.
#[test]
fn a_missing_folder_of_a_drive_gets_no_advice() {
    let base = scratch("missing_folder");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::write(base.join("c/AUTOEXEC.BAT"), "@MOUNT D C:\\CDROM\r\n").unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    assert!(cpu.queue_batch_file("C:\\AUTOEXEC.BAT"));
    for _ in 0..200 {
        let end = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(end);
        crate::exec::run_batch(&mut cpu, &mut crate::exec::NoHook, false);
    }
    assert!(!cpu.bus.disk.is_mounted(3));
    assert!(cpu.bus.notices.is_empty(), "{:?}", cpu.bus.notices);
}

/// A folder of C: that is a link out of it isn't there. The first time that
/// it is asked for by name, the player is told how to allow it.
#[test]
fn a_link_that_isnt_followed_is_told_of_once() {
    let base = scratch("told_link");
    for folder in ["c", "games"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    if !link_folder(&base.join("games"), &base.join("c/GAMES")) {
        return;
    }
    let mut cpu = machine(&base, MountOptions::default());
    guest(&mut cpu, "DIR C:\\");
    assert!(cpu.bus.notices.is_empty(), "{:?}", cpu.bus.notices);
    guest(&mut cpu, "CD GAMES");
    guest(&mut cpu, "CD C:\\GAMES");
    let [(title, detail)] = &cpu.bus.notices[..] else {
        panic!("{:?}", cpu.bus.notices)
    };
    let line = format!(
        "={}",
        std::path::absolute(base.join("games")).unwrap().display()
    );
    assert!(title.contains("GAMES"), "{title}");
    assert!(
        detail.contains(&line) && detail.contains("[drives]"),
        "{detail}"
    );
}

/// What a mount that fails opened isn't the machine's, and nor is what a
/// sheet or an image in an archive only names.
#[test]
fn a_mount_that_fails_gives_nothing() {
    let base = scratch("failed_mount");
    for folder in ["c", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let outside = std::path::absolute(base.join("outside")).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    let access = |cpu: &Cpu, path: &str| cpu.bus.disk.guard.access(&base.join(path));

    // The player's own disc, whose second track isn't there.
    fs::write(outside.join("one.bin"), vec![0; 2352]).unwrap();
    let track = |n: u8, file: &str| {
        format!("FILE \"{file}\" BINARY\n  TRACK 0{n} MODE1/2352\n    INDEX 01 00:00:00\n")
    };
    fs::write(
        outside.join("two.cue"),
        track(1, "one.bin") + &track(2, "none.bin"),
    )
    .unwrap();
    assert!(
        cpu.bus
            .mount_drive(3, &outside.join("two.cue"), cdrom(), false)
            .is_err()
    );
    assert_eq!(access(&cpu, "outside/one.bin"), None);
    assert_eq!(access(&cpu, "outside/two.cue"), None);

    // An image in an archive, over one outside.
    let image = |parent: &str| crate::vhd::make_differencing(4 << 20, 1 << 20, [1; 16], parent);
    let parent = outside.join("base.vhd");
    fs::write(&parent, image("none.vhd")).unwrap();
    let disk = image(&parent.display().to_string());
    let zip = rust_dos_zip::tests::zip(&[("disk.vhd", &disk, false)]);
    fs::write(base.join("c/GAME.zip"), zip).unwrap();
    guest(&mut cpu, "MOUNT E C:\\GAME.ZIP");
    assert!(!cpu.bus.disk.is_mounted(4));
    assert_eq!(access(&cpu, "outside/base.vhd"), None);
}

/// A drive's own view has another number in another run: a state is loaded
/// into the view of the same folders, and refused where there is none.
#[test]
fn a_state_finds_the_same_view_in_another_run() {
    let base = scratch("views");
    for folder in ["c/SUB", "d/SUB", "e"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("c/SUB/C.TXT"), "c").unwrap();
    fs::write(base.join("d/SUB/D.TXT"), "d").unwrap();
    let mut first = machine(&base, overlaid(base.join("up")));
    guest(&mut first, "SUBST F: C:\\SUB");
    let root = first.bus.disk.host_root(5).unwrap().display().to_string();
    assert!(root.starts_with("layer"), "{root}");
    let state = as_another_session(|| save(&first));
    drop(first);

    for foreign in [false, true] {
        let mut second = machine(&base, overlaid(base.join("up")));
        second.bus.disk.foreign_state = foreign;
        load(&mut second, &state).unwrap();
        assert!(
            second.bus.disk.open_file("F:\\C.TXT", 0, PSP).is_ok(),
            "{foreign}"
        );
    }
    // A machine that has the number for another folder.
    let mut second = machine(&base, MountOptions::default());
    let theirs = second.bus.disk.drive_info(2).unwrap().mount.unwrap();
    let mut state = state;
    let number = root.split_once(':').unwrap().0.to_string();
    for _ in 0..200 {
        cpu_mount(&mut second, &base);
        let root = second.bus.disk.host_root(3).unwrap().display().to_string();
        let here = root.split_once(':').unwrap().0;
        if here.len() == number.len() {
            state = replace(&state, &number, here);
            break;
        }
    }
    second.bus.disk.foreign_state = true;
    let why = load(&mut second, &state).unwrap_err().to_string();
    assert!(why.contains("SUB") || why.contains("outside"), "{why}");
    assert_eq!(
        second.bus.disk.drive_info(2).unwrap().mount.unwrap(),
        theirs
    );
}

/// D: of a machine as `d` with its changes in `e`, anew.
fn cpu_mount(cpu: &mut Cpu, base: &Path) {
    let opts = overlaid(base.join("e"));
    cpu.bus.mount_drive(3, &base.join("d"), opts, true).unwrap();
}

/// `data` with every `from` as `to`, which is as long.
fn replace(data: &[u8], from: &str, to: &str) -> Vec<u8> {
    let mut data = data.to_vec();
    for at in 0..data.len().saturating_sub(from.len()) {
        if data[at..].starts_with(from.as_bytes()) {
            data[at..at + to.len()].copy_from_slice(to.as_bytes());
        }
    }
    data
}

/// What the machine could mount again comes back with a state of this
/// session, and with it alone: not what was unmounted since, and not what
/// a file from elsewhere lists.
#[test]
fn a_state_brings_back_what_it_could_mount() {
    let base = scratch("state_rights");
    for folder in ["c", "discs", "private"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    for name in ["discs/1.ISO", "discs/2.ISO"] {
        fs::write(base.join(name), &disc).unwrap();
    }
    let mut cpu = machine(&base, MountOptions::default());
    let path = |name: &str| base.join(name);
    let has = |cpu: &Cpu, name: &str| cpu.bus.disk.guard.access(&base.join(name)).is_some();
    cpu.bus
        .mount_drive(3, &path("discs/1.ISO"), cdrom(), false)
        .unwrap();
    let one = save(&cpu);
    cpu.bus
        .mount_drive(3, &path("discs/2.ISO"), cdrom(), true)
        .unwrap();
    let two = save(&cpu);
    for foreign in [true, false] {
        for (state, name) in [
            (&one, "discs/1.ISO"),
            (&two, "discs/2.ISO"),
            (&one, "discs/1.ISO"),
        ] {
            cpu.bus.disk.foreign_state = foreign;
            load(&mut cpu, state).unwrap();
            assert!(has(&cpu, name));
        }
    }
    cpu.bus.disk.foreign_state = false;

    // Between a batch file's two lines.
    cpu.bus.unmount_drive(3).unwrap();
    let between = save(&cpu);
    let elsewhere = as_another_session(|| save(&cpu));
    assert!(has(&cpu, "discs/1.ISO"));
    // Mounted and unmounted since.
    cpu.bus
        .mount_drive(4, &path("private"), MountOptions::default(), false)
        .unwrap();
    cpu.bus.unmount_drive(4).unwrap();
    load(&mut cpu, &between).unwrap();
    assert!(has(&cpu, "discs/1.ISO") && !has(&cpu, "private"));
    load(&mut cpu, &elsewhere).unwrap();
    assert!(!has(&cpu, "discs/1.ISO"), "a list that a file brought");
}

/// However a drive changes, the machine has what is in its drives, and
/// no list or folder of one is left out.
#[test]
fn the_guard_knows_each_change_of_a_drive() {
    let base = scratch("each_change");
    for folder in ["c", "d", "e"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    for name in ["d/1.ISO", "d/2.ISO", "d/3.ISO"] {
        fs::write(base.join(name), &disc).unwrap();
    }
    let mut cpu = machine(&base, MountOptions::default());
    let check = |cpu: &mut Cpu, names: &[&str]| {
        cpu.bus.disk.forget_unmounted();
        let has = |name: &&str| cpu.bus.disk.guard.access(&base.join(name)).is_some();
        let all = ["c", "e", "d/1.ISO", "d/2.ISO", "d/3.ISO"];
        assert_eq!(all.into_iter().filter(has).collect::<Vec<_>>(), names);
    };
    check(&mut cpu, &["c"]);
    let list = MountOptions {
        more_images: vec![base.join("d/2.ISO")],
        ..cdrom()
    };
    cpu.bus
        .mount_drive(3, &base.join("d/1.ISO"), list, false)
        .unwrap();
    check(&mut cpu, &["c", "d/1.ISO", "d/2.ISO"]);
    cpu.bus.select_image(3, 1).unwrap();
    check(&mut cpu, &["c", "d/1.ISO", "d/2.ISO"]);
    cpu.bus.disk.add_image(3, &base.join("d/3.ISO")).unwrap();
    check(&mut cpu, &["c", "d/1.ISO", "d/2.ISO", "d/3.ISO"]);
    cpu.bus.disk.remove_image(3, 0).unwrap();
    check(&mut cpu, &["c", "d/2.ISO", "d/3.ISO"]);
    cpu.bus.remount_drive(3, 6).unwrap();
    check(&mut cpu, &["c", "d/2.ISO", "d/3.ISO"]);
    cpu.bus.disk.remove_image(6, 1).unwrap();
    // Those that join its own, and leave it for another drive.
    let discs = ["d/2.ISO", "d/1.ISO", "d/3.ISO"].map(|name| base.join(name));
    cpu.bus.disk.set_images(6, &discs).unwrap();
    check(&mut cpu, &["c", "d/1.ISO", "d/2.ISO", "d/3.ISO"]);
    cpu.bus.mount_drive(7, &discs[2], cdrom(), false).unwrap();
    assert_eq!(cpu.bus.disk.images(6).unwrap().0.len(), 2);
    cpu.bus.unmount_drive(7).unwrap();
    check(&mut cpu, &["c", "d/1.ISO", "d/2.ISO"]);
    cpu.bus.disk.remove_image(6, 1).unwrap();
    check(&mut cpu, &["c", "d/2.ISO"]);
    cpu.bus.unmount_drive(6).unwrap();
    check(&mut cpu, &["c"]);
    cpu.bus
        .mount_drive(DRIVE_C, &base.join("e"), MountOptions::default(), true)
        .unwrap();
    check(&mut cpu, &["e"]);
    cpu.bus.disk.empty_drive_c();
    check(&mut cpu, &[]);
}

/// A machine with two discs of a set in `discs`, the first in D:, and what
/// the machine has besides C:. `by_guest`: a batch file mounted it.
fn machine_with_set(base: &Path, by_guest: bool, given: &[&str]) -> Box<Cpu> {
    for folder in ["c", "discs"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    for n in [1, 2] {
        fs::write(base.join(format!("discs/{n}.BIN")), &disc).unwrap();
        let sheet = "BINARY\n  TRACK 01 MODE1/2048\n    INDEX 01 00:00:00\n";
        let sheet = format!("FILE \"{n}.BIN\" {sheet}");
        fs::write(base.join(format!("discs/G CD{n}.CUE")), sheet).unwrap();
    }
    let mut cpu = machine(base, MountOptions::default());
    let guard = cpu.bus.disk.guard.clone();
    for path in given {
        guard.give(&base.join(path), Access::Read);
    }
    let _opening = by_guest.then(|| Opening::of_given(&guard));
    cpu.bus.mount_drive(3, &base.join("discs/G CD1.CUE"), cdrom(), false).unwrap();
    assert_eq!(cpu.bus.disk.is_by_guest(3), by_guest);
    cpu
}

/// The same with floppies in drive 0 by number. The second is an image that
/// has the changes to one in another folder, `private`.
fn machine_with_floppies(base: &Path, by_guest: bool, given: &[&str]) -> Box<Cpu> {
    for folder in ["c", "discs", "private"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let mut floppy = vec![0; 368_640];
    fs::write(base.join("discs/G DISK1.VFD"), &floppy).unwrap();
    floppy.extend(crate::vhd::fixed_footer(368_640));
    let parent = std::path::absolute(base.join("private/base.vhd")).unwrap();
    fs::write(&parent, &floppy).unwrap();
    let id = crate::vhd::image_id(&floppy[368_640..]);
    let parent = parent.display().to_string();
    let second = crate::vhd::make_differencing(368_640, 1 << 20, id, &parent);
    fs::write(base.join("discs/G DISK2.VFD"), second).unwrap();
    let mut cpu = machine(base, MountOptions::default());
    let guard = cpu.bus.disk.guard.clone();
    for path in given {
        guard.give(&base.join(path), Access::Write);
    }
    let _opening = by_guest.then(|| Opening::of_given(&guard));
    let first = base.join("discs/G DISK1.VFD");
    cpu.bus.mount_drive(numbered_drive(0), &first, MountOptions::default(), false).unwrap();
    assert_eq!(cpu.bus.disk.is_by_guest(numbered_drive(0)), by_guest);
    cpu
}

fn has(cpu: &Cpu, path: &Path) -> bool {
    cpu.bus.disk.guard.access(path).is_some()
}

/// Ctrl+F4 brings the next disc of a set with the files in its folder, and
/// the machine has them then. It brings no file from elsewhere that it
/// names, which a game can have written into it: the disc stays out.
#[test]
fn a_disc_that_joins_brings_only_its_own_folder() {
    let base = scratch("joins_folder");
    let mut cpu = machine_with_set(&base, false, &[]);
    let track = base.join("discs/2.BIN");
    assert!(!has(&cpu, &track));
    assert!(matches!(cpu.bus.next_disc(None), NextDisc::Changed(_)));
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);
    assert!(has(&cpu, &track) && !has(&cpu, &base.join("discs/other.txt")));

    let base = scratch("joins_outside");
    let private = base.join("private/base.vhd");
    let drive = numbered_drive(0);
    let mut cpu = machine_with_floppies(&base, false, &[]);
    let NextDisc::Changed(told) = cpu.bus.next_disc(None) else {
        panic!("a set");
    };
    let line = &told[0].1;
    assert!(
        line.contains("base.vhd") && line.contains("under Drives"),
        "{told:?}"
    );
    // The machine and the drive are as they were.
    assert_eq!(cpu.bus.disk.images(drive).unwrap().0.len(), 1);
    assert!(!has(&cpu, &private) && !has(&cpu, &base.join("discs/G DISK2.VFD")));
}

/// Another disc of a set can have a track that is a link out of its folder:
/// it stays out.
#[test]
fn a_disc_that_joins_follows_no_link_out_of_its_folder() {
    let base = scratch("joins_link");
    let mut cpu = machine_with_set(&base, false, &[]);
    fs::create_dir_all(base.join("private")).unwrap();
    fs::rename(base.join("discs/2.BIN"), base.join("private/2.BIN")).unwrap();
    if !link_file(&base.join("private/2.BIN"), &base.join("discs/2.BIN")) {
        return;
    }
    let NextDisc::Changed(told) = cpu.bus.next_disc(None) else {
        panic!("a set");
    };
    assert!(told[0].1.contains("under Drives"), "{told:?}");
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 0);
    assert!(!has(&cpu, &base.join("private/2.BIN")) && !has(&cpu, &base.join("discs/G CD2.CUE")));
}

/// In a drive that a batch file mounted, a set goes on by itself only with
/// discs that the machine could mount too. Another is the player's to pick.
#[test]
fn a_batch_files_drive_is_joined_by_given_discs_alone() {
    let base = scratch("joins_guests");
    let first = ["discs/G CD1.CUE", "discs/1.BIN"];
    let mut cpu = machine_with_set(&base, true, &first);
    let second = base.join("discs/G CD2.CUE");
    assert_eq!(cpu.bus.next_disc(None), NextDisc::Choose(3));
    assert!(!has(&cpu, &second));
    cpu.bus.insert_disc(3, &second, Picked::Offered).unwrap();
    assert!(has(&cpu, &second) && has(&cpu, &base.join("discs/2.BIN")));
    // And back and forth without another question.
    for at in [0, 1] {
        assert!(matches!(cpu.bus.next_disc(None), NextDisc::Changed(_)));
        assert_eq!(cpu.bus.disk.images(3).unwrap().1, at);
    }

    let base = scratch("joins_guests_folder");
    let mut cpu = machine_with_set(&base, true, &["discs"]);
    assert!(matches!(cpu.bus.next_disc(None), NextDisc::Changed(_)));
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);
}

/// A disc that the player picks from the list goes in without the files
/// elsewhere that it names, and one they name themselves with them, in the
/// player's drives and a batch file's alike. One that doesn't go in leaves
/// the machine with what it had.
#[test]
fn a_picked_disc_is_the_players_yes() {
    for by_guest in [false, true] {
        let base = scratch("picked").join(by_guest.to_string());
        let drive = numbered_drive(0);
        let mut cpu = machine_with_floppies(&base, by_guest, &["discs/G DISK1.VFD"]);
        let second = base.join("discs/G DISK2.VFD");
        let private = base.join("private/base.vhd");
        let why = cpu.bus.insert_disc(drive, &second, Picked::Offered).unwrap_err();
        assert!(why.contains("under Drives"), "{why}");
        assert!(!has(&cpu, &second) && !has(&cpu, &private));
        assert_eq!(cpu.bus.disk.images(drive).unwrap().0.len(), 1);
        let broken = base.join("discs/broken.iso");
        fs::write(&broken, b"no disc").unwrap();
        assert!(cpu.bus.insert_disc(drive, &broken, Picked::Named).is_err());
        assert!(!has(&cpu, &broken));

        cpu.bus.insert_disc(drive, &second, Picked::Named).unwrap();
        assert!(has(&cpu, &second) && has(&cpu, &private));
        for at in [0, 1] {
            cpu.bus.select_image(drive, at).unwrap();
            assert_eq!(cpu.bus.disk.images(drive).unwrap().1, at);
        }
        // In another drive, with what it needs.
        let other = numbered_drive(1);
        cpu.bus.remount_drive(drive, other).unwrap();
        assert_eq!(cpu.bus.disk.images(other).unwrap().1, 1);
        assert_eq!(cpu.bus.disk.is_by_guest(other), by_guest);
    }
}

/// A drive of a list of discs moves with the one that is in.
#[test]
fn a_list_moves_with_the_disc_that_is_in() {
    let base = crate::test_dir::path("given-list-moves");
    fs::create_dir_all(&base).unwrap();
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    let discs = ["1.ISO", "2.ISO"].map(|name| base.join(name));
    for path in &discs {
        fs::write(path, &disc).unwrap();
    }
    let mut cpu = Cpu::new(base.clone());
    let list = MountOptions {
        kind: DriveKind::CdRom,
        more_images: vec![discs[1].clone()],
        ..Default::default()
    };
    cpu.bus.mount_drive(3, &discs[0], list, false).unwrap();
    cpu.bus.select_image(3, 1).unwrap();
    cpu.bus.remount_drive(3, 4).unwrap();
    assert_eq!(cpu.bus.disk.images(4).unwrap().1, 1);
}

/// A floppy that the machine may only read doesn't join a drive that would
/// write to it.
#[test]
fn a_floppy_joins_a_batch_files_drive_with_no_more_rights() {
    let base = scratch("joins_floppies");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("floppies")).unwrap();
    let images = ["disk1.img", "disk2.img"].map(|name| base.join("floppies").join(name));
    for image in &images {
        fs::write(image, vec![0; 368_640]).unwrap();
    }
    let drive = numbered_drive(0);
    for (access, joins) in [(Access::Read, false), (Access::Write, true)] {
        let mut cpu = machine(&base, MountOptions::default());
        let guard = cpu.bus.disk.guard.clone();
        guard.give(&images[0], Access::Write);
        guard.give(&images[1], access);
        let opening = Opening::of_given(&guard);
        cpu.bus.mount_drive(drive, &images[0], MountOptions::default(), false).unwrap();
        drop(opening);
        assert_eq!(cpu.bus.disk.joins_alone(drive, &images[1]), joins);
        assert_eq!(cpu.bus.next_disc(None) == NextDisc::Choose(drive), !joins);
        assert_eq!(guard.access(&images[1]), Some(access));
    }
}

/// An image that joined a drive and is out of it can be mounted as another
/// drive, but not while a file on it is open: both would write to it.
#[test]
fn an_image_with_open_files_is_mounted_nowhere_else() {
    let base = scratch("left_open");
    fs::create_dir_all(base.join("c")).unwrap();
    let preset = crate::makeimg::preset("fd_360kb");
    let spec = crate::makeimg::ImageSpec { preset, ..Default::default() };
    let plan = crate::makeimg::plan(&spec).unwrap();
    let images = ["one.img", "two.img"].map(|name| base.join(name));
    for image in &images {
        crate::makeimg::write(image, &plan, false).unwrap();
    }
    let mut cpu = machine(&base, MountOptions::default());
    let bus = &mut cpu.bus;
    bus.mount_drive(0, &images[0], MountOptions::default(), false).unwrap();
    bus.insert_disc(0, &images[1], Picked::Named).unwrap();
    let open = bus.disk.create_file("A:\\OPEN.DAT", PSP).unwrap();
    bus.select_image(0, 0).unwrap();
    let mount = |bus: &mut crate::bus::Bus| {
        bus.mount_drive(1, &images[1], MountOptions::default(), false)
    };
    let why = mount(bus).unwrap_err();
    assert!(why.contains("files open") && why.contains("drive A"), "{why}");
    bus.disk.close_file(open);
    mount(bus).unwrap();
}

/// The discs that joined a drive are only paths in a state. From elsewhere,
/// one that the machine wasn't given stays out: the state isn't loaded if
/// that one is in the drive, and loses it if not. The player's own state
/// brings them back in another run, for a batch file's drive too.
#[test]
fn a_state_from_elsewhere_brings_only_given_discs() {
    let base = scratch("joined_state");
    let first = ["discs/G CD1.CUE", "discs/1.BIN"];
    let second = base.join("discs/G CD2.CUE");
    let track = base.join("discs/2.BIN");
    let mut cpu = machine_with_set(&base, true, &first);
    cpu.bus.insert_disc(3, &second, Picked::Named).unwrap();
    let second_in = as_another_session(|| save(&cpu));
    cpu.bus.select_image(3, 0).unwrap();
    let first_in = as_another_session(|| save(&cpu));
    drop(cpu);

    let mut cpu = machine_with_set(&base, true, &first);
    cpu.bus.disk.foreign_state = true;
    let why = load(&mut cpu, &second_in).unwrap_err().to_string();
    assert!(why.contains("G CD2.CUE is outside"), "{why}");
    assert!(!has(&cpu, &second) && !has(&cpu, &track));
    assert_eq!(cpu.bus.disk.images(3).unwrap().0.len(), 1);
    cpu.bus.disk.foreign_state = true;
    load(&mut cpu, &first_in).unwrap();
    assert_eq!(cpu.bus.disk.images(3).unwrap().0.len(), 1);
    assert!(!has(&cpu, &second) && !has(&cpu, &track));

    // The sheet is given, and its track isn't.
    cpu.bus.disk.guard.give(&second, Access::Read);
    let why = load(&mut cpu, &second_in).unwrap_err().to_string();
    assert!(why.contains("2.BIN is outside"), "{why}");
    cpu.bus.disk.foreign_state = true;
    cpu.bus.disk.guard.give(&second, Access::Read);
    cpu.bus.disk.guard.give(&track, Access::Read);
    load(&mut cpu, &second_in).unwrap();
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);

    let mut cpu = machine_with_set(&base, true, &first);
    load(&mut cpu, &second_in).unwrap();
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);
    assert!(cpu.bus.disk.is_by_guest(3));
    for at in [0, 1] {
        cpu.bus.select_image(3, at).unwrap();
    }
}

/// A state from elsewhere can name a disc on another computer: only a look
/// at it would sign in there.
#[cfg(windows)]
#[test]
fn a_state_from_elsewhere_looks_for_no_disc_on_another_computer() {
    let base = scratch("joined_share");
    let first = ["discs/G CD1.CUE", "discs/1.BIN"];
    let mut cpu = machine_with_set(&base, true, &first);
    cpu.bus
        .insert_disc(3, &base.join("discs/G CD2.CUE"), Picked::Named)
        .unwrap();
    let second = cpu.bus.disk.images(3).unwrap().0[1].clone();
    let state = as_another_session(|| save(&cpu));
    drop(cpu);

    let second = crate::mount::display_host_path(&second);
    let (share, name) = (r"\\127.0.0.1\none\", r"\G CD2.CUE");
    let filler = "x".repeat(second.len() - share.len() - name.len());
    let state = replace(&state, &second, &format!("{share}{filler}{name}"));
    let mut cpu = machine_with_set(&base, true, &first);
    cpu.bus.disk.foreign_state = true;
    let calls = crate::hostfs::SHARE_CALLS.get();
    let why = load(&mut cpu, &state).unwrap_err().to_string();
    assert!(why.contains("G CD2.CUE is outside"), "{why}");
    assert_eq!(crate::hostfs::SHARE_CALLS.get(), calls);
}

/// A load that fails goes back to the machine from before it, whose disc
/// can be gone from the host since it went in.
#[test]
fn a_failed_load_goes_back_to_a_joined_disc_that_is_gone() {
    let base = scratch("joined_gone");
    let mut cpu = machine_with_set(&base, false, &[]);
    assert!(matches!(cpu.bus.next_disc(None), NextDisc::Changed(_)));
    let state = save(&cpu);
    fs::remove_file(base.join("discs/G CD2.CUE")).unwrap();
    assert!(load(&mut cpu, &state[..state.len() / 2]).is_err());
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);
    load(&mut cpu, &state).unwrap();
    assert_eq!(cpu.bus.disk.images(3).unwrap().1, 1);
}

/// A write-protected floppy that the player puts in a batch file's drive
/// is that alone: the one before it is written again once it is back.
#[test]
fn a_write_protected_floppy_protects_no_other() {
    let base = scratch("protected_floppy");
    fs::create_dir_all(base.join("c")).unwrap();
    let images = ["one.img", "two.img"].map(|name| base.join(name));
    for image in &images {
        fs::write(image, vec![0; 368_640]).unwrap();
    }
    let drive = numbered_drive(0);
    let mut cpu = machine(&base, MountOptions::default());
    let guard = cpu.bus.disk.guard.clone();
    guard.give(&images[0], Access::Write);
    let opening = Opening::of_given(&guard);
    cpu.bus
        .mount_drive(drive, &images[0], MountOptions::default(), false)
        .unwrap();
    drop(opening);

    let writable = |cpu: &Cpu| cpu.bus.disk.bios_image(drive).unwrap().writable();
    hostfs::set_readonly(&images[1], true).unwrap();
    let inserted = cpu.bus.insert_disc(drive, &images[1], Picked::Named);
    let (protected, access) = (!writable(&cpu), guard.access(&images[1]));
    hostfs::set_readonly(&images[1], false).unwrap();
    inserted.unwrap();
    if protected {
        assert_eq!(access, Some(Access::Read));
    }
    assert_eq!(guard.access(&images[0]), Some(Access::Write));
    cpu.bus.select_image(drive, 0).unwrap();
    assert!(writable(&cpu));
}

/// An image in an archive is only read without a folder for its changes,
/// and the machine may do no more with the archive.
#[test]
fn an_archive_without_a_folder_for_changes_is_only_read() {
    let base = scratch("archive_read");
    fs::create_dir_all(base.join("c")).unwrap();
    let archive = base.join("disk.zip");
    let disk = vec![0; 368_640];
    let zip = rust_dos_zip::tests::zip(&[("DISK.IMG", &disk, false)]);
    fs::write(&archive, zip).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    cpu.bus
        .mount_drive(numbered_drive(0), &archive, MountOptions::default(), false)
        .unwrap();
    assert_eq!(cpu.bus.disk.guard.access(&archive), Some(Access::Read));
}

/// A state names a drive's own view in no way that `MOUNT` wouldn't take.
#[test]
fn a_state_names_a_view_in_quotes_no_better() {
    let base = scratch("quoted_view");
    for folder in ["c/SUBFOLDER", "e"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let mut cpu = machine(&base, overlaid(base.join("up")));
    guest(&mut cpu, "SUBST F: C:\\SUBFOLDER");
    let root = cpu.bus.disk.host_root(5).unwrap().display().to_string();
    let quoted = root.replace("layer", "lay\"\"er");
    // As long as before.
    let quoted = quoted.replace("SUBFOLDER", "SUBFOLD");
    assert_eq!(quoted.len(), root.len());
    let state = replace(&as_another_session(|| save(&cpu)), &root, &quoted);
    // The same C:, so that nothing else is refused, and the state as it was
    // is loaded.
    drop(cpu);
    let mut other = machine(&base, overlaid(base.join("up")));
    other.bus.disk.foreign_state = true;
    let why = load(&mut other, &state).unwrap_err().to_string();
    assert!(why.contains("drive F"), "{why}");
    assert!(!other.bus.disk.is_mounted(5));
}

/// A drive in the view of one that a batch file mounted comes after it.
#[test]
fn a_drive_waits_for_the_one_it_is_in() {
    let base = scratch("waits");
    for folder in ["c/D/SUB", "e"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let mut cpu = machine(&base, MountOptions::default());
    let changes = base.join("c/UP").display().to_string();
    guest(&mut cpu, &format!("MOUNT D C:\\D -overlay {changes}"));
    cpu.actor = Actor::Host;
    crate::exec::run_command_line(&mut cpu, "SUBST E: D:\\SUB");
    let disk = &cpu.bus.disk;
    assert!(disk.is_by_guest(3) && disk.is_mounted(4) && !disk.is_by_guest(4));
    let state = as_another_session(|| save(&cpu));
    drop(cpu);
    let mut other = machine(&base, MountOptions::default());
    load(&mut other, &state).unwrap();
    assert!(makes(&mut other, "E:\\NEW.TXT"));
    assert!(base.join("c/UP/SUB/NEW.TXT").exists());
}

/// While the player is at the prompt, a state file counts as this
/// session's only as it was saved: a line that waits in it runs as the
/// player's.
#[test]
fn a_state_changed_at_the_prompt_is_no_longer_ours() {
    let base = scratch("changed_state");
    fs::create_dir_all(base.join("c")).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    cpu.pending_command = Some("MOUNT E first".to_string());
    let changed = |state: &[u8]| replace(state, "MOUNT E first", "MOUNT E other");
    let is_players = |cpu: &Cpu| !cpu.guest_ran && cpu.actor == Actor::Host;
    // What a libretro front end keeps, which says nothing of a file.
    let frame = save(&cpu);
    let state = crate::savestate::machine::save_to_file(&cpu);
    cpu.bus.disk.foreign_state = true;
    load(&mut cpu, &frame).unwrap();
    assert!(is_players(&cpu), "no program has run yet");
    load(&mut cpu, &changed(&state)).unwrap();
    assert!(!is_players(&cpu));
    load(&mut cpu, &state).unwrap();
    assert!(is_players(&cpu), "as it was saved");
    cpu.guest_runs();
    load(&mut cpu, &changed(&frame)).unwrap();
    assert!(!is_players(&cpu));
    // Nor does one count that another is joined to, whose list it takes.
    let list = frame.windows(4).rposition(|tag| tag == b"OWNS").unwrap();
    let mut joined = changed(&frame[..list]);
    joined.extend(b"NONE\0\0");
    joined.extend((list as u32).to_le_bytes());
    joined.extend(&frame);
    assert!(!crate::savestate::owners::find(&joined).unwrap().ours);
    // The list is still this session's.
    assert!(crate::savestate::owners::find(&frame).unwrap().ours);
    // And rewind goes back to the prompt.
    cpu.bus.disk.foreign_state = false;
    load(&mut cpu, &frame).unwrap();
    assert!(is_players(&cpu));
}

/// Nor does a CONFIG -SET that waits in someone else's state set more than a
/// batch file's, however its lines are written.
#[test]
fn a_waiting_config_sets_what_a_batch_files_can() {
    let base = scratch("waiting_config");
    fs::create_dir_all(base.join("c")).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    let entries = [
        ("emulator", "cycles", "3000"),
        ("emulator", "win32_dlls", "/dlls"),
        ("Network", "NE2000", "true"),
        ("printer", "output", "\"Printer\""),
        ("emulator", "cycles", "3000\n[network]\nne2000=true"),
        ("network]\nne2000=true\n[emulator", "cycles", "3000"),
        ("sound", "opl", "opl2"),
    ];
    let entries: Vec<(String, String, String)> = entries
        .iter()
        .map(|&(section, key, value)| (section.into(), key.into(), value.into()))
        .collect();
    let wait = crate::shell::ShellWait::Settings {
        requests: entries.clone(),
        until: u64::MAX,
    };
    crate::shell::enter_wait(&mut cpu, wait);
    let state = as_another_session(|| save(&cpu));
    cpu.bus.disk.foreign_state = true;
    load(&mut cpu, &state).unwrap();
    let left = crate::shell::take_settings(&mut cpu);
    assert_eq!(left, [entries[0].clone(), entries[6].clone()]);
}

/// A floppy that a batch file mounted from C: is written after a load too,
/// where C: was another folder until then.
#[test]
fn a_batch_files_floppy_comes_back_writable() {
    let base = scratch("floppy_back");
    for folder in ["c", "other"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let mut cpu = machine(&base, MountOptions::default());
    guest(&mut cpu, "MAKEIMG DISK.IMG -d -t fd_1440kb");
    crate::makeimg_command::answer(&mut cpu, "DISK.IMG -d -t fd_1440kb", b'y');
    guest(&mut cpu, "IMGMOUNT A C:\\DISK.IMG -t floppy");
    assert!(makes(&mut cpu, "A:\\ONE.TXT"));
    for ours in [true, false] {
        let state = match ours {
            true => save(&cpu),
            false => as_another_session(|| save(&cpu)),
        };
        let mut other = Cpu::new(base.join("other"));
        other.load_shell();
        load(&mut other, &state).unwrap();
        assert!(other.bus.disk.is_by_guest(0));
        assert!(makes(&mut other, "A:\\TWO.TXT"), "ours: {ours}");
        assert!(other.bus.disk.delete_file("A:\\TWO.TXT").is_ok());
    }
}

/// RetroArch's run-ahead can run a second copy of the core, which loads
/// the state of each frame of the first. Each copy has a code of its own.
#[test]
fn a_second_copy_follows_what_a_batch_file_mounts() {
    let base = scratch("second_copy");
    for folder in ["c/SUB", "cds"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("c/SUB/A.TXT"), "a").unwrap();
    // The drives that the content has beside C:.
    let copy = || {
        let mut cpu = machine(&base, MountOptions::default());
        let mount = cpu.bus.mount_drive(3, &base.join("cds"), cdrom(), true);
        mount.unwrap();
        cpu
    };
    let (mut first, mut second) = (copy(), copy());
    second.bus.disk.foreign_state = true;
    for line in [
        "VER",
        "MOUNT E C:\\SUB",
        "MAKEIMG C:\\DISK.IMG -d -t fd_1440kb",
        "IMGMOUNT A C:\\DISK.IMG -t floppy",
        "SUBST F: E:\\",
        "MOUNT -u E",
        "MOUNT E C:\\SUB",
    ] {
        guest(&mut first, line);
        if line.starts_with("MAKEIMG") {
            let args = line.trim_start_matches("MAKEIMG ");
            crate::makeimg_command::answer(&mut first, args, b'y');
        }
        let frame = as_another_session(|| save(&first));
        load(&mut second, &frame).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        for drive in 0..8 {
            let (one, two) = (&first.bus.disk, &second.bus.disk);
            assert_eq!(one.is_mounted(drive), two.is_mounted(drive), "{line}: {drive}");
        }
    }
    assert!(second.bus.disk.is_file("E:\\A.TXT"));
    assert!(makes(&mut second, "A:\\ONE.TXT"));
}

/// Nor does a link in place of the list of deleted files lead anywhere.
#[test]
fn a_link_isnt_read_for_the_list_of_deleted_files() {
    let base = scratch("deleted_link");
    for folder in ["c/SUB", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("outside/list"), "A.TXT\n").unwrap();
    fs::write(base.join("c/SUB/A.TXT"), "a").unwrap();
    fs::create_dir_all(base.join("up")).unwrap();
    if !link_file(&base.join("outside/list"), &base.join("up/.rust-dos-deleted")) {
        return;
    }
    let mut cpu = machine(&base, MountOptions::default());
    cpu.bus
        .mount_drive(5, &base.join("c/SUB"), overlaid(base.join("up")), false)
        .unwrap();
    assert!(cpu.bus.disk.open_file("F:\\A.TXT", 0, PSP).is_ok());
}

/// A track behind a link isn't there, in a folder of a drive's own view
/// that nothing has listed yet too.
#[test]
fn a_link_in_an_unseen_folder_leads_nowhere() {
    let base = scratch("unseen_link");
    for folder in ["c/SUB", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("outside/T.BIN"), vec![0; 2352]).unwrap();
    if !link_folder(&base.join("outside"), &base.join("c/SUB/LINK")) {
        return;
    }
    let track = "TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
    let sheet = format!("FILE \"SUB/LINK/T.BIN\" BINARY\n  {track}");
    fs::write(base.join("c/X.CUE"), sheet).unwrap();
    let mut cpu = machine(&base, overlaid(base.join("up")));
    guest(&mut cpu, "IMGMOUNT D C:\\X.CUE -t cdrom");
    assert!(!cpu.bus.disk.is_mounted(3));
}

/// A disc taken off a list in an archive leaves the archive's own path.
#[test]
fn an_archives_list_keeps_the_archives_name() {
    let base = scratch("archive_list");
    fs::create_dir_all(base.join("c")).unwrap();
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    let files = [("1.ISO", &disc[..], false), ("2.ISO", &disc[..], false)];
    let archive = base.join("discs.zip");
    fs::write(&archive, rust_dos_zip::tests::zip(&files)).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    let opts = MountOptions {
        more_images: vec![archive.join("2.ISO")],
        ..cdrom()
    };
    cpu.bus.mount_drive(3, &archive.join("1.ISO"), opts, false).unwrap();
    cpu.bus.disk.select_image(3, 1).unwrap();
    cpu.bus.disk.remove_image(3, 0).unwrap();
    let mount = cpu.bus.disk.drive_info(3).unwrap().mount.unwrap();
    assert_eq!(mount.path, archive.join("2.ISO"));
    assert!(mount.opts.more_images.is_empty());
}
