//! MSVFW32's MCIWnd window: a window that opens a file or a device
//! through MCI and shows it, which a program drives with the messages
//! of vfw.h's MCIWnd macros. Men in Black plays its movies in one.
//!
//! MCIWndCreateA registers the class (`MCIWndClass`, as
//! MCIWndRegisterClass does), makes the window and opens the file it is
//! given. The device opens with the window as its parent, and MCI_WINDOW
//! has it paint the MCIWnd window itself, which takes the size of its
//! picture at the zoom (`MCIWNDM_SETZOOM`) unless MCIWNDF_NOAUTOSIZEWINDOW
//! says otherwise. The window procedure (`window_proc`) passes MCI_PLAY,
//! MCI_STOP and the other MCI commands sent as messages to the device,
//! and answers the MCIWNDM messages from MCI_STATUS. WM_DESTROY closes the
//! device.
//!
//! The window draws no play bar or menu, whatever its MCIWNDF_ styles say,
//! shows no error dialogs, and sends its parent no MCIWNDM_NOTIFY
//! messages. MCIWNDM_OPENA with -1 (MCIWndOpenDialog) opens nothing,
//! as when the dialog is cancelled. The MCIWNDM messages it doesn't
//! answer, the Unicode ones included, return 0, and the log names them.
//! MCIWNDM_SETVOLUME and MCIWNDM_GETVOLUME go to the device as
//! MCI_SETAUDIO and MCI_STATUS of its volume, which the built-in devices
//! don't have yet: they return the device's error and 0.
//! MCIWNDM_SETPALETTE, MCIWNDM_GETPALETTE and MCIWNDM_REALIZE go to it as
//! MCI_SETVIDEO, MCI_STATUS and MCI_REALIZE of its palette, which
//! WM_QUERYNEWPALETTE realizes too (fixtures/probe-mciwnd-palette).
//!
//! What the window keeps is in its extra bytes: the device's id and the
//! zoom, so a save state keeps it with the window. Calls into USER32
//! (CreateWindowExA, SetWindowPos) are made as MCI's digitalvideo devices
//! make theirs (`mci::video::made`): the function returns NEEDS_CALL, the
//! call is made, and the function runs again from its start. Each step
//! below therefore checks what an earlier run did before it does it.

use super::msvfw32::DLL;
use crate::cpu::Cpu;
use crate::win32::gdi32::{Rect, palette};
use crate::win32::user32::{self, class, defwnd, message, window};
use crate::win32::winmm::mci::{self, Parms, video};
use crate::win32::winmm::{read_string, write_text};

/// The class's name.
pub const CLASS: &str = "MCIWndClass";

/// The window's extra bytes: Windows 98 SE's MCIWndClass has 4 bytes
/// (fixtures/probe-win16-mciwnd), so new windows pack device id (u16)
/// and zoom (u16) into 4 bytes while older 8-byte save states keep
/// their two dwords at offsets 0 and 4.
const DEVICE: usize = 0;
const ZOOM: usize = 4;
const EXTRA: u32 = 4;
const MCIERR_MISSING_DEVICE_NAME: u32 = 292;
/// Minimum autosized client width before zoom on Windows 98 SE
/// (fixtures/probe-mciwnd-create: 16x12 -> 104x12, zoom 200% -> 208x24,
/// 160x2 -> 160x2).
const MIN_AUTOSIZE_WIDTH: i32 = 104;

/// The MCIWNDF_ styles, in the low word of the window's style.
const MCIWNDF_NOAUTOSIZEWINDOW: u32 = 0x0001;
const MCIWNDF_NOAUTOSIZEMOVIE: u32 = 0x0004;

/// The window styles MCIWndCreate gives a window whose style has none:
/// a child's, and a window's with no parent (the remarks of MSDN's
/// MCIWndCreate).
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const CW_USEDEFAULT: u32 = 0x8000_0000;

