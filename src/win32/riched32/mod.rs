//! RICHED32.DLL, Rich Edit 1.0, as Windows 98 SE has it (4.00.834.839):
//! loading it registers the "RICHEDIT" window class in the process, and
//! freeing it takes the class out again. Windows' DLL exports no
//! functions.
//!
//! RICHED20.DLL, Rich Edit 2.0 (5.0.152.0 in Windows 98 SE), does the
//! same for "RichEdit20A" and "RichEdit20W", with the same control here.
//! On Windows 9x the DLL registers "RichEdit20W" through RegisterClassA,
//! as USER32 there has no Unicode classes, so a program finds both
//! names with GetClassInfoExA (Unreal's windowing code asks for
//! "RichEdit20W"). Windows' DLL exports CreateTextServices and the IIDs
//! of the text services' interfaces, which programs use to host the
//! control without a window and which this one doesn't have.
//!
//! The control is USER32's edit control (`controls::edit`) with what Rich
//! Edit adds on top that programs use to show a document:
//!
//! - EM_STREAMIN reads the text from the program's EDITSTREAM callback,
//!   as RTF (`rtf`, which keeps the text and its character formats and
//!   drops those of its paragraphs) or as plain text, in place of all of
//!   it or of the selection.
//! - EM_STREAMOUT gives the program's callback the plain text, all of it or
//!   the selection. Dark Side of the Moon reads a saved game's name with
//!   it. RTF isn't written: SF_RTF gives nothing.
//! - EM_SETBKGNDCOLOR sets the background color. A rich edit control
//!   paints its background itself and sends no WM_CTLCOLOR* message.
//! - EM_EXLIMITTEXT sets the text limit, 32767 characters at first.
//! - EM_EXSETSEL and EM_EXGETSEL take the selection in a CHARRANGE, and
//!   EM_GETSELTEXT, EM_GETTEXTRANGE, EM_SELECTIONTYPE and
//!   EM_HIDESELECTION are there.
//! - EM_CHARFROMPOS takes a POINTL, and Rich Edit 1.0's EM_POSFROMCHAR
//!   writes one. An edit has the point in lParam and in the result. Dark
//!   Side of the Moon finds the line under the pointer with them.
//! - Each part of the text has its font, size, styles, color and offset
//!   (`controls::edit::rich`), from the RTF or from EM_SETCHARFORMAT, and
//!   EM_GETCHARFORMAT gives them. EM_SETPARAFORMAT succeeds and changes
//!   nothing.
//! - The event mask (EM_SETEVENTMASK, EM_GETEVENTMASK), empty at first,
//!   decides which of the edit control's EN_CHANGE, EN_UPDATE,
//!   EN_HSCROLL and EN_VSCROLL the control sends (ENM_CHANGE,
//!   ENM_UPDATE, ENM_SCROLL), as Rich Edit's documentation of each says.
//!   Outpost 2's briefing dialog takes any WM_COMMAND from its rich edit
//!   as a press of the focused button, so an EN_HSCROLL it never got on
//!   Windows switched the page (#3235). The other bits ask for Rich
//!   Edit's own WM_NOTIFY messages, which the control doesn't send; the
//!   mask doesn't keep them.
//! - EM_GETOLEINTERFACE gives an IRichEditOle (`ole`), for a text
//!   without objects. EM_SETOLECALLBACK keeps the program's callback and
//!   releases it with the control, but for Rich Edit 2.0's while the
//!   program holds the interface.
//! - EM_SETOPTIONS and EM_GETOPTIONS have the control's options, and
//!   EM_SETTARGETDEVICE says where its lines wrap. MFC's CRichEditView
//!   sends all of these to each control it makes (#5252).
//!
//! Every other message goes to the edit control as it is.

pub mod ole;
pub mod rtf;

use crate::cpu::Cpu;
use crate::win32::stubs::{self, Api, Conv, Dll};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::controls::edit::rich::{self, Change, Look, Part};
use crate::win32::user32::{self, class, controls};

pub static DLL: Dll = Dll {
    name: "RICHED32.DLL",
    base: 0xBF4A_0000,
    apis: APIS,
    vars: &[],
    init: Some(init),
    term: Some(term),
    vtables: ole::VTABLES,
    resources: None,
};

/// Rich Edit 2.0's DLL.
pub static DLL20: Dll = Dll {
    name: "RICHED20.DLL",
    base: 0xBF40_0000,
    apis: APIS20,
    vars: &[],
    init: Some(init20),
    term: Some(term20),
    vtables: ole::VTABLES,
    resources: None,
};

/// The window procedure, which neither DLL exports (ordinal 0): Windows'
/// RICHED32 exports nothing, and RICHED20 exports no window procedure.
const WND_PROC: Api = Api {
    name: "RichEditWndProc",
    ordinal: 0,
    args: 4,
    conv: Conv::Stdcall,
    handler: wnd_proc,
};

