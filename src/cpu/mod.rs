use bitflags::bitflags;
use iced_x86::MemorySize;
use std::collections::VecDeque;

use crate::bus::Bus;
use crate::f80::F80;
use crate::instr_cache::InstrCache;
use crate::shell::get_shell_code;

pub mod alu;
pub mod fault;
mod farxfer;
pub mod layout;
pub mod mem;
pub mod paging;
mod regs;
pub mod seg;
mod state;
pub mod task;
pub use fault::{CpuResult, Fault, IntSource};
pub use mem::{Access, MemRef};
pub use regs::{ATTR_DB, ATTR_G, Seg, SegCache};
pub use seg::Descriptor;

/// Where the shell runs: its code at SHELL_SEGMENT:0100, its line buffers
/// at 0200 and 0300, and its stack below SHELL_STACK, in the memory between
/// the BIOS data area and DOS's data (`dos_data::SEGMENT`), clear of the
/// interrupt vector table, whose vectors the BIOS and programs write.
pub const SHELL_SEGMENT: u16 = 0x0070;
pub const SHELL_STACK: u16 = 0x0F00;

/// The room an environment keeps for the program's path after it: a
/// DOS path, its count word and its terminator.
const MAX_PATH: usize = 128 + 3;

/// The CPU section's version that added where a service waits
/// (`Cpu::waits_at`).
pub const WAITS_SAVED: u16 = 5;

/// The value of the first variable `name`, in any case, in `environment`.
/// SET adds its own, in capitals, after one that Windows names in small
/// letters: on Windows 98 SE `%WINDIR%` stays Windows' folder after
/// `SET WINDIR=C:\X` in a DOS box (cases v1 and v2 of
/// fixtures/probe-dos-starts-windows).
pub fn variable<'a>(environment: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut variables = environment.iter();
    let found = variables.find(|(n, _)| n.eq_ignore_ascii_case(name));
    found.map(|(_, value)| value.as_str())
}

/// Where a program goes (see `load_executable`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    /// Started from the shell: above the resident programs, with all of
    /// conventional memory.
    Shell,
    /// Started by EXEC, into the block allocated for it at this PSP segment.
    Child(u16),
    /// Started from the shell, into the block allocated for it at this PSP
    /// segment: in upper memory with LOADHIGH, or below a resident program
    /// (`load_low`).
    Block(u16),
}

/// Where an MZ file's load module ends in the file (`bytes`, with at
/// least the header's first 10 bytes): at the end of its last 512-byte
/// page, or of the file if that comes first, and not before the header's
/// end. DOS reads whole pages: the count of bytes in the last page
/// (offset 2) takes no part. MS-DOS 4.0's EXEC (`exec_save_start`) sizes
/// the module as the pages less the header and reads that much, and
/// accepts a file that ends less than a page short of it. Stunt Island's
/// `STUNT.EXE` keeps the last 54 bytes of its start-up code past the
/// count of its last page, up to the end of the file (#2858). Bound
/// programs, such as DOS extenders, keep more data (their protected-mode
/// image) after the module, which they read from the file themselves. A
/// header of no pages counts the whole file.
pub(crate) fn mz_module_end(bytes: &[u8]) -> usize {
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let (pages, header) = (word(4), word(8) * 16);
    let end = match pages {
        0 => bytes.len(),
        p => p * 512,
    };
    end.clamp(header.min(bytes.len()), bytes.len())
}

/// The paragraphs DOS counts for an MZ file's load module: the header's
/// whole pages less the header, also where the file ends inside the last
/// page. MS-DOS 6.22 and Windows 98 SE give SMALL.EXE of
/// fixtures/probe-dos-resident-child AEh paragraphs so. A file that ends
/// before its last page counts up to the end of its own.
fn mz_module_paras(bytes: &[u8]) -> usize {
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let (pages, header) = (word(4), word(8) * 16);
    let end = match pages {
        0 => bytes.len(),
        p => (p * 512).min(bytes.len().next_multiple_of(512)),
    };
    end.saturating_sub(header).div_ceil(16)
}

/// The paragraphs a program needs to start: its PSP, its code, and for a
/// COM file 256 bytes of stack (fixtures/probe-dos-resident-child, `pl3s43`
/// and `pl3s44`: 208 to 256 bytes), for an EXE file the memory its header
/// asks for.
pub(crate) fn program_paras(bytes: &[u8]) -> u16 {
    if bytes.len() >= 0x20 && &bytes[0..2] == b"MZ" {
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
        (0x10 + mz_module_paras(bytes) + word(10)).min(0xFFFF) as u16
    } else {
        (0x10 + bytes.len().div_ceil(16) + 0x10).min(0x1000) as u16
    }
}

/// The block EXEC gives a program, when it is less than the largest free
/// one: for an EXE file its PSP, its image and MAXALLOC paragraphs, or the
/// MINALLOC ones if there are more. `None` for a COM file and for an EXE
/// file asking for no memory (load high), which get the whole block.
pub(crate) fn exec_block_paras(bytes: &[u8]) -> Option<u16> {
    if bytes.len() < 0x20 || &bytes[0..2] != b"MZ" {
        return None;
    }
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let (min_alloc, max_alloc) = (word(10), word(12));
    if min_alloc == 0 && max_alloc == 0 {
        return None;
    }
    let base = program_paras(bytes).saturating_sub(min_alloc);
    Some(base.saturating_add(max_alloc.max(min_alloc)))
}

/// FLAGS bits POPF and IRET load: CF, PF, AF, ZF, SF, TF, IF, DF, OF, IOPL
/// and NT.
const FLAGS16_WRITABLE: u32 = 0x7FD5;

/// The processor being emulated, each with what the one before it has
/// (`model >= CpuModel::I486`), except that a Pentium Pro has no MMX
/// (`has_mmx`), and that the P6 has none of what the K6-2 adds to the
/// Pentium MMX (`has_3dnow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CpuModel {
    I386,
    /// A 486DX: on-chip FPU, EFLAGS.AC, BSWAP/XADD/CMPXCHG/INVD/WBINVD/
    /// INVLPG, and no CPUID.
    I486,
    /// A Pentium as DOSBox-X has it: the 486's, CPUID (EFLAGS.ID) saying
    /// family 5, model 1, stepping 7 with an FPU, 4 MB pages, the time
    /// stamp counter, MSRs and CMPXCHG8B, and CR4 with its PSE and TSD
    /// bits. It has no virtual-8086 mode extensions.
    Pentium,
    /// A Pentium MMX (P55C): the Pentium's, MMX, and CPUID saying family
    /// 5, model 4, stepping 3.
    PentiumMmx,
    /// An AMD K6-2 (model 8, stepping 0): the Pentium MMX's, 3DNow! and
    /// SYSCALL/SYSRET with their MSRs (EFER, STAR) and the K6's write
    /// handling and test registers, and CPUID saying "AuthenticAMD",
    /// family 5, model 8 with the extended leaves of AMD's processor
    /// recognition note: the 3DNow! and SYSCALL features, the name and the
    /// L1 caches. It has no CMOVcc and no P6 instructions, as the real one.
    K6_2,
    /// A Pentium Pro as DOSBox-X's `ppro_slow` has it: the Pentium's (no
    /// MMX), CMOVcc, FCMOVcc, FCOMI/FUCOMI and their popping forms, the
    /// hinting NOPs (0F 18 to 0F 1E), the local APIC base and microcode
    /// revision MSRs, and CPUID saying family 6, model 1, stepping 2.
    PentiumPro,
    /// A Pentium II (Klamath) as DOSBox-X's `pentium_ii` has it: the
    /// Pentium Pro's, MMX, SYSENTER/SYSEXIT with their MSRs, and CPUID
    /// saying family 6, model 3, stepping 3.
    PentiumII,
    /// A Pentium III (Katmai): the Pentium II's, SSE with its XMM
    /// registers and MXCSR, FXSAVE/FXRSTOR, CR4's OSFXSR and OSXMMEXCPT,
    /// the processor serial number, and CPUID saying family 6, model 7,
    /// stepping 3 with the cache descriptors of its 512 KB L2.
    PentiumIII,
}

impl CpuModel {
    pub const ALL: [CpuModel; 8] = [
        CpuModel::I386,
        CpuModel::I486,
        CpuModel::Pentium,
        CpuModel::PentiumMmx,
        CpuModel::K6_2,
        CpuModel::PentiumPro,
        CpuModel::PentiumII,
        CpuModel::PentiumIII,
    ];

    /// The EFLAGS bits a program may change beyond the 386's: AC on a 486,
    /// and ID too on a Pentium and later, whose toggling tells that CPUID
    /// is there.
    pub fn eflags_extra(self) -> u32 {
        match self {
            CpuModel::I386 => 0,
            CpuModel::I486 => CpuFlags::AC.bits(),
            _ => CpuFlags::AC.bits() | CpuFlags::ID.bits(),
        }
    }

    /// The clock rate the time stamp counter runs at while the speed
    /// changes as it runs (`Cpu::set_tsc_speed`): one of the fastest the
    /// model's line came in. None without a time stamp counter.
    pub fn tsc_hz(self) -> Option<u64> {
        let mhz = match self {
            CpuModel::I386 | CpuModel::I486 => return None,
            CpuModel::Pentium | CpuModel::PentiumPro => 200,
            CpuModel::PentiumMmx => 233,
            CpuModel::PentiumII => 450,
            CpuModel::K6_2 => 550,
            CpuModel::PentiumIII => 600,
        };
        Some(mhz * 1_000_000)
    }

    /// The least speed `cycles=auto` gives a protected-mode program, in
    /// instructions per ms: a quarter of the clock `tsc_hz` gives the
    /// model (50,000 for a Pentium, 112,500 for a Pentium II), since its
    /// programs were written for that much. The 386 and 486 have none
    /// beyond `autospeed`'s own.
    pub fn auto_least(self) -> u32 {
        self.tsc_hz().map_or(0, |hz| (hz / 4_000) as u32)
    }

    /// The most `cycles=auto` gives a real-mode program for its frames, in
    /// instructions per ms: what the model ran. `autospeed`'s least speed
    /// for protected mode, 20,000, is a 486 at 25 MHz, 800 instructions per
    /// ms for each MHz. At that rate the 486DX2-66, the 486 most PCs of
    /// 1993 and 1994 had, runs 52,800. The 386 does about half the 486's
    /// work a clock, so a 386DX-40 runs 16,000. The Pentium does about
    /// twice the 486's, 320,000 at its 200 MHz (`tsc_hz`), and the later
    /// models more still: they have none here, and an old program stays
    /// within what the recompiler gives it (`autospeed::REAL_HOST_MOST`). A
    /// real-mode game paces its main loop by the timer ticks a pass takes,
    /// and at a speed past its CPU's a pass can end inside one tick:
    /// Ultimate Domain divides by the count (#1813).
    pub fn auto_real_most(self) -> Option<u32> {
        match self {
            CpuModel::I386 => Some(16_000),
            CpuModel::I486 => Some(52_800),
            _ => None,
        }
    }

    /// The family, model and stepping CPUID reports, which DX also holds
    /// after a reset.
    pub fn signature(self) -> u32 {
        match self {
            CpuModel::I386 => 0x0303,
            CpuModel::I486 => 0x0402,
            CpuModel::Pentium => 0x0517,
            CpuModel::PentiumMmx => 0x0543,
            CpuModel::K6_2 => 0x0580,
            CpuModel::PentiumPro => 0x0612,
            CpuModel::PentiumII => 0x0633,
            CpuModel::PentiumIII => 0x0673,
        }
    }

    /// The CPU's name as people know it.
    pub fn describe(self) -> &'static str {
        match self {
            CpuModel::I386 => "386",
            CpuModel::I486 => "486",
            CpuModel::Pentium => "Pentium",
            CpuModel::PentiumMmx => "Pentium MMX",
            CpuModel::K6_2 => "K6-2",
            CpuModel::PentiumPro => "Pentium Pro",
            CpuModel::PentiumII => "Pentium II",
            CpuModel::PentiumIII => "Pentium III",
        }
    }

    /// The most RAM in MB (`memsize`) a machine with this CPU takes, as
    /// the motherboards of its day did: 64 MB on a 386, 128 MB on a 486,
    /// 256 MB on a Pentium (430FX/VX) and 512 MB on a Pentium MMX (430HX).
    /// A K6-2's Super 7 board (MVP3, Aladdin V) and a Pentium Pro, Pentium
    /// II or Pentium III board (440FX, 440BX) take 768 MB or 1 GB, which
    /// `MAX_MEMSIZE` keeps to 512 MB.
    pub fn max_memsize(self) -> usize {
        match self {
            CpuModel::I386 => 64,
            CpuModel::I486 => 128,
            CpuModel::Pentium => 256,
            CpuModel::PentiumMmx
            | CpuModel::K6_2
            | CpuModel::PentiumPro
            | CpuModel::PentiumII
            | CpuModel::PentiumIII => 512,
        }
    }

    /// The family: 3, 4, 5 or 6.
    pub fn family(self) -> u8 {
        (self.signature() >> 8) as u8
    }

    /// Whether it runs MMX instructions: a Pentium MMX, a K6-2, a Pentium
    /// II or a Pentium III.
    pub fn has_mmx(self) -> bool {
        matches!(self, CpuModel::PentiumMmx | CpuModel::K6_2 | CpuModel::PentiumII | CpuModel::PentiumIII)
    }

    /// Whether it is AMD's, which CPUID says with "AuthenticAMD" and its
    /// extended leaves: a K6-2.
    pub fn is_amd(self) -> bool {
        self == CpuModel::K6_2
    }

    /// Whether it runs 3DNow! instructions, FEMMS and PREFETCH(W), and
    /// SYSCALL/SYSRET: a K6-2.
    pub fn has_3dnow(self) -> bool {
        self == CpuModel::K6_2
    }

    /// Whether it runs SSE instructions and FXSAVE/FXRSTOR: a Pentium III.
    pub fn has_sse(self) -> bool {
        self >= CpuModel::PentiumIII
    }

    /// Whether it is a P6 (family 6: a Pentium Pro, II or III), with
    /// CMOVcc, FCMOVcc and FCOMI.
    pub fn is_p6(self) -> bool {
        self >= CpuModel::PentiumPro
    }

    /// Whether it has CR4.PCE and RDPMC: a Pentium MMX or a P6 (Intel SDM
    /// Vol. 2B `RDPMC`, Vol. 3A §2.5). Original Pentium and AMD K6-2 leave
    /// CR4 bit 8 reserved (AMD-K6-2 Processor Data Sheet, pub. 21850).
    pub fn has_rdpmc(self) -> bool {
        self.is_p6() || self == CpuModel::PentiumMmx
    }
}

/// Which core runs the instructions (the `core` setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoreMode {
    /// The dynamic recompiler where translated code can run on this host
    /// (`dynrec::usable`), else the interpreter.
    #[default]
    Auto,
    /// The dynamic recompiler throughout.
    Dynamic,
    /// The interpreter throughout.
    Normal,
}

impl CoreMode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(CoreMode::Auto),
            "dynamic" => Ok(CoreMode::Dynamic),
            "normal" => Ok(CoreMode::Normal),
            _ => Err(format!("invalid core '{}': expected auto, dynamic or normal", value.trim())),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CoreMode::Auto => "auto",
            CoreMode::Dynamic => "dynamic",
            CoreMode::Normal => "normal",
        }
    }

    /// The core a new CPU starts with: `RUST_DOS_CORE` from the
    /// environment if it names one (the tests run on either core that
    /// way), otherwise the interpreter. The front ends set the configured
    /// one.
    fn initial() -> Self {
        std::env::var("RUST_DOS_CORE").ok().and_then(|v| CoreMode::parse(&v).ok()).unwrap_or(CoreMode::Normal)
    }
}

/// What the Pentium III adds to the CPU's state: XMM0-XMM7, MXCSR, and
/// whether the processor serial number was switched off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sse {
    pub xmm: [u128; 8],
    pub mxcsr: u32,
    /// Set by a write of bit 21 to MSR 119h, which only a reset clears:
    /// CPUID then has no serial number (leaf 3) to give.
    pub psn_off: bool,
}

impl Default for Sse {
    /// The state after a reset: the registers 0, all exceptions masked,
    /// rounding to nearest, and the serial number there.
    fn default() -> Self {
        Sse { xmm: [0; 8], mxcsr: crate::instructions::sse::float::MXCSR_DEFAULT, psn_off: false }
    }
}

/// The model-specific registers a K6-2 holds what was written to: the
/// machine check address and type (0, 1), test register 12 (0Eh), the
/// extended feature enables (EFER, C0000080h), the SYSCALL/SYSRET target
/// (STAR, C0000081h) and the write handling control (WHCR, C0000082h).
/// A reset clears them all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct K6Msrs {
    pub mcar: u64,
    pub mctr: u64,
    pub tr12: u64,
    pub efer: u64,
    pub star: u64,
    pub whcr: u64,
}

/// A descriptor table register (GDTR, IDTR): base address and limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescTable {
    pub base: u32,
    pub limit: u16,
}

/// Whether the instruction that starts `bytes`, decoded as 16-bit code,
/// has an operand-size or address-size prefix (66h, 67h) among its
/// prefixes: it uses 32-bit operands or addresses, which only a 386 or
/// better has (`Cpu::code386`).
pub fn sized_for_386(bytes: &[u8]) -> bool {
    for &byte in bytes {
        match byte {
            0x66 | 0x67 => return true,
            0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65 | 0xF0 | 0xF2 | 0xF3 => {}
            _ => return false,
        }
    }
    false
}