/// The messages: MCIWNDM_*, WM_USER + 100 and on (vfw.h).
const MCIWNDM_GETDEVICEID: u32 = message::WM_USER + 100;
const MCIWNDM_GETPOSITIONA: u32 = message::WM_USER + 102;
const MCIWNDM_GETSTART: u32 = message::WM_USER + 103;
const MCIWNDM_GETLENGTH: u32 = message::WM_USER + 104;
const MCIWNDM_GETEND: u32 = message::WM_USER + 105;
const MCIWNDM_GETMODEA: u32 = message::WM_USER + 106;
const MCIWNDM_SETZOOM: u32 = message::WM_USER + 108;
const MCIWNDM_GETZOOM: u32 = message::WM_USER + 109;
const MCIWNDM_SETVOLUME: u32 = message::WM_USER + 110;
const MCIWNDM_GETVOLUME: u32 = message::WM_USER + 111;
const MCIWNDM_REALIZE: u32 = message::WM_USER + 118;
const MCIWNDM_GETPALETTE: u32 = message::WM_USER + 126;
const MCIWNDM_SETPALETTE: u32 = message::WM_USER + 127;
const MCIWNDM_SETTIMERS: u32 = message::WM_USER + 129;
const MCIWNDM_SETACTIVETIMER: u32 = message::WM_USER + 130;
const MCIWNDM_SETINACTIVETIMER: u32 = message::WM_USER + 131;
const MCIWNDM_GETACTIVETIMER: u32 = message::WM_USER + 132;
const MCIWNDM_GETINACTIVETIMER: u32 = message::WM_USER + 133;
const MCIWNDM_GET_SOURCE: u32 = message::WM_USER + 140;
const MCIWNDM_PUT_SOURCE: u32 = message::WM_USER + 141;
const MCIWNDM_GET_DEST: u32 = message::WM_USER + 142;
const MCIWNDM_PUT_DEST: u32 = message::WM_USER + 143;
const MCIWNDM_OPENA: u32 = message::WM_USER + 153;
/// Default active and inactive update timer intervals in milliseconds
/// (fixtures/probe-mciwnd-create).
const DEFAULT_ACTIVE_TIMER: u32 = 500;
const DEFAULT_INACTIVE_TIMER: u32 = 2000;
/// The last of them: the Unicode ones run from WM_USER + 201
/// (MCIWNDM_SENDSTRINGW) to WM_USER + 252 (MCIWNDM_OPENW). The
/// notifications MCIWNDM_NOTIFYMODE and on share those numbers, but the
/// window sends them to its parent and never gets them itself.
const MCIWNDM_LAST: u32 = message::WM_USER + 252;
/// The largest zoom a window takes, in percent; a larger one is this.
const MAX_ZOOM: i64 = 1000;

/// MCI_SEEK's positions as MCIWndSeek gives them.
const MCIWND_START: u32 = 0xFFFF_FFFF;
const MCIWND_END: u32 = 0xFFFF_FFFE;

/// MCI_SETAUDIO's and MCI_STATUS's volume item, and MCI_SETAUDIO's value.
const MCI_DGV_SETAUDIO_VOLUME: u32 = 0x4002;
const MCI_DGV_SETAUDIO_VALUE: u32 = 0x0100_0000;
const MCI_DGV_STATUS_VOLUME: u32 = 0x4019;

/// MCI's messages (MCI_OPEN to MCI_DELETE and the digitalvideo ones),
/// which an MCIWnd window takes as commands for its device.
const MCI_FIRST: u32 = 0x0800;
const MCI_LAST: u32 = 0x08FF;

fn dll_index() -> usize {
    crate::win32::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("MSVFW32 is a built-in DLL")
}

/// The window procedure's address, in the running process's image.
pub(crate) fn proc_address(cpu: &Cpu) -> u32 {
    let index = super::msvfw32::api_index("MCIWndProc");
    crate::win32::stub_tables::address(cpu, dll_index(), index)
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
    let proc = proc_address(cpu);
    let cursor = user32::resource::system_cursor(cpu, 32512);
    let state = user32::user(cpu);
    let atom = class::atom(state, CLASS);
    let made = Some(class::Class {
        atom,
        name: CLASS.to_string(),
        // Windows 98 SE registers MCIWndClass with style 402Bh and
        // hbrBackground = COLOR_WINDOW + 1 (fixtures/probe-win16-mciwnd).
        style: class::CS_VREDRAW
            | class::CS_HREDRAW
            | class::CS_DBLCLKS
            | class::CS_OWNDC
            | class::CS_GLOBALCLASS,
        proc,
        wnd_extra: EXTRA,
        instance: DLL.base,
        cursor,
        // COLOR_WINDOW + 1.
        background: 6,
        global: true,
        pid,
        ..class::Class::default()
    });
    match state.classes.iter().position(|c| c.is_none()) {
        Some(i) => state.classes[i] = made,
        None => state.classes.push(made),
    }
}

/// MCIWndRegisterClass(): TRUE.
pub fn register_class(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    register(cpu);
    Some(1)
}

