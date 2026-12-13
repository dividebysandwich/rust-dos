//! WING32.DLL: WinG, Microsoft's library for fast drawing from 8-bit
//! DIBs on Windows 3.1, Windows 95 and NT 3.5, which games of 1994 and
//! 1995 brought with them and installed in the system directory. Its
//! DCs and bitmaps are GDI's: a WinG DC is a memory DC, a WinG bitmap a
//! DIB section whose bits the program writes, and WinG's blits are GDI's
//! with SRCCOPY. The built-in 16-bit WING.DLL (win16/misc.rs) does the
//! same for 16-bit programs.
//!
//! On Windows 95 WinG's own WING32.DLL thunks to its 16-bit WING.DLL and
//! the display driver. The built-in one is there under every
//! `win32_version`, as on a machine where a game's setup installed WinG,
//! and it takes the place of a WING32.DLL beside the program, as the
//! other built-in DLLs do.

use super::gdi32::{self, bitmap, dc, draw, palette};
use super::stubs::{Api, Conv, Dll, Handler};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "WING32.DLL",
    base: 0xBF58_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(name: &'static str, ordinal: u16, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with the names WinG's header gives them. Their
/// ordinals are those of WinG's own WING32.DLL, which numbers its ten
/// exports 1 to 10 in the alphabetical order of their names; they differ
/// from the 16-bit WING.DLL's 1001 to 1010. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("WinGCreateDC", 3, 0, create_dc),
    stdcall("WinGRecommendDIBFormat", 8, 1, recommend_dib_format),
    stdcall("WinGCreateBitmap", 2, 3, create_bitmap),
    stdcall("WinGGetDIBPointer", 7, 2, get_dib_pointer),
    stdcall("WinGGetDIBColorTable", 6, 4, bitmap::get_dib_color_table),
    stdcall("WinGSetDIBColorTable", 9, 4, bitmap::set_dib_color_table),
    stdcall("WinGCreateHalftonePalette", 5, 0, create_halftone_palette),
    stdcall("WinGCreateHalftoneBrush", 4, 3, create_halftone_brush),
    stdcall("WinGStretchBlt", 10, 10, stretch_blt),
    stdcall("WinGBitBlt", 1, 8, bit_blt),
];

const SRCCOPY: u32 = 0x00CC_0020;
const COLORONCOLOR: u32 = 3;
const BITMAPINFOHEADER_SIZE: u32 = 40;
/// A BITMAPINFO with one color entry.
const BITMAPINFO_SIZE: usize = 44;

/// WinGCreateDC(): a memory DC compatible with the screen.
fn create_dc(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    dc::create_compatible_dc(cpu, &[0])
}

/// WinGRecommendDIBFormat(info): the format WinG draws fastest from,
/// written as a BITMAPINFOHEADER: 8 bits a pixel, bottom-up (a height of
/// +1). WinG's own WING32.DLL passes the call to its WING.DLL, which
/// answers that on Windows 98 SE at 8 and at 16 bits a pixel
/// (fixtures/probe-wing). FALSE for a null pointer.
fn recommend_dib_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    // Size, width, height, planes and bits a pixel, BI_RGB, then the
    // image size, resolution and colour counts, all 0.
    let header: [u32; 10] = [
        BITMAPINFOHEADER_SIZE,
        1,
        1,
        0x0008_0001,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    for (i, v) in header.into_iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, v);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(1)
}

/// WinGCreateBitmap(hdc, info, bits): a DIB section of the format
/// `info` gives, with RGB colours, its bits' address written at `bits`
/// when that isn't null.
fn create_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, info, bits) = (args[0], args[1], args[2]);
    bitmap::create_dib_section(cpu, &[hdc, info, 0, bits, 0, 0])
}

/// WinGGetDIBPointer(bitmap, info): the address of a WinG bitmap's bits,
/// with its BITMAPINFO written at `info` when that isn't null: the
/// header (`dib_header`) and one color entry of 0, 44 bytes, as WinG's
/// WING32.DLL writes them on Windows 98 SE. For a handle that isn't a
/// DIB section, 0, and 44 zero bytes at `info`
/// (fixtures/probe-wing-dib-pointer).
fn get_dib_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, info) = (args[0], args[1]);
    gdi32::init(cpu);
    let header = dib_header(cpu, handle);
    if info != 0 {
        let mut bytes = [0u8; BITMAPINFO_SIZE];
        if let Some(header) = header {
            bytes[..header.len()].copy_from_slice(&header);
        }
        for (i, &byte) in bytes.iter().enumerate() {
            cpu.bus.guest_write_8(info + i as u32, byte);
        }
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    if header.is_none() {
        return Some(0);
    }
    gdi32::gdi(cpu).bitmap(handle).and_then(|b| b.dib.as_ref()).map(|d| d.bits)
}

