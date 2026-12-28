//! Windows 3.1's GDI heap: a view of GDI32's bitmaps laid out as Windows
//! 3.1's GDI kept them ([`super`] has the layout and where it is in
//! GDI.EXE).
//!
//! GDI32 keeps its objects in the emulator, so a 16-bit program that
//! reads GDI's heap finds nothing there. The view gives it a segment of
//! 64K with them. The Win16 process's is GDI's own data segment, whose
//! handle is GDI's instance. It is empty until a program asks for it with
//! LoadModule or SystemHeapInfo, or gets the selector of the instance that
//! LoadLibrary gave it (`fill_gdi`): Hell Cab's PACOPLAY.DLL draws its
//! films into bitmaps it finds there. Windows 98 SE's GDI keeps a bitmap's
//! handle table entry, object and device BITMAP as Windows 3.1's does
//! (fixtures/probe-win16-gdi-bitmap). A 32-bit program's bitmap has the
//! entry and an object there, and no block, as on Windows 98 SE: its bits
//! stay GDI32's. A Win32 process with [`Shim::Win31GdiHeap`] gets a view
//! of its own from SystemHeapInfo, which builds it the first time.
//!
//! Each of the view's other bitmaps has a handle table entry at the offset
//! its handle is (the handles are GDI32's, the same in 16-bit code), an
//! object somewhere free in the segment, and a global block with the
//! device's BITMAP and a copy of the bits. A bitmap gets them when the view
//! is built and when GDI32 makes it, and loses them when GDI32 frees it
//! (`bitmap_added`, `bitmap_freed`): a handle GDI32 gives again never finds
//! the device BITMAP of the bitmap that had it before.
//!
//! On Windows 3.1 a bitmap's bits are where its device BITMAP's bmBits
//! points, and the display driver reads them and draws into them there. So
//! it is with a bitmap that has a block in the view: from when it joins it,
//! its bits live in guest memory where its device BITMAP says, and GDI32
//! loads and stores its rows there (`Surface`, through `refresh` and
//! `rows`) rather than in `Bitmap::bits`. A program that changes the BITMAP
//! (Lunicus's LUNIFX.DLL sets the size and points bmBits at its own frame)
//! then has every GDI call read and draw on its buffer: a BitBlt from the
//! bitmap shows the frame, and TextOut or a BitBlt into its memory DC draws
//! into the buffer, where the program sees it and the next blit from the
//! bitmap shows it. GDI32's bitmap takes the size the BITMAP says, if it is
//! one GDI32 can draw on (`size_of`); if it isn't, GDI32 goes by the BITMAP
//! the view wrote, on the bitmap's own bits in the view (`layout`).
//!
//! Two things don't follow the BITMAP the program changed, as real WfW
//! 3.11 shows (#2007). A memory DC keeps the size its bitmap had when
//! SelectObject put it there (`dc::Attrs::bitmap_size`), which clips
//! what is drawn into it. GetBitmapBits, SetBitmapBits and GetDIBits
//! point bmBits back at the bitmap's own bits, where the view put them
//! (`own`), and GDI reads and draws there from then on.
//!
//! A bitmap of the Win16 process can be in the views of several
//! processes. Windows 3.1 had one heap, and a bitmap one place for its
//! bits; here they live in the first view the bitmap joins
//! (`Viewed::live`), and another view's block has a copy of them as they
//! were when it joined. Another view's device BITMAP becomes where they
//! live if the program changes it while it hasn't changed the BITMAP of
//! the view that has them (`device`). When a view goes with its task,
//! the bits of its bitmaps go to the next view that has them, or back
//! to GDI32 if none does (`task_ended`).
//!
//! Windows 3.1's GDI heap was GDI's, there as long as Windows ran. The
//! Win16 process's view, which every 16-bit program shares, has blocks
//! of the system's (owner 0), which stay while 16-bit programs come and
//! go. A Win32 process's view, for the 16-bit code a client task runs
//! for it (Win32s's 16-bit DLLs), has blocks of that task, and goes with
//! it.
//!
//! [`Shim::Win31GdiHeap`]: crate::win32::shims::Shim::Win31GdiHeap

use crate::cpu::Cpu;
use crate::win16::{global, ldt};
use crate::win32::shims::Shim;

/// The W32 section's version that added each process's view.
pub const GDI_HEAP_SAVED: u16 = 94;

/// The segment's size: a local heap's, all of 64K.
const SEGMENT_SIZE: u32 = 0x1_0000;
/// A bitmap object's size, header included, and its magic.
const OBJECT_SIZE: u32 = 0x1C;
const BITMAP_MAGIC: u16 = 0x4F4B;
/// The device's BITMAP: its size, and how much more than the bits its
/// block has.
const DEVICE_BITMAP: u32 = 0x20;
const BLOCK_EXTRA: u32 = 0x24;
/// Where the device BITMAP has bmBits, a far pointer.
const BM_BITS: u32 = 0x0A;
/// A free handle table entry: no next free handle, and LHE_FREEHANDLE.
const FREE_HANDLE: u32 = 0xFFFF_0000;
/// The object's flags (+1Ah): its bits cross 64K.
const HUGE: u16 = 1;