/// MCIWndCreateA(hwndParent, hInstance, dwStyle, szFile), and
/// MCIWndCreate, its other name: the window, or 0.
pub fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    mci::with_calls(cpu, |cpu| create_window(cpu, args))
}

fn create_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[parent, instance, style, file] = args else {
        unreachable!()
    };
    register(cpu);
    let mut style = style;
    if style & 0xFFFF_0000 == 0 {
        style |= if parent != 0 {
            window::WS_CHILD | window::WS_BORDER | window::WS_VISIBLE
        } else {
            WS_OVERLAPPEDWINDOW | window::WS_VISIBLE
        };
    }
    // Both 16-bit MSVIDEO._MCIWndCreate and 32-bit MSVFW32.MCIWndCreateA
    // unconditionally add WS_CLIPCHILDREN | WS_CLIPSIBLINGS, unlike direct
    // CreateWindow("MCIWndClass", ...) (fixtures/probe-win16-mciwnd).
    style |= window::WS_CLIPCHILDREN | window::WS_CLIPSIBLINGS;
    // A child's place and size are its parent's to give: it takes the
    // picture's size once the file is open.
    let place = if style & window::WS_CHILD != 0 {
        0
    } else {
        CW_USEDEFAULT
    };
    let create = [
        0, 0, 0, style, place, place, place, place, parent, 0, instance, 0,
    ];
    let Some(hwnd) = video::made(cpu, "CreateWindowExA", &create, &[(1, CLASS)]) else {
        return Some(video::NEEDS_CALL);
    };
    if hwnd == 0 {
        return Some(0);
    }
    if file != 0 {
        let name = read_string(cpu, file, 260)?;
        if open(cpu, hwnd, &name, true) == video::NEEDS_CALL {
            return Some(video::NEEDS_CALL);
        }
    }
    Some(hwnd)
}

/// Read a field (`DEVICE` or `ZOOM`) from the window's extra bytes:
/// 2-byte slots in 4-byte extra data, or 4-byte slots in older 8-byte
/// save states.
fn extra(cpu: &Cpu, hwnd: u32, at: usize) -> u32 {
    let Some(w) = cpu.bus.win32.user.window(hwnd) else {
        return 0;
    };
    if w.extra.len() >= 8 {
        w.extra
            .get(at..at + 4)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    } else {
        let off = if at == DEVICE { 0 } else { 2 };
        w.extra
            .get(off..off + 2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32)
    }
}

fn set_extra(cpu: &mut Cpu, hwnd: u32, at: usize, value: u32) {
    let Some(w) = user32::user(cpu).window_mut(hwnd) else {
        return;
    };
    if w.extra.len() >= 8 {
        if let Some(b) = w.extra.get_mut(at..at + 4) {
            b.copy_from_slice(&value.to_le_bytes());
        }
    } else {
        let off = if at == DEVICE { 0 } else { 2 };
        if let Some(b) = w.extra.get_mut(off..off + 2) {
            b.copy_from_slice(&(value as u16).to_le_bytes());
        }
    }
}

/// The zoom in percent.
fn zoom(cpu: &Cpu, hwnd: u32) -> u32 {
    match extra(cpu, hwnd, ZOOM) {
        0 => 100,
        z => z,
    }
}

/// The window's device, by its place among MCI's: None when it has none,
/// or it was closed by other means (mciSendCommand of its id).
fn device(cpu: &Cpu, hwnd: u32) -> Option<usize> {
    match extra(cpu, hwnd, DEVICE) {
        0 => None,
        id => mci::find(cpu, id),
    }
}

