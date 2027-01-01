//! DOS programs a Windows program starts: WinExec, INT 21h AX=4B00h,
//! CreateProcessA, ShellExecute and the C runtime's spawn functions of
//! a DOS program (an MZ file that is neither a PE file nor a Windows 3.1
//! program, a COM file, or a batch file, which COMMAND.COM /C runs), or
//! of a PIF, which names the DOS program it starts (pif.rs).
//!
//! Windows 98 runs such a program in a virtual DOS machine of its own:
//! its VMM gives the machine a copy of the first megabyte as DOS was
//! when Windows started, with its own vector table, DOS data and
//! conventional memory, and switches the processor between it and the
//! system's machine, in which the Windows programs run. WinExec returns
//! at once (33 or more), and CreateProcessA gives handles of a process
//! and a thread that are signaled when the DOS program ends, whose exit
//! code GetExitCodeProcess gives. The program runs full screen or in a
//! window, as its PIF (or _DEFAULT.PIF) says, and when it ends its
//! machine goes, with whatever it left in memory.
//!
//! On Windows 98 SE the DOS program runs beside the program that started
//! it, which goes on at once: CreateProcessA returns before the DOS
//! program has run, its exit code is STILL_ACTIVE until it ends, and
//! the caller can watch for what it writes as it runs. CREATE_SUSPENDED
//! holds no DOS program: it starts at once all the same, and
//! ResumeThread of its thread fails, giving FFFFFFFFh
//! (fixtures/probe-dos-child-suspended).
//!
//! The built-in Windows runs in one DOS process of the built-in DOS (the
//! one DOS started the first Windows program in), whose real mode it
//! still has: the real-mode code it calls for its programs (realmode.rs)
//! runs there. A DOS program starts there too, as that process's child:
//! the system calls DOS's EXEC in real mode, with the context it goes
//! on in kept in a real-mode frame (`Kind::Exec`), and the DOS program
//! runs full screen, in turns with the Windows threads. When it ends,
//! DOS goes back to the code that called EXEC, which returns to the
//! system (`ended`): the process and thread objects get its exit code,
//! the screen gets the desktop back, and the Windows programs go on.
//!
//! A Win32 program's DOS program waits (`State::waiting`), and the program
//! that started it goes on, until no Windows thread can run (`start_idle`,
//! from the idle loop): a wait, a Sleep of 1 ms or more, an empty message
//! queue or the end of the program's last thread lets it start, once the
//! other Windows threads wait too. A thread held while a CD drive reads for
//! it (`cd_speed`) is still in its call, and the DOS program waits for that
//! too. `START_DELAY` after CreateProcessA it starts all the same
//! (`start_due`), between two instructions of the thread that runs, so a
//! program that polls for it and never blocks sees it run and end. Once it
//! starts, it and the Windows threads take turns of `DOS_TURN` and
//! `WINDOWS_TURN`, 100 ms and 20 ms, which give each about the share of the
//! processor that Windows 98 SE's scheduler gave them (`turn_over`), and a
//! Windows thread whose timed wait ends gets it soon after (`wait_ended`):
//! a program that watches it as it runs sees its work come a part at a
//! time, and a DOS program can wait for a Windows program. The Windows
//! threads' turn ends early when none of them can run (`resume_idle`), so
//! an idle launcher costs the DOS program nothing. If the session's last
//! process ends first, the program starts then, and the session ends once
//! it has (`start_after_last_process`); one that runs goes on alone
//! (`resume_after_last_process`). Redguard's launcher ends so, with the
//! game started from a PIF. Crimson Skies' and Metal Gear Solid's setups
//! start a batch file that deletes the setup's own program, in a loop that
//! ends once the setup has ended and its file isn't in use.
//!
//! TerminateProcess of a Win32 program's DOS program stops it, whether it
//! waits to start (`terminate_waiting`) or runs (`terminate_running`):
//! its process is signaled with the code given, and DOS ends the
//! processes in its machine as at their own end. One that a console program
//! started in its own DOS box gets the code, and runs to its end all the
//! same, as on Windows 98 SE.
//!
//! A Win16 task's DOS program starts when the service that started it
//! returns, and the task goes on after it has ended, or once it starts a
//! Windows program (children.rs), having been told that the program
//! started. So a task that waits for the one it started (GetModuleUsage,
//! a loop looking for a file the program writes) finds it ended.
//!
//! The DOS program can start Windows programs itself (children.rs). While
//! it waits for a console program, the Windows threads have all the time.
//!
//! The DOS programs of several DOS boxes run at once, as on Windows 98 SE,
//! in turns (`rotate`), and `State::under` has those whose turn it isn't.
//! They share the first megabyte and the screen, so a DOS program starts
//! beside another only while that is in a text mode and in real mode, with
//! no EMS page mapped, and leaves it `ROOM_BESIDE` of conventional memory
//! (`fits_beside`); else it starts after the other's end. In one DOS box
//! one DOS program runs at a time, there as here: one that the console
//! program of another started runs while that waits (`is_last`), and a
//! second one that a console program starts begins after the first has
//! ended (`held_back`).
//!
//! That is what a full-screen DOS box does on Windows 98, but for the
//! Windows programs, which go on running there behind it. It shares
//! DOS's drives with the Windows programs, so what the DOS program
//! writes is there for them, and starts in the current directories of
//! the program that started it (directories.rs).
//!
//! The first megabyte stays shared, as do DOS's files and its memory
//! blocks: the DOS program is a child of the session's DOS process. What
//! Windows 98 keeps for each virtual machine as instance data is switched
//! at each turn (`Instance`): the vector table, DOS's current PSP, drive
//! and directories, its memory strategy and upper memory link, the PICs'
//! masks, the timer's rate, the mouse driver's event handler, and the
//! FPU and SSE registers (`Machine`); with the processor's registers and
//! mode, and the disk transfer address, for the DOS program
//! (`Processor`). There is no window for the program and no first megabyte
//! of its own. The parts the DOS
//! program can leave behind are put back when it ends, as they were
//! before it started (on Windows 98 the DOS machine has its own).
//! Its memory and files are freed by DOS when it ends, and the screen
//! is the desktop again, in its mode, with the mouse's range over it
//! (`ddraw::after_dos_program`). In the Windows threads' turns the DOS
//! program keeps the screen: the desktop and the cursor wait for its end,
//! and DirectDraw's and Glide's mode sets fail (`windows_turn`), while
//! ChangeDisplaySettings changes only the desktop's settings, as it does
//! whenever the desktop isn't shown. GDI draws into the
//! desktop's video memory, which the text and VGA modes leave alone, or
//! into a copy of it while the program shows a VESA mode of its own
//! (`screen_copy`). A Win32 program's DOS program
//! takes the foreground as it starts, as its window does on Windows 98
//! SE, and gives it back as it ends (`user32::input::dos_program_starts`).

use super::directories::{self, Directories};
use super::realmode::{self, Frame, Kind};
use super::{Context, EAX, EBX, EDX, ESP, ROM_SEG, object};
use crate::cpu::{Cpu, CpuFlags};
use crate::instructions::fpu::control;

pub(crate) mod children;
pub(crate) mod standard;

/// The block of conventional memory the start needs, in the DOS
/// process's memory: EXEC's parameter block, its two FCBs, the command
/// tail, the program's path, a stack and the environment, at these offsets.
/// EXEC is called on that stack and returns on it when the program ends, so
/// however many DOS programs have started, each has its own.
const PARAMS: u16 = 0x0000;
const FCB1: u16 = 0x0010;
const FCB2: u16 = 0x0020;
const TAIL: u16 = 0x0030;
const PATH: u16 = 0x00B0;
const STACK: u16 = 0x0130;
const ENVIRONMENT: u16 = 0x0330;

/// The longest command tail DOS takes, without its length and CR.
const MAX_TAIL: usize = 126;
/// The longest path EXEC takes, with its NUL.
const MAX_PATH: usize = (STACK - PATH) as usize;

/// The command interpreter that runs a batch file.
const COMMAND_COM: &str = "Z:\\COMMAND.COM";

/// The real-mode vector table's size, which the program gets back as it
/// was.
const VECTORS: usize = 0x400;

/// The W32 section's version that added the DOS program a Windows
/// program started.
pub const DOSVM_SAVED: u16 = 85;
/// The W32 section's version that added the folder it starts in.
pub const DOSVM_DIRECTORY: u16 = 86;
/// The W32 section's version that added its PIF's DPMI memory.
pub const DOSVM_DPMI: u16 = 106;

/// A DOS program a Windows program started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    /// Its path, as the log names it.
    path: String,
    /// The objects of its process and thread, which the session holds.
    process: u32,
    thread: u32,
    /// The segment of the block of conventional memory with what EXEC
    /// is given.
    block: u16,
    /// The real-mode vector table before it started.
    vectors: Vec<u8>,
    /// Whether the desktop was on the screen.
    desktop: bool,
    /// DOS's current PSP before it started.
    psp: u16,
    /// Until it starts, those of the program that started it, which it
    /// starts with (`spawn`); then DOS's current drive and directories
    /// before it started, which DOS gets back when it ends.
    directories: Directories,
    /// The rest of the machine before it started.
    machine: Machine,
    /// The folder it starts in, a full path: its PIF's working folder,
    /// CreateProcessA's lpCurrentDirectory, or the current folder of
    /// its caller. ShellExecute has put back its own by the time the
    /// program starts (`start_pending`).
    directory: crate::savestate::Since<DOSVM_DIRECTORY, String>,
    /// The bytes of the Windows programs' memory pool lent to the XMS
    /// pool while it runs (`memory::Pool::lend`).
    lent: crate::savestate::Since<DOSVM_DIRECTORY, u32>,
    /// The DPMI memory its PIF gives its DOS machine, in KB: 0 for Auto,
    /// and for a program started without a PIF (`dpmi_limit`).
    dpmi_kb: crate::savestate::Since<DOSVM_DPMI, u32>,
    /// When it starts if a Windows thread can still run then, by the
    /// clock's microseconds (`START_DELAY`).
    due: crate::savestate::Since<DOSVM_WAITING, u64>,
    /// Whether a Win16 task started it, so that it starts as the service
    /// that did returns (`start_pending`).
    from_task: crate::savestate::Since<DOSVM_WAITING, bool>,
    /// Its thread's suspend count, which SuspendThread and ResumeThread
    /// keep as on Windows 98 SE, where ResumeThread at 0 gives -1 and
    /// SuspendThread then ResumeThread give 0 and 1. What a count above
    /// 0 does to the program isn't known (#4218): it runs all the same.
    suspended: crate::savestate::Since<DOSVM_WAITING, u32>,
    /// The input queue that had the foreground when it was started, and
    /// that queue's active window, which have it again when it ends
    /// (`user32::input::dos_program_starts`); zeros for none.
    foreground: crate::savestate::Since<DOSVM_WAITING, u32>,
    foreground_window: crate::savestate::Since<DOSVM_WAITING, u32>,
    /// The Windows programs' disk transfer address while the DOS program
    /// has its turn, which they get back in theirs (`to_windows`): a
    /// VWIN32 FindFirst of theirs writes there, not into the DOS
    /// program's.
    dta: crate::savestate::Since<DOSVM_TURNS, (u16, u16)>,
    /// The stack pointer its EXEC was called with, if that was on the
    /// host's stack (`realmode::host_stack`), as in states saved before
    /// each had its own (`STACK`): the frame of that INT 21h, which DOS
    /// returns through when the program ends, is just below it. Else 0.
    exec_sp: crate::savestate::Since<DOSVM_TURNS, u16>,
    /// Whether `exec_sp` was moved below the registers DOS's EXEC saved,
    /// which happens once, at the first of the Windows threads' turns:
    /// their own calls' saves come after.
    exec_saved: crate::savestate::Since<DOSVM_TURNS, bool>,
    /// The Windows programs it started (children.rs).
    children: crate::savestate::Since<{ children::CHILDREN_SAVED }, children::Children>,
    /// The process id of the DOS program whose DOS box it runs in, started
    /// by a console program there; 0 in a DOS box of its own.
    dos_box: crate::savestate::Since<{ children::CHILDREN_SAVED }, u32>,
    /// The process id of the console program that started it in its own
    /// console, or 0.
    creator: crate::savestate::Since<{ children::CHILDREN_SAVED }, u32>,
    /// The console of the console program that started it, in which it runs,
    /// held until it ends.
    console: crate::savestate::Since<{ children::CHILDREN_SAVED }, Option<u32>>,
    /// The PSP of the program that its EXEC started, by which its DOS
    /// processes are told from those of other DOS programs
    /// (`end_processes`). 0 until EXEC has loaded that.
    child: crate::savestate::Since<{ children::CHILDREN_SAVED }, u16>,
    /// The entries in DOS's file table that it gets as handles 0 to 2, held
    /// until EXEC has loaded it (standard.rs).
    std: crate::savestate::Since<{ children::CHILDREN_SAVED }, Vec<Option<u16>>>,
    /// TerminateProcess ended its DOS box, with this exit code, while a DOS
    /// program that a console program there started ran: it ends once that
    /// has (`terminate_running`).
    ends: crate::savestate::Since<{ children::CHILDREN_SAVED }, Option<u32>>,
}

