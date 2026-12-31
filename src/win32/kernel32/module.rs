//! Modules: loading and freeing DLLs, their entry points, the functions
//! they export, their resources, and the system's version.
//!
//! A DLL's entry point (DllMain) learns that the process or a thread
//! starts or ends. Those calls into the program go one after the other
//! through `call::call`, a chain whose state is the call's data: what
//! happens when it is done (`then`), its argument, the reason and
//! reserved argument DllMain gets, the next module, and the modules'
//! bases. `run_chain` makes the next call, or when none is left, does
//! what the chain was for (`done`).
//!
//! FreeLibrary works as Wine's LdrUnloadDll does. One made while another
//! one's chain runs, as from a DllMain, only takes references away, and
//! the modules whose last one went join those the outermost FreeLibrary
//! frees (`Process::unloading`). Its chain tells each of them that it is
//! detached, after the DllMain that freed it has returned, and only then
//! are they unmapped.

use super::{
    ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, ERROR_PROC_NOT_FOUND, FALSE, TRUE, set_error,
    string_at,
};
use crate::cpu::Cpu;
use crate::win32::call::{self, Call, DLL_NOTIFIED, RESOURCE_ENUMERATED};
use crate::win32::loader::{
    self, ATTACHED, DETACHED, ERROR_DLL_INIT_FAILED, LOAD_WITH_ALTERED_SEARCH_PATH, Loader,
    NO_THREAD_CALLS, Wanted,
};
use crate::win32::{process, running, thread, with_process};

/// DllMain's reasons.
const DLL_PROCESS_DETACH: u32 = 0;
const DLL_PROCESS_ATTACH: u32 = 1;
const DLL_THREAD_DETACH: u32 = 3;

/// What a chain of DllMain calls does when it is done, with its
/// argument: go to the program's entry point (its address); return from
/// LoadLibrary (the module); unmap the modules freed and return (TRUE, or
/// 0 for a load that failed); end the thread or the process (the exit
/// code); unmap the modules and end the thread (the exit code); go on
/// opening an installable driver (the module, winmm/driver.rs).
const THEN_START: u32 = 0;
const THEN_LOAD: u32 = 1;
const THEN_FREE: u32 = 2;
const THEN_EXIT_THREAD: u32 = 3;
const THEN_EXIT_PROCESS: u32 = 4;
const THEN_FREE_EXIT: u32 = 5;
const THEN_DRIVER: u32 = 6;
const THEN_FREE_SYSTEM: u32 = 7;

/// The W32 version whose processes first keep the modules the outermost
/// FreeLibrary frees (`Process::unloading`). A state saved before it
/// during a FreeLibrary's chain finishes it with the modules the chain
/// names.
pub(in crate::win32) const UNLOADING_SAVED: u16 = 102;

/// The places in a chain's data.
const THEN: usize = 0;
const ARG: usize = 1;
const REASON: usize = 2;
const RESERVED: usize = 3;
const NEXT: usize = 4;
const LIST: usize = 5;

/// A chain's data: `then` with `arg`, DllMain's `reason` and `reserved`
/// argument, for the modules at `bases`.
fn chain(then: u32, arg: u32, reason: u32, reserved: u32, bases: &[u32]) -> Vec<u32> {
    let mut data = vec![then, arg, reason, reserved, 0];
    data.extend_from_slice(bases);
    data
}

/// Call the next module's entry point the chain `data` has left, or when
/// none is left, do what it was for. `resume` is where the function that
/// started it returns to.
fn run_chain(cpu: &mut Cpu, resume: (u32, u32), mut data: Vec<u32>) {
    let reason = data[REASON];
    let freeing = matches!(data[THEN], THEN_FREE | THEN_FREE_EXIT | THEN_FREE_SYSTEM);
    while data[NEXT] as usize + LIST < data.len() {
        let base = data[LIST + data[NEXT] as usize];
        data[NEXT] += 1;
        let Some(module) = process(cpu).modules.iter_mut().find(|m| m.base == base) else {
            continue;
        };
        let attached = module.flags & ATTACHED != 0;
        let wanted = match reason {
            DLL_PROCESS_ATTACH => !attached,
            // A FreeLibrary's chain passes over a module that a load
            // took again while it ran, as Wine's process_detach does.
            DLL_PROCESS_DETACH => attached && !(freeing && module.refs > 0),
            _ => attached && module.flags & NO_THREAD_CALLS == 0,
        };
        if module.entry == 0 || !wanted {
            continue;
        }
        // A DLL counts as detached once its DLL_PROCESS_DETACH starts, as
        // in Wine's process_detach, so a FreeLibrary it makes that frees
        // it again doesn't tell it a second time.
        if reason == DLL_PROCESS_DETACH {
            module.flags &= !ATTACHED;
            module.flags |= DETACHED;
        }
        let (entry, reserved) = (module.entry, data[RESERVED]);
        if !call::call(
            cpu,
            entry,
            &[base, reason, reserved],
            DLL_NOTIFIED,
            resume,
            data,
        ) {
            crate::win32::fatal(cpu, "a thread's stack isn't there", None);
        }
        return;
    }
    done(cpu, resume, data);
}

/// A DLL's entry point returned `value`: the chain goes on. A DLL that
/// fails DLL_PROCESS_ATTACH fails LoadLibrary, or the process if it came
/// with the program.
pub(in crate::win32) fn notified(cpu: &mut Cpu, value: u32, call: Call) {
    let data = call.data;
    let base = data[LIST + data[NEXT] as usize - 1];
    let reason = data[REASON];
    if reason == DLL_PROCESS_ATTACH && value == 0 {
        attach_failed(cpu, call.resume, &data, base);
        return;
    }
    // A DLL is attached once its DLL_PROCESS_ATTACH returns, and detached
    // from when its DLL_PROCESS_DETACH starts (`run_chain`).
    if reason == DLL_PROCESS_ATTACH
        && let Some(m) = process(cpu).modules.iter_mut().find(|m| m.base == base)
    {
        m.flags |= ATTACHED;
    }
    run_chain(cpu, call.resume, data);
}

/// The DLL at `base` returned FALSE to DLL_PROCESS_ATTACH. One loaded
/// with the program ends it, as on Windows 95; for LoadLibrary, the
/// modules it loaded are freed again (those whose entry points ran learn
/// that they are detached), and it fails.
fn attach_failed(cpu: &mut Cpu, resume: (u32, u32), data: &[u32], base: u32) {
    if data[THEN] == THEN_START {
        let path = process(cpu)
            .modules
            .iter()
            .find(|m| m.base == base)
            .map_or(String::new(), |m| m.path.clone());
        let message = format!(
            "Initialization of the dynamic link library {} failed. The process is terminating abnormally.",
            path
        );
        cpu.bus.log_string(&format!("[W32] {}", message));
        crate::win32::say(cpu, &message);
        crate::win32::exit(cpu, crate::win32::FAILED);
        return;
    }
    free_module(cpu, data[ARG], THEN_FREE, 0, resume);
}

