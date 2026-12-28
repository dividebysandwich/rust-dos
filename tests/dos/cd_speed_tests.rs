//! `cd_speed`: with a drive's speed set, DOS's file reads and MSCDEX's
//! sector reads from a CD take the time a drive of that speed takes
//! (`cdrom::timing::Drive::rated`), with the machine running on. At
//! `max` a read from the disc takes 1 ms, and one of sectors the drive
//! has takes none.

use crate::cdimage::{self, file, iso};

use rust_dos::cpu::{Cpu, CpuFlags};
use rust_dos::disk::MountOptions;
use rust_dos::diskio::{CdSpeed, DiskSettings};
use rust_dos::exec::{self, NoHook};
use std::fs;

/// Bytes of DATA.BIN: 30 sectors.
const DATA: usize = 30 * 2048;

/// A machine at 1000 instructions per ms with an ISO in D: holding
/// DATA.BIN, its drive reading at `speed`.
fn machine(name: &str, speed: CdSpeed) -> Box<Cpu> {
    let dir = cdimage::scratch(&format!("cd_speed_{name}"));
    fs::create_dir_all(dir.join("c")).unwrap();
    let image = iso("TESTDISC", &[file("DATA.BIN", &vec![0x42u8; DATA])]);
    fs::write(dir.join("DISC.ISO"), image).unwrap();
    let mut cpu = Cpu::new(dir.join("c"));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.set_disk_settings(DiskSettings { cd_speed: speed, ..Default::default() });
    cpu.bus.mount_drive(3, &dir.join("DISC.ISO"), MountOptions::default(), false).unwrap();
    cpu
}

/// Run `code` at 2000:0000 (with data at 2000:0100 on) until it halts at
/// its end, with interrupts on. Returns the emulated time it took, in
/// microseconds. The 100 us batches keep the final HLT's idle time
/// below the 1 ms wait the max-speed tests need to distinguish.
fn run(cpu: &mut Cpu, code: &[u8], data: &[u8]) -> u64 {
    cpu.bus.load_bytes(0x20000, code);
    cpu.bus.load_bytes(0x20100, data);
    cpu.set_cs(0x2000);
    cpu.set_ds(0x2000);
    cpu.set_ip(0);
    cpu.set_ss(0x3000);
    cpu.set_sp(0x0400);
    cpu.set_cpu_flag(CpuFlags::IF, true);
    // The last snippet ended in a HLT: the new one starts at once, as the
    // debugger's register write sends a halted CPU on.
    cpu.state = rust_dos::cpu::CpuState::Running;
    let start = cpu.bus.clock.now_micros();
    while cpu.ip() != code.len() as u16 || cpu.cs() != 0x2000 {
        let end = cpu.bus.clock.icount + 100;
        cpu.bus.start_batch(end);
        exec::run_batch(cpu, &mut NoHook, false);
        assert!(cpu.bus.clock.now_micros() - start < 5_000_000, "the code ends");
    }
    cpu.bus.clock.now_micros() - start
}

/// MOV AX,3D00h; MOV DX,0100h; INT 21h; MOV BX,AX; MOV AX,5000h;
/// MOV DS,AX; XOR DX,DX; MOV CX,F000h; MOV AH,3Fh; INT 21h; HLT: open
/// the file named at DS:0100h and read up to 61440 bytes of it.
const OPEN_AND_READ: [u8; 25] = [
    0xB8, 0x00, 0x3D, 0xBA, 0x00, 0x01, 0xCD, 0x21, 0x89, 0xC3, 0xB8, 0x00, 0x50, 0x8E, 0xD8,
    0x31, 0xD2, 0xB9, 0x00, 0xF0, 0xB4, 0x3F, 0xCD, 0x21, 0xF4,
];

