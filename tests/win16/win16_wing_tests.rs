//! Win16 WinG: the built-in WING.DLL. The programs are made byte by
//! byte (tests/common/win16).

use crate::win16;

use win16::{CODE, Code, program, run};

const WING_RECOMMEND_DIB_FORMAT: u16 = 1002;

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

const WING_CREATE_DC: u16 = 1001;
const WING_CREATE_BITMAP: u16 = 1003;
const WING_GET_DIB_POINTER: u16 = 1004;

/// `push word [at]`.
fn push_word(code: &mut Code, at: u16) {
    code.emit(&[0xFF, 0x36, lo(at), hi(at)]);
}

/// WinGGetDIBPointer gives the bits WinGCreateBitmap gave and writes
/// the bitmap's BITMAPINFOHEADER, 40 bytes and no colour table, at
/// pHeader: biSizeImage its rows' bytes and biClrUsed 256 although it
/// was made with 0. For a handle that isn't a WinG bitmap it returns
/// null and writes 40 zero bytes. WinG on Windows 98 SE does both
/// (fixtures/probe-wing-dib-pointer).
#[test]
fn wing_dib_pointer_writes_the_header() {
    // The bitmap's BITMAPINFO at INFO, its bits at 0x80, the DC and the
    // bitmap at 0x60 and 0x62, the header written at 0x200.
    let (bits, dc, bitmap, out) = (0x80, 0x60, 0x62, 0x200);
    let mut code = Code::new();
    let made: [u16; 20] = [40, 0, 4, 0, 0xFFFC, 0xFFFF, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, value) in made.into_iter().enumerate() {
        set_word(&mut code, INFO + 2 * i as u16, value);
    }
    code.call("WING", WING_CREATE_DC);
    code.emit(&[0xA3, lo(dc), hi(dc)]); // mov [dc],ax
    push_word(&mut code, dc);
    code.emit(&[0x1E]).push(INFO);
    code.emit(&[0x1E]).push(bits);
    code.call("WING", WING_CREATE_BITMAP);
    code.emit(&[0xA3, lo(bitmap), hi(bitmap)]); // mov [bitmap],ax
    for at in (out..out + 44).step_by(2) {
        set_word(&mut code, at, 0x5555);
    }
    push_word(&mut code, bitmap);
    code.emit(&[0x1E]).push(out);
    code.call("WING", WING_GET_DIB_POINTER);
    code.emit(&[0x3B, 0x06, lo(bits), hi(bits)]); // cmp ax,[bits]
    or_fail(&mut code, 2);
    code.emit(&[0x3B, 0x16, lo(bits + 2), hi(bits + 2)]); // cmp dx,[bits+2]
    or_fail(&mut code, 3);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    code.emit(&[0x75, 0x06]) // jnz over the exit
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);
    let header: [u16; 20] = [40, 0, 4, 0, 0xFFFC, 0xFFFF, 1, 8, 0, 0, 16, 0, 0, 0, 0, 0, 256, 0, 0, 0];
    for (i, value) in header.into_iter().enumerate() {
        expect_word(&mut code, out + 2 * i as u16, value, 10 + i as u8);
    }
    expect_word(&mut code, out + 40, 0x5555, 30);
    expect_word(&mut code, out + 42, 0x5555, 31);
    // A handle that isn't a WinG bitmap.
    for at in (out..out + 44).step_by(2) {
        set_word(&mut code, at, 0x5555);
    }
    code.push(0x1234);
    code.emit(&[0x1E]).push(out);
    code.call("WING", WING_GET_DIB_POINTER);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    or_fail(&mut code, 40);
    for i in 0..20 {
        expect_word(&mut code, out + 2 * i, 0, 41 + i as u8);
    }
    expect_word(&mut code, out + 40, 0x5555, 70);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_dib_pointer", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}