/// What a chain was for, now that the entry points have run.
fn done(cpu: &mut Cpu, resume: (u32, u32), data: Vec<u32>) {
    let arg = data[ARG];
    match data[THEN] {
        THEN_START => cpu.set_eip(arg),
        THEN_LOAD => call::finish(cpu, resume, arg),
        THEN_DRIVER => crate::win32::winmm::driver::loaded(cpu, resume, arg),
        THEN_FREE | THEN_FREE_EXIT | THEN_FREE_SYSTEM => {
            let p = process(cpu);
            let bases = p
                .unloading
                .get_or_insert_with(|| data[LIST..].to_vec())
                .clone();
            // The modules that a FreeLibrary made by an entry point let
            // go of and that haven't learned yet that they are detached.
            let left: Vec<u32> = bases
                .iter()
                .copied()
                .filter(|&base| {
                    p.modules.iter().any(|m| {
                        m.base == base && m.refs == 0 && m.entry != 0 && m.flags & ATTACHED != 0
                    })
                })
                .collect();
            if !left.is_empty() {
                let data = chain(data[THEN], arg, DLL_PROCESS_DETACH, 0, &left);
                run_chain(cpu, resume, data);
                return;
            }
            *p.unloading = None;
            with_process(cpu, |p, bus| {
                let mut memory = std::mem::take(&mut p.memory);
                // An entry point that ran may have loaded one again.
                for base in bases {
                    if p.modules.iter().any(|m| m.base == base && m.refs == 0) {
                        loader::unmap(bus, &mut memory, p, base);
                    }
                }
                p.memory = memory;
            });
            cpu.tlb.flush();
            freed(cpu, resume, data[THEN], arg);
        }
        THEN_EXIT_THREAD => thread::exit_current(cpu, arg),
        _ => crate::win32::exit(cpu, arg),
    }
}

/// The main thread's start when the DLLs that came with the program have
/// entry points: each learns that the process starts, those a DLL
/// imports from before it, then the program's entry point (in EAX) runs.
pub(super) fn process_start(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::console::apply_startup_title(cpu);
    let entry = cpu.eax();
    let bases: Vec<u32> = process(cpu)
        .modules
        .iter()
        .filter(|m| m.entry != 0 && m.flags & ATTACHED == 0)
        .map(|m| m.base)
        .collect();
    // DllMain's reserved argument is not NULL for a DLL that came with
    // the program.
    let data = chain(THEN_START, entry, DLL_PROCESS_ATTACH, 1, &bases);
    run_chain(cpu, call::here(cpu), data);
    None
}

/// The running thread ends with `code` (ExitThread, or its function
/// returned): the DLLs learn of it, last loaded first, then it ends. The
/// last thread to end ends the process, as ExitProcess.
pub(super) fn exit_thread(cpu: &mut Cpu, code: u32) {
    let process = process(cpu);
    let current = process.current;
    let others = process
        .threads
        .iter()
        .enumerate()
        .any(|(i, t)| Some(i) != current && t.exit_code.is_none());
    if !others {
        exit_process(cpu, code);
        return;
    }
    if process.exiting {
        thread::exit_current(cpu, code);
        return;
    }
    let bases: Vec<u32> = process.modules.iter().rev().map(|m| m.base).collect();
    let data = chain(THEN_EXIT_THREAD, code, DLL_THREAD_DETACH, 0, &bases);
    thread::prepare_detach(cpu);
    run_chain(cpu, call::here(cpu), data);
}

/// ExitProcess(code): the other threads end, the DLLs learn that the
/// process ends, last loaded first, then it ends.
pub(super) fn exit_process(cpu: &mut Cpu, code: u32) {
    if process(cpu).exiting {
        crate::win32::exit(cpu, code);
        return;
    }
    process(cpu).exiting = true;
    let win32 = &mut cpu.bus.win32;
    let p = win32.running;
    let current = win32.processes[p].current;
    for t in 0..win32.processes[p].threads.len() {
        if Some(t) != current {
            thread::end(cpu, p, t, code);
        }
    }
    let bases: Vec<u32> = process(cpu).modules.iter().rev().map(|m| m.base).collect();
    // Not NULL: the process ends.
    let data = chain(THEN_EXIT_PROCESS, code, DLL_PROCESS_DETACH, 1, &bases);
    run_chain(cpu, call::here(cpu), data);
}

/// LoadLibraryA(name).
pub(super) fn load_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    load(cpu, args[0], 0)
}

/// LoadLibraryExA(name, file, flags): Windows 95 ignores the file
/// handle, which must be NULL.
pub(super) fn load_library_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    load(cpu, args[0], args[2])
}

/// Load the module whose name is at `name` (loader.rs) with `flags`: the
/// DLLs it mapped learn that they are loaded, those it imports from
/// first, and their entry points may fail it. Its base, or 0 with the
/// error set.
fn load(cpu: &mut Cpu, name: u32, flags: u32) -> Option<u32> {
    if name == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let name = string_at(cpu, name)?;
    load_name(cpu, &name, flags, THEN_LOAD)
}

/// LoadLibraryExA(name, NULL, flags) for a function of another DLL that
/// gets the name as a wide string at `name`, such as OLE32's
/// CoLoadLibrary. Windows 9x has no LoadLibraryW, so the name goes to
/// the ANSI code page first, as WideCharToMultiByte converts it. The
/// module's base, or 0 with the error set, returned to the program once
/// the DLLs' entry points have run; None, with nothing loaded, when a
/// page of the name isn't there, so that the call runs again.
pub(in crate::win32) fn load_library_wide(cpu: &mut Cpu, name: u32, flags: u32) -> Option<u32> {
    if name == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let units = super::text::read_wide_string(cpu, name)?;
    let name = crate::dosstr::from_bytes(&super::text::wide_to_ansi(cpu, &units));
    load_name(cpu, &name, flags, THEN_LOAD)
}

/// FreeLibrary(module) for a function of another DLL that frees a
/// module as FreeLibrary does, such as OLE32's CoFreeLibrary.
pub(in crate::win32) fn free_library_handle(cpu: &mut Cpu, module: u32) -> Option<u32> {
    free(cpu, module, THEN_FREE, TRUE)
}

