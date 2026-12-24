//! Win16 WinG: the built-in WING.DLL. The programs are made byte by
//! byte (tests/common/win16).

use crate::win16;

use win16::{CODE, Code, program, run};

const WING_RECOMMEND_DIB_FORMAT: u16 = 1002;
const WING_CREATE_BITMAP: u16 = 1003;

/// GDI's GetObject.
const GET_OBJECT: u16 = 82;

/// Where the program keeps the BITMAPINFO in its data segment.
const INFO: u16 = 0x100;

fn lo(v: u16) -> u8 {
    v as u8
}

fn hi(v: u16) -> u8 {
    (v >> 8) as u8
}

/// End with `fail` unless the last comparison found them equal.
fn or_fail(code: &mut Code, fail: u8) {
    code.emit(&[0x74, 0x06]) // je over the exit
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// End with `fail` unless the word at `at` is `value`.
fn expect_word(code: &mut Code, at: u16, value: u16, fail: u8) {
    code.emit(&[0x81, 0x3E, lo(at), hi(at), lo(value), hi(value)]);
    or_fail(code, fail);
}

/// mov word [at],value.
fn set_word(code: &mut Code, at: u16, value: u16) {
    code.emit(&[0xC7, 0x06, lo(at), hi(at), lo(value), hi(value)]);
}

/// WinGRecommendDIBFormat answers an 8-bit bottom-up DIB: a height of
/// +1, BI_RGB, and 0 in the fields after the compression. It returns
/// TRUE and leaves the first entry of the colour table alone. The WinG
/// that a game installs answers that on Windows 98 SE at 8 and at 16
/// bits a pixel, on an S3 Trio32/64 (fixtures/probe-wing).
#[test]
fn wing_recommends_an_8_bit_bottom_up_dib() {
    let mut code = Code::new();
    for at in (INFO..INFO + 44).step_by(2) {
        set_word(&mut code, at, 0x5555);
    }
    // WinGRecommendDIBFormat(&info)
    code.emit(&[0x1E]).push(INFO);
    code.call("WING", WING_RECOMMEND_DIB_FORMAT);
    code.emit(&[0x3D, 0x01, 0x00]); // cmp ax,1
    or_fail(&mut code, 2);
    let header: [u16; 20] = [40, 0, 1, 0, 1, 0, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, value) in header.into_iter().enumerate() {
        expect_word(&mut code, INFO + 2 * i as u16, value, 3 + i as u8);
    }
    expect_word(&mut code, INFO + 40, 0x5555, 30);
    expect_word(&mut code, INFO + 42, 0x5555, 31);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_recommend", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// GetObject gives a Win16 program a bitmap of WinG's as a 16-bit BITMAP
/// with the bits' 16:16 pointer, then the header, as Windows 98 SE gives
/// a DIB section (fixtures/probe-win16-dib-object). Comet Busters! makes
/// its title from one: with the 32-bit BITMAP the width was 0, and it
/// read a buffer of no bytes (#5225).
#[test]
fn get_object_gives_a_wing_bitmap_as_a_16_bit_one() {
    const BITS: u16 = INFO + 0x40;
    const GOT: u16 = INFO + 0x50;
    let mut code = Code::new();
    // 37 by 5, 8 bits, with two colours.
    let header: [u16; 24] = [
        40, 0, 37, 0, 5, 0, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
    ];
    for (i, value) in header.into_iter().enumerate() {
        set_word(&mut code, INFO + 2 * i as u16, value);
    }
    code.push(0).emit(&[0x1E]).push(INFO).emit(&[0x1E]).push(BITS);
    code.call("WING", WING_CREATE_BITMAP);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    let get_object = |code: &mut Code, size: u16| {
        code.emit(&[0x56]).push(size).emit(&[0x1E]).push(GOT);
        code.call("GDI", GET_OBJECT);
    };
    // A program that knows only BITMAP: no byte past it is written.
    set_word(&mut code, GOT + 14, 0x5555);
    get_object(&mut code, 14);
    code.emit(&[0x3D, 14, 0]); // cmp ax,14
    or_fail(&mut code, 2);
    for (i, value) in [0, 37, 5, 40, 0x0801].into_iter().enumerate() {
        expect_word(&mut code, GOT + 2 * i as u16, value, 3 + i as u8);
    }
    for i in [0, 2] {
        let (bits, got) = (BITS + i, GOT + 10 + i);
        code.emit(&[0xA1, lo(bits), hi(bits)]) // mov ax,[bits]
            .emit(&[0x3B, 0x06, lo(got), hi(got)]); // cmp ax,[got]
        or_fail(&mut code, 8);
    }
    expect_word(&mut code, GOT + 14, 0x5555, 9);
    // The header follows, and a longer buffer's size comes back.
    get_object(&mut code, 80);
    code.emit(&[0x3D, 80, 0]); // cmp ax,80
    or_fail(&mut code, 10);
    for (i, value) in [40, 0, 37, 0, 5, 0, 1, 8].into_iter().enumerate() {
        expect_word(&mut code, GOT + 14 + 2 * i as u16, value, 11 + i as u8);
    }
    expect_word(&mut code, GOT + 78, 0, 20);
    // Without a buffer it returns 0, and not the size.
    code.emit(&[0x56]).push(0).push(0).push(0); // push si
    code.call("GDI", GET_OBJECT);
    code.emit(&[0x3D, 0, 0]); // cmp ax,0
    or_fail(&mut code, 21);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_get_object", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}
