//! DISPDIB.DLL's window, Video for Windows' full-screen display: the
//! "DisplayDibWindow" class a Win32 program makes a window of, as
//! `dispdib.h`'s `DisplayDibWindowCreateEx` does once LoadModule found
//! DISPDIB.DLL (`kernel32::process::load_module`), and the messages it
//! takes. Windows 95 and 98 ship DISPDIB.DLL, a 16-bit DLL, in SYSTEM,
//! and it registers the class as it loads. The built-in Windows has the
//! class from the start, as one of the system's. Its DISPDIB.DLL in
//! SYSTEM is the built-in 16-bit module (`win16::dispdib`), which has
//! the DLL's entry points for the raw VGA modes and registers nothing.
//!
//! The program sends the format of its pictures (WM_COPYDATA with
//! `DDM_SETFMT`: a BITMAPINFO of 8 bits a pixel, 320 pixels wide and
//! 200, 240 or 400 lines high), then `DDM_BEGIN`: the display leaves
//! Windows' mode for the VGA's 320x200 (mode 13h), 320x240 or 320x400
//! (both unchained, four planes), with the format's colors in the DAC.
//! Pictures come in WM_COPYDATA with `DDM_DRAW`, or the program writes
//! video memory at A0000h itself, as Monster Truck Madness does.
//! `DDM_END` gives the screen back to the desktop. While it is the
//! VGA's, GDI draws nowhere (`ddraw::display::take_vga`).
//!
//! The window's extra bytes hold the format: width, height, whether the
//! VGA is its (`ACTIVE`) and whether its rows go from the top down
//! (`TOP_DOWN`), then its 256 colors.

use crate::cpu::Cpu;
use crate::win32::ddraw::display;
use crate::win32::user32::{defwnd, user};

/// The window class and the DLL's file name.
pub const CLASS: &str = "DisplayDibWindow";
pub const DLL: &str = "DISPDIB.DLL";

/// The instance handle LoadModule gives for DISPDIB.DLL: a 16-bit
/// module's handle, over 31 as LoadModule's success is.
pub const INSTANCE: u32 = 0x0DD7;

/// The messages, `WM_USER` and on.
const DDM_SETFMT: u32 = 0x400;
const DDM_DRAW: u32 = 0x401;
const DDM_CLOSE: u32 = 0x402;
const DDM_BEGIN: u32 = 0x403;
const DDM_END: u32 = 0x404;
const WM_COPYDATA: u32 = 0x004A;

/// What they give: `DISPLAYDIB_` results.
const NOERROR: u32 = 0;
const NOTSUPPORTED: u32 = 1;
const INVALIDDIB: u32 = 2;
const INVALIDFORMAT: u32 = 3;
const NOTACTIVE: u32 = 6;
const BADSIZE: u32 = 7;

/// DDM_BEGIN's flag that leaves the DAC's colors as they are.
const NOPALETTE: u32 = 0x10;

/// The extra bytes: width, height, the active flag and the top-down
/// flag (a negative height in the format) as 32-bit values, then the
/// colors as RGBQUADs.
const WIDTH: usize = 0;
const HEIGHT: usize = 4;
const ACTIVE: usize = 8;
const TOP_DOWN: usize = 12;
const COLORS: usize = 16;
pub const EXTRA: u32 = COLORS as u32 + 256 * 4;

/// The VGA's ports.
const SEQ: u16 = 0x3C4;
const MISC_WRITE: u16 = 0x3C2;
const CRTC: u16 = 0x3D4;
const DAC_WRITE: u16 = 0x3C8;
const DAC_DATA: u16 = 0x3C9;

/// The heights it shows, each 320 pixels wide.
const HEIGHTS: [u32; 3] = [200, 240, 400];

