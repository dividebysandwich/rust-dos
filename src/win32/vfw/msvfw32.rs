//! MSVFW32.DLL: the DrawDib functions, which draw a DIB to a DC and
//! decompress it first when it is compressed; ICInfo, ICOpen, ICLocate,
//! ICGetInfo and ICClose, which find, open and describe the decompressors
//! codec.rs has; ICSendMessage and ICDecompress, through which a program
//! decompresses frames itself; Microsoft Video 1's compressor and the
//! ICSeqCompressFrame functions (compress.rs); VideoForWindowsVersion; and
//! MCIWndCreateA, which makes a window that plays a file through MCI
//! (mciwnd.rs). The DrawDib functions' behaviour follows Wine's
//! drawdib.c (LGPL 2.1 or later):
//!
//! Copyright 2000 Bradley Baetz
//!
//! A DrawDib keeps the picture it decompressed last in a 24-bit DIB in
//! the process heap, which DrawDibDraw then draws with StretchDIBits;
//! DDF_UPDATE draws it again and DDF_DONTDRAW decompresses without
//! drawing. DrawDibBegin fails for a DIB no codec of codec.rs takes. An
//! uncompressed DIB goes to StretchDIBits as it is. On a display of 256
//! colours a picture of more than 8 bits a pixel is stretched to the
//! destination and dithered to the halftone palette (`gdi32::dither`),
//! but for a Cinepak one: iccvid.dll decodes that to 8 bits itself, in
//! a palette of its own (`cinepak::palette_8`), at the size of the
//! picture or twice it, and DrawDib stretches that.
//! A save state keeps the DIB but not the decoder: after a restore the
//! decoder refuses the frames up to the next key frame, and the picture
//! stays until then.

use super::codec::{self, Codec};
use super::indeo4::palette::Dither;
use super::msvideo1;
use crate::cpu::Cpu;
use crate::win32::gdi32::bitmap;
use crate::win32::kernel32::virtual_memory::allows;
use crate::win32::stubs::{self, Api, Conv, Dll};
use crate::win32::version::{self, WindowsVersion};

pub static DLL: Dll = Dll {
    name: "MSVFW32.DLL",
    base: 0xBF6C_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(name: &'static str, ordinal: u16, args: u8, handler: stubs::Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

const fn cdecl(name: &'static str, ordinal: u16, args: u8, handler: stubs::Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Cdecl,
        handler,
    }
}

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("DrawDibOpen", 10, 0, draw_dib_open),
    stdcall("DrawDibClose", 5, 1, draw_dib_close),
    stdcall("DrawDibBegin", 3, 8, draw_dib_begin),
    stdcall("DrawDibEnd", 7, 1, draw_dib_end),
    stdcall("DrawDibDraw", 6, 13, draw_dib_draw),
    stdcall("DrawDibStart", 14, 2, known),
    stdcall("DrawDibStop", 15, 1, known),
    stdcall("DrawDibRealize", 12, 3, zero),
    stdcall("DrawDibSetPalette", 13, 2, known),
    stdcall("DrawDibGetPalette", 9, 1, zero),
    stdcall("DrawDibChangePalette", 4, 4, known),
    stdcall("DrawDibGetBuffer", 8, 4, zero),
    stdcall("DrawDibTime", 16, 2, zero),
    stdcall("DrawDibProfileDisplay", 11, 1, profile_display),
    stdcall("ICInfo", 33, 3, ic_info),
    stdcall("ICOpen", 37, 3, super::driver::ic_open),
    stdcall("ICClose", 22, 1, super::driver::ic_close),
    stdcall("ICLocate", 35, 5, super::driver::ic_locate),
    stdcall("ICSendMessage", 40, 4, super::driver::ic_send_message),
    Api {
        name: "ICDecompress",
        ordinal: 26,
        args: 6,
        conv: Conv::Cdecl,
        handler: super::driver::ic_decompress,
    },
    stdcall("ICGetInfo", 30, 3, super::driver::ic_get_info),
    stdcall("VideoForWindowsVersion", 2, 0, video_for_windows_version),
    cdecl("MCIWndCreateA", 45, 4, super::mciwnd::create),
    cdecl("MCIWndCreate", 44, 4, super::mciwnd::create),
    cdecl("MCIWndRegisterClass", 47, 0, super::mciwnd::register_class),
    // The MCIWnd class's window procedure, which isn't exported.
    stdcall("MCIWndProc", 0, 4, super::mciwnd::window_proc),
    stdcall("ICSeqCompressFrameStart", 43, 2, super::compress::seq_start),
    stdcall("ICSeqCompressFrame", 41, 5, super::compress::seq_frame),
    stdcall("ICSeqCompressFrameEnd", 42, 1, super::compress::seq_end),
    stdcall("ICCompressorFree", 25, 1, super::compress::compressor_free),
    // For MCI, AVIFIL32 and DrawDib, which isn't exported.
    stdcall("FilmOpen", 0, 3, super::driver::film_open),
];

/// Where a program calls the function `name`.
pub(crate) fn address_of(cpu: &Cpu, name: &str) -> u32 {
    let dll = crate::win32::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("MSVFW32 is built in");
    crate::win32::stub_tables::address(cpu, dll, api_index(name))
}

/// The place of the function `name` in the table.
pub fn api_index(name: &str) -> usize {
    APIS.iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("MSVFW32 has no {name}"))
}

/// VideoForWindowsVersion(): the value Windows 98 SE's MSVFW32.DLL
/// (4.10.0.1998) returned to the probe in
/// tests/win32/data/win98se-vfw-version.c. What Windows 95 and the first
/// Windows 98 return hasn't been measured, so a call there does what a
/// call of a missing function does, and the message that ends the
/// program names the setting that has the value. GeoSafari Animals
/// imports the function by its ordinal.
fn video_for_windows_version(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    match version::current(cpu) {
        WindowsVersion::Win98Se => Some(0x0403_07CE),
        WindowsVersion::Win95 | WindowsVersion::Win98 => crate::win32::not_written_here(
            cpu,
            DLL.name,
            "VideoForWindowsVersion",
            0,
            " under this version: windows_version=98se has it",
        ),
    }
}

/// ICINFO's size: six DWORDs, then szName[16], szDescription[128] and
/// szDriver[128] in UTF-16.
pub(super) const ICINFO: u32 = 24 + 2 * (16 + 128 + 128);
pub(super) const ICTYPE_VIDEO: u32 = u32::from_le_bytes(*b"vidc");
/// ICINFO's dwVersionICM: the ICM version, 1.04.
pub(super) const ICVERSION: u32 = 0x0104;

/// ICInfo(fccType, fccHandler, lpicinfo): whether a codec of the type
/// (`vidc`, or any with 0) is installed. A handler under 256 is an index
/// into the type's codecs, which a program counts up from 0 until the
/// call fails; any other is the codec's FourCC, compared without regard
/// to case. The ICINFO filled is as Windows 98 SE's ICInfo fills it
/// (`fixtures/probe-icinfo-drivers32`): the type and handler,
/// dwVersionICM and the driver's file, with no flags, version, name or
/// description (ICGetInfo's). Age of Empires asks for `iv41`, Indeo 4,
/// before it plays its films.
///
/// The codecs that SYSTEM.INI's `[drivers32]` names (`VIDC.<FourCC>=
/// <driver>`), where a setup that installs a codec puts it, come after
/// the built-in ones, by index and by FourCC. Windows 98 SE lists every
/// such line by index, in the file's order with the FourCC in lower case,
/// and finds it by its FourCC, whether its driver's file is there or not
/// (the same probe; its own list is these lines alone). A process keeps
/// the list by index it read first (`listed_ini_codecs`). ICOpen loads
/// the driver (`driver::ic_open`), and fails without the file, as on
/// Windows 98 SE. Close Combat's setup installs
/// `VIDC.YVU9=iyvu9_32.dll`, and the game counts the codecs by index and
/// stops with "requires Indeo 4.1" unless `yvu9` is among them. A FourCC
/// that isn't installed fails with the type, the handler and
/// dwVersionICM written, as Windows 98 SE writes them for `vidc`. The
/// type written is `vidc` for 0 and for `VIDC` too, which the probe
/// didn't try.
pub(crate) fn ic_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[kind, handler, info] = args else {
        unreachable!()
    };
    if info == 0 || !allows(cpu, info, ICINFO, true) {
        return Some(0);
    }
    if kind != 0 && !video(kind) {
        return Some(0);
    }
    if handler < 256 {
        if let Some(&(fourcc, driver)) = codec::INSTALLED.get(handler as usize) {
            write_info(cpu, info, fourcc, 0, 0, "", "", Some(driver));
            return Some(1);
        }
        let index = handler as usize - codec::INSTALLED.len();
        let Some((fourcc, driver)) = listed_ini_codecs(cpu).get(index).cloned() else {
            return Some(0);
        };
        write_info(cpu, info, &fourcc, 0, 0, "", "", Some(&driver));
        return Some(1);
    }
    if let Some(&(fourcc, driver)) = installed(handler) {
        write_info(cpu, info, fourcc, 0, 0, "", "", Some(driver));
        return Some(1);
    }
    let wanted = handler.to_le_bytes().map(|b| b.to_ascii_lowercase());
    if let Some((fourcc, driver)) = ini_codecs(cpu).into_iter().find(|(f, _)| *f == wanted) {
        write_info(cpu, info, &fourcc, 0, 0, "", "", Some(&driver));
        return Some(1);
    }
    for (offset, value) in [(4, ICTYPE_VIDEO), (8, handler), (20, ICVERSION)] {
        cpu.bus.guest_write_32(info + offset, value);
    }
    Some(0)
}

/// The video codecs that SYSTEM.INI's `[drivers32]` names as
/// `VIDC.<FourCC>=<driver>`, the prefix in any case, in the file's order:
/// each FourCC in lower case with its driver's file. A FourCC that a
/// built-in codec has, or that an earlier line named, is left out, so
/// each codec is listed once.
pub(super) fn ini_codecs(cpu: &mut Cpu) -> Vec<([u8; 4], String)> {
    let mut codecs: Vec<([u8; 4], String)> = Vec::new();
    for (key, value) in crate::win32::kernel32::profile_entries(cpu, b"SYSTEM.INI", b"drivers32") {
        let Some(fourcc) = key
            .get(..5)
            .filter(|prefix| prefix.eq_ignore_ascii_case(b"VIDC."))
            .and_then(|_| <[u8; 4]>::try_from(&key[5..]).ok())
        else {
            continue;
        };
        let fourcc = fourcc.map(|b| b.to_ascii_lowercase());
        let handler = u32::from_le_bytes(fourcc);
        if installed(handler).is_none() && codecs.iter().all(|(f, _)| *f != fourcc) {
            codecs.push((fourcc, crate::dosstr::from_bytes(&value)));
        }
    }
    codecs
}

/// `ini_codecs` as the process read them the first time it listed the
/// codecs by index past the built-in ones. Windows 98 SE's MSVFW32 keeps
/// the list it read first, so a line written to SYSTEM.INI after that
/// shows only in the list of a new process
/// (`fixtures/probe-icinfo-drivers32`). ICInfo by FourCC reads the file
/// at each call here; the probe didn't try that within one process.
fn listed_ini_codecs(cpu: &mut Cpu) -> &[([u8; 4], String)] {
    if crate::win32::process(cpu).vfw.ini_codecs.is_none() {
        let codecs = ini_codecs(cpu);
        crate::win32::process(cpu).vfw.ini_codecs = Some(codecs);
    }
    crate::win32::process(cpu).vfw.ini_codecs.as_deref().unwrap_or_default()
}

/// An ICINFO at `at`: the codec `fourcc`'s type and handler, its flags
/// and versions, and its name, description and driver's file in UTF-16.
/// With no `driver`, szDriver is left as it is, as a driver answering
/// ICM_GETINFO leaves it for MSVFW32 to fill.
#[allow(clippy::too_many_arguments)]
fn write_info(
    cpu: &mut Cpu,
    at: u32,
    fourcc: &[u8; 4],
    flags: u32,
    version: u32,
    name: &str,
    description: &str,
    driver: Option<&str>,
) {
    let mut bytes = Vec::with_capacity(ICINFO as usize);
    for value in [
        ICINFO,
        ICTYPE_VIDEO,
        u32::from_le_bytes(*fourcc),
        flags,
        version,
        ICVERSION,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let texts = [
        Some((name, 16)),
        Some((description, 128)),
        driver.map(|driver| (driver, 128)),
    ];
    for (text, chars) in texts.into_iter().flatten() {
        let end = bytes.len() + 2 * chars;
        // The last character stays the terminating 0.
        for unit in text.encode_utf16().take(chars - 1) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.resize(end, 0);
    }
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// Whether `kind` is `vidc`, the type of the codecs here, in either case.
pub(super) fn video(kind: u32) -> bool {
    codec::upper(kind) == codec::upper(ICTYPE_VIDEO)
}

/// The installed codec of FourCC `handler`, compared without regard to
/// case, as Windows finds `vidc.<FourCC>` among SYSTEM.INI's [drivers32]
/// keys.
pub(super) fn installed(handler: u32) -> Option<&'static (&'static [u8; 4], &'static str)> {
    let handler = codec::upper(handler);
    codec::INSTALLED
        .iter()
        .find(|(fourcc, _)| codec::upper(u32::from_le_bytes(**fourcc)) == handler)
}

/// ICOpen's modes a decompressor takes: ICMODE_DECOMPRESS,
/// ICMODE_FASTDECOMPRESS and ICMODE_QUERY; and those a compressor
/// takes, ICMODE_COMPRESS and ICMODE_FASTCOMPRESS.
pub(super) const ICMODE_COMPRESS: u32 = 1;
pub(super) const ICMODE_FASTCOMPRESS: u32 = 5;
pub(super) const ICMODE_DECOMPRESS: u32 = 2;
pub(super) const ICMODE_FASTDECOMPRESS: u32 = 3;
const ICMODE_QUERY: u32 = 4;
/// ICClose's ICERR_OK and ICERR_BADHANDLE.
pub(super) const ICERR_OK: u32 = 0;
pub(super) const ICERR_BADHANDLE: u32 = -8i32 as u32;

/// ICOpen(fccType, fccHandler, wMode): a handle to the installed codec,
/// or 0 when there is none. Microsoft Video 1 opens to compress as well
/// (ICMODE_COMPRESS, ICMODE_FASTCOMPRESS), as msvidc32.dll does on
/// Windows 98 SE (compress.rs). Another codec opened to compress, and
/// any opened to draw (ICMODE_DRAW), gets 0. That is this module's
/// choice: Windows 98 SE's Cinepak driver compresses, and Wine's
/// decoders open whatever the mode. But those codecs here only
/// decompress and there is no ICDraw, so a handle would stop the program
/// at its next call, where 0 tells it that no codec does the job.
/// Rent-A-Hero opens `vidc`/`IV50` to see that Indeo 5 is there before
/// it starts, and stops when it isn't.
pub(crate) fn ic_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[kind, handler, mode] = args else {
        unreachable!()
    };
    let Some((fourcc, _)) = installed(handler).filter(|_| video(kind)) else {
        return Some(0);
    };
    let fourcc = codec::upper(u32::from_le_bytes(**fourcc));
    let compresses = fourcc == MSVC && matches!(mode, ICMODE_COMPRESS | ICMODE_FASTCOMPRESS);
    if !compresses && !matches!(mode, ICMODE_DECOMPRESS | ICMODE_FASTDECOMPRESS | ICMODE_QUERY) {
        return Some(0);
    }
    Some(open(cpu, fourcc))
}