/// What of the machine a DOS program can change that Windows 98 keeps
/// apart for each virtual machine, which its VMM and virtual devices
/// switch with it: the Windows programs find it as it was when the
/// program ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Machine {
    /// The FPU's registers (FSAVE's image), and the XMM registers and
    /// MXCSR on a processor with SSE: the calling thread's, which the
    /// DOS program shares the processor with.
    fpu: Vec<u8>,
    sse: Option<([u128; 8], u32)>,
    /// The masks of the master and the slave PIC.
    pic: (u8, u8),
    /// The timer's channel 0: its mode and count, IRQ 0's rate.
    pit: (u8, u32),
    /// The mouse driver's event handler (INT 33h AX=000Ch): its mask,
    /// segment and offset. One the program leaves points into memory
    /// that is freed when it ends.
    mouse: (u16, u16, u16),
    /// DOS's memory strategy (INT 21h AX=5801h) and whether upper memory
    /// is linked (AX=5803h).
    memory: (u16, bool),
}

impl Machine {
    fn now(cpu: &Cpu) -> Machine {
        let bus = &cpu.bus;
        let mouse = &bus.mouse;
        Machine {
            fpu: control::save_image(cpu).to_vec(),
            sse: cpu.model.has_sse().then_some((cpu.sse.xmm, cpu.sse.mxcsr)),
            pic: (bus.pic.master.imr, bus.pic.slave.imr),
            pit: (bus.pit0.mode(), bus.pit0.reload()),
            mouse: (mouse.callback_mask, mouse.callback_cs, mouse.callback_ip),
            memory: (cpu.alloc_strategy, bus.umb.is_some_and(|u| u.linked)),
        }
    }

    /// Put the machine back as it was, as the DOS program ends: the mouse
    /// events that wait for the program's handler are dropped, and a call
    /// of it that never returned is forgotten. The keyboard and its
    /// interrupt are on again at the keyboard controller, whose command
    /// byte the program may have left otherwise: a console's line and the
    /// next DOS program get a key only once its IRQ 1 came.
    fn put_back(self, cpu: &mut Cpu) {
        self.put(cpu);
        cpu.bus.kbc.enable_keyboard();
        cpu.bus.sync_keyboard_irq();
        cpu.bus.mouse.pending_callback_events = 0;
        crate::mouse::clear_callback_busy(&mut cpu.bus);
    }

    /// Give a side the machine it had at the end of its last turn. The
    /// mouse events that wait for a handler, and a call of the handler
    /// that runs, stay as they are: a click in the Windows threads' turn
    /// reaches the DOS program's handler in its next turn, and a turn
    /// that ended inside the handler goes on there, with no second call
    /// of it begun in the meantime.
    fn put(self, cpu: &mut Cpu) {
        if let Ok(image) = <[u8; 108]>::try_from(self.fpu.as_slice()) {
            control::load_image(cpu, &image);
        }
        if let Some((xmm, mxcsr)) = self.sse {
            cpu.sse.xmm = xmm;
            cpu.sse.mxcsr = mxcsr;
        }
        let bus = &mut cpu.bus;
        (bus.pic.master.imr, bus.pic.slave.imr) = self.pic;
        bus.refresh_irq();
        // A new rate, set as the BIOS sets one: the control word, then
        // the count's low and high byte (0 for 65536).
        let (mode, count) = self.pit;
        if (bus.pit0.mode(), bus.pit0.reload()) != self.pit {
            let [low, high] = (count as u16).to_le_bytes();
            bus.io_write(0x43, 0x30 | mode << 1);
            bus.io_write(0x40, low);
            bus.io_write(0x40, high);
        }
        let mouse = &mut bus.mouse;
        (mouse.callback_mask, mouse.callback_cs, mouse.callback_ip) = self.mouse;
        let (strategy, linked) = self.memory;
        cpu.alloc_strategy = strategy;
        super::dos(cpu, |cpu| crate::mcb::link_upper(&mut cpu.bus, linked));
    }
}

/// What a DOS program's machine and the Windows programs' keep apart, as
/// Windows 98 keeps "instance data" for each virtual machine: the
/// real-mode vector table, DOS's current PSP and directories, the rest
/// of the machine (`Machine`), and the memory of the Windows programs'
/// pool lent to the DOS program. `park` takes the Windows programs' as a
/// DOS program starts, in two parts: the vector table and the lent
/// memory first, before the screen's text mode changes INT 43h, and the
/// rest (`park_rest`) once the screen and the foreground are handed
/// over. `resume` gives it back as it ends. A session keeps it in its
/// own fields (`Session::park`), which its saved states hold as before.
#[derive(Debug, Default)]
struct Instance {
    vectors: Vec<u8>,
    psp: u16,
    directories: Directories,
    machine: Machine,
    /// The bytes of the Windows programs' memory pool lent to the XMS
    /// pool (`memory::Pool::lend`).
    lent: u32,
}

impl Instance {
    /// The first part of the Windows programs' instance data, kept as a
    /// DOS program is about to start: the vector table, and the memory
    /// they can do without, which is lent to its DPMI and XMS memory.
    fn park(cpu: &mut Cpu) -> Instance {
        let mut vectors = vec![0u8; VECTORS];
        super::dos(cpu, |cpu| cpu.bus.guest_read_bytes(0, &mut vectors));
        // Pages of theirs moved for the lent memory, so the translations
        // the TLB has of them are stale.
        let lent = super::memory::Pool::lend(&mut cpu.bus);
        if std::mem::take(&mut cpu.bus.win32.tlb_stale) {
            cpu.tlb.flush();
        }
        Instance {
            vectors,
            lent,
            ..Instance::default()
        }
    }

    /// The rest of the Windows programs' instance data (`park`).
    fn park_rest(&mut self, cpu: &Cpu) {
        self.psp = cpu.current_psp;
        self.directories = Directories::now(cpu);
        self.machine = Machine::now(cpu);
    }

    /// The Windows programs' instance data back, as the DOS program
    /// ended: whether the lent memory came back whole.
    fn resume(self, cpu: &mut Cpu) -> bool {
        super::dos(cpu, |cpu| cpu.bus.guest_write_bytes(0, &self.vectors));
        cpu.current_psp = self.psp;
        directories::put_back(cpu, self.directories);
        self.machine.put_back(cpu);
        super::memory::Pool::take_back(&mut cpu.bus, self.lent)
    }
}

impl Instance {
    /// The instance data the machine has now, but the lent memory, which
    /// stays lent until the DOS program ends: what a side has at the end
    /// of its turn.
    fn now(cpu: &mut Cpu) -> Instance {
        let mut vectors = vec![0u8; VECTORS];
        super::dos(cpu, |cpu| cpu.bus.guest_read_bytes(0, &mut vectors));
        let mut instance = Instance {
            vectors,
            ..Instance::default()
        };
        instance.park_rest(cpu);
        instance
    }

    /// Give a side the instance data it had at the end of its last turn.
    fn put(self, cpu: &mut Cpu) {
        super::dos(cpu, |cpu| cpu.bus.guest_write_bytes(0, &self.vectors));
        cpu.current_psp = self.psp;
        directories::put_back(cpu, self.directories);
        self.machine.put(cpu);
    }
}

impl Session {
    /// Keep the Windows programs' instance data in the session.
    fn park(&mut self, instance: Instance) {
        self.vectors = instance.vectors;
        self.psp = instance.psp;
        self.directories = instance.directories;
        self.machine = instance.machine;
        *self.lent = instance.lent;
    }

    /// The Windows programs' instance data the session kept.
    fn parked(&mut self) -> Instance {
        Instance {
            vectors: std::mem::take(&mut self.vectors),
            psp: self.psp,
            directories: std::mem::take(&mut self.directories),
            machine: std::mem::take(&mut self.machine),
            lent: *self.lent,
        }
    }

    /// Keep the Windows programs' instance data at the end of their turn,
    /// the lent memory as it is.
    fn park_turn(&mut self, instance: Instance) {
        self.vectors = instance.vectors;
        self.psp = instance.psp;
        self.directories = instance.directories;
        self.machine = instance.machine;
    }
}

/// The W32 section's version that added the turns of the DOS program and
/// the Windows threads (`State::parked`).
pub const DOSVM_TURNS: u16 = 201;

/// How long the DOS program runs before the Windows threads get the
/// processor, and how long they then have it, in microseconds. On
/// Windows 98 SE a thread that never blocks, beside a DOS program that
/// never does either, ran a median 20 ms between stops and lost 81% and
/// 88% of its time, and the DOS program made 84% and 93% of the loop
/// passes in the fastest tick it made while the thread only waited
/// (fixtures/probe-dos-child-suspended, `dosturn.c`, cases T and S
/// against B). The stops themselves varied from 5 to 495 ms, by a rule we
/// don't know; 100 ms gives the DOS program 83%, inside that range.
const DOS_TURN: u64 = 100_000;
/// How soon the DOS program's turn ends after a Windows thread's timed
/// wait ends in it (`wait_ended`), and how long the turn lasts at the
/// least. Our choice: a Sleep(10) beside a DOS program that never blocks
/// took 11 to 145 ms on Windows 98 SE, a median 19.9 ms (case U), which
/// these give, but not 98 SE's shortest: a turn shorter than 20 ms would
/// restart a DOS program's own timer before it ticks (#4491). Nothing
/// yet shows how other waits fare (#4503).
const WAKE_DELAY: u64 = 10_000;
const MIN_DOS_TURN: u64 = 20_000;
const WINDOWS_TURN: u64 = 20_000;

/// How long after a moment at which a turn couldn't end (the DOS program
/// in the BIOS's code, in an interrupt's handler, a Windows thread in the
/// system's code) it tries again.
const TURN_RETRY: u64 = 1_000;

/// The processor as the DOS program had it at the end of its turn: its
/// registers and the mode it ran in, real, virtual-8086 or a DPMI
/// client's protected mode, with the tables of that mode, and what the
/// BIOS's and DOS's services in Rust keep of a call that waits. The FPU
/// and SSE registers are in the instance data (`Machine`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Processor {
    gpr: [u32; 8],
    eip: u32,
    flags: u32,
    seg: [crate::cpu::SegCache; 6],
    cr: [u32; 4],
    gdtr: crate::cpu::DescTable,
    idtr: crate::cpu::DescTable,
    ldtr: crate::cpu::SegCache,
    tr: crate::cpu::SegCache,
    cpl: u8,
    halted: bool,
    idle: bool,
    hle_retry: bool,
    bios_wait_until: Option<u64>,
    a20: bool,
    /// DOS's disk transfer address.
    dta: (u16, u16),
}

impl Default for Processor {
    fn default() -> Processor {
        let table = crate::cpu::DescTable { base: 0, limit: 0 };
        let seg = crate::cpu::SegCache::real(0);
        Processor {
            gpr: [0; 8],
            eip: 0,
            flags: 0,
            seg: [seg; 6],
            cr: [0; 4],
            gdtr: table,
            idtr: table,
            ldtr: seg,
            tr: seg,
            cpl: 0,
            halted: false,
            idle: false,
            hle_retry: false,
            bios_wait_until: None,
            a20: false,
            dta: (0, 0),
        }
    }
}

impl Processor {
    fn now(cpu: &mut Cpu) -> Processor {
        let regs = cpu.snapshot();
        Processor {
            gpr: regs.gpr,
            eip: regs.eip,
            flags: regs.flags.bits(),
            seg: regs.seg,
            cr: [cpu.cr0, cpu.cr2, cpu.cr3, cpu.cr4],
            gdtr: cpu.gdtr,
            idtr: cpu.idtr,
            ldtr: cpu.ldtr,
            tr: cpu.tr,
            cpl: cpu.cpl,
            halted: cpu.state == crate::cpu::CpuState::Halted,
            idle: std::mem::take(&mut cpu.idle),
            hle_retry: std::mem::take(&mut cpu.hle_retry),
            bios_wait_until: cpu.bios_wait_until.take(),
            a20: cpu.bus.a20(),
            dta: (cpu.bus.dta_segment, cpu.bus.dta_offset),
        }
    }

    /// Give the DOS program the processor as it left it.
    fn put(self, cpu: &mut Cpu) {
        let pe = self.cr[0] & crate::cpu::CR0_PE != 0;
        if pe != cpu.pe() {
            cpu.note_mode_switch(pe);
        }
        [cpu.cr0, cpu.cr2, cpu.cr3, cpu.cr4] = self.cr;
        cpu.tlb.flush();
        (cpu.gdtr, cpu.idtr, cpu.ldtr, cpu.tr) = (self.gdtr, self.idtr, self.ldtr, self.tr);
        cpu.cpl = self.cpl;
        cpu.restore(&crate::cpu::CpuSnapshot {
            gpr: self.gpr,
            eip: self.eip,
            flags: CpuFlags::from_bits_retain(self.flags),
            seg: self.seg,
        });
        if self.halted {
            cpu.state = crate::cpu::CpuState::Halted;
        }
        cpu.idle = self.idle;
        cpu.hle_retry = self.hle_retry;
        cpu.bios_wait_until = self.bios_wait_until;
        cpu.bus.set_a20(self.a20);
        (cpu.bus.dta_segment, cpu.bus.dta_offset) = self.dta;
        cpu.bus.refresh_irq();
    }
}

