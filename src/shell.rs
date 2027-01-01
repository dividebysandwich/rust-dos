use crate::cpu::Cpu;
use crate::disk::{DiskController, drive_letter};
use crate::asm16::Asm;
use crate::dosstr;
use crate::interrupts::utils::read_asciiz_bytes;
use crate::video;

/// Private BOP vector the shell uses to hand a typed line to the emulator.
/// It is only ever executed inline from the shell code (never via the IVT),
/// so it can't collide with a real INT FFh or with the INT 2Fh multiplexer.
pub const SHELL_COMMAND_BOP: u8 = 0xFF;

/// The longest line the prompt takes: its buffer at 0200h ends where the
/// current directory's at 0300h begins.
pub const MAX_LINE: usize = 0x7F;

/// Where the shell's code is loaded in its segment.
const ORIGIN: u16 = 0x0100;

/// Offsets in the shell's code (at SHELL_SEGMENT:0100h) that the emulator
/// sends it to.
#[derive(Clone, Copy, Debug)]
pub struct ShellLabels {
    /// The prompt is printed and a line read from here.
    pub prompt_start: u16,
    /// Where the prompt's INT 16h for the next key of the line returns.
    pub key_read: u16,
    /// The command trap returns here, to a JMP PROMPT_START: batch lines are
    /// dispatched before it.
    pub after_trap: u16,
    /// PAUSE and CHOICE wait for a key here.
    pub shell_wait: u16,
    /// The key they waited for is handed over here, in AX.
    pub key_ready: u16,
    /// An IRET, which INT 01h, 03h and 04h point at (`dos_iret`).
    pub int_iret: u16,
}

/// A Tiny "OS" written in Machine Code, and its labels. Asks the emulator
/// for the prompt, hands it the keys, which it edits the line in the
/// buffer at offset 0x0200 with, and on Enter hands the line to the Rust
/// shell via the SHELL_COMMAND_BOP trap.
fn assemble() -> (Vec<u8>, ShellLabels) {
    use crate::bios::{SERVICE_SHELL_KEY, SERVICE_SHELL_KEY_READY, SERVICE_SHELL_PROMPT, SERVICE_SHELL_TICK};
    let mut a = Asm::new(ORIGIN);
    // We are loaded at SHELL_SEGMENT:0100 (see Cpu::load_shell). Set
    // DS=ES=SS=CS so buffers and stack live in the shell segment.
    a.op(&[0x8C, 0xC8]); // MOV AX, CS
    a.op(&[0x8E, 0xD8]); // MOV DS, AX
    a.op(&[0x8E, 0xC0]); // MOV ES, AX
    a.op(&[0x8E, 0xD0]); // MOV SS, AX
    a.op(&[0xBC, 0x00, 0x0F]); // MOV SP, 0x0F00 (SHELL_STACK)

    a.label("PROMPT_START");
    a.op(&[0xFE, 0x39, SERVICE_SHELL_PROMPT]); // `prompt`: print it, SI = 0200h

    // Read keys and hand each to `cmdline::key`, which edits the line
    // and hands it over (AL 0Dh) on Enter.
    a.label("WAIT_KEY");
    a.op(&[0xB4, 0x10, 0xCD, 0x16]); // MOV AH, 10h; INT 16h
    a.label("KEY_READ");
    a.op(&[0xFE, 0x39, SERVICE_SHELL_KEY]);
    a.op(&[0x3C, 0x0D]); // CMP AL, 0Dh
    a.jump(0x75, "WAIT_KEY"); // JNE

    a.label("EXECUTE");
    a.op(&[0xC6, 0x04, 0x00]); // MOV BYTE PTR [SI], 0
    a.op(&[0xB4, 0x0E, 0xB0, 0x0D, 0xCD, 0x10, 0xB0, 0x0A, 0xCD, 0x10]); // CR LF
    a.op(&[0xBA, 0x00, 0x02]); // MOV DX, 0200h
    // The trap returns like an IRET, so build the frame an INT would:
    // FLAGS, CS, then the address of the JMP below.
    a.op(&[0x9C, 0x0E]); // PUSHF; PUSH CS
    a.address(&[0xB8], "AFTER_TRAP"); // MOV AX, AFTER_TRAP
    a.op(&[0x50]); // PUSH AX
    a.op(&[0xFE, 0x38, SHELL_COMMAND_BOP]); // Hand the line to the Rust shell
    a.label("AFTER_TRAP");
    a.jump(0xEB, "PROMPT_START");

    // PAUSE and CHOICE: wait for a key with the timers running (a CHOICE
    // with a timeout looks at the time on every tick), then hand it over.
    a.label("SHELL_WAIT");
    a.op(&[0xB4, 0x11, 0xCD, 0x16]); // MOV AH, 11h; INT 16h
    a.jump(0x75, "GOT_KEY"); // JNZ
    a.op(&[0xFE, 0x39, SERVICE_SHELL_TICK]); // may hand over the default
    a.op(&[0xF4]); // HLT until the next tick
    a.jump(0xEB, "SHELL_WAIT");
    a.label("GOT_KEY");
    a.op(&[0xB4, 0x10, 0xCD, 0x16]); // MOV AH, 10h; INT 16h
    a.label("KEY_READY");
    a.op(&[0xFE, 0x39, SERVICE_SHELL_KEY_READY]); // `key_ready`
    a.jump(0xEB, "PROMPT_START");

    // The IRET that INT 01h, 03h and 04h point at (`dos_iret`).
    a.label("INT_IRET");
    a.op(&[0xCF]); // IRET

    let labels = ShellLabels {
        prompt_start: a.at("PROMPT_START"),
        key_read: a.at("KEY_READ"),
        after_trap: a.at("AFTER_TRAP"),
        shell_wait: a.at("SHELL_WAIT"),
        key_ready: a.at("KEY_READY"),
        int_iret: a.at("INT_IRET"),
    };
    (a.finish(), labels)
}

