//! CD images mounted as CD-ROM drives: ISO, BIN/CUE and bare BIN images,
//! read through the DOS file calls, and mounted with MOUNT and IMGMOUNT.

use crate::cdimage;

use cdimage::{IsoFile, file, high_sierra, iso, mixed_disc, mode1_2352, scratch};
use rust_dos::cdrom::image::{CdImage, track_files};
use rust_dos::command::CommandDispatcher;
use rust_dos::cpu::{Cpu, CpuFlags};
use rust_dos::disk::{DriveKind, MountOptions};
use rust_dos::interrupts::handle_hle;
use std::fs;
use std::path::Path;

const PSP: u16 = 0x1000;
const D: u8 = 3;

/// Bytes that differ at every offset, to catch reads from the wrong place.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + i / 256) as u8).collect()
}

fn files(big: &[u8]) -> Vec<IsoFile<'_>> {
    vec![
        file("HELLO.COM", &[0xB4, 0x4C, 0xCD, 0x21]),
        file("DATA\\BIG.DAT", big),
        file("DATA\\LEVELS\\L1.LVL", b"level one"),
        file("LONGNAME.TEXT", b"long"),
        IsoFile { path: "SECRET.DAT", data: b"hidden", hidden: true },
    ]
}

fn machine(name: &str) -> (Box<Cpu>, std::path::PathBuf) {
    let dir = scratch(name);
    fs::create_dir_all(dir.join("c")).unwrap();
    (Cpu::new(dir.join("c")), dir)
}

fn mount(cpu: &mut Cpu, image: &Path) {
    cpu.bus.mount_drive(D, image, MountOptions::default(), false).unwrap();
}

fn names(cpu: &Cpu, spec: &str, attr: u16) -> Vec<String> {
    cpu.bus.disk.list_directory(spec, attr).unwrap().into_iter().map(|e| e.filename).collect()
}

#[test]
fn the_boot_cd_follows_the_disc_and_keeps_its_drive_when_both_have_one() {
    const E: u8 = 4;
    let (mut cpu, dir) = machine("boot_cd_selection");
    let disk = &mut cpu.bus.disk;
    assert_eq!(disk.cd_to_show(None), None);
    for (drive, name) in [(E, "second"), (D, "first")] {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        let opts = MountOptions {
            kind: DriveKind::CdRom,
            ..Default::default()
        };
        disk.mount(drive, &folder, opts, false).unwrap();
    }

    // Before the folders become discs, keep the current drive or
    // choose the first by letter, even though E was mounted first.
    assert_eq!(disk.cd_to_show(None), Some(D));
    assert_eq!(disk.cd_to_show(Some(E)), Some(E));
    disk.make_boot_cd(E).unwrap();
    assert_eq!(disk.cd_to_show(None), Some(E));
    assert_eq!(disk.cd_to_show(Some(D)), Some(E));
    disk.make_boot_cd(D).unwrap();
    assert_eq!(disk.cd_to_show(Some(E)), Some(E));
    assert_eq!(disk.cd_to_show(None), Some(D));

    disk.drop_boot_cds();
    assert_eq!(disk.cd_to_show(Some(E)), Some(E));
    disk.unmount(E).unwrap();
    assert_eq!(disk.cd_to_show(Some(E)), Some(D));
}

