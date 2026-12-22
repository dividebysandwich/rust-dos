//! CDialog::OnInitDialog, and the resource of type 240 with which a
//! program's resource editor fills a dialog's list and combo boxes. See
//! fixtures/probe-mfc42-dialog-init. The numbers are MFC42 6.00's: 4.21
//! passes over the extended combo boxes.

use super::super::user32::controls::listbox::{LB_ADDSTRING, LB_ERR};
use super::super::user32::window::{GW_HWNDNEXT, get_top_window, get_window};
use super::super::{kernel32, task, user32};
use super::{Cpu, Next, Task, address, get, hwnd, member, messages, put, resource_lookup, state};

const INIT: u32 = 140;
const NAMED: u32 = 141;
const DATA: u32 = 142;
pub(super) const KINDS: std::ops::RangeInclusive<u32> = 140..=142;

const DATA_RESOURCE: u32 = 240;
const CB_ADDSTRING: u32 = 0x143;
/// The numbers that 16-bit Windows gives the two messages.
const LB_ADDSTRING_16: u32 = 0x401;
const CB_ADDSTRING_16: u32 = 0x403;
/// MFC's own number for a string of an extended combo box, which gets
/// CBEM_INSERTITEM with a COMBOBOXEXITEM: the text, after the last item.
const CBEX_ADDSTRING: u32 = 0x1234;
const CBEM_INSERTITEMA: u32 = 0x401;
const CBEIF_TEXT: u32 = 1;
const ITEM_SIZE: u32 = 36;
/// Tells a new window's children that all of them are there.
const WM_INITIALUPDATE: u32 = 0x364;
/// The button that a dialog shows only if the program has help.
const HELP_COMMAND: u32 = 0xE146;
const SW_HIDE: u32 = 0;
const SW_SHOW: u32 = 5;

/// CDialog's fields: the resource's name, and data that the program gave.
const TEMPLATE_NAME: u32 = 68;
const INIT_DATA: u32 = 80;
const ON_CMD_MSG: u32 = 5;
const GET_MAIN_WND: u32 = 31;

/// INIT's steps.
const EXCHANGE: u16 = 1;
const HELP: u16 = 2;
const MAIN_WINDOW: u16 = 3;
const APPLICATION: u16 = 4;
const SHOW: u16 = 5;
const SHOWN: u16 = 6;
const FAILED: u16 = 7;

pub(super) fn on_init_dialog(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // The scratch space holds what a query for a handler finds.
    task::start(cpu, task::MFC42, vec![INIT, cpu.ecx()], 8)
}

/// CWnd::ExecuteDlgInit(name).
pub(super) fn execute_named(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![NAMED, cpu.ecx(), args[0]], 0)
}

/// CWnd::ExecuteDlgInit(data).
pub(super) fn execute_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // The variables: the object, the next entry and the child window told
    // last.
    let vars = vec![DATA, cpu.ecx(), args[0], 0];
    task::start(cpu, task::MFC42, vars, ITEM_SIZE)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        INIT => init_step(cpu, t, value),
        NAMED if t.step == 0 => match named_data(cpu, t.var(2)) {
            Some(data) => method(cpu, t.var(1), "CWnd_ExecuteDlgInitData", data, 1),
            None => Next::Stop,
        },
        NAMED => Next::Done(value),
        _ => data_step(cpu, t, value),
    }
}

/// Call a method of the object that isn't virtual.
fn method(cpu: &mut Cpu, obj: u32, name: &str, arg: u32, step: u16) -> Next {
    let target = address(cpu, name);
    cpu.set_ecx(obj);
    Next::call(target, &[arg], step)
}

