//! Messages one Windows 3.1 task sends another's window: when the
//! receiver replies, the sender goes on before the receiver does, as
//! Windows 95 switches tasks there, and what InSendMessage gives while
//! sent and posted messages are handled. The programs are made byte by
//! byte (tests/common/win16).

use crate::task_program::{DIRECTED_YIELD, GET_WINDOW_TASK, Program, SEND_MESSAGE, YIELD};
use crate::win16;

use std::fs;
use win16::run_with;

/// KERNEL's ordinals.
const GET_MODULE_HANDLE: u16 = 47;

/// USER's ordinals.
const POST_QUIT_MESSAGE: u16 = 6;
const DESTROY_WINDOW: u16 = 53;
const GET_MESSAGE: u16 = 108;
const PEEK_MESSAGE: u16 = 109;
const POST_MESSAGE: u16 = 110;
const DISPATCH_MESSAGE: u16 = 114;
const REPLY_MESSAGE: u16 = 115;
const IN_SEND_MESSAGE: u16 = 192;

const HWND_BROADCAST: u16 = 0xFFFF;
const WM_GETTEXTLENGTH: u16 = 0x000E;
const WM_USER: u16 = 0x0400;
const PM_REMOVE_NOYIELD: u16 = 3;

/// CHILD: makes the window QB, waits for a message, sends WM_USER to the
/// window QR, which has to be there, and ends with exit code 7 when the
/// send returns.
fn child() -> Vec<u8> {
    child_ending(&[0xB0, 0x07]) // mov al,7
}

/// CHILD, with the code `end` after its send, which leaves its exit code
/// in AL.
fn child_ending(end: &[u8]) -> Vec<u8> {
    let mut p = Program::default();
    p.create_window(b"QB\0");
    p.msg_space();
    p.push_msg();
    p.code.push(0).push(0).push(0).call("USER", GET_MESSAGE);
    p.need_window(b"QR\0");
    p.code
        .emit(&[0x50]) // push ax
        .push(WM_USER)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE)
        .emit(end)
        .exit_al();
    p.build(Some("CHILD"))
}

/// The program: makes the window QR, starts CHILD and waits for its
/// window, posts it a message and yields to it with DirectedYield. CHILD
/// sends its message to QR and waits for the reply, and the program comes
/// back from DirectedYield with that message waiting. `receive` then
/// handles it: it replies to CHILD. The program ends with exit code 1
/// when CHILD has ended by the time `receive` returns, 2 when it is still
/// there.
fn program_receiving(receive: impl FnOnce(&mut Program)) -> Vec<u8> {
    let mut p = Program::default();
    p.create_window(b"QR\0");
    p.start_and_wait(b"C:\\CHILD.EXE\0", b"QB\0");
    p.code
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x56]) // push si
        .push(WM_USER)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE)
        .emit(&[0x56]) // push si
        .call("USER", GET_WINDOW_TASK)
        .emit(&[0x50]) // push ax
        .call("KERNEL", DIRECTED_YIELD);
    p.msg_space();
    receive(&mut p);
    p.push_string(b"CHILD\0");
    p.code.call("KERNEL", GET_MODULE_HANDLE).emit(&[
        0x0B, 0xC0, // or ax,ax
        0xB0, 0x01, // mov al,1
        0x74, 0x02, // jz done
        0xB0, 0x02, // mov al,2
    ]);
    p.code.exit_al();
    p.build(None)
}

/// Run `program` with the other programs `others` (file name, program,
/// exit code) in its folder: the program's exit code, 1 or 2, from the
/// log, as the run gives the code of the task that ended last, and the
/// log. Each of the others must have ended with its exit code.
fn run_tasks(test: &str, program: Vec<u8>, others: Vec<(&str, Vec<u8>, u8)>) -> (u8, String) {
    let codes: Vec<(String, u8)> = others.iter().map(|(n, _, c)| (n.to_string(), *c)).collect();
    let (_, log) = run_with(test, program, |_, base| {
        for (name, bytes, _) in others {
            fs::write(base.join(name), bytes).unwrap();
        }
    });
    let ended = |code: u8| {
        let line = format!(" ended with exit code {code:X}");
        log.lines()
            .any(|l| l.starts_with("[W16] Task ") && l.ends_with(&line))
    };
    for (name, code) in codes {
        assert!(ended(code), "{name} didn't end: {log}");
    }
    let exit = [1, 2].into_iter().find(|&c| ended(c)).unwrap_or(0);
    (exit, log)
}