/// Mount checks shared by every kind of image.
fn check_files(cpu: &mut Cpu, big: &[u8]) {
    let info = cpu.bus.disk.drive_info(D).unwrap();
    assert_eq!((info.kind, info.label.as_str(), info.read_only), (DriveKind::CdRom, "TESTDISC", true));

    assert_eq!(names(cpu, "D:\\*.*", 0x10), ["DATA", "HELLO.COM", "LONGNA~1.TEX"]);
    assert_eq!(names(cpu, "D:\\*.DAT", 0x02), ["SECRET.DAT"]);
    assert_eq!(names(cpu, "D:\\DATA\\*.*", 0x10), ["..", ".", "BIG.DAT", "LEVELS"]);
    let entry = cpu.bus.disk.find_directory_entry("D:\\DATA\\BIG.DAT", 0, 0).unwrap();
    assert_eq!((entry.size as usize, entry.attr), (big.len(), 0x21));
    // 31 October 1995, 12:00.
    assert_eq!((entry.dos_date, entry.dos_time), ((15 << 9) | (10 << 5) | 31, 12 << 11));
    // Directories show their records' dates too.
    for spec in ["D:\\DATA", "D:\\DATA\\LEVELS"] {
        let entry = cpu.bus.disk.find_directory_entry(spec, 0, 0x10).unwrap();
        assert!(entry.is_dir, "{}", spec);
        assert_eq!((entry.dos_date, entry.dos_time), ((15 << 9) | (10 << 5) | 31, 12 << 11), "{}", spec);
    }
    // And so do the "." and ".." entries in them.
    let dots = cpu.bus.disk.list_directory("D:\\DATA\\LEVELS\\*.*", 0x10).unwrap();
    assert_eq!(dots[..2].iter().map(|e| e.filename.as_str()).collect::<Vec<_>>(), ["..", "."]);
    for entry in &dots[..2] {
        assert_eq!((entry.dos_date, entry.dos_time), ((15 << 9) | (10 << 5) | 31, 12 << 11), "{}", entry.filename);
    }
    assert_eq!(cpu.bus.disk.get_file_attribute("D:\\SECRET.DAT"), Ok(0x23));

    // Reads across sector boundaries, seeks, and the end of the file.
    let h = cpu.bus.disk.open_file("D:\\DATA\\BIG.DAT", 0x02, PSP).unwrap();
    assert_eq!(cpu.bus.disk.read_file(h, 3000).unwrap(), big[..3000]);
    assert_eq!(cpu.bus.disk.seek_file(h, 4000, 0), Ok(4000));
    assert_eq!(cpu.bus.disk.read_file(h, 100_000).unwrap(), big[4000..]);
    assert_eq!(cpu.bus.disk.read_file(h, 10).unwrap(), Vec::<u8>::new());
    assert_eq!(cpu.bus.disk.seek_file(h, -10, 2), Ok(big.len() as u64 - 10));
    assert_eq!(cpu.bus.disk.read_file(h, 10).unwrap(), big[big.len() - 10..]);
    assert_eq!(cpu.bus.disk.write_file(h, b"x"), Err(0x05));
    assert_eq!(cpu.bus.disk.file_time(h), Ok((12 << 11, (15 << 9) | (10 << 5) | 31)));
    cpu.bus.disk.close_file(h);
    assert_eq!(cpu.bus.disk.open_file("D:\\NOPE.TXT", 0, PSP), Err(0x02));
    assert_eq!(cpu.bus.disk.open_file("D:\\NOPE\\X.TXT", 0, PSP), Err(0x03));
    assert_eq!(cpu.bus.disk.open_file("D:\\LONGNAME.TEXT", 0, PSP).map(|_| ()), Err(0x02));
    assert!(cpu.bus.disk.open_file("D:\\LONGNA~1.TEX", 0, PSP).is_ok());

    // Directories, and running a program from the disc.
    assert!(cpu.bus.disk.set_current_directory("D:\\DATA\\LEVELS"));
    assert!(cpu.bus.disk.is_file("D:L1.LVL"));
    assert!(cpu.load_executable("D:\\HELLO.COM", None));
}

#[test]
fn iso_images_mount_as_cd_drives() {
    let (mut cpu, dir) = machine("iso");
    let big = pattern(5000);
    fs::write(dir.join("game.iso"), iso("TESTDISC", &files(&big))).unwrap();
    mount(&mut cpu, &dir.join("game.iso"));
    check_files(&mut cpu, &big);
    let info = cpu.bus.disk.drive_info(D).unwrap();
    assert_eq!(info.root, None);
    assert_eq!(info.image.as_deref(), Some(dir.join("game.iso").as_path()));
}

/// A CD-ROM drive is on MSCDEX's redirector, so bit 15 of the file's flags
/// in AX=440Ah is set, as bit 12 is for the drive in AX=4409h.
#[test]
fn ioctl_440a_tells_a_file_on_a_cd_is_remote() {
    let (mut cpu, dir) = machine("ioctl_440a");
    fs::write(dir.join("c").join("P.COM"), [0xC3]).unwrap();
    fs::write(dir.join("game.iso"), iso("TESTDISC", &files(&[]))).unwrap();
    mount(&mut cpu, &dir.join("game.iso"));
    assert!(cpu.load_executable("P.COM", None));
    let psp = cpu.current_psp;
    cpu.bus.load_bytes(psp as usize * 16 + 0x200, b"D:\\HELLO.COM\0");
    cpu.set_ds(psp);
    cpu.set_ax(0x3D00);
    cpu.set_dx(0x200);
    handle_hle(&mut cpu, 0x21);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    cpu.set_bx(cpu.ax());
    cpu.set_ax(0x440A);
    handle_hle(&mut cpu, 0x21);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.dx(), 0x8040 | D as u16);
}

