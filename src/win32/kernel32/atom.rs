//! The global atom table: GlobalAddAtomA, GlobalFindAtomA,
//! GlobalDeleteAtom and GlobalGetAtomNameA; and each process's local
//! one, which AddAtomA, FindAtomA, DeleteAtom and GetAtomNameA use in the
//! same way (QuickTime 2.1's QTOLE32.DLL adds a local atom as it starts).
//! A string atom is a number from C000h up that stands for a name,
//! compared without case, and lasts until it is deleted as many times as
//! it was added. An integer atom, below C000h, is its own value:
//! MAKEINTATOM(n), or the name "#n". Delphi's VCL adds atoms for its
//! window properties when a program starts. USER32's atoms of window
//! messages, clipboard formats and classes are a table of their own, as
//! on Windows 9x.

use super::{ERROR_INVALID_PARAMETER, set_error, string_at};
use crate::cpu::Cpu;

const ERROR_FILE_NOT_FOUND: u32 = 2;
/// The first string atom.
const FIRST: u16 = 0xC000;
/// The longest name an atom may have.
const LONGEST: usize = 255;

/// A string atom: its name and how many times it was added.
#[derive(Clone, Debug, Default)]
pub struct Atom {
    name: String,
    count: u32,
}

/// The string atoms, by their atoms less C000h; None once deleted.
#[derive(Clone, Debug, Default)]
pub struct Table {
    slots: Vec<Option<Atom>>,
}

crate::state_fields!(Atom { name, count });
crate::state_fields!(Table { slots });

impl Table {
    fn find(&self, name: &str) -> Option<usize> {
        self.slots.iter().position(|s| {
            s.as_ref()
                .is_some_and(|a| a.name.eq_ignore_ascii_case(name))
        })
    }
}

/// The save-state version from which a process keeps its local atoms
/// (`Process::atoms`).
pub const LOCAL_SAVED: u16 = 133;

/// Which table a function uses: the global one, or the running
/// process's local one.
#[derive(Clone, Copy)]
enum Scope {
    Global,
    Local,
}

fn table(cpu: &mut Cpu, scope: Scope) -> &mut Table {
    match scope {
        Scope::Global => &mut cpu.bus.win32.atoms,
        Scope::Local => &mut crate::win32::process(cpu).atoms,
    }
}

/// What an atom function's name argument is: an integer atom, or a name.
enum Name {
    Integer(u16),
    Text(String),
}

/// The name argument at `at`: MAKEINTATOM when its high word is 0, an
/// integer atom when the name is "#" and decimal digits. None, with the
/// error set, for 0, a number from C000h up, an empty or too long name,
/// or a name that isn't there.
fn name(cpu: &mut Cpu, at: u32) -> Option<Name> {
    let integer = |n: u32| (n != 0 && n < FIRST as u32).then_some(Name::Integer(n as u16));
    let found = if at >> 16 == 0 {
        integer(at)
    } else {
        let text = string_at(cpu, at).unwrap_or_default();
        match text.strip_prefix('#') {
            Some(digits) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => {
                digits.parse().ok().and_then(integer)
            }
            _ if text.is_empty() || crate::dosstr::to_bytes(&text).len() > LONGEST => None,
            _ => Some(Name::Text(text)),
        }
    };
    if found.is_none() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
    }
    found
}

/// The atom of the string atom `name`, added if it isn't there and
/// counted once more if it is (Program Manager's DDE replies): 0 when
/// there is no room.
pub fn add(cpu: &mut Cpu, name: &str) -> u16 {
    add_in(cpu, Scope::Global, name)
}

fn add_in(cpu: &mut Cpu, scope: Scope, name: &str) -> u16 {
    let t = table(cpu, scope);
    let slot = match t.find(name) {
        Some(i) => i,
        None => match t.slots.iter().position(Option::is_none) {
            Some(free) => free,
            None if t.slots.len() < 0x1_0000 - FIRST as usize => {
                t.slots.push(None);
                t.slots.len() - 1
            }
            None => return 0,
        },
    };
    let entry = t.slots[slot].get_or_insert(Atom {
        name: name.to_string(),
        count: 0,
    });
    entry.count += 1;
    FIRST + slot as u16
}

/// The name of the atom `atom`, "#" and the number for an integer atom;
/// None when there is no such atom.
pub fn name_of(cpu: &mut Cpu, atom: u16) -> Option<String> {
    name_in(cpu, Scope::Global, atom)
}

