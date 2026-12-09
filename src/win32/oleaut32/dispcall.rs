//! DispCallFunc(instance, offset, cc, vt_return, count, vts, args,
//! result): a call of a function of the program, or of a method of an
//! object by its place in the vtable, with arguments that VARIANTs hold,
//! its return value put in a VARIANT. ITypeInfo::Invoke makes such calls
//! too (invoke.rs); the Visual Basic runtimes call this to make them
//! themselves.
//!
//! Microsoft's page on DispCallFunc gives the arguments: the object, the
//! offset of the method in its vtable, a CALLCONV, the VARTYPE of the
//! return value (VT_EMPTY for none), and each argument's VARTYPE and
//! VARIANT. It says nothing of a call with no object, nor which
//! conventions and return types are taken. Here a NULL object makes the
//! offset the function's address, and the conventions and return types
//! are those `disp_call_func` names; neither is checked against a real
//! Windows yet. The arguments are pushed by the VARTYPEs given, as the
//! x86 calling conventions lay them out, after the object when there is
//! one: a VARIANT or a DECIMAL whole, an 8-byte value (VT_R8, VT_DATE,
//! VT_CY, VT_I8, VT_UI8) as two dwords, anything else, a pointer
//! (VT_BYREF) included, as the VARIANT's first dword of value. The
//! return value comes from where x86 code returns it: VT_R4, VT_R8 and
//! VT_DATE from the FPU's top, 8-byte integers and VT_CY from EDX:EAX,
//! the rest from EAX.

use crate::cpu::Cpu;
use crate::win32::com::{E_INVALIDARG, S_OK};
use crate::win32::task::{self, Next, Task};

const VT_EMPTY: u16 = 0;
const VT_R4: u16 = 4;
const VT_R8: u16 = 5;
const VT_CY: u16 = 6;
const VT_DATE: u16 = 7;
const VT_VARIANT: u16 = 12;
const VT_DECIMAL: u16 = 14;
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;
const VT_RECORD: u16 = 36;
const DISP_E_BADVARTYPE: u32 = super::variant::DISP_E_BADVARTYPE;
const VT_BYREF: u16 = 0x4000;
const CC_CDECL: u32 = 1;
const CC_STDCALL: u32 = 4;

/// The task's variables: its kind (`super::DISP_CALL`), the result's
/// VARIANT, the return type, the function, then the arguments.
const V_RESULT: usize = 1;
const V_RETURN: usize = 2;
const V_TARGET: usize = 3;
const V_ARGS: usize = 4;

/// The dwords an argument of the type `vt` takes on the stack, from the
/// VARIANT at `at`: a VARIANT or a DECIMAL whole, an 8-byte value both
/// halves, any other value or a pointer (VT_BYREF) its first dword.
fn push_arg(cpu: &mut Cpu, stack: &mut Vec<u32>, at: u32, vt: u16) {
    let read = |cpu: &mut Cpu, offset: u32| cpu.bus.guest_read_32(at + offset);
    match vt {
        VT_VARIANT | VT_DECIMAL => {
            for i in 0..4 {
                stack.push(read(cpu, 4 * i));
            }
        }
        VT_R8 | VT_DATE | VT_CY | VT_I8 | VT_UI8 => {
            stack.push(read(cpu, 8));
            stack.push(read(cpu, 12));
        }
        _ => stack.push(read(cpu, 8)),
    }
}

/// DispCallFunc: E_INVALIDARG for a convention other than CC_STDCALL and
/// CC_CDECL (both of which leave the stack to the call, as the task's
/// call does) or memory that can't be read, DISP_E_BADVARTYPE for a
/// return value that doesn't come back in registers.
pub fn disp_call_func(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[instance, offset, cc, vt_return, count, vts, argv, result] = args else {
        unreachable!()
    };
    let vt_return = vt_return as u16;
    if cc != CC_STDCALL && cc != CC_CDECL {
        return Some(E_INVALIDARG);
    }
    // A VARIANT, a DECIMAL or a record comes back through a pointer the
    // caller passes, which the arguments don't describe. Where Windows
    // puts that pointer waits for a probe (#3627).
    if matches!(vt_return, VT_VARIANT | VT_DECIMAL | VT_RECORD) {
        return Some(DISP_E_BADVARTYPE);
    }
    if count > 0
        && (!cpu.bus.guest_probe(vts, 2 * count as usize, false)
            || !cpu.bus.guest_probe(argv, 4 * count as usize, false))
    {
        return Some(E_INVALIDARG);
    }
    let target = if instance != 0 {
        if !cpu.bus.guest_probe(instance, 4, false) {
            return Some(E_INVALIDARG);
        }
        let vtable = cpu.bus.guest_read_32(instance);
        let slot = vtable.wrapping_add(offset);
        if !cpu.bus.guest_probe(slot, 4, false) {
            return Some(E_INVALIDARG);
        }
        cpu.bus.guest_read_32(slot)
    } else {
        offset
    };
    let mut vars = vec![0; V_ARGS];
    vars[0] = super::DISP_CALL;
    vars[V_RESULT] = result;
    vars[V_RETURN] = vt_return as u32;
    vars[V_TARGET] = target;
    if instance != 0 {
        vars.push(instance);
    }
    for i in 0..count {
        let vt = cpu.bus.guest_read_16(vts + 2 * i);
        let at = cpu.bus.guest_read_32(argv + 4 * i);
        if !cpu.bus.guest_probe(at, 16, false) {
            return Some(E_INVALIDARG);
        }
        push_arg(cpu, &mut vars, at, vt);
    }
    task::start(cpu, task::OLEAUT32_OBJECTS, vars, 0)
}

/// The task: the call, then its return value put in the result.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 0 {
        return Next::call(t.var(V_TARGET), &t.vars[V_ARGS..], 1);
    }
    let vt = t.var(V_RETURN) as u16;
    let mut bits: u64 = value as u64;
    match vt & !VT_BYREF {
        _ if vt & VT_BYREF != 0 => {}
        VT_R4 | VT_R8 | VT_DATE => {
            // A function that returned nothing on the FPU left it
            // empty: reading it gives the x87's NaN.
            let f = if cpu.fpu_is_empty(0) {
                f64::NAN
            } else {
                let f = cpu.fpu_get_f64(0);
                cpu.fpu_drop();
                f
            };
            bits = if vt == VT_R4 {
                (f as f32).to_bits() as u64
            } else {
                f.to_bits()
            };
        }
        VT_CY | VT_I8 | VT_UI8 => bits |= (cpu.edx() as u64) << 32,
        VT_EMPTY => bits = 0,
        _ => {}
    }
    let result = t.var(V_RESULT);
    if result != 0 && cpu.bus.guest_probe(result, 16, true) {
        cpu.bus.guest_fill(result, 16, 0);
        cpu.bus.guest_write_16(result, vt);
        cpu.bus.guest_write_bytes(result + 8, &bits.to_le_bytes());
    }
    Next::Done(S_OK)
}
