//! Control_RunDLL and the Display Properties dialog it opens for
//! DESK.CPL.
//!
//! A program opens a Control Panel applet with `rundll32.exe
//! shell32.dll,Control_RunDLL desk.cpl,@0,3`: the applet's file, the
//! applet in it and the page to show. Shadow of the Horned Rat runs that
//! when the desktop hasn't 256 colors, so that the player picks them and
//! starts the game again. The built-in Windows has no Control Panel
//! files, so Control_RunDLL knows DESK.CPL alone, whatever the page
//! asked for, and shows its Settings page: a dialog with the desktop's
//! colors in a list (256 Colors, High Color, and the adapter's True
//! Color) and its size. OK or Apply makes the colors picked the
//! desktop's depth at once, as Windows 98 does without a restart
//! (`sysparams::set_desktop_depth`), for the programs that run, and as
//! the `windows_color_depth` setting for those that start later. Another
//! applet's name is logged, and nothing shows.
//!
//! The dialog is made from a template in the task's scratch space, and
//! its procedure is SHELL32's DisplayDialogProc, which runs as a task of
//! its own for each message, as it calls USER32 (browse.rs does the
//! same).

use crate::config::DesktopDepth;
use crate::cpu::Cpu;
use crate::win32::screen;
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::address_of as user32;

/// Where things are in the block the dialog shares with its procedure.
const B_TEXT: u32 = 0;
const TEXT_SIZE: usize = 64;
const B_TEMPLATE: u32 = 64;
const BLOCK_SIZE: u32 = 768;

const ID_COLORS: u32 = 0x3020;
const ID_AREA: u32 = 0x3021;
const ID_APPLY: u32 = 0x3022;
const IDOK: u32 = 1;
const IDCANCEL: u32 = 2;

const WM_INITDIALOG: u32 = 0x110;
const WM_COMMAND: u32 = 0x111;
const CB_ADDSTRING: u32 = 0x143;
const CB_GETCURSEL: u32 = 0x147;
const CB_SETCURSEL: u32 = 0x14E;
const DWL_USER: u32 = 8;

/// The task's variables: which of the two it is, then their own.
const V_MODE: usize = 0;
const MODE_RUN: u32 = 0;
const MODE_PROC: u32 = 1;
// Control_RunDLL's.
const V_OWNER: usize = 1;
// The dialog procedure's.
const V_HWND: usize = 1;
const V_MSG: usize = 2;
const V_WP: usize = 3;
const V_LP: usize = 4;
const V_BLOCK: usize = 5;
const V_INDEX: usize = 6;

/// Control_RunDLL(hwnd, hinst, command, show): open the Control Panel
/// applet `command` names, `file,@applet,page`; DESK.CPL alone is here.
pub fn control_run_dll(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (owner, command) = (args[0], args[2]);
    let command = match command {
        0 => String::new(),
        at => crate::win32::user32::string_at(cpu, at).unwrap_or_default(),
    };
    if !is_display(&command) {
        cpu.bus.log_string(&format!(
            "[W32] Control_RunDLL({command:?}): the built-in Windows has no such applet"
        ));
        return Some(0);
    }
    task::start(cpu, task::DESK, vec![MODE_RUN, owner], BLOCK_SIZE)
}

/// Whether the command names DESK.CPL: its file, by itself or with a
/// path, in quotes or not, before the applet's number.
fn is_display(command: &str) -> bool {
    let file = command.split(',').next().unwrap_or("").trim();
    let file = file.trim_matches('"').trim();
    let name = file.rsplit(['\\', '/', ':']).next().unwrap_or(file);
    name.eq_ignore_ascii_case("desk.cpl") || name.eq_ignore_ascii_case("desk")
}

/// DisplayDialogProc(hwnd, message, wParam, lParam): the dialog's
/// procedure.
pub fn dialog_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, msg, wp, lp] = args[..] else {
        return Some(0);
    };
    if !matches!(msg, WM_INITDIALOG | WM_COMMAND) {
        return Some(0);
    }
    task::start(cpu, task::DESK, vec![MODE_PROC, hwnd, msg, wp, lp], 0)
}

/// The steps of both tasks.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.var(V_MODE) == MODE_RUN {
        run_step(cpu, t, value)
    } else {
        proc_step(cpu, t, value)
    }
}

/// The depths the list offers, in bits a pixel: 256 colors, High Color
/// and the adapter's True Color (24 bits a pixel on an S3 ViRGE, else
/// 32), as its display driver lists them.
fn depths(cpu: &Cpu) -> [u32; 3] {
    [8, 16, screen::true_color(cpu)]
}

/// The list's name for a depth, as Windows 98's Display Properties
/// names it.
fn depth_name(bpp: u32) -> &'static str {
    match bpp {
        8 => "256 Colors",
        16 => "High Color (16 bit)",
        24 => "True Color (24 bit)",
        _ => "True Color (32 bit)",
    }
}

