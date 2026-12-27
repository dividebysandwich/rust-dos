//! Windows 3.1's GDI heap (`Shim::Win31GdiHeap`, src/win32/shims/win31):
//! a program with the shim finds its bitmaps through TOOLHELP as it did
//! on Windows 3.1, and BitBlt draws from the device BITMAP it changed, as
//! Lunicus's LUNIFX.DLL does. GDI's drawing into that bitmap goes where
//! the BITMAP's bmBits points, as Windows 3.1's display driver put it. A
//! program without the shim finds the same in GDI's data segment, which
//! SystemHeapInfo, LoadModule and LoadLibrary give. The programs are made
//! byte by byte (tests/common/win16) and end with the number of the first
//! check that failed, 0 when all held. They call InitTask first, as a
//! program's C startup code does, and those of the shim run on real Windows
//! for Workgroups 3.11 too, which gives the results they expect (#2007).

use crate::win16;

use rust_dos::config::DesktopDepth;
use rust_dos::win32::shims;
use rust_dos_pe as pe;
use win16::{CODE, Code, program, run, run_with};

/// KERNEL's, GDI's and TOOLHELP's ordinals the programs call.
const GLOBAL_LOCK: u16 = 18;
const LOAD_MODULE: u16 = 45;
const GET_MODULE_HANDLE: u16 = 47;
const GET_MODULE_USAGE: u16 = 48;
const LOAD_LIBRARY: u16 = 95;
const FREE_LIBRARY: u16 = 96;
const INIT_TASK: u16 = 91;
const WIN_EXEC: u16 = 166;
const PAT_BLT: u16 = 29;
const TEXT_OUT: u16 = 33;
const BIT_BLT: u16 = 34;
const SELECT_OBJECT: u16 = 45;
const CREATE_BITMAP: u16 = 48;
const CREATE_COMPATIBLE_DC: u16 = 52;
const DELETE_DC: u16 = 68;
const DELETE_OBJECT: u16 = 69;
const GET_BITMAP_BITS: u16 = 74;
const GET_CLIP_BOX: u16 = 77;
const SET_BITMAP_BITS: u16 = 106;
const GET_DIBITS: u16 = 441;
const GET_OBJECT: u16 = 82;
const GLOBAL_HANDLE_TO_SEL: u16 = 50;
const SYSTEM_HEAP_INFO: u16 = 71;
const MEMORY_READ: u16 = 78;

/// Where the programs keep things in their data segment: the bitmap and
/// DC read from and drawn into, GDI's selector, the first hGDISegment,
/// the offset MemoryRead reads at and what it read, a SYSHEAPINFO, the
/// pixels the device BITMAP is pointed at and those GetBitmapBits gave,
/// a string TextOut draws, the device BITMAP's bmBits before the program
/// changed it, where the program has the BITMAP, a clip box, the bits the
/// bitmap is made with, and a BITMAPINFO for GetDIBits, out of the way.
/// Below 10h is the instance data InitTask writes.
const BITMAP: u16 = 0x10;
const DC: u16 = 0x12;
const TARGET: u16 = 0x14;
const TARGET_DC: u16 = 0x16;
const GDI_SEL: u16 = 0x18;
const FIRST: u16 = 0x1A;
const OFFSET: u16 = 0x1C;
const READ: u16 = 0x20;
const INFO: u16 = 0x30;
const H_GDI_SEGMENT: u16 = INFO + 0x0A;
const PIXELS: u16 = 0x40;
const GOT: u16 = 0x60;
const TEXT: u16 = 0x70;
const ORIGINAL_BITS: u16 = 0x80;
const DEVICE: u16 = 0x84;
const CLIP: u16 = 0x88;
const OWN: u16 = 0x90;
const INFO_HEADER: u16 = 0x400;

/// The device BITMAP's fields LUNIFX.DLL writes.
const BM_WIDTH: u8 = 0x02;
const BM_HEIGHT: u8 = 0x04;
const BM_WIDTH_BYTES: u8 = 0x06;
const BM_BITS: u8 = 0x0A;

/// The size of the picture BitBlt copies.
const WIDTH: u16 = 8;
const HEIGHT: u16 = 2;

fn lo(v: u16) -> u8 {
    v as u8
}

fn hi(v: u16) -> u8 {
    (v >> 8) as u8
}

/// mov word [at],value.
fn set(code: &mut Code, at: u16, value: u16) {
    code.emit(&[0xC7, 0x06, lo(at), hi(at), lo(value), hi(value)]);
}

/// mov [at],ax.
fn store_ax(code: &mut Code, at: u16) {
    code.emit(&[0xA3, lo(at), hi(at)]);
}

/// push word [at].
fn push_word(code: &mut Code, at: u16) {
    code.emit(&[0xFF, 0x36, lo(at), hi(at)]);
}

/// push ds; push `at`: a far pointer into the data segment.
fn push_data(code: &mut Code, at: u16) {
    code.emit(&[0x1E]).push(at);
}

