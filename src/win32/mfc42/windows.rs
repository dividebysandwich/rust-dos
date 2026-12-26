//! CWnd's and CDialog's virtual window methods: the message path from
//! WindowProc through OnWndMsg to DefWindowProc, creation and attaching,
//! WM_NOTIFY, UpdateData and the modal loop's methods. See
//! fixtures/probe-mfc42-window-slots.

use super::super::user32::hook::WH_CBT;
use super::super::user32::message::{
    WM_COMMAND, WM_CREATE, WM_DESTROY, WM_GETDLGCODE, WM_INITDIALOG, WM_NCDESTROY, WM_NOTIFY,
    WM_SETFONT,
};
use super::super::{kernel32, set_last_error, task, user32};
use super::{
    CONTINUE_MODAL, CREATE, Cpu, MODAL, MODELESS, Next, Task, WINDOWS, WND_MSG, WS_VISIBLE,
    address, attachment, created_node, dialog_map, ensure_class, finish_modal, forget_node,
    from_handle, gdi_from_handle, get, hwnd, link, member, messages, module_state, msvcrt, put,
    resource_lookup, state,
};

const WINDOW_PROC: u32 = 91;
const WND_COMMAND: u32 = 92;
const WND_NOTIFY: u32 = 93;
const ON_NOTIFY: u32 = 94;
const SUBCLASS: u32 = 95;
const HOOKED: u32 = 96;
const DEFAULT: u32 = 97;
const TEARDOWN: u32 = 98;
const END_DIALOG: u32 = 99;
const TOOL_HIT: u32 = 100;
pub(super) const KINDS: std::ops::RangeInclusive<u32> = 91..=100;

const PRE_SUBCLASS: u32 = 22;
const PRE_CREATE: u32 = 25;
const END_MODAL_LOOP: u32 = 31;
const ON_COMMAND: u32 = 32;
const ON_NOTIFY_SLOT: u32 = 33;
const ON_WND_MSG: u32 = 41;
const DEF_WINDOW_PROC: u32 = 42;
const POST_NC_DESTROY: u32 = 43;
pub(super) const CHECK_AUTO_CENTER: u32 = 45;
const ON_SET_FONT: u32 = 50;
const PRE_INIT_DIALOG: u32 = 53;

/// The stock methods of both classes, by slot.
pub(super) const CWND_SLOTS: [(u32, &str); 13] = [
    (PRE_SUBCLASS, "CWnd_PreSubclassWindow"),
    (PRE_CREATE, "CWnd_PreCreateWindow"),
    (26, "CWnd_CalcWindowRect"),
    (27, "CWnd_OnToolHitTest"),
    (28, "CWnd_GetScrollBarCtrl"),
    (30, "CWnd_ContinueModal"),
    (END_MODAL_LOOP, "CWnd_EndModalLoop"),
    (ON_NOTIFY_SLOT, "CWnd_OnNotify"),
    (34, "CWnd_GetSuperWndProcAddr"),
    (ON_WND_MSG, "CWnd_OnWndMsg"),
    (DEF_WINDOW_PROC, "CWnd_DefWindowProc"),
    (CHECK_AUTO_CENTER, "CWnd_CheckAutoCenter"),
    (46, "CWnd_IsFrameWnd"),
];
/// CDialog's own, which come after CWnd's.
pub(super) const CDIALOG_SLOTS: [(u32, &str); 4] = [
    (38, "CDialog_PreTranslateMessage"),
    (CHECK_AUTO_CENTER, "CDialog_CheckAutoCenter"),
    (ON_SET_FONT, "CDialog_OnSetFont"),
    (PRE_INIT_DIALOG, "CDialog_PreInitDialog"),
];

fn slot(cpu: &mut Cpu, obj: u32, index: u32) -> u32 {
    let table = get(cpu, obj);
    get(cpu, table.wrapping_add(index * 4))
}

