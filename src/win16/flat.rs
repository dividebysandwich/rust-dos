//! Flat thunks: how a Win32 DLL and a 16-bit DLL made with Windows 95's
//! thunk compiler call each other. Each side has a block of thunk data
//! with the same magic and checksum. The 32-bit DLL's entry point calls
//! KERNEL32's ThunkConnect32 with its block and the 16-bit DLL's name;
//! that loads the 16-bit DLL, whose DllEntryPoint calls KERNEL's
//! ThunkConnect16 with its own block, and joins the two. A 16-bit DLL
//! another process loaded already only has its DllEntryPoint run again,
//! as Windows 95 runs it for each process that attaches.
//!
//! A 32-bit to 16-bit thunk ("LS01") pushes the arguments as the 16-bit
//! function takes them, its pointers mapped to 16:16 ones (SMapLS and
//! the others), and calls the code ThunkConnect32 wrote into its block,
//! which takes the 16-bit function's address from the 16-bit DLL's
//! table of targets and goes on to QT_Thunk. That copies the arguments
//! to a 16-bit stack and calls the function. The thunks of functions
//! whose structures the thunk compiler converts go through FT_Prolog,
//! FT_Thunk and FT_ExitN instead, and FT_Thunk maps the pointers to the
//! converted copies before it calls.
//!
//! The 16-bit code runs in the Win16 process, where the 16-bit modules
//! and their selectors are, on a task of the Win32 process's own (its
//! client), as Windows 95 gives each Win32 process a task database.
//! The Win32 thread that called waits while the client runs the call,
//! and goes on with what the call returned in its registers. Pointers
//! go across as aliases: a 16:16 pointer MapLS makes for a Win32
//! process's memory has a selector whose base is a window of the Win16
//! process's address space that maps the same physical pages, and the
//! flat pointer MapSL makes for a 16-bit segment is a window of the
//! Win32 process's that maps the segment's pages. Both sides see each
//! other's writes, as in Windows 95, where the two are one address
//! space.
//!
//! The other direction ("SL01", 16-bit code calling 32-bit code) runs
//! as Windows 98 runs it, on the Win32 thread that waits for the 16-bit
//! code: C16ThkSL01 makes that thread call the target, while the client
//! task waits in Win16Serve, where it runs the target's own calls of
//! 16-bit code. With no Win32 thread waiting for the client, or no
//! ThunkConnect32 of the thread's process, the call fails as Windows
//! 98's fails with no ThunkConnect32: the 16-bit function returns the
//! error value its thunk data has for it, its arguments taken off.
//!
//! 16-bit code a client runs for a Win32 process can set a selector's
//! base to an address of that process's own memory, which Windows 9x's
//! one address space lets it read and write. The selector's base is
//! then a window of the Win16 process's address space that maps the
//! process's pages there (`based_window`).
//!
//! Win32s's Universal Thunks (universal.rs) run on the same clients.

use super::thunk::{self, EAX, EBX, ECX, EDI, EDX, ESI, ESP};
use super::{ldt, module};
use crate::cpu::{Cpu, Seg};
use crate::dpmi::Context;
use crate::win32::memory::{FIRST_USER_PAGE, PAGE, PRESENT, SHARED, SYSTEM, USER, WRITABLE};
use crate::win32::thread::Wait;

/// What a request of a Win32 thread to its client is.
pub const CALL: u8 = 0;
pub const CONNECT: u8 = 1;
/// LoadLibrary16's: load a 16-bit DLL for the process.
pub const LOAD: u8 = 2;
/// WOW32's WOWCallback16 and WOWCallback16Ex: a call of a 16-bit
/// function with arguments from a buffer, which gives back DX:AX.
pub const CALLBACK: u8 = 3;
pub const CALLBACK_EX: u8 = 4;
/// FT_Thunk's: a call as QT_Thunk's, whose pointers the mask in
/// `Request::data32` names were mapped, and are let go when it returns.
pub const FT_CALL: u8 = 5;
/// UTRegister's (universal.rs): load a 16-bit DLL and call its UTInit.
pub const UT_REGISTER: u8 = 6;
/// ThunkInitLS's: load a 16-bit DLL and look up its thunk data.
pub const INIT_LS: u8 = 7;
/// A keyboard hook on the built-in desktop's Win16 client.
const DESKTOP_KEYBOARD: u8 = 8;

/// The desktop has a client task but no Win32 caller.
const DESKTOP_CLIENT_PID: u32 = 0;

/// The W32 save-state version that added 16-bit code's calls of 32-bit
/// code (`Link::joined`, `State::backs`) and the windows of selectors
/// based at a Win32 process's memory (`Alias::based`).
pub const SL_SAVED: u16 = 126;

/// The W32 version that records what still uses a Win32 alias window.
pub const ALIAS_USERS_SAVED: u16 = 152;

/// The bytes of a thunk block's header: magic and checksum.
const HEADER: usize = 8;
/// What ThunkConnect32 reads of the 32-bit thunk data.
const DATA32: usize = 0x24;
/// The bytes the thunk compiler's 32-bit thunks keep between their
/// frame pointer and the arguments they push for QT_Thunk.
const QT_FRAME: u32 = 0x40;

/// A Win32 process that calls 16-bit code, and its task in the Win16
/// process, which runs the calls.
#[derive(Clone, Debug, Default)]
pub struct Client {
    /// A Win32 process or DESKTOP_CLIENT_PID.
    pub pid: u32,
    /// The task's thread.
    pub tid: u32,
    /// The 16-bit DLLs its ThunkConnect32s, ThunkInitLSs and
    /// LoadLibrary16s loaded, a reference for each call, which go at a
    /// FreeLibrary16 or when it ends.
    pub modules: Vec<u16>,
    /// The requests waiting, and the one the task runs.
    pub queue: Vec<Request>,
    pub current: Option<Request>,
}

/// A Win32 thread's request: a call of a 16-bit function (`CALL` from
/// QT_Thunk, `CALLBACK` and `CALLBACK_EX` from WOW32 and the Universal
/// Thunks), a ThunkConnect32 (`CONNECT`), a LoadLibrary16 (`LOAD`), a
/// UTRegister (`UT_REGISTER`) or a ThunkInitLS (`INIT_LS`). The thread
/// waits until it is done.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub kind: u8,
    pub tid: u32,
    /// The calls: the function, the registers it gets, the arguments'
    /// bytes; the 16-bit SP below the arguments, once the call is made.
    /// CALL: where the Win32 thread goes on, too (`regs.eip` and its
    /// stack above the arguments). The WOW32 calls go on from their
    /// function's stub, which takes their arguments off.
    pub target: u32,
    pub regs: Context,
    pub args: Vec<u8>,
    pub sp: u32,
    /// CONNECT: the 32-bit thunk data, the names of the 16-bit DLL and
    /// its thunk data and the directory to look for it in, and the
    /// module loaded; for SL01 thunk data, `target` is where its table
    /// of 32-bit targets is (`thunk_connect32`). LOAD: the DLL's name, an
    /// empty one and the directory, and the module loaded. CALLBACK_EX:
    /// where DX:AX goes, or 0. FT_CALL: the mask of the arguments mapped.
    /// UT_REGISTER: where the thunk's address goes, the names of the DLL,
    /// an empty one, the directory, UTInit (empty for none) and UTProc,
    /// and the module loaded. INIT_LS: where the thunk's address goes,
    /// and the names and the module as CONNECT has them.
    pub data32: u32,
    pub names: Vec<String>,
    pub module: u16,
    /// UT_REGISTER: the Win32 DLL's handle and the buffer's address
    /// (universal.rs).
    pub held: crate::savestate::Since<{ super::universal::UT_SAVED }, Vec<u32>>,
}

/// A window of the process `owner`'s address space mapping the pages
/// at `address` of the process `source`: `pages` of them from `window`.
/// A MapLS alias has the Win16 selector `selector`. A `based` one is the
/// window of a selector whose base 16-bit code set to `address`
/// (`based_window`), and the selector isn't the alias's to free. A
/// window into the Win16 process has no selector of its own.
#[derive(Clone, Debug, Default)]
pub struct Alias {
    pub owner: u32,
    pub source: u32,
    pub window: u32,
    pub pages: u32,
    pub address: u32,
    pub selector: u16,
    pub based: crate::savestate::Since<SL_SAVED, bool>,
    /// Old, untracked windows might have been returned by MapSL and
    /// stay until the process exits, just as on the build that made
    /// them. Windows in the Win16 process don't use this field.
    users: crate::savestate::Since<ALIAS_USERS_SAVED, Option<AliasUsers>>,
}

#[derive(Clone, Debug, Default)]
struct AliasUsers {
    /// MapSL returned a pointer with no known allocation lifetime.
    flat: bool,
    /// Bases of global heap allocations referred to by flat pointers.
    blocks: Vec<u32>,
    /// Selectors of the owning Win32 process that base here.
    selectors: Vec<u16>,
}

impl AliasUsers {
    fn is_empty(&self) -> bool {
        !self.flat && self.blocks.is_empty() && self.selectors.is_empty()
    }
}

#[derive(Clone, Copy)]
enum AliasUse {
    Flat,
    Block(u32),
    Selector(u16),
}

/// A 16-bit to 32-bit thunk's data ThunkConnect16 joined: the 16-bit
/// block's address, and the Win32 processes whose ThunkConnect32 joined
/// it, with the address of the table of targets in each: (process id,
/// table).
#[derive(Clone, Debug, Default)]
pub struct Link {
    pub data16: u32,
    pub joined: crate::savestate::Since<SL_SAVED, Vec<(u32, u32)>>,
}

/// A call of 16-bit code's of a 32-bit target (`call_target`): the
/// client task whose 16-bit code made it (its thread, 0 once it ended)
/// waits in Win16Serve, and the Win32 thread `tid` of the process `pid`,
/// which waited for the client's `request`, runs the target. `ctx` is
/// that thread's context as it waited, which it waits with again once
/// the target returns, and the client goes on with the request. `done`
/// once the target returned, with DX:AX `value`; `error` is the value
/// the 16-bit code gets if the thread ends first.
#[derive(Clone, Debug, Default)]
pub struct Back {
    pub client: u32,
    pub pid: u32,
    pub tid: u32,
    pub request: Request,
    pub ctx: Context,
    pub error: u32,
    pub done: bool,
    pub value: u32,
}

/// Run `f` with the process `pid`'s memory and the bus.
pub(super) fn with_memory<T>(
    cpu: &mut Cpu,
    pid: u32,
    f: impl FnOnce(&mut crate::win32::memory::Memory, &mut crate::bus::Bus) -> T,
) -> Option<T> {
    super::with_win16(cpu, pid, |p, bus| f(&mut p.memory, bus))
}

/// `len` bytes at `at` of the process `pid`, if they are there.
fn read(cpu: &mut Cpu, pid: u32, at: u32, len: usize) -> Option<Vec<u8>> {
    with_memory(cpu, pid, |m, bus| {
        crate::win32::loader::peek(bus, m, at, len)
    })
    .flatten()
}

/// Write `data` at `at` of the process `pid`. False where a page isn't
/// there.
pub(super) fn write(cpu: &mut Cpu, pid: u32, at: u32, data: &[u8]) -> bool {
    with_memory(cpu, pid, |m, bus| m.write(bus, at, data))
        .flatten()
        .is_some()
}

/// The running process's id.
pub(super) fn running_pid(cpu: &Cpu) -> u32 {
    crate::win32::running(cpu).map_or(0, |p| p.id)
}

/// The Win16 process, made if there is none, for the running Win32
/// process's calls: its id, or None when it can't be made.
fn ensure_win16(cpu: &mut Cpu) -> Option<u32> {
    let environment = crate::win32::running(cpu)?.environment.clone();
    if let Err(message) = super::task::ensure_process(cpu, environment) {
        cpu.bus.log_string(&format!("[W16] {}", message));
        return None;
    }
    Some(cpu.bus.win32.win16.pid)
}

// Aliases.

/// Map the pages that hold `len` bytes at `address` of the process
/// `source` into a new window of the process `owner`: where `address`
/// is in it. Pages that aren't there stay out of the window.
fn alias(
    cpu: &mut Cpu,
    source: u32,
    address: u32,
    len: u32,
    owner: u32,
    selector: u16,
) -> Option<u32> {
    let first = address & !(PAGE - 1);
    let end = (address as u64 + len.max(1) as u64).min(1 << 32);
    let pages = (end - first as u64).div_ceil(PAGE as u64) as u32;
    // A page in the page file gets its physical page, and none of them
    // goes out to the page file while the window maps it too.
    let entries = with_memory(cpu, source, |m, bus| {
        (0..pages)
            .map(|i| {
                let lin = first.wrapping_add(i * PAGE);
                crate::win32::memory::pin(bus, m.cr3, lin);
                m.entry(bus, lin).filter(|e| e & PRESENT != 0)
            })
            .collect::<Vec<_>>()
    })?;
    let window = with_memory(cpu, owner, |m, bus| {
        let window = m.reserve(None, pages * PAGE, SHARED, SYSTEM)?;
        for (i, entry) in entries.iter().enumerate() {
            if let Some(e) = entry
                && m.map(bus, window + i as u32 * PAGE, *e, e & WRITABLE | USER).is_none()
            {
                for (j, prior) in entries[..i].iter().enumerate() {
                    if prior.is_some() {
                        m.take_entry(bus, window + j as u32 * PAGE);
                    }
                }
                m.unreserve(window);
                return None;
            }
        }
        Some(window)
    })
    .flatten();
    let Some(window) = window else {
        unpin_pages(cpu, source, first, pages);
        return None;
    };
    cpu.tlb.flush();
    cpu.bus.win32.win16.aliases.push(Alias {
        owner,
        source,
        window,
        pages,
        address,
        selector,
        based: Default::default(),
        users: Default::default(),
    });
    Some(window + (address & (PAGE - 1)))
}

/// Take the alias `i` away: its window's pages go out of its owner's page
/// tables, the pages staying their source's, and its selector, if it
/// has one, is free again. The pin it took (`alias`, `refresh`) goes
/// from each page the window maps and its source still has there; a page
/// the source committed after the window last looked has no pin of its,
/// and may have another alias's. A MapLS of the Win16 process's own
/// memory has no window, only its selector (`map_ls_from`).
fn unalias(cpu: &mut Cpu, i: usize) {
    let a = cpu.bus.win32.win16.aliases.remove(i);
    let selector = if *a.based { 0 } else { a.selector };
    if a.pages == 0 {
        if a.selector != 0 {
            free_selector(cpu, a.selector);
        }
        return;
    }
    let mapped: Vec<(u32, u32)> = with_memory(cpu, a.owner, |m, bus| {
        let mut mapped = Vec::new();
        for page in 0..a.pages {
            let at = a.window + page * PAGE;
            if let Some(e) = m.take_entry(bus, at).filter(|e| e & PRESENT != 0) {
                mapped.push((page, e));
            }
        }
        m.unreserve(a.window);
        mapped
    })
    .unwrap_or_default();
    let first = a.address & !(PAGE - 1);
    with_memory(cpu, a.source, |m, bus| {
        for (page, entry) in mapped {
            let lin = first.wrapping_add(page * PAGE);
            let now = m.entry(bus, lin);
            if now.is_some_and(|e| e & PRESENT != 0 && (e ^ entry) & !(PAGE - 1) == 0) {
                crate::win32::memory::unpin(bus, m.cr3, lin);
            }
            pass_dirty(m, bus, lin, entry);
        }
    });
    cpu.tlb.flush();
    if selector != 0 {
        free_selector(cpu, selector);
    }
}

