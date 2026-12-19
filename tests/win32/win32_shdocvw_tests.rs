//! The built-in Windows' WebBrowser control (SHDOCVW.DLL): a Win32 program
//! hosts it in a window, as Das Geheimnis der Ringe's Lexikon does, with a
//! sink for DWebBrowserEvents2, navigates it to pages on its drive and
//! clicks their links. What Windows 98 SE gives for `LocationURL`, the
//! events' addresses, their order and when they come is the probe's
//! (fixtures/probe-webbrowser). The program is made as in
//! win32_d3d_tests.rs, whose helpers it uses.

use super::win32_d3d_tests::{
    Arg, Calls, finish, peek, program, put, put32, results, run_until_done,
};
use iced_x86::code_asm::*;
use rust_dos::config::{Win32Locale, WindowsVersion};
use rust_dos::cpu::{Cpu, HostConsole};
use std::fs;
use std::path::PathBuf;

// The data's layout. DONE and the results' place are the helpers'.
const HOST: u32 = 0x00;
const BROWSER: u32 = 0x04;
const OLE_OBJECT: u32 = 0x08;
const CONTAINER: u32 = 0x0C;
const POINT: u32 = 0x10;
const COOKIE: u32 = 0x14;
const CHILD: u32 = 0x18;
const HDC: u32 = 0x1C;
const URL: u32 = 0x20;
const TITLE: u32 = 0x24;
const FILE: u32 = 0x28;
const WRITTEN: u32 = 0x2C;
const SINK: u32 = 0x30;
const EVENTS: u32 = 0x34;
const PIXEL_BEFORE: u32 = 0x38;
const PIXEL_AFTER: u32 = 0x3C;
const RECT: u32 = 0x40;
const CALLS: u32 = 0x50;
const SINK_VTABLE: u32 = 0x60;
const MSG: u32 = 0x80;
const IDS: u32 = 0xA0;
const NAMES: u32 = 0xA8;
const COOKIE2: u32 = 0xB0;
/// Results a test keeps: HRESULTs, counts and values.
const KEPT: u32 = 0xB4;
const CLSID_BROWSER: u32 = 0x100;
const IID_BROWSER2: u32 = 0x110;
const IID_OLE_OBJECT: u32 = 0x120;
const IID_CONTAINER: u32 = 0x130;
const IID_EVENTS2: u32 = 0x140;
const CLASS: u32 = 0x150;
/// DIID_DWebBrowserEvents.
const IID_EVENTS1: u32 = 0x170;
/// The path navigated to, as a BSTR, and for CreateFileA.
const PATH: u32 = 0x200;
const PATH_ANSI: u32 = 0x300;
const PAGE: u32 = 0x400;
/// Invoke's DISPPARAMS, its argument, the name of that and IID_NULL.
const PARAMS: u32 = 0x600;
const ARG: u32 = 0x610;
const NAMED: u32 = 0x620;
const IID_NULL: u32 = 0x630;
const NAME_NAVIGATE: u32 = 0x640;
const NAME_URL: u32 = 0x660;
/// What the sink does besides logging. The cookie it unadvises in the
/// next event it gets.
const UNADVISE: u32 = 0x680;
/// Not 0: NewWindow2 gets the sink back in ppDisp.
const GIVE_WINDOW: u32 = 0x684;
/// Not 0: the BeforeNavigate2 that it cancels, counting down.
const CANCEL_AT: u32 = 0x688;
/// Not 0: the address of BeforeNavigate2, NavigateComplete2 and
/// DocumentComplete becomes `X`, as VB's `URL = LCase(URL)` sets it.
const REPLACE: u32 = 0x68C;
/// How often the sink was released.
const RELEASES: u32 = 0x690;
/// The object of the last NavigateComplete2.
const LAST_DISP: u32 = 0x694;
/// What the program got from that object.
const FRAME_WB: u32 = 0x698;
/// VARIANTs a program passes, and a BSTR they can hold.
const VARIANT1: u32 = 0x6A0;
const VARIANT2: u32 = 0x6B0;
const TEXT: u32 = 0x740;
const X: u32 = 0x6E0;
/// Set, the sink's next BeforeNavigate2 sets Cancel and navigates to
/// `TEXT` with navOpenInNewWindow (`FLAG_NEW_WINDOW`), then logs
/// `RETURNED`.
const HANDLER_NAV: u32 = 0x6C0;
const FLAG_NEW_WINDOW: u32 = 0x6C8;
const RETURNED: u32 = 0xFFFF;
/// Set, the sink's next DWebBrowserEvents NewWindow sets Processed and
/// navigates the frame that the VARIANT `NEWWIN_TARGET` names to the BSTR
/// at `NEWWIN_URL`.
const NEWWIN_NAV: u32 = 0x800;
const NEWWIN_TARGET: u32 = 0x810;
const NEWWIN_URL: u32 = 0x820;
const NEWWIN_NAME: u32 = 0x880;
/// Set, the sink's next PropertyChange navigates the frame that the
/// VARIANT `NEWWIN_TARGET` names to the BSTR at `NEWWIN_URL`.
const PROP_NAV: u32 = 0x8C0;
/// Invoke's arguments, last first, with names.
const ARGS2: u32 = 0x700;
const NAMED2: u32 = 0x720;
const PARAMS2: u32 = 0x730;
/// The events the sink got: each has its dispid, then its address. Of
/// BeforeNavigate2, `FLAGS` has the type of the Flags argument, and of the
/// VARIANT that it points to, and that one's value.
const LOG: u32 = 0x2000;
const LOG_ENTRY: u32 = 0x100;
const FLAGS: u32 = 0xF4;
/// Of NavigateComplete2, its object.
const DISP: u32 = 0xF0;
/// Room for 1024 events: a navigation sends some 30 (PropertyChange,
/// StatusTextChange and ProgressChange among them).
const DATA_SIZE: usize = 0x2000 + 0x400 * 0x100;

// Methods' places in their vtables.
const QUERY_INTERFACE: u32 = 0;
const GET_IDS_OF_NAMES: u32 = 5;
const INVOKE: u32 = 6;
const NAVIGATE: u32 = 11;
const GET_LOCATION_NAME: u32 = 29;
const GET_LOCATION_URL: u32 = 30;
const GET_READY_STATE: u32 = 56;
const REFRESH: u32 = 12;
const CLOSE: u32 = 6;
const DO_VERB: u32 = 11;
const FIND_CONNECTION_POINT: u32 = 4;
const ADVISE: u32 = 5;
const UNADVISE_METHOD: u32 = 6;

const IMPORTS: [(&str, &[&str]); 5] = [
    ("OLE32.DLL", &["CoInitialize", "CoCreateInstance"]),
    (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "GetWindow",
            "SendMessageA",
            "UpdateWindow",
            "GetDC",
            "PeekMessageA",
            "DispatchMessageA",
        ],
    ),
    ("GDI32.DLL", &["GetPixel"]),
    ("KERNEL32.DLL", &["CreateFileA", "WriteFile", "CloseHandle"]),
    ("OLEAUT32.DLL", &["SysAllocString", "VariantClear"]),
];
const CO_INITIALIZE: usize = 0;
const CO_CREATE_INSTANCE: usize = 1;
const CREATE_WINDOW: usize = 2;
const GET_WINDOW: usize = 3;
const SEND_MESSAGE: usize = 4;
const UPDATE_WINDOW: usize = 5;
const GET_DC: usize = 6;
const PEEK_MESSAGE: usize = 7;
const DISPATCH_MESSAGE: usize = 8;
const GET_PIXEL: usize = 9;
const CREATE_FILE: usize = 10;
const WRITE_FILE: usize = 11;
const CLOSE_HANDLE: usize = 12;
const SYS_ALLOC_STRING: usize = 13;
const VARIANT_CLEAR: usize = 14;

const WM_LBUTTONDOWN: u32 = 0x201;
const RED: u32 = 0x0000FF;
const WHITE: u32 = 0xFFFFFF;

const BEFORE_NAVIGATE2: u32 = 250;
const NEW_WINDOW2: u32 = 251;
const PROPERTY_CHANGE: u32 = 112;
/// DWebBrowserEvents' NewWindow.
const NEW_WINDOW_V1: u32 = 107;
/// IWebBrowser2's Navigate, which the sink gets when it is the object
/// that NewWindow2 gave.
const NAVIGATE_DISPID: u32 = 104;
const NAVIGATE_COMPLETE2: u32 = 252;
const DOCUMENT_COMPLETE: u32 = 259;

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn guid(data: &mut [u8], offset: u32, d1: u32, d2: u16, d3: u16, d4: [u8; 8]) {
    put32(data, offset, d1);
    put(data, offset + 4, &d2.to_le_bytes());
    put(data, offset + 6, &d3.to_le_bytes());
    put(data, offset + 8, &d4);
}

