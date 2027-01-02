//! URLMON.DLL: Internet Explorer 5's moniker library, of version
//! 5.0.2614.3500 as Windows 98 SE has it. Programs that link MFC as a
//! library import it for MFC's asynchronous monikers, which few of them
//! ever use: Deer Hunter 2's configuration program doesn't start without
//! the DLL and calls none of its functions. The Shockwave Flash control
//! reads the films it shows with URL monikers, as in the menu on
//! Carmageddon II's Sold Out CD (#3589).
//!
//! What is here answers as `fixtures/probe-url-moniker` and
//! `fixtures/probe-urlmon-server` logged on Windows 98 SE:
//!
//! - monikers of URLs (moniker.rs) and their names (name.rs);
//! - the callback that a program registers in a bind context
//!   (callback.rs);
//! - BindToStorage of a local file (bind.rs), with its MIME type (mime.rs)
//!   and its stream (stream.rs).
//!
//! There is no connection to the Internet: an address on a server fails as
//! one that can't be reached does. Windows says so later, from the message
//! loop, to a program that binds asynchronously, and here BindToStorage
//! itself fails. BindToObject isn't done, nor are the monikers' IMarshal
//! and IROTData, and the other interfaces of Windows' binding and of its
//! callback's holder.
//!
//! A program that calls another function ends with the message for a
//! missing function, and GetProcAddress doesn't find it.
//!
//! Everything a moniker, a binding or a stream has is in its block in the
//! process heap (com.rs), so there is nothing to keep here.
//!
//! Windows 95 has the DLL only from an Internet Explorer's setup, so it is
//! there only under Windows 98 (`loader::from_windows_98`).

mod bind;
mod callback;
mod mime;
mod moniker;
mod name;
mod stream;

