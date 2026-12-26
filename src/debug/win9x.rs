//! Windows 95 and 98 booted from a disk image, for the debugger
//! (`/api/win9x`): its Win32 processes and their modules, read from
//! KERNEL32's own structures in the guest's memory, with nothing running
//! in the guest to help.
//!
//! Windows 9x keeps one page directory for every process, so CR3 doesn't
//! say which process runs: the memory context switch rewrites the
//! entries of the private arena (below 2 GB) in place. KERNEL32 knows
//! which process is current, and that is what this reads. What it relies
//! on, all of it in the shared arena (2 GB to 3 GB) or above, which every
//! process maps:
//!
//! - KERNEL32's image, found by its export directory's name, at
//!   BFF70000 on both versions.
//! - The code of its export `GetCurrentProcessId`, which is
//!   `mov eax,[ppCurrentProcess]; push dword ptr [eax]; call Obfuscate`,
//!   and of the function it calls, which starts with
//!   `mov eax,[Obfuscator]`. That gives the double word that holds the
//!   current process database (PDB) and the value process ids are made
//!   with: an id is the PDB's address XOR the obfuscator.
//! - A double word in KERNEL32's image that points to the list of
//!   processes: a header whose first double word is the first node, each
//!   node `{next, prev, PDB}`. It is found as the list whose items are
//!   all PDBs and that holds the current process and the most of its
//!   parents (one that has ended is no longer in it).
//! - A double word in its image that points to the module table, an
//!   array of IMTE pointers indexed by a MODREF's or a PDB's MTE index.
//!   It is found as the one whose entries for the current process's
//!   modules are all IMTEs, KERNEL32's among them at KERNEL32's base.
//! - In a PDB: the type at 00h (a byte, 5 on Windows 95 and 6 on 98),
//!   the termination status at 10h (103h while it runs), the memory
//!   context at 1Ch, the EXE's MTE index at 2Ah, the count of threads at
//!   2Ch, the Win16 task's selector at 38h, the parent PDB at 48h and the
//!   first MODREF at 4Ch. Windows 95 and 98 agree on these, and differ
//!   further in.
//! - In a MODREF: the next at 00h and the MTE index at 10h. In an IMTE:
//!   the NT headers at 04h (for KERNEL32 its own, for the others a copy
//!   in the shared heap), the file name at 0Ch, the module name at 10h
//!   and the base at 24h. In a Win16 task database: the module name at
//!   F2h, 8 bytes.
//!
//! These were checked on Windows 98 SE and Windows 95 OSR2.5 booted in
//! rust-dos. The places of the double words differ between the two, and
//! are found anew on each.

use serde_json::{Value, json};

use super::pm::{self, Spot};
use crate::cpu::Cpu;

/// Where KERNEL32's image is looked for first, and the range searched
/// for it otherwise.
const KERNEL32_BASE: u32 = 0xBFF7_0000;
const SEARCH: std::ops::Range<u32> = 0xBF00_0000..0xC000_0000;

/// The termination status of a process that runs (STILL_ACTIVE).
const STILL_ACTIVE: u32 = 0x103;

/// Why a process's breakpoint wasn't set at a physical address.
const NOT_LINEAR: &str =
    "a process's breakpoint is at a linear address (lin: or SEL:OFF), not a physical one";

/// The most items a list walk follows: a list that runs past this is
/// taken as not a list.
const MAX_ITEMS: usize = 4096;

/// The places in KERNEL32 that the rest is read through. They hold
/// pointers, which are read anew each time: the module table moves as
/// it grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kernel {
    /// KERNEL32's base.
    pub base: u32,
    /// The double word holding the address of the double word that holds
    /// the current PDB.
    current: u32,
    /// The double word holding the obfuscator.
    obfuscator: u32,
    /// The double word holding the address of the process list's header.
    processes: u32,
    /// The double word holding the address of the module table.
    modules: u32,
    /// A PDB's type byte: 5 on Windows 95, 6 on 98.
    pub pdb_type: u8,
}

