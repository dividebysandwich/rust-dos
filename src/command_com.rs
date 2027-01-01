//! COMMAND.COM as programs start it: Z:\COMMAND.COM, the COMSPEC, which
//! games run to shell out to DOS ("COMMAND /C command", or a prompt until
//! EXIT) and installers to run their batch files.
//!
//! It is a small program (`stub_code`) that asks the emulator what to do
//! next (SERVICE_COMMAND) and does it: EXEC a program, wait for a key,
//! read a line with INT 21h AH=0Ah, or exit with an exit code. The
//! emulator runs the command lines with the top-level shell's built-in
//! commands and batch engine, on the secondary shell's own batch files,
//! ECHO, ERRORLEVEL, environment and what it waits for, swapped in for
//! the line.
//!
//! Its environment is a copy of the one of the program that started it,
//! which SET changes without affecting that (case g1 in
//! fixtures/probe-dos-starts-windows). The programs it runs get it with
//! EXEC, from the block at its PSP's 2Ch.
//!
//! Its memory: the PSP, the code from 0100h, the path of the program to
//! EXEC at 0200h, its command tail at 0280h, EXEC's parameter block at
//! 0300h with the two FCBs at 0310h and 0320h, the line buffer for AH=0Ah
//! at 0340h, and the stack up to 0500h. The block is cut to that.

use crate::asm16::Asm;
use crate::batch::Batch;
use crate::cpu::{Cpu, CpuFlags};
use crate::disk::CharDevice;
use crate::savestate::Since;
use crate::shell::ShellWait;
use crate::video::print_string;

const PATH: u16 = 0x0200;
const TAIL: u16 = 0x0280;
const PARAMS: u16 = 0x0300;
const FCB1: u16 = 0x0310;
const FCB2: u16 = 0x0320;
const LINE: u16 = 0x0340;
const STACK: u16 = 0x0500;
/// The largest environment, in bytes, as of COMMAND.COM's /E. A shell's own
/// grows up to it whatever /E says, which is our choice: on Windows 98 SE,
/// without /E, there was room for one more variable of 97 bytes and not for
/// two (cases j1 to j3 of fixtures/probe-dos-starts-windows).
pub const MAX_ENVIRONMENT: usize = 0x8000;
/// The CPU section's version that added a shell's environment.
pub const ENVIRONMENT_SAVED: u16 = 5;
/// Paragraphs the program keeps.
const PARAGRAPHS: u16 = STACK / 16;
/// The characters of a line at most, and what stands for its length when
/// there is no other line.
const LINE_MAX: u8 = 127;
const NO_LINE: u8 = 0xFF;

/// What the code does next, in AL after SERVICE_COMMAND.
const EXIT: u8 = 0;
const EXEC: u8 = 1;
const KEY: u8 = 2;
const READ_LINE: u8 = 3;
/// Read a line from the standard input, which is a file or a pipe.
const READ_FILE: u8 = 5;
const AGAIN: u8 = 4;

