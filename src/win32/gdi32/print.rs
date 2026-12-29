//! Printing: the built-in Windows' printer, while the `[printer]`
//! section has an output. Windows 98 has it as its default printer
//! ("rust-dos Printer" of the driver RUSTDOS on LPT1:, in WIN.INI as
//! kernel32/profile.rs gives it). Its DCs draw on a page of the paper
//! `[printer]` names, at its resolution up to 300 dots an inch: a
//! bitmap of GDI's, 32 bits a pixel, of the area the printer prints
//! on, which starts a quarter of an inch in from the paper's edges.
//! Each page a document ends goes to the printer output
//! (`Bus::print_page`), on white paper of its size.
//!
//! The documents are printed with StartDoc, StartPage, EndPage and
//! EndDoc, in GDI32 and in Win16's GDI, and in Win16's with the escapes
//! of Windows 3.0 too (STARTDOC, NEWFRAME, NEXTBAND, ENDDOC). A page goes
//! out when it ends, as Windows 98's spooler starts printing after the
//! first page: AbortDoc ends the document with the pages it has ended.
//! EndPage and EndDoc call the abort procedure (SetAbortProc), and one
//! that returns FALSE aborts the document. What Windows 98 does here is in
//! tests/win32/data/win98-printer.c and .txt (PRNPRB, on its HP
//! LaserJet 4 driver).

use super::dc::{self, PRINTER};
use super::{ERROR_INVALID_PARAMETER, gdi, set_error};
use crate::cpu::Cpu;
use crate::printer::page::Picture;
use crate::win32::registry::{self, HKEY_LOCAL_MACHINE, REG_BINARY};

/// The printer's name, its driver's and its port's, as WIN.INI has them.
pub const DEVICE: &str = "rust-dos Printer";
pub const DRIVER: &str = "RUSTDOS";
pub const PORT: &str = "LPT1:";

/// The W32 section's version that added `Dc::print`.
pub const PRINT_SAVED: u16 = 128;

/// The most dots an inch a page has: a page of Letter paper at 300 is
/// 2550 by 3300 pixels, 32 MB at 32 bits a pixel, which saved states
/// hold too.
const MAX_DPI: u32 = 300;

/// A printer DC's printer: its page, and the document it prints.
#[derive(Clone, Debug, Default)]
pub struct Printing {
    /// An information context, which has no page.
    pub info: bool,
    /// Dots an inch, the paper's size in them, and the margin it isn't
    /// printed on, the same on each side.
    pub dpi: u32,
    pub paper: (i32, i32),
    pub margin: i32,
    /// The document being printed: its name.
    pub doc: Option<String>,
    /// The documents started, and the pages ended in this one.
    pub jobs: u32,
    pub pages: u32,
    /// StartPage started a page, which EndPage ends.
    pub page: bool,
    /// NEXTBAND gave the whole page as its band: the next one ends it.
    pub banded: bool,
    /// The abort procedure (SetAbortProc), as the program gave it.
    pub abort_proc: u32,
}

crate::state_fields!(Printing {
    info,
    dpi,
    paper,
    margin,
    doc,
    jobs,
    pages,
    page,
    banded,
    abort_proc
});

impl Printing {
    /// The size of the area the printer prints on, the DC's device.
    pub fn printable(&self) -> (i32, i32) {
        (
            self.paper.0 - 2 * self.margin,
            self.paper.1 - 2 * self.margin,
        )
    }
}

/// Spooler return values.
const SP_ERROR: u32 = 0xFFFF_FFFF;
const SP_APPABORT: u32 = 0xFFFF_FFFE;

/// DEVMODE's dmFields and dmOrientation, the same in DEVMODEA and
/// Win16's DEVMODE.
const DM_FIELDS: u32 = 40;
const DM_ORIENTATION_AT: u32 = 44;
const DM_ORIENTATION: u32 = 0x0001;
const DMORIENT_PORTRAIT: u16 = 1;
const DMORIENT_LANDSCAPE: u16 = 2;

