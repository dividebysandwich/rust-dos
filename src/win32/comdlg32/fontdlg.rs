//! ChooseFontA: the Font dialog, for a Win32 program and, through
//! COMMDLG, for a Windows 3.1 one.
//!
//! Its fonts, styles, sizes and scripts are GDI's (`listed_fonts`), its
//! layout, texts and answers Windows 98 SE's as
//! fixtures/probe-font-dialog logged them. The dialog is a modal dialog of
//! a template in memory with COMDLG32's procedure. What it keeps besides
//! its controls, the program's CHOOSEFONTA and the font chosen last, is in
//! a block of the program's memory (`Dlg`), whose address is a property of
//! the window (`BLOCK`), so a state saved while the dialog is open has it.
//! DWL_USER stays free for the program's hook.
//!
//! The program's hook (CF_ENABLEHOOK), 32-bit or 16-bit, sees each message
//! before the dialog does, but for WM_INITDIALOG, which it gets once the
//! dialog has filled its lists. The program's templates aren't used. Fonts
//! for the printer (CF_PRINTERFONTS) are the screen's.
//!
//! The style chosen last is kept in the program's LOGFONTA, lfWeight and
//! lfItalic, where Windows writes it at once: another font's lists open
//! with the style that these ask for.

use super::filedlg::{
    ATOM_BUTTON, ATOM_COMBOBOX, ATOM_STATIC, B_TEMPLATE, B_TEXT, B_TEXT2, CB_ADDSTRING,
    CB_INSERTSTRING, CB_RESETCONTENT, CB_SETCURSEL, DS_3DLOOK, DS_MODALFRAME, FONT_FIRST, IDCANCEL,
    IDOK, MB_ICONASTERISK, MB_OK, ODS_FOCUS, ODS_SELECTED, Ops, TEXT_SIZE, Template, WS_CAPTION,
    WS_GROUP, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL, item, rect_in,
    write_string,
};
use super::{
    CDERR_INITIALIZATION, CDERR_MEMALLOCFAILURE, CDERR_STRUCTSIZE, DLL, set_extended_error,
};
use crate::cpu::Cpu;
use crate::win32::comctl32::script::{Arg, Ctx, Op};
use crate::win32::comctl32::{gfx, kernel32};
use crate::win32::gdi32::Rect;
use crate::win32::gdi32::font::{self, ListedFont, ListedStyle};
use crate::win32::nls;
use crate::win32::user32;
use crate::win32::user32::controls::{button, combobox};
use crate::win32::user32::message::{
    WM_COMMAND, WM_DRAWITEM, WM_INITDIALOG, WM_MEASUREITEM, WM_PAINT, WM_SETTEXT,
};

// CHOOSEFONTA's fields: 60 bytes.
const CF_SIZE: u32 = 60;
const C_OWNER: u32 = 4;
const C_LOGFONT: u32 = 12;
const C_POINTS: u32 = 16;
const C_FLAGS: u32 = 20;
const C_COLOR: u32 = 24;
const C_HOOK: u32 = 32;
const C_STYLE: u32 = 44;
const C_TYPE: u32 = 48;
const C_SIZE_MIN: u32 = 52;
const C_SIZE_MAX: u32 = 56;
/// LOGFONTA's size.
const LF_SIZE: usize = 60;
const LF_WEIGHT: u32 = 16;
const LF_ITALIC: u32 = 20;
const LF_CHARSET: u32 = 23;
/// The size of its name, and of a style's in an ENUMLOGFONT, which is what
/// a program's buffer for one is taken to have.
const LF_FACESIZE: usize = 32;

// The flags (CF_*).
const CF_BOTH: u32 = 0x0000_0003;
const CF_SCREENFONTS: u32 = 0x0000_0001;
const CF_SHOWHELP: u32 = 0x0000_0004;
const CF_ENABLEHOOK: u32 = 0x0000_0008;
/// CF_ENABLETEMPLATE and CF_ENABLETEMPLATEHANDLE.
const CF_TEMPLATES: u32 = 0x0000_0030;
const CF_INITTOLOGFONTSTRUCT: u32 = 0x0000_0040;
const CF_USESTYLE: u32 = 0x0000_0080;
const CF_EFFECTS: u32 = 0x0000_0100;
const CF_APPLY: u32 = 0x0000_0200;
const CF_ANSIONLY: u32 = 0x0000_0400;
/// CF_NOVECTORFONTS, or CF_NOOEMFONTS: Windows 98 leaves out only the
/// fonts of the OEM character set.
const CF_NOOEMFONTS: u32 = 0x0000_0800;
const CF_NOSIMULATIONS: u32 = 0x0000_1000;
const CF_LIMITSIZE: u32 = 0x0000_2000;
const CF_FIXEDPITCHONLY: u32 = 0x0000_4000;
const CF_FORCEFONTEXIST: u32 = 0x0001_0000;
const CF_SCALABLEONLY: u32 = 0x0002_0000;
const CF_TTONLY: u32 = 0x0004_0000;
const CF_NOFACESEL: u32 = 0x0008_0000;
const CF_NOSTYLESEL: u32 = 0x0010_0000;
const CF_NOSIZESEL: u32 = 0x0020_0000;
const CF_SELECTSCRIPT: u32 = 0x0040_0000;
const CF_NOSCRIPTSEL: u32 = 0x0080_0000;
/// Windows 98's COMMDLG leaves this set in a 16-bit program's flags.
const CF_SHOWN_16: u32 = 0x2000_0000;
const CF_HOOKED_16: u32 = 0x1000_0000;

// nFontType's bits.
const RASTER_FONTTYPE: u32 = 0x0001;
const TRUETYPE_FONTTYPE: u32 = 0x0004;
const BOLD_FONTTYPE: u32 = 0x0100;
const ITALIC_FONTTYPE: u32 = 0x0200;
const REGULAR_FONTTYPE: u32 = 0x0400;
const SCREEN_FONTTYPE: u32 = 0x2000;
const PRINTER_FONTTYPE: u32 = 0x4000;
const SIMULATED_FONTTYPE: u32 = 0x8000;

// The extended errors.
const CDERR_NOHOOK: u32 = 0x000B;
const CFERR_NOFONTS: u32 = 0x2001;
const CFERR_MAXLESSTHANMIN: u32 = 0x2002;
const CDERR_DIALOGFAILURE: u32 = 0xFFFF;

// The controls.
const IDABORT: u32 = 3;
const PSH_APPLY: u32 = 0x0402;
const PSH_HELP: u32 = 0x040E;
const CHX_STRIKEOUT: u32 = 0x0410;
const CHX_UNDERLINE: u32 = 0x0411;
const GRP_EFFECTS: u32 = 0x0430;
const GRP_SAMPLE: u32 = 0x0431;
const STC_FONT: u32 = 0x0440;
const STC_STYLE: u32 = 0x0441;
const STC_SIZE: u32 = 0x0442;
const STC_COLOR: u32 = 0x0443;
/// Hidden: it has the sample's text and place.
const STC_SAMPLE: u32 = 0x0444;
const STC_DESCRIPTION: u32 = 0x0445;
const STC_SCRIPT: u32 = 0x0446;
const CMB_FONT: u32 = 0x0470;
const CMB_STYLE: u32 = 0x0471;
const CMB_SIZE: u32 = 0x0472;
const CMB_COLOR: u32 = 0x0473;
const CMB_SCRIPT: u32 = 0x0474;

// Styles and messages.
const DS_CONTEXTHELP: u32 = 0x2000;
const WS_DISABLED: u32 = 0x0800_0000;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_GROUPBOX: u32 = 0x0007;
const SS_CENTER: u32 = 0x0001;
const SS_NOPREFIX: u32 = 0x0080;
const CBS_SIMPLE: u32 = 0x0001;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const CBS_OWNERDRAWFIXED: u32 = 0x0010;
const CBS_AUTOHSCROLL: u32 = 0x0040;
const CBS_SORT: u32 = 0x0100;
const CBS_HASSTRINGS: u32 = 0x0200;
const CBS_DISABLENOSCROLL: u32 = 0x0800;
const CB_SETEDITSEL: u32 = 0x0142;
const CB_SETITEMDATA: u32 = 0x0151;
const CB_FINDSTRINGEXACT: u32 = 0x0158;
const CB_SELECTSTRING: u32 = 0x014D;
const CBN_SELCHANGE: u32 = 1;
const CBN_EDITCHANGE: u32 = 5;
const DWL_MSGRESULT: u32 = 0;
const WM_CHOOSEFONT_GETLOGFONT: u32 = 0x0401;
const WM_CHOOSEFONT_SETLOGFONT: u32 = 0x0465;
const WM_CHOOSEFONT_SETFLAGS: u32 = 0x0466;
/// The window property that has the address of the dialog's block.
const BLOCK: &str = "COMDLG32FONT";
/// GlobalAlloc's GMEM_FIXED | GMEM_ZEROINIT.
const GPTR: u32 = 0x0040;
/// The rows of the lists, in pixels.
const ROW: u32 = 13;
/// lfItalic as GDI gives it for an italic font of its own; a slanted one
/// has 1.
const REAL_ITALIC: u8 = 0xFF;

/// The sizes offered for a font that has every size, in points.
const SIZES: [i32; 16] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72];
/// The size of a dialog that is given none, in points.
const DEFAULT_SIZE: i32 = 10;

