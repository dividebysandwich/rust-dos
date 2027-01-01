//! Kernel objects and the handles of them: what CloseHandle,
//! DuplicateHandle and the wait functions work on. The objects are the
//! system's, shared by its processes (`Objects`); each process has its own
//! handles of them (`Handles`). An object lives while a handle or the
//! system holds it (`refs`). A handle is its index in the process's table,
//! times four from 4 on, as Windows 95's are small multiples of four.
//!
//! Events, mutexes, semaphores and file mappings may have a name, which
//! the Open functions and a second Create find them by, in one namespace
//! for all kinds and processes.

use crate::cpu::Cpu;
use crate::savestate::Until;

/// The pseudo-handles of the current process and thread, which only mean
/// something to the thread that uses them. Windows 95's process one is
/// 7FFFFFFFh, where NT's is -1.
pub const CURRENT_PROCESS: u32 = 0x7FFF_FFFF;
pub const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

/// A bit beside the FILE_SHARE_* ones in `Kind::File::share`: a device that
/// a DOS command line sent a console program's output to (NUL, PRN), whose
/// handle the console functions take as the console's on Windows 98 SE
/// (cases z1, z5, d6, nc2 and nc5 of fixtures/probe-dos-starts-windows), though not that of NUL opened with
/// CreateFileA (case k20).
pub const CONSOLE_DEVICE: u32 = 0x8000_0000;

/// What an object is, and its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A DOS file handle: the console's, or a file opened through DOS.
    Dos {
        handle: u16,
    },
    /// Signaled until a wait takes it (auto reset), or until ResetEvent
    /// (manual).
    Event {
        manual: bool,
        signaled: bool,
    },
    /// Owned by the thread `owner` (0 when free) `count` times; abandoned
    /// when that thread ended without releasing it.
    Mutex {
        owner: u32,
        count: u32,
        abandoned: bool,
    },
    Semaphore {
        count: u32,
        max: u32,
    },
    /// The thread with the id `id`, and its exit code once it ended,
    /// which signals it.
    Thread {
        id: u32,
        exit_code: Option<u32>,
    },
    /// The process with the id `id`, the same.
    Process {
        id: u32,
        exit_code: Option<u32>,
    },
    /// A file mapping: its memory, `Win32::sections[section]`.
    Mapping {
        section: u32,
    },

    /// A file or device CreateFileA opened through DOS: its entry in DOS's
    /// file table, which it holds until the object goes, and the access it
    /// was opened for (GENERIC_READ, GENERIC_WRITE) and the sharing it
    /// allows (FILE_SHARE_READ, FILE_SHARE_WRITE). LockFile's locks are
    /// DOS's, by the entry and the process (disk/locks.rs); a state saved
    /// before W32 version 100 has the ranges it locked here, as (offset,
    /// length), which its load drops.
    File {
        sft: u16,
        access: u32,
        share: u32,
        old_locks: Until<100, Vec<(u32, u32)>>,
    },
    /// A search of FindFirstFileA: the entries it has still to give.
    Find {
        entries: Vec<FindEntry>,
    },
    /// A change notification of FindFirstChangeNotificationA: the full
    /// path of the directory it watches, whether it watches the ones
    /// below too, its FILE_NOTIFY_CHANGE_* filter, the fingerprint of what
    /// that watches as it last looked, when it looked (the clock's
    /// microseconds), and whether a change signaled it
    /// (kernel32/change.rs).
    Change {
        dir: String,
        subtree: bool,
        filter: u32,
        seen: u64,
        looked: u64,
        signaled: bool,
    },
    /// A snapshot of CreateToolhelp32Snapshot: the entries of each of its
    /// lists (heaps, processes, threads, modules) as the bytes of their
    /// structures after dwSize, and the entry each list's Next function
    /// gives next (kernel32/toolhelp.rs).
    Snapshot {
        lists: Vec<Vec<Vec<u8>>>,
        next: Vec<u32>,
    },
    /// A VxD CreateFileA opened for DeviceIoControl (`\\.\VWIN32`):
    /// its name (kernel32/device.rs), and for a VxD a program loaded
    /// (vxdldr.rs) whether it goes when its last handle closes
    /// (FILE_FLAG_DELETE_ON_CLOSE).
    Vxd {
        name: String,
        unload: crate::savestate::Since<{ super::vxdldr::VXD_SAVED }, bool>,
    },
    /// Only the read end owns the bytes. Its peer goes away on the last
    /// close of the write end, leaving the bytes available to drain.
    PipeRead {
        writer: Option<u32>,
        capacity: u32,
        data: Vec<u8>,
        head: u32,
    },
    /// A blocked WriteFile resumes where it stopped (thread, bytes).
    PipeWrite {
        reader: Option<u32>,
        pending: Vec<(u32, u32)>,
    },
    /// A console's title, held by each attached process.
    Console {
        title: Vec<u8>,
    },
}