/// End with `fail` unless the last comparison found them equal.
fn or_fail(code: &mut Code, fail: u8) {
    code.emit(&[0x74, 0x06]) // je over the exit
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// End with `fail` unless AX is `value`.
fn expect_ax(code: &mut Code, value: u16, fail: u8) {
    code.emit(&[0x3D, lo(value), hi(value)]);
    or_fail(code, fail);
}

/// End with `fail` unless the word at `at` is `value`.
fn expect(code: &mut Code, at: u16, value: u16, fail: u8) {
    code.emit(&[0x81, 0x3E, lo(at), hi(at), lo(value), hi(value)]);
    or_fail(code, fail);
}

/// End with `fail` unless the word at ES:BX+`field` is `value`.
fn expect_field(code: &mut Code, field: u8, value: u16, fail: u8) {
    code.emit(&[0x26, 0x81, 0x7F, field, lo(value), hi(value)]);
    or_fail(code, fail);
}

/// End with `fail` unless the word at ES:BX+`field` is the word at `at`.
fn expect_field_is(code: &mut Code, field: u8, at: u16, fail: u8) {
    code.emit(&[0x26, 0x8B, 0x47, field]) // mov ax,es:[bx+field]
        .emit(&[0x3B, 0x06, lo(at), hi(at)]); // cmp ax,[at]
    or_fail(code, fail);
}

/// mov word es:[bx+field],value.
fn set_field(code: &mut Code, field: u8, value: u16) {
    code.emit(&[0x26, 0xC7, 0x47, field, lo(value), hi(value)]);
}

/// SystemHeapInfo(ds:INFO), its dwSize set, which must give TRUE.
fn system_heap_info(code: &mut Code, fail: u8) {
    set(code, INFO, 0x0C);
    set(code, INFO + 2, 0);
    push_data(code, INFO);
    code.call("TOOLHELP", SYSTEM_HEAP_INFO);
    expect_ax(code, 1, fail);
}

/// MemoryRead(word [GDI_SEL], the word at `from` plus `add`, ds:READ,
/// `len`): the bytes at that offset of GDI's segment, the offset a dword
/// as LUNIFX.DLL works it out.
fn read_gdi(code: &mut Code, from: u16, add: u16, len: u16) {
    code.emit(&[0xA1, lo(from), hi(from)]); // mov ax,[from]
    store_ax(code, OFFSET);
    set(code, OFFSET + 2, 0);
    push_word(code, GDI_SEL);
    code.emit(&[0xA1, lo(OFFSET), hi(OFFSET)]) // mov ax,[OFFSET]
        .emit(&[0x8B, 0x16, lo(OFFSET + 2), hi(OFFSET + 2)]) // mov dx,[OFFSET+2]
        .emit(&[0x05, lo(add), hi(add)]) // add ax,add
        .emit(&[0x83, 0xD2, 0x00]) // adc dx,0
        .emit(&[0x52, 0x50]); // push dx; push ax
    push_data(code, READ);
    code.push(0).push(len).call("TOOLHELP", MEMORY_READ);
}

/// CreateBitmap(`width`, `height`, 1, 8, bits) into `at`, the bits at
/// `bits` in the data segment (NULL for 0), and a memory DC it is
/// selected into into `dc`.
fn bitmap_in_dc(code: &mut Code, width: u16, height: u16, bits: u16, at: u16, dc: u16) {
    code.push(width).push(height).push(1).push(8);
    if bits == 0 {
        code.push(0).push(0);
    } else {
        push_data(code, bits);
    }
    code.call("GDI", CREATE_BITMAP);
    store_ax(code, at);
    code.push(0).call("GDI", CREATE_COMPATIBLE_DC);
    store_ax(code, dc);
    push_word(code, dc);
    push_word(code, at);
    code.call("GDI", SELECT_OBJECT);
}

/// What LUNIFX.DLL does first, after InitTask: make a bitmap of 4 by 1
/// with bits and select it, find its device BITMAP through GDI's heap
/// (the handle table entry at the handle's offset, the object's global
/// handle at +0Ah of the object), set its size to 8 by 2 and point
/// bmBits at pixels of its own. It makes a bitmap of 8 by 2 to blit into
/// too, and keeps where the BITMAP is and where its bmBits pointed.
/// Without GDI's heap the program ends with 20h.
///
/// On Windows 3.1 a task's DLLs are initialized in InitTask: without it
/// TOOLHELP's LibMain hasn't run, and SystemHeapInfo fails (check 1).
fn change_device_bitmap() -> Code {
    let mut code = Code::new();
    code.call("KERNEL", INIT_TASK);
    for i in 0..(WIDTH * HEIGHT / 2) {
        set(&mut code, PIXELS + 2 * i, 0x0201 + 0x0202 * i);
    }
    // The bitmap's own bits: 11h, 22h, 33h, 44h. (Without bits, real
    // Windows 3.1 leaves them as the memory was.)
    set(&mut code, OWN, 0x2211);
    set(&mut code, OWN + 2, 0x4433);
    bitmap_in_dc(&mut code, 4, 1, OWN, BITMAP, DC);
    bitmap_in_dc(&mut code, WIDTH, HEIGHT, 0, TARGET, TARGET_DC);

    // Two calls, which give the same segment.
    system_heap_info(&mut code, 1);
    code.emit(&[0xA1, lo(H_GDI_SEGMENT), hi(H_GDI_SEGMENT)]); // mov ax,[hGDISegment]
    store_ax(&mut code, FIRST);
    system_heap_info(&mut code, 2);
    code.emit(&[0xA1, lo(H_GDI_SEGMENT), hi(H_GDI_SEGMENT)]) // mov ax,[hGDISegment]
        .emit(&[0x3B, 0x06, lo(FIRST), hi(FIRST)]); // cmp ax,[FIRST]
    or_fail(&mut code, 3);
    code.emit(&[0x83, 0x3E, lo(H_GDI_SEGMENT), hi(H_GDI_SEGMENT), 0x00]) // cmp word [hGDISegment],0
        .emit(&[0x75, 0x06]) // jne over the exit
        .emit(&[0xB0, 0x20, 0xB4, 0x4C, 0xCD, 0x21]);
    push_word(&mut code, H_GDI_SEGMENT);
    code.call("TOOLHELP", GLOBAL_HANDLE_TO_SEL);
    store_ax(&mut code, GDI_SEL);

    // The handle table entry: the object's offset, unlocked.
    read_gdi(&mut code, BITMAP, 0, 4);
    expect_ax(&mut code, 4, 4);
    expect(&mut code, READ + 2, 0, 5);
    // The object: a bitmap's magic, and its device BITMAP's handle.
    code.emit(&[0xA1, lo(READ), hi(READ)]); // mov ax,[READ]
    store_ax(&mut code, READ + 4);
    read_gdi(&mut code, READ + 4, 2, 2);
    expect(&mut code, READ, 0x4F4B, 6);
    read_gdi(&mut code, READ + 4, 0x0A, 2);
    expect_ax(&mut code, 2, 7);

    // The device BITMAP: what CreateBitmap made, and then LUNIFX's.
    push_word(&mut code, READ);
    code.call("KERNEL", GLOBAL_LOCK);
    code.emit(&[0x8E, 0xC2, 0x89, 0xC3]); // mov es,dx; mov bx,ax
    store_ax(&mut code, DEVICE);
    code.emit(&[0x89, 0x16, lo(DEVICE + 2), hi(DEVICE + 2)]); // mov [DEVICE+2],dx
    expect_field(&mut code, BM_WIDTH, 4, 8);
    expect_field(&mut code, BM_HEIGHT, 1, 9);
    expect_field(&mut code, BM_WIDTH_BYTES, 4, 10);
    expect_field(&mut code, 0x08, 0x0801, 11);
    for at in [0, 2] {
        code.emit(&[0x26, 0x8B, 0x47, BM_BITS + at as u8]); // mov ax,es:[bx+bmBits]
        store_ax(&mut code, ORIGINAL_BITS + at);
    }
    set_field(&mut code, BM_WIDTH, WIDTH);
    set_field(&mut code, BM_HEIGHT, HEIGHT);
    set_field(&mut code, BM_WIDTH_BYTES, WIDTH);
    set_field(&mut code, BM_BITS, PIXELS);
    code.emit(&[0x26, 0x8C, 0x5F, BM_BITS + 2]); // mov es:[bx+0Ch],ds
    code
}

/// BitBlt(target, 0, 0, 8, 2, dc, 0, 0, SRCCOPY), and the target's bits
/// must then be the pixels the device BITMAP points at: ends with
/// `fail`, or the next numbers for the pixels.
fn blit_shows_pixels(code: &mut Code, fail: u8) {
    push_word(code, TARGET_DC);
    code.push(0).push(0).push(WIDTH).push(HEIGHT);
    push_word(code, DC);
    code.push(0).push(0).push(0x00CC).push(0x0020);
    code.call("GDI", BIT_BLT);
    expect_ax(code, 1, fail);
    bits_are_pixels(code, TARGET, fail + 1);
}

/// GetBitmapBits(bitmap, 16, got), with the bitmap's handle at `bitmap`:
/// all 8 by 2 of its bits, which must be the pixels the device BITMAP
/// points at. Ends with `fail`, or the next numbers for the pixels.
fn bits_are_pixels(code: &mut Code, bitmap: u16, fail: u8) {
    push_word(code, bitmap);
    code.push(0).push(WIDTH * HEIGHT);
    push_data(code, GOT);
    code.call("GDI", GET_BITMAP_BITS);
    expect_ax(code, WIDTH * HEIGHT, fail);
    for i in 0..(WIDTH * HEIGHT / 2) {
        code.emit(&[0xA1, lo(GOT + 2 * i), hi(GOT + 2 * i)]) // mov ax,[GOT+i]
            .emit(&[0x3B, 0x06, lo(PIXELS + 2 * i), hi(PIXELS + 2 * i)]); // cmp ax,[PIXELS+i]
        or_fail(code, fail + 1 + i as u8);
    }
}

/// A program that does what LUNIFX.DLL does (`change_device_bitmap`) and
/// BitBlts the bitmap into one of 8 by 2, whose bits must then be the
/// pixels. Then it deletes the bitmap, whose handle table entry is then
/// a free handle of the local heap, its second word FFFFh, as on real
/// WfW 3.11 (the first is the next free handle there).
fn reads_gdis_heap() -> Code {
    let mut code = change_device_bitmap();
    blit_shows_pixels(&mut code, 12);

    // Deleted, the bitmap leaves GDI's heap.
    push_word(&mut code, DC);
    code.call("GDI", DELETE_DC);
    push_word(&mut code, BITMAP);
    code.call("GDI", DELETE_OBJECT);
    expect_ax(&mut code, 1, 30);
    read_gdi(&mut code, BITMAP, 0, 4);
    expect(&mut code, READ + 2, 0xFFFF, 31);
    code.emit(&[0xB0, 0x00]).exit_al();
    code
}

/// A program that changes the device BITMAP as LUNIFX.DLL does and then
/// does what real WfW 3.11 was seen to do with it (#2007). GetObject
/// gives the size the BITMAP now says, 8 by 2. A BitBlt from the
/// bitmap's DC copies the program's pixels. PatBlt BLACKNESS over the
/// first two pixels draws into them. The DC keeps the clip SelectObject
/// gave it, 4 by 1, so TextOut at (4, 0) and a BitBlt to (2, 1) draw
/// nothing. The next BitBlt from the bitmap copies the pixels with
/// PatBlt's change. GetBitmapBits then gives the bitmap's own 4 bytes,
/// those CreateBitmap made it with, and points bmBits back at them: from
/// then on PatBlt draws there, not into the program's pixels, and a
/// BitBlt from the bitmap copies them.
fn draws_into_the_changed_bitmap() -> Code {
    let mut code = change_device_bitmap();
    // GetObject(bitmap, 14, read): the size the BITMAP now says.
    push_word(&mut code, BITMAP);
    code.push(14);
    push_data(&mut code, READ);
    code.call("GDI", GET_OBJECT);
    expect_ax(&mut code, 14, 70);
    expect(&mut code, READ + 2, WIDTH, 71);
    expect(&mut code, READ + 4, HEIGHT, 72);
    blit_shows_pixels(&mut code, 12);
    set(&mut code, TEXT, u16::from(b'x'));

    // PatBlt(dc, 0, 0, 2, 1, BLACKNESS): the system palette's black, 0.
    push_word(&mut code, DC);
    code.push(0).push(0).push(2).push(1);
    code.push(0x0000).push(0x0042);
    code.call("GDI", PAT_BLT);
    expect_ax(&mut code, 1, 40);
    expect(&mut code, PIXELS, 0x0000, 41);

    // GetClipBox(dc, clip): SIMPLEREGION, the bitmap's size when
    // SelectObject put it in the DC.
    push_word(&mut code, DC);
    push_data(&mut code, CLIP);
    code.call("GDI", GET_CLIP_BOX);
    expect_ax(&mut code, 2, 46);
    expect(&mut code, CLIP, 0, 47);
    expect(&mut code, CLIP + 2, 0, 47);
    expect(&mut code, CLIP + 4, 4, 48);
    expect(&mut code, CLIP + 6, 1, 49);

    // TextOut(dc, 4, 0, "x", 1): outside the clip, so pixels 4 and 5
    // stay as they are.
    push_word(&mut code, DC);
    code.push(4).push(0);
    push_data(&mut code, TEXT);
    code.push(1).call("GDI", TEXT_OUT);
    expect_ax(&mut code, 1, 42);
    expect(&mut code, PIXELS + 4, 0x0605, 43);

    // BitBlt(dc, 2, 1, 2, 1, target, 0, 0, SRCCOPY): row 1 is outside
    // the clip too.
    push_word(&mut code, DC);
    code.push(2).push(1).push(2).push(1);
    push_word(&mut code, TARGET_DC);
    code.push(0).push(0).push(0x00CC).push(0x0020);
    code.call("GDI", BIT_BLT);
    expect_ax(&mut code, 1, 44);
    expect(&mut code, PIXELS + WIDTH + 2, 0x0C0B, 45);

    // What PatBlt drew shows in the next blit from the bitmap.
    blit_shows_pixels(&mut code, 50);

    // GetBitmapBits(bitmap, 16, got): the 4 bytes the bitmap was made
    // with, from its own bits.
    for i in 0..(WIDTH * HEIGHT / 2) {
        set(&mut code, GOT + 2 * i, 0xEEEE);
    }
    push_word(&mut code, BITMAP);
    code.push(0).push(WIDTH * HEIGHT);
    push_data(&mut code, GOT);
    code.call("GDI", GET_BITMAP_BITS);
    expect_ax(&mut code, 4, 60);
    expect(&mut code, GOT, 0x2211, 61);
    expect(&mut code, GOT + 2, 0x4433, 62);
    expect(&mut code, GOT + 4, 0xEEEE, 63);

    // The device BITMAP: bmBits where it pointed before the program
    // changed it, and the size the program gave it.
    code.emit(&[0xC4, 0x1E, lo(DEVICE), hi(DEVICE)]); // les bx,[DEVICE]
    expect_field_is(&mut code, BM_BITS, ORIGINAL_BITS, 64);
    expect_field_is(&mut code, BM_BITS + 2, ORIGINAL_BITS + 2, 65);
    expect_field(&mut code, BM_WIDTH, WIDTH, 66);
    expect_field(&mut code, BM_HEIGHT, HEIGHT, 67);
    expect_field(&mut code, BM_WIDTH_BYTES, WIDTH, 68);

    // PatBlt(dc, 0, 0, 1, 1, WHITENESS) now draws into the bitmap's own
    // bits, and the program's pixels stay as they are.
    push_word(&mut code, DC);
    code.push(0).push(0).push(1).push(1);
    code.push(0x00FF).push(0x0062);
    code.call("GDI", PAT_BLT);
    expect_ax(&mut code, 1, 80);
    expect(&mut code, PIXELS, 0x0000, 81);

    // BitBlt(target, 0, 0, 8, 2, dc, 0, 0, SRCCOPY) copies the bitmap's
    // own bits: white (FFh), then CreateBitmap's 22h, 33h, 44h.
    push_word(&mut code, TARGET_DC);
    code.push(0).push(0).push(WIDTH).push(HEIGHT);
    push_word(&mut code, DC);
    code.push(0).push(0).push(0x00CC).push(0x0020);
    code.call("GDI", BIT_BLT);
    expect_ax(&mut code, 1, 82);
    push_word(&mut code, TARGET);
    code.push(0).push(WIDTH * HEIGHT);
    push_data(&mut code, GOT);
    code.call("GDI", GET_BITMAP_BITS);
    expect_ax(&mut code, WIDTH * HEIGHT, 83);
    expect(&mut code, GOT, 0x22FF, 84);
    expect(&mut code, GOT + 2, 0x4433, 85);
    code.emit(&[0xB0, 0x00]).exit_al();
    code
}

/// A program that changes the device BITMAP as LUNIFX.DLL does and then
/// calls SetBitmapBits and GetDIBits on the bitmap, which on real WfW
/// 3.11 point bmBits back at the bitmap's own bits as GetBitmapBits does
/// (#2007). SetBitmapBits(bitmap, 16, A0h..AFh) takes the 4 bytes the
/// bitmap was made with into its own bits, and the program's pixels
/// stay as they are: a BitBlt from the bitmap copies A0h..A3h. The
/// program then points bmBits at its pixels again, and GetDIBits(bitmap,
/// 0, 2) of an 8 by 2 DIB gives the bitmap's own bits at the size the
/// BITMAP says: its second line (the DIB's rows go up) starts A0h..A3h.
fn bits_calls_point_bmbits_back() -> Code {
    let mut code = change_device_bitmap();
    for i in 0..(WIDTH * HEIGHT / 2) {
        set(&mut code, GOT + 2 * i, 0xA1A0 + 0x0202 * i);
    }
    push_word(&mut code, BITMAP);
    code.push(0).push(WIDTH * HEIGHT);
    push_data(&mut code, GOT);
    code.call("GDI", SET_BITMAP_BITS);
    expect_ax(&mut code, 4, 90);
    expect(&mut code, PIXELS, 0x0201, 91);
    code.emit(&[0xC4, 0x1E, lo(DEVICE), hi(DEVICE)]); // les bx,[DEVICE]
    expect_field_is(&mut code, BM_BITS, ORIGINAL_BITS, 92);
    expect_field_is(&mut code, BM_BITS + 2, ORIGINAL_BITS + 2, 92);
    expect_field(&mut code, BM_WIDTH, WIDTH, 93);
    expect_field(&mut code, BM_HEIGHT, HEIGHT, 93);

    // BitBlt(target, 0, 0, 8, 2, dc, 0, 0, SRCCOPY): the own bits.
    push_word(&mut code, TARGET_DC);
    code.push(0).push(0).push(WIDTH).push(HEIGHT);
    push_word(&mut code, DC);
    code.push(0).push(0).push(0x00CC).push(0x0020);
    code.call("GDI", BIT_BLT);
    expect_ax(&mut code, 1, 94);
    push_word(&mut code, TARGET);
    code.push(0).push(WIDTH * HEIGHT);
    push_data(&mut code, GOT);
    code.call("GDI", GET_BITMAP_BITS);
    expect_ax(&mut code, WIDTH * HEIGHT, 95);
    expect(&mut code, GOT, 0xA1A0, 96);
    expect(&mut code, GOT + 2, 0xA3A2, 96);

    // bmBits at the pixels again, then GetDIBits(target DC, bitmap, 0,
    // 2, got, info, DIB_RGB_COLORS) with an 8 by 2 header of 8 bits.
    code.emit(&[0xC4, 0x1E, lo(DEVICE), hi(DEVICE)]); // les bx,[DEVICE]
    set_field(&mut code, BM_BITS, PIXELS);
    code.emit(&[0x26, 0x8C, 0x5F, BM_BITS + 2]); // mov es:[bx+0Ch],ds
    for i in 0..(WIDTH * HEIGHT / 2) {
        set(&mut code, GOT + 2 * i, 0xEEEE);
    }
    for i in 0..20 {
        set(&mut code, INFO_HEADER + 2 * i, 0);
    }
    set(&mut code, INFO_HEADER, 40);
    set(&mut code, INFO_HEADER + 4, WIDTH);
    set(&mut code, INFO_HEADER + 8, HEIGHT);
    set(&mut code, INFO_HEADER + 12, 1);
    set(&mut code, INFO_HEADER + 14, 8);
    push_word(&mut code, TARGET_DC);
    push_word(&mut code, BITMAP);
    code.push(0).push(HEIGHT);
    push_data(&mut code, GOT);
    push_data(&mut code, INFO_HEADER);
    code.push(0).call("GDI", GET_DIBITS);
    expect_ax(&mut code, HEIGHT, 97);
    expect(&mut code, GOT + WIDTH, 0xA1A0, 98);
    expect(&mut code, GOT + WIDTH + 2, 0xA3A2, 98);
    code.emit(&[0xC4, 0x1E, lo(DEVICE), hi(DEVICE)]); // les bx,[DEVICE]
    expect_field_is(&mut code, BM_BITS, ORIGINAL_BITS, 99);
    expect_field_is(&mut code, BM_BITS + 2, ORIGINAL_BITS + 2, 99);
    code.emit(&[0xB0, 0x00]).exit_al();
    code
}


/// LoadModule("GDI", a parameter block), whose result goes to `at` and
/// must be a handle: ends with `fail` for an error.
fn load_gdi(code: &mut Code, at: u16, fail: u8) {
    set(code, TEXT, 0x4447); // "GD"
    set(code, TEXT + 2, 0x0049); // "I", 0
    // The block: no environment, an empty command tail, no show state.
    for word in 0..7 {
        set(code, INFO + 2 * word, 0);
    }
    set(code, INFO + 2, TEXT + 3);
    code.emit(&[0x8C, 0x1E, lo(INFO + 4), hi(INFO + 4)]); // mov [INFO+4],ds
    push_data(code, TEXT);
    push_data(code, INFO);
    code.call("KERNEL", LOAD_MODULE);
    store_ax(code, at);
    code.emit(&[0x3D, 0x20, 0x00, 0x77, 0x06]) // cmp ax,20h; ja over the exit
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// KERNEL takes the handle in FIRST for GDI's module: the usage it gives
/// is that of GDI's handle, and FreeLibrary brings it down by one.
fn knows_the_segment_as_gdi(code: &mut Code) {
    push_data(code, TEXT);
    code.call("KERNEL", GET_MODULE_HANDLE);
    store_ax(code, READ);
    push_word(code, READ);
    code.call("KERNEL", GET_MODULE_USAGE);
    store_ax(code, OFFSET);
    push_word(code, FIRST);
    code.call("KERNEL", GET_MODULE_USAGE);
    code.emit(&[0x3B, 0x06, lo(OFFSET), hi(OFFSET)]); // cmp ax,[OFFSET]
    or_fail(code, 8);
    push_word(code, FIRST);
    code.call("KERNEL", FREE_LIBRARY);
    push_word(code, READ);
    code.call("KERNEL", GET_MODULE_USAGE);
    code.emit(&[0x40]); // inc ax
    code.emit(&[0x3B, 0x06, lo(OFFSET), hi(OFFSET)]); // cmp ax,[OFFSET]
    or_fail(code, 9);
}

/// What Hell Cab's PACOPLAY.DLL does to draw its animations: it gets
/// GDI's data segment from LoadModule (or here from LoadLibrary, with
/// `library`), and there the handle table entry of its bitmap, the
/// bitmap's object, its device BITMAP and bmBits, and reads and writes the
/// pixels through that.
fn draws_through_gdis_segment(library: bool) -> Code {
    let mut code = Code::new();
    code.call("KERNEL", INIT_TASK);
    set(&mut code, OWN, 0x2211);
    set(&mut code, OWN + 2, 0x4433);
    bitmap_in_dc(&mut code, 4, 1, OWN, BITMAP, DC);
    if library {
        set(&mut code, TEXT, 0x4447); // "GD"
        set(&mut code, TEXT + 2, 0x0049); // "I", 0
        push_data(&mut code, TEXT);
        code.call("KERNEL", LOAD_LIBRARY);
        store_ax(&mut code, FIRST);
    } else {
        load_gdi(&mut code, FIRST, 1);
    }
    push_word(&mut code, FIRST);
    code.call("KERNEL", GLOBAL_LOCK);
    code.emit(&[0x8E, 0xC2]) // mov es,dx
        .emit(&[0x8B, 0x1E, lo(BITMAP), hi(BITMAP)]) // mov bx,[BITMAP]
        .emit(&[0x26, 0x8B, 0x1F]); // mov bx,es:[bx]
    expect_field(&mut code, 2, 0x4F4B, 2);
    code.emit(&[0x06, 0x53]); // push es; push bx
    knows_the_segment_as_gdi(&mut code);
    code.emit(&[0x5B, 0x07]); // pop bx; pop es
    code.emit(&[0x26, 0xFF, 0x77, 0x0A]) // push word es:[bx+0Ah]
        .call("KERNEL", GLOBAL_LOCK);
    code.emit(&[0x8E, 0xC2, 0x89, 0xC3]); // mov es,dx; mov bx,ax
    expect_field(&mut code, BM_WIDTH, 4, 3);
    code.emit(&[0x26, 0xC4, 0x5F, BM_BITS]); // les bx,es:[bx+bmBits]
    expect_field(&mut code, 0, 0x2211, 4);
    set_field(&mut code, 0, 0x6655);
    push_word(&mut code, BITMAP);
    code.push(0).push(4);
    push_data(&mut code, GOT);
    code.call("GDI", GET_BITMAP_BITS);
    expect_ax(&mut code, 4, 5);
    expect(&mut code, GOT, 0x6655, 6);
    expect(&mut code, GOT + 2, 0x4433, 7);
    code.emit(&[0xB0, 0x00]).exit_al();
    code
}

/// A program that finds that LoadModule of GDI, which is loaded, gives
/// what LoadLibrary gives and counts one user more.
fn loads_gdi_twice() -> Code {
    let mut code = Code::new();
    code.call("KERNEL", INIT_TASK);
    load_gdi(&mut code, FIRST, 1);
    push_data(&mut code, TEXT);
    code.call("KERNEL", GET_MODULE_HANDLE);
    store_ax(&mut code, DC);
    push_word(&mut code, DC);
    code.call("KERNEL", GET_MODULE_USAGE);
    code.emit(&[0x40]); // inc ax
    store_ax(&mut code, READ);
    load_gdi(&mut code, TARGET, 2);
    push_word(&mut code, DC);
    code.call("KERNEL", GET_MODULE_USAGE);
    code.emit(&[0x3B, 0x06, lo(READ), hi(READ)]); // cmp ax,[READ]
    or_fail(&mut code, 3);
    push_data(&mut code, TEXT);
    code.call("KERNEL", LOAD_LIBRARY);
    code.emit(&[0x3B, 0x06, lo(FIRST), hi(FIRST)]); // cmp ax,[FIRST]
    or_fail(&mut code, 4);
    // A bitmap keeps GDI imported.
    bitmap_in_dc(&mut code, 4, 1, 0, BITMAP, TARGET_DC);
    code.emit(&[0xB0, 0x00]).exit_al();
    code
}

/// A program finds its bitmaps in GDI's data segment, on Windows 98 SE as
/// on Windows 3.1, whether LoadModule or LoadLibrary gave the segment's
/// handle (fixtures/probe-win16-gdi-bitmap). Hell Cab draws its films that
/// way.
#[test]
fn a_program_draws_into_a_bitmap_through_gdis_segment() {
    for (test, library) in [("gdi_segment_module", false), ("gdi_segment_library", true)] {
        let file = program(&draws_through_gdis_segment(library), CODE);
        let (code, log) = run_with(test, file, |cpu, _| {
            cpu.bus.win32.depth = DesktopDepth::Palette;
        });
        assert_eq!(code, 0, "{test}: {log}");
    }
}

/// A program that has GDI's data segment and makes 3000 bitmaps, more than
/// it has room for: ends with 2 if one can't be made.
fn fills_gdis_segment() -> Code {
    let mut code = Code::new();
    code.call("KERNEL", INIT_TASK);
    load_gdi(&mut code, FIRST, 1);
    code.emit(&[0xBE, lo(3000), hi(3000)]); // mov si,3000
    let next = code.here();
    code.push(8).push(8).push(1).push(1).push(0).push(0);
    code.call("GDI", CREATE_BITMAP);
    code.emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the exit
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0x4E]); // dec si
    let back = next.wrapping_sub(code.here() + 2);
    code.emit(&[0x75, back as u8]); // jnz next
    code.emit(&[0xB0, 0x00]).exit_al();
    code
}

