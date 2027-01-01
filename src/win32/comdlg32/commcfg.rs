//! CommConfigDialogA's dialog: a serial port's rate, data bits, parity,
//! stop bits and flow control, in lists with the ids, items and results of
//! the dialog of Windows 98 SE (`fixtures/probe-comm-dcb/`, 6), worded and
//! laid out by us. Its page's button for the port's buffers and the one
//! for the defaults aren't there.
//!
//! It works as the Print dialog does (printdlg.rs): a modal dialog of a
//! template in memory, whose procedure keeps the program's COMMCONFIG in
//! DWL_USER. OK writes the choices into its DCB.

use super::DLL;
use super::filedlg::{
    ATOM_BUTTON, ATOM_COMBOBOX, ATOM_STATIC, B_TEMPLATE, CB_ADDSTRING, CB_SETCURSEL, COMM_FIRST,
    DS_3DLOOK, DS_MODALFRAME, IDCANCEL, IDOK, Ops, Template, WS_CAPTION, WS_GROUP, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use crate::cpu::Cpu;
use crate::win32::comctl32::call_builtin;
use crate::win32::comctl32::script::{Arg, Ctx, Op};
use crate::win32::kernel32::comm::{
    COMMCONFIG, CONFIG_DCB, DCB_BAUD, DCB_BYTESIZE, DCB_FLAGS, DCB_PARITY, DCB_STOPBITS, F_INX,
    F_OUTX, F_OUTX_CTS_FLOW, F_PARITY, RTS_CONTROL_HANDSHAKE, RTS_CONTROL_SHIFT,
};
use crate::win32::user32;
use crate::win32::user32::message::{WM_COMMAND, WM_INITDIALOG};

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_CANCELLED: u32 = 1223;

const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_GROUPBOX: u32 = 0x0007;
const SS_RIGHT: u32 = 0x0002;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const DWL_USER: u32 = 8;
const CB_GETCURSEL: u32 = 0x0147;

/// The group around the lists. Each list's label has the id before it.
const GROUP: u32 = 1046;
const RATE: u32 = 1048;
const SIZE: u32 = 1050;
const PARITY: u32 = 1052;
const STOP: u32 = 1054;
const FLOW: u32 = 1056;
const LISTS: [(u32, &str); 5] = [
    (RATE, "&Speed (bauds):"),
    (SIZE, "&Data bits:"),
    (PARITY, "&Parity:"),
    (STOP, "S&top bits:"),
    (FLOW, "&Flow control:"),
];

const RATES: [u32; 13] = [
    110, 300, 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115_200, 230_400, 460_800, 921_600,
];
const SIZES: [u8; 5] = [4, 5, 6, 7, 8];
/// The parities with their numbers in a DCB.
const PARITIES: [(&str, u8); 5] = [
    ("Even", 2),
    ("Odd", 1),
    ("None", 0),
    ("Mark", 3),
    ("Space", 4),
];
const STOPS: [&str; 3] = ["1", "1.5", "2"];
const FLOWS: [&str; 3] = ["Xon/Xoff", "RTS/CTS", "None"];
const FLOW_XON: usize = 0;
const FLOW_HARDWARE: usize = 1;
const FLOW_NONE: usize = 2;

// The continuations.
const T_END: u16 = COMM_FIRST;
const T_KEEP: u16 = COMM_FIRST + 1;
const T_OK: u16 = COMM_FIRST + 2;

/// CommConfigDialogA(name, owner, config): TRUE with the COMMCONFIG's DCB
/// as the user chose, or FALSE with ERROR_CANCELLED. The port has to be
/// there, and the structure's dwSize large enough.
pub(in crate::win32) fn comm_config_dialog(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, owner, config] = args else {
        unreachable!()
    };
    let Some(port) = crate::win32::kernel32::comm_config::named_port(cpu, name)? else {
        return Some(0);
    };
    if !cpu.bus.guest_probe(config, COMMCONFIG as usize, true) {
        return None;
    }
    if cpu.bus.guest_read_32(config) < COMMCONFIG {
        crate::win32::set_last_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(0);
    }
    // KERNEL32's program may have none of these.
    crate::win32::loader::map_builtin_named(cpu, "USER32.DLL")?;
    crate::win32::loader::map_builtin_named(cpu, DLL.name)?;
    crate::win32::loader::map_builtin_named(cpu, "COMCTL32.DLL")?;
    let mut o = Ops::new();
    o.write(B_TEMPLATE, &template(port));
    let target = user32::address_of(cpu, "DialogBoxIndirectParamA");
    o.call(
        target,
        &[
            Arg::V(DLL.base),
            Arg::S(B_TEMPLATE),
            Arg::V(owner),
            Arg::V(super::address_of("CommConfigDlgProc")),
            Arg::V(config),
        ],
    );
    o.then(T_END, &[]);
    o.run(cpu, 0, 0)
}