/// A process's view of GDI's heap.
#[derive(Clone, Debug, Default)]
pub struct GdiHeapView {
    /// The task whose blocks the view's are, 0 for the system's.
    pub owner: u16,
    /// The segment's global handle, hGDISegment: 0 while there is no
    /// view.
    pub segment: u16,
    /// The serial number the next object gets (+04h).
    pub serial: u32,
    pub bitmaps: Vec<Viewed>,
    /// Unused, but in the saved states: the tasks the log had a hint for.
    pub hinted: Vec<u16>,
}

/// A bitmap in the view.
#[derive(Clone, Debug, Default)]
pub struct Viewed {
    /// GDI32's handle, the offset of its handle table entry.
    pub handle: u16,
    /// The offset of its object.
    pub object: u16,
    /// The global handles of the device's BITMAP and of the bits, when
    /// they have a block of their own (0 otherwise).
    pub block: u16,
    pub bits: u16,
    /// The device's BITMAP as the view wrote it.
    pub written: Vec<u8>,
    /// Whether the bitmap's bits live where this view's device BITMAP
    /// says, rather than in another view or in GDI32's bitmap. (Saved
    /// states before #1900 set it when the program first changed the
    /// BITMAP.)
    pub live: bool,
}

crate::state_fields!(GdiHeapView {
    owner,
    segment,
    serial,
    bitmaps,
    hinted,
});

crate::state_fields!(Viewed {
    handle,
    object,
    block,
    bits,
    written,
    live,
});

/// The index of the process the running 16-bit code serves, and whether
/// it has the shim.
fn served(cpu: &Cpu) -> Option<(usize, bool)> {
    let pid = crate::win16::flat::served_pid(cpu);
    let p = cpu.bus.win32.processes.iter().position(|p| p.id == pid)?;
    Some((p, cpu.bus.win32.processes[p].shims.has(Shim::Win31GdiHeap)))
}

fn put(cpu: &mut Cpu, p: usize, view: GdiHeapView) {
    *cpu.bus.win32.processes[p].gdi_heap = view;
}

/// TOOLHELP's SystemHeapInfo: hGDISegment, GDI's data segment on Windows
/// 98 SE as on Windows 3.1 (fixtures/probe-win16-gdi-bitmap). A Win32
/// process with the shim gets the segment of its own view ([`segment`]).
pub fn system_heap_info(cpu: &mut Cpu) -> u16 {
    if let Some((p, true)) = served(cpu) {
        return segment(cpu, p);
    }
    fill_gdi(cpu);
    gdi_segment(cpu).unwrap_or(0)
}

/// A 16-bit program asked for GDI's data segment, by LoadModule of GDI or
/// a call that gives its selector: the bitmaps are there from now on, on
/// Windows 98 SE as on Windows 3.1 (fixtures/probe-win16-gdi-bitmap).
fn fill_gdi(cpu: &mut Cpu) {
    let win16 = cpu.bus.win32.win16.pid;
    let mut processes = cpu.bus.win32.processes.iter();
    let Some(p) = processes.position(|p| p.id == win16) else {
        return;
    };
    let first = cpu.bus.win32.processes[p].gdi_heap.segment == 0;
    if gdi_segment(cpu).is_none() || segment(cpu, p) == 0 || !first {
        return;
    }
    let bitmaps = cpu.bus.win32.processes[p].gdi_heap.bitmaps.len();
    cpu.bus.log_string(&format!(
        "[W16] GDI's data segment has the bitmaps from now on, {bitmaps} so far"
    ));
}

/// The segment of the process `p`'s view, built now if it has none yet,
/// or brought up to date with the bitmaps the running code can have.
fn segment(cpu: &mut Cpu, p: usize) -> u16 {
    let mut view = std::mem::take(&mut *cpu.bus.win32.processes[p].gdi_heap);
    if view.segment == 0 {
        build(cpu, p, &mut view);
    }
    if view.segment != 0 {
        for handle in bitmaps_of(cpu, cpu.bus.win32.processes[p].id) {
            add(cpu, &mut view, handle);
        }
    }
    let segment = view.segment;
    put(cpu, p, view);
    segment
}

/// Make the view's segment for the process `p`: GDI's own data segment in
/// the Win16 process, one of the running client task's in a Win32 process.
fn build(cpu: &mut Cpu, p: usize, view: &mut GdiHeapView) {
    let system = cpu.bus.win32.processes[p].id == cpu.bus.win32.win16.pid;
    let owner = if system {
        0
    } else {
        let Some(t) = crate::win16::current_task(cpu) else {
            return;
        };
        cpu.bus.win32.win16.tasks[t].handle
    };
    let own = if system { gdi_segment(cpu) } else { None };
    let segment = own.unwrap_or_else(|| {
        let flags = global::GMEM_MOVEABLE | global::GMEM_ZEROINIT;
        global::alloc(cpu, flags, SEGMENT_SIZE, owner, false)
    });
    if segment == 0 {
        return;
    }
    *view = GdiHeapView {
        owner,
        segment,
        serial: 1,
        bitmaps: Vec::new(),
        hinted: std::mem::take(&mut view.hinted),
    };
}