/// A bitmap that GDI's data segment has no room for is made all the same:
/// a program that has looked at the segment can make as many as another.
#[test]
fn a_full_gdi_segment_doesnt_stop_a_program_making_bitmaps() {
    let (code, log) = run("gdi_segment_full", program(&fills_gdis_segment(), CODE));
    assert_eq!(code, 0, "{log}");
}

/// LoadModule with a parameter block of a library that is loaded already
/// gives its instance and counts one user more, as on Windows 98 SE and
/// Windows for Workgroups 3.11 (#1987).
#[test]
fn load_module_of_a_loaded_library_gives_its_instance() {
    let (code, log) = run("load_module_gdi", program(&loads_gdi_twice(), CODE));
    assert_eq!(code, 0, "{log}");
}

/// With Windows 3.1's shims (`windows_shims=win31`), the program finds its
/// bitmap in GDI's heap, and BitBlt draws what the device BITMAP it
/// changed says, as on Windows 3.1. The desktop has 256 colours, as
/// Lunicus is run with: a memory DC takes a bitmap of 8 bits a pixel
/// only on a display of that depth.
#[test]
fn a_program_with_the_shim_reads_and_changes_gdis_heap() {
    let (code, log) = run_with(
        "gdi_heap_shim",
        program(&reads_gdis_heap(), CODE),
        |cpu, _| {
            cpu.bus.win32.shims = shims::win31::WIN31;
            cpu.bus.win32.depth = DesktopDepth::Palette;
        },
    );
    assert_eq!(code, 0, "{log}");
}

