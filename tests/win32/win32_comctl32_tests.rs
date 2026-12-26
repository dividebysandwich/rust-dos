//! The built-in COMCTL32: its functions and its controls, called by
//! programs made here with rust-dos-pe's builder, their code assembled
//! with iced, as in win32_screen_tests.rs. Each program makes its calls
//! one after another, keeps what each returned in its data, and spins;
//! the test reads the results while the program is still there.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
    imports: &'static [(&'static str, &'static [&'static str])],
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }
}

// The data's layout.

/// The results of the calls, in order.
const RESULTS: u32 = 0x40;
const MAX_CALLS: u32 = 128;
const DONE: u32 = RESULTS + 4 * MAX_CALLS;
/// Where the strings and structures the tests put start.
const FREE: u32 = 0x400;
const DATA_SIZE: usize = 0x2000;
/// Where the timer procedure keeps the file dialog's folder list
/// (`Arg::Press`): its first items, FOLDER_SIZE bytes each.
const FOLDERS: u32 = 0x1C00;
const FOLDER_ITEMS: u32 = 4;
const FOLDER_SIZE: u32 = 0x40;
/// The folder list's id, and the message that gives an item's text.
const LST2: u32 = 0x0461;
const LB_GETTEXT: u32 = 0x0189;
/// Where the timer procedure keeps the text of the Explorer-style file
/// dialog's Look in box (`Arg::Press`), the ids of the box and of the
/// messages that give its selection and an item's text.
const LOOK_IN: u32 = 0x1B00;
const CMB2: u32 = 0x0471;
const CB_GETCURSEL: u32 = 0x0147;
const CB_GETLBTEXT: u32 = 0x0148;
/// Where the timer procedure keeps the text of the file dialog's file
/// type box (`Arg::Press`), empty when nothing in it is selected.
const FILE_TYPE: u32 = 0x1B80;
/// Where the timer procedure keeps what EM_GETSEL of the control with
/// the focus returned (`Arg::Press`).
const SELECTION: u32 = 0x1BF0;
const EM_GETSEL: u32 = 0x00B0;
/// Where the program's recording window procedure (`Arg::Recorder`)
/// keeps the number of WM_COMMAND messages it got, and the last one's
/// wParam and lParam.
const RECORD: u32 = 0x1A00;
/// How many WM_ACTIVATEAPP messages `Arg::Recorder` got.
const ACTIVATE_APPS: u32 = RECORD + 0xC;
const WM_ACTIVATEAPP: u32 = 0x001C;
/// How many OVER_MESSAGEs and WM_NCDESTROYs `Arg::Over` got.
const OVER_SEEN: u32 = 0x1BE0;
const OVER_GONE: u32 = 0x1BE4;
/// The call that puts `Arg::Over` over a window's procedure: it goes on
/// with what that call returned.
const OVER_AT: usize = 5;
const OVER_MESSAGE: u32 = 0x0464;
/// Where `Arg::Once` counts its calls, finds the name it types
/// (TYPED_SIZE bytes), and keeps the text of the message box it found,
/// BOX_SIZE bytes.
const TICKS: u32 = 0x1A40;
const TYPED: u32 = 0x1A44;
const TYPED_SIZE: usize = 0x3C;
const BOX_TEXT: u32 = 0x1A80;
const BOX_SIZE: u32 = 0x80;
const WM_COMMAND: u32 = 0x0111;
const WM_NCDESTROY: u32 = 0x0082;
/// The file dialog's file type box, and the message a hook gets first.
const CMB1: u32 = 0x0470;
const WM_INITDIALOG: u32 = 0x0110;

/// The imports every program has: the functions `Call::api` names.
const IMPORTS: &[(&str, &[&str])] = &[
    (
        "COMCTL32.DLL",
        &[
            "InitCommonControls",
            "InitCommonControlsEx",
            "DllGetVersion",
            "ImageList_Create",
            "ImageList_Destroy",
            "ImageList_GetImageCount",
            "ImageList_SetImageCount",
            "ImageList_GetIconSize",
            "ImageList_Remove",
            "CreateUpDownControl",
            "DPA_Create",
            "DPA_InsertPtr",
            "DPA_GetPtr",
            "DPA_Destroy",
            "CreateToolbarEx",
            "CreateStatusWindowA",
            "PropertySheetA",
            "CreatePropertySheetPageA",
            "DestroyPropertySheetPage",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "CreateWindowExA",
            "DestroyWindow",
            "SendMessageA",
            "GetWindowTextA",
            "SetWindowTextA",
            "GetClientRect",
            "GetWindowLongA",
        ],
    ),
    ("GDI32.DLL", &["CreateBitmap", "DeleteObject"]),
    (
        "COMDLG32.DLL",
        &[
            "GetOpenFileNameA",
            "GetSaveFileNameA",
            "GetOpenFileNameW",
            "GetFileTitleA",
            "CommDlgExtendedError",
            "PrintDlgA",
            "ChooseFontA",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "SetTimer",
            "GetActiveWindow",
            "PostMessageA",
            "SendDlgItemMessageA",
            "GetFocus",
            "GetParent",
            "GetDlgItem",
            "SetFocus",
        ],
    ),
    (
        "KERNEL32.DLL",
        &[
            "GetModuleHandleA",
            "InterlockedExchange",
            "FindResourceA",
            "LoadLibraryA",
            "LoadResource",
            "SizeofResource",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "CreateDialogIndirectParamA",
            "GetWindowRect",
            "GetDialogBaseUnits",
        ],
    ),
    (
        "GDI32.DLL",
        &[
            "CreateCompatibleDC",
            "SelectObject",
            "GetStockObject",
            "CreateFontA",
            "GetTextMetricsA",
            "GetTextExtentPoint32A",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "ValidateRect",
            "GetUpdateRect",
            "ShowWindow",
            "InvalidateRect",
            "SetWindowPos",
            "GetDC",
            "UpdateWindow",
            "WindowFromPoint",
            "ChildWindowFromPointEx",
            "RedrawWindow",
        ],
    ),
    ("GDI32.DLL", &["PatBlt", "GetPixel"]),
    ("KERNEL32.DLL", &["GlobalLock"]),
    ("GDI32.DLL", &["GetDeviceCaps"]),
    ("WINSPOOL.DRV", &["EnumPrintersA"]),
    ("KERNEL32.DLL", &["GetLastError"]),
    (
        "WINSPOOL.DRV",
        &["OpenPrinterA", "ClosePrinter", "DocumentPropertiesA"],
    ),
    (
        "USER32.DLL",
        &[
            "RegisterClassA",
            "DefWindowProcA",
            "SetKeyboardState",
            "GetCaretPos",
            "EnableWindow",
            "GetKeyNameTextA",
        ],
    ),
    ("USER32.DLL", &["GetDlgItemTextA"]),
    ("GDI32.DLL", &["GetObjectA"]),
    ("COMCTL32.DLL", &["ImageList_Add", "ImageList_Draw"]),
    (
        "GDI32.DLL",
        &["CreateDIBSection", "SetPixel", "DeleteDC", "GetDIBits"],
    ),
    (
        "COMCTL32.DLL",
        &[
            "ImageList_GetImageInfo",
            "ImageList_AddMasked",
            "ImageList_SetImageCount",
            "ImageList_Duplicate",
            "ImageList_SetIconSize",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "SetActiveWindow",
            "PostQuitMessage",
            "PeekMessageA",
            "GetMessageA",
            "SetWindowLongA",
            "GetDlgCtrlID",
            "GetWindowTextLengthA",
        ],
    ),
];

/// The import slot of `name`.
fn import(l: &Layout, name: &str) -> AsmMemoryOperand {
    let index = l
        .imports
        .iter()
        .flat_map(|(_, names)| names.iter())
        .position(|n| *n == name)
        .unwrap_or_else(|| panic!("{name} isn't imported"));
    dword_ptr(l.iat[index] as u64)
}

/// An argument a program passes.
#[derive(Clone, Copy, Debug)]
enum Arg {
    /// A value.
    I(u32),
    /// The address of the data's byte at an offset.
    At(u32),
    /// What the call of this index returned.
    Res(usize),
    /// The program's timer procedure, which presses OK in the active
    /// window: what ends a modal dialog. Before that it keeps the first
    /// items of the file dialog's folder list, if the window has one, at
    /// FOLDERS, and the selection of the control with the focus at
    /// SELECTION.
    Press,
    /// The program's other timer procedure, which keeps what `Press`
    /// keeps, then presses Cancel in the active window.
    Cancel,
    /// The dword at an offset of the data.
    Mem(u32),
    /// The program's file dialog hook procedure, which in WM_INITDIALOG
    /// gives the focus to the file type box (cmb1) of the dialog it is
    /// in, and returns 0 for every message.
    Hook,
    /// The program's timer procedure that picks the drive shown in the
    /// old-style file dialog's drive box again (CBN_SELCHANGE), keeps the
    /// File name box's text at NAME, then presses OK.
    Drive,
    /// As `Drive`, with a double click on the folder list's first folder
    /// (LBN_DBLCLK) in place of the drive, and the colours of the folder
    /// selected then at HIGHLIGHT.
    Folder,
    /// As `Folder`, with the first folder only selected (LBN_SELCHANGE).
    Select,
    /// As `Folder`, with OK while the folder list has the focus in
    /// place of the double click, as Enter there gives it.
    Enter,
    /// As `Enter`, with the folder selected as an arrow key selects it,
    /// with LBN_SELCHANGE.
    Arrow,
    /// As `Drive`, with only the focus on the folder list (LBN_SETFOCUS).
    Look,
    /// The program's timer procedure that the first time puts the text at
    /// TYPED in the active window's File name box and presses OK, then
    /// keeps the text of the active window's item
    /// 0xFFFF (a message box's) at BOX_TEXT, and presses Cancel in it
    /// each time after: a file dialog that shows an error ends with
    /// Cancel once the box is closed.
    Once,
    /// The program's timer procedure that sends the Font dialog its
    /// messages (`timer_font`), then presses OK.
    Font,
    /// As `Font`, with IDABORT in place of OK.
    FontAbort,
    /// The program's window procedure that counts the WM_COMMAND messages
    /// it gets and keeps the last one's wParam and lParam at RECORD, and
    /// passes every message on to DefWindowProcA.
    Recorder,
    /// A window procedure that goes over another's (`OVER_AT`). It counts
    /// its OVER_MESSAGEs and WM_NCDESTROYs, and passes no more on after
    /// eight of the first.
    Over,
}

/// A call a program makes: the function's name and its arguments.
struct Call(&'static str, Vec<Arg>);

fn call(name: &'static str, args: &[Arg]) -> Call {
    Call(name, args.to_vec())
}

/// Where `Arg::Drive` and the picks after it keep the File name box's text,
/// and the folder list's selection (LB_GETCURSEL).
const NAME: u32 = 0x1980;
const FOLDER_SELECTED: u32 = 0x19C0;
/// Where `Arg::Folder` keeps three colours of the folder list's selected
/// item: with the focus elsewhere, in the list, then elsewhere again.
const HIGHLIGHT: u32 = 0x19C4;
/// The File name box's id.
const EDT1: u32 = 0x0480;

/// A timer procedure at `at` that, with `select`, first selects the
/// folder list's first item (as a double click on it does), with `arrow`
/// sends the LBN_SELCHANGE of that too, with `focus` puts the focus on
/// the folder list, then sends the active window the WM_COMMAND of
/// `control` with `notify`, keeps the File name box's text at NAME, with
/// `select` the colours of the selection at HIGHLIGHT too, then presses
/// OK.
fn timer_pick(
    l: &Layout,
    at: u32,
    control: u32,
    notify: u32,
    select: Option<u32>,
    focus: bool,
    arrow: bool,
) -> Vec<u8> {
    let mut a = CodeAssembler::new(32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "GetActiveWindow")).unwrap();
    a.mov(ebx, eax).unwrap();
    if let Some(message) = select {
        for value in [0, 0, message as i32, LST2 as i32] {
            a.push(value).unwrap();
        }
        a.push(ebx).unwrap();
        a.call(import(l, "SendDlgItemMessageA")).unwrap();
    }
    if arrow {
        // WM_COMMAND of LBN_SELCHANGE from the folder list.
        a.push(0).unwrap();
        a.push((1 << 16 | LST2) as i32).unwrap();
        a.push(WM_COMMAND as i32).unwrap();
        a.push(ebx).unwrap();
        a.call(import(l, "SendMessageA")).unwrap();
    }
    if focus {
        a.push(LST2 as i32).unwrap();
        a.push(ebx).unwrap();
        a.call(import(l, "GetDlgItem")).unwrap();
        a.push(eax).unwrap();
        a.call(import(l, "SetFocus")).unwrap();
    }
    a.push(control as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "GetDlgItem")).unwrap();
    a.push(eax).unwrap();
    a.push((notify << 16 | control) as i32).unwrap();
    a.push(WM_COMMAND as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SendMessageA")).unwrap();
    // WM_GETTEXT.
    a.push(l.at(NAME) as i32).unwrap();
    a.push(0x40).unwrap();
    a.push(0x000D).unwrap();
    a.push(EDT1 as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SendDlgItemMessageA")).unwrap();
    // LB_GETCURSEL.
    for value in [0, 0, 0x0188, LST2 as i32] {
        a.push(value).unwrap();
    }
    a.push(ebx).unwrap();
    a.call(import(l, "SendDlgItemMessageA")).unwrap();
    a.mov(dword_ptr(l.at(FOLDER_SELECTED)), eax).unwrap();
    if select.is_some() {
        // A pixel of the folder list's first item, which is selected,
        // painted with the focus elsewhere, in the list, then elsewhere
        // again (HIGHLIGHT).
        a.push(esi).unwrap();
        a.push(edi).unwrap();
        a.push(LST2 as i32).unwrap();
        a.push(ebx).unwrap();
        a.call(import(l, "GetDlgItem")).unwrap();
        a.mov(esi, eax).unwrap();
        a.push(esi).unwrap();
        a.call(import(l, "GetDC")).unwrap();
        a.mov(edi, eax).unwrap();
        for (i, focus) in [None, Some(LST2), Some(EDT1)].into_iter().enumerate() {
            if let Some(control) = focus {
                a.push(control as i32).unwrap();
                a.push(ebx).unwrap();
                a.call(import(l, "GetDlgItem")).unwrap();
                a.push(eax).unwrap();
                a.call(import(l, "SetFocus")).unwrap();
            }
            a.push(esi).unwrap();
            a.call(import(l, "UpdateWindow")).unwrap();
            a.push(8).unwrap();
            a.push(80).unwrap();
            a.push(edi).unwrap();
            a.call(import(l, "GetPixel")).unwrap();
            a.mov(dword_ptr(l.at(HIGHLIGHT + 4 * i as u32)), eax)
                .unwrap();
        }
        a.pop(edi).unwrap();
        a.pop(esi).unwrap();
    }
    a.push(0).unwrap();
    a.push(1).unwrap();
    a.push(WM_COMMAND as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "PostMessageA")).unwrap();
    a.pop(ebx).unwrap();
    a.ret_1(16).unwrap();
    a.assemble(at as u64).unwrap()
}

/// A timer procedure at `at`, which keeps the first items of the file
/// dialog's folder list (or of the Explorer-style dialog's file list) at
/// FOLDERS, its Look in box at LOOK_IN, its file type box at FILE_TYPE
/// and the selection of the control with the focus at SELECTION, then
/// sends the active window the WM_COMMAND of the button `command`: 1 for
/// OK, 2 for Cancel.
fn timer(l: &Layout, at: u32, command: u32) -> Vec<u8> {
    let mut a = CodeAssembler::new(32).unwrap();
    a.call(import(l, "GetActiveWindow")).unwrap();
    a.push(ebx).unwrap();
    a.mov(ebx, eax).unwrap();
    for i in 0..FOLDER_ITEMS {
        a.push(l.at(FOLDERS + FOLDER_SIZE * i) as i32).unwrap();
        a.push(i as i32).unwrap();
        a.push(LB_GETTEXT as i32).unwrap();
        a.push(LST2 as i32).unwrap();
        a.push(ebx).unwrap();
        a.call(import(l, "SendDlgItemMessageA")).unwrap();
    }
    a.push(l.at(LOOK_IN) as i32).unwrap();
    a.push(0).unwrap();
    a.push(0).unwrap();
    a.push(CB_GETCURSEL as i32).unwrap();
    a.push(CMB2 as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SendDlgItemMessageA")).unwrap();
    a.push(eax).unwrap();
    a.push(CB_GETLBTEXT as i32).unwrap();
    a.push(CMB2 as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SendDlgItemMessageA")).unwrap();
    a.push(l.at(FILE_TYPE) as i32).unwrap();
    a.push(0).unwrap();
    a.push(0).unwrap();
    a.push(CB_GETCURSEL as i32).unwrap();
    a.push(CMB1 as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SendDlgItemMessageA")).unwrap();
    a.push(eax).unwrap();
    a.push(CB_GETLBTEXT as i32).unwrap();
    a.push(CMB1 as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SendDlgItemMessageA")).unwrap();
    a.call(import(l, "GetFocus")).unwrap();
    a.push(0).unwrap();
    a.push(0).unwrap();
    a.push(EM_GETSEL as i32).unwrap();
    a.push(eax).unwrap();
    a.call(import(l, "SendMessageA")).unwrap();
    a.mov(dword_ptr(l.at(SELECTION)), eax).unwrap();
    a.mov(eax, ebx).unwrap();
    a.pop(ebx).unwrap();
    a.push(0).unwrap();
    a.push(command as i32).unwrap();
    a.push(0x111).unwrap();
    a.push(eax).unwrap();
    a.call(import(l, "PostMessageA")).unwrap();
    a.ret_1(16).unwrap();
    a.assemble(at as u64).unwrap()
}

/// The timer procedure of `Arg::Once`, at `at`.
fn timer_once(l: &Layout, at: u32) -> Vec<u8> {
    let mut a = CodeAssembler::new(32).unwrap();
    let mut later = a.create_label();
    let mut cancel = a.create_label();
    let mut post = a.create_label();
    a.push(ebx).unwrap();
    a.call(import(l, "GetActiveWindow")).unwrap();
    a.mov(ebx, eax).unwrap();
    a.inc(dword_ptr(l.at(TICKS))).unwrap();
    a.cmp(dword_ptr(l.at(TICKS)), 1).unwrap();
    a.jne(later).unwrap();
    a.push(l.at(TYPED) as i32).unwrap();
    a.push(EDT1 as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "GetDlgItem")).unwrap();
    a.push(eax).unwrap();
    a.call(import(l, "SetWindowTextA")).unwrap();
    a.mov(eax, 1u32).unwrap();
    a.jmp(post).unwrap();
    a.set_label(&mut later).unwrap();
    a.cmp(dword_ptr(l.at(TICKS)), 2).unwrap();
    a.jne(cancel).unwrap();
    a.push(BOX_SIZE as i32).unwrap();
    a.push(l.at(BOX_TEXT) as i32).unwrap();
    a.push(0xFFFF).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "GetDlgItemTextA")).unwrap();
    a.set_label(&mut cancel).unwrap();
    a.mov(eax, 2u32).unwrap();
    a.set_label(&mut post).unwrap();
    a.push(0).unwrap();
    a.push(eax).unwrap();
    a.push(WM_COMMAND as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "PostMessageA")).unwrap();
    a.pop(ebx).unwrap();
    a.ret_1(16).unwrap();
    a.assemble(at as u64).unwrap()
}

/// The timer procedure of `Arg::Font`, or of `Arg::FontAbort`, whose button
/// is `button`, at `at`: it stores a value of its
/// own in DWL_USER of the Font dialog, gives the LOGFONTA the dialog was
/// started with another character set, sends the dialog
/// WM_CHOOSEFONT_SETLOGFONT with the LOGFONTA at FONT_SET and
/// WM_CHOOSEFONT_SETFLAGS with FONT_FLAGS, whose answer it keeps at
/// FONT_ANSWER, then presses the button.
fn timer_font(l: &Layout, at: u32, button: i32) -> Vec<u8> {
    const DWL_USER: i32 = 8;
    let mut a = CodeAssembler::new(32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "GetActiveWindow")).unwrap();
    a.mov(ebx, eax).unwrap();
    a.push(1).unwrap();
    a.push(DWL_USER).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "SetWindowLongA")).unwrap();
    // lfItalic to lfCharSet, which becomes HEBREW_CHARSET.
    a.mov(dword_ptr(l.at(FONT + LF_ITALIC)), 0xB100_0001u32)
        .unwrap();
    for (msg, lp) in [
        (WM_CHOOSEFONT_SETLOGFONT, l.at(FONT_SET)),
        (WM_CHOOSEFONT_SETFLAGS, FONT_FLAGS as u64),
    ] {
        a.push(lp as i32).unwrap();
        a.push(0).unwrap();
        a.push(msg as i32).unwrap();
        a.push(ebx).unwrap();
        a.call(import(l, "SendMessageA")).unwrap();
    }
    a.mov(dword_ptr(l.at(FONT_ANSWER)), eax).unwrap();
    a.push(0).unwrap();
    a.push(button).unwrap();
    a.push(WM_COMMAND as i32).unwrap();
    a.push(ebx).unwrap();
    a.call(import(l, "PostMessageA")).unwrap();
    a.pop(ebx).unwrap();
    a.ret_1(16).unwrap();
    a.assemble(at as u64).unwrap()
}

/// A program making `calls`, with `data` (DATA_SIZE bytes) and where its
/// data is.
fn program(data: &[u8], calls: &[Call]) -> (Vec<u8>, u32) {
    program_with(IMPORTS, data, calls)
}

/// A program making `calls`, as `program`, importing `imports` only.
fn program_with(
    imports: &'static [(&'static str, &'static [&'static str])],
    data: &[u8],
    calls: &[Call],
) -> (Vec<u8>, u32) {
    assert!(calls.len() as u32 <= MAX_CALLS);
    let mut b = Builder::exe(BASE);
    let lists: Vec<Vec<Imp>> = imports
        .iter()
        .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
        .collect();
    let dlls: Vec<(&str, &[Imp])> = imports
        .iter()
        .zip(&lists)
        .map(|((dll, _), list)| (*dll, list.as_slice()))
        .collect();
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let l = Layout {
        data: BASE + data_rva,
        iat,
        imports,
    };
    let code_rva = b.next_rva();
    // The timer procedures, first in the code: OK, then Cancel.
    let ok = BASE + code_rva;
    let mut code = timer(&l, ok, 1);
    let cancel = ok + code.len() as u32;
    code.extend(timer(&l, cancel, 2));
    let hook = ok + code.len() as u32;
    let mut a = CodeAssembler::new(32).unwrap();
    let mut done = a.create_label();
    a.cmp(dword_ptr(esp + 8), WM_INITDIALOG).unwrap();
    a.jne(done).unwrap();
    a.push(dword_ptr(esp + 4)).unwrap();
    a.call(import(&l, "GetParent")).unwrap();
    a.push(CMB1 as i32).unwrap();
    a.push(eax).unwrap();
    a.call(import(&l, "GetDlgItem")).unwrap();
    a.push(eax).unwrap();
    a.call(import(&l, "SetFocus")).unwrap();
    a.set_label(&mut done).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret_1(16).unwrap();
    code.extend(a.assemble(hook as u64).unwrap());
    let recorder = ok + code.len() as u32;
    let mut a = CodeAssembler::new(32).unwrap();
    let mut pass = a.create_label();
    a.cmp(dword_ptr(esp + 8), WM_COMMAND).unwrap();
    a.jne(pass).unwrap();
    a.inc(dword_ptr(l.at(RECORD))).unwrap();
    a.mov(eax, dword_ptr(esp + 12)).unwrap();
    a.mov(dword_ptr(l.at(RECORD + 4)), eax).unwrap();
    a.mov(eax, dword_ptr(esp + 16)).unwrap();
    a.mov(dword_ptr(l.at(RECORD + 8)), eax).unwrap();
    a.set_label(&mut pass).unwrap();
    let mut other = a.create_label();
    a.cmp(dword_ptr(esp + 8), WM_ACTIVATEAPP).unwrap();
    a.jne(other).unwrap();
    a.inc(dword_ptr(l.at(ACTIVATE_APPS))).unwrap();
    a.set_label(&mut other).unwrap();
    a.jmp(import(&l, "DefWindowProcA")).unwrap();
    code.extend(a.assemble(recorder as u64).unwrap());
    let over = ok + code.len() as u32;
    let mut a = CodeAssembler::new(32).unwrap();
    for (message, count) in [(OVER_MESSAGE, OVER_SEEN), (WM_NCDESTROY, OVER_GONE)] {
        let mut other = a.create_label();
        a.cmp(dword_ptr(esp + 8), message).unwrap();
        a.jne(other).unwrap();
        a.inc(dword_ptr(l.at(count))).unwrap();
        a.set_label(&mut other).unwrap();
        a.nop().unwrap();
    }
    let mut stop = a.create_label();
    a.cmp(dword_ptr(l.at(OVER_SEEN)), 8).unwrap();
    a.ja(stop).unwrap();
    a.jmp(dword_ptr(l.at(RESULTS + 4 * OVER_AT as u32)))
        .unwrap();
    a.set_label(&mut stop).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret_1(16).unwrap();
    code.extend(a.assemble(over as u64).unwrap());
    // CBN_SELCHANGE, LBN_DBLCLK, LBN_SELCHANGE, IDOK, IDOK after
    // LBN_SELCHANGE, and LBN_SETFOCUS; LB_SETCURSEL selects the first
    // folder, c:\.
    let drive = ok + code.len() as u32;
    code.extend(timer_pick(&l, drive, CMB2, 1, None, false, false));
    let folder = ok + code.len() as u32;
    code.extend(timer_pick(&l, folder, LST2, 2, Some(0x0186), false, false));
    let select = ok + code.len() as u32;
    code.extend(timer_pick(&l, select, LST2, 1, Some(0x0186), false, false));
    let enter = ok + code.len() as u32;
    code.extend(timer_pick(&l, enter, 1, 0, Some(0x0186), true, false));
    let arrow = ok + code.len() as u32;
    code.extend(timer_pick(&l, arrow, 1, 0, Some(0x0186), true, true));
    let look = ok + code.len() as u32;
    code.extend(timer_pick(&l, look, LST2, 4, None, false, false));
    let once = ok + code.len() as u32;
    code.extend(timer_once(&l, once));
    let font = ok + code.len() as u32;
    code.extend(timer_font(&l, font, 1));
    let font_abort = ok + code.len() as u32;
    code.extend(timer_font(&l, font_abort, 3));
    let main_rva = code_rva + code.len() as u32;
    let mut a = CodeAssembler::new(32).unwrap();
    for (i, Call(name, args)) in calls.iter().enumerate() {
        for arg in args.iter().rev() {
            match *arg {
                Arg::I(v) => a.push(v as i32).unwrap(),
                Arg::At(o) => a.push(l.at(o) as i32).unwrap(),
                Arg::Res(r) => a.push(dword_ptr(l.at(RESULTS + 4 * r as u32))).unwrap(),
                Arg::Press => a.push(ok as i32).unwrap(),
                Arg::Hook => a.push(hook as i32).unwrap(),
                Arg::Recorder => a.push(recorder as i32).unwrap(),
                Arg::Over => a.push(over as i32).unwrap(),
                Arg::Cancel => a.push(cancel as i32).unwrap(),
                Arg::Drive => a.push(drive as i32).unwrap(),
                Arg::Folder => a.push(folder as i32).unwrap(),
                Arg::Select => a.push(select as i32).unwrap(),
                Arg::Enter => a.push(enter as i32).unwrap(),
                Arg::Arrow => a.push(arrow as i32).unwrap(),
                Arg::Look => a.push(look as i32).unwrap(),
                Arg::Once => a.push(once as i32).unwrap(),
                Arg::Font => a.push(font as i32).unwrap(),
                Arg::FontAbort => a.push(font_abort as i32).unwrap(),
                Arg::Mem(o) => a.push(dword_ptr(l.at(o))).unwrap(),
            }
        }
        a.call(import(&l, name)).unwrap();
        a.mov(dword_ptr(l.at(RESULTS + 4 * i as u32)), eax).unwrap();
    }
    a.mov(dword_ptr(l.at(DONE)), 1u32).unwrap();
    let mut again = a.create_label();
    a.set_label(&mut again).unwrap();
    a.jmp(again).unwrap();
    code.extend(a.assemble((BASE + main_rva) as u64).unwrap());
    assert_eq!(
        b.section(
            ".text",
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ
        ),
        code_rva
    );
    b.entry(main_rva);
    (b.build(), l.data)
}

/// The host folder that the machine of the test `test` has as C:.
fn drive_c(test: &str) -> PathBuf {
    PathBuf::from("target/test_win32_comctl32").join(test)
}

/// A machine with the built-in Windows on and `program` loaded from the
/// shell as T.EXE.
fn machine(test: &str, program: Vec<u8>) -> Box<Cpu> {
    machine_on(test, program, rust_dos::config::WindowsVersion::default())
}

/// `machine`, with the built-in Windows of `version`.
fn machine_on(test: &str, program: Vec<u8>, version: rust_dos::config::WindowsVersion) -> Box<Cpu> {
    machine_with(test, program, |cpu| cpu.bus.win32.version = version)
}

