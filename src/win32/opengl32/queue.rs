//! The calls that set a vertex's attributes and give a vertex (glVertex,
//! glColor, glTexCoord, glMultiTexCoordARB and glNormal) as x86 code
//! that puts them in a queue in OPENGL32's data, as an ICD's user-mode
//! code buffers them for the card. A game in immediate mode makes a
//! million of them a second (Soldier of Fortune's cut scenes, #2362),
//! and a trap for each leaves translated code for the interpreter, reads
//! its arguments through the page tables and runs the handler: a quarter
//! of the emulator thread's busy time. Queued, they run in translated
//! code, and their handlers run in one go at the next trap of the thread
//! that queued them (`drain`), before anything else that trap does.
//!
//! A function's code checks that the running thread is the one the
//! queue is for (its TIB, fs:[18h], against `OWNER`) and that the queue
//! has room, and otherwise traps as the function's stub did. It writes a
//! record of `RECORD` bytes: the function's place in `exports::APIS`
//! (and which argument is a pointer), then its arguments as the program
//! passed them, except that a function that takes a pointer
//! (glVertex3fv) has the values it points at copied into the record in
//! its place. `drain` runs each record's handler through `lists::call`,
//! as a trap would, with a pointer to the record's copy for that
//! argument: the handler and a display list being compiled read the
//! values the program gave at the call, wherever it keeps them
//! afterwards.
//!
//! `OWNER` is the TIB of the thread with a current context, written at
//! the end of each OPENGL32 trap (`after_call`). It is 0, so that every
//! call traps, while the log has every call (`win32_trace=all`) or the
//! 3D trace records them, while no thread or two threads have a
//! context, and in a process whose OPENGL32 is from a state saved before
//! the queue was there (its stubs are traps, and it has no data). The
//! default trace, `collapsed`, neither logs nor counts queued calls.
//! `OWNER` changes only while the queue is empty, and only at a trap of
//! the owner itself, while it is 0, or once the owner has ended: the end
//! of a turn can stop the owner in a function's code after it compared
//! `OWNER` and before it counted its record, and it writes that record
//! when it runs again. So every record in the queue is the owner's: the
//! trap that drains it is the owner's own, with its context current.
//!
//! The code and its records are this build's: a state saved by a build
//! whose code differs (`has_queue` compares it) runs the old code, which
//! fills the queue no trap drains and then traps for every call, so the
//! up to `RECORDS` calls it queued are lost once. A change to the
//! records changes the code, so it needs nothing else.
//!
//! A pointer the program passes is read by the code, so a bad one faults
//! in OPENGL32's code, as it did in an ICD's; the trap's handler ignored
//! it. Functions whose arguments or values don't fit a record stay
//! traps: those of three or four doubles (glVertex3d, glVertex3dv,
//! glVertex4d, glVertex4dv), and glRasterPos, which isn't a vertex.

use super::exports::APIS;
use crate::cpu::Cpu;
use crate::win32::TRAP;
use crate::win32::memory::Memory;
use crate::win32::stubs::{self, Conv, Fixup};

/// Bytes of a record: the function's place, then five dwords of
/// arguments and values.
pub const RECORD: u32 = 24;
/// Records the queue holds. A glBegin to glEnd run of Soldier of
/// Fortune's has 10 to 60 of them, and the glEnd drains it; a full
/// queue makes the next call trap, which drains it.
pub const RECORDS: u32 = 1024;
/// Offsets in the variable `Queue`: the owner's TIB, the bytes of
/// records queued, then the records.
const OWNER: u32 = 0;
const USED: u32 = 4;
const FIRST: u32 = 8;
/// Bytes of the variable `Queue`.
pub const SIZE: u32 = FIRST + RECORDS * RECORD;
/// OPENGL32's place in `stubs::DLLS`, which its traps' ids start with.
/// A test checks it.
pub const DLL_INDEX: u16 = 33;

/// How a function's call goes in a record: its arguments, and for one
/// that takes a pointer, which argument that is and how many bytes its
/// values take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub args: u8,
    pub pointer: Option<(u8, u8)>,
}

