//! Game fixes that patch a Win16 program's code segments as the built-in
//! Windows loads them (`game_fixes::Kind::Win16ProgramAtLoad`): NFL
//! Football's `nfl-football-coin-toss-flag`, which stops the coin toss's
//! animations as the game leaves the coin toss. The program here is NFL.EXE
//! as far as the fix looks at it: the pieces of its segments 1 and 3 that
//! the fix checks and patches, made byte by byte, with test code around
//! them that runs the patched path and ends with what it saw as its exit
//! code.

use crate::win16;

use rust_dos_ne as ne;
use std::fs;
use win16::{CODE, run_command};

/// The size of NFL Football's NFL.EXE, and of its segment 1, which the
/// fix matches.
const NFL_SIZE: usize = 295_040;
const SEGMENT_1: usize = 0xE5E2;

/// Where the test's StopAnim records the slots it stopped, a bit each,
/// in the data segment.
const STOPPED: u16 = 0x7000;

/// Put `bytes` at `at` in `segment`.
fn put(segment: &mut [u8], at: usize, bytes: &[u8]) {
    segment[at..at + bytes.len()].copy_from_slice(bytes);
}

/// NFL.EXE's pieces, with the animation slots `running` (0 to 2) set
/// running before the test code jumps into the screen routine where it
/// leaves the coin toss with no child window left. `change`, when given,
/// changes a byte of a segment, 1 or 3, at an offset, so the code isn't
/// the game's.
fn nfl(running: &[u8], change: Option<(u8, usize)>) -> Vec<u8> {
    let mut b = ne::Builder::new("NFL", ne::MULTIPLEDATA);
    let gdi = b.import_module("GDI");

    // Segment 1: the screen routine's pieces.
    let mut one = vec![0x90; SEGMENT_1];
    let mut start = vec![0x8B, 0xEC]; // mov bp,sp
    for slot in 0..3u16 {
        let flag = 0x68AE + 0x16 * slot;
        let [lo, hi] = flag.to_le_bytes();
        let on = running.contains(&(slot as u8)) as u8;
        start.extend_from_slice(&[0xC6, 0x06, lo, hi, on]); // mov byte [flag],on
    }
    start.extend_from_slice(&[0x33, 0xC0]); // xor ax,ax: no child left
    let jump = (0x038E - (start.len() as i32 + 3)) as u16;
    start.push(0xE9); // jmp 038Eh
    start.extend_from_slice(&jump.to_le_bytes());
    put(&mut one, 0, &start);
    // 036Fh, where the game goes on: exit with the slots stopped.
    let [lo, hi] = STOPPED.to_le_bytes();
    put(&mut one, 0x036F, &[0xA0, lo, hi, 0xB4, 0x4C, 0xCD, 0x21]);
    // The loop over the main window's children, which the test leaves
    // at its end: push ax / call far DestroyWindow, then GetWindow.
    put(&mut one, 0x0378, &[0x50, 0x9A, 0, 0, 0, 0]);
    put(
        &mut one,
        0x037E,
        &[
            0x8E, 0x06, 0x24, 0x54, 0x26, 0xFF, 0x36, 0x3E, 0x27, 0x6A, 0x05, 0x9A, 0, 0, 0, 0,
        ],
    );
    put(
        &mut one,
        0x038E,
        &[0x89, 0x46, 0xFC, 0x0B, 0xC0, 0x75, 0xE3],
    );
    // push [162h] / call far DeleteObject / jmp 036Fh.
    put(
        &mut one,
        0x0395,
        &[0xFF, 0x36, 0x62, 0x01, 0x9A, 0xFF, 0xFF, 0, 0, 0xEB, 0xCF],
    );
    if let Some((1, at)) = change {
        one[at] ^= 1;
    }
    let delete_object = ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset: 0x039A,
        target: ne::Target::Ordinal {
            module: gdi,
            ordinal: 69,
        },
    };
    let text = b.segment(ne::SegmentSpec {
        data: one,
        flags: CODE,
        alloc: 0,
        relocations: vec![delete_object],
    });

    // Segment 2: the data, with the slots' running flags at 68AEh on.
    let data = b.segment(ne::SegmentSpec {
        data: Vec::new(),
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0x7100,
        relocations: Vec::new(),
    });

    // Segment 3: StopAnim(slot) at 076Eh, which records the slot and
    // clears its running flag as the game's does.
    let mut three = vec![0x90; 0x800];
    put(&mut three, 0x076E, &[0x55, 0x8B, 0xEC, 0x33, 0xC0, 0x9A]);
    put(&mut three, 0x0774, &[0xFF, 0xFF, 0, 0]); // call far its stack check
    let mut record = vec![
        0x8A, 0x4E, 0x06, // mov cl,[bp+6]
        0xB3, 0x01, // mov bl,1
        0xD2, 0xE3, // shl bl,cl
    ];
    record.extend_from_slice(&[0x08, 0x1E, lo, hi]); // or [STOPPED],bl
    record.extend_from_slice(&[0x8A, 0x46, 0x06, 0x2A, 0xE4]); // mov al,[bp+6] / sub ah,ah
    let jump = (0x079F - (0x0778 + record.len() as i32 + 3)) as u16;
    record.push(0xE9); // jmp 079Fh
    record.extend_from_slice(&jump.to_le_bytes());
    put(&mut three, 0x0778, &record);
    // imul bx,ax,16h / mov [bx+68AEh],ah / pop bp / retf.
    put(
        &mut three,
        0x079F,
        &[0x6B, 0xD8, 0x16, 0x88, 0xA7, 0xAE, 0x68, 0x5D, 0xCB],
    );
    put(&mut three, 0x07F0, &[0xCB]); // the stack check: retf
    if let Some((3, at)) = change {
        three[at] ^= 1;
    }
    let check = ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset: 0x0774,
        target: ne::Target::Internal {
            segment: 3,
            offset: 0x07F0,
        },
    };
    b.segment(ne::SegmentSpec {
        data: three,
        flags: CODE,
        alloc: 0,
        relocations: vec![check],
    });

    b.auto_data(data, 0x400, 0x800);
    b.entry_point(text, 0);
    b.initial_stack(data, 0);
    let mut file = b.build();
    assert!(file.len() <= NFL_SIZE);
    file.resize(NFL_SIZE, 0);
    file
}