/// `machine`, with `set` changing its settings before the program starts.
fn machine_with(test: &str, program: Vec<u8>, set: impl FnOnce(&mut Cpu)) -> Box<Cpu> {
    let base = drive_c(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    set(&mut cpu);
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// The physical address of the program's `lin`, through its page tables.
fn physical(cpu: &Cpu, lin: u32) -> usize {
    let pde = cpu
        .bus
        .read_32((cpu.cr3 & !0xFFF) as usize + 4 * (lin >> 22) as usize);
    assert!(pde & 1 != 0, "no page table for {lin:X}");
    let pte = cpu
        .bus
        .read_32((pde & !0xFFF) as usize + 4 * ((lin >> 12) & 0x3FF) as usize);
    assert!(pte & 1 != 0, "no page at {lin:X}");
    (pte & !0xFFF) as usize + (lin & 0xFFF) as usize
}

/// The program's dword at `lin`.
fn peek(cpu: &Cpu, lin: u32) -> u32 {
    cpu.bus.read_32(physical(cpu, lin))
}

/// The program's bytes at `lin` up to a 0.
fn peek_str(cpu: &Cpu, lin: u32) -> String {
    let mut out = Vec::new();
    for i in 0..256 {
        let b = cpu.bus.read_8(physical(cpu, lin + i));
        if b == 0 {
            break;
        }
        out.push(b);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Run `calls` with `data`: the machine, still running the program,
/// and where its data is.
fn run(test: &str, data: &[u8], calls: &[Call]) -> (Box<Cpu>, u32) {
    run_program(test, program(data, calls))
}

/// Run the program `exe`, whose data is at `at`, as `run` does.
fn run_program(test: &str, (exe, at): (Vec<u8>, u32)) -> (Box<Cpu>, u32) {
    run_machine(machine(test, exe), at)
}

/// Run the program `machine` has loaded, whose data is at `at`, as `run`
/// does.
fn run_machine(mut cpu: Box<Cpu>, at: u32) -> (Box<Cpu>, u32) {
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        let paged = cpu.cr0 & 0x8000_0001 == 0x8000_0001;
        if paged && peek(&cpu, at + DONE) == 1 {
            return (cpu, at);
        }
    }
    panic!("the program didn't finish, at {:X}", cpu.eip());
}

/// What the calls returned.
fn results(cpu: &Cpu, data: u32, n: usize) -> Vec<u32> {
    (0..n as u32)
        .map(|i| peek(cpu, data + RESULTS + 4 * i))
        .collect()
}

fn data() -> Vec<u8> {
    vec![0u8; DATA_SIZE]
}

fn put(data: &mut [u8], offset: u32, bytes: &[u8]) {
    data[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
}

fn put32(data: &mut [u8], offset: u32, value: u32) {
    put(data, offset, &value.to_le_bytes());
}

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;

/// The data's strings: class names, at these offsets.
const S_STATIC: u32 = 0x200;
const S_PROGRESS: u32 = 0x210;
const S_EDIT: u32 = 0x230;
const S_UPDOWN: u32 = 0x240;

fn strings(data: &mut [u8]) {
    put(data, S_STATIC, b"Static\0");
    put(data, S_PROGRESS, b"msctls_progress32\0");
    put(data, S_EDIT, b"Edit\0");
    put(data, S_UPDOWN, b"msctls_updown32\0");
}

/// CreateWindowExA of a top-level "Static" window, the parent.
fn parent() -> Call {
    use Arg::*;
    call(
        "CreateWindowExA",
        &[
            I(0),
            At(S_STATIC),
            I(0),
            I(WS_OVERLAPPEDWINDOW | WS_VISIBLE),
            I(0),
            I(0),
            I(300),
            I(200),
            I(0),
            I(0),
            I(0),
            I(0),
        ],
    )
}

/// CreateWindowExA of a child of the window call `parent` made.
fn child(class: u32, style: u32, w: u32, h: u32, parent: usize, id: u32) -> Call {
    use Arg::*;
    call(
        "CreateWindowExA",
        &[
            I(0),
            At(class),
            I(0),
            I(WS_CHILD | WS_VISIBLE | style),
            I(10),
            I(10),
            I(w),
            I(h),
            Res(parent),
            I(id),
            I(0),
            I(0),
        ],
    )
}

/// Windows 98 SE, fixtures/probe-window-instance. Both calls pass a
/// null instance. A null result on the child leaves a static bitmap
/// without the module it needs to find its resource.
#[test]
fn null_window_instance_selects_the_executable_for_parent_and_child() {
    use Arg::*;
    const GWL_HINSTANCE: u32 = -6i32 as u32;
    let mut d = data();
    strings(&mut d);
    let calls = [
        parent(),
        child(S_STATIC, 0, 20, 10, 0, 100),
        call("GetWindowLongA", &[Res(0), I(GWL_HINSTANCE)]),
        call("GetWindowLongA", &[Res(1), I(GWL_HINSTANCE)]),
    ];
    let (cpu, at) = run("null_instance", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(&r[2..], &[BASE, BASE]);
}

/// Windows 98 SE rejects an invalid menu before creating a top-level
/// window, even one with a null instance. A child takes the same
/// argument as an ID (fixtures/probe-window-instance).
#[test]
fn win98_rejects_an_invalid_menu_but_accepts_a_child_id() {
    use Arg::*;
    let mut d = data();
    strings(&mut d);
    let with_menu = |menu| {
        let mut window = parent();
        window.1[9] = menu;
        window
    };
    let calls = [
        parent(),
        call("GetLastError", &[]),
        with_menu(I(1)),
        with_menu(Res(0)),
        call("GetLastError", &[]),
        child(S_STATIC, 0, 20, 10, 0, 1),
    ];
    let (exe, at) = program(&d, &calls);
    let version = rust_dos::config::WindowsVersion::Win98Se;
    let (cpu, at) = run_machine(machine_on("invalid_menu", exe, version), at);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[0], 0);
    assert_eq!(&r[2..4], &[0, 0]);
    assert_eq!(r[1], r[4], "last error");
    assert_ne!(r[5], 0, "child with ID 1");
}

/// fixtures/probe-window-instance. Windows 98 SE accepts either
/// spelling of the Message parent, keeps one real parent for the
/// children, and leaves the last error alone for a bad handle.
#[test]
fn win98_resolves_the_message_parent_and_rejects_bad_handles() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    let mut d = data();
    strings(&mut d);
    let make = |parent_handle, style, menu| {
        let mut window = parent();
        window.1[3] = I(style);
        window.1[8] = I(parent_handle);
        window.1[9] = I(menu);
        window
    };
    let calls = [
        call("GetLastError", &[]),
        make(0xdead_beef, WS_CHILD, 1),
        make(0xdead_beef, WS_POPUP, 0),
        make(0xffff_fffd, WS_POPUP, 1),
        call("GetLastError", &[]),
        make(0xffff_fffd, WS_CHILD, 1),
        call("GetParent", &[Res(5)]),
        make(0xfffd, WS_CHILD, 1),
        call("GetParent", &[Res(7)]),
        make(0xffff_fffd, WS_POPUP, 0),
        call("GetParent", &[Res(9)]),
    ];
    let (exe, at) = program(&d, &calls);
    let version = rust_dos::config::WindowsVersion::Win98Se;
    let (cpu, at) = run_machine(machine_on("message_parent", exe, version), at);
    let r = results(&cpu, at, calls.len());
    assert_eq!(&r[1..4], &[0, 0, 0]);
    assert_eq!(r[0], r[4], "last error");
    assert_ne!(r[6], 0);
    assert_eq!(r[6], r[8]);
    assert_ne!(r[9], 0);
    assert_eq!(r[10], 0);
}

/// The "foreign" cases of fixtures/probe-window-instance. The class
/// belongs to GDI32 alone. A null instance must not find it even by
/// atom, and a failed lookup must leave the last error alone.
#[test]
fn win98_rejects_a_local_window_class_from_another_module() {
    use Arg::*;
    let mut d = data();
    const WC: u32 = FREE;
    put(&mut d, S_STATIC, b"OtherOnly\0");
    put(&mut d, S_EDIT, b"GDI32.DLL\0");
    let make = |name, instance| {
        let mut window = parent();
        window.1[1] = name;
        window.1[10] = instance;
        window
    };
    let calls = [
        call("GetModuleHandleA", &[At(S_EDIT)]),
        call("InterlockedExchange", &[At(WC + 4), Recorder]),
        call("InterlockedExchange", &[At(WC + 16), Res(0)]),
        call("RegisterClassA", &[At(WC)]),
        call("GetLastError", &[]),
        make(At(S_STATIC), I(0)),
        make(Res(3), I(0)),
        make(At(S_STATIC), I(BASE)),
        call("GetLastError", &[]),
        make(At(S_STATIC), Res(0)),
    ];
    put32(&mut d, WC + 36, data_address(&calls) + S_STATIC);
    let (exe, at) = program(&d, &calls);
    let version = rust_dos::config::WindowsVersion::Win98Se;
    let (cpu, at) = run_machine(machine_on("other_local", exe, version), at);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[0], 0, "GDI32 module");
    assert_ne!(r[3], 0, "class registered");
    assert_eq!(&r[5..8], &[0, 0, 0]);
    assert_eq!(r[8], r[4], "last error");
    assert_ne!(r[9], 0, "explicit GDI32 instance");
}

fn send(hwnd: usize, msg: u32, wp: Arg, lp: Arg) -> Call {
    call("SendMessageA", &[Arg::Res(hwnd), Arg::I(msg), wp, lp])
}

#[test]
fn a_child_with_ws_ex_transparent_takes_the_point() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TRANSPARENT: u32 = 0x20;
    const CWP_SKIPTRANSPARENT: u32 = 4;
    // A popup without a frame at the screen's corner, so its client
    // area is at the screen's, with a push button at 10,10 that has
    // WS_EX_TRANSPARENT, as CyberStorm 2's dialogs give their controls.
    // Windows 98 gives the point on the button to the button: the style
    // passes the mouse through layered windows only, which it has none
    // of. ChildWindowFromPointEx passes over it when asked to.
    let mut d = data();
    strings(&mut d);
    put(&mut d, FREE, b"Button\0");
    let button = |ex: u32| {
        call(
            "CreateWindowExA",
            &[
                I(ex),
                At(FREE),
                I(0),
                I(WS_CHILD | WS_VISIBLE),
                I(10),
                I(10),
                I(80),
                I(24),
                Res(0),
                I(1),
                I(0),
                I(0),
            ],
        )
    };
    let calls = [
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_STATIC),
                I(0),
                I(WS_POPUP | WS_VISIBLE),
                I(0),
                I(0),
                I(200),
                I(100),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        button(WS_EX_TRANSPARENT),
        call("WindowFromPoint", &[I(20), I(20)]),
        call("ChildWindowFromPointEx", &[Res(0), I(20), I(20), I(0)]),
        call(
            "ChildWindowFromPointEx",
            &[Res(0), I(20), I(20), I(CWP_SKIPTRANSPARENT)],
        ),
    ];
    let (cpu, at) = run("transparent_hit", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[1], 0, "the button is made");
    assert_eq!(r[2], r[1], "WindowFromPoint gives the button");
    assert_eq!(r[3], r[1], "ChildWindowFromPointEx gives the button");
    assert_eq!(r[4], r[0], "CWP_SKIPTRANSPARENT passes over it");
}

#[test]
fn a_child_inside_a_transparent_static_takes_the_point() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    const SS_NOTIFY: u32 = 0x100;
    // A popup without a frame at the screen's corner, with a static
    // control at 10,10 (no SS_NOTIFY, so HTTRANSPARENT) that holds a push
    // button at 10,10 of its own, as Adventure Pinball's start-up dialog
    // holds its buttons. Windows asks the static's children before the
    // static, so the point on the button is the button's; a point on the
    // static beside it goes through to the popup. The popup is a static
    // with SS_NOTIFY, which answers HTCLIENT: without it, Windows would
    // pass over the popup too.
    let mut d = data();
    strings(&mut d);
    put(&mut d, FREE, b"Button\0");
    let child = |class: u32, parent: usize, x: u32, w: u32| {
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(class),
                I(0),
                I(WS_CHILD | WS_VISIBLE),
                I(x),
                I(10),
                I(w),
                I(60),
                Res(parent),
                I(1),
                I(0),
                I(0),
            ],
        )
    };
    let calls = [
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_STATIC),
                I(0),
                I(WS_POPUP | WS_VISIBLE | SS_NOTIFY),
                I(0),
                I(0),
                I(200),
                I(100),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        child(S_STATIC, 0, 10, 180),
        child(FREE, 1, 10, 40),
        call("WindowFromPoint", &[I(30), I(30)]),
        call("WindowFromPoint", &[I(150), I(30)]),
    ];
    let (cpu, at) = run("transparent_parent_hit", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[1], 0, "the static is made");
    assert_ne!(r[2], 0, "the button is made");
    assert_eq!(r[3], r[2], "WindowFromPoint gives the button in the static");
    assert_eq!(r[4], r[0], "and the popup beside it");
}

#[test]
fn dll_get_version_says_4_70() {
    use Arg::*;
    let mut d = data();
    put32(&mut d, FREE, 20);
    let (cpu, at) = run(
        "version",
        &d,
        &[
            call("InitCommonControls", &[]),
            call("DllGetVersion", &[At(FREE)]),
        ],
    );
    assert_eq!(results(&cpu, at, 2)[1], 0);
    let version: Vec<u32> = (1..4).map(|i| peek(&cpu, at + FREE + 4 * i)).collect();
    assert_eq!(version, [4, 70, 1158]);
}

#[test]
fn a_progress_bar_keeps_its_range_and_steps() {
    use Arg::*;
    const PBM_SETRANGE: u32 = 0x0401;
    const PBM_SETPOS: u32 = 0x0402;
    const PBM_SETSTEP: u32 = 0x0404;
    const PBM_STEPIT: u32 = 0x0405;
    const PBM_GETPOS: u32 = 0x0408;
    let mut d = data();
    strings(&mut d);
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_PROGRESS, 0, 200, 20, 1, 1),
        send(2, PBM_SETRANGE, I(0), I(50 << 16)),
        send(2, PBM_SETPOS, I(20), I(0)),
        send(2, PBM_SETSTEP, I(5), I(0)),
        send(2, PBM_STEPIT, I(0), I(0)),
        send(2, PBM_GETPOS, I(0), I(0)),
        send(2, PBM_SETPOS, I(80), I(0)),
        send(2, PBM_GETPOS, I(0), I(0)),
    ];
    let (cpu, at) = run("progress", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the progress bar is made");
    // SETRANGE gives the range before, 0 to 100.
    assert_eq!(r[3], 100 << 16);
    assert_eq!(r[4], 0);
    assert_eq!(r[6], 20, "STEPIT gives the position before");
    assert_eq!(r[7], 25);
    assert_eq!(r[9], 50, "a position past the range stops at its end");
}

#[test]
fn a_program_without_comctl32_makes_a_progress_bar() {
    use Arg::*;
    const PBM_SETPOS: u32 = 0x0402;
    const PBM_GETPOS: u32 = 0x0408;
    const S_COMCTL32: u32 = 0x260;
    // The timer and window procedures' functions, and those the calls
    // make: no COMCTL32, as in a setup program that uses SHELL32.
    const USER_ONLY: &[(&str, &[&str])] = &[
        (
            "USER32.DLL",
            &[
                "CreateWindowExA",
                "SendMessageA",
                "SetWindowLongA",
                "GetActiveWindow",
                "PostMessageA",
                "SendDlgItemMessageA",
                "GetFocus",
                "GetParent",
                "GetDlgItem",
                "SetFocus",
                "DefWindowProcA",
                "GetDC",
                "UpdateWindow",
                "SetWindowTextA",
                "GetDlgItemTextA",
            ],
        ),
        ("GDI32.DLL", &["GetPixel"]),
        ("KERNEL32.DLL", &["GetModuleHandleA"]),
    ];
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_COMCTL32, b"COMCTL32.DLL\0");
    let calls = [
        call("GetModuleHandleA", &[At(S_COMCTL32)]),
        parent(),
        child(S_PROGRESS, 0, 200, 20, 1, 1),
        send(2, PBM_SETPOS, I(30), I(0)),
        send(2, PBM_GETPOS, I(0), I(0)),
        call("GetModuleHandleA", &[At(S_COMCTL32)]),
    ];
    let (cpu, at) = run_program("no_comctl32", program_with(USER_ONLY, &d, &calls));
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[0], 0, "the program starts without COMCTL32");
    assert_ne!(r[2], 0, "the progress bar is made");
    assert_eq!(r[4], 30, "its procedure runs");
    assert_ne!(r[5], 0, "COMCTL32 is mapped for it");
}

#[test]
fn an_up_down_control_shows_its_value_in_its_buddy() {
    use Arg::*;
    const UDS_SETBUDDYINT: u32 = 0x0002;
    const UDS_ALIGNRIGHT: u32 = 0x0004;
    const UDM_SETPOS: u32 = 0x0467;
    const UDM_GETPOS: u32 = 0x0468;
    const UDM_GETBUDDY: u32 = 0x046A;
    let mut d = data();
    strings(&mut d);
    put(&mut d, FREE + 0x100, b"1234\0");
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_EDIT, 0, 100, 20, 1, 1),
        call(
            "CreateUpDownControl",
            &[
                I(WS_CHILD | WS_VISIBLE | UDS_SETBUDDYINT | UDS_ALIGNRIGHT),
                I(0),
                I(0),
                I(16),
                I(20),
                Res(1),
                I(2),
                I(0),
                Res(2),
                I(5000),
                I(0),
                I(42),
            ],
        ),
        call("GetWindowTextA", &[Res(2), At(FREE), I(32)]),
        send(3, UDM_GETBUDDY, I(0), I(0)),
        call("SetWindowTextA", &[Res(2), At(FREE + 0x100)]),
        send(3, UDM_GETPOS, I(0), I(0)),
        send(3, UDM_SETPOS, I(0), I(4321)),
        call("GetWindowTextA", &[Res(2), At(FREE + 0x80), I(32)]),
    ];
    let (cpu, at) = run("updown", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[3], 0, "the up-down control is made");
    assert_eq!(peek_str(&cpu, at + FREE), "42");
    assert_eq!(r[5], r[2], "the edit control is its buddy");
    assert_eq!(r[7], 1234, "the value is read back from the buddy");
    assert_eq!(r[8], 1234);
    assert_eq!(peek_str(&cpu, at + FREE + 0x80), "4,321");
}

#[test]
fn image_lists_grow_and_shrink() {
    use Arg::*;
    const ILC_COLOR16: u32 = 0x10;
    let d = data();
    let calls = [
        call(
            "ImageList_Create",
            &[I(16), I(16), I(ILC_COLOR16), I(1), I(4)],
        ),
        call("CreateBitmap", &[I(48), I(16), I(1), I(1), I(0)]),
        call("ImageList_SetImageCount", &[Res(0), I(3)]),
        call("ImageList_GetImageCount", &[Res(0)]),
        call("ImageList_Remove", &[Res(0), I(1)]),
        call("ImageList_GetImageCount", &[Res(0)]),
        call("ImageList_GetIconSize", &[Res(0), At(FREE), At(FREE + 4)]),
        call("ImageList_Remove", &[Res(0), I(5)]),
        call("ImageList_Destroy", &[Res(0)]),
        call("ImageList_Destroy", &[Res(0)]),
    ];
    let (cpu, at) = run("imagelist", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[0], 0);
    assert_eq!(r[3], 3);
    assert_eq!(r[5], 2);
    assert_eq!((peek(&cpu, at + FREE), peek(&cpu, at + FREE + 4)), (16, 16));
    assert_eq!(r[7], 0, "there is no image 5 to remove");
    assert_eq!((r[8], r[9]), (1, 0), "a list is destroyed once");
}

/// Windows 98 SE's ImageList_Create(ILC_COLOR*) returns NULL for invalid
/// color flags, initializes ILC_COLOR4 to the 16 VGA colors (7=C0C0C0,
/// 8=808080), and initializes ILC_COLOR8 to the 256-color halftone palette.
/// Verified against Windows 98 SE in 86Box
/// (fixtures/probe-imagelist-color8/results-win98se.txt; #4645).
#[test]
fn ilc_color8_image_list_keeps_halftone_colors() {
    use Arg::*;
    const ILC_COLOR4: u32 = 0x04;
    const ILC_COLOR8: u32 = 0x08;
    const ILD_NORMAL: u32 = 0x00;
    const DIB_RGB_COLORS: u32 = 0;
    // RGB(0x66, 0x99, 0x33) is in Windows 98 SE's halftone cube and is not
    // one of the 20 static system colors.
    const HALFTONE_SAMPLE: u32 = 0x0033_9966;
    // Nearby off-cube color that quantizes to HALFTONE_SAMPLE.
    const OFF_CUBE_SAMPLE: u32 = 0x0034_9A67;
    const BMI24: u32 = FREE;
    const BMI_OUT4: u32 = FREE + 0x40;
    const BMI_OUT8: u32 = FREE + 0x100;
    const II_BUF: u32 = FREE + 0x540;
    const DS_BUF: u32 = FREE + 0x560;
    let mut d = data();
    let mut bmi = [0u8; 40];
    bmi[0..4].copy_from_slice(&40u32.to_le_bytes());
    bmi[4..8].copy_from_slice(&2i32.to_le_bytes());
    bmi[8..12].copy_from_slice(&2i32.to_le_bytes());
    bmi[12..14].copy_from_slice(&1u16.to_le_bytes());
    bmi[14..16].copy_from_slice(&24u16.to_le_bytes());
    put(&mut d, BMI24, &bmi);

    // Output headers for GetDIBits (hbmImage has width 16, height 2).
    let mut h4 = [0u8; 40];
    h4[0..4].copy_from_slice(&40u32.to_le_bytes());
    h4[4..8].copy_from_slice(&16i32.to_le_bytes());
    h4[8..12].copy_from_slice(&2i32.to_le_bytes());
    h4[12..14].copy_from_slice(&1u16.to_le_bytes());
    h4[14..16].copy_from_slice(&4u16.to_le_bytes());
    put(&mut d, BMI_OUT4, &h4);

    let mut h8 = h4;
    h8[14..16].copy_from_slice(&8u16.to_le_bytes());
    put(&mut d, BMI_OUT8, &h8);

    let calls = [
        // 0..5: Invalid flags & 0xFE return NULL on Windows 98 SE.
        call("ImageList_Create", &[I(2), I(2), I(0x02), I(1), I(4)]),
        call("ImageList_Create", &[I(2), I(2), I(0x06), I(1), I(4)]),
        call("ImageList_Create", &[I(2), I(2), I(0x0A), I(1), I(4)]),
        call("ImageList_Create", &[I(2), I(2), I(0x0E), I(1), I(4)]),
        call("ImageList_Create", &[I(2), I(2), I(0x12), I(1), I(4)]),
        call("ImageList_Create", &[I(2), I(2), I(0x16), I(1), I(4)]),
        // 6..15: 24-bit src/dst DIB sections.
        call("CreateCompatibleDC", &[I(0)]),
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(6), At(BMI24), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(7), At(BMI24), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("SelectObject", &[Res(6), Res(8)]),
        call("SelectObject", &[Res(7), Res(9)]),
        call("SetPixel", &[Res(6), I(0), I(0), I(HALFTONE_SAMPLE)]),
        call("SetPixel", &[Res(6), I(1), I(0), I(OFF_CUBE_SAMPLE)]),
        // Unselect source bitmap so ImageList_Add can select it into a DC.
        call("SelectObject", &[Res(6), Res(10)]),
        // 15..19: ILC_COLOR4 initial 16-entry VGA color table.
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR4), I(1), I(4)]),
        call("ImageList_Add", &[Res(15), Res(8), I(0)]),
        call("ImageList_GetImageInfo", &[Res(15), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(6),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT4),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(15)]),
        // 20..28: ILC_COLOR8 initial 256-entry halftone color table and round-trip.
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR8), I(1), I(4)]),
        call("ImageList_Add", &[Res(20), Res(8), I(0)]),
        call("ImageList_GetImageInfo", &[Res(20), I(0), At(II_BUF)]),
        call("GetObjectA", &[Mem(II_BUF), I(84), At(DS_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(6),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT8),
                I(DIB_RGB_COLORS),
            ],
        ),
        call(
            "ImageList_Draw",
            &[Res(20), I(0), Res(7), I(0), I(0), I(ILD_NORMAL)],
        ),
        call("GetPixel", &[Res(7), I(0), I(0)]),
        call("GetPixel", &[Res(7), I(1), I(0)]),
        call("ImageList_Destroy", &[Res(20)]),
        // 29..33: Cleanup.
        call("SelectObject", &[Res(7), Res(11)]),
        call("DeleteObject", &[Res(8)]),
        call("DeleteObject", &[Res(9)]),
        call("DeleteDC", &[Res(6)]),
        call("DeleteDC", &[Res(7)]),
    ];
    let (cpu, at) = run("imagelist_color8_halftone", &d, &calls);
    let r = results(&cpu, at, calls.len());
    for (idx, flag) in [0x02u32, 0x06, 0x0A, 0x0E, 0x12, 0x16]
        .into_iter()
        .enumerate()
    {
        assert_eq!(r[idx], 0, "ImageList_Create(0x{flag:02X}) must return NULL");
    }
    assert_eq!(r[14], r[8], "SelectObject did not release source bitmap");
    // ILC_COLOR4: indices 7 = C0C0C0, 8 = 808080 (RGBQUADs).
    assert_ne!(r[18], 0, "GetDIBits on ILC_COLOR4 hbmImage failed");
    assert_eq!(peek(&cpu, at + BMI_OUT4 + 40 + 7 * 4), 0x00C0_C0C0);
    assert_eq!(peek(&cpu, at + BMI_OUT4 + 40 + 8 * 4), 0x0080_8080);

    // ILC_COLOR8: 8bpp DIB section with exact Windows 98 SE halftone palette.
    assert_eq!(r[23], 84, "GetObjectA did not return a DIBSECTION");
    let bm_bits_pixel = (peek(&cpu, at + DS_BUF + 16) >> 16) as u16;
    let bi_bit_count = (peek(&cpu, at + DS_BUF + 36) >> 16) as u16;
    assert_eq!(bm_bits_pixel, 8, "ILC_COLOR8 bmBitsPixel must be 8");
    assert_eq!(bi_bit_count, 8, "ILC_COLOR8 biBitCount must be 8");
    assert_ne!(r[24], 0, "GetDIBits on ILC_COLOR8 hbmImage failed");
    for (i, &c) in rust_dos::win32::gdi32::palette::HALFTONE.iter().enumerate() {
        let quad = (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16) & 0xFF;
        assert_eq!(
            peek(&cpu, at + BMI_OUT8 + 40 + (i as u32) * 4),
            quad,
            "ILC_COLOR8 halftone entry {i} mismatch"
        );
    }
    assert_eq!(
        r[26], HALFTONE_SAMPLE,
        "ILC_COLOR8 image list did not preserve halftone color {HALFTONE_SAMPLE:#08X}, got {:#08X}",
        r[26]
    );
    assert_eq!(
        r[27], HALFTONE_SAMPLE,
        "non-halftone color {OFF_CUBE_SAMPLE:#08X} should quantize to {HALFTONE_SAMPLE:#08X}, got {:#08X}",
        r[27]
    );
}

/// On Windows 98 SE, adding an 8-bit DIB section as the first image of an
/// empty ILC_COLOR8 list (ImageList_Add or ImageList_AddMasked) adopts its
/// 256-entry color table; later adds keep it, and it survives expand,
/// Remove, SetImageCount, Duplicate, and Remove(-1)
/// (fixtures/probe-imagelist-color8/results-win98se.txt).
#[test]
fn ilc_color8_adopts_and_preserves_custom_dib_palette() {
    use Arg::*;
    const ILC_MASK: u32 = 0x01;
    const ILC_COLOR8: u32 = 0x08;
    const ILD_NORMAL: u32 = 0x00;
    const DIB_RGB_COLORS: u32 = 0;
    const BMI8_A: u32 = FREE;
    const BMI8_B: u32 = FREE + 0x440;
    const BMI24: u32 = FREE + 0x880;
    const II_BUF: u32 = FREE + 0x8C0;
    const BMI_OUT: u32 = FREE + 0x900;

    let mut d = data();
    let make_bmi8 = |seed: u32| {
        let mut buf = [0u8; 40 + 1024];
        buf[0..4].copy_from_slice(&40u32.to_le_bytes());
        buf[4..8].copy_from_slice(&2i32.to_le_bytes());
        buf[8..12].copy_from_slice(&2i32.to_le_bytes());
        buf[12..14].copy_from_slice(&1u16.to_le_bytes());
        buf[14..16].copy_from_slice(&8u16.to_le_bytes());
        for i in 0..256usize {
            let r = (i as u32 * 7 + seed * 31 + 13) & 0xFF;
            let g = (i as u32 * 11 + seed * 17 + 41) & 0xFF;
            let b = (i as u32 * 13 + seed * 53 + 73) & 0xFF;
            let q = (r << 16) | (g << 8) | b;
            buf[40 + i * 4..44 + i * 4].copy_from_slice(&q.to_le_bytes());
        }
        if seed == 1 {
            buf[40..44].copy_from_slice(&0x0001_0203u32.to_le_bytes());
            buf[40 + 17 * 4..44 + 17 * 4].copy_from_slice(&0x00AB_CDEFu32.to_le_bytes());
        } else {
            buf[40..44].copy_from_slice(&0x00F1_E2D3u32.to_le_bytes());
            buf[40 + 17 * 4..44 + 17 * 4].copy_from_slice(&0x0055_2288u32.to_le_bytes());
        }
        buf
    };
    put(&mut d, BMI8_A, &make_bmi8(1));
    put(&mut d, BMI8_B, &make_bmi8(2));

    let mut h24 = [0u8; 40];
    h24[0..4].copy_from_slice(&40u32.to_le_bytes());
    h24[4..8].copy_from_slice(&2i32.to_le_bytes());
    h24[8..12].copy_from_slice(&2i32.to_le_bytes());
    h24[12..14].copy_from_slice(&1u16.to_le_bytes());
    h24[14..16].copy_from_slice(&24u16.to_le_bytes());
    put(&mut d, BMI24, &h24);

    let mut hout = [0u8; 40];
    hout[0..4].copy_from_slice(&40u32.to_le_bytes());
    hout[4..8].copy_from_slice(&16i32.to_le_bytes());
    hout[8..12].copy_from_slice(&2i32.to_le_bytes());
    hout[12..14].copy_from_slice(&1u16.to_le_bytes());
    hout[14..16].copy_from_slice(&8u16.to_le_bytes());
    put(&mut d, BMI_OUT, &hout);

    // Unique non-halftone RGB(0xAB, 0xCD, 0xEF) -> COLORREF 0x00EFCDAB.
    const CUSTOM_COLOR: u32 = 0x00EF_CDAB;
    let calls = [
        call("CreateCompatibleDC", &[I(0)]),
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_B), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(1), At(BMI24), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("SelectObject", &[Res(0), Res(2)]),
        call("SetPixel", &[Res(0), I(0), I(0), I(CUSTOM_COLOR)]),
        call("SelectObject", &[Res(0), Res(5)]),
        call("SelectObject", &[Res(1), Res(4)]),
        // 9..13: Create list (initial=1, grow=4), Add(src8_a) adopts palette, draw back exact color.
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR8), I(1), I(4)]),
        call("ImageList_Add", &[Res(9), Res(2), I(0)]),
        call(
            "ImageList_Draw",
            &[Res(9), I(0), Res(1), I(0), I(0), I(ILD_NORMAL)],
        ),
        call("GetPixel", &[Res(1), I(0), I(0)]),
        // Unselect Res(4) so ImageList_Add(Res(9), Res(4), 0) can select it.
        call("SelectObject", &[Res(1), Res(8)]),
        // 14..20: Add(src8_b) keeps palette; expand, Remove(1), SetImageCount(12), Duplicate, Remove(-1), Add24.
        call("ImageList_Add", &[Res(9), Res(3), I(0)]),
        call("ImageList_Add", &[Res(9), Res(3), I(0)]),
        call("ImageList_Remove", &[Res(9), I(1)]),
        call("ImageList_SetImageCount", &[Res(9), I(12)]),
        call("ImageList_Duplicate", &[Res(9)]),
        call("ImageList_Remove", &[Res(9), I(u32::MAX)]),
        call("ImageList_Add", &[Res(9), Res(4), I(0)]),
        // 21..22: Color table of main list after expand/Remove/SetImageCount/Remove(-1)/Add24.
        call("ImageList_GetImageInfo", &[Res(9), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT),
                I(DIB_RGB_COLORS),
            ],
        ),
        // 23..28: Cleanup.
        call("ImageList_Destroy", &[Res(9)]),
        call("ImageList_Destroy", &[Res(18)]),
        call("DeleteObject", &[Res(2)]),
        call("DeleteObject", &[Res(3)]),
        call("DeleteObject", &[Res(4)]),
        call("DeleteDC", &[Res(0)]),
        call("DeleteDC", &[Res(1)]),
    ];
    let (cpu, at) = run("imagelist_color8_custom_palette", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(
        r[12], CUSTOM_COLOR,
        "adopted color table lost exact non-halftone RGB"
    );
    assert_ne!(r[22], 0, "GetDIBits after Remove(-1) + Add24 failed");
    assert_eq!(
        peek(&cpu, at + BMI_OUT + 40),
        0x0001_0203,
        "entry 0 was not preserved across expand/Remove/SetImageCount/Remove(-1)"
    );
    assert_eq!(
        peek(&cpu, at + BMI_OUT + 40 + 17 * 4),
        0x00AB_CDEF,
        "entry 17 was not preserved across expand/Remove/SetImageCount/Remove(-1)"
    );

    // Check Duplicate and AddMasked separately so each keeps its own GetDIBits buffer.
    let calls2 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR8), I(1), I(4)]),
        call("ImageList_Add", &[Res(2), Res(1), I(0)]),
        call("ImageList_Duplicate", &[Res(2)]),
        call("ImageList_GetImageInfo", &[Res(4), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(2)]),
        call("ImageList_Destroy", &[Res(4)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu2, at2) = run("imagelist_color8_duplicate_palette", &d, &calls2);
    let r2 = results(&cpu2, at2, calls2.len());
    assert_ne!(r2[6], 0, "GetDIBits on duplicated list failed");
    assert_eq!(
        peek(&cpu2, at2 + BMI_OUT + 40 + 17 * 4),
        0x00AB_CDEF,
        "ImageList_Duplicate did not preserve custom color table"
    );

    let calls3 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "ImageList_Create",
            &[I(2), I(2), I(ILC_COLOR8 | ILC_MASK), I(1), I(4)],
        ),
        call("ImageList_AddMasked", &[Res(2), Res(1), I(0x0003_0201)]),
        call("ImageList_GetImageInfo", &[Res(2), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(2)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu3, at3) = run("imagelist_color8_addmasked_palette", &d, &calls3);
    let r3 = results(&cpu3, at3, calls3.len());
    assert_ne!(r3[5], 0, "GetDIBits on AddMasked list failed");
    assert_eq!(
        peek(&cpu3, at3 + BMI_OUT + 40 + 17 * 4),
        0x00AB_CDEF,
        "ImageList_AddMasked did not adopt source 8-bit DIB color table"
    );
}