const COLORS: [(&str, u32); 16] = [
    ("Black", 0x00_0000),
    ("Maroon", 0x00_0080),
    ("Green", 0x00_8000),
    ("Olive", 0x00_8080),
    ("Navy", 0x80_0000),
    ("Purple", 0x80_0080),
    ("Teal", 0x80_8000),
    ("Gray", 0x80_8080),
    ("Silver", 0xC0_C0C0),
    ("Red", 0x00_00FF),
    ("Lime", 0x00_FF00),
    ("Yellow", 0x00_FFFF),
    ("Blue", 0xFF_0000),
    ("Fuchsia", 0xFF_00FF),
    ("Aqua", 0xFF_FF00),
    ("White", 0xFF_FFFF),
];

/// The block a dialog keeps: the CHOOSEFONTA, the 16-bit CHOOSEFONT it was
/// made of or 0, the hook or 0, the character set CF_SELECTSCRIPT asks for
/// with `ONE_SCRIPT` or 0, a rectangle and a LOGFONTA for the calls that
/// take one, and the name of the font chosen last, empty for none. A
/// 16-bit program's CHOOSEFONTA and LOGFONTA are at the end.
mod block {
    pub const CHOOSE: u32 = 0;
    pub const CHOOSE16: u32 = 4;
    pub const HOOK: u32 = 8;
    pub const SCRIPT: u32 = 12;
    pub const RECT: u32 = 16;
    pub const LOGFONT: u32 = 32;
    pub const FACE: u32 = 96;
    pub const FACE_SIZE: u32 = 64;
    pub const OWN_CHOOSE: u32 = 160;
    pub const OWN_LOGFONT: u32 = 220;
    /// The flags the dialog started with, which its list of fonts keeps
    /// when WM_CHOOSEFONT_SETFLAGS sets others.
    pub const FLAGS: u32 = 280;
    pub const SIZE: u32 = 284;
    /// Set in SCRIPT beside a character set, which can be 0.
    pub const ONE_SCRIPT: u32 = 0x100;
}

/// What a dialog keeps (`block`), read from it.
#[derive(Clone)]
struct Dlg {
    at: u32,
    choose: u32,
    /// Whether a 16-bit program called it, whose dialog differs in places.
    win16: bool,
    hook: u32,
    flags: u32,
    /// The font chosen last.
    font: Option<ListedFont>,
}

impl Dlg {
    fn read(cpu: &mut Cpu, at: u32) -> Dlg {
        let choose = cpu.bus.guest_read_32(at + block::CHOOSE);
        let win16 = cpu.bus.guest_read_32(at + block::CHOOSE16) != 0;
        let hook = cpu.bus.guest_read_32(at + block::HOOK);
        let flags = cpu.bus.guest_read_32(choose + C_FLAGS);
        let face = cpu
            .bus
            .guest_read_asciiz(at + block::FACE, block::FACE_SIZE as usize);
        let font = if face.is_empty() {
            None
        } else {
            named(&offered(cpu, at), &face)
        };
        Dlg {
            at,
            choose,
            win16,
            hook,
            flags,
            font,
        }
    }

    /// The dialog `dlg`'s. Before WM_INITDIALOG its window has no property
    /// yet, and the block is the parameter it is being made with.
    fn of(cpu: &mut Cpu, dlg: u32) -> Option<Dlg> {
        let window = user32::user(cpu).window(dlg)?;
        let at = match window.props.iter().find(|p| p.0 == BLOCK) {
            Some(p) => p.1,
            None => user32::dialog::creation_param(cpu, dlg)?,
        };
        Some(Dlg::read(cpu, at))
    }

    /// The program's LOGFONTA, or the one made of a 16-bit program's: 0 for
    /// none.
    fn logfont(&self, cpu: &mut Cpu) -> u32 {
        cpu.bus.guest_read_32(self.choose + C_LOGFONT)
    }

    /// Keep the weight and the slant (lfItalic) of the style chosen in the
    /// program's LOGFONTA.
    fn keep_style(&self, cpu: &mut Cpu, weight: i32, italic: u8) {
        let logfont = self.logfont(cpu);
        if logfont != 0 {
            cpu.bus.guest_write_32(logfont + LF_WEIGHT, weight as u32);
            cpu.bus.guest_write_8(logfont + LF_ITALIC, italic);
            write_back(cpu, self.at);
        }
    }

    /// Set the flags the program sees, with `missing` for what isn't
    /// chosen: the new flags.
    fn set_missing(&mut self, cpu: &mut Cpu, missing: u32) -> u32 {
        self.flags &= !(CF_NOFACESEL | CF_NOSTYLESEL | CF_NOSIZESEL);
        self.flags |= missing;
        cpu.bus.guest_write_32(self.choose + C_FLAGS, self.flags);
        write_back(cpu, self.at);
        self.flags
    }

    fn set_font(&mut self, cpu: &mut Cpu, font: Option<ListedFont>) {
        let mut name = font.as_ref().map_or(Vec::new(), |f| bytes(&f.name));
        name.resize(block::FACE_SIZE as usize, 0);
        name[block::FACE_SIZE as usize - 1] = 0;
        cpu.bus.guest_write_bytes(self.at + block::FACE, &name);
        self.font = font;
    }
}

fn bytes(text: &str) -> Vec<u8> {
    crate::dosstr::to_bytes(text)
}

fn text(bytes: &[u8]) -> String {
    crate::dosstr::from_bytes(bytes)
}

fn named(fonts: &[ListedFont], name: &[u8]) -> Option<ListedFont> {
    let same = |f: &&ListedFont| bytes(&f.name).eq_ignore_ascii_case(name);
    fonts.iter().find(same).cloned()
}

/// The fonts the dialog of the block at `at` lets the user choose from.
fn offered(cpu: &mut Cpu, at: u32) -> Vec<ListedFont> {
    const PITCH: u8 = 0x03;
    const FIXED_PITCH: u8 = 0x01;
    let flags = cpu.bus.guest_read_32(at + block::FLAGS);
    let mut fonts = font::listed_fonts(cpu);
    if flags & CF_BOTH == 0 {
        fonts.clear();
    }
    let script = cpu.bus.guest_read_32(at + block::SCRIPT);
    if script & block::ONE_SCRIPT != 0 {
        // Only the fonts of that character set, in it. DEFAULT_CHARSET
        // stands for all fonts, each in its first one.
        let charset = script as u8;
        for f in &mut fonts {
            if charset == nls::DEFAULT_CHARSET {
                f.charsets.truncate(1);
            } else {
                f.charsets.retain(|&c| c == charset);
            }
        }
        fonts.retain(|f| !f.charsets.is_empty());
    }
    fonts.retain(|f| {
        let text = |c: &u8| ![nls::SYMBOL_CHARSET, nls::OEM_CHARSET].contains(c);
        (flags & (CF_TTONLY | CF_SCALABLEONLY) == 0 || f.truetype)
            && (flags & CF_FIXEDPITCHONLY == 0 || f.pitch_family & PITCH == FIXED_PITCH)
            && (flags & CF_ANSIONLY == 0 || f.charsets.iter().any(text))
            && (flags & CF_NOOEMFONTS == 0 || f.charsets != [nls::OEM_CHARSET])
    });
    fonts
}

/// A style of the style list, kept as its item's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Style {
    weight: i32,
    italic: bool,
    /// GDI makes it of another style.
    simulated: bool,
    /// nFontType's bits for it.
    kind: u32,
}

impl Style {
    const REGULAR: Style = Style {
        weight: 400,
        italic: false,
        simulated: false,
        kind: REGULAR_FONTTYPE,
    };

    /// lfItalic for it.
    fn slant(self) -> u8 {
        match self.italic {
            true if self.simulated => 1,
            true => REAL_ITALIC,
            false => 0,
        }
    }

    fn to_data(self) -> u32 {
        let flags = (self.italic as u32) | (self.simulated as u32) << 1;
        self.weight as u32 & 0xFFF | flags << 12 | self.kind << 16
    }

    fn of_data(data: u32) -> Style {
        Style {
            weight: (data & 0xFFF) as i32,
            italic: data & 0x1000 != 0,
            simulated: data & 0x2000 != 0,
            kind: data >> 16,
        }
    }
}

/// The names of the styles, bold and italic each or not, in the list's
/// order.
const STYLES: [(&str, bool, bool); 4] = [
    ("Regular", false, false),
    ("Italic", false, true),
    ("Bold", true, false),
    ("Bold Italic", true, true),
];

fn style_kind(bold: bool, italic: bool) -> u32 {
    match (bold, italic) {
        (false, false) => REGULAR_FONTTYPE,
        _ => (bold as u32 * BOLD_FONTTYPE) | (italic as u32 * ITALIC_FONTTYPE),
    }
}

/// The styles of `font`: its own, and those GDI makes of one that is
/// lighter or upright, unless `simulate` is off. With no font chosen all
/// four, which stand for no font.
fn styles(font: Option<&ListedFont>, simulate: bool) -> Vec<(String, Style)> {
    let mut list = Vec::new();
    for (name, bold, italic) in STYLES {
        let kind = style_kind(bold, italic);
        let made = Style {
            weight: if bold { 700 } else { 400 },
            italic,
            simulated: true,
            kind,
        };
        let Some(font) = font else {
            list.push((name.to_string(), made));
            continue;
        };
        let own = |s: &&ListedStyle| (s.bold, s.italic) == (bold, italic);
        let mut found = false;
        for s in font.styles.iter().filter(own) {
            found = true;
            // Of the style's weight, not of the font's: 400 for Arial Black.
            let style = Style {
                simulated: false,
                ..made
            };
            if !list.iter().any(|(n, _)| *n == s.name) {
                list.push((s.name.clone(), style));
            }
        }
        // The heaviest that is no bolder and no more italic.
        let base = font
            .styles
            .iter()
            .filter(|s| s.bold <= bold && s.italic <= italic)
            .max_by_key(|s| (s.weight, s.italic));
        if let Some(base) = base
            && !found
            && simulate
        {
            let kind = made.kind | style_kind(base.bold, base.italic) | SIMULATED_FONTTYPE;
            list.push((name.to_string(), Style { kind, ..made }));
        }
    }
    list
}