fn start(cpu: &mut Cpu, vars: Vec<u32>, scratch: u32) -> Option<u32> {
    task::start(cpu, task::MFC42, vars, scratch)
}

/// CWnd::WindowProc: OnWndMsg, then DefWindowProc for a message that it
/// didn't handle. None for an object with the table of an older state.
pub(super) fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<Vec<u32>> {
    let obj = cpu.ecx();
    (slot(cpu, obj, ON_WND_MSG) != 0 && slot(cpu, obj, DEF_WINDOW_PROC) != 0)
        .then(|| vec![WINDOW_PROC, obj, args[0], args[1], args[2]])
}

/// CWnd::OnWndMsg(msg, wParam, lParam, result). The result is only
/// stored for a message that was handled, and may be null.
pub(super) fn on_wnd_msg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let &[msg, wp, lp, result] = args else {
        unreachable!()
    };
    match msg {
        WM_COMMAND => start(cpu, vec![WND_COMMAND, obj, wp, lp, result], 0),
        // A header without a window ends here.
        WM_NOTIFY if lp == 0 || get(cpu, lp) == 0 => Some(0),
        WM_NOTIFY => start(cpu, vec![WND_NOTIFY, obj, wp, lp, result], 4),
        _ if slot(cpu, obj, 12) == 0 => Some(0),
        _ => start(cpu, vec![WND_MSG, obj, msg, wp, lp, result, 0], 0),
    }
}

/// CWnd::DefWindowProc: the window's former procedure.
pub(super) fn def_window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let window = hwnd(cpu, obj);
    if window == 0 {
        return Some(0);
    }
    let old = super::saved_proc(cpu, obj);
    user32::message::call_window_proc(cpu, &[old, window, args[0], args[1], args[2]])
}

/// CWnd::Default for the message `[msg, wParam, lParam]`: the virtual
/// DefWindowProc. None for an object with the table of an older state.
pub(super) fn default(cpu: &mut Cpu, obj: u32, message: [u32; 3]) -> Option<Vec<u32>> {
    let [msg, wp, lp] = message;
    (slot(cpu, obj, DEF_WINDOW_PROC) != 0).then(|| vec![DEFAULT, obj, msg, wp, lp])
}

/// CWnd::OnNotify(wParam, header, result).
pub(super) fn on_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![ON_NOTIFY, cpu.ecx()];
    vars.extend_from_slice(args);
    start(cpu, vars, 8)
}

/// What CWnd and CDialog do with a message that no map of the program's
/// classes has. None goes on to the common path.
pub(super) fn unmapped(cpu: &mut Cpu, t: &Task, maps: &[u32]) -> Option<Next> {
    let obj = t.var(1);
    let message = [t.var(2), t.var(3), t.var(4)];
    match message[0] {
        WM_NCDESTROY => {
            let target = address(cpu, "CWnd_OnNcDestroy");
            cpu.set_ecx(obj);
            Some(Next::call(target, &[], 3))
        }
        WM_DESTROY => Some(call_default(cpu, t, 3)),
        WM_SETFONT | WM_INITDIALOG => {
            // CDialog's own handlers, for a class that comes from it.
            let stock = dialog_map(cpu, &[]).unwrap_or(0);
            if !maps.contains(&stock) {
                return None;
            }
            if message[0] == WM_INITDIALOG {
                return (slot(cpu, obj, PRE_INIT_DIALOG) != 0)
                    .then(|| member(cpu, obj, PRE_INIT_DIALOG, &[], 6));
            }
            if slot(cpu, obj, ON_SET_FONT) == 0 {
                return None;
            }
            let font = gdi_from_handle(cpu, &[message[1]]).unwrap_or(0);
            Some(member(cpu, obj, ON_SET_FONT, &[font], 6))
        }
        _ => None,
    }
}

