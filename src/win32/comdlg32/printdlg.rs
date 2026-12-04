//! PrintDlgA: the Print and Print Setup dialogs, of the built-in
//! Windows' one printer (gdi32/print.rs), which is its default printer.
//!
//! With PD_RETURNDEFAULT there is no dialog: the printer's DEVMODE and
//! DEVNAMES, and its DC or information context if the flags ask for one,
//! come back at once. Otherwise the dialog is a modal dialog of a
//! template in memory, made from the flags as Windows 98's PRINT32 and
//! PRINT32_SETUP templates lay them out, with COMDLG32's procedure,
//! which keeps the program's PRINTDLGA in DWL_USER. Its OK reads the
//! controls through a script (comctl32's script.rs, as the file dialogs
//! do), writes what they say into the PRINTDLGA and makes the DEVMODE;
//! after the dialog, the DEVNAMES and the DC follow. With no printer
//! (`[printer] output=none`) PrintDlgA fails with PDERR_NODEFAULTPRN.
//!
//! The printer prints one copy of each page and has one paper, the one
//! `[printer]` names, so the Print Setup dialog offers only that paper,
//! and PD_USEDEVMODECOPIES leaves the copies at 1, as Windows does for a
//! driver that can't print copies. The program's hooks and templates
//! (PD_ENABLE*) aren't used: no program at hand gives one.

use super::filedlg::{
    ATOM_BUTTON, ATOM_COMBOBOX, ATOM_EDIT, ATOM_STATIC, B_TEMPLATE, CB_ADDSTRING, CB_SETCURSEL,
    DS_3DLOOK, DS_MODALFRAME, IDCANCEL, IDOK, MB_ICONEXCLAMATION, MB_OK, Ops, PRINT_FIRST,
    Template, WS_BORDER, WS_CAPTION, WS_GROUP, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};
use super::{
    CDERR_INITIALIZATION, CDERR_MEMALLOCFAILURE, CDERR_STRUCTSIZE, DLL, set_extended_error,
};
use crate::cpu::Cpu;
use crate::win32::comctl32::script::{Arg, Ctx, Op};
use crate::win32::comctl32::{call_builtin, kernel32};
use crate::win32::gdi32::print;
use crate::win32::user32;
use crate::win32::user32::message::{WM_COMMAND, WM_INITDIALOG};

// PRINTDLGA's fields: 66 bytes, packed.
const PD_SIZE: u32 = 66;
const P_OWNER: u32 = 4;
const P_DEVMODE: u32 = 8;
const P_DEVNAMES: u32 = 12;
const P_DC: u32 = 16;
const P_FLAGS: u32 = 20;
const P_FROM: u32 = 24;
const P_TO: u32 = 26;
const P_MIN: u32 = 28;
const P_MAX: u32 = 30;
const P_COPIES: u32 = 32;

// The flags (PD_*).
const PD_SELECTION: u32 = 0x0000_0001;
const PD_PAGENUMS: u32 = 0x0000_0002;
const PD_NOSELECTION: u32 = 0x0000_0004;
const PD_NOPAGENUMS: u32 = 0x0000_0008;
const PD_COLLATE: u32 = 0x0000_0010;
const PD_PRINTSETUP: u32 = 0x0000_0040;
const PD_RETURNDC: u32 = 0x0000_0100;
const PD_RETURNIC: u32 = 0x0000_0200;
const PD_RETURNDEFAULT: u32 = 0x0000_0400;
/// PD_ENABLEPRINTHOOK to PD_ENABLESETUPTEMPLATEHANDLE: the program's
/// hooks and templates.
const PD_CUSTOM: u32 = 0x0003_F000;
const PD_USEDEVMODECOPIES: u32 = 0x0004_0000;

// The extended errors.
const PDERR_RETDEFFAILURE: u32 = 0x1003;
const PDERR_NODEFAULTPRN: u32 = 0x1008;
const PDERR_CREATEICFAILURE: u32 = 0x100A;
const CDERR_DIALOGFAILURE: u32 = 0xFFFF;

// The controls of Windows 98's Print and Print Setup dialogs.
const RAD1: u32 = 0x0420;
const RAD2: u32 = 0x0421;
const RAD3: u32 = 0x0422;
const CHX2: u32 = 0x0411;
const EDT1: u32 = 0x0480;
const EDT2: u32 = 0x0481;
const EDT3: u32 = 0x0482;
const CMB1: u32 = 0x0470;
const CMB2: u32 = 0x0471;
const CMB3: u32 = 0x0472;
const CMB4: u32 = 0x0473;
const GRP1: u32 = 0x0430;
const GRP2: u32 = 0x0431;
const GRP3: u32 = 0x0432;
const GRP4: u32 = 0x0433;
const STC2: u32 = 0x0441;
const STC3: u32 = 0x0442;
const STC5: u32 = 0x0444;
const STC6: u32 = 0x0445;
const STC7: u32 = 0x0446;
const STC8: u32 = 0x0447;
const STC9: u32 = 0x0448;
const STC10: u32 = 0x0449;
const STC11: u32 = 0x044A;
const STC12: u32 = 0x044B;
const STC13: u32 = 0x044C;
const STC14: u32 = 0x044D;

