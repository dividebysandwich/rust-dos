//! The calls between glBegin and glEnd from translated code: glVertex,
//! glColor, glTexCoord, glNormal, glMultiTexCoordARB and glBegin. A game
//! that draws in immediate mode, as those on Quake II's engine do, makes
//! hundreds of thousands of them a second, and each one only sets a value
//! of the current context or adds a vertex to it.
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
use std::sync::OnceLock;

/// What a function of OPENGL32 does, where `call` can do it.
#[derive(Clone, Copy)]
enum Direct {
    Begin,
    Attribute(Spec),
}

impl Direct {
    fn words(&self) -> usize {
        match self {
            Direct::Begin => 1,
            Direct::Attribute(spec) => spec.words(),
        }
    }
}

/// The functions `call` can do, by their places in the DLL, and the id of
/// its first.
fn table() -> &'static (u32, Vec<Option<Direct>>) {
    static TABLE: OnceLock<(u32, Vec<Option<Direct>>)> = OnceLock::new();
    TABLE.get_or_init(|| {
        let dll = stubs::DLLS
            .iter()
            .position(|dll| std::ptr::eq(*dll, &DLL))
            .expect("OPENGL32 is a built-in DLL");
        let direct = |name| match name {
            "glBegin" => Some(Direct::Begin),
            _ => imm::spec(name).map(Direct::Attribute),
        };
        let functions = exports::APIS.iter().map(|api| direct(api.name));
        (stubs::id(dll, 0), functions.collect())
    })
}

/// The most argument words of a call here: glMultiTexCoord4dARB's.
const WORDS: usize = 9;

/// The `N` bytes at the linear address `lin`, where they are in one page
/// that the program has read already (the TLB has it) and in plain RAM.
#[inline(always)]
fn read<'a>(cpu: &'a Cpu, lin: u32, len: usize) -> Option<&'a [u8]> {
    if (lin & 0xFFF) as usize + len > 0x1000 {
        return None;
    }
    let at = cpu.translated(lin, true)? as usize;
    if !cpu.bus.is_plain_ram(at, len) {
        return None;
    }
    cpu.bus.ram().get(at..at + len)
}

/// Do the call of the built-in function `id` whose trap is at the physical
/// address `phys`, in 32-bit code at privilege level 3 with the return
/// address at ESP, if it is one that can be done here: then EIP is on the
/// stub's RET and nothing the execution loop looks at has changed. False,
/// with nothing changed, where it has to go the usual way.
pub fn call(cpu: &mut Cpu, id: u32, phys: usize) -> bool {
    let (first, functions) = table();
    let place = id.wrapping_sub(*first) as usize;
    let Some(&Some(direct)) = functions.get(place) else {
        return false;
    };
    // A list being compiled takes the call; the 3D trace wants to see it,
    // and a proof what it reads.
    if cpu.bus.win32.opengl32.lists.compiling != 0
        || trace3d::on(cpu)
        || *cpu.bus.observe.on
    {
        return false;
    }
    let win32 = &cpu.bus.win32;
    let Some(process) = win32.processes.get(win32.running) else {
        return false;
    };
    // The stub is the running process's, as `win32::accepts` asks.
    if process.decrypted_fix.is_some() || !process.stub_pages.contains(&((phys >> 12) as u32)) {
        return false;
    }
    let tid = process.current_thread().map_or(0, |t| t.id);
    let Some(index) = context(&win32.opengl32, tid) else {
        return false;
    };
    let words = direct.words();
    // The arguments follow the return address, which is read with them.
    let esp = cpu.esp();
    if cpu.seg_cache(Seg::SS).base != 0 {
        return false;
    }
    let mut args = [0u32; WORDS];
    let Some(stack) = read(cpu, esp, 4 * (words + 1)) else {
        return false;
    };
    let caller = u32::from_le_bytes(stack.as_chunks::<4>().0[0]);
    for (arg, word) in args.iter_mut().zip(&stack.as_chunks::<4>().0[1..]) {
        *arg = u32::from_le_bytes(*word);
    }
    let args = &args[..words];
    let given = match direct {
        Direct::Begin => None,
        Direct::Attribute(spec) => {
            let bytes = match spec.pointer() {
                Some(p) => match read(cpu, args[p], spec.bytes()) {
                    Some(bytes) if args[p] != 0 => Some(bytes),
                    _ => return false,
                },
                None => None,
            };
            // None for a texture unit there isn't, which is an error.
            match imm::given(&spec, args, bytes) {
                Some(given) => Some(given),
                None => return false,
            }
        }
    };
    // An error between glBegin and glEnd, or for a kind there isn't.
    let fails = |c: &Context| c.begin.is_some() || !draw::valid_kind(args[0]);
    if given.is_none() && context_at(cpu, index).is_none_or(|c| fails(c)) {
        return false;
    }
    // The log counts the call, or takes a line of it.
    if trace::on(cpu) {
        if !trace::count(cpu, caller, id) {
            return false;
        }
        cpu.bus.win32.call_counts.traced += 1;
    }
    let Some(c) = context_at(cpu, index) else {
        return false;
    };
    match given {
        Some(given) => imm::take(c, given),
        None => draw::start(c, args[0]),
    }
    cpu.bus.win32.calls = cpu.bus.win32.calls.wrapping_add(1);
    if let Some(p) = &mut cpu.bus.profile {
        p.win32[crate::win32::count_slot(id)] += 1;
    }
    cpu.set_eax(0);
    cpu.set_eip(cpu.eip().wrapping_add(crate::win32::TRAP_LEN));
    true
}

#[inline(always)]
fn context_at(cpu: &mut Cpu, index: usize) -> Option<&mut Context> {
    state(cpu).contexts.get_mut(index)?.as_mut()
}

/// The place of the context the thread `tid` has current (`current`).
#[inline(always)]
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
        let (first, functions) = table();
        let mut count = 0;
        for (place, direct) in functions.iter().enumerate() {
            let Some(direct) = direct else { continue };
            let api = &exports::APIS[place];
            let id = first + place as u32;
            assert_eq!(direct.words(), api.args as usize, "{}", api.name);
            assert!(direct.words() <= WORDS, "{}", api.name);
            assert!(super::super::keeps_waiting(id), "{}", api.name);
            assert!(!stubs::comes_first(id), "{}", api.name);
            assert!(!stubs::reads_clock(id), "{}", api.name);
            count += 1;
        }
        assert_eq!(functions.iter().flatten().count(), count);
        assert!(count > 80, "{count}");
    }
}
