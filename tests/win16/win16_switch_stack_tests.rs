//! KERNEL's SwitchStackTo and SwitchStackBack. The programs are made byte
//! by byte (tests/common/win16). The expected values are what
//! tests/win16/data/switch-stack got on one copy of Windows 98 SE, run in
//! rust-dos. Where a test checks something else, its comment says so.

use crate::task_program::Program;
use crate::win16;

use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_ne as ne;
use win16::Code;

/// KERNEL's ordinals.
const GLOBAL_ALLOC: u16 = 15;
const GLOBAL_LOCK: u16 = 18;
const YIELD: u16 = 29;
const SWITCH_STACK_TO: u16 = 108;
const SWITCH_STACK_BACK: u16 = 109;
const WIN_EXEC: u16 = 166;

/// USER's ordinals.
const PEEK_MESSAGE: u16 = 109;
const POST_MESSAGE: u16 = 110;

const PM_REMOVE: u16 = 1;

/// A message above those of the system's controls.
const TEST_MESSAGE: u16 = 0x0440;

/// The block's size, and what `make_block` puts in each of its words.
const BLOCK_SIZE: u16 = 0x6000;
const FILL: u16 = 0x5A5A;

/// Words in the program's data segment, which isn't the block: the
/// block's selector, then SS, SP and BP (three words, `keep_place`) before
/// and after the switch, and what each test keeps.
const BLOCK: u8 = 0x30;
const OLD: u8 = 0x32;
const OLD_SP: u8 = OLD + 2;
const OLD_BP: u8 = OLD + 4;
const NEW: u8 = 0x38;
const KEPT: u8 = 0x3E;
const PEER: u8 = 0x40;
const READY: u8 = 0x42;
const GO: u8 = 0x44;
const BACK: u8 = 0x46;
const TRIES: u8 = 0x48;

/// One of the probe's cases: BP - SP before the call, uStackPointer and
/// uStackTop.
#[derive(Clone, Copy)]
struct Case {
    length: u16,
    pointer: u16,
    top: u16,
}

/// Case T1, which the tests use that need only one.
const T1: Case = Case {
    length: 0x10,
    pointer: 0x2000,
    top: 0x1000,
};

/// ES = the program's data segment, through a relocation, so that nothing
/// depends on which registers the two functions keep. It changes no other
/// register and no flags, and writes one word below SP.
fn es_data(code: &mut Code) {
    let at = code.here() + 1;
    let data = ne::Target::Internal {
        segment: 2,
        offset: 0,
    };
    code.push(0xFFFF)
        .fixup(at, ne::ADDR_SELECTOR, data)
        .emit(&[0x07]); // pop es
}

/// ES = the selector in the word at `at`.
fn es_kept(code: &mut Code, at: u8) {
    es_data(code);
    code.emit(&[0x26, 0x8E, 0x06, at, 0x00]); // mov es,es:[at]
}

/// End the program with exit code `exit` unless ZF is set.
fn need_equal(code: &mut Code, exit: u8) {
    code.emit(&[
        0x74, 0x06, // je on
        0xB0, exit, // mov al,exit
    ])
    .exit_al();
}

/// End the program with exit code `exit` if AX is 0.
fn need_ax(code: &mut Code, exit: u8) {
    code.emit(&[
        0x0B, 0xC0, // or ax,ax
        0x75, 0x06, // jnz on
        0xB0, exit, // mov al,exit
    ])
    .exit_al();
}

/// Set the word at `at` to `value`. It leaves the program's data segment
/// in ES.
fn set_word(code: &mut Code, at: u8, value: u16) {
    es_data(code);
    let [lo, hi] = value.to_le_bytes();
    code.emit(&[0x26, 0xC7, 0x06, at, 0x00, lo, hi]); // mov word es:[at],value
}

/// Keep SS, SP and BP at `at`. It changes BX and ES.
fn keep_place(code: &mut Code, at: u8) {
    es_data(code);
    let (sp_at, bp_at) = (at + 2, at + 4);
    code.emit(&[
        0x8C, 0xD3, // mov bx,ss
        0x26, 0x89, 0x1E, at, 0x00, // mov es:[at],bx
        0x8B, 0xDC, // mov bx,sp
        0x26, 0x89, 0x1E, sp_at, 0x00, // mov es:[sp_at],bx
        0x26, 0x89, 0x2E, bp_at, 0x00, // mov es:[bp_at],bp
    ]);
}

