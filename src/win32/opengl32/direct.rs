//! The calls between glBegin and glEnd from translated code: glVertex,
//! glColor, glTexCoord, glNormal, glMultiTexCoordARB and glBegin, and glEnd
//! where its draw joins the draws that wait (`draw::Waiting`). A game
//! that draws in immediate mode, as those on Quake II's engine do, makes
//! hundreds of thousands of them a second, and each one only sets a value
//! of the current context, adds a vertex to it, or adds the vertices to
//! those that wait to be drawn.
//!
//! `call` does such a call without what a call of any other function
//! needs around its handler (`exec::win32_trap`, `stubs::call`): the
//! processor's state kept for a page fault, the walks of the page tables
//! for the arguments, the draws that wait looked at, and what may follow a
//! handler. It does so only where the call would find nothing for any of
//! that to do, and says so before it changes anything. Everything else goes
//! the usual way, with the same result.

use super::imm::{self, Spec};
use super::{Context, DLL, State, draw, exports, state};
use crate::cpu::{Cpu, Seg};
use crate::win32::{stubs, trace, trace3d};
use std::sync::LazyLock;

/// What a function of OPENGL32 does, where `call` can do it.
#[derive(Clone, Copy)]
enum Direct {
    Begin,
    Attribute(Spec),
    End,
}

impl Direct {
    #[inline(always)]
    fn words(&self) -> usize {
        match self {
            Direct::Begin => 1,
            Direct::Attribute(spec) => spec.words(),
            Direct::End => 0,
        }
    }
}

/// The functions `call` can do, by their places in the DLL.
static FUNCTIONS: LazyLock<Vec<Option<Direct>>> = LazyLock::new(|| {
    let direct = |name| match name {
        "glBegin" => Some(Direct::Begin),
        "glEnd" => Some(Direct::End),
        _ => imm::spec(name).map(Direct::Attribute),
    };
    exports::APIS.iter().map(|api| direct(api.name)).collect()
});

/// The id of OPENGL32's first function.
static FIRST: LazyLock<u32> = LazyLock::new(|| {
    let dll = stubs::DLLS.iter().position(|dll| std::ptr::eq(*dll, &DLL));
    stubs::id(dll.expect("OPENGL32 is a built-in DLL"), 0)
});

/// Whether `call` can do the built-in function `id`: the translated code
/// of its stub's trap calls it then.
pub fn does(id: u32) -> bool {
    let place = id.wrapping_sub(*FIRST) as usize;
    FUNCTIONS.get(place).is_some_and(Option::is_some)
}

/// What `call` has to know of the machine before it does a call. Nothing
/// in it can change but by a call that goes the usual way or by work
/// outside translated code, so it is found out once and kept until then
/// (`JitCtx::ready`, which the recompiler clears before both).
#[derive(Clone, Copy, Default)]
pub struct Ready {
    /// The physical page of the stubs the rest is known for, plus 1: 0
    /// while nothing is.
    page: u32,
    /// The place of the running thread's current context.
    context: usize,
    /// Whether the call log takes the calls, and a profile.
    traced: bool,
    profiled: bool,
    functions: &'static [Option<Direct>],
    first: u32,
}

/// The most argument words of a call here: glMultiTexCoord4dARB's.
const WORDS: usize = 9;

/// The `len` bytes at the linear address `lin`, where they are in one page
/// that the program has read already (the TLB has it) and in plain RAM.
#[inline(always)]
fn read(cpu: &Cpu, lin: u32, len: usize) -> Option<&[u8]> {
    if (lin & 0xFFF) as usize + len > 0x1000 {
        return None;
    }
    let at = cpu.translated(lin, true)? as usize;
    if !cpu.bus.is_plain_ram(at, len) {
        return None;
    }
    cpu.bus.ram().get(at..at + len)
}

/// Read the arguments after the return address in `stack`: `N` of them,
/// or as many as there are.
#[inline(always)]
fn arguments<const N: usize>(args: &mut [u32; WORDS], stack: &[[u8; 4]]) {
    if let Some(words) = stack.get(1..).and_then(|s| s.first_chunk::<N>()) {
        for (arg, word) in args.iter_mut().zip(words) {
            *arg = u32::from_le_bytes(*word);
        }
    } else {
        for (arg, word) in args.iter_mut().zip(stack.iter().skip(1)) {
            *arg = u32::from_le_bytes(*word);
        }
    }
}

/// Find out what `Ready` holds for the stubs in the physical page `page`:
/// nothing where a call has to go the usual way.
#[cold]
#[inline(never)]
fn find_ready(cpu: &Cpu, page: u32) -> Option<Ready> {
    let win32 = &cpu.bus.win32;
    // A list being compiled takes the calls; the 3D trace wants to see
    // them, and a proof what they read.
    if win32.opengl32.lists.compiling != 0 || trace3d::on(cpu) || *cpu.bus.observe.on {
        return None;
    }
    let process = win32.processes.get(win32.running)?;
    // The stub is the running process's, as `win32::accepts` asks.
    if process.decrypted_fix.is_some() || !process.stub_pages.contains(&page) {
        return None;
    }
    let tid = process.current_thread().map_or(0, |t| t.id);
    Some(Ready {
        page: page + 1,
        context: context(&win32.opengl32, tid)?,
        traced: trace::on(cpu),
        profiled: cpu.bus.profile.is_some(),
        functions: &FUNCTIONS,
        first: *FIRST,
    })
}