/// Whether the 16-bit instruction at `phys`, whose bytes start `bytes`,
/// is a program's 386 code (`sized_for_386`). The ROMs' code isn't: it
/// is the emulator's or a card's, which runs for any program, as the
/// mouse driver's event handler stub (`mouse::CALLBACK_STUB`) does with
/// its PUSHAD for any game that installs a handler.
pub fn program_386_code(phys: usize, bytes: &[u8]) -> bool {
    !crate::bus::Bus::is_rom(phys) && sized_for_386(bytes)
}

/// CR0 bits.
pub const CR0_PE: u32 = 0x0000_0001;
pub const CR0_MP: u32 = 0x0000_0002;
pub const CR0_EM: u32 = 0x0000_0004;
pub const CR0_TS: u32 = 0x0000_0008;
pub const CR0_ET: u32 = 0x0000_0010;
/// 486: numeric errors through #MF rather than IRQ 13.
pub const CR0_NE: u32 = 0x0000_0020;
/// 486: write protection of read-only pages against supervisor code.
pub const CR0_WP: u32 = 0x0001_0000;
/// 486: alignment checks.
pub const CR0_AM: u32 = 0x0004_0000;
/// 486: cache control.
pub const CR0_NW: u32 = 0x2000_0000;
pub const CR0_CD: u32 = 0x4000_0000;
pub const CR0_PG: u32 = 0x8000_0000;

/// CR4 bits (Pentium): RDTSC only at level 0 (TSD), and 4 MB pages (PSE).
pub const CR4_TSD: u32 = 0x0000_0004;
pub const CR4_PSE: u32 = 0x0000_0010;
/// CR4 bit (Pentium MMX, P6): RDPMC allowed at any privilege level (PCE).
pub const CR4_PCE: u32 = 0x0000_0100;
/// CR4 bits (Pentium III): the system saves the SSE state with FXSAVE, so
/// SSE instructions run (OSFXSR), and handles #XM, so unmasked SSE
/// exceptions raise it rather than #UD (OSXMMEXCPT).
pub const CR4_OSFXSR: u32 = 0x0000_0200;
pub const CR4_OSXMMEXCPT: u32 = 0x0000_0400;

// FPU Tag Word Values
pub const FPU_TAG_EMPTY: u8 = 1;
pub const FPU_TAG_VALID: u8 = 0;
/// Whether translated MMX instructions leave the FPU registers' doubles
/// out (`Cpu::fpu_late`): on x86-64 hosts. ARM64 hosts run them in their
/// handlers, which make each double on every host, and nothing sets
/// `fpu_late` there.
const FPU_LATE_DOUBLES: bool = cfg!(all(dynrec, target_arch = "x86_64"));
/// The real indefinite as a double (`F80::get_f64` of it): what an empty
/// register reads as.
pub const FPU_INDEFINITE_F64: f64 = f64::from_bits(0xFFF8_0000_0000_0000);

// Constants for Flag Bits
bitflags! {
    /// EFLAGS. Transparent, so the dynamic recompiler's code reads and
    /// writes it as the u32 it is.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[repr(transparent)]
    pub struct CpuFlags: u32 {
        const CF = 0x0001;
        /// Bit 1 reads as 1 on every x86.
        const R1 = 0x0002;
        const PF = 0x0004;
        const AF = 0x0010;
        const ZF = 0x0040;
        const SF = 0x0080;
        const DF = 0x0400; // Bit 10
        const IF = 0x0200;
        const TF = 0x0100;
        const OF = 0x0800;
        /// I/O privilege level (bits 12-13), nested task, and the 386
        /// EFLAGS bits: resume, virtual-8086 mode, alignment check (486)
        /// and the CPUID bit (Pentium).
        const IOPL = 0x3000;
        const NT = 0x4000;
        const RF = 0x0001_0000;
        const VM = 0x0002_0000;
        const AC = 0x0004_0000;
        const ID = 0x0020_0000;
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct FpuFlags: u16 {
        // Condition Codes
        const C0 = 0x0100;
        const C1 = 0x0200;
        const C2 = 0x0400; // Bit 10
        const C3 = 0x4000; // Bit 14

        // Exception Flags (Bits 0-5)
        const IE = 0x0001; // Invalid Operation
        const DE = 0x0002; // Denormalized Operand
        const ZE = 0x0004; // Zero Divide
        const OE = 0x0008; // Overflow
        const UE = 0x0010; // Underflow
        const PE = 0x0020; // Precision

        // Status Bits
        const SF = 0x0040; // Stack Fault
        const ES = 0x0080; // Error Summary Status
        const B  = 0x8000; // Busy bit

        // A helper group for FNCLEX
        const EXCEPTIONS = Self::IE.bits() | Self::DE.bits() | Self::ZE.bits() |
                           Self::OE.bits() | Self::UE.bits() | Self::PE.bits() |
                           Self::SF.bits() | Self::ES.bits() | Self::B.bits();
    }
}

/// In declared order (`repr(C)`), so that the fields translated code uses
/// most come first, together: the AArch64 recompiler reaches them with one
/// base register and a 12-bit offset (`dynrec::a64`), which the compiler's
/// own order of the fields didn't keep on every target.
#[repr(C)]
pub struct Cpu {
    /// EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI (see `regs.rs` accessors).
    pub(crate) gpr: [u32; 8],
    eip: u32,
    flags: CpuFlags,
    /// ES, CS, SS, DS, FS, GS.
    seg: [SegCache; 6],
    /// Current privilege level: 0 in real mode, 3 in virtual-8086 mode,
    /// in protected mode that of the code segment.
    pub cpl: u8,
    /// Instructions (including emulator service traps) run since start, not
    /// counting interrupt entries or time skipped while halted.
    pub executed: u64,
    // FPU State
    fpu_stack: crate::f80::FpuRegs,
    pub fpu_top: usize,
    fpu_flags: FpuFlags,
    pub fpu_control: u16,
    pub fpu_tags: [u8; 8],

    pub model: CpuModel,
    _to_fpu_late: [u8; 2],
    /// Whether `fpu_stack` may lack doubles (`FPU_LATE_DOUBLES`). Where it
    /// is false, each register's is there, whatever its tag. Only
    /// translated MMX code sets it. In the byte before `cr0`, so that
    /// translated FPU code tests it with CR0's EM and TS at once
    /// (`x64::Gen::fpu_guard`).
    fpu_late: bool,
    pub cr0: u32,
    pub cr2: u32,
    pub cr3: u32,
    /// CR4 (Pentium): `CR4_TSD` and `CR4_PSE`, and on a Pentium III
    /// `CR4_OSFXSR` and `CR4_OSXMMEXCPT`.
    pub cr4: u32,
    /// What the time stamp counter (Pentium) adds to the instruction
    /// clock, which it counts (see `tsc`).
    pub tsc_offset: u64,
    /// The Pentium's performance monitoring MSRs: the control and event
    /// select (11h) and the two counters (12h, 13h), which hold what was
    /// written to them.
    pub perf_msrs: [u64; 3],
    /// The Pentium II's SYSENTER MSRs: the code selector (174h), the stack
    /// pointer (175h) and the instruction pointer (176h) SYSENTER loads.
    pub sysenter: [u32; 3],
    /// The Pentium III's SSE registers, MXCSR and serial number switch.
    pub sse: Sse,
    /// The K6-2's model-specific registers.
    pub k6: K6Msrs,
    /// Debug registers. The instruction breakpoints DR7 enables raise
    /// debug exceptions (`instruction_breakpoint`); data and I/O
    /// breakpoints are stored, with nothing behind them. DR6 and DR7
    /// are held without the reserved bits the processor fixes, and MOV
    /// reads them with those bits (`read_debug_reg`). DR4 and DR5 go
    /// unused: MOV reaches DR6 and DR7 through them (`debug_reg_index`).
    pub dr: [u32; 8],
    pub gdtr: DescTable,
    pub idtr: DescTable,
    /// The local descriptor table and task register: selector and
    /// descriptor cache.
    pub ldtr: SegCache,
    pub tr: SegCache,
    /// Page translations, see `paging.rs`.
    pub tlb: paging::Tlb,

    pub bus: Bus,
    pub state: CpuState,
    pub pending_command: Option<String>,
    /// The lines typed at the prompt, for Up and Down. They stay while
    /// programs run and the shell is loaded again.
    pub shell_history: crate::cmdline::history::ShellHistory,
    /// Where Tab left the line at the prompt, for Tab again.
    pub shell_completion: Option<crate::cmdline::complete::Completion>,
    /// The line being typed at the prompt.
    pub line_editor: Option<crate::cmdline::LineEditor>,
    /// How the prompt suggests, colours and keeps its history.
    pub shell_settings: crate::cmdline::settings::ShellSettings,
    /// What PAUSE or CHOICE waits for; batch lines wait with it.
    pub shell_wait: Option<crate::shell::ShellWait>,
    /// Where the prompt was printed, (column, row), while a line is typed
    /// after it.
    pub shell_prompt_at: Option<(u8, u8)>,
    /// What EDIT cut or copied, for pasting in this EDIT or the next.
    pub edit_clipboard: Vec<u8>,
    /// RC while a command line it left to run runs, to come back after.
    pub rc_resume: Option<crate::rc_command::RcWait>,
    /// The PSP of the program the shell started last, 0 at the prompt: what
    /// a stopped program had, `load_shell` frees, also where it is in the
    /// free memory below a TSR.
    pub shell_program: u16,
    /// The prompt's side of asking the almanac for a program's settings.
    pub almanac: crate::almanac::Shell,
    /// How the session started, for a reboot to start it again.
    pub startup: crate::boot::Startup,
    /// Set by a reset of the built-in DOS (`bios::post`) with the state
    /// RebootShell: the machine reboots instead of only the shell
    /// starting again.
    pub reboot: bool,
    /// Set with the state RebootShell by the shell's program as it ends
    /// itself (AH=4Ch, 31h and their like) or DOS ends it at a divide
    /// overflow: `load_shell` then leaves DOS's memory as it is, and starts
    /// it over in every other case.
    pub ended_itself: bool,
    /// Set when the DPMI host ends a client that can't go on: DOS's memory
    /// starts over once the shell is back, though DOS ends the program.
    pub client_aborted: bool,
    /// The secondary COMMAND.COMs running, the innermost last.
    pub secondary_shells: Vec<crate::command_com::SecondaryShell>,
    /// Set while a command line of a secondary COMMAND.COM runs: what it
    /// asks the shell's program to do.
    pub secondary: Option<crate::command_com::Dispatch>,
    /// What a built-in command prints while its output is redirected
    /// (`>file`), instead of the screen.
    pub stdout_capture: Option<Vec<u8>>,
    /// The entries in DOS's file table for the standard input, output and
    /// error of the secondary COMMAND.COM whose command line runs, where
    /// they aren't the console: it reads its lines there, and what it and
    /// its built-in commands print goes there.
    pub shell_files: [Option<u16>; 3],
    /// The host's terminal as the console (`rust-dos run`): what DOS
    /// prints goes to it as well as to the screen.
    pub host_console: Option<HostConsole>,
    /// The BIOS's power-on self test before DOS starts (`post`).
    pub post_mode: crate::post::PostMode,
    /// What a built-in command reads while its input is redirected
    /// (`<file`, or a pipe); None for the keyboard.
    pub stdin_redirect: Option<Vec<u8>>,
    /// The batch files running, whose lines are dispatched as if typed
    /// at the prompt while the shell is idle (no child program on the
    /// process_stack and CS still in shell-land), and ECHO.
    pub batch: crate::batch::Batch,
    /// The master environment (SET, PATH), in order. Programs started from
    /// the shell get a copy.
    pub environment: Vec<(String, String)>,
    /// The variables the settings keep in the environment.
    pub env_injector: crate::env_inject::EnvInjector,
    pub current_psp: u16,
    pub heap_pointer: u16,
    /// MCB segment where memory above the TSRs kept resident from the shell
    /// begins; the first MCB when there are none. Programs started from
    /// the shell load right above it.
    pub resident_end: u16,
    /// The PSPs of the TSRs kept resident with a block in upper memory:
    /// those loaded there (LOADHIGH), and those in conventional memory that
    /// allocated one.
    pub resident_upper: Vec<u16>,
    /// Exit code (AL) and termination type (AH) of the most recently terminated
    /// child process. Read-and-clear by INT 21h AH=4Dh. Termination type:
    /// 0 = normal (INT 21 AH=4C), 1 = Ctrl-C, 2 = critical error, 3 = TSR.
    pub last_child_exit: u16,
    /// The exit code of the last program started from the shell, which
    /// IF ERRORLEVEL tests.
    pub errorlevel: u8,
    /// The program running, as DOS started it (`KEEN4E.EXE`), for what a
    /// save state says it was saved in; empty at the prompt.
    pub program: String,
    /// Error code of the last failed DOS call, for INT 21h AH=59h.
    pub last_dos_error: u16,
    /// Scan code of an extended key whose 00h the console functions of
    /// INT 21h have returned, for the next read.
    pub con_pending_scan: Option<u8>,
    /// The line being typed for INT 21h AH=0Ah or a read of CON.
    pub con_line: Option<crate::interrupts::int21::ConLine>,
    /// What is left of the last line read from CON, for the next reads.
    pub con_pending: VecDeque<u8>,
    /// ANSI.SYS's state in the console output: the colours of the text,
    /// and a sequence part written.
    pub ansi: crate::video::ansi::Ansi,
    /// Memory allocation strategy (INT 21h AH=58h).
    pub alloc_strategy: u16,
    /// End of an INT 15h AH=86h wait in progress, in PIT ticks.
    pub bios_wait_until: Option<u64>,

    pub process_stack: Vec<ProcessContext>,
    /// How many programs have been loaded, for telling whether a game's
    /// commands started one (`games::ActiveGame::done`).
    pub programs_loaded: u64,
    /// Whose the last command line is, for what it may do with the host.
    pub actor: crate::host_guard::Actor,
    /// A program has run in this machine, or a state was loaded: what is
    /// typed can be the program's from then on.
    pub guest_ran: bool,
    /// The programs started and ended, for the debugger.
    pub programs: ProgramEvents,
    /// Set by STI, MOV SS and POP SS: hardware interrupts wait until the
    /// next instruction has run.
    pub irq_shadow: bool,
    /// Hardware interrupts delivered so far, with the mouse handler calls
    /// and typed keystrokes that stand in for one: the debugger tells by
    /// it whether one ended a HLT during a call.
    pub interrupts_taken: u64,
    /// The mouse as it was when the CPU halted (`exec::mouse_moved`).
    pub halt_mouse: (i32, i32, u8, i16, i16),
    /// Decoded instructions, see `instr_cache.rs`.
    pub decode_cache: InstrCache,
    /// Vectors that software interrupts found at 0000:0000, logged once each.
    null_interrupts: [u64; 4],
    /// Switches between real and protected mode (CR0.PE changes).
    pub mode_switches: u64,
    /// Exceptions raised since start, and the most recent ones.
    pub exceptions: u64,
    pub exception_log: VecDeque<fault::ExceptionRecord>,
    /// How many lines the log has for each place exceptions were raised
    /// at (vector, CS, EIP), and how many places each vector has.
    exception_places: std::collections::HashMap<(u8, u16, u32), u8>,
    exception_places_per_vector: [u16; 32],
    /// Set by BIOS services that wait for input (INT 16h with an empty
    /// keyboard buffer). The main loop then skips ahead to the next timer
    /// event instead of spinning through the retry loop, like it does for HLT.
    pub idle: bool,
    /// Set by a BIOS or DOS service that has to wait (for a keystroke): the
    /// service trap runs again instead of returning to the caller.
    pub hle_retry: bool,
    /// The CS and EIP of the trap of the BIOS or DOS service that had to
    /// wait last and runs again, and whether it waits for a key
    /// (`waiting_service`). `hle_retry` and `idle` say so only until the
    /// trap is done.
    pub waits_at: crate::savestate::Since<WAITS_SAVED, Option<(u16, u32, bool)>>,
    /// The core that runs instructions, see `dynamic_active`.
    pub core: CoreMode,
    /// A program switched to protected mode since it started: `cycles=auto`
    /// runs it at max speed until it ends.
    pub pm_latched: bool,
    /// How many instructions of 16-bit code with an operand-size or
    /// address-size prefix (66h, 67h) the running program has run since
    /// it started, counted where they are decoded (`exec::decode_cached`,
    /// and the recompiler's `translate` and `jit_revalidate`), so the
    /// instructions that run from the caches pay nothing for it, and only
    /// outside the ROMs (`program_386_code`). A program with many was
    /// written for a 386 or better, as a protected-mode one was, and
    /// `cycles=auto` gives it the least speed of those
    /// (`AutoSpeed::set_code386`). A program EXEC starts begins at 0, and
    /// its parent's count comes back when it ends
    /// (`ProcessContext::code386`): the parent's code, decoded before,
    /// may not be decoded again. Not in save states: the caches are
    /// emptied after a load, and the decodes after it count again.
    pub code386: u32,
    /// The protected-mode system halted much of the time since the program
    /// switched (an idle loop, as Windows 9x's): `cycles=auto` then takes a
    /// program that keeps it from halting for one at work. Goes with
    /// `pm_latched`, and into save states.
    pub os_idles: bool,
    /// REP MOVS and STOS do the iterations that stay in plain RAM at once,
    /// REPE and REPNE CMPS and SCAS skip those that go on to the next, and
    /// REP INSW or INSD of an IDE hard disk's block into it goes at once
    /// too (`instructions::string`). Off, they go one at a time, which
    /// tests compare them with.
    pub string_bulk: bool,
    /// The FPU adds and subtracts doubles as the host does, not 80 bits
    /// (`fpu=fast`, not exact); set with `set_fpu_fast`.
    pub fpu_fast: bool,
    /// Data segment loads in protected mode that went through, to load the
    /// same selectors again quickly (see `seg::SegLoad`).
    pub(crate) seg_loads: [seg::SegLoad; seg::SEG_LOADS],
    /// The dynamic recompiler's translated code, see `dynrec`.
    pub dynrec: crate::dynrec::DynState,
}

#[derive(PartialEq, Debug)]
#[allow(dead_code)]
pub enum CpuState {
    Running,
    Halted,
    RebootShell,
}

/// The architectural register state: general-purpose registers, EIP,
/// EFLAGS and the segment registers with their descriptor caches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuSnapshot {
    pub gpr: [u32; 8],
    pub eip: u32,
    pub flags: CpuFlags,
    pub seg: [SegCache; 6],
}