/// A new handle to the codec `fourcc` (in capitals), with no decoder
/// yet.
pub(crate) fn open(cpu: &mut Cpu, fourcc: u32) -> u32 {
    let vfw = &mut crate::win32::process(cpu).vfw;
    let slot = super::free_slot(&mut vfw.codecs);
    vfw.codecs[slot] = Some(fourcc);
    if vfw.decoders.len() <= slot {
        vfw.decoders.resize_with(slot + 1, Codec::default);
    }
    vfw.decoders[slot] = Codec::default();
    set_given_palette(vfw, slot, None);
    set_keeps_transparent(vfw, slot, false);
    slot as u32 + 1
}

/// Keeps whether the handle at `slot` of `vfw` leaves transparent
/// pixels alone (`State::keeps_transparent`).
fn set_keeps_transparent(vfw: &mut super::State, slot: usize, keep: bool) {
    if vfw.keeps_transparent.len() <= slot {
        vfw.keeps_transparent.resize(slot + 1, false);
    }
    vfw.keeps_transparent[slot] = keep;
}

/// Keeps `palette` as the palette given to the handle at `slot` of
/// `vfw` (`State::palettes`).
fn set_given_palette(vfw: &mut super::State, slot: usize, palette: Option<Vec<u32>>) {
    if vfw.palettes.len() <= slot {
        vfw.palettes.resize(slot + 1, None);
    }
    vfw.palettes[slot] = palette;
}

/// Close the handle `hic` of a built-in codec, as ICClose does: ICERR_OK,
/// or ICERR_BADHANDLE for a handle that isn't open.
pub(crate) fn ic_close_handle(cpu: &mut Cpu, hic: u32) -> u32 {
    let vfw = &mut crate::win32::process(cpu).vfw;
    let slot = (hic as usize).checked_sub(1);
    let open = slot
        .and_then(|slot| vfw.codecs.get_mut(slot))
        .and_then(Option::take);
    if let Some(decoder) = slot.and_then(|slot| vfw.decoders.get_mut(slot)) {
        *decoder = Codec::default();
    }
    if let Some(palette) = slot.and_then(|slot| vfw.palettes.get_mut(slot)) {
        *palette = None;
    }
    if let Some(keep) = slot.and_then(|slot| vfw.keeps_transparent.get_mut(slot)) {
        *keep = false;
    }
    if open.is_some() {
        ICERR_OK
    } else {
        ICERR_BADHANDLE
    }
}

/// ICGetInfo(hic, lpicinfo, cb): the ICINFO of the open codec, which on
/// Windows its driver fills (ICM_GETINFO, `get_info`) with its name and
/// description, and MSVFW32 with the driver's file. It answers what the
/// driver does: ICINFO's size, or 0 when `cb` is smaller than an ICINFO.
/// A handle that isn't open gets ICERR_BADHANDLE, and no ICINFO
/// MMSYSERR_INVALPARAM, as Wine's ICGetInfo gives. Actua Soccer 2 asks
/// for its intro film's Microsoft Video 1 decoder's after ICLocate,
/// before it decompresses, and stops without it.
pub(crate) fn ic_get_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hic, info, size] = args else {
        unreachable!()
    };
    let Some(open) = open_codec(cpu, hic) else {
        return Some(ICERR_BADHANDLE);
    };
    if info == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    Some(get_info(cpu, open, info, size, true))
}

/// ICM_GETINFO(lpicinfo, cb) of the open codec `open`: with no ICINFO,
/// its size; 0 when `cb` is smaller than an ICINFO; else the ICINFO
/// filled and its size. Microsoft Video 1's is what Windows 98 SE's
/// msvidc32.dll gave the probe in fixtures/probe-vfw-write-win98: its
/// FourCC in capitals, dwFlags VIDCF_QUALITY | VIDCF_TEMPORAL and
/// dwVersion 1.0. The other codecs here don't compress: their dwFlags
/// is 0, and dwVersion is ICVERSION, as Wine's drivers give. The driver
/// leaves szDriver alone; ICGetInfo (`with_driver`) fills it.
fn get_info(cpu: &mut Cpu, open: u32, info: u32, size: u32, with_driver: bool) -> u32 {
    if info == 0 {
        return ICINFO;
    }
    if size < ICINFO || !allows(cpu, info, ICINFO, true) {
        return 0;
    }
    let Some(&(fourcc, driver)) = installed(open) else {
        return 0;
    };
    let (name, description) = describe(open);
    let driver = with_driver.then_some(driver);
    let (fourcc, flags, version) = match open {
        MSVC => (b"MSVC", VIDCF_QUALITY | VIDCF_TEMPORAL, 0x0001_0000),
        _ => (fourcc, 0, ICVERSION),
    };
    write_info(cpu, info, fourcc, flags, version, name, description, driver);
    ICINFO
}

/// ICINFO's VIDCF_QUALITY and VIDCF_TEMPORAL.
const VIDCF_QUALITY: u32 = 1;
const VIDCF_TEMPORAL: u32 = 4;

/// ICM_GETINFO, and MMSYSERR_INVALPARAM.
pub(super) const ICM_GETINFO: u32 = 0x5002;
pub(super) const MMSYSERR_INVALPARAM: u32 = 11;

/// The name and description of the installed codec of FourCC `fourcc`
/// (in capitals), as Windows 98's drivers give them. The Indeo drivers'
/// aren't known here, and their ICINFO has none.
fn describe(fourcc: u32) -> (&'static str, &'static str) {
    match &fourcc.to_le_bytes() {
        b"MSVC" => ("MS-CRAM", "Microsoft Video 1"),
        b"CVID" => ("Cinepak", "Cinepak Codec by Radius"),
        _ => ("", ""),
    }
}

/// The BITMAPINFO at `at`, its header and colours: None if the header
/// can't be read, and the colours as far as they can.
fn read_format(cpu: &mut Cpu, at: u32) -> Option<codec::Format> {
    if at == 0 || !allows(cpu, at, HEADER, false) {
        return None;
    }
    let mut header = [0; codec::HEADER];
    cpu.bus.guest_read_bytes(at, &mut header);
    let len = readable(cpu, at, codec::Format::size(&header) as u32);
    let mut info = vec![0; len as usize];
    cpu.bus.guest_read_bytes(at, &mut info);
    codec::Format::parse(&info)
}

/// The installed codec open as `hic`: its FourCC in capitals.
fn open_codec(cpu: &mut Cpu, hic: u32) -> Option<u32> {
    let slot = (hic as usize).checked_sub(1)?;
    *crate::win32::process(cpu).vfw.codecs.get(slot)?
}

/// Microsoft Video 1's FourCC as ICOpen keeps it, and its frames'.
const MSVC: u32 = u32::from_le_bytes(*b"MSVC");
const CRAM: u32 = u32::from_le_bytes(*b"CRAM");
/// Indeo 4's FourCC.
const IV41: u32 = u32::from_le_bytes(*b"IV41");
/// Indeo 3's FourCCs, both of its driver's.
const IV31: u32 = u32::from_le_bytes(*b"IV31");
const IV32: u32 = u32::from_le_bytes(*b"IV32");
/// Indeo 5's FourCC.
const IV50: u32 = u32::from_le_bytes(*b"IV50");

/// The decompression messages: ICM_DECOMPRESS_GET_FORMAT, _QUERY,
/// _BEGIN, ICM_DECOMPRESS itself, _END, _SET_PALETTE and _GET_PALETTE.
const ICM_DECOMPRESS_GET_FORMAT: u32 = 0x400A;
pub(super) const ICM_DECOMPRESS_QUERY: u32 = 0x400B;
const ICM_DECOMPRESS_BEGIN: u32 = 0x400C;
pub(super) const ICM_DECOMPRESS: u32 = 0x400D;
const ICM_DECOMPRESS_END: u32 = 0x400E;
const ICM_DECOMPRESS_SET_PALETTE: u32 = 0x401D;
pub(super) const ICM_DECOMPRESS_GET_PALETTE: u32 = 0x401E;
/// ICERR_UNSUPPORTED, ICERR_BADFORMAT and ICERR_BADPARAM.
const ICERR_DONTDRAW: u32 = 1;
const ICERR_UNSUPPORTED: u32 = -1i32 as u32;
const ICERR_BADFORMAT: u32 = -2i32 as u32;
const ICERR_BADPARAM: u32 = -6i32 as u32;
/// BI_BITFIELDS: 16 bits a pixel, with the colours' masks after the
/// header.
const BI_BITFIELDS: u32 = 3;

/// How a decompressed picture is laid out: the pixels, and whether its
/// rows run from the top.
type Layout = (msvideo1::Output, bool);

/// The layout of the uncompressed DIB the BITMAPINFO at `output`
/// describes, and its width and height: 8 bits, 16 (RGB555, or RGB565
/// by its BI_BITFIELDS masks), 24 or 32, from the bottom or the top. An
/// error for another format.
fn output_layout(cpu: &mut Cpu, output: u32) -> Result<(Layout, (u32, u32)), u32> {
    let out = read_info(cpu, output).ok_or(ICERR_BADPARAM)?;
    // BI_BITFIELDS's masks follow a BITMAPINFOHEADER, and are the same
    // place in a BITMAPV4HEADER or V5 one: at 40 either way.
    let masks = output.wrapping_add(HEADER);
    let masks = allows(cpu, masks, 12, false).then(|| {
        let mut mask = |n: u32| cpu.bus.guest_read_32(masks + 4 * n);
        [mask(0), mask(1), mask(2)]
    });
    use msvideo1::Output;
    let layout = match (out.compression, out.bit_count) {
        (BI_RGB, 8) => Output::Indexes,
        (BI_RGB, 16) => Output::Rgb16 { green6: false },
        (BI_RGB, 24) => Output::Rgb24,
        (BI_RGB, 32) => Output::Rgb32,
        (BI_BITFIELDS, 16) => match masks {
            Some([0xF800, 0x07E0, 0x001F]) => Output::Rgb16 { green6: true },
            Some([0x7C00, 0x03E0, 0x001F]) => Output::Rgb16 { green6: false },
            _ => return Err(ICERR_BADFORMAT),
        },
        _ => return Err(ICERR_BADFORMAT),
    };
    let size = (out.width.unsigned_abs(), out.height.unsigned_abs());
    Ok(((layout, out.height < 0), size))
}

/// The formats of a Microsoft Video 1 decompression, from the
/// BITMAPINFOs at `input` and `output`: the stream's, and the layout of
/// the output (none for no `output`). An error for a pair it doesn't
/// decompress. The stream is CRAM (or MSVC) of 8 or 16 bits, and the
/// output an uncompressed DIB of its size (`output_layout`), of 8 bits
/// only for an 8-bit stream.
fn ms_video_1_formats(
    cpu: &mut Cpu,
    input: u32,
    output: u32,
) -> Result<(codec::Format, Option<Layout>), u32> {
    let source = read_format(cpu, input).ok_or(ICERR_BADPARAM)?;
    if !matches!(codec::upper(source.compression), MSVC | CRAM) || !codec::supported(&source) {
        return Err(ICERR_BADFORMAT);
    }
    let depth = msvideo1::Depth::of(source.bits).ok_or(ICERR_BADFORMAT)?;
    if output == 0 {
        return Ok((source, None));
    }
    match output_layout(cpu, output)? {
        (layout, size) if size == (source.width, source.height) && layout.0.takes(depth) => {
            Ok((source, Some(layout)))
        }
        _ => Err(ICERR_BADFORMAT),
    }
}

/// Whether the codec opened as `fourcc` (in capitals) decodes frames of
/// biCompression `compression`: its own FourCC, which for Indeo 3's
/// driver is either of IV31 and IV32.
fn decodes(fourcc: u32, compression: u32) -> bool {
    let compression = codec::upper(compression);
    compression == fourcc || matches!((fourcc, compression), (IV31 | IV32, IV31 | IV32))
}

/// The formats of a decompression by the codec `fourcc` other than
/// Microsoft Video 1, as `ms_video_1_formats` gives them: the stream is one
/// of the codec's that codec.rs decodes, and the output an uncompressed DIB
/// of its size of 16, 24 or 32 bits, or of 8 bits with a colour table that
/// can be read (`output_colours`). codec.rs gives a picture of 24 bits,
/// which is written in the output's format, in 8 bits as the nearest of the
/// DIB's colours, but for Indeo 3, 4 and 5 (`decompress_picture`). These
/// write indexes of their own colours, or of the palette
/// ICM_DECOMPRESS_SET_PALETTE gave: Indeo 4 dithered to it as ir41_32.dll
/// does, Indeo 3 and 5 here the nearest of its colours, in place of their
/// DLLs' rules, which aren't worked out. iccvid.dll gives 8 bits dithered to a
/// palette of its own, or the one ICM_DECOMPRESS_SET_PALETTE gives (#2202).
fn codec_formats(
    cpu: &mut Cpu,
    fourcc: u32,
    input: u32,
    output: u32,
) -> Result<(codec::Format, Option<Layout>), u32> {
    let source = read_format(cpu, input).ok_or(ICERR_BADPARAM)?;
    if !decodes(fourcc, source.compression) || !codec::supported(&source) {
        return Err(ICERR_BADFORMAT);
    }
    if output == 0 {
        return Ok((source, None));
    }
    let (layout, size) = output_layout(cpu, output)?;
    let indexes = layout.0 == msvideo1::Output::Indexes;
    let doubled = indeo_3_doubles(fourcc, layout.0, source.width, source.height) == Some(size);
    if (size == (source.width, source.height) || doubled)
        && (!indexes || output_colours(cpu, output).is_some())
    {
        Ok((source, Some(layout)))
    } else {
        Err(ICERR_BADFORMAT)
    }
}

/// The size of the output that the codec `fourcc` zooms a frame of
/// `width` by `height` into, in ICM_DECOMPRESS: twice the frame's width
/// and height, for Indeo 3 in 8 bits, as ir32_32.dll takes. None for
/// the other codecs and depths, which need the frame's own size there.
/// A Fork in the Tale has its films doubled this way (#1153).
fn indeo_3_doubles(
    fourcc: u32,
    layout: msvideo1::Output,
    width: u32,
    height: u32,
) -> Option<(u32, u32)> {
    ((fourcc == IV31 || fourcc == IV32) && layout == msvideo1::Output::Indexes)
        .then(|| (2 * width, 2 * height))
}

/// The colours of the 8-bit DIB whose BITMAPINFO is at `output`, red,
/// green and blue: biClrUsed of them, or 256 for 0. A picture these
/// codecs decode goes out in 8 bits as the nearest of them
/// (`from_rgb24`), but Indeo 3's, 4's and 5's (`decompress_picture`).
/// None for a DIB whose colours can't be read.
fn output_colours(cpu: &mut Cpu, output: u32) -> Option<Vec<[u8; 3]>> {
    let info = read_info(cpu, output)?;
    let count = match info.clr_used {
        0 => 256,
        n => n.min(256),
    };
    let at = output.wrapping_add(info.size);
    if !allows(cpu, at, 4 * count, false) {
        return None;
    }
    let mut quads = vec![0; 4 * count as usize];
    cpu.bus.guest_read_bytes(at, &mut quads);
    Some(
        quads
            .as_chunks::<4>()
            .0
            .iter()
            .map(|q| [q[2], q[1], q[0]])
            .collect(),
    )
}