/// A window's entry for the page at `lin` of the process `m` goes: if
/// 16-bit code wrote the page through it, which set the dirty bit of that
/// entry only, the page's own entry gets it, also one that the process
/// has since made read-only or PAGE_NOACCESS.
fn pass_dirty(m: &crate::win32::memory::Memory, bus: &mut crate::bus::Bus, lin: u32, entry: u32) {
    use crate::win32::memory::DIRTY;
    if entry & PRESENT != 0 && entry & DIRTY != 0 {
        m.note_written(bus, lin, entry & !(PAGE - 1));
    }
}

/// Where the windows (`alias`) that cover the page at `lin` of the
/// process `pid` map it: the process whose page tables have the window,
/// and the address there. 16-bit code can write there, without the page's
/// own entry saying so.
pub fn windows_of(
    win16: &super::State,
    pid: u32,
    lin: u32,
) -> impl Iterator<Item = (u32, u32)> + '_ {
    win16.aliases.iter().filter_map(move |a| {
        let offset = lin.wrapping_sub(a.address & !(PAGE - 1));
        (a.source == pid && offset / PAGE < a.pages).then(|| (a.owner, a.window + offset))
    })
}

/// The `pages` pages from `first` of the process `source`, which an
/// alias pinned (`memory::pin`), can go out to the page file again once
/// no other alias maps them.
fn unpin_pages(cpu: &mut Cpu, source: u32, first: u32, pages: u32) {
    with_memory(cpu, source, |m, bus| {
        for i in 0..pages {
            crate::win32::memory::unpin(bus, m.cr3, first.wrapping_add(i * PAGE));
        }
    });
}

/// Free the Win16 selector `sel`: its descriptor is 0, and the segment
/// registers that hold it are zeroed (`ldt::write`), as FreeSelector
/// does.
fn free_selector(cpu: &mut Cpu, sel: u16) {
    if let Some(system) = super::win16_ref(cpu).map(|p| p.system) {
        ldt::write(cpu, system, sel, 0);
    }
    cpu.bus.win32.win16.ldt.free(sel, 1);
}

// Selectors based at a Win32 process's memory.

/// The base the Win16 selector `sel`, of `limit + 1` bytes, gets when
/// 16-bit code sets its base to `base` (SetSelectorBase, INT 31h 0007h):
/// for a client task running a Win32 process's request, an address of
/// that process's private memory where the Win16 process has no
/// committed page is a new window of the Win16 process's that maps the
/// process's pages there, to the end of its region at `base`, as Windows
/// 9x's one address space lets the 16-bit code reach them. Anything else
/// stays `base`. Where the Win16 process has committed pages too, it
/// says so in the log: the two processes' private memory can share
/// addresses here, where on Windows 9x the Win16 heap is in the shared
/// arena.
pub(super) fn based_window(cpu: &mut Cpu, sel: u16, base: u32, limit: u32) -> u32 {
    let pid = served_pid(cpu);
    window_in(cpu, pid, sel, base, limit)
}

/// `based_window` for the memory of the process `pid`. A new limit
/// (`dpmi::set_limit`) makes the window again in the process the old one
/// mapped, whichever task sets it.
pub(super) fn window_in(cpu: &mut Cpu, pid: u32, sel: u16, base: u32, limit: u32) -> u32 {
    let win16 = cpu.bus.win32.win16.pid;
    if pid == win16 || base >= SHARED {
        return base;
    }
    let Some(end) = with_memory(cpu, pid, |m, _| m.region(base).map(|r| r.end())).flatten() else {
        return base;
    };
    let len = (limit as u64 + 1).min((end - base) as u64) as u32;
    let first = base & !(PAGE - 1);
    let last = base + (len - 1);
    let shared = with_memory(cpu, win16, |m, bus| {
        (first..=last).step_by(PAGE as usize).any(|lin| {
            m.entry(bus, lin)
                .is_some_and(|e| e & PRESENT != 0 || crate::win32::memory::is_paged(e))
        })
    })
    .unwrap_or(false);
    if shared {
        cpu.bus.log_string(&format!(
            "[W16] Selector {:04X} based at {:08X}: an address that is both \
             the Win16 process's and process {:X}'s, which stays the Win16 \
             process's",
            sel, base, pid
        ));
        return base;
    }
    let Some(at) = alias(cpu, pid, base, len, win16, sel) else {
        return base;
    };
    if let Some(a) = cpu.bus.win32.win16.aliases.last_mut() {
        *a.based = true;
    }
    at
}

/// The place in `State::aliases` of a window of the Win16 selector `sel`
/// (`based_window`).
fn window_of(cpu: &Cpu, sel: u16) -> Option<usize> {
    let win16 = &cpu.bus.win32.win16;
    win16
        .aliases
        .iter()
        .position(|a| *a.based && a.selector | 3 == sel | 3 && a.owner == win16.pid)
}

/// Whether the selector still has the address recorded by the alias.
/// A descriptor can be rebased while its old MapLS record remains. One
/// that isn't present counts too: AllocSelector(0)'s gets its base and
/// limit before its access rights. A freed one is 0, no alias's address.
fn in_use(cpu: &Cpu, a: &Alias) -> bool {
    let at = if a.pages == 0 {
        a.address
    } else {
        a.window + (a.address & (PAGE - 1))
    };
    super::win16_ref(cpu).is_some_and(|p| ldt::base_of(ldt::read(cpu, p.system, a.selector)) == at)
}

/// The base 16-bit code set for the Win16 selector `sel`, if the
/// selector's base is a window of it (`based_window`).
pub(super) fn set_base_of(cpu: &Cpu, sel: u16) -> Option<u32> {
    let win16 = &cpu.bus.win32.win16;
    let ours = |a: &&Alias| *a.based && a.selector | 3 == sel | 3 && a.owner == win16.pid;
    win16
        .aliases
        .iter()
        .filter(ours)
        .find(|a| in_use(cpu, a))
        .map(|a| a.address)
}

/// The Win16 selector `sel`'s windows, if it has any, go: its base or
/// limit changes, or it is freed. The base 16-bit code set for it and
/// the process whose memory the window mapped, if its base is a window.
pub(super) fn unbase(cpu: &mut Cpu, sel: u16) -> Option<(u32, u32)> {
    let mut set = None;
    while let Some(i) = window_of(cpu, sel) {
        let a = &cpu.bus.win32.win16.aliases[i];
        if in_use(cpu, a) {
            set = Some((a.address, a.source));
        }
        unalias(cpu, i);
    }
    set
}

/// Find or make the Win32 window of a range of Win16 bytes and record
/// its new user. Return both the translated address and the window's
/// page-aligned beginning. A selector and a flat pointer to the same
/// range can share a single window and pin.
fn alias_for(
    cpu: &mut Cpu,
    owner: u32,
    address: u32,
    len: u32,
    user: AliasUse,
) -> Option<(u32, u32)> {
    let source = cpu.bus.win32.win16.pid;
    let existing = cpu.bus.win32.win16.aliases.iter().enumerate().find_map(|(i, a)| {
        let first = a.address & !(PAGE - 1);
        let end = first as u64 + (a.pages * PAGE) as u64;
        (a.owner == owner
            && a.source == source
            && a.selector == 0
            && address >= first
            && address as u64 + len as u64 <= end)
            .then(|| (i, a.window + (address - first)))
    });
    let (i, at) = match existing {
        Some(pair) => pair,
        None => {
            let at = alias(cpu, source, address, len, owner, 0)?;
            let aliases = &mut cpu.bus.win32.win16.aliases;
            let i = aliases.len() - 1;
            *aliases[i].users = Some(AliasUsers::default());
            (i, at)
        }
    };
    let a = &mut cpu.bus.win32.win16.aliases[i];
    if let Some(users) = a.users.as_mut() {
        match user {
            AliasUse::Flat => users.flat = true,
            AliasUse::Block(base) if !users.blocks.contains(&base) => users.blocks.push(base),
            AliasUse::Selector(sel) if !users.selectors.contains(&sel) => users.selectors.push(sel),
            _ => {}
        }
    }
    Some((at, a.window))
}

/// Remove a user from each applicable alias, returning an unused
/// window's reservation and its pins to their respective processes.
fn release_users(cpu: &mut Cpu, mut release: impl FnMut(&Alias, &mut AliasUsers)) {
    for i in (0..cpu.bus.win32.win16.aliases.len()).rev() {
        let a = &mut cpu.bus.win32.win16.aliases[i];
        let Some(mut users) = a.users.take() else {
            continue;
        };
        release(a, &mut users);
        if users.is_empty() {
            unalias(cpu, i);
        } else {
            *a.users = Some(users);
        }
    }
}

/// A global heap allocation is gone (or moved). MapSL pointers to it
/// are no longer valid, but another allocation may share the same page.
pub(super) fn release_block(cpu: &mut Cpu, base: u32) {
    release_users(cpu, |_, users| users.blocks.retain(|&b| b != base));
}

fn release_selector(cpu: &mut Cpu, pid: u32, sel: u16, keep: Option<u32>) {
    release_users(cpu, |a, users| {
        if a.owner == pid && Some(a.window) != keep {
            users.selectors.retain(|&s| s != sel);
        }
    });
}

/// A new Win32 TIB can take an LDT entry that held a shared Win16
/// selector. Keep its window if the running thread still has that
/// selector cached. Installing a TIB doesn't reload the registers, and
/// the thread can still use the old base until it reloads them.
pub(crate) fn replace_shared_selector(cpu: &mut Cpu, system: u32, sel: u16) {
    let win16 = cpu.bus.win32.win16.pid;
    if win16 == 0 || ldt::index(sel) < ldt::FIRST {
        return;
    }
    let Some(pid) = cpu
        .bus
        .win32
        .processes
        .iter()
        .find_map(|p| (p.system == system && p.id != win16).then_some(p.id))
    else {
        return;
    };
    if cpu.pe()
        && !cpu.v86()
        && crate::win32::running(cpu).is_some_and(|p| p.id == pid)
        && Seg::ALL
            .iter()
            .any(|&seg| cpu.seg_cache(seg).selector | 3 == sel | 3)
    {
        return;
    }
    release_selector(cpu, pid, sel | 7, None);
}

/// The windows of the aliases of the process `source`'s memory whose
/// selectors are `sels` map what it has now, as a selector of Windows
/// 95's one address space sees the memory as it is: a page committed
/// since a window was made comes in, one decommitted since goes out, and
/// one committed again at another physical page is mapped anew. For
/// selectors that live on (universal.rs), whose windows would otherwise
/// keep a physical page the pool gave back and handed to someone else.
/// Each process's memory is taken out once for all of them.
pub(super) fn refresh(cpu: &mut Cpu, source: u32, sels: &[u16]) {
    use crate::win32::memory::{is_pageable, pin};
    let owner = cpu.bus.win32.win16.pid;
    let aliases: Vec<Alias> = cpu
        .bus
        .win32
        .win16
        .aliases
        .iter()
        .filter(|a| {
            a.owner == owner
                && a.source == source
                && a.selector != 0
                && sels.iter().any(|&s| s | 3 == a.selector | 3)
        })
        .cloned()
        .collect();
    if aliases.is_empty() {
        return;
    }
    let windows: Vec<Vec<u32>> = with_memory(cpu, owner, |m, bus| {
        aliases
            .iter()
            .map(|a| {
                (0..a.pages)
                    .map(|i| m.entry(bus, a.window + i * PAGE).unwrap_or(0))
                    .collect()
            })
            .collect()
    })
    .unwrap_or_default();
    // Each window page whose entry changes: the source's entry it maps
    // now, or None for a page the source no longer has. A decommitted
    // page lost its pin with its physical page, so a page the window maps
    // anew, or one committed again at the same physical page, is pinned
    // again; a page the window still maps keeps the pin it has. The dirty
    // bit of an entry that changes goes to the page's own (`pass_dirty`).
    let changes: Vec<(u32, Option<u32>)> = with_memory(cpu, source, |m, bus| {
        let mut changes = Vec::new();
        for (a, window) in aliases.iter().zip(&windows) {
            let first = a.address & !(PAGE - 1);
            for (i, &old) in (0u32..).zip(window) {
                let lin = first.wrapping_add(i * PAGE);
                let at = a.window + i * PAGE;
                let mapped = old & PRESENT != 0;
                let now = m.entry(bus, lin).filter(|e| e & PRESENT != 0);
                if let Some(e) = now.filter(|e| mapped && (e ^ old) & !(PAGE - 1) == 0) {
                    if is_pageable(bus, m.cr3, lin) {
                        pin(bus, m.cr3, lin);
                    }
                    if (e ^ old) & WRITABLE != 0 {
                        pass_dirty(m, bus, lin, old);
                        changes.push((at, Some(e)));
                    }
                    continue;
                }
                pass_dirty(m, bus, lin, old);
                pin(bus, m.cr3, lin);
                match m.entry(bus, lin).filter(|e| e & PRESENT != 0) {
                    Some(e) => changes.push((at, Some(e))),
                    None if mapped => changes.push((at, None)),
                    None => {}
                }
            }
        }
        changes
    })
    .unwrap_or_default();
    if changes.is_empty() {
        return;
    }
    with_memory(cpu, owner, |m, bus| {
        for (at, e) in changes {
            match e {
                Some(e) => m.map(bus, at, e, e & WRITABLE | USER),
                None => m.set_entry(bus, at, 0),
            };
        }
    });
    cpu.tlb.flush();
}

/// MapLS: a 16:16 pointer to `ptr` of the running process, its selector
/// a new one of the Win16 process's LDT covering 64 KB from there. A
/// value below 64 KB is no pointer and comes back as it is.
pub fn map_ls(cpu: &mut Cpu, ptr: u32) -> u32 {
    let pid = running_pid(cpu);
    map_ls_from(cpu, pid, ptr)
}

/// MapLS of `ptr` of the process `pid`, which needn't be the running
/// one.
pub(super) fn map_ls_from(cpu: &mut Cpu, pid: u32, ptr: u32) -> u32 {
    if ptr >> 16 == 0 {
        return ptr;
    }
    let Some(win16) = ensure_win16(cpu) else {
        return 0;
    };
    let Some(sel) = cpu.bus.win32.win16.ldt.alloc(1) else {
        return 0;
    };
    let base = if pid == win16 {
        // The Win16 process's own memory needs no window, but UnMapLS
        // finds the selector to free among the aliases.
        cpu.bus.win32.win16.aliases.push(Alias {
            owner: win16,
            source: win16,
            address: ptr,
            selector: sel,
            ..Alias::default()
        });
        Some(ptr)
    } else {
        alias(cpu, pid, ptr, 0x1_0000, win16, sel)
    };
    let Some(base) = base else {
        cpu.bus.win32.win16.ldt.free(sel, 1);
        return 0;
    };
    let system = super::win16(cpu).system;
    ldt::write(
        cpu,
        system,
        sel,
        ldt::segment(base, 0xFFFF, ldt::ACCESS_DATA),
    );
    (sel as u32) << 16
}

/// Tiled selectors, as Windows gives a huge block, for the `len` bytes at
/// `start` of the process `pid`: the first of `ldt::tiles(len)`
/// selectors `AHINCR` apart, each for the rest of the bytes from its
/// 64 KB, or None when the LDT has no run of them free. One alias maps
/// them all and has the first selector; the others are the caller's to
/// free (`free_tiles`) when the alias goes.
pub(super) fn map_tiles_from(cpu: &mut Cpu, pid: u32, start: u32, len: u32) -> Option<u16> {
    let win16 = ensure_win16(cpu)?;
    let sel = cpu.bus.win32.win16.ldt.alloc(ldt::tiles(len))?;
    let base = if pid == win16 {
        Some(start)
    } else {
        alias(cpu, pid, start, len, win16, sel)
    };
    let Some(base) = base else {
        cpu.bus.win32.win16.ldt.free(sel, ldt::tiles(len));
        return None;
    };
    let system = super::win16(cpu).system;
    ldt::set_block(cpu, system, sel, base, len, ldt::ACCESS_DATA, false);
    Some(sel)
}