use super::ole32;
use super::stubs::{Api, Conv, Dll, Vtable};
use super::task::{self, Next, Task};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "URLMON.DLL",
    base: 0xBF26_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES,
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with Windows 98 SE's ordinals, and the methods of the
/// interfaces. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("DllCanUnloadNow", 23, 0, dll_can_unload_now),
    stdcall("DllRegisterServer", 26, 0, dll_register_server),
    stdcall("CreateURLMoniker", 22, 3, moniker::create_url_moniker),
    stdcall("RegisterBindStatusCallback", 52, 4, callback::register),
    stdcall("RevokeBindStatusCallback", 57, 2, callback::revoke),
    stdcall("CreateAsyncBindCtx", 19, 4, callback::create_async_bind_ctx),
    stdcall("HlinkSimpleNavigateToMoniker", 43, 8, moniker::navigate),
    stdcall("IUrlMoniker_QueryInterface", 0, 3, moniker::query_interface),
    stdcall("IUrlMoniker_AddRef", 0, 1, moniker::add_ref),
    stdcall("IUrlMoniker_Release", 0, 1, moniker::release),
    stdcall("IUrlMoniker_GetClassID", 0, 2, moniker::get_class_id),
    stdcall("IUrlMoniker_IsDirty", 0, 1, moniker::is_dirty),
    stdcall("IUrlMoniker_Load", 0, 2, moniker::load),
    stdcall("IUrlMoniker_Save", 0, 3, moniker::save),
    stdcall("IUrlMoniker_GetSizeMax", 0, 2, moniker::get_size_max),
    stdcall("IUrlMoniker_BindToObject", 0, 5, moniker::bind_to_object),
    stdcall("IUrlMoniker_BindToStorage", 0, 5, bind::bind_to_storage),
    stdcall("IUrlMoniker_Reduce", 0, 5, moniker::reduce),
    stdcall("IUrlMoniker_ComposeWith", 0, 4, moniker::compose_with),
    stdcall("IUrlMoniker_Enum", 0, 3, moniker::enumerate),
    stdcall("IUrlMoniker_IsEqual", 0, 2, moniker::is_equal),
    stdcall("IUrlMoniker_Hash", 0, 2, moniker::hash),
    stdcall("IUrlMoniker_IsRunning", 0, 4, moniker::is_running),
    stdcall(
        "IUrlMoniker_GetTimeOfLastChange",
        0,
        4,
        moniker::get_time_of_last_change,
    ),
    stdcall("IUrlMoniker_Inverse", 0, 2, moniker::inverse),
    stdcall(
        "IUrlMoniker_CommonPrefixWith",
        0,
        3,
        moniker::common_prefix_with,
    ),
    stdcall(
        "IUrlMoniker_RelativePathTo",
        0,
        3,
        moniker::relative_path_to,
    ),
    stdcall(
        "IUrlMoniker_GetDisplayName",
        0,
        4,
        moniker::get_display_name,
    ),
    stdcall(
        "IUrlMoniker_ParseDisplayName",
        0,
        6,
        moniker::parse_display_name,
    ),
    stdcall(
        "IUrlMoniker_IsSystemMoniker",
        0,
        2,
        moniker::is_system_moniker,
    ),
    stdcall("IUrlHolder_QueryInterface", 0, 3, callback::query_interface),
    stdcall("IUrlHolder_AddRef", 0, 1, callback::add_ref),
    stdcall("IUrlHolder_Release", 0, 1, callback::release),
    stdcall("IUrlHolder_OnStartBinding", 0, 3, |cpu, a| {
        callback::forward(cpu, 3, a)
    }),
    stdcall("IUrlHolder_GetPriority", 0, 2, |cpu, a| {
        callback::forward(cpu, 4, a)
    }),
    stdcall("IUrlHolder_OnLowResource", 0, 2, |cpu, a| {
        callback::forward(cpu, 5, a)
    }),
    stdcall("IUrlHolder_OnProgress", 0, 5, |cpu, a| {
        callback::forward(cpu, 6, a)
    }),
    stdcall("IUrlHolder_OnStopBinding", 0, 3, |cpu, a| {
        callback::forward(cpu, 7, a)
    }),
    stdcall("IUrlHolder_GetBindInfo", 0, 3, |cpu, a| {
        callback::forward(cpu, 8, a)
    }),
    stdcall("IUrlHolder_OnDataAvailable", 0, 5, |cpu, a| {
        callback::forward(cpu, 9, a)
    }),
    stdcall("IUrlHolder_OnObjectAvailable", 0, 3, |cpu, a| {
        callback::forward(cpu, 10, a)
    }),
    stdcall("IUrlBinding_QueryInterface", 0, 3, bind::query_interface),
    stdcall("IUrlBinding_AddRef", 0, 1, bind::add_ref),
    stdcall("IUrlBinding_Release", 0, 1, bind::release),
    stdcall("IUrlBinding_Abort", 0, 1, bind::abort),
    stdcall("IUrlBinding_Suspend", 0, 1, bind::not_implemented),
    stdcall("IUrlBinding_Resume", 0, 1, bind::not_implemented),
    stdcall("IUrlBinding_SetPriority", 0, 2, bind::set_priority),
    stdcall("IUrlBinding_GetPriority", 0, 2, bind::get_priority),
    stdcall("IUrlBinding_GetBindResult", 0, 5, bind::get_bind_result),
    stdcall("IUrlStream_QueryInterface", 0, 3, stream::query_interface),
    stdcall("IUrlStream_AddRef", 0, 1, stream::add_ref),
    stdcall("IUrlStream_Release", 0, 1, stream::release),
    stdcall("IUrlStream_Read", 0, 4, stream::read),
    stdcall("IUrlStream_Write", 0, 4, stream::write),
    stdcall("IUrlStream_Seek", 0, 5, stream::seek),
    stdcall("IUrlStream_SetSize", 0, 3, stream::set_size),
    stdcall("IUrlStream_CopyTo", 0, 6, stream::copy_to),
    stdcall("IUrlStream_Commit", 0, 2, stream::not_implemented),
    stdcall("IUrlStream_Revert", 0, 1, stream::not_implemented),
    stdcall("IUrlStream_LockRegion", 0, 6, stream::not_implemented),
    stdcall("IUrlStream_UnlockRegion", 0, 6, stream::not_implemented),
    stdcall("IUrlStream_Stat", 0, 3, stream::stat),
    stdcall("IUrlStream_Clone", 0, 2, stream::clone),
];