/// MOV AX,5000h; MOV ES,AX; XOR BX,BX; MOV CX,3; XOR SI,SI;
/// MOV DI,16; MOV DX,30; MOV AX,1508h; INT 2Fh; HLT: MSCDEX's absolute
/// read of 30 sectors of D: from sector 16 on.
const READ_SECTORS: [u8; 24] = [
    0xB8, 0x00, 0x50, 0x8E, 0xC0, 0x31, 0xDB, 0xB9, 0x03, 0x00, 0x31, 0xF6, 0xBF, 0x10, 0x00,
    0xBA, 0x1E, 0x00, 0xB8, 0x08, 0x15, 0xCD, 0x2F, 0xF4,
];

#[test]
fn a_file_read_from_a_2x_drive_takes_its_time() {
    let mut cpu = machine("file_2x", CdSpeed::Rated(2));
    let ticks = cpu.bus.read_32(0x046C);
    let took = run(&mut cpu, &OPEN_AND_READ, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), DATA as u16);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF));
    assert_eq!(cpu.sp(), 0x0400, "the waits leave the stack as it was");
    // 30 sectors at 150 a second, after a seek near the start of the
    // disc and at most a turn's wait there (60 ms at 2x).
    assert!((200_000..300_000).contains(&took), "took {took} us");
    // The timer went on meanwhile.
    assert!(cpu.bus.read_32(0x046C).wrapping_sub(ticks) >= 3);
}

#[test]
fn a_1x_drive_reads_half_as_fast_as_a_2x_one() {
    let mut one = machine("file_1x", CdSpeed::Rated(1));
    let mut two = machine("file_1x_2x", CdSpeed::Rated(2));
    let slow = run(&mut one, &OPEN_AND_READ, b"D:\\DATA.BIN\0");
    let fast = run(&mut two, &OPEN_AND_READ, b"D:\\DATA.BIN\0");
    // The reading itself: 400 ms against 200 ms.
    assert!(slow >= 400_000 && slow > fast + 150_000, "{slow} us and {fast} us");
}

#[test]
fn a_read_from_where_the_last_ended_waits_for_no_seek() {
    let mut cpu = machine("sequential", CdSpeed::Rated(2));
    // Read the file in two halves, timed apart: the second goes on from
    // the first, with BX still the file's handle.
    let first = [
        0xB8, 0x00, 0x3D, 0xBA, 0x00, 0x01, 0xCD, 0x21, 0x89, 0xC3, // open
        0xB8, 0x00, 0x50, 0x8E, 0xD8, 0x31, 0xD2, // DS=5000h, DX=0
        0xB9, 0x00, 0x78, 0xB4, 0x3F, 0xCD, 0x21, // read 30720 bytes
        0xF4,
    ];
    let second = [
        0xB8, 0x00, 0x50, 0x8E, 0xD8, 0x31, 0xD2, // DS=5000h, DX=0
        0xB9, 0x00, 0x78, 0xB4, 0x3F, 0xCD, 0x21, // read 30720 more
        0xF4,
    ];
    run(&mut cpu, &first, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), (DATA / 2) as u16);
    let took = run(&mut cpu, &second, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), (DATA / 2) as u16);
    // Its 15 sectors at 150 a second, as they come under the head after
    // the first half's: no seek and no wait for a sector to come round,
    // and not the first half's sectors again, which the drive's buffer
    // holds.
    assert!((97_000..104_000).contains(&took), "took {took} us");
}

#[test]
fn a_read_at_max_takes_a_millisecond() {
    // Programs divide by the milliseconds a read took (#1389), so it
    // can't take none. `run` measures in batches of 1 ms.
    let mut cpu = machine("max", CdSpeed::Maximum);
    let took = run(&mut cpu, &OPEN_AND_READ, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), DATA as u16);
    assert!((1000..4000).contains(&took), "took {took} us");
}

/// Open the file named at DS:0100h and read its first 12 bytes; HLT.
const OPEN_AND_READ_HEADER: [u8; 25] = [
    0xB8, 0x00, 0x3D, 0xBA, 0x00, 0x01, 0xCD, 0x21, 0x89, 0xC3, // open
    0xB8, 0x00, 0x50, 0x8E, 0xD8, 0x31, 0xD2, // DS=5000h, DX=0
    0xB9, 0x0C, 0x00, 0xB4, 0x3F, 0xCD, 0x21, // read 12 bytes
    0xF4,
];

