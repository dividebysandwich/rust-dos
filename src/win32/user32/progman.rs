//! Program Manager's window, which answers the DDE messages setup
//! programs send without DDEML, as Windows 98's Explorer answers them
//! for Program Manager: WM_DDE_INITIATE broadcast for the application
//! and topic "PROGMAN", then WM_DDE_EXECUTE with the commands that make
//! groups and items (SHELL32's progman.rs), WM_DDE_REQUEST for the list
//! of groups or a group's items, and WM_DDE_TERMINATE.
//!
//! The window is made the first time a program broadcasts
//! WM_DDE_INITIATE. It is the system's, of no thread: a message sent to
//! it is handled in the sender's thread, and one posted to it is handled
//! as it is posted, by the poster, whose window gets the reply in its
//! queue. A 16-bit program's messages have Windows 3.1's lParam, the
//! global handle and the atom or status in its two words; a 32-bit
//! program's have PackDDElParam's (ddelparam.rs). The server runs in the
//! client's process, so a block passes between them as it is. Their
//! atoms are in the global atom table of their kind, Win16's or
//! KERNEL32's, which are apart here.
//! The other DDE messages (WM_DDE_POKE, WM_DDE_ADVISE and
//! WM_DDE_UNADVISE) get a negative WM_DDE_ACK, and the topics Explorer
//! has besides Program Manager's (the "Shell" and "AppProperties"
//! topics, the "Folders" application) get no answer.

use super::message::{self, Msg};
use super::window::{self, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_TABSTOP, WS_VISIBLE, Window};
use super::{address_of, current_tid, user};
use crate::cpu::Cpu;
use crate::win32::comctl32;
use crate::win32::task::{self, Next, Task};

use super::ddeml::{
    CF_TEXT, DDE_FACK, WM_DDE_ACK, WM_DDE_ADVISE, WM_DDE_DATA, WM_DDE_EXECUTE, WM_DDE_POKE,
};

pub const WM_DDE_INITIATE: u32 = 0x3E0;
pub const WM_DDE_TERMINATE: u32 = 0x3E1;
const WM_DDE_UNADVISE: u32 = 0x3E3;
const WM_DDE_REQUEST: u32 = 0x3E6;

/// DDEDATA's flags for data answering a request: fResponse, and
/// fRelease, the client freeing it.
const DDE_FRESPONSE: u16 = 0x1000;
const DDE_FRELEASE: u16 = 0x2000;
const GMEM_MOVEABLE: u32 = 0x0002;
const GMEM_DDESHARE: u32 = 0x2000;
/// The most bytes of commands read from an execute's block.
const MAX_COMMANDS: u32 = 0x1_0000;

/// The window's class and title, as Explorer's Program Manager window
/// has them.
pub const CLASS: &str = "Progman";
pub const TITLE: &[u8] = b"Program Manager";
/// The application and topic it answers to.
const NAME: &str = "PROGMAN";

/// Program Manager's window procedure, in the running process's USER32.
pub fn proc_address(cpu: &Cpu) -> u32 {
    address_of(cpu, "ProgmanWndProc")
}

/// Whether `w` is Program Manager's window, whose procedure is `proc`
/// (`proc_address`).
pub fn is_server(w: &Window, proc: u32) -> bool {
    w.pid == 0 && w.proc == proc
}

/// The server's window if `server` made it already.
pub fn existing_server(cpu: &mut Cpu) -> Option<u32> {
    let proc = proc_address(cpu);
    let state = user(cpu);
    state
        .top_levels()
        .into_iter()
        .find(|&h| state.window(h).is_some_and(|w| is_server(w, proc)))
}

/// Program Manager's window, made if it isn't there yet: its handle, or
/// 0 when there is no room for it.
pub fn server(cpu: &mut Cpu) -> u32 {
    super::init(cpu);
    if let Some(hwnd) = existing_server(cpu) {
        return hwnd;
    }
    let proc = proc_address(cpu);
    let state = user(cpu);
    let window = Window {
        text: TITLE.to_vec(),
        ..Window::default()
    };
    let hwnd = window::new_hidden(state, CLASS, proc, window);
    if hwnd != 0 {
        desktop_view(cpu, hwnd);
    }
    hwnd
}