static SHELL: std::sync::OnceLock<(Vec<u8>, ShellLabels)> = std::sync::OnceLock::new();

/// The shell's code, loaded at SHELL_SEGMENT:0100h.
pub fn get_shell_code() -> Vec<u8> {
    SHELL.get_or_init(assemble).0.clone()
}

/// Where the parts of the shell's code are.
pub fn labels() -> ShellLabels {
    SHELL.get_or_init(assemble).1
}

/// Where the built-in DOS points INT 01h, 03h and 04h, as segment:offset:
/// the IRET in the shell's code. MS-DOS's IO.SYS points them at an IRET
/// in its own segment, 0070h (INTRET, in MSINIT.ASM of MS-DOS 4.0's
/// source; the offset there is IO.SYS's own), which is the shell's
/// segment here. A program that reads the vectors then finds 0070h as
/// their segment, not the BIOS's F000h: Maelstrom takes INT 3's segment as
/// the flags of a button it has no pointer to, and calls the button only
/// while bit 4 of them is clear. MS-DOS 6.22 has the IRET there while
/// programs, their children and resident ones run
/// (fixtures/probe-dos-load-memory).
pub fn dos_iret() -> u32 {
    (crate::cpu::SHELL_SEGMENT as u32) << 16 | labels().int_iret as u32
}

/// Put the shell's code back in a state of a build that cleared it as an
/// .EXE started: the IRET of INT 01h, 03h and 04h is in it. A booted
/// system hasn't got it, and a program that took the machine over from DOS
/// needs none: it has all three vectors elsewhere.
pub fn repair_code(bus: &mut crate::bus::Bus) {
    let code = get_shell_code();
    let at = crate::cpu::SHELL_SEGMENT as usize * 16 + ORIGIN as usize;
    let used = [1, 3, 4].iter().any(|&v| bus.read_32(v * 4) == dos_iret());
    if !used || bus.boot.is_some() {
        return;
    }
    if bus.ram()[at..at + code.len()].iter().all(|&b| b == 0) {
        bus.load_bytes(at, &code);
    }
}

/// INT 10h with these registers.
pub(crate) fn video_call(cpu: &mut Cpu, ax: u16, bx: u16, cx: u16, dx: u16) {
    cpu.set_ax(ax);
    cpu.set_reg16(iced_x86::Register::BX, bx);
    cpu.set_cx(cx);
    cpu.set_dx(dx);
    crate::interrupts::int10::handle(cpu);
}

/// SHELL_COMMAND_BOP handler: queue the ASCIIZ line at DS:DX for the main
/// loop to dispatch.
pub fn handle_command_bop(cpu: &mut Cpu) {
    // Safety: Clear buffer so we don't repeat commands
    crate::keyboard::clear_keystrokes(&mut cpu.bus);
    cpu.con_pending_scan = None;

    // Read Command from DS:DX (set by the shell code): the typed
    // characters, code page 437 ones included, without control characters.
    let phys_addr = cpu.get_physical_addr(cpu.ds(), cpu.dx());
    let mut clean = Vec::new();
    for b in read_asciiz_bytes(&mut cpu.bus, phys_addr) {
        match b {
            0x08 => {
                clean.pop();
            }
            0x20..=0x7E | 0x80..=0xFF => clean.push(b),
            _ => {}
        }
    }
    let clean_cmd = dosstr::from_bytes(&clean);
    // The new date or time DATE or TIME asked for.
    if let Some(ShellWait::Line(purpose)) = cpu.shell_wait {
        cpu.shell_wait = None;
        crate::time_commands::line_entered(cpu, purpose, &clean_cmd);
        return;
    }
    cpu.shell_history.push(&clean_cmd);
    cpu.shell_completion = None;

    // Queue for Main Loop
    if !clean_cmd.is_empty() {
        cpu.pending_command = Some(clean_cmd);
    }
}

/// The DOS prompt for the current drive and directory, e.g. "D:\GAMES>".
pub fn prompt_string(disk: &DiskController) -> String {
    format!(
        "{}:\\{}>",
        drive_letter(disk.get_current_drive()),
        disk.get_current_directory()
    )
}

/// Print the prompt PROMPT sets (`render_prompt`), as the shell does
/// before a line is typed or a batch line runs. The registers stay as they
/// were.
pub fn show_prompt(cpu: &mut Cpu) {
    let text = render_prompt(cpu);
    // In a Windows virtual machine, on the machine's own screen, without
    // colours.
    if cpu.v86() && cpu.bus.guest_paging.is_some() {
        let plain: Vec<u8> = crate::cmdline::colors::prompt_runs(&text, 0x07, false).into_iter().flat_map(|(t, _)| t).collect();
        teletype(cpu, &plain);
        return;
    }
    crate::cmdline::colors::print_prompt(cpu, &text);
}

