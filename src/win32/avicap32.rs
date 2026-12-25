//! AVICAP32.DLL, Video for Windows' capture window, as on a PC without a
//! capture card. UNICOWS.DLL, which Java 1.5's runtime brings along for
//! Windows 98, imports both functions, so without this DLL it doesn't
//! load (My Amazing Human Body's installer).
//!
//! `fixtures/probe-avicap32` ran the functions on Windows 98 SE. There is
//! no driver to describe: capGetDriverDescriptionA empties both texts and
//! returns FALSE for every index, and leaves the last error. The window
//! is made all the same, of the class ClsCapWin, and draws itself black.
//! It takes the callbacks for errors and for the status (1), and the
//! other messages the probe sent, WM_CAP_DRIVER_CONNECT included, return
//! 0 and change nothing.
//!
//! On Windows the window then calls the two callbacks, with 0 and an empty
//! text as a command starts, and with error 418 when no driver connects.
//! Here it doesn't call them (#5122).

use super::gdi32::draw;
use super::stubs::{Api, Conv, Dll};
use super::user32::{self, class, defwnd, message};
use super::winmm::mci::{self, video};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "AVICAP32.DLL",
    base: 0xBF22_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with Windows 98 SE's ordinals, and the window
/// procedure. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("capCreateCaptureWindowA", 2, 8, create_capture_window),
    stdcall("capGetDriverDescriptionA", 3, 5, get_driver_description),
    stdcall("CapWndProc", 0, 4, window_proc),
];

const CS_BYTEALIGNCLIENT: u32 = 0x1000;
/// The window's class.
const CLASS: &str = "ClsCapWin";
const WM_CAP_SET_CALLBACK_ERRORA: u32 = 0x402;
const WM_CAP_SET_CALLBACK_STATUSA: u32 = 0x403;

/// capGetDriverDescriptionA(index, name, name size, version, version
/// size): FALSE, both texts empty.
fn get_driver_description(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    for (at, size) in [(args[1], args[2]), (args[3], args[4])] {
        if at != 0 && size as i32 > 0 {
            cpu.bus.guest_write_8(at, 0);
        }
    }
    (!cpu.bus.guest_faulted()).then_some(0)
}

/// Register the class for the running process, if it hasn't been.
fn register(cpu: &mut Cpu) {
    user32::init(cpu);
    let pid = user32::current_pid(cpu);
    let registered = user32::user(cpu)
        .classes
        .iter()
        .flatten()
        .any(|c| c.global && !c.system && c.pid == pid && c.name.eq_ignore_ascii_case(CLASS));
    if registered {
        return;
    }
    let dll = super::stubs::find_dll(DLL.name).expect("AVICAP32 is a built-in DLL");
    let index = APIS.iter().position(|a| a.name == "CapWndProc");
    let proc = super::stub_tables::address(cpu, dll, index.expect("the window procedure"));
    let cursor = user32::resource::system_cursor(cpu, 32512);
    let state = user32::user(cpu);
    let atom = class::atom(state, CLASS);
    let made = Some(class::Class {
        atom,
        name: CLASS.to_string(),
        style: class::CS_VREDRAW
            | class::CS_HREDRAW
            | class::CS_DBLCLKS
            | CS_BYTEALIGNCLIENT
            | class::CS_GLOBALCLASS,
        proc,
        wnd_extra: 20,
        instance: DLL.base,
        cursor,
        // COLOR_APPWORKSPACE + 1.
        background: 13,
        global: true,
        pid,
        ..class::Class::default()
    });
    match state.classes.iter().position(|c| c.is_none()) {
        Some(i) => state.classes[i] = made,
        None => state.classes.push(made),
    }
}

/// capCreateCaptureWindowA(name, style, x, y, width, height, parent, id):
/// the window, or 0.
fn create_capture_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, style, x, y, width, height, parent, id] = args else {
        unreachable!()
    };
    mci::with_calls(cpu, |cpu| {
        register(cpu);
        let create = [
            0, 0, name, style, x, y, width, height, parent, id, DLL.base, 0,
        ];
        let made = video::made(cpu, "CreateWindowExA", &create, &[(1, CLASS)]);
        Some(made.unwrap_or(video::NEEDS_CALL))
    })
}

fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wparam, _] = args else {
        unreachable!()
    };
    match msg {
        message::WM_ERASEBKGND => {
            let (w, h) = user32::user(cpu)
                .window(hwnd)
                .map_or((0, 0), |w| (w.client.width(), w.client.height()));
            draw::blit_from(cpu, wparam, (0, 0, w, h), None, BLACKNESS);
            Some(1)
        }
        WM_CAP_SET_CALLBACK_ERRORA | WM_CAP_SET_CALLBACK_STATUSA => Some(1),
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// The raster operation that makes every pixel black.
const BLACKNESS: u32 = 0x0000_0042;