/// On Windows 98 SE, an adopted color table is kept across Remove(0),
/// SetImageCount(0), and SetIconSize, while a list that has not adopted one
/// (e.g. Add of a 24-bit DIB) still adopts when emptied; partial color tables
/// (biClrUsed < 256, 4-bit DIBs) overwrite only the leading entries and
/// ILC_COLOR4 adopts and preserves 16-entry tables across expand
/// (fixtures/probe-imagelist-color8/results-win98se.txt, Tests H/I/J).
#[test]
fn ilc_color_partial_and_oneshot_palette_adoption() {
    use Arg::*;
    const ILC_COLOR4: u32 = 0x04;
    const ILC_COLOR8: u32 = 0x08;
    const DIB_RGB_COLORS: u32 = 0;
    const BMI8_A: u32 = FREE;
    const BMI8_B: u32 = FREE + 0x440;
    const BMI8_16: u32 = FREE + 0x880;
    const BMI4_A: u32 = FREE + 0x900;
    const BMI24: u32 = FREE + 0x980;
    const II_BUF: u32 = FREE + 0x9C0;
    const BMI_OUT8: u32 = FREE + 0xA00;
    const BMI_OUT4: u32 = FREE + 0xE40;

    let mut d = data();
    let make_bmi8 = |seed: u32, clr_used: u32| {
        let mut buf = [0u8; 40 + 1024];
        buf[0..4].copy_from_slice(&40u32.to_le_bytes());
        buf[4..8].copy_from_slice(&2i32.to_le_bytes());
        buf[8..12].copy_from_slice(&2i32.to_le_bytes());
        buf[12..14].copy_from_slice(&1u16.to_le_bytes());
        buf[14..16].copy_from_slice(&8u16.to_le_bytes());
        buf[32..36].copy_from_slice(&clr_used.to_le_bytes());
        let n = if clr_used == 0 { 256 } else { clr_used as usize };
        for i in 0..n {
            let q = (((i as u32 * 7 + seed * 31 + 13) & 0xFF) << 16)
                | (((i as u32 * 11 + seed * 17 + 41) & 0xFF) << 8)
                | ((i as u32 * 13 + seed * 53 + 73) & 0xFF);
            buf[40 + i * 4..44 + i * 4].copy_from_slice(&q.to_le_bytes());
        }
        buf[40..44].copy_from_slice(
            &(if seed == 1 {
                0x0001_0203u32
            } else {
                0x00F1_E2D3u32
            })
            .to_le_bytes(),
        );
        buf
    };
    put(&mut d, BMI8_A, &make_bmi8(1, 0));
    put(&mut d, BMI8_B, &make_bmi8(2, 0));
    put(&mut d, BMI8_16, &make_bmi8(1, 16)[..40 + 64]);

    let mut b4 = [0u8; 40 + 64];
    b4[0..4].copy_from_slice(&40u32.to_le_bytes());
    b4[4..8].copy_from_slice(&2i32.to_le_bytes());
    b4[8..12].copy_from_slice(&2i32.to_le_bytes());
    b4[12..14].copy_from_slice(&1u16.to_le_bytes());
    b4[14..16].copy_from_slice(&4u16.to_le_bytes());
    b4[40..44].copy_from_slice(&0x000A_1B2Cu32.to_le_bytes());
    b4[44..48].copy_from_slice(&0x00DE_ADBEu32.to_le_bytes());
    put(&mut d, BMI4_A, &b4);

    let mut h24 = [0u8; 40];
    h24[0..4].copy_from_slice(&40u32.to_le_bytes());
    h24[4..8].copy_from_slice(&2i32.to_le_bytes());
    h24[8..12].copy_from_slice(&2i32.to_le_bytes());
    h24[12..14].copy_from_slice(&1u16.to_le_bytes());
    h24[14..16].copy_from_slice(&24u16.to_le_bytes());
    put(&mut d, BMI24, &h24);

    let mut hout = [0u8; 40];
    hout[0..4].copy_from_slice(&40u32.to_le_bytes());
    hout[4..8].copy_from_slice(&16i32.to_le_bytes());
    hout[8..12].copy_from_slice(&2i32.to_le_bytes());
    hout[12..14].copy_from_slice(&1u16.to_le_bytes());
    hout[14..16].copy_from_slice(&8u16.to_le_bytes());
    put(&mut d, BMI_OUT8, &hout);
    hout[14..16].copy_from_slice(&4u16.to_le_bytes());
    put(&mut d, BMI_OUT4, &hout);

    // Test I2 + H2: Add(src8_a) -> Remove(0) -> SetIconSize -> Add(src8_b) keeps src8_a.
    let c1 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_B), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR8), I(1), I(4)]),
        call("ImageList_Add", &[Res(3), Res(1), I(0)]),
        call("ImageList_Remove", &[Res(3), I(0)]),
        call("ImageList_SetIconSize", &[Res(3), I(2), I(2)]),
        call("ImageList_Add", &[Res(3), Res(2), I(0)]),
        call("ImageList_GetImageInfo", &[Res(3), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT8),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(3)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteObject", &[Res(2)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu, at) = run("ilc8_oneshot_keep", &d, &c1);
    assert_eq!(peek(&cpu, at + BMI_OUT8 + 40), 0x0001_0203);

    // Test I4: Add(src24) -> Remove(0) -> Add(src8_a) adopts src8_a.
    let c2 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI24), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR8), I(1), I(4)]),
        call("ImageList_Add", &[Res(3), Res(1), I(0)]),
        call("ImageList_Remove", &[Res(3), I(0)]),
        call("ImageList_Add", &[Res(3), Res(2), I(0)]),
        call("ImageList_GetImageInfo", &[Res(3), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT8),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(3)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteObject", &[Res(2)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu, at) = run("ilc8_adopt_after_24_rm0", &d, &c2);
    assert_eq!(peek(&cpu, at + BMI_OUT8 + 40), 0x0001_0203);

    // Test J1 + J4: biClrUsed=16 leaves entry 16 as halftone; ILC_COLOR4 adopts and survives expand.
    let c3 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_16), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI4_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR8), I(1), I(4)]),
        call("ImageList_Add", &[Res(3), Res(1), I(0)]),
        call("ImageList_GetImageInfo", &[Res(3), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT8),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(3)]),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR4), I(1), I(4)]),
        call("ImageList_Add", &[Res(8), Res(2), I(0)]),
        call("ImageList_Add", &[Res(8), Res(2), I(0)]),
        call("ImageList_Add", &[Res(8), Res(2), I(0)]),
        call("ImageList_GetImageInfo", &[Res(8), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT4),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(8)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteObject", &[Res(2)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu, at) = run("ilc_partial_and_4bpp", &d, &c3);
    assert_eq!(peek(&cpu, at + BMI_OUT8 + 40), 0x0001_0203);
    let h16 = rust_dos::win32::gdi32::palette::HALFTONE[16];
    let q16 = (h16 & 0xFF) << 16 | (h16 & 0xFF00) | (h16 >> 16) & 0xFF;
    assert_eq!(
        peek(&cpu, at + BMI_OUT8 + 40 + 16 * 4),
        q16,
        "biClrUsed=16 must leave halftone entry 16 unchanged"
    );
    assert_eq!(peek(&cpu, at + BMI_OUT4 + 40), 0x000A_1B2C);
    assert_eq!(peek(&cpu, at + BMI_OUT4 + 40 + 4), 0x00DE_ADBE);

    // Test L1: ILC_COLOR4 + 8-bit DIB copies the leading 16 entries.
    let c4 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI8_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR4), I(1), I(4)]),
        call("ImageList_Add", &[Res(2), Res(1), I(0)]),
        call("ImageList_GetImageInfo", &[Res(2), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT4),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(2)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu, at) = run("ilc4_adopts_dib8_leading_16", &d, &c4);
    assert_eq!(peek(&cpu, at + BMI_OUT4 + 40), 0x0001_0203);

    // Test M1: adding a default-palette 4-bit DIB sets the one-shot flag,
    // so emptying the list and adding a custom 4-bit DIB keeps the default.
    const BMI4_DEF: u32 = FREE + 0xE90;
    let mut bd = [0u8; 40 + 64];
    bd[0..4].copy_from_slice(&40u32.to_le_bytes());
    bd[4..8].copy_from_slice(&2i32.to_le_bytes());
    bd[8..12].copy_from_slice(&2i32.to_le_bytes());
    bd[12..14].copy_from_slice(&1u16.to_le_bytes());
    bd[14..16].copy_from_slice(&4u16.to_le_bytes());
    let s = rust_dos::win32::gdi32::static_colors();
    for i in 0..16 {
        let c = s[if i < 8 { i } else { i + 4 }];
        let q = (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16) & 0xFF;
        bd[40 + i * 4..44 + i * 4].copy_from_slice(&q.to_le_bytes());
    }
    put(&mut d, BMI4_DEF, &bd);
    let c5 = [
        call("CreateCompatibleDC", &[I(0)]),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI4_DEF), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call(
            "CreateDIBSection",
            &[Res(0), At(BMI4_A), I(DIB_RGB_COLORS), I(0), I(0), I(0)],
        ),
        call("ImageList_Create", &[I(2), I(2), I(ILC_COLOR4), I(1), I(4)]),
        call("ImageList_Add", &[Res(3), Res(1), I(0)]),
        call("ImageList_Remove", &[Res(3), I(0)]),
        call("ImageList_Add", &[Res(3), Res(2), I(0)]),
        call("ImageList_GetImageInfo", &[Res(3), I(0), At(II_BUF)]),
        call(
            "GetDIBits",
            &[
                Res(0),
                Mem(II_BUF),
                I(0),
                I(2),
                I(0),
                At(BMI_OUT4),
                I(DIB_RGB_COLORS),
            ],
        ),
        call("ImageList_Destroy", &[Res(3)]),
        call("DeleteObject", &[Res(1)]),
        call("DeleteObject", &[Res(2)]),
        call("DeleteDC", &[Res(0)]),
    ];
    let (cpu, at) = run("ilc4_def_then_custom_oneshot", &d, &c5);
    assert_eq!(
        peek(&cpu, at + BMI_OUT4 + 40),
        0x0000_0000,
        "default-palette DIB must still consume the one-shot adoption flag"
    );
    assert_eq!(peek(&cpu, at + BMI_OUT4 + 40 + 4), 0x0080_0000);
}

#[test]
fn a_dpa_keeps_its_pointers_in_order() {
    use Arg::*;
    const DPA_APPEND: u32 = 0x7FFF_FFFF;
    let d = data();
    let calls = [
        call("DPA_Create", &[I(4)]),
        call("DPA_InsertPtr", &[Res(0), I(DPA_APPEND), I(0x111)]),
        call("DPA_InsertPtr", &[Res(0), I(0), I(0x222)]),
        call("DPA_InsertPtr", &[Res(0), I(DPA_APPEND), I(0x333)]),
        call("DPA_GetPtr", &[Res(0), I(0)]),
        call("DPA_GetPtr", &[Res(0), I(2)]),
        call("DPA_GetPtr", &[Res(0), I(3)]),
        call("DPA_Destroy", &[Res(0)]),
    ];
    let (cpu, at) = run("dpa", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(&r[1..7], &[0, 0, 2, 0x222, 0x333, 0]);
    assert_eq!(r[7], 1);
}

const CDERR_STRUCTSIZE: u32 = 1;
const CDERR_INITIALIZATION: u32 = 2;

#[test]
fn comdlg32_says_what_went_wrong() {
    use Arg::*;
    let mut d = data();
    put(&mut d, FREE, b"C:\\GAMES\\SAVE.DAT\0");
    put32(&mut d, FREE + 0x100, 12);
    let calls = [
        call("GetOpenFileNameA", &[I(0)]),
        call("CommDlgExtendedError", &[]),
        call("GetSaveFileNameA", &[At(FREE + 0x100)]),
        call("CommDlgExtendedError", &[]),
        call("PrintDlgA", &[At(FREE + 0x100)]),
        call("CommDlgExtendedError", &[]),
        call("PrintDlgA", &[I(0)]),
        call("CommDlgExtendedError", &[]),
        call("GetOpenFileNameW", &[At(FREE + 0x100)]),
        call("GetFileTitleA", &[At(FREE), At(FREE + 0x200), I(32)]),
        call("GetFileTitleA", &[At(FREE), At(FREE + 0x280), I(4)]),
    ];
    let (cpu, at) = run("comdlg32_errors", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[0], r[1]), (0, CDERR_INITIALIZATION));
    assert_eq!((r[2], r[3]), (0, CDERR_STRUCTSIZE), "a structure too small");
    assert_eq!((r[4], r[5]), (0, CDERR_STRUCTSIZE), "a PRINTDLGA too small");
    assert_eq!((r[6], r[7]), (0, CDERR_INITIALIZATION));
    assert_eq!(r[8], 0, "there are no wide dialogs");
    assert_eq!(r[9], 0);
    assert_eq!(peek_str(&cpu, at + FREE + 0x200), "SAVE.DAT");
    assert_eq!(r[10], 9, "the size the title needs");
}

// PRINTDLGA, 66 bytes with no padding, and its flags and errors.
const PD_SIZE: u32 = 66;
const PD_DEVMODE: u32 = 8;
const PD_DEVNAMES: u32 = 12;
const PD_DC: u32 = 16;
const PD_FLAGS: u32 = 20;
const PD_FROM: u32 = 24;
const PD_TO: u32 = 26;
const PD_MIN: u32 = 28;
const PD_MAX: u32 = 30;
const PD_COPIES: u32 = 32;
const PD_PAGENUMS: u32 = 0x0002;
const PD_PRINTSETUP: u32 = 0x0040;
const PD_RETURNDC: u32 = 0x0100;
const PD_RETURNIC: u32 = 0x0200;
const PD_RETURNDEFAULT: u32 = 0x0400;
const PDERR_RETDEFFAILURE: u32 = 0x1003;
const PDERR_NODEFAULTPRN: u32 = 0x1008;
/// GetDeviceCaps' TECHNOLOGY, and a raster printer's.
const TECHNOLOGY: u32 = 2;
const DT_RASPRINTER: u32 = 2;

/// A PRINTDLGA in the data at `pd`, with `flags`.
fn print_dlg(d: &mut [u8], pd: u32, flags: u32) {
    put32(d, pd, PD_SIZE);
    put32(d, pd + PD_FLAGS, flags);
}

/// The 16-bit word of the program's memory at `lin`.
fn peek16(cpu: &Cpu, lin: u32) -> u32 {
    peek(cpu, lin) & 0xFFFF
}

/// A machine for `exe` whose printer is `output`, its files in the
/// test's folder.
fn printer_machine(test: &str, exe: Vec<u8>, output: rust_dos::printer::PrinterOutput) -> Box<Cpu> {
    let mut cpu = machine(test, exe);
    let settings = rust_dos::printer::PrinterSettings {
        output,
        dpi: 100,
        paper: rust_dos::printer::Paper::Letter,
        docpath: drive_c(test).join("prints"),
        ..Default::default()
    };
    cpu.bus.configure_printer(&settings, &drive_c(test));
    cpu
}

/// PD_RETURNDEFAULT gives the default printer at once, with no dialog:
/// its DEVNAMES, with Win32's spooler as the driver, as Windows 98 gives
/// it to a Win32 program; its DEVMODE; and a DC of it for PD_RETURNDC.
#[test]
fn print_dlg_gives_the_default_printer() {
    use Arg::*;
    let pd = FREE;
    let mut d = data();
    print_dlg(&mut d, pd, PD_RETURNDEFAULT | PD_RETURNDC);
    let calls = [
        call("PrintDlgA", &[At(pd)]),
        call("CommDlgExtendedError", &[]),
        call("GlobalLock", &[Mem(pd + PD_DEVNAMES)]),
        call("GlobalLock", &[Mem(pd + PD_DEVMODE)]),
        call("GetDeviceCaps", &[Mem(pd + PD_DC), I(TECHNOLOGY)]),
    ];
    let (exe, at) = program(&d, &calls);
    let png = rust_dos::printer::PrinterOutput::Png;
    let cpu = printer_machine("print_default", exe, png);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[0], r[1]), (1, 0));
    let names = r[2];
    assert_ne!(names, 0, "DEVNAMES");
    let name = |i: u32| peek_str(&cpu, names + peek16(&cpu, names + 2 * i));
    assert_eq!(name(0), "winspool");
    assert_eq!(name(1), "rust-dos Printer");
    assert_eq!(name(2), "LPT1:");
    assert_eq!(peek16(&cpu, names + 6), 1, "DN_DEFAULTPRN");
    let mode = r[3];
    assert_ne!(mode, 0, "DEVMODE");
    assert_eq!(peek_str(&cpu, mode), "rust-dos Printer");
    assert_eq!(peek16(&cpu, mode + 36), 148, "dmSize");
    assert_eq!(peek16(&cpu, mode + 44), 1, "dmOrientation: portrait");
    assert_eq!(peek16(&cpu, mode + 46), 1, "dmPaperSize: Letter");
    assert_eq!(r[4], DT_RASPRINTER, "the DC is the printer's");
}

/// PD_RETURNDEFAULT takes no DEVMODE or DEVNAMES from the program.
#[test]
fn print_dlg_return_default_takes_no_handles() {
    use Arg::*;
    let pd = FREE;
    let mut d = data();
    print_dlg(&mut d, pd, PD_RETURNDEFAULT);
    put32(&mut d, pd + PD_DEVNAMES, 0x1234);
    let calls = [
        call("PrintDlgA", &[At(pd)]),
        call("CommDlgExtendedError", &[]),
    ];
    let (exe, at) = program(&d, &calls);
    let png = rust_dos::printer::PrinterOutput::Png;
    let cpu = printer_machine("print_default_handles", exe, png);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[0], r[1]), (0, PDERR_RETDEFFAILURE));
}

/// With no printer (`output=none`), PrintDlgA fails with
/// PDERR_NODEFAULTPRN, for the default printer and for the dialog,
/// which doesn't show.
#[test]
fn print_dlg_without_a_printer_says_so() {
    use Arg::*;
    let mut d = data();
    print_dlg(&mut d, FREE, PD_RETURNDEFAULT | PD_RETURNDC);
    print_dlg(&mut d, FREE + 0x80, PD_RETURNDC);
    let calls = [
        call("PrintDlgA", &[At(FREE)]),
        call("CommDlgExtendedError", &[]),
        call("PrintDlgA", &[At(FREE + 0x80)]),
        call("CommDlgExtendedError", &[]),
    ];
    let (exe, at) = program(&d, &calls);
    let none = rust_dos::printer::PrinterOutput::None;
    let cpu = printer_machine("print_none", exe, none);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[0], r[1]), (0, PDERR_NODEFAULTPRN));
    assert_eq!((r[2], r[3]), (0, PDERR_NODEFAULTPRN));
    assert_eq!(peek(&cpu, at + FREE + PD_DC), 0);
}

/// EnumPrintersA's flags: the local printers, the shared ones of those,
/// and those of a network.
const PRINTER_ENUM_LOCAL: u32 = 0x2;
const PRINTER_ENUM_SHARED: u32 = 0x20;
const PRINTER_ENUM_NETWORK: u32 = 0x40;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_INVALID_LEVEL: u32 = 124;

/// EnumPrintersA lists the built-in Windows' printer as the local one:
/// the size a buffer needs first, then PRINTER_INFO_1, 5 and 2, the
/// last with its name, port, driver and DEVMODEA. A network has no
/// printers, the printer isn't shared, and Windows 98 has no
/// PRINTER_INFO_4. Each call has its own count of printers. Motocross
/// Madness's licence screen asks for the local printers before it
/// shows.
#[test]
fn enum_printers_lists_the_printer() {
    use Arg::*;
    let needed = FREE;
    let returned = |n: u32| FREE + 0x10 + 4 * n;
    let (info1, info5, info2) = (FREE + 0x40, FREE + 0x140, FREE + 0x240);
    let enum_printers = |flags: u32, level: u32, buf: Arg, size: u32, n: u32| {
        let args = [
            I(flags),
            I(0),
            I(level),
            buf,
            I(size),
            At(needed),
            At(returned(n)),
        ];
        call("EnumPrintersA", &args)
    };
    let shared = PRINTER_ENUM_LOCAL | PRINTER_ENUM_SHARED;
    let calls = [
        enum_printers(PRINTER_ENUM_LOCAL, 2, I(0), 0, 0),
        call("GetLastError", &[]),
        enum_printers(PRINTER_ENUM_NETWORK, 2, At(info2), 0x800, 1),
        enum_printers(shared, 2, At(info2), 0x800, 2),
        enum_printers(PRINTER_ENUM_LOCAL, 4, At(info2), 0x800, 3),
        call("GetLastError", &[]),
        enum_printers(PRINTER_ENUM_LOCAL, 1, At(info1), 0x100, 4),
        enum_printers(PRINTER_ENUM_LOCAL, 5, At(info5), 0x100, 5),
        enum_printers(PRINTER_ENUM_LOCAL, 2, At(info2), 0x800, 6),
    ];
    let (exe, at) = program(&data(), &calls);
    let png = rust_dos::printer::PrinterOutput::Png;
    let cpu = printer_machine("enum_printers", exe, png);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    let count = |n: u32| peek(&cpu, at + returned(n));
    assert_eq!((r[0], r[1]), (0, ERROR_INSUFFICIENT_BUFFER));
    assert_eq!((r[2], count(1)), (1, 0), "a network's printers");
    assert_eq!((r[3], count(2)), (1, 0), "the shared printers");
    assert_eq!((r[4], r[5]), (0, ERROR_INVALID_LEVEL));
    assert_eq!((r[6], r[7], r[8]), (1, 1, 1));
    assert_eq!((count(4), count(5), count(6)), (1, 1, 1), "one printer");
    let field = |b: u32, i: u32| peek(&cpu, at + b + 4 * i);
    let text = |b: u32, i: u32| peek_str(&cpu, field(b, i));
    assert_eq!(field(info1, 0), 0x0080_0000, "PRINTER_ENUM_ICON8");
    assert_eq!(text(info1, 1), "rust-dos Printer,RUSTDOS,");
    assert_eq!(text(info1, 2), "rust-dos Printer");
    assert_eq!(text(info5, 0), "rust-dos Printer");
    assert_eq!(text(info5, 1), "LPT1:");
    assert_eq!(field(info5, 2), 0x44, "PRINTER_ATTRIBUTE_DEFAULT | LOCAL");
    assert_eq!((field(info5, 3), field(info5, 4)), (15_000, 45_000));
    let empty = [("pServerName", 0), ("pShareName", 2), ("pComment", 5), ("pLocation", 6)];
    for (name, i) in empty {
        assert_eq!(field(info2, i), 0, "{name}");
    }
    assert_eq!(text(info2, 1), "rust-dos Printer");
    assert_eq!(text(info2, 3), "LPT1:");
    assert_eq!(text(info2, 4), "RUSTDOS");
    let mode = field(info2, 7);
    assert_eq!(peek_str(&cpu, mode), "rust-dos Printer", "pDevMode");
    assert_eq!(peek16(&cpu, mode + 36), 148, "dmSize");
    assert_eq!(text(info2, 10), "RAW");
    assert_eq!(field(info2, 13), 0x44, "PRINTER_ATTRIBUTE_DEFAULT | LOCAL");
}

/// Without a printer (`output=none`), EnumPrintersA finds none: it
/// succeeds, and needs no room.
#[test]
fn enum_printers_without_a_printer_finds_none() {
    use Arg::*;
    let (needed, returned) = (FREE, FREE + 4);
    let args = [
        I(PRINTER_ENUM_LOCAL),
        I(0),
        I(2),
        I(0),
        I(0),
        At(needed),
        At(returned),
    ];
    let calls = [call("EnumPrintersA", &args)];
    let (exe, at) = program(&data(), &calls);
    let none = rust_dos::printer::PrinterOutput::None;
    let cpu = printer_machine("enum_printers_none", exe, none);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[0], 1);
    assert_eq!(peek(&cpu, at + needed), 0, "needed");
    assert_eq!(peek(&cpu, at + returned), 0, "returned");
}

/// DocumentPropertiesA's modes: copy the DEVMODEA out, take the one in.
const DM_OUT_BUFFER: u32 = 2;
const DM_IN_BUFFER: u32 = 8;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INVALID_PRINTER_NAME: u32 = 1801;

/// OpenPrinterA opens the printer by its name, in any case, and no
/// other name, putting 0 in the handle then. DocumentPropertiesA gives
/// the size of the printer's DEVMODEA for mode 0, the DEVMODEA for
/// DM_OUT_BUFFER, turned to landscape by a DEVMODEA that asks for it
/// with DM_IN_BUFFER, and -1 for a handle that isn't the printer's.
/// ClosePrinter closes the printer's handle and no other. Setup Factory
/// 7's runtime imports the three.
#[test]
fn open_printer_gives_its_devmode() {
    use Arg::*;
    let (name, other, handle, bad) = (FREE, FREE + 0x20, FREE + 0x40, FREE + 0x44);
    let (input, out, turned) = (FREE + 0x100, FREE + 0x200, FREE + 0x300);
    let mut d = data();
    put(&mut d, name, b"RUST-DOS PRINTER\0");
    put(&mut d, other, b"rust-dos\0");
    put32(&mut d, bad, 0xFFFF_FFFF);
    // dmFields with DM_ORIENTATION, and dmOrientation DMORIENT_LANDSCAPE.
    put32(&mut d, input + 40, 1);
    put(&mut d, input + 44, &2u16.to_le_bytes());
    let props = |printer: Arg, output: Arg, given: Arg, mode: u32| {
        let args = [I(0), printer, At(name), output, given, I(mode)];
        call("DocumentPropertiesA", &args)
    };
    let both = DM_OUT_BUFFER | DM_IN_BUFFER;
    let calls = [
        call("OpenPrinterA", &[At(other), At(bad), I(0)]),
        call("GetLastError", &[]),
        call("OpenPrinterA", &[At(name), At(handle), I(0)]),
        props(Mem(handle), I(0), I(0), 0),
        props(Mem(handle), At(out), I(0), DM_OUT_BUFFER),
        props(Mem(handle), At(turned), At(input), both),
        props(I(0x1234), At(out), I(0), DM_OUT_BUFFER),
        call("GetLastError", &[]),
        call("ClosePrinter", &[Mem(handle)]),
        call("ClosePrinter", &[I(0x1234)]),
        call("GetLastError", &[]),
    ];
    let (exe, at) = program(&d, &calls);
    let png = rust_dos::printer::PrinterOutput::Png;
    let cpu = printer_machine("open_printer", exe, png);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[0], r[1]), (0, ERROR_INVALID_PRINTER_NAME));
    assert_eq!(peek(&cpu, at + bad), 0, "no handle for another name");
    assert_eq!(r[2], 1);
    assert_ne!(peek(&cpu, at + handle), 0, "the printer's handle");
    assert_eq!(r[3], 148, "the DEVMODEA's size");
    assert_eq!(r[4], 1, "IDOK");
    assert_eq!(peek_str(&cpu, at + out), "rust-dos Printer");
    assert_eq!(peek16(&cpu, at + out + 36), 148, "dmSize");
    assert_eq!(peek16(&cpu, at + out + 44), 1, "portrait");
    assert_eq!(r[5], 1, "IDOK");
    assert_eq!(peek16(&cpu, at + turned + 44), 2, "landscape");
    assert_eq!((r[6], r[7]), (u32::MAX, ERROR_INVALID_HANDLE));
    assert_eq!(r[8], 1);
    assert_eq!((r[9], r[10]), (0, ERROR_INVALID_HANDLE));
}

/// Without a printer (`output=none`), OpenPrinterA finds none by the
/// printer's name.
#[test]
fn open_printer_without_a_printer_fails() {
    use Arg::*;
    let (name, handle) = (FREE, FREE + 0x20);
    let mut d = data();
    put(&mut d, name, b"rust-dos Printer\0");
    let calls = [
        call("OpenPrinterA", &[At(name), At(handle), I(0)]),
        call("GetLastError", &[]),
    ];
    let (exe, at) = program(&d, &calls);
    let none = rust_dos::printer::PrinterOutput::None;
    let cpu = printer_machine("open_printer_none", exe, none);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[0], r[1]), (0, ERROR_INVALID_PRINTER_NAME));
    assert_eq!(peek(&cpu, at + handle), 0);
}

/// The Print dialog, with `flags` and pages 2 to 3 of 1 to 9 asked for
/// in 2 copies, closed by the timer procedure `press` (OK or Cancel):
/// the machine, the PRINTDLGA's address, and the results of PrintDlgA,
/// CommDlgExtendedError and GetDeviceCaps(hDC, TECHNOLOGY).
fn print_dialog(test: &str, flags: u32, press: Arg) -> (Box<Cpu>, u32, Vec<u32>) {
    use Arg::*;
    let pd = FREE;
    let mut d = data();
    print_dlg(&mut d, pd, flags);
    let fields = [
        (PD_FROM, 2u16),
        (PD_TO, 3),
        (PD_MIN, 1),
        (PD_MAX, 9),
        (PD_COPIES, 2),
    ];
    for (field, value) in fields {
        put(&mut d, pd + field, &value.to_le_bytes());
    }
    let calls = [
        call("SetTimer", &[I(0), I(0), I(100), press]),
        call("PrintDlgA", &[At(pd)]),
        call("CommDlgExtendedError", &[]),
        call("GetDeviceCaps", &[Mem(pd + PD_DC), I(TECHNOLOGY)]),
    ];
    let (exe, at) = program(&d, &calls);
    let png = rust_dos::printer::PrinterOutput::Png;
    let cpu = printer_machine(test, exe, png);
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len())[1..].to_vec();
    (cpu, at + pd, r)
}

/// OK in the Print dialog gives what it showed: the pages and copies
/// the program asked for, PD_PAGENUMS, the printer's DEVMODE and
/// DEVNAMES, and its DC.
#[test]
fn print_dlg_ok_gives_the_printer_and_the_pages() {
    let flags = PD_RETURNDC | PD_PAGENUMS;
    let (cpu, pd, r) = print_dialog("print_ok", flags, Arg::Press);
    assert_eq!((r[0], r[1]), (1, 0));
    assert_eq!(r[2], DT_RASPRINTER, "the DC is the printer's");
    assert_eq!(peek(&cpu, pd + PD_FLAGS) & flags, flags);
    assert_eq!(peek16(&cpu, pd + PD_FROM), 2);
    assert_eq!(peek16(&cpu, pd + PD_TO), 3);
    assert_eq!(peek16(&cpu, pd + PD_COPIES), 2);
    assert_ne!(peek(&cpu, pd + PD_DEVMODE), 0);
    assert_ne!(peek(&cpu, pd + PD_DEVNAMES), 0);
}

/// Cancel in the Print dialog: FALSE, no error, and no DC.
#[test]
fn print_dlg_cancel_gives_nothing() {
    let (cpu, pd, r) = print_dialog("print_cancel", PD_RETURNDC, Arg::Cancel);
    assert_eq!((r[0], r[1]), (0, 0));
    assert_eq!(peek(&cpu, pd + PD_DC), 0);
}

// CHOOSEFONTA's fields and flags (CF_*), and LOGFONTA's.
const CF_SCREENFONTS: u32 = 0x0001;
const CF_INITTOLOGFONTSTRUCT: u32 = 0x0040;
const CF_USESTYLE: u32 = 0x0080;
const CF_LIMITSIZE: u32 = 0x2000;
const CF_EFFECTS: u32 = 0x0100;
const CF_SELECTSCRIPT: u32 = 0x0040_0000;
const CF_LOGFONT: u32 = 12;
const CF_POINTS: u32 = 16;
const CF_FLAGS: u32 = 20;
const CF_COLOR: u32 = 24;
const CF_STYLE: u32 = 44;
const CF_TYPE: u32 = 48;
const CF_SIZE_MIN: u32 = 52;
const CF_SIZE_MAX: u32 = 56;
const LF_WEIGHT: u32 = 16;
const LF_ITALIC: u32 = 20;
const LF_CHARSET: u32 = 23;
const LF_OUT_PRECISION: u32 = 24;
const LF_FACE: u32 = 28;
const CFERR_MAXLESSTHANMIN: u32 = 0x2002;
const CDERR_DIALOGFAILURE: u32 = 0xFFFF;
const WM_CHOOSEFONT_SETLOGFONT: u32 = 0x0465;
const WM_CHOOSEFONT_SETFLAGS: u32 = 0x0466;
/// Where `font_dialog` has its LOGFONTA, and the one `Arg::Font` sends: of
/// a regular style, where the first is bold and italic.
const FONT: u32 = FREE + 0x40;
const FONT_SET: u32 = FREE + 0xC0;
/// The flags `Arg::Font` sends, and where it keeps the answer.
const FONT_FLAGS: u32 = CF_SCREENFONTS | CF_EFFECTS;
const FONT_ANSWER: u32 = FREE + 0x100;

/// The Font dialog of a CHOOSEFONTA with `flags` and limits of 14 to 10
/// points, whose LOGFONTA has Arial 16 pixels high, bold and italic, and
/// whose style is named Bold, closed by the timer procedure `press`: the
/// machine, the addresses of the CHOOSEFONTA, the LOGFONTA and the style's
/// name, and the results of ChooseFontA and CommDlgExtendedError.
fn font_dialog(test: &str, flags: u32, press: Arg) -> (Box<Cpu>, [u32; 3], Vec<u32>) {
    use Arg::*;
    let (cf, lf, style) = (FREE, FONT, FREE + 0x80);
    let mut d = data();
    put32(&mut d, cf, 60);
    put32(&mut d, cf + CF_FLAGS, flags);
    put32(&mut d, cf + CF_SIZE_MIN, 14);
    put32(&mut d, cf + CF_SIZE_MAX, 10);
    put32(&mut d, lf, -16i32 as u32);
    put32(&mut d, lf + LF_WEIGHT, 700);
    put(&mut d, lf + LF_ITALIC, &[1]);
    put(&mut d, lf + LF_FACE, b"Arial\0");
    put(&mut d, style, b"Bold\0");
    put32(&mut d, FONT_SET, -16i32 as u32);
    put32(&mut d, FONT_SET + LF_WEIGHT, 400);
    put(&mut d, FONT_SET + LF_FACE, b"Courier New\0");
    let calls = [
        call("SetTimer", &[I(0), I(0), I(100), press]),
        call("InterlockedExchange", &[At(cf + CF_LOGFONT), At(lf)]),
        call("InterlockedExchange", &[At(cf + CF_STYLE), At(style)]),
        call("ChooseFontA", &[At(cf)]),
        call("CommDlgExtendedError", &[]),
    ];
    let (cpu, at) = run(test, &d, &calls);
    let r = results(&cpu, at, calls.len())[3..].to_vec();
    (cpu, [at + cf, at + lf, at + style], r)
}

/// OK in the Font dialog gives the font it was started with, as Windows
/// 98 SE writes it ("effects" in fixtures/probe-font-dialog): 12 points,
/// SCREEN, TRUETYPE, BOLD and ITALIC_FONTTYPE, and in the LOGFONTA FFh for
/// an italic font of its own and OUT_STROKE_PRECIS.
#[test]
fn choose_font_ok_gives_the_font() {
    let flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT;
    let (cpu, [cf, lf, style], r) = font_dialog("font_ok", flags, Arg::Press);
    assert_eq!((r[0], r[1]), (1, 0));
    assert_eq!(peek(&cpu, cf + CF_POINTS), 120);
    assert_eq!(peek(&cpu, cf + CF_FLAGS), flags, "everything is chosen");
    assert_eq!(peek16(&cpu, cf + CF_TYPE), 0x2304);
    assert_eq!(peek(&cpu, lf) as i32, -16);
    assert_eq!(peek(&cpu, lf + LF_WEIGHT), 700);
    assert_eq!(peek(&cpu, lf + LF_ITALIC), 0xFF);
    assert_eq!(peek(&cpu, lf + LF_CHARSET) & 0xFF, 0, "ANSI_CHARSET");
    let precision = peek(&cpu, lf + LF_OUT_PRECISION);
    assert_eq!(precision.to_le_bytes(), [3, 2, 1, 34]);
    assert_eq!(peek_str(&cpu, lf + LF_FACE), "Arial");
    assert_eq!(peek_str(&cpu, style), "Bold", "not without CF_USESTYLE");
}

/// Cancel leaves a LOGFONTA the dialog started from as it was, and one it
/// didn't with what it showed first: 10 points, no face, and the weight of
/// the style CF_USESTYLE names ("style by name, no font given" there).
#[test]
fn choose_font_cancel_gives_no_font() {
    let flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT;
    let (cpu, [cf, lf, _], r) = font_dialog("font_cancel", flags, Arg::Cancel);
    assert_eq!((r[0], r[1]), (0, 0));
    assert_eq!(peek(&cpu, cf + CF_POINTS), 0);
    assert_eq!(peek(&cpu, lf + LF_ITALIC), 1);
    assert_eq!(peek(&cpu, lf + LF_OUT_PRECISION), 0);

    let flags = CF_SCREENFONTS | CF_USESTYLE;
    let (cpu, [_, lf, _], r) = font_dialog("font_cancel_style", flags, Arg::Cancel);
    assert_eq!((r[0], r[1]), (0, 0));
    assert_eq!(peek(&cpu, lf) as i32, -13);
    assert_eq!(peek(&cpu, lf + LF_WEIGHT), 700);
    assert_eq!(peek(&cpu, lf + LF_ITALIC), 0);
    assert_eq!(peek_str(&cpu, lf + LF_FACE), "");
}

/// The dialog's messages, as Windows 98 SE takes them ("LOGFONT set" and
/// "flags set, effects" in fixtures/probe-font-dialog): SETLOGFONT gives
/// the style and leaves the font, and SETFLAGS takes the flags in lParam,
/// writes them and answers with the old ones, with no color chosen for the
/// CF_EFFECTS set then. The dialog works on when the program stores a value
/// in DWL_USER ("DWL_USER used" there), and keeps the script it was opened
/// for when the program's LOGFONTA changes.
#[test]
fn choose_font_takes_its_messages() {
    let flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_SELECTSCRIPT;
    let (cpu, [cf, lf, _], r) = font_dialog("font_messages", flags, Arg::Font);
    assert_eq!((r[0], r[1]), (1, 0));
    assert_eq!(peek(&cpu, cf - FREE + FONT_ANSWER), flags);
    assert_eq!(peek(&cpu, cf + CF_FLAGS), FONT_FLAGS, "a font is chosen");
    assert_eq!(peek(&cpu, cf + CF_COLOR), u32::MAX);
    assert_eq!(peek(&cpu, lf + LF_WEIGHT), 400);
    assert_eq!(peek(&cpu, lf + LF_ITALIC), 0, "nor another character set");
    assert_eq!(peek_str(&cpu, lf + LF_FACE), "Arial");
}

/// IDABORT ends the dialog with an error, as on Windows 98 SE ("IDABORT" in
/// fixtures/probe-font-dialog). The style that WM_CHOOSEFONT_SETLOGFONT gave
/// is in the program's LOGFONTA already ("LOGFONT set, asked at once"), and
/// nothing else is.
#[test]
fn choose_font_fails_with_idabort_and_keeps_the_style() {
    let flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT;
    let (cpu, [cf, lf, _], r) = font_dialog("font_abort", flags, Arg::FontAbort);
    assert_eq!((r[0], r[1]), (0, CDERR_DIALOGFAILURE));
    assert_eq!(peek(&cpu, cf + CF_POINTS), 0);
    assert_eq!(peek(&cpu, lf) as i32, -16);
    assert_eq!(peek(&cpu, lf + LF_WEIGHT), 400);
    assert_eq!(peek(&cpu, lf + LF_ITALIC) & 0xFF, 0);
    assert_eq!(peek(&cpu, lf + LF_OUT_PRECISION), 0);
}

