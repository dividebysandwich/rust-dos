//! Windows programs that a DOS program of a DOS machine (dosvm.rs)
//! starts: a batch file's commands, or a program's EXEC (INT 21h
//! AH=4Bh).
//!
//! On Windows 98 SE (fixtures/probe-dos-starts-windows) EXEC of a
//! console program returns once that has ended, and INT 21h AH=4Dh and
//! ERRORLEVEL give the low byte of its exit code. EXEC of a program with
//! windows, a Win32 or a Windows 3.1 one, returns at once, with exit code
//! 0, and the program goes on beside the DOS program. Both start in the
//! DOS program's current directory, with the environment and the command
//! tail that EXEC was given. A console program shares the DOS box's
//! screen and keyboard and has the DOS program's handles 0 to 2, files
//! that a command line sent them to included. A program with windows has
//! only those that a command line sent to a file. TerminateProcess of the
//! DOS program ends the console program it waits for too, and leaves one
//! with windows running.
//!
//! DOS's EXEC loads the program's DOS stub, and `super::super::prepare`
//! has the processor go to the system's trap in its place. There the
//! Windows program is made (`start`) out of what EXEC gave the stub's
//! process. For a program with windows that process then ends with 0. For
//! a console program it stays, in a loop in the ROM (`DOS_WAIT`) that
//! gives the Windows threads all the time until the program ends, and
//! then ends with its exit code (`wait`).
//!
//! While the DOS program waits so, the console program can start a DOS
//! program in the same DOS box: it may be a shell or a setup that waits for
//! one of its own. The waiting one goes on when the other has ended too.
//!
//! The DOS program has the screen, full screen. When it can do nothing
//! until a Windows program ends, or waits for a key, a Windows program
//! that wants the desktop or a mode of its own gets the screen
//! (`give_screen`), and the DOS program gets it back, with its text, when
//! it goes on (`take_screen`). On Windows 98 SE both are windows on the
//! desktop. Only a text mode is given up: there is no copy of the other
//! modes' registers and memory.

use super::super::kernel32::startup_for_dos_child;
use super::super::{DOS_WAIT, EXIT, boot, loader, memory};
use super::*;

/// The W32 section's version that added these programs.
pub const CHILDREN_SAVED: u16 = 269;

/// The paragraphs that the DOS process in a stub's place keeps: its PSP and
/// a stack.
const WAITING_PARAGRAPHS: u16 = 0x20;

/// What the DOS process in a stub's place ends with when the Windows program
/// can't start, as on Windows 98 SE (cases x21 to x26 of
/// fixtures/probe-dos-starts-windows): a console program that lacks a DLL,
/// a function of one or a part of its file, and one with windows, a Win16
/// one too. There is no probe for other reasons, such as too little memory,
/// which give the same.
const FAILED_CONSOLE: u8 = 8;
const FAILED_WINDOWS: u8 = 0xFF;
/// The same for a file that can't be read, which is our choice.
const NOT_READ: u8 = 1;

/// The Windows programs a DOS program started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Children {
    /// The process object of the console program it waits for.
    waits_for: Option<u32>,
    /// The process objects of those with windows.
    windowed: Vec<u32>,
    /// It waits for a key, and stands aside while those with windows show
    /// them.
    aside: bool,
    /// The text it had on the screen, while the Windows programs have
    /// that.
    pub(super) text: Option<TextScreen>,
}

/// A text mode's screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TextScreen {
    mode: u8,
    /// The rows, less one, and the lines of a character.
    rows: u8,
    memory: Vec<u8>,
    /// The BIOS's cursors, their shape and the page shown (0450h to
    /// 0462h).
    cursors: Vec<u8>,
    /// The mouse's range, its smallest and largest x and y, and its place.
    mouse: [i32; 6],
    /// The attribute controller's registers (its palette, and whether bit 7
    /// of an attribute blinks), the DAC's colours and its mask.
    attributes: Vec<u8>,
    palette: Vec<u8>,
    dac_mask: u8,
}

impl Children {
    /// Whether one with windows runs beside the DOS program.
    fn beside(&self, objects: &object::Objects) -> bool {
        self.windowed.iter().any(|&id| runs(objects, id))
    }
}

