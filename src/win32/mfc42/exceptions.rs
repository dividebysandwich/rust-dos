//! CException, CFileException and CArchiveException: their fields and
//! virtual methods, their messages, and the message boxes that report
//! them. See fixtures/probe-mfc42-exceptions for the Windows 98 SE
//! observations.

use super::super::task::{self, Next, Task};
use super::super::user32;
use super::super::user32::window as win;
use super::disk::kernel;
use super::{
    APP_NAME, Cpu, MODULE_NAME, WS_CHILD, address, get, hwnd, index, member, put, resource_text,
    state, string_bytes, stubs, thread,
};

pub(super) const REPORT: u32 = 72;
pub(super) const BOX: u32 = 73;

const TABLES: usize = 36;
const SLOTS: u32 = 7;
const MESSAGE_SLOT: u32 = 5;
const BOX_SLOT: u32 = 37;

/// The room ReportError gives the exception's own message. A string
/// resource shows whole.
const MESSAGE_ROOM: u32 = 512;

/// The help contexts of a file's and an archive's causes, which are also
/// the IDs of their messages.
const FILE_HELP: u32 = 0xF1A0;
const ARCHIVE_HELP: u32 = 0xF1B0;

const MB_ICONMASK: u32 = 0xF0;
const MB_ICONEXCLAMATION: u32 = 0x30;
const WS_DISABLED: u32 = 0x0800_0000;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Base,
    File,
    Archive,
}

/// The class's virtual methods: its runtime class, destructor, Serialize,
/// AssertValid, Dump, GetErrorMessage and ReportError.
pub(super) fn table(cpu: &mut Cpu, kind: Kind) -> u32 {
    let at = stubs::var_address(index(), TABLES) + kind as u32 * SLOTS * 4;
    let (class, message) = match kind {
        Kind::Base => ("ExceptionClass", "CException_GetErrorMessage"),
        Kind::File => ("FileExceptionClass", "CFileException_GetErrorMessage"),
        Kind::Archive => ("ArchiveExceptionClass", "CArchiveException_GetErrorMessage"),
    };
    let names = [
        class,
        "DeleteFileException",
        "ObjectSerialize",
        "ObjectAssertValid",
        "ObjectSerialize",
        message,
        "CException_ReportError",
    ];
    for (slot, name) in names.into_iter().enumerate() {
        let method = address(cpu, name);
        put(cpu, at + slot as u32 * 4, method);
    }
    at
}

/// Whether the object's table is one of `table`'s, and which.
pub(super) fn kind(cpu: &mut Cpu, obj: u32) -> Option<Kind> {
    let first = stubs::var_address(index(), TABLES);
    match get(cpu, obj).wrapping_sub(first) / (SLOTS * 4) {
        0 => Some(Kind::Base),
        1 => Some(Kind::File),
        2 => Some(Kind::Archive),
        _ => None,
    }
}

// The program owns an exception that it makes, so Delete frees it. The
// next field stays as it was.
pub(super) fn construct(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = table(cpu, Kind::Base);
    put(cpu, obj, table);
    put(cpu, obj.wrapping_add(4), 1);
    Some(obj)
}

/// CFileException's cause for a Windows error: the first error of each
/// run and the cause of all up to the next run.
#[rustfmt::skip]
const CAUSES: &[(u32, u8)] = &[
    (0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 2), (7, 1), (11, 6), (12, 5), (13, 1),
    (15, 3), (16, 7), (17, 3), (18, 2), (19, 5), (20, 10), (24, 9), (26, 6), (27, 9), (28, 1),
    (29, 5), (30, 9), (31, 1), (32, 11), (33, 12), (34, 3), (35, 1), (36, 4), (37, 1), (38, 14),
    (39, 13), (40, 1), (52, 3), (54, 5), (55, 3), (56, 1), (57, 10), (58, 5), (59, 10), (60, 6),
    (61, 1), (62, 8), (63, 1), (64, 5), (66, 6), (67, 3), (68, 4), (69, 1), (70, 3), (71, 5),
    (72, 1), (80, 5), (81, 1), (82, 5), (83, 1), (85, 3), (86, 5), (87, 1), (88, 10), (89, 1),
    (107, 2), (108, 12), (109, 1), (111, 3), (112, 13), (113, 4), (114, 6), (115, 1), (117, 10),
    (118, 1), (123, 3), (126, 1), (131, 9), (133, 1), (144, 3), (145, 7), (146, 1), (154, 3),
    (155, 1), (161, 3), (162, 1), (167, 12), (168, 1), (170, 5), (171, 1), (182, 6), (183, 5),
    (184, 1), (191, 6), (192, 1), (193, 6), (194, 1), (206, 3), (207, 1), (208, 3), (209, 1),
    (267, 3), (268, 1), (995, 10), (998, 1), (999, 5), (1000, 1),
];

pub(super) fn cause(error: u32) -> u32 {
    let n = CAUSES.partition_point(|&(first, _)| first <= error);
    u32::from(CAUSES[n - 1].1)
}

