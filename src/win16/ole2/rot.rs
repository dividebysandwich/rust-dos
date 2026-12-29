//! File-moniker registrations in the Win16 Running Object Table.

use super::moniker::comparison_key;
use super::object::{
    E_INVALIDARG, E_NOINTERFACE, add_ref, make_object, output_address, release, storage,
    write_output,
};
use super::{
    CO_E_NOTINITIALIZED, current, method_address, ole, ole_guid, read_guid, task_initialized_com,
};
use crate::cpu::Cpu;
use crate::win32::com::{S_FALSE, S_OK};

pub(super) const SAVED: u16 = 263;

const IID_RUNNING_OBJECT_TABLE: u32 = 0x10;
const MK_S_MONIKERALREADYREGISTERED: u32 = 0x0004_01E7;
const UNSUPPORTED: &str = "FileMonikerUnsupported";

const METHODS: &[&str] = &[
    "RunningObjectsQueryInterface",
    "ClipboardAddRef",
    "ClipboardRelease",
    "RunningObjectsRegister",
    "RunningObjectsRevoke",
    "RunningObjectsIsRunning",
    UNSUPPORTED, // GetObject
    UNSUPPORTED, // NoteChangeTime
    UNSUPPORTED, // GetTimeOfLastChange
    UNSUPPORTED, // EnumRunning
];

#[derive(Clone, Debug, Default)]
pub(super) struct Table {
    object: u32,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, Default)]
struct Entry {
    task: u16,
    cookie: u32,
    key: Vec<u16>,
}

crate::state_fields!(Table { object, entries });
crate::state_fields!(Entry { task, cookie, key });

pub(super) fn remove_task(cpu: &mut Cpu, task: u16) {
    ole(cpu).rot.entries.retain(|entry| entry.task != task);
}

pub(in crate::win16) fn get_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !task_initialized_com(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    let out = args[1];
    if !write_output(cpu, out, &[0; 4]) {
        return Some(E_INVALIDARG);
    }
    let mut object = ole(cpu).rot.object;
    if storage(cpu, object, METHODS[0]).is_some() {
        add_ref(cpu, &[object]);
    } else {
        object = match make_object(cpu, METHODS, &[]) {
            Ok(object) => object,
            Err(error) => return Some(error),
        };
        ole(cpu).rot.object = object;
    }
    if write_output(cpu, out, &object.to_le_bytes()) {
        Some(S_OK)
    } else {
        release(cpu, &[object]);
        Some(E_INVALIDARG)
    }
}

pub(in crate::win16) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) || storage(cpu, this, METHODS[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    let Some(iid) = output_address(cpu, iid, 16) else {
        return Some(E_INVALIDARG);
    };
    let guid = read_guid(cpu, iid);
    if guid != ole_guid(0) && guid != ole_guid(IID_RUNNING_OBJECT_TABLE) {
        return Some(E_NOINTERFACE);
    }
    add_ref(cpu, &[this]);
    if write_output(cpu, out, &this.to_le_bytes()) {
        Some(S_OK)
    } else {
        release(cpu, &[this]);
        Some(E_INVALIDARG)
    }
}

pub(in crate::win16) fn register(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, flags, object, moniker, out] = args else {
        unreachable!()
    };
    if storage(cpu, this, METHODS[0]).is_none()
        || !write_output(cpu, out, &[0; 4])
        || flags & !3 != 0
        || method_address(cpu, object, 0) == 0
    {
        return Some(E_INVALIDARG);
    }
    let Some(key) = comparison_key(cpu, moniker) else {
        return Some(E_INVALIDARG);
    };
    let task = current(cpu);
    let state = ole(cpu);
    let already = state.rot.entries.iter().any(|entry| entry.key == key);
    state.next_cookie = state.next_cookie.wrapping_add(1).max(1);
    let cookie = state.next_cookie;
    if !write_output(cpu, out, &cookie.to_le_bytes()) {
        return Some(E_INVALIDARG);
    }
    ole(cpu).rot.entries.push(Entry { task, cookie, key });
    Some(if already {
        MK_S_MONIKERALREADYREGISTERED
    } else {
        S_OK
    })
}

pub(in crate::win16) fn revoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, cookie] = args else {
        unreachable!()
    };
    if storage(cpu, this, METHODS[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    let entries = &mut ole(cpu).rot.entries;
    let Some(i) = entries.iter().position(|entry| entry.cookie == cookie) else {
        return Some(E_INVALIDARG);
    };
    entries.remove(i);
    Some(S_OK)
}

pub(in crate::win16) fn is_running(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if storage(cpu, args[0], METHODS[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    let Some(key) = comparison_key(cpu, args[1]) else {
        return Some(E_INVALIDARG);
    };
    let present = ole(cpu).rot.entries.iter().any(|entry| entry.key == key);
    Some(if present { S_OK } else { S_FALSE })
}