/// The setting's value for a depth of the list.
fn depth_of(bpp: u32) -> DesktopDepth {
    match bpp {
        8 => DesktopDepth::Palette,
        16 => DesktopDepth::HighColor,
        24 => DesktopDepth::TrueColor24,
        _ => DesktopDepth::TrueColor32,
    }
}

/// Make the list's `index`th depth the desktop's, its own, and the one
/// later programs start with, if it isn't all three: a depth
/// ChangeDisplaySettings set becomes the own one when it is picked, so
/// the end of the program that set it keeps it, and one the settings
/// window picked for later programs gives way to it.
fn apply(cpu: &mut Cpu, index: u32) {
    let Some(&bpp) = depths(cpu).get(index as usize) else {
        return;
    };
    if screen::desktop_bpp(cpu) == bpp
        && screen::own_bpp(cpu) == bpp
        && screen::depth_bpp(cpu, cpu.bus.win32.depth) == bpp
    {
        return;
    }
    crate::win32::user32::sysparams::set_desktop_depth(cpu, depth_of(bpp));
    cpu.bus.log_string(&format!(
        "[W32] Display Properties: the desktop is now {bpp} bits a pixel"
    ));
}

fn put_string(cpu: &mut Cpu, at: u32, text: &str) {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.truncate(TEXT_SIZE - 1);
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// A UTF-16 string as a dialog template has it.
fn wide(out: &mut Vec<u8>, text: &str) {
    for c in text.encode_utf16() {
        out.extend(c.to_le_bytes());
    }
    out.extend([0, 0]);
}

/// The dialog's template: Windows 98's Settings page, its Colors list
/// and its Screen area, with OK, Cancel and Apply.
fn template() -> Vec<u8> {
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_VSCROLL: u32 = 0x0020_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const DS_MODALFRAME: u32 = 0x80;
    const DS_SETFONT: u32 = 0x40;
    const DS_CENTER: u32 = 0x800;
    const BS_DEFPUSHBUTTON: u32 = 0x1;
    const BS_GROUPBOX: u32 = 0x7;
    const CBS_DROPDOWNLIST: u32 = 0x3;
    const SS_CENTER: u32 = 0x1;
    let child = WS_CHILD | WS_VISIBLE;
    // Class atom, id, style, x, y, width, height, text.
    let items: [(u16, u32, u32, [i16; 4], &str); 7] = [
        (0x80, 0xFFFF, child | BS_GROUPBOX, [6, 6, 92, 40], "Colors"),
        (
            0x85,
            ID_COLORS,
            child | WS_VSCROLL | WS_TABSTOP | CBS_DROPDOWNLIST,
            [12, 22, 80, 60],
            "",
        ),
        (
            0x80,
            0xFFFF,
            child | BS_GROUPBOX,
            [104, 6, 92, 40],
            "Screen area",
        ),
        (0x82, ID_AREA, child | SS_CENTER, [110, 24, 80, 10], ""),
        (
            0x80,
            IDOK,
            child | WS_TABSTOP | BS_DEFPUSHBUTTON,
            [36, 56, 50, 14],
            "OK",
        ),
        (
            0x80,
            IDCANCEL,
            child | WS_TABSTOP,
            [91, 56, 50, 14],
            "Cancel",
        ),
        (
            0x80,
            ID_APPLY,
            child | WS_TABSTOP,
            [146, 56, 50, 14],
            "&Apply",
        ),
    ];
    let mut out = Vec::new();
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | DS_SETFONT | DS_CENTER;
    out.extend(style.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((items.len() as u16).to_le_bytes());
    for v in [0i16, 0, 202, 76] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0, 0, 0, 0]);
    wide(&mut out, "Display Properties");
    out.extend(8u16.to_le_bytes());
    wide(&mut out, "MS Sans Serif");
    for (class, id, style, rect, text) in items {
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out.extend(style.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        for v in rect {
            out.extend(v.to_le_bytes());
        }
        out.extend((id as u16).to_le_bytes());
        out.extend(0xFFFFu16.to_le_bytes());
        out.extend(class.to_le_bytes());
        wide(&mut out, text);
        out.extend(0u16.to_le_bytes());
    }
    out
}

fn run_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    let block = t.scratch;
    match t.step {
        0 => {
            let template = template();
            debug_assert!(B_TEMPLATE as usize + template.len() <= BLOCK_SIZE as usize);
            cpu.bus.guest_write_bytes(block + B_TEMPLATE, &template);
            let proc = super::address_of("DisplayDialogProc");
            let args = [0, block + B_TEMPLATE, t.var(V_OWNER), proc, block];
            Next::call(user32(cpu, "DialogBoxIndirectParamA"), &args, 1)
        }
        _ => Next::Done(0),
    }
}