/// A module loaded in a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub path: String,
    pub base: u32,
    pub size: u32,
    /// The entry point's linear address, or 0 if it has none.
    pub entry: u32,
}

/// A Win32 process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pdb: u32,
    /// The id Windows gives it (GetCurrentProcessId).
    pub id: u32,
    /// The EXE's module name, and its file.
    pub name: String,
    pub path: String,
    /// The name of its Win16 task, when it has one.
    pub task: Option<String>,
    pub memory_context: u32,
    pub parent: u32,
    pub threads: u16,
    pub exit_code: Option<u32>,
    pub modules: Vec<Module>,
}

pub fn r8(cpu: &Cpu, lin: u32) -> Option<u8> {
    pm::peek(cpu, lin)
}

pub fn r16(cpu: &Cpu, lin: u32) -> Option<u16> {
    Some(r8(cpu, lin)? as u16 | (r8(cpu, lin.wrapping_add(1))? as u16) << 8)
}

pub fn r32(cpu: &Cpu, lin: u32) -> Option<u32> {
    Some(r16(cpu, lin)? as u32 | (r16(cpu, lin.wrapping_add(2))? as u32) << 16)
}

/// A string of at most `max` bytes ending in a zero.
fn cstr(cpu: &Cpu, lin: u32, max: u32) -> Option<String> {
    let mut s = String::new();
    for i in 0..max {
        match r8(cpu, lin.wrapping_add(i))? {
            0 => break,
            b => s.push(b as char),
        }
    }
    Some(s)
}

/// An address in the shared arena or above, where KERNEL32's structures
/// are.
fn shared(a: u32) -> bool {
    a >= 0x8000_0000 && a & 3 == 0
}

/// The NT headers of the image at `base`, if it has them.
fn nt_headers(cpu: &Cpu, base: u32) -> Option<u32> {
    if r16(cpu, base)? != 0x5A4D {
        return None;
    }
    let lfanew = r32(cpu, base.wrapping_add(0x3C))?;
    if lfanew > 0x1000 {
        return None;
    }
    let nt = base.wrapping_add(lfanew);
    (r32(cpu, nt)? == 0x4550).then_some(nt)
}

/// The address the export `name` of the image at `base` names.
fn export(cpu: &Cpu, base: u32, name: &str) -> Option<u32> {
    let nt = nt_headers(cpu, base)?;
    let dir = base.wrapping_add(r32(cpu, nt.wrapping_add(0x78))?);
    let count = r32(cpu, dir.wrapping_add(0x18))?.min(0x4000);
    let functions = base.wrapping_add(r32(cpu, dir.wrapping_add(0x1C))?);
    let names = base.wrapping_add(r32(cpu, dir.wrapping_add(0x20))?);
    let ordinals = base.wrapping_add(r32(cpu, dir.wrapping_add(0x24))?);
    for i in 0..count {
        let at = base.wrapping_add(r32(cpu, names.wrapping_add(4 * i))?);
        if cstr(cpu, at, 64)? == name {
            let ordinal = r16(cpu, ordinals.wrapping_add(2 * i))? as u32;
            return Some(base.wrapping_add(r32(cpu, functions.wrapping_add(4 * ordinal))?));
        }
    }
    None
}

/// Whether the image at `base` is KERNEL32, by its export directory's
/// name.
fn is_kernel32(cpu: &Cpu, base: u32) -> bool {
    let name = || {
        let nt = nt_headers(cpu, base)?;
        let dir = base.wrapping_add(r32(cpu, nt.wrapping_add(0x78))?);
        cstr(cpu, base.wrapping_add(r32(cpu, dir.wrapping_add(0x0C))?), 16)
    };
    name().is_some_and(|n| n.eq_ignore_ascii_case("KERNEL32.dll"))
}

