//! MFC42's ANSI modal applications returning FALSE from InitInstance.
//! The application supplies its own derived objects and vtables.
//! Thiscall uses ECX and callee cleanup, so the ordinary stdcall stub
//! counts only explicit arguments.
//! See fixtures/probe-mfc42-dialog for the callback and layout probes.

use super::stubs::{self, Api, Conv, Dll, Handler, Var};
use super::task::{self, Next, Task};
use super::user32::window::{SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WS_CHILD, WS_VISIBLE};
use super::{call, msvcrt, process, user32};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "MFC42.DLL",
    base: 0xBF2E_0000,
    apis: APIS,
    vars: &[Var {
        name: "state",
        ordinal: 0,
        size: 8192,
    }],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn api(name: &'static str, ordinal: u16, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        handler,
        conv: Conv::Stdcall,
    }
}

static APIS: &[Api] = &[
    api("AfxGetModuleState", 1168, 0, module_state),
    api("AfxFindResourceHandle", 1146, 2, resource),
    api("CWinApp_ctor", 561, 1, app_ctor),
    api("CWinApp_dtor", 815, 0, app_dtor),
    api("AfxWinMain", 1576, 4, win_main),
    api("CDialog_ctor", 324, 2, dialog_ctor),
    api("CDialog_dtor", 641, 0, dialog_dtor),
    api("CWnd_ctor", 567, 0, window_ctor),
    api("CWnd_dtor", 692, 0, window_dtor),
    api("CDialog_DoModal", 2514, 0, modal),
    api("CDialog_OnInitDialog", 4710, 0, on_init),
    api("CDialog_OnOK", 4853, 0, on_ok),
    api("CDialog_OnCancel", 4376, 0, on_cancel),
    api("DDX_Control", 2302, 3, control),
    api("CMenu_FromHandle", 2863, 1, menu),
    api("CListBox_GetText", 3803, 2, list_text),
    api("CString_ctor", 540, 0, string_ctor),
    api("CString_dtor", 800, 0, string_dtor),
    api("CString_assign", 860, 1, string_assign),
    api("CString_LoadString", 4160, 1, load_string),
    Api {
        conv: Conv::Cdecl,
        ..api("operator_new", 823, 1, operator_new)
    },
    Api {
        conv: Conv::Cdecl,
        ..api("operator_delete", 825, 1, msvcrt::startup::free)
    },
    api("CWinApp_Enable3dControls", 2621, 0, enable_controls),
    api("DialogProc", 0, 4, dialog_proc),
    api("CWinApp_InitApplication", 3922, 0, init_application),
    api("CWinApp_ExitInstance", 2725, 0, exit_instance),
    api("CWnd_WindowProc", 6374, 3, window_proc),
    api("ControlProc", 0, 4, control_proc),
    api("CDataExchange_Fail", 2737, 0, fail),
];

// The ANSI runtime shares allocations with MSVCRT. A caller can
// query the usable size with _msize and release the block with free.
fn operator_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let size = args[0]
        .max(1)
        .checked_next_multiple_of(8)
        .unwrap_or(u32::MAX);
    msvcrt::startup::malloc(cpu, &[size])
}