/// Whether the process with the object `id` runs.
fn runs(objects: &object::Objects, id: u32) -> bool {
    let kind = objects.get(id).map(|o| &o.kind);
    matches!(
        kind,
        Some(object::Kind::Process {
            exit_code: None,
            ..
        })
    )
}

/// Whether each DOS program that has started waits for a Windows program it
/// started, in the Windows threads' turn, which then lasts until one of
/// those ends, or, if one stands aside, until none of them shows a window.
pub fn blocked(win32: &crate::win32::Win32) -> bool {
    windows_turn(win32) && started(win32).all(|session| stands(win32, session))
}

/// Whether the DOS program `session` waits for a Windows program it
/// started, or stands aside for one.
pub(super) fn waits(win32: &crate::win32::Win32, session: &Session) -> bool {
    let children = &session.children;
    (children.waits_for).is_some_and(|id| runs(&win32.objects, id))
        || children.aside && child_shows_window(win32, session)
}

/// Whether the DOS program that has its turn can start a Windows program
/// now, as `can_pause`: at the start of the program's DOS stub the
/// Windows threads can have the processor, unless a handler of a hardware
/// interrupt called EXEC, which their interrupts would wait behind.
pub fn can_start(cpu: &Cpu) -> bool {
    at_rest(cpu)
}

/// Whether the trap of `DOS_WAIT` is the one of a DOS program that waits
/// for a console program.
pub fn at_wait(win32: &crate::win32::Win32) -> bool {
    let session = win32.dosvm.running.as_ref();
    dos_turn(win32) && session.is_some_and(|s| s.children.waits_for.is_some())
}

/// The Windows program that a DOS program started with EXEC starts, in the
/// place of its DOS stub, whose process is the current one.
pub fn start(cpu: &mut Cpu) {
    let Some(program) = cpu.bus.win32.pending.take() else {
        return;
    };
    // Windows gets back the memory lent to the DOS program that this
    // hasn't taken. The stub's process has the largest block there was: a
    // Windows 3.1 program's task database goes in conventional memory, as
    // does a DOS program that the console program starts.
    reclaim(cpu);
    let psp = cpu.current_psp;
    let _ = crate::mcb::resize(&mut cpu.bus, psp, WAITING_PARAGRAPHS);
    cpu.set_ss(psp);
    cpu.set_sp(WAITING_PARAGRAPHS * 16);
    let made = make(cpu, program);
    // The time a CD drive takes for the program's file is in EXEC's already.
    // `thread::hold_for_cd` would have the Windows thread that ran before
    // the DOS program's turn wait for this one's.
    cpu.bus.drop_cd_time();
    let (object, console) = match made {
        Ok(made) => made,
        Err((message, code)) => {
            lend_again(cpu);
            cpu.bus.log_string(&format!("[W32] {message}"));
            let mut bytes = crate::dosstr::to_bytes(&message);
            bytes.extend_from_slice(b"\r\n");
            let _ = crate::interrupts::int21::write_handle(cpu, 2, &bytes);
            return leave(cpu, code);
        }
    };
    let now = cpu.bus.clock.now_micros();
    let win32 = &mut cpu.bus.win32;
    let Some(session) = win32.dosvm.running.as_mut() else {
        return;
    };
    let path = session.path.clone();
    if !console {
        session.children.windowed.push(object);
        // A DOS program that outlived the Windows programs has threads to
        // take turns with again. One that a Win16 task started, which runs
        // before the task goes on (`start_pending`), takes turns with it
        // from here on.
        if *win32.dosvm.turn_due == 0 {
            *win32.dosvm.turn_began = now;
            *win32.dosvm.turn_due = now + DOS_TURN;
            cpu.bus.reschedule_timers();
        }
        lend_again(cpu);
        leave(cpu, 0);
        // The Windows threads have a turn first. On Windows 98 SE the start
        // returns in less than a second, before the program makes its
        // window or gets messages (cases i1, i2 and i4 to i6 of
        // fixtures/probe-dos-starts-windows), but the program's first
        // lines mostly come before the DOS program's next ones.
        if at_rest(cpu) {
            to_windows(cpu);
        }
        return;
    }
    session.children.waits_for = Some(object);
    // Another DOS program may need some while this one waits.
    lend_again(cpu);
    cpu.bus
        .log_string(&format!("[W32] {path} waits for the program's end"));
    cpu.set_ip(DOS_WAIT);
    wait(cpu);
}