/// Default in a handler of MFC's own: the message that the thread is
/// handling, which differs from the task's only in a call that the
/// program makes itself.
pub(super) fn call_default(cpu: &mut Cpu, t: &Task, step: u16) -> Next {
    let message = messages::last_message(cpu);
    member(cpu, t.var(1), DEF_WINDOW_PROC, &message, step)
}

/// CWnd::OnNcDestroy: Default, then the object loses its window.
pub(super) fn on_nc_destroy(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let [msg, wp, lp] = messages::last_message(cpu);
    leave_thread(cpu, obj);
    let window = hwnd(cpu, obj);
    let node = created_node(cpu, window)
        .or_else(|| attachment(cpu, window))
        .unwrap_or(0);
    start(cpu, vec![TEARDOWN, obj, node, msg, wp, lp], 0)
}

/// The end of the thread's main window ends the thread's message loop,
/// but in a DLL, whose program has its own.
fn leave_thread(cpu: &mut Cpu, obj: u32) {
    let thread = messages::thread_object(cpu);
    if thread == 0 {
        return;
    }
    let main = thread.wrapping_add(32);
    if get(cpu, main) == obj {
        if get(cpu, state() + super::IN_DLL) & 0xff == 0 {
            user32::message::post_quit_message(cpu, &[0]);
        }
        put(cpu, main, 0);
    }
    let active = thread.wrapping_add(36);
    if get(cpu, active) == obj {
        put(cpu, active, 0);
    }
}

/// A window that a hook refused goes without WM_NCDESTROY, so the object
/// still has it.
pub(super) fn drop_lost_window(cpu: &mut Cpu, obj: u32) {
    let window = hwnd(cpu, obj);
    if window == 0 || user32::user(cpu).is_window(window) {
        return;
    }
    if let Some(node) = created_node(cpu, window) {
        forget_node(cpu, WINDOWS, node);
    }
    put(cpu, obj.wrapping_add(32), 0);
}

/// Whether an object can take the window: it has none, and the window is
/// there without an object.
fn can_attach(cpu: &mut Cpu, obj: u32, window: u32) -> bool {
    user32::user(cpu).is_window(window)
        && hwnd(cpu, obj) == 0
        && created_node(cpu, window).is_none()
}

fn associate(cpu: &mut Cpu, obj: u32, window: u32) -> Option<()> {
    let node = msvcrt::heap_alloc(cpu, 12)?;
    link(cpu, WINDOWS, node, obj, window);
    put(cpu, obj.wrapping_add(32), window);
    Some(())
}

/// The second half of attaching, after PreSubclassWindow. SubclassWindow
/// keeps a former procedure that the object already has, and the
/// creation of a window replaces it.
fn take_procedure(cpu: &mut Cpu, obj: u32, window: u32, keep: bool) -> u32 {
    let handler = address(cpu, "AttachedProc");
    let index = user32::window::GWL_WNDPROC as u32;
    let old = user32::window::set_window_long(cpu, &[window, index, handler]).unwrap_or(0);
    if old == 0 {
        if let Some(node) = created_node(cpu, window) {
            forget_node(cpu, WINDOWS, node);
        }
        put(cpu, obj.wrapping_add(32), 0);
        return 0;
    }
    if !keep || get(cpu, obj.wrapping_add(44)) == 0 {
        put(cpu, obj.wrapping_add(44), old);
    }
    1
}

/// CWnd::SubclassWindow(window) of an object with PreSubclassWindow in
/// its table. None for one of an older state.
pub(super) fn subclass(cpu: &mut Cpu, obj: u32, window: u32, result: u32) -> Option<Vec<u32>> {
    (slot(cpu, obj, PRE_SUBCLASS) != 0).then(|| vec![SUBCLASS, obj, window, result])
}

