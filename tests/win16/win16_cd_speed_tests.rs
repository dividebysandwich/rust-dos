//! `cd_speed` on the built-in Windows: a Win16 program's `_lread` from a
//! CD takes the drive's time, the task waiting for it, and none at
//! `max`.

use crate::cdimage::{file, iso};
use crate::win16::{CODE, Code, program, run_with};

use rust_dos::disk::MountOptions;
use rust_dos::diskio::{CdSpeed, DiskSettings};
use std::fs;

/// KERNEL's and USER's ordinals.
const GLOBAL_ALLOC: u16 = 15;
const LREAD: u16 = 82;
const LOPEN: u16 = 85;
const GET_TICK_COUNT: u16 = 13;

/// A program that opens D:\DATA.BIN, reads 61440 bytes of it with
/// `_lread` and ends with the milliseconds that took (GetTickCount), in
/// tens, or 255 if the read came short.
fn timed_read() -> Vec<u8> {
    let mut code = Code::new();
    code.call("USER", GET_TICK_COUNT);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    let name = code.here() + 2;
    code.push_far(0xFFFF).push(0).call("KERNEL", LOPEN);
    code.emit(&[0x8B, 0xF8]); // mov di,ax
    code.push(0).push(0).push(0xF000).call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x8B, 0xD8]); // mov bx,ax
    code.emit(&[0x57, 0x53]); // push di; push bx
    code.push(0).push(0xF000).call("KERNEL", LREAD);
    code.emit(&[0x3D, 0x00, 0xF0, 0x75, 0x0F]); // cmp ax,F000h; jne short
    code.call("USER", GET_TICK_COUNT);
    code.emit(&[0x2B, 0xC6, 0xB3, 0x0A, 0xF6, 0xF3]); // sub ax,si; mov bl,10; div bl
    code.exit_al();
    code.emit(&[0xB0, 0xFF]); // mov al,255
    code.exit_al();
    let at = code.here();
    code.emit(b"D:\\DATA.BIN\0");
    code.patch(name, at);
    program(&code, CODE)
}

/// Run `timed_read` with an ISO in D: holding DATA.BIN, its drive at
/// `speed`: the exit code and the log.
fn run_at(test: &str, speed: CdSpeed) -> (u8, String) {
    run_with(test, timed_read(), |cpu, base| {
        let image = iso("TESTDISC", &[file("DATA.BIN", &vec![0x42u8; 30 * 2048])]);
        fs::write(base.join("DISC.ISO"), image).unwrap();
        cpu.bus.set_disk_settings(DiskSettings { cd_speed: speed, ..Default::default() });
        cpu.bus.mount_drive(3, &base.join("DISC.ISO"), MountOptions::default(), false).unwrap();
    })
}

#[test]
fn a_win16_read_from_a_2x_drive_waits_for_the_drive() {
    let (code, log) = run_at("cd_speed_2x", CdSpeed::Rated(2));
    // 30 sectors at 150 a second (200 ms), after a seek near the start of
    // the disc and at most a turn's wait there.
    assert!((20..30).contains(&code), "{code}0 ms\n{log}");
}

#[test]
fn a_win16_read_at_max_takes_no_time() {
    let (code, log) = run_at("cd_speed_max", CdSpeed::Maximum);
    assert!(code < 2, "{code}0 ms\n{log}");
}