/// The vtables, by their places in this list.
static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IUrlMoniker",
        methods: &[
            "IUrlMoniker_QueryInterface",
            "IUrlMoniker_AddRef",
            "IUrlMoniker_Release",
            "IUrlMoniker_GetClassID",
            "IUrlMoniker_IsDirty",
            "IUrlMoniker_Load",
            "IUrlMoniker_Save",
            "IUrlMoniker_GetSizeMax",
            "IUrlMoniker_BindToObject",
            "IUrlMoniker_BindToStorage",
            "IUrlMoniker_Reduce",
            "IUrlMoniker_ComposeWith",
            "IUrlMoniker_Enum",
            "IUrlMoniker_IsEqual",
            "IUrlMoniker_Hash",
            "IUrlMoniker_IsRunning",
            "IUrlMoniker_GetTimeOfLastChange",
            "IUrlMoniker_Inverse",
            "IUrlMoniker_CommonPrefixWith",
            "IUrlMoniker_RelativePathTo",
            "IUrlMoniker_GetDisplayName",
            "IUrlMoniker_ParseDisplayName",
            "IUrlMoniker_IsSystemMoniker",
        ],
    },
    Vtable {
        name: "IUrlHolder",
        methods: &[
            "IUrlHolder_QueryInterface",
            "IUrlHolder_AddRef",
            "IUrlHolder_Release",
            "IUrlHolder_OnStartBinding",
            "IUrlHolder_GetPriority",
            "IUrlHolder_OnLowResource",
            "IUrlHolder_OnProgress",
            "IUrlHolder_OnStopBinding",
            "IUrlHolder_GetBindInfo",
            "IUrlHolder_OnDataAvailable",
            "IUrlHolder_OnObjectAvailable",
        ],
    },
    Vtable {
        name: "IUrlBinding",
        methods: &[
            "IUrlBinding_QueryInterface",
            "IUrlBinding_AddRef",
            "IUrlBinding_Release",
            "IUrlBinding_Abort",
            "IUrlBinding_Suspend",
            "IUrlBinding_Resume",
            "IUrlBinding_SetPriority",
            "IUrlBinding_GetPriority",
            "IUrlBinding_GetBindResult",
        ],
    },
    Vtable {
        name: "IUrlStream",
        methods: &[
            "IUrlStream_QueryInterface",
            "IUrlStream_AddRef",
            "IUrlStream_Release",
            "IUrlStream_Read",
            "IUrlStream_Write",
            "IUrlStream_Seek",
            "IUrlStream_SetSize",
            "IUrlStream_CopyTo",
            "IUrlStream_Commit",
            "IUrlStream_Revert",
            "IUrlStream_LockRegion",
            "IUrlStream_UnlockRegion",
            "IUrlStream_Stat",
            "IUrlStream_Clone",
        ],
    },
];

fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("URLMON is a built-in DLL")
}

/// The place of the vtable `name` in `VTABLES`.
fn vtable(name: &str) -> usize {
    VTABLES
        .iter()
        .position(|v| v.name == name)
        .expect("a vtable of URLMON's")
}

const S_OK: u32 = 0;

/// Whether an HRESULT is an error.
fn failed(hr: u32) -> bool {
    (hr as i32) < 0
}

/// A copy of `text` with its 0 in memory of the task allocator.
fn task_string(cpu: &mut Cpu, text: &[u16]) -> Option<u32> {
    let at = ole32::task_alloc(cpu, 2 * (text.len() as u32 + 1));
    if at == 0 {
        return None;
    }
    write_string(cpu, at, text);
    Some(at)
}

/// Write `text` and its 0 at `at`.
fn write_string(cpu: &mut Cpu, at: u32, text: &[u16]) {
    let bytes: Vec<u8> = text
        .iter()
        .chain([&0])
        .flat_map(|c| c.to_le_bytes())
        .collect();
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// Bring in the stack that a task takes for `scratch` bytes and for its
/// calls into the program, of `args` arguments at most, the object among
/// them. False while it has to grow: the function then returns None with
/// nothing changed, and runs again.
fn reach(cpu: &mut Cpu, scratch: u32, args: usize) -> bool {
    task::reach(cpu, scratch, args);
    !cpu.bus.guest_faulted()
}

/// The call of the method `index` of the object `this`, to go on at
/// `step`. An object whose method can't be read is skipped (the step gets
/// 0).
fn method(cpu: &mut Cpu, this: u32, index: u32, args: &[u32], step: u16) -> Next {
    let target = ole32::stream::method(cpu, this, index).unwrap_or(0);
    let all: Vec<u32> = [this].iter().chain(args).copied().collect();
    Next::call(target, &all, step)
}

// The functions that call into the program, by the first variable of their
// task (`task::URLMON`).
const FN_BIND: u32 = 0;
const FN_COPY: u32 = 1;
const FN_FORWARD: u32 = 2;
const FN_REGISTER: u32 = 3;
const FN_REVOKE: u32 = 4;
const FN_LOAD: u32 = 5;
const FN_SAVE: u32 = 6;
const FN_NAVIGATE: u32 = 7;
const FN_RELEASE: u32 = 8;

/// The task's step.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        FN_BIND => bind::step(cpu, t, value),
        FN_COPY => stream::copy_step(cpu, t, value),
        FN_FORWARD => callback::forward_step(cpu, t, value),
        FN_REGISTER => callback::register_step(cpu, t, value),
        FN_REVOKE => callback::revoke_step(cpu, t, value),
        FN_LOAD => moniker::load_step(cpu, t, value),
        FN_SAVE => moniker::save_step(cpu, t, value),
        FN_NAVIGATE => moniker::navigate_step(cpu, t, value),
        FN_RELEASE => callback::release_step(cpu, t),
        _ => Next::Done(super::com::E_INVALIDARG),
    }
}

/// DllCanUnloadNow(): S_OK. Windows' gives S_FALSE once the process has
/// made one of its objects, also after the last one has gone.
fn dll_can_unload_now(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// DllRegisterServer(): S_OK. It writes none of the keys Windows' does,
/// since the built-in Windows has none of the DLL's protocol handlers.
fn dll_register_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}