/// The items of the list whose header is at `head`, if it is one: each
/// node `{next, prev, item}`. None for a list that doesn't end.
fn list(cpu: &Cpu, head: u32) -> Option<Vec<u32>> {
    let mut items = Vec::new();
    let mut node = r32(cpu, head)?;
    while node != 0 {
        if !shared(node) || items.len() >= MAX_ITEMS {
            return None;
        }
        items.push(r32(cpu, node.wrapping_add(8))?);
        node = r32(cpu, node)?;
    }
    Some(items)
}

/// The double words of the image at `base`, `size` bytes, with their
/// addresses.
fn image_dwords(cpu: &Cpu, base: u32, size: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut page = base;
    while page < base.wrapping_add(size) {
        if let Some(phys) = cpu.peek_translate(page) {
            for off in (0..0x1000).step_by(4) {
                let p = phys as usize + off;
                let v = u32::from_le_bytes([0, 1, 2, 3].map(|i| cpu.bus.peek_8(p + i)));
                out.push((page + off as u32, v));
            }
        }
        page = page.wrapping_add(0x1000);
    }
    out
}

impl Kernel {
    /// Find KERNEL32 and the places the rest is read through, or say why
    /// they aren't there: no booted Windows 9x, or not yet.
    pub fn find(cpu: &Cpu) -> Result<Kernel, String> {
        if !cpu.pm() || cpu.cr0 & crate::cpu::CR0_PG == 0 {
            return Err("paging is off: no Windows 95 or 98 runs".into());
        }
        let base = std::iter::once(KERNEL32_BASE)
            .chain(SEARCH.step_by(0x1_0000))
            .find(|&b| is_kernel32(cpu, b))
            .ok_or("no KERNEL32 image in the shared arena")?;
        let size = nt_headers(cpu, base)
            .and_then(|nt| r32(cpu, nt.wrapping_add(0x50)))
            .unwrap_or(0)
            .min(0x20_0000);
        let code = export(cpu, base, "GetCurrentProcessId")
            .ok_or("KERNEL32 has no GetCurrentProcessId, or its page is out")?;
        let bytes: Vec<u8> = (0..12).map_while(|i| r8(cpu, code.wrapping_add(i))).collect();
        // mov eax,[ppCurrentProcess]; push dword ptr [eax]; call Obfuscate
        let [0xA1, a0, a1, a2, a3, 0xFF, 0x30, 0xE8, c0, c1, c2, c3] = bytes[..] else {
            return Err(format!(
                "GetCurrentProcessId at {:08X} isn't the code this knows",
                code
            ));
        };
        let current = u32::from_le_bytes([a0, a1, a2, a3]);
        let call = code.wrapping_add(12).wrapping_add(u32::from_le_bytes([c0, c1, c2, c3]));
        // mov eax,[Obfuscator]
        let head: Vec<u8> = (0..5).map_while(|i| r8(cpu, call.wrapping_add(i))).collect();
        let obfuscator = match head[..] {
            [0xA1, b0, b1, b2, b3] => u32::from_le_bytes([b0, b1, b2, b3]),
            _ => {
                return Err(format!(
                    "the obfuscation at {:08X} isn't the code this knows",
                    call
                ));
            }
        };
        let mut k = Kernel {
            base,
            current,
            obfuscator,
            processes: 0,
            modules: 0,
            pdb_type: 0,
        };
        let pdb = k.current_pdb(cpu).ok_or("no current process yet")?;
        k.pdb_type = r8(cpu, pdb)
            .filter(|t| matches!(t, 5 | 6))
            .ok_or_else(|| format!("the current process's database at {:08X} isn't one", pdb))?;
        // The current process and its parents, which the process list
        // has while they run. A parent that has ended is gone from the
        // list, but its freed database can still read as one (a launcher
        // that started the game and quit), so the list is the first of
        // those that hold the current process and only PDBs to hold the
        // most of its parents.
        let mut family = vec![pdb];
        while let Some(parent) = r32(cpu, family[family.len() - 1].wrapping_add(0x48)) {
            if parent == 0 || family.len() > 64 || !k.is_pdb(cpu, parent) {
                break;
            }
            family.push(parent);
        }
        let dwords = image_dwords(cpu, base, size);
        let mut best: Option<(u32, usize)> = None;
        for &(at, v) in dwords.iter().filter(|&&(_, v)| shared(v)) {
            let Some(items) = list(cpu, v) else { continue };
            if !items.contains(&pdb) || !items.iter().all(|&p| k.is_pdb(cpu, p)) {
                continue;
            }
            let held = family.iter().filter(|p| items.contains(p)).count();
            if best.is_none_or(|(_, most)| held > most) {
                best = Some((at, held));
            }
            if held == family.len() {
                break;
            }
        }
        k.processes = best.map(|(at, _)| at).ok_or("no process list in KERNEL32")?;
        let refs = k.modrefs(cpu, pdb);
        // The scan tries every double word in the image as the table, so
        // its arithmetic wraps: a constant such as FFFFFFFCh is one.
        let mte = |table: u32, i: u16| {
            r32(cpu, table.wrapping_add(4 * i as u32)).filter(|&m| shared(m))
        };
        let is_imte = |m: u32| {
            r32(cpu, m.wrapping_add(4)).is_some_and(|nt| r32(cpu, nt) == Some(0x4550))
        };
        let base_of = |m: u32| r32(cpu, m.wrapping_add(0x24));
        k.modules = dwords
            .iter()
            .filter(|&&(_, v)| shared(v))
            .find(|&&(_, table)| {
                !refs.is_empty()
                    && refs
                        .iter()
                        .all(|&(_, i)| mte(table, i).is_some_and(is_imte))
                    && refs
                        .iter()
                        .any(|&(_, i)| mte(table, i).and_then(base_of) == Some(base))
            })
            .map(|&(at, _)| at)
            .ok_or("no module table in KERNEL32")?;
        Ok(k)
    }

