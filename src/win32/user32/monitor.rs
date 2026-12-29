//! Functions USER32 has from Windows 98 on (version.rs lists them, so
//! that Windows 95 doesn't): the multiple monitor functions, with the one
//! monitor the screen is, EnumDisplayDevicesA, ChangeDisplaySettingsExA,
//! AnimateWindow and GetCursorInfo (TrackMouseEvent is in track.rs), and
//! the metrics of the virtual screen. What they give follows a Windows 98
//! SE install on a 640x480 screen: the monitor's handle is the one it had
//! there, and its work area is the screen, as SPI_GETWORKAREA has it
//! here.

use super::sysparams::{change_display_settings, screen_size};
use super::window::{SW_HIDE, SW_SHOW, SW_SHOWNA, WS_VISIBLE};
use super::{
    ERROR_INVALID_PARAMETER, ERROR_INVALID_WINDOW_HANDLE, FALSE, TRUE, address_of, read_words,
    set_error, user, write_words,
};
use crate::cpu::Cpu;
use crate::win32::gdi32::Rect;
use crate::win32::task::{self, Next, Task};

/// The monitor's handle, HMONITOR.
pub const MONITOR: u32 = 0x11A2;

/// MONITOR_DEFAULTTONULL: the functions' flags, which give no monitor
/// for a place off the screen; the others give the primary one.
const MONITOR_DEFAULTTONULL: u32 = 0;
const MONITORINFOF_PRIMARY: u32 = 1;

/// MONITORINFO's size, and MONITORINFOEXA's and MONITORINFOEXW's with
/// the device's name.
const MONITORINFO: u32 = 40;
const MONITORINFOEXA: u32 = 72;
const MONITORINFOEXW: u32 = 104;

/// The display's device name.
const DEVICE: &str = "\\\\.\\Display1";

/// The screen's rectangle, which the monitor is.
fn screen(cpu: &Cpu) -> Rect {
    let (w, h) = screen_size(cpu);
    Rect::new(0, 0, w, h)
}

/// GetSystemMetrics' values Windows 98 adds: SM_XVIRTUALSCREEN to
/// SM_CYVIRTUALSCREEN, SM_CMONITORS and SM_SAMEDISPLAYFORMAT.
pub fn metric(cpu: &Cpu, index: u32) -> Option<i32> {
    let (w, h) = screen_size(cpu);
    Some(match index {
        76 | 77 => 0,
        78 => w,
        79 => h,
        80 | 81 => 1,
        _ => return None,
    })
}

/// The monitor for a place that is or isn't on the screen.
fn monitor_for(on_screen: bool, flags: u32) -> u32 {
    if on_screen || flags != MONITOR_DEFAULTTONULL {
        MONITOR
    } else {
        0
    }
}

/// MonitorFromWindow(hwnd, flags): a window is on the screen's monitor.
pub fn monitor_from_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let on = user(cpu).is_window(args[0]);
    Some(monitor_for(on, args[1]))
}

/// MonitorFromPoint(point, flags), the point by value.
pub fn monitor_from_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let on = screen(cpu).contains(args[0] as i32, args[1] as i32);
    Some(monitor_for(on, args[2]))
}

/// MonitorFromRect(rect, flags).
pub fn monitor_from_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = Rect::read(cpu, args[0]);
    let on = !r.intersect(&screen(cpu)).is_empty();
    Some(monitor_for(on, args[1]))
}

/// GetMonitorInfoA(monitor, info): the monitor's rectangle, its work
/// area and that it is the primary one, and in MONITORINFOEXA its
/// device's name. Another handle or size fails and leaves the last
/// error.
pub fn get_monitor_info_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    monitor_info(cpu, args, false)
}

/// GetMonitorInfoW(monitor, info), with MONITORINFOEXW's name.
pub fn get_monitor_info_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    monitor_info(cpu, args, true)
}

fn monitor_info(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let (monitor, info) = (args[0], args[1]);
    if monitor != MONITOR || info == 0 {
        return Some(FALSE);
    }
    let size = cpu.bus.guest_read_32(info);
    let ex = if wide { MONITORINFOEXW } else { MONITORINFOEXA };
    if size != MONITORINFO && size != ex {
        return Some(FALSE);
    }
    let r = screen(cpu);
    let rect = [r.left, r.top, r.right, r.bottom].map(|v| v as u32);
    let r = super::sysparams::work_area(cpu);
    let work = [r.left, r.top, r.right, r.bottom].map(|v| v as u32);
    let mut words = vec![size];
    words.extend(rect);
    words.extend(work);
    words.push(MONITORINFOF_PRIMARY);
    write_words(cpu, info, &words);
    if size == ex {
        let name: Vec<u8> = if wide {
            DEVICE
                .encode_utf16()
                .chain([0])
                .flat_map(|u| u.to_le_bytes())
                .collect()
        } else {
            DEVICE.bytes().chain([0]).collect()
        };
        cpu.bus.guest_write_bytes(info + MONITORINFO, &name);
    }
    Some(TRUE)
}