/// Run `file` as NFL.EXE, with game fixes when `fixes`: the slots its
/// StopAnim stopped, a bit each, and the log.
fn run_nfl(test: &str, file: Vec<u8>, fixes: bool) -> (u8, String) {
    run_command(test, file.clone(), "NFL.EXE", "", |cpu, base| {
        cpu.bus.game_fixes = fixes;
        fs::write(base.join("NFL.EXE"), file).unwrap();
    })
}

#[test]
fn nfl_football_stops_the_running_animations_as_it_leaves_the_coin_toss() {
    // The flag in slot 0 and the referee in slot 2 run; slot 1 is free,
    // and stopping it would free its block a second time.
    let (stopped, log) = run_nfl("nfl_coin_toss", nfl(&[0, 2], None), true);
    assert_eq!(stopped, 0b101, "{log}");
    assert!(
        log.contains("[game fix] nfl-football-coin-toss-flag")
            && log.contains("segment 1 patched as it loads"),
        "{log}"
    );
}

#[test]
fn nfl_football_stops_no_animation_when_none_runs() {
    let (stopped, log) = run_nfl("nfl_coin_toss_none", nfl(&[], None), true);
    assert_eq!(stopped, 0, "{log}");
}

#[test]
fn nfl_football_leaves_its_animations_running_without_game_fixes() {
    let (stopped, log) = run_nfl("nfl_coin_toss_off", nfl(&[0, 1, 2], None), false);
    assert_eq!(stopped, 0, "{log}");
    assert!(!log.contains("nfl-football-coin-toss-flag"), "{log}");
}

#[test]
fn nfl_exe_with_other_code_isnt_patched() {
    // A byte of the loop that the fix checks, not the one it patches.
    let (stopped, log) = run_nfl("nfl_coin_toss_other", nfl(&[0, 2], Some((1, 0x0381))), true);
    assert_eq!(stopped, 0, "{log}");
    assert!(log.contains("segment 1's code isn't the game's"), "{log}");
    assert!(!log.contains("patched as it loads"), "{log}");
}

#[test]
fn nfl_exe_with_other_code_in_segment_3_has_neither_segment_patched() {
    // A byte of StopAnim that the fix checks: segment 1, which matches,
    // stays as it is too, so its added code never calls segment 3.
    let (stopped, log) = run_nfl(
        "nfl_coin_toss_other3",
        nfl(&[0, 2], Some((3, 0x07A1))),
        true,
    );
    assert_eq!(stopped, 0, "{log}");
    assert!(log.contains("segment 3's code isn't the game's"), "{log}");
    assert!(!log.contains("patched as it loads"), "{log}");
}
