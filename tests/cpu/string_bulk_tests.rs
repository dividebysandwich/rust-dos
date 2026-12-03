//! REP MOVS and REP STOS do the iterations that stay in plain RAM at once
//! (`instructions::string`, `Cpu::string_bulk`), REPE and REPNE CMPS and
//! SCAS skip those that go on to the next, and REP INSW and INSD of an IDE
//! hard disk's block go at once too. Each case here runs on a machine with
//! that and one without, in lockstep (tests/dyndiff): they must agree
//! after every batch, overlapping moves, the direction flag, page and
//! segment ends, faults part of the way and video memory included.

use crate::dyndiff;
use crate::pmrig;

use chrono::NaiveDate;
use dyndiff::lockstep_with;
use iced_x86::code_asm::*;
use pmrig::*;
use rust_dos::cpu::CoreMode;

const GP: u8 = 13;
const PF: u8 = 14;

/// Two rigs set up by `setup`, both on the interpreter, the first doing the
/// iterations one at a time, in protected mode at CODE.
fn pair(setup: impl Fn(&mut Rig)) -> (Rig, Rig) {
    rust_dos::hosttime::fix(NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 34, 56));
    let mut a = Rig::new();
    let mut b = Rig::new();
    a.cpu.string_bulk = false;
    for rig in [&mut a, &mut b] {
        rig.cpu.core = CoreMode::Normal;
        setup(rig);
        rig.enter_pm();
    }
    (a, b)
}

/// Run both in lockstep until they halt.
fn run(a: &mut Rig, b: &mut Rig) {
    lockstep_with(&mut a.cpu, &mut b.cpu, 400, 97, true, |_, _| {}).unwrap();
    let at = |rig: &Rig| rig.cpu.bus.read_8(rig.cpu.seg_cache(rust_dos::cpu::Seg::CS).base.wrapping_add(rig.cpu.eip()) as usize);
    assert_eq!(at(a), 0xF4, "no HLT");
}

/// Bytes the moves copy: none the same as its neighbours.
fn pattern(rig: &mut Rig, at: u32, len: u32) {
    let bytes: Vec<u8> = (0..len).map(|i| (i * 7 + i / 251 + 3) as u8).collect();
    rig.load(at, &bytes);
}

