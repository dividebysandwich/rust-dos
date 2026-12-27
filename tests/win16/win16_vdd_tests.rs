//! The virtual display device's protected-mode API on Windows 9x.

use crate::win16;
use win16::{CODE, Code, program, run};

/// Exit with a distinct error code unless the previous operation set
/// the condition for `jump` to skip the exit.
fn expect(code: &mut Code, jump: u8, fail: u8) {
    code.emit(&[jump, 0x06, 0xB0, fail]).exit_al();
}

#[test]
fn the_vdd_protected_mode_entry_keeps_the_callers_registers() {
    // The system VM's ID, then the VDD's ES:DI protected-mode pointer.
    let mut code = Code::new();
    code.emit(&[
        0xB8, 0x13, 0x00, // mov ax,0013h
        0xCD, 0x10, // int 10h: a graphics mode
        0xB4, 0x0F, // mov ah,0Fh
        0xCD, 0x10, // int 10h
        0x3C, 0x13, // cmp al,13h
    ]);
    expect(&mut code, 0x74, 12);
    code.emit(&[
        0xB8, 0x83, 0x16, // mov ax,1683h
        0xCD, 0x2F, // int 2Fh
        0x83, 0xFB, 0x01, // cmp bx,1
    ]);
    expect(&mut code, 0x74, 2);
    code.emit(&[
        0x53, // push bx: save the VM ID
        0xB8, 0x84, 0x16, // mov ax,1684h
        0xBB, 0x0A, 0x00, // mov bx,000Ah
        0x33, 0xFF, // xor di,di
        0x8E, 0xC7, // mov es,di
        0xCD, 0x2F, // int 2Fh
        0x58, // pop ax: the VM ID
        0x8C, 0xC3, // mov bx,es
        0x0B, 0xDF, // or bx,di
    ]);
    expect(&mut code, 0x75, 3);

    // Keep the entry on the stack, then invoke 0081h with the register
    // values used by the period Windows probe. It preserves those
    // values and carry, and consumes only the far return address.
    code.emit(&[
        0x06, 0x57, // push es; push di
        0x8B, 0xEC, // mov bp,sp
        0x8B, 0xD8, // mov bx,ax
        0xB8, 0x81, 0x00, // mov ax,0081h
        0xB9, 0x57, 0x13, // mov cx,1357h
        0xBA, 0x68, 0x24, // mov dx,2468h
        0xBE, 0xAA, 0x55, // mov si,55AAh
        0xBF, 0x3C, 0xC3, // mov di,C33Ch
        0xF9, // stc
        0xFF, 0x5E, 0x00, // call far [bp]
    ]);
    expect(&mut code, 0x72, 4);
    for (i, (cmp, value)) in [
        (0xF8, 0x0081u16), // AX
        (0xFB, 0x0001), // BX
        (0xF9, 0x1357), // CX
        (0xFA, 0x2468), // DX
        (0xFE, 0x55AA), // SI
        (0xFF, 0xC33C), // DI
    ]
    .into_iter()
    .enumerate()
    {
        let [lo, hi] = value.to_le_bytes();
        code.emit(&[0x81, cmp, lo, hi]); // cmp r16,imm16
        expect(&mut code, 0x74, 5 + i as u8);
    }
    code.emit(&[0x3B, 0xE5]); // cmp sp,bp
    expect(&mut code, 0x74, 11);
    code.emit(&[
        0x5F, 0x07, // pop di; pop es
        0xB4, 0x0F, // mov ah,0Fh
        0xCD, 0x10, // int 10h
        0x3C, 0x03, // cmp al,03h: text after the VDD takes over
    ]);
    expect(&mut code, 0x74, 13);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("vdd_pm_entry", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}