/// The style of `list` for a LOGFONT's weight and slant: a bold one from
/// 600 on. In a list without it one of the same slant, else the first.
fn style_for(list: &[(String, Style)], weight: i32, italic: bool) -> Option<&(String, Style)> {
    let bold = |s: &Style| s.kind & BOLD_FONTTYPE != 0;
    let same = |(_, s): &&(String, Style)| (bold(s), s.italic) == (weight >= 600, italic);
    let slant = |(_, s): &&(String, Style)| s.italic == italic;
    list.iter()
        .find(same)
        .or_else(|| list.iter().find(slant))
        .or(list.first())
}

/// The sizes offered for `font`, within the limits.
fn sizes(font: Option<&ListedFont>, limits: Option<(i32, i32)>) -> Vec<i32> {
    let all = match font {
        Some(f) if !f.truetype => f.points.clone(),
        _ => SIZES.to_vec(),
    };
    all.into_iter()
        .filter(|&n| limits.is_none_or(|(min, max)| (min..=max).contains(&n)))
        .collect()
}

/// The size limits of the CHOOSEFONTA at `choose`, if it sets any.
fn limits(cpu: &mut Cpu, choose: u32) -> Option<(i32, i32)> {
    let flags = cpu.bus.guest_read_32(choose + C_FLAGS);
    let mut field = |at: u32| cpu.bus.guest_read_32(choose + at) as i32;
    (flags & CF_LIMITSIZE != 0).then(|| (field(C_SIZE_MIN), field(C_SIZE_MAX)))
}

/// Whether a size in tenths of a point is within limits in points, which a
/// program can set as far apart as an i32 goes.
fn within(tenths: i32, (min, max): (i32, i32)) -> bool {
    (min as i64 * 10..=max as i64 * 10).contains(&(tenths as i64))
}

/// A size as the user typed it, in tenths of a point; None if it is no
/// whole number. Windows takes spaces before it and a minus, and no space
/// after it.
fn tenths(size: &str) -> Option<i32> {
    let size = size.trim_start_matches(' ');
    let digits = size.strip_prefix('-').unwrap_or(size);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    size.parse::<i32>().ok()?.checked_mul(10)
}

/// lfHeight for a size in tenths of a point at 96 pixels an inch.
fn height(tenths: i32) -> i32 {
    let tenths = if tenths == 0 {
        DEFAULT_SIZE * 10
    } else {
        tenths
    };
    -gfx::mul_div(tenths, 96, 720)
}

/// ChooseFontA(cf).
pub fn choose_font(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let choose = args[0];
    if choose == 0 || !cpu.bus.guest_probe(choose, CF_SIZE as usize, true) {
        set_extended_error(cpu, CDERR_INITIALIZATION);
        return Some(0);
    }
    if cpu.bus.guest_read_32(choose) != CF_SIZE {
        set_extended_error(cpu, CDERR_STRUCTSIZE);
        return Some(0);
    }
    // Before the block is there: a page that is missing ends the call,
    // which then runs again from its start.
    let logfont = cpu.bus.guest_read_32(choose + C_LOGFONT);
    if logfont != 0 && !cpu.bus.guest_probe(logfont, LF_SIZE, true) {
        set_extended_error(cpu, CDERR_INITIALIZATION);
        return Some(0);
    }
    let Some(at) = kernel32(cpu, "GlobalAlloc", &[GPTR, block::SIZE]).filter(|&at| at != 0) else {
        set_extended_error(cpu, CDERR_MEMALLOCFAILURE);
        return Some(0);
    };
    cpu.bus.guest_write_32(at + block::CHOOSE, choose);
    start(cpu, at)
}

/// Start the dialog of the block at `at`, or give the error that keeps it
/// from starting.
fn start(cpu: &mut Cpu, at: u32) -> Option<u32> {
    let choose = cpu.bus.guest_read_32(at + block::CHOOSE);
    let win16 = cpu.bus.guest_read_32(at + block::CHOOSE16) != 0;
    let flags = cpu.bus.guest_read_32(choose + C_FLAGS);
    let hook = cpu.bus.guest_read_32(choose + C_HOOK);
    let logfont = cpu.bus.guest_read_32(choose + C_LOGFONT);
    let owner = cpu.bus.guest_read_32(choose + C_OWNER);
    set_extended_error(cpu, 0);
    let error = if flags & CF_ENABLEHOOK != 0 && hook == 0 {
        CDERR_NOHOOK
    } else if limits(cpu, choose).is_some_and(|(min, max)| max < min) {
        CFERR_MAXLESSTHANMIN
    } else {
        0
    };
    if win16 && error != CDERR_NOHOOK {
        let hooked = if flags & CF_ENABLEHOOK != 0 {
            CF_HOOKED_16
        } else {
            0
        };
        let flags = flags | CF_SHOWN_16 | hooked;
        cpu.bus.guest_write_32(choose + C_FLAGS, flags);
        write_back(cpu, at);
    }
    if error != 0 {
        set_extended_error(cpu, error);
        return finish(cpu, at, 0);
    }
    if flags & CF_TEMPLATES != 0 {
        cpu.bus.log_string(&format!(
            "[W32] ChooseFont: the program's template isn't used (flags {:08X})",
            flags
        ));
    }
    if flags & CF_ENABLEHOOK != 0 {
        let hook = if win16 {
            crate::win16::dialog_hook32(cpu, hook)
        } else {
            hook
        };
        cpu.bus.guest_write_32(at + block::HOOK, hook);
    }
    cpu.bus.guest_write_32(at + block::FLAGS, flags);
    if flags & CF_SELECTSCRIPT != 0 {
        // Kept from here on, since the dialog writes into the LOGFONTA. One
        // that isn't to start from counts as cleared: ANSI_CHARSET.
        let charset = match logfont {
            0 => 0,
            _ if flags & CF_INITTOLOGFONTSTRUCT == 0 => 0,
            _ => cpu.bus.guest_read_8(logfont + LF_CHARSET) as u32,
        };
        cpu.bus
            .guest_write_32(at + block::SCRIPT, charset | block::ONE_SCRIPT);
    }
    let mut o = Ops::new();
    if offered(cpu, at).is_empty() {
        let text = "There are no fonts installed.\n\
                    Open the Fonts folder from the Control Panel to install fonts.";
        if logfont != 0 && flags & CF_INITTOLOGFONTSTRUCT == 0 {
            let mut lf = [0u8; LF_SIZE];
            lf[..4].copy_from_slice(&height(0).to_le_bytes());
            lf[16..20].copy_from_slice(&400i32.to_le_bytes());
            cpu.bus.guest_write_bytes(logfont, &lf);
        }
        o.message_box(cpu, owner, text, "Fonts", MB_OK | MB_ICONASTERISK);
        o.then(T_NO_FONTS, &[at]);
        return o.run(cpu, 0, 0);
    }
    // COMDLG32 imports COMCTL32: map it in a program that doesn't, as
    // the file dialogs do.
    crate::win32::loader::map_builtin_named(cpu, "COMCTL32.DLL")?;
    o.write(B_TEMPLATE, &template(flags, win16));
    let target = user32::address_of(cpu, "DialogBoxIndirectParamA");
    o.call(
        target,
        &[
            Arg::V(DLL.base),
            Arg::S(B_TEMPLATE),
            Arg::V(owner),
            Arg::V(super::address_of("FontDlgProc")),
            Arg::V(at),
        ],
    );
    o.then(T_END, &[at]);
    o.run(cpu, 0, 0)
}