/// GDI's drawing into a bitmap whose device BITMAP the program changed
/// goes where its bmBits points, as Windows 3.1's display driver drew
/// there: the program sees it in its pixels, and the next BitBlt from the
/// bitmap copies it (#1900). The DC keeps its clip, and GetBitmapBits
/// points bmBits back at the bitmap's own bits, as on real WfW 3.11.
#[test]
fn gdi_draws_into_the_pixels_a_changed_device_bitmap_points_at() {
    let (code, log) = run_with(
        "gdi_heap_draws",
        program(&draws_into_the_changed_bitmap(), CODE),
        |cpu, _| {
            cpu.bus.win32.shims = shims::win31::WIN31;
            cpu.bus.win32.depth = DesktopDepth::Palette;
        },
    );
    assert_eq!(code, 0, "{log}");
}

/// SetBitmapBits and GetDIBits on a bitmap whose device BITMAP the
/// program changed go to the bitmap's own bits and point bmBits back at
/// them, as on real WfW 3.11.
#[test]
fn bits_calls_on_a_changed_device_bitmap_use_its_own_bits() {
    let (code, log) = run_with(
        "gdi_heap_bits",
        program(&bits_calls_point_bmbits_back(), CODE),
        |cpu, _| {
            cpu.bus.win32.shims = shims::win31::WIN31;
            cpu.bus.win32.depth = DesktopDepth::Palette;
        },
    );
    assert_eq!(code, 0, "{log}");
}

