//! Windows 3.1's GetTickCount (`Shim::Win31Ticks`,
//! src/win32/shims/win31.rs): a Win16 task with the shim finds USER's
//! GetTickCount and GetCurrentTime and SYSTEM.DRV's GetSystemMSecCount
//! moving on once a tick of the PC's timer, by 54 or 55 ms, and the
//! others every millisecond. MMSYSTEM's timeGetTime moves on every
//! millisecond either way, as on Windows for Workgroups 3.11
//! (fixtures/probe-win16-ticks/). The `windows_shims=win31` setting gives
//! the shim to every program, the game fixes `vampires-coffin-win31-ticks`
//! and `nfl-football-win31-ticks` to The Vampire's Coffin (VAMPIRE.EXE)
//! and NFL Football (NFL.EXE) alone, by name and size. The programs are
//! made byte by byte (tests/common/win16) and end with the clock's step.
//! TOOLHELP's TimerCount stays accurate to the millisecond, and the time
//! of a message the task gets, and GetMessageTime, are Windows 3.1's
//! milliseconds, which never run ahead of its GetTickCount. A timer
//! comes at the tick at which GetTickCount has moved on its period.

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

const TIMER_COUNT: u16 = 80;
const GET_CURRENT_TASK: u16 = 36;
const POST_APP_MESSAGE: u16 = 116;
const GET_MESSAGE: u16 = 108;
const GET_MESSAGE_TIME: u16 = 120;
const SET_TIMER: u16 = 10;

/// A program that waits until the clock `(module, ordinal)` moves on, so
/// that it starts at a step, then until it moves on again, and ends with
/// that step, the low byte of the difference of the two readings.
fn step_of((module, ordinal): (&str, u16)) -> Code {
    step_with(&[], |code| {
        code.call(module, ordinal);
    })
}

/// `step_of` for a clock that `read` reads into AX, keeping SI, DI and
/// BP, after the code `prologue`.
fn step_with(prologue: &[u8], read: impl Fn(&mut Code)) -> Code {
    let mut code = Code::new();
    code.emit(prologue);
    read(&mut code);
    code.emit(&[0x89, 0xC6]); // mov si,ax
    for _ in 0..2 {
        // Until the clock reads something else than SI, read it again.
        let again = code.here();
        read(&mut code);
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
    run_code(test, &step_of(clock), win31)
}

/// Run `code` as T.EXE, with Windows 3.1's shims when `win31`: its exit
/// code, and the log.
fn run_code(test: &str, code: &Code, win31: bool) -> (u8, String) {
    run_with(test, program(code, CODE), |cpu, _| {
        if win31 {
            cpu.bus.win32.shims = shims::win31::WIN31;
        }
    })
}

/// `step_with` for TOOLHELP's TimerCount, its TIMERINFO on the stack at
/// BP: the low word of its milliseconds since Windows started.
fn timer_count_step() -> Code {
    let prologue = [
        0x83, 0xEC, 0x10, // sub sp,16
        0x89, 0xE5, // mov bp,sp
        0xC7, 0x46, 0x00, 0x0C, 0x00, // mov word [bp],12 (dwSize)
        0xC7, 0x46, 0x02, 0x00, 0x00, // mov word [bp+2],0
    ];
    step_with(&prologue, |code| {
        code.emit(&[0x16, 0x55]); // push ss; push bp
        code.call("TOOLHELP", TIMER_COUNT);
        code.emit(&[0x8B, 0x46, 0x04]); // mov ax,[bp+4]
    })
}

/// A program that waits until GetTickCount moves on, then `wait` ms more
/// of timeGetTime, posts itself a message and gets it, and ends with the
/// low byte of the message's time (or GetMessageTime's, when
/// `message_time`) less GetTickCount's reading at the step.
fn message_time_after_step(message_time: bool, wait: u8) -> Code {
    let (user, tick) = GET_TICK_COUNT;
    let (mm, time) = TIME_GET_TIME;
    let mut code = Code::new();
    code.emit(&[0x83, 0xEC, 0x14, 0x89, 0xE5]); // sub sp,20; mov bp,sp
    code.call(user, tick);
    code.emit(&[0x89, 0xC6]); // mov si,ax
    let again = code.here();
    code.call(user, tick);
    code.emit(&[0x39, 0xF0]); // cmp ax,si
    let back = again.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x74, back]); // je again
    code.emit(&[0x89, 0xC6]); // mov si,ax
    if wait > 0 {
        code.call(mm, time);
        code.emit(&[0x89, 0xC7]); // mov di,ax
        let again = code.here();
        code.call(mm, time);
        code.emit(&[0x29, 0xF8]); // sub ax,di
        code.emit(&[0x83, 0xF8, wait]); // cmp ax,wait
        let back = again.wrapping_sub(code.here() + 2) as u8;
        code.emit(&[0x72, back]); // jb again
    }
    // PostAppMessage(GetCurrentTask(), WM_USER, 0, 0).
    code.call("KERNEL", GET_CURRENT_TASK);
    code.emit(&[0x50]); // push ax
    code.push(0x0400).push(0).push(0).push(0);
    code.call(user, POST_APP_MESSAGE);
    // GetMessage(ss:bp, 0, 0, 0).
    code.emit(&[0x16, 0x55]); // push ss; push bp
    code.push(0).push(0).push(0);
    code.call(user, GET_MESSAGE);
    if message_time {
        code.call(user, GET_MESSAGE_TIME);
    } else {
        code.emit(&[0x8B, 0x46, 0x0A]); // mov ax,[bp+10] (MSG16.time)
    }
    code.emit(&[0x29, 0xF0]); // sub ax,si
    code.exit_al();
    code
}