/// The handle of GDI's data segment, its module's instance. A state saved
/// by a build whose GDI had none has none here either.
fn gdi_segment(cpu: &Cpu) -> Option<u16> {
    let mut modules = cpu.bus.win32.win16.modules.iter();
    let gdi = modules.find(|m| m.builtin.is_some() && m.name == "GDI")?;
    let segment = global::get(cpu, gdi.dgroup)?;
    (segment.size >= SEGMENT_SIZE).then_some(gdi.dgroup)
}

/// A 16-bit program gets the selector of the block `handle`: if it is
/// GDI's data segment, its bitmaps are there (`fill_gdi`).
pub fn reached(cpu: &mut Cpu, handle: u16) {
    if gdi_segment(cpu).is_some_and(|gdi| gdi | 1 == handle | 1) {
        fill_gdi(cpu);
    }
}

/// Whether the view of the process `view` has the bitmaps of the process
/// `owner`: its own, and those of the Win16 process, which 16-bit code
/// makes. GDI's data segment, the Win16 process's view, has every
/// program's.
fn has_bitmaps_of(cpu: &Cpu, view: u32, owner: u32) -> bool {
    let win16 = cpu.bus.win32.win16.pid;
    view == owner || win16 != 0 && (owner == win16 || view == win16)
}

/// The bitmaps that belong in the view of the process `view`. A printer's
/// page isn't one: no program gets its handle (`print::picture`).
fn bitmaps_of(cpu: &Cpu, view: u32) -> Vec<u32> {
    let gdi = &cpu.bus.win32.gdi;
    let pages: Vec<u32> = gdi
        .handles()
        .filter_map(|(_, o)| match &o.kind {
            crate::win32::gdi32::Kind::Dc { dc } if dc.print.is_some() => Some(dc.attrs.bitmap),
            _ => None,
        })
        .collect();
    cpu.bus
        .win32
        .gdi
        .handles()
        .filter(|(h, o)| {
            let ours = has_bitmaps_of(cpu, view, o.pid) && !pages.contains(h);
            let bitmap = matches!(o.kind, crate::win32::gdi32::Kind::Bitmap { .. });
            ours && bitmap && !o.stock && !o.deleted
        })
        .map(|(h, _)| h)
        .collect()
}

/// The linear address of the segment's `offset`.
fn at(cpu: &Cpu, view: &GdiHeapView, offset: u32) -> u32 {
    global::get(cpu, view.segment).map_or(0, |a| a.base) + offset
}

/// A free place for an object, from the top of the segment down, which
/// keeps clear of the handles below: GDI32's start at 80h and go up. It is
/// free of the view's handle table entries and objects, but for
/// `except`'s object. None when the segment is full.
fn place(view: &GdiHeapView, except: Option<u16>) -> Option<u16> {
    const WORD: usize = 4;
    let mut taken = [false; SEGMENT_SIZE as usize / WORD];
    let mut take = |at: u16, len: u32| {
        let (from, to) = (at as usize / WORD, (at as u32 + len - 1) as usize / WORD);
        let end = taken.len();
        taken[from..(to + 1).min(end)].fill(true);
    };
    for b in &view.bitmaps {
        take(b.handle, 4);
        if b.object != 0 && Some(b.handle) != except {
            take(b.object, OBJECT_SIZE);
        }
    }
    let words = OBJECT_SIZE as usize / WORD;
    let places = 0x10 / WORD..=taken.len() - words;
    let free = |&at: &usize| !taken[at..at + words].contains(&true);
    places.rev().find(free).map(|at| (at * WORD) as u16)
}

/// Write `b`'s handle table entry: its object's offset, unlocked.
fn write_entry(cpu: &mut Cpu, view: &GdiHeapView, b: &Viewed) {
    let entry = at(cpu, view, b.handle as u32);
    crate::win16::write_32(cpu, entry, b.object as u32);
}

/// Write `b`'s object: the header with `serial`, its blocks and flags.
fn write_object(cpu: &mut Cpu, view: &GdiHeapView, b: &Viewed, serial: u32) {
    let mut object = [0u8; OBJECT_SIZE as usize];
    object[2..4].copy_from_slice(&BITMAP_MAGIC.to_le_bytes());
    object[4..8].copy_from_slice(&serial.to_le_bytes());
    object[0x0A..0x0C].copy_from_slice(&b.block.to_le_bytes());
    object[0x14..0x16].copy_from_slice(&b.bits.to_le_bytes());
    let flags = if b.bits != 0 { HUGE } else { 0 };
    object[0x1A..0x1C].copy_from_slice(&flags.to_le_bytes());
    let to = at(cpu, view, b.object as u32);
    crate::win16::poke(cpu, to, &object);
}