pub(super) fn os_error_to_exception(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(cause(args[0]))
}

// The texts are ours. `%1` is the file's name.
fn message(id: u32) -> &'static str {
    match id {
        0xF1A0 => "No file error happened.",
        0xF1A1 => "Something went wrong with the file %1.",
        0xF1A2 => "The file %1 doesn't exist.",
        0xF1A3 => "The path of %1 isn't valid.",
        0xF1A4 => "%1 can't be opened: too many files are open.",
        0xF1A5 => "The file %1 can't be used: access was refused.",
        0xF1A6 => "The file %1 was used through a bad handle.",
        0xF1A7 => "%1 can't be removed: it is the current folder.",
        0xF1A8 => "%1 can't be made: the folder is full.",
        0xF1A9 => "The position asked for in %1 can't be reached.",
        0xF1AA => "The device failed while %1 was used.",
        0xF1AB => "The file %1 is in use by another program.",
        0xF1AC => "A part of the file %1 is locked.",
        0xF1AD => "The disk has no room left for %1.",
        0xF1AE => "The file %1 ended too early.",
        0xF1B0 => "No archive error happened.",
        0xF1B1 => "Something went wrong with the archive %1.",
        0xF1B2 => "The archive %1 is open for reading and can't be written.",
        0xF1B3 => "The archive %1 ended too early.",
        0xF1B4 => "The archive %1 is open for writing and can't be read.",
        0xF1B5 => "The archive %1 holds a bad index.",
        0xF1B6 => "The archive %1 holds an object of another class.",
        0xF1B7 => "The archive %1 was made by another version.",
        _ => "",
    }
}

// The base class has no message: it empties the buffer and the context.
pub(super) fn no_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[2] != 0 {
        put(cpu, args[2], 0);
    }
    if args[1] != 0 {
        cpu.bus.guest_write_8(args[0], 0);
    }
    Some(0)
}

// GetErrorMessage(buffer, room, help context). The message is cut to
// the room, and its result is TRUE even without room or a message.
fn give_message(cpu: &mut Cpu, args: &[u32], id: u32, name: u32) -> Option<u32> {
    if args[2] != 0 {
        put(cpu, args[2], id);
    }
    let name = string_bytes(cpu, name)?;
    let name = if name.is_empty() {
        b"(a file without a name)".to_vec()
    } else {
        name
    };
    let mut text = Vec::new();
    for (i, part) in message(id).split("%1").enumerate() {
        if i != 0 {
            text.extend_from_slice(&name);
        }
        text.extend_from_slice(part.as_bytes());
    }
    if args[1] != 0 {
        text.truncate(args[1] as usize - 1);
        text.push(0);
        cpu.bus.guest_write_bytes(args[0], &text);
    }
    Some(1)
}

pub(super) fn file_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let cause = get(cpu, obj.wrapping_add(8));
    give_message(
        cpu,
        args,
        FILE_HELP.wrapping_add(cause),
        obj.wrapping_add(16),
    )
}

pub(super) fn archive_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let cause = get(cpu, obj.wrapping_add(8));
    give_message(
        cpu,
        args,
        ARCHIVE_HELP.wrapping_add(cause),
        obj.wrapping_add(12),
    )
}

// ReportError(type, string ID). Without a message of its own, the
// exception reports the string, or a general text for ID 0.
pub(super) fn report(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![REPORT, cpu.ecx(), args[0], args[1]];
    // Only for its size: GetErrorMessage runs first and may ask for the
    // last error, which the search for a string clears. A call that waits
    // for a page starts again, so it puts the error back too.
    let error = super::super::last_error(cpu);
    let general = general_text(cpu, args[1]);
    super::super::set_last_error(cpu, error);
    let mut general = general?;
    general.push(0);
    let room = MESSAGE_ROOM + 4 + general.len() as u32;
    task::start(cpu, task::MFC42, vars, room)
}

pub(super) fn report_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (text, help) = (t.scratch, t.scratch + MESSAGE_ROOM);
    match t.step {
        0 => {
            put(cpu, help, 0);
            member(cpu, t.var(1), MESSAGE_SLOT, &[text, MESSAGE_ROOM, help], 1)
        }
        1 => {
            let context = get(cpu, help);
            let mut shown = text;
            if value == 0 {
                let Some(mut bytes) = general_text(cpu, t.var(3)) else {
                    return Next::Stop;
                };
                bytes.push(0);
                shown = help + 4;
                cpu.bus.guest_write_bytes(shown, &bytes);
            }
            app_box(cpu, &[shown, t.var(2), context], 2)
        }
        _ => Next::Done(value),
    }
}

pub(super) fn general_text(cpu: &mut Cpu, id: u32) -> Option<Vec<u8>> {
    if id == 0 {
        return Some(b"There is no description of this error.".to_vec());
    }
    let text = resource_text(cpu, id)?;
    // On Windows MFC42's own resources have these.
    let own: &[u8] = match id {
        thread::HELP_FAILURE => b"The help viewer didn't start.",
        thread::INTERNAL_FAILURE => b"The program ran into an internal error.",
        thread::COMMAND_FAILURE => b"The command didn't succeed.",
        _ => b"",
    };
    Some(if text.is_empty() { own.to_vec() } else { text })
}