/// Free the selectors after the first of the tiles `map_tiles_from`
/// made from `sel` for `len` bytes; the first goes with its alias.
pub(super) fn free_tiles(cpu: &mut Cpu, sel: u16, len: u32) {
    for i in 1..ldt::tiles(len) {
        free_selector(cpu, sel + i * ldt::AHINCR);
    }
}

/// UnMapLS: the selector of a 16:16 pointer MapLS made is free again. A
/// window of a selector 16-bit code based (`based_window`) isn't
/// MapLS's, and stays.
pub fn unmap_ls(cpu: &mut Cpu, segptr: u32) {
    let sel = (segptr >> 16) as u16;
    if sel == 0 {
        return;
    }
    let mapped = |a: &Alias| a.selector != 0 && !*a.based && a.selector | 3 == sel | 3;
    if let Some(i) = cpu.bus.win32.win16.aliases.iter().position(mapped) {
        unalias(cpu, i);
    }
}

/// MapSL: the running process's flat address of the 16:16 pointer
/// `segptr`, 0 if its selector isn't there.
pub fn map_sl(cpu: &mut Cpu, segptr: u32) -> u32 {
    let pid = running_pid(cpu);
    map_sl_for(cpu, pid, segptr)
}

/// MapSL for the process `pid`, which needn't be the running one: its
/// flat address of `segptr`.
pub(super) fn map_sl_for(cpu: &mut Cpu, pid: u32, segptr: u32) -> u32 {
    let sel = (segptr >> 16) as u16;
    let offset = segptr & 0xFFFF;
    if sel == 0 {
        return 0;
    }
    if let Some(base) = base_in(cpu, pid, sel) {
        return base.wrapping_add(offset);
    }
    let win16 = cpu.bus.win32.win16.pid;
    let Some((base, limit, _)) = super::selector_base(cpu, sel) else {
        return 0;
    };
    if pid == win16 {
        return base.wrapping_add(offset);
    }
    let len = limit.saturating_add(1);
    let heap = &cpu.bus.win32.win16.heap;
    let block = if offset < len {
        heap.containing_block(base, len).or_else(|| {
            let (block, exact) = super::global::heap_tile(cpu, sel, base, limit)?;
            (offset < exact && heap.containing_block(base, exact) == Some(block)).then_some(block)
        })
    } else {
        None
    };
    let user = block.map_or(AliasUse::Flat, AliasUse::Block);
    alias_for(cpu, pid, base, len, user).map_or(0, |(at, _)| at.wrapping_add(offset))
}

/// The original address of a selector whose window still maps `pid`'s
/// own memory.
fn base_in(cpu: &Cpu, pid: u32, sel: u16) -> Option<u32> {
    let win16 = &cpu.bus.win32.win16;
    win16.aliases.iter().find_map(|a| {
        (a.owner == win16.pid
            && a.selector != 0
            && a.selector | 3 == sel | 3
            && a.source == pid
            && in_use(cpu, a))
        .then_some(a.address)
    })
}

// Win16 selectors in Win32 processes.

/// Code of the running Win32 process loaded the Win16 selector `sel`
/// into a segment register, and its #GP named the selector, as the
/// process's own LDT has nothing there. Windows 9x has one LDT for every
/// process, so the 16-bit selectors a thunk hands to 32-bit code work
/// there: SciTech's PMPRO32.DLL (WinQuake) copies to the block its 16-bit
/// half got from GlobalDOSAlloc through that block's selector (#3410).
/// The process's LDT gets the Win16 process's descriptor
/// (`shared_desc`), and `reshare` keeps it the same from then on. True
/// when the instruction can run again.
pub fn share_selector(cpu: &mut Cpu, sel: u16) -> bool {
    let sel = sel | 7;
    let win16 = cpu.bus.win32.win16.pid;
    let Some(p) = crate::win32::running(cpu) else {
        return false;
    };
    let (pid, system, own) = (p.id, p.system, owns_entry(p, sel));
    if win16 == 0 || pid == win16 || own || !cpu.bus.win32.win16.ldt.is_allocated(sel) {
        return false;
    }
    // A descriptor there already isn't missing: the #GP has another cause.
    if ldt::read(cpu, system, sel) != 0 {
        return false;
    }
    let Some((desc, _)) = shared_desc(cpu, pid, sel) else {
        return false;
    };
    ldt::write_desc(cpu, system, sel, desc);
    true
}

/// Whether the Win32 process `p` has its own descriptor at `sel`'s place
/// in its LDT: the TIB selector of one of its threads, which run on past
/// `ldt::FIRST` once it has more than 88 of them.
fn owns_entry(p: &crate::win32::Process, sel: u16) -> bool {
    p.threads.iter().any(|t| t.selector | 7 == sel | 7)
}

/// The descriptor the process `pid` gets for the Win16 selector `sel`:
/// the Win16 process's, its base where the process sees the same bytes.
/// User pages in the first megabyte are at the same addresses in both.
/// A bounded data segment covering BIOS data needs a window because
/// those low pages are supervisor-only at their original linear
/// addresses. A flat segment still keeps its base at zero. Other
/// segments use a window too, the shared arena included, as the Win16
/// process has its own page tables. A selector whose window still
/// maps the process's own memory uses that memory's base. The window,
/// if used, is also returned.
/// None when the selector isn't present, or when no window of its size
/// fits in the process: its load then faults as before.
fn shared_desc(cpu: &mut Cpu, pid: u32, sel: u16) -> Option<(u64, Option<u32>)> {
    let system = super::win16_ref(cpu)?.system;
    let desc = ldt::read(cpu, system, sel);
    if desc & 1 << 47 == 0 {
        return None;
    }
    let (base, limit) = (ldt::base_of(desc), ldt::limit_of(desc));
    let low = (base as u64 + limit as u64) < 0x10_0000;
    // The limit describes the end only for an expand-up segment.
    let data_up = (desc >> 40) & 0x1C == 0x10;
    let guarded = low && data_up && base < FIRST_USER_PAGE * PAGE;
    let (at, window) = if !guarded && (low || base == 0) {
        (base, None)
    } else if let Some(base) = base_in(cpu, pid, sel) {
        (base, None)
    } else {
        let sel = sel | 7;
        let (at, window) =
            alias_for(cpu, pid, base, limit.saturating_add(1), AliasUse::Selector(sel))?;
        (at, Some(window))
    };
    let rest = desc & !(0xFFFF_0000 | 0xFF << 32 | 0xFF << 56);
    let at = at as u64;
    let translated = rest | (at & 0xFFFF) << 16 | (at >> 16 & 0xFF) << 32 | (at >> 24) << 56;
    Some((translated, window))
}

/// The Win16 selector `sel`'s descriptor changed (`ldt::write_desc`): the
/// Win32 processes that were given it (`share_selector`) get the new one,
/// or none once it is freed, as all of them see Windows 9x's one LDT
/// change. A process loads it again from its LDT when its thread runs
/// next (`system::load_context`). A process's own descriptor there (a
/// thread's TIB, `owns_entry`) stays.
pub(super) fn reshare(cpu: &mut Cpu, sel: u16) {
    let sel = sel | 7;
    let win16 = cpu.bus.win32.win16.pid;
    let processes: Vec<(u32, u32)> = cpu
        .bus
        .win32
        .processes
        .iter()
        .filter(|p| p.id != win16 && p.system != 0 && !owns_entry(p, sel))
        .map(|p| (p.id, p.system))
        .collect();
    for (pid, system) in processes {
        if ldt::read(cpu, system, sel) == 0 {
            continue;
        }
        let allocated = cpu.bus.win32.win16.ldt.is_allocated(sel);
        let next = if allocated {
            shared_desc(cpu, pid, sel)
        } else {
            None
        };
        let keep = next.and_then(|(_, window)| window);
        release_selector(cpu, pid, sel, keep);
        // If a window wouldn't fit while the old one was still there,
        // try again once its now-unused reservation may be free.
        let next = if next.is_none() && allocated {
            shared_desc(cpu, pid, sel)
        } else {
            next
        };
        let desc = next.map_or(0, |(desc, _)| desc);
        ldt::write_desc(cpu, system, sel, desc);
    }
}

// KERNEL32's functions.

/// ThunkConnect32(thunk data, 16-bit thunk data's name, 16-bit DLL,
/// 32-bit DLL, module, reason): at DLL_PROCESS_ATTACH, load the 16-bit
/// DLL and join the two thunk data blocks. The calling thread waits
/// while the Win16 side loads; it gets 1, or 0 when the two don't join.
pub fn thunk_connect32(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (data32, name_at, dll16_at, reason) = (args[0], args[1], args[2], args[5]);
    if reason == 0 {
        detach(cpu, data32);
    }
    if reason != 1 {
        return Some(1);
    }
    let magic = guest_bytes(cpu, data32, 4);
    if magic != b"LS01" && magic != b"SL01" {
        cpu.bus
            .log_string("[W16] ThunkConnect32: thunk data with an unknown magic");
        return Some(0);
    }
    let dll16 = guest_string(cpu, dll16_at);
    let name16 = guest_string(cpu, name_at);
    // Windows 98 reads target N of a 16-bit to 32-bit thunk at the name
    // plus the DWORD at the block's +20h, plus 4N: the thunk compiler's
    // table of targets is before the name, which is in its code.
    let table = if magic == b"SL01" {
        name_at.wrapping_add(cpu.bus.guest_read_32(data32.wrapping_add(0x20)))
    } else {
        0
    };
    let pid = running_pid(cpu);
    // The 16-bit DLL is looked for beside the 32-bit DLL that has the
    // thunk data, as well as where LoadLibrary looks.
    let dir = crate::win32::running(cpu)
        .and_then(|p| {
            p.modules
                .iter()
                .find(|m| data32.wrapping_sub(m.base) < m.size)
                .map(|m| crate::win32::loader::directory_of(&m.path))
        })
        .unwrap_or_default();
    let Some(tid) = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map(|t| t.id)
    else {
        return Some(0);
    };
    if ensure_client(cpu, pid).is_none() {
        return Some(0);
    }
    post(
        cpu,
        pid,
        Request {
            kind: CONNECT,
            tid,
            target: table,
            data32,
            names: vec![dll16, name16, dir],
            ..Request::default()
        },
    );
    None
}

/// ThunkInitLS(thunk, 16-bit thunk data's name, length, 16-bit DLL,
/// 32-bit DLL), ordinal 43: the older thunk compiler's 32-bit to 16-bit
/// thunks, which Windows 95's own DLLs use (its COMDLG32.DLL calls it
/// from its entry point with COMMDLG.DLL and DlgThkConnectionDataLS, and
/// fails to load when it gets 0). The 16-bit DLL is loaded and its thunk
/// data looked up, and the calling thread waits meanwhile. Windows 98
/// SE's returns 0 and leaves the thunk as it was when the DLL can't be
/// loaded, with the last error the load gives (2 for a DLL that isn't
/// there), and when the DLL has no export of that name, with the last
/// error as it was (fixtures/probe-thunkinitls). The built-in 16-bit
/// DLLs have no such thunk data, so the calls through these thunks
/// (Common32ThkLS) aren't here: thunk data that is there fails too, with
/// a line in the log (#3877).
pub fn thunk_init_ls(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (thunk, name_at, dll16_at) = (args[0], args[1], args[3]);
    let dll16 = guest_string(cpu, dll16_at);
    let name16 = guest_string(cpu, name_at);
    let pid = running_pid(cpu);
    // Looked for beside the 32-bit DLL that called it, as ThunkConnect32's
    // 16-bit DLL is.
    let dir = crate::win32::running(cpu)
        .and_then(|p| {
            p.modules
                .iter()
                .find(|m| thunk.wrapping_sub(m.base) < m.size)
                .map(|m| crate::win32::loader::directory_of(&m.path))
        })
        .unwrap_or_default();
    let Some(tid) = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map(|t| t.id)
    else {
        return Some(0);
    };
    if ensure_client(cpu, pid).is_none() {
        return Some(0);
    }
    post(
        cpu,
        pid,
        Request {
            kind: INIT_LS,
            tid,
            data32: thunk,
            names: vec![dll16, name16, dir],
            ..Request::default()
        },
    );
    None
}

/// The ThunkInitLS of the client `c`, whose 16-bit DLL is loaded: 0, as
/// `thunk_init_ls` says, with the reason in the log.
fn init_ls(cpu: &mut Cpu, c: usize) -> u32 {
    let Some(request) = cpu.bus.win32.win16.clients.get(c).and_then(|c| c.current.clone())
    else {
        return 0;
    };
    let (dll, name) = (&request.names[0], &request.names[1]);
    let found = module::ordinal_of(cpu, request.module, name)
        .map(|o| module::entry_point(cpu, request.module, o))
        .is_some_and(|e| e != 0);
    let why = if found {
        "the older thunk compiler's 32-bit to 16-bit thunks aren't supported yet"
    } else {
        "it has no thunk data of that name"
    };
    cpu.bus.log_string(&format!(
        "[W16] ThunkInitLS with {} and {}: {}",
        dll, name, why
    ));
    0
}

/// ThunkConnect32 at DLL_PROCESS_DETACH, with the thunk data `data32`:
/// for SL01 thunk data, the running process's table of targets goes from
/// the thunk data's link, as its 32-bit DLL is unloaded. The 16-bit
/// code's calls fail from then on, as with no ThunkConnect32, where they
/// would otherwise read the table in memory the DLL no longer has.
fn detach(cpu: &mut Cpu, data32: u32) {
    if guest_bytes(cpu, data32, 4) != b"SL01" {
        return;
    }
    let pid = running_pid(cpu);
    // The link's place plus 1, which `connect` wrote there.
    let l = cpu.bus.guest_read_32(data32.wrapping_add(0x0C)) as usize;
    let links = &mut cpu.bus.win32.win16.links;
    if let Some(link) = l.checked_sub(1).and_then(|l| links.get_mut(l)) {
        link.joined.retain(|&(p, _)| p != pid);
    }
}

/// QT_Thunk: call the 16-bit function at EDX with the arguments the
/// caller pushed below its frame's thunk buffer (from ESP above the
/// return address to EBP - 40h). It gets the caller's registers; the
/// caller gets EAX, ECX and EDX back, and its stack without the
/// arguments the function took off.
pub fn qt_thunk(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let esp = cpu.esp();
    let ebp = cpu.ebp();
    let ret = cpu.bus.guest_read_32(esp);
    let from = esp.wrapping_add(4);
    let to = ebp.wrapping_sub(QT_FRAME);
    let len = to.saturating_sub(from).min(0x1000) & !1;
    let args = guest_bytes(cpu, from, len as usize);
    let mut regs = Context::of(cpu);
    regs.eip = ret;
    regs.gpr[ESP] = from;
    let request = Request {
        kind: CALL,
        target: cpu.edx(),
        regs,
        args,
        ..Request::default()
    };
    post_call(cpu, request, "a flat thunk's call with no Win16 side")
}

/// Post the call `request` of a 16-bit function for the running thread,
/// which waits for it. Nothing is posted when reading its arguments found
/// a page missing: the function runs again once the page is there, and a
/// call posted now would run twice. With no Win16 side to run the call,
/// the process ends with the message `what`.
fn post_call(cpu: &mut Cpu, request: Request, what: &str) -> Option<u32> {
    if cpu.bus.guest_faulted() {
        return None;
    }
    let pid = running_pid(cpu);
    let tid = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map(|t| t.id)?;
    if ensure_client(cpu, pid).is_none() {
        crate::win32::fatal(cpu, what, None);
        return None;
    }
    post(cpu, pid, Request { tid, ..request });
    None
}

// The thunk compiler's other 32-bit to 16-bit thunks, for functions
// whose structures it converts: FT_Prolog makes their frame, FT_Thunk
// calls the 16-bit function, and FT_ExitN takes the frame down and
// returns. Each place below is under the frame's EBP, as Windows 98's
// KERNEL32 has them (FT_Prolog at BFF7268Dh).

