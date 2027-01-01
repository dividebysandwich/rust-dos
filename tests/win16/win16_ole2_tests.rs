//! The built-in Windows' 16-bit OLE 2 modules (COMPOBJ, OLE2, OLE2DISP,
//! OLE2NLS and STORAGE) as a Windows 3.1 program sees them: a program
//! made with Visual Basic 4's 16-bit edition imports all five through
//! VB40016.DLL. The programs are made byte by byte (tests/common/win16)
//! and end with the number of the first check that failed, 0 when all
//! held.

use crate::win16;

use iced_x86::code_asm::*;
use rust_dos_ne as ne;
use win16::{CODE, Code, program, run};

/// The ordinals the program imports.
const OLE_INITIALIZE: u16 = 2; // OLE2
const OLE_UNINITIALIZE: u16 = 3;
const CO_GET_MALLOC: u16 = 4; // COMPOBJ
const STRING_FROM_CLSID: u16 = 19; // COMPOBJ
const GET_SCODE: u16 = 26;
const CO_REGISTER_MESSAGE_FILTER: u16 = 27;
const IID_IUNKNOWN: u16 = 38; // COMPOBJ's variable _IID_IUnknown
const SYS_ALLOC_STRING_LEN: u16 = 4; // OLE2DISP
const SYS_STRING_LEN: u16 = 7;
const VARIANT_CHANGE_TYPE: u16 = 12;
const VAR_I4_FROM_STR: u16 = 56;
const VAR_BSTR_FROM_R8: u16 = 94;
const STG_CREATE_DOCFILE: u16 = 1; // STORAGE
const GET_USER_DEFAULT_LCID: u16 = 1; // OLE2NLS

/// IMalloc's methods, by their place in the vtable.
const ALLOC: u8 = 3;
const GET_SIZE: u8 = 6;

/// Where the program keeps things in its data segment.
const MALLOC: u16 = 0x10;
const BLOCK: u16 = 0x14;
const BSTR: u16 = 0x18;
const OUT: u16 = 0x1C;
const TEXT: u16 = 0x20;
const SOURCE: u16 = 0x40;
const DEST: u16 = 0x50;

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

/// mov [at],ax; mov [at+2],dx.
fn store_dx_ax(code: &mut Code, at: u16) {
    code.emit(&[0xA3, lo(at), hi(at)]);
    let at = at + 2;
    code.emit(&[0x89, 0x16, lo(at), hi(at)]);
}

/// push word [at].
fn push_word(code: &mut Code, at: u16) {
    code.emit(&[0xFF, 0x36, lo(at), hi(at)]);
}

/// push ds; push `at`: a far pointer to the data segment's `at`.
fn push_ds(code: &mut Code, at: u16) {
    code.emit(&[0x1E]).push(at);
}

/// End with `fail` unless the last comparison found them equal.
fn or_fail(code: &mut Code, fail: u8) {
    code.emit(&[0x74, 0x06]) // je over the exit
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// End with `fail` unless DX:AX is `value`.
fn expect_dx_ax(code: &mut Code, value: u32, fail: u8) {
    let (l, h) = (value as u16, (value >> 16) as u16);
    code.emit(&[0x3D, lo(l), hi(l)]);
    or_fail(code, fail);
    code.emit(&[0x81, 0xFA, lo(h), hi(h)]);
    or_fail(code, fail);
}

/// End with `fail` unless the word at `at` is `value`.
fn expect(code: &mut Code, at: u16, value: u16, fail: u8) {
    code.emit(&[0x81, 0x3E, lo(at), hi(at), lo(value), hi(value)]);
    or_fail(code, fail);
}

/// End with `fail` unless the byte at ES:[BX+`disp`] is `value`.
fn expect_es_bx(code: &mut Code, disp: i8, value: u8, fail: u8) {
    code.emit(&[0x26, 0x80, 0x7F, disp as u8, value]);
    or_fail(code, fail);
}

/// les bx,[at].
fn les_bx(code: &mut Code, at: u16) {
    code.emit(&[0xC4, 0x1E, lo(at), hi(at)]);
}

/// Call the method `method` of the task allocator (at MALLOC) with the
/// words `args` (pushed in this order, before the object's pointer), as
/// C calls it, and take them off again.
fn call_malloc(code: &mut Code, method: u8, push_args: impl Fn(&mut Code), words: u8) {
    push_args(code);
    les_bx(code, MALLOC);
    code.emit(&[0x06, 0x53]) // push es; push bx
        .emit(&[0x26, 0xC4, 0x1F]) // les bx,es:[bx]
        .emit(&[0x26, 0xFF, 0x5F, 4 * method]) // call far es:[bx+4*method]
        .emit(&[0x83, 0xC4, 2 * (words + 2)]); // add sp,...
}

/// Copy `text` and a NUL to the data segment's `at`.
fn put_text(code: &mut Code, at: u16, text: &[u8]) {
    let mut bytes = text.to_vec();
    bytes.push(0);
    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }
    for (i, pair) in bytes.chunks(2).enumerate() {
        set(
            code,
            at + 2 * i as u16,
            u16::from_le_bytes([pair[0], pair[1]]),
        );
    }
}

