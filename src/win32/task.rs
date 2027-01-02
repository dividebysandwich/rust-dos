//! Functions of USER32 and GDI32 that call into the program as they go:
//! CreateWindowExA sends a window procedure a message after another,
//! DispatchMessageA calls one, hooks and enumeration functions call the
//! program's callbacks. As with every call into the program (call.rs), no
//! Rust frame lives across such a call. A task is a function written as
//! steps instead: each step does its part and says what comes next, a
//! call into the program and the step that goes on when it returns, or
//! the value the function returns. The task's state, its variables, is
//! the call's data while the program runs.
//!
//! A task that needs structures in the program's memory to pass to it
//! (CREATESTRUCT, WINDOWPOS) gets scratch space on the thread's stack,
//! below the function's arguments, which it gives back when it is done.
//! A message a task sends goes through SendMessageA itself, called as the
//! program would call it, so a task that sends messages to a window whose
//! procedure is another task needs nothing more.

use super::call::{self, Call};
use super::thread::Thread;
use crate::cpu::Cpu;

/// What comes after a step.
pub enum Next {
    /// The function returns this value.
    Done(u32),
    /// Call the program's function at `target` with `args` (the first
    /// pushed last, as C does); `step` goes on with what it returns.
    Call {
        target: u32,
        args: Vec<u32>,
        step: u16,
    },
    /// Free the DLL at `module`, as FreeLibrary does, without another
    /// thread running between this and the reference going. `step` goes
    /// on when FreeLibrary would return: once the DLLs that go have
    /// learned so, or at once while another FreeLibrary's chain runs
    /// or the process ends.
    Free { module: u32, step: u16 },
    /// Load the DLL `name` with `flags`, as LoadLibraryExA does; `step`
    /// goes on with its base, or 0. With no entry point to run, `step`
    /// goes on at once, without another thread running in between.
    Load { name: String, flags: u32, step: u16 },
    /// The function has done what it does to the processor itself: it
    /// ended the thread, or made it wait to run again.
    Stop,
}

impl Next {
    pub fn call(target: u32, args: &[u32], step: u16) -> Next {
        Next::Call {
            target,
            args: args.to_vec(),
            step,
        }
    }
}

/// A task's state: which function it is (its place in `TASKS`), the step
/// it is at, its scratch space, if it has any, and its variables; and
/// where the function returns to, which the call keeps.
#[derive(Clone, Debug, Default)]
pub struct Task {
    pub kind: u16,
    pub step: u16,
    pub scratch: u32,
    pub vars: Vec<u32>,
    pub resume: (u32, u32),
}

impl Task {
    /// The variable at `i`, or 0 where there is none yet.
    pub fn var(&self, i: usize) -> u32 {
        self.vars.get(i).copied().unwrap_or(0)
    }

    pub fn set(&mut self, i: usize, value: u32) {
        if self.vars.len() <= i {
            self.vars.resize(i + 1, 0);
        }
        self.vars[i] = value;
    }

    fn encode(&self) -> Vec<u32> {
        let mut data = vec![self.kind as u32 | (self.step as u32) << 16, self.scratch];
        data.extend_from_slice(&self.vars);
        data
    }

    fn decode(data: &[u32], resume: (u32, u32)) -> Task {
        let head = data.first().copied().unwrap_or(0);
        Task {
            kind: head as u16,
            step: (head >> 16) as u16,
            scratch: data.get(1).copied().unwrap_or(0),
            vars: data.get(2..).map(<[u32]>::to_vec).unwrap_or_default(),
            resume,
        }
    }

    /// Make the function run again from its start when the thread goes
    /// on: its stub's trap, `TRAP_LEN` bytes before the return
    /// instruction it returns to, with the stack it was called with. For
    /// a function that makes the thread wait.
    pub fn retry(&self, cpu: &mut Cpu) {
        cpu.set_eip(self.resume.0.wrapping_sub(crate::win32::TRAP_LEN));
        cpu.set_esp(self.resume.1);
    }
}

/// A step: the task, at the step it is at, and the value the program's
/// function it called last returned (0 for the first step).
pub type Step = fn(&mut Cpu, &mut Task, u32) -> Next;

