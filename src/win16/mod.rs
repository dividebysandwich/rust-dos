//! Win16: Windows 3.1 programs (NE files) on the built-in Windows, as
//! Windows 95 runs them. Their tasks are threads of one Win32 process,
//! the Win16 process (KRNL386.EXE, as Windows 95 has it), which they
//! share: its address space, its LDT, where their segments' selectors
//! are, and the global heap. A task's 16-bit code runs at level 3 in
//! that LDT's segments; the system's 16-bit modules (KERNEL, USER, GDI
//! and the others) are NE images the emulator builds, each export a stub
//! that traps into Rust (builtin.rs), as the built-in DLLs' do. Most of
//! them go on to the 32-bit function that does the work, on the task's
//! thread: its 16-bit context is kept while the 32-bit code runs on a
//! stack of its own (thunk.rs), and window procedures and the other
//! callbacks of 16-bit code are called the other way.
//!
//! Tasks take turns as Windows 3.1's do: one runs until it waits for a
//! message or yields (the Win16 lock, `State::lock`), while the Win32
//! processes' threads go on around them.

pub(crate) mod builtin;
pub(crate) mod clipboard;
mod ddeml;
pub(crate) mod comm;
mod dispdib;
pub mod dos;
pub(crate) mod dpmi;
pub(crate) mod flat;
mod freed;
mod gdi;
pub(crate) mod global;
mod handles;
pub(crate) mod hook;
mod kernel;
pub(crate) mod ldt;
mod local;
mod lz;
mod icm;
mod mcidrv;
mod message;
mod misc;
pub(crate) use misc::bitmap_freed;
mod notify;
pub(crate) mod module;
mod ole2;
pub(crate) use ole2::clipboard::owner::replaced as ole_clipboard_replaced;
pub(crate) use ole2::lock_bytes;
mod ole2disp;
mod olesvr;
pub(crate) mod resource;
mod setupx;
pub(crate) mod shapes;
mod storage;
pub mod task;
mod thhook;
pub(crate) mod thunk;
mod typelib;
mod typelib_invoke;
pub(crate) mod universal;
mod user;
mod vdd;
mod vfw;

pub use builtin::{function_name, trap_name};

use crate::bus::Bus;
use crate::cpu::{ATTR_DB, Cpu, Seg};
use crate::dpmi::Context;
use crate::win32::Process;
use crate::win32::heap::Heap;
use crate::win32::memory::Memory;
use std::collections::BTreeMap;

pub use global::Arena;
pub use ldt::Ldt;
pub use misc::{
    Mmsystem, call_queued16, cancel_timer_calls16, header_data, header16, interrupt_calls16,
    queue_call16,
};