/// The data of a program that navigates to `path`.
fn data(path: &str) -> Vec<u8> {
    let mut d = vec![0u8; DATA_SIZE];
    let com = [0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let tail = [0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2];
    guid(&mut d, CLSID_BROWSER, 0x8856_F961, 0x340A, 0x11D0, tail);
    let tail = [0x8A, 0x3E, 0x00, 0xC0, 0x4F, 0xC9, 0xE2, 0x6E];
    guid(&mut d, IID_BROWSER2, 0xD30C_1661, 0xCDAF, 0x11D0, tail);
    guid(&mut d, IID_OLE_OBJECT, 0x0000_0112, 0, 0, com);
    let tail = [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07];
    guid(&mut d, IID_CONTAINER, 0xB196_B284, 0xBAB4, 0x101A, tail);
    let tail = [0x92, 0x4A, 0x00, 0x20, 0xAF, 0xC7, 0xAC, 0x4D];
    guid(&mut d, IID_EVENTS2, 0x34A7_15A0, 0x6587, 0x11D0, tail);
    let tail = [0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B];
    guid(&mut d, IID_EVENTS1, 0xEAB2_2AC2, 0x30C1, 0x11CF, tail);
    put32(&mut d, FLAG_NEW_WINDOW, 3); // VT_I4
    put32(&mut d, FLAG_NEW_WINDOW + 8, 1); // navOpenInNewWindow
    put(&mut d, CLASS, b"STATIC\0");
    put32(&mut d, PATH, 2 * path.encode_utf16().count() as u32);
    put(&mut d, PATH + 4, &wide(path));
    put32(&mut d, RECT + 8, 600);
    put32(&mut d, RECT + 12, 400);
    put(&mut d, NAME_NAVIGATE, &wide("Navigate"));
    put(&mut d, NAME_URL, &wide("URL"));
    put(&mut d, X, &wide("X"));
    d
}

/// `text` as a BSTR at `at`, and a VARIANT at `var` that holds it.
fn bstr_variant(d: &mut [u8], var: u32, at: u32, text: &str) {
    put32(d, at, 2 * text.encode_utf16().count() as u32);
    put(d, at + 4, &wide(text));
    put32(d, var, 8); // VT_BSTR, its address set by `set_bstr`
}

/// Dispatch the messages that wait, as a program's message loop does:
/// the control sends most of a navigation's events from there.
fn pump(
    c: &mut Calls,
    a: &mut CodeAssembler,
    l: &super::win32_d3d_tests::Layout,
) -> Result<(), IcedError> {
    let mut again = a.create_label();
    let mut none = a.create_label();
    a.push(ebx)?;
    a.mov(ebx, 64)?;
    a.set_label(&mut again)?;
    let peek = [Arg::At(MSG), Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(1)];
    c.api(a, l, PEEK_MESSAGE, &peek)?;
    a.test(eax, eax)?;
    a.je(none)?;
    c.api(a, l, DISPATCH_MESSAGE, &[Arg::At(MSG)])?;
    a.set_label(&mut none)?;
    a.dec(ebx)?;
    a.jne(again)?;
    a.pop(ebx)
}

/// Keep EAX in the `n`th place of `KEPT`.
fn keep(
    a: &mut CodeAssembler,
    l: &super::win32_d3d_tests::Layout,
    n: u32,
) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(KEPT + 4 * n)), eax)
}

/// The code of the sink's methods, and its vtable set up for it. Its
/// Invoke logs each event, and does what `UNADVISE`, `GIVE_WINDOW`,
/// `CANCEL_AT`, `REPLACE`, `HANDLER_NAV`, `NEWWIN_NAV` and `PROP_NAV`
/// ask; its Release counts.
fn sink(a: &mut CodeAssembler, l: &super::win32_d3d_tests::Layout) -> Result<(), IcedError> {
    let mut start = a.create_label();
    let mut query = a.create_label();
    let mut count = a.create_label();
    let mut release = a.create_label();
    let mut invoke = a.create_label();
    a.jmp(start)?;

    // QueryInterface gives the one interface there is.
    a.set_label(&mut query)?;
    a.mov(eax, dword_ptr(esp + 12))?;
    a.mov(dword_ptr(eax), l.at(SINK) as i32)?;
    a.xor(eax, eax)?;
    a.ret_1(12)?;

    a.set_label(&mut count)?;
    a.mov(eax, 1)?;
    a.ret_1(4)?;

    a.set_label(&mut release)?;
    a.inc(dword_ptr(l.at(RELEASES)))?;
    a.mov(eax, 1)?;
    a.ret_1(4)?;

    // Invoke(this, dispid, riid, lcid, flags, params, result, excep, arg),
    // with ESI, EDI and EBX kept: the dispid is at ESP + 20, the
    // DISPPARAMS at ESP + 36.
    a.set_label(&mut invoke)?;
    let mut done = a.create_label();
    a.push(esi)?;
    a.push(edi)?;
    a.push(ebx)?;
    a.mov(edi, dword_ptr(l.at(EVENTS)))?;
    a.inc(dword_ptr(l.at(EVENTS)))?;
    a.imul_3(edi, edi, LOG_ENTRY as i32)?;
    a.add(edi, l.at(LOG) as i32)?;
    a.mov(eax, dword_ptr(esp + 20))?;
    a.mov(dword_ptr(edi), eax)?;
    a.mov(ebx, dword_ptr(esp + 36))?;

    // Unadvise, once.
    let mut kept = a.create_label();
    a.mov(eax, dword_ptr(l.at(UNADVISE)))?;
    a.test(eax, eax)?;
    a.je(kept)?;
    a.mov(dword_ptr(l.at(UNADVISE)), 0)?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(l.at(POINT)))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * UNADVISE_METHOD))?;
    a.set_label(&mut kept)?;

    a.mov(eax, dword_ptr(esp + 20))?;
    a.mov(esi, dword_ptr(ebx))?; // rgvarg, last argument first

    // PropertyChange: a navigation of a frame, when PROP_NAV asks.
    let mut not_property = a.create_label();
    a.cmp(eax, PROPERTY_CHANGE as i32)?;
    a.jne(not_property)?;
    a.cmp(dword_ptr(l.at(PROP_NAV)), 0)?;
    a.je(done)?;
    a.mov(dword_ptr(l.at(PROP_NAV)), 0)?;
    a.push(0)?;
    a.push(0)?;
    a.push(l.at(NEWWIN_TARGET) as i32)?;
    a.push(0)?;
    a.push(l.at(NEWWIN_URL + 4) as i32)?;
    a.mov(eax, dword_ptr(l.at(BROWSER)))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * NAVIGATE))?;
    a.jmp(done)?;
    a.set_label(&mut not_property)?;

    // NewWindow2: the sink in ppDisp, the second from the last.
    let mut not_window = a.create_label();
    a.cmp(eax, NEW_WINDOW2 as i32)?;
    a.jne(not_window)?;
    a.cmp(dword_ptr(l.at(GIVE_WINDOW)), 0)?;
    a.je(done)?;
    a.mov(ecx, dword_ptr(esi + 16 + 8))?;
    a.mov(dword_ptr(ecx), l.at(SINK) as i32)?;
    a.jmp(done)?;
    a.set_label(&mut not_window)?;

    // DWebBrowserEvents' NewWindow: Processed, the last, set, and a
    // navigation of a frame, when NEWWIN_NAV asks.
    let mut not_v1_window = a.create_label();
    a.cmp(eax, NEW_WINDOW_V1 as i32)?;
    a.jne(not_v1_window)?;
    a.cmp(dword_ptr(l.at(NEWWIN_NAV)), 0)?;
    a.je(done)?;
    a.mov(dword_ptr(l.at(NEWWIN_NAV)), 0)?;
    a.mov(ecx, dword_ptr(esi + 8))?;
    a.mov(word_ptr(ecx), -1)?;
    a.push(0)?;
    a.push(0)?;
    a.push(l.at(NEWWIN_TARGET) as i32)?;
    a.push(0)?;
    a.push(l.at(NEWWIN_URL + 4) as i32)?;
    a.mov(eax, dword_ptr(l.at(BROWSER)))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * NAVIGATE))?;
    a.jmp(done)?;
    a.set_label(&mut not_v1_window)?;

    // Navigate on the sink: its one argument, a BSTR, is logged.
    let mut copy = a.create_label();
    let mut not_navigate = a.create_label();
    a.cmp(eax, NAVIGATE_DISPID as i32)?;
    a.jne(not_navigate)?;
    a.cmp(dword_ptr(ebx + 8), 1)?;
    a.jne(done)?;
    a.cmp(word_ptr(esi), 8)?;
    a.jne(done)?;
    a.mov(esi, dword_ptr(esi + 8))?;
    a.push(0)?; // nothing to replace
    a.jmp(copy)?;
    a.set_label(&mut not_navigate)?;

    // The address of the others is the first but one, and BeforeNavigate2
    // has five after it, the others none.
    let mut first = a.create_label();
    a.cmp(eax, DOCUMENT_COMPLETE as i32)?;
    a.je(first)?;
    let mut not_complete = a.create_label();
    a.cmp(eax, NAVIGATE_COMPLETE2 as i32)?;
    a.jne(not_complete)?;
    a.mov(ecx, dword_ptr(esi + 16 + 8))?;
    a.mov(dword_ptr(l.at(LAST_DISP)), ecx)?;
    a.mov(dword_ptr(edi + DISP), ecx)?;
    a.jmp(first)?;
    a.set_label(&mut not_complete)?;
    a.cmp(eax, BEFORE_NAVIGATE2 as i32)?;
    a.jne(done)?;
    // Cancel, and a navigation to a new window, when HANDLER_NAV asks.
    let mut no_nav = a.create_label();
    a.cmp(dword_ptr(l.at(HANDLER_NAV)), 0)?;
    a.je(no_nav)?;
    a.mov(dword_ptr(l.at(HANDLER_NAV)), 0)?;
    a.mov(ecx, dword_ptr(esi + 8))?;
    a.mov(word_ptr(ecx), -1)?;
    a.push(0)?;
    a.push(0)?;
    a.push(0)?;
    a.push(l.at(FLAG_NEW_WINDOW) as i32)?;
    a.push(l.at(TEXT + 4) as i32)?;
    a.mov(eax, dword_ptr(l.at(BROWSER)))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * NAVIGATE))?;
    a.mov(ecx, dword_ptr(l.at(EVENTS)))?;
    a.inc(dword_ptr(l.at(EVENTS)))?;
    a.imul_3(ecx, ecx, LOG_ENTRY as i32)?;
    a.add(ecx, l.at(LOG) as i32)?;
    a.mov(dword_ptr(ecx), RETURNED as i32)?;
    a.mov(dword_ptr(ecx + 4), 0)?;
    a.set_label(&mut no_nav)?;
    // Cancel, the last, when CANCEL_AT counts down to it.
    let mut no_cancel = a.create_label();
    a.cmp(dword_ptr(l.at(CANCEL_AT)), 0)?;
    a.je(no_cancel)?;
    a.dec(dword_ptr(l.at(CANCEL_AT)))?;
    a.jne(no_cancel)?;
    a.mov(ecx, dword_ptr(esi + 8))?;
    a.mov(word_ptr(ecx), -1)?;
    a.set_label(&mut no_cancel)?;
    // Flags, the fifth from the last.
    let mut not_byref = a.create_label();
    a.movzx(ecx, word_ptr(esi + 4 * 16))?;
    a.mov(dword_ptr(edi + FLAGS), ecx)?;
    a.cmp(ecx, 0x400C)?; // VT_BYREF | VT_VARIANT
    a.jne(not_byref)?;
    a.mov(eax, dword_ptr(esi + 4 * 16 + 8))?;
    a.movzx(ecx, word_ptr(eax))?;
    a.mov(dword_ptr(edi + FLAGS + 4), ecx)?;
    a.mov(ecx, dword_ptr(eax + 8))?;
    a.mov(dword_ptr(edi + FLAGS + 8), ecx)?;
    a.set_label(&mut not_byref)?;
    a.add(esi, 5 * 16)?;
    a.set_label(&mut first)?;
    a.mov(esi, dword_ptr(esi + 8))?; // the VARIANT it points to
    a.push(esi)?; // to replace
    a.mov(esi, dword_ptr(esi + 8))?; // that one's BSTR
    a.set_label(&mut copy)?;
    a.add(edi, 4)?;
    let mut more = a.create_label();
    a.set_label(&mut more)?;
    a.mov(ax, word_ptr(esi))?;
    a.mov(word_ptr(edi), ax)?;
    a.add(esi, 2)?;
    a.add(edi, 2)?;
    a.test(ax, ax)?;
    a.jne(more)?;
    // The address replaced: what was there cleared, a new BSTR put in.
    a.pop(esi)?;
    a.test(esi, esi)?;
    a.je(done)?;
    a.cmp(dword_ptr(l.at(REPLACE)), 0)?;
    a.je(done)?;
    a.push(esi)?;
    a.call(l.import(VARIANT_CLEAR))?;
    a.push(l.at(X) as i32)?;
    a.call(l.import(SYS_ALLOC_STRING))?;
    a.mov(word_ptr(esi), 8)?; // VT_BSTR
    a.mov(dword_ptr(esi + 8), eax)?;
    a.set_label(&mut done)?;
    a.pop(ebx)?;
    a.pop(edi)?;
    a.pop(esi)?;
    a.xor(eax, eax)?;
    a.ret_1(36)?;

    a.set_label(&mut start)?;
    a.mov(dword_ptr(l.at(SINK)), l.at(SINK_VTABLE) as i32)?;
    for (i, method) in [query, count, release, count, count, count, invoke]
        .into_iter()
        .enumerate()
    {
        // 32-bit code can't take a label's address: a CALL over a jump to
        // the method leaves the jump's.
        let mut over = a.create_label();
        a.call(over)?;
        a.jmp(method)?;
        a.set_label(&mut over)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(SINK_VTABLE + 4 * i as u32)), eax)?;
    }
    Ok(())
}

