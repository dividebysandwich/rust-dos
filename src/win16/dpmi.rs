//! DPMI (INT 31h) for the tasks, as Windows' DPMI server gives it to
//! Windows programs: selectors of the Win16 process's LDT, DOS memory,
//! memory blocks, the vectors, calls of real-mode code (interrupts and
//! procedures, and callbacks from real mode, through win32/realmode.rs),
//! and the functions Windows has no need of (locking pages, the virtual
//! interrupt flag) succeeding.

use super::ldt;
use super::thunk::{EAX, EBX, ECX, EDI, EDX, ESI, ESP};
use crate::cpu::{ATTR_DB, Cpu, Seg};
use crate::dpmi::Context;
use crate::dpmi::realcall::{self, Kind};
use crate::win32::memory::{PAGE, PRIVATE, SHARED, USER, WRITABLE};
use crate::win32::realmode::Frame;
use crate::win32::{CALLBACK_SLOTS, CALLBACKS, ROM_SEG};

/// The bytes of each callback's trap in the ROM, one after another.
const CALLBACK_LEN: u16 = crate::win32::TRAP_LEN as u16;

const CF: u32 = 0x0001;

/// DPMI's errors.
const UNSUPPORTED: u16 = 0x8001;
const NO_DESCRIPTORS: u16 = 0x8011;
const NO_CALLBACKS: u16 = 0x8015;
const BAD_SELECTOR: u16 = 0x8022;
const BAD_VALUE: u16 = 0x8021;
const BAD_CALLBACK: u16 = 0x8024;
/// DOS's errors, which the DOS memory functions give: not enough memory,
/// a block that isn't one.
const DOS_NO_MEMORY: u16 = 8;
const DOS_BAD_BLOCK: u16 = 9;

fn w(ctx: &Context, reg: usize) -> u16 {
    ctx.gpr[reg] as u16
}

fn set_w(ctx: &mut Context, reg: usize, value: u16) {
    ctx.gpr[reg] = ctx.gpr[reg] & 0xFFFF_0000 | value as u32;
}

fn pair(ctx: &Context, high: usize, low: usize) -> u32 {
    (w(ctx, high) as u32) << 16 | w(ctx, low) as u32
}

fn set_pair(ctx: &mut Context, high: usize, low: usize, value: u32) {
    set_w(ctx, high, (value >> 16) as u16);
    set_w(ctx, low, value as u16);
}

fn system(cpu: &mut Cpu) -> u32 {
    super::win16(cpu).system
}

/// Whether `sel` is a selector the task may change: one given out.
fn owned(cpu: &Cpu, sel: u16) -> bool {
    cpu.bus.win32.win16.ldt.is_allocated(sel)
}

/// Change the descriptor of `sel` with `change`.
fn with_desc(cpu: &mut Cpu, sel: u16, change: impl FnOnce(u64) -> u64) -> bool {
    if !owned(cpu, sel) {
        return false;
    }
    let system = system(cpu);
    let desc = ldt::read(cpu, system, sel);
    ldt::write(cpu, system, sel, change(desc));
    true
}

/// AllocSelectorArray's and function 0000h's selectors: `count` of them,
/// data segments of 0 bytes at 0.
pub fn alloc_selectors(cpu: &mut Cpu, count: u16) -> u16 {
    let Some(first) = cpu.bus.win32.win16.ldt.alloc(count) else {
        return 0;
    };
    let system = system(cpu);
    let empty = ldt::segment(0, 0, ldt::ACCESS_DATA);
    for i in 0..count.max(1) {
        ldt::write(cpu, system, first + 8 * i, empty);
    }
    first
}

/// AllocSelector: a run of selectors like `copy`, one for each 64 KB of its
/// segment, with bases that rise and limits that fall by 64 KB. Of 0 it is
/// one whose descriptor is empty. (fixtures/probe-win16-allocselector.)
pub fn alloc_run(cpu: &mut Cpu, copy: u16) -> u16 {
    let system = system(cpu);
    let template = match copy {
        0 => 0,
        _ => ldt::read(cpu, system, copy),
    };
    let base = ldt::base_of(template);
    // As GetSelectorLimit gives it: 0 for AllocSelector(0)'s.
    let limit = limit(cpu, copy);
    // At most 10000h, which is more than the table holds.
    let Ok(count) = u16::try_from((limit >> 16) + 1) else {
        return 0;
    };
    let first = alloc_selectors(cpu, count);
    if first == 0 {
        return 0;
    }
    ldt::write(cpu, system, first, template);
    let access = (template >> 40) as u8;
    let flags = ((template >> 52) & 0xF) as u8;
    for i in 1..count {
        let along = u32::from(i) << 16;
        let desc =
            crate::dpmi::descriptor(base.wrapping_add(along), limit - along, access, flags & 0x4);
        ldt::write(cpu, system, first + 8 * i, desc);
    }
    first
}

