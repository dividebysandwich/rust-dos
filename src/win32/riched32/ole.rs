//! IRichEditOle, which a rich edit control gives for EM_GETOLEINTERFACE.
//! MFC's CRichEditView asks each control for it and calls SetHostNames
//! when a document is opened, and doesn't expect a null pointer (the
//! readme viewer of Sydney 2000).
//!
//! The control here has no objects in its text, so the calls answer as
//! Windows 98 SE's do for a text without any
//! (fixtures/probe-rich-edit-ole). What makes objects or takes them from
//! elsewhere (GetClientSite, InsertObject, GetClipboardData and
//! ImportDataObject) gives E_NOTIMPL, but for a null pointer or an empty
//! range.
//!
//! The control holds one reference to its interface until it is destroyed.
//! The count is in the block, after `com`'s words.

use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER, Guid, REGDB_E_CLASSNOTREG, S_OK,
};
use crate::win32::stubs::{Api, Conv, Handler, Vtable};
use crate::win32::user32::controls::edit::rich;

const IID_IRICHEDITOLE: Guid = Guid::new(0x20D00, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// Where the reference count is in the interface's block.
const COUNT: u32 = com::HEADER;

/// A method's entry in a DLL's list of functions, which doesn't export it.
pub const fn method(name: &'static str, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal: 0,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions of a DLL whose window procedure is `$proc`: that, and
/// IRichEditOle's methods. Append only (see `stubs`).
macro_rules! apis {
    ($proc:expr) => {{
        use $crate::win32::riched32::ole::{self, method};
        &[
            $proc,
            method("IRichEditOle_QueryInterface", 3, ole::query_interface),
            method("IRichEditOle_AddRef", 1, ole::add_ref),
            method("IRichEditOle_Release", 1, ole::release),
            method("IRichEditOle_GetClientSite", 2, ole::gives_nothing),
            method("IRichEditOle_GetObjectCount", 1, ole::no_objects),
            method("IRichEditOle_GetLinkCount", 1, ole::no_objects),
            method("IRichEditOle_GetObject", 4, ole::no_such_object),
            method("IRichEditOle_InsertObject", 2, ole::insert_object),
            method("IRichEditOle_ConvertObject", 4, ole::no_such_object),
            method("IRichEditOle_ActivateAs", 3, ole::activate_as),
            method("IRichEditOle_SetHostNames", 3, ole::done),
            method("IRichEditOle_SetLinkAvailable", 3, ole::no_such_object),
            method("IRichEditOle_SetDvaspect", 3, ole::no_such_object),
            method("IRichEditOle_HandsOffStorage", 2, ole::no_such_object),
            method("IRichEditOle_SaveCompleted", 3, ole::no_such_object),
            method("IRichEditOle_InPlaceDeactivate", 1, ole::done),
            method("IRichEditOle_ContextSensitiveHelp", 2, ole::done),
            method("IRichEditOle_GetClipboardData", 4, ole::get_clipboard_data),
            method("IRichEditOle_ImportDataObject", 4, ole::not_done),
        ]
    }};
}
pub(super) use apis;

pub static VTABLES: &[Vtable] = &[Vtable {
    name: "IRichEditOle",
    methods: &[
        "IRichEditOle_QueryInterface",
        "IRichEditOle_AddRef",
        "IRichEditOle_Release",
        "IRichEditOle_GetClientSite",
        "IRichEditOle_GetObjectCount",
        "IRichEditOle_GetLinkCount",
        "IRichEditOle_GetObject",
        "IRichEditOle_InsertObject",
        "IRichEditOle_ConvertObject",
        "IRichEditOle_ActivateAs",
        "IRichEditOle_SetHostNames",
        "IRichEditOle_SetLinkAvailable",
        "IRichEditOle_SetDvaspect",
        "IRichEditOle_HandsOffStorage",
        "IRichEditOle_SaveCompleted",
        "IRichEditOle_InPlaceDeactivate",
        "IRichEditOle_ContextSensitiveHelp",
        "IRichEditOle_GetClipboardData",
        "IRichEditOle_ImportDataObject",
    ],
}];

/// EM_GETOLEINTERFACE(0, out): the interface of the control `hwnd` of the
/// DLL at `dll` in `stubs::DLLS`, made the first time, with a reference
/// for the caller.
pub fn give(cpu: &mut Cpu, dll: usize, hwnd: u32, out: u32) -> u32 {
    let made = rich::ole_object(cpu, hwnd);
    let object = if made != 0 {
        made
    } else {
        let Some(new) = com::new_interface(cpu, dll, 0, hwnd, 4) else {
            return 0;
        };
        // The control's own reference.
        cpu.bus.guest_write_32(new + COUNT, 1);
        // Where a page of the block was missing, the message runs again
        // and makes another one.
        if cpu.bus.guest_faulted() {
            com::free_interface(cpu, new);
            return 0;
        }
        rich::set_ole_object(cpu, hwnd, new);
        new
    };
    // Rich Edit 1.0 faults without a place for it, and 2.0 answers 1.
    if com::write_out(cpu, out, object) {
        count(cpu, object, 1);
    }
    1
}

/// Change the reference count of the interface `this` by `by`: the new
/// one. At 0 the interface goes.
fn count(cpu: &mut Cpu, this: u32, by: i32) -> u32 {
    if this == 0 || !cpu.bus.guest_probe(this, COUNT as usize + 4, true) {
        return 0;
    }
    let now = cpu
        .bus
        .guest_read_32(this + COUNT)
        .saturating_add_signed(by);
    cpu.bus.guest_write_32(this + COUNT, now);
    if now == 0 {
        com::free_interface(cpu, this);
    }
    now
}

/// Whether the program holds a reference to the interface `object`,
/// beside the control's own.
pub fn held(cpu: &mut Cpu, object: u32) -> bool {
    object != 0
        && cpu.bus.guest_probe(object, COUNT as usize + 4, true)
        && cpu.bus.guest_read_32(object + COUNT) > 1
}

/// The control whose interface `object` is has been destroyed: its
/// reference goes. An interface that the program still holds is there
/// until it is released, as Rich Edit 1.0's is.
pub fn control_destroyed(cpu: &mut Cpu, object: u32) {
    count(cpu, object, -1);
}

/// QueryInterface(this, iid, out).
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let known =
        Guid::read(cpu, iid).is_some_and(|i| i == com::IID_IUNKNOWN || i == IID_IRICHEDITOLE);
    if !com::write_out(cpu, out, if known { this } else { 0 }) {
        return Some(E_POINTER);
    }
    if !known {
        return Some(E_NOINTERFACE);
    }
    count(cpu, this, 1);
    Some(S_OK)
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(count(cpu, args[0], 1))
}

pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(count(cpu, args[0], -1))
}

