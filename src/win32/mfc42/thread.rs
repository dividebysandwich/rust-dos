//! CWinThread's and CWinApp's virtual methods: idle messages, the message
//! filter, the main window, the wait cursor, help, and the parts for
//! documents, which have no document manager here. See
//! fixtures/probe-mfc42-application for the Windows 98 SE observations.

use super::super::user32::message::{WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_MOUSEMOVE, WM_PAINT};
use super::super::{set_last_error, task, user32};
use super::exceptions::general_text;
use super::{
    Cpu, IN_DLL, Next, Task, WINDOWS, address, created_node, from_handle, get, hwnd, member,
    messages, put, state,
};

const WM_CANCELMODE: u32 = 0x1F;
const WM_NCMOUSEMOVE: u32 = 0xA0;
const WM_KEYLAST: u32 = 0x108;
/// The blink of the caret, which is a timer's message.
const WM_SYSTIMER: u32 = 0x118;
/// The strings that report a handler's exception and help that failed.
pub(super) const INTERNAL_FAILURE: u32 = 0xF108;
pub(super) const COMMAND_FAILURE: u32 = 0xF109;
pub(super) const HELP_FAILURE: u32 = 0xF107;

/// The thread object's fields.
const MAIN_WINDOW: u32 = 32;
const ACTIVE_WINDOW: u32 = 36;
const AUTO_DELETE: u32 = 40;
/// m_msgCur.message. The constructor leaves m_msgCur.wParam alone.
const CURRENT_MESSAGE: u32 = 56;
const LAST_CURSOR: u32 = 96;
const LAST_MESSAGE: u32 = 104;
/// The application's.
pub(super) const REGISTRY_KEY: u32 = 128;
pub(super) const PROGRAM_NAME: u32 = 140;
pub(super) const HELP_FILE: u32 = 144;
pub(super) const PROFILE_NAME: u32 = 148;
const WAIT_COUNT: u32 = 164;
const WAIT_RESTORE: u32 = 168;
const SAFETY_POOL: u32 = 188;

/// The virtual methods, by slot.
pub(super) const THREAD_SLOTS: [(u32, &str); 11] = [
    (IS_IDLE_MESSAGE, "CWinThread_IsIdleMessage"),
    (29, "CWinApp_ProcessWndProcException"),
    (MESSAGE_FILTER, "CWinThread_ProcessMessageFilter"),
    (GET_MAIN_WND, "CWinThread_GetMainWnd"),
    (32, "CWinThread_Delete"),
    (33, "CWinApp_OpenDocumentFile"),
    (34, "CWinApp_AddToRecentFileList"),
    (36, "CWinApp_SaveAllModified"),
    (38, "CWinApp_DoWaitCursor"),
    (39, "CWinApp_OnDDECommand"),
    (40, "CWinApp_WinHelp"),
];
const DESTRUCTOR: u32 = 1;
const REPORT_ERROR: u32 = 6;
const PRE_TRANSLATE: u32 = 24;
pub(super) const IS_IDLE_MESSAGE: u32 = 27;
const MESSAGE_FILTER: u32 = 30;
const GET_MAIN_WND: u32 = 31;
const WAIT_CURSOR: u32 = 38;

const FILTER: u32 = 110;
const HELP: u32 = 111;
const WINDOW_EXCEPTION: u32 = 112;
const FORWARD: u32 = 113;
const APP_HELP: u32 = 114;
pub(super) const KINDS: std::ops::RangeInclusive<u32> = 110..=114;

fn start(cpu: &mut Cpu, vars: Vec<u32>) -> Option<u32> {
    task::start(cpu, task::MFC42, vars, 0)
}

/// Call the object's virtual method, whose result is the caller's.
fn forward(cpu: &mut Cpu, obj: u32, slot: u32, arg: u32) -> Option<u32> {
    start(cpu, vec![FORWARD, obj, slot, arg])
}