/// Load the DLL of an installable driver, `name`, for OpenDriver, as
/// LoadLibrary does: winmm's `driver::loaded` goes on with its base, or
/// 0, once the DLLs' entry points have run. A DLL whose entry point fails
/// makes OpenDriver return 0.
pub(in crate::win32) fn load_driver(cpu: &mut Cpu, name: &str) {
    if let Some(base) = load_name(cpu, name, 0, THEN_DRIVER) {
        crate::win32::winmm::driver::loaded(cpu, call::here(cpu), base);
    }
}

/// FreeLibrary for the system, from a call's continuation or a task's
/// step: the module at `module` loses a reference, and when the DLLs'
/// entry points have run `value` returns to `resume`. The last error stays
/// as it is, also for 0. While the process ends, nothing is freed (`free`).
pub(in crate::win32) fn free_then(cpu: &mut Cpu, module: u32, resume: (u32, u32), value: u32) {
    if process(cpu).exiting {
        call::finish(cpu, resume, value);
        return;
    }
    free_module(cpu, module, THEN_FREE_SYSTEM, value, resume);
}

/// The module at `module` loses a reference, and `then` (THEN_FREE,
/// THEN_FREE_EXIT or THEN_FREE_SYSTEM) goes on with `arg` from `resume`. The outermost free
/// starts a chain that tells the modules whose last reference went that
/// they are detached, and then unmaps them (`done`). A free made while
/// that chain runs adds the modules it lets go of to the chain's and
/// goes on at once, as Wine's LdrUnloadDll detaches and unmaps modules
/// only when `free_lib_count` says it is the outermost.
///
/// A chain that no thread runs any more, because its thread ended in a
/// DllMain or an exception unwound past the call, leaves its modules in
/// `Process::unloading`. The next free is then the outermost again and
/// takes them over, rather than every later free only lowering counts.
fn free_module(cpu: &mut Cpu, module: u32, then: u32, arg: u32, resume: (u32, u32)) {
    let p = process(cpu);
    let outermost = p.unloading.is_none() || !free_chain_runs(p);
    let mut bases = p.unloading.take().unwrap_or_default();
    loader::release(p, module, &mut bases);
    *p.unloading = Some(bases.clone());
    // Those without a reference: a load can have taken another one again.
    let gone = |base: &u32| p.modules.iter().any(|m| m.base == *base && m.refs == 0);
    let gone: Vec<u32> = bases.iter().copied().filter(gone).collect();
    let pid = p.id;
    crate::win32::user32::hook::modules_freed(cpu, pid, &gone);
    if outermost {
        let data = chain(then, arg, DLL_PROCESS_DETACH, 0, &bases);
        run_chain(cpu, resume, data);
    } else {
        freed(cpu, resume, then, arg);
    }
}

/// Whether a FreeLibrary's chain of DllMain calls is under way: one of
/// the process's threads waits for an entry point the chain called to
/// return. An ended thread's calls are gone (`thread::end`), and so are
/// those an exception unwound past (`call::unwound_to`).
fn free_chain_runs(p: &crate::win32::Process) -> bool {
    p.threads.iter().flat_map(|t| &t.calls).any(|c| {
        c.then == DLL_NOTIFIED && matches!(c.data.get(THEN), Some(&(THEN_FREE | THEN_FREE_EXIT | THEN_FREE_SYSTEM)))
    })
}

/// What a free does once its modules have gone, or at once for one made
/// while another one's chain runs: end the thread with `arg`
/// (FreeLibraryAndExitThread), or return `arg` (TRUE, or 0 for a load
/// that failed).
fn freed(cpu: &mut Cpu, resume: (u32, u32), then: u32, arg: u32) {
    if then == THEN_FREE_EXIT {
        exit_thread(cpu, arg);
        return;
    }
    if then == THEN_FREE && arg == 0 {
        set_error(cpu, ERROR_DLL_INIT_FAILED);
    }
    call::finish(cpu, resume, arg);
}

/// `load` of the name `name`, the chain doing `then` when it is done. The
/// base, or 0, when no entry point has to run first.
fn load_name(cpu: &mut Cpu, name: &str, flags: u32, then: u32) -> Option<u32> {
    let (base, mapped) = map_name(cpu, name, flags);
    if mapped.is_empty() {
        return Some(base);
    }
    let data = chain(then, base, DLL_PROCESS_ATTACH, 0, &mapped);
    run_chain(cpu, call::here(cpu), data);
    None
}

/// The second half of a load for the system, after `map_name`: the entry
/// points of the modules it `mapped` run, then `base`, or 0 if one of
/// them fails, returns to `resume`.
pub(in crate::win32) fn attach_then(cpu: &mut Cpu, base: u32, mapped: &[u32], resume: (u32, u32)) {
    let data = chain(THEN_LOAD, base, DLL_PROCESS_ATTACH, 0, mapped);
    run_chain(cpu, resume, data);
}

/// Load the module `name` with `flags`, without calling any entry point.
/// Its base, or 0 with the error set, and the modules it mapped if one
/// of them has an entry point, which has to run before the load is done.
pub(in crate::win32) fn map_name(cpu: &mut Cpu, name: &str, flags: u32) -> (u32, Vec<u32>) {
    let importer = process(cpu).name.clone();
    let altered = flags & LOAD_WITH_ALTERED_SEARCH_PATH != 0 && name.contains(['\\', '/', ':']);
    let first_dir = match cpu.bus.disk.qualify_path(name) {
        Some(path) if altered => loader::directory_of(&path),
        _ => loader::directory_of(&process(cpu).path),
    };
    let result = with_process(cpu, |p, bus| {
        let mut memory = std::mem::take(&mut p.memory);
        let before: Vec<u32> = p.modules.iter().map(|m| m.base).collect();
        let filter = crate::win32::msvcrt::save_filter(bus, &memory, p);
        let mut l = Loader {
            bus: &mut *bus,
            memory: &mut memory,
            process: &mut *p,
            static_load: false,
            first_dir,
            mapped: Vec::new(),
            raised: Vec::new(),
            importing: Vec::new(),
            forwarding: false,
        };
        let result = loader::load_module(&mut l, name, flags, &importer);
        let (mapped, raised) = (l.mapped, l.raised);
        if result.is_err() {
            loader::roll_back(bus, &mut memory, p, &before, &raised);
            crate::win32::msvcrt::restore_filter(bus, &memory, p, &filter);
        }
        p.memory = memory;
        result.map(|base| (base, mapped))
    });
    cpu.tlb.flush();
    let (base, mapped) = match result {
        Ok(loaded) => loaded,
        Err(e) => {
            cpu.bus.log_string(&format!(
                "[W32] LoadLibrary({}) failed: {}",
                name, e.message
            ));
            set_error(cpu, e.code);
            return (0, Vec::new());
        }
    };
    let attach = process(cpu)
        .modules
        .iter()
        .any(|m| mapped.contains(&m.base) && m.entry != 0);
    (base, if attach { mapped } else { Vec::new() })
}

