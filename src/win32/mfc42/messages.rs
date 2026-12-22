//! Command routing and message reflection: CDialog::OnCmdMsg,
//! CWnd::OnCommand, CWnd::OnCtlColor, CWnd's item methods and the
//! OnChildNotify methods. See fixtures/probe-mfc42-routing.

use super::super::user32::message::{
    WM_CHARTOITEM, WM_COMMAND, WM_COMPAREITEM, WM_CREATE, WM_CTLCOLOR, WM_CTLCOLORMSGBOX,
    WM_CTLCOLORSTATIC, WM_DELETEITEM, WM_DESTROY, WM_DRAWITEM, WM_HSCROLL, WM_MEASUREITEM,
    WM_NOTIFY, WM_PARENTNOTIFY, WM_VKEYTOITEM, WM_VSCROLL,
};
use super::super::{set_last_error, task, user32};
use super::{
    ATTACHED, CONTROL, Cpu, DCS, EXCHANGE, Next, REFLECTED, THREAD_ENTRY, Task, WINDOWS, address,
    attachment, created_node, from_handle, get, hwnd, member, put, state,
};

const ON_COMMAND: u32 = 58;
const COMMAND_PROC: u32 = 59;
const DIALOG_COMMAND: u32 = 60;
const CHILD_NOTIFY: u32 = 61;
const CTL_COLOR: u32 = 62;
const PARENT_ITEM: u32 = 63;
const ITEM: u32 = 64;
pub(super) const CHILD_MESSAGE: u32 = 70;
pub(super) const CHILD_HEADER: u32 = 83;

/// CN_UPDATE_COMMAND_UI: OnCmdMsg asks for a command's update.
pub(super) const UPDATE_CODE: u32 = u32::MAX;

// The CCmdUI that a menu command's update gets, as the update handlers of
// fixtures/probe-mfc42-commands see it: the ID and zeros. MFC's class for
// it only keeps what Enable says.
const UI_ID: u32 = 4;
const UI_CHANGED: u32 = 24;
pub(super) const CONTINUE_ROUTING: u32 = 28;
const UI_ENABLED: u32 = 40;
const UI_TABLE: u32 = 44;
const UI_SIZE: u32 = 60;

/// The messages that a control's parent gets come back to the control
/// with this added (Microsoft's Technical Note 62).
const REFLECT: u32 = 0xbc00;
pub(super) const REFLECTED_COMMAND: u32 = REFLECT + WM_COMMAND;
pub(super) const REFLECTED_NOTIFY: u32 = REFLECT + WM_NOTIFY;

/// DRAWITEMSTRUCT's and MEASUREITEMSTRUCT's CtlType for a menu.
pub(super) const ODT_MENU: u32 = 1;

const ON_COMMAND_SLOT: u32 = 32;

pub(super) fn is_ctl_color(msg: u32) -> bool {
    (WM_CTLCOLORMSGBOX..=WM_CTLCOLORSTATIC).contains(&msg)
}

/// The permanent wrapper of a control, or 0. A temporary one has no
/// override to call.
pub(super) fn wrapper(cpu: &mut Cpu, window: u32) -> u32 {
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
pub(super) fn notify_child(cpu: &mut Cpu, child: u32, args: &[u32; 4], step: u16) -> Option<Next> {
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
    let scratch = if args[1] == 0 { UI_SIZE } else { 0 };
    task::start(cpu, task::MFC42, vars, scratch)
}

pub(super) fn dialog_on_cmd_msg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![DIALOG_COMMAND, cpu.ecx()];
    vars.extend_from_slice(args);
    task::start(cpu, task::MFC42, vars, 0)
}

pub(super) fn child_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let msg = args[0];
    if is_plain_reflected(msg) {
        let obj = cpu.ecx();
        if slot(cpu, obj, 12) == 0 {
            return Some(0);
        }
        let vars = vec![REFLECTED, obj, REFLECT + msg, args[1], args[2], args[3], 0];
        return task::start(cpu, task::MFC42, vars, 0);
    }
    if msg == WM_NOTIFY && args[2] != 0 {
        let vars = vec![CHILD_HEADER, cpu.ecx(), args[2], args[3]];
        return task::start(cpu, task::MFC42, vars, 8);
    }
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
pub(super) fn on_measure_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    on_item(cpu, args, WM_MEASUREITEM)
}
pub(super) fn on_compare_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    on_item(cpu, args, WM_COMPAREITEM)
}
pub(super) fn on_delete_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    on_item(cpu, args, WM_DELETEITEM)
}
fn on_item(cpu: &mut Cpu, args: &[u32], method: u32) -> Option<u32> {
    let vars = vec![PARENT_ITEM, cpu.ecx(), args[0], args[1], method];
    task::start(cpu, task::MFC42, vars, 4)
}

