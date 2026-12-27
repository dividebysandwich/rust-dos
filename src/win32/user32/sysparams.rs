//! The system's metrics, colors and parameters, as Windows 95 has them
//! with its standard color scheme, and the display's mode, which the
//! screen's size follows.
//!
//! The screen is as large as the display mode: the desktop's, its own size
//! (`windows_resolution`, by default 800x600 under Windows 95, 98 and 98
//! SE) unless ChangeDisplaySettings set another, or the one DirectDraw set
//! while it has the display. GetSystemMetrics, the desktop window, the
//! monitor, the cursor's range and the rest take their size from
//! `screen_size`. A change of the mode (`set_display_mode`, DirectDraw's
//! SetDisplayMode and RestoreDisplayMode, the end of the process that set
//! it) resizes the desktop window, keeps the cursor on the screen and tells
//! the top-level windows with WM_DISPLAYCHANGE (`display_changed`).

use super::{FALSE, TRUE, read_words, user, write_words};
use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Brush, Kind};
use crate::win32::screen;

pub const WM_DISPLAYCHANGE: u32 = 0x007E;

/// ChangeDisplaySettings' results.
pub const DISP_CHANGE_SUCCESSFUL: u32 = 0;
pub const DISP_CHANGE_BADMODE: u32 = -2i32 as u32;

/// The display's mode: width, height and bits a pixel. While DirectDraw,
/// or Glide on a Banshee or Voodoo3, has set a mode it is that one; else
/// the desktop's, which ChangeDisplaySettings may have changed
/// (`set_display_mode`).
pub fn display_mode(cpu: &Cpu) -> (u32, u32, u32) {
    crate::win32::ddraw::display::screen_mode(cpu).unwrap_or_else(|| {
        let d = screen::desktop(cpu);
        (d.width, d.height, d.bpp)
    })
}

/// The work area: the part of the screen that maximized windows and
/// the cascade of CW_USEDEFAULT windows use, as SPI_GETWORKAREA and
/// GetMonitorInfo give it. The built-in Windows has no taskbar, so it is
/// the whole screen.
pub fn work_area(cpu: &Cpu) -> super::Rect {
    let (w, h) = screen_size(cpu);
    super::Rect::new(0, 0, w, h)
}

/// The screen's size, the display mode's (`display_mode`): what
/// GetSystemMetrics(SM_CXSCREEN) and SM_CYSCREEN give, the desktop
/// window's and the monitor's size, and where the cursor can go.
pub fn screen_size(cpu: &Cpu) -> (i32, i32) {
    let (w, h, _) = display_mode(cpu);
    (w as i32, h as i32)
}

/// The modes EnumDisplaySettings lists, as width, height and bits a
/// pixel. Like DirectDraw, they use the display driver's list. The
/// desktop's own mode is one of these. On a Voodoo3 they are DirectDraw's
/// from 640x480 up without the 720 wide ones, as Windows 98 SE lists them
/// (fixtures/probe-display-modes). It also lists 640x480 in 16 colours,
/// which isn't here.
pub fn display_modes(cpu: &Cpu) -> Vec<(u32, u32, u32)> {
    if screen::is_voodoo3(cpu) {
        let mut modes = screen::voodoo3_modes();
        modes.retain(|&(w, h, _)| h >= 480 && w != 720);
        return modes;
    }
    screen::modes_at_sizes(cpu, &screen::DESKTOP_SIZES)
}

/// Whether ChangeDisplaySettings sets the mode `w` x `h` x `bpp`: one of
/// `display_modes`, or on a Voodoo3 any that its DirectDraw offers. On
/// Windows 98 SE it set 320x240, 400x300 and 512x384 at 16 bits there,
/// which EnumDisplaySettings doesn't list (fixtures/probe-display-modes).
fn settable(cpu: &Cpu, mode: (u32, u32, u32)) -> bool {
    display_modes(cpu).contains(&mode)
        || screen::is_voodoo3(cpu) && screen::voodoo3_modes().contains(&mode)
}

/// Set the desktop's display mode, as ChangeDisplaySettings does, for
/// the running process: `mode` is width, height and bits a pixel, one
/// of `display_modes`, and None gives the desktop's own mode back.
/// DISP_CHANGE_SUCCESSFUL, or DISP_CHANGE_BADMODE for a mode there
/// isn't, and nothing changes.
///
/// The desktop takes the size and the depth (`set_desktop_mode_for`):
/// the adapter is set to them at once if the desktop is on the screen
/// and DirectDraw doesn't have the display, and the windows paint again
/// (`paint::redraw_after_mode`); else when the desktop next shows. Unless
/// DirectDraw has the display, its surfaces in video memory are lost. GDI
/// draws at the new depth, as Windows 98 changes it without a restart:
/// Zoombinis Logical Journey sets 16 bits a pixel this way and refuses to
/// run when GetDeviceCaps still says 32. The screen's size and the metrics
/// follow, and the windows are told (`display_changed`). The process's
/// end gives the desktop's own mode back (`process_ended`).
pub fn set_display_mode(cpu: &mut Cpu, mode: Option<(u32, u32, u32)>) -> u32 {
    if mode.is_some_and(|m| !settable(cpu, m)) {
        return DISP_CHANGE_BADMODE;
    }
    let old = display_mode(cpu);
    let before = screen::desktop(cpu);
    let pid = super::current_pid(cpu);
    screen::set_desktop_mode_for(cpu, mode, pid);
    let bpp = screen::desktop_bpp(cpu);
    if bpp != before.bpp {
        cpu.bus.log_string(&format!(
            "[W32] ChangeDisplaySettings: the desktop is now {bpp} bits a pixel"
        ));
    }
    display_changed(cpu, old);
    if screen::desktop(cpu) != before {
        crate::win32::ddraw::display::desktop_changed(cpu);
        if user(cpu).desktop && !crate::win32::ddraw::owns_display(cpu) {
            super::paint::restore_desktop(cpu);
        }
    }
    DISP_CHANGE_SUCCESSFUL
}

/// Make `depth` the desktop's depth, as Display Properties does when the
/// user picks other colors: for the programs that run now, and as the
/// `windows_color_depth` setting for those that start later in this run,
/// which the frontend takes over (`Bus::win32_depth_changed`): the settings
/// window shows it, and saves it if asked to. The windows are told and the
/// desktop is set and painted again, as by `set_display_mode`.
pub fn set_desktop_depth(cpu: &mut Cpu, depth: crate::config::DesktopDepth) {
    let old = display_mode(cpu);
    let before = screen::desktop(cpu);
    screen::set_own_depth(cpu, depth);
    cpu.bus.win32_depth_changed = true;
    display_changed(cpu, old);
    if screen::desktop(cpu) != before {
        crate::win32::ddraw::display::desktop_changed(cpu);
        if user(cpu).desktop && !crate::win32::ddraw::owns_display(cpu) {
            super::paint::restore_desktop(cpu);
        }
    }
}

