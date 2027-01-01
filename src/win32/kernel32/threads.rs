//! Threads and the process: making and ending threads, their state, and
//! the handles of objects.

use super::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error,
};
use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::instructions::fpu::control;
use crate::win32::ddraw::system_lock;
use crate::win32::loader::{TLS_ARRAY, TLS_SLOTS};
use crate::win32::memory::{GRANULARITY, PAGE, PRIVATE, SHARED, SYSTEM, USER, WRITABLE};
use crate::win32::object::{self, CURRENT_PROCESS, Kind};
use crate::win32::seh::{self, CONTEXT_BASE_SIZE};
use crate::win32::thread::{self, Thread};
use crate::win32::{Context, Process, process, with_process};

const STILL_ACTIVE: u32 = 0x103;
const CREATE_SUSPENDED: u32 = 4;
const DUPLICATE_CLOSE_SOURCE: u32 = 1;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;

/// The most of a thread's stack committed when it starts; the rest is
/// committed as it grows.
const STACK_COMMIT: u32 = 0x1_0000;

/// The TIB's fields.
const TIB_EXCEPTION_LIST: u32 = 0x00;
const TIB_STACK_TOP: u32 = 0x04;
const TIB_STACK_LIMIT: u32 = 0x08;
const TIB_SELF: u32 = 0x18;
const TIB_TLS_ARRAY: u32 = 0x2C;

/// The thread a handle names (its process's place and its own), or None
/// with the last error set. A thread that ended with its process is
/// gone.
pub(super) fn thread_of(cpu: &mut Cpu, handle: u32) -> Option<(usize, usize)> {
    let found = match object::kind_of(cpu, handle) {
        Some(Kind::Thread { id, .. }) => thread::find(&cpu.bus.win32, id),
        _ => None,
    };
    if found.is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
    }
    found
}

/// The thread `(p, t)`.
fn thread_at(cpu: &mut Cpu, (p, t): (usize, usize)) -> &mut Thread {
    &mut cpu.bus.win32.processes[p].threads[t]
}

/// Whether `(p, t)` is the running thread.
fn is_running(cpu: &Cpu, (p, t): (usize, usize)) -> bool {
    let win32 = &cpu.bus.win32;
    win32.running == p && win32.processes[p].current == Some(t)
}

/// The exit code of the thread or process a handle names: None if it
/// names neither.
fn exit_code_of(cpu: &mut Cpu, handle: u32, process: bool) -> Option<Option<u32>> {
    match object::kind_of(cpu, handle)? {
        Kind::Thread { exit_code, .. } if !process => Some(exit_code),
        Kind::Process { exit_code, .. } if process => Some(exit_code),
        _ => None,
    }
}

/// The place of the process a handle names, if it runs.
pub(super) fn process_of(cpu: &mut Cpu, handle: u32) -> Option<usize> {
    let Some(Kind::Process { id, .. }) = object::kind_of(cpu, handle) else {
        return None;
    };
    cpu.bus.win32.processes.iter().position(|p| p.id == id)
}

/// CreateThread(attributes, stack, start, parameter, flags, id): a thread
/// with a stack of its own, its TIB and TLS, which starts at `start` with
/// the parameter, suspended with CREATE_SUSPENDED.
pub(super) fn create_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let win98se = crate::win32::version::current(cpu) == crate::config::WindowsVersion::Win98Se;
    make_thread(cpu, args, win98se)
}