/// The messages that a control's map gets with 0xbc00 added and the
/// arguments as they came.
fn is_plain_reflected(msg: u32) -> bool {
    matches!(
        msg,
        WM_DRAWITEM
            | WM_MEASUREITEM
            | WM_DELETEITEM
            | WM_COMPAREITEM
            | WM_CHARTOITEM
            | WM_VKEYTOITEM
            | WM_HSCROLL
            | WM_VSCROLL
            | WM_PARENTNOTIFY
    )
}

/// Whether CWnd's own handler of a message offers it to a control
/// first. Those of colors and items have functions of their own.
pub(super) fn offers_to_child(msg: u32) -> bool {
    matches!(
        msg,
        WM_CHARTOITEM | WM_VKEYTOITEM | WM_HSCROLL | WM_VSCROLL | WM_PARENTNOTIFY
    )
}

/// The control that the message is offered to. WM_PARENTNOTIFY has one
/// only for a window that comes or goes.
pub(super) fn offered_child(msg: u32, wp: u32, lp: u32) -> u32 {
    if msg == WM_PARENTNOTIFY && !matches!(wp & 0xffff, WM_CREATE | WM_DESTROY) {
        return 0;
    }
    lp
}

/// CListBox's VKeyToItem and CharToItem: the list's window gets the
/// message that the thread is handling.
pub(super) fn key_to_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::default_message(cpu, args)
}

pub(super) fn on_child_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![CHILD_MESSAGE, cpu.ecx(), args[0], args[1]];
    task::start(cpu, task::MFC42, vars, 4)
}

/// Enable of the CCmdUI for a menu command.
pub(super) fn enable_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ui = cpu.ecx();
    put(cpu, ui.wrapping_add(UI_CHANGED), 1);
    put(cpu, ui.wrapping_add(UI_ENABLED), args[0]);
    Some(0)
}

/// Whether the window's UpdateData is running, during which the
/// notifications of its controls are dropped.
pub(super) fn exchanging(cpu: &mut Cpu, obj: u32) -> bool {
    let data = task::current_scratch(cpu, task::MFC42, |step, vars| {
        step == 1 && vars.first() == Some(&EXCHANGE)
    });
    // CDataExchange's second field is the window.
    data.is_some_and(|at| get(cpu, at + 4) == obj)
}

/// The control that a measuring request names by its ID: a direct child
/// first, but one of that child's own descendants before it. Only a
/// window with an object counts. The search then goes into each child,
/// without asking for the ID of any but the first with it.
fn measured_control(cpu: &mut Cpu, parent: u32, id: u32) -> u32 {
    let named = user32::dialog::get_dlg_item(cpu, &[parent, id]).unwrap_or(0);
    if named != 0 {
        let inner = measured_control(cpu, named, id);
        if inner != 0 {
            return inner;
        }
        if wrapper(cpu, named) != 0 {
            return named;
        }
    }
    let children = user32::dialog::children(user32::user(cpu), parent);
    for child in children {
        let found = measured_control(cpu, child, id);
        if found != 0 {
            return found;
        }
    }
    0
}