/// The dialog's template. The effects, Help and Apply are hidden and
/// disabled unless the flags ask for them. A 16-bit program's (`win16`) is
/// a little narrower in units, though its bold font makes it wider.
fn template(flags: u32, win16: bool) -> Vec<u32> {
    let style = DS_MODALFRAME | DS_3DLOOK | DS_CONTEXTHELP | WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let (width, size, button_at) = if win16 {
        (263, 27, 210)
    } else {
        (266, 32, 214)
    };
    let mut t = Template::new(style, (13, 54, width, 196), "Font");
    let v = WS_VISIBLE;
    let when = |flag: u32| if flags & flag != 0 { v } else { WS_DISABLED };
    let effects = when(CF_EFFECTS);
    let label = v | WS_GROUP;
    let lists = v | WS_TABSTOP | WS_VSCROLL | CBS_SIMPLE | CBS_HASSTRINGS | CBS_DISABLENOSCROLL;
    let owner_drawn = CBS_OWNERDRAWFIXED | CBS_HASSTRINGS;
    let fonts = lists | owner_drawn | CBS_AUTOHSCROLL | CBS_SORT;
    let off = if flags & CF_NOSCRIPTSEL != 0 {
        WS_DISABLED
    } else {
        0
    };
    let drop = CBS_DROPDOWNLIST | CBS_AUTOHSCROLL | owner_drawn | WS_VSCROLL | WS_TABSTOP;
    let button = WS_GROUP | WS_TABSTOP;
    let check = BS_AUTOCHECKBOX | WS_TABSTOP;
    // A 16-bit program's Underline is no tab stop.
    let underline = if win16 { BS_AUTOCHECKBOX } else { check };
    let group = BS_GROUPBOX | WS_GROUP;
    let centered = WS_GROUP | SS_CENTER | SS_NOPREFIX;
    #[rustfmt::skip]
    let items = [
        (label, (7, 7, 40, 9), STC_FONT, ATOM_STATIC, "&Font:"),
        (fonts, (7, 16, 98, 76), CMB_FONT, ATOM_COMBOBOX, ""),
        (label, (110, 7, 44, 9), STC_STYLE, ATOM_STATIC, "Font st&yle:"),
        (lists, (110, 16, 62, 76), CMB_STYLE, ATOM_COMBOBOX, ""),
        (label, (177, 7, 30, 9), STC_SIZE, ATOM_STATIC, "&Size:"),
        (lists | owner_drawn | CBS_SORT, (177, 16, size, 76), CMB_SIZE, ATOM_COMBOBOX, ""),
        (v | button | BS_DEFPUSHBUTTON, (button_at, 16, 45, 14), IDOK, ATOM_BUTTON, "OK"),
        (v | button, (button_at, 32, 45, 14), IDCANCEL, ATOM_BUTTON, "Cancel"),
        (when(CF_APPLY) | button, (button_at, 48, 45, 14), PSH_APPLY, ATOM_BUTTON, "&Apply"),
        (when(CF_SHOWHELP) | button, (button_at, 64, 45, 14), PSH_HELP, ATOM_BUTTON, "&Help"),
        (effects | group, (7, 97, 98, 72), GRP_EFFECTS, ATOM_BUTTON, "Effects"),
        (effects | check, (13, 110, 49, 10), CHX_STRIKEOUT, ATOM_BUTTON, "Stri&keout"),
        (effects | underline, (13, 123, 51, 10), CHX_UNDERLINE, ATOM_BUTTON, "&Underline"),
        (effects | WS_GROUP, (13, 136, 30, 9), STC_COLOR, ATOM_STATIC, "&Color:"),
        (effects | drop, (13, 146, 82, 100), CMB_COLOR, ATOM_COMBOBOX, ""),
        (v | group, (110, 97, 94, 43), GRP_SAMPLE, ATOM_BUTTON, "Sample"),
        (centered, (118, 111, 77, 23), STC_SAMPLE, ATOM_STATIC, "AaBbYyZz"),
        (v | SS_NOPREFIX, (7, 176, 196, 20), STC_DESCRIPTION, ATOM_STATIC, ""),
        (label, (110, 147, 30, 9), STC_SCRIPT, ATOM_STATIC, "Sc&ript:"),
        (v | off | drop, (110, 157, 94, 100), CMB_SCRIPT, ATOM_COMBOBOX, ""),
    ];
    for (style, rect, id, class, title) in items {
        t.item(style, rect, id, class, title);
    }
    t.words()
}

/// The dialog's procedure, "FontDlgProc": the hook first, then the
/// dialog's own handling if the hook returns 0.
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, msg, wp, lp] = args[..] else {
        return Some(0);
    };
    if msg == WM_INITDIALOG {
        if let Some(window) = user32::user(cpu).window_mut(hwnd) {
            window.props.push((BLOCK.to_string(), lp));
        }
        return init(cpu, hwnd, lp).run(cpu, hwnd, 1);
    }
    let Some(d) = Dlg::of(cpu, hwnd) else {
        return Some(0);
    };
    if d.hook != 0 {
        let mut o = Ops::new();
        o.call(d.hook, &[hwnd, msg, wp, lp].map(Arg::V));
        o.then(T_HOOKED, &[msg, wp, lp]);
        return o.run(cpu, hwnd, 0);
    }
    let (o, result) = own(cpu, hwnd, d, msg, wp, lp);
    o.run(cpu, hwnd, result)
}

// The continuations.
const T_END: u16 = FONT_FIRST;
const T_NO_FONTS: u16 = FONT_FIRST + 1;
const T_HOOKED: u16 = FONT_FIRST + 2;
const T_PAINT: u16 = FONT_FIRST + 3;