/// A Win32 program that makes a DIB section and a bitmap, waits for
/// input until a timer of half a second, and ends.
fn win32_bitmaps() -> Vec<u8> {
    let mut b = pe::Builder::exe(0x40_0000);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let base = b.image_base();
    // The section's BITMAPINFO of one color, 16 by 4 at 8 bits, where its
    // bits' address goes, and a MSG.
    let mut info = Vec::new();
    for v in [40u32, 16, 4, 1 | 8 << 16, 0, 0, 0, 0, 1, 0, 0, 0] {
        info.extend_from_slice(&v.to_le_bytes());
    }
    info.extend_from_slice(&[0; 28]);
    let data = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let info = base + b.section(".data", &info, data);
    let iat = b.imports(&[
        (
            "GDI32.dll",
            &[
                pe::Imp::Name("CreateDIBSection"),
                pe::Imp::Name("CreateBitmap"),
            ],
        ),
        (
            "USER32.dll",
            &[pe::Imp::Name("SetTimer"), pe::Imp::Name("GetMessageA")],
        ),
    ]);
    let mut text = Vec::new();
    let push = |text: &mut Vec<u8>, v: u32| {
        text.push(0x68);
        text.extend_from_slice(&v.to_le_bytes());
    };
    let calls: [(u32, &[u32]); 4] = [
        (iat[0][0], &[0, info, 0, info + 44, 0, 0]),
        (iat[0][1], &[4, 1, 1, 1, 0]),
        (iat[1][0], &[0, 0, 500, 0]),
        (iat[1][1], &[info + 48, 0, 0, 0]),
    ];
    for (function, args) in calls {
        args.iter().rev().for_each(|&v| push(&mut text, v));
        text.extend_from_slice(&[0xFF, 0x15]); // call [function]
        text.extend_from_slice(&function.to_le_bytes());
    }
    text.extend_from_slice(&[0x31, 0xC0, 0xC3]); // xor eax,eax; ret
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let rva = b.section(".text", &text, flags);
    b.entry(rva);
    b.build()
}