/// The prompt as the PROMPT variable has it ($P$G if it isn't set), with
/// its codes put in: $P the current drive and directory, $N the drive,
/// $G > $L < $B | $Q = $A & $C ( $F ), $D the date, $T the time, $V the
/// version, $_ a new line, $E Escape, $H a backspace and $$ a dollar sign.
/// An ANSI colour sequence after $E ($E[1;33m) colours what follows as
/// clink's prompts are coloured (`colors::print_prompt`).
pub fn render_prompt(cpu: &Cpu) -> Vec<u8> {
    let spec = dosstr::to_bytes(cpu.get_env("PROMPT").unwrap_or("$P$G"));
    let now = cpu.bus.cmos.now();
    let mut out = Vec::new();
    let mut codes = spec.iter();
    while let Some(&b) = codes.next() {
        if b != b'$' {
            out.push(b);
            continue;
        }
        let Some(code) = codes.next() else { break };
        match code.to_ascii_uppercase() {
            b'P' => out.extend(dosstr::to_bytes(prompt_string(&cpu.bus.disk).trim_end_matches('>'))),
            b'N' => out.push(drive_letter(cpu.bus.disk.get_current_drive()) as u8),
            b'G' => out.push(b'>'),
            b'L' => out.push(b'<'),
            b'B' => out.push(b'|'),
            b'Q' => out.push(b'='),
            b'A' => out.push(b'&'),
            b'C' => out.push(b'('),
            b'F' => out.push(b')'),
            b'$' => out.push(b'$'),
            b'_' => out.extend(b"\r\n"),
            b'E' => out.push(0x1B),
            b'H' => out.extend(b"\x08 \x08"),
            b'D' => out.extend(now.format("%a %m-%d-%Y").to_string().bytes()),
            b'T' => {
                use chrono::Timelike;
                let hundredths = now.nanosecond() / 10_000_000 % 100;
                out.extend(format!("{}.{:02}", now.format("%H:%M:%S"), hundredths).bytes());
            }
            b'V' => out.extend(format!("Rust-DOS Version {}", env!("CARGO_PKG_VERSION")).bytes()),
            _ => {}
        }
    }
    out
}

/// Print code page 437 text with INT 10h's teletype, at the cursor of the
/// page shown, as the shell's own code prints; the registers stay as they
/// were.
pub(crate) fn teletype(cpu: &mut Cpu, text: &[u8]) {
    // In a Windows virtual machine, on the machine's own screen.
    if cpu.v86() && cpu.bus.guest_paging.is_some() {
        crate::interrupts::teletype(cpu, text);
        return;
    }
    let saved = (cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx());
    let page = cpu.bus.read_8(0x0462) as u16;
    for &b in text {
        video_call(cpu, 0x0E00 | b as u16, page << 8, 0, 0);
    }
    let (ax, bx, cx, dx) = saved;
    cpu.set_ax(ax);
    cpu.set_reg16(iced_x86::Register::BX, bx);
    cpu.set_cx(cx);
    cpu.set_dx(dx);
}

/// The cursor of the page shown: (column, row).
fn cursor(cpu: &Cpu) -> (u8, u8) {
    let page = cpu.bus.read_8(0x0462) as usize;
    (cpu.bus.read_8(0x0450 + page * 2), cpu.bus.read_8(0x0451 + page * 2))
}

/// The shell's code at PROMPT_START (SERVICE_SHELL_PROMPT): the prompt,
/// unless ECHO is off or DATE or TIME ask for a line, and the line
/// buffer emptied (SI).
pub fn prompt(cpu: &mut Cpu) {
    cpu.set_si(0x0200);
    // The batch files have run: ECHO is as it was before them.
    cpu.batch.settle();
    cpu.shell_prompt_at = None;
    let reads_line =
        cpu.shell_wait.is_none() && cpu.pending_command.is_none() && !cpu.batch.is_active();
    if reads_line {
        // The prompt runs in the text mode: what `load_shell` left alone
        // for a batch file's next command, because DOS keeps the mode a
        // program ended in, comes back to it here, with a blank screen.
        if !cpu.prompt_text_mode() {
            video::bios::reset_for_shell(&mut cpu.bus);
            cpu.bus.vga.vram_text.fill(0);
            cpu.bus.text_mem_mut().as_chunks_mut::<2>().0.fill([0x20, 0x07]);
            cpu.bus.vga.mark_dirty_full();
        }
        prompt_break(cpu);
    }
    // RC left to run a command line, which has run: RC comes back, its
    // command line where the prompt would be.
    if reads_line && crate::rc_command::resume(cpu, None) {
        return;
    }
    if cpu.batch.echo && cpu.shell_wait.is_none() {
        cpu.shell_prompt_at = Some(cursor(cpu));
        show_prompt(cpu);
    }
    crate::cmdline::start(cpu);
}