/// DEVMODEA as Windows 98 has it: its size, and the fields the
/// printer's has.
const DEVMODE_SIZE: u32 = 148;
const DM_SPECVERSION: u16 = 0x0400;
const DM_PAPERSIZE: u32 = 0x0002;
const DM_PAPERLENGTH: u32 = 0x0004;
const DM_PAPERWIDTH: u32 = 0x0008;
const DM_COPIES: u32 = 0x0100;
const DM_PRINTQUALITY: u32 = 0x0400;
const DM_COLOR: u32 = 0x0800;
const DM_DUPLEX: u32 = 0x1000;
const DM_YRESOLUTION: u32 = 0x2000;
const DM_COLLATE: u32 = 0x8000;
const DMCOLOR_COLOR: u16 = 2;
const DMPAPER_USER: u16 = 256;

/// Whether `driver` and `device`, as CreateDC got them, name the
/// printer: its driver or the spooler's (WINSPOOL), and its name, or
/// its name alone.
pub fn names_printer(driver: &str, device: &str) -> bool {
    let driver_ok = driver.is_empty()
        || driver.eq_ignore_ascii_case(DRIVER)
        || driver.eq_ignore_ascii_case("WINSPOOL")
        || driver.eq_ignore_ascii_case(DEVICE);
    let device_ok = device.eq_ignore_ascii_case(DEVICE)
        || (device.is_empty() && driver.eq_ignore_ascii_case(DEVICE));
    driver_ok && device_ok
}

/// Whether `hdc` is a DC (or information context) of the printer.
pub fn is_printer_dc(cpu: &Cpu, hdc: u32) -> bool {
    cpu.bus.win32.gdi.dc(hdc).is_some_and(|d| d.kind == PRINTER)
}

/// Whether the DEVMODE at `devmode` (0 for none) asks for landscape. The
/// printer's own decides where it doesn't say.
pub fn landscape(cpu: &mut Cpu, devmode: u32) -> bool {
    let says = devmode != 0
        && cpu.bus.guest_probe(devmode, 46, false)
        && cpu.bus.guest_read_32(devmode + DM_FIELDS) & DM_ORIENTATION != 0;
    if says {
        cpu.bus.guest_read_16(devmode + DM_ORIENTATION_AT) == DMORIENT_LANDSCAPE
    } else {
        default_landscape(cpu)
    }
}

/// The printer as `[printer]` has it now, its paper turned if
/// `landscape`.
fn printing(cpu: &Cpu, landscape: bool, info: bool) -> Printing {
    let settings = &cpu.bus.printer_settings;
    let (mut w, mut h) = settings.paper.inches();
    if landscape {
        std::mem::swap(&mut w, &mut h);
    }
    let mut dpi = settings.dpi.min(MAX_DPI);
    // Paper too big for a bitmap of GDI's at that resolution takes a
    // lower one.
    while dpi > 60
        && (w * dpi as f64).round() * (h * dpi as f64).round() * 4.0
            > super::bitmap::MAX_BITS as f64
    {
        dpi -= 30;
    }
    let size = |inches: f64| (inches * dpi as f64).round() as i32;
    Printing {
        info,
        dpi,
        paper: (size(w), size(h)),
        margin: (dpi as f64 / 4.0).round() as i32,
        ..Printing::default()
    }
}

/// The printer's key under HKEY_LOCAL_MACHINE, where Windows 98 keeps
/// what SetPrinter sets.
pub fn registry_key() -> String {
    format!(r"SYSTEM\CurrentControlSet\Control\Print\Printers\{DEVICE}")
}

/// The printer's DEVMODEA there, as Windows 98 names it.
pub const DEFAULT_DEVMODE: &str = "Default DevMode";

/// The least dmSize of a DEVMODEA whose settings count. One that is
/// shorter, but for 0, gives the printer the driver's defaults. On Windows
/// 98 SE one of 66 bytes does that and one of 148 counts
/// (fixtures/probe-set-printer). The sizes between them, and those of 1 to
/// 39, weren't probed.
pub const DEVMODE_LEAST: usize = 68;

/// The dots an inch the printer's pages have now.
pub fn dpi(cpu: &Cpu) -> u32 {
    printing(cpu, false, true).dpi
}