/// A state saved before the desktop view was added can already hold
/// Progman's handle. Supply its children without replacing that window.
pub(crate) fn restore_desktop_view(cpu: &mut Cpu) {
    if let Some(hwnd) = existing_server(cpu)
        && user(cpu).window(hwnd).is_some_and(|w| w.children.is_empty())
    {
        desktop_view(cpu, hwnd);
    }
}

/// Explorer's desktop view is a child of Progman on Windows 98. A
/// program preserving icon positions enumerates the shell view and
/// then its ListView. The built-in desktop doesn't display icons, so
/// its list starts empty. Progman stays hidden as before.
fn desktop_view(cpu: &mut Cpu, progman: u32) {
    const CHILD: u32 = WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_VISIBLE;
    let def_proc = address_of(cpu, "DefWindowProcA");
    let view = window::new_system(
        user(cpu),
        "SHELLDLL_DefView",
        def_proc,
        Window {
            parent: progman,
            style: CHILD | WS_TABSTOP,
            ..Window::default()
        },
    );
    let style = CHILD | comctl32::listview::DESKTOP_STYLE;
    let list = window::new_system(
        user(cpu),
        "SysListView32",
        comctl32::address_of("ListViewWndProc"),
        Window {
            parent: view,
            style,
            ..Window::default()
        },
    );
    if list != 0 {
        let header_style = WS_CHILD | comctl32::header::DESKTOP_STYLE;
        let header = window::new_system(
            user(cpu),
            "SysHeader32",
            comctl32::address_of("HeaderWndProc"),
            Window {
                parent: list,
                style: header_style,
                ..Window::default()
            },
        );
        if header != 0 {
            comctl32::header::init_system(cpu, header, list, header_style);
        }
        comctl32::listview::init_system(cpu, list, view, style, header);
    }
}

/// ProgmanWndProc(hwnd, message, wParam, lParam): the window's
/// procedure, for the messages sent to it.
pub fn wnd_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    // The DDE server belongs to the system. The folders sharing
    // this procedure belong to the client that opened them.
    if user(cpu).window(hwnd).is_some_and(|w| w.pid != 0) {
        return super::group::wnd_proc(cpu, args);
    }
    match msg {
        WM_DDE_INITIATE => initiate(cpu, hwnd, wp, lp),
        WM_DDE_TERMINATE..=WM_DDE_EXECUTE => posted(cpu, hwnd, msg, wp, lp),
        _ => super::defwnd::def_window_proc(cpu, args),
    }
}

/// The name of the global atom `a`, from the table of 16-bit programs'
/// atoms or of 32-bit ones'.
fn atom_name(cpu: &mut Cpu, a: u32, sixteen: bool) -> Option<String> {
    if sixteen {
        crate::win16::atom_name(cpu, a as u16)
    } else {
        crate::win32::kernel32::atom::name_of(cpu, a as u16)
    }
}

/// A global atom of `name` for a 16-bit or 32-bit program.
fn add_atom(cpu: &mut Cpu, name: &str, sixteen: bool) -> u32 {
    if sixteen {
        crate::win16::atom_of(cpu, name.to_string(), true) as u32
    } else {
        crate::win32::kernel32::atom::add(cpu, name) as u32
    }
}

/// Whether the name the atom `a` has is Program Manager's; 0 stands for
/// any.
fn is_progman(cpu: &mut Cpu, a: u32, sixteen: bool) -> bool {
    a == 0 || atom_name(cpu, a, sixteen).is_some_and(|n| n.eq_ignore_ascii_case(NAME))
}

/// WM_DDE_INITIATE from `client` for the application and topic whose
/// atoms `lp` has: Program Manager's (or any) is acknowledged with
/// WM_DDE_ACK, sent back with atoms of its own, as the server sends it.
fn initiate(cpu: &mut Cpu, hwnd: u32, client: u32, lp: u32) -> Option<u32> {
    let sixteen = is_16bit(cpu, client);
    if client == hwnd
        || !user(cpu).is_window(client)
        || !is_progman(cpu, lp & 0xFFFF, sixteen)
        || !is_progman(cpu, lp >> 16, sixteen)
    {
        return Some(0);
    }
    cpu.bus.log_string(&format!(
        "[W32] Program Manager: DDE conversation with {:04X}",
        client
    ));
    let app = add_atom(cpu, NAME, sixteen);
    let topic = add_atom(cpu, NAME, sixteen);
    let vars = vec![client, WM_DDE_ACK, hwnd, app | topic << 16];
    task::start(cpu, task::PROGMAN, vars, 0)
}