/// What COMMAND.COM prints before it reads a command line at its prompt:
/// CR LF when a command line has run since the last one and ECHO is on
/// (the CRLF2 at COMMAND in MS-DOS 4.0's TCODE.ASM). So the output of
/// the command keeps its last line, whether it ended with CR LF (which
/// leaves an empty line before the prompt), with a CR alone or with
/// nothing. An empty line, a CLS, a batch file and a FOR whose last line
/// is empty print none. The batch files have ended (`Batch::settle`).
pub fn prompt_break(cpu: &mut Cpu) {
    let ran = std::mem::take(&mut cpu.batch.crlf.command_ran);
    // The shell reads a line: the empty batch line before doesn't count
    // for the echo of the next, and a reload of its transient part no
    // longer changes the end of a batch file.
    cpu.batch.crlf.null_line = false;
    *cpu.batch.crlf.reloaded = false;
    if ran && cpu.batch.echo && !cpu.batch.is_active() {
        teletype(cpu, b"\r\n");
    }
}

/// Show a batch line as COMMAND.COM does before it runs it: the CR LFs
/// before it (`BatchLine::breaks`), and with ECHO on the prompt and the
/// line, and CR LF (two with `BatchLine::break_after`).
pub fn echo_batch_line(cpu: &mut Cpu, line: &crate::batch::BatchLine) {
    for _ in 0..line.breaks {
        video::print_string(cpu, "\r\n");
    }
    if line.echo {
        show_prompt(cpu);
        video::print_string(cpu, &format!("{}\r\n", line.text));
    }
    if line.break_after {
        video::print_string(cpu, "\r\n");
    }
}

/// The paragraphs of MS-DOS 6.22's COMMAND.COM's transient part, which it
/// keeps at the end of conventional memory's free block while a program
/// runs: 94C6h to 9FC0h on a 639 KB machine, as a probe that read that
/// memory on MS-DOS 6.22 found.
pub const TRANSIENT_PARAGRAPHS: u16 = 0x0AFA;

/// What the shell writes where COMMAND.COM's transient part would be,
/// over and over.
const TRANSIENT_FILL: &[u8; 16] = b"rust-dos COMMAND";

/// Before the shell starts a program: put a stand-in for COMMAND.COM's
/// transient part at the end of the free block the program gets, where
/// MS-DOS keeps it (`CrLf::transient`). When the program has ended,
/// `transient_ended` sees whether the program wrote over it, as
/// COMMAND.COM's checksum of the part does. Nothing goes there when that
/// memory isn't free.
///
/// The stand-in ends a paragraph before the free block does: the EXE
/// loader gives a program that asks for all the memory all but the last
/// paragraph, which holds the MCB of an empty block (`load_exe`), where
/// MS-DOS gives it the whole block. That header is DOS's, not the
/// program's.
pub fn plant_transient(cpu: &mut Cpu) {
    *cpu.batch.crlf.transient = None;
    let end = crate::mcb::low_end(&cpu.bus);
    let Some(start) = end.checked_sub(TRANSIENT_PARAGRAPHS + 1) else {
        return;
    };
    let free = crate::mcb::walk(&mut cpu.bus).into_iter().any(|(seg, mcb)| {
        mcb.is_free() && seg < start && seg as u32 + 1 + mcb.size as u32 >= end as u32
    });
    if !free {
        return;
    }
    *cpu.batch.crlf.transient = Some(start);
    let len = TRANSIENT_PARAGRAPHS as usize * 16;
    let bytes: Vec<u8> = TRANSIENT_FILL.iter().copied().cycle().take(len).collect();
    cpu.bus.load_bytes(start as usize * 16, &bytes);
    cpu.bus.log_string(&format!("[MAIN] COMMAND.COM's transient part stands in at {:04X}", start));
}

/// The program the shell started has ended: COMMAND.COM reloads its
/// transient part if the program wrote over it (`plant_transient`).
pub fn transient_ended(cpu: &mut Cpu) {
    let Some(start) = cpu.batch.crlf.transient.take() else {
        return;
    };
    let at = start as usize * 16;
    let len = TRANSIENT_PARAGRAPHS as usize * 16;
    let kept = cpu.bus.ram().get(at..at + len).is_some_and(|bytes| {
        bytes.chunks(16).all(|chunk| chunk == TRANSIENT_FILL)
    });
    if !kept {
        *cpu.batch.crlf.reloaded = true;
        cpu.bus.log_string("[MAIN] The program wrote over COMMAND.COM's transient part: reloaded");
    }
}

/// What the shell waits for, outside of a typed line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShellWait {
    /// PAUSE: any key.
    #[default]
    Pause,
    /// CHOICE: one of its keys.
    Choice(Choice),
    /// DATE or TIME: a line with the new date or time, typed at the
    /// prompt's line editor without the prompt.
    Line(crate::time_commands::LinePurpose),
    /// MAKEIMG: Y or N, to make the image its arguments ask for.
    MakeImg(String),
    /// LAN HOST or LAN JOIN: the room joined, or the join failing, until
    /// a PIT tick; a key stops waiting.
    Lan { until: u64 },
    /// LAN LIST: the relay's rooms, likewise.
    LanList { until: u64 },
    /// MORE: any key, for the lines after a screenful.
    More(Vec<Vec<u8>>),
    /// EDIT: every key, until it ends.
    Edit(Box<crate::edit::Editor>),
    /// The BIOS's power-on self test, before DOS starts (`post`).
    Post(Box<crate::post::Post>),
    /// RC, Rat Commander: every key, until it ends or leaves to run a
    /// command line.
    Rc(Box<crate::rc_command::RcWait>),
    /// DIR /P: any key, for the lines after a screenful.
    Dir(crate::command::DirPages),
    /// A program from the prompt waiting for the almanac's settings
    /// (almanac.rs): its command line, its file, and the tick it waits
    /// until at most.
    Almanac { line: String, program: String, until: u64 },
    /// CONFIG -SET: the settings it asks for, as (section, key, value) of
    /// rust-dos's configuration, until the frontend takes them
    /// (`take_settings`), so the batch file's next line runs with them, and
    /// the tick it waits until at most, for a frontend that doesn't take
    /// them. They are the machine's while it waits, so a state saved then
    /// has them.
    Settings { requests: Vec<(String, String, String)>, until: u64 },
}