/// The DOS process in the place of a Windows program's stub ends with
/// `code`.
fn leave(cpu: &mut Cpu, code: u8) {
    cpu.set_ax(0x4C00 | code as u16);
    cpu.set_ip(EXIT);
}

/// The trap of `DOS_WAIT`: once the console program has ended, the DOS
/// process in its stub's place ends with the low byte of its exit code.
/// Until then the Windows threads have the processor.
pub fn wait(cpu: &mut Cpu) {
    let win32 = &mut cpu.bus.win32;
    let Some(session) = win32.dosvm.running.as_mut() else {
        return;
    };
    let Some(object) = session.children.waits_for else {
        return;
    };
    let kind = win32.objects.get(object).map(|o| &o.kind);
    let code = match kind {
        Some(object::Kind::Process { exit_code, .. }) => *exit_code,
        _ => Some(0),
    };
    if let Some(code) = code {
        session.children.waits_for = None;
        // The programs with windows that it started, as START does, are
        // among those the player may have to get at.
        let pid = id_of(win32, object);
        let started = win32.processes.iter().filter(|p| Some(p.parent) == pid);
        let left: Vec<u32> = (started.filter(|p| p.console.0.is_none()))
            .map(|p| p.object)
            .collect();
        for &id in &left {
            win32.objects.hold(id);
        }
        if let Some(session) = win32.dosvm.running.as_mut() {
            session.children.windowed.extend(left);
        }
        win32.objects.release(object);
        // What another DOS program has of the memory counts anew too.
        reclaim(cpu);
        lend_again(cpu);
        return leave(cpu, code as u8);
    }
    if at_rest(cpu) {
        to_windows(cpu);
    }
}

/// The memory lent to the DOS programs, whichever of them it was lent to,
/// goes back to the Windows programs, from the top of their pool up, as far
/// as no DOS program has taken it.
fn reclaim(cpu: &mut Cpu) {
    const PAGE: u32 = 0x1000;
    let lent = started(&cpu.bus.win32).map(|s| *s.lent).sum();
    let (mut left, mut step): (u32, u32) = (lent, lent);
    while step != 0 {
        if memory::Pool::take_back(&mut cpu.bus, step) {
            left -= step;
            step = step.min(left);
        } else {
            step = (step / 2) & !(PAGE - 1);
        }
    }
    let vm = &mut *cpu.bus.win32.dosvm;
    let others = vm.under.iter_mut().rev().map(|(session, _)| session);
    let mut back = lent - left;
    for session in vm.running.iter_mut().chain(others) {
        let of_this = back.min(*session.lent);
        *session.lent -= of_this;
        back -= of_this;
    }
    flush_moved(cpu);
}

/// The DOS program running gets the memory that the Windows programs can do
/// without again, unless each DOS program waits for a console program: half
/// of it while a Windows program that one of them started runs beside it. A
/// console program that waits for a DOS program it started in its own DOS
/// box, as a game's launcher does, needs none. Without it a DOS program
/// that needs extended memory couldn't start after one with windows.
fn lend_again(cpu: &mut Cpu) {
    let win32 = &cpu.bus.win32;
    let waits = |s: &Session| s.children.waits_for.is_some();
    if started(win32).all(waits) {
        return;
    }
    let goes_on = |root| started(win32).any(|s| !waits(s) && s.root(win32) == root);
    let beside = started(win32).any(|s| {
        s.children.beside(&win32.objects) || waits(s) && !goes_on(s.root(win32))
    });
    let lent = if beside {
        memory::Pool::lend_half(&mut cpu.bus)
    } else {
        memory::Pool::lend(&mut cpu.bus)
    };
    if let Some(session) = cpu.bus.win32.dosvm.running.as_mut() {
        *session.lent += lent;
    }
    flush_moved(cpu);
}

/// A DOS program starts beside others, or has ended and others go on: the
/// memory is lent to them anew. A Windows program of another keeps its half,
/// and the one that had it may be the one that ended.
pub(super) fn share_memory(cpu: &mut Cpu) {
    crate::win32::dos(cpu, |cpu| {
        reclaim(cpu);
        lend_again(cpu);
    });
}