/// The display's mode may have changed from `old` (`display_mode`). If
/// it has, the desktop window takes the new size, the cursor stays on
/// the screen and ClipCursor's rectangle goes (`input::screen_changed`),
/// minimized windows stay on it (`window::keep_minimized_on_screen`), and
/// each top-level window gets WM_DISPLAYCHANGE with the bits a pixel and
/// the size. A mode of more than 256 colours ends what GDI keeps for one of
/// 256 (`gdi32::palette::display_left_palette`).
///
/// Within a program's call that changes the mode (`holding_notice`) the
/// message waits until the call sends it (`send_notice`), as Windows 98
/// SE's ChangeDisplaySettings, SetDisplayMode and RestoreDisplayMode do
/// before they return (fixtures/probe-display-change-sent). Else, as
/// when a process ends, it is posted.
pub fn display_changed(cpu: &mut Cpu, old: (u32, u32, u32)) {
    let mode = display_mode(cpu);
    if mode == old {
        return;
    }
    if old.2 == 8 && mode.2 != 8 {
        crate::win32::gdi32::palette::display_left_palette(cpu);
    }
    let (w, h) = (mode.0 as i32, mode.1 as i32);
    if let Some(d) = user(cpu).window_mut(super::DESKTOP) {
        d.rect = super::Rect::new(0, 0, w, h);
        d.client = d.rect;
    }
    super::input::screen_changed(cpu);
    let before = (old.0 as i32, old.1 as i32);
    super::window::keep_minimized_on_screen(cpu, before, (w, h));
    let (wparam, lparam) = (mode.2, super::make_long(w, h));
    if let Some(held) = &mut user(cpu).display_notice {
        *held = Some((wparam, lparam));
        return;
    }
    let broadcast = super::message::HWND_BROADCAST;
    super::message::post_message(cpu, &[broadcast, WM_DISPLAYCHANGE, wparam, lparam]);
}

/// Run `f`, the part of a program's call that changes the display's
/// mode, holding back the WM_DISPLAYCHANGE of `display_changed`: `f`'s
/// result, and the message's wParam and lParam if the mode changed, for
/// `send_notice` at the call's end.
pub fn holding_notice<R>(cpu: &mut Cpu, f: impl FnOnce(&mut Cpu) -> R) -> (R, Option<(u32, u32)>) {
    let outer = user(cpu).display_notice.replace(None);
    let result = f(cpu);
    let notice = std::mem::replace(&mut user(cpu).display_notice, outer).flatten();
    (result, notice)
}

/// The end of a program's call that changed the display's mode, which
/// returns 0 (DISP_CHANGE_SUCCESSFUL or DD_OK): WM_DISPLAYCHANGE goes to
/// the top-level windows with `notice`'s wParam and lParam, if
/// `holding_notice` gave one, as SendNotifyMessage sends it to the
/// broadcast address (`message::notify_all`). On Windows 98 SE the
/// windows of the calling thread get it before the call returns, and
/// other threads' windows when they next get messages
/// (fixtures/probe-display-change-sent). A Fork in the Tale stops its
/// intro film when it gets the message, so one that came after the
/// first frames, as a posted one did, ended the film at once.
pub fn send_notice(cpu: &mut Cpu, notice: Option<(u32, u32)>) -> Option<u32> {
    match notice {
        Some((wparam, lparam)) => super::message::notify_all(cpu, WM_DISPLAYCHANGE, wparam, lparam),
        None => Some(0),
    }
}

/// The process `pid` ended: a desktop mode it set is given back.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    if screen::desktop_size_owner(cpu) == Some(pid) {
        set_display_mode(cpu, None);
    }
}

/// GetSystemMetrics' value of `index` on the screen as it is now.
pub fn screen_metric(cpu: &Cpu, index: u32) -> i32 {
    let (w, h) = screen_size(cpu);
    match index {
        0 | 16 => w,
        1 => h,
        17 => h - 19,
        59 => w + 12,
        60 => h + 12,
        61 => w + 8,
        62 => h + 8,
        // SM_DBCSENABLED (fixtures/probe-winnls).
        42 => crate::win32::nls::ansi(cpu).dbcs().is_some() as i32,
        _ => metric(index),
    }
}

/// GetSystemMetrics' value of `index`, of the metrics that don't depend
/// on the screen's size: SM_CXSCREEN, SM_CYSCREEN and the full-screen,
/// maximized and largest window sizes come from `screen_metric`.
pub fn metric(index: u32) -> i32 {
    match index {
        2 | 3 => 16,
        4 => 19,
        5 | 6 => 1,
        7 | 8 => 3,
        9 | 10 => 16,
        11..=14 => 32,
        15 => 19,
        19 => 1,
        20 | 21 => 16,
        28 => 112,
        29 => 27,
        30 | 31 => 18,
        32 | 33 => 4,
        34 => 112,
        35 => 27,
        36 | 37 => 4,
        38 | 39 => 75,
        43 => 2,
        45 | 46 => 2,
        47 => 160,
        48 => 24,
        49 | 50 => 16,
        51 => 15,
        52 | 53 => 13,
        54 | 55 => 18,
        56 => 8,
        57 => 160,
        58 => 24,
        68 | 69 => 2,
        71 | 72 => 13,
        _ => 0,
    }
}

/// GetSystemMetrics(index).
/// Windows 98 adds the virtual screen's and the monitors' (monitor.rs).
pub fn get_system_metrics(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if crate::win32::version::is_98(cpu)
        && let Some(value) = super::monitor::metric(cpu, args[0])
    {
        return Some(value as u32);
    }
    Some(screen_metric(cpu, args[0]) as u32)
}

/// The standard scheme's colors, by COLOR_ index.
const COLORS: [u32; 25] = [
    0xC0C0C0, 0x808000, 0x800000, 0x808080, 0xC0C0C0, 0xFFFFFF, 0x000000, 0x000000, 0x000000,
    0xFFFFFF, 0xC0C0C0, 0xC0C0C0, 0x808080, 0x800000, 0xFFFFFF, 0xC0C0C0, 0x808080, 0x808080,
    0x000000, 0xC0C0C0, 0xFFFFFF, 0x000000, 0xC0C0C0, 0x000000, 0xE1FFFF,
];

pub const COLOR_SCROLLBAR: u32 = 0;
pub const COLOR_BACKGROUND: u32 = 1;
pub const COLOR_ACTIVECAPTION: u32 = 2;
pub const COLOR_INACTIVECAPTION: u32 = 3;
pub const COLOR_MENU: u32 = 4;
pub const COLOR_WINDOW: u32 = 5;
pub const COLOR_WINDOWFRAME: u32 = 6;
pub const COLOR_MENUTEXT: u32 = 7;
pub const COLOR_WINDOWTEXT: u32 = 8;
pub const COLOR_CAPTIONTEXT: u32 = 9;
pub const COLOR_ACTIVEBORDER: u32 = 10;
pub const COLOR_APPWORKSPACE: u32 = 12;
pub const COLOR_HIGHLIGHT: u32 = 13;
pub const COLOR_HIGHLIGHTTEXT: u32 = 14;
pub const COLOR_BTNFACE: u32 = 15;
pub const COLOR_BTNSHADOW: u32 = 16;
pub const COLOR_GRAYTEXT: u32 = 17;
pub const COLOR_BTNTEXT: u32 = 18;
pub const COLOR_INACTIVECAPTIONTEXT: u32 = 19;
pub const COLOR_BTNHIGHLIGHT: u32 = 20;
pub const COLOR_3DDKSHADOW: u32 = 21;
pub const COLOR_3DLIGHT: u32 = 22;
pub const COLOR_INFOTEXT: u32 = 23;
pub const COLOR_INFOBK: u32 = 24;