/// The caller's EBX, ESI, EDI and ECX, which has the thunk's target
/// number in CL and, in CH, the error value's kind in the low two bits
/// and the DWORDs of arguments in the others.
const FT_EBX: u32 = 0x04;
const FT_ESI: u32 = 0x08;
const FT_EDI: u32 = 0x0C;
const FT_ECX: u32 = 0x10;
/// The bit mask of the argument words that hold pointers FT_Thunk is to
/// map, which the thunk sets: bit i is the DWORD at word i.
const FT_MASK: u32 = 0x14;
/// The exception handler frame FT_Prolog puts on the chain.
const FT_SEH: u32 = 0x2C;
/// The caller's EAX, and the 16-bit target (EDX).
const FT_EAX: u32 = 0x30;
const FT_TARGET: u32 = 0x34;
/// The frame's bytes, from EBP down.
const FT_FRAME: u32 = 0x40;

/// FT_Prolog, a register function the thunk's code goes on to with the
/// target's 16:16 address in EDX and its flags in CX: as Windows 98's,
/// the caller's EBP is pushed and EBP is the frame's, the caller's
/// registers are kept in the frame, the mask is 0, and an exception
/// handler frame goes on the chain (`ft_handler`). It returns with ESP
/// 40h below EBP, ESI the return address and EAX the handler frame's
/// address, as Windows 98's does.
pub fn ft_prolog(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ebp = cpu.esp();
    let ret = cpu.bus.guest_read_32(ebp);
    let low = ebp.wrapping_sub(FT_FRAME);
    if cpu.bus.guest_faulted() || !cpu.bus.guest_probe(low, FT_FRAME as usize + 4, true) {
        return None;
    }
    let next = crate::win32::seh::handlers(cpu);
    let handler = crate::win32::kernel32::address_of(cpu, "FlatThunkHandler");
    for (at, value) in [
        (0, cpu.ebp()),
        (FT_EBX, cpu.ebx()),
        (FT_ESI, cpu.esi()),
        (FT_EDI, cpu.edi()),
        (FT_ECX, cpu.ecx()),
        (FT_MASK, 0),
        (FT_SEH, next),
        (FT_SEH - 4, handler),
        (FT_EAX, cpu.eax()),
        (FT_TARGET, cpu.edx()),
    ] {
        cpu.bus.guest_write_32(ebp.wrapping_sub(at), value);
    }
    crate::win32::seh::set_handlers(cpu, ebp.wrapping_sub(FT_SEH));
    cpu.set_eax(ebp.wrapping_sub(FT_SEH));
    cpu.set_ebp(ebp);
    cpu.set_esi(ret);
    cpu.set_esp(low);
    cpu.set_dflag(false);
    cpu.set_eip(ret);
    None
}

/// FT_Thunk, a register function the thunk calls once it has pushed the
/// 16-bit function's arguments below FT_Prolog's frame and set the mask:
/// the arguments from above its return address to the frame are copied
/// to a 16-bit stack, each pointer the mask names mapped as MapLS maps
/// it, and the target is called as QT_Thunk calls it. The caller gets
/// EAX, ECX and EDX back, and its stack without the arguments the
/// function took off; the pointers are let go when it returns.
///
/// Windows 98 runs the function on the 32-bit stack itself, through a
/// selector for it, and makes the pointers 16:16 ones on that selector
/// (at BFF729CBh). The thunk points them at structures it copied to its
/// stack, and a MapLS selector reaches the same memory, so the function
/// reads and writes them as there.
pub fn ft_thunk(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let esp = cpu.esp();
    let ebp = cpu.ebp();
    let ret = cpu.bus.guest_read_32(esp);
    let target = cpu.bus.guest_read_32(ebp.wrapping_sub(FT_TARGET));
    let mask = cpu.bus.guest_read_32(ebp.wrapping_sub(FT_MASK));
    let from = esp.wrapping_add(4);
    let to = ebp.wrapping_sub(FT_FRAME);
    let len = to.saturating_sub(from).min(0x1000) & !1;
    let mut args = guest_bytes(cpu, from, len as usize);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mask = mask_in(mask, args.len());
    for at in mask_words(mask) {
        let ptr = u32::from_le_bytes(args[at..at + 4].try_into().unwrap());
        let segptr = map_ls(cpu, ptr);
        args[at..at + 4].copy_from_slice(&segptr.to_le_bytes());
    }
    let mut regs = Context::of(cpu);
    regs.eip = ret;
    regs.gpr[ESP] = from;
    let request = Request {
        kind: FT_CALL,
        target,
        regs,
        args,
        data32: mask,
        ..Request::default()
    };
    post_call(cpu, request, "a flat thunk's call with no Win16 side")
}

/// The bits of `mask` whose DWORDs are inside `len` bytes of arguments.
fn mask_in(mask: u32, len: usize) -> u32 {
    (0..32)
        .filter(|&i| mask & 1 << i != 0 && 2 * i + 4 <= len)
        .fold(0, |m, i| m | 1 << i)
}

/// The places in the arguments of the DWORDs `mask` names.
fn mask_words(mask: u32) -> impl Iterator<Item = usize> {
    (0..32usize)
        .filter(move |&i| mask & 1 << i != 0)
        .map(|i| 2 * i)
}

/// FT_ExitN, where the thunk goes on to when it is done: as Windows 98's,
/// the frame's exception handler comes off the chain, EAX is EBX (where
/// the thunk keeps the function's result), the caller's EBX, ESI and EDI
/// are back, and the thunk returns to its caller, taking `n` bytes of
/// arguments off.
fn ft_exit(cpu: &mut Cpu, n: u32) -> Option<u32> {
    let ebp = cpu.ebp();
    let below = |at: u32| ebp.wrapping_sub(at);
    if !cpu
        .bus
        .guest_probe(below(FT_SEH), FT_SEH as usize + 8, false)
    {
        return None;
    }
    let next = cpu.bus.guest_read_32(below(FT_SEH));
    let result = cpu.ebx();
    let edi = cpu.bus.guest_read_32(below(FT_EDI));
    let esi = cpu.bus.guest_read_32(below(FT_ESI));
    let ebx = cpu.bus.guest_read_32(below(FT_EBX));
    let caller_ebp = cpu.bus.guest_read_32(ebp);
    let ret = cpu.bus.guest_read_32(ebp.wrapping_add(4));
    crate::win32::seh::set_handlers(cpu, next);
    cpu.set_edi(edi);
    cpu.set_esi(esi);
    cpu.set_ebx(ebx);
    cpu.set_ebp(caller_ebp);
    cpu.set_esp(ebp.wrapping_add(8).wrapping_add(n));
    cpu.set_eip(ret);
    Some(result)
}

/// The FT_ExitN functions, for n from 0 to 56, as KERNEL32 exports them.
macro_rules! exit_functions {
    ($($n:literal: $name:ident;)*) => {
        $(
            pub fn $name(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
                ft_exit(cpu, $n)
            }
        )*
    };
}

exit_functions! {
    0: ft_exit0;
    4: ft_exit4;
    8: ft_exit8;
    12: ft_exit12;
    16: ft_exit16;
    20: ft_exit20;
    24: ft_exit24;
    28: ft_exit28;
    32: ft_exit32;
    36: ft_exit36;
    40: ft_exit40;
    44: ft_exit44;
    48: ft_exit48;
    52: ft_exit52;
    56: ft_exit56;
}

/// FlatThunkHandler(record, frame, context, dispatcher), the handler of
/// FT_Prolog's frame, Windows 98's at BFF726C4h: an exception in the
/// thunk's code unwinds the frames above this one and makes the thunk
/// return to its caller with the error value its flags say (0, 1, the
/// caller's EAX or -1), taking its arguments off. An unwind it lets go.
pub fn ft_handler(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[record, frame, _, _] = args else {
        unreachable!()
    };
    let flags = cpu.bus.guest_read_32(record.wrapping_add(4));
    if cpu.bus.guest_faulted() {
        return None;
    }
    // EXCEPTION_UNWINDING and EXCEPTION_EXIT_UNWIND.
    if flags & 6 != 0 {
        return Some(1);
    }
    let unwind = crate::win32::kernel32::address_of(cpu, "RtlUnwind");
    let resume = crate::win32::call::here(cpu);
    let then = crate::win32::call::FT_UNWOUND;
    if !crate::win32::call::call(cpu, unwind, &[frame, 0, 0, 0], then, resume, vec![frame]) {
        return Some(1);
    }
    None
}

/// RtlUnwind returned to `ft_handler`, the frames above FT_Prolog's at
/// `call.data[0]` unwound: the thunk returns its error value to its
/// caller, as FT_ExitN would, with ECX the DWORDs taken off and EDX the
/// return address, as Windows 98's handler leaves them.
pub fn ft_unwound(cpu: &mut Cpu, _: u32, call: crate::win32::call::Call) {
    let Some(&frame) = call.data.first() else {
        return;
    };
    let ebp = frame.wrapping_add(FT_SEH);
    let below = |at: u32| ebp.wrapping_sub(at);
    let flags = (cpu.bus.guest_read_32(below(FT_ECX)) >> 8) as u8;
    let eax = cpu.bus.guest_read_32(below(FT_EAX));
    let next = cpu.bus.guest_read_32(below(FT_SEH));
    let edi = cpu.bus.guest_read_32(below(FT_EDI));
    let esi = cpu.bus.guest_read_32(below(FT_ESI));
    let ebx = cpu.bus.guest_read_32(below(FT_EBX));
    let caller_ebp = cpu.bus.guest_read_32(ebp);
    let ret = cpu.bus.guest_read_32(ebp.wrapping_add(4));
    if cpu.bus.guest_faulted() {
        return;
    }
    let dwords = (flags >> 2) as u32;
    let result = match flags & 3 {
        0 => 0,
        1 => 1,
        2 => eax,
        _ => u32::MAX,
    };
    crate::win32::seh::set_handlers(cpu, next);
    // The exception is over: the dispatch's calls into the program below
    // the caller's stack won't return, and the fault is no longer the
    // thread's.
    let esp = ebp.wrapping_add(8).wrapping_add(4 * dwords);
    if let Some(thread) = crate::win32::process(cpu).current_thread_mut() {
        thread.fault.clear();
    }
    crate::win32::call::unwound_to(cpu, esp);
    cpu.set_eax(result);
    cpu.set_ecx(dwords);
    cpu.set_edx(ret);
    cpu.set_edi(edi);
    cpu.set_esi(esi);
    cpu.set_ebx(ebx);
    cpu.set_ebp(caller_ebp);
    cpu.set_esp(esp);
    cpu.set_eip(ret);
}

/// WOWCallback16(function, argument), WOW32's: call the 16-bit function
/// at the 16:16 address with the one DWORD argument, PASCAL. The calling
/// thread waits, and gets DX:AX.
pub fn wow_callback16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = args[1].to_le_bytes().to_vec();
    callback16(cpu, CALLBACK, args[0], bytes, 0)
}

/// WOWCallback16Ex(function, flags, argument bytes, arguments, result):
/// call the 16-bit function with the arguments in the buffer, as they are
/// to be on its stack (the flags say who takes them off, which doesn't
/// matter for a copy). The function's DX:AX goes to `result`; the thread
/// gets TRUE.
pub fn wow_callback16_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let len = (args[2].min(0x1000) & !1) as usize;
    let bytes = guest_bytes(cpu, args[3], len);
    // DX:AX is written from the Win16 side, where a page that isn't
    // there can't fault for the program: one that isn't faults now.
    if args[4] != 0 {
        cpu.bus.guest_probe(args[4], 4, true);
    }
    callback16(cpu, CALLBACK_EX, args[0], bytes, args[4])
}

/// Post a WOWCallback16 (`kind`) of `target` with the argument bytes
/// `args`. The thread goes on from the function's stub with DX:AX, or
/// with TRUE and DX:AX written at `result` for WOWCallback16Ex.
pub(super) fn callback16(
    cpu: &mut Cpu,
    kind: u8,
    target: u32,
    args: Vec<u8>,
    result: u32,
) -> Option<u32> {
    let request = Request {
        kind,
        target,
        regs: Context::of(cpu),
        args,
        data32: result,
        ..Request::default()
    };
    post_call(cpu, request, "a 16-bit call with no Win16 side")
}

/// LoadLibrary16(name), KERNEL32's ordinal 35 on Windows 95 and 98: the
/// Win16 LoadLibrary, for a Win32 program. The process's task in the
/// Win16 process loads the DLL, where its thunks' calls run, and keeps
/// a reference to it until the process ends or frees it. The calling
/// thread waits, and gets the DLL's instance or an error below 32.
pub fn load_library16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = guest_string(cpu, args[0]);
    let pid = running_pid(cpu);
    let dir = crate::win32::running(cpu)
        .and_then(|p| p.modules.first())
        .map(|m| crate::win32::loader::directory_of(&m.path))
        .unwrap_or_default();
    let Some(tid) = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map(|t| t.id)
    else {
        return Some(module::ERROR_FILE_NOT_FOUND);
    };
    if ensure_client(cpu, pid).is_none() {
        return Some(module::ERROR_FILE_NOT_FOUND);
    }
    post(
        cpu,
        pid,
        Request {
            kind: LOAD,
            tid,
            names: vec![name, String::new(), dir],
            ..Request::default()
        },
    );
    None
}

/// FreeLibrary16(instance), ordinal 36: a reference LoadLibrary16 took
/// goes, and the DLL with the last.
pub fn free_library16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pid = running_pid(cpu);
    let handle =
        super::module_index(cpu, args[0] as u16).map(|i| cpu.bus.win32.win16.modules[i].handle);
    if let Some(handle) = handle {
        release_module(cpu, pid, handle);
    }
    Some(0)
}

/// One of the references the Win32 process `pid`'s client holds to the
/// 16-bit module `handle` goes, and the module with the last: whether it
/// held one.
pub(super) fn release_module(cpu: &mut Cpu, pid: u32, handle: u16) -> bool {
    let clients = &mut cpu.bus.win32.win16.clients;
    let held = clients.iter_mut().find(|c| c.pid == pid).and_then(|c| {
        let i = c.modules.iter().position(|&m| m == handle)?;
        Some(c.modules.remove(i))
    });
    if let Some(handle) = held {
        module::release(cpu, handle);
    }
    held.is_some()
}

/// GetProcAddress16(module, name), ordinal 37: the 16:16 address of the
/// 16-bit DLL's function, named by a string or, below 10000h, by its
/// ordinal; 0 if it has none.
pub fn get_proc_address16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let module = args[0] as u16;
    if super::module_index(cpu, module).is_none() {
        return Some(0);
    }
    let ordinal = if args[1] < 0x1_0000 {
        Some(args[1] as u16)
    } else {
        let name = guest_string(cpu, args[1]);
        module::ordinal_of(cpu, module, &name)
    };
    Some(ordinal.map_or(0, |o| module::entry_point(cpu, module, o)))
}

pub fn map_ls_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(map_ls(cpu, args[0]))
}

pub fn unmap_ls_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    unmap_ls(cpu, args[0]);
    Some(0)
}

pub fn map_sl_api(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(map_sl(cpu, args[0]))
}

/// UnMapSLFixArray(count, array): MapSLFix's segments needn't stay
/// where they are any more, which they always do. It keeps EAX, as
/// Windows 98's does (Wine's too, written in assembly for that): the
/// thunk compiler's 32-bit code for a 16-bit to 32-bit thunk calls it
/// after it has put the target's result in EAX and EDX, and returns that
/// to the 16-bit code as DX:AX.
pub fn unmap_sl_fix_array(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(cpu.eax())
}

/// SMapLS, a register function: EAX mapped as MapLS maps it, EDX the
/// same, or 0 for a value that isn't a pointer.
pub fn smap_ls(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let value = cpu.eax();
    if value >> 16 == 0 {
        cpu.set_edx(0);
        return Some(value);
    }
    let segptr = map_ls(cpu, value);
    cpu.set_edx(segptr);
    Some(segptr)
}