fn name_in(cpu: &mut Cpu, scope: Scope, atom: u16) -> Option<String> {
    if atom == 0 {
        None
    } else if atom < FIRST {
        Some(format!("#{}", atom))
    } else {
        let slots = &table(cpu, scope).slots;
        slots
            .get((atom - FIRST) as usize)
            .and_then(|s| s.as_ref().map(|a| a.name.clone()))
    }
}

/// GlobalAddAtomA(name): the atom of `name`, added if it isn't there and
/// counted once more if it is; 0 when the name isn't one.
pub(super) fn global_add_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    add_atom_in(cpu, Scope::Global, args[0])
}

/// AddAtomA(name): GlobalAddAtomA in the process's local table.
pub(super) fn add_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    add_atom_in(cpu, Scope::Local, args[0])
}

fn add_atom_in(cpu: &mut Cpu, scope: Scope, at: u32) -> Option<u32> {
    let atom = match name(cpu, at) {
        None => 0,
        Some(Name::Integer(n)) => n,
        Some(Name::Text(text)) => {
            let atom = add_in(cpu, scope, &text);
            if atom == 0 {
                set_error(cpu, super::ERROR_NOT_ENOUGH_MEMORY);
            }
            atom
        }
    };
    Some(atom as u32)
}

/// GlobalFindAtomA(name): the atom of `name`, or 0 with
/// ERROR_FILE_NOT_FOUND when there is none.
pub(super) fn global_find_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_atom_in(cpu, Scope::Global, args[0])
}

/// FindAtomA(name): GlobalFindAtomA in the process's local table.
pub(super) fn find_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_atom_in(cpu, Scope::Local, args[0])
}

fn find_atom_in(cpu: &mut Cpu, scope: Scope, at: u32) -> Option<u32> {
    let atom = match name(cpu, at) {
        None => 0,
        Some(Name::Integer(n)) => n,
        Some(Name::Text(text)) => match table(cpu, scope).find(&text) {
            Some(i) => FIRST + i as u16,
            None => {
                set_error(cpu, ERROR_FILE_NOT_FOUND);
                0
            }
        },
    };
    Some(atom as u32)
}

/// GlobalDeleteAtom(atom): counts a string atom once less, and takes it
/// out at 0. 0 when it did, or for an integer atom; the atom when there
/// is no such atom.
pub(super) fn global_delete_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    delete_atom_in(cpu, Scope::Global, args[0])
}

/// GlobalDeleteAtom of `atom`, for the system's own atoms (OLE 1's DDE).
pub fn delete(cpu: &mut Cpu, atom: u16) {
    delete_atom_in(cpu, Scope::Global, atom as u32);
}

/// DeleteAtom(atom): GlobalDeleteAtom in the process's local table.
pub(super) fn delete_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    delete_atom_in(cpu, Scope::Local, args[0])
}

fn delete_atom_in(cpu: &mut Cpu, scope: Scope, atom: u32) -> Option<u32> {
    let atom = atom & 0xFFFF;
    if atom < FIRST as u32 {
        return Some(0);
    }
    let slot = table(cpu, scope).slots.get_mut((atom - FIRST as u32) as usize);
    match slot {
        Some(entry @ Some(_)) => {
            let atom = entry.as_mut().unwrap();
            atom.count -= 1;
            if atom.count == 0 {
                *entry = None;
            }
            Some(0)
        }
        _ => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            Some(atom)
        }
    }
}

/// GlobalGetAtomNameA(atom, buffer, size): the atom's name, "#" and the
/// number for an integer atom, cut to `size` - 1 characters and ended
/// with a NUL; its length, or 0 when there is no such atom or no room.
pub(super) fn global_get_atom_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_atom_name_in(cpu, Scope::Global, args)
}

/// GetAtomNameA(atom, buffer, size): GlobalGetAtomNameA in the process's
/// local table.
pub(super) fn get_atom_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_atom_name_in(cpu, Scope::Local, args)
}

fn get_atom_name_in(cpu: &mut Cpu, scope: Scope, args: &[u32]) -> Option<u32> {
    let (atom, buffer, size) = (args[0] as u16, args[1], args[2]);
    let Some(text) = name_in(cpu, scope, atom).filter(|_| size > 0) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    let mut bytes = crate::dosstr::to_bytes(&text);
    bytes.truncate(size as usize - 1);
    let len = bytes.len() as u32;
    bytes.push(0);
    cpu.bus.guest_write_bytes(buffer, &bytes);
    (!cpu.bus.guest_faulted()).then_some(len)
}
