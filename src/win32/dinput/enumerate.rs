//! EnumDevices and EnumObjects, which call the program's callback for
//! each device or object: a task (task.rs) whose steps fill a
//! DIDEVICEINSTANCE or DIDEVICEOBJECTINSTANCE in its scratch space, the
//! A or the W form as the interface has it, and call the callback with
//! it, until the callback returns DIENUM_STOP or there are no more.

use super::device::dev;
use super::objects::{self, Obj};
use super::{
    DI_OK, DIERR_INVALIDPARAM, DIERR_NOTINITIALIZED, initialized, is_eight, result, state,
};
use crate::cpu::Cpu;
use crate::win32::task::{self, Next, Task};

/// The task's place in `task::TASKS`.
const TASK: u16 = task::DI_ENUM;

/// What the task enumerates, its first variable.
const K_DEVICES: u32 = 0;
const K_OBJECTS: u32 = 1;
/// DirectInput 8's EnumDevices, whose devices have DI8DEVTYPE_ types.
const K_DEVICES_8: u32 = 2;
/// Added to the kind: the structures are the W forms.
const K_WIDE: u32 = 0x100;

/// The task's variables: the kind, the callback and its reference, the
/// structure's size, the place reached; then the device (EnumObjects)
/// and the flags, or the list of devices (EnumDevices).
const V_CALLBACK: usize = 1;
const V_REF: usize = 2;
const V_SIZE: usize = 3;
const V_AT: usize = 4;
const V_DEVICE: usize = 5;
const V_FLAGS: usize = 6;
const V_LIST: usize = 5;

const DIENUM_STOP: u32 = 0;

/// EnumDevices's flags DirectX 5 to 7 know.
const DIEDFL_ATTACHEDONLY: u32 = 0x1;
const DIEDFL_FORCEFEEDBACK: u32 = 0x100;
const DIEDFL_INCLUDEALIASES: u32 = 0x1_0000;
const DIEDFL_INCLUDEPHANTOMS: u32 = 0x2_0000;
/// DirectInput 8's.
const DIEDFL_INCLUDEHIDDEN: u32 = 0x4_0000;

/// IDirectInput::EnumDevices(type, callback, ref, flags): the devices of
/// DIDEVTYPE_ `type`, or all for 0, that are there. DirectInput 8 takes
/// a class of devices (DI8DEVCLASS_) or a DI8DEVTYPE_ instead. None has
/// force feedback.
pub fn enum_devices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    devices(cpu, args, false)
}

/// The Unicode interface's EnumDevices, with DIDEVICEINSTANCEW.
pub fn enum_devices_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    devices(cpu, args, true)
}

fn devices(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let (this, ty, callback, reference, flags) = (args[0], args[1], args[2], args[3], args[4]);
    let r = (|| {
        let (id, version) = initialized(cpu, this)?;
        let eight = is_eight(cpu, id);
        let mut known = DIEDFL_ATTACHEDONLY
            | DIEDFL_FORCEFEEDBACK
            | DIEDFL_INCLUDEALIASES
            | DIEDFL_INCLUDEPHANTOMS;
        if eight {
            known |= DIEDFL_INCLUDEHIDDEN;
        }
        let bad_type = if eight {
            objects::in_class_8(0, ty).is_none()
        } else {
            ty > 4
        };
        if callback == 0 || bad_type || flags & !known != 0 {
            return Err(DIERR_INVALIDPARAM);
        }
        let what = if eight { K_DEVICES_8 } else { K_DEVICES };
        let mut vars = vec![what | kind_wide(wide), callback, reference, 0, 0];
        let dx = if version >= 0x500 { 0 } else { 1 };
        vars[V_SIZE] = sizes(&objects::INSTANCE_SIZES, wide)[dx];
        if flags & DIEDFL_FORCEFEEDBACK == 0 {
            vars.extend(objects::present(cpu, version).into_iter().filter(|&k| {
                let dev_type = objects::device_type(k, version);
                if eight {
                    objects::in_class_8(dev_type, ty) == Some(true)
                } else {
                    ty == 0 || dev_type & 0xFF == ty
                }
            }));
        }
        let size = vars[V_SIZE];
        Ok((vars, size))
    })();
    match r {
        Ok((vars, size)) => task::start(cpu, TASK, vars, size),
        Err(e) => result(Err(e)),
    }
}