fn index() -> usize {
    stubs::find_dll(DLL.name).unwrap()
}
fn state() -> u32 {
    stubs::var_address(index(), 0)
}
fn address(cpu: &Cpu, name: &str) -> u32 {
    let i = APIS.iter().position(|a| a.name == name).unwrap();
    super::stub_tables::address(cpu, index(), i)
}
fn get(cpu: &mut Cpu, p: u32) -> u32 {
    cpu.bus.guest_read_32(p)
}
fn put(cpu: &mut Cpu, p: u32, v: u32) {
    cpu.bus.guest_write_32(p, v)
}
fn module_state(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let s = state();
    if get(cpu, s + 8) == 0 {
        let exe = process(cpu).image_base;
        put(cpu, s + 12, exe);
        put(cpu, s + 8, exe);
    }
    Some(s)
}
fn resource(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let s = module_state(cpu, &[])?;
    Some(get(cpu, s + 12))
}
fn enable_controls(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    put(cpu, state() + 0x1114, 1);
    Some(1)
}
fn app_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let s = module_state(cpu, &[])?;
    // The executable may replace the vtable with its derived one.
    let table = state() + 0x1300;
    for (slot, name) in [
        (35, "CWinApp_InitApplication"),
        (28, "CWinApp_ExitInstance"),
    ] {
        let handler = address(cpu, name);
        put(cpu, table + slot * 4, handler);
    }
    put(cpu, this, table);
    put(cpu, s + 4, this);
    put(cpu, this.wrapping_add(32), 0);
    Some(this)
}
fn app_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if get(cpu, state() + 4) == cpu.ecx() {
        put(cpu, state() + 4, 0);
    }
    Some(0)
}
fn win_main(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let app = get(cpu, state() + 4);
    if app == 0 {
        return Some(u32::MAX);
    }
    put(cpu, state() + 0x1110, 0);
    put(cpu, state() + 12, args[0]);
    put(cpu, state() + 8, args[0]);
    task::start(cpu, task::MFC42, vec![MAIN, app], 0)
}
fn init_application(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}
fn exit_instance(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(get(cpu, state() + 0x1110))
}
fn window_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    cpu.bus.guest_fill(this, 64, 0);
    let table = state() + 0x1000;
    let proc = address(cpu, "CWnd_WindowProc");
    put(cpu, table + 40 * 4, proc);
    put(cpu, this, table);
    Some(this)
}
// Both the resource identifier and template-name field are visible
// to derived dialog classes. The parent is a CWnd pointer.
fn dialog_ctor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = window_ctor(cpu, &[])?;
    cpu.bus.guest_fill(this.wrapping_add(64), 32, 0);
    let table = state() + 0x1400;
    for (slot, name) in [
        (48, "CDialog_DoModal"),
        (49, "CDialog_OnInitDialog"),
        (51, "CDialog_OnOK"),
        (52, "CDialog_OnCancel"),
    ] {
        let handler = address(cpu, name);
        put(cpu, table + slot * 4, handler);
    }
    put(cpu, this, table);
    put(cpu, this.wrapping_add(64), args[0]);
    put(cpu, this.wrapping_add(68), args[0]);
    put(cpu, this.wrapping_add(84), args[1]);
    Some(this)
}
fn dialog_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // The modal application destroys the object after DoModal returns.
    if hwnd(cpu, cpu.ecx()) != 0 {
        super::fatal(cpu, "MFC42 destruction of an attached CDialog", None);
        return None;
    }
    Some(0)
}
fn window_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let window = hwnd(cpu, this);
    if window != 0 && user32::user(cpu).is_window(window) {
        // WM_NCDESTROY skips the derived WindowProc during base
        // destruction (fixtures/probe-mfc42-dialog).
        put(cpu, this, state() + 0x1000);
        return task::start(cpu, task::MFC42, vec![DESTROY, this, window], 0);
    }
    put(cpu, this.wrapping_add(32), 0);
    Some(0)
}
fn hwnd(cpu: &mut Cpu, obj: u32) -> u32 {
    if obj == 0 {
        0
    } else {
        get(cpu, obj.wrapping_add(32))
    }
}
fn modal(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![MODAL, cpu.ecx()], 4)
}
fn dialog_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[window, msg, wp, lp] = args else {
        unreachable!()
    };
    if msg == 0x110 {
        put(cpu, lp.wrapping_add(32), window);
        let rect = user32::user(cpu).screen_rect(window);
        let at_origin = u32::from(rect.left == 0 && rect.top == 0);
        return task::start(cpu, task::MFC42, vec![INIT, lp, at_origin], 0);
    }
    if msg != 0x111 && msg != 0x10 {
        return Some(0);
    }
    let Some(vars) = task::running_vars(cpu, task::MFC42, |v| {
        v.first() == Some(&MODAL)
            && v.get(1)
                .is_some_and(|obj| super::peek_32(cpu, obj.wrapping_add(32)) == Some(window))
    }) else {
        return Some(0);
    };
    let dlg = vars[1];

    // The main thread exits with the wParam of the message it
    // pumped. A posted command and a button click differ here.
    let last = user32::dialog::pumped_wparam(cpu, window).unwrap_or(0);
    put(cpu, state() + 0x1110, last);
    match if msg == 0x10 { 2 } else { wp & 0xffff } {
        1 => task::start(cpu, task::MFC42, vec![COMMAND, dlg, 51], 0),
        2 => task::start(cpu, task::MFC42, vec![COMMAND, dlg, 52], 0),
        _ => Some(0),
    }
}
fn on_init(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![EXCHANGE, cpu.ecx(), 0], 16)
}
fn on_ok(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![EXCHANGE, cpu.ecx(), 1], 16)
}
fn on_cancel(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::dialog::end_dialog(cpu, &[window, 2])
}
fn control(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dlg = get(cpu, args[0].wrapping_add(4));
    let window = hwnd(cpu, dlg);
    let item = user32::dialog::get_dlg_item(cpu, &[window, args[1]])?;
    let obj = args[2];
    if item != 0 && hwnd(cpu, obj) == 0 {
        // Track attachments on the modal call. Applications can
        // inspect all the fields of the CWnd and CDialog objects.
        let head = task::current_scratch(cpu, task::MFC42, |_, v| v == [MODAL, dlg])?;
        let node = msvcrt::heap_alloc(cpu, 12)?;
        let handler = address(cpu, "ControlProc");
        let old = user32::window::set_window_long(cpu, &[item, (-4i32) as u32, handler])?;
        // The saved procedure belongs to the CWnd. It survives the
        // first dialog and is used again when the object is reused.
        let saved = obj.wrapping_add(44);
        if get(cpu, saved) == 0 {
            put(cpu, saved, old);
        }
        let next = get(cpu, head);
        put(cpu, node, next);
        put(cpu, node + 4, obj);
        put(cpu, node + 8, item);
        put(cpu, head, node);
        put(cpu, obj.wrapping_add(32), item);
    }
    Some(0)
}
// A control belongs to the modal dialog whose DDX attached it.
fn attachment(cpu: &mut Cpu, window: u32) -> Option<u32> {
    let parent = user32::user(cpu).window(window)?.parent;
    let head = task::current_scratch(cpu, task::MFC42, |_, v| {
        v.first() == Some(&MODAL)
            && v.get(1)
                .is_some_and(|obj| super::peek_32(cpu, obj.wrapping_add(32)) == Some(parent))
    })?;
    let mut node = get(cpu, head);
    let mut seen = std::collections::HashSet::new();
    while node != 0 && seen.insert(node) {
        if get(cpu, node.wrapping_add(8)) == window {
            return Some(node);
        }
        node = get(cpu, node);
    }
    None
}