/// The BITMAPINFOHEADER WinG gives for the DIB section `bitmap`, or None
/// if it isn't one. WinG on Windows 98 SE, its 16-bit WING.DLL and its
/// WING32.DLL alike, gives biSize 40; the width, height, planes, bit
/// count and compression the bitmap was made with; biSizeImage the
/// bytes of its rows, each a multiple of 4 long; a resolution of 0;
/// biClrUsed the size of the color table, 256 for 8 bits, even for a
/// bitmap made with 0 there; and biClrImportant 0
/// (fixtures/probe-wing-dib-pointer).
pub fn dib_header(cpu: &mut Cpu, bitmap: u32) -> Option<[u8; 40]> {
    let dib = gdi32::gdi(cpu).bitmap(bitmap)?.dib.as_ref()?;
    let mut h = [0u8; BITMAPINFOHEADER_SIZE as usize];
    let made = dib.header.len().min(h.len());
    h[..made].copy_from_slice(&dib.header[..made]);
    let at = |i: usize| [h[i], h[i + 1], h[i + 2], h[i + 3]];
    let width = i32::from_le_bytes(at(4));
    let height = i32::from_le_bytes(at(8));
    let bpp = u16::from_le_bytes([h[14], h[15]]) as u32;
    let size = (width.unsigned_abs() * bpp).div_ceil(32) * 4 * height.unsigned_abs();
    let colors: u32 = if (1..=8).contains(&bpp) { 1 << bpp } else { 0 };
    h[0..4].copy_from_slice(&BITMAPINFOHEADER_SIZE.to_le_bytes());
    h[20..24].copy_from_slice(&size.to_le_bytes());
    h[24..32].fill(0);
    h[32..36].copy_from_slice(&colors.to_le_bytes());
    h[36..40].fill(0);
    Some(h)
}

/// WinGCreateHalftonePalette(): a palette of the halftone colours,
/// GDI's.
fn create_halftone_palette(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    palette::create_halftone_palette(cpu, &[0])
}

/// WinGCreateHalftoneBrush(hdc, color, dither): a brush of `color`. WinG
/// dithers it in the halftone palette's colours with the dither type
/// asked for; the solid brush of the colour stands in for the pattern,
/// which GDI then draws in the nearest colour.
fn create_halftone_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    gdi32::create_solid_brush(cpu, &[args[1]])
}

/// WinGStretchBlt(dest, x, y, width, height, source, x, y, width,
/// height): StretchBlt with SRCCOPY, dropping rows and columns
/// (COLORONCOLOR) as WinG does, the destination's stretch mode put back
/// after.
fn stretch_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dest = args[0];
    let old = dc::set_stretch_blt_mode(cpu, &[dest, COLORONCOLOR])?;
    let mut all = args[..10].to_vec();
    all.push(SRCCOPY);
    let result = draw::stretch_blt(cpu, &all);
    if old != 0 {
        dc::set_stretch_blt_mode(cpu, &[dest, old])?;
    }
    result
}

/// WinGBitBlt(dest, x, y, width, height, source, x, y): BitBlt with
/// SRCCOPY.
fn bit_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut all = args[..8].to_vec();
    all.push(SRCCOPY);
    draw::bit_blt(cpu, &all)
}

#[cfg(test)]
mod tests {
    use super::APIS;

    /// WinG's WING32.DLL numbers its exports 1 to 10 by the alphabetical
    /// order of their names, and a program that imports one by ordinal
    /// gets that function.
    #[test]
    fn ordinals_follow_the_names_alphabetical_order() {
        let mut names: Vec<&str> = APIS.iter().map(|a| a.name).collect();
        names.sort_unstable();
        for api in APIS {
            let place = names.iter().position(|&n| n == api.name).unwrap();
            assert_eq!(api.ordinal as usize, place + 1, "{}", api.name);
        }
    }
}
