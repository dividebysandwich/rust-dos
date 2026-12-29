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

use super::imm::{self, Kind, Spec, Type};
use super::{Context, DLL, State, draw, exports, state};
use crate::cpu::{Cpu, Seg};
use crate::win32::{stubs, trace, trace3d};
use std::sync::LazyLock;

/// What a function of OPENGL32 does, where `call` can do it.
#[derive(Clone, Copy)]
enum Direct {
    Begin,
    /// `attribute` compiled for the function by itself (`made`).
    Made(Made),
    Attribute(Spec),
    End,
}

type Made = fn(&mut Cpu, &Ready, u32, u32) -> bool;

/// The functions `call` can do, by their places in the DLL.
static FUNCTIONS: LazyLock<Vec<Option<Direct>>> = LazyLock::new(|| {
    let direct = |name| match name {
        "glBegin" => Some(Direct::Begin),
        "glEnd" => Some(Direct::End),
        _ => imm::spec(name).map(|spec| made(spec).map_or(Direct::Attribute(spec), Direct::Made)),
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

/// The `len` bytes at the linear address `lin`, where the TLB has them in
/// plain RAM (`Cpu::program_slice`). No call here takes pages away.
#[inline(always)]
fn read(cpu: &Cpu, lin: u32, len: usize) -> Option<&[u8]> {
    cpu.program_slice(lin, len)
}

/// Read the arguments in `stack`: `N` of them, or as many as there are.
#[inline(always)]
fn arguments<const N: usize>(args: &mut [u32; WORDS], stack: &[[u8; 4]]) {
    if let Some(words) = stack.first_chunk::<N>() {
        for (arg, word) in args.iter_mut().zip(words) {
            *arg = u32::from_le_bytes(*word);
        }
    } else {
        for (arg, word) in args.iter_mut().zip(stack) {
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
    match *direct {
        Direct::Made(made) => made(cpu, ready, id, eip),
        Direct::Attribute(spec) => attribute(cpu, ready, &spec, id, eip),
        Direct::Begin => begin(cpu, ready, id, eip),
        Direct::End => end(cpu, ready, id, eip),
    }
}

/// The return address of the call and the `words` argument words after
/// it, which are read together.
#[inline(always)]
fn stack(cpu: &Cpu, words: usize) -> Option<(u32, &[[u8; 4]])> {
    let stack = read(cpu, cpu.esp(), 4 * (words + 1))?;
    let (caller, args) = stack.as_chunks::<4>().0.split_first()?;
    Some((u32::from_le_bytes(*caller), args))
}

/// The log counts the call: false, with nothing changed, where it takes a
/// line of it instead.
#[inline(always)]
fn counted(cpu: &mut Cpu, ready: &Ready, caller: u32, id: u32) -> bool {
    if ready.traced {
        if !trace::count(cpu, caller, id) {
            return false;
        }
        cpu.bus.win32.call_counts.traced += 1;
    }
    if ready.profiled {
        count_profiled(cpu, id);
    }
    true
}

/// `call` for a function that sets an attribute or gives a vertex. It is
/// compiled for each function that games draw much with (`made`), where
/// nothing is left to find out about `spec`, and once for the others.
#[inline(always)]
fn attribute(cpu: &mut Cpu, ready: &Ready, spec: &Spec, id: u32, eip: u32) -> bool {
    let words = spec.words();
    let Some((caller, stack)) = stack(cpu, words) else {
        return false;
    };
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
    let bytes = match spec.pointer() {
        Some(p) => match read(cpu, args[p], spec.bytes()) {
            Some(bytes) if args[p] != 0 => Some(bytes),
            _ => return false,
        },
        None => None,
    };
    // None for a texture unit there isn't, which is an error.
    let Some(given) = imm::given(spec, args, bytes) else {
        return false;
    };
    if !counted(cpu, ready, caller, id) {
        return false;
    }
    let Some(c) = context_at(cpu, ready.context) else {
        return false;
    };
    imm::take(c, given);
    done(cpu, eip);
    true
}

/// `attribute` compiled for `spec` alone: for the functions that give
/// floats, and colours in bytes, which are those games draw much with.
fn made(spec: Spec) -> Option<Made> {
    macro_rules! made {
        ($(($kind:ident, $n:literal, $t:ident)),* $(,)?) => {
            [$(
                {
                    const VALUES: Spec = Spec::new(Kind::$kind, $n, Type::$t, false);
                    const ARRAY: Spec = Spec::new(Kind::$kind, $n, Type::$t, true);
                    let values: Made = |cpu, ready, id, eip| attribute(cpu, ready, &VALUES, id, eip);
                    let array: Made = |cpu, ready, id, eip| attribute(cpu, ready, &ARRAY, id, eip);
                    [(VALUES, values), (ARRAY, array)]
                }
            ),*]
        };
    }
    let all = made!(
        (Vertex, 2, F),
        (Vertex, 3, F),
        (Vertex, 4, F),
        (Color, 3, F),
        (Color, 4, F),
        (Color, 3, UB),
        (Color, 4, UB),
        (Normal, 3, F),
        (TexCoord, 2, F),
        (TexCoord, 4, F),
        (MultiTexCoord, 2, F),
        (MultiTexCoord, 4, F),
    );
    all.as_flattened().iter().find(|(of, _)| *of == spec).map(|&(_, made)| made)
}

/// `call` for glBegin.
#[inline(never)]
fn begin(cpu: &mut Cpu, ready: &Ready, id: u32, eip: u32) -> bool {
    let Some((caller, &[kind])) = stack(cpu, 1) else {
        return false;
    };
    let kind = u32::from_le_bytes(kind);
    // An error between glBegin and glEnd, or for a kind there isn't.
    let begins = context_at(cpu, ready.context).is_some_and(|c| c.begin.is_none());
    if !begins || !draw::valid_kind(kind) || !counted(cpu, ready, caller, id) {
        return false;
    }
    let Some(c) = context_at(cpu, ready.context) else {
        return false;
    };
    draw::start(c, kind);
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
fn end(cpu: &mut Cpu, ready: &Ready, id: u32, eip: u32) -> bool {
    let Some((caller, _)) = stack(cpu, 0) else {
        return false;
    };
    if cpu.bus.service_time.is_some()
        || ready.traced && !trace::counts(cpu, caller, id)
        || !draw::end_may_join(cpu, ready.context)
        || !draw::end_joining(cpu, ready.context)
    {
        return false;
    }
    counted(cpu, ready, caller, id);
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
            let words = match direct {
                Direct::Begin => 1,
                Direct::End => 0,
                _ => imm::spec(api.name).unwrap().words(),
            };
            assert_eq!(words, api.args as usize, "{}", api.name);
            assert!(words <= WORDS, "{}", api.name);
            assert!(super::super::keeps_waiting(id), "{}", api.name);
            assert!(!stubs::comes_first(id), "{}", api.name);
            assert!(!stubs::reads_clock(id), "{}", api.name);
            count += 1;
        }
        assert!(count > 80, "{count}");
    }
}