// Styles.
const WS_DISABLED: u32 = 0x0800_0000;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_GROUPBOX: u32 = 0x0007;
const BS_AUTORADIOBUTTON: u32 = 0x0009;
const SS_RIGHT: u32 = 0x0002;
const SS_NOPREFIX: u32 = 0x0080;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const ES_NUMBER: u32 = 0x2000;
const DWL_USER: u32 = 8;

/// DEVMODEA as Windows 98 has it: its size, and its fields.
const DEVMODE_SIZE: u32 = 148;
const DM_SPECVERSION: u16 = 0x0400;
const DM_ORIENTATION: u32 = 0x0001;
const DM_PAPERSIZE: u32 = 0x0002;
const DM_PAPERLENGTH: u32 = 0x0004;
const DM_PAPERWIDTH: u32 = 0x0008;
const DM_PRINTQUALITY: u32 = 0x0400;
const DM_COLOR: u32 = 0x0800;
const DM_YRESOLUTION: u32 = 0x2000;
const DMCOLOR_COLOR: u16 = 2;
const DMPAPER_USER: u16 = 256;
/// DEVNAMES' wDefault for the default printer.
const DN_DEFAULTPRN: u16 = 1;
/// GlobalAlloc's GMEM_MOVEABLE | GMEM_ZEROINIT.
const GHND: u32 = 0x0042;

/// The words a script's continuations keep the controls' answers in, in
/// its scratch space, where the dialog's scripts have no template: what
/// each call returned, then whether GetDlgItemInt read a number.
const KEPT: u32 = B_TEMPLATE;
const TRANSLATED: u32 = B_TEMPLATE + 0x40;

/// PrintDlgA(pd).
pub fn print_dlg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start(cpu, args[0], 0)
}

// Windows 3.1's PRINTDLG: 52 bytes, packed, its handles 16-bit ones.
const PD16_SIZE: u32 = 52;
const P16_OWNER: u32 = 4;
const P16_DEVMODE: u32 = 6;
const P16_DEVNAMES: u32 = 8;
const P16_DC: u32 = 10;
const P16_FLAGS: u32 = 12;
/// nFromPage, nToPage, nMinPage, nMaxPage and nCopies.
const P16_PAGES: u32 = 16;
const PAGE_WORDS: u32 = 5;
/// GlobalAlloc's GMEM_FIXED | GMEM_ZEROINIT.
const GPTR: u32 = 0x0040;

/// COMMDLG's PrintDlg(pd16), the PRINTDLG at `pd16` (flat): PrintDlgA
/// of a PRINTDLGA made of it, with copies of its DEVMODE and DEVNAMES,
/// whose answers go back into it as 16-bit blocks (`back16`). The
/// DEVNAMES names the printer's own driver, as Windows 98's 16-bit
/// COMMDLG gives a Windows 3.1 program its printer's driver, where a
/// Win32 program gets the spooler's.
pub fn print_dlg16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pd16 = args[0];
    if pd16 == 0 || !cpu.bus.guest_probe(pd16, PD16_SIZE as usize, true) {
        set_extended_error(cpu, CDERR_INITIALIZATION);
        return Some(0);
    }
    if cpu.bus.guest_read_32(pd16) != PD16_SIZE {
        set_extended_error(cpu, CDERR_STRUCTSIZE);
        return Some(0);
    }
    let pd = kernel32(cpu, "GlobalAlloc", &[GPTR, PD_SIZE])?;
    if pd == 0 {
        set_extended_error(cpu, CDERR_MEMALLOCFAILURE);
        return Some(0);
    }
    let mode16 = read16(cpu, pd16 + P16_DEVMODE);
    let names16 = read16(cpu, pd16 + P16_DEVNAMES);
    let mode = block16_to32(cpu, mode16)?;
    let names = block16_to32(cpu, names16)?;
    // The flags as they are, so that `start` logs a hook or a template
    // it doesn't use, as for a Win32 program.
    let flags = cpu.bus.guest_read_32(pd16 + P16_FLAGS);
    let owner = read16(cpu, pd16 + P16_OWNER);
    let fields = [
        (0, PD_SIZE),
        (P_OWNER, owner),
        (P_DEVMODE, mode),
        (P_DEVNAMES, names),
        (P_FLAGS, flags),
    ];
    for (at, v) in fields {
        cpu.bus.guest_write_32(pd + at, v);
    }
    for i in 0..PAGE_WORDS {
        let v = cpu.bus.guest_read_16(pd16 + P16_PAGES + 2 * i);
        cpu.bus.guest_write_16(pd + P_FROM + 2 * i, v);
    }
    let result = start(cpu, pd, pd16)?;
    back16(cpu, pd, pd16, result)
}