/// Whether `handle` is one of the process's modules.
fn is_module(cpu: &mut Cpu, handle: u32) -> bool {
    process(cpu).modules.iter().any(|m| m.base == handle)
}

/// FreeLibrary(module): a reference less; when the last goes, the DLL
/// learns that it is detached, and it goes, with the DLLs it imported
/// from that nothing else holds.
pub(super) fn free_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    free(cpu, args[0], THEN_FREE, TRUE)
}

/// FreeLibraryAndExitThread(module, code).
pub(super) fn free_library_and_exit_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    free(cpu, args[0], THEN_FREE_EXIT, args[1])
}

fn free(cpu: &mut Cpu, module: u32, then: u32, arg: u32) -> Option<u32> {
    let valid = is_module(cpu, module);
    if !valid {
        set_error(cpu, ERROR_INVALID_HANDLE);
    }
    // While ExitProcess tells the DLLs that the process ends, a FreeLibrary
    // of a module succeeds and does nothing: no DLL is told again or
    // unmapped, and the whole address space goes when the process does.
    // Wine's LdrUnloadDll returns at once while `process_detaching` is set.
    // A DLL's DLL_PROCESS_DETACH that frees a DLL importing from it, as
    // DirectX 5's DSETUP.DLL does with DSETUP32.DLL (#1803), would
    // otherwise free and unmap itself and return into pages that are gone;
    // Windows 95 and 98 end such a process cleanly. Nothing is unmapped
    // until the process ends, so a handle that isn't a module's fails as
    // it does at any other time.
    if !valid || process(cpu).exiting {
        if then == THEN_FREE_EXIT {
            exit_thread(cpu, arg);
            return None;
        }
        return Some(if valid { TRUE } else { FALSE });
    }
    free_module(cpu, module, then, arg, call::here(cpu));
    None
}

/// The DOS path of the running process's module at `base`.
pub(in crate::win32) fn path_of(cpu: &mut Cpu, base: u32) -> Option<String> {
    let modules = &process(cpu).modules;
    modules.iter().find(|m| m.base == base).map(|m| m.path.clone())
}

/// GetModuleFileNameA(module, buffer, size): the module's DOS path, or
/// with NULL the program's, cut to fit with its NUL. Its length. As on
/// Windows 95, a module that isn't there gives 0 and an empty string.
pub(super) fn get_module_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[module, buffer, size] = args else {
        unreachable!()
    };
    let process = process(cpu);
    let base = if module == 0 {
        process.image_base
    } else {
        module
    };
    let path = process
        .modules
        .iter()
        .find(|m| m.base == base)
        .map(|m| m.path.clone());
    let Some(path) = path else {
        if size > 0 {
            cpu.bus.guest_write_8(buffer, 0);
            if cpu.bus.guest_faulted() {
                return None;
            }
        }
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    if size == 0 {
        return Some(0);
    }
    let mut bytes = crate::dosstr::to_bytes(&path);
    bytes.truncate(size as usize - 1);
    let len = bytes.len() as u32;
    bytes.push(0);
    cpu.bus.guest_write_bytes(buffer, &bytes);
    Some(len)
}

/// DisableThreadLibraryCalls(module): its entry point no longer learns
/// of threads that start and end.
pub(super) fn disable_thread_library_calls(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match process(cpu).modules.iter_mut().find(|m| m.base == args[0]) {
        Some(m) => {
            m.flags |= NO_THREAD_CALLS;
            Some(TRUE)
        }
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(FALSE)
        }
    }
}

/// The address of the function `args[1]` (a name, or an ordinal below
/// 10000h) that the module at `args[0]` exports, read from its export
/// directory in memory as Windows reads it. A forwarded export leads to
/// the other DLL's, if the process has that DLL. Under Windows 98 SE a
/// DLL mapped as data (LOAD_LIBRARY_AS_DATAFILE) has none to give, and
/// the call fails with ERROR_INVALID_HANDLE (fixtures/probe-system-imports,
/// the `dataproc` step). KERNEL32 itself gives no function by ordinal,
/// under Windows 95 as under 98 SE: the call fails with
/// ERROR_NOT_SUPPORTED, also for 0 and for ordinals it hasn't. A 16-bit
/// program's GetProcAddress32W gives 0 for them too
/// (fixtures/probe-comm-properties). A program can still import KERNEL32's
/// functions by ordinal.
pub(super) fn get_proc_address(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[module, name] = args else {
        unreachable!()
    };
    let refused = match crate::win32::version::shown(&cpu.bus.win32) {
        crate::config::WindowsVersion::Win98Se => loader::DATAFILE,
        _ => 0,
    };
    let code = process(cpu)
        .modules
        .iter()
        .any(|m| m.base == module && m.flags & refused == 0);
    if !code {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    }
    let wanted = match name {
        0..0x1_0000 => Wanted::Ordinal(name as u16),
        _ => Wanted::Name(string_at(cpu, name)?),
    };
    let by_ordinal = module == super::DLL.base && matches!(wanted, Wanted::Ordinal(_));
    let found = if by_ordinal {
        None
    } else {
        with_process(cpu, |p, bus| loader::find_export(bus, p, module, &wanted))
    };
    if found.is_none() {
        // A program that stops for lack of a function often says nothing,
        // so the log names what it asked for. Some programs ask for one
        // Windows 98 lacks each time they need it, and cope, so only the
        // first few failures of each module and function are logged.
        if cpu.bus.logs() {
            let dll = process(cpu)
                .modules
                .iter()
                .find(|m| m.base == module)
                .map_or_else(String::new, |m| m.name.clone());
            cpu.bus.log_limited(("GetProcAddress", module, &wanted), || {
                format!("[W32] GetProcAddress: {dll} has no {wanted}")
            });
        }
        let error = if by_ordinal {
            ERROR_NOT_SUPPORTED
        } else {
            ERROR_PROC_NOT_FOUND
        };
        set_error(cpu, error);
    }
    Some(found.unwrap_or(0))
}

const ERROR_NOT_SUPPORTED: u32 = 50;

/// The resource errors.
const ERROR_RESOURCE_DATA_NOT_FOUND: u32 = 1812;
const ERROR_RESOURCE_TYPE_NOT_FOUND: u32 = 1813;
const ERROR_RESOURCE_NAME_NOT_FOUND: u32 = 1814;
const ERROR_RESOURCE_LANG_NOT_FOUND: u32 = 1815;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;

/// The resource directory's data directory.
const DIR_RESOURCE: u32 = 2;

/// A resource's type, name or language: a number, or a name, which is
/// compared whatever its case.
#[derive(Clone, Debug, PartialEq)]
enum Res {
    Id(u16),
    Name(String),
}