#[test]
fn moves_and_stores_in_ram_are_the_iterations_one_at_a_time() {
    let (mut a, mut b) = pair(|rig| {
        for at in [0x100000, 0x300000, 0x310000, 0x320000, 0x9F000] {
            pattern(rig, at, 0x3000);
        }
        let code = asm32(CODE, |a| {
            // Apart, across pages.
            a.cld()?;
            a.mov(esi, 0x100010u32)?;
            a.mov(edi, 0x200FF0u32)?;
            a.mov(ecx, 3000u32)?;
            a.rep().movsd()?;
            // Each element onto the next: the first byte over and over,
            // and dwords each read whole before they are written.
            a.mov(esi, 0x300000u32)?;
            a.mov(edi, 0x300001u32)?;
            a.mov(ecx, 5000u32)?;
            a.rep().movsb()?;
            a.mov(esi, 0x310000u32)?;
            a.mov(edi, 0x310001u32)?;
            a.mov(ecx, 2000u32)?;
            a.rep().movsd()?;
            // Down, each onto the one below, and apart.
            a.std()?;
            a.mov(esi, 0x321000u32)?;
            a.mov(edi, 0x320FFFu32)?;
            a.mov(ecx, 3000u32)?;
            a.rep().movsw()?;
            a.mov(esi, 0x322000u32)?;
            a.mov(edi, 0x400800u32)?;
            a.mov(ecx, 1500u32)?;
            a.rep().movsd()?;
            a.mov(edi, 0x331000u32)?;
            a.mov(ecx, 2500u32)?;
            a.mov(eax, 0xDEAD_BEEFu32)?;
            a.rep().stosd()?;
            // Up again, stores of each size across pages.
            a.cld()?;
            a.mov(edi, 0x340FFDu32)?;
            a.mov(ecx, 3000u32)?;
            a.mov(eax, 0x1234_5678u32)?;
            a.rep().stosw()?;
            a.mov(ecx, 9000u32)?;
            a.rep().stosb()?;
            // From RAM into the video memory, and out of it.
            a.mov(esi, 0x100000u32)?;
            a.mov(edi, 0x9FF80u32)?;
            a.mov(ecx, 0x40u32)?;
            a.rep().movsd()?;
            a.mov(esi, 0x9FFF0u32)?;
            a.mov(edi, 0x500000u32)?;
            a.mov(ecx, 0x20u32)?;
            a.rep().movsd()?;
            // Into the video memory chained (as mode 13h) and unchained
            // with two planes enabled (as mode X), moved and stored.
            a.mov(dx, 0x3C4u32)?;
            a.mov(ax, 0x0E04u32)?;
            a.out(dx, ax)?;
            a.mov(esi, 0x100100u32)?;
            a.mov(edi, 0xA1000u32)?;
            a.mov(ecx, 0x300u32)?;
            a.rep().movsd()?;
            a.mov(eax, 0x1357_9BDFu32)?;
            a.mov(ecx, 0x155u32)?;
            a.rep().stosw()?;
            a.mov(ax, 0x0604u32)?;
            a.out(dx, ax)?;
            a.mov(ax, 0x0A02u32)?;
            a.out(dx, ax)?;
            a.mov(esi, 0x100200u32)?;
            a.mov(edi, 0xA3000u32)?;
            a.mov(ecx, 0x201u32)?;
            a.rep().movsb()?;
            a.std()?;
            a.mov(ecx, 0x99u32)?;
            a.rep().stosd()?;
            a.cld()?;
            a.mov(ax, 0x0F02u32)?;
            a.out(dx, ax)?;
            a.mov(ax, 0x0204u32)?;
            a.out(dx, ax)?;
            // Within the video memory with write mode 1, where each write
            // stores the latches the read before it loaded.
            a.mov(dx, 0x3CEu32)?;
            a.mov(ax, 0x4105u32)?;
            a.out(dx, ax)?;
            a.mov(esi, 0xA0000u32)?;
            a.mov(edi, 0xA0100u32)?;
            a.mov(ecx, 0x180u32)?;
            a.rep().movsb()?;
            a.mov(ax, 0x4005u32)?;
            a.out(dx, ax)?;
            // 16-bit addressing, SI and DI wrapping around at 64 KB
            // (ADDR16 REP MOVSB, REP STOSW).
            a.mov(esi, 0x1234_FFF0u32)?;
            a.mov(edi, 0x5678_FFE0u32)?;
            a.mov(ecx, 0xABCD_0080u32)?;
            a.db(&[0x67, 0xF3, 0xA4])?;
            a.mov(edi, 0xFFF9u32)?;
            a.mov(ecx, 0x100u32)?;
            a.db(&[0x67, 0xF3, 0x66, 0xAB])?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    // The first byte over and over.
    assert_eq!(b.read32(0x300000 + 4000), u32::from_le_bytes([3; 4]));
}

#[test]
fn a_page_fault_part_of_the_way_leaves_the_iterations_before_it_done() {
    let (mut a, mut b) = pair(|rig| {
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x55 * 4, 0);
        rig.record(PF);
        pattern(rig, 0x53000, 0x1000);
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.cld()?;
            // Into the missing page from below.
            a.mov(esi, 0x53000u32)?;
            a.mov(edi, 0x54F00u32)?;
            a.mov(ecx, 0x200u32)?;
            a.rep().movsd()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    let (vector, _) = b.recorded();
    assert_eq!(vector, PF as u32);
    assert_eq!(b.cpu.cr2, 0x55000);
    // The dwords up to the page, moved.
    assert_eq!(b.read32(0x54FFC), b.read32(0x530FC));
}

#[test]
fn a_segment_limit_part_of_the_way_faults_where_it_is_reached() {
    let (mut a, mut b) = pair(|rig| {
        // ES: 8 KB at 60000h.
        rig.set_gdt(FREE, seg_desc(0x60000, 0x1FFF, DATA_R0, 0x4));
        rig.record(GP);
        let code = asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(es, ax)?;
            a.cld()?;
            a.mov(edi, 0x1F00u32)?;
            a.mov(ecx, 0x100u32)?;
            a.mov(eax, 0x5555_AAAAu32)?;
            a.rep().stosd()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    let (vector, _) = b.recorded();
    assert_eq!(vector, GP as u32);
    // The dwords up to the limit, stored.
    assert_eq!((b.read32(0x61F00), b.read32(0x61FFC), b.read32(0x62000)), (0x5555_AAAA, 0x5555_AAAA, 0));
}

#[test]
fn moves_and_stores_into_the_linear_frame_buffer_are_the_iterations_one_at_a_time() {
    // A DirectDraw blit's rows into a 640x480 16-bit VESA mode's frame
    // buffer at E0000000h, up and down, stores of each size, and a range
    // that starts before the display start and ends after it.
    const LFB: u32 = 0xE000_0000;
    let (mut a, mut b) = pair(|rig| {
        rig.cpu.set_ax(0x4F02);
        rig.cpu.set_reg16(iced_x86::Register::BX, 0x4111);
        rust_dos::interrupts::int10::handle(&mut rig.cpu);
        assert_eq!(rig.cpu.ax(), 0x004F, "no VESA mode");
        rig.cpu.bus.vbe.latched_start = 0x1202;
        rig.cpu.bus.vga.dirty = false;
        rig.cpu.bus.vga.dirty_y_min = u32::MAX;
        rig.cpu.bus.vga.dirty_y_max = 0;
        pattern(rig, 0x100000, 0x4000);
        let code = asm32(CODE, |a| {
            a.cld()?;
            for (src, dst, count) in [(0x100000u32, LFB + 0x2000, 320u32), (0x100010, LFB + 0x2F00, 700), (0x100400, LFB + 0x0E00, 0x200)] {
                a.mov(esi, src)?;
                a.mov(edi, dst)?;
                a.mov(ecx, count)?;
                a.rep().movsd()?;
            }
            a.mov(esi, 0x101001u32)?;
            a.mov(edi, LFB + 0x9003)?;
            a.mov(ecx, 3001u32)?;
            a.rep().movsb()?;
            a.std()?;
            a.mov(esi, 0x103FFCu32)?;
            a.mov(edi, LFB + 0x20FFC)?;
            a.mov(ecx, 2000u32)?;
            a.rep().movsd()?;
            a.mov(edi, LFB + 0x30FFE)?;
            a.mov(eax, 0x1234_5678u32)?;
            a.mov(ecx, 3000u32)?;
            a.rep().stosw()?;
            a.cld()?;
            a.mov(edi, LFB + 0x40001)?;
            a.mov(ecx, 5000u32)?;
            a.rep().stosd()?;
            a.mov(ecx, 777u32)?;
            a.rep().stosb()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    assert!(b.cpu.bus.vbe.vram[0x2000..0x2010].iter().any(|&x| x != 0));
    let shown = |rig: &Rig| {
        let v = &rig.cpu.bus.vga;
        (v.dirty, v.dirty_y_min, v.dirty_y_max, rig.cpu.bus.activity.video_bytes)
    };
    assert_eq!(shown(&a), shown(&b));
    assert!(shown(&b).0);
}

/// Mode 13h with the bus time of a GD5428 on the VLB at 52,800 cycles
/// (`bus::video_bus`).
fn mode_13h_on_the_vlb(rig: &mut Rig) {
    use rust_dos::bus::video_bus::Timings;
    use rust_dos::cpu::CpuModel;
    use rust_dos::video::adapter::Adapter;
    rig.cpu.set_ax(0x0013);
    rust_dos::interrupts::int10::handle(&mut rig.cpu);
    rig.cpu.bus.set_cycles_per_ms(52_800);
    rig.cpu.bus.set_video_timings(Timings::of(Adapter::Svga, CpuModel::I486));
}

#[test]
fn a_long_store_into_video_memory_stops_at_the_deadline_and_goes_on() {
    // Mode 13h's 64,000 bytes by REP STOSD take 7.68 ms of bus time,
    // about 405,500 counts. A batch of 10,000 ends with the store part of
    // the way, at the REP for the execution loop to come back to, where
    // the real CPU takes an interrupt; the batches after it finish it.
    // The recompiler leaves the REP to the handler, and stops there too.
    use rust_dos::exec::{NoHook, run_batch};
    for core in [CoreMode::Normal, CoreMode::Dynamic] {
        let mut rig = Rig::new();
        rig.cpu.core = core;
        mode_13h_on_the_vlb(&mut rig);
        let code = asm32(CODE, |a| {
            a.cld()?;
            a.mov(edi, 0xA0000u32)?;
            a.mov(eax, 0x0102_0304u32)?;
            a.mov(ecx, 16_000u32)?;
            a.rep().stosd()?;
            a.hlt()
        });
        rig.load(CODE, &code);
        rig.enter_pm();
        let stalled = rig.cpu.bus.clock.stalled;
        let end = rig.cpu.bus.clock.icount + 10_000;
        rig.cpu.bus.start_batch(end);
        run_batch(&mut rig.cpu, &mut NoHook, true);
        if core == CoreMode::Dynamic {
            assert!(rig.cpu.dynrec.stats().runs > 0, "no translated code ran");
        }
        let left = rig.cpu.ecx();
        assert!(left > 0 && left < 16_000, "{core:?}: {left} dwords left");
        let code_base = rig.cpu.seg_cache(rust_dos::cpu::Seg::CS).base;
        let at = code_base.wrapping_add(rig.cpu.eip()) as usize;
        assert_eq!(rig.cpu.bus.read_8(at), 0xF3, "{core:?}: not at the REP");
        // It stops after the dword whose bus time passes the deadline
        // (about 25 counts), and the dwords count an instruction each.
        let done = 16_000 - left;
        let over = rig.cpu.bus.clock.icount - end;
        assert!(over < 26 + done as u64, "{core:?}: {over} counts past the end");
        rig.run_batched_to_halt();
        assert_eq!(rig.cpu.ecx(), 0);
        assert_eq!(rig.cpu.edi(), 0xA0000 + 64_000);
        let charged = rig.cpu.bus.clock.stalled - stalled;
        assert!((405_000..406_000).contains(&charged), "{core:?}: {charged}");
    }
}

#[test]
fn moves_and_stores_through_video_memory_stop_where_the_iterations_one_at_a_time_do() {
    // With the card's bus time, a run of `bulk` through video memory ends
    // at the element that passes the deadline, as the iterations one at a
    // time stop after it: into mode 13h, out of it, both ways, short of a
    // page and across pages, with batches of 197 counts ending in each.
    let (mut a, mut b) = pair(|rig| {
        mode_13h_on_the_vlb(rig);
        pattern(rig, 0x100000, 0x10000);
        let code = asm32(CODE, |a| {
            a.cld()?;
            a.mov(edi, 0xA0000u32)?;
            a.mov(eax, 0x0102_0304u32)?;
            a.mov(ecx, 1001u32)?;
            a.rep().stosd()?;
            a.mov(esi, 0x100001u32)?;
            a.mov(edi, 0xA0003u32)?;
            a.mov(ecx, 3000u32)?;
            a.rep().movsw()?;
            a.mov(esi, 0xA0100u32)?;
            a.mov(edi, 0x200000u32)?;
            a.mov(ecx, 1500u32)?;
            a.rep().movsd()?;
            a.std()?;
            a.mov(esi, 0xAF000u32)?;
            a.mov(edi, 0xA7FFFu32)?;
            a.mov(ecx, 3000u32)?;
            a.rep().movsb()?;
            a.cld()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    lockstep_with(&mut a.cpu, &mut b.cpu, 3000, 197, true, |_, _| {}).unwrap();
    let at = |rig: &Rig| {
        let base = rig.cpu.seg_cache(rust_dos::cpu::Seg::CS).base;
        rig.cpu.bus.read_8(base.wrapping_add(rig.cpu.eip()) as usize)
    };
    assert_eq!(at(&b), 0xF4, "no HLT");
    assert_eq!(b.cpu.ecx(), 0);
    assert_eq!(b.read32(0x200000), b.read32(0xA0100));
}

#[test]
fn moves_and_stores_into_a_banked_vesa_window_are_the_iterations_one_at_a_time() {
    // A full-screen blit of a 640x480 256-colour VESA mode without a
    // linear frame buffer, through the 64 KB window at A0000h on bank 3
    // (Ascendancy's): up and down, stores of each size, a range that
    // runs off the window's end at AFFFFh, and the window read back.
    let (mut a, mut b) = pair(|rig| {
        rig.cpu.set_ax(0x4F02);
        rig.cpu.set_reg16(iced_x86::Register::BX, 0x101);
        rust_dos::interrupts::int10::handle(&mut rig.cpu);
        assert_eq!(rig.cpu.ax(), 0x004F, "no VESA mode");
        rig.cpu.set_ax(0x4F05);
        rig.cpu.set_reg16(iced_x86::Register::BX, 0);
        rig.cpu.set_reg16(iced_x86::Register::DX, 3);
        rust_dos::interrupts::int10::handle(&mut rig.cpu);
        assert_eq!(rig.cpu.ax(), 0x004F, "no bank");
        rig.cpu.bus.vga.dirty = false;
        rig.cpu.bus.vga.dirty_y_min = u32::MAX;
        rig.cpu.bus.vga.dirty_y_max = 0;
        pattern(rig, 0x100000, 0x8000);
        let code = asm32(CODE, |a| {
            a.cld()?;
            for (src, dst, count) in [
                (0x100000u32, 0xA0000u32, 0x1000u32),
                (0x100010, 0xA4FF0, 700),
                (0x100403, 0xA8FFE, 0x300),
            ] {
                a.mov(esi, src)?;
                a.mov(edi, dst)?;
                a.mov(ecx, count)?;
                a.rep().movsd()?;
            }
            a.mov(esi, 0x101001u32)?;
            a.mov(edi, 0xAC003u32)?;
            a.mov(ecx, 3001u32)?;
            a.rep().movsb()?;
            a.std()?;
            a.mov(esi, 0x107FFCu32)?;
            a.mov(edi, 0xAEFFCu32)?;
            a.mov(ecx, 2000u32)?;
            a.rep().movsd()?;
            a.mov(edi, 0xA6FFEu32)?;
            a.mov(eax, 0x1234_5678u32)?;
            a.mov(ecx, 3000u32)?;
            a.rep().stosw()?;
            a.cld()?;
            a.mov(edi, 0xAF801u32)?;
            a.mov(ecx, 0x205u32)?;
            a.rep().stosd()?;
            a.mov(ecx, 777u32)?;
            a.rep().stosb()?;
            // Out of the window again, into RAM.
            a.mov(esi, 0xA0FF0u32)?;
            a.mov(edi, 0x200000u32)?;
            a.mov(ecx, 0x400u32)?;
            a.rep().movsd()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    assert!(b.cpu.bus.vbe.vram[0x30000..0x30010].iter().any(|&x| x != 0));
    let shown = |rig: &Rig| {
        let v = &rig.cpu.bus.vga;
        (
            v.dirty,
            v.dirty_y_min,
            v.dirty_y_max,
            rig.cpu.bus.activity.video_bytes,
        )
    };
    assert_eq!(shown(&a), shown(&b));
    assert!(shown(&b).0);
}

/// Wait in the program until the primary IDE channel's disk isn't busy
/// and has data (DRQ).
fn wait_drq(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut wait = a.create_label();
    a.mov(dx, 0x1F7u32)?;
    a.set_label(&mut wait)?;
    a.in_(al, dx)?;
    a.test(al, 0x80)?;
    a.jnz(wait)?;
    a.test(al, 0x08)?;
    a.jz(wait)?;
    a.mov(dx, 0x1F0u32)
}

/// Set the primary master's task file to `count` sectors from `lba` and
/// give it `command`.
fn ide_command(a: &mut CodeAssembler, command: u8, lba: u8, count: u8) -> Result<(), IcedError> {
    for (port, value) in [
        (0x1F6u32, 0xE0u32),
        (0x1F2, count as u32),
        (0x1F3, lba as u32),
        (0x1F4, 0),
        (0x1F5, 0),
        (0x1F7, command as u32),
    ] {
        a.mov(dx, port)?;
        a.mov(al, value)?;
        a.out(dx, al)?;
    }
    Ok(())
}

#[test]
fn rep_ins_from_an_ide_disk_is_the_iterations_one_at_a_time() {
    use rust_dos::disk::{MountOptions, numbered_drive};
    use rust_dos::diskimage::Chs;
    use rust_dos::ide::{Ata, Channel, ChannelId, Device};
    const GEOMETRY: Chs = Chs {
        cylinders: 20,
        heads: 4,
        sectors: 17,
    };
    const SECTORS: usize = 20 * 4 * 17;
    let dir = std::path::PathBuf::from("target/test_string_bulk/ide");
    std::fs::create_dir_all(&dir).unwrap();
    let image = std::fs::canonicalize(&dir).unwrap().join("hdd.img");
    let byte = |i: usize| (i * 7 + i / 512 * 13 + i / 251) as u8;
    let bytes: Vec<u8> = (0..SECTORS * 512).map(byte).collect();
    std::fs::write(&image, bytes).unwrap();
    let (mut a, mut b) = pair(|rig| {
        let drive = numbered_drive(2);
        let opts = MountOptions {
            geometry: Some(GEOMETRY),
            ..Default::default()
        };
        rig.cpu.bus.mount_drive(drive, &image, opts, false).unwrap();
        let mut channel = Channel::new(ChannelId::Primary);
        channel.devices[0] = Some(Device::Ata(Ata::new(drive, GEOMETRY, SECTORS as u64)));
        rig.cpu.bus.ide[0] = Some(channel);
        let code = asm32(CODE, |a| {
            a.cld()?;
            // READ SECTORS, a sector at a time: whole, past its end into
            // the disk's status while it reads the next, and as dwords
            // across a page and past the last sector's end into nothing.
            ide_command(a, 0x20, 5, 3)?;
            wait_drq(a)?;
            a.mov(edi, 0x100000u32)?;
            a.mov(ecx, 256u32)?;
            a.rep().insw()?;
            wait_drq(a)?;
            a.mov(edi, 0x300000u32)?;
            a.mov(ecx, 300u32)?;
            a.rep().insw()?;
            wait_drq(a)?;
            a.mov(edi, 0x200F10u32)?;
            a.mov(ecx, 140u32)?;
            a.rep().insd()?;
            // SET MULTIPLE to 4 sectors, then READ MULTIPLE: a block into
            // the video memory, a block in two parts with one odd word, and
            // one down (DF).
            ide_command(a, 0xC6, 0, 4)?;
            a.mov(dx, 0x1F7u32)?;
            a.in_(al, dx)?;
            ide_command(a, 0xC4, 20, 12)?;
            wait_drq(a)?;
            a.mov(edi, 0x9FF00u32)?;
            a.mov(ecx, 1024u32)?;
            a.rep().insw()?;
            wait_drq(a)?;
            a.mov(edi, 0x400000u32)?;
            a.mov(ecx, 301u32)?;
            a.rep().insw()?;
            a.mov(ecx, 723u32)?;
            a.rep().insw()?;
            wait_drq(a)?;
            a.std()?;
            a.mov(edi, 0x500FFEu32)?;
            a.mov(ecx, 1024u32)?;
            a.rep().insw()?;
            a.cld()?;
            // 16-bit addressing, DI wrapping around at 64 KB.
            ide_command(a, 0x20, 40, 1)?;
            wait_drq(a)?;
            a.mov(edi, 0x6000_FF00u32)?;
            a.mov(ecx, 0x100u32)?;
            a.db(&[0x67, 0xF3, 0x66, 0x6D])?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    // Sector 5's first byte, the busy status read after sector 6, and the
    // last word of the block read in two parts.
    assert_eq!(b.cpu.bus.read_8(0x100000), byte(5 * 512));
    assert_eq!(b.read32(0x300000 + 512), 0x0080_0080);
    assert_ne!(b.read32(0x400000 + 2 * 1023), 0);
    // The 16 sectors moved count as disk I/O for `cycles=auto` either
    // way, and the reads while the disk was busy or done don't.
    let io = |rig: &Rig| rig.cpu.bus.activity.io_bytes;
    assert_eq!(io(&a), io(&b));
    assert_eq!(io(&b), 16 * 512);
}

/// Where `compared` keeps what each compare or scan left.
const OUT: u32 = 0x500000;

/// After a compare or scan: ECX, ESI, EDI and the flags into the next 16
/// bytes at EBX.
fn compared(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(dword_ptr(ebx), ecx)?;
    a.mov(dword_ptr(ebx + 4), esi)?;
    a.mov(dword_ptr(ebx + 8), edi)?;
    a.pushfd()?;
    a.pop(eax)?;
    a.mov(dword_ptr(ebx + 12), eax)?;
    a.add(ebx, 16)
}

#[test]
fn compares_and_scans_in_ram_are_the_iterations_one_at_a_time() {
    let (mut a, mut b) = pair(|rig| {
        pattern(rig, 0x100000, 0x3000);
        pattern(rig, 0x200000, 0x3000);
        // Differences: the 5th dword, a word across the first page's end,
        // a byte in the second page and the last byte.
        for at in [0x200010, 0x200FFF, 0x201801, 0x202FFF] {
            let x = rig.cpu.bus.read_8(at);
            rig.cpu.bus.write_8(at, !x);
        }
        let code = asm32(CODE, |a| {
            a.mov(ebx, OUT)?;
            a.cld()?;
            // REPE CMPS up: stopping at a difference, going on from it
            // across pages to the next ones, and running out where all
            // are the same or only the last one differs.
            for (src, count, size) in [
                (0x100000u32, 0x20u32, 4u8),
                (0x100014, 0x800, 4),
                (0x101000, 0x400, 2),
                (0x101802, 0x7FE, 1),
                (0x100100, 0x200, 1),
                (0x102F00, 0x80, 2),
                (0x102F00, 0x40, 4),
            ] {
                a.mov(esi, src)?;
                a.mov(edi, src + 0x100000)?;
                a.mov(ecx, count)?;
                match size {
                    1 => a.repe().cmpsb()?,
                    2 => a.repe().cmpsw()?,
                    _ => a.repe().cmpsd()?,
                }
                compared(a)?;
            }
            // REPNE CMPSB against zeros: up to the first zero byte.
            a.mov(esi, 0x100000u32)?;
            a.mov(edi, 0x400000u32)?;
            a.mov(ecx, 0x1000u32)?;
            a.repne().cmpsb()?;
            compared(a)?;
            // REPE SCAS over zeros, and REPNE SCAS for a value in the
            // pattern, of each size, up.
            for (value, count, size, repe) in [
                (0u32, 0x900u32, 4u8, true),
                (0, 0x900, 2, true),
                (0, 0x900, 1, true),
                (0x1A, 0x2000, 1, false),
                (0x0A03, 0x1000, 2, false),
                (0x1234_5678, 0x800, 4, false),
            ] {
                a.mov(edi, if repe { 0x400F00u32 } else { 0x100003 })?;
                a.mov(eax, value)?;
                a.mov(ecx, count)?;
                match (size, repe) {
                    (1, true) => a.repe().scasb()?,
                    (2, true) => a.repe().scasw()?,
                    (_, true) => a.repe().scasd()?,
                    (1, false) => a.repne().scasb()?,
                    (2, false) => a.repne().scasw()?,
                    _ => a.repne().scasd()?,
                }
                compared(a)?;
            }
            // Down: REPE CMPSD to the difference in the second page, and
            // REPNE SCASB over a page's start.
            a.std()?;
            a.mov(esi, 0x101FFCu32)?;
            a.mov(edi, 0x201FFCu32)?;
            a.mov(ecx, 0x500u32)?;
            a.repe().cmpsd()?;
            compared(a)?;
            a.mov(edi, 0x100F80u32)?;
            a.mov(eax, 0xFFu32)?;
            a.mov(ecx, 0x300u32)?;
            a.repne().scasb()?;
            compared(a)?;
            a.cld()?;
            // Into the video memory.
            a.mov(esi, 0x9FF00u32)?;
            a.mov(edi, 0xA0000u32)?;
            a.mov(ecx, 0x100u32)?;
            a.repe().cmpsd()?;
            compared(a)?;
            // 16-bit addressing, SI and DI wrapping around at 64 KB
            // (ADDR16 REPE CMPSD, REPE SCASW).
            a.mov(esi, 0x1234_FFF0u32)?;
            a.mov(edi, 0x5678_FFF0u32)?;
            a.mov(ecx, 0xABCD_0040u32)?;
            a.db(&[0x67, 0xF3, 0xA7])?;
            compared(a)?;
            a.mov(edi, 0xFFF8u32)?;
            a.mov(eax, 0u32)?;
            a.mov(ecx, 0x100u32)?;
            a.db(&[0x67, 0xF3, 0x66, 0xAF])?;
            compared(a)?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    // The first compare stopped after the 5th dword, with ZF clear.
    assert_eq!((b.read32(OUT), b.read32(OUT + 4)), (0x20 - 5, 0x100014));
    assert_eq!(b.read32(OUT + 12) & 0x40, 0);
}

#[test]
fn a_frame_diff_loop_on_the_recompiler_is_the_iterations_one_at_a_time() {
    // Alien Legacy's copy of what changed in a 320x200 frame: REPE CMPSD
    // of each row of the new frame (DS) with the last one (ES), each
    // dword that differs then copied into the last frame and the screen
    // (FS), at the same offsets. Twice: the second pass finds nothing.
    rust_dos::hosttime::fix(
        NaiveDate::from_ymd_opt(1995, 4, 11)
            .unwrap()
            .and_hms_opt(12, 34, 56),
    );
    let (mut a, mut b) = (Rig::new(), Rig::new());
    a.cpu.string_bulk = false;
    a.cpu.core = CoreMode::Normal;
    b.cpu.core = CoreMode::Dynamic;
    let (last, screen) = (FREE, FREE + 8);
    for rig in [&mut a, &mut b] {
        rig.set_gdt(last, seg_desc(0x20000, 0xFFFFF, DATA_R0, G32));
        rig.set_gdt(screen, seg_desc(0x40000, 0xFFFFF, DATA_R0, G32));
        pattern(rig, 0x100000, 320 * 200);
        pattern(rig, 0x120000, 320 * 200);
        for i in (0..320 * 200).step_by(37 * 4 + 1) {
            let x = rig.cpu.bus.read_8(0x120000 + i);
            rig.cpu.bus.write_8(0x120000 + i, x ^ 0x5A);
        }
        let code = asm32(CODE, |a| {
            let (mut pass, mut row, mut diff) =
                (a.create_label(), a.create_label(), a.create_label());
            a.mov(ax, last as u32)?;
            a.mov(es, ax)?;
            a.mov(ax, screen as u32)?;
            a.mov(fs, ax)?;
            a.cld()?;
            a.mov(ebp, 80u32)?;
            a.xor(ebx, ebx)?;
            a.push(2u32)?;
            a.set_label(&mut pass)?;
            a.mov(esi, 0x100000u32)?;
            a.mov(edi, esi)?;
            a.mov(edx, 200u32)?;
            a.set_label(&mut row)?;
            a.mov(ecx, ebp)?;
            a.set_label(&mut diff)?;
            a.repe().cmpsd()?;
            a.mov(eax, dword_ptr(esi - 4))?;
            a.mov(dword_ptr(esi - 4).es(), eax)?;
            a.mov(dword_ptr(esi - 4).fs(), eax)?;
            a.cmp(ecx, 0)?;
            a.jne(diff)?;
            a.add(esi, ebx)?;
            a.add(edi, ebx)?;
            a.dec(edx)?;
            a.jnz(row)?;
            a.dec(dword_ptr(esp))?;
            a.jnz(pass)?;
            a.hlt()
        });
        rig.load(CODE, &code);
        rig.enter_pm();
    }
    lockstep_with(&mut a.cpu, &mut b.cpu, 4000, 997, true, |_, _| {}).unwrap();
    // The last frame is the new one, and the screen has the dwords that
    // differed (and each row's last).
    assert_eq!(
        b.read32(0x120000 + 37 * 4 * 3),
        b.read32(0x100000 + 37 * 4 * 3)
    );
    assert_eq!(b.read32(0x140000 + 37 * 4), b.read32(0x100000 + 37 * 4));
    assert_eq!(b.read32(0x140000 + 316), b.read32(0x100000 + 316));
    assert_eq!(b.read32(0x140000 + 8), 0);
}

#[test]
fn a_scan_into_a_segment_limit_faults_where_it_is_reached() {
    let (mut a, mut b) = pair(|rig| {
        // ES: 8 KB of zeros at 60000h.
        rig.set_gdt(FREE, seg_desc(0x60000, 0x1FFF, DATA_R0, 0x4));
        rig.record(GP);
        let code = asm32(CODE, |a| {
            a.mov(ax, FREE as u32)?;
            a.mov(es, ax)?;
            a.cld()?;
            a.mov(edi, 0x1F00u32)?;
            a.mov(ecx, 0x100u32)?;
            a.xor(eax, eax)?;
            a.repe().scasd()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    let (vector, _) = b.recorded();
    assert_eq!(vector, GP as u32);
}

#[test]
fn a_paged_compare_reads_the_mapped_pages_and_faults_at_a_missing_one() {
    let (mut a, mut b) = pair(|rig| {
        // 54000h mapped to 58000h, 55000h missing.
        let (dir, table) = (0x80000u32, 0x81000u32);
        rig.write32(dir, table | 3);
        for i in 0..1024u32 {
            rig.write32(table + 4 * i, (i << 12) | 3);
        }
        rig.write32(table + 0x54 * 4, 0x58000 | 3);
        rig.write32(table + 0x55 * 4, 0);
        rig.record(PF);
        pattern(rig, 0x53000, 0x1000);
        pattern(rig, 0x58000, 0x1000);
        let code = asm32(CODE, |a| {
            a.mov(eax, dir)?;
            a.mov(cr3, eax)?;
            a.mov(eax, cr0)?;
            a.or(eax, 0x8000_0000u32)?;
            a.mov(cr0, eax)?;
            a.cld()?;
            // The same bytes in both pages, then into the missing one.
            a.mov(esi, 0x53000u32)?;
            a.mov(edi, 0x54000u32)?;
            a.mov(ecx, 0x500u32)?;
            a.repe().cmpsd()?;
            a.hlt()
        });
        rig.load(CODE, &code);
    });
    run(&mut a, &mut b);
    let (vector, _) = b.recorded();
    assert_eq!(vector, PF as u32);
    assert_eq!(b.cpu.cr2, 0x55000);
}
