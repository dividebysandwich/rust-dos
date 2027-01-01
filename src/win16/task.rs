//! Tasks: the Win16 process, which the first Win16 program to start
//! makes, and the programs' instances in it, each a thread. A task starts
//! at its program's entry point with the registers Windows 3.1 gives it;
//! its startup code calls InitTask, which makes the local heap, runs the
//! entry points of the libraries the program came with, and returns the
//! command line. The task ends when its program calls DOS's exit (INT 21h
//! AH=4Ch), or faults.
//!
//! Tasks take turns as Windows 3.1's do (the Win16 lock): the task that
//! last ran goes on until it waits (for a message, mostly) or yields;
//! then another ready task runs. The scheduler asks `may_run`.

use super::thunk::{self, EAX, EBX, ECX, EDI, ESI, ESP};
use super::{Task16, global, ldt, module};
use crate::cpu::{Cpu, Seg};
use crate::dpmi::Context;
use crate::win32::memory::{GRANULARITY, PAGE, PRIVATE, SHARED, SYSTEM, USER, WRITABLE};
use crate::win32::object::Kind;
use crate::win32::thread::Thread;
use rust_dos_ne as ne;
use rust_dos_pe as pe;

/// The most tasks there are at once: the LDT's TIB selectors before the
/// first selector given out.
const MAX_TASKS: usize = (ldt::FIRST as usize) - ((crate::win32::system::TIB3 as usize) >> 3);

/// The Win16 process's file name and where it is said to be.
const PROCESS_NAME: &str = "KRNL386.EXE";

/// The places in the first megabyte KERNEL exports selectors of.
pub const REAL_SEGMENTS: [u16; 10] = [
    0x0000, 0x0040, 0xA000, 0xB000, 0xB800, 0xC000, 0xD000, 0xE000, 0xF000, 0xF000,
];

/// The built-in DLLs the system modules' functions go on to, mapped in
/// the Win16 process.
const DLLS: &[&str] = &[
    "USER32.DLL",
    "GDI32.DLL",
    "WINMM.DLL",
    "SHELL32.DLL",
    "COMDLG32.DLL",
    "LZ32.DLL",
    "VERSION.DLL",
    "ADVAPI32.DLL",
];

/// Map the built-in DLL `dll` in the Win16 process if it isn't there:
/// one a system module goes on to that `DLLS` doesn't map from the
/// start, as AVIFILE.DLL goes on to AVIFIL32.DLL (vfw.rs). Its index in
/// `stubs::DLLS` once it is there, or None for one that isn't a built-in
/// DLL or couldn't be mapped.
pub fn map_dll(cpu: &mut Cpu, dll: &str) -> Option<usize> {
    let index = crate::win32::stubs::find_dll(dll)?;
    let base = crate::win32::stubs::DLLS[index].base;
    let pid = cpu.bus.win32.win16.pid;
    let processes = &cpu.bus.win32.processes;
    if let Some(p) = processes.iter().find(|p| p.id == pid)
        && p.modules.iter().any(|m| m.base == base)
    {
        return Some(index);
    }
    super::with_win16(cpu, pid, |p, bus| {
        let mut memory = std::mem::take(&mut p.memory);
        let mapped = crate::win32::loader::map_builtin(bus, &mut memory, p, index);
        p.memory = memory;
        mapped
    })
    .flatten()
    .map(|_| index)
}