/// Limits the wrong way round give an error and no dialog.
#[test]
fn choose_font_refuses_limits_the_wrong_way_round() {
    let (_, _, r) = font_dialog("font_limits", CF_SCREENFONTS | CF_LIMITSIZE, Arg::Cancel);
    assert_eq!((r[0], r[1]), (0, CFERR_MAXLESSTHANMIN));
}

/// OK in the Print Setup dialog gives the printer's DEVMODE, and an
/// information context of it for PD_RETURNIC.
#[test]
fn print_setup_ok_gives_the_printer() {
    let flags = PD_PRINTSETUP | PD_RETURNIC;
    let (cpu, pd, r) = print_dialog("print_setup", flags, Arg::Press);
    assert_eq!((r[0], r[1]), (1, 0));
    assert_eq!(r[2], DT_RASPRINTER, "the IC is the printer's");
    assert_ne!(peek(&cpu, pd + PD_DEVMODE), 0);
}

const OFN_ENABLEHOOK: u32 = 0x0020;
const OFN_ALLOWMULTISELECT: u32 = 0x0200;
const OFN_EXPLORER: u32 = 0x0008_0000;

/// A program opening a file with `flags`: a timer presses OK in the
/// dialog, whose file name is T.EXE. With OFN_ENABLEHOOK the hook is
/// `Arg::Hook`. What GetOpenFileNameA returned, the path it gave,
/// nFileOffset, and the selection (EM_GETSEL) of the control with the
/// focus before OK.
fn open_dialog(test: &str, flags: u32) -> (u32, String, u32, u32) {
    use Arg::*;
    let ofn = FREE;
    let file = FREE + 0x100;
    let mut d = data();
    put32(&mut d, ofn, 76);
    put(&mut d, file, b"T.EXE\0");
    put32(&mut d, ofn + 32, 260);
    put32(&mut d, ofn + 52, flags);
    let calls = [
        // lpfnHook, which only the code knows.
        call("InterlockedExchange", &[At(ofn + 68), Hook]),
        call("SetTimer", &[I(0), I(0), I(100), Press]),
        call("GetOpenFileNameA", &[At(ofn)]),
        call("CommDlgExtendedError", &[]),
    ];
    // lpstrFile: the data is where it is in every program.
    let (_, at) = program(&d, &calls);
    put32(&mut d, ofn + 28, at + file);
    let (cpu, at) = run(test, &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[3], 0, "no error");
    let offset = peek(&cpu, at + ofn + 56) & 0xFFFF;
    let selection = peek(&cpu, at + SELECTION);
    (r[2], peek_str(&cpu, at + file), offset, selection)
}

#[test]
fn the_explorer_style_open_dialog_gives_the_file_chosen() {
    let (ok, path, offset, _) = open_dialog("open_explorer", OFN_EXPLORER);
    assert_eq!(ok, 1);
    assert_eq!(path, r"C:\T.EXE");
    assert_eq!(offset, 3, "nFileOffset");
}

/// The File name box has the focus with the name the program gave
/// selected, so a name typed replaces it, as on Windows 98 SE. The
/// Explorer-style dialog gives it the focus after its hook's
/// WM_INITDIALOG, also when the hook gave the focus to another control
/// there, as Windows 98 SE's does.
#[test]
fn the_file_dialogs_select_the_file_name_they_open_with() {
    for (test, flags) in [
        ("select_explorer", OFN_EXPLORER),
        ("select_explorer_hook", OFN_EXPLORER | OFN_ENABLEHOOK),
        ("select_old", OFN_ALLOWMULTISELECT),
    ] {
        let (_, _, _, selection) = open_dialog(test, flags);
        assert_eq!(selection, 5 << 16, "{test}: T.EXE from 0 to 5");
    }
}

#[test]
fn the_old_style_open_dialog_gives_the_file_chosen() {
    let (ok, path, _, _) = open_dialog("open_old", OFN_ALLOWMULTISELECT);
    assert_eq!(ok, 1);
    assert_eq!(path.to_ascii_uppercase(), r"C:\T.EXE");
}
const OFN_OVERWRITEPROMPT: u32 = 0x0002;
const OFN_EXTENSIONDIFFERENT: u32 = 0x0400;
const OFN_PATHMUSTEXIST: u32 = 0x0800;
const OFN_FILEMUSTEXIST: u32 = 0x1000;

/// A file dialog of fixtures/probe-file-dialog-defext's cases: Save or
/// Open, its flags besides OFN_HIDEREADONLY and OFN_NOCHANGEDIR,
/// lpstrDefExt (None for NULL) and nFilterIndex, of the filters "*.wld",
/// "*.txt" and "*.*".
struct Dialog {
    save: bool,
    flags: u32,
    def_ext: Option<&'static str>,
    filter: u32,
}

/// What a dialog gave: what it returned, lpstrFile up to its two 0
/// bytes with each 0 between as '|', nFileOffset, nFileExtension,
/// OFN_EXTENSIONDIFFERENT, and the first line of the message box it
/// showed, if it showed one.
#[derive(Debug, PartialEq)]
struct Typed {
    ok: u32,
    file: String,
    offset: u32,
    ext: u32,
    ext_different: bool,
    message: String,
}

fn typed(ok: u32, file: &str, offset: u32, ext: u32, ext_different: bool) -> Typed {
    let message = String::new();
    let file = file.to_string();
    Typed {
        ok,
        file,
        offset,
        ext,
        ext_different,
        message,
    }
}

/// The dialog ended with Cancel after a message box whose first line is
/// `line`; lpstrFile then holds `file`, nFileOffset `offset`.
fn refused(line: &str, file: &str, offset: u32) -> Typed {
    Typed {
        message: line.to_string(),
        ..typed(0, file, offset, 0, false)
    }
}

/// Run `dialog` in C:\D, which holds savegame.wld, other.wld, both,
/// both.wld, bare and notes.txt, with `name` typed in the File name box
/// and OK pressed, then Cancel while a message box or the dialog is
/// still there (`Arg::Once`), as the probe does.
fn type_name(
    test: &str,
    dialog: &Dialog,
    name: &str,
    version: rust_dos::config::WindowsVersion,
) -> Typed {
    use Arg::*;
    let ofn = FREE;
    let file = FREE + 0x100;
    let filter = FREE + 0x220;
    let def_ext = FREE + 0x280;
    let dir = FREE + 0x290;
    let mut d = data();
    put32(&mut d, ofn, 76);
    assert!(name.len() < TYPED_SIZE);
    put(&mut d, TYPED, name.as_bytes());
    put32(&mut d, ofn + 24, dialog.filter);
    put32(&mut d, ofn + 32, 260);
    put32(&mut d, ofn + 52, dialog.flags | 0x0C);
    put(&mut d, filter, b"Worlds\0*.wld\0Text\0*.txt\0All\0*.*\0\0");
    put(&mut d, dir, b"C:\\D\0");
    if let Some(ext) = dialog.def_ext {
        put(&mut d, def_ext, ext.as_bytes());
    }
    let api = if dialog.save {
        "GetSaveFileNameA"
    } else {
        "GetOpenFileNameA"
    };
    let calls = [
        // lpfnHook, which only the code knows.
        call("InterlockedExchange", &[At(ofn + 68), Hook]),
        call("SetTimer", &[I(0), I(0), I(100), Once]),
        call(api, &[At(ofn)]),
        call("CommDlgExtendedError", &[]),
    ];
    // The pointers: the data is where it is in every program.
    let (_, at) = program(&d, &calls);
    put32(&mut d, ofn + 12, at + filter);
    put32(&mut d, ofn + 28, at + file);
    put32(&mut d, ofn + 44, at + dir);
    if dialog.def_ext.is_some() {
        put32(&mut d, ofn + 60, at + def_ext);
    }
    let (exe, at) = program(&d, &calls);
    let cpu = machine_on(test, exe, version);
    let folder = drive_c(test).join("D");
    fs::create_dir_all(&folder).unwrap();
    for f in [
        "savegame.wld",
        "other.wld",
        "both",
        "both.wld",
        "bare",
        "notes.txt",
    ] {
        fs::write(folder.join(f), b"x").unwrap();
    }
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[3], 0, "{test}: CommDlgExtendedError");
    let mut bytes = Vec::new();
    for i in 0..260 {
        let b = cpu.bus.read_8(physical(&cpu, at + file + i));
        let next = cpu.bus.read_8(physical(&cpu, at + file + i + 1));
        if b == 0 && (i == 0 || next == 0) {
            break;
        }
        bytes.push(if b == 0 { b'|' } else { b });
    }
    let words = peek(&cpu, at + ofn + 56);
    let message = peek_str(&cpu, at + BOX_TEXT);
    Typed {
        ok: r[2],
        file: String::from_utf8_lossy(&bytes).into_owned(),
        offset: words & 0xFFFF,
        ext: words >> 16,
        ext_different: peek(&cpu, at + ofn + 52) & OFN_EXTENSIONDIFFERENT != 0,
        message: message.lines().next().unwrap_or("").to_string(),
    }
}

/// Run each case: a name, the dialog, what was typed and what Windows
/// 98 SE gave (fixtures/probe-file-dialog-defext's results).
fn check_typed(cases: &[(&str, Dialog, &str, Typed)]) {
    check_typed_on(cases, &[rust_dos::config::WindowsVersion::Win98Se]);
}

/// The same on each of `versions`, which gave the same, each with the
/// extensions its registry has.
fn check_typed_on(
    cases: &[(&str, Dialog, &str, Typed)],
    versions: &[rust_dos::config::WindowsVersion],
) {
    for (test, dialog, name, want) in cases {
        for &version in versions {
            let test = format!("{test}_{}", version.name());
            assert_eq!(&type_name(&test, dialog, name, version), want, "{test}");
        }
    }
}

fn explorer(save: bool, flags: u32, def_ext: Option<&'static str>, filter: u32) -> Dialog {
    let flags = flags | OFN_EXPLORER;
    Dialog {
        save,
        flags,
        def_ext,
        filter,
    }
}

fn old(save: bool, flags: u32, def_ext: Option<&'static str>, filter: u32) -> Dialog {
    let flags = flags | OFN_ENABLEHOOK;
    Dialog {
        save,
        flags,
        def_ext,
        filter,
    }
}

const MUST: u32 = OFN_FILEMUSTEXIST;
const WLD: Option<&str> = Some("wld");
const EMPTY: Option<&str> = Some("");

/// Yoda Stories' Load World (#3951): its Open dialog asks for "wld"
/// with OFN_FILEMUSTEXIST, and `savegame` typed opens savegame.wld. The
/// Explorer-style Open dialog adds the extension before it checks that
/// the file is there, takes the file type's over lpstrDefExt, and keeps
/// a name without one when only that is there.
#[test]
fn the_explorer_style_open_dialog_adds_the_extension_before_its_check() {
    // Yoda Stories' flags, with its hook.
    let yoda = OFN_ENABLEHOOK | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT | MUST;
    let found = |name: &str, ext| typed(1, &format!(r"C:\D\{name}"), 5, ext, false);
    check_typed(&[
        (
            "defext_yoda",
            explorer(false, yoda, WLD, 1),
            "savegame",
            found("savegame.wld", 14),
        ),
        (
            "defext_both",
            explorer(false, MUST, WLD, 1),
            "both",
            found("both.wld", 10),
        ),
        (
            "defext_bare",
            explorer(false, MUST, WLD, 1),
            "bare",
            found("bare", 0),
        ),
        (
            "defext_missing",
            explorer(false, MUST, WLD, 1),
            "missing",
            refused("missing.wld", "", 0),
        ),
        (
            "defext_new",
            explorer(false, 0, WLD, 1),
            "missing",
            found("missing.wld", 13),
        ),
        (
            "defext_type",
            explorer(false, MUST, WLD, 2),
            "notes",
            typed(1, r"C:\D\notes.txt", 5, 11, true),
        ),
        (
            "defext_type_missing",
            explorer(false, MUST, WLD, 2),
            "savegame",
            refused("savegame.txt", "", 0),
        ),
        (
            "defext_all",
            explorer(false, 0, WLD, 3),
            "missing",
            found("missing.wld", 13),
        ),
    ]);
}

/// With lpstrDefExt NULL the Explorer-style dialogs add no extension; an
/// empty one takes the file type's.
#[test]
fn the_explorer_style_dialogs_add_none_for_a_null_default_extension() {
    let file = |name: &str, ext, other| typed(1, &format!(r"C:\D\{name}"), 5, ext, other);
    check_typed(&[
        (
            "defext_null_must",
            explorer(false, MUST, None, 1),
            "savegame",
            refused("savegame", "", 0),
        ),
        (
            "defext_null",
            explorer(false, 0, None, 1),
            "savegame",
            file("savegame", 0, false),
        ),
        (
            "defext_null_save",
            explorer(true, 0, None, 1),
            "newsave",
            file("newsave", 0, false),
        ),
        (
            "defext_empty",
            explorer(false, MUST, EMPTY, 1),
            "savegame",
            file("savegame.wld", 14, true),
        ),
        (
            "defext_empty_all",
            explorer(false, 0, EMPTY, 3),
            "missing",
            file("missing", 0, false),
        ),
        (
            "defext_empty_save",
            explorer(true, 0, EMPTY, 1),
            "newsave",
            file("newsave.wld", 13, true),
        ),
    ]);
}

/// The Explorer-style Save dialog adds the extension whether or not the
/// file is there.
#[test]
fn the_explorer_style_save_dialog_adds_the_extension() {
    let file = |name: &str, ext, other| typed(1, &format!(r"C:\D\{name}"), 5, ext, other);
    check_typed(&[
        (
            "defext_save",
            explorer(true, 0, WLD, 1),
            "newsave",
            file("newsave.wld", 13, false),
        ),
        (
            "defext_save_bare",
            explorer(true, 0, WLD, 1),
            "bare",
            file("bare.wld", 10, false),
        ),
        (
            "defext_save_type",
            explorer(true, 0, WLD, 2),
            "newsave",
            file("newsave.txt", 13, true),
        ),
    ]);
}

/// Each of several names takes the extension, and the message names a
/// missing one as typed. The folder and nFileOffset are written first.
#[test]
fn the_explorer_style_dialog_adds_the_extension_to_several_names() {
    let multi = OFN_ALLOWMULTISELECT;
    let list = |files: &str| typed(1, &format!(r"C:\D|{files}"), 5, 0, false);
    check_typed(&[
        (
            "defext_multi",
            explorer(false, multi | MUST, WLD, 1),
            r#""savegame" "other""#,
            list("savegame.wld|other.wld"),
        ),
        (
            "defext_multi_bare",
            explorer(false, multi | MUST, WLD, 1),
            r#""both" "bare""#,
            list("both.wld|bare"),
        ),
        (
            "defext_multi_new",
            explorer(false, multi, WLD, 1),
            r#""savegame" "missing""#,
            list("savegame.wld|missing.wld"),
        ),
        (
            "defext_multi_type",
            explorer(false, multi, WLD, 2),
            r#""notes" "x""#,
            list("notes.txt|x.txt"),
        ),
        (
            "defext_multi_null",
            explorer(false, multi | MUST, None, 1),
            r#""savegame" "other""#,
            refused("savegame", r"C:\D", 5),
        ),
        (
            "defext_multi_missing",
            explorer(false, multi | MUST, WLD, 1),
            r#""missing" "other""#,
            refused("missing", r"C:\D", 5),
        ),
    ]);
}

/// A typed extension stays where it is lpstrDefExt or the registry has
/// a type for it, on Windows 95 OSR2.5 and Windows 98 SE alike, each
/// with its own registered extensions (fixtures/probe-file-dialog-defext,
/// cases N5, N61, N65, N70 and N74 to N77, the same on both).
#[test]
fn the_explorer_dialogs_keep_a_registered_extension_on_95_and_98_se() {
    use rust_dos::config::WindowsVersion::{Win95, Win98Se};
    let file = |name: &str, ext, other| typed(1, &format!(r"C:\D\{name}"), 5, ext, other);
    check_typed_on(
        &[
            (
                "registered_unregistered",
                explorer(false, 0, WLD, 1),
                "new.game",
                file("new.game.wld", 14, false),
            ),
            (
                "registered_txt",
                explorer(false, 0, WLD, 1),
                "new.txt",
                file("new.txt", 9, true),
            ),
            (
                "registered_typed_default",
                explorer(false, 0, WLD, 2),
                "new.wld",
                file("new.wld", 9, false),
            ),
            (
                "registered_old_unregistered",
                old(false, 0, WLD, 1),
                "new.game",
                file("new.game", 9, true),
            ),
            (
                "registered_bmp",
                explorer(false, 0, Some("txt"), 3),
                "picture.bmp",
                file("picture.bmp", 13, true),
            ),
            (
                "registered_ini",
                explorer(false, 0, Some("txt"), 3),
                "config.ini",
                file("config.ini", 12, true),
            ),
            (
                "registered_wav_save",
                explorer(true, 0, Some("txt"), 3),
                "sound.wav",
                file("sound.wav", 11, true),
            ),
        ],
        &[Win95, Win98Se],
    );
}

/// A typed extension, quotes and OFN_NOVALIDATE, as Windows 98 SE
/// treats them (fixtures/probe-file-dialog-defext, cases N).
#[test]
fn the_file_dialogs_follow_a_typed_extension_quotes_and_no_validation() {
    const NOVALIDATE: u32 = 0x0100;
    let multi = OFN_ALLOWMULTISELECT;
    let file = |name: &str, ext, other| typed(1, &format!(r"C:\D\{name}"), 5, ext, other);
    check_typed(&[
        // An extension without a type in the registry takes lpstrDefExt.
        (
            "defext_unregistered",
            explorer(false, 0, WLD, 1),
            "new.game",
            file("new.game.wld", 14, false),
        ),
        (
            "defext_registered",
            explorer(false, 0, WLD, 1),
            "new.txt",
            file("new.txt", 9, true),
        ),
        (
            "defext_typed_default",
            explorer(false, 0, WLD, 2),
            "new.wld",
            file("new.wld", 9, false),
        ),
        (
            "defext_registered_missing",
            explorer(false, MUST, WLD, 1),
            "missing.txt",
            refused(r"C:\D\missing.txt", "", 0),
        ),
        (
            "defext_old_unregistered",
            old(false, 0, WLD, 1),
            "new.game",
            file("new.game", 9, true),
        ),
        // OFN_NOVALIDATE: no extension; the old-style dialog gives the
        // text as typed.
        (
            "defext_novalidate",
            explorer(false, NOVALIDATE, WLD, 1),
            "missing",
            file("missing", 0, false),
        ),
        (
            "defext_old_novalidate",
            old(false, NOVALIDATE, WLD, 1),
            "bare",
            typed(1, "bare", 0, 4, false),
        ),
        // Quotes: one name with no extension, a list in a dialog that
        // takes several, an invalid name in the old-style dialog.
        (
            "defext_quoted",
            explorer(true, 0, WLD, 1),
            r#""newsave""#,
            file("newsave", 0, false),
        ),
        (
            "defext_quoted_list",
            explorer(false, multi | MUST, WLD, 1),
            r#""savegame""#,
            typed(1, r"C:\D|savegame.wld", 5, 0, false),
        ),
        (
            "defext_old_quoted",
            old(false, MUST, WLD, 1),
            r#""savegame""#,
            refused(r#""savegame""#, "", 0),
        ),
        // Several names: each one checked is written.
        (
            "defext_multi_second_missing",
            explorer(false, multi | MUST, WLD, 1),
            r#""other" "missing""#,
            refused("missing", r"C:\D|other.wld", 5),
        ),
        // Quoted names where several may be chosen: the extension under
        // OFN_NOVALIDATE too, the folder's check, OFN_CREATEPROMPT as
        // OFN_FILEMUSTEXIST.
        (
            "defext_multi_novalidate",
            explorer(false, multi | NOVALIDATE, WLD, 1),
            r#""missing" "other""#,
            typed(1, r"C:\D|missing.wld|other.wld", 5, 0, false),
        ),
        (
            "defext_multi_no_folder",
            explorer(false, multi | OFN_PATHMUSTEXIST, WLD, 1),
            r#""nofolder\missing""#,
            refused(r"nofolder\missing", r"C:\D", 5),
        ),
        (
            "defext_multi_create_prompt",
            explorer(false, multi | 0x2000, WLD, 1),
            r#""missing""#,
            refused("missing", r"C:\D", 5),
        ),
    ]);
}

/// The old-style dialog adds only lpstrDefExt, before its check, keeps a
/// name without an extension when only that is there, in Save too, and
/// gives such a name an nFileExtension at its end.
#[test]
fn the_old_style_dialog_adds_the_default_extension_before_its_check() {
    let file = |name: &str, ext, other| typed(1, &format!(r"C:\D\{name}"), 5, ext, other);
    check_typed(&[
        (
            "old_defext",
            old(false, MUST, WLD, 1),
            "savegame",
            file("savegame.wld", 14, false),
        ),
        (
            "old_defext_bare",
            old(false, MUST, WLD, 1),
            "bare",
            file("bare", 9, true),
        ),
        (
            "old_defext_new",
            old(false, 0, WLD, 1),
            "missing",
            file("missing.wld", 13, false),
        ),
        (
            "old_defext_missing",
            old(false, MUST, WLD, 1),
            "missing",
            refused("missing.wld", "", 0),
        ),
        (
            "old_defext_type",
            old(false, MUST, WLD, 2),
            "notes",
            refused("notes.wld", "", 0),
        ),
        (
            "old_defext_null",
            old(false, MUST, None, 1),
            "savegame",
            refused("savegame", "", 0),
        ),
        (
            "old_defext_null_new",
            old(false, 0, None, 1),
            "savegame",
            file("savegame", 13, false),
        ),
        (
            "old_defext_empty",
            old(false, MUST, EMPTY, 1),
            "savegame",
            refused("savegame", "", 0),
        ),
        (
            "old_defext_save",
            old(true, 0, WLD, 1),
            "newsave",
            file("newsave.wld", 13, false),
        ),
        (
            "old_defext_save_bare",
            old(true, 0, WLD, 1),
            "bare",
            file("bare", 9, true),
        ),
        (
            "old_defext_save_empty",
            old(true, 0, EMPTY, 1),
            "newsave",
            file("newsave", 12, false),
        ),
    ]);
}

/// The old-style dialog's folder list shows the folders from the drive's
/// root down to the current one, then the current one's folders, in that
/// order, although the list is sorted: a folder named 1997 stays under
/// c:\, and DATA under the folder it is in.
#[test]
fn the_old_style_folder_list_keeps_the_path_in_order() {
    use Arg::*;
    let ofn = FREE;
    let file = FREE + 0x100;
    let dir = FREE + 0x200;
    let mut d = data();
    put32(&mut d, ofn, 76);
    put(&mut d, file, b"T.EXE\0");
    put(&mut d, dir, b"C:\\1997\\MOTO\0");
    put32(&mut d, ofn + 32, 260);
    put32(&mut d, ofn + 52, OFN_ALLOWMULTISELECT);
    let calls = [
        call("SetTimer", &[I(0), I(0), I(100), Press]),
        call("GetOpenFileNameA", &[At(ofn)]),
    ];
    // lpstrFile and lpstrInitialDir: the data is where it is in every
    // program.
    let (_, at) = program(&d, &calls);
    put32(&mut d, ofn + 28, at + file);
    put32(&mut d, ofn + 44, at + dir);
    let (exe, at) = program(&d, &calls);
    let cpu = machine("folder_list", exe);
    fs::create_dir_all(drive_c("folder_list").join("1997/MOTO/DATA")).unwrap();
    let (cpu, at) = run_machine(cpu, at);
    let folders: Vec<String> = (0..FOLDER_ITEMS)
        .map(|i| peek_str(&cpu, at + FOLDERS + FOLDER_SIZE * i))
        .collect();
    assert_eq!(folders, ["c:\\", "1997", "moto", "data"]);
}

/// The old-style dialog's file type box counts nFilterIndex as
/// Microsoft's OPENFILENAME reference does: lpstrFilter's pairs from 1,
/// and 0 for lpstrCustomFilter, which is the box's first entry. Iron
/// Helix gives only a custom filter, with nFilterIndex 0, and its Save
/// and Load dialogs showed an empty box (#3790). Index 0 without a custom
/// filter is the first pair, and the program gets 1 back.
#[test]
fn the_old_style_type_box_takes_the_custom_filter_as_index_0() {
    use Arg::*;
    for (test, index, custom, shown, back) in [
        ("type_custom_0", 0, true, "Helix Files", 0),
        ("type_custom_1", 1, true, "Text (*.txt)", 1),
        ("type_custom_2", 2, true, "City (*.zz)", 2),
        ("type_plain_0", 0, false, "Text (*.txt)", 1),
        ("type_plain_2", 2, false, "City (*.zz)", 2),
    ] {
        let ofn = FREE;
        let file = FREE + 0x100;
        let filter = FREE + 0x200;
        let custom_filter = FREE + 0x280;
        let mut d = data();
        put32(&mut d, ofn, 76);
        put(&mut d, file, b"T.EXE\0");
        put(&mut d, filter, b"Text (*.txt)\0*.txt\0City (*.zz)\0*.zz\0\0");
        put(&mut d, custom_filter, b"Helix Files\0*.hlx\0");
        put32(&mut d, ofn + 20, 40);
        put32(&mut d, ofn + 24, index);
        put32(&mut d, ofn + 32, 260);
        put32(&mut d, ofn + 52, OFN_ALLOWMULTISELECT);
        let calls = [
            call("SetTimer", &[I(0), I(0), I(100), Cancel]),
            call("GetOpenFileNameA", &[At(ofn)]),
        ];
        // lpstrFilter, lpstrCustomFilter and lpstrFile: the data is where
        // it is in every program.
        let (_, at) = program(&d, &calls);
        put32(&mut d, ofn + 12, at + filter);
        if custom {
            put32(&mut d, ofn + 16, at + custom_filter);
        }
        put32(&mut d, ofn + 28, at + file);
        let (cpu, at) = run(test, &d, &calls);
        assert_eq!(peek_str(&cpu, at + FILE_TYPE), shown, "{test}");
        assert_eq!(peek(&cpu, at + ofn + 24), back, "{test}: nFilterIndex");
    }
}

/// In the old-style dialog, a file name with a path keeps only its name, as
/// it is, when another drive is picked or a folder selected, so that OK
/// saves it in the folder shown, which is the folder list's selection. A
/// double click on a folder opens it and keeps the name as it is; OK while
/// the folder list has the focus, as Enter there gives it, opens the folder
/// selected only after an arrow key selected it (LBN_SELCHANGE), and is OK
/// otherwise. The folder shown is highlighted only while the list has the
/// focus. Measured on Windows 98 (fixtures/probe-old-file-dialog). The
/// Vampire's Coffin saved on its CD again after a change of drive, the path
/// kept (#3782).
#[test]
fn the_old_style_dialog_keeps_only_the_name_when_the_folder_changes() {
    use Arg::*;
    // The dialog opens in C:\SUB (c:\ and sub in the list); the folder
    // list's first folder is c:\. Picking drive C: shows its root, as
    // Windows 98 does for a Win32 program. Only selecting a folder leaves
    // the name but shows C:\SUB still; the focus alone changes nothing.
    for (test, pick, name, selected, saved) in [
        ("pick_drive", Drive, "Save1.VC", 0, r"C:\SAVE1.VC"),
        (
            "pick_folder",
            Folder,
            r"C:\OTHER\Save1.VC",
            0,
            r"C:\OTHER\SAVE1.VC",
        ),
        ("select_folder", Select, "Save1.VC", 0, r"C:\SUB\SAVE1.VC"),
        ("enter_folder", Enter, "Save1.VC", 0, r"C:\SUB\SAVE1.VC"),
        ("arrow_enter", Arrow, "Save1.VC", 0, r"C:\SAVE1.VC"),
        ("look", Look, r"C:\OTHER\Save1.VC", 1, r"C:\OTHER\SAVE1.VC"),
    ] {
        let ofn = FREE;
        let file = FREE + 0x100;
        let dir = FREE + 0x200;
        let mut d = data();
        put32(&mut d, ofn, 76);
        // Enter with no folder selected before it is OK: with the name
        // alone, it saves in the folder shown.
        let offered: &[u8] = if matches!(pick, Enter) {
            b"Save1.VC\0"
        } else {
            b"C:\\OTHER\\Save1.VC\0"
        };
        put(&mut d, file, offered);
        put(&mut d, dir, b"C:\\SUB\0");
        put32(&mut d, ofn + 32, 260);
        put32(&mut d, ofn + 52, OFN_ALLOWMULTISELECT);
        let calls = [
            call("SetTimer", &[I(0), I(0), I(100), pick]),
            call("GetSaveFileNameA", &[At(ofn)]),
        ];
        // lpstrFile and lpstrInitialDir: the data is where it is in
        // every program.
        let (_, at) = program(&d, &calls);
        put32(&mut d, ofn + 28, at + file);
        put32(&mut d, ofn + 44, at + dir);
        let (exe, at) = program(&d, &calls);
        let cpu = machine(test, exe);
        fs::create_dir_all(drive_c(test).join("SUB")).unwrap();
        fs::create_dir_all(drive_c(test).join("OTHER")).unwrap();
        let (cpu, at) = run_machine(cpu, at);
        let r = results(&cpu, at, calls.len());
        assert_eq!(r[1], 1, "{test}: saved");
        assert_eq!(peek_str(&cpu, at + NAME), name, "{test}: the File name box");
        assert_eq!(
            peek(&cpu, at + FOLDER_SELECTED),
            selected,
            "{test}: the folder shown"
        );
        if test == "pick_folder" {
            // The selection is highlighted only while the list has the
            // focus: white, the highlight's navy, white again.
            let colours: Vec<u32> = (0..3).map(|i| peek(&cpu, at + HIGHLIGHT + 4 * i)).collect();
            assert_eq!(
                colours,
                [0xFF_FFFF, 0x80_0000, 0xFF_FFFF],
                "{test}: the highlight"
            );
        }
        let path = peek_str(&cpu, at + file);
        assert_eq!(path.to_ascii_uppercase(), saved, "{test}: {path}");
        // The name as it was typed: a Win32 program's isn't upper-cased.
        assert!(path.ends_with("Save1.VC"), "{test}: {path}");
    }
}

/// The Explorer-style dialog's Look in box shows a folder by its long
/// name, as Windows 98's shows the shell's name for it, when the program
/// names the folder by its short name: Enemy Nations runs from
/// `C:\WINDWA~1\ENEMYN~1`.
#[test]
fn the_look_in_box_shows_a_folders_long_name() {
    use Arg::*;
    let ofn = FREE;
    let file = FREE + 0x100;
    let dir = FREE + 0x200;
    let mut d = data();
    put32(&mut d, ofn, 76);
    put(&mut d, file, b"T.EXE\0");
    put(&mut d, dir, b"C:\\ENEMYN~1\0");
    put32(&mut d, ofn + 32, 260);
    put32(&mut d, ofn + 52, OFN_EXPLORER);
    let calls = [
        call("SetTimer", &[I(0), I(0), I(100), Press]),
        call("GetOpenFileNameA", &[At(ofn)]),
    ];
    // lpstrFile and lpstrInitialDir: the data is where it is in every
    // program.
    let (_, at) = program(&d, &calls);
    put32(&mut d, ofn + 28, at + file);
    put32(&mut d, ofn + 44, at + dir);
    let (exe, at) = program(&d, &calls);
    let cpu = machine("look_in_long", exe);
    fs::create_dir_all(drive_c("look_in_long").join("Enemy Nations")).unwrap();
    let (cpu, at) = run_machine(cpu, at);
    assert_eq!(peek_str(&cpu, at + LOOK_IN), "Enemy Nations");
}

/// A file name with a wildcard is the Explorer-style dialog's filter
/// from the start, whatever the filters are: Streets of SimCity's
/// Player's Choice opens its cities folder with `cities\*.sc2` and a
/// filter whose pattern is garbage.
#[test]
fn the_explorer_dialog_filters_by_a_wildcard_file_name() {
    use Arg::*;
    let ofn = FREE;
    let file = FREE + 0x100;
    let filter = FREE + 0x200;
    let mut d = data();
    put32(&mut d, ofn, 76);
    put(&mut d, file, b"C:\\DATA\\*.ZZ\0");
    put(&mut d, filter, b"Files (*.zz)\0Z\0\0");
    put32(&mut d, ofn + 32, 260);
    put32(&mut d, ofn + 52, OFN_EXPLORER);
    let calls = [
        call("SetTimer", &[I(0), I(0), I(100), Cancel]),
        call("GetOpenFileNameA", &[At(ofn)]),
    ];
    // lpstrFilter and lpstrFile: the data is where it is in every
    // program.
    let (_, at) = program(&d, &calls);
    put32(&mut d, ofn + 12, at + filter);
    put32(&mut d, ofn + 28, at + file);
    let (exe, at) = program(&d, &calls);
    let cpu = machine("wildcard_name", exe);
    let dir = drive_c("wildcard_name").join("DATA");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("CITY.ZZ"), b"").unwrap();
    fs::write(dir.join("NOTES.TXT"), b"").unwrap();
    let (cpu, at) = run_machine(cpu, at);
    let files: Vec<String> = (0..2)
        .map(|i| peek_str(&cpu, at + FOLDERS + FOLDER_SIZE * i).to_ascii_uppercase())
        .collect();
    assert_eq!(files, ["CITY.ZZ", ""]);
}