/// SUnMapLS, a register function: the pointer in EAX, if SMapLS made
/// one, is let go. The registers stay as they are.
pub fn sunmap_ls(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let value = cpu.eax();
    if value >> 16 != 0 {
        unmap_ls(cpu, value);
    }
    None
}

/// SMapLS_IP_EBP_n: the pointer argument at EBP + n mapped as MapLS maps
/// it, in EAX and in its place on the stack, which a value that isn't a
/// pointer leaves 0 for SUnMapLS_IP_EBP_n.
pub fn smap_ls_ebp(cpu: &mut Cpu, offset: u32) -> Option<u32> {
    let at = cpu.ebp().wrapping_add(offset);
    let value = cpu.bus.guest_read_32(at);
    let segptr = if value >> 16 == 0 {
        cpu.bus.guest_write_32(at, 0);
        value
    } else {
        let segptr = map_ls(cpu, value);
        cpu.bus.guest_write_32(at, segptr);
        segptr
    };
    Some(segptr)
}

/// SUnMapLS_IP_EBP_n: the pointer SMapLS_IP_EBP_n put at EBP + n is let
/// go. The registers stay as they are.
pub fn sunmap_ls_ebp(cpu: &mut Cpu, offset: u32) -> Option<u32> {
    let at = cpu.ebp().wrapping_add(offset);
    let segptr = cpu.bus.guest_read_32(at);
    if segptr != 0 {
        unmap_ls(cpu, segptr);
        cpu.bus.guest_write_32(at, 0);
    }
    None
}

/// The SMapLS_IP_EBP_n and SUnMapLS_IP_EBP_n functions, for n from 8 to
/// 40, as KERNEL32 exports them.
macro_rules! ebp_functions {
    ($($n:literal: $map:ident, $unmap:ident;)*) => {
        $(
            pub fn $map(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
                smap_ls_ebp(cpu, $n)
            }
            pub fn $unmap(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
                sunmap_ls_ebp(cpu, $n)
            }
        )*
    };
}

ebp_functions! {
    8: smap_ls_ebp_8, sunmap_ls_ebp_8;
    12: smap_ls_ebp_12, sunmap_ls_ebp_12;
    16: smap_ls_ebp_16, sunmap_ls_ebp_16;
    20: smap_ls_ebp_20, sunmap_ls_ebp_20;
    24: smap_ls_ebp_24, sunmap_ls_ebp_24;
    28: smap_ls_ebp_28, sunmap_ls_ebp_28;
    32: smap_ls_ebp_32, sunmap_ls_ebp_32;
    36: smap_ls_ebp_36, sunmap_ls_ebp_36;
    40: smap_ls_ebp_40, sunmap_ls_ebp_40;
}

/// `len` bytes at `at` of the running process.
fn guest_bytes(cpu: &mut Cpu, at: u32, len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    bytes
}

pub(super) fn guest_string(cpu: &mut Cpu, at: u32) -> String {
    let bytes = cpu.bus.guest_read_asciiz(at, 0x200);
    crate::dosstr::from_bytes(&bytes)
}

// The client tasks.

/// The client of the Win32 process `pid`, made with its task if there is
/// none: its place in `State::clients`.
pub(super) fn ensure_client(cpu: &mut Cpu, pid: u32) -> Option<usize> {
    if let Some(c) = cpu
        .bus
        .win32
        .win16
        .clients
        .iter()
        .position(|c| c.pid == pid)
    {
        return Some(c);
    }
    ensure_win16(cpu)?;
    let name = if pid == DESKTOP_CLIENT_PID {
        "DESKTOP".to_string()
    } else {
        crate::win32::running(cpu)
            .and_then(|p| p.modules.first())
            .map_or("WIN32".to_string(), |m| {
                m.name.split('.').next().unwrap_or("WIN32").to_string()
            })
    };
    let ctx = Context {
        eip: crate::win32::kernel32::address_of(cpu, "Win16Serve"),
        eflags: 0x0202,
        seg: [
            crate::win32::system::DATA3,
            crate::win32::system::CODE3,
            crate::win32::system::DATA3,
            crate::win32::system::DATA3,
            0,
            0,
        ],
        ..Context::default()
    };
    match super::task::client_task(cpu, &name, ctx) {
        Ok((tid, _)) => {
            cpu.bus.win32.win16.clients.push(Client {
                pid,
                tid,
                ..Client::default()
            });
            Some(cpu.bus.win32.win16.clients.len() - 1)
        }
        Err(message) => {
            cpu.bus.log_string(&format!("[W16] {}", message));
            None
        }
    }
}

/// The running Win32 thread asks the client of the process `pid` for
/// `request`, and waits until it is done. The client is woken if it
/// waits for one.
pub(super) fn post(cpu: &mut Cpu, pid: u32, request: Request) {
    let Some(c) = cpu
        .bus
        .win32
        .win16
        .clients
        .iter()
        .position(|c| c.pid == pid)
    else {
        return;
    };
    enqueue(cpu, c, request);
    crate::win32::thread::block(cpu, Wait::default());
}

fn enqueue(cpu: &mut Cpu, c: usize, request: Request) {
    let client = &mut cpu.bus.win32.win16.clients[c];
    client.queue.push(request);
    let tid = client.tid;
    let idle = client.current.is_none();
    if idle && let Some(at) = crate::win32::thread::find(&cpu.bus.win32, tid) {
        crate::win32::thread::end_wait(&mut cpu.bus.win32, at, 0);
    }
}

/// The built-in desktop has no guest application taking its keys. Its
/// client calls Win16 DLL hooks in a task distinct from the game's, as
/// the Explorer desktop does. The key has no application window.
pub fn desktop_key(cpu: &mut Cpu, key: u32, bits: u32) {
    if !cpu
        .bus
        .win32
        .user
        .hooks
        .iter()
        .any(|hook| super::hook::desktop_keyboard_hook(cpu, hook))
    {
        return;
    }
    if let Some(c) = ensure_client(cpu, DESKTOP_CLIENT_PID) {
        enqueue(
            cpu,
            c,
            Request {
                kind: DESKTOP_KEYBOARD,
                target: key,
                data32: bits,
                ..Request::default()
            },
        );
    }
}

pub fn desktop_hook_thread(cpu: &Cpu, tid: u32) -> bool {
    client_of(cpu, tid)
        .is_some_and(|c| cpu.bus.win32.win16.clients[c].pid == DESKTOP_CLIENT_PID)
}

pub fn desktop_hook_done(cpu: &mut Cpu) {
    let tid = crate::win32::user32::current_tid(cpu);
    if let Some(c) = client_of(cpu, tid) {
        cpu.bus.win32.win16.clients[c].current = None;
    }
}

/// End the desktop client when neither a Win16 application nor a
/// real Win32 client remains, so the Win16 process can exit too.
pub(super) fn end_desktop_if_alone(cpu: &mut Cpu) {
    let win16 = &cpu.bus.win32.win16;
    let Some(tid) = win16
        .clients
        .iter()
        .find(|c| c.pid == DESKTOP_CLIENT_PID)
        .map(|c| c.tid)
    else {
        return;
    };
    if win16.tasks.iter().any(|t| t.tid != tid && t.exit_code.is_none()) {
        return;
    }
    task_ending(cpu, tid);
    super::task::end_client_task(cpu, tid);
}

/// The place in `State::clients` of the client whose task's thread is
/// `tid`. The 16-bit code a client runs can give up its turn, and a
/// client that goes meanwhile moves the others down the list, so what
/// runs after it keeps the thread, which stays the same.
pub(super) fn client_of(cpu: &Cpu, tid: u32) -> Option<usize> {
    cpu.bus
        .win32
        .win16
        .clients
        .iter()
        .position(|c| c.tid == tid)
}

/// The process whose flat addresses the running 16-bit code's are: the
/// Win32 process a client task runs a call for, as Windows 95 runs a
/// thunk's 16-bit code in the calling process's context, or else the
/// Win16 process's own.
pub(crate) fn served_pid(cpu: &Cpu) -> u32 {
    let tid = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map_or(0, |t| t.id);
    client_of(cpu, tid)
        .map(|c| cpu.bus.win32.win16.clients[c].pid)
        .filter(|&pid| pid != DESKTOP_CLIENT_PID)
        .unwrap_or(cpu.bus.win32.win16.pid)
}

/// Whether the thread `tid` is a client's task. Between calls it waits in
/// Win16Serve, which takes no message sent to it.
pub fn is_client(win32: &crate::win32::Win32, tid: u32) -> bool {
    win32.win16.clients.iter().any(|c| c.tid == tid)
}

/// KERNEL32's `Win16Serve`, where a client task's thread waits: it runs
/// the next request, or waits for one.
pub fn serve(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map_or(0, |t| t.id);
    let Some(c) = client_of(cpu, tid) else {
        crate::win32::fatal(
            cpu,
            "a call of Win16Serve from a thread that isn't a client's",
            None,
        );
        return None;
    };
    if resume_back(cpu, c, tid) {
        return None;
    }
    let client = &mut cpu.bus.win32.win16.clients[c];
    if client.current.is_none() && !client.queue.is_empty() {
        let request = client.queue.remove(0);
        client.current = Some(request.clone());
        match request.kind {
            CALL | CALLBACK | CALLBACK_EX | FT_CALL => {
                let resume = Context::of(cpu);
                start_call(cpu, c, request, resume);
            }
            DESKTOP_KEYBOARD => {
                let serve = crate::win32::kernel32::address_of(cpu, "Win16Serve");
                cpu.set_eip(serve);
                return crate::win32::user32::hook::call_desktop_keyboard(
                    cpu,
                    request.target,
                    request.data32,
                );
            }
            LOAD | UT_REGISTER => start_load(cpu, c, request),
            _ => start_connect(cpu, c, request),
        }
        return None;
    }
    crate::win32::thread::block(cpu, Wait::default());
    None
}

/// If the client `c`, whose task's thread is `tid`, waits for the
/// 32-bit target its 16-bit code called last (`call_target`), and it
/// returned: the client goes on with the request it ran, its 16-bit code
/// with what the target returned. Whether it did.
fn resume_back(cpu: &mut Cpu, c: usize, tid: u32) -> bool {
    let win16 = &mut cpu.bus.win32.win16;
    if win16.clients[c].current.is_some() {
        return false;
    }
    let Some(i) = win16.backs.iter().rposition(|b| b.client == tid) else {
        return false;
    };
    if !win16.backs[i].done {
        return false;
    }
    let back = win16.backs.remove(i);
    win16.clients[c].current = Some(back.request);
    match super::task(cpu).frames.pop() {
        Some(super::Frame::To32 { ctx, .. }) => {
            thunk::resume16(cpu, ctx, back.value);
        }
        _ => crate::win32::fatal(
            cpu,
            "16-bit code that called 32-bit code through a flat thunk isn't there",
            None,
        ),
    }
    true
}

/// The Win32 thread `tid` goes on, `f` having set its registers, with
/// `eax` in EAX.
pub(super) fn finish(cpu: &mut Cpu, tid: u32, eax: u32, f: impl FnOnce(&mut Context)) {
    let Some((p, t)) = crate::win32::thread::find(&cpu.bus.win32, tid) else {
        return;
    };
    f(&mut cpu.bus.win32.processes[p].threads[t].ctx);
    crate::win32::thread::end_wait(&mut cpu.bus.win32, (p, t), eax);
}

/// Set the last error of the Win32 thread `tid`, which waits for a
/// request, to `code`, in its TIB as SetLastError does.
fn set_thread_error(cpu: &mut Cpu, tid: u32, code: u32) {
    let Some((p, t)) = crate::win32::thread::find(&cpu.bus.win32, tid) else {
        return;
    };
    let process = &cpu.bus.win32.processes[p];
    let (pid, tib) = (process.id, process.threads[t].tib);
    if tib != 0 {
        let at = tib + crate::win32::loader::TIB_LAST_ERROR;
        write(cpu, pid, at, &code.to_le_bytes());
    }
}

/// The client `c` is done with its request: the Win32 thread goes on
/// with `eax`.
pub(super) fn done(cpu: &mut Cpu, c: usize, eax: u32) {
    if let Some(request) = cpu.bus.win32.win16.clients[c].current.take() {
        finish(cpu, request.tid, eax, |_| ());
    }
}

/// Run the call `request` on the client `c`'s task, which goes on at
/// `resume` (in Win16Serve) once it returns.
pub(super) fn start_call(cpu: &mut Cpu, c: usize, request: Request, resume: Context) {
    let (ss, sp) = thunk::stack16_for(cpu, &resume);
    let len = request.args.len() as u16;
    // The arguments as they were on the 32-bit stack, the lowest at the
    // top of the 16-bit one: pushed from the highest word down.
    let words: Vec<u16> = request
        .args
        .chunks(2)
        .rev()
        .map(|w| u16::from_le_bytes([w[0], w.get(1).copied().unwrap_or(0)]))
        .collect();
    if let Some(current) = cpu.bus.win32.win16.clients[c].current.as_mut() {
        current.sp = sp.wrapping_sub(len) as u32;
    }
    let mut regs = Context::default();
    for r in [EAX, EBX, ECX, EDX, ESI, EDI] {
        regs.gpr[r] = request.regs.gpr[r];
    }
    let tid = cpu.bus.win32.win16.clients[c].tid;
    thunk::call16_regs(
        cpu,
        request.target,
        &words,
        regs,
        resume,
        thunk::THEN_FLAT_CALL,
        vec![tid],
        (ss, sp),
    );
}

/// The 16-bit function a client called returned (`start_call`). After
/// QT_Thunk and FT_Thunk the Win32 thread goes on with its EAX, ECX and
/// EDX, and its stack without the arguments the function took off, and
/// the pointers FT_Thunk mapped are let go. WOWCallback16
/// returns DX:AX; WOWCallback16Ex TRUE, with DX:AX written where the
/// program asked. Their arguments were a copy, so the Win32 thread goes
/// on from their stub, which takes its own arguments off.
pub fn then_call(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let tid = data.first().copied().unwrap_or(0);
    let Some(c) = client_of(cpu, tid) else {
        return Some(ctx.gpr[EAX]);
    };
    let Some(request) = cpu.bus.win32.win16.clients[c].current.take() else {
        return Some(ctx.gpr[EAX]);
    };
    let (eax, ecx, edx) = (cpu.eax(), cpu.ecx(), cpu.edx());
    if request.kind == FT_CALL {
        unmap_args(cpu, &request);
    }
    if request.kind == UT_REGISTER {
        let value = (edx & 0xFFFF) << 16 | (eax & 0xFFFF);
        super::universal::initialized(cpu, c, request, value);
    } else if matches!(request.kind, CALL | FT_CALL) {
        let popped = (cpu.sp() as u32).wrapping_sub(request.sp) & 0xFFFF;
        finish(cpu, request.tid, eax, |t| {
            t.gpr[ECX] = ecx;
            t.gpr[EDX] = edx;
            t.eip = request.regs.eip;
            t.gpr[ESP] = request.regs.gpr[ESP].wrapping_add(popped);
        });
    } else {
        let value = (edx & 0xFFFF) << 16 | (eax & 0xFFFF);
        let result = if request.kind == CALLBACK_EX {
            if request.data32 != 0 {
                let pid = cpu.bus.win32.win16.clients[c].pid;
                write(cpu, pid, request.data32, &value.to_le_bytes());
            }
            1
        } else {
            value
        };
        finish(cpu, request.tid, result, |_| ());
    }
    Some(ctx.gpr[EAX])
}