/// The image of the Win16 process's program: one byte of code, which
/// never runs, as its main thread is the first task's.
fn process_image() -> Vec<u8> {
    let mut b = pe::Builder::exe(0x0040_0000);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let rva = b.section(
        ".text",
        &[0xCC],
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    b.build()
}

/// Make the Win16 process, if there is none: its process with the
/// environment `environment`, its tables, the global heap, the system
/// modules. Its main thread, which doesn't run, is the first task's.
/// Whether it was made now.
pub(super) fn ensure_process(cpu: &mut Cpu, environment: Vec<String>) -> Result<bool, String> {
    if super::win16_ref(cpu).is_some() {
        return Ok(false);
    }
    make_process(cpu, environment).inspect_err(|_| discard_process(cpu))?;
    Ok(true)
}

/// Take away the Win16 process `ensure_process` made, when it or its
/// first task couldn't be made: no task of it ever ran.
fn discard_process(cpu: &mut Cpu) {
    let pid = cpu.bus.win32.win16.pid;
    if pid != 0 {
        crate::win32::discard_process(cpu, pid);
    }
    cpu.bus.win32.win16 = super::State::default();
}

/// Make the Win16 process (see `ensure_process`).
fn make_process(cpu: &mut Cpu, environment: Vec<String>) -> Result<(), String> {
    cpu.bus.win32.win16 = super::State::default();
    let path = format!("{}\\{}", crate::win32::loader::SYSTEM_DIR, PROCESS_NAME);
    let created = crate::win32::create_process_from(
        cpu,
        &path,
        &path,
        &process_image(),
        environment,
        Vec::new(),
        [None; 3],
        Vec::new(),
        true,
        true,
        crate::win32::ConsoleLaunch::Inherit(0, None),
    )?;
    let pid = created.process.1;
    cpu.bus.win32.win16.pid = pid;
    cpu.bus.win32.user.input.win16 = pid;
    // A machine linked to another lays out its selectors differently from
    // the other's, before anything takes one. A save state keeps the
    // entries reserved, so a restored machine keeps its layout.
    let reserved = ldt::reserved_for(cpu.bus.net.link_end());
    cpu.bus.win32.win16.ldt.reserve(reserved);
    if reserved != 0 {
        cpu.bus.log_string(&format!(
            "[W16] Linked to another machine: {} selectors reserved",
            reserved
        ));
    }
    let made = super::with_win16(cpu, pid, |p, bus| {
        let mut memory = std::mem::take(&mut p.memory);
        let result = (|| {
            for dll in DLLS {
                let index = crate::win32::stubs::find_dll(dll)?;
                crate::win32::loader::map_builtin(bus, &mut memory, p, index)?;
            }
            // The first megabyte, for the selectors of its places.
            for page in 0..0x100 {
                memory.map(bus, page * PAGE, page * PAGE, USER | WRITABLE)?;
            }
            Some(())
        })();
        p.memory = memory;
        result
    })
    .flatten();
    if made.is_none() {
        return Err("There isn't enough memory for Windows' 16-bit system.".to_string());
    }
    let system = super::win16(cpu).system;
    crate::win32::system::open_soft_ints(cpu, system);
    super::dos::init(cpu)?;
    // The global heap.
    let heap = super::with_win16(cpu, pid, |p, bus| {
        crate::win32::heap::Heap::create(&mut p.memory, bus, 0, 0)
    })
    .flatten()
    .ok_or("There isn't enough memory for the global heap.")?;
    cpu.bus.win32.win16.heap = heap;
    thunk::init(cpu).ok_or("There isn't enough memory for the thunks.")?;
    // The selectors of the first megabyte's places.
    for seg in REAL_SEGMENTS {
        if cpu
            .bus
            .win32
            .win16
            .real_selectors
            .iter()
            .any(|&(s, _)| s == seg)
        {
            continue;
        }
        let sel = cpu.bus.win32.win16.ldt.alloc(1).ok_or("The LDT is full.")?;
        ldt::write(
            cpu,
            system,
            sel,
            ldt::segment(seg as u32 * 16, 0xFFFF, ldt::ACCESS_DATA),
        );
        cpu.bus.win32.win16.real_selectors.push((seg, sel));
    }
    // The system modules every program has.
    let mut inits = Vec::new();
    for name in module::SYSTEM_MODULES {
        module::load(cpu, name, "", &mut inits)?;
    }
    cpu.bus.log_string("[W16] Made the Win16 process");
    Ok(())
}

/// The selector KERNEL exports for the place `seg` of the first
/// megabyte.
pub fn real_selector(cpu: &Cpu, seg: u16) -> u16 {
    cpu.bus
        .win32
        .win16
        .real_selectors
        .iter()
        .find(|&&(s, _)| s == seg)
        .map_or(0, |&(_, sel)| sel)
}

/// The program at `path` DOS loaded starts, with the command line `line`
/// (its path, then its arguments): the Win16 process is made, and its
/// first task. Fails with a message for the user.
pub fn start(
    cpu: &mut Cpu,
    path: &str,
    line: &str,
    environment: Vec<String>,
) -> Result<(), String> {
    let arguments = line.get(path.len()..).unwrap_or("").to_string();
    let made = ensure_process(cpu, environment)?;
    let created = load_program(cpu, path)
        .and_then(|(index, inits)| create_task(cpu, index, &inits, &arguments, 1, 0));
    if let Err(e) = created {
        if made {
            discard_process(cpu);
        }
        return Err(e);
    }
    cpu.bus.win32.root = cpu.bus.win32.win16.pid;
    Ok(())
}

/// What `spawn` made: the task's handle, its process object and id, and
/// its thread's object and id.
pub struct Spawned {
    pub task: u16,
    pub process: (u32, u32),
    pub thread: (u32, u32),
}

/// Start the program at `path` with `arguments` as a new task, shown as
/// `show` says, from the task `parent` (0 for a Win32 program): the
/// Win16 process is made if there is none. The task's environment is
/// `environment`, as on Windows 98 SE (case b3 of
/// fixtures/probe-dos-starts-windows). Fails with a message.
pub fn spawn(
    cpu: &mut Cpu,
    path: &str,
    arguments: &str,
    show: u16,
    parent: u16,
    environment: Vec<String>,
) -> Result<Spawned, String> {
    let made = ensure_process(cpu, environment.clone())?;
    let created = with_environment(cpu, environment, |cpu| {
        load_program(cpu, path)
            .and_then(|(index, inits)| create_task(cpu, index, &inits, arguments, show, parent))
    });
    match created {
        Ok(i) => Ok(spawned(cpu, i)),
        Err(e) => {
            if made {
                discard_process(cpu);
            }
            Err(e)
        }
    }
}

/// `run` with `environment` in the place of the Win16 process's, if there is
/// one: a task made meanwhile gets it, and modules are looked for on its
/// PATH.
fn with_environment<T>(
    cpu: &mut Cpu,
    environment: Vec<String>,
    run: impl FnOnce(&mut Cpu) -> T,
) -> T {
    if super::win16_ref(cpu).is_none() {
        return run(cpu);
    }
    let shared = std::mem::replace(&mut super::win16(cpu).environment, environment);
    let result = run(cpu);
    super::win16(cpu).environment = shared;
    result
}

/// What `spawn` made of the task at `i` in `State::tasks`.
fn spawned(cpu: &Cpu, i: usize) -> Spawned {
    let task = &cpu.bus.win32.win16.tasks[i];
    let tid = task.tid;
    let thread_object = super::win16_ref(cpu)
        .and_then(|p| p.threads.iter().find(|t| t.id == tid))
        .map_or(0, |t| t.object);
    Spawned {
        task: task.handle,
        process: (task.process_object, task.process_id),
        thread: (thread_object, tid),
    }
}

/// Load the program at `path` for a new task, as LoadModule does before
/// it makes one: the module and those it imports from. Its place in
/// `State::modules`, and the handles of the libraries loaded with it
/// whose entry points are yet to run, which the task runs first. Fails
/// with a message, when there are too many tasks or the file is a
/// library or a part of Windows.
fn load_program(cpu: &mut Cpu, path: &str) -> Result<(usize, Vec<u16>), String> {
    let live = cpu
        .bus
        .win32
        .win16
        .tasks
        .iter()
        .filter(|t| t.exit_code.is_none())
        .count();
    if live >= MAX_TASKS {
        return Err("There are too many Windows programs running.".to_string());
    }
    let mut inits = Vec::new();
    let index = module::load(cpu, path, "", &mut inits)?;
    let m = &cpu.bus.win32.win16.modules[index];
    let (handle, library, builtin) = (m.handle, m.flags & ne::LIBMODULE != 0, m.builtin);
    if library {
        module::release(cpu, handle);
        return Err(format!("{} is a library, not a program.", path));
    }
    // KERNEL, USER and GDI are programs by their flags, but the built-in
    // ones have stubs where a program's code starts: their files in the
    // system directory don't start.
    if builtin.is_some() {
        module::release(cpu, handle);
        return Err(format!("{} is a part of Windows, not a program.", path));
    }
    let modules = &cpu.bus.win32.win16.modules;
    Ok((index, inits.iter().map(|&i| modules[i].handle).collect()))
}

/// Make a task of the program `load_program` loaded at `index` in
/// `State::modules`, which runs the entry points of the libraries
/// `inits` first. Its place in `State::tasks`. A task that can't be made
/// releases the module.
fn create_task(
    cpu: &mut Cpu,
    index: usize,
    inits: &[u16],
    arguments: &str,
    show: u16,
    parent: u16,
) -> Result<usize, String> {
    let m = cpu.bus.win32.win16.modules[index].clone();
    let Some(parsed) = module::parsed_of(cpu, &m) else {
        module::release(cpu, m.handle);
        return Err("The program can't be read.".to_string());
    };
    let prev = last_instance(cpu, m.handle);
    // A program that loads its own segments, or imports from a library
    // that does, has its instance once the loaders have run
    // (`boot_program`).
    let booting = module::needs_boot(cpu, m.handle);
    let instance = if booting {
        0
    } else {
        module::new_instance(cpu, index)
    };
    if parsed.auto_data != 0 && instance == 0 && !booting {
        module::release(cpu, m.handle);
        return Err(format!("There isn't enough memory to run {}.", m.name));
    }

    // The task database in conventional memory, with the PDB at 100h,
    // which has a selector of its own (dos.rs).
    let Some((tdb, psp)) = new_tdb(cpu) else {
        free_instance(cpu, instance, m.dgroup);
        module::release(cpu, m.handle);
        return Err(format!("There isn't enough memory to run {}.", m.name));
    };
    let tdb_base = global::get(cpu, tdb).map_or(0, |a| a.base);
    if let Some(a) = cpu.bus.win32.win16.arena.get_mut(&ldt::index(tdb)) {
        a.owner = tdb;
    }
    let environment = environment_block(cpu, &m.path, tdb);
    write_tdb(
        cpu,
        tdb_base,
        tdb,
        psp,
        &m,
        instance,
        prev,
        show,
        parent,
        environment,
        arguments,
    );
    // LoadModule posts the new task an event, which its startup code's
    // WaitEvent(0) takes without giving up its turn.
    super::write_16(cpu, tdb_base + TDB_EVENTS, 1);

    // Its registers as Windows 3.1 starts a program with them, or, for a
    // program that loads its own segments, KERNEL's BootTask on a stack
    // of its own, which runs the loader first (`boot_program`).
    let ctx = if booting {
        let stack = global::alloc(cpu, global::GMEM_ZEROINIT, BOOT_STACK as u32, tdb, false);
        let stub = super::builtin::stub_address(cpu, 0, "BootTask").unwrap_or(0);
        if stack == 0 || stub == 0 {
            free_tdb(cpu, tdb, psp);
            module::release(cpu, m.handle);
            return Err(format!("There isn't enough memory to run {}.", m.name));
        }
        let ss = global::handle_to_sel(stack);
        let mut ctx = Context {
            eip: stub & 0xFFFF,
            eflags: 0x0202,
            seg: [psp, (stub >> 16) as u16, ss, ss, 0, 0],
            ..Context::default()
        };
        ctx.gpr[ESP] = BOOT_STACK as u32;
        ctx
    } else {
        match entry_context(&m, &parsed, instance, prev, psp) {
            Some(ctx) => ctx,
            None => {
                free_tdb(cpu, tdb, psp);
                free_instance(cpu, instance, m.dgroup);
                module::release(cpu, m.handle);
                return Err(format!("{} has no entry point.", m.name));
            }
        }
    };
    let (cs, ip) = (ctx.seg[Seg::CS as usize], ctx.eip as u16);
    let (ss, sp) = (ctx.seg[Seg::SS as usize], ctx.gpr[ESP] as u16);

    // Its shims: the Win16 process's, which the `windows_shims` setting
    // gave it, and those of the game fixes for its file (CHIP's shop's
    // Windows 3.1). Windows 3.1's VMM, which it may bring, is the whole
    // process's from now on.
    cpu.bus.log_listed_misses(crate::game_fixes::Start::Win16, &m.path, &m.file);
    let fixed = crate::win32::fixed_shims(
        cpu,
        &m.path,
        m.file.len(),
        crate::win32::ShimFinder::Win16Task,
    );
    let shims = super::win16_ref(cpu)
        .map_or(crate::win32::shims::Shims::NONE, |p| *p.shims)
        .union(fixed);
    // The debug registers of the process's threads, which VMM's set
    // replaces, to give back if the task doesn't start after all.
    let own_registers: Vec<(u32, crate::win32::seh::DebugRegs)> = super::win16_ref(cpu)
        .map(|p| p.threads.iter().map(|t| (t.id, t.dr)).collect())
        .unwrap_or_default();
    let brings_vmm = match bring_win31_vmm(cpu, shims, fixed, &m.name) {
        Ok(brings) => brings,
        Err(message) => {
            free_tdb(cpu, tdb, psp);
            free_instance(cpu, instance, m.dgroup);
            module::release(cpu, m.handle);
            return Err(message);
        }
    };

    // Its thread: the Win16 process's main thread for the first task,
    // else a new one.
    let first = cpu.bus.win32.win16.tasks.is_empty();
    let (tid, stack32) = if first {
        let p = super::win16(cpu);
        let thread = &mut p.threads[0];
        thread.ctx = ctx;
        thread.suspended = 0;
        (thread.id, thread.stack.1)
    } else {
        match new_thread(cpu, ctx) {
            Some(made) => made,
            None => {
                if brings_vmm {
                    drop_win31_vmm(cpu, &own_registers);
                }
                free_tdb(cpu, tdb, psp);
                free_instance(cpu, instance, m.dgroup);
                module::release(cpu, m.handle);
                return Err(format!("There isn't enough memory to run {}.", m.name));
            }
        }
    };
    // It starts in the current directories of the program that starts
    // it, which DOS has (win32/directories.rs).
    let directories = crate::win32::directories::Directories::now(cpu);
    // Its process object, which its starters wait on.
    let win32 = &mut cpu.bus.win32;
    let process_id = if first {
        win32.win16.pid
    } else {
        win32.new_id()
    };
    let process_object = win32.objects.add(
        Kind::Process {
            id: process_id,
            exit_code: None,
        },
        None,
    );
    win32.win16.tasks.push(Task16 {
        tid,
        handle: tdb,
        module: m.handle,
        instance,
        psp,
        stack16: (ss, sp),
        stack32,
        frames: Vec::new(),
        arguments: arguments.to_string(),
        show,
        parent,
        process_object,
        process_id,
        exit_code: None,
        dta: (psp as u32) << 16 | 0x80,
        error_mode: 0,
        yielding: false,
        vectors: Vec::new(),
        inits: inits.to_vec(),
        directories: crate::savestate::Since(Some(directories)),
        shims: crate::savestate::Since(shims),
    });
    // A booting task logs where its program starts once its loader is
    // done (`enter_booted`).
    let starts = if booting {
        "boots its loader"
    } else {
        "starts"
    };
    cpu.bus.log_string(&format!(
        "[W16] Task {:04X} of {} {} at {:04X}:{:04X}, stack {:04X}:{:04X}",
        tdb, m.name, starts, cs, ip, ss, sp
    ));
    Ok(cpu.bus.win32.win16.tasks.len() - 1)
}

/// The size of the stack a program that loads its own segments runs its
/// loader on, as Wine's: a block of its own, which goes when the program
/// starts.
const BOOT_STACK: u16 = 0xFF00;

/// The registers a task of the program `m` starts with, as Windows 3.1
/// gives them: CS:IP its entry point, SS:SP its stack, in the automatic
/// data segment unless the header says otherwise (`module::initial_sp`),
/// DS and DI its instance, ES its PDB `psp`, SI the previous instance
/// `prev`, BX the stack's size (`module::stack_size`) and CX the local
/// heap's (fixtures/probe-win16-self-loading). None if the entry point's
/// segment isn't there.
fn entry_context(
    m: &super::Module16,
    parsed: &ne::Module,
    instance: u16,
    prev: u16,
    psp: u16,
) -> Option<Context> {
    let ss_seg = parsed.ss_sp.0;
    let ss = if ss_seg == 0 || ss_seg == parsed.auto_data {
        global::handle_to_sel(instance)
    } else {
        m.segments
            .get(ss_seg as usize - 1)
            .map_or(0, |s| s.selector)
    };
    let sp = module::initial_sp(parsed) & !1;
    let (cs_seg, ip) = parsed.cs_ip;
    let cs = m.segments.get(cs_seg.max(1) as usize - 1)?.selector;
    let mut ctx = Context {
        eip: ip as u32,
        eflags: 0x0202,
        seg: [psp, cs, ss, global::handle_to_sel(instance), 0, 0],
        ..Context::default()
    };
    ctx.gpr[EBX] = module::stack_size(parsed) as u32;
    ctx.gpr[ECX] = parsed.heap as u32;
    ctx.gpr[EDI] = instance as u32;
    ctx.gpr[ESI] = prev as u32;
    ctx.gpr[ESP] = sp as u32;
    Some(ctx)
}

/// KERNEL's BootTask, where the task of a program that loads its own
/// segments starts (`create_task`): its loader runs in the task, as
/// KRNL386 runs it, BootApp and then LoadAppSeg for each segment
/// BootApp left (`module::boot`). Then `enter_booted` starts it.
///
/// Two tasks of the program started before either ran (a Win32
/// program's two CreateProcess calls, which don't hand the new task the
/// turn as a task's WinExec does) both start here, and the second finds
/// the module booted by the first. Its loader doesn't run again, which
/// would allocate and load every segment a second time under the
/// first task's feet: it starts at once, with an instance of its own.
pub fn boot_program(cpu: &mut Cpu) {
    let Some(t) = super::current_task(cpu) else {
        return;
    };
    let module = cpu.bus.win32.win16.tasks[t].module;
    let resume = Context::of(cpu);
    if module::needs_boot(cpu, module) {
        module::boot(cpu, module, resume, 0, Vec::new());
    } else {
        enter_booted(cpu, &resume);
    }
}

/// The loader of the running task's program loaded its segments
/// (`boot_program`), and the program starts at its entry point, with
/// the automatic data segment the loader allocated as its instance, or
/// a copy if another task of it has that one (`module::new_instance`),
/// and the stack its header names there, as Windows 3.1 starts any
/// program (`entry_context`). The loader's stack, `booted`'s, goes. A
/// program whose loader left its entry point's segment, its stack's or
/// its automatic data segment unloaded can't start, and the task ends.
pub fn enter_booted(cpu: &mut Cpu, booted: &Context) {
    let Some(t) = super::current_task(cpu) else {
        return;
    };
    let (handle, module, psp) = {
        let task = &cpu.bus.win32.win16.tasks[t];
        (task.handle, task.module, task.psp)
    };
    let Some(index) = super::module_index(cpu, module) else {
        return;
    };
    let m = cpu.bus.win32.win16.modules[index].clone();
    // The instance before it may have none until now either.
    let mut prev = super::read_16(cpu, super::lin(cpu, handle, 0x0E));
    if prev == 0 {
        prev = last_instance(cpu, module);
        super::write_16(cpu, super::lin(cpu, handle, 0x0E), prev);
    }
    let instance = module::new_instance(cpu, index);
    let ctx = module::parsed_of(cpu, &m)
        .filter(|parsed| parsed.auto_data == 0 || instance != 0)
        .and_then(|parsed| entry_context(&m, &parsed, instance, prev, psp))
        .filter(|ctx| ctx.seg[Seg::CS as usize] != 0 && ctx.seg[Seg::SS as usize] != 0);
    let Some(ctx) = ctx else {
        free_instance(cpu, instance, m.dgroup);
        cpu.bus.log_string(&format!(
            "[W16] {} ended: its loader didn't load its entry point's segment, its \
             stack's or its automatic data segment.",
            m.name
        ));
        end(cpu, 0xFF);
        return;
    };
    let stack = global::handle_of(cpu, booted.seg[Seg::SS as usize]);
    global::free(cpu, stack);
    let (cs, ip) = (ctx.seg[Seg::CS as usize], ctx.eip as u16);
    let (ss, sp) = (ctx.seg[Seg::SS as usize], ctx.gpr[ESP] as u16);
    let task = &mut cpu.bus.win32.win16.tasks[t];
    task.instance = instance;
    task.stack16 = (ss, sp);
    super::write_16(cpu, super::lin(cpu, handle, 0x1C), instance);
    cpu.bus.log_string(&format!(
        "[W16] Task {:04X} of {} starts at {:04X}:{:04X}, stack {:04X}:{:04X}",
        handle, m.name, cs, ip, ss, sp
    ));
    crate::win32::system::load_context(cpu, &ctx);
}

/// The instance of the newest running task of the module `module` that
/// has one, or 0: the hPrevInstance of the next.
fn last_instance(cpu: &Cpu, module: u16) -> u16 {
    let tasks = &cpu.bus.win32.win16.tasks;
    tasks
        .iter()
        .filter(|t| t.exit_code.is_none() && t.module == module && t.instance != 0)
        .map(|t| t.instance)
        .next_back()
        .unwrap_or(0)
}

/// Free the instance `new_instance` made for a task that couldn't start:
/// its own copy of the automatic data segment, unless it is the module's
/// `dgroup`, which the module keeps.
fn free_instance(cpu: &mut Cpu, instance: u16, dgroup: u16) {
    if instance != 0 && instance != dgroup {
        global::free(cpu, instance);
    }
}

/// Where a task database keeps its events (Windows 3.1's nEvents): those
/// PostEvent gave the task that WaitEvent hasn't taken yet.
const TDB_EVENTS: u32 = 0x06;

/// The task `handle`, or the running task for 0: its index in
/// `State::tasks`, if it is a task that hasn't ended.
fn live_task(cpu: &Cpu, handle: u16) -> Option<usize> {
    if handle == 0 {
        return super::current_task(cpu);
    }
    cpu.bus
        .win32
        .win16
        .tasks
        .iter()
        .position(|t| t.handle == handle && t.exit_code.is_none())
}

/// The linear address of the events count in the task database of the
/// task `handle` (0 for the running task).
fn events_at(cpu: &Cpu, handle: u16) -> Option<u32> {
    let t = live_task(cpu, handle)?;
    let tdb = cpu.bus.win32.win16.tasks[t].handle;
    global::get(cpu, tdb).map(|a| a.base + TDB_EVENTS)
}

/// PostEvent(task): one more event for the task (0 for the running
/// one), which its next WaitEvent takes.
pub fn post_event(cpu: &mut Cpu, handle: u16) {
    if let Some(at) = events_at(cpu, handle) {
        let events = super::read_16(cpu, at);
        super::write_16(cpu, at, events.saturating_add(1));
    }
}

/// WaitEvent's part before any waiting: an event of the task (0 for the
/// running one) taken, if it has one. Whether it had.
pub fn take_event(cpu: &mut Cpu, handle: u16) -> bool {
    let Some(at) = events_at(cpu, handle) else {
        return false;
    };
    let events = super::read_16(cpu, at);
    if events == 0 {
        return false;
    }
    super::write_16(cpu, at, events - 1);
    true
}

/// Whether `handle` is the running task (or 0, which means it).
pub fn is_running_task(cpu: &Cpu, handle: u16) -> bool {
    handle == 0 || live_task(cpu, handle) == super::current_task(cpu)
}

/// The bytes of a client task's 16-bit stack.
const CLIENT_STACK: u32 = 0x8000;

/// Make a task with no program of its own, which runs the 16-bit code a
/// Win32 process calls (flat.rs), as Windows 95 gives each Win32 process
/// a task database: named `name`, its thread starting at the 32-bit
/// context `ctx`, which gets its stack and TIB selector, waiting. Its
/// thread's id and its handle.
pub(super) fn client_task(
    cpu: &mut Cpu,
    name: &str,
    mut ctx: Context,
) -> Result<(u32, u16), String> {
    let live = cpu
        .bus
        .win32
        .win16
        .tasks
        .iter()
        .filter(|t| t.exit_code.is_none())
        .count();
    let full = || "There are too many Windows programs running.".to_string();
    if live >= MAX_TASKS {
        return Err(full());
    }
    let memory = || format!("There isn't enough memory for {}'s 16-bit calls.", name);
    let Some((tdb, psp)) = new_tdb(cpu) else {
        return Err(memory());
    };
    let stack = global::alloc(cpu, global::GMEM_ZEROINIT, CLIENT_STACK, tdb, false);
    if stack == 0 {
        free_tdb(cpu, tdb, psp);
        return Err(memory());
    }
    let tdb_base = global::get(cpu, tdb).map_or(0, |a| a.base);
    if let Some(a) = cpu.bus.win32.win16.arena.get_mut(&ldt::index(tdb)) {
        a.owner = tdb;
    }
    let module = super::Module16 {
        name: name.to_ascii_uppercase(),
        expected_version: 0x0400,
        ..super::Module16::default()
    };
    let environment = environment_block(cpu, name, tdb);
    write_tdb(
        cpu,
        tdb_base,
        tdb,
        psp,
        &module,
        0,
        0,
        1,
        0,
        environment,
        "",
    );
    // Its thread: the Win16 process's main thread if no task has it,
    // else a new one.
    let first = cpu.bus.win32.win16.tasks.is_empty();
    let made = if first {
        let p = super::win16(cpu);
        let thread = &mut p.threads[0];
        thread.suspended = 0;
        Some((thread.id, thread.stack.1))
    } else {
        new_thread(cpu, ctx)
    };
    let Some((tid, stack32)) = made else {
        free_tdb(cpu, tdb, psp);
        return Err(memory());
    };
    let p = super::win16(cpu);
    let thread = p
        .threads
        .iter_mut()
        .find(|t| t.id == tid)
        .expect("the task's thread");
    ctx.gpr[ESP] = stack32;
    ctx.seg[Seg::FS as usize] = thread.selector;
    thread.ctx = ctx;
    thread.wait = Some(crate::win32::thread::Wait::default());
    let process_id = p.id;
    cpu.bus.win32.win16.tasks.push(Task16 {
        tid,
        handle: tdb,
        psp,
        stack16: (global::handle_to_sel(stack), CLIENT_STACK as u16),
        stack32,
        show: 1,
        process_id,
        dta: (psp as u32) << 16 | 0x80,
        ..Task16::default()
    });
    cpu.bus.log_string(&format!(
        "[W16] Task {:04X} runs {}'s 16-bit calls",
        tdb, name
    ));
    Ok((tid, tdb))
}

/// The client task `tid` (`client_task`) ends with its Win32 process:
/// its thread, its blocks and its selectors go. The Win16 process stays,
/// even without tasks; whoever ends the Win32 process sees to that.
pub(super) fn end_client_task(cpu: &mut Cpu, tid: u32) {
    let Some(t) = cpu.bus.win32.win16.tasks.iter().position(|k| k.tid == tid) else {
        return;
    };
    let task = cpu.bus.win32.win16.tasks[t].clone();
    if task.exit_code.is_some() {
        return;
    }
    cpu.bus.win32.win16.tasks[t].exit_code = Some(0);
    cpu.bus.win32.win16.tasks[t].frames.clear();
    if cpu.bus.win32.win16.lock == tid {
        cpu.bus.win32.win16.lock = 0;
    }
    let pid = cpu.bus.win32.win16.pid;
    if let Some(p) = cpu.bus.win32.processes.iter().position(|k| k.id == pid)
        && let Some(i) = cpu.bus.win32.processes[p]
            .threads
            .iter()
            .position(|k| k.id == tid)
    {
        crate::win32::thread::end(cpu, p, i, 0);
    }
    crate::win32::end_win16_vga(cpu, tid);
    crate::win32::user32::destroy_thread_windows(cpu, tid);
    crate::win32::user32::ddeml::thread_ended(cpu, tid);
    super::comm::task_ended(cpu, task.handle);
    super::ole2::task_ended(cpu, task.handle);
    super::misc::task_ended(cpu, task.tid);
    super::notify::task_ended(cpu, task.handle);
    crate::win32::shims::win31::gdi_heap::task_ended(cpu, task.handle);
    // Its locks (INT 21h AH=5Ch) go before its PDB's selector is free
    // for another task to have, and them with it.
    cpu.bus
        .disk
        .release_locks(crate::disk::TASK_OWNER | task.psp as u32);
    free_tdb(cpu, task.handle, task.psp);
}

/// A task database in conventional memory, with its PDB at 100h
/// (`dos::alloc_task_database`), and a selector for the PDB: the task
/// database's handle and the PDB's selector, or None without the memory.
fn new_tdb(cpu: &mut Cpu) -> Option<(u16, u16)> {
    use super::dos::{PDB_OFFSET, TDB_SIZE};
    let segment = super::dos::alloc_task_database(cpu)?;
    let base = segment as u32 * 16;
    let tdb = global::create_block(cpu, global::GMEM_ZEROINIT, base, TDB_SIZE, 0, false, true);
    let psp = cpu.bus.win32.win16.ldt.alloc(1);
    let (Some(tdb), Some(psp)) = (tdb, psp) else {
        if let Some(tdb) = tdb {
            global::free(cpu, tdb);
        }
        if let Some(psp) = psp {
            cpu.bus.win32.win16.ldt.free(psp, 1);
        }
        super::dos::free_task_database(cpu, segment);
        return None;
    };
    let system = super::win16(cpu).system;
    ldt::write(
        cpu,
        system,
        psp,
        ldt::segment(base + PDB_OFFSET, 0xFF, ldt::ACCESS_DATA),
    );
    Some((tdb, psp))
}

/// The task database `tdb` and its PDB `psp` go, with the blocks either
/// owns (its environment, a client's stack, blocks FarSetOwner gave to
/// the PDB): the files the PDB's handles refer to close, and the task
/// database's DOS memory is free again (`dos::free_pdb`).
fn free_tdb(cpu: &mut Cpu, tdb: u16, psp: u16) {
    global::free_task_owned(cpu, tdb, psp);
    global::free(cpu, tdb);
    super::dos::free_pdb(cpu, psp);
    cpu.bus.win32.win16.ldt.free(psp, 1);
}

/// The task's environment block: the Win16 process's environment, then
/// a word 1 and the program's path, as DOS has them. Its selector.
fn environment_block(cpu: &mut Cpu, path: &str, owner: u16) -> u16 {
    let mut bytes = Vec::new();
    if let Some(p) = super::win16_ref(cpu) {
        for v in &p.environment {
            bytes.extend_from_slice(&crate::dosstr::to_bytes(v));
            bytes.push(0);
        }
    }
    bytes.push(0);
    bytes.extend_from_slice(&[1, 0]);
    bytes.extend_from_slice(&crate::dosstr::to_bytes(path));
    bytes.push(0);
    let h = global::alloc(cpu, global::GMEM_ZEROINIT, bytes.len() as u32, owner, false);
    if let Some(a) = global::get(cpu, h) {
        super::poke(cpu, a.base, &bytes);
    }
    global::handle_to_sel(h)
}

/// Fill the task database at `base`, and its PDB `psp` past what
/// `dos::alloc_task_database` wrote: the environment and the command
/// tail.
#[allow(clippy::too_many_arguments)]
fn write_tdb(
    cpu: &mut Cpu,
    base: u32,
    tdb: u16,
    psp: u16,
    m: &super::Module16,
    instance: u16,
    prev: u16,
    show: u16,
    parent: u16,
    environment: u16,
    arguments: &str,
) {
    let w16 = |cpu: &mut Cpu, at: u32, v: u16| super::write_16(cpu, base + at, v);
    w16(cpu, 0x0C, tdb);
    w16(cpu, 0x0E, prev);
    w16(cpu, 0x14, 0x037F);
    w16(cpu, 0x1A, m.expected_version);
    w16(cpu, 0x1C, instance);
    w16(cpu, 0x1E, m.handle);
    w16(cpu, 0x22, parent);
    w16(cpu, 0x60, psp);
    super::write_32(cpu, base + 0x62, (psp as u32) << 16 | 0x80);
    w16(cpu, 0xA8, show);
    let mut name = m.name.as_bytes().to_vec();
    name.resize(8, 0);
    super::poke(cpu, base + 0xF2, &name);
    w16(cpu, 0xFA, 0x4454);
    // The PDB.
    let pdb = super::lin(cpu, psp, 0);
    super::poke(cpu, pdb, &[0xCD, 0x20]);
    super::write_16(cpu, pdb + 0x02, 0xA000);
    super::write_16(cpu, pdb + 0x2C, environment);
    let mut tail = crate::dosstr::to_bytes(arguments);
    if !tail.is_empty() && tail[0] != b' ' {
        tail.insert(0, b' ');
    }
    tail.truncate(0x7E);
    // Windows 95 ends a command tail with a NUL, as WinMain's command
    // line needs, and only an empty one with DOS's carriage return.
    let mut line = vec![tail.len() as u8];
    line.extend_from_slice(&tail);
    line.push(if tail.is_empty() { 0x0D } else { 0 });
    super::poke(cpu, pdb + 0x80, &line);
}

/// A thread of the Win16 process for a new task, which starts at `ctx`:
/// its TIB, its TIB's selector and its 32-bit stack. Its id and its
/// 32-bit stack's top.
fn new_thread(cpu: &mut Cpu, ctx: Context) -> Option<(u32, u32)> {
    let pid = cpu.bus.win32.win16.pid;
    let index = super::win16(cpu).threads.len();
    if index >= MAX_TASKS {
        return None;
    }
    let selector = crate::win32::thread::selector_of(index);
    let made = super::with_win16(cpu, pid, |p, bus| {
        let memory = &mut p.memory;
        let stack = memory.reserve(None, thunk::STACK32, PRIVATE, SHARED)?;
        let top = stack + thunk::STACK32;
        memory.commit(bus, stack, thunk::STACK32, USER | WRITABLE)?;
        let tib = memory.reserve(None, GRANULARITY, SHARED, SYSTEM)?;
        memory.commit(bus, tib, PAGE, USER | WRITABLE)?;
        let block = crate::win32::loader::process_block(p.command_line);
        for (field, value) in [
            (0x00, 0xFFFF_FFFF),
            (0x04, top),
            (0x08, stack),
            (0x18, tib),
            (0x2C, tib + crate::win32::loader::TLS_ARRAY),
            (crate::win32::loader::TIB_PROCESS, block),
        ] {
            memory.write_32(bus, tib + field, value)?;
        }
        Some((stack, top, tib))
    })??;
    let (stack, top, tib) = made;
    let system = super::win16(cpu).system;
    crate::win32::system::set_tib(cpu, system, selector, tib);
    let win32 = &mut cpu.bus.win32;
    let id = win32.new_id();
    let object = win32.objects.add(
        Kind::Thread {
            id,
            exit_code: None,
        },
        None,
    );
    let dr = debug_registers(cpu);
    super::win16(cpu).threads.push(Thread {
        id,
        object,
        tib,
        selector,
        stack: (stack, top),
        ctx,
        dr,
        ..Thread::default()
    });
    // A task that ran alone has a turn to end now, as after CreateThread.
    crate::win32::thread::arm_turn(cpu);
    Some((id, top))
}

/// Give the Win16 process Windows 3.1's VMM (`Shim::Win31Vmm`), once:
/// VMM's pages and page directory (`loader::commit_win31_vmm`), the
/// LDT's alias (`ldt::LDT_ALIAS`) and one set of debug registers for its
/// tasks (`share_debug_registers`). They stay until the process ends, as
/// they are the machine's on Windows 3.1. A task with the shim calls it
/// as it starts; it holds all of Windows 3.1's VMM, so a Windows 3.1
/// profile could call it as the Win16 process starts, with no shim. Why
/// VMM's pages couldn't be put in place, if they couldn't.
pub(crate) fn win31_vmm(cpu: &mut Cpu) -> Result<(), crate::win32::loader::Win31VmmFailure> {
    use crate::win32::loader::Win31VmmFailure;
    if *cpu.bus.win32.win16.win31_vmm {
        return Ok(());
    }
    let pid = cpu.bus.win32.win16.pid;
    super::with_win16(cpu, pid, |p, bus| {
        crate::win32::loader::commit_win31_vmm(&mut p.memory, bus)
    })
    .unwrap_or(Err(Win31VmmFailure::NoMemory))?;
    let system = super::win16(cpu).system;
    ldt::write(
        cpu,
        system,
        ldt::LDT_ALIAS,
        ldt::segment(
            crate::win32::memory::SYSTEM + crate::win32::system::LDT_OFFSET,
            8 * crate::win32::system::LDT_ENTRIES - 1,
            ldt::ACCESS_DATA,
        ),
    );
    *cpu.bus.win32.win16.win31_vmm = true;
    start_sharing_debug_registers(cpu);
    cpu.bus.log_string(
        "[W16] Windows 3.1's VMM: the LDT's alias, VMM's pages, one set of debug registers \
         for the tasks",
    );
    Ok(())
}

/// Give the Win16 process Windows 3.1's VMM (`win31_vmm`) for the task
/// `name` that starts with `shims`, of which `fixed` are those a game
/// fix gave it, if it has the shim and the process hasn't VMM yet.
/// Whether it brought it. When VMM can't be given, a program a game fix
/// gives it to doesn't start (the message for the user); one that has it
/// from the setting `windows_shims` alone starts without it, as the
/// setting gives every program the whole set and most need only the
/// rest of it (the GDI heap).
fn bring_win31_vmm(
    cpu: &mut Cpu,
    shims: crate::win32::shims::Shims,
    fixed: crate::win32::shims::Shims,
    name: &str,
) -> Result<bool, String> {
    use crate::win32::loader::Win31VmmFailure;
    let vmm = crate::win32::shims::Shim::Win31Vmm;
    if !shims.has(vmm) || *cpu.bus.win32.win16.win31_vmm {
        return Ok(false);
    }
    match win31_vmm(cpu) {
        Ok(()) => Ok(true),
        Err(_) if !fixed.has(vmm) => {
            cpu.bus.log_string(&format!(
                "[W16] {} starts without Windows 3.1's VMM, which only windows_shims gave it",
                name
            ));
            Ok(false)
        }
        Err(Win31VmmFailure::NoPlace) => Err(format!(
            "{} needs Windows 3.1's VMM, which the 16-bit programs restored from a state \
             saved by an older Rust-DOS can't give it. Quit every Windows program, then start \
             it again.",
            name
        )),
        Err(Win31VmmFailure::NoMemory) => {
            Err(format!("There isn't enough memory to run {}.", name))
        }
    }
}

/// As the tasks start sharing their debug registers (`win31_vmm`), give
/// them all one set, as Windows 3.1 has one for the machine: the running
/// task's, which its level 0 code may have armed, else, when a Win32
/// program started the task that brought VMM, those of the task that ran
/// last, or, before any task ran, the first live task's.
fn start_sharing_debug_registers(cpu: &mut Cpu) {
    let win32 = &cpu.bus.win32;
    let running = win32
        .processes
        .get(win32.running)
        .and_then(|p| p.current_thread())
        .map(|t| t.id)
        .filter(|&id| super::is_task(win32, id));
    let last = *win32.win16.last_task;
    let live = |t: &&Task16| t.exit_code.is_none();
    let first = win32.win16.tasks.iter().find(live).map(|t| t.tid);
    let from = running.or((last != 0).then_some(last)).or(first);
    let Some(from) = from else { return };
    let dr = match running {
        Some(_) => crate::win32::seh::debug_registers(cpu),
        None => super::win16_ref(cpu)
            .and_then(|p| p.threads.iter().find(|t| t.id == from))
            .map_or_else(Default::default, |t| t.dr),
    };
    share_debug_registers(&mut cpu.bus.win32, from, &dr);
}

/// Take Windows 3.1's VMM away again (`win31_vmm`), when the task that
/// brought it couldn't start after all: its pages, the LDT's alias and
/// the tasks' shared debug registers, each thread getting back its own,
/// `registers`, as they were before.
fn drop_win31_vmm(cpu: &mut Cpu, registers: &[(u32, crate::win32::seh::DebugRegs)]) {
    let pid = cpu.bus.win32.win16.pid;
    super::with_win16(cpu, pid, |p, bus| {
        crate::win32::loader::release_win31_vmm(&mut p.memory, bus)
    });
    let system = super::win16(cpu).system;
    ldt::write(cpu, system, ldt::LDT_ALIAS, 0);
    for thread in &mut super::win16(cpu).threads {
        if let Some((_, dr)) = registers.iter().find(|(id, _)| *id == thread.id) {
            thread.dr = *dr;
        }
    }
    *cpu.bus.win32.win16.win31_vmm = false;
    cpu.bus.log_string("[W16] Windows 3.1's VMM taken away: the task that brought it didn't start");
}

/// Whether the thread `tid` shares its debug registers with the other
/// tasks (`share_debug_registers`): a task's, once the Win16 process has
/// Windows 3.1's VMM (`win31_vmm`).
pub fn shares_debug_registers(win32: &crate::win32::Win32, tid: u32) -> bool {
    *win32.win16.win31_vmm && super::is_task(win32, tid)
}

/// Windows 3.1 has one set of debug registers for all its tasks: what
/// one task's level 0 code writes in DR1 (the one probed,
/// tests/win16/data/win31-vmm/) the other tasks read. Each task here is
/// a thread, which keeps its own (`Thread::dr`), as on Windows 98. Once
/// the Win16 process has Windows 3.1's VMM (`win31_vmm`), when the task
/// `tid` stops running, ends or has its registers set, its debug
/// registers `dr` become every task's. Whether they did.
pub fn share_debug_registers(
    win32: &mut crate::win32::Win32,
    tid: u32,
    dr: &crate::win32::seh::DebugRegs,
) -> bool {
    if !shares_debug_registers(win32, tid) {
        return false;
    }
    // Each thread switch of a task comes here: the tasks that still run
    // are looked up once, ended ones left out.
    let crate::win32::Win32 {
        processes, win16, ..
    } = win32;
    let live: std::collections::HashSet<u32> = win16
        .tasks
        .iter()
        .filter(|t| t.exit_code.is_none())
        .map(|t| t.tid)
        .collect();
    if let Some(process) = processes.iter_mut().find(|p| p.id == win16.pid) {
        for thread in &mut process.threads {
            if thread.exit_code.is_none() && live.contains(&thread.id) {
                thread.dr = *dr;
            }
        }
    }
    true
}

/// The debug registers a new task starts with, and once the tasks share
/// them (`share_debug_registers`) those GetThreadContext and
/// SetThreadContext find for a task that doesn't run: all clear, as a
/// new thread's are, until the Win16 process has Windows 3.1's VMM; then
/// the processor's while a task runs, which its level 0 code may have
/// changed since it last stopped, else those the tasks keep.
pub fn debug_registers(cpu: &Cpu) -> crate::win32::seh::DebugRegs {
    let win32 = &cpu.bus.win32;
    if !*win32.win16.win31_vmm {
        return Default::default();
    }
    let running = win32
        .processes
        .get(win32.running)
        .and_then(|p| p.current_thread());
    if running.is_some_and(|t| super::is_task(win32, t.id)) {
        return crate::win32::seh::debug_registers(cpu);
    }
    let process = win32.processes.iter().find(|p| p.id == win32.win16.pid);
    process
        .and_then(|p| {
            // Every task that still runs has them; an ended one's may be
            // older (`share_debug_registers` leaves it out).
            let live = |t: &&Thread| {
                t.exit_code.is_none()
                    && (win32.win16.tasks.iter()).any(|k| k.tid == t.id && k.exit_code.is_none())
            };
            // With none left (a client's task ended last), the task that
            // ran last has them.
            let last = |t: &&Thread| t.id == *win32.win16.last_task;
            p.threads.iter().find(live).or_else(|| p.threads.iter().find(last))
        })
        .map_or_else(Default::default, |t| t.dr)
}

/// Whether the thread `t` of the process `p` may run now as the Win16
/// lock goes: one that isn't a task's may; a task may when no other task
/// holds the lock and can run, and no task the last message between
/// tasks went to (`directed`) waits for its turn.
pub fn may_run(win32: &crate::win32::Win32, p: usize, t: usize) -> bool {
    let win16 = &win32.win16;
    if win16.pid == 0 || (win16.lock == 0 && win16.directed == 0) {
        return true;
    }
    let Some(process) = win32.processes.get(p) else {
        return true;
    };
    if process.id != win16.pid {
        return true;
    }
    let thread = &process.threads[t];
    if thread.id == win16.lock || !win16.tasks.iter().any(|k| k.tid == thread.id) {
        return true;
    }
    let can_run = |tid: u32| tid != 0 && process.threads.iter().any(|h| h.id == tid && h.ready());
    // The holder can't run (it waits, or ended): the lock is free.
    if can_run(win16.lock) {
        return false;
    }
    // The task a message or a reply went to has the next turn.
    thread.id == win16.directed || !can_run(win16.directed)
}

/// A message went between two threads: `from` sent it to a window of
/// `to`, or replied to one `to` sent. When both are tasks, `to` has the
/// next turn once the lock is free.
///
/// Windows 3.1's SendMessage to another task's window switches to that
/// task, which handles the message, and the reply switches back: a third
/// task that is ready doesn't run in between. Here the sender gives up
/// the lock when it waits for the reply, so the receiver runs next; the
/// receiver gives up its turn as it replies in GetMessage, PeekMessage or
/// SendMessage's wait (USER32's `sender_goes_on`) or with ReplyMessage,
/// so the sender runs next. Without this, a task that had just started ran between a message
/// and its reply: the Metal Marines CD's launcher was still being
/// activated, as the Video for Windows setup hid its window, when the
/// setup's next task activated its dialog, and the rest of the
/// launcher's activation then brought it back over the dialog.
pub fn hand_turn(win32: &mut crate::win32::Win32, from: u32, to: u32) {
    if from != to && both_tasks(win32, from, to) {
        win32.win16.directed = to;
    }
}

/// Whether the threads `a` and `b` both run tasks.
pub fn both_tasks(win32: &crate::win32::Win32, a: u32, b: u32) -> bool {
    super::is_task(win32, a) && super::is_task(win32, b)
}

/// The thread `tid` runs: if it is a task's, it takes the Win16 lock,
/// and the turn handed to it is taken.
pub fn entered(win32: &mut crate::win32::Win32, tid: u32) {
    if win32.win16.directed == tid {
        win32.win16.directed = 0;
    }
    if super::is_task(win32, tid) {
        win32.win16.lock = tid;
        *win32.win16.last_task = tid;
    }
}

/// The running task gives up its turn: another task that is ready runs,
/// and this one when its turn comes again. It goes on at `ctx`.
pub fn yield_now(cpu: &mut Cpu, ctx: Context) {
    crate::win32::system::load_context(cpu, &ctx);
    give_up_turn(cpu);
}

/// The running task gives up its turn where the processor is: another
/// task that is ready runs, the one `hand_turn` named first.
pub fn give_up_turn(cpu: &mut Cpu) {
    cpu.bus.win32.win16.lock = 0;
    crate::win32::thread::reschedule(cpu);
}

/// InitTask, a register function: the local heap, the libraries' entry
/// points (each a call into 16-bit code, after which it runs again), and
/// the registers the startup code wants back.
pub fn init_task(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let t = super::current_task(cpu)?;
    // The libraries' entry points first, one at a time.
    if let Some(dll) = next_init(cpu, t) {
        let mut resume = Context::of(cpu);
        // Back to the trap, to go on.
        resume.eip = resume.eip.wrapping_sub(crate::win32::TRAP_LEN);
        call_lib_init(cpu, dll, resume, thunk::THEN_TASK, Vec::new());
        return None;
    }
    let task = cpu.bus.win32.win16.tasks[t].clone();
    let ds = cpu.ds();
    // INSTANCEDATA at DS:0: the stack's top and bottom.
    let base = cpu.seg_cache(Seg::DS).base;
    let sp = cpu.sp();
    let stack = cpu.bx();
    let stackmin = sp;
    let stacktop = stackmin.saturating_sub(stack).saturating_add(150);
    cpu.bus.guest_write_16(base + 0x0A, stacktop);
    cpu.bus.guest_write_16(base + 0x0C, stackmin);
    cpu.bus.guest_write_16(base + 0x0E, stackmin);
    // The local heap.
    let heap = cpu.cx();
    if heap != 0 {
        super::local::init(cpu, ds, 0, heap);
    }
    // The command line, past its blanks. An empty one is the tail's
    // length byte, 0, as an empty string, where Windows 95 points.
    let pdb = super::lin(cpu, task.psp, 0);
    let len = super::peek(cpu, pdb + 0x80, 1).map_or(0, |b| b[0]);
    let tail = super::peek(cpu, pdb + 0x81, len as usize).unwrap_or_default();
    let blanks = tail
        .iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count();
    cpu.set_ax(1);
    cpu.set_bx(if len == 0 { 0x80 } else { 0x81 + blanks as u16 });
    cpu.set_cx(stacktop);
    cpu.set_dx(task.show);
    let prev = super::read_16(cpu, super::lin(cpu, task.handle, 0x0E));
    cpu.set_si(prev);
    cpu.set_di(task.instance);
    let psp = task.psp;
    load_es(cpu, psp);
    None
}

/// Load ES with `sel`, as the context switch would.
fn load_es(cpu: &mut Cpu, sel: u16) {
    let mut ctx = Context::of(cpu);
    ctx.seg[Seg::ES as usize] = sel;
    crate::win32::system::load_context(cpu, &ctx);
}

/// The next library of the task `t` whose entry point is yet to run.
fn next_init(cpu: &mut Cpu, t: usize) -> Option<u16> {
    let task = &mut cpu.bus.win32.win16.tasks[t];
    if task.inits.is_empty() {
        return None;
    }
    Some(task.inits.remove(0))
}

/// Initialize the library `module` as Windows 95 does when it loads one:
/// a self-loading library's loader loads its segments first
/// (`module::boot`), then its entry point runs (`call_lib_main`), then,
/// for a library made for Windows 4.0, the DllEntryPoint it exports,
/// with DLL_PROCESS_ATTACH. `then` runs, with `data`, after them.
pub fn call_lib_init(cpu: &mut Cpu, module: u16, resume: Context, then: u16, data: Vec<u32>) {
    if module::needs_boot(cpu, module) {
        module::boot(cpu, module, resume, then, data);
        return;
    }
    let mut chained = vec![then as u32, module as u32];
    chained.extend(data);
    call_lib_main(cpu, module, resume, thunk::THEN_DLL_ENTRY, chained);
}

/// A library's entry point returned (`call_lib_init`): its DllEntryPoint
/// runs next, if it has one, and then the `then` it was given.
pub fn then_dll_entry(cpu: &mut Cpu, value: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let then = data.first().copied().unwrap_or(0) as u16;
    let module = data.get(1).copied().unwrap_or(0) as u16;
    let rest = data.get(2..).map(<[u32]>::to_vec).unwrap_or_default();
    let packed_driver = then == thunk::THEN_PACKED_DRIVER;
    if packed_driver && value as u16 == 0 {
        return super::gdi::packed_lib_main_failed(cpu, &rest, ctx);
    }
    let Some((target, instance, ds, heap)) = dll_entry_point(cpu, module, packed_driver) else {
        return thunk::THENS[then as usize](cpu, u32::from(packed_driver), &rest, ctx);
    };
    cpu.bus.log_string(&format!(
        "[W16] Calling DllEntryPoint at {:04X}:{:04X}",
        target >> 16,
        target & 0xFFFF
    ));
    let mut regs = Context::default();
    regs.seg[Seg::DS as usize] = ds;
    regs.seg[Seg::ES as usize] = ds;
    regs.gpr[EAX] = ds as u32;
    // DllEntryPoint(dwReason, hInst, wDS, wHeapSize, dwReserved1,
    // wReserved2), Pascal's order.
    let args = [0, 1, instance, ds, heap, 0, 0, 0];
    let stack = thunk::stack16_for(cpu, ctx);
    thunk::call16_regs(cpu, target, &args, regs, *ctx, then, rest, stack);
    None
}

/// The DllEntryPoint of the library `module`, if it is one made for
/// Windows 4.0 that exports one: its 16:16 address, the library's
/// instance, its data segment's selector and its local heap's size.
fn dll_entry_point(cpu: &Cpu, module: u16, packed_driver: bool) -> Option<(u32, u16, u16, u16)> {
    let m = &cpu.bus.win32.win16.modules[super::module_index(cpu, module)?];
    if m.builtin.is_some() || m.flags & ne::LIBMODULE == 0 || m.expected_version < 0x0400 {
        return None;
    }
    let parsed = module::parsed_of(cpu, m)?;
    let ordinal = if packed_driver {
        // The packed driver load looks up the callback in resident names.
        parsed.resident_names.iter().find_map(|(name, ordinal)| {
            name.eq_ignore_ascii_case("DllEntryPoint").then_some(*ordinal)
        })?
    } else {
        module::ordinal_of(cpu, m.handle, "DllEntryPoint")?
    };
    let target = module::entry_point(cpu, m.handle, ordinal);
    if target == 0 {
        return None;
    }
    let heap = parsed.heap;
    let instance = if m.dgroup != 0 { m.dgroup } else { m.handle };
    Some((target, instance, global::handle_to_sel(m.dgroup), heap))
}

/// Call the entry point (LibMain's startup) of the library `module`, the
/// context `resume` going on afterwards, as Windows 3.1 calls it: CX the
/// heap's size, DI the instance, DS and ES its data segment. `then`
/// runs, with `data`, when it returns; when there is no entry point,
/// at once.
pub fn call_lib_main(cpu: &mut Cpu, module: u16, mut resume: Context, then: u16, data: Vec<u32>) {
    let skip = |cpu: &mut Cpu, resume: &mut Context, data: &[u32]| {
        // A DLL without LibMain has no initialization failure to report.
        if let Some(value) = thunk::THENS[then as usize](cpu, 1, data, resume) {
            resume.gpr[EAX] = resume.gpr[EAX] & 0xFFFF_0000 | value & 0xFFFF;
            crate::win32::system::load_context(cpu, resume);
        }
    };
    let Some(index) = super::module_index(cpu, module) else {
        skip(cpu, &mut resume, &data);
        return;
    };
    let m = cpu.bus.win32.win16.modules[index].clone();
    let Some(parsed) = module::parsed_of(cpu, &m) else {
        skip(cpu, &mut resume, &data);
        return;
    };
    let (cs_seg, ip) = parsed.cs_ip;
    let Some(cs) = (cs_seg != 0)
        .then(|| m.segments.get(cs_seg as usize - 1))
        .flatten()
        .map(|s| s.selector)
    else {
        skip(cpu, &mut resume, &data);
        return;
    };
    let ds = global::handle_to_sel(m.dgroup);
    let mut regs = Context::default();
    regs.gpr[ECX] = parsed.heap as u32;
    regs.gpr[EDI] = if m.dgroup != 0 { m.dgroup } else { m.handle } as u32;
    regs.seg[Seg::DS as usize] = ds;
    regs.seg[Seg::ES as usize] = ds;
    regs.gpr[EAX] = ds as u32;
    cpu.bus.log_string(&format!(
        "[W16] Calling {}'s entry point at {:04X}:{:04X}",
        m.name, cs, ip
    ));
    let stack = thunk::stack16_for(cpu, &resume);
    thunk::call16_regs(
        cpu,
        (cs as u32) << 16 | ip as u32,
        &[],
        regs,
        resume,
        then,
        data,
        stack,
    );
}

/// A library's entry point returned: the context goes on as it was.
pub fn then(_: &mut Cpu, _: u32, _: &[u32], ctx: &mut Context) -> Option<u32> {
    Some(ctx.gpr[EAX])
}

/// What `exec` started: the instance the caller gets (the module's
/// 16-bit handle for a Win32 program, `alias_win32`, 33 for a DOS
/// program), the new task's thread when it is a Windows 3.1 program's,
/// and the process and thread handles of a Win32 or DOS program's
/// process, which the caller closes (`close_process`).
pub struct Started {
    pub instance: u16,
    pub thread: Option<u32>,
    pub process: Option<(u32, u32)>,
}

/// Close the handles of the process `exec` started, if it started one.
pub fn close_process(cpu: &mut Cpu, started: &Started) {
    if let Some((process, thread)) = started.process {
        crate::win32::object::close(cpu, process);
        crate::win32::object::close(cpu, thread);
    }
}

/// The W32 version whose saves have the Win32 programs' 16-bit handles
/// (`State::exec32`).
pub const EXEC32_SAVED: u16 = 147;

/// The W32 version whose saves have each task's shims (`Task16::shims`),
/// whether the Win16 process has Windows 3.1's VMM, and the task that
/// ran last (`State::win31_vmm`, `State::last_task`).
pub const TASK_SHIMS_SAVED: u16 = 155;

/// A Win32 program `exec` started, and the 16-bit handle of its module.
#[derive(Clone, Debug, Default)]
pub struct Exec32 {
    /// The handle: a block of KERNEL's, which 16-bit code can't tell from
    /// a module database by its selector.
    pub handle: u16,
    /// Its process's id, and the base of its image: its instance, as
    /// GetWindowLong gives it for its windows.
    pub pid: u32,
    pub base: u32,
    /// Its file's DOS path, as GetModuleFileName gives it.
    pub path: String,
}

crate::state_fields!(Exec32 {
    handle,
    pid,
    base,
    path
});

/// The 16-bit handle of the Win32 program `exec` started as the process
/// `pid` from `path`, or 33 when no block is left for one. On Windows 98
/// each Win32 process has a 16-bit module, an alias of its own, which
/// 16-bit code knows it by: WinExec returns its handle, as for a
/// Windows 3.1 program the instance, and GetWindowWord(GWW_HINSTANCE)
/// gives it for the program's windows, GetModuleUsage 1 and
/// GetModuleFileName its path while it runs
/// (fixtures/probe-winexec-win32). A setup that waits for an installer
/// it started by looking for a window with that instance, as
/// InstallShield 3's LaunchAppAndWait does, finds it then. The handle
/// goes as the process ends (`exec32_ending`).
fn alias_win32(cpu: &mut Cpu, pid: u32, path: &str) -> u16 {
    let handle = global::alloc(cpu, global::GMEM_ZEROINIT, 0x40, 0, false);
    if handle == 0 {
        return 33;
    }
    let base = cpu
        .bus
        .win32
        .processes
        .iter()
        .find(|p| p.id == pid)
        .map_or(0, |p| p.image_base);
    cpu.bus.win32.win16.exec32.push(Exec32 {
        handle,
        pid,
        base,
        path: path.to_string(),
    });
    handle
}

/// The Win32 program `exec` started whose 16-bit handle `handle` is, if
/// it still runs.
pub fn exec32(cpu: &Cpu, handle: u16) -> Option<&Exec32> {
    let exec32 = &cpu.bus.win32.win16.exec32;
    exec32
        .iter()
        .find(|e| handle != 0 && e.handle | 1 == handle | 1)
}

/// The 16-bit handle that GetWindowWord(GWW_HINSTANCE) gives for the
/// window `hwnd` whose instance is `instance`: its program's, when
/// `exec` started that program and it is the program's own image.
pub fn exec32_instance(cpu: &Cpu, hwnd: u32, instance: u32) -> Option<u16> {
    let win32 = &cpu.bus.win32;
    let tid = win32.user.window(hwnd)?.tid;
    let (p, _) = crate::win32::thread::find(win32, tid)?;
    let pid = win32.processes[p].id;
    let alias = win32.win16.exec32.iter().find(|e| e.pid == pid)?;
    (alias.base == instance).then_some(alias.handle)
}

/// The process `pid` ends: the 16-bit handle of its module goes, so
/// GetModuleUsage gives 0 for it.
pub fn exec32_ending(cpu: &mut Cpu, pid: u32) {
    while let Some(i) = cpu.bus.win32.win16.exec32.iter().position(|e| e.pid == pid) {
        let alias = cpu.bus.win32.win16.exec32.remove(i);
        global::free(cpu, alias.handle);
    }
}

/// Who called `exec`, for `then_exec_booted` to answer as that caller
/// does: KERNEL's WinExec or LoadModule, or DOS's EXEC.
pub const EXEC_BY_KERNEL: u32 = 0;
pub const EXEC_BY_DOS: u32 = 1;
/// WinExec. For it and for DOS's EXEC a DOS program's file comes before a
/// loaded library of its name. `then_exec_booted` answers it as
/// `EXEC_BY_KERNEL`.
pub const EXEC_BY_WIN_EXEC: u32 = 2;

/// `exec`'s answer when the program's loader runs first, in the calling
/// task: the caller's context goes on later, from `then_exec_booted`,
/// which gives the caller what `exec` would have.
pub const EXEC_BOOTING: u16 = 0xFFFF;

/// The environment of the running task, from the block that its PDB names
/// at 2Ch (GetDOSEnvironment's), which a Win32 program that it starts gets,
/// as on Windows 98 SE (cases q2 and q5 of
/// fixtures/probe-dos-starts-windows). The Win16 process's where there is no
/// task or block.
fn caller_environment(cpu: &Cpu) -> Vec<String> {
    let psp = super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].psp);
    let block = match psp {
        0 => 0,
        _ => super::read_16(cpu, super::lin(cpu, psp, 0x2C)),
    };
    if block == 0 {
        return super::win16_ref(cpu).map_or(Vec::new(), |p| p.environment.clone());
    }
    environment_at(cpu, block)
}

