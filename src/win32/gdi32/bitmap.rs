//! Bitmaps: GDI's own (device-dependent, monochrome or the display's
//! depth), DIB sections, whose bits are in the program's memory, and the
//! conversions between them and the DIBs programs pass in their memory.

use super::draw::{self, Source};
use super::surface::{self, Surface, Target};
use super::{
    Bitmap, Dib, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY, FALSE,
    GDI_ERROR, Kind, Pattern, TRUE, add, gdi, init, set_error,
};
use super::{dc, upload};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::shims::Shim;
use crate::win32::shims::win31::{dib_costs, gdi_heap};
use crate::win32::user32::{read_words, write_words};

const BI_RGB: u32 = 0;
pub(super) const BI_RLE8: u32 = 1;
pub(super) const BI_RLE4: u32 = 2;
pub(super) const BI_BITFIELDS: u32 = 3;
const DIB_RGB_COLORS: u32 = 0;
pub(super) const DIB_PAL_COLORS: u32 = 1;
const CBM_INIT: u32 = 4;
/// The most bytes a bitmap's pixels take.
pub const MAX_BITS: usize = 64 << 20;

/// A DIB's header, as a BITMAPINFO at an address says it.
#[derive(Clone, Debug, Default)]
pub struct DibInfo {
    pub width: i32,
    /// Negative for rows that run top down.
    pub height: i32,
    pub bpp: u32,
    pub compression: u32,
    pub colors: Vec<u32>,
    pub masks: [u32; 3],
    /// The header's size, and where the color table starts after it.
    pub header_size: u32,
    pub image_size: u32,
    /// A BITMAPCOREHEADER, whose colors are RGBTRIPLEs.
    pub core: bool,
    /// How many entries its color table has.
    pub table_len: u32,
    /// biXPelsPerMeter and biYPelsPerMeter, and biClrImportant.
    pub resolution: [u32; 2],
    pub important: u32,
    /// With DIB_PAL_COLORS, the logical palette's indices its color
    /// table had, which `colors` has the colors of.
    pub pal_indices: Option<Vec<u16>>,
}

impl DibInfo {
    pub fn abs_height(&self) -> i32 {
        self.height.saturating_abs()
    }

    pub fn top_down(&self) -> bool {
        self.height < 0
    }

    pub fn stride(&self) -> usize {
        surface::dib_stride(self.width, self.bpp)
    }

    /// The bytes of its rows, at most MAX_BITS + 1 (too many).
    pub fn bits_size(&self) -> u32 {
        let size = self.stride().saturating_mul(self.abs_height() as usize);
        size.min(MAX_BITS + 1) as u32
    }

    /// RLE8 or RLE4 codes with biSizeImage 0, which give no size for
    /// the codes. Windows 98 SE's GDI takes none, however much memory
    /// follows them: CreateDIBitmap with CBM_INIT and
    /// CreateDIBPatternBrushPt fail, SetDIBits and SetDIBitsToDevice
    /// return 0 and StretchDIBits GDI_ERROR, each changing nothing
    /// (fixtures/probe-rle-size-zero). Its LoadBitmap and LoadImage
    /// load one from a resource or, with LR_LOADFROMFILE, a file; here
    /// they take the codes' size from the end of either.
    pub fn rle_without_size(&self) -> bool {
        (self.compression == BI_RLE8 || self.compression == BI_RLE4) && self.image_size == 0
    }
}

/// An RGBQUAD as a COLORREF.
fn quad_to_color(q: u32) -> u32 {
    let (b, g, r) = (q & 0xFF, (q >> 8) & 0xFF, (q >> 16) & 0xFF);
    r | g << 8 | b << 16
}

fn color_to_quad(c: u32) -> u32 {
    let (r, g, b) = (c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF);
    b | g << 8 | r << 16
}

/// Read the BITMAPINFO at `at`: with DIB_PAL_COLORS its color table's
/// indices are entries of the palette of `hdc`. None if it isn't a DIB
/// GDI draws, or no BITMAPINFO is given: SetDIBits then returns 0 with
/// error 87 (gapse-*.txt).
pub fn read_info(cpu: &mut Cpu, at: u32, usage: u32, hdc: u32) -> Option<DibInfo> {
    read_info_for(cpu, at, usage, hdc, false)
}

/// `read_info`, for a new DIB section with `section`, whose table takes
/// other colors for some indices of DIB_PAL_COLORS.
fn read_info_for(
    cpu: &mut Cpu,
    at: u32,
    usage: u32,
    hdc: u32,
    section: bool,
) -> Option<DibInfo> {
    if at == 0 {
        return None;
    }
    let size = cpu.bus.guest_read_32(at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mut info = DibInfo::default();
    if size == 12 {
        let w = read_words(cpu, at + 4, 2);
        info.width = w[0] as u16 as i16 as i32;
        info.height = (w[0] >> 16) as u16 as i16 as i32;
        info.bpp = w[1] >> 16;
        info.core = true;
    } else if size >= 40 {
        let w = read_words(cpu, at, 10);
        info.width = w[1] as i32;
        info.height = w[2] as i32;
        info.bpp = w[3] >> 16;
        info.compression = w[4];
        info.image_size = w[5];
        info.resolution = [w[6], w[7]];
        info.table_len = w[8];
        info.important = w[9];
    } else {
        return None;
    }
    info.header_size = size;
    if !matches!(info.bpp, 1 | 4 | 8 | 16 | 24 | 32) || info.width < 0 {
        return None;
    }
    // Rows that take more than a bitmap may: GDI makes no room for them.
    if info.bits_size() as usize > MAX_BITS {
        return None;
    }
    let colors_at = at + size;
    match info.compression {
        BI_BITFIELDS if info.bpp == 16 || info.bpp == 32 => {
            let m = if size >= 52 {
                read_words(cpu, at + 40, 3)
            } else {
                read_words(cpu, colors_at, 3)
            };
            info.masks = [m[0], m[1], m[2]];
            if size < 52 {
                info.header_size = size;
            }
        }
        BI_RGB | BI_RLE8 | BI_RLE4 => info.masks = surface::default_masks(info.bpp),
        _ => return None,
    }
    if info.bpp <= 8 {
        let max = 1u32 << info.bpp;
        let n = if info.table_len == 0 || info.table_len > max {
            max
        } else {
            info.table_len
        };
        info.table_len = n;
        info.colors = match usage {
            DIB_PAL_COLORS => {
                let selected = gdi(cpu).dc(hdc).map(|d| d.attrs.palette);
                let palette = selected
                    .and_then(|p| gdi(cpu).palette(p))
                    .map(|p| p.entries.clone())
                    .unwrap_or_default();
                let indices: Vec<u16> = (0..n)
                    .map(|i| cpu.bus.guest_read_16(colors_at + 2 * i))
                    .collect();
                // A PC_EXPLICIT entry is the system palette's color, on a
                // palette device. Elsewhere a section gets a VGA color, and
                // a DIB given to SetDIBits and the like that color without
                // its blue. An index past the palette's end is black in a
                // section and else the first entry
                // (fixtures/probe-dib-explicit-palette, on 8 and 16-bit
                // displays; deeper ones are taken to be as the 16-bit one).
                let system = super::palette::palette_device(cpu)
                    .then(|| super::palette::system_colors(cpu));
                let colors = indices
                    .iter()
                    .map(|&index| {
                        let past = if section { None } else { palette.first() };
                        let e = palette.get(index as usize).or(past);
                        let e = e.copied().unwrap_or([0; 4]);
                        if e[3] & super::palette::PC_EXPLICIT != 0 {
                            return match &system {
                                Some(system) => system[e[0] as usize],
                                None => {
                                    let color = super::palette::explicit_color(e[0] as u32);
                                    if section { color } else { color & 0xFFFF }
                                }
                            };
                        }
                        e[0] as u32 | (e[1] as u32) << 8 | (e[2] as u32) << 16
                    })
                    .collect();
                info.pal_indices = Some(indices);
                colors
            }
            _ if info.core => (0..n)
                .map(|i| {
                    let mut b = [0u8; 3];
                    cpu.bus.guest_read_bytes(colors_at + 3 * i, &mut b);
                    b[2] as u32 | (b[1] as u32) << 8 | (b[0] as u32) << 16
                })
                .collect(),
            _ => read_words(cpu, colors_at, n as usize)
                .into_iter()
                .map(quad_to_color)
                .collect(),
        };
    } else {
        info.table_len = 0;
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(info)
}

/// The bytes of the color table `info` has after its header, as
/// `usage` has it (DIB_PAL_COLORS: 16-bit indices).
fn table_bytes(info: &DibInfo, usage: u32) -> u32 {
    let entry = if usage == DIB_PAL_COLORS {
        2
    } else if info.core {
        3
    } else {
        4
    };
    let masks = if info.compression == BI_BITFIELDS && info.header_size < 52 {
        12
    } else {
        0
    };
    info.table_len * entry + masks
}

/// A BITMAP structure for GetObjectA. Windows 98 SE keeps a bitmap's
/// size as signed 16-bit numbers and gives those: a DIB section of 0xFFFF
/// rows is -1 high (fixtures/probe-gdi-upload, gaps.c).
pub fn bitmap_struct(b: &Bitmap) -> Vec<u8> {
    let bits = b.dib.as_ref().map_or(0, |d| d.bits);
    let mut out = Vec::with_capacity(24);
    let signed = |size: i32| size as i16 as i32 as u32;
    for v in [0, signed(b.width), signed(b.height), b.stride] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&b.planes.to_le_bytes());
    out.extend_from_slice(&b.bpp.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out
}

/// The depth a requested one is made: 1, 4, 8, 16, 24 or 32.
fn round_depth(bpp: u32) -> Option<u16> {
    Some(match bpp {
        0 => return None,
        1 => 1,
        2..=4 => 4,
        5..=8 => 8,
        9..=16 => 16,
        17..=24 => 24,
        25..=32 => 32,
        _ => return None,
    })
}

/// A new bitmap of GDI's, its pixels 0, in the display's format for its
/// depth.
pub fn new_ddb(cpu: &mut Cpu, width: i32, height: i32, bpp: u16) -> u32 {
    new_ddb_with(cpu, width, height, bpp, &[])
}

/// A new bitmap of GDI's, its rows `init` (those it hasn't 0), in the
/// display's format for its depth. It has them when it joins Windows
/// 3.1's GDI heap, which copies them.
pub fn new_ddb_with(cpu: &mut Cpu, width: i32, height: i32, bpp: u16, init: &[u8]) -> u32 {
    let masks = surface::ddb_masks(cpu, bpp as u32);
    let display = bpp as u32 == super::dc::device_depth(cpu);
    new_ddb_in(cpu, width, height, bpp, masks, display, init)
}

/// A new bitmap of GDI's, its rows `init` (those it hasn't 0), of
/// `masks`, and of the display if `display` (`Bitmap::display`).
fn new_ddb_in(
    cpu: &mut Cpu,
    width: i32,
    height: i32,
    bpp: u16,
    masks: [u32; 3],
    display: bool,
    init: &[u8],
) -> u32 {
    let stride = surface::ddb_stride(width, bpp as u32) as u32;
    let size = stride as usize * height as usize;
    if size > MAX_BITS {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return 0;
    }
    let mut bits = vec![0; size];
    let n = size.min(init.len());
    bits[..n].copy_from_slice(&init[..n]);
    let fresh = if init.is_empty() {
        vec![true; height.max(0) as usize]
    } else {
        Vec::new()
    };
    add(
        cpu,
        Kind::Bitmap {
            bitmap: Bitmap {
                width,
                height,
                bpp,
                planes: 1,
                stride,
                bits,
                masks: Since(masks),
                display: Since(display),
                fresh: Since(fresh),
                ..Bitmap::default()
            },
        },
    )
}

/// A printer DC's page (print.rs): a bitmap of GDI's of `width` by
/// `height` white pixels of 32 bits, 0 if it is too big.
pub fn new_page(cpu: &mut Cpu, width: i32, height: i32) -> u32 {
    let page = new_ddb_in(cpu, width, height, 32, surface::default_masks(32), false, &[]);
    // No program gets a page's handle, and the printer reads `bits`.
    gdi_heap::bitmap_freed(cpu, page);
    if let Some(b) = gdi(cpu).bitmap_mut(page) {
        b.bits.fill(0xFF);
        b.fresh.clear();
    }
    page
}

/// The default bitmap, which a bitmap of no size is, and which a new
/// memory DC has selected.
pub fn default_bitmap(cpu: &mut Cpu) -> u32 {
    init(cpu);
    super::handle(super::DEFAULT_BITMAP as usize)
}

/// The size of the bitmap of GDI's a program asks for with `width` and
/// `height`. GDI has 16-bit sizes on Windows 95 and 98: 0x10028 is 40,
/// and it makes none of 0x8000 to 0xFFFF pixels, None here (Windows 98
/// SE, fixtures/probe-gdi-upload/modes.c). A DIB section may be larger.
fn ddb_size(width: u32, height: u32) -> Option<(i32, i32)> {
    let (w, h) = (width as i16, height as i16);
    (w >= 0 && h >= 0).then_some((w.into(), h.into()))
}

/// CreateBitmap(width, height, planes, bpp, bits).
pub fn create_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (planes, bpp, bits) = (args[2], args[3], args[4]);
    let size = ddb_size(args[0], args[1]).filter(|_| planes <= 32 && bpp <= 32);
    let Some((w, h)) = size else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    if w == 0 || h == 0 {
        return Some(default_bitmap(cpu));
    }
    let Some(depth) = round_depth(bpp * planes.max(1)) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    let size = surface::ddb_stride(w, depth as u32) * h as usize;
    let mut data = Vec::new();
    if bits != 0 && size <= MAX_BITS {
        data.resize(size, 0);
        cpu.bus.guest_read_bytes(bits, &mut data);
    }
    Some(new_ddb_with(cpu, w, h, depth, &data))
}

/// CreateBitmapIndirect(bitmap).
pub fn create_bitmap_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let w = read_words(cpu, args[0], 6);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let (planes, bpp) = (w[4] & 0xFFFF, w[4] >> 16);
    create_bitmap(cpu, &[w[1], w[2], planes, bpp, w[5]])
}

