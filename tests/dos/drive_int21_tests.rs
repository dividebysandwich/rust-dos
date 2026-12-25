use iced_x86::Register;
use rust_dos::cpu::{Cpu, CpuFlags};
use rust_dos::disk::{DriveKind, MountOptions};
use rust_dos::interrupts::int21;
use std::fs;
use std::path::PathBuf;

const DRIVE_A: u8 = 0;
const DRIVE_C: u8 = 2;
const DRIVE_D: u8 = 3;
const DTA: usize = 0x40000; // 4000:0000

/// Fresh directory tree under target/ with the given subdirectories.
fn scratch(name: &str, dirs: &[&str]) -> PathBuf {
    let base = PathBuf::from("target/test_drive_int21").join(name);
    let _ = fs::remove_dir_all(&base);
    for d in dirs {
        fs::create_dir_all(base.join(d)).unwrap();
    }
    base
}

fn opts(kind: DriveKind, label: Option<&str>) -> MountOptions {
    MountOptions {
        kind,
        label: label.map(str::to_string),
        read_only: false,
        ..Default::default()
    }
}

fn int21(cpu: &mut Cpu, ah: u8) {
    cpu.set_reg8(Register::AH, ah);
    int21::handle(cpu);
}

/// Put an ASCIIZ string at 2000:0000 and point DS:DX at it.
fn set_dsdx_string(cpu: &mut Cpu, s: &str) {
    let base = 0x20000;
    for (i, b) in s.bytes().chain(std::iter::once(0)).enumerate() {
        cpu.bus.write_8(base + i, b);
    }
    cpu.set_ds(0x2000);
    cpu.set_dx(0);
}

fn cf(cpu: &Cpu) -> bool {
    cpu.get_cpu_flag(CpuFlags::CF)
}

fn set_dta(cpu: &mut Cpu) {
    cpu.set_ds(0x4000);
    cpu.set_dx(0);
    int21(cpu, 0x1A);
}

fn dta_name(cpu: &Cpu) -> String {
    (0..13)
        .map(|i| cpu.bus.read_8(DTA + 0x1E + i))
        .take_while(|&b| b != 0)
        .map(|b| b as char)
        .collect()
}

fn get_cwd(cpu: &mut Cpu, dl: u8) -> Option<String> {
    cpu.set_reg8(Register::DL, dl);
    cpu.set_ds(0x3000);
    cpu.set_si(0);
    cpu.set_cpu_flag(CpuFlags::CF, false);
    int21(cpu, 0x47);
    if cf(cpu) {
        return None;
    }
    Some(
        (0..64)
            .map(|i| cpu.bus.read_8(0x30000 + i))
            .take_while(|&b| b != 0)
            .map(|b| b as char)
            .collect(),
    )
}