/// The FPU's state as `Cpu::idle_key` compares it: the registers' bits.
#[derive(Clone, PartialEq)]
pub struct FpuKey {
    pub regs: crate::f80::FpuBits,
    pub top: usize,
    pub control: u16,
    pub status: u16,
    pub tags: [u8; 8],
}

/// Programs DOS started and ended, for the debugger to stop at
/// (`debug::DebugHub`).
#[derive(Debug, Clone, Default)]
pub struct ProgramEvents {
    /// Programs loaded and about to run, and the last one's entry point
    /// (physical and CS:IP), name and PSP.
    pub started: u64,
    pub entry: usize,
    pub entry_cs_ip: (u16, u16),
    pub name: String,
    pub psp: u16,
    /// Programs that ended, and how the last one did.
    pub ended: u64,
    pub last_exit: Option<ProgramExit>,
    /// Programs started and not yet ended: the ones a shell reload ends
    /// without an exit of their own (`Cpu::note_abort`).
    pub running: u32,
    /// Processes of the built-in Windows that ended, its sessions'
    /// last ones among them: the debugger drops the breakpoints and
    /// watchpoints it keeps in their address spaces.
    pub processes_ended: u64,
}

/// How a program ended.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramExit {
    pub name: String,
    /// The exit code (AL of INT 21h AH=4Ch or 31h; 0 for INT 20h), or
    /// None for a program the emulator ended (`Cpu::note_abort`).
    pub code: Option<u8>,
    /// It stayed resident (INT 21h AH=31h).
    pub resident: bool,
}

/// The host's terminal as DOS's console (`rust-dos run`): what is printed
/// on the screen through DOS and the video BIOS, kept for the host's
/// standard output, or its standard error for handle 2.
#[derive(Debug, Default)]
pub struct HostConsole {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Output goes to `stderr` (a write to handle 2).
    pub to_stderr: bool,
    /// Output isn't kept: the echo of keys typed.
    pub muted: bool,
    /// The host's standard input has ended, and with it the keys: reading
    /// CON gets to the end of the file.
    pub input_ended: bool,
    /// A command line's program wasn't found.
    pub not_found: bool,
}

impl HostConsole {
    pub fn write(&mut self, bytes: &[u8]) {
        if self.muted {
            return;
        }
        if self.to_stderr { &mut self.stderr } else { &mut self.stdout }.extend_from_slice(bytes);
    }
}

/// A parent process's state while its child runs (INT 21h AH=4Bh).
#[derive(Debug, Clone)]
pub struct ProcessContext {
    pub regs: CpuSnapshot,
    pub psp: u16,
    /// The PSP of the process EXEC started in its place, which returns
    /// here when it ends (0 before it is loaded), and where that PSP is in
    /// physical memory (`Cpu::psp_address`): the processes of Windows'
    /// virtual machines can have their PSPs at the same segment.
    pub child: u16,
    pub child_at: u32,
    pub heap_pointer: u16,
    /// The parent's DTA (segment, offset), which the child's replaces.
    pub dta: (u16, u16),
    /// The parent's name (`Cpu::program`).
    pub program: String,
    /// The parent's count of 32-bit code (`Cpu::code386`). Not in save
    /// states, as that isn't either: after a load the parent's code is
    /// decoded again when it runs.
    pub code386: u32,
}

use std::path::PathBuf;

/// The environment at startup. BLASTER, ULTRASND and ULTRADIR advertise
/// the sound cards' resources as SET lines in AUTOEXEC.BAT would (the
/// configuration can change the cards).
fn default_environment() -> Vec<(String, String)> {
    let gus = crate::ultrasnd::installed(crate::gus::GusConfig::default());
    vec![
        // Z: holds COMMAND.COM, as in DOSBox.
        ("PATH".to_string(), "C:\\;Z:\\".to_string()),
        ("COMSPEC".to_string(), "Z:\\COMMAND.COM".to_string()),
        ("BLASTER".to_string(), crate::sb::SbConfig::default().blaster()),
        ("ULTRASND".to_string(), gus.ultrasnd()),
        ("ULTRADIR".to_string(), gus.ultradir()),
    ]
}

impl Cpu {
    /// A CPU on a machine with the default amount of RAM.
    pub fn new(root_path: PathBuf) -> Box<Self> {
        Self::with_bus(Bus::new(root_path))
    }

    /// A CPU on a machine with `memory_mb` MB of RAM.
    pub fn with_memory(root_path: PathBuf, memory_mb: usize) -> Box<Self> {
        Self::with_bus(Bus::with_memory(root_path, memory_mb))
    }

    /// The machine goes on the heap where it is made, and is handed on
    /// as a box: with the bus inside it (the recompiled code reaches the
    /// bus's fields from the CPU's address) it is about 160 KB, and every
    /// frame that held one by value, or moved it, took that much more
    /// stack (#1196).
    fn with_bus(bus: Bus) -> Box<Self> {
        let resident_end = crate::mcb::first_mcb(&bus);
        Box::new(Self {
            gpr: [0; 8],
            eip: 0x100,
            seg: [SegCache::real(0); 6],
            model: CpuModel::I486,
            cr0: CR0_ET,
            cr2: 0,
            cr3: 0,
            cr4: 0,
            tsc_offset: 0,
            perf_msrs: [0; 3],
            sysenter: [0; 3],
            sse: Sse::default(),
            k6: K6Msrs::default(),
            dr: [0; 8],
            gdtr: DescTable { base: 0, limit: 0xFFFF },
            idtr: DescTable { base: 0, limit: 0x3FF },
            ldtr: SegCache::null(0),
            tr: SegCache::null(0),
            cpl: 0,
            tlb: paging::Tlb::default(),
            bus,
            flags: CpuFlags::from_bits_truncate(0x0202), // Default Flag State: bit 1 reserved, IF=1
            state: CpuState::Running,
            pending_command: None,
            shell_history: Default::default(),
            shell_completion: None,
            line_editor: None,
            shell_settings: Default::default(),
            shell_wait: None,
            shell_prompt_at: None,
            edit_clipboard: Vec::new(),
            rc_resume: None,
            shell_program: 0,
            almanac: Default::default(),
            startup: crate::boot::Startup::default(),
            reboot: false,
            ended_itself: false,
            client_aborted: false,
            secondary_shells: Vec::new(),
            secondary: None,
            stdout_capture: None,
            shell_files: [None; 3],
            host_console: None,
            post_mode: crate::post::PostMode::Off,
            stdin_redirect: None,
            batch: crate::batch::Batch::default(),
            environment: default_environment(),
            env_injector: Default::default(),
            fpu_stack: crate::f80::FpuRegs::default(),
            _to_fpu_late: [0; 2],
            fpu_late: false,
            fpu_top: 0,
            fpu_flags: FpuFlags::from_bits_truncate(0x0000),
            fpu_control: 0x037F, // Default Control Word
            fpu_tags: [FPU_TAG_EMPTY; 8],
            current_psp: 0, // Will be set by loader
            heap_pointer: 0x2000,
            resident_end,
            resident_upper: Vec::new(),
            last_child_exit: 0,
            errorlevel: 0,
            program: String::new(),
            last_dos_error: 0,
            con_pending_scan: None,
            con_line: None,
            con_pending: VecDeque::new(),
            ansi: Default::default(),
            alloc_strategy: 0,
            bios_wait_until: None,
            process_stack: Vec::new(),
            programs_loaded: 0,
            actor: Default::default(),
            guest_ran: false,
            programs: ProgramEvents::default(),
            irq_shadow: false,
            interrupts_taken: 0,
            halt_mouse: (0, 0, 0, 0, 0),
            // 64K direct-mapped slots (~3.5 MB): comfortably large for any
            // DOS program's hot working set.
            decode_cache: InstrCache::new(16),
            executed: 0,
            null_interrupts: [0; 4],
            mode_switches: 0,
            exceptions: 0,
            exception_log: VecDeque::with_capacity(fault::EXCEPTION_LOG_LEN),
            exception_places: std::collections::HashMap::new(),
            exception_places_per_vector: [0; 32],
            idle: false,
            hle_retry: false,
            waits_at: crate::savestate::Since(None),
            core: CoreMode::initial(),
            pm_latched: false,
            code386: 0,
            os_idles: false,
            string_bulk: true,
            // (`RUST_DOS_FPU=fast` from the environment, as `RUST_DOS_CORE`:
            // the front ends set the configured one.)
            fpu_fast: std::env::var("RUST_DOS_FPU").is_ok_and(|v| v.eq_ignore_ascii_case("fast")),
            seg_loads: [seg::SegLoad::NONE; seg::SEG_LOADS],
            dynrec: crate::dynrec::DynState::default(),
        })
    }

    /// Whether the dynamic recompiler runs the instructions: never on a
    /// host it has no code generator for, and with `core=auto` only where
    /// the host also lets translated code run. The core changes between
    /// batches only (`exec::run_batch`).
    pub fn dynamic_active(&self) -> bool {
        match self.core {
            CoreMode::Auto => crate::dynrec::usable(),
            CoreMode::Dynamic => crate::dynrec::AVAILABLE,
            CoreMode::Normal => false,
        }
    }

    /// Whether the running program is an old one, written for the speeds
    /// of its day (`autospeed::REAL_HOST_MOST`): a real-mode one, except in
    /// big real mode.
    ///
    /// That is real mode with a data segment whose limit is above 64 KB.
    /// Only code that switched to protected mode sets such a limit, and a
    /// load in real mode keeps it: Ultima VII's U7.EXE runs in the 4 GB
    /// limits MAINMENU.EXE set before it ended, as on a real machine. A
    /// program that uses them runs 386 code (`code386`). One that doesn't
    /// was only started after one that did.
    pub fn old_program(&self) -> bool {
        let big = || {
            [Seg::ES, Seg::DS, Seg::FS, Seg::GS]
                .iter()
                .any(|&s| self.seg[s as usize].limit > 0xFFFF)
        };
        !self.pm_latched && (self.code386 < crate::autospeed::CODE386 || !big())
    }

    /// Switch the FPU between exact and fast arithmetic (`fpu_fast`). The
    /// recompiler's code was translated for one of them, so it goes.
    pub fn set_fpu_fast(&mut self, fast: bool) {
        if fast != self.fpu_fast {
            self.fpu_fast = fast;
            self.dynrec.flush();
        }
    }

    /// A software interrupt found its vector at 0000:0000 and was skipped.
    /// Logged the first time for each vector.
    pub fn note_null_interrupt(&mut self, vector: u8) {
        let (word, bit) = (vector as usize / 64, 1u64 << (vector % 64));
        if self.null_interrupts[word] & bit == 0 {
            self.null_interrupts[word] |= bit;
            self.bus.log_string(&format!(
                "[CPU] INT {:02X}h has no handler (vector 0000:0000), skipped",
                vector
            ));
        }
    }

    /// CR0.PE changed. The first switches are logged; DOS extenders then
    /// switch for every DOS call and interrupt.
    pub fn note_mode_switch(&mut self, protected: bool) {
        self.mode_switches += 1;
        if protected {
            self.pm_latched = true;
        }
        if self.mode_switches <= 4 {
            self.bus.log_string(&format!(
                "[CPU] {} mode at {:04X}:{:08X}",
                if protected { "Protected" } else { "Real" },
                self.cs(),
                self.eip()
            ));
        }
    }

    /// A BIOS or DOS service can't finish yet (no keystroke): run it again
    /// when the CPU gets back to it, after the interrupts that could bring
    /// what it waits for. The caller's return frame stays on the stack, so
    /// this works however the service was called (INT, or a far call with
    /// the flags pushed, as DOS extenders and TSRs chain interrupts).
    pub fn hle_wait(&mut self) {
        self.hle_retry = true;
        self.idle = true;
    }

    /// Whether the processor is at the trap of a BIOS or DOS service that
    /// has to wait and runs again (`hle_wait`), and if so whether for a key.
    pub fn waiting_service(&self) -> Option<bool> {
        let here = (self.cs(), self.eip());
        let (cs, eip, key) = (*self.waits_at)?;
        ((cs, eip) == here).then_some(key)
    }

    /// Print with `print` on the screen only, not on the host's terminal
    /// (`HostConsole`): what isn't the program's output.
    pub fn screen_only(&mut self, print: impl FnOnce(&mut Cpu)) {
        let muted = self.host_console.as_mut().map(|c| std::mem::replace(&mut c.muted, true));
        print(self);
        if let (Some(console), Some(muted)) = (self.host_console.as_mut(), muted) {
            console.muted = muted;
        }
    }

    /// Wait in the service for a key, as `hle_wait` does.
    pub fn key_wait(&mut self) {
        self.bus.key_waits = self.bus.key_waits.wrapping_add(1);
        self.hle_wait();
    }

    /// PSP segment for programs started from the shell: right above the
    /// resident TSRs.
    pub fn transient_segment(&self) -> u16 {
        self.resident_end + 1
    }

    /// What AH=31h does to the memory of the process `psp`, as MS-DOS's
    /// `$KEEP_PROCESS`: its block shrinks to `paras` paragraphs, at least
    /// the 6 of the PSP itself, and is its own from then on, and PSP 02h
    /// says where the block ends. If the block can't take that size, both
    /// stay as they are and the process ends all the same.
    pub fn shrink_resident(&mut self, psp: u16, paras: u16) {
        let paras = paras.max(6);
        if crate::mcb::set_block(&mut self.bus, psp, psp, paras).is_ok() {
            self.bus.guest_write_16(psp as u32 * 16 + 2, psp.wrapping_add(paras));
        }
    }

    /// INT 21h AH=31h from a program started by the shell: shrink its PSP
    /// block to `paras` and keep it, plus any other block it owns, resident
    /// under the programs started afterwards.
    pub fn keep_resident(&mut self, psp: u16, paras: u16) {
        self.shell_program = 0;
        self.shrink_resident(psp, paras);
        // Loaded high: it stays in its upper memory block.
        let cover = crate::mcb::umb_cover_seg(&self.bus);
        if psp > cover {
            self.resident_upper.push(psp);
            self.keep_resident_children();
            self.bus.xms.keep_resident();
            self.ended_itself = true;
            self.bus.log_string(&format!("[DOS] TSR: resident in upper memory at {:04X}", psp));
            return;
        }
        // The last block of conventional memory in use.
        let chain = crate::mcb::walk(&mut self.bus);
        let end = chain
            .iter()
            .take_while(|(s, _)| *s < cover)
            .filter(|(_, m)| !m.is_free())
            .last()
            .map_or(self.resident_end, |&(s, m)| {
                s.saturating_add(1).saturating_add(m.size)
            });
        if end >= crate::mcb::low_end(&self.bus) {
            // What it hooked goes with it (`ended_itself` stays unset).
            self.bus
                .log_string("[DOS] TSR: no memory left above it, not keeping it resident");
            return;
        }
        self.resident_end = end;
        self.keep_resident_children();
        self.ended_itself = true;
        self.bus.xms.keep_resident();
        self.bus.log_string(&format!(
            "[DOS] TSR: resident up to {:04X}, programs now load at {:04X}",
            end,
            self.transient_segment()
        ));
    }

    /// Save the architectural register state.
    pub fn snapshot(&self) -> CpuSnapshot {
        CpuSnapshot {
            gpr: self.gpr,
            eip: self.eip,
            flags: self.flags,
            seg: self.seg,
        }
    }

    /// Everything of the CPU's an instruction can see, which `idle`
    /// compares between passes of a loop. Apart from the serial number's
    /// switch (`sse.psn_off`), the model-specific registers aren't in it:
    /// a write of one ends a proof, and so does a read of the time stamp
    /// counter (`msr_at_level0`).
    pub fn idle_key(&self) -> crate::idle::CpuKey {
        crate::idle::CpuKey {
            regs: self.snapshot(),
            cr: [self.cr0, self.cr2, self.cr3, self.cr4],
            dr: self.dr,
            cpl: self.cpl,
            a20: self.bus.a20_mask(),
            tables: [self.gdtr, self.idtr],
            system: [self.ldtr, self.tr],
            fpu: FpuKey {
                regs: self.fpu_stack.bits(self.fpu_lacks_doubles()),
                top: self.fpu_top,
                control: self.fpu_control,
                status: self.fpu_flags.bits(),
                tags: self.fpu_tags,
            },
            sse: self.sse,
            shadow: self.irq_shadow,
            win16: crate::win16::frames_of_running(self),
            tainted: false,
        }
    }