#[test]
fn a_read_after_a_file_s_header_at_max_takes_a_millisecond() {
    // Betrayal in Antara reads its files on the CD this way: one sector,
    // then 17 from the same one on.
    let mut cpu = machine("max_header", CdSpeed::Maximum);
    let data = [
        0xB8, 0x00, 0x50, 0x8E, 0xD8, 0x31, 0xD2, // DS=5000h, DX=0
        0xB9, 0x00, 0x64, 0xB4, 0x3F, 0xCD, 0x21, // read 25600 bytes
        0xF4,
    ];
    let took = run(&mut cpu, &OPEN_AND_READ_HEADER, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), 12);
    assert!((1000..4000).contains(&took), "the header took {took} us");
    let took = run(&mut cpu, &data, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), 25600);
    assert!((1000..4000).contains(&took), "the data took {took} us");
}

#[test]
fn files_next_to_each_other_take_a_millisecond_each_at_max() {
    // The third lies in what the drive would read ahead after the second,
    // and a program that divides by each file's time needs some (#1389).
    let dir = cdimage::scratch("cd_speed_neighbours");
    fs::create_dir_all(dir.join("c")).unwrap();
    let data = vec![0x42u8; 5 * 2048];
    let files = [file("A.BIN", &data), file("B.BIN", &data), file("C.BIN", &data)];
    fs::write(dir.join("DISC.ISO"), iso("TESTDISC", &files)).unwrap();
    let mut cpu = Cpu::new(dir.join("c"));
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.mount_drive(3, &dir.join("DISC.ISO"), MountOptions::default(), false).unwrap();
    let names = [b"D:\\A.BIN\0", b"D:\\B.BIN\0", b"D:\\C.BIN\0"];
    for name in names {
        let took = run(&mut cpu, &OPEN_AND_READ, name);
        assert_eq!(cpu.ax(), 5 * 2048);
        assert!((1000..4000).contains(&took), "took {took} us");
    }
    // The last one again is in the drive, and DOS keeps no others.
    let took = run(&mut cpu, &OPEN_AND_READ, names[2]);
    assert!(took < 1000, "took {took} us again");
    let took = run(&mut cpu, &OPEN_AND_READ, names[0]);
    assert!((1000..4000).contains(&took), "took {took} us for the first again");
}

#[test]
fn mscdex_s_absolute_read_takes_the_drive_s_time() {
    let mut cpu = machine("mscdex", CdSpeed::Rated(2));
    let took = run(&mut cpu, &READ_SECTORS, &[]);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "AX={:04X}", cpu.ax());
    // 30 sectors at 150 a second, after a seek from sector 0.
    assert!((200_000..320_000).contains(&took), "took {took} us");
    let mut max = machine("mscdex_max", CdSpeed::Maximum);
    let took = run(&mut max, &READ_SECTORS, &[]);
    assert!((1000..4000).contains(&took), "took {took} us at max");
}

/// MOV DX,10; MOV CX,FFFFh; LOOP $; DEC DX; JNZ back; HLT: about 655,000
/// instructions, 655 ms at 1000 a ms, for the drive to read on.
const PAUSE: [u8; 12] = [0xBA, 0x0A, 0x00, 0xB9, 0xFF, 0xFF, 0xE2, 0xFE, 0x4A, 0x75, 0xF8, 0xF4];

