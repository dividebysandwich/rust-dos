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
//!   as RTF (`rtf`, which keeps the text and its color and drops the
//!   rest of the formatting) or as plain text, in place of all of it or
//!   of the selection.
//! - EM_SETBKGNDCOLOR sets the background color. A rich edit control
//!   paints its background itself and sends no WM_CTLCOLOR* message.
//! - EM_EXLIMITTEXT sets the text limit, 32767 characters at first.
//! - EM_EXSETSEL and EM_EXGETSEL take the selection in a CHARRANGE.
//! - The text has one color, for all of it: the one most of an RTF
//!   document that replaces all of it is written in, or the one
//!   EM_SETCHARFORMAT gives all of it (SCF_ALL, or SCF_SELECTION with
//!   all of it selected) or an empty control (SCF_DEFAULT). Other
//!   character formats, the color of part of the text, and
//!   EM_SETPARAFORMAT succeed and change nothing.
//! - The event mask (EM_SETEVENTMASK, EM_GETEVENTMASK), empty at first,
//!   decides which of the edit control's EN_CHANGE, EN_UPDATE,
//!   EN_HSCROLL and EN_VSCROLL the control sends (ENM_CHANGE,
//!   ENM_UPDATE, ENM_SCROLL), as Rich Edit's documentation of each says.
//!   Outpost 2's briefing dialog takes any WM_COMMAND from its rich edit
//!   as a press of the focused button, so an EN_HSCROLL it never got on
//!   Windows switched the page (#3235). The other bits ask for Rich
//!   Edit's own WM_NOTIFY messages, which the control doesn't send; the
//!   mask doesn't keep them.
//!
//! Every other message goes to the edit control as it is.

pub mod rtf;

use crate::cpu::Cpu;
use crate::win32::stubs::{self, Api, Conv, Dll};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::{self, class, controls};

pub static DLL: Dll = Dll {
    name: "RICHED32.DLL",
    base: 0xBF4A_0000,
    apis: APIS,
    vars: &[],
    init: Some(init),
    term: Some(term),
    vtables: &[],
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
    vtables: &[],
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
static APIS: &[Api] = &[WND_PROC];

/// RICHED20's functions, a table of its own, so that what Rich Edit 2.0
/// alone exports (CreateTextServices) goes in RICHED20 only. Append only.
static APIS20: &[Api] = &[WND_PROC20];

/// The classes' names, which programs give in any case.
const CLASS: &str = "RICHEDIT";
const CLASSES20: [&str; 2] = ["RichEdit20A", "RichEdit20W"];
/// IDC_IBEAM.
const IBEAM: u32 = 32513;
/// The window bytes the edit control keeps.
const WND_EXTRA: u32 = 6;

/// Both have a CHARRANGE: the first and the last position.
const EM_EXGETSEL: u32 = 0x0434;
const EM_EXSETSEL: u32 = 0x0437;
const EM_EXLIMITTEXT: u32 = 0x0435;
/// The limit EM_EXLIMITTEXT sets for 0: 64K characters.
const DEFAULT_LIMIT: u32 = 0x1_0000;
const EM_GETEVENTMASK: u32 = 0x043B;
const EM_SETBKGNDCOLOR: u32 = 0x0443;
const EM_SETCHARFORMAT: u32 = 0x0444;
const EM_SETEVENTMASK: u32 = 0x0445;
const EM_SETPARAFORMAT: u32 = 0x0447;
const EM_STREAMIN: u32 = 0x0449;

/// EM_STREAMIN's formats and its flag to replace only the selection.
const SF_TEXT: u32 = 0x0001;
const SF_RTF: u32 = 0x0002;
const SFF_SELECTION: u32 = 0x8000;

/// EM_SETCHARFORMAT's ranges: the selection and all the text. With
/// neither flag (SCF_DEFAULT), the default format.
const SCF_SELECTION: u32 = 0x0001;
const SCF_ALL: u32 = 0x0004;
/// CHARFORMAT's dwMask bit for crTextColor, the dwEffects bit for the
/// window text color, and where crTextColor is.
const CFM_COLOR: u32 = 0x4000_0000;
const CFE_AUTOCOLOR: u32 = 0x4000_0000;
const CF_MASK: u32 = 4;
const CF_EFFECTS: u32 = 8;
const CF_TEXT_COLOR: u32 = 20;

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
            let limit = if lp == 0 { DEFAULT_LIMIT } else { lp };
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_LIMITTEXT, limit, 0])
        }
        EM_EXGETSEL => {
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_GETSEL, lp, lp + 4])?;
            Some(0)
        }
        EM_EXSETSEL => {
            let (from, to) = (cpu.bus.guest_read_32(lp), cpu.bus.guest_read_32(lp + 4));
            controls::edit_proc(cpu, &[hwnd, controls::edit::EM_SETSEL, from, to])?;
            // The answer is where the selection ends.
            let ends = controls::edit_proc(cpu, &[hwnd, controls::edit::EM_GETSEL, 0, 0])?;
            Some(ends >> 16)
        }
        EM_SETCHARFORMAT => Some(set_char_format(cpu, hwnd, wp, lp)),
        EM_SETPARAFORMAT => Some(1),
        EM_SETEVENTMASK => Some(controls::edit::set_event_mask(cpu, hwnd, lp)),
        EM_GETEVENTMASK => Some(controls::edit::event_mask(cpu, hwnd)),
        EM_STREAMIN => stream_in(cpu, hwnd, wp, lp),
        _ => controls::edit_proc(cpu, args),
    }
}

