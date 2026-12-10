//! `cd_speed` on the built-in Windows: a Win16 program's `_lread` from a
//! CD takes the drive's time, the task waiting for it while its timer's
//! function is called at interrupt time, and none at `max`.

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
/// MMSYSTEM's ordinals.
const TIME_SET_EVENT: u16 = 602;
const TIME_KILL_EVENT: u16 = 603;
/// timeSetEvent's flag for a timer that goes on.
const TIME_PERIODIC: u16 = 1;

/// Where `read_with_timer` keeps GetTickCount before the read, at its
/// timer function's first call and the timer's id: offsets in DS, which
/// is SS.
const START: u16 = 0x20;
const FIRST: u16 = 0x22;
const TIMER: u16 = 0x24;

fn lo(v: u16) -> u8 {
    v as u8
}

fn hi(v: u16) -> u8 {
    (v >> 8) as u8
}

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

/// A program that sets a timer of 10 ms whose function keeps the time of
/// its first call, then opens D:\DATA.BIN and reads 61440 bytes of it
/// with `_lread`, and ends with the milliseconds from before the read to
/// the function's first call, in tens, or 255 if it had none.
fn read_with_timer() -> Vec<u8> {
    let mut code = Code::new();
    code.emit(&[0xC7, 0x06, lo(FIRST), hi(FIRST), 0x00, 0x00]); // mov word [FIRST],0
    code.push(10).push(10); // uDelay, uResolution
    let function = code.here() + 2;
    code.push_far(0).push(0).push(0).push(TIME_PERIODIC).call("MMSYSTEM", TIME_SET_EVENT);
    code.emit(&[0xA3, lo(TIMER), hi(TIMER)]); // mov [TIMER],ax
    code.call("USER", GET_TICK_COUNT);
    code.emit(&[0xA3, lo(START), hi(START)]); // mov [START],ax
    let name = code.here() + 2;
    code.push_far(0xFFFF).push(0).call("KERNEL", LOPEN);
    code.emit(&[0x8B, 0xF8]); // mov di,ax
    code.push(0).push(0).push(0xF000).call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x8B, 0xD8]); // mov bx,ax
    code.emit(&[0x57, 0x53]); // push di; push bx
    code.push(0).push(0xF000).call("KERNEL", LREAD);
    code.emit(&[0xFF, 0x36, lo(TIMER), hi(TIMER)]); // push word [TIMER]
    code.call("MMSYSTEM", TIME_KILL_EVENT);
    code.emit(&[0xA1, lo(FIRST), hi(FIRST)]); // mov ax,[FIRST]
    code.emit(&[0x85, 0xC0, 0x74, 0x0C]); // test ax,ax; jz none
    code.emit(&[0x2B, 0x06, lo(START), hi(START)]); // sub ax,[START]
    code.emit(&[0xB3, 0x0A, 0xF6, 0xF3]); // mov bl,10; div bl
    code.exit_al();
    code.emit(&[0xB0, 0xFF]); // none: mov al,255
    code.exit_al();
    // void CALLBACK f(UINT, UINT, DWORD, DWORD, DWORD): the time of the
    // first call, on the task's stack (SS is DS).
    let at = code.here();
    code.emit(&[0x36, 0x83, 0x3E, lo(FIRST), hi(FIRST), 0x00]); // cmp word ss:[FIRST],0
    code.emit(&[0x75, 0x09]); // jne end
    code.call("USER", GET_TICK_COUNT);
    code.emit(&[0x36, 0xA3, lo(FIRST), hi(FIRST)]); // mov ss:[FIRST],ax
    code.emit(&[0xCA, 0x10, 0x00]); // end: retf 10h
    code.patch(function, at);
    let at = code.here();
    code.emit(b"D:\\DATA.BIN\0");
    code.patch(name, at);
    program(&code, CODE)
}

/// Run `timed_read` with an ISO in D: holding DATA.BIN, its drive at
/// `speed`: the exit code and the log.
fn run_at(test: &str, speed: CdSpeed) -> (u8, String) {
    run_program(test, timed_read(), speed)
}

/// Run `program` as `run_at` does.
fn run_program(test: &str, program: Vec<u8>, speed: CdSpeed) -> (u8, String) {
    run_with(test, program, |cpu, base| {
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

#[test]
fn a_win16_task_waiting_for_the_drive_makes_its_timer_calls() {
    // Windows 3.1 calls a timer's function at interrupt time, during a
    // read from the disc too: the first call comes about 10 ms after the
    // read starts, not after the 200 ms the drive takes.
    let (code, log) = run_program("cd_speed_timer", read_with_timer(), CdSpeed::Rated(2));
    assert!(code < 6, "{code}0 ms\n{log}");
}
