//! KERNEL's THHOOK and the selector table it points to, which Macromedia
//! Director 5's 16-bit projector counts (GeoSafari History, #3741). On
//! Windows 98 SE (fixtures/probe-win16-thhook) a global block's selector
//! has an entry that isn't 0 while the block lives, and AllocSelector's
//! and DPMI function 0000h's selectors have 0.

use crate::win16;

use iced_x86::code_asm::*;
use rust_dos_ne as ne;
use win16::{CODE, Code, program, run};

/// KERNEL's ordinals.
const GLOBAL_ALLOC: u16 = 15;
const GLOBAL_REALLOC: u16 = 16;
const GLOBAL_FREE: u16 = 17;
const ALLOC_SELECTOR: u16 = 175;
const FREE_SELECTOR: u16 = 176;
const GET_SELECTOR_BASE: u16 = 186;
const SET_SELECTOR_BASE: u16 = 187;
const SET_SELECTOR_LIMIT: u16 = 189;
const THHOOK: u16 = 332;

/// Where the routine that counts the table's entries starts, after the
/// short jump over it.
const COUNT: u16 = 2;

/// 16-bit code assembled at `ip`.
fn asm_at(ip: u16, f: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>) -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    f(&mut a).unwrap();
    a.assemble(ip as u64).unwrap()
}

/// Count the table's entries that aren't 0 and compare the count, less
/// the one BP holds, with `expected`. If they differ, end the program
/// with `step` in the high nibble and the difference in the low one.
fn check(code: &mut Code, step: u8, expected: i16) {
    let ip = code.here();
    let bytes = asm_at(ip, |a| {
        let mut same = a.create_label();
        a.call(COUNT as u64)?;
        a.sub(ax, bp)?;
        a.cmp(ax, expected as i32)?;
        a.je(same)?;
        a.and(al, 0x0F)?;
        a.or(al, (step << 4) as i32)?;
        a.mov(ah, 0x4C)?;
        a.int(0x21)?;
        a.set_label(&mut same)?;
        a.nop()
    });
    code.emit(&bytes);
}

/// The program: finds the table through THHOOK, makes a selector for it,
/// keeps the count of its used entries in BP, then allocates and frees a
/// block and two other selectors, checking the count after each. Ends
/// with 55h if every count is as on Windows 98 SE.
fn table_program() -> Vec<u8> {
    let mut code = Code::new();
    // Jump over the routine that counts the entries: AX gets the count
    // of the SI dwords at DI:0 that aren't 0.
    let count = asm_at(0, |a| {
        let mut main = a.create_label();
        let mut next = a.create_label();
        let mut zero = a.create_label();
        a.jmp(main)?;
        a.push(es)?;
        a.mov(es, di)?;
        a.xor(ax, ax)?;
        a.xor(bx, bx)?;
        a.mov(cx, si)?;
        a.set_label(&mut next)?;
        a.mov(dx, word_ptr(bx).es())?;
        a.or(dx, word_ptr(bx + 2).es())?;
        a.jz(zero)?;
        a.inc(ax)?;
        a.set_label(&mut zero)?;
        a.add(bx, 4)?;
        a.loop_(next)?;
        a.pop(es)?;
        a.ret()?;
        a.set_label(&mut main)?;
        a.nop()
    });
    assert_eq!(count[0], 0xEB, "a short jump, so the routine is at COUNT");
    code.emit(&count);

    // ES:BX is THHOOK.
    let kernel = code.module("KERNEL");
    let target = ne::Target::Ordinal {
        module: kernel,
        ordinal: THHOOK,
    };
    let at = code.here() + 1;
    code.emit(&[0xB8, 0xFF, 0xFF]); // mov ax,seg THHOOK
    code.fixup(at, ne::ADDR_SELECTOR, target.clone());
    code.emit(&[0x8E, 0xC0]); // mov es,ax
    let at = code.here() + 1;
    code.emit(&[0xBB, 0xFF, 0xFF]); // mov bx,offset THHOOK
    code.fixup(at, ne::ADDR_OFFSET, target);
    // SI: the table's entries; on the stack, SelTableStart, then the
    // heap's selector for GetSelectorBase.
    code.emit(&asm_at(code.here(), |a| {
        a.mov(si, word_ptr(bx + 0x16).es())?;
        a.shr(si, 2)?;
        a.push(word_ptr(bx + 0x1A).es())?;
        a.push(word_ptr(bx + 0x18).es())?;
        a.push(word_ptr(bx + 2).es())
    }));
    code.call("KERNEL", GET_SELECTOR_BASE);
    // DX:AX: the heap's base plus SelTableStart, kept on the stack.
    code.emit(&asm_at(code.here(), |a| {
        a.pop(bx)?;
        a.pop(cx)?;
        a.add(ax, bx)?;
        a.adc(dx, cx)?;
        a.push(dx)?;
        a.push(ax)?;
        a.push(ss)
    }));
    code.call("KERNEL", ALLOC_SELECTOR);
    code.emit(&asm_at(code.here(), |a| {
        a.mov(di, ax)?;
        a.pop(ax)?;
        a.pop(dx)?;
        a.push(di)?;
        a.push(dx)?;
        a.push(ax)
    }));
    code.call("KERNEL", SET_SELECTOR_BASE);
    code.emit(&[0x57]).push(0).push(0xFFFF); // push di
    code.call("KERNEL", SET_SELECTOR_LIMIT);
    code.emit(&asm_at(code.here(), |a| {
        a.call(COUNT as u64)?;
        a.mov(bp, ax)
    }));

    // A moveable block of 16 KB, then grown to 128 KB: one entry more.
    code.push(2).push(0).push(0x4000);
    code.call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x50]); // push ax: the block for GlobalReAlloc
    check(&mut code, 1, 1);
    code.push(2).push(0).push(2);
    code.call("KERNEL", GLOBAL_REALLOC);
    code.emit(&[0x50]); // push ax: the block for GlobalFree
    check(&mut code, 2, 1);
    code.call("KERNEL", GLOBAL_FREE);
    check(&mut code, 3, 0);

    // A selector from AllocSelector, and one from DPMI 0000h: no entry.
    code.emit(&[0x16]); // push ss
    code.call("KERNEL", ALLOC_SELECTOR);
    code.emit(&[0x50]); // push ax: the selector for FreeSelector
    check(&mut code, 4, 0);
    code.call("KERNEL", FREE_SELECTOR);
    check(&mut code, 5, 0);
    code.emit(&asm_at(code.here(), |a| {
        a.xor(ax, ax)?;
        a.mov(cx, 1)?;
        a.int(0x31)?;
        a.push(ax)
    }));
    check(&mut code, 6, 0);
    code.emit(&asm_at(code.here(), |a| {
        a.pop(bx)?;
        a.mov(ax, 1)?;
        a.int(0x31)
    }));
    check(&mut code, 7, 0);
    code.emit(&[0xB0, 0x55]).exit_al(); // mov al,55h
    program(&code, CODE)
}

#[test]
fn the_selector_table_counts_global_blocks_and_no_other_selectors() {
    let (exit, log) = run("thhook_table", table_program());
    assert_eq!(exit, 0x55, "{log}");
}
