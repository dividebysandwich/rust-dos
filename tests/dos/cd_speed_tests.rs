//! `cd_speed`: with a drive's speed set, DOS's file reads and MSCDEX's
//! sector reads from a CD take the time a drive of that speed takes
//! (`cdrom::timing::Drive::rated`), with the machine running on, and
//! take none at `max`.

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
/// microseconds.
fn run(cpu: &mut Cpu, code: &[u8], data: &[u8]) -> u64 {
    cpu.bus.load_bytes(0x20000, code);
    cpu.bus.load_bytes(0x20100, data);
    cpu.set_cs(0x2000);
    cpu.set_ds(0x2000);
    cpu.set_ip(0);
    cpu.set_ss(0x3000);
    cpu.set_sp(0x0400);
    cpu.set_cpu_flag(CpuFlags::IF, true);
    let start = cpu.bus.clock.now_micros();
    while cpu.ip() != code.len() as u16 || cpu.cs() != 0x2000 {
        let end = cpu.bus.clock.icount + 1000;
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
fn a_drive_at_max_reads_at_once() {
    let mut cpu = machine("max", CdSpeed::Maximum);
    let took = run(&mut cpu, &OPEN_AND_READ, b"D:\\DATA.BIN\0");
    assert_eq!(cpu.ax(), DATA as u16);
    assert!(took < 1000, "took {took} us");
}

#[test]
fn mscdex_s_absolute_read_takes_the_drive_s_time() {
    let mut cpu = machine("mscdex", CdSpeed::Rated(2));
    let took = run(&mut cpu, &READ_SECTORS, &[]);
    assert!(!cpu.get_cpu_flag(CpuFlags::CF), "AX={:04X}", cpu.ax());
    // 30 sectors at 150 a second, after a seek from sector 0.
    assert!((200_000..320_000).contains(&took), "took {took} us");
    let mut max = machine("mscdex_max", CdSpeed::Maximum);
    assert!(run(&mut max, &READ_SECTORS, &[]) < 1000);
}