/// The record of the window creation that waits for its first window:
/// the hook, the object and whether the hook is its own.
pub(super) fn pending_create(cpu: &Cpu) -> Option<u32> {
    let at = |vars: &[u32], scratch: u32| match vars.first() {
        Some(&CREATE) => Some(scratch),
        // Tasks of older states have no record.
        Some(&MODAL) if vars.len() >= 3 => Some(scratch + 4),
        Some(&MODELESS) if vars.len() == 6 => Some(scratch),
        _ => None,
    };
    task::find_scratch(cpu, task::MFC42, |step, vars, scratch| {
        let record = at(vars, scratch).filter(|_| step == 1)?;
        (super::super::peek_32(cpu, record)? != 0).then_some(record)
    })
}

/// Watch for the window that comes next, which gets the object. One hook
/// serves every creation of a thread, so that a call to the next hook
/// can't come back to this one.
pub(super) fn watch_creation(cpu: &mut Cpu, record: u32, obj: u32) -> bool {
    let outer = pending_create(cpu);
    let hook = match outer {
        Some(outer) => get(cpu, outer),
        None => {
            let handler = address(cpu, "CreationHook");
            let tid = user32::current_tid(cpu);
            user32::hook::set_windows_hook_ex(cpu, &[WH_CBT as u32, handler, 0, tid]).unwrap_or(0)
        }
    };
    put(cpu, record, hook);
    put(cpu, record + 4, obj);
    put(cpu, record + 8, u32::from(outer.is_none()));
    hook != 0
}

/// The end of a creation. Whether its window never came.
pub(super) fn end_creation(cpu: &mut Cpu, record: u32) -> bool {
    let hook = get(cpu, record);
    if hook == 0 {
        return false;
    }
    put(cpu, record, 0);
    if get(cpu, record + 8) != 0 {
        user32::hook::unhook_windows_hook_ex(cpu, &[hook]);
    }
    get(cpu, record + 4) != 0
}

/// The hook procedure: WM_NCCREATE already reaches the object's
/// WindowProc, after its PreSubclassWindow.
pub(super) fn creation_hook(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(record) = pending_create(cpu) else {
        return Some(0);
    };
    let hook = get(cpu, record);
    let obj = get(cpu, record + 4);
    let vars = vec![HOOKED, obj, args[1], hook, args[0], args[1], args[2]];
    if args[0] == user32::window::HCBT_CREATEWND && obj != 0 {
        put(cpu, record + 4, 0);
        if can_attach(cpu, obj, args[1]) {
            associate(cpu, obj, args[1])?;
            return start(cpu, vars, 0);
        }
    }
    user32::hook::call_next_hook_ex(cpu, &[hook, args[0], args[1], args[2]])
}

/// CWnd::PreCreateWindow(cs): a window without a class gets MFC's.
pub(super) fn pre_create_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const CLASS: u32 = 40;
    let class = args[0].wrapping_add(CLASS);
    if get(cpu, class) == 0 {
        let name = child_class(cpu)?;
        if name == 0 {
            return Some(0);
        }
        put(cpu, class, name);
        set_last_error(cpu, 0);
    }
    Some(1)
}

/// The class of a window created without one, registered. See
/// fixtures/probe-mfc42-child.
pub(super) fn child_class(cpu: &mut Cpu) -> Option<u32> {
    let module = module_state(cpu, &[])?;
    let instance = get(cpu, module + 8);
    let arrow = user32::resource::system_cursor(cpu, user32::resource::IDC_ARROW);
    let name = "AfxWnd42".to_string();
    ensure_class(cpu, state() + 0x11c0, name, instance, [0x0b, 0, arrow, 0])
}

/// CREATESTRUCT's fields as indexes of a CREATE task's variables, which
/// are CreateWindowExA's arguments from the third on.
const CREATESTRUCT: [usize; 12] = [13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2];

/// Ask the virtual PreCreateWindow. None where the table has none.
pub(super) fn ask_pre_create(cpu: &mut Cpu, t: &Task, at: u32) -> Option<Next> {
    let obj = t.var(1);
    if slot(cpu, obj, PRE_CREATE) == 0 {
        return None;
    }
    for (i, var) in CREATESTRUCT.into_iter().enumerate() {
        put(cpu, at + i as u32 * 4, t.var(var));
    }
    Some(member(cpu, obj, PRE_CREATE, &[at], 3))
}

