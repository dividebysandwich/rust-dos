//! Win16 item and composite monikers for OLE link descriptors.

use super::moniker::{CLASS_FILE_MONIKER, file_size_max, path_bytes, persisted_file, read_name};
use super::object::{
    E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, add_ref, output_address, return_object, storage,
    write_output,
};
use super::{CO_E_NOTINITIALIZED, ole_guid, read_guid, task_block, task_initialized_com};
use crate::cpu::Cpu;
use crate::win16::{peek, read_32};
use crate::win32::com::S_OK;

const CLASS_ITEM_MONIKER: u32 = 0x304;
const CLASS_COMPOSITE_MONIKER: u32 = 0x309;
const IID_IBINDCTX: u32 = 0xE;
const ITEM_KIND: u32 = 4;
const COMPOSITE_KIND: u32 = 1;

const CLASS: u32 = 8;
const NAME_LEN: u32 = 12;
const DATA_LEN: u32 = 16;
const MAX_SIZE: u32 = 20;
const CONTENTS: u32 = 24;
const UNSUPPORTED: &str = "FileMonikerUnsupported";

const MONIKER_METHODS: &[&str] = &[
    "LinkMonikerQueryInterface",
    "ClipboardAddRef",
    "ClipboardRelease",
    "LinkMonikerGetClassID",
    "FileMonikerIsDirty",
    UNSUPPORTED, // Load
    "LinkMonikerSave",
    "LinkMonikerGetSizeMax",
    UNSUPPORTED, // BindToObject
    UNSUPPORTED, // BindToStorage
    UNSUPPORTED, // Reduce
    UNSUPPORTED, // ComposeWith
    UNSUPPORTED, // Enum
    UNSUPPORTED, // IsEqual
    UNSUPPORTED, // Hash
    UNSUPPORTED, // IsRunning
    UNSUPPORTED, // GetTimeOfLastChange
    UNSUPPORTED, // Inverse
    UNSUPPORTED, // CommonPrefixWith
    UNSUPPORTED, // RelativePathTo
    "LinkMonikerGetDisplayName",
    UNSUPPORTED, // ParseDisplayName
    "LinkMonikerIsSystemMoniker",
];

const BIND_METHODS: &[&str] = &[
    "BindContextQueryInterface",
    "ClipboardAddRef",
    "ClipboardRelease",
    UNSUPPORTED, // RegisterObjectBound
    UNSUPPORTED, // RevokeObjectBound
    UNSUPPORTED, // ReleaseBoundObjects
    UNSUPPORTED, // SetBindOptions
    UNSUPPORTED, // GetBindOptions
    "BindContextGetRunningObjectTable",
    UNSUPPORTED, // RegisterObjectParam
    UNSUPPORTED, // GetObjectParam
    UNSUPPORTED, // EnumObjectParam
    UNSUPPORTED, // RevokeObjectParam
];

struct Moniker {
    class: u32,
    maximum: u32,
    name: Vec<u8>,
    data: Vec<u8>,
}

impl Moniker {
    fn from_object(cpu: &mut Cpu, object: u32) -> Option<Self> {
        if let Some(name) = read_name(cpu, object) {
            let data = persisted_file(&name)?;
            return Some(Self {
                class: CLASS_FILE_MONIKER,
                maximum: file_size_max(&name),
                name,
                data,
            });
        }
        let (at, size) = storage(cpu, object, MONIKER_METHODS[0])?;
        let class = read_32(cpu, at + CLASS);
        let name_len = read_32(cpu, at + NAME_LEN);
        let data_len = read_32(cpu, at + DATA_LEN);
        if CONTENTS.checked_add(name_len)?.checked_add(data_len)? > size {
            return None;
        }
        let name = peek(cpu, at + CONTENTS, name_len as usize)?;
        let data = peek(cpu, at + CONTENTS + name_len, data_len as usize)?;
        Some(Self {
            class,
            maximum: read_32(cpu, at + MAX_SIZE),
            name,
            data,
        })
    }

    fn emit(&self, cpu: &mut Cpu, out: u32) -> u32 {
        let mut state = vec![
            self.class,
            self.name.len() as u32,
            self.data.len() as u32,
            self.maximum,
        ];
        let packed: Vec<_> = self.name.iter().chain(&self.data).copied().collect();
        for chunk in packed.chunks(4) {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            state.push(u32::from_le_bytes(word));
        }
        return_object(cpu, out, MONIKER_METHODS, &state)
    }

    fn append_parts(&self, parts: &mut Vec<u8>) -> Option<(u32, u32)> {
        if self.class != CLASS_COMPOSITE_MONIKER {
            parts.extend(ole_guid(self.class));
            parts.extend_from_slice(&self.data);
            return Some((1, self.maximum));
        }
        let (count, data) = self.data.split_first_chunk::<4>()?;
        parts.extend_from_slice(data);
        let count = u32::from_le_bytes(*count);
        let overhead = count.checked_mul(16)?.checked_add(1)?;
        Some((count, self.maximum.checked_sub(overhead)?))
    }
}

fn initialized_output(cpu: &mut Cpu, out: u32) -> Result<(), u32> {
    if !task_initialized_com(cpu) {
        return Err(CO_E_NOTINITIALIZED);
    }
    write_output(cpu, out, &[0; 4])
        .then_some(())
        .ok_or(E_INVALIDARG)
}

