//! When a key reaches a program through INT 16h and INT 21h: once its IRQ 1
//! came and the program's own INT 09h handler passed it to the BIOS's,
//! which makes the keystroke (fixtures/probe-keystroke-irq1).

use rust_dos::config::DosVersion;
use rust_dos::cpu::{Cpu, CpuFlags, CpuState};
use rust_dos::exec::{self, NoHook};
use std::fs;
use std::path::PathBuf;

/// Where the program has its settings and leaves what it found.
const IMR: usize = 0x15A;
const OFF: usize = 0x15B;
const TAKES: usize = 0x15C;
const COUNT: usize = 0x15D;
const SEEN: u16 = 0x15E;
const FLAGS: u16 = 0x15F;
const RESULT: u16 = 0x161;
const CALLS: u16 = 0x163;

/// A call that reads or looks for a key: the interrupt and AH.
type Call = (u8, u8);
const POLLS: [Call; 4] = [(0x16, 0x01), (0x16, 0x11), (0x21, 0x06), (0x21, 0x0B)];
const READS: [Call; 5] = [
    (0x16, 0x00),
    (0x16, 0x10),
    (0x21, 0x01),
    (0x21, 0x07),
    (0x21, 0x08),
];

/// How the program calls: with IRQ 1 masked, with interrupts off, and with
/// an INT 09h handler that takes the key itself.
#[derive(Clone, Copy, Debug, Default)]
struct Setup {
    masked: bool,
    off: bool,
    takes: bool,
}

/// A program that hooks INT 09h with a handler that counts its runs, and
/// makes one call over and over.
struct Program {
    cpu: Box<Cpu>,
    call: Call,
}

impl Program {
    fn start(call: Call, setup: Setup) -> Self {
        Self::start_on(DosVersion::default(), call, setup)
    }

    fn start_on(version: DosVersion, call: Call, setup: Setup) -> Self {
        let Setup { masked, off, takes } = setup;
        let name = format!(
            "{:02X}{:02X}-{masked}-{off}-{takes}-{}",
            call.0, call.1, version.major
        );
        let base = PathBuf::from("target/test_keystroke_irq").join(name);
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        #[rustfmt::skip]
        let mut code = vec![
            0xB8, 0x09, 0x35, // MOV AX, 3509h
            0xCD, 0x21, // INT 21h
            0x89, 0x1E, 0x65, 0x01, // MOV [old], BX
            0x8C, 0x06, 0x67, 0x01, // MOV [old+2], ES
            0xBA, 0x3F, 0x01, // MOV DX, handler
            0xB8, 0x09, 0x25, // MOV AX, 2509h
            0xCD, 0x21, // INT 21h
            0xE4, 0x21, // IN AL, 21h
            0x0A, 0x06, 0x5A, 0x01, // OR AL, [IMR]
            0xE6, 0x21, // OUT 21h, AL
            0x80, 0x3E, 0x5B, 0x01, 0x00, // again: CMP BYTE [OFF], 0
            0x74, 0x01, // JE @f
            0xFA, // CLI
            0xB2, 0xFF, // @@: MOV DL, FFh
            0xB4, call.1, // MOV AH, call
            0xCD, call.0, // INT call
            0x9C, // PUSHF
            0x8F, 0x06, 0x5F, 0x01, // POP [FLAGS]
            0xA3, 0x61, 0x01, // MOV [RESULT], AX
            0xA0, 0x5D, 0x01, // MOV AL, [COUNT]
            0xA2, 0x5E, 0x01, // MOV [SEEN], AL
            0xFF, 0x06, 0x63, 0x01, // INC WORD [CALLS]
            0xEB, 0xDE, // JMP again
            0x2E, 0xFE, 0x06, 0x5D, 0x01, // handler: INC BYTE CS:[COUNT]
            0x2E, 0x80, 0x3E, 0x5C, 0x01, 0x00, // CMP BYTE CS:[TAKES], 0
            0x75, 0x05, // JNE take
            0x2E, 0xFF, 0x2E, 0x65, 0x01, // JMP FAR CS:[old]
            0x50, // take: PUSH AX
            0xE4, 0x60, // IN AL, 60h
            0xB0, 0x20, // MOV AL, 20h
            0xE6, 0x20, // OUT 20h, AL
            0x58, // POP AX
            0xCF, // IRET
        ];
        code.resize(0x69, 0);
        code[IMR - 0x100] = (masked as u8) << 1;
        code[OFF - 0x100] = off as u8;
        code[TAKES - 0x100] = takes as u8;
        fs::write(base.join("KEY.COM"), code).unwrap();
        let mut cpu = Cpu::new(base);
        cpu.bus.dos_version = version;
        cpu.load_shell();
        assert!(cpu.load_executable("KEY.COM", None));
        cpu.state = CpuState::Running;
        let mut program = Program { cpu, call };
        // Into the loop, or into the wait for a key.
        program.run(5_000);
        assert_eq!(program.byte(COUNT as u16), 0);
        if !masked {
            // A key before it, which types nothing. The keyboard sends the
            // next byte about 0.3 ms after this one was read, so the next
            // key's IRQ 1 comes that much after the key went down.
            rust_dos::keyboard::key_event(&mut program.cpu.bus, 0x2A, false, true, None);
            program.run(5_000);
            let count = program
                .cpu
                .get_physical_addr(program.cpu.current_psp, COUNT as u16);
            program.cpu.bus.write_8(count, 0);
        }
        program
    }