/// Run `program_receiving(receive)` with CHILD (`run_tasks`).
fn run_receiving(test: &str, receive: impl FnOnce(&mut Program)) -> (u8, String) {
    let child = ("CHILD.EXE", child(), 7);
    run_tasks(test, program_receiving(receive), vec![child])
}

#[test]
fn a_reply_in_peek_message_lets_the_sender_run_before_it_returns() {
    // Windows 95: the task that replies in PeekMessage switches to the
    // sender, which runs until it yields or waits (here, to its end),
    // and only then does PeekMessage return.
    let (exit, log) = run_receiving("reply_in_peek", |p| {
        p.push_msg();
        p.code
            .push(0)
            .push(0)
            .push(0)
            .push(PM_REMOVE_NOYIELD)
            .call("USER", PEEK_MESSAGE);
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_reply_in_the_get_message_that_gets_wm_quit_lets_the_sender_run_first() {
    // Memphis Math's shell, told to quit, replies in the GetMessage that
    // gets its WM_QUIT to a message its log-in task sent while it closed
    // its files. On Windows 95 the log-in task finishes and ends before
    // that GetMessage returns; the shell then tells the tasks still there
    // to close their files, and the log-in task isn't one of them.
    let (exit, log) = run_receiving("reply_in_get_quit", |p| {
        p.code.push(0).call("USER", POST_QUIT_MESSAGE);
        p.push_msg();
        p.code.push(0).push(0).push(0).call("USER", GET_MESSAGE);
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn reply_message_lets_the_sender_run_before_it_returns() {
    // Windows 95: a window procedure that calls ReplyMessage for a
    // message another task sent switches to the sender there, and the
    // sender runs (here, to its end) before ReplyMessage returns.
    //
    // QR gets a 16-bit window procedure that, for WM_USER, calls
    // ReplyMessage(55) and then keeps GetModuleHandle("CHILD") at SS:30h:
    // 0 when CHILD has ended. The program then handles CHILD's message in
    // PeekMessage, and ends with exit code 2 unless SS:30h is 0.
    let (exit, log) = run_receiving("reply_message", |p| {
        p.code.emit(&[0x36, 0xC7, 0x06, 0x30, 0x00, 0xFF, 0xFF]); // mov word [ss:30h],-1
        p.subclass(b"QR\0", WM_USER, |p| {
            p.code.push(0).push(55).call("USER", REPLY_MESSAGE);
            p.push_string(b"CHILD\0");
            p.code.call("KERNEL", GET_MODULE_HANDLE).emit(&[
                0x36, 0xA3, 0x30, 0x00, // mov [ss:30h],ax
                0x33, 0xC0, // xor ax,ax
                0x99, // cwd
            ]);
        });
        p.push_msg();
        p.code
            .push(0)
            .push(0)
            .push(0)
            .push(PM_REMOVE_NOYIELD)
            .call("USER", PEEK_MESSAGE)
            .emit(&[
                0x36, 0x83, 0x3E, 0x30, 0x00, 0x00, // cmp word [ss:30h],0
                0x74, 0x06, // je on
                0xB0, 0x02, // mov al,2
            ]);
        p.code.exit_al();
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_reply_in_send_messages_wait_lets_the_sender_run_before_it_returns() {
    // Windows 95, three tasks. The program sends WM_USER+2 to THIRD's
    // window QC and waits. QC's procedure posts CHILD a message and
    // yields to it, and CHILD sends WM_USER to the program's window QR,
    // which the program handles within its wait. QR's procedure yields to
    // THIRD, whose procedure returns: the program's own reply is there.
    // QR's procedure then returns, replying to CHILD, and CHILD runs to
    // its end before the program's SendMessage returns. Exit code 1 when
    // CHILD has ended when it returns, 2 when it is still there.
    let mut p = Program::default();
    p.create_window(b"QR\0");
    p.subclass(b"QR\0", WM_USER, |p| {
        p.yield_to_window(b"QC\0");
        p.code.emit(&[0x33, 0xC0, 0x99]); // xor ax,ax; cwd
    });
    p.start_and_wait(b"C:\\CHILD.EXE\0", b"QB\0");
    p.start_and_wait(b"C:\\THIRD.EXE\0", b"QC\0");
    p.code
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x56]) // push si
        .push(WM_USER + 2)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE);
    p.push_string(b"CHILD\0");
    p.code
        .call("KERNEL", GET_MODULE_HANDLE)
        .emit(&[0x8B, 0xF8]) // mov di,ax
        // THIRD ends on the message it gets next.
        .emit(&[0x56]) // push si
        .push(WM_USER + 3)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE);
    // Until THIRD has ended, Yield.
    let wait = p.code.here();
    p.push_string(b"THIRD\0");
    p.code.call("KERNEL", GET_MODULE_HANDLE).emit(&[
        0x0B, 0xC0, // or ax,ax
        0x74, 0x07, // jz gone
    ]);
    p.code.call("KERNEL", YIELD);
    let back = wait.wrapping_sub(p.code.here() + 2) as u8;
    p.code.emit(&[0xEB, back]); // jmp wait
    p.code.emit(&[
        0x0B, 0xFF, // gone: or di,di
        0xB0, 0x01, // mov al,1
        0x74, 0x02, // jz done
        0xB0, 0x02, // mov al,2
    ]);
    p.code.exit_al();

    // THIRD: the window QC, whose procedure, for WM_USER+2, posts CHILD's
    // window QB a message and yields to CHILD. It ends with exit code 9 on
    // the first message posted to it.
    let mut third = Program::default();
    third.create_window(b"QC\0");
    third.subclass(b"QC\0", WM_USER + 2, |p| {
        p.find_window(b"QB\0");
        p.code
            .emit(&[0x50]) // push ax
            .push(WM_USER)
            .push(0)
            .push(0)
            .push(0)
            .call("USER", POST_MESSAGE);
        p.yield_to_window(b"QB\0");
        p.code.emit(&[0x33, 0xC0, 0x99]); // xor ax,ax; cwd
    });
    third.msg_space();
    third.push_msg();
    third.code.push(0).push(0).push(0).call("USER", GET_MESSAGE);
    third.code.emit(&[0xB0, 0x09]).exit_al(); // mov al,9

    let others = vec![
        ("CHILD.EXE", child(), 7),
        ("THIRD.EXE", third.build(Some("THIRD")), 9),
    ];
    let (exit, log) = run_tasks("reply_in_send_wait", p.build(None), others);
    assert_eq!(exit, 1, "{log}");
}

/// Run `program_receiving(receive)`, which ends before it has replied to
/// CHILD. CHILD ends with exit code 7 only if its SendMessage returns 0.
fn run_ending_without_reply(test: &str, receive: impl FnOnce(&mut Program)) -> (u8, String) {
    let end = [
        0x0B, 0xC2, // or ax,dx
        0x74, 0x02, // jz zero
        0xB0, 0xF8, // mov al,0F8h
        0x04, 0x07, // zero: add al,7
    ];
    let child = ("CHILD.EXE", child_ending(&end), 7);
    run_tasks(test, program_receiving(receive), vec![child])
}

#[test]
fn a_send_to_a_task_that_ends_without_taking_it_returns_0() {
    // The program ends with CHILD's message still in its queue.
    let (exit, log) = run_ending_without_reply("end_before_taking", |_| {});
    assert_eq!(exit, 2, "{log}");
}

#[test]
fn a_send_to_a_task_that_ends_while_it_handles_it_returns_0() {
    // QR's window procedure ends the program, with exit code 1, instead
    // of returning. If PeekMessage returns, the exit code is 2.
    let (exit, log) = run_ending_without_reply("end_while_handling", |p| {
        p.subclass(b"QR\0", WM_USER, |p| {
            p.code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
        });
        p.push_msg();
        p.code
            .push(0)
            .push(0)
            .push(0)
            .push(PM_REMOVE_NOYIELD)
            .call("USER", PEEK_MESSAGE)
            .emit(&[0xB0, 0x02]) // mov al,2
            .exit_al();
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_broadcast_goes_on_when_a_task_destroys_its_window_and_ends() {
    // CHILD's broadcast waits for the program, which destroys QR without
    // taking the message and ends. The broadcast, sent with SendMessageA,
    // finds QR gone when its wait is over, and returns TRUE, which CHILD
    // makes its exit code 7 from. The launcher that Civilization II
    // Multiplayer Gold's IVI_95NT.EXE starts broadcasts this way, and
    // IVI_95NT.EXE then destroys its window and ends.
    let mut child = Program::default();
    child.create_window(b"QB\0");
    child.msg_space();
    child.push_msg();
    child.code.push(0).push(0).push(0).call("USER", GET_MESSAGE);
    child.need_window(b"QR\0");
    child
        .code
        .push(HWND_BROADCAST)
        .push(WM_USER)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE)
        .emit(&[0x04, 0x06]) // add al,6
        .exit_al();
    let program = program_receiving(|p| {
        p.find_window(b"QR\0");
        p.code
            .emit(&[0x50]) // push ax
            .call("USER", DESTROY_WINDOW);
    });
    let others = vec![("CHILD.EXE", child.build(Some("CHILD")), 7)];
    let (exit, log) = run_tasks("end_in_broadcast", program, others);
    assert_eq!(exit, 2, "{log}");
}

#[test]
fn in_send_message_is_nonzero_while_another_tasks_message_is_handled() {
    // QR's procedure handles CHILD's message while CHILD waits for the
    // reply, so CHILD is still there. Before PeekMessage takes the
    // message and after it returns, InSendMessage is 0. Exit code 2 when
    // one of these is wrong.
    let (exit, log) = run_receiving("in_send_other_task", |p| {
        p.set_word(0x30, 0);
        p.set_word(0x32, 0);
        p.subclass(b"QR\0", WM_USER, |p| {
            p.code.call("USER", IN_SEND_MESSAGE);
            p.keep_ax(0x30);
            p.push_string(b"CHILD\0");
            p.code.call("KERNEL", GET_MODULE_HANDLE);
            p.keep_ax(0x32);
            p.code.emit(&[0x33, 0xC0, 0x99]); // xor ax,ax; cwd
        });
        p.code.call("USER", IN_SEND_MESSAGE);
        p.need_ax(false);
        p.push_msg();
        p.code
            .push(0)
            .push(0)
            .push(0)
            .push(PM_REMOVE_NOYIELD)
            .call("USER", PEEK_MESSAGE)
            .call("USER", IN_SEND_MESSAGE);
        p.need_ax(false);
        p.need_word(0x30, true);
        p.need_word(0x32, true);
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn in_send_message_is_0_while_a_tasks_own_message_is_handled() {
    // The program sends QR, its own window, a message. Exit code 1 when
    // InSendMessage is 0 in QR's procedure and after SendMessage returns,
    // else 2.
    let mut p = Program::default();
    p.create_window(b"QR\0");
    p.set_word(0x30, 0xFFFF);
    p.subclass(b"QR\0", WM_USER, |p| {
        p.code.call("USER", IN_SEND_MESSAGE);
        p.keep_ax(0x30);
        p.code.emit(&[0x33, 0xC0, 0x99]); // xor ax,ax; cwd
    });
    p.send_to_window(b"QR\0", WM_USER);
    p.code.call("USER", IN_SEND_MESSAGE);
    p.need_ax(false);
    p.need_word(0x30, false);
    p.code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let (exit, log) = run_tasks("in_send_own", p.build(None), vec![]);
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn in_send_message_is_0_while_another_tasks_posted_message_is_handled() {
    // The program posts a message to CHILD's window QB and ends with exit
    // code 1. CHILD gets the message and dispatches it, and ends with
    // exit code 7 only if QB's procedure ran and InSendMessage was 0 in
    // it. The message is above those of the system's controls, which
    // Windows 3.1 numbers from WM_USER: STATIC's STM_SETICON is WM_USER
    // itself.
    const POSTED: u16 = WM_USER + 0x40;
    let mut child = Program::default();
    child.create_window(b"QB\0");
    child.set_word(0x30, 0xFFFF);
    child.subclass(b"QB\0", POSTED, |p| {
        p.code.call("USER", IN_SEND_MESSAGE);
        p.keep_ax(0x30);
        p.code.emit(&[0x33, 0xC0, 0x99]); // xor ax,ax; cwd
    });
    child.msg_space();
    child.push_msg();
    child
        .code
        .push(0)
        .push(POSTED)
        .push(POSTED)
        .call("USER", GET_MESSAGE);
    child.push_msg();
    child.code.call("USER", DISPATCH_MESSAGE);
    child.need_word(0x30, false);
    child.code.emit(&[0xB0, 0x07]).exit_al(); // mov al,7

    let mut p = Program::default();
    p.start_and_wait(b"C:\\CHILD.EXE\0", b"QB\0");
    p.code
        .emit(&[0x50]) // push ax
        .push(POSTED)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE)
        .emit(&[0xB0, 0x01]) // mov al,1
        .exit_al();
    let others = vec![("CHILD.EXE", child.build(Some("CHILD")), 7)];
    let (exit, log) = run_tasks("in_send_posted", p.build(None), others);
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_tasks_posted_broadcast_of_a_private_message_reaches_the_windows() {
    // The program posts a message from WM_USER to 0xBFFF to
    // HWND_BROADCAST, and ends with exit code 1 if PostMessage returns
    // nonzero, else 2. CHILD ends with exit code 7 once its window QB gets
    // the message. On Windows 98 SE a Win16 program's broadcast of such a
    // message reaches its own window, and PostMessage returns 1, where a
    // Win32 program's reaches none
    // (fixtures/probe-win16-private-broadcast). The broadcast goes to
    // every top-level window, as others do.
    const POSTED: u16 = WM_USER + 0x40;
    let mut child = Program::default();
    child.create_window(b"QB\0");
    child.msg_space();
    child.push_msg();
    child
        .code
        .push(0)
        .push(POSTED)
        .push(POSTED)
        .call("USER", GET_MESSAGE)
        .emit(&[0xB0, 0x07]) // mov al,7
        .exit_al();

    let mut p = Program::default();
    p.start_and_wait(b"C:\\CHILD.EXE\0", b"QB\0");
    p.code
        .push(HWND_BROADCAST)
        .push(POSTED)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE);
    p.need_ax(true);
    p.code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let others = vec![("CHILD.EXE", child.build(Some("CHILD")), 7)];
    let (exit, log) = run_tasks("posted_broadcast", p.build(None), others);
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn in_send_message_stays_nonzero_after_messages_sent_while_handling_one() {
    // While QR's procedure handles CHILD's message, it sends one to QB,
    // which CHILD handles as it waits for its own reply, and
    // WM_GETTEXTLENGTH to QR itself, which gives the length of QR's
    // title. InSendMessage is nonzero in QB's procedure, which returns
    // it, and in QR's procedure before and after its two sends. What it
    // gives while the message QR sent itself is handled isn't checked.
    // Exit code 2 when one of these is wrong. CHILD ends with exit code 7
    // only if InSendMessage is 0 once its SendMessage has returned, and
    // was nonzero in QB's procedure. That procedure keeps it on its
    // task's stack segment, so the check fails if it ran in the program.
    let mut child = Program::default();
    child.create_window(b"QB\0");
    child.set_word(0x30, 0);
    child.subclass(b"QB\0", WM_USER, |p| {
        p.code.call("USER", IN_SEND_MESSAGE);
        p.keep_ax(0x30);
        p.code.emit(&[0x33, 0xD2]); // xor dx,dx
    });
    child.msg_space();
    child.push_msg();
    child.code.push(0).push(0).push(0).call("USER", GET_MESSAGE);
    child.need_window(b"QR\0");
    child.send_to_window(b"QR\0", WM_USER);
    child.code.call("USER", IN_SEND_MESSAGE);
    child.need_ax(false);
    child.need_word(0x30, true);
    child.code.emit(&[0xB0, 0x07]).exit_al(); // mov al,7

    let program = program_receiving(|p| {
        for at in [0x30, 0x32, 0x34, 0x36] {
            p.set_word(at, 0);
        }
        p.subclass(b"QR\0", WM_USER, |p| {
            p.code.call("USER", IN_SEND_MESSAGE);
            p.keep_ax(0x30);
            p.send_to_window(b"QB\0", WM_USER);
            p.keep_ax(0x32);
            p.send_to_window(b"QR\0", WM_GETTEXTLENGTH);
            p.keep_ax(0x34);
            p.code.call("USER", IN_SEND_MESSAGE);
            p.keep_ax(0x36);
            p.code.emit(&[0x33, 0xC0, 0x99]); // xor ax,ax; cwd
        });
        p.push_msg();
        p.code
            .push(0)
            .push(0)
            .push(0)
            .push(PM_REMOVE_NOYIELD)
            .call("USER", PEEK_MESSAGE)
            .call("USER", IN_SEND_MESSAGE);
        p.need_ax(false);
        for at in [0x30, 0x32, 0x34, 0x36] {
            p.need_word(at, true);
        }
    });
    let others = vec![("CHILD.EXE", child.build(Some("CHILD")), 7)];
    let (exit, log) = run_tasks("in_send_nested", program, others);
    assert_eq!(exit, 1, "{log}");
}