/// The printer's DEVMODEA, as PrintDlg, GetPrinter and EnumPrinters give
/// it, turned to landscape or portrait if `landscape` says which. It is
/// the one SetPrinter set last, if any, but on the paper and at the
/// resolution that `[printer]` has now. Its dmFields never name the copies
/// and the duplex, which the printer can't do, though dmCopies stays as the
/// program set it. A quality of the program's, such as DMRES_LOW, stays in
/// it and changes nothing.
pub fn devmode(cpu: &mut Cpu, landscape: Option<bool>) -> Vec<u8> {
    let mut m = settings_devmode(cpu);
    let kept = registry::value_data(
        cpu,
        HKEY_LOCAL_MACHINE,
        &registry_key(),
        DEFAULT_DEVMODE,
        REG_BINARY,
    );
    if let Some(kept) = kept {
        const FIRST: usize = DM_FIELDS as usize;
        const PAPER: std::ops::Range<usize> = 46..52;
        const QUALITY: std::ops::Range<usize> = 58..60;
        const Y_RESOLUTION: std::ops::Range<usize> = 64..66;
        let now = m.clone();
        // What follows dmSize is the driver's own.
        let size = kept
            .get(36..38)
            .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]));
        let len = kept.len().min(m.len()).min(size.into());
        if len >= DEVMODE_LEAST {
            m[FIRST..len].copy_from_slice(&kept[FIRST..len]);
            let fields = |m: &[u8]| u32::from_le_bytes(m[FIRST..FIRST + 4].try_into().unwrap());
            let paper = DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH;
            let lacks = DM_COPIES | DM_DUPLEX | DM_COLLATE;
            let fields = fields(&m) & !(paper | lacks) | fields(&now) & paper;
            m[FIRST..FIRST + 4].copy_from_slice(&fields.to_le_bytes());
            m[PAPER].copy_from_slice(&now[PAPER]);
            // The DMRES_ values are negative, dots an inch positive.
            if m[QUALITY.end - 1] < 0x80 {
                m[QUALITY].copy_from_slice(&now[QUALITY]);
                m[Y_RESOLUTION].copy_from_slice(&now[Y_RESOLUTION]);
            }
        }
    }
    if let Some(landscape) = landscape {
        m[DM_FIELDS as usize] |= DM_ORIENTATION as u8;
        let orientation = if landscape {
            DMORIENT_LANDSCAPE
        } else {
            DMORIENT_PORTRAIT
        };
        let at = DM_ORIENTATION_AT as usize;
        m[at..at + 2].copy_from_slice(&orientation.to_le_bytes());
    }
    m
}

/// Whether the printer's own DEVMODEA asks for landscape, even if its
/// dmFields don't name the orientation, as on Windows 98 SE
/// (fixtures/probe-set-printer).
fn default_landscape(cpu: &mut Cpu) -> bool {
    let m = devmode(cpu, None);
    let at = DM_ORIENTATION_AT as usize;
    m[at..at + 2] == DMORIENT_LANDSCAPE.to_le_bytes()
}

/// The dmFields of what the printer can do (DC_FIELDS), whatever SetPrinter
/// set.
pub fn driver_fields(cpu: &Cpu) -> u32 {
    let at = DM_FIELDS as usize;
    u32::from_le_bytes(settings_devmode(cpu)[at..at + 4].try_into().unwrap())
}