/// Point the VARIANT at `var` to the BSTR whose length is at `at`.
fn set_bstr(
    a: &mut CodeAssembler,
    l: &super::win32_d3d_tests::Layout,
    var: u32,
    at: u32,
) -> Result<(), IcedError> {
    a.mov(dword_ptr(l.at(var + 8)), l.at(at + 4) as i32)
}

/// A program that hosts the control and then does what `then` adds. Its
/// calls up to then are the first `HOSTED`, and all give 0 but those that
/// return a window.
fn host_program(
    data: &[u8],
    then: impl FnOnce(
        &mut Calls,
        &mut CodeAssembler,
        &super::win32_d3d_tests::Layout,
    ) -> Result<(), IcedError>,
) -> (Vec<u8>, u32) {
    program(&IMPORTS, data, |a, l| {
        let mut c = Calls { next: 0 };
        sink(a, l)?;
        c.api(a, l, CO_INITIALIZE, &[Arg::I(0)])?;
        let create = [
            Arg::At(CLSID_BROWSER),
            Arg::I(0),
            Arg::I(1),
            Arg::At(IID_BROWSER2),
            Arg::At(BROWSER),
        ];
        c.api(a, l, CO_CREATE_INSTANCE, &create)?;
        let get = [Arg::At(IID_OLE_OBJECT), Arg::At(OLE_OBJECT)];
        c.com(a, l, BROWSER, QUERY_INTERFACE, &get)?;
        let get = [Arg::At(IID_CONTAINER), Arg::At(CONTAINER)];
        c.com(a, l, BROWSER, QUERY_INTERFACE, &get)?;
        let find = [Arg::At(IID_EVENTS2), Arg::At(POINT)];
        c.com(a, l, CONTAINER, FIND_CONNECTION_POINT, &find)?;
        let advise = [Arg::At(SINK), Arg::At(COOKIE)];
        c.com(a, l, POINT, ADVISE, &advise)?;
        // A visible popup window, 640 by 480.
        let window = [
            Arg::I(0),
            Arg::At(CLASS),
            Arg::I(0),
            Arg::I(0x9000_0000),
            Arg::I(0),
            Arg::I(0),
            Arg::I(640),
            Arg::I(480),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
        ];
        c.api(a, l, CREATE_WINDOW, &window)?;
        a.mov(dword_ptr(l.at(HOST)), eax)?;
        // OLEIVERB_INPLACEACTIVATE
        let verb = [
            Arg::I(-5i32 as u32),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::Val(HOST),
            Arg::At(RECT),
        ];
        c.com(a, l, OLE_OBJECT, DO_VERB, &verb)?;
        c.api(a, l, GET_WINDOW, &[Arg::Val(HOST), Arg::I(5)])?; // GW_CHILD
        a.mov(dword_ptr(l.at(CHILD)), eax)?;
        then(&mut c, a, l)?;
        a.mov(dword_ptr(l.at(CALLS)), c.next as i32)?;
        finish(a, l)
    })
}

const NAVIGATE_TO: fn(Arg) -> [Arg; 5] = |url| [url, Arg::I(0), Arg::I(0), Arg::I(0), Arg::I(0)];

/// The program run on Windows 98 SE under `locale`, with `files` in its
/// drive's root.
fn run(
    test: &str,
    locale: Win32Locale,
    files: &[(&str, &str)],
    (exe, data): (Vec<u8>, u32),
) -> (Box<Cpu>, u32) {
    let base = PathBuf::from("target/test_win32_shdocvw").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), exe).unwrap();
    for (name, text) in files {
        fs::write(base.join(name), text).unwrap();
    }
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = WindowsVersion::Win98Se;
    cpu.bus.win32.locale = locale;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    run_until_done(&mut cpu, data);
    (cpu, data)
}

/// The 16-bit characters at `lin` up to their 0.
fn peek_wide(cpu: &Cpu, lin: u32) -> String {
    let mut units = Vec::new();
    for i in 0.. {
        let at = lin + 2 * i;
        let unit = (peek(cpu, at & !3) >> (8 * (at & 3))) as u16;
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

/// The events the sink got, with the address of those that have one.
fn events(cpu: &Cpu, data: u32) -> Vec<(u32, String)> {
    (0..peek(cpu, data + EVENTS))
        .map(|i| {
            let at = data + LOG + i * LOG_ENTRY;
            (peek(cpu, at), peek_wide(cpu, at + 4))
        })
        .collect()
}

/// A program goes to the page that `LocationURL` named. The page's name is
/// written in the system's code page there (the probe's `Stra%DFe.htm`),
/// and is read back in it: in 1252 it would name another file.
#[test]
fn a_program_goes_back_to_the_address_the_control_gave() {
    for (test, locale, path, ansi, url, name) in [
        (
            "address_western",
            Win32Locale::DeDe,
            "C:\\Stra\u{df}e.htm",
            &b"C:\\Stra\xDFe.htm\0"[..],
            "file:///C:/Stra%DFe.htm",
            "Stra\u{df}e",
        ),
        (
            "address_russian",
            Win32Locale::RuRu,
            "C:\\\u{418}\u{433}\u{440}\u{430}.htm",
            &b"C:\\\xC8\xE3\xF0\xE0.htm\0"[..],
            "file:///C:/%C8%E3%F0%E0.htm",
            "\u{418}\u{433}\u{440}\u{430}",
        ),
    ] {
        let page = b"<html><head><title>Found</title></head><body>x</body></html>";
        let mut d = data(path);
        put(&mut d, PATH_ANSI, ansi);
        put(&mut d, PAGE, page);
        let program = host_program(&d, |c, a, l| {
            // GENERIC_WRITE, CREATE_ALWAYS
            let create = [
                Arg::At(PATH_ANSI),
                Arg::I(0x4000_0000),
                Arg::I(0),
                Arg::I(0),
                Arg::I(2),
                Arg::I(0x80),
                Arg::I(0),
            ];
            c.api(a, l, CREATE_FILE, &create)?;
            a.mov(dword_ptr(l.at(FILE)), eax)?;
            let write = [
                Arg::Val(FILE),
                Arg::At(PAGE),
                Arg::I(page.len() as u32),
                Arg::At(WRITTEN),
                Arg::I(0),
            ];
            c.api(a, l, WRITE_FILE, &write)?;
            c.api(a, l, CLOSE_HANDLE, &[Arg::Val(FILE)])?;
            c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
            pump(c, a, l)?;
            c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])?;
            c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::Val(URL)))?;
            pump(c, a, l)?;
            c.com(a, l, BROWSER, GET_LOCATION_NAME, &[Arg::At(TITLE)])
        });
        let (cpu, data) = run(test, locale, &[], program);
        let r = results(&cpu, data, peek(&cpu, data + CALLS));
        assert_ne!(peek(&cpu, data + CHILD), 0, "{test}: no window: {r:X?}");
        assert_eq!(peek_wide(&cpu, peek(&cpu, data + URL)), url, "{test}");
        // LocationName is the file's name without its extension
        // (`events-win98se-86box.txt`, 1a): the page's title isn't it.
        let title = peek_wide(&cpu, peek(&cpu, data + TITLE));
        assert_eq!(title, name, "{test}: the page wasn't opened again");

        // The probe's first navigation: the events have the path as the
        // program gave it, in this order.
        let events = events(&cpu, data);
        let place = |id: u32| {
            let found = events.iter().position(|e| e.0 == id);
            found.unwrap_or_else(|| panic!("{test}: no event {id}: {events:?}"))
        };
        let (before, complete, document) = (
            place(BEFORE_NAVIGATE2),
            place(NAVIGATE_COMPLETE2),
            place(DOCUMENT_COMPLETE),
        );
        assert!(before < complete && complete < document, "{events:?}");
        for at in [before, complete, document] {
            assert_eq!(events[at].1, path, "{test}: event {}", events[at].0);
        }
        // Flags points to a VT_I4 of 0.
        let flags = data + LOG + before as u32 * LOG_ENTRY + FLAGS;
        let flags = [0, 4, 8].map(|at| peek(&cpu, flags + at));
        assert_eq!(flags, [0x400C, 3, 0], "{test}: BeforeNavigate2's Flags");
    }
}