/// Take what PreCreateWindow changed.
pub(super) fn take_create_struct(cpu: &mut Cpu, t: &mut Task, at: u32) {
    for (i, var) in CREATESTRUCT.into_iter().enumerate() {
        let value = get(cpu, at + i as u32 * 4);
        t.set(var, value);
    }
}

/// A window that never came still ends in PostNcDestroy.
pub(super) fn post_nc_destroy(cpu: &mut Cpu, obj: u32, step: u16) -> Option<Next> {
    (slot(cpu, obj, POST_NC_DESTROY) != 0).then(|| member(cpu, obj, POST_NC_DESTROY, &[], step))
}

/// CWnd::CalcWindowRect(rect, kind). Kind 0 leaves out a client edge.
pub(super) fn calc_window_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const WS_EX_CLIENTEDGE: u32 = 0x200;
    let window = hwnd(cpu, cpu.ecx());
    let w = user32::user(cpu).window(window)?;
    let (style, mut ex) = (w.style, w.ex_style);
    if args[1] == 0 {
        ex &= !WS_EX_CLIENTEDGE;
    }
    user32::window::adjust_window_rect_ex(cpu, &[args[0], style, 0, ex])?;
    Some(0)
}

/// CWnd::OnToolHitTest(x, y, info): the ID of the child at a point of the
/// client area, or -1.
pub(super) fn on_tool_hit_test(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // TOOLINFO's size up to its text.
    const OLD_SIZE: u32 = 40;
    let obj = cpu.ecx();
    let window = hwnd(cpu, obj);
    let origin = user32::user(cpu).client_origin(window);
    let x = origin.0 + args[0] as i32;
    let y = origin.1 + args[1] as i32;
    let children = user32::dialog::children(user32::user(cpu), window);
    let child = children.into_iter().find(|&child| {
        let rect = user32::user(cpu).screen_rect(child);
        let inside = (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y);
        inside
            && user32::user(cpu)
                .window(child)
                .is_some_and(|w| w.id & 0xffff != 0xffff && w.style & WS_VISIBLE != 0)
    });
    let Some(child) = child else {
        return Some(u32::MAX);
    };
    let id = user32::user(cpu).window(child).map_or(0, |w| w.id) & 0xffff;
    let info = args[2];
    if info == 0 || get(cpu, info) < OLD_SIZE {
        return Some(id);
    }
    start(cpu, vec![TOOL_HIT, obj, info, child, id, window], 0)
}

/// CDialog::PreTranslateMessage: keys and the mouse go to the dialog's
/// keyboard handling. The wheel doesn't.
pub(super) fn pre_translate_dialog(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let msg = get(cpu, args[0].wrapping_add(4));
    if !matches!(msg, 0x100..=0x108 | 0x200..=0x209) {
        set_last_error(cpu, 0);
        return Some(0);
    }
    is_dialog_message(cpu, args)
}

pub(super) fn is_dialog_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::dialog::is_dialog_message(cpu, &[window, args[0]])
}

/// CWnd::EndModalLoop(result). DoModal's loop is USER32's, which only its
/// EndDialog ends. CDialog::EndDialog calls that itself.
pub(super) fn end_modal_loop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    finish_modal(cpu, obj, args[0]);
    let ending = task::current_vars(cpu, task::MFC42, |v| v.starts_with(&[END_DIALOG, obj]));
    if ending.is_none() && is_modal(cpu, obj) {
        let window = hwnd(cpu, obj);
        user32::dialog::leave_loop(cpu, window, args[0]);
    }
    Some(0)
}

pub(super) fn continue_modal(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let flags = get(cpu, cpu.ecx().wrapping_add(40));
    Some(flags & CONTINUE_MODAL)
}