/// The continuations of the dialog's scripts.
pub fn then(cpu: &mut Cpu, id: u16, c: &mut Ctx) -> Vec<Op> {
    match id {
        T_END => {
            if c.last == u32::MAX {
                set_extended_error(cpu, CDERR_DIALOGFAILURE);
            }
            let result = finish(cpu, c.word(0), (c.last == 1) as u32).unwrap_or(0);
            vec![Op::Return(Arg::V(result))]
        }
        T_NO_FONTS => {
            set_extended_error(cpu, CFERR_NOFONTS);
            let result = finish(cpu, c.word(0), 0).unwrap_or(0);
            vec![Op::Return(Arg::V(result))]
        }
        T_HOOKED if c.last != 0 => vec![Op::Return(Arg::V(c.last))],
        T_HOOKED => {
            let Some(d) = Dlg::of(cpu, c.hwnd) else {
                return vec![Op::Return(Arg::V(0))];
            };
            let (mut o, result) = own(cpu, c.hwnd, d, c.word(0), c.word(1), c.word(2));
            o.ret(result);
            o.0
        }
        T_PAINT => {
            paint_sample(cpu, c.hwnd, c.last);
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// The dialog's own handling of a message: the ops to run, and what it
/// returns.
fn own(cpu: &mut Cpu, dlg: u32, mut d: Dlg, msg: u32, wp: u32, lp: u32) -> (Ops, u32) {
    let mut o = Ops::new();
    let result = match msg {
        WM_MEASUREITEM => measure_item(cpu, lp),
        WM_DRAWITEM => draw_item(cpu, lp, d.win16),
        WM_COMMAND => command(cpu, dlg, d, wp, &mut o),
        WM_PAINT => {
            let begin = user32::address_of(cpu, "BeginPaint");
            let end = user32::address_of(cpu, "EndPaint");
            let args = [Arg::V(dlg), Arg::S(B_TEXT2)];
            o.call(begin, &args).then(T_PAINT, &[]).call(end, &args);
            1
        }
        WM_CHOOSEFONT_GETLOGFONT => {
            let (to, size) = match lp {
                0 => (0, LF_SIZE),
                _ if d.win16 => (crate::win16::linear(cpu, lp), LF16_SIZE),
                _ => (lp, LF_SIZE),
            };
            if to != 0 && cpu.bus.guest_probe(to, size, true) {
                let chosen = Chosen::read(cpu, dlg, &d);
                d.set_missing(cpu, chosen.missing);
                let mut lf = chosen.logfont;
                if d.win16 {
                    lf = logfont16(&lf);
                }
                cpu.bus.guest_write_bytes(to, &lf);
                // With something not chosen the answer is 1 on Windows,
                // probably the dialog manager's to DM_SETDEFID, which has
                // the same number, as it is here.
                (chosen.missing == 0) as u32
            } else {
                1
            }
        }
        WM_CHOOSEFONT_SETLOGFONT => {
            set_logfont(cpu, dlg, &d, lp, &mut o);
            0
        }
        WM_CHOOSEFONT_SETFLAGS => {
            // lParam has the flags, not a pointer to a CHOOSEFONTA as the
            // documentation says, and the answer is the old ones.
            cpu.bus.guest_write_32(d.choose + C_FLAGS, lp);
            write_back(cpu, d.at);
            o.user(cpu, "SetWindowLongA", &[dlg, DWL_MSGRESULT, d.flags]);
            1
        }
        _ => 0,
    };
    (o, result)
}

/// WM_MEASUREITEM, also while the dialog is being made. The height of a
/// box's text area (item -1) is 2 pixels more than the rows' in the lists
/// that always show, 1 in the others.
fn measure_item(cpu: &mut Cpu, lp: u32) -> u32 {
    let id = cpu.bus.guest_read_32(lp + 4);
    let height = match cpu.bus.guest_read_32(lp + 8) {
        u32::MAX if matches!(id, CMB_FONT | CMB_SIZE) => ROW + 2,
        u32::MAX => ROW + 1,
        _ => ROW,
    };
    cpu.bus.guest_write_32(lp + 16, height);
    1
}

/// The text of the combo box `id`: that of the item selected, or else
/// what is in its edit.
fn chosen_text(cpu: &mut Cpu, dlg: u32, id: u32) -> String {
    let combo = item(cpu, dlg, id);
    match combobox::selected(cpu, combo) {
        Some((name, _)) => text(&name),
        None => text(&combobox::edit_text(cpu, combo)),
    }
}

fn chosen_data(cpu: &mut Cpu, dlg: u32, id: u32) -> Option<u32> {
    let combo = item(cpu, dlg, id);
    combobox::selected(cpu, combo).map(|(_, data)| data)
}

fn checked(cpu: &mut Cpu, dlg: u32, id: u32) -> bool {
    let check = item(cpu, dlg, id);
    user32::user(cpu)
        .window(check)
        .is_some_and(button::is_checked)
}

/// Fill the combo box `id` with `items` and their data, then select the
/// one of the text `pick`. One that isn't there is left as the edit's text
/// where there is an edit.
fn fill(cpu: &mut Cpu, o: &mut Ops, dlg: u32, id: u32, items: &[(String, u32)], pick: &str) {
    let combo = item(cpu, dlg, id);
    let send = user32::address_of(cpu, "SendMessageA");
    o.send(cpu, combo, CB_RESETCONTENT, 0, 0);
    // The fonts in the box's alphabetical order, and the others in the
    // order given: the size box sorts too, but as text.
    let (add, at) = match id {
        CMB_FONT => (CB_ADDSTRING, 0),
        _ => (CB_INSERTSTRING, u32::MAX),
    };
    for (name, data) in items {
        o.send_text(cpu, combo, add, at, name);
        let args = [
            Arg::V(combo),
            Arg::V(CB_SETITEMDATA),
            Arg::Last,
            Arg::V(*data),
        ];
        o.call(send, &args);
    }
    if items.iter().any(|(name, _)| name == pick) {
        o.send_text(cpu, combo, CB_FINDSTRINGEXACT, u32::MAX, pick);
        let args = [Arg::V(combo), Arg::V(CB_SETCURSEL), Arg::Last, Arg::V(0)];
        o.call(send, &args);
    } else if !matches!(id, CMB_COLOR | CMB_SCRIPT) {
        o.send_text(cpu, combo, WM_SETTEXT, 0, pick);
    }
}

/// Fill the lists that depend on the font chosen, with the style and the
/// size selected by their text and the script by its character set.
fn fill_for_font(
    cpu: &mut Cpu,
    o: &mut Ops,
    dlg: u32,
    d: &Dlg,
    (style, size, charset): (&str, &str, Option<u8>),
) {
    let font = d.font.as_ref();
    let list = styles(font, d.flags & CF_NOSIMULATIONS == 0);
    let shown = list.iter().find(|(name, _)| name == style);
    describe(cpu, o, dlg, d, shown.map(|&(_, s)| s));
    let list: Vec<_> = list.into_iter().map(|(n, s)| (n, s.to_data())).collect();
    fill(cpu, o, dlg, CMB_STYLE, &list, style);

    let limits = limits(cpu, d.choose);
    let list = sizes(font, limits);
    let list: Vec<_> = list.iter().map(|n| (n.to_string(), *n as u32)).collect();
    fill(cpu, o, dlg, CMB_SIZE, &list, size);

    // The script's box stays as it was opened without CF_NOSCRIPTSEL when
    // the program sets that later.
    if cpu.bus.guest_read_32(d.at + block::FLAGS) & CF_NOSCRIPTSEL != 0 {
        let none = [("(none)".to_string(), nls::DEFAULT_CHARSET as u32)];
        return fill(cpu, o, dlg, CMB_SCRIPT, &none, "");
    }
    // COMMDLG's keeps its scripts once WM_CHOOSEFONT_SETFLAGS has taken
    // its own flag away.
    if d.win16 && d.flags & CF_SHOWN_16 == 0 {
        return;
    }
    let sets: &[u8] = font.map_or(&[], |f| &f.charsets);
    let script = |&c: &u8| (script_name(c).to_string(), c as u32);
    let list: Vec<_> = sets.iter().map(script).collect();
    let kept = charset
        .filter(|c| sets.contains(c))
        .or(sets.first().copied());
    let pick = kept.map_or("", script_name);
    fill(cpu, o, dlg, CMB_SCRIPT, &list, pick);
    set_sample(cpu, o, dlg, kept);
}

/// The line under the lists. It tells how the font prints, for a program
/// that asks for the screen's fonts and the printer's (CF_BOTH).
fn describe(cpu: &mut Cpu, o: &mut Ops, dlg: u32, d: &Dlg, style: Option<Style>) {
    let text = match (&d.font, style) {
        _ if d.flags & CF_BOTH != CF_BOTH => "",
        (Some(_), Some(s)) if s.simulated => {
            "This font style is imitated for the display. The closest matching \
             style will be used for printing."
        }
        (Some(f), Some(_)) if f.truetype && d.win16 => {
            "This is a TrueType font. This same font will be used on both your \
             screen and your printer."
        }
        (Some(f), Some(_)) if f.truetype => {
            "This is a TrueType font. This same font will be used on both your \
             printer and your screen."
        }
        (Some(_), Some(_)) if d.win16 => {
            "This is a screen font. The closest matching printer font will be \
             used for printing."
        }
        (Some(_), Some(_)) => {
            "This is a screen font.  The closest matching printer font will be \
             used for printing."
        }
        _ => "",
    };
    let line = item(cpu, dlg, STC_DESCRIPTION);
    o.send_text(cpu, line, WM_SETTEXT, 0, text);
}

/// The sample's text for a script, in its character set's bytes.
fn sample_text(charset: u8) -> &'static [u8] {
    match charset {
        nls::HEBREW_CHARSET => b"AaBb\xF0\xF1\xF9\xFA",
        nls::ARABIC_CHARSET => b"AaBb\xDA\xE3\xE4\xCE\xD1\xE6\xDF\xE3",
        nls::GREEK_CHARSET => b"AaBb\xC1\xE1\xC2\xE2",
        nls::TURKISH_CHARSET => b"AaBb\xD0\xF0\xDE\xFE",
        nls::EASTEUROPE_CHARSET | nls::RUSSIAN_CHARSET => b"AaBb\xC1\xE1\xD4\xF4",
        nls::SYMBOL_CHARSET => b"Symbol",
        nls::OEM_CHARSET => b"AaBb\xF8\xF1\xFD",
        _ => b"AaBbYyZz",
    }
}

/// Give the sample the text for `charset`, or for no script.
fn set_sample(cpu: &Cpu, o: &mut Ops, dlg: u32, charset: Option<u8>) {
    let sample = sample_text(charset.unwrap_or(nls::ANSI_CHARSET));
    o.put(B_TEXT, sample, TEXT_SIZE);
    let target = user32::address_of(cpu, "SetDlgItemTextA");
    o.call(target, &[Arg::V(dlg), Arg::V(STC_SAMPLE), Arg::S(B_TEXT)]);
}

fn script_name(charset: u8) -> &'static str {
    match nls::charset(charset) {
        _ if charset == nls::OEM_CHARSET => "OEM/DOS",
        Some(c) => c.script,
        None => "Western",
    }
}

/// WM_INITDIALOG: the lists, with what the program's structures choose;
/// then the hook's WM_INITDIALOG, with the CHOOSEFONTA.
fn init(cpu: &mut Cpu, dlg: u32, at: u32) -> Ops {
    let mut o = Ops::new();
    let mut d = Dlg::read(cpu, at);
    let logfont = cpu.bus.guest_read_32(d.choose + C_LOGFONT);
    let mut lf = vec![0u8; LF_SIZE];
    let given = d.flags & CF_INITTOLOGFONTSTRUCT != 0;
    if given && logfont != 0 {
        cpu.bus.guest_read_bytes(logfont, &mut lf);
    }
    let word = |at: usize| i32::from_le_bytes([lf[at], lf[at + 1], lf[at + 2], lf[at + 3]]);
    let (lf_height, weight, italic) = (word(0), word(16), lf[20] != 0);

    let fonts = offered(cpu, at);
    let list: Vec<_> = fonts
        .iter()
        .map(|f| (f.name.clone(), f.truetype as u32))
        .collect();
    let end = lf[28..].iter().position(|&b| b == 0).unwrap_or(32);
    let font = if d.flags & CF_NOFACESEL != 0 {
        None
    } else {
        named(&fonts, &lf[28..28 + end])
    };
    d.set_font(cpu, font);
    let name = d.font.as_ref().map_or(String::new(), |f| f.name.clone());
    fill(cpu, &mut o, dlg, CMB_FONT, &list, &name);

    let list = styles(d.font.as_ref(), d.flags & CF_NOSIMULATIONS == 0);
    let style_at = cpu.bus.guest_read_32(d.choose + C_STYLE);
    let by_name = if d.flags & CF_USESTYLE != 0 && style_at != 0 {
        user32::string_at(cpu, style_at)
    } else {
        None
    };
    let style = match by_name {
        _ if d.flags & CF_NOSTYLESEL != 0 => String::new(),
        // As the list has it, whatever its case; none for one that isn't
        // there.
        Some(name) => {
            let named = list.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name));
            if let Some((_, style)) = named {
                d.keep_style(cpu, style.weight, style.slant());
            }
            named.map_or(String::new(), |(n, _)| n.clone())
        }
        None => {
            let found = style_for(&list, weight, italic);
            found.map_or(String::new(), |(name, _)| name.clone())
        }
    };
    if !given {
        // What the dialog shows goes into the LOGFONT at once, and stays
        // there after Cancel.
        let shown = list.iter().find(|(name, _)| *name == style);
        let weight = shown.map_or(400, |(_, s)| s.weight);
        lf[..4].copy_from_slice(&height(0).to_le_bytes());
        lf[16..20].copy_from_slice(&weight.to_le_bytes());
        lf[20] = shown.is_some_and(|(_, s)| s.italic) as u8;
        if logfont != 0 {
            cpu.bus.guest_write_bytes(logfont, &lf);
            write_back(cpu, at);
        }
    }
    let size = match lf_height {
        _ if d.flags & CF_NOSIZESEL != 0 => String::new(),
        0 if given => String::new(),
        0 => DEFAULT_SIZE.to_string(),
        h => gfx::mul_div(h.saturating_abs(), 72, 96).to_string(),
    };
    let charset = given.then_some(lf[23]);
    fill_for_font(cpu, &mut o, dlg, &d, (&style, &size, charset));
    for (id, on) in [(CHX_UNDERLINE, lf[21]), (CHX_STRIKEOUT, lf[22])] {
        if on != 0 && d.flags & CF_EFFECTS != 0 {
            o.user(cpu, "CheckDlgButton", &[dlg, id, 1]);
        }
    }
    if d.flags & CF_EFFECTS != 0 {
        let color = cpu.bus.guest_read_32(d.choose + C_COLOR);
        let list: Vec<_> = COLORS.iter().map(|&(n, c)| (n.to_string(), c)).collect();
        let found = COLORS.iter().find(|&&(_, c)| c == color);
        let pick = found.map_or("Black", |&(name, _)| name);
        fill(cpu, &mut o, dlg, CMB_COLOR, &list, pick);
    }
    if d.hook != 0 {
        let choose = program_choose(cpu, &d);
        o.call(d.hook, &[dlg, WM_INITDIALOG, 0, choose].map(Arg::V));
        o.0.push(Op::Return(Arg::Last));
    }
    o
}