/// The Win16 tasks' state: the system's.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The Win16 process's id, 0 while there is none.
    pub pid: u32,
    /// The thread id of the task that holds the Win16 lock, or 0: while
    /// it can run, no other task does.
    pub lock: u32,
    /// The thread id of the task the last message between two tasks went
    /// to (a sent message, or a reply), or 0. When the lock is free and
    /// that task can run, it runs before the other tasks (`hand_turn` in
    /// task.rs). It is cleared when it runs.
    pub directed: u32,
    /// The LDT's entries given out, and the global heap's blocks by
    /// their first selector's index.
    pub ldt: Ldt,
    pub arena: BTreeMap<u16, Arena>,
    /// Where the global heap's memory comes from.
    pub heap: Heap,
    /// The modules loaded, the system's first.
    pub modules: Vec<Module16>,
    pub tasks: Vec<Task16>,
    /// The selectors of the first megabyte's places that KERNEL exports
    /// (__0000H and the others), by segment.
    pub real_selectors: Vec<(u16, u16)>,
    /// The procedure thunks (thunk.rs): the 32-bit slots that call 16-bit
    /// procedures, and the 16-bit slots that call 32-bit ones.
    pub thunks32: Vec<Thunk>,
    pub thunks16: Vec<Thunk>,
    /// Where the 32-bit slots are, and the 16-bit slots' selector and
    /// address.
    pub thunk32_base: u32,
    pub thunk16_sel: u16,
    pub thunk16_base: u32,
    /// MakeProcInstance's thunks: their segment's selector and address,
    /// and each one's function and data segment.
    pub inst_sel: u16,
    pub inst_base: u32,
    pub inst_thunks: Vec<(u32, u16)>,
    /// The local heaps (local.rs).
    pub local_heaps: Vec<local::LocalHeap>,
    /// The atom table's names and how many uses each has (kernel.rs).
    pub atoms: Vec<(String, u16)>,
    /// The transfer buffer's segment, in conventional memory (dos.rs).
    pub tb: u16,
    /// The DIB sections, WinG's bitmaps among them, whose bits 16-bit code
    /// has a pointer to (misc.rs): each one's handle and that 16:16
    /// pointer.
    pub wing_bitmaps: Vec<(u32, u32)>,
    /// MMSYSTEM's wave headers and callback calls (misc.rs).
    pub mmsystem: Mmsystem,
    /// The callbacks and open codecs of MSVIDEO.
    pub icm: crate::savestate::Since<{ icm::SAVED }, icm::Manager>,
    /// The blocks of linear memory DPMI function 0501h gave, by their
    /// addresses (their handles).
    pub dpmi_blocks: Vec<u32>,
    /// The real-mode callbacks DPMI function 0303h gave, by their slot
    /// (win16/dpmi.rs): each one's procedure and call structure, as
    /// 16:16 pointers.
    pub callbacks: Vec<Option<(u32, u32)>>,
    /// The imports that no module has (`builtin::missing_address`), by
    /// the place of the stub that stands for each.
    pub missing: Vec<String>,
    /// The menu names (16:16 pointers) classes were registered with, by
    /// the class's name in capitals or "#atom", for GetClassInfo.
    pub class_menus: Vec<(String, u32)>,
    /// The multimedia files' buffers (misc.rs): each file's handle, its
    /// buffer's 16:16 and flat addresses, and the handle of the global
    /// block it is, or 0 if it is the program's.
    pub mmio_buffers: Vec<[u32; 4]>,
    /// The compressed files LZEXPAND's LZInit opened (lz.rs).
    pub lz_files: Vec<crate::win32::kernel32::lz::LzFile>,
    /// The Win32 processes that call 16-bit code through flat thunks,
    /// the aliases of memory between them and this process, and the
    /// 16-bit to 32-bit thunks joined (flat.rs).
    pub clients: Vec<flat::Client>,
    pub aliases: Vec<flat::Alias>,
    pub links: Vec<flat::Link>,
    /// The calls of 32-bit targets 16-bit code made through those thunks
    /// that are under way (flat.rs).
    pub backs: crate::savestate::Since<{ flat::SL_SAVED }, Vec<flat::Back>>,
    /// The serial ports open (comm.rs).
    pub comm: Vec<comm::Port>,
    /// What the 16-bit OLE modules keep (ole2.rs).
    pub ole: crate::savestate::Since<{ ole2::OLE16 }, ole2::Ole16>,
    /// The loaders of self-loading modules that run, and the imports
    /// that wait for them (module.rs).
    pub loaders: crate::savestate::Since<{ module::LOADERS_SAVED }, module::Loaders>,
    /// The 16-bit OLESVR's servers and documents, whose objects are 16:16
    /// pointers (olesvr.rs).
    pub olesvr: crate::savestate::Since<
        { olesvr::OLESVR16_SAVED },
        crate::win32::olesvr32::Servers,
    >,
    /// The Universal Thunks and their selectors (universal.rs).
    pub universal: crate::savestate::Since<{ universal::UT_SAVED }, universal::Universal>,
    /// SETUPX's open INF files, LDIDs and copy queue (setupx.rs).
    pub setupx: crate::savestate::Since<{ setupx::SETUPX_SAVED }, setupx::Setupx>,
    /// TOOLHELP's notification callbacks (notify.rs).
    pub notifications: crate::savestate::Since<{ notify::NOTIFY_SAVED }, Vec<notify::Notification>>,
    /// The exit code of the last task that ended other than a client's,
    /// which the Win16 process ends with when a client outlived it.
    pub exit_code: u16,
    /// The Win32 programs that tasks started with WinExec, LoadModule or
    /// DOS's EXEC and that still run, with their modules' 16-bit handles
    /// (`task::alias_win32`).
    pub exec32: crate::savestate::Since<{ task::EXEC32_SAVED }, Vec<task::Exec32>>,
    /// Whether the process has Windows 3.1's VMM, which a task with the
    /// shim `Win31Vmm` gave it (`task::win31_vmm`).
    pub win31_vmm: crate::savestate::Since<{ task::TASK_SHIMS_SAVED }, bool>,
    /// The thread id of the task that ran last, or 0 before any ran: whose
    /// debug registers every task gets when Windows 3.1's VMM comes and no
    /// task runs, the first live task's with 0 (`task::win31_vmm`).
    pub last_task: crate::savestate::Since<{ task::TASK_SHIMS_SAVED }, u32>,
    /// The control word a program gave WIN87EM last, which the module has
    /// one of for all tasks (`misc::fp_math`), or None since it was loaded.
    pub em_control: crate::savestate::Since<{ misc::EM_CONTROL_SAVED }, Option<u16>>,
    /// Which command tables the MCI drivers have loaded, from number 1
    /// (`misc::mci_load_command_resource`).
    pub mci_tables: crate::savestate::Since<{ misc::MCI_TABLES_SAVED }, Vec<bool>>,
    /// The global blocks of the icons and cursors that programs locked
    /// (shapes.rs).
    pub shapes: crate::savestate::Since<{ shapes::SHAPES_SAVED }, Vec<shapes::Shape>>,
    /// The linear address of THHOOK's selector table, once KERNEL has
    /// made it, or 0 (thhook.rs). A state doesn't keep it: it is found
    /// again after a load.
    pub thhook_table: u32,
}