/// The strings of the environment that starts the segment of the selector
/// `block`.
fn environment_at(cpu: &Cpu, block: u16) -> Vec<String> {
    // An environment is at most 32 KB.
    let bytes = super::peek_upto(cpu, super::lin(cpu, block, 0), 0x8000);
    bytes
        .split(|&b| b == 0)
        .take_while(|entry| !entry.is_empty())
        .map(crate::dosstr::from_bytes)
        .collect()
}

/// The environment that LoadModule's or EXEC's parameter block gives a
/// Win16 program with `selector`: None for 0. A selector that isn't there
/// stands for the system's, which is our choice. On Windows 98 SE a freed
/// block still had its variables (cases ya and yd of
/// fixtures/probe-dos-starts-windows).
pub(super) fn given_environment(cpu: &Cpu, selector: u16) -> Option<Vec<String>> {
    let there = super::segment_room(cpu, (selector as u32) << 16) != 0;
    match (selector, there) {
        (0, _) => None,
        (_, true) => Some(environment_at(cpu, selector)),
        (_, false) => Some(system_environment(cpu, Vec::new())),
    }
}

/// The environment of a Win16 program that a task with `environment` starts:
/// the system's, as on Windows 98 SE (cases w2, q3, u1 and u3 of
/// fixtures/probe-dos-starts-windows).
fn system_environment(cpu: &Cpu, environment: Vec<String>) -> Vec<String> {
    crate::win32::dosvm::system_environment(&cpu.bus.win32, &environment).to_vec()
}