/// PrintDlgA's `result` for the PRINTDLG at `pd16`, from the PRINTDLGA
/// at `pd` made of it: on TRUE its DC, flags, pages and copies, and its
/// DEVMODE and DEVNAMES in 16-bit blocks, the program's own if it gave
/// them; then the PRINTDLGA and its blocks go.
fn back16(cpu: &mut Cpu, pd: u32, pd16: u32, result: u32) -> Option<u32> {
    let mode = cpu.bus.guest_read_32(pd + P_DEVMODE);
    let names = cpu.bus.guest_read_32(pd + P_DEVNAMES);
    if result != 0 {
        let hdc = cpu.bus.guest_read_32(pd + P_DC);
        cpu.bus.guest_write_16(pd16 + P16_DC, hdc as u16);
        let custom = cpu.bus.guest_read_32(pd16 + P16_FLAGS) & PD_CUSTOM;
        let flags = (cpu.bus.guest_read_32(pd + P_FLAGS) & !PD_CUSTOM) | custom;
        cpu.bus.guest_write_32(pd16 + P16_FLAGS, flags);
        for i in 0..PAGE_WORDS {
            let v = cpu.bus.guest_read_16(pd + P_FROM + 2 * i);
            cpu.bus.guest_write_16(pd16 + P16_PAGES + 2 * i, v);
        }
        for (block, at) in [(mode, P16_DEVMODE), (names, P16_DEVNAMES)] {
            let old = cpu.bus.guest_read_16(pd16 + at);
            let h = block32_to16(cpu, block, old)?;
            cpu.bus.guest_write_16(pd16 + at, h);
        }
    }
    for h in [mode, names, pd] {
        if h != 0 {
            kernel32(cpu, "GlobalFree", &[h])?;
        }
    }
    Some(result)
}

/// A copy of the 16-bit global block `h16` in a new 32-bit one, its
/// handle; 0 for none.
fn block16_to32(cpu: &mut Cpu, h16: u32) -> Option<u32> {
    use crate::win16::global;
    let h16 = h16 as u16;
    if h16 == 0 {
        return Some(0);
    }
    let sel = global::lock(cpu, h16);
    if sel == 0 {
        return Some(0);
    }
    let at = crate::win16::linear(cpu, (sel as u32) << 16);
    let mut bytes = vec![0u8; global::size(cpu, h16) as usize];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    global::unlock(cpu, h16);
    put_block(cpu, 0, &bytes)
}

/// The 32-bit block `h32` in the 16-bit block `h16`, reallocated to its
/// size, or in a new one the running task owns: its handle, `h16` when
/// there is no `h32` or no memory.
fn block32_to16(cpu: &mut Cpu, h32: u32, h16: u16) -> Option<u16> {
    use crate::win16::global;
    if h32 == 0 {
        return Some(h16);
    }
    let size = kernel32(cpu, "GlobalSize", &[h32])?;
    let at = kernel32(cpu, "GlobalLock", &[h32])?;
    let mut bytes = vec![0u8; size as usize];
    if at != 0 {
        cpu.bus.guest_read_bytes(at, &mut bytes);
    }
    kernel32(cpu, "GlobalUnlock", &[h32])?;
    let mut h = 0;
    if h16 != 0 {
        h = global::realloc(cpu, h16, size, global::GMEM_MOVEABLE);
    }
    if h == 0 {
        let task = crate::win16::current_task(cpu);
        let owner = task.map_or(0, |t| cpu.bus.win32.win16.tasks[t].handle);
        let flags = global::GMEM_MOVEABLE | global::GMEM_ZEROINIT;
        h = global::alloc(cpu, flags, size, owner, false);
    }
    if h == 0 {
        return Some(h16);
    }
    let sel = global::lock(cpu, h);
    let at = crate::win16::linear(cpu, (sel as u32) << 16);
    if at != 0 {
        cpu.bus.guest_write_bytes(at, &bytes);
    }
    global::unlock(cpu, h);
    Some(h)
}

fn read16(cpu: &mut Cpu, at: u32) -> u32 {
    cpu.bus.guest_read_16(at) as u32
}