/// The DEVMODEA of the printer as `[printer]` has it, portrait.
fn settings_devmode(cpu: &Cpu) -> Vec<u8> {
    use crate::printer::Paper;
    let mut m = vec![0u8; DEVMODE_SIZE as usize];
    let name = DEVICE.as_bytes();
    m[..name.len()].copy_from_slice(name);
    fn put16(m: &mut [u8], at: usize, v: u16) {
        m[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    put16(&mut m, 32, DM_SPECVERSION);
    put16(&mut m, 36, DEVMODE_SIZE as u16);
    let paper = cpu.bus.printer_settings.paper;
    let (size, custom) = match paper {
        Paper::Letter => (1, None),
        Paper::Legal => (5, None),
        Paper::A4 => (9, None),
        // Its length and width in tenths of a millimetre.
        Paper::Custom(w, h) => (DMPAPER_USER, Some((h * 254 / 100, w * 254 / 100))),
    };
    // No DM_COPIES: the printer prints one copy, and a driver that can't
    // print copies leaves the field out, so a program that looks for it
    // prints its copies itself.
    let mut fields = DM_ORIENTATION | DM_PAPERSIZE | DM_PRINTQUALITY | DM_COLOR | DM_YRESOLUTION;
    put16(&mut m, DM_ORIENTATION_AT as usize, DMORIENT_PORTRAIT);
    put16(&mut m, 46, size);
    if let Some((length, width)) = custom {
        fields |= DM_PAPERLENGTH | DM_PAPERWIDTH;
        put16(&mut m, 48, length as u16);
        put16(&mut m, 50, width as u16);
    }
    let at = DM_FIELDS as usize;
    m[at..at + 4].copy_from_slice(&fields.to_le_bytes());
    put16(&mut m, 54, 1);
    let resolution = dpi(cpu) as u16;
    put16(&mut m, 58, resolution);
    put16(&mut m, 60, DMCOLOR_COLOR);
    put16(&mut m, 64, resolution);
    m
}

/// A new DC of the printer (an information context if `info`), with the
/// DEVMODE at `devmode` (0 for the printer's own); 0 without a printer.
pub fn create(cpu: &mut Cpu, info: bool, devmode: u32) -> u32 {
    if !cpu.bus.windows_printer() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return 0;
    }
    let landscape = landscape(cpu, devmode);
    let p = printing(cpu, landscape, info);
    let hdc = dc::new_dc(cpu, PRINTER);
    if hdc == 0 {
        return 0;
    }
    if !info {
        let (w, h) = p.printable();
        let page = super::bitmap::new_page(cpu, w, h);
        if page == 0 {
            dc::delete_dc(cpu, &[hdc]);
            return 0;
        }
        if let Some(b) = gdi(cpu).bitmap_mut(page) {
            b.dc = hdc;
        }
        dc::with(cpu, hdc, |d| d.attrs.bitmap = page);
    }
    dc::with(cpu, hdc, |d| *d.print = Some(p));
    hdc
}

/// The DC's printer, if it is a printer DC.
fn printer_of(cpu: &Cpu, hdc: u32) -> Option<Printing> {
    cpu.bus.win32.gdi.dc(hdc)?.print.0.clone()
}

/// Whether the printer DC `hdc` has a page started (StartPage).
pub(super) fn on_page(cpu: &Cpu, hdc: u32) -> bool {
    printer_of(cpu, hdc).is_some_and(|p| p.page)
}

/// Whether `hdc` is the printer's information context (CreateIC).
pub(super) fn is_info(cpu: &Cpu, hdc: u32) -> bool {
    printer_of(cpu, hdc).is_some_and(|p| p.info)
}

/// Change the DC's printer with `f`.
fn change<T>(cpu: &mut Cpu, hdc: u32, f: impl FnOnce(&mut Printing) -> T) -> Option<T> {
    gdi(cpu).dc_mut(hdc)?.print.0.as_mut().map(f)
}

/// The printer DC `hdc` goes: a document it prints is aborted, and its
/// page goes with it.
pub fn dc_deleted(cpu: &mut Cpu, hdc: u32) {
    if printer_of(cpu, hdc).is_some_and(|p| p.doc.is_some()) {
        abort_doc(cpu, hdc);
    }
    let page = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.bitmap);
    if let Some(o) = gdi(cpu).get_mut(page)
        && matches!(o.kind, super::Kind::Bitmap { .. })
    {
        o.deleted = true;
    }
}

/// ResetDC of a printer DC with the DEVMODE at `devmode`: its paper
/// turns as the DEVMODE says, and the page is blank. Not while a page
/// is printing, as on Windows. Returns the DC, or 0.
pub fn reset(cpu: &mut Cpu, hdc: u32, devmode: u32) -> u32 {
    let Some(old) = printer_of(cpu, hdc) else {
        return 0;
    };
    if old.page {
        return 0;
    }
    if devmode == 0 {
        return hdc;
    }
    let landscape = landscape(cpu, devmode);
    let mut p = printing(cpu, landscape, old.info);
    if p.paper == old.paper {
        return hdc;
    }
    p.doc = old.doc;
    p.jobs = old.jobs;
    p.pages = old.pages;
    p.abort_proc = old.abort_proc;
    if !old.info {
        let (w, h) = p.printable();
        let page = super::bitmap::new_page(cpu, w, h);
        if page == 0 {
            return 0;
        }
        let old_page = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.bitmap);
        if let Some(b) = gdi(cpu).bitmap_mut(page) {
            b.dc = hdc;
        }
        dc::with(cpu, hdc, |d| {
            d.attrs.bitmap = page;
            for a in &mut d.saved {
                a.bitmap = page;
            }
        });
        super::free(cpu, old_page);
    }
    dc::with(cpu, hdc, |d| *d.print = Some(p));
    hdc
}