/// CreateCompatibleBitmap(hdc, width, height): the depth of the DC's
/// bitmap for a memory DC (a DIB section for one that has a DIB
/// section), else the display's. One of a size GDI doesn't have fails
/// without an error code (`ddb_size`).
pub fn create_compatible_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    init(cpu);
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    let Some((w, h)) = ddb_size(args[1], args[2]) else {
        return Some(0);
    };
    if w == 0 || h == 0 {
        return Some(default_bitmap(cpu));
    }
    if super::dc::packed(&dc) {
        let bpp = gdi(cpu).bitmap(dc.attrs.bitmap)?.bpp;
        return Some(new_ddb(cpu, w, h, bpp));
    }
    if dc.kind == super::dc::MEMORY
        && let Some(b) = gdi(cpu).bitmap(dc.attrs.bitmap).map(|b| b.clone_header())
    {
        if let Some(dib) = &b.dib {
            // The new one has the old one's resolution and biClrImportant
            // too (Windows 98 SE, fixtures/probe-win16-wing-palette).
            let kept = |at: usize| {
                let word = dib.header.get(at..at + 4);
                word.map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
            };
            let info = DibInfo {
                width: w,
                height: if dib.top_down { -h } else { h },
                bpp: b.bpp as u32,
                compression: dib.compression,
                colors: dib.colors.clone(),
                masks: dib.masks,
                header_size: 40,
                table_len: dib.colors.len() as u32,
                resolution: [kept(24), kept(28)],
                important: kept(36),
                ..DibInfo::default()
            };
            return Some(make_dib_section(cpu, &info, 0, 0).0);
        }
        if b.bpp == 1 {
            return Some(new_ddb(cpu, w, h, 1));
        }
        // A bitmap of GDI's in the format of the one selected, which
        // may be the desktop's in a mode DirectDraw set.
        return Some(new_ddb_in(cpu, w, h, b.bpp, *b.masks, *b.display, &[]));
    }
    // The probe saw this on the screen's DCs; a memory DC goes by its
    // bitmap above.
    if *dc.one_bit {
        return Some(new_ddb(cpu, w, h, 1));
    }
    let depth = super::dc::device_depth(cpu) as u16;
    Some(new_ddb(cpu, w, h, depth))
}

/// Make a DIB section of `info`'s format: its handle and its bits'
/// address, or (0, 0). Windows 98 SE makes none over 0xFFFF pixels wide or
/// high, and sets no error (fixtures/probe-gdi-upload, gaps.c).
fn make_dib_section(cpu: &mut Cpu, info: &DibInfo, section: u32, offset: u32) -> (u32, u32) {
    let limit = i32::from(u16::MAX);
    if info.width > limit || info.height.unsigned_abs() > limit as u32 {
        return (0, 0);
    }
    if info.bits_size() as usize > MAX_BITS {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return (0, 0);
    }
    let size = info.bits_size().max(1);
    let Some(bits) = dib_bits(cpu, size, section, offset) else {
        return (0, 0);
    };
    let mut header = vec![0u8; 40];
    let words = [
        40,
        info.width as u32,
        info.height as u32,
        1 | info.bpp << 16,
        info.compression,
        info.bits_size(),
        // The resolution and biClrImportant are kept as the program gave
        // them, where the size of the bits is GDI's own (Windows 98 SE,
        // fixtures/probe-win16-wing-palette).
        info.resolution[0],
        info.resolution[1],
        if info.bpp <= 8 {
            info.colors.len() as u32
        } else {
            0
        },
        info.important,
    ];
    for (i, w) in words.iter().enumerate() {
        header[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    let handle = add(
        cpu,
        Kind::Bitmap {
            bitmap: Bitmap {
                width: info.width,
                height: info.abs_height(),
                bpp: info.bpp as u16,
                planes: 1,
                stride: info.stride() as u32,
                bits: Vec::new(),
                dib: Some(Dib {
                    bits,
                    header,
                    colors: info.colors.clone(),
                    masks: if info.compression == BI_BITFIELDS {
                        info.masks
                    } else {
                        [0; 3]
                    },
                    top_down: info.top_down(),
                    compression: info.compression,
                    section,
                    offset,
                }),
                ..Bitmap::default()
            },
        },
    );
    if handle == 0 {
        free_dib_bits(cpu, bits, section, offset);
        return (0, 0);
    }
    (handle, bits)
}

/// Where a DIB section's `size` bytes of bits go: pages of GDI's own, or
/// with a file mapping `section`, a view of it from `offset` (a multiple
/// of 4). None with the error set.
fn dib_bits(cpu: &mut Cpu, size: u32, section: u32, offset: u32) -> Option<u32> {
    if section == 0 {
        let bits = crate::win32::kernel32::alloc_pages(cpu, size);
        if bits.is_none() {
            set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        }
        return bits;
    }
    let (view, len) = crate::win32::kernel32::map_dib_view(cpu, section)?;
    if !offset.is_multiple_of(4) || offset as u64 + size as u64 > len as u64 {
        crate::win32::kernel32::unmap_dib_view(cpu, view);
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return None;
    }
    Some(view + offset)
}

/// Let go of the bits `dib_bits` gave.
pub fn free_dib_bits(cpu: &mut Cpu, bits: u32, section: u32, offset: u32) {
    if section == 0 {
        crate::win32::kernel32::free_pages(cpu, bits);
    } else {
        crate::win32::kernel32::unmap_dib_view(cpu, bits - offset);
    }
}

/// Win16 DIB and DIRDIB take a packed DIB. Its rows follow the colour
/// table in the caller's own block, so drawing updates them in place.
/// See fixtures/probe-win16-dib-driver.
pub fn packed_dc(cpu: &mut Cpu, at: u32, information: bool, driver: u16) -> u32 {
    use super::dc;

    let Some(table) = at.checked_add(40) else {
        return 0;
    };
    if !cpu.bus.guest_probe(at, 40, false)
        || cpu.bus.guest_read_32(at) != 40
        || cpu.bus.guest_read_16(at + 12) != 1
        || !matches!(cpu.bus.guest_read_16(at + 14), 1 | 4 | 8)
        || cpu.bus.guest_read_32(at + 16) != BI_RGB
    {
        return 0;
    }
    let width = cpu.bus.guest_read_32(at + 4) as i32;
    let info = if width <= 0 {
        // A nonpositive width gives an empty clip. Keep the signed
        // device dimensions apart from the empty bitmap.
        DibInfo {
            height: cpu.bus.guest_read_32(at + 8) as i32,
            bpp: cpu.bus.guest_read_16(at + 14) as u32,
            ..DibInfo::default()
        }
    } else if let Some(info) = read_info(cpu, at, DIB_RGB_COLORS, 0) {
        info
    } else {
        return 0;
    };
    // Only the addressable colours are read, but the rows follow the
    // full declared table even when biClrUsed exceeds the depth's limit.
    let used = cpu.bus.guest_read_32(at + 32);
    let entries = if used == 0 { 1 << info.bpp } else { used };
    let Some(bits) = entries.checked_mul(4).and_then(|n| table.checked_add(n)) else {
        return 0;
    };
    if !information
        && width > 0
        && info.height > 0
        && !cpu.bus.guest_probe(bits, info.bits_size() as usize, true)
    {
        return 0;
    }
    let mut header = vec![0; 40];
    cpu.bus.guest_read_bytes(at, &mut header);
    let kind = if information { dc::INFO } else { dc::MEMORY };
    let hdc = dc::new_dc(cpu, kind);
    if hdc == 0 {
        return 0;
    }
    let bitmap = Bitmap {
        width: info.width,
        height: info.abs_height(),
        planes: 1,
        bpp: info.bpp as u16,
        stride: info.stride() as u32,
        dc: hdc,
        dib: Some(Dib {
            top_down: info.top_down(),
            bits,
            header,
            colors: info.colors,
            ..Dib::default()
        }),
        ..Bitmap::default()
    };
    let handle = add(cpu, Kind::Bitmap { bitmap });
    if handle == 0 {
        super::free(cpu, hdc);
        return 0;
    }
    dc::with(cpu, hdc, |d| {
        d.flags = dc::PACKED_DIB | u32::from(driver);
        d.attrs.bitmap = handle;
        *d.attrs.bitmap_size = Some((width, info.height));
    });
    hdc
}

/// CreateDIBSection(hdc, info, usage, bits, section, offset).
pub fn create_dib_section(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, at, usage, out, section, offset) =
        (args[0], args[1], args[2], args[3], args[4], args[5]);
    init(cpu);
    if out != 0 {
        cpu.bus.guest_write_32(out, 0);
    }
    if usage > DIB_PAL_COLORS || at == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let Some(info) = read_info_for(cpu, at, usage, hdc, true) else {
        if cpu.bus.guest_faulted() {
            return None;
        }
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    if info.compression == BI_RLE8 || info.compression == BI_RLE4 {
        // A compressed DIB section fails without an error.
        return Some(0);
    }
    if info.width == 0 || info.height == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let (handle, bits) = make_dib_section(cpu, &info, section, offset);
    if out != 0 && handle != 0 {
        cpu.bus.guest_write_32(out, bits);
    }
    Some(handle)
}

/// For LoadImageA with LR_CREATEDIBSECTION: the RLE8 or RLE4 DIB
/// `info`, its codes at `bits`, unpacked into a DIB section of plain
/// rows, which CreateDIBSection itself refuses to make compressed. Its
/// handle, or 0 if it can't be made; None for a DIB that isn't
/// compressed. Windows 95 and 98 load such a bitmap: Beasts and
/// Bumpkins loads its fonts this way and has no fallback.
pub fn unpacked_dib_section(cpu: &mut Cpu, info: &DibInfo, bits: u32) -> Option<u32> {
    if info.compression != BI_RLE8 && info.compression != BI_RLE4 {
        return None;
    }
    init(cpu);
    // RLE codes run from the bottom row: a top-down one isn't a DIB.
    if info.width <= 0 || info.height <= 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let plain = DibInfo {
        compression: BI_RGB,
        image_size: 0,
        ..info.clone()
    };
    let (handle, to) = make_dib_section(cpu, &plain, 0, 0);
    if handle != 0 {
        let rows = read_rle(cpu, info, bits);
        cpu.bus.guest_write_bytes(to, &rows);
    }
    Some(handle)
}

/// Whether a DIB's color table is black and then white, which makes
/// CreateDIBitmap's bitmap monochrome.
fn black_and_white(info: &DibInfo) -> bool {
    info.bpp == 1 && info.colors.len() == 2 && info.colors[0] == 0 && info.colors[1] == 0xFFFFFF
}

/// CreateDIBitmap(hdc, header, init, bits, info, usage). Windows 98 SE
/// makes nothing without a DC, from Win16 or Win32
/// (fixtures/probe-gdi-upload/edge.c), and nothing more than 0x7FFF
/// pixels wide or, from the bottom up, high: only the height of a
/// top-down header goes by its low 16 bits (modes.c, `ddb_size`).
pub fn create_di_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, header, flags, bits, at, usage) =
        (args[0], args[1], args[2], args[3], args[4], args[5]);
    init(cpu);
    if header == 0 || hdc == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let size = cpu.bus.guest_read_32(header);
    let (width, height) = if size == 12 {
        let w = cpu.bus.guest_read_32(header + 4);
        (w as u16 as i16 as i32, (w >> 16) as u16 as i16 as i32)
    } else {
        (
            cpu.bus.guest_read_32(header + 4) as i32,
            cpu.bus.guest_read_32(header + 8) as i32,
        )
    };
    let limit = i32::from(i16::MAX);
    let size = ddb_size(width as u32, height.unsigned_abs());
    let Some((width, height)) = size.filter(|_| (0..=limit).contains(&width) && height <= limit)
    else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    let info = if at != 0 {
        read_info(cpu, at, usage, hdc)
    } else {
        None
    };
    // RLE codes of no size (biSizeImage 0) make nothing, with error 87
    // (gaps.c's MORE_ERRORS, gapse-*.txt).
    if flags & CBM_INIT != 0 && bits != 0 && info.as_ref().is_some_and(DibInfo::rle_without_size)
    {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let mono = info.as_ref().is_some_and(black_and_white);
    let handle = if width == 0 || height == 0 {
        default_bitmap(cpu)
    } else if mono {
        new_ddb(cpu, width, height, 1)
    } else {
        let Some(h) = create_compatible_bitmap(cpu, &[hdc, width as u32, height as u32]) else {
            return Some(0);
        };
        h
    };
    if handle != 0 && flags & CBM_INIT != 0 && bits != 0 && at != 0 {
        // The first SetDIBits into the new bitmap, with its time. With
        // `Shim::Win31DibCosts`, uncompressed black-and-white bits take
        // WfW 3.11's conversion to the display's format, and no extra
        // below: its CBM_INIT took that much more than CreateDIBitmap
        // without it (24.06 ms against `rgb1_set`'s 23.58 at 416x158 on
        // the 486 at 8 bits, `mono_init_rgb1_*` and `mono_empty_rgb1_*`
        // of `m-*-trio64-w16-8-wfw311.txt`), whatever bitmap it made,
        // which the probe didn't read (#4757).
        let display = mono
            && info.as_ref().is_some_and(|i| {
                // As CALM16 timed it: DIB_RGB_COLORS, a BITMAPINFOHEADER.
                i.compression == BI_RGB && !i.top_down() && i.pal_indices.is_none() && !i.core
            })
            && crate::win16::has_task_shim(cpu, Shim::Win31DibCosts);
        let set = set_bits(cpu, handle, 0, height as u32, bits, at, usage, hdc, display);
        let made_mono = gdi(cpu)
            .bitmap(handle)
            .is_some_and(|b| b.dib.is_none() && b.bpp == 1);
        // One the DC makes 1-bit for RLE codes (`Dc::one_bit`) takes no
        // extra (`marked_` of fixtures/probe-gdi-upload's `p-`).
        if made_mono && mono && !display && set.is_some() && !cpu.bus.guest_faulted() {
            let pixels = width as u64 * height as u64;
            let ins = upload::mono_init_instructions(cpu.model, dc::device_depth(cpu), pixels);
            upload::take(cpu, ins);
        }
    }
    Some(handle)
}

/// The pixels of the bitmap `handle` as a surface: all of it.
fn bitmap_surface(cpu: &mut Cpu, handle: u32) -> Option<Surface> {
    Surface::load_all(cpu, Target::Bitmap(handle))
}

/// The rows `top` to before `end` of the bitmap `handle` (cut to it),
/// for a function that only reads them.
fn bitmap_rows(cpu: &mut Cpu, handle: u32, top: i32, end: i32) -> Option<Surface> {
    let rows = super::Rect::new(0, top, i32::MAX, end);
    Surface::area_to_read(cpu, Target::Bitmap(handle), rows)
}

/// The bitmap `handle`'s header, with the size its surface loads with:
/// in Windows 3.1's GDI heap, the size its device BITMAP says, which the
/// program may have changed since (`gdi_heap::refresh`). A size taken
/// before the surface is loaded would index rows it doesn't have.
fn header(cpu: &mut Cpu, handle: u32) -> Option<Bitmap> {
    gdi_heap::refresh(cpu, handle);
    gdi(cpu).bitmap(handle).map(|b| b.clone_header())
}

/// GetBitmapBits(bitmap, count, bits): the first `count` bytes of its
/// rows, top first, each a whole number of words, and how many. Windows
/// 98 SE stops within a row, gives 0 with ERROR_INVALID_PARAMETER for a
/// count of 0 or less, and 0 without a buffer
/// (fixtures/probe-dib-to-16bit).
pub fn get_bitmap_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, count, out) = (args[0], args[1] as usize, args[2]);
    // In Windows 3.1's GDI heap, the bitmap's own bits, at the size it was
    // made with (`gdi_heap::own_bits`). Asking for the size alone leaves
    // bmBits where the program put it.
    if out == 0
        && let Some(size) = gdi_heap::own_size(cpu, handle)
    {
        return Some(size as u32);
    }
    if let Some((bits, scan)) = gdi_heap::own_bits(cpu, handle) {
        let n = (count / scan.max(1) * scan).min(bits.len());
        cpu.bus.guest_write_bytes(out, &bits[..n]);
        return Some(n as u32);
    }
    let Some(b) = gdi(cpu).bitmap(handle).map(|b| b.clone_header()) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if args[1] as i32 <= 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    if out == 0 {
        return Some(0);
    }
    let stride = surface::ddb_stride(b.width, b.bpp as u32);
    let count = count.min(stride * b.height as usize);
    let rows = count.div_ceil(stride.max(1));
    let Some(s) = bitmap_rows(cpu, handle, 0, rows as i32) else {
        return Some(0);
    };
    let mut data = Vec::with_capacity(count);
    for y in 0..rows {
        let start = y * s.stride;
        let part = stride.min(count - data.len());
        data.extend_from_slice(&s.data[start..start + part]);
    }
    cpu.bus.guest_write_bytes(out, &data);
    Some(data.len() as u32)
}