/// End the program with exit code `exit` unless SS is the word at `at`.
/// It changes BX, ES and the flags.
fn need_ss(code: &mut Code, at: u8, exit: u8) {
    es_data(code);
    code.emit(&[
        0x8C, 0xD3, // mov bx,ss
        0x26, 0x3B, 0x1E, at, 0x00, // cmp bx,es:[at]
    ]);
    need_equal(code, exit);
}

/// End the program with exit code `exit` unless SP is `sp` and BP is `bp`.
/// It changes BX and the flags, and doesn't use the stack.
fn need_sp_bp(code: &mut Code, sp: u16, bp: u16, exit: u8) {
    let [lo, hi] = sp.to_le_bytes();
    code.emit(&[
        0x8B, 0xDC, // mov bx,sp
        0x81, 0xFB, lo, hi, // cmp bx,sp's value
    ]);
    need_equal(code, exit);
    let [lo, hi] = bp.to_le_bytes();
    code.emit(&[0x81, 0xFD, lo, hi]); // cmp bp,bp's value
    need_equal(code, exit);
}

/// End the program with exit code `exit` unless SS, SP and BP are the ones
/// that `keep_place` kept at `at`. AX and DX stay as they are.
fn need_place(code: &mut Code, at: u8, exit: u8) {
    need_ss(code, at, exit);
    let (sp_at, bp_at) = (at + 2, at + 4);
    code.emit(&[
        0x8B, 0xDC, // mov bx,sp
        0x26, 0x3B, 0x1E, sp_at, 0x00, // cmp bx,es:[sp_at]
    ]);
    need_equal(code, exit);
    code.emit(&[0x26, 0x3B, 0x2E, bp_at, 0x00]); // cmp bp,es:[bp_at]
    need_equal(code, exit);
}

/// Set SI and DI to known values and keep DS at KEPT, for `need_si_di_ds`.
/// It changes ES.
fn keep_si_di_ds(code: &mut Code) {
    es_data(code);
    code.emit(&[
        0xBE, 0x51, 0x51, // mov si,5151h
        0xBF, 0xD1, 0xD1, // mov di,0D1D1h
        0x26, 0x8C, 0x1E, KEPT, 0x00, // mov es:[KEPT],ds
    ]);
}

/// End the program with exit code `exit` unless SI, DI and DS are the ones
/// from `keep_si_di_ds`. In the probe, neither function changes them. It
/// changes BX, ES and the flags.
fn need_si_di_ds(code: &mut Code, exit: u8) {
    code.emit(&[0x81, 0xFE, 0x51, 0x51]); // cmp si,5151h
    need_equal(code, exit);
    code.emit(&[0x81, 0xFF, 0xD1, 0xD1]); // cmp di,0D1D1h
    need_equal(code, exit);
    es_data(code);
    code.emit(&[
        0x8C, 0xDB, // mov bx,ds
        0x26, 0x3B, 0x1E, KEPT, 0x00, // cmp bx,es:[KEPT]
    ]);
    need_equal(code, exit);
}

/// End the program with exit code `exit` unless DX:AX is `value`.
fn need_dx_ax(code: &mut Code, value: u32, exit: u8) {
    let [a, b, c, d] = value.to_le_bytes();
    code.emit(&[0x3D, a, b]); // cmp ax,value
    need_equal(code, exit);
    code.emit(&[0x81, 0xFA, c, d]); // cmp dx,value >> 16
    need_equal(code, exit);
}

/// DX:AX = `value`.
fn set_dx_ax(code: &mut Code, value: u32) {
    let [a, b, c, d] = value.to_le_bytes();
    code.emit(&[
        0xB8, a, b, // mov ax,value
        0xBA, c, d, // mov dx,value >> 16
    ]);
}

/// End the program with exit code `exit` unless the block's word at
/// `offset` is `value`. It changes ES and the flags.
fn need_block(code: &mut Code, offset: u16, value: u16, exit: u8) {
    es_kept(code, BLOCK);
    let [o0, o1] = offset.to_le_bytes();
    let [v0, v1] = value.to_le_bytes();
    code.emit(&[0x26, 0x81, 0x3E, o0, o1, v0, v1]); // cmp word es:[offset],value
    need_equal(code, exit);
}

