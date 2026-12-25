//! INT 33h in protected mode: the mouse driver's functions that take or
//! give a pointer, which a program under Windows 98 SE can call with
//! selectors (fixtures/probe-dpmi-mouse). The setup of Metalizer (a
//! Borland Pascal program under RTM.EXE) sets its event handler so.
//!
//! The driver runs in real mode and calls an event handler there, so it
//! gets the address of a real-mode callback in the client's handler's
//! place: one of the host's callback slots (`Callback`) with `HANDLER` for
//! its call structure. `event` runs the client's handler for it. What the
//! driver reads and writes goes through the transfer buffer, as for the
//! video BIOS (video.rs). Other functions go to the driver as they are.

use super::dos::{copy, pointer};
use super::int31::{offset, set_offset};
use super::{
    CALLBACKS, Callback, Context, EAX, EDX, ESP, F_EVENT, F_MOUSE, Frame, HOST_CODE3, RESULT_FLAGS,
    RET_EVENT, ROM_SEG, call_real, client, enter_rm, nested_stack, push_entry, real_mode_handler,
    reflect, resume, take_frame,
};
use crate::bus::Bus;
use crate::cpu::{Cpu, CpuFlags, Seg};
use crate::interrupts::int33::STATE_BYTES;

/// `Callback::struct_off` of an event handler's slot, whose `struct_sel` is
/// 0: the handler gets the registers themselves, and no call structure.
const HANDLER: u32 = u32::MAX;

/// The bytes of a graphics cursor's two masks (AX=0009h).
const SHAPE_BYTES: u32 = 64;

/// What the driver reads from ES:DX and writes there.
fn buffer(function: u16) -> Option<(u32, u32)> {
    match function {
        0x0009 => Some((SHAPE_BYTES, 0)),
        0x0016 => Some((0, STATE_BYTES)),
        0x0017 => Some((STATE_BYTES, 0)),
        _ => None,
    }
}

/// Whether the function takes an event handler in ES:DX.
fn takes_handler(function: u16) -> bool {
    matches!(function, 0x000C | 0x0014)
}

/// INT 33h from the running client, in its context `ctx`.
pub(super) fn int33(cpu: &mut Cpu, ctx: Context) {
    let function = ctx.reg16(EAX);
    let c = client(cpu);
    let (bits32, seg) = (c.bits32, c.rm_stack);
    let mut rm = ctx;
    rm.seg = [seg, 0, seg, seg, 0, 0];
    let frame = Frame {
        kind: F_MOUSE,
        ctx,
        vector: 0x33,
        ..Frame::default()
    };
    if let Some((reads, _)) = buffer(function) {
        let Some(from) = pointer(cpu, &ctx, Seg::ES, EDX, bits32) else {
            return reflect(cpu, 0x33, ctx);
        };
        copy(cpu, from, (seg as u32) << 4, reads);
        rm.gpr[EDX] = 0;
    } else if takes_handler(function) {
        let handler = (ctx.sel(Seg::ES), offset(&ctx, EDX, bits32));
        let address = if handler.0 & !3 == 0 {
            None
        } else {
            set_handler(cpu, handler)
        };
        rm.set_sel(Seg::ES, address.map_or(0, |_| ROM_SEG));
        rm.gpr[EDX] = address.unwrap_or(0) as u32;
    } else {
        return reflect(cpu, 0x33, ctx);
    }
    call_real(cpu, frame, real_mode_handler(cpu, 0x33), rm);
}

/// The handler of the running client whose slot is at `address` in real
/// mode.
fn handler_at(cpu: &mut Cpu, (seg, off): (u16, u16)) -> Option<Callback> {
    let id = client(cpu).id;
    let slots = cpu.bus.dpmi.callbacks.iter().enumerate();
    slots
        .filter(|&(i, _)| (seg, off) == (ROM_SEG, address(i)))
        .find_map(|(_, cb)| cb.filter(|cb| cb.client == id && is_handler(cb)))
}

/// Whether `cb` is an event handler's slot.
pub(super) fn is_handler(cb: &Callback) -> bool {
    cb.struct_sel == 0 && cb.struct_off == HANDLER
}

/// The slots that the event handlers of one client can take.
const HANDLER_SLOTS: usize = 8;

/// The slot of the running client's `handler`, as its offset in the ROM.
/// Each handler has its own, so that the driver's state (AX=0016h) gives
/// back the one it was saved with. A client that sets more than
/// `HANDLER_SLOTS` loses its first ones, but never the driver's present
/// one. None with no slot free: the driver then gets no handler.
fn set_handler(cpu: &mut Cpu, (proc_sel, proc_off): (u16, u32)) -> Option<u16> {
    let id = client(cpu).id;
    let m = &cpu.bus.mouse;
    let now = (m.callback_cs, m.callback_ip);
    let callbacks = &mut cpu.bus.dpmi.callbacks;
    let ours = |cb: &Option<Callback>| cb.is_some_and(|cb| cb.client == id && is_handler(&cb));
    let same = |cb: &Option<Callback>| {
        ours(cb) && cb.is_some_and(|cb| (cb.proc_sel, cb.proc_off) == (proc_sel, proc_off))
    };
    if let Some(i) = callbacks.iter().position(same) {
        return Some(address(i));
    }
    let free = callbacks.iter().position(Option::is_none);
    let held = callbacks.iter().filter(|cb| ours(cb)).count();
    let i = free.filter(|_| held < HANDLER_SLOTS).or_else(|| {
        let mut slots = callbacks.iter().enumerate();
        slots
            .find(|&(i, cb)| ours(cb) && now != (ROM_SEG, address(i)))
            .map(|(i, _)| i)
    })?;
    callbacks[i] = Some(Callback {
        client: id,
        proc_sel,
        proc_off,
        struct_sel: 0,
        struct_off: HANDLER,
    });
    Some(address(i))
}