/// A link of a frameset's menu opens its page in the frame that it
/// targets, also when nothing has been loaded there yet: the frameset
/// stays the control's page.
#[test]
fn a_link_opens_in_a_frame_that_has_no_page_yet() {
    for (test, frame) in [
        ("frame_no_src", "<frame name=main>"),
        ("frame_blank", "<frame name=main src=\"about:blank\">"),
        ("frame_missing", "<frame name=main src=\"nothere.htm\">"),
    ] {
        let index = format!(
            "<html><head><title>Frameset</title></head><frameset cols=\"200,*\">\
             <frame name=menu src=\"menu.htm\">{frame}</frameset></html>"
        );
        let files = [
            ("index.htm", index.as_str()),
            (
                "menu.htm",
                "<html><body><a href=\"page.htm\" target=\"main\">WWWWWWWW</a></body></html>",
            ),
            (
                "page.htm",
                "<html><head><title>Page</title></head><body bgcolor=\"#ff0000\"></body></html>",
            ),
        ];
        let program = host_program(&data("C:\\index.htm"), |c, a, l| {
            c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
            pump(c, a, l)?;
            c.api(a, l, GET_DC, &[Arg::Val(CHILD)])?;
            a.mov(dword_ptr(l.at(HDC)), eax)?;
            let pixel = [Arg::Val(HDC), Arg::I(400), Arg::I(200)];
            c.api(a, l, UPDATE_WINDOW, &[Arg::Val(CHILD)])?;
            c.api(a, l, GET_PIXEL, &pixel)?;
            a.mov(dword_ptr(l.at(PIXEL_BEFORE)), eax)?;
            // The menu's link, under its margins of 10 and 15.
            let click = [
                Arg::Val(CHILD),
                Arg::I(WM_LBUTTONDOWN),
                Arg::I(1),
                Arg::I(22 << 16 | 20),
            ];
            c.api(a, l, SEND_MESSAGE, &click)?;
            pump(c, a, l)?;
            c.api(a, l, UPDATE_WINDOW, &[Arg::Val(CHILD)])?;
            c.api(a, l, GET_PIXEL, &pixel)?;
            a.mov(dword_ptr(l.at(PIXEL_AFTER)), eax)?;
            c.com(a, l, BROWSER, GET_LOCATION_NAME, &[Arg::At(TITLE)])
        });
        let (cpu, data) = run(test, Win32Locale::EnUs, &files, program);
        let before = peek(&cpu, data + PIXEL_BEFORE);
        assert_eq!(before, WHITE, "{test}: the frame before the click");
        let title = peek_wide(&cpu, peek(&cpu, data + TITLE));
        // The file's name, not the frameset's title: LocationName is
        // that (`events-win98se-86box.txt`, 1h).
        assert_eq!(title, "index", "{test}: the link replaced the frameset");
        let after = peek(&cpu, data + PIXEL_AFTER);
        assert_eq!(after, RED, "{test}: the page isn't in the frame");
    }
}

/// The control's second navigation sends its events from the message
/// loop: Navigate returns first, with ReadyState READYSTATE_LOADING and
/// the old LocationURL (`events-win98se-86box.txt`, 1b). Each event goes
/// to every sink before the next (5): the same sink advised twice gets
/// each event twice in a row.
#[test]
fn a_later_navigation_sends_its_events_from_the_message_loop() {
    let files = [
        ("one.htm", "<html><body>1</body></html>"),
        ("two.htm", "<html><body>2</body></html>"),
    ];
    let mut d = data("C:\\one.htm");
    put32(&mut d, PATH + 0x80, 2 * 10);
    put(&mut d, PATH + 0x84, &wide("C:\\two.htm"));
    let program = host_program(&d, |c, a, l| {
        let advise = [Arg::At(SINK), Arg::At(COOKIE2)];
        c.com(a, l, POINT, ADVISE, &advise)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 0x84)))?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 1)?;
        c.com(a, l, BROWSER, GET_READY_STATE, &[Arg::At(KEPT + 8)])?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])?;
        pump(c, a, l)
    });
    let (cpu, data) = run("later_navigation", Win32Locale::EnUs, &files, program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    let events = events(&cpu, data);
    assert!(kept(0) > 0, "no events of the first navigation: {events:?}");
    assert_eq!(kept(1), kept(0), "events inside Navigate: {events:?}");
    assert_eq!(kept(2), 1, "ReadyState when Navigate returns");
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(
        url, "file:///C:/one.htm",
        "LocationURL when Navigate returns"
    );
    let later = &events[kept(1) as usize..];
    let before = later.iter().position(|e| e.0 == BEFORE_NAVIGATE2);
    let before = before.unwrap_or_else(|| panic!("no BeforeNavigate2: {later:?}"));
    assert_eq!(later[before].1, "C:\\two.htm");
    // Each event twice in a row, once for each advise.
    for pair in events.chunks(2) {
        assert!(
            pair.len() == 2 && pair[0] == pair[1],
            "an event to one sink only before the next: {events:?}"
        );
    }
}

/// IDispatch as Windows 98 SE gives it (`props-win98se-86box.txt`, 10):
/// a parameter's name has its place, a put without DISPID_PROPERTYPUT
/// named is DISP_E_PARAMNOTFOUND, and a put of LocationURL, which can
/// only be read, DISP_E_BADPARAMCOUNT.
#[test]
fn invoke_answers_as_windows_does() {
    let program = host_program(&data("C:\\x.htm"), |c, a, l| {
        a.mov(dword_ptr(l.at(NAMES)), l.at(NAME_NAVIGATE) as i32)?;
        a.mov(dword_ptr(l.at(NAMES + 4)), l.at(NAME_URL) as i32)?;
        let names = [
            Arg::At(IID_NULL),
            Arg::At(NAMES),
            Arg::I(2),
            Arg::I(0),
            Arg::At(IDS),
        ];
        c.com(a, l, BROWSER, GET_IDS_OF_NAMES, &names)?;
        keep(a, l, 0)?;
        // A VARIANT_BOOL of TRUE, and no named argument.
        a.mov(word_ptr(l.at(ARG)), 11)?;
        a.mov(word_ptr(l.at(ARG + 8)), -1)?;
        a.mov(dword_ptr(l.at(PARAMS)), l.at(ARG) as i32)?;
        a.mov(dword_ptr(l.at(PARAMS + 8)), 1)?;
        let invoke = |dispid: u32| {
            [
                Arg::I(dispid),
                Arg::At(IID_NULL),
                Arg::I(0),
                Arg::I(4),
                Arg::At(PARAMS),
                Arg::I(0),
                Arg::I(0),
                Arg::I(0),
            ]
        };
        c.com(a, l, BROWSER, INVOKE, &invoke(551))?; // Silent
        keep(a, l, 1)?;
        a.mov(dword_ptr(l.at(NAMED)), -3)?;
        a.mov(dword_ptr(l.at(PARAMS + 4)), l.at(NAMED) as i32)?;
        a.mov(dword_ptr(l.at(PARAMS + 12)), 1)?;
        c.com(a, l, BROWSER, INVOKE, &invoke(211))?; // LocationURL
        keep(a, l, 2)?;
        c.com(a, l, BROWSER, INVOKE, &invoke(551))?;
        keep(a, l, 3)
    });
    let (cpu, data) = run("invoke", Win32Locale::EnUs, &[], program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    assert_eq!(kept(0), 0, "GetIDsOfNames(Navigate, URL)");
    assert_eq!(
        [peek(&cpu, data + IDS), peek(&cpu, data + IDS + 4)],
        [104, 0]
    );
    assert_eq!(kept(1), 0x8002_0004, "a put without DISPID_PROPERTYPUT");
    assert_eq!(kept(2), 0x8002_000E, "a put of LocationURL");
    assert_eq!(kept(3), 0, "a put of Silent");
}

/// The address of each BeforeNavigate2, NavigateComplete2 and
/// DocumentComplete that the sink got.
fn addresses(events: &[(u32, String)]) -> Vec<&(u32, String)> {
    let carries = [BEFORE_NAVIGATE2, NAVIGATE_COMPLETE2, DOCUMENT_COMPLETE];
    events.iter().filter(|e| carries.contains(&e.0)).collect()
}

/// A sink that unadvises itself in an event doesn't keep the next sink
/// from getting that event: the same sink advised twice, its first advise
/// unadvised in the first event, gets that event twice and the others
/// once.
#[test]
fn a_sink_that_unadvises_leaves_the_next_its_event() {
    let files = [("one.htm", "<html><body>1</body></html>")];
    let program = host_program(&data("C:\\one.htm"), |c, a, l| {
        c.com(a, l, POINT, ADVISE, &[Arg::At(SINK), Arg::At(COOKIE2)])?;
        a.mov(eax, dword_ptr(l.at(COOKIE)))?;
        a.mov(dword_ptr(l.at(UNADVISE)), eax)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)
    });
    let (cpu, data) = run("unadvise", Win32Locale::EnUs, &files, program);
    let events = events(&cpu, data);
    assert!(events.len() > 3, "{events:?}");
    assert_eq!(events[0], events[1], "the second advise missed: {events:?}");
    assert_ne!(events[1].0, events[2].0, "{events:?}");
    let before = events.iter().filter(|e| e.0 == BEFORE_NAVIGATE2).count();
    assert_eq!(before, 1, "one advise is left: {events:?}");
}

/// What a program does while a later navigation's page is loading:
/// Refresh, a navigation of a frame, or one to a new window.
#[derive(Clone, Copy, Debug)]
enum WhileLoading {
    Refresh,
    Frame,
    NewWindow,
}