#[test]
fn a_tree_view_sorts_selects_and_deletes_its_items() {
    use Arg::*;
    const TVM_INSERTITEMA: u32 = 0x1100;
    const TVM_DELETEITEM: u32 = 0x1101;
    const TVM_GETCOUNT: u32 = 0x1105;
    const TVM_GETNEXTITEM: u32 = 0x110A;
    const TVM_SELECTITEM: u32 = 0x110B;
    const TVI_ROOT: u32 = 0xFFFF_0000;
    const TVI_SORT: u32 = 0xFFFF_0003;
    const TVIF_TEXT: u32 = 1;
    const TVGN_ROOT: u32 = 0;
    const TVGN_NEXT: u32 = 1;
    const TVGN_CARET: u32 = 9;
    const S_TREE: u32 = 0x260;
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TREE, b"SysTreeView32\0");
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TREE, 0, 200, 100, 1, 1),
        send(2, TVM_INSERTITEMA, I(0), At(FREE)),
        send(2, TVM_INSERTITEMA, I(0), At(FREE + 0x40)),
        send(2, TVM_GETNEXTITEM, I(TVGN_ROOT), I(0)),
        send(2, TVM_GETCOUNT, I(0), I(0)),
        send(2, TVM_SELECTITEM, I(TVGN_CARET), Res(3)),
        send(2, TVM_GETNEXTITEM, I(TVGN_CARET), I(0)),
        send(2, TVM_DELETEITEM, I(0), Res(4)),
        send(2, TVM_GETNEXTITEM, I(TVGN_ROOT), I(0)),
        send(2, TVM_GETNEXTITEM, I(TVGN_NEXT), Res(3)),
        send(2, TVM_DELETEITEM, I(0), I(TVI_ROOT)),
        send(2, TVM_GETCOUNT, I(0), I(0)),
    ];
    // The labels' addresses: the data is where the program has it.
    let (_, base) = program(&d, &calls);
    // Two TVINSERTSTRUCTs, "b" then "a", sorted in at the root.
    for (n, label) in [b"b\0", b"a\0"].iter().enumerate() {
        let at = FREE + 0x40 * n as u32;
        let text = FREE + 0x100 + 0x10 * n as u32;
        put(&mut d, text, *label);
        put32(&mut d, at, TVI_ROOT);
        put32(&mut d, at + 4, TVI_SORT);
        put32(&mut d, at + 8, TVIF_TEXT);
        put32(&mut d, at + 24, base + text);
    }
    let (cpu, at) = run("treeview", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the tree view is made");
    assert!(r[3] != 0 && r[4] != 0 && r[3] != r[4]);
    assert_eq!(r[5], r[4], "\"a\" is sorted in before \"b\"");
    assert_eq!(r[6], 2);
    assert_eq!((r[7], r[8]), (1, r[3]), "\"b\" is selected");
    assert_eq!(r[9], 1);
    assert_eq!((r[10], r[11]), (r[3], 0), "\"b\" is left alone");
    assert_eq!((r[12], r[13]), (1, 0), "TVI_ROOT deletes them all");
}

/// A toolbar as COMDLG32's file dialog makes one: the view bitmap of
/// COMCTL32, buttons without text, and a string after them, which
/// adds no text row.
#[test]
fn a_toolbar_without_text_rows_keeps_none() {
    use Arg::*;
    const TB_ADDBITMAP: u32 = 0x0413;
    const TB_ADDBUTTONSA: u32 = 0x0414;
    const TB_BUTTONCOUNT: u32 = 0x0418;
    const TB_ADDSTRINGA: u32 = 0x041C;
    const TB_BUTTONSTRUCTSIZE: u32 = 0x041E;
    const TB_AUTOSIZE: u32 = 0x0421;
    const TB_GETIMAGELIST: u32 = 0x0431;
    const TB_SETMAXTEXTROWS: u32 = 0x043C;
    const TB_GETTEXTROWS: u32 = 0x043D;
    const TBSTYLE_FLAT: u32 = 0x0800;
    const TBSTYLE_TOOLTIPS: u32 = 0x0100;
    const S_TOOLBAR: u32 = 0x260;
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TOOLBAR, b"ToolbarWindow32\0");
    // TBADDBITMAP: HINST_COMMCTRL, IDB_VIEW_SMALL_COLOR.
    put32(&mut d, FREE, 0xFFFF_FFFF);
    put32(&mut d, FREE + 4, 4);
    // Two TBBUTTONs: images 8 and 9, enabled, no text.
    for (i, (image, id)) in [(8u32, 0xA001u32), (9, 0xA002)].iter().enumerate() {
        let at = FREE + 0x20 + 20 * i as u32;
        put32(&mut d, at, *image);
        put32(&mut d, at + 4, *id);
        put32(&mut d, at + 8, 0x04);
    }
    put(&mut d, FREE + 0x80, b"winetestwinetest\0\0");
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TOOLBAR, TBSTYLE_FLAT | TBSTYLE_TOOLTIPS, 100, 30, 1, 1),
        send(2, TB_BUTTONSTRUCTSIZE, I(20), I(0)),
        send(2, TB_SETMAXTEXTROWS, I(0), I(0)),
        send(2, TB_ADDBITMAP, I(12), At(FREE)),
        send(2, TB_GETIMAGELIST, I(0), I(0)),
        send(2, TB_ADDBUTTONSA, I(2), At(FREE + 0x20)),
        send(2, TB_AUTOSIZE, I(0), I(0)),
        send(2, TB_ADDSTRINGA, I(0), At(FREE + 0x80)),
        send(2, TB_GETTEXTROWS, I(0), I(0)),
        send(2, TB_BUTTONCOUNT, I(0), I(0)),
        call("ImageList_GetImageCount", &[Res(6)]),
    ];
    let (cpu, at) = run("toolbar", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the toolbar is made");
    assert_eq!(r[5], 0, "the view bitmap's images start at 0");
    assert_ne!(r[6], 0, "TB_ADDBITMAP made an image list");
    assert_eq!(r[9], 0, "the string is the first");
    assert_eq!(r[10], 0, "no text rows");
    assert_eq!(r[11], 2);
    assert_eq!(r[12], 12, "the view bitmap has 12 images");
}

/// CreateToolbarEx makes the toolbar, adds the bitmap and the buttons.
#[test]
fn create_toolbar_ex_adds_the_bitmap_and_buttons() {
    use Arg::*;
    const TB_BUTTONCOUNT: u32 = 0x0418;
    const TB_GETBUTTONSIZE: u32 = 0x043A;
    const TB_GETIMAGELIST: u32 = 0x0431;
    let mut d = data();
    strings(&mut d);
    for (i, id) in [0x100u32, 0x101, 0x102].iter().enumerate() {
        let at = FREE + 20 * i as u32;
        put32(&mut d, at, i as u32);
        put32(&mut d, at + 4, *id);
        put32(&mut d, at + 8, 0x04);
    }
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        call(
            "CreateToolbarEx",
            &[
                Res(1),
                I(WS_CHILD | WS_VISIBLE),
                I(7),
                I(15),
                I(0xFFFF_FFFF),
                I(0),
                At(FREE),
                I(3),
                I(0),
                I(0),
                I(16),
                I(16),
                I(20),
            ],
        ),
        send(2, TB_BUTTONCOUNT, I(0), I(0)),
        send(2, TB_GETBUTTONSIZE, I(0), I(0)),
        send(2, TB_GETIMAGELIST, I(0), I(0)),
        call("ImageList_GetImageCount", &[Res(5)]),
        call("GetWindowLongA", &[Res(2), I(-12i32 as u32)]),
    ];
    let (cpu, at) = run("toolbarex", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the toolbar is made");
    assert_eq!(r[3], 3);
    assert_eq!(
        r[4],
        23 | (22 << 16),
        "16 by 16 images make 23 by 22 buttons"
    );
    assert_eq!(r[6], 15, "the standard bitmap has 15 images");
    assert_eq!(r[7], 7, "the id");
}

#[test]
fn a_status_bar_keeps_the_text_of_its_parts() {
    use Arg::*;
    const SB_SETTEXTA: u32 = 0x0401;
    const SB_GETTEXTA: u32 = 0x0402;
    const SB_SETPARTS: u32 = 0x0404;
    const SB_GETPARTS: u32 = 0x0406;
    const SB_GETTEXTLENGTHA: u32 = 0x0403;
    let mut d = data();
    strings(&mut d);
    put(&mut d, FREE, b"Ready\0");
    put(&mut d, FREE + 0x10, b"Two\0");
    for (i, x) in [50u32, 100, u32::MAX].iter().enumerate() {
        put32(&mut d, FREE + 0x20 + 4 * i as u32, *x);
    }
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        call(
            "CreateStatusWindowA",
            &[I(WS_CHILD | WS_VISIBLE), At(FREE), Res(1), I(7)],
        ),
        send(2, SB_GETTEXTLENGTHA, I(0), I(0)),
        send(2, SB_SETPARTS, I(3), At(FREE + 0x20)),
        send(2, SB_GETPARTS, I(3), At(FREE + 0x40)),
        send(2, SB_SETTEXTA, I(1), At(FREE + 0x10)),
        send(2, SB_GETTEXTA, I(1), At(FREE + 0x60)),
        send(2, SB_GETTEXTLENGTHA, I(2), I(0)),
    ];
    let (cpu, at) = run("status", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the status bar is made");
    assert_eq!(r[3] & 0xFFFF, 5, "part 0 has the window's text");
    assert_eq!((r[4], r[5]), (1, 3));
    let parts: Vec<u32> = (0..3)
        .map(|i| peek(&cpu, at + FREE + 0x40 + 4 * i))
        .collect();
    assert_eq!(parts, [50, 100, u32::MAX]);
    assert_eq!(r[7] & 0xFFFF, 3);
    assert_eq!(peek_str(&cpu, at + FREE + 0x60), "Two");
    assert_eq!(r[8], 0, "part 2 has no text");
}

/// A status bar with a dialog frame of its own keeps its client area as
/// tall as a bar without one, and puts the frame around it, past its
/// parent's edges, as Windows 98 SE does. The probe is
/// `data/win98-statusbar-frame.c`, and these are its results there for
/// the style of Chaos Gate's Mission Builder's bar (#2955) and for the
/// same bar without the frame.
#[test]
fn a_status_bar_puts_its_own_frame_around_its_client_area() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
    const WS_DLGFRAME: u32 = 0x0040_0000;
    const CCS_BOTTOM: u32 = 0x0003;
    const SBARS_SIZEGRIP: u32 = 0x0100;
    const SB_SETPARTS: u32 = 0x0404;
    const SB_GETRECT: u32 = 0x040A;
    const GWL_EXSTYLE: u32 = -20i32 as u32;
    const SWP_NOZORDER: u32 = 0x0004;
    const PARTS: u32 = FREE + 0x10;
    let plain = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | CCS_BOTTOM | SBARS_SIZEGRIP;
    let mut d = data();
    strings(&mut d);
    put(&mut d, FREE, b"Ready\0");
    for (i, x) in [200u32, 300, 400, 480, 560, u32::MAX].iter().enumerate() {
        put32(&mut d, PARTS + 4 * i as u32, *x);
    }
    // A bar made by the call at `n`, its rectangles kept at `out`. It is
    // moved where the Mission Builder moves its bar with MoveWindow,
    // which the bar's WM_SIZE undoes. SetWindowPos with SWP_NOZORDER
    // stands in for MoveWindow, which the test program doesn't import.
    let bar = |n: usize, style: u32, out: u32| {
        [
            call("CreateStatusWindowA", &[I(style), At(FREE), Res(1), I(1)]),
            send(n, SB_SETPARTS, I(6), At(PARTS)),
            call(
                "SetWindowPos",
                &[Res(n), I(0), I(0), I(414), I(633), I(21), I(SWP_NOZORDER)],
            ),
            call("GetWindowRect", &[Res(n), At(out)]),
            call("GetClientRect", &[Res(n), At(out + 0x10)]),
            send(n, SB_GETRECT, I(0), At(out + 0x20)),
            call("GetWindowLongA", &[Res(n), I(GWL_EXSTYLE)]),
            call("DestroyWindow", &[Res(n)]),
        ]
    };
    let mut calls = vec![
        call("InitCommonControls", &[]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_STATIC),
                I(0),
                I(WS_POPUP | WS_VISIBLE),
                I(0),
                I(0),
                I(640),
                I(480),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
    ];
    calls.extend(bar(2, plain | WS_DLGFRAME, FREE + 0x100));
    calls.extend(bar(10, plain, FREE + 0x140));
    let (cpu, at) = run("status_frame", &d, &calls);
    let r = results(&cpu, at, calls.len());
    let rect = |off: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, at + FREE + off + 4 * i) as i32)
            .collect()
    };
    assert_ne!(r[2], 0, "the framed bar is made");
    assert_eq!(rect(0x100), [-3, 457, 643, 483], "the framed bar's window");
    assert_eq!(rect(0x110), [0, 0, 640, 20], "its client area");
    assert_eq!(rect(0x120), [0, 2, 200, 20], "its part 0");
    assert_eq!(r[8], 0x100, "WS_EX_WINDOWEDGE goes with the frame");
    assert_ne!(r[10], 0, "the plain bar is made");
    assert_eq!(rect(0x140), [0, 460, 640, 480], "the plain bar's window");
    assert_eq!(rect(0x150), [0, 0, 640, 20], "its client area");
    assert_eq!(rect(0x160), [0, 2, 200, 20], "its part 0");
    assert_eq!(r[16], 0, "the plain bar has no extended style");
}

#[test]
fn a_trackbar_keeps_its_position_in_its_range() {
    use Arg::*;
    const TBS_AUTOTICKS: u32 = 0x0001;
    const TBM_GETPOS: u32 = 0x0400;
    const TBM_SETPOS: u32 = 0x0405;
    const TBM_SETRANGE: u32 = 0x0406;
    const TBM_GETNUMTICS: u32 = 0x0410;
    const TBM_SETTICFREQ: u32 = 0x0414;
    const TBM_GETPAGESIZE: u32 = 0x0416;
    const S_TRACKBAR: u32 = 0x300;
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TRACKBAR, b"msctls_trackbar32\0");
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TRACKBAR, TBS_AUTOTICKS, 200, 30, 1, 1),
        send(2, TBM_SETRANGE, I(1), I(50 << 16)),
        send(2, TBM_SETPOS, I(1), I(80)),
        send(2, TBM_GETPOS, I(0), I(0)),
        send(2, TBM_GETPAGESIZE, I(0), I(0)),
        send(2, TBM_SETTICFREQ, I(10), I(0)),
        send(2, TBM_GETNUMTICS, I(0), I(0)),
    ];
    let (cpu, at) = run("trackbar", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the trackbar is made");
    assert_eq!(r[5], 50, "a position past the range stops at its end");
    assert_eq!(r[6], 10, "a page is a fifth of the range");
    // Tics at 10, 20, 30 and 40, and the two ends.
    assert_eq!(r[8], 6);
}

/// Where the data of a program making `calls` is: the data comes before
/// the code, so its address doesn't change with what it holds.
fn data_address(calls: &[Call]) -> u32 {
    program(&data(), calls).1
}

#[test]
fn a_tab_control_keeps_its_items_and_selection() {
    use Arg::*;
    const S_TAB: u32 = 0x260;
    const TCIF_TEXT: u32 = 0x0001;
    const TCM_GETITEMCOUNT: u32 = 0x1304;
    const TCM_GETITEMA: u32 = 0x1305;
    const TCM_INSERTITEMA: u32 = 0x1307;
    const TCM_GETCURSEL: u32 = 0x130B;
    const TCM_SETCURSEL: u32 = 0x130C;
    let item = |text: u32| [TCIF_TEXT, 0, 0, text, 32, 0, 0];
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TAB, 0, 200, 100, 1, 1),
        send(2, TCM_INSERTITEMA, I(0), At(FREE)),
        send(2, TCM_INSERTITEMA, I(1), At(FREE + 0x20)),
        send(2, TCM_GETITEMCOUNT, I(0), I(0)),
        send(2, TCM_GETCURSEL, I(0), I(0)),
        send(2, TCM_SETCURSEL, I(1), I(0)),
        send(2, TCM_GETCURSEL, I(0), I(0)),
        send(2, TCM_SETCURSEL, I(5), I(0)),
        send(2, TCM_GETITEMA, I(1), At(FREE + 0x40)),
    ];
    let base = data_address(&calls);
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TAB, b"SysTabControl32\0");
    put(&mut d, FREE + 0x100, b"One\0");
    put(&mut d, FREE + 0x110, b"Two\0");
    for (at, words) in [
        (FREE, item(base + FREE + 0x100)),
        (FREE + 0x20, item(base + FREE + 0x110)),
        (FREE + 0x40, item(base + FREE + 0x180)),
    ] {
        for (i, w) in words.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *w);
        }
    }
    let (cpu, at) = run("tab", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the tab control is made");
    assert_eq!((r[3], r[4], r[5]), (0, 1, 2));
    assert_eq!(r[6], 0, "the first item is selected");
    assert_eq!((r[7], r[8]), (0, 1), "SETCURSEL gives the one before");
    assert_eq!(r[9], u32::MAX, "there is no item 5");
    assert_eq!(r[10], 1);
    assert_eq!(peek_str(&cpu, at + FREE + 0x180), "Two");
}

/// Selecting a tab, and the focus coming to the control, draw the tabs
/// again, and only them: a page that is a child of the control, which
/// has no WS_CLIPCHILDREN, keeps what it drew. Zanzarah's settings
/// dialog has its pages there, and they came out blank when the control
/// erased its whole client area over them.
#[test]
fn selecting_a_tab_leaves_a_child_page_alone() {
    use Arg::*;
    const S_TAB: u32 = 0x260;
    const TCIF_TEXT: u32 = 0x0001;
    const TCM_INSERTITEMA: u32 = 0x1307;
    const TCM_SETCURSEL: u32 = 0x130C;
    const WM_SETFOCUS: u32 = 0x0007;
    const PAGE_RECT: u32 = FREE + 0x200;
    const TABS_RECT: u32 = FREE + 0x210;
    let item = |text: u32| [TCIF_TEXT, 0, 0, text, 32, 0, 0];
    let page = call(
        "CreateWindowExA",
        &[
            I(0),
            At(S_STATIC),
            I(0),
            I(WS_CHILD | WS_VISIBLE),
            I(4),
            I(40),
            I(190),
            I(100),
            Res(2),
            I(2),
            I(0),
            I(0),
        ],
    );
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TAB, 0, 200, 150, 1, 1),
        send(2, TCM_INSERTITEMA, I(0), At(FREE)),
        send(2, TCM_INSERTITEMA, I(1), At(FREE + 0x20)),
        page,
        call("ValidateRect", &[Res(2), I(0)]),
        call("ValidateRect", &[Res(5), I(0)]),
        send(2, TCM_SETCURSEL, I(1), I(0)),
        send(2, WM_SETFOCUS, I(0), I(0)),
        call("GetUpdateRect", &[Res(5), At(PAGE_RECT), I(0)]),
        call("GetUpdateRect", &[Res(2), At(TABS_RECT), I(0)]),
    ];
    let base = data_address(&calls);
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TAB, b"SysTabControl32\0");
    put(&mut d, FREE + 0x100, b"One\0");
    put(&mut d, FREE + 0x110, b"Two\0");
    for (at, words) in [
        (FREE, item(base + FREE + 0x100)),
        (FREE + 0x20, item(base + FREE + 0x110)),
    ] {
        for (i, w) in words.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *w);
        }
    }
    let (cpu, at) = run("tab_page", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[5], 0, "the page is made");
    assert_eq!(r[8], 0, "SETCURSEL gives the one before");
    assert_eq!(r[10], 0, "the page has nothing to draw again");
    assert_ne!(r[11], 0, "the tabs are drawn again");
    let rect: Vec<i32> = (0..4)
        .map(|i| peek(&cpu, at + TABS_RECT + 4 * i) as i32)
        .collect();
    assert_eq!(rect[..2], [0, 0], "from the top left corner");
    assert!(
        rect[3] > 0 && rect[3] < 40,
        "down to the display area, above the page: {rect:?}"
    );
}

/// Hiding a child erases what it uncovered of its parent at once, as
/// Windows does (Wine's set_window_pos: "erase parent when hiding or
/// resizing child"): the parent's WM_PAINT that comes later has nothing
/// to erase. A tab control's page shown in the place of the one hidden
/// keeps what it drew, where the erase in that WM_PAINT wiped it.
#[test]
fn hiding_a_page_erases_the_tab_control_at_once() {
    use Arg::*;
    use rust_dos::win32::user32::{self, paint::PAINT_ERASE};
    const S_TAB: u32 = 0x260;
    const SW_HIDE: u32 = 0;
    let page = call(
        "CreateWindowExA",
        &[
            I(0),
            At(S_STATIC),
            I(0),
            I(WS_CHILD | WS_VISIBLE),
            I(4),
            I(40),
            I(190),
            I(100),
            Res(2),
            I(2),
            I(0),
            I(0),
        ],
    );
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TAB, 0, 200, 150, 1, 1),
        page,
        call("ValidateRect", &[Res(2), I(0)]),
        call("ShowWindow", &[Res(3), I(SW_HIDE)]),
    ];
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TAB, b"SysTabControl32\0");
    let (mut cpu, at) = run("tab_hide", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[3], 0, "the page is made");
    assert_ne!(r[5], 0, "the page was visible");
    let tab = user32::user(&mut cpu).window(r[2]).unwrap();
    assert!(
        !tab.update.is_empty(),
        "the tab control paints where it was"
    );
    assert_eq!(tab.paint & PAINT_ERASE, 0, "and has erased it already");
}

/// SetWindowPos erases the parent at once only for a child hidden: a
/// page resized, or its frame changed, leaves the erase to the parent's
/// BeginPaint. Windows sends no WM_ERASEBKGND within SetWindowPos for
/// those (the sequences of Wine's msg.c and updown.c, recorded from
/// Windows), and an optional one to the parent for a child hidden.
#[test]
fn only_hiding_a_page_erases_the_parent_at_once() {
    use Arg::*;
    use rust_dos::win32::user32::{self, paint::PAINT_ERASE};
    const S_TAB: u32 = 0x260;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const SWP_HIDEWINDOW: u32 = 0x0080;
    let page = || {
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_STATIC),
                I(0),
                I(WS_CHILD | WS_VISIBLE),
                I(4),
                I(40),
                I(190),
                I(100),
                Res(2),
                I(2),
                I(0),
                I(0),
            ],
        )
    };
    let in_place = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER;
    let set_pos = |flags: u32| {
        call(
            "SetWindowPos",
            &[Res(3), I(0), I(0), I(0), I(150), I(80), I(flags)],
        )
    };
    for (flags, erased) in [
        (SWP_NOMOVE | SWP_NOZORDER, false),
        (in_place | SWP_FRAMECHANGED, false),
        (in_place | SWP_HIDEWINDOW, true),
    ] {
        let calls = [
            call("InitCommonControls", &[]),
            parent(),
            child(S_TAB, 0, 200, 150, 1, 1),
            page(),
            call("ValidateRect", &[Res(2), I(0)]),
            call("InvalidateRect", &[Res(2), I(0), I(1)]),
            set_pos(flags),
        ];
        let mut d = data();
        strings(&mut d);
        put(&mut d, S_TAB, b"SysTabControl32\0");
        let (mut cpu, at) = run("tab_page_pos", &d, &calls);
        let r = results(&cpu, at, calls.len());
        assert_ne!(r[6], 0, "SetWindowPos succeeds");
        let tab = user32::user(&mut cpu).window(r[2]).unwrap();
        assert!(
            !tab.update.is_empty(),
            "{flags:X}: the control still paints"
        );
        let left = tab.paint & PAINT_ERASE != 0;
        assert_eq!(left, !erased, "{flags:X}: erased already: {erased}");
    }
}

/// A button control losing the focus gives it back to the selected
/// button and draws the one that had it again, without its focus
/// rectangle (Wine's TAB_KillFocus).
#[test]
fn a_button_that_loses_the_focus_is_drawn_again() {
    use Arg::*;
    const S_TAB: u32 = 0x260;
    const TCS_BUTTONS: u32 = 0x0100;
    const TCIF_TEXT: u32 = 0x0001;
    const TCM_INSERTITEMA: u32 = 0x1307;
    const TCM_GETITEMRECT: u32 = 0x130A;
    const TCM_SETCURSEL: u32 = 0x130C;
    const TCM_SETCURFOCUS: u32 = 0x1330;
    const WM_KILLFOCUS: u32 = 0x0008;
    const ITEM_RECT: u32 = FREE + 0x200;
    const UPDATE_RECT: u32 = FREE + 0x210;
    let item = |text: u32| [TCIF_TEXT, 0, 0, text, 32, 0, 0];
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_TAB, TCS_BUTTONS, 200, 150, 1, 1),
        send(2, TCM_INSERTITEMA, I(0), At(FREE)),
        send(2, TCM_INSERTITEMA, I(1), At(FREE + 0x20)),
        send(2, TCM_SETCURSEL, I(0), I(0)),
        send(2, TCM_SETCURFOCUS, I(1), I(0)),
        send(2, TCM_GETITEMRECT, I(1), At(ITEM_RECT)),
        call("ValidateRect", &[Res(2), I(0)]),
        send(2, WM_KILLFOCUS, I(0), I(0)),
        call("GetUpdateRect", &[Res(2), At(UPDATE_RECT), I(0)]),
    ];
    let base = data_address(&calls);
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_TAB, b"SysTabControl32\0");
    put(&mut d, FREE + 0x100, b"One\0");
    put(&mut d, FREE + 0x110, b"Two\0");
    for (at, words) in [
        (FREE, item(base + FREE + 0x100)),
        (FREE + 0x20, item(base + FREE + 0x110)),
    ] {
        for (i, w) in words.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *w);
        }
    }
    let (cpu, at) = run("tab_btn_focus", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[7], 0, "the second button is in sight");
    assert_ne!(r[10], 0, "something is drawn again");
    let rect = |at: u32| -> Vec<i32> { (0..4).map(|i| peek(&cpu, at + 4 * i) as i32).collect() };
    let (button, update) = (rect(base + ITEM_RECT), rect(base + UPDATE_RECT));
    assert!(
        update[0] <= button[0] && update[2] >= button[2],
        "the second button {button:?} is drawn again: {update:?}"
    );
}

#[test]
fn a_modeless_property_sheet_shows_its_page() {
    use Arg::*;
    const PSP_DLGINDIRECT: u32 = 0x0001;
    const PSH_PROPSHEETPAGE: u32 = 0x0008;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_PRESSBUTTON: u32 = 0x0471;
    const PSM_GETTABCONTROL: u32 = 0x0474;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const PSBTN_CANCEL: u32 = 5;
    const TCM_GETITEMCOUNT: u32 = 0x1304;
    const PAGE: u32 = FREE;
    const HEADER: u32 = FREE + 0x40;
    const TEMPLATE: u32 = FREE + 0x80;
    const CAPTION: u32 = FREE + 0xC0;
    const TEXT: u32 = FREE + 0x100;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(HEADER)]),
        send(1, PSM_GETTABCONTROL, I(0), I(0)),
        send(2, TCM_GETITEMCOUNT, I(0), I(0)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("GetWindowTextA", &[Res(1), At(TEXT), I(64)]),
        send(1, PSM_PRESSBUTTON, I(PSBTN_CANCEL), I(0)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("DestroyWindow", &[Res(1)]),
        call("CreatePropertySheetPageA", &[At(PAGE)]),
        call("DestroyPropertySheetPage", &[Res(9)]),
    ];
    let base = data_address(&calls);
    let mut d = data();
    // A DLGTEMPLATE of a page with no controls, titled "Pg".
    put32(&mut d, TEMPLATE, WS_CHILD);
    put(&mut d, TEMPLATE + 8, &[0, 0, 0, 0, 0, 0, 100, 0, 50, 0]);
    put(&mut d, TEMPLATE + 22, &[b'P', 0, b'g', 0, 0, 0]);
    put(&mut d, CAPTION, b"Things\0");
    let page = [40, PSP_DLGINDIRECT, 0, base + TEMPLATE, 0, 0, 0, 0, 0, 0];
    let flags = PSH_PROPSHEETPAGE | PSH_MODELESS;
    let header = [40, flags, 0, 0, 0, base + CAPTION, 1, 0, base + PAGE, 0];
    for (at, words) in [(PAGE, page), (HEADER, header)] {
        for (i, w) in words.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *w);
        }
    }
    let (cpu, at) = run("propsheet", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert!(r[1] != 0 && r[1] != u32::MAX, "the sheet is made");
    assert_ne!(r[2], 0, "it has a tab control");
    assert_eq!(r[3], 1, "with a tab for the page");
    assert_ne!(r[4], 0, "the page is made");
    assert_eq!(peek_str(&cpu, at + TEXT), "Things");
    assert_eq!(r[7], 0, "Cancel leaves no current page");
    assert_eq!(r[8], 1);
    assert_ne!(r[9], 0);
    assert_eq!(r[10], 1);
}

/// A PROPSHEETHEADERA at PSH_HEADER with `flags` and one empty page.
fn sheet_data(calls: &[Call], flags: u32) -> Vec<u8> {
    const PAGE: u32 = PSH_HEADER + 0x40;
    const TEMPLATE: u32 = PSH_HEADER + 0x80;
    const PSP_DLGINDIRECT: u32 = 0x0001;
    const PSH_PROPSHEETPAGE: u32 = 0x0008;
    let base = data_address(calls);
    let mut d = data();
    strings(&mut d);
    put32(&mut d, TEMPLATE, WS_CHILD);
    put(&mut d, TEMPLATE + 8, &[0, 0, 0, 0, 0, 0, 100, 0, 50, 0]);
    put(&mut d, TEMPLATE + 22, &[b'P', 0, b'g', 0, 0, 0]);
    let page = [40, PSP_DLGINDIRECT, 0, base + TEMPLATE, 0, 0, 0, 0, 0, 0];
    let flags = flags | PSH_PROPSHEETPAGE;
    let header = [40, flags, 0, 0, 0, 0, 1, 0, base + PAGE, 0];
    for (at, words) in [(PAGE, page), (PSH_HEADER, header)] {
        for (i, w) in words.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *w);
        }
    }
    d
}

const PSH_HEADER: u32 = FREE;
/// The header's hwndParent.
const PSH_PARENT: u32 = PSH_HEADER + 8;