/// The address of the program's structure as the program has it: a 16-bit
/// program's far pointer.
fn program_choose(cpu: &mut Cpu, d: &Dlg) -> u32 {
    match cpu.bus.guest_read_32(d.at + block::CHOOSE16) {
        0 => d.choose,
        far => far,
    }
}

/// What the dialog's controls say.
struct Chosen {
    logfont: Vec<u8>,
    /// The size in tenths of a point, None for one that is no number.
    points: Option<i32>,
    /// nFontType.
    kind: u32,
    /// CF_NOFACESEL, CF_NOSTYLESEL and CF_NOSIZESEL, for what isn't
    /// chosen.
    missing: u32,
}

impl Chosen {
    fn read(cpu: &mut Cpu, dlg: u32, d: &Dlg) -> Chosen {
        let font = d.font.as_ref();
        let mut missing = 0;
        if chosen_data(cpu, dlg, CMB_FONT).is_none() {
            missing |= CF_NOFACESEL;
        }
        let data = chosen_data(cpu, dlg, CMB_STYLE);
        if data.is_none() {
            missing |= CF_NOSTYLESEL;
        }
        // With none selected the font's first, but for COMMDLG's.
        let style = match data {
            Some(data) => Style::of_data(data),
            None if d.win16 => Style::REGULAR,
            None => styles(font, d.flags & CF_NOSIMULATIONS == 0)
                .first()
                .map_or(Style::REGULAR, |&(_, s)| s),
        };
        let size = chosen_text(cpu, dlg, CMB_SIZE);
        let points = if size.is_empty() {
            missing |= CF_NOSIZESEL;
            Some(DEFAULT_SIZE * 10)
        } else {
            tenths(&size)
        };
        if matches!(points, None | Some(0)) {
            missing |= CF_NOSIZESEL;
        }
        let height = height(points.unwrap_or(0));
        let charset = match chosen_data(cpu, dlg, CMB_SCRIPT) {
            _ if font.is_some() && d.flags & CF_NOSCRIPTSEL != 0 => nls::DEFAULT_CHARSET,
            Some(charset) if font.is_some() => charset as u8,
            // What the program gave.
            _ => match d.logfont(cpu) {
                0 => 0,
                logfont => cpu.bus.guest_read_8(logfont + LF_CHARSET),
            },
        };
        let pitch = font.map_or(0, |f| f.pitch_family);
        let mut lf = font::logfont(height, 0, style.weight, charset, pitch, "");
        let mut face = font.map_or(Vec::new(), |f| bytes(&f.name));
        let unknown = d.win16 && missing & CF_NOSTYLESEL != 0;
        if unknown {
            // Windows 98's COMMDLG has no font of an unknown style, only the
            // name in the box.
            face = bytes(&chosen_text(cpu, dlg, CMB_FONT));
        }
        face.truncate(LF_FACESIZE - 1);
        lf[28..28 + face.len()].copy_from_slice(&face);
        lf[20] = style.slant();
        lf[21] = checked(cpu, dlg, CHX_UNDERLINE) as u8;
        lf[22] = checked(cpu, dlg, CHX_STRIKEOUT) as u8;
        let mut kind = style.kind;
        if let Some(f) = font {
            // The precisions and the quality GDI lists such a font with.
            lf[24..27].copy_from_slice(if f.truetype { &[3, 2, 1] } else { &[1, 2, 1] });
            kind |= if f.truetype {
                TRUETYPE_FONTTYPE
            } else {
                RASTER_FONTTYPE
            };
            kind |= if d.flags & CF_SCREENFONTS != 0 {
                SCREEN_FONTTYPE
            } else {
                PRINTER_FONTTYPE
            };
        }
        if unknown {
            lf[24..28].fill(0);
            kind = SIMULATED_FONTTYPE | SCREEN_FONTTYPE;
        }
        Chosen {
            logfont: lf,
            points,
            kind,
            missing,
        }
    }
}

/// WM_COMMAND: a choice, or a button.
fn command(cpu: &mut Cpu, dlg: u32, mut d: Dlg, wp: u32, o: &mut Ops) -> u32 {
    let (id, code) = (wp & 0xFFFF, wp >> 16);
    match (id, code) {
        (IDOK, _) => ok(cpu, dlg, &mut d, o),
        // The dialog fails, though a 16-bit program gets no error for it.
        (IDABORT, _) => {
            let result = if d.win16 { 0 } else { u32::MAX };
            o.user(cpu, "EndDialog", &[dlg, result]);
        }
        (IDCANCEL, _) => {
            o.user(cpu, "EndDialog", &[dlg, 0]);
        }
        (PSH_HELP, _) => {
            let help = user32::class::atom(user32::user(cpu), "commdlg_help") as u32;
            let owner = cpu.bus.guest_read_32(d.choose + C_OWNER);
            if owner != 0 {
                let choose = program_choose(cpu, &d);
                o.send(cpu, owner, help, dlg, choose);
            }
        }
        (CMB_FONT, CBN_SELCHANGE) => font_chosen(cpu, dlg, &mut d, o),
        (CMB_FONT | CMB_STYLE | CMB_SIZE, CBN_EDITCHANGE) => {
            // What is typed chooses the item it names.
            // But for the size in a 16-bit program's dialog, on Windows 98.
            let combo = item(cpu, dlg, id);
            let typed = combobox::edit_text(cpu, combo);
            let same = |cpu: &mut Cpu, i: i32| {
                combobox::item(cpu, combo, i).map(|(t, _)| t.eq_ignore_ascii_case(&typed))
            };
            let mut index = if d.win16 && id == CMB_SIZE {
                i32::MAX
            } else {
                0
            };
            while same(cpu, index) == Some(false) {
                index += 1;
            }
            if let Some((name, _)) = combobox::item(cpu, combo, index) {
                let end = typed.len() as u32;
                o.send(cpu, combo, CB_SETCURSEL, index as u32, 0);
                o.send(cpu, combo, CB_SETEDITSEL, 0, end | end << 16);
                if id == CMB_FONT {
                    let fonts = offered(cpu, d.at);
                    d.set_font(cpu, named(&fonts, &name));
                    refill(cpu, dlg, &d, o);
                }
            }
            show_sample(cpu, dlg, &d);
        }
        (CMB_SCRIPT, CBN_SELCHANGE) => {
            let charset = chosen_data(cpu, dlg, CMB_SCRIPT).map(|c| c as u8);
            set_sample(cpu, o, dlg, charset);
            show_sample(cpu, dlg, &d);
        }
        (CMB_STYLE, CBN_SELCHANGE) => {
            let style = chosen_data(cpu, dlg, CMB_STYLE).map(Style::of_data);
            if let Some(style) = style {
                d.keep_style(cpu, style.weight, style.slant());
                let missing = d.flags & (CF_NOFACESEL | CF_NOSIZESEL);
                d.set_missing(cpu, missing);
            }
            describe(cpu, o, dlg, &d, style);
            show_sample(cpu, dlg, &d);
        }
        (CMB_SIZE | CMB_COLOR, CBN_SELCHANGE) | (CHX_STRIKEOUT | CHX_UNDERLINE, 0) => {
            show_sample(cpu, dlg, &d)
        }
        _ => return 0,
    }
    1
}

/// The font selected in the list is the one chosen.
fn font_chosen(cpu: &mut Cpu, dlg: u32, d: &mut Dlg, o: &mut Ops) {
    let name = chosen_text(cpu, dlg, CMB_FONT);
    let fonts = offered(cpu, d.at);
    if let Some(font) = named(&fonts, &bytes(&name)) {
        d.set_font(cpu, Some(font));
        refill(cpu, dlg, d, o);
    }
    show_sample(cpu, dlg, d);
}

/// Fill the other lists for the font chosen: the size and the script stay,
/// and the style is the one the program's LOGFONTA asks for, where the
/// style chosen last is, not a style only typed. With CF_NOSTYLESEL none is
/// selected.
fn refill(cpu: &mut Cpu, dlg: u32, d: &Dlg, o: &mut Ops) {
    let logfont = d.logfont(cpu);
    let style = if d.flags & CF_NOSTYLESEL != 0 {
        String::new()
    } else {
        let (weight, italic) = if logfont != 0 {
            let weight = cpu.bus.guest_read_32(logfont + LF_WEIGHT) as i32;
            (weight, cpu.bus.guest_read_8(logfont + LF_ITALIC) != 0)
        } else {
            let shown = chosen_data(cpu, dlg, CMB_STYLE);
            let shown = shown.map_or(Style::REGULAR, Style::of_data);
            (shown.weight, shown.italic)
        };
        let list = styles(d.font.as_ref(), d.flags & CF_NOSIMULATIONS == 0);
        let found = style_for(&list, weight, italic);
        found.map_or(String::new(), |(name, _)| name.clone())
    };
    let size = chosen_text(cpu, dlg, CMB_SIZE);
    let charset = chosen_data(cpu, dlg, CMB_SCRIPT).map(|c| c as u8);
    fill_for_font(cpu, o, dlg, d, (&style, &size, charset));
}

/// Have the sample painted again.
fn show_sample(cpu: &mut Cpu, dlg: u32, d: &Dlg) {
    let place = item(cpu, dlg, STC_SAMPLE);
    let r = rect_in(cpu, place, dlg);
    let at = d.at + block::RECT;
    for (i, v) in [r.left, r.top, r.right, r.bottom].into_iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, v as u32);
    }
    user32::paint::invalidate_rect(cpu, &[dlg, at, 1]);
}