fn template(port: usize) -> Vec<u32> {
    let style = DS_MODALFRAME | DS_3DLOOK | WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let title = format!("COM{} Settings", port + 1);
    let mut t = Template::new(style, (32, 32, 204, 144), &title);
    let v = WS_VISIBLE;
    let group = v | BS_GROUPBOX | WS_GROUP;
    t.item(group, (8, 4, 188, 112), GROUP, ATOM_BUTTON, "Port");
    let combo = v | CBS_DROPDOWNLIST | WS_VSCROLL | WS_GROUP | WS_TABSTOP;
    for (i, (id, label)) in LISTS.into_iter().enumerate() {
        let y = 18 + 19 * i as i16;
        let style = v | SS_RIGHT | WS_GROUP;
        t.item(style, (14, y + 2, 68, 8), id - 1, ATOM_STATIC, label);
        t.item(combo, (88, y, 100, 92), id, ATOM_COMBOBOX, "");
    }
    let button = v | WS_GROUP | WS_TABSTOP;
    let ok = button | BS_DEFPUSHBUTTON;
    t.item(ok, (92, 124, 50, 14), IDOK, ATOM_BUTTON, "OK");
    t.item(button, (146, 124, 50, 14), IDCANCEL, ATOM_BUTTON, "Cancel");
    t.words()
}

/// The items of the list `id`.
fn items(id: u32) -> Vec<String> {
    let texts = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
    match id {
        RATE => RATES.iter().map(u32::to_string).collect(),
        SIZE => SIZES.iter().map(u8::to_string).collect(),
        PARITY => PARITIES.iter().map(|p| p.0.to_string()).collect(),
        STOP => texts(&STOPS),
        _ => texts(&FLOWS),
    }
}

/// The places in the lists that `dcb` has: 9600 bauds and 8 data bits
/// where a list hasn't got its own.
fn chosen(dcb: &[u8]) -> [usize; 5] {
    let word = |at: usize| u32::from_le_bytes([dcb[at], dcb[at + 1], dcb[at + 2], dcb[at + 3]]);
    let rate = RATES.iter().position(|&r| r == word(DCB_BAUD)).unwrap_or(5);
    let size = SIZES
        .iter()
        .position(|&s| s == dcb[DCB_BYTESIZE])
        .unwrap_or(4);
    let parity = PARITIES
        .iter()
        .position(|p| p.1 == dcb[DCB_PARITY])
        .unwrap_or(2);
    let stop = usize::from(dcb[DCB_STOPBITS]).min(2);
    let flags = word(DCB_FLAGS);
    let flow = if flags & F_OUTX_CTS_FLOW != 0 {
        FLOW_HARDWARE
    } else if flags & (F_OUTX | F_INX) != 0 {
        FLOW_XON
    } else {
        FLOW_NONE
    };
    [rate, size, parity, stop, flow]
}

/// Put the choices, by their places in the lists, into `dcb`. RTS is off
/// but in handshake with CTS.
fn choose(dcb: &mut [u8], [rate, size, parity, stop, flow]: [usize; 5]) {
    dcb[DCB_BAUD..DCB_BAUD + 4].copy_from_slice(&RATES[rate].to_le_bytes());
    dcb[DCB_BYTESIZE] = SIZES[size];
    dcb[DCB_PARITY] = PARITIES[parity].1;
    dcb[DCB_STOPBITS] = stop as u8;
    let at = DCB_FLAGS;
    let mut flags = u32::from_le_bytes([dcb[at], dcb[at + 1], dcb[at + 2], dcb[at + 3]]);
    flags &= !(F_PARITY | F_OUTX_CTS_FLOW | F_OUTX | F_INX | 3 << RTS_CONTROL_SHIFT);
    if PARITIES[parity].1 != 0 {
        flags |= F_PARITY;
    }
    flags |= match flow {
        FLOW_XON => F_OUTX | F_INX,
        FLOW_HARDWARE => F_OUTX_CTS_FLOW | RTS_CONTROL_HANDSHAKE << RTS_CONTROL_SHIFT,
        _ => 0,
    };
    dcb[at..at + 4].copy_from_slice(&flags.to_le_bytes());
}

fn read_dcb(cpu: &mut Cpu, config: u32) -> [u8; 28] {
    let mut dcb = [0; 28];
    cpu.bus.guest_read_bytes(config + CONFIG_DCB, &mut dcb);
    dcb
}

