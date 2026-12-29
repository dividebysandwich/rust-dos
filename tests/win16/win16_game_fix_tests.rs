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

/// The size of NFL.EXE's segment 2, which `nfl-football-penalty-line`
/// matches.
const SEGMENT_2: usize = 0xE962;

/// NFL.EXE's pieces for `nfl-football-penalty-line`: segment 1 gets a DC
/// of the screen and jumps into the Penalties dialog's WM_TIMER code in
/// segment 2 where it stores the DC and calls the drawing routine, in
/// segment 3 here, which exits with the clip box's width less its height.
/// `change`, when given, changes a byte of segment 2, so the code isn't
/// the game's.
fn nfl_penalty(change: Option<usize>) -> Vec<u8> {
    let mut b = ne::Builder::new("NFL", ne::MULTIPLEDATA);
    let gdi = b.import_module("GDI");
    let user = b.import_module("USER");

    // Segment 1: push 0 / call far GetDC / mov bp,sp / sub sp,10h /
    // jmp far segment 2:C959h. Each relocation's place holds FFFFh, the
    // end of its chain.
    let one = vec![
        0x6A, 0x00, 0x9A, 0xFF, 0xFF, 0, 0, 0x8B, 0xEC, 0x83, 0xEC, 0x10, 0xEA, 0x59, 0xC9, 0xFF,
        0xFF,
    ];
    let get_dc = ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset: 3,
        target: ne::Target::Ordinal {
            module: user,
            ordinal: 66,
        },
    };
    let to_two = ne::Relocation {
        source: ne::ADDR_SELECTOR,
        additive: false,
        offset: 15,
        target: ne::Target::Internal {
            segment: 2,
            offset: 0,
        },
    };
    let text = b.segment(ne::SegmentSpec {
        data: one,
        flags: CODE,
        alloc: 0,
        relocations: vec![get_dc, to_two],
    });

    // Segment 2: the WM_TIMER code's pieces that the fix checks, around
    // mov [bp-8],ax / push [bp+0Eh] / push ax / call far the drawing
    // routine.
    let mut two = vec![0x90; SEGMENT_2];
    put(&mut two, 0xC948, &[0xFF, 0x76, 0x0E, 0x68, 0x28, 0x04, 0x9A]);
    put(&mut two, 0xC953, &[0x50, 0x9A]);
    put(
        &mut two,
        0xC959,
        &[0x89, 0x46, 0xF8, 0xFF, 0x76, 0x0E, 0x50, 0x9A, 0xFF, 0xFF, 0, 0],
    );
    put(
        &mut two,
        0xC965,
        &[0x83, 0xC4, 0x04, 0xFF, 0x76, 0x0E, 0x68, 0x28, 0x04, 0x9A],
    );
    if let Some(at) = change {
        two[at] ^= 1;
    }
    let draw = ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset: 0xC961,
        target: ne::Target::Internal {
            segment: 3,
            offset: 0,
        },
    };
    b.segment(ne::SegmentSpec {
        data: two,
        flags: CODE,
        alloc: 0,
        relocations: vec![draw],
    });

    // Segment 3, the drawing routine: push bp / mov bp,sp / push [bp+6]
    // (the DC) / push ds / push 7000h / call far GetClipBox / mov
    // ax,[7004h] / sub ax,[7006h] / mov ah,4Ch / int 21h.
    let three = vec![
        0x55, 0x8B, 0xEC, 0xFF, 0x76, 0x06, 0x1E, 0x68, 0x00, 0x70, 0x9A, 0xFF, 0xFF, 0, 0, 0xA1,
        0x04, 0x70, 0x2B, 0x06, 0x06, 0x70, 0xB4, 0x4C, 0xCD, 0x21,
    ];
    let clip_box = ne::Relocation {
        source: ne::ADDR_FARPTR,
        additive: false,
        offset: 11,
        target: ne::Target::Ordinal {
            module: gdi,
            ordinal: 77,
        },
    };
    b.segment(ne::SegmentSpec {
        data: three,
        flags: CODE,
        alloc: 0,
        relocations: vec![clip_box],
    });

    let data = b.segment(ne::SegmentSpec {
        data: Vec::new(),
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0x7100,
        relocations: Vec::new(),
    });
    b.auto_data(data, 0x400, 0x800);
    b.entry_point(text, 0);
    b.initial_stack(data, 0);
    let mut file = b.build();
    assert!(file.len() <= NFL_SIZE);
    file.resize(NFL_SIZE, 0);
    file
}

/// 312 less 260: the clip box of the button's 312x260 box.
const CLIPPED: u8 = (312 - 260) as u8;

#[test]
fn nfl_football_clips_the_penalty_animation_to_its_box() {
    let (code, log) = run_nfl("nfl_penalty", nfl_penalty(None), true);
    assert_eq!(code, CLIPPED, "{log}");
    assert!(
        log.contains("[game fix] nfl-football-penalty-line")
            && log.contains("segment 2 patched as it loads"),
        "{log}"
    );
}