/// The DOS program while the Windows threads have their turn: its
/// processor, the real-mode frames of the system (its EXEC's, under which
/// it runs) and its instance data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Turn {
    processor: Processor,
    frames: Vec<Frame>,
    vectors: Vec<u8>,
    psp: u16,
    directories: Directories,
    machine: Machine,
    /// The exit code that INT 21h AH=4Dh gives, which each DOS machine has
    /// of its own.
    child_exit: crate::savestate::Since<{ children::CHILDREN_SAVED }, u16>,
    /// What was typed for its console reads.
    typed: crate::savestate::Since<{ children::CHILDREN_SAVED }, Typed>,
}

/// What DOS's console input keeps between its calls: the line being typed,
/// the rest of one that was read in part, and an extended key's scan code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Typed {
    line: Option<crate::interrupts::int21::ConLine>,
    pending: std::collections::VecDeque<u8>,
    scan: Option<u8>,
}

impl Typed {
    fn take(cpu: &mut Cpu) -> Typed {
        Typed {
            line: cpu.con_line.take(),
            pending: std::mem::take(&mut cpu.con_pending),
            scan: cpu.con_pending_scan.take(),
        }
    }

    fn put(self, cpu: &mut Cpu) {
        cpu.con_line = self.line;
        cpu.con_pending = self.pending;
        cpu.con_pending_scan = self.scan;
    }
}

/// The W32 section's version that added the DOS programs that wait for
/// the Windows programs to block (`State::waiting`).
pub const DOSVM_WAITING: u16 = 198;

/// How long after CreateProcessA a DOS program starts while the Windows
/// threads go on without a pause, in microseconds. It is our choice. On
/// Windows 98 SE the program runs beside them at once, and its first file
/// was there after 64 to 425 ms (fixtures/probe-dos-child-suspended).
/// Here the Windows programs stand still once it runs, so a setup that
/// starts a batch file to delete the setup's own program has to have
/// ended by then, and a longer delay only has a program that polls wait
/// longer.
const START_DELAY: u64 = 1_000_000;

/// The conventional memory that a DOS program gets at the least when it
/// starts beside another (`fits_beside`), in paragraphs: 256 KB, our
/// choice. On Windows 98 SE each has a first megabyte of its own.
const ROOM_BESIDE: u16 = 0x4000;

/// How long after a moment at which it couldn't start, with the system's
/// or real-mode code running, a DOS program that is due tries again.
const START_RETRY: u64 = 5_000;

/// The DOS program waiting for the service that started it to return,
/// those that wait for no Windows thread to be able to run or for their
/// time, in the order they were started, and the one running.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pending: Option<Session>,
    waiting: crate::savestate::Since<DOSVM_WAITING, Vec<Session>>,
    running: Option<Session>,
    /// The input queue that a DOS program took the foreground from and
    /// whose window hasn't been restored since (`deactivated_by_dos`).
    took: crate::savestate::Since<DOSVM_WAITING, u32>,
    /// The DOS program running, while the Windows threads have their turn
    /// (`to_windows`).
    parked: crate::savestate::Since<DOSVM_TURNS, Option<Turn>>,
    /// When the turn of the side that has the processor ends, by the
    /// clock's microseconds; 0 for no turns.
    turn_due: crate::savestate::Since<DOSVM_TURNS, u64>,
    /// When the DOS program's turn began, by the clock's microseconds
    /// (`MIN_DOS_TURN`).
    turn_began: crate::savestate::Since<DOSVM_TURNS, u64>,
    /// The desktop's video memory, which GDI draws into in the Windows
    /// threads' turns while the DOS program shows a VESA mode of its own
    /// in the real one (`screen_copy`).
    screen: crate::savestate::Since<DOSVM_TURNS, Vec<u8>>,
    /// A Windows program asked for the desktop in its turn: it comes
    /// when the DOS program ends.
    desktop_wanted: crate::savestate::Since<DOSVM_TURNS, bool>,
    /// The other DOS programs that have started: those that wait for a
    /// Windows program they started (children.rs), and those that take
    /// turns with the one running (`rotate`), the one whose turn is
    /// longest ago first.
    under: crate::savestate::Since<{ children::CHILDREN_SAVED }, Vec<(Session, Turn)>>,
    /// The system's environment, which a DOS box and a Win16 task's Win16
    /// program get (`system_environment`): the first program's. Empty in a
    /// state from before CHILDREN_SAVED.
    environment: crate::savestate::Since<{ children::CHILDREN_SAVED }, Vec<String>>,
    /// The pipes that DOS programs have as standard handles: the entry in
    /// DOS's file table, and the object, which it holds (standard.rs).
    pipes: crate::savestate::Since<{ children::CHILDREN_SAVED }, Vec<(u16, u32)>>,
    /// What was typed for the Windows programs' console reads, in the DOS
    /// program's turn.
    typed: crate::savestate::Since<{ children::CHILDREN_SAVED }, Typed>,
}

/// Windows has started, and `environment` is the system's.
pub fn set_system_environment(cpu: &mut Cpu, environment: &[String]) {
    *cpu.bus.win32.dosvm.environment = environment.to_vec();
}

/// The system's environment, or `given` in a session that doesn't know it.
pub fn system_environment<'a>(win32: &'a super::Win32, given: &'a [String]) -> &'a [String] {
    match win32.dosvm.environment.as_slice() {
        [] => given,
        system => system,
    }
}

/// Whether the Windows threads have their turn while a DOS program runs.
/// While that has the screen (`children::keeps_screen`), the desktop
/// waits for its end (`paint::ensure_desktop`), and the adapter's mode
/// sets fail (`screen::set_mode_at`).
#[inline]
pub fn windows_turn(win32: &super::Win32) -> bool {
    win32.dosvm.parked.is_some()
}

/// Whether the DOS program running has the processor.
pub fn dos_turn(win32: &super::Win32) -> bool {
    running(win32) && !windows_turn(win32)
}

/// A Windows program asked for the desktop in the Windows threads' turn
/// (`windows_turn`): it comes when the DOS program ends.
pub fn want_desktop(win32: &mut super::Win32) {
    *win32.dosvm.desktop_wanted = true;
}

/// The copy of the desktop's video memory that GDI draws into in the
/// Windows threads' turn, while the DOS program shows a VESA mode of its
/// own, which has the same memory. None otherwise: the text and VGA
/// modes have memory of their own.
#[inline]
pub fn screen_copy(win32: &mut super::Win32) -> Option<&mut Vec<u8>> {
    let dosvm = &mut *win32.dosvm;
    (dosvm.parked.is_some() && !dosvm.screen.is_empty()).then_some(&mut *dosvm.screen)
}

/// Read the bytes at `offset` of the copy `screen_copy` gives into
/// `data`, what is past its end as 0. False with no copy in use.
pub fn read_screen(win32: &super::Win32, offset: u32, data: &mut [u8]) -> bool {
    let copy = &*win32.dosvm.screen;
    if win32.dosvm.parked.is_none() || copy.is_empty() {
        return false;
    }
    let start = (offset as usize).min(copy.len());
    let end = (start + data.len()).min(copy.len());
    data[..end - start].copy_from_slice(&copy[start..end]);
    data[end - start..].fill(0);
    true
}

/// When the turn of the DOS program or of the Windows threads ends, for
/// the timer event that ends it (`Win32::next_event`). The Windows
/// threads' turn has no end while the DOS program waits for a Windows
/// program (`children::blocked`).
#[inline]
pub fn turn_time(win32: &super::Win32) -> Option<u64> {
    let due = *win32.dosvm.turn_due;
    (due != 0 && !children::blocked(win32)).then_some(due)
}

/// The turn that `turn_time` gave ended, between two instructions: the
/// Windows threads get the processor, or the DOS program gets it back. A
/// Windows thread has to be running the program's code (`in_program`),
/// or the DOS program its own (`can_pause`); else the turn ends a little
/// later. Whether the processor changed hands.
pub fn turn_over(cpu: &mut Cpu, in_program: bool) -> bool {
    let now = cpu.bus.clock.now_micros();
    let dosvm = &cpu.bus.win32.dosvm;
    // With no Windows process left, the DOS program has no threads to
    // take turns with (`resume_after_last_process`), but it can have other
    // DOS programs.
    let alone = dosvm.parked.is_none() && cpu.bus.win32.processes.is_empty();
    if dosvm.running.is_none() || alone && !has_others(&cpu.bus.win32) {
        *cpu.bus.win32.dosvm.turn_due = 0;
        return false;
    }
    if alone && can_pause(cpu) {
        turn_alone(cpu);
        return true;
    }
    if dosvm.parked.is_some() {
        if in_program {
            let due = dosvm.waiting.iter().any(|session| *session.due <= now);
            if due && start_waiting(cpu) {
                return true;
            }
            cpu.bus.guest_fault = None;
            if to_dos(cpu) {
                return true;
            }
            // No service runs that a page fault could have run again: the
            // next try is.
            cpu.bus.guest_fault = None;
        }
    } else if can_pause(cpu) {
        let aside = children::stand_aside(cpu);
        to_windows(cpu);
        if aside {
            show_desktop(cpu);
        }
        return true;
    }
    *cpu.bus.win32.dosvm.turn_due = now + TURN_RETRY;
    cpu.bus.reschedule_timers();
    false
}

/// Whether other DOS programs run, or wait to start.
fn has_others(win32: &super::Win32) -> bool {
    !win32.dosvm.under.is_empty() || !win32.dosvm.waiting.is_empty()
}

/// The DOS program's turn ended with no Windows process left: one that waits
/// to start does so beside it, or another gets the next turn. Between the
/// two the system is as after the last process's end.
fn turn_alone(cpu: &mut Cpu) {
    to_system(cpu);
    super::system::enter_real(cpu, (ROM_SEG, super::EXIT), cpu.bus.win32.rm_stack, 0x0202);
    let mut waiting = 0..cpu.bus.win32.dosvm.waiting.len();
    if let Some(at) = waiting.find(|&at| fits_beside(cpu, at)) {
        let session = cpu.bus.win32.dosvm.waiting.remove(at);
        super::dos(cpu, |cpu| start(cpu, session));
    } else {
        resume_after_last_process(cpu);
    }
}

/// Where real-mode code the system calls in the Windows threads' turn
/// starts its stack at the highest (`realmode::host_stack`): below the
/// frame of a parked DOS program's EXEC there (`Session::exec_sp`), which
/// DOS returns through when the program ends. None outside their turn, and
/// with each EXEC on a stack of its own.
pub fn stack_below_exec(win32: &super::Win32) -> Option<u16> {
    let vm = &win32.dosvm;
    let parked = vm.running.as_ref().filter(|_| vm.parked.is_some());
    // INT 21h's FLAGS, CS and IP, with a word to spare. The EXEC of the
    // latest of several is the lowest.
    (vm.under.iter().map(|(session, _)| session))
        .chain(parked)
        .filter(|session| *session.exec_sp != 0)
        .map(|session| session.exec_sp.wrapping_sub(8))
        .min()
}

/// A Windows thread's timed wait ended in the DOS program's turn: the
/// turn ends `WAKE_DELAY` later, or `MIN_DOS_TURN` after it began, if not
/// before.
pub fn wait_ended(cpu: &mut Cpu, now: u64) {
    if !dos_turn(&cpu.bus.win32) {
        return;
    }
    let dosvm = &mut *cpu.bus.win32.dosvm;
    let end = (now + WAKE_DELAY).max(*dosvm.turn_began + MIN_DOS_TURN);
    if *dosvm.turn_due != 0 && end < *dosvm.turn_due {
        *dosvm.turn_due = end;
        cpu.bus.reschedule_timers();
    }
}

/// INT 2Fh AX=1680h, release the time slice, from the DOS program that
/// runs: when a Windows thread can run, its turn ends at the next
/// instruction it can end at (`turn_over`), but not before
/// `MIN_DOS_TURN`. Whether a DOS program a Windows program started made
/// the call, for which the call is supported (AL=00h).
pub fn release_turn(cpu: &mut Cpu) -> bool {
    if !dos_turn(&cpu.bus.win32) {
        return false;
    }
    // With no Windows thread that can run, or whose timed wait has ended,
    // the turn would come straight back (`resume_idle`): the program goes
    // on. Our choice; how 98 SE treats the call isn't probed (#4218).
    let now = cpu.bus.clock.now_micros();
    let ready = other(&cpu.bus.win32).is_some()
        || super::thread::any_ready(&cpu.bus.win32)
        || super::thread::wait_due(&cpu.bus.win32, 0).is_some_and(|d| d <= now);
    let dosvm = &mut *cpu.bus.win32.dosvm;
    let end = now.max(*dosvm.turn_began + MIN_DOS_TURN);
    if *dosvm.turn_due != 0 && ready && end < *dosvm.turn_due {
        *dosvm.turn_due = end;
        cpu.bus.reschedule_timers();
    }
    true
}