/// The window of the thread's main object, or its active window if it has
/// no such object.
pub(super) fn main_window(cpu: &mut Cpu) -> u32 {
    let thread = messages::thread_object(cpu);
    let main = if thread == 0 {
        0
    } else {
        get(cpu, thread.wrapping_add(32))
    };
    if main == 0 {
        user32::input::active(cpu)
    } else {
        hwnd(cpu, main)
    }
}

/// A modal dialog's owner, and the top-level window that DoModal disables
/// too: those of its parent's window, or of the main window without one.
/// Then the main window's last active popup owns the dialog.
pub(super) fn modal_owner(cpu: &mut Cpu, parent: u32) -> [u32; 2] {
    let given = hwnd(cpu, parent);
    let mut top = if given == 0 { main_window(cpu) } else { given };
    let user = user32::user(cpu);
    while user.is_child_window(top) {
        top = user.parent(top);
    }
    if given != 0 {
        return [top, top];
    }
    let popup = user32::window::get_last_active_popup(cpu, &[top]);
    [popup.unwrap_or(top), top]
}

/// CDialog::EndDialog(result).
pub(super) fn end_dialog(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start(cpu, vec![END_DIALOG, cpu.ecx(), args[0]], 0)
}

/// CDialog::CheckAutoCenter: whether the template leaves the position
/// open.
pub(super) fn check_auto_center(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    const DS_ABSALIGN: u32 = 0x0001;
    const DS_CENTER: u32 = 0x0800;
    const DS_CENTERMOUSE: u32 = 0x1000;
    const RT_DIALOG: u32 = 5;
    let name = get(cpu, cpu.ecx().wrapping_add(68));
    let Some((module, true)) = resource_lookup(cpu, &[name, RT_DIALOG]) else {
        return Some(1);
    };
    let Some(Ok((at, _))) = kernel32::resource_data(cpu, module, RT_DIALOG, name) else {
        return Some(1);
    };
    // DLGTEMPLATEEX starts with 1 and FFFFh, and has its style later.
    let (style, x, y) = if get(cpu, at) == 0xffff_0001 {
        (at + 12, at + 18, at + 20)
    } else {
        (at, at + 10, at + 12)
    };
    let fixed = get(cpu, style) & (DS_ABSALIGN | DS_CENTER | DS_CENTERMOUSE) != 0;
    let position = (get(cpu, x) & 0xffff) | (get(cpu, y) & 0xffff);
    Some(u32::from(!fixed && position == 0))
}

/// Whether the dialog's DoModal is running. m_nFlags doesn't tell, since
/// a modeless dialog has the flag of ContinueModal too.
pub(super) fn is_modal(cpu: &Cpu, obj: u32) -> bool {
    task::current_scratch(cpu, task::MFC42, |_, vars| vars.starts_with(&[MODAL, obj])).is_some()
}

/// Whether the object has a virtual CheckAutoCenter to ask.
pub(super) fn asks_auto_center(cpu: &mut Cpu, obj: u32) -> bool {
    slot(cpu, obj, CHECK_AUTO_CENTER) != 0
}