/// A loaded NE module: a program or a DLL, or one of the system's.
#[derive(Clone, Debug, Default)]
pub struct Module16 {
    /// Its module name ("KERNEL", "SKIFREE"), in capitals.
    pub name: String,
    /// Its file's DOS path.
    pub path: String,
    /// Its handle: the selector of its module database, the copy of its
    /// header and tables in memory.
    pub handle: u16,
    /// Its file (for the resources, which are read from it), empty for
    /// the system's modules, which are rebuilt.
    pub file: Vec<u8>,
    /// Its segments: each one's handle, selector and size.
    pub segments: Vec<Segment16>,
    /// Its automatic data segment's handle (a DLL's instance), or 0.
    pub dgroup: u16,
    /// How many tasks and modules hold it.
    pub refs: u16,
    /// For a system module, its place in `builtin::MODULES`.
    pub builtin: Option<u16>,
    /// The base of the image of its resources the 32-bit functions read
    /// (resource.rs), or 0 before one is made.
    pub resources32: u32,
    /// That image's bytes, which its pages are filled from as they are
    /// needed; None until it is made, and after a saved state is loaded.
    pub image32: Option<std::sync::Arc<[u8]>>,
    /// The module handles of the modules it imports from, which it holds.
    pub deps: Vec<u16>,
    /// The header's flags, and the version of Windows it expects.
    pub flags: u16,
    pub expected_version: u16,
    /// The resources LoadResource loaded: (resource handle, block), and
    /// (resource handle, 0) for a PRELOAD resource once it has been read.
    pub loaded: Vec<(u16, u16)>,
    /// Whether it loads its own segments and its loader hasn't started
    /// yet (module.rs).
    pub unbooted: bool,
    /// For a system module whose code segment is from an older table, of
    /// a state that was loaded (`builtin::mend_order`): the offset of each
    /// function's stub in it, by the function's place in the table now,
    /// None for one it lacks. A load works it out again.
    pub older: Option<Vec<Option<u16>>>,
}

#[derive(Clone, Debug, Default)]
pub struct Segment16 {
    pub handle: u16,
    pub selector: u16,
    pub size: u32,
    pub flags: u16,
}

/// A task: a program's instance, which a thread of the Win16 process
/// runs.
#[derive(Clone, Debug, Default)]
pub struct Task16 {
    /// Its thread's id.
    pub tid: u32,
    /// Its handle: its task database's selector.
    pub handle: u16,
    /// Its module, its instance (the automatic data segment's handle)
    /// and its PDB (PSP) selector.
    pub module: u16,
    pub instance: u16,
    pub psp: u16,
    /// Its 16-bit stack's top, as it started (SS:SP).
    pub stack16: (u16, u16),
    /// The top of the 32-bit stack its calls of 32-bit code run on.
    pub stack32: u32,
    /// The switches between its 16-bit and 32-bit code it is in, the
    /// innermost last (thunk.rs).
    pub frames: Vec<Frame>,
    /// Its command line's arguments, and how its window is to be shown.
    pub arguments: String,
    pub show: u16,
    /// The task that started it, or 0.
    pub parent: u16,
    /// The process object its starters wait on, which is signaled when it
    /// ends, and its id, which they get.
    pub process_object: u32,
    pub process_id: u32,
    /// Its exit code, once it ended.
    pub exit_code: Option<u16>,
    /// Its DTA, as a segment:offset pointer, for INT 21h's searches.
    pub dta: u32,
    /// What SetErrorMode last set.
    pub error_mode: u16,
    /// Whether it gave up its turn (Yield): the other tasks go first.
    pub yielding: bool,
    /// Its protected-mode interrupt vectors, as INT 21h AH=25h and INT 31h
    /// set them: (vector, selector:offset).
    pub vectors: Vec<(u8, u32)>,
    /// The libraries it came with whose entry points InitTask is yet to
    /// call, by module handle.
    pub inits: Vec<u16>,
    /// Its current drive and directories while another program's are
    /// DOS's (win32/directories.rs): None while they are DOS's, and
    /// always for a task that runs a Win32 process's 16-bit calls, which
    /// works in that process's.
    pub directories: crate::savestate::Since<
        { crate::win32::directories::DIRECTORIES_SAVED },
        Option<crate::win32::directories::Directories>,
    >,
    /// The compatibility shims it runs with (win32/shims): the Win16
    /// process's, which the `windows_shims` setting gave it, and those of
    /// the game fixes for its program's file. Empty for a task that runs
    /// a Win32 process's 16-bit calls.
    pub shims:
        crate::savestate::Since<{ task::TASK_SHIMS_SAVED }, crate::win32::shims::Shims>,
}