/// As a modal property sheet closes, its owner is active again without a
/// moment in which no window of the program is, and is enabled only if
/// the sheet disabled it. A child window's top-level window is the one
/// disabled. Earthworm Jim - Special Edition left full screen again when
/// its Properties sheet closed with no window active (#5036). The values
/// are Windows 98 SE's (fixtures/probe-propsheet-close, cases 1, 7, 9
/// and 13).
#[test]
fn a_modal_property_sheet_gives_its_owner_the_activation() {
    use Arg::*;
    const GWL_WNDPROC: u32 = -4i32 as u32;
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_STATIC, 0, 20, 20, 1, 1),
        call("SetTimer", &[I(0), I(0), I(100), Press]),
        // The owner, enabled.
        call("InterlockedExchange", &[At(PSH_PARENT), Res(1)]),
        call("SetFocus", &[Res(1)]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetActiveWindow", &[]),
        call("GetFocus", &[]),
        call("EnableWindow", &[Res(1), I(0)]),
        // The owner, disabled by the program.
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetActiveWindow", &[]),
        call("GetFocus", &[]),
        call("EnableWindow", &[Res(1), I(1)]),
        // A disabled child window as hwndParent.
        call("InterlockedExchange", &[At(PSH_PARENT), Res(2)]),
        call("EnableWindow", &[Res(2), I(0)]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetActiveWindow", &[]),
        call("EnableWindow", &[Res(1), I(1)]),
        call("EnableWindow", &[Res(2), I(1)]),
        call("InterlockedExchange", &[At(PSH_PARENT), Res(1)]),
        // WM_ACTIVATEAPP, counted while a sheet opens and closes.
        call("SetWindowLongA", &[Res(1), I(GWL_WNDPROC), Recorder]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        // WM_QUIT ends the sheet, and stays in the queue.
        call("PostQuitMessage", &[I(0)]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetActiveWindow", &[]),
        call("EnableWindow", &[Res(1), I(1)]),
    ];
    let d = sheet_data(&calls, 0);
    let (cpu, at) = run("propsheet_owner", &d, &calls);
    let r = results(&cpu, at, calls.len());
    let owner = r[1];
    assert_eq!(r[6], 1, "OK ends the sheet");
    assert_eq!((r[7], r[8]), (owner, owner), "active window and focus");
    assert_eq!(r[9], 0, "the owner was enabled");
    assert_eq!(r[10], 1);
    assert_eq!((r[11], r[12]), (owner, owner), "active window and focus");
    assert_ne!(r[13], 0, "the owner stays disabled");
    assert_eq!(r[16], 1);
    assert_eq!(r[17], owner);
    assert_eq!(r[18], 0, "the child's top-level window was enabled");
    assert_ne!(r[19], 0, "the child stays disabled");
    assert_ne!(r[21], 0, "the owner's procedure is replaced");
    assert_eq!(r[22], 1, "OK ends the sheet");
    assert_eq!(r[24], 0, "WM_QUIT ends the sheet with 0");
    assert_eq!(r[25], owner);
    assert_eq!(r[26], 0, "the owner was enabled");
    assert_eq!(peek(&cpu, at + ACTIVATE_APPS), 0, "WM_ACTIVATEAPP");
}

/// The page's push button that gets the focus as a property sheet opens
/// is a default one. OK keeps its look beside one that the template made a
/// default button, and loses it to a plain one, which is the sheet's
/// default button until another page is shown. Then the focus goes to that
/// page's edit control and Enter presses OK again. A click on the first
/// page's tab gives its button the focus once more
/// (fixtures/probe-dialog-default-button, sheet.c, on Windows 98 SE).
#[test]
fn a_focused_button_of_a_sheets_page_is_a_default_one() {
    use Arg::*;
    const PAGES: u32 = PSH_HEADER + 0x100;
    const TEMPLATES: [u32; 2] = [PSH_HEADER + 0x180, PSH_HEADER + 0x200];
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_SETCURSEL: u32 = 0x0465;
    const PSM_GETTABCONTROL: u32 = 0x0474;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const DM_GETDEFID: u32 = 0x0400;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_GETDLGCODE: u32 = 0x0087;
    const PUSH: u32 = 0x2020;
    const DEFAULT: u32 = 0x2010;
    const BUTTON: u32 = 0x55;
    const EDIT: u32 = 0x65;
    const WS_TABSTOP: u32 = 0x0001_0000;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("GetDlgItem", &[Res(2), I(BUTTON)]),
        call("GetDlgItem", &[Res(1), I(1)]),
        call("GetFocus", &[]),
        send(3, WM_GETDLGCODE, I(0), I(0)),
        send(4, WM_GETDLGCODE, I(0), I(0)),
        send(2, DM_GETDEFID, I(0), I(0)),
        send(1, PSM_SETCURSEL, I(1), I(0)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("GetDlgItem", &[Res(10), I(EDIT)]),
        call("GetFocus", &[]),
        send(3, WM_GETDLGCODE, I(0), I(0)),
        send(4, WM_GETDLGCODE, I(0), I(0)),
        send(1, DM_GETDEFID, I(0), I(0)),
        send(1, PSM_GETTABCONTROL, I(0), I(0)),
        send(16, WM_LBUTTONDOWN, I(1), I(0x0005_0005)),
        call("GetFocus", &[]),
    ];
    let base = data_address(&calls);
    // The style, and on the first page and the second: the codes of the
    // button and OK, and the default button's id.
    let cases = [
        (0, [DEFAULT, PUSH, BUTTON], [PUSH, DEFAULT, 1]),
        (1, [DEFAULT, DEFAULT, 1], [DEFAULT, DEFAULT, 1]),
    ];
    for (style, first, second) in cases {
        let mut d = sheet_data(&calls, PSH_MODELESS);
        put32(&mut d, PSH_HEADER + 24, 2);
        put32(&mut d, PSH_HEADER + 32, base + PAGES);
        let controls = [(BUTTON, 0x80, style), (EDIT, 0x81, 0)];
        for (i, (id, class, style)) in controls.into_iter().enumerate() {
            let page = PAGES + 40 * i as u32;
            for (at, word) in [(0, 40), (4, 1), (12, base + TEMPLATES[i])] {
                put32(&mut d, page + at, word);
            }
            let t = TEMPLATES[i];
            put32(&mut d, t, WS_CHILD);
            put(&mut d, t + 8, &[1, 0, 0, 0, 0, 0, 100, 0, 50, 0]);
            put(&mut d, t + 22, &[b'P', 0, b'g', 0, 0, 0]);
            put32(&mut d, t + 28, WS_CHILD | WS_VISIBLE | WS_TABSTOP | style);
            put(&mut d, t + 36, &[5, 0, 5, 0, 60, 0, 14, 0, id as u8, 0]);
            put(&mut d, t + 46, &[0xFF, 0xFF, class, 0, 0, 0, 0, 0]);
        }
        let (cpu, at) = run(&format!("propsheet_button_{style}"), &d, &calls);
        let r = results(&cpu, at, calls.len());
        assert_ne!(r[3], 0, "{style}: the first page has the button");
        assert_eq!(r[5], r[3], "{style}: the button has the focus");
        assert_eq!([r[6], r[7], r[8] & 0xFFFF], first, "{style}: first page");
        assert_ne!(r[11], 0, "{style}: the second page has the edit control");
        assert_eq!(r[12], r[11], "{style}: the edit control has the focus");
        assert_eq!([r[13], r[14], r[15] & 0xFFFF], second, "{style}: second");
        assert_eq!(r[18], r[3], "{style}: a click shows the first page");
    }
}

/// A wizard's page gives its first control the focus, a push button too.
/// PSM_SETWIZBUTTONS then gives it to the button it makes the default one:
/// Finish, then Cancel while no button can be pressed, and Next once it
/// can again, as Windows 98 SE does (fixtures/probe-dialog-default-button,
/// sheet.c). An installer's page that copies files does that. Next on the
/// last page gives the page's button the focus once more, and a dialog
/// that the page owns has a default button of its own.
#[test]
fn a_wizards_buttons_take_the_focus_from_a_push_button() {
    use Arg::*;
    const DIALOG: u32 = PSH_HEADER + 0x100;
    const WS_POPUP: u32 = 0x8000_0000;
    const DM_GETDEFID: u32 = 0x0400;
    const PSM_PRESSBUTTON: u32 = 0x0471;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const PSBTN_NEXT: u32 = 1;
    const TEMPLATE: u32 = PSH_HEADER + 0x80;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_SETWIZBUTTONS: u32 = 0x0470;
    const PSWIZB_NEXT: u32 = 2;
    const PSWIZB_FINISH: u32 = 4;
    const CANCEL: u32 = 2;
    const NEXT: u32 = 0x3024;
    const FINISH: u32 = 0x3025;
    const WS_TABSTOP: u32 = 0x0001_0000;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetFocus", &[]),
        call("GetDlgCtrlID", &[Res(2)]),
        send(1, PSM_SETWIZBUTTONS, I(0), I(PSWIZB_FINISH)),
        call("GetFocus", &[]),
        call("GetDlgCtrlID", &[Res(5)]),
        send(1, PSM_SETWIZBUTTONS, I(0), I(0)),
        call("GetFocus", &[]),
        call("GetDlgCtrlID", &[Res(8)]),
        send(1, PSM_SETWIZBUTTONS, I(0), I(PSWIZB_NEXT)),
        call("GetFocus", &[]),
        call("GetDlgCtrlID", &[Res(11)]),
        send(1, PSM_PRESSBUTTON, I(PSBTN_NEXT), I(0)),
        call("GetFocus", &[]),
        call("GetDlgCtrlID", &[Res(14)]),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call(
            "CreateDialogIndirectParamA",
            &[I(0), At(DIALOG), Res(16), I(0), I(0)],
        ),
        send(17, DM_GETDEFID, I(0), I(0)),
        send(16, DM_GETDEFID, I(0), I(0)),
    ];
    let mut d = sheet_data(&calls, PSH_WIZARD | PSH_MODELESS);
    put32(&mut d, DIALOG, WS_POPUP);
    put(&mut d, DIALOG + 8, &[0, 0, 0, 0, 0, 0, 100, 0, 50, 0]);
    put(&mut d, TEMPLATE + 8, &[1, 0]);
    put32(&mut d, TEMPLATE + 28, WS_CHILD | WS_VISIBLE | WS_TABSTOP);
    put(&mut d, TEMPLATE + 36, &[5, 0, 5, 0, 60, 0, 14, 0, 0x55, 0]);
    put(&mut d, TEMPLATE + 46, &[0xFF, 0xFF, 0x80, 0, 0, 0, 0, 0]);
    let (cpu, at) = run("wizard_default_focus", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!([r[3], r[6], r[9], r[12]], [0x55, FINISH, CANCEL, NEXT]);
    assert_eq!(r[15], 0x55, "Next on the last page");
    assert_ne!(r[17], 0, "the page's dialog is made");
    assert_eq!([r[18] & 0xFFFF, r[19] & 0xFFFF], [1, 0x55]);
}

/// A text that can't be read leaves the one that is there, and the rest of
/// the message still happens. A string that the program doesn't have counts
/// as an empty one: the title is empty, or has only the words that
/// PSH_PROPTITLE adds (fixtures/probe-propsheet-null-text). Before, the first
/// ended the program with an access violation.
#[test]
fn a_sheet_keeps_its_texts_when_a_message_brings_none() {
    use Arg::*;
    const PSH_PROPTITLE: u32 = 0x0001;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_SETTITLEA: u32 = 0x046F;
    const PSM_SETFINISHTEXTA: u32 = 0x0473;
    const FINISH: u32 = 0x3025;
    const GWL_STYLE: u32 = -16i32 as u32;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetDlgItem", &[Res(1), I(FINISH)]),
        call("GetWindowTextLengthA", &[Res(2)]),
        send(1, PSM_SETFINISHTEXTA, I(0), I(0)),
        send(1, PSM_SETFINISHTEXTA, I(0), I(0x7FFF_0000)),
        call("GetWindowTextLengthA", &[Res(2)]),
        call("GetWindowLongA", &[Res(2), I(GWL_STYLE)]),
        call("SetWindowTextA", &[Res(1), At(S_STATIC)]),
        send(1, PSM_SETTITLEA, I(0), I(0)),
        send(1, PSM_SETTITLEA, I(0), I(0x7FFF_0000)),
        call("GetWindowTextLengthA", &[Res(1)]),
        send(1, PSM_SETTITLEA, I(0), I(0x10)),
        call("GetWindowTextLengthA", &[Res(1)]),
        send(1, PSM_SETTITLEA, I(PSH_PROPTITLE), I(0x10)),
        call("GetWindowTextLengthA", &[Res(1)]),
        send(1, PSM_SETTITLEA, I(PSH_PROPTITLE), I(0x7FFF_0000)),
        call("GetWindowTextLengthA", &[Res(1)]),
    ];
    let d = sheet_data(&calls, PSH_WIZARD | PSH_MODELESS);
    let (cpu, at) = run("sheet_null_text", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert!(r[3] != 0 && r[6] == r[3], "the button keeps its text");
    assert_ne!(r[7] & WS_VISIBLE, 0, "and shows");
    assert_eq!([r[11], r[13]], ["Static".len() as u32, 0]);
    assert!(r[15] != 0 && r[17] == r[15], "an empty text gets its frame");
}

/// On a sheet with tabs, PSM_SETWIZBUTTONS makes Cancel the default button
/// and gives it the focus from a push button, as on Windows 98 SE. If the
/// default button stays, it gets its look back, and a page's button keeps
/// the look that Tab gave it (fixtures/probe-dialog-default-button,
/// sheet.c).
#[test]
fn a_wizards_message_leaves_a_sheets_focus_on_cancel() {
    use Arg::*;
    const TEMPLATE: u32 = PSH_HEADER + 0x80;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_SETWIZBUTTONS: u32 = 0x0470;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const BM_SETSTYLE: u32 = 0x00F4;
    const GWL_STYLE: u32 = -16i32 as u32;
    const CANCEL: u32 = 2;
    const NEXT: u32 = 0x3024;
    const WS_TABSTOP: u32 = 0x0001_0000;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(1, PSM_SETWIZBUTTONS, I(0), I(3)),
        call("GetFocus", &[]),
        call("GetDlgCtrlID", &[Res(3)]),
    ];
    let page = |d: &mut Vec<u8>| {
        put(d, TEMPLATE + 8, &[1, 0]);
        put32(d, TEMPLATE + 28, WS_CHILD | WS_VISIBLE | WS_TABSTOP);
        put(d, TEMPLATE + 36, &[5, 0, 5, 0, 60, 0, 14, 0, 0x55, 0]);
        put(d, TEMPLATE + 46, &[0xFF, 0xFF, 0x80, 0, 0, 0, 0, 0]);
    };
    let mut d = sheet_data(&calls, PSH_MODELESS);
    page(&mut d);
    let (cpu, at) = run("sheet_wizard_message", &d, &calls);
    assert_eq!(results(&cpu, at, calls.len())[4], CANCEL);

    // A wizard with the look on Cancel, as Tab leaves it: Next is still the
    // default button, and has the look again.
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(1, PSM_SETWIZBUTTONS, I(0), I(3)),
        call("GetDlgItem", &[Res(1), I(CANCEL)]),
        call("GetDlgItem", &[Res(1), I(NEXT)]),
        send(3, BM_SETSTYLE, I(1), I(1)),
        send(4, BM_SETSTYLE, I(0), I(1)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("GetDlgItem", &[Res(7), I(0x55)]),
        send(8, BM_SETSTYLE, I(1), I(1)),
        send(1, PSM_SETWIZBUTTONS, I(0), I(3)),
        call("GetWindowLongA", &[Res(3), I(GWL_STYLE)]),
        call("GetWindowLongA", &[Res(4), I(GWL_STYLE)]),
        call("GetWindowLongA", &[Res(8), I(GWL_STYLE)]),
    ];
    let mut d = sheet_data(&calls, PSH_WIZARD | PSH_MODELESS);
    page(&mut d);
    let (cpu, at) = run("wizard_default_look", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!([r[11] & 0xF, r[12] & 0xF, r[13] & 0xF], [0, 1, 1]);
}

/// Finish takes the focus from Next, which PSM_SETFINISHTEXT hides, and in
/// a wizard with PSH_WIZARDHASFINISH as soon as Next can't be pressed, before
/// Back (fixtures/probe-dialog-default-button).
#[test]
fn a_wizards_finish_button_takes_the_focus_from_next() {
    use Arg::*;
    const PSH_WIZARDHASFINISH: u32 = 0x0010;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_SETWIZBUTTONS: u32 = 0x0470;
    const PSM_SETFINISHTEXTA: u32 = 0x0473;
    const NEXT: u32 = 0x3024;
    const FINISH: u32 = 0x3025;
    let focus_after = |flags: u32, message: Call| {
        let calls = [
            call("InitCommonControls", &[]),
            call("PropertySheetA", &[At(PSH_HEADER)]),
            send(1, PSM_SETWIZBUTTONS, I(0), I(3)),
            call("GetFocus", &[]),
            call("GetDlgCtrlID", &[Res(3)]),
            message,
            call("GetFocus", &[]),
            call("GetDlgCtrlID", &[Res(6)]),
        ];
        let d = sheet_data(&calls, flags | PSH_WIZARD | PSH_MODELESS);
        let (cpu, at) = run("wizard_finish_focus", &d, &calls);
        let r = results(&cpu, at, calls.len());
        [r[4], r[7]]
    };
    let text = send(1, PSM_SETFINISHTEXTA, I(0), At(S_STATIC));
    assert_eq!(focus_after(0, text), [NEXT, FINISH]);
    let back = send(1, PSM_SETWIZBUTTONS, I(0), I(1));
    assert_eq!(focus_after(PSH_WIZARDHASFINISH, back), [NEXT, FINISH]);
}

/// WM_CLOSE leaves a wizard's closing to the IDCANCEL that DefDlgProc
/// posts, unless Cancel is disabled, where the close box closes it at
/// once. Finish disables the sheet (fixtures/probe-propsheet-close, cases
/// 35, 45, 46 and 48, on Windows 98 SE).
#[test]
fn a_property_sheet_takes_the_ways_to_close_it_apart() {
    use Arg::*;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_CANCELTOCLOSE: u32 = 0x046B;
    const PSM_PRESSBUTTON: u32 = 0x0471;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const PSBTN_FINISH: u32 = 2;
    const MSG: u32 = PSH_HEADER + 0xC0;
    const WM_CLOSE: u32 = 0x0010;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_CLOSE: u32 = 0xF060;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(1, WM_CLOSE, I(0), I(0)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        send(1, WM_SYSCOMMAND, I(SC_CLOSE), I(0)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("DestroyWindow", &[Res(1)]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(7, PSM_PRESSBUTTON, I(PSBTN_FINISH), I(0)),
        call("EnableWindow", &[Res(7), I(1)]),
        call("DestroyWindow", &[Res(7)]),
        // After PSM_CANCELTOCLOSE, WM_CLOSE posts nothing.
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(11, PSM_CANCELTOCLOSE, I(0), I(0)),
        send(11, WM_CLOSE, I(0), I(0)),
        call(
            "PeekMessageA",
            &[At(MSG), Res(11), I(WM_COMMAND), I(WM_COMMAND), I(1)],
        ),
        call("DestroyWindow", &[Res(11)]),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(16, WM_CLOSE, I(0), I(0)),
        call(
            "PeekMessageA",
            &[At(MSG), Res(16), I(WM_COMMAND), I(WM_COMMAND), I(1)],
        ),
    ];
    let d = sheet_data(&calls, PSH_MODELESS | PSH_WIZARD);
    let (cpu, at) = run("propsheet_close", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert!(r[1] != 0 && r[1] != u32::MAX, "the sheet is made");
    assert_ne!(r[3], 0, "WM_CLOSE only posts IDCANCEL");
    assert_eq!(r[5], 0, "SC_CLOSE cancels the sheet");
    assert_ne!(r[9], 0, "Finish disabled the sheet");
    assert_eq!(r[14], 0, "no IDCANCEL with Cancel disabled");
    assert_ne!(r[18], 0, "IDCANCEL with Cancel enabled");
}

/// The close box is OK only after PSM_CANCELTOCLOSE
/// (fixtures/probe-propsheet-close, cases 47, 49 and 50, on Windows 98
/// SE). It cancels a wizard even then, and a sheet whose Cancel button the
/// program disabled itself: OK would tell the pages to apply what the
/// player wanted to leave.
#[test]
fn a_close_box_is_ok_only_after_psm_canceltoclose() {
    use Arg::*;
    const PSH_PROPSHEETPAGE: u32 = 0x0008;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_CANCELTOCLOSE: u32 = 0x046B;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const PSM_GETRESULT: u32 = 0x0487;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_CLOSE: u32 = 0xF060;
    const IDOK: u32 = 1;
    const IDCANCEL: u32 = 2;
    let calls = [
        call("InitCommonControls", &[]),
        // Cancel, disabled by the program.
        call("PropertySheetA", &[At(PSH_HEADER)]),
        call("GetDlgItem", &[Res(1), I(IDCANCEL)]),
        call("EnableWindow", &[Res(2), I(0)]),
        send(1, WM_SYSCOMMAND, I(SC_CLOSE), I(0)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        send(1, PSM_GETRESULT, I(0), I(0)),
        call("DestroyWindow", &[Res(1)]),
        // PSM_CANCELTOCLOSE.
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(8, PSM_CANCELTOCLOSE, I(0), I(0)),
        send(8, WM_SYSCOMMAND, I(SC_CLOSE), I(0)),
        send(8, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        send(8, PSM_GETRESULT, I(0), I(0)),
        call("DestroyWindow", &[Res(8)]),
        // The same for a wizard.
        call(
            "InterlockedExchange",
            &[
                At(PSH_HEADER + 4),
                I(PSH_PROPSHEETPAGE | PSH_MODELESS | PSH_WIZARD),
            ],
        ),
        call("PropertySheetA", &[At(PSH_HEADER)]),
        send(15, PSM_CANCELTOCLOSE, I(0), I(0)),
        send(15, WM_SYSCOMMAND, I(SC_CLOSE), I(0)),
        send(15, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        send(15, PSM_GETRESULT, I(0), I(0)),
    ];
    let d = sheet_data(&calls, PSH_MODELESS);
    let (cpu, at) = run("propsheet_close_box", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert!(r[1] != 0 && r[1] != u32::MAX, "the sheet is made");
    assert_ne!(r[2], 0, "it has a Cancel button");
    assert_eq!(r[3], 0, "which was enabled");
    assert_eq!((r[5], r[6]), (0, 0), "the close box cancels the sheet");
    assert_eq!((r[11], r[12]), (0, IDOK), "after PSM_CANCELTOCLOSE, OK");
    assert!(r[15] != 0 && r[15] != u32::MAX, "the wizard is made");
    assert_eq!((r[18], r[19]), (0, 0), "a wizard is cancelled");
}

/// WM_CANCELMODE leaves an Alt that is down its menu bar, whichever
/// window gets it (fixtures/probe-propsheet-close, S14 and S15, on
/// Windows 98 SE). Disabling a window that is disabled already sends it
/// one, so a program that disables a button again while Alt is down
/// would lose the menu.
#[test]
fn wm_cancelmode_leaves_alt_its_menu_bar() {
    use Arg::*;
    use rust_dos::win32::user32;
    const S_BUTTON: u32 = FREE;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_CANCELMODE: u32 = 0x001F;
    const VK_MENU: u32 = 0x12;
    // Alt's scan code, with the bit that says Alt is down.
    const ALT_DOWN: u32 = 0x2038_0001;
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_BUTTON, 0, 40, 20, 1, 1),
        call("EnableWindow", &[Res(2), I(0)]),
        call("SetFocus", &[Res(1)]),
        send(1, WM_SYSKEYDOWN, I(VK_MENU), I(ALT_DOWN)),
        call("EnableWindow", &[Res(2), I(0)]),
        send(1, WM_CANCELMODE, I(0), I(0)),
    ];
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_BUTTON, b"Button\0");
    let (mut cpu, at) = run("alt_cancel_mode", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the button is made");
    assert_ne!(r[6], 0, "it was disabled already");
    let keys = user32::user(&mut cpu).input.menu_keys;
    assert_eq!(keys, 1, "Alt's release still opens the menu bar");
}

/// Activating a disabled window gives it the focus, which SetFocus
/// refuses it, and disabling it again takes the focus from it
/// (fixtures/probe-propsheet-close, S1, S4, S12 and S22, on Windows 98
/// SE).
#[test]
fn activating_a_disabled_window_gives_it_the_focus() {
    use Arg::*;
    const SW_SHOWMINNOACTIVE: u32 = 7;
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        parent(),
        call("SetFocus", &[Res(2)]),
        call("EnableWindow", &[Res(1), I(0)]),
        call("SetFocus", &[Res(1)]),
        call("GetFocus", &[]),
        call("SetActiveWindow", &[Res(1)]),
        call("GetActiveWindow", &[]),
        call("GetFocus", &[]),
        call("EnableWindow", &[Res(1), I(0)]),
        call("GetFocus", &[]),
        // Minimized, it takes the focus from the other window.
        call("SetActiveWindow", &[Res(2)]),
        call("GetFocus", &[]),
        call("ShowWindow", &[Res(1), I(SW_SHOWMINNOACTIVE)]),
        call("SetActiveWindow", &[Res(1)]),
        call("GetActiveWindow", &[]),
        call("GetFocus", &[]),
    ];
    let mut d = data();
    strings(&mut d);
    let (cpu, at) = run("activate_disabled", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[5], r[6]), (0, r[2]), "SetFocus refuses it");
    assert_eq!((r[8], r[9]), (r[1], r[1]), "active window and focus");
    assert_ne!(r[10], 0, "it was disabled");
    assert_eq!(r[11], 0, "disabling it again takes the focus");
    assert_eq!(r[13], r[2], "the other window has the focus");
    assert_eq!((r[16], r[17]), (r[1], 0), "minimized: active, no focus");
}

/// A wizard of no pages keeps its dialog template's size, with Cancel
/// inside it: Outlaw Racers' installer (Setup Factory, MFC) shows its
/// copy progress on one, and it was a sliver 6 pixels wide.
#[test]
fn a_wizard_with_no_pages_keeps_its_size() {
    use Arg::*;
    const PSH_PROPSHEETPAGE: u32 = 0x0008;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const IDCANCEL: u32 = 2;
    const HEADER: u32 = FREE;
    const SHEET: u32 = FREE + 0x40;
    const CANCEL: u32 = FREE + 0x50;
    const CAPTION: u32 = FREE + 0x60;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(HEADER)]),
        call("GetWindowRect", &[Res(1), At(SHEET)]),
        call("GetDlgItem", &[Res(1), I(IDCANCEL)]),
        call("GetWindowRect", &[Res(3), At(CANCEL)]),
        call("DestroyWindow", &[Res(1)]),
    ];
    let base = data_address(&calls);
    let mut d = data();
    put(&mut d, CAPTION, b"Setup Wizard\0");
    let flags = PSH_WIZARD | PSH_PROPSHEETPAGE | PSH_MODELESS;
    let header = [40, flags, 0, 0, 0, base + CAPTION, 0, 0, 0, 0];
    for (i, w) in header.iter().enumerate() {
        put32(&mut d, HEADER + 4 * i as u32, *w);
    }
    let (cpu, at) = run("propsheet_no_pages", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert!(r[1] != 0 && r[1] != u32::MAX, "the sheet is made");
    let rect = |at: u32| -> Vec<i32> { (0..4).map(|i| peek(&cpu, at + 4 * i) as i32).collect() };
    let (sheet, cancel) = (rect(base + SHEET), rect(base + CANCEL));
    assert!(sheet[2] - sheet[0] > 200, "the sheet is wide: {sheet:?}");
    assert!(sheet[3] - sheet[1] > 100, "and high: {sheet:?}");
    assert!(
        cancel[0] > sheet[0] && cancel[2] < sheet[2] && cancel[3] < sheet[3],
        "Cancel {cancel:?} is inside the sheet {sheet:?}"
    );
}

/// A page added to a wizard of no pages (PSM_ADDPAGE, which doesn't
/// resize the sheet) goes in the area above the wizard's line, which
/// its template's size leaves for it.
#[test]
fn a_page_added_to_a_wizard_of_no_pages_goes_above_its_line() {
    use Arg::*;
    const PSP_DLGINDIRECT: u32 = 0x0001;
    const PSH_PROPSHEETPAGE: u32 = 0x0008;
    const PSH_WIZARD: u32 = 0x0020;
    const PSH_MODELESS: u32 = 0x0400;
    const PSM_ADDPAGE: u32 = 0x0467;
    const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
    const IDC_SUNKEN_LINE: u32 = 12326;
    const HEADER: u32 = FREE;
    const PAGE: u32 = FREE + 0x40;
    const TEMPLATE: u32 = FREE + 0x80;
    const CAPTION: u32 = FREE + 0xC0;
    const PAGE_RECT: u32 = FREE + 0xE0;
    const LINE_RECT: u32 = FREE + 0xF0;
    let calls = [
        call("InitCommonControls", &[]),
        call("PropertySheetA", &[At(HEADER)]),
        call("CreatePropertySheetPageA", &[At(PAGE)]),
        send(1, PSM_ADDPAGE, I(0), Res(2)),
        send(1, PSM_GETCURRENTPAGEHWND, I(0), I(0)),
        call("GetWindowRect", &[Res(4), At(PAGE_RECT)]),
        call("GetDlgItem", &[Res(1), I(IDC_SUNKEN_LINE)]),
        call("GetWindowRect", &[Res(6), At(LINE_RECT)]),
        call("DestroyWindow", &[Res(1)]),
    ];
    let base = data_address(&calls);
    let mut d = data();
    // A DLGTEMPLATE of a page with no controls, titled "Pg".
    put32(&mut d, TEMPLATE, WS_CHILD);
    put(&mut d, TEMPLATE + 8, &[0, 0, 0, 0, 0, 0, 100, 0, 50, 0]);
    put(&mut d, TEMPLATE + 22, &[b'P', 0, b'g', 0, 0, 0]);
    put(&mut d, CAPTION, b"Setup Wizard\0");
    let page = [40, PSP_DLGINDIRECT, 0, base + TEMPLATE, 0, 0, 0, 0, 0, 0];
    let flags = PSH_WIZARD | PSH_PROPSHEETPAGE | PSH_MODELESS;
    let header = [40, flags, 0, 0, 0, base + CAPTION, 0, 0, 0, 0];
    for (at, words) in [(PAGE, page), (HEADER, header)] {
        for (i, w) in words.iter().enumerate() {
            put32(&mut d, at + 4 * i as u32, *w);
        }
    }
    let (cpu, at) = run("propsheet_add_to_empty", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert!(r[1] != 0 && r[1] != u32::MAX, "the sheet is made");
    assert_eq!(r[3], 1, "the page is added");
    assert_ne!(r[4], 0, "and made");
    let rect = |at: u32| -> Vec<i32> { (0..4).map(|i| peek(&cpu, at + 4 * i) as i32).collect() };
    let (page, line) = (rect(base + PAGE_RECT), rect(base + LINE_RECT));
    assert!(page[2] - page[0] > 200, "the page is wide: {page:?}");
    assert!(page[3] - page[1] > 100, "and high: {page:?}");
    assert!(page[3] <= line[1], "above the line {line:?}: {page:?}");
}

/// MFC lays out its property pages in the font of COMCTL32's own sheet
/// and wizard dialogs, which it reads from their resources
/// (AfxGetPropSheetFont): Beasts and Bumpkins' setup came out with pages
/// many times their size without them.
#[test]
fn comctl32_has_the_sheet_and_wizard_dialog_resources() {
    use Arg::*;
    const RT_DIALOG: u32 = 5;
    const IDD_PROPSHEET: u32 = 1006;
    const IDD_WIZARD: u32 = 1020;
    const NAME: u32 = FREE;
    let mut calls = vec![call("GetModuleHandleA", &[At(NAME)])];
    for id in [IDD_PROPSHEET, IDD_WIZARD] {
        let found = calls.len();
        calls.push(call("FindResourceA", &[Res(0), I(id), I(RT_DIALOG)]));
        calls.push(call("LoadResource", &[Res(0), Res(found)]));
        calls.push(call("SizeofResource", &[Res(0), Res(found)]));
    }
    let mut d = data();
    put(&mut d, NAME, b"COMCTL32.DLL\0");
    let (cpu, at) = run("sheet_resources", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[0], 0, "COMCTL32 is loaded");
    let word = |lin: u32| peek(&cpu, lin) & 0xFFFF;
    // The sheet's buttons and tab control, and the wizard's buttons,
    // lines and tab control, with the styles of Windows 98 SE's.
    for (i, style, controls) in [(1, 0x90C8_20C4, 5), (4, 0x90C8_00C4, 8)] {
        assert_ne!(r[i], 0, "FindResourceA finds dialog {i}");
        let (template, size) = (r[i + 1], r[i + 2]);
        assert_ne!(template, 0, "LoadResource gives its data");
        assert_eq!(peek(&cpu, template), style, "with DS_SETFONT");
        assert_eq!(word(template + 8), controls);
        // No menu or class, then the caption: the font after it.
        assert_eq!((word(template + 18), word(template + 20)), (0, 0));
        let mut p = template + 22;
        while word(p) != 0 {
            p += 2;
        }
        assert_eq!(word(p + 2), 8, "an 8-point font");
        let face: String = (0..12)
            .map(|k| char::from(word(p + 4 + 2 * k) as u8))
            .collect();
        assert_eq!(face, "MS Shell Dlg");
        assert!(size > p + 4 - template, "the template is all there");
    }
}

#[test]
fn a_sorted_report_list_view_keeps_its_items_in_order() {
    use Arg::*;
    const LVS_REPORT: u32 = 0x0001;
    const LVS_SORTASCENDING: u32 = 0x0010;
    const LVM_GETITEMCOUNT: u32 = 0x1004;
    const LVM_INSERTITEMA: u32 = 0x1007;
    const LVM_INSERTCOLUMNA: u32 = 0x101B;
    const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
    const LVM_GETHEADER: u32 = 0x101F;
    const LVM_GETITEMTEXTA: u32 = 0x102D;
    const HDM_GETITEMCOUNT: u32 = 0x1200;
    const S_LISTVIEW: u32 = 0x250;
    const COLUMN: u32 = FREE;
    const ITEMS: [u32; 2] = [FREE + 0x40, FREE + 0x80];
    const GET: u32 = FREE + 0xC0;
    const TEXTS: [u32; 3] = [FREE + 0x100, FREE + 0x110, FREE + 0x120];
    const BUFFER: u32 = FREE + 0x140;
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_LISTVIEW, LVS_REPORT | LVS_SORTASCENDING, 200, 100, 1, 1),
        send(2, LVM_INSERTCOLUMNA, I(0), At(COLUMN)),
        send(2, LVM_INSERTITEMA, I(0), At(ITEMS[0])),
        send(2, LVM_INSERTITEMA, I(0), At(ITEMS[1])),
        send(2, LVM_GETITEMCOUNT, I(0), I(0)),
        send(2, LVM_GETITEMTEXTA, I(0), At(GET)),
        send(2, LVM_GETHEADER, I(0), I(0)),
        call("SendMessageA", &[Res(8), I(HDM_GETITEMCOUNT), I(0), I(0)]),
        send(2, LVM_GETCOLUMNWIDTH, I(0), I(0)),
    ];
    // The structures point into the data, which is where the program
    // puts it whatever the data holds.
    let mut d = data();
    let (_, base) = program(&d, &calls);
    strings(&mut d);
    put(&mut d, S_LISTVIEW, b"SysListView32\0");
    put(&mut d, TEXTS[0], b"Name\0");
    put(&mut d, TEXTS[1], b"beta\0");
    put(&mut d, TEXTS[2], b"alpha\0");
    // LVCOLUMNA: LVCF_WIDTH | LVCF_TEXT, 80 wide.
    for (k, v) in [6, 0, 80, base + TEXTS[0], 0, 0].into_iter().enumerate() {
        put32(&mut d, COLUMN + 4 * k as u32, v);
    }
    // LVITEMA: LVIF_TEXT.
    for (item, text) in ITEMS.into_iter().zip([TEXTS[1], TEXTS[2]]) {
        for (k, v) in [1, 0, 0, 0, 0, base + text].into_iter().enumerate() {
            put32(&mut d, item + 4 * k as u32, v);
        }
    }
    for (k, v) in [0, 0, 0, 0, 0, base + BUFFER, 32].into_iter().enumerate() {
        put32(&mut d, GET + 4 * k as u32, v);
    }
    let (cpu, at) = run("listview", &d, &calls);
    assert_eq!(at, base);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the list view is made");
    assert_eq!(r[3], 0);
    assert_eq!((r[4], r[5]), (0, 0), "alpha sorts before beta");
    assert_eq!(r[6], 2);
    assert_eq!(r[7], 5);
    assert_eq!(peek_str(&cpu, at + BUFFER), "alpha");
    assert_ne!(r[8], 0, "the report view has a header");
    assert_eq!(r[9], 1, "the column is the header's item");
    assert_eq!(r[10], 80);
}

// GDI's raster fonts and the dialog base units USER takes from them.

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// The TEXTMETRICA at `at`: tmHeight, tmAscent, tmDescent,
/// tmInternalLeading, tmAveCharWidth and tmMaxCharWidth.
fn text_metric(cpu: &Cpu, at: u32) -> [u32; 6] {
    [0, 4, 8, 12, 20, 24].map(|o| peek(cpu, at + o))
}

#[test]
fn ms_sans_serif_8_and_system_have_windows_98s_metrics() {
    use Arg::*;
    const SYSTEM_FONT: u32 = 13;
    const FACE: u32 = FREE;
    const LETTERS: u32 = FREE + 0x20;
    const TM: [u32; 2] = [FREE + 0x60, FREE + 0xA0];
    const SIZE: [u32; 2] = [FREE + 0xE0, FREE + 0xE8];
    let mut font = vec![I(-11i32 as u32)];
    font.extend([I(0); 3]);
    font.push(I(400));
    font.extend([I(0); 8]);
    font.push(At(FACE));
    let calls = [
        call("CreateCompatibleDC", &[I(0)]),
        call("CreateFontA", &font),
        call("SelectObject", &[Res(0), Res(1)]),
        call("GetTextMetricsA", &[Res(0), At(TM[0])]),
        call(
            "GetTextExtentPoint32A",
            &[Res(0), At(LETTERS), I(52), At(SIZE[0])],
        ),
        call("GetStockObject", &[I(SYSTEM_FONT)]),
        call("SelectObject", &[Res(0), Res(5)]),
        call("GetTextMetricsA", &[Res(0), At(TM[1])]),
        call(
            "GetTextExtentPoint32A",
            &[Res(0), At(LETTERS), I(52), At(SIZE[1])],
        ),
        call("GetDialogBaseUnits", &[]),
    ];
    let mut d = data();
    put(&mut d, FACE, b"MS Sans Serif\0");
    put(&mut d, LETTERS, ALPHABET);
    let (cpu, at) = run("font_metrics", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[1], 0, "the font is made");
    assert_eq!(r[3], 1);
    assert_eq!(r[4], 1);
    // SSERIFE.FON's 8 point size and VGASYS.FON's System, as Windows 98
    // SE gives them at 96 dots an inch.
    assert_eq!(text_metric(&cpu, at + TM[0]), [13, 11, 2, 2, 5, 11]);
    let extent = |i: usize| (peek(&cpu, at + SIZE[i]), peek(&cpu, at + SIZE[i] + 4));
    assert_eq!(extent(0), (323, 13), "the alphabet in MS Sans Serif 8");
    assert_eq!(text_metric(&cpu, at + TM[1]), [16, 13, 3, 3, 7, 14]);
    assert_eq!(extent(1), (429, 16), "the alphabet in System");
    // (429 / 26 + 1) / 2 = 8 by 16.
    assert_eq!(r[9], 0x0010_0008, "the dialog base units");
}

/// GetTextMetricsA writes TEXTMETRICA's 53 bytes of fields and leaves
/// the 3 bytes of padding after tmCharSet alone, as a program with packed
/// structures (Submarine Titans) keeps a field there.
#[test]
fn get_text_metrics_leaves_the_padding_alone() {
    use Arg::*;
    const TM: u32 = FREE;
    let calls = [
        call("CreateCompatibleDC", &[I(0)]),
        call("GetTextMetricsA", &[Res(0), At(TM)]),
    ];
    let mut d = data();
    put(&mut d, TM, &[0xAB; 56]);
    let (cpu, at) = run("font_metrics_padding", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[1], 1);
    assert_eq!(text_metric(&cpu, at + TM)[0], 16, "the System font's height");
    let byte = |o: u32| peek(&cpu, at + TM + o) as u8;
    assert_eq!(byte(52), 0, "tmCharSet: ANSI_CHARSET");
    assert_eq!([byte(53), byte(54), byte(55)], [0xAB; 3]);
}

#[test]
fn a_dialog_in_ms_sans_serif_8_is_6_by_13_units() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    const TEMPLATE: u32 = FREE;
    const RECT: u32 = FREE + 0x80;
    let calls = [
        call("GetModuleHandleA", &[I(0)]),
        call(
            "CreateDialogIndirectParamA",
            &[Res(0), At(TEMPLATE), I(0), I(0), I(0)],
        ),
        call("GetWindowRect", &[Res(1), At(RECT)]),
    ];
    let mut d = data();
    // A DLGTEMPLATE at (10, 10) and 200 by 100 units.
    let t = dialog_template(false, WS_POPUP, 0, [10, 10], [200, 100]);
    put(&mut d, TEMPLATE, &t);
    let (cpu, at) = run("dialog_units", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[1], 0, "the dialog is made");
    assert_eq!(r[2], 1);
    let rect = [0, 4, 8, 12].map(|o| peek(&cpu, at + RECT + o) as i32);
    // x 10 * 6 / 4, y 10 * 13 / 8, 200 * 6 / 4 wide and 100 * 13 / 8
    // high, rounded.
    assert_eq!(rect, [15, 16, 15 + 300, 16 + 163]);
}

/// A dialog template with no controls, no menu, class or title, and the
/// font 8 point MS Sans Serif: a DLGTEMPLATEEX if `ex_form`.
fn dialog_template(ex_form: bool, style: u32, ex: u32, at: [i16; 2], size: [i16; 2]) -> Vec<u8> {
    const DS_SETFONT: u32 = 0x40;
    let mut t = Vec::new();
    if ex_form {
        for v in [1u16, 0xFFFF, 0, 0] {
            t.extend(v.to_le_bytes());
        }
        t.extend(ex.to_le_bytes());
        t.extend((style | DS_SETFONT).to_le_bytes());
    } else {
        t.extend((style | DS_SETFONT).to_le_bytes());
        t.extend(ex.to_le_bytes());
    }
    let [x, y] = at.map(|v| v as u16);
    let [width, height] = size.map(|v| v as u16);
    for v in [0, x, y, width, height, 0, 0, 0, 8] {
        t.extend(v.to_le_bytes());
    }
    if ex_form {
        // The weight, italic and the character set.
        t.extend(400u16.to_le_bytes());
        t.extend(0u16.to_le_bytes());
    }
    for c in "MS Sans Serif\0".encode_utf16() {
        t.extend(c.to_le_bytes());
    }
    t
}

/// GetObjectA of WM_GETFONT on Windows 98 SE, as measured in
/// fixtures/probe-dialog-units. The requested weight survives only
/// in the 3.10 program. Eight-point MS Sans Serif also loses italic
/// in the 4.0 program, while Arial keeps the requested character set.
#[test]
fn extended_dialog_fonts_follow_the_program_version_and_face() {
    use Arg::*;
    const FONT: u32 = FREE + 0x80;
    let calls = [
        call("GetModuleHandleA", &[I(0)]),
        call(
            "CreateDialogIndirectParamA",
            &[Res(0), At(FREE), I(0), I(0), I(0)],
        ),
        send(1, 0x31, I(0), I(0)),
        call("GetObjectA", &[Res(2), I(60), At(FONT)]),
        call("GetStockObject", &[I(17)]), // DEFAULT_GUI_FONT
        call("GetStockObject", &[I(13)]), // SYSTEM_FONT
    ];
    for face in ["MS Sans Serif", "Arial", "MS Serif", "Arial Cyr"] {
        let extended = face != "Arial Cyr";
        let mut t = dialog_template(extended, 0x8000_0000, 0, [10, 10], [227, 174]);
        t.truncate(if extended { 34 } else { 26 }); // through the point size
        if extended {
            t.extend(700u16.to_le_bytes());
            t.extend([1, 204]); // italic, Cyrillic
        }
        for c in face.encode_utf16().chain([0]) {
            t.extend(c.to_le_bytes());
        }
        let mut d = data();
        put(&mut d, FREE, &t);
        let (mut exe, at) = program(&d, &calls);
        let pe = u32::from_le_bytes(exe[0x3C..0x40].try_into().unwrap()) as usize;
        for (major, minor, weight) in [(3u8, 10, 700), (4, 0, 400)] {
            exe[pe + 72..pe + 76].copy_from_slice(&[major, 0, minor, 0]);
            let (cpu, base) = run_program("dialog_fonts", (exe.clone(), at));
            let addr = base + FONT;
            let r = results(&cpu, base, calls.len());
            assert_eq!(r[3], 60);
            assert_eq!(r[2] == r[4], face == "MS Sans Serif" && major == 4);
            let system = matches!(face, "MS Serif" | "Arial Cyr");
            assert_eq!(r[2] == r[5], system);
            if system {
                assert_eq!(peek(&cpu, addr + 24), 0x2202_0201);
                continue;
            }
            assert_eq!(peek(&cpu, addr + 16), weight, "{face} {major}");
            let flags = if face == "Arial" {
                0xCC00_0001
            } else {
                u32::from(major == 3)
            };
            assert_eq!(peek(&cpu, addr + 20), flags, "{face} {major}");
            assert_eq!(peek(&cpu, addr + 24), 0);
        }
    }
}

#[test]
fn a_dialogs_window_starts_where_its_template_says() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_EX_EDGES: u32 = 0x0002_0200;
    let template: [u32; 6] = [0, 1, 2, 3, 4, 5].map(|i| FREE + 0x80 * i);
    const RECT: u32 = FREE + 0x300;
    let mut calls = vec![
        call("GetModuleHandleA", &[I(0)]),
        call(
            "CreateDialogIndirectParamA",
            &[Res(0), At(template[0]), I(0), I(0), I(0)],
        ),
    ];
    for t in &template[1..] {
        calls.push(call(
            "CreateDialogIndirectParamA",
            &[Res(0), At(*t), Res(1), I(0), I(0)],
        ));
    }
    for i in 0..6 {
        calls.push(call(
            "GetWindowRect",
            &[Res(1 + i), At(RECT + 16 * i as u32)],
        ));
    }
    let mut d = data();
    let popup = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    put(
        &mut d,
        template[0],
        &dialog_template(false, popup, 0, [10, 10], [250, 150]),
    );
    // Glover's CONFIG.EXE has its pages as DLGTEMPLATEEXs at (0, 0)
    // with a client and a static edge.
    let pages = [
        (true, WS_CHILD, WS_EX_EDGES, [0, 0]),
        (false, WS_CHILD | WS_BORDER, 0, [-2, 40]),
        (true, WS_CHILD, WS_EX_EDGES, [-2, 70]),
        (true, WS_CHILD | WS_BORDER, 0, [230, 140]),
        (true, WS_CHILD | WS_BORDER, 0, [100, -2]),
    ];
    for (i, (ex_form, style, ex, at)) in pages.into_iter().enumerate() {
        put(
            &mut d,
            template[1 + i],
            &dialog_template(ex_form, style, ex, at, [40, 20]),
        );
    }
    let (cpu, at) = run("dialog_position", &d, &calls);
    let r = results(&cpu, at, calls.len());
    for (i, v) in r[1..7].iter().enumerate() {
        assert_ne!(*v, 0, "dialog {i} is made");
    }
    let rect = |i: u32| [0, 4, 8, 12].map(|o| peek(&cpu, at + RECT + 16 * i + o) as i32);
    // What Windows 98 SE gives. The popup's window, not its client area,
    // is at (10 * 6 / 4, 10 * 13 / 8); its client area is at (18, 38).
    assert_eq!(rect(0), [15, 16, 396, 285]);
    // The pages' windows are at their template's place in the client
    // area, their edges inside: 40 * 6 / 4 + 6 by 20 * 13 / 8 + 6.
    assert_eq!(rect(1), [18, 38, 84, 77]);
    // One left of the client area starts at its edge, and so does one
    // above it.
    assert_eq!(rect(2), [18, 103, 80, 138]);
    assert_eq!(rect(3), [18, 152, 84, 191]);
    assert_eq!(rect(5), [168, 38, 230, 73]);
    // One past the right and the bottom stays there.
    assert_eq!(rect(4), [363, 266, 425, 301]);
}