/// WinExec and EXEC from the running task: the program at `path`, or
/// found where LoadModule looks for it (`module::find_program`), as a new
/// task, unless it is loaded already and not MULTIPLEDATA
/// (`module::loaded_single_instance`) or a library
/// (`module::loaded_library`). What it started, or the error
/// below 32 Windows gives (2 when no file is found). The caller then
/// lets a new task run first (`after_exec`).
///
/// A program that loads its own segments (`module::boot`) has its
/// loader run first, in the calling task and on its stack, before the
/// new task is made, as Windows 98 runs BootApp inside LoadModule
/// (fixtures/probe-win16-self-loading). `exec` then gives
/// `EXEC_BOOTING`, and once the loader is done the caller, `caller`,
/// goes on at `resume` with the answer (`then_exec_booted`).
///
/// `own` is the environment that LoadModule's or EXEC's block names, which
/// only a Win16 program gets, as on Windows 98 SE (cases u2 and u4 of
/// fixtures/probe-dos-starts-windows). One that loads its own segments
/// doesn't get it here, which no probe has tried.
#[allow(clippy::too_many_arguments)]
pub fn exec(
    cpu: &mut Cpu,
    path: &str,
    arguments: &str,
    show: u16,
    resume: Context,
    caller: u32,
    own: Option<Vec<String>>,
) -> Result<Started, u16> {
    let parent = super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].handle);
    let environment = caller_environment(cpu);
    // A library that is loaded already is found by its name alone, even
    // for the path of another file: nothing starts then, whatever that file
    // is. Only WinExec and EXEC of a file that DOS runs by its extension start
    // it, LoadModule doesn't (fixtures/probe-win16-gdi-bitmap).
    let dos_file = caller != EXEC_BY_KERNEL && crate::win32::dosvm::is_by_extension(path);
    let library = if dos_file { None } else { module::loaded_library(cpu, path) };
    if let Some(instance) = library {
        cpu.bus.log_string(&format!(
            "[W16] {} is a loaded library's name: its instance {:04X}, no new task",
            path, instance
        ));
        return Ok(Started {
            instance,
            thread: None,
            process: None,
        });
    }
    let found = with_environment(cpu, environment.clone(), |cpu| {
        module::find_program(cpu, path)
    });
    let (path, file) = found.ok_or(2u16)?;
    // The module's path as Windows keeps it, whatever form the caller
    // gave: full, with backslashes (D:/METAL.EXE is D:\METAL.EXE), which
    // GetModuleFileName gives and the module's DLLs are looked for by.
    let path = cpu.bus.disk.qualify_path(&path).unwrap_or(path);
    // A DOS program starts in a DOS machine, as CreateProcessA starts
    // one (win32/dosvm.rs), but not with LoadModule, which gives 22 on
    // Windows 98 SE (cases y1, y2 and Y5 of
    // fixtures/probe-dos-starts-windows).
    let by_load_module = caller == EXEC_BY_KERNEL && !pe::is_pe(&file);
    if by_load_module && crate::win32::dosvm::is_program(&path, &file) {
        return Err(22);
    }
    if pe::is_pe(&file) || crate::win32::dosvm::is_program(&path, &file) {
        let (process, thread, pid) = exec_win32(cpu, &path, arguments, show, environment)?;
        let instance = if pe::is_pe(&file) {
            alias_win32(cpu, pid, &path)
        } else {
            33
        };
        return Ok(Started {
            instance,
            thread: None,
            process: Some((process, thread)),
        });
    }
    // A program that is loaded already and isn't MULTIPLEDATA gets no
    // second task: LoadModule gives the loaded copy's instance.
    if let Some(instance) = module::loaded_single_instance(cpu, &path) {
        cpu.bus.log_string(&format!(
            "[W16] {} is loaded and not MULTIPLEDATA: its instance {:04X}, no new task",
            path, instance
        ));
        return Ok(Started {
            instance,
            thread: None,
            process: None,
        });
    }
    let own_given = own.is_some();
    let environment = own.unwrap_or_else(|| system_environment(cpu, environment));
    let made = match ensure_process(cpu, environment.clone()) {
        Ok(made) => made,
        Err(message) => return Err(exec_error(cpu, &path, &message)),
    };
    let loaded = with_environment(cpu, environment.clone(), |cpu| load_program(cpu, &path));
    let (index, inits) = match loaded {
        Ok(loaded) => loaded,
        Err(message) => {
            if made {
                discard_process(cpu);
            }
            return Err(exec_error(cpu, &path, &message));
        }
    };
    let module = cpu.bus.win32.win16.modules[index].handle;
    if module::needs_boot(cpu, module) {
        // A program that loads its own segments gets its starter's
        // environment for one that LoadModule or EXEC was given, not that
        // one, and the system's without (cases l0, l1, i1 and l3 of
        // SELFP16.EXE in fixtures/probe-dos-starts-windows).
        let show = show as u32 | (own_given as u32) << 16;
        let mut data = vec![caller, show, parent as u32, module as u32];
        data.push(inits.len() as u32);
        data.extend(inits.iter().map(|&h| h as u32));
        data.extend(crate::dosstr::to_bytes(arguments).into_iter().map(u32::from));
        module::boot(cpu, module, resume, thunk::THEN_EXEC_BOOTED, data);
        return Err(EXEC_BOOTING);
    }
    let created = with_environment(cpu, environment, |cpu| {
        create_task(cpu, index, &inits, arguments, show, parent)
    });
    exec_started(cpu, &path, created)
}