fn control_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(node) = attachment(cpu, args[0]) else {
        return Some(0);
    };
    let obj = get(cpu, node.wrapping_add(4));
    let vars = vec![CONTROL, obj, args[1], args[2], args[3]];
    task::start(cpu, task::MFC42, vars, 0)
}

fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let Some(node) = attachment(cpu, window) else {
        return Some(0);
    };
    let old = get(cpu, cpu.ecx().wrapping_add(44));
    if args[0] == user32::message::WM_NCDESTROY {
        let vars = vec![NC_DESTROY, cpu.ecx(), node, old, window, args[1], args[2]];
        return task::start(cpu, task::MFC42, vars, 0);
    }
    user32::message::call_window_proc(cpu, &[old, window, args[0], args[1], args[2]])
}

// UpdateData catches a validation failure before OnOK can EndDialog.
// The direct callback has no guest frame to unwind in this case.
// Do not skip a guest exception handler or another system callback.
fn fail(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if let Some(t) = task::callback_task(cpu, task::MFC42)
        && t.var(0) == EXCHANGE
        && t.step == 1
        && t.scratch == cpu.ecx()
        && let Some(tib) = process(cpu).current_thread().map(|t| t.tib)
        && get(cpu, tib) == t.var(7)
    {
        cpu.set_ebx(t.var(3));
        cpu.set_esi(t.var(4));
        cpu.set_edi(t.var(5));
        cpu.set_ebp(t.var(6));
        call::unwound_to(cpu, t.resume.1);
        call::finish(cpu, t.resume, 0);
    } else {
        super::fatal(cpu, "MFC42 validation with a guest exception handler", None);
    }
    None
}

fn menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(0);
    }
    let mut at = state() + 0x1500;
    while at < state() + 0x2000 {
        let handle = get(cpu, at + 4);
        if handle == args[0] {
            return Some(at);
        }
        if handle == 0 {
            put(cpu, at + 4, args[0]);
            return Some(at);
        }
        at += 8;
    }
    Some(0)
}
fn list_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![LIST, cpu.ecx(), args[0], args[1]], 0)
}