/// A switch between a task's 16-bit and 32-bit code (thunk.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    /// 16-bit code called 32-bit code: its context, which goes on when
    /// that returns, and what is done with what it returns (`post`, a
    /// function of `thunk::POSTS`, with its data).
    To32 {
        ctx: Context,
        post: u16,
        data: Vec<u32>,
    },
    /// 32-bit code called 16-bit code: its context, which goes on when
    /// that returns, and what is done with what it returns.
    To16 {
        ctx: Context,
        then: u16,
        data: Vec<u32>,
    },
}

impl Default for Frame {
    fn default() -> Frame {
        Frame::To32 {
            ctx: Context::default(),
            post: 0,
            data: Vec::new(),
        }
    }
}

/// A procedure thunk: the procedure it calls (a 16:16 pointer or a 32-bit
/// address), what kind of procedure that is (`thunk::KIND_` values),
/// and for a window procedure's the task's instance.
#[derive(Clone, Debug, Default)]
pub struct Thunk {
    pub target: u32,
    pub kind: u8,
    pub extra: u32,
}

/// The Win16 process, if there is one.
pub fn win16_ref(cpu: &Cpu) -> Option<&Process> {
    let pid = cpu.bus.win32.win16.pid;
    if pid == 0 {
        return None;
    }
    cpu.bus.win32.processes.iter().find(|p| p.id == pid)
}

/// The Win16 process: there is one.
pub fn win16(cpu: &mut Cpu) -> &mut Process {
    let pid = cpu.bus.win32.win16.pid;
    cpu.bus
        .win32
        .processes
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("the Win16 process")
}

/// Run `f` with the process `pid` and the bus, for work on its memory.
/// None if there is no such process.
pub fn with_win16<T>(
    cpu: &mut Cpu,
    pid: u32,
    f: impl FnOnce(&mut Process, &mut Bus) -> T,
) -> Option<T> {
    let index = cpu.bus.win32.processes.iter().position(|p| p.id == pid)?;
    let mut process = std::mem::take(&mut cpu.bus.win32.processes[index]);
    let result = f(&mut process, &mut cpu.bus);
    cpu.bus.win32.processes[index] = process;
    Some(result)
}

/// Run `f` with the global heap's allocator and the Win16 process's
/// memory.
pub fn with_win16_heap<T: Default>(
    cpu: &mut Cpu,
    f: impl FnOnce(&mut Heap, &mut Memory, &mut Bus) -> T,
) -> T {
    let pid = cpu.bus.win32.win16.pid;
    let mut heap = std::mem::take(&mut cpu.bus.win32.win16.heap);
    let result = with_win16(cpu, pid, |p, bus| {
        let mut memory = std::mem::take(&mut p.memory);
        let result = f(&mut heap, &mut memory, bus);
        p.memory = memory;
        result
    });
    cpu.bus.win32.win16.heap = heap;
    result.unwrap_or_default()
}

/// Whether the running process is the Win16 process.
pub fn in_win16(cpu: &Cpu) -> bool {
    let win16 = &cpu.bus.win32.win16;
    win16.pid != 0
        && cpu
            .bus
            .win32
            .processes
            .get(cpu.bus.win32.running)
            .is_some_and(|p| p.id == win16.pid)
}

/// The running thread's id, if one runs.
fn current_tid(cpu: &Cpu) -> Option<u32> {
    crate::win32::running(cpu)?.current_thread().map(|t| t.id)
}

/// Whether the running thread is a task with the shim `shim`
/// (`Task16::shims`, win32/shims).
pub fn has_task_shim(cpu: &Cpu, shim: crate::win32::shims::Shim) -> bool {
    current_task(cpu).is_some_and(|i| cpu.bus.win32.win16.tasks[i].shims.has(shim))
}