/// The pointers FT_Thunk mapped for the call `request` are let go.
fn unmap_args(cpu: &mut Cpu, request: &Request) {
    for at in mask_words(request.data32) {
        if let Some(word) = request.args.get(at..at + 4) {
            unmap_ls(cpu, u32::from_le_bytes(word.try_into().unwrap()));
        }
    }
}

/// Load the 16-bit DLL of the ThunkConnect32 or ThunkInitLS `request` on
/// the client `c`'s task, from Win16Serve, and run the entry points of
/// the modules that came with it.
fn start_connect(cpu: &mut Cpu, c: usize, request: Request) {
    let mut inits = Vec::new();
    let (dll, dir) = (&request.names[0], &request.names[2]);
    let index = match module::load(cpu, dll, dir, &mut inits) {
        Ok(index) => index,
        Err(e) => {
            let what = match request.kind {
                INIT_LS => {
                    set_thread_error(cpu, request.tid, e.code);
                    "ThunkInitLS"
                }
                _ => "ThunkConnect32",
            };
            cpu.bus
                .log_string(&format!("[W16] {}: {}", what, e.message));
            done(cpu, c, 0);
            return;
        }
    };
    let handle = cpu.bus.win32.win16.modules[index].handle;
    let client = &mut cpu.bus.win32.win16.clients[c];
    // Each ThunkConnect32 keeps the reference it took, as on Windows 95,
    // where it holds a LoadLibrary16 of the DLL, and so does each
    // ThunkInitLS, failed or not. A LoadLibrary16 of the process holds
    // one of its own in the same list, so a FreeLibrary16 can't take this
    // one's away. They all go when the process ends.
    let attached = client.modules.contains(&handle);
    client.modules.push(handle);
    if let Some(current) = client.current.as_mut() {
        current.module = handle;
    }
    let tid = client.tid;
    let mut resume = Context::of(cpu);
    let joined = if inits.contains(&index) || attached {
        let mut data = vec![tid];
        data.extend(
            inits
                .iter()
                .map(|&i| cpu.bus.win32.win16.modules[i].handle as u32),
        );
        then_inits(cpu, 0, &data, &mut resume)
    } else {
        // Loaded already, for another process: as in Windows 95, its
        // DllEntryPoint runs for this one too.
        let data = [thunk::THEN_FLAT_INITS as u32, handle as u32, tid];
        super::task::then_dll_entry(cpu, 0, &data, &mut resume)
    };
    if joined.is_some() {
        crate::win32::system::load_context(cpu, &resume);
    }
}

/// The modules `data[1..]` are to have their entry points run, for the
/// ThunkConnect32, ThunkInitLS, LoadLibrary16 or UTRegister of the
/// client whose thread is `data[0]`: a ThunkConnect32 then joins the
/// thunk data, a ThunkInitLS looks its thunk data up (`init_ls`), a
/// LoadLibrary16 returns the instance, a UTRegister goes on to the DLL's
/// UTInit. None when an entry point or UTInit runs first.
pub fn then_inits(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let tid = data.first().copied().unwrap_or(0);
    if data.len() > 1 {
        let mut rest = vec![tid];
        rest.extend_from_slice(&data[2..]);
        super::task::call_lib_init(cpu, data[1] as u16, *ctx, thunk::THEN_FLAT_INITS, rest);
        return None;
    }
    if let Some(c) = client_of(cpu, tid) {
        let load = cpu.bus.win32.win16.clients[c].current.as_ref();
        if let Some(r) = load.filter(|r| r.kind == LOAD) {
            // The instance once the entry points ran: a self-loading
            // library's loader allocates its data segment.
            let module = r.module;
            let instance =
                super::module_index(cpu, module).map_or(module, |i| module::instance_of(cpu, i));
            done(cpu, c, instance as u32);
        } else if load.is_some_and(|r| r.kind == UT_REGISTER) {
            return super::universal::loaded(cpu, c, ctx);
        } else if load.is_some_and(|r| r.kind == INIT_LS) {
            let value = init_ls(cpu, c);
            done(cpu, c, value);
        } else {
            let joined = connect(cpu, c);
            done(cpu, c, joined as u32);
        }
    }
    Some(ctx.gpr[EAX])
}

/// Load the 16-bit DLL of the LoadLibrary16 or UTRegister `request` on
/// the client `c`'s task, from Win16Serve, and run the entry points of
/// the modules that came with it, as the Win16 LoadLibrary does. The
/// Win32 thread gets the DLL's instance, or the Win16 loader's error
/// below 32; UTRegister goes on in `universal::loaded`, or fails.
fn start_load(cpu: &mut Cpu, c: usize, request: Request) {
    let mut inits = Vec::new();
    let (dll, dir) = (&request.names[0], &request.names[2]);
    let index = match module::load(cpu, dll, dir, &mut inits) {
        Ok(index) => index,
        Err(e) => {
            let (what, eax) = match request.kind {
                UT_REGISTER => ("UTRegister", 0),
                _ => ("LoadLibrary16", e.code),
            };
            cpu.bus
                .log_string(&format!("[W16] {}({}): {}", what, dll, e.message));
            done(cpu, c, eax);
            return;
        }
    };
    let handle = cpu.bus.win32.win16.modules[index].handle;
    let client = &mut cpu.bus.win32.win16.clients[c];
    client.modules.push(handle);
    if let Some(current) = client.current.as_mut() {
        current.module = handle;
    }
    let mut data = vec![client.tid];
    data.extend(
        inits
            .iter()
            .map(|&i| cpu.bus.win32.win16.modules[i].handle as u32),
    );
    let mut resume = Context::of(cpu);
    if then_inits(cpu, 0, &data, &mut resume).is_some() {
        crate::win32::system::load_context(cpu, &resume);
    }
}

/// Join the thunk data of the client `c`'s ThunkConnect32, whose 16-bit
/// DLL is loaded: whether they joined.
fn connect(cpu: &mut Cpu, c: usize) -> bool {
    let Some(client) = cpu.bus.win32.win16.clients.get(c) else {
        return false;
    };
    let pid = client.pid;
    let Some(request) = client.current.clone() else {
        return false;
    };
    let (dll, name) = (request.names[0].clone(), request.names[1].clone());
    let fail = |cpu: &mut Cpu, why: &str| {
        cpu.bus
            .log_string(&format!("[W16] ThunkConnect32 with {}: {}", dll, why));
        false
    };
    let Some(entry) = module::ordinal_of(cpu, request.module, &name)
        .map(|o| module::entry_point(cpu, request.module, o))
        .filter(|&e| e != 0)
    else {
        return fail(cpu, &format!("it has no {}", name));
    };
    let data16 = super::linear(cpu, entry);
    let win16 = cpu.bus.win32.win16.pid;
    let (Some(header16), Some(data32)) = (
        read(cpu, win16, data16, 0x2C),
        read(cpu, pid, request.data32, DATA32),
    ) else {
        return fail(cpu, "its thunk data isn't there");
    };
    if header16[..HEADER] != data32[..HEADER] {
        return fail(cpu, "its thunk data doesn't match the 32-bit DLL's");
    }
    let word = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    if &data32[..4] == b"LS01" {
        // The 16-bit DLL's table of targets, which the code written here
        // reads.
        let table16 = word(&header16, 8);
        let Some((_, limit, _)) = super::selector_base(cpu, (table16 >> 16) as u16) else {
            return fail(cpu, "its table of targets isn't there");
        };
        let at = super::linear(cpu, table16);
        let len = limit.saturating_add(1).saturating_sub(table16 & 0xFFFF);
        // The generated code keeps the flat table address, not a
        // selector whose rebasing could release the window.
        let Some((table, _)) = alias_for(cpu, pid, at, len, AliasUse::Flat) else {
            return fail(cpu, "there is no room for its table of targets");
        };
        let qt = request.data32.wrapping_add(word(&data32, 0x1C));
        let ft = request.data32.wrapping_add(word(&data32, 0x20));
        let ok = write(cpu, pid, request.data32 + 8, &table.to_le_bytes())
            && write(cpu, pid, qt, &qt_code(cpu, table))
            && write(cpu, pid, ft, &ft_code(cpu, table));
        if !ok {
            return fail(cpu, "its thunk data can't be written");
        }
    } else {
        let links = &cpu.bus.win32.win16.links;
        let Some(l) = links.iter().position(|l| l.data16 == data16) else {
            return fail(cpu, "its DllEntryPoint didn't call ThunkConnect16");
        };
        let joined = &mut cpu.bus.win32.win16.links[l].joined;
        joined.retain(|&(p, _)| p != pid);
        joined.push((pid, request.target));
        if !write(
            cpu,
            pid,
            request.data32 + 0x0C,
            &(l as u32 + 1).to_le_bytes(),
        ) {
            return fail(cpu, "its thunk data can't be written");
        }
    }
    cpu.bus.log_string(&format!(
        "[W16] ThunkConnect32: {} joined with {}",
        name, dll
    ));
    true
}

/// The code ThunkConnect32 writes for a 32-bit to 16-bit thunk's call,
/// as Windows 95 writes it: the target's 16:16 address from the 16-bit
/// table at `table`, by the number the thunk keeps at EBP - 4, into EDX,
/// then on to QT_Thunk.
fn qt_code(cpu: &Cpu, table: u32) -> Vec<u8> {
    let mut code = vec![0x33, 0xC9, 0x8A, 0x4D, 0xFC, 0x8B, 0x14, 0x8D];
    code.extend_from_slice(&table.to_le_bytes());
    code.push(0xB8);
    code.extend_from_slice(&crate::win32::kernel32::address_of(cpu, "QT_Thunk").to_le_bytes());
    code.extend_from_slice(&[0xFF, 0xE0]);
    code
}

/// The code ThunkConnect32 writes for the FT_Prolog thunks: the target,
/// by the number in CL, into EDX, then on to FT_Prolog.
fn ft_code(cpu: &Cpu, table: u32) -> Vec<u8> {
    let mut code = vec![0x0F, 0xB6, 0xD1, 0x8B, 0x14, 0x95];
    code.extend_from_slice(&table.to_le_bytes());
    code.push(0x68);
    code.extend_from_slice(&crate::win32::kernel32::address_of(cpu, "FT_Prolog").to_le_bytes());
    code.push(0xC3);
    code
}

// KERNEL's functions.

/// ThunkConnect16(16-bit DLL, 32-bit DLL, instance, reason, thunk data,
/// 32-bit thunk data's name, code segment), from the 16-bit DLL's
/// DllEntryPoint: for a 16-bit to 32-bit thunk, its data is joined for
/// the ThunkConnect32 to come. 1.
pub fn thunk_connect16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data16 = super::linear(cpu, args[4]);
    if data16 == 0 {
        return Some(0);
    }
    let magic = super::peek(cpu, data16, 4).unwrap_or_default();
    if magic == b"SL01" {
        let links = &mut cpu.bus.win32.win16.links;
        let l = match links.iter().position(|l| l.data16 == data16) {
            Some(l) => l,
            None => {
                links.push(Link {
                    data16,
                    ..Link::default()
                });
                links.len() - 1
            }
        };
        // Its fpData, which says it is joined.
        super::write_32(cpu, data16 + 0x10, l as u32 + 1);
    } else if magic != b"LS01" {
        return Some(0);
    }
    Some(1)
}

/// C16ThkSL01, a register function, where the thunk compiler's 16-bit
/// to 32-bit thunks go. With EAX a 16:16 pointer, the first time: the
/// thunk's code there is made to come back here with EAX 0 and EDX its
/// thunk data, and runs. With EAX 0, a thunk's call of the 32-bit target
/// CX / 4, which runs on the Win32 thread waiting for the client task
/// (`call_target`). Where there is none, it fails, as when no Win32
/// process joined the thunk, with the error value the thunk data has for
/// the target, its arguments taken off.
pub fn c16_thk_sl01(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    let stub = ctx.gpr[EAX];
    if stub != 0 {
        let at = super::linear(cpu, stub);
        let back = super::builtin::stub_address(cpu, 0, "C16ThkSL01").unwrap_or(0);
        let mut code = vec![0x66, 0x33, 0xC0, 0x66, 0xBA];
        code.extend_from_slice(&ctx.gpr[EDX].to_le_bytes());
        code.push(0xEA);
        code.extend_from_slice(&back.to_le_bytes());
        super::poke(cpu, at, &code);
        ctx.seg[Seg::CS as usize] = (stub >> 16) as u16;
        ctx.eip = stub & 0xFFFF;
        crate::win32::system::load_context(cpu, &ctx);
        return None;
    }
    let data16 = super::linear(cpu, ctx.gpr[EDX]);
    let target = (ctx.gpr[ECX] & 0xFFFF) / 4;
    // The thunk data's API database: each target's bytes of arguments
    // and error value.
    let database = super::linear(cpu, super::read_32(cpu, data16 + 0x28));
    let entry = database.wrapping_add(8 * target);
    let (arg_bytes, error) = if database != 0 {
        (super::read_32(cpu, entry), super::read_32(cpu, entry + 4))
    } else {
        (0, 0)
    };
    if call_target(cpu, &ctx, data16, target, arg_bytes, error) {
        return None;
    }
    cpu.bus.log_string(&format!(
        "[W16] 16-bit code called 32-bit code through a flat thunk (target {}), \
         which fails: no Win32 thread of a process that joined it waits, or \
         its target or a stack isn't there",
        target
    ));
    let sp = ctx.gpr[ESP] as u16;
    let base = cpu.seg_cache(Seg::SS).base;
    let ip = cpu.bus.guest_read_16(base.wrapping_add(sp as u32));
    let cs = cpu
        .bus
        .guest_read_16(base.wrapping_add(sp.wrapping_add(2) as u32));
    thunk::set_ax(&mut ctx, error as u16);
    ctx.gpr[EDX] = ctx.gpr[EDX] & 0xFFFF_0000 | error >> 16;
    ctx.seg[Seg::CS as usize] = cs;
    ctx.eip = ip as u32;
    thunk::set_sp(&mut ctx, sp.wrapping_add(4).wrapping_add(arg_bytes as u16));
    crate::win32::system::load_context(cpu, &ctx);
    None
}

/// The bytes of the frame `call_target` makes below the copy of the
/// 16-bit stack: the return address, the 16-bit BP, and words of
/// Windows 98's kernel that the frame is filled with 0 for.
const BACK_FRAME: u32 = 0x20;
/// The words Windows 98 puts at the start of the copy of the 16-bit
/// stack, before the far return address.
const BACK_WORDS: u32 = 0x12;
/// The most bytes of arguments copied.
const BACK_ARGS: u32 = 0x400;

