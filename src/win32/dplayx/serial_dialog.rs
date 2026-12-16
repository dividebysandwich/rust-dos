//! Port selection for a Serial connection with no compound COM settings.

use super::{SERIAL, objects, play};
use crate::cpu::Cpu;
use crate::win32::comdlg32::filedlg::{
    ATOM_BUTTON, ATOM_COMBOBOX, ATOM_STATIC, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
    DS_MODALFRAME, Template, WS_CAPTION, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::address_of as user32;

const IDOK: u32 = 1;
const IDCANCEL: u32 = 2;
const FIRST_FIELD: u32 = 100;
const BLOCK_SIZE: u32 = 1024;
const TEMPLATE: u32 = 32;
const WM_INITDIALOG: u32 = 0x110;
const WM_COMMAND: u32 = 0x111;
const DWL_USER: u32 = 8;
const DPERR_USERCANCEL: u32 = 0x8877_0118;
const OPEN: u32 = 0;
const PROC: u32 = 1;

type Field = (&'static str, &'static [(&'static str, u32)], usize);
const FIELDS: [Field; 5] = [
    (
        "Port",
        &[("COM1", 1), ("COM2", 2), ("COM3", 3), ("COM4", 4)],
        0,
    ),
    (
        "Baud rate",
        &[
            ("9600", 9600),
            ("19200", 19200),
            ("38400", 38400),
            ("57600", 57600),
            ("115200", 115200),
        ],
        3,
    ),
    ("Stop bits", &[("1 bit", 0), ("2 bits", 2)], 0),
    (
        "Parity",
        &[
            ("None", 0),
            ("Odd", 1),
            ("Even", 2),
            ("Mark", 3),
            ("Space", 4),
        ],
        0,
    ),
    (
        "Flow control",
        &[("None", 0), ("RTS", 2), ("DTR", 3), ("RTS/DTR", 4)],
        3,
    ),
];

pub(super) fn needed(cpu: &mut Cpu, id: usize) -> bool {
    play(cpu, id).provider == SERIAL
        && objects(cpu)[id]
            .as_ref()
            .is_some_and(|o| o.serial_settings.is_none())
}

pub(super) fn choose(cpu: &mut Cpu, id: usize) -> Option<u32> {
    task::start(
        cpu,
        task::DPLAY_SERIAL_DIALOG,
        vec![OPEN, id as u32],
        BLOCK_SIZE,
    )
}

pub(super) fn procedure(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, message, wp, lp] = args[..] else {
        return Some(0);
    };
    if !matches!(message, WM_INITDIALOG | WM_COMMAND) {
        return Some(0);
    }
    task::start(
        cpu,
        task::DPLAY_SERIAL_DIALOG,
        vec![PROC, hwnd, message, wp, lp, 0, 0],
        24,
    )
}

fn template() -> Template {
    let mut t = Template::new(
        WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME,
        (0, 0, 184, 116),
        "Serial Connection",
    );
    for (i, (label, _, _)) in FIELDS.iter().enumerate() {
        let y = 8 + 16 * i as i16;
        t.item(WS_VISIBLE, (8, y + 2, 55, 10), 0xffff, ATOM_STATIC, label);
        // CBS_DROPDOWNLIST and CBS_HASSTRINGS.
        t.item(
            WS_VISIBLE | WS_TABSTOP | 0x0203,
            (70, y, 103, 70),
            FIRST_FIELD + i as u32,
            ATOM_COMBOBOX,
            "",
        );
    }
    t.item(
        WS_VISIBLE | WS_TABSTOP | 1,
        (71, 94, 48, 14),
        IDOK,
        ATOM_BUTTON,
        "OK",
    );
    t.item(
        WS_VISIBLE | WS_TABSTOP,
        (126, 94, 48, 14),
        IDCANCEL,
        ATOM_BUTTON,
        "Cancel",
    );
    t
}

fn next(step: u16) -> Next {
    Next::call(0, &[], step)
}

fn item(cpu: &Cpu, hwnd: u32, index: usize, msg: u32, wp: u32, lp: u32, step: u16) -> Next {
    Next::call(
        user32(cpu, "SendDlgItemMessageA"),
        &[hwnd, FIRST_FIELD + index as u32, msg, wp, lp],
        step,
    )
}

pub(crate) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.var(0) == OPEN {
        return match t.step {
            0 => Next::call(user32(cpu, "GetActiveWindow"), &[], 1),
            1 => {
                let template = template();
                if template.0.len() > (BLOCK_SIZE - TEMPLATE) as usize {
                    return Next::Done(super::DPERR_UNAVAILABLE);
                }
                let block = t.scratch;
                cpu.bus.guest_write_bytes(block + TEMPLATE, &template.0);
                let callback = super::serial_dialog_address();
                Next::call(
                    user32(cpu, "DialogBoxIndirectParamA"),
                    &[0, block + TEMPLATE, value, callback, block],
                    2,
                )
            }
            2 if value == IDOK => {
                let id = t.var(1) as usize;
                let settings =
                    std::array::from_fn(|i| cpu.bus.guest_read_32(t.scratch + 4 * i as u32));
                let Some(Some(object)) = objects(cpu).get_mut(id) else {
                    return Next::Done(super::DPERR_INVALIDOBJECT);
                };
                *object.serial_settings = Some(settings);
                t.retry(cpu);
                Next::Stop
            }
            2 if value == IDCANCEL => Next::Done(DPERR_USERCANCEL),
            _ => Next::Done(super::DPERR_UNAVAILABLE),
        };
    }

    let hwnd = t.var(1);
    let field = t.var(5) as usize;
    let choice = t.var(6) as usize;
    match t.step {
        0 if t.var(2) == WM_INITDIALOG => Next::call(
            user32(cpu, "SetWindowLongA"),
            &[hwnd, DWL_USER, t.var(4)],
            1,
        ),
        1 if field == FIELDS.len() => Next::Done(1),
        1 => {
            let (_, choices, default) = FIELDS[field];
            if let Some((label, _)) = choices.get(choice) {
                cpu.bus.guest_write_bytes(t.scratch, label.as_bytes());
                cpu.bus.guest_write_8(t.scratch + label.len() as u32, 0);
                t.set(6, choice as u32 + 1);
                item(cpu, hwnd, field, CB_ADDSTRING, 0, t.scratch, 1)
            } else {
                t.set(5, field as u32 + 1);
                t.set(6, 0);
                item(cpu, hwnd, field, CB_SETCURSEL, default as u32, 0, 1)
            }
        }
        0 => match t.var(3) & 0xffff {
            IDOK => Next::call(user32(cpu, "GetWindowLongA"), &[hwnd, DWL_USER], 2),
            IDCANCEL => Next::call(user32(cpu, "EndDialog"), &[hwnd, IDCANCEL], 5),
            _ => Next::Done(0),
        },
        2 => {
            t.set(4, value);
            next(3)
        }
        3 if field == FIELDS.len() => Next::call(user32(cpu, "EndDialog"), &[hwnd, IDOK], 5),
        3 => item(cpu, hwnd, field, CB_GETCURSEL, 0, 0, 4),
        4 => {
            let (_, choices, default) = FIELDS[field];
            let setting = choices.get(value as usize).unwrap_or(&choices[default]).1;
            cpu.bus.guest_write_32(t.var(4) + 4 * field as u32, setting);
            t.set(5, field as u32 + 1);
            next(3)
        }
        _ => Next::Done(1),
    }
}
