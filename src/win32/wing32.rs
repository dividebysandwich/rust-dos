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
//! `windows_version`, as on a machine where a game's setup installed WinG,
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
/// or 0 for a bitmap that isn't a DIB section. `info`, unless it is
/// null, gets the header (`info_header`) and 4 bytes of 0, one colour,
/// as on Windows 98 SE (fixtures/probe-win16-wing-palette). There a
/// deleted bitmap, a null handle or a palette gives the pointer and the
/// header of an earlier call; here they give 0, a choice made so that no
/// program gets the address of memory that is gone.
fn get_dib_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, info) = (args[0], args[1]);
    if info != 0 {
        let header = info_header(cpu, handle);
        for (i, byte) in header.into_iter().chain([0; 4]).enumerate() {
            cpu.bus.guest_write_8(info + i as u32, byte);
        }
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    let dib = gdi32::gdi(cpu).bitmap(handle).and_then(|b| b.dib.as_ref());
    Some(dib.map_or(0, |dib| dib.bits))
}

/// What WinGGetDIBPointer, WING32's and the 16-bit WING's, writes as the
/// BITMAPINFOHEADER of the bitmap `handle`: all 0 for one that isn't a
/// DIB section.
pub(crate) fn info_header(cpu: &mut Cpu, handle: u32) -> [u8; BITMAPINFOHEADER_SIZE as usize] {
    let mut header = [0; BITMAPINFOHEADER_SIZE as usize];
    gdi32::init(cpu);
    if let Some(dib) = gdi32::gdi(cpu).bitmap(handle).and_then(|b| b.dib.as_ref()) {
        let n = dib.header.len().min(header.len());
        header[..n].copy_from_slice(&dib.header[..n]);
    }
    header
}

/// The address and the size of the bits of the DIB section `handle`.
pub(crate) fn dib_section_bits(cpu: &mut Cpu, handle: u32) -> Option<(u32, u32)> {
    gdi32::init(cpu);
    let bitmap = gdi32::gdi(cpu).bitmap(handle)?;
    let dib = bitmap.dib.as_ref()?;
    Some((dib.bits, bitmap.row_bytes()))
}

/// `win16::global::mend_wing_blocks` with GDI's bitmaps.
pub(crate) fn mend_wing_blocks(win32: &mut super::Win32) {
    let gdi = &win32.gdi;
    crate::win16::global::mend_wing_blocks(&mut win32.win16, |bitmap| {
        Some(gdi.bitmap(bitmap)?.dib.as_ref()?.bits)
    });
}

/// WinGCreateHalftonePalette(): a new palette of WinG's halftone colours
/// (`palette::wing_halftone_colors`).
fn create_halftone_palette(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let colors = palette::wing_halftone_colors();
    Some(palette::add_halftone(cpu, &colors, 10..246))
}

/// The 16-bit WING's. On a display that is no palette device the static
/// colours at its ends are PC_NOCOLLAPSE too, where WING32's aren't
/// (Windows 98 SE at 16 bits a pixel, and WING32's at 24 too,
/// fixtures/probe-win16-wing-palette).
pub(crate) fn create_halftone_palette16(cpu: &mut Cpu) -> u32 {
    let colors = palette::wing_halftone_colors();
    let flagged = if palette::palette_device(cpu) {
        10..246
    } else {
        0..256
    };
    palette::add_halftone(cpu, &colors, flagged)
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
/// (COLORONCOLOR, STRETCH_DELETESCANS), the destination's stretch mode
/// put back after. The WinG help (WING.HLP, WinGStretchBlt, Comments)
/// says that it "uses the STRETCH_DELETESCANS mode when expanding or
/// shrinking an image", for the 16-bit WING.DLL's call as for this
/// one's. It keeps 32 bits of each value: no probe has shown whether
/// WinG cuts them to 16 as GDI32's StretchBlt does (#4792).
pub(crate) fn stretch_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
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
/// SRCCOPY, with 32 bits of each value, as WinGStretchBlt keeps them.
fn bit_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut all = args[..8].to_vec();
    all.push(SRCCOPY);
    draw::bit_blt(cpu, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: u32 = 0x5000;

    /// WinGGetDIBPointer writes the header and one colour of 0, also for
    /// a bitmap that has no bits to point at, as on Windows 98 SE
    /// (fixtures/probe-win16-wing-palette).
    #[test]
    fn get_dib_pointer_writes_the_header() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.processes.push(Default::default());
        crate::win32::process(&mut cpu).tib = 0x2000;
        crate::win32::memory::init_test_pool(&mut cpu.bus);
        let header: [u32; 10] = [40, 37, -5i32 as u32, 0x0008_0001, 0, 0, 0, 0, 0, 0];
        for (i, v) in header.into_iter().enumerate() {
            cpu.bus.guest_write_32(INFO + 4 * i as u32, v);
        }
        let dc = create_dc(&mut cpu, &[]).unwrap();
        let wing = create_bitmap(&mut cpu, &[dc, INFO, 0]).unwrap();
        let mono = bitmap::create_bitmap(&mut cpu, &[37, 5, 1, 1, 0]).unwrap();
        let mut got = |handle: u32| {
            for i in 0..12 {
                cpu.bus.guest_write_32(INFO + 4 * i, 0x5555_5555);
            }
            let bits = get_dib_pointer(&mut cpu, &[handle, INFO]).unwrap();
            let words: Vec<u32> = (0..12)
                .map(|i| cpu.bus.guest_read_32(INFO + 4 * i))
                .collect();
            (bits != 0, words)
        };
        let mut want = header.to_vec();
        want[5] = 200; // biSizeImage
        want[8] = 256; // biClrUsed
        want.extend([0, 0x5555_5555]);
        assert_eq!(got(wing), (true, want));
        let mut nothing = vec![0; 11];
        nothing.push(0x5555_5555);
        assert_eq!(got(mono), (false, nothing));
    }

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