/// Call the 32-bit target `n` of the SL01 thunk data at `data16`, which
/// the 16-bit code whose context is `ctx` calls with `arg_bytes` bytes
/// of arguments, with `error` the thunk data's error value for it. It
/// runs on the Win32 thread that waits for the running client task's
/// request, as Windows 98 runs it on the calling thread, with the
/// registers Windows 98 gives: EDX the target, ECX 0, EBP and ESP at the
/// return address, and EBX at a copy of the 16-bit stack, whose far
/// return address is at +12h and the arguments, as the 16-bit code
/// pushed them, at +16h (the words before them are 0, the 16-bit flags,
/// 0, SI, 0, DI, 0, DS, 0). The thread returns to KERNEL32's
/// `Win16Back`, and the client waits in Win16Serve, running the
/// target's calls of 16-bit code meanwhile. False, with nothing done,
/// when no Win32 thread waits for the client, or the thread's process
/// didn't join the thunk data or has no target `n`.
///
/// Our own rules, where Windows 98 wasn't measured: the 16-bit code goes
/// on with the arguments taken off by the thunk data's count, whatever
/// the target took off its copy, and the thread's ESP and EBP are put
/// back as they were (`win16_back`).
fn call_target(
    cpu: &mut Cpu,
    ctx: &Context,
    data16: u32,
    n: u32,
    arg_bytes: u32,
    error: u32,
) -> bool {
    let tid = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map_or(0, |t| t.id);
    let Some(c) = client_of(cpu, tid) else {
        return false;
    };
    let pid = cpu.bus.win32.win16.clients[c].pid;
    let Some(request) = cpu.bus.win32.win16.clients[c].current.clone() else {
        return false;
    };
    let table = cpu
        .bus
        .win32
        .win16
        .links
        .iter()
        .find(|l| l.data16 == data16)
        .and_then(|l| l.joined.iter().find(|j| j.0 == pid))
        .map(|j| j.1);
    let Some(table) = table else {
        return false;
    };
    let Some(target) = read(cpu, pid, table.wrapping_add(4 * n), 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .filter(|&t| t != 0)
    else {
        return false;
    };
    let Some((p, t)) = crate::win32::thread::find(&cpu.bus.win32, request.tid) else {
        return false;
    };
    let thread = &cpu.bus.win32.processes[p].threads[t];
    if thread.wait.is_none() || thread.exit_code.is_some() {
        return false;
    }
    let waiting = thread.ctx;
    // The far return address and the arguments: at most `BACK_ARGS`
    // bytes of them are copied, and the 16-bit code goes on with all of
    // them taken off, as when the call fails.
    let copied = arg_bytes.min(BACK_ARGS);
    let ss = cpu.seg_cache(Seg::SS).base;
    let sp = ctx.gpr[ESP] as u16;
    let Some(stack16) = super::peek(cpu, ss.wrapping_add(sp as u32), 4 + copied as usize) else {
        return false;
    };
    let mut frame = vec![0u8; (BACK_FRAME + BACK_WORDS) as usize];
    let back = crate::win32::kernel32::address_of(cpu, "Win16Back");
    frame[..4].copy_from_slice(&back.to_le_bytes());
    frame[4..6].copy_from_slice(&(ctx.gpr[thunk::EBP] as u16).to_le_bytes());
    let si = ctx.gpr[ESI] as u16;
    let di = ctx.gpr[EDI] as u16;
    let ds = ctx.seg[Seg::DS as usize];
    for (i, word) in [0, ctx.eflags as u16, 0, si, 0, di, 0, ds, 0]
        .into_iter()
        .enumerate()
    {
        let at = BACK_FRAME as usize + 2 * i;
        frame[at..at + 2].copy_from_slice(&word.to_le_bytes());
    }
    frame.extend_from_slice(&stack16);
    let esp = thunk::scratch32_below(waiting.gpr[ESP], frame.len() as u32);
    if !write(cpu, pid, esp, &frame) {
        return false;
    }
    let mut run = waiting;
    run.eip = target;
    run.eflags = 0x0202;
    run.gpr[ESP] = esp;
    run.gpr[thunk::EBP] = esp;
    run.gpr[EBX] = esp + BACK_FRAME;
    run.gpr[ECX] = 0;
    run.gpr[EDX] = target;
    cpu.bus.win32.processes[p].threads[t].ctx = run;
    crate::win32::thread::end_wait(&mut cpu.bus.win32, (p, t), 0);
    let caller = request.tid;
    cpu.bus.log_limited(("sl01 call", target), || {
        format!(
            "[W16] 16-bit code calls the 32-bit target {} at {:08X} of process {:X}, \
             on its thread {:X}",
            n, target, pid, caller
        )
    });
    cpu.bus.win32.win16.clients[c].current = None;
    cpu.bus.win32.win16.backs.push(Back {
        client: tid,
        pid,
        tid: request.tid,
        request,
        ctx: waiting,
        error,
        done: false,
        value: 0,
    });
    // The 16-bit code goes on from there once the target returns.
    let mut caller = *ctx;
    caller.eip = u16::from_le_bytes([stack16[0], stack16[1]]) as u32;
    caller.seg[Seg::CS as usize] = u16::from_le_bytes([stack16[2], stack16[3]]);
    thunk::set_sp(
        &mut caller,
        sp.wrapping_add(4).wrapping_add(arg_bytes as u16),
    );
    super::task(cpu).frames.push(super::Frame::To32 {
        ctx: caller,
        post: thunk::POST_PLAIN,
        data: Vec::new(),
    });
    let fs = crate::win32::process(cpu)
        .current_thread()
        .map_or(0, |t| t.selector);
    let mut serve = Context {
        eip: crate::win32::kernel32::address_of(cpu, "Win16Serve"),
        eflags: 0x0202,
        seg: [
            crate::win32::system::DATA3,
            crate::win32::system::CODE3,
            crate::win32::system::DATA3,
            crate::win32::system::DATA3,
            fs,
            0,
        ],
        ..Context::default()
    };
    serve.gpr[ESP] = thunk::scratch32(cpu, 0);
    crate::win32::system::load_context(cpu, &serve);
    true
}

/// KERNEL32's `Win16Back`: a 32-bit target 16-bit code called
/// (`call_target`) returned. The client task goes on with DX:AX its
/// EDX's and EAX's low words, as on Windows 98, and the thread waits
/// for the client again as it waited before. If the client ended
/// meanwhile, the thread goes on as its request failed.
pub fn win16_back(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = crate::win32::running(cpu)
        .and_then(|p| p.current_thread())
        .map_or(0, |t| t.id);
    let value = (cpu.edx() & 0xFFFF) << 16 | cpu.eax() & 0xFFFF;
    // The thread goes on from the context it waited with, so what the
    // target took off the stack past its return address doesn't matter.
    // GeoSafari Animals' targets leave with a plain `ret`.
    let backs = &mut cpu.bus.win32.win16.backs;
    let Some(i) = backs.iter().rposition(|b| b.tid == tid && !b.done) else {
        crate::win32::fatal(
            cpu,
            "a return to 16-bit code that didn't call this thread",
            None,
        );
        return None;
    };
    if backs[i].client == 0 {
        let back = backs.remove(i);
        let mut ctx = back.ctx;
        failed(&back.request, &mut ctx);
        ctx.gpr[EAX] = 0;
        crate::win32::system::load_context(cpu, &ctx);
        return None;
    }
    let back = &mut backs[i];
    back.done = true;
    back.value = value;
    let (client, ctx) = (back.client, back.ctx);
    wake_client(&mut cpu.bus.win32, client);
    crate::win32::system::load_context(cpu, &ctx);
    crate::win32::thread::block(cpu, Wait::default());
    None
}

/// The client task whose thread is `client` goes on if it waits in
/// Win16Serve, where it looks for the calls of 32-bit code that are done
/// (`resume_back`): when it has no request under way, as `post` wakes
/// it. One that runs another request's 16-bit code may wait there for
/// something else, which this mustn't end; it finds the call done once
/// it is back in Win16Serve.
fn wake_client(win32: &mut crate::win32::Win32, client: u32) {
    let idle = win32
        .win16
        .clients
        .iter()
        .any(|c| c.tid == client && c.current.is_none());
    if idle && let Some(at) = crate::win32::thread::find(win32, client) {
        crate::win32::thread::end_wait(win32, at, 0);
    }
}

/// KERNEL32's K32Thk1632Prolog and K32Thk1632Epilog, which the thunk
/// compiler's 32-bit code calls before and after a 16-bit to 32-bit
/// thunk's target, with no arguments. What they do on Windows 98 wasn't
/// measured (they are thought to let the Win16 lock go for the target
/// and take it back). Our own rule: the built-in Windows runs the target
/// on the Win32 thread, which holds no Win16 lock, so they change
/// nothing, EAX included.
pub fn k32_thk1632(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(cpu.eax())
}

/// The Win32 thread `tid` ended: a target 16-bit code called on it that
/// hasn't returned gives the 16-bit code the thunk data's error value.
/// One whose client task ended too (`fail_backs`) has no 16-bit code to
/// go back to, and goes.
pub fn thread_ended(win32: &mut crate::win32::Win32, tid: u32) {
    let backs = &mut win32.win16.backs;
    backs.retain(|b| b.tid != tid || b.done || b.client != 0);
    let mut clients = Vec::new();
    for back in backs.iter_mut() {
        if back.tid == tid && !back.done {
            back.done = true;
            back.value = back.error;
            clients.push(back.client);
        }
    }
    for client in clients {
        wake_client(win32, client);
    }
}

/// A Win32 thread whose `request` failed goes on as its context `ctx`
/// says: a call's caller back at its return address.
fn failed(request: &Request, ctx: &mut Context) {
    if matches!(request.kind, CALL | FT_CALL) {
        ctx.eip = request.regs.eip;
        ctx.gpr[ESP] = request.regs.gpr[ESP];
    }
}

/// The client task whose thread is `client` ends: the calls of 32-bit
/// code its 16-bit code made fail. A thread waiting for one of them again
/// goes on as its request failed, and one still in the target does when
/// it returns (`win16_back`).
fn fail_backs(cpu: &mut Cpu, client: u32) {
    let mut i = 0;
    while i < cpu.bus.win32.win16.backs.len() {
        let back = &mut cpu.bus.win32.win16.backs[i];
        if back.client != client {
            i += 1;
            continue;
        }
        let request = back.request.clone();
        if request.kind == FT_CALL {
            unmap_args(cpu, &request);
        }
        let back = &mut cpu.bus.win32.win16.backs[i];
        if !back.done {
            back.client = 0;
            i += 1;
            continue;
        }
        let back = cpu.bus.win32.win16.backs.remove(i);
        finish(cpu, back.tid, 0, |t| failed(&back.request, t));
    }
}

// Processes ending.

/// The Win32 threads that wait for `client`'s requests go on, their
/// calls failed: EAX 0, and a call's caller back at its return address.
fn fail_requests(cpu: &mut Cpu, client: Client) {
    for request in client.current.into_iter().chain(client.queue) {
        if request.kind == FT_CALL {
            unmap_args(cpu, &request);
        }
        finish(cpu, request.tid, 0, |t| failed(&request, t));
    }
}

/// The task whose thread is `tid` ends by itself (task::exit, after a
/// fault in its code too): if it is a client, it serves no more, and the
/// Win32 threads that wait for it go on, their calls failed.
pub fn task_ending(cpu: &mut Cpu, tid: u32) {
    if let Some(c) = client_of(cpu, tid) {
        let client = cpu.bus.win32.win16.clients.remove(c);
        release_modules(cpu, &client);
        fail_backs(cpu, client.tid);
        fail_requests(cpu, client);
    }
}

/// The references to 16-bit DLLs `client`'s ThunkConnect32s and
/// LoadLibrary16s took go.
fn release_modules(cpu: &mut Cpu, client: &Client) {
    for &handle in &client.modules {
        module::release(cpu, handle);
    }
}

/// The process `pid` ends: the aliases in it and of its memory go, and
/// a Win32 process's client task ends, and its references to 16-bit
/// DLLs with it.
pub fn process_ending(cpu: &mut Cpu, pid: u32) {
    let win16 = cpu.bus.win32.win16.pid;
    if win16 == 0 {
        return;
    }
    super::universal::process_ending(cpu, pid);
    super::task::exec32_ending(cpu, pid);
    while let Some(i) = cpu
        .bus
        .win32
        .win16
        .aliases
        .iter()
        .position(|a| a.owner == pid || a.source == pid)
    {
        unalias(cpu, i);
    }
    if pid == win16 {
        for client in std::mem::take(&mut cpu.bus.win32.win16.clients) {
            fail_backs(cpu, client.tid);
            fail_requests(cpu, client);
        }
        return;
    }
    cpu.bus.win32.win16.backs.retain(|b| b.pid != pid);
    for link in cpu.bus.win32.win16.links.iter_mut() {
        link.joined.retain(|&(p, _)| p != pid);
    }
    let clients = &mut cpu.bus.win32.win16.clients;
    if let Some(c) = clients.iter().position(|c| c.pid == pid) {
        let client = clients.remove(c);
        super::task::end_client_task(cpu, client.tid);
        release_modules(cpu, &client);
        end_desktop_if_alone(cpu);
    }
}

/// Whether every task that runs in the Win16 process is a Win32
/// process's client: no Windows 3.1 program runs.
pub fn only_clients(win32: &crate::win32::Win32) -> bool {
    let win16 = &win32.win16;
    let mut tasks = win16.tasks.iter().filter(|t| t.exit_code.is_none());
    tasks.all(|t| win16.clients.iter().any(|c| c.tid == t.tid))
}

/// The Win16 process's place among the processes if it has nothing left
/// to run: no task, its last one a Win32 process's client that ended
/// with that process. Its place and the exit code it ends with, its
/// last program's.
pub fn unneeded(cpu: &Cpu) -> Option<(usize, u32)> {
    let win16 = &cpu.bus.win32.win16;
    if win16.pid == 0 || win16.tasks.iter().any(|t| t.exit_code.is_none()) {
        return None;
    }
    cpu.bus
        .win32
        .processes
        .iter()
        .position(|p| p.id == win16.pid)
        .map(|k| (k, win16.exit_code as u32))
}

crate::state_fields!(Client {
    pid,
    tid,
    modules,
    queue,
    current
});
crate::state_fields!(Request {
    kind,
    tid,
    target,
    regs,
    args,
    sp,
    data32,
    names,
    module,
    held
});
crate::state_fields!(Alias {
    owner,
    source,
    window,
    pages,
    address,
    selector,
    based,
    users
});
crate::state_fields!(AliasUsers { flat, blocks, selectors });
crate::state_fields!(Link { data16, joined });
crate::state_fields!(Back {
    client,
    pid,
    tid,
    request,
    ctx,
    error,
    done,
    value
});

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::win16::global;
    use crate::win32::Process;
    use crate::win32::memory::{
        Memory, PAGE_READWRITE, PRIVATE, exhaust_test_pool, init_test_pool, is_pageable,
    };
    use crate::win32::system::{LDT_ENTRIES, LDT_OFFSET};

    /// Two processes with LDTs, the first Win16's own.
    pub(in crate::win16) fn alias_machine() -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        init_test_pool(&mut cpu.bus);
        for id in [1, 2] {
            let mut process = Process::default();
            process.id = id;
            process.memory = Memory::new(&mut cpu.bus).unwrap();
            let pages = (LDT_OFFSET + LDT_ENTRIES * 8).div_ceil(PAGE);
            process.system = process.memory.pages(&mut cpu.bus, pages).unwrap();
            cpu.bus.win32.processes.push(process);
        }
        cpu.bus.win32.win16.pid = 1;
        cpu.bus.win32.running = 1;
        cpu
    }

    #[test]
    fn a_shared_bios_selector_reaches_the_data_behind_the_flat_guard() {
        let mut cpu = alias_machine();
        let source = cpu.bus.win32.processes[0].system;
        let client = cpu.bus.win32.processes[1].system;
        let sel = cpu.bus.win32.win16.ldt.alloc(1).unwrap();
        let limit = 0xFFFF;
        let equipment = 0x410;
        assert!(write(&mut cpu, 1, equipment, &[0x42]));
        for base in [0, 0x400] {
            let offset = equipment - base;
            ldt::write_desc(
                &mut cpu,
                source,
                sel,
                ldt::segment(base, limit, ldt::ACCESS_DATA),
            );
            assert!(share_selector(&mut cpu, sel));

            let desc = ldt::read(&cpu, client, sel);
            let alias = ldt::base_of(desc);
            assert_ne!(alias, base);
            assert_eq!(ldt::limit_of(desc), limit);
            assert_eq!(read(&mut cpu, 2, alias + offset, 1), Some(vec![0x42]));
            with_memory(&mut cpu, 2, |memory, bus| {
                assert_eq!(memory.entry(bus, equipment).unwrap() & USER, 0);
                assert_eq!(memory.entry(bus, alias).unwrap() & USER, USER);
            });

            ldt::write_desc(&mut cpu, source, sel, 0);
            assert_eq!(ldt::read(&cpu, client, sel), 0);
            assert_eq!(read(&mut cpu, 2, alias + offset, 1), None);
        }
    }

    #[test]
    fn shared_video_and_flat_selectors_keep_their_bases() {
        let mut cpu = alias_machine();
        let source = cpu.bus.win32.processes[0].system;
        let client = cpu.bus.win32.processes[1].system;
        for (base, limit, big) in [(0xB8000, 0xFFFF, false), (0, u32::MAX, true)] {
            let sel = cpu.bus.win32.win16.ldt.alloc(1).unwrap();
            let desc = ldt::segment_sized(base, limit, ldt::ACCESS_DATA, big);
            ldt::write_desc(&mut cpu, source, sel, desc);

            assert!(share_selector(&mut cpu, sel));
            assert_eq!(ldt::read(&cpu, client, sel), desc);
            assert!(cpu.bus.win32.win16.aliases.is_empty());
        }
    }

    #[test]
    fn a_shared_map_ls_selector_uses_its_new_base_after_rebasing() {
        let mut cpu = alias_machine();
        let buffer = with_memory(&mut cpu, 2, |memory, bus| {
            let buffer = memory.reserve(None, 0x1_0000, PRIVATE, SHARED).unwrap();
            memory.commit_page(bus, buffer, PAGE_READWRITE).unwrap();
            memory.write(bus, buffer + 0x10, &[0xA5]).unwrap();
            buffer
        })
        .unwrap();
        let sel = (map_ls_from(&mut cpu, 2, buffer) >> 16) as u16;
        assert_ne!(sel, 0);
        assert!(share_selector(&mut cpu, sel));
        let client = cpu.bus.win32.processes[1].system;
        assert_eq!(ldt::base_of(ldt::read(&cpu, client, sel)), buffer);

        let win16_buffer = with_memory(&mut cpu, 1, |memory, bus| {
            let at = memory.reserve(None, 0x1_0000, SHARED, SYSTEM).unwrap();
            memory.commit_page(bus, at, PAGE_READWRITE).unwrap();
            at
        })
        .unwrap();
        for (base, value) in [(0x400, 0x42), (win16_buffer, 0x5C)] {
            assert!(write(&mut cpu, 1, base + 0x10, &[value]));
            assert!(crate::win16::dpmi::set_base(&mut cpu, sel, base));

            let shared = ldt::base_of(ldt::read(&cpu, client, sel));
            assert_eq!(read(&mut cpu, 2, shared + 0x10, 1), Some(vec![value]));
            assert_eq!(
                map_sl_for(&mut cpu, 2, (sel as u32) << 16 | 0x10),
                shared + 0x10
            );
        }
    }

    /// AllocSelector(0)'s selector gets its base and limit before it is
    /// present. In a client's task GetSelectorBase gives the base set, and
    /// the new limit makes the window again.
    #[test]
    fn a_selector_that_isnt_present_yet_keeps_its_window() {
        use crate::win16::dpmi;

        let mut cpu = alias_machine();
        cpu.bus.win32.win16.clients.push(Client {
            pid: 2,
            ..Client::default()
        });
        let buffer = with_memory(&mut cpu, 2, |m, bus| {
            let at = m.reserve(None, 2 * PAGE, PRIVATE, SHARED).unwrap();
            for i in 0..2 {
                m.commit_page(bus, at + i * PAGE, PAGE_READWRITE).unwrap();
                m.write(bus, at + i * PAGE, &[0xA5]).unwrap();
            }
            at
        })
        .unwrap();
        let sel = dpmi::alloc_run(&mut cpu, 0);
        assert_ne!(sel, 0);
        assert!(dpmi::set_base(&mut cpu, sel, buffer));
        assert_eq!(dpmi::base(&cpu, sel), buffer);
        assert!(dpmi::set_limit(&mut cpu, sel, 2 * PAGE - 1));
        assert_eq!(dpmi::base(&cpu, sel), buffer);
        let system = cpu.bus.win32.processes[0].system;
        let window = ldt::base_of(ldt::read(&cpu, system, sel));
        assert_ne!(window, buffer);
        assert_eq!(read(&mut cpu, 1, window + PAGE, 1), Some(vec![0xA5]));
    }

    /// Rewriting the Win16 selector releases the old Win32 descriptor
    /// window and its pin, but not a flat pointer MapSL has given out.
    #[test]
    fn a_rebased_shared_selector_releases_its_old_window() {
        let mut cpu = alias_machine();
        let a = with_memory(&mut cpu, 1, |m, bus| {
            let a = m.reserve(None, 3 * PAGE, PRIVATE, SHARED).unwrap();
            for i in 0..3 {
                let at = a + i * PAGE;
                m.commit_page(bus, at, PAGE_READWRITE).unwrap();
                m.write(bus, at, &[(i + 1) as u8]).unwrap();
            }
            a
        })
        .unwrap();
        let page_b = a + PAGE;
        let page_c = a + 2 * PAGE;
        let source = cpu.bus.win32.processes[0].system;
        let client = cpu.bus.win32.processes[1].system;
        let cr3 = cpu.bus.win32.processes[0].memory.cr3;
        let sel = cpu.bus.win32.win16.ldt.alloc(1).unwrap();
        let write = |cpu: &mut Cpu, base| {
            ldt::write_desc(cpu, source, sel, ldt::segment(base, PAGE - 1, ldt::ACCESS_DATA));
        };
        write(&mut cpu, a);
        assert!(share_selector(&mut cpu, sel));
        assert!(!is_pageable(&cpu.bus, cr3, a));

        write(&mut cpu, page_b);
        assert!(is_pageable(&cpu.bus, cr3, a), "old window still pins its page");
        assert!(!is_pageable(&cpu.bus, cr3, page_b));
        let flat_b = map_sl_for(&mut cpu, 2, (sel as u32) << 16);
        assert_eq!(flat_b, ldt::base_of(ldt::read(&cpu, client, sel)));
        write(&mut cpu, page_c);
        assert!(!is_pageable(&cpu.bus, cr3, page_b), "MapSL pointer was released");
        let current = ldt::base_of(ldt::read(&cpu, client, sel));
        assert_eq!(read(&mut cpu, 2, current, 1), Some(vec![3]));
        assert_eq!(read(&mut cpu, 2, flat_b, 1), Some(vec![2]));

        ldt::write_desc(&mut cpu, source, sel, 0);
        assert_eq!(ldt::read(&cpu, client, sel), 0);
        assert!(is_pageable(&cpu.bus, cr3, page_c));
        assert_eq!(read(&mut cpu, 2, current, 1), None);
        assert_eq!(read(&mut cpu, 2, flat_b, 1), Some(vec![2]));
    }

    /// Two allocations on one page can share the window and its pin.
    /// Returning one cannot unmap the other block's live pointer.
    #[test]
    fn a_map_sl_window_releases_its_last_global_heap_block() {
        let mut cpu = alias_machine();
        let heap = with_memory(&mut cpu, 1, |m, bus| {
            crate::win32::heap::Heap::create(m, bus, PAGE, PAGE).unwrap()
        })
        .unwrap();
        cpu.bus.win32.win16.heap = heap;
        let system = cpu.bus.win32.processes[0].system;
        let cr3 = cpu.bus.win32.processes[0].memory.cr3;
        let mut allocated = Vec::new();
        for value in [7, 9] {
            let base = global::take_memory(&mut cpu, 32).unwrap();
            assert!(write(&mut cpu, 1, base, &[value]));
            let sel = cpu.bus.win32.win16.ldt.alloc(1).unwrap();
            ldt::write_desc(&mut cpu, system, sel, ldt::segment(base, 31, ldt::ACCESS_DATA));
            let flat = map_sl_for(&mut cpu, 2, (sel as u32) << 16);
            assert_ne!(flat, 0);
            allocated.push((base, flat));
        }
        let [(a, flat_a), (b, flat_b)] = allocated[..] else {
            unreachable!();
        };
        assert_eq!(a / PAGE, b / PAGE);
        assert_eq!(flat_b - flat_a, b - a);
        assert_eq!(cpu.bus.win32.win16.aliases.len(), 1);
        assert!(global::give_memory(&mut cpu, a));
        assert!(!is_pageable(&cpu.bus, cr3, a));
        assert_eq!(read(&mut cpu, 2, flat_b, 1), Some(vec![9]));
        assert!(global::give_memory(&mut cpu, b));
        assert!(is_pageable(&cpu.bus, cr3, b));
        assert!(cpu.bus.win32.win16.aliases.is_empty());
        assert_eq!(read(&mut cpu, 2, flat_b, 1), None);
    }

    /// A page-granular descriptor can reach past the end of its heap
    /// block. Its real size identifies the owner even when a second
    /// block uses the same window and outlives it.
    #[test]
    fn a_map_sl_window_tracks_a_global_block_with_a_rounded_limit() {
        let mut cpu = alias_machine();
        let heap = with_memory(&mut cpu, 1, |m, bus| {
            crate::win32::heap::Heap::create(m, bus, 0, 0x40_0000).unwrap()
        })
        .unwrap();
        cpu.bus.win32.win16.heap = heap;
        let cr3 = cpu.bus.win32.processes[0].memory.cr3;
        assert_ne!(global::alloc(&mut cpu, 0, 32, 0, false), 0);
        let size = 0x10_0020;
        let large = global::alloc(&mut cpu, 0, size, 0, false);
        let (base, limit, _) = super::super::selector_base(&cpu, large).unwrap();
        assert_ne!(base % PAGE, 0);
        assert!(limit + 1 > size);

        let neighbor = global::alloc(&mut cpu, 0, 32, 0, false);
        let (after, _, _) = super::super::selector_base(&cpu, neighbor).unwrap();
        assert_eq!((base + size - 1) / PAGE, after / PAGE);
        assert!(write(&mut cpu, 1, after, &[17]));
        let flat = map_sl_for(&mut cpu, 2, (large as u32) << 16);
        let flat_neighbor = map_sl_for(&mut cpu, 2, (neighbor as u32) << 16);
        assert_ne!(flat, 0);
        assert_eq!(flat_neighbor - flat, after - base);

        assert!(global::free(&mut cpu, large));
        assert_eq!(read(&mut cpu, 2, flat_neighbor, 1), Some(vec![17]));
        assert!(global::free(&mut cpu, neighbor));
        assert!(is_pageable(&cpu.bus, cr3, base));
        assert!(cpu.bus.win32.win16.aliases.is_empty());
    }

    /// Most of the window was unmapped. Returning the alias must not
    /// allocate a page table for a gap in its reservation.
    #[test]
    fn a_sparse_alias_does_not_make_new_tables_when_released() {
        const TABLE_LEN: u32 = 0x40_0000;
        let mut cpu = alias_machine();
        let base = with_memory(&mut cpu, 1, |m, bus| {
            let base = m.reserve(None, 2 * TABLE_LEN, PRIVATE, SHARED).unwrap();
            m.commit_page(bus, base, PAGE_READWRITE).unwrap();
            base
        })
        .unwrap();
        let window = alias(&mut cpu, 1, base, 2 * TABLE_LEN, 2, 0).unwrap();
        let client = Memory::tables(cpu.bus.win32.processes[1].memory.cr3);
        let hole = window + TABLE_LEN;
        assert!(client.translate(&cpu.bus, window).is_some());
        assert!(client.entry_at(&cpu.bus, hole).is_none());

        unalias(&mut cpu, 0);
        assert!(client.translate(&cpu.bus, window).is_none());
        assert!(client.entry_at(&cpu.bus, hole).is_none());
        assert!(is_pageable(&cpu.bus, cpu.bus.win32.processes[0].memory.cr3, base));
    }

    /// There is already a table for the first page, but we run out of
    /// tables at the second mapped page, past a hole. Undo the first
    /// mapping, the reservation and both pins.
    #[test]
    fn a_failed_sparse_alias_rolls_back_its_entries_and_pins() {
        const TWO_TABLES: u32 = 0x80_0000;
        let mut cpu = alias_machine();
        let base = with_memory(&mut cpu, 1, |m, bus| {
            let base = m.reserve(None, TWO_TABLES + PAGE, PRIVATE, SHARED).unwrap();
            for at in [base, base + TWO_TABLES] {
                m.commit_page(bus, at, PAGE_READWRITE).unwrap();
            }
            base
        })
        .unwrap();
        with_memory(&mut cpu, 2, |m, bus| m.set_entry(bus, SHARED, 0).unwrap()).unwrap();
        exhaust_test_pool(&mut cpu.bus);

        assert_eq!(alias(&mut cpu, 1, base, TWO_TABLES + PAGE, 2, 0), None);
        let client = &cpu.bus.win32.processes[1].memory;
        assert_eq!(client.entry(&cpu.bus, SHARED), Some(0));
        assert_eq!(client.entry(&cpu.bus, SHARED + TWO_TABLES / 2), None);
        assert!(client.region(SHARED).is_none());
        assert!(cpu.bus.win32.win16.aliases.is_empty());
        let cr3 = cpu.bus.win32.processes[0].memory.cr3;
        for at in [base, base + TWO_TABLES] {
            assert!(is_pageable(&cpu.bus, cr3, at));
        }
    }

    fn tib_overwrites_shared_selector(cached: bool) {
        use crate::cpu::{CR0_PE, Descriptor, SegCache};

        let mut cpu = alias_machine();
        let base = with_memory(&mut cpu, 1, |m, bus| {
            let base = m.reserve(None, PAGE, PRIVATE, SHARED).unwrap();
            m.commit_page(bus, base, PAGE_READWRITE).unwrap();
            base
        })
        .unwrap();
        let source = &cpu.bus.win32.processes[0];
        let (source_system, cr3) = (source.system, source.memory.cr3);
        let client_system = cpu.bus.win32.processes[1].system;
        let sel = cpu.bus.win32.win16.ldt.alloc(1).unwrap();
        ldt::write_desc(
            &mut cpu,
            source_system,
            sel,
            ldt::segment(base, PAGE - 1, ldt::ACCESS_DATA),
        );
        assert!(share_selector(&mut cpu, sel));
        assert!(!is_pageable(&cpu.bus, cr3, base));
        let prior = Descriptor(ldt::read(&cpu, client_system, sel));
        cpu.cr0 |= CR0_PE;
        if cached {
            let cache = SegCache::from_descriptor(sel, prior.base(), prior.limit(), prior.attr());
            cpu.set_seg_cache(Seg::ES, cache);
        }

        let tib = PRIVATE + PAGE;
        crate::win32::system::set_tib(&mut cpu, client_system, sel, tib);
        assert_eq!(ldt::base_of(ldt::read(&cpu, client_system, sel)), tib);
        if cached {
            assert_eq!(cpu.seg_cache(Seg::ES).base, prior.base());
            assert_eq!(read(&mut cpu, 2, prior.base(), 1), Some(vec![0]));
            assert!(!is_pageable(&cpu.bus, cr3, base));
        } else {
            assert!(cpu.bus.win32.win16.aliases.is_empty());
            assert!(is_pageable(&cpu.bus, cr3, base));
            assert_eq!(read(&mut cpu, 2, prior.base(), 1), None);
        }
    }

    /// Making enough threads can overwrite a shared LDT entry with a
    /// TIB. Retire the window if the running thread hasn't cached it.
    #[test]
    fn a_new_tib_retires_the_uncached_shared_selector_it_overwrites() {
        tib_overwrites_shared_selector(false);
    }

    /// The descriptor's new owner doesn't invalidate a base that is
    /// still in a segment register of the running thread.
    #[test]
    fn a_new_tib_preserves_the_overwritten_selectors_cached_window() {
        tib_overwrites_shared_selector(true);
    }

    /// Thunk-compiled 32-bit code returns its target's result in EAX
    /// across the UnMapSLFixArray call that follows it.
    #[test]
    fn unmap_sl_fix_array_keeps_eax() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.set_eax(0x017D_0B3A);
        assert_eq!(unmap_sl_fix_array(&mut cpu, &[1, 0x0064_F51C]), Some(0x017D_0B3A));
    }
}