/// What `exec` gives for the task `create_task` made, or for its error.
fn exec_started(
    cpu: &mut Cpu,
    path: &str,
    created: Result<usize, String>,
) -> Result<Started, u16> {
    match created {
        Ok(i) => {
            let task = &cpu.bus.win32.win16.tasks[i];
            let instance = task.instance;
            let tid = task.tid;
            Ok(Started {
                instance,
                thread: Some(tid),
                process: None,
            })
        }
        Err(message) => Err(exec_error(cpu, path, &message)),
    }
}

/// The error below 32 that `exec` gives for a program that can't start
/// with `message`, which is logged.
fn exec_error(cpu: &mut Cpu, path: &str, message: &str) -> u16 {
    cpu.bus
        .log_string(&format!("[W16] {} can't start: {}", path, message));
    if message.contains("memory") { 8 } else { 11 }
}

/// The loader of a program `exec` started ran in the calling task
/// (`module::boot`), and gave `value`, an error below 32 or else 32 or
/// more. The program's task is made now, with the segments the loader
/// loaded, and given the blocks of the segments the loader allocated,
/// and of those of the libraries loaded with it, which Windows 98 has
/// the new task own (fixtures/probe-win16-self-loading). The
/// caller, whose context is `ctx`, then gets what `exec` gives, as
/// WinExec, LoadModule or EXEC gives it (`data`'s first word,
/// `EXEC_BY_KERNEL` or `EXEC_BY_DOS`).
pub fn then_exec_booted(cpu: &mut Cpu, value: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let &[caller, show, parent, module, count, ..] = data else {
        return Some(ctx.gpr[EAX]);
    };
    // BootApp gave an error (`module::then_boot`): the module goes, and
    // the caller gets the error.
    if value < 32 {
        module::release(cpu, module as u16);
        let started = Err(value as u16);
        return if caller == EXEC_BY_DOS {
            super::dos::exec_done(cpu, ctx, started).then_some(ctx.gpr[EAX])
        } else {
            super::kernel::exec_result(cpu, *ctx, started)
        };
    }
    let inits_end = (5 + count as usize).min(data.len());
    let inits: Vec<u16> = data[5..inits_end].iter().map(|&h| h as u16).collect();
    let bytes: Vec<u8> = data[inits_end..].iter().map(|&b| b as u8).collect();
    let arguments = crate::dosstr::from_bytes(&bytes);
    let own_given = show >> 16 != 0;
    let (module, show, parent) = (module as u16, show as u16, parent as u16);
    let caller_task = super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].handle);
    let (path, created) = match super::module_index(cpu, module) {
        Some(index) => {
            let path = cpu.bus.win32.win16.modules[index].path.clone();
            let environment = caller_environment(cpu);
            let environment = if own_given {
                environment
            } else {
                system_environment(cpu, environment)
            };
            let created = with_environment(cpu, environment, |cpu| {
                create_task(cpu, index, &inits, &arguments, show, parent)
            });
            if let Ok(t) = created {
                let owner = cpu.bus.win32.win16.tasks[t].handle;
                give_segments(cpu, index, caller_task, owner);
                for &library in &inits {
                    if let Some(library) = super::module_index(cpu, library) {
                        give_segments(cpu, library, caller_task, owner);
                    }
                }
            }
            (path, created)
        }
        None => (String::new(), Err("Its module is gone.".to_string())),
    };
    let started = exec_started(cpu, &path, created);
    if caller == EXEC_BY_DOS {
        super::dos::exec_done(cpu, ctx, started).then_some(ctx.gpr[EAX])
    } else {
        super::kernel::exec_result(cpu, *ctx, started)
    }
}