/// The program: loop asking the emulator, and do what it says.
pub fn stub_code() -> Vec<u8> {
    let mut a = Asm::new(0x0100);
    a.op(&[0xBC, STACK as u8, (STACK >> 8) as u8]); // MOV SP, STACK
    a.label("LOOP");
    a.op(&[0xFE, 0x39, crate::bios::SERVICE_COMMAND]);
    a.op(&[0x3C, EXEC]); // CMP AL, EXEC
    a.jump(0x74, "EXEC"); // JE
    a.op(&[0x3C, KEY]);
    a.jump(0x74, "KEY");
    a.op(&[0x3C, READ_LINE]);
    a.jump(0x74, "LINE");
    a.op(&[0x3C, READ_FILE]);
    a.jump(0x74, "FILE");
    a.op(&[0x3C, EXIT]);
    a.jump(0x75, "LOOP"); // JNE: AGAIN
    a.op(&[0x88, 0xD8, 0xB4, 0x4C, 0xCD, 0x21]); // MOV AL, BL; MOV AH, 4Ch; INT 21h

    a.label("EXEC");
    a.op(&[0x0E, 0x07]); // PUSH CS; POP ES
    a.op(&[0xBB, PARAMS as u8, (PARAMS >> 8) as u8]); // MOV BX, PARAMS
    a.op(&[0xBA, PATH as u8, (PATH >> 8) as u8]); // MOV DX, PATH
    a.op(&[0xB8, 0x00, 0x4B, 0xCD, 0x21]); // MOV AX, 4B00h; INT 21h
    a.jump(0xEB, "LOOP");

    // A key, or AX=0 after a tick without one.
    a.label("KEY");
    a.op(&[0xB4, 0x11, 0xCD, 0x16]); // MOV AH, 11h; INT 16h
    a.jump(0x74, "NO_KEY"); // JZ
    a.op(&[0xB4, 0x10, 0xCD, 0x16]); // MOV AH, 10h; INT 16h
    a.jump(0xEB, "LOOP");
    a.label("NO_KEY");
    a.op(&[0xF4, 0x31, 0xC0]); // HLT; XOR AX, AX
    a.jump(0xEB, "LOOP");

    a.label("LINE");
    a.op(&[0xBA, LINE as u8, (LINE >> 8) as u8]); // MOV DX, LINE
    a.op(&[0xB4, 0x0A, 0xCD, 0x21]); // MOV AH, 0Ah; INT 21h
    a.jump(0xEB, "LOOP");

    // A line as AH=0Ah leaves it, without its CR, or the length NO_LINE at
    // the end of the file, which a ^Z is too.
    let text = LINE + 2;
    a.label("FILE");
    a.op(&[0xBF, text as u8, (text >> 8) as u8]); // MOV DI, text
    a.label("NEXT");
    a.op(&[0x89, 0xFA, 0xB9, 1, 0, 0x31, 0xDB]); // MOV DX, DI; MOV CX, 1; XOR BX, BX
    a.op(&[0xB4, 0x3F, 0xCD, 0x21]); // MOV AH, 3Fh; INT 21h
    a.jump(0x72, "LAST"); // JC
    a.op(&[0x09, 0xC0]); // OR AX, AX
    a.jump(0x74, "LAST"); // JZ
    a.op(&[0x80, 0x3D, 0x0A]); // CMP BYTE [DI], LF
    a.jump(0x74, "DONE"); // JE
    a.op(&[0x80, 0x3D, 0x1A]); // CMP BYTE [DI], ^Z
    a.jump(0x74, "LAST"); // JE
    a.op(&[0x80, 0x3D, 0x0D]); // CMP BYTE [DI], CR
    a.jump(0x74, "NEXT"); // JE
    // Those past the longest line go.
    let end = text + LINE_MAX as u16;
    a.op(&[0x81, 0xFF, end as u8, (end >> 8) as u8]); // CMP DI, end
    a.jump(0x74, "NEXT"); // JE
    a.op(&[0x47]); // INC DI
    a.jump(0xEB, "NEXT");
    a.label("DONE");
    a.op(&[0x89, 0xF8, 0x2D, text as u8, (text >> 8) as u8]); // MOV AX, DI; SUB AX, text
    a.label("STORE");
    a.op(&[0xA2, (LINE + 1) as u8, ((LINE + 1) >> 8) as u8]); // MOV [LINE+1], AL
    a.address(&[0xB8], "LOOP"); // MOV AX, LOOP, too far for a short jump
    a.op(&[0xFF, 0xE0]); // JMP AX
    a.label("LAST");
    a.op(&[0x81, 0xFF, text as u8, (text >> 8) as u8]); // CMP DI, text
    a.jump(0x75, "DONE"); // JNE
    a.op(&[0xB0, NO_LINE]); // MOV AL, NO_LINE
    a.jump(0xEB, "STORE");
    a.finish()
}

/// What the program was told to do last, whose result the next
/// SERVICE_COMMAND takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Nothing,
    Exec,
    Key,
    Line,
    /// A line of the standard input's file or pipe.
    File,
}