/// The formats of a decompression by the codec `fourcc`.
fn formats(
    cpu: &mut Cpu,
    fourcc: u32,
    input: u32,
    output: u32,
) -> Result<(codec::Format, Option<Layout>), u32> {
    if fourcc == MSVC {
        ms_video_1_formats(cpu, input, output)
    } else {
        codec_formats(cpu, fourcc, input, output)
    }
}

/// ICM_DECOMPRESS_QUERY of the open codec `fourcc`: whether it
/// decompresses the format at `input` to the one at `output`, or to one
/// of its choice for 0.
fn decompress_query(cpu: &mut Cpu, fourcc: u32, input: u32, output: u32) -> u32 {
    match formats(cpu, fourcc, input, output) {
        Ok(_) => ICERR_OK,
        Err(e) => e,
    }
}

/// ICLocate(fccType, fccHandler, lpbiIn, lpbiOut, wFlags): a handle to
/// a codec that decompresses `lpbiIn` to `lpbiOut` (to a format of its
/// choice, for no `lpbiOut`), or 0. As in Windows, it asks the codec
/// `fccHandler` first, then the one of `lpbiIn`'s biCompression, then
/// every installed codec in turn, each with ICM_DECOMPRESS_QUERY. The
/// handle is one ICOpen would give, which ICClose closes. Only
/// ICMODE_DECOMPRESS and ICMODE_FASTDECOMPRESS find one, since no codec
/// here compresses or draws. Biosys finds the decoder of its Microsoft
/// Video 1 films so, and Outlaw Racers that of its Cinepak ones, and
/// both stop or show nothing when there is none. `driver::ic_locate`
/// asks the installed codecs too.
pub(crate) fn ic_locate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[kind, handler, input, output, mode] = args else {
        unreachable!()
    };
    if !video(kind) || !matches!(mode, ICMODE_DECOMPRESS | ICMODE_FASTDECOMPRESS) {
        return Some(0);
    }
    let compression = compression_at(cpu, input);
    let found = locate(cpu, handler, input, output, mode)
        .or_else(|| locate(cpu, compression, input, output, mode))
        .or_else(|| locate_any(cpu, input, output, mode));
    Some(found.unwrap_or(0))
}

/// The biCompression of the BITMAPINFOHEADER at `at`, or 0.
pub(super) fn compression_at(cpu: &mut Cpu, at: u32) -> u32 {
    read_info(cpu, at).map_or(0, |i| i.compression)
}

/// A new handle to the built-in codec `fourcc`, when it decompresses
/// `input` to `output` and `mode` asks for that.
pub(super) fn locate(
    cpu: &mut Cpu,
    fourcc: u32,
    input: u32,
    output: u32,
    mode: u32,
) -> Option<u32> {
    if !matches!(mode, ICMODE_DECOMPRESS | ICMODE_FASTDECOMPRESS) {
        return None;
    }
    let (name, _) = installed(fourcc)?;
    let fourcc = codec::upper(u32::from_le_bytes(**name));
    let takes = decompress_query(cpu, fourcc, input, output) == ICERR_OK;
    takes.then(|| open(cpu, fourcc))
}

/// `locate` of the first built-in codec that does.
pub(super) fn locate_any(cpu: &mut Cpu, input: u32, output: u32, mode: u32) -> Option<u32> {
    codec::INSTALLED
        .iter()
        .find_map(|(f, _)| locate(cpu, u32::from_le_bytes(**f), input, output, mode))
}

/// ICSendMessage(hic, msg, dw1, dw2): the codec's answer. Every codec
/// here answers ICM_GETINFO and the decompression messages, those of
/// ICDecompressEx too, Microsoft Video 1 the compression ones
/// (compress.rs), and ICERR_UNSUPPORTED to the others; a handle that
/// isn't open gets ICERR_BADHANDLE.
pub(crate) fn ic_send_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hic, msg, dw1, dw2] = args else {
        unreachable!()
    };
    let Some(fourcc) = open_codec(cpu, hic) else {
        return Some(ICERR_BADHANDLE);
    };
    if msg == ICM_GETINFO {
        return Some(get_info(cpu, fourcc, dw1, dw2, false));
    }
    if fourcc == MSVC
        && let Some(answer) = super::compress::message(cpu, msg, dw1, dw2)
    {
        return Some(answer);
    }
    Some(match msg {
        ICM_DECOMPRESS_QUERY | ICM_DECOMPRESS_BEGIN => decompress_query(cpu, fourcc, dw1, dw2),
        ICM_DECOMPRESS_GET_FORMAT => decompress_get_format(cpu, fourcc, dw1, dw2),
        ICM_DECOMPRESS => {
            // An ICDECOMPRESS: dwFlags, lpbiInput, lpInput, lpbiOutput,
            // lpOutput and ckid.
            if dw2 < 20 || !allows(cpu, dw1, 20, false) {
                return Some(ICERR_BADPARAM);
            }
            let field = |cpu: &mut Cpu, n: u32| cpu.bus.guest_read_32(dw1 + 4 * n);
            let (flags, input, data) = (field(cpu, 0), field(cpu, 1), field(cpu, 2));
            let (output, bits) = (field(cpu, 3), field(cpu, 4));
            let frame = Frame { flags, data };
            decompress_with(cpu, hic, fourcc, input, frame, output, bits)
        }
        // Microsoft Video 1 keeps nothing between frames: each is drawn
        // onto the output, which holds the frame before. The other
        // codecs' decoders stay with the handle until it is closed.
        ICM_DECOMPRESS_END | ICM_DECOMPRESSEX_END => ICERR_OK,
        ICM_DECOMPRESSEX_QUERY | ICM_DECOMPRESSEX_BEGIN => {
            decompress_ex_query(cpu, fourcc, dw1, dw2)
        }
        ICM_DECOMPRESSEX => decompress_ex(cpu, hic, fourcc, dw1, dw2),
        ICM_DECOMPRESS_GET_PALETTE => decompress_get_palette(cpu, fourcc, dw1, dw2),
        ICM_DECOMPRESS_SET_PALETTE => decompress_set_palette(cpu, hic, fourcc, dw1),
        ICM_SETSTATE => set_state(cpu, hic, fourcc, dw1, dw2),
        _ => ICERR_UNSUPPORTED,
    })
}

/// ICM_SETSTATE, which ICSetState sends with a codec's own structure and
/// its size.
const ICM_SETSTATE: u32 = 0x5001;
/// ICERR_BADFLAGS.
const ICERR_BADFLAGS: u32 = -5i32 as u32;

/// ICM_SETSTATE(pv, cb) of the codec `fourcc` open as `hic`. Only two
/// of Indeo 4's structures are known, from what Civilization II:
/// Multiplayer Gold Edition sends before its heralds' movies and what
/// Intel's ir41_32.dll (4.11.15.86) answers. Each starts with its size,
/// `IV41`, 00010002h, a kind and 2.
///
/// - 2Ch bytes of kind 4: its sixth dword is flags. With 80000004h the
///   codec leaves the transparent pixels of the frames it decodes as the
///   output had them, in 8, 16 and 24 bits, and answers ICERR_OK. With
///   0 it answers ICERR_BADFLAGS. Other flags haven't been tried: here
///   one with bit 31 set and bit 2 clear makes the codec draw the
///   transparent pixels again, in the plane's colour (`Codec::picture`),
///   and one without bit 31 is refused as 0 is.
/// - 70h bytes of kind 2, with flags 80000008h: ICERR_OK. What it
///   changes isn't known: the frames tried came out the same after it.
///
/// Any other structure, and another codec, gets ICERR_UNSUPPORTED, as
/// every ICM_SETSTATE did before these were known.
fn set_state(cpu: &mut Cpu, hic: u32, fourcc: u32, at: u32, size: u32) -> u32 {
    if fourcc != IV41 || !matches!(size, 0x2C | 0x70) || !allows(cpu, at, size, false) {
        return ICERR_UNSUPPORTED;
    }
    let field = |cpu: &mut Cpu, n: u32| cpu.bus.guest_read_32(at + 4 * n);
    let head = [0, 1, 2, 3, 4].map(|n| field(cpu, n));
    if head != [size, IV41, 0x0001_0002, if size == 0x2C { 4 } else { 2 }, 2] {
        return ICERR_UNSUPPORTED;
    }
    if size == 0x70 {
        return ICERR_OK;
    }
    let flags = field(cpu, 5);
    if flags & 0x8000_0000 == 0 {
        return ICERR_BADFLAGS;
    }
    let vfw = &mut crate::win32::process(cpu).vfw;
    set_keeps_transparent(vfw, hic as usize - 1, flags & 4 != 0);
    ICERR_OK
}

/// ICDecompress(hic, dwFlags, lpbiFormat, lpData, lpbi, lpBits), which
/// sends the codec ICM_DECOMPRESS: ICERR_OK, or an error.
pub(crate) fn ic_decompress(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hic, flags, input, data, output, bits] = args else {
        unreachable!()
    };
    let frame = Frame { flags, data };
    Some(match open_codec(cpu, hic) {
        Some(fourcc) => decompress_with(cpu, hic, fourcc, input, frame, output, bits),
        None => ICERR_BADHANDLE,
    })
}

/// ICDECOMPRESS's dwFlags ICDECOMPRESS_NULLFRAME: the frame has no data,
/// and the picture stays as it is: an AVI's empty chunk, for one, whose
/// `lpInput` may still hold the frame before.
const ICDECOMPRESS_NULLFRAME: u32 = 0x1000_0000;

/// ICDECOMPRESS_PREROLL: the program wants the frame decoded and not
/// drawn.
const ICDECOMPRESS_PREROLL: u32 = 0x2000_0000;

/// A frame to decompress: ICDECOMPRESS's dwFlags and lpInput.
#[derive(Clone, Copy)]
struct Frame {
    flags: u32,
    data: u32,
}

impl Frame {
    /// Whether the frame has no data to decode (ICDECOMPRESS_NULLFRAME).
    fn null(self) -> bool {
        self.flags & ICDECOMPRESS_NULLFRAME != 0
    }
}

/// ICM_DECOMPRESS of the codec `fourcc` open as `hic`.
fn decompress_with(
    cpu: &mut Cpu,
    hic: u32,
    fourcc: u32,
    input: u32,
    frame: Frame,
    output: u32,
    bits: u32,
) -> u32 {
    if fourcc == MSVC {
        decompress(cpu, input, frame, output, bits)
    } else {
        decompress_picture(cpu, hic, fourcc, input, frame, output, bits, None)
    }
}

/// ICM_DECOMPRESSEX_BEGIN, _QUERY, ICM_DECOMPRESSEX itself and _END,
/// whose first parameter is an ICDECOMPRESSEX: dwFlags, lpbiSrc, lpSrc,
/// lpbiDst and lpDst, then the destination's rectangle and the
/// source's, each a left, top, width and height.
const ICM_DECOMPRESSEX_BEGIN: u32 = 0x403C;
const ICM_DECOMPRESSEX_QUERY: u32 = 0x403D;
const ICM_DECOMPRESSEX: u32 = 0x403E;
const ICM_DECOMPRESSEX_END: u32 = 0x403F;
const ICDECOMPRESSEX: u32 = 52;

/// An ICDECOMPRESSEX's fields.
struct DecompressEx {
    frame: Frame,
    input: u32,
    output: u32,
    bits: u32,
    dest: [i32; 4],
    source: [i32; 4],
}

/// The ICDECOMPRESSEX at `at`, of `size` bytes: None if it is shorter
/// than one or can't be read.
fn read_ex(cpu: &mut Cpu, at: u32, size: u32) -> Option<DecompressEx> {
    if size < ICDECOMPRESSEX || !allows(cpu, at, ICDECOMPRESSEX, false) {
        return None;
    }
    let mut field = |n: u32| cpu.bus.guest_read_32(at + 4 * n);
    let frame = Frame {
        flags: field(0),
        data: field(2),
    };
    let (input, output, bits) = (field(1), field(3), field(4));
    let dest = [5, 6, 7, 8].map(|n| field(n) as i32);
    let source = [9, 10, 11, 12].map(|n| field(n) as i32);
    Some(DecompressEx {
        frame,
        input,
        output,
        bits,
        dest,
        source,
    })
}

/// Where an ICDECOMPRESSEX puts the frame in the output: the
/// destination rectangle's left, the row of the frame's top counted
/// from the output's top (`frame_top`), and 2 for a frame zoomed by
/// two, else 1.
#[derive(Clone, Copy)]
struct Place {
    left: u32,
    top: u32,
    zoom: u32,
}

/// Where the ICDECOMPRESSEX `ex` puts the frame in the output. The
/// source rectangle is the whole frame, and the destination one is of
/// the frame's size or twice it, inside the output: Indeo's drivers
/// zoom by two, which Leadfoot asks of Indeo 5 for its 320 by 240
/// films on a 640 by 480 surface, and the other codecs here take it
/// too, each pixel twice in each direction. Microsoft Video 1
/// draws onto the frame before, so its output is the frame's size.
/// Anything else is ICERR_BADFORMAT; a query without an output asks
/// about the stream alone.
fn ex_place(cpu: &mut Cpu, fourcc: u32, ex: &DecompressEx) -> Result<Place, u32> {
    let (source, _) = formats(cpu, fourcc, ex.input, 0)?;
    let (width, height) = (source.width as i32, source.height as i32);
    if ex.source != [0, 0, width, height] {
        return Err(ICERR_BADFORMAT);
    }
    let whole = Place {
        left: 0,
        top: 0,
        zoom: 1,
    };
    if ex.output == 0 {
        return Ok(whole);
    }
    if fourcc == MSVC {
        formats(cpu, fourcc, ex.input, ex.output)?;
        return match ex.dest {
            [0, 0, w, h] if (w, h) == (width, height) => Ok(whole),
            _ => Err(ICERR_BADFORMAT),
        };
    }
    let ((layout, _), (out_width, out_height)) = output_layout(cpu, ex.output)?;
    let [left, top, w, h] = ex.dest;
    let zoom = match (w, h) {
        _ if (w, h) == (width, height) => 1,
        _ if (i64::from(w), i64::from(h)) == (2 * i64::from(width), 2 * i64::from(height)) => 2,
        _ => return Err(ICERR_BADFORMAT),
    };
    let fits =
        |at: i32, size: i32, out: u32| at >= 0 && i64::from(at) + i64::from(size) <= i64::from(out);
    let no_colours =
        layout == msvideo1::Output::Indexes && output_colours(cpu, ex.output).is_none();
    if !fits(left, w, out_width) || !fits(top, h, out_height) || no_colours {
        return Err(ICERR_BADFORMAT);
    }
    Ok(Place {
        left: left as u32,
        top: frame_top(fourcc, top as u32, h as u32, out_height),
        zoom,
    })
}

/// The row, counted from the output's top, where an ICDECOMPRESSEX whose
/// destination rectangle has `y` for its top and is `height` rows high puts
/// the frame's top row, in an output `out_height` rows high. ir50_32.dll
/// counts `y` from the DIB's bottom, as the rows below the frame, in
/// bottom-up and top-down DIBs of 8 and 24 bits, in a bottom-up one of 16,
/// and at twice the frame's size (fixtures/probe-indeo5-8-bit). The other
/// codecs here count it from the top, which no probe has checked (#2221).
/// `ex_place` has checked that the rectangle fits.
fn frame_top(fourcc: u32, y: u32, height: u32, out_height: u32) -> u32 {
    if fourcc == IV50 {
        out_height - y - height
    } else {
        y
    }
}