/// The fields of a new CWinApp that the methods here use.
pub(super) fn construct(cpu: &mut Cpu, app: u32) {
    let (x, y) = user32::user(cpu).input.cursor;
    for (offset, value) in [
        (ACTIVE_WINDOW, 0),
        (AUTO_DELETE, 1),
        (CURRENT_MESSAGE, 0),
        (LAST_CURSOR, x as u32),
        (LAST_CURSOR + 4, y as u32),
        (LAST_MESSAGE, 0),
        (REGISTRY_KEY, 0),
        (PROGRAM_NAME, 0),
        (HELP_FILE, 0),
        (PROFILE_NAME, 0),
        (WAIT_COUNT, 0),
        (WAIT_RESTORE, 0),
        (SAFETY_POOL, 0x200),
    ] {
        put(cpu, app.wrapping_add(offset), value);
    }
}

/// Whether OnIdle runs again after the message. A mouse move counts only
/// if the cursor went somewhere.
pub(super) fn is_idle_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let msg = args[0];
    let thread = cpu.ecx();
    let message = get(cpu, msg.wrapping_add(4));
    if !matches!(message, WM_MOUSEMOVE | WM_NCMOUSEMOVE) {
        return Some(u32::from(!matches!(message, WM_PAINT | WM_SYSTIMER)));
    }
    let now = [
        get(cpu, msg.wrapping_add(20)),
        get(cpu, msg.wrapping_add(24)),
        message,
    ];
    let mut moved = false;
    for (i, value) in now.into_iter().enumerate() {
        let at = thread.wrapping_add(LAST_CURSOR + i as u32 * 4);
        moved |= get(cpu, at) != value;
        put(cpu, at, value);
    }
    Some(u32::from(moved))
}

/// Set the hook that gives the messages that IsDialogMessage and
/// CallMsgFilter see to ProcessMessageFilter. A DLL leaves that to its
/// program: from MFC's source, no probe has it set.
pub(super) fn watch_messages(cpu: &mut Cpu) {
    if get(cpu, state() + IN_DLL) & 0xff != 0 {
        return;
    }
    let handler = address(cpu, "MessageFilterHook");
    let tid = user32::current_tid(cpu);
    let kind = user32::hook::WH_MSGFILTER as u32;
    user32::hook::set_windows_hook_ex(cpu, &[kind, handler, 0, tid]);
}

/// The hook procedure: (code, wParam, message).
pub(super) fn filter_hook(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let thread = messages::thread_object(cpu);
    if (args[0] as i32) < 0 || thread == 0 {
        return Some(0);
    }
    let table = get(cpu, thread);
    if table == 0 || get(cpu, table.wrapping_add(MESSAGE_FILTER * 4)) == 0 {
        return Some(0);
    }
    start(cpu, vec![FORWARD, thread, MESSAGE_FILTER, args[0], args[2]])
}

pub(super) fn process_message_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(0);
    }
    start(cpu, vec![FILTER, cpu.ecx(), args[0], args[1]])
}

/// The active window of an in-place object, else the main window, else
/// the thread's active one.
pub(super) fn main_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let thread = cpu.ecx();
    for offset in [ACTIVE_WINDOW, MAIN_WINDOW] {
        let window = get(cpu, thread.wrapping_add(offset));
        if window != 0 {
            return Some(window);
        }
    }
    let active = user32::input::get_active_window(cpu, &[])?;
    from_handle(cpu, active, WINDOWS)
}

pub(super) fn delete(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let thread = cpu.ecx();
    if get(cpu, thread.wrapping_add(AUTO_DELETE)) == 0 {
        return Some(0);
    }
    forward(cpu, thread, DESTRUCTOR, 1)
}

/// CCmdTarget::BeginWaitCursor and EndWaitCursor, for any object.
pub(super) fn begin_wait(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let app = get(cpu, state() + 4);
    forward(cpu, app, WAIT_CURSOR, 1)
}

pub(super) fn end_wait(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let app = get(cpu, state() + 4);
    forward(cpu, app, WAIT_CURSOR, u32::MAX)
}

