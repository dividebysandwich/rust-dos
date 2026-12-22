//! Command routing and message reflection: CDialog::OnCmdMsg,
//! CWnd::OnCommand, CWnd::OnCtlColor, CWnd's item methods and the
//! OnChildNotify methods. See fixtures/probe-mfc42-routing.

use super::super::user32::message::{
    WM_CHARTOITEM, WM_COMMAND, WM_COMPAREITEM, WM_CTLCOLOR, WM_CTLCOLORMSGBOX, WM_CTLCOLORSTATIC,
    WM_DELETEITEM, WM_DRAWITEM, WM_MEASUREITEM, WM_VKEYTOITEM,
};
use super::super::{set_last_error, task, user32};
use super::{
    ATTACHED, Cpu, DCS, Next, Task, WINDOWS, address, attachment, created_node, from_handle, get,
    hwnd, member, put, state,
};

const ON_COMMAND: u32 = 58;
const COMMAND_PROC: u32 = 59;
const DIALOG_COMMAND: u32 = 60;
const CHILD_NOTIFY: u32 = 61;
const CTL_COLOR: u32 = 62;
const PARENT_ITEM: u32 = 63;
const ITEM: u32 = 64;

/// The messages that a control's parent gets come back to the control
/// with this added (Microsoft's Technical Note 62).
const REFLECT: u32 = 0xbc00;
pub(super) const REFLECTED_COMMAND: u32 = REFLECT + WM_COMMAND;

/// DRAWITEMSTRUCT's and MEASUREITEMSTRUCT's CtlType for a menu.
pub(super) const ODT_MENU: u32 = 1;

const ON_COMMAND_SLOT: u32 = 32;

pub(super) fn is_ctl_color(msg: u32) -> bool {
    (WM_CTLCOLORMSGBOX..=WM_CTLCOLORSTATIC).contains(&msg)
}

/// The permanent wrapper of a control, or 0. A temporary one has no
/// override to call.
fn wrapper(cpu: &mut Cpu, window: u32) -> u32 {
    if window == 0 {
        return 0;
    }
    match created_node(cpu, window).or_else(|| attachment(cpu, window)) {
        Some(node) => get(cpu, node + 4),
        None => 0,
    }
}

fn slot(cpu: &mut Cpu, obj: u32, index: u32) -> u32 {
    let table = get(cpu, obj);
    get(cpu, table.wrapping_add(index * 4))
}

/// Give a message to the control's OnChildNotify, if it has one.
fn notify_child(cpu: &mut Cpu, child: u32, args: &[u32; 4], step: u16) -> Option<Next> {
    if child == 0 || slot(cpu, child, 44) == 0 {
        return None;
    }
    Some(member(cpu, child, 44, args, step))
}

/// CWnd::WindowProc's part for WM_COMMAND. None where the object has the
/// built-in table of a state saved before OnCommand was in it.
pub(super) fn command_proc(cpu: &mut Cpu, old: u32, window: u32, args: &[u32]) -> Option<Vec<u32>> {
    let obj = cpu.ecx();
    (slot(cpu, obj, ON_COMMAND_SLOT) != 0)
        .then(|| vec![COMMAND_PROC, obj, args[1], args[2], old, window])
}

pub(super) fn on_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![ON_COMMAND, cpu.ecx(), args[0], args[1]];
    let scratch = if args[1] == 0 { 40 } else { 0 };
    task::start(cpu, task::MFC42, vars, scratch)
}

pub(super) fn dialog_on_cmd_msg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![DIALOG_COMMAND, cpu.ecx()];
    vars.extend_from_slice(args);
    task::start(cpu, task::MFC42, vars, 0)
}

pub(super) fn child_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let msg = args[0];
    if msg != WM_COMMAND && !is_ctl_color(msg) {
        return Some(0);
    }
    let mut vars = vec![CHILD_NOTIFY, cpu.ecx()];
    vars.extend_from_slice(args);
    task::start(cpu, task::MFC42, vars, 0)
}

/// CComboBox::OnChildNotify: the owner-draw messages have methods of
/// their own, in the slots after CWnd's.
pub(super) fn combo_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let method = match args[0] {
        WM_DRAWITEM => 48,
        WM_MEASUREITEM => 49,
        WM_COMPAREITEM => 50,
        WM_DELETEITEM => 51,
        _ => return child_notify(cpu, args),
    };
    let vars = vec![ITEM, cpu.ecx(), method, args[2], args[3]];
    task::start(cpu, task::MFC42, vars, 0)
}

/// CListBox::OnChildNotify: the combo box's four, and two for a key that
/// the list gets.
pub(super) fn list_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let method = match args[0] {
        WM_VKEYTOITEM => 52,
        WM_CHARTOITEM => 53,
        _ => return combo_notify(cpu, args),
    };
    let (key, index) = (args[1] & 0xffff, args[1] >> 16);
    let vars = vec![ITEM, cpu.ecx(), method, key, args[3], index];
    task::start(cpu, task::MFC42, vars, 0)
}