#[test]
fn owned_popups_child_captions_and_ds_control_are_placed_as_on_windows_98() {
    use Arg::*;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const DS_ABSALIGN: u32 = 0x0001;
    const DS_CONTROL: u32 = 0x0400;
    let pop = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let child = WS_CHILD | WS_CAPTION | WS_SYSMENU;
    // Each dialog's style, place, and whether the first one owns it.
    let dialogs: [(u32, [i16; 2], bool); 10] = [
        (pop, [10, 10], false),
        (pop, [20, 20], true),
        (pop | DS_ABSALIGN, [20, 20], true),
        (pop, [-1, -1], true),
        (pop, [-9, -9], true),
        (pop | DS_CONTROL, [20, 20], true),
        (child, [0, 0], true),
        (child | DS_CONTROL, [50, 0], true),
        (pop, [400, 10], false),
        (pop, [10, 300], false),
    ];
    let n = dialogs.len();
    let template = |i: usize| FREE + 0x80 * i as u32;
    let rect_at = |i: usize| FREE + 0x80 * n as u32 + 16 * i as u32;
    let mut d = data();
    let mut calls = vec![call("GetModuleHandleA", &[I(0)])];
    for (i, (style, at, owned)) in dialogs.into_iter().enumerate() {
        // The owner is 150 by 80 units, the others 40 by 20.
        let size = if i == 0 { [150, 80] } else { [40, 20] };
        put(
            &mut d,
            template(i),
            &dialog_template(false, style, 0, at, size),
        );
        let owner = if owned { Res(1) } else { I(0) };
        calls.push(call(
            "CreateDialogIndirectParamA",
            &[Res(0), At(template(i)), owner, I(0), I(0)],
        ));
    }
    for i in 0..n {
        calls.push(call("GetWindowRect", &[Res(1 + i), At(rect_at(i))]));
    }
    let (cpu, at) = run("dialog_owned", &d, &calls);
    let r = results(&cpu, at, calls.len());
    for (i, v) in r[1..=n].iter().enumerate() {
        assert_ne!(*v, 0, "dialog {i} is made");
    }
    let rect = |i: usize| [0, 4, 8, 12].map(|o| peek(&cpu, at + rect_at(i) + o) as i32);
    // What Windows 98 SE gives the same templates. The owner's client
    // area is at (18, 38), and an owned popup's window corner goes at its
    // template's place in it; DS_ABSALIGN makes the place the screen's.
    assert_eq!(rect(0), [15, 16, 246, 171]);
    assert_eq!(rect(1), [48, 71, 114, 129]);
    assert_eq!(rect(2), [30, 33, 96, 91]);
    // A place left of or above the client area rounds toward it: -1
    // unit is -1 pixel across and down, -9 units -13 and -14.
    assert_eq!(rect(3), [17, 37, 83, 95]);
    assert_eq!(rect(4), [5, 24, 71, 82]);
    // DS_CONTROL takes the caption and the frame away from a popup and
    // a child; a child dialog without it keeps its caption.
    assert_eq!(rect(5), [48, 71, 108, 104]);
    assert_eq!(rect(6), [18, 38, 84, 96]);
    assert_eq!(rect(7), [93, 38, 153, 71]);
    // A popup past the right of the screen ends at its edge; one past
    // the bottom ends 4 pixels above the bottom of the work area, which
    // Windows 98 SE had at 452 and the built-in Windows has at 480.
    assert_eq!(rect(8), [574, 16, 640, 74]);
    assert_eq!(rect(9), [15, 418, 81, 476]);
}

/// A popup of a class with CS_SAVEBITS (the dialog class here, menus
/// too) gives the screen back what was under it when it hides: the
/// window under it isn't asked to paint, and what it drew there before
/// shows again. A popup of a class without it leaves the window under it
/// to paint that part. A program that doesn't paint while a dialog it
/// opened from a menu waits for an empty queue to show (Chaos
/// Overlords) depends on the menu's.
#[test]
fn a_popup_that_saves_bits_gives_them_back_as_it_hides() {
    use Arg::*;
    const S_DIALOG: u32 = 0x280;
    const WS_POPUP: u32 = 0x8000_0000;
    const BLACKNESS: u32 = 0x0000_0042;
    const SW_HIDE: u32 = 0;
    for (class, saves) in [(S_DIALOG, true), (S_STATIC, false)] {
        let calls = [
            parent(),
            call("GetDC", &[Res(0)]),
            call("GetDC", &[I(0)]),
            call(
                "PatBlt",
                &[Res(1), I(0), I(0), I(300), I(200), I(BLACKNESS)],
            ),
            call("ValidateRect", &[Res(0), I(0)]),
            call(
                "CreateWindowExA",
                &[
                    I(0),
                    At(class),
                    I(0),
                    I(WS_POPUP | WS_VISIBLE),
                    I(20),
                    I(20),
                    I(100),
                    I(80),
                    Res(0),
                    I(0),
                    I(0),
                    I(0),
                ],
            ),
            call("UpdateWindow", &[Res(5)]),
            call("GetPixel", &[Res(2), I(50), I(50)]),
            call("ShowWindow", &[Res(5), I(SW_HIDE)]),
            call("GetUpdateRect", &[Res(0), I(0), I(0)]),
            call("GetPixel", &[Res(2), I(50), I(50)]),
        ];
        let mut d = data();
        strings(&mut d);
        put(&mut d, S_DIALOG, b"#32770\0");
        let (cpu, at) = run("save_bits", &d, &calls);
        let r = results(&cpu, at, calls.len());
        assert_ne!(r[5], 0, "the popup is made");
        assert_ne!(r[7], 0, "it painted over the black");
        assert_ne!(r[8], 0, "and was visible");
        if saves {
            assert_eq!(r[9], 0, "the window under it has nothing to paint");
            assert_eq!(r[10], 0, "the black shows again");
        } else {
            assert_ne!(r[9], 0, "the window under it paints what it uncovered");
        }
    }
}

/// An etched frame (SS_ETCHEDFRAME) draws its edge and leaves its inside
/// as it was, as Wine's static.c paints it: dialogs put controls inside
/// such frames, and Galapagos' launcher puts its device list in one that
/// comes after the list and covers it (#2683). The inside of the frame,
/// blacked out and then invalidated with an erase, stays black, and the
/// edge is drawn.
#[test]
fn an_etched_frame_leaves_its_inside_as_it_was() {
    use Arg::*;
    const SS_ETCHEDFRAME: u32 = 0x12;
    const BLACKNESS: u32 = 0x0000_0042;
    let calls = [
        parent(),
        child(S_STATIC, SS_ETCHEDFRAME, 100, 100, 0, 1),
        call("UpdateWindow", &[Res(0)]),
        call("GetDC", &[Res(1)]),
        call(
            "PatBlt",
            &[Res(3), I(0), I(0), I(100), I(100), I(BLACKNESS)],
        ),
        call("InvalidateRect", &[Res(1), I(0), I(1)]),
        call("UpdateWindow", &[Res(1)]),
        call("GetPixel", &[Res(3), I(50), I(50)]),
        call("GetPixel", &[Res(3), I(0), I(50)]),
    ];
    let mut d = data();
    strings(&mut d);
    let (cpu, at) = run("etched_frame", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[1], 0, "the frame is made");
    assert_eq!(r[7], 0, "its inside stays black");
    // GetPixel's CLR_INVALID would mean it read nothing there.
    assert!(r[8] != 0 && r[8] != 0xFFFF_FFFF, "its edge is drawn");
}

/// An etched line (SS_ETCHEDHORZ, SS_ETCHEDVERT) gets WS_EX_STATICEDGE
/// as it is made, and its WM_CREATE sizes it to its client area's width
/// by 2, or 2 by its height: made 100 by 100, it is 98 by 2 (or 2 by
/// 98) with an empty client area, as on Windows 98 SE
/// (fixtures/probe-child-invalidate, part 3). An etched frame keeps its
/// size and gets no extended style.
#[test]
fn an_etched_line_is_its_static_edge() {
    use Arg::*;
    const SS_ETCHEDHORZ: u32 = 0x10;
    const SS_ETCHEDVERT: u32 = 0x11;
    const SS_ETCHEDFRAME: u32 = 0x12;
    const GWL_EXSTYLE: u32 = -20i32 as u32;
    const WS_EX_STATICEDGE: u32 = 0x0002_0000;
    // A static made by the call at `n`, its window and client rectangles
    // kept at `out`.
    let made = |n: usize, style: u32, out: u32| {
        [
            child(S_STATIC, style, 100, 100, 0, 1),
            call("GetWindowRect", &[Res(n), At(out)]),
            call("GetClientRect", &[Res(n), At(out + 0x10)]),
            call("GetWindowLongA", &[Res(n), I(GWL_EXSTYLE)]),
            call("DestroyWindow", &[Res(n)]),
        ]
    };
    let mut calls = vec![parent()];
    calls.extend(made(1, SS_ETCHEDHORZ, FREE));
    calls.extend(made(6, SS_ETCHEDVERT, FREE + 0x20));
    calls.extend(made(11, SS_ETCHEDFRAME, FREE + 0x40));
    let mut d = data();
    strings(&mut d);
    let (cpu, at) = run("etched_line", &d, &calls);
    let r = results(&cpu, at, calls.len());
    let rect = |out: u32| -> Vec<i32> {
        (0..4)
            .map(|i| peek(&cpu, at + out + 4 * i) as i32)
            .collect()
    };
    let size = |out: u32| {
        let r = rect(out);
        [r[2] - r[0], r[3] - r[1]]
    };
    for (n, name) in [(1, "horizontal line"), (6, "vertical line"), (11, "frame")] {
        assert_ne!(r[n], 0, "the {name} is made");
    }
    assert_eq!(size(FREE), [98, 2], "the horizontal line's window");
    assert_eq!(rect(FREE + 0x10), [0, 0, 96, 0], "its client area");
    assert_eq!(r[4] & WS_EX_STATICEDGE, WS_EX_STATICEDGE, "its static edge");
    assert_eq!(size(FREE + 0x20), [2, 98], "the vertical line's window");
    assert_eq!(rect(FREE + 0x30), [0, 0, 0, 96], "its client area");
    assert_eq!(r[9] & WS_EX_STATICEDGE, WS_EX_STATICEDGE, "its static edge");
    assert_eq!(size(FREE + 0x40), [100, 100], "the frame keeps its size");
    assert_eq!(rect(FREE + 0x50), [0, 0, 100, 100], "and its client area");
    assert_eq!(r[14], 0, "and has no extended style");
}

/// A program's first window that saves bits (a message box of a program
/// with no window of its own) shows over the desktop's background,
/// which Windows 98 painted as it started, and gives it back as it
/// hides. Sub Culture's 1.16 patch shows its message boxes so.
#[test]
fn the_first_popup_that_saves_bits_gives_back_the_desktop() {
    use Arg::*;
    const S_DIALOG: u32 = 0x280;
    const WS_POPUP: u32 = 0x8000_0000;
    const SW_HIDE: u32 = 0;
    let calls = [
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_DIALOG),
                I(0),
                I(WS_POPUP | WS_VISIBLE),
                I(20),
                I(20),
                I(100),
                I(80),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        call("UpdateWindow", &[Res(0)]),
        call("GetDC", &[I(0)]),
        call("GetPixel", &[Res(2), I(300), I(300)]),
        call("GetPixel", &[Res(2), I(50), I(50)]),
        call("ShowWindow", &[Res(0), I(SW_HIDE)]),
        call("GetPixel", &[Res(2), I(50), I(50)]),
    ];
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_DIALOG, b"#32770\0");
    let (cpu, at) = run("save_bits_first", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[0], 0, "the popup is made");
    assert_ne!(r[3], 0, "the desktop isn't black");
    assert_ne!(r[4], r[3], "the popup covers it");
    assert_ne!(r[5], 0, "the popup was visible");
    assert_eq!(r[6], r[3], "the desktop shows again where it was");
}

/// A popup of a class with CS_SAVEBITS gives back only what didn't
/// change under it while it showed: the window under it paints the part
/// it had yet to paint as the popup showed, and the part invalidated
/// while the popup covered it, as real Windows invalidates the stale
/// part of a window's saved bits. A child of the popup moving changes
/// nothing under it.
#[test]
fn a_popup_that_saves_bits_has_what_changed_under_it_painted() {
    use Arg::*;
    const S_DIALOG: u32 = 0x280;
    const WS_POPUP: u32 = 0x8000_0000;
    const SW_HIDE: u32 = 0;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const RECT: u32 = FREE + 0x80;
    #[derive(PartialEq)]
    enum Change {
        Before,
        While,
        Child,
    }
    let window = |class: u32, style: u32, at: i32, size: i32, owner: Arg| {
        let (at, size) = (at as u32, size as u32);
        let place = [I(at), I(at), I(size), I(size * 4 / 5)];
        let mut args = vec![I(0), At(class), I(0), I(style)];
        args.extend(place);
        args.extend([owner, I(0), I(0), I(0)]);
        call("CreateWindowExA", &args)
    };
    for (change, painted) in [
        (Change::Before, true),
        (Change::While, true),
        (Change::Child, false),
    ] {
        let mut calls = vec![parent(), call("ValidateRect", &[Res(0), I(0)])];
        if change == Change::Before {
            calls.push(call("InvalidateRect", &[Res(0), I(0), I(0)]));
        }
        let popup = calls.len();
        calls.push(window(S_DIALOG, WS_POPUP | WS_VISIBLE, 20, 100, Res(0)));
        calls.push(call("UpdateWindow", &[Res(popup)]));
        match change {
            Change::Before => calls.push(call("UpdateWindow", &[Res(0)])),
            Change::While => {
                calls.push(call("InvalidateRect", &[Res(0), I(0), I(0)]));
                calls.push(call("UpdateWindow", &[Res(0)]));
            }
            Change::Child => {
                let child = calls.len();
                calls.push(window(S_STATIC, WS_CHILD | WS_VISIBLE, 10, 20, Res(popup)));
                let flags = SWP_NOSIZE | SWP_NOZORDER;
                let to = [I(30), I(30), I(0), I(0), I(flags)];
                let mut args = vec![Res(child), I(0)];
                args.extend(to);
                calls.push(call("SetWindowPos", &args));
            }
        }
        let hide = calls.len();
        calls.push(call("ShowWindow", &[Res(popup), I(SW_HIDE)]));
        calls.push(call("GetUpdateRect", &[Res(0), At(RECT), I(0)]));
        let mut d = data();
        strings(&mut d);
        put(&mut d, S_DIALOG, b"#32770\0");
        let (cpu, at) = run("save_bits_stale", &d, &calls);
        let r = results(&cpu, at, calls.len());
        assert_ne!(r[popup], 0, "the popup is made");
        assert_ne!(r[hide], 0, "it was visible");
        if painted {
            assert_ne!(r[hide + 1], 0, "the window under it paints what changed");
            let width = peek(&cpu, at + RECT + 8) as i32 - peek(&cpu, at + RECT) as i32;
            assert_eq!(width, 100, "only under the popup");
        } else {
            assert_eq!(r[hide + 1], 0, "the window under it has nothing to paint");
        }
    }
}