/// No Windows thread can run in their turn (the idle loop's trap): the
/// DOS program gets the rest of it. Whether it did.
pub fn resume_idle(cpu: &mut Cpu) -> bool {
    if !windows_turn(&cpu.bus.win32)
        || children::blocked(&cpu.bus.win32)
        || !cpu.pm()
        || realmode::waiting(cpu)
        || cpu.bus.guest_faulted()
    {
        return false;
    }
    // A DOS program that waits to start does so beside the one running.
    start_idle(cpu) || !cpu.bus.guest_faulted() && to_dos(cpu)
}

/// The session's last process ended in the Windows threads' turn: the DOS
/// program goes on alone, and the session ends after it (`ended`).
/// Whether one did.
pub fn resume_after_last_process(cpu: &mut Cpu) -> bool {
    if !windows_turn(&cpu.bus.win32) {
        return false;
    }
    // Those that TerminateProcess ended (`Session::ends`) end now.
    while !to_dos(cpu) {
        if !windows_turn(&cpu.bus.win32) {
            return false;
        }
    }
    // No thread is left to take turns with: no turn of the DOS program
    // ends, as for one that starts after the last process (`start`), unless
    // there are other DOS programs.
    if !has_others(&cpu.bus.win32) {
        *cpu.bus.win32.dosvm.turn_due = 0;
    }
    cpu.bus.reschedule_timers();
    true
}

/// Whether the DOS program's turn can end now: it runs its own code, at
/// no point the system's code waits for (`at_rest`). Not in the
/// BIOS's code, or in a DPMI client's code at a level other than 3. A
/// BIOS or DOS service that waits for a key runs its trap again until one
/// comes (`Cpu::waiting_service`), which goes on in the program's next
/// turn: a program that waits for input gives the Windows threads their
/// turns too.
fn can_pause(cpu: &Cpu) -> bool {
    let own_code = if cpu.pm() {
        cpu.cpl == 3
    } else {
        cpu.snapshot().seg[crate::cpu::Seg::CS as usize].selector != ROM_SEG
    };
    at_rest(cpu) && (own_code || cpu.waiting_service().is_some())
}

/// Whether nothing waits for the DOS program's code to go on: not in the
/// system's real-mode code above its EXEC, while a CD drive holds a call
/// (`Bus::hold`), or in the handler of a hardware interrupt (the PICs
/// have one in service, which the Windows threads' interrupts would wait
/// behind).
fn at_rest(cpu: &Cpu) -> bool {
    let frames = &cpu.bus.win32.real_mode;
    let pic = &cpu.bus.pic;
    frames.len() == 1
        && frames[0].kind == Kind::Exec
        && cpu.bus.hold.is_none()
        && pic.master.isr == 0
        && pic.slave.isr == 0
        && !cpu.bus.guest_faulted()
}

/// The DOS program's turn ended: its processor, the system's real-mode
/// frames and its instance data are kept, and the Windows threads go on
/// with theirs, from where its EXEC frame says, as after an interrupt.
fn to_windows(cpu: &mut Cpu) {
    if let Some(ctx) = to_system(cpu) {
        go_on(cpu, ctx);
    }
}

/// `to_windows` as far as the processor's registers and mode: the context
/// that the Windows threads go on in.
fn to_system(cpu: &mut Cpu) -> Option<Context> {
    let processor = Processor::now(cpu);
    let typed = Typed::take(cpu);
    std::mem::take(&mut *cpu.bus.win32.dosvm.typed).put(cpu);
    let frames = std::mem::take(&mut cpu.bus.win32.real_mode);
    let ctx = frames[0].ctx;
    let dos = Instance::now(cpu);
    let session = cpu.bus.win32.dosvm.running.as_mut()?;
    let (windows, dta) = (session.parked(), *session.dta);
    standard::drop_closed(cpu);
    let child_exit = cpu.last_child_exit;
    windows.put(cpu);
    (cpu.bus.dta_segment, cpu.bus.dta_offset) = dta;
    // DOS's EXEC kept its caller's registers below the SS:SP it wrote in
    // the caller's PSP (2Eh), under any handler that hooked INT 21h
    // first: the system's real-mode calls start below that.
    let base = cpu.current_psp as u32 * 16;
    let saved = cpu.bus.guest_read_16(base + 0x2E);
    let saved_ss = cpu.bus.guest_read_16(base + 0x30);
    let (ss, _) = realmode::host_stack(cpu);
    if let Some(session) = cpu.bus.win32.dosvm.running.as_mut() {
        // Only a value a little below the EXEC's own stack, on the same
        // stack, is that one.
        let below = (*session.exec_sp).wrapping_sub(saved.wrapping_add(8));
        if !*session.exec_saved
            && *session.exec_sp != 0
            && cpu.current_psp != 0
            && saved_ss == ss
            && (1..0x200).contains(&below)
        {
            *session.exec_sp = saved.wrapping_add(8);
        }
        *session.exec_saved = true;
    }
    cpu.bus.set_a20(true);
    if cpu.state == crate::cpu::CpuState::Halted {
        cpu.state = crate::cpu::CpuState::Running;
    }
    // A VESA mode the DOS program set has the desktop's memory: GDI draws
    // into a copy of it, which the desktop's repaint at the end replaces.
    if super::screen::mode(cpu).is_some() && cpu.bus.win32.dosvm.screen.is_empty() {
        let d = super::screen::desktop(cpu);
        *cpu.bus.win32.dosvm.screen = vec![0; (d.pitch * d.height) as usize];
        cpu.bus.log_string(
            "[W32] The DOS program shows a VESA mode: GDI draws into a copy of the desktop",
        );
    }
    let now = cpu.bus.clock.now_micros();
    let dosvm = &mut *cpu.bus.win32.dosvm;
    *dosvm.parked = Some(Turn {
        processor,
        frames,
        vectors: dos.vectors,
        psp: dos.psp,
        directories: dos.directories,
        machine: dos.machine,
        child_exit: crate::savestate::Since(child_exit),
        typed: crate::savestate::Since(typed),
    });
    *dosvm.turn_due = now + WINDOWS_TURN;
    cpu.bus.reschedule_timers();
    Some(ctx)
}

/// The Windows threads go on: the one that ran when a DOS program got the
/// processor, or the idle loop, with the context `ctx`, unless another is
/// to run. The Windows program that a DOS program started after the last
/// Windows process had ended runs after no thread: the context is then
/// the system's real-mode one.
fn go_on(cpu: &mut Cpu, ctx: Context) {
    if ctx.seg[crate::cpu::Seg::CS as usize] & 3 == 3 {
        super::thread::after_interrupt(cpu, ctx);
    } else {
        super::thread::run_next(cpu);
    }
}

/// The desktop comes on the screen for the Windows programs in the
/// Windows threads' turn. Its painting reaches the programs' memory
/// through their page tables.
fn show_desktop(cpu: &mut Cpu) {
    let paging = cpu.bus.guest_paging.replace(cpu.guest_paging(true));
    super::user32::paint::ensure_desktop(cpu);
    cpu.bus.guest_paging = paging;
}

/// The Windows threads' turn ended, or none of them can run: the running
/// thread's context, or the idle loop's, goes in the DOS program's EXEC
/// frame, their instance data in the session, and the DOS program goes on
/// as it was, with the screen (`children::take_screen`), or another that
/// takes turns with it (`rotate`). False when that has to wait for a page.
fn to_dos(cpu: &mut Cpu) -> bool {
    if cpu.bus.win32.dosvm.parked.is_none() {
        return false;
    }
    if let Some(at) = to_end(&cpu.bus.win32) {
        if at < cpu.bus.win32.dosvm.under.len() {
            bring(cpu, at);
        }
        let running = cpu.bus.win32.dosvm.running.as_ref();
        if let Some(code) = running.and_then(|session| *session.ends) {
            let _ = terminate_last(cpu, code);
        }
        return false;
    }
    let Some(desktop) = children::take_screen(cpu) else {
        return false;
    };
    *cpu.bus.win32.dosvm.desktop_wanted |= desktop;
    rotate(cpu);
    let ctx = Context::of(cpu);
    let Some(turn) = cpu.bus.win32.dosvm.parked.take() else {
        return false;
    };
    let windows = Instance::now(cpu);
    let dta = (cpu.bus.dta_segment, cpu.bus.dta_offset);
    if let Some(session) = cpu.bus.win32.dosvm.running.as_mut() {
        session.park_turn(windows);
        *session.dta = dta;
    }
    let dos = Instance {
        vectors: turn.vectors,
        psp: turn.psp,
        directories: turn.directories,
        machine: turn.machine,
        lent: 0,
    };
    dos.put(cpu);
    let mut frames = turn.frames;
    frames[0].ctx = ctx;
    cpu.bus.win32.real_mode = frames;
    turn.processor.put(cpu);
    cpu.last_child_exit = *turn.child_exit;
    *cpu.bus.win32.dosvm.typed = Typed::take(cpu);
    turn.typed.0.put(cpu);
    // Nothing of the programs' memory is reached through their page
    // tables in the DOS program's turn.
    cpu.bus.guest_paging = None;
    let now = cpu.bus.clock.now_micros();
    *cpu.bus.win32.dosvm.turn_due = now + DOS_TURN;
    *cpu.bus.win32.dosvm.turn_began = now;
    cpu.bus.reschedule_timers();
    true
}

/// The first of the other DOS programs that could have the next turn: one
/// that has nothing to wait for (`stands`).
fn other(win32: &super::Win32) -> Option<usize> {
    let under = &win32.dosvm.under;
    under.iter().position(|(session, _)| !stands(win32, session))
}

/// Whether the DOS program `session` can't go on: it waits for a Windows
/// program, or a DOS program that started later in its DOS box runs, as one
/// box runs one at a time.
pub(crate) fn stands(win32: &super::Win32, session: &Session) -> bool {
    children::waits(win32, session) || !is_last(win32, session)
}

/// Whether the DOS program `session`, which waits to start, has to wait for
/// the end of another in its console: a console program that starts two has
/// the second one run after the first, as on Windows 98 SE (case k21). One
/// that a console program of the first one starts runs meanwhile.
fn held_back(win32: &super::Win32, session: &Session) -> bool {
    let root = session.root(win32);
    session.console.is_some()
        && started(win32).filter(|s| *s.console == *session.console).any(|s| {
            *s.creator == *session.creator || s.root(win32) != root
        })
}

/// Whether the DOS program `session` is the one started last of those that
/// run in its DOS box. Ids go up.
fn is_last(win32: &super::Win32, session: &Session) -> bool {
    let (root, own) = (session.root(win32), id_of(win32, session.process));
    let mut others = started(win32).filter(|other| other.root(win32) == root);
    !others.any(|other| id_of(win32, other.process) > own)
}

/// The place in `State::under`, or past its end for the one running, of a
/// DOS program that ends now (`Session::ends`).
fn to_end(win32: &super::Win32) -> Option<usize> {
    started(win32).position(|session| session.ends.is_some() && is_last(win32, session))
}

/// Whether other DOS programs can run beside the one whose turn has ended.
/// They share the first megabyte and the screen, so it has a text mode, and
/// runs in real mode without the DPMI host, whose clients are nested, and
/// with nothing mapped into the EMS page frame, which isn't kept for each.
/// One that doesn't has all the DOS programs' turns until it ends.
fn shares(cpu: &Cpu) -> bool {
    let parked = cpu.bus.win32.dosvm.parked.as_ref();
    let real = |turn: &Turn| {
        turn.processor.cr[0] & crate::cpu::CR0_PE == 0
            || turn.processor.flags & CpuFlags::VM.bits() != 0
    };
    parked.is_some_and(real)
        && cpu.bus.video_mode.is_text()
        && !cpu.bus.dpmi.active()
        && !cpu.bus.ems.as_ref().is_some_and(|ems| ems.maps())
}

/// The DOS programs take turns, as those of two DOS boxes run at once on
/// Windows 98 SE (cases a1 to a3 of fixtures/probe-dos-starts-windows): at
/// the end of the Windows threads' turn the one whose turn is longest ago
/// is the one running, if the last one `shares`.
fn rotate(cpu: &mut Cpu) {
    let Some(at) = other(&cpu.bus.win32).filter(|_| shares(cpu)) else {
        return;
    };
    bring(cpu, at);
}

/// The DOS program at `at` in `State::under` is the one running, in the
/// Windows threads' turn, and the one that was is the last there. The text
/// that this gave up with the screen goes to it.
fn bring(cpu: &mut Cpu, at: usize) {
    let (mut session, turn) = cpu.bus.win32.dosvm.under.remove(at);
    session.children.text = put_under(cpu);
    let vm = &mut *cpu.bus.win32.dosvm;
    vm.running = Some(session);
    *vm.parked = Some(turn);
}

