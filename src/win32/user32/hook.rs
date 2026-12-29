//! Hooks: SetWindowsHookExA's procedures, which USER calls as it sends
//! messages, makes windows and gets messages (WH_CBT, WH_CALLWNDPROC,
//! WH_GETMESSAGE and the rest). A thread's chain is its own hooks, the
//! newest first, then the process's hooks for all threads; each hook
//! calls the next with CallNextHookEx.
//!
//! A hook isn't called again for the thread while it runs, as on
//! Windows: what its procedure does doesn't call it once more.
//!
//! A hook of another process's thread runs in that process. The DLL its
//! procedure is in, the `hmod` the hook was set with, is loaded there
//! first, its entry point run, and the procedure is at the same place
//! in it (`HookModule`). When the process has another DLL of the same
//! file name, from another folder, LoadLibrary gives that one
//! (`loader::load_module`): the hook isn't called there, as its
//! procedure isn't in that DLL. A DLL that doesn't load is tried again
//! at the hook's next call. What Windows does in either case isn't
//! known.
//!
//! The process holds one reference of the DLL for all of the hooks of
//! its threads that are in it. When no thread that still runs has one of
//! these hooks and none of their procedures runs, the reference goes at
//! the process's next chance: at the end of a hook's call, when a thread
//! takes a message, or in CallMsgFilterA (`due`). It waits while the
//! stack has no room for that (`unused`). A procedure whose thread
//! ended, or which an exception left, doesn't run any more. A procedure
//! that takes its own hook away and wants to stay loads its DLL once
//! more first, as Carmen Sandiego USA's QT2FIX.DLL does.

use super::{
    ERROR_INVALID_HOOK_HANDLE, ERROR_INVALID_PARAMETER, FALSE, TRUE, address_of, current_pid,
    current_tid, set_error, user,
};
use crate::cpu::{CR0_PG, Cpu};
use crate::savestate::Since;
use crate::win32::call::frame_size;
use crate::win32::loader::{
    ATTACHED, BUILTIN, DETACHED, LOAD_WITH_ALTERED_SEARCH_PATH, UNRESOLVED,
};
use crate::win32::task::{self, Next, Task};
use crate::win32::{Process, stubs};

pub const WH_MSGFILTER: i32 = -1;
pub const WH_JOURNALRECORD: i32 = 0;
pub const WH_JOURNALPLAYBACK: i32 = 1;
pub const WH_KEYBOARD: i32 = 2;
pub const WH_GETMESSAGE: i32 = 3;
pub const WH_CALLWNDPROC: i32 = 4;
pub const WH_CBT: i32 = 5;
pub const WH_SYSMSGFILTER: i32 = 6;
pub const WH_MOUSE: i32 = 7;
pub const WH_SHELL: i32 = 10;
pub const WH_FOREGROUNDIDLE: i32 = 11;
pub const WH_CALLWNDPROCRET: i32 = 12;
// Windows 95 has no low-level hooks (WH_KEYBOARD_LL 13, WH_MOUSE_LL
// 14): they came with Windows NT 4.0 SP3.
const WH_MAX: i32 = 12;

const ERROR_MOD_NOT_FOUND: u32 = 126;
const ERROR_INVALID_HOOK_FILTER: u32 = 1426;
const ERROR_INVALID_FILTER_PROC: u32 = 1427;
const ERROR_HOOK_NEEDS_HMOD: u32 = 1428;

/// Where hook handles start, and how far apart they are.
const HOOK_BASE: u32 = 0x2000_0000;

/// The W32 version that first keeps the DLLs of other processes' hooks.
pub const MODULES_SAVED: u16 = 123;

#[derive(Clone, Debug, Default)]
pub struct Hook {
    pub handle: u32,
    pub kind: i32,
    pub proc: u32,
    pub instance: u32,
    /// The thread it hooks, or 0 for all of its process's.
    pub tid: u32,
    pub pid: u32,
    /// For a hook of another process's thread, the path of the DLL its
    /// procedure is in; else empty.
    pub module: Since<MODULES_SAVED, String>,
}

