//! The INT n of the tasks' 16-bit code: DOS (INT 21h), the multiplex
//! interrupt (INT 2Fh), DPMI (INT 31h), the BIOS, and the floating-point
//! emulator's interrupts that Microsoft's compilers emit (INT 34h-3Dh).
//!
//! DOS runs in Rust as the built-in DOS has it, on real-mode addresses:
//! as KRNL386 does, a call with pointers has what DOS is to read copied
//! into a transfer buffer in conventional memory, below 1 MB, DOS called
//! on it with real-mode segments in the registers, and what DOS wrote
//! copied back to the task's buffer. Reads and writes go in pieces of
//! the buffer's size. Memory, interrupt vectors, the DTA and the PSP are
//! the task's: blocks of the global heap, its own vectors, a DTA it
//! addresses by selector.

use super::thunk::{EAX, EBP, EBX, ECX, EDI, EDX, ESI, ESP};
use super::{global, ldt};
use crate::cpu::{Cpu, CpuFlags, Seg};
use crate::dpmi::Context;

/// The transfer buffer's paragraphs, and its parts: the data of a read
/// or write, two names, a DTA and the rest.
const TB_PARAS: u16 = 0x500;
const CHUNK: u32 = 0x4000;
const NAME1: u32 = 0x4000;
const NAME2: u32 = 0x4100;
const DTA: u32 = 0x4200;
const OTHER: u32 = 0x4300;
/// The longest name copied, and a DTA's bytes a search uses.
const NAME_MAX: u32 = 0x100;
const FIND_SIZE: u32 = 0x2B;

const CF: u32 = 0x0001;
const ZF: u32 = 0x0040;

/// DOS's error codes the tasks get here.
const INVALID_FUNCTION: u16 = 0x01;
const NO_MEMORY: u16 = 0x08;
const BAD_BLOCK: u16 = 0x09;
const BAD_FORMAT: u16 = 0x0B;

fn w(ctx: &Context, reg: usize) -> u16 {
    ctx.gpr[reg] as u16
}

fn set_w(ctx: &mut Context, reg: usize, value: u16) {
    ctx.gpr[reg] = ctx.gpr[reg] & 0xFFFF_0000 | value as u32;
}

fn set_al(ctx: &mut Context, value: u8) {
    ctx.gpr[EAX] = ctx.gpr[EAX] & !0xFF | value as u32;
}

fn sel(ctx: &Context, seg: Seg) -> u16 {
    ctx.seg[seg as usize]
}

fn set_cf(ctx: &mut Context, on: bool) {
    ctx.eflags = if on {
        ctx.eflags | CF
    } else {
        ctx.eflags & !CF
    };
}

/// Fail with DOS's error `code` in AX.
fn fail(ctx: &mut Context, code: u16) {
    set_w(ctx, EAX, code);
    set_cf(ctx, true);
}

/// The linear address of `sel`:`off` of the task.
fn at(cpu: &Cpu, sel: u16, off: u16) -> u32 {
    super::lin(cpu, sel, off)
}

/// The transfer buffer's segment and linear address.
fn tb(cpu: &Cpu) -> (u16, u32) {
    let seg = cpu.bus.win32.win16.tb;
    (seg, (seg as u32) << 4)
}

/// Take the transfer buffer from DOS when the Win16 process is made: a
/// block of conventional memory the DOS process owns, which the program
/// DOS loaded, whose block is mostly all of it, gives up the end of. The
/// blocks are DOS's own whichever process's page tables are on: a Win32
/// process's, whose first megabyte is the system's only below A000, when
/// it makes the Win16 process for its 16-bit calls (flat.rs).
pub fn init(cpu: &mut Cpu) -> Result<(), String> {
    let seg = crate::win32::dos(cpu, |cpu| {
        let psp = cpu.bus.win32.psp;
        crate::mcb::alloc(&mut cpu.bus, psp, TB_PARAS).or_else(|_| {
            crate::win32::dosvm::shrink_dos_process(cpu);
            crate::mcb::alloc(&mut cpu.bus, psp, TB_PARAS)
        })
    })
    .map_err(|_| "There isn't enough conventional memory for Windows.".to_string())?;
    cpu.bus.win32.win16.tb = seg;
    Ok(())
}

/// Give the transfer buffer back to DOS when the Win16 process ends. A
/// Win32 program's 16-bit calls make a Win16 process that ends with the
/// program, so one run can make many, and each takes a transfer buffer.
pub fn release(cpu: &mut Cpu) {
    let seg = cpu.bus.win32.win16.tb;
    if seg != 0 {
        let _ = crate::win32::dos(cpu, |cpu| crate::mcb::free(&mut cpu.bus, seg));
        cpu.bus.win32.win16.tb = 0;
    }
}

// Each task has a PDB (a PSP) of its own, as in Windows 3.1, and with it
// a table of file handles (JFT). KERNEL keeps the PDB at 100h in the
// task database, which it takes from conventional memory so that DOS
// reaches the PDB, and makes the running task's PDB the current DOS
// process at every task switch, so DOS finds a task's handles in its
// PDB, and a handle number means a file only within the PDB that opened
// it. Here the task database is a block of DOS's memory too, and the
// PDB's JFT the one DOS keeps in it at 18h, with the pointer at 34h and
// the size at 32h: DOS itself (the handle functions of dos_files.rs)
// allocates, duplicates and closes the handles there, and programs that
// read their PDB's table find it.
//
// A task's DOS calls run in its current PDB. Those it makes in protected
// mode (an INT 21h, DOS3Call, KERNEL's own file functions) go through
// `call_real`, which makes the PDB DOS's current process for the call
// (`in_task_pdb`). The real-mode code it calls (DPMI's INT 31h AX=0300h
// to 0302h, an INT that goes down to the real-mode vector table) runs
// with the PDB current until it returns (`enter_task_pdb`, and
// `realmode::returned`, which gives DOS the Windows process's PSP back).
//
// A task's current PDB is in its task database at 60h, as KERNEL keeps
// it (TDB_PDB): its own, or another a library switched to with INT 21h
// AH=50h, which Btrieve's WBTRCALL.DLL does to keep its files in a PDB
// of its own. The task's own PDB is `Task16::psp`, whose files close
// when the task ends (`free_pdb`).

/// A task database's bytes, the PDB the second half.
pub const TDB_SIZE: u32 = 0x200;
const TDB_PARAS: u16 = (TDB_SIZE / 16) as u16;

/// Where the PDB is in a task database.
pub const PDB_OFFSET: u32 = 0x100;
const PDB_IN_TDB: u16 = (PDB_OFFSET / 16) as u16;

/// Where a task database keeps the task's current PDB.
const TDB_PDB: u32 = 0x60;

/// The DOS segment of the PDB whose selector is `pdb`: the paragraph its
/// base is, if that is in the first megabyte, where DOS can reach it (in
/// conventional memory, or in an upper memory block linked into DOS's
/// chain). None for a PDB a save state made before the task databases
/// were in DOS's memory, in the global heap: such a task makes its DOS
/// calls in the Windows process's PSP, with the handles every task of
/// that state shares.
pub fn pdb_segment(cpu: &Cpu, pdb: u16) -> Option<u16> {
    let (base, _, _) = super::selector_base(cpu, pdb)?;
    (base % 16 == 0 && (0x600..0x10_0000).contains(&base)).then_some((base / 16) as u16)
}

/// The current PDB of the running task (INT 21h AH=51h), as a selector:
/// its own unless it switched to another (AH=50h). None outside a task.
pub fn current_pdb(cpu: &Cpu) -> Option<u16> {
    let t = super::current_task(cpu)?;
    let task = &cpu.bus.win32.win16.tasks[t];
    let tdb = global::get(cpu, task.handle)?.base;
    Some(super::read_16(cpu, tdb + TDB_PDB))
}

