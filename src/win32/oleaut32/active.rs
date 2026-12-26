//! RegisterActiveObject, RevokeActiveObject and GetActiveObject: a
//! class's active object, which OLE32's Running Object Table keeps
//! under an item moniker made of the class's CLSID (ole32/moniker.rs).

use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, Guid};
use crate::win32::ole32;

/// RegisterActiveObject(object, clsid, flags, out): `out` gets the
/// cookie that revokes it.
pub fn register_active_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, clsid, _flags, out] = args else {
        unreachable!()
    };
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    ole32::register_active(cpu, &clsid, object, out)
}

/// RevokeActiveObject(cookie, reserved).
pub fn revoke_active_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ole32::revoke_active(cpu, args[0])
}

/// GetActiveObject(clsid, reserved, out): the object, with a reference
/// more.
pub fn get_active_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[clsid, _, out] = args else {
        unreachable!()
    };
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    ole32::get_active(cpu, &clsid, out)
}