/// The client `id` ends, and its callback slots with it: a driver that
/// still has its event handler loses it, as the slot's address would lead
/// nowhere.
pub(super) fn forget_handler(bus: &mut Bus, id: u32) {
    let slots = bus.dpmi.callbacks.iter().enumerate();
    let ours = |cb: Callback| cb.client == id && is_handler(&cb);
    let mut held = slots
        .filter(|(_, cb)| cb.is_some_and(ours))
        .map(|(i, _)| address(i));
    let m = &mut bus.mouse;
    if m.callback_cs == ROM_SEG && held.any(|offset| offset == m.callback_ip) {
        (m.callback_mask, m.callback_cs, m.callback_ip) = (0, 0, 0);
    }
}

/// The offset in the ROM of callback slot `i`.
fn address(i: usize) -> u16 {
    CALLBACKS + 4 * i as u16
}

/// The driver returned from the call of `frame` with the registers `rm`:
/// what it wrote copied to the client, and the handler it had before given
/// as the client set it.
pub(super) fn returned(cpu: &mut Cpu, frame: Frame, rm: &Context) {
    let caller = frame.ctx;
    let function = caller.reg16(EAX);
    let c = client(cpu);
    let (bits32, tlb) = (c.bits32, (c.rm_stack as u32) << 4);
    let mut ctx = caller;
    ctx.gpr = rm.gpr;
    ctx.gpr[ESP] = caller.gpr[ESP];
    ctx.eflags = (caller.eflags & !RESULT_FLAGS) | (rm.eflags & RESULT_FLAGS);
    ctx.gpr[EDX] = caller.gpr[EDX];
    if let Some((_, writes)) = buffer(function) {
        if let Some(to) = pointer(cpu, &caller, Seg::ES, EDX, bits32) {
            copy(cpu, tlb, to, writes);
        }
    } else if function == 0x0014 {
        // The client's own old handler as it set it. Another program's is
        // a real-mode one, which the client can't call: its offset, and
        // no selector.
        let old = handler_at(cpu, (rm.sel(Seg::ES), rm.reg16(EDX)));
        let real = (0, rm.reg16(EDX) as u32);
        let (sel, off) = old.map_or(real, |cb| (cb.proc_sel, cb.proc_off));
        ctx.set_sel(Seg::ES, sel);
        set_offset(&mut ctx, EDX, bits32, off);
    }
    resume(cpu, &ctx);
}

/// The driver called the event handler of the running client, `cb`, from
/// real mode: run it with the driver's registers, on the stack that a
/// callback's procedure gets, with the data segments that the client had
/// at the event, and with interrupts on, even for a client that turned
/// them off, as on Windows 98 SE. It returns with a far return to
/// `RET_EVENT`.
pub(super) fn event(cpu: &mut Cpu, cb: Callback) {
    let rm = Context::of(cpu);
    let c = client(cpu);
    let frame = Frame {
        kind: F_EVENT,
        client: c.id,
        ctx: rm,
        rm_sp: c.rm_sp,
        lpms: c.lpms_esp,
        ..Frame::default()
    };
    let nested = nested_stack(cpu);
    let c = client(cpu);
    if rm.sel(Seg::SS) == c.rm_stack {
        c.rm_sp = rm.gpr[ESP] & 0xFFFF;
    }
    cpu.bus.dpmi.frames.push(frame);
    let (ss, esp) = push_entry(cpu, nested, &[HOST_CODE3 as u32, RET_EVENT as u32]);
    let mut ctx = rm;
    ctx.gpr[ESP] = esp;
    let [es, ds, fs, gs] = client(cpu).segs;
    ctx.seg = [es, cb.proc_sel, ss, ds, fs, gs];
    ctx.eip = cb.proc_off;
    ctx.eflags = rm.eflags & !CpuFlags::TF.bits() | CpuFlags::IF.bits();
    resume(cpu, &ctx);
}

/// The client's event handler returned: real mode goes on after the
/// driver's far call.
pub(super) fn ret_event(cpu: &mut Cpu) {
    let Some(frame) = take_frame(cpu, &[F_EVENT]) else {
        return;
    };
    enter_rm(cpu, &frame.ctx);
    let ip = cpu.pop();
    let cs = cpu.pop();
    cpu.set_cs(cs);
    cpu.set_ip(ip);
}
