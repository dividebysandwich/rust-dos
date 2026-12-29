//! Win16 WinG: the built-in WING.DLL. The programs are made byte by
//! byte (tests/common/win16).

use crate::win16;

use std::fs;
use win16::{CODE, Code, program, program_named, run, run_with};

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

/// On Windows 98 SE (fixtures/probe-win16-task-psp), a WinG bitmap that a
/// task didn't delete keeps its selector and its pixels after the task
/// ends, and 16 GlobalAllocs don't get the selector. It isn't a block of
/// the global heap. DeleteObject frees it. That WinGGetDIBPointer then
/// gives 0 is rust-dos's own choice (`wing_bits`).
#[test]
fn a_task_s_end_keeps_an_undeleted_wing_bitmap_selector_until_delete() {
    const GLOBAL_LOCK: u16 = 18;
    const GLOBAL_SIZE: u16 = 20;
    const GLOBAL_HANDLE: u16 = 21;
    const YIELD: u16 = 29;
    const GET_MODULE_HANDLE: u16 = 47;
    const WIN_EXEC: u16 = 166;
    const DELETE_OBJECT: u16 = 69;

    const BITS: u16 = INFO + 0x40;
    const SEL: u16 = INFO + 0x60;
    const HBM: u16 = INFO + 0x62;
    const PATH: u16 = INFO + 0x80;
    const GOT: u16 = INFO + 0xA0;

    let mut child = Code::new();
    let header: [u16; 24] = [
        40, 0, 37, 0, 5, 0, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
    ];
    for (i, value) in header.into_iter().enumerate() {
        set_word(&mut child, INFO + 2 * i as u16, value);
    }
    set_word(&mut child, BITS + 2, 0);
    child
        .push(0)
        .emit(&[0x1E])
        .push(INFO)
        .emit(&[0x1E])
        .push(BITS);
    child.call("WING", WING_CREATE_BITMAP);
    child.emit(&[0x8B, 0xF0]); // mov si,ax
    child
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jne over fail 2
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    child
        .emit(&[0x83, 0x3E, lo(BITS + 2), hi(BITS + 2), 0]) // cmp word [BITS+2],0
        .emit(&[0x75, 0x06]) // jne over fail 3
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    // Write sentinel pixels A5h 5Ah to bits[0..2].
    child
        .emit(&[0x8E, 0x06, lo(BITS + 2), hi(BITS + 2)]) // mov es,[BITS+2]
        .emit(&[0x26, 0xC7, 0x06, 0x00, 0x00, 0xA5, 0x5A]); // mov word es:[0],5AA5h
    child
        .emit(&[0xA1, lo(BITS + 2), hi(BITS + 2)]) // mov ax,[BITS+2]
        .emit(&[0xA3, lo(SEL), hi(SEL)]) // mov [SEL],ax
        .emit(&[0x89, 0x36, lo(HBM), hi(HBM)]); // mov [HBM],si
    for (i, word) in [0x554Fu16, 0x2E54, 0x4942, 0x004E].into_iter().enumerate() {
        set_word(&mut child, PATH + 2 * i as u16, word);
    }
    child
        .emit(&[0x31, 0xC9]) // xor cx,cx
        .emit(&[0xBA, lo(PATH), hi(PATH)]) // mov dx,PATH
        .emit(&[0xB4, 0x3C, 0xCD, 0x21]) // mov ah,3Ch; int 21h
        .emit(&[0x73, 0x06]) // jnc over fail 4
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);
    child
        .emit(&[0x89, 0xC3]) // mov bx,ax
        .emit(&[0xB9, 0x04, 0x00]) // mov cx,4
        .emit(&[0xBA, lo(SEL), hi(SEL)]) // mov dx,SEL
        .emit(&[0xB4, 0x40, 0xCD, 0x21]) // mov ah,40h; int 21h
        .emit(&[0x73, 0x06]) // jnc over fail 5
        .emit(&[0xB0, 5, 0xB4, 0x4C, 0xCD, 0x21]);
    child
        .emit(&[0xB4, 0x3E, 0xCD, 0x21]) // mov ah,3Eh; int 21h
        .emit(&[0x73, 0x06]) // jnc over fail 6
        .emit(&[0xB0, 6, 0xB4, 0x4C, 0xCD, 0x21]);
    // Exit without calling DeleteObject(hbm).
    child.emit(&[0xB0, 7]).exit_al();
    let child = program_named("CHILD", &child, CODE);

    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[0x3D, 0x20, 0x00, 0x73, 0x06]) // cmp ax,32; jae over fail 2
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    let wait = code.here();
    let name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE).emit(&[
        0x0B, 0xC0, // or ax,ax
        0x74, 0x07, // jz over call Yield + jmp wait
    ]);
    code.call("KERNEL", YIELD);
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0xEB, back]); // jmp wait
    for (i, word) in [0x554Fu16, 0x2E54, 0x4942, 0x004E].into_iter().enumerate() {
        set_word(&mut code, PATH + 2 * i as u16, word);
    }
    code.emit(&[0xB8, 0x00, 0x3D]) // mov ax,3D00h
        .emit(&[0xBA, lo(PATH), hi(PATH)]) // mov dx,PATH
        .emit(&[0xCD, 0x21]) // int 21h
        .emit(&[0x73, 0x06]) // jnc over fail 3
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x89, 0xC3]) // mov bx,ax
        .emit(&[0xB9, 0x04, 0x00]) // mov cx,4
        .emit(&[0xBA, lo(SEL), hi(SEL)]) // mov dx,SEL
        .emit(&[0xB4, 0x3F, 0xCD, 0x21]) // mov ah,3Fh; int 21h
        .emit(&[0x73, 0x06]) // jnc over fail 4
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x3D, 0x04, 0x00]); // cmp ax,4
    or_fail(&mut code, 4);
    code.emit(&[0xB4, 0x3E, 0xCD, 0x21]) // mov ah,3Eh; int 21h
        .emit(&[0x73, 0x06]) // jnc over fail 5
        .emit(&[0xB0, 5, 0xB4, 0x4C, 0xCD, 0x21]);
    // 1. Claim 16 dummy blocks; none may reuse the child's WinG selector.
    code.emit(&[0xBF, 0x10, 0x00]); // mov di,16
    let pad_loop = code.here();
    code.push(0).push(0).push(32).call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x0B, 0xC0, 0x75, 0x06, 0xB0, 6, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x3B, 0x06, lo(SEL), hi(SEL)]) // cmp ax,[SEL]
        .emit(&[0x75, 0x06]) // jne over fail 7
        .emit(&[0xB0, 7, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x4F]); // dec di
    let back_pad = pad_loop.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x75, back_pad]); // jnz pad_loop
    // 2. GetObject(hbm, 14, &got) returns the same selector in bmBits.
    code.emit(&[0xFF, 0x36, lo(HBM), hi(HBM)])
        .push(14)
        .emit(&[0x1E])
        .push(GOT);
    code.call("GDI", GET_OBJECT);
    code.emit(&[0x3D, 14, 0]);
    or_fail(&mut code, 8);
    code.emit(&[0xA1, lo(GOT + 12), hi(GOT + 12)])
        .emit(&[0x3B, 0x06, lo(SEL), hi(SEL)]);
    or_fail(&mut code, 9);
    // 3. WinGGetDIBPointer(hbm, NULL) gives the exact same selector:0 and pixels.
    code.emit(&[0xFF, 0x36, lo(HBM), hi(HBM)]).push(0).push(0);
    code.call("WING", WING_GET_DIB_POINTER);
    code.emit(&[0x0B, 0xC0]); // or ax,ax (offset must be 0)
    or_fail(&mut code, 10);
    code.emit(&[0x3B, 0x16, lo(SEL), hi(SEL)]); // cmp dx,[SEL]
    or_fail(&mut code, 11);
    code.emit(&[0x8E, 0xC2]) // mov es,dx
        .emit(&[0x26, 0x81, 0x3E, 0x00, 0x00, 0xA5, 0x5A]); // cmp word es:[0],5AA5h
    or_fail(&mut code, 12);
    // 4. The selector isn't a block of the global heap.
    code.emit(&[0xFF, 0x36, lo(SEL), hi(SEL)]); // push word [SEL]
    code.call("KERNEL", GLOBAL_SIZE);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    or_fail(&mut code, 14);
    code.emit(&[0xFF, 0x36, lo(SEL), hi(SEL)]); // push word [SEL]
    code.call("KERNEL", GLOBAL_HANDLE);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    or_fail(&mut code, 15);
    code.emit(&[0xFF, 0x36, lo(SEL), hi(SEL)]); // push word [SEL]
    code.call("KERNEL", GLOBAL_LOCK); // the selector itself
    code.emit(&[0x3B, 0x16, lo(SEL), hi(SEL)]); // cmp dx,[SEL]
    or_fail(&mut code, 18);
    // 5. DeleteObject frees the selector and invalidates WinGGetDIBPointer.
    code.emit(&[0xFF, 0x36, lo(HBM), hi(HBM)]); // push word [HBM]
    code.call("GDI", DELETE_OBJECT);
    code.emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jne over fail 13
        .emit(&[0xB0, 13, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x0F, 0x00, 0x26, lo(SEL), hi(SEL)]) // verr [SEL]
        .emit(&[0x75, 0x06]) // jne over fail 17
        .emit(&[0xB0, 17, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0xFF, 0x36, lo(HBM), hi(HBM)]).push(0).push(0);
    code.call("WING", WING_GET_DIB_POINTER);
    code.emit(&[0x0B, 0xC2]); // or ax,dx
    or_fail(&mut code, 16);
    code.emit(&[0xB0, 0x01]).exit_al();
    let child_path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    let child_name = code.here();
    code.emit(b"CHILD\0");
    code.patch(path_at, child_path);
    code.patch(name_at, child_name);

    let (exit, log) = run_with("wing16_task_end", program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert!(
        log.lines()
            .any(|l| l.starts_with("[W16] Task") && l.contains("ended with exit code 7")),
        "{log}"
    );
}