/// The task that sends a message: variables 0 to 3 its window, message,
/// wParam and lParam.
pub fn step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    if t.step == 0 {
        let args = [t.var(0), t.var(1), t.var(2), t.var(3)];
        return Next::call(address_of(cpu, "SendMessageA"), &args, 1);
    }
    Next::Done(0)
}

/// Whether the window `client` is a 16-bit program's, whose DDE
/// messages have Windows 3.1's lParam.
fn is_16bit(cpu: &mut Cpu, client: u32) -> bool {
    let tid = match user(cpu).window(client) {
        Some(w) => w.tid,
        None => current_tid(cpu),
    };
    crate::win16::is_task(&cpu.bus.win32, tid)
}

/// The two values of the lParam `lp` of `msg`, which a 32-bit client
/// packed, and its entry dropped (FreeDDElParam): the server is in the
/// client's process, so the client hasn't posted it.
fn unpack(cpu: &mut Cpu, msg: u32, lp: u32) -> (u32, u32) {
    super::ddelparam::take_values(cpu, msg, lp)
}

/// Post `msg` from the server to `client`, its lParam `lo` and `hi`
/// as a 16-bit or a 32-bit program takes them: false if it can't be
/// packed, and isn't posted then, or there is no client.
fn reply(
    cpu: &mut Cpu,
    server: u32,
    client: u32,
    msg: u32,
    (lo, hi): (u32, u32),
    sixteen: bool,
) -> bool {
    let Some((tid, pid)) = user(cpu).window(client).map(|w| (w.tid, w.pid)) else {
        return false;
    };
    let lp = if sixteen || !matches!(msg, WM_DDE_ACK | WM_DDE_DATA) {
        (lo & 0xFFFF) | hi << 16
    } else {
        // An ACK that can't get an ID has lParam 0: status 0 and handle
        // 0, never a success.
        let lp = super::ddelparam::pack(cpu, msg, lo, hi);
        if lp == 0 && msg == WM_DDE_DATA {
            return false;
        }
        lp
    };
    let mut msg = Msg {
        hwnd: client,
        message: msg,
        wparam: server,
        lparam: lp,
        time: message::now_ms(cpu),
        ..Msg::default()
    };
    super::ddelparam::posting(cpu, tid, pid, &mut msg);
    message::post(cpu, tid, msg);
    true
}

/// The commands of an execute's global block `handle`, up to their
/// zero.
fn commands(cpu: &mut Cpu, handle: u32, sixteen: bool) -> Option<String> {
    let bytes = if sixteen {
        crate::win16::global_bytes(cpu, handle as u16)?
    } else {
        let at = crate::win32::kernel32::global_address(cpu, handle);
        let size = crate::win32::kernel32::global_size(cpu, handle).min(MAX_COMMANDS);
        if at == 0 || size == 0 || !cpu.bus.guest_probe(at, size as usize, false) {
            return None;
        }
        let mut bytes = vec![0u8; size as usize];
        cpu.bus.guest_read_bytes(at, &mut bytes);
        bytes
    };
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    Some(crate::dosstr::from_bytes(&bytes[..end]))
}

/// A global block of `bytes` for `client` to free: its handle, or 0.
fn block(cpu: &mut Cpu, bytes: &[u8], sixteen: bool) -> u32 {
    if sixteen {
        return crate::win16::global_block_of(cpu, bytes) as u32;
    }
    let flags = GMEM_MOVEABLE | GMEM_DDESHARE;
    let handle = crate::win32::kernel32::global_alloc(cpu, flags, bytes.len() as u32);
    let at = crate::win32::kernel32::global_address(cpu, handle);
    if at == 0 {
        if handle != 0 {
            crate::win32::kernel32::global_free(cpu, handle);
        }
        return 0;
    }
    cpu.bus.guest_write_bytes(at, bytes);
    handle
}