/// The DOS program running, in the Windows threads' turn, goes to the
/// others (`State::under`). The text of the screen that it gave up.
fn put_under(cpu: &mut Cpu) -> Option<children::TextScreen> {
    let vm = &mut *cpu.bus.win32.dosvm;
    let (mut session, turn) = (vm.running.take()?, vm.parked.take()?);
    let text = session.children.text.take();
    vm.under.push((session, turn));
    text
}

/// EXEC has loaded a program, whose PSP is `psp`. If it is the DOS program
/// that a Windows program started, it gets its standard handles.
pub fn loaded(cpu: &mut Cpu, psp: u16) {
    let parent = cpu.process_stack.last().map(|context| context.psp);
    if !dos_turn(&cpu.bus.win32) || parent != Some(cpu.bus.win32.psp) {
        return;
    }
    let session = cpu.bus.win32.dosvm.running.as_mut();
    let Some(session) = session.filter(|session| *session.child == 0) else {
        return;
    };
    *session.child = psp;
    let std = std::mem::take(&mut *session.std);
    standard::give(cpu, psp, std);
}

/// Whether the foreground that the queue `queue` lost went to a DOS
/// program, whose end hasn't given its window back yet.
pub fn deactivated_by_dos(win32: &super::Win32, queue: u32) -> bool {
    queue != 0 && *win32.dosvm.took == queue
}

/// The queue `queue` has its window back after a DOS program.
pub fn window_back(win32: &mut super::Win32, queue: u32) {
    if *win32.dosvm.took == queue {
        *win32.dosvm.took = 0;
    }
}

/// A DOS program takes the foreground (`user32::input::dos_program_starts`):
/// the queue that had it and its active window, or zeros.
fn take_foreground(cpu: &mut Cpu) -> (u32, u32) {
    let taken = super::user32::input::dos_program_starts(cpu);
    if taken.0 != 0 {
        *cpu.bus.win32.dosvm.took = taken.0;
    }
    taken
}

#[cfg(test)]
impl State {
    /// A state in which a DOS program runs, with nothing to go back to.
    pub fn test_running() -> State {
        State {
            running: Some(Session::default()),
            ..State::default()
        }
    }
}

/// The id of the process or thread `object` is.
fn id_of(win32: &super::Win32, object: u32) -> Option<u32> {
    match win32.objects.get(object)?.kind {
        object::Kind::Process { id, .. } | object::Kind::Thread { id, .. } => Some(id),
        _ => None,
    }
}

/// The DOS programs that Windows programs started and that haven't
/// ended.
fn sessions(win32: &mut super::Win32) -> impl Iterator<Item = &mut Session> {
    let dosvm = &mut *win32.dosvm;
    let under = dosvm.under.iter_mut().map(|(session, _)| session);
    (dosvm.pending.iter_mut().chain(dosvm.waiting.iter_mut()))
        .chain(under)
        .chain(dosvm.running.iter_mut())
}

/// Whether `pid` is the process of a DOS program that hasn't ended.
pub fn is_process(win32: &mut super::Win32, pid: u32) -> bool {
    let objects: Vec<u32> = sessions(win32).map(|s| s.process).collect();
    objects.into_iter().any(|o| id_of(win32, o) == Some(pid))
}

/// SuspendThread (`by` 1) or ResumeThread (`by` -1) of the thread `tid`
/// of a DOS program that hasn't ended: the count before, or -1 for a
/// ResumeThread at 0, which leaves the last error as it was (Windows 98
/// SE, fixtures/probe-dos-child-suspended, cases N to P). None for
/// another thread.
pub fn suspend(win32: &mut super::Win32, tid: u32, by: i32) -> Option<u32> {
    let objects: Vec<u32> = sessions(win32).map(|s| s.thread).collect();
    let at = objects.into_iter().position(|o| id_of(win32, o) == Some(tid))?;
    let session = sessions(win32).nth(at)?;
    let before = *session.suspended;
    if by < 0 && before == 0 {
        return Some(0xFFFF_FFFF);
    }
    *session.suspended = before.saturating_add_signed(by);
    Some(before)
}

/// TerminateProcess of the DOS program `pid` before it has started: it
/// never runs, and its process ends with `code`, which TerminateProcess
/// gives on Windows 98 SE (case X of `dosmore.c`). There the program had
/// already started and was stopped part of the way; here it starts later
/// (`START_DELAY`), so none of it runs. False if it isn't one that waits
/// to start.
pub fn terminate_waiting(cpu: &mut Cpu, pid: u32, code: u32) -> bool {
    let win32 = &mut cpu.bus.win32;
    let at = win32.dosvm.waiting.iter().position(|s| id_of(win32, s.process) == Some(pid));
    let mut session = match at {
        Some(at) => win32.dosvm.waiting.remove(at),
        None => {
            let pending = win32.dosvm.pending.as_ref().map(|s| s.process);
            if pending.is_none_or(|o| id_of(win32, o) != Some(pid)) {
                return false;
            }
            win32.dosvm.pending.take().unwrap()
        }
    };
    cpu.bus.log_string(&format!(
        "[W32] {} ends before it has started: TerminateProcess with exit code {code:X}",
        session.path
    ));
    let _ = super::dos(cpu, |cpu| crate::mcb::free(&mut cpu.bus, session.block));
    standard::drop_unused(cpu, &session);
    session.let_go(&mut cpu.bus.win32);
    set_exit_codes(cpu, (session.process, session.thread), code);
    give_foreground_back(cpu, &session);
    let _ = super::thread::wake(cpu);
    true
}

/// TerminateProcess of the DOS program `pid` that runs, from a Windows
/// thread in its turn. The first program of a DOS box stops where its turn
/// ended, and its process ends with `code`, whole, which GetExitCodeProcess
/// gives at once, as on Windows 98 SE (fixtures/probe-dos-child-suspended,
/// `dosend.c`, cases AB and AE to AG). There the process was signaled at
/// once or up to some seconds later, here at once. In case AA, the first
/// DOS program after the boot, 98 SE let the program go on, which isn't
/// understood: the program stops here all the same (#4218). The DOS
/// machine goes with it, as at the program's end (`ended`): DOS ends its
/// processes, the program's and those it started (`end_processes`), as at
/// their own end, with their files closed and their memory and DPMI
/// clients freed; the probes ran only real-mode programs, so for a DPMI
/// client this is our choice (#4527). The Windows programs get the screen
/// and the foreground back.
///
/// The console program that the DOS program waits for ends too, and one
/// with windows goes on (fixtures/probe-dos-starts-windows, cases t1 to
/// t3). The programs of other DOS boxes go on (cases r1 and a4).
///
/// A DOS program that a console program started in its own DOS box can't be
/// stopped: its process ends with `code`, but the program runs on to its
/// end, and the box's batch file goes on only then (cases r5 and r8). So
/// does one in a box whose first program is terminated: the box ends once
/// the program has (case r9). A batch file there that waits for a console
/// program doesn't go on, but its box never ends on Windows 98 SE, and one
/// of the console programs stays (cases r3 and r7). Here all of them end.
///
/// Whether the calling thread goes on, as it can be the console program's;
/// None if it isn't a DOS program that runs.
pub fn terminate_running(cpu: &mut Cpu, pid: u32, code: u32) -> Option<bool> {
    let win32 = &cpu.bus.win32;
    let vm = &win32.dosvm;
    vm.parked.as_ref()?;
    let target = started(win32).find(|s| id_of(win32, s.process) == Some(pid))?;
    if target.root(win32) != pid {
        let ids = (target.process, target.thread);
        note_exit_codes(cpu, ids, code);
        let _ = super::thread::wake(cpu);
        return Some(true);
    }
    let in_box = |session: &&Session| session.root(win32) == pid;
    let consoles = started(win32).filter(in_box);
    let consoles: Vec<u32> = consoles.filter_map(|s| s.console_child(win32)).collect();
    let queued = vm.waiting.iter().chain(vm.pending.as_ref()).filter(in_box);
    let queued: Vec<u32> = queued.filter_map(|s| id_of(win32, s.process)).collect();
    for id in queued {
        terminate_waiting(cpu, id, code);
    }
    // From the last one down.
    loop {
        let win32 = &cpu.bus.win32;
        let in_box = |session: &Session| session.root(win32) == pid && is_last(win32, session);
        let Some(at) = started(win32).position(in_box) else {
            break;
        };
        let last = started(win32).nth(at)?;
        let own = id_of(win32, last.process);
        if own != Some(pid) && !children::waits(win32, last) {
            let ends: Vec<bool> = started(win32)
                .map(|s| s.root(win32) == pid && id_of(win32, s.process) != own)
                .collect();
            let vm = &mut *cpu.bus.win32.dosvm;
            let all = vm.under.iter_mut().map(|(session, _)| session);
            for (session, ends) in all.chain(vm.running.as_mut()).zip(ends) {
                if ends {
                    *session.ends = Some(code);
                }
            }
            break;
        }
        if at < cpu.bus.win32.dosvm.under.len() {
            bring(cpu, at);
        }
        terminate_last(cpu, code)?;
        if own == Some(pid) {
            break;
        }
    }
    let mut goes_on = true;
    for pid in consoles {
        let processes = &cpu.bus.win32.processes;
        if let Some(index) = processes.iter().position(|p| p.id == pid) {
            goes_on &= super::terminate(cpu, index, code);
        }
    }
    Some(goes_on)
}

/// The DOS programs that have started and haven't ended, the one running
/// last.
fn started(win32: &super::Win32) -> impl Iterator<Item = &Session> {
    let vm = &win32.dosvm;
    (vm.under.iter().map(|(session, _)| session)).chain(vm.running.as_ref())
}

/// The process id of the DOS program whose DOS box the console `console`
/// is in: the first program of the box that a console program with it was
/// started from, if the process running is that one or comes from it. 0 for
/// a console that isn't a DOS box's.
fn box_on(win32: &super::Win32, console: u32) -> u32 {
    let of = |id: u32| win32.processes.iter().find(|p| p.id == id);
    let running = win32.processes.get(win32.running).map(|p| p.id);
    let found = started(win32).find(|session| {
        let waited = session.console_child(win32);
        let shares = waited.and_then(of).is_some_and(|p| *p.console == Some(console));
        let line = std::iter::successors(running, |&id| of(id).map(|p| p.parent));
        // A process can't have more ancestors than there are processes.
        shares && line.take(win32.processes.len() + 1).any(|id| Some(id) == waited)
    });
    found.map_or(0, |session| session.root(win32))
}

/// The exit code that the process `object` of a DOS box has already, which
/// TerminateProcess ended, while a DOS program in it runs on: it isn't
/// signaled yet, as on Windows 98 SE (case r11).
pub fn ending(win32: &super::Win32, object: u32) -> Option<u32> {
    let session = started(win32).find(|session| session.process == object)?;
    *session.ends
}

/// Stop the DOS program running, in the Windows threads' turn, with the
/// exit code `code` (`terminate_running`); the others go on.
fn terminate_last(cpu: &mut Cpu, code: u32) -> Option<()> {
    let win32 = &mut cpu.bus.win32;
    let turn = win32.dosvm.parked.take()?;
    let mut session = win32.dosvm.running.take()?;
    // The Windows programs have the screen if it gave it up.
    let text = session.children.text.take();
    children::hand_on(win32, &mut session);
    session.let_go(win32);
    let child = *session.child;
    let dosvm = &mut *win32.dosvm;
    *dosvm.turn_due = 0;
    *dosvm.screen = Vec::new();
    let desktop_wanted = std::mem::take(&mut *dosvm.desktop_wanted);
    cpu.bus.log_string(&format!(
        "[W32] {} ends: TerminateProcess with exit code {code:X}",
        session.path
    ));
    // DOS ends the processes in the DOS machine's vector table, with its
    // current PSP, and the Windows programs get theirs back after. What
    // the DPMI host puts back of the processor's mode is theirs too.
    let (cr0, psp) = (cpu.cr0, cpu.current_psp);
    let _ = super::dos(cpu, |cpu| {
        let mut vectors = vec![0u8; VECTORS];
        cpu.bus.guest_read_bytes(0, &mut vectors);
        cpu.bus.guest_write_bytes(0, &turn.vectors);
        end_processes(cpu, child, turn.psp, code as u8);
        cpu.bus.guest_write_bytes(0, &vectors);
        crate::mcb::free(&mut cpu.bus, session.block)
    });
    cpu.current_psp = psp;
    if cpu.cr0 != cr0 {
        cpu.cr0 = cr0;
        cpu.tlb.flush();
    }
    cpu.bus.set_a20(true);
    // The mouse events that wait for the program's handler go, as at its
    // end (`Machine::put_back`); the Windows programs' machine is the one
    // they had in their turn. The keyboard is on again, as there.
    cpu.bus.kbc.enable_keyboard();
    cpu.bus.sync_keyboard_irq();
    cpu.bus.mouse.pending_callback_events = 0;
    crate::mouse::clear_callback_busy(&mut cpu.bus);
    standard::drop_unused(cpu, &session);
    let whole = super::memory::Pool::take_back(&mut cpu.bus, *session.lent);
    memory_back(cpu, &session, whole);
    set_exit_codes(cpu, (session.process, session.thread), code);
    let taken = (*session.foreground, *session.foreground_window);
    if resume_under(cpu) {
        children::share_memory(cpu);
    }
    if text.is_some() {
        if let Some(session) = cpu.bus.win32.dosvm.running.as_mut() {
            session.children.text = text;
        }
        give_back(cpu, taken);
        cpu.bus.reschedule_timers();
    } else {
        screen_back(cpu, session.desktop || desktop_wanted, taken);
    }
    let _ = super::thread::wake(cpu);
    Some(())
}