/// Bytes the values in a record may take after the arguments before
/// them: the five dwords less those.
const fn room(before: u8) -> u8 {
    (RECORD as u8 - 4) - 4 * before
}

const fn starts(name: &[u8], at: usize, prefix: &[u8]) -> bool {
    if name.len() < at + prefix.len() {
        return false;
    }
    let mut i = 0;
    while i < prefix.len() {
        if name[at + i] != prefix[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The record of the export `name`, which takes `args` arguments, or
/// None for one that stays a trap. `name` is glVertex, glColor,
/// glTexCoord, glNormal or glMultiTexCoord (with ARB after it), the
/// count of values, their type (b, ub, s, us, i, ui, f or d), and v for
/// the functions that take a pointer to them.
pub const fn spec(name: &str, args: u8) -> Option<Spec> {
    let n = name.as_bytes();
    let (mut at, multi) = if starts(n, 0, b"glVertex") {
        (8, false)
    } else if starts(n, 0, b"glColor") {
        (7, false)
    } else if starts(n, 0, b"glTexCoord") {
        (10, false)
    } else if starts(n, 0, b"glNormal") {
        (8, false)
    } else if starts(n, 0, b"glMultiTexCoord") {
        (15, true)
    } else {
        return None;
    };
    if at >= n.len() || n[at] < b'1' || n[at] > b'4' {
        return None;
    }
    let count = n[at] - b'0';
    at += 1;
    let (size, len) = if starts(n, at, b"ub") || starts(n, at, b"us") || starts(n, at, b"ui") {
        (
            match n[at + 1] {
                b'b' => 1,
                b's' => 2,
                _ => 4,
            },
            2,
        )
    } else if at < n.len() {
        (
            match n[at] {
                b'b' => 1,
                b's' => 2,
                b'i' | b'f' => 4,
                b'd' => 8,
                _ => return None,
            },
            1,
        )
    } else {
        return None;
    };
    at += len;
    let pointer = at < n.len() && n[at] == b'v';
    if pointer {
        at += 1;
    }
    let rest: &[u8] = if multi { b"ARB" } else { b"" };
    if n.len() != at + rest.len() || !starts(n, at, rest) {
        return None;
    }
    if pointer {
        let before = multi as u8;
        let bytes = count * size;
        if args != before + 1 || bytes > room(before) {
            return None;
        }
        Some(Spec {
            args,
            pointer: Some((before, bytes)),
        })
    } else if args <= 5 {
        Some(Spec {
            args,
            pointer: None,
        })
    } else {
        None
    }
}

/// A record's first dword: the function's place in `exports::APIS`,
/// and above it, for a function that takes a pointer, 1 more than the
/// argument that is. `drain` needs nothing else to run the record.
const fn what(place: u16, spec: Spec) -> u32 {
    let pointer = match spec.pointer {
        Some((before, _)) => before as u32 + 1,
        None => 0,
    };
    place as u32 | pointer << 16
}

/// The most bytes a function's code takes.
pub const MOST: usize = 128;
/// The most places in it that hold an address in the queue.
pub const MOST_FIXUPS: usize = 16;

/// The x86 code of the function at `place` in `exports::APIS`, whose
/// record `spec` says, and the places in it that hold the queue's
/// address (an offset in it): the code, its length, the fixups and
/// their count.
pub const fn code(place: u16, spec: Spec) -> ([u8; MOST], usize, [Fixup; MOST_FIXUPS], usize) {
    let mut c = [0u8; MOST];
    let mut f = [Fixup { at: 0, var: 0 }; MOST_FIXUPS];
    let mut n = 0;
    let mut nf = 0;
    // A byte, a dword, and a dword that is an offset in the queue.
    macro_rules! b {
        ($($x:expr),*) => {{ $( c[n] = $x; n += 1; )* }};
    }
    macro_rules! d {
        ($x:expr) => {{
            let v: u32 = $x;
            b!(v as u8, (v >> 8) as u8, (v >> 16) as u8, (v >> 24) as u8);
        }};
    }
    macro_rules! q {
        ($x:expr) => {{
            f[nf] = Fixup { at: n, var: 0 };
            nf += 1;
            d!($x);
        }};
    }
    let id = DLL_INDEX << 10 | place;
    let ret = 4 * spec.args;
    // 00: mov eax, fs:[18h]
    b!(0x64, 0xA1, 0x18, 0x00, 0x00, 0x00);
    // 06: cmp eax, [owner]
    b!(0x3B, 0x05);
    q!(OWNER);
    // 0C: jne trap (patched below)
    b!(0x75, 0x00);
    let jne1 = n - 1;
    // 0E: mov ecx, [used]
    b!(0x8B, 0x0D);
    q!(USED);
    // 14: cmp ecx, last record's start; ja trap
    b!(0x81, 0xF9);
    d!((RECORDS - 1) * RECORD);
    b!(0x77, 0x00);
    let ja = n - 1;
    // mov dword [ecx+record], what: the place, and the pointer
    b!(0xC7, 0x81);
    q!(FIRST);
    d!(what(place, spec));
    // The arguments before the pointer, or all of them.
    let direct = match spec.pointer {
        Some((before, _)) => before,
        None => spec.args,
    };
    let mut i = 0;
    while i < direct {
        // mov eax, [esp+4+4i]; mov [ecx+record+4+4i], eax
        b!(0x8B, 0x44, 0x24, 4 + 4 * i);
        b!(0x89, 0x81);
        q!(FIRST + 4 + 4 * i as u32);
        i += 1;
    }
    if let Some((before, bytes)) = spec.pointer {
        // mov edx, [esp+4+4*before]: the pointer.
        b!(0x8B, 0x54, 0x24, 4 + 4 * before);
        let slot = FIRST + 4 + 4 * before as u32;
        let mut k = 0u8;
        while k + 4 <= bytes {
            // mov eax, [edx+k]; mov [ecx+slot+k], eax
            b!(0x8B, 0x42, k);
            b!(0x89, 0x81);
            q!(slot + k as u32);
            k += 4;
        }
        if k + 2 <= bytes {
            // mov ax, [edx+k]; mov [ecx+slot+k], ax
            b!(0x66, 0x8B, 0x42, k);
            b!(0x66, 0x89, 0x81);
            q!(slot + k as u32);
            k += 2;
        }
        if k < bytes {
            // mov al, [edx+k]; mov [ecx+slot+k], al
            b!(0x8A, 0x42, k);
            b!(0x88, 0x81);
            q!(slot + k as u32);
        }
    }
    // add ecx, RECORD; mov [used], ecx; ret
    b!(0x83, 0xC1, RECORD as u8);
    b!(0x89, 0x0D);
    q!(USED);
    b!(0xC2, ret, 0x00);
    // trap: the function's own trap, then its return.
    c[jne1] = (n - (jne1 + 1)) as u8;
    c[ja] = (n - (ja + 1)) as u8;
    b!(0xFE, TRAP, id as u8, (id >> 8) as u8);
    b!(0xC2, ret, 0x00);
    (c, n, f, nf)
}

/// What OPENGL32 knows of each process's queue, which isn't saved: a
/// state loaded starts without it, and the process's first trap finds
/// it again.
#[derive(Clone, Debug, Default)]
pub struct Queues {
    /// (process, whether its OPENGL32 has the queue, None while it
    /// hadn't loaded OPENGL32; the owner last seen, None when not
    /// known).
    known: Vec<(u32, Option<bool>, Option<u32>)>,
    /// Calls run from the queues.
    pub drained: u64,
    /// The records `drain` read, kept for the next.
    records: Vec<u8>,
}

/// The address of the queue in a process's OPENGL32: the same in every
/// process. Every trap asks for it, and `var_address` lays out the DLL's
/// data each time, so it is worked out once.
fn queue_address() -> u32 {
    static ADDRESS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ADDRESS.get_or_init(|| stubs::var_address(DLL_INDEX as usize, 0))
}

/// The page tables of the running process, which read and write
/// without a page fault: for the work around a call, which can't run
/// again as a service whose page was missing does.
fn tables(cpu: &Cpu) -> Option<Memory> {
    crate::win32::running(cpu).map(|p| Memory::tables(p.memory.cr3))
}

/// Whether the running process's OPENGL32 has this build's queue: its
/// stub of glVertex3fv jumps to the function's code where this build
/// puts it, and that code is this build's, which writes the records
/// `drain` reads. In a state saved before the queue, the stubs are traps
/// and the DLL has no data; in one saved by a build whose records
/// differ, the code differs; and a jump a program wrote over the stub to
/// hook the function goes elsewhere. None while the process hasn't
/// loaded OPENGL32.
fn has_queue(cpu: &mut Cpu) -> Option<bool> {
    let dll = DLL_INDEX as usize;
    let base = stubs::DLLS[dll].base;
    let process = crate::win32::running(cpu)?;
    if !process.modules.iter().any(|m| m.base == base) {
        return None;
    }
    let Some(place) = APIS.iter().position(|a| a.name == "glVertex3fv") else {
        return Some(false);
    };
    let (Some(at), Some((want, fixups))) =
        (stubs::code_address(dll, place), APIS[place].conv.code())
    else {
        return Some(false);
    };
    let stub = stubs::stub_address(dll, place);
    let Some(m) = tables(cpu) else {
        return Some(false);
    };
    let mut jump = [0u8; 5];
    let mut code = vec![0u8; want.len()];
    if m.read(&cpu.bus, stub, &mut jump).is_none() || m.read(&cpu.bus, at, &mut code).is_none() {
        return Some(false);
    }
    let to = stub
        .wrapping_add(5)
        .wrapping_add(u32::from_le_bytes([jump[1], jump[2], jump[3], jump[4]]));
    // The bytes that hold the queue's address are the image's to fill.
    let fixed = |i: usize| fixups.iter().any(|f| (f.at..f.at + 4).contains(&i));
    let same = (0..want.len()).all(|i| fixed(i) || code[i] == want[i]);
    Some(jump[0] == 0xE9 && to == at && same)
}

/// The running process's entry in `Queues::known`, made where there is
/// none. Whether its OPENGL32 has the queue is looked at again on an
/// OPENGL32 trap (`opengl`) while the process hadn't loaded it.
fn entry(cpu: &mut Cpu, opengl: bool) -> Option<usize> {
    let pid = crate::win32::user32::current_pid(cpu);
    if pid == 0 {
        return None;
    }
    let q = &cpu.bus.win32.opengl32.queues;
    let found = q.known.iter().position(|k| k.0 == pid);
    if let Some(i) = found
        && (!opengl || q.known[i].1.is_some())
    {
        return Some(i);
    }
    let has = has_queue(cpu);
    let q = &mut cpu.bus.win32.opengl32.queues;
    match found {
        Some(i) => q.known[i].1 = has,
        None => q.known.push((pid, has, None)),
    }
    Some(found.unwrap_or(q.known.len() - 1))
}

/// The queue's owner and the bytes queued, read as a service reads: a
/// page that isn't there faults, and the trap runs again once it is.
fn header(cpu: &mut Cpu, base: u32) -> Option<(u32, u32)> {
    let mut b = [0u8; 8];
    cpu.bus.guest_read_bytes(base + OWNER, &mut b);
    let word = |at: u32| u32::from_le_bytes(b[at as usize..at as usize + 4].try_into().unwrap());
    (!cpu.bus.guest_faulted()).then(|| (word(OWNER), word(USED)))
}

/// The TIB of the running thread.
fn current_tib(cpu: &Cpu) -> u32 {
    crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map_or(0, |t| t.tib)
}

/// Run the calls the running thread queued, before the trap `id` does
/// anything: every trap of every DLL comes here, as the calls came
/// before it. A state saved with calls queued runs them at the owner's
/// first trap after the load, whatever its DLL: GLU32 draws with
/// OpenGL too.
pub fn drain(cpu: &mut Cpu, id: u16) {
    let Some(i) = entry(cpu, id >> 10 == DLL_INDEX) else {
        return;
    };
    let (_, has, owner) = cpu.bus.win32.opengl32.queues.known[i];
    if has != Some(true) || owner == Some(0) {
        return;
    }
    // Only `after_call` writes OWNER, so the owner it last saw stands:
    // another thread's trap has nothing to run.
    if owner.is_some_and(|o| o != current_tib(cpu)) {
        return;
    }
    let base = queue_address();
    let Some((owner, used)) = header(cpu, base) else {
        return;
    };
    cpu.bus.win32.opengl32.queues.known[i].2 = Some(owner);
    if used == 0 || owner == 0 || owner != current_tib(cpu) {
        return;
    }
    let used = used.min(RECORDS * RECORD) / RECORD * RECORD;
    let mut bytes = std::mem::take(&mut cpu.bus.win32.opengl32.queues.records);
    bytes.resize(used as usize, 0);
    cpu.bus.guest_read_bytes(base + FIRST, &mut bytes);
    if !cpu.bus.guest_faulted() {
        cpu.bus.guest_write_32(base + USED, 0);
    }
    if cpu.bus.guest_faulted() {
        cpu.bus.win32.opengl32.queues.records = bytes;
        return;
    }
    let _profile = crate::profile::zone(crate::profile::Zone::OpenGlCall);
    for (r, record) in bytes
        .as_chunks::<{ RECORD as usize }>()
        .0
        .iter()
        .enumerate()
    {
        let word = |k: usize| u32::from_le_bytes(record[4 * k..4 * k + 4].try_into().unwrap());
        let place = (word(0) & 0xFFFF) as usize;
        // Only a queued function's record: the program can write any.
        let Some(api) = APIS
            .get(place)
            .filter(|a| matches!(a.conv, Conv::CodeVars(..)))
        else {
            continue;
        };
        let mut args = [0u32; 5];
        for (k, a) in args.iter_mut().enumerate() {
            *a = word(1 + k);
        }
        // The pointer argument points at the record's copy.
        let pointer = (word(0) >> 16) as usize;
        if (1..=api.args as usize).contains(&pointer) {
            let before = pointer as u32 - 1;
            args[pointer - 1] = base + FIRST + r as u32 * RECORD + 4 + 4 * before;
        }
        super::lists::call(cpu, place, api, &args[..api.args as usize]);
    }
    let queues = &mut cpu.bus.win32.opengl32.queues;
    queues.drained += bytes.len() as u64 / RECORD as u64;
    queues.records = bytes;
}

/// After an OPENGL32 trap: the queue is for the thread with a current
/// context, while it is the only one and no log or trace wants each
/// call. It changes only while the queue is empty, at the owner's own
/// trap unless the owner is 0 or has ended (see the module's notes).
pub fn after_call(cpu: &mut Cpu) {
    let Some(i) = entry(cpu, true) else {
        return;
    };
    let (_, has, known) = cpu.bus.win32.opengl32.queues.known[i];
    if has != Some(true) {
        return;
    }
    // The one thread of the process with a current context.
    let pid = crate::win32::user32::current_pid(cpu);
    let s = &cpu.bus.win32.opengl32;
    let mut threads = s.current.iter().filter(|c| {
        c.1.checked_sub(super::HGLRC_BASE)
            .and_then(|i| s.contexts.get(i as usize)?.as_ref())
            .is_some_and(|ctx| ctx.pid == pid)
    });
    let one = match (threads.next(), threads.next()) {
        (Some(c), None) => Some(c.0),
        _ => None,
    };
    let tracing = (crate::win32::trace::on(cpu)
        && crate::win32::trace::level(cpu) == crate::config::Win32Trace::All)
        || crate::win32::trace3d::on(cpu);
    let tib = one.filter(|_| !tracing).and_then(|tid| {
        crate::win32::running(cpu)?
            .threads
            .iter()
            .find(|t| t.id == tid)
            .map(|t| t.tib)
    });
    let want = tib.unwrap_or(0);
    if known == Some(want) {
        return;
    }
    let base = queue_address();
    let Some(m) = tables(cpu) else {
        return;
    };
    let mut header = [0u8; 8];
    if m.read(&cpu.bus, base + OWNER, &mut header).is_none() {
        return;
    }
    let owner = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let used = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    // The owner may have been stopped at the end of its turn between its
    // look at OWNER and the count of its record, which it then writes
    // with the owner it saw: another thread's trap leaves the owner as it
    // is while that thread lives.
    let running = current_tib(cpu);
    let lives = crate::win32::running(cpu).is_some_and(|p| {
        p.threads
            .iter()
            .any(|t| t.tib == owner && t.exit_code.is_none())
    });
    if used != 0 || (owner != 0 && owner != running && lives) {
        cpu.bus.win32.opengl32.queues.known[i].2 = Some(owner);
        return;
    }
    if m.write(&mut cpu.bus, base + OWNER, &want.to_le_bytes())
        .is_some()
    {
        cpu.bus.win32.opengl32.queues.known[i].2 = Some(want);
    }
}

/// A process ended: what was known of its queue goes with it.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    cpu.bus.win32.opengl32.queues.known.retain(|k| k.0 != pid);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dll_index_is_opengl32s_place() {
        let at = stubs::DLLS
            .iter()
            .position(|d| std::ptr::eq(*d, &super::super::DLL))
            .unwrap();
        assert_eq!(at, DLL_INDEX as usize);
    }

    #[test]
    fn the_vertex_functions_that_fit_a_record_are_code_with_their_own_place() {
        let mut queued = 0;
        for (place, api) in APIS.iter().enumerate() {
            let want = spec(api.name, api.args);
            match api.conv {
                Conv::CodeVars(code_bytes, fixups) => {
                    let spec = want.unwrap_or_else(|| panic!("{} is code", api.name));
                    let (c, n, f, nf) = code(place as u16, spec);
                    assert_eq!(code_bytes, &c[..n], "{}", api.name);
                    assert_eq!(fixups, &f[..nf], "{}", api.name);
                    queued += 1;
                }
                _ => assert!(
                    want.is_none() || api.name.starts_with("glRasterPos"),
                    "{} could be queued",
                    api.name
                ),
            }
        }
        assert_eq!(queued, 112);
    }

    #[test]
    fn specs_follow_the_names() {
        let p = |args, before, bytes| {
            Some(Spec {
                args,
                pointer: Some((before, bytes)),
            })
        };
        assert_eq!(spec("glVertex3fv", 1), p(1, 0, 12));
        assert_eq!(spec("glColor3ubv", 1), p(1, 0, 3));
        assert_eq!(spec("glNormal3sv", 1), p(1, 0, 6));
        assert_eq!(spec("glMultiTexCoord2fvARB", 2), p(2, 1, 8));
        assert_eq!(spec("glMultiTexCoord2dvARB", 2), p(2, 1, 16));
        assert_eq!(spec("glMultiTexCoord4fARB", 5).unwrap().pointer, None);
        assert_eq!(spec("glVertex3dv", 1), None);
        assert_eq!(spec("glVertex3d", 6), None);
        assert_eq!(spec("glVertexPointer", 4), None);
        assert_eq!(spec("glColorMaterial", 2), None);
        assert_eq!(spec("glMultiTexCoord2f", 3), None);
        assert_eq!(spec("glRasterPos2f", 2), None);
    }

    #[test]
    fn a_record_has_room_for_a_call() {
        // The jumps to the trap are short ones.
        for (place, api) in APIS.iter().enumerate() {
            if let Some(spec) = spec(api.name, api.args) {
                let (c, n, _, _) = code(place as u16, spec);
                assert!(n <= MOST && n - 7 < 0x8C, "{}", api.name);
                assert_eq!(c[n - 7], 0xFE, "{}", api.name);
            }
        }
    }
}