/// Open `name` in the window: its device closes first. An error, or 0.
fn open(cpu: &mut Cpu, hwnd: u32, name: &str, no_parent_notify: bool) -> u32 {
    // The command runs again after each call it makes, so the device
    // that was there goes only on its first run, and the new one opens
    // once.
    if !video::made_any(cpu) {
        close(cpu, hwnd);
    }
    if extra(cpu, hwnd, DEVICE) == 0 {
        let mut p = Parms {
            style: window::WS_CHILD,
            parent: hwnd,
            no_parent_notify,
            ..Parms::default()
        };
        let flags = video::MCI_DGV_OPEN_PARENT | video::MCI_DGV_OPEN_WS;
        let flags = match mci::open_by_name(name, flags, &mut p) {
            Ok(flags) => flags,
            // MCIWnd looks for a file of the whole name then
            // (fixtures/probe-mci-empty-element).
            Err(_) => match mci::type_of_file(name) {
                Some(kind) => {
                    p.open_type = mci::type_name(kind).to_string();
                    p.element = name.to_string();
                    flags | mci::MCI_OPEN_TYPE | mci::MCI_OPEN_ELEMENT
                }
                None => return mci::MCIERR_FILE_NOT_FOUND,
            },
        };
        let error = mci::open(cpu, flags, &mut p, false);
        if error != 0 {
            return error;
        }
        set_extra(cpu, hwnd, DEVICE, p.ret);
        // The device paints this window rather than its own.
        if let Some(i) = device(cpu, hwnd) {
            let mut w = Parms {
                hwnd,
                ..Parms::default()
            };
            let flags = video::MCI_DGV_WINDOW_HWND;
            if is_video(cpu, i) {
                mci::device_command(cpu, i, video::MCI_WINDOW, flags, &mut w);
            }
        }
    }
    let res = autosize(cpu, hwnd);
    if res != 0 {
        return res;
    }
    if cpu
        .bus
        .win32
        .user
        .window(hwnd)
        .is_some_and(|w| w.style & MCIWNDF_NOAUTOSIZEMOVIE != 0)
    {
        put_zoomed_dest(cpu, hwnd);
    }
    0
}

/// Set the destination rect to the zoomed movie size
/// (fixtures/probe-mciwnd-create: open() sets it when MCIWNDF_NOAUTOSIZEMOVIE
/// is set, and MCIWNDM_SETZOOM always sets it regardless of flags or whether
/// the window resized).
fn put_zoomed_dest(cpu: &mut Cpu, hwnd: u32) {
    if let Some(i) = device(cpu, hwnd)
        && mci::device(cpu, i).kind == video::AVI_VIDEO
        && let Some((cw, ch)) = movie_client_size(cpu, hwnd, i)
    {
        let mut p = Parms {
            rect: [0, 0, cw, ch],
            ..Parms::default()
        };
        mci::device_command(
            cpu,
            i,
            video::MCI_PUT,
            video::MCI_DGV_RECT | video::MCI_DGV_PUT_DESTINATION,
            &mut p,
        );
    }
}

/// Whether the device `i` shows pictures.
fn is_video(cpu: &mut Cpu, i: usize) -> bool {
    matches!(
        mci::device(cpu, i).kind,
        video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO
    )
}

/// Close the window's device, if it has one.
fn close(cpu: &mut Cpu, hwnd: u32) {
    if let Some(i) = device(cpu, hwnd) {
        mci::device_command(cpu, i, mci::MCI_CLOSE, 0, &mut Parms::default());
    }
    set_extra(cpu, hwnd, DEVICE, 0);
}

/// The zoomed client size of a video device. AVIVideo applies Windows
/// 98 SE's 104-px width floor (fixtures/probe-mciwnd-create).
fn movie_client_size(cpu: &mut Cpu, hwnd: u32, i: usize) -> Option<(i32, i32)> {
    let avi = mci::device(cpu, i).kind == video::AVI_VIDEO;
    let (w, h) = if avi {
        // Win98 SE zoom uses the AVI's full size after PUT_SOURCE.
        let media = video::media(cpu, i)?;
        (media.width as i32, media.height as i32)
    } else {
        let [_, _, w, h] = mci::device(cpu, i).video.source;
        (w, h)
    };
    if w <= 0 || h <= 0 {
        return None;
    }
    // A zoom of 0 or less is 100, and a large one MAX_ZOOM, so the size
    // stays in range.
    let zoom = match zoom(cpu, hwnd) as i32 as i64 {
        z if z <= 0 => 100,
        z => z.min(MAX_ZOOM),
    };
    let scaled = |n: i32| (n as i64 * zoom / 100) as i32;
    let w = if avi { w.max(MIN_AUTOSIZE_WIDTH) } else { w };
    Some((scaled(w), scaled(h)))
}

/// Size the window to its picture at its zoom, unless its style says
/// not to, or it has no picture. An error, or 0.
fn autosize(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let Some(i) = device(cpu, hwnd) else {
        return 0;
    };
    if !is_video(cpu, i) {
        return 0;
    }
    let Some((cw, ch)) = movie_client_size(cpu, hwnd, i) else {
        return 0;
    };
    let Some(win) = cpu.bus.win32.user.window(hwnd) else {
        return 0;
    };
    let (style, ex) = (win.style, win.ex_style);
    let now = (win.rect.width(), win.rect.height());
    if style & MCIWNDF_NOAUTOSIZEWINDOW != 0 {
        return 0;
    }
    let client = Rect::sized(0, 0, cw, ch);
    let r = window::adjust(client, style, ex, false);
    if (r.width(), r.height()) == now {
        return 0;
    }
    let flags = window::SWP_NOMOVE | window::SWP_NOZORDER | window::SWP_NOACTIVATE;
    let args = [hwnd, 0, 0, 0, r.width() as u32, r.height() as u32, flags];
    match video::made(cpu, "SetWindowPos", &args, &[]) {
        Some(_) => 0,
        None => video::NEEDS_CALL,
    }
}