pub(super) fn make_thread(cpu: &mut Cpu, args: &[u32], win98se: bool) -> Option<u32> {
    let &[_, stack_size, start, param, flags, id_at] = args else {
        unreachable!()
    };
    // The new thread takes the place of one that ended, and its TIB's
    // selector, giving back what the ended one had. The first thread's
    // place stays, as the process's TIB is its.
    let ended = process(cpu)
        .threads
        .iter()
        .skip(1)
        .position(|t| t.exit_code.is_some())
        .map(|i| i + 1);
    let index = ended.unwrap_or(process(cpu).threads.len());
    if index >= thread::MAX_THREADS {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    }
    let selector = thread::selector_of(index);
    let reserve = stack_size
        .max(process(cpu).stack_reserve)
        .clamp(GRANULARITY, 0x100_0000);
    let made = with_process(cpu, |p, bus| {
        if let Some(t) = ended {
            release(bus, p, t);
        }
        let memory = &mut p.memory;
        let ((stack, top), limit) = thread::reserve_stack(memory, bus, reserve, STACK_COMMIT)?;
        let tib = memory.reserve(None, GRANULARITY, SHARED, SYSTEM)?;
        memory.commit(bus, tib, PAGE, USER | WRITABLE)?;
        for (field, value) in [
            (TIB_EXCEPTION_LIST, 0xFFFF_FFFF),
            (TIB_STACK_TOP, top),
            (TIB_STACK_LIMIT, limit),
            (TIB_SELF, tib),
            (TIB_TLS_ARRAY, tib + TLS_ARRAY),
            (
                crate::win32::loader::TIB_PROCESS,
                crate::win32::loader::process_block(p.command_line),
            ),
        ] {
            memory.write_32(bus, tib + field, value)?;
        }
        // Its copy of the program's static TLS, in slot 0.
        if !p.tls_template.is_empty() {
            let len = (p.tls_template.len() as u32).next_multiple_of(PAGE);
            let block = memory.reserve(None, len, PRIVATE, SHARED)?;
            memory.commit(bus, block, len, USER | WRITABLE)?;
            memory.write(bus, block, &p.tls_template)?;
            memory.write_32(bus, tib + TLS_ARRAY, block)?;
        }
        // And of its DLLs'.
        crate::win32::loader::tls_blocks(bus, p, tib)?;
        // On 98 SE the startup routine takes these from its own frame.
        // The procedure's argument slot isn't filled until startup.
        let esp = if win98se {
            p.memory.write_32(bus, top - thread::START_DEPTH, start)?;
            p.memory.write_32(bus, top - thread::PARAM_DEPTH, param)?;
            top - thread::SUSPENDED_FRAME
        } else {
            p.memory.write_32(bus, top - 8, super::thread_return_address())?;
            p.memory.write_32(bus, top - 4, param)?;
            top - 8
        };
        Some((stack, top, tib, esp))
    });
    if ended.is_some() {
        cpu.tlb.flush();
    }
    let Some((stack, top, tib, esp)) = made else {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    };
    let system = process(cpu).system;
    crate::win32::system::set_tib(cpu, system, selector, tib);
    let id = cpu.bus.win32.new_id();
    let objects = object::objects(cpu);
    let object = objects.add(
        Kind::Thread {
            id,
            exit_code: None,
        },
        None,
    );
    objects.hold(object);
    let handle = object::new_handle(cpu, object);
    let thread = Thread {
        id,
        object,
        tib,
        selector,
        stack: (stack, top),
        ctx: thread::initial_context(index, start, param, esp),
        worker_frame: crate::savestate::Since(win98se),
        suspended: (flags & CREATE_SUSPENDED != 0) as u32,
        ..Thread::default()
    };
    let threads = &mut process(cpu).threads;
    match threads.get_mut(index) {
        Some(place) => *place = thread,
        None => threads.push(thread),
    }
    // A thread that ran alone has a turn to end now.
    thread::arm_turn(cpu);
    if id_at != 0 {
        cpu.bus.guest_write_32(id_at, id);
    }
    Some(handle)
}

/// Give back what the ended thread `t` of `p` had: its stack, its TIB
/// and its copies of the static TLS. Its place keeps no addresses, so
/// nothing is given back twice.
fn release(bus: &mut Bus, p: &mut Process, t: usize) {
    let thread = &mut p.threads[t];
    let (stack, tib) = (thread.stack.0, thread.tib);
    thread.stack = (0, 0);
    thread.tib = 0;
    if tib != 0 {
        let mut slots: Vec<u32> = p.dll_tls.iter().map(|&(slot, _)| slot).collect();
        if !p.tls_template.is_empty() {
            slots.push(0);
        }
        for slot in slots {
            if let Some(block) = p.memory.read_32(bus, tib + TLS_ARRAY + 4 * slot)
                && block != 0
            {
                p.memory.release_region(bus, block);
                // The program can write any address in its TLS array. If
                // this one was a heap block's region (`Heap::adopt`), the
                // block goes with it, as in VirtualFree.
                p.heap.disown(block);
            }
        }
        p.memory.release_region(bus, tib);
    }
    if stack != 0 {
        p.memory.release_region(bus, stack);
    }
}