/// SetBitmapBits(bitmap, count, bits): the first `count` bytes of its
/// rows, as GetBitmapBits.
pub fn set_bitmap_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, count, at) = (args[0], args[1] as usize, args[2]);
    // In Windows 3.1's GDI heap, the bitmap's own bits, at the size it was
    // made with, as GetBitmapBits.
    if let Some((bits, scan)) = gdi_heap::own_bits(cpu, handle) {
        let n = (count / scan.max(1) * scan).min(bits.len());
        let mut data = vec![0u8; n];
        cpu.bus.guest_read_bytes(at, &mut data);
        if cpu.bus.guest_faulted() {
            return None;
        }
        gdi_heap::set_own_bits(cpu, handle, &data);
        if n > 0
            && let Some(b) = gdi(cpu).bitmap_mut(handle)
        {
            *b.fresh = Vec::new();
        }
        return Some(n as u32);
    }
    let Some(b) = gdi(cpu).bitmap(handle).map(|b| b.clone_header()) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if args[1] as i32 <= 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let stride = surface::ddb_stride(b.width, b.bpp as u32);
    let Some(mut s) = bitmap_surface(cpu, handle) else {
        return Some(0);
    };
    let count = count.min(stride * b.height as usize);
    let mut data = vec![0u8; count];
    cpu.bus.guest_read_bytes(at, &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    for (y, row) in data.chunks(stride).enumerate() {
        // Through `put`, so the surface knows it changed.
        let start = y * s.stride;
        s.data[start..start + row.len()].copy_from_slice(row);
    }
    if count > 0 {
        let v = s.get(0, 0);
        s.put(0, 0, v);
    }
    s.store(cpu);
    Some(count as u32)
}

/// The colors a DIB of `bpp` bits a pixel gets when it is made from a
/// bitmap that has none: black and white, the 16 VGA colors, or the
/// halftone palette.
fn default_table(bpp: u32) -> Vec<u32> {
    match bpp {
        1 => vec![0x000000, 0xFFFFFF],
        4 => vec![
            0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0x808080,
            0xC0C0C0, 0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF,
        ],
        _ => super::palette::halftone_colors(),
    }
}

/// The 5:6:5 masks of a 16-bit display's bitmaps.
const HIGH_COLOR_MASKS: [u32; 3] = [0xF800, 0x07E0, 0x001F];

/// The 16 colors GetDIBits gives at 4 bits from a 16-bit display's
/// bitmap: the VGA's, with light grey at 7 and dark grey at 8.
const HIGH_COLOR_VGA: [u32; 16] = [
    0x000000, 0x000080, 0x008000, 0x008080, 0x800000, 0x800080, 0x808000, 0xC0C0C0, 0x808080,
    0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF,
];

/// What Windows 98 SE adds to the distance to light grey when it picks
/// a 4-bit index. Any value from 834 to 881 gives the indices it gave.
const HIGH_COLOR_GREY_COST: u32 = 850;

/// The color table GetDIBits writes when it reads a bitmap of a 16-bit
/// (5:6:5) display at `bpp` bits a pixel (8, 4 or 1). Windows 98 SE gave
/// these, and the indices of `high_color_index`, on an S3 Trio64 at 16
/// bits for all 65,536 values a pixel can have, and the same for 16 of
/// them with a logical palette selected (fixtures/probe-getdibits-depth):
///
/// - 8 bits: a cube of 8 reds, 8 greens and 4 blues, with red and green
///   at 00 20 40 60 80 A0 C0 FF and blue at 00 40 80 FF.
/// - 4 bits: `HIGH_COLOR_VGA`.
/// - 1 bit: black and white.
fn high_color_table(bpp: u32) -> Vec<u32> {
    const LEVELS: [u32; 8] = [0x00, 0x20, 0x40, 0x60, 0x80, 0xA0, 0xC0, 0xFF];
    match bpp {
        8 => (0..256)
            .map(|i| {
                LEVELS[i >> 5] | LEVELS[i >> 2 & 7] << 8 | [0x00, 0x40, 0x80, 0xFF][i & 3] << 16
            })
            .collect(),
        4 => HIGH_COLOR_VGA.to_vec(),
        _ => vec![0x000000, 0xFFFFFF],
    }
}

/// The index GetDIBits gives the 16-bit display's pixel `v` (5:6:5) in
/// column `x` at `bpp` bits a pixel, as `high_color_table`'s probe
/// measured it:
///
/// - 8 bits: the top 3 bits of red and of green and the top 2 of blue.
/// - 4 bits: the nearest of `HIGH_COLOR_VGA`'s colors by the sum of the
///   squared differences, red, green and blue each taken as its top 5
///   bits times 8, with `HIGH_COLOR_GREY_COST` added to light grey's;
///   the later index of two as near.
/// - 1 bit: `MonoRule::Masks565`, SetDIBits' rule for these bits: in
///   an even column, white wherever green's top bit is set. Every value
///   went so in an even and in an odd column.
fn high_color_index(v: u32, x: i32, bpp: u32) -> u32 {
    let (r, g, b) = (v >> 11 & 0x1F, v >> 5 & 0x3F, v & 0x1F);
    match bpp {
        8 => (r >> 2) << 5 | (g >> 3) << 2 | b >> 3,
        4 => {
            let pixel = [r << 3, (g >> 1) << 3, b << 3];
            let mut best = (u32::MAX, 0);
            for (i, &c) in HIGH_COLOR_VGA.iter().enumerate() {
                let entry = [c & 0xFF, c >> 8 & 0xFF, c >> 16];
                let mut d: u32 = pixel.iter().zip(entry).map(|(&p, e)| p.abs_diff(e).pow(2)).sum();
                if i == 7 {
                    d += HIGH_COLOR_GREY_COST;
                }
                if d <= best.0 {
                    best = (d, i as u32);
                }
            }
            best.1
        }
        _ => MonoRule::Masks565.white(0, v, x) as u32,
    }
}

/// The scan line `scan` of a DIB of `info`'s height as a row of the
/// bitmap, the top first.
fn row_of_scan(info: &DibInfo, height: i32, scan: i32) -> i32 {
    if info.top_down() {
        scan
    } else {
        height - 1 - scan
    }
}