/// Make `pdb` the running task's current PDB (INT 21h AH=50h).
fn set_current_pdb(cpu: &mut Cpu, pdb: u16) {
    let Some(t) = super::current_task(cpu) else {
        return;
    };
    let handle = cpu.bus.win32.win16.tasks[t].handle;
    if let Some(a) = global::get(cpu, handle) {
        super::write_16(cpu, a.base + TDB_PDB, pdb);
    }
}

/// The DOS segment of the running task's current PDB, if DOS can reach
/// it (`pdb_segment`).
fn task_segment(cpu: &Cpu) -> Option<u16> {
    current_pdb(cpu).and_then(|pdb| pdb_segment(cpu, pdb))
}

/// Run `f` with the running task's current PDB as DOS's current process,
/// if it is one DOS can reach; DOS's own afterwards.
fn in_task_pdb<T>(cpu: &mut Cpu, f: impl FnOnce(&mut Cpu) -> T) -> T {
    let segment = task_segment(cpu);
    let saved = cpu.current_psp;
    if let Some(segment) = segment {
        cpu.current_psp = segment;
    }
    let result = f(cpu);
    cpu.current_psp = saved;
    result
}

/// KERNEL's SetHandleCount: room for `count` handles, at most 255, in
/// the handle table of the PDB the running task makes its DOS calls in,
/// as INT 21h AH=67h makes it for a DOS process. A larger table is a
/// block of conventional memory the PDB owns: when that PDB is the
/// task's own, the block goes with the task (`free_task_database`), and
/// when it is the Windows process's PSP (`pdb_segment`), with the
/// process. A table is never made smaller. Returns the handles the table
/// has room for afterwards: fewer than asked for when DOS has no memory
/// for a larger one.
pub fn set_handle_count(cpu: &mut Cpu, count: u16) -> u16 {
    let count = count.min(255);
    in_task_pdb(cpu, |cpu| {
        let psp = cpu.current_psp;
        crate::win32::dos(cpu, |cpu| {
            let grown = crate::dos_files::set_handle_count(&mut cpu.bus, psp, count);
            if grown == Err(0x08) {
                crate::win32::dosvm::shrink_dos_process(cpu);
                let _ = crate::dos_files::set_handle_count(&mut cpu.bus, psp, count);
            }
            crate::dos_files::handle_count(&mut cpu.bus, psp)
        })
    })
}

/// Make the running task's current PDB DOS's current process for the
/// real-mode code the task calls next, if DOS can reach it. It stays
/// current while that code runs, and `realmode::returned` gives DOS the
/// Windows process's PSP back when the task's last real-mode call
/// returns.
pub fn enter_task_pdb(cpu: &mut Cpu) {
    if let Some(segment) = task_segment(cpu) {
        cpu.current_psp = segment;
    }
}

/// A task database for a new task, in conventional memory, with its PDB
/// at 100h: the fields DOS reads and a JFT of standard handles
/// (`dos_files::init_task_psp`), and zeros elsewhere. The Windows process
/// owns its block, so that it goes with the process if a task's end never
/// frees it. Its segment, or None without the memory.
pub fn alloc_task_database(cpu: &mut Cpu) -> Option<u16> {
    crate::win32::dos(cpu, |cpu| {
        let process = cpu.bus.win32.psp;
        let segment = crate::mcb::alloc(&mut cpu.bus, process, TDB_PARAS)
            .or_else(|_| {
                crate::win32::dosvm::shrink_dos_process(cpu);
                crate::mcb::alloc(&mut cpu.bus, process, TDB_PARAS)
            })
            .ok()?;
        for i in 0..TDB_PARAS as u32 * 16 {
            cpu.bus.guest_write_8(segment as u32 * 16 + i, 0);
        }
        crate::dos_files::init_task_psp(&mut cpu.bus, segment + PDB_IN_TDB, process);
        Some(segment)
    })
}

/// The task database at `segment` (`alloc_task_database`) goes: the files
/// its PDB's handles refer to close, as KERNEL closes those an ending
/// task left open, and its block and a larger JFT the PDB got from INT
/// 21h AH=67h or SetHandleCount are DOS's free memory again. Other
/// tasks' files stay open, also where their handles have the same
/// numbers.
pub fn free_task_database(cpu: &mut Cpu, segment: u16) {
    let pdb = segment + PDB_IN_TDB;
    crate::win32::dos(cpu, |cpu| {
        crate::dos_files::close_all(&mut cpu.bus, pdb);
        let owned: Vec<u16> = crate::mcb::walk_all(&mut cpu.bus)
            .into_iter()
            .filter(|(_, mcb)| mcb.owner == pdb)
            .map(|(at, _)| at + 1)
            .collect();
        for block in owned.into_iter().chain([segment]) {
            let _ = crate::mcb::free(&mut cpu.bus, block);
        }
    });
}

/// A task's own PDB `pdb` (a selector) goes with its task database
/// (`free_task_database`), whose second half it is.
pub fn free_pdb(cpu: &mut Cpu, pdb: u16) {
    if let Some(segment) = pdb_segment(cpu, pdb) {
        free_task_database(cpu, segment - PDB_IN_TDB);
    }
}

/// The Win16 process ends: the PDBs of the tasks that haven't ended go
/// (`free_pdb`), their files closing.
pub fn free_pdbs(cpu: &mut Cpu) {
    let live: Vec<u16> = cpu
        .bus
        .win32
        .win16
        .tasks
        .iter()
        .filter(|t| t.exit_code.is_none())
        .map(|t| t.psp)
        .collect();
    for pdb in live {
        free_pdb(cpu, pdb);
    }
}

/// The selector of the real-mode segment `seg`, a 64 KB data segment
/// there, made the first time one is asked for.
pub fn segment_selector(cpu: &mut Cpu, seg: u16) -> u16 {
    let known = super::task::real_selector(cpu, seg);
    if known != 0 {
        return known;
    }
    let Some(sel) = cpu.bus.win32.win16.ldt.alloc(1) else {
        return 0;
    };
    let system = super::win16(cpu).system;
    ldt::write(
        cpu,
        system,
        sel,
        ldt::segment((seg as u32) << 4, 0xFFFF, ldt::ACCESS_DATA),
    );
    cpu.bus.win32.win16.real_selectors.push((seg, sel));
    sel
}

/// The task's INT `vector`, in its context `ctx`, which goes on after the
/// INT instruction.
pub fn interrupt(cpu: &mut Cpu, vector: u8, mut ctx: Context) {
    // A vector the task set (INT 21h AH=25h) that isn't one of these is
    // its own handler's: the handler runs as the INT's would.
    if !matches!(vector, 0x21 | 0x2F | 0x31 | 0x34..=0x3D)
        && let Some(handler) = vector_of(cpu, vector)
    {
        call_handler(cpu, ctx, handler);
        return;
    }
    match vector {
        0x21 => {
            if !int21(cpu, &mut ctx) {
                return;
            }
        }
        0x2F => {
            if !int2f(cpu, &mut ctx) {
                return;
            }
        }
        0x31 => {
            if !super::dpmi::int31(cpu, &mut ctx) {
                return;
            }
        }
        0x34..=0x3D => fpu_fixup(cpu, vector, &mut ctx),
        0x20 => {
            super::task::exit(cpu, 0, &ctx);
            return;
        }
        0x25 | 0x26 => absolute_disk(cpu, &mut ctx, vector == 0x26),
        // A handler a program put in the real-mode vector table, as
        // Windows 98 Setup does for INT 12h to run code of its own in
        // real mode.
        _ if hooked_in_real_mode(cpu, vector) => {
            let (tb_seg, _) = tb(cpu);
            enter_task_pdb(cpu);
            crate::win32::realmode::reflect_int(cpu, vector, ctx, tb_seg);
            return;
        }
        0x10 | 0x11 | 0x12 | 0x15 | 0x16 | 0x1A => bios(cpu, vector, &mut ctx),
        _ => {
            cpu.bus.log_string(&format!(
                "[W16] INT {:02X}h (AX {:04X}) isn't there, at {:04X}:{:04X}",
                vector,
                w(&ctx, EAX),
                sel(&ctx, Seg::CS),
                ctx.eip.wrapping_sub(2) as u16
            ));
        }
    }
    resume(cpu, &ctx);
}