/// Put the GDI32 bitmap `handle` in the view, unless it is there.
fn add(cpu: &mut Cpu, view: &mut GdiHeapView, handle: u32) {
    let Ok(handle) = u16::try_from(handle) else {
        return;
    };
    if view.bitmaps.iter().any(|b| b.handle == handle) {
        return;
    }
    let win16 = cpu.bus.win32.win16.pid;
    let object = cpu.bus.win32.gdi.get(handle as u32);
    let foreign = view.owner == 0 && object.is_some_and(|o| o.pid != win16);
    let wide = |b: &crate::win32::gdi32::Bitmap| b.stride > 0xFFFF;
    let bitmap = cpu.bus.win32.gdi.bitmap(handle as u32);
    let without_block = foreign || bitmap.is_some_and(|b| b.dib.is_some() || wide(b));
    // Its rows as GDI32 has them: in another view, if they live there.
    // Loading them gives the bitmap the size that view's device BITMAP
    // says (`refresh`), so its header is read after, for the size this
    // view's BITMAP gets to match its rows.
    let target = crate::win32::gdi32::surface::Target::Bitmap(handle as u32);
    let rows = match without_block {
        true => None,
        false => crate::win32::gdi32::surface::Surface::load_all(cpu, target),
    };
    let (rows, stride) = rows.map_or((Vec::new(), 0), |r| (r.data, r.stride));
    let bitmap = cpu.bus.win32.gdi.bitmap(handle as u32);
    let Some(bitmap) = bitmap.map(|b| b.clone_header()) else {
        return;
    };
    let live = !cpu.bus.win32.processes.iter().any(|p| {
        let bitmaps = &p.gdi_heap.bitmaps;
        bitmaps.iter().any(|b| b.handle == handle && b.live)
    });
    // An object where the new entry goes moves out of its way.
    let moved: Vec<usize> = (0..view.bitmaps.len())
        .filter(|&i| {
            let o = view.bitmaps[i].object as u32;
            (handle as u32) < o + OBJECT_SIZE && o < handle as u32 + 4
        })
        .collect();
    view.bitmaps.push(Viewed {
        handle,
        ..Viewed::default()
    });
    for i in moved {
        let Some(object) = place(view, Some(view.bitmaps[i].handle)) else {
            continue;
        };
        let serial = crate::win16::read_32(cpu, at(cpu, view, view.bitmaps[i].object as u32 + 4));
        view.bitmaps[i].object = object;
        write_object(cpu, view, &view.bitmaps[i], serial);
        write_entry(cpu, view, &view.bitmaps[i]);
    }
    let Some(object) = place(view, None) else {
        view.bitmaps.pop();
        return;
    };
    let device = device_bitmap(&bitmap);
    // As on Windows 98 SE, where a DIB section and the 32-bit program's
    // bitmaps that the probe has are objects here without a block. A row
    // of 64 KB doesn't fit a device BITMAP, so such a bitmap has none
    // either, which is rust-dos's choice.
    if without_block {
        let b = view.bitmaps.last_mut().expect("pushed above");
        b.object = object;
        let b = b.clone();
        let serial = view.serial;
        view.serial = view.serial.wrapping_add(1);
        write_object(cpu, view, &b, serial);
        write_entry(cpu, view, &b);
        return;
    }
    let Some((block, bits)) = alloc_blocks(cpu, view.owner, &device) else {
        view.bitmaps.pop();
        return;
    };
    let b = view.bitmaps.last_mut().expect("pushed above");
    b.object = object;
    b.block = block;
    b.bits = bits;
    let b = b.clone();
    let written = write_device_bitmap(cpu, &b, &device, &rows, stride);
    let serial = view.serial;
    view.serial = view.serial.wrapping_add(1);
    write_object(cpu, view, &b, serial);
    write_entry(cpu, view, &b);
    let last = view.bitmaps.last_mut().expect("pushed above");
    last.written = written;
    last.live = live;
}

/// A device's BITMAP's sizes, as Windows 3.1's GDI works them out.
#[derive(Clone, Copy, Debug)]
struct Device {
    width: u16,
    height: u16,
    width_bytes: u16,
    planes: u8,
    bpp: u8,
    /// The bytes of the bits, and whether they cross 64K, when they get
    /// a block of their own laid out in scan segments.
    size: u32,
    huge: bool,
    scan_segment: u16,
    fill_bytes: u16,
}

fn device_bitmap(bitmap: &crate::win32::gdi32::Bitmap) -> Device {
    let width = bitmap.width.clamp(0, 0xFFFF) as u16;
    let height = bitmap.height.clamp(0, 0xFFFF) as u16;
    let planes = bitmap.planes.min(0xFF) as u8;
    let bpp = bitmap.bpp.min(0xFF) as u8;
    let width_bytes = ((width as u32 * bpp as u32).div_ceil(16) * 2) as u16;
    let scan = (width_bytes as u32 * planes as u32).max(1);
    let size = scan * height as u32;
    let huge = size + BLOCK_EXTRA > 0x1_0000;
    let (scan_segment, fill_bytes) = (0x1_0000 / scan, 0x1_0000 % scan);
    Device {
        width,
        height,
        width_bytes,
        planes,
        bpp,
        size,
        huge,
        scan_segment: scan_segment.min(0xFFFF) as u16,
        fill_bytes: fill_bytes as u16,
    }
}