impl Res {
    fn matches(&self, other: &Res) -> bool {
        match (self, other) {
            (Res::Id(a), Res::Id(b)) => a == b,
            (Res::Name(a), Res::Name(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
}

/// The strings a resource function takes and gives: ANSI text in the
/// system's code page (the A functions) or UTF-16 (the W ones). Windows
/// 98's KERNEL32 implements both, the W ones alongside the A ones with
/// the same lookup.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Chars {
    Ansi,
    Wide,
}

/// The type or name a program passes: a number below 10000h, a string
/// "#number", or a name. Windows 98 reads the number as RtlCharToInteger
/// does: past spaces and a sign, the decimal digits up to the first other
/// character ("#" alone is 0). A number past FFFFh is
/// ERROR_INVALID_PARAMETER. None if a page isn't there.
fn res_arg(cpu: &mut Cpu, arg: u32, chars: Chars) -> Option<Result<Res, u32>> {
    if arg < 0x1_0000 {
        return Some(Ok(Res::Id(arg as u16)));
    }
    let units = match chars {
        Chars::Ansi => {
            let bytes = super::text::read_string(cpu, arg)?;
            super::text::ansi_to_wide(cpu, &bytes)
        }
        Chars::Wide => super::text::read_wide_string(cpu, arg)?,
    };
    Some(match units.split_first() {
        Some((&hash, digits)) if hash == u16::from(b'#') => res_number(digits)
            .map(Res::Id)
            .ok_or(ERROR_INVALID_PARAMETER),
        _ => Ok(Res::Name(String::from_utf16_lossy(&units))),
    })
}

/// The number after a "#": None if it is past FFFFh.
fn res_number(units: &[u16]) -> Option<u16> {
    let mut rest = units.iter().copied().skip_while(|&c| c <= 0x20).peekable();
    let negative = match rest.peek() {
        Some(&c) if c == u16::from(b'-') || c == u16::from(b'+') => {
            rest.next();
            c == u16::from(b'-')
        }
        _ => false,
    };
    let mut value = 0u32;
    for c in rest {
        let Some(digit) = char::from_u32(c.into()).and_then(|c| c.to_digit(10)) else {
            break;
        };
        value = value.wrapping_mul(10).wrapping_add(digit);
    }
    if negative {
        value = value.wrapping_neg();
    }
    u16::try_from(value).ok()
}

/// The module a resource function names: NULL is the program. None if
/// the process has no such module.
fn resource_module(cpu: &mut Cpu, module: u32) -> Option<u32> {
    let process = process(cpu);
    let base = if module == 0 {
        process.image_base
    } else {
        module
    };
    process
        .modules
        .iter()
        .any(|m| m.base == base)
        .then_some(base)
}

/// The module's resource directory's address, if it has one.
fn resource_root(cpu: &Cpu, base: u32) -> Option<u32> {
    let process = running(cpu)?;
    let (rva, size) = loader::directory(&cpu.bus, &process.memory, base, DIR_RESOURCE)?;
    (rva != 0 && size != 0).then(|| base.wrapping_add(rva))
}

/// The memory a lookup of a resource in the module `module` (0: the
/// program) reads, as linear addresses and lengths: the image's headers
/// up to the data directory's entry for its resources, and its resource
/// section. None for a module the process hasn't loaded or one with no
/// resources, whose lookup reads less.
pub(super) fn resource_reads(cpu: &mut Cpu, module: u32) -> Option<[(u32, u32); 2]> {
    let base = resource_module(cpu, module)?;
    let root = resource_root(cpu, base)?;
    let process = running(cpu)?;
    let (bus, memory) = (&cpu.bus, &process.memory);
    let pe = loader::peek_32(bus, memory, base + 0x3C)?;
    let (_, size) = loader::directory(bus, memory, base, DIR_RESOURCE)?;
    let headers = pe.checked_add(0x78 + 8 * (DIR_RESOURCE + 1))?;
    Some([(base, headers), (root, size)])
}

/// The entries of the resource directory at `dir` in the resource
/// section at `root`: each one's type, name or language, and what it
/// leads to (a directory with the top bit, else a data entry), as an
/// offset in the section.
fn resource_entries(cpu: &Cpu, root: u32, dir: u32) -> Option<Vec<(Res, u32)>> {
    let process = running(cpu)?;
    let (bus, memory) = (&cpu.bus, &process.memory);
    let counts = loader::peek(bus, memory, dir + 12, 4)?;
    let count = u16::from_le_bytes([counts[0], counts[1]]) as u32
        + u16::from_le_bytes([counts[2], counts[3]]) as u32;
    let mut entries = Vec::new();
    for i in 0..count {
        let name = loader::peek_32(bus, memory, dir + 16 + 8 * i)?;
        let target = loader::peek_32(bus, memory, dir + 20 + 8 * i)?;
        let id = if name & 0x8000_0000 != 0 {
            let at = root.wrapping_add(name & 0x7FFF_FFFF);
            let len = loader::peek(bus, memory, at, 2)?;
            let len = u16::from_le_bytes([len[0], len[1]]) as usize;
            let bytes = loader::peek(bus, memory, at + 2, 2 * len)?;
            let units: Vec<u16> = bytes
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Res::Name(String::from_utf16_lossy(&units))
        } else {
            Res::Id(name as u16)
        };
        entries.push((id, target));
    }
    Some(entries)
}

/// The directory `want` leads to among the entries of the directory at
/// `dir`.
fn resource_subdir(cpu: &Cpu, root: u32, dir: u32, want: &Res) -> Option<u32> {
    resource_entries(cpu, root, dir)?
        .into_iter()
        .find(|(id, target)| id.matches(want) && target & 0x8000_0000 != 0)
        .map(|(_, target)| root.wrapping_add(target & 0x7FFF_FFFF))
}

/// The data entry of the resource `name` of type `kind` in the module at
/// `base`, in the first of the languages Windows 98's KERNEL32 looks for:
/// `language`, its primary language alone, LANG_NEUTRAL, and the user's
/// and the system's default (400h and 800h). When `language` is a
/// neutral one (0 for FindResourceA, which Windows 98 passes on to
/// FindResourceExA), the system locale's language follows, then its
/// primary language, US English, and else the first language the
/// resource has. Its address, the HRSRC.
fn find(cpu: &Cpu, base: u32, kind: &Res, name: &Res, language: u16) -> Result<u32, u32> {
    const LANG_ENGLISH_US: u16 = 0x0409;
    const PRIMARY: u16 = 0x3FF;
    let root = resource_root(cpu, base).ok_or(ERROR_RESOURCE_DATA_NOT_FOUND)?;
    let names = resource_subdir(cpu, root, root, kind).ok_or(ERROR_RESOURCE_TYPE_NOT_FOUND)?;
    let languages = resource_subdir(cpu, root, names, name).ok_or(ERROR_RESOURCE_NAME_NOT_FOUND)?;
    let entries: Vec<(u16, u32)> = resource_entries(cpu, root, languages)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, target)| match id {
            Res::Id(id) if target & 0x8000_0000 == 0 => Some((id, target)),
            _ => None,
        })
        .collect();
    let mut wanted = vec![language, language & PRIMARY, 0, 0x400, 0x800];
    let neutral = language & PRIMARY == 0;
    if neutral {
        let system = crate::win32::nls::current(cpu).lang_id() as u16;
        wanted.extend([system, system & PRIMARY, LANG_ENGLISH_US]);
    }
    wanted
        .into_iter()
        .find_map(|want| entries.iter().find(|(id, _)| *id == want))
        .or_else(|| entries.first().filter(|_| neutral))
        .map(|(_, target)| root.wrapping_add(*target))
        .ok_or(ERROR_RESOURCE_LANG_NOT_FOUND)
}

/// Find the resource for FindResourceExA and FindResourceExW, which
/// FindResourceA and FindResourceW call with the language 0: its HRSRC,
/// or 0, with the error set for a bad module or name and the last error
/// left as it was when the module hasn't got the resource.
fn find_for(
    cpu: &mut Cpu,
    module: u32,
    kind: u32,
    name: u32,
    language: u16,
    chars: Chars,
) -> Option<u32> {
    let found = match (res_arg(cpu, kind, chars)?, res_arg(cpu, name, chars)?) {
        (Ok(kind), Ok(name)) => match resource_module(cpu, module) {
            Some(base) => find(cpu, base, &kind, &name, language),
            None => Err(ERROR_INVALID_HANDLE),
        },
        (Err(error), _) | (_, Err(error)) => Err(error),
    };
    // Windows 98 SE's FindResourceA leaves the last error as it was when
    // the module has no such type or name (fixtures/probe-reginstall),
    // where Windows NT sets these errors. A module without resources and
    // a language FindResourceExA asks for that the resource lacks end in
    // the same lookup, so they leave it too; the probe didn't try them.
    let not_found = [
        ERROR_RESOURCE_DATA_NOT_FOUND,
        ERROR_RESOURCE_TYPE_NOT_FOUND,
        ERROR_RESOURCE_NAME_NOT_FOUND,
        ERROR_RESOURCE_LANG_NOT_FOUND,
    ];
    match found {
        Ok(found) => Some(found),
        Err(error) => {
            if !not_found.contains(&error) {
                set_error(cpu, error);
            }
            Some(0)
        }
    }
}

/// The data of a resource, for USER32: its address and size, or the
/// error FindResourceA would set.
pub(super) fn resource_data(
    cpu: &mut Cpu,
    module: u32,
    kind: u32,
    name: u32,
) -> Option<Result<(u32, u32), u32>> {
    let kind = res_arg(cpu, kind, Chars::Ansi)?;
    let name = res_arg(cpu, name, Chars::Ansi)?;
    Some(kind.and_then(|kind| data_of(cpu, module, &kind, &name?)))
}

/// The data of the resource `name` of the named type `kind` ("WAVE") in
/// the module `module` (0: the program), for WINMM: its address and
/// size, or the error FindResourceA would set. None if a name's page
/// isn't there.
pub(super) fn named_resource_data(
    cpu: &mut Cpu,
    module: u32,
    kind: &str,
    name: u32,
) -> Option<Result<(u32, u32), u32>> {
    let name = res_arg(cpu, name, Chars::Ansi)?;
    let kind = Res::Name(kind.to_string());
    Some(name.and_then(|name| data_of(cpu, module, &kind, &name)))
}

/// The data of the resource whose type and name are the names `kind`
/// and `name` in the module `module`: its address and size, or the error
/// FindResourceA would set.
pub(super) fn resource_named(
    cpu: &mut Cpu,
    module: u32,
    kind: &str,
    name: &str,
) -> Result<(u32, u32), u32> {
    let (kind, name) = (Res::Name(kind.to_string()), Res::Name(name.to_string()));
    data_of(cpu, module, &kind, &name)
}

/// The data of the resource `name` ("#123" for a number) of the numbered
/// type `kind` in the module `module`: its address and size, or the error
/// FindResourceA would set.
pub(super) fn resource_of_type(
    cpu: &mut Cpu,
    module: u32,
    kind: u16,
    name: &str,
) -> Result<(u32, u32), u32> {
    let number = name.strip_prefix('#').and_then(|n| n.parse().ok());
    let name = number.map_or_else(|| Res::Name(name.to_string()), Res::Id);
    data_of(cpu, module, &Res::Id(kind), &name)
}

/// `named_resource_data` with `name` a Unicode string, or an id.
pub(super) fn named_resource_data_w(
    cpu: &mut Cpu,
    module: u32,
    kind: &str,
    name: u32,
) -> Option<Result<(u32, u32), u32>> {
    let name = res_arg(cpu, name, Chars::Wide)?;
    let kind = Res::Name(kind.to_string());
    Some(name.and_then(|name| data_of(cpu, module, &kind, &name)))
}

/// The data of the message table (RT_MESSAGETABLE 1) of the module
/// `module` (0: the program) in `language`, which FormatMessageA reads
/// with FORMAT_MESSAGE_FROM_HMODULE: its address and size, or the error
/// FindResourceExA would set. Windows 98 SE picks the table's language
/// as FindResourceExA does, so a language the table doesn't have, its
/// primary language alone included, finds none
/// (`fixtures/probe-format-message-module`). The size stops at the end
/// of the module's image, so a damaged data entry can't make the caller
/// copy gigabytes.
pub(super) fn message_table(cpu: &mut Cpu, module: u32, language: u16) -> Result<(u32, u32), u32> {
    const RT_MESSAGETABLE: u16 = 11;
    let kind = Res::Id(RT_MESSAGETABLE);
    let (at, size) = data_in(cpu, module, &kind, &Res::Id(1), language)?;
    let base = resource_module(cpu, module).ok_or(ERROR_INVALID_HANDLE)?;
    let image = process(cpu)
        .modules
        .iter()
        .find(|m| m.base == base)
        .map_or(0, |m| m.size);
    let room = (u64::from(base) + u64::from(image)).saturating_sub(u64::from(at));
    Ok((at, size.min(u32::try_from(room).unwrap_or(u32::MAX))))
}

fn data_of(cpu: &mut Cpu, module: u32, kind: &Res, name: &Res) -> Result<(u32, u32), u32> {
    data_in(cpu, module, kind, name, 0)
}

/// The data of the resource `name` of type `kind` in the module `module`
/// (0: the program), in the language FindResourceExA picks for
/// `language`: its address and size, paged in, or the error.
fn data_in(
    cpu: &mut Cpu,
    module: u32,
    kind: &Res,
    name: &Res,
    language: u16,
) -> Result<(u32, u32), u32> {
    let Some(base) = resource_module(cpu, module) else {
        return Err(ERROR_INVALID_HANDLE);
    };
    let (at, size) = find(cpu, base, kind, name, language).and_then(|entry| {
        data_entry(cpu, entry)
            .map(|(rva, size)| (base.wrapping_add(rva), size))
            .ok_or(ERROR_RESOURCE_DATA_NOT_FOUND)
    })?;
    if !crate::win16::resource::page_in(cpu, base, at, size) {
        return Err(ERROR_NOT_ENOUGH_MEMORY);
    }
    Ok((at, size))
}

/// FindResourceA(module, name, type).
pub(in crate::win32) fn find_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_for(cpu, args[0], args[2], args[1], 0, Chars::Ansi)
}