/// A COMMAND.COM that runs, by the PSP of its program and where that is
/// in physical memory (`Cpu::psp_address`): the DOS machines of Windows'
/// 386 enhanced mode each run one at the same segment.
#[derive(Clone, Debug)]
pub struct SecondaryShell {
    psp: u16,
    at: u32,
    batch: Batch,
    errorlevel: u8,
    wait: Option<ShellWait>,
    /// /C: it exits once its command (and the batch files it starts) have
    /// run.
    once: bool,
    /// The /C or /K command, until it runs.
    command: Option<String>,
    asked: Asked,
    /// Its variables, or None in a state saved without them, whose shell
    /// goes on with the top-level shell's.
    environment: Since<ENVIRONMENT_SAVED, Option<Vec<(String, String)>>>,
    /// The block at its PSP's 2Ch doesn't have them yet.
    environment_changed: Since<ENVIRONMENT_SAVED, bool>,
    /// Its own standard input and output while a program that it started
    /// runs, whose command line can have redirected them
    /// (`dos_files::keep_two`). None in a state saved without them.
    own_files: Since<ENVIRONMENT_SAVED, Option<[Option<u16>; 2]>>,
}

/// What the command line running in a secondary shell asked for, which the
/// shell's program does.
#[derive(Clone, Debug, Default)]
pub struct Dispatch {
    /// EXIT.
    pub exit: bool,
    /// A program to EXEC and its parameters.
    pub exec: Option<(String, String)>,
}

impl SecondaryShell {
    /// A shell started with the command tail `tail`: /C command runs the
    /// command and exits, /K command runs it and stays; other switches
    /// (/P, /E:size) and a path before them are taken and ignored.
    fn new(psp: u16, tail: &str) -> Self {
        let mut shell = Self {
            psp,
            at: psp as u32 * 16,
            batch: Batch::default(),
            errorlevel: 0,
            wait: None,
            once: false,
            command: None,
            asked: Asked::Nothing,
            environment: Since(None),
            environment_changed: Since(false),
            own_files: Since(None),
        };
        // A CR ends the tail, also one before a /C and one that the tail's
        // length counts, as on Windows 98 SE
        // (fixtures/probe-dos-command-line).
        let tail = tail.split('\r').next().unwrap_or_default();
        let mut rest = tail.trim_start();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('/') {
                match after.chars().next().map(|c| c.to_ascii_uppercase()) {
                    Some('C') | Some('K') => {
                        shell.once = after.starts_with(['C', 'c']);
                        shell.command = Some(after[1..].trim_start().to_string());
                        break;
                    }
                    _ => {}
                }
                // The next switch can follow without a blank: /E:512/C.
                let end = after.find([' ', '\t', '/']).unwrap_or(after.len());
                rest = after[end..].trim_start();
                continue;
            }
            rest = rest.split_once([' ', '\t']).map_or("", |(_, r)| r.trim_start());
        }
        shell
    }

    /// Put its state in the machine's place for a command line, or back.
    fn swap(&mut self, cpu: &mut Cpu) {
        std::mem::swap(&mut self.batch, &mut cpu.batch);
        std::mem::swap(&mut self.errorlevel, &mut cpu.errorlevel);
        std::mem::swap(&mut self.wait, &mut cpu.shell_wait);
        if let Some(environment) = self.environment.as_mut() {
            std::mem::swap(environment, &mut cpu.environment);
        }
    }
}

/// The variables in the environment block of the process `psp`, or None
/// if it has no environment.
fn read_environment(cpu: &mut Cpu, psp: u16) -> Option<Vec<(String, String)>> {
    let segment = cpu.bus.guest_read_16(psp as u32 * 16 + 0x2C);
    if segment == 0 {
        return None;
    }
    let mut variables = Vec::new();
    let mut entry = Vec::new();
    for at in 0..MAX_ENVIRONMENT as u32 {
        match cpu.bus.guest_read_8(segment as u32 * 16 + at) {
            0 if entry.is_empty() => break,
            0 => {
                let text = crate::dosstr::from_bytes(&std::mem::take(&mut entry));
                if let Some((name, value)) = text.split_once('=') {
                    variables.push((name.to_string(), value.to_string()));
                }
            }
            byte => entry.push(byte),
        }
    }
    (!variables.is_empty()).then_some(variables)
}

