//! The IUnknown proxy of an Automation object in another Win16 task.

use super::{Class, call_method, current, linear, method_address, ole, read_guid, thunk, write_32};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win16::{builtin, live_task};
use crate::win32::com::{E_NOINTERFACE, E_OUTOFMEMORY, S_OK};
use crate::win32::user32::{self, message, window};

const ADD_REF: u32 = 0x0400;
const RELEASE: u32 = 0x0401;
const E_INVALIDARG: u32 = 0x8000_0003;
const MK_E_UNAVAILABLE: u32 = 0x8004_01E3;
const RPC_E_CALL_REJECTED: u32 = 0x8001_0001;
const RPC_E_DISCONNECTED: u32 = 0x8001_0108;
const WINDOW_CLASS: &str = "OleWin16ActiveWindow";
const METHODS: [&str; 3] = ["ActiveQueryInterface", "ActiveAddRef", "ActiveRelease"];

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::win16) struct Proxy {
    id: u32,
    pointer: u32,
    client: u16,
    owner: u16,
    hwnd: u32,
    object: u32,
    registration: u32,
    refs: u32,
    held: bool,
    ready: bool,
}

crate::state_fields!(Proxy {
    id,
    pointer,
    client,
    owner,
    hwnd,
    object,
    registration,
    refs,
    held,
    ready
});

impl Proxy {
    fn has_registration(&self, registrations: &[Class]) -> bool {
        registrations.iter().any(|entry| {
            entry.cookie == self.registration
                && entry.task == self.owner
                && entry.object == self.object
        })
    }
}

fn index(cpu: &mut Cpu, pointer: u32) -> Option<usize> {
    ole(cpu)
        .active_proxies
        .iter()
        .position(|p| p.pointer == pointer)
}

fn by_id(cpu: &mut Cpu, id: u32) -> Option<usize> {
    ole(cpu).active_proxies.iter().position(|p| p.id == id)
}

fn remove(cpu: &mut Cpu, index: usize) {
    let proxy = ole(cpu).active_proxies.remove(index);
    super::super::free(cpu, proxy.pointer);
}

fn owner_window(cpu: &mut Cpu, owner: u16) -> u32 {
    let win16 = &cpu.bus.win32.win16;
    let Some(task) = live_task(win16, owner) else {
        return 0;
    };
    let tid = win16.tasks[task].tid;
    let pid = win16.pid;
    user32::init(cpu);
    let user = user32::user(cpu);
    if let Some(class) = user32::class::find_system(user, WINDOW_CLASS)
        && let Some(hwnd) = user.windows_of(tid).into_iter().find(|&hwnd| {
            user.window(hwnd)
                .is_some_and(|w| w.class == class && w.pid == pid)
        })
    {
        return hwnd;
    }
    // USER outlives COMPOBJ even if a program unloads its OLE modules.
    let Some(target) = builtin::find("USER")
        .and_then(|module| builtin::stub_address(cpu, module, "ActiveObjectWindow"))
    else {
        return 0;
    };
    let procedure = thunk::proc32(cpu, target, thunk::KIND_WNDPROC, 0);
    if procedure == 0 {
        return 0;
    }
    window::new_hidden(
        user32::user(cpu),
        WINDOW_CLASS,
        procedure,
        window::Window {
            tid,
            pid,
            ..Default::default()
        },
    )
}

fn send(cpu: &mut Cpu, hwnd: u32, message: u32, id: u32, out: u32) {
    let send = user32::address_of(cpu, "SendMessage16");
    thunk::call32(
        cpu,
        send,
        &[hwnd, message, 0, id],
        thunk::POST_OLE_ACTIVE_PROXY,
        vec![id, out],
    );
}