pub(in crate::win16) fn create_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[delimiter, item, out] = args else {
        unreachable!()
    };
    if let Err(error) = initialized_output(cpu, out) {
        return Some(error);
    }
    let delimiter = if delimiter == 0 {
        None
    } else {
        match path_bytes(cpu, delimiter) {
            Some(bytes) => Some(bytes),
            None => return Some(E_INVALIDARG),
        }
    };
    let Some(item) = path_bytes(cpu, item) else {
        return Some(E_INVALIDARG);
    };
    let mut name = Vec::new();
    let mut data = Vec::new();
    for piece in [delimiter.as_deref(), Some(item.as_slice())] {
        let count = piece.map_or(0, |bytes| bytes.len() as u32 + 1);
        data.extend(count.to_le_bytes());
        if let Some(bytes) = piece {
            name.extend_from_slice(bytes);
            data.extend_from_slice(bytes);
            data.push(0);
        }
    }
    Some(
        Moniker {
            class: CLASS_ITEM_MONIKER,
            maximum: 34 + 4 * name.len() as u32,
            name,
            data,
        }
        .emit(cpu, out),
    )
}

pub(in crate::win16) fn compose(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[left, right, out] = args else {
        unreachable!()
    };
    if let Err(error) = initialized_output(cpu, out) {
        return Some(error);
    }
    if left == 0 || right == 0 {
        let moniker = left | right;
        if moniker == 0 {
            return Some(S_OK);
        }
        if Moniker::from_object(cpu, moniker).is_none() {
            return Some(E_NOTIMPL);
        }
        if !write_output(cpu, out, &moniker.to_le_bytes()) {
            return Some(E_INVALIDARG);
        }
        add_ref(cpu, &[moniker]);
        return Some(S_OK);
    }
    let Some(left) = Moniker::from_object(cpu, left) else {
        return Some(E_NOTIMPL);
    };
    let Some(right) = Moniker::from_object(cpu, right) else {
        return Some(E_NOTIMPL);
    };
    let mut data = vec![0; 4];
    let (Some((a, a_size)), Some((b, b_size))) =
        (left.append_parts(&mut data), right.append_parts(&mut data))
    else {
        return Some(E_INVALIDARG);
    };
    let Some(count) = a.checked_add(b) else {
        return Some(E_INVALIDARG);
    };
    data[..4].copy_from_slice(&count.to_le_bytes());
    let mut name = left.name;
    name.extend(right.name);
    Some(
        Moniker {
            class: CLASS_COMPOSITE_MONIKER,
            maximum: a_size + b_size + 1 + 16 * count,
            name,
            data,
        }
        .emit(cpu, out),
    )
}

fn query(cpu: &mut Cpu, args: &[u32], methods: &[&str], supported: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) || storage(cpu, this, methods[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    let Some(iid) = output_address(cpu, iid, 16) else {
        return Some(E_INVALIDARG);
    };
    let iid = read_guid(cpu, iid);
    if !supported.iter().any(|&value| iid == ole_guid(value)) {
        return Some(E_NOINTERFACE);
    }
    if !write_output(cpu, out, &this.to_le_bytes()) {
        return Some(E_INVALIDARG);
    }
    add_ref(cpu, &[this]);
    Some(S_OK)
}

pub(in crate::win16) fn query_moniker(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query(cpu, args, MONIKER_METHODS, &[0, 0xF, 0x109, 0x10C])
}

pub(in crate::win16) fn class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(m) = Moniker::from_object(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    Some(if write_output(cpu, args[1], &ole_guid(m.class)) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn save(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(m) = Moniker::from_object(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    super::persist_stream::write_bytes(cpu, args[1], &m.data)
}

pub(in crate::win16) fn size_max(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(m) = Moniker::from_object(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    Some(
        if write_output(cpu, args[1], &u64::from(m.maximum).to_le_bytes()) {
            S_OK
        } else {
            E_INVALIDARG
        },
    )
}

pub(in crate::win16) fn display_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, bind, _, out] = args else {
        unreachable!()
    };
    if !write_output(cpu, out, &[0; 4]) || bind == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(mut m) = Moniker::from_object(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    m.name.push(0);
    task_block(cpu, out, &m.name)
}

pub(in crate::win16) fn system_kind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(m) = Moniker::from_object(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let kind = if m.class == CLASS_ITEM_MONIKER {
        ITEM_KIND
    } else {
        COMPOSITE_KIND
    };
    Some(if write_output(cpu, args[1], &kind.to_le_bytes()) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

pub(in crate::win16) fn create_bind_ctx(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[reserved, out] = args else {
        unreachable!()
    };
    if let Err(error) = initialized_output(cpu, out) {
        return Some(error);
    }
    if reserved != 0 {
        return Some(E_INVALIDARG);
    }
    Some(return_object(cpu, out, BIND_METHODS, &[]))
}

pub(in crate::win16) fn query_bind_ctx(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query(cpu, args, BIND_METHODS, &[0, IID_IBINDCTX])
}

pub(in crate::win16) fn get_running_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if storage(cpu, args[0], BIND_METHODS[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    super::rot::get_table(cpu, &[0, args[1]])
}
