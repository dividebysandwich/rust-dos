//! Win98 fibers. The current fiber uses the thread's ordinary stack
//! and callback list. Only suspended fibers live in the process map,
//! so a switch also works when a different thread resumes the fiber.
//! TLS, last error and the FPU stay with the thread. See the Win98 SE
//! measurements in fixtures/probe-win98-fibers.

use super::{module, set_error, thread_return_address};
use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::win32::{Process, call::Call, memory::PAGE, thread, with_process};

#[derive(Clone, Debug, Default)]
pub(crate) struct Suspended {
    stack: (u32, u32),
    created: bool,
    limit: u32,
    seh: u32,
    calls: Vec<Call>,
    ip: u32,
    sp: u32,
    saved: [u32; 4],
}

crate::state_fields!(Suspended {
    stack,
    created,
    limit,
    seh,
    calls,
    ip,
    sp,
    saved
});

// GetCurrentFiber reads FS:[10h]. GetFiberData then reads the first
// DWORD there. Internal continuation data never crosses that boundary.
fn parameter(p: &mut Process, bus: &mut Bus, value: u32) -> Option<u32> {
    let at = p.heap.alloc(&mut p.memory, bus, 4)?;
    p.memory.write_32(bus, at, value)?;
    Some(at)
}

fn result(cpu: &mut Cpu, id: Option<u32>) -> Option<u32> {
    if id.is_none() {
        set_error(cpu, 8); // ERROR_NOT_ENOUGH_MEMORY
    }
    Some(id.unwrap_or(0))
}

pub(super) fn convert(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = with_process(cpu, |p, bus| {
        let t = p.current?;
        let id = parameter(p, bus, args[0])?;
        let thread = &mut p.threads[t];
        p.memory.write_32(bus, thread.tib + 0x10, id)?;
        if let Some(old) = thread.fiber.replace(id) {
            p.heap.free(&p.memory, bus, old);
        }
        Some(id)
    });
    result(cpu, id)
}

pub(super) fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let end = thread_return_address();
    let handler = super::address_of(cpu, "FiberEndHandler");
    let id = with_process(cpu, |p, bus| {
        // With zero, the program's PE header selects the commit.
        // Win98 SE includes one more page if the reserve permits.
        let size = if args[0] == 0 {
            *p.fiber_commit
        } else {
            args[0]
        };
        let pages = size.max(1).checked_next_multiple_of(PAGE)?;
        let reserve = pages.max(p.stack_reserve);
        if reserve > 0x100_0000 {
            return None;
        }
        let id = parameter(p, bus, args[2])?;
        let Some((stack, limit)) = thread::reserve_stack(&mut p.memory, bus, reserve, pages + PAGE)
        else {
            p.heap.free(&p.memory, bus, id);
            return None;
        };
        // Win98 SE puts a terminal SEH frame 36 bytes below the top.
        // Leave the return address and parameter below that frame.
        let seh = stack.1 - 36;
        p.memory.write_32(bus, seh, u32::MAX)?;
        p.memory.write_32(bus, seh + 4, handler)?;
        if limit > stack.0 + thread::STACK_FLOOR {
            p.memory
                .set_protection(bus, limit, crate::win32::memory::PAGE_NOACCESS);
        }
        let sp = seh - 8;
        p.memory.write_32(bus, sp, end)?;
        p.memory.write_32(bus, sp + 4, args[2])?;
        p.fibers.insert(
            id,
            Suspended {
                stack,
                limit,
                created: true,
                seh,
                ip: args[1],
                sp,
                ..Suspended::default()
            },
        );
        Some(id)
    });
    result(cpu, id)
}

pub(super) fn switch(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Resume at the stub's RET 4, just as a Win32 callback would.
    let mut previous = Suspended {
        ip: cpu.eip(),
        sp: cpu.esp(),
        saved: [cpu.ebx(), cpu.esi(), cpu.edi(), cpu.ebp()],
        ..Suspended::default()
    };
    let next = with_process(cpu, |p, bus| {
        let t = p.current?;
        let thread = &mut p.threads[t];
        let current = thread.fiber.0?;
        let tib = thread.tib;
        previous.seh = p.memory.read_32(bus, tib)?;
        previous.limit = p.memory.read_32(bus, tib + 8)?;
        let mut next = p.fibers.remove(&args[0])?;
        previous.created = std::mem::replace(&mut *thread.fiber_stack, next.created);
        previous.stack = std::mem::replace(&mut thread.stack, next.stack);
        previous.calls = std::mem::replace(&mut thread.calls, std::mem::take(&mut next.calls));
        p.fibers.insert(current, previous);
        *thread.fiber = Some(args[0]);
        for (off, value) in [
            (0, next.seh),
            (4, next.stack.1),
            (8, next.limit),
            (16, args[0]),
        ] {
            p.memory.write_32(bus, tib + off, value)?;
        }
        Some(next)
    });
    let Some(next) = next else {
        return Some(0);
    };
    cpu.set_ebx(next.saved[0]);
    cpu.set_esi(next.saved[1]);
    cpu.set_edi(next.saved[2]);
    cpu.set_ebp(next.saved[3]);
    cpu.set_esp(next.sp);
    cpu.set_eip(next.ip);
    None
}

pub(super) fn delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = args[0];
    if crate::win32::process(cpu).current_thread()?.fiber.0 == Some(id) {
        module::exit_thread(cpu, 1);
        return None;
    }
    let freed = with_process(cpu, |p, bus| {
        let fiber = p.fibers.remove(&id)?;
        p.heap.free(&p.memory, bus, id);
        p.memory.release_region(bus, fiber.stack.0)
    });
    if freed.is_some() {
        cpu.tlb.flush();
    }
    Some(0)
}
