//! Windows 3.1's GetTickCount (`Shim::Win31Ticks`,
//! src/win32/shims/win31.rs): a Win16 task with the shim finds USER's
//! GetTickCount and GetCurrentTime and SYSTEM.DRV's GetSystemMSecCount
//! moving on once a tick of the PC's timer, by 54 or 55 ms, and the
//! others every millisecond. MMSYSTEM's timeGetTime moves on every
//! millisecond either way, as on Windows for Workgroups 3.11
//! (fixtures/probe-win16-ticks/). The `win32_shims=win31` setting gives
//! the shim to every program, the game fix `vampires-coffin-win31-ticks`
//! to The Vampire's Coffin (VAMPIRE.EXE, by name and size) alone. The
//! programs are made byte by byte (tests/common/win16) and end with the
//! clock's step.

use crate::win16;

use rust_dos::win32::shims;
use std::fs;
use win16::{CODE, Code, program, program_named, run_command, run_with};

/// The clocks the programs read: module and ordinal.
const GET_TICK_COUNT: (&str, u16) = ("USER", 13);
const GET_CURRENT_TIME: (&str, u16) = ("USER", 15);
const GET_SYSTEM_MSEC_COUNT: (&str, u16) = ("SYSTEM", 6);
const TIME_GET_TIME: (&str, u16) = ("MMSYSTEM", 607);

/// The size of the game's VAMPIRE.EXE, which the game fix matches.
const VAMPIRE_SIZE: usize = 370_837;

/// A program that waits until the clock `(module, ordinal)` moves on, so
/// that it starts at a step, then until it moves on again, and ends with
/// that step, the low byte of the difference of the two readings.
fn step_of((module, ordinal): (&str, u16)) -> Code {
    let mut code = Code::new();
    code.call(module, ordinal);
    code.emit(&[0x89, 0xC6]); // mov si,ax
    for _ in 0..2 {
        // Until the clock reads something else than SI, read it again.
        let again = code.here();
        code.call(module, ordinal);
        code.emit(&[0x39, 0xF0]); // cmp ax,si
        let back = again.wrapping_sub(code.here() + 2) as u8;
        code.emit(&[0x74, back]); // je again
        code.emit(&[0x89, 0xC7]); // mov di,ax
        code.emit(&[0x29, 0xF0]); // sub ax,si
        code.emit(&[0x89, 0xFE]); // mov si,di
    }
    code.exit_al();
    code
}

/// Run `step_of(clock)` as T.EXE, with Windows 3.1's shims when `win31`:
/// the step it ended with, and the log.
fn step(test: &str, clock: (&str, u16), win31: bool) -> (u8, String) {
    run_with(test, program(&step_of(clock), CODE), |cpu, _| {
        if win31 {
            cpu.bus.win32.shims = shims::win31::WIN31;
        }
    })
}

/// Whether `step` is a step of Windows 3.1's timer: 54.925 ms, rounded
/// down to 54 or up to 55 by where the milliseconds fall.
fn is_tick(step: u8) -> bool {
    step == 54 || step == 55
}

#[test]
fn get_tick_count_moves_on_every_millisecond() {
    let (step, log) = step("ticks_98", GET_TICK_COUNT, false);
    assert_eq!(step, 1, "{log}");
}

#[test]
fn the_win31_shims_give_windows_3_1_s_get_tick_count() {
    let (step, log) = step("ticks_win31", GET_TICK_COUNT, true);
    assert!(is_tick(step), "{step}\n{log}");
}

#[test]
fn the_win31_shims_give_windows_3_1_s_get_current_time() {
    let (step, log) = step("ticks_current_win31", GET_CURRENT_TIME, true);
    assert!(is_tick(step), "{step}\n{log}");
}

#[test]
fn the_win31_shims_give_windows_3_1_s_get_system_msec_count() {
    let (step, log) = step("ticks_msec_win31", GET_SYSTEM_MSEC_COUNT, true);
    assert!(is_tick(step), "{step}\n{log}");
}

#[test]
fn time_get_time_moves_on_every_millisecond_with_the_win31_shims() {
    let (step, log) = step("ticks_mm_win31", TIME_GET_TIME, true);
    assert_eq!(step, 1, "{log}");
}

/// `step_of(GET_TICK_COUNT)` as the file VAMPIRE.EXE, padded to the game's
/// size, or a byte past it when `wrong_size`.
fn as_vampire(wrong_size: bool) -> Vec<u8> {
    let mut file = program_named("PROJECTR", &step_of(GET_TICK_COUNT), CODE);
    assert!(file.len() <= VAMPIRE_SIZE);
    file.resize(VAMPIRE_SIZE + wrong_size as usize, 0);
    file
}

/// Run `file` as VAMPIRE.EXE, with game fixes when `fixes`.
fn run_vampire(test: &str, file: Vec<u8>, fixes: bool) -> (u8, String) {
    run_command(test, file.clone(), "VAMPIRE.EXE", "", |cpu, base| {
        cpu.bus.game_fixes = fixes;
        fs::write(base.join("VAMPIRE.EXE"), file).unwrap();
    })
}

#[test]
fn the_vampire_s_coffin_gets_windows_3_1_s_get_tick_count() {
    let (step, log) = run_vampire("ticks_vampire", as_vampire(false), true);
    assert!(is_tick(step), "{step}\n{log}");
    assert!(
        log.contains("[game fix] vampires-coffin-win31-ticks"),
        "{log}"
    );
}

#[test]
fn the_vampire_s_coffin_keeps_milliseconds_without_game_fixes() {
    let (step, log) = run_vampire("ticks_vampire_off", as_vampire(false), false);
    assert_eq!(step, 1, "{log}");
}

#[test]
fn another_size_keeps_milliseconds() {
    let (step, log) = run_vampire("ticks_vampire_size", as_vampire(true), true);
    assert_eq!(step, 1, "{log}");
}