/// Put the environment `variables`, which SET changed, in a block of the
/// shell `psp`'s own, in the place of the one it has. False if that has to
/// run again, for a page that wasn't there. Without memory for it, the
/// programs that the shell runs go on with the variables they had.
fn write_environment(cpu: &mut Cpu, psp: u16, variables: &mut Vec<(String, String)>) -> bool {
    std::mem::swap(variables, &mut cpu.environment);
    let block = cpu.environment_block("");
    std::mem::swap(variables, &mut cpu.environment);
    let at = psp as u32 * 16 + 0x2C;
    let old = cpu.bus.guest_read_16(at);
    let paragraphs = block.len().div_ceil(16) as u16;
    let Ok(segment) = crate::mcb::alloc(&mut cpu.bus, psp, paragraphs) else {
        if cpu.bus.guest_faulted() {
            return false;
        }
        cpu.bus.log_string("[DOS] No memory for COMMAND.COM's changed environment");
        return true;
    };
    cpu.bus.guest_write_bytes(segment as u32 * 16, &block);
    if cpu.bus.guest_faulted() {
        let _ = crate::mcb::free(&mut cpu.bus, segment);
        return false;
    }
    cpu.bus.guest_write_16(at, segment);
    if old != 0 && crate::mcb::read_mcb(&mut cpu.bus, old - 1).owner == psp {
        let _ = crate::mcb::free(&mut cpu.bus, old);
    }
    !cpu.bus.guest_faulted()
}

/// SERVICE_COMMAND: take the result of what the program did last and tell
/// it what to do next, in AL (and the exit code in BL).
pub fn service(cpu: &mut Cpu) {
    // The running process is the machine's own under Windows; the screen
    // the command line writes is there before it runs, as it runs again
    // from the start after a fault.
    crate::dos_data::load_process_state(cpu);
    if !crate::video::console_ready(cpu) {
        return;
    }
    let psp = cpu.current_psp;
    note_files(cpu, psp);
    go_on(cpu, psp);
    cpu.shell_files = [None; 3];
}

/// `Cpu::shell_files` for the shell `psp`, whose command line runs.
fn note_files(cpu: &mut Cpu, psp: u16) {
    cpu.shell_files = [0, 1, 2].map(|handle| file(cpu, psp, handle));
}

/// The entry in DOS's file table for the shell `psp`'s `handle`, unless that
/// is the console. On Windows 98 SE the built-in commands of a batch file
/// write to the file that its COMMAND.COM has as its standard output (case
/// h5 of fixtures/probe-dos-starts-windows), and one with a file as its
/// standard input takes its command lines from there (case o4b).
fn file(cpu: &mut Cpu, psp: u16, handle: u16) -> Option<u16> {
    let sft = crate::dos_files::sft_of(&mut cpu.bus, psp, handle)?;
    let device = cpu.bus.disk.handle_device(sft);
    (device != Some(CharDevice::Con)).then_some(sft)
}