/// Allocate the block, its selector in the word at BLOCK, and fill it with
/// FILL. Exit code `exit` without one.
fn make_block(code: &mut Code, exit: u8) {
    code.push(0x0040) // GMEM_FIXED | GMEM_ZEROINIT
        .push(0)
        .push(BLOCK_SIZE)
        .call("KERNEL", GLOBAL_ALLOC)
        .emit(&[0x50]) // push ax
        .call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x8B, 0xC2]); // mov ax,dx
    need_ax(code, exit);
    es_data(code);
    code.emit(&[0x26, 0x89, 0x16, BLOCK, 0x00]); // mov es:[BLOCK],dx
    let [c0, c1] = (BLOCK_SIZE / 2).to_le_bytes();
    let [f0, f1] = FILL.to_le_bytes();
    code.emit(&[
        0x8E, 0xC2, // mov es,dx
        0x33, 0xFF, // xor di,di
        0xB9, c0, c1, // mov cx,BLOCK_SIZE / 2
        0xB8, f0, f1,   // mov ax,FILL
        0xFC, // cld
        0xF3, 0xAB, // rep stosw
    ]);
}

/// The word that `make_frame` puts at BP - 2 * `i`.
fn frame_word(i: u16) -> u16 {
    0x1100 + i
}

/// BP = SP, and then push `length` bytes of known words.
fn make_frame(code: &mut Code, length: u16) {
    code.emit(&[0x8B, 0xEC]); // mov bp,sp
    for i in 1..=length / 2 {
        code.push(frame_word(i));
    }
}

/// End the program with exit code `exit` unless `make_frame`'s words are
/// below BP. It reads them through SS.
fn need_frame(code: &mut Code, length: u16, exit: u8) {
    for i in 1..=length / 2 {
        let [lo, hi] = frame_word(i).to_le_bytes();
        let below = (2 * i as u8).wrapping_neg();
        code.emit(&[0x81, 0x7E, below, lo, hi]); // cmp word [bp-2*i],its value
        need_equal(code, exit);
    }
}

/// SwitchStackTo(the block, `case`'s pointer, `case`'s top).
fn switch_to(code: &mut Code, case: Case) {
    es_data(code);
    code.emit(&[0x26, 0xFF, 0x36, BLOCK, 0x00]) // push word es:[BLOCK]
        .push(case.pointer)
        .push(case.top)
        .call("KERNEL", SWITCH_STACK_TO);
}

fn switch_back(code: &mut Code) {
    code.call("KERNEL", SWITCH_STACK_BACK);
}

/// End the program with exit code `exit` unless the switch left these as
/// the probe has them. The block has the old SP - 2 at offset 2, the old
/// SS at 4, uStackTop at 0Ah and uStackPointer at 0Ch and 0Eh, and the old
/// BP is at the old SP - 2. `keep_place` kept the old SS, SP and BP at
/// OLD. It changes BX, CX, ES and the flags.
fn need_switch_words(code: &mut Code, case: Case, exit: u8) {
    es_data(code);
    code.emit(&[
        0x26, 0x8B, 0x1E, OLD_SP, 0x00, // mov bx,es:[OLD_SP]
        0x83, 0xEB, 0x02, // sub bx,2
        0x26, 0x8B, 0x0E, OLD, 0x00, // mov cx,es:[OLD]
        0x26, 0x8E, 0x06, BLOCK, 0x00, // mov es,es:[BLOCK]
        0x26, 0x3B, 0x1E, 0x02, 0x00, // cmp bx,es:[2]
    ]);
    need_equal(code, exit);
    code.emit(&[0x26, 0x3B, 0x0E, 0x04, 0x00]); // cmp cx,es:[4]
    need_equal(code, exit);
    need_bounds(code, case, exit);
    es_data(code);
    code.emit(&[
        0x26, 0x8B, 0x1E, OLD_SP, 0x00, // mov bx,es:[OLD_SP]
        0x26, 0x8B, 0x0E, OLD_BP, 0x00, // mov cx,es:[OLD_BP]
        0x26, 0x8E, 0x06, OLD, 0x00, // mov es,es:[OLD]
        0x26, 0x3B, 0x4F, 0xFE, // cmp cx,es:[bx-2]
    ]);
    need_equal(code, exit);
}

/// End the program with exit code `exit` unless the block has uStackTop
/// and uStackPointer, as in `need_switch_words`. In the probe, they stay
/// after SwitchStackBack.
fn need_bounds(code: &mut Code, case: Case, exit: u8) {
    need_block(code, 0x0A, case.top, exit);
    need_block(code, 0x0C, case.pointer, exit);
    need_block(code, 0x0E, case.pointer, exit);
}