/// A DDE message `client` posted (or sent) to the server `hwnd`: what
/// PostMessageA returns.
pub fn posted(cpu: &mut Cpu, hwnd: u32, msg: u32, client: u32, lp: u32) -> Option<u32> {
    let sixteen = is_16bit(cpu, client);
    match msg {
        WM_DDE_EXECUTE => {
            let handle = if sixteen { lp >> 16 } else { lp };
            let done = match commands(cpu, handle, sixteen) {
                Some(text) => crate::win32::shell32::progman_execute(cpu, &text),
                None => None,
            };
            let status = if done.is_some() { DDE_FACK } else { 0 };
            reply(cpu, hwnd, client, WM_DDE_ACK, (status, handle), sixteen);
            match done {
                Some(windows) => super::ddeml::open_windows(cpu, windows),
                None => Some(1),
            }
        }
        WM_DDE_REQUEST => {
            // A client that is gone would never free the data's block.
            if !user(cpu).is_window(client) {
                return Some(1);
            }
            let (format, item) = (lp & 0xFFFF, lp >> 16);
            let name = atom_name(cpu, item, sixteen).unwrap_or_default();
            let text = match format {
                CF_TEXT => crate::win32::shell32::progman_request(cpu, &name),
                _ => None,
            };
            let data = text.map(|text| {
                let mut bytes = (DDE_FRESPONSE | DDE_FRELEASE).to_le_bytes().to_vec();
                bytes.extend((CF_TEXT as u16).to_le_bytes());
                bytes.extend(crate::dosstr::to_bytes(&text));
                bytes.push(0);
                block(cpu, &bytes, sixteen)
            });
            // Data that can't be packed is freed, and the request fails.
            let sent = match data {
                Some(h) if h != 0 => {
                    let sent = reply(cpu, hwnd, client, WM_DDE_DATA, (h, item), sixteen);
                    if !sent {
                        crate::win32::kernel32::global_free(cpu, h);
                    }
                    sent
                }
                _ => false,
            };
            if !sent {
                reply(cpu, hwnd, client, WM_DDE_ACK, (0, item), sixteen);
            }
            Some(1)
        }
        WM_DDE_ADVISE | WM_DDE_POKE | WM_DDE_UNADVISE => {
            let item = if sixteen || msg == WM_DDE_UNADVISE {
                lp >> 16
            } else {
                unpack(cpu, msg, lp).1
            };
            reply(cpu, hwnd, client, WM_DDE_ACK, (0, item), sixteen);
            Some(1)
        }
        WM_DDE_TERMINATE => {
            reply(cpu, hwnd, client, WM_DDE_TERMINATE, (0, 0), sixteen);
            Some(1)
        }
        // A client's acknowledgement or data: the server asked for none.
        // A 32-bit client's packed lParam is the receiver's to free.
        WM_DDE_ACK | WM_DDE_DATA if !sixteen => {
            unpack(cpu, msg, lp);
            Some(1)
        }
        _ => Some(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savestate::machine;

    #[test]
    fn loading_restores_the_desktop_view_under_the_same_progman_handle() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // The machine only saves Win32's state while a program runs.
        cpu.bus.win32.enabled = true;
        cpu.bus.win32.processes.push(Default::default());
        super::super::init(&mut cpu);
        let proc = proc_address(&cpu);
        let hwnd = window::new_hidden(
            user(&mut cpu),
            CLASS,
            proc,
            Window {
                text: TITLE.to_vec(),
                ..Window::default()
            },
        );
        assert_ne!(hwnd, 0);
        assert!(user(&mut cpu).window(hwnd).unwrap().children.is_empty());

        let old = machine::save(&cpu);
        machine::load(&mut cpu, &old).unwrap();
        assert_eq!(existing_server(&mut cpu), Some(hwnd));
        let views = user(&mut cpu).window(hwnd).unwrap().children.clone();
        assert_eq!(views.len(), 1);
        assert_eq!(user(&mut cpu).window(views[0]).unwrap().children.len(), 1);

        let updated = machine::save(&cpu);
        machine::load(&mut cpu, &updated).unwrap();
        assert_eq!(user(&mut cpu).window(hwnd).unwrap().children, views);
    }
}