/// Whether the thread `tid` is a Win16 task that hasn't ended and has
/// the shim `shim`, as a timer's owner is checked where another thread
/// runs.
pub fn thread_has_task_shim(
    win32: &crate::win32::Win32,
    tid: u32,
    shim: crate::win32::shims::Shim,
) -> bool {
    win32
        .win16
        .tasks
        .iter()
        .any(|t| t.tid == tid && t.exit_code.is_none() && t.shims.has(shim))
}

/// The time stamp `ms`, in milliseconds since Windows started
/// (`idle::windows_millis`), as the running task finds it: Windows 3.1's
/// milliseconds at that time of the machine's clock
/// (`idle::win31_millis`) for a task with the shim `Win31Ticks`, so that
/// a message's time and GetMessageTime never run ahead of the
/// GetTickCount it reads (win32/shims/win31.rs), and `ms` for others. A
/// time before Windows started, such as the 0 GetMessageTime gives before
/// the first message, is the start of Windows 3.1's count, where going
/// back past 0 would make it some four billion milliseconds.
pub fn task_time(cpu: &Cpu, ms: u32) -> u32 {
    if has_task_shim(cpu, crate::win32::shims::Shim::Win31Ticks) {
        let machine = ms.saturating_sub(crate::idle::uptime_ms(cpu) as u32);
        crate::idle::win31_millis(machine as u64 * 1000) as u32
    } else {
        ms
    }
}

/// A time `ms` that the running task gives back, in a MSG16, in
/// milliseconds since Windows started (`idle::windows_millis`): for a
/// task with the shim `Win31Ticks`, whose times are Windows 3.1's
/// milliseconds, the first millisecond of their tick
/// (`idle::win31_millis_start`), so that `task_time` gives the task the
/// same time again, and `ms` for others.
pub fn task_time32(cpu: &Cpu, ms: u32) -> u32 {
    if has_task_shim(cpu, crate::win32::shims::Shim::Win31Ticks) {
        let machine = crate::idle::win31_millis_start(ms as u64);
        (machine + crate::idle::uptime_ms(cpu)) as u32
    } else {
        ms
    }
}

/// The milliseconds since Windows started (`idle::windows_millis`), as
/// the running task's GetTickCount gives them, without the idle
/// detection's record of a read (`idle::tick_count`): Windows 3.1's for a
/// task with the shim `Win31Ticks`. A Win16 timer's callback gets this
/// time, as Windows 3.1's DispatchMessage passes it GetTickCount's
/// (Microsoft KB Q81592).
pub fn task_now(cpu: &Cpu) -> u32 {
    let micros = cpu.bus.clock.now_micros();
    if has_task_shim(cpu, crate::win32::shims::Shim::Win31Ticks) {
        crate::idle::win31_millis(micros) as u32
    } else {
        crate::idle::windows_millis(crate::idle::uptime_ms(cpu), micros)
    }
}

/// The task the running thread is, if it is one.
pub fn current_task(cpu: &Cpu) -> Option<usize> {
    if !in_win16(cpu) {
        return None;
    }
    let tid = current_tid(cpu)?;
    cpu.bus.win32.win16.tasks.iter().position(|t| t.tid == tid)
}

/// The task whose handle is `handle`, if it hasn't ended. The tasks that
/// ended stay in the list with the handle of their task database, which
/// was freed at their end and which a task started later may get.
pub fn live_task(win16: &State, handle: u16) -> Option<usize> {
    win16
        .tasks
        .iter()
        .position(|t| handle != 0 && t.handle == handle && t.exit_code.is_none())
}

/// The running task's switches between 16-bit and 32-bit code: the
/// contexts that go on when the code called returns, which the registers
/// don't show (`Cpu::idle_key`). Empty outside a Win16 task.
pub fn frames_of_running(cpu: &Cpu) -> Vec<Frame> {
    current_task(cpu).map_or_else(Vec::new, |i| cpu.bus.win32.win16.tasks[i].frames.clone())
}

/// The running task: there is one.
pub fn task(cpu: &mut Cpu) -> &mut Task16 {
    let i = current_task(cpu).expect("a Win16 task");
    &mut cpu.bus.win32.win16.tasks[i]
}

/// Whether the thread `tid` is a Win16 task's.
pub fn is_task(win32: &crate::win32::Win32, tid: u32) -> bool {
    win32.win16.pid != 0 && win32.win16.tasks.iter().any(|t| t.tid == tid)
}