/// A DLL loaded into a process for the hooks other processes set on its
/// threads: the process holds one reference of it.
#[derive(Clone, Debug, Default)]
pub struct HookModule {
    /// The process it was loaded into, its path and its base there.
    pub pid: u32,
    pub path: String,
    pub base: u32,
}

/// The hooks of `kind` that run for the thread `tid` of process `pid`,
/// in the order they are called.
fn chain(cpu: &Cpu, kind: i32) -> Vec<u32> {
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    if kind == WH_KEYBOARD && crate::win16::flat::desktop_hook_thread(cpu, tid) {
        return cpu
            .bus
            .win32
            .user
            .hooks
            .iter()
            .filter(|h| crate::win16::hook::desktop_keyboard_hook(cpu, h))
            .map(|h| h.handle)
            .collect();
    }
    chain_of(&cpu.bus.win32.user, tid, pid, kind)
}

fn chain_of(state: &super::State, tid: u32, pid: u32, kind: i32) -> Vec<u32> {
    let hooks = &state.hooks;
    let own = hooks.iter().filter(|h| h.kind == kind && h.tid == tid);
    let global = hooks
        .iter()
        .filter(|h| h.kind == kind && h.tid == 0 && h.pid == pid);
    own.chain(global).map(|h| h.handle).collect()
}

/// Whether a hook of `kind` would run for the thread `tid` of the process
/// `pid`, as `has` tells for the running thread.
pub fn runs_for(state: &super::State, tid: u32, pid: u32, kind: i32) -> bool {
    !state.in_hooks.contains(&(tid, kind)) && !chain_of(state, tid, pid, kind).is_empty()
}

/// Let the hooks of `kind` that the running thread is in be called again.
/// Whether it was in any. `enter` ends that.
pub fn leave(cpu: &mut Cpu, kind: i32) -> bool {
    let entry = (current_tid(cpu), kind);
    let in_hooks = &mut user(cpu).in_hooks;
    let last = in_hooks.iter().rposition(|&e| e == entry);
    last.map(|i| in_hooks.remove(i)).is_some()
}

pub fn enter(cpu: &mut Cpu, kind: i32) {
    let entry = (current_tid(cpu), kind);
    user(cpu).in_hooks.push(entry);
}

/// The first hook of `kind` that would run for the running thread now.
/// None while the thread is in hooks of `kind`, which aren't called
/// again for it meanwhile.
fn first(cpu: &Cpu, kind: i32) -> Option<u32> {
    let entry = (current_tid(cpu), kind);
    if cpu.bus.win32.user.in_hooks.contains(&entry) {
        return None;
    }
    chain(cpu, kind).first().copied()
}

/// Whether a hook of `kind` (WH_*, as a u32) would run for the running
/// thread now.
pub fn has(cpu: &Cpu, kind: u32) -> bool {
    first(cpu, kind as i32).is_some()
}

/// Whether a journal playback hook is set, by any thread: the system's
/// keys and mouse then come from it.
pub fn playing(cpu: &Cpu) -> bool {
    playing_in(&cpu.bus.win32.user)
}

pub fn playing_in(state: &super::State) -> bool {
    state.hooks.iter().any(|h| h.kind == WH_JOURNALPLAYBACK)
}

/// Whether CallHooks has something to do for `kind`: a hook would run
/// (`has`), or a hook's DLL can go from the process. A DLL can also go
/// while the thread is in hooks of `kind`: `unused` sees which
/// procedures run. A thread that left one without returning still
/// counts as in its hooks, and may have no other check than this one.
/// Only for a caller that does nothing else differently when there is
/// no hook. CallMsgFilterA does what CallHooks does without calling it,
/// and so needs only `FREE_ROOM`.
pub fn due(cpu: &Cpu, kind: u32) -> bool {
    has(cpu, kind) || unused(cpu, CALL_ROOM).is_some()
}