/// EM_SETCHARFORMAT(range, &format): a color for all the text, for a
/// selection that holds all of it, or for an empty control's text,
/// becomes the control's text color. Gives TRUE. The range is a set of
/// flags: SCF_ALL wins over SCF_SELECTION, and either over the default
/// format (no flag).
fn set_char_format(cpu: &mut Cpu, hwnd: u32, range: u32, format: u32) -> u32 {
    if format == 0 {
        return 0;
    }
    let mask = cpu.bus.guest_read_32(format + CF_MASK);
    let whole = if range & SCF_ALL != 0 {
        true
    } else if range & SCF_SELECTION != 0 {
        controls::edit::selects_all(cpu, hwnd)
    } else {
        controls::edit::is_empty(cpu, hwnd)
    };
    if mask & CFM_COLOR != 0 && whole {
        let effects = cpu.bus.guest_read_32(format + CF_EFFECTS);
        let color = cpu.bus.guest_read_32(format + CF_TEXT_COLOR);
        let color = (effects & CFE_AUTOCOLOR == 0).then_some(color);
        controls::edit::set_foreground(cpu, hwnd, color);
    }
    1
}

// EM_STREAMIN's task: its variables, its steps and its scratch space.
const V_HWND: usize = 0;
const V_FORMAT: usize = 1;
const V_STREAM: usize = 2;
const V_BLOCK: usize = 3;
const V_CAPACITY: usize = 4;
const V_READ: usize = 5;
const V_LENGTH: usize = 6;
const STEP_READ: u16 = 1;
const STEP_SET: u16 = 2;
/// The count the callback writes.
const SCRATCH: u32 = 4;
/// What the callback is asked for at first; the block doubles when full.
const CHUNK: u32 = 4096;
/// The EDITSTREAM's fields: dwCookie, dwError, pfnCallback.
const ES_COOKIE: u32 = 0;
const ES_ERROR: u32 = 4;
const ES_CALLBACK: u32 = 8;

/// EM_STREAMIN(format, stream): the number of characters taken in.
fn stream_in(cpu: &mut Cpu, hwnd: u32, format: u32, stream: u32) -> Option<u32> {
    if stream == 0 || format & (SF_TEXT | SF_RTF) == 0 {
        return Some(0);
    }
    let vars = vec![hwnd, format, stream, 0, 0, 0, 0];
    task::start(cpu, task::RICHED32_STREAM, vars, SCRATCH)
}

/// EM_STREAMIN's task: the callback is called for the next part of the
/// text until it gives no bytes or returns an error, which goes in
/// dwError; what it gave goes into the control, through WM_SETTEXT or,
/// with SFF_SELECTION, EM_REPLACESEL.
pub fn stream_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let stream = t.var(V_STREAM);
    let count = t.scratch;
    match t.step {
        0 => {
            cpu.bus.guest_write_32(stream + ES_ERROR, 0);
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
        _ => {
            crate::win32::ole32::task_free(cpu, t.var(V_BLOCK));
            Next::Done(t.var(V_LENGTH))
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
    let mut text = if is_rtf {
        let doc = rtf::read(&bytes, crate::win32::nls::ansi(cpu));
        // A document in place of all the text, or of a selection that
        // holds all of it, gives the control its color; one in place of
        // part of it leaves the rest's.
        if !selection || controls::edit::selects_all(cpu, hwnd) {
            controls::edit::set_foreground(cpu, hwnd, doc.color);
        }
        doc.text
    } else {
        bytes
    };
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