pub(super) fn on_ctl_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let child = hwnd(cpu, args[1]);
    let vars = vec![CTL_COLOR, cpu.ecx(), child];
    task::start(cpu, task::MFC42, vars, 4)
}

/// CWnd's OnMeasureItem, OnCompareItem and OnDeleteItem: the control
/// first, then the window's own procedure.
pub(super) fn on_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![PARENT_ITEM, cpu.ecx(), args[0], args[1]];
    task::start(cpu, task::MFC42, vars, 4)
}

/// The message that the parent's WindowProc is handling, which a handler
/// passes on whatever arguments it was called with.
fn last_message(cpu: &mut Cpu, obj: u32) -> Option<[u32; 3]> {
    let at = task::current_scratch(cpu, task::MFC42, |_, vars| {
        vars.first() == Some(&ATTACHED) && vars.get(1) == Some(&obj)
    })?;
    Some([0, 4, 8].map(|i| get(cpu, at + i)))
}

fn default(cpu: &mut Cpu, obj: u32, step: u16) -> Next {
    let target = address(cpu, "CWnd_Default");
    cpu.set_ecx(obj);
    Next::call(target, &[], step)
}

/// Call the control's own handler of a reflected WM_CTLCOLOR message,
/// signature 5: a CDC pointer and the kind of control, returning a brush.
fn reflected_color(cpu: &mut Cpu, t: &mut Task, map: u32) -> Next {
    const FIRST_MAP: usize = 6;
    if map == 0 || t.vars[FIRST_MAP..].contains(&map) || t.vars.len() >= FIRST_MAP + 256 {
        return Next::Done(0);
    }
    let mut entry = get(cpu, map.wrapping_add(4));
    for _ in 0..4096 {
        if entry == 0 || cpu.bus.guest_faulted() {
            break;
        }
        let signature = get(cpu, entry.wrapping_add(16));
        if signature == 0 {
            break;
        }
        if signature == 5 && get(cpu, entry) == REFLECT + WM_CTLCOLOR {
            let handler = get(cpu, entry.wrapping_add(20));
            let dc = from_handle(cpu, t.var(3), DCS).unwrap_or(0);
            cpu.set_ecx(t.var(1));
            return Next::call(handler, &[dc, t.var(2) - WM_CTLCOLORMSGBOX], 2);
        }
        entry = entry.wrapping_add(24);
    }
    let base = get(cpu, map);
    if base == 0 || cpu.bus.guest_faulted() {
        return Next::Done(0);
    }
    t.vars.push(map);
    Next::call(base, &[], 1)
}