/// The DOS program `session` has ended: those with windows that it started
/// and that still run count as another DOS program's, if one goes on. They
/// keep their half of the memory (`lend_again`), and get at the screen when
/// that stands aside.
pub(super) fn hand_on(win32: &mut crate::win32::Win32, session: &mut Session) {
    let Some((other, _)) = win32.dosvm.under.last_mut() else {
        return;
    };
    let windowed = std::mem::take(&mut session.children.windowed);
    let (on, ended): (Vec<u32>, Vec<u32>) =
        (windowed.into_iter()).partition(|&id| runs(&win32.objects, id));
    other.children.windowed.extend(on);
    session.children.windowed = ended;
}

/// The translations the TLB has of the Windows programs' pages that moved
/// for the memory lent are stale.
fn flush_moved(cpu: &mut Cpu) {
    if std::mem::take(&mut cpu.bus.win32.tlb_stale) {
        cpu.tlb.flush();
    }
}

/// Make the Windows program `program`, with the environment, the command
/// line, the current directories and the standard handles of the DOS
/// process in its stub's place: its process object, which the caller holds,
/// and whether it is a console program. Or a message for the user.
fn make(cpu: &mut Cpu, mut program: boot::Program) -> Result<(u32, bool), (String, u8)> {
    let psp = cpu.current_psp;
    let environment = crate::win32::dos_environment(cpu, psp);
    if program.win16 {
        let path = crate::win32::short_path(cpu, &program.path);
        let tail = loader::dos_command_tail(cpu);
        let arguments = tail.trim_start();
        let task = crate::win16::task::spawn(cpu, &path, arguments, 1, 0, environment)
            .map_err(|message| (message, FAILED_WINDOWS))?;
        cpu.bus.win32.objects.hold(task.process.0);
        let win16 = cpu.bus.win32.win16.pid;
        launched(cpu, win16);
        cpu.almanac.last_program = Some(path);
        return Ok((task.process.0, false));
    }
    let line = crate::win32::command_line(cpu, &program);
    let was = cpu.bus.disk.set_long_name_call(true);
    if program.line.is_none() && program.engine_arguments.is_none() {
        program.path = loader::dos_module_path(cpu, program.path);
    }
    let path = program.path;
    let file = cpu.read_module_file(&path);
    let made = match file {
        Some(file) => make_pe(cpu, psp, &path, &line, &file, environment),
        None => Err((format!("{path} can't be read."), NOT_READ)),
    };
    cpu.bus.disk.set_long_name_call(was);
    // The settings window asks the almanac about it, as about a program that
    // a Windows program started (kernel32/process.rs). The almanac doesn't
    // know Windows' own programs, or the engine a setup's launcher unpacks.
    let own = program.engine_arguments.is_some() || cpu.bus.disk.is_system_entry(&path);
    if made.is_ok() && !own {
        cpu.almanac.last_program = Some(path);
    }
    made
}

fn make_pe(
    cpu: &mut Cpu,
    psp: u16,
    path: &str,
    line: &str,
    file: &[u8],
    environment: Vec<String>,
) -> Result<(u32, bool), (String, u8)> {
    let console = rust_dos_pe::Headers::parse(file)
        .is_ok_and(|h| h.subsystem == rust_dos_pe::SUBSYSTEM_CONSOLE);
    let std = [0, 1, 2].map(|handle| std_object(cpu, psp, handle, console));
    let name = path.rsplit('\\').next().unwrap_or(path);
    let created = crate::win32::create_process_from(
        cpu,
        path,
        line,
        file,
        environment,
        Vec::new(),
        std,
        Vec::new(),
        false,
        false,
        crate::win32::ConsoleLaunch::Allocate(0, name),
    );
    // The process holds its own references to them.
    for id in std.into_iter().flatten() {
        cpu.bus.win32.objects.release(id);
    }
    let failed = if console {
        FAILED_CONSOLE
    } else {
        FAILED_WINDOWS
    };
    let created = created.map_err(|message| (message, failed))?;
    let win32 = &mut cpu.bus.win32;
    win32.objects.hold(created.process.0);
    let pid = created.process.1;
    if let Some(process) = win32.processes.iter_mut().find(|p| p.id == pid) {
        // NUL and the other devices are the console's to it (cases z5, d6).
        let objects = &win32.objects;
        let redirected = std.iter().flatten().any(|&id| {
            let kind = objects.get(id).map(|object| &object.kind);
            !matches!(kind, Some(object::Kind::File { share, .. })
                if share & object::CONSOLE_DEVICE != 0)
        });
        process.startup = startup_for_dos_child(console, redirected, process.std);
    }
    if !console {
        launched(cpu, pid);
    }
    Ok((created.process.0, console))
}