/// A WinG bitmap that a task didn't delete keeps its selector and its
/// pixels until DeleteObject, when the task's end unloads WING.DLL too:
/// here nothing else has it loaded. On Windows 98 SE
/// (fixtures/probe-win16-task-psp) they stay after the task ended and the
/// parent then unloaded WING.DLL.
#[test]
fn wing_unload_keeps_an_undeleted_wing_bitmap_selector_until_delete() {
    const GLOBAL_SIZE: u16 = 20;
    const GLOBAL_HANDLE: u16 = 21;
    const YIELD: u16 = 29;
    const GET_MODULE_HANDLE: u16 = 47;
    const WIN_EXEC: u16 = 166;
    const DELETE_OBJECT: u16 = 69;

    const BITS: u16 = INFO + 0x40;
    const SEL: u16 = INFO + 0x60;
    const HBM: u16 = INFO + 0x62;
    const PATH: u16 = INFO + 0x80;
    const GOT: u16 = INFO + 0xA0;

    let mut child = Code::new();
    let header: [u16; 24] = [
        40, 0, 19, 0, 3, 0, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
    ];
    for (i, value) in header.into_iter().enumerate() {
        set_word(&mut child, INFO + 2 * i as u16, value);
    }
    set_word(&mut child, BITS + 2, 0);
    child
        .push(0)
        .emit(&[0x1E])
        .push(INFO)
        .emit(&[0x1E])
        .push(BITS);
    child.call("WING", WING_CREATE_BITMAP);
    child.emit(&[0x8B, 0xF0]); // mov si,ax
    child
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jne over fail 2
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    child
        .emit(&[0x83, 0x3E, lo(BITS + 2), hi(BITS + 2), 0]) // cmp word [BITS+2],0
        .emit(&[0x75, 0x06]) // jne over fail 3
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    // Write sentinel pixels DE AD BE EF to bits[0..4].
    child
        .emit(&[0x8E, 0x06, lo(BITS + 2), hi(BITS + 2)]) // mov es,[BITS+2]
        .emit(&[0x26, 0xC7, 0x06, 0x00, 0x00, 0xDE, 0xAD]) // mov word es:[0],ADDEh
        .emit(&[0x26, 0xC7, 0x06, 0x02, 0x00, 0xBE, 0xEF]); // mov word es:[2],EFBEh
    child
        .emit(&[0xA1, lo(BITS + 2), hi(BITS + 2)]) // mov ax,[BITS+2]
        .emit(&[0xA3, lo(SEL), hi(SEL)]) // mov [SEL],ax
        .emit(&[0x89, 0x36, lo(HBM), hi(HBM)]); // mov [HBM],si
    for (i, word) in [0x554Fu16, 0x2E54, 0x4942, 0x004E].into_iter().enumerate() {
        set_word(&mut child, PATH + 2 * i as u16, word);
    }
    child
        .emit(&[0x31, 0xC9, 0xBA, lo(PATH), hi(PATH), 0xB4, 0x3C, 0xCD, 0x21])
        .emit(&[0x73, 0x06, 0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);
    child
        .emit(&[
            0x89,
            0xC3,
            0xB9,
            0x04,
            0x00,
            0xBA,
            lo(SEL),
            hi(SEL),
            0xB4,
            0x40,
            0xCD,
            0x21,
        ])
        .emit(&[0x73, 0x06, 0xB0, 5, 0xB4, 0x4C, 0xCD, 0x21]);
    child
        .emit(&[0xB4, 0x3E, 0xCD, 0x21])
        .emit(&[0x73, 0x06, 0xB0, 6, 0xB4, 0x4C, 0xCD, 0x21]);
    child.emit(&[0xB0, 7]).exit_al();
    let child = program_named("CHILD", &child, CODE);

    // Parent intentionally does NOT import WING so child exit unloads WING.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[
        0x3D, 0x20, 0x00, 0x73, 0x06, 0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21,
    ]);
    let wait = code.here();
    let name_at = code.here() + 2;
    code.push_far(0)
        .call("KERNEL", GET_MODULE_HANDLE)
        .emit(&[0x0B, 0xC0, 0x74, 0x07]);
    code.call("KERNEL", YIELD);
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0xEB, back]);
    // Confirm WING has unloaded.
    let wing_name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE);
    code.emit(&[0x0B, 0xC0]);
    or_fail(&mut code, 3);
    for (i, word) in [0x554Fu16, 0x2E54, 0x4942, 0x004E].into_iter().enumerate() {
        set_word(&mut code, PATH + 2 * i as u16, word);
    }
    code.emit(&[0xB8, 0x00, 0x3D, 0xBA, lo(PATH), hi(PATH), 0xCD, 0x21])
        .emit(&[0x73, 0x06, 0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[
        0x89,
        0xC3,
        0xB9,
        0x04,
        0x00,
        0xBA,
        lo(SEL),
        hi(SEL),
        0xB4,
        0x3F,
        0xCD,
        0x21,
    ])
    .emit(&[0x73, 0x06, 0xB0, 5, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x3D, 0x04, 0x00]);
    or_fail(&mut code, 5);
    code.emit(&[0xB4, 0x3E, 0xCD, 0x21])
        .emit(&[0x73, 0x06, 0xB0, 6, 0xB4, 0x4C, 0xCD, 0x21]);
    // Claim 16 dummy blocks; none may reuse the unloaded WING bitmap's selector.
    code.emit(&[0xBF, 0x10, 0x00]); // mov di,16
    let pad_loop = code.here();
    code.push(0).push(0).push(32).call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0x0B, 0xC0, 0x75, 0x06, 0xB0, 7, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x3B, 0x06, lo(SEL), hi(SEL)])
        .emit(&[0x75, 0x06, 0xB0, 8, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x4F]);
    let back_pad = pad_loop.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0x75, back_pad]);
    // GetObject still returns the same selector in bmBits.
    code.emit(&[0xFF, 0x36, lo(HBM), hi(HBM)])
        .push(14)
        .emit(&[0x1E])
        .push(GOT);
    code.call("GDI", GET_OBJECT);
    code.emit(&[0x3D, 14, 0]);
    or_fail(&mut code, 9);
    code.emit(&[0xA1, lo(GOT + 12), hi(GOT + 12)])
        .emit(&[0x3B, 0x06, lo(SEL), hi(SEL)]);
    or_fail(&mut code, 10);
    // Direct read via SEL still returns DE AD BE EF.
    code.emit(&[0x8E, 0x06, lo(SEL), hi(SEL)]) // mov es,[SEL]
        .emit(&[0x26, 0x81, 0x3E, 0x00, 0x00, 0xDE, 0xAD]);
    or_fail(&mut code, 11);
    code.emit(&[0x26, 0x81, 0x3E, 0x02, 0x00, 0xBE, 0xEF]);
    or_fail(&mut code, 12);
    // The selector isn't a block of the global heap.
    code.emit(&[0xFF, 0x36, lo(SEL), hi(SEL)])
        .call("KERNEL", GLOBAL_SIZE);
    code.emit(&[0x0B, 0xC2]);
    or_fail(&mut code, 14);
    code.emit(&[0xFF, 0x36, lo(SEL), hi(SEL)])
        .call("KERNEL", GLOBAL_HANDLE);
    code.emit(&[0x0B, 0xC2]);
    or_fail(&mut code, 15);
    // DeleteObject frees the selector.
    code.emit(&[0xFF, 0x36, lo(HBM), hi(HBM)])
        .call("GDI", DELETE_OBJECT);
    code.emit(&[0x0B, 0xC0, 0x75, 0x06, 0xB0, 13, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x0F, 0x00, 0x26, lo(SEL), hi(SEL)]) // verr [SEL]
        .emit(&[0x75, 0x06]) // jne over fail 17
        .emit(&[0xB0, 17, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0xB0, 0x01]).exit_al();
    let child_path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    let child_name = code.here();
    code.emit(b"CHILD\0");
    let wing_name = code.here();
    code.emit(b"WING\0");
    code.patch(path_at, child_path);
    code.patch(name_at, child_name);
    code.patch(wing_name_at, wing_name);

    let (exit, log) = run_with("wing16_unload", program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert!(
        log.lines()
            .any(|l| l.starts_with("[W16] Task") && l.contains("ended with exit code 7")),
        "{log}"
    );
}