/// The blocks of a bitmap's device BITMAP and of its bits, when they
/// cross 64K (0 otherwise), for `owner`.
fn alloc_blocks(cpu: &mut Cpu, owner: u16, d: &Device) -> Option<(u16, u16)> {
    let flags = global::GMEM_MOVEABLE | global::GMEM_ZEROINIT | global::GMEM_DDESHARE;
    if !d.huge {
        let block = global::alloc(cpu, flags, d.size + BLOCK_EXTRA, owner, false);
        return (block != 0).then_some((block, 0));
    }
    let segments = (d.height as u32).div_ceil(d.scan_segment.max(1) as u32);
    let block = global::alloc(cpu, flags, DEVICE_BITMAP, owner, false);
    let bits = global::alloc(cpu, flags, segments * 0x1_0000, owner, false);
    if block == 0 || bits == 0 {
        global::free(cpu, block);
        global::free(cpu, bits);
        return None;
    }
    Some((block, bits))
}

/// Write `b`'s device BITMAP and a copy of the bitmap's rows `bits`,
/// `stride` bytes each: the BITMAP's bytes.
fn write_device_bitmap(
    cpu: &mut Cpu,
    b: &Viewed,
    d: &Device,
    bits: &[u8],
    stride: usize,
) -> Vec<u8> {
    let block_sel = global::handle_to_sel(b.block);
    let (bits_sel, bits_off, segment_index) = if b.bits != 0 {
        (global::handle_to_sel(b.bits), 0, ldt::AHINCR)
    } else {
        (block_sel, DEVICE_BITMAP as u16, 0)
    };
    let mut s = vec![0u8; DEVICE_BITMAP as usize];
    let mut w16 = |at: usize, v: u16| s[at..at + 2].copy_from_slice(&v.to_le_bytes());
    w16(0x02, d.width);
    w16(0x04, d.height);
    w16(0x06, d.width_bytes);
    w16(0x0A, bits_off);
    w16(0x0C, bits_sel);
    w16(0x16, segment_index);
    w16(0x18, d.scan_segment);
    w16(0x1A, d.fill_bytes);
    s[0x08] = d.planes;
    s[0x09] = d.bpp;
    let width_planes = d.width_bytes as u32 * d.height as u32;
    s[0x0E..0x12].copy_from_slice(&width_planes.to_le_bytes());
    let base = crate::win16::lin(cpu, block_sel, 0);
    crate::win16::poke(cpu, base, &s);
    // GDI32's rows, a plane after another in each, as Windows 3.1's.
    let scan = d.width_bytes as usize * d.planes as usize;
    for r in 0..d.height as u32 {
        let from = bits.get(r as usize * stride..).unwrap_or_default();
        let row = &from[..scan.min(stride).min(from.len())];
        let Some(to) = row_address(cpu, &s, r, row.len() as u32) else {
            break;
        };
        crate::win16::poke(cpu, to, row);
    }
    s
}

/// The linear address of row `r` of the bits the device BITMAP `s`
/// describes, `len` bytes from where it starts: within bmBits' segment,
/// or in the scan segments that bmSegmentIndex steps through. None where
/// the selector isn't there or the row runs past the segment's end.
fn row_address(cpu: &Cpu, s: &[u8], r: u32, len: u32) -> Option<u32> {
    let r16 = |at: usize| u16::from_le_bytes([s[at], s[at + 1]]) as u32;
    let (width_bytes, planes) = (r16(0x06), s[0x08].max(1) as u32);
    let (off, sel) = (r16(0x0A), r16(0x0C));
    let (index, scan_segment) = (r16(0x16), r16(0x18));
    let scan = (width_bytes * planes) as u64;
    let (sel, off) = if index != 0 && scan_segment != 0 {
        (
            sel + r / scan_segment * index,
            off as u64 + (r % scan_segment) as u64 * scan,
        )
    } else {
        (sel, off as u64 + r as u64 * scan)
    };
    let sel = u16::try_from(sel).ok()?;
    let (base, limit, _) = crate::win16::selector_base(cpu, sel)?;
    (off + len as u64 <= limit as u64 + 1).then(|| base.wrapping_add(off as u32))
}

/// The device BITMAP of the view's bitmap `b`, as its block has it now.
fn device_of(cpu: &Cpu, b: &Viewed) -> Option<Vec<u8>> {
    if b.block == 0 {
        return None;
    }
    let base = crate::win16::lin(cpu, global::handle_to_sel(b.block), 0);
    crate::win16::peek(cpu, base, DEVICE_BITMAP as usize)
}