// An empty CString points just past a shared, locked CStringData.
// The program reads the length inline eight bytes before the text.
fn empty(cpu: &mut Cpu) -> u32 {
    let header = state() + 0x1200;
    put(cpu, header, u32::MAX);
    header + 12
}
fn string_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let data = empty(cpu);
    put(cpu, obj, data);
    Some(obj)
}
fn release(cpu: &mut Cpu, obj: u32) {
    let data = get(cpu, obj);
    if data == 0 || data == empty(cpu) {
        return;
    }
    let header = data.wrapping_sub(12);
    let count = get(cpu, header) as i32;
    if count <= 1 {
        msvcrt::heap_free(cpu, header);
    } else {
        put(cpu, header, count as u32 - 1);
    }
}
fn string_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    release(cpu, cpu.ecx());
    Some(0)
}
fn assign(cpu: &mut Cpu, obj: u32, text: &[u8]) -> Option<u32> {
    let n = u32::try_from(text.len()).ok()?;
    let old = get(cpu, obj);
    let unique = get(cpu, old.wrapping_sub(12)) == 1;
    if n == 0 && !unique {
        release(cpu, obj);
        let nil = empty(cpu);
        put(cpu, obj, nil);
        return Some(obj);
    }
    let data = if unique && get(cpu, old.wrapping_sub(4)) >= n {
        old
    } else {
        // The small blocks leave room for subsequent assignments.
        let capacity = match n {
            0..=64 => 64,
            65..=128 => 128,
            129..=256 => 256,
            257..=512 => 512,
            _ => n,
        };
        let header = msvcrt::heap_alloc(cpu, capacity.checked_add(13)?)?;
        put(cpu, header, 1);
        put(cpu, header + 8, capacity);
        release(cpu, obj);
        put(cpu, obj, header + 12);
        header + 12
    };
    put(cpu, data.wrapping_sub(8), n);
    cpu.bus.guest_write_bytes(data, text);
    cpu.bus.guest_write_8(data.wrapping_add(n), 0);
    Some(obj)
}
fn string_assign(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = if args[0] == 0 {
        Vec::new()
    } else {
        msvcrt::cstr(cpu, args[0])?
    };
    assign(cpu, cpu.ecx(), &bytes)
}
fn load_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let module = resource(cpu, &[])?;
    let units = user32::resource::string_units(cpu, module, args[0])?.unwrap_or_default();
    let text = super::nls::ansi(cpu).encode(&units);
    assign(cpu, cpu.ecx(), &text)?;
    Some(u32::from(!text.is_empty()))
}

const MAIN: u32 = 1;
const MODAL: u32 = 2;
const INIT: u32 = 3;
const COMMAND: u32 = 4;
const EXCHANGE: u32 = 5;
const LIST: u32 = 6;
const CONTROL: u32 = 7;
const DESTROY: u32 = 8;
const NC_DESTROY: u32 = 9;