impl ShellWait {
    /// Whether it ends without a key too: at a time, or once what it waits
    /// for has happened.
    pub fn ends_by_itself(&self) -> bool {
        match self {
            ShellWait::Choice(choice) => choice.timeout.is_some(),
            ShellWait::Lan { .. }
            | ShellWait::LanList { .. }
            | ShellWait::Post(_)
            | ShellWait::Almanac { .. }
            | ShellWait::Settings { .. } => true,
            ShellWait::Pause
            | ShellWait::Line(_)
            | ShellWait::MakeImg(_)
            | ShellWait::More(_)
            | ShellWait::Edit(_)
            | ShellWait::Rc(_)
            | ShellWait::Dir(_) => false,
        }
    }
}

/// A CHOICE waiting for a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The keys it takes; the ERRORLEVEL is the position of the one
    /// pressed, from 1.
    pub keys: Vec<u8>,
    /// Whether 'y' and 'Y' are different keys (/S).
    pub case_sensitive: bool,
    /// The key it takes without one, and when (PIT ticks), for /T.
    pub timeout: Option<(u8, u64)>,
}

impl Choice {
    /// The position of `key` among the keys, if it is one of them.
    fn index(&self, key: u8) -> Option<usize> {
        self.keys.iter().position(|&k| if self.case_sensitive { k == key } else { k.eq_ignore_ascii_case(&key) })
    }
}

/// Have the shell wait for a key for PAUSE, CHOICE or MAKEIMG, from the command
/// that asks: its code goes to SHELL_WAIT, where the timers and interrupts
/// run on, and the key comes to `key_ready`. For a line (DATE, TIME) it
/// goes to the line editor, without the prompt, and the line to
/// `handle_command_bop`. Batch lines wait until then.
pub fn enter_wait(cpu: &mut Cpu, wait: ShellWait) {
    use crate::cpu::{SHELL_SEGMENT, SHELL_STACK};
    // A secondary COMMAND.COM waits in its own code (see command_com.rs).
    if cpu.secondary.is_none() {
        cpu.set_cs(SHELL_SEGMENT);
        cpu.set_ds(SHELL_SEGMENT);
        cpu.set_es(SHELL_SEGMENT);
        cpu.set_ss(SHELL_SEGMENT);
        cpu.set_sp(SHELL_STACK);
        cpu.set_ip(match wait {
            ShellWait::Line(_) => labels().prompt_start,
            _ => labels().shell_wait,
        });
    }
    cpu.shell_wait = Some(wait);
}

/// A key for what PAUSE, CHOICE or MAKEIMG waits for: Ctrl+C ends the
/// batch files, a key CHOICE doesn't take beeps and it waits on, and
/// MAKEIMG waits on for Y or N. EDIT takes every key, the scan code with
/// it (INT 16h AH=10h's). Whether the wait is over.
pub fn take_key(cpu: &mut Cpu, key: u16) -> bool {
    let Some(wait) = cpu.shell_wait.take() else { return true };
    if let ShellWait::Edit(editor) = wait {
        return match crate::edit::key(cpu, editor, key) {
            Some(editor) => {
                cpu.shell_wait = Some(ShellWait::Edit(editor));
                false
            }
            None => true,
        };
    }
    if let ShellWait::Rc(rc) = wait {
        return match crate::rc_command::key(cpu, rc, key) {
            Some(rc) => {
                cpu.shell_wait = Some(ShellWait::Rc(rc));
                false
            }
            None => true,
        };
    }
    if let ShellWait::Post(post) = wait {
        return match crate::post::key(cpu, post, key) {
            Some(post) => {
                cpu.shell_wait = Some(ShellWait::Post(post));
                false
            }
            None => true,
        };
    }
    // The others take the keys of the older keyboards (INT 16h AH=00h's),
    // as a character.
    if crate::interrupts::int16::is_enhanced(key) {
        cpu.shell_wait = Some(wait);
        return false;
    }
    let key = if key & 0xFF == 0xE0 && key >> 8 != 0 { 0 } else { key as u8 };
    if key == 0x03 {
        video::print_string(cpu, "^C\r\n");
        cpu.batch.clear();
        return true;
    }
    match wait {
        ShellWait::Pause => video::print_string(cpu, "\r\n"),
        ShellWait::More(lines) => {
            if let Some(rest) = crate::filter_commands::more_key(cpu, lines) {
                cpu.shell_wait = Some(ShellWait::More(rest));
                return false;
            }
        }
        ShellWait::Dir(pages) => {
            if let Some(rest) = crate::command::dir_key(cpu, pages) {
                cpu.shell_wait = Some(ShellWait::Dir(rest));
                return false;
            }
        }
        ShellWait::Line(_) => {}
        ShellWait::Lan { .. } => crate::lan_command::wait_ended(cpu, key),
        ShellWait::LanList { .. } => crate::lan_command::list_ended(cpu),
        ShellWait::MakeImg(args) => {
            if !crate::makeimg_command::answer(cpu, &args, key) {
                cpu.shell_wait = Some(ShellWait::MakeImg(args));
                return false;
            }
        }
        ShellWait::Edit(_) | ShellWait::Post(_) | ShellWait::Rc(_) => {}
        ShellWait::Almanac { .. } => {
            cpu.shell_wait = Some(wait);
            return crate::almanac::key(cpu, key);
        }
        // Only the settings taken end it; a key typed meanwhile was put
        // back for what runs next (`key_ready`).
        ShellWait::Settings { ref requests, until } => {
            if !settings_taken(cpu, requests, until) {
                cpu.shell_wait = Some(wait);
                return false;
            }
            // A frontend that doesn't take them won't later either.
            if !requests.is_empty() {
                cpu.bus.log_string("[CONFIG] CONFIG -SET: the settings weren't applied");
            }
        }
        ShellWait::Choice(choice) => match choice.index(key) {
            Some(i) => {
                video::print_string(cpu, &format!("{}\r\n", choice.keys[i] as char));
                cpu.errorlevel = i as u8 + 1;
            }
            None => {
                crate::audio::play_sdl_beep(&mut cpu.bus);
                cpu.shell_wait = Some(ShellWait::Choice(choice));
                return false;
            }
        },
    }
    true
}