/// Refresh while a page loads stops its navigation, and ReadyState and
/// Busy become the shown page's again, as Stop leaves them. A navigation
/// of a frame or to a new window leaves it loading: the new page is
/// shown, with READYSTATE_COMPLETE.
#[test]
fn a_page_that_loads_ends_whatever_comes_in_between() {
    let index = "<html><head><title>Frameset</title></head><frameset cols=\"50%,50%\">\
                 <frame name=left src=\"l.htm\"><frame name=right src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
        ("two.htm", "<html><body>2</body></html>"),
        ("page.htm", "<html><body>P</body></html>"),
    ];
    for case in [
        WhileLoading::Refresh,
        WhileLoading::Frame,
        WhileLoading::NewWindow,
    ] {
        let mut d = data("C:\\index.htm");
        put32(&mut d, PATH + 0x80, 2 * 10);
        put(&mut d, PATH + 0x84, &wide("C:\\two.htm"));
        bstr_variant(&mut d, VARIANT1, TEXT, "right");
        bstr_variant(&mut d, VARIANT2, TEXT + 0x10, "page.htm");
        put32(&mut d, ARGS2, 3); // VT_I4 navOpenInNewWindow
        put32(&mut d, ARGS2 + 8, 1);
        let program = host_program(&d, |c, a, l| {
            set_bstr(a, l, VARIANT1, TEXT)?;
            c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
            pump(c, a, l)?;
            c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 0x84)))?;
            let page = Arg::Val(VARIANT2 + 8);
            set_bstr(a, l, VARIANT2, TEXT + 0x10)?;
            match case {
                WhileLoading::Refresh => c.com(a, l, BROWSER, REFRESH, &[])?,
                WhileLoading::Frame => {
                    let target = Arg::At(VARIANT1);
                    let args = [page, Arg::I(0), target, Arg::I(0), Arg::I(0)];
                    c.com(a, l, BROWSER, NAVIGATE, &args)?
                }
                WhileLoading::NewWindow => {
                    let args = [page, Arg::At(ARGS2), Arg::I(0), Arg::I(0), Arg::I(0)];
                    c.com(a, l, BROWSER, NAVIGATE, &args)?
                }
            }
            pump(c, a, l)?;
            pump(c, a, l)?;
            c.com(a, l, BROWSER, GET_READY_STATE, &[Arg::At(KEPT)])?;
            c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])
        });
        let test = format!("while_loading_{case:?}").to_lowercase();
        let (cpu, data) = run(&test, Win32Locale::EnUs, &files, program);
        let ready = peek(&cpu, data + KEPT);
        let url = peek_wide(&cpu, peek(&cpu, data + URL));
        let events = events(&cpu, data);
        assert_eq!(ready, 4, "{case:?}: ReadyState: {events:?}");
        let want = match case {
            WhileLoading::Refresh => "file:///C:/index.htm",
            _ => "file:///C:/two.htm",
        };
        assert_eq!(url, want, "{case:?}: {events:?}");
        if let WhileLoading::NewWindow = case {
            assert!(events.iter().any(|e| e.0 == NEW_WINDOW2), "{events:?}");
        }
    }
}

/// A sink that gives an object in NewWindow2's ppDisp, with Cancel
/// FALSE, has that object navigated to the address, and released.
#[test]
fn new_window2_navigates_the_object_a_sink_gives() {
    let files = [
        ("one.htm", "<html><body>1</body></html>"),
        ("page.htm", "<html><body>P</body></html>"),
    ];
    let mut d = data("C:\\one.htm");
    bstr_variant(&mut d, VARIANT2, TEXT, "page.htm");
    put32(&mut d, ARGS2, 3); // VT_I4 navOpenInNewWindow
    put32(&mut d, ARGS2 + 8, 1);
    put32(&mut d, GIVE_WINDOW, 1);
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, VARIANT2, TEXT)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(RELEASES)))?;
        keep(a, l, 0)?;
        let args = [
            Arg::Val(VARIANT2 + 8),
            Arg::At(ARGS2),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
        ];
        c.com(a, l, BROWSER, NAVIGATE, &args)?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(RELEASES)))?;
        keep(a, l, 1)?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])
    });
    let (cpu, data) = run("new_window_object", Win32Locale::EnUs, &files, program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    let events = events(&cpu, data);
    let window = events.iter().position(|e| e.0 == NEW_WINDOW2);
    let window = window.unwrap_or_else(|| panic!("no NewWindow2: {events:?}"));
    let navigated = &events[window + 1];
    assert_eq!(
        navigated,
        &(NAVIGATE_DISPID, "C:\\page.htm".to_string()),
        "{events:?}"
    );
    assert_eq!(kept(1) - kept(0), 1, "the object wasn't released once");
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(url, "file:///C:/one.htm", "the control itself navigated");
}

/// A navigation whose window goes (Close) while it waits for the message
/// loop goes on when the control is active again.
#[test]
fn a_navigation_goes_on_after_the_window_comes_back() {
    let files = [("one.htm", "<html><body>1</body></html>")];
    let program = host_program(&data("C:\\one.htm"), |c, a, l| {
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        c.com(a, l, OLE_OBJECT, CLOSE, &[Arg::I(1)])?; // OLECLOSE_NOSAVE
        pump(c, a, l)?;
        let verb = [
            Arg::I(-5i32 as u32),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
            Arg::Val(HOST),
            Arg::At(RECT),
        ];
        c.com(a, l, OLE_OBJECT, DO_VERB, &verb)?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_READY_STATE, &[Arg::At(KEPT)])
    });
    let (cpu, data) = run("window_back", Win32Locale::EnUs, &files, program);
    let events = events(&cpu, data);
    assert_eq!(peek(&cpu, data + KEPT), 4, "ReadyState: {events:?}");
    let complete = (DOCUMENT_COMPLETE, "C:\\one.htm".to_string());
    assert!(events.contains(&complete), "{events:?}");
}

/// The object that a frame's events carry is the frame's WebBrowser:
/// IWebBrowser2, with the frame's own LocationURL.
#[test]
fn a_frames_events_carry_its_web_browser() {
    let index = "<html><head><title>Frameset</title></head><frameset cols=\"50%,50%\">\
                 <frame name=left src=\"l.htm\"><frame name=right src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
    ];
    let program = host_program(&data("C:\\index.htm"), |c, a, l| {
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        let get = [Arg::At(IID_BROWSER2), Arg::At(FRAME_WB)];
        c.com(a, l, LAST_DISP, QUERY_INTERFACE, &get)?;
        keep(a, l, 0)?;
        c.com(a, l, FRAME_WB, GET_LOCATION_URL, &[Arg::At(URL)])?;
        keep(a, l, 1)?;
        c.com(a, l, FRAME_WB, GET_LOCATION_NAME, &[Arg::At(TITLE)])
    });
    let (cpu, data) = run("frame_object", Win32Locale::EnUs, &files, program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    let events = events(&cpu, data);
    let last = events.iter().rev().find(|e| e.0 == NAVIGATE_COMPLETE2);
    assert_eq!(
        last.map(|e| e.1.as_str()),
        Some("C:\\r.htm"),
        "the last NavigateComplete2 is the right frame's: {events:?}"
    );
    assert_eq!(kept(0), 0, "QueryInterface(IWebBrowser2)");
    assert_eq!(kept(1), 0, "get_LocationURL");
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(url, "file:///C:/r.htm");
    assert_eq!(peek_wide(&cpu, peek(&cpu, data + TITLE)), "r");
}

/// A sink that cancels one frame's BeforeNavigate2 stops that frame
/// alone: the frameset is shown, its other frame is read, and it is
/// complete.
#[test]
fn cancelling_a_frame_stops_only_that_frame() {
    let index = "<html><head><title>Frameset</title></head><frameset cols=\"50%,50%\">\
                 <frame name=left src=\"l.htm\"><frame name=right src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
    ];
    let mut d = data("C:\\index.htm");
    // The frameset's BeforeNavigate2 first, then the left frame's.
    put32(&mut d, CANCEL_AT, 2);
    let program = host_program(&d, |c, a, l| {
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_READY_STATE, &[Arg::At(KEPT)])?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])
    });
    let (cpu, data) = run("cancel_frame", Win32Locale::EnUs, &files, program);
    let events = events(&cpu, data);
    let got: Vec<_> = addresses(&events)
        .iter()
        .map(|e| (e.0, e.1.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (BEFORE_NAVIGATE2, "C:\\index.htm"),
            (BEFORE_NAVIGATE2, "C:\\l.htm"),
            (NAVIGATE_COMPLETE2, "C:\\index.htm"),
            (BEFORE_NAVIGATE2, "C:\\r.htm"),
            (NAVIGATE_COMPLETE2, "C:\\r.htm"),
            (DOCUMENT_COMPLETE, "C:\\r.htm"),
            (DOCUMENT_COMPLETE, "C:\\index.htm"),
        ]
    );
    assert_eq!(peek(&cpu, data + KEPT), 4, "ReadyState");
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(url, "file:///C:/index.htm");
}

/// A sink that changes the address it gets by reference, as VB's
/// `URL = LCase(URL)` does, frees the control's BSTR there: the next
/// sink still gets the address, in a BSTR of its own.
#[test]
fn each_sink_gets_its_own_address() {
    let files = [("one.htm", "<html><body>1</body></html>")];
    let mut d = data("C:\\one.htm");
    put32(&mut d, REPLACE, 1);
    let program = host_program(&d, |c, a, l| {
        c.com(a, l, POINT, ADVISE, &[Arg::At(SINK), Arg::At(COOKIE2)])?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)
    });
    let (cpu, data) = run("own_address", Win32Locale::EnUs, &files, program);
    let events = events(&cpu, data);
    let got = addresses(&events);
    assert_eq!(got.len(), 6, "{events:?}");
    for e in got {
        assert_eq!(e.1, "C:\\one.htm", "event {}: {events:?}", e.0);
    }
}

