//! Win16 OLE storage media.

use crate::cpu::Cpu;
use crate::win16::{kernel, linear, write_32};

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