/// `service` of the shell `psp`.
fn go_on(cpu: &mut Cpu, psp: u16) {
    let at = cpu.psp_address(psp);
    let found = cpu.secondary_shells.iter().rposition(|s| s.psp == psp && s.at == at);
    let mut shell = match found {
        Some(index) => cpu.secondary_shells.remove(index),
        None => {
            let base = psp as u32 * 16;
            let len = cpu.bus.guest_read_8(base + 0x80) as usize;
            let mut tail = vec![0u8; len.min(126)];
            cpu.bus.guest_read_bytes(base + 0x81, &mut tail);
            let environment = read_environment(cpu, psp);
            if cpu.bus.guest_faulted() {
                return;
            }
            let environment = environment.unwrap_or_else(|| cpu.environment.clone());
            let shell = SecondaryShell {
                at,
                environment: Since(Some(environment)),
                ..SecondaryShell::new(psp, &crate::dosstr::from_bytes(&tail))
            };
            // MS-DOS's secondary COMMAND.COM puts its transient part where
            // the first one's is, at the end of conventional memory, and
            // the first reloads its own when the program that ran this
            // one ends (`CrLf::reloaded`).
            *cpu.batch.crlf.reloaded = true;
            // The program keeps the memory it needs; the rest is for the
            // programs it runs.
            let _ = crate::mcb::resize(&mut cpu.bus, psp, PARAGRAPHS);
            if shell.command.is_none() {
                print_string(cpu, &format!("\r\nRust-DOS {}. Type EXIT to go back.\r\n", env!("CARGO_PKG_VERSION")));
            }
            shell
        }
    };
    if *shell.environment_changed
        && let Some(variables) = shell.environment.as_mut()
    {
        if !write_environment(cpu, psp, variables) {
            cpu.secondary_shells.push(shell);
            return;
        }
        *shell.environment_changed = false;
    }
    let before = shell.environment.clone();
    shell.swap(cpu);
    let next = step(cpu, &mut shell);
    shell.swap(cpu);
    // The next call, before the next command line, puts them in memory.
    *shell.environment_changed = shell.environment != before;
    match next {
        Ok(action) => {
            cpu.set_reg8(iced_x86::Register::AL, action);
            cpu.secondary_shells.push(shell);
        }
        Err(code) => {
            cpu.set_reg8(iced_x86::Register::AL, EXIT);
            cpu.set_reg8(iced_x86::Register::BL, code);
        }
    }
    crate::dos_data::store_process_state(cpu);
}

/// With the shell's state in the machine's place: what the program does
/// next, or Err(exit code).
fn step(cpu: &mut Cpu, shell: &mut SecondaryShell) -> Result<u8, u8> {
    let base = shell.psp as u32 * 16;
    match std::mem::replace(&mut shell.asked, Asked::Nothing) {
        Asked::Nothing => {}
        Asked::Exec => {
            // The files the program's command line redirected its input
            // and output to are closed.
            let own = shell.own_files.take();
            crate::dos_files::restore(&mut cpu.bus, shell.psp, own);
            note_files(cpu, shell.psp);
            crate::dos_files::flush(&mut cpu.bus);
            if cpu.get_cpu_flag(CpuFlags::CF) {
                crate::exec::bad_command(cpu);
            } else {
                cpu.errorlevel = cpu.last_child_exit as u8;
                cpu.last_child_exit = 0;
            }
        }
        Asked::Key => {
            // AX 0: no key came before the tick.
            let done = match cpu.ax() {
                0 if matches!(cpu.shell_wait, Some(ShellWait::Edit(_))) => !crate::edit::tick(cpu),
                0 if matches!(cpu.shell_wait, Some(ShellWait::Rc(_))) => {
                    !crate::rc_command::tick(cpu)
                }
                0 => crate::shell::timed_out_key(cpu).is_some_and(|key| crate::shell::take_key(cpu, key as u16)),
                key => crate::shell::take_key(cpu, key),
            };
            if !done {
                shell.asked = Asked::Key;
                return Ok(KEY);
            }
            // RC left to run a command line.
            if let Some(line) = cpu.pending_command.take() {
                run(cpu, shell, &line, false);
                return Ok(next_action(cpu, shell));
            }
        }
        asked @ (Asked::Line | Asked::File) => {
            let len = cpu.bus.guest_read_8(base + LINE as u32 + 1);
            let from_file = asked == Asked::File;
            if from_file && len == NO_LINE {
                // The end of the file is an EXIT, which is our choice.
                shell.once = true;
                cpu.shell_wait = None;
            } else {
                let mut line = vec![0u8; len as usize];
                cpu.bus.guest_read_bytes(base + LINE as u32 + 2, &mut line);
                let line = crate::dosstr::from_bytes(&line);
                if from_file {
                    print_string(cpu, &line);
                }
                print_string(cpu, "\r\n");
                match cpu.shell_wait.take() {
                    Some(ShellWait::Line(purpose)) => {
                        crate::time_commands::line_entered(cpu, purpose, &line)
                    }
                    _ => {
                        run(cpu, shell, &line, false);
                        return Ok(next_action(cpu, shell));
                    }
                }
            }
        }
    }
    if let Some(wait) = &cpu.shell_wait {
        return Ok(wait_action(cpu, shell, wait));
    }
    // The next command line: the /C or /K command, a batch line, or one
    // typed at the prompt.
    if let Some(command) = shell.command.take() {
        run(cpu, shell, &command, false);
        return Ok(next_action(cpu, shell));
    }
    if cpu.batch.is_active() {
        if let Some(line) = cpu.batch.next_line(&cpu.environment) {
            crate::shell::echo_batch_line(cpu, &line);
            cpu.bus.clock.stall(crate::exec::BATCH_LINE_NS);
            run(cpu, shell, &line.text, true);
        }
        return Ok(next_action(cpu, shell));
    }
    cpu.batch.settle();
    if shell.once {
        // Whatever its command or batch file ended with, or EXIT, as on
        // Windows 98 SE, in a DOS box and in its DOS (cases o1 to o3 of
        // fixtures/probe-dos-starts-windows).
        return Err(0);
    }
    crate::shell::prompt_break(cpu);
    // RC left this shell to run a command line, which has run.
    if crate::rc_command::resume(cpu, Some(shell.psp))
        && let Some(wait) = &cpu.shell_wait
    {
        return Ok(wait_action(cpu, shell, wait));
    }
    if cpu.batch.echo {
        crate::shell::show_prompt(cpu);
    }
    cpu.bus.guest_write_8(base + LINE as u32, 128);
    Ok(read_line(cpu, shell))
}