/// The device BITMAP of the bitmap `handle`, if its bits live in a view:
/// that of the entry that has them, unless the program changed another
/// view's and not that one's. Windows 3.1 had one heap, so the BITMAP
/// the program changed is the one its display driver went by: the bits
/// then live in the first view whose BITMAP the program changed. None
/// for a DIB section, whose bits are in the program's memory already.
fn device(cpu: &mut Cpu, handle: u32) -> Option<Vec<u8>> {
    let bitmap = cpu.bus.win32.gdi.bitmap(handle)?;
    if bitmap.dib.is_some() {
        return None;
    }
    // The entry they live in, its BITMAP and whether the program changed
    // it, and the first other entry whose BITMAP it changed.
    let (mut live, mut changed) = (None, None);
    for (p, process) in cpu.bus.win32.processes.iter().enumerate() {
        let view = &*process.gdi_heap;
        if view.segment == 0 {
            continue;
        }
        let Some(i) = view.bitmaps.iter().position(|b| b.handle as u32 == handle) else {
            continue;
        };
        let b = &view.bitmaps[i];
        let Some(s) = device_of(cpu, b) else {
            continue;
        };
        let moved = s != b.written;
        if b.live && live.is_none() {
            live = Some((p, i, s, moved));
        } else if !b.live && moved && changed.is_none() {
            changed = Some((p, i, s));
        }
    }
    match (live, changed) {
        (Some((_, _, s, true)), _) | (Some((_, _, s, false)), None) => Some(s),
        (live, Some((p, i, s))) => {
            if let Some((lp, li, _, _)) = live {
                cpu.bus.win32.processes[lp].gdi_heap.bitmaps[li].live = false;
            }
            cpu.bus.win32.processes[p].gdi_heap.bitmaps[i].live = true;
            Some(s)
        }
        (None, None) => None,
    }
}

/// The width, height and GDI32's bytes a row that the device BITMAP `s`
/// of the bitmap `handle` says: None unless GDI32 can draw on it, a
/// bitmap of GDI's with its planes and bits per pixel, no bigger than
/// GDI32 makes one.
fn size_of(cpu: &Cpu, handle: u32, s: &[u8]) -> Option<(i32, i32, usize)> {
    let r16 = |at: usize| u16::from_le_bytes([s[at], s[at + 1]]);
    let (width, height) = (r16(0x02) as i32, r16(0x04) as i32);
    let (planes, bpp) = (s[0x08] as u16, s[0x09] as u16);
    let bitmap = cpu.bus.win32.gdi.bitmap(handle)?;
    let same = (planes, bpp) == (bitmap.planes, bitmap.bpp) && bitmap.dib.is_none();
    if !same || width <= 0 || height <= 0 {
        return None;
    }
    let stride = crate::win32::gdi32::surface::ddb_stride(width, bpp as u32 * planes as u32);
    let big = stride * height as usize > crate::win32::gdi32::bitmap::MAX_BITS;
    (!big).then_some((width, height, stride))
}

/// The entry of a view that the bits of the bitmap `handle` live in.
fn live_entry(cpu: &Cpu, handle: u32) -> Option<Viewed> {
    cpu.bus.win32.processes.iter().find_map(|p| {
        let view = &*p.gdi_heap;
        let b = view
            .bitmaps
            .iter()
            .find(|b| b.handle as u32 == handle && b.live);
        b.filter(|_| view.segment != 0).cloned()
    })
}

/// The device BITMAP GDI32 goes by for the bitmap `handle`, and the size
/// it says (`size_of`), if its bits live in a view: the one `device`
/// gives, or, if the program made that one something GDI32 can't draw
/// on, the one the view wrote, whose bits are the bitmap's own. Either
/// way GDI32 draws on the bits in the view, never on `Bitmap::bits`,
/// which went stale when the bitmap joined it.
fn layout(cpu: &mut Cpu, handle: u32) -> Option<(Vec<u8>, (i32, i32, usize))> {
    let s = device(cpu, handle)?;
    if let Some(size) = size_of(cpu, handle, &s) {
        return Some((s, size));
    }
    let written = live_entry(cpu, handle)?.written;
    let size = size_of(cpu, handle, &written)?;
    Some((written, size))
}

/// GDI32 is about to draw on or read the bitmap `handle`: if its bits
/// live in a view, it takes the size its device BITMAP says, which the
/// program may have changed, as Windows 3.1's display driver went by
/// the BITMAP.
pub fn refresh(cpu: &mut Cpu, handle: u32) {
    let Some((_, (width, height, stride))) = layout(cpu, handle) else {
        return;
    };
    let Some(bitmap) = cpu.bus.win32.gdi.bitmap_mut(handle) else {
        return;
    };
    if (bitmap.width, bitmap.height, bitmap.stride as usize) != (width, height, stride) {
        bitmap.width = width;
        bitmap.height = height;
        bitmap.stride = stride as u32;
        bitmap.bits.resize(stride * height as usize, 0);
    }
}

/// Where rows `from` to `to` of the bitmap `handle` start in guest
/// memory (the Win16 process's), if its bits live in a view and it has
/// the size its device BITMAP says (`refresh`), each None if it isn't
/// there. None if GDI32's bitmap has the bits.
pub fn rows(cpu: &mut Cpu, handle: u32, from: i32, to: i32) -> Option<Vec<Option<u32>>> {
    let (s, (width, height, stride)) = layout(cpu, handle)?;
    let bitmap = cpu.bus.win32.gdi.bitmap(handle)?;
    if (bitmap.width, bitmap.height, bitmap.stride as usize) != (width, height, stride) {
        return None;
    }
    let (from, to) = (from.clamp(0, height), to.clamp(0, height));
    let rows = (from..to.max(from))
        .map(|r| row_address(cpu, &s, r as u32, stride as u32))
        .collect();
    Some(rows)
}