#[test]
fn bin_cue_images_with_audio_tracks_mount() {
    let (mut cpu, dir) = machine("cue");
    let big = pattern(5000);
    let cue = mixed_disc(&dir, &iso("TESTDISC", &files(&big)), 10);
    mount(&mut cpu, &cue);
    check_files(&mut cpu, &big);
    let image = cpu.bus.disk.cd_image(D).unwrap();
    assert_eq!(image.tracks().len(), 2);
    assert!(image.tracks()[1].is_audio());
}

#[test]
fn high_sierra_images_mount_as_cd_drives() {
    // High Sierra, the format before ISO 9660, which MSCDEX and Windows
    // 95 read too: as a bare image and as a BIN/CUE.
    let (mut cpu, dir) = machine("high-sierra");
    let big = pattern(5000);
    fs::write(dir.join("old.iso"), high_sierra("TESTDISC", &files(&big))).unwrap();
    mount(&mut cpu, &dir.join("old.iso"));
    check_files(&mut cpu, &big);
    let (mut cpu, dir) = machine("high-sierra-cue");
    let cue = mixed_disc(&dir, &high_sierra("TESTDISC", &files(&big)), 10);
    mount(&mut cpu, &cue);
    check_files(&mut cpu, &big);
}

#[test]
fn bare_raw_images_are_recognised() {
    let (mut cpu, dir) = machine("bare");
    let big = pattern(6000);
    fs::write(dir.join("GAME.BIN"), mode1_2352(&iso("TESTDISC", &files(&big)))).unwrap();
    mount(&mut cpu, &dir.join("GAME.BIN"));
    check_files(&mut cpu, &big);
}

#[test]
fn cue_sheets_mount_whatever_their_extension() {
    // GOG's BloodNet: the sheet is BLOODNET.BDN, the sectors BLOODNET.GOG,
    // mounted with `imgmount D "..\bloodnet.bdn" -t iso -fs iso`.
    let (mut cpu, dir) = machine("bdn");
    let big = pattern(5000);
    fs::write(dir.join("c/Bloodnet.gog"), mode1_2352(&iso("TESTDISC", &files(&big)))).unwrap();
    fs::write(dir.join("c/Bloodnet.bdn"), "FILE \"Bloodnet.gog\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n")
        .unwrap();
    run(&mut cpu, "IMGMOUNT D C:\\BLOODNET.BDN -t iso -fs iso");
    let info = cpu.bus.disk.drive_info(D).expect("mounted");
    assert!(info.image.unwrap().ends_with("Bloodnet.bdn"));
    check_files(&mut cpu, &big);
    // A save state's record of the media counts the sheet's sectors too.
    let tracks = track_files(&dir.join("c/Bloodnet.bdn"));
    assert_eq!(tracks, [dir.join("c/Bloodnet.gog")]);

    // The test itself opens discs here, as the player does.
    let _opening = rust_dos::beside::Opening::as_player();
    // A sheet of a name nothing knows is found by its contents.
    let sheet = fs::read(dir.join("c/Bloodnet.bdn")).unwrap();
    fs::write(dir.join("c/Bloodnet.sht"), &sheet).unwrap();
    assert!(CdImage::open(&dir.join("c/Bloodnet.sht")).is_ok());
    assert_eq!(track_files(&dir.join("c/Bloodnet.sht")), [dir.join("c/Bloodnet.gog")]);
    // Text that only mentions FILE is no sheet.
    fs::write(dir.join("c/notes.txt"), "FILE the bug report\r\nTRACK it down\r\n").unwrap();
    assert!(CdImage::open(&dir.join("c/notes.txt")).unwrap_err().contains("ISO 9660"));
    assert!(track_files(&dir.join("c/notes.txt")).is_empty());
    // A broken .bdn says what is wrong with it.
    fs::write(dir.join("c/broken.bdn"), "FILE \"Bloodnet.gog\" BINARY\r\n  TRACK 01 CDG\r\n").unwrap();
    assert!(CdImage::open(&dir.join("c/broken.bdn")).unwrap_err().contains("CDG tracks are not supported"));
}