/// The DOS program `session` has ended, and the memory lent to it came back
/// `whole` or not. What another that still runs has of it comes back when
/// that ends.
fn memory_back(cpu: &mut Cpu, session: &Session, whole: bool) {
    if whole {
        return;
    }
    if let Some((other, _)) = cpu.bus.win32.dosvm.under.last_mut() {
        *other.lent += *session.lent;
        return;
    }
    cpu.bus.log_string(&format!(
        "[W32] {} left extended memory taken: the Windows programs have {} KB less",
        session.path,
        *session.lent / 1024
    ));
}

/// A DOS program has ended: another that has started is the one running
/// again, in the Windows threads' turn. Whether there was one.
fn resume_under(cpu: &mut Cpu) -> bool {
    let now = cpu.bus.clock.now_micros();
    let vm = &mut *cpu.bus.win32.dosvm;
    let Some((session, turn)) = vm.under.pop() else {
        return false;
    };
    vm.running = Some(session);
    *vm.parked = Some(turn);
    *vm.turn_due = now + WINDOWS_TURN;
    cpu.bus.reschedule_timers();
    true
}

/// End the DOS processes of a DOS machine, the latest first, as INT 21h
/// AH=4Ch ends each with `code` (`end_process`): the process `child`, which
/// the session's EXEC started, those that it and its processes started with
/// EXEC, whose contexts go with them, and the PSPs a program made itself
/// (INT 21h AH=26h or 55h) on the way from `current`, DOS's current PSP
/// there, by their 16h to one of those. The contexts between them are
/// those of other DOS programs, which go on. A current PSP that leads
/// elsewhere, one a program made current with AH=50h, isn't the machine's
/// and stays.
fn end_processes(cpu: &mut Cpu, child: u16, current: u16, code: u8) {
    let mut started = Vec::new();
    for at in 0..cpu.process_stack.len() {
        let context = &cpu.process_stack[at];
        let (parent, psp) = (context.psp, context.child);
        let ours = if started.is_empty() {
            // A state from before `Session::child` was kept has 0, and one
            // DOS program.
            psp == child || child == 0 && parent == cpu.bus.win32.psp
        } else {
            made_under(cpu, parent, &started).is_some()
        };
        if ours && psp != 0 {
            started.push(psp);
        }
    }
    for psp in made_under(cpu, current, &started).unwrap_or_default() {
        end_process(cpu, psp, code);
    }
    for psp in started.into_iter().rev() {
        end_process(cpu, psp, code);
        let Some(at) = cpu.process_stack.iter().rposition(|c| c.child == psp) else {
            continue;
        };
        let context = cpu.process_stack.remove(at);
        // What the parent's return puts back that isn't the Windows
        // programs' own, as their registers, PSP and DTA are.
        cpu.program = context.program;
        cpu.code386 = context.code386;
        cpu.heap_pointer = context.heap_pointer;
    }
}

/// The PSPs that programs made on the way from `psp` up to one of the
/// processes `started`; None if none of those is there.
fn made_under(cpu: &mut Cpu, mut psp: u16, started: &[u16]) -> Option<Vec<u16>> {
    let mut made = Vec::new();
    while !started.contains(&psp) {
        if psp == 0 || made.len() == 64 || made.contains(&psp) {
            return None;
        }
        made.push(psp);
        psp = cpu.bus.guest_read_16(psp as u32 * 16 + 0x16);
    }
    Some(made)
}

/// End the DOS process `psp` as INT 21h AH=4Ch does: its DPMI clients
/// and IPX sockets go, its files are closed and its memory freed, and the
/// COMMAND.COM it ran goes with its batch files.
fn end_process(cpu: &mut Cpu, psp: u16, code: u8) {
    cpu.current_psp = psp;
    cpu.note_exit(code, false);
    crate::dpmi::process_ended(cpu, psp);
    if let Some(ipx) = &mut cpu.bus.net.ipx {
        ipx.program_ended(psp);
    }
    crate::command_com::process_ended(cpu, psp);
    crate::dos_files::close_all(&mut cpu.bus, psp);
    crate::mcb::free_owned_by(&mut cpu.bus, psp);
}

/// The DOS program's process ends with `code`. Its thread's exit code is
/// FFFFFFFFh, as Windows 98 SE gives for a DOS program's thread whatever
/// the program's own code (fixtures/probe-dos-child-suspended, cases N to
/// Z). The session lets go of both objects.
fn set_exit_codes(cpu: &mut Cpu, (process, thread): (u32, u32), code: u32) {
    note_exit_codes(cpu, (process, thread), code);
    let objects = &mut cpu.bus.win32.objects;
    objects.release(process);
    objects.release(thread);
}

/// The same, with the session still holding the objects, for one that runs
/// on after TerminateProcess (`terminate_running`): its own end changes
/// the codes no more.
fn note_exit_codes(cpu: &mut Cpu, (process, thread): (u32, u32), code: u32) {
    for (id, code) in [(process, code), (thread, 0xFFFF_FFFF)] {
        if let Some(object) = cpu.bus.win32.objects.get_mut(id)
            && let object::Kind::Process { exit_code, .. }
            | object::Kind::Thread { exit_code, .. } = &mut object.kind
        {
            exit_code.get_or_insert(code);
        }
    }
}

/// A DOS program still has work in this Windows session.
pub(super) fn has_program(win32: &super::Win32) -> bool {
    let vm = &win32.dosvm;
    vm.pending.is_some() || vm.running.is_some() || !vm.waiting.is_empty()
}

/// Whether a DOS program a Windows program started is running: the
/// Windows programs wait.
pub fn running(win32: &super::Win32) -> bool {
    win32.dosvm.running.is_some()
}

/// The DPMI memory the DOS machine of the DOS program running may have,
/// in bytes, when its PIF sets it: on Windows 98 that memory is virtual,
/// up to the PIF's limit, and the VMM pages it to the swap file, so a
/// program may have more than the machine's memory (the DPMI host's
/// `vm.rs`). None for Auto, where the program gets the memory that is
/// free as it is.
pub fn dpmi_limit(win32: &super::Win32) -> Option<u32> {
    let kb = *win32.dosvm.running.as_ref()?.dpmi_kb;
    (kb != 0).then_some(kb * 1024)
}

/// The Windows version a DOS program it started finds (INT 2Fh AX=1600h
/// and 160Ah): the major and minor version GetVersion gives.
pub fn windows_version(cpu: &Cpu) -> (u8, u8) {
    let info = super::version::info(super::version::current(cpu));
    (info.major as u8, info.minor as u8)
}

/// Whether the file `file` at `path` is a DOS program, which a Windows
/// program starts in a DOS machine: an MZ file that is neither a PE file
/// nor a Windows 3.1 program (an NE file for OS/2, as Borland's DPMI16
/// programs are, is one), a COM file, a batch file, or a PIF, which
/// names the DOS program it starts.
pub fn is_program(path: &str, file: &[u8]) -> bool {
    if is_batch(path) || is_pif(path) {
        return true;
    }
    if rust_dos_pe::is_pe(file) || super::launcher::is_win16(file) {
        return false;
    }
    file.starts_with(b"MZ") || file.starts_with(b"ZM") || has_extension(path, "COM")
}

/// Whether the extension of `path` alone makes it a DOS program's.
pub fn is_by_extension(path: &str) -> bool {
    has_extension(path, "COM") || is_batch(path) || is_pif(path)
}

/// Whether `path` names a batch file.
fn is_batch(path: &str) -> bool {
    has_extension(path, "BAT")
}

/// Whether `path` names a PIF.
fn is_pif(path: &str) -> bool {
    has_extension(path, "PIF")
}

/// What a start of a DOS program runs: the program, the arguments that
/// follow its name (from the blank before them) and the folder it starts
/// in.
struct Start {
    program: String,
    arguments: String,
    directory: String,
    /// The PIF's DPMI memory, in KB (0 for Auto).
    dpmi_kb: u16,
}

/// The program the PIF at `path` starts (pif.rs), as Windows 98 starts
/// it: the program the PIF names, looked for in the folder it starts
/// in, the PIF's folder and then where SearchPathA looks, with
/// `arguments` if there are any, else the PIF's parameters, in the
/// PIF's working folder, else in `directory`. The error, as
/// CreateProcessA gives it, when the PIF can't be read or the program
/// isn't a DOS program that is there.
fn open_pif(cpu: &mut Cpu, path: &str, arguments: &str, directory: String) -> Result<Start, u32> {
    use super::kernel32::{files, path as paths};
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const ERROR_BAD_EXE_FORMAT: u32 = 193;
    let data = files::read_whole(cpu, path)?;
    let Some(pif) = super::pif::parse(&data) else {
        cpu.bus
            .log_string(&format!("[W32] {} can't start: it isn't a PIF", path));
        return Err(ERROR_BAD_EXE_FORMAT);
    };
    let mut directory = directory;
    if !pif.directory.is_empty() {
        let full = paths::full_path(cpu, &pif.directory);
        if super::kernel32::is_directory(cpu, &full) {
            directory = full;
        } else {
            cpu.bus.log_string(&format!(
                "[W32] {}'s working folder {} isn't there: the program starts in {}",
                path, pif.directory, directory
            ));
        }
    }
    let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
    let dirs = format!("{};{}", directory, folder);
    // A name without an extension is a program DOS finds as COMMAND.COM
    // does: a COM file, an EXE file or a batch file.
    let name = pif.program.rsplit(['\\', '/']).next().unwrap_or("");
    let names: Vec<String> = if name.contains('.') {
        vec![pif.program.clone()]
    } else {
        ["COM", "EXE", "BAT"]
            .iter()
            .map(|e| format!("{}.{}", pif.program, e))
            .collect()
    };
    let found = names.iter().find_map(|name| {
        files::search(cpu, Some(&dirs), name).or_else(|| files::search(cpu, None, name))
    });
    let Some(found) = found else {
        cpu.bus.log_string(&format!(
            "[W32] {} can't start: its program {} isn't there",
            path, pif.program
        ));
        return Err(ERROR_FILE_NOT_FOUND);
    };
    let program = cpu.program_path(&paths::dos_path(&found));
    let file = cpu.read_program_file(&program);
    let file = file.ok_or(ERROR_FILE_NOT_FOUND)?;
    if is_pif(&program) || !is_program(&program, &file) {
        cpu.bus.log_string(&format!(
            "[W32] {} can't start: its program {} isn't a DOS program",
            path, program
        ));
        return Err(ERROR_BAD_EXE_FORMAT);
    }
    let arguments = if !arguments.trim().is_empty() {
        arguments.to_string()
    } else if pif.parameters == "?" {
        // Windows asks for the parameters in a dialog box.
        cpu.bus.log_string(&format!(
            "[W32] {} asks for parameters: the program starts without any",
            path
        ));
        String::new()
    } else if pif.parameters.is_empty() {
        String::new()
    } else {
        format!(" {}", pif.parameters)
    };
    cpu.bus.log_string(&format!(
        "[W32] {} starts {}{} in {}",
        path, program, arguments, directory
    ));
    if pif.dpmi_kb != 0 {
        cpu.bus.log_string(&format!(
            "[W32] {}'s DOS machine may have {} KB of DPMI memory",
            path, pif.dpmi_kb
        ));
    }
    Ok(Start {
        program,
        arguments,
        directory,
        dpmi_kb: pif.dpmi_kb,
    })
}

fn has_extension(path: &str, extension: &str) -> bool {
    let name = path.rsplit(['\\', '/', ':']).next().unwrap_or(path);
    name.rsplit_once('.')
        .is_some_and(|(_, e)| e.eq_ignore_ascii_case(extension))
}

/// What `spawn` made: the process's and the thread's objects and ids.
pub struct Spawned {
    pub process: (u32, u32),
    pub thread: (u32, u32),
}