/// The room on the stack for letting go of a DLL: for the call that a
/// task makes to free it (`Next::Free`), which has no arguments, and in
/// that the one of its entry point, which has three. The entry points of
/// the DLLs that go with it are called one after the other.
const FREE_ROOM: u32 = frame_size(0) + frame_size(3);

/// The same with the call of CallHooks, which has four arguments, before
/// it.
const CALL_ROOM: u32 = frame_size(4) + FREE_ROOM;

/// The place of a DLL loaded into the running process that none of its
/// threads has a hook in any more, and none of whose procedures runs.
/// Which run is what the threads' calls say: one whose thread ended, or
/// which the program left by an exception, has no call.
///
/// None unless the `room` bytes below the stack pointer can be written
/// now, through the process's own page tables, and no page fault waits
/// for the function to return: the process would end where a frame
/// doesn't fit, though its stack could grow. A message taken before that
/// would go with it. The DLL can wait.
fn unused(cpu: &Cpu, room: u32) -> Option<usize> {
    let process = crate::win32::running(cpu)?;
    let state = &cpu.bus.win32.user;
    let alive = |tid: u32| {
        let mut threads = process.threads.iter();
        threads.any(|t| t.id == tid && t.exit_code.is_none())
    };
    let unused = state.hook_modules.iter().position(|m| {
        m.pid == process.id
            && !state
                .hooks
                .iter()
                .any(|h| *h.module == m.path && alive(h.tid))
            && !task::any_running(cpu, TASK_HOOK, |vars| vars.get(H_MODULE) == Some(&m.base))
    })?;
    let below = cpu.esp().wrapping_sub(room);
    let paged = cpu.cr0 & CR0_PG != 0 && cpu.cr3 == process.memory.cr3;
    let fits = paged && !cpu.bus.guest_faulted();
    (fits && process.memory.writable(&cpu.bus, below, room)).then_some(unused)
}

/// The id of the process of the thread `tid`.
fn process_of(cpu: &Cpu, tid: u32) -> Option<u32> {
    let win32 = &cpu.bus.win32;
    let (p, _) = crate::win32::thread::find(win32, tid)?;
    Some(win32.processes[p].id)
}

/// Call the hooks of `kind` with `code`, `wp` and `lp`, going on at
/// `step` with what the first returns.
pub fn call(cpu: &Cpu, kind: u32, code: u32, wp: u32, lp: u32, step: u16) -> Next {
    Next::call(address_of(cpu, "CallHooks"), &[kind, code, wp, lp], step)
}

const TASK_HOOK: u16 = 8;

/// The variables of a hook's call: its handle (0 when only DLLs go), kind,
/// code and arguments, whether it is the chain's first hook, the base of
/// the DLL loaded for it while its procedure there runs (else 0), and
/// what the hook returned.
const H_HANDLE: usize = 0;
const H_KIND: usize = 1;
const H_CODE: usize = 2;
const H_WP: usize = 3;
const H_LP: usize = 4;
const H_FIRST: usize = 5;
const H_MODULE: usize = 6;
const H_RESULT: usize = 7;
const H_DESKTOP: usize = 8;

/// CallHooks(kind, code, wParam, lParam): USER's own function, which calls
/// the first hook of the chain; 0 when there is none, or while the thread
/// is in hooks of `kind`. Any DLL of a hook that can go from the process
/// goes then. With no hook to call, that leaves `in_hooks` as it is: if
/// the thread isn't in hooks of `kind`, those that are set while the
/// DLL's entry point runs are called, and an entry point left without
/// returning doesn't turn them off.
pub fn call_hooks(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let first = first(cpu, args[0] as i32);
    if first.is_none() && unused(cpu, FREE_ROOM).is_none() {
        return Some(0);
    }
    let (handle, is_first) = (first.unwrap_or(0), first.is_some() as u32);
    task::start(
        cpu,
        TASK_HOOK,
        vec![handle, args[0], args[1], args[2], args[3], is_first],
        0,
    )
}