/// Start PrintDlgA for the PRINTDLGA at `pd`, made of the PRINTDLG of
/// a Windows 3.1 program at `pd16` when that isn't 0.
fn start(cpu: &mut Cpu, pd: u32, pd16: u32) -> Option<u32> {
    let win16 = pd16 != 0;
    if pd == 0 || !cpu.bus.guest_probe(pd, PD_SIZE as usize, true) {
        set_extended_error(cpu, CDERR_INITIALIZATION);
        return Some(0);
    }
    if cpu.bus.guest_read_32(pd) != PD_SIZE {
        set_extended_error(cpu, CDERR_STRUCTSIZE);
        return Some(0);
    }
    let flags = cpu.bus.guest_read_32(pd + P_FLAGS);
    set_extended_error(cpu, 0);
    if flags & PD_CUSTOM != 0 {
        cpu.bus.log_string(&format!(
            "[W32] PrintDlg: the program's hook or template isn't used (flags {:08X})",
            flags
        ));
    }
    if !cpu.bus.windows_printer() {
        set_extended_error(cpu, PDERR_NODEFAULTPRN);
        return Some(0);
    }
    if flags & PD_RETURNDEFAULT != 0 {
        let handles =
            cpu.bus.guest_read_32(pd + P_DEVMODE) | cpu.bus.guest_read_32(pd + P_DEVNAMES);
        if handles != 0 {
            set_extended_error(cpu, PDERR_RETDEFFAILURE);
            return Some(0);
        }
        let mode = put_devmode(cpu, 0, false)?;
        cpu.bus.guest_write_32(pd + P_DEVMODE, mode);
        return finish(cpu, pd, win16);
    }
    // COMDLG32 imports COMCTL32: map it in a program that doesn't, as
    // the file dialogs do.
    crate::win32::loader::map_builtin_named(cpu, "COMCTL32.DLL")?;
    let words = if flags & PD_PRINTSETUP != 0 {
        setup_template()
    } else {
        print_template(cpu, pd, flags)
    };
    let owner = cpu.bus.guest_read_32(pd + P_OWNER);
    let mut o = Ops::new();
    o.write(B_TEMPLATE, &words);
    let target = user32::address_of(cpu, "DialogBoxIndirectParamA");
    o.call(
        target,
        &[
            Arg::V(DLL.base),
            Arg::S(B_TEMPLATE),
            Arg::V(owner),
            Arg::V(super::address_of("PrintDlgProc")),
            Arg::V(pd),
        ],
    );
    o.then(T_END, &[pd, pd16]);
    o.run(cpu, 0, 0)
}

/// Whether the program's DEVMODE, if it gave one, asks for landscape.
fn program_landscape(cpu: &mut Cpu, pd: u32) -> Option<bool> {
    let handle = cpu.bus.guest_read_32(pd + P_DEVMODE);
    if handle == 0 {
        return Some(false);
    }
    let at = kernel32(cpu, "GlobalLock", &[handle])?;
    let landscape = print::landscape(cpu, at);
    if at != 0 {
        kernel32(cpu, "GlobalUnlock", &[handle])?;
    }
    Some(landscape)
}

/// The Print dialog's template (Windows 98's PRINT32), its controls set
/// from the PRINTDLGA at `pd`: the pages and copies it asks for, and
/// those the flags turn off disabled.
fn print_template(cpu: &mut Cpu, pd: u32, flags: u32) -> Vec<u32> {
    let style = DS_MODALFRAME | DS_3DLOOK | WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let mut t = Template::new(style, (32, 32, 288, 186), "Print");
    let v = WS_VISIBLE;
    let button = v | WS_GROUP | WS_TABSTOP;
    t.item(
        button | BS_DEFPUSHBUTTON,
        (180, 164, 48, 14),
        IDOK,
        ATOM_BUTTON,
        "OK",
    );
    t.item(button, (232, 164, 48, 14), IDCANCEL, ATOM_BUTTON, "Cancel");
    printer_box(&mut t, CMB4);

    t.item(
        v | BS_GROUPBOX | WS_GROUP,
        (160, 92, 120, 64),
        GRP2,
        ATOM_BUTTON,
        "Copies",
    );
    let devmode_copies = flags & PD_USEDEVMODECOPIES != 0;
    let off = |disabled: bool| if disabled { WS_DISABLED } else { 0 };
    let label = v | off(devmode_copies);
    t.item(
        label,
        (168, 108, 68, 8),
        STC5,
        ATOM_STATIC,
        "Number of &copies:",
    );
    let copies = if devmode_copies {
        1
    } else {
        read16(cpu, pd + P_COPIES).max(1)
    };
    let edit = v | WS_BORDER | WS_GROUP | WS_TABSTOP | ES_NUMBER;
    t.item(
        edit | off(devmode_copies),
        (240, 106, 32, 12),
        EDT3,
        ATOM_EDIT,
        &copies.to_string(),
    );
    t.item(
        button | BS_AUTOCHECKBOX | off(devmode_copies),
        (240, 130, 36, 12),
        CHX2,
        ATOM_BUTTON,
        "C&ollate",
    );

    let style = v | BS_GROUPBOX | WS_GROUP;
    t.item(style, (8, 92, 144, 64), GRP1, ATOM_BUTTON, "Print range");
    let radio = v | BS_AUTORADIOBUTTON;
    t.item(
        radio | WS_GROUP | WS_TABSTOP,
        (16, 106, 64, 12),
        RAD1,
        ATOM_BUTTON,
        "&All",
    );
    let no_pages = off(!pages_allowed(cpu, pd, flags));
    t.item(
        radio | no_pages,
        (16, 122, 36, 12),
        RAD3,
        ATOM_BUTTON,
        "Pa&ges",
    );
    let no_selection = off(flags & PD_NOSELECTION != 0);
    let rect = (16, 138, 64, 12);
    t.item(radio | no_selection, rect, RAD2, ATOM_BUTTON, "&Selection");
    let page = |cpu: &mut Cpu, field: u32| match read16(cpu, pd + field) {
        0xFFFF => String::new(),
        n => n.to_string(),
    };
    let (from, to) = if no_pages == 0 {
        (page(cpu, P_FROM), page(cpu, P_TO))
    } else {
        (String::new(), String::new())
    };
    t.item(edit | no_pages, (74, 122, 26, 12), EDT1, ATOM_EDIT, &from);
    t.item(edit | no_pages, (118, 122, 26, 12), EDT2, ATOM_EDIT, &to);
    let label = v | SS_RIGHT | no_pages;
    t.item(label, (52, 124, 20, 8), STC2, ATOM_STATIC, "&from:");
    t.item(label, (100, 124, 16, 8), STC3, ATOM_STATIC, "&to:");
    t.words()
}