/// ExitThread(code), and where a thread's function returns to: the DLLs
/// learn that the thread ends, then it does.
pub(super) fn exit_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::module::exit_thread(cpu, args[0]);
    None
}

pub(super) fn thread_return(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let code = cpu.eax();
    super::module::exit_thread(cpu, code);
    None
}

pub(super) fn get_current_thread(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(object::CURRENT_THREAD)
}

pub(super) fn get_current_thread_id(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(process(cpu).current_thread().map_or(0, |t| t.id))
}

pub(super) fn get_current_process(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(CURRENT_PROCESS)
}

/// The process's id: as on Windows 95, a large number.
pub(super) fn get_current_process_id(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(process(cpu).id)
}

/// GetExitCodeThread(handle, code): STILL_ACTIVE while it runs.
pub(super) fn get_exit_code_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_exit_code(cpu, args, false)
}

/// GetExitCodeProcess(handle, code): STILL_ACTIVE while it runs.
pub(super) fn get_exit_code_process(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_exit_code(cpu, args, true)
}

/// The exit code of the thread or process, or STILL_ACTIVE, written to
/// `args[1]`. An idle proof follows the call: it reads only its arguments
/// and changes nothing else, and it finds the same until a call ends the
/// thread or process, or a DOS program's end does. The proof can't follow
/// such a call, and another thread or a DOS program gets to run only
/// after a switch or an event, where the proof ends too
/// (`sync::found_none`). An exit code never changes once it is there.
///
/// A loop that finds STILL_ACTIVE waits, as one whose PeekMessage finds
/// nothing does, and arms an idle proof in the same way
/// (`idle::message_peeked`): Magic: The Gathering waits for the player in
/// a loop of GetExitCodeThread and PeekMessageA.
fn get_exit_code(cpu: &mut Cpu, args: &[u32], process: bool) -> Option<u32> {
    let Some(code) = exit_code_of(cpu, args[0], process) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let object = object::resolve(cpu, args[0]);
    let ends = object.and_then(|id| crate::win32::dosvm::ending(&cpu.bus.win32, id));
    let code = code.or(ends.filter(|_| process));
    cpu.bus
        .guest_write_32(args[1], code.unwrap_or(STILL_ACTIVE));
    if cpu.bus.guest_faulted() {
        return None;
    }
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    cpu.bus.observe.peeked = code.is_none();
    Some(TRUE)
}

/// TerminateThread(handle, code): it ends where it is.
pub(super) fn terminate_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((p, t)) = thread_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    if is_running(cpu, (p, t)) {
        thread::exit_current(cpu, args[1]);
        return None;
    }
    let others = cpu.bus.win32.processes[p]
        .threads
        .iter()
        .enumerate()
        .any(|(i, thread)| i != t && thread.exit_code.is_none());
    if !others {
        if !crate::win32::terminate(cpu, p, args[1]) {
            return None;
        }
        return Some(TRUE);
    }
    thread::end_alone(cpu, p, t, args[1]);
    thread::wake(cpu);
    Some(TRUE)
}

/// TerminateProcess(handle, code): the process ends. A DOS program a
/// Windows program started stops too, whether it waits to start or runs
/// (`dosvm::terminate_running`).
pub(super) fn terminate_process(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let Some(Kind::Process { id, exit_code: None }) = object::kind_of(cpu, args[0])
    {
        if crate::win32::dosvm::terminate_waiting(cpu, id, args[1]) {
            return Some(TRUE);
        }
        if let Some(goes_on) = crate::win32::dosvm::terminate_running(cpu, id, args[1]) {
            // The caller may be the console program the DOS program waited
            // for, which ended with it.
            return goes_on.then_some(TRUE);
        }
    }
    let Some(p) = process_of(cpu, args[0]) else {
        // A process that ended, a Win32 program or a DOS program, gives
        // TRUE, with its exit code and the last error as they were, on
        // Windows 98 SE (fixtures/probe-dos-child-suspended, `dosend.c`,
        // cases AA to AH).
        match exit_code_of(cpu, args[0], true) {
            Some(Some(_)) => return Some(TRUE),
            Some(None) => set_error(cpu, ERROR_ACCESS_DENIED),
            None => set_error(cpu, ERROR_INVALID_HANDLE),
        }
        return Some(FALSE);
    };
    if !crate::win32::terminate(cpu, p, args[1]) {
        return None;
    }
    Some(TRUE)
}