#[test]
fn a_read_that_goes_on_in_the_sector_the_last_ended_in_reads_on() {
    let mut cpu = machine("buffered_sector", CdSpeed::Rated(2));
    // 2000 bytes, which end in the file's first sector.
    let first = [
        0xB8, 0x00, 0x3D, 0xBA, 0x00, 0x01, 0xCD, 0x21, 0x89, 0xC3, // open
        0xB8, 0x00, 0x50, 0x8E, 0xD8, 0x31, 0xD2, // DS=5000h, DX=0
        0xB9, 0xD0, 0x07, 0xB4, 0x3F, 0xCD, 0x21, // read 2000 bytes
        0xF4,
    ];
    // 1000 more: the rest of the first sector and the start of the next.
    let second = [
        0xB8, 0x00, 0x50, 0x8E, 0xD8, 0x31, 0xD2, // DS=5000h, DX=0
        0xB9, 0xE8, 0x03, 0xB4, 0x3F, 0xCD, 0x21, // read 1000 bytes
        0xF4,
    ];
    run(&mut cpu, &first, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), 2000);
    // Long enough for the drive to read 64 sectors ahead (430 ms at 2x),
    // which pushes the first sector out of its own buffer.
    let bx = cpu.bx();
    run(&mut cpu, &PAUSE, &[]);
    cpu.set_bx(bx);
    let took = run(&mut cpu, &second, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), 1000);
    // The first sector is in MSCDEX's buffer, and the second in the
    // drive's: no seek, and no wait for a sector to come round.
    assert!(took < 2000, "took {took} us");
}

#[test]
fn a_drive_reads_one_thing_at_a_time() {
    let mut cpu = machine("busy", CdSpeed::Rated(2));
    // A read that a thread waits for, then one elsewhere on the disc that
    // another thread makes at once: it starts when the first is done.
    cpu.bus.cd_read(3, 100_000, 150);
    let first = cpu.bus.disk_io.take_cd_pending();
    cpu.bus.cd_read(3, 16, 1);
    let second = cpu.bus.disk_io.take_cd_pending();
    assert!(first > 500_000_000, "{first} ns");
    assert!(second > first, "{first} ns, then {second} ns");
}

#[test]
fn time_nothing_waits_for_doesn_t_hold_up_the_next_read() {
    let mut cpu = machine("dropped", CdSpeed::Rated(2));
    // A read whose time nothing waits for (a page that a program's own
    // instruction faults in), then the sector after it: the drive is
    // done with the first by now, and reads on.
    cpu.bus.cd_read(3, 1000, 150);
    assert!(cpu.bus.disk_io.cd_pending() > 500_000_000);
    cpu.bus.drop_cd_time();
    assert_eq!(cpu.bus.disk_io.cd_pending(), 0);
    cpu.bus.cd_read(3, 1150, 1);
    let next = cpu.bus.disk_io.take_cd_pending();
    assert!(next < 20_000_000, "{next} ns");
}

#[test]
fn an_absolute_read_that_fails_waits_for_the_sectors_it_reached() {
    let mut cpu = machine("mscdex_fails", CdSpeed::Rated(2));
    // READ_SECTORS for 1000 sectors (DX=03E8h), past the disc's end
    // about 35 sectors on: it fails there, after their time alone, not
    // after 1000 sectors' (6.7 s).
    let mut code = READ_SECTORS;
    code[16] = 0xE8;
    code[17] = 0x03;
    let took = run(&mut cpu, &code, &[]);
    assert!(cpu.get_cpu_flag(CpuFlags::CF));
    assert!(took < 600_000, "took {took} us");
}

#[test]
fn a_seek_past_the_disc_s_end_doesn_t_move_the_head() {
    let mut cpu = machine("seek_past", CdSpeed::Rated(2));
    // MSCDEX's Seek (INT 2Fh 1510h, command 83h) to sector 10,000,000,
    // then READ_SECTORS from sector 16: the head stays near the start,
    // so neither takes a long seek (a whole stroke takes 400 ms at 2x).
    let mut request = [0u8; 0x18];
    request[0] = 0x18;
    request[2] = 0x83;
    request[0x14..0x18].copy_from_slice(&10_000_000u32.to_le_bytes());
    let seek = [
        0xB8, 0x00, 0x20, 0x8E, 0xC0, // MOV AX,2000h; MOV ES,AX
        0xBB, 0x00, 0x01, // MOV BX,0100h
        0xB9, 0x03, 0x00, // MOV CX,3
        0xB8, 0x10, 0x15, 0xCD, 0x2F, // MOV AX,1510h; INT 2Fh
        0xF4,
    ];
    let sought = run(&mut cpu, &seek, &request);
    let read = run(&mut cpu, &READ_SECTORS, &[]);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "AX={:04X}", cpu.ax());
    assert!(sought < 1000, "the seek took {sought} us");
    assert!(read < 320_000, "the read took {read} us");
}