/// The object of the standard handle `handle` for a program started from
/// the DOS process `psp`: the file or device that the DOS process has
/// there, which stays open for it after the DOS process has ended.
///
/// A program with windows has no handle of a device (cases z2 and z4). To a
/// console program one is the console: it reads keys whatever device its
/// standard input is (cases z7 and db), and what it writes goes to the
/// device (cases z5, d6 and d7 for NUL, PRN and LPT1). For the console
/// itself it is None: the program gets the system's own handle, which is
/// the same screen and keyboard, unless the system's DOS process has
/// something else there.
fn std_object(cpu: &mut Cpu, psp: u16, handle: u16, console: bool) -> Option<u32> {
    use super::super::kernel32::{GENERIC_READ, GENERIC_WRITE};
    use crate::disk::CharDevice;
    let system = cpu.bus.win32.psp;
    let sft = crate::dos_files::sft_of(&mut cpu.bus, psp, handle)?;
    let device = cpu.bus.disk.handle_device(sft);
    let mut access = GENERIC_READ | GENERIC_WRITE;
    let share = match device {
        Some(CharDevice::Con) | None => 3,
        Some(_) => 3 | object::CONSOLE_DEVICE,
    };
    if device == Some(CharDevice::Pipe) {
        let pipe = standard::pipe(cpu, sft)?;
        cpu.bus.win32.objects.hold(pipe);
        return Some(pipe);
    }
    if device.is_some() && (!console || handle == 0 && device != Some(CharDevice::Con)) {
        return None;
    }
    if device == Some(CharDevice::Con) {
        let own = crate::dos_files::sft_of(&mut cpu.bus, system, handle)?;
        if cpu.bus.disk.handle_device(own) == device {
            return None;
        }
        // The console's input is the handle that can only be read.
        access = if handle == 0 {
            GENERIC_READ
        } else {
            GENERIC_WRITE
        };
    }
    cpu.bus.disk.add_ref(sft).then(|| {
        let kind = object::Kind::File {
            sft,
            access,
            share,
            old_locks: Default::default(),
        };
        cpu.bus.win32.objects.add(kind, None)
    })
}

/// The program `pid`, one with windows, may bring them to the front, as a
/// program that the one in front started, and has the desktop on the
/// screen (`show_desktop_for`).
fn launched(cpu: &mut Cpu, pid: u32) {
    crate::win32::show_desktop_for(cpu, pid);
    cpu.bus.win32.user.input.launched.push(pid);
}

/// The process with the object `object` ended. A DOS program that waited
/// for it goes on as soon as it can.
pub fn process_ended(cpu: &mut Cpu, object: u32) {
    let now = cpu.bus.clock.now_micros();
    let vm = &mut *cpu.bus.win32.dosvm;
    if vm.parked.is_none() {
        return;
    }
    let mut sessions = (vm.under.iter().map(|(session, _)| session)).chain(vm.running.as_ref());
    if sessions.any(|session| {
        let children = &*session.children;
        children.waits_for == Some(object) || children.windowed.contains(&object)
    }) {
        *vm.turn_due = now.max(1);
        cpu.bus.reschedule_timers();
    }
}

/// The DOS program's turn ends. If it waits for a key while a program with
/// windows that it started shows one, it stands aside while that does, as
/// the player can't get at either otherwise. Whether it does.
pub fn stand_aside(cpu: &mut Cpu) -> bool {
    let waits = cpu.waiting_service() == Some(true)
        || crate::command_com::waits_for_key(cpu, cpu.current_psp);
    let win32 = &cpu.bus.win32;
    let shown = win32.dosvm.running.as_ref().is_some_and(|s| child_shows_window(win32, s));
    if !waits
        || !*cpu.bus.win32.dosvm.desktop_wanted
        || !cpu.bus.video_mode.is_text()
        || !shown
        // Another DOS program that runs keeps the screen (`give_screen`).
        || other(&cpu.bus.win32).is_some()
    {
        return false;
    }
    let Some(session) = cpu.bus.win32.dosvm.running.as_mut() else {
        return false;
    };
    session.children.aside = true;
    let path = session.path.clone();
    cpu.bus.log_string(&format!(
        "[W32] {path} waits for a key: the Windows programs it started have the screen"
    ));
    true
}