/// GetDIBits(hdc, bitmap, start, lines, bits, info, usage).
pub fn get_di_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, handle, start, lines, out, at, usage) = (
        args[0], args[1], args[2], args[3], args[4], args[5], args[6],
    );
    if gdi(cpu).dc(hdc).is_none() {
        set_error(
            cpu,
            if hdc == 0 {
                ERROR_INVALID_PARAMETER
            } else {
                ERROR_INVALID_HANDLE
            },
        );
        return Some(0);
    }
    // In Windows 3.1's GDI heap, bmBits points at the bitmap's own bits
    // again, which it reads at the size the device BITMAP says. A call
    // that asks only for the format reads no bits and leaves bmBits be.
    if out != 0 {
        gdi_heap::repoint(cpu, handle);
    }
    let Some(b) = header(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if lines == 0 && out != 0 {
        // Windows 95 doesn't take 0 scan lines.
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let size = cpu.bus.guest_read_32(at);
    if size != 12 && size < 40 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let core = size == 12;
    let bpp_at = if core { at + 10 } else { at + 14 };
    let bpp = cpu.bus.guest_read_16(bpp_at) as u32;
    let bitmap_bpp = b.bpp as u32 * b.planes as u32;
    if bpp == 0 {
        // Fill in the header with the bitmap's format; its masks, if it
        // has any, are for a call that names the depth.
        if out != 0 {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
        let stride = surface::dib_stride(b.width, bitmap_bpp);
        if core {
            cpu.bus.guest_write_16(at + 4, b.width as u16);
            cpu.bus.guest_write_16(at + 6, b.height as u16);
            cpu.bus.guest_write_16(at + 8, 1);
            cpu.bus.guest_write_16(at + 10, bitmap_bpp as u16);
        } else {
            let height = match &b.dib {
                Some(d) if d.top_down => -b.height,
                _ => b.height,
            };
            let compression = if bitmap_bpp == 16 || bitmap_bpp == 32 {
                BI_BITFIELDS
            } else {
                BI_RGB
            };
            // Windows 98 SE leaves biClrImportant as the caller set it
            // and zeroes the resolutions and biClrUsed (gdb.c's Z and Y
            // lines).
            write_words(
                cpu,
                at + 4,
                &[
                    b.width as u32,
                    height as u32,
                    1 | bitmap_bpp << 16,
                    compression,
                    (stride * b.height as usize) as u32,
                    0,
                    0,
                    0,
                ],
            );
        }
        return Some(b.height.max(1) as u32);
    }
    let Some(mut info) = read_info(cpu, at, DIB_RGB_COLORS, hdc) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    if info.compression == BI_RLE8 || info.compression == BI_RLE4 {
        return Some(0);
    }
    // A bitmap of a 16-bit display read at 8, 4 or 1 bits takes Windows'
    // own tables and indices (`high_color_table`).
    let high_color = bpp <= 8
        && b.dib.is_none()
        && bitmap_bpp == 16
        && b.pixel_masks().unwrap_or_else(|| surface::ddb_masks(cpu, 16)) == HIGH_COLOR_MASKS;
    // The color table: the DIB section's own when it has the same depth,
    // else what the depth gets.
    let table: Vec<u32> = if high_color {
        high_color_table(bpp)
    } else if bpp <= 8 {
        match &b.dib {
            Some(d) if bitmap_bpp == bpp => d.colors.clone(),
            _ if bitmap_bpp == 1 && b.dib.is_none() && bpp == 1 => vec![0, 0xFFFFFF],
            // A palette device's bitmap: its indices, with the system
            // palette's colors.
            None if bitmap_bpp == 8 && bpp == 8 => super::palette::system_colors(cpu),
            _ => default_table(bpp),
        }
    } else {
        Vec::new()
    };
    info.colors = table.clone();
    // The masks are the bitmap's at its own depth, else the depth's.
    info.masks = match &b.dib {
        Some(d) if bitmap_bpp == bpp && d.compression == BI_BITFIELDS => d.masks,
        None if bitmap_bpp == bpp && info.compression == BI_BITFIELDS => b
            .pixel_masks()
            .unwrap_or_else(|| surface::ddb_masks(cpu, bpp)),
        _ => surface::default_masks(bpp),
    };
    // Windows 98 SE writes biSizeImage, the image's size, only for a call
    // without the bits; one with the bits leaves it as the caller set it,
    // 0 included. It leaves biClrUsed, biClrImportant and both
    // resolutions alone in either call, and writes the depth's whole
    // table, or BI_BITFIELDS' three masks, whatever biClrUsed holds (0, 1
    // or 0x5555). Win32 calls did so at 8, 16 and 32 bits a pixel for the
    // display's bitmap, a monochrome bitmap and DIB sections of 1, 4, 8,
    // 16, 24 and 32 bits, BI_BITFIELDS ones included, read top down at
    // 8, 4, 1, 16, 24 and 32 bits, at 16 and 32 with BI_BITFIELDS, and
    // with DIB_PAL_COLORS at 8, 4 and 1 (full.c's U and V lines). At 16
    // and 32 bits a pixel the display's, monochrome and 8-bit section's
    // bitmaps did the same bottom up and with DIB_PAL_COLORS at every
    // depth, and with a 108-byte BITMAPV4HEADER, whose later fields
    // stayed as set (gdb.c's M and V4 lines; BITMAPV5HEADER wasn't
    // probed, #4769). Win16's GetDIBits, which comes here too, was probed
    // only in gdb.c's reads of a display bitmap with the bits (#4775).
    // Windows failed some calls that succeed here: #4417, #4778, and at
    // 8 bits a pixel DIB_PAL_COLORS at 4 or 1 bits of a monochrome or
    // display bitmap with biClrUsed 0x5555 (#4767).
    if !core && out == 0 {
        let image = (info.stride() * info.abs_height() as usize) as u32;
        cpu.bus.guest_write_32(at + 20, image);
    }
    if bpp <= 8 {
        let colors_at = at + size;
        let n = 1u32 << bpp;
        // With DIB_PAL_COLORS, a 16-bit display's bitmap gets, for each
        // color of its table, the entry of the DC's palette nearest it,
        // the first of two as near. Windows 98 SE gave that for every
        // word at 8, 4 and 1 bits, with the default palette and with a
        // logical palette selected, realized or not (full.c's P, D, Q
        // and R lines). Other bitmaps' words weren't probed (#4762).
        let hpal = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.palette);
        let nearest = high_color && usage == DIB_PAL_COLORS && gdi(cpu).palette(hpal).is_some();
        for i in 0..n {
            let c = table.get(i as usize).copied().unwrap_or(0);
            if usage == DIB_PAL_COLORS {
                let word = if nearest {
                    super::palette::get_nearest_palette_index(cpu, &[hpal, c])
                        .filter(|&near| near != super::CLR_INVALID)
                        .unwrap_or(i)
                } else {
                    i
                };
                cpu.bus.guest_write_16(colors_at + 2 * i, word as u16);
            } else if core {
                cpu.bus
                    .guest_write_bytes(colors_at + 3 * i, &color_to_quad(c).to_le_bytes()[..3]);
            } else {
                cpu.bus.guest_write_32(colors_at + 4 * i, color_to_quad(c));
            }
        }
        info.table_len = n;
    } else if info.compression == BI_BITFIELDS && size < 52 {
        write_words(cpu, at + size, &info.masks);
    }
    if out == 0 {
        return Some(b.height.max(1) as u32);
    }
    let height = info.abs_height();
    let lines = (lines as i32).min(height - start as i32).max(0);
    // The bitmap's rows of these scan lines, whichever way they go.
    let (top, end) = match lines {
        0 => (0, 0),
        _ => {
            let first = row_of_scan(&info, height, start as i32);
            let last = row_of_scan(&info, height, start as i32 + lines - 1);
            (first.min(last), first.max(last) + 1)
        }
    };
    let Some(src) = bitmap_rows(cpu, handle, top, end) else {
        return Some(0);
    };
    let stride = info.stride();
    let mut dib = Surface::memory(info.width, 1, bpp, table, info.masks);
    let mut copied = 0;
    for i in 0..lines {
        let scan = start as i32 + i;
        let row = row_of_scan(&info, height, scan);
        let at_row = out + (i as usize * stride) as u32;
        if row < 0 || row >= b.height {
            continue;
        }
        dib.data.fill(0);
        for x in 0..info.width.min(b.width) {
            let v = src.get(x, row);
            if high_color {
                dib.put(x, 0, high_color_index(v, x, bpp));
                continue;
            }
            let same = bpp == bitmap_bpp
                && if bpp > 8 {
                    src.masks == dib.masks
                } else {
                    src.colors == dib.colors
                };
            let nv = if same || (bpp == 1 && src.mono) {
                v
            } else {
                dib.value_from(&src, v)
            };
            dib.put(x, 0, nv);
        }
        cpu.bus.guest_write_bytes(at_row, &dib.data[..stride]);
        copied += 1;
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(copied)
}

/// Set rows of the bitmap `handle` from the DIB at `bits` with the header
/// at `at`: `lines` scan lines from `start`, which `bits` begins with.
/// What SetDIBits returns, None if it fails or sets nothing (as it
/// returns 0). Windows 98 SE does it this way for every
/// format (fixtures/probe-gdi-upload, rows.c and ret.c):
///
/// - The scan lines count from the bottom of the DIB's height at the top
///   of the bitmap, whose rows below stay as they were, for a DIB of
///   either row order. Its bits, or its RLE codes from their first row,
///   go on scan `start` onwards, as many as the DIB has from there:
///   SetDIBits returns that count, also for RLE codes that end the
///   bitmap sooner.
/// - It fails, returning 0 and setting nothing, on a bitmap of another
///   width than the DIB's or of fewer rows, at a `start` past its scan
///   lines, and on a bitmap whose depth is neither 1 bit nor the
///   display's, which Windows 9x can't convert into.
/// - `lines` is 16 bits. Of 0x8000 and more, uncompressed bits set
///   nothing and it returns 0; RLE codes set their first row on scan
///   `start`, and it returns `lines` as a negative number, 0 for 0x8000
///   (which sets nothing) and 0xFFFF. The bits of a top-down DIB from a
///   `start` past 0 go on the scan lines below where `start + lines`
///   comes to in 16 bits, if that is under 0x8000.
/// - RLE codes into a monochrome bitmap or a 1-bit DIB section set all
///   their rows, and it returns 1; of 0x8000 lines and more, or from a
///   scan line past 0, they set nothing, and it returns 0 (edge.c).
///   Windows reads past what it should there: from scan 2 it faulted,
///   and from scan 1 it returned 1 at an 8-bit desktop and in Win16
///   (#4365). Of fewer lines than the picture has (`short_of_one_bit`),
///   they set those lines and it returns 1 where the rows left out
///   are few, and else set nothing and it returns 0.
/// - Where it returns 0 the last error is ERROR_INVALID_PARAMETER, but
///   for the rows of a top-down DIB set below, which leave it. It is too
///   where RLE codes return 1, but for those into a 1-bit DIB section at
///   a desktop of more than 8 bits (gaps.c).
///
/// With `display`, from CreateDIBitmap's CBM_INIT, a conversion into a
/// monochrome bitmap takes WfW 3.11's time into the display's format
/// (`take_upload_time`).
#[allow(clippy::too_many_arguments)]
fn set_bits(
    cpu: &mut Cpu,
    handle: u32,
    start: u32,
    lines: u32,
    bits: u32,
    at: u32,
    usage: u32,
    hdc: u32,
    display: bool,
) -> Option<u32> {
    let Some(info) = read_info(cpu, at, usage, hdc) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return None;
    };
    // The size the surface loads with below (`header`): the rows set
    // must be within it.
    let header = header(cpu, handle)?;
    let dest = upload_dest(cpu, &header);
    let height = info.abs_height();
    let rle = matches!(info.compression, BI_RLE8 | BI_RLE4);
    let lines = lines as u16;
    let one_bit = matches!(dest, upload::Dest::Mono | upload::Dest::Section(1));
    // RLE codes of too few lines into 1 bit, a monochrome bitmap's or a
    // section's alike, set nothing and return 0.
    let short = rle && one_bit && short_of_one_bit(info.width, height, lines);
    // The scan line the rows set begin on, how many, and what it returns.
    let placed = if dest == upload::Dest::Other
        || info.width != header.width
        || header.height < height
        || start >= height as u32
        || (rle && one_bit && start > 0)
    {
        None
    } else if short {
        Some((start, 0, 0))
    } else if lines < 0x8000 {
        let n = u32::from(lines).min(height as u32 - start);
        Some((start, n, n))
    } else if rle {
        let returned = match lines {
            _ if one_bit => None,
            0x8000 => None,
            0xFFFF => Some(0),
            n => Some(n as i16 as i32 as u32),
        };
        returned.map(|r| (start, 1, r))
    } else {
        let end = (start as u16).wrapping_add(lines);
        (info.top_down() && start > 0 && end < 0x8000)
            .then(|| (0, u32::from(end).min(height as u32), 0))
    };
    // RLE codes into a 1-bit DIB section leave the DC making 1-bit
    // bitmaps, whatever rows of them were set, if it got to them.
    if rle
        && dest == upload::Dest::Section(1)
        && info.width == header.width
        && header.height >= height
        && start < height as u32
        && !matches!(lines, 0 | 0x8000)
        && !info.rle_without_size()
        && let Some(dc) = gdi(cpu).dc_mut(hdc)
    {
        *dc.one_bit = true;
    }
    let Some((first, n, mut returned)) = placed else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        let win16 = crate::win16::in_win16(cpu);
        let ins = if dest == upload::Dest::Other {
            upload::instructions(
                cpu.model,
                dc::device_depth(cpu),
                dest,
                &info,
                &[],
                0,
                0,
                upload::TableWork::default(),
                win16,
            )
        } else {
            upload::failed_instructions(cpu.model, &info, lines, win16)
        };
        upload::take(cpu, ins);
        return None;
    };
    let mut dst = bitmap_surface(cpu, handle)?;
    // Rows from the first in the bits or codes: for RLE, as decoded from
    // their bottom row; for bits, the first `n` rows.
    let (src, drawn, codes) = if rle {
        if info.rle_without_size() {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return None;
        }
        let codes = read_rle_codes(cpu, &info, bits);
        let (s, d) = rle_surface(&info, &codes, 0, n);
        (s, Some(d), codes)
    } else {
        let (s, d) = read_dib_drawn(cpu, &info, bits, 0, n)?;
        (s, d, Vec::new())
    };
    let map = dst.device.then(|| {
        let hpal = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.palette);
        super::palette::DeviceMap::new(cpu, hpal)
    });
    let mut xlat = draw::Translate::new(&src, &dst, map, 0, 0, 1);
    let rare = xlat.is_rare();
    let mono = MonoRule::of(&info, dc::device_depth(cpu));
    // RLE codes and deeper colours go into a 1-bit section by the rule
    // into a monochrome bitmap, white to its entry nearer white (gaps.c).
    let inverted = !dst.mono && dst.bpp == 1 && white_entry(&dst.colors) == 0;
    let width = info.width.max(0) as usize;
    // Row `r` of `src` goes on the bitmap's row height - first - n + r,
    // for either row order: `src` has its rows top first.
    let top = height - first as i32 - src.height;
    let columns = info.width.min(dst.width);
    // The loop, with `$nv` pixel `$v`'s value in the bitmap at column
    // `$x`: the conversion is chosen once, outside it, and only RLE
    // codes test which pixels they set.
    macro_rules! rows {
        ($v:ident, $x:ident, $nv:expr) => {
            for r in 0..src.height {
                let row = top + r;
                match &drawn {
                    Some(d) => {
                        let set = &d[r as usize * width..];
                        for $x in 0..columns {
                            if set[$x as usize] {
                                let $v = src.get($x, r);
                                let nv = $nv;
                                dst.put($x, row, nv);
                            }
                        }
                    }
                    None => {
                        for $x in 0..columns {
                            let $v = src.get($x, r);
                            let nv = $nv;
                            dst.put($x, row, nv);
                        }
                    }
                }
            }
        };
    }
    if dst.mono && src.bpp == 1 && src.colors == [0, 0xFFFFFF] {
        rows!(v, x, v);
    } else if dst.mono || (dst.bpp == 1 && (src.bpp > 8 || rle)) {
        rows!(v, x, (mono.white(src.color_of(v), v, x) != inverted) as u32);
    } else if rare {
        rows!(v, x, xlat.get_rare(&src, v, x, &dst));
    } else {
        rows!(v, x, xlat.get(&src, v, &dst));
    }
    dst.store(cpu);
    // The new rows this call set, which it takes off the bitmap's. A
    // call that faults is made again, and takes its time then.
    let mut fresh: Vec<bool> = header.fresh.to_vec();
    let set = top.max(0) as usize..((top + src.height).max(0) as usize).min(fresh.len());
    let new_rows = fresh
        .get(set.clone())
        .map_or(0, |r| r.iter().filter(|&&f| f).count());
    if !cpu.bus.guest_faulted() {
        if let Some(rows) = fresh.get_mut(set) {
            rows.fill(false);
        }
        if !fresh.contains(&true) {
            fresh = Vec::new();
        }
    }
    if let Some(b) = gdi(cpu).bitmap_mut(handle) {
        *b.fresh = fresh;
        // It keeps to the display from now on (`in_display_format`).
        *b.display |= dest == upload::Dest::Display;
    }
    let whole = rle && one_bit && returned > 0;
    if whole {
        returned = 1;
    }
    if !cpu.bus.guest_faulted() {
        let error = if whole {
            dest == upload::Dest::Mono || dc::device_depth(cpu) == 8
        } else {
            returned == 0 && (rle || n == 0)
        };
        if error {
            set_error(cpu, ERROR_INVALID_PARAMETER);
        }
        // RLE codes into 1 bit take the whole picture's time for any
        // number of lines (`p-`'s part_bitmap1_rle8, which returned 1
        // for each).
        let timed = if whole || short { height as u32 } else { n };
        let win31 = take_upload_time(cpu, hdc, &header, &info, &codes, 0, timed, display);
        if rle && lines == 0xFFFF {
            upload::take(cpu, upload::past_end_instructions(cpu.model, dest));
        }
        // The first SetDIBits into the rows of a new bitmap of the
        // display's format takes longer; one into the same rows again
        // doesn't (first.c's same_half_twice). Windows for Workgroups
        // 3.11's took 0.02 ms or less more into a new bitmap whose making
        // didn't take the step (7 ms on the 486, 0.6 ms on the Pentium
        // II), at 1x1 to 416x158 and each depth on both machines
        // (`make_compatible_set_` against `make_compatible_` and `set_` of
        // `v-*-wfw311`, `w31-*-wfw311`). Where it took the step, 7.3 to
        // 7.8 ns a byte of the bitmap more on the 486 (0.50 ms at 416x158
        // at 8 bits, 1.9 ms at 32) and 0.9 on the Pentium II, which goes
        // with the step the shim leaves out (#4731), so its time has no
        // extra.
        let depth = dc::device_depth(cpu);
        if dest == upload::Dest::Display && !win31 {
            let ins = upload::first_write_instructions(
                cpu.model,
                depth,
                header.width.max(0) as u64 * header.height.max(0) as u64,
            );
            let share = new_rows as f64 / f64::from(header.height.max(1));
            upload::take(cpu, ins * share);
        }
    }
    Some(returned)
}