/// Whether the Print dialog lets the user choose pages: not with
/// PD_NOPAGENUMS, nor when nMinPage equals nMaxPage, where Windows
/// disables the Pages button and the page boxes too.
fn pages_allowed(cpu: &mut Cpu, pd: u32, flags: u32) -> bool {
    flags & PD_NOPAGENUMS == 0 && read16(cpu, pd + P_MIN) != read16(cpu, pd + P_MAX)
}

/// The Print Setup dialog's template (Windows 98's PRINT32_SETUP): the
/// printer's one paper, its source, and the orientation, which the
/// dialog checks as it starts (`init`).
fn setup_template() -> Vec<u32> {
    let style = DS_MODALFRAME | DS_3DLOOK | WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let mut t = Template::new(style, (32, 32, 288, 178), "Print Setup");
    let v = WS_VISIBLE;
    let button = v | WS_GROUP | WS_TABSTOP;
    t.item(
        button | BS_DEFPUSHBUTTON,
        (180, 156, 48, 14),
        IDOK,
        ATOM_BUTTON,
        "OK",
    );
    t.item(button, (232, 156, 48, 14), IDCANCEL, ATOM_BUTTON, "Cancel");
    printer_box(&mut t, CMB1);
    let group = v | BS_GROUPBOX | WS_GROUP;
    t.item(group, (8, 92, 164, 56), GRP2, ATOM_BUTTON, "Paper");
    t.item(v, (16, 108, 36, 8), STC2, ATOM_STATIC, "Si&ze:");
    let combo = v | CBS_DROPDOWNLIST | WS_VSCROLL | WS_GROUP | WS_TABSTOP;
    t.item(combo, (52, 106, 112, 112), CMB2, ATOM_COMBOBOX, "");
    t.item(v, (16, 128, 36, 8), STC3, ATOM_STATIC, "&Source:");
    t.item(combo, (52, 126, 112, 112), CMB3, ATOM_COMBOBOX, "");
    t.item(group, (180, 92, 100, 56), GRP3, ATOM_BUTTON, "Orientation");
    let radio = v | BS_AUTORADIOBUTTON;
    let rect = (224, 106, 52, 12);
    t.item(
        radio | WS_GROUP | WS_TABSTOP,
        rect,
        RAD1,
        ATOM_BUTTON,
        "P&ortrait",
    );
    t.item(radio, (224, 126, 52, 12), RAD2, ATOM_BUTTON, "L&andscape");
    t.words()
}

/// The Printer group of both dialogs, its name box `combo`: the
/// printer's name, status, type, port and comment.
fn printer_box(t: &mut Template, combo: u32) {
    let v = WS_VISIBLE;
    let group = v | BS_GROUPBOX | WS_GROUP;
    t.item(group, (8, 4, 272, 84), GRP4, ATOM_BUTTON, "Printer");
    t.item(v, (16, 20, 36, 8), STC6, ATOM_STATIC, "&Name:");
    let style = v | CBS_DROPDOWNLIST | WS_VSCROLL | WS_GROUP | WS_TABSTOP;
    t.item(style, (52, 18, 152, 152), combo, ATOM_COMBOBOX, "");
    let label = v | SS_NOPREFIX;
    let rows = [
        (36, STC8, "Status:", STC12, "Default printer; Ready"),
        (48, STC7, "Type:", STC11, print::DEVICE),
        (60, STC10, "Where:", STC14, print::PORT),
        (72, STC9, "Comment:", STC13, ""),
    ];
    for (y, name_id, name, value_id, value) in rows {
        t.item(label, (16, y, 36, 10), name_id, ATOM_STATIC, name);
        t.item(label, (60, y, 212, 10), value_id, ATOM_STATIC, value);
    }
}