/// The desktop's client takes a key for its Win16 DLL hooks without
/// passing a keyboard message to an application.
pub fn call_desktop_keyboard(cpu: &mut Cpu, key: u32, bits: u32) -> Option<u32> {
    let Some(handle) = first(cpu, WH_KEYBOARD) else {
        crate::win16::flat::desktop_hook_done(cpu);
        return Some(0);
    };
    task::start(
        cpu,
        TASK_HOOK,
        vec![handle, WH_KEYBOARD as u32, 0, key, bits, 1, 0, 0, 1],
        0,
    )
}

/// CallNextHookEx(hook, code, wParam, lParam): the next hook of the
/// chain, or 0 at its end.
pub fn call_next_hook_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    let state = user(cpu);
    let kind = match state.hooks.iter().find(|h| h.handle == handle) {
        Some(h) => h.kind,
        None => {
            // A hook that has gone: what follows it can't be known.
            return Some(0);
        }
    };
    let Some(next) = after(cpu, kind, handle) else {
        return Some(0);
    };
    task::start(
        cpu,
        TASK_HOOK,
        vec![next, kind as u32, args[1], args[2], args[3], 0],
        0,
    )
}

/// The hook after `handle` in the chain of `kind`.
fn after(cpu: &Cpu, kind: i32, handle: u32) -> Option<u32> {
    let list = chain(cpu, kind);
    let i = list.iter().position(|&h| h == handle)?;
    list.get(i + 1).copied()
}

/// The hook after `handle`, a hook another process set on the running
/// thread, in the chain of `kind` as it is now. `handle` may have gone
/// while its DLL loaded, and others with it. The thread's hooks are in
/// the order of their handles, the highest first, so its older ones
/// come after it, then those for all threads. So a hook of the thread
/// that was added meanwhile isn't called, but one for all threads can
/// be, as it can after CallNextHookEx.
fn after_foreign(cpu: &Cpu, kind: i32, handle: u32) -> Option<u32> {
    let next = |h: &u32| *h < handle || hook(cpu, *h).is_some_and(|h| h.tid == 0);
    chain(cpu, kind).into_iter().find(next)
}

/// The steps of a hook's call.
const STEP_START: u16 = 0;
const STEP_RETURNED: u16 = 1;
const STEP_LOADED: u16 = 2;
const STEP_LET_GO: u16 = 3;
const STEP_FREED: u16 = 4;
const STEP_PASSED: u16 = 5;

/// A hook's call: the thread is in hooks of its kind while the first
/// runs.
pub fn call_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        STEP_START => {
            if t.var(H_FIRST) != 0 {
                let entry = (current_tid(cpu), t.var(H_KIND) as i32);
                user(cpu).in_hooks.push(entry);
            }
            call_hook(cpu, t)
        }
        STEP_LOADED => {
            if value == 0 {
                // Its DLL doesn't load here.
                return call_next(cpu, t);
            }
            // None if the hook went while the DLL's entry point ran, or
            // can't be called in what loaded (`usable`): the next hook is
            // called.
            let path = hook(cpu, t.var(H_HANDLE)).map(|h| h.module.0);
            let path = path.filter(|path| usable(cpu, value, path));
            let step = if path.is_some() {
                STEP_LET_GO
            } else {
                STEP_PASSED
            };
            let (pid, base) = (current_pid(cpu), value);
            let modules = &mut user(cpu).hook_modules;
            if let Some(path) = path
                && !modules.iter().any(|m| m.pid == pid && m.path == path)
            {
                modules.push(HookModule { pid, path, base });
                return call_hook(cpu, t);
            }
            // With its hook gone, or for a DLL the hook can't be called
            // in, nothing needs this reference. Nor does anything when a
            // call of another thread's hook took one meanwhile: the
            // process has that one for its hooks.
            Next::Free { module: base, step }
        }
        // The hook can also have gone while the reference went.
        STEP_LET_GO if hook(cpu, t.var(H_HANDLE)).is_some() => call_hook(cpu, t),
        STEP_LET_GO | STEP_PASSED => call_next(cpu, t),
        STEP_FREED => free_modules(cpu, t),
        _ => {
            debug_assert_eq!(t.step, STEP_RETURNED);
            t.set(H_MODULE, 0);
            t.set(H_RESULT, value);
            free_modules(cpu, t)
        }
    }
}