/// A program that sets a timer of `elapse` ms without a window or a
/// callback, gets two of its WM_TIMER messages, and ends with the low
/// byte of the second one's time less the first one's.
fn timer_period(elapse: u16) -> Code {
    let user = GET_TICK_COUNT.0;
    let mut code = Code::new();
    code.emit(&[0x83, 0xEC, 0x14, 0x89, 0xE5]); // sub sp,20; mov bp,sp
    // SetTimer(0, 0, elapse, NULL).
    code.push(0).push(0).push(elapse).push(0).push(0);
    code.call(user, SET_TIMER);
    for i in 0..2 {
        // GetMessage(ss:bp, 0, 0, 0).
        code.emit(&[0x16, 0x55]); // push ss; push bp
        code.push(0).push(0).push(0);
        code.call(user, GET_MESSAGE);
        code.emit(&[0x8B, 0x46, 0x0A]); // mov ax,[bp+10] (MSG16.time)
        if i == 0 {
            code.emit(&[0x89, 0xC6]); // mov si,ax
        }
    }
    code.emit(&[0x29, 0xF0]); // sub ax,si
    code.exit_al();
    code
}

/// A program that sets a timer of 10 ms without a window or a callback,
/// gets its first WM_TIMER message, and ends with the low byte of
/// GetTickCount's reading after it less the message's time (or
/// GetMessageTime's, when `message_time`).
fn timer_message_late(message_time: bool) -> Code {
    let user = GET_TICK_COUNT.0;
    let mut code = Code::new();
    code.emit(&[0x83, 0xEC, 0x14, 0x89, 0xE5]); // sub sp,20; mov bp,sp
    // SetTimer(0, 0, 10, NULL).
    code.push(0).push(0).push(10).push(0).push(0);
    code.call(user, SET_TIMER);
    // GetMessage(ss:bp, 0, 0, 0).
    code.emit(&[0x16, 0x55]); // push ss; push bp
    code.push(0).push(0).push(0);
    code.call(user, GET_MESSAGE);
    if message_time {
        code.call(user, GET_MESSAGE_TIME);
    } else {
        code.emit(&[0x8B, 0x46, 0x0A]); // mov ax,[bp+10] (MSG16.time)
    }
    code.emit(&[0x89, 0xC6]); // mov si,ax
    code.call(user, GET_TICK_COUNT.1);
    code.emit(&[0x29, 0xF0]); // sub ax,si
    code.exit_al();
    code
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

#[test]
fn timer_count_moves_on_every_millisecond_with_the_win31_shims() {
    let (step, log) = run_code("ticks_toolhelp_win31", &timer_count_step(), true);
    assert_eq!(step, 1, "{log}");
}

/// With the shims, timeGetTime is 4390 ms ahead of GetTickCount, as on
/// Windows for Workgroups 3.11, where it read 4390 to 4398 ms more just
/// after GetTickCount moved on (fixtures/probe-win16-ticks/): read just
/// after GetTickCount, it is 4390 ms ahead to that plus a tick (exit
/// 0x2A, else 1). A timeGetTime on GetTickCount's count, as main had,
/// is under a tick ahead, and one from Windows 98 SE's boot some 13.6 s.
#[test]
fn time_get_time_is_4390_ms_ahead_of_get_tick_count_with_the_win31_shims() {
    let (user, tick) = GET_TICK_COUNT;
    let (mm, time) = TIME_GET_TIME;
    let mut code = Code::new();
    code.call(user, tick);
    code.emit(&[0x89, 0xC6]); // mov si,ax
    code.call(mm, time);
    code.emit(&[0x29, 0xF0]); // sub ax,si
    code.emit(&[0x2D, 0x26, 0x11]); // sub ax,4390
    code.emit(&[0x83, 0xF8, 60]); // cmp ax,60
    code.emit(&[0xB0, 0x01]); // mov al,1
    code.emit(&[0x73, 0x02]); // jae over
    code.emit(&[0xB0, 0x2A]); // mov al,0x2A
    code.exit_al();
    let (code, log) = run_code("win31_time_get_time_start", &code, true);
    assert_eq!(code, 0x2A, "{log}");
}

#[test]
fn a_message_s_time_is_get_tick_count_s_with_the_win31_shims() {
    let (late, log) = run_code("ticks_msg_win31", &message_time_after_step(false, 5), true);
    assert_eq!(late, 0, "{log}");
    let (late, log) = run_code("ticks_msgtime_win31", &message_time_after_step(true, 5), true);
    assert_eq!(late, 0, "{log}");
}

#[test]
fn a_message_posted_as_get_tick_count_moves_on_has_its_time_with_the_win31_shims() {
    // Posted in the millisecond in which the PC's timer ticks, the
    // message still has the time GetTickCount gave just before.
    let code = message_time_after_step(false, 0);
    let (late, log) = run_code("ticks_msg_at_step_win31", &code, true);
    assert_eq!(late, 0, "{log}");
    let code = message_time_after_step(true, 0);
    let (late, log) = run_code("ticks_msgtime_at_step_win31", &code, true);
    assert_eq!(late, 0, "{log}");
}

#[test]
fn a_message_s_time_is_to_the_millisecond_without_the_shims() {
    let (late, log) = run_code("ticks_msg_98", &message_time_after_step(false, 5), false);
    assert!((5..54).contains(&late), "{late}\n{log}");
    let (late, log) = run_code("ticks_msgtime_98", &message_time_after_step(true, 5), false);
    assert!((5..54).contains(&late), "{late}\n{log}");
}

#[test]
fn a_timer_comes_once_a_tick_with_the_win31_shims() {
    let (step, log) = run_code("ticks_timer_win31", &timer_period(10), true);
    assert!(is_tick(step), "{step}\n{log}");
}

#[test]
fn a_timer_of_56_ms_comes_every_second_tick_with_the_win31_shims() {
    let (step, log) = run_code("ticks_timer56_win31", &timer_period(56), true);
    assert!(step == 109 || step == 110, "{step}\n{log}");
}

#[test]
fn a_timer_s_message_has_get_tick_count_s_time_with_the_win31_shims() {
    // As msgtime.c shows on Windows for Workgroups 3.11: a WM_TIMER's
    // time, and GetMessageTime, are GetTickCount's at the tick it came.
    let (late, log) = run_code("ticks_timer_msg_win31", &timer_message_late(false), true);
    assert_eq!(late, 0, "{log}");
    let (late, log) = run_code("ticks_timer_msgtime_win31", &timer_message_late(true), true);
    assert_eq!(late, 0, "{log}");
}

/// Without the shims a task's timer of 10 ms comes at its period, and with
/// `window_timers=win98` at Windows 98's ticks, 55 ms apart
/// (fixtures/probe-win16-ticks, timers.c on Windows 98 SE), give or take
/// the millisecond in which each message is taken. A task with Windows
/// 3.1's shims has Windows 3.1's ticks with either.
#[test]
fn a_timer_comes_at_its_period_or_windows_98s_ticks_without_the_shims() {
    use rust_dos::config::WindowTimers;
    let step = |test: &str, timers, win31: bool| {
        run_with(test, program(&timer_period(10), CODE), |cpu, _| {
            cpu.bus.win32.window_timers = timers;
            if win31 {
                cpu.bus.win32.shims = shims::win31::WIN31;
            }
        })
    };
    let (ms, log) = step("ticks_timer_fast", WindowTimers::default(), false);
    assert!((10..=11).contains(&ms), "{ms}\n{log}");
    let (ms, log) = step("ticks_timer_98", WindowTimers::Win98, false);
    assert!((54..=56).contains(&ms), "{ms}\n{log}");
    for (test, timers) in [
        ("ticks_timer_fast_win31", WindowTimers::Fast),
        ("ticks_timer_98_win31", WindowTimers::Win98),
    ] {
        let (ms, log) = step(test, timers, true);
        assert!(is_tick(ms), "{ms}\n{log}");
    }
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

/// The size of Bad Mojo's BADMOJO.EXE (the CD of 1996), which the game fix
/// `bad-mojo-win31-ticks` matches.
const BAD_MOJO_SIZE: usize = 511_760;

/// Bad Mojo's films end only when the game's timer of 50 ms and
/// QuickTime's of 35 ms come at once, which Windows 3.1's ticks bring
/// about and a timer at its own period may never.
#[test]
fn bad_mojo_gets_windows_3_1_s_ticks() {
    let mut file = program_named("BADMOJO", &step_of(GET_TICK_COUNT), CODE);
    assert!(file.len() <= BAD_MOJO_SIZE);
    file.resize(BAD_MOJO_SIZE, 0);
    let run = |test, fixes| {
        run_command(test, file.clone(), "BADMOJO.EXE", "", |cpu, base| {
            cpu.bus.game_fixes = fixes;
            fs::write(base.join("BADMOJO.EXE"), &file).unwrap();
        })
    };
    let (step, log) = run("ticks_bad_mojo", true);
    assert!(is_tick(step), "{step}\n{log}");
    assert!(log.contains("[game fix] bad-mojo-win31-ticks"), "{log}");
    let (step, log) = run("ticks_bad_mojo_off", false);
    assert_eq!(step, 1, "{log}");
}

/// The size of NFL Football's NFL.EXE (the two-floppy release of 1994),
/// which the game fix `nfl-football-win31-ticks` matches.
const NFL_SIZE: usize = 295_040;

/// `step_of(GET_TICK_COUNT)` as the file NFL.EXE, padded to the game's
/// size, or a byte past it when `wrong_size`.
fn as_nfl(wrong_size: bool) -> Vec<u8> {
    let mut file = program_named("NFL", &step_of(GET_TICK_COUNT), CODE);
    assert!(file.len() <= NFL_SIZE);
    file.resize(NFL_SIZE + wrong_size as usize, 0);
    file
}

/// Run `file` as NFL.EXE, with game fixes when `fixes`.
fn run_nfl(test: &str, file: Vec<u8>, fixes: bool) -> (u8, String) {
    run_command(test, file.clone(), "NFL.EXE", "", |cpu, base| {
        cpu.bus.game_fixes = fixes;
        fs::write(base.join("NFL.EXE"), file).unwrap();
    })
}

#[test]
fn nfl_football_gets_windows_3_1_s_get_tick_count() {
    // The game's play clock gains each frame's milliseconds divided by
    // 10: steps of 1 ms in frames of a few ms give it nothing, Windows
    // 3.1's steps of 54 or 55 give it 5 a tick.
    let (step, log) = run_nfl("ticks_nfl", as_nfl(false), true);
    assert!(is_tick(step), "{step}\n{log}");
    assert!(log.contains("[game fix] nfl-football-win31-ticks"), "{log}");
}

#[test]
fn nfl_football_keeps_milliseconds_without_game_fixes() {
    let (step, log) = run_nfl("ticks_nfl_off", as_nfl(false), false);
    assert_eq!(step, 1, "{log}");
}

#[test]
fn another_size_of_nfl_exe_keeps_milliseconds() {
    let (step, log) = run_nfl("ticks_nfl_size", as_nfl(true), true);
    assert_eq!(step, 1, "{log}");
}

/// Run `file` as NFL.EXE with a `game_fixes` list of `only`.
fn run_nfl_listed(test: &str, file: Vec<u8>, only: &[&str]) -> (u8, String) {
    run_command(test, file.clone(), "NFL.EXE", "", |cpu, base| {
        cpu.bus.game_fixes_only = Some(only.iter().map(|name| name.to_string()).collect());
        fs::write(base.join("NFL.EXE"), file).unwrap();
    })
}

#[test]
fn a_game_fixes_list_that_names_nfl_football_s_fix_applies_it() {
    let only = ["nfl-football-win31-ticks"];
    let (step, log) = run_nfl_listed("ticks_nfl_listed", as_nfl(false), &only);
    assert!(is_tick(step), "{step}\n{log}");
    assert!(
        log.contains("[game fix] nfl-football-win31-ticks: NFL"),
        "{log}"
    );
    assert!(!log.contains("game_fixes lists it"), "{log}");
}

#[test]
fn a_game_fixes_list_without_nfl_football_s_fix_keeps_milliseconds() {
    for (test, only) in [
        ("ticks_nfl_other", &["vampires-coffin-win31-ticks"][..]),
        ("ticks_nfl_none", &[][..]),
    ] {
        let (step, log) = run_nfl_listed(test, as_nfl(false), only);
        assert_eq!(step, 1, "{only:?}\n{log}");
        assert!(!log.contains("[game fix]"), "{only:?}\n{log}");
    }
}

#[test]
fn a_listed_fix_says_when_nfl_exe_isn_t_its_file() {
    let only = ["nfl-football-win31-ticks"];
    let (step, log) = run_nfl_listed("ticks_nfl_listed_size", as_nfl(true), &only);
    assert_eq!(step, 1, "{log}");
    assert!(
        log.contains("[game fix] nfl-football-win31-ticks: game_fixes lists it, but "),
        "{log}"
    );
}