/// A 32-bit program's bitmap and DIB section are in GDI's data segment as
/// objects without a block, as on Windows 98 SE
/// (fixtures/probe-win16-gdi-bitmap). With one, their bits would be read
/// from the wrong process's memory, and go with the last 16-bit program.
#[test]
fn a_32_bit_programs_bitmaps_have_no_block_in_gdis_segment() {
    let mut code = Code::new();
    code.call("KERNEL", INIT_TASK);
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    load_gdi(&mut code, FIRST, 1);
    push_word(&mut code, FIRST);
    code.call("KERNEL", GLOBAL_LOCK);
    code.emit(&[
        0x8E, 0xC2, // mov es,dx
        0x31, 0xC9, // xor cx,cx
        0xBB, 0x80, 0x00, // mov bx,80h
        0x26, 0x8B, 0x37, // handle: mov si,es:[bx]
        0x09, 0xF6, // or si,si
        0x74, 0x16, // jz next
        0x26, 0x81, 0x7C, 0x02, 0x4B, 0x4F, // cmp word es:[si+2],"KO"
        0x75, 0x0E, // jne next
        0x41, // inc cx
        0x26, 0x83, 0x7C, 0x0A, 0x00, // cmp word es:[si+0Ah],0
        0x74, 0x06, // je next
        0xB0, 0x03, 0xB4, 0x4C, 0xCD, 0x21, // end with 3
        0x83, 0xC3, 0x04, // next: add bx,4
        0x81, 0xFB, 0x00, 0x10, // cmp bx,1000h
        0x72, 0xDA, // jb handle
        0x83, 0xF9, 0x02, // cmp cx,2
    ]);
    or_fail(&mut code, 2);
    // A bitmap keeps GDI imported.
    bitmap_in_dc(&mut code, 4, 1, 0, BITMAP, DC);
    code.emit(&[0xB0, 0x00]).exit_al();
    let path = code.here();
    code.emit(b"C:\\WIN32.EXE\0");
    code.patch(path_at, path);
    let (code, log) = run_with("gdi_segment_win32", program(&code, CODE), |_, base| {
        std::fs::write(base.join("WIN32.EXE"), win32_bitmaps()).unwrap();
    });
    assert_eq!(code, 0, "{log}");
}

/// SystemHeapInfo gives GDI's data segment without the shim too, as on
/// Windows 98 SE (fixtures/probe-win16-gdi-bitmap), and the program finds
/// and changes its bitmap there as on real WfW 3.11 (#2007).
#[test]
fn a_program_without_the_shim_finds_the_same_gdi_heap() {
    let (code, log) = run_with(
        "gdi_heap_none",
        program(&reads_gdis_heap(), CODE),
        |cpu, _| cpu.bus.win32.depth = DesktopDepth::Palette,
    );
    assert_eq!(code, 0, "{log}");
}