/// Store the result of a handled message, where the caller asked for it.
fn handled(cpu: &mut Cpu, result: u32, value: u32) -> Next {
    if result != 0 {
        put(cpu, result, value);
    }
    Next::Done(1)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let obj = t.var(1);
    match (t.var(0), t.step) {
        (WINDOW_PROC, 0) => {
            put(cpu, t.scratch, 0);
            let mut args = t.vars[2..5].to_vec();
            args.push(t.scratch);
            member(cpu, obj, ON_WND_MSG, &args, 1)
        }
        (WINDOW_PROC, 1) if value != 0 => Next::Done(get(cpu, t.scratch)),
        (WINDOW_PROC, 1) => member(cpu, obj, DEF_WINDOW_PROC, &t.vars[2..5], 2),
        (WND_COMMAND, 0) if slot(cpu, obj, ON_COMMAND) == 0 => Next::Done(0),
        (WND_COMMAND, 0) => member(cpu, obj, ON_COMMAND, &t.vars[2..4], 1),
        (WND_COMMAND, 1) if value != 0 => handled(cpu, t.var(4), 1),
        (WND_COMMAND, _) => Next::Done(0),
        (WND_NOTIFY, 0) => {
            put(cpu, t.scratch, 0);
            if slot(cpu, obj, ON_NOTIFY_SLOT) == 0 {
                return Next::Done(0);
            }
            let args = [t.var(2), t.var(3), t.scratch];
            member(cpu, obj, ON_NOTIFY_SLOT, &args, 1)
        }
        (WND_NOTIFY, 1) if value != 0 => {
            let result = get(cpu, t.scratch);
            handled(cpu, t.var(4), result)
        }
        (WND_NOTIFY, _) => Next::Done(0),
        (ON_NOTIFY, 0) if messages::exchanging(cpu, obj) => {
            super::super::set_last_error(cpu, 0);
            Next::Done(1)
        }
        (ON_NOTIFY, 0) => {
            let from = get(cpu, t.var(3));
            let child = messages::wrapper(cpu, from);
            let [msg, wp, lp] = messages::last_message(cpu);
            let args = [msg, wp, lp, t.var(4)];
            match messages::notify_child(cpu, child, &args, 1) {
                Some(next) => next,
                None => notify(cpu, t),
            }
        }
        (ON_NOTIFY, 1) if value != 0 => Next::Done(1),
        (ON_NOTIFY, 1) => notify(cpu, t),
        (SUBCLASS, 0) => {
            let window = t.var(2);
            if !can_attach(cpu, obj, window) || associate(cpu, obj, window).is_none() {
                return Next::Done(0);
            }
            member(cpu, obj, PRE_SUBCLASS, &[], 1)
        }
        (SUBCLASS, _) => {
            let done = take_procedure(cpu, obj, t.var(2), true);
            Next::Done(if t.var(3) != 0 { done } else { 0 })
        }
        (HOOKED, 0) if slot(cpu, obj, PRE_SUBCLASS) != 0 => {
            // The override can create other objects' windows, which the
            // hook has to see too.
            let left = user32::hook::leave(cpu, WH_CBT);
            t.vars.push(u32::from(left));
            member(cpu, obj, PRE_SUBCLASS, &[], 1)
        }
        (HOOKED, 0 | 1) => {
            if t.step == 1 && t.var(7) != 0 {
                user32::hook::enter(cpu, WH_CBT);
            }
            take_procedure(cpu, obj, t.var(2), false);
            Next::call(user32::address_of(cpu, "CallNextHookEx"), &t.vars[3..7], 2)
        }
        (DEFAULT, 0) => member(cpu, obj, DEF_WINDOW_PROC, &t.vars[2..5], 1),
        (TEARDOWN, 0) => {
            let args = t.vars[3..6].to_vec();
            member(cpu, obj, DEF_WINDOW_PROC, &args, 1)
        }
        (TEARDOWN, 1) => {
            // The override sees a detached CWnd as soon as its base call
            // returns.
            let window = hwnd(cpu, obj);
            put(cpu, obj.wrapping_add(32), 0);
            if t.var(2) != 0 {
                put(cpu, t.var(2).wrapping_add(8), 0);
            }
            // Outside the window's last message it lives on without the
            // object.
            if t.var(3) != WM_NCDESTROY {
                give_back(cpu, obj, window);
                forget_node(cpu, WINDOWS, t.var(2));
            }
            // PostNcDestroy comes last and often deletes the object.
            post_nc_destroy(cpu, obj, 2).unwrap_or(Next::Done(0))
        }
        (TEARDOWN, _) => Next::Done(0),
        (END_DIALOG, 0) => {
            let looping = get(cpu, obj.wrapping_add(40)) & (super::MODAL_LOOP | CONTINUE_MODAL);
            if looping != 0 && slot(cpu, obj, END_MODAL_LOOP) != 0 {
                return member(cpu, obj, END_MODAL_LOOP, &[t.var(2)], 1);
            }
            // Without either flag the result stays
            // (fixtures/probe-mfc42-exchange).
            if looping != 0 {
                finish_modal(cpu, obj, t.var(2));
            }
            close_dialog(cpu, t)
        }
        (END_DIALOG, 1) => close_dialog(cpu, t),
        (TOOL_HIT, 0) => Next::call(
            user32::address_of(cpu, "SendMessageA"),
            &[t.var(3), WM_GETDLGCODE, 0, 0],
            1,
        ),
        (TOOL_HIT, _) => {
            const DLGC_BUTTON: u32 = 0x2000;
            const TTF_IDISHWND: u32 = 1;
            // TTF_NOTBUTTON and TTF_CENTERTIP.
            const NOT_A_BUTTON: u32 = 0x8000_0002;
            let info = t.var(2);
            let mut flags = get(cpu, info.wrapping_add(4)) | TTF_IDISHWND;
            if value & DLGC_BUTTON == 0 {
                flags |= NOT_A_BUTTON;
            }
            put(cpu, info.wrapping_add(4), flags);
            put(cpu, info.wrapping_add(8), t.var(5));
            put(cpu, info.wrapping_add(12), t.var(3));
            put(cpu, info.wrapping_add(36), u32::MAX);
            Next::Done(t.var(4))
        }
        _ => Next::Done(value),
    }
}