/// The calls that succeed and change nothing without objects.
pub fn done(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// GetObjectCount and GetLinkCount.
pub fn no_objects(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// The calls about one object, by its number or the selection.
pub fn no_such_object(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_INVALIDARG)
}

/// ActivateAs(this, class, as).
pub fn activate_as(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(REGDB_E_CLASSNOTREG)
}

/// InsertObject(this, object).
pub fn insert_object(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    let null = args[1] == 0;
    Some(if null { E_INVALIDARG } else { E_NOTIMPL })
}

/// ImportDataObject.
pub fn not_done(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}

/// GetClientSite(this, out).
pub fn gives_nothing(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    com::write_out(cpu, args[1], 0);
    Some(E_NOTIMPL)
}

/// GetClipboardData(this, range, flags, out): an empty range has no data,
/// and the call succeeds.
pub fn get_clipboard_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, range, _, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    com::write_out(cpu, out, 0);
    let hwnd = if cpu.bus.guest_probe(this, com::HEADER as usize, false) {
        cpu.bus.guest_read_32(this + 4)
    } else {
        0
    };
    let (from, to) = if range == 0 {
        rich::selection(cpu, hwnd)
    } else if cpu.bus.guest_probe(range, 8, false) {
        let bus = &mut cpu.bus;
        (bus.guest_read_32(range), bus.guest_read_32(range + 4))
    } else {
        return Some(E_INVALIDARG);
    };
    Some(if from == to {
        S_OK
    } else {
        E_NOTIMPL
    })
}