/// What a built-in whose input is redirected (`<file`, a pipe) waits for
/// comes from `input` instead of the keyboard: PAUSE, CHOICE, MAKEIMG and
/// DIR /P take its characters as keys, DATE and TIME its lines. Once it
/// runs out they wait no longer, and the shell goes on to its prompt.
pub fn feed_wait(cpu: &mut Cpu, input: &[u8]) {
    let mut rest = input.split(|&b| b == 0x1A).next().unwrap_or_default();
    let mut fed = false;
    loop {
        match cpu.shell_wait.clone() {
            Some(
                ShellWait::Pause | ShellWait::Choice(_) | ShellWait::MakeImg(_) | ShellWait::Dir(_),
            ) => {
                let Some((&key, after)) = rest.split_first() else { break };
                rest = after;
                take_key(cpu, key as u16);
            }
            Some(ShellWait::Line(purpose)) => {
                if rest.is_empty() {
                    break;
                }
                let end = rest.iter().position(|&b| b == b'\n').map_or(rest.len(), |i| i + 1);
                let line = &rest[..end];
                rest = &rest[end..];
                cpu.shell_wait = None;
                feed_line(cpu, purpose, line);
            }
            _ => break,
        }
        fed = true;
    }
    // DIR /P goes on to its end, each pause taking the end of the input as
    // its key.
    while let Some(ShellWait::Dir(pages)) = cpu.shell_wait.clone() {
        cpu.shell_wait = crate::command::dir_key(cpu, pages).map(ShellWait::Dir);
        fed = true;
    }
    if matches!(cpu.shell_wait, Some(ShellWait::Pause | ShellWait::Choice(_) | ShellWait::MakeImg(_) | ShellWait::Line(_))) {
        cpu.shell_wait = None;
        fed = true;
    }
    // The top-level shell's code waits where `enter_wait` sent it.
    if fed && cpu.shell_wait.is_none() && cpu.secondary.is_none() {
        cpu.set_ip(labels().prompt_start);
    }
}

/// The line `line` of a redirected input answers a question of DATE's or
/// TIME's.
fn feed_line(cpu: &mut Cpu, purpose: crate::time_commands::LinePurpose, line: &[u8]) {
    let line = dosstr::from_bytes(line);
    video::print_string(cpu, "\r\n");
    crate::time_commands::line_entered(cpu, purpose, line.trim_end_matches(['\r', '\n']));
}

/// The same for a built-in of a COMMAND.COM whose own standard input is the
/// open file `sft`, from which it takes only what it needs. Our choices, as
/// no probe asked: that these commands read it, and that a key is taken in
/// place of what an empty pipe has yet to get.
pub fn feed_from_file(cpu: &mut Cpu, sft: u16) {
    let pipe = cpu.bus.disk.handle_device(sft) == Some(crate::disk::CharDevice::Pipe);
    let mut line = Vec::new();
    loop {
        let lines = match cpu.shell_wait {
            Some(
                ShellWait::Pause | ShellWait::Choice(_) | ShellWait::MakeImg(_) | ShellWait::Dir(_),
            ) => false,
            Some(ShellWait::Line(_)) => true,
            _ => return,
        };
        if pipe && line.is_empty() && !crate::win32::dosvm::standard::ready(cpu, sft) {
            return;
        }
        let read = crate::interrupts::int21::read_open_file(cpu, sft, 1).unwrap_or_default();
        let Some(&byte) = read.first().filter(|&&byte| byte != 0x1A) else {
            return feed_wait(cpu, &line);
        };
        if lines {
            line.push(byte);
            if byte == b'\n'
                && let Some(ShellWait::Line(purpose)) = cpu.shell_wait.take()
            {
                // A question whose answer isn't right is asked again.
                feed_line(cpu, purpose, &std::mem::take(&mut line));
            }
        } else {
            take_key(cpu, byte as u16);
        }
    }
}