/// GetDeviceCaps(hdc, index) of a printer DC.
pub fn device_cap(p: &Printing, index: u32) -> u32 {
    let (w, h) = p.printable();
    let mm = |pixels: i32| ((pixels as f64 * 25.4 / p.dpi as f64) + 0.5) as u32;
    match index {
        // DRIVERVERSION, TECHNOLOGY (DT_RASPRINTER).
        0 => 0x400,
        2 => 2,
        4 => mm(w),
        6 => mm(h),
        8 => w as u32,
        10 => h as u32,
        // BITSPIXEL, PLANES.
        12 => 24,
        14 => 1,
        // NUMBRUSHES, NUMPENS, NUMMARKERS, NUMFONTS, NUMCOLORS.
        16 | 18 => 0xFFFF_FFFF,
        20 | 22 => 0,
        24 => 0xFFFF_FFFF,
        // CURVECAPS, LINECAPS, POLYGONALCAPS, TEXTCAPS, CLIPCAPS.
        28 => 0xFF,
        30 => 0xFE,
        32 => 0xFF,
        34 => 0x7807,
        36 => 1,
        // RASTERCAPS: those of Windows 98's HP LaserJet 4 (PRNPRB),
        // RC_BITBLT, RC_BANDING and RC_STRETCHDIB among them.
        38 => 0x6E9B,
        // ASPECTX, ASPECTY, ASPECTXY: square dots.
        40 | 42 => p.dpi,
        44 => (p.dpi as f64 * std::f64::consts::SQRT_2).round() as u32,
        88 | 90 => p.dpi,
        // COLORRES.
        108 => 24,
        110 => p.paper.0 as u32,
        111 => p.paper.1 as u32,
        112 | 113 => p.margin as u32,
        _ => 0,
    }
}

/// The DC's page as a picture of the whole sheet of paper, white where
/// it isn't printed on.
fn picture(cpu: &Cpu, hdc: u32, p: &Printing) -> Option<Picture> {
    let dc = cpu.bus.win32.gdi.dc(hdc)?;
    let b = cpu.bus.win32.gdi.bitmap(dc.attrs.bitmap)?;
    let (pw, ph) = (p.paper.0 as usize, p.paper.1 as usize);
    let m = p.margin as usize;
    let (w, h) = (b.width as usize, b.height as usize);
    let stride = b.stride as usize;
    let pixel = |x: usize, y: usize| {
        let i = y * stride + x * 4;
        [b.bits[i + 2], b.bits[i + 1], b.bits[i]]
    };
    let gray = (0..h).all(|y| {
        (0..w).all(|x| {
            let [r, g, b] = pixel(x, y);
            r == g && g == b
        })
    });
    let channels = if gray { 1 } else { 3 };
    let mut pixels = vec![255; pw * ph * channels];
    for y in 0..h.min(ph.saturating_sub(m)) {
        for x in 0..w.min(pw.saturating_sub(m)) {
            let rgb = pixel(x, y);
            let at = ((y + m) * pw + x + m) * channels;
            pixels[at..at + channels].copy_from_slice(&rgb[..channels]);
        }
    }
    Some(Picture {
        width: pw,
        height: ph,
        dpi: p.dpi,
        gray,
        pixels,
    })
}

/// The page is blank again.
fn clear(cpu: &mut Cpu, hdc: u32) {
    let page = gdi(cpu).dc(hdc).map_or(0, |d| d.attrs.bitmap);
    if let Some(b) = gdi(cpu).bitmap_mut(page) {
        b.bits.fill(0xFF);
    }
}

/// StartDoc of a printer DC: the document `name` starts. Returns the
/// job's number, or SP_ERROR while one is printing.
pub fn start_doc(cpu: &mut Cpu, hdc: u32, name: Option<String>, output: Option<String>) -> u32 {
    let Some(p) = printer_of(cpu, hdc) else {
        return SP_ERROR;
    };
    if p.doc.is_some() || p.info {
        return SP_ERROR;
    }
    let name = name.unwrap_or_default();
    if let Some(output) = output.filter(|o| !o.is_empty()) {
        cpu.bus.log_string(&format!(
            "[W32] \"{}\" was to print to the file {}, which a printer driver would have \
             written: it goes to the printer output",
            name, output
        ));
    }
    clear(cpu, hdc);
    change(cpu, hdc, |p| {
        p.doc = Some(name);
        p.jobs += 1;
        p.pages = 0;
        p.page = false;
        p.banded = false;
        p.jobs
    })
    .unwrap_or(SP_ERROR)
}