/// Invoke's Navigate takes its arguments by name: URL and
/// TargetFrameName named, in the order the program gives them.
#[test]
fn invoke_places_named_arguments() {
    let files = [("one.htm", "<html><body>1</body></html>")];
    let mut d = data("C:\\one.htm");
    // rgvarg: the URL, then TargetFrameName "_self", named 0 and 2.
    bstr_variant(&mut d, ARGS2, TEXT, "C:\\one.htm");
    bstr_variant(&mut d, ARGS2 + 16, TEXT + 0x20, "_self");
    put32(&mut d, NAMED2, 0);
    put32(&mut d, NAMED2 + 4, 2);
    put32(&mut d, PARAMS2 + 8, 2);
    put32(&mut d, PARAMS2 + 12, 2);
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, ARGS2, TEXT)?;
        set_bstr(a, l, ARGS2 + 16, TEXT + 0x20)?;
        a.mov(dword_ptr(l.at(PARAMS2)), l.at(ARGS2) as i32)?;
        a.mov(dword_ptr(l.at(PARAMS2 + 4)), l.at(NAMED2) as i32)?;
        let invoke = [
            Arg::I(NAVIGATE_DISPID),
            Arg::At(IID_NULL),
            Arg::I(0),
            Arg::I(1), // DISPATCH_METHOD
            Arg::At(PARAMS2),
            Arg::I(0),
            Arg::I(0),
            Arg::I(0),
        ];
        c.com(a, l, BROWSER, INVOKE, &invoke)?;
        keep(a, l, 0)?;
        pump(c, a, l)
    });
    let (cpu, data) = run("named_arguments", Win32Locale::EnUs, &files, program);
    assert_eq!(peek(&cpu, data + KEPT), 0, "Invoke(Navigate)");
    let events = events(&cpu, data);
    let before = events.iter().find(|e| e.0 == BEFORE_NAVIGATE2);
    assert_eq!(before.map(|e| e.1.as_str()), Some("C:\\one.htm"), "{events:?}");
}

/// The file is read once BeforeNavigate2 has come, from the message
/// loop (`events-win98se-86box.txt`, 1b): one written after Navigate
/// returns, before the messages are dispatched, is shown.
#[test]
fn the_page_is_read_after_before_navigate2() {
    let files = [("one.htm", "<html><body>1</body></html>")];
    let page = b"<html><head><title>New</title></head><body>n</body></html>";
    let mut d = data("C:\\one.htm");
    put32(&mut d, PATH + 0x80, 2 * 10);
    put(&mut d, PATH + 0x84, &wide("C:\\new.htm"));
    put(&mut d, PATH_ANSI, b"C:\\new.htm\0");
    put(&mut d, PAGE, page);
    let program = host_program(&d, |c, a, l| {
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 0x84)))?;
        // GENERIC_WRITE, CREATE_ALWAYS
        let create = [
            Arg::At(PATH_ANSI),
            Arg::I(0x4000_0000),
            Arg::I(0),
            Arg::I(0),
            Arg::I(2),
            Arg::I(0x80),
            Arg::I(0),
        ];
        c.api(a, l, CREATE_FILE, &create)?;
        a.mov(dword_ptr(l.at(FILE)), eax)?;
        let write = [
            Arg::Val(FILE),
            Arg::At(PAGE),
            Arg::I(page.len() as u32),
            Arg::At(WRITTEN),
            Arg::I(0),
        ];
        c.api(a, l, WRITE_FILE, &write)?;
        c.api(a, l, CLOSE_HANDLE, &[Arg::Val(FILE)])?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])?;
        c.com(a, l, BROWSER, GET_LOCATION_NAME, &[Arg::At(TITLE)])
    });
    let (cpu, data) = run("read_after_before", Win32Locale::EnUs, &files, program);
    let events = events(&cpu, data);
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(url, "file:///C:/new.htm", "{events:?}");
    assert_eq!(peek_wide(&cpu, peek(&cpu, data + TITLE)), "new");
}

/// Write the program's dword at `lin`, through its page tables.
fn poke(cpu: &mut Cpu, lin: u32, value: u32) {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    cpu.bus
        .write_32((pte & !0xFFF) as usize + (lin & 0xFFF) as usize, value);
}

/// A Navigate to a frame by its name right after a save state loads,
/// before the control has painted, goes to that frame: the frameset's
/// frames are known from the state, and no NewWindow2 comes. The other
/// frame stays one: a Navigate to it then goes to it too.
#[test]
fn a_frame_is_found_right_after_a_state_loads() {
    let index = "<html><head><title>Frameset</title></head><frameset cols=\"50%,50%\">\
                 <frame name=left src=\"l.htm\"><frame name=right src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
        ("page.htm", "<html><body>P</body></html>"),
        ("p2.htm", "<html><body>Q</body></html>"),
    ];
    // The program says it waits in `KEPT` 10, and goes on once `KEPT` 11
    // isn't 0.
    let (waiting, go) = (KEPT + 40, KEPT + 44);
    let mut d = data("C:\\index.htm");
    bstr_variant(&mut d, VARIANT1, TEXT, "right");
    bstr_variant(&mut d, VARIANT2, TEXT + 0x10, "page.htm");
    bstr_variant(&mut d, ARGS2, TEXT + 0x30, "left");
    bstr_variant(&mut d, ARGS2 + 0x10, TEXT + 0x40, "p2.htm");
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, VARIANT1, TEXT)?;
        set_bstr(a, l, VARIANT2, TEXT + 0x10)?;
        set_bstr(a, l, ARGS2, TEXT + 0x30)?;
        set_bstr(a, l, ARGS2 + 0x10, TEXT + 0x40)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        a.mov(dword_ptr(l.at(waiting)), 1)?;
        let mut spin = a.create_label();
        a.set_label(&mut spin)?;
        a.cmp(dword_ptr(l.at(go)), 0)?;
        a.je(spin)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        let target = Arg::At(VARIANT1);
        let args = [Arg::Val(VARIANT2 + 8), Arg::I(0), target, Arg::I(0), Arg::I(0)];
        c.com(a, l, BROWSER, NAVIGATE, &args)?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        let target = Arg::At(ARGS2);
        let args = [
            Arg::Val(ARGS2 + 0x18),
            Arg::I(0),
            target,
            Arg::I(0),
            Arg::I(0),
        ];
        c.com(a, l, BROWSER, NAVIGATE, &args)?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])
    });
    let base = PathBuf::from("target/test_win32_shdocvw").join("frame_after_load");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program.0).unwrap();
    for (name, text) in files {
        fs::write(base.join(name), text).unwrap();
    }
    let data = program.1;
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.bus.win32.version = WindowsVersion::Win98Se;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut batches = 0;
    loop {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        rust_dos::exec::run_batch(&mut cpu, &mut rust_dos::exec::NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(&cpu, data + waiting) == 1 {
            break;
        }
        batches += 1;
        assert!(batches < 400, "the program didn't get to its wait");
    }
    let state = rust_dos::savestate::machine::save(&cpu);
    rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
    poke(&mut cpu, data + go, 1);
    run_until_done(&mut cpu, data);
    let from = peek(&cpu, data + KEPT) as usize;
    let events = events(&cpu, data);
    let later = &events[from..];
    assert!(
        !later.iter().any(|e| e.0 == NEW_WINDOW2),
        "a frame's name opened a new window: {later:?}"
    );
    let got: Vec<_> = addresses(later).iter().map(|e| (e.0, e.1.as_str())).collect();
    assert_eq!(
        got,
        [
            (BEFORE_NAVIGATE2, "C:\\page.htm"),
            (NAVIGATE_COMPLETE2, "C:\\page.htm"),
            (DOCUMENT_COMPLETE, "C:\\page.htm"),
            (BEFORE_NAVIGATE2, "C:\\p2.htm"),
            (NAVIGATE_COMPLETE2, "C:\\p2.htm"),
            (DOCUMENT_COMPLETE, "C:\\p2.htm"),
        ],
        "{later:?}"
    );
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(url, "file:///C:/index.htm");
}

/// Invoke of a method that fails gives DISP_E_EXCEPTION, with the
/// method's error in EXCEPINFO's scode and the rest of it zero, as
/// `props-win98se-86box.txt` (14) has it for GoBack with no history and
/// Quit. PutProperty sends PropertyChange and succeeds.
#[test]
fn invoke_puts_a_failing_methods_error_in_excepinfo() {
    const EXCEP: u32 = 0x780;
    let mut d = data("C:\\x.htm");
    for i in 0..8 {
        put32(&mut d, EXCEP + 4 * i, 0xCCCC_CCCC);
    }
    put32(&mut d, EXCEP + 32, 0xCCCC_CCCC);
    // PutProperty("probe", 1): rgvarg holds the value first.
    put32(&mut d, ARGS2, 3);
    put32(&mut d, ARGS2 + 8, 1);
    bstr_variant(&mut d, ARGS2 + 16, TEXT, "probe");
    put32(&mut d, PARAMS2 + 8, 2);
    let program = host_program(&d, |c, a, l| {
        a.mov(dword_ptr(l.at(PARAMS2)), l.at(ARGS2) as i32)?;
        set_bstr(a, l, ARGS2 + 16, TEXT)?;
        let invoke = |dispid: u32, params: u32, excep: u32| {
            [
                Arg::I(dispid),
                Arg::At(IID_NULL),
                Arg::I(0),
                Arg::I(1), // DISPATCH_METHOD
                Arg::At(params),
                Arg::I(0),
                Arg::At(excep),
                Arg::I(0),
            ]
        };
        c.com(a, l, BROWSER, INVOKE, &invoke(100, PARAMS, EXCEP))?; // GoBack
        keep(a, l, 0)?;
        c.com(a, l, BROWSER, INVOKE, &invoke(300, PARAMS, EXCEP + 32))?; // Quit
        keep(a, l, 1)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 2)?;
        c.com(a, l, BROWSER, INVOKE, &invoke(302, PARAMS2, 0))?; // PutProperty
        keep(a, l, 3)
    });
    let (cpu, data) = run("invoke_excepinfo", Win32Locale::EnUs, &[], program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    assert_eq!(kept(0), 0x8002_0009, "GoBack with no history");
    let excep: Vec<u32> = (0..8).map(|i| peek(&cpu, data + EXCEP + 4 * i)).collect();
    assert_eq!(excep, [0, 0, 0, 0, 0, 0, 0, 0x8000_4005]);
    assert_eq!(kept(1), 0x8002_0009, "Quit");
    assert_eq!(peek(&cpu, data + EXCEP + 32 + 28), 0x8000_4005);
    assert_eq!(kept(3), 0, "PutProperty");
    let events = events(&cpu, data);
    assert_eq!(
        events[kept(2) as usize..].iter().map(|e| e.0).collect::<Vec<_>>(),
        [112],
        "PutProperty's PropertyChange, before it returns"
    );
}