/// FreeSelector: `sel` and the ones after it, one for each 64 KB of its
/// segment as its limit says now (fixtures/probe-win16-allocselector).
/// The limit is the one GetSelectorLimit gives, so AllocSelector(0)'s goes
/// alone. Two things are rust-dos's own choice. The selectors of real-mode
/// segments stay: the system made them, and `dos::segment_selector` gives
/// them out again. And one marked as not present goes with its run, where
/// the probe's program didn't come back from the call on Windows 98 SE.
pub fn free_run(cpu: &mut Cpu, sel: u16) -> bool {
    let count = (limit(cpu, sel) >> 16) + 1;
    if !free_selector(cpu, sel) {
        return false;
    }
    // AllocSelector gives no run that passes the table's end, so this is
    // one selector whose limit the program raised, to 4 GB for a flat
    // segment. It goes alone: on Windows 98 SE a program didn't come back
    // from freeing one like it (the probe's README).
    if u32::from(ldt::index(sel)) + count > crate::win32::system::LDT_ENTRIES {
        return true;
    }
    for i in 1..count as u16 {
        free_unless_real(cpu, sel + 8 * i);
    }
    true
}

/// `free_selector`, but for the system's selectors of real-mode segments.
pub fn free_unless_real(cpu: &mut Cpu, sel: u16) {
    let real = &cpu.bus.win32.win16.real_selectors;
    if !real.iter().any(|&(_, s)| s | 3 == sel | 3) {
        free_selector(cpu, sel);
    }
}

/// Function 0001h.
pub fn free_selector(cpu: &mut Cpu, sel: u16) -> bool {
    if !owned(cpu, sel) {
        return false;
    }
    super::flat::unbase(cpu, sel);
    let system = system(cpu);
    ldt::write(cpu, system, sel, 0);
    cpu.bus.win32.win16.ldt.free(sel, 1);
    true
}

/// The base of `sel`, or 0: the one that was set, for a selector based
/// at a Win32 process's memory (`flat::based_window`).
pub fn base(cpu: &Cpu, sel: u16) -> u32 {
    if let Some(base) = super::flat::set_base_of(cpu, sel) {
        return base;
    }
    if let Some((base, _, _)) = super::selector_base(cpu, sel) {
        return base;
    }
    // AllocSelector(0)'s descriptor isn't there for LAR, but has the base
    // that SetSelectorBase gave it (fixtures/probe-win16-allocselector).
    match super::win16_ref(cpu) {
        Some(p) if owned(cpu, sel) => ldt::base_of(ldt::read(cpu, p.system, sel)),
        _ => 0,
    }
}

/// Set the base of `sel` to `base`, or to the window of a Win32
/// process's memory that `flat::based_window` gives for it.
pub fn set_base(cpu: &mut Cpu, sel: u16, base: u32) -> bool {
    if !owned(cpu, sel) {
        return false;
    }
    super::flat::unbase(cpu, sel);
    let system = system(cpu);
    let limit = ldt::limit_of(ldt::read(cpu, system, sel));
    let at = super::flat::based_window(cpu, sel, base, limit);
    with_desc(cpu, sel, |d| {
        let limit = ldt::limit_of(d);
        let access = (d >> 40) as u8;
        let flags = ((d >> 52) & 0xF) as u8;
        crate::dpmi::descriptor(at, limit, access, flags & 0x4)
    })
}

/// The limit of `sel`, or 0. GDT selector 0040h has its limit, 2FFh,
/// as on Windows 98 SE, whose GetSelectorLimit gives what LSL does
/// there (fixtures/probe-win16-selector-0040); its GetSelectorBase
/// gives 0 for it, as `base` does.
pub fn limit(cpu: &Cpu, sel: u16) -> u32 {
    let system = super::win16_ref(cpu).map_or(0, |p| p.system);
    if let Some(desc) = crate::win32::system::gdt_segment(cpu, system, sel) {
        return desc.limit();
    }
    if let Some((_, limit, _)) = super::selector_base(cpu, sel) {
        return limit;
    }
    // LSL gives a code or data segment's of level 3 whether it is present
    // or not ("the first with limit 1FFFF and not present" in
    // fixtures/probe-win16-allocselector).
    const SEGMENT_OF_LEVEL_3: u64 = 0x70 << 40;
    match super::win16_ref(cpu) {
        Some(p) if sel & 4 != 0 => {
            let desc = ldt::read(cpu, p.system, sel);
            let there = desc & SEGMENT_OF_LEVEL_3 == SEGMENT_OF_LEVEL_3;
            if there { ldt::limit_of(desc) } else { 0 }
        }
        _ => 0,
    }
}