/// MCI_STATUS of the window's device: `item`'s value, or None.
fn status(cpu: &mut Cpu, hwnd: u32, flags: u32, item: u32) -> Option<u32> {
    let i = device(cpu, hwnd)?;
    let mut p = Parms {
        item,
        ..Parms::default()
    };
    let flags = mci::MCI_STATUS_ITEM | flags;
    (mci::device_command(cpu, i, mci::MCI_STATUS, flags, &mut p) == 0).then_some(p.ret)
}

/// Write `text` to the program's buffer `at` of `size` bytes, if it gave
/// one.
fn give_text(cpu: &mut Cpu, at: u32, size: u32, text: &str) -> Option<()> {
    if at == 0 {
        return Some(());
    }
    write_text(cpu, at, size, text)
}

fn timers(cpu: &mut Cpu, hwnd: u32) -> (u32, u32) {
    crate::win32::process(cpu)
        .vfw
        .mciwnd_timers
        .0
        .iter()
        .find(|t| t.hwnd == hwnd)
        .map_or(
            (DEFAULT_ACTIVE_TIMER, DEFAULT_INACTIVE_TIMER),
            |t| (t.active, t.inactive),
        )
}

fn set_timers(cpu: &mut Cpu, hwnd: u32, active: Option<u32>, inactive: Option<u32>) {
    let list = &mut crate::win32::process(cpu).vfw.mciwnd_timers.0;
    if let Some(entry) = list.iter_mut().find(|e| e.hwnd == hwnd) {
        if let Some(a) = active {
            entry.active = a;
        }
        if let Some(i) = inactive {
            entry.inactive = i;
        }
    } else {
        list.push(super::MciWndTimer {
            hwnd,
            active: active.unwrap_or(DEFAULT_ACTIVE_TIMER),
            inactive: inactive.unwrap_or(DEFAULT_INACTIVE_TIMER),
        });
    }
}

fn remove_timers(cpu: &mut Cpu, hwnd: u32) {
    crate::win32::process(cpu)
        .vfw
        .mciwnd_timers
        .0
        .retain(|t| t.hwnd != hwnd);
}

fn get_rect(cpu: &mut Cpu, hwnd: u32, flag: u32, lparam: u32) -> Option<u32> {
    // Windows 98 SE unconditionally dereferences lParam (faults on NULL even
    // when no device is open; fixtures/probe-mciwnd-create). Always call
    // guest_probe so NULL raises a real guest fault.
    if !cpu.bus.guest_probe(lparam, 16, true) {
        return None;
    }
    // Win98 SE writes the RECT on an empty window, but its values have
    // no defined geometry. Use an empty rectangle, also the result
    // probed for open non-video devices (fixtures/probe-mciwnd-create).
    let Some(i) = device(cpu, hwnd).filter(|&i| is_video(cpu, i)) else {
        for idx in 0..4u32 {
            cpu.bus.guest_write_32(lparam.wrapping_add(4 * idx), 0);
        }
        return Some(0);
    };
    let mut p = Parms::default();
    let err = mci::device_command(cpu, i, video::MCI_WHERE, flag, &mut p);
    if err == 0 {
        let [x, y, w, h] = p.rect;
        for (idx, val) in [x, y, x.wrapping_add(w), y.wrapping_add(h)]
            .into_iter()
            .enumerate()
        {
            cpu.bus
                .guest_write_32(lparam.wrapping_add(4 * idx as u32), val as u32);
        }
    }
    Some(err)
}