/// RICHED20's window procedure, `WND_PROC` with Rich Edit 2.0's
/// creation. Each DLL's control knows its version from its procedure,
/// so a program's superclass of either keeps it.
const WND_PROC20: Api = Api {
    handler: wnd_proc20,
    ..WND_PROC
};

/// RICHED32's functions. Append only (see `stubs`).
static APIS: &[Api] = ole::apis!(WND_PROC);

/// RICHED20's functions, a table of its own, so that what Rich Edit 2.0
/// alone exports (CreateTextServices) goes in RICHED20 only. Append only.
static APIS20: &[Api] = ole::apis!(WND_PROC20);

/// The classes' names, which programs give in any case.
const CLASS: &str = "RICHEDIT";
const CLASSES20: [&str; 2] = ["RichEdit20A", "RichEdit20W"];
/// IDC_IBEAM.
const IBEAM: u32 = 32513;
/// The window bytes the edit control keeps.
const WND_EXTRA: u32 = 6;

/// Both have a CHARRANGE: the first and the last position.
const EM_EXGETSEL: u32 = 0x0434;
const EM_EXLINEFROMCHAR: u32 = 0x0436;
const EM_GETCHARFORMAT: u32 = 0x043A;
const EM_GETSELTEXT: u32 = 0x043E;
const EM_HIDESELECTION: u32 = 0x043F;
const EM_SELECTIONTYPE: u32 = 0x0442;
/// Has a TEXTRANGE: a CHARRANGE and where the text goes.
const EM_GETTEXTRANGE: u32 = 0x044B;
const EM_EXSETSEL: u32 = 0x0437;
const EM_EXLIMITTEXT: u32 = 0x0435;
const EM_GETEVENTMASK: u32 = 0x043B;
const EM_SETBKGNDCOLOR: u32 = 0x0443;
const EM_SETCHARFORMAT: u32 = 0x0444;
const EM_SETEVENTMASK: u32 = 0x0445;
const EM_SETPARAFORMAT: u32 = 0x0447;
const EM_STREAMIN: u32 = 0x0449;
const EM_STREAMOUT: u32 = 0x044A;
const EM_GETOLEINTERFACE: u32 = 0x043C;
const EM_SETOLECALLBACK: u32 = 0x0446;
const EM_SETTARGETDEVICE: u32 = 0x0448;
const EM_SETOPTIONS: u32 = 0x044D;
const EM_GETOPTIONS: u32 = 0x044E;

/// The formats of EM_STREAMIN and EM_STREAMOUT, and their flag for only
/// the selection. SF_TEXTIZED is text with a description in place of
/// each object.
const SF_TEXT: u32 = 0x0001;
const SF_RTF: u32 = 0x0002;
const SF_TEXTIZED: u32 = 0x0004;
/// EM_STREAMOUT's text is in Unicode.
const SF_UNICODE: u32 = 0x0010;
const SFF_SELECTION: u32 = 0x8000;

/// EM_SETCHARFORMAT's ranges: the selection and all the text. With
/// neither flag (SCF_DEFAULT), the default format.
const SCF_SELECTION: u32 = 0x0001;
const SCF_ALL: u32 = 0x0004;
/// CHARFORMAT's dwMask bits for its fields, those Rich Edit 1.0 gives
/// (with CFM_PROTECTED and the link's bit), and the dwEffects bit for the
/// window text color.
const CFM_SIZE: u32 = 0x8000_0000;
const CFM_COLOR: u32 = 0x4000_0000;
const CFM_FACE: u32 = 0x2000_0000;
const CFM_OFFSET: u32 = 0x1000_0000;
const CFM_CHARSET: u32 = 0x0800_0000;
const CFM_GIVEN: u32 = 0xF800_003F;
const CFE_AUTOCOLOR: u32 = 0x4000_0000;
/// Where CHARFORMAT's fields are, and the cbSize of those whose face name
/// is in Unicode (CHARFORMATW and CHARFORMAT2W).
const CF_MASK: u32 = 4;
const CF_EFFECTS: u32 = 8;
const CF_HEIGHT: u32 = 12;
const CF_OFFSET: u32 = 16;
const CF_TEXT_COLOR: u32 = 20;
const CF_CHARSET: u32 = 24;
const CF_PITCH: u32 = 25;
const CF_FACE: u32 = 26;
const WIDE_FORMATS: [u32; 2] = [92, 116];
/// EM_SELECTIONTYPE's SEL_TEXT and SEL_MULTICHAR.
const SEL_TEXT: u32 = 1;
const SEL_MULTICHAR: u32 = 4;
/// `Edit::fore`'s bit for a color of its own.
const COLOR_SET: u32 = 0x0100_0000;
const DEFAULT_CHARSET: u32 = 1;