    /// Whether what was found still holds: KERNEL32 at its place, and a
    /// current process.
    pub fn holds(&self, cpu: &Cpu) -> bool {
        nt_headers(cpu, self.base).is_some()
            && self.current_pdb(cpu).is_some_and(|p| self.is_pdb(cpu, p))
    }

    /// The current process's database, as KERNEL32 has it.
    pub fn current_pdb(&self, cpu: &Cpu) -> Option<u32> {
        let at = r32(cpu, self.current)?;
        r32(cpu, at).filter(|&p| shared(p))
    }

    /// What process ids are made with: an id is its PDB's address XOR
    /// this, or 0 while it is 0, as GetCurrentProcessId makes it.
    pub fn obfuscator(&self, cpu: &Cpu) -> Option<u32> {
        r32(cpu, self.obfuscator)
    }

    pub fn id(&self, cpu: &Cpu, pdb: u32) -> Option<u32> {
        let o = self.obfuscator(cpu)?;
        Some(if o == 0 { 0 } else { pdb ^ o })
    }

    /// The PDB of the process with this id.
    pub fn pdb_of(&self, cpu: &Cpu, id: u32) -> Option<u32> {
        let pdb = id ^ self.obfuscator(cpu)?;
        self.pdbs(cpu)?.contains(&pdb).then_some(pdb)
    }

    fn is_pdb(&self, cpu: &Cpu, p: u32) -> bool {
        shared(p) && r8(cpu, p) == Some(self.pdb_type)
    }

    /// The processes' databases, in the process list's order.
    pub fn pdbs(&self, cpu: &Cpu) -> Option<Vec<u32>> {
        list(cpu, r32(cpu, self.processes)?)
    }

    /// The process's MODREFs, each with its MTE index.
    fn modrefs(&self, cpu: &Cpu, pdb: u32) -> Vec<(u32, u16)> {
        let mut out = Vec::new();
        let mut r = r32(cpu, pdb.wrapping_add(0x4C)).unwrap_or(0);
        while r != 0 && shared(r) && out.len() < MAX_ITEMS {
            let Some(i) = r16(cpu, r.wrapping_add(0x10)) else { break };
            out.push((r, i));
            r = r32(cpu, r).unwrap_or(0);
        }
        out
    }