// The program's CWinApp can answer in place of the message box.
pub(super) fn app_box(cpu: &mut Cpu, args: &[u32], step: u16) -> Next {
    let app = get(cpu, state() + 4);
    let own = if app == 0 {
        0
    } else {
        let table = get(cpu, app);
        get(cpu, table.wrapping_add(BOX_SLOT * 4))
    };
    let target = if own == 0 {
        address(cpu, "CWinApp_DoMessageBox")
    } else {
        own
    };
    cpu.set_ecx(app);
    Next::call(target, args, step)
}

// AfxMessageBox(text, type, help context).
pub(super) fn message_box(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![BOX, 0, args[0], args[1], args[2]];
    task::start(cpu, task::MFC42, vars, 0)
}

// CWinApp::DoMessageBox(text, type, help context).
pub(super) fn do_message_box(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![BOX, 1, args[0], args[1], args[2], cpu.ecx(), 0, 0, 0];
    task::start(cpu, task::MFC42, vars, 260)
}

/// CWnd::MessageBox(text, title, type): the window's own box, titled with
/// the application's name if the title is NULL
/// (fixtures/probe-mfc42-string-list).
pub(super) fn window_message_box(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let title = match args[1] {
        0 => get(cpu, state() + MODULE_NAME),
        title => title,
    };
    let vars = vec![BOX, 2, window, args[0], title, args[2]];
    task::start(cpu, task::MFC42, vars, 0)
}

// The last active popup of the main window owns the box, or without a
// main window that of the active window (fixtures/probe-mfc42-exceptions).
// A main window that has an owner owns the box itself, as USER32 keeps
// the popup at the root owner only. A main CWnd without a window leaves
// the box without an owner. The window at the top of the chain of parents
// and owners is disabled while the box is up, if it was enabled and isn't
// the owner itself, which MessageBox disables
// (fixtures/probe-mfc42-file-table).
pub(super) fn box_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.var(1) == 0 {
        return match t.step {
            0 => app_box(cpu, &t.vars[2..5], 1),
            _ => Next::Done(value),
        };
    }
    if t.var(1) == 2 {
        return match t.step {
            0 => {
                let show = user32::address_of(cpu, "MessageBoxA");
                Next::call(show, &t.vars[2..6], 1)
            }
            _ => {
                super::super::set_last_error(cpu, 0);
                Next::Done(value)
            }
        };
    }
    match t.step {
        0 => {
            let app = t.var(5);
            let main = if app == 0 {
                0
            } else {
                get(cpu, app.wrapping_add(32))
            };
            let mut window = if main == 0 {
                user32::input::get_active_window(cpu, &[]).unwrap_or(0)
            } else {
                hwnd(cpu, main)
            };
            while let Some(w) = user32::user(cpu).window(window)
                && w.style & WS_CHILD != 0
                && w.parent != 0
            {
                window = w.parent;
            }
            let mut top = window;
            while let Some(parent) = win::get_parent(cpu, &[top]).filter(|&p| p != 0) {
                top = parent;
            }
            let owner = win::get_last_active_popup(cpu, &[window]).unwrap_or(0);
            t.set(6, owner);
            let enabled = user32::user(cpu)
                .window(top)
                .is_some_and(|w| w.style & WS_DISABLED == 0);
            if enabled && top != owner {
                t.set(7, top);
                return Next::call(user32::address_of(cpu, "EnableWindow"), &[top, 0], 1);
            }
            show_box(cpu, t)
        }
        1 => show_box(cpu, t),
        2 if t.var(7) != 0 => {
            t.set(8, value);
            Next::call(user32::address_of(cpu, "EnableWindow"), &[t.var(7), 1], 3)
        }
        2 => Next::Done(value),
        _ => Next::Done(t.var(8)),
    }
}

// The caption is the application's name, or the program's path without an
// application. One that has no name yet, before AfxWinMain gives it one,
// passes none on, and MessageBox titles the box itself. A type without an
// icon gets the exclamation mark, except for Abort, Retry, Ignore and for
// Retry, Cancel.
fn show_box(cpu: &mut Cpu, t: &mut Task) -> Next {
    let app = t.var(5);
    let caption = if app == 0 {
        if kernel(cpu, "GetModuleFileNameA", &[0, t.scratch, 260]).is_none() {
            return Next::Stop;
        }
        t.scratch
    } else {
        get(cpu, app.wrapping_add(APP_NAME))
    };
    let mut kind = t.var(3);
    if kind & MB_ICONMASK == 0 && matches!(kind & 0xF, 0 | 1 | 3 | 4) {
        kind |= MB_ICONEXCLAMATION;
    }
    let args = [t.var(6), t.var(2), caption, kind];
    Next::call(user32::address_of(cpu, "MessageBoxA"), &args, 2)
}