#[test]
fn only_cd_images_mount() {
    let (mut cpu, dir) = machine("refused");
    fs::write(dir.join("junk.img"), vec![0u8; 100_000]).unwrap();
    assert!(cpu.bus.mount_drive(D, &dir.join("junk.img"), MountOptions::default(), false).is_err());
    fs::write(dir.join("game.iso"), iso("TESTDISC", &[])).unwrap();
    let floppy = MountOptions { kind: DriveKind::Floppy, ..Default::default() };
    assert!(cpu.bus.mount_drive(0, &dir.join("game.iso"), floppy, false).is_err());
    assert!(cpu.bus.mount_drive(2, &dir.join("game.iso"), MountOptions::default(), true).is_err());
}

fn run(cpu: &mut Cpu, line: &str) {
    let (command, args) = line.split_once(' ').unwrap_or((line, ""));
    assert!(CommandDispatcher::new().dispatch(cpu, command, args));
}

#[test]
fn imgmount_finds_images_by_their_dos_path() {
    let (mut cpu, dir) = machine("imgmount");
    fs::create_dir_all(dir.join("c/TIECD/cd")).unwrap();
    let big = pattern(5000);
    mixed_disc(&dir.join("c/TIECD/cd"), &iso("TESTDISC", &files(&big)), 1);
    fs::rename(dir.join("c/TIECD/cd/GAME.CUE"), dir.join("c/TIECD/cd/Game Disc.cue")).unwrap();

    // As in a DOSBox batch file: a DOS path in 8.3 names.
    run(&mut cpu, "IMGMOUNT d C:\\TIECD\\CD\\GAMEDI~1.CUE -t cdrom");
    let info = cpu.bus.disk.drive_info(D).expect("mounted");
    assert!(info.image.unwrap().ends_with("Game Disc.cue"));
    run(&mut cpu, "IMGMOUNT -u d");
    assert!(!cpu.bus.disk.is_mounted(D));

    // Relative to the current directory, and refusing hard disk images.
    assert!(cpu.bus.disk.set_current_directory("TIECD\\CD"));
    run(&mut cpu, "IMGMOUNT E GAME.BIN -label MYDISC");
    assert_eq!(cpu.bus.disk.volume_label(4).as_deref(), Some("MYDISC"));
    run(&mut cpu, "IMGMOUNT F GAME.BIN -t hdd");
    assert!(!cpu.bus.disk.is_mounted(5));
}

#[test]
fn mount_takes_images_the_way_dosbox_staging_does() {
    let (mut cpu, dir) = machine("mount_images");
    fs::create_dir_all(dir.join("c/CDS")).unwrap();
    let big = pattern(5000);
    mixed_disc(&dir.join("c/CDS"), &iso("TESTDISC", &files(&big)), 1);
    fs::copy(dir.join("c/CDS/GAME.CUE"), dir.join("c/CDS/DISC2.CUE")).unwrap();

    // The options anywhere, and the image by its DOS path.
    run(&mut cpu, "MOUNT -t cdrom d C:\\CDS\\GAME.CUE -label MYDISC");
    assert_eq!(cpu.bus.disk.volume_label(D).as_deref(), Some("MYDISC"));
    run(&mut cpu, "MOUNT d -u");
    assert!(!cpu.bus.disk.is_mounted(D));

    // A wildcard makes a list, in natural order.
    run(&mut cpu, "MOUNT D C:\\CDS\\*.CUE");
    let info = cpu.bus.disk.drive_info(D).expect("mounted");
    assert_eq!(info.images.len(), 2);
    assert!(info.images[0].ends_with("DISC2.CUE"), "{:?}", info.images);
}