pub use ddeml::free_dde_copy;
pub use kernel::{atom_name, atom_of};
pub use message::send_message_slot;
pub use user::{dialog_hook32, menu_loaded};

/// The bytes of the global block `handle`, as a 16-bit program passes
/// one in a DDE message: None if it isn't a block that is there.
pub fn global_bytes(cpu: &Cpu, handle: u16) -> Option<Vec<u8>> {
    let size = global::size(cpu, handle);
    let at = linear(cpu, (global::handle_to_sel(handle) as u32) << 16);
    if size == 0 || at == 0 {
        return None;
    }
    Some(peek_upto(cpu, at, size as usize))
}

/// A global block of the running task holding `bytes`, as a 16-bit
/// program allocates one to pass in a DDE message (GMEM_MOVEABLE and
/// GMEM_DDESHARE): its handle, or 0.
pub fn global_block_of(cpu: &mut Cpu, bytes: &[u8]) -> u16 {
    let owner = current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].handle);
    let flags = global::GMEM_MOVEABLE | global::GMEM_DDESHARE;
    let handle = global::alloc(cpu, flags, bytes.len() as u32, owner, false);
    if handle == 0 {
        return 0;
    }
    let at = linear(cpu, (global::handle_to_sel(handle) as u32) << 16);
    if at == 0 || !poke(cpu, at, bytes) {
        global::free(cpu, handle);
        return 0;
    }
    handle
}

/// Whether the context `ctx` the IDT's gate was entered from is a Win16
/// task's: its faults end the task (task.rs).
pub fn is_task_context(cpu: &Cpu, _ctx: &Context) -> bool {
    current_task(cpu).is_some()
}

/// Whether the processor is in 16-bit code of the Win16 process: a trap
/// there is a system module's stub (builtin.rs).
pub fn in_16bit_code(cpu: &Cpu) -> bool {
    in_win16(cpu) && is_16bit(cpu, &Context::of(cpu))
}

/// Run the system module's function `id`, whose stub 16-bit code called.
/// Their ids fit in 16 bits.
pub fn call(cpu: &mut Cpu, id: u32) {
    match u16::try_from(id) {
        Ok(id) => builtin::call(cpu, id),
        Err(_) => {
            let what = format!("a call of the unknown 16-bit function {:06X}h", id);
            crate::win32::fatal(cpu, &what, None);
        }
    }
}

/// Whether `ctx` is in 16-bit code of the Win16 process.
fn is_16bit(cpu: &Cpu, ctx: &Context) -> bool {
    task_code(cpu, ctx).is_some_and(|(_, _, attr)| attr & ATTR_DB == 0)
}

/// The base, limit and attributes of the code segment of `ctx` if it is
/// the Win16 process's own, a selector of its LDT: 16-bit, or 32-bit if
/// its program set the D bit (module.rs).
fn task_code(cpu: &Cpu, ctx: &Context) -> Option<(u32, u32, u16)> {
    let cs = ctx.seg[Seg::CS as usize];
    if cs & 4 == 0 || cs == crate::win32::system::CODE3 {
        return None;
    }
    selector_base(cpu, cs)
}

/// Whether the IDT's gate for `vector` was entered by an INT n of a
/// Win16 task's code: the instruction before where it goes on is `CD
/// vector`. The code may be 32-bit, a segment of the task whose selector
/// it set the D bit of itself (module.rs); Windows serves its INT n the
/// same way, with the 16-bit registers of its 16-bit DPMI client.
pub fn is_soft_int(cpu: &mut Cpu, vector: u8, ctx: &Context) -> bool {
    if current_task(cpu).is_none() {
        return false;
    }
    let Some((base, _, attr)) = task_code(cpu, ctx) else {
        return false;
    };
    let eip = ctx.eip.wrapping_sub(2);
    let offset = if attr & ATTR_DB != 0 { eip } else { eip & 0xFFFF };
    peek(cpu, base.wrapping_add(offset), 2).is_some_and(|b| b == [0xCD, vector])
}

/// The base, limit and attributes (as `SegCache::attr` has them) of the
/// selector `sel` of the Win16 process's LDT, if it is present.
pub fn selector_base(cpu: &Cpu, sel: u16) -> Option<(u32, u32, u16)> {
    if sel & 4 == 0 {
        return None;
    }
    let system = win16_ref(cpu)?.system;
    let desc = ldt::read(cpu, system, sel);
    let desc = crate::cpu::Descriptor(desc);
    (desc.attr() & 0x80 != 0).then(|| (desc.base(), desc.limit(), desc.attr()))
}