/// The view's entry the bits of the bitmap `handle` live in, after
/// pointing its device BITMAP's bmBits back at the bitmap's own bits,
/// where the view put them when the bitmap joined it. The size the
/// program gave the BITMAP stays, so GDI reads and draws there from then
/// on, not where the program had pointed bmBits. Windows 3.1's GDI does
/// this in GetBitmapBits, SetBitmapBits and GetDIBits, which real WfW
/// 3.11 shows (#2007). None if no view has the bits.
fn own(cpu: &mut Cpu, handle: u32) -> Option<Viewed> {
    device(cpu, handle)?;
    let b = live_entry(cpu, handle)?;
    let bits = &b.written[BM_BITS as usize..BM_BITS as usize + 4];
    let base = crate::win16::lin(cpu, global::handle_to_sel(b.block), 0);
    crate::win16::poke(cpu, base + BM_BITS, bits);
    Some(b)
}

/// GetDIBits of the bitmap `handle` is about to read it: if its bits
/// live in a view, bmBits points at its own bits again (`own`). GetDIBits
/// then reads them at the size the BITMAP says, as real WfW 3.11 does.
pub fn repoint(cpu: &mut Cpu, handle: u32) {
    own(cpu, handle);
}

/// Where the rows of the bitmap's own bits are, as the device BITMAP
/// `written` laid them out when the bitmap joined the view, and how many
/// bytes each has.
fn own_rows(cpu: &Cpu, written: &[u8]) -> (Vec<Option<u32>>, usize) {
    let r16 = |at: usize| u16::from_le_bytes([written[at], written[at + 1]]) as u32;
    let (height, scan) = (r16(0x04), r16(0x06) * written[0x08].max(1) as u32);
    let rows = (0..height)
        .map(|r| row_address(cpu, written, r, scan))
        .collect();
    (rows, scan as usize)
}

/// GetBitmapBits and SetBitmapBits of the bitmap `handle`, if its bits
/// live in a view, go to its own bits (`own`), as many as it had when it
/// was made, whatever size the program gave the BITMAP since: real WfW
/// 3.11 gives and takes 4 bytes for a bitmap made 4 by 1 that the
/// program made 8 by 2. Gives the bits and the bytes a row has. None if
/// no view has the bits.
pub fn own_bits(cpu: &mut Cpu, handle: u32) -> Option<(Vec<u8>, usize)> {
    let b = own(cpu, handle)?;
    let (rows, scan) = own_rows(cpu, &b.written);
    let mut bits = Vec::with_capacity(rows.len() * scan);
    for at in rows {
        let row = at.and_then(|at| crate::win16::peek(cpu, at, scan));
        bits.extend(row.unwrap_or_else(|| vec![0; scan]));
    }
    Some((bits, scan))
}

/// How many bytes GetBitmapBits gives of the bitmap `handle`, if its
/// bits live in a view (`own_bits`), without pointing bmBits back: a
/// call that asks only for the size reads no bits. None if no view has
/// the bits.
pub fn own_size(cpu: &mut Cpu, handle: u32) -> Option<usize> {
    device(cpu, handle)?;
    let written = live_entry(cpu, handle)?.written;
    let r16 = |at: usize| u16::from_le_bytes([written[at], written[at + 1]]) as usize;
    Some(r16(0x04) * r16(0x06) * written[0x08].max(1) as usize)
}

/// SetBitmapBits' rows `bits` into the own bits of the bitmap `handle`,
/// which `own_bits` gave.
pub fn set_own_bits(cpu: &mut Cpu, handle: u32, bits: &[u8]) {
    let Some(b) = own(cpu, handle) else {
        return;
    };
    let (rows, scan) = own_rows(cpu, &b.written);
    for (at, row) in rows.into_iter().zip(bits.chunks(scan.max(1))) {
        if let Some(at) = at {
            crate::win16::poke(cpu, at, row);
        }
    }
}

/// The processes whose views the GDI32 bitmap of the process `pid`
/// belongs in, as `bitmaps_of` has them.
fn views_for(cpu: &Cpu, pid: u32) -> Vec<usize> {
    let processes = &cpu.bus.win32.processes;
    (0..processes.len())
        .filter(|&p| {
            let process = &processes[p];
            process.gdi_heap.segment != 0 && has_bitmaps_of(cpu, process.id, pid)
        })
        .collect()
}

/// GDI32 made the bitmap `handle` for the process `pid`, for 16-bit or
/// 32-bit code (`gdi32::add`): it joins the views it belongs in.
pub fn bitmap_added(cpu: &mut Cpu, handle: u32, pid: u32) {
    for p in views_for(cpu, pid) {
        let mut view = std::mem::take(&mut *cpu.bus.win32.processes[p].gdi_heap);
        add(cpu, &mut view, handle);
        put(cpu, p, view);
    }
}