/// The tasks' functions. Append only: saved states name them by their
/// place.
pub static TASKS: &[Step] = &[
    super::user32::message::send_step,
    super::user32::message::dispatch_step,
    super::user32::message::get_step,
    super::user32::window::create_step,
    super::user32::window::destroy_step,
    super::user32::window::show_step,
    super::user32::window::set_pos_step,
    super::user32::defwnd::step,
    super::user32::hook::call_step,
    super::user32::window::enum_step,
    super::user32::paint::step,
    super::user32::dialog::step,
    super::user32::message::broadcast_step,
    super::user32::controls::step,
    super::gdi32::callback_step,
    super::user32::window::misc_step,
    super::user32::window::defer_step,
    super::user32::text::step,
    super::user32::resource::step,
    super::user32::input::step,
    super::user32::menu::step,
    super::winmm::callback::step,
    super::dinput::step,
    super::winmm::mmio::step,
    super::ddraw::enumerate::step,
    super::dsound::enum_step,
    super::ddraw::d3d::direct3d::step,
    super::ddraw::activate_step,
    super::user32::monitor::step,
    super::comctl32::step,
    super::ole32::step,
    super::user32::ddeml::step,
    super::shell32::browse::step,
    super::user32::message::idle_step,
    super::kernel32::win_exec_step,
    super::user32::winhelp::step,
    super::user32::progman::step,
    super::dplayx::enum_step,
    super::user32::session::step,
    super::oleaut32::step,
    super::winmm::mci::video::call_step,
    super::dplayx::call_step,
    super::dshow::filter::step,
    super::user32::notepad::step,
    super::user32::dlgdir::step,
    super::user32::ddeml::xact_step,
    super::oleaut32::invoke_step,
    super::user32::message::receive_step,
    super::msacm32::drivers::step,
    super::oleaut32::objects_step,
    super::riched32::stream_step,
    super::dmusic::stream_step,
    super::advpack::step,
    super::shell32::desk::step,
    super::shdocvw::step,
    super::setupapi::step,
    super::setupapi::cabinet_step,
    super::mfc42::step,
    super::d3drm::viewport::destroy,
    super::d3drm::visual::destroy,
    super::ctl3d32::step,
    super::winmm::mci::string::execute_step,
    super::d3drm::builder::textures,
    super::vfw::driver::step,
    super::glide::window::step,
    super::d3drm::render::step,
    super::dinput::semantics_step,
    super::urlmon::step,
];

/// The `TASKS` places of the tasks other DLLs than USER32 start.
pub const MM_CALLBACK: u16 = 21;
pub const DI_ENUM: u16 = 22;
pub const MMIO: u16 = 23;
pub const DDRAW_ENUM: u16 = 24;
pub const DS_ENUMERATE: u16 = 25;
pub const D3D_ENUM: u16 = 26;
pub const DD_ACTIVATE: u16 = 27;
pub const MONITOR: u16 = 28;
pub const COMCTL32: u16 = 29;
pub const OLE32: u16 = 30;
pub const DDEML: u16 = 31;
pub const SHELL32: u16 = 32;
pub const INPUT_IDLE: u16 = 33;
pub const WIN_EXEC: u16 = 34;
pub const WINHELP: u16 = 35;
pub const PROGMAN: u16 = 36;
pub const DPLAY_ENUM: u16 = 37;
pub const END_SESSION: u16 = 38;
pub const OLEAUT32: u16 = 39;
pub const MCI_CALL: u16 = 40;
pub const DPLAY_CALL: u16 = 41;
pub const DSHOW: u16 = 42;
pub const NOTEPAD: u16 = 43;
pub const DLG_DIR: u16 = 44;
pub const DDEML_XACT: u16 = 45;
pub const OLEAUT32_INVOKE: u16 = 46;
pub const RECEIVE: u16 = 47;
pub const MSACM32: u16 = 48;
pub const OLEAUT32_OBJECTS: u16 = 49;
pub const RICHED32_STREAM: u16 = 50;
pub const DMUSIC_STREAM: u16 = 51;
pub const ADVPACK: u16 = 52;
pub const DESK: u16 = 53;
pub const SHDOCVW: u16 = 54;
pub const SETUPAPI: u16 = 55;
pub const SETUPAPI_CABINET: u16 = 56;
pub const MFC42: u16 = 57;
pub const VIEWPORT_DESTROY: u16 = 58;
pub const RETAINED_DESTROY: u16 = 59;
pub const CTL3D32: u16 = 60;
pub const MCI_EXECUTE: u16 = 61;
pub const RETAINED_TEXTURES: u16 = 62;
pub const VFW: u16 = 63;
pub const GLIDE_MODE: u16 = 64;
pub const RETAINED_RENDER: u16 = 65;
pub const DI_SEMANTICS: u16 = 66;
pub const URLMON: u16 = 67;

/// Start the task `kind` with the variables `vars` and, if `scratch` is
/// more than 0, that many bytes of scratch space: for a function's
/// handler to return. It returns at once what the function returns, or
/// None when the task calls into the program, which it returns from
/// later.
pub fn start(cpu: &mut Cpu, kind: u16, vars: Vec<u32>, scratch: u32) -> Option<u32> {
    start_at(cpu, kind, 0, vars, scratch)
}