/// Whether a program with windows that the DOS program `session` started and
/// that still runs shows a window, or a program started since, which it may
/// have started in turn, as a setup's launcher does. The windows of the
/// programs from before don't count: beside one that works in the
/// background and shows none, the player has only the DOS program to go on
/// with. Ids go up, so the threads from the first of the programs on are
/// those of them all.
fn child_shows_window(win32: &crate::win32::Win32, session: &Session) -> bool {
    use crate::win32::user32::window::WS_VISIBLE;
    let running = (session.children.windowed.iter()).filter(|&&id| runs(&win32.objects, id));
    let Some(first) = running.filter_map(|&id| first_thread(win32, id)).min() else {
        return false;
    };
    let user = &win32.user;
    user.top_levels().into_iter().any(|top| {
        let window = user.window(top);
        window.is_some_and(|w| w.style & WS_VISIBLE != 0 && w.tid >= first)
    })
}

/// The id that the threads of the program with the process object `object`
/// have at the least: a Windows 3.1 task's thread is made before its
/// process object.
fn first_thread(win32: &crate::win32::Win32, object: u32) -> Option<u32> {
    let mut tasks = win32.win16.tasks.iter();
    match tasks.find(|t| t.process_object == object && t.exit_code.is_none()) {
        Some(task) => Some(task.tid),
        None => id_of(win32, object),
    }
}

/// Whether the DOS program running has the screen.
pub fn has_screen(win32: &crate::win32::Win32) -> bool {
    let session = win32.dosvm.running.as_ref();
    session.is_some_and(|s| s.children.text.is_none())
}

/// Whether the DOS program running has the screen in the Windows threads'
/// turn.
pub fn keeps_screen(win32: &crate::win32::Win32) -> bool {
    windows_turn(win32) && has_screen(win32)
}

/// A Windows program asks for the screen in the Windows threads' turn:
/// the DOS program gives it up if it waits for a Windows program and has a
/// text mode, whose screen is kept. Whether the Windows programs have it.
pub fn give_screen(cpu: &mut Cpu) -> bool {
    if !keeps_screen(&cpu.bus.win32) {
        return true;
    }
    if !blocked(&cpu.bus.win32) || !cpu.bus.video_mode.is_text() {
        return false;
    }
    let text = crate::win32::dos(cpu, |cpu| {
        let bus = &mut cpu.bus;
        let mut cursors = vec![0u8; 0x13];
        bus.guest_read_bytes(0x450, &mut cursors);
        let (mode, rows) = (bus.guest_read_8(0x449), bus.guest_read_8(0x484));
        let (mouse, vga) = (&bus.mouse, &bus.vga);
        let (x, y) = (mouse.x, mouse.y);
        TextScreen {
            mode,
            rows,
            mouse: [mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y, x, y],
            memory: bus.text_mem().to_vec(),
            cursors,
            attributes: vga.attribute_regs.to_vec(),
            palette: vga.palette.clone(),
            dac_mask: vga.dac_mask,
        }
    });
    let vm = &mut *cpu.bus.win32.dosvm;
    if let Some(session) = vm.running.as_mut() {
        session.children.text = Some(text);
    }
    // GDI draws on the screen from here on. It drew into a copy while the
    // DOS program showed a VESA mode (`to_windows`), which may still be
    // there.
    *vm.screen = Vec::new();
    true
}