/// The message that the thread is handling, whichever object got it. A
/// handler passes it on whatever arguments it was called with. Outside
/// a message it is one of zeros.
pub(super) fn last_message(cpu: &mut Cpu) -> [u32; 3] {
    // CONTROL is a control that a modal dialog attached.
    let vars = task::current_vars(cpu, task::MFC42, |v| {
        v.len() >= 5 && matches!(v[0], ATTACHED | CONTROL)
    });
    vars.map_or([0; 3], |v| [v[2], v[3], v[4]])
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
        // A menu command asks for an update first.
        let ui = t.scratch;
        cpu.bus.guest_fill(ui, UI_SIZE as usize, 0);
        let enable = address(cpu, "CTestCmdUI_Enable");
        let ignore = address(cpu, "CTestCmdUI_Ignore");
        for (i, method) in [enable, ignore, ignore, ignore].into_iter().enumerate() {
            put(cpu, ui + UI_TABLE + i as u32 * 4, method);
        }
        put(cpu, ui, ui + UI_TABLE);
        put(cpu, ui + UI_ID, id);
        put(cpu, ui + UI_ENABLED, 1);
        return member(cpu, obj, 5, &[id, UPDATE_CODE, ui, 0], 2);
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
        (ON_COMMAND, 0) if t.var(3) != 0 && exchanging(cpu, obj) => Next::Done(1),
        (ON_COMMAND, 0) => {
            let child = wrapper(cpu, t.var(3));
            let [msg, wp, lp] = last_message(cpu);
            match notify_child(cpu, child, &[msg, wp, lp, 0], 1) {
                Some(next) => next,
                None => command(cpu, t),
            }
        }
        (ON_COMMAND, 1) if value != 0 => Next::Done(1),
        (ON_COMMAND, 1) => command(cpu, t),
        // A disabled command ends here.
        (ON_COMMAND, 2) if get(cpu, t.scratch + UI_ENABLED) == 0 => Next::Done(1),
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
        // An _EX handler that took the notification. Its result is 1.
        (CHILD_NOTIFY, 3) if value != 0 => {
            if t.var(5) != 0 {
                put(cpu, t.var(5), 1);
            }
            Next::Done(1)
        }
        (CHILD_HEADER, 0) => {
            let header = t.var(2);
            let code = get(cpu, header.wrapping_add(8)) & 0xffff;
            put(cpu, t.scratch, t.var(3));
            put(cpu, t.scratch + 4, header);
            let target = address(cpu, "CCmdTarget_OnCmdMsg");
            cpu.set_ecx(obj);
            Next::call(target, &[0, REFLECTED_NOTIFY << 16 | code, t.scratch, 0], 1)
        }
        (CHILD_MESSAGE, 0) => {
            let [msg, wp, lp] = last_message(cpu);
            put(cpu, t.scratch, 0);
            // Only the two for keys have a result.
            let keys = matches!(t.var(3), WM_CHARTOITEM | WM_VKEYTOITEM);
            t.set(3, u32::from(keys));
            let result = if keys { t.scratch } else { 0 };
            let child = wrapper(cpu, t.var(2));
            match notify_child(cpu, child, &[msg, wp, lp, result], 1) {
                Some(next) => next,
                None => default(cpu, obj, 2),
            }
        }
        (CHILD_MESSAGE, 1) if value != 0 => Next::Done(get(cpu, t.scratch)),
        (CHILD_MESSAGE, 1) => default(cpu, obj, 2),
        (CHILD_MESSAGE, 2) if t.var(3) == 0 => Next::Done(0),
        (CTL_COLOR, 0) => {
            let [msg, wp, lp] = last_message(cpu);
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
            let [msg, wp, lp] = last_message(cpu);
            let item = t.var(3);
            // The method decides, since a program can call it while the
            // thread handles another message.
            let method = t.vars.get(4).copied().unwrap_or(msg);
            // Only a measured item has no window of its own to name.
            let window = match method {
                _ if item == 0 => 0,
                WM_COMPAREITEM => get(cpu, item.wrapping_add(8)),
                WM_DELETEITEM => get(cpu, item.wrapping_add(12)),
                _ if get(cpu, item) == ODT_MENU => 0,
                _ => {
                    // MEASUREITEMSTRUCT's CtlID, whatever wParam says.
                    let parent = hwnd(cpu, obj);
                    let id = get(cpu, item.wrapping_add(4));
                    measured_control(cpu, parent, id)
                }
            };
            put(cpu, t.scratch, 0);
            let result = if method == WM_COMPAREITEM {
                t.scratch
            } else {
                0
            };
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

/// The object of the current thread: the application's, or the one that
/// AfxBeginThread returned.
pub(super) fn thread_object(cpu: &mut Cpu) -> u32 {
    let worker = task::current_vars(cpu, task::MFC42, |v| v.first() == Some(&THREAD_ENTRY));
    worker.map_or_else(|| get(cpu, state() + 4), |v| v[1])
}

/// The rest of a dialog's command, for the object of the current thread.
fn command_to_app(cpu: &mut Cpu, t: &Task) -> Next {
    let object = thread_object(cpu);
    // In a state from before CWinApp's map was exported, the maps of the
    // application's class end at an import that isn't one.
    if object == get(cpu, state() + 4) && get(cpu, super::app_map()) == 0 {
        return Next::Done(0);
    }
    // AfxBeginThread's built-in object has no methods unless the program
    // gave it some.
    if object == 0 || get(cpu, object) == 0 || slot(cpu, object, 5) == 0 {
        return Next::Done(0);
    }
    member(cpu, object, 5, &t.vars[2..6], 3)
}