/// The task's kinds (its variable 0).
const ENUM_MONITORS: u32 = 0;
const ANIMATE: u32 = 1;

/// EnumDisplayMonitors(hdc, clip, proc, data): proc(monitor, hdc, rect,
/// data) for the monitor, if it shows. Without a DC the rectangle is the
/// monitor's on the screen, cut to `clip`; with one, the part of the
/// monitor the DC's visible area has, in the DC's coordinates, cut to
/// `clip`.
pub fn enum_display_monitors(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, clip, proc, data] = args else {
        unreachable!()
    };
    let mut r = screen(cpu);
    if hdc != 0 {
        // GetDCOrgEx and GetClipBox, through the stack below the
        // arguments, which nothing uses then.
        let at = cpu.esp().wrapping_sub(64) & !3;
        let dc = crate::win32::gdi32::dc::get_dc_org_ex(cpu, &[hdc, at])?;
        if dc == FALSE {
            return Some(FALSE);
        }
        let origin = read_words(cpu, at, 2);
        crate::win32::gdi32::dc::get_clip_box(cpu, &[hdc, at + 8])?;
        let visible = Rect::read(cpu, at + 8);
        r = r
            .offset(-(origin[0] as i32), -(origin[1] as i32))
            .intersect(&visible);
    }
    if clip != 0 {
        r = r.intersect(&Rect::read(cpu, clip));
    }
    if r.is_empty() {
        return Some(TRUE);
    }
    let rect = [r.left, r.top, r.right, r.bottom].map(|v| v as u32);
    let mut vars = vec![ENUM_MONITORS, proc, data, hdc];
    vars.extend(rect);
    task::start(cpu, task::MONITOR, vars, 16)
}

/// AnimateWindow(hwnd, time, flags): the window shown or hidden at once,
/// as ShowWindow does, without the animation. It fails for a window
/// that is already as it would make it.
pub fn animate_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const AW_HIDE: u32 = 0x1_0000;
    const AW_ACTIVATE: u32 = 0x2_0000;
    let (hwnd, flags) = (args[0], args[2]);
    let Some(w) = user(cpu).window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    let visible = w.style & WS_VISIBLE != 0;
    let hide = flags & AW_HIDE != 0;
    if visible != hide {
        return Some(FALSE);
    }
    let cmd = if hide {
        SW_HIDE
    } else if flags & AW_ACTIVATE != 0 {
        SW_SHOW
    } else {
        SW_SHOWNA
    };
    task::start(cpu, task::MONITOR, vec![ANIMATE, hwnd, cmd], 0)
}

/// The steps of EnumDisplayMonitors and AnimateWindow.
pub fn step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    if t.step == 1 {
        return Next::Done(TRUE);
    }
    match t.var(0) {
        ENUM_MONITORS => {
            let rect: Vec<u32> = (4..8).map(|i| t.var(i)).collect();
            write_words(cpu, t.scratch, &rect);
            Next::call(t.var(1), &[MONITOR, t.var(3), t.scratch, t.var(2)], 1)
        }
        _ => Next::call(address_of(cpu, "ShowWindow"), &[t.var(1), t.var(2)], 1),
    }
}

/// DISPLAY_DEVICEA's size, without and with DeviceID and DeviceKey.
const DISPLAY_DEVICE_OLD: u32 = 168;
const DISPLAY_DEVICE: u32 = 424;

/// A DISPLAY_DEVICEA's fields but DeviceName: DeviceString,
/// StateFlags, DeviceID and DeviceKey.
struct DisplayDevice {
    string: &'static str,
    flags: u32,
    id: &'static str,
    key: &'static str,
}

/// The display adapter, which EnumDisplayDevicesA gives with no device
/// name: DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, PRIMARY_DEVICE and
/// VGA_COMPATIBLE.
const ADAPTER: DisplayDevice = DisplayDevice {
    string: "Standard PCI Graphics Adapter (VGA)",
    flags: 0x15,
    id: "",
    key: "System\\CurrentControlSet\\Services\\Class\\Display\\0000",
};

/// The monitor on the adapter, which EnumDisplayDevicesA gives with the
/// adapter's name: Windows 98's "Default Monitor", the one it installs
/// for a monitor without Plug and Play. Windows 98 SE names it after the
/// adapter's name as the program spelled it, with "\Monitor1" after it
/// (`monitor_name`), and gives it the adapter's StateFlags: 15h, whose
/// bit 0 is DISPLAY_DEVICE_ACTIVE for a monitor.
const MONITOR_DEVICE: DisplayDevice = DisplayDevice {
    string: "Default Monitor",
    flags: 0x15,
    id: "MONITOR\\DEFAULT_MONITOR\\0001",
    key: "System\\CurrentControlSet\\Services\\Class\\Monitor\\0000",
};