/// FindResourceW(module, name, type).
pub(super) fn find_resource_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_for(cpu, args[0], args[2], args[1], 0, Chars::Wide)
}

/// FindResourceExA(module, type, name, language).
pub(super) fn find_resource_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_for(cpu, args[0], args[1], args[2], args[3] as u16, Chars::Ansi)
}

/// FindResourceExW(module, type, name, language).
pub(super) fn find_resource_ex_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_for(cpu, args[0], args[1], args[2], args[3] as u16, Chars::Wide)
}

/// The data entry at `entry` (an HRSRC): its data's RVA and size.
fn data_entry(cpu: &Cpu, entry: u32) -> Option<(u32, u32)> {
    let process = running(cpu)?;
    let rva = loader::peek_32(&cpu.bus, &process.memory, entry)?;
    let size = loader::peek_32(&cpu.bus, &process.memory, entry + 4)?;
    Some((rva, size))
}

/// LoadResource(module, resource): the address of its data, which is in
/// the module's image.
pub(in crate::win32) fn load_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let base = resource_module(cpu, args[0]);
    let found = base.zip((args[1] != 0).then(|| data_entry(cpu, args[1])).flatten());
    match found {
        Some((base, (rva, size))) => {
            let at = base.wrapping_add(rva);
            if !crate::win16::resource::page_in(cpu, base, at, size) {
                set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
                return Some(0);
            }
            Some(at)
        }
        None => {
            set_error(cpu, ERROR_RESOURCE_DATA_NOT_FOUND);
            Some(0)
        }
    }
}