/// CWinApp::DoWaitCursor: 1 begins one, -1 ends it, and 0 shows it again
/// while there is one.
pub(super) fn do_wait_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const IDC_WAIT: u32 = 32514;
    let app = cpu.ecx();
    let at = app.wrapping_add(WAIT_COUNT);
    let restore = app.wrapping_add(WAIT_RESTORE);
    let count = get(cpu, at).wrapping_add(args[0]) as i32;
    put(cpu, at, count.max(0) as u32);
    if count > 0 {
        let wait = user32::resource::load_cursor(cpu, &[0, IDC_WAIT])?;
        let old = user32::input::set_cursor(cpu, &[wait])?;
        if count == 1 && args[0] as i32 > 0 {
            put(cpu, restore, old);
        }
    } else {
        let old = get(cpu, restore);
        user32::input::set_cursor(cpu, &[old])?;
    }
    Some(0)
}

/// CWnd::WinHelpA(data, command).
pub(super) fn window_help(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    help(cpu, obj, args)
}

/// CWinApp::WinHelpA(data, command), for the window that the thread's
/// GetMainWnd gives.
pub(super) fn app_help(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut thread = messages::thread_object(cpu);
    if thread != 0 && get(cpu, thread) == 0 {
        // AfxBeginThread's object has no methods.
        thread = get(cpu, state() + 4);
    }
    let vars = vec![APP_HELP, thread, args[0], args[1]];
    task::start(cpu, task::MFC42, vars, ERROR_TEXT)
}

/// The windows with an object below `window`, and `window` itself first.
fn with_descendants(cpu: &mut Cpu, window: u32) -> Vec<u32> {
    let mut all = user32::window::pre_order(user32::user(cpu), window);
    all.retain(|&w| w == window || created_node(cpu, w).is_some());
    all
}

/// The window that no other owns or holds.
fn top_level(cpu: &mut Cpu, mut window: u32) -> u32 {
    for _ in 0..256 {
        match user32::window::get_parent(cpu, &[window]) {
            Some(parent) if parent != 0 && parent != user32::DESKTOP => window = parent,
            _ => break,
        }
    }
    window
}

/// Room in a HELP task for the message of a failure.
const ERROR_TEXT: u32 = 260;

fn help(cpu: &mut Cpu, obj: u32, args: &[u32]) -> Option<u32> {
    let vars = help_vars(cpu, obj, args);
    task::start(cpu, task::MFC42, vars, ERROR_TEXT)
}

fn help_vars(cpu: &mut Cpu, obj: u32, args: &[u32]) -> Vec<u32> {
    let window = hwnd(cpu, obj);
    let top = top_level(cpu, window);
    let mut vars = vec![HELP, obj, args[0], args[1], top];
    vars.extend(with_descendants(cpu, window));
    vars.extend(with_descendants(cpu, top));
    vars
}

/// CWinApp::ProcessWndProcException(exception, msg): what the window's
/// procedure returns after a handler's exception.
pub(super) fn window_exception(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = get(cpu, args[1]);
    match get(cpu, args[1].wrapping_add(4)) {
        WM_CREATE => return Some(u32::MAX),
        WM_PAINT => {
            // Or the paint messages would never end.
            user32::paint::validate_rect(cpu, &[window, 0])?;
            return Some(0);
        }
        _ => {}
    }
    start(cpu, vec![WINDOW_EXCEPTION, args[0], args[1]])
}