/// Exit code 1 if all of it is right. While switched: 2 the wrong SS, 3
/// the wrong SP or BP, 4 the wrong words of the switch
/// (`need_switch_words`), 5 a word changed at offset 0, 6, 8 or
/// uStackPointer, 6 the wrong copied words or no 0 above them. After the
/// switch back: 7 DX:AX changed, 8 the wrong SS, SP or BP, 9 the words at
/// offsets 2 and 4 aren't 0, 11 other words that should stay changed, 12
/// the old stack's frame changed. SI, DI or DS changed: 13 while switched,
/// 14 after the switch back. 10: no block.
///
/// Without `switched`, the program makes neither call. Then 3 can also
/// mean the wrong SS, and 4 means that one of the words the switch writes
/// or copies to has changed in the block.
fn pair_program(case: Case, switched: bool) -> Vec<u8> {
    let Case {
        length, pointer, ..
    } = case;
    let mut code = Code::new();
    make_block(&mut code, 10);
    make_frame(&mut code, length);
    keep_place(&mut code, OLD);
    keep_si_di_ds(&mut code);
    if switched {
        switch_to(&mut code, case);
        // First, as the other checks use the stack.
        need_sp_bp(&mut code, pointer - length, pointer, 3);
        need_ss(&mut code, BLOCK, 2);
        need_switch_words(&mut code, case, 4);
        need_copy(&mut code, case, 6);
    } else {
        need_place(&mut code, OLD, 3);
        for offset in [0x02, 0x04, 0x0A, 0x0C, 0x0E] {
            need_block(&mut code, offset, FILL, 4);
        }
        for i in 1..=length / 2 {
            need_block(&mut code, pointer - 2 * i, FILL, 4);
        }
    }
    for offset in [0x00, 0x06, 0x08, pointer] {
        need_block(&mut code, offset, FILL, 5);
    }
    need_si_di_ds(&mut code, 13);
    set_dx_ax(&mut code, 0x5678_1234);
    if switched {
        switch_back(&mut code);
    }
    need_dx_ax(&mut code, 0x5678_1234, 7);
    need_place(&mut code, OLD, 8);
    need_si_di_ds(&mut code, 14);
    if switched {
        need_block(&mut code, 0x02, 0, 9);
        need_block(&mut code, 0x04, 0, 9);
        need_bounds(&mut code, case, 11);
        need_copy(&mut code, case, 11);
    }
    need_frame(&mut code, length, 12);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    win16::program(&code, win16::CODE)
}

/// End the program with exit code `exit` unless the words from the old SP
/// to the old BP - 4 are at the same distances below uStackPointer, with a
/// 0 in the word just below it.
fn need_copy(code: &mut Code, case: Case, exit: u8) {
    for i in 2..=case.length / 2 {
        need_block(code, case.pointer - 2 * i, frame_word(i), exit);
    }
    need_block(code, case.pointer - 2, 0, exit);
}

/// The probe's cases T1, T2, T7 and T6: each of its three values of
/// BP - SP, with uStackTop below, at and above uStackPointer. The frames
/// aren't the probe's, only their lengths are: the test needs known words
/// between SP and BP.
const CASES: [(&str, Case); 4] = [
    ("t1", T1),
    (
        "t2",
        Case {
            length: 0x10,
            pointer: 0x2200,
            top: 0x2200,
        },
    ),
    (
        "t7",
        Case {
            length: 0x12,
            pointer: 0x2000,
            top: 0x1000,
        },
    ),
    (
        "t6",
        Case {
            length: 0x3C,
            pointer: 0x1E00,
            top: 0x3000,
        },
    ),
];

#[test]
fn the_pair_switches_the_stack_and_back() {
    for (name, case) in CASES {
        let test = format!("switch_stack_pair_{name}");
        let (exit, log) = win16::run(&test, pair_program(case, true));
        assert_eq!(exit, 1, "{name}: {log}");
    }
}

#[test]
fn the_same_steps_without_the_pair_change_nothing() {
    for (name, case) in CASES {
        let test = format!("switch_stack_pair_control_{name}");
        let (exit, log) = win16::run(&test, pair_program(case, false));
        assert_eq!(exit, 1, "{name}: {log}");
    }
}