fn put_rect(cpu: &mut Cpu, hwnd: u32, flag: u32, lparam: u32) -> Option<u32> {
    if !cpu.bus.guest_probe(lparam, 16, false) {
        return None;
    }
    let Some(i) = device(cpu, hwnd) else {
        return Some(0);
    };
    // Non-video devices return MCIERR_UNRECOGNIZED_COMMAND (261) on PUT
    // (fixtures/probe-mciwnd-create).
    if !is_video(cpu, i) {
        return Some(mci::MCIERR_UNRECOGNIZED_COMMAND);
    }
    let l = cpu.bus.guest_read_32(lparam) as i32;
    let t = cpu.bus.guest_read_32(lparam.wrapping_add(4)) as i32;
    let r = cpu.bus.guest_read_32(lparam.wrapping_add(8)) as i32;
    let b = cpu.bus.guest_read_32(lparam.wrapping_add(12)) as i32;
    let mut p = Parms {
        rect: [l, t, r.wrapping_sub(l), b.wrapping_sub(t)],
        ..Parms::default()
    };
    Some(mci::device_command(
        cpu,
        i,
        video::MCI_PUT,
        video::MCI_DGV_RECT | flag,
        &mut p,
    ))
}

/// The window procedure.
pub fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wparam, lparam] = args else {
        unreachable!()
    };
    match msg {
        message::WM_CREATE => {
            if lparam != 0 {
                if !cpu.bus.guest_probe(lparam, 4, false) {
                    return None;
                }
                let lp_param = cpu.bus.guest_read_32(lparam);
                if lp_param != 0 && lp_param != u32::MAX {
                    mci::with_calls(cpu, |cpu| {
                        let name = read_string(cpu, lp_param, 260)?;
                        // Native Windows notifies the parent about the
                        // MCIWnd control, while its internal child stays
                        // private (fixtures/probe-mciwnd-create).
                        if !name.is_empty() && open(cpu, hwnd, &name, true) == video::NEEDS_CALL {
                            return Some(video::NEEDS_CALL);
                        }
                        Some(0)
                    })?;
                }
            }
            defwnd::def_window_proc(cpu, args)
        }
        // The device draws its picture over the whole client area.
        message::WM_ERASEBKGND if device(cpu, hwnd).is_some_and(|i| is_video(cpu, i)) => Some(1),
        // Resizing an MCIWnd resets its destination rectangle to the client
        // area unless MCIWNDF_NOAUTOSIZEMOVIE is set (fixtures/probe-mciwnd-create).
        message::WM_SIZE => {
            if let Some(i) = device(cpu, hwnd)
                && mci::device(cpu, i).kind == video::AVI_VIDEO
                && cpu
                    .bus
                    .win32
                    .user
                    .window(hwnd)
                    .is_some_and(|w| w.style & MCIWNDF_NOAUTOSIZEMOVIE == 0)
            {
                mci::device_command(
                    cpu,
                    i,
                    video::MCI_PUT,
                    video::MCI_DGV_PUT_DESTINATION,
                    &mut Parms::default(),
                );
            }
            defwnd::def_window_proc(cpu, args)
        }
        // The device draws its frame when its window is painted.
        message::WM_PAINT => video::window_proc(cpu, args),
        message::WM_DESTROY => {
            remove_timers(cpu, hwnd);
            close(cpu, hwnd);
            defwnd::def_window_proc(cpu, args)
        }
        // Pure queries and settings never make USER32 calls; running them
        // outside `mci::with_calls` keeps a nested query from a subclass's
        // WM_SIZE handler from clearing an outer MCI_OPEN/MCIWNDM_SETZOOM
        // call list.
        MCIWNDM_GETDEVICEID
        | MCIWNDM_GETPOSITIONA
        | MCIWNDM_GETSTART
        | MCIWNDM_GETLENGTH
        | MCIWNDM_GETEND
        | MCIWNDM_GETMODEA
        | MCIWNDM_GETZOOM
        | MCIWNDM_GETVOLUME
        | MCIWNDM_GETPALETTE => command(cpu, args),
        // Each returns 0 (fixtures/probe-mciwnd-palette).
        message::WM_QUERYNEWPALETTE => {
            if let Some(i) = device(cpu, hwnd) {
                realize(cpu, i, false);
            }
            Some(0)
        }
        message::WM_PALETTECHANGED => {
            if wparam != hwnd
                && device(cpu, hwnd).is_some_and(|i| is_video(cpu, i))
                && palette::palette_device(cpu)
            {
                let client = user32::user(cpu).screen_client(hwnd);
                let all = Rect::new(0, 0, client.width(), client.height());
                user32::paint::invalidate_area(cpu, hwnd, all);
            }
            Some(0)
        }
        MCIWNDM_SETTIMERS => {
            set_timers(
                cpu,
                hwnd,
                (wparam != 0).then_some(wparam),
                (lparam != 0).then_some(lparam),
            );
            Some(0)
        }
        MCIWNDM_SETACTIVETIMER => {
            if wparam != 0 {
                set_timers(cpu, hwnd, Some(wparam), None);
            }
            Some(0)
        }
        MCIWNDM_SETINACTIVETIMER => {
            if wparam != 0 {
                set_timers(cpu, hwnd, None, Some(wparam));
            }
            Some(0)
        }
        MCIWNDM_GETACTIVETIMER => Some(timers(cpu, hwnd).0),
        MCIWNDM_GETINACTIVETIMER => Some(timers(cpu, hwnd).1),
        MCIWNDM_GET_SOURCE => get_rect(cpu, hwnd, video::MCI_DGV_PUT_SOURCE, lparam),
        MCIWNDM_PUT_SOURCE => put_rect(cpu, hwnd, video::MCI_DGV_PUT_SOURCE, lparam),
        MCIWNDM_GET_DEST => get_rect(cpu, hwnd, video::MCI_DGV_PUT_DESTINATION, lparam),
        MCIWNDM_PUT_DEST => put_rect(cpu, hwnd, video::MCI_DGV_PUT_DESTINATION, lparam),
        MCIWNDM_GETDEVICEID..=MCIWNDM_LAST | MCI_FIRST..=MCI_LAST => {
            mci::with_calls(cpu, |cpu| command(cpu, args))
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// An MCIWNDM message, or an MCI command for the device.
fn command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wparam, lparam] = args else {
        unreachable!()
    };
    let Some(i) = device(cpu, hwnd) else {
        return Some(match msg {
            // Probed on Windows 98 SE (fixtures/probe-win16-mciwnd):
            // empty MCIWnd returns 0 for device id, start, length, end,
            // close, and Win32 MCI_OPEN; empty string for position/mode.
            // A play and the palette's messages return 0 too
            // (fixtures/probe-mciwnd-palette).
            MCIWNDM_GETDEVICEID | MCIWNDM_GETSTART | MCIWNDM_GETLENGTH | MCIWNDM_GETEND
            | mci::MCI_CLOSE | mci::MCI_OPEN | mci::MCI_PLAY | MCIWNDM_GETPALETTE
            | MCIWNDM_SETPALETTE | MCIWNDM_REALIZE => 0,
            MCIWNDM_GETPOSITIONA => {
                give_text(cpu, lparam, wparam, "")?;
                0
            }
            MCIWNDM_GETMODEA => {
                give_text(cpu, lparam, wparam, "")?;
                mci::MCI_MODE_NOT_READY
            }
            MCIWNDM_GETZOOM => zoom(cpu, hwnd),
            MCIWNDM_SETZOOM => {
                set_extra(cpu, hwnd, ZOOM, lparam);
                0
            }
            MCIWNDM_OPENA => open_named(cpu, hwnd, lparam)?,
            MCIWNDM_GETDEVICEID..=MCIWNDM_LAST => {
                log_unhandled(cpu, msg);
                0
            }
            _ => mci::MCIERR_INVALID_DEVICE_ID,
        });
    };
    let mut p = Parms::default();
    Some(match msg {
        MCIWNDM_GETDEVICEID => mci::device(cpu, i).id,
        MCIWNDM_OPENA => open_named(cpu, hwnd, lparam)?,
        // 32-bit MSVFW32 ignores MCI_OPEN both when empty and when open
        // (fixtures/probe-win16-mciwnd).
        mci::MCI_OPEN => 0,
        mci::MCI_CLOSE => {
            close(cpu, hwnd);
            0
        }
        mci::MCI_PLAY | mci::MCI_STOP | mci::MCI_PAUSE | mci::MCI_RESUME => {
            mci::device_command(cpu, i, msg, 0, &mut p)
        }
        // MCIWndSeek's position: MCIWND_START, MCIWND_END or a place.
        mci::MCI_SEEK => {
            let flags = match lparam {
                MCIWND_START => mci::MCI_SEEK_TO_START,
                MCIWND_END => mci::MCI_SEEK_TO_END,
                to => {
                    p.to = to;
                    mci::MCI_TO
                }
            };
            mci::device_command(cpu, i, msg, flags, &mut p)
        }
        MCIWNDM_GETMODEA => {
            let mode =
                status(cpu, hwnd, 0, mci::MCI_STATUS_MODE).unwrap_or(mci::MCI_MODE_NOT_READY);
            let name = mci::string::constant_name(mode).unwrap_or_default();
            give_text(cpu, lparam, wparam, name)?;
            mode
        }
        MCIWNDM_GETPOSITIONA => {
            let at = status(cpu, hwnd, 0, mci::MCI_STATUS_POSITION).unwrap_or(0);
            give_text(cpu, lparam, wparam, &at.to_string())?;
            at
        }
        MCIWNDM_GETSTART => {
            status(cpu, hwnd, mci::MCI_STATUS_START, mci::MCI_STATUS_POSITION).unwrap_or(0)
        }
        MCIWNDM_GETLENGTH => status(cpu, hwnd, 0, mci::MCI_STATUS_LENGTH).unwrap_or(0),
        MCIWNDM_GETEND => {
            let start =
                status(cpu, hwnd, mci::MCI_STATUS_START, mci::MCI_STATUS_POSITION).unwrap_or(0);
            start + status(cpu, hwnd, 0, mci::MCI_STATUS_LENGTH).unwrap_or(0)
        }
        MCIWNDM_SETZOOM => {
            set_extra(cpu, hwnd, ZOOM, lparam);
            let res = autosize(cpu, hwnd);
            if res == 0 {
                put_zoomed_dest(cpu, hwnd);
            }
            res
        }
        MCIWNDM_GETZOOM => zoom(cpu, hwnd),
        MCIWNDM_SETVOLUME => {
            p.item = MCI_DGV_SETAUDIO_VOLUME;
            p.value = lparam;
            let flags = video::MCI_DGV_SETAUDIO_ITEM | MCI_DGV_SETAUDIO_VALUE;
            mci::device_command(cpu, i, video::MCI_SETAUDIO, flags, &mut p)
        }
        MCIWNDM_GETVOLUME => status(cpu, hwnd, 0, MCI_DGV_STATUS_VOLUME).unwrap_or(0),
        // A sound has no palette: MCI_DGV_STATUS_HPAL is the number of one
        // of its own items (MCI_WAVE_STATUS_AVGBYTESPERSEC).
        MCIWNDM_GETPALETTE if !is_video(cpu, i) => 0,
        MCIWNDM_SETPALETTE if !is_video(cpu, i) => mci::MCIERR_UNRECOGNIZED_COMMAND,
        MCIWNDM_GETPALETTE => status(cpu, hwnd, 0, video::MCI_DGV_STATUS_HPAL).unwrap_or(0),
        MCIWNDM_SETPALETTE => {
            p.item = video::MCI_DGV_SETVIDEO_PALHANDLE;
            p.value = wparam;
            let flags = video::MCI_DGV_SETVIDEO_ITEM | video::MCI_DGV_SETVIDEO_VALUE;
            mci::device_command(cpu, i, video::MCI_SETVIDEO, flags, &mut p)
        }
        MCIWNDM_REALIZE => {
            realize(cpu, i, wparam != 0);
            0
        }
        MCI_FIRST..=MCI_LAST => {
            log_unhandled(cpu, msg);
            mci::MCIERR_UNSUPPORTED_FUNCTION
        }
        _ => {
            log_unhandled(cpu, msg);
            0
        }
    })
}