/// Start the DOS program at `path` with the command line's `arguments`
/// (what follows the program's name, from the blank before them) and
/// `environment`, in the folder `directory` or else the current one: a
/// Win16 task's runs when the service that started it returns, a Win32
/// program's once no Windows thread can run (`start_pending`). A PIF
/// starts the program it names, with its settings (`open_pif`). Its
/// process's and thread's objects, which the session holds; or the
/// error: ERROR_NOT_ENOUGH_MEMORY when there is no conventional memory
/// for what EXEC is given.
///
/// The program gets `environment`, CreateProcessA's, when it runs on its
/// caller's `console` (cases q6, k1, k2, k5, k6 and k9 of
/// fixtures/probe-dos-starts-windows, on Windows 98 SE). Without one, as
/// from a program with windows or with CREATE_NEW_CONSOLE or
/// DETACHED_PROCESS, it has a new DOS box with the system's environment,
/// whatever its starter's is or gives (cases s2, s3, p1, q1, q4, q5, k3,
/// k4, k7 and k8).
///
/// `std` are the objects of the standard handles it gets, none for the
/// console's (standard.rs).
pub fn spawn(
    cpu: &mut Cpu,
    path: &str,
    arguments: &str,
    environment: &[String],
    directory: Option<&str>,
    console: Option<u32>,
    std: [Option<u32>; 3],
) -> Result<Spawned, u32> {
    const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
    const ERROR_FILENAME_EXCED_RANGE: u32 = 206;
    // A PIF's program has a DOS box of its own (cases k18 and k19). On
    // Windows 98 SE one that a console program starts with CreateProcessA
    // never comes to run (case k14), which isn't done here.
    let console = console.filter(|_| !is_pif(path));
    if cpu.bus.win32.dosvm.pending.is_some() {
        return Err(ERROR_NOT_ENOUGH_MEMORY);
    }
    // The folder is taken now: ShellExecute changes to a link's working
    // folder around its CreateProcessA and back before the program
    // starts.
    let directory = match directory {
        Some(directory) => super::kernel32::path::full_path(cpu, directory),
        None => super::kernel32::files::current_directory(cpu),
    };
    let start = if is_pif(path) {
        open_pif(cpu, path, arguments, directory)?
    } else {
        Start {
            program: path.to_string(),
            arguments: arguments.to_string(),
            directory,
            dpmi_kb: 0,
        }
    };
    let (path, arguments) = (start.program.as_str(), start.arguments.as_str());
    // The DOS machine gets the program's 8.3 path, as on Windows 98, so
    // that a folder with blanks in its long name splits no command line.
    let short = super::kernel32::path::short_path(cpu, path);
    // A batch file runs in COMMAND.COM, as Windows 98 runs one.
    let (program, tail) = if is_batch(path) {
        (
            COMMAND_COM.to_string(),
            format!(" /C {}{}", short, arguments),
        )
    } else {
        (short, arguments.to_string())
    };
    let mut name = crate::dosstr::to_bytes(&program);
    name.push(0);
    if name.len() > MAX_PATH {
        return Err(ERROR_FILENAME_EXCED_RANGE);
    }
    let mut tail = crate::dosstr::to_bytes(&tail);
    if tail.len() > MAX_TAIL {
        cpu.bus.log_string(&format!(
            "[W32] {}'s command line is longer than DOS takes: {} bytes of it go",
            path,
            tail.len() - MAX_TAIL
        ));
        tail.truncate(MAX_TAIL);
    }
    let environment = match console {
        Some(_) => environment,
        None => system_environment(&cpu.bus.win32, environment),
    };
    let mut env = Vec::new();
    for s in environment {
        env.extend(crate::dosstr::to_bytes(s));
        env.push(0);
    }
    if env.is_empty() {
        env.push(0);
    }
    env.push(0);
    let paras = (ENVIRONMENT as usize + env.len()).div_ceil(16) as u16;
    let block = super::dos(cpu, |cpu| {
        shrink_dos_process(cpu);
        let psp = cpu.bus.win32.psp;
        crate::mcb::alloc(&mut cpu.bus, psp, paras).ok()
    });
    let Some(block) = block else {
        cpu.bus.log_string(&format!(
            "[W32] {} can't start: there isn't enough conventional memory",
            path
        ));
        return Err(ERROR_NOT_ENOUGH_MEMORY);
    };
    let base = (block as u32) << 4;
    let mut params = [0u8; 14];
    let words = [
        block + (ENVIRONMENT >> 4),
        TAIL,
        block,
        FCB1,
        block,
        FCB2,
        block,
    ];
    for (i, word) in words.iter().enumerate() {
        params[2 * i..2 * i + 2].copy_from_slice(&word.to_le_bytes());
    }
    // FCBs with no drive and a blank name, as for a command tail with
    // no file names.
    let mut fcb = [0u8; 16];
    fcb[1..12].fill(b' ');
    let mut tail_bytes = vec![tail.len() as u8];
    tail_bytes.extend(&tail);
    tail_bytes.push(0x0D);
    super::dos(cpu, |cpu| {
        let bus = &mut cpu.bus;
        bus.guest_write_bytes(base + PARAMS as u32, &params);
        bus.guest_write_bytes(base + FCB1 as u32, &fcb);
        bus.guest_write_bytes(base + FCB2 as u32, &fcb);
        bus.guest_write_bytes(base + TAIL as u32, &tail_bytes);
        bus.guest_write_bytes(base + PATH as u32, &name);
        bus.guest_write_bytes(base + ENVIRONMENT as u32, &env);
    });
    // The caller's directories are DOS's now, but may not be when the
    // program starts (`start_idle`).
    let creator = Directories::now(cpu);
    let from_task = crate::win16::current_task(cpu).is_some();
    let dos_box = console.map_or(0, |console| box_on(&cpu.bus.win32, console));
    let running = cpu.bus.win32.processes.get(cpu.bus.win32.running);
    let started_by = running.filter(|_| console.is_some()).map_or(0, |p| p.id);
    let std = standard::entries(cpu, std);
    let win32 = &mut cpu.bus.win32;
    let (pid, tid) = (win32.new_id(), win32.new_id());
    let objects = &mut win32.objects;
    if let Some(console) = console {
        objects.hold(console);
    }
    let process = objects.add(
        object::Kind::Process {
            id: pid,
            exit_code: None,
        },
        None,
    );
    let thread = objects.add(
        object::Kind::Thread {
            id: tid,
            exit_code: None,
        },
        None,
    );
    // A Win32 program's DOS program takes the foreground as it starts;
    // a Win16 task's runs before the task goes on, as on main.
    let (queue, window) = if from_task {
        (0, 0)
    } else {
        take_foreground(cpu)
    };
    let win32 = &mut cpu.bus.win32;
    win32.dosvm.pending = Some(Session {
        path: path.to_string(),
        process,
        thread,
        block,
        directories: creator,
        directory: crate::savestate::Since(start.directory.clone()),
        dpmi_kb: crate::savestate::Since(start.dpmi_kb as u32),
        from_task: crate::savestate::Since(from_task),
        foreground: crate::savestate::Since(queue),
        foreground_window: crate::savestate::Since(window),
        dos_box: crate::savestate::Since(dos_box),
        creator: crate::savestate::Since(started_by),
        console: crate::savestate::Since(console),
        std: crate::savestate::Since(std),
        ..Session::default()
    });
    cpu.bus.log_string(&format!(
        "[W32] {} is a DOS program: it runs full screen",
        path
    ));
    Ok(Spawned {
        process: (process, pid),
        thread: (thread, tid),
    })
}

/// Give the DOS process's memory block all of conventional memory but
/// what it uses: the PSP, the DOS stub and the stack its stub had, which
/// the real-mode code the system calls runs on. The program DOS loaded
/// has nearly all of it otherwise.
pub(crate) fn shrink_dos_process(cpu: &mut Cpu) {
    let psp = cpu.bus.win32.psp;
    let (ss, sp) = cpu.bus.win32.rm_stack;
    let keep = (ss as u32 + (sp as u32 >> 4) + 1).saturating_sub(psp as u32) + 0x10;
    let keep = keep.max(0x20) as u16;
    let _ = crate::mcb::resize(&mut cpu.bus, psp, keep);
}

/// Whether a DOS program the service started is to run as the service
/// returns (`start_pending`): one a Win16 task started.
pub fn starts_now(cpu: &Cpu) -> bool {
    let pending = &cpu.bus.win32.dosvm.pending;
    pending.as_ref().is_some_and(|session| *session.from_task)
}

/// The service that started a DOS program returned (or the program's
/// code it called is about to go on). Called once the service is done,
/// when nothing of it can be undone for a page fault.
///
/// A Win32 program's DOS program waits until no Windows thread can run
/// (`start_idle`), its time comes (`start_due`) or the last process ends
/// (`start_after_last_process`), and the caller goes on at once. A Win16
/// task's starts now, and the task goes on after it ends or starts a
/// Windows program.
pub fn start_pending(cpu: &mut Cpu) {
    if cpu.bus.win32.dosvm.pending.is_none() {
        return;
    }
    // Real-mode code the system called for the program runs or waits:
    // the program starts when the next service returns.
    if !cpu.pm() || realmode::waiting(cpu) {
        return;
    }
    let Some(mut session) = cpu.bus.win32.dosvm.pending.take() else {
        return;
    };
    // A Win16 task's DOS program started in the Windows threads' turn
    // waits for the one running to end (`start_waiting`), and the task
    // goes on meanwhile, as WinExec returns before its program runs on
    // Windows 98 SE (`dosmore.c`). The machine has room for one DOS
    // program at a time.
    if !*session.from_task || running(&cpu.bus.win32) {
        cpu.bus.log_string(&format!(
            "[W32] {} waits until no Windows thread can run, or for {} ms",
            session.path,
            START_DELAY / 1000
        ));
        *session.due = cpu.bus.clock.now_micros() + START_DELAY;
        cpu.bus.win32.dosvm.waiting.push(session);
        cpu.bus.reschedule_timers();
        return;
    }
    start(cpu, session);
}

/// When the first DOS program that waits starts whatever the Windows
/// threads do (`START_DELAY`), for the timer event that starts it
/// (`Win32::next_event`). None while a DOS program runs, after which the
/// event comes at once if the time has passed.
#[inline]
pub fn start_time(win32: &super::Win32) -> Option<u64> {
    let first = win32.dosvm.waiting.first()?;
    can_start(win32).then_some(*first.due)
}

/// Whether a DOS program that waits to start can: none runs, or the one
/// that does waits for a Windows program it started (children.rs), and
/// the new one runs over it.
fn can_start(win32: &super::Win32) -> bool {
    !running(win32) || children::blocked(win32)
}

/// Whether a DOS program that waits to start can run beside the one that
/// runs, in the Windows threads' turn (`shares`), with enough conventional
/// memory: a program that has taken nearly all of it, as a game does, runs
/// alone, and the other waits for its end. So does one of the same DOS box
/// (`stands`).
fn fits_beside(cpu: &mut Cpu, session: usize) -> bool {
    let win32 = &cpu.bus.win32;
    let Some(session) = win32.dosvm.waiting.get(session) else {
        return false;
    };
    if held_back(win32, session) {
        return false;
    }
    let root = session.root(win32);
    let in_box = started(win32).filter(|other| other.root(win32) == root);
    let box_waits = in_box.into_iter().all(|other| stands(win32, other));
    box_waits
        && windows_turn(&cpu.bus.win32)
        && shares(cpu)
        && super::dos(cpu, |cpu| largest_free(&mut cpu.bus)) >= ROOM_BESIDE
}

/// The paragraphs of the largest free block of conventional memory.
fn largest_free(bus: &mut crate::bus::Bus) -> u16 {
    let blocks = crate::mcb::walk(bus);
    let free = blocks.iter().filter(|(_, block)| block.is_free());
    free.map(|(_, block)| block.size).max().unwrap_or(0)
}

/// The time of the first DOS program that waits has come (`start_time`),
/// between two instructions: it starts if a program's code was running
/// (`in_program`), in the context of the running thread, which goes on
/// once it ends. In the system's or real-mode code it can't, and tries
/// again a little later. Whether it started.
pub fn start_due(cpu: &mut Cpu, in_program: bool) -> bool {
    if in_program && start_waiting(cpu) {
        return true;
    }
    // No service runs that a page fault could have run again: the next
    // try is.
    cpu.bus.guest_fault = None;
    let due = cpu.bus.clock.now_micros() + START_RETRY;
    if let Some(first) = cpu.bus.win32.dosvm.waiting.first_mut() {
        *first.due = due;
    }
    cpu.bus.reschedule_timers();
    false
}

/// No Windows thread can run: the first DOS program that waits starts
/// (`start_waiting`). With `cd_speed`, a thread held while a CD drive
/// reads for it is in the middle of a call (`thread::hold_for_cd`), maybe
/// of the CreateProcessA that started the DOS program, and goes on once
/// the drive is done: nothing starts before that. Whether one did.
pub fn start_idle(cpu: &mut Cpu) -> bool {
    if cpu.bus.win32.dosvm.waiting.is_empty() {
        return false;
    }
    let now = cpu.bus.clock.now_ticks() as f64 / crate::timer::PIT_HZ as f64;
    if cpu.bus.mscdex.timing.iter().any(|head| head.since > now) {
        return false;
    }
    start_waiting(cpu)
}