/// `start`, from the step `step` on.
pub fn start_at(
    cpu: &mut Cpu,
    kind: u16,
    step: u16,
    vars: Vec<u32>,
    scratch: u32,
) -> Option<u32> {
    let resume = call::here(cpu);
    let mut task = Task {
        kind,
        step,
        scratch: 0,
        vars,
        resume,
    };
    if scratch > 0 {
        let at = cpu.esp().wrapping_sub(scratch) & !3;
        if !cpu.bus.guest_probe(at, scratch as usize, true) {
            return None;
        }
        cpu.bus.guest_fill(at, scratch as usize, 0);
        cpu.set_esp(at);
        task.scratch = at;
    }
    match run(cpu, task, resume, 0) {
        Some(value) => {
            cpu.set_esp(resume.1);
            Some(value)
        }
        None => None,
    }
}

/// Bring in the stack that `start` takes for `scratch` bytes and for a call
/// with `args` arguments below them. A function that changes something
/// before it starts its task does this first, and looks for a fault: it
/// runs again once the stack has grown.
pub fn reach(cpu: &mut Cpu, scratch: u32, args: usize) {
    let size = scratch + 3 + call::frame_size(args);
    let at = cpu.esp().wrapping_sub(size);
    cpu.bus.guest_probe(at, size as usize, true);
}

/// Run the task's steps from the one it is at, until it calls into the
/// program (None) or is done (its value). `resume` is where the function
/// returns to.
fn run(cpu: &mut Cpu, mut task: Task, resume: (u32, u32), mut value: u32) -> Option<u32> {
    loop {
        let Some(step) = TASKS.get(task.kind as usize) else {
            super::fatal(cpu, "a step of an unknown task", None);
            return None;
        };
        match step(cpu, &mut task, value) {
            Next::Done(v) => return Some(v),
            Next::Stop => return None,
            Next::Call { target, args, step } => {
                task.step = step;
                if target == 0 {
                    // Nothing to call: the step goes on with 0.
                    value = 0;
                    continue;
                }
                if !call::call(cpu, target, &args, call::TASK, resume, task.encode()) {
                    super::fatal(cpu, "a thread's stack isn't there", None);
                }
                return None;
            }
            Next::Load { name, flags, step } => {
                use super::kernel32::{call_return_address, module};
                task.step = step;
                let (base, mapped) = module::map_name(cpu, &name, flags);
                if mapped.is_empty() {
                    value = base;
                    continue;
                }
                // As for `Next::Free`.
                let to = call_return_address();
                if !call::call(cpu, to, &[], call::TASK, resume, task.encode()) {
                    super::fatal(cpu, "a thread's stack isn't there", None);
                    return None;
                }
                let back = (to, cpu.esp().wrapping_add(4));
                module::attach_then(cpu, base, &mapped, back);
                return None;
            }
            Next::Free { module, step } => {
                task.step = step;
                // A call that has come back already but for its return:
                // `free_then` does that.
                let to = super::kernel32::call_return_address();
                if !call::call(cpu, to, &[], call::TASK, resume, task.encode()) {
                    super::fatal(cpu, "a thread's stack isn't there", None);
                    return None;
                }
                let back = (to, cpu.esp().wrapping_add(4));
                super::kernel32::module::free_then(cpu, module, back, 1);
                return None;
            }
        }
    }
}

/// The current task when its immediate callback calls back into
/// the system. Used for validation failure in DoDataExchange.
pub fn callback_task(cpu: &Cpu, kind: u16) -> Option<Task> {
    let call = super::running(cpu)?.current_thread()?.calls.last()?;
    (call.then == call::TASK && *call.data.first()? as u16 == kind)
        .then(|| Task::decode(&call.data, call.resume))
}

/// Scratch space of the innermost matching call on this thread.
/// A nested callback can inspect the message that dispatched it.
pub fn current_scratch(cpu: &Cpu, kind: u16, test: impl Fn(u16, &[u32]) -> bool) -> Option<u32> {
    find_scratch(cpu, kind, |step, vars, scratch| {
        test(step, vars).then_some(scratch)
    })
}

/// What `test` gives for the innermost callback of this thread that it
/// accepts, by its step, variables and scratch memory.
pub fn find_scratch(
    cpu: &Cpu,
    kind: u16,
    test: impl Fn(u16, &[u32], u32) -> Option<u32>,
) -> Option<u32> {
    let thread = super::running(cpu)?.current_thread()?;
    thread.calls.iter().rev().find_map(|call| {
        let data = &call.data;
        if call.then != call::TASK || data.len() < 2 || data[0] as u16 != kind {
            return None;
        }
        test((data[0] >> 16) as u16, &data[2..], data[1])
    })
}