/// DLL_PROCESS_ATTACH: register the class in the process, a global class
/// of the DLL's, as Rich Edit 1.0 does when it loads.
fn init(bus: &mut crate::bus::Bus, process: &mut crate::win32::Process) -> Option<()> {
    register(bus, process, &DLL, CLASS)
}

/// RICHED20's DLL_PROCESS_ATTACH, as `init` for Rich Edit 2.0's classes.
fn init20(bus: &mut crate::bus::Bus, process: &mut crate::win32::Process) -> Option<()> {
    for name in CLASSES20 {
        register(bus, process, &DLL20, name)?;
    }
    Some(())
}

/// Register `name`, the class of `dll`, in the process, with the
/// window procedure of `dll`'s table.
fn register(
    bus: &mut crate::bus::Bus,
    process: &mut crate::win32::Process,
    dll: &Dll,
    name: &str,
) -> Option<()> {
    let state = &mut bus.win32.user;
    let registered = state.classes.iter().flatten().any(|c| {
        c.pid == process.id && c.instance == dll.base && c.name.eq_ignore_ascii_case(name)
    });
    if registered {
        return Some(());
    }
    let index = stubs::find_dll(dll.name).expect("a built-in DLL");
    let c = class::Class {
        atom: class::atom(state, name),
        name: name.to_string(),
        style: class::CS_DBLCLKS | class::CS_GLOBALCLASS,
        proc: stubs::stub_address(index, 0),
        wnd_extra: WND_EXTRA,
        instance: dll.base,
        cursor: user32::resource::made_system_cursor(state, IBEAM),
        global: true,
        pid: process.id,
        ..class::Class::default()
    };
    state.classes.push(Some(c));
    Some(())
}

/// DLL_PROCESS_DETACH: the class goes, unless a window of it is still
/// there, which keeps its class (`class::module_freed`).
fn term(bus: &mut crate::bus::Bus, process: &mut crate::win32::Process) {
    class::module_freed(&mut bus.win32.user, process.id, &[DLL.base]);
}

/// RICHED20's DLL_PROCESS_DETACH, as `term`.
fn term20(bus: &mut crate::bus::Bus, process: &mut crate::win32::Process) {
    class::module_freed(&mut bus.win32.user, process.id, &[DLL20.base]);
}

/// RichEditWndProc(hwnd, msg, wParam, lParam), RICHED32's.
fn wnd_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    rich_edit_proc(cpu, args, true)
}

/// RICHED20's RichEditWndProc(hwnd, msg, wParam, lParam).
fn wnd_proc20(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    rich_edit_proc(cpu, args, false)
}