/// The hook `handle`, if it is still there.
fn hook(cpu: &Cpu, handle: u32) -> Option<Hook> {
    let hooks = &cpu.bus.win32.user.hooks;
    hooks.iter().find(|h| h.handle == handle).cloned()
}

/// Whether a hook whose procedure is in the file `path` can be called in
/// the running process's module at `base`. The module is that file,
/// whichever of its long and short names each was loaded by, and it is
/// `ready`.
///
/// LoadLibrary gives a DLL loaded already at once, though its entry point
/// still runs. A DLL whose entry point fails isn't loaded, so a reference
/// taken before that mustn't keep it. On Windows, another thread's
/// LoadLibrary waits for the entry point. What a call that the entry
/// point itself sets off does there isn't known.
///
/// LoadLibrary also gives a DLL that a FreeLibrary still under way lets
/// go of. A reference taken then keeps that DLL, but the DLLs it imports
/// from have lost its references (`loader::release`) and can still go.
fn usable(cpu: &Cpu, base: u32, path: &str) -> bool {
    let Some(process) = crate::win32::running(cpu) else {
        return false;
    };
    let short = |p: &str| crate::win32::kernel32::path::short_path(cpu, p);
    let module = process.modules.iter().find(|m| m.base == base);
    module.is_some_and(|m| short(&m.path).eq_ignore_ascii_case(&short(path)))
        && ready(process, base, &mut Vec::new())
}

/// Whether code in the module at `base` can be called. It mustn't be in
/// `Process::unloading`, the modules let go of that a FreeLibrary's chain
/// isn't done with, even if a load took it again since. A chain that was
/// left unfinished leaves them there until the next FreeLibrary has
/// taken them over and its chain is done. The module's entry point, if
/// it has one, must have returned TRUE to DLL_PROCESS_ATTACH. The DLLs
/// that a module still attached imports from aren't looked at.
///
/// A DLL told that it goes (DLL_PROCESS_DETACH) stays if a load takes it
/// again meanwhile. Its entry point isn't called again for that, and the
/// DLLs it imports from have lost its references. It is ready once that
/// FreeLibrary is done, if those DLLs are ready. While the process ends,
/// a DLL that was told so isn't ready.
///
/// A module without an entry point is ready when those it imports from
/// are: the load that maps it runs the entry points of those it maps as
/// well, and fails if one of them does.
///
/// A built-in DLL stays mapped as it goes, and its functions go on
/// working (`loader::unmap`), so it is always ready. One with a `term`
/// (MSVCRT.DLL) isn't while it goes or once it has gone: `term` takes
/// the heap its functions need, and its variables are emptied.
///
/// A module loaded without its imports (DONT_RESOLVE_DLL_REFERENCES) is
/// never ready: they aren't bound, and its entry point wasn't called.
/// What Windows does in these cases isn't known. `seen` has the modules
/// looked at already, as modules can import from each other.
fn ready(process: &Process, base: u32, seen: &mut Vec<u32>) -> bool {
    if seen.contains(&base) {
        return true;
    }
    seen.push(base);
    let module = process.modules.iter().find(|m| m.base == base);
    if module.is_none_or(|m| m.flags & BUILTIN != 0) {
        let mut builtin = stubs::DLLS.iter();
        if builtin.any(|dll| dll.base == base && dll.term.is_none()) {
            return true;
        }
    }
    if process.unloading.iter().flatten().any(|&b| b == base) {
        return false;
    }
    let Some(module) = module else {
        return false;
    };
    if module.flags & UNRESOLVED != 0 {
        return false;
    }
    if module.entry != 0 {
        if module.flags & ATTACHED != 0 {
            return true;
        }
        if module.flags & DETACHED == 0 || process.exiting {
            return false;
        }
    }
    module.deps.iter().all(|&dep| ready(process, dep, seen))
}