/// ICM_DECOMPRESSEX_QUERY and _BEGIN: whether the codec `fourcc`
/// decompresses as the ICDECOMPRESSEX at `at` asks.
fn decompress_ex_query(cpu: &mut Cpu, fourcc: u32, at: u32, size: u32) -> u32 {
    let Some(ex) = read_ex(cpu, at, size) else {
        return ICERR_BADPARAM;
    };
    match ex_place(cpu, fourcc, &ex) {
        Ok(_) => ICERR_OK,
        Err(e) => {
            let out =
                read_info(cpu, ex.output).map(|i| (i.width, i.height, i.bit_count, i.compression));
            cpu.bus.log_string(&format!(
                "[W32] ICDecompressEx: refused, destination {:?} of {:?}, source {:?}",
                ex.dest, out, ex.source
            ));
            e
        }
    }
}

/// ICM_DECOMPRESSEX: the frame of the ICDECOMPRESSEX at `at` into its
/// place in the output.
fn decompress_ex(cpu: &mut Cpu, hic: u32, fourcc: u32, at: u32, size: u32) -> u32 {
    let Some(ex) = read_ex(cpu, at, size) else {
        return ICERR_BADPARAM;
    };
    if ex.output == 0 {
        return ICERR_BADPARAM;
    }
    let place = match ex_place(cpu, fourcc, &ex) {
        Ok(place) => place,
        Err(e) => return e,
    };
    let (input, frame, output, bits) = (ex.input, ex.frame, ex.output, ex.bits);
    if fourcc == MSVC {
        decompress(cpu, input, frame, output, bits)
    } else {
        decompress_picture(cpu, hic, fourcc, input, frame, output, bits, Some(place))
    }
}

/// ICM_DECOMPRESS_GET_FORMAT: with no `output`, the bytes of the
/// format the codec decompresses `input` to; else that format written
/// at `output`: the stream's size, uncompressed, in the stream's bits
/// with an 8-bit stream's 256 colours for Microsoft Video 1, and in 24
/// bits for the other codecs, whose pictures codec.rs gives so. Indeo
/// 3's ir32_32.dll asks for the input's biSize and room for 256 colours,
/// though it writes a 24-bit header: Windows 98 SE's adds 400h to the
/// input's biSize. A Fork in the Tale allocates that, writes a colour
/// table after the header it gets, and changes it to 8 bits (#1153).
fn decompress_get_format(cpu: &mut Cpu, fourcc: u32, input: u32, output: u32) -> u32 {
    let source = match formats(cpu, fourcc, input, 0) {
        Ok((source, _)) => source,
        Err(e) => return e,
    };
    let bits = if fourcc == MSVC { source.bits } else { 24 };
    let colours: u32 = if bits == 8 { 256 } else { 0 };
    let size = HEADER + 4 * colours;
    if output == 0 {
        return match read_info(cpu, input) {
            Some(info) if matches!(fourcc, IV31 | IV32) => info.size.wrapping_add(4 * 256),
            _ => size,
        };
    }
    if !allows(cpu, output, size, true) {
        return ICERR_BADPARAM;
    }
    let image = codec::dib_size(bits, source.width, source.height).unwrap_or(0);
    let mut out = vec![0u8; size as usize];
    out[0..4].copy_from_slice(&HEADER.to_le_bytes());
    out[4..8].copy_from_slice(&source.width.to_le_bytes());
    out[8..12].copy_from_slice(&source.height.to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&bits.to_le_bytes());
    out[20..24].copy_from_slice(&image.to_le_bytes());
    out[32..36].copy_from_slice(&colours.to_le_bytes());
    let palette = out[HEADER as usize..].as_chunks_mut::<4>().0;
    for (q, c) in palette.iter_mut().zip(&source.palette) {
        q[..3].copy_from_slice(c);
    }
    cpu.bus.guest_write_bytes(output, &out);
    ICERR_OK
}

/// ICM_DECOMPRESS_GET_PALETTE: the palette the codec `fourcc` decodes the
/// format at `input` to in 8 bits, written after the BITMAPINFOHEADER at
/// `output` with biClrUsed 256 in it. Indeo 4 has one (`indeo4::palette`):
/// the static colours, its own 234 and two blacks, and these 236 have
/// PC_NOCOLLAPSE in rgbReserved, as IR41.DLL writes them (Windows 98 SE's
/// ir41_32.ax 4.31 writes the same colours, the two blacks without the
/// flag). Both write it whatever biBitCount the output has, as here.
/// Civilization II asks for it before its intro and gives it back with
/// ICM_DECOMPRESS_SET_PALETTE. Indeo 3 has one too (`indeo3`): the static
/// colours and its own 236 with PC_NOCOLLAPSE, which ir32_32.dll writes
/// only for an output of 8 bits, with biClrImportant 0, and answers
/// ICERR_BADFORMAT for another. A Fork in the Tale asks for it for its
/// films (#1153). Indeo 5 has one (`indeo5`): the static colours and its
/// own 236, the first 224 of them with PC_NOCOLLAPSE, which ir50_32.dll
/// writes with biClrImportant 0 for an output of 8, 16, 24 or 32 bits
/// (fixtures/probe-indeo5-8-bit). Civilization II: Test of Time asks for it
/// before its films (#3942). The other codecs answer ICERR_UNSUPPORTED:
/// Cinepak's driver has a palette too, which DrawDib draws in
/// (`cinepak::palette_8`), but not here (#2202).
fn decompress_get_palette(cpu: &mut Cpu, fourcc: u32, input: u32, output: u32) -> u32 {
    let indeo_3 = fourcc == IV31 || fourcc == IV32;
    let indeo_5 = fourcc == IV50;
    if fourcc != IV41 && !indeo_3 && !indeo_5 {
        return ICERR_UNSUPPORTED;
    }
    if let Err(e) = formats(cpu, fourcc, input, 0) {
        // ir50_32.dll answers ICERR_OK to an input that isn't Indeo 5,
        // and leaves the output's header as it was
        // (fixtures/probe-indeo5-8-bit).
        return if indeo_5 && e == ICERR_BADFORMAT {
            ICERR_OK
        } else {
            e
        };
    }
    let Some(info) = read_info(cpu, output) else {
        return ICERR_BADPARAM;
    };
    if indeo_3 && info.bit_count != 8 {
        return ICERR_BADFORMAT;
    }
    let at = output.wrapping_add(info.size);
    if !allows(cpu, output, HEADER, true) || !allows(cpu, at, 4 * 256, true) {
        return ICERR_BADPARAM;
    }
    let statics = crate::win32::gdi32::static_colors();
    let (palette, flagged) = if indeo_3 {
        (super::indeo3::palette_8(statics), 10..246)
    } else if indeo_5 {
        let first = super::indeo5::FIRST;
        (
            super::indeo5::palette_8(statics),
            first..first + super::indeo5::WRITTEN,
        )
    } else {
        (super::indeo4::palette::palette_8(statics), 10..246)
    };
    let mut quads = [0u8; 4 * 256];
    for (i, (q, c)) in quads.as_chunks_mut::<4>().0.iter_mut().zip(palette).enumerate() {
        let [r, g, b, _] = c.to_le_bytes();
        let flags = if flagged.contains(&i) {
            PC_NOCOLLAPSE
        } else {
            0
        };
        *q = [b, g, r, flags];
    }
    cpu.bus.guest_write_32(output + 32, 256);
    if indeo_3 || indeo_5 {
        cpu.bus.guest_write_32(output + 36, 0);
    }
    cpu.bus.guest_write_bytes(at, &quads);
    ICERR_OK
}

/// A COLORREF's red, green and blue.
fn colorref_rgb(c: u32) -> [u8; 3] {
    let [r, g, b, _] = c.to_le_bytes();
    [r, g, b]
}

/// PALETTEENTRY's PC_NOCOLLAPSE.
const PC_NOCOLLAPSE: u8 = 4;

/// ICM_DECOMPRESS_SET_PALETTE: the palette the codec `fourcc` open as `hic`
/// is to decode to in 8 bits, the colours of the BITMAPINFO at `palette`,
/// or its own for 0. Indeo 4, Indeo 3 and Indeo 5 take one. Its own palette
/// given back, as Civilization II does to Indeo 4 and Test of Time to Indeo
/// 5, changes nothing: IR41.DLL and ir50_32.dll write the same indexes.
/// ir50_32.dll goes by the 224 colours it writes: a palette that differs
/// from its own only at 234 to 245 changes nothing either, and one that
/// differs at one of the 224 is another (fixtures/probe-indeo5-8-bit). So it
/// is for transparent pixels, which can take the static colours too
/// (fixtures/probe-indeo5-transparent).
/// Another is kept (`State::palettes`). Indeo 4's frames are dithered to it
/// by a model of what ir41_32.dll does (`indeo4::palette::Dither`); Indeo
/// 3's and Indeo 5's go out here as the nearest of its colours, where
/// ir32_32.dll and ir50_32.dll write indexes of them by rules not worked
/// out (fixtures/probe-indeo3-8-bit, fixtures/probe-indeo5-8-bit).
/// Microsoft Video 1's 8-bit frames are indexes that go out as they are,
/// whatever the palette.
fn decompress_set_palette(cpu: &mut Cpu, hic: u32, fourcc: u32, palette: u32) -> u32 {
    let (own, first): (&[u32], usize) = match fourcc {
        IV41 => (&super::indeo4::palette::COLOURS, super::indeo4::palette::FIRST),
        IV31 | IV32 => (&super::indeo3::COLOURS, super::indeo3::FIRST),
        IV50 => (
            &super::indeo5::COLOURS[..super::indeo5::WRITTEN],
            super::indeo5::FIRST,
        ),
        _ => return ICERR_UNSUPPORTED,
    };
    let given = if palette == 0 {
        None
    } else {
        let Some(colours) = output_colours(cpu, palette) else {
            return ICERR_BADPARAM;
        };
        let colours: Vec<u32> = colours
            .iter()
            .map(|&[r, g, b]| u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16)
            .collect();
        let is_own = colours.get(first..first + own.len()) == Some(own);
        (!is_own).then_some(colours)
    };
    let vfw = &mut crate::win32::process(cpu).vfw;
    set_given_palette(vfw, hic as usize - 1, given);
    ICERR_OK
}

/// Decodes the Microsoft Video 1 frame `data`, of the format at `input`,
/// onto the DIB `bits` of the format at `output`. Like msvidc32.dll it
/// draws in place: the blocks a frame skips keep what the DIB had, which
/// is the frame before when the program decodes every frame to one
/// buffer. A frame cut short draws the blocks before its end and is
/// logged. A null frame draws nothing.
fn decompress(cpu: &mut Cpu, input: u32, frame: Frame, output: u32, bits: u32) -> u32 {
    let (source, (layout, top_down)) = match ms_video_1_formats(cpu, input, output) {
        Ok((source, Some(layout))) => (source, layout),
        Ok((_, None)) => return ICERR_BADPARAM,
        Err(e) => return e,
    };
    let depth = msvideo1::Depth::of(source.bits).expect("a depth the query took");
    let (width, height) = (source.width, source.height);
    let Some(size) = codec::dib_size(layout.bits(), width, height) else {
        return ICERR_BADFORMAT;
    };
    if bits == 0 || !allows(cpu, bits, size, true) {
        return ICERR_BADPARAM;
    }
    // The DIB holds the picture before, which a null frame keeps.
    if frame.null() {
        return ICERR_OK;
    }
    let data = frame.data;
    // The frame's size is the input's biSizeImage, as for DrawDibDraw's
    // frames, and is at most a code and eight 16-bit colours a block. A
    // biSizeImage of 0 says nothing: the frame ends where its last block
    // does.
    let most = (width / 4) * (height / 4) * 18;
    let most = match read_info(cpu, input).map_or(0, |i| i.size_image) {
        0 => most,
        size => size.min(most),
    };
    let mut frame = vec![0; readable(cpu, data, most) as usize];
    cpu.bus.guest_read_bytes(data, &mut frame);
    let mut pixels = vec![0; size as usize];
    cpu.bus.guest_read_bytes(bits, &mut pixels);
    let mut target = msvideo1::Target {
        pixels: &mut pixels,
        width,
        height,
        output: layout,
        top_down,
    };
    if let Err(e) = target.decode(&frame, depth, &source.palette) {
        cpu.bus.log_string(&format!("[W32] ICDecompress: {e}"));
    }
    cpu.bus.guest_write_bytes(bits, &pixels);
    ICERR_OK
}