/// Whether the real-mode vector table's handler of `vector` is in RAM,
/// in conventional memory or an upper memory block: a DOS program's, a
/// driver's or a task's own (through __0000H), which only runs in real
/// mode. The built-in BIOS's and DOS's handlers are in the ROMs, apart
/// from that of INT 00h in DOS's data segment, and their services are
/// called here directly. Windows reflects every software interrupt its
/// protected-mode code doesn't handle to the vector table; only those of
/// programs are reflected here.
///
/// Windows translates the services whose buffers are in segment
/// registers (the video BIOS, the disk, INT 15h, the mouse, VDS) and
/// copies the buffers below 1 MB. Those vectors are never reflected
/// here, hooked or not: a disk cache, a VESA driver or a mouse driver
/// would get the transfer buffer's segment in place of the task's
/// selector, and read, write or keep a pointer to the wrong memory.
fn hooked_in_real_mode(cpu: &Cpu, vector: u8) -> bool {
    if matches!(vector, 0x10 | 0x13 | 0x15 | 0x25 | 0x26 | 0x33 | 0x4B) {
        return false;
    }
    let handler = cpu.bus.read_32(vector as usize * 4);
    let linear = ((handler >> 16) * 16 + (handler & 0xFFFF)) as usize;
    let video = 0xA0000..0xC0000;
    let doss = linear == crate::dos_data::address(crate::dos_data::DIVIDE_ENTRY);
    handler != 0 && !doss && !video.contains(&linear) && !crate::bus::Bus::is_rom(linear)
}

/// Go on with the task's context `ctx`, at level 3.
fn resume(cpu: &mut Cpu, ctx: &Context) {
    crate::win32::system::load_context(cpu, ctx);
}

/// The handler the task set for `vector`, as selector:offset.
fn vector_of(cpu: &Cpu, vector: u8) -> Option<u32> {
    let t = super::current_task(cpu)?;
    cpu.bus.win32.win16.tasks[t]
        .vectors
        .iter()
        .find(|&&(v, _)| v == vector)
        .map(|&(_, h)| h)
}

/// Run the task's handler `handler` for an INT in `ctx`: the flags, CS
/// and IP pushed as an interrupt pushes them.
fn call_handler(cpu: &mut Cpu, mut ctx: Context, handler: u32) {
    let ss = sel(&ctx, Seg::SS);
    let base = super::selector_base(cpu, ss).map_or(0, |(b, _, _)| b);
    let mut sp = ctx.gpr[ESP] as u16;
    for word in [ctx.eflags as u16, sel(&ctx, Seg::CS), ctx.eip as u16] {
        sp = sp.wrapping_sub(2);
        super::write_16(cpu, base.wrapping_add(sp as u32), word);
    }
    set_w(&mut ctx, ESP, sp);
    ctx.seg[Seg::CS as usize] = (handler >> 16) as u16;
    ctx.eip = handler & 0xFFFF;
    ctx.eflags &= !0x0300;
    resume(cpu, &ctx);
}

/// The "MS-DOS" vendor extensions' entry point (INT 2Fh AX=168Ah),
/// far-called: AX=0100h gives the LDT's alias in AX, CF clear and ZF
/// and PF set, as Windows for Workgroups 3.11's enhanced mode does (the
/// probes' flags, 0246h); anything else sets CF.
pub fn ms_dos_extensions(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let alias = cpu.ax() == 0x0100 && *cpu.bus.win32.win16.win31_vmm;
    if alias {
        cpu.set_ax(super::ldt::LDT_ALIAS);
        cpu.set_cpu_flag(CpuFlags::ZF, true);
        cpu.set_cpu_flag(CpuFlags::PF, true);
    }
    cpu.set_cpu_flag(CpuFlags::CF, !alias);
    None
}

/// KERNEL's handler of the vectors a task didn't set, which INT 21h
/// AH=35h gives: an IRET.
pub fn default_vector(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    let base = cpu.seg_cache(Seg::SS).base;
    let sp = ctx.gpr[ESP] as u16;
    let read =
        |cpu: &Cpu, i: u16| super::read_16(cpu, base.wrapping_add(sp.wrapping_add(2 * i) as u32));
    let (ip, cs, flags) = (read(cpu, 0), read(cpu, 1), read(cpu, 2));
    set_w(&mut ctx, ESP, sp.wrapping_add(6));
    ctx.eip = ip as u32;
    ctx.seg[Seg::CS as usize] = cs;
    ctx.eflags = ctx.eflags & !0xFFFF | flags as u32 | 0x0202;
    resume(cpu, &ctx);
    None
}

/// Call the built-in DOS (or the BIOS's `vector`) with the registers of
/// `ctx` and the real-mode segments `ds` and `es`, on the host's real-mode
/// stack (realmode.rs), in the running task's current PDB. The registers
/// it returns, the segments too, in a context whose stack and segments
/// are otherwise `ctx`'s.
fn call_real(cpu: &mut Cpu, vector: u8, ctx: &Context, ds: u16, es: u16) -> (Context, u16, u16) {
    let saved = Context::of(cpu);
    let (ss, sp) = crate::win32::realmode::host_stack(cpu);
    let mut snapshot = cpu.snapshot();
    snapshot.gpr = ctx.gpr;
    cpu.restore(&snapshot);
    cpu.set_sp(sp.wrapping_sub(0x40));
    cpu.set_ss(ss);
    cpu.set_ds(ds);
    cpu.set_es(es);
    cpu.set_cpu_flag(CpuFlags::CF, false);
    in_task_pdb(cpu, |cpu| {
        crate::win32::dos(cpu, |cpu| crate::interrupts::handle_hle(cpu, vector))
    });
    let mut out = *ctx;
    out.gpr = cpu.snapshot().gpr;
    out.gpr[ESP] = ctx.gpr[ESP];
    // The video BIOS keeps BP but for AX=1130h, which gives a font's
    // offset in it.
    if vector != 0x10 {
        out.gpr[EBP] = ctx.gpr[EBP];
    }
    let flags = cpu.eflags_image() & (CF | ZF);
    out.eflags = ctx.eflags & !(CF | ZF) | flags;
    let segments = (cpu.ds(), cpu.es());
    crate::win32::system::load_context(cpu, &saved);
    (out, segments.0, segments.1)
}

/// INT 21h for KERNEL's functions: AX, BX, CX and DX, and a name DS:DX
/// points to if there is one. AX and DX that DOS returned, or its error.
pub fn call21(cpu: &mut Cpu, regs: [u16; 4], name: Option<&[u8]>) -> Result<(u16, u16), u16> {
    let (tb_seg, base) = tb(cpu);
    let mut ctx = Context::of(cpu);
    for (reg, value) in [EAX, EBX, ECX, EDX].into_iter().zip(regs) {
        set_w(&mut ctx, reg, value);
    }
    if let Some(name) = name {
        for (i, &b) in name
            .iter()
            .take(NAME_MAX as usize - 1)
            .chain(&[0])
            .enumerate()
        {
            cpu.bus.write_8((base + NAME1) as usize + i, b);
        }
        set_w(&mut ctx, EDX, NAME1 as u16);
    }
    let (out, _, _) = call_real(cpu, 0x21, &ctx, tb_seg, tb_seg);
    if out.eflags & CF != 0 {
        Err(w(&out, EAX))
    } else {
        Ok((w(&out, EAX), w(&out, EDX)))
    }
}

