//! Notepad: C:\WINDOWS\NOTEPAD.EXE, which setups and games run to show a
//! readme ("C:\WINDOWS\notepad.exe C:\WarGames\readme.txt" is what
//! WarGames' InstallShield setup gives WinExec for "View readme file
//! now").
//!
//! Windows 98 has Notepad in the Windows directory, and its registry
//! opens text files with it (registry.rs: txtfile), so ShellExecute of a
//! readme starts it too. Here the file is a PE image the emulator builds
//! (`file`), shown in C:\WINDOWS with the built-in DLLs (dll_files.rs),
//! so a program that looks for it finds it and one that starts it gets a
//! process of its own, which goes on after the program that started it
//! ends, as on Windows. Its code is the message loop of a Windows
//! program; what Notepad itself does is here, in two functions of USER32
//! that USER32 doesn't export:
//!
//! - NotepadMain reads the file the command line names, registers the
//!   window class "Notepad", makes the window, titled "readme -
//!   Notepad", with a multi-line edit control in it that has the file's
//!   text in the system's fixed font, and shows it.
//! - NotepadWndProc, the class's window procedure, keeps the edit control
//!   as big as the window and the focus in it, and ends the message loop
//!   when the window is destroyed.
//!
//! A file that is too large for Notepad isn't shown: a message box offers
//! to open it in WordPad, and Notepad ends, as on Windows 95 and 98 SE
//! (`fixtures/probe-notepad-large-file/`). Panzer Commander's setup gives
//! Notepad its readme, which is Rich Text of 1.4 MB.
//!
//! The text can be read, scrolled, selected, copied and changed, but not
//! saved: Notepad's menus (File, Edit, Search, Help) aren't there.
//!
//! WRITE.EXE in C:\WINDOWS opens documents in WordPad on Windows 98.
//! The built-in program uses the same window and message loop as Notepad
//! with the WordPad class and caption and wrapped text in the system
//! font. Its RTF reader is shared with Rich Edit. WORDPAD.EXE in
//! C:\Program Files\Accessories is the same program: the registry opens
//! .rtf, .doc and .wri files with it (document_types.reg).
//!
//! The registry's print commands give /p or /pt before the file. Nothing is
//! printed: the file opens in the window.

use super::{address_of, defwnd, string_at, user};
use crate::cpu::Cpu;
use crate::win32::gdi32;
use crate::win32::kernel32;
use crate::win32::registry;
use crate::win32::task::{self, Next, Task};
use rust_dos_pe::{self as pe, Builder, Imp};

/// Where the program is loaded: where Windows 98's NOTEPAD.EXE is.
const BASE: u32 = 0x40_0000;

/// The window class, and the edit control's id in the window, as
/// Windows 98's Notepad has them.
const CLASS: &str = "Notepad";
const WORDPAD_CLASS: &str = "WordPadClass";
const ID_EDIT: u32 = 15;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_HSCROLL: u32 = 0x0010_0000;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_NOHIDESEL: u32 = 0x0100;
const CW_USEDEFAULT: u32 = 0x8000_0000;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const COLOR_WINDOW: u32 = 5;
const SW_SHOWNORMAL: u32 = 1;

const MB_YESNO: u32 = 0x0004;
const MB_ICONQUESTION: u32 = 0x0020;
const IDYES: u32 = 6;

/// The largest file that the Notepad of Windows 95 and 98 SE opens, in
/// bytes, where the file is one line
/// (`fixtures/probe-notepad-large-file/`).
const LARGEST: usize = 64_394;

/// How much smaller the largest file is with so many line ends: the
/// probe's results.
const LINES_TAKE: [(usize, usize); 11] = [
    (0, 0),
    (128, 132),
    (316, 1_136),
    (619, 2_388),
    (1_194, 4_616),
    (2_236, 8_456),
    (2_745, 9_448),
    (4_790, 16_456),
    (5_752, 18_344),
    (8_792, 29_192),
    (11_297, 41_768),
];

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_SETFOCUS: u32 = 0x0007;
const WM_SETFONT: u32 = 0x0030;

/// The task's kinds, its first variable.
const K_OPEN: u32 = 0;
const K_SIZE: u32 = 1;
const K_FOCUS: u32 = 2;

/// The open task's variables after its kind: the show command, the
/// address of the text (with the title after it, in the same block),
/// the window, the edit control, the address of the title, whether to use
/// the WordPad window and edit styles, and, where the file is too large
/// for Notepad, the address of the command line that opens it in WordPad
/// (with the question in place of the text), else 0.
const V_SHOW: usize = 1;
const V_TEXT: usize = 2;
const V_FRAME: usize = 3;
const V_EDIT: usize = 4;
const V_TITLE: usize = 5;
const V_WORDPAD: usize = 6;
const V_COMMAND: usize = 7;