/// GDI32 freed the bitmap `handle` (`gdi32::free`), whichever code
/// deleted it, or deselected it once deleted: it leaves every view, and
/// its handle table entry is a free one, as on real WfW 3.11, until
/// GDI32 gives the handle again.
pub fn bitmap_freed(cpu: &mut Cpu, handle: u32) {
    // The Win16 process's memory went with it (`process_ended`).
    let win16 = cpu.bus.win32.win16.pid;
    let memory = cpu.bus.win32.processes.iter().any(|p| p.id == win16);
    for p in 0..cpu.bus.win32.processes.len() {
        let view = &mut cpu.bus.win32.processes[p].gdi_heap;
        let Some(i) = view.bitmaps.iter().position(|b| b.handle as u32 == handle) else {
            continue;
        };
        let (b, segment) = (view.bitmaps.remove(i), view.segment);
        if !memory {
            continue;
        }
        if let Some(segment) = global::get(cpu, segment) {
            // A free handle of Windows 3.1's local heap: the next free
            // one (none here), and FFFFh.
            crate::win16::write_32(cpu, segment.base + b.handle as u32, FREE_HANDLE);
            let object = segment.base + b.object as u32;
            crate::win16::poke(cpu, object, &[0; OBJECT_SIZE as usize]);
        }
        global::free(cpu, b.block);
        if b.bits != 0 {
            global::free(cpu, b.bits);
        }
    }
}

/// The entries of the LDT of the blocks that the views are made of.
pub fn blocks(cpu: &Cpu) -> Vec<u16> {
    let views = cpu.bus.win32.processes.iter().map(|p| &p.gdi_heap);
    views
        .flat_map(|v| {
            let of_bitmaps = v.bitmaps.iter().flat_map(|b| [b.block, b.bits]);
            std::iter::once(v.segment).chain(of_bitmaps)
        })
        .filter(|&h| h != 0)
        .map(crate::win16::ldt::index)
        .collect()
}

/// The task `task` ended, and its blocks with it: a view they were goes,
/// and the task's hint with it. The bits of the bitmaps that live in it
/// go back to GDI32's bitmaps first.
pub fn task_ended(cpu: &mut Cpu, task: u16) {
    if task == 0 {
        return;
    }
    let ending = |v: &GdiHeapView| v.owner == task && v.segment != 0;
    let live: Vec<u32> = (cpu.bus.win32.processes.iter())
        .filter(|p| ending(&p.gdi_heap))
        .flat_map(|p| p.gdi_heap.bitmaps.iter().filter(|b| b.live))
        .map(|b| b.handle as u32)
        .collect();
    for &handle in &live {
        let target = crate::win32::gdi32::surface::Target::Bitmap(handle);
        let Some(rows) = crate::win32::gdi32::surface::Surface::load_all(cpu, target) else {
            continue;
        };
        if let Some(bitmap) = cpu.bus.win32.gdi.bitmap_mut(handle) {
            bitmap.bits = rows.data;
        }
    }
    for p in cpu.bus.win32.processes.iter_mut() {
        let view = &mut *p.gdi_heap;
        view.hinted.retain(|&t| t != task);
        if ending(view) {
            *view = GdiHeapView {
                hinted: std::mem::take(&mut view.hinted),
                ..GdiHeapView::default()
            };
        }
    }
    for handle in live {
        hand_over(cpu, handle);
    }
}

/// The view the bits of the bitmap `handle` lived in went: they live in
/// the first other view that has the bitmap, if one does, whose block
/// gets them from GDI32's bitmap, which `task_ended` put them in. Its
/// copy from when the bitmap joined it would be stale otherwise, and the
/// program reading bmBits there wouldn't see what GDI drew since.
fn hand_over(cpu: &mut Cpu, handle: u32) {
    let next = cpu.bus.win32.processes.iter().position(|p| {
        let bitmaps = &p.gdi_heap.bitmaps;
        let has = |b: &Viewed| b.handle as u32 == handle && b.block != 0;
        p.gdi_heap.segment != 0 && bitmaps.iter().any(has)
    });
    let Some(p) = next else {
        return;
    };
    let Some(old) = cpu.bus.win32.gdi.bitmap(handle) else {
        return;
    };
    let (old_stride, old_height) = (old.stride as usize, old.height);
    let bits = old.bits.clone();
    let view = &mut cpu.bus.win32.processes[p].gdi_heap;
    if let Some(b) = view.bitmaps.iter_mut().find(|b| b.handle as u32 == handle) {
        b.live = true;
    }
    // The size the new view's BITMAP says, which its rows have: GDI32's
    // rows are copied as far as both have them.
    refresh(cpu, handle);
    let Some((_, (_, height, stride))) = layout(cpu, handle) else {
        return;
    };
    let Some(rows) = rows(cpu, handle, 0, height) else {
        return;
    };
    let len = stride.min(old_stride);
    for (r, at) in rows.into_iter().enumerate().take(old_height.max(0) as usize) {
        let from = bits.get(r * old_stride..r * old_stride + len);
        if let (Some(at), Some(from)) = (at, from) {
            crate::win16::poke(cpu, at, from);
        }
    }
}