    /// The IMTE with this index.
    fn imte(&self, cpu: &Cpu, i: u16) -> Option<u32> {
        let table = r32(cpu, self.modules)?;
        r32(cpu, table.wrapping_add(4 * i as u32)).filter(|&m| shared(m))
    }

    /// The module the IMTE with this index describes.
    fn module(&self, cpu: &Cpu, i: u16) -> Option<Module> {
        let m = self.imte(cpu, i)?;
        let nt = r32(cpu, m.wrapping_add(4))?;
        if r32(cpu, nt)? != 0x4550 {
            return None;
        }
        let base = r32(cpu, m.wrapping_add(0x24))?;
        let entry = r32(cpu, nt.wrapping_add(0x28))?;
        Some(Module {
            name: cstr(cpu, r32(cpu, m.wrapping_add(0x10))?, 260)?,
            path: cstr(cpu, r32(cpu, m.wrapping_add(0x0C))?, 260)?,
            base,
            size: r32(cpu, nt.wrapping_add(0x50))?,
            entry: if entry == 0 {
                0
            } else {
                base.wrapping_add(entry)
            },
        })
    }

    /// The modules loaded in the process, in its MODREF list's order.
    pub fn modules(&self, cpu: &Cpu, pdb: u32) -> Vec<Module> {
        self.modrefs(cpu, pdb)
            .into_iter()
            .filter_map(|(_, i)| self.module(cpu, i))
            .collect()
    }

    /// The process whose database is at `pdb`.
    pub fn process(&self, cpu: &Cpu, pdb: u32) -> Option<Process> {
        let exe = self.module(cpu, r16(cpu, pdb.wrapping_add(0x2A))?);
        let status = r32(cpu, pdb.wrapping_add(0x10))?;
        let parent = r32(cpu, pdb.wrapping_add(0x48))?;
        // The Win16 task database's selector, in the system's LDT.
        let task = r16(cpu, pdb.wrapping_add(0x38))
            .filter(|&sel| sel & !3 != 0)
            .and_then(|sel| pm::peek_descriptor(cpu, sel))
            .filter(|d| d.present())
            .and_then(|d| {
                let name = pm::read_lin(cpu, d.base().wrapping_add(0xF2), 8);
                let name: String = name
                    .iter()
                    .take_while(|&&b| b != 0)
                    .map(|&b| b as char)
                    .collect();
                (!name.is_empty()).then_some(name)
            });
        Some(Process {
            pdb,
            id: self.id(cpu, pdb)?,
            name: exe.as_ref().map(|m| m.name.clone()).unwrap_or_default(),
            path: exe.map(|m| m.path).unwrap_or_default(),
            task,
            memory_context: r32(cpu, pdb.wrapping_add(0x1C))?,
            parent: if parent == 0 {
                0
            } else {
                self.id(cpu, parent)?
            },
            threads: r16(cpu, pdb.wrapping_add(0x2C))?,
            exit_code: (status != STILL_ACTIVE).then_some(status),
            modules: self.modules(cpu, pdb),
        })
    }
}

fn hex(v: u32) -> String {
    format!("{:08X}", v)
}

fn module_json(m: &Module) -> Value {
    json!({
        "name": m.name,
        "path": m.path,
        "base": hex(m.base),
        "size": hex(m.size),
        "entry": (m.entry != 0).then(|| hex(m.entry)),
    })
}

fn process_json(p: &Process, current: bool) -> Value {
    json!({
        "id": hex(p.id),
        "pdb": hex(p.pdb),
        "name": p.name,
        "path": p.path,
        "task": p.task,
        "memory_context": hex(p.memory_context),
        "parent": (p.parent != 0).then(|| hex(p.parent)),
        "threads": p.threads,
        "exit_code": p.exit_code.map(hex),
        "current": current,
        "modules": p.modules.iter().map(module_json).collect::<Vec<_>>(),
    })
}