/// The program reads a line, typed or from the file or pipe that is its
/// standard input.
fn read_line(cpu: &Cpu, shell: &mut SecondaryShell) -> u8 {
    // NUL has no lines, so the shell ends at once. It has no other device's.
    // Both are our choice, as is the end of a file (`stub_code`).
    let device = cpu.shell_files[0].map(|sft| cpu.bus.disk.handle_device(sft));
    let read =
        device.is_some_and(|d| matches!(d, None | Some(CharDevice::Pipe | CharDevice::Nul)));
    let (asked, action) = match read {
        true => (Asked::File, READ_FILE),
        false => (Asked::Line, READ_LINE),
    };
    shell.asked = asked;
    action
}

/// Run a command line in the shell (a batch line's with `from_batch`).
fn run(cpu: &mut Cpu, shell: &mut SecondaryShell, line: &str, from_batch: bool) {
    cpu.secondary = Some(Dispatch::default());
    cpu.batch.dispatching = from_batch;
    // A program started this shell, or can have.
    cpu.actor = crate::host_guard::Actor::Guest;
    let own = crate::dos_files::keep_two(&mut cpu.bus, shell.psp);
    crate::exec::run_command_line(cpu, line);
    if let Some(sft) = cpu.shell_files[0] {
        crate::shell::feed_from_file(cpu, sft);
    }
    cpu.batch.dispatching = false;
    if from_batch {
        cpu.batch.settle();
    }
    let dispatch = cpu.secondary.take().unwrap_or_default();
    if dispatch.exit {
        shell.once = true;
        cpu.batch.clear();
    }
    if let Some((path, args)) = dispatch.exec {
        set_up_exec(cpu, shell.psp, &path, &args);
        shell.asked = Asked::Exec;
        *shell.own_files = Some(own);
    } else {
        crate::dos_files::restore(&mut cpu.bus, shell.psp, Some(own));
    }
}

/// What the program does after a command line ran: EXEC what it asked
/// for, wait for what it waits for, or ask again.
fn next_action(cpu: &Cpu, shell: &mut SecondaryShell) -> u8 {
    if shell.asked == Asked::Exec {
        return EXEC;
    }
    match &cpu.shell_wait {
        Some(wait) => wait_action(cpu, shell, wait),
        None => AGAIN,
    }
}

fn wait_action(cpu: &Cpu, shell: &mut SecondaryShell, wait: &ShellWait) -> u8 {
    if matches!(wait, ShellWait::Line(_)) {
        read_line(cpu, shell)
    } else {
        shell.asked = Asked::Key;
        KEY
    }
}