fn init_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let obj = t.var(1);
    let query = [HELP_COMMAND, 0, 0, t.scratch];
    let fail = |cpu: &mut Cpu| method(cpu, obj, "CDialog_EndDialog", u32::MAX, FAILED);
    match t.step {
        0 => {
            let data = get(cpu, obj.wrapping_add(INIT_DATA));
            if data != 0 {
                return method(cpu, obj, "CWnd_ExecuteDlgInitData", data, EXCHANGE);
            }
            let name = get(cpu, obj.wrapping_add(TEMPLATE_NAME));
            method(cpu, obj, "CWnd_ExecuteDlgInit", name, EXCHANGE)
        }
        EXCHANGE if value == 0 => fail(cpu),
        EXCHANGE => method(cpu, obj, "CWnd_UpdateData", 0, HELP),
        HELP if value == 0 => fail(cpu),
        HELP => {
            let window = hwnd(cpu, obj);
            let button = user32::dialog::get_dlg_item(cpu, &[window, HELP_COMMAND]).unwrap_or(0);
            if button == 0 {
                return Next::Done(1);
            }
            t.set(2, button);
            let mut thread = messages::thread_object(cpu);
            if thread != 0 && get(cpu, thread) == 0 {
                // AfxBeginThread's object has no methods.
                thread = get(cpu, state() + 4);
            }
            if thread == 0 {
                t.step = SHOW;
                return init_step(cpu, t, 0);
            }
            member(cpu, thread, GET_MAIN_WND, &[], MAIN_WINDOW)
        }
        MAIN_WINDOW if value != 0 => member(cpu, value, ON_CMD_MSG, &query, APPLICATION),
        MAIN_WINDOW | APPLICATION if value == 0 => {
            let app = get(cpu, state() + 4);
            if app == 0 {
                t.step = SHOW;
                return init_step(cpu, t, 0);
            }
            member(cpu, app, ON_CMD_MSG, &query, SHOW)
        }
        APPLICATION | SHOW => {
            let command = if value != 0 { SW_SHOW } else { SW_HIDE };
            let show = user32::address_of(cpu, "ShowWindow");
            Next::call(show, &[t.var(2), command], SHOWN)
        }
        FAILED => Next::Done(0),
        _ => Next::Done(1),
    }
}

/// The data of the resource `name`, or 0.
fn named_data(cpu: &mut Cpu, name: u32) -> Option<u32> {
    if name == 0 {
        return Some(0);
    }
    let (module, found) = resource_lookup(cpu, &[name, DATA_RESOURCE])?;
    if !found {
        return Some(0);
    }
    let args = [module, name, DATA_RESOURCE];
    let entry = kernel32::module::find_resource(cpu, &args)?;
    kernel32::module::load_resource(cpu, &[module, entry])
}

/// Each entry is a control's ID and a message in 16 bits, the data's size
/// in 32, and the data. An ID of 0 ends them, and so does a message that
/// returns -1: the method then returns FALSE.
fn data_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let window = hwnd(cpu, t.var(1));
    match t.step {
        0 => {}
        1 if value as i32 == LB_ERR => return Next::Done(0),
        1 => {}
        _ => {
            let next = get_window(cpu, &[t.var(3), GW_HWNDNEXT]).unwrap_or(0);
            return tell(cpu, t, next);
        }
    }
    let mut at = t.var(2);
    while at != 0 {
        let head = get(cpu, at);
        let (id, message) = (head & 0xFFFF, head >> 16);
        if cpu.bus.guest_faulted() {
            return Next::Stop;
        }
        if id == 0 {
            break;
        }
        let data = at.wrapping_add(8);
        let next = data.wrapping_add(get(cpu, at.wrapping_add(4)));
        if cpu.bus.guest_faulted() {
            return Next::Stop;
        }
        // A size that leads back would never end.
        let next = if next > at { next } else { 0 };
        let message = match message {
            LB_ADDSTRING_16 => LB_ADDSTRING,
            CB_ADDSTRING_16 => CB_ADDSTRING,
            other => other,
        };
        if matches!(message, LB_ADDSTRING | CB_ADDSTRING) {
            t.set(2, next);
            let send = user32::address_of(cpu, "SendDlgItemMessageA");
            return Next::call(send, &[window, id, message, 0, data], 1);
        }
        if message == CBEX_ADDSTRING {
            t.set(2, next);
            for i in 0..ITEM_SIZE / 4 {
                let word = [CBEIF_TEXT, u32::MAX, data].get(i as usize).copied();
                put(cpu, t.scratch + i * 4, word.unwrap_or(0));
            }
            let send = user32::address_of(cpu, "SendDlgItemMessageA");
            let args = [window, id, CBEM_INSERTITEMA, 0, t.scratch];
            return Next::call(send, &args, 1);
        }
        at = next;
    }
    let first = get_top_window(cpu, &[window]).unwrap_or(0);
    tell(cpu, t, first)
}

/// WM_INITIALUPDATE for the window's child `child` and those after it.
fn tell(cpu: &mut Cpu, t: &mut Task, child: u32) -> Next {
    if child == 0 {
        return Next::Done(1);
    }
    t.set(3, child);
    let send = user32::address_of(cpu, "SendMessageA");
    Next::call(send, &[child, WM_INITIALUPDATE, 0, 0], 2)
}