/// `/api/win9x`: the processes, or null with the reason none were found.
pub fn win9x_json(cpu: &Cpu, kernel: Result<Kernel, String>) -> Value {
    let k = match kernel {
        Ok(k) => k,
        Err(e) => {
            return json!({"found": false, "error": e, "cr3": hex(cpu.cr3), "processes": null});
        }
    };
    let current = k.current_pdb(cpu);
    let processes: Vec<Value> = k
        .pdbs(cpu)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|pdb| k.process(cpu, pdb))
        .map(|p| process_json(&p, Some(p.pdb) == current))
        .collect();
    json!({
        "found": true,
        "kernel32": hex(k.base),
        "version": if k.pdb_type == 5 { "95" } else { "98" },
        "cr3": hex(cpu.cr3),
        "current": current.and_then(|p| k.id(cpu, p)).map(hex),
        "processes": processes,
    })
}

/// The module of the process `pdb` that holds `lin`, and the offset in
/// it.
pub fn module_at(cpu: &Cpu, k: &Kernel, pdb: u32, lin: u32) -> Option<(Module, u32)> {
    k.modules(cpu, pdb)
        .into_iter()
        .find(|m| lin.wrapping_sub(m.base) < m.size)
        .map(|m| {
            let offset = lin.wrapping_sub(m.base);
            (m, offset)
        })
}

/// `/api/win9x/resolve`: which module of the process `pdb` holds `lin`.
pub fn resolve_json(cpu: &Cpu, k: &Kernel, pdb: u32, lin: u32) -> Value {
    let found = module_at(cpu, k, pdb, lin);
    json!({
        "process": k.id(cpu, pdb).map(hex),
        "addr": hex(lin),
        "module": found.as_ref().map(|(m, _)| m.name.clone()),
        "base": found.as_ref().map(|(m, _)| hex(m.base)),
        "offset": found.as_ref().map(|(_, o)| hex(*o)),
    })
}

/// A linear address given as `MODULE+OFFSET` (hex), in the process
/// `pdb`'s modules, the name without regard to case.
pub fn module_offset(cpu: &Cpu, k: &Kernel, pdb: u32, s: &str) -> Option<Result<u32, String>> {
    let (name, offset) = s.split_once('+')?;
    if name.contains(':') {
        return None;
    }
    let offset = match pm::parse_hex(offset) {
        Ok(o) => o,
        Err(e) => return Some(Err(e)),
    };
    let module = k.modules(cpu, pdb).into_iter().find(|m| {
        m.name.eq_ignore_ascii_case(name.trim())
            || m.name
                .split('.')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(name.trim()))
    });
    Some(match module {
        Some(m) => Ok(m.base.wrapping_add(offset)),
        None => Err(format!("the process has no module {}", name.trim())),
    })
}

impl super::DebugHub {
    /// KERNEL32's places, found again when what was found before no
    /// longer holds (a reboot, a state of another machine loaded).
    pub(super) fn win9x_kernel(&mut self, cpu: &Cpu) -> Result<Kernel, String> {
        if let Some(k) = self.win9x
            && k.holds(cpu)
        {
            return Ok(k);
        }
        // A search that fails keeps what the last one found: the hook
        // reads the current process through it and checks that it holds
        // before it drops breakpoints, so a failure (a request made while
        // a reboot is back in DOS) doesn't silence the process
        // breakpoints or keep those of ended processes.
        let k = Kernel::find(cpu);
        if let Ok(found) = k {
            self.win9x = Some(found);
        }
        k
    }

    /// The breakpoint `addr@process`: a linear address (`lin:`, `SEL:OFF`
    /// or `MODULE+OFFSET` in that process's modules) in the process with
    /// that id.
    pub(super) fn process_spot_at(
        &mut self,
        cpu: &Cpu,
        addr: &str,
        process: &str,
    ) -> Result<Spot, String> {
        let k = self.win9x_kernel(cpu)?;
        let id = pm::parse_hex(process)?;
        let pdb = k
            .pdb_of(cpu, id)
            .ok_or_else(|| format!("no Windows 9x process has the id {:08X}", id))?;
        let lin = match module_offset(cpu, &k, pdb, addr) {
            Some(lin) => lin?,
            None => pm::parse_addr(cpu, addr)?.lin.ok_or(NOT_LINEAR)?,
        };
        Ok(Spot::Process { id, pdb, lin })
    }