/// The process `psp` ended without its own exit, as a DOS program that
/// TerminateProcess stops does (`dosvm::terminate_running`): the
/// COMMAND.COM it ran goes, with its batch files, so that one started at
/// the same place later starts afresh instead of going on with them.
pub fn process_ended(cpu: &mut Cpu, psp: u16) {
    let at = cpu.psp_address(psp);
    let ended = |s: &mut SecondaryShell| s.psp == psp && s.at == at;
    let ended: Vec<SecondaryShell> = cpu.secondary_shells.extract_if(.., ended).collect();
    let files = ended.into_iter().filter_map(|mut shell| shell.own_files.take());
    for sft in files.flatten().flatten() {
        cpu.bus.disk.close_file(sft);
    }
}

/// Whether the COMMAND.COM of the process `psp` runs and waits for a key
/// or a line typed at it, and goes on with nothing else: a CHOICE with a
/// time (/T), which batch files use to wait for some seconds, goes on.
pub fn waits_for_key(cpu: &Cpu, psp: u16) -> bool {
    let at = cpu.psp_address(psp);
    let shell = cpu.secondary_shells.iter().rfind(|s| s.psp == psp && s.at == at);
    shell.is_some_and(|s| match (s.asked, &s.wait) {
        (Asked::Line, _) => true,
        (Asked::Key, Some(wait)) => !wait.ends_by_itself(),
        _ => false,
    })
}

/// Write what EXEC needs into the program's memory: the path, the command
/// tail, the FCBs of the first two parameters and the parameter block.
fn set_up_exec(cpu: &mut Cpu, psp: u16, path: &str, args: &str) {
    let base = psp as u32 * 16;
    let bus = &mut cpu.bus;
    // As INT 21h reads a name (`read_asciiz_string`), or it doesn't find a
    // disk image's name with a letter beyond ASCII (#5348).
    let mut name = path.as_bytes().to_vec();
    name.truncate(127);
    name.push(0);
    bus.guest_write_bytes(base + PATH as u32, &name);
    let args = crate::exec::command_tail(args);
    let mut tail = args.clone();
    tail.insert(0, tail.len() as u8);
    tail.push(0x0D);
    bus.guest_write_bytes(base + TAIL as u32, &tail);
    crate::interrupts::fcb::set_fcbs(bus, base + FCB1 as u32, base + FCB2 as u32, &args);
    let params = base + PARAMS as u32;
    bus.guest_write_16(params, 0);
    for (i, offset) in [TAIL, FCB1, FCB2].into_iter().enumerate() {
        bus.guest_write_16(params + 2 + 4 * i as u32, offset);
        bus.guest_write_16(params + 4 + 4 * i as u32, psp);
    }
}

crate::state_enum!(Asked { Asked::Nothing, Asked::Exec, Asked::Key, Asked::Line, Asked::File });
crate::state_fields!(SecondaryShell {
    psp,
    at,
    batch,
    errorlevel,
    wait,
    once,
    command,
    asked,
    environment,
    environment_changed,
    own_files,
});

impl Default for SecondaryShell {
    fn default() -> Self {
        SecondaryShell::new(0, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_say_what_it_runs() {
        let shell = SecondaryShell::new(1, " /C GAME  -a \r");
        assert_eq!(shell.command.as_deref(), Some("GAME  -a "));
        assert_eq!(SecondaryShell::new(1, " /E:512 \r/C GAME").command, None);
        let shell = SecondaryShell::new(1, " /E:512/C GAME");
        assert_eq!((shell.once, shell.command.as_deref()), (true, Some("GAME")));
        let shell = SecondaryShell::new(1, " /C DIR /W");
        assert_eq!((shell.once, shell.command.as_deref()), (true, Some("DIR /W")));
        let shell = SecondaryShell::new(1, "C:\\ /E:1024 /k game");
        assert_eq!((shell.once, shell.command.as_deref()), (false, Some("game")));
        let shell = SecondaryShell::new(1, "/cgame.bat");
        assert_eq!((shell.once, shell.command.as_deref()), (true, Some("game.bat")));
        let shell = SecondaryShell::new(1, "");
        assert_eq!((shell.once, shell.command), (false, None));
    }

    #[test]
    fn the_program_fits_below_its_buffers() {
        assert!(0x100 + stub_code().len() <= PATH as usize);
    }
}