    /// Put back a register state saved by `snapshot`.
    pub fn restore(&mut self, regs: &CpuSnapshot) {
        self.gpr = regs.gpr;
        self.eip = regs.eip;
        self.flags = regs.flags;
        self.seg = regs.seg;
    }

    pub fn save_process_context(&mut self) {
        let context = ProcessContext {
            regs: self.snapshot(),
            psp: self.current_psp,
            child: 0,
            child_at: 0,
            heap_pointer: self.heap_pointer,
            dta: (self.bus.dta_segment, self.bus.dta_offset),
            program: self.program.clone(),
            code386: self.code386,
        };
        self.process_stack.push(context);
        self.bus.log_string(&format!(
            "[CPU] Context Saved. Stack Depth: {}",
            self.process_stack.len()
        ));
    }

    /// End the running program with the exit code `code` (INT 21h AH=4Ch,
    /// and 0 for INT 20h and AH=00h): its memory is freed and its files
    /// closed, and the code kept for its parent (AH=4Dh), or as the
    /// ERRORLEVEL when the shell started it, which is then loaded again.
    /// Returns whether it went back to a parent.
    pub fn terminate(&mut self, code: u8) -> bool {
        self.last_child_exit = code as u16;
        self.note_exit(code, false);
        crate::dos_data::clear_in_dos(&mut self.bus);
        let psp = self.current_psp;
        // Its DPMI clients end with it, its Win32 program, and its IPX
        // sockets.
        crate::dpmi::process_ended(self, psp);
        crate::win32::process_ended(self, psp);
        crate::voodoo::overlay::program_ended(&mut self.bus, psp, code);
        crate::ultrasnd::program_ended(&mut self.bus, psp);
        self.bus.reelmagic_program_ended(psp);
        crate::file_trouble::ended(self, crate::file_trouble::Program::Dos(psp));
        if let Some(ipx) = &mut self.bus.net.ipx {
            ipx.program_ended(psp);
        }
        let made = self.ends_in_its_maker(psp);
        crate::dos_files::close_all(&mut self.bus, psp);
        crate::mcb::free_owned_by(&mut self.bus, psp);
        if made {
            self.end_made_process(psp);
            return true;
        }
        if self.return_to_parent() {
            return true;
        }
        // What a DOS program left resident under the built-in Windows went
        // with the DOS machine it ran in (win32/dosvm.rs).
        if self.bus.win32.psp != psp {
            self.keep_resident_children();
        }
        self.errorlevel = code;
        self.ended_itself = true;
        self.state = CpuState::RebootShell;
        false
    }

    /// The program the shell started has ended by itself. The programs it
    /// started that stay resident (AH=31h, INT 27h) keep every block they
    /// own, in conventional and upper memory, and the next program loads
    /// above them (fixtures/probe-dos-resident-child): the loader
    /// FMPLOAD.COM starts a driver that stays, and ends. One with a block
    /// up to the end of conventional memory goes whole, as in
    /// `keep_resident`: the next program's memory reaches that end, and
    /// the driver would go on using it. A program that ended as a PSP it
    /// made (AH=26h, AH=50h) keeps its memory too, as on DOS.
    fn keep_resident_children(&mut self) {
        let cover = crate::mcb::umb_cover_seg(&self.bus);
        let low_end = crate::mcb::low_end(&self.bus);
        let chain = crate::mcb::walk_all(&mut self.bus);
        let before = self.resident_end;
        // One that waits for a program it started isn't resident. It is
        // still there where the program ended as a PSP it made, at the
        // shell.
        let waiting: Vec<u16> = self.process_stack.iter().flat_map(|c| [c.psp, c.child]).collect();
        let mut found = false;
        for &(first, m) in &chain {
            // A program's own block, with its PSP.
            let psp = first + 1;
            if m.owner != psp
                || waiting.contains(&psp)
                || self.bus.guest_read_16(psp as u32 * 16) != 0x20CD
            {
                continue;
            }
            let blocks = chain.iter().filter(|(_, block)| block.owner == psp);
            let (low, high): (Vec<_>, Vec<_>) = blocks.partition(|(seg, _)| *seg < cover);
            let end = low
                .iter()
                .map(|(seg, block)| seg.saturating_add(1).saturating_add(block.size))
                .max()
                .unwrap_or(0);
            let high_known = self.resident_upper.contains(&psp);
            // Whether it wasn't resident before. The ended program's child
            // can be in free memory below those that were.
            let new = !high_known
                && (psp > before
                    || self.bus.guest_read_16(psp as u32 * 16 + 0x16) == self.current_psp);
            if end >= low_end {
                // One that was resident before keeps what it had then.
                if new {
                    crate::mcb::free_owned_by(&mut self.bus, psp);
                    self.bus.log_string(&format!(
                        "[DOS] TSR: no memory left above {:04X}'s, not keeping it resident",
                        psp
                    ));
                }
                continue;
            }
            found |= new;
            if end > self.resident_end {
                self.resident_end = end;
                found = true;
            }
            if !high.is_empty() && !high_known {
                self.resident_upper.push(psp);
                found = true;
            }
        }
        if found {
            self.bus.xms.keep_resident();
            self.bus.log_string(&format!(
                "[DOS] A program it started stays resident; programs now load at {:04X}",
                self.transient_segment()
            ));
        }
    }

    /// Count the running program as ended with exit code `code`, staying
    /// `resident` or not, for the debugger.
    pub fn note_exit(&mut self, code: u8, resident: bool) {
        let name = self.program.clone();
        let events = &mut self.programs;
        events.ended += 1;
        events.running = events.running.saturating_sub(1);
        events.last_exit = Some(ProgramExit { name, code: Some(code), resident });
    }

    /// Count the programs still running as ended, if any are, when the
    /// shell is loaded again without them having exited: a divide
    /// overflow, the tripwire, a DPMI client that can't go on, the
    /// debugger's or a frontend's close, a reboot. One exit is recorded,
    /// for the program that ran last, with no exit code. Returns whether
    /// one was running.
    fn note_abort(&mut self) -> bool {
        let name = self.program.clone();
        let events = &mut self.programs;
        if events.running == 0 {
            return false;
        }
        events.running = 0;
        events.ended += 1;
        events.last_exit = Some(ProgramExit { name, code: None, resident: false });
        true
    }

    /// Stop the running program for the shell to be loaded again, with
    /// the commands queued for it dropped. `load_shell` frees its memory,
    /// files, vectors and extended memory, as for a program that crashed.
    pub fn close_program(&mut self) {
        self.batch.clear();
        self.pending_command = None;
        self.shell_wait = None;
        self.bus.disk.reset_current_directories();
        // A program closed in the middle may have left the Voodoo card
        // driving the monitor, or the PowerVR one rendering.
        self.bus.reset_voodoo();
        self.bus.reset_toadforce();
        self.bus.reset_powervr();
        self.state = CpuState::RebootShell;
    }

    /// Where the PSP at segment `psp` is in physical memory, through the
    /// page tables of the machine that runs: in Windows' 386 enhanced mode
    /// the processes of different virtual machines can have their PSPs at
    /// the same segment, in memory of their own.
    pub fn psp_address(&self, psp: u16) -> u32 {
        let lin = psp as u32 * 16;
        self.peek_translate(lin).unwrap_or(lin)
    }

    /// The context EXEC kept for the parent of the process `psp`: its
    /// place in `process_stack`. The latest, as under Windows the
    /// processes of other virtual machines can start and end in between.
    pub fn exec_context(&self, psp: u16) -> Option<usize> {
        let at = self.psp_address(psp);
        self.process_stack.iter().rposition(|c| c.child == psp && c.child_at == at)
    }

    /// Whether the process `psp` is one EXEC or the shell started, whose
    /// parent's context the emulator keeps (or that goes back to the
    /// shell), rather than a PSP a program made itself (INT 21h AH=26h or
    /// 55h), as Windows does its tasks'.
    pub fn started_by_exec(&mut self, psp: u16) -> bool {
        self.exec_context(psp).is_some() || self.started_by_shell(psp)
    }

    /// Whether the shell started the process `psp`: its PSP names no
    /// parent (16h is 0, or its own segment).
    fn started_by_shell(&mut self, psp: u16) -> bool {
        let parent = self.bus.guest_read_16(psp as u32 * 16 + 0x16);
        psp == 0 || parent == 0 || parent == psp
    }

    /// Whether the process `psp` is a PSP a program made that has a
    /// terminate address to end at. A PSP made from the INT 22h vector and
    /// never given an address of its own holds the BIOS's IRET (under a
    /// program the shell started) or the address that a process EXEC
    /// started returns to when it ends (under that process, or under a PSP
    /// made under it that took the vector over too, as EXEC set it).
    /// Neither leads back into the maker: such a process ends as one with
    /// no context kept, back at the shell. Once a child the maker started
    /// through EXEC has ended, the vector holds the address that EXEC
    /// returned to in the maker, as on DOS, and a PSP made from it then
    /// ends there. A loader that gives the PSP it makes an address in its
    /// own code, and has the program it runs make each next PSP with the
    /// same address (ACME's Bugfixed), gets each part back there, the
    /// nested ones too (`exec_return_inherited`).
    pub fn ends_in_its_maker(&mut self, psp: u16) -> bool {
        let base = psp as u32 * 16;
        let terminate = self.bus.guest_read_32(base + 0x0A);
        let maker = self.bus.guest_read_16(base + 0x16);
        !self.started_by_exec(psp)
            && terminate != crate::bios::default_ivt()[0x22]
            && !self.exec_return_inherited(maker, terminate)
    }

    /// Whether `terminate`, the terminate address of a PSP made under
    /// `maker`, is the one that a process EXEC or the shell started has,
    /// taken over from the INT 22h vector by each PSP made below it: the
    /// makers up to that process all have the same address. A maker on
    /// the way with the address and no such process above it got the
    /// address from a program that set it, which it leads back into. The
    /// walk stops after 64 makers, as a program can leave a loop of
    /// parents.
    fn exec_return_inherited(&mut self, mut maker: u16, terminate: u32) -> bool {
        for _ in 0..64 {
            if maker == 0 || self.bus.guest_read_32(maker as u32 * 16 + 0x0A) != terminate {
                return false;
            }
            if self.started_by_exec(maker) {
                return true;
            }
            maker = self.bus.guest_read_16(maker as u32 * 16 + 0x16);
        }
        false
    }

    /// Hand the process `psp`, a PSP a program made and whose files and
    /// memory are dealt with, back to its parent as DOS does for any
    /// process: the INT 22h, 23h and 24h vectors it keeps put back, and its
    /// parent (PSP 16h) the current process again, back on the stack of the
    /// parent's last INT 21h call (PSP 2Eh) with the registers it saved
    /// there, returning to the ended process's terminate address (PSP 0Ah)
    /// with them and the status flags clear. Windows' tasks end so, into
    /// its DOS extender, and Drakkhen's driver into its loader.
    pub fn end_made_process(&mut self, psp: u16) {
        let base = psp as u32 * 16;
        crate::dos_files::restore_vectors(&mut self.bus, psp);
        let (terminate_ip, terminate_cs) = (self.bus.guest_read_16(base + 0x0A), self.bus.guest_read_16(base + 0x0C));
        let parent = self.bus.guest_read_16(base + 0x16);
        self.current_psp = parent;
        let parent_base = parent as u32 * 16;
        let (sp, ss) = (self.bus.guest_read_16(parent_base + 0x2E), self.bus.guest_read_16(parent_base + 0x30));
        let at = |i: u16| ss as u32 * 16 + sp.wrapping_add(2 * i) as u32;
        let saved: Vec<u16> = (0..9).map(|i| self.bus.guest_read_16(at(i))).collect();
        self.set_ax(saved[0]);
        self.set_bx(saved[1]);
        self.set_cx(saved[2]);
        self.set_dx(saved[3]);
        self.set_si(saved[4]);
        self.set_di(saved[5]);
        self.set_bp(saved[6]);
        self.set_ds(saved[7]);
        self.set_es(saved[8]);
        self.set_ss(ss);
        self.set_sp(sp.wrapping_add(18));
        // The INT 21h returns to the terminate address.
        self.bus.guest_write_16(at(9), terminate_ip);
        self.bus.guest_write_16(at(10), terminate_cs);
        // With flags 0F202h (`reset_environment`): interrupts on, DF and
        // the status flags clear.
        let flags = self.bus.guest_read_16(at(11));
        self.bus.guest_write_16(at(11), flags & 0xF000 | 0x0202);
        self.set_cpu_flag(CpuFlags::CF, false);
        self.set_cpu_flag(CpuFlags::ZF, false);
        self.bus.log_string(&format!(
            "[DOS] Process {:04X} ended: back to {:04X} at {:04X}:{:04X}",
            psp, parent, terminate_cs, terminate_ip
        ));
    }

    /// End the current process: back to the parent's context, returning
    /// through the terminate address in the process's PSP (0Ah), which
    /// EXEC set to the parent's return address and debuggers change. The
    /// INT 22h, 23h and 24h vectors are set from the PSP, as DOS does. The
    /// parent's stack holds the interrupt frame the return pops. Returns
    /// false when no parent's context is kept, as for a process the shell
    /// started, which the caller ends by loading the shell again.
    pub fn return_to_parent(&mut self) -> bool {
        let psp = self.current_psp;
        let base = psp as u32 * 16;
        let terminate = (self.bus.guest_read_16(base + 0x0A), self.bus.guest_read_16(base + 0x0C));
        // Also for a process that goes back to the shell: one that stays
        // resident (AH=31h, INT 27h) keeps its memory, and a Ctrl-Break or
        // critical-error handler it installed there would otherwise stay
        // hooked under the programs started after it.
        crate::dos_files::restore_vectors(&mut self.bus, psp);
        let Some(index) = self.exec_context(psp) else {
            // A process the shell started has none, and the caller loads
            // the shell again for it (`terminate`, INT 21h AH=31h), even
            // with contexts kept: a debugger's child that EXEC AL=01h
            // loaded and that never ran.
            if !self.started_by_shell(psp) {
                self.bus.log_string("[CPU] Restore Failed: no parent's context for the process");
            }
            return false;
        };
        // Contexts kept after it are those of other virtual machines'
        // processes, which go on.
        let context = self.process_stack.remove(index);
        self.restore_context(context);
        if terminate != (0, 0) {
            let frame = self.get_physical_addr(self.ss(), self.sp()) as u32;
            self.bus.guest_write_16(frame, terminate.0);
            self.bus.guest_write_16(frame + 2, terminate.1);
        }
        true
    }

    pub fn restore_process_context(&mut self) -> bool {
        if let Some(context) = self.process_stack.pop() {
            self.restore_context(context);
            true
        } else {
            self.bus.log_string("[CPU] Restore Failed: Stack Empty");
            false
        }
    }

    /// Back to the parent's context `context`, taken off `process_stack`.
    fn restore_context(&mut self, context: ProcessContext) {
        // The program ended: `cycles=auto` goes back to the real-mode speed.
        self.pm_latched = false;
        self.code386 = context.code386;
        self.os_idles = false;
        let caches = self.seg;
        self.restore(&context.regs);
        // DOS goes back to the parent with real-mode loads of its data
        // segment registers (MOV SS, POP DS and POP ES), which change only
        // the selector and the base. The limits stay as the child left
        // them: a child that set 4 GB limits ("unreal mode") leaves them to
        // the programs after it, as Ultima VII's MAINMENU.EXE does for
        // U7.EXE, which then runs with them without setting them itself.
        // DOS is 16-bit code and never loads FS or GS, so they stay as the
        // child left them, selector and base included.
        if !self.pe() {
            for seg in [Seg::ES, Seg::SS, Seg::DS] {
                let selector = self.seg[seg as usize].selector;
                self.seg[seg as usize] = caches[seg as usize];
                self.load_seg_real(seg, selector);
            }
            for seg in [Seg::FS, Seg::GS] {
                self.seg[seg as usize] = caches[seg as usize];
            }
        }
        self.current_psp = context.psp;
        self.heap_pointer = context.heap_pointer; // Restore heap specifically for that process? Maybe not... but safer.
        (self.bus.dta_segment, self.bus.dta_offset) = context.dta;
        self.program = context.program;
        self.bus.log_string(&format!(
            "[CPU] Context Restored. Stack Depth: {}",
            self.process_stack.len()
        ));
    }

    // Helper to get a flag state
    pub fn get_cpu_flag(&self, mask: CpuFlags) -> bool {
        (self.flags & mask) != CpuFlags::empty()
    }

    // Helper to set/clear a flag
    pub fn set_cpu_flag(&mut self, mask: CpuFlags, value: bool) {
        if value {
            self.flags.insert(mask);
        } else {
            self.flags.remove(mask);
        }
    }

    /// Load the 16-bit FLAGS register, as POPF and IRET do in real mode:
    /// the status and control flags, IOPL and NT. Bit 15 stays 0 and bit 1
    /// stays 1, which is how programs tell a 386 from an 8086 or 286.
    pub fn set_cpu_flags(&mut self, new_flags: CpuFlags) {
        self.load_flags16(new_flags.bits() as u16);
    }