/// The window procedure of both DLLs' controls, Rich Edit 1.0's if
/// `rich_10` (`controls::edit::make_rich`).
fn rich_edit_proc(cpu: &mut Cpu, args: &[u32], rich_10: bool) -> Option<u32> {
    let (hwnd, msg, wp, lp) = (args[0], args[1], args[2], args[3]);
    match msg {
        user32::message::WM_NCCREATE => {
            let created = controls::edit_proc(cpu, args);
            controls::edit::make_rich(cpu, hwnd, rich_10);
            created
        }
        EM_SETBKGNDCOLOR => {
            let color = (wp == 0).then_some(lp);
            Some(controls::edit::set_background(cpu, hwnd, color))
        }
        EM_EXLIMITTEXT => {
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_LIMITTEXT, lp, 0])
        }
        EM_EXGETSEL => {
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_GETSEL, lp, lp + 4])?;
            Some(0)
        }
        EM_EXSETSEL => {
            let (from, to) = (cpu.bus.guest_read_32(lp), cpu.bus.guest_read_32(lp + 4));
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_SETSEL, from, to])?;
            // RICHED20 answers 0 (fixtures/probe-mfc42-exchange).
            Some(if rich_10 {
                controls::edit::selection_end(cpu, hwnd)
            } else {
                0
            })
        }
        controls::edit::EM_SETSEL => {
            controls::edit_proc(cpu, args)?;
            Some(if rich_10 {
                controls::edit::selection_end(cpu, hwnd)
            } else {
                0
            })
        }
        controls::edit::EM_CHARFROMPOS => {
            let point = [cpu.bus.guest_read_32(lp), cpu.bus.guest_read_32(lp + 4)];
            let point = (point[0] as i32, point[1] as i32);
            Some(rich::char_at(cpu, hwnd, point, rich_10))
        }
        // Rich Edit 2.0 answers as an edit does, but for a character past
        // the text, which it takes as the text's end.
        controls::edit::EM_POSFROMCHAR => {
            let index = if rich_10 { lp } else { wp };
            let (x, y) = rich::char_place(cpu, hwnd, index);
            if !rich_10 {
                return Some(user32::make_long(x, y));
            }
            cpu.bus.guest_write_32(wp, x as u32);
            cpu.bus.guest_write_32(wp + 4, y as u32);
            Some(0)
        }
        EM_EXLINEFROMCHAR => {
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_LINEFROMCHAR, lp, 0])
        }
        EM_GETSELTEXT => {
            let selection = rich::selection(cpu, hwnd);
            let text = rich::text_between(cpu, hwnd, selection);
            Some(give_text(cpu, lp, text))
        }
        EM_GETTEXTRANGE => {
            let from = cpu.bus.guest_read_32(lp);
            let to = cpu.bus.guest_read_32(lp + 4);
            let at = cpu.bus.guest_read_32(lp + 8);
            // Only 2.0 takes -1 for the text's end, and writes nothing for
            // an empty range (fixtures/probe-rich-edit).
            if !rich_10 && to == u32::MAX && controls::edit::is_empty(cpu, hwnd) {
                return Some(0);
            }
            if from as i32 > to as i32 && (rich_10 || to != u32::MAX) || !rich_10 && from == to {
                return Some(0);
            }
            let text = rich::text_between(cpu, hwnd, (from, to));
            Some(give_text(cpu, at, text))
        }
        EM_SELECTIONTYPE => {
            let (from, to) = rich::selection(cpu, hwnd);
            Some(match to - from {
                0 => 0,
                1 => SEL_TEXT,
                _ => SEL_TEXT | SEL_MULTICHAR,
            })
        }
        EM_HIDESELECTION => {
            rich::hide_selection(cpu, hwnd, wp != 0, rich_10);
            Some(0)
        }
        // New text gets the window text's color again
        // (fixtures/probe-rich-edit, rich.c).
        user32::message::WM_SETFONT => {
            if rich_10 {
                rich::forget_formats(cpu, hwnd);
            } else {
                rich::forget_color(cpu, hwnd);
            }
            controls::edit_proc(cpu, args)
        }
        EM_GETCHARFORMAT => Some(get_char_format(cpu, hwnd, wp != 0, lp, rich_10)),
        EM_SETCHARFORMAT => set_char_format(cpu, hwnd, wp, lp, rich_10),
        // Rich Edit 1.0 has none (fixtures/probe-rich-edit, change.c).
        controls::edit::EM_SETMARGINS if rich_10 => Some(0),
        EM_SETPARAFORMAT => Some(1),
        EM_SETEVENTMASK => Some(controls::edit::set_event_mask(cpu, hwnd, lp)),
        EM_GETEVENTMASK => Some(controls::edit::event_mask(cpu, hwnd)),
        EM_STREAMIN => stream_in(cpu, hwnd, wp, lp, rich_10),
        EM_STREAMOUT => stream_out(cpu, hwnd, wp, lp, rich_10),
        EM_GETOLEINTERFACE => {
            let dll = if rich_10 { &DLL } else { &DLL20 };
            let dll = stubs::find_dll(dll.name).expect("a built-in DLL");
            Some(ole::give(cpu, dll, hwnd, lp))
        }
        EM_SETOLECALLBACK => rich::set_ole_callback(cpu, hwnd, lp, rich_10),
        EM_SETTARGETDEVICE => rich::set_target_device(cpu, hwnd, wp, lp),
        EM_SETOPTIONS => rich::set_options(cpu, hwnd, wp, lp, rich_10),
        EM_GETOPTIONS => Some(rich::options(cpu, hwnd)),
        _ => controls::edit_proc(cpu, args),
    }
}

/// Write `text` at `at` with a NUL after it: how many bytes it has.
fn give_text(cpu: &mut Cpu, at: u32, mut text: Vec<u8>) -> u32 {
    let n = text.len() as u32;
    text.push(0);
    cpu.bus.guest_write_bytes(at, &text);
    n
}

/// What the CHARFORMAT at `at` changes.
fn read_format(cpu: &mut Cpu, at: u32) -> Change {
    let word = |cpu: &mut Cpu, offset: u32| cpu.bus.guest_read_32(at + offset);
    let (size, mask) = (word(cpu, 0), word(cpu, CF_MASK));
    let effects = word(cpu, CF_EFFECTS);
    let mut change = Change {
        effects: (mask & rich::FONT_EFFECTS, effects),
        ..Change::default()
    };
    if mask & CFM_SIZE != 0 {
        change.twips = Some(word(cpu, CF_HEIGHT) as i32);
    }
    if mask & CFM_OFFSET != 0 {
        change.offset = Some(word(cpu, CF_OFFSET) as i32);
    }
    if mask & CFM_COLOR != 0 {
        let color = word(cpu, CF_TEXT_COLOR) & 0x00FF_FFFF | COLOR_SET;
        change.color = Some(if effects & CFE_AUTOCOLOR != 0 {
            0
        } else {
            color
        });
    }
    if mask & CFM_CHARSET != 0 {
        change.charset = Some(cpu.bus.guest_read_8(at + CF_CHARSET) as u32);
    }
    if mask & CFM_FACE != 0 {
        let pitch = cpu.bus.guest_read_8(at + CF_PITCH) as u32;
        let page = crate::win32::nls::ansi(cpu);
        let mut face = Vec::new();
        for i in 0..32 {
            let c = if WIDE_FORMATS.contains(&size) {
                let c = cpu.bus.guest_read_16(at + CF_FACE + 2 * i);
                page.byte(c).unwrap_or(b'?')
            } else {
                cpu.bus.guest_read_8(at + CF_FACE + i)
            };
            if c == 0 {
                break;
            }
            face.push(c);
        }
        change.face = Some((face, pitch));
    }
    change
}