/// IDirectInputDevice::EnumObjects(callback, ref, flags): the device's
/// objects of the DIDFT_ types in `flags`, or all.
pub fn enum_objects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    objects_of(cpu, args, false)
}

/// The Unicode interface's EnumObjects, with DIDEVICEOBJECTINSTANCEW.
pub fn enum_objects_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    objects_of(cpu, args, true)
}

fn objects_of(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let (this, callback, reference, flags) = (args[0], args[1], args[2], args[3]);
    let r = (|| {
        let id = super::object_of(cpu, this, super::DEVICE).ok_or(crate::win32::com::E_POINTER)?;
        if dev(cpu, id).kind == 0 {
            return Err(DIERR_NOTINITIALIZED);
        }
        if callback == 0 {
            return Err(DIERR_INVALIDPARAM);
        }
        let dx = if super::version_of(cpu, id) >= 0x500 {
            0
        } else {
            1
        };
        let size = sizes(&objects::OBJECT_SIZES, wide)[dx];
        let what = K_OBJECTS | kind_wide(wide);
        Ok((vec![what, callback, reference, size, 0, id, flags], size))
    })();
    match r {
        Ok((vars, size)) => task::start(cpu, TASK, vars, size),
        Err(e) => result(Err(e)),
    }
}

fn kind_wide(wide: bool) -> u32 {
    if wide { K_WIDE } else { 0 }
}

/// The sizes in `all` of the A forms, or of the W forms if `wide`:
/// DirectX 5's, then 3's.
fn sizes(all: &[(u32, bool)], wide: bool) -> Vec<u32> {
    all.iter()
        .filter(|&&(_, w)| w == wide)
        .map(|&(s, _)| s)
        .collect()
}

/// Whether EnumObjects's `flags` take `obj`: its type among them, and
/// none of the attributes they ask for, which no object here has.
fn wanted(flags: u32, obj: &Obj) -> bool {
    let types = flags & 0xFF;
    if types != 0 && obj.ty & types == 0 {
        return false;
    }
    flags & 0x1F00_0000 == 0
}

/// A step of the task: the callback said whether to go on (`value`).
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 && value == DIENUM_STOP {
        return Next::Done(DI_OK);
    }
    let (callback, reference, size, at) =
        (t.var(V_CALLBACK), t.var(V_REF), t.var(V_SIZE), t.var(V_AT));
    let (what, wide) = (t.var(0) & !K_WIDE, t.var(0) & K_WIDE != 0);
    let bytes = if what != K_OBJECTS {
        let Some(&kind) = t.vars.get(V_LIST + at as usize) else {
            return Next::Done(DI_OK);
        };
        t.set(V_AT, at + 1);
        // Any version before 8 gives the same DIDEVTYPE_ types.
        let version = if what == K_DEVICES_8 { 0x800 } else { 0x700 };
        let shape = objects::shape(cpu, kind, what == K_DEVICES_8);
        objects::instance(kind, shape, size, version, wide)
    } else {
        let (id, flags) = (t.var(V_DEVICE), t.var(V_FLAGS));
        let eight = is_eight(cpu, id);
        let Some(d) = state(cpu).object(id).and_then(|o| o.device.as_ref()) else {
            return Next::Done(DI_OK);
        };
        let objs = d.objects();
        let Some(k) = (at as usize..objs.len()).find(|&k| wanted(flags, &objs[k])) else {
            return Next::Done(DI_OK);
        };
        t.set(V_AT, k as u32 + 1);
        let ofs = d
            .format
            .as_ref()
            .and_then(|f| f.offsets.get(k).copied())
            .filter(|&o| o != objects::NONE)
            .unwrap_or(objs[k].ofs);
        objects::object_instance(d.kind, &objs[k], ofs, size, wide, eight)
    };
    cpu.bus.guest_write_bytes(t.scratch, &bytes);
    Next::call(callback, &[t.scratch, reference], 1)
}