    /// See `set_cpu_flags`. In virtual-8086 mode IOPL stays as it is, as
    /// POPF and IRET leave it there: a BIOS service under the built-in
    /// monitor that hands back the flags its caller pushed keeps IOPL 3.
    pub fn load_flags16(&mut self, value: u16) {
        let upper = self.flags.bits() & 0xFFFF_0000;
        let writable = if self.v86() { FLAGS16_WRITABLE & !CpuFlags::IOPL.bits() } else { FLAGS16_WRITABLE };
        let kept = self.flags.bits() & FLAGS16_WRITABLE & !writable;
        self.flags = CpuFlags::from_bits_retain(upper | kept | (value as u32 & writable) | 0x0002);
    }

    /// Load EFLAGS, as POPFD and IRETD do in real mode (IRETD loads RF
    /// too). VM and RF can't be set this way; AC only exists from the 486
    /// on, ID on a Pentium. In virtual-8086 mode IOPL stays as it is.
    pub fn load_eflags(&mut self, value: u32) {
        let mut writable = FLAGS16_WRITABLE | self.model.eflags_extra();
        let mut keep = self.flags.bits() & CpuFlags::VM.bits();
        if keep != 0 {
            writable &= !CpuFlags::IOPL.bits();
            keep |= self.flags.bits() & CpuFlags::IOPL.bits();
        }
        self.flags = CpuFlags::from_bits_retain(keep | (value & writable) | 0x0002);
    }

    /// The time stamp counter (Pentium): at a fixed `cycles` speed the
    /// instruction clock, as DOSBox-X's counts its cycles, at one that
    /// changes as it runs the model's clock rate (`set_tsc_speed`). It goes
    /// on while the processor waits for an interrupt.
    pub fn tsc(&self) -> u64 {
        self.bus.clock.tsc().wrapping_add(self.tsc_offset)
    }

    /// Set the time stamp counter (WRMSR 10h).
    pub fn set_tsc(&mut self, value: u64) {
        self.tsc_offset = value.wrapping_sub(self.bus.clock.tsc());
    }

    /// Let the time stamp counter count the instructions at a fixed speed,
    /// and at the model's clock rate at max or auto, whose speed the host
    /// decides as it runs.
    pub fn set_tsc_speed(&mut self, speed: crate::timer::CpuSpeed) {
        let hz = match speed {
            crate::timer::CpuSpeed::Fixed(_) => None,
            crate::timer::CpuSpeed::Max
            | crate::timer::CpuSpeed::Auto(_)
            | crate::timer::CpuSpeed::Range(_) => self.model.tsc_hz(),
        };
        self.bus.clock.set_tsc_hz(hz);
    }

    /// EFLAGS as PUSHFD pushes it: VM and RF read as 0.
    pub fn eflags_image(&self) -> u32 {
        self.flags.bits() & !(CpuFlags::VM.bits() | CpuFlags::RF.bits())
    }

    pub fn get_cpu_flags(&self) -> CpuFlags {
        self.flags
    }

    /// The low 16 bits of the flags register, as PUSHF and an interrupt
    /// push them in 16-bit code.
    pub fn flags16(&self) -> u16 {
        self.flags.bits() as u16
    }

    pub fn set_fpu_flag(&mut self, flag: FpuFlags, value: bool) {
        if value {
            self.fpu_flags.insert(flag);
        } else {
            self.fpu_flags.remove(flag);
        }
    }

    #[allow(dead_code)]
    pub fn get_fpu_flag(&self, flag: FpuFlags) -> bool {
        self.fpu_flags.contains(flag)
    }

    pub fn set_fpu_flags(&mut self, new_flags: FpuFlags) {
        // Removed top pointer extraction, as we store it separately.
        //        let bits = new_flags.bits();
        //        // Bits 11, 12, 13 are the TOP pointer (0-7)
        //        self.fpu_top = ((bits >> 11) & 0x07) as usize;

        // Store the flags
        self.fpu_flags = new_flags;
    }

    pub fn get_fpu_flags(&self) -> FpuFlags {
        self.fpu_flags
    }

    #[allow(dead_code)]
    pub fn zflag(&self) -> bool {
        self.get_cpu_flag(CpuFlags::ZF)
    }

    #[allow(dead_code)]
    pub fn set_zflag(&mut self, val: bool) {
        self.set_cpu_flag(CpuFlags::ZF, val)
    }

    pub fn dflag(&self) -> bool {
        self.get_cpu_flag(CpuFlags::DF)
    }
    pub fn set_dflag(&mut self, val: bool) {
        self.set_cpu_flag(CpuFlags::DF, val)
    }

    /// The linear address of `segment:offset` in real or virtual-8086
    /// mode, where a BIOS service's caller has its data, for the
    /// `Bus::guest_*` accessors.
    pub fn real_linear(&self, segment: u16, offset: u16) -> u32 {
        ((segment as u32) << 4) + offset as u32
    }

    // Calculate Physical Address from Segment:Offset
    pub fn get_physical_addr(&self, segment: u16, offset: u16) -> usize {
        let addr = ((segment as usize) << 4) + offset as usize;
        // Without the A20 gate, FFFF:0010 and up wrap to the bottom of
        // memory as on an 8086.
        addr & self.bus.a20_mask() as usize
    }

    /// Extract Low byte of DX (DL)
    pub fn get_dl(&self) -> u8 {
        (self.dx() & 0xFF) as u8
    }

    /// Set Low byte of DX (DL)
    #[allow(dead_code)]
    pub fn set_dl(&mut self, value: u8) {
        self.set_dx((self.dx() & 0xFF00) | (value as u16));
    }

    // ============== FPU Operations =================

    // Push value to FPU Stack
    pub fn fpu_push(&mut self, val: F80) {
        // Decrement top pointer (wrapping)
        self.fpu_top = (self.fpu_top.wrapping_sub(1)) & 7;
        // Write Value
        self.fpu_stack.set(self.fpu_top, val);
        // Mark as VALID
        self.fpu_tags[self.fpu_top] = FPU_TAG_VALID;
    }

    /// Push a double: `fpu_push` of an `F80` set to it.
    pub fn fpu_push_f64(&mut self, val: f64) {
        self.fpu_top = (self.fpu_top.wrapping_sub(1)) & 7;
        self.fpu_stack.set_f64(self.fpu_top, val);
        self.fpu_tags[self.fpu_top] = FPU_TAG_VALID;
    }

    // Pop value from FPU Stack
    pub fn fpu_pop(&mut self) -> F80 {
        let val = self.fpu_stack.get(self.fpu_top);
        self.fpu_drop();
        val
    }

    /// Pop, for nothing.
    pub fn fpu_drop(&mut self) {
        // Mark current top as EMPTY before moving on
        self.fpu_tags[self.fpu_top] = FPU_TAG_EMPTY;
        // Increment top pointer (wrapping)
        self.fpu_top = (self.fpu_top + 1) & 7;
    }

    // Access ST(i) relative to Top
    pub fn fpu_get(&self, index: usize) -> F80 {
        let actual_idx = (self.fpu_top.wrapping_add(index)) & 7;
        if self.fpu_tags[actual_idx] == crate::cpu::FPU_TAG_EMPTY {
            let mut ind = F80::new();
            ind.set_real_indefinite();
            return ind;
        }
        self.fpu_stack.get(actual_idx)
    }

    /// ST(i) as a double: `fpu_get(i).get_f64()`.
    pub fn fpu_get_f64(&self, index: usize) -> f64 {
        let actual_idx = (self.fpu_top.wrapping_add(index)) & 7;
        if self.fpu_tags[actual_idx] == crate::cpu::FPU_TAG_EMPTY {
            return FPU_INDEFINITE_F64;
        }
        self.fpu_stack.get_f64(actual_idx, self.fpu_lacks_doubles())
    }

    /// ST(i)'s double where the register holds no more than it
    /// (`FpuRegs::only_double`), and isn't empty.
    pub fn fpu_only_double(&self, index: usize) -> Option<f64> {
        let actual_idx = (self.fpu_top.wrapping_add(index)) & 7;
        if self.fpu_tags[actual_idx] == crate::cpu::FPU_TAG_EMPTY {
            return None;
        }
        self.fpu_stack.only_double(actual_idx, self.fpu_lacks_doubles())
    }

    // Set ST(i) relative to Top
    pub fn fpu_set(&mut self, index: usize, val: F80) {
        let actual_idx = (self.fpu_top + index) & 7;
        self.fpu_stack.set(actual_idx, val);
    }

    /// Whether ST(i)'s tag is empty.
    pub fn fpu_is_empty(&self, index: usize) -> bool {
        self.fpu_tags[(self.fpu_top + index) & 7] == FPU_TAG_EMPTY
    }

    /// Set ST(i) and mark it valid, as FST ST(i) and FXCH do to a
    /// register that may be empty.
    pub fn fpu_set_valid(&mut self, index: usize, val: F80) {
        let actual_idx = (self.fpu_top + index) & 7;
        self.fpu_stack.set(actual_idx, val);
        self.fpu_tags[actual_idx] = FPU_TAG_VALID;
    }

    /// Set ST(i) to a double: `fpu_set` of an `F80` set to it.
    pub fn fpu_set_f64(&mut self, index: usize, val: f64) {
        let actual_idx = (self.fpu_top + index) & 7;
        self.fpu_stack.set_f64(actual_idx, val);
    }

    /// Change ST(0)'s sign (FCHS). An empty register becomes the indefinite
    /// `fpu_get` reads, with its sign changed.
    pub fn fpu_neg(&mut self) {
        if self.fpu_is_empty(0) {
            self.fpu_set(0, self.fpu_get(0));
        }
        self.fpu_stack.neg(self.fpu_top & 7, self.fpu_lacks_doubles());
    }

    /// Clear ST(0)'s sign (FABS), an empty register's as `fpu_neg`.
    pub fn fpu_abs(&mut self) {
        if self.fpu_is_empty(0) {
            self.fpu_set(0, self.fpu_get(0));
        }
        self.fpu_stack.abs(self.fpu_top & 7, self.fpu_lacks_doubles());
    }

    /// Physical register `i`'s 80 bits, whatever its tag, and setting them.
    pub fn fpu_reg(&self, i: usize) -> F80 {
        self.fpu_stack.get(i)
    }

    /// Physical register `i` as a double, whatever its tag.
    pub fn fpu_reg_f64(&self, i: usize) -> f64 {
        self.fpu_stack.get_f64(i, self.fpu_lacks_doubles())
    }

    /// Whether registers may lack their double (`fpu_late`).
    #[inline]
    pub fn fpu_lacks_doubles(&self) -> bool {
        FPU_LATE_DOUBLES && self.fpu_late
    }