/// Set the limit of `sel`. A selector based at a Win32 process's memory
/// gets a window of the new size, of the same process's memory.
pub fn set_limit(cpu: &mut Cpu, sel: u16, limit: u32) -> bool {
    if !owned(cpu, sel) {
        return false;
    }
    let window = super::flat::unbase(cpu, sel)
        .map(|(b, pid)| super::flat::window_in(cpu, pid, sel, b, limit));
    with_desc(cpu, sel, |d| {
        let access = (d >> 40) as u8;
        let flags = ((d >> 52) & 0xF) as u8;
        let base = window.unwrap_or(ldt::base_of(d));
        crate::dpmi::descriptor(base, limit, access, flags & 0x4)
    })
}

/// Set the access byte (and the D bit from `extended`) of `sel`: a
/// code or data segment's of privilege 3, as DPMI 0.9 allows.
fn set_rights(cpu: &mut Cpu, sel: u16, access: u8, extended: u8) -> bool {
    if access & 0x70 != 0x70 {
        return false;
    }
    with_desc(cpu, sel, |d| {
        crate::dpmi::descriptor(
            ldt::base_of(d),
            ldt::limit_of(d),
            access | 0x60,
            extended & 0x4,
        )
    })
}

/// A selector for the segment `sel` is, of the other kind: data for
/// code, code for data (AllocCStoDSAlias, AllocDStoCSAlias, function
/// 000Ah), of the same size, as the D/B bit says.
pub fn alias(cpu: &mut Cpu, sel: u16, code: bool) -> u16 {
    let Some((base, limit, attr)) = super::selector_base(cpu, sel) else {
        return 0;
    };
    let Some(new) = cpu.bus.win32.win16.ldt.alloc(1) else {
        return 0;
    };
    let access = if code {
        ldt::ACCESS_CODE
    } else {
        ldt::ACCESS_DATA
    };
    let system = system(cpu);
    let big = attr & ATTR_DB != 0;
    ldt::write(cpu, system, new, ldt::segment_sized(base, limit, access, big));
    new
}

/// PrestoChangoSelector: make `dest` an alias of the other kind of
/// `source`, of the same size.
pub fn presto_chango(cpu: &mut Cpu, source: u16, dest: u16) -> u16 {
    let Some((base, limit, attr)) = super::selector_base(cpu, source) else {
        return 0;
    };
    let code = attr & 0x08 != 0;
    let access = if code {
        ldt::ACCESS_DATA
    } else {
        ldt::ACCESS_CODE
    };
    let big = attr & ATTR_DB != 0;
    if !with_desc(cpu, dest, |_| ldt::segment_sized(base, limit, access, big)) {
        return 0;
    }
    dest
}

/// INT 31h. False when the task doesn't go on yet: it called real-mode
/// code, and goes on when that returns (`call_returned`).
pub fn int31(cpu: &mut Cpu, ctx: &mut Context) -> bool {
    let result = match Kind::of(w(ctx, EAX)) {
        Some(kind) => match call_real_mode(cpu, ctx, kind) {
            Ok(true) => return false,
            Ok(false) => Ok(()),
            Err(code) => Err(code),
        },
        None => function(cpu, ctx),
    };
    match result {
        Ok(()) => ctx.eflags &= !CF,
        Err(code) => {
            set_w(ctx, EAX, code);
            ctx.eflags |= CF;
        }
    }
    true
}