/// Decodes the frame `data`, of the format at `input`, with the decoder
/// of the handle `hic` of the codec `fourcc`, and writes its picture to
/// the DIB `bits` of the format at `output`. The decoder keeps the
/// picture between frames, as the codecs' drivers do, so a frame that
/// changes part of it gives the whole picture. A frame the decoder
/// refuses is logged, and the DIB gets the picture as it stands, as it
/// does for a null frame. But Indeo 4's driver answers with a code then
/// and leaves the DIB alone, and decodes what a null frame points at. With no picture yet (after a restore,
/// before a key frame) the DIB is left as it is. With `at`, the output may
/// be larger than the frame, which goes to that place of it, zoomed or not
/// (ICM_DECOMPRESSEX, which `ex_place` checked); the rest of the DIB keeps
/// what it has.
#[allow(clippy::too_many_arguments)]
fn decompress_picture(
    cpu: &mut Cpu,
    hic: u32,
    fourcc: u32,
    input: u32,
    frame: Frame,
    output: u32,
    bits: u32,
    at: Option<Place>,
) -> u32 {
    let formats = match at {
        None => codec_formats(cpu, fourcc, input, output).and_then(|(source, layout)| {
            let size = output_layout(cpu, output)?.1;
            Ok((source, layout.map(|l| (l, size))))
        }),
        Some(_) => codec_formats(cpu, fourcc, input, 0)
            .and_then(|(source, _)| Ok((source, Some(output_layout(cpu, output)?)))),
    };
    let (source, ((layout, top_down), out_size)) = match formats {
        Ok((source, Some(layout))) => (source, layout),
        Ok((_, None)) => return ICERR_BADPARAM,
        Err(e) => return e,
    };
    let (width, height) = (source.width, source.height);
    let Some(size) = codec::dib_size(layout.bits(), out_size.0, out_size.1) else {
        return ICERR_BADFORMAT;
    };
    if bits == 0 || !allows(cpu, bits, size, true) {
        return ICERR_BADPARAM;
    }
    // As for DrawDibDraw's frames: a frame's own header has its size,
    // and biSizeImage (or a 24-bit picture's size when that is 0) is
    // only the most it can be, but for a codec that reads to its own
    // header's length (below). A null frame has none.
    // Indeo 4's driver decodes what is at lpInput to the end that the
    // frame itself has, with ICDECOMPRESS_NULLFRAME and a biSizeImage of 0
    // too (fixtures/probe-indeo4-frame-order).
    let most = match read_info(cpu, input).map_or(0, |i| i.size_image) {
        _ if frame.null() && fourcc != IV41 => 0,
        0 => codec::dib_size(24, width, height).unwrap_or(0),
        size => size,
    };
    let Frame { flags, data } = frame;
    let mut frame = vec![0; readable(cpu, data, most) as usize];
    cpu.bus.guest_read_bytes(data, &mut frame);
    let slot = hic as usize - 1;
    let decoders = &mut crate::win32::process(cpu).vfw.decoders;
    if decoders.len() <= slot {
        decoders.resize_with(slot + 1, Codec::default);
    }
    let decoder = &mut decoders[slot];
    if decoder.is_empty() {
        *decoder = Codec::new(&source);
    }
    // A codec that reads its frame to the length in the frame's own
    // header reads past a biSizeImage that is smaller. Star Trek:
    // Generations passes one biSizeImage for all of a film's frames,
    // smaller than its key frames (#3771).
    let own = decoder.own_length(&frame);
    read_to_own_length(cpu, own, data, &mut frame);
    let decoder = &mut crate::win32::process(cpu).vfw.decoders[slot];
    decoder.expect(width, height);
    let decoded = if frame.is_empty() && fourcc != IV41 {
        Ok(())
    } else {
        decoder.decode(&frame)
    };
    if let Err(e) = decoded {
        cpu.bus.log_string(&format!("[W32] ICDecompress: {e}"));
    }
    // Indeo 4's driver leaves the DIB alone for a frame that gives no
    // picture, and for one the program only wants decoded.
    let decoder = &crate::win32::process(cpu).vfw.decoders[slot];
    let answer = decoder.indeo_4_answer().map(|answer| match answer {
        0 if flags & ICDECOMPRESS_PREROLL != 0 => ICERR_DONTDRAW,
        answer => answer as u32,
    });
    if let Some(answer) = answer
        && answer != ICERR_OK
    {
        return answer;
    }
    // Indeo 4's driver writes indexes of its own palette in 8 bits,
    // whatever the DIB's colours, or dithers to the one the program gave
    // it (`decompress_get_palette`, `decompress_set_palette`). Indeo 3's
    // writes its own palette's by its own dither (`indeo3::indexes`), and
    // so does Indeo 5's (`indeo5::indexes`). For a palette the program gave
    // them, they go out here as the nearest of its colours (below).
    let indexes = layout == msvideo1::Output::Indexes;
    let indeo_3 = matches!(fourcc, IV31 | IV32);
    let indeo_5 = fourcc == IV50;
    let given = crate::win32::process(cpu).vfw.palettes.get(slot).cloned().flatten();
    let indeo_4_indexes = indexes && fourcc == IV41;
    let indeo_3_indexes = indexes && indeo_3 && given.is_none();
    let indeo_5_indexes = indexes && indeo_5 && given.is_none();
    let dither = given
        .as_ref()
        .filter(|_| indeo_4_indexes)
        .map(|given| dither_to(given));
    // Without a place, the output is the frame's size, or twice it
    // (`indeo_3_doubles`).
    let Place { left, top, zoom } = at.unwrap_or(Place {
        left: 0,
        top: 0,
        zoom: if out_size == (width, height) { 1 } else { 2 },
    });
    let smooth = cpu.bus.win32.indeo3_dither == crate::config::Indeo3Dither::Smooth;
    let decoder = &mut crate::win32::process(cpu).vfw.decoders[slot];
    let picture = if indeo_4_indexes {
        decoder.indeo_4_indexes(width, height, zoom, dither.as_deref())
    } else if indeo_3_indexes {
        decoder.indeo_3_indexes(width, height, zoom, smooth)
    } else if indeo_5_indexes {
        decoder.indeo_5_indexes(width, height, zoom)
    } else {
        decoder.picture(width, height)
    };
    let Some(picture) = picture else {
        return ICERR_OK;
    };
    let mut pixels = if indeo_4_indexes || indeo_3_indexes || indeo_5_indexes {
        indexes_dib(&picture, zoom * width, top_down)
    } else {
        let picture = match zoom {
            2 => zoom_by_two(&picture, width, height),
            _ => picture,
        };
        // Indeo 3's ir32_32.dll and Indeo 5's ir50_32.dll write indexes
        // of the palette ICM_DECOMPRESS_SET_PALETTE gave them, whatever
        // colours the output's table holds (fixtures/probe-indeo3-8-bit,
        // fixtures/probe-indeo5-8-bit), by rules not worked out: here the
        // nearest of them stands in. The other codecs take the nearest of
        // the output's colours.
        let colours = match (layout, &given) {
            (msvideo1::Output::Indexes, Some(given)) if indeo_3 || indeo_5 => {
                given.iter().map(|&c| colorref_rgb(c)).collect()
            }
            (msvideo1::Output::Indexes, _) => output_colours(cpu, output).unwrap_or_default(),
            _ => Vec::new(),
        };
        let (w, h) = (zoom * width, zoom * height);
        from_rgb24(&picture, w, h, layout, top_down, &colours)
    };
    // `Codec::picture` gave the colour in 16 bits and more.
    let decoder = &crate::win32::process(cpu).vfw.decoders[slot];
    if indexes && let Some((colour, mask)) = decoder.indeo_5_transparency(width, height) {
        let statics = crate::win32::gdi32::static_colors();
        let index = super::indeo5::transparent_index(given.as_deref(), statics, colour);
        fill_indexes(&mut pixels, index, &mask, (width, zoom), top_down);
    }
    // The pixels the codec leaves as the output has them, when the
    // program asked for that (`set_state`).
    let vfw = &crate::win32::process(cpu).vfw;
    let keep = vfw.keeps_transparent.get(slot).copied().unwrap_or(false);
    let kept = keep
        .then(|| vfw.decoders[slot].transparent(width, height))
        .flatten();
    let kept = kept.map(<[bool]>::to_vec);
    let (picture_width, z) = (width as usize, zoom as usize);
    let (width, height) = (zoom * width, zoom * height);
    if kept.is_none() && (left, top) == (0, 0) && out_size == (width, height) {
        cpu.bus.guest_write_bytes(bits, &pixels);
        return ICERR_OK;
    }
    // The frame's rows into the output's, counted from its top.
    let bytes = u32::from(layout.bits() / 8);
    let from = crate::win32::gdi32::surface::dib_stride(width as i32, layout.bits().into());
    let to = crate::win32::gdi32::surface::dib_stride(out_size.0 as i32, layout.bits().into());
    let row_of = |y: u32, rows: u32| if top_down { y } else { rows - 1 - y };
    for y in 0..height {
        let source = &pixels[row_of(y, height) as usize * from..][..(width * bytes) as usize];
        let row = row_of(top + y, out_size.1);
        let at = bits + row * to as u32 + left * bytes;
        let Some(mask) = &kept else {
            cpu.bus.guest_write_bytes(at, source);
            continue;
        };
        let mask = &mask[y as usize / z * picture_width..][..picture_width];
        let mut line = vec![0; source.len()];
        cpu.bus.guest_read_bytes(at, &mut line);
        let n = bytes as usize;
        for (x, (o, s)) in line
            .chunks_exact_mut(n)
            .zip(source.chunks_exact(n))
            .enumerate()
        {
            if !mask[x / z] {
                o.copy_from_slice(s);
            }
        }
        cpu.bus.guest_write_bytes(at, &line);
    }
    ICERR_OK
}

/// The 8-bit DIB of the rows of indexes `rows` (from the top) of
/// `width`, its rows from the top when `top_down`.
fn indexes_dib(rows: &[u8], width: u32, top_down: bool) -> Vec<u8> {
    let w = width as usize;
    let h = rows.len() / w.max(1);
    let stride = crate::win32::gdi32::surface::dib_stride(width as i32, 8);
    let mut out = vec![0; stride * h];
    for (y, source) in rows.chunks_exact(w.max(1)).enumerate() {
        let row = if top_down { y } else { h - 1 - y };
        out[row * stride..][..w].copy_from_slice(source);
    }
    out
}

/// Give the transparent pixels of a frame `width` wide the index `index` in
/// the 8-bit DIB of the frame at `zoom` times its size, whose rows go from
/// the top when `top_down`. `mask` has a flag for each of the frame's
/// pixels, from the top left row by row.
fn fill_indexes(
    dib: &mut [u8],
    index: u8,
    mask: &[bool],
    (width, zoom): (u32, u32),
    top_down: bool,
) {
    let (w, z) = (width as usize, zoom as usize);
    let stride = crate::win32::gdi32::surface::dib_stride((width * zoom) as i32, 8);
    let rows = dib.len() / stride.max(1);
    for (i, row) in dib.chunks_exact_mut(stride.max(1)).enumerate() {
        let y = if top_down { i } else { rows - 1 - i };
        for (x, pixel) in row[..w * z].iter_mut().enumerate() {
            if mask[y / z * w + x / z] {
                *pixel = index;
            }
        }
    }
}

/// The 24-bit DIB `picture` of `width` by `height` at twice its size,
/// each pixel twice in each direction.
fn zoom_by_two(picture: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let from = crate::win32::gdi32::surface::dib_stride(width as i32, 24);
    let to = crate::win32::gdi32::surface::dib_stride(2 * width as i32, 24);
    let mut out = vec![0; to * 2 * h];
    for y in 0..2 * h {
        let source = picture[y / 2 * from..][..w * 3].as_chunks::<3>().0;
        let dest = out[y * to..][..w * 6].as_chunks_mut::<6>().0;
        for (d, s) in dest.iter_mut().zip(source) {
            d[..3].copy_from_slice(s);
            d[3..].copy_from_slice(s);
        }
    }
    out
}

/// A bottom-up 24-bit DIB of `width` by `height` in `layout`, its rows
/// from the top when `top_down`. In 8 bits each pixel is the index of
/// the nearest of `colours` (red, green and blue), found for its colour
/// at 4 bits a channel.
fn from_rgb24(
    picture: &[u8],
    width: u32,
    height: u32,
    layout: msvideo1::Output,
    top_down: bool,
    colours: &[[u8; 3]],
) -> Vec<u8> {
    use msvideo1::Output;
    let nearest = match layout {
        Output::Indexes => nearest_table(colours),
        _ => std::rc::Rc::from([]),
    };
    let (w, h) = (width as usize, height as usize);
    let from = crate::win32::gdi32::surface::dib_stride(width as i32, 24);
    let to = crate::win32::gdi32::surface::dib_stride(width as i32, u32::from(layout.bits()));
    let bytes = usize::from(layout.bits() / 8);
    let mut out = vec![0; to * h];
    for y in 0..h {
        let row = if top_down { h - 1 - y } else { y };
        let source = picture[y * from..][..w * 3].as_chunks::<3>().0;
        let dest = &mut out[row * to..][..w * bytes];
        for (o, &[b, g, r]) in dest.chunks_exact_mut(bytes).zip(source) {
            match layout {
                Output::Rgb16 { green6 } => {
                    let [r, g, b] = [r, g, b].map(u16::from);
                    let word = if green6 {
                        (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
                    } else {
                        (r >> 3) << 10 | (g >> 3) << 5 | b >> 3
                    };
                    o.copy_from_slice(&word.to_le_bytes());
                }
                Output::Rgb24 | Output::Rgb32 => o[..3].copy_from_slice(&[b, g, r]),
                Output::Indexes => {
                    let [r, g, b] = [r, g, b].map(|c| usize::from(c >> 4));
                    o[0] = nearest[r << 8 | g << 4 | b];
                }
            }
        }
    }
    out
}

thread_local! {
    /// The dither `dither_to` last made, to the colours it has.
    static DITHER: std::cell::RefCell<Option<std::rc::Rc<Dither>>> =
        const { std::cell::RefCell::new(None) };
}

/// The dither of Indeo 4 to `colours`, a palette a program gave it. A
/// film's frames all go to the palette, and its table fills as they
/// reach its cells (`Dither::index`), so the last one made is kept. A
/// save state doesn't keep it: the cells are found again as the frames
/// reach them.
fn dither_to(colours: &[u32]) -> std::rc::Rc<Dither> {
    DITHER.with(|last| {
        let mut last = last.borrow_mut();
        match last.as_ref() {
            Some(dither) if dither.colours() == colours => dither.clone(),
            _ => last.insert(std::rc::Rc::new(Dither::new(colours))).clone(),
        }
    })
}

thread_local! {
    /// The colours `nearest_table` last made a table for, and the table.
    /// A film's frames go to one DIB, whose colours stay from frame to
    /// frame, and a table takes 4096 times as many sums as there are
    /// colours: about a million for 256.
    static NEAREST: std::cell::RefCell<Nearest> =
        std::cell::RefCell::new((Vec::new(), std::rc::Rc::from([0; 4096])));
}

/// Colours, and the table of the nearest of them (`nearest_table`).
type Nearest = (Vec<[u8; 3]>, std::rc::Rc<[u8]>);

/// For each colour of 4 bits a channel (red, green and blue, from the
/// high bits), the index of the nearest of `colours` to the colour each
/// channel's 4 bits stand for: 17 times them, so that black is 0 and
/// white 255 in every channel.
fn nearest_table(colours: &[[u8; 3]]) -> std::rc::Rc<[u8]> {
    NEAREST.with(|last| {
        let mut last = last.borrow_mut();
        if last.0 != colours {
            *last = (colours.to_vec(), make_nearest_table(colours).into());
        }
        last.1.clone()
    })
}

/// `nearest_table`'s table of `colours`, made.
fn make_nearest_table(colours: &[[u8; 3]]) -> Vec<u8> {
    let mut table = vec![0; 4096];
    for (key, slot) in table.iter_mut().enumerate() {
        let channel = |shift: usize| ((key >> shift) & 15) as i32 * 17;
        let (r, g, b) = (channel(8), channel(4), channel(0));
        let distance = |c: &[u8; 3]| {
            let [dr, dg, db] = [c[0] as i32 - r, c[1] as i32 - g, c[2] as i32 - b];
            dr * dr + dg * dg + db * db
        };
        *slot = (0..colours.len())
            .min_by_key(|&i| distance(&colours[i]))
            .unwrap_or(0) as u8;
    }
    table
}

/// DrawDibDraw's flags.
const DDF_UPDATE: u32 = 0x0002;
const DDF_SAME_DRAW: u32 = 0x0008;
const DDF_DONTDRAW: u32 = 0x0010;
const DDF_BUFFER: u32 = 0x0040;
const DDF_BACKGROUNDPAL: u32 = 0x0200;
const DDF_NOTKEYFRAME: u32 = 0x0400;

const BI_RGB: u32 = 0;

/// BITMAPINFOHEADER's size.
const HEADER: u32 = 40;
const PAGE: u32 = 0x1000;
const SRCCOPY: u32 = 0x00CC_0020;
const DIB_RGB_COLORS: u32 = 0;

/// DrawDibProfileDisplay's PD_CAN_DRAW_DIB and PD_CAN_STRETCHDIB.
const PD_CAN_DRAW_DIB: u32 = 0x0001;
const PD_CAN_STRETCHDIB: u32 = 0x0002;

const DRAW_RECTS_SAVED: u16 = 195;
/// The W32 version from which a DrawDib's palettes are saved. Before
/// it, a loaded DrawDib makes them again, and the old ones stay.
const PALETTES_SAVED: u16 = 215;

/// A DrawDib handle's state.
#[derive(Clone, Debug, Default)]
pub struct DrawDib {
    /// What DrawDibBegin set up for: the DC, and the source's compression
    /// and size.
    hdc: u32,
    compression: u32,
    width: u32,
    height: u32,
    /// The 24-bit DIB the picture is decompressed to: its header, then
    /// its rows. 0 for an uncompressed source.
    buffer: u32,
    /// Whether the decoder has a picture `buffer` doesn't have yet.
    dirty: bool,
    /// The last DrawDibDraw's source: its header and bits, which
    /// DDF_UPDATE of an uncompressed DIB draws again. An unbuffered
    /// 8-bit draw on a palette display retains only its header.
    last: (u32, u32),
    codec: Codec,
    /// Whether the compressed source has more than 8 bits a pixel, so
    /// its picture is dithered on a display of 256 colours. Set again
    /// from the format when the decoder is (after a restore).
    deep: bool,
    /// The palette of a Cinepak picture's 8-bit colours, made when it is
    /// first drawn on a display of 256 colours (`draw_cinepak_8`).
    palette: crate::savestate::Since<PALETTES_SAVED, u32>,
    /// The halftone palette a deeper picture is dithered to there, made
    /// when it is first drawn so.
    halftone: crate::savestate::Since<PALETTES_SAVED, u32>,
    /// The last non-DDF_UPDATE draw's resolved `([dxd, dyd], [xs, ys, dxs, dys])`,
    /// replayed by `DDF_UPDATE` (fixtures/probe-drawdib-ysrc).
    last_rects: crate::savestate::Since<DRAW_RECTS_SAVED, Option<([u32; 2], [u32; 4])>>,
}

crate::state_fields!(DrawDib {
    hdc,
    compression,
    width,
    height,
    buffer,
    dirty,
    last,
    last_rects,
    palette,
    halftone
} skip {
    codec,
    deep
});

/// A BITMAPINFOHEADER's fields this needs.
struct Info {
    size: u32,
    width: i32,
    height: i32,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    clr_used: u32,
}

fn read_info(cpu: &mut Cpu, at: u32) -> Option<Info> {
    if at == 0 || !cpu.bus.guest_probe(at, HEADER as usize, false) {
        return None;
    }
    Some(Info {
        size: cpu.bus.guest_read_32(at),
        width: cpu.bus.guest_read_32(at + 4) as i32,
        height: cpu.bus.guest_read_32(at + 8) as i32,
        bit_count: cpu.bus.guest_read_16(at + 14),
        compression: cpu.bus.guest_read_32(at + 16),
        size_image: cpu.bus.guest_read_32(at + 20),
        clr_used: cpu.bus.guest_read_32(at + 32),
    })
}

/// Where a packed DIB's bits are, after its header and colours.
fn packed_bits(cpu: &mut Cpu, at: u32) -> Option<u32> {
    let info = read_info(cpu, at)?;
    let colours: u32 = match (info.clr_used, info.bit_count) {
        (0, bits @ 0..=8) => 1 << bits,
        (used, _) => used,
    };
    Some(
        at.wrapping_add(info.size)
            .wrapping_add(colours.wrapping_mul(4)),
    )
}

fn drawdibs(cpu: &mut Cpu) -> &mut Vec<Option<DrawDib>> {
    &mut crate::win32::process(cpu).vfw.drawdibs
}

/// The slot of the handle `hdd`.
fn slot(cpu: &mut Cpu, hdd: u32) -> Option<usize> {
    let slot = (hdd as usize).checked_sub(1)?;
    drawdibs(cpu).get(slot)?.as_ref()?;
    Some(slot)
}

fn dd(cpu: &mut Cpu, slot: usize) -> &mut DrawDib {
    drawdibs(cpu)[slot].as_mut().expect("an open DrawDib")
}

fn zero(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// A function that does nothing here, for a handle that is open.
fn known(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(slot(cpu, args[0]).is_some() as u32)
}

/// DrawDibProfileDisplay(info): every DIB can be drawn and stretched.
fn profile_display(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(PD_CAN_DRAW_DIB | PD_CAN_STRETCHDIB)
}

/// DrawDibOpen(): a new handle.
pub(crate) fn draw_dib_open(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let list = drawdibs(cpu);
    let slot = super::free_slot(list);
    list[slot] = Some(DrawDib::default());
    Some(slot as u32 + 1)
}

/// DrawDibClose(hdd).
fn draw_dib_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = slot(cpu, args[0]) else {
        return Some(0);
    };
    end(cpu, slot);
    drawdibs(cpu)[slot] = None;
    Some(1)
}

/// DrawDibEnd(hdd): the decompressor and its picture go.
fn draw_dib_end(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = slot(cpu, args[0]) else {
        return Some(0);
    };
    end(cpu, slot);
    Some(1)
}

fn end(cpu: &mut Cpu, slot: usize) {
    drop_palette(cpu, slot);
    let d = dd(cpu, slot);
    let buffer = std::mem::take(&mut d.buffer);
    *d = DrawDib::default();
    if buffer != 0 {
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, buffer));
    }
}

