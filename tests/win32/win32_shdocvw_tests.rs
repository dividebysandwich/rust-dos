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
/// The events the sink got: each has its dispid, then its address. Of
/// BeforeNavigate2, `FLAGS` has the type of the Flags argument, and of the
/// VARIANT that it points to, and that one's value.
const LOG: u32 = 0x2000;
const LOG_ENTRY: u32 = 0x100;
const FLAGS: u32 = 0xF4;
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
const DO_VERB: u32 = 11;
const FIND_CONNECTION_POINT: u32 = 4;
const ADVISE: u32 = 5;

const IMPORTS: [(&str, &[&str]); 4] = [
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

const WM_LBUTTONDOWN: u32 = 0x201;
const RED: u32 = 0x0000FF;
const WHITE: u32 = 0xFFFFFF;

const BEFORE_NAVIGATE2: u32 = 250;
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
    put(&mut d, CLASS, b"STATIC\0");
    put32(&mut d, PATH, 2 * path.encode_utf16().count() as u32);
    put(&mut d, PATH + 4, &wide(path));
    put32(&mut d, RECT + 8, 600);
    put32(&mut d, RECT + 12, 400);
    put(&mut d, NAME_NAVIGATE, &wide("Navigate"));
    put(&mut d, NAME_URL, &wide("URL"));
    d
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

/// The code of the sink's methods, and its vtable set up for it.
fn sink(a: &mut CodeAssembler, l: &super::win32_d3d_tests::Layout) -> Result<(), IcedError> {
    let mut start = a.create_label();
    let mut query = a.create_label();
    let mut count = a.create_label();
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

    // Invoke(this, dispid, riid, lcid, flags, params, result, excep, arg).
    a.set_label(&mut invoke)?;
    let mut copy = a.create_label();
    let mut no_url = a.create_label();
    let mut first = a.create_label();
    a.push(esi)?;
    a.push(edi)?;
    a.mov(edi, dword_ptr(l.at(EVENTS)))?;
    a.inc(dword_ptr(l.at(EVENTS)))?;
    a.imul_3(edi, edi, LOG_ENTRY as i32)?;
    a.add(edi, l.at(LOG) as i32)?;
    a.mov(eax, dword_ptr(esp + 16))?;
    a.mov(dword_ptr(edi), eax)?;
    // The arguments are last first: the address is the first but one, and
    // BeforeNavigate2 has five after it, the others none.
    a.mov(esi, dword_ptr(esp + 32))?;
    a.mov(esi, dword_ptr(esi))?;
    a.cmp(eax, NAVIGATE_COMPLETE2 as i32)?;
    a.je(first)?;
    a.cmp(eax, DOCUMENT_COMPLETE as i32)?;
    a.je(first)?;
    a.cmp(eax, BEFORE_NAVIGATE2 as i32)?;
    a.jne(no_url)?;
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
    a.mov(esi, dword_ptr(esi + 8))?; // that one's BSTR
    a.add(edi, 4)?;
    a.set_label(&mut copy)?;
    a.mov(ax, word_ptr(esi))?;
    a.mov(word_ptr(edi), ax)?;
    a.add(esi, 2)?;
    a.add(edi, 2)?;
    a.test(ax, ax)?;
    a.jne(copy)?;
    a.set_label(&mut no_url)?;
    a.pop(edi)?;
    a.pop(esi)?;
    a.xor(eax, eax)?;
    a.ret_1(36)?;

    a.set_label(&mut start)?;
    a.mov(dword_ptr(l.at(SINK)), l.at(SINK_VTABLE) as i32)?;
    for (i, method) in [query, count, count, count, count, count, invoke]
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