/// The last references of the process `pid` to the modules at `bases`
/// went, its hooks' among them. A program takes one of those when it
/// frees a DLL more often than it loaded it: a later FreeLibrary for the
/// hooks would take a reference that isn't theirs, and their procedures
/// may be gone. The next call of such a hook loads its DLL again. What
/// Windows does then isn't known.
pub fn modules_freed(cpu: &mut Cpu, pid: u32, bases: &[u32]) {
    let modules = &mut user(cpu).hook_modules;
    modules.retain(|m| m.pid != pid || !bases.contains(&m.base));
}

/// Call the hook after the one the task is at, a hook another process
/// set that isn't called. The chain is looked at only now, after any
/// load and FreeLibrary of that hook's DLL have returned: the entry
/// points they run can take hooks away.
fn call_next(cpu: &mut Cpu, t: &mut Task) -> Next {
    let next = after_foreign(cpu, t.var(H_KIND) as i32, t.var(H_HANDLE));
    t.set(H_HANDLE, next.unwrap_or(0));
    call_hook(cpu, t)
}

/// Call the procedure of the hook the task is at. A hook of another
/// process's gets its DLL loaded first, if the process hasn't it for a
/// hook yet. With no hook (0), the call is done.
fn call_hook(cpu: &mut Cpu, t: &mut Task) -> Next {
    let Some(hook) = hook(cpu, t.var(H_HANDLE)) else {
        return free_modules(cpu, t);
    };
    let args = [t.var(H_CODE), t.var(H_WP), t.var(H_LP)];
    if hook.module.is_empty() {
        return Next::call(hook.proc, &args, STEP_RETURNED);
    }
    let pid = current_pid(cpu);
    let mut modules = cpu.bus.win32.user.hook_modules.iter();
    let found = modules.find(|m| m.pid == pid && m.path == *hook.module);
    if let Some(base) = found.map(|m| m.base) {
        t.set(H_MODULE, base);
        let proc = base.wrapping_add(hook.proc.wrapping_sub(hook.instance));
        return Next::call(proc, &args, STEP_RETURNED);
    }
    // Not a call of LoadLibraryExA: another thread could run between its
    // return and `STEP_LOADED`. If its FreeLibrary had let go of the
    // DLL, it would keep the DLL for this reference, but not those the
    // DLL imports from, which `usable` doesn't look at if it is attached.
    Next::Load {
        name: hook.module.0,
        flags: LOAD_WITH_ALTERED_SEARCH_PATH,
        step: STEP_LOADED,
    }
}

/// The hook's call is done: the DLLs of hooks that can go from the
/// process go, one after the other, then the call returns. The stack
/// pointer is where it was when the call's task started, also after a
/// hook's procedure or a free has returned (`call::returned`). So
/// CallHooks's own call is above it, and only the calls in `FREE_ROOM`
/// are still to come. A DLL there is no room for stays.
fn free_modules(cpu: &mut Cpu, t: &mut Task) -> Next {
    if let Some(i) = unused(cpu, FREE_ROOM) {
        let module = user(cpu).hook_modules.remove(i).base;
        let step = STEP_FREED;
        return Next::Free { module, step };
    }
    if t.var(H_FIRST) != 0 {
        let entry = (current_tid(cpu), t.var(H_KIND) as i32);
        let in_hooks = &mut user(cpu).in_hooks;
        if let Some(i) = in_hooks.iter().rposition(|&e| e == entry) {
            in_hooks.remove(i);
        }
    }
    if t.var(H_DESKTOP) != 0 {
        crate::win16::flat::desktop_hook_done(cpu);
    }
    Next::Done(t.var(H_RESULT))
}