/// LockResource(data): the data's address, which LoadResource gave.
pub(super) fn lock_resource(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0])
}

/// SizeofResource(module, resource).
pub(super) fn sizeof_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match (args[1] != 0).then(|| data_entry(cpu, args[1])).flatten() {
        Some((_, size)) => Some(size),
        None => {
            set_error(cpu, ERROR_RESOURCE_DATA_NOT_FOUND);
            Some(0)
        }
    }
}

/// FreeResource(data): a resource stays with its module; 0 is success.
pub(super) fn free_resource(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(FALSE)
}

/// The places in a resource enumeration's data: what it lists (with
/// ENUM_WIDE for a W function), the module as the program named it, the
/// callback and its argument, the type whose names or languages it lists,
/// the next entry, and the name whose languages it lists.
const ENUM_KIND: usize = 0;
const ENUM_MODULE: usize = 1;
const ENUM_FUNCTION: usize = 2;
const ENUM_PARAM: usize = 3;
const ENUM_TYPE: usize = 4;
const ENUM_NEXT: usize = 5;
const ENUM_NAME: usize = 6;
const ENUM_TYPES: u32 = 0;
const ENUM_NAMES: u32 = 1;
const ENUM_LANGUAGES: u32 = 2;
const ENUM_WIDE: u32 = 0x8000_0000;

/// What an enumeration's data says it lists, and in which strings.
fn enum_kind(data: &[u32]) -> (u32, Chars) {
    let chars = if data[ENUM_KIND] & ENUM_WIDE != 0 {
        Chars::Wide
    } else {
        Chars::Ansi
    };
    (data[ENUM_KIND] & !ENUM_WIDE, chars)
}

/// EnumResourceTypesA(module, function, param): the function is called
/// with each type the module's resources have, until it returns FALSE.
pub(super) fn enum_resource_types(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_start(cpu, ENUM_TYPES, Chars::Ansi, args)
}

/// EnumResourceTypesW(module, function, param).
pub(super) fn enum_resource_types_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_start(cpu, ENUM_TYPES, Chars::Wide, args)
}

/// EnumResourceNamesA(module, type, function, param): the function is
/// called with the name of each resource of the type, until it returns
/// FALSE.
pub(super) fn enum_resource_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_start(cpu, ENUM_NAMES, Chars::Ansi, args)
}

/// EnumResourceNamesW(module, type, function, param). Windows Installer's
/// MSIEXEC.EXE for Windows 9x calls it.
pub(super) fn enum_resource_names_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_start(cpu, ENUM_NAMES, Chars::Wide, args)
}

/// EnumResourceLanguagesA(module, type, name, function, param): the
/// function is called with each language the resource is in, until it
/// returns FALSE.
pub(super) fn enum_resource_languages(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_start(cpu, ENUM_LANGUAGES, Chars::Ansi, args)
}

/// EnumResourceLanguagesW(module, type, name, function, param).
pub(super) fn enum_resource_languages_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_start(cpu, ENUM_LANGUAGES, Chars::Wide, args)
}

/// Start an enumeration of `what` with the function's arguments `args`
/// (the module, the type for names and languages, the name for
/// languages, the callback and its argument), or fail with FALSE and the
/// error set: ERROR_INVALID_PARAMETER for a "#number" past FFFFh, and
/// the error FindResourceA would set when the module has no resources or
/// no such type or name.
///
/// Windows 98 calls the function with the module as the program named it
/// (NULL stays NULL), and the type and name the program passed: the same
/// addresses, whether they are numbers or strings. It lists the named
/// entries before the numbered ones, as they come in the directory, and
/// gives a name as a string of the function's kind. It lists no
/// languages, and returns FALSE, when a resource has a language with a
/// name.
fn enum_start(cpu: &mut Cpu, what: u32, chars: Chars, args: &[u32]) -> Option<u32> {
    let (module, (kind, name), [function, param]) = match (what, args) {
        (ENUM_TYPES, &[module, function, param]) => (module, (0, 0), [function, param]),
        (ENUM_NAMES, &[module, kind, function, param]) => (module, (kind, 0), [function, param]),
        (_, &[module, kind, name, function, param]) => (module, (kind, name), [function, param]),
        _ => unreachable!(),
    };
    let flag = if chars == Chars::Wide { ENUM_WIDE } else { 0 };
    let mut data = vec![what | flag, module, function, param, kind, 0];
    if what == ENUM_LANGUAGES {
        data.push(name);
    }
    let entries = match enum_list(cpu, &data)? {
        Ok(entries) => entries,
        Err(error) => {
            set_error(cpu, error);
            return Some(FALSE);
        }
    };
    if what == ENUM_LANGUAGES && entries.iter().any(|id| matches!(id, Res::Name(_))) {
        return Some(FALSE);
    }
    enum_next(cpu, call::here(cpu), data);
    None
}