/// The linear address of the 16:16 pointer `segptr`: 0 for a null one,
/// and for one whose selector isn't there.
pub fn linear(cpu: &Cpu, segptr: u32) -> u32 {
    if segptr == 0 {
        return 0;
    }
    match selector_base(cpu, (segptr >> 16) as u16) {
        Some((base, _, _)) => base.wrapping_add(segptr & 0xFFFF),
        None => 0,
    }
}

/// How many bytes there are from the 16:16 pointer `segptr` to the end
/// of its segment: 0 when the selector isn't there. A segment of 4 GB
/// (a limit of FFFFFFFFh) has as many as a u32 can count.
pub fn segment_room(cpu: &Cpu, segptr: u32) -> u32 {
    selector_base(cpu, (segptr >> 16) as u16).map_or(0, |(_, limit, _)| {
        (limit as u64 + 1)
            .saturating_sub((segptr & 0xFFFF) as u64)
            .min(u32::MAX as u64) as u32
    })
}

/// The linear address of `sel:off`.
pub fn lin(cpu: &Cpu, sel: u16, off: u16) -> u32 {
    linear(cpu, (sel as u32) << 16 | off as u32)
}

/// `len` bytes at the linear address `at` of the Win16 process, read
/// without a fault: None where a page isn't there.
pub fn peek(cpu: &Cpu, at: u32, len: usize) -> Option<Vec<u8>> {
    let process = win16_ref(cpu)?;
    crate::win32::loader::peek(&cpu.bus, &process.memory, at, len)
}

/// Up to `len` bytes at the linear address `at`: as many as there are
/// before a page that isn't there.
pub fn peek_upto(cpu: &Cpu, at: u32, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut from = at as u64;
    // Not past the top of memory, where `from` would wrap to 0.
    let end = (at as u64 + len as u64).min(1 << 32);
    while from < end {
        let next = ((from | 0xFFF) + 1).min(end);
        match peek(cpu, from as u32, (next - from) as usize) {
            Some(bytes) => out.extend(bytes),
            None => break,
        }
        from = next;
    }
    out
}

/// Write `data` at the linear address `at` of the Win16 process. False
/// where a page isn't there.
pub fn poke(cpu: &mut Cpu, at: u32, data: &[u8]) -> bool {
    let pid = cpu.bus.win32.win16.pid;
    with_win16(cpu, pid, |p, bus| p.memory.write(bus, at, data))
        .flatten()
        .is_some()
}