/// The transfer buffer's name, after a call that wrote one there (AH=60h).
pub fn name_returned(cpu: &Cpu, offset: u32) -> Vec<u8> {
    let (_, base) = tb(cpu);
    (0..NAME_MAX)
        .map(|i| cpu.bus.read_8((base + offset + i) as usize))
        .take_while(|&b| b != 0)
        .collect()
}

/// The canonical name of `name` (INT 21h AH=60h), or None.
pub fn full_name(cpu: &mut Cpu, name: &[u8]) -> Option<Vec<u8>> {
    let (tb_seg, base) = tb(cpu);
    for (i, &b) in name
        .iter()
        .take(NAME_MAX as usize - 1)
        .chain(&[0])
        .enumerate()
    {
        cpu.bus.write_8((base + NAME1) as usize + i, b);
    }
    let mut ctx = Context::of(cpu);
    set_w(&mut ctx, EAX, 0x6000);
    set_w(&mut ctx, ESI, NAME1 as u16);
    set_w(&mut ctx, EDI, NAME2 as u16);
    let (out, _, _) = call_real(cpu, 0x21, &ctx, tb_seg, tb_seg);
    (out.eflags & CF == 0).then(|| name_returned(cpu, NAME2))
}

/// Read (or, with `write`, write) `len` bytes of the file `handle` to
/// (from) the linear address `at`, in the transfer buffer's pieces. The
/// bytes moved, or DOS's error.
///
/// Up to 64 KB is one DOS call in Windows, which checks the locks of
/// AH=5Ch for all its bytes first: when another's lock has any of them,
/// none move and the call fails with error 21h, where the pieces alone
/// would move those before the lock.
pub fn transfer(cpu: &mut Cpu, handle: u16, at: u32, len: u32, write: bool) -> Result<u32, u16> {
    if len <= 0xFFFF
        && in_task_pdb(cpu, |cpu| {
            crate::interrupts::int21::handle_locked(cpu, handle, len, write)
        })
    {
        return Err(crate::disk::LOCK_VIOLATION as u16);
    }
    let (tb_seg, _) = tb(cpu);
    let mut done = 0u32;
    loop {
        let piece = (len - done).min(CHUNK);
        if write {
            to_tb(cpu, at + done, 0, piece);
        }
        let mut ctx = Context::of(cpu);
        set_w(&mut ctx, EAX, if write { 0x4000 } else { 0x3F00 });
        set_w(&mut ctx, EBX, handle);
        set_w(&mut ctx, ECX, piece as u16);
        set_w(&mut ctx, EDX, 0);
        let (out, _, _) = call_real(cpu, 0x21, &ctx, tb_seg, tb_seg);
        if out.eflags & CF != 0 {
            return if done == 0 {
                Err(w(&out, EAX))
            } else {
                Ok(done)
            };
        }
        let moved = w(&out, EAX) as u32;
        if !write {
            from_tb(cpu, 0, at + done, moved);
        }
        done += moved;
        if moved < piece || done >= len {
            return Ok(done);
        }
    }
}

/// DOS3Call: INT 21h with the registers the caller has.
pub fn dos3call(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    if int21(cpu, &mut ctx) {
        resume(cpu, &ctx);
    }
    None
}

/// Copy `len` bytes from the task's `from` (linear) to the transfer
/// buffer at `to`.
fn to_tb(cpu: &mut Cpu, from: u32, to: u32, len: u32) {
    let data = super::peek(cpu, from, len as usize).unwrap_or_else(|| vec![0; len as usize]);
    let (_, base) = tb(cpu);
    for (i, b) in data.into_iter().enumerate() {
        cpu.bus.write_8((base + to) as usize + i, b);
    }
}

/// Copy `len` bytes of the transfer buffer at `from` to the task's `to`.
fn from_tb(cpu: &mut Cpu, from: u32, to: u32, len: u32) {
    let (_, base) = tb(cpu);
    let data: Vec<u8> = (0..len)
        .map(|i| cpu.bus.read_8((base + from + i) as usize))
        .collect();
    super::poke(cpu, to, &data);
}

/// Copy the string in the transfer buffer at `from` to the task's `to`:
/// its bytes up to and with its NUL, at most `max` of them, so the rest of
/// the task's buffer stays as it was, as DOS leaves it.
fn string_from_tb(cpu: &mut Cpu, from: u32, to: u32, max: u32) {
    let (_, base) = tb(cpu);
    let len = (0..max)
        .find(|&i| cpu.bus.read_8((base + from + i) as usize) == 0)
        .map_or(max, |i| i + 1);
    from_tb(cpu, from, to, len);
}

/// Copy the task's string at `from` (DS:DX's mostly) into the transfer
/// buffer at `to`, to `end` or at most `NAME_MAX` bytes.
fn string_to_tb(cpu: &mut Cpu, from: u32, to: u32, end: u8) {
    string_to_tb_upto(cpu, from, to, end, NAME_MAX);
}

/// `string_to_tb`, at most `max` bytes. A longer string is cut to end
/// there, so DOS doesn't read on into what an earlier call left after it.
fn string_to_tb_upto(cpu: &mut Cpu, from: u32, to: u32, end: u8, max: u32) {
    let mut bytes = Vec::new();
    for i in 0..max {
        let b = super::peek(cpu, from + i, 1).map_or(end, |b| b[0]);
        bytes.push(b);
        if b == end {
            break;
        }
    }
    if let Some(last) = bytes.last_mut() {
        *last = end;
    }
    let (_, base) = tb(cpu);
    for (i, b) in bytes.into_iter().enumerate() {
        cpu.bus.write_8((base + to) as usize + i, b);
    }
}