/// The open task's scratch space: the WNDCLASSA and the class names.
const SCRATCH: u32 = 80;
const S_CLASS: u32 = 48;
const S_EDIT_CLASS: u32 = 64;

/// The file of NOTEPAD.EXE: a program for the GUI subsystem whose code
/// is NotepadMain and then the message loop, which ends the process
/// with the exit code of WM_QUIT.
pub fn file(bus: &crate::bus::Bus) -> Vec<u8> {
    loop_program(bus, "NotepadMain")
}

/// The file of WRITE.EXE: NOTEPAD.EXE's program with WriteMain for
/// NotepadMain.
pub fn write_file(bus: &crate::bus::Bus) -> Vec<u8> {
    loop_program(bus, "WriteMain")
}

/// The file of a built-in program for the GUI subsystem whose code calls
/// USER32's function `main` and, if it returns nonzero, runs the message
/// loop, which ends the process with the exit code of WM_QUIT. A 0 from
/// `main` ends it with 0.
pub(super) fn loop_program(bus: &crate::bus::Bus, main: &str) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let kernel32 = [Imp::Name("ExitProcess")];
    let user32 = [
        Imp::Name("GetMessageA"),
        Imp::Name("TranslateMessage"),
        Imp::Name("DispatchMessageA"),
    ];
    let iat = b.imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)]);
    let (exit, get, translate, dispatch) = (iat[0][0], iat[1][0], iat[1][1], iat[1][2]);
    // The MSG the loop reads into.
    let data = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let msg = BASE + b.section_sized(".data", &[], 28, data);
    // Where `main` is in the USER32 image the process will have.
    let main = super::address_for_new(bus, main);
    let mut code = Vec::new();
    let mut op = |bytes: &[u8], value: Option<u32>| {
        code.extend_from_slice(bytes);
        if let Some(v) = value {
            code.extend_from_slice(&v.to_le_bytes());
        }
    };
    op(&[0xB8], Some(main)); // mov eax, main
    op(&[0xFF, 0xD0], None); // call eax
    op(&[0x85, 0xC0], None); // test eax, eax
    op(&[0x74, 45], None); // jz done
    // loop:
    op(&[0x6A, 0, 0x6A, 0, 0x6A, 0], None); // push 0, 0, 0
    op(&[0x68], Some(msg)); // push msg
    op(&[0xFF, 0x15], Some(get)); // call [GetMessageA]
    op(&[0x85, 0xC0], None); // test eax, eax
    op(&[0x7E, 24], None); // jle done
    op(&[0x68], Some(msg)); // push msg
    op(&[0xFF, 0x15], Some(translate)); // call [TranslateMessage]
    op(&[0x68], Some(msg)); // push msg
    op(&[0xFF, 0x15], Some(dispatch)); // call [DispatchMessageA]
    op(&[0xEB, (-45i8) as u8], None); // jmp loop
    // done:
    op(&[0xFF, 0x35], Some(msg + 8)); // push dword [msg.wParam]
    op(&[0xFF, 0x15], Some(exit)); // call [ExitProcess]
    let text = b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(text);
    b.build()
}

/// The file the command line `line` names after the program's name, its
/// quotes taken off, or None if it names none.
pub(super) fn file_named(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let rest = match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map_or("", |(_, rest)| rest),
        None => line.find([' ', '\t']).map_or("", |at| &line[at..]),
    };
    let mut name = rest.trim();
    // The switches of the registry's print commands.
    if let Some((switch, file)) = name.split_once([' ', '\t'])
        && (switch.eq_ignore_ascii_case("/p") || switch.eq_ignore_ascii_case("/pt"))
    {
        name = file.trim_start();
    }
    let name = name
        .strip_prefix('"')
        .map_or(name, |n| n.split_once('"').map_or(n, |(file, _)| file));
    (!name.is_empty()).then_some(name)
}