pub fn read_16(cpu: &Cpu, at: u32) -> u16 {
    peek(cpu, at, 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

pub fn read_32(cpu: &Cpu, at: u32) -> u32 {
    peek(cpu, at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn write_16(cpu: &mut Cpu, at: u32, value: u16) {
    poke(cpu, at, &value.to_le_bytes());
}

pub fn write_32(cpu: &mut Cpu, at: u32, value: u32) {
    poke(cpu, at, &value.to_le_bytes());
}

/// The NUL-terminated string at the linear address `at`, at most `max`
/// bytes of it.
pub fn string_bytes(cpu: &Cpu, at: u32, max: usize) -> Vec<u8> {
    let Some(process) = win16_ref(cpu) else {
        return Vec::new();
    };
    if at == 0 {
        return Vec::new();
    }
    crate::win32::loader::peek_string(&cpu.bus, &process.memory, at, max).unwrap_or_default()
}

/// The string at the linear address `at` as Rust text, a char a byte.
pub fn string(cpu: &Cpu, at: u32) -> String {
    crate::dosstr::from_bytes(&string_bytes(cpu, at, 0x1_0000))
}

/// The path of the file of the module at `index`.
pub fn module_path(cpu: &Cpu, index: usize) -> &str {
    &cpu.bus.win32.win16.modules[index].path
}

const MSDOS_MODULE_SENTINEL: u16 = 1;

/// The module whose handle is `handle`, or whose instance or one of
/// whose segments' selectors or handles it is, as KERNEL's functions take
/// any of them for a module.
pub fn module_index(cpu: &Cpu, handle: u16) -> Option<usize> {
    let win16 = &cpu.bus.win32.win16;
    // The MSDOS sentinel is not a selector. Ignoring its low bit
    // would match modules whose DGROUP or segment handle is absent.
    if handle == 0 || handle == MSDOS_MODULE_SENTINEL {
        return None;
    }
    let sel = handle | 1;
    win16
        .modules
        .iter()
        .position(|m| m.handle | 1 == sel)
        .or_else(|| {
            win16.modules.iter().position(|m| {
                m.dgroup | 1 == sel
                    || m.segments
                        .iter()
                        .any(|s| s.selector == sel || s.handle | 1 == sel)
            })
        })
        .or_else(|| {
            // A task's instance.
            let task = win16.tasks.iter().find(|t| t.instance | 1 == sel)?;
            win16.modules.iter().position(|m| m.handle == task.module)
        })
}

/// Whether a window of the process `pid` made with the instance
/// `instance`, as USER32 keeps it (`handles::instance32`), belongs to a
/// Windows 3.x program: a module of the Win16 process whose header
/// expects a version of Windows before 4.0. The system's modules don't
/// count, though their rebuilt headers say 3.10: Windows 95's own
/// expect 4.0.
pub fn expects_win3(cpu: &Cpu, pid: u32, instance: u32) -> bool {
    let win16 = &cpu.bus.win32.win16;
    pid != 0
        && pid == win16.pid
        && expected_version(cpu, instance).is_some_and(|version| version < 0x0400)
}

/// The version of Windows that the header of the Win16 module with the
/// instance `instance` expects, such as 030Ah for 3.10. None for no such
/// module, and for the system's.
pub fn expected_version(cpu: &Cpu, instance: u32) -> Option<u16> {
    let win16 = &cpu.bus.win32.win16;
    let index = if instance < 0x1_0000 {
        module_index(cpu, instance as u16)
    } else {
        win16.modules.iter().position(|m| m.resources32 == instance)
    };
    let m = &win16.modules[index?];
    m.builtin.is_none().then_some(m.expected_version)
}

/// Whether the Win16 task whose thread is `tid` runs a Windows 3.x
/// program: its module's header expects a version of Windows before
/// 4.0, the version KERNEL's GetExeVersion gives the task. None when
/// no task has that thread. The system's modules don't count, as in
/// `expects_win3`.
pub fn task_expects_win3(cpu: &Cpu, tid: u32) -> Option<bool> {
    let m = task_module(cpu, tid)?;
    Some(m.builtin.is_none() && m.expected_version < 0x0400)
}

/// Whether that task's program expects a version of Windows before 3.10.
pub fn task_expects_win30(cpu: &Cpu, tid: u32) -> bool {
    task_module(cpu, tid).is_some_and(|m| m.builtin.is_none() && m.expected_version < 0x030A)
}

/// The version of Windows that the header of that task's program expects,
/// as `expected_version` gives it.
pub fn task_version(cpu: &Cpu, tid: u32) -> Option<u16> {
    let m = task_module(cpu, tid)?;
    m.builtin.is_none().then_some(m.expected_version)
}

fn task_module(cpu: &Cpu, tid: u32) -> Option<&Module16> {
    let win16 = &cpu.bus.win32.win16;
    let task = win16.tasks.iter().find(|t| t.tid == tid)?;
    win16.modules.iter().find(|m| m.handle == task.module)
}

crate::state_fields!(State {
    pid,
    lock,
    directed,
    ldt,
    arena,
    heap,
    modules,
    tasks,
    real_selectors,
    thunks32,
    thunks16,
    thunk32_base,
    thunk16_sel,
    thunk16_base,
    inst_sel,
    inst_base,
    inst_thunks,
    local_heaps,
    atoms,
    tb,
    wing_bitmaps,
    mmsystem,
    dpmi_blocks,
    callbacks,
    missing,
    class_menus,
    mmio_buffers,
    lz_files,
    clients,
    aliases,
    links,
    exit_code,
    comm,
    ole,
    loaders,
    olesvr,
    universal,
    setupx,
    notifications,
    backs,
    exec32,
    win31_vmm,
    last_task,
    icm,
    em_control,
    mci_tables,
    shapes
} skip {
    thhook_table
});
crate::state_fields!(Module16 {
    name,
    path,
    handle,
    file,
    segments,
    dgroup,
    refs,
    builtin,
    resources32,
    deps,
    flags,
    expected_version,
    loaded,
    unbooted
} skip {
    image32,
    older
});
crate::state_fields!(Segment16 {
    handle,
    selector,
    size,
    flags
});
crate::state_fields!(Task16 {
    tid,
    handle,
    module,
    instance,
    psp,
    stack16,
    stack32,
    frames,
    arguments,
    show,
    parent,
    process_object,
    process_id,
    exit_code,
    dta,
    error_mode,
    yielding,
    vectors,
    inits,
    directories,
    shims
});
crate::win32::state_variants!(Frame {
    To32 { ctx, post, data },
    To16 { ctx, then, data },
});
crate::state_fields!(Thunk {
    target,
    kind,
    extra
});