/// EM_SETCHARFORMAT(range, &format): the range is a set of flags: SCF_ALL
/// wins over SCF_SELECTION, and either over the control's own format, that
/// of new text (no flag). An empty selection's is that of what is put in
/// there next, which in an empty control of Rich Edit 1.0 WM_SETTEXT's
/// text gets too (`Edit::kept_run`). In 2.0 SCF_ALL gives new text the
/// format as well. 1.0 answers with how many characters it formatted,
/// counting the last paragraph's CR and LF for all of the text, takes no
/// size of 0 or less, and none over 1638 points
/// (fixtures/probe-rich-edit).
fn set_char_format(
    cpu: &mut Cpu,
    hwnd: u32,
    range: u32,
    format: u32,
    rich_10: bool,
) -> Option<u32> {
    if format == 0 {
        return Some(0);
    }
    let mut change = read_format(cpu, format);
    if rich_10 {
        let size = change.twips.filter(|&t| t > 0);
        change.twips = size.map(|t| t.min(rich::MOST_TWIPS));
    }
    let selection = rich::selection(cpu, hwnd);
    let all = range & SCF_ALL != 0;
    let empty = controls::edit::is_empty(cpu, hwnd);
    if range & (SCF_ALL | SCF_SELECTION) == 0 {
        let result = if rich_10 && empty { 2 } else { 1 };
        return rich::change_default(cpu, hwnd, &change, rich_10, result);
    }
    if empty && all && !rich_10 {
        return rich::change_default(cpu, hwnd, &change, rich_10, 0);
    }
    if empty || !all && selection.0 == selection.1 {
        rich::change_next(cpu, hwnd, selection.0, &change);
        return Some(if all { 2 } else { 1 });
    }
    let result = match (rich_10, all) {
        (true, true) => rich::text_between(cpu, hwnd, (0, u32::MAX)).len() as u32 + 2,
        (true, false) => selection.1 - selection.0,
        (false, true) => 0,
        (false, false) => 1,
    };
    let range = if all { (0, u32::MAX) } else { selection };
    rich::change_range(cpu, hwnd, range, &change, all && !rich_10, result)
}

/// EM_GETCHARFORMAT(selected, &format): the format of the selection, or
/// of new text, in the CHARFORMAT: its mask, where a bit is missing for
/// what the selected characters don't share. Rich Edit 1.0 leaves the
/// mask alone for the format of new text.
fn get_char_format(cpu: &mut Cpu, hwnd: u32, selected: bool, at: u32, rich_10: bool) -> u32 {
    let selection = rich::selection(cpu, hwnd);
    let (look, color, offset, same) = rich::format_of(cpu, hwnd, selection, !selected);
    let size = cpu.bus.guest_read_32(at);
    let mut mask = CFM_GIVEN & (same.effects | !rich::FONT_EFFECTS);
    for (same, bit) in [
        (same.face, CFM_FACE),
        (same.size, CFM_SIZE),
        (same.charset, CFM_CHARSET),
        (same.color, CFM_COLOR),
        (same.offset, CFM_OFFSET),
    ] {
        if !same {
            mask &= !bit;
        }
    }
    let auto = color & COLOR_SET == 0;
    let color = if auto { 0 } else { color & 0x00FF_FFFF };
    let effects = look.effects | if auto { CFE_AUTOCOLOR } else { 0 };
    if selected || !rich_10 {
        cpu.bus.guest_write_32(at + CF_MASK, mask);
    }
    cpu.bus.guest_write_32(at + CF_EFFECTS, effects);
    cpu.bus.guest_write_32(at + CF_HEIGHT, look.twips as u32);
    cpu.bus.guest_write_32(at + CF_OFFSET, offset as u32);
    cpu.bus.guest_write_32(at + CF_TEXT_COLOR, color);
    cpu.bus.guest_write_8(at + CF_CHARSET, look.charset as u8);
    cpu.bus.guest_write_8(at + CF_PITCH, look.pitch as u8);
    let mut face = look.face;
    face.truncate(31);
    face.push(0);
    if WIDE_FORMATS.contains(&size) {
        let page = crate::win32::nls::ansi(cpu);
        face = face
            .iter()
            .flat_map(|&b| page.char(b).to_le_bytes())
            .collect();
    }
    cpu.bus.guest_write_bytes(at + CF_FACE, &face);
    cpu.bus.guest_read_32(at + CF_MASK)
}