/// No Windows thread can run (`start_idle`), or the time of the first DOS
/// program that waits has come (`start_due`): it starts, in the context
/// of the idle loop or the running thread, which goes on once it ends.
/// Whether one did.
fn start_waiting(cpu: &mut Cpu) -> bool {
    let win32 = &cpu.bus.win32;
    if win32.dosvm.pending.is_some() {
        return false;
    }
    let first = match can_start(win32) {
        true => {
            let mut waiting = win32.dosvm.waiting.iter();
            let Some(at) = waiting.position(|session| !held_back(win32, session)) else {
                return false;
            };
            at
        }
        false => {
            let mut waiting = 0..win32.dosvm.waiting.len();
            let Some(at) = waiting.find(|&at| fits_beside(cpu, at)) else {
                return false;
            };
            at
        }
    };
    // The idle loop's trap runs again after a page fault that the
    // threads' work took in it (`wake`), and the registers go back to
    // the trap's: a program started now would be lost with them.
    if !cpu.pm() || realmode::waiting(cpu) || cpu.bus.guest_faulted() {
        return false;
    }
    // A program may have set a DirectDraw mode since it started this one.
    // Its textures move out of video memory, through its page tables. A
    // page the memory pool has no room for stops the start: the idle
    // loop's trap runs again once the system has made room, and
    // `start_due` tries again.
    if super::ddraw::owns_display(cpu) && !free_video_memory(cpu) {
        return false;
    }
    let session = cpu.bus.win32.dosvm.waiting.remove(first);
    // DOS's memory is reached by its physical address, as when the
    // program starts after the service that started it.
    super::dos(cpu, |cpu| start(cpu, session));
    true
}

/// The DirectDraw textures in video memory move out of it, through their
/// programs' page tables, as a DOS program is about to have the screen.
/// False when the memory pool has no room for a page of theirs yet.
fn free_video_memory(cpu: &mut Cpu) -> bool {
    let paging = cpu.bus.guest_paging.replace(cpu.guest_paging(true));
    super::ddraw::video_memory_to_change(cpu);
    cpu.bus.guest_paging = paging;
    !cpu.bus.guest_faulted()
}

/// The session's last process ended, in real mode with its DOS process's
/// stack (`end_process`): the first DOS program still waiting to start
/// does now, before the session ends. Its creator is gone, with its
/// files closed, so a batch file can delete the creator's program. When
/// it ends, the next one starts or the session does end (`ended`).
/// Whether there was one.
pub fn start_after_last_process(cpu: &mut Cpu) -> bool {
    let dosvm = &mut cpu.bus.win32.dosvm;
    let session = if dosvm.waiting.is_empty() {
        dosvm.pending.take()
    } else {
        Some(dosvm.waiting.remove(0))
    };
    let Some(session) = session else {
        return false;
    };
    super::dos(cpu, |cpu| start(cpu, session));
    true
}

/// Start the DOS program `session` from the system's service, idle loop
/// or program's code now running: the caller's context is kept, and it
/// goes on when the program ends (`ended`). With no process left, only
/// the session's end follows (`start_after_last_process`).
fn start(cpu: &mut Cpu, mut session: Session) {
    // The DOS program that waits for a Windows program, or that this one
    // runs beside, goes with the others, with its text on the screen again.
    let mut desktop = false;
    if windows_turn(&cpu.bus.win32) {
        desktop = children::take_screen(cpu).unwrap_or(false);
        put_under(cpu);
    }
    let ctx = Context::of(cpu);
    *cpu.bus.win32.dosvm.typed = Typed::take(cpu);
    let mut parked = Instance::park(cpu);
    // A program that took the foreground since `spawn`, as a game that a
    // disc menu starts beside a batch file, loses it now, and has it back
    // at the end.
    if !*session.from_task {
        let (queue, window) = take_foreground(cpu);
        if queue != 0 {
            (*session.foreground, *session.foreground_window) = (queue, window);
        }
    }
    session.desktop = super::user32::user(cpu).desktop || desktop;
    if super::user32::user(cpu).desktop {
        super::user32::paint::leave_desktop(cpu);
    } else if super::ddraw::owns_display(cpu) && !cpu.bus.win32.raw_vga_shown() {
        // A program that showed no window has the screen in a mode that
        // DirectDraw or Glide set, which it hasn't given up yet
        // (`ddraw::after_dos_program`).
        super::screen::set_text_mode(cpu);
    }
    // The program starts with the directories of the program that
    // started it (`spawn`). From the idle loop, DOS may have those of
    // another program, whose thread ran last. A session from a state
    // saved before they were kept has none.
    let creator = std::mem::take(&mut session.directories);
    parked.park_rest(cpu);
    session.park(parked);
    if creator != Directories::default() {
        directories::put_back(cpu, creator);
    }
    // The program starts in its folder, and the one before is put back
    // when it ends (`ended`), as on Windows 98 the DOS machine has
    // current folders of its own.
    if !session.directory.is_empty()
        && super::kernel32::files::change_directory(cpu, &session.directory).is_err()
    {
        cpu.bus.log_string(&format!(
            "[W32] {} can't start in {}: it isn't there",
            session.path, *session.directory
        ));
    }
    cpu.current_psp = cpu.bus.win32.psp;
    let block = session.block;
    // A program that waited in a state saved before its block had a stack
    // has the environment in that place.
    let environment = cpu.bus.guest_read_16(((block as u32) << 4) + PARAMS as u32);
    let (ss, sp) = if environment == block + (ENVIRONMENT >> 4) {
        (block, ENVIRONMENT)
    } else {
        let (ss, sp) = realmode::host_stack(cpu);
        *session.exec_sp = sp;
        (ss, sp)
    };
    *session.dta = (cpu.bus.dta_segment, cpu.bus.dta_offset);
    let mut rm = Context {
        eip: super::DOS_EXEC as u32,
        // Without interrupts, which EXEC gives the program all the same.
        // The EXEC returns with them off, and none comes before the system's
        // trap.
        eflags: 0x0002,
        seg: [block, ROM_SEG, ss, block, 0, 0],
        ..Context::default()
    };
    rm.gpr[EAX] = 0x4B00;
    rm.gpr[EBX] = PARAMS as u32;
    rm.gpr[EDX] = PATH as u32;
    rm.gpr[ESP] = sp as u32;
    // A Win32 program's DOS program takes turns with the Windows threads
    // (`turn_over`). A Win16 task's waits for its end, as it did before,
    // unless others run, and one that outlived the Windows programs has
    // none to take turns with.
    let alone = *session.from_task && cpu.bus.win32.dosvm.under.is_empty();
    let turns = !alone && (!cpu.bus.win32.processes.is_empty() || has_others(&cpu.bus.win32));
    let dosvm = &mut *cpu.bus.win32.dosvm;
    *dosvm.turn_began = cpu.bus.clock.now_micros();
    *dosvm.turn_due = if turns {
        cpu.bus.clock.now_micros() + DOS_TURN
    } else {
        0
    };
    let path = session.path.clone();
    dosvm.running = Some(session);
    if !cpu.bus.win32.dosvm.under.is_empty() {
        children::share_memory(cpu);
    }
    let end = cpu.bus.ram().len() as u32;
    let (_, free) = cpu.bus.xms.free_kb(end);
    let lent = started(&cpu.bus.win32).map(|s| *s.lent).sum::<u32>() / 1024;
    cpu.bus.log_string(&format!(
        "[W32] {path} starts, with {free} KB of extended memory free ({lent} KB lent by the \
         Windows programs)"
    ));
    cpu.bus.reschedule_timers();
    realmode::call(cpu, Frame::new(Kind::Exec, ctx), &rm, &[]);
}

/// The service that started a DOS program found a page missing and runs
/// again once it is there: the program it started doesn't, and the
/// service starts another.
pub fn discard_pending(cpu: &mut Cpu) {
    let Some(mut session) = cpu.bus.win32.dosvm.pending.take() else {
        return;
    };
    let _ = super::dos(cpu, |cpu| crate::mcb::free(&mut cpu.bus, session.block));
    standard::drop_unused(cpu, &session);
    session.let_go(&mut cpu.bus.win32);
    let objects = &mut cpu.bus.win32.objects;
    for id in [session.process, session.thread] {
        objects.release(id);
    }
    // The service runs again, and takes the foreground again.
    let taken = (*session.foreground, *session.foreground_window);
    super::user32::input::dos_program_undone(cpu, taken);
}

/// The foreground that the DOS program took goes back
/// (`user32::input::dos_program_ended`).
fn give_foreground_back(cpu: &mut Cpu, session: &Session) {
    give_back(cpu, (*session.foreground, *session.foreground_window));
}

fn give_back(cpu: &mut Cpu, taken: (u32, u32)) {
    super::user32::input::dos_program_ended(cpu, taken);
}

/// DOS's EXEC of the DOS program returned, with the real-mode context
/// `rm`: the program ended, or couldn't start. Its objects get its exit
/// code, what it may have left is put back, and the program that started
/// it goes on, in the context `frame` kept.
pub fn ended(cpu: &mut Cpu, frame: Frame, rm: &Context) {
    let Some(session) = cpu.bus.win32.dosvm.running.take() else {
        return;
    };
    std::mem::take(&mut *cpu.bus.win32.dosvm.typed).put(cpu);
    let dosvm = &mut *cpu.bus.win32.dosvm;
    *dosvm.turn_due = 0;
    *dosvm.screen = Vec::new();
    let desktop_wanted = std::mem::take(&mut *dosvm.desktop_wanted);
    let taken = (*session.foreground, *session.foreground_window);
    let code = if rm.eflags & CpuFlags::CF.bits() != 0 {
        cpu.bus.log_string(&format!(
            "[W32] {} can't start: DOS error {:X}",
            session.path,
            rm.gpr[EAX] & 0xFFFF
        ));
        1
    } else {
        // AH=4Dh's AL: the exit code it gave. COMMAND.COM's own is 0,
        // also a batch file's (cases c1, e1 and e2 of
        // fixtures/probe-dos-starts-windows).
        let code = (cpu.last_child_exit & 0xFF) as u32;
        cpu.bus.log_string(&format!(
            "[W32] {} ended with exit code {:X}",
            session.path, code
        ));
        code
    };
    let mut session = session;
    children::hand_on(&mut cpu.bus.win32, &mut session);
    session.let_go(&mut cpu.bus.win32);
    let _ = super::dos(cpu, |cpu| crate::mcb::free(&mut cpu.bus, session.block));
    standard::drop_unused(cpu, &session);
    let whole = session.parked().resume(cpu);
    memory_back(cpu, &session, whole);
    cpu.bus.set_a20(true);
    set_exit_codes(cpu, (session.process, session.thread), code);
    // The program outlived the Windows programs: there is nothing to go
    // back to.
    let under = resume_under(cpu);
    if under {
        children::share_memory(cpu);
    }
    if cpu.bus.win32.processes.is_empty() {
        if !(under && resume_after_last_process(cpu)) && !start_after_last_process(cpu) {
            super::end_session(cpu);
        }
        return;
    }
    if frame.ctx.seg[crate::cpu::Seg::CS as usize] & 3 == 3 {
        super::system::enter_user(cpu, &frame.ctx);
    } else {
        // It outlived the Windows programs, and then started one.
        super::thread::run_next(cpu);
    }
    cpu.bus.guest_paging = None;
    screen_back(cpu, session.desktop || desktop_wanted, taken);
}

/// The Windows programs get the screen and the foreground back from the
/// DOS program that ended: the modes DirectDraw and Glide set, the
/// desktop if it was shown or asked for, and the queue that had the
/// foreground (`taken`).
fn screen_back(cpu: &mut Cpu, desktop: bool, taken: (u32, u32)) {
    // The screen's painting reaches the programs' memory through their
    // page tables.
    let paging = cpu.bus.guest_paging.replace(cpu.guest_paging(true));
    super::ddraw::after_dos_program(cpu);
    if desktop {
        super::user32::paint::ensure_desktop(cpu);
    }
    cpu.bus.guest_paging = paging;
    give_back(cpu, taken);
    // The next program that waits may be due (`start_time`).
    if !cpu.bus.win32.dosvm.waiting.is_empty() {
        cpu.bus.reschedule_timers();
    }
    super::text_screen_free(cpu);
}

crate::state_fields!(Session {
    path,
    process,
    thread,
    block,
    vectors,
    desktop,
    psp,
    directories,
    machine,
    directory,
    lent,
    dpmi_kb,
    due,
    from_task,
    suspended,
    foreground,
    foreground_window,
    dta,
    exec_sp,
    exec_saved,
    children,
    dos_box,
    creator,
    console,
    child,
    std,
    ends,
});
crate::state_fields!(Machine {
    fpu,
    sse,
    pic,
    pit,
    mouse,
    memory,
});
crate::state_fields!(Processor {
    gpr,
    eip,
    flags,
    seg,
    cr,
    gdtr,
    idtr,
    ldtr,
    tr,
    cpl,
    halted,
    idle,
    hle_retry,
    bios_wait_until,
    a20,
    dta,
});
crate::state_fields!(Turn {
    processor,
    frames,
    vectors,
    psp,
    directories,
    machine,
    child_exit,
    typed,
});
crate::state_fields!(Typed {
    line,
    pending,
    scan,
});
crate::state_fields!(State {
    pending,
    waiting,
    running,
    took,
    parked,
    turn_due,
    turn_began,
    screen,
    desktop_wanted,
    under,
    environment,
    pipes,
    typed,
});