/// The text mode is set again for the DOS program that gave up the screen:
/// its text is there again, and the screen its own.
pub fn text_back(cpu: &mut Cpu) {
    let session = cpu.bus.win32.dosvm.running.as_mut();
    let Some(text) = session.and_then(|s| s.children.text.take()) else {
        return;
    };
    crate::win32::dos(cpu, |cpu| {
        if text.mode != 3 {
            crate::interrupts::int10::set_mode(cpu, text.mode);
        }
        if text.rows != cpu.bus.guest_read_8(0x484) {
            // The 8x8 font gives 43 or 50 rows, the 8x14 one 28.
            let regs = cpu.snapshot();
            cpu.set_ax(if text.rows > 30 { 0x1112 } else { 0x1111 });
            cpu.set_bx(0);
            crate::interrupts::int10::handle(cpu);
            cpu.restore(&regs);
        }
        let bus = &mut cpu.bus;
        let memory = bus.text_mem_mut();
        let len = memory.len().min(text.memory.len());
        memory[..len].copy_from_slice(&text.memory[..len]);
        // The mode set gave the colours of the BIOS, and blinking.
        let vga = &mut bus.vga;
        if vga.attribute_regs.len() == text.attributes.len() {
            vga.attribute_regs.copy_from_slice(&text.attributes);
        }
        if vga.palette.len() == text.palette.len() {
            vga.palette.copy_from_slice(&text.palette);
        }
        vga.dac_mask = text.dac_mask;
        vga.mark_dirty_full();
        bus.guest_write_bytes(0x450, &text.cursors);
        // The mouse may be where only the desktop reaches.
        let mouse = &mut bus.mouse;
        let [min_x, max_x, min_y, max_y, x, y] = text.mouse;
        (mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y) = (min_x, max_x, min_y, max_y);
        mouse.warp(x, y);
        // The CRT controller has the cursor's shape, a hidden one's too, and
        // the page shown: INT 10h AH=01h and 05h.
        let regs = cpu.snapshot();
        let (shape, page) = (cpu.bus.guest_read_16(0x460), cpu.bus.guest_read_8(0x462));
        cpu.set_ax(0x0100);
        cpu.set_cx(shape);
        crate::interrupts::int10::handle(cpu);
        cpu.set_ax(0x0500 | page as u16);
        crate::interrupts::int10::handle(cpu);
        cpu.restore(&regs);
    });
}

/// The DOS program running is about to go on, or another runs over it: it
/// gets the screen and the foreground that a Windows program has had
/// since. None when a page that its surfaces need isn't there, and it is
/// tried again later; else whether the desktop was on the screen.
pub fn take_screen(cpu: &mut Cpu) -> Option<bool> {
    // Also when the Windows programs gave the screen back before they ended.
    if let Some(session) = cpu.bus.win32.dosvm.running.as_mut() {
        session.children.aside = false;
    }
    if has_screen(&cpu.bus.win32) {
        return Some(false);
    }
    let owned = crate::win32::ddraw::owns_display(cpu);
    if owned && !free_video_memory(cpu) {
        return None;
    }
    let (queue, window) = take_foreground(cpu);
    if queue != 0
        && let Some(session) = cpu.bus.win32.dosvm.running.as_mut()
    {
        (*session.foreground, *session.foreground_window) = (queue, window);
    }
    let desktop = crate::win32::user32::user(cpu).desktop;
    if desktop {
        crate::win32::user32::paint::leave_desktop(cpu);
    }
    // Without a desktop, or with a mode of DirectDraw's or Glide's over
    // it, the text mode is still to be set.
    if !has_screen(&cpu.bus.win32) {
        crate::win32::screen::set_text_mode(cpu);
    }
    Some(desktop)
}

impl Session {
    /// The DOS program ended: the objects of the Windows programs it
    /// started go, and the console it ran in.
    pub(super) fn let_go(&mut self, win32: &mut crate::win32::Win32) {
        let children = std::mem::take(&mut *self.children);
        for id in children.waits_for.into_iter().chain(children.windowed) {
            win32.objects.release(id);
        }
        if let Some(console) = self.console.take() {
            win32.objects.release(console);
        }
    }

    /// The process id of the first program of its DOS box.
    pub(super) fn root(&self, win32: &crate::win32::Win32) -> u32 {
        match *self.dos_box {
            0 => id_of(win32, self.process).unwrap_or(0),
            first => first,
        }
    }

    /// The process of the console program it waits for, if that runs.
    pub(super) fn console_child(&self, win32: &crate::win32::Win32) -> Option<u32> {
        id_of(win32, self.children.waits_for?)
    }
}

crate::state_fields!(Children {
    waits_for,
    windowed,
    aside,
    text,
});
crate::state_fields!(TextScreen {
    mode,
    rows,
    memory,
    cursors,
    mouse,
    attributes,
    palette,
    dac_mask,
});