/// Realize the device's palette in the window, in the background or not.
/// The device's error, a sound's for example, isn't told.
fn realize(cpu: &mut Cpu, i: usize, background: bool) {
    let flags = if background {
        video::MCI_DGV_REALIZE_BKGD
    } else {
        video::MCI_DGV_REALIZE_NORM
    };
    mci::device_command(cpu, i, video::MCI_REALIZE, flags, &mut Parms::default());
}

/// MCIWNDM_OPENA: open the file named at `at`. MCIWndOpenDialog's -1
/// asks for an open dialog, which this window doesn't show: it opens
/// nothing, as a cancelled dialog does, and the log says so.
fn open_named(cpu: &mut Cpu, hwnd: u32, at: u32) -> Option<u32> {
    if at == 0 {
        return Some(MCIERR_MISSING_DEVICE_NAME);
    }
    if at == u32::MAX {
        cpu.bus
            .log_string("[W32] MCIWnd: no open dialog is shown; nothing is opened");
        return Some(0);
    }
    let name = read_string(cpu, at, 260)?;
    if name.is_empty() {
        return Some(MCIERR_MISSING_DEVICE_NAME);
    }
    Some(open(cpu, hwnd, &name, false))
}

/// A message the window doesn't answer goes in the log.
fn log_unhandled(cpu: &mut Cpu, msg: u32) {
    let text = format!("[W32] MCIWnd: message {msg:04X} is unhandled; it returns 0 or an error");
    cpu.bus.log_string(&text);
}