/// `props-win98se-86box.txt` (14): GoBack with no page before, on a
/// control that has shown one, sends the Back and Forward states before
/// Invoke returns DISP_E_EXCEPTION.
#[test]
fn a_stuck_goback_sends_the_button_states_first() {
    const COMMAND_STATE_CHANGE: u32 = 105;
    const EXCEP: u32 = 0x780;
    let files = [("one.htm", "<html><body>1</body></html>")];
    let d = data("C:\\one.htm");
    let program = host_program(&d, |c, a, l| {
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        let go_back = [
            Arg::I(100),
            Arg::At(IID_NULL),
            Arg::I(0),
            Arg::I(1), // DISPATCH_METHOD
            Arg::At(PARAMS),
            Arg::I(0),
            Arg::At(EXCEP),
            Arg::I(0),
        ];
        c.com(a, l, BROWSER, INVOKE, &go_back)?;
        keep(a, l, 1)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 2)
    });
    let (cpu, data) = run("stuck_goback", Win32Locale::EnUs, &files, program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    assert_eq!(kept(1), 0x8002_0009, "DISP_E_EXCEPTION");
    assert_eq!(peek(&cpu, data + EXCEP + 28), 0x8000_4005, "scode");
    let events = events(&cpu, data);
    let ids: Vec<u32> = events[kept(0) as usize..kept(2) as usize]
        .iter()
        .map(|e| e.0)
        .collect();
    assert_eq!(ids, [COMMAND_STATE_CHANGE; 2]);
}

/// `events-win98se-86box.txt` (1h to 1o): a DWebBrowserEvents sink gets
/// a frame's FrameBeforeNavigate and FrameNavigateComplete, and NewWindow
/// after NewWindow2. A target names a frame letter for letter: "main"
/// opens a new window beside the frame "Main".
#[test]
fn frame_names_match_letter_for_letter() {
    const FRAME_BEFORE: u32 = 200;
    const FRAME_COMPLETE: u32 = 201;
    const NEW_WINDOW: u32 = NEW_WINDOW_V1;
    const POINT1: u32 = KEPT + 48;
    const COOKIE1: u32 = KEPT + 52;
    let index = "<html><head><title>F</title></head><frameset cols=\"50%,50%\">\
                 <frame name=\"Main\" src=\"l.htm\"><frame src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
        ("c.htm", "<html><body>C</body></html>"),
    ];
    let mut d = data("C:\\index.htm");
    put32(&mut d, TEXT, 2 * "C:\\c.htm".len() as u32);
    put(&mut d, TEXT + 4, &wide("C:\\c.htm"));
    bstr_variant(&mut d, VARIANT1, 0x780, "main");
    bstr_variant(&mut d, VARIANT2, 0x7A0, "Main");
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, VARIANT1, 0x780)?;
        set_bstr(a, l, VARIANT2, 0x7A0)?;
        let find = [Arg::At(IID_EVENTS1), Arg::At(POINT1)];
        c.com(a, l, CONTAINER, FIND_CONNECTION_POINT, &find)?;
        c.com(a, l, POINT1, ADVISE, &[Arg::At(SINK), Arg::At(COOKIE1)])?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        let to = |target: u32| {
            [
                Arg::At(TEXT + 4),
                Arg::I(0),
                Arg::At(target),
                Arg::I(0),
                Arg::I(0),
            ]
        };
        c.com(a, l, BROWSER, NAVIGATE, &to(VARIANT1))?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 1)?;
        c.com(a, l, BROWSER, NAVIGATE, &to(VARIANT2))?;
        pump(c, a, l)
    });
    let (cpu, data) = run("frame_names", Win32Locale::EnUs, &files, program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n) as usize;
    let events = events(&cpu, data);
    let ids = |from: usize, to: usize| events[from..to].iter().map(|e| e.0).collect::<Vec<_>>();
    let count = |v: &[u32], id: u32| v.iter().filter(|&&e| e == id).count();
    let load = ids(0, kept(0));
    assert_eq!(count(&load, FRAME_BEFORE), 2, "{load:?}");
    assert_eq!(count(&load, FRAME_COMPLETE), 2, "{load:?}");
    assert_eq!(count(&load, DOCUMENT_COMPLETE), 3, "no v1 DocumentComplete: {load:?}");
    let lower = ids(kept(0), kept(1));
    let window = lower.iter().position(|&e| e == NEW_WINDOW2);
    assert!(window.is_some(), "\"main\" opens a window: {lower:?}");
    assert_eq!(lower.get(window.unwrap() + 1), Some(&NEW_WINDOW), "{lower:?}");
    assert_eq!(count(&lower, BEFORE_NAVIGATE2), 0, "{lower:?}");
    let exact = ids(kept(1), events.len());
    assert_eq!(count(&exact, NEW_WINDOW2), 0, "{exact:?}");
    assert_eq!(count(&exact, BEFORE_NAVIGATE2), 1, "{exact:?}");
    assert_eq!(count(&exact, FRAME_BEFORE), 1, "{exact:?}");
}

/// `events-win98se-86box.txt` (1p): a sink that cancels BeforeNavigate2
/// and calls Navigate with navOpenInNewWindow gets NewWindow2 before that
/// call returns; then the page that is shown gets its DocumentComplete.
#[test]
fn a_new_window_from_a_handler_comes_before_the_call_returns() {
    let files = [
        ("one.htm", "<html><body>1</body></html>"),
        ("two.htm", "<html><body>2</body></html>"),
        ("new.htm", "<html><body>N</body></html>"),
    ];
    let mut d = data("C:\\one.htm");
    put32(&mut d, TEXT, 2 * "C:\\new.htm".len() as u32);
    put(&mut d, TEXT + 4, &wide("C:\\new.htm"));
    bstr_variant(&mut d, VARIANT1, 0x780, "C:\\two.htm");
    let program = host_program(&d, |c, a, l| {
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        a.mov(dword_ptr(l.at(HANDLER_NAV)), 1)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(0x780 + 4)))?;
        pump(c, a, l)
    });
    let (cpu, data) = run("handler_new_window", Win32Locale::EnUs, &files, program);
    let from = peek(&cpu, data + KEPT) as usize;
    let events = events(&cpu, data);
    let ids: Vec<u32> = events[from..].iter().map(|e| e.0).collect();
    let window = ids.iter().position(|&e| e == NEW_WINDOW2);
    let returned = ids.iter().position(|&e| e == RETURNED);
    assert!(window.is_some() && returned.is_some(), "{ids:?}");
    assert!(window < returned, "NewWindow2 in the call: {ids:?}");
    let before = ids.iter().position(|&e| e == BEFORE_NAVIGATE2);
    assert!(before.is_some() && before < window, "{ids:?}");
    let complete = events[from..].iter().find(|e| e.0 == DOCUMENT_COMPLETE);
    assert_eq!(complete.map(|e| e.1.as_str()), Some("C:\\one.htm"));
    assert!(!ids.contains(&NAVIGATE_COMPLETE2), "{ids:?}");
}

/// `fail-win98se-86box.txt` (8d): GoHome goes to the user's start page,
/// "http://www.msn.com" in a fresh Windows 98 SE's registry, with "/"
/// after the host in BeforeNavigate2, NavigateComplete2, DocumentComplete
/// and LocationURL.
#[test]
fn go_home_gives_the_start_page_a_root_path() {
    const GO_HOME: u32 = 9;
    let program = host_program(&data("C:\\x.htm"), |c, a, l| {
        c.com(a, l, BROWSER, GO_HOME, &[])?;
        keep(a, l, 0)?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])
    });
    let (cpu, data) = run("go_home", Win32Locale::EnUs, &[], program);
    assert_eq!(peek(&cpu, data + KEPT), 0, "GoHome");
    let events = events(&cpu, data);
    let got: Vec<_> = addresses(&events)
        .iter()
        .map(|e| (e.0, e.1.as_str()))
        .collect();
    let home = "http://www.msn.com/";
    assert_eq!(
        got,
        [
            (BEFORE_NAVIGATE2, home),
            (NAVIGATE_COMPLETE2, home),
            (DOCUMENT_COMPLETE, home),
        ]
    );
    assert_eq!(peek_wide(&cpu, peek(&cpu, data + URL)), home);
}