/// The process `pid` ended: the hooks it set go, and what its hooked
/// threads had loaded.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    let state = user(cpu);
    state.hooks.retain(|h| h.pid != pid);
    state.hook_modules.retain(|m| m.pid != pid);
}

/// SetWindowsHookExA(kind, proc, instance, tid): the hook's handle.
pub fn set_windows_hook_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[kind, proc, instance, tid] = args else {
        unreachable!()
    };
    let kind = kind as i32;
    if !(WH_MSGFILTER..=WH_MAX).contains(&kind) {
        set_error(cpu, ERROR_INVALID_HOOK_FILTER);
        return Some(0);
    }
    if proc == 0 {
        set_error(cpu, ERROR_INVALID_FILTER_PROC);
        return Some(0);
    }
    if tid == 0 && instance == 0 {
        set_error(cpu, ERROR_HOOK_NEEDS_HMOD);
        return Some(0);
    }
    if tid != 0 && crate::win32::thread::find(&cpu.bus.win32, tid).is_none() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let mut module = String::new();
    if tid != 0 && process_of(cpu, tid) != Some(current_pid(cpu)) {
        if instance == 0 {
            set_error(cpu, ERROR_HOOK_NEEDS_HMOD);
            return Some(0);
        }
        let modules = &crate::win32::process(cpu).modules;
        match modules.iter().find(|m| m.base == instance) {
            Some(m) => module = m.path.clone(),
            None => {
                set_error(cpu, ERROR_MOD_NOT_FOUND);
                return Some(0);
            }
        }
    }
    Some(add(cpu, kind, proc, instance, tid, module))
}

fn add(cpu: &mut Cpu, kind: i32, proc: u32, instance: u32, tid: u32, module: String) -> u32 {
    let pid = current_pid(cpu);
    let state = user(cpu);
    state.last_hook += 1;
    let handle = HOOK_BASE + state.last_hook;
    state.hooks.insert(
        0,
        Hook {
            handle,
            kind,
            proc,
            instance,
            tid,
            pid,
            module: Since(module),
        },
    );
    handle
}

/// SetWindowsHookA(kind, proc): a hook of the running thread.
pub fn set_windows_hook(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let kind = args[0] as i32;
    if !(WH_MSGFILTER..=WH_MAX).contains(&kind) {
        set_error(cpu, ERROR_INVALID_HOOK_FILTER);
        return Some(0);
    }
    let tid = current_tid(cpu);
    Some(add(cpu, kind, args[1], 0, tid, String::new()))
}

/// UnhookWindowsHookEx(hook).
pub fn unhook_windows_hook_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let state = user(cpu);
    match state.hooks.iter().position(|h| h.handle == args[0]) {
        Some(i) => {
            state.hooks.remove(i);
            Some(TRUE)
        }
        None => {
            set_error(cpu, ERROR_INVALID_HOOK_HANDLE);
            Some(FALSE)
        }
    }
}

/// UnhookWindowsHook(kind, proc).
pub fn unhook_windows_hook(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (kind, proc) = (args[0] as i32, args[1]);
    let tid = current_tid(cpu);
    let state = user(cpu);
    match state
        .hooks
        .iter()
        .position(|h| h.kind == kind && h.proc == proc && h.tid == tid)
    {
        Some(i) => {
            state.hooks.remove(i);
            Some(TRUE)
        }
        None => {
            set_error(cpu, ERROR_INVALID_HOOK_HANDLE);
            Some(FALSE)
        }
    }
}

/// CallMsgFilterA(msg, code): the WH_MSGFILTER hooks' answer, whether
/// they handled the message.
pub fn call_msg_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !due(cpu, WH_MSGFILTER as u32) {
        return Some(FALSE);
    }
    call_hooks(cpu, &[WH_MSGFILTER as u32, args[1], 0, args[0]])
}

crate::state_fields!(Hook {
    handle,
    kind,
    proc,
    instance,
    tid,
    pid,
    module
});

crate::state_fields!(HookModule { pid, path, base });
