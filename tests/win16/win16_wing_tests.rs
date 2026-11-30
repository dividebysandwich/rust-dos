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
