//! Tests of the surfaces whose pixels are in a block of the process heap
//! with a range of its own (`alloc_heap`): which surfaces they are, what
//! can be read after them, and that all of their memory goes back.

use super::*;
use crate::exec::{NoHook, run_batch};
use crate::win32::comctl32::call_builtin;
use crate::win32::ddraw::Object;
use crate::win32::ddraw::directdraw::{DDSCL_NORMAL, DirectDraw};
use crate::win32::with_process;
use rust_dos_pe::{self as pe, Builder};

const BASE: u32 = 0x40_0000;
const PLAIN: u32 = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
/// How far into the range its block has to itself a surface's pixels are.
const RANGE: u32 = 0x2008;
/// VirtualFree's type for a whole region.
const MEM_RELEASE: u32 = 0x8000;

/// A machine in a Win32 program that only spins, its memory reached as a
/// call of the program's reaches it, and a DirectDraw object.
fn machine(test: &str) -> (Box<Cpu>, u32) {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let code = b.section(".text", &[0xEB, 0xFE], flags);
    b.entry(code);
    let dir = crate::test_dir::path(&format!("ddraw-heap-{test}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("T.EXE"), b.build()).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(Default::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && cpu.eip() == BASE + code {
            enter(&mut cpu);
            let dd = super::super::add_object(
                &mut cpu,
                Object {
                    ddraw: Some(DirectDraw {
                        initialized: true,
                        level: DDSCL_NORMAL,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
            return (cpu, dd);
        }
    }
    panic!("the program didn't start, at {:X}", cpu.eip());
}

/// Reach memory through the program's page tables, as a call does.
fn enter(cpu: &mut Cpu) {
    cpu.bus.guest_paging = Some(cpu.guest_paging(true));
}

/// A surface's description, of `bits` a pixel.
fn desc(caps: u32, width: u32, height: u32, bits: u32) -> Desc {
    Desc {
        flags: DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT,
        width,
        height,
        format: rgb_format(bits),
        caps: [caps, 0, 0, 0],
        ..Default::default()
    }
}

/// A plain system memory surface a program asks CreateSurface for.
fn plain(cpu: &mut Cpu, dd: u32, width: u32, height: u32, bits: u32) -> u32 {
    let desc = desc(PLAIN, width, height, bits);
    make_for(cpu, dd, 1, DDSCL_NORMAL, &desc, true).unwrap()[0]
}

/// Where the surface's pixels are, and how many bytes they take.
fn pixels(cpu: &mut Cpu, id: u32) -> (u32, u32) {
    let s = state(cpu).surface(id).unwrap();
    assert_eq!(s.memory, MEM_SYSTEM);
    (s.bits, s.size())
}

/// The size of the process heap's block at `at`, if it is one.
fn block_size(cpu: &mut Cpu, at: u32) -> Option<u32> {
    with_process(cpu, |p, _| p.heap.size(at))
}

/// The length of the reserved region that starts at `at`, if one does.
fn region_len(cpu: &mut Cpu, at: u32) -> Option<u32> {
    with_process(cpu, |p, _| {
        p.memory.region(at).filter(|r| r.start == at).map(|r| r.len)
    })
}

/// How many regions the process has reserved, and the pages that can
/// still be committed.
fn room(cpu: &mut Cpu) -> (usize, u32) {
    let regions = with_process(cpu, |p, _| p.memory.regions().len());
    (regions, cpu.bus.win32.pool.as_ref().unwrap().commit_room())
}

/// A plain surface is in a block of the process heap of its size and 8
/// bytes, 8 bytes in, and all of it goes back with the surface.
#[test]
fn a_plain_surface_is_a_heap_block_that_goes_back_whole() {
    let (mut cpu, dd) = machine("plain");
    const SIZES: [(u32, u32); 3] = [(640, 480), (16, 16), (33, 17)];
    for (width, height) in SIZES {
        let id = plain(&mut cpu, dd, width, height, 16);
        let (bits, size) = pixels(&mut cpu, id);
        assert_eq!(bits & 0xFFFF, RANGE);
        assert_eq!(block_size(&mut cpu, bits - 8), Some(size + 8));
        assert!(region_len(&mut cpu, bits - RANGE).is_some());
        assert!(
            cpu.bus.guest_probe(bits, size as usize, true),
            "{width}x{height}"
        );
        super::super::destroy(&mut cpu, id);
        assert_eq!(block_size(&mut cpu, bits - 8), None);
        assert_eq!(region_len(&mut cpu, bits - RANGE), None);
        assert!(!cpu.bus.guest_probe(bits, 1, false), "{width}x{height}");
        // The read failed at the released surface's first byte. Taking
        // the fault it left lets the next surface's memory be reached.
        assert_eq!(cpu.bus.guest_fault.take().map(|(at, _)| at), Some(bits));
    }
    let id = plain(&mut cpu, dd, 640, 480, 16);
    let (bits, size) = pixels(&mut cpu, id);
    assert_eq!(size, 614_400);
    assert_eq!(block_size(&mut cpu, bits - 8), Some(614_408));
    loses_no_more_than_with_its_own_pages("plain", |cpu, dd, heap| {
        for (width, height) in SIZES {
            let id = created(cpu, dd, heap, width, height, 16);
            super::super::destroy(cpu, id);
        }
    });
}

/// Give the desktop `bits` a pixel: a surface in system memory that is
/// neither plain nor a texture takes the desktop's format alone, as on
/// Windows 98 SE.
fn desktop_of(cpu: &mut Cpu, bits: u32) {
    use crate::config::DesktopDepth;
    cpu.bus.win32.desktop_depth = match bits {
        8 => DesktopDepth::Palette,
        16 => DesktopDepth::HighColor,
        _ => DesktopDepth::TrueColor32,
    };
}

/// A plain system memory surface: with `heap`, one a program asks
/// CreateSurface for, and without, one with pages of its own.
fn created(cpu: &mut Cpu, dd: u32, heap: bool, width: u32, height: u32, bits: u32) -> u32 {
    desktop_of(cpu, bits);
    let desc = desc(PLAIN, width, height, bits);
    make_for(cpu, dd, 1, DDSCL_NORMAL, &desc, heap).unwrap()[0]
}

/// `steps` done twice on a machine that has done nothing else, with
/// surfaces in the heap or not: what its memory held before, after the
/// first time and after the second.
fn cost(test: &str, heap: bool, steps: &dyn Fn(&mut Cpu, u32, bool)) -> [Held; 3] {
    let (mut cpu, dd) = machine(test);
    let before = held(&mut cpu);
    steps(&mut cpu, dd, heap);
    let once = held(&mut cpu);
    steps(&mut cpu, dd, heap);
    [before, once, held(&mut cpu)]
}

/// `steps`, which make surfaces (`created`) in the heap or not, as they are
/// told, and release them, lose no more pages with the surfaces' pixels in
/// the heap than with pages of their own: the regions are back, the pages
/// not given back are as many in both once the page tables added are taken
/// off (the heap's surfaces can span more addresses), and doing the steps
/// again loses no page and adds no page table. Each kind has a machine of
/// its own.
fn loses_no_more_than_with_its_own_pages(test: &str, steps: impl Fn(&mut Cpu, u32, bool)) {
    let kinds = [("heap", true), ("pages", false)];
    let costs = kinds.map(|(kind, heap)| cost(&format!("{test}-cost-{kind}"), heap, &steps));
    for ((kind, _), cost) in kinds.iter().zip(&costs) {
        for (i, held) in cost.iter().enumerate() {
            eprintln!("{test} {kind} {i}: {held:?}");
        }
    }
    let other = costs.map(|[before, once, _]| {
        let tables = once.all_tables as i64 - before.all_tables as i64;
        before.room as i64 - once.room as i64 - tables
    });
    eprintln!("{test}: pages lost that aren't page tables: {other:?}");
    for ((kind, _), [before, once, again]) in kinds.iter().zip(&costs) {
        assert_eq!(once.regions, before.regions, "{test} {kind}");
        assert_eq!(again.regions, before.regions, "{test} {kind}");
        assert_eq!(again.room, once.room, "{test} {kind}: the second time");
        assert_eq!(
            again.all_tables, once.all_tables,
            "{test} {kind}: the second time"
        );
    }
    assert_eq!(other[0], other[1], "{test}");
}

/// The 16 bytes after a surface's pixels can be read and are zero,
/// wherever in a page the pixels end, at a page's end too.
#[test]
fn the_bytes_after_a_surface_can_be_read() {
    let (mut cpu, dd) = machine("ends");
    let mut ends = std::collections::BTreeSet::new();
    for width in (2024..=2050).chain([1020, 1024]) {
        let id = plain(&mut cpu, dd, width, 1, 16);
        let (bits, size) = pixels(&mut cpu, id);
        let end = bits + size;
        ends.insert(end & 0xFFF);
        assert!(cpu.bus.guest_probe(end - 2, 4, false), "end {end:X}");
        let mut after = [0xFF; 16];
        cpu.bus.guest_read_bytes(end, &mut after);
        assert_eq!(after, [0; 16], "end {end:X}");
        super::super::destroy(&mut cpu, id);
    }
    for at in [0, 0xFF8, 0xFF0, 0xFE8, 0xFE0, 0x800] {
        assert!(ends.contains(&at), "no surface ended at {at:X}: {ends:X?}");
    }
}

/// A program can write the row in front of a surface's pixels, as it
/// mostly can on Windows 98 SE, where the surface's block is among the
/// heap's others (fixtures/probe-ddraw-surface-range). Metal Gear Solid's
/// software renderer does for a line that comes in at the top of the
/// picture.
#[test]
fn the_row_in_front_of_a_surface_can_be_written() {
    let (mut cpu, dd) = machine("front");
    for (width, height, bits) in [(320, 240, 16), (16, 16, 8), (2048, 4, 32)] {
        let id = plain(&mut cpu, dd, width, height, bits);
        let pitch = width * bits / 8;
        let (at, size) = pixels(&mut cpu, id);
        assert!(cpu.bus.guest_probe(at - pitch, pitch as usize, true));
        let row = vec![0x5A; pitch as usize];
        cpu.bus.guest_write_bytes(at - pitch, &row);
        let mut picture = vec![0xFF; size as usize];
        cpu.bus.guest_read_bytes(at, &mut picture);
        assert!(picture.iter().all(|&b| b == 0), "{width}x{height}");
        super::super::destroy(&mut cpu, id);
        assert_eq!(region_len(&mut cpu, at - RANGE), None);
    }
}

/// Every surface in system memory that a program makes is in a block of
/// the process heap, each level of a mipmap too, as on Windows 98 SE
/// (fixtures/probe-ddraw-surface-range), and the row after its last one
/// can be read, also where the pixels end with a page and a row is as
/// long as one. M.I.A.: Missing in Action reads that row of a 64x64
/// texture while it loads a mission, and ended with a page fault when
/// textures had pages of their own.
#[test]
fn a_programs_system_memory_surfaces_are_heap_blocks() {
    const MIPMAP: u32 = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
    let (mut cpu, dd) = machine("kinds");
    let dxt1 = Format {
        flags: DDPF_FOURCC,
        fourcc: u32::from_le_bytes(*b"DXT1"),
        ..Default::default()
    };
    let z16 = Format {
        flags: DDPF_ZBUFFER,
        bits: 16,
        g: 0xFFFF,
        ..Default::default()
    };
    let rgb = rgb_format(16);
    let kinds = [
        ("a texture", DDSCAPS_TEXTURE, 0, rgb, 64),
        ("a large texture", DDSCAPS_TEXTURE, 0, rgb_format(32), 1024),
        ("a mipmap", MIPMAP, 4, rgb, 64),
        ("a compressed texture", DDSCAPS_TEXTURE, 0, dxt1, 64),
        ("a Z buffer", DDSCAPS_ZBUFFER, 0, z16, 320),
        (
            "a render target",
            DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE,
            0,
            rgb,
            320,
        ),
        ("system memory alone", 0, 0, rgb, 64),
    ];
    for (what, caps, levels, format, side) in kinds {
        desktop_of(&mut cpu, 16);
        let mut desc = desc(caps | DDSCAPS_SYSTEMMEMORY, side, side, 16);
        desc.format = format;
        if levels > 0 {
            desc.flags |= DDSD_MIPMAPCOUNT;
            desc.mipmaps = levels;
        }
        let ids = make_for(&mut cpu, dd, 4, DDSCL_NORMAL, &desc, true).unwrap();
        assert_eq!(ids.len() as u32, levels.max(1), "{what}");
        let mut blocks = Vec::new();
        for &id in &ids {
            let (bits, size) = pixels(&mut cpu, id);
            assert_eq!(block_size(&mut cpu, bits - 8), Some(size + 8), "{what}");
            // A compressed surface's pitch is the size of all its blocks,
            // so its row is one of blocks.
            let s = state(&mut cpu).surface(id).unwrap();
            let row = match dxt_format(&s.format) {
                Some(dxt) => dxt.row_bytes(s.width),
                None => s.pitch as usize,
            };
            assert!(
                cpu.bus.guest_probe(bits + size, row, false),
                "{what}: the row after the last"
            );
            blocks.push(bits);
        }
        super::super::destroy(&mut cpu, ids[0]);
        for bits in blocks {
            assert_eq!(block_size(&mut cpu, bits - 8), None, "{what}");
            assert_eq!(region_len(&mut cpu, bits - RANGE), None, "{what}");
        }
    }
}

/// Other surfaces in system memory have pages of their own, as the
/// surfaces of an older state do, and those are freed as pages.
#[test]
fn other_surfaces_have_pages_of_their_own() {
    let (mut cpu, dd) = machine("others");
    let check = |cpu: &mut Cpu, id: u32, what: &str| {
        let before = with_process(cpu, |p, _| p.heap.clone());
        let (bits, _) = pixels(cpu, id);
        assert_eq!(bits & 0xFFFF, 0, "{what}");
        assert_eq!(block_size(cpu, bits), None, "{what}");
        assert_eq!(block_size(cpu, bits.wrapping_sub(8)), None, "{what}");
        assert!(region_len(cpu, bits).is_some(), "{what}");
        super::super::destroy(cpu, id);
        assert_eq!(region_len(cpu, bits), None, "{what}");
        let after = with_process(cpu, |p, _| p.heap.clone());
        assert_eq!(format!("{after:?}"), format!("{before:?}"), "{what}");
    };
    // The same caps, but no program asked CreateSurface for it, as
    // Direct3D 8's image surfaces, and as an older state's surfaces.
    let same = desc(PLAIN, 640, 480, 16);
    let id = make(&mut cpu, dd, 1, DDSCL_NORMAL, &same).unwrap()[0];
    check(&mut cpu, id, "make");
    let texture = desc(DDSCAPS_SYSTEMMEMORY | DDSCAPS_TEXTURE, 64, 64, 16);
    let id = make(&mut cpu, dd, 1, DDSCL_NORMAL, &texture).unwrap()[0];
    check(&mut cpu, id, "make, a texture");
    // The 3dfx device's.
    super::super::directdraw::ddraw(&mut cpu, dd).unwrap().card = true;
    let id = plain(&mut cpu, dd, 64, 48, 16);
    check(&mut cpu, id, "the 3dfx device's");
}

/// A duplicate keeps the block until the last surface goes.
#[test]
fn a_duplicate_keeps_the_block_until_the_last_surface_goes() {
    let (mut cpu, dd) = machine("duplicate");
    let id = plain(&mut cpu, dd, 64, 48, 16);
    let (bits, size) = pixels(&mut cpu, id);
    let out = crate::win32::kernel32::alloc_pages(&mut cpu, 4).unwrap();
    let this = super::super::iface(&mut cpu, dd, super::super::vtable_for_version(1));
    let src = super::super::iface(&mut cpu, id, vtable_of(1));
    assert_eq!(duplicate_surface(&mut cpu, &[this, src, out]), Some(DD_OK));
    let copy = cpu.bus.guest_read_32(out);
    let (_, copy) = surface_of(&mut cpu, copy).unwrap();
    assert_eq!(pixels(&mut cpu, copy), (bits, size));
    super::super::destroy(&mut cpu, id);
    assert_eq!(block_size(&mut cpu, bits - 8), Some(size + 8));
    assert!(cpu.bus.guest_probe(bits, size as usize, true));
    super::super::destroy(&mut cpu, copy);
    assert_eq!(block_size(&mut cpu, bits - 8), None);
    assert_eq!(region_len(&mut cpu, bits - RANGE), None);
    crate::win32::kernel32::free_pages(&mut cpu, out);
    loses_no_more_than_with_its_own_pages("duplicate", |cpu, dd, heap| {
        let id = created(cpu, dd, heap, 64, 48, 16);
        let out = crate::win32::kernel32::alloc_pages(cpu, 4).unwrap();
        let this = super::super::iface(cpu, dd, super::super::vtable_for_version(1));
        let src = super::super::iface(cpu, id, vtable_of(1));
        assert_eq!(duplicate_surface(cpu, &[this, src, out]), Some(DD_OK));
        let copy = cpu.bus.guest_read_32(out);
        let (_, copy) = surface_of(cpu, copy).unwrap();
        super::super::destroy(cpu, id);
        super::super::destroy(cpu, copy);
        crate::win32::kernel32::free_pages(cpu, out);
    });
}

/// The heap's own calls leave a surface's block where it is, and the
/// functions that move a block they can't resize fail on it: none gives
/// a copy of it, which would be a second block.
#[test]
fn the_heaps_calls_leave_a_surfaces_block() {
    const IN_PLACE_ONLY: u32 = 0x10;
    const MOVEABLE: u32 = 2;
    let (mut cpu, dd) = machine("heap-calls");
    let id = plain(&mut cpu, dd, 64, 48, 16);
    let (bits, size) = pixels(&mut cpu, id);
    let block = bits - 8;
    let heap = with_process(&mut cpu, |p, _| p.heap.base);
    let before = with_process(&mut cpu, |p, _| format!("{:?}", p.heap));
    // Each call, and the last error the heap's own functions leave:
    // ERROR_INVALID_PARAMETER, for the moving HeapReAlloc too, which
    // so can't raise the exception for want of memory. IMalloc's
    // Realloc is CoTaskMemRealloc's with the interface in front.
    const K: &str = "KERNEL32.DLL";
    const INVALID_PARAMETER: Option<u32> = Some(87);
    let in_place: &[u32] = &[heap, IN_PLACE_ONLY, block, 16];
    let global: &[u32] = &[block, 2 * size, MOVEABLE];
    let calls: [(&str, &str, &[u32], Option<u32>); 8] = [
        (K, "HeapFree", &[heap, 0, block], INVALID_PARAMETER),
        (K, "HeapReAlloc", &[heap, 0, block, 16], INVALID_PARAMETER),
        (
            K,
            "HeapReAlloc",
            &[heap, 0, block, 2 * size],
            INVALID_PARAMETER,
        ),
        (K, "HeapReAlloc", in_place, INVALID_PARAMETER),
        (K, "GlobalReAlloc", global, None),
        (K, "LocalReAlloc", &[block, 16, MOVEABLE], None),
        ("OLE32.DLL", "CoTaskMemRealloc", &[block, 2 * size], None),
        ("OLE32.DLL", "IMalloc_Realloc", &[0, block, 2 * size], None),
    ];
    for (dll, name, args, error) in calls {
        call_builtin(&mut cpu, K, "SetLastError", &[0]);
        let result = call_builtin(&mut cpu, dll, name, args);
        assert_eq!(result, Some(0), "{name} {args:X?}");
        if error.is_some() {
            let last = call_builtin(&mut cpu, K, "GetLastError", &[]);
            assert_eq!(last, error, "{name} {args:X?}");
        }
        let after = with_process(&mut cpu, |p, _| format!("{:?}", p.heap));
        assert_eq!(after, before, "{name} {args:X?}");
    }
    let (freed, resized) = with_process(&mut cpu, |p, bus| {
        (
            p.heap.free(&p.memory, bus, block),
            p.heap.resize_in_place(&mut p.memory, bus, block, 16),
        )
    });
    assert!(!freed && !resized);
    assert_eq!(block_size(&mut cpu, block), Some(size + 8));
    assert!(cpu.bus.guest_probe(bits, size as usize, true));
}

/// A program that releases a surface's region with VirtualFree takes
/// the heap's block with it: the next surface of that size gets the
/// address, as it does when surfaces have pages of their own, and the
/// first surface's release leaves the second's memory alone.
#[test]
fn virtual_free_takes_a_surfaces_block_with_its_region() {
    let (mut cpu, dd) = machine("virtual-free");
    let first = plain(&mut cpu, dd, 64, 48, 16);
    let (bits, size) = pixels(&mut cpu, first);
    let block = bits - 8;
    let args = [bits - RANGE, 0, MEM_RELEASE];
    let freed = call_builtin(&mut cpu, "KERNEL32.DLL", "VirtualFree", &args);
    assert_eq!(freed, Some(1));
    assert_eq!(block_size(&mut cpu, block), None);
    assert_eq!(region_len(&mut cpu, bits - RANGE), None);
    // Without the block gone, the heap refuses the region and
    // CreateSurface fails for want of memory.
    let second = plain(&mut cpu, dd, 64, 48, 16);
    assert_eq!(pixels(&mut cpu, second), (bits, size));
    assert_eq!(block_size(&mut cpu, block), Some(size + 8));
    super::super::destroy(&mut cpu, first);
    assert_eq!(block_size(&mut cpu, block), Some(size + 8));
    assert!(region_len(&mut cpu, bits - RANGE).is_some());
    assert!(cpu.bus.guest_probe(bits, size as usize, true));
    super::super::destroy(&mut cpu, second);
    assert_eq!(block_size(&mut cpu, block), None);
    assert_eq!(region_len(&mut cpu, bits - RANGE), None);
}

/// A surface whose region the program has released frees nothing else
/// when it goes: another surface keeps its block and its pixels.
#[test]
fn a_surface_whose_region_is_gone_frees_nothing_else() {
    let (mut cpu, dd) = machine("region-gone");
    let other = plain(&mut cpu, dd, 64, 48, 16);
    let gone = plain(&mut cpu, dd, 32, 32, 8);
    let (other_bits, other_size) = pixels(&mut cpu, other);
    let (bits, _) = pixels(&mut cpu, gone);
    let regions = room(&mut cpu).0;
    let args = [bits - RANGE, 0, MEM_RELEASE];
    let freed = call_builtin(&mut cpu, "KERNEL32.DLL", "VirtualFree", &args);
    assert_eq!(freed, Some(1));
    assert_eq!(room(&mut cpu).0, regions - 1);
    super::super::destroy(&mut cpu, gone);
    assert_eq!(room(&mut cpu).0, regions - 1);
    assert_eq!(block_size(&mut cpu, bits - 8), None);
    assert_eq!(block_size(&mut cpu, other_bits - 8), Some(other_size + 8));
    assert!(region_len(&mut cpu, other_bits - RANGE).is_some());
    assert!(cpu.bus.guest_probe(other_bits, other_size as usize, true));
}

/// A saved state keeps the block and its range.
#[test]
fn a_saved_state_keeps_the_block() {
    let (mut cpu, dd) = machine("saved");
    let id = plain(&mut cpu, dd, 64, 48, 16);
    let (bits, size) = pixels(&mut cpu, id);
    let data = crate::savestate::machine::save(&cpu);
    super::super::destroy(&mut cpu, id);
    assert_eq!(block_size(&mut cpu, bits - 8), None);
    crate::savestate::machine::load(&mut cpu, &data).unwrap();
    enter(&mut cpu);
    assert_eq!(block_size(&mut cpu, bits - 8), Some(size + 8));
    let freed = with_process(&mut cpu, |p, bus| p.heap.free(&p.memory, bus, bits - 8));
    assert!(!freed);
    super::super::destroy(&mut cpu, id);
    assert_eq!(block_size(&mut cpu, bits - 8), None);
    assert_eq!(region_len(&mut cpu, bits - RANGE), None);
    loses_no_more_than_with_its_own_pages("saved", |cpu, dd, heap| {
        let id = created(cpu, dd, heap, 64, 48, 16);
        let data = crate::savestate::machine::save(cpu);
        super::super::destroy(cpu, id);
        crate::savestate::machine::load(cpu, &data).unwrap();
        enter(cpu);
        super::super::destroy(cpu, id);
    });
}

/// What many small surfaces reserve. One whose size is a multiple of 64 KB
/// reserves three pages more than its pixels alone would, for the bytes in
/// front of the block, its 8 bytes and the bytes after it. Since regions
/// start at multiples of 64 KB, the next one is 64 KB further on.
#[test]
fn small_surfaces_reserve_a_region_each() {
    let (mut cpu, dd) = machine("small");
    let before = room(&mut cpu);
    let mut made = Vec::new();
    for (width, height, len) in [(256, 256, 77_824), (64, 64, 16_384)] {
        for _ in 0..100 {
            let id = plain(&mut cpu, dd, width, height, 8);
            let (bits, size) = pixels(&mut cpu, id);
            assert_eq!(size, width * height);
            assert_eq!(region_len(&mut cpu, bits - RANGE), Some(len));
            made.push(id);
        }
    }
    assert_eq!(room(&mut cpu).0, before.0 + 200);
    for id in made {
        super::super::destroy(&mut cpu, id);
    }
    assert_eq!(room(&mut cpu).0, before.0);
    loses_no_more_than_with_its_own_pages("small", |cpu, dd, heap| {
        let mut made = Vec::new();
        for (width, height) in [(256, 256), (64, 64)] {
            for _ in 0..100 {
                made.push(created(cpu, dd, heap, width, height, 8));
            }
        }
        for id in made {
            super::super::destroy(cpu, id);
        }
    });
}

/// How many page tables the running process has for its private arena
/// (4 MB to 2 GB), counted in its page directory.
fn page_tables(cpu: &mut Cpu) -> u32 {
    let cr3 = with_process(cpu, |p, _| p.memory.cr3);
    (1..512u32)
        .filter(|i| cpu.bus.read_32((cr3 + 4 * i) as usize) & crate::win32::memory::PRESENT != 0)
        .count() as u32
}

/// What a machine's memory holds at one moment: the process's regions,
/// the pages that can be committed, the pool's pages left, the page
/// file's pages in use, the physical pages that may go out to it, and
/// the page tables of the private arena and of the whole directory.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    regions: usize,
    room: u32,
    pool: u32,
    file_used: u32,
    pageable: usize,
    tables: u32,
    all_tables: u32,
}

fn held(cpu: &mut Cpu) -> Held {
    let (regions, room) = room(cpu);
    let cr3 = with_process(cpu, |p, _| p.memory.cr3);
    let all_tables = (0..1024u32)
        .filter(|i| cpu.bus.read_32((cr3 + 4 * i) as usize) & crate::win32::memory::PRESENT != 0)
        .count() as u32;
    let file = crate::win32::memory::page_file_status(&cpu.bus).unwrap();
    Held {
        regions,
        room,
        pool: cpu.bus.win32.pool.as_ref().unwrap().available() / 4096,
        file_used: file.used,
        pageable: file.pageable,
        tables: page_tables(cpu),
        all_tables,
    }
}

/// Three rounds of plain surfaces of `sizes` made by CreateSurface
/// itself, through an IDirectDraw interface, or without `heap` by
/// `created`, with pages of their own, and released through their own
/// interfaces, on a machine of its own: what the memory held before
/// the first round, and with the surfaces and after their release in
/// each round, where the first surface's pixels were in each round,
/// what went wrong, and how many 4 MB stretches with no page table
/// before round 1 that round's surfaces and interfaces used. Nothing
/// here stops the test.
fn created_rounds(
    test: &str,
    heap: bool,
    sizes: &[(u32, u32, u32)],
) -> (Vec<Held>, Vec<u32>, Vec<String>, u32) {
    let (mut cpu, dd) = machine(test);
    let mut wrong = Vec::new();
    let mut stretches = std::collections::BTreeSet::new();
    let this = super::super::iface(&mut cpu, dd, super::super::vtable_for_version(1));
    super::super::add_ref(&mut cpu, this);
    // The description, and after it where CreateSurface puts the
    // interface.
    let at = with_process(&mut cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, 128)).unwrap_or(0);
    if this == 0 || at == 0 {
        wrong.push(format!("no interface or no block: {this:X} {at:X}"));
        return (Vec::new(), Vec::new(), wrong, 0);
    }
    let cr3 = with_process(&mut cpu, |p, _| p.memory.cr3);
    let had_table: Vec<bool> = (0..1024u32)
        .map(|i| cpu.bus.read_32((cr3 + 4 * i) as usize) & crate::win32::memory::PRESENT != 0)
        .collect();
    let mut seen = vec![held(&mut cpu)];
    let mut first = Vec::new();
    for round in 1..=3 {
        let mut made = Vec::new();
        for &(width, height, bits) in sizes {
            if !heap {
                let id = created(&mut cpu, dd, false, width, height, bits);
                let iface = super::super::iface(&mut cpu, id, vtable_of(1));
                super::super::add_ref(&mut cpu, iface);
                made.push(iface);
                continue;
            }
            desktop_of(&mut cpu, bits);
            desc(PLAIN, width, height, bits).write(&mut cpu, at, 108);
            let hr = create_surface(&mut cpu, &[this, at, at + 112, 0]);
            if hr != Some(DD_OK) {
                wrong.push(format!("round {round}: CreateSurface gave {hr:X?}"));
                continue;
            }
            made.push(cpu.bus.guest_read_32(at + 112));
        }
        let id = made.first().and_then(|&i| super::super::this(&mut cpu, i));
        first.push(id.map_or(0, |(_, id)| pixels(&mut cpu, id).0));
        if round == 1 {
            // The stretches this round's addresses are in: each
            // interface's block, and each surface's committed bytes (with
            // a heap block, `RANGE` bytes before the pixels and 16 after).
            for &iface in &made {
                stretches.insert(iface >> 22);
                let Some((_, id)) = super::super::this(&mut cpu, iface) else {
                    continue;
                };
                let (bits, size) = pixels(&mut cpu, id);
                let (start, len) = if heap {
                    (bits - RANGE, size + RANGE + 16)
                } else {
                    (bits, size)
                };
                stretches.extend(start >> 22..=(start + len - 1) >> 22);
            }
        }
        seen.push(held(&mut cpu));
        for iface in made {
            let refs = super::super::release(&mut cpu, iface);
            if refs != 0 {
                wrong.push(format!("round {round}: Release gave {refs}"));
            }
        }
        seen.push(held(&mut cpu));
    }
    let new = stretches
        .iter()
        .filter(|&&s| !had_table[s as usize])
        .count() as u32;
    (seen, first, wrong, new)
}

/// Surfaces with their pixels in the heap, made by CreateSurface itself
/// through an interface, lose no more pages than the same sizes with
/// pages of their own, both released through their own interfaces. Its
/// counts start after the machine has an IDirectDraw interface and a heap
/// block. In the first round the pages not given back are as many in both
/// once the page tables added are taken off, those tables are the new 4 MB
/// stretches the round's addresses used, and rounds 2 and 3 lose no page
/// and add no table.
#[test]
fn heap_surfaces_lose_no_more_pages_than_surfaces_with_their_own() {
    let one = [(640, 480, 16)];
    let small: Vec<(u32, u32, u32)> = std::iter::repeat_n((256, 256, 8), 100)
        .chain(std::iter::repeat_n((64, 64, 8), 100))
        .collect();
    let cases = [
        ("diag-heap-one", true, &one[..]),
        ("diag-pages-one", false, &one[..]),
        ("diag-heap-small", true, &small[..]),
        ("diag-pages-small", false, &small[..]),
    ];
    let results: Vec<_> = cases
        .iter()
        .map(|&(test, heap, sizes)| created_rounds(test, heap, sizes))
        .collect();
    for ((test, _, _), (seen, first, wrong, new)) in cases.iter().zip(&results) {
        for (i, held) in seen.iter().enumerate() {
            eprintln!("{test} {i}: {held:?}");
        }
        eprintln!("{test} first pixels: {first:X?}");
        eprintln!("{test} new 4 MB stretches used in round 1: {new}");
        eprintln!("{test} wrong: {wrong:?}");
    }
    // Everything is printed. Now the checks.
    let mut other = Vec::new();
    for ((test, heap, _), (seen, first, wrong, new)) in cases.iter().zip(&results) {
        assert!(wrong.is_empty(), "{test}: {wrong:?}");
        assert_eq!(seen.len(), 7, "{test}");
        let low = if *heap { RANGE } else { 0 };
        assert!(first.iter().all(|at| at & 0xFFFF == low), "{test}");
        // The regions are back after every round.
        for round in 1..=3 {
            assert_eq!(
                seen[2 * round].regions,
                seen[0].regions,
                "{test} round {round}"
            );
        }
        // Rounds 2 and 3 lose nothing and add no page table.
        assert_eq!(seen[4].room, seen[2].room, "{test}: round 2");
        assert_eq!(seen[6].room, seen[2].room, "{test}: round 3");
        for (i, held) in seen.iter().enumerate().skip(2) {
            assert_eq!(held.all_tables, seen[1].all_tables, "{test}: tables at {i}");
        }
        // The page tables round 1 added are the new 4 MB stretches its
        // addresses used.
        let tables = seen[1].all_tables - seen[0].all_tables;
        assert_eq!(tables, *new, "{test}: tables added and new stretches");
        other.push((seen[0].room - seen[2].room) as i64 - tables as i64);
    }
    eprintln!("pages lost in round 1 that aren't page tables: {other:?}");
    // Page tables apart, the first round loses as many pages as the
    // control's.
    assert_eq!(other[0], other[1], "one surface");
    assert_eq!(other[2], other[3], "200 surfaces");
}