/// The name of the printer's paper, as Windows 98's HP LaserJet driver
/// names its papers.
fn paper_name(cpu: &Cpu) -> String {
    use crate::printer::Paper;
    match cpu.bus.printer_settings.paper {
        Paper::Letter => "Letter 8 1/2 x 11 in".into(),
        Paper::Legal => "Legal 8 1/2 x 14 in".into(),
        Paper::A4 => "A4 210 x 297 mm".into(),
        Paper::Custom(w, h) => format!("Custom {} x {} in", w as f64 / 100.0, h as f64 / 100.0),
    }
}

/// The dialogs' procedure, "PrintDlgProc": WM_INITDIALOG keeps the
/// PRINTDLGA and fills the boxes; OK and Cancel end the dialog.
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, msg, wp, lp] = args[..] else {
        return Some(0);
    };
    match msg {
        WM_INITDIALOG => {
            call_builtin(cpu, "USER32.DLL", "SetWindowLongA", &[hwnd, DWL_USER, lp])?;
            init(cpu, hwnd, lp).run(cpu, hwnd, 1)
        }
        WM_COMMAND if wp & 0xFFFF == IDOK => {
            let pd = call_builtin(cpu, "USER32.DLL", "GetWindowLongA", &[hwnd, DWL_USER])?;
            let flags = cpu.bus.guest_read_32(pd + P_FLAGS);
            let mut o = Ops::new();
            if flags & PD_PRINTSETUP != 0 {
                keep_check(cpu, &mut o, hwnd, RAD2, 0);
                o.then(T_SETUP_OK, &[]);
            } else {
                keep_check(cpu, &mut o, hwnd, RAD2, 0);
                keep_check(cpu, &mut o, hwnd, RAD3, 1);
                keep_int(cpu, &mut o, hwnd, EDT1, 2);
                keep_int(cpu, &mut o, hwnd, EDT2, 3);
                keep_int(cpu, &mut o, hwnd, EDT3, 4);
                keep_check(cpu, &mut o, hwnd, CHX2, 5);
                o.then(T_PRINT_OK, &[]);
            }
            o.run(cpu, hwnd, 1)
        }
        WM_COMMAND if wp & 0xFFFF == IDCANCEL => {
            let mut o = Ops::new();
            o.user(cpu, "EndDialog", &[hwnd, 0]);
            o.run(cpu, hwnd, 1)
        }
        _ => Some(0),
    }
}

/// WM_INITDIALOG: the printer in the name box, and the buttons the
/// PRINTDLGA at `pd` checks.
fn init(cpu: &mut Cpu, dlg: u32, pd: u32) -> Ops {
    let mut o = Ops::new();
    let flags = cpu.bus.guest_read_32(pd + P_FLAGS);
    let setup = flags & PD_PRINTSETUP != 0;
    let names = item(cpu, dlg, if setup { CMB1 } else { CMB4 });
    o.send_text(cpu, names, CB_ADDSTRING, 0, print::DEVICE);
    o.send(cpu, names, CB_SETCURSEL, 0, 0);
    if setup {
        let landscape = program_landscape(cpu, pd).unwrap_or(false);
        let paper = item(cpu, dlg, CMB2);
        let name = paper_name(cpu);
        o.send_text(cpu, paper, CB_ADDSTRING, 0, &name);
        o.send(cpu, paper, CB_SETCURSEL, 0, 0);
        let source = item(cpu, dlg, CMB3);
        o.send_text(cpu, source, CB_ADDSTRING, 0, "Auto Select");
        o.send(cpu, source, CB_SETCURSEL, 0, 0);
        let checked = if landscape { RAD2 } else { RAD1 };
        o.user(cpu, "CheckRadioButton", &[dlg, RAD1, RAD2, checked]);
    } else {
        let checked = if flags & PD_PAGENUMS != 0 && pages_allowed(cpu, pd, flags) {
            RAD3
        } else if flags & PD_SELECTION != 0 && flags & PD_NOSELECTION == 0 {
            RAD2
        } else {
            RAD1
        };
        o.user(cpu, "CheckRadioButton", &[dlg, RAD1, RAD3, checked]);
        if flags & PD_COLLATE != 0 && flags & PD_USEDEVMODECOPIES == 0 {
            o.user(cpu, "CheckDlgButton", &[dlg, CHX2, 1]);
        }
    }
    o
}

/// The child of `dlg` with the id `id`, or 0.
fn item(cpu: &mut Cpu, dlg: u32, id: u32) -> u32 {
    super::filedlg::item(cpu, dlg, id)
}

/// Keep whether the button `id` is checked, as the answer `slot`.
fn keep_check(cpu: &Cpu, o: &mut Ops, dlg: u32, id: u32, slot: u32) {
    o.user(cpu, "IsDlgButtonChecked", &[dlg, id]);
    o.then(T_KEEP, &[slot]);
}

/// Keep the number in the edit box `id`, as the answer `slot`.
fn keep_int(cpu: &Cpu, o: &mut Ops, dlg: u32, id: u32, slot: u32) {
    let target = user32::address_of(cpu, "GetDlgItemInt");
    let translated = Arg::S(TRANSLATED + 4 * slot);
    o.call(target, &[Arg::V(dlg), Arg::V(id), translated, Arg::V(0)]);
    o.then(T_KEEP, &[slot]);
}