/// This checks our own rule, which the probe didn't test: with BP at or
/// below SP, nothing is copied, the word below uStackPointer isn't set to
/// 0, and SP is uStackPointer. If BP - SP wrapped around, the copy could
/// reach almost 64 KB.
///
/// Exit code 1 if all of it is right. While switched: 2 the wrong SS, 3
/// the wrong SP or BP, 4 the wrong words of the switch, 5 a word below
/// uStackPointer changed. After the switch back: 8 the wrong SS, SP or BP.
/// 10: no block.
#[test]
fn with_bp_at_or_below_sp_nothing_is_copied() {
    for (name, set_bp) in [
        ("equal", [0x8B, 0xEC]), // mov bp,sp
        ("below", [0x33, 0xED]), // xor bp,bp
    ] {
        let mut code = Code::new();
        make_block(&mut code, 10);
        code.emit(&set_bp);
        keep_place(&mut code, OLD);
        switch_to(&mut code, T1);
        need_sp_bp(&mut code, T1.pointer, T1.pointer, 3);
        // Before anything uses the stack, which would write here.
        let [lo, hi] = FILL.to_le_bytes();
        code.emit(&[
            0x36, 0x81, 0x7F, 0xFE, lo, hi, // cmp word ss:[bx-2],FILL (BX is SP)
        ]);
        need_equal(&mut code, 5);
        need_ss(&mut code, BLOCK, 2);
        need_switch_words(&mut code, T1, 4);
        for offset in [0x10, 0x1000, T1.pointer - 0x10, T1.pointer - 4] {
            need_block(&mut code, offset, FILL, 5);
        }
        switch_back(&mut code);
        need_place(&mut code, OLD, 8);
        code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
        let program = win16::program(&code, win16::CODE);
        let (exit, log) = win16::run(&format!("switch_stack_bp_{name}"), program);
        assert_eq!(exit, 1, "{name}: {log}");
    }
}

/// The program sends its own window a message. Its procedure runs on the
/// stack that the program has then, and returns DX:AX. Our callbacks
/// always run on the stack of the 16-bit code that waits for them. The
/// documentation says nothing about messages while switched, and the probe
/// sent none.
///
/// Exit code 1 if all of it is right. 2: the wrong SS before the call, 3:
/// the wrong DX:AX, 4: SS, SP or BP changed over the call, 5: the
/// procedure had the wrong SS, 6: the wrong SS, SP or BP at the end, 7: the
/// frame changed. 10: no block.
fn message_program(switched: bool) -> Vec<u8> {
    let stack = if switched { BLOCK } else { OLD };
    let mut p = Program::default();
    p.create_window(b"QR\0");
    set_word(&mut p.code, KEPT, 0);
    p.subclass(b"QR\0", TEST_MESSAGE, |p| {
        es_data(&mut p.code);
        p.code.emit(&[
            0x8C, 0xD3, // mov bx,ss
            0x26, 0x89, 0x1E, KEPT, 0x00, // mov es:[KEPT],bx
        ]);
        set_dx_ax(&mut p.code, 0x5678_1234);
    });
    make_block(&mut p.code, 10);
    make_frame(&mut p.code, T1.length);
    keep_place(&mut p.code, OLD);
    if switched {
        switch_to(&mut p.code, T1);
    }
    need_ss(&mut p.code, stack, 2);
    keep_place(&mut p.code, NEW);
    p.send_to_window(b"QR\0", TEST_MESSAGE);
    need_dx_ax(&mut p.code, 0x5678_1234, 3);
    need_place(&mut p.code, NEW, 4);
    es_data(&mut p.code);
    p.code.emit(&[
        0x26, 0x8B, 0x1E, KEPT, 0x00, // mov bx,es:[KEPT]
        0x26, 0x3B, 0x1E, stack, 0x00, // cmp bx,es:[stack]
    ]);
    need_equal(&mut p.code, 5);
    if switched {
        switch_back(&mut p.code);
    }
    need_place(&mut p.code, OLD, 6);
    need_frame(&mut p.code, T1.length, 7);
    p.code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    p.build(None)
}