/// The key a CHOICE takes once its time is up, if it is, and 0 once what
/// LAN or CONFIG -SET waits for happened.
pub fn timed_out_key(cpu: &Cpu) -> Option<u8> {
    match cpu.shell_wait {
        Some(ShellWait::Choice(Choice { timeout: Some((key, at)), .. })) if cpu.bus.clock.now_ticks() >= at => Some(key),
        Some(ShellWait::Lan { until }) if crate::lan_command::wait_over(cpu, until) => Some(0),
        Some(ShellWait::LanList { until }) if crate::lan_command::list_over(cpu, until) => Some(0),
        Some(ShellWait::Settings { ref requests, until })
            if settings_taken(cpu, requests, until) =>
        {
            Some(0)
        }
        _ => None,
    }
}

/// Whether CONFIG -SET waits no longer: the frontend took the settings it
/// asked for, or the time is up.
fn settings_taken(cpu: &Cpu, requests: &[(String, String, String)], until: u64) -> bool {
    requests.is_empty() || cpu.bus.clock.now_ticks() >= until
}

/// The settings a CONFIG -SET waiting in a batch file asks for, as
/// (section, key, value) of rust-dos's configuration, for the frontend to
/// apply; the batch file goes on once they are taken.
pub fn take_settings(cpu: &mut Cpu) -> Vec<(String, String, String)> {
    match &mut cpu.shell_wait {
        Some(ShellWait::Settings { requests, .. }) => std::mem::take(requests),
        _ => Vec::new(),
    }
}

/// Whether a CONFIG -SET waiting in a batch file asks for settings that
/// the frontend hasn't taken (`take_settings`).
pub fn settings_asked(cpu: &Cpu) -> bool {
    matches!(&cpu.shell_wait, Some(ShellWait::Settings { requests, .. }) if !requests.is_empty())
}

/// The shell's code at KEY_READY (SERVICE_SHELL_KEY_READY), with the key
/// PAUSE or CHOICE waited for in AX (`take_key`).
pub fn key_ready(cpu: &mut Cpu) {
    // A key that stops LAN waiting is typed at the prompt as well, and
    // one typed while CONFIG -SET waits is for what runs after it.
    if matches!(
        cpu.shell_wait,
        Some(ShellWait::Lan { .. } | ShellWait::LanList { .. } | ShellWait::Settings { .. })
    )
        && cpu.ax() != 0
        && cpu.ax() as u8 != 0x03
    {
        let key = cpu.ax();
        crate::keyboard::unget_keystroke(&mut cpu.bus, key);
    }
    if !take_key(cpu, cpu.ax()) {
        cpu.set_ip(labels().shell_wait);
    }
}

/// The shell's code on every tick while PAUSE or CHOICE waits
/// (SERVICE_SHELL_TICK): once a CHOICE's time is up, its default key is
/// handed over as if pressed.
pub fn tick(cpu: &mut Cpu) {
    // EDIT looks at the mouse, and may end on a click.
    if matches!(cpu.shell_wait, Some(ShellWait::Edit(_))) {
        if !crate::edit::tick(cpu) {
            cpu.set_ip(labels().prompt_start);
        }
        return;
    }
    if matches!(cpu.shell_wait, Some(ShellWait::Rc(_))) {
        if !crate::rc_command::tick(cpu) {
            cpu.set_ip(labels().prompt_start);
        }
        return;
    }
    if matches!(cpu.shell_wait, Some(ShellWait::Almanac { .. })) {
        if !crate::almanac::tick(cpu) {
            cpu.set_ip(labels().prompt_start);
        }
        return;
    }
    if matches!(cpu.shell_wait, Some(ShellWait::Post(_))) {
        if !crate::post::tick(cpu) {
            cpu.set_ip(labels().prompt_start);
        }
        return;
    }
    if let Some(key) = timed_out_key(cpu) {
        cpu.set_ax(key as u16);
        cpu.set_ip(labels().key_ready);
    }
}

/// While the shell waits in INT 16h for the next key of a line being
/// typed, batch lines came to run (the browser page's commands, a game
/// launched from the settings window): give up the line, take the prompt
/// back off the screen, and go on where they are dispatched, instead of
/// waiting for a key first. Called from INT 16h waiting for a key; false
/// if its caller isn't the shell at its prompt.
pub fn abandon_input(cpu: &mut Cpu) -> bool {
    use crate::cpu::SHELL_SEGMENT;
    if !cpu.dos_mode() || !cpu.batch.is_active() || cpu.shell_wait.is_some() || !cpu.process_stack.is_empty() {
        return false;
    }
    let frame = cpu.get_physical_addr(cpu.ss(), cpu.sp());
    if cpu.bus.read_16(frame + 2) != SHELL_SEGMENT || cpu.bus.read_16(frame) != labels().key_read {
        return false;
    }
    crate::cmdline::finish(cpu);
    erase_prompt(cpu);
    // The first line echoed takes the prompt's place, without the CR LF
    // that would leave its row empty.
    cpu.batch.crlf.null_line = true;
    cpu.set_sp(cpu.sp().wrapping_add(6));
    cpu.set_cs(SHELL_SEGMENT);
    cpu.set_ip(labels().after_trap);
    true
}

