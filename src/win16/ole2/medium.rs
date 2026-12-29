//! Win16 OLE storage media.

use crate::cpu::Cpu;
use crate::win16::{global, kernel, linear, poke, write_32};

const STGMEDIUM_SIZE: u32 = 12;
const TYMED_NULL: u32 = 0;

/// Windows 98 SE's Win16 entry clears the medium type. The native
/// probe observes the original handle and owner interface afterwards,
/// with no owner callback or free of the global block.
pub(super) fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let medium = args[0];
    if !kernel::bad_range(cpu, medium, STGMEDIUM_SIZE) {
        let at = linear(cpu, medium);
        write_32(cpu, at, TYMED_NULL);
    }
    Some(0)
}

/// Ordinary clipboard data stays in the Win16 global heap. GDI
/// handles are shared, but a Win16 METAFILEPICT has four words.
pub(super) fn duplicate_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, format, flags] = args else {
        unreachable!()
    };
    if matches!(format, 2 | 9 | 14) {
        return crate::win32::ole32::ole_duplicate_data(cpu, args);
    }
    let Some(mut data) = crate::win16::global_bytes(cpu, handle as u16) else {
        return Some(0);
    };
    if format == 3 && data.len() < 8 {
        return Some(0);
    }
    let flags = if flags == 0 { global::GMEM_MOVEABLE } else { flags as u16 };
    let owner = super::current(cpu);
    let copy = global::alloc(cpu, flags, data.len() as u32, owner, false);
    if copy == 0 {
        return Some(0);
    }
    if format == 3 {
        let handle = u16::from_le_bytes([data[6], data[7]]);
        let metafile = crate::win32::ole32::duplicate_gdi_object(cpu, handle.into());
        data[6..8].copy_from_slice(&(metafile as u16).to_le_bytes());
    }
    let at = linear(cpu, u32::from(global::handle_to_sel(copy)) << 16);
    if at == 0 || !poke(cpu, at, &data) {
        global::free(cpu, copy);
        return Some(0);
    }
    Some(u32::from(copy))
}