    /// Make the doubles that MMX instructions left out.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    pub fn fpu_make_doubles(&mut self) {
        self.fpu_stack.make_doubles();
        self.fpu_late = false;
    }

    /// Whether the registers' doubles are as `fpu_late` says, for the
    /// tests.
    pub fn fpu_doubles_hold(&self) -> bool {
        self.fpu_stack.doubles_hold(self.fpu_lacks_doubles())
    }

    /// The FPU status word, with the stack top in bits 11-13.
    pub fn fpu_status_word(&self) -> u16 {
        crate::instructions::fpu::control::status_word(self)
    }

    /// The FPU tag word: two bits a physical register, 00 valid, 01 zero,
    /// 10 special, 11 empty.
    pub fn fpu_tag_word(&self) -> u16 {
        crate::instructions::fpu::control::tag_word(self)
    }

    /// Whether physical register `i`'s 80 bits hold more than its double
    /// (`FpuRegs::beyond_double`), whatever its tag.
    pub fn fpu_reg_beyond_double(&self, i: usize) -> bool {
        self.fpu_stack.beyond_double(i)
    }

    /// Whether ST(i) holds more than its double: `fpu_get(i)`'s 80 bits
    /// (an empty register is the indefinite, which a double holds).
    pub fn fpu_beyond_double(&self, index: usize) -> bool {
        let actual_idx = (self.fpu_top.wrapping_add(index)) & 7;
        self.fpu_tags[actual_idx] != crate::cpu::FPU_TAG_EMPTY && self.fpu_stack.beyond_double(actual_idx)
    }

    pub fn fpu_set_reg(&mut self, i: usize, val: F80) {
        self.fpu_stack.set(i, val);
    }

    // Get physical index for ST(i)
    pub fn fpu_get_phys_index(&self, i: usize) -> usize {
        (self.fpu_top + i) & 7
    }

    pub fn load_int_to_f80(&mut self, addr: usize, size: MemorySize) -> F80 {
        let (val, neg) = match size {
            MemorySize::Int16 => {
                let v = self.lin_read_16(addr) as i16;
                (v.unsigned_abs() as u128, v < 0)
            }
            MemorySize::Int32 => {
                let v = self.lin_read_32(addr) as i32;
                (v.unsigned_abs() as u128, v < 0)
            }
            MemorySize::Int64 => {
                let v = self.lin_read_64(addr) as i64;
                (v.unsigned_abs() as u128, v < 0)
            }
            _ => (0, false),
        };

        let mut f = F80::new();
        f.st = F80::encode_from_u128(val, neg);
        f
    }

    /// The memory of the resident TSRs, with no program running: every
    /// block in use in conventional memory up to `resident_end`, and in
    /// upper memory (`load_shell` has freed the others). The free memory
    /// between them, which the program that started a TSR had, isn't
    /// theirs, nor is the block LOADHIGH is about to load a program into
    /// (its owner still 0xFFFF).
    fn resident_memory(&mut self) -> Vec<std::ops::Range<usize>> {
        let mut chain = crate::mcb::walk(&mut self.bus);
        chain.retain(|&(seg, _)| seg < self.resident_end);
        chain.extend(crate::mcb::walk_upper(&mut self.bus));
        chain
            .iter()
            .filter(|(_, block)| !block.is_free() && block.owner != 0xFFFF)
            .map(|&(seg, block)| {
                let start = seg as usize + 1;
                start * 16..(start + block.size as usize) * 16
            })
            .collect()
    }

    /// Put the BIOS's interrupt vectors back, except those hooked by a
    /// resident TSR, in conventional or upper memory.
    fn install_bios_traps(&mut self) {
        let resident = self.resident_memory();
        crate::bios::restore_ivt(&mut self.bus, &resident);
        crate::dos_data::write_missing_driver_code(&mut self.bus);
    }

    /// After the PICs were put back as the BIOS leaves them: the IRQs of
    /// the second PIC whose handlers are resident drivers' (a packet
    /// driver's network card) stay let through, as the drivers left them
    /// (`slave_imr`, the mask before).
    fn keep_resident_irqs(&mut self, slave_imr: u8) {
        let resident = self.resident_memory();
        for line in 0..8u8 {
            let vector = 0x70 + line as usize;
            let entry = (self.bus.read_16(vector * 4 + 2) as usize) << 4 | self.bus.read_16(vector * 4) as usize;
            if slave_imr & (1 << line) == 0 && resident.iter().any(|r| r.contains(&entry)) {
                self.bus.pic.slave.imr &= !(1 << line);
            }
        }
        self.bus.arm_ipx_irq();
    }

    /// Turn expanded memory and upper memory blocks on or off, with no
    /// program running. Upper memory holding resident programs stays as it
    /// is until rust-dos starts again.
    pub fn set_upper_memory(&mut self, ems: bool, umb: bool) -> Result<(), String> {
        crate::ems::set_enabled(&mut self.bus, ems);
        // At the prompt, DOS goes on under the virtual-8086 monitor with
        // EMS, in real mode without.
        crate::v86mon::sync(self);
        // With EMS, its page frame takes the upper half of upper memory.
        let size = if ems { 0x1000 } else { 0x2000 };
        let wanted = umb.then_some(size);
        if self.bus.umb.map(|u| u.size) == wanted {
            return Ok(());
        }
        if !self.resident_upper.is_empty() {
            return Err("Upper memory holds resident programs: it changes the next time rust-dos starts".to_string());
        }
        let _ = crate::mcb::link_upper(&mut self.bus, false);
        self.bus.umb = wanted.map(|size| crate::mcb::Umb { size, linked: false });
        crate::mcb::build_upper(&mut self.bus);
        match crate::mcb::release_from(&mut self.bus, self.resident_end) {
            Some(end) => self.resident_end = end,
            None => {
                crate::mcb::init_empty(&mut self.bus);
                self.resident_end = crate::mcb::first_free(&self.bus);
            }
        }
        self.bus.sync_drive_bda();
        Ok(())
    }

    /// Lay conventional memory out afresh for another machine, at the
    /// prompt: a Tandy's ends below its video memory and a PCjr's first
    /// block is above its. The resident programs go, and the programs
    /// loaded high.
    pub fn relayout_conventional(&mut self) {
        let _ = crate::mcb::link_upper(&mut self.bus, false);
        crate::mcb::init_empty(&mut self.bus);
        crate::mcb::build_upper(&mut self.bus);
        self.resident_end = crate::mcb::first_free(&self.bus);
        self.resident_upper.clear();
        // What the resident programs hooked in DOS's data goes with them.
        crate::dos_data::write(&mut self.bus);
        crate::dos_data::write_driver_code(&mut self.bus);
        self.bus.log_string(&format!(
            "[DOS] Conventional memory for this machine: {} KB from {:04X}, resident programs dropped",
            (crate::mcb::conventional_end(&self.bus) - self.resident_end - 1) as usize * 16 / 1024,
            self.resident_end + 1
        ));
    }

    /// Whether the screen is in the text mode the prompt runs in: mode 3
    /// (7 on a monochrome adapter), 80 columns by 25 rows, page 0.
    pub(crate) fn prompt_text_mode(&self) -> bool {
        let bus = &self.bus;
        if bus.voodoo_output() || bus.toadforce_shows() {
            return false;
        }
        let mode = if bus.vga.setup().mono() { 0x07 } else { 0x03 };
        let rows_ok = !bus.vga.adapter.ega_bios() || bus.read_8(0x0484) == 24;
        (bus.read_8(0x0449) & 0x7F) == mode
            && bus.video_mode as u8 == mode
            && bus.read_16(0x044A) == 80
            && rows_ok
            && bus.read_8(0x0462) == 0
    }

    pub fn load_shell(&mut self) {
        let aborted = self.note_abort();
        let ended_itself = std::mem::take(&mut self.ended_itself);
        let client_aborted = std::mem::take(&mut self.client_aborted);
        self.bus.glide.forget_programs();
        self.bus.file_trouble.forget_programs();
        // The shell's program has ended: COMMAND.COM reloads its
        // transient part if the program wrote over it.
        crate::shell::transient_ended(self);
        // A shell reload always starts outside any DOS process. Normally
        // termination restored this to the shell's PSP; frontends that
        // explicitly close a running process have no parent context to do so.
        let last_psp = std::mem::take(&mut self.current_psp);
        // DOS keeps the verify and Ctrl+Break flags as the last program or
        // command set them (AH=2Eh, AX=3301h), also where its data is
        // written afresh below, unless a system booted from a disk had the
        // memory.
        let verify_flag = crate::dos_data::address(crate::dos_data::VERIFY_FLAG);
        let break_flag = crate::dos_data::address(crate::dos_data::BREAK_FLAG);
        let (verify, ctrl_break) = if self.bus.boot.is_some() {
            (0, 0)
        } else {
            (
                self.bus.read_8(verify_flag) & 1,
                self.bus.read_8(break_flag) & 1,
            )
        };
        // Windows' keyboard ends with it.
        crate::bios::windows_keyboard(&mut self.bus, false);
        // A system booted from a disk turned the machine off: DOS starts
        // over on it.
        let booted = self.bus.boot.take().is_some();
        if booted {
            // What it changed on the host folders it had as disks goes
            // into them.
            for line in self.bus.disk.finish_shared_disks(true) {
                self.bus.log_string(&format!("[BOOT] {}", line));
                self.bus.disk_notices.push(line);
            }
            self.bus.disk.keep_journals(false);
            self.bus.restore_dos_machine();
            self.resident_end = crate::mcb::first_free(&self.bus);
            self.resident_upper.clear();
            self.bus.log_string("[BOOT] The booted system is off; DOS starts again");
        }
        // No program runs: the dynamic recompiler's code for the last one
        // goes.
        self.pm_latched = false;
        self.code386 = 0;
        self.os_idles = false;
        self.dynrec.flush();
        self.program.clear();

        // Get the Code
        let shell_code = get_shell_code();

        // Load into RAM at CS:IP (SHELL_SEGMENT:0x0100)
        // We use 0x100 because .COM files (and our shell) expect to run there.
        let start_addr = SHELL_SEGMENT as usize * 16 + 0x100;

        // What a program that ended leaves below the first MCB stays there,
        // as MS-DOS clears none of it (fixtures/probe-dos-load-memory):
        // DOS's data, which resident programs may have changed, and what
        // programs leave each other at 0500h. DOS starts over in memory
        // that a booted system had, and also when no program ended itself or
        // a DPMI client was ended: one that was stopped may have left it in
        // any state.
        let mut afresh = booted || !ended_itself || client_aborted;
        if afresh {
            let first_mcb = crate::mcb::first_mcb(&self.bus) as usize * 16;
            self.bus.fill_ram(0x0500..first_mcb, 0);
        }

        // No program is running: every paragraph above the resident TSRs is
        // available for allocation, and upper memory but for the TSRs loaded
        // high, unlinked again.
        let _ = crate::mcb::link_upper(&mut self.bus, false);
        // A program that was stopped freed nothing, and neither did those
        // that wait for it. What they allocated can be in the free memory
        // below a TSR, where the loader that started the TSR was. A TSR
        // that ran for one of them, or started it, stays.
        let shell_program = std::mem::take(&mut self.shell_program);
        let mut stopped: Vec<u16> = self.process_stack.iter().map(|c| c.child).collect();
        let waits = !stopped.is_empty();
        if waits || aborted || !ended_itself {
            stopped.push(shell_program);
        }
        if aborted || !ended_itself {
            // A PSP that a program made, unless it is a TSR's.
            let resident = self.resident_upper.contains(&last_psp)
                || last_psp < self.resident_end
                    && crate::mcb::read_mcb(&mut self.bus, last_psp.wrapping_sub(1)).owner
                        == last_psp;
            if !resident {
                stopped.push(last_psp);
            }
        }
        for psp in stopped {
            crate::mcb::free_owned_by(&mut self.bus, psp);
        }
        match crate::mcb::release_from(&mut self.bus, self.resident_end) {
            Some(end) => self.resident_end = end,
            None => {
                self.bus
                    .log_string("[DOS] MCB chain corrupt, dropping resident programs");
                afresh = true; // What they hooked in DOS's data goes too.
                crate::mcb::init_empty(&mut self.bus);
                self.resident_end = crate::mcb::first_free(&self.bus);
                self.resident_upper.retain(|&psp| psp > crate::mcb::UMB_START);
            }
        }
        // Upper memory blocks stay with the programs loaded high, and with
        // those resident in conventional memory that allocated them (HDPMI32
        // its buffer for DOS calls).
        let cover = crate::mcb::umb_cover_seg(&self.bus);
        let mut resident: Vec<u16> = self.resident_upper.clone();
        resident.extend(
            crate::mcb::walk(&mut self.bus)
                .iter()
                .take_while(|(s, _)| *s < cover)
                .map(|(_, m)| m.owner)
                .filter(|&owner| owner > crate::mcb::DOS_OWNER),
        );
        if !crate::mcb::release_upper(&mut self.bus, &resident) {
            self.bus.log_string("[DOS] Upper memory chain corrupt, dropping the programs loaded high");
            afresh = true;
            self.resident_upper.clear();
        }
        // One that unloaded itself, or was dropped, has none there now.
        let upper = crate::mcb::walk_upper(&mut self.bus);
        self.resident_upper
            .retain(|psp| upper.iter().any(|(_, m)| m.owner == *psp));

        // A DPMI client closed while it ran never ended through DOS: the
        // vectors the host's stubs took over get back what they held
        // first, and what of that was the program's goes below.
        crate::dpmi::release_vectors(&mut self.bus);
        // Re-install the HLE Interrupt Vectors
        self.install_bios_traps();
        self.alloc_strategy = 0;
        self.con_pending_scan = None;
        self.con_line = None;
        self.con_pending.clear();
        self.secondary_shells.clear();
        self.secondary = None;
        // The programs that started the one killed are gone with it.
        self.process_stack.clear();
        self.bios_wait_until = None;

        // A program that ends in the prompt's own text mode leaves what it
        // printed on the screen, as in DOS, and the prompt goes on below.
        let kept_cursor = self.prompt_text_mode().then(|| (self.bus.read_8(0x0450), self.bus.read_8(0x0451)));

        // Reset text-mode BDA fields so state from a previous program (e.g.
        // Norton Commander's 80x50 configuration) doesn't leak into the shell
        // and cause the renderer to draw more rows than the shell expects.
        // Registers and palette as the mode set leaves them, so a program
        // that exits in mode X or with its own palette doesn't leave the
        // shell in a 60 Hz mode or odd colors.
        //
        // Only when no command is queued to run next: DOS keeps the mode
        // a program ended in, and a batch file's next command may rely on
        // it. 688 Attack Sub's TITLE.EXE sets the chosen mode and exits
        // with it as its code; 688.BAT then runs GAME with that code,
        // and GAME never sets a mode, drawing to A000h as it finds it.
        // Resetting here left GAME drawing in text mode, unseen. The
        // prompt makes the same reset when it is shown (`shell::prompt`).
        if !self.batch.is_active() && self.pending_command.is_none() {
            crate::video::bios::reset_for_shell(&mut self.bus);
        }
        // A program that ends without taking its mouse event handler back
        // (or that the debugger stopped) mustn't leave the driver calling
        // into memory the shell reuses.
        self.bus.mouse.remove_callback();
        crate::mouse::clear_callback_busy(&mut self.bus);
        // IRQ 12 is masked again below, as at boot, so INT 74h goes back
        // to the BIOS too, for the driver to take over again as it did
        // for the program that ended.
        crate::mouse::release_driver_vector(&mut self.bus);
        self.bus.mouse.ps2 = crate::mouse::Ps2Mouse::default();
        // With it go the bytes the mouse sent: one left unread in the
        // keyboard controller would block the keyboard, its IRQ 12 masked
        // at the prompt. `reset_timers` raises the keyboard byte's IRQ 1
        // again; taking the one-shot request here keeps it from coming a
        // second time after the BIOS read the byte.
        self.bus.kbc.drop_aux();
        self.bus.sync_keyboard_irq();
        self.bus.port_accesses.clear();
        crate::keyboard::drop_unseen_keys(&mut self.bus);
        match kept_cursor {
            Some((col, row)) => {
                self.bus.set_console_cursor(col as usize, row as usize);
            }
            None => {
                // Clear text VRAM so we don't show leftover text from the
                // last program's other mode: spaces in light grey, as a
                // mode set leaves it. The teletype keeps a cell's
                // attribute, so in cells of 00h the shell's and the next
                // program's text would be black on black.
                self.bus.vga.vram_text.fill(0);
                self.bus.text_mem_mut().as_chunks_mut::<2>().0.fill([0x20, 0x07]);
            }
        }
        self.bus.vga.mark_dirty_full();

        // Copy bytes
        self.bus.load_bytes(start_addr, &shell_code);

        // A program that ended in real mode leaves the limits of its data
        // segment registers to the shell and the programs it starts next,
        // as on DOS, where COMMAND.COM gets control back with real-mode
        // segment loads (see `restore_context`). A machine that was off or
        // a program that ended in protected mode gets them reset.
        let kept = (!booted && !self.pe()).then_some(self.seg);
        // Reset CPU State to "Boot" values
        self.reset_to_real_mode();
        if let Some(kept) = kept {
            for seg in [Seg::ES, Seg::SS, Seg::DS, Seg::FS, Seg::GS] {
                self.seg[seg as usize] = kept[seg as usize];
            }
        }
        self.set_cs(SHELL_SEGMENT);
        self.set_ds(SHELL_SEGMENT);
        self.set_es(SHELL_SEGMENT);
        self.set_ss(SHELL_SEGMENT);
        self.set_ip(0x100); // Entry Point
        self.set_sp(SHELL_STACK);
        self.set_bp(0);

        self.set_ax(0);
        self.set_bx(0);
        self.set_cx(0);
        self.set_dx(0);
        self.set_si(0);
        self.set_di(0);

        self.flags = CpuFlags::from_bits_truncate(0x0202); // Reset Flags (IF=1)
        self.state = CpuState::Running;
        self.idle = false;
        let slave_imr = self.bus.pic.slave.imr;
        self.bus.reset_timers();
        self.bus.reset_serial_irqs();
        self.keep_resident_irqs(slave_imr);
        self.bus.reset_sound();
        // A note the ended program was playing on the speaker would sound
        // on at the prompt, with nothing left to switch it off.
        if aborted {
            self.bus.silence_speaker();
        }
        self.bus.reset_network();
        // No program runs any more: its extended memory and A20 go too,
        // but for what resident programs hold, and a reset from now on is
        // a cold boot.
        let a20 = self.bus.xms.program_ended();
        crate::vcpi::program_ended(&mut self.bus);
        self.bus.dpmi.reset();
        // The loops of a program that ends here get their summaries.
        crate::win32::trace::flush(self);
        self.bus.win32.reset();
        // Under builtin_windows=auto the built-in Windows' files go with
        // its last program, also when the frontend closed it or it aborted,
        // which don't pass through win32::process_ended.
        crate::win32::dll_files::sync(&mut self.bus);
        // The addresses of its values mean nothing to the next program.
        self.bus.freezes.clear();
        if self.bus.ems.is_some() {
            self.bus.ems = Some(crate::ems::Ems::new());
        }
        self.bus.set_a20(a20);
        if a20 {
            self.bus.kbc.output_port |= crate::kbc::OUT_A20;
        } else {
            self.bus.kbc.output_port &= !crate::kbc::OUT_A20;
        }
        self.bus.cmos.set(crate::cmos::SHUTDOWN_STATUS, 0);

        self.bus.disk.close_all_files();
        crate::dos_files::write_table(&mut self.bus);
        if afresh {
            crate::dos_data::write(&mut self.bus);
            crate::dos_data::write_driver_code(&mut self.bus);
            self.bus.write_8(verify_flag, verify);
            self.bus.write_8(break_flag, ctrl_break);
        }
        // DOS has left every call, also one whose interrupt's handler
        // ended the program with a divide overflow (INT 00h).
        crate::dos_data::clear_in_dos(&mut self.bus);
        // Until the next DOS call writes the SDA, nothing in it counts as a
        // program's.
        self.bus.sda_written = None;

        // With expanded memory, DOS runs in virtual-8086 mode under the
        // built-in monitor, as under EMM386.
        if crate::v86mon::installed(&self.bus) {
            crate::v86mon::install_rom(&mut self.bus);
            crate::v86mon::enter(self);
        }

        self.bus.log_string("[SYSTEM] Shell Loaded. Ready.");
    }

    // Helper to read a u16 from a byte slice (Little Endian)
    #[allow(dead_code)]
    fn read_u16_le(data: &[u8], offset: usize) -> u16 {
        let low = data[offset] as u16;
        let high = data[offset + 1] as u16;
        (high << 8) | low
    }

    /// The contents of a program or batch file, on any drive: a host
    /// directory, a disk or CD image or a drive held in memory. Reading
    /// what DOS's EXEC reads takes the time the drive's speed says
    /// (`diskio::program_image_len`).
    pub(crate) fn read_program_file(&mut self, filename: &str) -> Option<crate::memfs::Bytes> {
        self.read_program(filename, false)
    }

    /// `read_program_file` of a Windows program that the built-in Windows
    /// loads: reading what its loader reads takes the drive's time.
    pub(crate) fn read_module_file(&mut self, filename: &str) -> Option<crate::memfs::Bytes> {
        self.read_program(filename, true)
    }

    fn read_program(&mut self, filename: &str, windows: bool) -> Option<crate::memfs::Bytes> {
        let bytes = self.peek_program_file(filename)?;
        let image = crate::diskio::program_image_len(&bytes, windows);
        self.charge_program_read(filename, image as u32);
        Some(bytes)
    }

    /// `read_program_file` without the drive's time, for a file that may
    /// be passed over after a look at its headers: its caller charges
    /// what it read (`charge_program_read`).
    pub(crate) fn peek_program_file(&mut self, filename: &str) -> Option<crate::memfs::Bytes> {
        let ours = crate::reelmagic::program_to_load(&self.bus, filename);
        let filename = ours.as_deref().unwrap_or(filename);
        self.bus.disk.program_data(filename)?.read().ok()
    }

    /// Charge the drive of the program file `filename` for opening it and
    /// reading its first `bytes`, at the speed the drive's setting says.
    pub(crate) fn charge_program_read(&mut self, filename: &str, bytes: u32) {
        if let Some(drive) = self.bus.disk.drive_of(filename) {
            let key = self.bus.disk.file_key(filename);
            let access = crate::disknoise::Access::File { write: false, key };
            self.bus.drive_activity(drive, crate::diskio::OPEN_BYTES + bytes, access);
            self.bus.cd_path_read(filename, bytes);
        }
    }

    /// Start the built-in DOS as the session does (`startup`): the shell,
    /// the box above its first prompt, then the startup's command lines
    /// and batch files.
    pub fn start_dos(&mut self) {
        // The folder that was C: until the configuration's drives were
        // mounted isn't the machine's.
        self.bus.disk.forget_unmounted();
        self.startup.refused.clear();
        self.load_shell();
        if self.post_mode != crate::post::PostMode::Off {
            // The box comes when the POST ends.
            crate::post::begin(self, self.post_mode);
        } else {
            let (notes, update) = (self.startup.notes.clone(), self.startup.update.clone());
            crate::video::print_banner(self, &notes, update.as_deref());
        }
        for item in self.startup.commands.clone() {
            match item {
                crate::boot::StartupItem::Lines(lines) => self.queue_batch_lines(&lines),
                crate::boot::StartupItem::HostLines(lines) => self.queue_host_lines(&lines),
                crate::boot::StartupItem::BatchFile(file) => {
                    self.queue_batch_file(&file);
                }
            }
        }
    }

    /// Run a .BAT file from the virtual disk once the batch lines queued
    /// before it have run, as AUTOEXEC.BAT after the config's [autoexec].
    /// Returns false if the file can't be located or read.
    pub fn queue_batch_file(&mut self, filename: &str) -> bool {
        let Some(bytes) = self.read_program_file(filename) else {
            return false;
        };
        self.bus.log_string(&format!("[BATCH] Queueing {} ({} bytes)", filename, bytes.len()));
        self.batch.append_file(filename, &bytes, "");
        true
    }

    /// Run the player's own command lines once the batch lines queued
    /// before them have run: their configuration's [autoexec].
    pub fn queue_host_lines<I, S>(&mut self, lines: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.batch.append_lines(lines, crate::host_guard::Actor::Host);
    }

    /// A program starts in this machine (`guest_ran`).
    pub fn guest_runs(&mut self) {
        crate::savestate::owners::guest_runs();
        self.guest_ran = true;
        self.actor = crate::host_guard::Actor::Guest;
    }

    /// Run shell command lines once the batch lines queued before them
    /// have run, as if they were a batch file: a game's commands.
    pub fn queue_batch_lines<I, S>(&mut self, lines: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.batch.append_lines(lines, crate::host_guard::Actor::Guest);
    }

    /// Start the batch file `filename` with the parameters `args`, `name`
    /// being how it was called (its `%0`): in place of the batch file
    /// running when a batch line starts it, else (and with `call`) before
    /// the batch lines waiting. Returns false if it can't be read.
    pub fn start_batch_file(&mut self, filename: &str, name: &str, args: &str, call: bool) -> bool {
        let Some(bytes) = self.read_program_file(filename) else {
            return false;
        };
        self.bus.log_string(&format!("[BATCH] Starting {} ({} bytes)", filename, bytes.len()));
        self.batch.start_file(name, &bytes, args, call);
        let path = self.bus.disk.qualify_path(filename);
        self.batch.started_from(path.unwrap_or_default());
        true
    }

    /// Load a program: from the shell (`segment` None), into the largest
    /// free block of conventional memory (`load_low`), or for EXEC, into
    /// the block allocated for it at PSP segment `segment`.
    pub fn load_executable(&mut self, filename: &str, segment: Option<u16>) -> bool {
        // From the shell or the host: the file may be new (`look_again`).
        self.bus.disk.look_again();
        let Some(bytes) = self.read_program_file(filename) else {
            return false;
        };
        match segment {
            Some(segment) => self.load_program_bytes(filename, &bytes, Placement::Child(segment)),
            None => self.load_low(filename, &bytes),
        }
    }

    /// EXEC: load a program already read from `filename` (with
    /// `read_program_file`) into the block allocated for it at `segment`.
    pub(crate) fn load_child(&mut self, filename: &str, bytes: &[u8], segment: u16) -> bool {
        self.load_program_bytes(filename, bytes, Placement::Child(segment))
    }

    /// LOADHIGH: load a program from the shell into the largest free upper
    /// memory block, if it fits there, else as `load_executable` does.
    /// Upper memory is linked while it runs, and what it allocates and the
    /// programs it starts go there first, as COMMAND.COM has it for
    /// LOADHIGH (fixtures/probe-dos-resident-child). `load_shell` puts both
    /// back.
    pub fn load_executable_high(&mut self, filename: &str) -> bool {
        if !self.load_high(filename) {
            return false;
        }
        if crate::mcb::link_upper(&mut self.bus, true) {
            self.alloc_strategy = 0x80;
        }
        true
    }

    fn load_high(&mut self, filename: &str) -> bool {
        self.bus.disk.look_again();
        let Some(bytes) = self.read_program_file(filename) else {
            return false;
        };
        let chain = crate::mcb::walk_upper(&mut self.bus);
        let free: Vec<_> = chain.into_iter().filter(|(_, block)| block.is_free()).collect();
        let largest = free.iter().map(|(_, block)| block.size).max().unwrap_or(0);
        let paras = exec_block_paras(&bytes).map_or(largest, |wanted| wanted.min(largest));
        let block = free.into_iter().find(|(_, block)| block.size >= paras);
        let Some((mcb_seg, _)) = block.filter(|_| largest >= program_paras(&bytes)) else {
            self.bus.log_string(&format!("[DOS] LOADHIGH: {} doesn't fit in upper memory, loading it low", filename));
            return self.load_low(filename, &bytes);
        };
        self.load_into_block(filename, &bytes, mcb_seg)
    }

    /// Load a program from the shell into conventional memory: above the
    /// resident programs, or into a free block below them, which the
    /// program that started one of them has left. DOS gives a program the
    /// largest free block, and an EXE file whose header asks for less the
    /// first that has it (fixtures/probe-dos-resident-child).
    fn load_low(&mut self, filename: &str, bytes: &[u8]) -> bool {
        let above = crate::mcb::low_end(&self.bus).saturating_sub(self.transient_segment());
        let end = self.resident_end;
        let chain = crate::mcb::walk(&mut self.bus);
        let below: Vec<_> =
            chain.into_iter().filter(|(seg, block)| *seg < end && block.is_free()).collect();
        let largest = below.iter().map(|(_, block)| block.size).fold(above, u16::max);
        let paras = exec_block_paras(bytes).map_or(largest, |wanted| wanted.min(largest));
        match below.into_iter().find(|(_, block)| block.size >= paras) {
            Some((mcb_seg, _)) => self.load_into_block(filename, bytes, mcb_seg),
            None => self.load_program_bytes(filename, bytes, Placement::Shell),
        }
    }

    /// Load a program from the shell into the free block at `mcb_seg`: all
    /// of it, or what an EXE file's header asks for at most, as EXEC does.
    fn load_into_block(&mut self, filename: &str, bytes: &[u8], mcb_seg: u16) -> bool {
        let psp = mcb_seg + 1;
        let block = crate::mcb::read_mcb(&mut self.bus, mcb_seg);
        let mcb = crate::mcb::Mcb { owner: 0xFFFF, ..block };
        crate::mcb::write_mcb(&mut self.bus, mcb_seg, &mcb);
        if let Some(paras) = exec_block_paras(bytes).filter(|&paras| paras < block.size) {
            let _ = crate::mcb::resize(&mut self.bus, psp, paras);
        }
        if !self.load_program_bytes(filename, bytes, Placement::Block(psp)) {
            let _ = crate::mcb::free(&mut self.bus, psp);
            return false;
        }
        let mcb = crate::mcb::read_mcb(&mut self.bus, mcb_seg);
        crate::mcb::write_mcb(&mut self.bus, mcb_seg, &crate::mcb::Mcb { owner: psp, ..mcb });
        crate::mcb::name_program(&mut self.bus, psp, filename);
        true
    }

    fn load_program_bytes(&mut self, filename: &str, bytes: &[u8], placement: Placement) -> bool {
        // Those on Z: are rust-dos's own.
        let path = self.bus.disk.qualify_path(filename);
        if !path.is_some_and(|path| path.starts_with("Z:")) {
            self.guest_runs();
        }
        self.programs_loaded += 1;
        self.bus.log_string(&format!(
            "[DOS] Loading {} ({} bytes)",
            filename,
            bytes.len()
        ));
        self.bus.reset_log_limits();
        // A program whose file a game fix patches as it loads
        // (`game_fixes`: Lands of Lore 2's launcher).
        let patched = self.patch_at_load(filename, bytes);
        let bytes = patched.as_deref().unwrap_or(bytes);

        // Check for EXE Signature ("MZ")
        let loaded = if bytes.len() > 2 && bytes[0] == 0x4D && bytes[1] == 0x5A {
            let loaded = self.load_exe(bytes, placement);
            // A Win32 program, with the built-in Windows on, starts from
            // its DOS stub's place, in its DOS process.
            if loaded {
                crate::win32::prepare(self, filename, bytes);
            }
            loaded
        } else {
            self.load_com(bytes, placement)
        };
        if loaded {
            // A program starts with its DTA at PSP:0080h, over its command
            // tail.
            self.bus.dta_segment = self.current_psp;
            self.bus.dta_offset = 0x80;
            self.program = filename.rsplit(['\\', '/', ':']).next().unwrap_or(filename).to_ascii_uppercase();
            let (cs, ip) = (self.cs(), self.ip());
            // Physical, as the debugger's breakpoints are: through the page
            // tables of a virtual machine (Windows' 386 enhanced mode).
            let lin = self.get_physical_addr(cs, ip);
            let entry = self.peek_translate(lin as u32).map_or(lin, |p| p as usize);
            let events = &mut self.programs;
            events.started += 1;
            events.running += 1;
            events.entry = entry;
            events.entry_cs_ip = (cs, ip);
            events.name = self.program.clone();
            events.psp = self.current_psp;
        }
        if loaded && !matches!(placement, Placement::Child(_)) {
            // A program started from the shell gets the master environment
            // in the shell's environment area. (EXEC gives a child its own
            // copy of the parent's environment.) COMMAND.COM runs it by
            // its path in 8.3 names (fixtures/probe-dos-command-line).
            let path = crate::win32::short_path(self, &self.program_path(filename));
            self.apply_env_rules();
            let mut block = self.environment_block(&path);
            let layout = crate::dos_data::layout(&self.bus);
            if block.len() > layout.environment_bytes() {
                self.bus.log_string("[DOS] The environment doesn't fit in its area, cut short");
                block.truncate(layout.environment_bytes() - 2);
                block.extend_from_slice(&[0, 0]);
            }
            let env_phys = self.get_physical_addr(layout.environment, 0) as u32;
            self.bus.guest_write_bytes(env_phys, &block);
            let psp_phys = self.get_physical_addr(self.current_psp, 0) as u32;
            self.bus.guest_write_16(psp_phys + 0x2C, layout.environment);
            // Its MCB names the program as the owner, with the size of the
            // block, as MS-DOS's EXEC allocates it: the variables, the
            // count and the path, in paragraphs. Runtimes check the owner
            // before they read a variable (the BASIC of Z's installer
            // finds none otherwise). The rest of the area up to the first
            // MCB is a free block, so the chain read from it reaches the
            // first MCB.
            let area = layout.first_mcb - layout.environment;
            let size = (block.len().div_ceil(16) as u16).min(area);
            let mcb = crate::mcb::Mcb {
                signature: crate::mcb::MCB_M,
                owner: self.current_psp,
                size,
            };
            crate::mcb::write_mcb(&mut self.bus, layout.environment - 1, &mcb);
            let name_phys = self.get_physical_addr(layout.environment - 1, 8) as u32;
            self.bus.guest_write_bytes(name_phys, &[0; 8]);
            if size < area {
                let rest = crate::mcb::Mcb {
                    signature: crate::mcb::MCB_M,
                    owner: crate::mcb::FREE_OWNER,
                    size: area - size - 1,
                };
                crate::mcb::write_mcb(&mut self.bus, layout.environment + size, &rest);
            }
        }
        if loaded && !matches!(placement, Placement::Child(_)) {
            self.shell_program = self.current_psp;
        }
        if loaded && placement == Placement::Shell {
            crate::mcb::name_program(&mut self.bus, self.current_psp, filename);
        }
        // A program started by another keeps what that one has, unless it
        // brings its own host. In a DOS machine of the built-in Windows the
        // host is Windows', which no DOS extender gets past.
        let own = loaded
            && !crate::win32::dosvm::dos_turn(&self.bus.win32)
            && crate::dpmi::passes_over(bytes);
        if loaded && (own || !matches!(placement, Placement::Child(_))) {
            if own && self.bus.dpmi.enabled {
                self.bus.log_string("[DPMI] The program loads Glide's DOS overlay: DOS/4GW is its own DPMI host");
            }
            self.bus.dpmi.passed_over = own.then_some(self.current_psp);
        }
        loaded
    }

    /// The program file `bytes`, read from `filename`, as a game fix
    /// patches it before it loads, or None when no fix applies.
    fn patch_at_load(&mut self, filename: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        self.bus.log_listed_misses(crate::game_fixes::Start::Dos, filename, bytes);
        if !self.bus.game_fixes {
            return None;
        }
        let bus = &self.bus;
        let (fix, patched) = crate::game_fixes::patch_at_load(
            filename,
            bytes,
            |path| bus.disk.is_file(path),
            |fix| bus.game_fix_enabled(fix),
        )?;
        self.bus.log_string(&format!(
            "[game fix] {}: {} ({}): {} patched as it loads",
            fix.name, fix.game, fix.reason, filename
        ));
        self.bus.game_fix_applied(fix.name);
        Some(patched)
    }

    /// A variable of the master environment.
    pub fn get_env(&self, name: &str) -> Option<&str> {
        variable(&self.environment, name)
    }

    /// Set a variable of the master environment, or remove it when `value`
    /// is empty. Names are upper case, as COMMAND.COM stores them. Returns
    /// false, changing nothing, when the environment would no longer fit
    /// in its area with a program's path after it: out of environment
    /// space. While a secondary COMMAND.COM runs a command line, they are
    /// its own, in a block that grows (`command_com`).
    pub fn set_env(&mut self, name: &str, value: &str) -> bool {
        let name = name.to_ascii_uppercase();
        let existing = self.environment.iter().position(|(n, _)| *n == name);
        let old = existing.map_or(0, |i| name.len() + 2 + self.environment[i].1.len());
        let new = if value.is_empty() { 0 } else { name.len() + 2 + value.len() };
        let room = match self.secondary {
            Some(_) => crate::command_com::MAX_ENVIRONMENT,
            None => crate::dos_data::layout(&self.bus).environment_bytes(),
        };
        if new > old && self.environment_block("").len() - old + new + MAX_PATH > room {
            return false;
        }
        match (existing, value.is_empty()) {
            (Some(i), true) => {
                self.environment.remove(i);
            }
            (Some(i), false) => self.environment[i].1 = value.to_string(),
            (None, false) => self.environment.push((name, value.to_string())),
            (None, true) => {}
        }
        true
    }

    /// Replace the settings' variables and bring them into the environment.
    pub fn set_env_rules(&mut self, rules: Vec<crate::env_inject::Rule>) {
        self.env_injector.set_rules(rules);
        self.apply_env_rules();
    }

    /// Bring the settings' variables into the environment, unless the guest set them.
    pub fn apply_env_rules(&mut self) {
        let mut injector = std::mem::take(&mut self.env_injector);
        let fit = injector.apply(self);
        self.env_injector = injector;
        if !fit {
            self.bus.log_string("[ENV] The environment is out of space for the settings' variables");
        }
    }

    /// Lay DOS's tables out packed below the first MCB, as DOS=HIGH has
    /// them, or spread out up to 0FFFh, with no program running. Resident
    /// programs keep the layout until rust-dos starts again.
    pub fn set_dos_high(&mut self, high: bool) -> Result<(), String> {
        if self.bus.dos_high == high {
            return Ok(());
        }
        if self.resident_end != crate::mcb::first_free(&self.bus) {
            return Err("Resident programs are in conventional memory: dos_high changes the next time rust-dos starts".to_string());
        }
        let layout = if high { crate::dos_data::HIGH } else { crate::dos_data::LOW };
        if self.environment_block("").len() + MAX_PATH > layout.environment_bytes() {
            return Err("The environment is too large for dos_high: it stays off".to_string());
        }
        // The shell and DOS's data segment stay; what is after it moves.
        let from = crate::dos_data::HIGH.sft as usize * 16;
        let to = crate::dos_data::LOW.first_mcb as usize * 16 + 16;
        let _ = crate::mcb::link_upper(&mut self.bus, false);
        self.bus.dos_high = high;
        self.bus.fill_ram(from..to, 0);
        crate::mcb::init_empty(&mut self.bus);
        crate::mcb::build_upper(&mut self.bus);
        self.resident_end = crate::mcb::first_free(&self.bus);
        crate::dos_files::write_table(&mut self.bus);
        crate::dos_data::write(&mut self.bus);
        Ok(())
    }

    /// Fully qualified DOS path of a program file name.
    pub fn program_path(&self, filename: &str) -> String {
        self.bus
            .disk
            .qualify_path(filename)
            .unwrap_or_else(|| filename.to_ascii_uppercase())
    }

    /// An environment block with the master environment's variables,
    /// followed, as DOS 3+ does, by a word count of 1 and the program's
    /// fully qualified path. Programs find their own directory (and DOS
    /// extenders their own EXE file) through that path.
    pub fn environment_block(&self, program_path: &str) -> Vec<u8> {
        let mut block = Vec::new();
        for (name, value) in &self.environment {
            block.extend(crate::dosstr::to_bytes(name));
            block.push(b'=');
            block.extend(crate::dosstr::to_bytes(value));
            block.push(0);
        }
        if self.environment.is_empty() {
            block.push(0);
        }
        block.push(0);
        block.extend_from_slice(&[0x01, 0x00]);
        block.extend_from_slice(program_path.as_bytes());
        block.push(0);
        block
    }

    /// Write a program's command tail to its PSP (offset 80h: length, the
    /// text, CR): `args` as `exec::command_tail` has them.
    pub fn set_command_tail(&mut self, psp: u16, args: &str) {
        let tail = crate::exec::command_tail(args);
        let psp_phys = self.get_physical_addr(psp, 0) as u32;
        self.bus.guest_write_8(psp_phys + 0x80, tail.len() as u8);
        self.bus.guest_write_bytes(psp_phys + 0x81, &tail);
        self.bus.guest_write_8(psp_phys + 0x81 + tail.len() as u32, 0x0D);
    }

    /// INT 21h AH=4Bh AL=03h — Load Overlay.
    ///
    /// Loads an EXE file's image (minus the MZ header) into a caller-specified
    /// memory block and applies relocations using a caller-supplied relocation
    /// factor. Does NOT create a PSP, does NOT change CS:IP or SS:SP, and does
    /// NOT start the overlay running — control returns to the caller, which
    /// will typically `CALL` or `JMP` into the overlay. Accepts .COM files too
    /// (no header, no relocations — just a raw copy into the overlay segment).
    ///
    /// `load_segment` = the segment at which the image bytes begin.
    /// `reloc_factor` = value added to every relocated 16-bit target.
    pub fn load_overlay(&mut self, filename: &str, load_segment: u16, reloc_factor: u16) -> bool {
        let bytes = match self.read_program_file(filename) {
            Some(b) => b,
            None => {
                self.bus
                    .log_string(&format!("[DOS] Overlay: cannot read '{}'", filename));
                return false;
            }
        };

        self.bus.log_string(&format!(
            "[DOS] Overlay load '{}' ({} bytes) -> seg {:04X} reloc_factor {:04X}",
            filename,
            bytes.len(),
            load_segment,
            reloc_factor
        ));

        // COM-style overlay (no MZ header, no relocations)
        if bytes.len() < 0x1C || &bytes[0..2] != b"MZ" {
            let phys = self.get_physical_addr(load_segment, 0) as u32;
            self.bus.guest_write_bytes(phys, &bytes);
            return true;
        }

        // EXE overlay
        let header_paras = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        let header_size = header_paras * 16;
        if header_size > bytes.len() {
            self.bus
                .log_string("[DOS] Overlay: header larger than file");
            return false;
        }
        let reloc_count = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
        let reloc_offset = u16::from_le_bytes([bytes[24], bytes[25]]) as usize;

        // Bound extenders keep data after the MZ load module, which they
        // read themselves. As in load_exe, only copy the pages the header
        // counts; loading the whole file can overwrite the caller's memory.
        let image_end = mz_module_end(&bytes);

        // Copy image bytes directly at load_segment:0000 — no PSP, no offset.
        let image_phys = self.get_physical_addr(load_segment, 0) as u32;
        self.bus.guest_write_bytes(image_phys, &bytes[header_size..image_end]);

        // Apply relocations: each entry is (offset, segment); the 16-bit word
        // at (load_segment + segment):offset gets `reloc_factor` added to it.
        if reloc_count > 0 && reloc_offset + reloc_count * 4 <= bytes.len() {
            for i in 0..reloc_count {
                let e = reloc_offset + i * 4;
                let rel_offset = u16::from_le_bytes([bytes[e], bytes[e + 1]]);
                let rel_seg = u16::from_le_bytes([bytes[e + 2], bytes[e + 3]]);

                let target_seg = load_segment.wrapping_add(rel_seg);
                let at = self.get_physical_addr(target_seg, rel_offset) as u32;
                let cur = self.bus.guest_read_16(at);
                self.bus.guest_write_16(at, cur.wrapping_add(reloc_factor));
            }
        }

        true
    }

    /// The top of a program's memory, for its PSP: the end of conventional
    /// memory, or of the block EXEC or LOADHIGH allocated for it, which
    /// EXEC sizes to an EXE file's MAXALLOC.
    fn memory_top(&mut self, placement: Placement, load_segment: u16) -> u16 {
        match placement {
            Placement::Block(psp) | Placement::Child(psp) => {
                psp.saturating_add(crate::mcb::read_mcb(&mut self.bus, psp - 1).size)
            }
            Placement::Shell => crate::mcb::low_end(&self.bus),
        }
        .max(load_segment)
    }

    // COM loader
    fn load_com(&mut self, bytes: &[u8], placement: Placement) -> bool {
        let is_nested = matches!(placement, Placement::Child(_));
        let load_segment = match placement {
            Placement::Shell => self.transient_segment(),
            Placement::Child(segment) | Placement::Block(segment) => segment,
        };
        let start_offset = 0x100; // COM files always start at 100h
        // The program's segment is its block, up to 64 KB: EXEC may have
        // given a COM child a smaller one with another block's MCB right
        // after it, which the stack mustn't reach.
        let top = self.memory_top(placement, load_segment);
        let segment_bytes = ((top - load_segment) as usize * 16).min(0x10000);
        if top - load_segment < program_paras(bytes) {
            self.bus.log_string(&format!(
                "[DOS] The COM file doesn't fit in {:04X} paragraphs",
                top - load_segment
            ));
            return false;
        }

        // Re-install the HLE Interrupt Vectors — but ONLY for the top-level
        // load. A nested EXEC (segment.is_some()) must preserve the parent's
        // IVT: any TSR / overlay that installed an INT 21h (or other) hook
        // expects its handler to remain live while the child runs. Clobbering
        // the IVT here was breaking F-117's VGAME.EXE, which calls
        // `INT 21h AX=BFBFh` expecting an MPS-specific handler MISC.EXE had
        // registered during the boot-time overlay load.
        if !is_nested {
            self.install_bios_traps();
        }

        // Load the file data at offset 0x100
        let phys_code_start = self.get_physical_addr(load_segment, start_offset) as u32;
        self.bus.guest_write_bytes(phys_code_start, bytes);

        // COM State
        self.set_cs(load_segment);
        self.set_ds(load_segment);
        self.set_es(load_segment);
        self.set_ss(load_segment); // Stack is in the same segment
        self.set_ip(0x100); // Entry Point
        self.set_sp((segment_bytes - 2) as u16); // End of the segment
        // DOS pushes a 0, so that a RET ends the program through PSP:0000.
        let stack = self.get_physical_addr(load_segment, self.sp()) as u32;
        self.bus.guest_write_16(stack, 0);

        // Setup PSP (Program Segment Prefix) at CS:0000
        let psp_phys = self.start_psp(placement, load_segment, top);

        // [0x06] Bytes in Segment (CP/M compatibility)
        self.bus.guest_write_bytes(psp_phys + 6, &[0x03, 0x00]);

        // Offset 0x2C: environment segment, set by whoever started the
        // program (load_executable or EXEC).
        self.bus.guest_write_16(psp_phys + 0x2C, 0);
        // Offset 0x80: empty command tail, filled in by the caller.
        self.set_command_tail(load_segment, "");
        // The handle table: the parent's handles for a program EXEC
        // starts, the standard ones for one the shell starts.
        let parent = matches!(placement, Placement::Child(_)).then_some(self.current_psp);
        crate::dos_files::init_psp(&mut self.bus, load_segment, parent);
        self.current_psp = load_segment;

        self.bus.log_string(&format!(
            "[DOS] Loaded COM file at {:04X}:{:04X}",
            self.cs(), self.ip()
        ));
        // DOS gives a COM program the largest free block, up to `top`, and
        // the program owns it until it shrinks it with AH=4Ah. Loaders such
        // as Titus's CD loader unpack above their first 64 KB before they
        // resize, so a free block's MCB there would be overwritten. EXEC
        // and LOADHIGH allocated the block already: it stays as it is.
        self.heap_pointer = top;
        if placement == Placement::Shell {
            crate::mcb::init_for_program(&mut self.bus, load_segment, top - load_segment);
        }
        true
    }

    /// Start the PSP of a program at the segment `psp`, whose memory ends
    /// at the segment `top`, and return its address. A child gets its
    /// parent's in the bytes that DOS has no use for. Up to 7Bh they are 0
    /// in a program from the prompt (fixtures/probe-dos-load-memory). 7Ch
    /// to 7Fh, behind the second FCB, are written then by DOS or by
    /// COMMAND.COM, with what the probe can't tell. rust-dos leaves what
    /// was in memory there.
    fn start_psp(&mut self, placement: Placement, psp: u16, top: u16) -> u32 {
        let at = self.get_physical_addr(psp, 0) as u32;
        self.bus.guest_fill(at, 0x7C, 0);
        if matches!(placement, Placement::Child(_)) {
            let parent = self.get_physical_addr(self.current_psp, 0) as u32;
            for unused in [0x3C..0x40, 0x42..0x50, 0x53..0x5C, 0x7C..0x80] {
                for i in unused {
                    let byte = self.bus.guest_read_8(parent + i);
                    self.bus.guest_write_8(at + i, byte);
                }
            }
        }
        // 00h: INT 20h, which ends the program.
        self.bus.guest_write_bytes(at, &[0xCD, 0x20]);
        // 02h: the end of conventional memory, or of the block allocated
        // for the program, which tells it how much memory it has.
        self.bus.guest_write_16(at + 2, top);
        at
    }

    // EXE loader
    fn load_exe(&mut self, bytes: &[u8], placement: Placement) -> bool {
        if bytes.len() < 0x20 || &bytes[0..2] != b"MZ" {
            self.bus.log_string("[DOS] Invalid EXE: Missing MZ header");
            return false;
        }

        // Parse Header
        let header_paragraphs = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        let header_size = header_paragraphs * 16;

        let min_alloc = u16::from_le_bytes([bytes[10], bytes[11]]);
        let max_alloc = u16::from_le_bytes([bytes[12], bytes[13]]);
        let init_ss = u16::from_le_bytes([bytes[14], bytes[15]]);
        let init_sp = u16::from_le_bytes([bytes[16], bytes[17]]);
        let init_ip = u16::from_le_bytes([bytes[20], bytes[21]]);
        let init_cs = u16::from_le_bytes([bytes[22], bytes[23]]);
        let reloc_table_offset = u16::from_le_bytes([bytes[24], bytes[25]]) as usize;
        let reloc_count = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;

        // MS-DOS clears no memory as a program starts, neither the free
        // memory it gets nor its own below the first MCB
        // (fixtures/probe-dos-load-memory). The latter holds the IRET that
        // INT 01h, 03h and 04h point at (`shell::dos_iret`): James Bond: The
        // Stealth Affair runs an INT 3, and hung where that byte was cleared.

        // Re-install the HLE Interrupt Vectors — only for the top-level load.
        // See the same guard in load_com for the reason: nested EXECs must
        // preserve the parent's IVT so TSR / overlay-installed hooks survive.
        if !matches!(placement, Placement::Child(_)) {
            self.install_bios_traps();
        }

        let load_segment: u16 = match placement {
            Placement::Shell => self.transient_segment(),
            Placement::Child(segment) | Placement::Block(segment) => segment,
        };

        // Load Binary
        // Safety check: ensure header doesn't point past EOF
        if header_size > bytes.len() {
            self.bus
                .log_string("[DOS] Invalid EXE: Header larger than file");
            return false;
        }

        // The load module is the whole pages of 512 bytes that the MZ
        // header counts (`mz_module_end`).
        let image_end = mz_module_end(bytes);
        let image_data = &bytes[header_size..image_end];

        // Determine the child's memory block size. Two paths:
        //
        //  * Fresh boot (segment == None): rebuild the MCB chain from scratch
        //    giving the program min(max_alloc, available) paragraphs per the
        //    MZ header, then init a trailing free block.
        //
        //  * Nested EXEC (segment == Some): the caller has already allocated
        //    an MCB for us via mcb::alloc. We simply read its size and leave
        //    the chain alone so the parent's allocations stay intact.
        //
        // A header asking for no memory at all, MINALLOC and MAXALLOC both
        // 0, means "load high": the program gets the whole block, its PSP at
        // the bottom as always, and its image at the top (KRNL386.EXE, which
        // builds Windows' first heap in the memory between the two).
        let load_high = min_alloc == 0 && max_alloc == 0;
        let image_paras = mz_module_paras(bytes) as u16;
        let min_program_paras = 0x10 + image_paras + min_alloc;

        let program_paras = if placement == Placement::Shell {
            let available = crate::mcb::low_end(&self.bus).saturating_sub(load_segment);
            let desired = if load_high {
                u16::MAX
            } else if max_alloc == 0 {
                min_program_paras
            } else {
                min_program_paras.saturating_add(max_alloc - min_alloc.min(max_alloc))
            };
            let paras = if desired >= available {
                available.saturating_sub(1).max(min_program_paras)
            } else {
                desired.max(min_program_paras)
            };
            crate::mcb::init_for_program(&mut self.bus, load_segment, paras);
            paras
        } else {
            // The caller allocated an MCB for us; trust its size.
            let mcb = crate::mcb::read_mcb(&mut self.bus, load_segment.wrapping_sub(1));
            if !mcb.is_valid() {
                self.bus
                    .log_string("[DOS] Nested load_exe: MCB at load_segment-1 is invalid");
                return false;
            }
            if mcb.size < min_program_paras {
                self.bus.log_string(&format!(
                    "[DOS] Nested load_exe: MCB size {:04X} < required {:04X}",
                    mcb.size, min_program_paras
                ));
                return false;
            }
            mcb.size
        };
        let relocation_base_segment = if load_high {
            load_segment + program_paras - image_paras
        } else {
            load_segment + 0x10
        };

        // Standard loader
        // DOS behavior: Skip the header, load the rest to CS:0000 (after PSP)
        let image_start_phys = self.get_physical_addr(relocation_base_segment, 0) as u32;
        self.bus.guest_write_bytes(image_start_phys, image_data);

        // Relocations
        // The file contains a table of pointers (Segment:Offset).
        // We must add 'relocation_base_segment' to the value found at those pointers.
        if reloc_count > 0 && reloc_table_offset + (reloc_count * 4) <= bytes.len() {
            for i in 0..reloc_count {
                let offset_idx = reloc_table_offset + (i * 4);

                // Read the relocation entry (Target Offset, Target Segment)
                let rel_offset = u16::from_le_bytes([bytes[offset_idx], bytes[offset_idx + 1]]);
                let rel_seg = u16::from_le_bytes([bytes[offset_idx + 2], bytes[offset_idx + 3]]);

                // Calculate physical address of the value we need to patch
                // The target segment in the table is relative to the Image Start
                let target_seg = relocation_base_segment.wrapping_add(rel_seg);
                let at = self.get_physical_addr(target_seg, rel_offset) as u32;

                // PATCH: Add the actual start segment to the value
                let val = self.bus.guest_read_16(at).wrapping_add(relocation_base_segment);
                self.bus.guest_write_16(at, val);
            }
        }

        // Setup Registers
        self.set_ds(load_segment); // Point to PSP
        self.set_es(load_segment);

        // CS/SS are relative to the Image Start (relocation_base_segment)
        self.set_cs(relocation_base_segment.wrapping_add(init_cs));
        self.set_ss(relocation_base_segment.wrapping_add(init_ss));
        self.set_ip(init_ip);
        self.set_sp(init_sp);

        let top = self.memory_top(placement, load_segment);
        let psp_phys = self.start_psp(placement, load_segment, top);

        // Offset 0x80: empty command tail, filled in by the caller.
        self.set_command_tail(load_segment, "");
        // Offset 0x2C: environment segment, set by whoever started the
        // program (load_executable or EXEC).
        self.bus.guest_write_16(psp_phys + 0x2C, 0);
        // The handle table: the parent's handles for a program EXEC
        // starts, the standard ones for one the shell starts.
        let parent = matches!(placement, Placement::Child(_)).then_some(self.current_psp);
        crate::dos_files::init_psp(&mut self.bus, load_segment, parent);
        self.current_psp = load_segment;

        self.bus.log_string(&format!(
            "[DOS] Loaded. Entry CS:IP = {:04X}:{:04X}",
            self.cs(), self.ip()
        ));

        self.heap_pointer = load_segment + program_paras + 1;

        self.bus
            .log_string(&format!("[DEBUG] Heap starts at {:04X}", self.heap_pointer));


        true
    }
}