#[test]
fn nfl_football_penalty_animation_is_unclipped_without_game_fixes() {
    let (code, log) = run_nfl("nfl_penalty_off", nfl_penalty(None), false);
    assert_ne!(code, CLIPPED, "{log}");
    // The drawing routine ran: no fault ended the program first.
    assert!(!log.contains("general protection fault"), "{log}");
    assert!(!log.contains("nfl-football-penalty-line"), "{log}");
}

#[test]
fn nfl_exe_with_other_timer_code_isnt_clipped() {
    // A byte of the pieces that the fix checks, not one it patches.
    let (code, log) = run_nfl("nfl_penalty_other", nfl_penalty(Some(0xC966)), true);
    assert_ne!(code, CLIPPED, "{log}");
    // The drawing routine ran: no fault ended the program first.
    assert!(!log.contains("general protection fault"), "{log}");
    assert!(log.contains("segment 2's code isn't the game's"), "{log}");
}

/// Match the pieces of BUSTER.EXE that the fix checks. Supply the return
/// from PeekMessage and record whether the loop returns, dispatches,
/// or skips a message, without loading the game.
fn brickbuster(after_peek: Option<u16>) -> Vec<u8> {
    const SIZE: usize = 79_872;
    let mut b = ne::Builder::new("BUSTER", ne::MULTIPLEDATA);
    b.segment(ne::SegmentSpec {
        data: vec![0x90],
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });

    let mut text = vec![0x90; 0x0933];
    let [lo, hi] = after_peek.unwrap_or(0x0012).to_le_bytes();
    put(
        &mut text,
        0,
        &[
            0x8B, 0xEC, // mov bp,sp
            0x83, 0xEC, 0x18, // sub sp,18h: room for the MSG
            0xC7, 0x46, 0xEA, lo, hi, // mov word [bp-16h],message
            0xC7, 0x46, 0xEC, 0x25, 0, // mov word [bp-14h],25h: quit code
            0xB8, u8::from(after_peek.is_some()), 0, // mov ax,peek result
            0xE9, 0x4A, 0x08, // jmp 085Fh
        ],
    );
    put(&mut text, 0x0806, &[0xB4, 0x4C, 0xCD, 0x21]); // exit with AL
    put(&mut text, 0x085F, &[0x0B, 0xC0, 0x74, 0x1B]); // or ax,ax / je 087Eh
    put(&mut text, 0x0863, &[0x81, 0x7E, 0xEA, 0x00, 0x02]); // cmp with WM_MOUSEMOVE
    put(&mut text, 0x0868, &[0x74, 0x14]); // je 087Eh
    put(&mut text, 0x086A, &[0xB8, 0x31, 0x4C, 0xCD, 0x21]); // dispatch path
    put(&mut text, 0x087E, &[0xB8, 0x32, 0x4C, 0xCD, 0x21]); // skip path
    put(&mut text, 0x08EF, &[0x8B, 0x46, 0xEC, 0xE9, 0x11, 0xFF]); // return path
    let text = b.segment(ne::SegmentSpec {
        data: text,
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    let data = b.segment(ne::SegmentSpec {
        data: vec![0; 16],
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0,
        relocations: Vec::new(),
    });
    b.auto_data(data, 0x400, 0x800);
    b.entry_point(text, 0);
    b.initial_stack(data, 0);
    let mut file = b.build();
    assert!(file.len() <= SIZE);
    file.resize(SIZE, 0);
    file
}

fn run_brickbuster(test: &str, message: Option<u16>, fixes: bool) -> (u8, String) {
    let file = brickbuster(message);
    run_command(test, file.clone(), "BUSTER.EXE", "", |cpu, base| {
        cpu.bus.game_fixes = fixes;
        fs::write(base.join("BUSTER.EXE"), file).unwrap();
    })
}

#[test]
fn brickbuster_returns_the_quit_code_when_peek_message_finds_wm_quit() {
    let (code, log) = run_brickbuster("brickbuster_quit", Some(0x0012), true);
    assert_eq!(code, 0x25, "{log}");
    assert!(log.contains("[game fix] brickbuster-quit"), "{log}");

    let (code, log) = run_brickbuster("brickbuster_quit_off", Some(0x0012), false);
    assert_eq!(code, 0x31, "{log}");
}

#[test]
fn brickbuster_keeps_the_empty_mouse_move_and_dispatch_paths() {
    for (name, message, want) in [
        ("brickbuster_empty", None, 0x32),
        ("brickbuster_mouse_move", Some(0x0200), 0x32),
        ("brickbuster_command", Some(0x0111), 0x31),
    ] {
        let (code, log) = run_brickbuster(name, message, true);
        assert_eq!(code, want, "{log}");
        assert!(log.contains("[game fix] brickbuster-quit"), "{log}");
    }
}