/// Do the call of the built-in function `id` whose trap is at `eip` and at
/// the physical address `phys`, in 32-bit code at privilege level 3 with
/// the return address at ESP, if it is one that can be done here: then EIP
/// is on the stub's RET and nothing the execution loop looks at has
/// changed. False, with nothing changed but `ready`, where it has to go
/// the usual way.
///
/// This runs hundreds of thousands of times a second, so it is short and
/// touches little memory; what is rare is out of line.
#[inline(always)]
pub fn call(cpu: &mut Cpu, ready: &mut Ready, id: u32, phys: u32, eip: u32) -> bool {
    if ready.page != (phys >> 12) + 1 {
        match find_ready(cpu, phys >> 12) {
            Some(found) => *ready = found,
            None => return false,
        }
    }
    let place = id.wrapping_sub(ready.first) as usize;
    let Some(Some(direct)) = ready.functions.get(place) else {
        return false;
    };
    if cpu.seg_cache(Seg::SS).base != 0 {
        return false;
    }
    // The arguments follow the return address, which is read with them.
    let words = direct.words();
    let Some(stack) = read(cpu, cpu.esp(), 4 * (words + 1)) else {
        return false;
    };
    let stack = stack.as_chunks::<4>().0;
    let caller = u32::from_le_bytes(stack[0]);
    if let Direct::End = direct {
        return end(cpu, ready, id, caller, eip);
    }
    let mut args = [0u32; WORDS];
    // Each count of its own: a loop over `words` of them is compiled to a
    // call of the C library's memcpy, for a few words.
    match words {
        1 => arguments::<1>(&mut args, stack),
        2 => arguments::<2>(&mut args, stack),
        3 => arguments::<3>(&mut args, stack),
        4 => arguments::<4>(&mut args, stack),
        5 => arguments::<5>(&mut args, stack),
        _ => arguments::<WORDS>(&mut args, stack),
    }
    let args = &args[..words];
    let given = match direct {
        Direct::Begin | Direct::End => None,
        Direct::Attribute(spec) => {
            let bytes = match spec.pointer() {
                Some(p) => match read(cpu, args[p], spec.bytes()) {
                    Some(bytes) if args[p] != 0 => Some(bytes),
                    _ => return false,
                },
                None => None,
            };
            // None for a texture unit there isn't, which is an error.
            match imm::given(spec, args, bytes) {
                Some(given) => Some(given),
                None => return false,
            }
        }
    };
    // An error between glBegin and glEnd, or for a kind there isn't.
    if given.is_none() {
        let begins = context_at(cpu, ready.context).is_some_and(|c| c.begin.is_none());
        if !begins || !draw::valid_kind(args[0]) {
            return false;
        }
    }
    // The log counts the call, or takes a line of it.
    if ready.traced {
        if !trace::count(cpu, caller, id) {
            return false;
        }
        cpu.bus.win32.call_counts.traced += 1;
    }
    if ready.profiled {
        count_profiled(cpu, id);
    }
    let Some(c) = context_at(cpu, ready.context) else {
        return false;
    };
    match given {
        Some(given) => imm::take(c, given),
        None => draw::start(c, args[0]),
    }
    done(cpu, eip);
    true
}

/// What the call at `eip` leaves in the machine.
#[inline(always)]
fn done(cpu: &mut Cpu, eip: u32) {
    cpu.bus.win32.calls = cpu.bus.win32.calls.wrapping_add(1);
    cpu.set_eax(0);
    cpu.set_eip(eip.wrapping_add(crate::win32::TRAP_LEN));
}

/// `call` for glEnd: only where the draw joins those that wait, which
/// touches no memory of the program's and draws nothing yet. With
/// `cycles=max`, whose built-in calls are timed (`Bus::service_time`), it
/// goes the usual way.
#[inline(never)]
fn end(cpu: &mut Cpu, ready: &Ready, id: u32, caller: u32, eip: u32) -> bool {
    if cpu.bus.service_time.is_some()
        || ready.traced && !trace::counts(cpu, caller, id)
        || !draw::end_may_join(cpu, ready.context)
        || !draw::end_joining(cpu, ready.context)
    {
        return false;
    }
    if ready.traced {
        trace::count(cpu, caller, id);
        cpu.bus.win32.call_counts.traced += 1;
    }
    if ready.profiled {
        count_profiled(cpu, id);
    }
    done(cpu, eip);
    true
}

#[cold]
#[inline(never)]
fn count_profiled(cpu: &mut Cpu, id: u32) {
    if let Some(p) = &mut cpu.bus.profile {
        p.win32[crate::win32::count_slot(id)] += 1;
    }
}

#[inline(always)]
fn context_at(cpu: &mut Cpu, index: usize) -> Option<&mut Context> {
    state(cpu).contexts.get_mut(index)?.as_mut()
}

/// The place of the context the thread `tid` has current (`current`).
fn context(s: &State, tid: u32) -> Option<usize> {
    let &(_, h, _) = s.current.iter().find(|c| c.0 == tid)?;
    let i = h.checked_sub(super::HGLRC_BASE)? as usize;
    s.contexts.get(i)?.as_ref()?;
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `call` leaves out what these say comes before a call: none of its
    /// functions may be one of theirs.
    #[test]
    fn nothing_comes_before_the_calls_done_here() {
        let mut count = 0;
        for (place, direct) in FUNCTIONS.iter().enumerate() {
            let Some(direct) = direct else { continue };
            let api = &exports::APIS[place];
            let id = *FIRST + place as u32;
            assert!(does(id), "{}", api.name);
            assert_eq!(direct.words(), api.args as usize, "{}", api.name);
            assert!(direct.words() <= WORDS, "{}", api.name);
            assert!(super::super::keeps_waiting(id), "{}", api.name);
            assert!(!stubs::comes_first(id), "{}", api.name);
            assert!(!stubs::reads_clock(id), "{}", api.name);
            count += 1;
        }
        assert!(count > 80, "{count}");
    }
}