/// StartPage: a page starts, blank, in a document; not while one is
/// started (SP_ERROR, as on Windows 98).
pub fn start_page(cpu: &mut Cpu, hdc: u32) -> u32 {
    match printer_of(cpu, hdc) {
        Some(p) if p.doc.is_some() && !p.page => {
            change(cpu, hdc, |p| p.page = true);
            1
        }
        _ => SP_ERROR,
    }
}

/// EndPage before the abort procedure: the page goes to the printer and
/// the next is blank. Returns the abort procedure to call, 0 for none,
/// or None (SP_ERROR) when no page is started.
fn end_page(cpu: &mut Cpu, hdc: u32) -> Option<u32> {
    let p = printer_of(cpu, hdc)?;
    let name = p.doc.as_ref().filter(|_| p.page)?;
    if let Some(picture) = picture(cpu, hdc, &p) {
        cpu.bus.print_page(name, picture);
    }
    clear(cpu, hdc);
    change(cpu, hdc, |p| {
        p.pages += 1;
        p.page = false;
        p.banded = false;
    });
    Some(p.abort_proc)
}

/// EndDoc: the document is done.
pub fn end_doc(cpu: &mut Cpu, hdc: u32) -> u32 {
    match printer_of(cpu, hdc) {
        Some(p) if p.doc.is_some() => {
            cpu.bus.print_job_ended();
            change(cpu, hdc, |p| {
                p.doc = None;
                p.page = false;
            });
            1
        }
        _ => SP_ERROR,
    }
}

/// AbortDoc: the document ends with the pages already printed, as
/// Windows 98's spooler had started printing them; the page being drawn
/// is dropped.
pub fn abort_doc(cpu: &mut Cpu, hdc: u32) -> u32 {
    match printer_of(cpu, hdc) {
        Some(p) if p.doc.is_some() => {
            cpu.bus.print_job_ended();
            cpu.bus.log_string(&format!(
                "[W32] Printing \"{}\" aborted after {} pages",
                p.doc.unwrap_or_default(),
                p.pages
            ));
            clear(cpu, hdc);
            change(cpu, hdc, |p| {
                p.doc = None;
                p.page = false;
            });
            1
        }
        _ => SP_ERROR,
    }
}

/// SetAbortProc: the procedure EndPage and EndDoc call, a 32-bit one (a
/// Win16 program's has its 32-bit slot).
pub fn set_abort_proc(cpu: &mut Cpu, hdc: u32, proc_: u32) -> u32 {
    change(cpu, hdc, |p| p.abort_proc = proc_).map_or(SP_ERROR, |()| 1)
}

/// The abort procedure returned `value` in EndPage of `hdc`, or in
/// EndDoc if `ending`: FALSE aborts the document, and the call returns
/// SP_APPABORT. Otherwise EndDoc ends the document.
pub fn abort_proc_returned(cpu: &mut Cpu, hdc: u32, ending: bool, value: u32) -> u32 {
    if value == 0 {
        abort_doc(cpu, hdc);
        return SP_APPABORT;
    }
    if ending { end_doc(cpu, hdc) } else { 1 }
}

/// Call the abort procedure `proc_` with (hdc, 0), then go on as
/// `abort_proc_returned` says.
fn call_abort_proc(cpu: &mut Cpu, hdc: u32, proc_: u32, ending: bool) -> Option<u32> {
    let vars = vec![super::CB_ABORT_PROC, proc_, hdc, 0, ending as u32];
    crate::win32::task::start(cpu, super::TASK_CALLBACK, vars, 0)
}

/// The escapes.
const NEWFRAME: u16 = 1;
const ABORTDOC: u16 = 2;
const NEXTBAND: u16 = 3;
const QUERYESCSUPPORT: u16 = 8;
const SETABORTPROC: u16 = 9;
const STARTDOC: u16 = 10;
const ENDDOC: u16 = 11;
const GETPHYSPAGESIZE: u16 = 12;
const GETPRINTINGOFFSET: u16 = 13;
const GETSCALINGFACTOR: u16 = 14;
const SETCOPYCOUNT: u16 = 17;