/// The colors and their brushes, made when USER starts. The brushes
/// are GDI's own, which DeleteObject leaves.
pub fn init_colors(cpu: &mut Cpu) {
    gdi32::init(cpu);
    let mut brushes = Vec::with_capacity(COLORS.len());
    for &color in &COLORS {
        brushes.push(gdi32::add_stock(
            cpu,
            Kind::Brush {
                brush: Brush {
                    style: gdi32::BS_SOLID,
                    color,
                    ..Brush::default()
                },
            },
        ));
    }
    let state = user(cpu);
    state.colors = COLORS.to_vec();
    state.color_brushes = brushes;
}

/// GetSysColor(index).
pub fn get_sys_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    Some(user(cpu).color(args[0]))
}

/// GetSysColorBrush(index).
pub fn get_sys_color_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    Some(brush(cpu, args[0]))
}

/// The brush of the color `index`, or 0.
pub fn brush(cpu: &mut Cpu, index: u32) -> u32 {
    let state = user(cpu);
    if index as usize >= state.colors.len() {
        return 0;
    }
    state
        .color_brushes
        .get(index as usize)
        .copied()
        .unwrap_or(0)
}

/// Windows' 50% gray brush: an 8 by 8 monochrome checkerboard, rows of
/// 55h and AAh, that draws in the DC's text and background colors.
/// Windows 98 paints a scroll bar's track with it (`control_color`),
/// and GrayString grays with it. It is GDI's own, as the colors'
/// brushes are, and follows them in `color_brushes`, made at its first
/// use. 0 while GDI's table is full, and the next call tries again.
pub fn gray_brush(cpu: &mut Cpu) -> u32 {
    let at = user(cpu).colors.len();
    if let Some(&brush) = user(cpu).color_brushes.get(at) {
        return brush;
    }
    // The pattern is made here, with no bitmap of the running program's
    // to make it from: a 0 bit draws the text color, a 1 the background.
    // Row 0 is 55h, so its first pixel is 0, and each row is the one
    // above it shifted by a pixel.
    let pattern = gdi32::Pattern {
        width: 8,
        height: 8,
        pixels: (0..64u32).map(|i| (i % 8 + i / 8) & 1).collect(),
        mono: true,
    };
    let brush = gdi32::add_stock(
        cpu,
        Kind::Brush {
            brush: Brush {
                style: gdi32::BS_PATTERN,
                pattern: Some(pattern),
                ..Brush::default()
            },
        },
    );
    if brush == 0 {
        return 0;
    }
    let state = user(cpu);
    state.color_brushes.truncate(at);
    state.color_brushes.push(brush);
    brush
}

/// SetSysColors(count, indices, colors): the whole system's colors, which
/// stay when the program ends (fixtures/probe-win16-sys-colors).
pub fn set_sys_colors(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::init(cpu);
    let count = args[0] as usize;
    let indices = read_words(cpu, args[1], count);
    let colors = read_words(cpu, args[2], count);
    if cpu.bus.guest_faulted() {
        return None;
    }
    change_sys_colors(cpu, &indices, &colors);
    super::message::sys_colors_changed(cpu)
}

/// The system colors `indices` become `colors`, their brushes too, and the
/// desktop is drawn again.
pub(crate) fn change_sys_colors(cpu: &mut Cpu, indices: &[u32], colors: &[u32]) {
    super::init(cpu);
    for (&i, &c) in indices.iter().zip(colors) {
        let c = gdi32::in_default_palette(c);
        let i = i as usize;
        let state = user(cpu);
        if i >= state.colors.len() {
            continue;
        }
        state.colors[i] = c;
        let handle = state.color_brushes[i];
        if let Some(gdi32::Object {
            kind: Kind::Brush { brush },
            ..
        }) = gdi32::gdi(cpu).get_mut(handle)
        {
            brush.color = c;
        }
    }
    if user(cpu).desktop {
        super::paint::redraw_screen(cpu);
    }
}

/// The LOGFONTA of the screen's 8-point MS Sans Serif, bold or not, in
/// the system locale's character set. A Japanese Windows 98 SE has 9-point
/// MS UI Gothic, never bold, for its captions, menus, messages and icons
/// (fixtures/probe-japanese-faces).
pub fn sans_serif(cpu: &Cpu, bold: bool) -> Vec<u8> {
    let weight = if bold { 700 } else { 400 };
    let charset = crate::win32::nls::current(cpu).charset;
    if charset == crate::win32::nls::SHIFTJIS_CHARSET {
        return gdi32::font::logfont(-12, 0, 400, charset, 0, "MS UI Gothic");
    }
    gdi32::font::logfont(-11, 0, weight, charset, 0x22, "MS Sans Serif")
}

/// Write `value` to `at` as a 32-bit number.
fn put(cpu: &mut Cpu, at: u32, value: u32) -> u32 {
    if at == 0 {
        return FALSE;
    }
    cpu.bus.guest_write_32(at, value);
    TRUE
}

/// The value SystemParametersInfoA set for `action`, or `default`.
pub(super) fn param(cpu: &mut Cpu, action: u32, default: u32) -> u32 {
    user(cpu)
        .params
        .iter()
        .find(|p| p.0 == action)
        .map_or(default, |p| p.1)
}

fn set_param(cpu: &mut Cpu, action: u32, value: u32) {
    let params = &mut user(cpu).params;
    match params.iter_mut().find(|p| p.0 == action) {
        Some(p) => p.1 = value,
        None => params.push((action, value)),
    }
}

/// Program the keyboard's typematic rate and delay with Windows' keyboard
/// speed (0-31: 2 to 30 a second, rate 1Fh to 00h) and delay (0-3: 250
/// ms to 1 s), as Windows' keyboard driver does when it starts and when
/// SPI_SETKEYBOARDSPEED or SPI_SETKEYBOARDDELAY changes them. Windows'
/// defaults, 31 and 1, repeat a held key 30 times a second after 500 ms.
pub fn program_keyboard(cpu: &mut Cpu) {
    let speed = param(cpu, 11, 31).min(31) as u8;
    let delay = param(cpu, 23, 1).min(3) as u8;
    cpu.bus.kbc.typematic = delay << 5 | (31 - speed);
}

/// The registry key Windows 95 and 98 keep the keyboard's speed and
/// delay in, under HKEY_CURRENT_USER, as strings.
const KEYBOARD_KEY: &str = r"Control Panel\Keyboard";

/// The keyboard's speed and delay as SPI_SETKEYBOARDSPEED (11) and
/// SPI_SETKEYBOARDDELAY (23) keep them, by their names in the registry
/// and in WIN.INI, and the largest value each SET action takes. Only
/// the speed has one: Wine's SPI_SETKEYBOARDSPEED takes a value over 31
/// as 31, its SPI_SETKEYBOARDDELAY keeps any value, and
/// SPI_GETKEYBOARDDELAY gives it back. `program_keyboard` gives the
/// keyboard at most 3 either way.
const KEYBOARD_SETTINGS: [(u32, &str, u32); 2] =
    [(11, "KeyboardSpeed", 31), (23, "KeyboardDelay", u32::MAX)];