/// The segments of the module at `index` that the task `from` owns,
/// those its loader allocated as it ran in that task, go to `to`, a task
/// or a module.
pub(super) fn give_segments(cpu: &mut Cpu, index: usize, from: u16, to: u16) {
    let handles: Vec<u16> = cpu.bus.win32.win16.modules[index]
        .segments
        .iter()
        .map(|s| s.handle)
        .filter(|&h| h != 0)
        .collect();
    for handle in handles {
        let owned = global::get(cpu, handle).is_some_and(|a| a.owner == from);
        if owned {
            module::set_owner(cpu, handle, to);
        }
    }
}

/// The running task goes on at `ctx`, which holds what `exec` gives it,
/// after starting `started`. A new task runs first: Windows 3.1's
/// LoadModule gives it a DirectedYield and returns only when it yields
/// back, so the new program's startup code and WinMain run until it
/// first waits for a message or yields. A program may count on that: it
/// sends a program it just started a message at once, and that program
/// has to have registered itself somewhere before (Memphis Math's
/// MEMPHIS starts MMAP and then shows it through MCLIB.DLL, which posts
/// the show command to the task MMAP put in MCLIB's table as it
/// started). True when the task gave up its turn, so that `ctx` goes on
/// later; false when it goes on now.
pub fn after_exec(cpu: &mut Cpu, ctx: Context, started: &Started) -> bool {
    let Some(to) = started.thread else {
        return false;
    };
    let from = crate::win32::user32::current_tid(cpu);
    if from == to || !both_tasks(&cpu.bus.win32, from, to) {
        return false;
    }
    hand_turn(&mut cpu.bus.win32, from, to);
    yield_now(cpu, ctx);
    true
}