/// Windows 98 SE leaves a transparent child pending when it reaches
/// the child before a sibling that needs painting beneath it. See
/// `data/win98-updatewindow-transparent.c`.
#[test]
fn update_window_defers_a_transparent_child_with_a_dirty_sibling_below() {
    use Arg::*;
    const WS_EX_TRANSPARENT: u32 = 0x20;
    const WS_POPUP: u32 = 0x8000_0000;
    const RDW_INVALIDATE: u32 = 0x0001;
    const RDW_INTERNALPAINT: u32 = 0x0002;
    const RDW_NOCHILDREN: u32 = 0x0040;
    let window = |ex, x| {
        call(
            "CreateWindowExA",
            &[
                I(ex),
                At(S_STATIC),
                I(0),
                I(WS_CHILD | WS_VISIBLE),
                I(x),
                I(10),
                I(80),
                I(60),
                Res(0),
                I(0),
                I(0),
                I(0),
            ],
        )
    };
    let calls = [
        parent(),
        window(WS_EX_TRANSPARENT, 10),
        window(0, 90),
        call("InvalidateRect", &[Res(0), I(0), I(1)]),
        call("InvalidateRect", &[Res(1), I(0), I(0)]),
        call("InvalidateRect", &[Res(2), I(0), I(0)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("UpdateWindow", &[Res(1)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("UpdateWindow", &[Res(0)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("InvalidateRect", &[Res(0), I(0), I(1)]),
        call("ValidateRect", &[Res(2), I(0)]),
        call("UpdateWindow", &[Res(0)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
    ];
    let mut d = data();
    strings(&mut d);
    let (cpu, at) = run("update_transparent_child", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_eq!(&r[6..8], &[1, 1], "both children start dirty");
    assert_eq!(
        &r[9..11],
        &[1, 1],
        "a direct update defers the transparent child"
    );
    assert_eq!(&r[12..14], &[1, 0], "only the opaque child paints");
    assert_eq!(r[17], 0, "a later update paints the transparent child");

    // The sibling's own pending paint counts even if it is
    // transparent. A pending paint deeper in its subtree does not.
    // See data/win98-updatewindow-transparent-siblings.c.
    for (ex, dirty, pending) in [(WS_EX_TRANSPARENT, 2, 1), (0, 3, 0)] {
        let calls = [
            parent(),
            window(WS_EX_TRANSPARENT, 10),
            window(ex, 90),
            child(S_STATIC, 0, 20, 20, 2, 3),
            call("InvalidateRect", &[Res(0), I(0), I(0)]),
            call("ValidateRect", &[Res(2), I(0)]),
            call("ValidateRect", &[Res(3), I(0)]),
            call("InvalidateRect", &[Res(1), I(0), I(0)]),
            call(
                "RedrawWindow",
                &[Res(dirty), I(0), I(0), I(RDW_INVALIDATE | RDW_NOCHILDREN)],
            ),
            call("GetUpdateRect", &[Res(2), I(0), I(0)]),
            call("GetUpdateRect", &[Res(3), I(0), I(0)]),
            call("UpdateWindow", &[Res(0)]),
            call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        ];
        let (cpu, at) = run("update_transparent_sibling", &d, &calls);
        let r = results(&cpu, at, calls.len());
        assert_eq!(&r[9..11], &[(dirty == 2) as u32, (dirty == 3) as u32]);
        assert_eq!(r[12], pending, "foreground paint with window {dirty} dirty");
    }

    // A lower sibling with only RDW_INTERNALPAINT (no update region)
    // still defers the transparent child.
    let internal_calls = [
        parent(),
        window(WS_EX_TRANSPARENT, 10),
        window(0, 90),
        call("ValidateRect", &[Res(0), I(0)]),
        call("ValidateRect", &[Res(1), I(0)]),
        call("ValidateRect", &[Res(2), I(0)]),
        call("InvalidateRect", &[Res(1), I(0), I(0)]),
        call("RedrawWindow", &[Res(2), I(0), I(0), I(RDW_INTERNALPAINT)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("UpdateWindow", &[Res(1)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
    ];
    let (cpu, at) = run("update_transparent_internal_sibling", &d, &internal_calls);
    let r = results(&cpu, at, internal_calls.len());
    assert_eq!(r[8], 0, "lower sibling has no update region");
    assert_eq!(r[10], 1, "RDW_INTERNALPAINT on lower sibling still defers");

    // Top-level transparent windows (WS_OVERLAPPEDWINDOW, WS_POPUP,
    // and WS_POPUP | WS_CHILD) are also deferred behind a visible
    // dirty top-level sibling on Windows 98 SE. See
    // data/win98-updatewindow-transparent-edges.c.
    for style in [
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        WS_POPUP | WS_VISIBLE,
        WS_POPUP | WS_CHILD | WS_VISIBLE,
    ] {
        // Create the lower sibling first so the transparent top-level
        // window (created second) sits above it in Z-order.
        let top_calls = [
            call(
                "CreateWindowExA",
                &[
                    I(0),
                    At(S_STATIC),
                    I(0),
                    I(WS_OVERLAPPEDWINDOW | WS_VISIBLE),
                    I(90),
                    I(10),
                    I(80),
                    I(60),
                    I(0),
                    I(0),
                    I(0),
                    I(0),
                ],
            ),
            call(
                "CreateWindowExA",
                &[
                    I(WS_EX_TRANSPARENT),
                    At(S_STATIC),
                    I(0),
                    I(style),
                    I(10),
                    I(10),
                    I(80),
                    I(60),
                    I(0),
                    I(0),
                    I(0),
                    I(0),
                ],
            ),
            call("InvalidateRect", &[Res(0), I(0), I(0)]),
            call("InvalidateRect", &[Res(1), I(0), I(0)]),
            call("UpdateWindow", &[Res(1)]),
            call("GetUpdateRect", &[Res(1), I(0), I(0)]),
            call("GetUpdateRect", &[Res(0), I(0), I(0)]),
        ];
        let (cpu, at) = run("update_transparent_toplevel", &d, &top_calls);
        let r = results(&cpu, at, top_calls.len());
        assert_eq!(
            &r[5..7],
            &[1, 1],
            "top-level style {style:#x} is deferred behind a dirty sibling"
        );
    }

    // A dirty child inside a deferred transparent child is also
    // skipped during UpdateWindow(parent) and UpdateWindow(foreground),
    // while the lower sibling still paints.
    let subtree_calls = [
        parent(),
        window(WS_EX_TRANSPARENT, 10),
        child(S_STATIC, 0, 20, 20, 1, 2),
        window(0, 90),
        call("InvalidateRect", &[Res(0), I(0), I(0)]),
        call("InvalidateRect", &[Res(1), I(0), I(0)]),
        call("InvalidateRect", &[Res(2), I(0), I(0)]),
        call("InvalidateRect", &[Res(3), I(0), I(0)]),
        call("UpdateWindow", &[Res(1)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("UpdateWindow", &[Res(0)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("GetUpdateRect", &[Res(3), I(0), I(0)]),
    ];
    let (cpu, at) = run("update_transparent_subtree", &d, &subtree_calls);
    let r = results(&cpu, at, subtree_calls.len());
    assert_eq!(
        &r[9..11],
        &[1, 1],
        "direct UpdateWindow skips the deferred transparent child's child"
    );
    assert_eq!(
        &r[12..15],
        &[1, 1, 0],
        "UpdateWindow(parent) skips the deferred subtree and paints the sibling"
    );

    // When the transparent child itself is clean, UpdateWindow(foreground)
    // still defers its dirty child, while UpdateWindow(parent) descends
    // to paint its dirty child.
    let clean_fg_calls = [
        parent(),
        window(WS_EX_TRANSPARENT, 10),
        child(S_STATIC, 0, 20, 20, 1, 2),
        window(0, 90),
        call("InvalidateRect", &[Res(0), I(0), I(0)]),
        call("ValidateRect", &[Res(1), I(0)]),
        call("InvalidateRect", &[Res(2), I(0), I(0)]),
        call("InvalidateRect", &[Res(3), I(0), I(0)]),
        call("UpdateWindow", &[Res(1)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("UpdateWindow", &[Res(0)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
        call("GetUpdateRect", &[Res(2), I(0), I(0)]),
        call("GetUpdateRect", &[Res(3), I(0), I(0)]),
    ];
    let (cpu, at) = run("update_clean_transparent_subtree", &d, &clean_fg_calls);
    let r = results(&cpu, at, clean_fg_calls.len());
    assert_eq!(
        r[9], 1,
        "direct UpdateWindow on clean transparent root still defers its dirty child"
    );
    assert_eq!(
        &r[11..14],
        &[0, 0, 0],
        "clean transparent child does not block its dirty child during UpdateWindow(parent)"
    );

    // Hiding a lower sibling via ShowWindow(SW_HIDE) clears its
    // pending paint, so it no longer defers the transparent child.
    let hidden_calls = [
        parent(),
        window(WS_EX_TRANSPARENT, 10),
        window(0, 90),
        call("InvalidateRect", &[Res(1), I(0), I(0)]),
        call("InvalidateRect", &[Res(2), I(0), I(0)]),
        call("ShowWindow", &[Res(2), I(0)]),
        call("UpdateWindow", &[Res(1)]),
        call("GetUpdateRect", &[Res(1), I(0), I(0)]),
    ];
    let (cpu, at) = run("update_transparent_hidden_sibling", &d, &hidden_calls);
    let r = results(&cpu, at, hidden_calls.len());
    assert_eq!(r[7], 0, "ShowWindow(SW_HIDE) on lower sibling clears its paint");
}

/// An AVI file of 8-bit RLE8 `frames`, `width` by `height`, with the
/// colours `palette` (blue, green, red), 100 ms a frame and no index.
fn rle8_avi(width: u32, height: u32, palette: &[[u8; 3]], frames: &[Vec<u8>]) -> Vec<u8> {
    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }
    fn list(kind: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
        let mut data = kind.to_vec();
        data.extend(parts.concat());
        chunk(b"LIST", &data)
    }
    let words = |w: &[u32]| w.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let n = frames.len() as u32;
    // MainAVIHeader: 100000 us a frame, the frames, one stream, the size.
    let avih = words(&[100_000, 0, 0, 0, n, 0, 1, 0, width, height, 0, 0, 0, 0]);
    // AVIStreamHeader: "vids", "RLE ", 10 frames a second, the length.
    let mut strh = b"vidsRLE ".to_vec();
    strh.extend(words(&[0, 0, 0, 1, 10, 0, n, 0, 0, 0, 0, 0]));
    // BITMAPINFOHEADER of BI_RLE8, then the colours.
    let mut strf = words(&[40, width, height]);
    strf.extend([1, 0, 8, 0]);
    strf.extend(words(&[1, 0, 0, 0, palette.len() as u32, 0]));
    for &[b, g, r] in palette {
        strf.extend([b, g, r, 0]);
    }
    let strl = list(b"strl", &[chunk(b"strh", &strh), chunk(b"strf", &strf)]);
    let hdrl = list(b"hdrl", &[chunk(b"avih", &avih), strl]);
    let chunks: Vec<Vec<u8>> = frames.iter().map(|f| chunk(b"00dc", f)).collect();
    let movi = list(b"movi", &chunks);
    let mut body = b"AVI ".to_vec();
    body.extend(hdrl);
    body.extend(movi);
    chunk(b"RIFF", &body)
}

/// An animation control opens an RLE8 clip from a file, takes its size
/// without ACS_CENTER, shows the frame ACM_PLAY seeks to, plays and
/// stops; with ACS_CENTER and ACS_TRANSPARENT it keeps its size, paints
/// nothing before a frame is drawn, and fills the colour of the first
/// drawn frame's top left pixel with the parent's brush. It refuses a
/// range that runs backwards, and lets clicks through.
#[test]
fn an_animation_control_plays_an_rle8_clip() {
    use Arg::*;
    const WM_NCHITTEST: u32 = 0x0084;
    const ACM_OPENA: u32 = 0x0464;
    const ACM_PLAY: u32 = 0x0465;
    const ACM_STOP: u32 = 0x0466;
    const ACM_ISPLAYING: u32 = 0x0468;
    const ACS_CENTER: u32 = 0x01;
    const ACS_TRANSPARENT: u32 = 0x02;
    const S_ANIMATE: u32 = 0x260;
    const S_FILE: u32 = 0x280;
    const S_NONE: u32 = 0x2A0;
    const RECT: u32 = FREE;
    const RECT2: u32 = FREE + 0x10;
    const RED: u32 = 0x0000_00FF;
    const BLUE: u32 = 0x00FF_0000;
    // 4 by 2: frame 0 all colour 0 (red), frame 1 all colour 1 (blue),
    // each row a run of 4 and its end, then the end of the picture.
    let frame = |c: u8| vec![4, c, 0, 0, 4, c, 0, 0, 0, 1];
    let clip = rle8_avi(4, 2, &[[0, 0, 255], [255, 0, 0]], &[frame(0), frame(1)]);
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_ANIMATE, b"SysAnimate32\0");
    put(&mut d, S_FILE, b"C:\\A.AVI\0");
    put(&mut d, S_NONE, b"C:\\NONE.AVI\0");
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_ANIMATE, 0, 50, 50, 1, 7),
        send(2, ACM_OPENA, I(0), At(S_FILE)),
        call("GetClientRect", &[Res(2), At(RECT)]),
        send(2, ACM_PLAY, I(1), I(0)),
        call("GetDC", &[Res(2)]),
        call("GetPixel", &[Res(6), I(1), I(1)]),
        send(2, ACM_PLAY, I(1), I(1 | 1 << 16)),
        call("GetPixel", &[Res(6), I(1), I(1)]),
        send(2, ACM_ISPLAYING, I(0), I(0)),
        send(2, ACM_PLAY, I(u32::MAX), I(0xFFFF << 16)),
        send(2, ACM_ISPLAYING, I(0), I(0)),
        send(2, ACM_STOP, I(0), I(0)),
        send(2, ACM_ISPLAYING, I(0), I(0)),
        send(2, ACM_OPENA, I(0), At(S_NONE)),
        child(S_ANIMATE, ACS_CENTER | ACS_TRANSPARENT, 20, 20, 1, 8),
        send(16, ACM_OPENA, I(0), At(S_FILE)),
        call("GetClientRect", &[Res(16), At(RECT2)]),
        call("GetDC", &[Res(16)]),
        // A paint before any frame is drawn, inside the frame, which is at
        // (8, 9) to (12, 11).
        call("UpdateWindow", &[Res(16)]),
        call("GetPixel", &[Res(19), I(10), I(10)]),
        send(16, ACM_PLAY, I(1), I(1 | 1 << 16)),
        // Inside the frame and outside it.
        call("GetPixel", &[Res(19), I(10), I(10)]),
        call("GetPixel", &[Res(19), I(1), I(1)]),
        send(16, ACM_PLAY, I(1), I(1)),
        send(16, WM_NCHITTEST, I(0), I(0)),
    ];
    let test = "animate";
    let (exe, at) = program(&d, &calls);
    let cpu = machine(test, exe);
    fs::write(drive_c(test).join("A.AVI"), clip).unwrap();
    let (cpu, at) = run_machine(cpu, at);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[2], 0, "the control is made");
    assert_eq!(r[3], 1, "it opens the clip");
    let size = |at: u32| [peek(&cpu, at + 8), peek(&cpu, at + 12)];
    assert_eq!(size(at + RECT), [4, 2], "it takes the frames' size");
    assert_eq!(r[5], 1, "it seeks to frame 0");
    assert_eq!(r[7], RED, "it shows frame 0");
    assert_eq!(r[9], BLUE, "then frame 1");
    assert_eq!(r[10], 0, "a seek doesn't play");
    assert_eq!(r[11], 1, "ACM_PLAY of the whole clip");
    assert_eq!(r[12], 1, "plays");
    assert_eq!(r[13], 1, "ACM_STOP");
    assert_eq!(r[14], 0, "stops it");
    assert_eq!(r[15], 0, "a file that isn't there doesn't open");
    assert_eq!(r[17], 1, "the centred control opens the clip");
    assert_eq!(size(at + RECT2), [20, 20], "and keeps its size");
    let (before, inside, outside) = (r[21], r[23], r[24]);
    assert_ne!(outside, 0xFFFF_FFFF, "GetPixel read the window");
    assert_eq!(before, outside, "nothing is painted before a frame is");
    assert_eq!(r[22], 1, "it seeks to frame 1");
    assert_ne!(inside, BLUE, "the first frame drawn gives the transparent colour");
    assert_eq!(inside, outside, "in the brush the window is erased with");
    assert_eq!(r[25], 0, "a range that runs backwards doesn't play");
    assert_eq!(r[26], u32::MAX, "clicks go through the control (HTTRANSPARENT)");
}

/// With ACS_TIMER and `window_timers=win98` a clip of 100 ms a frame plays
/// at the ticks of window timers, a frame every 110 ms, as on Windows 98 SE
/// (fixtures/probe-window-timers, tmmore.c). Without it the clip doesn't
/// wait for the ticks there either: it takes the 100 ms here, and some 14
/// ms more in the probe, which doesn't show why. With `window_timers=fast`
/// both take the 100 ms.
#[test]
fn an_animation_control_goes_by_window_timers_with_acs_timer_only() {
    use Arg::*;
    const ACM_OPENA: u32 = 0x0464;
    const ACM_PLAY: u32 = 0x0465;
    const ACS_TIMER: u32 = 0x08;
    const WM_TIMER: u32 = 0x0113;
    const S_ANIMATE: u32 = 0x260;
    const S_FILE: u32 = 0x280;
    // The MSGs of the first and the last timer message, and of those
    // between them.
    const FIRST: u32 = FREE;
    const LAST: u32 = FREE + 0x20;
    let frame = |c: u8| vec![4, c, 0, 0, 4, c, 0, 0, 0, 1];
    let clip = rle8_avi(4, 2, &[[0, 0, 255], [255, 0, 0]], &[frame(0), frame(1)]);
    use rust_dos::config::WindowTimers;
    let runs = [
        (0, WindowTimers::Win98, "animate_pace", 300),
        (ACS_TIMER, WindowTimers::Win98, "animate_ticks", 330),
        (ACS_TIMER, WindowTimers::Fast, "animate_fast", 300),
    ];
    for (style, timers, test, time) in runs {
        let mut d = data();
        strings(&mut d);
        put(&mut d, S_ANIMATE, b"SysAnimate32\0");
        put(&mut d, S_FILE, b"C:\\A.AVI\0");
        let next = |msg| call("GetMessageA", &[At(msg), Res(2), I(WM_TIMER), I(WM_TIMER)]);
        let calls = [
            call("InitCommonControls", &[]),
            parent(),
            child(S_ANIMATE, style, 50, 50, 1, 7),
            send(2, ACM_OPENA, I(0), At(S_FILE)),
            send(2, ACM_PLAY, I(u32::MAX), I(0xFFFF << 16)),
            next(FIRST),
            next(LAST),
            next(LAST),
            next(LAST),
        ];
        let (exe, at) = program(&d, &calls);
        let cpu = machine_with(test, exe, |cpu| cpu.bus.win32.window_timers = timers);
        fs::write(drive_c(test).join("A.AVI"), &clip).unwrap();
        let (cpu, at) = run_machine(cpu, at);
        let r = results(&cpu, at, calls.len());
        assert_eq!((r[4], r[8]), (1, 1), "{test}: it plays");
        let taken = |msg| peek(&cpu, at + msg + 16);
        let three = taken(LAST).wrapping_sub(taken(FIRST));
        assert!((time - 2..=time + 4).contains(&three), "{test}: {three} ms");
    }
}

/// SHELL32's clips open by their numbers and give the control their size.
/// They come from the module that made the control, as on Windows 98 SE
/// (fixtures/probe-shell-avi), or from the one that ACM_OPEN's wParam
/// names, as Microsoft's reference of ACM_OPEN says. On main ACM_OPEN returned 0,
/// and Delphi's TAnimate raised "Cannot open AVI.". It finds the resource
/// itself too.
#[test]
fn an_animation_control_opens_the_shells_clips() {
    use Arg::*;
    const ACM_OPENA: u32 = 0x0464;
    const S_ANIMATE: u32 = 0x260;
    const S_SHELL: u32 = 0x280;
    const S_AVI: u32 = 0x2A0;
    const RECT: u32 = FREE;
    const RECT2: u32 = FREE + 0x10;
    let mut d = data();
    strings(&mut d);
    put(&mut d, S_ANIMATE, b"SysAnimate32\0");
    put(&mut d, S_SHELL, b"SHELL32.DLL\0");
    put(&mut d, S_AVI, b"AVI\0");
    let style = I(WS_CHILD | WS_VISIBLE);
    let control = |instance: Arg| {
        let place = [I(10), I(10), I(5), I(5)];
        let [x, y, w, h] = place;
        let args = [I(0), At(S_ANIMATE), I(0), style, x, y, w, h, Res(1), I(7), instance, I(0)];
        call("CreateWindowExA", &args)
    };
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        call("LoadLibraryA", &[At(S_SHELL)]),
        control(Res(2)),
        send(3, ACM_OPENA, I(0), I(152)),
        call("GetClientRect", &[Res(3), At(RECT)]),
        control(I(0)),
        send(6, ACM_OPENA, Res(2), I(160)),
        call("GetClientRect", &[Res(6), At(RECT2)]),
        send(6, ACM_OPENA, Res(2), I(153)),
        call("FindResourceA", &[Res(2), I(152), At(S_AVI)]),
        call("SizeofResource", &[Res(2), Res(10)]),
    ];
    let (exe, at) = program(&d, &calls);
    let (cpu, at) = run_machine(machine("shell_clips", exe), at);
    let r = results(&cpu, at, calls.len());
    let size = |at: u32| [peek(&cpu, at + 8), peek(&cpu, at + 12)];
    assert_eq!((r[4], size(at + RECT)), (1, [48, 45]), "the control's module");
    assert_eq!((r[7], size(at + RECT2)), (1, [272, 60]), "the module given");
    assert_eq!(r[9], 0, "no such clip");
    assert!(r[10] != 0 && r[11] > 0x100, "{:X}, {} bytes", r[10], r[11]);
}

/// The hot key control takes keys with the modifiers the thread's key
/// state holds, follows its rules, tells its parent with EN_CHANGE when
/// a key changes the hot key, and draws its name in its font with the
/// caret after it: what Windows 98 SE's does in
/// fixtures/probe-hotkey-control.
#[test]
fn a_hot_key_control_takes_keys_as_windows_98s_does() {
    use Arg::*;
    const S_PARENT: u32 = 0x300;
    const S_HOTKEY: u32 = 0x320;
    const S_TITLE: u32 = 0x340;
    const S_CTRL_G: u32 = 0x350;
    const WC: u32 = FREE;
    const RECT: u32 = 0x460;
    const TEXT: u32 = 0x480;
    const CARET: u32 = 0x4A0;
    const SIZE: u32 = 0x4B0;
    const CTRL_SHIFT: u32 = 0x500;
    const NO_KEYS: u32 = 0x600;
    const NAME: u32 = 0x700;
    const GWL_EXSTYLE: u32 = -20i32 as u32;
    const SYSTEM_FONT: u32 = 13;
    const WM_GETFONT: u32 = 0x0031;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const WM_CHAR: u32 = 0x0102;
    const WM_GETDLGCODE: u32 = 0x0087;
    const WM_SETTEXT: u32 = 0x000C;
    const HKM_SETHOTKEY: u32 = 0x0401;
    const HKM_GETHOTKEY: u32 = 0x0402;
    const HKM_SETRULES: u32 = 0x0403;
    const EN_CHANGE: u32 = 0x0300;
    // A key's lParam: the scan code, the extended bit, going up.
    let key = |scan: u32, extended: bool, up: bool| {
        1 | scan << 16 | (extended as u32) << 24 | if up { 0xC000_0000 } else { 0 }
    };
    let get = || send(4, HKM_GETHOTKEY, I(0), I(0));
    let mut d = data();
    put(&mut d, S_PARENT, b"HotKeyParent\0");
    put(&mut d, S_HOTKEY, b"msctls_hotkey32\0");
    put(&mut d, S_TITLE, b"text\0");
    put(&mut d, S_CTRL_G, b"Ctrl + G\0");
    d[CTRL_SHIFT as usize + 0x10] = 0x80;
    d[CTRL_SHIFT as usize + 0x11] = 0x80;
    let calls = [
        call("InitCommonControls", &[]),
        call("InterlockedExchange", &[At(WC + 4), Recorder]),
        call("RegisterClassA", &[At(WC)]),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_PARENT),
                I(0),
                I(WS_OVERLAPPEDWINDOW | WS_VISIBLE),
                I(0),
                I(0),
                I(300),
                I(200),
                I(0),
                I(0),
                I(0),
                I(0),
            ],
        ),
        call(
            "CreateWindowExA",
            &[
                I(0),
                At(S_HOTKEY),
                At(S_TITLE),
                I(WS_CHILD | WS_VISIBLE),
                I(10),
                I(10),
                I(200),
                I(24),
                Res(3),
                I(101),
                I(0),
                I(0),
            ],
        ),
        call("GetWindowLongA", &[Res(4), I(GWL_EXSTYLE)]),
        call("GetClientRect", &[Res(4), At(RECT)]),
        call("GetWindowTextA", &[Res(4), At(TEXT), I(16)]),
        send(4, WM_GETDLGCODE, I(0), I(0)),
        send(4, WM_GETFONT, I(0), I(0)),
        call("GetStockObject", &[I(SYSTEM_FONT)]),
        // 11: K alone.
        send(4, WM_KEYDOWN, I(0x4B), I(key(0x25, false, false))),
        get(),
        // 13: Ctrl and Shift down in the key state, then Shift's own
        // message, K, and Shift going up.
        call("SetKeyboardState", &[At(CTRL_SHIFT)]),
        send(4, WM_KEYDOWN, I(0x10), I(key(0x2A, false, false))),
        get(),
        send(4, WM_KEYDOWN, I(0x4B), I(key(0x25, false, false))),
        get(),
        send(4, WM_KEYUP, I(0x10), I(key(0x2A, false, true))),
        get(),
        // 20: no keys held; Insert, extended, then Backspace and a
        // character.
        call("SetKeyboardState", &[At(NO_KEYS)]),
        send(4, WM_KEYDOWN, I(0x2D), I(key(0x52, true, false))),
        get(),
        send(4, WM_KEYDOWN, I(0x08), I(key(0x0E, false, false))),
        get(),
        send(4, WM_CHAR, I(b'a' as u32), I(key(0x1E, false, false))),
        get(),
        // 27: no modifiers and Shift alone become Ctrl + Alt.
        send(4, HKM_SETRULES, I(0x03), I(0x06)),
        send(4, WM_KEYDOWN, I(0x4B), I(key(0x25, false, false))),
        get(),
        // 30: HKM_SETHOTKEY keeps the word as it is.
        send(4, HKM_SETHOTKEY, I(0xFF4B), I(0)),
        get(),
        send(4, HKM_SETRULES, I(0), I(0)),
        // 33: Ctrl + G, drawn with the caret after it.
        send(4, HKM_SETHOTKEY, I(0x0247), I(0)),
        call("SetFocus", &[Res(4)]),
        call("UpdateWindow", &[Res(4)]),
        call("GetCaretPos", &[At(CARET)]),
        call("GetDC", &[Res(4)]),
        call("GetStockObject", &[I(SYSTEM_FONT)]),
        call("SelectObject", &[Res(37), Res(38)]),
        call(
            "GetTextExtentPoint32A",
            &[Res(37), At(S_CTRL_G), I(8), At(SIZE)],
        ),
        // 41: disabled, it still takes the keys it is sent.
        call("EnableWindow", &[Res(4), I(0)]),
        send(4, WM_KEYDOWN, I(0x4A), I(key(0x24, false, false))),
        get(),
        call("GetKeyNameTextA", &[I(0x0152_0000), At(NAME), I(16)]),
        // 45: WM_SETTEXT keeps the text and returns 0.
        send(4, WM_SETTEXT, I(0), At(S_TITLE)),
        call("GetWindowTextA", &[Res(4), At(TEXT), I(16)]),
    ];
    let base = data_address(&calls);
    put32(&mut d, WC + 36, base + S_PARENT);
    let (cpu, at) = run("hotkey", &d, &calls);
    let r = results(&cpu, at, calls.len());
    assert_ne!(r[4], 0, "the control is made");
    assert_ne!(r[5] & 0x200, 0, "it has WS_EX_CLIENTEDGE");
    let rect: Vec<u32> = (0..4).map(|i| peek(&cpu, at + RECT + 4 * i)).collect();
    assert_eq!(rect, [0, 0, 196, 20], "its client area, inside the edge");
    assert_eq!(r[7], 0, "it doesn't keep the window name");
    assert_eq!(r[8], 0x81, "DLGC_WANTCHARS | DLGC_WANTARROWS");
    assert_eq!(r[9], r[10], "it starts with the system font");
    assert_eq!(r[12], 0x004B);
    assert_eq!(
        r[15], 0x0300,
        "Shift makes the modifiers the key state holds"
    );
    assert_eq!(r[17], 0x034B);
    assert_eq!(r[19], 0x034B, "a key going up changes nothing");
    assert_eq!(r[22], 0x082D, "an extended key has HOTKEYF_EXT");
    assert_eq!(r[24], 0, "Backspace clears it");
    assert_eq!(r[26], 0, "WM_CHAR does nothing");
    assert_eq!(r[29], 0x064B, "the rules replace no modifiers");
    assert_eq!(r[31], 0xFF4B);
    assert_eq!(
        peek(&cpu, at + CARET),
        1 + peek(&cpu, at + SIZE),
        "the caret"
    );
    assert_eq!(peek(&cpu, at + CARET + 4), 1);
    assert_eq!(r[43], 0x004A);
    assert_eq!(peek_str(&cpu, at + NAME), "Ins");
    assert_eq!(r[45], 0, "WM_SETTEXT returns 0");
    assert_eq!(r[46], 4, "and keeps the text");
    // EN_CHANGE for K, Shift, Ctrl + Shift + K, Insert, Backspace, K
    // under the rules and J: not for the key going up, WM_CHAR or
    // HKM_SETHOTKEY.
    assert_eq!(peek(&cpu, at + RECORD), 7, "EN_CHANGE messages");
    assert_eq!(peek(&cpu, at + RECORD + 4), 101 | EN_CHANGE << 16);
    assert_eq!(peek(&cpu, at + RECORD + 8), r[4]);
}

/// CTL3D32.DLL on Windows 98 (fixtures/probe-ctl3d): an edit control with
/// a border gets a sunken frame, whose outer line lies a pixel outside the
/// control, and a button none; the dialog and static texts get the button
/// color. Nothing works after a Ctl3dUnregister too many.
#[test]
fn ctl3d32_gives_an_edit_control_a_sunken_frame() {
    use Arg::*;
    const WS_BORDER: u32 = 0x0080_0000;
    const WM_NCPAINT: u32 = 0x85;
    const WM_CTLCOLOREDIT: u32 = 0x133;
    const WM_CTLCOLORDLG: u32 = 0x136;
    const COLOR_BTNFACE: u32 = 15;
    let mut imports = IMPORTS.to_vec();
    imports.push((
        "CTL3D32.DLL",
        &[
            "Ctl3dRegister",
            "Ctl3dUnregister",
            "Ctl3dSubclassCtl",
            "Ctl3dCtlColorEx",
        ],
    ));
    imports.push(("USER32.DLL", &["GetSysColorBrush"]));
    let mut d = data();
    strings(&mut d);
    put(&mut d, NAME, b"Button\0");
    let calls = [
        parent(),
        call("Ctl3dRegister", &[I(0)]),
        child(S_EDIT, WS_BORDER, 90, 30, 0, 1),
        child(NAME, 0, 60, 20, 0, 2),
        call("Ctl3dSubclassCtl", &[Res(2)]),
        call("Ctl3dSubclassCtl", &[Res(3)]),
        call("SendMessageA", &[Res(2), I(WM_NCPAINT), I(1), I(0)]),
        call("GetDC", &[Res(0)]),
        call("GetPixel", &[Res(7), I(9), I(9)]),
        call("GetPixel", &[Res(7), I(100), I(40)]),
        call("GetPixel", &[Res(7), I(8), I(8)]),
        call("Ctl3dCtlColorEx", &[I(WM_CTLCOLORDLG), Res(7), Res(0)]),
        call("GetSysColorBrush", &[I(COLOR_BTNFACE)]),
        call("Ctl3dCtlColorEx", &[I(WM_CTLCOLOREDIT), Res(7), Res(2)]),
        call("Ctl3dUnregister", &[I(0)]),
        call("Ctl3dUnregister", &[I(0)]),
        call("Ctl3dRegister", &[I(0)]),
    ];
    let version = rust_dos::config::WindowsVersion::Win98Se;
    let (exe, at) = program_with(imports.leak(), &d, &calls);
    let (cpu, at) = run_machine(machine_on("ctl3d32", exe, version), at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[1], r[4], r[5]), (1, 1, 0));
    assert_eq!(r[8], 0x80_8080, "the frame's top left corner");
    assert_eq!(r[9], 0xFF_FFFF, "its bottom right corner");
    assert_ne!(r[10], 0x80_8080, "outside it");
    assert_eq!(r[11], r[12]);
    assert_ne!(r[11], 0);
    assert_eq!(r[13], 0);
    assert_eq!((r[14], r[15], r[16]), (1, 1, 0));
}

/// Ctl3dSubclassDlg gives a static text another procedure for the flag 10h,
/// and leaves an icon alone, also for all flags (fixtures/probe-ctl3d).
#[test]
fn ctl3d32_leaves_an_icons_procedure() {
    use Arg::*;
    const SS_ICON: u32 = 3;
    const GWL_WNDPROC: u32 = -4i32 as u32;
    let mut imports = IMPORTS.to_vec();
    imports.push(("CTL3D32.DLL", &["Ctl3dRegister", "Ctl3dSubclassDlg"]));
    let mut d = data();
    strings(&mut d);
    put(&mut d, NAME, b"Static\0");
    let calls = [
        parent(),
        call("Ctl3dRegister", &[I(0)]),
        child(NAME, 0, 60, 20, 0, 1),
        child(NAME, SS_ICON, 60, 20, 0, 2),
        call("GetWindowLongA", &[Res(3), I(GWL_WNDPROC)]),
        call("Ctl3dSubclassDlg", &[Res(0), I(0xFFFF)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("GetWindowLongA", &[Res(3), I(GWL_WNDPROC)]),
    ];
    let version = rust_dos::config::WindowsVersion::Win98Se;
    let (exe, at) = program_with(imports.leak(), &d, &calls);
    let (cpu, at) = run_machine(machine_on("ctl3dico", exe, version), at);
    let r = results(&cpu, at, calls.len());
    assert_eq!(r[5], 1);
    assert_ne!(r[6], r[4], "the text's procedure");
    assert_eq!(r[7], r[4], "the icon's procedure");
}

/// The frame of a control without a border goes along when the control
/// moves, and Ctl3dUnsubclassCtl ends it (fixtures/probe-ctl3d).
#[test]
fn ctl3d32s_frame_moves_with_its_control() {
    use Arg::*;
    const LISTBOX_TYPE: u32 = 1;
    const BUTTON_TYPE: u32 = 0;
    const WM_SETTEXT: u32 = 0x0C;
    const WM_NCPAINT: u32 = 0x85;
    const SWP_NOSIZE_NOZORDER: u32 = 5;
    const GWL_WNDPROC: u32 = -4i32 as u32;
    let mut imports = IMPORTS.to_vec();
    imports.push((
        "CTL3D32.DLL",
        &[
            "Ctl3dRegister",
            "Ctl3dSubclassCtlEx",
            "Ctl3dUnsubclassCtl",
            "Ctl3dAutoSubclassEx",
            "Ctl3dUnAutoSubclass",
            "Ctl3dIsAutoSubclass",
            "Ctl3dDlgFramePaint",
            "Ctl3dUnregister",
        ],
    ));
    let mut d = data();
    strings(&mut d);
    put(&mut d, NAME, b"ListBox\0");
    let place = [Res(2), I(0), I(10), I(60), I(0), I(0), I(SWP_NOSIZE_NOZORDER)];
    let calls = [
        parent(),
        call("Ctl3dRegister", &[I(0)]),
        child(NAME, 0, 90, 30, 0, 1),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("Ctl3dSubclassCtlEx", &[Res(2), I(BUTTON_TYPE)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("Ctl3dSubclassCtlEx", &[Res(2), I(LISTBOX_TYPE)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("SendMessageA", &[Res(2), I(WM_NCPAINT), I(1), I(0)]),
        call("GetDC", &[Res(0)]),
        call("GetPixel", &[Res(9), I(9), I(9)]),
        call("SetWindowPos", &place),
        call("UpdateWindow", &[Res(0)]),
        call("GetPixel", &[Res(9), I(9), I(9)]),
        call("GetPixel", &[Res(9), I(9), I(59)]),
        call("Ctl3dUnsubclassCtl", &[Res(2)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("Ctl3dUnsubclassCtl", &[Res(2)]),
        call("Ctl3dAutoSubclassEx", &[I(0), I(0xFFFF)]),
        call("Ctl3dIsAutoSubclass", &[]),
        call("Ctl3dUnAutoSubclass", &[]),
        call("Ctl3dIsAutoSubclass", &[]),
        call("Ctl3dDlgFramePaint", &[Res(0), I(WM_SETTEXT), I(0), I(0)]),
        call("Ctl3dUnregister", &[I(0)]),
        call("Ctl3dUnsubclassCtl", &[Res(2)]),
        call("Ctl3dDlgFramePaint", &[Res(0), I(WM_SETTEXT), I(0), I(0)]),
    ];
    let version = rust_dos::config::WindowsVersion::Win98Se;
    let (exe, at) = program_with(imports.leak(), &d, &calls);
    let (cpu, at) = run_machine(machine_on("ctl3d32m", exe, version), at);
    let r = results(&cpu, at, calls.len());
    assert_eq!((r[4], r[5]), (1, r[3]), "a button keeps its look");
    assert_eq!(r[6], 1);
    assert_ne!(r[7], r[3]);
    assert_eq!(r[10], 0x80_8080, "the frame's top left corner");
    assert_ne!(r[13], 0x80_8080, "where the frame was");
    assert_eq!(r[14], 0x80_8080, "where it is");
    assert_eq!((r[15], r[16], r[17]), (1, r[3], 1));
    assert_eq!(r[18..=21], [1, 1, 1, 0]);
    assert_eq!(r[22], 0, "DefWindowProc gives 1");
    assert_eq!((r[24], r[25]), (0, 0), "with nothing registered");
}

const GWL_WNDPROC: u32 = -4i32 as u32;

/// A tooltip subclasses its tool's window once. With a second tool after
/// the program put its procedure over it, the two called each other until
/// the stack was gone, and LEGO Creator: Knights' Kingdom ended. The
/// procedures and the message are as on Windows 98 SE
/// (fixtures/probe-comctl32-subclass).
#[test]
fn a_tooltip_stays_below_the_programs_procedure() {
    use Arg::*;
    const TTF_SUBCLASS: u32 = 0x10;
    const TTM_ADDTOOLA: u32 = 0x0404;
    const TTM_DELTOOLA: u32 = 0x0405;
    const S_TOOLTIPS: u32 = 0x260;
    // Two TOOLINFOs of `window`, without a text.
    let data = |window: u32| {
        let mut d = data();
        strings(&mut d);
        put(&mut d, S_TOOLTIPS, b"tooltips_class32\0");
        for (at, id) in [(FREE, 1), (FREE + 0x40, 2)] {
            let words = [40, TTF_SUBCLASS, window, id, 0, 0, 50, 20];
            for (i, v) in words.into_iter().enumerate() {
                put32(&mut d, at + 4 * i as u32, v);
            }
        }
        d
    };
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_EDIT, 0, 100, 20, 1, 1),
        child(S_TOOLTIPS, 0, 0, 0, 1, 0),
        send(3, TTM_ADDTOOLA, I(0), At(FREE)),
        call("SetWindowLongA", &[Res(2), I(GWL_WNDPROC), Over]),
        send(3, TTM_ADDTOOLA, I(0), At(FREE + 0x40)),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        send(2, OVER_MESSAGE, I(0), I(0)),
        send(3, TTM_DELTOOLA, I(0), At(FREE)),
        send(3, TTM_DELTOOLA, I(0), At(FREE + 0x40)),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("SetWindowLongA", &[Res(2), I(GWL_WNDPROC), Res(5)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
    ];
    // The first run tells the window's handle, which the second gets too.
    let (cpu, at) = run("tooltip_over", &data(0), &calls);
    let window = results(&cpu, at, calls.len())[2];
    let (cpu, at) = run("tooltip_over", &data(window), &calls);
    let r = results(&cpu, at, calls.len());
    let over = r[12];
    assert_eq!((r[2], r[4], r[6]), (window, 1, 1), "the tools are added");
    assert_eq!((r[7], r[11]), (over, over), "the program's stays on top");
    assert_eq!(peek(&cpu, at + OVER_SEEN), 1, "times it got the message");
    assert_eq!(r[13], r[5], "the tooltip's is still below it");
}

/// The same for an up-down control and its buddy.
#[test]
fn an_up_down_control_stays_below_the_programs_procedure() {
    use Arg::*;
    const UDS_ARROWKEYS: u32 = 0x0020;
    const UDM_SETBUDDY: u32 = 0x0469;
    let mut d = data();
    strings(&mut d);
    let calls = [
        call("InitCommonControls", &[]),
        parent(),
        child(S_EDIT, 0, 100, 20, 1, 1),
        child(S_UPDOWN, UDS_ARROWKEYS, 20, 40, 1, 2),
        send(3, UDM_SETBUDDY, Res(2), I(0)),
        call("SetWindowLongA", &[Res(2), I(GWL_WNDPROC), Over]),
        send(3, UDM_SETBUDDY, Res(2), I(0)),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        send(2, OVER_MESSAGE, I(0), I(0)),
        call("DestroyWindow", &[Res(3)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
        call("SetWindowLongA", &[Res(2), I(GWL_WNDPROC), Res(5)]),
        call("GetWindowLongA", &[Res(2), I(GWL_WNDPROC)]),
    ];
    let (cpu, at) = run("updown_over", &d, &calls);
    let r = results(&cpu, at, calls.len());
    let over = r[11];
    assert_eq!((r[7], r[10]), (over, over), "the program's stays on top");
    assert_eq!(peek(&cpu, at + OVER_SEEN), 1, "times it got the message");
    assert_eq!(r[12], r[5], "the control's is still below it");
}

/// The program's procedure over the edit control of a label gets
/// WM_NCDESTROY, as on Windows 98 SE (fixtures/probe-comctl32-subclass).
/// The list and tree views took it out of the chain at WM_DESTROY.
#[test]
fn the_programs_procedure_over_a_labels_edit_control_sees_its_end() {
    use Arg::*;
    const LVS_LIST: u32 = 0x0003;
    const LVS_EDITLABELS: u32 = 0x0200;
    const TVS_EDITLABELS: u32 = 0x0008;
    const LVM_INSERTITEMA: u32 = 0x1007;
    const LVM_EDITLABELA: u32 = 0x1017;
    const TVM_INSERTITEMA: u32 = 0x1100;
    const TVM_EDITLABELA: u32 = 0x110E;
    const WM_KEYDOWN: u32 = 0x0100;
    const VK_ESCAPE: u32 = 0x1B;
    const S_VIEW: u32 = 0x260;
    let list = (
        "SysListView32\0",
        LVS_LIST | LVS_EDITLABELS,
        [LVM_INSERTITEMA, LVM_EDITLABELA],
        I(0),
    );
    let tree = (
        "SysTreeView32\0",
        TVS_EDITLABELS,
        [TVM_INSERTITEMA, TVM_EDITLABELA],
        Res(2),
    );
    for (class, style, [insert, edit], item) in [list, tree] {
        let mut d = data();
        strings(&mut d);
        put(&mut d, S_VIEW, class.as_bytes());
        // An LVITEM with LVIF_TEXT, or a TVINSERTSTRUCT with TVIF_TEXT.
        let text = if insert == LVM_INSERTITEMA { 20 } else { 8 + 16 };
        let mask = if insert == LVM_INSERTITEMA { 0 } else { 8 };
        put32(&mut d, FREE + mask, 1);
        put(&mut d, FREE + 0x80, b"item\0");
        // A list view without the focus edits no label.
        let calls = [
            parent(),
            child(S_VIEW, style, 200, 90, 0, 1),
            send(1, insert, I(0), At(FREE)),
            call("SetFocus", &[Res(1)]),
            send(1, edit, I(0), item),
            call("SetWindowLongA", &[Res(4), I(GWL_WNDPROC), Over]),
            send(4, WM_KEYDOWN, I(VK_ESCAPE), I(1)),
        ];
        // The data is where it is in every program.
        let (_, at) = program(&d, &calls);
        put32(&mut d, FREE + text, at + FREE + 0x80);
        let (cpu, at) = run("label_over", &d, &calls);
        let r = results(&cpu, at, calls.len());
        assert_ne!(r[4], 0, "{class}: the edit control");
        assert_eq!(peek(&cpu, at + OVER_GONE), 1, "{class}: WM_NCDESTROY");
    }
}
