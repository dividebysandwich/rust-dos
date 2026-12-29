//! The IUnknown proxy of an Automation object in another Win16 task.

use super::{call_method, current, linear, method_address, ole, read_guid, thunk, write_32};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win16::{builtin, live_task, module_index};
use crate::win32::com::{E_NOINTERFACE, E_OUTOFMEMORY, S_OK};
use crate::win32::user32::{self, message, window};

const ADD_REF: u32 = 0x0400;
const RELEASE: u32 = 0x0401;
const E_INVALIDARG: u32 = 0x8000_0003;
const MK_E_UNAVAILABLE: u32 = 0x8004_01E3;
const RPC_E_DISCONNECTED: u32 = 0x8001_0108;
const METHODS: [&str; 3] = ["ActiveQueryInterface", "ActiveAddRef", "ActiveRelease"];

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::win16) struct Proxy {
    pointer: u32,
    client: u16,
    owner: u16,
    hwnd: u32,
    object: u32,
    refs: u32,
    held: bool,
}

crate::state_fields!(Proxy {
    pointer,
    client,
    owner,
    hwnd,
    object,
    refs,
    held
});

fn index(cpu: &mut Cpu, pointer: u32) -> Option<usize> {
    ole(cpu)
        .active_proxies
        .iter()
        .position(|p| p.pointer == pointer)
}

fn remove(cpu: &mut Cpu, index: usize) {
    let proxy = ole(cpu).active_proxies.remove(index);
    super::super::free(cpu, proxy.pointer);
}

fn owner_window(cpu: &mut Cpu, owner: u16, module: usize) -> u32 {
    let win16 = &cpu.bus.win32.win16;
    let Some(task) = live_task(win16, owner) else {
        return 0;
    };
    let tid = win16.tasks[task].tid;
    let pid = win16.pid;
    if let Some(hwnd) = ole(cpu)
        .active_windows
        .iter()
        .find(|(task, _)| *task == owner)
        .map(|&(_, hwnd)| hwnd)
        && user32::user(cpu).window(hwnd).is_some_and(|w| w.tid == tid)
    {
        return hwnd;
    }
    let Some(target) = builtin::stub_address(cpu, module, "ActiveObjectWindow") else {
        return 0;
    };
    let procedure = thunk::proc32(cpu, target, thunk::KIND_WNDPROC, 0);
    if procedure == 0 {
        return 0;
    }
    user32::init(cpu);
    let hwnd = window::new_hidden(
        user32::user(cpu),
        "OleWin16ActiveWindow",
        procedure,
        window::Window {
            tid,
            pid,
            ..Default::default()
        },
    );
    if hwnd != 0 {
        let map = &mut ole(cpu).active_windows;
        map.retain(|(task, _)| *task != owner);
        map.push((owner, hwnd));
    }
    hwnd
}

fn send(cpu: &mut Cpu, hwnd: u32, message: u32, pointer: u32, out: u32) {
    let send = user32::address_of(cpu, "SendMessage16");
    thunk::call32(
        cpu,
        send,
        &[hwnd, message, 0, pointer],
        thunk::POST_OLE_ACTIVE_PROXY,
        vec![pointer, out],
    );
}

pub(super) fn lookup(cpu: &mut Cpu, owner: u16, object: u32, out: u32) -> Option<u32> {
    let client = current(cpu);
    if let Some(proxy) = ole(cpu)
        .active_proxies
        .iter_mut()
        .find(|p| p.client == client && p.owner == owner && p.object == object && p.refs != 0)
    {
        proxy.refs += 1;
        let pointer = proxy.pointer;
        write_32(cpu, out, pointer);
        return Some(S_OK);
    }
    let Some(module) = module_index(cpu, super::super::compobj_handle(cpu)) else {
        return Some(MK_E_UNAVAILABLE);
    };
    let hwnd = owner_window(cpu, owner, module);
    if hwnd == 0 {
        return Some(MK_E_UNAVAILABLE);
    }
    let pointer = super::super::alloc(cpu, 16);
    if pointer == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let base = linear(cpu, pointer);
    write_32(cpu, base, pointer + 4);
    for (i, name) in METHODS.iter().enumerate() {
        let Some(method) = builtin::stub_address(cpu, module, name) else {
            super::super::free(cpu, pointer);
            return Some(MK_E_UNAVAILABLE);
        };
        write_32(cpu, base + 4 + 4 * i as u32, method);
    }
    ole(cpu).active_proxies.push(Proxy {
        pointer,
        client,
        owner,
        hwnd,
        object,
        refs: 1,
        held: false,
    });
    send(cpu, hwnd, ADD_REF, pointer, out);
    None
}