/// OK: refuse a size that is no number or outside the limits, then write
/// what is chosen into the program's structures, refuse a font or a style
/// that isn't there if the program asks for that, and end the dialog.
fn ok(cpu: &mut Cpu, dlg: u32, d: &mut Dlg, o: &mut Ops) {
    // Refuse what is in the box `id`, which then gets the focus.
    let mut refuse = |cpu: &mut Cpu, id: u32, text: &str| {
        o.message_box(cpu, dlg, text, "Font", MB_OK | MB_ICONASTERISK);
        let combo = item(cpu, dlg, id);
        o.user(cpu, "SetFocus", &[combo]);
    };
    let chosen = Chosen::read(cpu, dlg, d);
    let Some(points) = chosen.points else {
        return refuse(cpu, CMB_SIZE, "Size must be a number.");
    };
    if let Some((min, max)) = limits(cpu, d.choose)
        && !within(points, (min, max))
    {
        let text = format!("Size must be between {min} and {max} points.");
        return refuse(cpu, CMB_SIZE, &text);
    }
    let logfont = cpu.bus.guest_read_32(d.choose + C_LOGFONT);
    if logfont != 0 {
        cpu.bus.guest_write_bytes(logfont, &chosen.logfont);
    }
    cpu.bus.guest_write_32(d.choose + C_POINTS, points as u32);
    let flags = d.set_missing(cpu, chosen.missing);
    if flags & CF_FORCEFONTEXIST != 0 {
        let how = if d.win16 { "Click" } else { "Choose" };
        if flags & CF_NOFACESEL != 0 {
            let text = "There is no font with that name.";
            return refuse(
                cpu,
                CMB_FONT,
                &format!("{text}\n{how} a font from the list of fonts."),
            );
        }
        if flags & CF_NOSTYLESEL != 0 {
            let text = "This font is not available in that style.";
            return refuse(
                cpu,
                CMB_STYLE,
                &format!("{text}\n{how} a style from the list of styles."),
            );
        }
    }
    cpu.bus
        .guest_write_16(d.choose + C_TYPE, chosen.kind as u16);
    if flags & CF_EFFECTS != 0 {
        // None if the flag was set after the start, with no colors listed.
        let color = chosen_data(cpu, dlg, CMB_COLOR).unwrap_or(u32::MAX);
        cpu.bus.guest_write_32(d.choose + C_COLOR, color);
    }
    let style = cpu.bus.guest_read_32(d.choose + C_STYLE);
    if flags & CF_USESTYLE != 0 && style != 0 {
        let name = bytes(&chosen_text(cpu, dlg, CMB_STYLE));
        write_string(cpu, style, &name, LF_FACESIZE as u32);
    }
    o.user(cpu, "EndDialog", &[dlg, 1]);
}

/// WM_DRAWITEM: a row of a list, its DRAWITEMSTRUCT at `lp`: the mark of
/// a TrueType font or the color before the text.
fn draw_item(cpu: &mut Cpu, lp: u32, win16: bool) -> u32 {
    let word = |cpu: &mut Cpu, i: u32| cpu.bus.guest_read_32(lp + 4 * i);
    let (id, index) = (word(cpu, 1), word(cpu, 2) as i32);
    let (state, combo, hdc) = (word(cpu, 4), word(cpu, 5), word(cpu, 6));
    let r = Rect::read(cpu, lp + 28);
    let (back, front) = if state & ODS_SELECTED != 0 {
        (gfx::COLOR_HIGHLIGHT, gfx::COLOR_HIGHLIGHTTEXT)
    } else {
        (gfx::COLOR_WINDOW, gfx::COLOR_WINDOWTEXT)
    };
    gfx::fill_sys(cpu, hdc, r, back);
    let Some((name, data)) = combobox::item(cpu, combo, index) else {
        return 1;
    };
    let indent = match id {
        CMB_FONT => {
            if data != 0 {
                truetype_mark(cpu, hdc, r.left + 3, r.top, win16);
            }
            20
        }
        CMB_COLOR => {
            let swatch = Rect::new(r.left + 2, r.top + 1, r.left + 26, r.bottom - 1);
            gfx::fill_rgb(cpu, hdc, swatch, data);
            let black = gfx::stock(cpu, BLACK_BRUSH);
            gfx::frame(cpu, hdc, swatch, black);
            28
        }
        _ => 2,
    };
    gfx::set_bk_mode(cpu, hdc, TRANSPARENT);
    let color = gfx::sys_color(cpu, front);
    gfx::set_text_color(cpu, hdc, color);
    let mut rest = Rect::new(r.left + indent, r.top, r.right, r.bottom);
    let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
    gfx::draw_text(cpu, hdc, &name, &mut rest, flags);
    if state & ODS_FOCUS != 0 {
        gfx::focus_rect(cpu, hdc, r);
    }
    1
}

const BLACK_BRUSH: u32 = 4;
const TRANSPARENT: u32 = 1;
const DT_CENTER: u32 = 0x0001;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0020;
const DT_NOPREFIX: u32 = 0x0800;
const EDGE_SUNKEN: u32 = 0x000A;
const BF_RECT: u32 = 0x000F;

/// The mark of a TrueType font: two letters T, one over the other, gray
/// and black in a 16-bit program's dialog.
fn truetype_mark(cpu: &mut Cpu, hdc: u32, x: i32, y: i32, win16: bool) {
    let (back, front) = if win16 {
        (0x80_8080, 0x00_0000)
    } else {
        (0x80_8000, 0x80_0080)
    };
    for (dx, dy, color) in [(0, 0, back), (4, 3, front)] {
        for (l, t, w, h) in [
            (0, 0, 8, 1),
            (0, 1, 1, 2),
            (7, 1, 1, 2),
            (3, 1, 2, 7),
            (2, 8, 4, 1),
        ] {
            let part = Rect::sized(x + dx + l, y + dy + t, w, h);
            gfx::fill_rgb(cpu, hdc, part, color);
        }
    }
}

/// WM_CHOOSEFONT_SETLOGFONT: only the style follows the LOGFONTA at `lp`,
/// not the font, the size or the effects. COMMDLG's does nothing.
fn set_logfont(cpu: &mut Cpu, dlg: u32, d: &Dlg, lp: u32, o: &mut Ops) {
    if d.win16 || lp == 0 || !cpu.bus.guest_probe(lp, LF_SIZE, false) {
        return;
    }
    let weight = cpu.bus.guest_read_32(lp + LF_WEIGHT) as i32;
    let italic = cpu.bus.guest_read_8(lp + LF_ITALIC);
    d.keep_style(cpu, weight, italic);
    let list = styles(d.font.as_ref(), d.flags & CF_NOSIMULATIONS == 0);
    if let Some((name, style)) = style_for(&list, weight, italic != 0) {
        let combo = item(cpu, dlg, CMB_STYLE);
        o.send_text(cpu, combo, CB_SELECTSTRING, u32::MAX, name);
        describe(cpu, o, dlg, d, Some(*style));
        show_sample(cpu, dlg, d);
    }
}

/// Paint the sample in the font chosen: its text in the color chosen, in a
/// sunken frame.
fn paint_sample(cpu: &mut Cpu, dlg: u32, hdc: u32) {
    let Some(d) = Dlg::of(cpu, dlg) else {
        return;
    };
    let place = item(cpu, dlg, STC_SAMPLE);
    let r = rect_in(cpu, place, dlg);
    let mut inside = gfx::edge(cpu, hdc, r, EDGE_SUNKEN, BF_RECT);
    if d.font.is_none() {
        return;
    }
    let chosen = Chosen::read(cpu, dlg, &d);
    let sample = sample_text(chosen.logfont[23]);
    let at = d.at + block::LOGFONT;
    cpu.bus.guest_write_bytes(at, &chosen.logfont);
    let font = font::create_font_indirect(cpu, &[at]).unwrap_or(0);
    let old = gfx::select(cpu, hdc, font);
    let color = if d.flags & CF_EFFECTS != 0 {
        chosen_data(cpu, dlg, CMB_COLOR)
    } else {
        None
    };
    let color = color.unwrap_or_else(|| gfx::sys_color(cpu, gfx::COLOR_WINDOWTEXT));
    gfx::set_text_color(cpu, hdc, color);
    gfx::set_bk_mode(cpu, hdc, TRANSPARENT);
    let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    gfx::draw_text(cpu, hdc, sample, &mut inside, flags);
    gfx::select(cpu, hdc, old);
    crate::win32::gdi32::delete_object(cpu, &[font]);
}

// Windows 3.1's CHOOSEFONT: 46 bytes, packed.
const CF16_SIZE: u32 = 46;
const C16_OWNER: u32 = 4;
const C16_LOGFONT: u32 = 8;
const C16_POINTS: u32 = 12;
const C16_FLAGS: u32 = 14;
const C16_COLOR: u32 = 18;
const C16_HOOK: u32 = 26;
const C16_STYLE: u32 = 36;
const C16_TYPE: u32 = 40;
const C16_SIZE_MIN: u32 = 42;
const C16_SIZE_MAX: u32 = 44;
/// Its LOGFONT's size: five words, then a LOGFONTA's bytes and name.
const LF16_SIZE: usize = 50;