/// The rest of ON_COMMAND, once the control has declined the message.
fn command(cpu: &mut Cpu, t: &Task) -> Next {
    let (obj, wp, lp) = (t.var(1), t.var(2), t.var(3));
    let id = wp & 0xffff;
    if id == 0 {
        return Next::Done(0);
    }
    if lp == 0 {
        // A menu command asks for an update first, with a CCmdUI. Only
        // its ID and empty menu fields are supported here.
        put(cpu, t.scratch + 4, id);
        return member(cpu, obj, 5, &[id, u32::MAX, t.scratch, 0], 2);
    }
    member(cpu, obj, 5, &[id, wp >> 16, 0, 0], 3)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let obj = t.var(1);
    match (t.var(0), t.step) {
        (COMMAND_PROC, 0) => member(cpu, obj, ON_COMMAND_SLOT, &[t.var(2), t.var(3)], 1),
        (COMMAND_PROC, 1) if value != 0 => Next::Done(1),
        (COMMAND_PROC, 1) => Next::call(
            user32::address_of(cpu, "CallWindowProcA"),
            &[t.var(4), t.var(5), WM_COMMAND, t.var(2), t.var(3)],
            2,
        ),
        (ON_COMMAND, 0) => {
            let child = wrapper(cpu, t.var(3));
            let args = [WM_COMMAND, t.var(2), t.var(3), 0];
            match notify_child(cpu, child, &args, 1) {
                Some(next) => next,
                None => command(cpu, t),
            }
        }
        (ON_COMMAND, 1) if value != 0 => Next::Done(1),
        (ON_COMMAND, 1) => command(cpu, t),
        (ON_COMMAND, 2) => member(cpu, obj, 5, &[t.var(2) & 0xffff, 0, 0, 0], 3),
        // The object's own maps come first.
        (DIALOG_COMMAND, 0) => {
            let target = address(cpu, "CCmdTarget_OnCmdMsg");
            cpu.set_ecx(obj);
            Next::call(target, &t.vars[2..6], 1)
        }
        (DIALOG_COMMAND, 1) if value != 0 => Next::Done(1),
        (DIALOG_COMMAND, 1) => {
            // Only a command or its update goes on, and only with an ID
            // in the range for menus and toolbars.
            if !matches!(t.var(3), 0 | u32::MAX) || !(0x8000..0xf000).contains(&t.var(2)) {
                return Next::Done(0);
            }
            let window = hwnd(cpu, obj);
            let parent = user32::window::get_parent(cpu, &[window]).unwrap_or(0);
            let owner = from_handle(cpu, parent, WINDOWS).unwrap_or(0);
            set_last_error(cpu, 0);
            if owner == 0 || slot(cpu, owner, 5) == 0 {
                return command_to_app(cpu, t);
            }
            member(cpu, owner, 5, &t.vars[2..6], 2)
        }
        (DIALOG_COMMAND, 2) if value != 0 => Next::Done(1),
        (DIALOG_COMMAND, 2) => command_to_app(cpu, t),
        (DIALOG_COMMAND, 3) => Next::Done(u32::from(value != 0)),
        (CHILD_NOTIFY, 0) if t.var(2) == WM_COMMAND => {
            // Only the control's maps are searched. An OnCmdMsg override
            // doesn't see the reflected notification.
            let code = REFLECTED_COMMAND << 16 | t.var(3) >> 16;
            let target = address(cpu, "CCmdTarget_OnCmdMsg");
            cpu.set_ecx(obj);
            Next::call(target, &[0, code, 0, 0], 3)
        }
        (CHILD_NOTIFY, 0) if slot(cpu, obj, 12) == 0 => Next::Done(0),
        (CHILD_NOTIFY, 0) => member(cpu, obj, 12, &[], 1),
        (CHILD_NOTIFY, 1) => reflected_color(cpu, t, value),
        (CHILD_NOTIFY, 2) => {
            // Without a brush the parent chooses the colours.
            if value != 0 && t.var(5) != 0 {
                put(cpu, t.var(5), value);
            }
            Next::Done(u32::from(value != 0))
        }
        (CTL_COLOR, 0) => {
            let Some([msg, wp, lp]) = last_message(cpu, obj) else {
                return Next::Done(0);
            };
            put(cpu, t.scratch, 0);
            let child = wrapper(cpu, t.var(2));
            let args = [msg, wp, lp, t.scratch];
            match notify_child(cpu, child, &args, 1) {
                Some(next) => next,
                None => default(cpu, obj, 2),
            }
        }
        (CTL_COLOR, 1) if value != 0 => Next::Done(get(cpu, t.scratch)),
        (CTL_COLOR, 1) => default(cpu, obj, 2),
        (PARENT_ITEM, 0) => {
            let Some([msg, wp, lp]) = last_message(cpu, obj) else {
                return Next::Done(0);
            };
            let item = t.var(3);
            // Only a measured item has no window of its own to name.
            let window = match msg {
                _ if item == 0 => 0,
                WM_COMPAREITEM => get(cpu, item.wrapping_add(8)),
                WM_DELETEITEM => get(cpu, item.wrapping_add(12)),
                _ if get(cpu, item) == ODT_MENU => 0,
                _ => {
                    let parent = hwnd(cpu, obj);
                    user32::dialog::get_dlg_item(cpu, &[parent, t.var(2)]).unwrap_or(0)
                }
            };
            put(cpu, t.scratch, 0);
            let result = if msg == WM_COMPAREITEM { t.scratch } else { 0 };
            let child = wrapper(cpu, window);
            match notify_child(cpu, child, &[msg, wp, lp, result], 1) {
                Some(next) => next,
                None => default(cpu, obj, 2),
            }
        }
        (PARENT_ITEM, 1) if value == 0 => default(cpu, obj, 2),
        // The comparison's result. The other two return nothing.
        (PARENT_ITEM, 1) => Next::Done(get(cpu, t.scratch)),
        (ITEM, 0) if t.var(2) >= 52 => member(cpu, obj, t.var(2), &[t.var(3), t.var(5)], 1),
        (ITEM, 0) => member(cpu, obj, t.var(2), &[t.var(3)], 1),
        (ITEM, 1) => {
            // CompareItem and the two for keys return the result.
            if matches!(t.var(2), 50 | 52 | 53) && t.var(4) != 0 {
                put(cpu, t.var(4), value);
            }
            Next::Done(1)
        }
        _ => Next::Done(value),
    }
}

fn command_to_app(cpu: &mut Cpu, t: &Task) -> Next {
    let app = get(cpu, state() + 4);
    // In a state from before CWinApp's map was exported, the maps of the
    // application's class end at an import that isn't one.
    if get(cpu, super::app_map()) == 0 {
        return Next::Done(0);
    }
    if app == 0 || slot(cpu, app, 5) == 0 {
        return Next::Done(0);
    }
    member(cpu, app, 5, &t.vars[2..6], 3)
}