fn function(cpu: &mut Cpu, ctx: &mut Context) -> Result<(), u16> {
    let ax = w(ctx, EAX);
    let bx = w(ctx, EBX);
    match ax {
        0x0000 => {
            let sel = alloc_selectors(cpu, w(ctx, ECX).max(1));
            if sel == 0 {
                return Err(NO_DESCRIPTORS);
            }
            set_w(ctx, EAX, sel);
        }
        0x0001 => {
            // The segment registers that hold it are zeroed by
            // `free_selector` (`ldt::write`) right away. A context saved
            // before the call gets the same zeroing when it is loaded
            // again (`win32::system::load_context`).
            if !free_selector(cpu, bx) {
                return Err(BAD_SELECTOR);
            }
        }
        0x0002 => {
            let sel = super::dos::segment_selector(cpu, bx);
            if sel == 0 {
                return Err(NO_DESCRIPTORS);
            }
            set_w(ctx, EAX, sel);
        }
        0x0003 => set_w(ctx, EAX, ldt::AHINCR),
        0x0006 => {
            // One given out has a base even while it isn't present, as
            // AllocSelector(0)'s once SetSelectorBase set it.
            if super::selector_base(cpu, bx).is_none() && !owned(cpu, bx) {
                return Err(BAD_SELECTOR);
            }
            let b = base(cpu, bx);
            set_pair(ctx, ECX, EDX, b);
        }
        0x0007 => {
            if !set_base(cpu, bx, pair(ctx, ECX, EDX)) {
                return Err(BAD_SELECTOR);
            }
        }
        0x0008 => {
            if !set_limit(cpu, bx, pair(ctx, ECX, EDX)) {
                return Err(BAD_SELECTOR);
            }
        }
        0x0009 => {
            let cx = w(ctx, ECX);
            if !set_rights(cpu, bx, cx as u8, (cx >> 8) as u8 >> 4) {
                return Err(BAD_VALUE);
            }
        }
        0x000A => {
            let sel = alias(cpu, bx, false);
            if sel == 0 {
                return Err(BAD_SELECTOR);
            }
            set_w(ctx, EAX, sel);
        }
        0x000B => {
            if bx & 4 == 0 {
                return Err(BAD_SELECTOR);
            }
            let system = system(cpu);
            let desc = ldt::read(cpu, system, bx);
            let at = super::lin(cpu, ctx.seg[Seg::ES as usize], w(ctx, EDI));
            super::poke(cpu, at, &desc.to_le_bytes());
        }
        0x000C => {
            let at = super::lin(cpu, ctx.seg[Seg::ES as usize], w(ctx, EDI));
            let bytes = super::peek(cpu, at, 8).ok_or(BAD_VALUE)?;
            let mut desc = u64::from_le_bytes(bytes.try_into().unwrap_or([0; 8]));
            // Level 3 only.
            desc |= 3 << 45;
            if !with_desc(cpu, bx, |_| desc) {
                return Err(BAD_SELECTOR);
            }
        }
        // DOS memory: a block of conventional memory and a selector.
        // A failure gives DOS's error and, for want of memory, the largest
        // block there is in BX, as DPMI 0.9 has them.
        0x0100 => match dos_alloc(cpu, bx as u32 * 16) {
            Ok((seg, sel)) => {
                set_w(ctx, EAX, seg);
                set_w(ctx, EDX, sel);
            }
            Err(largest) => {
                set_w(ctx, EBX, largest);
                return Err(DOS_NO_MEMORY);
            }
        },
        0x0101 => {
            if !dos_free(cpu, w(ctx, EDX)) {
                return Err(BAD_SELECTOR);
            }
        }
        0x0102 => {
            let sel = w(ctx, EDX);
            let b = base(cpu, sel);
            if b == 0 || b >= 0x10_0000 || b & 0xF != 0 {
                return Err(DOS_BAD_BLOCK);
            }
            match crate::mcb::resize(&mut cpu.bus, (b >> 4) as u16, bx) {
                Ok(()) => {
                    let system = system(cpu);
                    let limit = (bx.max(1) as u32) * 16 - 1;
                    ldt::write(cpu, system, sel, ldt::segment(b, limit, ldt::ACCESS_DATA));
                }
                Err(e) => {
                    if let crate::mcb::ResizeError::Insufficient(largest) = e {
                        set_w(ctx, EBX, largest);
                    }
                    return Err(e.code() as u16);
                }
            }
        }
        // The real-mode vectors: the IVT's, the virtual machine's. A
        // handler set there runs for 0300h and for the tasks' own INT n
        // (dos.rs), as under Windows.
        0x0200 => {
            let v = cpu.bus.read_32(bx as u8 as usize * 4);
            set_pair(ctx, ECX, EDX, v);
        }
        0x0201 => cpu.bus.write_32(bx as u8 as usize * 4, pair(ctx, ECX, EDX)),
        // The protected-mode vectors: the task's.
        0x0204 => {
            let v = bx as u8;
            let task = super::task(cpu);
            let handler = task.vectors.iter().find(|&&(n, _)| n == v).map(|&(_, h)| h);
            let handler = handler.unwrap_or_else(|| {
                super::builtin::stub_address(cpu, 0, "DefaultVector").unwrap_or(0)
            });
            set_pair(ctx, ECX, EDX, handler);
        }
        0x0205 => {
            let v = bx as u8;
            let handler = pair(ctx, ECX, EDX);
            let task = super::task(cpu);
            task.vectors.retain(|&(n, _)| n != v);
            task.vectors.push((v, handler));
        }
        // Exception handlers: faults end the task, as they do without.
        0x0202 => set_pair(ctx, ECX, EDX, 0),
        0x0203 => {}
        // A real-mode callback to DS:SI with the call structure at ES:DI,
        // its address in CX:DX; and freeing it.
        0x0303 => {
            let (ds, es) = (ctx.seg[Seg::DS as usize], ctx.seg[Seg::ES as usize]);
            if super::selector_base(cpu, ds).is_none() || structure_at(cpu, es, 0).is_none() {
                return Err(BAD_SELECTOR);
            }
            let procedure = (ds as u32) << 16 | w(ctx, ESI) as u32;
            let structure = (es as u32) << 16 | w(ctx, EDI) as u32;
            let slot = alloc_callback(cpu, procedure, structure)?;
            set_w(ctx, ECX, ROM_SEG);
            set_w(ctx, EDX, CALLBACKS + CALLBACK_LEN * slot as u16);
        }
        0x0304 => free_callback(cpu, w(ctx, ECX), w(ctx, EDX))?,
        0x0400 => {
            set_w(ctx, EAX, 0x005A);
            // 32-bit hosts, real mode in virtual 8086 mode, virtual memory.
            set_w(ctx, EBX, 0x0007);
            set_w(ctx, ECX, 0x0004);
            set_w(ctx, EDX, 0x0870);
        }
        0x0500 => {
            // MemManInfo's nine fields, the last of them with all the
            // swap file may grow to, and the rest -1, as Windows 98 SE
            // gives them (fixtures/probe-win16-memmaninfo).
            let fields = super::kernel::memory_info(cpu).dpmi_fields();
            let at = super::lin(cpu, ctx.seg[Seg::ES as usize], w(ctx, EDI));
            let mut info = [0xFFu8; 0x30];
            for (i, v) in fields.into_iter().enumerate() {
                info[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
            }
            super::poke(cpu, at, &info);
        }
        // Memory blocks: of the global heap's memory, handle their base.
        // Linear memory: whole pages, as Windows' host gives them. A
        // call on a block that fails leaves AX as it was on Windows 98
        // SE, whose host is of DPMI 0.9, without error codes
        // (fixtures/probe-dpmi-resize).
        0x0501 => {
            let base = alloc_block(cpu, pair(ctx, EBX, ECX)).ok_or(ax)?;
            cpu.bus.win32.win16.dpmi_blocks.push(base);
            set_pair(ctx, EBX, ECX, base);
            set_pair(ctx, ESI, EDI, base);
        }
        0x0502 => {
            let handle = pair(ctx, ESI, EDI);
            let blocks = &mut cpu.bus.win32.win16.dpmi_blocks;
            let i = blocks.iter().position(|&b| b == handle).ok_or(ax)?;
            blocks.remove(i);
            release_block(cpu, handle);
        }
        0x0503 => {
            let (size, handle) = (pair(ctx, EBX, ECX), pair(ctx, ESI, EDI));
            let base = resize_block(cpu, handle, size).ok_or(ax)?;
            set_pair(ctx, EBX, ECX, base);
            set_pair(ctx, ESI, EDI, base);
        }
        0x0600..=0x0603 | 0x0702 | 0x0703 => {}
        0x0604 => set_pair(ctx, EBX, ECX, 0x1000),
        // Physical addresses: those of the first megabyte are where they
        // are.
        0x0800 => {
            let phys = pair(ctx, EBX, ECX);
            let size = pair(ctx, ESI, EDI);
            if phys.saturating_add(size) > 0x11_0000 {
                return Err(UNSUPPORTED);
            }
        }
        0x0801 => {}
        // The virtual interrupt flag.
        0x0900..=0x0902 => {
            let on = ctx.eflags & 0x200 != 0;
            ctx.gpr[EAX] = ctx.gpr[EAX] & !0xFF | on as u32;
        }
        // The coprocessor: a 387, there.
        0x0E00 => set_w(ctx, EAX, 0x0045),
        0x0E01 => {}
        _ => {
            cpu.bus
                .log_string(&format!("[W16] DPMI function {:04X}h isn't there", ax));
            return Err(UNSUPPORTED);
        }
    }
    Ok(())
}

/// Linear memory of `size` bytes, rounded up to whole pages: its address.
/// None for no bytes at all, or when there isn't enough.
fn alloc_block(cpu: &mut Cpu, size: u32) -> Option<u32> {
    if size == 0 {
        return None;
    }
    let len = size.checked_next_multiple_of(PAGE)?;
    let pid = cpu.bus.win32.win16.pid;
    super::with_win16(cpu, pid, |p, bus| {
        let base = p.memory.reserve(None, len, PRIVATE, SHARED)?;
        if p.memory.commit(bus, base, len, USER | WRITABLE).is_none() {
            p.memory.release_region(bus, base);
            return None;
        }
        Some(base)
    })
    .flatten()
}

/// Give the memory of the block at `base` back. The processor forgets where
/// its pages were: the next block can be at the same address, in others.
fn release_block(cpu: &mut Cpu, base: u32) {
    let pid = cpu.bus.win32.win16.pid;
    super::with_win16(cpu, pid, |p, bus| p.memory.release_region(bus, base));
    cpu.tlb.flush();
}

/// Function 0503h: the memory block `handle` gets room for `size` bytes.
/// As on Windows 98 SE (fixtures/probe-dpmi-resize), a block stays where it
/// is while its pages are enough, and one made smaller keeps them all. One
/// that needs more moves: its address and handle change. Its pages move
/// with it, so only the ones it gets more take memory. None, with the block
/// as it was, for no bytes, no such block or not enough memory. The heap of
/// Chessmaster 4000 Turbo's 32-bit engine, a WATCOM Win386 program, grows
/// with it.
fn resize_block(cpu: &mut Cpu, handle: u32, size: u32) -> Option<u32> {
    let blocks = &cpu.bus.win32.win16.dpmi_blocks;
    let i = blocks.iter().position(|&b| b == handle)?;
    let pid = cpu.bus.win32.win16.pid;
    let held = super::with_win16(cpu, pid, |p, bus| {
        let len = p.memory.region(handle)?.len;
        let pages = (handle..handle + len).step_by(PAGE as usize);
        let held = pages.take_while(|&at| p.memory.translate(bus, at).is_some());
        Some(held.count() as u32 * PAGE)
    })
    .flatten()?;
    if size == 0 {
        return None;
    }
    if size <= held {
        return Some(handle);
    }
    let len = size.checked_next_multiple_of(PAGE)?;
    let base = super::with_win16(cpu, pid, |p, bus| {
        let m = &mut p.memory;
        let base = m.reserve(None, len, PRIVATE, SHARED)?;
        if m.commit(bus, base + held, len - held, USER | WRITABLE).is_none() {
            m.release_region(bus, base);
            return None;
        }
        for at in (0..held).step_by(PAGE as usize) {
            // A page table may need a page too. The old block has its
            // entries still, so without one the new ones only go.
            let entry = m.entry(bus, handle + at).unwrap_or(0);
            if m.set_entry(bus, base + at, entry).is_none() {
                for done in (0..at).step_by(PAGE as usize) {
                    m.take_entry(bus, base + done);
                }
                m.release_region(bus, base);
                return None;
            }
        }
        for at in (0..held).step_by(PAGE as usize) {
            m.take_entry(bus, handle + at);
        }
        Some(base)
    })
    .flatten()?;
    release_block(cpu, handle);
    cpu.bus.win32.win16.dpmi_blocks[i] = base;
    Some(base)
}

/// A block of `bytes` of conventional memory, and its selector.
pub fn dos_alloc(cpu: &mut Cpu, bytes: u32) -> Result<(u16, u16), u16> {
    let paras = bytes.div_ceil(16).clamp(1, 0xFFFF) as u16;
    let psp = cpu.bus.win32.psp;
    let seg = crate::mcb::alloc(&mut cpu.bus, psp, paras)?;
    let Some(sel) = cpu.bus.win32.win16.ldt.alloc(1) else {
        let _ = crate::mcb::free(&mut cpu.bus, seg);
        return Err(0);
    };
    let system = system(cpu);
    ldt::write(
        cpu,
        system,
        sel,
        ldt::segment((seg as u32) << 4, paras as u32 * 16 - 1, ldt::ACCESS_DATA),
    );
    Ok((seg, sel))
}

/// Free a block of conventional memory `dos_alloc` gave, by its
/// selector.
pub fn dos_free(cpu: &mut Cpu, sel: u16) -> bool {
    let b = base(cpu, sel);
    if b == 0 || b >= 0x10_0000 || b & 0xF != 0 {
        return false;
    }
    let ok = crate::mcb::free(&mut cpu.bus, (b >> 4) as u16).is_ok();
    free_selector(cpu, sel);
    ok
}

/// The call structure at the linear address `at` of the Win16 process.
fn read_structure(cpu: &Cpu, at: u32) -> Option<[u8; realcall::SIZE]> {
    super::peek(cpu, at, realcall::SIZE)?.try_into().ok()
}

/// The linear address of a call structure at `sel`:`off`, or None when
/// `sel` isn't a selector of the LDT. `lin` gives 0 for one, and the
/// first megabyte is mapped there: the vector table would be taken for
/// the structure, and the registers written over it.
fn structure_at(cpu: &Cpu, sel: u16, off: u16) -> Option<u32> {
    super::selector_base(cpu, sel).map(|(base, _, _)| base.wrapping_add(off as u32))
}

/// Functions 0300h (the real-mode interrupt BL), 0301h (a far call) and
/// 0302h (a call with an IRET frame), as Windows' DPMI server runs them in
/// the virtual machine: the code runs in real mode with the registers of
/// the call structure at ES:DI, and CX words of the task's stack on top
/// of its own (realcall.rs), and the task goes on once it returns, with
/// the registers it left in the structure (`call_returned`). True when
/// it went down to real mode; false when there was nothing to call, a
/// vector of 0:0, which does nothing, as a real-mode INT of it would.
///
/// 0300h runs whatever the vector table has for BL: a handler in RAM a
/// program or driver put there, or the BIOS's or DOS's own in the ROM,
/// which runs the built-in service. Unlike a task's own INT n
/// (`dos::interrupt`), every vector goes there: the structure holds
/// real-mode segments, which the handlers can use as they are, so there
/// is nothing to translate and no vector is kept from its handler.
fn call_real_mode(cpu: &mut Cpu, ctx: &Context, kind: Kind) -> Result<bool, u16> {
    let at = structure_at(cpu, ctx.seg[Seg::ES as usize], w(ctx, EDI)).ok_or(BAD_VALUE)?;
    let bytes = read_structure(cpu, at).ok_or(BAD_VALUE)?;
    let mut rm = realcall::decode(&bytes);
    let target = match kind {
        Kind::Interrupt => cpu.bus.read_32(w(ctx, EBX) as u8 as usize * 4),
        Kind::FarCall | Kind::IretCall => (rm.seg[Seg::CS as usize] as u32) << 16 | rm.eip & 0xFFFF,
    };
    if target == 0 {
        return Ok(false);
    }
    let params = stack_words(cpu, ctx, w(ctx, ECX));
    let (ss, sp) = crate::win32::realmode::host_stack(cpu);
    let (ss, sp) = realcall::stack(&rm, (ss, sp as u32));
    let words = kind.frame(rm.eflags, &params, crate::win32::realmode::RETURN);
    rm.seg[Seg::CS as usize] = (target >> 16) as u16;
    rm.eip = target & 0xFFFF;
    rm.seg[Seg::SS as usize] = ss;
    rm.gpr[ESP] = sp;
    rm.eflags = kind.entry_flags(rm.eflags);
    // The task goes on after its INT 31h with CF clear.
    let mut after = *ctx;
    after.eflags &= !CF;
    let frame = Frame {
        kind: crate::win32::realmode::Kind::Call,
        ctx: after,
        at,
    };
    // The code's DOS calls run in the task's current PDB (dos.rs).
    super::dos::enter_task_pdb(cpu);
    crate::win32::realmode::call(cpu, frame, &rm, &words);
    Ok(true)
}

/// The first `count` words on the stack of the task's context `ctx`.
fn stack_words(cpu: &Cpu, ctx: &Context, count: u16) -> Vec<u16> {
    let ss = ctx.seg[Seg::SS as usize];
    let Some((base, _, attr)) = super::selector_base(cpu, ss) else {
        return vec![0; count as usize];
    };
    let mask = if attr & ATTR_DB != 0 { !0 } else { 0xFFFF };
    (0..count as u32)
        .map(|i| {
            let offset = ctx.gpr[ESP].wrapping_add(2 * i) & mask;
            super::read_16(cpu, base.wrapping_add(offset))
        })
        .collect()
}

/// Real-mode code a task called through function 0300h, 0301h or 0302h
/// returned, in the real-mode context `rm`: the call structure gets the
/// registers, flags and segments it left, and the task goes on.
pub fn call_returned(cpu: &mut Cpu, frame: Frame, rm: &Context) {
    if let Some(mut bytes) = read_structure(cpu, frame.at) {
        realcall::encode(rm, &mut bytes, false);
        super::poke(cpu, frame.at, &bytes);
    }
    crate::win32::system::enter_user(cpu, &frame.ctx);
}

/// Function 0303h: a real-mode callback that calls the task's procedure
/// `procedure` with the call structure `structure` (16:16 pointers).
/// Its slot.
fn alloc_callback(cpu: &mut Cpu, procedure: u32, structure: u32) -> Result<usize, u16> {
    let callbacks = &mut cpu.bus.win32.win16.callbacks;
    callbacks.resize(CALLBACK_SLOTS, None);
    let slot = callbacks
        .iter()
        .position(Option::is_none)
        .ok_or(NO_CALLBACKS)?;
    callbacks[slot] = Some((procedure, structure));
    Ok(slot)
}

/// Function 0304h: free the callback at `seg`:`off`.
fn free_callback(cpu: &mut Cpu, seg: u16, off: u16) -> Result<(), u16> {
    let slot = off.wrapping_sub(CALLBACKS) / CALLBACK_LEN;
    let valid =
        seg == ROM_SEG && off >= CALLBACKS && (off - CALLBACKS).is_multiple_of(CALLBACK_LEN);
    if !valid || !has_callback(cpu, slot as usize) {
        return Err(BAD_CALLBACK);
    }
    cpu.bus.win32.win16.callbacks[slot as usize] = None;
    Ok(())
}

/// Whether the callback `slot` is given out.
pub fn has_callback(cpu: &Cpu, slot: usize) -> bool {
    cpu.bus
        .win32
        .win16
        .callbacks
        .get(slot)
        .is_some_and(Option::is_some)
}

/// Real-mode code called the callback `slot`: its procedure runs in
/// protected mode while the real-mode code waits, as DPMI 0.9 has it,
/// with the real-mode registers in its call structure at ES:DI, DS:SI
/// the real-mode stack, and an IRET frame to return with. It runs on the
/// stack of the task whose call or interrupt went down to real mode,
/// below where that was, as Wine's krnl386 runs it on the task's stack.
/// The procedure's IRET comes back to `then_callback`.
pub fn callback(cpu: &mut Cpu, slot: usize) {
    let rm = Context::of(cpu);
    let caller = crate::win32::realmode::caller(cpu);
    let callback = cpu.bus.win32.win16.callbacks[slot];
    let at = callback.and_then(|(_, s)| structure_at(cpu, (s >> 16) as u16, s as u16));
    // A selector for the real-mode stack, which DS:SI points into.
    let ready = caller.is_some() && at.is_some() && super::current_task(cpu).is_some();
    let ss_sel = if ready {
        super::dos::segment_selector(cpu, rm.seg[Seg::SS as usize])
    } else {
        0
    };
    let (Some(caller), Some((procedure, structure)), Some(at), true) =
        (caller, callback, at, ss_sel != 0)
    else {
        // Not from a task's real-mode code, or its structure is gone, or
        // there is no selector left for the stack: back to the caller,
        // as a RETF would go.
        cpu.bus.log_string(&format!(
            "[W16] Real-mode callback {} can't run its procedure",
            slot
        ));
        let ip = cpu.pop();
        let cs = cpu.pop();
        cpu.set_cs(cs);
        cpu.set_ip(ip);
        return;
    };
    if let Some(mut bytes) = read_structure(cpu, at) {
        realcall::encode(&rm, &mut bytes, true);
        super::poke(cpu, at, &bytes);
    }
    let stack = super::thunk::stack16_for(cpu, &caller);
    crate::win32::realmode::suspend(cpu, rm, slot);
    let mut regs = Context {
        gpr: rm.gpr,
        ..Context::default()
    };
    regs.gpr[ESI] = rm.gpr[ESP] & 0xFFFF;
    regs.gpr[EDI] = structure & 0xFFFF;
    regs.seg[Seg::DS as usize] = ss_sel;
    regs.seg[Seg::ES as usize] = (structure >> 16) as u16;
    // Back in the task's protected mode, where call16 reaches its stack
    // through the page tables, as this trap from real mode doesn't.
    crate::win32::system::enter_user(cpu, &caller);
    let paging = cpu.bus.guest_paging.replace(cpu.guest_paging(true));
    // The IRET frame's flags, under the return address call16 pushes.
    super::thunk::call16_regs(
        cpu,
        procedure,
        &[0x0202],
        regs,
        Context::default(),
        super::thunk::THEN_CALLBACK,
        Vec::new(),
        stack,
    );
    cpu.bus.guest_paging = paging;
}

/// A callback's procedure returned (`callback`), with the call structure
/// to go on with at ES:DI: the real-mode code that called it goes on with
/// the registers there, CS:IP and SS:SP among them.
pub fn then_callback(cpu: &mut Cpu, _: u32, _: &[u32], _: &mut Context) -> Option<u32> {
    let at = structure_at(cpu, cpu.es(), cpu.di());
    let rm = match at.and_then(|at| read_structure(cpu, at)) {
        Some(bytes) => realcall::decode(&bytes),
        None => {
            crate::win32::fatal(cpu, "a real-mode callback's structure isn't there", None);
            return None;
        }
    };
    if !crate::win32::realmode::resume(cpu, &rm) {
        crate::win32::fatal(
            cpu,
            "a real-mode callback returned that wasn't called",
            None,
        );
    }
    None
}