/// DrawDibBegin(hdd, hdc, dxdst, dydst, info, dxsrc, dysrc, flags):
/// sets up for drawing DIBs like `info`.
fn draw_dib_begin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdd, hdc, _, _, info, ..] = args else {
        unreachable!()
    };
    let Some(slot) = slot(cpu, hdd) else {
        return Some(0);
    };
    Some(begin(cpu, slot, hdc, info) as u32)
}

fn begin(cpu: &mut Cpu, slot: usize, hdc: u32, at: u32) -> bool {
    let Some(info) = read_info(cpu, at) else {
        return false;
    };
    let (width, height) = (info.width.unsigned_abs(), info.height.unsigned_abs());
    let d = dd(cpu, slot);
    let same = d.compression == info.compression && d.width == width && d.height == height;
    d.hdc = hdc;
    if same && (d.buffer != 0 || info.compression == BI_RGB) {
        // The same codec and size can be another stream, with colours
        // of its own.
        if d.buffer != 0
            && let Some(format) = read_format(cpu, at)
        {
            let d = dd(cpu, slot);
            d.codec.follow(&format);
            let deep = format.bits > 8;
            if d.deep != deep {
                // A Cinepak stream of the other kind (grey or colour)
                // takes the other palette.
                d.deep = deep;
                drop_palette(cpu, slot);
            }
        }
        return true;
    }
    end(cpu, slot);
    let d = dd(cpu, slot);
    d.hdc = hdc;
    d.compression = info.compression;
    d.width = width;
    d.height = height;
    if info.compression == BI_RGB {
        return true;
    }
    let Some(format) = read_format(cpu, at) else {
        return false;
    };
    if !codec::supported(&format) {
        let fourcc = String::from_utf8_lossy(&info.compression.to_le_bytes()).into_owned();
        cpu.bus
            .log_string(&format!("[W32] DrawDibBegin: no codec for {fourcc:?}"));
        return false;
    }
    let Some(image) = codec::dib_size(24, width, height) else {
        return false;
    };
    let Some(size) = HEADER.checked_add(image) else {
        return false;
    };
    let Some(buffer) =
        crate::win32::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size))
    else {
        return false;
    };
    // A BITMAPINFOHEADER of a bottom-up 24-bit DIB.
    let mut header = [0u8; HEADER as usize];
    header[0..4].copy_from_slice(&HEADER.to_le_bytes());
    header[4..8].copy_from_slice(&width.to_le_bytes());
    header[8..12].copy_from_slice(&height.to_le_bytes());
    header[12..14].copy_from_slice(&1u16.to_le_bytes());
    header[14..16].copy_from_slice(&24u16.to_le_bytes());
    header[20..24].copy_from_slice(&image.to_le_bytes());
    cpu.bus.guest_write_bytes(buffer, &header);
    cpu.bus.guest_fill(buffer + HEADER, image as usize, 0);
    let d = dd(cpu, slot);
    d.buffer = buffer;
    d.codec = Codec::new(&format);
    d.deep = format.bits > 8;
    true
}

/// DrawDibDraw(hdd, hdc, xdst, ydst, dxdst, dydst, info, bits, xsrc,
/// ysrc, dxsrc, dysrc, flags). With no `bits` the DIB is a packed one, as
/// in Wine: what AVIStreamGetFrame gives can be drawn so.
pub(crate) fn draw_dib_draw(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [
        hdd,
        hdc,
        xd,
        yd,
        dxd,
        dyd,
        info,
        bits,
        xs,
        ys,
        dxs,
        dys,
        flags,
    ] = args.try_into().unwrap();
    let Some(slot) = slot(cpu, hdd) else {
        return Some(0);
    };
    let d = dd(cpu, slot);
    // DDF_SAME_DRAW skips setup and keeps cached dimensions, whereas
    // DDF_SAME_HDC alone still re-runs setup for a new DIB size
    // (fixtures/probe-drawdib-ysrc).
    let same = flags & DDF_SAME_DRAW != 0 && d.hdc == hdc;
    let set_up = d.buffer != 0 || (d.compression == BI_RGB && d.width != 0);
    if (!same || !set_up) && flags & DDF_UPDATE == 0 && !begin(cpu, slot, hdc, info) {
        return Some(0);
    }
    let bits = match bits {
        0 if flags & DDF_UPDATE == 0 => packed_bits(cpu, info).unwrap_or(0),
        bits => bits,
    };
    let d = dd(cpu, slot);
    let (width, height) = (d.width, d.height);
    let compressed = d.buffer != 0;
    let (src_info, src_bits, deep, hdr_size) = if compressed {
        if flags & DDF_UPDATE == 0 && bits != 0 {
            // For an Indeo 4 frame without a picture, Windows 98 SE draws
            // nothing. It gives TRUE for one that lacks a reference and
            // FALSE for one that fails or is empty, but draws the picture
            // before for a key frame with data
            // (fixtures/probe-indeo4-frame-order).
            let empty = read_info(cpu, info).is_some_and(|i| i.size_image == 0);
            match decode(cpu, slot, info, bits) {
                Some(1) => return Some(1),
                Some(_) if empty || flags & DDF_NOTKEYFRAME != 0 => return Some(0),
                _ => {}
            }
        }
        let d = dd(cpu, slot);
        if d.dirty && flags & DDF_DONTDRAW == 0 {
            write_picture(cpu, slot);
        }
        let d = dd(cpu, slot);
        (d.buffer, d.buffer + HEADER, d.deep, (width, height))
    } else {
        let updating = flags & DDF_UPDATE != 0;
        let (at, bits) = if updating { d.last } else { (info, bits) };
        let hdr = read_info(cpu, at);
        let indexed = hdr.as_ref().is_some_and(|i| i.bit_count == 8)
            && crate::win32::gdi32::palette::palette_device(cpu);
        if updating && indexed && bits == 0 {
            return Some(0);
        }
        if !updating {
            // The UPDATE call cannot enable buffering retroactively.
            dd(cpu, slot).last = if indexed && flags & DDF_BUFFER == 0 {
                (at, 0)
            } else {
                (at, bits)
            };
        }
        let deep = hdr.as_ref().is_some_and(|i| i.bit_count > 8);
        let hdr_size = hdr.map_or((width, height), |i| {
            (i.width.unsigned_abs(), i.height.unsigned_abs())
        });
        (at, bits, deep, hdr_size)
    };
    let ([dxd, dyd], [xs, ys, dxs, dys]) = if flags & DDF_UPDATE != 0
        && let Some((dst, src)) = *dd(cpu, slot).last_rects
    {
        // On Windows 98 SE, DDF_UPDATE draws at the caller's (xd, yd) with
        // the previous draw's destination/source sizes; uncompressed DIBs
        // also replay the previous (xs, ys), while compressed streams use
        // the DDF_UPDATE call's (xs, ys) (fixtures/probe-drawdib-ysrc).
        let src = if compressed {
            [xs, ys, src[2], src[3]]
        } else {
            src
        };
        (dst, src)
    } else {
        // A source axis of -1, or of any size under 0, uses the current
        // DIB's size on that axis, and a destination axis under 0 the
        // source's: DrawDib doesn't mirror. Windows 98 SE draws a DIB 5
        // wide at -7 or -3 wide 5 wide, and from -5 wide the whole DIB
        // (fixtures/probe-enh-metafile, "DrawDibDraw of 5 by 1 at 20,40"
        // in results-depth-win98se-86box.txt).
        let dxs = if (dxs as i32) < 0 { hdr_size.0 } else { dxs };
        let dys = if (dys as i32) < 0 { hdr_size.1 } else { dys };
        let dxd = if (dxd as i32) < 0 { dxs } else { dxd };
        let dyd = if (dyd as i32) < 0 { dys } else { dyd };
        let rects = ([dxd, dyd], [xs, ys, dxs, dys]);
        if flags & DDF_UPDATE == 0 {
            *dd(cpu, slot).last_rects = Some(rects);
        }
        rects
    };
    if (compressed && flags & DDF_DONTDRAW != 0) || src_bits == 0 {
        return Some(1);
    }
    let src_rect = (xs as i32, ys as i32, dxs as i32, dys as i32);
    let dst_rect = (xd as i32, yd as i32, dxd as i32, dyd as i32);
    let background = flags & DDF_BACKGROUNDPAL != 0;
    // Drawn at another size it counts as the DC's first stretch, after
    // which StretchDIBits at another size leaves error 87
    // (`gdi32::bitmap::stretch_report`; "first DrawDibDraw at another
    // size" in fixtures/probe-enh-metafile/results-depth-win98se-86box.txt),
    // and at its size as `at_its_size_counts` says. A Cinepak picture,
    // drawn here from 8 bits on the 8-bit desktop, counts there only at
    // another size, as a DIB of 8 bits does, and on the others as the
    // DIB of 24 bits it is decoded to: on Windows 98 SE DrawDibDraw of
    // the probe's Cinepak frame returned 0 with error 6 (#4654).
    let stretched = dxd != dxs || dyd != dys;
    if draw_cinepak_8(cpu, slot, hdc, dst_rect, src_rect, background) {
        if stretched {
            crate::win32::gdi32::dc::mark_stretched(cpu, hdc);
        }
        return Some(1);
    }
    // On a display of 256 colours, a picture of more bits is dithered to
    // the halftone palette. DrawDib asks the display, as GetDeviceCaps
    // tells every DC the display's depth.
    let halftone = deep && crate::win32::gdi32::palette::palette_device(cpu);
    // The halftone palette is selected into the DC and realized for the
    // drawing, as the Cinepak picture's is, so the pixels keep its
    // colours: Windows 98 SE's DrawDib leaves the halftone cube's
    // colours (#660000, #009900, ...) in a bitmap of the 8-bit screen's
    // format ("sweep bitmap DrawDibDraw" in
    // fixtures/probe-enh-metafile/results-depth-win98se-86box.txt).
    let old = if halftone {
        use crate::win32::gdi32::palette;
        let mut hpal = *dd(cpu, slot).halftone;
        if crate::win32::gdi32::gdi(cpu).palette(hpal).is_none() {
            hpal = palette::system_palette_of(cpu, &palette::halftone_colors());
            *dd(cpu, slot).halftone = hpal;
        }
        let old = palette::select_palette(cpu, &[hdc, hpal, background as u32]);
        palette::realize_posted(cpu, hdc);
        old.filter(|&o| o != 0)
    } else {
        None
    };
    // DrawDibDraw measures ySrc from the top of the picture, while
    // StretchDIBits measures it from the bottom (fixtures/probe-drawdib-ysrc).
    let y_src = (height as i32)
        .wrapping_sub(ys as i32)
        .wrapping_sub(dys as i32) as u32;
    // DrawDib stretches with code of its own, not in the DC's stretch
    // mode (`draw::Stretch::DrawDib`).
    let drawn = bitmap::stretch_dib_done(
        cpu,
        &[
            hdc,
            xd,
            yd,
            dxd,
            dyd,
            xs,
            y_src,
            dxs,
            dys,
            src_bits,
            src_info,
            DIB_RGB_COLORS,
            SRCCOPY,
        ],
        halftone,
        crate::win32::gdi32::draw::Stretch::DrawDib,
        false,
    );
    if let Some(old) = old {
        crate::win32::gdi32::palette::select_palette(cpu, &[hdc, old, 1]);
    }
    let drawn = drawn?;
    if drawn && (stretched || at_its_size_counts(cpu, hdc, src_info, halftone)) {
        crate::win32::gdi32::dc::mark_stretched(cpu, hdc);
    }
    Some(drawn as u32)
}