/// `exec` of the Win32 or DOS program at `path`: as on Windows 98, a
/// process of its own, which runs beside the Win16 tasks, as the Win32
/// WinExec starts it. The handles of its process and thread and the
/// process's id once it started, or the error.
fn exec_win32(
    cpu: &mut Cpu,
    path: &str,
    arguments: &str,
    show: u16,
    environment: Vec<String>,
) -> Result<(u32, u32, u32), u16> {
    let name = if path.contains([' ', '\t']) {
        format!("\"{}\"", path)
    } else {
        path.to_string()
    };
    let line = if arguments.is_empty() {
        name
    } else {
        format!("{} {}", name, arguments)
    };
    let startup = crate::win32::kernel32::startup_showing(show);
    let started = crate::win32::kernel32::spawn(
        cpu,
        Some(path),
        Some(&line),
        Some(environment),
        false,
        0,
        startup,
    );
    match started {
        Ok([process, thread, pid, _]) => Ok((process, thread, pid)),
        Err(code) => {
            cpu.bus
                .log_string(&format!("[W16] {} can't start: error {}", path, code));
            Err(match code {
                2 | 8 => code as u16,
                _ => 11,
            })
        }
    }
}

/// The running task, in the context `ctx` (its own, at the call or the
/// fault that ends it), ends with exit code `code`. TOOLHELP's callbacks
/// are told first, in the task's context (`notify::exit`), and then it
/// ends (`end`).
pub fn exit(cpu: &mut Cpu, code: u16, ctx: &Context) {
    if !super::notify::exit(cpu, code, ctx) {
        end(cpu, code);
    }
}

/// The Win16 process ends with `code`. Unless its last task's end ended it,
/// tasks still run, as when one calls a function the system doesn't have
/// (`win32::fatal`): they end with it, and their starters learn of it as
/// from `end`. A DOS program that waits for one would never go on.
pub fn process_ending(cpu: &mut Cpu, code: u32) {
    let tasks = cpu.bus.win32.win16.tasks.iter();
    // A Win32 process's client (`client_task`) has no process object.
    let left = tasks.filter(|t| t.exit_code.is_none() && t.module != 0);
    let left: Vec<u32> = left.map(|t| t.process_object).collect();
    for id in left {
        let objects = &mut cpu.bus.win32.objects;
        if let Some(object) = objects.get_mut(id)
            && let Kind::Process { exit_code, .. } = &mut object.kind
        {
            *exit_code = Some(code);
        }
        objects.release(id);
        crate::win32::dosvm::children::process_ended(cpu, id);
    }
}

/// The running task ends with exit code `code`: its windows, blocks and
/// modules go, its starters learn of its end, and its thread ends, the
/// Win16 process with the last task's.
pub fn end(cpu: &mut Cpu, code: u16) {
    let Some(t) = super::current_task(cpu) else {
        crate::win32::exit(cpu, code as u32);
        return;
    };
    let task = cpu.bus.win32.win16.tasks[t].clone();
    cpu.bus.log_string(&format!(
        "[W16] Task {:04X} ended with exit code {:X}",
        task.handle, code
    ));
    cpu.bus.win32.win16.tasks[t].exit_code = Some(code);
    cpu.bus.win32.win16.tasks[t].frames.clear();
    crate::win32::realmode::abandon(cpu);
    if task.module != 0 {
        cpu.bus.win32.win16.exit_code = code;
    }
    if cpu.bus.win32.win16.lock == task.tid {
        cpu.bus.win32.win16.lock = 0;
    }
    // A Win32 process's client: the threads that wait for it go on.
    super::flat::task_ending(cpu, task.tid);
    crate::win32::end_win16_vga(cpu, task.tid);
    // The serial ports it left open close, the last task's too, so that
    // their lines drop.
    super::comm::task_ended(cpu, task.handle);
    super::ole2::task_ended(cpu, task.handle);
    super::misc::task_ended(cpu, task.tid);
    super::notify::task_ended(cpu, task.handle);
    crate::win32::shims::win31::gdi_heap::task_ended(cpu, task.handle);
    // The process object its starters wait on.
    let objects = &mut cpu.bus.win32.objects;
    if let Some(object) = objects.get_mut(task.process_object)
        && let Kind::Process { exit_code, .. } = &mut object.kind
    {
        *exit_code = Some(code as u32);
    }
    objects.release(task.process_object);
    crate::win32::dosvm::children::process_ended(cpu, task.process_object);
    // The byte ranges it locked (INT 21h AH=5Ch) are free again. The
    // files its PDB's handles refer to close with its task database
    // (`dos::free_pdb`), as Windows closes an ending task's files. The
    // files of other tasks stay open, those with the same handle numbers
    // too: a C runtime's exit closes all the handles its table could
    // have, the others' numbers among them.
    cpu.bus
        .disk
        .release_locks(crate::disk::TASK_OWNER | task.psp as u32);
    super::flat::end_desktop_if_alone(cpu);
    let others = cpu
        .bus
        .win32
        .win16
        .tasks
        .iter()
        .any(|k| k.exit_code.is_none());
    if !others {
        // The last task: the Win16 process ends.
        super::dos::free_pdb(cpu, task.psp);
        crate::win32::exit(cpu, code as u32);
        return;
    }
    crate::win32::user32::destroy_thread_windows(cpu, task.tid);
    crate::win32::user32::ddeml::thread_ended(cpu, task.tid);
    super::dos::free_pdb(cpu, task.psp);
    global::free_task_owned(cpu, task.handle, task.psp);
    let shared = cpu
        .bus
        .win32
        .win16
        .modules
        .iter()
        .any(|m| m.dgroup == task.instance);
    let freed = task.instance != 0 && !shared;
    let ds = if freed { global::handle_to_sel(task.instance) } else { 0 };
    super::hook::task_ended(cpu, task.tid, ds);
    if freed {
        global::free(cpu, task.instance);
        cpu.bus.win32.win16.tasks[t].instance = 0;
    }
    cpu.bus.win32.win16.ldt.free(task.psp, 1);
    global::free(cpu, task.handle);
    module::release(cpu, task.module);
    crate::win32::thread::exit_current(cpu, code as u32);
}