/// INT 21h. False when the task's context doesn't go on (it ended, or
/// went elsewhere).
fn int21(cpu: &mut Cpu, ctx: &mut Context) -> bool {
    let ax = w(ctx, EAX);
    let [al, ah] = ax.to_le_bytes();
    let ds = sel(ctx, Seg::DS);
    let es = sel(ctx, Seg::ES);
    let dx = w(ctx, EDX);
    let (tb_seg, _) = tb(cpu);
    match ah {
        // Ends: the task's.
        0x00 => {
            super::task::exit(cpu, 0, ctx);
            return false;
        }
        0x4C | 0x31 => {
            super::task::exit(cpu, al as u16, ctx);
            return false;
        }
        // The DTA.
        0x1A => super::task(cpu).dta = (ds as u32) << 16 | dx as u32,
        0x2F => {
            let dta = super::task(cpu).dta;
            ctx.seg[Seg::ES as usize] = (dta >> 16) as u16;
            set_w(ctx, EBX, dta as u16);
        }
        // The vectors.
        0x25 => {
            let handler = (ds as u32) << 16 | dx as u32;
            let task = super::task(cpu);
            task.vectors.retain(|&(v, _)| v != al);
            task.vectors.push((al, handler));
        }
        0x35 => {
            let handler = vector_of(cpu, al).unwrap_or_else(|| {
                super::builtin::stub_address(cpu, 0, "DefaultVector").unwrap_or(0)
            });
            ctx.seg[Seg::ES as usize] = (handler >> 16) as u16;
            set_w(ctx, EBX, handler as u16);
        }
        // The current PDB: the task's, or the one it switched to, which
        // its later DOS calls run in.
        0x51 | 0x62 => {
            let pdb = current_pdb(cpu).unwrap_or(0);
            set_w(ctx, EBX, pdb);
        }
        0x50 => set_current_pdb(cpu, w(ctx, EBX)),
        // Memory: blocks of the global heap.
        0x48 => {
            let paras = w(ctx, EBX) as u32;
            let owner = super::task(cpu).handle;
            let h = global::alloc(cpu, global::GMEM_FIXED, paras.max(1) * 16, owner, false);
            if h == 0 {
                fail(ctx, NO_MEMORY);
                set_w(ctx, EBX, 0x1000);
            } else {
                set_w(ctx, EAX, global::handle_to_sel(h));
                set_cf(ctx, false);
            }
        }
        0x49 => {
            let h = global::handle_of(cpu, es);
            if h != 0 && global::free(cpu, h) {
                set_cf(ctx, false);
            } else {
                fail(ctx, BAD_BLOCK);
            }
        }
        0x4A => {
            let h = global::handle_of(cpu, es);
            let paras = w(ctx, EBX) as u32;
            if h != 0 && global::realloc(cpu, h, paras.max(1) * 16, 0) != 0 {
                set_cf(ctx, false);
            } else {
                fail(ctx, NO_MEMORY);
                set_w(ctx, EBX, 0);
            }
        }
        // EXEC: a Windows program becomes a task; DOS programs don't run.
        0x4B => {
            if !exec(cpu, ctx, al) {
                return false;
            }
        }
        // Long file names, which Windows 95's KERNEL gives 16-bit
        // programs too.
        0x71 => long_name(cpu, ctx, al),
        // A name at DS:DX.
        0x39 | 0x3A | 0x3B | 0x3C | 0x3D | 0x41 | 0x43 | 0x5B => {
            string_to_tb(cpu, at(cpu, ds, dx), NAME1, 0);
            let mut regs = *ctx;
            set_w(&mut regs, EDX, NAME1 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            *ctx = returned(out, &regs, ctx);
        }
        // A temporary file's name made in the directory at DS:DX.
        0x5A => {
            let target = at(cpu, ds, dx);
            string_to_tb(cpu, target, NAME1, 0);
            let mut regs = *ctx;
            set_w(&mut regs, EDX, NAME1 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            if out.eflags & CF == 0 {
                // The name and its NUL, no more: the buffer is the
                // directory's path and 13 bytes.
                string_from_tb(cpu, NAME1, target, NAME_MAX);
            }
            *ctx = returned(out, &regs, ctx);
        }
        // Rename: DS:DX to ES:DI.
        0x56 => {
            string_to_tb(cpu, at(cpu, ds, dx), NAME1, 0);
            let di = w(ctx, EDI);
            string_to_tb(cpu, at(cpu, es, di), NAME2, 0);
            let mut regs = *ctx;
            set_w(&mut regs, EDX, NAME1 as u16);
            set_w(&mut regs, EDI, NAME2 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            *ctx = returned(out, &regs, ctx);
        }
        // Extended open: the name at DS:SI.
        0x6C => {
            let si = w(ctx, ESI);
            string_to_tb(cpu, at(cpu, ds, si), NAME1, 0);
            let mut regs = *ctx;
            set_w(&mut regs, ESI, NAME1 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            *ctx = returned(out, &regs, ctx);
        }
        // The current directory, to DS:SI.
        0x47 => {
            let si = w(ctx, ESI);
            let mut regs = *ctx;
            set_w(&mut regs, ESI, NAME1 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            // The path and its NUL, as DOS writes them: the rest of the
            // task's 64 bytes stays as it was.
            if out.eflags & CF == 0 {
                string_from_tb(cpu, NAME1, at(cpu, ds, si), 64);
            }
            *ctx = returned(out, &regs, ctx);
        }
        // The canonical name of DS:SI, to ES:DI.
        0x60 => {
            let (si, di) = (w(ctx, ESI), w(ctx, EDI));
            string_to_tb(cpu, at(cpu, ds, si), NAME1, 0);
            let mut regs = *ctx;
            set_w(&mut regs, ESI, NAME1 as u16);
            set_w(&mut regs, EDI, NAME2 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            if out.eflags & CF == 0 {
                from_tb(cpu, NAME2, at(cpu, es, di), 128);
            }
            *ctx = returned(out, &regs, ctx);
        }
        // A string to the console, to its '$'.
        0x09 => {
            string_to_tb(cpu, at(cpu, ds, dx), NAME1, b'$');
            let mut regs = *ctx;
            set_w(&mut regs, EDX, NAME1 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            *ctx = returned(out, &regs, ctx);
        }
        // Country information, to DS:DX.
        0x38 if dx != 0xFFFF => {
            let mut regs = *ctx;
            set_w(&mut regs, EDX, OTHER as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            if out.eflags & CF == 0 {
                from_tb(cpu, OTHER, at(cpu, ds, dx), 34);
            }
            *ctx = returned(out, &regs, ctx);
        }
        // Read and write, in pieces.
        0x3F | 0x40 => read_write(cpu, ctx, ah == 0x40),
        // Searches, in the transfer buffer's DTA, copied to the task's.
        0x4E | 0x4F => {
            let dta = super::task(cpu).dta;
            let dta_lin = super::linear(cpu, dta);
            if ah == 0x4E {
                string_to_tb(cpu, at(cpu, ds, dx), NAME1, 0);
            }
            to_tb(cpu, dta_lin, DTA, FIND_SIZE);
            let saved = dos_dta(cpu);
            set_dos_dta(cpu, (tb_seg as u32) << 16 | DTA);
            let mut regs = *ctx;
            set_w(&mut regs, EDX, NAME1 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            set_dos_dta(cpu, saved);
            from_tb(cpu, DTA, dta_lin, FIND_SIZE);
            *ctx = returned(out, &regs, ctx);
        }
        // IOCTL with a buffer at DS:DX.
        0x44 if matches!(al, 0x02..=0x05) => {
            let cx = w(ctx, ECX) as u32;
            let len = cx.min(CHUNK);
            let target = at(cpu, ds, dx);
            to_tb(cpu, target, 0, len);
            let mut regs = *ctx;
            set_w(&mut regs, EDX, 0);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            from_tb(cpu, 0, target, len);
            *ctx = returned(out, &regs, ctx);
        }
        0x44 if matches!(al, 0x0C | 0x0D) => {
            let target = at(cpu, ds, dx);
            to_tb(cpu, target, OTHER, 0x40);
            let mut regs = *ctx;
            set_w(&mut regs, EDX, OTHER as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            from_tb(cpu, OTHER, target, 0x40);
            *ctx = returned(out, &regs, ctx);
        }
        // Parse a file name at DS:SI into the FCB at ES:DI.
        0x29 => {
            let (si, di) = (w(ctx, ESI), w(ctx, EDI));
            string_to_tb(cpu, at(cpu, ds, si), NAME1, 0);
            let fcb = at(cpu, es, di);
            to_tb(cpu, fcb, NAME2, 0x25);
            let mut regs = *ctx;
            set_w(&mut regs, ESI, NAME1 as u16);
            set_w(&mut regs, EDI, NAME2 as u16);
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            from_tb(cpu, NAME2, fcb, 0x25);
            let used = w(&out, ESI).wrapping_sub(NAME1 as u16);
            let mut out = returned(out, &regs, ctx);
            set_w(&mut out, ESI, si.wrapping_add(used));
            set_w(&mut out, EDI, di);
            *ctx = out;
        }
        // Pointers DOS gives into its own data: selectors of them.
        0x1B | 0x1C | 0x1F | 0x32 => {
            let regs = *ctx;
            let (out, rds, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            let mut out = returned(out, &regs, ctx);
            out.seg[Seg::DS as usize] = segment_selector(cpu, rds);
            *ctx = out;
        }
        0x34 | 0x52 => {
            let regs = *ctx;
            let (out, _, res) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            let mut out = returned(out, &regs, ctx);
            out.seg[Seg::ES as usize] = segment_selector(cpu, res);
            *ctx = out;
        }
        // The FCB functions: not for Windows programs.
        0x0F..=0x17 | 0x21..=0x24 | 0x27 | 0x28 => set_al(ctx, 0xFF),
        // Buffered keyboard input: no console.
        0x0A => {}
        // The rest take no pointers.
        _ => {
            let regs = *ctx;
            let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
            *ctx = returned(out, &regs, ctx);
        }
    }
    true
}

/// The registers DOS returned in `out`, called with `passed`, for the
/// task that called with `ctx`: its segments, and its DX, SI and DI
/// where DOS left the transfer buffer's offsets in them.
fn returned(out: Context, passed: &Context, ctx: &Context) -> Context {
    let mut kept = out;
    kept.seg = ctx.seg;
    for reg in [EDX, ESI, EDI] {
        if w(&out, reg) == w(passed, reg) {
            kept.gpr[reg] = ctx.gpr[reg];
        }
    }
    kept
}

/// Where the long-name calls (AH=71h) put their names and results in the
/// transfer buffer: in the room of a read's or write's data, which they
/// don't use, as a long path doesn't fit in `NAME1`.
const LONG1: u32 = 0;
const LONG2: u32 = 0x200;
const LONG_OUT: u32 = 0x400;
/// A long path's bytes with its NUL, a find's WIN32_FIND_DATA, a
/// handle's BY_HANDLE_FILE_INFORMATION and a FILETIME.
const LONG_MAX: u32 = 260;
const FIND_DATA: u32 = 318;
const HANDLE_INFO: u32 = 52;
const FILETIME: u32 = 8;

/// What DOS writes for a long-name call, copied back to the task: the
/// bytes at `LONG_OUT`, a block of `len` or a string of at most `len`.
enum Back {
    Block(u32),
    Text(u32),
}

/// INT 21h AH=71h, the long file name functions, with function AL. Each
/// name of the task goes into the transfer buffer and what DOS writes
/// comes back to the task's buffer, as for the short-name calls above;
/// the registers that hold no pointer pass as they are.
fn long_name(cpu: &mut Cpu, ctx: &mut Context, al: u8) {
    let (tb_seg, _) = tb(cpu);
    let (ds, es) = (sel(ctx, Seg::DS), sel(ctx, Seg::ES));
    let (dx, si, di) = (w(ctx, EDX), w(ctx, ESI), w(ctx, EDI));
    let mut regs = *ctx;
    // The task's name at `from` to the transfer buffer's `to`, which the
    // register `reg` then points to.
    fn name(cpu: &mut Cpu, regs: &mut Context, reg: usize, from: u32, to: u32) {
        string_to_tb_upto(cpu, from, to, 0, LONG_MAX);
        set_w(regs, reg, to as u16);
    }
    let back = match al {
        // A name at DS:DX: make, remove and change to a directory,
        // delete, attributes.
        0x39 | 0x3A | 0x3B | 0x41 | 0x43 => {
            name(cpu, &mut regs, EDX, at(cpu, ds, dx), LONG1);
            None
        }
        // Find first: the pattern at DS:DX; find next: the handle BX.
        // The find data goes to ES:DI.
        0x4E | 0x4F => {
            if al == 0x4E {
                name(cpu, &mut regs, EDX, at(cpu, ds, dx), LONG1);
            }
            set_w(&mut regs, EDI, LONG_OUT as u16);
            Some((at(cpu, es, di), Back::Block(FIND_DATA)))
        }
        // Rename: DS:DX to ES:DI.
        0x56 => {
            name(cpu, &mut regs, EDX, at(cpu, ds, dx), LONG1);
            name(cpu, &mut regs, EDI, at(cpu, es, di), LONG2);
            None
        }
        // The current directory, to DS:SI.
        0x47 => {
            set_w(&mut regs, ESI, LONG_OUT as u16);
            Some((at(cpu, ds, si), Back::Text(LONG_MAX)))
        }
        // The full, short or long name of DS:SI, to ES:DI.
        0x60 => {
            name(cpu, &mut regs, ESI, at(cpu, ds, si), LONG1);
            set_w(&mut regs, EDI, LONG_OUT as u16);
            Some((at(cpu, es, di), Back::Text(LONG_MAX)))
        }
        // Extended open or create: the name at DS:SI.
        0x6C | 0xA9 => {
            name(cpu, &mut regs, ESI, at(cpu, ds, si), LONG1);
            None
        }
        // Volume information: the root at DS:DX, the file system's name
        // to ES:DI's CX bytes.
        0xA0 => {
            name(cpu, &mut regs, EDX, at(cpu, ds, dx), LONG1);
            set_w(&mut regs, EDI, LONG_OUT as u16);
            let size = (w(ctx, ECX) as u32).min(LONG_MAX);
            Some((at(cpu, es, di), Back::Text(size)))
        }
        // Information on the handle BX, to DS:DX.
        0xA6 => {
            set_w(&mut regs, EDX, LONG_OUT as u16);
            Some((at(cpu, ds, dx), Back::Block(HANDLE_INFO)))
        }
        // Time conversion: BL=0 reads a FILETIME at DS:SI, BL=1 writes
        // one to ES:DI.
        0xA7 => match w(ctx, EBX) as u8 {
            0 => {
                to_tb(cpu, at(cpu, ds, si), LONG1, FILETIME);
                set_w(&mut regs, ESI, LONG1 as u16);
                None
            }
            1 => {
                set_w(&mut regs, EDI, LONG_OUT as u16);
                Some((at(cpu, es, di), Back::Block(FILETIME)))
            }
            _ => None,
        },
        // Find close and the rest: no pointers.
        _ => None,
    };
    let (out, _, _) = call_real(cpu, 0x21, &regs, tb_seg, tb_seg);
    if out.eflags & CF == 0 {
        match back {
            Some((to, Back::Block(len))) => from_tb(cpu, LONG_OUT, to, len),
            Some((to, Back::Text(max))) => string_from_tb(cpu, LONG_OUT, to, max),
            None => {}
        }
    }
    let mut kept = returned(out, &regs, ctx);
    // 7143h BL=02h gives the size's high word in DX, which is LONG1, the
    // offset passed, for a file under 64 KB: `returned` would take it for
    // that offset and give the task its own DX back.
    if al == 0x43 && w(ctx, EBX) as u8 == 2 && out.eflags & CF == 0 {
        set_w(&mut kept, EDX, w(&out, EDX));
    }
    *ctx = kept;
}

/// DOS's DTA, as segment:offset.
fn dos_dta(cpu: &Cpu) -> u32 {
    (cpu.bus.dta_segment as u32) << 16 | cpu.bus.dta_offset as u32
}

fn set_dos_dta(cpu: &mut Cpu, dta: u32) {
    cpu.bus.dta_segment = (dta >> 16) as u16;
    cpu.bus.dta_offset = dta as u16;
}

/// AH=3Fh and 40h: CX bytes of the handle BX, to or from DS:DX.
fn read_write(cpu: &mut Cpu, ctx: &mut Context, write: bool) {
    let target = at(cpu, sel(ctx, Seg::DS), w(ctx, EDX));
    match transfer(cpu, w(ctx, EBX), target, w(ctx, ECX) as u32, write) {
        Ok(done) => {
            set_w(ctx, EAX, done as u16);
            set_cf(ctx, false);
        }
        Err(code) => fail(ctx, code),
    }
}

/// AH=4Bh: EXEC. AL=0 starts the program at DS:DX as a task if it is a
/// Windows program, with the parameter block at ES:BX: the environment's
/// selector, the command tail, and for Windows programs the show
/// command's two words. A new task runs first, as KERNEL's EXEC goes on
/// to LoadModule (`task::after_exec`): false when the caller's context
/// goes on later, after the new task's first turn.
fn exec(cpu: &mut Cpu, ctx: &mut Context, al: u8) -> bool {
    if al != 0 {
        fail(ctx, INVALID_FUNCTION);
        return true;
    }
    let ds = sel(ctx, Seg::DS);
    let path = super::string(cpu, at(cpu, ds, w(ctx, EDX)));
    let block = at(cpu, sel(ctx, Seg::ES), w(ctx, EBX));
    let tail = super::linear(cpu, super::read_32(cpu, block + 2));
    let len = super::peek(cpu, tail, 1).map_or(0, |b| b[0]) as usize;
    let arguments = crate::dosstr::from_bytes(&super::peek(cpu, tail + 1, len).unwrap_or_default());
    let show_at = super::linear(cpu, super::read_32(cpu, block + 6));
    let show = if show_at != 0 && super::read_16(cpu, show_at) == 2 {
        super::read_16(cpu, show_at + 2)
    } else {
        1
    };
    let selector = super::read_16(cpu, block);
    let own = super::task::given_environment(cpu, selector);
    let started = super::task::exec(
        cpu,
        &path,
        arguments.trim_start(),
        show,
        *ctx,
        super::task::EXEC_BY_DOS,
        own,
    );
    exec_done(cpu, ctx, started)
}

/// EXEC's answer in `ctx` for what `task::exec` started: false when the
/// caller's context goes on later, after the new task's first turn, or
/// after the program's loader (`task::then_exec_booted`).
pub(super) fn exec_done(
    cpu: &mut Cpu,
    ctx: &mut Context,
    started: Result<super::task::Started, u16>,
) -> bool {
    match started {
        // It goes on once the Win32 or DOS program waits for input, as with
        // WinExec (`kernel::exec_result`).
        Ok(super::task::Started {
            instance,
            process: Some((process, thread)),
            ..
        }) => {
            let started = vec![process, thread, instance as u32, 1];
            super::kernel::wait_for_idle(cpu, *ctx, started);
            false
        }
        Ok(started) => {
            super::task::close_process(cpu, &started);
            set_w(ctx, EAX, started.instance);
            set_cf(ctx, false);
            !super::task::after_exec(cpu, *ctx, &started)
        }
        Err(super::task::EXEC_BOOTING) => false,
        Err(code) => {
            fail(ctx, if code == 0 { BAD_FORMAT } else { code });
            true
        }
    }
}

/// INT 2Fh: what a Windows program asks of the multiplex interrupt.
/// False when the task's context doesn't go on now (it gave up its
/// turn).
fn int2f(cpu: &mut Cpu, ctx: &mut Context) -> bool {
    match w(ctx, EAX) {
        // Windows' enhanced mode: 4.0, as Windows 95's, or for a task with
        // Windows 3.1's version (`Shim::Win31Version`) 3.10, as Windows
        // 3.1's enhanced mode gives it: the major version in AL, the minor
        // one in AH.
        0x1600 => {
            let version = if super::kernel::has_win31_version(cpu) {
                0x0A03
            } else {
                0x0004
            };
            set_w(ctx, EAX, version);
        }
        // In protected mode, under DPMI.
        0x1686 => set_w(ctx, EAX, 0),
        // Release the time slice: another task goes.
        0x1680 => {
            set_al(ctx, 0);
            super::task::yield_now(cpu, *ctx);
            return false;
        }
        // The vendor extensions' entry point, ES:DI, AL 0, for the
        // vendor named at DS:SI. Windows 3.1's enhanced mode has
        // "MS-DOS", whose function 0100h gives the LDT's alias: here a
        // task finds it once the Win16 process has Windows 3.1's VMM
        // (`task::win31_vmm`). Else none: AL stays 8Ah.
        0x168A => {
            let name = at(cpu, sel(ctx, Seg::DS), w(ctx, ESI));
            let ms_dos = super::peek(cpu, name, 7).is_some_and(|b| b == b"MS-DOS\0");
            let entry = super::builtin::stub_address(cpu, 0, "MsDosExtensions");
            if let (true, true, Some(entry)) = (*cpu.bus.win32.win16.win31_vmm, ms_dos, entry) {
                set_al(ctx, 0);
                ctx.seg[Seg::ES as usize] = (entry >> 16) as u16;
                set_w(ctx, EDI, entry as u16);
            }
        }
        // The Windows system VM: every Win16 task runs in it.
        0x1683 => set_w(ctx, EBX, super::vdd::SYSTEM_VM),
        // A VxD's protected-mode API in ES:DI. Other VxDs still
        // return 0:0 as though not loaded.
        0x1684 => {
            let entry = super::vdd::entry(cpu, w(ctx, EBX));
            set_w(ctx, EDI, entry as u16);
            ctx.seg[Seg::ES as usize] = (entry >> 16) as u16;
        }
        // The display driver's background and foreground switches. A
        // program that sets a VGA mode itself calls 4001h before and
        // 4002h after, as The Magic School Bus Explores the Human Body's
        // setup does around its animation test. On Windows 98 SE the
        // screen's size stays the desktop's in between, with no
        // WM_DISPLAYCHANGE; the mode is the desktop's again after 4002h,
        // 4006h and InvalidateRect; and 4001h, 4002h and 4006h leave AX
        // as it was (fixtures/probe-win16-display-switch).
        0x4001 | 0x4006 => {}
        0x4002 => crate::win32::user32::paint::restore_desktop(cpu),
        // XMS: none for protected-mode programs.
        0x4300 => set_al(ctx, 0),
        _ => {
            let (tb_seg, _) = tb(cpu);
            let regs = *ctx;
            let (out, _, _) = call_real(cpu, 0x2F, &regs, tb_seg, tb_seg);
            *ctx = returned(out, &regs, ctx);
        }
    }
    true
}

/// The BIOS's functions: the time, the keyboard, the equipment and
/// memory sizes, the video BIOS. Windows translates the video BIOS's
/// functions with a buffer in ES, as a DPMI host does
/// (`dpmi::video_buffer`): what the BIOS reads is copied to the transfer
/// buffer, the call points there, and what it wrote is copied back to the
/// task's buffer. The Magic School Bus Explores the Human Body sets the
/// DAC of its full-screen animations with AX=1012h from a buffer it
/// addresses by selector. AX=1130h gives the font's offset in BP and
/// leaves ES as the task had it, as on Windows 98 SE
/// (fixtures/probe-win16-int10-buffers).
fn bios(cpu: &mut Cpu, vector: u8, ctx: &mut Context) {
    let (tb_seg, tb_base) = tb(cpu);
    let mut regs = *ctx;
    let [al, ah] = w(ctx, EAX).to_le_bytes();
    let buffer = (vector == 0x10)
        .then(|| crate::dpmi::video_buffer(ctx, ah, al))
        .flatten();
    let mut task_buffer = 0;
    if let Some(b) = &buffer {
        let (es, off) = (sel(ctx, Seg::ES), w(ctx, b.reg));
        // A null ES, or a selector that isn't there, has no buffer: the
        // call is left undone, instead of copying linear address 0, the
        // real-mode vectors, as `at` gives for it.
        let Some(from) = task_address(cpu, es, off) else {
            cpu.bus.log_string(&format!(
                "[W16] INT 10h AX={:04X}h: no buffer at {es:04X}:{off:04X}",
                w(ctx, EAX)
            ));
            return;
        };
        task_buffer = from;
        let bytes = super::peek_upto(cpu, task_buffer, b.reads as usize);
        for (i, &byte) in bytes.iter().enumerate() {
            cpu.bus.write_8(tb_base as usize + i, byte);
        }
        set_w(&mut regs, b.reg, 0);
    }
    let (out, _, _) = call_real(cpu, vector, &regs, tb_seg, tb_seg);
    let mut result = returned(out, &regs, ctx);
    if let Some(b) = &buffer {
        result.gpr[b.reg] = ctx.gpr[b.reg];
        let bytes: Vec<u8> = (0..b.writes)
            .map(|i| cpu.bus.read_8((tb_base + i) as usize))
            .collect();
        super::poke(cpu, task_buffer, &bytes);
    }
    *ctx = result;
}

/// The linear address of `sel`:`off` of the task, for a selector of its
/// LDT or the GDT's 0040h (`system::gdt_segment`): None for a null
/// selector or one that isn't there.
fn task_address(cpu: &Cpu, sel: u16, off: u16) -> Option<u32> {
    let base = match super::selector_base(cpu, sel) {
        Some((base, _, _)) => base,
        None => {
            let system = super::win16_ref(cpu)?.system;
            crate::win32::system::gdt_segment(cpu, system, sel)?.base()
        }
    };
    Some(base.wrapping_add(off as u32))
}

/// The linear address of the `len` bytes at `sel`:`off` of the task,
/// when they all lie inside the segment's limit and in memory: None
/// otherwise, so that a call never reads or writes the memory past the
/// end of the task's segment, another block of the heap.
fn task_range(cpu: &Cpu, sel: u16, off: u16, len: u32) -> Option<u32> {
    let (base, limit, attr) = match super::selector_base(cpu, sel) {
        Some(found) => found,
        None => {
            let system = super::win16_ref(cpu)?.system;
            let desc = crate::win32::system::gdt_segment(cpu, system, sel)?;
            (desc.base(), desc.limit(), desc.attr())
        }
    };
    let (first, last) = (off as u32, off as u32 + len.max(1) - 1);
    let inside = if attr & 0x1C == 0x14 {
        // An expand-down data segment: the offsets above the limit, up
        // to FFFFh, or FFFFFFFFh with the B bit.
        let top = if attr & 0x4000 != 0 { u32::MAX } else { 0xFFFF };
        first > limit && last <= top
    } else {
        last <= limit
    };
    let at = base.wrapping_add(first);
    (inside && super::peek(cpu, at, len as usize).is_some()).then_some(at)
}

/// INT 25h, or INT 26h with `write`: DOS's absolute disk read (write)
/// of the drive in AL, with CX sectors from sector DX to DS:BX, or with
/// CX = FFFFh and DS:BX a packet of the first sector (dword), the count
/// and the buffer's far pointer. Windows translates the call: the task's
/// buffer and packet are addressed by selector, and DOS gets them in the
/// transfer buffer, in pieces of `CHUNK`. As from DOS, the call returns
/// with a RETF and the flags the INT pushed still on the stack for the
/// task to pop. On Windows 98 SE a read that succeeds clears CF and
/// leaves AX as the task passed it; a drive that isn't there fails with
/// CF set and AX=0207h. A FAT32 drive, which takes INT 21h AX=7305h
/// instead, fails with AX=0001h, and CF set in the flags left on the
/// stack too (fixtures/probe-win16-int25).
fn absolute_disk(cpu: &mut Cpu, ctx: &mut Context, write: bool) {
    let drive = w(ctx, EAX) as u8;
    let fat32 = cpu
        .bus
        .disk
        .fat_volume(drive)
        .is_some_and(|v| v.fat_type() == crate::fat::FatType::Fat32);
    let flags = ctx.eflags as u16 | if fat32 { CF as u16 } else { 0 };
    let result = if fat32 { Err(0x0001) } else { disk_sectors(cpu, ctx, write) };
    match result {
        Ok(()) => set_cf(ctx, false),
        Err(ax) => fail(ctx, ax),
    }
    let ss = sel(ctx, Seg::SS);
    let base = super::selector_base(cpu, ss).map_or(0, |(b, _, _)| b);
    let sp = w(ctx, ESP).wrapping_sub(2);
    super::write_16(cpu, base.wrapping_add(sp as u32), flags);
    set_w(ctx, ESP, sp);
}

/// The sectors of INT 25h or 26h (`write`) in `ctx`, moved between the
/// task's buffer and DOS in the transfer buffer's pieces, or DOS's error
/// for AX. A drive that isn't there, or a packet or a buffer of the
/// sectors that isn't all inside the task's segment, fails the call with
/// `BAD_REQUEST` before any sector moves.
fn disk_sectors(cpu: &mut Cpu, ctx: &Context, write: bool) -> Result<(), u16> {
    use crate::interrupts::int25::BAD_REQUEST;
    const SECTOR: u32 = crate::diskimage::SECTOR_SIZE as u32;
    let vector = if write { 0x26 } else { 0x25 };
    let (tb_seg, tb_base) = tb(cpu);
    let drive = w(ctx, EAX) as u8;
    if cpu.bus.disk.drive_kind(drive).is_none() {
        return Err(BAD_REQUEST);
    }
    let packet = w(ctx, ECX) == 0xFFFF;
    let (ds, bx) = (sel(ctx, Seg::DS), w(ctx, EBX));
    let (start, count, seg, off) = if packet {
        let Some(p) = task_range(cpu, ds, bx, 10)
            .and_then(|at| super::peek(cpu, at, 10))
        else {
            cpu.bus.log_string(&format!(
                "[W16] INT {vector:02X}h: no packet at {ds:04X}:{bx:04X}"
            ));
            return Err(BAD_REQUEST);
        };
        let word = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
        let start = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        (start, word(4), word(8), word(6))
    } else {
        (w(ctx, EDX) as u32, w(ctx, ECX), ds, bx)
    };
    let Some(buffer) = task_range(cpu, seg, off, count as u32 * SECTOR) else {
        cpu.bus.log_string(&format!(
            "[W16] INT {vector:02X}h: no buffer of {count} sectors at {seg:04X}:{off:04X}"
        ));
        return Err(BAD_REQUEST);
    };
    let per_piece = (CHUNK / SECTOR) as u16;
    let mut done = 0u16;
    loop {
        let piece = (count - done).min(per_piece);
        let bytes = piece as u32 * SECTOR;
        let at = buffer.wrapping_add(done as u32 * SECTOR);
        // The task's bytes go to DOS for a read too, so that those it
        // doesn't write come back as they were.
        to_tb(cpu, at, 0, bytes);
        let mut regs = *ctx;
        let first = start.wrapping_add(done as u32);
        if packet {
            let at = tb_base + OTHER;
            let words = [first as u16, (first >> 16) as u16, piece, 0, tb_seg];
            for (i, word) in words.into_iter().enumerate() {
                cpu.bus.write_16(at as usize + 2 * i, word);
            }
            set_w(&mut regs, EBX, OTHER as u16);
        } else {
            set_w(&mut regs, ECX, piece);
            set_w(&mut regs, EDX, first as u16);
            set_w(&mut regs, EBX, 0);
        }
        let (out, _, _) = call_real(cpu, vector, &regs, tb_seg, tb_seg);
        if out.eflags & CF != 0 {
            return Err(w(&out, EAX));
        }
        if !write {
            from_tb(cpu, 0, at, bytes);
        }
        done += piece;
        if done >= count {
            return Ok(());
        }
    }
}

/// INT 34h-3Dh: the floating-point emulator's calls Microsoft's
/// compilers emit, which the code is patched to the instructions they
/// stand for in, as Windows does when there is a coprocessor; then the
/// instruction runs.
fn fpu_fixup(cpu: &mut Cpu, vector: u8, ctx: &mut Context) {
    let cs = sel(ctx, Seg::CS);
    let Some((base, _, _)) = super::selector_base(cpu, cs) else {
        return;
    };
    let ip = ctx.eip as u16;
    let start = base.wrapping_add(ip.wrapping_sub(2) as u32);
    let code: Vec<u8> = match vector {
        // FWAIT, then the escape D8h-DFh.
        0x34..=0x3B => vec![0x9B, 0xD8 + (vector - 0x34)],
        // A standalone FWAIT.
        0x3D => vec![0x90, 0x9B],
        // An instruction with a segment override: CD 3C xy mm, xy's top
        // two bits the segment, its low three the escape's.
        _ => {
            let xy = super::peek(cpu, start + 2, 1).map_or(0, |b| b[0]);
            let prefix = [0x3E, 0x36, 0x2E, 0x26][(xy >> 6) as usize];
            vec![0x9B, prefix, 0xD8 | (xy & 7)]
        }
    };
    // Code segments are read-only to the task: write through the
    // linear address.
    super::poke(cpu, start, &code);
    ctx.eip = ip.wrapping_sub(2) as u32;
}