/// The file name without the directories, or the viewer's name for an
/// unsaved document, followed by the application name.
///
/// Windows 98 SE and 95 show the name as Explorer does: without its
/// extension if that is registered, whatever program's it is, and a name
/// in capitals as "Readme" (fixtures/probe-write-readme and
/// fixtures/probe-document-classes, whose registered extensions all name
/// a type; #4427 has the ones that name none). `registered` says whether
/// an extension, given without its dot, is.
fn title(name: Option<&str>, wordpad: bool, mut registered: impl FnMut(&str) -> bool) -> String {
    let (untitled, app) = match wordpad {
        true => ("Document", "WordPad"),
        false => ("Untitled", "Notepad"),
    };
    let file = name.map_or(untitled, |n| n.rsplit(['\\', '/', ':']).next().unwrap_or(n));
    let file = crate::win32::shell32::pretty(file);
    let shown = file
        .rsplit_once('.')
        .filter(|(stem, ext)| !stem.is_empty() && registered(ext))
        .map_or(file.as_str(), |(stem, _)| stem);
    format!("{shown} - {app}")
}

/// What the viewer shows of the file it is given.
enum Opened {
    Text(Vec<u8>),
    /// The file, by the name it was found with, is too large for Notepad.
    TooLarge(String),
}

/// Whether the text is too large for Notepad: the probe's answer where
/// it tried as many lines, a straight line between its results where it
/// didn't, and the last two results' line past them, where the probe has
/// nothing.
fn too_large(text: &[u8]) -> bool {
    if text.len() > LARGEST {
        return true;
    }
    let lines = text.windows(2).filter(|w| w == b"\r\n").count();
    let next = LINES_TAKE.partition_point(|&(l, _)| l <= lines);
    let next = next.min(LINES_TAKE.len() - 1);
    let ((l0, b0), (l1, b1)) = (LINES_TAKE[next - 1], LINES_TAKE[next]);
    let take = b0 + (lines - l0) * (b1 - b0) / (l1 - l0);
    text.len() + take > LARGEST
}

/// Read the file as plain text or decode the RTF header WordPad accepts
/// with any extension. Notepad tries ".TXT" when a name without an
/// extension isn't found. A file that can't be read gives empty text.
fn open_file(cpu: &mut Cpu, name: &str, wordpad: bool) -> Opened {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let mut name = name.to_string();
    let mut read = kernel32::read_path(cpu, &name);
    if read.is_err() && !wordpad && !file.contains('.') {
        name.push_str(".TXT");
        read = kernel32::read_path(cpu, &name);
    }
    let mut bytes = read.map_or_else(|_| Vec::new(), |(bytes, _, _)| bytes);
    if !wordpad && too_large(&bytes) {
        return Opened::TooLarge(name);
    }
    if wordpad && bytes.starts_with(b"{\\rtf") {
        bytes = crate::win32::riched32::rtf::read(&bytes, crate::win32::nls::ansi(cpu)).text;
    }
    if let Some(end) = bytes.iter().position(|&b| b == 0) {
        bytes.truncate(end);
    }
    Opened::Text(bytes)
}

/// How the window is shown first: as the STARTUPINFO its parent gave
/// says, or normally, as the C runtime gives WinMain its nCmdShow.
fn show_command(cpu: &mut Cpu) -> u32 {
    let startup = &crate::win32::process(cpu).startup;
    kernel32::startup_show(startup).map_or(SW_SHOWNORMAL, u32::from)
}

fn write_str(cpu: &mut Cpu, at: u32, s: &str, max: usize) {
    let mut b: Vec<u8> = crate::dosstr::to_bytes(s);
    b.truncate(max - 1);
    b.push(0);
    cpu.bus.guest_write_bytes(at, &b);
}

/// NotepadMain(): the window, with the text of the file the command line
/// names. TRUE once it is shown; FALSE if it couldn't be made.
pub fn main(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    open(cpu, false)
}

/// WriteMain(): NotepadMain's window as WRITE.EXE shows it, with the
/// text of the RTF document the command line names.
pub fn write_main(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    open(cpu, true)
}

fn open(cpu: &mut Cpu, wordpad: bool) -> Option<u32> {
    let line = match crate::win32::process(cpu).command_line {
        0 => String::new(),
        at => string_at(cpu, at)?,
    };
    let name = file_named(&line).map(str::to_string);
    let opened = match &name {
        Some(name) => open_file(cpu, name, wordpad),
        None => Opened::Text(Vec::new()),
    };
    let (text, command) = match opened {
        Opened::Text(text) => (text, None),
        Opened::TooLarge(name) => {
            let question = "Notepad can't open a file of this size. Open it in WordPad instead?";
            let write = format!(
                "{}\\WRITE.EXE \"{name}\"",
                crate::win32::loader::WINDOWS_DIR
            );
            (question.into(), Some(write))
        }
    };
    // The text, the title and the command line, each ended by a zero, in
    // one block that the task frees when it ends.
    let mut block = text;
    block.push(0);
    let title_offset = block.len() as u32;
    let shown = title(name.as_deref(), wordpad, |ext| {
        registry::key_exists(cpu, registry::HKEY_CLASSES_ROOT, &format!(".{ext}"))
    });
    block.extend(crate::dosstr::to_bytes(&shown));
    block.push(0);
    let command_offset = block.len() as u32;
    if let Some(command) = &command {
        block.extend(crate::dosstr::to_bytes(command));
        block.push(0);
    }
    let Some(at) = kernel32::alloc_pages(cpu, block.len() as u32) else {
        return Some(0);
    };
    cpu.bus.guest_write_bytes(at, &block);
    let show = show_command(cpu);
    let title = at + title_offset;
    let command = command.map_or(0, |_| at + command_offset);
    let vars = vec![K_OPEN, show, at, 0, 0, title, u32::from(wordpad), command];
    task::start(cpu, task::NOTEPAD, vars, SCRATCH)
}