/// SuspendThread(handle): its count before. A thread that suspends
/// itself stops here; one that ended gives -1 with ERROR_ACCESS_DENIED.
pub(super) fn suspend_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let Some(count) = dos_thread(cpu, args[0], 1) {
        return Some(count);
    }
    let Some(at) = thread_of(cpu, args[0]) else {
        return Some(0xFFFF_FFFF);
    };
    let thread = thread_at(cpu, at);
    if thread.exit_code.is_some() {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(0xFFFF_FFFF);
    }
    let before = thread.suspended;
    thread.suspended += 1;
    let tid = thread.id;
    system_lock::turn_ended(&mut cpu.bus.win32, tid);
    if is_running(cpu, at) {
        cpu.set_eax(before);
        thread::reschedule(cpu);
        return None;
    }
    Some(before)
}

/// ResumeThread(handle): its count before. Of a thread that ended,
/// -1, as on Windows 9x. When it makes a thread ready, the ready thread of
/// the highest priority runs at once if that is higher than the caller's,
/// and the call returns when the caller goes on
/// (`thread::give_way_to_higher`): Enemy Nations resumes its sound
/// streamer's worker, of the highest priority, and counts on it to have
/// suspended itself again before it resumes it for the next block
/// (#2783).
pub(super) fn resume_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let Some(count) = dos_thread(cpu, args[0], -1) {
        return Some(count);
    }
    let Some(at) = thread_of(cpu, args[0]) else {
        return Some(0xFFFF_FFFF);
    };
    if thread_at(cpu, at).exit_code.is_some() {
        set_error(cpu, ERROR_ACCESS_DENIED);
        return Some(0xFFFF_FFFF);
    }
    let thread = thread_at(cpu, at);
    let before = thread.suspended;
    thread.suspended = before.saturating_sub(1);
    if before == 1 {
        super::sync::resumed(cpu, at);
        cpu.set_eax(before);
        if thread::give_way_to_higher(cpu) {
            return None;
        }
    }
    Some(before)
}

/// SuspendThread (`by` 1) or ResumeThread (-1) of the thread of a DOS
/// program a Windows program started (`dosvm::suspend`).
fn dos_thread(cpu: &mut Cpu, handle: u32, by: i32) -> Option<u32> {
    let Some(Kind::Thread { id, exit_code: None }) = object::kind_of(cpu, handle) else {
        return None;
    };
    crate::win32::dosvm::suspend(&mut cpu.bus.win32, id, by)
}

pub(super) fn get_thread_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = thread_of(cpu, args[0]) else {
        return Some(0x7FFF_FFFF);
    };
    Some(thread_at(cpu, at).priority as u32)
}

/// SetThreadPriority(handle, priority): kept. A thread of a higher
/// priority preempts at a timer event (`thread::preempt`) and when
/// ResumeThread makes it ready, and Sleep(0) gives way only to the same
/// priority or a higher one (`thread::yield_turn`); at the end of a turn,
/// threads take turns whatever their priority.
pub(super) fn set_thread_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = thread_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let priority = args[1] as i32;
    if !(-2..=2).contains(&priority) && priority != -15 && priority != 15 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    thread_at(cpu, at).priority = priority;
    Some(TRUE)
}

/// SetThreadExecutionState's flags.
const ES_SYSTEM_REQUIRED: u32 = 1;
const ES_DISPLAY_REQUIRED: u32 = 2;
const ES_CONTINUOUS: u32 = 0x8000_0000;