#[cfg(test)]
mod tests {
    use super::Cpu;
    use crate::voodoo::{regs::FBI_INIT0, Board};

    #[test]
    fn closing_program_resets_voodoo_output() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.configure_voodoo(Some(Board::Max));
        let voodoo = cpu.bus.voodoo.as_mut().unwrap();
        voodoo.pci.clock_enabled = true;
        voodoo.reg[FBI_INIT0] |= 1;
        assert!(voodoo.output());

        cpu.close_program();

        assert!(!cpu.bus.voodoo.as_ref().unwrap().output());
    }

    #[test]
    fn load_shell_exits_banshee_extended_mode() {
        use crate::voodoo::banshee::{VGA_INIT0, VID_PROC_CFG};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.configure_voodoo(Some(Board::Voodoo3));
        cpu.load_shell();
        assert!(cpu.prompt_text_mode());
        cpu.bus.voodoo_write_32(VGA_INIT0, 0x0000_1140);
        cpu.bus.voodoo_write_32(VID_PROC_CFG, 0x0904_0081);
        assert!(cpu.bus.banshee().unwrap().extended());
        assert!(!cpu.prompt_text_mode());

        cpu.load_shell();

        assert!(!cpu.bus.banshee().unwrap().extended());
        assert!(cpu.prompt_text_mode());
    }

    /// An MZ file of `len` bytes whose header counts `pages` pages, 24
    /// bytes in the last one, and `header` paragraphs of header.
    fn mz(len: usize, pages: u16, header: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; len];
        bytes[0..2].copy_from_slice(b"MZ");
        bytes[2..4].copy_from_slice(&24u16.to_le_bytes());
        bytes[4..6].copy_from_slice(&pages.to_le_bytes());
        bytes[8..10].copy_from_slice(&header.to_le_bytes());
        bytes
    }

    #[test]
    fn an_mz_load_module_ends_with_its_last_page_or_the_file() {
        use super::{mz_module_end, program_paras};
        // Stunt Island's shape (#2858): the file goes on past the count of
        // the last page's bytes and ends inside that page.
        assert_eq!(mz_module_end(&mz(590, 2, 2)), 590);
        // DOS makes room for the whole page all the same.
        assert_eq!(program_paras(&mz(590, 2, 2)), 0x10 + 62);
        assert_eq!(program_paras(&mz(590, 4, 2)), 0x10 + 62);
        // Data after the last page, a bound extender's, stays out.
        assert_eq!(mz_module_end(&mz(800, 1, 2)), 512);
        // No pages: the whole file.
        assert_eq!(mz_module_end(&mz(100, 0, 2)), 100);
        // Never before the header's end, nor past the file's.
        assert_eq!(mz_module_end(&mz(1000, 1, 0x30)), 0x300);
        assert_eq!(mz_module_end(&mz(600, 1, 0x40)), 600);
    }
}