/// Whether SetDIBits of `lines` (from 0x8000 aside) of a `width` x
/// `height` picture's RLE codes from scan 0 into a monochrome bitmap or
/// a 1-bit DIB section sets nothing and returns 0. On Windows 98 SE it
/// set those lines and returned 1 where the DIB's rows left out took
/// less than 24 bytes as a monochrome bitmap's rows, of 16-bit words, 22
/// at most: in every listing of `onebit-*.txt` (14 sizes, monochrome
/// bitmaps), `onem-*.txt` and `onemt-*.txt` (16x16 and widths of 8, 12,
/// 16, 20, 24 and 40, monochrome bitmaps and sections, as tall as the
/// DIB and 80 rows tall) where the whole picture still worked, and
/// `gaps-*.txt`'s `few` (64x40, 39 lines, also into a section). 16x16
/// set from 5 lines, 11 rows of 2 bytes left out, 20 and 24 wide from
/// 35, 5 rows of 4, and 40 wide from 37, 3 rows of 6, as tall as the
/// DIB: rows of bytes, of pixels and of DWORDs, a section's own, would
/// set more or fewer. Into a bitmap taller than the DIB (80 rows) the
/// rows left out are the DIB's: 16x16 set from 5 lines, 24 wide from
/// 35, 40 wide from 37 and, in the first lines, 12 wide from 29, before
/// Windows' memory spoilt; 8, 16 and 20 wide never ran into one.
/// Below that, `few` set nothing and returned 0 for 1, 2, 3 and 20
/// lines, at each depth on both cards. The listings mostly returned 1
/// there and set fewer rows than asked, or returned 0 and set one:
/// Windows reads memory it shouldn't there (#4632). Win16 returned 1
/// for one line in `few` and set nothing, just before a call of two
/// lines that never came back, so Win16 programs get Win32's results,
/// which were the same at each depth on both cards (#4598). The last
/// error of the calls that returned 0 wasn't logged: it is 87, as
/// where SetDIBits returns 0 otherwise.
fn short_of_one_bit(width: i32, height: i32, lines: u16) -> bool {
    let row_bytes = (width.max(0) as u32).div_ceil(16) * 2;
    let left_out = (height.max(0) as u32).saturating_sub(u32::from(lines));
    lines > 0 && lines < 0x8000 && left_out * row_bytes >= 24
}

/// The entry of a 1-bit DIB section's two `colors` (COLORREFs) that
/// RLE codes and colours of more than 8 bits go to where they would be
/// white in a monochrome bitmap: the one nearer white, by the sum of the
/// channels' squared distances, entry 0 where both are as near, and the
/// other gets the rest. Windows 98 SE did so by SetDIBits, BitBlt,
/// StretchBlt, StretchDIBits and SetDIBitsToDevice into sections of
/// black then white, white then black, ffffff then 000080, two random
/// colours, c0c0c0 and 404040, 003c00 and 0000c8, ff0000 and 006600,
/// c80000 and 006400, ff0000 and 787878, 0000ff and 00fa00, and ff0000
/// and 0000ff, each either way round (gaps.c's MORE_TABLES and
/// SPLIT_TABLES, gapst-*.txt and gapsw-*.txt, inv.c's MORE, invm-*.txt).
/// 003c00 and 0000c8 rule out 2R+5G+B and the lumas of 299:587:114 and
/// Rec. 709, the random pair R+G+B, c80000 and 006400 R+2G+B, ff0000
/// and 787878 HSL lightness (max + min), and 0000ff and 00fa00 a
/// distance weighted 3:4:2 or one of 5-bit channels. ff0000 and 0000ff
/// are as near either way round.
pub fn white_entry(colors: &[u32]) -> u32 {
    let distance = |c: u32| {
        [0, 8, 16]
            .iter()
            .map(|&s| (255 - ((c >> s) & 0xFF)).pow(2))
            .sum::<u32>()
    };
    match colors {
        [zero, one, ..] if distance(*zero) <= distance(*one) => 0,
        _ => 1,
    }
}

/// How SetDIBits makes a DIB's colours black or white in a monochrome
/// bitmap on Windows 98 SE (fixtures/probe-gdi-upload, mono.c), and
/// which of a 1-bit DIB section's entries RLE codes and colours of more
/// than 8 bits go to (`white_entry`, inv.c, gaps.c). Bits with a colour
/// table take the section's nearest colour.
#[derive(Clone, Copy)]
pub enum MonoRule {
    /// RLE codes, and a colour table at an 8-bit desktop: white by a
    /// luma of 2:5:1 from 1020 up.
    Luma,
    /// Other bits: white by R+2G+B from 508 up.
    Sum,
    /// Bits of 16 bits a pixel: the same sum of their 5-bit channels
    /// from 60 up.
    Sum5,
    /// Bits of 5:6:5 masks: read at 5:5:5's places but red of the six
    /// bits from bit 10, R+4G+2B from 120 up (mono.c's MORE). Green has
    /// five bits in an odd pixel and six in an even one (inv.c).
    Masks565,
}

impl MonoRule {
    fn of(info: &DibInfo, desktop_bits: u32) -> MonoRule {
        if matches!(info.compression, BI_RLE8 | BI_RLE4) || (info.bpp <= 8 && desktop_bits == 8) {
            MonoRule::Luma
        } else {
            MonoRule::of_bits(info.bpp, info.masks)
        }
    }

    /// The rule for uncompressed colours of `bpp` bits in the places
    /// `masks` gives.
    pub fn of_bits(bpp: u32, masks: [u32; 3]) -> MonoRule {
        match (bpp, masks) {
            (16, [0xF800, 0x07E0, 0x001F]) => MonoRule::Masks565,
            (16, _) => MonoRule::Sum5,
            _ => MonoRule::Sum,
        }
    }

    /// Whether the colour `c`, a COLORREF, goes white: the pixel `v` in
    /// column `x` of the source for `Masks565`. The probe's colours leave the
    /// thresholds' last steps open: R+2G+B of 507, 2R+5G+B of 1018 and
    /// 1019, and 5-bit sums from 487 to 491 as 8 bits.
    pub fn white(self, c: u32, v: u32, x: i32) -> bool {
        let (r, g, b) = (c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF);
        match self {
            MonoRule::Luma => 2 * r + 5 * g + b >= 1020,
            MonoRule::Sum => r + 2 * g + b >= 508,
            MonoRule::Sum5 => (r >> 3) + 2 * (g >> 3) + (b >> 3) >= 60,
            MonoRule::Masks565 => {
                let green = if x % 2 == 0 { 63 } else { 31 };
                ((v >> 10) & 63) + 4 * ((v >> 5) & green) + 2 * (v & 31) >= 120
            }
        }
    }
}

/// Whether the bitmap of GDI's `b`, of more than 1 bit a pixel, is in the
/// display's format: memory DCs take it and SetDIBits converts into it.
/// One made at the display's depth is, in any mode after
/// (`Bitmap::display`): programs load their bitmaps before they set
/// their mode, and keep those made in it after. One of another depth is
/// once the display has its depth, and then stays so: after a SetDIBits
/// into it or a memory DC took it, `Bitmap::display` says so
/// (fixtures/probe-gdi-upload/modes.c). One from a state saved before
/// bitmaps kept that was made at the desktop's depth.
pub fn in_display_format(cpu: &Cpu, b: &Bitmap) -> bool {
    let depth = b.bpp as u32 * b.planes as u32;
    let made_for_display = match b.pixel_masks() {
        Some(_) => *b.display,
        None => depth == crate::win32::screen::desktop(cpu).bpp,
    };
    made_for_display || depth == dc::device_depth(cpu)
}

/// What a SetDIBits into the bitmap `b` converts into (`upload`).
fn upload_dest(cpu: &Cpu, b: &Bitmap) -> upload::Dest {
    if b.dib.is_some() {
        upload::Dest::Section(b.bpp.into())
    } else if b.bpp == 1 && b.planes == 1 {
        upload::Dest::Mono
    } else if in_display_format(cpu, b) {
        upload::Dest::Display
    } else {
        upload::Dest::Other
    }
}

/// The scan lines `start` to `start + lines` of the DIB at `bits`
/// (decoded from RLE) as a surface whose rows run top down: for a
/// top-down DIB its row 0 is scan line `start`, for a bottom-up one the
/// last scan line read. None if its memory isn't there, or for RLE codes
/// of no size (`DibInfo::rle_without_size`).
pub fn read_dib(
    cpu: &mut Cpu,
    info: &DibInfo,
    bits: u32,
    start: u32,
    lines: u32,
) -> Option<Surface> {
    read_dib_drawn(cpu, info, bits, start, lines).map(|(s, _)| s)
}

/// Let the time pass that Windows took to convert `lines` scan lines of
/// the DIB `info` into the bitmap `into` through `hdc`, its RLE codes
/// `codes` from scan `start` (`upload`): Windows for Workgroups 3.11's
/// for a Win16 task with `Shim::Win31DibCosts` (`win31_costs`, and into
/// a monochrome bitmap `win31_mono_costs`, as into the display's format
/// with `display`), when it returns true.
#[allow(clippy::too_many_arguments)]
fn take_upload_time(
    cpu: &mut Cpu,
    hdc: u32,
    into: &Bitmap,
    info: &DibInfo,
    codes: &[u8],
    start: u32,
    lines: u32,
    display: bool,
) -> bool {
    let dest = upload_dest(cpu, into);
    let mut table = match &into.dib {
        Some(dib) => {
            let bpp = into.bpp.into();
            upload::TableWork::for_section(&info.colors, info.bpp, &dib.colors, bpp)
        }
        None => upload::TableWork::default(),
    };
    // A conversion into a DIB section neither uses nor replaces the
    // translation kept for GDI's own bitmaps.
    table.new = info.bpp <= 8 && into.dib.is_none() && upload::new_table(cpu, &info.colors);
    let depth = dc::device_depth(cpu);
    let win16 = crate::win16::in_win16(cpu);
    let ninety_eight = |model, table| {
        upload::instructions(model, depth, dest, info, codes, start, lines, table, win16)
    };
    let win31 = if win31_costs(cpu, dest) || win31_mono_costs(cpu, dest) {
        let palette = dc_palette(cpu, hdc);
        // Windows 3.1 matches the table on every call: a family between
        // the machines measured takes Windows 98's ratio for its calls
        // that make their translation.
        let fresh = upload::TableWork {
            new: info.bpp <= 8,
            ..table
        };
        let mono = dest == upload::Dest::Mono;
        dib_costs::instructions(
            cpu.model,
            depth,
            |m| {
                if mono && !display {
                    m.mono_ns(info, lines)
                } else {
                    m.convert_ns(info, codes, start, lines, &palette, None)
                }
            },
            |m| ninety_eight(m, fresh),
        )
    } else {
        None
    };
    let charged = win31.is_some();
    let ins = win31.unwrap_or_else(|| ninety_eight(cpu.model, table));
    upload::take(cpu, ins);
    charged
}