/// The edit control of Notepad's window `hwnd`, which its first four
/// extra bytes keep, or 0.
fn edit_of(cpu: &mut Cpu, hwnd: u32) -> u32 {
    user(cpu)
        .window(hwnd)
        .and_then(|w| w.extra.get(..4))
        .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

/// NotepadWndProc(hwnd, message, wParam, lParam): Notepad's window.
pub fn wnd_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, _, lp] = args else {
        return Some(0);
    };
    let edit = edit_of(cpu, hwnd);
    match msg {
        WM_SIZE if edit != 0 => {
            let vars = vec![K_SIZE, edit, lp & 0xFFFF, lp >> 16];
            task::start(cpu, task::NOTEPAD, vars, 0)
        }
        WM_SETFOCUS if edit != 0 => task::start(cpu, task::NOTEPAD, vec![K_FOCUS, edit], 0),
        WM_DESTROY => super::message::post_quit_message(cpu, &[0]),
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// Notepad's task.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        K_OPEN => open_step(cpu, t, value),
        K_SIZE => match t.step {
            0 => {
                let args = [t.var(1), 0, 0, t.var(2), t.var(3), 1];
                Next::call(address_of(cpu, "MoveWindow"), &args, 1)
            }
            _ => Next::Done(0),
        },
        K_FOCUS => match t.step {
            0 => Next::call(address_of(cpu, "SetFocus"), &[t.var(1)], 1),
            _ => Next::Done(0),
        },
        _ => Next::Done(0),
    }
}

/// Open the viewer's window: register the class, make the window and the
/// edit control, give it the text and the font, show the window. For a
/// file that is too large, ask instead, over the window, which isn't
/// shown, and end with 0, which ends Notepad.
fn open_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let instance = BASE;
    let create = address_of(cpu, "CreateWindowExA");
    let s = t.scratch;
    let wordpad = t.var(V_WORDPAD) != 0;
    match t.step {
        0 => {
            let class_name = if wordpad { WORDPAD_CLASS } else { CLASS };
            write_str(cpu, s + S_CLASS, class_name, 16);
            write_str(cpu, s + S_EDIT_CLASS, "Edit", 16);
            let class = [
                CS_HREDRAW | CS_VREDRAW,
                address_of(cpu, "NotepadWndProc"),
                0,
                4,
                instance,
                0,
                0,
                COLOR_WINDOW + 1,
                0,
                s + S_CLASS,
            ];
            for (i, w) in class.iter().enumerate() {
                cpu.bus.guest_write_32(s + 4 * i as u32, *w);
            }
            Next::call(address_of(cpu, "RegisterClassA"), &[s], 1)
        }
        1 => {
            let d = CW_USEDEFAULT;
            let args = [
                0,
                s + S_CLASS,
                t.var(V_TITLE),
                WS_OVERLAPPEDWINDOW,
                d,
                0,
                d,
                0,
                0,
                0,
                instance,
                0,
            ];
            Next::call(create, &args, 2)
        }
        2 => {
            if value == 0 {
                return done(cpu, t, 0);
            }
            t.set(V_FRAME, value);
            let (w, h) = user(cpu)
                .window(value)
                .map_or((0, 0), |w| (w.client.width(), w.client.height()));
            let mut style =
                WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL;
            if !wordpad {
                style |= WS_HSCROLL | ES_AUTOHSCROLL;
            }
            let args = [
                WS_EX_CLIENTEDGE,
                s + S_EDIT_CLASS,
                0,
                style,
                0,
                0,
                w.max(0) as u32,
                h.max(0) as u32,
                value,
                ID_EDIT,
                instance,
                0,
            ];
            Next::call(create, &args, 3)
        }
        3 => {
            if value == 0 {
                return done(cpu, t, 0);
            }
            t.set(V_EDIT, value);
            if let Some(w) = user(cpu).window_mut(t.var(V_FRAME))
                && let Some(extra) = w.extra.get_mut(..4)
            {
                extra.copy_from_slice(&value.to_le_bytes());
            }
            if t.var(V_COMMAND) != 0 {
                // The edit class' name isn't needed any more.
                write_str(cpu, s + S_EDIT_CLASS, "Error", 16);
                let style = MB_YESNO | MB_ICONQUESTION;
                let args = [t.var(V_FRAME), t.var(V_TEXT), s + S_EDIT_CLASS, style];
                return Next::call(address_of(cpu, "MessageBoxA"), &args, 8);
            }
            let font = if wordpad {
                gdi32::SYSTEM_FONT
            } else {
                gdi32::SYSTEM_FIXED_FONT
            };
            let font = gdi32::get_stock_object(cpu, &[font]).unwrap_or(0);
            let args = [value, WM_SETFONT, font, 0];
            Next::call(address_of(cpu, "SendMessageA"), &args, 4)
        }
        4 => {
            let args = [t.var(V_EDIT), t.var(V_TEXT)];
            Next::call(address_of(cpu, "SetWindowTextA"), &args, 5)
        }
        5 => {
            let args = [t.var(V_FRAME), t.var(V_SHOW)];
            Next::call(address_of(cpu, "ShowWindow"), &args, 6)
        }
        6 => Next::call(address_of(cpu, "SetFocus"), &[t.var(V_EDIT)], 7),
        8 if value == IDYES => {
            let args = [t.var(V_COMMAND), SW_SHOWNORMAL];
            Next::call(kernel32::address_of(cpu, "WinExec"), &args, 9)
        }
        8 | 9 => done(cpu, t, 0),
        _ => done(cpu, t, 1),
    }
}