    /// Run `count` instructions, fewer where the program waits for a key.
    fn run(&mut self, count: u64) {
        let end = self.cpu.bus.clock.icount + count;
        self.cpu.bus.start_batch(end);
        exec::run_batch(&mut self.cpu, &mut NoHook, false);
    }

    fn byte(&self, at: u16) -> u8 {
        self.word(at) as u8
    }

    fn word(&self, at: u16) -> u16 {
        let cpu = &self.cpu;
        cpu.bus.read_16(cpu.get_physical_addr(cpu.current_psp, at))
    }

    /// The call made last returned a key.
    fn got_key(&self) -> bool {
        let clear = self.word(FLAGS) & CpuFlags::ZF.bits() as u16 == 0;
        self.word(CALLS) > 0
            && match self.call {
                (0x16, 0x01 | 0x11) | (0x21, 0x06) => clear,
                (0x21, 0x0B) => self.byte(RESULT) == 0xFF,
                _ => true,
            }
    }

    /// Run until a call has returned a key, for at most `steps`
    /// instructions. Only the call that just ended is looked at, once the
    /// program has stored all it found.
    fn returns_key(&mut self, steps: usize) -> bool {
        let mut calls = self.word(CALLS);
        (0..steps).any(|_| {
            self.run(1);
            let ended = self.word(CALLS) != calls;
            calls = self.word(CALLS);
            ended && self.got_key()
        })
    }

    /// Press the Space bar, and run until a call has returned it.
    fn press_space(&mut self, steps: usize) -> bool {
        rust_dos::keyboard::key_event(&mut self.cpu.bus, 0x39, false, true, None);
        self.returns_key(steps)
    }
}

/// Rebel Assault II, paused, waits for the Space in DOS with an INT 09h
/// handler that only passes the keys on, and then has the handler keep
/// them. DOS returned the Space before the handler ran, which then kept
/// it, and the game paused again (#3456).
#[test]
fn no_call_returns_a_key_before_the_programs_handler_ran() {
    for call in POLLS.into_iter().chain(READS) {
        let mut program = Program::start(call, Setup::default());
        assert!(program.press_space(10_000), "{call:02X?} returns the key");
        assert_eq!(
            program.byte(SEEN),
            1,
            "{call:02X?}: the handler's runs as it returned"
        );
    }
}

/// With interrupts off, INT 16h AH=01h and 11h let the key's IRQ 1 in by
/// returning with them on, and INT 21h lets it in before its function runs.
#[test]
fn a_program_that_looks_for_a_key_with_interrupts_off_gets_it() {
    for call in POLLS.into_iter().chain(READS) {
        let off = Setup {
            off: true,
            ..Setup::default()
        };
        let mut program = Program::start(call, off);
        assert!(program.press_space(10_000), "{call:02X?} returns the key");
        assert_eq!(
            program.byte(SEEN),
            1,
            "{call:02X?}: the handler's runs as it returned"
        );
        let on = program.word(FLAGS) & CpuFlags::IF.bits() as u16 != 0;
        assert_eq!(
            on,
            matches!(call, (0x16, 0x01 | 0x11)),
            "{call:02X?}: interrupts after it"
        );
    }
}

/// While IRQ 1 is masked no key comes. It waits in the keyboard controller
/// until the program lets IRQ 1 in again.
#[test]
fn a_masked_keyboard_interrupt_types_nothing_until_it_is_let_in() {
    for call in POLLS.into_iter().chain(READS) {
        let masked = Setup {
            masked: true,
            ..Setup::default()
        };
        let mut program = Program::start(call, masked);
        assert!(!program.press_space(10_000), "{call:02X?}: no key");
        assert_eq!(program.byte(COUNT as u16), 0);
        program.cpu.bus.io_write(0x21, 0);
        assert!(program.returns_key(10_000), "{call:02X?} returns the key");
        assert_eq!(program.byte(COUNT as u16), 1);
    }
}

/// A key held for long while IRQ 1 is masked types nothing either, however
/// often the keyboard repeats it.
#[test]
fn a_key_that_repeats_while_masked_types_nothing() {
    let masked = Setup {
        masked: true,
        ..Setup::default()
    };
    let mut program = Program::start((0x16, 0x01), masked);
    for _ in 0..100 {
        rust_dos::keyboard::deliver_key_down(&mut program.cpu.bus, 0x3920, false);
        assert!(!program.returns_key(100));
    }
}

/// A key that the program's handler keeps never reaches INT 16h or DOS,
/// not even before the handler has run.
#[test]
fn a_key_the_programs_handler_keeps_is_never_returned() {
    for call in POLLS {
        let takes = Setup {
            takes: true,
            ..Setup::default()
        };
        let mut program = Program::start(call, takes);
        assert!(!program.press_space(10_000), "{call:02X?}: no key");
        assert_eq!(program.byte(COUNT as u16), 1);
    }
}

/// INT 16h AH=00h and 10h return the caller's interrupt flag, except from
/// Windows 98's DOS, whose own INT 16h turns interrupts on.
#[test]
fn a_bios_read_turns_interrupts_on_from_windows_98s_dos_only() {
    for (version, on) in [((6, 22), false), ((7, 10), true)] {
        let version = DosVersion::new(version.0, version.1);
        for call in [(0x16, 0x00), (0x16, 0x10)] {
            let off = Setup {
                off: true,
                ..Setup::default()
            };
            let mut program = Program::start_on(version, call, off);
            assert!(program.press_space(10_000), "{call:02X?} returns the key");
            let flag = program.word(FLAGS) & CpuFlags::IF.bits() as u16 != 0;
            assert_eq!(flag, on, "{call:02X?} on DOS {}", version.major);
        }
    }
}