/// Those a Win32 program has: Windows 98's GDI32 answers
/// QUERYESCSUPPORT with 0 for the escapes that print a document, and
/// fails them (PRNPRB).
const ESCAPES32: [u16; 5] = [
    NEXTBAND,
    QUERYESCSUPPORT,
    GETPHYSPAGESIZE,
    GETPRINTINGOFFSET,
    GETSCALINGFACTOR,
];

/// Those a Win16 program has, the ones that print a document too.
const ESCAPES16: [u16; 11] = [
    NEWFRAME,
    ABORTDOC,
    NEXTBAND,
    QUERYESCSUPPORT,
    SETABORTPROC,
    STARTDOC,
    ENDDOC,
    GETPHYSPAGESIZE,
    GETPRINTINGOFFSET,
    GETSCALINGFACTOR,
    SETCOPYCOUNT,
];

/// Where an escape's structures are, and how big their numbers: flat
/// pointers and 32-bit numbers for GDI32, 16:16 pointers and 16-bit
/// numbers for Win16's GDI.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    Win32,
    Win16,
}

impl Caller {
    fn linear(self, cpu: &Cpu, at: u32) -> u32 {
        match self {
            Caller::Win32 => at,
            Caller::Win16 => crate::win16::linear(cpu, at),
        }
    }

    /// Write the numbers `values` at the caller's pointer `at`.
    fn write(self, cpu: &mut Cpu, at: u32, values: &[i32]) {
        let at = self.linear(cpu, at);
        if at == 0 {
            return;
        }
        for (i, &v) in values.iter().enumerate() {
            match self {
                Caller::Win32 => cpu.bus.guest_write_32(at + 4 * i as u32, v as u32),
                Caller::Win16 => cpu.bus.guest_write_16(at + 2 * i as u32, v as u16),
            }
        }
    }

    fn escapes(self) -> &'static [u16] {
        match self {
            Caller::Win32 => &ESCAPES32,
            Caller::Win16 => &ESCAPES16,
        }
    }
}

/// The string at the caller's pointer `at`, at most `len` bytes if
/// `len` isn't 0; None for a null pointer.
fn string_at(cpu: &mut Cpu, caller: Caller, at: u32, len: u32) -> Option<String> {
    let at = caller.linear(cpu, at);
    if at == 0 {
        return None;
    }
    let limit = if len == 0 { 256 } else { len.min(256) };
    let bytes: Vec<u8> = (0..limit)
        .map(|i| cpu.bus.guest_read_8(at + i))
        .take_while(|&b| b != 0)
        .collect();
    Some(crate::dosstr::from_bytes(&bytes))
}

/// What an escape comes to.
pub enum Escaped {
    /// Escape returns this.
    Value(u32),
    /// The page ends: Escape returns what EndPage does, the abort
    /// procedure called. The caller calls EndPage.
    EndPage,
    /// The document ends: the caller calls EndDoc, as for EndPage.
    EndDoc,
}

/// Escape(hdc, code, len, input, output) of a printer DC. A Win16
/// program's SETABORTPROC gives its procedure's 32-bit slot as `input`.
pub fn escape(
    cpu: &mut Cpu,
    caller: Caller,
    hdc: u32,
    code: u16,
    len: u32,
    input: u32,
    output: u32,
) -> Escaped {
    let Some(p) = printer_of(cpu, hdc) else {
        return Escaped::Value(0);
    };
    if code != QUERYESCSUPPORT && !caller.escapes().contains(&code) {
        // Windows 98's GDI32 fails the escapes of Windows 3.0's printing.
        return Escaped::Value(if ESCAPES16.contains(&code) {
            SP_ERROR
        } else {
            0
        });
    }
    let value = match code {
        QUERYESCSUPPORT => {
            let at = caller.linear(cpu, input);
            if at == 0 {
                return Escaped::Value(0);
            }
            caller.escapes().contains(&cpu.bus.guest_read_16(at)) as u32
        }
        // Windows 3.0's programs draw a page with no StartPage: NEWFRAME
        // and the last band end the page they drew.
        NEWFRAME => {
            if p.doc.is_none() {
                return Escaped::Value(SP_ERROR);
            }
            change(cpu, hdc, |p| p.page = true);
            return Escaped::EndPage;
        }
        NEXTBAND => {
            // With no document the band is empty too, as Windows 98
            // writes it (PRNPRB), so a loop that looks only at the band
            // ends.
            if p.doc.is_none() {
                caller.write(cpu, output, &[0, 0, 0, 0]);
                return Escaped::Value(SP_ERROR);
            }
            if p.banded {
                caller.write(cpu, output, &[0, 0, 0, 0]);
                change(cpu, hdc, |p| p.page = true);
                return Escaped::EndPage;
            }
            let (w, h) = p.printable();
            caller.write(cpu, output, &[0, 0, w, h]);
            change(cpu, hdc, |p| {
                p.banded = true;
                p.page = true;
            });
            1
        }
        STARTDOC => {
            let name = string_at(cpu, caller, input, len);
            start_doc(cpu, hdc, name, None)
        }
        ENDDOC => return Escaped::EndDoc,
        ABORTDOC => abort_doc(cpu, hdc),
        SETABORTPROC => set_abort_proc(cpu, hdc, input),
        GETPHYSPAGESIZE => {
            caller.write(cpu, output, &[p.paper.0, p.paper.1]);
            1
        }
        GETPRINTINGOFFSET => {
            caller.write(cpu, output, &[p.margin, p.margin]);
            1
        }
        GETSCALINGFACTOR => {
            caller.write(cpu, output, &[0, 0]);
            1
        }
        // One copy is all it prints.
        SETCOPYCOUNT => {
            caller.write(cpu, output, &[1]);
            1
        }
        _ => 0,
    };
    Escaped::Value(value)
}