/// Windows starts: the keyboard's speed and delay the user chose, which
/// `program_keyboard` then gives the keyboard. Windows 95 and 98 read
/// them from `HKEY_CURRENT_USER\Control Panel\Keyboard`, Windows 3.1
/// from WIN.INI's `[windows]` section. Windows 95's setup moves the
/// WIN.INI values into the registry; here nothing does, so a value the
/// registry doesn't have comes from WIN.INI, where a Windows 3.1 setup
/// put it, and then Windows' default. WIN.INI's values are read with
/// GetProfileInt, as Windows 98 SE reads them, hexadecimal included
/// (fixtures/probe-profile-int); the registry's as Wine reads them, the
/// digits at the start (wcstol), so text with none is 0. Both are kept
/// as they are, out of range or not, as Wine keeps the registry's:
/// SPI_GETKEYBOARDSPEED and SPI_GETKEYBOARDDELAY give them back, and
/// `program_keyboard` takes a value over the largest as the largest.
pub fn read_keyboard_settings(cpu: &mut Cpu) {
    let hkcu = crate::win32::registry::HKEY_CURRENT_USER;
    let registry = crate::win32::registry::string_values(cpu, &[(hkcu, KEYBOARD_KEY)]);
    let registry = registry.into_iter().next().unwrap_or_default();
    for (action, name, _) in KEYBOARD_SETTINGS {
        let stored = registry
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, text)| {
                let text = crate::dosstr::to_bytes(text.trim_start());
                leading_decimal(&text)
            });
        let value = stored.or_else(|| {
            let key = name.as_bytes();
            crate::win32::kernel32::profile_number(cpu, b"WIN.INI", b"windows", key)
        });
        match value {
            Some(value) => set_param(cpu, action, value),
            None => user(cpu).params.retain(|p| p.0 != action),
        }
    }
}

/// The number at the start of a registry value's text: an optional '-'
/// and decimal digits, in 32 bits; 0 if there are none. Wine reads the
/// value with wcstol in base 10, which also takes a '+' and stops at
/// the 32-bit limits; this does neither.
fn leading_decimal(text: &[u8]) -> u32 {
    let (negative, digits) = match text.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, text),
    };
    let n = digits
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .fold(0u32, |n, &d| n.wrapping_mul(10).wrapping_add((d - b'0') as u32));
    if negative { n.wrapping_neg() } else { n }
}

/// SPI_SETKEYBOARDSPEED or SPI_SETKEYBOARDDELAY (`action`) set the
/// keyboard's speed or delay to `ui`, taking a speed over 31 as 31, and
/// the keyboard repeats at the new rate. With
/// SPIF_UPDATEINIFILE in `flags`, the value goes into the registry,
/// where Windows 95 and 98 keep it and `read_keyboard_settings` finds
/// it at the next start.
fn set_keyboard_setting(cpu: &mut Cpu, action: u32, ui: u32, flags: u32) {
    let Some(&(_, name, max)) = KEYBOARD_SETTINGS.iter().find(|s| s.0 == action) else {
        return;
    };
    let value = ui.min(max);
    set_param(cpu, action, value);
    program_keyboard(cpu);
    if flags & SPIF_UPDATEINIFILE != 0 {
        let hkcu = crate::win32::registry::HKEY_CURRENT_USER;
        let text = value.to_string();
        crate::win32::registry::set_string_now(cpu, hkcu, KEYBOARD_KEY, name, &text);
    }
}

/// SystemParametersInfo's flag that writes a SET action's value to where
/// Windows reads it from when it starts.
const SPIF_UPDATEINIFILE: u32 = 1;

/// SystemParametersInfoA(action, ui, pv, flags).
pub fn system_parameters_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (action, ui, pv) = (args[0], args[1], args[2]);
    let result = match action {
        // The GET actions whose value a SET action keeps: SPI_GETBEEP,
        // SPI_GETKEYBOARDSPEED, SPI_GETKEYBOARDDELAY,
        // SPI_GETDRAGFULLWINDOWS, SPI_GETSHOWSOUNDS, SPI_GETMENUSHOWDELAY.
        1 => {
            let v = param(cpu, 2, TRUE);
            put(cpu, pv, v)
        }
        10 => {
            let v = param(cpu, 11, 31);
            put(cpu, pv, v)
        }
        // SPI_GETSCREENSAVETIMEOUT, SPI_SETSCREENSAVETIMEOUT,
        // SPI_GETSCREENSAVEACTIVE and SPI_SETSCREENSAVEACTIVE: the screen
        // saver's settings, which USER read from WIN.INI when it started
        // and its timer uses (saver.rs).
        14 | 16 => {
            super::init(cpu);
            let input = &user(cpu).input;
            let v = if action == 14 {
                input.saver_timeout
            } else {
                input.saver_active as u32
            };
            put(cpu, pv, v)
        }
        15 | 17 => {
            super::init(cpu);
            let input = &mut user(cpu).input;
            if action == 15 {
                input.saver_timeout = ui;
            } else {
                input.saver_active = ui != 0;
            }
            super::saver::settings_changed(cpu);
            TRUE
        }
        22 => {
            let v = param(cpu, 23, 1);
            put(cpu, pv, v)
        }
        38 => {
            let v = param(cpu, 37, FALSE);
            put(cpu, pv, v)
        }
        56 => {
            let v = param(cpu, 57, FALSE);
            put(cpu, pv, v)
        }
        106 => {
            let v = param(cpu, 107, 400);
            put(cpu, pv, v)
        }
        2 | 37 | 57 | 107 => {
            set_param(cpu, action, ui);
            TRUE
        }
        // SPI_SETKEYBOARDSPEED and SPI_SETKEYBOARDDELAY: the keyboard
        // repeats at the new rate, and with SPIF_UPDATEINIFILE the
        // registry keeps it for the next start.
        11 | 23 => {
            set_keyboard_setting(cpu, action, ui, args[3]);
            TRUE
        }
        // SPI_GETMOUSEHOVERWIDTH, SPI_GETMOUSEHOVERHEIGHT and
        // SPI_GETMOUSEHOVERTIME, and their SET actions: TrackMouseEvent's
        // hover rectangle and time (track.rs), from Windows 98 on.
        98 | 100 | 102 if crate::win32::version::is_98(cpu) => {
            let (width, height, time) = super::track::hover_metrics(cpu);
            let v = match action {
                98 => width,
                100 => height,
                _ => time,
            };
            put(cpu, pv, v)
        }
        99 | 101 | 103 if crate::win32::version::is_98(cpu) => {
            set_param(cpu, action, ui);
            TRUE
        }
        // SPI_GETMOUSE: the thresholds and speed.
        3 => {
            if pv == 0 {
                FALSE
            } else {
                write_words(cpu, pv, &[6, 10, 1]);
                TRUE
            }
        }
        // SPI_GETBORDER.
        5 => put(cpu, pv, 1),
        // SPI_ICONHORIZONTALSPACING and SPI_ICONVERTICALSPACING: the
        // spacing, written when `pv` is given.
        13 | 24 => {
            if pv != 0 {
                cpu.bus.guest_write_32(pv, 75);
            }
            TRUE
        }
        // SPI_GETICONTITLEWRAP, SPI_GETFASTTASKSWITCH.
        25 | 35 => put(cpu, pv, TRUE),
        // SPI_GETMENUDROPALIGNMENT, SPI_GETKEYBOARDPREF,
        // SPI_GETSCREENREADER, SPI_GETFONTSMOOTHING,
        // SPI_GETLOWPOWERACTIVE, SPI_GETPOWEROFFACTIVE,
        // SPI_GETMOUSETRAILS.
        27 | 68 | 70 | 74 | 83 | 84 | 94 => put(cpu, pv, 0),
        // SPI_GETICONTITLELOGFONT.
        31 => {
            if pv == 0 {
                FALSE
            } else {
                cpu.bus.guest_write_bytes(pv, &sans_serif(cpu, false));
                TRUE
            }
        }
        // SPI_GETNONCLIENTMETRICS.
        41 => {
            if pv == 0 || cpu.bus.guest_read_32(pv) != 340 {
                FALSE
            } else {
                let mut b = Vec::with_capacity(340);
                for v in [340u32, 1, 16, 16, 18, 18] {
                    b.extend_from_slice(&v.to_le_bytes());
                }
                b.extend_from_slice(&sans_serif(cpu, true));
                for v in [13u32, 15] {
                    b.extend_from_slice(&v.to_le_bytes());
                }
                b.extend_from_slice(&sans_serif(cpu, true));
                for v in [18u32, 18] {
                    b.extend_from_slice(&v.to_le_bytes());
                }
                for _ in 0..3 {
                    b.extend_from_slice(&sans_serif(cpu, false));
                }
                cpu.bus.guest_write_bytes(pv, &b);
                TRUE
            }
        }
        // SPI_GETMINIMIZEDMETRICS.
        43 => {
            if pv == 0 || cpu.bus.guest_read_32(pv) != 20 {
                FALSE
            } else {
                write_words(cpu, pv, &[20, 160, 0, 0, 8]);
                TRUE
            }
        }
        // SPI_GETICONMETRICS.
        45 => {
            if pv == 0 || cpu.bus.guest_read_32(pv) != 76 {
                FALSE
            } else {
                write_words(cpu, pv, &[76, 75, 75, 1]);
                cpu.bus.guest_write_bytes(pv + 16, &sans_serif(cpu, false));
                TRUE
            }
        }
        // SPI_SETWORKAREA, SPI_GETWORKAREA.
        47 => TRUE,
        48 => {
            if pv == 0 {
                FALSE
            } else {
                let r = work_area(cpu);
                let rect = [r.left, r.top, r.right, r.bottom].map(|v| v as u32);
                write_words(cpu, pv, &rect);
                TRUE
            }
        }
        // SPI_GETDEFAULTINPUTLANG.
        89 => put(cpu, pv, 0x0409_0409),
        // The SET actions that change nothing here.
        4
        | 6
        | 7
        | 12
        | 18..=21
        | 26
        | 28..=30
        | 32..=34
        | 36
        | 39
        | 40
        | 42
        | 44
        | 46
        | 49..=55
        | 58
        | 59
        | 61
        | 63
        | 65
        | 69
        | 71..=73
        | 75..=82
        | 85..=88
        | 90..=93
        | 95 => TRUE,
        _ => FALSE,
    };
    Some(result)
}