/// The dialog's procedure, "CommConfigDlgProc".
pub fn proc_(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    let mut o = Ops::new();
    match msg {
        WM_INITDIALOG => {
            call_builtin(cpu, "USER32.DLL", "SetWindowLongA", &[hwnd, DWL_USER, lp])?;
            let places = chosen(&read_dcb(cpu, lp));
            for ((id, _), place) in LISTS.into_iter().zip(places) {
                let list = super::filedlg::item(cpu, hwnd, id);
                for text in items(id) {
                    o.send_text(cpu, list, CB_ADDSTRING, 0, &text);
                }
                o.send(cpu, list, CB_SETCURSEL, place as u32, 0);
            }
        }
        WM_COMMAND if wp & 0xFFFF == IDOK => {
            for (slot, (id, _)) in LISTS.into_iter().enumerate() {
                let list = super::filedlg::item(cpu, hwnd, id);
                o.send(cpu, list, CB_GETCURSEL, 0, 0);
                o.then(T_KEEP, &[slot as u32]);
            }
            o.then(T_OK, &[]);
        }
        WM_COMMAND if wp & 0xFFFF == IDCANCEL => {
            o.user(cpu, "EndDialog", &[hwnd, 0]);
        }
        _ => return Some(0),
    }
    o.run(cpu, hwnd, 1)
}

/// The continuations of the dialog's scripts.
pub fn then(cpu: &mut Cpu, id: u16, c: &mut Ctx) -> Vec<Op> {
    match id {
        T_END => {
            let done = c.last == 1;
            let error = if done { 0 } else { ERROR_CANCELLED };
            crate::win32::set_last_error(cpu, error);
            vec![Op::Return(Arg::V(u32::from(done)))]
        }
        T_KEEP => {
            let at = c.scratch + B_TEMPLATE + 4 * c.word(0);
            cpu.bus.guest_write_32(at, c.last);
            Vec::new()
        }
        T_OK => end(cpu, c).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// OK: what the lists gave goes into the COMMCONFIG, and the dialog ends.
fn end(cpu: &mut Cpu, c: &Ctx) -> Option<Vec<Op>> {
    let config = call_builtin(cpu, "USER32.DLL", "GetWindowLongA", &[c.hwnd, DWL_USER])?;
    let mut dcb = read_dcb(cpu, config);
    let mut places = chosen(&dcb);
    for (i, (place, (id, _))) in places.iter_mut().zip(LISTS).enumerate() {
        let now = cpu.bus.guest_read_32(c.scratch + B_TEMPLATE + 4 * i as u32);
        if (now as usize) < items(id).len() {
            *place = now as usize;
        }
    }
    choose(&mut dcb, places);
    cpu.bus.guest_write_bytes(config + CONFIG_DCB, &dcb);
    let mut o = Ops::new();
    o.user(cpu, "EndDialog", &[c.hwnd, 1]);
    Some(o.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fixtures/probe-comm-dcb, 6a and 6c: the flags, the size, parity and
    /// stop bits that each choice gives, from the default configuration.
    #[test]
    fn choices_make_the_dcb_of_windows_98() {
        let mut dcb = [0; 28];
        dcb[4..8].copy_from_slice(&9600u32.to_le_bytes());
        dcb[8..12].copy_from_slice(&0x3311u32.to_le_bytes());
        dcb[DCB_BYTESIZE] = 8;
        assert_eq!(chosen(&dcb), [5, 4, 2, 0, FLOW_XON]);
        for (places, rate, flags, line) in [
            ([5, 4, 2, 0, 0], 9600, 0x0311, [8, 0, 0]),
            ([0, 0, 0, 0, 0], 110, 0x0313, [4, 2, 0]),
            ([2, 2, 2, 2, 2], 1200, 0x0011, [6, 0, 2]),
            ([4, 4, 4, 2, 2], 4800, 0x0013, [8, 4, 2]),
            ([1, 1, 1, 1, 1], 300, 0x2017, [5, 1, 1]),
        ] {
            let mut to = dcb;
            choose(&mut to, places);
            let mut want = dcb;
            want[4..8].copy_from_slice(&u32::to_le_bytes(rate));
            want[8..12].copy_from_slice(&u32::to_le_bytes(flags));
            want[DCB_BYTESIZE..DCB_BYTESIZE + 3].copy_from_slice(&line);
            assert_eq!(to, want);
            assert_eq!(chosen(&to)[4], places[4]);
        }
        // A rate and a size that aren't in the lists (6f).
        dcb[4] = 1;
        dcb[DCB_BYTESIZE] = 9;
        assert_eq!(chosen(&dcb)[..2], [5, 4]);
    }
}
