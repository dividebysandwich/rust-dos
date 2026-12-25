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
        40, 0, 37, 0, 5, 0, 1, 8, 0, 0, 1000, 0, 3000, 0, 2000, 0, 2, 0, 2, 0, 0, 0, 0, 0,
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
    // The size of the bits is GDI's, and the rest is the program's.
    for (i, value) in [200, 0, 3000, 0, 2000, 0, 2, 0, 2].into_iter().enumerate() {
        expect_word(&mut code, GOT + 34 + 2 * i as u16, value, 26 + i as u8);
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
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_get_object", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// A program that gives GetObject `size` for a monochrome bitmap and a
/// buffer at `at` of a block of 1800h bytes.
fn object_of_size(test: &str, size: u16, at: u16) {
    const CREATE_BITMAP: u16 = 48;
    let mut code = Code::new();
    code.push(37).push(5).push(1).push(1).push(0).push(0);
    code.call("GDI", CREATE_BITMAP);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    code.push(0).push(0).push(0x1800);
    code.call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x56]).push(size).emit(&[0x50]).push(at); // push si; push ax
    code.call("GDI", GET_OBJECT);
    code.emit(&[0xB0, 0x01]).exit_al();
    run(test, program(&code, CODE));
}

/// GetObject fills the size it is given for a bitmap. Windows 98 SE ends
/// the program whose size is negative (fixtures/probe-win16-dib-object).
#[test]
#[should_panic(expected = "ended: a general protection fault")]
fn get_object_of_a_negative_size_ends_the_program() {
    object_of_size("wing16_object_negative", 0xFFFF, 0);
}

/// The same for a size that runs past the end of the buffer's segment.
#[test]
#[should_panic(expected = "ended: a general protection fault")]
fn get_object_past_the_buffer_s_segment_ends_the_program() {
    object_of_size("wing16_object_past", 0x40, 0x17F0);
}

/// A bitmap compatible with WinG's DC, while a WinG bitmap is selected in
/// it, is a DIB section with a pointer of its own. CreateHalftonePalette
/// gives the stock palette for a DC of a display without a palette, and
/// none for a handle that isn't a DC (Windows 98 SE,
/// fixtures/probe-win16-wing-palette).
#[test]
fn wing_s_dc_makes_dib_sections_and_a_deep_screen_has_the_stock_palette() {
    const BITS: u16 = INFO + 0x40;
    const WING_CREATE_DC: u16 = 1001;
    const SELECT_OBJECT: u16 = 45;
    const CREATE_COMPATIBLE_BITMAP: u16 = 51;
    const GET_STOCK_OBJECT: u16 = 87;
    const DEFAULT_PALETTE: u16 = 15;
    const GET_DC: u16 = 66;
    let mut code = Code::new();
    for (i, value) in [40, 0, 37, 0, 5, 0, 1, 8].into_iter().enumerate() {
        set_word(&mut code, INFO + 2 * i as u16, value);
    }
    for at in (INFO + 16..INFO + 40).step_by(2) {
        set_word(&mut code, at, 0);
    }
    set_word(&mut code, INFO + 32, 2);
    code.call("WING", WING_CREATE_DC);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    code.push(0).emit(&[0x1E]).push(INFO).emit(&[0x1E]).push(BITS);
    code.call("WING", WING_CREATE_BITMAP);
    code.emit(&[0x56, 0x50]); // push si; push ax
    code.call("GDI", SELECT_OBJECT);
    code.emit(&[0x56]).push(20).push(4); // push si
    code.call("GDI", CREATE_COMPATIBLE_BITMAP);
    code.emit(&[0x50]).push(0).push(0); // push ax
    code.call("WING", WING_GET_DIB_POINTER);
    // Selector:0, another selector than the first bitmap's.
    code.emit(&[0x0B, 0xC0]); // or ax,ax
    or_fail(&mut code, 2);
    code.emit(&[0x0B, 0xD2, 0x75, 0x06]) // or dx,dx; jne over the next
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x3B, 0x16, lo(BITS + 2), hi(BITS + 2)]) // cmp dx,[BITS+2]
        .emit(&[0x75, 0x06]) // jne over the next
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);

    code.push(DEFAULT_PALETTE).call("GDI", GET_STOCK_OBJECT);
    code.emit(&[0x8B, 0xF8]); // mov di,ax
    code.push(0).call("USER", GET_DC);
    code.emit(&[0x50]).call("GDI", CREATE_HALFTONE_PALETTE); // push ax
    code.emit(&[0x3B, 0xC7]); // cmp ax,di
    or_fail(&mut code, 5);
    code.push(3).call("GDI", CREATE_HALFTONE_PALETTE);
    code.emit(&[0x0B, 0xC0]); // or ax,ax
    or_fail(&mut code, 6);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_compatible", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// DeleteObject frees the selectors of a WinG bitmap's bits: a program
/// can make and delete more bitmaps than there are selectors, and
/// WinGGetDIBPointer doesn't know a deleted one (#5263): it gives 0, where
/// Windows 98 SE gives an earlier call's pointer.
#[test]
fn deleted_wing_bitmaps_free_their_selectors() {
    const BITS: u16 = INFO + 0x40;
    const DELETE_OBJECT: u16 = 69;
    let mut code = Code::new();
    let header: [u16; 24] = [
        40, 0, 37, 0, 5, 0, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
    ];
    for (i, value) in header.into_iter().enumerate() {
        set_word(&mut code, INFO + 2 * i as u16, value);
    }
    code.emit(&[0xBF, 0x28, 0x23]); // mov di,9000: an LDT has 8192 entries
    let again = code.here();
    set_word(&mut code, BITS + 2, 0);
    code.push(0).emit(&[0x1E]).push(INFO).emit(&[0x1E]).push(BITS);
    code.call("WING", WING_CREATE_BITMAP);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    code.emit(&[0x83, 0x3E, lo(BITS + 2), hi(BITS + 2), 0]) // cmp word [BITS+2],0
        .emit(&[0x75, 0x06]) // jne over the next
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x56]).call("GDI", DELETE_OBJECT); // push si
    code.emit(&[0x4F, 0x74, 0x03]); // dec di; jz over the next
    let back = again.wrapping_sub(code.here() + 3);
    code.emit(&[0xE9, lo(back), hi(back)]); // jmp again
    code.emit(&[0x56]).push(0).push(0); // push si
    code.call("WING", WING_GET_DIB_POINTER);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    or_fail(&mut code, 3);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("wing16_deleted", program(&code, CODE));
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
    // The static colours have the flag too: this desktop has no palette.
    for (i, value) in [0xFF00, 0x04FF, 0xFFFF, 0x04FF].into_iter().enumerate() {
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