/// COMMDLG's ChooseFont(cf16), the CHOOSEFONT at `cf16` (a far pointer): the
/// dialog of a CHOOSEFONTA made of it, whose answers go back into it
/// (`finish`).
pub fn choose_font16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let cf16 = if args[0] == 0 {
        0
    } else {
        crate::win16::linear(cpu, args[0])
    };
    if cf16 == 0 || !cpu.bus.guest_probe(cf16, CF16_SIZE as usize, true) {
        set_extended_error(cpu, CDERR_INITIALIZATION);
        return Some(0);
    }
    if cpu.bus.guest_read_32(cf16) != CF16_SIZE {
        set_extended_error(cpu, CDERR_STRUCTSIZE);
        return Some(0);
    }
    // Before the block is there, as in `choose_font`.
    let lf16 = far(cpu, cf16 + C16_LOGFONT);
    let given = lf16 != 0 && cpu.bus.guest_probe(lf16, LF16_SIZE, true);
    if cpu.bus.guest_faulted() {
        return Some(0);
    }
    let Some(at) = kernel32(cpu, "GlobalAlloc", &[GPTR, block::SIZE]).filter(|&at| at != 0) else {
        set_extended_error(cpu, CDERR_MEMALLOCFAILURE);
        return Some(0);
    };
    let choose = at + block::OWN_CHOOSE;
    let logfont = if given {
        let mut b = [0u8; LF16_SIZE];
        cpu.bus.guest_read_bytes(lf16, &mut b);
        cpu.bus
            .guest_write_bytes(at + block::OWN_LOGFONT, &logfont32(&b));
        at + block::OWN_LOGFONT
    } else {
        0
    };
    let word = |cpu: &mut Cpu, at: u32| cpu.bus.guest_read_16(cf16 + at) as i16 as i32 as u32;
    let fields = [
        (0, CF_SIZE),
        (C_OWNER, word(cpu, C16_OWNER) & 0xFFFF),
        (C_LOGFONT, logfont),
        (C_FLAGS, cpu.bus.guest_read_32(cf16 + C16_FLAGS)),
        (C_COLOR, cpu.bus.guest_read_32(cf16 + C16_COLOR)),
        (C_HOOK, cpu.bus.guest_read_32(cf16 + C16_HOOK)),
        (C_STYLE, far(cpu, cf16 + C16_STYLE)),
        (C_SIZE_MIN, word(cpu, C16_SIZE_MIN)),
        (C_SIZE_MAX, word(cpu, C16_SIZE_MAX)),
        (C_POINTS, word(cpu, C16_POINTS)),
        (C_TYPE, word(cpu, C16_TYPE) & 0xFFFF),
    ];
    for (field, v) in fields {
        cpu.bus.guest_write_32(choose + field, v);
    }
    cpu.bus.guest_write_32(at + block::CHOOSE, choose);
    cpu.bus.guest_write_32(at + block::CHOOSE16, args[0]);
    start(cpu, at)
}

/// The flat address of the far pointer at `at`.
fn far(cpu: &mut Cpu, at: u32) -> u32 {
    let pointer = cpu.bus.guest_read_32(at);
    if pointer == 0 {
        0
    } else {
        crate::win16::linear(cpu, pointer)
    }
}

/// A LOGFONTA of a 16-bit LOGFONT.
fn logfont32(b: &[u8; LF16_SIZE]) -> Vec<u8> {
    let mut lf = Vec::with_capacity(LF_SIZE);
    for w in b[..10].chunks(2) {
        lf.extend_from_slice(&(i16::from_le_bytes([w[0], w[1]]) as i32).to_le_bytes());
    }
    lf.extend_from_slice(&b[10..]);
    lf
}

/// A 16-bit LOGFONT of a LOGFONTA.
fn logfont16(b: &[u8]) -> Vec<u8> {
    let mut lf = Vec::with_capacity(LF16_SIZE);
    for w in b[..20].chunks(4) {
        lf.extend_from_slice(&w[..2]);
    }
    lf.extend_from_slice(&b[20..LF_SIZE]);
    lf
}

/// Write what the dialog has changed back into a 16-bit program's
/// structures. Nothing to do for a Win32 program, whose own it uses.
fn write_back(cpu: &mut Cpu, at: u32) {
    let cf16 = far(cpu, at + block::CHOOSE16);
    if cf16 == 0 {
        return;
    }
    let choose = cpu.bus.guest_read_32(at + block::CHOOSE);
    let logfont = cpu.bus.guest_read_32(choose + C_LOGFONT);
    let lf16 = far(cpu, cf16 + C16_LOGFONT);
    if logfont != 0 && lf16 != 0 {
        let mut b = [0u8; LF_SIZE];
        cpu.bus.guest_read_bytes(logfont, &mut b);
        cpu.bus.guest_write_bytes(lf16, &logfont16(&b));
    }
    for (from, to) in [(C_FLAGS, C16_FLAGS), (C_COLOR, C16_COLOR)] {
        let v = cpu.bus.guest_read_32(choose + from);
        cpu.bus.guest_write_32(cf16 + to, v);
    }
    for (from, to) in [(C_POINTS, C16_POINTS), (C_TYPE, C16_TYPE)] {
        let v = cpu.bus.guest_read_16(choose + from);
        cpu.bus.guest_write_16(cf16 + to, v);
    }
}

/// The dialog of the block at `at` is over, or didn't start: what it wrote
/// goes back into a 16-bit program's structures, and the block goes. Its
/// result, `result`.
fn finish(cpu: &mut Cpu, at: u32, result: u32) -> Option<u32> {
    write_back(cpu, at);
    kernel32(cpu, "GlobalFree", &[at])?;
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font of the styles given by their name, weight and slant, bold
    /// where the name says so.
    fn font(styles: &[(&str, i32, bool)], points: &[i32]) -> ListedFont {
        ListedFont {
            name: "Face".into(),
            truetype: points.is_empty(),
            pitch_family: 0,
            styles: styles
                .iter()
                .map(|&(name, weight, italic)| ListedStyle {
                    name: name.to_string(),
                    weight,
                    bold: name.starts_with("Bold"),
                    italic,
                })
                .collect(),
            charsets: vec![0],
            points: points.to_vec(),
        }
    }

    /// nFontType's style bits as Windows 98 gives them
    /// (fixtures/probe-font-dialog): A7xx for MS Sans Serif in Bold Italic,
    /// A3xx for System, which is bold itself and has no Regular.
    #[test]
    fn a_font_without_a_style_gets_a_simulated_one() {
        let kinds = |f: &ListedFont| -> Vec<(String, u32)> {
            styles(Some(f), true)
                .into_iter()
                .map(|(n, s)| (n, s.kind))
                .collect()
        };
        let named = |list: &[(&str, u32)]| -> Vec<(String, u32)> {
            list.iter().map(|&(n, k)| (n.to_string(), k)).collect()
        };
        let sans = font(&[("Regular", 400, false)], &[8, 10]);
        let four = [
            ("Regular", 0x0400),
            ("Italic", 0x8600),
            ("Bold", 0x8500),
            ("Bold Italic", 0x8700),
        ];
        assert_eq!(kinds(&sans), named(&four));
        let system = font(&[("Bold", 700, false)], &[10]);
        assert_eq!(
            kinds(&system),
            named(&[("Bold", 0x0100), ("Bold Italic", 0x8300)])
        );
        assert_eq!(styles(Some(&system), false).len(), 1);
        // System after Arial in Italic, as in "Italic, then System" there.
        let list = styles(Some(&system), true);
        assert_eq!(style_for(&list, 400, true).unwrap().0, "Bold Italic");
    }

    /// Arial Black is a Regular of the weight 900: Windows 98 lists the
    /// four styles for it and gives A7xx for its Bold Italic
    /// (fixtures/probe-font-dialog). A weight picks its style as for any
    /// other font, and Regular gives 400.
    #[test]
    fn a_heavy_regular_font_is_no_bold_one() {
        let list = styles(Some(&font(&[("Regular", 900, false)], &[])), true);
        let names: Vec<_> = list.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Regular", "Italic", "Bold", "Bold Italic"]);
        assert_eq!(list[3].1.kind, 0x8700);
        let found = |weight, italic| style_for(&list, weight, italic).unwrap().0.as_str();
        assert_eq!(found(900, false), "Bold");
        assert_eq!(found(500, false), "Regular");
        assert_eq!(list[0].1.weight, 400);
        assert_eq!(found(700, true), "Bold Italic");
        assert_eq!(found(0, false), "Regular");
        assert_eq!(found(600, false), "Bold");
    }

    #[test]
    fn a_style_survives_as_its_items_data() {
        for (_, style) in styles(None, true) {
            assert_eq!(Style::of_data(style.to_data()), style);
        }
    }

    /// lfHeight and iPointSize for sizes typed, as Windows 98 has them.
    #[test]
    fn a_typed_size_becomes_a_height() {
        assert_eq!(tenths("13").map(|t| (t, height(t))), Some((130, -17)));
        assert_eq!(tenths("1639").map(|t| (t, height(t))), Some((16390, -2185)));
        assert_eq!(tenths("0").map(|t| (t, height(t))), Some((0, -13)));
        assert_eq!(tenths("x"), None);
        assert_eq!(tenths("10.5"), None);
        assert_eq!(tenths(" 12"), Some(120));
        assert_eq!(tenths("13 "), None);
        assert_eq!(tenths("-5").map(|t| (t, height(t))), Some((-50, 7)));
    }

    #[test]
    fn the_limits_leave_only_sizes_within_them() {
        assert_eq!(sizes(None, Some((10, 14))), [10, 11, 12, 14]);
        assert!(within(100, (10, 14)) && within(140, (10, 14)));
        assert!(!within(90, (10, 14)) && !within(150, (10, 14)));
        // "No limit", as large as the field holds.
        assert!(within(120, (0, i32::MAX)));
    }
}
