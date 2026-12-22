//! CFont::CreatePointFont. See fixtures/probe-mfc42-exceptions.

use super::super::gdi32::{dc, font};
use super::{Cpu, gdi_attach, get, msvcrt, put};

const LOGPIXELSY: u32 = 90;
/// The display's dots an inch, LOGPIXELSY.
const SCREEN_DPI: i32 = 96;
const DEFAULT_CHARSET: u8 = 1;
const FACE: u32 = 28;

// The size is in tenths of a point. The height is that many dots of the
// device, or of the screen without a CDC, in the logical units of the
// CDC's attribute context, and is negative: a character's height.
pub(super) fn create_point_font(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (size, face, cdc) = (args[0] as i32, args[1], args[2]);
    let mut name = msvcrt::cstr(cpu, face)?;
    name.truncate(31);
    let log = msvcrt::heap_alloc(cpu, 60)?;
    cpu.bus.guest_fill(log, 60, 0);
    let height = if cdc != 0 {
        let hdc = get(cpu, cdc.wrapping_add(8));
        let dots = dc::get_device_caps(cpu, &[hdc, LOGPIXELSY])? as i32;
        // The font's height and the origin, as points of the device.
        put(cpu, log + 4, scaled(dots, size) as u32);
        dc::dp_to_lp(cpu, &[hdc, log, 2])?;
        let (y, origin) = (get(cpu, log + 4) as i32, get(cpu, log + 12) as i32);
        cpu.bus.guest_fill(log, 16, 0);
        y.wrapping_sub(origin)
    } else {
        scaled(SCREEN_DPI, size)
    };
    put(cpu, log, height.wrapping_abs().wrapping_neg() as u32);
    cpu.bus.guest_write_8(log + 23, DEFAULT_CHARSET);
    cpu.bus.guest_write_bytes(log + FACE, &name);
    let font = font::create_font_indirect(cpu, &[log]);
    msvcrt::heap_free(cpu, log);
    gdi_attach(cpu, &[font?])
}

fn scaled(dots: i32, size: i32) -> i32 {
    (i64::from(dots) * i64::from(size) / 720) as i32
}