/// The DEVMODEA of the mode `w` x `h` x `bpp`.
fn devmode((w, h, bpp): (u32, u32, u32)) -> Vec<u8> {
    let mut b = vec![0u8; 124];
    b[..7].copy_from_slice(b"DISPLAY");
    b[32..34].copy_from_slice(&0x0400u16.to_le_bytes());
    b[36..38].copy_from_slice(&124u16.to_le_bytes());
    // DM_BITSPERPEL, DM_PELSWIDTH, DM_PELSHEIGHT, DM_DISPLAYFREQUENCY.
    b[40..44].copy_from_slice(&0x005C_0000u32.to_le_bytes());
    b[104..108].copy_from_slice(&bpp.to_le_bytes());
    b[108..112].copy_from_slice(&w.to_le_bytes());
    b[112..116].copy_from_slice(&h.to_le_bytes());
    b[120..124].copy_from_slice(&60u32.to_le_bytes());
    b
}

/// EnumDisplaySettingsA(device, mode, devmode): the display's mode now
/// (ENUM_CURRENT_SETTINGS), the desktop's own (ENUM_REGISTRY_SETTINGS),
/// or the `mode`th of `display_modes`.
pub fn enum_display_settings(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (mode, out) = (args[1], args[2]);
    let mode = match mode {
        0xFFFF_FFFF => display_mode(cpu),
        0xFFFF_FFFE => {
            let (w, h) = crate::win32::version::own_size(&cpu.bus.win32);
            (w, h, screen::own_bpp(cpu))
        }
        i => match display_modes(cpu).get(i as usize) {
            Some(&m) => m,
            None => return Some(FALSE),
        },
    };
    if out == 0 {
        return Some(FALSE);
    }
    cpu.bus.guest_write_bytes(out, &devmode(mode));
    Some(TRUE)
}

/// ChangeDisplaySettingsA(devmode, flags): set the mode the DEVMODEA
/// gives (`set_display_mode`). With no DEVMODEA it is the desktop's own
/// mode again. A width or height that dmFields leaves out, or gives as
/// 0, makes the size the desktop's own, and such a depth makes the depth
/// its own (`mode_asked`). CDS_TEST only says whether the mode is there.
pub fn change_display_settings(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const CDS_TEST: u32 = 2;
    let (at, flags) = (args[0], args[1]);
    if at == 0 {
        return change_and_notify(cpu, None);
    }
    let fields = cpu.bus.guest_read_32(at + 40);
    let named = |cpu: &mut Cpu, bit: u32, offset: u32| {
        if fields & bit != 0 {
            cpu.bus.guest_read_32(at + offset)
        } else {
            0
        }
    };
    // DM_BITSPERPEL, DM_PELSWIDTH and DM_PELSHEIGHT.
    let bpp = named(cpu, 0x4_0000, 104);
    let width = named(cpu, 0x8_0000, 108);
    let height = named(cpu, 0x10_0000, 112);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let own = own_mode(cpu);
    let mode = mode_asked((width, height, bpp), own);
    if flags & CDS_TEST != 0 {
        return Some(if mode == own || settable(cpu, mode) {
            DISP_CHANGE_SUCCESSFUL
        } else {
            DISP_CHANGE_BADMODE
        });
    }
    change_and_notify(cpu, (mode != own).then_some(mode))
}

/// ChangeDisplaySettingsA's change to `mode` (`set_display_mode`), and
/// its WM_DISPLAYCHANGE before it returns (`send_notice`).
fn change_and_notify(cpu: &mut Cpu, mode: Option<(u32, u32, u32)>) -> Option<u32> {
    let (result, notice) = holding_notice(cpu, |cpu| set_display_mode(cpu, mode));
    if result != DISP_CHANGE_SUCCESSFUL {
        return Some(result);
    }
    send_notice(cpu, notice)
}

/// The desktop's own mode, as Display Properties set it: its size and
/// bits a pixel when no program has set another.
fn own_mode(cpu: &Cpu) -> (u32, u32, u32) {
    let (w, h) = crate::win32::version::own_size(&cpu.bus.win32);
    (w, h, screen::own_bpp(cpu))
}

/// The mode ChangeDisplaySettingsA sets for a DEVMODEA's `width`,
/// `height` and `bpp`, each 0 where dmFields leaves it out, on a desktop
/// whose own mode is `own`. Windows 98 SE takes the desktop's own
/// width and height together when either size is 0, and its own depth
/// when the depth is, from whatever mode the screen is in
/// (fixtures/probe-change-display-settings-zero-size): from 800x600 at
/// 16 bits on a 640x480 desktop at 8, 0x600 or a width of 640 alone
/// gives 640x480 at 16 bits, 800x600 with a depth of 0 gives 800x600 at
/// 8, and no fields give 640x480 at 8. Trudy's Time & Place House quits
/// with a size of 0x0 to get the desktop's mode back.
fn mode_asked((width, height, bpp): (u32, u32, u32), own: (u32, u32, u32)) -> (u32, u32, u32) {
    let (width, height) = if width == 0 || height == 0 {
        (own.0, own.1)
    } else {
        (width, height)
    };
    let bpp = if bpp == 0 { own.2 } else { bpp };
    (width, height, bpp)
}

