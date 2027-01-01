//! The names of Retained Mode's objects on Windows 98 SE (names-win98se.txt
//! in fixtures/probe-d3drm-objects).
//!
//! Every kind has SetName, GetName and GetClassName, through each of its
//! interfaces, and they do the same for all of them.

use super::{BAD_VALUE, Cpu, D3DRMERR_BADVALUE, builder, com, device, frame, light, scene};
use super::{viewport, visual};
use crate::win32::user32;

/// The block of the object that `this` is an interface of, and the name of
/// its class.
fn named(cpu: &mut Cpu, this: u32) -> Option<(u32, &'static [u8])> {
    if let Some((_, base)) = frame::object(cpu, this) {
        return Some((base, b"Frame\0"));
    }
    if let Some(found) = visual::class(cpu, this) {
        return Some(found);
    }
    if let Some(base) = light::object(cpu, this) {
        return Some((base, b"Light\0"));
    }
    if let Some(base) = device::base(cpu, this) {
        return Some((base, b"Device\0"));
    }
    viewport::block(cpu, this).map(|base| (base, &b"Viewport\0"[..]))
}

/// SetName(name): a copy of it, or no name with a null pointer.
pub(super) fn set(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((base, _)) = named(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    let name = match args[1] {
        0 => None,
        at => Some(user32::bytes_at(cpu, at)?),
    };
    scene::state(cpu, |s| {
        // The name that a file gave goes too.
        if let Some(builder) = s.builders.get_mut(&base) {
            builder.forget_name();
        }
        if let Some((_, name)) = s.loaded.get_mut(&base) {
            name.clear();
        }
        match name {
            Some(name) => s.names.insert(base, name),
            None => s.names.remove(&base),
        }
    });
    Some(0)
}

/// GetName(size, name): the size counts the 0 at the end. An object
/// without a name gives the size 0 and an empty string.
pub(super) fn get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((base, _)) = named(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if args[1] == 0 {
        return Some(com::E_INVALIDARG);
    }
    if !cpu.bus.guest_probe(args[1], 4, true) {
        return Some(BAD_VALUE);
    }
    // A file that was loaded after SetName gave another name, and SetName
    // takes that one away again.
    let from_file = builder::name(cpu, base);
    let own = scene::state(cpu, |s| {
        let loaded = s.loaded.get(&base).map(|(_, name)| name.clone());
        let from_file = [Some(from_file), loaded].into_iter().flatten();
        let mut from_file = from_file.filter(|name| !name.is_empty());
        from_file.next().or_else(|| s.names.get(&base).cloned())
    });
    if let Some(mut own) = own {
        own.push(0);
        return give(cpu, args[1], args[2], &own);
    }
    let room = cpu.bus.guest_read_32(args[1]);
    if args[2] != 0 && room != 0 {
        if !cpu.bus.guest_probe(args[2], 1, true) {
            return Some(BAD_VALUE);
        }
        cpu.bus.guest_write_8(args[2], 0);
    }
    cpu.bus.guest_write_32(args[1], 0);
    Some(0)
}

/// GetClassName(size, name): the size counts the 0 at the end.
pub(super) fn class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, class)) = named(cpu, args[0]) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if args[1] == 0 {
        return Some(com::E_INVALIDARG);
    }
    give(cpu, args[1], args[2], class)
}

/// Write a text with its 0 to `to`, and its length to `size`, which has the
/// room there. Too little room changes nothing.
fn give(cpu: &mut Cpu, size: u32, to: u32, text: &[u8]) -> Option<u32> {
    if !cpu.bus.guest_probe(size, 4, true) {
        return Some(BAD_VALUE);
    }
    if to != 0 {
        if (cpu.bus.guest_read_32(size) as usize) < text.len() {
            return Some(com::E_INVALIDARG);
        }
        if !cpu.bus.guest_probe(to, text.len(), true) {
            return Some(BAD_VALUE);
        }
        for (i, &byte) in text.iter().enumerate() {
            cpu.bus.guest_write_8(to + i as u32, byte);
        }
    }
    cpu.bus.guest_write_32(size, text.len() as u32);
    Some(0)
}

/// The object at `base` goes, and its name with it.
pub(super) fn forget(cpu: &mut Cpu, base: u32) {
    scene::state(cpu, |s| s.names.remove(&base));
}