/// A BeforeNavigate2 sink that cancels and calls Navigate with
/// navOpenInNewWindow (`events-win98se-86box.txt`, 1p) gets NewWindow2 and
/// NewWindow inside that call. A NewWindow sink that sets Processed and
/// navigates a frame of the page that is shown there starts that frame's
/// navigation, which the control takes after the cancelled one: its
/// events come, and the control ends complete. The probes don't cover a
/// frame navigated from inside a cancelled navigation, so the order of
/// these events is the control's, not one seen on Windows.
#[test]
fn a_frame_navigated_inside_a_nested_new_window_goes_on() {
    const POINT1: u32 = KEPT + 48;
    const COOKIE1: u32 = KEPT + 52;
    let index = "<html><head><title>Frameset</title></head><frameset cols=\"50%,50%\">\
                 <frame name=left src=\"l.htm\"><frame name=right src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
        ("two.htm", "<html><body>2</body></html>"),
        ("new.htm", "<html><body>N</body></html>"),
        ("page.htm", "<html><body>P</body></html>"),
    ];
    let mut d = data("C:\\index.htm");
    put32(&mut d, TEXT, 2 * "C:\\new.htm".len() as u32);
    put(&mut d, TEXT + 4, &wide("C:\\new.htm"));
    bstr_variant(&mut d, VARIANT1, 0x780, "C:\\two.htm");
    put32(&mut d, NEWWIN_URL, 2 * "C:\\page.htm".len() as u32);
    put(&mut d, NEWWIN_URL + 4, &wide("C:\\page.htm"));
    bstr_variant(&mut d, NEWWIN_TARGET, NEWWIN_NAME, "right");
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, NEWWIN_TARGET, NEWWIN_NAME)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        let find = [Arg::At(IID_EVENTS1), Arg::At(POINT1)];
        c.com(a, l, CONTAINER, FIND_CONNECTION_POINT, &find)?;
        c.com(a, l, POINT1, ADVISE, &[Arg::At(SINK), Arg::At(COOKIE1)])?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        a.mov(dword_ptr(l.at(HANDLER_NAV)), 1)?;
        a.mov(dword_ptr(l.at(NEWWIN_NAV)), 1)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(0x780 + 4)))?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_READY_STATE, &[Arg::At(KEPT + 4)])?;
        c.com(a, l, BROWSER, GET_LOCATION_URL, &[Arg::At(URL)])
    });
    let (cpu, data) = run(
        "nested_new_window_frame",
        Win32Locale::EnUs,
        &files,
        program,
    );
    let from = peek(&cpu, data + KEPT) as usize;
    let events = events(&cpu, data);
    let later = &events[from..];
    let ids: Vec<u32> = later.iter().map(|e| e.0).collect();
    let window = ids.iter().position(|&e| e == NEW_WINDOW_V1);
    let returned = ids.iter().position(|&e| e == RETURNED);
    assert!(
        window.is_some() && window < returned,
        "NewWindow in the call: {ids:?}"
    );
    let got: Vec<_> = addresses(later)
        .iter()
        .map(|e| (e.0, e.1.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (BEFORE_NAVIGATE2, "C:\\two.htm"),
            (DOCUMENT_COMPLETE, "C:\\index.htm"),
            (BEFORE_NAVIGATE2, "C:\\page.htm"),
            (NAVIGATE_COMPLETE2, "C:\\page.htm"),
            (DOCUMENT_COMPLETE, "C:\\page.htm"),
        ],
        "{ids:?}"
    );
    assert_eq!(peek(&cpu, data + KEPT + 4), 4, "ReadyState");
    let url = peek_wide(&cpu, peek(&cpu, data + URL));
    assert_eq!(url, "file:///C:/index.htm");
}

const PUT_PROPERTY: u32 = 34;
const GET_PROPERTY: u32 = 35;

/// GetProperty gives a copy of what PutProperty stored under the name, as
/// exdisp.idl's IWebBrowserApp says: a new BSTR for a string, a number as
/// it was put, the last value put, a NULL BSTR as NULL, and VT_EMPTY
/// for a name with none. Windows wasn't probed for GetProperty; before, the control dropped
/// the value and GetProperty gave VT_EMPTY for every name.
#[test]
fn get_property_gives_what_put_property_stored() {
    const NAME_S: u32 = 0x900;
    const NAME_N: u32 = 0x920;
    const NAME_NONE: u32 = 0x940;
    const VALUE: u32 = 0x960;
    const NAME_Z: u32 = 0x980;
    const OUT_Z: u32 = 0x9E0;
    const OUT_S: u32 = 0x9A0;
    const OUT_N: u32 = 0x9B0;
    const OUT_NONE: u32 = 0x9C0;
    const OUT_INVOKE: u32 = 0x9D0;
    let mut d = data("C:\\x.htm");
    bstr_variant(&mut d, VARIANT1, NAME_S, "text");
    bstr_variant(&mut d, VARIANT2, NAME_N, "n");
    put32(&mut d, NAME_NONE, 2 * "none".len() as u32);
    put(&mut d, NAME_NONE + 4, &wide("none"));
    put32(&mut d, VALUE, 2 * "hello".len() as u32);
    put(&mut d, VALUE + 4, &wide("hello"));
    put32(&mut d, NAME_Z, 2);
    put(&mut d, NAME_Z + 4, &wide("z"));
    for out in [OUT_S, OUT_N, OUT_NONE, OUT_INVOKE, OUT_Z] {
        put32(&mut d, out, 0x0003); // VT_I4, which GetProperty replaces
        put32(&mut d, out + 8, 0xCCCC_CCCC);
    }
    // GetProperty("n") through Invoke: its one argument.
    put32(&mut d, PARAMS2 + 8, 1);
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, VARIANT2, NAME_N)?;
        a.mov(dword_ptr(l.at(PARAMS2)), l.at(VARIANT2) as i32)?;
        let put_string = [
            Arg::At(NAME_S + 4),
            Arg::I(8), // VT_BSTR
            Arg::I(0),
            Arg::At(VALUE + 4),
            Arg::I(0),
        ];
        c.com(a, l, BROWSER, PUT_PROPERTY, &put_string)?;
        keep(a, l, 0)?;
        for n in [42, 7] {
            let put_number = [Arg::At(NAME_N + 4), Arg::I(3), Arg::I(0), Arg::I(n), Arg::I(0)];
            c.com(a, l, BROWSER, PUT_PROPERTY, &put_number)?;
        }
        let put_null = [Arg::At(NAME_Z + 4), Arg::I(8), Arg::I(0), Arg::I(0), Arg::I(0)];
        c.com(a, l, BROWSER, PUT_PROPERTY, &put_null)?;
        let gets = [(NAME_S, OUT_S), (NAME_N, OUT_N), (NAME_NONE, OUT_NONE), (NAME_Z, OUT_Z)];
        for (name, out) in gets {
            c.com(a, l, BROWSER, GET_PROPERTY, &[Arg::At(name + 4), Arg::At(out)])?;
        }
        keep(a, l, 1)?;
        let get = [
            Arg::I(303),
            Arg::At(IID_NULL),
            Arg::I(0),
            Arg::I(1), // DISPATCH_METHOD
            Arg::At(PARAMS2),
            Arg::At(OUT_INVOKE),
            Arg::I(0),
            Arg::I(0),
        ];
        c.com(a, l, BROWSER, INVOKE, &get)?;
        keep(a, l, 2)
    });
    let (cpu, data) = run("get_property", Win32Locale::EnUs, &[], program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    assert_eq!([kept(0), kept(1), kept(2)], [0, 0, 0], "HRESULTs");
    let vt = |out: u32| peek(&cpu, data + out) & 0xFFFF;
    assert_eq!(vt(OUT_S), 8, "VT_BSTR");
    let copy = peek(&cpu, data + OUT_S + 8);
    assert_ne!(copy, data + VALUE + 4, "a copy of the BSTR");
    assert_eq!(peek_wide(&cpu, copy), "hello");
    assert_eq!(peek(&cpu, copy - 4), 10, "its length");
    assert_eq!((vt(OUT_N), peek(&cpu, data + OUT_N + 8)), (3, 7), "the last I4");
    assert_eq!(vt(OUT_NONE), 0, "VT_EMPTY");
    assert_eq!((vt(OUT_Z), peek(&cpu, data + OUT_Z + 8)), (8, 0), "a NULL BSTR");
    let invoked = (vt(OUT_INVOKE), peek(&cpu, data + OUT_INVOKE + 8));
    assert_eq!(invoked, (3, 7), "through Invoke");
}

/// A PropertyChange sink that navigates a frame, inside a PutProperty
/// that the program calls from outside any event: the frame's
/// navigation goes on, and its events come. Before, its steps were left
/// in the control's list after PutProperty's end, with nothing to take
/// them, so they never came. Windows wasn't probed for this; the control
/// takes the frame's first steps before PutProperty returns, as a sink's
/// navigation inside an event of its own navigation does.
#[test]
fn a_frame_navigated_inside_put_property_goes_on() {
    let index = "<html><head><title>Frameset</title></head><frameset cols=\"50%,50%\">\
                 <frame name=left src=\"l.htm\"><frame name=right src=\"r.htm\"></frameset></html>";
    let files = [
        ("index.htm", index),
        ("l.htm", "<html><body>L</body></html>"),
        ("r.htm", "<html><body>R</body></html>"),
        ("page.htm", "<html><body>P</body></html>"),
    ];
    let mut d = data("C:\\index.htm");
    put32(&mut d, NEWWIN_URL, 2 * "C:\\page.htm".len() as u32);
    put(&mut d, NEWWIN_URL + 4, &wide("C:\\page.htm"));
    bstr_variant(&mut d, NEWWIN_TARGET, NEWWIN_NAME, "right");
    put32(&mut d, TEXT, 2 * "p".len() as u32);
    put(&mut d, TEXT + 4, &wide("p"));
    let program = host_program(&d, |c, a, l| {
        set_bstr(a, l, NEWWIN_TARGET, NEWWIN_NAME)?;
        c.com(a, l, BROWSER, NAVIGATE, &NAVIGATE_TO(Arg::At(PATH + 4)))?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        a.mov(eax, dword_ptr(l.at(EVENTS)))?;
        keep(a, l, 0)?;
        a.mov(dword_ptr(l.at(PROP_NAV)), 1)?;
        let put_number = [Arg::At(TEXT + 4), Arg::I(3), Arg::I(0), Arg::I(1), Arg::I(0)];
        c.com(a, l, BROWSER, PUT_PROPERTY, &put_number)?;
        keep(a, l, 1)?;
        pump(c, a, l)?;
        pump(c, a, l)?;
        c.com(a, l, BROWSER, GET_READY_STATE, &[Arg::At(KEPT + 8)])
    });
    let (cpu, data) = run("put_property_frame", Win32Locale::EnUs, &files, program);
    let kept = |n: u32| peek(&cpu, data + KEPT + 4 * n);
    assert_eq!(kept(1), 0, "PutProperty");
    let events = events(&cpu, data);
    let later = &events[kept(0) as usize..];
    let ids: Vec<u32> = later.iter().map(|e| e.0).collect();
    assert_eq!(ids.first(), Some(&PROPERTY_CHANGE), "{ids:?}");
    let got: Vec<_> = addresses(later)
        .iter()
        .map(|e| (e.0, e.1.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (BEFORE_NAVIGATE2, "C:\\page.htm"),
            (NAVIGATE_COMPLETE2, "C:\\page.htm"),
            (DOCUMENT_COMPLETE, "C:\\page.htm"),
        ],
        "{ids:?}"
    );
    assert_eq!(kept(2), 4, "ReadyState");
}