/// The parts of `doc`'s text up to `len` bytes. Characters before any
/// `\f` or `\plain` have the system font's name in Rich Edit 1.0, and
/// 2.0 gives them the document's default font. Without a font table the
/// others have the font of the control's own, `own`, and in 2.0 those
/// first ones the format `before` with what the control words change in
/// it: that of the first character they take the place of
/// (fixtures/probe-rich-edit, edge.c).
fn parts_of(
    doc: &rtf::Document,
    len: usize,
    rich_10: bool,
    own: &Look,
    before: &(Look, u32),
) -> Vec<Part> {
    let mut left = len;
    let mut out = Vec::new();
    for (n, chars) in &doc.parts {
        let count = (*n).min(left);
        left -= count;
        let unset = chars.face == rtf::Face::Unset;
        let font = if rich_10 && unset {
            None
        } else {
            doc.font(chars.face)
        };
        let named = |face: &[u8], charset, pitch| Look {
            face: face.to_vec(),
            twips: chars.size * 10,
            effects: chars.effects,
            charset,
            pitch,
        };
        let mut color = doc.color_of(chars.cf);
        let look = match font {
            // 1.0 takes a font without a character set for ANSI's.
            Some(f) if rich_10 && f.charset == DEFAULT_CHARSET => named(&f.name, 0, f.pitch),
            Some(f) => named(&f.name, f.charset, f.pitch),
            None if rich_10 && unset => named(b"System", 0, 0x22),
            None if unset => {
                let (look, fore) = before;
                if !chars.colored && fore & COLOR_SET != 0 {
                    color = Some(fore & 0x00FF_FFFF);
                }
                Look {
                    twips: if chars.sized {
                        chars.size * 10
                    } else {
                        look.twips
                    },
                    effects: look.effects & !chars.cleared | chars.effects,
                    ..look.clone()
                }
            }
            None => named(&own.face, own.charset, own.pitch),
        };
        out.push(Part {
            count: count as u32,
            look,
            color,
            offset: chars.offset * 10,
        });
    }
    out
}

// EM_STREAMIN's task: its variables, its steps and its scratch space.
const V_HWND: usize = 0;
const V_FORMAT: usize = 1;
const V_STREAM: usize = 2;
const V_BLOCK: usize = 3;
const V_CAPACITY: usize = 4;
const V_READ: usize = 5;
const V_LENGTH: usize = 6;
/// Where the text goes in the control, then its runs
/// (`rich::runs_of`).
const V_START: usize = 7;
const V_RUNS: usize = 9;
/// Whether the control is Rich Edit 1.0's.
const V_RICH_10: usize = 8;
const STEP_READ: u16 = 1;
const STEP_SET: u16 = 2;
const STEP_TAKEN: u16 = 3;
const STEP_SHOWN: u16 = 4;
/// `V_FORMAT`'s bit for EM_STREAMOUT, whose block has the text: its
/// length is in `V_CAPACITY`, and what the callback took in `V_READ`.
const STREAM_OUT: u32 = 0x8000_0000;
/// The most Rich Edit 2.0 offers EM_STREAMOUT's callback in a call.
const CHUNK20: u32 = 2048;
const STG_E_MEDIUMFULL: u32 = 0x8003_0070;
/// The count the callback writes.
const SCRATCH: u32 = 4;
/// What the callback is asked for at first; the block doubles when full.
const CHUNK: u32 = 4096;
/// The EDITSTREAM's fields: dwCookie, dwError, pfnCallback.
const ES_COOKIE: u32 = 0;
const ES_ERROR: u32 = 4;
const ES_CALLBACK: u32 = 8;

/// EM_STREAMIN(format, stream): the number of characters taken in.
fn stream_in(cpu: &mut Cpu, hwnd: u32, format: u32, stream: u32, rich_10: bool) -> Option<u32> {
    if stream == 0 || format & (SF_TEXT | SF_RTF) == 0 {
        return Some(0);
    }
    let vars = vec![hwnd, format, stream, 0, 0, 0, 0, 0, rich_10 as u32];
    task::start(cpu, task::RICHED32_STREAM, vars, SCRATCH)
}

/// EM_STREAMOUT(format, stream): the number of bytes the callback took.
/// With no format Rich Edit 2.0 leaves dwError alone. 1.0 gives nothing in
/// Unicode.
fn stream_out(cpu: &mut Cpu, hwnd: u32, format: u32, stream: u32, rich_10: bool) -> Option<u32> {
    let format_given = format & (SF_TEXT | SF_RTF | SF_TEXTIZED) != 0;
    if stream != 0 && (rich_10 || format_given) {
        cpu.bus.guest_write_32(stream + ES_ERROR, 0);
    }
    let unicode_10 = rich_10 && format & SF_UNICODE != 0;
    if stream == 0 || !format_given || format & SF_RTF != 0 || unicode_10 {
        return Some(0);
    }
    let vars = vec![hwnd, format | STREAM_OUT, stream, 0, 0, 0, 0, 0, rich_10 as u32];
    task::start(cpu, task::RICHED32_STREAM, vars, SCRATCH)
}