/// A fault in a task's code: as Windows 3.1's "Application Error", the
/// task ends, the others go on. CLI, STI and others that fault at level 3
/// with IOPL 0 are the exception (`passes_over`).
pub fn fault(cpu: &mut Cpu, vector: u8, error: Option<u32>, mut ctx: Context) {
    if (vector == 6 || vector == 13 && error == Some(0)) && passes_over(cpu, &mut ctx) {
        crate::win32::system::load_context(cpu, &ctx);
        return;
    }
    // A page that isn't there (error code bit 0 clear) of memory in the
    // page file, given its physical page now.
    if vector == 14
        && error.is_some_and(|e| e & 1 == 0)
        && crate::win32::seh::page_in(cpu, cpu.cr2, &ctx)
    {
        crate::win32::system::load_context(cpu, &ctx);
        return;
    }
    if thunk::leave_wep(cpu) {
        cpu.bus.log_string(&format!(
            "[W16] A WEP ended: exception {:02X}h at {:04X}:{:04X}",
            vector,
            ctx.seg[Seg::CS as usize],
            ctx.eip
        ));
        return;
    }
    let name = super::current_task(cpu)
        .map(|t| cpu.bus.win32.win16.tasks[t].module)
        .and_then(|m| super::module_index(cpu, m))
        .map_or(String::new(), |i| {
            cpu.bus.win32.win16.modules[i].name.clone()
        });
    let what = match vector {
        0 => "a divide by zero".to_string(),
        6 => "an invalid instruction".to_string(),
        13 => "a general protection fault".to_string(),
        14 => "a page fault".to_string(),
        v => format!("exception {:02X}h", v),
    };
    let message = format!(
        "{} ended: {} at {:04X}:{:04X}{}.",
        name,
        what,
        ctx.seg[Seg::CS as usize],
        ctx.eip,
        error.map_or(String::new(), |e| format!(" (error code {:X})", e))
    );
    cpu.bus.log_string(&format!("[W16] {}", message));
    crate::win32::system::load_context(cpu, &ctx);
    exit(cpu, 0xFF, &ctx);
}

/// Whether the instruction `ctx` faulted on is one that Windows' VMM passes
/// over (`seh::pass_over`), which then goes on after it: CLI and STI, as
/// Windows 3.1 programs expect around their changes to the vector table or
/// the BIOS data area, and those that Windows 98 passes over in 32-bit
/// programs too. The VMM keeps a virtual interrupt flag for the
/// protected-mode code of the system VM. There is none here: the hardware
/// interrupts go on to the real-mode handlers between a task's CLI and
/// STI, where Windows would hold them back. The code can be a 32-bit DLL's
/// that the task calls (thunk.rs).
fn passes_over(cpu: &mut Cpu, ctx: &mut Context) -> bool {
    use crate::win32::seh::{LONGEST, pass_over};
    let flat = ctx.seg[Seg::CS as usize] == crate::win32::system::CODE3;
    let (base, big) = match super::task_code(cpu, ctx) {
        Some((base, _, attr)) => (base, attr & crate::cpu::ATTR_DB != 0),
        None if flat => (0, true),
        None => return false,
    };
    let eip = if big { ctx.eip } else { ctx.eip & 0xFFFF };
    let at = base.wrapping_add(eip);
    let here = LONGEST.min(0x1000 - (at as usize & 0xFFF));
    let code = super::peek(cpu, at, LONGEST).or_else(|| super::peek(cpu, at, here));
    let Some(len) = code.and_then(|code| pass_over(cpu, &code, &mut ctx.gpr)) else {
        return false;
    };
    let next = eip.wrapping_add(len);
    ctx.eip = if big { next } else { next & 0xFFFF };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::seh::{DebugRegs, set_debug_registers};
    use crate::win32::user32::message::tests::win16_process;

    /// The tasks' debug registers, which `new_thread` gives a new task,
    /// once the Win16 process has Windows 3.1's VMM: the processor's
    /// while a task runs, else a task's, when a thread of the Win16
    /// process that is no task's runs with its own in the processor.
    #[test]
    fn the_tasks_debug_registers_are_the_processor_s_while_a_task_runs() {
        const TASKS: DebugRegs = [0, 0x1234_5678, 0, 0, 0, 0];
        const OTHER: DebugRegs = [0, 0xAAAA_0000, 0, 0, 0, 0];
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        assert_eq!(debug_registers(&cpu), DebugRegs::default());
        win16_process(&mut cpu, &[1, 2]);
        *cpu.bus.win32.win16.win31_vmm = true;
        // Thread 1 runs, a task: the processor has the tasks' registers.
        set_debug_registers(&mut cpu, &TASKS);
        assert_eq!(debug_registers(&cpu), TASKS);
        // Thread 1 is no task's, with registers of its own; task 2 keeps
        // the tasks' ones.
        cpu.bus.win32.win16.tasks.retain(|t| t.tid == 2);
        cpu.bus.win32.processes[0].threads[1].dr = TASKS;
        set_debug_registers(&mut cpu, &OTHER);
        assert_eq!(debug_registers(&cpu), TASKS);
    }

    /// Without Windows 3.1's VMM the tasks keep their own debug
    /// registers, as Windows 98's threads do: a task's don't go to the
    /// others, and a new task starts with clear ones.
    #[test]
    fn without_windows_3_1_s_vmm_each_task_keeps_its_debug_registers() {
        const TASK1: DebugRegs = [0, 0x1234_5678, 0, 0, 0, 0];
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2]);
        set_debug_registers(&mut cpu, &TASK1);
        assert!(!share_debug_registers(&mut cpu.bus.win32, 1, &TASK1));
        assert_eq!(cpu.bus.win32.processes[0].threads[1].dr, DebugRegs::default());
        assert_eq!(debug_registers(&cpu), DebugRegs::default());
        // With it, they do.
        *cpu.bus.win32.win16.win31_vmm = true;
        assert!(share_debug_registers(&mut cpu.bus.win32, 1, &TASK1));
        assert_eq!(cpu.bus.win32.processes[0].threads[1].dr, TASK1);
        assert_eq!(debug_registers(&cpu), TASK1);
    }

    /// When the tasks start sharing their debug registers and a Win32
    /// program runs (it started the task that brought VMM), they all get
    /// those of the task that ran last, not those of the task listed
    /// first; when a task runs, the processor's.
    #[test]
    fn sharing_starts_with_the_registers_of_the_task_that_ran_last() {
        const ARMED: DebugRegs = [0, 0x1234_5678, 0, 0, 0, 0x0000_0404];
        const RUNNING: DebugRegs = [0, 0xAAAA_0000, 0, 0, 0, 0];
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2, 3]);
        // Thread 1 runs and is no task's; task 2 is listed first, with
        // clear registers; task 3 ran last, armed.
        cpu.bus.win32.win16.tasks.retain(|t| t.tid != 1);
        cpu.bus.win32.processes[0].threads[2].dr = ARMED;
        task_entered(&mut cpu, 3);
        set_debug_registers(&mut cpu, &RUNNING);
        *cpu.bus.win32.win16.win31_vmm = true;
        start_sharing_debug_registers(&mut cpu);
        assert_eq!(cpu.bus.win32.processes[0].threads[1].dr, ARMED);
        assert_eq!(cpu.bus.win32.processes[0].threads[2].dr, ARMED);
        assert_eq!(cpu.bus.win32.processes[0].threads[0].dr, DebugRegs::default());
        // Thread 1 is a task now, running: the processor's.
        let first = crate::win16::Task16 {
            tid: 1,
            ..Default::default()
        };
        cpu.bus.win32.win16.tasks.insert(0, first);
        start_sharing_debug_registers(&mut cpu);
        assert_eq!(cpu.bus.win32.processes[0].threads[1].dr, RUNNING);
        assert_eq!(cpu.bus.win32.processes[0].threads[2].dr, RUNNING);
    }

    /// In a Win16 process that doesn't keep VMM's place (one restored
    /// from a state saved before it did), a task that has VMM from the
    /// setting `windows_shims` alone starts without it, as on main; one a
    /// game fix gives it to doesn't start.
    #[test]
    fn only_a_game_fix_s_vmm_stops_a_task_that_can_t_get_it() {
        use crate::win32::shims::{Shim, Shims, win31::WIN31};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1]);
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = lines.clone();
        cpu.bus.log_hook = Some(Box::new(move |l: &str| sink.lock().unwrap().push(l.into())));
        assert_eq!(bring_win31_vmm(&mut cpu, WIN31, Shims::NONE, "GAME"), Ok(false));
        assert!(!*cpu.bus.win32.win16.win31_vmm);
        let log = lines.lock().unwrap().join("\n");
        assert!(log.contains("GAME starts without Windows 3.1's VMM"), "{log}");
        let fixed = Shims::of(&[Shim::Win31Version, Shim::Win31Vmm]);
        let stopped = bring_win31_vmm(&mut cpu, WIN31, fixed, "ESD");
        assert!(stopped.is_err_and(|m| m.contains("Quit every Windows program")));
        // Without the shim nothing is tried.
        assert_eq!(bring_win31_vmm(&mut cpu, Shims::NONE, Shims::NONE, "SOL"), Ok(false));
    }

    /// The thread `tid` runs, as `entered` hears of it.
    fn task_entered(cpu: &mut Cpu, tid: u32) {
        entered(&mut cpu.bus.win32, tid);
        cpu.bus.win32.win16.lock = 0;
    }

    /// Sharing that starts before any task ran (a Win32 program started
    /// the task with the shim) takes the first live task's registers.
    #[test]
    fn sharing_before_any_task_ran_takes_the_first_live_task_s_registers() {
        const FIRST: DebugRegs = [0, 0x1234_5678, 0, 0, 0, 0x0000_0404];
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2, 3]);
        // Thread 1 runs and is no task's; tasks 2 and 3 never ran.
        cpu.bus.win32.win16.tasks.retain(|t| t.tid != 1);
        cpu.bus.win32.processes[0].threads[1].dr = FIRST;
        *cpu.bus.win32.win16.win31_vmm = true;
        start_sharing_debug_registers(&mut cpu);
        assert_eq!(cpu.bus.win32.processes[0].threads[2].dr, FIRST);
    }

    /// When no task runs any more (a client's task ended last, and the
    /// Win16 process goes on), a new task starts with the registers of
    /// the task that ran last, as Windows 3.1 keeps one set.
    #[test]
    fn with_every_task_ended_a_new_task_gets_the_last_one_s_registers() {
        const LAST: DebugRegs = [0, 0x1234_5678, 0, 0, 0, 0x0000_0404];
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2, 3]);
        *cpu.bus.win32.win16.win31_vmm = true;
        // Thread 1 runs and is no task's; tasks 2 and 3 ended, 3 last.
        cpu.bus.win32.win16.tasks.retain(|t| t.tid != 1);
        for t in &mut cpu.bus.win32.win16.tasks {
            t.exit_code = Some(0);
        }
        for t in &mut cpu.bus.win32.processes[0].threads[1..] {
            t.exit_code = Some(0);
        }
        cpu.bus.win32.processes[0].threads[2].dr = LAST;
        task_entered(&mut cpu, 3);
        assert_eq!(debug_registers(&cpu), LAST);
    }

    /// Ended tasks don't get the shared registers: their threads are
    /// done, and a long session has many.
    #[test]
    fn ended_tasks_are_left_out_of_the_shared_registers() {
        const TASK1: DebugRegs = [0, 0x1234_5678, 0, 0, 0, 0];
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2, 3]);
        *cpu.bus.win32.win16.win31_vmm = true;
        cpu.bus.win32.win16.tasks[1].exit_code = Some(0);
        cpu.bus.win32.processes[0].threads[2].exit_code = Some(0);
        assert!(share_debug_registers(&mut cpu.bus.win32, 1, &TASK1));
        assert_eq!(cpu.bus.win32.processes[0].threads[1].dr, DebugRegs::default());
        assert_eq!(cpu.bus.win32.processes[0].threads[2].dr, DebugRegs::default());
        assert_eq!(cpu.bus.win32.processes[0].threads[0].dr, TASK1);
    }
}
