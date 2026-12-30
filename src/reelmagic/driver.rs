//! rust-dos's own FMPDRV.EXE: a small program that stays resident with the
//! marks programs look for and hands their calls to the emulator. The code
//! here is ours, made with `asm16`; the driver's work is done in
//! `crates/reelmagic`.

use crate::asm16::Asm;
use crate::bios::{
    SERVICE_REELMAGIC_ANSWER as ANSWER, SERVICE_REELMAGIC_CALL as CALL,
    SERVICE_REELMAGIC_EVENTS as EVENTS, SERVICE_REELMAGIC_LOAD as LOAD,
};
use std::sync::LazyLock;

pub const FILE_NAME: &str = "FMPDRV.EXE";
/// Its folder, as INT 2Fh gives it.
pub const FOLDER: &[u8] = b"Z:\\\0";

/// Where the interrupt's handler is in the program, and the pointer to the
/// routine that the events go to.
pub const HANDLER: u16 = 0x108;
pub const ROUTINE: u16 = 0x104;

/// The handler's first bytes, by which programs know it: a short jump over
/// two names, each after its length and with a 0 behind it.
const MARKS: [&[u8]; 2] = [b"FMPDriver", b"ReelMagic(TM)"];
pub const MARK_END: usize = 2 + (1 + 9 + 1) + (1 + 13 + 1);

/// Whether a handler that starts with `code` is the driver's.
pub fn is_marked(code: &[u8; MARK_END]) -> bool {
    let mut names = &code[2..];
    code[0] == 0xEB
        && MARKS.iter().all(|mark| {
            let (name, rest) = names.split_at(mark.len() + 2);
            names = rest;
            name[0] as usize == mark.len() && &name[1..=mark.len()] == *mark
        })
}

/// The program, and where its parts are.
type Program = (Vec<u8>, Vec<(&'static str, u16)>);

static PROGRAM: LazyLock<Program> = LazyLock::new(assemble);

/// The program's file. DOS loads it as a COM file, whatever its name says:
/// it doesn't start with MZ.
pub fn program() -> Vec<u8> {
    PROGRAM.0.clone()
}

/// Where a part of the program is.
pub fn offset(name: &str) -> u16 {
    let parts = &PROGRAM.1;
    parts.iter().find(|p| p.0 == name).map_or(0, |p| p.1)
}

fn assemble() -> Program {
    let mut a = Asm::new(0x100);
    a.address(&[0x68], "start"); // push start
    a.op(&[0xC3]); // ret
    a.op(&[0; 4]); // ROUTINE

    // HANDLER: a program's call.
    a.jump(0xEB, "call");
    for mark in MARKS {
        a.op(&[mark.len() as u8]);
        a.op(mark);
        a.op(&[0]);
    }
    a.label("call");
    a.op(&[0xFB]); // sti
    a.op(&[0x1E, 0x06, 0x56, 0x57, 0x55, 0x51]); // push ds, es, si, di, bp, cx
    a.address(&[0x68], "called"); // push called
    // (The service puts an event's words on top.)
    a.op(&[0xFE, 0x39, CALL]);
    a.jump(0xEB, "send");
    a.label("called");
    a.op(&[0x59, 0x5D, 0x5F, 0x5E, 0x07, 0x1F]); // pop cx, bp, di, si, es, ds
    a.op(&[0xCF]); // iret

    // Entered as an interrupt, to send the events that wait.
    a.label("events");
    a.op(&[0x1E, 0x06, 0x66, 0x60]); // push ds, es; pushad
    a.address(&[0x68], "sent"); // push sent
    a.op(&[0xFE, 0x39, EVENTS]);
    a.jump(0xEB, "send");
    a.label("sent");
    a.op(&[0x66, 0x61, 0x07, 0x1F]); // popad; pop es, ds
    a.op(&[0xCF]); // iret

    // The program's routine, as long as a service leaves CF set. AX is its
    // answer; the service takes the stack back to where it was.
    a.label("send");
    a.jump(0x73, "done"); // jnc done
    a.op(&[0x2E, 0xFF, 0x1E]); // call far cs:[ROUTINE]
    a.op(&ROUTINE.to_le_bytes());
    a.op(&[0xFE, 0x39, ANSWER]);
    a.jump(0xEB, "send");
    a.label("done");
    a.op(&[0xC3]); // ret

    // What runs at the start, and isn't kept.
    a.label("start");
    a.op(&[0xFE, 0x39, LOAD]);
    a.op(&[0x9C]); // pushf
    a.op(&[0xB4, 0x09, 0xCD, 0x21]); // the message at DX
    a.op(&[0x9D]); // popf
    a.jump(0x72, "stay"); // jc stay
    a.op(&[0x88, 0xD8]); // mov al, bl
    a.op(&[0xB4, 0x4C, 0xCD, 0x21]); // end
    a.label("stay");
    a.op(&[0x8E, 0x06, 0x2C, 0x00]); // mov es, [2Ch]: the environment
    a.op(&[0xB4, 0x49, 0xCD, 0x21]); // free it
    let kept = a.at("start").div_ceil(16);
    a.op(&[0xBA]); // mov dx, kept
    a.op(&kept.to_le_bytes());
    a.op(&[0xB8, 0x00, 0x31, 0xCD, 0x21]); // stay resident

    let messages = [
        ("loaded", "ReelMagic driver installed.\r\n$"),
        ("already", "The ReelMagic driver is installed already.\r\n$"),
        ("unloaded", "ReelMagic driver removed.\r\n$"),
        ("absent", "The ReelMagic driver isn't installed.\r\n$"),
        (
            "full",
            "No interrupt is free for the ReelMagic driver.\r\n$",
        ),
    ];
    for (name, text) in messages {
        a.label(name);
        a.op(text.as_bytes());
    }
    let named = ["events", "loaded", "already", "unloaded", "absent", "full"];
    let parts = named.map(|name| (name, a.at(name))).to_vec();
    (a.finish(), parts)
}