/// SetThreadExecutionState(flags): the running thread's flags before the
/// call, which ES_CONTINUOUS keeps. Windows 98 SE keeps them for each
/// thread, ES_SYSTEM_REQUIRED and ES_DISPLAY_REQUIRED alone, and returns
/// them with ES_CONTINUOUS, which a new thread's are; without
/// ES_CONTINUOUS a call changes nothing. No flags are refused, and the
/// last error stays (fixtures/probe-kernel32-win98). Nothing here sleeps
/// or turns the screen off, so the flags change nothing else.
pub(super) fn set_thread_execution_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = args[0];
    let thread = process(cpu).current_thread_mut()?;
    let old = ES_CONTINUOUS | *thread.execution_state;
    if flags & ES_CONTINUOUS != 0 {
        *thread.execution_state = flags & (ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
    }
    Some(old)
}

/// Where Windows 98 SE's QueueUserAPC reads, at 54h, when the handle
/// isn't a thread's: from the null pointer it has for the thread.
const QUEUE_FAULT_ADDRESS: u32 = 0x54;

/// QueueUserAPC(function, thread, argument): `function(argument)` runs on
/// the thread at its next alertable wait (`thread::queue_apc`), which
/// returns WAIT_IO_COMPLETION; one that waits alertably now stops waiting
/// for it. Windows 98 SE returns a pointer of its own, which isn't 0, and
/// leaves the last error. For a thread that ended it returns 0, and still
/// leaves the last error. A handle that isn't a thread's (NULL, one that
/// isn't open, an event's) faults reading at 54h inside KERNEL32
/// (fixtures/probe-kernel32-win98): the program gets an access violation.
pub(super) fn queue_user_apc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[function, handle, argument] = args else {
        unreachable!()
    };
    let id = match object::kind_of(cpu, handle) {
        Some(Kind::Thread {
            id,
            exit_code: None,
        }) => id,
        Some(Kind::Thread { .. }) => return Some(FALSE),
        _ => {
            let params = [0, QUEUE_FAULT_ADDRESS];
            return seh::raise_from_call(cpu, 3, seh::ACCESS_VIOLATION, 0, &params);
        }
    };
    let Some(at) = thread::find(&cpu.bus.win32, id) else {
        return Some(FALSE);
    };
    let now = cpu.bus.clock.now_micros();
    thread::queue_apc(&mut cpu.bus.win32, at, function, argument, now);
    thread::schedule_waits(&mut cpu.bus);
    Some(TRUE)
}

/// GetThreadContext(handle, context): the thread's registers, as it was
/// when it last stopped, or for the running thread, as it calls; a Win16
/// task's debug registers are those the tasks share now, if they do
/// (`win16::task::share_debug_registers`). Only the parts the context's
/// flags name are written: programs built with Windows 98's headers keep
/// their CONTEXT in 0CCh bytes, with their own data after it.
pub(super) fn get_thread_context(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(which) = thread_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    let at = args[1];
    let flags = cpu.bus.guest_read_32(at);
    if !cpu.bus.guest_probe(at, CONTEXT_BASE_SIZE as usize, true) {
        return None;
    }
    let (ctx, fpu, dr) = if is_running(cpu, which) {
        (Context::of(cpu), control::save_image(cpu), seh::debug_registers(cpu))
    } else {
        let thread = thread_at(cpu, which);
        let (ctx, fpu) = (thread.ctx, thread.fpu_image());
        (ctx, fpu, stopped_debug_registers(cpu, which))
    };
    seh::write_context_parts(cpu, at, &ctx, &fpu, &dr, flags);
    Some(TRUE)
}

/// The debug registers of the thread `which`, which doesn't run: its
/// own, or for a Win16 task that shares them those all tasks share
/// (`win16::task::debug_registers`), which the running task may have
/// changed since this one stopped.
fn stopped_debug_registers(cpu: &mut Cpu, which: (usize, usize)) -> seh::DebugRegs {
    let thread = thread_at(cpu, which);
    let (tid, dr) = (thread.id, thread.dr);
    if crate::win16::task::shares_debug_registers(&cpu.bus.win32, tid) {
        crate::win16::task::debug_registers(cpu)
    } else {
        dr
    }
}