/// A file or directory a search found, as WIN32_FIND_DATA has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindEntry {
    pub attributes: u32,
    /// Its DOS date and time.
    pub date: u16,
    pub time: u16,
    pub size: u32,
    pub name: String,
    /// Its 8.3 name when that isn't `name`, or empty.
    pub short: String,
}

impl Default for Kind {
    fn default() -> Self {
        Kind::Event {
            manual: false,
            signaled: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Object {
    pub kind: Kind,
    pub name: Option<String>,
    /// The handles of it, and the system's holds (a thread's while it
    /// runs, a wait's).
    pub refs: u32,
}

/// The system's objects.
#[derive(Clone, Debug, Default)]
pub struct Objects {
    pub objects: Vec<Option<Object>>,
    /// The DOS file table entries of files whose objects went, which
    /// `close_files` closes.
    pub closed: Vec<u16>,
    /// Whether a mapping's object went since the file mappings were last
    /// swept (`kernel32::sweep_mappings`). Another kind's can't let a
    /// mapping go: the sweep keeps a mapping whose object slot holds
    /// that mapping, and a slot is used again only once it is empty.
    pub(crate) went: bool,
}

impl Objects {
    /// A new object, held once (by the handle to come, usually).
    pub fn add(&mut self, kind: Kind, name: Option<String>) -> u32 {
        let object = Object {
            kind,
            name,
            refs: 1,
        };
        match self.objects.iter().position(Option::is_none) {
            Some(i) => {
                self.objects[i] = Some(object);
                i as u32
            }
            None => {
                self.objects.push(Some(object));
                self.objects.len() as u32 - 1
            }
        }
    }

    pub fn get(&self, id: u32) -> Option<&Object> {
        self.objects.get(id as usize)?.as_ref()
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Object> {
        self.objects.get_mut(id as usize)?.as_mut()
    }

    pub fn hold(&mut self, id: u32) {
        if let Some(object) = self.get_mut(id) {
            object.refs += 1;
        }
    }

    /// Let go of the object `id` once; it goes when nothing holds it.
    pub fn release(&mut self, id: u32) {
        if let Some(slot) = self.objects.get_mut(id as usize)
            && let Some(object) = slot
        {
            object.refs = object.refs.saturating_sub(1);
            if object.refs == 0 {
                match object.kind {
                    Kind::File { sft, .. } => self.closed.push(sft),
                    Kind::Mapping { .. } => self.went = true,
                    _ => {}
                }
                // Sever both directions before the slot can be reused.
                let peer = match object.kind {
                    Kind::PipeRead { writer, .. } => writer,
                    Kind::PipeWrite { reader, .. } => reader,
                    _ => None,
                };
                *slot = None;
                if let Some(peer) = peer.and_then(|id| self.get_mut(id)) {
                    match &mut peer.kind {
                        Kind::PipeRead { writer, .. } => *writer = None,
                        Kind::PipeWrite { reader, .. } => *reader = None,
                        _ => {}
                    }
                }
            }
        }
    }

    /// The object with the name `name`, whatever its kind.
    pub fn named(&self, name: &str) -> Option<u32> {
        self.objects
            .iter()
            .position(|o| o.as_ref().is_some_and(|o| o.name.as_deref() == Some(name)))
            .map(|i| i as u32)
    }
}

/// A process's handles.
#[derive(Clone, Debug, Default)]
pub struct Handles {
    /// Each handle's object, by its index.
    handles: Vec<Option<u32>>,
    /// Pipe handles excluded from ordinary inheritance. Explicit standard
    /// handles follow STARTF_USESTDHANDLES independently on Windows 98.
    private: crate::savestate::Since<182, Vec<u32>>,
}

impl Handles {
    /// A new handle of the object `id`, which it holds (the caller has
    /// counted the hold).
    pub fn add(&mut self, id: u32) -> u32 {
        let i = match self.handles.iter().position(Option::is_none) {
            Some(i) => {
                self.handles[i] = Some(id);
                i
            }
            None => {
                self.handles.push(Some(id));
                self.handles.len() - 1
            }
        };
        (i as u32 + 1) * 4
    }

    /// The handle `handle` of the object `id`, as a process inherits it,
    /// if that handle is free (the caller has counted the hold).
    pub fn add_at(&mut self, handle: u32, id: u32) -> bool {
        if !handle.is_multiple_of(4) || handle == 0 {
            return false;
        }
        let i = (handle / 4 - 1) as usize;
        if self.handles.len() <= i {
            self.handles.resize(i + 1, None);
        }
        if self.handles[i].is_some() {
            return false;
        }
        self.handles[i] = Some(id);
        true
    }

    /// The object of the handle `handle` (not a pseudo-handle).
    pub fn of(&self, handle: u32) -> Option<u32> {
        if !handle.is_multiple_of(4) || handle == 0 {
            return None;
        }
        self.handles
            .get((handle / 4 - 1) as usize)
            .copied()
            .flatten()
    }

    /// Take the handle away: its object, whose hold the caller lets go
    /// of. None if there is no such handle.
    pub fn remove(&mut self, handle: u32) -> Option<u32> {
        let id = self.of(handle)?;
        self.private.retain(|&h| h != handle);
        self.handles[(handle / 4 - 1) as usize] = None;
        Some(id)
    }

    pub fn exclude_from_inheritance(&mut self, handle: u32) {
        self.private.push(handle);
    }

    pub fn inheritable(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.iter().filter(|(h, _)| !self.private.contains(h))
    }

    /// The handles there are, with their objects.
    pub fn iter(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.handles
            .iter()
            .enumerate()
            .filter_map(|(i, h)| h.map(|id| ((i as u32 + 1) * 4, id)))
    }
}

/// The system's objects.
pub fn objects(cpu: &mut Cpu) -> &mut Objects {
    &mut cpu.bus.win32.objects
}

/// A new handle in the running process of the object `id`, which it
/// holds.
pub fn new_handle(cpu: &mut Cpu, id: u32) -> u32 {
    super::process(cpu).handles.add(id)
}

/// A new object of `kind`, and a handle of it in the running process.
pub fn create(cpu: &mut Cpu, kind: Kind, name: Option<String>) -> u32 {
    let id = objects(cpu).add(kind, name);
    new_handle(cpu, id)
}

/// Close the running process's handle `handle`. False if there is none.
pub fn close(cpu: &mut Cpu, handle: u32) -> bool {
    match super::process(cpu).handles.remove(handle) {
        Some(id) => {
            objects(cpu).release(id);
            close_files(&mut cpu.bus);
            true
        }
        None => false,
    }
}

/// Close the handle `handle` of the process `pid`, as `close` does one
/// of the running process's: false if that process or handle isn't
/// there, as when the process ended and its handles went with it.
pub fn close_of(cpu: &mut Cpu, pid: u32, handle: u32) -> bool {
    let win32 = &mut cpu.bus.win32;
    let Some(process) = win32.processes.iter_mut().find(|p| p.id == pid) else {
        return false;
    };
    let Some(id) = process.handles.remove(handle) else {
        return false;
    };
    win32.objects.release(id);
    close_files(&mut cpu.bus);
    true
}

/// Close in DOS the files whose objects went. Inlined, as it runs after
/// every call of a built-in function and nearly always has none to close.
#[inline]
pub fn close_files(bus: &mut crate::bus::Bus) {
    if !bus.win32.objects.closed.is_empty() {
        close_listed(bus);
    }
}

#[inline(never)]
fn close_listed(bus: &mut crate::bus::Bus) {
    for sft in std::mem::take(&mut bus.win32.objects.closed) {
        crate::win32::kernel32::comm::file_closed(bus, sft);
        bus.disk.close_file(sft);
    }
}

/// Close in DOS the files of all objects, which go with the last
/// process.
pub fn close_all_files(bus: &mut crate::bus::Bus) {
    let objects = &mut bus.win32.objects;
    for object in objects.objects.iter().flatten() {
        if let Kind::File { sft, .. } = object.kind {
            objects.closed.push(sft);
        }
    }
    close_files(bus);
}

/// The object a handle of the running thread's names: its process's
/// handles, and the pseudo-handles of itself and its process.
pub fn resolve(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let process = super::process(cpu);
    match handle {
        CURRENT_PROCESS => Some(process.object),
        CURRENT_THREAD => process.current_thread().map(|t| t.object),
        _ => process.handles.of(handle),
    }
}

/// The event object a handle of the running process names, if it is an
/// event.
pub fn event_of(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let id = resolve(cpu, handle)?;
    let event = matches!(objects(cpu).get(id)?.kind, Kind::Event { .. });
    event.then_some(id)
}

/// Windows 98 SE rejects a wait on either pipe end, even when the pipe
/// has data or the writer has closed (fixtures/probe-win98-pipe).
pub fn waitable(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let id = resolve(cpu, handle)?;
    match objects(cpu).get(id)?.kind {
        Kind::PipeRead { .. } | Kind::PipeWrite { .. } | Kind::Console { .. } => None,
        _ => Some(id),
    }
}

/// The kind of the object `handle` names, if it is one.
pub fn kind_of(cpu: &mut Cpu, handle: u32) -> Option<Kind> {
    let id = resolve(cpu, handle)?;
    Some(objects(cpu).get(id)?.kind.clone())
}

crate::win32::state_variants!(Kind {
    Dos { handle },
    Event { manual, signaled },
    Mutex {
        owner,
        count,
        abandoned
    },
    Semaphore { count, max },
    Thread { id, exit_code },
    Process { id, exit_code },
    Mapping { section },

    File {
        sft,
        access,
        share,
        old_locks
    },
    Find { entries },
    Change {
        dir,
        subtree,
        filter,
        seen,
        looked,
        signaled
    },
    Snapshot { lists, next },
    Vxd { name, unload },
    PipeRead { writer, capacity, data, head },
    PipeWrite { reader, pending },
    Console { title },
});
crate::state_fields!(FindEntry {
    attributes,
    date,
    time,
    size,
    name,
    short
});
crate::state_fields!(Object { kind, name, refs });
crate::state_fields!(Objects { objects, closed } skip { went });
crate::state_fields!(Handles { handles, private });

#[cfg(test)]
mod tests {
    use super::Kind;
    use crate::savestate::{Reader, State, Writer};

    /// A file object saved in W32 version 99 or older has LockFile's
    /// ranges after its sharing, which a load reads past; one saved in
    /// 100 has none.
    #[test]
    fn a_file_object_of_an_older_state_drops_its_lock_ranges() {
        let mut w = Writer::new();
        w.section(b"W32 ", 99, |w| {
            7u8.save(w); // Kind::File
            5u16.save(w);
            3u32.save(w);
            1u32.save(w);
            vec![(10u32, 20u32)].save(w);
            0xABu8.save(w);
        });
        let file = Kind::File {
            sft: 5,
            access: 3,
            share: 1,
            old_locks: Default::default(),
        };
        w.section(b"W32 ", 100, |w| {
            file.save(w);
            0xABu8.save(w);
        });
        let mut r = Reader::new(&w.buf);
        for version in [99, 100] {
            let mut section = r.section_of(b"W32 ", &[99, 100]).unwrap();
            assert_eq!(section.version(), Some(version));
            let (mut kind, mut marker) = (Kind::Dos { handle: 0 }, 0u8);
            kind.load(&mut section).unwrap();
            marker.load(&mut section).unwrap();
            assert_eq!((kind, marker), (file.clone(), 0xAB), "version {version}");
            assert!(section.is_empty());
        }
    }
}