/// The start of EM_STREAMOUT's task: the text goes into the block.
fn write_first(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hwnd = t.var(V_HWND);
    let range = if t.var(V_FORMAT) & SFF_SELECTION != 0 {
        rich::selection(cpu, hwnd)
    } else {
        (0, u32::MAX)
    };
    let mut text = rich::text_between(cpu, hwnd, range);
    if text.is_empty() {
        return Next::Done(0);
    }
    if t.var(V_FORMAT) & SF_UNICODE != 0 {
        let page = crate::win32::nls::ansi(cpu);
        text = text
            .iter()
            .flat_map(|&b| page.char(b).to_le_bytes())
            .collect();
    }
    let block = crate::win32::ole32::task_alloc(cpu, text.len() as u32);
    if block == 0 {
        return Next::Done(0);
    }
    cpu.bus.guest_write_bytes(block, &text);
    t.set(V_BLOCK, block);
    t.set(V_CAPACITY, text.len() as u32);
    write_more(cpu, t)
}

/// Offer the callback the text it hasn't taken:
/// pfnCallback(dwCookie, buffer, bytes, &taken). Rich Edit 1.0 offers all
/// of it, and again what is left when it takes less, or nothing. 2.0
/// offers up to 2048 bytes a call. Both stop at an error and once all is
/// taken (fixtures/probe-rich-edit, stream.c).
fn write_more(cpu: &mut Cpu, t: &mut Task) -> Next {
    let stream = t.var(V_STREAM);
    let cookie = cpu.bus.guest_read_32(stream + ES_COOKIE);
    let callback = cpu.bus.guest_read_32(stream + ES_CALLBACK);
    let (block, taken, len) = (t.var(V_BLOCK), t.var(V_READ), t.var(V_CAPACITY));
    if callback == 0 || taken >= len {
        crate::win32::ole32::task_free(cpu, block);
        return Next::Done(taken);
    }
    cpu.bus.guest_write_32(t.scratch, 0);
    let bytes = offered(t);
    Next::call(
        callback,
        &[cookie, block + taken, bytes, t.scratch],
        STEP_TAKEN,
    )
}

/// How many bytes `write_more` offers next.
fn offered(t: &Task) -> u32 {
    let left = t.var(V_CAPACITY) - t.var(V_READ);
    if t.var(V_RICH_10) != 0 {
        left
    } else {
        left.min(CHUNK20)
    }
}

/// EM_STREAMIN's task: the callback is called for the next part of the
/// text until it gives no bytes or returns an error, which goes in
/// dwError; what it gave goes into the control, through WM_SETTEXT or,
/// with SFF_SELECTION, EM_REPLACESEL. EM_STREAMOUT's too (`write_more`).
pub fn stream_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let stream = t.var(V_STREAM);
    let count = t.scratch;
    match t.step {
        0 => {
            cpu.bus.guest_write_32(stream + ES_ERROR, 0);
            if t.var(V_FORMAT) & STREAM_OUT != 0 {
                return write_first(cpu, t);
            }
            let block = crate::win32::ole32::task_alloc(cpu, CHUNK);
            if block == 0 {
                return Next::Done(0);
            }
            t.set(V_BLOCK, block);
            t.set(V_CAPACITY, CHUNK);
            read_more(cpu, t)
        }
        STEP_READ => {
            let n = cpu
                .bus
                .guest_read_32(count)
                .min(t.var(V_CAPACITY) - t.var(V_READ));
            if value != 0 {
                cpu.bus.guest_write_32(stream + ES_ERROR, value);
            }
            if value != 0 || n == 0 {
                return set_text(cpu, t);
            }
            let got = t.var(V_READ) + n;
            t.set(V_READ, got);
            let capacity = t.var(V_CAPACITY);
            if got == capacity {
                let bigger = capacity.saturating_mul(2);
                let new = crate::win32::ole32::task_alloc(cpu, bigger);
                if new == 0 {
                    return set_text(cpu, t);
                }
                let mut bytes = vec![0; got as usize];
                cpu.bus.guest_read_bytes(t.var(V_BLOCK), &mut bytes);
                cpu.bus.guest_write_bytes(new, &bytes);
                crate::win32::ole32::task_free(cpu, t.var(V_BLOCK));
                t.set(V_BLOCK, new);
                t.set(V_CAPACITY, bigger);
            }
            read_more(cpu, t)
        }
        STEP_TAKEN => {
            let took = cpu.bus.guest_read_32(count);
            let before = t.var(V_READ);
            let mut error = value;
            // Rich Edit 2.0 takes a callback that took another count than
            // it was offered for a full medium, and counts only the calls
            // before a failed one.
            let rich_10 = t.var(V_RICH_10) != 0;
            if !rich_10 && error == 0 && took != offered(t) {
                error = STG_E_MEDIUMFULL;
            }
            let taken = if rich_10 || error == 0 {
                before.saturating_add(took)
            } else {
                before
            };
            t.set(V_READ, taken);
            if error != 0 {
                cpu.bus.guest_write_32(stream + ES_ERROR, error);
                crate::win32::ole32::task_free(cpu, t.var(V_BLOCK));
                return Next::Done(taken);
            }
            write_more(cpu, t)
        }
        STEP_SHOWN => Next::Done(t.var(V_LENGTH)),
        _ => {
            crate::win32::ole32::task_free(cpu, t.var(V_BLOCK));
            // A state saved before runs were kept ends without a place.
            let runs = t.vars.get(V_RUNS..).unwrap_or_default().to_vec();
            if runs.is_empty() {
                return Next::Done(t.var(V_LENGTH));
            }
            let hwnd = t.var(V_HWND);
            rich::set_runs(cpu, hwnd, t.var(V_START), &runs);
            // A scroll by nothing sets the scroll bars for the formats.
            let edit = user32::address_of(cpu, "EditWndProc");
            Next::call(edit, &[hwnd, controls::edit::EM_LINESCROLL, 0, 0], STEP_SHOWN)
        }
    }
}