/// Take the prompt and the line after it back off the screen, the cursor
/// where the prompt began.
fn erase_prompt(cpu: &mut Cpu) {
    if let Some((col, row)) = cpu.shell_prompt_at.take() {
        let (end_col, end_row) = cursor(cpu);
        let cols = (cpu.bus.read_16(0x044A) as usize).max(1);
        let start = row as usize * cols + col as usize;
        let end = end_row as usize * cols + end_col as usize;
        let page = cpu.bus.read_8(0x0462) as u16;
        let at = |cpu: &mut Cpu| video_call(cpu, 0x0200, page << 8, 0, ((row as u16) << 8) | col as u16);
        at(cpu);
        for _ in start..end.max(start) {
            video_call(cpu, 0x0E20, page << 8, 0, 0);
        }
        at(cpu);
    }
}

/// A line from rust-dos itself (a game has ended, say) put above the
/// prompt: before the shell shows it, or over the one it waits at with
/// nothing typed, which is shown again under it for the drive and
/// directory as they are now. False, and nothing printed, when the shell
/// isn't at its prompt or something is typed there.
pub fn print_above_prompt(cpu: &mut Cpu, text: &str) -> bool {
    let waiting = cpu.shell_idle() && cpu.shell_wait.is_none() && !cpu.batch.is_active();
    let line = dosstr::to_bytes(&format!("{}\r\n", text));
    match cpu.line_editor.as_ref().map(|ed| ed.line.text.is_empty()) {
        _ if !waiting => false,
        None => {
            // A program's last line may not have ended.
            if cursor(cpu).0 != 0 {
                teletype(cpu, b"\r\n");
            }
            teletype(cpu, &line);
            true
        }
        Some(true) if cpu.shell_prompt_at.is_some() => {
            crate::cmdline::finish(cpu);
            erase_prompt(cpu);
            teletype(cpu, &line);
            cpu.shell_prompt_at = Some(cursor(cpu));
            show_prompt(cpu);
            crate::cmdline::start(cpu);
            true
        }
        Some(_) => false,
    }
}

crate::state_fields!(Choice { keys, case_sensitive, timeout });

impl crate::savestate::State for ShellWait {
    fn save(&self, w: &mut crate::savestate::Writer) {
        match self {
            ShellWait::Pause => 0u8.save(w),
            ShellWait::Choice(choice) => {
                1u8.save(w);
                choice.save(w);
            }
            ShellWait::Line(purpose) => {
                2u8.save(w);
                purpose.save(w);
            }
            ShellWait::MakeImg(args) => {
                3u8.save(w);
                args.save(w);
            }
            ShellWait::Lan { until } => {
                4u8.save(w);
                until.save(w);
            }
            ShellWait::LanList { until } => {
                5u8.save(w);
                until.save(w);
            }
            ShellWait::More(lines) => {
                6u8.save(w);
                lines.save(w);
            }
            ShellWait::Edit(editor) => {
                7u8.save(w);
                (**editor).save(w);
            }
            ShellWait::Post(post) => {
                8u8.save(w);
                (**post).save(w);
            }
            ShellWait::Rc(rc) => {
                9u8.save(w);
                (**rc).save(w);
            }
            ShellWait::Dir(pages) => {
                10u8.save(w);
                pages.save(w);
            }
            ShellWait::Almanac { line, program, until } => {
                11u8.save(w);
                line.save(w);
                program.save(w);
                until.save(w);
            }
            ShellWait::Settings { requests, until } => {
                12u8.save(w);
                requests.save(w);
                until.save(w);
            }
        }
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        let mut kind = 0u8;
        kind.load(r)?;
        *self = match kind {
            0 => ShellWait::Pause,
            1 => {
                let mut choice = Choice { keys: Vec::new(), case_sensitive: false, timeout: None };
                choice.load(r)?;
                ShellWait::Choice(choice)
            }
            2 => {
                let mut purpose = crate::time_commands::LinePurpose::Date;
                purpose.load(r)?;
                ShellWait::Line(purpose)
            }
            3 => {
                let mut args = String::new();
                args.load(r)?;
                ShellWait::MakeImg(args)
            }
            4 | 5 => {
                let mut until = 0u64;
                until.load(r)?;
                if kind == 4 { ShellWait::Lan { until } } else { ShellWait::LanList { until } }
            }
            6 => {
                let mut lines = Vec::new();
                lines.load(r)?;
                ShellWait::More(lines)
            }
            7 => {
                let mut editor = Box::<crate::edit::Editor>::default();
                (*editor).load(r)?;
                ShellWait::Edit(editor)
            }
            8 => {
                let mut post = Box::<crate::post::Post>::default();
                (*post).load(r)?;
                ShellWait::Post(post)
            }
            9 => {
                let mut rc = Box::<crate::rc_command::RcWait>::default();
                (*rc).load(r)?;
                ShellWait::Rc(rc)
            }
            10 => {
                let mut pages = crate::command::DirPages::default();
                pages.load(r)?;
                ShellWait::Dir(pages)
            }
            11 => {
                let (mut line, mut program, mut until) = (String::new(), String::new(), 0u64);
                line.load(r)?;
                program.load(r)?;
                until.load(r)?;
                ShellWait::Almanac { line, program, until }
            }
            12 => {
                let (mut requests, mut until) = (Vec::new(), 0u64);
                requests.load(r)?;
                until.load(r)?;
                ShellWait::Settings { requests, until }
            }
            _ => return Err(crate::savestate::StateError::Invalid("a wait of the shell it doesn't know".into())),
        };
        Ok(())
    }
}