/// ON_UPDATE_COMMAND_UI of the recent files: there are none.
pub(super) fn update_recent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    forward(cpu, args[0], 0, 0)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    const MSGF_DIALOGBOX: u32 = 0;
    const MSGF_MENU: u32 = 2;
    // The first window of a HELP task.
    const TARGETS: usize = 5;
    let obj = t.var(1);
    match (t.var(0), t.step) {
        (FORWARD, 0) => member(cpu, obj, t.var(2), &t.vars[3..], 1),
        // The active window is that of an object edited in place. It gets
        // a dialog's keys first, unless it is disabled.
        (FILTER, 0) => {
            let (code, msg) = (t.var(2), t.var(3));
            if !matches!(code, MSGF_DIALOGBOX | MSGF_MENU) {
                return Next::Done(0);
            }
            set_last_error(cpu, 0);
            let active = get(cpu, obj.wrapping_add(ACTIVE_WINDOW));
            let key = (WM_KEYDOWN..=WM_KEYLAST).contains(&get(cpu, msg.wrapping_add(4)));
            if code != MSGF_DIALOGBOX || active == 0 || !key {
                return Next::Done(0);
            }
            let window = hwnd(cpu, active);
            if user32::window::is_window_enabled(cpu, &[window]).unwrap_or(0) == 0 {
                return Next::Done(0);
            }
            member(cpu, obj, PRE_TRANSLATE, &[msg], 1)
        }
        (FILTER, _) => Next::Done(u32::from(value != 0)),
        (APP_HELP, 0) => member(cpu, obj, GET_MAIN_WND, &[], 1),
        (APP_HELP, _) if value == 0 => Next::Done(0),
        (APP_HELP, _) => {
            t.vars = help_vars(cpu, value, &t.vars[2..4]);
            let app = get(cpu, state() + 4);
            member(cpu, app, WAIT_CURSOR, &[1], TARGETS as u16)
        }
        (HELP, 0) => {
            let app = get(cpu, state() + 4);
            member(cpu, app, WAIT_CURSOR, &[1], TARGETS as u16)
        }
        (HELP, step) if (step as usize) < t.vars.len() => {
            let send = user32::address_of(cpu, "SendMessageA");
            let window = t.var(step as usize);
            Next::call(send, &[window, WM_CANCELMODE, 0, 0], step + 1)
        }
        (HELP, step) => {
            // The capture, the viewer, a failure's message, the cursor.
            let app = get(cpu, state() + 4);
            match step as usize - t.vars.len() {
                0 => {
                    let capture = user32::input::get_capture(cpu, &[]).unwrap_or(0);
                    if capture == 0 {
                        return viewer(cpu, t, app, step + 2);
                    }
                    let send = user32::address_of(cpu, "SendMessageA");
                    Next::call(send, &[capture, WM_CANCELMODE, 0, 0], step + 1)
                }
                1 => viewer(cpu, t, app, step + 1),
                2 if value == 0 => {
                    let mut text = general_text(cpu, HELP_FAILURE).unwrap_or_default();
                    text.truncate(259);
                    text.push(0);
                    cpu.bus.guest_write_bytes(t.scratch, &text);
                    let report = address(cpu, "AfxMessageBox");
                    Next::call(report, &[t.scratch, 0, 0], step + 1)
                }
                2 | 3 => member(cpu, app, WAIT_CURSOR, &[u32::MAX], step + 4),
                _ => Next::Done(0),
            }
        }
        (WINDOW_EXCEPTION, 0) => {
            const MB_ICONSTOP: u32 = 0x10;
            let msg = t.var(2);
            let command = get(cpu, msg.wrapping_add(4)) == WM_COMMAND;
            t.set(3, u32::from(command));
            // Only a menu's command has no window.
            let id = if command && get(cpu, msg.wrapping_add(12)) == 0 {
                COMMAND_FAILURE
            } else {
                INTERNAL_FAILURE
            };
            member(cpu, obj, REPORT_ERROR, &[MB_ICONSTOP, id], 1)
        }
        (WINDOW_EXCEPTION, _) => Next::Done(t.var(3)),
        _ => Next::Done(value),
    }
}

fn viewer(cpu: &mut Cpu, t: &Task, app: u32, step: u16) -> Next {
    let file = get(cpu, app.wrapping_add(HELP_FILE));
    let help = user32::address_of(cpu, "WinHelpA");
    Next::call(help, &[t.var(4), file, t.var(3), t.var(2)], step)
}