/// Call the program's callback for the rest of the block:
/// pfnCallback(dwCookie, buffer, bytes, &read).
fn read_more(cpu: &mut Cpu, t: &mut Task) -> Next {
    let stream = t.var(V_STREAM);
    let cookie = cpu.bus.guest_read_32(stream + ES_COOKIE);
    let callback = cpu.bus.guest_read_32(stream + ES_CALLBACK);
    let (block, got, capacity) = (t.var(V_BLOCK), t.var(V_READ), t.var(V_CAPACITY));
    cpu.bus.guest_write_32(t.scratch, 0);
    if callback == 0 {
        return set_text(cpu, t);
    }
    Next::call(
        callback,
        &[cookie, block + got, capacity - got, t.scratch],
        STEP_READ,
    )
}

/// Put what was read into the control: the text of the RTF, or the bytes
/// as they are, up to the first NUL, in the block with a NUL after it.
fn set_text(cpu: &mut Cpu, t: &mut Task) -> Next {
    let (block, got) = (t.var(V_BLOCK), t.var(V_READ));
    let mut bytes = vec![0; got as usize];
    cpu.bus.guest_read_bytes(block, &mut bytes);
    let format = t.var(V_FORMAT);
    let (is_rtf, selection) = (format & SF_RTF != 0, format & SFF_SELECTION != 0);
    let hwnd = t.var(V_HWND);
    let doc = is_rtf.then(|| rtf::read(&bytes, crate::win32::nls::ansi(cpu)));
    let mut text = doc.as_ref().map_or(bytes, |d| d.text.clone());
    if let Some(end) = text.iter().position(|&b| b == 0) {
        text.truncate(end);
    }
    // The text limit holds for RTF and not for plain text, as Microsoft
    // documents EM_EXLIMITTEXT. EM_REPLACESEL keeps to it either way, so
    // the count is of what that takes.
    if is_rtf || selection {
        text.truncate(controls::edit::room(cpu, hwnd, selection) as usize);
    }
    t.set(V_LENGTH, text.len() as u32);
    if let Some(doc) = &doc {
        let rich_10 = t.var(V_RICH_10) != 0;
        let own = rich::own_look(cpu, hwnd);
        let at = if selection {
            rich::selection(cpu, hwnd).0
        } else {
            0
        };
        let before = rich::format_at(cpu, hwnd, at);
        let parts = parts_of(doc, text.len(), rich_10, &own, &before);
        let runs = rich::runs_of(cpu, hwnd, &parts);
        t.set(V_START, at);
        // An older state's task has fewer variables.
        t.vars.resize(V_RUNS, 0);
        t.vars.extend(runs);
    }
    let mut block = block;
    if text.len() as u32 >= t.var(V_CAPACITY) {
        crate::win32::ole32::task_free(cpu, block);
        block = crate::win32::ole32::task_alloc(cpu, text.len() as u32 + 1);
        t.set(V_BLOCK, block);
        if block == 0 {
            return Next::Done(0);
        }
    }
    text.push(0);
    cpu.bus.guest_write_bytes(block, &text);
    let edit = user32::address_of(cpu, "EditWndProc");
    let args = if selection {
        [hwnd, controls::edit::EM_REPLACESEL, 0, block]
    } else {
        [hwnd, user32::message::WM_SETTEXT, 0, block]
    };
    Next::call(edit, &args, STEP_SET)
}