pub(in crate::win16) fn post(
    cpu: &mut Cpu,
    result: u32,
    data: &[u32],
    _: &mut Context,
) -> Option<u32> {
    let [pointer, out] = data[..] else {
        unreachable!()
    };
    let proxy = index(cpu, pointer);
    if out == 0 {
        if let Some(i) = proxy {
            remove(cpu, i);
        }
        return Some(0);
    }
    if let Some(i) = proxy {
        if result == 1 && ole(cpu).active_proxies[i].held {
            write_32(cpu, out, pointer);
            return Some(S_OK);
        }
        remove(cpu, i);
    }
    Some(MK_E_UNAVAILABLE)
}

/// This window is owned by the task whose methods must execute.
pub(in crate::win16) fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, message, asynchronous, pointer] = args[..] else {
        unreachable!()
    };
    let Some(i) = index(cpu, pointer) else {
        return Some(0);
    };
    let Proxy {
        owner,
        hwnd: window,
        object,
        refs,
        held,
        ..
    } = ole(cpu).active_proxies[i];
    if owner != current(cpu) || hwnd != window || object == 0 {
        return Some(0);
    }
    match message {
        ADD_REF if refs != 0 && !held && method_address(cpu, object, 1) != 0 => {
            ole(cpu).active_proxies[i].held = true;
            call_method(cpu, object, 1, &[], "", Some(1))
        }
        RELEASE if refs == 0 && held => {
            if asynchronous != 0 {
                remove(cpu, i);
            } else {
                ole(cpu).active_proxies[i].held = false;
            }
            call_method(cpu, object, 2, &[], "", Some(1))
        }
        _ => Some(0),
    }
}

pub(in crate::win16) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [pointer, iid, out] = args[..] else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    write_32(cpu, out, 0);
    if read_guid(cpu, iid) != super::super::IID_IUNKNOWN {
        return Some(E_NOINTERFACE);
    }
    let Some(i) = index(cpu, pointer) else {
        return Some(RPC_E_DISCONNECTED);
    };
    ole(cpu).active_proxies[i].refs += 1;
    write_32(cpu, out, pointer);
    Some(S_OK)
}

pub(in crate::win16) fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = index(cpu, args[0]) else {
        return Some(0);
    };
    let proxy = &mut ole(cpu).active_proxies[i];
    proxy.refs += 1;
    Some(proxy.refs)
}

pub(in crate::win16) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = index(cpu, args[0]) else {
        return Some(0);
    };
    let proxy = &mut ole(cpu).active_proxies[i];
    proxy.refs = proxy.refs.saturating_sub(1);
    if proxy.refs != 0 {
        return Some(proxy.refs);
    }
    if !proxy.held {
        remove(cpu, i);
        return Some(0);
    }
    let Proxy { pointer, hwnd, .. } = *proxy;
    send(cpu, hwnd, RELEASE, pointer, 0);
    None
}

/// An owner going away disconnects every outstanding proxy. The caller
/// releases the returned references while the owner can still run.
pub(super) fn disconnect_owner(cpu: &mut Cpu, task: u16, release: &mut Vec<u32>) {
    for proxy in ole(cpu)
        .active_proxies
        .iter_mut()
        .filter(|p| p.owner == task)
    {
        if proxy.held {
            release.push(proxy.object);
        }
        proxy.object = 0;
        proxy.held = false;
    }
    while let Some(i) = ole(cpu)
        .active_proxies
        .iter()
        .position(|p| p.owner == task && p.client == 0)
    {
        remove(cpu, i);
    }
}

pub(super) fn drop_client(cpu: &mut Cpu, task: u16) {
    let pointers: Vec<_> = ole(cpu)
        .active_proxies
        .iter()
        .filter(|p| p.client == task)
        .map(|p| p.pointer)
        .collect();
    for pointer in pointers {
        let Some(i) = index(cpu, pointer) else {
            continue;
        };
        let proxy = &mut ole(cpu).active_proxies[i];
        proxy.refs = 0;
        proxy.client = 0;
        let hwnd = proxy.hwnd;
        let tid = if proxy.held {
            user32::user(cpu).window(hwnd).map(|w| w.tid)
        } else {
            None
        };
        if let Some(tid) = tid {
            message::post(
                cpu,
                tid,
                message::Msg {
                    hwnd,
                    message: RELEASE,
                    wparam: 1,
                    lparam: pointer,
                    ..Default::default()
                },
            );
        } else {
            remove(cpu, i);
        }
    }
}

pub(super) fn forget_window(cpu: &mut Cpu, task: u16) {
    ole(cpu).active_windows.retain(|(owner, _)| *owner != task);
}