// Derived classes put their own entry points in these vtable slots.
fn member(cpu: &mut Cpu, obj: u32, slot: u32, args: &[u32], step: u16) -> Next {
    let table = get(cpu, obj);
    let target = get(cpu, table.wrapping_add(4 * slot));
    cpu.set_ecx(obj);
    Next::call(target, args, step)
}
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let obj = t.var(1);
    match (t.var(0), t.step) {
        (MAIN, 0) => member(cpu, obj, 35, &[], 1),
        (MAIN, 1) if value != 0 => member(cpu, obj, 22, &[], 2),
        (MAIN, 1) => Next::Done(u32::MAX),
        (MAIN, 2) if value == 0 => member(cpu, obj, 28, &[], 3),
        (MAIN, 2) => {
            super::fatal(cpu, "MFC42 application message loop", None);
            Next::Stop
        }
        (CONTROL, 0) => member(cpu, obj, 40, &[t.var(2), t.var(3), t.var(4)], 1),
        (NC_DESTROY, 0) => Next::call(
            user32::address_of(cpu, "CallWindowProcA"),
            &[
                t.var(3),
                t.var(4),
                user32::message::WM_NCDESTROY,
                t.var(5),
                t.var(6),
            ],
            1,
        ),
        (NC_DESTROY, 1) => {
            // The override sees a detached CWnd as soon as its base
            // call returns, before the override itself returns.
            put(cpu, obj.wrapping_add(32), 0);
            put(cpu, t.var(2).wrapping_add(8), 0);
            Next::Done(value)
        }
        (DESTROY, 0) => Next::call(user32::address_of(cpu, "DestroyWindow"), &[t.var(2)], 1),
        (DESTROY, 1) => {
            put(cpu, obj.wrapping_add(32), 0);
            Next::Done(0)
        }
        (MODAL, 0) => {
            put(cpu, t.scratch, 0);
            let module = get(cpu, state() + 12);
            let name = get(cpu, obj.wrapping_add(64));
            let parent = get(cpu, obj.wrapping_add(84));
            let owner = hwnd(cpu, parent);
            let proc = address(cpu, "DialogProc");
            Next::call(
                user32::address_of(cpu, "DialogBoxParamA"),
                &[module, name, owner, proc, obj],
                1,
            )
        }
        (MODAL, 1) => {
            put(cpu, obj.wrapping_add(32), 0);
            let mut node = get(cpu, t.scratch);
            let mut visited = std::collections::HashSet::new();
            while node != 0 && visited.insert(node) {
                // Only the base WM_NCDESTROY handler detaches the
                // object. An override may have consumed the message.
                let next = get(cpu, node);
                msvcrt::heap_free(cpu, node);
                node = next;
            }

            Next::Done(value)
        }
        (INIT, 0) => member(cpu, obj, 49, &[], 1),
        (INIT, 1) => {
            // An unpositioned top-level dialog is centered after its
            // InitDialog override, before the first queued command.
            let window = hwnd(cpu, obj);
            let area = user32::sysparams::work_area(cpu);
            let Some(w) = user32::user(cpu).window(window) else {
                return Next::Done(value);
            };
            let rect = w.rect;
            if t.var(2) == 0
                || rect.left != 0
                || rect.top != 0
                || w.style & (WS_VISIBLE | WS_CHILD) != 0
            {
                return Next::Done(value);
            }
            let x = area.left + area.width() / 2 - rect.width() / 2;
            let y = area.top + area.height() / 2 - rect.height() / 2;
            t.set(2, value);
            Next::call(
                user32::address_of(cpu, "SetWindowPos"),
                &[
                    window,
                    0,
                    x as u32,
                    y as u32,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                ],
                2,
            )
        }
        (INIT, 2) => Next::Done(t.var(2)),
        (COMMAND, 0) => member(cpu, obj, t.var(2), &[], 1),
        (COMMAND, 1) => Next::Done(1),
        (EXCHANGE, 0) => {
            let tib = process(cpu).current_thread().unwrap().tib;
            t.set(3, cpu.ebx());
            t.set(4, cpu.esi());
            t.set(5, cpu.edi());
            t.set(6, cpu.ebp());
            t.set(7, get(cpu, tib));
            put(cpu, t.scratch, t.var(2));
            put(cpu, t.scratch + 4, obj);
            member(cpu, obj, 35, &[t.scratch], 1)
        }
        (EXCHANGE, 1) if t.var(2) != 0 => {
            let window = hwnd(cpu, obj);
            Next::call(user32::address_of(cpu, "EndDialog"), &[window, 1], 2)
        }
        (EXCHANGE, _) => Next::Done(1),
        (LIST, 0) => {
            let window = hwnd(cpu, obj);
            Next::call(
                user32::address_of(cpu, "SendMessageA"),
                &[window, 0x18a, t.var(2), 0],
                1,
            )
        }
        (LIST, 1) => {
            let Some(size) = value.checked_add(1) else {
                return Next::Done(u32::MAX);
            };
            let Some(p) = msvcrt::heap_alloc(cpu, size) else {
                return Next::Done(u32::MAX);
            };
            t.set(4, p);
            t.set(5, value);
            let window = hwnd(cpu, obj);
            Next::call(
                user32::address_of(cpu, "SendMessageA"),
                &[window, 0x189, t.var(2), p],
                2,
            )
        }
        (LIST, 2) => {
            // An owner-drawn list without strings returns a DWORD.
            // Stop at an embedded NUL or the end of the returned item.
            if value <= t.var(5)
                && let Some(text) = msvcrt::cstr_n(cpu, t.var(4), value as usize)
            {
                assign(cpu, t.var(3), &text);
            }
            msvcrt::heap_free(cpu, t.var(4));
            Next::Done(value)
        }
        _ => Next::Done(value),
    }
}