// The continuations.
const T_END: u16 = PRINT_FIRST;
const T_KEEP: u16 = PRINT_FIRST + 1;
const T_PRINT_OK: u16 = PRINT_FIRST + 2;
const T_SETUP_OK: u16 = PRINT_FIRST + 3;

/// The continuations of PrintDlgA's scripts.
pub fn then(cpu: &mut Cpu, id: u16, c: &mut Ctx) -> Vec<Op> {
    match id {
        T_END => {
            let (pd, pd16) = (c.word(0), c.word(1));
            let mut result = match c.last {
                1 => finish(cpu, pd, pd16 != 0).unwrap_or(0),
                0 => 0,
                _ => {
                    set_extended_error(cpu, CDERR_DIALOGFAILURE);
                    0
                }
            };
            if pd16 != 0 {
                result = back16(cpu, pd, pd16, result).unwrap_or(0);
            }
            vec![Op::Return(Arg::V(result))]
        }
        T_KEEP => {
            cpu.bus
                .guest_write_32(c.scratch + KEPT + 4 * c.word(0), c.last);
            Vec::new()
        }
        T_PRINT_OK => print_ok(cpu, c).unwrap_or_default(),
        T_SETUP_OK => setup_ok(cpu, c).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The answer `slot` a continuation kept, and whether GetDlgItemInt
/// read a number there.
fn kept(cpu: &mut Cpu, c: &Ctx, slot: u32) -> (u32, bool) {
    let value = cpu.bus.guest_read_32(c.scratch + KEPT + 4 * slot);
    let translated = cpu.bus.guest_read_32(c.scratch + TRANSLATED + 4 * slot) != 0;
    (value, translated)
}

/// OK in the Print dialog: the range, the pages and the copies chosen
/// go into the PRINTDLGA, with the printer's DEVMODE, and the dialog
/// ends; pages out of the program's range are refused with a message,
/// as Windows refuses them.
fn print_ok(cpu: &mut Cpu, c: &Ctx) -> Option<Vec<Op>> {
    let dlg = c.hwnd;
    let pd = call_builtin(cpu, "USER32.DLL", "GetWindowLongA", &[dlg, DWL_USER])?;
    let mut flags = cpu.bus.guest_read_32(pd + P_FLAGS);
    let selection = kept(cpu, c, 0).0 == 1;
    let pages = kept(cpu, c, 1).0 == 1;
    let (from, from_ok) = kept(cpu, c, 2);
    let (to, to_ok) = kept(cpu, c, 3);
    let (copies, copies_ok) = kept(cpu, c, 4);
    let collate = kept(cpu, c, 5).0 == 1;
    let mut o = Ops::new();
    if pages {
        let (min, max) = (read16(cpu, pd + P_MIN), read16(cpu, pd + P_MAX));
        let fits = |n: u32| (min..=max).contains(&n);
        if !from_ok || !to_ok || !fits(from) || !fits(to) || from > to {
            let text = format!(
                "This value does not lie within the page range.\n\
                 Please enter a value between {} and {}.",
                min, max
            );
            o.message_box(cpu, dlg, &text, "Print", MB_OK | MB_ICONEXCLAMATION);
            return Some(o.0);
        }
        cpu.bus.guest_write_16(pd + P_FROM, from as u16);
        cpu.bus.guest_write_16(pd + P_TO, to as u16);
    }
    let devmode_copies = flags & PD_USEDEVMODECOPIES != 0;
    flags &= !(PD_SELECTION | PD_PAGENUMS | PD_COLLATE);
    if pages {
        flags |= PD_PAGENUMS;
    } else if selection {
        flags |= PD_SELECTION;
    }
    if collate && !devmode_copies {
        flags |= PD_COLLATE;
    }
    cpu.bus.guest_write_32(pd + P_FLAGS, flags);
    let copies = if devmode_copies || !copies_ok {
        1
    } else {
        copies.clamp(1, 9999)
    };
    cpu.bus.guest_write_16(pd + P_COPIES, copies as u16);
    let landscape = program_landscape(cpu, pd)?;
    let old = cpu.bus.guest_read_32(pd + P_DEVMODE);
    let mode = put_devmode(cpu, old, landscape)?;
    cpu.bus.guest_write_32(pd + P_DEVMODE, mode);
    o.user(cpu, "EndDialog", &[dlg, 1]);
    Some(o.0)
}

/// OK in the Print Setup dialog: the orientation chosen goes into the
/// printer's DEVMODE, and the dialog ends.
fn setup_ok(cpu: &mut Cpu, c: &Ctx) -> Option<Vec<Op>> {
    let dlg = c.hwnd;
    let pd = call_builtin(cpu, "USER32.DLL", "GetWindowLongA", &[dlg, DWL_USER])?;
    let landscape = kept(cpu, c, 0).0 == 1;
    let old = cpu.bus.guest_read_32(pd + P_DEVMODE);
    let mode = put_devmode(cpu, old, landscape)?;
    cpu.bus.guest_write_32(pd + P_DEVMODE, mode);
    let mut o = Ops::new();
    o.user(cpu, "EndDialog", &[dlg, 1]);
    Some(o.0)
}

/// The printer chosen: the PRINTDLGA at `pd` gets its DEVNAMES, and its
/// DC or information context if the flags ask for one, made with the
/// DEVMODE there. TRUE, or FALSE when the memory or the DC can't be
/// had.
fn finish(cpu: &mut Cpu, pd: u32, win16: bool) -> Option<u32> {
    let old = cpu.bus.guest_read_32(pd + P_DEVNAMES);
    let names = put_devnames(cpu, old, win16)?;
    cpu.bus.guest_write_32(pd + P_DEVNAMES, names);
    let mode = cpu.bus.guest_read_32(pd + P_DEVMODE);
    if mode == 0 || names == 0 {
        set_extended_error(cpu, CDERR_MEMALLOCFAILURE);
        return Some(0);
    }
    let flags = cpu.bus.guest_read_32(pd + P_FLAGS);
    if flags & (PD_RETURNDC | PD_RETURNIC) != 0 {
        let at = kernel32(cpu, "GlobalLock", &[mode])?;
        let hdc = print::create(cpu, flags & PD_RETURNDC == 0, at);
        kernel32(cpu, "GlobalUnlock", &[mode])?;
        cpu.bus.guest_write_32(pd + P_DC, hdc);
        if hdc == 0 {
            set_extended_error(cpu, PDERR_CREATEICFAILURE);
            return Some(0);
        }
    }
    Some(1)
}

/// `bytes` in the global block `handle`, reallocated to their size, or
/// in a new block when `handle` is 0 or no block: the block's handle, 0
/// when there is no memory for it.
fn put_block(cpu: &mut Cpu, handle: u32, bytes: &[u8]) -> Option<u32> {
    let size = bytes.len() as u32;
    let mut h = 0;
    if handle != 0 {
        h = kernel32(cpu, "GlobalReAlloc", &[handle, size, GHND])?;
    }
    if h == 0 {
        h = kernel32(cpu, "GlobalAlloc", &[GHND, size])?;
    }
    if h == 0 {
        return Some(0);
    }
    let at = kernel32(cpu, "GlobalLock", &[h])?;
    if at != 0 && cpu.bus.guest_probe(at, bytes.len(), true) {
        cpu.bus.guest_write_bytes(at, bytes);
    }
    kernel32(cpu, "GlobalUnlock", &[h])?;
    Some(h)
}

/// The printer's DEVMODEA, landscape if `landscape`, in the block
/// `handle` (see `put_block`).
fn put_devmode(cpu: &mut Cpu, handle: u32, landscape: bool) -> Option<u32> {
    let m = devmode(cpu, landscape);
    put_block(cpu, handle, &m)
}

/// The printer's DEVMODEA, landscape if `landscape`.
pub(crate) fn devmode(cpu: &mut Cpu, landscape: bool) -> Vec<u8> {
    use crate::printer::Paper;
    let mut m = vec![0u8; DEVMODE_SIZE as usize];
    let name = print::DEVICE.as_bytes();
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
    put16(&mut m, 44, if landscape { 2 } else { 1 });
    put16(&mut m, 46, size);
    if let Some((length, width)) = custom {
        fields |= DM_PAPERLENGTH | DM_PAPERWIDTH;
        put16(&mut m, 48, length as u16);
        put16(&mut m, 50, width as u16);
    }
    m[40..44].copy_from_slice(&fields.to_le_bytes());
    put16(&mut m, 54, 1);
    let dpi = print::dpi(cpu) as u16;
    put16(&mut m, 58, dpi);
    put16(&mut m, 60, DMCOLOR_COLOR);
    put16(&mut m, 64, dpi);
    m
}

/// The printer's DEVNAMES, with the spooler's driver for a Win32
/// program and the printer's own for a Windows 3.1 one (`win16`), in
/// the block `handle` (see `put_block`).
fn put_devnames(cpu: &mut Cpu, handle: u32, win16: bool) -> Option<u32> {
    let driver = if win16 { print::DRIVER } else { "winspool" };
    let mut b = vec![0u8; 8];
    let mut offsets = Vec::new();
    for s in [driver, print::DEVICE, print::PORT] {
        offsets.push(b.len() as u16);
        b.extend_from_slice(s.as_bytes());
        b.push(0);
    }
    for (i, at) in offsets.into_iter().chain([DN_DEFAULTPRN]).enumerate() {
        b[2 * i..2 * i + 2].copy_from_slice(&at.to_le_bytes());
    }
    put_block(cpu, handle, &b)
}