    /// The breakpoint of a process that `addr@process` names among those
    /// kept, found by the process's id and the linear address.
    pub(super) fn find_process_spot(
        &mut self,
        cpu: &Cpu,
        addr: &str,
        process: &str,
    ) -> Result<Option<Spot>, String> {
        let id = pm::parse_hex(process)?;
        let lin = match self
            .breakpoints
            .iter()
            .find_map(|s| match *s {
                Spot::Process { id: i, pdb, .. } if i == id => Some(pdb),
                _ => None,
            })
            .zip(self.win9x_kernel(cpu).ok())
            .and_then(|(pdb, k)| module_offset(cpu, &k, pdb, addr))
        {
            Some(lin) => lin?,
            None => pm::parse_addr(cpu, addr)?.lin.ok_or(NOT_LINEAR)?,
        };
        let found = self
            .breakpoints
            .iter()
            .copied()
            .find(|s| matches!(*s, Spot::Process { id: i, lin: l, .. } if i == id && l == lin));
        Ok(found)
    }

    /// The processes' databases and ids, for the hook to drop the
    /// breakpoints of processes that ended; None while what was found of
    /// KERNEL32 doesn't hold. The hook runs this before each batch, so it
    /// doesn't search for KERNEL32 again: the next request does.
    pub(super) fn win9x_live(&self, cpu: &Cpu) -> Option<Vec<(u32, u32)>> {
        let k = self.win9x.filter(|k| k.holds(cpu))?;
        let pdbs = k.pdbs(cpu)?;
        Some(
            pdbs.into_iter()
                .filter_map(|p| Some((p, k.id(cpu, p)?)))
                .collect(),
        )
    }

    /// The process breakpoint the instruction about to run is at, if the
    /// process it is kept for is current: its linear address, in the
    /// process KERNEL32 says runs.
    #[inline]
    pub(super) fn running_process_spot(&self, cpu: &Cpu) -> Option<Spot> {
        if self.process_lins.is_empty() {
            return None;
        }
        let lin = cpu
            .seg_cache(crate::cpu::Seg::CS)
            .base
            .wrapping_add(cpu.eip());
        if !self.process_lins.contains(&lin) {
            return None;
        }
        let k = self.win9x?;
        let pdb = k.current_pdb(cpu)?;
        Some(Spot::Process {
            id: k.id(cpu, pdb)?,
            pdb,
            lin,
        })
    }
}

impl super::DebugHub {
    /// `/api/win9x/resolve`: the module that holds `addr` in the process
    /// with the id `process`, or in the current one.
    pub(super) fn win9x_resolve(
        &mut self,
        cpu: &Cpu,
        addr: &str,
        process: Option<&str>,
    ) -> super::Reply {
        let k = match self.win9x_kernel(cpu) {
            Ok(k) => k,
            Err(e) => return super::Reply::Error(409, e),
        };
        let pdb = match process {
            None => k
                .current_pdb(cpu)
                .ok_or_else(|| "no current process".to_string()),
            Some(p) => pm::parse_hex(p).and_then(|id| {
                k.pdb_of(cpu, id)
                    .ok_or_else(|| format!("no Windows 9x process has the id {:08X}", id))
            }),
        };
        let lin = pdb
            .clone()
            .and_then(|pdb| match module_offset(cpu, &k, pdb, addr) {
                Some(lin) => lin,
                None => pm::parse_addr(cpu, addr)?
                    .lin
                    .ok_or_else(|| "give a linear address (lin: or SEL:OFF)".to_string()),
            });
        match (pdb, lin) {
            (Ok(pdb), Ok(lin)) => super::Reply::Json(resolve_json(cpu, &k, pdb, lin)),
            (Err(e), _) | (_, Err(e)) => super::Reply::bad(e),
        }
    }
}
