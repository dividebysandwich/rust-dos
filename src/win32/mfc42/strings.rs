//! CString slices, a search for any of several characters, and Format
//! with its text in a string resource. See
//! fixtures/probe-mfc42-exceptions for the Windows 98 SE observations.

use super::{Cpu, assign, empty, get, msvcrt, put, resource, share, string_bytes, user32};

// The result is a new CString at `dest`, a hidden first argument. A
// slice that holds the whole string shares its buffer.
fn slice(cpu: &mut Cpu, dest: u32, first: u32, count: u32) -> Option<u32> {
    let src = cpu.ecx();
    let bytes = string_bytes(cpu, src)?;
    let nil = empty(cpu);
    put(cpu, dest, nil);
    if count as usize == bytes.len() {
        return share(cpu, dest, src);
    }
    let first = first as usize;
    assign(cpu, dest, &bytes[first..first + count as usize])
}

fn length(cpu: &mut Cpu) -> u32 {
    let data = get(cpu, cpu.ecx());
    get(cpu, data.wrapping_sub(8))
}

// A negative count is zero, and a longer one the whole string.
pub(super) fn right(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let len = length(cpu);
    let count = (args[1] as i32).max(0) as u32;
    let count = count.min(len);
    slice(cpu, args[0], len - count, count)
}

// A negative start or count is zero.
pub(super) fn mid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let len = length(cpu);
    let first = ((args[1] as i32).max(0) as u32).min(len);
    let count = ((args[2] as i32).max(0) as u32).min(len - first);
    slice(cpu, args[0], first, count)
}

// The index of the first of the characters, up to the text's first NUL.
pub(super) fn find_one_of(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data = get(cpu, cpu.ecx());
    let text = msvcrt::cstr(cpu, data)?;
    let set = msvcrt::cstr(cpu, args[0])?;
    let found = text.iter().position(|b| set.contains(b));
    Some(found.map_or(u32::MAX, |i| i as u32))
}

// Format(id, ...) takes this on the stack. An absent text formats as an
// empty one.
pub(super) fn format_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let module = resource(cpu, &[])?;
    let text = user32::resource::string_units(cpu, module, args[1])?.unwrap_or_default();
    let format = super::super::nls::ansi(cpu).encode(&text);
    super::format_bytes(cpu, args[0], &format)
}