#[test]
fn drive_selection_and_per_drive_directories() {
    let base = scratch("select", &["c/CSUB", "d/DSUB"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(DRIVE_D, &base.join("d"), MountOptions::default(), false)
        .unwrap();

    cpu.set_reg8(Register::DL, DRIVE_D);
    int21(&mut cpu, 0x0E);
    assert_eq!(cpu.get_reg8(Register::AL), 26);
    assert_eq!(cpu.bus.disk.get_current_drive(), DRIVE_D);

    // Unmounted E: is refused
    cpu.set_reg8(Register::DL, 4);
    int21(&mut cpu, 0x0E);
    int21(&mut cpu, 0x19);
    assert_eq!(cpu.get_reg8(Register::AL), DRIVE_D);

    // CHDIR on C: while D: is current changes only C:'s directory
    set_dsdx_string(&mut cpu, "C:\\CSUB");
    int21(&mut cpu, 0x3B);
    assert!(!cf(&cpu));
    assert_eq!(cpu.bus.disk.get_current_drive(), DRIVE_D);
    assert_eq!(get_cwd(&mut cpu, 3).as_deref(), Some("CSUB"));
    assert_eq!(get_cwd(&mut cpu, 0).as_deref(), Some(""));

    set_dsdx_string(&mut cpu, "DSUB");
    int21(&mut cpu, 0x3B);
    assert!(!cf(&cpu));
    assert_eq!(get_cwd(&mut cpu, 4).as_deref(), Some("DSUB"));
    assert_eq!(get_cwd(&mut cpu, 3).as_deref(), Some("CSUB"));

    // Invalid drive: CF=1, AX=0Fh
    assert_eq!(get_cwd(&mut cpu, 6), None);
    assert_eq!(cpu.ax(), 0x0F);

    // Relative open resolves against D:'s directory
    fs::write(base.join("d/DSUB/FILE.TXT"), b"hi").unwrap();
    set_dsdx_string(&mut cpu, "D:FILE.TXT");
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x3D);
    assert!(!cf(&cpu));
}

#[test]
fn free_space_allocation_info_and_dpb() {
    let base = scratch("space", &["c", "a", "cd"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(
            DRIVE_A,
            &base.join("a"),
            opts(DriveKind::Floppy, None),
            false,
        )
        .unwrap();
    cpu.bus
        .mount_drive(
            DRIVE_D,
            &base.join("cd"),
            opts(DriveKind::CdRom, None),
            false,
        )
        .unwrap();

    cpu.set_reg8(Register::DL, 1); // A:
    int21(&mut cpu, 0x36);
    assert_eq!((cpu.ax(), cpu.cx(), cpu.dx(), cpu.bx()), (1, 512, 2847, 2847));

    // A file the guest writes shows at once. (One another program writes
    // shows within `HostDirCache::TRUST`, which the unit tests check on
    // their own clock.)
    set_dsdx_string(&mut cpu, "A:\\SAVE.DAT");
    cpu.set_cx(0);
    int21(&mut cpu, 0x3C);
    assert!(!cf(&cpu));
    let handle = cpu.ax();
    cpu.set_bx(handle);
    cpu.set_cx(1024);
    int21(&mut cpu, 0x40);
    assert_eq!((cf(&cpu), cpu.ax()), (false, 1024));
    cpu.set_bx(handle);
    int21(&mut cpu, 0x3E);
    assert!(!cf(&cpu));
    cpu.set_reg8(Register::DL, 1);
    int21(&mut cpu, 0x36);
    assert_eq!(cpu.bx(), 2845);

    cpu.set_reg8(Register::DL, 4); // D: CD-ROM
    int21(&mut cpu, 0x36);
    assert_eq!((cpu.bx(), cpu.cx()), (0, 2048));

    cpu.set_reg8(Register::DL, 3); // C: empty, the fake 1 GB
    int21(&mut cpu, 0x36);
    assert_eq!((cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()), (32, 65_518, 512, 65_518));

    cpu.set_reg8(Register::DL, 7); // G: not mounted
    int21(&mut cpu, 0x36);
    assert_eq!(cpu.ax(), 0xFFFF);

    // AH=1Ch: DS:BX -> media descriptor
    cpu.set_reg8(Register::DL, 1);
    int21(&mut cpu, 0x1C);
    let media = cpu.bus.read_8(cpu.get_physical_addr(cpu.ds(), cpu.bx()));
    assert_eq!((cpu.get_reg8(Register::AL), cpu.cx(), media), (1, 512, 0xF0));
    int21(&mut cpu, 0x1B); // default drive (C:)
    let media = cpu.bus.read_8(cpu.get_physical_addr(cpu.ds(), cpu.bx()));
    assert_eq!((cpu.get_reg8(Register::AL), media), (32, 0xF8));
    cpu.set_reg8(Register::DL, 7);
    int21(&mut cpu, 0x1C);
    assert_eq!(cpu.get_reg8(Register::AL), 0xFF);

    // AH=32h: DPB for C:, none for the CD-ROM or unmounted drives
    cpu.set_reg8(Register::DL, 3);
    int21(&mut cpu, 0x32);
    assert_eq!(cpu.get_reg8(Register::AL), 0);
    let dpb = cpu.get_physical_addr(cpu.ds(), cpu.bx());
    assert_eq!(cpu.bus.read_8(dpb), DRIVE_C);
    assert_eq!(cpu.bus.read_16(dpb + 2), 512);
    assert_eq!(cpu.bus.read_8(dpb + 0x17), 0xF8);
    for dl in [4, 7] {
        cpu.set_reg8(Register::DL, dl);
        int21(&mut cpu, 0x32);
        assert_eq!(cpu.get_reg8(Register::AL), 0xFF, "DL={}", dl);
    }
}

/// AH=36h for drive `dl`: (sectors per cluster, free clusters, bytes per
/// sector, total clusters).
fn disk_free(cpu: &mut Cpu, dl: u8) -> (u16, u16, u16, u16) {
    cpu.set_reg8(Register::DL, dl);
    int21(cpu, 0x36);
    (cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx())
}

/// Sierra's installer (Install/Setup Program 3.745) writes 16 KB to a test
/// file on the drive it installs to and calls a drive whose free space
/// doesn't drop compressed.
#[test]
fn hard_disk_free_space_drops_as_files_are_written() {
    let base = scratch("hd_space", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    assert_eq!(disk_free(&mut cpu, 3), (32, 65_518, 512, 65_518));

    set_dsdx_string(&mut cpu, "C:\\ISCMPRSD.$$$");
    cpu.set_cx(0);
    int21(&mut cpu, 0x3C);
    assert!(!cf(&cpu));
    let handle = cpu.ax();
    for _ in 0..4 {
        cpu.set_bx(handle);
        cpu.set_cx(0x1000);
        int21(&mut cpu, 0x40);
        assert_eq!((cf(&cpu), cpu.ax()), (false, 0x1000));
    }
    cpu.set_bx(handle);
    int21(&mut cpu, 0x3E);
    assert!(!cf(&cpu));
    assert_eq!(disk_free(&mut cpu, 3), (32, 65_517, 512, 65_518));

    set_dsdx_string(&mut cpu, "C:\\ISCMPRSD.$$$");
    int21(&mut cpu, 0x41);
    assert!(!cf(&cpu));
    assert_eq!(disk_free(&mut cpu, 3), (32, 65_518, 512, 65_518));
}

/// Perfect Assassin's installer multiplies AH=36h's AX, BX and CX and
/// refuses its LARGE install, 360,857,188 bytes, on a drive with less
/// free. An empty folder C: has room for it, and AH=1Ch and the DPB
/// count the same 1 GB disk.
#[test]
fn an_empty_hard_disk_takes_a_large_cd_install() {
    let base = scratch("hd_large", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    let (spc, free, bps, total) = disk_free(&mut cpu, 3);
    assert!(spc as u64 * free as u64 * bps as u64 >= 360_857_188);
    // A cluster of 16 KB, whose size 16-bit arithmetic holds.
    assert_eq!((spc, bps, total), (32, 512, 65_518));

    cpu.set_reg8(Register::DL, 3);
    int21(&mut cpu, 0x1C);
    assert_eq!((cpu.get_reg8(Register::AL), cpu.cx(), cpu.dx()), (32, 512, 65_518));

    rust_dos::dos_data::set_version(&mut cpu.bus, rust_dos::config::DosVersion::new(7, 10));
    cpu.set_es(0x3000);
    cpu.set_di(0);
    cpu.set_cx(0x3F);
    cpu.set_dx(3);
    cpu.set_ax(0x7302);
    int21::handle(&mut cpu);
    assert!(!cf(&cpu), "{:04X}", cpu.ax());
    // The DPB's free clusters (+1Fh) and highest cluster (+2Dh), past
    // its size word.
    let dword = |at: usize| cpu.bus.read_32(0x30000 + 2 + at);
    assert_eq!((dword(0x1F), dword(0x2D)), (65_518, 65_519));
}

/// A folder holding more than 512 MB still has 512 MB or more free: the
/// free space goes back up each time it would fall below 512 MB, and
/// AX=7303h tells the same.
#[test]
fn a_folder_past_512_mb_keeps_512_mb_free() {
    let base = scratch("hd_grow", &["c"]);
    // 640 MB, 40,000 clusters of 16 KB; sparse where the host allows.
    let file = fs::File::create(base.join("c/BIG.DAT")).unwrap();
    file.set_len(40_000 * 16384).unwrap();
    drop(file);
    let mut cpu = Cpu::new(base.join("c"));
    // 65,517 clusters less the 7,249 written past the first 32,751, the
    // most that are written before free space goes back up.
    assert_eq!(disk_free(&mut cpu, 3), (32, 58_268, 512, 65_518));

    rust_dos::dos_data::set_version(&mut cpu.bus, rust_dos::config::DosVersion::new(7, 10));
    set_dsdx_string(&mut cpu, "C:\\");
    cpu.set_es(0x3000);
    cpu.set_di(0);
    cpu.set_cx(0x2C);
    cpu.set_reg8(Register::AL, 0x03);
    int21(&mut cpu, 0x73);
    assert!(!cf(&cpu));
    let dword = |i: usize| cpu.bus.read_32(0x30000 + 4 + 4 * i);
    // Sectors per cluster, bytes per sector, free and total clusters.
    assert_eq!((dword(0), dword(1), dword(2), dword(3)), (32, 512, 58_268, 65_518));
}

/// Past 65,535 clusters AH=36h would count clusters of 32 KB, where a
/// 16 KB write may not show: the total stays at the 1 GB disk's 65,518
/// however much the folder holds.
#[test]
fn a_full_folder_still_shows_each_cluster_written() {
    let base = scratch("hd_full", &["c/GAMES"]);
    // 960 MB, 60,000 clusters, in a folder below the root.
    let file = fs::File::create(base.join("c/GAMES/BIG.DAT")).unwrap();
    file.set_len(60_000 * 16384).unwrap();
    drop(file);
    let mut cpu = Cpu::new(base.join("c"));
    // 65,517 clusters less the 27,250 of the 60,001 used (the file and its
    // folder) written past the first 32,751.
    assert_eq!(disk_free(&mut cpu, 3), (32, 38_267, 512, 65_518));

    set_dsdx_string(&mut cpu, "C:\\GAMES\\SAVE.DAT");
    cpu.set_cx(0);
    int21(&mut cpu, 0x3C);
    assert!(!cf(&cpu));
    let handle = cpu.ax();
    cpu.set_bx(handle);
    cpu.set_cx(0x4000);
    int21(&mut cpu, 0x40);
    assert_eq!((cf(&cpu), cpu.ax()), (false, 0x4000));
    cpu.set_bx(handle);
    int21(&mut cpu, 0x3E);
    assert_eq!(disk_free(&mut cpu, 3), (32, 38_266, 512, 65_518));
}

#[test]
fn ioctl_reports_drive_types() {
    let base = scratch("ioctl", &["c", "a", "cd"]);
    fs::write(base.join("cd/DATA.DAT"), b"x").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(
            DRIVE_A,
            &base.join("a"),
            opts(DriveKind::Floppy, None),
            false,
        )
        .unwrap();
    cpu.bus
        .mount_drive(
            DRIVE_D,
            &base.join("cd"),
            opts(DriveKind::CdRom, None),
            false,
        )
        .unwrap();

    let removable = |cpu: &mut Cpu, bl: u8| {
        cpu.set_reg8(Register::BL, bl);
        cpu.set_reg8(Register::AL, 0x08);
        int21(cpu, 0x44);
        (cf(cpu), cpu.ax())
    };
    assert_eq!(removable(&mut cpu, 1), (false, 0)); // A: floppy
    assert_eq!(removable(&mut cpu, 3), (false, 1)); // C: fixed
    assert_eq!(removable(&mut cpu, 0), (false, 1)); // default = C:
    assert_eq!(removable(&mut cpu, 4), (true, 1)); // D: CD-ROM (unsupported)
    assert_eq!(removable(&mut cpu, 7), (true, 0x0F)); // invalid

    let remote = |cpu: &mut Cpu, bl: u8| {
        cpu.set_reg8(Register::BL, bl);
        cpu.set_reg8(Register::AL, 0x09);
        int21(cpu, 0x44);
        (cf(cpu), cpu.dx())
    };
    assert_eq!(remote(&mut cpu, 3), (false, 0x0802));
    assert_eq!(remote(&mut cpu, 4), (false, 0x1000));
    assert!(remote(&mut cpu, 7).0);

    // Device info for a file handle carries its drive number, and bit 6
    // set until the file is written, as on MS-DOS 7.10
    set_dsdx_string(&mut cpu, "D:\\DATA.DAT");
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x3D);
    assert!(!cf(&cpu));
    cpu.set_bx(cpu.ax());
    cpu.set_reg8(Register::AL, 0x00);
    int21(&mut cpu, 0x44);
    assert_eq!(cpu.dx(), 0x40 | DRIVE_D as u16);
}

#[test]
fn generic_ioctl_describes_floppies_and_hard_disks() {
    let base = scratch("ioctl_params", &["c", "a", "cd"]);
    let mut cpu = Cpu::new(base.join("c"));
    // No type given: A: is a floppy all the same.
    cpu.bus
        .mount_drive(DRIVE_A, &base.join("a"), opts(DriveKind::HardDisk, Some("disk1")), false)
        .unwrap();
    cpu.bus
        .mount_drive(DRIVE_D, &base.join("cd"), opts(DriveKind::CdRom, None), false)
        .unwrap();

    let block = 0x50000;
    let ioctl = |cpu: &mut Cpu, bl: u8, cx: u16| {
        for i in 0..0x40 {
            cpu.bus.write_8(block + i, 0xAA);
        }
        cpu.set_ds(0x5000);
        cpu.set_dx(0);
        cpu.set_reg8(Register::BL, bl);
        cpu.set_cx(cx);
        cpu.set_reg8(Register::AL, 0x0D);
        int21(cpu, 0x44);
        (cf(cpu), cpu.ax())
    };
    let bytes = |cpu: &Cpu, at: usize, len: usize| (0..len).map(|i| cpu.bus.read_8(block + at + i)).collect::<Vec<u8>>();

    // Get Device Parameters: a 1.44 MB diskette drive
    assert_eq!(ioctl(&mut cpu, 1, 0x0860), (false, 0));
    assert_eq!(cpu.bus.read_8(block), 0xAA); // special functions untouched
    assert_eq!(cpu.bus.read_8(block + 1), 0x07);
    // Removable, with a change line, as the BIOS's INT 13h AH=15h says
    assert_eq!((cpu.bus.read_16(block + 2), cpu.bus.read_16(block + 4)), (2, 80));
    assert_eq!(cpu.bus.read_16(block + 7), 512);
    assert_eq!(cpu.bus.read_8(block + 9), 1); // sectors per cluster
    assert_eq!(cpu.bus.read_16(block + 0x0F), 2880); // total sectors
    assert_eq!(cpu.bus.read_8(block + 0x11), 0xF0);
    assert_eq!((cpu.bus.read_16(block + 0x14), cpu.bus.read_16(block + 0x16)), (18, 2));

    // A fixed disk, whose sector count needs the 32-bit field
    assert_eq!(ioctl(&mut cpu, 3, 0x0860), (false, 0));
    assert_eq!((cpu.bus.read_8(block + 1), cpu.bus.read_16(block + 2)), (0x05, 1));
    assert_eq!((cpu.bus.read_16(block + 0x0F), cpu.bus.read_8(block + 0x11)), (0, 0xF8));
    assert!(cpu.bus.read_32(block + 0x1C) > 0xFFFF);
    // MS-DOS copies the BPB through its 32-bit sector count and no
    // further: the 6 reserved bytes after it and the track layout are
    // the caller's. Sierra's setup passes a block of 36 bytes, with its
    // saved BP right after it.
    assert_eq!(bytes(&cpu, 0x20, 0x20), [0xAA; 0x20]);

    // Get Media ID: the volume label and a FAT12 file system
    assert_eq!(ioctl(&mut cpu, 1, 0x0866), (false, 0));
    assert_eq!(cpu.bus.read_16(block), 0);
    assert_eq!(bytes(&cpu, 6, 19), b"DISK1      FAT12   ");
    assert_eq!(ioctl(&mut cpu, 0, 0x0866), (false, 0)); // default = C:
    assert_eq!(bytes(&cpu, 0x11, 8), b"FAT16   ");
    let c_serial = cpu.bus.read_32(block + 2);
    ioctl(&mut cpu, 1, 0x0866);
    assert_ne!(cpu.bus.read_32(block + 2), c_serial);

    // CD-ROMs are redirector drives; unmounted drives are invalid
    assert_eq!(ioctl(&mut cpu, 4, 0x0860), (true, 0x01));
    assert_eq!(ioctl(&mut cpu, 7, 0x0860), (true, 0x0F));
}

#[test]
fn read_only_drives_reject_writes() {
    let base = scratch("readonly", &["c", "cd", "ro"]);
    fs::write(base.join("cd/DATA.DAT"), b"cd").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(
            DRIVE_D,
            &base.join("cd"),
            opts(DriveKind::CdRom, None),
            false,
        )
        .unwrap();
    let ro = MountOptions {
        read_only: true,
        ..Default::default()
    };
    cpu.bus.mount_drive(4, &base.join("ro"), ro, false).unwrap();

    for name in ["D:\\NEW.TXT", "E:\\NEW.TXT"] {
        set_dsdx_string(&mut cpu, name);
        cpu.set_cx(0);
        int21(&mut cpu, 0x3C);
        assert!(cf(&cpu), "{}", name);
        assert_eq!(cpu.ax(), 0x05);
    }

    set_dsdx_string(&mut cpu, "D:\\DATA.DAT");
    cpu.set_reg8(Register::AL, 0x01);
    int21(&mut cpu, 0x3D);
    assert_eq!((cf(&cpu), cpu.ax()), (true, 0x05));

    // Read/write open is downgraded; the write then fails with CF set
    cpu.set_reg8(Register::AL, 0x02);
    int21(&mut cpu, 0x3D);
    assert!(!cf(&cpu));
    cpu.set_bx(cpu.ax());
    cpu.set_cx(1);
    int21(&mut cpu, 0x40);
    assert_eq!((cf(&cpu), cpu.ax()), (true, 0x05));

    set_dsdx_string(&mut cpu, "D:\\NEWDIR");
    int21(&mut cpu, 0x39);
    assert_eq!((cf(&cpu), cpu.ax()), (true, 0x05));

    set_dsdx_string(&mut cpu, "D:\\DATA.DAT");
    cpu.set_reg8(Register::AL, 0x00);
    int21(&mut cpu, 0x43);
    assert!(!cf(&cpu));
    assert_eq!(cpu.cx() & 0x01, 0x01);

    assert_eq!(fs::read(base.join("cd/DATA.DAT")).unwrap(), b"cd");
    assert!(!base.join("cd/NEW.TXT").exists());
    assert!(!base.join("ro/NEW.TXT").exists());
}

#[test]
fn find_next_stays_on_the_searched_drive() {
    let base = scratch("findnext", &["c", "d"]);
    for f in ["C1.TXT", "C2.TXT", "C3.TXT"] {
        fs::write(base.join("c").join(f), b"c").unwrap();
    }
    for f in ["D1.TXT", "D2.TXT"] {
        fs::write(base.join("d").join(f), b"d").unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(DRIVE_D, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    set_dta(&mut cpu);

    set_dsdx_string(&mut cpu, "D:*.*");
    cpu.set_cx(0x10);
    int21(&mut cpu, 0x4E);
    assert!(!cf(&cpu));
    assert_eq!(cpu.bus.read_8(DTA), 4); // D: (1-based)
    let mut names = vec![dta_name(&cpu)];

    // Switching the current drive must not redirect FindNext
    cpu.set_reg8(Register::DL, DRIVE_C);
    int21(&mut cpu, 0x0E);
    loop {
        int21(&mut cpu, 0x4F);
        if cf(&cpu) {
            break;
        }
        names.push(dta_name(&cpu));
    }
    assert_eq!(names, ["D1.TXT", "D2.TXT"]);

    // "C:*.*" used to store "C" as the directory and lose FindNext
    set_dsdx_string(&mut cpu, "C:*.*");
    cpu.set_cx(0x10);
    int21(&mut cpu, 0x4E);
    assert!(!cf(&cpu));
    let mut names = vec![dta_name(&cpu)];
    loop {
        int21(&mut cpu, 0x4F);
        if cf(&cpu) {
            break;
        }
        names.push(dta_name(&cpu));
    }
    assert_eq!(names, ["C1.TXT", "C2.TXT", "C3.TXT"]);
}

#[test]
fn volume_labels_are_per_drive() {
    let base = scratch("labels", &["c", "a"]);
    fs::write(base.join("c/RUSTDOS"), b"not a label").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(
            DRIVE_A,
            &base.join("a"),
            opts(DriveKind::Floppy, Some("mydisk")),
            false,
        )
        .unwrap();
    set_dta(&mut cpu);

    set_dsdx_string(&mut cpu, "A:*.*");
    cpu.set_cx(0x08);
    int21(&mut cpu, 0x4E);
    assert!(!cf(&cpu));
    assert_eq!(dta_name(&cpu), "MYDISK");
    assert_eq!(cpu.bus.read_8(DTA + 21), 0x08);

    // A plain file that happens to be called RUSTDOS is just a file
    set_dsdx_string(&mut cpu, "C:RUSTDOS");
    cpu.set_cx(0x00);
    int21(&mut cpu, 0x4E);
    assert!(!cf(&cpu));
    assert_eq!(dta_name(&cpu), "RUSTDOS");
    assert_eq!(cpu.bus.read_8(DTA + 21), 0x20);
}

#[test]
fn fcb_search_honors_drive_byte_and_extended_fcbs() {
    let base = scratch("fcb", &["c", "a"]);
    fs::write(base.join("a/GAME.EXE"), b"x").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(
            DRIVE_A,
            &base.join("a"),
            opts(DriveKind::Floppy, Some("DISK1")),
            false,
        )
        .unwrap();
    set_dta(&mut cpu);

    let fcb = 0x50000;
    let write_fcb = |cpu: &mut Cpu, at: usize, drive: u8| {
        cpu.bus.write_8(at, drive);
        for i in 0..11 {
            cpu.bus.write_8(at + 1 + i, b'?');
        }
    };

    write_fcb(&mut cpu, fcb, 1); // A:
    cpu.set_ds(0x5000);
    cpu.set_dx(0);
    int21(&mut cpu, 0x11);
    assert_eq!(cpu.get_reg8(Register::AL), 0);
    assert_eq!(cpu.bus.read_8(DTA), 1);
    let name: Vec<u8> = (1..12).map(|i| cpu.bus.read_8(DTA + i)).collect();
    assert_eq!(name, b"GAME    EXE");
    // The drive byte and the file's directory entry: size at 1Dh.
    assert_eq!(cpu.bus.read_32(DTA + 0x1D), 1);
    assert_ne!(cpu.bus.read_16(DTA + 0x19), 0, "the date");
    // Only one file: the next search finds nothing.
    int21(&mut cpu, 0x12);
    assert_eq!(cpu.get_reg8(Register::AL), 0xFF);

    write_fcb(&mut cpu, fcb, 6); // F: not mounted
    int21(&mut cpu, 0x11);
    assert_eq!(cpu.get_reg8(Register::AL), 0xFF);

    // Extended FCB asking for the volume label of A:
    cpu.bus.write_8(fcb, 0xFF);
    for i in 1..6 {
        cpu.bus.write_8(fcb + i, 0);
    }
    cpu.bus.write_8(fcb + 6, 0x08);
    write_fcb(&mut cpu, fcb + 7, 1);
    int21(&mut cpu, 0x11);
    assert_eq!(cpu.get_reg8(Register::AL), 0);
    assert_eq!(cpu.bus.read_8(DTA), 0xFF);
    assert_eq!(cpu.bus.read_8(DTA + 6), 0x08);
    assert_eq!(cpu.bus.read_8(DTA + 7), 1);
    let label: Vec<u8> = (8..19).map(|i| cpu.bus.read_8(DTA + i)).collect();
    assert_eq!(label, b"DISK1      ");
}

#[test]
fn parse_filename_handles_drive_prefixes() {
    let base = scratch("parse", &["c", "d"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(DRIVE_D, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    let fcb = 0x30000;

    let parse = |cpu: &mut Cpu, text: &str, al: u8| {
        for (i, b) in text.bytes().chain(std::iter::once(0)).enumerate() {
            cpu.bus.write_8(0x20000 + i, b);
        }
        cpu.set_ds(0x2000);
        cpu.set_si(0);
        cpu.set_es(0x3000);
        cpu.set_di(0);
        cpu.set_reg8(Register::AL, al);
        int21(cpu, 0x29);
        cpu.get_reg8(Register::AL)
    };

    assert_eq!(parse(&mut cpu, "D:TEST.TXT", 0), 0);
    assert_eq!(cpu.bus.read_8(fcb), 4);
    let name: Vec<u8> = (1..12).map(|i| cpu.bus.read_8(fcb + i)).collect();
    assert_eq!(name, b"TEST    TXT");
    assert_eq!(cpu.si(), 10);

    assert_eq!(parse(&mut cpu, "E:X.Y", 0), 0xFF);

    // AL bit 1: keep the existing drive byte when none is given
    cpu.bus.write_8(fcb, 5);
    parse(&mut cpu, "NAME.EXT", 0x02);
    assert_eq!(cpu.bus.read_8(fcb), 5);
    parse(&mut cpu, "NAME.EXT", 0x00);
    assert_eq!(cpu.bus.read_8(fcb), 0);
}

#[test]
#[cfg(feature = "gravis-patches")]
fn the_ultrasound_patches_are_on_a_drive_of_their_own() {
    let base = scratch("ultrasnd", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    let ultradir = cpu.get_env("ULTRADIR").unwrap().to_string();
    assert_eq!(ultradir, "X:\\ULTRASND");
    set_dta(&mut cpu);

    // The patches, where a game looks for them.
    set_dsdx_string(&mut cpu, &format!("{}\\MIDI\\*.PAT", ultradir));
    cpu.set_cx(0);
    int21(&mut cpu, 0x4E);
    assert!(!cf(&cpu));
    assert_eq!(cpu.bus.read_8(DTA + 0x15), 0x21); // read-only
    let mut names = vec![dta_name(&cpu)];
    loop {
        int21(&mut cpu, 0x4F);
        if cf(&cpu) {
            break;
        }
        names.push(dta_name(&cpu));
    }
    let patches = rust_dos::gus::builtin::FILES.iter().filter(|(p, _)| p.ends_with(".PAT")).count();
    assert_eq!(names.len(), patches);
    assert!(names.iter().any(|n| n == "ACPIANO.PAT"));

    // Read one from its directory; read/write opens are read-only.
    set_dsdx_string(&mut cpu, "X:\\ULTRASND\\MIDI");
    int21(&mut cpu, 0x3B);
    assert!(!cf(&cpu));
    set_dsdx_string(&mut cpu, "X:ACPIANO.PAT");
    cpu.set_reg8(Register::AL, 0x02);
    int21(&mut cpu, 0x3D);
    assert!(!cf(&cpu));
    let handle = cpu.ax();
    cpu.set_bx(handle);
    cpu.set_cx(12);
    cpu.set_ds(0x5000);
    cpu.set_dx(0);
    int21(&mut cpu, 0x3F);
    assert!(!cf(&cpu));
    assert_eq!(cpu.ax(), 12);
    let magic: Vec<u8> = (0..12).map(|i| cpu.bus.read_8(0x50000 + i)).collect();
    assert_eq!(magic, b"GF1PATCH110\0");
    cpu.set_bx(handle);
    cpu.set_cx(1);
    int21(&mut cpu, 0x40);
    assert!(cf(&cpu));
    assert_eq!(cpu.ax(), 0x05);

    set_dsdx_string(&mut cpu, "X:NEW.PAT");
    cpu.set_cx(0);
    int21(&mut cpu, 0x3C);
    assert!(cf(&cpu));
    assert_eq!(cpu.ax(), 0x05);
}

fn keys(cpu: &mut Cpu, text: &[u8]) {
    for &b in text {
        cpu.bus.keyboard_buffer.push_back(b as u16);
    }
}

/// INT 21h AH=0Ah into the buffer at 2000:0000 of `max` characters: the
/// line if Enter came, None while it waits for keys.
fn buffered_input(cpu: &mut Cpu, max: u8) -> Option<Vec<u8>> {
    cpu.bus.write_8(0x20000, max);
    cpu.set_ds(0x2000);
    cpu.set_dx(0);
    int21(cpu, 0x0A);
    if std::mem::take(&mut cpu.hle_retry) {
        return None;
    }
    let len = cpu.bus.read_8(0x20001) as usize;
    assert_eq!(cpu.bus.read_8(0x20002 + len), 0x0D, "the line ends in CR");
    Some((0..len).map(|i| cpu.bus.read_8(0x20002 + i)).collect())
}

#[test]
fn buffered_input_edits_a_line_and_waits_for_enter() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    keys(&mut cpu, b"ab\x08c\r");
    assert_eq!(buffered_input(&mut cpu, 10).as_deref(), Some(&b"ac"[..]));

    // It waits for the keys, keeping what was typed.
    assert_eq!(buffered_input(&mut cpu, 10), None);
    keys(&mut cpu, b"x");
    assert_eq!(buffered_input(&mut cpu, 10), None);
    cpu.bus.keyboard_buffer.push_back(0x4800); // Up: not typed
    keys(&mut cpu, b"y\r");
    assert_eq!(buffered_input(&mut cpu, 10).as_deref(), Some(&b"xy"[..]));

    // At most max - 1 characters; Esc starts again.
    keys(&mut cpu, b"abcd\r");
    assert_eq!(buffered_input(&mut cpu, 3).as_deref(), Some(&b"ab"[..]));
    keys(&mut cpu, b"old\x1Bnew\r");
    assert_eq!(buffered_input(&mut cpu, 10).as_deref(), Some(&b"new"[..]));
}

#[test]
fn reading_the_console_reads_whole_lines() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_ds(0x2000);
    cpu.set_dx(0);
    let read = |cpu: &mut Cpu, count: u16| {
        cpu.set_bx(0);
        cpu.set_cx(count);
        int21(cpu, 0x3F);
        if std::mem::take(&mut cpu.hle_retry) {
            return None;
        }
        Some((0..cpu.ax() as usize).map(|i| cpu.bus.read_8(0x20000 + i)).collect::<Vec<u8>>())
    };
    assert_eq!(read(&mut cpu, 10), None, "it waits for a line");
    keys(&mut cpu, b"hi\r");
    assert_eq!(read(&mut cpu, 1).as_deref(), Some(&b"h"[..]));
    assert_eq!(read(&mut cpu, 10).as_deref(), Some(&b"i\r\n"[..]));
    assert_eq!(read(&mut cpu, 10), None);
}

#[test]
fn long_file_name_calls_fail() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_cpu_flag(CpuFlags::CF, false);
    cpu.set_ax(0x716C);
    int21::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x7100);
    assert!(cf(&cpu));
}

/// Put an FCB for `name` (drive, 8.3 name) at 3000:0000 and point DS:DX at
/// it.
fn set_fcb(cpu: &mut Cpu, drive: u8, name: &[u8; 11]) {
    let fcb = 0x30000;
    cpu.bus.load_bytes(fcb, &[0; 0x25]);
    cpu.bus.write_8(fcb, drive);
    cpu.bus.load_bytes(fcb + 1, name);
    cpu.set_ds(0x3000);
    cpu.set_dx(0);
}

const FCB: usize = 0x30000;

fn fcb_file_functions_on(cpu: &mut Cpu, drive: u8) {
    set_dta(cpu);
    cpu.set_ds(0x3000);
    // Create SAVE.DAT, write two records of 128 bytes and a third with a
    // record size of 16, and close it.
    set_fcb(cpu, drive, b"SAVE    DAT");
    int21(cpu, 0x16);
    assert_eq!(cpu.get_al(), 0, "created");
    assert_eq!(cpu.bus.read_16(FCB + 0x0E), 128, "records of 128 bytes");
    for record in 0..2u8 {
        cpu.bus.load_bytes(DTA, &[record + 1; 128]);
        int21(cpu, 0x15);
        assert_eq!(cpu.get_al(), 0);
    }
    assert_eq!(cpu.bus.read_8(FCB + 0x20), 2, "the next record");
    assert_eq!(cpu.bus.read_32(FCB + 0x10), 256, "the file's size");
    int21(cpu, 0x10);
    assert_eq!(cpu.get_al(), 0);

    // Its size in records, then open it and read record 1 at random.
    set_fcb(cpu, drive, b"SAVE    DAT");
    cpu.bus.write_16(FCB + 0x0E, 64);
    int21(cpu, 0x23);
    assert_eq!(cpu.bus.read_32(FCB + 0x21) & 0xFF_FFFF, 4);
    int21(cpu, 0x0F);
    assert_eq!(cpu.get_al(), 0);
    cpu.bus.write_32(FCB + 0x21, 1);
    int21(cpu, 0x21);
    assert_eq!(cpu.get_al(), 0);
    assert_eq!(cpu.bus.read_8(DTA), 2);
    // A block of three records from record 1: two are there.
    cpu.bus.write_32(FCB + 0x21, 1);
    cpu.set_cx(3);
    int21(cpu, 0x27);
    assert_eq!((cpu.get_al(), cpu.cx()), (1, 1));
    // Past the end, a sequential read finds nothing.
    int21(cpu, 0x14);
    assert_eq!(cpu.get_al(), 1);
    int21(cpu, 0x10);

    // Rename it ('?' keeps the old name's character there, a blank past
    // its end), and delete it with a wildcard.
    set_fcb(cpu, drive, b"SAVE    DAT");
    cpu.bus.load_bytes(FCB + 0x11, b"??ME????BAK");
    int21(cpu, 0x17);
    assert_eq!(cpu.get_al(), 0);
    set_fcb(cpu, drive, b"SAME????BAK");
    int21(cpu, 0x0F);
    assert_eq!(cpu.get_al(), 0xFF, "a name with wildcards doesn't open");
    set_fcb(cpu, drive, b"SAME    BAK");
    int21(cpu, 0x0F);
    assert_eq!((cpu.get_al(), cpu.bus.read_32(FCB + 0x10)), (0, 256));
    int21(cpu, 0x10);
    set_fcb(cpu, drive, b"S???????BAK");
    int21(cpu, 0x13);
    assert_eq!(cpu.get_al(), 0);
    int21(cpu, 0x13);
    assert_eq!(cpu.get_al(), 0xFF);
}

#[test]
fn fcb_file_functions_work_on_host_directories() {
    let base = scratch("fcb_files", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    fcb_file_functions_on(&mut cpu, 0);
    assert!(!base.join("c/SAME.BAK").exists() && !base.join("c/SAVE.DAT").exists());
}

/// 1830: Railroads & Robber Barons looks for each of its save slots, and
/// asks for FFFFh paragraphs to learn the largest free block, many times
/// a second on its menus. Each kind of failure is logged the first few
/// times, the last of them saying so; another file or size still gets
/// its own lines, and the next program starts counting again.
#[test]
fn repeated_dos_failures_are_logged_a_few_times() {
    let base = scratch("repeated_failures", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = lines.clone();
    cpu.bus.log_hook = Some(Box::new(move |line: &str| {
        log.borrow_mut().push(line.to_string())
    }));
    set_dta(&mut cpu);
    for _ in 0..100 {
        set_dsdx_string(&mut cpu, "GAME0.SAV");
        cpu.set_cx(0);
        int21(&mut cpu, 0x4E);
        assert!(cf(&cpu));
        cpu.set_bx(0xFFFF);
        int21(&mut cpu, 0x48);
        assert!(cf(&cpu));
    }
    set_dsdx_string(&mut cpu, "GAME1.SAV");
    int21(&mut cpu, 0x4E);
    std::fs::write(base.join("c/NEXT.COM"), [0xC3]).unwrap();
    assert!(cpu.load_executable("NEXT.COM", None));
    set_dta(&mut cpu);
    set_dsdx_string(&mut cpu, "GAME0.SAV");
    cpu.set_cx(0);
    int21(&mut cpu, 0x4E);
    cpu.bus.log_hook = None;
    let lines = lines.take();
    let of = |text: &str| lines.iter().filter(|l| l.contains(text)).count();
    assert_eq!(of("Pattern='GAME0.SAV'"), 8 + 1, "{lines:?}");
    assert_eq!(of("Alloc FFFF paras failed"), 8, "{lines:?}");
    assert_eq!(of("(not logging more)"), 2, "{lines:?}");
    assert_eq!(of("Pattern='GAME1.SAV'"), 1, "{lines:?}");
}

/// A name that ends in a slash or backslash has an empty last name, and
/// MS-DOS 6.22 refuses it with path not found (03h) in create (3Ch, 5Bh,
/// 6Ch), open (3Dh), attributes (43h), delete (41h) and find first
/// (4Eh), whatever the name before the slash is, and makes nothing: a
/// probe of these calls in 86Box. PKUNZIP creates a ZIP's folder entry
/// ("DATA/") as a file, expects the error and makes the folder; Dominus's
/// installer fails when the create makes a file instead.
#[test]
fn a_name_ending_in_a_slash_is_path_not_found() {
    let base = scratch("trailing_slash", &["c/EXD"]);
    fs::write(base.join("c/EXF.TXT"), b"file").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    set_dta(&mut cpu);
    let names = [
        r"C:\NEWD\",
        "C:/NEWD/",
        r"NEWD\",
        r"C:\EXD\",
        r"C:\EXF.TXT\",
        r"C:\EXD\NEWF.TXT\",
    ];
    for name in names {
        for ah in [0x3C, 0x3D, 0x5B, 0x6C, 0x43, 0x41, 0x4E] {
            set_dsdx_string(&mut cpu, name);
            cpu.set_si(0);
            cpu.set_cx(0x16);
            cpu.set_bx(0x0002);
            // 43h AL=00h: get the attributes. 6Ch takes the name at DS:SI
            // and DX=11h: open or create.
            cpu.set_reg8(Register::AL, 0);
            if ah == 0x6C {
                cpu.set_dx(0x11);
            }
            cpu.set_cpu_flag(CpuFlags::CF, false);
            int21(&mut cpu, ah);
            assert!(cf(&cpu), "AH={ah:02X} {name}");
            assert_eq!(cpu.ax(), 0x03, "AH={ah:02X} {name}");
        }
    }
    let mut left: Vec<_> = fs::read_dir(base.join("c"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["EXD", "EXF.TXT"]);
    assert!(base.join("c/EXD").is_dir());
    assert_eq!(fs::read(base.join("c/EXF.TXT")).unwrap(), b"file");
    assert_eq!(fs::read_dir(base.join("c/EXD")).unwrap().count(), 0);

    // A root is a folder's name: its attributes are a folder's.
    set_dsdx_string(&mut cpu, r"C:\");
    cpu.set_reg8(Register::AL, 0);
    int21(&mut cpu, 0x43);
    assert!(!cf(&cpu));
    assert_eq!(cpu.cx() & 0x10, 0x10);

    // PKUNZIP's order: the folder entry fails, MKDIR makes the folder,
    // and the files go into it.
    set_dsdx_string(&mut cpu, "C:/DOMINUS/");
    int21(&mut cpu, 0x39);
    assert!(cf(&cpu));
    set_dsdx_string(&mut cpu, "C:/DOMINUS");
    int21(&mut cpu, 0x39);
    assert!(!cf(&cpu));
    set_dsdx_string(&mut cpu, "C:/DOMINUS/DATA/");
    cpu.set_cx(0);
    int21(&mut cpu, 0x3C);
    assert!(cf(&cpu));
    assert_eq!(cpu.ax(), 0x03);
    set_dsdx_string(&mut cpu, "C:/DOMINUS/DATA");
    int21(&mut cpu, 0x39);
    assert!(!cf(&cpu));
    set_dsdx_string(&mut cpu, "C:/DOMINUS/DATA/INTERTXT.COM");
    cpu.set_cx(0);
    int21(&mut cpu, 0x3C);
    assert!(!cf(&cpu));
    assert!(base.join("c/DOMINUS/DATA/INTERTXT.COM").is_file());
}

/// What each call answers for a root, a folder, a file, a file used as a
/// folder and a name in a missing folder, as MS-DOS 6.22 answers them in
/// 86Box (A: there, C: here): `Ok(ax)` for CF clear, `Err(ax)` for CF
/// set. The current directory is the root. Delete (41h) of a root and
/// get attributes (4300h) of a name in a missing folder are 05h and 03h,
/// where another folder and a name in a folder that is there are 02h.
#[test]
fn file_calls_answer_as_ms_dos_does() {
    let base = scratch("ms_dos_codes", &["c/EXD"]);
    fs::write(base.join("c/EXF.TXT"), b"file").unwrap();
    fs::write(base.join("c/EXD/IN.TXT"), b"in").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    let roots = [r"C:\", r"\", "C:.", r"C:\.", r"C:\EXD\.."];
    let folders = [r"C:\EXD", r"C:\EXD\.", "EXD"];
    let elsewhere = [r"C:\EXF.TXT\X", r"C:\NEWD\X.TXT", r"C:\NEWD\SUB\X.TXT"];
    let mut cases: Vec<(u16, &str, Result<u16, u16>)> = Vec::new();
    for name in roots {
        cases.push((0x5B00, name, Err(0x05)));
        cases.push((0x4100, name, Err(0x05)));
        cases.push((0x4300, name, Ok(0x10)));
        cases.push((0x4301, name, Err(0x05)));
    }
    for name in [r"C:\", r"\", "C:.", r"C:\."] {
        cases.push((0x3900, name, Err(0x05)));
        cases.push((0x3A00, name, Err(0x10)));
    }
    for name in folders {
        cases.push((0x5B00, name, Err(0x05)));
        cases.push((0x3900, name, Err(0x05)));
        cases.push((0x4100, name, Err(0x02)));
        cases.push((0x4300, name, Ok(0x10)));
    }
    for name in elsewhere {
        for call in [0x5B00, 0x3900, 0x3A00, 0x4100, 0x4300, 0x4301] {
            cases.push((call, name, Err(0x03)));
        }
    }
    for name in [r"C:\EXF.TXT", r"C:\EXD\IN.TXT"] {
        cases.push((0x3900, name, Err(0x05)));
        cases.push((0x3A00, name, Err(0x05)));
        cases.push((0x5B00, name, Err(0x50)));
        cases.push((0x4300, name, Ok(0x20)));
    }
    for call in [0x4100, 0x4300, 0x4301] {
        cases.push((call, r"C:\NEWF.TXT", Err(0x02)));
    }
    for (call, name, want) in cases {
        set_dsdx_string(&mut cpu, name);
        cpu.set_ax(call);
        cpu.set_cx(0x20);
        cpu.set_cpu_flag(CpuFlags::CF, false);
        int21::handle(&mut cpu);
        let got = if cf(&cpu) {
            Err(cpu.ax())
        } else {
            Ok(cpu.ax())
        };
        assert_eq!(got, want, "AX={call:04X} {name}");
        if call == 0x4300 && !cf(&cpu) {
            assert_eq!(cpu.cx(), cpu.ax(), "AX={call:04X} {name}");
        }
    }

    // TRUENAME keeps a slash that ends the name and returns AX=005Ch.
    for (name, want) in [
        (r"C:\NEWD\", r"C:\NEWD\"),
        (r"NEWD\", r"C:\NEWD\"),
        ("C:/NEWD/", r"C:\NEWD\"),
        (r"C:\EXF.TXT\", r"C:\EXF.TXT\"),
        (r"C:\EXD\.", r"C:\EXD"),
        (r"C:\EXD\..", r"C:\"),
        (r"C:\", r"C:\"),
    ] {
        set_dsdx_string(&mut cpu, name);
        cpu.set_si(0);
        cpu.set_es(0x3000);
        cpu.set_reg16(Register::DI, 0);
        cpu.set_ax(0x6000);
        int21::handle(&mut cpu);
        assert!(!cf(&cpu), "{name}");
        assert_eq!(cpu.ax(), 0x005C, "{name}");
        let got: String = (0..128)
            .map(|i| cpu.bus.read_8(0x30000 + i))
            .take_while(|&b| b != 0)
            .map(|b| b as char)
            .collect();
        assert_eq!(got, want);
    }

    // Rename (56h), from DS:DX to ES:DI.
    for (from, to, want) in [
        (r"C:\EXF.TXT\", r"C:\NEW.TXT", 0x03),
        (r"C:\EXF.TXT", r"C:\NEW.TXT\", 0x03),
        (r"C:\EXF.TXT", r"C:\NEWD\", 0x03),
        (r"C:\EXD\", r"C:\EXD2", 0x03),
        (r"C:\EXD", r"C:\EXD2\", 0x03),
        (r"C:\NEWD\X.TXT", r"C:\NEW.TXT", 0x03),
        (r"C:\EXF.TXT", r"C:\NEWD\NEW.TXT", 0x03),
        (r"C:\EXF.TXT", r"C:\", 0x05),
        (r"C:\MISSING.TXT", r"C:\NEW.TXT", 0x02),
        (r"C:\EXF.TXT", r"C:\EXD", 0x05),
    ] {
        set_dsdx_string(&mut cpu, from);
        for (i, b) in to.bytes().chain(std::iter::once(0)).enumerate() {
            cpu.bus.write_8(0x30000 + i, b);
        }
        cpu.set_es(0x3000);
        cpu.set_reg16(Register::DI, 0);
        cpu.set_ax(0x5600);
        int21::handle(&mut cpu);
        assert!(cf(&cpu), "{from} -> {to}");
        assert_eq!(cpu.ax(), want, "{from} -> {to}");
    }

    let mut left: Vec<_> = fs::read_dir(base.join("c"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["EXD", "EXF.TXT"]);
    assert_eq!(fs::read(base.join("c/EXF.TXT")).unwrap(), b"file");
}

/// INT 21h AH=47h writes the path and its NUL, and leaves the rest of
/// the caller's 64 bytes as they were: MS-DOS 6.22 in 86Box, with the
/// probe `data/cwd-probe.c` and its results in `data/cwd-probe.txt`.
/// Stunt Island keeps its file windows' filter right after its buffer;
/// zeros there left the windows' lists without files (#3207).
#[test]
fn get_current_directory_writes_only_the_path_and_its_nul() {
    let base = scratch("cwd_buffer", &["c/CWDTSTA/SUB"]);
    let mut cpu = Cpu::new(base.join("c"));
    for (dir, path) in [
        (r"C:\", ""),
        (r"C:\CWDTSTA", "CWDTSTA"),
        ("SUB", r"CWDTSTA\SUB"),
    ] {
        set_dsdx_string(&mut cpu, dir);
        int21(&mut cpu, 0x3B);
        assert!(!cf(&cpu), "{dir}");
        for i in 0..72 {
            cpu.bus.write_8(0x30000 + i, 0xAA);
        }
        cpu.set_reg8(Register::DL, 0);
        cpu.set_ds(0x3000);
        cpu.set_si(0);
        int21(&mut cpu, 0x47);
        assert!(!cf(&cpu), "{dir}");
        assert_eq!(cpu.ax(), 0x0100, "{dir}");
        let got: Vec<u8> = (0..72).map(|i| cpu.bus.read_8(0x30000 + i)).collect();
        let mut want = path.as_bytes().to_vec();
        want.push(0);
        want.resize(72, 0xAA);
        assert_eq!(got, want, "{dir}");
    }
}