/// Windows 98 SE's OLE2 reports the task's COM history when there is
/// no OLE clipboard object (data/ole-clipboard/windows98se-86box.txt).
#[test]
fn ole_flush_clipboard_checks_com_initialization_history() {
    const OLE_FLUSH_CLIPBOARD: u16 = 76;
    const CO_INITIALIZE: u16 = 2;
    const CO_UNINITIALIZE: u16 = 3;
    const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
    const OLE16_E_FAIL: u32 = 0x8000_0008;
    let mut code = Code::new();
    code.call("OLE2", OLE_FLUSH_CLIPBOARD);
    expect_dx_ax(&mut code, CO_E_NOTINITIALIZED, 1);
    code.push(0).push(0).call("COMPOBJ", CO_INITIALIZE);
    expect_dx_ax(&mut code, 0, 2);
    code.call("OLE2", OLE_FLUSH_CLIPBOARD);
    expect_dx_ax(&mut code, OLE16_E_FAIL, 3);
    code.call("COMPOBJ", CO_UNINITIALIZE);
    code.call("OLE2", OLE_FLUSH_CLIPBOARD);
    expect_dx_ax(&mut code, OLE16_E_FAIL, 4);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_flush_clipboard_history", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// The test pushes any arguments first, in reverse order, then
/// the object's far pointer. Its methods are far cdecl calls.
fn clipboard_method(code: &mut Code, object: u16, index: u8, words: u8) {
    push_word(code, object + 2);
    push_word(code, object);
    les_bx(code, object);
    code.emit(&[0x26, 0xC4, 0x1F]) // les bx, es:[bx]
        .emit(&[0x26, 0xFF, 0x5F, 4 * index])
        .emit(&[0x83, 0xC4, 2 * (words + 2)]);
}

/// Windows 98 SE leaves the output untouched before COM starts.
/// An initialized task gets an empty IDataObject and an enumerator.
#[test]
fn ole_get_clipboard_provides_an_empty_data_object() {
    const OLE_GET_CLIPBOARD: u16 = 50;
    const FORMAT: u16 = 0x80;
    const MEDIUM: u16 = 0x98;
    const ENUMERATOR: u16 = 0xA8;
    const FETCHED: u16 = 0xB0;
    const CLONE: u16 = 0xB8;
    const CANONICAL: u16 = 0xC0;
    const TARGET: u16 = 0xD4;

    let mut code = Code::new();
    set(&mut code, OUT, 0x1111);
    set(&mut code, OUT + 2, 0x2222);
    push_ds(&mut code, OUT);
    code.call("OLE2", OLE_GET_CLIPBOARD);
    expect_dx_ax(&mut code, 0x8004_01F0, 1);
    expect(&mut code, OUT, 0x1111, 2);
    expect(&mut code, OUT + 2, 0x2222, 2);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 3);
    push_ds(&mut code, OUT);
    code.call("OLE2", OLE_GET_CLIPBOARD);
    expect_dx_ax(&mut code, 0, 4);

    for (i, word) in [1, 0, 0, 1, 0, 0xFFFF, 0xFFFF, 1, 0].into_iter().enumerate() {
        set(&mut code, FORMAT + 2 * i as u16, word);
    }
    push_ds(&mut code, FORMAT);
    clipboard_method(&mut code, OUT, 5, 2); // QueryGetData(CF_TEXT)
    expect_dx_ax(&mut code, 0x8004_006A, 5);
    for word in 0..6 {
        set(&mut code, MEDIUM + 2 * word, 0x1111);
    }
    push_ds(&mut code, MEDIUM);
    push_ds(&mut code, FORMAT);
    clipboard_method(&mut code, OUT, 3, 4); // GetData(CF_TEXT)
    expect_dx_ax(&mut code, 0x8004_0064, 6);
    for word in 0..6 {
        expect(&mut code, MEDIUM + 2 * word, 0, 7);
    }
    set(&mut code, MEDIUM, 1); // TYMED_HGLOBAL with a null handle
    push_ds(&mut code, MEDIUM);
    push_ds(&mut code, FORMAT);
    clipboard_method(&mut code, OUT, 4, 4); // GetDataHere(CF_TEXT)
    expect_dx_ax(&mut code, 0x8004_006A, 17);
    set(&mut code, MEDIUM, 0); // TYMED_NULL
    push_ds(&mut code, MEDIUM);
    push_ds(&mut code, FORMAT);
    clipboard_method(&mut code, OUT, 4, 4);
    expect_dx_ax(&mut code, 0x8004_0064, 18);

    for (word, value) in [12, 0, 0, 0, 0, 0].into_iter().enumerate() {
        set(&mut code, TARGET + 2 * word as u16, value);
    }
    set(&mut code, FORMAT + 2, TARGET);
    code.emit(&[0x8C, 0x1E, lo(FORMAT + 4), hi(FORMAT + 4)]); // mov [ptd+2],ds
    set(&mut code, FORMAT + 6, 4); // DVASPECT_ICON
    set(&mut code, FORMAT + 10, 14);
    set(&mut code, FORMAT + 12, 0);
    set(&mut code, FORMAT + 14, 2); // TYMED_FILE
    push_ds(&mut code, CANONICAL);
    push_ds(&mut code, FORMAT);
    clipboard_method(&mut code, OUT, 6, 4); // GetCanonicalFormatEtc
    expect_dx_ax(&mut code, 0, 8);
    expect(&mut code, CANONICAL, 1, 9);
    expect(&mut code, CANONICAL + 2, 0, 9);
    expect(&mut code, CANONICAL + 4, 0, 9);
    expect(&mut code, CANONICAL + 6, 1, 9);
    expect(&mut code, CANONICAL + 10, 0xFFFF, 9);
    expect(&mut code, CANONICAL + 12, 0xFFFF, 9);
    expect(&mut code, CANONICAL + 14, 2, 9);

    push_ds(&mut code, ENUMERATOR);
    code.push(0).push(1); // DATADIR_GET
    clipboard_method(&mut code, OUT, 8, 4);
    expect_dx_ax(&mut code, 0, 10);
    set(&mut code, FORMAT, 0x1111);
    set(&mut code, FETCHED, 99);
    push_ds(&mut code, FETCHED);
    push_ds(&mut code, FORMAT);
    code.push(0).push(1);
    clipboard_method(&mut code, ENUMERATOR, 3, 6); // Next(1, &format, &fetched)
    expect_dx_ax(&mut code, 1, 11);
    expect(&mut code, FETCHED, 0, 12);
    expect(&mut code, FORMAT, 0x1111, 13);
    push_ds(&mut code, CLONE);
    clipboard_method(&mut code, ENUMERATOR, 6, 2);
    expect_dx_ax(&mut code, 0x8000_0002, 14);
    clipboard_method(&mut code, ENUMERATOR, 2, 0);
    expect_dx_ax(&mut code, 0, 15);
    clipboard_method(&mut code, OUT, 2, 0);
    expect_dx_ax(&mut code, 0, 16);
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_empty_clipboard_object", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// A Win16-owned plain text block stays on the clipboard across
/// OleFlushClipboard and is copied by the native IDataObject path.
#[test]
fn ole_clipboard_reads_win16_text_and_empty_releases_the_original() {
    const GLOBAL_ALLOC: u16 = 15;
    const GLOBAL_LOCK: u16 = 18;
    const GLOBAL_UNLOCK: u16 = 19;
    const GLOBAL_SIZE: u16 = 20;
    const OPEN_CLIPBOARD: u16 = 137;
    const CLOSE_CLIPBOARD: u16 = 138;
    const EMPTY_CLIPBOARD: u16 = 139;
    const SET_CLIPBOARD_DATA: u16 = 141;
    const GET_CLIPBOARD_DATA: u16 = 142;
    const OLE_GET_CLIPBOARD: u16 = 50;
    const OLE_FLUSH_CLIPBOARD: u16 = 76;
    const HGLOBAL: u16 = 0x70;
    const OWNER: u16 = 0x74;
    const FORMAT: u16 = 0x80;
    const MEDIUM: u16 = 0x98;

    let mut guest = crate::task_program::Program::default();
    guest.create_window(b"Clipboard owner\0");
    let code = &mut guest.code;
    store_dx_ax(code, OWNER);
    code.push(2).push(0).push(4).call("KERNEL", GLOBAL_ALLOC);
    store_dx_ax(code, HGLOBAL);
    push_word(code, HGLOBAL);
    code.call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x8E, 0xC2, 0x8B, 0xD8]) // mov es,dx; mov bx,ax
        .emit(&[0x26, 0xC7, 0x07, b'A', b'B'])
        .emit(&[0x26, 0xC7, 0x47, 2, b'C', 0]);
    push_word(code, HGLOBAL);
    code.call("KERNEL", GLOBAL_UNLOCK);
    push_word(code, OWNER);
    code.call("USER", OPEN_CLIPBOARD);
    store_dx_ax(code, BLOCK);
    expect(code, BLOCK, 1, 1);
    code.call("USER", EMPTY_CLIPBOARD);
    code.push(1);
    push_word(code, HGLOBAL);
    code.call("USER", SET_CLIPBOARD_DATA);
    store_dx_ax(code, BLOCK);
    expect_same(code, BLOCK, HGLOBAL, 2);
    code.push(1).call("USER", GET_CLIPBOARD_DATA);
    store_dx_ax(code, BLOCK);
    expect_same(code, BLOCK, HGLOBAL, 3);
    code.call("USER", CLOSE_CLIPBOARD);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    code.call("OLE2", OLE_FLUSH_CLIPBOARD);
    expect_dx_ax(code, 0x8000_0008, 4);
    push_ds(code, OUT);
    code.call("OLE2", OLE_GET_CLIPBOARD);
    expect_dx_ax(code, 0, 5);
    for (i, word) in [1, 0, 0, 1, 0, 0xFFFF, 0xFFFF, 1, 0].into_iter().enumerate() {
        set(code, FORMAT + 2 * i as u16, word);
    }
    push_ds(code, FORMAT);
    clipboard_method(code, OUT, 5, 2); // QueryGetData(CF_TEXT)
    expect_dx_ax(code, 0, 6);
    push_ds(code, MEDIUM);
    push_ds(code, FORMAT);
    clipboard_method(code, OUT, 3, 4); // GetData(CF_TEXT)
    expect_dx_ax(code, 0, 7);
    expect(code, MEDIUM, 1, 8);
    push_word(code, MEDIUM + 4);
    code.call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x8E, 0xC2, 0x8B, 0xD8]);
    for (i, byte) in b"ABC\0".iter().copied().enumerate() {
        expect_es_bx(code, i as i8, byte, 9);
    }
    push_word(code, OWNER);
    code.call("USER", OPEN_CLIPBOARD);
    code.push(16).call("USER", GET_CLIPBOARD_DATA); // CF_LOCALE
    store_dx_ax(code, BLOCK);
    push_word(code, BLOCK);
    code.call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x8E, 0xC2, 0x8B, 0xD8]);
    for (i, byte) in [9, 4, 9, 4].into_iter().enumerate() {
        expect_es_bx(code, i as i8, byte, 17);
    }
    push_word(code, BLOCK);
    code.call("KERNEL", GLOBAL_UNLOCK);
    set(code, BLOCK, 0x1111);
    set(code, BLOCK + 2, 0x2222);
    push_ds(code, BLOCK);
    code.call("OLE2", OLE_GET_CLIPBOARD);
    expect_dx_ax(code, 0x8004_01D0, 12);
    expect(code, BLOCK, 0, 13);
    expect(code, BLOCK + 2, 0, 14);
    push_ds(code, FORMAT);
    clipboard_method(code, OUT, 5, 2); // QueryGetData(CF_TEXT)
    expect_dx_ax(code, 0, 15);
    push_ds(code, MEDIUM);
    push_ds(code, FORMAT);
    clipboard_method(code, OUT, 3, 4); // GetData(CF_TEXT)
    expect_dx_ax(code, 0x8004_01D0, 16);
    clipboard_method(code, OUT, 2, 0);
    expect_dx_ax(code, 0, 10);

    code.call("USER", EMPTY_CLIPBOARD);
    code.call("USER", CLOSE_CLIPBOARD);
    push_word(code, HGLOBAL);
    code.call("KERNEL", GLOBAL_SIZE);
    expect_dx_ax(code, 0, 11);
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_clipboard_win16_text", guest.build(None));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// The Win98 SE file moniker's class, kind, equality and persistence
/// queries for case variants and leading dot components.
#[test]
fn file_monikers_normalize_and_compare_paths_as_windows_98_se() {
    const CREATE_FILE_MONIKER: u16 = 28;
    const SECOND: u16 = 0x5C;
    const SECOND_NAME: u16 = 0x64;
    const VALUE: u16 = 0x80;
    const STREAM: u16 = 0x90;

    let mut code = Code::new();
    put_text(&mut code, TEXT, b"BLOCKS.BRK");
    put_text(&mut code, SECOND_NAME, br".\.\Blocks.Brk");

    let create = |code: &mut Code, path, output| {
        push_ds(code, path);
        push_ds(code, output);
        code.call("OLE2", CREATE_FILE_MONIKER);
    };
    create(&mut code, TEXT, OUT);
    expect_dx_ax(&mut code, 0x8004_01F0, 1);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 2);
    create(&mut code, TEXT, OUT);
    expect_dx_ax(&mut code, 0, 3);
    create(&mut code, SECOND_NAME, SECOND);
    expect_dx_ax(&mut code, 0, 4);

    call_object(&mut code, OUT, 3, |code| push_ds(code, VALUE), 2);
    expect_dx_ax(&mut code, 0, 5);
    expect(&mut code, VALUE, 0x0303, 6);
    call_object(&mut code, OUT, 22, |code| push_ds(code, VALUE), 2);
    expect_dx_ax(&mut code, 0, 7);
    expect(&mut code, VALUE, 2, 8);
    expect(&mut code, VALUE + 2, 0, 8);

    call_object(
        &mut code,
        OUT,
        13,
        |code| {
            push_word(code, SECOND + 2);
            push_word(code, SECOND);
        },
        2,
    );
    expect_dx_ax(&mut code, 0, 9);
    call_object(&mut code, SECOND, 14, |code| push_ds(code, VALUE), 2);
    expect_dx_ax(&mut code, 0, 10);
    expect(&mut code, VALUE, 0x21FF, 11);
    expect(&mut code, VALUE + 2, 0x000F, 11);
    call_object(&mut code, SECOND, 7, |code| push_ds(code, VALUE), 2);
    expect_dx_ax(&mut code, 0, 12);
    expect(&mut code, VALUE, 0x0060, 13);
    call_object(&mut code, OUT, 4, |_| {}, 0);
    expect_dx_ax(&mut code, 1, 14);
    call_object(
        &mut code,
        OUT,
        20,
        |code| {
            push_ds(code, VALUE);
            code.push(0).push(0).push(0).push(0);
        },
        6,
    );
    expect_dx_ax(&mut code, 0x8000_0003, 15);

    // Reproduce a file moniker whose guest vtable predates Save: the
    // Save slot at +24 used the same far thunk as Load at +20.
    les_bx(&mut code, OUT);
    code.emit(&[0x26, 0xC4, 0x1F]) // les bx,es:[bx]
        .emit(&[0x26, 0x8B, 0x47, 20, 0x26, 0x89, 0x47, 24])
        .emit(&[0x26, 0x8B, 0x47, 22, 0x26, 0x89, 0x47, 26]);
    code.push(0).push(1);
    push_ds(&mut code, STREAM);
    code.call("OLE2", 84); // CreateStreamOnHGlobal
    expect_dx_ax(&mut code, 0, 18);
    push_word(&mut code, OUT + 2);
    push_word(&mut code, OUT);
    push_word(&mut code, STREAM + 2);
    push_word(&mut code, STREAM);
    code.call("OLE2", 24); // OleSaveToStream
    expect_dx_ax(&mut code, 0, 19);
    // IStream::Seek(0, STREAM_SEEK_SET, NULL).
    call_object(
        &mut code,
        STREAM,
        5,
        |c| {
            c.push(0).push(0).push(0).push(0).push(0).push(0).push(0).push(0);
        },
        8,
    );
    expect_dx_ax(&mut code, 0, 20);
    push_word(&mut code, STREAM + 2);
    push_word(&mut code, STREAM);
    push_ds(&mut code, VALUE);
    code.call("OLE2", 20); // ReadClassStm
    expect_dx_ax(&mut code, 0, 21);
    expect(&mut code, VALUE, 0x0303, 22);
    call_object(&mut code, STREAM, 2, |_| {}, 0);

    call_object(&mut code, SECOND, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 16);
    call_object(&mut code, OUT, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 17);
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_file_moniker", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// The Win16 running table keeps distinct cookies for equivalent file
/// monikers, returns registered objects and stops reporting the file
/// after the final revocation.
#[test]
fn win16_running_table_registers_and_revokes_equivalent_files() {
    const CREATE_FILE_MONIKER: u16 = 28;
    const GET_RUNNING_OBJECT_TABLE: u16 = 30;
    const TABLE: u16 = 0x70;
    const AGAIN: u16 = 0x74;
    const KEY: u16 = 0x80;
    const EQUIVALENT: u16 = 0x84;
    const OBJECT: u16 = 0x88;
    const FIRST: u16 = 0x8C;
    const DUPLICATE: u16 = 0x90;
    const HIT: u16 = 0x94;
    const SECOND_HIT: u16 = 0x98;
    const CLASS: u16 = 0xA0;

    let mut code = Code::new();
    put_text(&mut code, TEXT, b"BLOCKS.BRK");
    put_text(&mut code, SOURCE, br".\Blocks.Brk");
    put_text(&mut code, DEST, b"OBJECT.BRK");

    let table = |code: &mut Code, reserved, output| {
        code.push(0).push(reserved);
        push_ds(code, output);
        code.call("OLE2", GET_RUNNING_OBJECT_TABLE);
    };
    set(&mut code, TABLE, 0x1111);
    set(&mut code, TABLE + 2, 0x2222);
    table(&mut code, 0, TABLE);
    expect_dx_ax(&mut code, 0x8004_01F0, 1);
    expect(&mut code, TABLE, 0x1111, 2);
    expect(&mut code, TABLE + 2, 0x2222, 2);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 3);
    table(&mut code, 1, TABLE);
    expect_dx_ax(&mut code, 0, 4);
    table(&mut code, 0, AGAIN);
    expect_dx_ax(&mut code, 0, 5);
    expect_same(&mut code, TABLE, AGAIN, 6);
    expect_same(&mut code, TABLE + 2, AGAIN + 2, 6);
    call_object(&mut code, AGAIN, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 1, 7);

    for (name, output) in [(TEXT, KEY), (SOURCE, EQUIVALENT), (DEST, OBJECT)] {
        push_ds(&mut code, name);
        push_ds(&mut code, output);
        code.call("OLE2", CREATE_FILE_MONIKER);
        expect_dx_ax(&mut code, 0, 8);
    }

    let is_running = |code: &mut Code| {
        call_object(
            code,
            TABLE,
            5,
            |code| {
                push_word(code, EQUIVALENT + 2);
                push_word(code, EQUIVALENT);
            },
            2,
        );
    };
    let lookup = |code: &mut Code, output| {
        call_object(
            code,
            TABLE,
            6,
            |code| {
                push_ds(code, output);
                push_word(code, EQUIVALENT + 2);
                push_word(code, EQUIVALENT);
            },
            4,
        );
    };
    let register = |code: &mut Code, flags, object, output| {
        call_object(
            code,
            TABLE,
            3,
            |code| {
                push_ds(code, output);
                push_word(code, KEY + 2);
                push_word(code, KEY);
                push_word(code, object + 2);
                push_word(code, object);
                code.push(0).push(flags);
            },
            8,
        );
    };
    let revoke = |code: &mut Code, cookie| {
        call_object(
            code,
            TABLE,
            4,
            |code| {
                push_word(code, cookie + 2);
                push_word(code, cookie);
            },
            2,
        );
    };

    let different = |code: &mut Code, a, b, fail| {
        code.emit(&[0xA1, lo(a), hi(a)]) // mov ax,[a]
            .emit(&[0x33, 0x06, lo(b), hi(b)]) // xor ax,[b]
            .emit(&[0x8B, 0x16, lo(a + 2), hi(a + 2)]) // mov dx,[a+2]
            .emit(&[0x33, 0x16, lo(b + 2), hi(b + 2)]) // xor dx,[b+2]
            .emit(&[0x09, 0xD0, 0x75, 0x06]) // or ax,dx; jne over exit
            .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
    };

    is_running(&mut code);
    expect_dx_ax(&mut code, 1, 9);
    set(&mut code, HIT, 0x1111);
    set(&mut code, HIT + 2, 0x2222);
    lookup(&mut code, HIT);
    expect_dx_ax(&mut code, 0x8004_01E3, 23);
    expect(&mut code, HIT, 0, 24);
    expect(&mut code, HIT + 2, 0, 24);
    register(&mut code, 0, OBJECT, FIRST);
    expect_dx_ax(&mut code, 0, 10);
    is_running(&mut code);
    expect_dx_ax(&mut code, 0, 11);
    lookup(&mut code, HIT);
    expect_dx_ax(&mut code, 0, 25);
    lookup(&mut code, SECOND_HIT);
    expect_dx_ax(&mut code, 0, 26);
    different(&mut code, HIT, OBJECT, 27);
    different(&mut code, HIT, SECOND_HIT, 28);
    call_object(&mut code, HIT, 3, |code| push_ds(code, CLASS), 2);
    expect_dx_ax(&mut code, 0, 29);
    expect(&mut code, CLASS, 0x303, 30);
    call_object(&mut code, HIT, 2, |_| {}, 0);
    call_object(&mut code, SECOND_HIT, 2, |_| {}, 0);
    register(&mut code, 0, OBJECT, DUPLICATE);
    expect_dx_ax(&mut code, 0x0004_01E7, 12);
    revoke(&mut code, DUPLICATE);
    expect_dx_ax(&mut code, 0, 13);
    is_running(&mut code);
    expect_dx_ax(&mut code, 0, 14);
    revoke(&mut code, FIRST);
    expect_dx_ax(&mut code, 0, 15);
    is_running(&mut code);
    expect_dx_ax(&mut code, 1, 16);
    revoke(&mut code, FIRST);
    expect_dx_ax(&mut code, 0x8000_0003, 17);

    register(&mut code, 2, OBJECT, FIRST);
    expect_dx_ax(&mut code, 0, 18);
    revoke(&mut code, FIRST);
    expect_dx_ax(&mut code, 0, 19);
    set(&mut code, DUPLICATE, 0x1111);
    set(&mut code, DUPLICATE + 2, 0x2222);
    register(&mut code, 4, OBJECT, DUPLICATE);
    expect_dx_ax(&mut code, 0x8000_0003, 20);
    expect(&mut code, DUPLICATE, 0, 21);
    expect(&mut code, DUPLICATE + 2, 0, 21);

    register(&mut code, 1, OBJECT, FIRST);
    expect_dx_ax(&mut code, 0, 31);
    call_object(&mut code, OBJECT, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 32);
    is_running(&mut code);
    expect_dx_ax(&mut code, 0, 33);
    lookup(&mut code, HIT);
    expect_dx_ax(&mut code, 0, 34);
    call_object(&mut code, HIT, 3, |code| push_ds(code, CLASS), 2);
    expect_dx_ax(&mut code, 0, 35);
    call_object(&mut code, HIT, 2, |_| {}, 0);
    revoke(&mut code, FIRST);
    expect_dx_ax(&mut code, 0, 36);

    // An application object in the same task is returned as-is.
    register(&mut code, 0, TABLE, FIRST);
    expect_dx_ax(&mut code, 0, 37);
    lookup(&mut code, HIT);
    expect_dx_ax(&mut code, 0, 38);
    expect_same(&mut code, HIT, TABLE, 39);
    expect_same(&mut code, HIT + 2, TABLE + 2, 39);
    revoke(&mut code, FIRST);
    expect_dx_ax(&mut code, 0, 40);
    call_object(&mut code, TABLE, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 22);
    for object in [KEY, EQUIVALENT] {
        call_object(&mut code, object, 2, |_| {}, 0);
    }
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_running_file_monikers", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// A Win16 compound file commits its class and a named stream to
/// ILockBytes, then reads them back through a newly opened root.
#[test]
fn a_win16_compound_file_writes_to_lock_bytes() {
    const BYTES: u16 = 0x70;
    const DOC: u16 = 0x74;
    const GLOBAL: u16 = 0x78;
    const COUNT: u16 = 0x7C;
    const HEADER: u16 = 0x80;
    const STREAM: u16 = 0x88;
    const CLASS: u16 = 0x90;
    const STATS: u16 = 0xA0;
    const READBACK: u16 = 0xF0;
    const READ_CLASS_STG: u16 = 18;
    const WRITE_CLASS_STG: u16 = 19;
    const CREATE_LOCK_BYTES: u16 = 54;
    const GLOBAL_FROM_LOCK_BYTES: u16 = 55;
    const CREATE_ON_LOCK_BYTES: u16 = 2;
    const OPEN_ON_LOCK_BYTES: u16 = 4;
    const READ_EXCLUSIVE: u16 = 0x0010;
    const WRITE_EXCLUSIVE: u16 = 0x0011;
    const IS_STORAGE_LOCK_BYTES: u16 = 6;
    const CREATE_READWRITE_EXCLUSIVE: u16 = 0x1012;

    let mut code = Code::new();
    put_text(&mut code, TEXT, b"Payload");
    put_text(&mut code, SOURCE, b"Bricks");
    put_guid(
        &mut code,
        CLASS,
        [0x44, 0x33, 0x22, 0x11, 0x66, 0x55, 0x88, 0x77, 0, 1, 2, 3, 4, 5, 6, 7],
    );
    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);
    code.push(0).push(1);
    push_ds(&mut code, BYTES);
    code.call("OLE2", CREATE_LOCK_BYTES);
    expect_dx_ax(&mut code, 0, 2);

    let push_pointer = |code: &mut Code, at| {
        push_word(code, at + 2);
        push_word(code, at);
    };
    push_pointer(&mut code, BYTES);
    push_ds(&mut code, GLOBAL);
    code.call("OLE2", GLOBAL_FROM_LOCK_BYTES);
    expect_dx_ax(&mut code, 0, 3);
    push_pointer(&mut code, BYTES);
    code.call("STORAGE", IS_STORAGE_LOCK_BYTES);
    expect_dx_ax(&mut code, 1, 4);

    push_pointer(&mut code, BYTES);
    code.push(0).push(CREATE_READWRITE_EXCLUSIVE);
    code.push(0).push(0);
    push_ds(&mut code, DOC);
    code.call("STORAGE", CREATE_ON_LOCK_BYTES);
    expect_dx_ax(&mut code, 0, 5);
    push_pointer(&mut code, DOC);
    push_ds(&mut code, CLASS);
    code.call("OLE2", WRITE_CLASS_STG);
    expect_dx_ax(&mut code, 0, 6);
    call_object(
        &mut code,
        DOC,
        3,
        |code| {
            push_ds(code, STREAM);
            code.push(0).push(0).push(0).push(0);
            code.push(0).push(WRITE_EXCLUSIVE);
            push_ds(code, TEXT);
        },
        10,
    );
    expect_dx_ax(&mut code, 0, 7);
    call_object(
        &mut code,
        STREAM,
        4,
        |code| {
            push_ds(code, COUNT);
            code.push(0).push(7);
            push_ds(code, SOURCE);
        },
        6,
    );
    expect_dx_ax(&mut code, 0, 8);
    expect(&mut code, COUNT, 7, 9);
    call_object(&mut code, STREAM, 2, |_| {}, 0);
    call_object(
        &mut code,
        DOC,
        9,
        |code| {
            code.push(0).push(0);
        },
        2,
    );
    expect_dx_ax(&mut code, 0, 10);
    call_object(&mut code, DOC, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 11);
    push_pointer(&mut code, BYTES);
    code.call("STORAGE", IS_STORAGE_LOCK_BYTES);
    expect_dx_ax(&mut code, 0, 12);
    call_object(
        &mut code,
        BYTES,
        3,
        |code| {
            push_ds(code, COUNT);
            code.push(0).push(8);
            push_ds(code, HEADER);
            code.push(0).push(0).push(0).push(0);
        },
        10,
    );
    expect_dx_ax(&mut code, 0, 13);
    expect(&mut code, COUNT, 8, 14);
    expect(&mut code, HEADER, 0xCFD0, 15);
    expect(&mut code, HEADER + 2, 0xE011, 16);

    push_pointer(&mut code, BYTES);
    code.push(0).push(0);
    code.push(0).push(READ_EXCLUSIVE);
    code.push(0).push(0).push(0).push(0);
    push_ds(&mut code, DOC);
    code.call("STORAGE", OPEN_ON_LOCK_BYTES);
    expect_dx_ax(&mut code, 0, 17);
    push_pointer(&mut code, DOC);
    push_ds(&mut code, STATS);
    code.call("OLE2", READ_CLASS_STG);
    expect_dx_ax(&mut code, 0, 18);
    for offset in (0..16).step_by(2) {
        expect_same(&mut code, STATS + offset, CLASS + offset, 19);
    }

    call_object(
        &mut code,
        DOC,
        4,
        |code| {
            push_ds(code, STREAM);
            code.push(0).push(0);
            code.push(0).push(READ_EXCLUSIVE);
            code.push(0).push(0);
            push_ds(code, TEXT);
        },
        10,
    );
    expect_dx_ax(&mut code, 0, 20);
    for offset in (0..12).step_by(2) {
        set(&mut code, READBACK + offset, 0xCCCC);
    }
    call_object(
        &mut code,
        STREAM,
        3,
        |code| {
            push_ds(code, COUNT);
            code.push(0).push(12);
            push_ds(code, READBACK);
        },
        6,
    );
    expect_dx_ax(&mut code, 0, 21);
    expect(&mut code, COUNT, 7, 22);
    for offset in [0, 2, 4] {
        expect_same(&mut code, READBACK + offset, SOURCE + offset, 23);
    }
    expect(&mut code, READBACK + 6, 0xCC00, 27);
    expect(&mut code, READBACK + 8, 0xCCCC, 27);
    expect(&mut code, READBACK + 10, 0xCCCC, 27);
    call_object(&mut code, STREAM, 2, |_| {}, 0);
    call_object(&mut code, BYTES, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 1, 24);
    call_object(&mut code, DOC, 2, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 25);
    push_word(&mut code, GLOBAL);
    code.call("KERNEL", 20); // GlobalSize
    expect_dx_ax(&mut code, 0, 26);
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_compound_lock_bytes", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// OLE2 reads the ANSI name and status bits of a registered class.
#[test]
fn win16_ole_reads_registered_class_names() {
    const OLE_REG_GET_USER_TYPE: u16 = 89;
    const OLE_REG_GET_MISC_STATUS: u16 = 90;
    const REG_SET_VALUE: u16 = 5;
    const NAME: u16 = 0x74;
    const CLASS: u16 = 0x90;
    const UNREGISTERED: u16 = 0xA0;
    const FULL_KEY: u16 = 0x120;
    const SHORT_KEY: u16 = 0x180;
    const MISC_KEY: u16 = 0x1C0;
    const ASPECT_KEY: u16 = 0x220;
    const STATUS: u16 = 0xB0;

    let mut code = Code::new();
    let mut class = [
        0x17, 0x3f, 0, 0xbc, 0xe2, 0x9a, 0xb0, 0x41, 0xa8, 0xc3, 0, 0, 0, 0, 0, 1,
    ];
    put_guid(&mut code, CLASS, class);
    class[15] = 3;
    put_guid(&mut code, UNREGISTERED, class);
    put_text(&mut code, FULL_KEY, br"CLSID\{BC003F17-9AE2-41B0-A8C3-000000000001}");
    put_text(
        &mut code,
        SHORT_KEY,
        br"CLSID\{BC003F17-9AE2-41B0-A8C3-000000000001}\AuxUserType\2",
    );
    put_text(&mut code, TEXT, b"Full Thing");
    put_text(&mut code, SOURCE, b"Short Thing");
    put_text(
        &mut code,
        MISC_KEY,
        br"CLSID\{BC003F17-9AE2-41B0-A8C3-000000000001}\MiscStatus",
    );
    put_text(
        &mut code,
        ASPECT_KEY,
        br"CLSID\{BC003F17-9AE2-41B0-A8C3-000000000001}\MiscStatus\1",
    );
    put_text(&mut code, DEST, b" +321 tail");
    put_text(&mut code, DEST + 16, b"17");
    for (key, name, size) in [
        (FULL_KEY, TEXT, 11),
        (SHORT_KEY, SOURCE, 12),
        (MISC_KEY, DEST, 11),
        (ASPECT_KEY, DEST + 16, 3),
    ] {
        code.push(0).push(1);
        push_ds(&mut code, key);
        code.push(0).push(1);
        push_ds(&mut code, name);
        code.push(0).push(size).call("SHELL", REG_SET_VALUE);
        expect_dx_ax(&mut code, 0, 1);
    }
    let query = |code: &mut Code, class, form| {
        push_ds(code, class);
        code.push(0).push(form);
        push_ds(code, NAME);
        code.call("OLE2", OLE_REG_GET_USER_TYPE);
    };
    let misc = |code: &mut Code, class, aspect| {
        push_ds(code, class);
        code.push(0).push(aspect);
        push_ds(code, STATUS);
        code.call("OLE2", OLE_REG_GET_MISC_STATUS);
    };
    set(&mut code, STATUS, 0x3344);
    set(&mut code, STATUS + 2, 0x1122);
    misc(&mut code, CLASS, 1);
    expect_dx_ax(&mut code, 0x8004_01F0, 9);
    expect(&mut code, STATUS, 0x3344, 10);
    expect(&mut code, STATUS + 2, 0x1122, 10);
    set(&mut code, NAME, 0x1111);
    set(&mut code, NAME + 2, 0x2222);
    query(&mut code, CLASS, 1);
    expect_dx_ax(&mut code, 0x8004_01F0, 2);
    expect(&mut code, NAME, 0x1111, 3);
    expect(&mut code, NAME + 2, 0x2222, 3);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 4);
    for (form, expected) in [(1, &b"Full Thing\0"[..]), (2, &b"Short Thing\0"[..])] {
        query(&mut code, CLASS, form);
        expect_dx_ax(&mut code, 0, 5);
        les_bx(&mut code, NAME);
        for (offset, &byte) in expected.iter().enumerate() {
            expect_es_bx(&mut code, offset as i8, byte, 6);
        }
    }
    query(&mut code, UNREGISTERED, 1);
    expect_dx_ax(&mut code, 0x8004_0154, 7);
    expect(&mut code, NAME, 0, 8);
    expect(&mut code, NAME + 2, 0, 8);
    for (aspect, expected) in [(1, 17), (2, 321)] {
        misc(&mut code, CLASS, aspect);
        expect_dx_ax(&mut code, 0, 11);
        expect(&mut code, STATUS, expected, 12);
        expect(&mut code, STATUS + 2, 0, 12);
    }
    misc(&mut code, UNREGISTERED, 1);
    expect_dx_ax(&mut code, 0x8004_0154, 13);
    expect(&mut code, STATUS, 0, 14);
    expect(&mut code, STATUS + 2, 0, 14);
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0]).exit_al();

    let (exit, log) = run("ole2_registry_user_type", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// A Visual Basic 4 program's first calls: OleInitialize, the task
/// allocator from CoGetMalloc and a block from it, BSTRs, a VARIANT
/// changed to text, numbers from and to text, an interface's GUID
/// imported as a variable, StringFromCLSID, the locale, and a compound
/// file.
#[test]
fn a_vb4_programs_ole_calls_work() {
    let mut code = Code::new();

    // OleInitialize(NULL): S_OK.
    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);

    // CoGetMalloc(MEMCTX_TASK, &malloc): S_OK.
    code.push(0).push(1);
    push_ds(&mut code, MALLOC);
    code.call("COMPOBJ", CO_GET_MALLOC);
    expect_dx_ax(&mut code, 0, 2);

    // IMalloc::Alloc(100h): a block, whose IMalloc::GetSize is 100h.
    call_malloc(
        &mut code,
        ALLOC,
        |c| {
            c.push(0).push(0x100);
        },
        2,
    );
    store_dx_ax(&mut code, BLOCK);
    code.emit(&[0x85, 0xD2]); // test dx,dx
    code.emit(&[0x75, 0x06])
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    call_malloc(
        &mut code,
        GET_SIZE,
        |c| {
            push_word(c, BLOCK + 2);
            push_word(c, BLOCK);
        },
        2,
    );
    expect_dx_ax(&mut code, 0x100, 4);

    // SysAllocStringLen("1234", 4): a BSTR, its length in the dword
    // before it, a NUL after it; SysStringLen 4.
    put_text(&mut code, TEXT, b"1234");
    push_ds(&mut code, TEXT);
    code.push(4).call("OLE2DISP", SYS_ALLOC_STRING_LEN);
    store_dx_ax(&mut code, BSTR);
    code.emit(&[0x52, 0x50]).call("OLE2DISP", SYS_STRING_LEN); // push dx; push ax
    code.emit(&[0x3D, 4, 0]);
    or_fail(&mut code, 5);
    les_bx(&mut code, BSTR);
    expect_es_bx(&mut code, -4, 4, 6);
    expect_es_bx(&mut code, 0, b'1', 7);
    expect_es_bx(&mut code, 4, 0, 8);

    // VarI4FromStr("1234", 0, 0, &out): 1234.
    push_ds(&mut code, TEXT);
    code.push(0).push(0).push(0).push(0);
    push_ds(&mut code, OUT);
    code.call("OLE2DISP", VAR_I4_FROM_STR);
    expect_dx_ax(&mut code, 0, 9);
    expect(&mut code, OUT, 1234, 10);

    // VariantChangeType(&dest, &source, 0, VT_BSTR) of the VT_I2 -5:
    // a VT_BSTR of "-5".
    set(&mut code, SOURCE, 2);
    set(&mut code, SOURCE + 8, (-5i16) as u16);
    set(&mut code, DEST, 0);
    push_ds(&mut code, DEST);
    push_ds(&mut code, SOURCE);
    code.push(0).push(8).call("OLE2DISP", VARIANT_CHANGE_TYPE);
    expect_dx_ax(&mut code, 0, 11);
    expect(&mut code, DEST, 8, 12);
    les_bx(&mut code, DEST + 8);
    expect_es_bx(&mut code, -4, 2, 13);
    expect_es_bx(&mut code, 0, b'-', 14);
    expect_es_bx(&mut code, 1, b'5', 15);

    // VarBstrFromR8(2.5, 0, 0, &bstr): "2.5". The double is pushed as
    // its high word first.
    let bits = 2.5f64.to_bits();
    for k in (0..4).rev() {
        code.push((bits >> (16 * k)) as u16);
    }
    code.push(0).push(0).push(0).push(0);
    push_ds(&mut code, BSTR);
    code.call("OLE2DISP", VAR_BSTR_FROM_R8);
    expect_dx_ax(&mut code, 0, 16);
    les_bx(&mut code, BSTR);
    expect_es_bx(&mut code, -4, 3, 17);
    expect_es_bx(&mut code, 1, b'.', 18);

    // _IID_IUnknown, {00000000-0000-0000-C000-000000000046}, imported:
    // mov bx,offset; mov ax,seg; mov es,ax.
    let compobj = code.module("COMPOBJ");
    let target = ne::Target::Ordinal {
        module: compobj,
        ordinal: IID_IUNKNOWN,
    };
    let at = code.here() + 1;
    code.emit(&[0xBB, 0xFF, 0xFF]);
    code.fixup(at, ne::ADDR_OFFSET, target.clone());
    let at = code.here() + 1;
    code.emit(&[0xB8, 0xFF, 0xFF]);
    code.fixup(at, ne::ADDR_SELECTOR, target);
    code.emit(&[0x8E, 0xC0]);
    expect_es_bx(&mut code, 0, 0, 19);
    expect_es_bx(&mut code, 8, 0xC0, 20);
    expect_es_bx(&mut code, 15, 0x46, 21);

    // StringFromCLSID(&IID_IUnknown, &text): its text, in a block of the
    // task allocator's.
    code.emit(&[0x06, 0x53]); // push es; push bx
    push_ds(&mut code, OUT);
    code.call("COMPOBJ", STRING_FROM_CLSID);
    expect_dx_ax(&mut code, 0, 22);
    les_bx(&mut code, OUT);
    expect_es_bx(&mut code, 0, b'{', 23);
    expect_es_bx(&mut code, 20, b'C', 24);
    expect_es_bx(&mut code, 37, b'}', 25);
    expect_es_bx(&mut code, 38, 0, 26);

    // GetUserDefaultLCID: English (United States), 0409h.
    code.call("OLE2NLS", GET_USER_DEFAULT_LCID);
    expect_dx_ax(&mut code, 0x0409, 27);

    // StgCreateDocfile(name, mode, 0, &storage): S_OK, and a storage.
    set(&mut code, OUT + 2, 0);
    push_ds(&mut code, TEXT);
    code.push(0).push(0x1012).push(0).push(0);
    push_ds(&mut code, OUT);
    code.call("STORAGE", STG_CREATE_DOCFILE);
    expect_dx_ax(&mut code, 0, 28);
    code.emit(&[0x83, 0x3E, lo(OUT + 2), hi(OUT + 2), 0x00]); // cmp word [..],0
    code.emit(&[0x75, 0x06]) // jne over the exit
        .emit(&[0xB0, 29, 0xB4, 0x4C, 0xCD, 0x21]);

    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2_vb4_calls", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// Where the tests of the program's objects keep their object: a vtable
/// pointer, a reference count and the size its IMalloc::Alloc was last
/// asked for; the vtable (QueryInterface, AddRef, Release, Alloc); and
/// the block its Alloc gives.
const OBJECT: u16 = 0x60;
const REFS: u16 = OBJECT + 4;
const ASKED: u16 = OBJECT + 6;
const VTABLE: u16 = 0x70;
const OWN_BLOCK: u16 = 0xA0;

/// Make the program's object at OBJECT, with one reference: AddRef and
/// Release count at this+4 and return the new count in DX:AX, as C
/// calls them; Alloc keeps the size it is asked for at this+6 and gives
/// the data segment's OWN_BLOCK.
fn program_object(code: &mut Code) {
    let jump = code.here() + 1;
    code.emit(&[0xE9, 0, 0]);
    let method = |code: &mut Code, op: u8| {
        let at = code.here();
        code.emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
            .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
            .emit(&[0x26, 0xFF, op, 0x04]) // inc/dec word es:[bx+4]
            .emit(&[0x26, 0x8B, 0x47, 0x04]) // mov ax,es:[bx+4]
            .emit(&[0x33, 0xD2, 0x5D, 0xCB]); // xor dx,dx; pop bp; retf
        at
    };
    let add_ref = method(code, 0x47);
    let release = method(code, 0x4F);
    let alloc = code.here();
    code.emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
        .emit(&[0x8B, 0x46, 0x0A]) // mov ax,[bp+10]
        .emit(&[0x26, 0x89, 0x47, 0x06]) // mov es:[bx+6],ax
        .emit(&[0xB8, lo(OWN_BLOCK), hi(OWN_BLOCK)]) // mov ax,OWN_BLOCK
        .emit(&[0x8C, 0xC2, 0x5D, 0xCB]); // mov dx,es; pop bp; retf
    let start = code.here();
    code.patch(jump, start - (jump + 2));

    set(code, OBJECT, VTABLE);
    code.emit(&[0x8C, 0x1E, lo(OBJECT + 2), hi(OBJECT + 2)]); // mov [..],ds
    set(code, REFS, 1);
    set(code, ASKED, 0);
    for (i, at) in [(1u16, add_ref), (2, release), (3, alloc)] {
        set(code, VTABLE + 4 * i, at);
        let seg = VTABLE + 4 * i + 2;
        code.emit(&[0x8C, 0x0E, lo(seg), hi(seg)]); // mov [..],cs
    }
}

/// A program that gives OleInitialize its own allocator keeps it alive
/// through COMPOBJ's reference: OleInitialize adds one, CoGetMalloc
/// another for its caller, and OleUninitialize lets COMPOBJ's go.
/// Visual Basic 4 releases its own reference right after OleInitialize,
/// so without COMPOBJ's its allocator frees itself.
#[test]
fn ole_initialize_holds_the_programs_allocator() {
    let mut code = Code::new();
    program_object(&mut code);

    // OleInitialize(&object): S_OK, and a reference more.
    push_ds(&mut code, OBJECT);
    code.call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);
    expect(&mut code, REFS, 2, 2);

    // CoGetMalloc(MEMCTX_TASK, &malloc): the object, a reference more.
    code.push(0).push(1);
    push_ds(&mut code, MALLOC);
    code.call("COMPOBJ", CO_GET_MALLOC);
    expect_dx_ax(&mut code, 0, 3);
    expect(&mut code, MALLOC, OBJECT, 4);
    expect(&mut code, REFS, 3, 5);

    // OleUninitialize: COMPOBJ's reference goes.
    code.call("OLE2", OLE_UNINITIALIZE);
    expect(&mut code, REFS, 2, 6);

    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2_app_malloc", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// StringFromCLSID's text is the caller's to free with the allocator
/// CoGetMalloc gives it, so it comes from the program's own allocator
/// when OleInitialize was given one: its Alloc is asked for the text's
/// 39 bytes, and the text is in the block it gave.
#[test]
fn string_from_clsid_takes_the_programs_allocator() {
    let mut code = Code::new();
    program_object(&mut code);
    push_ds(&mut code, OBJECT);
    code.call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);

    // StringFromCLSID(&GUID_NULL in the data segment, &text).
    for i in 0..8 {
        set(&mut code, SOURCE + 2 * i, 0);
    }
    push_ds(&mut code, SOURCE);
    push_ds(&mut code, OUT);
    code.call("COMPOBJ", STRING_FROM_CLSID);
    expect_dx_ax(&mut code, 0, 2);
    expect(&mut code, ASKED, 39, 3);
    expect(&mut code, OUT, OWN_BLOCK, 4);
    les_bx(&mut code, OUT);
    expect_es_bx(&mut code, 0, b'{', 5);
    expect_es_bx(&mut code, 1, b'0', 6);
    expect_es_bx(&mut code, 37, b'}', 7);
    expect_es_bx(&mut code, 38, 0, 8);

    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2_string_app_malloc", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// CoRegisterMessageFilter with no place for the filter before it
/// releases that one, and GetScode keeps a result's severity, facility
/// and code.
#[test]
fn a_replaced_message_filter_is_released() {
    let mut code = Code::new();
    program_object(&mut code);
    push_ds(&mut code, OBJECT);
    code.call("OLE2", OLE_INITIALIZE);

    // CoRegisterMessageFilter(&object, NULL): a reference more.
    push_ds(&mut code, OBJECT);
    code.push(0)
        .push(0)
        .call("COMPOBJ", CO_REGISTER_MESSAGE_FILTER);
    expect_dx_ax(&mut code, 0, 1);
    expect(&mut code, REFS, 3, 2);

    // Again: the new one's reference added, the old one's released.
    push_ds(&mut code, OBJECT);
    code.push(0)
        .push(0)
        .call("COMPOBJ", CO_REGISTER_MESSAGE_FILTER);
    expect_dx_ax(&mut code, 0, 3);
    expect(&mut code, REFS, 3, 4);

    // CoRegisterMessageFilter(NULL, NULL): the filter's released.
    code.push(0).push(0).push(0).push(0);
    code.call("COMPOBJ", CO_REGISTER_MESSAGE_FILTER);
    expect(&mut code, REFS, 2, 5);

    // GetScode(8FFF0005h): 800F0005h.
    code.push(0x8FFF).push(0x0005).call("COMPOBJ", GET_SCODE);
    expect_dx_ax(&mut code, 0x800F_0005, 6);

    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2_message_filter", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// The ordinals the tests of OLE2DISP's blocks import.
const CO_CREATE_STANDARD_MALLOC: u16 = 71; // COMPOBJ
const SYS_ALLOC_STRING: u16 = 2; // OLE2DISP
const SYS_FREE_STRING: u16 = 6;
const VARIANT_CLEAR: u16 = 9;
const SAFE_ARRAY_CREATE: u16 = 15;
const SAFE_ARRAY_DESTROY: u16 = 16;
const SAFE_ARRAY_GET_UBOUND: u16 = 19;
const SAFE_ARRAY_PUT_ELEMENT: u16 = 26;
const SAFE_ARRAY_REDIM: u16 = 42;

/// IMalloc's methods, by their place in the vtable.
const REALLOC: u8 = 4;
const FREE: u8 = 5;
const DID_ALLOC: u8 = 7;

/// The program's counting allocator: a vtable pointer, a reference
/// count, how many blocks its Alloc made and its Free freed, the block
/// last freed (offset, then selector at FREED_SEL), the standard
/// allocator it hands the blocks on to, and the size last asked for.
const COUNTER: u16 = 0xB0;
const COUNTER_REFS: u16 = COUNTER + 4;
const ALLOCS: u16 = COUNTER + 6;
const FREES: u16 = COUNTER + 8;
const FREED: u16 = COUNTER + 0xA;
const STANDARD: u16 = COUNTER + 0xC;
const COUNTER_ASKED: u16 = COUNTER + 0x10;
const FREED_SEL: u16 = COUNTER + 0x12;
const COUNTER_VTABLE: u16 = 0xC4;
/// A SAFEARRAYBOUND, an index and a safe array's pointer.
const BOUND: u16 = 0xE8;
const INDEX: u16 = 0xF0;
const ARRAY: u16 = 0xF4;
/// How many times the counting allocator's Realloc was called.
const REALLOCS: u16 = 0xF8;

/// Make the counting allocator at COUNTER, with one reference: its
/// Alloc and Free count and keep what they were given, its Realloc
/// counts, and all three hand on to the standard allocator, which
/// CoCreateStandardMalloc puts at STANDARD. A debugging allocator a
/// program wraps around the standard one does the same.
fn counting_allocator(code: &mut Code) {
    let jump = code.here() + 1;
    code.emit(&[0xE9, 0, 0]);
    let method = |code: &mut Code, op: u8| {
        let at = code.here();
        code.emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
            .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
            .emit(&[0x26, 0xFF, op, 0x04]) // inc/dec word es:[bx+4]
            .emit(&[0x26, 0x8B, 0x47, 0x04]) // mov ax,es:[bx+4]
            .emit(&[0x33, 0xD2, 0x5D, 0xCB]); // xor dx,dx; pop bp; retf
        at
    };
    let add_ref = method(code, 0x47);
    let release = method(code, 0x4F);
    // Call the standard allocator's `method` with the dword argument at
    // [bp+10], and return what it returned.
    let hand_on = |code: &mut Code, method: u8| {
        code.emit(&[0xFF, 0x76, 0x0C, 0xFF, 0x76, 0x0A]) // push the dword
            .emit(&[0x26, 0xFF, 0x77, 0x0E, 0x26, 0xFF, 0x77, 0x0C]) // push standard
            .emit(&[0x26, 0xC4, 0x5F, 0x0C]) // les bx,es:[bx+0Ch]
            .emit(&[0x26, 0xC4, 0x1F]) // les bx,es:[bx]
            .emit(&[0x26, 0xFF, 0x5F, 4 * method]) // call far es:[bx+4*method]
            .emit(&[0x83, 0xC4, 0x08, 0x5D, 0xCB]); // add sp,8; pop bp; retf
    };
    let alloc = code.here();
    code.emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
        .emit(&[0x26, 0xFF, 0x47, 0x06]) // inc word es:[bx+6]
        .emit(&[0x8B, 0x46, 0x0A]) // mov ax,[bp+10]
        .emit(&[0x26, 0x89, 0x47, 0x10]); // mov es:[bx+10h],ax
    hand_on(code, ALLOC);
    let free = code.here();
    code.emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
        .emit(&[0x26, 0xFF, 0x47, 0x08]) // inc word es:[bx+8]
        .emit(&[0x8B, 0x46, 0x0A]) // mov ax,[bp+10]
        .emit(&[0x26, 0x89, 0x47, 0x0A]) // mov es:[bx+0Ah],ax
        .emit(&[0x8B, 0x46, 0x0C]) // mov ax,[bp+12]
        .emit(&[0x26, 0x89, 0x47, 0x12]); // mov es:[bx+12h],ax
    hand_on(code, FREE);
    // Realloc counts at REALLOCS and hands its two dwords on.
    let realloc = code.here();
    let count = (REALLOCS - COUNTER) as u8;
    code.emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
        .emit(&[0x26, 0xFF, 0x47, count]) // inc word es:[bx+count]
        .emit(&[0xFF, 0x76, 0x10, 0xFF, 0x76, 0x0E]) // push the size
        .emit(&[0xFF, 0x76, 0x0C, 0xFF, 0x76, 0x0A]) // push the block
        .emit(&[0x26, 0xFF, 0x77, 0x0E, 0x26, 0xFF, 0x77, 0x0C]) // push standard
        .emit(&[0x26, 0xC4, 0x5F, 0x0C]) // les bx,es:[bx+0Ch]
        .emit(&[0x26, 0xC4, 0x1F]) // les bx,es:[bx]
        .emit(&[0x26, 0xFF, 0x5F, 4 * REALLOC]) // call far es:[bx+4*REALLOC]
        .emit(&[0x83, 0xC4, 0x0C, 0x5D, 0xCB]); // add sp,12; pop bp; retf
    let start = code.here();
    code.patch(jump, start - (jump + 2));

    set(code, COUNTER, COUNTER_VTABLE);
    code.emit(&[0x8C, 0x1E, lo(COUNTER + 2), hi(COUNTER + 2)]); // mov [..],ds
    for at in [ALLOCS, FREES, FREED, FREED_SEL, COUNTER_ASKED, REALLOCS] {
        set(code, at, 0);
    }
    set(code, COUNTER_REFS, 1);
    for (i, at) in [
        (1u16, add_ref),
        (2, release),
        (3, alloc),
        (4, realloc),
        (5, free),
    ] {
        set(code, COUNTER_VTABLE + 4 * i, at);
        let seg = COUNTER_VTABLE + 4 * i + 2;
        code.emit(&[0x8C, 0x0E, lo(seg), hi(seg)]); // mov [..],cs
    }
    // CoCreateStandardMalloc(MEMCTX_TASK, &standard).
    code.push(0).push(1);
    push_ds(code, STANDARD);
    code.call("COMPOBJ", CO_CREATE_STANDARD_MALLOC);
}

/// End with `fail` unless the word at `a` is the word at `b`.
fn expect_same(code: &mut Code, a: u16, b: u16, fail: u8) {
    code.emit(&[0xA1, lo(a), hi(a)]) // mov ax,[a]
        .emit(&[0x3B, 0x06, lo(b), hi(b)]); // cmp ax,[b]
    or_fail(code, fail);
}

const SYS_REALLOC_STRING: u16 = 3; // OLE2DISP
const SYS_REALLOC_STRING_LEN: u16 = 5;

/// SysReAllocStringLen without a text keeps the string's own, and
/// SysReAllocString without one leaves no string, as OLE2DISP does on
/// Windows 98 SE (fixtures/probe-bstr-realloc, "Len, NULL, 4", "Len, NULL,
/// 12" and "String, NULL"). They gave zeros and an empty string.
#[test]
fn ole2disp_reallocates_a_string_without_a_text() {
    let mut code = Code::new();
    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);
    put_text(&mut code, TEXT, b"ABCDEFGH");
    push_ds(&mut code, TEXT);
    code.call("OLE2DISP", SYS_ALLOC_STRING);
    store_dx_ax(&mut code, BSTR);
    // Shorter, then longer than it was.
    for (fail, len) in [(2, 4u8), (8, 12)] {
        push_ds(&mut code, BSTR);
        code.push(0).push(0).push(len.into());
        code.call("OLE2DISP", SYS_REALLOC_STRING_LEN);
        code.emit(&[0x3D, 1, 0]); // cmp ax,1
        or_fail(&mut code, fail);
        les_bx(&mut code, BSTR);
        expect_es_bx(&mut code, -4, len, fail + 1);
        expect_es_bx(&mut code, 0, b'A', fail + 2);
        expect_es_bx(&mut code, 3, b'D', fail + 3);
        expect_es_bx(&mut code, len as i8, 0, fail + 4);
    }
    push_ds(&mut code, BSTR);
    code.push(0).push(0).call("OLE2DISP", SYS_REALLOC_STRING);
    code.emit(&[0x3D, 1, 0]); // cmp ax,1
    or_fail(&mut code, 14);
    expect(&mut code, BSTR, 0, 15);
    expect(&mut code, BSTR + 2, 0, 16);
    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2disp_realloc_string", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// OLE2DISP takes its blocks from the task allocator, the program's own
/// when OleInitialize was given one, and gives them back to it: a BSTR,
/// a safe array of BSTRs (its descriptor, its data, its element's copy)
/// and a VARIANT's text are made by the program's Alloc and freed by its
/// Free, when SysFreeString, SafeArrayDestroy and VariantClear free
/// them.
#[test]
fn ole2disp_takes_blocks_from_the_programs_allocator() {
    let mut code = Code::new();
    counting_allocator(&mut code);
    push_ds(&mut code, COUNTER);
    code.call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);

    // SysAllocString("abc"): a block of 3 + 5 bytes from the program's
    // Alloc, its text 4 bytes in.
    put_text(&mut code, TEXT, b"abc");
    push_ds(&mut code, TEXT);
    code.call("OLE2DISP", SYS_ALLOC_STRING);
    store_dx_ax(&mut code, BSTR);
    expect(&mut code, ALLOCS, 1, 2);
    expect(&mut code, COUNTER_ASKED, 8, 3);
    les_bx(&mut code, BSTR);
    expect_es_bx(&mut code, -4, 3, 4);
    expect_es_bx(&mut code, 0, b'a', 5);

    // SysFreeString: the program's Free gets the block.
    push_word(&mut code, BSTR + 2);
    push_word(&mut code, BSTR);
    code.call("OLE2DISP", SYS_FREE_STRING);
    expect(&mut code, FREES, 1, 6);
    code.emit(&[0x83, 0x2E, lo(BSTR), hi(BSTR), 4]); // sub word [BSTR],4
    expect_same(&mut code, FREED, BSTR, 7);
    expect_same(&mut code, FREED_SEL, BSTR + 2, 8);

    // SafeArrayCreate(VT_BSTR, 1, {2, 0}): its descriptor and its data.
    set(&mut code, BOUND, 2);
    for at in [BOUND + 2, BOUND + 4, BOUND + 6, INDEX, INDEX + 2] {
        set(&mut code, at, 0);
    }
    code.push(8).push(1);
    push_ds(&mut code, BOUND);
    code.call("OLE2DISP", SAFE_ARRAY_CREATE);
    store_dx_ax(&mut code, ARRAY);
    code.emit(&[0x85, 0xD2]); // test dx,dx
    code.emit(&[0x75, 0x06])
        .emit(&[0xB0, 9, 0xB4, 0x4C, 0xCD, 0x21]);
    expect(&mut code, ALLOCS, 3, 10);
    expect(&mut code, COUNTER_ASKED, 8, 11);

    // SafeArrayPutElement(psa, {0}, SysAllocString("abc")): a copy.
    push_ds(&mut code, TEXT);
    code.call("OLE2DISP", SYS_ALLOC_STRING);
    store_dx_ax(&mut code, BSTR);
    push_word(&mut code, ARRAY + 2);
    push_word(&mut code, ARRAY);
    push_ds(&mut code, INDEX);
    push_word(&mut code, BSTR + 2);
    push_word(&mut code, BSTR);
    code.call("OLE2DISP", SAFE_ARRAY_PUT_ELEMENT);
    expect_dx_ax(&mut code, 0, 12);
    expect(&mut code, ALLOCS, 5, 13);

    // SafeArrayDestroy: the element's copy, the data and the descriptor
    // go to the program's Free, the descriptor last.
    push_word(&mut code, ARRAY + 2);
    push_word(&mut code, ARRAY);
    code.call("OLE2DISP", SAFE_ARRAY_DESTROY);
    expect_dx_ax(&mut code, 0, 14);
    expect(&mut code, FREES, 4, 15);
    expect_same(&mut code, FREED, ARRAY, 16);
    expect_same(&mut code, FREED_SEL, ARRAY + 2, 17);

    // VariantChangeType(&dest, &source, 0, VT_BSTR) of the VT_I2 -5, then
    // VariantClear(&dest): the text's block made and freed.
    set(&mut code, SOURCE, 2);
    set(&mut code, SOURCE + 8, (-5i16) as u16);
    set(&mut code, DEST, 0);
    push_ds(&mut code, DEST);
    push_ds(&mut code, SOURCE);
    code.push(0).push(8).call("OLE2DISP", VARIANT_CHANGE_TYPE);
    expect_dx_ax(&mut code, 0, 18);
    expect(&mut code, ALLOCS, 6, 19);
    expect(&mut code, COUNTER_ASKED, 7, 20);
    push_ds(&mut code, DEST);
    code.call("OLE2DISP", VARIANT_CLEAR);
    expect_dx_ax(&mut code, 0, 21);
    expect(&mut code, FREES, 5, 22);
    expect(&mut code, DEST, 0, 23);

    // The BSTR the program made is still its own to free.
    push_word(&mut code, BSTR + 2);
    push_word(&mut code, BSTR);
    code.call("OLE2DISP", SYS_FREE_STRING);
    expect(&mut code, FREES, 6, 24);

    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2disp_app_malloc", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// SafeArrayRedim cutting an array of BSTRs, with the program's
/// allocator, as Windows' OLE2DISP does it: the elements cut are copied
/// to a block of their own (an Alloc), the data is made smaller (a
/// Realloc), and then the BSTRs cut and that block go to the program's
/// Free, the block last.
#[test]
fn safe_array_redim_cuts_through_the_programs_allocator() {
    let mut code = Code::new();
    counting_allocator(&mut code);
    push_ds(&mut code, COUNTER);
    code.call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);

    // SafeArrayCreate(VT_BSTR, 1, {3, 0}): its descriptor and its data.
    set(&mut code, BOUND, 3);
    for at in [BOUND + 2, BOUND + 4, BOUND + 6, INDEX + 2] {
        set(&mut code, at, 0);
    }
    code.push(8).push(1);
    push_ds(&mut code, BOUND);
    code.call("OLE2DISP", SAFE_ARRAY_CREATE);
    store_dx_ax(&mut code, ARRAY);
    expect(&mut code, ALLOCS, 2, 2);

    // Element 2 a copy of SysAllocString("abc"), which is then freed.
    put_text(&mut code, TEXT, b"abc");
    push_ds(&mut code, TEXT);
    code.call("OLE2DISP", SYS_ALLOC_STRING);
    store_dx_ax(&mut code, BSTR);
    set(&mut code, INDEX, 2);
    push_word(&mut code, ARRAY + 2);
    push_word(&mut code, ARRAY);
    push_ds(&mut code, INDEX);
    push_word(&mut code, BSTR + 2);
    push_word(&mut code, BSTR);
    code.call("OLE2DISP", SAFE_ARRAY_PUT_ELEMENT);
    expect_dx_ax(&mut code, 0, 3);
    push_word(&mut code, BSTR + 2);
    push_word(&mut code, BSTR);
    code.call("OLE2DISP", SYS_FREE_STRING);
    expect(&mut code, ALLOCS, 4, 4);
    expect(&mut code, FREES, 1, 5);

    // SafeArrayRedim(psa, {1, 0}): the two elements cut (8 bytes) go to
    // a block of their own, the data is reallocated, and element 2's
    // BSTR and that block are freed.
    set(&mut code, BOUND, 1);
    push_word(&mut code, ARRAY + 2);
    push_word(&mut code, ARRAY);
    push_ds(&mut code, BOUND);
    code.call("OLE2DISP", SAFE_ARRAY_REDIM);
    expect_dx_ax(&mut code, 0, 6);
    expect(&mut code, ALLOCS, 5, 7);
    expect(&mut code, COUNTER_ASKED, 8, 8);
    expect(&mut code, REALLOCS, 1, 9);
    expect(&mut code, FREES, 3, 10);

    // SafeArrayGetUBound(psa, 1, &bound): 0.
    set(&mut code, OUT, 0xFFFF);
    push_word(&mut code, ARRAY + 2);
    push_word(&mut code, ARRAY);
    code.push(1);
    push_ds(&mut code, OUT);
    code.call("OLE2DISP", SAFE_ARRAY_GET_UBOUND);
    expect_dx_ax(&mut code, 0, 11);
    expect(&mut code, OUT, 0, 12);

    // SafeArrayDestroy: the data and the descriptor.
    push_word(&mut code, ARRAY + 2);
    push_word(&mut code, ARRAY);
    code.call("OLE2DISP", SAFE_ARRAY_DESTROY);
    expect_dx_ax(&mut code, 0, 13);
    expect(&mut code, FREES, 5, 14);

    code.call("OLE2", OLE_UNINITIALIZE);
    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2disp_redim_app_malloc", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// A BSTR is a block of the task allocator's, 4 bytes before the text:
/// IMalloc::GetSize gives its size, DidAlloc owns it, and IMalloc::Free
/// frees it, as a program may instead of calling SysFreeString.
#[test]
fn a_bstr_is_freed_with_imalloc_free() {
    let mut code = Code::new();
    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);
    code.push(0).push(1);
    push_ds(&mut code, MALLOC);
    code.call("COMPOBJ", CO_GET_MALLOC);
    expect_dx_ax(&mut code, 0, 2);

    // SysAllocString("hello"), and BLOCK its block.
    put_text(&mut code, TEXT, b"hello");
    push_ds(&mut code, TEXT);
    code.call("OLE2DISP", SYS_ALLOC_STRING);
    code.emit(&[0x2D, 4, 0]); // sub ax,4
    store_dx_ax(&mut code, BLOCK);
    let block = |c: &mut Code| {
        push_word(c, BLOCK + 2);
        push_word(c, BLOCK);
    };
    call_malloc(&mut code, GET_SIZE, block, 2);
    expect_dx_ax(&mut code, 10, 3);
    call_malloc(&mut code, DID_ALLOC, block, 2);
    expect_dx_ax(&mut code, 1, 4);
    call_malloc(&mut code, FREE, block, 2);

    // The block is free: the next BSTR of its size takes its place.
    push_ds(&mut code, TEXT);
    code.call("OLE2DISP", SYS_ALLOC_STRING);
    code.emit(&[0x2D, 4, 0]); // sub ax,4
    store_dx_ax(&mut code, OUT);
    expect_same(&mut code, OUT, BLOCK, 5);
    expect_same(&mut code, OUT + 2, BLOCK + 2, 6);

    code.emit(&[0xB0, 0x00]).exit_al();
    let (exit, log) = run("ole2disp_bstr_imalloc_free", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// OLE2DISP's ordinals of the error object's functions.
const SET_ERROR_INFO: u16 = 110;
const GET_ERROR_INFO: u16 = 111;
const CREATE_ERROR_INFO: u16 = 112;
const IID_IERRORINFO: u16 = 113; // OLE2DISP's variable _IID_IErrorInfo

/// The error object's methods: ICreateErrorInfo's and IErrorInfo's.
const QUERY_INTERFACE: u8 = 0;
const RELEASE: u8 = 2;
const SET_DESCRIPTION: u8 = 5;
const SET_HELP_CONTEXT: u8 = 7;
const GET_DESCRIPTION: u8 = 5;
const GET_HELP_CONTEXT: u8 = 7;

/// Where the program keeps the two interfaces of the error object.
const CREATE_INFO: u16 = 0x80;
const ERROR_INFO: u16 = 0x84;
const GOT: u16 = 0x88;

/// Call the method `method` of the object whose far pointer is at
/// `object`, with `push_args` pushing its arguments (`words` of them)
/// before the object's pointer, as C calls it, and take them off again.
fn call_object(code: &mut Code, object: u16, method: u8, push_args: impl Fn(&mut Code), words: u8) {
    push_args(code);
    les_bx(code, object);
    code.emit(&[0x06, 0x53]) // push es; push bx
        .emit(&[0x26, 0xC4, 0x1F]) // les bx,es:[bx]
        .emit(&[0x26, 0xFF, 0x5F, 4 * method]) // call far es:[bx+4*method]
        .emit(&[0x83, 0xC4, 2 * (words + 2)]); // add sp,...
}

/// Visual Basic 4's runtime raises a Basic error as Windows' OLE does:
/// CreateErrorInfo, the description and help context set through
/// ICreateErrorInfo, its IErrorInfo from QueryInterface given to
/// SetErrorInfo, and GetErrorInfo gives the same object back, whose
/// GetDescription is a copy of the text and GetHelpContext the number.
#[test]
fn a_program_raises_an_error_object() {
    let mut code = Code::new();
    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);

    // CreateErrorInfo(&create_info): S_OK.
    push_ds(&mut code, CREATE_INFO);
    code.call("OLE2DISP", CREATE_ERROR_INFO);
    expect_dx_ax(&mut code, 0, 2);

    // SetDescription("Path not found"), SetHelpContext(76).
    put_text(&mut code, TEXT, b"Path not found");
    call_object(
        &mut code,
        CREATE_INFO,
        SET_DESCRIPTION,
        |c| push_ds(c, TEXT),
        2,
    );
    expect_dx_ax(&mut code, 0, 3);
    call_object(
        &mut code,
        CREATE_INFO,
        SET_HELP_CONTEXT,
        |c| {
            c.push(0).push(76);
        },
        2,
    );
    expect_dx_ax(&mut code, 0, 4);

    // QueryInterface(IID_IErrorInfo, &error_info): S_OK.
    call_object(
        &mut code,
        CREATE_INFO,
        QUERY_INTERFACE,
        |c| {
            push_ds(c, ERROR_INFO);
            // push seg _IID_IErrorInfo; push offset _IID_IErrorInfo
            let module = c.module("OLE2DISP");
            let at = c.here() + 1;
            c.emit(&[0x68, 0xFF, 0xFF]);
            c.fixup(
                at,
                ne::ADDR_SELECTOR,
                ne::Target::Ordinal {
                    module,
                    ordinal: IID_IERRORINFO,
                },
            );
            let at = c.here() + 1;
            c.emit(&[0x68, 0xFF, 0xFF]);
            c.fixup(
                at,
                ne::ADDR_OFFSET,
                ne::Target::Ordinal {
                    module,
                    ordinal: IID_IERRORINFO,
                },
            );
        },
        4,
    );
    expect_dx_ax(&mut code, 0, 5);
    call_object(&mut code, CREATE_INFO, RELEASE, |_| {}, 0);
    expect_dx_ax(&mut code, 1, 6);

    // SetErrorInfo(0, error_info), then GetErrorInfo(0, &got): the same
    // object.
    code.push(0).push(0);
    code.emit(&[0xFF, 0x36, lo(ERROR_INFO + 2), hi(ERROR_INFO + 2)])
        .emit(&[0xFF, 0x36, lo(ERROR_INFO), hi(ERROR_INFO)]);
    code.call("OLE2DISP", SET_ERROR_INFO);
    expect_dx_ax(&mut code, 0, 7);
    code.push(0).push(0);
    push_ds(&mut code, GOT);
    code.call("OLE2DISP", GET_ERROR_INFO);
    expect_dx_ax(&mut code, 0, 8);
    code.emit(&[0xA1, lo(GOT), hi(GOT)]) // mov ax,[got]
        .emit(&[0x3B, 0x06, lo(ERROR_INFO), hi(ERROR_INFO)]); // cmp ax,[error_info]
    or_fail(&mut code, 9);

    // GetDescription(&bstr): "Path not found"; GetHelpContext: 76.
    call_object(
        &mut code,
        ERROR_INFO,
        GET_DESCRIPTION,
        |c| push_ds(c, BSTR),
        2,
    );
    expect_dx_ax(&mut code, 0, 10);
    les_bx(&mut code, BSTR);
    expect_es_bx(&mut code, -4, 14, 11);
    expect_es_bx(&mut code, 0, b'P', 12);
    expect_es_bx(&mut code, 13, b'd', 13);
    call_object(
        &mut code,
        ERROR_INFO,
        GET_HELP_CONTEXT,
        |c| push_ds(c, OUT),
        2,
    );
    expect_dx_ax(&mut code, 0, 14);
    expect(&mut code, OUT, 76, 15);

    // The references SetErrorInfo and GetErrorInfo handed over, then
    // QueryInterface's: the last one frees the object.
    call_object(&mut code, ERROR_INFO, RELEASE, |_| {}, 0);
    expect_dx_ax(&mut code, 1, 16);
    call_object(&mut code, ERROR_INFO, RELEASE, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 17);
    code.emit(&[0xB0, 0x00]).exit_al();

    let (exit, log) = run("ole2_error_info", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

// In-process servers.

/// SRV.DLL's data: the class factory object and the object it makes,
/// their vtables, the factory's reference count, how many objects it
/// made, and what DllCanUnloadNow returns.
const SRV_FACTORY: u16 = 0x10;
const SRV_OBJECT: u16 = 0x14;
const SRV_FACTORY_VTABLE: u16 = 0x20;
const SRV_OBJECT_VTABLE: u16 = 0x40;
const SRV_REFS: u16 = 0x60;
const SRV_MADE: u16 = 0x62;
const SRV_CAN_UNLOAD: u16 = 0x64;

/// A function of SRV.DLL: the prologue the loader patches to load the
/// library's data segment ("mov ax,ds; nop"), a frame, DS the
/// library's, the body, and a far return taking `ret` bytes off.
fn server_function(
    body: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>,
    ret: u16,
) -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    a.db(&[0x8C, 0xD8, 0x90]).unwrap();
    a.push(bp).unwrap();
    a.mov(bp, sp).unwrap();
    a.push(ds).unwrap();
    a.mov(ds, ax).unwrap();
    body(&mut a).unwrap();
    a.pop(ds).unwrap();
    a.pop(bp).unwrap();
    if ret == 0 {
        a.retf().unwrap();
    } else {
        a.retf_1(ret as u32).unwrap();
    }
    a.assemble(0).unwrap()
}

/// DX:AX E_NOINTERFACE.
fn e_nointerface(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(ax, 0x4002)?;
    a.mov(dx, 0x8000)
}

/// DX:AX S_OK.
fn s_ok(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.xor(ax, ax)?;
    a.xor(dx, dx)
}

/// SRV.DLL, an in-process server as AVIFILE.DLL of Video for Windows
/// 1.1 is one: its LibMain fills in the vtables of its class factory
/// and of the object the factory makes; DllGetClassObject (Pascal's)
/// gives the factory for IClassFactory, with a reference;
/// CreateInstance (C's, as all methods) gives the object and counts it;
/// DllCanUnloadNow returns the word at SRV_CAN_UNLOAD. Its functions
/// are exported, so the loader patches their prologues.
fn server_library() -> Vec<u8> {
    let get_class_object = server_function(
        |a| {
            let mut other = a.create_label();
            let mut done = a.create_label();
            // riid at BP+10: IClassFactory, {00000001-...}.
            a.les(bx, dword_ptr(bp + 10))?;
            a.cmp(word_ptr(bx).es(), 1)?;
            a.jne(other)?;
            a.les(bx, dword_ptr(bp + 6))?;
            a.mov(word_ptr(bx).es(), SRV_FACTORY as u32)?;
            a.mov(word_ptr(bx + 2).es(), ds)?;
            a.inc(word_ptr(SRV_REFS as u32))?;
            s_ok(a)?;
            a.jmp(done)?;
            a.set_label(&mut other)?;
            e_nointerface(a)?;
            a.set_label(&mut done)?;
            a.nop()
        },
        12,
    );
    let can_unload_now = server_function(
        |a| {
            a.mov(ax, word_ptr(SRV_CAN_UNLOAD as u32))?;
            a.xor(dx, dx)
        },
        0,
    );
    let query_interface = server_function(e_nointerface, 0);
    let factory_add_ref = server_function(
        |a| {
            a.inc(word_ptr(SRV_REFS as u32))?;
            a.mov(ax, word_ptr(SRV_REFS as u32))?;
            a.xor(dx, dx)
        },
        0,
    );
    let factory_release = server_function(
        |a| {
            a.dec(word_ptr(SRV_REFS as u32))?;
            a.mov(ax, word_ptr(SRV_REFS as u32))?;
            a.xor(dx, dx)
        },
        0,
    );
    // CreateInstance(this, outer, riid, ppv): ppv at BP+18.
    let create_instance = server_function(
        |a| {
            a.les(bx, dword_ptr(bp + 18))?;
            a.mov(word_ptr(bx).es(), SRV_OBJECT as u32)?;
            a.mov(word_ptr(bx + 2).es(), ds)?;
            a.inc(word_ptr(SRV_MADE as u32))?;
            s_ok(a)
        },
        0,
    );
    let lock_server = server_function(s_ok, 0);
    let one = server_function(
        |a| {
            a.mov(ax, 1)?;
            a.xor(dx, dx)
        },
        0,
    );

    // The functions follow a jump to LibMain, which is made last, when
    // their offsets are known.
    let functions = [
        get_class_object,
        can_unload_now,
        query_interface,
        factory_add_ref,
        factory_release,
        create_instance,
        lock_server,
        one,
    ];
    let mut offsets = Vec::new();
    let mut body = Vec::new();
    for f in &functions {
        offsets.push(3 + body.len() as u16);
        body.extend_from_slice(f);
    }
    let [_, _, qi, f_add, f_rel, create, lock, one] = offsets[..] else {
        unreachable!()
    };
    let mut a = CodeAssembler::new(16).unwrap();
    let mut far = |at: u16, offset: u16| {
        a.mov(word_ptr(at as u32), offset as u32).unwrap();
        a.mov(word_ptr(at as u32 + 2), cs).unwrap();
    };
    for (i, f) in [qi, f_add, f_rel, create, lock].into_iter().enumerate() {
        far(SRV_FACTORY_VTABLE + 4 * i as u16, f);
    }
    for (i, f) in [qi, one, one].into_iter().enumerate() {
        far(SRV_OBJECT_VTABLE + 4 * i as u16, f);
    }
    for (object, vtable) in [
        (SRV_FACTORY, SRV_FACTORY_VTABLE),
        (SRV_OBJECT, SRV_OBJECT_VTABLE),
    ] {
        a.mov(word_ptr(object as u32), vtable as u32).unwrap();
        a.mov(word_ptr(object as u32 + 2), ds).unwrap();
    }
    a.mov(word_ptr(SRV_CAN_UNLOAD as u32), 1u32).unwrap();
    a.mov(ax, 1).unwrap();
    a.retf().unwrap();
    let lib_main = a.assemble(0).unwrap();
    let mut text = vec![0xE9]; // jmp near over the functions
    text.extend_from_slice(&(body.len() as u16).to_le_bytes());
    text.extend_from_slice(&body);
    text.extend_from_slice(&lib_main);

    let mut b = ne::Builder::new("SRV", ne::LIBMODULE | ne::SINGLEDATA | ne::PROTMODE);
    let code = b.segment(ne::SegmentSpec {
        data: text,
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    let data = b.segment(ne::SegmentSpec {
        data: vec![0; 0x70],
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0x100,
        relocations: Vec::new(),
    });
    b.auto_data(data, 0, 0);
    b.entry_point(code, 0);
    for (i, &offset) in offsets.iter().enumerate() {
        let entry = ne::Entry::Code {
            segment: code as u8,
            offset,
            flags: ne::ENTRY_EXPORTED,
            moveable: true,
        };
        b.entry(i as u16 + 1, entry);
    }
    b.export("DllGetClassObject", 1, false);
    b.export("DllCanUnloadNow", 2, false);
    b.build()
}

/// A GUID's 16 bytes put at `at` of the data segment.
fn put_guid(code: &mut Code, at: u16, guid: [u8; 16]) {
    for (i, pair) in guid.chunks(2).enumerate() {
        set(
            code,
            at + 2 * i as u16,
            u16::from_le_bytes([pair[0], pair[1]]),
        );
    }
}

/// End with `fail` unless the word at ES:`at` is `value`.
fn expect_es(code: &mut Code, at: u16, value: u16, fail: u8) {
    // cmp word es:[at],value
    code.emit(&[0x26, 0x81, 0x3E, lo(at), hi(at), lo(value), hi(value)]);
    or_fail(code, fail);
}

/// CoCreateInstance and CoGetClassObject start a class's in-process
/// server, as AVIFILE.DLL asks COMPOBJ for the AVI file handler it
/// registers itself: the DLL named in the registry's
/// CLSID\{...}\InprocServer is loaded, its LibMain run, and its
/// DllGetClassObject called. The task holds the DLL once, however often
/// it was asked; CoFreeUnusedLibraries frees it when DllCanUnloadNow
/// says S_OK, and the last CoUninitialize whatever it says. A class
/// with no server in the registry is REGDB_E_CLASSNOTREG, and so is one
/// whose server is a built-in module without DllGetClassObject.
#[test]
fn co_create_instance_starts_an_inproc_server() {
    const CO_INITIALIZE: u16 = 2;
    const CO_UNINITIALIZE: u16 = 3;
    const CO_GET_CLASS_OBJECT: u16 = 7;
    const CO_CREATE_INSTANCE: u16 = 13;
    const CO_FREE_UNUSED_LIBRARIES: u16 = 17;
    const REG_SET_VALUE: u16 = 5; // SHELL
    const GET_MODULE_HANDLE: u16 = 47; // KERNEL
    const RELEASE: u8 = 2;

    const OUT2: u16 = 0x14;
    const CLSID: u16 = 0x20;
    const KEY: u16 = 0x30;
    const DLL: u16 = 0x70;
    const NAME: u16 = 0x78;
    const IID_ICLASSFACTORY: u16 = 0x80;
    const IID_IUNKNOWN_AT: u16 = 0x90;
    const OTHER: u16 = 0xA0;
    const KEY2: u16 = 0xB0;
    const OLE2_DLL: u16 = 0xF0;

    // {0BADC0DE-1234-5678-9ABC-DEF012345678}, and one no server has.
    const GUID: [u8; 16] = [
        0xDE, 0xC0, 0xAD, 0x0B, 0x34, 0x12, 0x78, 0x56, 0x9A, 0xBC, 0xDE, 0xF0, 0x12, 0x34, 0x56,
        0x78,
    ];
    let mut other = GUID;
    other[15] = 0x79;
    let ole = |d1: u8| {
        let mut g = [0; 16];
        g[0] = d1;
        g[8] = 0xC0;
        g[15] = 0x46;
        g
    };

    let mut code = Code::new();
    put_guid(&mut code, CLSID, GUID);
    put_guid(&mut code, IID_ICLASSFACTORY, ole(1));
    put_guid(&mut code, IID_IUNKNOWN_AT, ole(0));
    put_guid(&mut code, OTHER, other);
    put_text(
        &mut code,
        KEY,
        b"CLSID\\{0BADC0DE-1234-5678-9ABC-DEF012345678}\\InprocServer",
    );
    put_text(&mut code, DLL, b"srv.dll");
    put_text(&mut code, NAME, b"SRV");
    put_text(
        &mut code,
        KEY2,
        b"CLSID\\{0BADC0DE-1234-5678-9ABC-DEF012345679}\\InprocServer",
    );
    put_text(&mut code, OLE2_DLL, b"ole2.dll");

    // RegSetValue(HKEY_CLASSES_ROOT, key, REG_SZ, "srv.dll", 7): the
    // server registered, as AVIFILE's entry point registers itself.
    code.push(0).push(1);
    push_ds(&mut code, KEY);
    code.push(0).push(1);
    push_ds(&mut code, DLL);
    code.push(0).push(7).call("SHELL", REG_SET_VALUE);
    expect_dx_ax(&mut code, 0, 1);

    // CoInitialize(NULL).
    code.push(0).push(0).call("COMPOBJ", CO_INITIALIZE);
    expect_dx_ax(&mut code, 0, 2);

    // CoCreateInstance(clsid, NULL, CLSCTX_INPROC_SERVER, IID_IUnknown,
    // &out): the server's object, one made, the factory released.
    push_ds(&mut code, CLSID);
    code.push(0).push(0).push(0).push(1);
    push_ds(&mut code, IID_IUNKNOWN_AT);
    push_ds(&mut code, OUT);
    code.call("COMPOBJ", CO_CREATE_INSTANCE);
    expect_dx_ax(&mut code, 0, 3);
    les_bx(&mut code, OUT);
    code.emit(&[0x81, 0xFB, lo(SRV_OBJECT), hi(SRV_OBJECT)]); // cmp bx,SRV_OBJECT
    or_fail(&mut code, 4);
    expect_es(&mut code, SRV_MADE, 1, 5);
    expect_es(&mut code, SRV_REFS, 0, 6);

    // CoGetClassObject(clsid, CLSCTX_INPROC_SERVER, NULL,
    // IID_IClassFactory, &out2): the factory, with a reference, which
    // the program releases.
    push_ds(&mut code, CLSID);
    code.push(0).push(1).push(0).push(0);
    push_ds(&mut code, IID_ICLASSFACTORY);
    push_ds(&mut code, OUT2);
    code.call("COMPOBJ", CO_GET_CLASS_OBJECT);
    expect_dx_ax(&mut code, 0, 7);
    les_bx(&mut code, OUT2);
    code.emit(&[0x81, 0xFB, lo(SRV_FACTORY), hi(SRV_FACTORY)]); // cmp bx,SRV_FACTORY
    or_fail(&mut code, 8);
    expect_es(&mut code, SRV_REFS, 1, 9);
    call_object(&mut code, OUT2, RELEASE, |_| {}, 0);
    expect_dx_ax(&mut code, 0, 10);

    // CoFreeUnusedLibraries while DllCanUnloadNow says S_FALSE: the
    // server stays.
    code.call("COMPOBJ", CO_FREE_UNUSED_LIBRARIES);
    push_ds(&mut code, NAME);
    code.call("KERNEL", GET_MODULE_HANDLE);
    code.emit(&[0x85, 0xC0]) // test ax,ax
        .emit(&[0x75, 0x06]) // jnz over the exit
        .emit(&[0xB0, 11, 0xB4, 0x4C, 0xCD, 0x21]);

    // Once it says S_OK, the server goes: the task held it once.
    les_bx(&mut code, OUT);
    let (l, h) = (lo(SRV_CAN_UNLOAD), hi(SRV_CAN_UNLOAD));
    code.emit(&[0x26, 0xC7, 0x06, l, h, 0, 0]); // mov word es:[..],0
    code.call("COMPOBJ", CO_FREE_UNUSED_LIBRARIES);
    push_ds(&mut code, NAME);
    code.call("KERNEL", GET_MODULE_HANDLE);
    code.emit(&[0x85, 0xC0]); // test ax,ax
    or_fail(&mut code, 12);

    // A class with no server: REGDB_E_CLASSNOTREG.
    push_ds(&mut code, OTHER);
    code.push(0).push(0).push(0).push(1);
    push_ds(&mut code, IID_IUNKNOWN_AT);
    push_ds(&mut code, OUT);
    code.call("COMPOBJ", CO_CREATE_INSTANCE);
    expect_dx_ax(&mut code, 0x8004_0154, 13);

    // A class served by a built-in module whose DllGetClassObject the
    // built-in Windows lacks, as Windows registers OLE 2's own classes
    // with OLE2.DLL: still REGDB_E_CLASSNOTREG, the program going on.
    code.push(0).push(1);
    push_ds(&mut code, KEY2);
    code.push(0).push(1);
    push_ds(&mut code, OLE2_DLL);
    code.push(0).push(8).call("SHELL", REG_SET_VALUE);
    expect_dx_ax(&mut code, 0, 16);
    push_ds(&mut code, OTHER);
    code.push(0).push(0).push(0).push(1);
    push_ds(&mut code, IID_IUNKNOWN_AT);
    push_ds(&mut code, OUT);
    code.call("COMPOBJ", CO_CREATE_INSTANCE);
    expect_dx_ax(&mut code, 0x8004_0154, 17);

    // The server loaded again, and freed by the last CoUninitialize
    // though DllCanUnloadNow says S_FALSE, as CoFreeAllLibraries frees
    // it.
    push_ds(&mut code, CLSID);
    code.push(0).push(0).push(0).push(1);
    push_ds(&mut code, IID_IUNKNOWN_AT);
    push_ds(&mut code, OUT);
    code.call("COMPOBJ", CO_CREATE_INSTANCE);
    expect_dx_ax(&mut code, 0, 14);
    code.call("COMPOBJ", CO_UNINITIALIZE);
    push_ds(&mut code, NAME);
    code.call("KERNEL", GET_MODULE_HANDLE);
    code.emit(&[0x85, 0xC0]); // test ax,ax
    or_fail(&mut code, 15);

    code.emit(&[0xB0, 0x00]).exit_al();

    let exe = program(&code, CODE);
    let (exit, log) = win16::run_with("ole2_inproc_server", exe, |_, dir| {
        std::fs::write(dir.join("SRV.DLL"), server_library()).unwrap();
    });
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// STORAGE's functions and the methods of its objects.
const STG_OPEN_STORAGE: u16 = 3;
const STG_IS_STORAGE_FILE: u16 = 5;
const CREATE_STREAM: u8 = 3;
const OPEN_STREAM: u8 = 4;
const ENUM_ELEMENTS: u8 = 11;
const READ: u8 = 3;
const WRITE: u8 = 4;
const STREAM_STAT: u8 = 12;
const NEXT: u8 = 3;

/// TITLE.TDF in `dir`: a compound file with a stream "Contents" of 11
/// bytes and a storage "Sub", as a Windows 3.1 title keeps its data: in
/// version 3, the only one OLE of Windows 98 opens.
fn title_file(dir: &std::path::Path) {
    let mut file = cfb::CompoundFile::create_with_version(
        cfb::Version::V3,
        std::fs::File::create(dir.join("TITLE.TDF")).unwrap(),
    )
    .unwrap();
    let mut stream = file.create_stream("/Contents").unwrap();
    std::io::Write::write_all(&mut stream, b"HELLO WORLD").unwrap();
    drop(stream);
    file.create_storage("/Sub").unwrap();
    file.flush().unwrap();
}

/// push ds; pop es; mov bx,`at`.
fn es_bx_ds(code: &mut Code, at: u16) {
    code.emit(&[0x1E, 0x07, 0xBB, lo(at), hi(at)]);
}

/// StgOpenStorage(path at `path`, NULL, STGM_SHARE_DENY_WRITE, NULL, 0,
/// &storage at `out`), as Pascal pushes it.
fn open_title(code: &mut Code, path: u16, out: u16) {
    push_ds(code, path);
    code.push(0).push(0).push(0).push(0x20);
    code.push(0).push(0).push(0).push(0);
    push_ds(code, out);
    code.call("STORAGE", STG_OPEN_STORAGE);
}

/// IStorage::OpenStream(name at `name`, NULL, STGM_SHARE_EXCLUSIVE, 0,
/// &stream at `out`) of the storage at `storage`.
fn open_stream(code: &mut Code, storage: u16, name: u16, out: u16) {
    call_object(
        code,
        storage,
        OPEN_STREAM,
        |c| {
            push_ds(c, out);
            c.push(0).push(0).push(0).push(0x10).push(0).push(0);
            push_ds(c, name);
        },
        10,
    );
}

/// IStorage::EnumElements(0, NULL, 0, &enumerator at `out`).
fn enum_elements(code: &mut Code, storage: u16, out: u16) {
    call_object(
        code,
        storage,
        ENUM_ELEMENTS,
        |c| {
            push_ds(c, out);
            c.push(0).push(0).push(0).push(0).push(0).push(0);
        },
        8,
    );
}

/// IEnumSTATSTG::Next(count, STATSTGs at `stats`, &fetched at `got`).
fn next(code: &mut Code, enumerator: u16, count: u16, stats: u16, got: u16) {
    call_object(
        code,
        enumerator,
        NEXT,
        |c| {
            push_ds(c, got);
            push_ds(c, stats);
            c.push(0).push(count);
        },
        6,
    );
}

/// IStream::Stat(&stat at `stats`, STATFLAG_DEFAULT) of the stream at
/// `stream`.
fn stream_stat(code: &mut Code, stream: u16, stats: u16) {
    call_object(
        code,
        stream,
        STREAM_STAT,
        |c| {
            c.push(0).push(0);
            push_ds(c, stats);
        },
        4,
    );
}

/// End with `fail` unless the first letters of the names of the two
/// STATSTGs at `stats` are C and S, in either order: "Contents" and
/// "Sub".
fn expect_both_names(code: &mut Code, stats: u16, fail: u8) {
    les_bx(code, stats);
    code.emit(&[0x26, 0x8A, 0x07]); // mov al,es:[bx]
    les_bx(code, stats + 72);
    code.emit(&[0x26, 0x02, 0x07]) // add al,es:[bx]
        .emit(&[0x3C, b'C' + b'S']); // cmp al,'C'+'S'
    or_fail(code, fail);
}

/// A Windows 3.1 title reads its compound file through STORAGE, as The
/// Magic School Bus Explores the Solar System reads MSBSOLAR.TDF:
/// StgOpenStorage, a stream opened, read and its Stat with its name in
/// ANSI, the storage's elements enumerated, StgIsStorageFile. Then a
/// new docfile made with a stream written, which the file has after
/// the last Release.
#[test]
fn a_program_reads_and_writes_compound_files() {
    const STORAGE: u16 = 0x10;
    const STREAM: u16 = 0x14;
    const ENUMERATOR: u16 = 0x18;
    const COUNT: u16 = 0x1C;
    const PATH: u16 = 0x20;
    const NAME: u16 = 0x30;
    const BUFFER: u16 = 0x40;
    const OTHER: u16 = 0x50;
    const STATS: u16 = 0x60;
    let mut code = Code::new();
    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    put_text(&mut code, PATH, b"C:\\TITLE.TDF");
    put_text(&mut code, NAME, b"Contents");

    open_title(&mut code, PATH, STORAGE);
    expect_dx_ax(&mut code, 0, 1);
    open_stream(&mut code, STORAGE, NAME, STREAM);
    expect_dx_ax(&mut code, 0, 2);

    // IStream::Read(buffer, 16, &count): the stream's 11 bytes.
    call_object(
        &mut code,
        STREAM,
        READ,
        |c| {
            push_ds(c, COUNT);
            c.push(0).push(16);
            push_ds(c, BUFFER);
        },
        6,
    );
    expect_dx_ax(&mut code, 0, 3);
    expect(&mut code, COUNT, 11, 4);
    es_bx_ds(&mut code, BUFFER);
    expect_es_bx(&mut code, 0, b'H', 5);
    expect_es_bx(&mut code, 10, b'D', 6);

    // IStream::Stat: a stream (2) of 11 bytes, its name ANSI text.
    stream_stat(&mut code, STREAM, STATS);
    expect_dx_ax(&mut code, 0, 7);
    expect(&mut code, STATS + 4, 2, 8);
    expect(&mut code, STATS + 8, 11, 9);
    les_bx(&mut code, STATS);
    expect_es_bx(&mut code, 0, b'C', 10);
    expect_es_bx(&mut code, 7, b's', 11);
    expect_es_bx(&mut code, 8, 0, 12);

    // EnumElements, then Next(2): both elements, a stream (2) and a
    // storage (1); Next(1) after them: S_FALSE and none.
    enum_elements(&mut code, STORAGE, ENUMERATOR);
    expect_dx_ax(&mut code, 0, 13);
    next(&mut code, ENUMERATOR, 2, STATS, COUNT);
    expect_dx_ax(&mut code, 0, 14);
    expect(&mut code, COUNT, 2, 15);
    code.emit(&[0xA1, lo(STATS + 4), hi(STATS + 4)]) // mov ax,[type]
        .emit(&[0x03, 0x06, lo(STATS + 76), hi(STATS + 76)]) // add ax,[type]
        .emit(&[0x3D, 3, 0]); // cmp ax,3
    or_fail(&mut code, 16);
    expect_both_names(&mut code, STATS, 17);
    next(&mut code, ENUMERATOR, 1, STATS, COUNT);
    expect_dx_ax(&mut code, 1, 18);
    expect(&mut code, COUNT, 0, 19);
    for object in [ENUMERATOR, STREAM, STORAGE] {
        call_object(&mut code, object, RELEASE, |_| {}, 0);
    }

    // StgIsStorageFile: S_OK for the docfile, S_FALSE for the program.
    push_ds(&mut code, PATH);
    code.call("STORAGE", STG_IS_STORAGE_FILE);
    expect_dx_ax(&mut code, 0, 20);
    put_text(&mut code, OTHER, b"C:\\T.EXE");
    push_ds(&mut code, OTHER);
    code.call("STORAGE", STG_IS_STORAGE_FILE);
    expect_dx_ax(&mut code, 1, 21);

    // StgCreateDocfile("C:\NEW.STG", STGM_CREATE | STGM_READWRITE |
    // STGM_SHARE_EXCLUSIVE), CreateStream("Data"), Write("ABC").
    put_text(&mut code, PATH, b"C:\\NEW.STG");
    put_text(&mut code, NAME, b"Data");
    put_text(&mut code, BUFFER, b"ABC");
    push_ds(&mut code, PATH);
    code.push(0).push(0x1012).push(0).push(0);
    push_ds(&mut code, STORAGE);
    code.call("STORAGE", STG_CREATE_DOCFILE);
    expect_dx_ax(&mut code, 0, 22);
    call_object(
        &mut code,
        STORAGE,
        CREATE_STREAM,
        |c| {
            push_ds(c, STREAM);
            c.push(0).push(0).push(0).push(0).push(0).push(0x1012);
            push_ds(c, NAME);
        },
        10,
    );
    expect_dx_ax(&mut code, 0, 23);
    call_object(
        &mut code,
        STREAM,
        WRITE,
        |c| {
            c.push(0).push(0).push(0).push(3);
            push_ds(c, BUFFER);
        },
        6,
    );
    expect_dx_ax(&mut code, 0, 24);
    for object in [STREAM, STORAGE] {
        call_object(&mut code, object, RELEASE, |_| {}, 0);
    }
    code.emit(&[0xB0, 0x00]).exit_al();

    let mut dir = std::path::PathBuf::new();
    let (exit, log) = win16::run_with("ole2_storage", program(&code, CODE), |_, d| {
        title_file(d);
        dir = d.to_path_buf();
    });
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
    let mut file = cfb::open(dir.join("NEW.STG")).unwrap();
    assert_eq!(file.version(), cfb::Version::V3);
    let mut data = Vec::new();
    let mut stream = file.open_stream("/Data").unwrap();
    std::io::Read::read_to_end(&mut stream, &mut data).unwrap();
    assert_eq!(data, b"ABC");
}

/// ReadClassStm leaves a partial GUID null and can read a complete
/// class from a live stream after the task has uninitialized COM.
#[test]
fn read_class_stream_uses_only_a_complete_guid() {
    const STORAGE: u16 = 0x10;
    const STREAM: u16 = 0x14;
    const PATH: u16 = 0x20;
    const NAME: u16 = 0x30;
    const CLASS: u16 = 0x40;
    const READ_CLASS_STM: u16 = 20;
    const EXPECTED: [u8; 16] = [
        0x78, 0x56, 0x34, 0x12, 0xBC, 0x9A, 0xF0, 0xDE, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66,
        0x77, 0x88,
    ];

    let mut code = Code::new();
    set(&mut code, CLASS, 0xCCCC);
    code.push(0).push(0);
    push_ds(&mut code, CLASS);
    code.call("OLE2", READ_CLASS_STM);
    expect_dx_ax(&mut code, 0x8004_01F0, 1);
    expect(&mut code, CLASS, 0xCCCC, 2);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    put_text(&mut code, PATH, b"C:\\TITLE.TDF");
    put_text(&mut code, NAME, b"Contents");
    open_title(&mut code, PATH, STORAGE);
    expect_dx_ax(&mut code, 0, 3);
    open_stream(&mut code, STORAGE, NAME, STREAM);
    expect_dx_ax(&mut code, 0, 4);
    push_word(&mut code, STREAM + 2);
    push_word(&mut code, STREAM);
    push_ds(&mut code, CLASS);
    code.call("OLE2", READ_CLASS_STM);
    expect_dx_ax(&mut code, 0x8003_001E, 5);
    for offset in (0..16).step_by(2) {
        expect(&mut code, CLASS + offset, 0, 6);
    }
    call_object(&mut code, STREAM, RELEASE, |_| {}, 0);

    put_text(&mut code, NAME, b"ClassId");
    open_stream(&mut code, STORAGE, NAME, STREAM);
    expect_dx_ax(&mut code, 0, 7);
    code.call("OLE2", OLE_UNINITIALIZE);
    push_word(&mut code, STREAM + 2);
    push_word(&mut code, STREAM);
    push_ds(&mut code, CLASS);
    code.call("OLE2", READ_CLASS_STM);
    expect_dx_ax(&mut code, 0, 8);
    for (index, &word) in EXPECTED.as_chunks::<2>().0.iter().enumerate() {
        expect(
            &mut code,
            CLASS + 2 * index as u16,
            u16::from_le_bytes(word),
            9,
        );
    }
    call_object(&mut code, STREAM, RELEASE, |_| {}, 0);
    call_object(&mut code, STORAGE, RELEASE, |_| {}, 0);
    code.emit(&[0xB0, 0x00]).exit_al();

    let (exit, log) = win16::run_with("ole2_read_class", program(&code, CODE), |_, dir| {
        title_file(dir);
        let mut file = cfb::open_rw(dir.join("TITLE.TDF")).unwrap();
        let mut stream = file.create_stream("/ClassId").unwrap();
        std::io::Write::write_all(&mut stream, &EXPECTED).unwrap();
    });
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

/// The names in STATSTGs are the program's to free with the allocator
/// CoGetMalloc gives it, so they come from the program's own allocator
/// when OleInitialize was given one: Stat asks its Alloc for one block,
/// and IEnumSTATSTG::Next for one for each element, in turn.
#[test]
fn storage_names_take_the_programs_allocator() {
    const STATS: u16 = 0x10;
    const STORAGE: u16 = 0xA0;
    const STREAM: u16 = 0xA4;
    const ENUMERATOR: u16 = 0xA8;
    const COUNT: u16 = 0xAC;
    const PATH: u16 = 0xDC;
    const NAME: u16 = 0xEA;
    let mut code = Code::new();
    counting_allocator(&mut code);
    push_ds(&mut code, COUNTER);
    code.call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);
    put_text(&mut code, PATH, b"C:\\TITLE.TDF");
    put_text(&mut code, NAME, b"Contents");
    open_title(&mut code, PATH, STORAGE);
    expect_dx_ax(&mut code, 0, 2);
    open_stream(&mut code, STORAGE, NAME, STREAM);
    expect_dx_ax(&mut code, 0, 3);

    stream_stat(&mut code, STREAM, STATS);
    expect_dx_ax(&mut code, 0, 4);
    expect(&mut code, ALLOCS, 1, 5);
    expect(&mut code, COUNTER_ASKED, 9, 6);
    les_bx(&mut code, STATS);
    expect_es_bx(&mut code, 0, b'C', 7);
    expect_es_bx(&mut code, 8, 0, 8);

    enum_elements(&mut code, STORAGE, ENUMERATOR);
    expect_dx_ax(&mut code, 0, 9);
    next(&mut code, ENUMERATOR, 2, STATS, COUNT);
    expect_dx_ax(&mut code, 0, 10);
    expect(&mut code, COUNT, 2, 11);
    expect(&mut code, ALLOCS, 3, 12);
    expect_both_names(&mut code, STATS, 13);
    for object in [ENUMERATOR, STREAM, STORAGE] {
        call_object(&mut code, object, RELEASE, |_| {}, 0);
    }
    code.emit(&[0xB0, 0x00]).exit_al();

    let (exit, log) = win16::run_with("ole2_storage_app_malloc", program(&code, CODE), |_, d| {
        title_file(d)
    });
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

#[test]
fn active_object_lookup_checks_com_and_clears_an_initialized_miss() {
    const GET_ACTIVE_OBJECT: u16 = 37;
    const CLASS: u16 = 0x60;
    let mut code = Code::new();
    set(&mut code, CLASS, 0x2B19);
    set(&mut code, CLASS + 2, 0xD231);
    set(&mut code, OUT, 0x5C4D);
    set(&mut code, OUT + 2, 0x7A6B);

    let lookup = |code: &mut Code| {
        push_ds(code, CLASS);
        code.push(0).push(0);
        push_ds(code, OUT);
        code.call("OLE2DISP", GET_ACTIVE_OBJECT);
    };
    lookup(&mut code);
    expect_dx_ax(&mut code, 0x8004_01F0, 1);
    expect(&mut code, OUT, 0x5C4D, 2);
    expect(&mut code, OUT + 2, 0x7A6B, 3);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 4);
    lookup(&mut code);
    expect_dx_ax(&mut code, 0x8004_01E3, 5);
    expect(&mut code, OUT, 0, 6);
    expect(&mut code, OUT + 2, 0, 7);
    code.call("OLE2", OLE_UNINITIALIZE);

    code.emit(&[0xB0, 0]).exit_al();
    let (exit, log) = run("ole2_active_object_miss", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

#[test]
fn active_object_duplicates_keep_one_reference_until_uninitialize() {
    const CLASS: u16 = 0x40;
    const COOKIE: u16 = 0x54;
    const DUPLICATE: u16 = 0x58;
    let mut code = Code::new();
    program_object(&mut code);

    let query = server_function(
        |a| {
            let mut other = a.create_label();
            let mut done = a.create_label();
            a.les(bx, dword_ptr(bp + 10))?;
            a.cmp(word_ptr(bx).es(), 0)?;
            a.jne(other)?;
            a.les(bx, dword_ptr(bp + 6))?;
            a.inc(word_ptr(bx + 4).es())?;
            a.mov(ax, bx)?;
            a.mov(dx, es)?;
            a.les(bx, dword_ptr(bp + 14))?;
            a.mov(word_ptr(bx).es(), ax)?;
            a.mov(word_ptr(bx + 2).es(), dx)?;
            s_ok(a)?;
            a.jmp(done)?;
            a.set_label(&mut other)?;
            e_nointerface(a)?;
            a.set_label(&mut done)
        },
        0,
    );
    let jump = code.here() + 1;
    code.emit(&[0xE9, 0, 0]);
    let query_at = code.here();
    code.emit(&query);
    let start = code.here();
    code.patch(jump, start - (jump + 2));
    set(&mut code, VTABLE, query_at);
    let segment = VTABLE + 2;
    code.emit(&[0x8C, 0x0E, lo(segment), hi(segment)]);
    set(&mut code, CLASS, 0x2B19);

    code.push(0).push(0).call("OLE2", OLE_INITIALIZE);
    expect_dx_ax(&mut code, 0, 1);
    let register = |code: &mut Code, cookie, flags| {
        push_ds(code, OBJECT);
        push_ds(code, CLASS);
        code.push(0).push(flags);
        push_ds(code, cookie);
        code.call("OLE2DISP", 35);
    };
    register(&mut code, COOKIE, 0);
    expect_dx_ax(&mut code, 0, 2);
    expect(&mut code, REFS, 2, 3);
    register(&mut code, DUPLICATE, 1);
    expect_dx_ax(&mut code, 0x0004_01E7, 4);
    expect(&mut code, REFS, 2, 5);

    push_ds(&mut code, CLASS);
    code.push(0).push(0);
    push_ds(&mut code, OUT);
    code.call("OLE2DISP", 37);
    expect_dx_ax(&mut code, 0, 6);
    expect(&mut code, OUT, OBJECT, 7);
    expect_same(&mut code, OUT + 2, OBJECT + 2, 8);
    expect(&mut code, REFS, 3, 9);
    call_object(&mut code, OUT, 2, |_| {}, 0);

    push_word(&mut code, DUPLICATE + 2);
    push_word(&mut code, DUPLICATE);
    code.push(0).push(0).call("OLE2DISP", 36);
    expect_dx_ax(&mut code, 0, 10);
    expect(&mut code, REFS, 2, 11);
    code.call("OLE2", OLE_UNINITIALIZE);
    expect(&mut code, REFS, 1, 12);

    code.emit(&[0xB0, 0]).exit_al();
    let (exit, log) = run("ole2_active_object_lifetime", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed\n{log}");
}

#[test]
fn release_stg_medium_clears_the_type_but_leaves_the_win16_global_handle() {
    const GLOBAL_ALLOC: u16 = 15;
    const GLOBAL_SIZE: u16 = 20;
    const RELEASE_STG_MEDIUM: u16 = 32;
    const MEDIUM: u16 = 0x40;
    const HANDLE: u16 = MEDIUM + 4;
    const SAVED_HANDLE: u16 = MEDIUM + 12;
    const SAVED_SIZE: u16 = MEDIUM + 14;

    let mut code = Code::new();
    code.push(2).push(0).push(16).call("KERNEL", GLOBAL_ALLOC);
    code.emit(&[0xA3, lo(HANDLE), hi(HANDLE)]); // mov [HANDLE],ax
    code.emit(&[0xA3, lo(SAVED_HANDLE), hi(SAVED_HANDLE)]);
    set(&mut code, MEDIUM, 1); // TYMED_HGLOBAL
    push_word(&mut code, HANDLE);
    code.call("KERNEL", GLOBAL_SIZE);
    store_dx_ax(&mut code, SAVED_SIZE);
    code.emit(&[0x09, 0xD0, 0x75, 0x06]); // or ax,dx; jnz over exit 1
    code.emit(&[0xB0, 1, 0xB4, 0x4C, 0xCD, 0x21]);

    push_ds(&mut code, MEDIUM);
    code.call("OLE2", RELEASE_STG_MEDIUM);
    expect(&mut code, MEDIUM, 0, 2);
    expect(&mut code, MEDIUM + 2, 0, 3);

    push_word(&mut code, HANDLE);
    code.call("KERNEL", GLOBAL_SIZE);
    store_dx_ax(&mut code, OUT);
    expect_same(&mut code, HANDLE, SAVED_HANDLE, 4);
    expect_same(&mut code, OUT, SAVED_SIZE, 5);
    expect_same(&mut code, OUT + 2, SAVED_SIZE + 2, 6);

    set(&mut code, MEDIUM, 1);
    set(&mut code, MEDIUM + 2, 0xA55A);
    push_ds(&mut code, MEDIUM);
    code.call("OLE2", RELEASE_STG_MEDIUM);
    expect(&mut code, MEDIUM, 0, 7);
    expect(&mut code, MEDIUM + 2, 0, 8);

    code.emit(&[0xB0, 0]).exit_al();
    let (exit, log) = run("ole2_release_stg_medium_global", program(&code, CODE));
    assert_eq!(exit, 0, "check {exit} failed
{log}");
}

/// The three Win16 entry points agree with the date probe on real
/// Windows, including locale order, flags and failed writes.
#[test]
fn automation_date_strings_match_windows_98_se() {
    const DATE_OUT: u16 = 0x60;
    const VAR_DATE_FROM_STR: u16 = 80;
    const VARIANT_CHANGE_TYPE_EX: u16 = 108;
    const VARIANT_NOUSEROVERRIDE: u16 = 0x0004;
    let rows: Vec<_> = include_str!("data/ole-date/windows98se-86box.txt")
        .lines()
        .take_while(|line| *line != "done")
        .collect();
    let hex = |s: &str| u64::from_str_radix(s, 16).unwrap();
    let mut code = Code::new();
    let (mut text, mut lcid) = (Vec::new(), 0u32);
    for (index, row) in rows.iter().enumerate() {
        let check = u8::try_from(index + 1).unwrap();
        let mut fields = row.split_ascii_whitespace();
        let kind = fields.next().unwrap();
        let _case = fields.next().unwrap();
        let (at, status, bits) = if kind == "date" {
            text = row
                .split_once(" <")
                .unwrap()
                .1
                .strip_suffix('>')
                .unwrap()
                .chars()
                .map(|character| u8::try_from(u32::from(character)).unwrap())
                .collect();
            lcid = hex(fields.next().unwrap()) as u32;
            let flags = hex(fields.next().unwrap()) as u32;
            for (i, word) in [0x1111, 0x1111, 0x2222, 0x2222].into_iter().enumerate() {
                set(&mut code, DATE_OUT + 2 * i as u16, word);
            }
            put_text(&mut code, TEXT, &text);
            push_ds(&mut code, TEXT);
            code.push((lcid >> 16) as u16)
                .push(lcid as u16)
                .push((flags >> 16) as u16)
                .push(flags as u16);
            push_ds(&mut code, DATE_OUT);
            code.call("OLE2DISP", VAR_DATE_FROM_STR);
            (DATE_OUT, hex(fields.next().unwrap()), hex(fields.next().unwrap()))
        } else {
            let flags = match kind {
                "var" | "default" => 0,
                "noovr" => VARIANT_NOUSEROVERRIDE,
                _ => panic!("unexpected native date row {row}"),
            };
            let vt = hex(fields.next().unwrap()) as u16;
            push_ds(&mut code, TEXT);
            code.push(text.len() as u16).call("OLE2DISP", SYS_ALLOC_STRING_LEN);
            store_dx_ax(&mut code, SOURCE + 8);
            set(&mut code, SOURCE, 8);
            for offset in (0..16).step_by(2) {
                set(&mut code, DEST + offset, 0);
            }
            push_ds(&mut code, DEST);
            push_ds(&mut code, SOURCE);
            if kind == "default" {
                code.push(flags).push(7).call("OLE2DISP", VARIANT_CHANGE_TYPE);
            } else {
                code.push((lcid >> 16) as u16)
                    .push(lcid as u16)
                    .push(flags)
                    .push(7)
                    .call("OLE2DISP", VARIANT_CHANGE_TYPE_EX);
            }
            expect(&mut code, DEST, vt, check);
            (DEST + 8, hex(fields.next().unwrap()), hex(fields.next().unwrap()))
        };
        expect_dx_ax(&mut code, status as u32, check);
        for word in 0..4 {
            expect(&mut code, at + 2 * word, (bits >> (16 * word)) as u16, check);
        }
        if kind != "date" {
            push_word(&mut code, SOURCE + 10);
            push_word(&mut code, SOURCE + 8);
            code.call("OLE2DISP", 6); // SysFreeString
        }
    }
    code.emit(&[0xB0, 0]).exit_al();
    let (exit, log) = win16::run_with("ole2_automation_dates", program(&code, CODE), |cpu, _| {
        cpu.bus.cmos.set_now(
            chrono::NaiveDate::from_ymd_opt(2026, 6, 25)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap(),
        );
    });
    let row = rows.get(usize::from(exit).saturating_sub(1));
    assert_eq!(exit, 0, "native date case {row:?} failed\n{log}");
}