/// DisplayDibWndProc(hwnd, msg, wparam, lparam).
pub fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, msg, wparam, lparam] = args[..] else {
        unreachable!()
    };
    match msg {
        WM_COPYDATA => {
            // COPYDATASTRUCT: what (dwData), its size and where it is.
            let what = cpu.bus.guest_read_32(lparam);
            let len = cpu.bus.guest_read_32(lparam + 4);
            let at = cpu.bus.guest_read_32(lparam + 8);
            if cpu.bus.guest_faulted() {
                return None;
            }
            match what {
                DDM_SETFMT => Some(set_format(cpu, hwnd, at, len)),
                DDM_DRAW => Some(draw(cpu, hwnd, at, len)),
                _ => Some(NOTSUPPORTED),
            }
        }
        DDM_BEGIN => Some(begin(cpu, hwnd, wparam)),
        DDM_END => {
            end(cpu, hwnd);
            Some(NOERROR)
        }
        DDM_CLOSE => {
            end(cpu, hwnd);
            Some(NOERROR)
        }
        super::message::WM_DESTROY => {
            end(cpu, hwnd);
            defwnd::def_window_proc(cpu, args)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

fn get(cpu: &mut Cpu, hwnd: u32, at: usize) -> u32 {
    user(cpu)
        .window(hwnd)
        .and_then(|w| w.extra.get(at..at + 4))
        .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn put(cpu: &mut Cpu, hwnd: u32, at: usize, bytes: &[u8]) {
    if let Some(extra) = user(cpu).window_mut(hwnd).map(|w| &mut w.extra)
        && extra.len() >= at + bytes.len()
    {
        extra[at..at + bytes.len()].copy_from_slice(bytes);
    }
}

/// Whether the window `hwnd` has the VGA: DDM_BEGIN gave it, and no
/// DDM_END took it back, nor a mode DirectDraw or Glide set since.
fn has_vga(cpu: &mut Cpu, hwnd: u32) -> bool {
    get(cpu, hwnd, ACTIVE) != 0 && display::vga_taken(cpu)
}

/// DDM_SETFMT: the BITMAPINFO at `at`, `len` bytes, is the pictures'
/// format. While the VGA is the window's, its mode and colors change to
/// it.
fn set_format(cpu: &mut Cpu, hwnd: u32, at: u32, len: u32) -> u32 {
    let header = cpu.bus.guest_read_32(at);
    let width = cpu.bus.guest_read_32(at + 4) as i32;
    let height = cpu.bus.guest_read_32(at + 8) as i32;
    let bits = cpu.bus.guest_read_16(at + 14);
    let compression = cpu.bus.guest_read_32(at + 16);
    let used = cpu.bus.guest_read_32(at + 32);
    if cpu.bus.guest_faulted() || header < 40 || len < header {
        return INVALIDDIB;
    }
    if bits != 8 || compression != 0 {
        return INVALIDFORMAT;
    }
    let top_down = height < 0;
    let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
    if width != 320 || !HEIGHTS.contains(&height) {
        return BADSIZE;
    }
    let count = if used == 0 { 256 } else { used.min(256) };
    let count = count.min((len - header) / 4);
    let mut colors = vec![0u8; 256 * 4];
    // `header` is the program's, of any size: the address wraps.
    cpu.bus
        .guest_read_bytes(at.wrapping_add(header), &mut colors[..count as usize * 4]);
    if cpu.bus.guest_faulted() {
        return INVALIDDIB;
    }
    let was = get(cpu, hwnd, HEIGHT);
    put(cpu, hwnd, WIDTH, &width.to_le_bytes());
    put(cpu, hwnd, HEIGHT, &height.to_le_bytes());
    put(cpu, hwnd, TOP_DOWN, &u32::from(top_down).to_le_bytes());
    put(cpu, hwnd, COLORS, &colors);
    if has_vga(cpu, hwnd) {
        if was != height {
            // The display's mode follows, for DirectDraw's view of it.
            display::take_vga(cpu, 320, height);
            set_vga_mode(cpu, height);
        }
        set_colors(cpu, &colors);
    }
    NOERROR
}

/// DDM_BEGIN with the flags `flags`: the display is the VGA's in the
/// format's mode, black, with the format's colors unless NOPALETTE.
fn begin(cpu: &mut Cpu, hwnd: u32, flags: u32) -> u32 {
    let height = get(cpu, hwnd, HEIGHT);
    if !HEIGHTS.contains(&height) {
        return INVALIDFORMAT;
    }
    display::take_vga(cpu, 320, height);
    set_vga_mode(cpu, height);
    if flags & NOPALETTE == 0 {
        let colors = user(cpu)
            .window(hwnd)
            .and_then(|w| w.extra.get(COLORS..))
            .map(<[u8]>::to_vec)
            .unwrap_or_default();
        set_colors(cpu, &colors);
    }
    put(cpu, hwnd, ACTIVE, &1u32.to_le_bytes());
    NOERROR
}

/// DDM_END, DDM_CLOSE or the window's end: the desktop has the screen
/// again, if the window had it.
fn end(cpu: &mut Cpu, hwnd: u32) {
    if get(cpu, hwnd, ACTIVE) == 0 {
        return;
    }
    put(cpu, hwnd, ACTIVE, &0u32.to_le_bytes());
    if display::vga_taken(cpu) {
        display::restore(cpu);
    }
}

/// The windows `gone` go without the messages DestroyWindow sends, as
/// their thread or process ended: a DisplayDibWindow among them that has
/// the VGA gives it back, as at its WM_DESTROY, before USER32 forgets
/// them, so that the screen doesn't stay in its mode with no window left
/// to end it.
pub fn windows_going(cpu: &mut Cpu, gone: &[u32]) {
    let Some(class) = super::class::find_system(user(cpu), CLASS) else {
        return;
    };
    let windows: Vec<u32> = gone
        .iter()
        .copied()
        .filter(|&hwnd| user(cpu).window(hwnd).is_some_and(|w| w.class == class))
        .collect();
    for hwnd in windows {
        end(cpu, hwnd);
    }
}

/// DDM_DRAW: the picture at `at`, `len` bytes in the format's rows
/// (bottom-up for a positive height), goes to video memory.
fn draw(cpu: &mut Cpu, hwnd: u32, at: u32, len: u32) -> u32 {
    if !has_vga(cpu, hwnd) {
        return NOTACTIVE;
    }
    let height = get(cpu, hwnd, HEIGHT);
    let size = (320 * height) as usize;
    if (len as usize) < size {
        return INVALIDDIB;
    }
    let mut picture = vec![0u8; size];
    cpu.bus.guest_read_bytes(at, &mut picture);
    if cpu.bus.guest_faulted() {
        return INVALIDDIB;
    }
    // The format's rows go from the bottom up, unless its height was
    // negative.
    let rows: Vec<&[u8]> = if get(cpu, hwnd, TOP_DOWN) != 0 {
        picture.chunks(320).collect()
    } else {
        picture.chunks(320).rev().collect()
    };
    crate::win32::dos(cpu, |cpu| {
        if height == 200 {
            for (y, row) in rows.iter().enumerate() {
                for (x, &p) in row.iter().enumerate() {
                    cpu.bus.write_8(0xA0000 + y * 320 + x, p);
                }
            }
            return;
        }
        // Unchained: pixel x of a row is in plane x % 4, at x / 4.
        for plane in 0..4 {
            cpu.bus.io_write(SEQ, 2);
            cpu.bus.io_write(SEQ + 1, 1 << plane);
            for (y, row) in rows.iter().enumerate() {
                for x in (plane..320).step_by(4) {
                    cpu.bus.write_8(0xA0000 + y * 80 + x / 4, row[x]);
                }
            }
        }
        cpu.bus.io_write(SEQ, 2);
        cpu.bus.io_write(SEQ + 1, 0x0F);
    });
    NOERROR
}

/// Put the VGA in the 320-pixel mode of `height` lines and clear it:
/// mode 13h, unchained for 240 and 400 lines (Mode X's registers).
pub(crate) fn set_vga_mode(cpu: &mut Cpu, height: u32) {
    crate::win32::dos(cpu, |cpu| {
        crate::interrupts::int10::set_mode(cpu, 0x13);
        if height == 200 {
            return;
        }
        let bus = &mut cpu.bus;
        let seq = |bus: &mut crate::bus::Bus, index: u8, value: u8| {
            bus.io_write(SEQ, index);
            bus.io_write(SEQ + 1, value);
        };
        let crtc = |bus: &mut crate::bus::Bus, index: u8, value: u8| {
            bus.io_write(CRTC, index);
            bus.io_write(CRTC + 1, value);
        };
        // Chain 4 off: four planes, each byte of one.
        seq(bus, 4, 0x06);
        // CRTC 11h's top bit locks registers 0 to 7.
        bus.io_write(CRTC, 0x11);
        let protect = bus.io_read(CRTC + 1);
        bus.io_write(CRTC + 1, protect & 0x7F);
        if height == 240 {
            // 480 lines at 60 Hz, each shown twice.
            seq(bus, 0, 0x01);
            bus.io_write(MISC_WRITE, 0xE3);
            seq(bus, 0, 0x03);
            for (index, value) in [
                (0x06, 0x0D),
                (0x07, 0x3E),
                (0x09, 0x41),
                (0x10, 0xEA),
                (0x11, 0xAC),
                (0x12, 0xDF),
                (0x15, 0xE7),
                (0x16, 0x06),
            ] {
                crtc(bus, index, value);
            }
        } else {
            // 400 lines: each shown once, not twice as mode 13h's.
            bus.io_write(CRTC, 0x09);
            let scan = bus.io_read(CRTC + 1);
            bus.io_write(CRTC + 1, scan & 0x60);
        }
        // Byte addressing, not doublewords.
        crtc(bus, 0x14, 0x00);
        crtc(bus, 0x17, 0xE3);
        // Clear all four planes.
        seq(bus, 2, 0x0F);
        for i in 0..0x10000 {
            bus.write_8(0xA0000 + i, 0);
        }
    });
}

/// The colors, RGBQUADs, in the DAC.
fn set_colors(cpu: &mut Cpu, colors: &[u8]) {
    cpu.bus.io_write(DAC_WRITE, 0);
    for c in colors.as_chunks::<4>().0 {
        // RGBQUAD is blue, green, red; the DAC takes 6 bits of each.
        for v in [c[2], c[1], c[0]] {
            cpu.bus.io_write(DAC_DATA, v >> 2);
        }
    }
}