/// GetThreadDesktop(tid): the handle Windows 98's USER32 gives for any
/// thread, which no other function takes.
pub fn get_thread_desktop(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(0x1234_5678)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The built-in Windows on `adapter`, its desktop on the screen.
    fn desktop_on(adapter: crate::video::adapter::Adapter) -> Box<Cpu> {
        use crate::video::adapter::{Adapter, VideoSetup};
        use crate::voodoo::Board;

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        // Installing the video BIOS doesn't attach the 3dfx device.
        cpu.bus.configure_voodoo(match adapter {
            Adapter::Banshee => Some(Board::Banshee),
            Adapter::Voodoo3 => Some(Board::Voodoo3),
            _ => None,
        });
        super::super::init(&mut cpu);
        user(&mut cpu).desktop = true;
        cpu
    }

    /// On a ToadForce, ChangeDisplaySettings sets the sizes above
    /// 1024x768 that its DirectDraw offers, and EnumDisplaySettings lists
    /// them, as Windows takes both from the driver's one list: Kingpin's
    /// 1152x864 and 1600x1200 were refused, and it went to a window
    /// larger than the screen. A size neither list has (960x720) stays
    /// refused, and the plain SVGA card has none of the larger ones.
    #[test]
    fn a_toadforce_desktop_takes_the_sizes_its_directdraw_offers() {
        use crate::video::adapter::Adapter;
        let mut cpu = desktop_on(Adapter::ToadForce);
        let modes = display_modes(&cpu);
        for size in screen::TOADFORCE_SIZES {
            assert!(modes.contains(&(size.0, size.1, 32)), "{size:?} listed");
        }
        let refused = set_display_mode(&mut cpu, Some((960, 720, 32)));
        assert_eq!(refused, DISP_CHANGE_BADMODE);
        assert_eq!(screen_size(&cpu), (640, 480));
        let changed = set_display_mode(&mut cpu, Some((1152, 864, 32)));
        assert_eq!(changed, DISP_CHANGE_SUCCESSFUL);
        assert_eq!(screen_size(&cpu), (1152, 864));
        let changed = set_display_mode(&mut cpu, Some((1600, 1200, 16)));
        assert_eq!(changed, DISP_CHANGE_SUCCESSFUL);
        assert_eq!(screen_size(&cpu), (1600, 1200));
        assert_eq!(set_display_mode(&mut cpu, None), DISP_CHANGE_SUCCESSFUL);
        assert_eq!(screen_size(&cpu), (640, 480));

        let mut cpu = desktop_on(Adapter::default());
        assert!(!display_modes(&cpu).iter().any(|&(w, _, _)| w > 1024));
        let refused = set_display_mode(&mut cpu, Some((1152, 864, 32)));
        assert_eq!(refused, DISP_CHANGE_BADMODE);
        assert_eq!(screen_size(&cpu), (640, 480));
    }

    /// Windows 95's Voodoo3 driver has 1280x1024 at 256 colors.
    /// Age of Kings cannot select it unless DirectDraw lists it.
    #[test]
    fn a_voodoo3_offers_1280_by_1024_at_256_colors() {
        use crate::video::adapter::Adapter;
        use crate::win32::ddraw::{DD_OK, display as ddraw};

        let mut cpu = desktop_on(Adapter::Voodoo3);
        let desktop = screen::desktop(&cpu);
        let mode = (1280, 1024, 8);
        assert!(
            ddraw::modes(&cpu).contains(&mode),
            "DirectDraw must list the mode"
        );
        assert!(
            display_modes(&cpu).contains(&mode),
            "USER32 must list the mode"
        );
        assert_eq!(
            set_display_mode(&mut cpu, Some(mode)),
            DISP_CHANGE_SUCCESSFUL
        );
        let scanout = screen::mode(&cpu).expect("a Voodoo3 mode");
        assert_eq!((scanout.width, scanout.height, scanout.bpp), mode);
        assert_eq!(set_display_mode(&mut cpu, None), DISP_CHANGE_SUCCESSFUL);
        assert_eq!(screen::mode(&cpu), Some(desktop));

        assert_eq!(ddraw::set_mode(&mut cpu, 1, mode.0, mode.1, mode.2), DD_OK);
        let scanout = screen::mode(&cpu).expect("a Voodoo3 mode");
        assert_eq!((scanout.width, scanout.height, scanout.bpp), mode);
    }

    /// A Voodoo3's DirectDraw lists and sets the driver's small modes.
    /// Gunman Chronicles sets 400x300 at 16 bits for its software
    /// renderer; refused, it drew in the corner of a 640x480 screen. The
    /// driver has those sizes at 8 and 16 bits only. EnumDisplaySettings
    /// doesn't list them, and ChangeDisplaySettings sets them.
    #[test]
    fn a_voodoo3_sets_its_drivers_small_modes() {
        use crate::video::adapter::Adapter;
        use crate::win32::ddraw::{DD_OK, DDERR_INVALIDMODE, display as ddraw};

        let mut cpu = desktop_on(Adapter::Voodoo3);
        for (w, h) in [(320, 240), (400, 300), (512, 384)] {
            for bpp in [8, 16] {
                let mode = (w, h, bpp);
                assert!(ddraw::modes(&cpu).contains(&mode), "{mode:?} listed");
                assert!(!display_modes(&cpu).contains(&mode), "{mode:?}");
                assert_eq!(ddraw::set_mode(&mut cpu, 1, w, h, bpp), DD_OK);
                let shown = screen::mode(&cpu).expect("a Voodoo3 mode");
                assert_eq!((shown.width, shown.height, shown.bpp), mode);
                assert_eq!(screen_size(&cpu), (w as i32, h as i32));
            }
            let refused = ddraw::set_mode(&mut cpu, 1, w, h, 32);
            assert_eq!(refused, DDERR_INVALIDMODE, "{w}x{h}");
        }

        let mut cpu = desktop_on(Adapter::Voodoo3);
        let changed = set_display_mode(&mut cpu, Some((400, 300, 16)));
        assert_eq!(changed, DISP_CHANGE_SUCCESSFUL);
        assert_eq!(screen_size(&cpu), (400, 300));
        assert_eq!(set_display_mode(&mut cpu, None), DISP_CHANGE_SUCCESSFUL);
    }

    /// Every mode a Voodoo3 lists can be set: a program may take any.
    #[test]
    fn a_voodoo3_sets_every_mode_it_lists() {
        use crate::video::adapter::Adapter;
        use crate::win32::ddraw::{DD_OK, display as ddraw};

        let mut cpu = desktop_on(Adapter::Voodoo3);
        let modes = ddraw::modes(&cpu);
        assert_eq!(modes.len(), 42);
        for (w, h, bpp) in modes {
            assert_eq!(ddraw::set_mode(&mut cpu, 1, w, h, bpp), DD_OK);
            let shown = screen::mode(&cpu).expect("a Voodoo3 mode");
            assert_eq!((shown.width, shown.height, shown.bpp), (w, h, bpp));
        }
    }

    #[test]
    fn the_voodoo3_mode_is_not_added_to_the_banshee() {
        use crate::video::adapter::Adapter;
        use crate::win32::ddraw::display as ddraw;

        let cpu = desktop_on(Adapter::Banshee);
        let mode = (1280, 1024, 8);
        assert!(!ddraw::modes(&cpu).contains(&mode));
        assert!(!display_modes(&cpu).contains(&mode));
    }

    /// ChangeDisplaySettings changes the desktop's depth, which GDI then
    /// draws at, as Windows 98 does without a restart: Zoombinis Logical
    /// Journey sets 640x480 at 16 bits and refuses to run if
    /// GetDeviceCaps' BITSPIXEL still says 32. A mode of the desktop's
    /// own size and depth, or no mode, gives the desktop's own back.
    #[test]
    fn change_display_settings_sets_the_desktops_depth() {
        let mut cpu = desktop_on(crate::video::adapter::Adapter::default());
        assert_eq!(screen::desktop_bpp(&cpu), 32);
        let changed = set_display_mode(&mut cpu, Some((640, 480, 16)));
        assert_eq!(changed, DISP_CHANGE_SUCCESSFUL);
        assert_eq!(screen::desktop_bpp(&cpu), 16);
        assert_eq!(display_mode(&cpu), (640, 480, 16));
        assert!(screen::desktop_size_owner(&cpu).is_some());
        set_display_mode(&mut cpu, Some((800, 600, 8)));
        assert_eq!(display_mode(&cpu), (800, 600, 8));
        set_display_mode(&mut cpu, Some((640, 480, 32)));
        assert_eq!(display_mode(&cpu), (640, 480, 32));
        assert_eq!(screen::desktop_size_owner(&cpu), None);
        set_display_mode(&mut cpu, Some((640, 480, 16)));
        assert_eq!(set_display_mode(&mut cpu, None), DISP_CHANGE_SUCCESSFUL);
        assert_eq!(display_mode(&cpu), (640, 480, 32));
        assert_eq!(screen::desktop_size_owner(&cpu), None);
    }

    /// A mode set gives each window its whole area to paint, until the
    /// windows from the top down cover the new screen together
    /// (fixtures/probe-mode-set-paint). A launcher behind a full-screen
    /// game got a WM_PAINT, realized its palette and put its colours over
    /// the game's (#5335).
    #[test]
    fn a_mode_set_paints_no_window_under_a_covered_screen() {
        use super::super::window::{WS_EX_TRANSPARENT, WS_VISIBLE};
        use super::super::{DESKTOP, Window, class};
        use crate::win32::ddraw::{DD_OK, display as ddraw};
        use crate::win32::gdi32::Rect;

        let screen = Rect::new(0, 0, 640, 480);
        let left = Rect::new(0, 0, 320, 480);
        let right = Rect::new(320, 0, 640, 480);
        let gap = Rect::new(340, 0, 640, 480);
        let small = Rect::new(250, 300, 450, 400);
        let shown = |r: Rect| (r, WS_VISIBLE, 0);
        let (vga, svga) = ((640, 480, 16), (800, 600, 16));
        // The mode set, the windows above "inside", the top first, and
        // whether "inside" paints. The other of the two sizes is the
        // screen's before.
        let cases = [
            (vga, vec![shown(screen)], false),
            (vga, vec![shown(left), shown(right)], false),
            (vga, vec![shown(left), shown(gap)], true),
            (vga, vec![shown(small), shown(screen)], false),
            (vga, vec![shown(Rect::new(0, 0, 400, 300))], true),
            (vga, vec![(screen, 0, 0)], true),
            (vga, vec![(screen, WS_VISIBLE, WS_EX_TRANSPARENT)], true),
            (svga, vec![shown(screen)], true),
            (svga, vec![shown(Rect::new(0, 0, 800, 600))], false),
        ];
        for (n, (mode, above, paints)) in cases.into_iter().enumerate() {
            for directdraw in [false, true] {
                let mut cpu = desktop_on(crate::video::adapter::Adapter::default());
                let before = if mode == vga { svga } else { vga };
                set_display_mode(&mut cpu, Some(before));
                let state = user(&mut cpu);
                let class = class::find_system(state, "MDIClient").expect("a class");
                let inside = (Rect::new(100, 80, 300, 230), WS_VISIBLE, 0);
                let mut windows = Vec::new();
                for &(rect, style, ex_style) in above.iter().chain([&inside]) {
                    let w = Window {
                        class,
                        style,
                        ex_style,
                        parent: DESKTOP,
                        rect,
                        client: rect,
                        ..Window::default()
                    };
                    windows.push(state.new_window(w).expect("a window"));
                }
                state.window_mut(DESKTOP).unwrap().children = windows.clone();
                if directdraw {
                    let hr = ddraw::set_mode(&mut cpu, 1, mode.0, mode.1, mode.2);
                    assert_eq!(hr, DD_OK);
                } else {
                    let changed = set_display_mode(&mut cpu, Some(mode));
                    assert_eq!(changed, DISP_CHANGE_SUCCESSFUL);
                }
                let case = format!("case {n}, DirectDraw {directdraw}");
                let state = user(&mut cpu);
                let inside = windows.pop().unwrap();
                for h in windows {
                    let w = state.window(h).unwrap();
                    let all = Rect::new(0, 0, w.rect.width(), w.rect.height());
                    if w.style & WS_VISIBLE != 0 {
                        assert_eq!(w.update.bounds(), all, "{case}");
                    } else {
                        assert!(w.update.is_empty(), "{case}");
                    }
                }
                let update = &state.window(inside).unwrap().update;
                assert_eq!(!update.is_empty(), paints, "{case}");
            }
        }
    }

    /// A size that a DEVMODEA leaves out or gives as 0 is the desktop's
    /// own size, and such a depth its own depth, from any mode, as on
    /// Windows 98 SE (fixtures/probe-change-display-settings-zero-size).
    /// CDS_TEST passes each of these calls and changes nothing.
    #[test]
    fn a_size_or_depth_of_0_or_left_out_is_the_desktops_own() {
        const AT: u32 = 0x2_0000;
        // DM_PELSWIDTH, DM_PELSHEIGHT and DM_BITSPERPEL.
        const W: u32 = 0x8_0000;
        const H: u32 = 0x10_0000;
        const B: u32 = 0x4_0000;
        let mut cpu = desktop_on(crate::video::adapter::Adapter::default());
        let call = |cpu: &mut Cpu, fields: u32, w: u32, h: u32, bpp: u32, flags: u32| {
            let mut dm = devmode((w, h, bpp));
            dm[40..44].copy_from_slice(&fields.to_le_bytes());
            cpu.bus.guest_write_bytes(AT, &dm);
            change_display_settings(cpu, &[AT, flags]).unwrap()
        };
        // From 800x600 at the desktop's depth, then at 16 bits; fields,
        // sizes and depth; the mode the call sets.
        for (from, (fields, w, h, bpp), to) in [
            (32, (W | H, 0, 0, 0), (640, 480, 32)),
            (32, (W | H, 0, 600, 0), (640, 480, 32)),
            (32, (W | H, 800, 0, 0), (640, 480, 32)),
            (32, (B, 0, 0, 0), (640, 480, 32)),
            (32, (W | H | B, 800, 600, 0), (800, 600, 32)),
            (32, (0, 0, 0, 0), (640, 480, 32)),
            (16, (W | H | B, 800, 600, 0), (800, 600, 32)),
            (16, (W | H, 640, 480, 0), (640, 480, 32)),
            (16, (W | B, 640, 0, 16), (640, 480, 16)),
            (16, (H | B, 0, 600, 16), (640, 480, 16)),
            (16, (0, 0, 0, 0), (640, 480, 32)),
        ] {
            let what = format!("fields {fields:#x} {w}x{h} {bpp} bits from {from}");
            let start = call(&mut cpu, W | H | B, 800, 600, from, 4);
            assert_eq!(start, DISP_CHANGE_SUCCESSFUL);
            assert_eq!(display_mode(&cpu), (800, 600, from));
            let test = call(&mut cpu, fields, w, h, bpp, 2);
            assert_eq!(test, DISP_CHANGE_SUCCESSFUL, "CDS_TEST {what}");
            assert_eq!(display_mode(&cpu), (800, 600, from), "CDS_TEST {what}");
            let set = call(&mut cpu, fields, w, h, bpp, 0);
            assert_eq!(set, DISP_CHANGE_SUCCESSFUL, "{what}");
            assert_eq!(display_mode(&cpu), to, "{what}");
        }
        assert_eq!(screen::desktop_size_owner(&cpu), None);
    }

    /// An S3 ViRGE's True Color is 24 bits a pixel, so its modes have 24
    /// where the other adapters' have 32, as its DirectDraw's do: 32 is
    /// refused, and 24 after 16 gives the desktop's own mode back.
    #[test]
    fn a_virge_desktop_takes_24_bits_and_not_32() {
        let mut cpu = desktop_on(crate::video::adapter::Adapter::S3Virge);
        assert_eq!(screen::desktop_bpp(&cpu), 24);
        assert!(display_modes(&cpu).contains(&(640, 480, 24)));
        assert!(!display_modes(&cpu).iter().any(|&(_, _, bpp)| bpp == 32));
        let refused = set_display_mode(&mut cpu, Some((640, 480, 32)));
        assert_eq!(refused, DISP_CHANGE_BADMODE);
        assert_eq!(display_mode(&cpu), (640, 480, 24));
        set_display_mode(&mut cpu, Some((640, 480, 16)));
        assert_eq!(display_mode(&cpu), (640, 480, 16));
        let changed = set_display_mode(&mut cpu, Some((640, 480, 24)));
        assert_eq!(changed, DISP_CHANGE_SUCCESSFUL);
        assert_eq!(display_mode(&cpu), (640, 480, 24));
        assert_eq!(screen::desktop_size_owner(&cpu), None);
    }

    /// Display Properties makes the depth it sets the desktop's own: a
    /// mode ChangeDisplaySettings set at the own size is no longer
    /// another mode, and the end of its process changes nothing.
    #[test]
    fn display_properties_takes_over_a_depth_change_at_the_own_size() {
        use crate::config::DesktopDepth;
        let mut cpu = desktop_on(crate::video::adapter::Adapter::default());
        set_display_mode(&mut cpu, Some((640, 480, 16)));
        assert!(screen::desktop_size_owner(&cpu).is_some());
        set_desktop_depth(&mut cpu, DesktopDepth::HighColor);
        assert_eq!(screen::desktop_size_owner(&cpu), None);
        assert_eq!(screen::own_bpp(&cpu), 16);
        assert_eq!(set_display_mode(&mut cpu, None), DISP_CHANGE_SUCCESSFUL);
        assert_eq!(display_mode(&cpu), (640, 480, 16));
    }

    /// Display Properties' depth goes to the frontend's
    /// `windows_color_depth` setting; a program's ChangeDisplaySettings,
    /// its own while it runs, doesn't.
    #[test]
    fn display_properties_depth_is_the_setting() {
        use crate::config::DesktopDepth;
        let mut cpu = desktop_on(crate::video::adapter::Adapter::default());
        set_display_mode(&mut cpu, Some((640, 480, 16)));
        assert!(!cpu.bus.win32_depth_changed);
        set_desktop_depth(&mut cpu, DesktopDepth::Palette);
        assert!(std::mem::take(&mut cpu.bus.win32_depth_changed));
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::Palette);
    }

    fn brush_of(cpu: &mut Cpu, handle: u32) -> Brush {
        match gdi32::gdi(cpu).get(handle).map(|o| &o.kind) {
            Some(Kind::Brush { brush }) => brush.clone(),
            _ => panic!("{handle:X} isn't a brush"),
        }
    }

    /// With the standard colors, a scroll bar's brush is the gray
    /// brush, a pattern, the same one each time, as Windows 98 SE gives
    /// it (fixtures/probe-scrollbar-track); COLOR_SCROLLBAR's own brush
    /// stays solid, and GetSysColorBrush gives nothing past the colors.
    /// With a 3D highlight other than the window's color, the scroll bar
    /// takes COLOR_SCROLLBAR's brush.
    #[test]
    fn a_scroll_bar_track_takes_the_gray_brush() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        // A running process with a thread, where a call on a DC that
        // isn't one sets the last error.
        cpu.bus.win32.processes = vec![crate::win32::Process {
            threads: vec![crate::win32::thread::Thread::default()],
            current: Some(0),
            ..Default::default()
        }];
        cpu.bus.win32.running = 0;
        init_colors(&mut cpu);
        let control = |cpu: &mut Cpu| super::super::defwnd::control_color(cpu, 0, 0, 5);
        let gray = control(&mut cpu);
        assert_ne!(gray, 0);
        assert_eq!(control(&mut cpu), gray);
        let b = brush_of(&mut cpu, gray);
        assert_eq!(b.style, gdi32::BS_PATTERN);
        // A monochrome checkerboard whose first row is 55h.
        let p = b.pattern.expect("the gray brush has a pattern");
        assert!(p.mono);
        assert_eq!((p.width, p.height), (8, 8));
        assert_eq!(&p.pixels[..2], &[0, 1]);
        assert_eq!(&p.pixels[8..10], &[1, 0]);
        let solid = brush(&mut cpu, COLOR_SCROLLBAR);
        assert_eq!(brush_of(&mut cpu, solid).style, gdi32::BS_SOLID);
        assert_eq!(brush(&mut cpu, COLORS.len() as u32), 0);
        user(&mut cpu).colors[COLOR_BTNHIGHLIGHT as usize] = 0xE0E0E0;
        assert_eq!(control(&mut cpu), solid);
    }

    /// SetSysColors changes the brush of a color with it, keeps the color of
    /// the default palette that a palette's COLORREF names, and ignores an
    /// index past the last color, as on Windows 98 SE
    /// (fixtures/probe-win16-sys-colors).
    #[test]
    fn set_sys_colors_changes_the_brushes_too() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        init_colors(&mut cpu);
        for (color, kept) in [
            (0x03_0201, 0x03_0201),
            (0x0100_0003, 0x00_8080),
            (0x0100_00C8, 0),
            (0x0203_0201, 0),
            (0x020A_0AFA, 0x00_00FF),
        ] {
            change_sys_colors(&mut cpu, &[60, 15], &[0x01_0101, color]);
            assert_eq!(user(&mut cpu).color(15), kept, "{color:08X}");
            let face = brush(&mut cpu, 15);
            assert_eq!(brush_of(&mut cpu, face).color, kept, "{color:08X}");
        }
    }
}