/// What an enumeration lists: the entries of the root, of a type's
/// directory, or of a resource's languages. None if a string's page
/// isn't there.
fn enum_list(cpu: &mut Cpu, data: &[u32]) -> Option<Result<Vec<Res>, u32>> {
    let (what, chars) = enum_kind(data);
    let kind = match what {
        ENUM_TYPES => None,
        _ => match res_arg(cpu, data[ENUM_TYPE], chars)? {
            Ok(kind) => Some(kind),
            Err(error) => return Some(Err(error)),
        },
    };
    let name = match what {
        ENUM_LANGUAGES => match res_arg(cpu, data[ENUM_NAME], chars)? {
            Ok(name) => Some(name),
            Err(error) => return Some(Err(error)),
        },
        _ => None,
    };
    let Some(root) = resource_module(cpu, data[ENUM_MODULE]).and_then(|b| resource_root(cpu, b))
    else {
        return Some(Err(ERROR_RESOURCE_DATA_NOT_FOUND));
    };
    let mut dir = root;
    if let Some(kind) = kind {
        match resource_subdir(cpu, root, dir, &kind) {
            Some(names) => dir = names,
            None => return Some(Err(ERROR_RESOURCE_TYPE_NOT_FOUND)),
        }
    }
    if let Some(name) = name {
        match resource_subdir(cpu, root, dir, &name) {
            Some(languages) => dir = languages,
            None => return Some(Err(ERROR_RESOURCE_NAME_NOT_FOUND)),
        }
    }
    let entries = resource_entries(cpu, root, dir).unwrap_or_default();
    Some(Ok(entries.into_iter().map(|(id, _)| id).collect()))
}

/// Call the enumeration's function with its next entry, or return TRUE
/// when none is left. A name is passed as a string on the stack below the
/// call, of up to 255 characters.
fn enum_next(cpu: &mut Cpu, resume: (u32, u32), mut data: Vec<u32>) {
    let entries = enum_list(cpu, &data).and_then(Result::ok);
    let entries = entries.unwrap_or_default();
    let Some(entry) = entries.get(data[ENUM_NEXT] as usize).cloned() else {
        call::finish(cpu, resume, TRUE);
        return;
    };
    data[ENUM_NEXT] += 1;
    let (what, chars) = enum_kind(&data);
    let area = resume.1.wrapping_sub(0x200) & !3;
    let item = match entry {
        Res::Id(id) => id as u32,
        Res::Name(name) => {
            let units: Vec<u16> = name.encode_utf16().collect();
            let bytes: Vec<u8> = match chars {
                Chars::Ansi => {
                    let mut text = super::text::wide_to_ansi(cpu, &units);
                    text.truncate(0xFF);
                    text.push(0);
                    text
                }
                Chars::Wide => units
                    .iter()
                    .take(0xFF)
                    .chain(&[0])
                    .flat_map(|u| u.to_le_bytes())
                    .collect(),
            };
            if !cpu.bus.guest_probe(area, bytes.len(), true) {
                crate::win32::fatal(cpu, "a thread's stack isn't there", None);
                return;
            }
            cpu.bus.guest_write_bytes(area, &bytes);
            area
        }
    };
    cpu.set_esp(area);
    let (module, param) = (data[ENUM_MODULE], data[ENUM_PARAM]);
    let args = match what {
        ENUM_TYPES => vec![module, item, param],
        ENUM_NAMES => vec![module, data[ENUM_TYPE], item, param],
        _ => vec![module, data[ENUM_TYPE], data[ENUM_NAME], item, param],
    };
    let function = data[ENUM_FUNCTION];
    if !call::call(cpu, function, &args, RESOURCE_ENUMERATED, resume, data) {
        crate::win32::fatal(cpu, "a thread's stack isn't there", None);
    }
}

/// An enumeration's function returned `value`: FALSE stops it, and the
/// enumeration returns FALSE too.
pub(in crate::win32) fn enumerated(cpu: &mut Cpu, value: u32, call: Call) {
    if value == 0 {
        call::finish(cpu, call.resume, FALSE);
        return;
    }
    enum_next(cpu, call.resume, call.data);
}

/// OSVERSIONINFOA's size, which its first field must give. Windows 95
/// doesn't take the larger OSVERSIONINFOEXA, and leaves the last error as
/// it was when the size is wrong.
const OSVERSIONINFOA: u32 = 148;

/// OSVERSIONINFOEXA's size, which Windows 98 takes as well.
const OSVERSIONINFOEXA: u32 = 156;

/// The version (version.rs): Windows 95 is 4.00.950, Windows 98 is
/// 4.10.1998 and its Second Edition 4.10.2222 with " A " as its service
/// pack; all a 9x platform (VER_PLATFORM_WIN32_WINDOWS), the build
/// number's high word the version. Windows 95 fills the whole structure;
/// Windows 98 writes the service pack's string up to its 0 and leaves
/// the bytes after it as they were, and clears OSVERSIONINFOEXA's
/// fields.
pub(super) fn get_version_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let info = args[0];
    let size = cpu.bus.guest_read_32(info);
    let os = super::super::version::current(cpu);
    if size != OSVERSIONINFOA && !(os.is_98() && size == OSVERSIONINFOEXA) {
        return Some(FALSE);
    }
    let v = super::super::version::info(os);
    let mut data = [0u8; OSVERSIONINFOA as usize];
    for (i, value) in [size, v.major, v.minor, v.build, 1]
        .into_iter()
        .enumerate()
    {
        data[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[20..20 + v.csd.len()].copy_from_slice(v.csd.as_bytes());
    let len = if os.is_98() {
        20 + v.csd.len() + 1
    } else {
        data.len()
    };
    cpu.bus.guest_write_bytes(info, &data[..len]);
    if size == OSVERSIONINFOEXA {
        // No service pack, suite or product type.
        cpu.bus.guest_write_bytes(info + OSVERSIONINFOA, &[0; 8]);
    }
    Some(TRUE)
}