/// Whether a Win16 task's conversion into `dest` takes Windows for
/// Workgroups 3.11's time (`Shim::Win31DibCosts`, `dib_costs`): one into
/// the display's format, as measured.
fn win31_costs(cpu: &Cpu, dest: upload::Dest) -> bool {
    dest == upload::Dest::Display && crate::win16::has_task_shim(cpu, Shim::Win31DibCosts)
}

/// Whether a Win16 task's SetDIBits into `dest` takes WfW 3.11's time
/// for a monochrome bitmap (`dib_costs::Model::mono_ns`), as measured.
fn win31_mono_costs(cpu: &Cpu, dest: upload::Dest) -> bool {
    dest == upload::Dest::Mono && crate::win16::has_task_shim(cpu, Shim::Win31DibCosts)
}

/// The colours of the palette selected in `hdc`, as COLORREFs: the
/// default palette's where it has none.
fn dc_palette(cpu: &mut Cpu, hdc: u32) -> Vec<u32> {
    let state = gdi(cpu);
    let hpal = state.dc(hdc).map(|d| d.attrs.palette);
    match hpal.and_then(|h| state.palette(h)) {
        Some(p) => p
            .entries
            .iter()
            .map(|e| u32::from(e[0]) | (u32::from(e[1]) << 8) | (u32::from(e[2]) << 16))
            .collect(),
        None => super::static_colors().to_vec(),
    }
}

/// What a SetDIBitsToDevice or StretchDIBits into `hdc` converts into:
/// the display's format for the screen or a window, the selected
/// bitmap's for a memory DC, and None for any other DC.
fn device_dest(cpu: &Cpu, hdc: u32) -> Option<upload::Dest> {
    let dc = cpu.bus.win32.gdi.dc(hdc)?;
    match dc.kind {
        dc::DISPLAY | dc::WINDOW => Some(upload::Dest::Display),
        dc::MEMORY => {
            let b = cpu.bus.win32.gdi.bitmap(dc.attrs.bitmap)?;
            Some(upload_dest(cpu, b))
        }
        _ => None,
    }
}

/// Let Windows for Workgroups 3.11's time pass for a Win16 task's
/// SetDIBitsToDevice, or StretchDIBits when `stretch`, with
/// `Shim::Win31DibCosts`: what `drawn` (its `draw` aside, which this
/// sets) of the DIB `info` at `bits` through `hdc` takes beyond the blit
/// (`dib_costs::Model::drawing_ns`). Windows 98's calls take a blit's
/// time alone, which `draw::blit_from` charges for both. A
/// SetDIBitsToDevice into a memory DC keeps Windows 98's time: WfW's
/// failed in 18 us (`call_to_device`), which rust-dos doesn't model
/// (#4700).
fn take_win31_device_time(
    cpu: &mut Cpu,
    hdc: u32,
    info: &DibInfo,
    bits: u32,
    drawn: dib_costs::Drawing,
    stretch: bool,
) {
    if cpu.bus.guest_faulted() {
        return;
    }
    let memory = cpu.bus.win32.gdi.dc(hdc).is_some_and(|d| d.kind == dc::MEMORY);
    let Some(dest) = device_dest(cpu, hdc) else {
        return;
    };
    let draw = match (stretch, memory) {
        (false, true) => return,
        (false, false) => dib_costs::Draw::ToWindow,
        (true, true) => dib_costs::Draw::Stretch,
        (true, false) => dib_costs::Draw::StretchWindow,
    };
    if !win31_costs(cpu, dest) {
        return;
    }
    let codes = if matches!(info.compression, BI_RLE8 | BI_RLE4) {
        read_rle_codes(cpu, info, bits)
    } else {
        Vec::new()
    };
    let palette = dc_palette(cpu, hdc);
    let depth = dc::device_depth(cpu);
    let fresh = upload::TableWork {
        new: info.bpp <= 8,
        ..upload::TableWork::default()
    };
    let d = dib_costs::Drawing { draw, ..drawn };
    let ins = dib_costs::instructions(
        cpu.model,
        depth,
        |m| m.drawing_ns(info, &codes, &d, &palette),
        |m| upload::instructions(m, depth, dest, info, &codes, 0, d.lines, fresh, true),
    );
    if let Some(ins) = ins {
        upload::take(cpu, ins);
    }
}

/// `read_dib`, and for an RLE DIB which of the surface's pixels its codes
/// set, a row of `info.width` at a time in the surface's order. Windows
/// draws only those: SetDIBitsToDevice and StretchDIBits leave the
/// destination as it was where the codes skip pixels, and programs that
/// play a film as RLE frames of what changed (Autodesk's AAPLAY) rely on
/// it.
pub fn read_dib_drawn(
    cpu: &mut Cpu,
    info: &DibInfo,
    bits: u32,
    start: u32,
    lines: u32,
) -> Option<(Surface, Option<Vec<bool>>)> {
    let height = info.abs_height();
    let lines = (lines as i32).min(height - start as i32).max(0);
    if info.rle_without_size() {
        return None;
    }
    if info.compression == BI_RLE8 || info.compression == BI_RLE4 {
        let codes = read_rle_codes(cpu, info, bits);
        let (s, drawn) = rle_surface(info, &codes, start, lines as u32);
        return Some((s, Some(drawn)));
    }
    let mut s = Surface::memory(info.width, lines, info.bpp, info.colors.clone(), info.masks);
    s.pal_indices = info.pal_indices.clone();
    let stride = s.stride;
    let mut data = vec![0u8; stride * lines as usize];
    cpu.bus.guest_read_bytes(bits, &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    // The bits have the first scan line first, which for a bottom-up DIB
    // is its bottom row: the surface has them the other way round, so
    // its row 0 is the top of what was read.
    if info.top_down() {
        s.data = data;
    } else {
        for r in 0..lines as usize {
            let from = (lines as usize - 1 - r) * stride;
            s.data[r * stride..r * stride + stride].copy_from_slice(&data[from..from + stride]);
        }
    }
    Some((s, None))
}

/// `read_dib_drawn` of the RLE DIB `info` of the codes `codes`: its scan
/// lines `start` to `start + lines`, which are within its height.
fn rle_surface(info: &DibInfo, codes: &[u8], start: u32, lines: u32) -> (Surface, Vec<bool>) {
    let height = info.abs_height() as usize;
    let lines = lines as usize;
    let colors = info.colors.clone();
    let mut s = Surface::memory(info.width, lines as i32, info.bpp, colors, info.masks);
    s.pal_indices = info.pal_indices.clone();
    let full = decode_rle(codes, info);
    let width = info.width.max(0) as usize;
    let all = rle_drawn(codes, width, height, info.compression == BI_RLE4);
    let mut drawn = vec![false; width * lines];
    // `full` has the scan lines from the bottom; `s` has them from the
    // last one wanted, as for bits that aren't compressed.
    let stride = s.stride;
    for i in 0..lines {
        let scan = start as usize + i;
        let at = scan * stride;
        let row = lines - 1 - i;
        if at + stride <= full.len() {
            s.data[row * stride..row * stride + stride].copy_from_slice(&full[at..at + stride]);
        }
        if let Some(from) = all.get(scan * width..scan * width + width) {
            drawn[row * width..row * width + width].copy_from_slice(from);
        }
    }
    (s, drawn)
}

/// The RLE8 or RLE4 DIB `info`'s codes at `bits`, unpacked into plain
/// rows from the bottom.
fn read_rle(cpu: &mut Cpu, info: &DibInfo, bits: u32) -> Vec<u8> {
    decode_rle(&read_rle_codes(cpu, info, bits), info)
}

/// The RLE8 or RLE4 DIB `info`'s codes at `bits`: biSizeImage bytes,
/// none if it is 0.
fn read_rle_codes(cpu: &mut Cpu, info: &DibInfo, bits: u32) -> Vec<u8> {
    let size = info.image_size.min(MAX_BITS as u32);
    let mut data = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(bits, &mut data);
    data
}

/// Decode an RLE8 or RLE4 DIB into rows of its bits, bottom first.
fn decode_rle(data: &[u8], info: &DibInfo) -> Vec<u8> {
    let stride = info.stride();
    let mut out = vec![0u8; stride * info.abs_height() as usize];
    let four = info.compression == BI_RLE4;
    rle_onto(&mut out, data, info.width.max(0) as usize, stride, four);
    out
}

/// Draw the RLE8 codes `data` (RLE4 with `four`) onto `out`, rows of
/// `stride` bytes from the bottom, `width` pixels wide. Pixels the codes
/// pass over, with a delta or by ending a line or the bitmap early, keep
/// what `out` had: an AVI file's frames after the first are drawn that
/// way onto the picture before.
pub fn rle_onto(out: &mut [u8], data: &[u8], width: usize, stride: usize, four: bool) {
    let height = out.len().checked_div(stride).unwrap_or(0);
    rle_walk(data, four, |x, y, v| {
        if y >= height || x >= width {
            return;
        }
        let row = y * stride;
        if four {
            let b = &mut out[row + x / 2];
            if x.is_multiple_of(2) {
                *b = (*b & 0x0F) | (v << 4);
            } else {
                *b = (*b & 0xF0) | (v & 15);
            }
        } else {
            out[row + x] = v;
        }
    });
}

/// Which pixels the RLE8 codes `data` (RLE4 with `four`) of a DIB
/// `width` by `height` set, a row at a time from the bottom: those they
/// pass over with a delta or by ending a line or the bitmap early are
/// false.
fn rle_drawn(data: &[u8], width: usize, height: usize, four: bool) -> Vec<bool> {
    let mut drawn = vec![false; width * height];
    rle_walk(data, four, |x, y, _| {
        if y < height && x < width {
            drawn[y * width + x] = true;
        }
    });
    drawn
}

/// Run the RLE8 codes `data` (RLE4 with `four`): `put` gets each pixel
/// they set, its column, its row from the bottom and its value.
fn rle_walk(data: &[u8], four: bool, mut put: impl FnMut(usize, usize, u8)) {
    let (mut x, mut y) = (0usize, 0usize);
    let mut i = 0;
    while i + 1 < data.len() {
        let (n, v) = (data[i] as usize, data[i + 1]);
        i += 2;
        if n > 0 {
            for k in 0..n {
                let value = if four {
                    if k % 2 == 0 { v >> 4 } else { v & 15 }
                } else {
                    v
                };
                put(x, y, value);
                x += 1;
            }
            continue;
        }
        match v {
            0 => {
                x = 0;
                y += 1;
            }
            1 => break,
            2 => {
                if i + 1 >= data.len() {
                    break;
                }
                x += data[i] as usize;
                y += data[i + 1] as usize;
                i += 2;
            }
            count => {
                let count = count as usize;
                let bytes = if four { count.div_ceil(2) } else { count };
                for k in 0..count {
                    let byte = data
                        .get(i + if four { k / 2 } else { k })
                        .copied()
                        .unwrap_or(0);
                    let value = if four {
                        if k % 2 == 0 { byte >> 4 } else { byte & 15 }
                    } else {
                        byte
                    };
                    put(x, y, value);
                    x += 1;
                }
                i += bytes.next_multiple_of(2);
            }
        }
    }
}

/// SetDIBits(hdc, bitmap, start, lines, bits, info, usage).
pub fn set_di_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, handle, start, lines, bits, at, usage) = (
        args[0], args[1], args[2], args[3], args[4], args[5], args[6],
    );
    if gdi(cpu).bitmap(handle).is_none() || gdi(cpu).dc(hdc).is_none() || usage > DIB_PAL_COLORS {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(set_bits(cpu, handle, start, lines, bits, at, usage, hdc, false).unwrap_or(0))
}