/// The discs the CHD files in tests/common/cdimage/chd were made from: an
/// ISO image, the data and audio tracks of `mixed_disc` (the audio's pregap
/// not in the files), and both tracks in one file with the audio's pregap in
/// it. Returns each CHD's name with the disc it was made from.
fn chd_sources(dir: &Path) -> Vec<(&'static str, std::path::PathBuf)> {
    let image = iso("TESTDISC", &files(&pattern(5000)));
    let sub = |name: &str| {
        let d = dir.join(name);
        fs::create_dir_all(&d).unwrap();
        d
    };
    fs::write(sub("iso").join("GAME.ISO"), &image).unwrap();
    let split = mixed_disc(&sub("split"), &image, 10);
    // As the sheet names it, for chdman, which minds the case.
    fs::rename(dir.join("split/Track2.bin"), dir.join("split/TRACK2.BIN")).unwrap();
    let one = sub("pregap");
    let data = mode1_2352(&image);
    let sectors = (data.len() / cdimage::RAW) as u32;
    let mut bin = data;
    bin.extend(cdimage::audio(150 + 30));
    fs::write(one.join("GAME.BIN"), bin).unwrap();
    let msf = |s: u32| format!("{:02}:{:02}:{:02}", s / 75 / 60, s / 75 % 60, s % 75);
    fs::write(
        one.join("GAME.CUE"),
        format!(
            "FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    \
             INDEX 00 {}\r\n    INDEX 01 {}\r\n",
            msf(sectors),
            msf(sectors + 150)
        ),
    )
    .unwrap();
    vec![("iso", dir.join("iso/GAME.ISO")), ("split", split), ("pregap", one.join("GAME.CUE"))]
}

/// Writes the discs of `chd_sources` to target/chd_sources, from which the
/// CHD files were made with MAME's chdman:
/// `chdman createcd -i target/chd_sources/NAME/GAME.CUE -o tests/common/cdimage/chd/NAME.chd`
/// (GAME.ISO for iso.chd).
#[test]
#[ignore]
fn write_chd_sources() {
    let dir = Path::new("target/chd_sources");
    let _ = fs::remove_dir_all(dir);
    chd_sources(dir);
}

#[cfg(feature = "chd")]
#[test]
fn chd_images_read_as_the_discs_they_were_made_from() {
    use rust_dos::cdrom::image::CdImage;
    use rust_dos::cdrom::{DATA_SECTOR, RAW_SECTOR};
    use rust_dos::diskimage::MemoryImage;
    let dir = scratch("chd");
    for (name, source) in chd_sources(&dir) {
        let chd_path = Path::new("tests/common/cdimage/chd").join(format!("{}.chd", name));
        let chd = CdImage::open(&chd_path).unwrap();
        let from_memory = CdImage::from_memory("GAME.CHD", MemoryImage::from(fs::read(&chd_path).unwrap())).unwrap();
        let source = CdImage::open(&source).unwrap();
        for image in [&chd, &from_memory] {
            let layout = |image: &CdImage| -> Vec<_> {
                image.tracks().iter().map(|t| (t.number, t.mode, t.pregap_start, t.start, t.end)).collect()
            };
            assert_eq!(layout(image), layout(&source), "{}", name);
            assert_eq!(image.leadout(), source.leadout());
            for lba in 0..source.leadout() {
                let (mut a, mut b) = ([0u8; RAW_SECTOR], [0u8; RAW_SECTOR]);
                image.read_raw(lba, &mut a).unwrap();
                source.read_raw(lba, &mut b).unwrap();
                assert!(a == b, "{}: sector {}", name, lba);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                image.read_audio(lba, &mut a).unwrap();
                source.read_audio(lba, &mut b).unwrap();
                assert!(a == b, "{}: audio of sector {}", name, lba);
                if !source.track_at(lba).unwrap().is_audio() {
                    let (mut a, mut b) = ([0u8; DATA_SECTOR], [0u8; DATA_SECTOR]);
                    image.read_data(lba, &mut a).unwrap();
                    source.read_data(lba, &mut b).unwrap();
                    assert!(a == b, "{}: data of sector {}", name, lba);
                }
            }
        }
    }
}

#[cfg(feature = "chd")]
#[test]
fn chd_images_mount_as_cd_drives() {
    let (mut cpu, dir) = machine("chd_mount");
    fs::copy("tests/common/cdimage/chd/split.chd", dir.join("game.chd")).unwrap();
    mount(&mut cpu, &dir.join("game.chd"));
    check_files(&mut cpu, &pattern(5000));
    let image = cpu.bus.disk.cd_image(D).unwrap();
    assert_eq!(image.tracks().len(), 2);
    assert!(image.tracks()[1].is_audio());
}