/// The innermost matching callback on this thread, as in current_scratch.
pub fn current_vars(cpu: &Cpu, kind: u16, test: impl Fn(&[u32]) -> bool) -> Option<Vec<u32>> {
    let thread = super::running(cpu)?.current_thread()?;
    thread_steps(thread, kind)
        .filter(|(_, vars)| test(vars))
        .last()
        .map(|(_, vars)| vars.to_vec())
}

/// The kind of the innermost task on this thread, of any kind, that
/// `test` holds for, given its kind and its variables.
pub(crate) fn innermost(cpu: &Cpu, test: impl Fn(u16, &[u32]) -> bool) -> Option<u16> {
    let thread = super::running(cpu)?.current_thread()?;
    thread.calls.iter().rev().find_map(|c| {
        let kind = *c.data.first()? as u16;
        let vars = c.data.get(2..).unwrap_or_default();
        (c.then == call::TASK && test(kind, vars)).then_some(kind)
    })
}

/// Whether a thread of the running process is in a task `kind` whose
/// variables `test` holds for: one whose call into the program hasn't
/// returned. A task whose thread ended, or which the program left by an
/// exception, is none of them, as its call is gone with it. It looks at
/// the calls' data as `Task::encode` lays it out, without decoding: a
/// window procedure asks for each message.
pub fn any_running(cpu: &Cpu, kind: u16, test: impl Fn(&[u32]) -> bool) -> bool {
    running(cpu, kind).any(test)
}

/// The variables of the first task `kind` that `any_running` would find
/// for `test`.
pub fn running_vars(cpu: &Cpu, kind: u16, test: impl Fn(&[u32]) -> bool) -> Option<Vec<u32>> {
    running(cpu, kind)
        .find(|vars| test(vars))
        .map(<[u32]>::to_vec)
}

/// Whether a task `kind` that `any_running` would find for `test` waits
/// at `step`: the call it made to go on there hasn't returned.
pub fn any_running_at(cpu: &Cpu, kind: u16, step: u16, test: impl Fn(&[u32]) -> bool) -> bool {
    running_steps(cpu, kind).any(|(at, vars)| at == step && test(vars))
}

/// The variables of the running process's tasks `kind` that are running.
fn running(cpu: &Cpu, kind: u16) -> impl Iterator<Item = &[u32]> {
    running_steps(cpu, kind).map(|(_, vars)| vars)
}

/// The step each of `running`'s tasks goes on at, with its variables.
fn running_steps(cpu: &Cpu, kind: u16) -> impl Iterator<Item = (u16, &[u32])> {
    super::running(cpu)
        .into_iter()
        .flat_map(|p| &p.threads)
        .filter(|t| t.exit_code.is_none())
        .flat_map(move |thread| thread_steps(thread, kind))
}

/// Whether the calling thread has a running task of this kind.
pub(crate) fn any_running_on_current_thread(
    cpu: &Cpu,
    kind: u16,
    test: impl Fn(&[u32]) -> bool,
) -> bool {
    super::running(cpu)
        .and_then(|process| process.current_thread())
        .is_some_and(|thread| thread_steps(thread, kind).any(|(_, vars)| test(vars)))
}

fn thread_steps(thread: &Thread, kind: u16) -> impl Iterator<Item = (u16, &[u32])> {
    thread
        .calls
        .iter()
        .filter(|c| c.then == call::TASK)
        .filter(move |c| c.data.first().is_some_and(|&head| head as u16 == kind))
        .map(|c| {
            let step = (c.data[0] >> 16) as u16;
            (step, c.data.get(2..).unwrap_or_default())
        })
}

/// A call a task made returned `value`: it goes on.
pub fn returned(cpu: &mut Cpu, value: u32, call: Call) {
    // The task is some function's work going on, which may read video
    // memory (`screen::api_settles` looks at calls, not at these).
    super::screen::settle(cpu);
    let task = Task::decode(&call.data, call.resume);
    if let Some(v) = run(cpu, task, call.resume, value) {
        call::finish(cpu, call.resume, v);
    }
}

/// Goes on with `task` at its step, once the program's function that it
/// called has been left without a return, as an exception does. The calls
/// inside that function are gone already (`call::unwound_to`).
pub fn go_on(cpu: &mut Cpu, task: Task, value: u32) {
    let resume = task.resume;
    if let Some(v) = run(cpu, task, resume, value) {
        call::finish(cpu, resume, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A task that waits runs its function again from the stub's trap,
    /// a whole trap before the return the function was at.
    #[test]
    fn retry_goes_back_to_the_start_of_the_trap() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let stub = 0x1000_0040;
        let task = Task {
            kind: 0,
            step: 0,
            scratch: 0,
            vars: Vec::new(),
            resume: (stub + crate::win32::TRAP_LEN, 0x8000),
        };
        task.retry(&mut cpu);
        assert_eq!((cpu.eip(), cpu.esp()), (stub, 0x8000));
    }
}