/// SetDIBitsToDevice(hdc, xdst, ydst, width, height, xsrc, ysrc, start,
/// lines, bits, info, usage): the scan lines of the band it was asked
/// for, or for a bottom-up DIB into a window the DIB's height.
pub fn set_di_bits_to_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hdc, xd, yd, w, h, xs, ys, start, lines, bits, at, usage] = args.try_into().unwrap();
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    let Some(info) = read_info(cpu, at, usage, hdc) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    // RLE codes of no size draw nothing.
    if info.rle_without_size() {
        return Some(0);
    }
    // 16 bits' -1 scan lines come back, with nothing drawn and no error
    // ("ys 0 cy 8 start 0 lines 65535" in fixtures/probe-dib-band-place).
    if lines == 0xFFFF {
        return Some(-1i32 as u32);
    }
    let height = info.abs_height() as i64;
    let (w, xs) = (w as i32, xs as i32);
    // The rows asked for, as Windows 98 SE cuts them to the band: below
    // the band they start at it, the height kept; else past its top they
    // end there. Destination row j takes the band's row r0 + j counted
    // from its top, and only the rows the band has are counted. The DIB's
    // height cuts nothing, and the bits are the band's wherever it starts:
    // a band that starts at the DIB's top or past it is drawn as one at
    // its bottom is. Tarmanian Tactics' film player passes its film's
    // height for both the source row and the start
    // (fixtures/probe-dib-band-place). Of a band of more scan lines than
    // the DIB's height, only that many are there: the rows of the others
    // count, but keep their pixels (`missing`). A top-down DIB takes its
    // scan line height - (ys + cy) + start + j for them, where it may be
    // past the band: Windows reads it all the same
    // (fixtures/probe-enh-metafile, the "API SetDIBitsToDevice ..., ys ...
    // lines" lines, and "SetDIBitsToDevice ys 1 cy 2, start 1 lines 2" and
    // those by it).
    // Rows that start below the band are drawn as far down as the rows
    // asked for, once cut, are from the DIB's top ("ys 0 cy 2 start 4
    // lines 4": 2 rows at 22, "ys 2 cy 1 start 5 lines 2": 1 at 22). Rows
    // that all lie above it cut the height to 0 or less: it gives that
    // height back, and a height under 0 draws as many rows up from the
    // destination's, the row there taking row r0 and those above it the
    // rows past the band ("ys 6 cy 2 start 0 lines 4": -2, and
    // "ys 7 cy 1 start 0 lines 2": -5, in results-depth-win98se-86box.txt).
    // Drawn so, it leaves error 87 as a mirrored StretchDIBits does, but
    // for the first into a memory DC, and it counts as that DC's first
    // ("first SetDIBitsToDevice ys 7 cy 1 start 0 lines 2 into"; rows in
    // the band don't count). A height of 0 fails with error 87.
    let (start, lines) = (start as i64, lines as i64);
    let (mut ys, mut cy) = (ys as i32 as i64, h as i32 as i64);
    let below = ys < start;
    let mut above = false;
    if below {
        ys = start;
    } else if ys + cy > start + lines {
        cy = start + lines - ys;
        above = cy <= 0;
    }
    if above && cy == 0 {
        set_error(cpu, super::ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let r0 = start + lines - (ys + cy);
    // The first destination row drawn, counted from the one asked for,
    // its row of the band, and how many are drawn.
    let (shift, j0, n) = if above {
        (cy + 1, cy + 1, -cy)
    } else {
        let (j0, j1) = ((-r0).max(0), cy.min(lines - r0));
        let shift = if below { height - (ys + cy) + j0 } else { j0 };
        (shift, j0, (j1 - j0).max(0))
    };
    let mut count = if above { cy } else { n };
    // The scan lines at the top of these rows that aren't there.
    let missing = (ys + cy - start - height - j0).clamp(0, n);
    let (shift, j0, n) = (shift + missing, j0 + missing, n - missing);
    // Into a window, Windows 98 SE gives what the display driver does: for
    // a bottom-up DIB the S3 ViRGE's gives the DIB's height, whatever rows
    // were drawn, and 0 with error 87 where none of the rows are there.
    // Into anything else an RLE DIB leaves error 87, though it is drawn
    // (fixtures/probe-dib-band-place).
    let window = matches!(dc.kind, super::dc::DISPLAY | super::dc::WINDOW);
    if window && !above && !info.top_down() && count > 0 {
        count = if n > 0 { height } else { 0 };
    }
    let refused = if window {
        count == 0 && missing > 0
    } else {
        matches!(info.compression, BI_RLE8 | BI_RLE4)
    };
    // The rows show the scan lines `first` to `first + n`, counted from
    // the one at `bits`; for a bottom-up DIB, the last of them is on top.
    let first = if info.top_down() {
        height - (ys + cy) + start + j0
    } else {
        lines - r0 - j0 - n
    };
    let mut source = None;
    if n > 0 {
        // Only these are read, so that a band whose memory ends before its
        // scan lines do gives no fault. No probe shows whether Windows
        // reads the others. RLE codes are read whole. (Rows above a band of no scan lines start at the
        // line before `bits`, which is left out.)
        let (skip, read) = match info.compression {
            BI_RLE8 | BI_RLE4 => (0, first + n),
            _ => (first.max(0), n + first.min(0)),
        };
        let at = bits.wrapping_add((skip * info.stride() as i64) as u32);
        let Some(rows) = read_dib_drawn(cpu, &info, at, 0, read as u32) else {
            return Some(0);
        };
        source = Some(rows);
    }
    // After the read: a call whose read faults is made again, and would
    // count as the DC's second.
    if above && !super::dc::first_stretch(cpu, hdc) || refused {
        set_error(cpu, super::ERROR_INVALID_PARAMETER);
    }
    if let Some((surface, drawn)) = source {
        let (x0, y0) = dc.to_device(xd as i32, yd as i32);
        let y0 = y0.wrapping_add(shift as i32);
        let source = Source {
            surface,
            bk_color: 0xFFFFFF,
            bk_through: None,
            origin: (0, 0),
            drawn,
        };
        draw::blit_from(
            cpu,
            hdc,
            (x0, y0, x0.wrapping_add(w), y0.wrapping_add(n as i32)),
            Some((source, (xs, 0, xs.wrapping_add(w), n as i32))),
            0x00CC_0020,
        );
    }
    // Windows for Workgroups 3.11's time for the scan lines that are
    // there, which it converts, and the rows drawn
    // (`take_win31_device_time`). That a call without any takes the
    // conversion's alone is assumed: no measurement has one.
    let (cols, rows) = (w.unsigned_abs(), n as u32);
    let drawn = dib_costs::Drawing {
        draw: dib_costs::Draw::ToWindow,
        lines: lines.min(height) as u32,
        cols,
        from: if rows == 0 { 0 } else { first.max(0) as u32 },
        rows,
        width: cols,
        height: rows,
        pixels: u64::from(cols) * u64::from(rows),
        scaled: false,
    };
    take_win31_device_time(cpu, hdc, &info, bits, drawn, false);
    Some(count as i32 as u32)
}

/// StretchDIBits(hdc, xdst, ydst, wdst, hdst, xsrc, ysrc, wsrc, hsrc,
/// bits, info, usage, rop): the source's height, as Windows 98 SE gives
/// it back, past the DIB's rows too.
pub fn stretch_di_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // A program's destination keeps 16 bits of each value, as Windows 9x's
    // 16-bit GDI has it: at x 0x7FFFFFF0, 32 wide, Windows 98 SE draws
    // the 16 columns from -16 to 16 that are on the surface
    // (fixtures/probe-enh-metafile, "StretchDIBits at x 0x7FFFFFF0").
    let mut args: [u32; 13] = args.try_into().ok()?;
    for v in &mut args[1..5] {
        *v = *v as i16 as i32 as u32;
    }
    let counts = stretch_report(cpu, &args, true, false);
    let done = stretch(cpu, &args, false, draw::Stretch::Gdi, true, false, false)?;
    // Drawn at another size, it leaves error 87 where Windows 98 SE does
    // ("StretchDIBits at x 10, 32 wide").
    if stretch_leaves(cpu, args[0], counts, done.is_ok()) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
    }
    Some(match done {
        Ok(()) => (args[8] as i32).unsigned_abs(),
        Err(code) => code,
    })
}

/// StretchDIBits as a Windows metafile's DIB record plays it: the call's
/// work and the errors of bad arguments, but not the error 87 the call
/// leaves after a stretch, and it doesn't use up the DC's first stretch.
/// Neither was probed for PlayMetaFile (#4792). An RLE DIB without the
/// size of its codes leaves no error here, as on main: the call's error
/// 87 for one wasn't probed for PlayMetaFile either.
pub fn play_di_bits(cpu: &mut Cpu, args: &[u32; 13]) {
    let _ = stretch(cpu, args, false, draw::Stretch::Gdi, true, true, false);
}

/// Whether a StretchDIBits call or a DIB record that `stretch_report`
/// says `counts` leaves error 87, once it has `drawn`: if it drew, it
/// uses up a memory DC's first stretch (`dc::first_stretch`), which
/// leaves none. One that fails leaves the mark for the next.
pub fn stretch_leaves(cpu: &mut Cpu, hdc: u32, counts: bool, drawn: bool) -> bool {
    counts && drawn && !super::dc::first_stretch(cpu, hdc)
}

/// Whether StretchDIBits with `args`, the call's if `api` is set, else a
/// DIB record's that copies with a source (a BITBLT or STRETCHBLT, `blit`)
/// or draws its bits (a STRETCHDIBITS or SETDIBITSTODEVICE), leaves
/// error 87 on Windows 98 SE, given that it draws and isn't the DC's
/// first, which `stretch_leaves` decides once it has drawn. It changes
/// nothing. A printer leaves none
/// (fixtures/probe-enh-metafile, results-printer-win98se-86box.txt,
/// "printer API StretchDIBits" and the printer's records), and neither
/// does one that draws where none of it shows.
///
/// The rest leave it after a DIB drawn at another size or mirrored, the
/// mapping's turns included ("STRETCHDIBITS under a mapping upside
/// down"), and the BITBLT and STRETCHBLT records at the DIB's size too,
/// on every target ("API StretchDIBits" and "first ... record" in
/// results-win98se-86box.txt, results-depth-win98se-86box.txt and
/// results-depth-trio64-win98se-86box.txt), but for two cases:
/// - On the S3 ViRGE's desktops of 8, 16 and 24 bits and the S3
///   Trio64's of 32, a DIB of 8 bits on a desktop of 8 or 16, one of 16
///   bits on a desktop of 16 and one of 32 on a desktop of 32, not
///   mirrored, into a bitmap of the screen's format, the screen or a
///   window, not a monochrome bitmap, and not a BITBLT or STRETCHBLT
///   record ("BITBLT record of 8 bits into"). The Trio64's 16-bit desktop
///   leaves error 87 for a DIB of 16 bits too; this follows the ViRGE,
///   as the rest of the emulator's GDI does (#4615).
/// - The first of the others into a memory DC, a call's or a record's, of
///   any DIB, size, mirror or bitmap ("first StretchDIBits into" and "first
///   ... record into", on both cards and every desktop), unless a BitBlt or
///   StretchBlt that `draw::blit_marked` counts, DrawDibDraw at another
///   size, or at its size as `msvfw32::at_its_size_counts` says, or
///   SetDIBitsToDevice of rows above its band (`set_di_bits_to_device`)
///   came before, drawn or, for the blits that fail, not. PatBlt,
///   Rectangle, SetDIBitsToDevice of rows in its band and records without a
///   DIB don't count. A new DC with the same bitmap starts again; a new
///   bitmap in the same DC doesn't. The screen's and windows' DCs left
///   error 87 every time the rule above for a DIB's depth doesn't leave
///   none. Now and then Windows 98 SE left 87 the first time too, in the
///   probe's own DC always: what decides that wasn't found, and this
///   follows the usual answer (fixtures/probe-enh-metafile/README.md).
pub fn stretch_report(cpu: &mut Cpu, args: &[u32; 13], api: bool, blit: bool) -> bool {
    let [hdc, x, y, w, h, _, _, ws, hs, ..] = args.map(|v| v as i32);
    let Some(dc) = gdi(cpu).dc(hdc as u32) else {
        return false;
    };
    // The call's far edge in 16 bits, as Windows 98 SE's GDI has it:
    // drawn at y 32767, 4 high, it reaches past -32768 and over the
    // surface, and leaves error 87 though it draws nothing ("StretchDIBits
    // at y 32767, 8 by 4"). A STRETCHDIBITS record's keeps 32 bits: one at
    // x 32760 to 32767, 8 wide, leaves none (EMF16.EXE, "STRETCHDIBITS
    // record at 32764,10" and those by it).
    let end = |a: i32, b: i32| {
        if api {
            (a as i16).wrapping_add(b as i16) as i32
        } else {
            a.wrapping_add(b)
        }
    };
    let (x0, y0) = dc.to_device(x, y);
    let (x1, y1) = dc.to_device(end(x, w), end(y, h));
    let (kind, target) = (dc.kind, dc.attrs.bitmap);
    // Drawn where none of it shows, it leaves no error ("StretchDIBits at
    // 30000,10, 8 by 4", EMF16.EXE).
    let dc = dc.clone();
    let (clip, _) = super::dc::effective_clip(cpu, &dc);
    let span = |a: i32, b: i32| (a.min(b), a.max(b));
    let ((l, r), (t, b)) = (span(x0, x1), span(y0, y1));
    if !clip.overlaps(&super::Rect::new(l, t, r, b)) {
        return false;
    }
    // Into a memory DC's own 1 by 1 bitmap, which it has before one is
    // selected, it leaves none ("first StretchDIBits at 0,0 into a DC of
    // its own 1 by 1 bitmap: err 0, again 0").
    if kind == super::dc::MEMORY && target == super::handle(super::DEFAULT_BITMAP as usize) {
        return false;
    }
    // Whether the target is GDI's own (a bitmap of the screen's format,
    // the screen or a window). Other DCs, printers among them, leave no
    // error.
    let own = match kind {
        super::dc::DISPLAY | super::dc::WINDOW => true,
        super::dc::MEMORY => gdi(cpu)
            .bitmap(target)
            .is_some_and(|b| b.dib.is_none() && b.bpp != 1),
        _ => return false,
    };
    let (dx, dy) = (x1 as i64 - x0 as i64, y1 as i64 - y0 as i64);
    let (ws, hs) = (ws as i64, hs as i64);
    if dx == ws && dy == hs && !blit {
        return false;
    }
    let mirrored = (dx < 0) != (ws < 0) || (dy < 0) != (hs < 0);
    if let Some(info) = read_info(cpu, args[10], args[11], hdc as u32) {
        let desktop = super::dc::device_depth(cpu);
        // Not a BITBLT's or STRETCHBLT's: one of 8, 16 or 32 bits left 87
        // on every desktop ("BITBLT record of 8 bits into", "BITBLT
        // record of 32 bits into").
        let depth = matches!((info.bpp, desktop), (8, 8 | 16) | (16, 16) | (32, 32));
        if own && !mirrored && !blit && depth {
            return false;
        }
    }
    true
}