/// Whether DrawDibDraw at its size of the DIB `info` into `hdc`, dithered
/// to the halftone palette if `halftone`, counts as the DC's first
/// stretch (`draw_dib_draw` counts one at another size). On Windows 98 SE
/// only a DIB of 24 bits does: on the 8-bit desktop, where it is
/// dithered, into any target, and on the 16-bit desktop into a bottom-up
/// DIB section of 24 bits, not one of 8 or 16 bits, a top-down one or a
/// bitmap; not on a desktop of 24 or 32 bits. DIBs of 8, 16 and 32 bits
/// don't ("first DrawDibDraw at its size into" and "first DrawDibDraw of
/// ... bits at its size into" in
/// fixtures/probe-enh-metafile/results-depth-win98se-86box.txt and
/// results-depth-trio64-win98se-86box.txt).
fn at_its_size_counts(cpu: &mut Cpu, hdc: u32, info: u32, halftone: bool) -> bool {
    use crate::win32::gdi32::{dc, gdi};
    if read_info(cpu, info).is_none_or(|i| i.bit_count != 24) {
        return false;
    }
    if halftone {
        return true;
    }
    if dc::device_depth(cpu) != 16 {
        return false;
    }
    let Some(target) = gdi(cpu).dc(hdc).map(|d| d.attrs.bitmap) else {
        return false;
    };
    gdi(cpu)
        .bitmap(target)
        .is_some_and(|b| b.bpp == 24 && b.dib.as_ref().is_some_and(|d| !d.top_down))
}

/// On a display of 256 colours, draws the picture of a Cinepak source as
/// Windows 98's DrawDib does: decoded by the codec to 8 bits in its
/// palette, at twice the size when the whole picture is drawn at twice
/// its size, and stretched to the destination `dst` (x, y, width,
/// height) from the source rectangle `src` (x and y from the picture's
/// top left). The codec's palette is selected into the DC and
/// realized for the drawing, so the pixels keep their indexes, which on
/// Windows land on the same entries of the system palette. It is
/// realized as a foreground palette unless `background`
/// (DDF_BACKGROUNDPAL), as Wine's DrawDibDraw selects it. False when the
/// picture isn't drawn so.
fn draw_cinepak_8(
    cpu: &mut Cpu,
    slot: usize,
    hdc: u32,
    (xd, yd, dxd, dyd): (i32, i32, i32, i32),
    (xs, ys, dxs, dys): (i32, i32, i32, i32),
    background: bool,
) -> bool {
    use crate::win32::gdi32::{self, dither, draw, palette};
    let d = dd(cpu, slot);
    let cinepak = codec::upper(d.compression) == codec::upper(u32::from_le_bytes(*b"cvid"));
    if d.buffer == 0 || !cinepak || !palette::palette_device(cpu) {
        return false;
    }
    let Some(dc) = gdi32::gdi(cpu).dc(hdc).cloned() else {
        return false;
    };
    let d = dd(cpu, slot);
    let (w, h) = (d.width as i32, d.height as i32);
    let (x0, y0) = dc.to_device(xd, yd);
    let (x1, y1) = dc.to_device(xd + dxd, yd + dyd);
    let (pw, ph) = (x1 - x0, y1 - y0);
    if pw <= 0 || ph <= 0 || dxs <= 0 || dys <= 0 {
        return false;
    }
    let from = (xs, ys, xs + dxs, ys + dys);
    let zoom = if from == (0, 0, w, h) && (pw, ph) == (2 * w, 2 * h) {
        2
    } else {
        1
    };
    let Some(indexes) = d.codec.indexes_8(d.width, d.height, zoom as u32) else {
        return false;
    };
    let grey = !d.deep;
    let mut hpal = *d.palette;
    let colors = super::cinepak::palette_8(gdi32::static_colors(), grey);
    if gdi32::gdi(cpu).palette(hpal).is_none() {
        hpal = palette::system_palette_of(cpu, &colors);
        *dd(cpu, slot).palette = hpal;
    }
    let from = if zoom == 2 { (0, 0, pw, ph) } else { from };
    let surface = dither::stretch_8(&indexes, w * zoom, colors, from, pw, ph);
    let source = draw::Source {
        surface,
        bk_color: 0xFF_FFFF,
        bk_through: None,
        origin: (0, 0),
        drawn: None,
    };
    let old = palette::select_palette(cpu, &[hdc, hpal, background as u32]).filter(|&o| o != 0);
    palette::realize_posted(cpu, hdc);
    draw::blit_from(
        cpu,
        hdc,
        (x0, y0, x1, y1),
        Some((source, (0, 0, pw, ph))),
        SRCCOPY,
    );
    if let Some(old) = old {
        palette::select_palette(cpu, &[hdc, old, 1]);
    }
    true
}

/// Deletes the palette of a DrawDib's Cinepak pictures (`draw_cinepak_8`),
/// which no process owns, when the DrawDib ends or its stream changes
/// kind.
fn drop_palette(cpu: &mut Cpu, slot: usize) {
    let d = dd(cpu, slot);
    let hpals = [
        std::mem::take(&mut *d.palette),
        std::mem::take(&mut *d.halftone),
    ];
    for hpal in hpals {
        if crate::win32::gdi32::gdi(cpu).palette(hpal).is_some() {
            crate::win32::gdi32::delete_object(cpu, &[hpal]);
        }
    }
}

/// How many of the `len` bytes at `at` the program can read, up to the
/// first page it can't.
fn readable(cpu: &Cpu, at: u32, len: u32) -> u32 {
    let mut n = 0;
    while n < len {
        let here = at.wrapping_add(n);
        let run = (PAGE - (here & (PAGE - 1))).min(len - n);
        if !allows(cpu, here, run, false) {
            break;
        }
        n += run;
    }
    n
}

/// Read the rest of the frame at `data`, of which `frame` has the start,
/// to `own`, the length its own header gives (`Codec::own_length`), when
/// that is longer, as far as the memory there can be read. Only the
/// bytes after those `frame` already holds are read.
fn read_to_own_length(cpu: &mut Cpu, own: Option<usize>, data: u32, frame: &mut Vec<u8>) {
    let Some(own) = own.filter(|&n| n > frame.len()) else {
        return;
    };
    let read = frame.len();
    let rest = data.wrapping_add(read as u32);
    let more = readable(cpu, rest, (own - read) as u32) as usize;
    if more > 0 {
        frame.resize(read + more, 0);
        cpu.bus.guest_read_bytes(rest, &mut frame[read..]);
    }
}

/// Decompresses the frame `bits` that the BITMAPINFO at `at` describes,
/// and gives what Indeo 4's driver answers to it when that isn't 0.
fn decode(cpu: &mut Cpu, slot: usize, at: u32, bits: u32) -> Option<i32> {
    let info = read_info(cpu, at)?;
    let d = dd(cpu, slot);
    // A frame's own header has its size, and a codec reads no further.
    // biSizeImage (or an uncompressed picture's size when that is 0) is
    // the most it can be, but for a codec that reads to its own header's
    // length (below): a format's biSizeImage may say more than the
    // buffer of a frame holds, so what follows the buffer in memory may
    // not be there.
    let most = if info.size_image != 0 {
        info.size_image
    } else {
        d.width * d.height * 3
    };
    let mut frame = vec![0; readable(cpu, bits, most) as usize];
    cpu.bus.guest_read_bytes(bits, &mut frame);
    if cpu.bus.guest_faulted() {
        return None;
    }
    // A copy's (after a restore) starts again.
    if dd(cpu, slot).codec.is_empty() {
        let format = read_format(cpu, at).unwrap_or_default();
        let d = dd(cpu, slot);
        d.codec = Codec::new(&format);
        d.deep = format.bits > 8;
    }
    let own = dd(cpu, slot).codec.own_length(&frame);
    read_to_own_length(cpu, own, bits, &mut frame);
    let d = dd(cpu, slot);
    if frame.is_empty() {
        return None;
    }
    match d.codec.decode(&frame) {
        Ok(()) => d.dirty = true,
        Err(e) => cpu.bus.log_string(&format!("[W32] DrawDibDraw: {e}")),
    }
    let answer = dd(cpu, slot).codec.indeo_4_answer();
    answer.filter(|&answer| answer != 0)
}