/// MSCDEX's Read Long (INT 2Fh 1510h, command 80h) of `count` cooked
/// sectors from sector `start` into 5000:0000, as a request at
/// 2000:0100. Returns the request and the code that sends it.
fn read_long(start: u32, count: u16) -> ([u8; 0x19], [u8; 17]) {
    let mut request = [0u8; 0x19];
    request[0] = 0x19;
    request[2] = 0x80;
    request[0x10..0x12].copy_from_slice(&0x5000u16.to_le_bytes());
    request[0x12..0x14].copy_from_slice(&count.to_le_bytes());
    request[0x14..0x18].copy_from_slice(&start.to_le_bytes());
    let code = [
        0xB8, 0x00, 0x20, 0x8E, 0xC0, // MOV AX,2000h; MOV ES,AX
        0xBB, 0x00, 0x01, // MOV BX,0100h
        0xB9, 0x03, 0x00, // MOV CX,3
        0xB8, 0x10, 0x15, 0xCD, 0x2F, // MOV AX,1510h; INT 2Fh
        0xF4,
    ];
    (request, code)
}

/// The status word of the request at 2000:0100.
fn status(cpu: &Cpu) -> u16 {
    cpu.bus.read_16(0x20103)
}

#[test]
fn a_read_of_a_sector_the_disc_doesn_t_have_takes_no_time() {
    let mut cpu = machine("read_past", CdSpeed::Rated(2));
    // An absolute read (1508h) of sector 7FFFFF00h, which fails at once:
    // no seek to it, no turn's wait, and no head left there for the next
    // read to come back from. Each read below takes less than one
    // sector's time at 2x (6.7 ms); `run` measures in batches of 1 ms.
    let mut code = READ_SECTORS[..10].to_vec();
    code.extend([0xBE, 0xFF, 0x7F]); // MOV SI,7FFFh
    code.extend([0xBF, 0x00, 0xFF]); // MOV DI,FF00h
    code.extend([0xBA, 0x01, 0x00]); // MOV DX,1
    code.extend(&READ_SECTORS[18..]);
    let took = run(&mut cpu, &code, &[]);
    assert!(cpu.get_cpu_flag(CpuFlags::CF), "the read fails");
    assert!(took < 5000, "the absolute read took {took} us");
    // Read Long of the same sector, through the driver.
    let (request, code) = read_long(0x7FFF_FF00, 1);
    let took = run(&mut cpu, &code, &request);
    assert_ne!(status(&cpu) & 0x8000, 0, "Read Long fails");
    assert!(took < 5000, "Read Long took {took} us");
    // The head is still near the start: no long seek back.
    let read = run(&mut cpu, &READ_SECTORS, &[]);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "AX={:04X}", cpu.ax());
    assert!(read < 320_000, "the read took {read} us");
}

#[test]
fn a_read_from_the_pregap_below_sector_0_takes_the_drive_s_time() {
    let mut cpu = machine("read_pregap", CdSpeed::Rated(2));
    // Read Long of 2 sectors from sector -2 (00:01:73), in the first
    // track's pregap: the disc has them, so the read takes at least
    // their transfer, 2/150 s at 2x. (`CdImage::on_disc`'s own test
    // covers the pregap for a read that fails.)
    let (request, code) = read_long(2u32.wrapping_neg(), 2);
    let took = run(&mut cpu, &code, &request);
    assert!(took >= 13_000, "the read took {took} us");
}