/// The monitor's DeviceName for the adapter's name `adapter`, in the
/// case the program gave it.
fn monitor_name(adapter: &[u8]) -> Vec<u8> {
    [adapter, b"\\Monitor1"].concat()
}

/// EnumDisplayDevicesA(device, number, info, flags): with no device
/// name the display adapter, the only one, as number 0; with the
/// adapter's name, in any case, the monitor on it, as number 0. Any
/// other name, the monitor's too, gives FALSE. None of the failures sets
/// an error. Myth III lists the display modes only of the adapters it
/// finds a monitor on.
pub fn enum_display_devices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[device, number, info, _] = args else {
        unreachable!()
    };
    if number != 0 || info == 0 {
        return Some(FALSE);
    }
    let (found, name) = if device == 0 {
        (&ADAPTER, DEVICE.as_bytes().to_vec())
    } else {
        let name = super::bytes_at(cpu, device)?;
        if !name.eq_ignore_ascii_case(DEVICE.as_bytes()) {
            return Some(FALSE);
        }
        (&MONITOR_DEVICE, monitor_name(&name))
    };
    let size = cpu.bus.guest_read_32(info);
    if size < DISPLAY_DEVICE_OLD {
        return Some(FALSE);
    }
    let mut data = vec![0u8; DISPLAY_DEVICE as usize];
    data[..4].copy_from_slice(&size.to_le_bytes());
    // A ToadForce with a preset identity is named as the preset card's
    // driver names it, as the registry's DriverDesc has it.
    let string = match crate::win32::identity::preset(cpu) {
        Some(preset) if device == 0 => crate::dosstr::to_bytes(preset.description),
        _ => found.string.as_bytes().to_vec(),
    };
    let mut put = |at: usize, s: &[u8]| data[at..at + s.len()].copy_from_slice(s);
    put(4, &name);
    put(36, &string[..string.len().min(127)]);
    put(168, found.id.as_bytes());
    put(296, found.key.as_bytes());
    data[164..168].copy_from_slice(&found.flags.to_le_bytes());
    let len = size.min(DISPLAY_DEVICE) as usize;
    cpu.bus.guest_write_bytes(info, &data[..len]);
    Some(TRUE)
}

/// ChangeDisplaySettingsExA(device, devmode, window, flags, param):
/// ChangeDisplaySettingsA for the display adapter, named (in any case)
/// or not. As on Windows 98 SE, another name (an empty one, the
/// monitor's), a window, which must be NULL, and CDS_VIDEOPARAMETERS get
/// DISP_CHANGE_BADPARAM; `param` is not looked at.
pub fn change_display_settings_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const DISP_CHANGE_BADPARAM: u32 = -5i32 as u32;
    const CDS_VIDEOPARAMETERS: u32 = 0x20;
    let &[device, devmode, window, flags, _] = args else {
        unreachable!()
    };
    if window != 0 || flags & CDS_VIDEOPARAMETERS != 0 {
        return Some(DISP_CHANGE_BADPARAM);
    }
    if device != 0 && !super::bytes_at(cpu, device)?.eq_ignore_ascii_case(DEVICE.as_bytes()) {
        return Some(DISP_CHANGE_BADPARAM);
    }
    change_display_settings(cpu, &[devmode, flags])
}

/// GetCursorInfo(info): CURSORINFO, whether the cursor shows, its
/// handle and its place. While no cursor is set, as after
/// SetCursor(NULL), none shows. Over the bare desktop it is the arrow,
/// and GetCursor still gives the one the program set (Windows 98 SE,
/// fixtures/probe-d3d8-cursor).
pub fn get_cursor_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const CURSORINFO: u32 = 20;
    const CURSOR_SHOWING: u32 = 1;
    let info = args[0];
    if info == 0 || cpu.bus.guest_read_32(info) != CURSORINFO {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    super::init(cpu);
    let input = &cpu.bus.win32.user.input;
    let counted = super::input::display_cursor_count(&cpu.bus.win32) >= 0;
    let handle = if super::cursor::over_desktop(&cpu.bus.win32) {
        super::resource::made_system_cursor(&cpu.bus.win32.user, super::resource::IDC_ARROW)
    } else {
        input.cursor_handle
    };
    let showing = if counted && handle != 0 {
        CURSOR_SHOWING
    } else {
        0
    };
    let words = [
        CURSORINFO,
        showing,
        handle,
        input.cursor.0 as u32,
        input.cursor.1 as u32,
    ];
    write_words(cpu, info, &words);
    Some(TRUE)
}