#[test]
fn a_message_while_switched_runs_on_the_new_stack() {
    let (exit, log) = win16::run("switch_stack_message", message_program(true));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_message_without_the_pair_runs_on_the_old_stack() {
    let (exit, log) = win16::run("switch_stack_message_control", message_program(false));
    assert_eq!(exit, 1, "{log}");
}

/// How often a task checks for something before it gives up.
const MOST_TRIES: u16 = 1000;

/// Run `poll`, which clears ZF when it finds what it looks for, and Yield
/// until it does. After `MOST_TRIES`, the program ends with exit code
/// `exit`, so it can't wait for a task that has failed. It changes ES.
/// When `poll` finds it, the other registers stay as it left them.
fn wait_for(p: &mut Program, exit: u8, poll: impl FnOnce(&mut Program)) {
    set_word(&mut p.code, TRIES, MOST_TRIES);
    let again = p.code.here();
    poll(p);
    p.code.emit(&[0x0F, 0x85, 0x00, 0x00]); // jnz near done
    let done_at = p.code.here() - 2;
    es_data(&mut p.code);
    p.code
        .emit(&[
            0x26, 0xFF, 0x0E, TRIES, 0x00, // dec word es:[TRIES]
            0x75, 0x06, // jnz on
            0xB0, exit, // mov al,exit
        ])
        .exit_al()
        .call("KERNEL", YIELD);
    let [lo, hi] = again.wrapping_sub(p.code.here() + 3).to_le_bytes();
    p.code.emit(&[0xE9, lo, hi]); // jmp near again
    let done = p.code.here();
    p.code.patch(done_at, done - (done_at + 2));
}

/// `wait_for` until the word at `at` in the data segment isn't 0.
fn wait_for_word(p: &mut Program, at: u8, exit: u8) {
    wait_for(p, exit, |p| {
        es_data(&mut p.code);
        p.code.emit(&[0x26, 0x83, 0x3E, at, 0x00, 0x00]); // cmp word es:[at],0
    });
}

/// What went wrong, by the exit code (as the log has it) of the task that
/// failed.
const TASK_ERRORS: &[(&str, &str)] = &[
    ("11", "T.EXE: CHILD.EXE didn't start"),
    ("12", "T.EXE: CHILD.EXE's window didn't appear"),
    ("13", "T.EXE: it got no block"),
    ("14", "T.EXE: the wrong SS after the switch"),
    ("15", "T.EXE: the message wasn't posted"),
    ("16", "T.EXE: CHILD.EXE didn't say that it had switched"),
    ("17", "T.EXE: SS, SP or BP changed while it waited"),
    ("18", "T.EXE: the wrong SS, SP or BP at the end"),
    ("21", "CHILD.EXE: it got no block"),
    ("22", "CHILD.EXE: it got no window"),
    ("23", "CHILD.EXE: no message came from T.EXE"),
    ("24", "CHILD.EXE: the wrong SS after the switch"),
    ("25", "CHILD.EXE: T.EXE didn't tell it to go on"),
    ("26", "CHILD.EXE: SS, SP or BP changed while it waited"),
    ("27", "CHILD.EXE: the wrong SS, SP or BP at the end"),
];

/// SwitchStackTo is documented to change the current task's stack (SDK
/// Programmer's Reference, volume 2). So each task has to go back to its
/// own, though another switched in between. The probe ran only one task.
/// The order is:
/// 1. T.EXE switches, and posts CHILD.EXE a message with its data
///    segment's selector.
/// 2. CHILD.EXE switches, writes its own data segment's selector to
///    T.EXE's READY word, and waits while it's switched.
/// 3. T.EXE checks its stack, switches back and checks it again. It then
///    sets CHILD.EXE's GO word and ends with exit code 1.
/// 4. CHILD.EXE does the same with its own stack, and ends with exit code
///    7.
///
/// They write to each other's data through the LDT they share. Every wait
/// has a limit, so when one task fails, the other gives up too. The error
/// can name both tasks, and doesn't say which failed first. TASK_ERRORS
/// has the exit codes of failed checks.
fn run_two_tasks(test: &str, switched: bool) {
    let stack = if switched { BLOCK } else { OLD };

    let mut child = Program::default();
    set_word(&mut child.code, GO, 0);
    make_block(&mut child.code, 0x21);
    child.msg_space();
    child.create_window(b"QB\0");
    need_ax(&mut child.code, 0x22);
    wait_for(&mut child, 0x23, |p| {
        p.code.emit(&[0x8B, 0xFC]); // mov di,sp (the MSG)
        p.push_msg();
        p.code
            .push(0)
            .push(TEST_MESSAGE)
            .push(TEST_MESSAGE)
            .push(PM_REMOVE)
            .call("USER", PEEK_MESSAGE)
            .emit(&[0x0B, 0xC0]); // or ax,ax
    });
    child.code.emit(&[
        0x8B, 0xFC, // mov di,sp
        0x36, 0x8B, 0x4D, 0x04, // mov cx,ss:[di+4] (wParam)
    ]);
    es_data(&mut child.code);
    child.code.emit(&[0x26, 0x89, 0x0E, PEER, 0x00]); // mov es:[PEER],cx
    make_frame(&mut child.code, T1.length);
    keep_place(&mut child.code, OLD);
    if switched {
        switch_to(&mut child.code, T1);
    }
    need_ss(&mut child.code, stack, 0x24);
    keep_place(&mut child.code, NEW);
    es_data(&mut child.code);
    child.code.emit(&[
        0x8C, 0xC3, // mov bx,es
        0x26, 0x8E, 0x06, PEER, 0x00, // mov es,es:[PEER]
        0x26, 0x89, 0x1E, READY, 0x00, // mov es:[READY],bx
    ]);
    wait_for_word(&mut child, GO, 0x25);
    need_place(&mut child.code, NEW, 0x26);
    if switched {
        switch_back(&mut child.code);
    }
    need_place(&mut child.code, OLD, 0x27);
    child.code.emit(&[0xB0, 0x07]).exit_al(); // mov al,7

    let mut p = Program::default();
    set_word(&mut p.code, READY, 0);
    p.push_string(b"C:\\CHILD.EXE\0");
    p.code.push(1).call("KERNEL", WIN_EXEC).emit(&[
        0x3D, 0x20, 0x00, // cmp ax,32
        0x73, 0x06, // jae on
        0xB0, 0x11, // mov al,11h
    ]);
    p.code.exit_al();
    wait_for(&mut p, 0x12, |p| {
        p.find_window(b"QB\0");
        p.code.emit(&[0x0B, 0xC0]); // or ax,ax
    });
    es_data(&mut p.code);
    p.code.emit(&[0x26, 0xA3, KEPT, 0x00]); // mov es:[KEPT],ax (the window)
    make_block(&mut p.code, 0x13);
    make_frame(&mut p.code, T1.length);
    keep_place(&mut p.code, OLD);
    if switched {
        switch_to(&mut p.code, T1);
    }
    need_ss(&mut p.code, stack, 0x14);
    keep_place(&mut p.code, NEW);
    es_data(&mut p.code);
    p.code
        .emit(&[0x26, 0xFF, 0x36, KEPT, 0x00]) // push word es:[KEPT]
        .push(TEST_MESSAGE)
        .emit(&[0x06]) // push es (wParam)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE);
    need_ax(&mut p.code, 0x15);
    wait_for_word(&mut p, READY, 0x16);
    need_place(&mut p.code, NEW, 0x17);
    if switched {
        switch_back(&mut p.code);
    }
    need_place(&mut p.code, OLD, 0x18);
    es_data(&mut p.code);
    p.code
        .emit(&[
            0x26, 0x8E, 0x06, READY, 0x00, // mov es,es:[READY]
            0x26, 0xC7, 0x06, GO, 0x00, 0x01, 0x00, // mov word es:[GO],1
            0xB0, 0x01, // mov al,1
        ])
        .exit_al();

    let child = child.build(Some("CHILD"));
    let (_, log) = win16::run_with(test, p.build(None), |_, base| {
        std::fs::write(base.join("CHILD.EXE"), child).unwrap();
    });
    let mut codes: Vec<&str> = log
        .lines()
        .filter_map(|line| line.strip_prefix("[W16] Task "))
        .filter_map(|line| line.split_once(" ended with exit code "))
        .map(|(_, code)| code)
        .collect();
    codes.sort_unstable();
    let errors: Vec<&str> = TASK_ERRORS
        .iter()
        .filter(|(code, _)| codes.contains(code))
        .map(|&(_, what)| what)
        .collect();
    // T.EXE's exit code and CHILD.EXE's.
    assert_eq!(codes, ["1", "7"], "{errors:?}\n{log}");
}

#[test]
fn each_task_goes_back_to_its_own_stack() {
    run_two_tasks("switch_stack_tasks", true);
}

#[test]
fn two_tasks_without_the_pair_keep_their_own_stacks() {
    run_two_tasks("switch_stack_tasks_control", false);
}

/// What the test and the program set the READY and GO words to.
const SET: u16 = 0xA55A;

/// The program switches, sets READY, and waits for GO without calling
/// anything. The test sets GO after the save and load. The program then
/// checks its stack, switches back, checks it again, and sets BACK. The
/// probe saved no state: this checks rust-dos's own saved states.
///
/// Exit code 1 if all of it is right. 2: the wrong SS after the switch, 3:
/// SS, SP or BP changed while it waited, 4: the wrong SS, SP or BP at the
/// end, 5: the frame changed, 9: GO wasn't set within 1,048,576 checks
/// (about 3 million instructions). 10: no block.
fn state_program() -> Vec<u8> {
    let mut code = Code::new();
    for at in [READY, GO, BACK] {
        set_word(&mut code, at, 0);
    }
    make_block(&mut code, 10);
    make_frame(&mut code, T1.length);
    keep_place(&mut code, OLD);
    switch_to(&mut code, T1);
    need_ss(&mut code, BLOCK, 2);
    keep_place(&mut code, NEW);
    set_word(&mut code, READY, SET);
    let [lo, hi] = SET.to_le_bytes();
    code.emit(&[
        0xBE, 0x10, 0x00, // mov si,16
        0x33, 0xC9, // outer: xor cx,cx
        0x26, 0x81, 0x3E, GO, 0x00, lo, hi, // inner: cmp word es:[GO],SET
        0x74, 0x0B, // je done
        0xE2, 0xF5, // loop inner
        0x4E, // dec si
        0x75, 0xF0, // jnz outer
        0xB0, 0x09, // mov al,9
    ])
    .exit_al();
    // done:
    need_place(&mut code, NEW, 3);
    switch_back(&mut code);
    need_place(&mut code, OLD, 4);
    need_frame(&mut code, T1.length, 5);
    set_word(&mut code, BACK, SET);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    win16::program(&code, win16::CODE)
}

/// The linear address of `offset` in the program's data segment, which is
/// its stack's at first, or None while there is no program.
fn data_at(cpu: &rust_dos::cpu::Cpu, offset: u8) -> Option<u32> {
    let task = cpu.bus.win32.win16.tasks.first()?;
    let at = rust_dos::win16::lin(cpu, task.stack16.0, offset as u16);
    (at != 0).then_some(at)
}

fn data_word(cpu: &rust_dos::cpu::Cpu, offset: u8) -> Option<u16> {
    data_at(cpu, offset).map(|at| rust_dos::win16::read_16(cpu, at))
}

/// Check that the program is between the two calls. READY is set, and GO
/// and BACK are 0. The block has the old SP - 2 and the old SS, which are
/// 0 after SwitchStackBack in the probe.
fn check_switched(cpu: &rust_dos::cpu::Cpu, when: &str) {
    let word = |offset| data_word(cpu, offset).unwrap();
    assert_eq!(
        (word(READY), word(GO), word(BACK)),
        (SET, 0, 0),
        "{when}: READY, GO and BACK"
    );
    let block = |offset| {
        let at = rust_dos::win16::lin(cpu, word(BLOCK), offset);
        assert_ne!(at, 0, "{when}: the block");
        rust_dos::win16::read_16(cpu, at)
    };
    assert_eq!(
        (block(2), block(4)),
        (word(OLD_SP) - 2, word(OLD)),
        "{when}: the words of the switch"
    );
}

/// Run `state_program` until it has switched, then to its end. With
/// `reload`, a state saved between the two calls is loaded into a new
/// machine, which goes on instead: a load into the same machine would
/// leave what the state doesn't have as it was.
fn run_over_a_state(test: &str, reload: bool) {
    let base = win16::scratch(test, &[("T.EXE", state_program())]);
    let machine = || {
        let mut cpu = rust_dos::cpu::Cpu::new(base.clone());
        let lines = win16::boot(&mut cpu);
        (cpu, lines)
    };
    let (mut cpu, mut lines) = machine();
    assert!(
        rust_dos::exec::run_program(&mut cpu, "T.EXE", "", false),
        "T.EXE didn't start"
    );
    for _ in 0..40_000 {
        if data_word(&cpu, READY) == Some(SET) {
            break;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 1_000);
        let stop = run_batch(&mut cpu, &mut NoHook, false);
        let log = lines.lock().unwrap().join("\n");
        assert_ne!(
            stop,
            StopReason::ShellReloaded,
            "it ended before it had switched:\n{log}"
        );
    }
    check_switched(&cpu, "before the save");
    if reload {
        let state = rust_dos::savestate::machine::save(&cpu);
        (cpu, lines) = machine();
        rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
        check_switched(&cpu, "after the load");
    }
    let go = data_at(&cpu, GO).unwrap();
    rust_dos::win16::write_16(&mut cpu, go, SET);
    assert_eq!(data_word(&cpu, GO), Some(SET), "GO");
    let ended = (0..400).any(|_| {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded
    });
    let log = lines.lock().unwrap().join("\n");
    assert!(ended, "the program didn't end:\n{log}");
    assert_eq!(cpu.errorlevel, 1, "{log}");
}

#[test]
fn a_state_saved_while_switched_keeps_the_old_stack() {
    run_over_a_state("switch_stack_state", true);
}

/// The control makes the same calls in one machine, without saving or
/// loading. It needs both functions too.
#[test]
fn the_same_program_without_a_state_switches_back() {
    run_over_a_state("switch_stack_state_control", false);
}