pub(super) fn lookup(cpu: &mut Cpu, entry: &Class, out: u32) -> Option<u32> {
    let owner = entry.task;
    let object = entry.object;
    let client = current(cpu);
    if let Some(proxy) = ole(cpu)
        .active_proxies
        .iter_mut()
        .find(|p| p.client == client && p.owner == owner && p.object == object && p.refs != 0)
    {
        if !proxy.ready {
            return Some(RPC_E_CALL_REJECTED);
        }
        proxy.refs += 1;
        let pointer = proxy.pointer;
        write_32(cpu, out, pointer);
        return Some(S_OK);
    }
    let Some(module) = builtin::find("COMPOBJ") else {
        return Some(MK_E_UNAVAILABLE);
    };
    let hwnd = owner_window(cpu, owner);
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
    let state = ole(cpu);
    let id = state.next_active_proxy.wrapping_add(1).max(1);
    *state.next_active_proxy = id;
    state.active_proxies.push(Proxy {
        id,
        pointer,
        client,
        owner,
        hwnd,
        object,
        registration: entry.cookie,
        refs: 1,
        held: false,
        ready: false,
    });
    send(cpu, hwnd, ADD_REF, id, out);
    None
}

pub(in crate::win16) fn post(
    cpu: &mut Cpu,
    result: u32,
    data: &[u32],
    _: &mut Context,
) -> Option<u32> {
    let [id, out] = data[..] else { unreachable!() };
    let proxy = by_id(cpu, id);
    if out == 0 {
        if let Some(i) = proxy {
            remove(cpu, i);
        }
        return Some(0);
    }
    if let Some(i) = proxy {
        let proxy = &mut ole(cpu).active_proxies[i];
        if proxy.client == 0 {
            // A reentrant CoUninitialize can cancel the lookup while
            // the owner is in AddRef. The queued release still owns it.
            return Some(MK_E_UNAVAILABLE);
        }
        if result == 1 && proxy.held {
            proxy.ready = true;
            let pointer = proxy.pointer;
            write_32(cpu, out, pointer);
            return Some(S_OK);
        }
        remove(cpu, i);
    }
    Some(MK_E_UNAVAILABLE)
}

/// This window is owned by the task whose methods must execute.
pub(in crate::win16) fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [hwnd, message, asynchronous, id] = args[..] else {
        unreachable!()
    };
    let Some(i) = by_id(cpu, id) else {
        return Some(0);
    };
    let proxy = ole(cpu).active_proxies[i];
    let Proxy {
        owner,
        hwnd: window,
        object,
        refs,
        held,
        ..
    } = proxy;
    if owner != current(cpu) || hwnd != window || object == 0 {
        return Some(0);
    }
    match message {
        ADD_REF if refs != 0 && !held => {
            // The owner can revoke the registration before pumping
            // this send. A fresh registration can reuse its pointer.
            if !proxy.has_registration(&ole(cpu).active_objects)
                || method_address(cpu, object, 1) == 0
            {
                return Some(0);
            }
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
    let Proxy { id, hwnd, .. } = *proxy;
    send(cpu, hwnd, RELEASE, id, 0);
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
        let id = proxy.id;
        let tid = if proxy.held {
            user32::user(cpu).window(hwnd).map(|w| w.tid)
        } else {
            None
        };
        if let Some(tid) = tid {
            message::queue_notify(
                cpu,
                tid,
                message::Msg {
                    hwnd,
                    message: RELEASE,
                    wparam: 1,
                    lparam: id,
                    ..Default::default()
                },
            );
        } else {
            remove(cpu, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_reused_object_pointer_does_not_restore_a_revoked_registration() {
        let proxy = Proxy {
            registration: 7,
            owner: 2,
            object: 0x1234_5678,
            ..Default::default()
        };
        let mut entry = Class {
            cookie: 7,
            task: 2,
            object: 0x1234_5678,
            ..Default::default()
        };
        assert!(proxy.has_registration(std::slice::from_ref(&entry)));
        entry.cookie = 8;
        assert!(!proxy.has_registration(&[entry]));
    }

    #[test]
    fn a_client_that_uninitializes_during_addref_gets_no_proxy() {
        let mut cpu = Cpu::new(PathBuf::from("."));
        ole(&mut cpu).active_proxies.push(Proxy {
            id: 1,
            pointer: 0x1234_5678,
            owner: 2,
            held: true,
            ..Default::default()
        });
        let mut resume = Context::of(&cpu);

        assert_eq!(
            post(&mut cpu, 1, &[1, 0x100], &mut resume),
            Some(MK_E_UNAVAILABLE)
        );
        let proxy = &ole(&mut cpu).active_proxies[0];
        assert!(proxy.held);
        assert!(!proxy.ready);
    }
}
