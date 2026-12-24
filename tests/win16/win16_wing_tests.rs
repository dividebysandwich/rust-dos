//! Win16 WinG: the built-in WING.DLL. The programs are made byte by
//! byte (tests/common/win16).

use crate::win16;

use win16::{CODE, Code, program, run};

const WING_RECOMMEND_DIB_FORMAT: u16 = 1002;
const WING_CREATE_BITMAP: u16 = 1003;
const WING_GET_DIB_POINTER: u16 = 1004;
const WING_CREATE_HALFTONE_PALETTE: u16 = 1007;

/// KERNEL's GlobalAlloc.
const GLOBAL_ALLOC: u16 = 15;
/// GDI's GetObject.
const GET_OBJECT: u16 = 82;
/// GDI's GetPaletteEntries and CreateHalftonePalette.
const GET_PALETTE_ENTRIES: u16 = 363;
const CREATE_HALFTONE_PALETTE: u16 = 529;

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
    // A buffer of 6 KB is filled to its end too. GMEM_FIXED's handle is
    // the block's selector.
    code.push(0).push(0).push(0x1800);
    code.call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x8B, 0xF8]) // mov di,ax
        .emit(&[0x8E, 0xC7]) // mov es,di
        .emit(&[0x26, 0xC7, 0x06, 0xFE, 0x17, 0x55, 0x55]); // mov word es:[17FEh],5555h
    code.emit(&[0x56]).push(0x1800).emit(&[0x57]).push(0); // push si; push di
    code.call("GDI", GET_OBJECT);
    code.emit(&[0x3D, 0x00, 0x18]); // cmp ax,1800h
    or_fail(&mut code, 22);
    code.emit(&[0x8E, 0xC7]) // mov es,di
        .emit(&[0x26, 0x81, 0x3E, 0xFE, 0x17, 0, 0]); // cmp word es:[17FEh],0
    or_fail(&mut code, 23);
    // A size past the end of the buffer's segment stops there, 16 bytes
    // on, and leaves the memory after the segment alone.
    code.emit(&[0x56]).push(0x40).emit(&[0x57]).push(0x17F0); // push si; push di
    code.call("GDI", GET_OBJECT);
    code.emit(&[0x3D, 0x10, 0x00]); // cmp ax,10h
    or_fail(&mut code, 25);
    // A negative size isn't one to fill: nothing after the header changes.
    set_word(&mut code, GOT + 54, 0x5555);
    get_object(&mut code, 0xFFFF);
    expect_word(&mut code, GOT + 54, 0x5555, 24);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_get_object", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// WinGCreateHalftonePalette gives WinG's 256 colours, which differ from
/// those of GDI's CreateHalftonePalette at entry 22, and both mark the
/// colours between the static ones PC_NOCOLLAPSE
/// (fixtures/probe-win16-wing-palette). WING.DLL gave the stock palette's
/// 20 colours, and Comet Busters! drew its game in them (#1147).
#[test]
fn the_halftone_palettes_have_wing_s_and_gdi_s_colours() {
    const GOT: u16 = INFO;
    let mut code = Code::new();
    let entries = |code: &mut Code, start: u16, fail: u8| {
        code.emit(&[0x56]).push(start).push(2).emit(&[0x1E]).push(GOT); // push si
        code.call("GDI", GET_PALETTE_ENTRIES);
        code.emit(&[0x3D, 2, 0]); // cmp ax,2
        or_fail(code, fail);
    };
    code.call("WING", WING_CREATE_HALFTONE_PALETTE);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    entries(&mut code, 22, 2);
    for (i, value) in [0x8181, 0x0481, 0x0081, 0x0400].into_iter().enumerate() {
        expect_word(&mut code, GOT + 2 * i as u16, value, 3 + i as u8);
    }
    entries(&mut code, 254, 7);
    for (i, value) in [0xFF00, 0x00FF, 0xFFFF, 0x00FF].into_iter().enumerate() {
        expect_word(&mut code, GOT + 2 * i as u16, value, 8 + i as u8);
    }
    code.push(0);
    code.call("GDI", CREATE_HALFTONE_PALETTE);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    entries(&mut code, 22, 12);
    for (i, value) in [0x7CFF, 0x0480, 0x50FF, 0x0450].into_iter().enumerate() {
        expect_word(&mut code, GOT + 2 * i as u16, value, 13 + i as u8);
    }
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_halftone", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// WinGGetDIBPointer writes the 40 bytes of the bitmap's header and
/// leaves the colours after it alone, as WinG's own WING.DLL does on
/// Windows 98 SE (fixtures/probe-win16-wing-palette). It wrote nothing.
#[test]
fn wing_get_dib_pointer_writes_the_header() {
    const GOT: u16 = INFO + 0x40;
    let mut code = Code::new();
    // 37 by 5, 8 bits.
    let mut header: [u16; 20] = [0; 20];
    header[..8].copy_from_slice(&[40, 0, 37, 0, 5, 0, 1, 8]);
    for (i, value) in header.into_iter().enumerate() {
        set_word(&mut code, INFO + 2 * i as u16, value);
    }
    set_word(&mut code, GOT + 40, 0x5555);
    code.push(0).emit(&[0x1E]).push(INFO).push(0).push(0);
    code.call("WING", WING_CREATE_BITMAP);
    code.emit(&[0x50, 0x1E]).push(GOT); // push ax; push ds
    code.call("WING", WING_GET_DIB_POINTER);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    code.emit(&[0x75, 0x06]) // jne over the exit
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    header[10] = 200; // biSizeImage
    header[16] = 256; // biClrUsed
    for (i, value) in header.into_iter().enumerate() {
        expect_word(&mut code, GOT + 2 * i as u16, value, 3 + i as u8);
    }
    expect_word(&mut code, GOT + 40, 0x5555, 23);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_dib_pointer", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}
