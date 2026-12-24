//! What a batch file or a program reaches of the host, through the commands
//! and the files that lie beside an image (host_guard.rs).

use super::tests::{PSP, cdrom, scratch};
use super::*;
use crate::cpu::Cpu;
use crate::host_guard::{Access, Actor, HostGuard};
use crate::hostfs::tests::{link_file, link_folder};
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
    cpu.bus.mount_drive(DRIVE_C, &base.join("c"), opts, true).unwrap();
    cpu.bus.disk.forget_unmounted();
    cpu
}

fn overlaid(dir: PathBuf) -> MountOptions {
    MountOptions { overlay: Some(dir), ..MountOptions::default() }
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
    names.map(|e| e.file_name().to_string_lossy().into_owned()).collect()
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
    let view = cpu.bus.disk.host_root(DRIVE_C).unwrap().display().to_string();
    let view = view.trim_end_matches(['/', '\\']);
    guest(&mut cpu, &format!("MOUNT E {view}/../outside"));
    guest(&mut cpu, &format!("MOUNT F {view}/SUB"));
    guest(&mut cpu, &format!("MOUNT G C:\\SUB -overlay {view}/../outside/changes"));
    guest(&mut cpu, &format!("MOUNT B {view}/../outside/x.img"));
    let mounted: Vec<u8> = [1, 4, 5, 6].into_iter().filter(|&d| cpu.bus.disk.is_mounted(d)).collect();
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
    let id = crate::vhd::image_id(&vhd);
    let over = |name: &str| crate::vhd::make_differencing(8 << 20, 1 << 20, id, name);
    let outside = std::path::absolute(base.join("outside")).unwrap();

    let named = outside.join("base.vhd");
    fs::write(base.join("c/one.vhd"), over(&named.display().to_string())).unwrap();
    let mut cpu = machine(&base, MountOptions::default());
    let options = MountOptions { kind: DriveKind::HardDisk, ..MountOptions::default() };
    cpu.bus.mount_drive(4, &base.join("c/one.vhd"), options.clone(), false).unwrap();
    assert_eq!(cpu.bus.disk.guard.access(&named), None);

    // A program writes another disk's name into an image that is mounted.
    fs::write(outside.join("private.vhd"), &vhd).unwrap();
    fs::write(base.join("c/two.vhd"), over("base.vhd")).unwrap();
    cpu.bus.mount_drive(5, &base.join("c/two.vhd"), options, false).unwrap();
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
    let hdd = || MountOptions { kind: DriveKind::HardDisk, ..MountOptions::default() };
    let read_only = MountOptions { read_only: true, ..hdd() };
    cpu.bus.mount_drive(3, &base.join("images"), read_only, false).unwrap();
    let changes = base.join("c/X");
    guest(&mut cpu, &format!("MOUNT E D:\\RO.IMG -t hdd -overlay {}", changes.display()));
    assert!(makes(&mut cpu, "E:\\NEW.TXT"));
    let before = bytes("ro.img");
    guest(&mut cpu, "COMMIT E");
    assert!(bytes("ro.img") == before, "an image on a read-only drive");

    let kept = MountOptions { overlay: Some(base.join("kept")), ..hdd() };
    cpu.bus.mount_drive(5, &base.join("images/kept.img"), kept, false).unwrap();
    assert!(makes(&mut cpu, "F:\\NEW.TXT"));
    let before = bytes("kept.img");
    guest(&mut cpu, "COMMIT F");
    assert!(bytes("kept.img") == before, "an image with its changes kept apart");

    cpu.bus.mount_drive(6, &base.join("images/own.img"), hdd(), false).unwrap();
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
    assert_eq!(files_in(&base.join("outside")), [""; 0], "the changes to an image");

    // The archive that one goes over, and the changes to one.
    let zip = |files: &[(&str, &[u8], bool)]| rust_dos_zip::tests::zip(files);
    let over = zip(&[("base.dosz.parent", b"", false), ("X.TXT", b"x", false)]);
    fs::write(base.join("c/X.DOSZ"), over).unwrap();
    fs::write(base.join("outside/base.dosz"), zip(&[("HIDDEN.TXT", b"h", false)])).unwrap();
    assert!(link("outside/base.dosz", "c/base.dosz"));
    guest(&mut cpu, "MOUNT E C:\\X.DOSZ");
    assert!(cpu.bus.disk.open_file("E:\\HIDDEN.TXT", 0, PSP).is_err(), "an archive's parent");
    cpu.bus.disk.unmount(4).ok();
    fs::write(base.join("c/Y.ZIP"), zip(&[("Y.TXT", b"y", false)])).unwrap();
    assert!(link("outside/base.dosz", "c/Y.DOSC"));
    guest(&mut cpu, "MOUNT E C:\\Y.ZIP");
    assert!(cpu.bus.disk.open_file("E:\\HIDDEN.TXT", 0, PSP).is_err(), "an archive's changes");
    cpu.bus.disk.unmount(4).ok();

    // The list of what was deleted.
    fs::create_dir_all(base.join("c/SUB")).unwrap();
    fs::write(base.join("c/SUB/A.TXT"), "a").unwrap();
    assert!(link("outside/list", "up/.rust-dos-deleted.partial"));
    let up = base.join("up");
    cpu.bus.mount_drive(4, &base.join("c/SUB"), overlaid(up), false).unwrap();
    let _ = cpu.bus.disk.delete_file("E:\\A.TXT");
    assert_eq!(files_in(&base.join("outside")), ["base.dosz"], "the list of what was deleted");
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
    guard.mounted(DRIVE_C, &base.join("c"), &MountOptions::default());
    assert!(guard.check_write(&base.join("c/NEW")).is_ok());
    assert!(guard.check_write(&base.join("c/LINK")).is_err());
    assert!(guard.check_write(&base.join("c/LINK/NEW")).is_err());
    if link_file(&base.join("outside/new.img"), &base.join("c/OUT.IMG")) {
        let mut cpu = machine(&base, MountOptions::default());
        let image = base.join("c/OUT.IMG").display().to_string();
        for args in [format!("{image} -t fd_160kb -force"), "OUT.IMG -d -t fd_160kb -force".to_string()] {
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
    cpu.bus.mount_drive(12, &music, MountOptions::default(), false).unwrap();
    assert!(makes(&mut cpu, "C:\\MUSIC\\A.TXT"));
    let read_only = MountOptions { read_only: true, ..MountOptions::default() };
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
    cpu.bus.mount_drive(3, &base.join("one/A.ISO"), cdrom(), false).unwrap();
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
    let hdd = MountOptions { kind: DriveKind::HardDisk, ..MountOptions::default() };
    cpu.bus.mount_drive(4, &image, hdd, false).unwrap();
    assert!(makes(&mut cpu, "E:\\SAVED.TXT"));
    drop(cpu);
    let delta = crate::diskdelta::beside(&image);
    let before = fs::read(&delta).unwrap();

    let mut cpu = machine(&base, overlaid(base.join("saves/C")));
    cpu.bus.disk.guard.keep_changes_in(Some(base.join("saves")));
    for round in 0..2 {
        guest(&mut cpu, &format!("IMGMOUNT E {} -t hdd", image.display()));
        assert!(cpu.bus.disk.open_file("E:\\SAVED.TXT", 0, PSP).is_ok(), "{round}");
        assert_eq!(cpu.bus.disk.open_file("E:\\NEW.TXT", 0, PSP).is_ok(), round == 1);
        assert!(makes(&mut cpu, "E:\\NEW.TXT"));
        cpu.bus.disk.unmount(4).unwrap();
    }
    assert!(fs::read(&delta).unwrap() == before, "the package stays as it was");
}

/// No two folders of a game have one place for their changes.
#[test]
fn each_folder_has_a_place_of_its_own_for_changes() {
    let base = scratch("places");
    for folder in ["c/A+/B", "c/A/+B", "c/A++B", "c/A/B"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let guard = HostGuard::default();
    guard.mounted(DRIVE_C, &base.join("c"), &overlaid(base.join("saves/C")));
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
    let state = crate::savestate::machine::save(&cpu);
    let mut other = machine(&base, MountOptions::default());
    // Rewind, and what a libretro front end does at each frame.
    for foreign in [false, true] {
        cpu.bus.disk.foreign_state = foreign;
        crate::savestate::machine::load(&mut cpu, &state).unwrap();
        cpu.bus.disk.foreign_state = false;
        assert!(!cpu.guest_ran);
        run(&mut cpu);
        assert!(cpu.bus.disk.is_mounted(4), "foreign: {foreign}");
        cpu.bus.disk.unmount(4).unwrap();
        cpu.bus.disk.forget_unmounted();
    }
    other.bus.disk.foreign_state = true;
    crate::savestate::machine::load(&mut other, &state).unwrap();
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
    let [(title, detail)] = &cpu.bus.notices[..] else { panic!("{:?}", cpu.bus.notices) };
    let line = format!("={}", std::path::absolute(base.join("games")).unwrap().display());
    assert!(title.contains("GAMES"), "{title}");
    assert!(detail.contains(&line) && detail.contains("[drives]"), "{detail}");
}