/// Writes the decoder's picture to the DrawDib's DIB.
fn write_picture(cpu: &mut Cpu, slot: usize) {
    let d = dd(cpu, slot);
    d.dirty = false;
    let (buffer, width, height) = (d.buffer, d.width, d.height);
    let Some(out) = d.codec.picture(width, height) else {
        return;
    };
    cpu.bus.guest_write_bytes(buffer + HEADER, &out);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DrawDib keeps its palettes' handles across a save, so a load
    /// doesn't make new ones and leave the old ones behind.
    #[test]
    fn a_drawdib_keeps_its_palettes_across_a_save() {
        use crate::savestate::{Reader, State, Writer};
        let d = DrawDib {
            palette: crate::savestate::Since(0x123),
            halftone: crate::savestate::Since(0x456),
            ..DrawDib::default()
        };
        let mut w = Writer::new();
        w.section(b"TEST", PALETTES_SAVED, |w| d.save(w));
        let mut r = Reader::new(&w.buf);
        let mut r = r.section_of(b"TEST", &[PALETTES_SAVED]).unwrap();
        let mut back = DrawDib::default();
        back.load(&mut r).unwrap();
        assert!(r.is_empty());
        assert_eq!((*back.palette, *back.halftone), (0x123, 0x456));
    }

    /// ir50_32.dll puts a frame 64 rows high whose destination rectangle
    /// has 1 for its top in a DIB of 68 rows with its bottom row 1 above
    /// the DIB's, its top row 3 below the DIB's, whichever way the DIB's
    /// rows run (fixtures/probe-indeo5-8-bit). The other codecs here put
    /// it 1 below the DIB's top.
    #[test]
    fn indeo_5_counts_the_destination_from_the_bottom() {
        assert_eq!(frame_top(IV50, 1, 64, 68), 3);
        assert_eq!(frame_top(IV41, 1, 64, 68), 1);
        // A frame that fills the DIB is in the same place either way, as
        // Leadfoot's films are.
        assert_eq!(frame_top(IV50, 0, 480, 480), 0);
    }

    /// The bytes of the frame `name` of fixtures/probe-indeo5-transparent.
    fn probe_frame(name: &str) -> Vec<u8> {
        let source = include_str!("../../../fixtures/probe-indeo5-transparent/ir50tr.c");
        let start = format!("static const BYTE {name}[] = {{");
        let (_, rest) = source.split_once(&start).unwrap();
        let bytes = rest.split('}').next().unwrap().split(',');
        bytes.map(|b| b.trim().parse().unwrap()).collect()
    }

    /// Row 17 of the output's memory in the results of
    /// fixtures/probe-indeo5-transparent for the case `case`, after its
    /// first frame and after `inter`: runs of pixels, and their values.
    fn probe_rows(case: &str) -> [Vec<u32>; 2] {
        let results = include_str!(
            "../../../fixtures/probe-indeo5-transparent/results-win98se-86box.txt"
        );
        let start = format!("{case}: open 1");
        let mut lines = results.lines().skip_while(|l| *l != start);
        std::array::from_fn(|_| {
            let row = lines.find_map(|l| l.trim().strip_prefix("row 17: "));
            let runs = row.unwrap().split(' ').map(|run| {
                let (count, value) = run.split_once('x').unwrap();
                let value = u32::from_str_radix(value, 16).unwrap();
                vec![value; count.parse().unwrap()]
            });
            runs.collect::<Vec<_>>().concat()
        })
    }

    /// The transparent pixels of an Indeo 5 frame take the stream's
    /// colour, or black without one, as ir50_32.dll writes them: the
    /// colour itself in 24 and 16 bits, and in 8 bits the index nearest to
    /// it. A frame that changes only the mask gives pixels their picture
    /// back.
    #[test]
    fn transparent_indeo_5_pixels_are_windows() {
        const CUBE: &str = "8 bits, the cube's palette";
        // The case in the probe, its depth, whether its output is
        // top-down, its zoom, and how far from the left it puts the frame.
        let cases = [
            ("24 bits", 24, false, 1, 0),
            ("24 bits top-down", 24, true, 1, 0),
            ("24 bits at (1, 1)", 24, false, 1, 1),
            ("24 bits twice the size", 24, false, 2, 0),
            ("16 bits", 16, false, 1, 0),
            ("16 bits top-down", 16, true, 1, 0),
            ("16 bits at (1, 1)", 16, false, 1, 1),
            ("16 bits twice the size", 16, false, 2, 0),
            ("8 bits", 8, false, 1, 0),
            ("8 bits top-down", 8, true, 1, 0),
            ("8 bits at (1, 1)", 8, false, 1, 1),
            ("8 bits twice the size", 8, false, 2, 0),
            (CUBE, 8, false, 1, 0),
        ];
        let cases = cases.map(|case| [("colour", case), ("no_colour", case)]);
        let mut cpu = crate::win32::test_machine::spinning("indeo-5-transparent");
        let cpu = &mut *cpu;
        let memory = crate::win32::kernel32::alloc_pages(cpu, 0x2_0000).unwrap();
        let [input, output, frame, palette, bits] =
            [0, 0x1000, 0x2000, 0x3000, 0x4000].map(|at| memory + at);
        for (first, (case, depth, top_down, zoom, left)) in cases.into_iter().flatten() {
            let side: u32 = 64 * zoom + 4 * left;
            let height = if top_down { side.wrapping_neg() } else { side };
            let hic = open(cpu, IV50);
            if case == CUBE {
                give_probe_cube(cpu, hic, palette);
            }
            let windows = probe_rows(&format!("{first}, {case}"));
            for (name, windows) in [first, "inter"].into_iter().zip(windows) {
                let data = probe_frame(name);
                bitmap_info(cpu, input, 64, 24, IV50, data.len() as u32);
                bitmap_info(cpu, output, side, depth, 0, 0);
                cpu.bus.guest_write_32(output + 8, height);
                cpu.bus.guest_write_bytes(frame, &data);
                let given = Frame {
                    flags: 0,
                    data: frame,
                };
                // The rectangle's top at 1 is a row above the bottom.
                let at = Some(Place {
                    left,
                    top: 3 * left,
                    zoom,
                });
                cpu.bus.guest_write_bytes(bits, &vec![0xEE; (side * side * 3) as usize]);
                let r = decompress_picture(cpu, hic, IV50, input, given, output, bits, at);
                assert_eq!(r, ICERR_OK);
                let row_17 = bits + 17 * (side * depth / 8).next_multiple_of(4);
                let ours = read_pixels(cpu, row_17, side as usize, depth);
                let (z, left) = (zoom as usize, left as usize);
                let transparent = match name {
                    "inter" => left + 40 * z..left + 64 * z,
                    _ => left..left + 24 * z,
                };
                let what = format!("{first}, {case}, {name}");
                let colour = windows[transparent.start];
                assert!(windows[transparent.clone()].iter().all(|&v| v == colour));
                assert_eq!(ours[transparent.clone()], windows[transparent], "{what}");
                // The rest is the picture. The DLL dithers it in 24 and 16
                // bits, which rust-dos doesn't, and in 8 bits otherwise
                // than one of a stream without transparency (#3960).
                assert_eq!(ours.iter().filter(|&&v| v == colour).count(), 24 * z, "{what}");
            }
        }
    }

    /// The frames of a film between one ICM_DECOMPRESS_BEGIN and END in
    /// fixtures/probe-indeo5-transparent: masks of a part of the picture
    /// and of nothing, a key frame without a colour or without
    /// transparency, and a palette given on the way. The two calls with no
    /// data are left out, and the frame that the probe sent with
    /// ICDECOMPRESS_NULLFRAME, which the DLL decodes, goes without it here:
    /// rust-dos answers those otherwise (#3960).
    #[test]
    fn an_indeo_5_film_with_transparency_goes_on_like_windows() {
        let results = include_str!(
            "../../../fixtures/probe-indeo5-transparent/results-win98se-86box.txt"
        );
        const CUBE: &str = "colour after SET_PALETTE of the cube";
        let frames = [
            ("colour", "colour"),
            ("part, ICDECOMPRESS_NULLFRAME", "part"),
            ("null", "null"),
            ("no_colour", "no_colour"),
            ("plain", "plain"),
            ("part", "part"),
            ("empty", "empty"),
            ("colour", "colour"),
            ("part_type_2", "part_type_2"),
            (CUBE, "colour"),
            ("colour after the next BEGIN", "colour"),
            ("no_colour after the next BEGIN", "no_colour"),
        ];
        let mut cpu = crate::win32::test_machine::spinning("indeo-5-film");
        let cpu = &mut *cpu;
        let memory = crate::win32::kernel32::alloc_pages(cpu, 0x2_0000).unwrap();
        let [input, output, data, palette, bits] =
            [0, 0x1000, 0x2000, 0x3000, 0x4000].map(|at| memory + at);
        for (depth, own, filled) in [(24, 0xC8_285A, 0xEE_EEEE), (8, 0xC5, 0xEE)] {
            let start = format!("\nfilm, {depth} bits\n");
            let mut lines = results.split_once(&start).unwrap().1.lines().peekable();
            let hic = open(cpu, IV50);
            for (what, name) in frames {
                if what == CUBE {
                    if depth == 24 {
                        continue;
                    }
                    give_probe_cube(cpu, hic, palette);
                }
                let bytes = probe_frame(name);
                if depth == 24 && what == "colour after the next BEGIN" {
                    continue;
                }
                bitmap_info(cpu, input, 64, 24, IV50, bytes.len() as u32);
                bitmap_info(cpu, output, 64, depth, 0, 0);
                cpu.bus.guest_write_bytes(data, &bytes);
                cpu.bus.guest_write_bytes(bits, &[0xEE; 64 * 64 * 3]);
                let frame = Frame { flags: 0, data };
                let r = decompress_picture(cpu, hic, IV50, input, frame, output, bits, None);
                let pixels = read_pixels(cpu, bits, 64 * 64, depth);
                // Its line has the answer and the first pixel, and each
                // line after it rows and their runs.
                let left_out = |l: &&str| l.contains("no data");
                while lines.next_if(left_out).is_some() {
                    while lines.next_if(|l| l.starts_with("    rows ")).is_some() {}
                }
                let line = lines.next().unwrap();
                let (at, rest) = line.trim().split_once(": ").unwrap();
                let (answer, first) = rest.split_once(", first pixel ").unwrap();
                assert_eq!(at, what);
                let what = format!("{what} in {depth} bits");
                assert_eq!(r as i32, answer.parse::<i32>().unwrap(), "{what}");
                // The DLL dithers the picture in 24 bits.
                if name != "plain" || depth == 8 {
                    assert_eq!(pixels[0], u32::from_str_radix(first, 16).unwrap(), "{what}");
                }
                while let Some(line) = lines.next_if(|l| l.starts_with("    rows ")) {
                    let (rows, runs) = line.trim()[5..].split_once(": ").unwrap();
                    let (from, to) = rows.split_once(" to ").unwrap();
                    let kinds: String = runs
                        .split(' ')
                        .map(|run| run.split_at(run.len() - 1))
                        .map(|(count, kind)| kind.repeat(count.parse().unwrap()))
                        .collect();
                    for row in from.parse::<usize>().unwrap()..=to.parse().unwrap() {
                        let kind = |v: &u32| match *v {
                            0 => '0',
                            v if v == own => 'C',
                            v if v == filled => 'E',
                            _ => '.',
                        };
                        let ours: String = pixels[row * 64..][..64].iter().map(kind).collect();
                        assert_eq!(ours, kinds, "{what}, row {row}");
                    }
                }
            }
        }
    }

    /// The codec's own palette given back is its own, whatever stands at
    /// the entries that aren't its 224, and with another at one of those it
    /// is given, as in fixtures/probe-indeo5-transparent.
    #[test]
    fn indeo_5s_own_palette_given_back_is_its_own() {
        use super::super::indeo5;
        let own = indeo5::palette_8(crate::win32::gdi32::static_colors());
        let mut cpu = crate::win32::test_machine::spinning("indeo-5-own-palette");
        let cpu = &mut *cpu;
        let at = crate::win32::kernel32::alloc_pages(cpu, 0x1000).unwrap();
        let hic = open(cpu, IV50);
        let mut given = |entries: &[usize]| {
            let mut palette = own.to_vec();
            for &i in entries {
                palette[i] = 0x27_4B03;
            }
            give_palette(cpu, hic, at, &palette);
            let palettes = &crate::win32::process(cpu).vfw.palettes;
            palettes.get(hic as usize - 1).cloned().flatten()
        };
        let others: Vec<usize> = (0..10).chain(234..256).collect();
        assert_eq!(given(&[]), None);
        assert_eq!(given(&others), None);
        assert_eq!(given(&[100]).unwrap()[100], 0x27_4B03);
    }

    /// Write a BITMAPINFOHEADER of `side` by `side` at `at`.
    fn bitmap_info(cpu: &mut Cpu, at: u32, side: u32, depth: u32, fourcc: u32, size: u32) {
        let info = [40, side, side, 1 | depth << 16, fourcc, size, 0, 0, 0, 0];
        let bytes = info.map(u32::to_le_bytes).concat();
        cpu.bus.guest_write_bytes(at, &bytes);
    }

    /// The `n` pixels of `depth` bits at `at`.
    fn read_pixels(cpu: &mut Cpu, at: u32, n: usize, depth: u32) -> Vec<u32> {
        let size = depth as usize / 8;
        let mut bytes = vec![0; n * size];
        cpu.bus.guest_read_bytes(at, &mut bytes);
        let value = |p: &[u8]| p.iter().rev().fold(0, |v, &b| v << 8 | u32::from(b));
        bytes.chunks(size).map(value).collect()
    }

    /// Give the codec of `hic` the palette of fixtures/probe-indeo5-transparent,
    /// through the BITMAPINFO at `at`.
    fn give_probe_cube(cpu: &mut Cpu, hic: u32, at: u32) {
        give_palette(cpu, hic, at, &super::super::indeo5::tests::probe_cube());
    }

    /// Give the codec of `hic` a palette of COLORREFs, through the
    /// BITMAPINFO at `at`.
    fn give_palette(cpu: &mut Cpu, hic: u32, at: u32, palette: &[u32]) {
        let mut info = [40, 64, 64, 1 | 8 << 16, 0, 0, 0, 0, 256, 0].to_vec();
        // RGBQUADs have blue in the low byte.
        let swap = |c: u32| c.swap_bytes() >> 8;
        info.extend(palette.iter().copied().map(swap));
        let bytes: Vec<u8> = info.into_iter().flat_map(u32::to_le_bytes).collect();
        cpu.bus.guest_write_bytes(at, &bytes);
        assert_eq!(decompress_set_palette(cpu, hic, IV50, at), ICERR_OK);
    }

    /// DrawDib stretches with code of its own, not in the DC's stretch
    /// mode: red, green, red and green drawn into one pixel of a DC in
    /// GDI's default BLACKONWHITE show one of the two, where StretchDIBits
    /// ANDs them into black.
    #[test]
    fn a_drawdib_shrink_keeps_a_pixel_in_blackonwhite() {
        use crate::win32::gdi32::{dc, draw};
        const INFO: u32 = 0x0008_0000;
        const BITS: u32 = 0x0009_0000;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let cpu = &mut cpu;
        cpu.bus.win32.processes.push(Default::default());
        cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::Adapter;
        cpu.bus
            .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        crate::win32::user32::paint::ensure_desktop(cpu);
        let screen = crate::win32::user32::paint::get_dc(cpu, &[0]).unwrap();
        // A 24-bit DIB of 4 by 1, its pixels' bytes blue, green, red.
        let mut header = [40, 4, 1].map(u32::to_le_bytes).concat();
        header.extend_from_slice(&[1, 0, 24, 0]);
        header.resize(40, 0);
        cpu.bus.guest_write_bytes(INFO, &header);
        let (red, green) = ([0, 0, 0xFF], [0, 0xFF, 0]);
        cpu.bus
            .guest_write_bytes(BITS, &[red, green, red, green].concat());
        let hdd = draw_dib_open(cpu, &[]).unwrap();
        let args = [hdd, screen, 0, 0, 1, 1, INFO, BITS, 0, 0, 4, 1, 0];
        assert_eq!(draw_dib_draw(cpu, &args), Some(1));
        let args = [screen, 1, 0, 1, 1, 0, 0, 4, 1, BITS, INFO, 0, SRCCOPY];
        assert_eq!(bitmap::stretch_dib(cpu, &args, false), Some(1));
        let mode = dc::get_stretch_blt_mode(cpu, &[screen]);
        assert_eq!(mode, Some(dc::BLACKONWHITE));
        // The 16-bit screen's red and green, whichever was picked.
        let got = draw::get_pixel(cpu, &[screen, 0, 0]).unwrap();
        let (r, g, b) = (got & 0xFF, got >> 8 & 0xFF, got >> 16);
        assert!(b == 0 && (r == 0) != (g == 0), "DrawDib drew {got:06X}");
        assert_eq!(draw::get_pixel(cpu, &[screen, 1, 0]), Some(0));
    }

    /// DrawDibDraw doesn't mirror: a destination under 0 wide is drawn at
    /// the source's width and a source under 0 wide is the whole DIB, as
    /// on Windows 98 SE ("DrawDibDraw of 5 by 1 at 20,40, -7 by 1 from 5
    /// by 1" and the lines by it in fixtures/probe-enh-metafile/
    /// results-depth-win98se-86box.txt).
    #[test]
    fn drawdib_takes_a_negative_size_as_the_sources() {
        use crate::win32::gdi32::draw;
        const INFO: u32 = 0x0008_0000;
        const BITS: u32 = 0x0009_0000;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let cpu = &mut cpu;
        cpu.bus.win32.processes.push(Default::default());
        cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::Adapter;
        cpu.bus
            .configure_voodoo(Some(crate::voodoo::Board::Voodoo3));
        crate::win32::user32::paint::ensure_desktop(cpu);
        let screen = crate::win32::user32::paint::get_dc(cpu, &[0]).unwrap();
        // A 24-bit DIB of 5 by 1: black, red, green, blue, white.
        let mut header = [40, 5, 1].map(u32::to_le_bytes).concat();
        header.extend_from_slice(&[1, 0, 24, 0]);
        header.resize(40, 0);
        cpu.bus.guest_write_bytes(INFO, &header);
        let pixels = [
            [0, 0, 0],
            [0, 0, 0xFF],
            [0, 0xFF, 0],
            [0xFF, 0, 0],
            [0xFF; 3],
        ];
        cpu.bus.guest_write_bytes(BITS, &pixels.concat());
        let want = [0, 0x0000FF, 0x00FF00, 0xFF0000, 0xFFFFFF];
        let hdd = draw_dib_open(cpu, &[]).unwrap();
        for (dxd, dxs) in [(-7i32, 5i32), (-3, 5), (-7, -5), (5, -5)] {
            // WHITENESS over the row first.
            draw::pat_blt(cpu, &[screen, 0, 40, 40, 1, 0x00FF_0062]);
            let args = [
                hdd, screen, 20, 40, dxd as u32, 1, INFO, BITS, 0, 0, dxs as u32, 1, 0,
            ];
            assert_eq!(draw_dib_draw(cpu, &args), Some(1));
            let got: Vec<u32> = (20..25)
                .map(|x| draw::get_pixel(cpu, &[screen, x, 40]).unwrap())
                .collect();
            assert_eq!(got, want, "{dxd} from {dxs}");
        }
    }

    /// On a display of 256 colours DrawDib dithers a 24-bit picture to the
    /// halftone palette, which it realizes in the DC, so a bitmap of the
    /// screen's format keeps the halftone cube's colours: dark red, 800000,
    /// becomes 660000 and 990000, not the static 800000 ("sweep bitmap
    /// DrawDibDraw" on the 8-bit desktop in fixtures/probe-enh-metafile/
    /// results-depth-win98se-86box.txt).
    #[test]
    fn drawdib_leaves_halftone_colours_in_an_8_bit_bitmap() {
        use crate::win32::gdi32::{bitmap, dc, draw};
        const INFO: u32 = 0x0008_0000;
        const BITS: u32 = 0x0009_0000;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let cpu = &mut cpu;
        cpu.bus.win32.processes.push(Default::default());
        cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::Palette;
        crate::win32::user32::paint::ensure_desktop(cpu);
        let screen = crate::win32::user32::paint::get_dc(cpu, &[0]).unwrap();
        let mem = dc::create_compatible_dc(cpu, &[screen]).unwrap();
        let ddb = bitmap::create_compatible_bitmap(cpu, &[screen, 4, 4]).unwrap();
        dc::select_object(cpu, &[mem, ddb]);
        // A 24-bit DIB of 4 by 4, all dark red (blue, green, red bytes).
        let mut header = [40, 4, 4].map(u32::to_le_bytes).concat();
        header.extend_from_slice(&[1, 0, 24, 0]);
        header.resize(40, 0);
        cpu.bus.guest_write_bytes(INFO, &header);
        cpu.bus.guest_write_bytes(BITS, &[0, 0, 0x80].repeat(16));
        let hdd = draw_dib_open(cpu, &[]).unwrap();
        let args = [hdd, mem, 0, 0, 4, 4, INFO, BITS, 0, 0, 4, 4, 0];
        assert_eq!(draw_dib_draw(cpu, &args), Some(1));
        let mut reds = Vec::new();
        for y in 0..4 {
            for x in 0..4 {
                reds.push(draw::get_pixel(cpu, &[mem, x, y]).unwrap());
            }
        }
        assert!(reds.iter().all(|&c| c == 0x66 || c == 0x99), "{reds:06X?}");
        assert!(reds.contains(&0x66) && reds.contains(&0x99), "{reds:06X?}");
    }
}