/// SetThreadContext(handle, context): the parts of the thread's registers
/// the context's flags name. Not for the running thread.
pub(super) fn set_thread_context(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(which) = thread_of(cpu, args[0]) else {
        return Some(FALSE);
    };
    if is_running(cpu, which) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let sets_dr = cpu.bus.guest_read_32(args[1]) & seh::CONTEXT_DEBUG_REGISTERS != 0;
    let mut dr = stopped_debug_registers(cpu, which);
    let thread = thread_at(cpu, which);
    let mut ctx = thread.ctx;
    let mut fpu = thread.fpu_image();
    let had_fpu = !thread.fpu.is_empty();
    seh::read_context(cpu, args[1], &mut ctx, &mut fpu, &mut dr);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let tid = thread_at(cpu, which).id;
    system_lock::moved(&mut cpu.bus.win32, tid);
    let thread = thread_at(cpu, which);
    thread.ctx = ctx;
    if had_fpu || fpu != thread::INITIAL_FPU {
        thread.fpu = fpu.to_vec();
    }
    // A context without the debug registers leaves them as they are:
    // the thread's own, and the shared ones, which may be the processor's
    // now and would lose the bits SetThreadContext can't set.
    if !sets_dr {
        return Some(TRUE);
    }
    thread.dr = seh::settable(&dr);
    // Shared ones are every task's, the running one's included.
    let (tid, dr) = (thread.id, thread.dr);
    let win32 = &mut cpu.bus.win32;
    let shared = crate::win16::task::share_debug_registers(win32, tid, &dr);
    let running = win32
        .processes
        .get(win32.running)
        .and_then(|p| p.current_thread());
    if shared && running.is_some_and(|r| crate::win16::is_task(win32, r.id)) {
        seh::set_debug_registers(cpu, &dr);
    }
    Some(TRUE)
}

/// CloseHandle(handle).
pub(super) fn close_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    if handle == CURRENT_PROCESS || handle == object::CURRENT_THREAD {
        return Some(TRUE);
    }
    if let Some(closed) = super::device::close(cpu, handle) {
        return closed;
    }
    if object::close(cpu, handle) {
        Some(TRUE)
    } else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        Some(FALSE)
    }
}

/// DuplicateHandle(from process, handle, to process, new, access, inherit,
/// options): another handle of the object, in the process `to` names.
/// The pseudo-handles of the process and thread give real ones.
pub(super) fn duplicate_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[from, handle, to, new_at, _, inherit, options] = args else {
        unreachable!()
    };
    let (Some(source), Some(target)) = (process_of(cpu, from), process_of(cpu, to)) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let win32 = &cpu.bus.win32;
    let id = if source == win32.running {
        object::resolve(cpu, handle)
    } else {
        win32.processes[source].handles.of(handle)
    };
    let Some(id) = id else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let win32 = &mut cpu.bus.win32;
    win32.objects.hold(id);
    let new = win32.processes[target].handles.add(id);
    let pipe = super::pipe::is_pipe(&win32.objects, id);
    if inherit == 0 && pipe {
        win32.processes[target].handles.exclude_from_inheritance(new);
    }
    if options & DUPLICATE_CLOSE_SOURCE != 0
        && let Some(id) = win32.processes[source].handles.remove(handle)
    {
        win32.objects.release(id);
        if pipe {
            set_error(cpu, 0);
        }
    }
    if new_at != 0 {
        cpu.bus.guest_write_32(new_at, new);
    }
    Some(TRUE)
}

/// The TLS slot `index` of every thread set to 0, as TlsAlloc and TlsFree
/// leave it.
pub(super) fn clear_tls_slot(cpu: &mut Cpu, index: u32) {
    if index >= TLS_SLOTS {
        return;
    }
    let tibs: Vec<u32> = process(cpu)
        .threads
        .iter()
        .filter(|t| t.exit_code.is_none())
        .map(|t| t.tib)
        .collect();
    for tib in tibs {
        cpu.bus.guest_write_32(tib + TLS_ARRAY + 4 * index, 0);
    }
}