fn send_colors(cpu: &Cpu, t: &Task, msg: u32, wp: u32, lp: u32, step: u16) -> Next {
    let args = [t.var(V_HWND), ID_COLORS, msg, wp, lp];
    Next::call(user32(cpu, "SendDlgItemMessageA"), &args, step)
}

fn proc_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (hwnd, msg, wp, lp) = (t.var(V_HWND), t.var(V_MSG), t.var(V_WP), t.var(V_LP));
    let block = t.var(V_BLOCK);
    match t.step {
        0 => {
            if msg == WM_INITDIALOG {
                t.set(V_BLOCK, lp);
                let args = [hwnd, DWL_USER, lp];
                return Next::call(user32(cpu, "SetWindowLongA"), &args, 10);
            }
            Next::call(user32(cpu, "GetWindowLongA"), &[hwnd, DWL_USER], 1)
        }
        1 => {
            t.set(V_BLOCK, value);
            if value == 0 || msg != WM_COMMAND {
                return Next::Done(0);
            }
            match wp & 0xFFFF {
                IDOK => send_colors(cpu, t, CB_GETCURSEL, 0, 0, 30),
                ID_APPLY => send_colors(cpu, t, CB_GETCURSEL, 0, 0, 40),
                IDCANCEL => Next::call(user32(cpu, "EndDialog"), &[hwnd, 2], 99),
                _ => Next::Done(0),
            }
        }
        // WM_INITDIALOG: the screen area, the colors, the one now.
        10 => {
            let d = screen::desktop(cpu);
            let area = format!("{} by {} pixels", d.width, d.height);
            put_string(cpu, block + B_TEXT, &area);
            let args = [hwnd, ID_AREA, block + B_TEXT];
            t.set(V_INDEX, 0);
            Next::call(user32(cpu, "SetDlgItemTextA"), &args, 11)
        }
        11 => {
            let i = t.var(V_INDEX) as usize;
            let list = depths(cpu);
            let Some(&bpp) = list.get(i) else {
                let now = screen::desktop_bpp(cpu);
                let current = list.iter().position(|&b| b == now).unwrap_or(0);
                return send_colors(cpu, t, CB_SETCURSEL, current as u32, 0, 99);
            };
            put_string(cpu, block + B_TEXT, depth_name(bpp));
            t.set(V_INDEX, i as u32 + 1);
            send_colors(cpu, t, CB_ADDSTRING, 0, block + B_TEXT, 11)
        }
        // OK: the colors picked, then the dialog ends.
        30 => {
            apply(cpu, value);
            Next::call(user32(cpu, "EndDialog"), &[hwnd, 1], 99)
        }
        // Apply: the colors picked, and the dialog stays.
        40 => {
            apply(cpu, value);
            Next::Done(1)
        }
        99 => Next::Done(1),
        _ => Next::Done(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_names_desk_cpl() {
        assert!(is_display("desk.cpl,@0,3"));
        assert!(is_display("DESK.CPL"));
        assert!(is_display("\"C:\\WINDOWS\\SYSTEM\\desk.cpl\",@0"));
        assert!(is_display("desk,@0,3"));
        assert!(!is_display("main.cpl,@1"));
        assert!(!is_display(""));
    }

    #[test]
    fn the_colors_picked_become_the_desktops_depth() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        assert_eq!(screen::desktop_bpp(&cpu), 32);
        // 256 Colors, the list's first.
        apply(&mut cpu, 0);
        assert_eq!(screen::desktop_bpp(&cpu), 8);
        assert!(crate::win32::version::palette_desktop(&cpu));
        // The setting too, so a program that starts later has it.
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::Palette);
        // High Color, then True Color.
        apply(&mut cpu, 1);
        assert_eq!(screen::desktop_bpp(&cpu), 16);
        apply(&mut cpu, 2);
        assert_eq!(screen::desktop_bpp(&cpu), 32);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::TrueColor32);
        // No entry: nothing changes.
        apply(&mut cpu, u32::MAX);
        assert_eq!(screen::desktop_bpp(&cpu), 32);
    }

    /// The depth the desktop has now, picked while the settings window
    /// has another one for later programs: that one gives way, and the
    /// frontend's setting is told.
    #[test]
    fn the_desktops_depth_picked_replaces_a_later_one() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        assert_eq!(screen::desktop_bpp(&cpu), 32);
        cpu.bus.win32.depth = DesktopDepth::Palette;
        assert_eq!(screen::desktop_bpp(&cpu), 32);
        apply(&mut cpu, 2);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::TrueColor32);
        assert!(cpu.bus.win32_depth_changed);
    }

    #[test]
    fn the_template_fits_its_block() {
        assert!(B_TEMPLATE as usize + template().len() <= BLOCK_SIZE as usize);
    }
}