/// StretchDIBits, with a DIB of more than 8 bits a pixel stretched and
/// dithered to the halftone palette when `halftone` is set, as DrawDib
/// draws one on a display of 256 colours (`dither`). It takes Windows
/// 98's time with `Shim::Win31DibCosts` too: WfW's DrawDib wasn't
/// measured.
pub fn stretch_dib(cpu: &mut Cpu, args: &[u32], halftone: bool) -> Option<u32> {
    Some(
        match stretch(cpu, args, halftone, draw::Stretch::Gdi, false, false, false)? {
            Ok(()) => (args[8] as i32).unsigned_abs(),
            Err(code) => code,
        },
    )
}

/// `stretch_dib`: whether it did its work, for the callers whose success
/// isn't the source's height it gives back, which is 0 for a source of
/// no rows: the players' blits and DrawDibDraw. `how` picks the source
/// pixels: GDI's for an enhanced metafile's DIB records, the plain way
/// for DrawDib, which stretches with code of its own. `blit`: for a
/// BITBLT or STRETCHBLT record.
pub fn stretch_dib_done(
    cpu: &mut Cpu,
    args: &[u32],
    halftone: bool,
    how: draw::Stretch,
    blit: bool,
) -> Option<bool> {
    Some(stretch(cpu, args, halftone, how, false, false, blit)?.is_ok())
}

/// `stretch_dib`'s work: what StretchDIBits gives back where it fails.
/// It takes WfW's time for a Win16 task's StretchDIBits with
/// `Shim::Win31DibCosts` when `win31`, and plays a Windows metafile's DIB
/// record when `record` (`play_di_bits`). A `blit` stretches the DIB as
/// pixels of the target's own kind (`draw::Source::drawn`).
fn stretch(
    cpu: &mut Cpu,
    args: &[u32],
    halftone: bool,
    how: draw::Stretch,
    win31: bool,
    record: bool,
    blit: bool,
) -> Option<Result<(), u32>> {
    let [hdc, xd, yd, wd, hd, xs, ys, ws, hs, bits, at, usage, rop] = args.try_into().unwrap();
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(Err(0));
    };
    // A header with a biSize of 0 fails with GDI_ERROR and error 87 on
    // Windows 98 SE ("first after a bad header: -1 err 00000057" in
    // results-pass-win98se-86box.txt). The other headers `read_info`
    // rejects fail the same way, unprobed (#4792).
    let Some(info) = read_info(cpu, at, usage, hdc) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(Err(GDI_ERROR));
    };
    // An RLE DIB without the size of its codes, and DIB bits at NULL,
    // fail with GDI_ERROR and error 87 on Windows 98 SE, and don't use up
    // a memory DC's first stretch (fixtures/probe-enh-metafile, "first
    // after RLE8 without a size: -1 err 00000057, then 5 by 2 2 err
    // DEADBEEF", "first after no bits" in results-pass-win98se-86box.txt).
    // Both were probed with SRCCOPY into a memory DC; other targets
    // weren't, nor bits that aren't NULL but can't be read, which go on
    // to `read_dib_drawn` (#4792).
    if info.rle_without_size() || bits == 0 && draw::uses_source((rop >> 16) as u8) {
        if !record {
            set_error(cpu, ERROR_INVALID_PARAMETER);
        }
        return Some(Err(GDI_ERROR));
    }
    let height = info.abs_height();
    let (x0, y0) = dc.to_device(xd as i32, yd as i32);
    // A program's values wrap, as SetDIBitsToDevice's do.
    let (x1, y1) = dc.to_device(
        (xd as i32).wrapping_add(wd as i32),
        (yd as i32).wrapping_add(hd as i32),
    );
    let source = if draw::uses_source((rop >> 16) as u8) {
        let Some((mut src, drawn)) = read_dib_drawn(cpu, &info, bits, 0, height as u32) else {
            return Some(Err(0));
        };
        let all = || vec![true; src.width as usize * src.height as usize];
        let (xs, ys, ws, hs) = (xs as i32, ys as i32, ws as i32, hs as i32);
        // At its own size a blit is a plain copy, whichever its pixels are.
        let stretched = (x1.wrapping_sub(x0), y1.wrapping_sub(y0)) != (ws, hs);
        let drawn = drawn.or_else(|| (blit && stretched).then(all));
        // The source's coordinates start at the DIB's bottom, even for a
        // DIB whose rows run top down.
        let top = height.wrapping_sub(ys).wrapping_sub(hs);
        let mut rect = (xs, top, xs.wrapping_add(ws), top.wrapping_add(hs));
        // DrawDib stretches the picture to the destination and dithers
        // that, which is then drawn 1:1. A mirrored one (which DrawDib's
        // callers don't ask for) is dithered at its own size.
        if halftone && src.bpp > 8 {
            let (w, h) = (x1.wrapping_sub(x0), y1.wrapping_sub(y0));
            if w > 0 && h > 0 && ws > 0 && hs > 0 {
                src = super::dither::to_halftone(&src, rect, w, h);
                rect = (0, 0, w, h);
            } else {
                let whole = (0, 0, src.width, src.height);
                src = super::dither::to_halftone(&src, whole, src.width, src.height);
            }
        }
        Some((
            Source {
                surface: src,
                bk_color: 0xFFFFFF,
                bk_through: None,
                origin: (0, 0),
                drawn,
            },
            rect,
        ))
    } else {
        None
    };
    // DrawDib's dithered picture is drawn at its size.
    let how = if halftone { draw::Stretch::Plain } else { how };
    let used = source.is_some();
    draw::blit_with(cpu, hdc, (x0, y0, x1, y1), source, rop, how);
    if used && win31 {
        let (width, height_drawn) = ((x1 - x0).unsigned_abs(), (y1 - y0).unsigned_abs());
        let cols = (ws as i32).unsigned_abs().min(info.width.unsigned_abs());
        // The source's scan lines, from its bottom, as `rect` above.
        let (ys, hs) = (ys as i32, hs as i32);
        let bottom = ys.min(ys.wrapping_add(hs)).clamp(0, height);
        let rows = hs.unsigned_abs().min((height - bottom) as u32);
        let drawn = dib_costs::Drawing {
            draw: dib_costs::Draw::StretchWindow,
            lines: height as u32,
            cols,
            from: bottom as u32,
            rows,
            width,
            height: height_drawn,
            pixels: u64::from(width) * u64::from(height_drawn),
            scaled: width != (ws as i32).unsigned_abs() || height_drawn != hs.unsigned_abs(),
        };
        take_win31_device_time(cpu, hdc, &info, bits, drawn, true);
    }
    Some(Ok(()))
}

/// GetDIBColorTable(hdc, start, count, colors): the color table of the
/// DIB section selected into a memory DC.
pub fn get_dib_color_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, start, count, out) = (args[0], args[1] as usize, args[2] as usize, args[3]);
    let Some(colors) = selected_table(cpu, hdc) else {
        return Some(0);
    };
    let end = (start + count).min(colors.len());
    if start >= end {
        return Some(0);
    }
    let quads: Vec<u32> = colors[start..end]
        .iter()
        .map(|&c| color_to_quad(c))
        .collect();
    write_words(cpu, out, &quads);
    Some((end - start) as u32)
}

/// SetDIBColorTable(hdc, start, count, colors).
pub fn set_dib_color_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, start, count, at) = (args[0], args[1] as usize, args[2] as usize, args[3]);
    let Some(colors) = selected_table(cpu, hdc) else {
        return Some(0);
    };
    let end = (start + count).min(colors.len());
    if start >= end {
        return Some(0);
    }
    let new = read_words(cpu, at, end - start);
    let bitmap = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.bitmap);
    if let Some(b) = gdi(cpu).bitmap_mut(bitmap)
        && let Some(d) = &mut b.dib
    {
        for (i, q) in new.into_iter().enumerate() {
            d.colors[start + i] = quad_to_color(q);
        }
    }
    Some((end - start) as u32)
}

/// The color table of the DIB section selected into the DC `hdc`.
fn selected_table(cpu: &mut Cpu, hdc: u32) -> Option<Vec<u32>> {
    let Some(dc) = gdi(cpu).dc(hdc).cloned() else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return None;
    };
    let b = gdi(cpu).bitmap(dc.attrs.bitmap)?;
    let d = b.dib.as_ref()?;
    (b.bpp <= 8).then(|| d.colors.clone())
}

/// GetBitmapDimensionEx(bitmap, size).
pub fn get_bitmap_dimension_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(d) = gdi(cpu).bitmap(args[0]).map(|b| b.dimension) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    write_words(cpu, args[1], &[d.0 as u32, d.1 as u32]);
    Some(TRUE)
}

/// SetBitmapDimensionEx(bitmap, width, height, old).
pub fn set_bitmap_dimension_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let new = (args[1] as i32, args[2] as i32);
    let Some(b) = gdi(cpu).bitmap_mut(args[0]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let old = std::mem::replace(&mut b.dimension, new);
    if args[3] != 0 {
        write_words(cpu, args[3], &[old.0 as u32, old.1 as u32]);
    }
    Some(TRUE)
}

/// A pattern brush's pattern from the bitmap `handle`: at most 8x8 on
/// Windows 95, which uses the bitmap's top-left corner.
pub fn pattern_of(cpu: &mut Cpu, handle: u32) -> Option<Pattern> {
    let b = header(cpu, handle)?;
    let s = bitmap_surface(cpu, handle)?;
    let (w, h) = (b.width.min(8), b.height.min(8));
    let mono = s.mono;
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let v = s.get(x, y);
            pixels.push(if mono { v } else { s.marked_color(v) });
        }
    }
    Some(Pattern {
        width: w.max(1),
        height: h.max(1),
        pixels,
        mono,
    })
}

/// A DIB pattern brush's pattern from the packed DIB at `at`: none for
/// one without pixels.
pub fn pattern_of_packed_dib(cpu: &mut Cpu, at: u32, usage: u32) -> Option<Pattern> {
    let info = read_info(cpu, at, usage, 0)?;
    let bits = at + info.header_size + table_bytes(&info, usage);
    let s = read_dib(cpu, &info, bits, 0, info.abs_height() as u32)?;
    let (w, h) = (info.width.min(8), info.abs_height().min(8));
    if w < 1 || h < 1 {
        return None;
    }
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        // The pattern's rows from the image's top.
        let row = s.height - h + y;
        for x in 0..w {
            pixels.push(s.marked_color(s.get(x, row.max(0))));
        }
    }
    Some(Pattern {
        width: w,
        height: h,
        pixels,
        mono: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rle(width: i32, height: i32, compression: u32, codes: &[u8]) -> Vec<u8> {
        let bpp = if compression == BI_RLE4 { 4 } else { 8 };
        let info = DibInfo {
            width,
            height,
            bpp,
            compression,
            ..DibInfo::default()
        };
        decode_rle(codes, &info)
    }

    /// RLE8 rows of an odd width, padded to 4 bytes: a run, the end of
    /// the line, absolute pixels with their pad byte, the end.
    #[test]
    fn rle8_unpacks_runs_and_absolute_pixels() {
        let codes = [3, 0xAA, 0, 0, 0, 3, 1, 2, 3, 0, 0, 1];
        let rows = rle(3, 2, BI_RLE8, &codes);
        assert_eq!(rows, [0xAA, 0xAA, 0xAA, 0, 1, 2, 3, 0]);
    }

    /// RLE4 with an odd width: a run of two colors in turn, absolute
    /// pixels padded to a word, a delta over a line that keeps its
    /// zeros, and codes after the end of the bitmap, which don't count.
    #[test]
    fn rle4_unpacks_runs_absolute_pixels_and_deltas() {
        let codes = [
            5, 0x12, 0, 0, // 1 2 1 2 1, end of line
            0, 5, 0x34, 0x56, 0x70, 0, // 3 4 5 6 7 and the pad
            0, 0, 0, 2, 3, 1, // end of line, three right and one up
            2, 0x89, 0, 1, // 8 9, end of bitmap
            2, 0xFF,
        ];
        let rows = rle(5, 4, BI_RLE4, &codes);
        let expected = [
            [0x12, 0x12, 0x10, 0],
            [0x34, 0x56, 0x70, 0],
            [0, 0, 0, 0],
            [0, 0x08, 0x90, 0],
        ];
        assert_eq!(rows, expected.concat());
    }
}