/// The open task ends with `result`, the block of its texts given back.
fn done(cpu: &mut Cpu, t: &mut Task, result: u32) -> Next {
    let text = std::mem::take(&mut t.vars[V_TEXT]);
    if text != 0 {
        kernel32::free_pages(cpu, text);
    }
    Next::Done(result)
}

#[cfg(test)]
mod tests {
    use super::{file_named, title};

    #[test]
    fn the_file_is_what_follows_the_program() {
        let line = r"C:\WINDOWS\notepad.exe C:\WarGames\readme.txt";
        assert_eq!(file_named(line), Some(r"C:\WarGames\readme.txt"));
        let quoted = r#""C:\WINDOWS\NOTEPAD.EXE" "C:\Program Files\A\read me.txt" "#;
        assert_eq!(file_named(quoted), Some(r"C:\Program Files\A\read me.txt"));
        assert_eq!(file_named("notepad"), None);
        assert_eq!(file_named("notepad   "), None);
        // The registry's print commands.
        assert_eq!(file_named(r"NOTEPAD.EXE /p C:\A.TXT"), Some(r"C:\A.TXT"));
        let print_to = r#"WORDPAD.EXE /pt "C:\A B.RTF" "" "" "" "#;
        assert_eq!(file_named(print_to), Some(r"C:\A B.RTF"));
    }

    #[test]
    fn the_title_has_the_file_name_alone() {
        let registered = ["txt", "ini", "reg", "wri", "doc", "rtf"];
        let show = |name: Option<&str>, wordpad| {
            title(name, wordpad, |ext| {
                registered.iter().any(|e| ext.eq_ignore_ascii_case(e))
            })
        };
        let notepad = |name| show(Some(name), false);
        assert_eq!(notepad(r"C:\WarGames\readme.txt"), "readme - Notepad");
        assert_eq!(notepad(r"C:\A\SETUP.INI"), "Setup - Notepad");
        assert_eq!(notepad(r"C:\PRB\note.reg"), "note - Notepad");
        assert_eq!(notepad(r"C:\A\run.log"), "run.log - Notepad");
        assert_eq!(show(None, false), "Untitled - Notepad");
        let wordpad = |name| show(Some(name), true);
        assert_eq!(wordpad(r"C:\A\Read Me.wri"), "Read Me - WordPad");
        assert_eq!(wordpad(r"C:\PRB\writ.txt"), "writ - WordPad");
        assert_eq!(wordpad(r"C:\PRB\README.RTF"), "Readme - WordPad");
        assert_eq!(wordpad(r"C:\PRB\writ.log"), "writ.log - WordPad");
        assert_eq!(show(None, true), "Document - WordPad");
    }
}