/// StartDocA(hdc, docinfo).
pub fn start_doc_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, info) = (args[0], args[1]);
    if !is_printer_dc(cpu, hdc) {
        return Some(SP_ERROR);
    }
    let (name, output) = if info != 0 && cpu.bus.guest_probe(info, 12, false) {
        let name = cpu.bus.guest_read_32(info + 4);
        let output = cpu.bus.guest_read_32(info + 8);
        (
            string_at(cpu, Caller::Win32, name, 0),
            string_at(cpu, Caller::Win32, output, 0),
        )
    } else {
        (None, None)
    };
    Some(start_doc(cpu, hdc, name, output))
}

/// A printing function of GDI32 for `hdc`: `f` for a printer DC,
/// SP_ERROR for any other. Windows 98 fails StartDoc, StartPage, EndPage
/// and EndDoc of the screen's DC with SP_ERROR (PRNPRB); AbortDoc is
/// taken to do the same, as it does on a printer DC with no document.
fn for_printer(cpu: &mut Cpu, hdc: u32, f: fn(&mut Cpu, u32) -> u32) -> Option<u32> {
    Some(if is_printer_dc(cpu, hdc) {
        f(cpu, hdc)
    } else {
        SP_ERROR
    })
}

/// EndDoc(hdc): the abort procedure, if there is one, is called with
/// (hdc, 0) as the spooler takes the job, as on Windows 98, and the
/// document ends unless it returns FALSE.
pub fn end_doc_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    match printer_of(cpu, hdc) {
        None => Some(SP_ERROR),
        Some(p) if p.doc.is_none() => Some(SP_ERROR),
        Some(p) if p.abort_proc == 0 => Some(end_doc(cpu, hdc)),
        Some(p) => call_abort_proc(cpu, hdc, p.abort_proc, true),
    }
}

pub fn start_page_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    for_printer(cpu, args[0], start_page)
}

/// EndPage(hdc): the page goes out, and the abort procedure, if there is
/// one, is called with (hdc, 0) before EndPage returns.
pub fn end_page_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    if !is_printer_dc(cpu, hdc) {
        return Some(SP_ERROR);
    }
    match end_page(cpu, hdc) {
        None => Some(SP_ERROR),
        Some(0) => Some(1),
        Some(proc_) => call_abort_proc(cpu, hdc, proc_, false),
    }
}

pub fn abort_doc_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    for_printer(cpu, args[0], abort_doc)
}

/// SetAbortProc(hdc, proc).
pub fn set_abort_proc_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_printer_dc(cpu, args[0]) {
        return Some(0);
    }
    Some(set_abort_proc(cpu, args[0], args[1]))
}

/// Escape(hdc, code, len, input, output).
pub fn escape_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match escape(
        cpu,
        Caller::Win32,
        args[0],
        args[1] as u16,
        args[2],
        args[3],
        args[4],
    ) {
        Escaped::Value(v) => Some(v),
        Escaped::EndPage => end_page_api(cpu, &[args[0]]),
        Escaped::EndDoc => end_doc_api(cpu, &[args[0]]),
    }
}