/// The rest of OnNotify, once the control has declined: OnCmdMsg gets the
/// control's own ID, whatever wParam says.
fn notify(cpu: &mut Cpu, t: &Task) -> Next {
    let header = t.var(3);
    let from = get(cpu, header);
    let code = get(cpu, header.wrapping_add(8)) & 0xffff;
    let id = user32::dialog::get_dlg_ctrl_id(cpu, &[from]).unwrap_or(0) & 0xffff;
    put(cpu, t.scratch, t.var(4));
    put(cpu, t.scratch + 4, header);
    let args = [id, WM_NOTIFY << 16 | code, t.scratch, 0];
    member(cpu, t.var(1), 5, &args, 2)
}

/// Put the former procedure back, if the window still has MFC's.
fn give_back(cpu: &mut Cpu, obj: u32, window: u32) {
    let index = user32::window::GWL_WNDPROC as u32;
    let handler = address(cpu, "AttachedProc");
    let old = get(cpu, obj.wrapping_add(44));
    let now = user32::user(cpu).window(window).map(|w| w.proc);
    if old != 0 && now == Some(handler) {
        user32::window::set_window_long(cpu, &[window, index, old]);
    }
}

fn close_dialog(cpu: &mut Cpu, t: &Task) -> Next {
    let window = hwnd(cpu, t.var(1));
    set_last_error(cpu, 0);
    // DoModal answers m_nModalResult. EndDialog sets it while the dialog's
    // loop runs or is to come, and EndModalLoop always
    // (fixtures/probe-mfc42-window-slots).
    let result = if is_modal(cpu, t.var(1)) {
        get(cpu, t.var(1).wrapping_add(48))
    } else {
        t.var(2)
    };
    let target = user32::address_of(cpu, "EndDialog");
    Next::call(target, &[window, result], 2)
}

/// CWnd::OnParentNotify(message, child).
pub(super) fn on_parent_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let offered = matches!(args[0] & 0xffff, WM_CREATE | WM_DESTROY);
    let child = if offered { args[1] } else { 0 };
    let window = from_handle(cpu, child, WINDOWS).map_or(0, |_| child);
    messages::on_child_message(
        cpu,
        &[window, super::super::user32::message::WM_PARENTNOTIFY],
    )
}
