//! The built-in virtual-8086 monitor (v86mon.rs) and its VCPI (vcpi.rs):
//! with expanded memory on, DOS runs in virtual-8086 mode as under EMM386,
//! programs see CR0.PE set, interrupts and exceptions reach the real-mode
//! vector table, privileged instructions are emulated or stop the
//! program, and a VCPI client switches to protected mode and back.

use crate::pmrig::{asm16, asm32, seg_desc, sys_desc};
use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, CpuState, Seg};
use std::path::PathBuf;

/// Where the tests' code and data are: CODE_SEG:0000 and DATA_SEG:0000.
const CODE_SEG: u16 = 0x1000;
const DATA_SEG: u16 = 0x2000;
const DATA: u32 = 0x20000;
const STACK_SEG: u16 = 0x0700;

/// A machine at the prompt, DOS's mode as expanded memory (`ems`) has it,
/// with no hardware interrupts.
fn machine(ems: bool) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    rust_dos::ems::set_enabled(&mut cpu.bus, ems);
    cpu.load_shell();
    cpu.bus.io_write(0x21, 0xFF);
    cpu.bus.io_write(0xA1, 0xFF);
    cpu
}

/// Run the 16-bit code `f` at CODE_SEG:0000, DS the data, up to a HLT
/// (or the end of the program).
fn run(cpu: &mut Cpu, f: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>) {
    let code = asm16(0, f);
    cpu.bus.load_bytes((CODE_SEG as usize) << 4, &code);
    cpu.set_cs(CODE_SEG);
    cpu.set_ip(0);
    cpu.set_ds(DATA_SEG);
    cpu.set_es(DATA_SEG);
    cpu.set_ss(STACK_SEG);
    cpu.set_sp(0x1000);
    for _ in 0..100_000 {
        // (Linear is physical: the VCPI client maps the first megabyte
        // where it is.)
        let at = cpu.seg_cache(Seg::CS).base.wrapping_add(cpu.eip()) as usize;
        if cpu.state != CpuState::Running || cpu.bus.read_8(at) == 0xF4 {
            return;
        }
        cpu.step();
    }
    panic!("no HLT: CS:IP {:04X}:{:04X}", cpu.cs(), cpu.ip());
}

fn read16(cpu: &Cpu, offset: u32) -> u16 {
    cpu.bus.read_16((DATA + offset) as usize)
}

fn read32(cpu: &Cpu, offset: u32) -> u32 {
    cpu.bus.read_32((DATA + offset) as usize)
}

/// MOV EAX,CR0 and SMSW at the prompt's level: with EMS, DOS runs in
/// virtual-8086 mode, where the monitor gives its CR0 (PE and PG set) and
/// SMSW shows PE; without, real mode shows PE clear. Ultima Underworld's
/// installer looks for a memory manager so.
#[test]
fn cr0_shows_protected_mode_with_ems_only() {
    for ems in [false, true] {
        let mut cpu = machine(ems);
        assert_eq!(cpu.v86(), ems);
        run(&mut cpu, |a| {
            a.mov(eax, cr0)?;
            a.mov(dword_ptr(0), eax)?;
            a.smsw(ax)?;
            a.mov(word_ptr(4), ax)?;
            a.hlt()
        });
        // HLT, which the monitor emulates for a program at level 3.
        let ip = cpu.ip();
        cpu.step();
        assert_eq!(cpu.ip(), ip + 1, "past HLT (EMS {ems})");
        assert_ne!(cpu.state, CpuState::RebootShell);
        let (got, msw) = (read32(&cpu, 0), read16(&cpu, 4));
        assert_eq!(got & 1 != 0, ems, "CR0 {got:08X} with EMS {ems}");
        assert_eq!(msw & 1 != 0, ems, "MSW {msw:04X} with EMS {ems}");
        if ems {
            assert_eq!(got & 0x8000_0000, 0x8000_0000, "paging, as EMM386 has it");
            assert!(cpu.v86(), "still in virtual-8086 mode");
        }
    }
}

/// INT n, an exception and the flags under the monitor: the handlers in
/// the real-mode vector table run with the frames real mode gives them,
/// and IOPL stays 3.
#[test]
fn interrupts_and_exceptions_reach_the_vector_table() {
    let mut cpu = machine(true);
    // INT 60h's handler counts and keeps the flags it was called with;
    // the divide error's skips the 2-byte DIV.
    let handler60 = asm16(0x100, |a| {
        a.push(bp)?;
        a.mov(bp, sp)?;
        a.mov(ax, word_ptr(bp + 6))?;
        a.mov(word_ptr(0x12).ds(), ax)?;
        a.inc(byte_ptr(0x10).ds())?;
        a.pop(bp)?;
        a.iret()
    });
    let handler0 = asm16(0x200, |a| {
        a.push(bp)?;
        a.mov(bp, sp)?;
        a.add(word_ptr(bp + 2), 2)?;
        a.inc(byte_ptr(0x11).ds())?;
        a.pop(bp)?;
        a.iret()
    });
    cpu.bus.load_bytes(0x30100, &handler60);
    cpu.bus.load_bytes(0x30200, &handler0);
    cpu.bus.write_32(0x60 * 4, 0x3000_0100);
    cpu.bus.write_32(0, 0x3000_0200);
    run(&mut cpu, |a| {
        a.sti()?;
        a.int(0x60)?;
        a.xor(bl, bl)?;
        a.mov(ax, 1)?;
        a.div(bl)?;
        a.pushf()?;
        a.pop(ax)?;
        a.mov(word_ptr(0x14), ax)?;
        a.hlt()
    });
    assert!(cpu.v86());
    assert_eq!(cpu.bus.read_8(0x20010), 1, "INT 60h's handler ran once");
    assert_eq!(
        cpu.bus.read_8(0x20011),
        1,
        "the divide error's handler ran once"
    );
    // The INT's frame has the caller's flags: IF on, IOPL 3.
    assert_eq!(read16(&cpu, 0x12) & 0x3200, 0x3200);
    assert_eq!(read16(&cpu, 0x14) & 0x3000, 0x3000, "IOPL stays 3");
}

/// LGDT, as a program that switches to protected mode itself runs it,
/// stops the program under the monitor, as EMM386 does.
#[test]
fn a_privileged_instruction_ends_the_program() {
    let mut cpu = machine(true);
    run(&mut cpu, |a| {
        a.lgdt(ptr(0x40))?;
        a.mov(byte_ptr(0x10), 1)?;
        a.hlt()
    });
    assert_eq!(cpu.state, CpuState::RebootShell);
    assert_eq!(cpu.bus.read_8(0x20010), 0, "the program went no further");
}

/// The client's tables, in DATA_SEG.
const GDT: u32 = 0x100;
const GDTR: u32 = 0x300;
const IDTR: u32 = 0x308;
const SWITCH: u32 = 0x200;
const ENTRY: u32 = 0x24;
const TSS: u32 = 0x400;
/// The page directory and table 0, page-aligned.
const PAGE_DIR: u32 = 0x31000;
const PAGE_TABLE: u32 = 0x30000;
/// The protected-mode part, linear.
const PM_CODE: u32 = 0x12000;
const FLAT_CODE: u16 = 0x08;
const FLAT_DATA: u16 = 0x10;
const VCPI_CODE: u16 = 0x18;
const CLIENT_TSS: u16 = 0x30;

/// A VCPI client: finds the interface, gets its page table and
/// descriptors, switches to its protected mode with paging, writes there,
/// and comes back to virtual-8086 mode through the entry point, as DOS
/// extenders without a DPMI host do.
#[test]
fn a_vcpi_client_switches_to_protected_mode_and_back() {
    let mut cpu = machine(true);
    let a20 = cpu.bus.a20();
    let gdt = DATA + GDT;
    let write_desc =
        |cpu: &mut Cpu, sel: u16, d: u64| cpu.bus.write_32((gdt + sel as u32) as usize, d as u32);
    let write_hi = |cpu: &mut Cpu, sel: u16, d: u64| {
        cpu.bus
            .write_32((gdt + sel as u32 + 4) as usize, (d >> 32) as u32)
    };
    for (sel, d) in [
        (FLAT_CODE, seg_desc(0, 0xFFFFF, 0x9A, 0xC)),
        (FLAT_DATA, seg_desc(0, 0xFFFFF, 0x92, 0xC)),
        (CLIENT_TSS, sys_desc(DATA + TSS, 0x67, 0x9, 0)),
    ] {
        write_desc(&mut cpu, sel, d);
        write_hi(&mut cpu, sel, d);
    }
    cpu.bus.write_16((DATA + GDTR) as usize, 0x37);
    cpu.bus.write_32((DATA + GDTR + 2) as usize, gdt);
    cpu.bus.write_16((DATA + IDTR) as usize, 0);
    cpu.bus.write_32((DATA + IDTR + 2) as usize, 0);
    cpu.bus.write_32(PAGE_DIR as usize, PAGE_TABLE | 7);
    let s = (DATA + SWITCH) as usize;
    cpu.bus.write_32(s, PAGE_DIR);
    cpu.bus.write_32(s + 4, DATA + GDTR);
    cpu.bus.write_32(s + 8, DATA + IDTR);
    cpu.bus.write_16(s + 0x0C, 0);
    cpu.bus.write_16(s + 0x0E, CLIENT_TSS);
    cpu.bus.write_32(s + 0x10, PM_CODE);
    cpu.bus.write_16(s + 0x14, FLAT_CODE);
    cpu.bus.write_16((DATA + ENTRY + 4) as usize, VCPI_CODE);

    // Back in virtual-8086 mode at CODE_SEG:0100h.
    let back = asm16(0x100, |a| {
        a.mov(ax, DATA_SEG as u32)?;
        a.mov(ds, ax)?;
        a.mov(byte_ptr(0x30), 1)?;
        a.hlt()
    });
    cpu.bus
        .load_bytes(((CODE_SEG as usize) << 4) + 0x100, &back);
    let pm = asm32(PM_CODE, |a| {
        a.mov(ebx, esp)?;
        a.mov(ax, FLAT_DATA as u32)?;
        a.mov(ds, ax)?;
        a.mov(es, ax)?;
        a.mov(ss, ax)?;
        a.mov(esp, 0x9000)?;
        a.mov(dword_ptr(DATA + 0x40), 0x1234_5678)?;
        a.mov(dword_ptr(DATA + 0x44), ebx)?;
        // The frame for the switch back: GS, FS, DS, ES, SS, ESP, EFLAGS,
        // CS, EIP, under the far call's return address.
        for seg in [DATA_SEG, DATA_SEG, DATA_SEG, DATA_SEG, STACK_SEG] {
            a.push(seg as u32)?;
        }
        a.push(0x0F00u32)?;
        a.push(0u32)?;
        a.push(CODE_SEG as u32)?;
        a.push(0x100u32)?;
        a.mov(ax, 0xDE0C)?;
        a.call(fword_ptr(DATA + ENTRY))
    });
    cpu.bus.load_bytes(PM_CODE as usize, &pm);

    run(&mut cpu, |a| {
        a.mov(ax, 0xDE00)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0x20), ah)?;
        a.mov(word_ptr(0x22), bx)?;
        a.mov(ax, PAGE_TABLE >> 4)?;
        a.mov(es, ax)?;
        a.xor(di, di)?;
        a.mov(si, GDT + VCPI_CODE as u32)?;
        a.mov(ax, 0xDE01)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0x21), ah)?;
        a.mov(dword_ptr(ENTRY), ebx)?;
        a.mov(word_ptr(0x2C), di)?;
        a.cli()?;
        a.mov(esi, DATA + SWITCH)?;
        a.mov(ax, 0xDE0C)?;
        a.int(0x67)?;
        // Not reached: the switch doesn't return.
        a.mov(byte_ptr(0x31), 1)?;
        a.hlt()
    });

    assert_eq!(cpu.bus.read_8(0x20020), 0, "VCPI is there");
    assert_eq!(read16(&cpu, 0x22), 0x0100, "VCPI 1.0");
    assert_eq!(cpu.bus.read_8(0x20021), 0);
    assert_eq!(
        read16(&cpu, 0x2C),
        0x110 * 4,
        "DI past the first megabyte and the HMA"
    );
    assert_eq!(
        cpu.bus.read_32(PAGE_TABLE as usize + 5 * 4) & !0xFFF,
        0x5000
    );
    assert_eq!(
        read32(&cpu, 0x40),
        0x1234_5678,
        "the protected-mode part ran"
    );
    // CWSDPMI loads only SP into a 32-bit stack segment after the switch.
    assert_eq!(read32(&cpu, 0x44) >> 16, 0, "ESP's upper half is zero");
    assert_eq!(cpu.bus.read_8(0x20031), 0);
    assert_eq!(cpu.bus.read_8(0x20030), 1, "back in virtual-8086 mode");
    assert!(cpu.v86());
    assert_eq!(
        (cpu.cs(), cpu.ss(), cpu.sp()),
        (CODE_SEG, STACK_SEG, 0x0F00)
    );
    assert_eq!(cpu.bus.a20(), a20, "DOS's A20 gate back");
    assert_eq!(cpu.cr0 & 0x8000_0000, 0, "the monitor's paging");
}

/// VCPI's 4 KB pages come from expanded memory's pool and go back.
#[test]
fn vcpi_pages_are_allocated_and_freed() {
    let mut cpu = machine(true);
    run(&mut cpu, |a| {
        a.mov(ax, 0xDE03)?;
        a.int(0x67)?;
        a.mov(dword_ptr(0), edx)?;
        a.mov(ax, 0xDE04)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0x10), ah)?;
        a.mov(dword_ptr(4), edx)?;
        a.mov(ax, 0xDE03)?;
        a.int(0x67)?;
        a.mov(dword_ptr(8), edx)?;
        a.mov(edx, dword_ptr(4))?;
        a.mov(ax, 0xDE05)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0x11), ah)?;
        a.mov(ax, 0xDE05)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0x12), ah)?;
        a.hlt()
    });
    let (free, page, after) = (read32(&cpu, 0), read32(&cpu, 4), read32(&cpu, 8));
    assert_eq!(cpu.bus.read_8(0x20010), 0);
    assert!(page >= 0x11_0000 && page & 0xFFF == 0, "{page:X}");
    assert_eq!(after, free - 1);
    assert_eq!(cpu.bus.read_8(0x20011), 0, "freed");
    assert_eq!(cpu.bus.read_8(0x20012), 0x8A, "not allocated any more");
}

/// A VCPI client that moves the master PIC's vectors tells the monitor
/// so (DE0Bh), and an IRQ that comes at the new vector while DOS runs is
/// reflected to the BIOS's vector, as EMM386 does: IRQ 3, at 53h, reaches
/// the handler INT 0Bh has, and none is installed at 53h.
#[test]
fn an_irq_at_moved_vectors_reaches_the_bios_vector() {
    let mut cpu = machine(true);
    let handler = asm16(0x100, |a| {
        a.inc(byte_ptr(0x10).ds())?;
        a.mov(al, 0x20)?;
        a.out(0x20, al)?;
        a.iret()
    });
    cpu.bus.load_bytes(0x30100, &handler);
    cpu.bus.write_32(0x0B * 4, 0x3000_0100);
    run(&mut cpu, |a| {
        a.mov(ax, 0xDE0B)?;
        a.mov(bx, 0x50)?;
        a.mov(cx, 0x70)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0x11), ah)?;
        // ICW1 to ICW4: the master's vectors from 50h; then only IRQ 3
        // unmasked.
        for (port, value) in [
            (0x20, 0x11),
            (0x21, 0x50),
            (0x21, 0x04),
            (0x21, 0x01),
            (0x21, 0xF7),
        ] {
            a.mov(al, value)?;
            a.out(port, al)?;
        }
        a.sti()?;
        a.hlt()
    });
    assert_eq!(cpu.bus.read_8(0x20011), 0, "DE0Bh");
    assert_eq!(cpu.bus.pic.vector(3), 0x53);
    cpu.bus.pic.raise(3);
    cpu.bus.refresh_irq();
    for _ in 0..10 {
        cpu.step();
    }
    assert!(cpu.v86());
    assert_eq!(cpu.bus.read_8(0x20010), 1, "INT 0Bh's handler ran once");
}

/// Freed VCPI pages go back to the memory EMS and XMS allocate from:
/// Phar Lap's 286|DOS-Extender allocates the pages there are and frees
/// most of them as it starts (Ultima VIII).
#[test]
fn freed_vcpi_pages_go_back_to_the_pool() {
    let mut cpu = machine(true);
    run(&mut cpu, |a| {
        // The free EMS pages before, after five VCPI pages (two 16 KB
        // pages) and after freeing them.
        a.mov(ah, 0x42)?;
        a.int(0x67)?;
        a.mov(word_ptr(0), bx)?;
        a.mov(si, 0x10)?;
        a.mov(cx, 5)?;
        let mut more = a.create_label();
        a.set_label(&mut more)?;
        a.mov(ax, 0xDE04)?;
        a.int(0x67)?;
        a.mov(dword_ptr(si), edx)?;
        a.add(si, 4)?;
        a.loop_(more)?;
        a.mov(ah, 0x42)?;
        a.int(0x67)?;
        a.mov(word_ptr(2), bx)?;
        // Free them last first: after four, the second 16 KB page is
        // back and the first still holds one page in use.
        a.mov(si, 0x20)?;
        a.mov(cx, 5)?;
        let mut free = a.create_label();
        a.set_label(&mut free)?;
        a.mov(edx, dword_ptr(si))?;
        a.mov(ax, 0xDE05)?;
        a.int(0x67)?;
        a.sub(si, 4)?;
        a.cmp(cx, 2)?;
        let mut on = a.create_label();
        a.jne(on)?;
        a.mov(ah, 0x42)?;
        a.int(0x67)?;
        a.mov(word_ptr(6), bx)?;
        a.mov(ax, 0xDE03)?;
        a.int(0x67)?;
        a.mov(dword_ptr(12), edx)?;
        a.set_label(&mut on)?;
        a.loop_(free)?;
        a.mov(ah, 0x42)?;
        a.int(0x67)?;
        a.mov(word_ptr(4), bx)?;
        a.mov(ax, 0xDE03)?;
        a.int(0x67)?;
        a.mov(dword_ptr(8), edx)?;
        a.hlt()
    });
    let (before, taken, freed) = (read16(&cpu, 0), read16(&cpu, 2), read16(&cpu, 4));
    assert_eq!(taken, before - 2);
    assert_eq!(read16(&cpu, 6), before - 1, "one 16 KB page still in use");
    assert_eq!(
        read32(&cpu, 12),
        (before as u32 - 1) * 4 + 3,
        "DE03h counts the pool and the three spare pages of the one in use"
    );
    assert_eq!(freed, before, "the 16 KB pages are back in the pool");
    assert_eq!(read32(&cpu, 8), before as u32 * 4, "and DE03h counts them once");
}

/// In real mode (EMS off, or a state saved before the monitor), VCPI
/// isn't there.
#[test]
fn vcpi_is_absent_in_real_mode() {
    let mut cpu = machine(true);
    rust_dos::v86mon::leave(&mut cpu);
    run(&mut cpu, |a| {
        a.mov(ax, 0xDE00)?;
        a.int(0x67)?;
        a.mov(byte_ptr(0), ah)?;
        a.hlt()
    });
    assert_eq!(cpu.bus.read_8(0x20000), 0x84);
}

/// Turning EMS off at the prompt goes back to real mode, and on again
/// under the monitor.
#[test]
fn ems_at_the_prompt_switches_the_mode() {
    let mut cpu = machine(true);
    assert!(cpu.v86());
    cpu.set_upper_memory(false, true).unwrap();
    assert!(!cpu.pe());
    cpu.set_upper_memory(true, true).unwrap();
    assert!(cpu.v86());
}

/// Windows' 386 enhanced mode startup broadcast (INT 2Fh AX=1605h, DX 0,
/// DI 030Bh) as HWiNFO for DOS sends it, finding SMSW's PE set: under the
/// monitor CX stays 0 and DS:SI points at the switch EMM386 hands out,
/// which AX=0000h turns to real mode and AX=0001h back to virtual-8086
/// mode, CF clear each time. The registers come back.
#[test]
fn windows_init_broadcast_gets_the_switch_to_real_mode() {
    let mut cpu = machine(true);
    run(&mut cpu, |a| {
        a.push(ds)?;
        a.mov(ax, 0x1605)?;
        a.xor(bx, bx)?;
        a.xor(cx, cx)?;
        a.mov(ds, bx)?;
        a.mov(es, bx)?;
        a.xor(dx, dx)?;
        a.xor(si, si)?;
        a.mov(di, 0x030B)?;
        a.int(0x2F)?;
        a.mov(ax, ds)?;
        a.pop(ds)?;
        a.mov(word_ptr(0), cx)?;
        a.mov(word_ptr(2), si)?;
        a.mov(word_ptr(4), ax)?;
        // Off: real mode.
        a.cli()?;
        a.mov(ebp, 0x1234_5678)?;
        a.xor(ax, ax)?;
        a.call(dword_ptr(2))?;
        a.setc(byte_ptr(6))?;
        a.smsw(word_ptr(8))?;
        a.mov(dword_ptr(0x18), ebp)?;
        // And on again.
        a.mov(ax, 1)?;
        a.call(dword_ptr(2))?;
        a.setc(byte_ptr(10))?;
        a.smsw(word_ptr(12))?;
        a.mov(ax, 0x1606)?;
        a.xor(dx, dx)?;
        a.int(0x2F)?;
        a.hlt()
    });
    assert_ne!(cpu.state, CpuState::RebootShell);
    assert_eq!(read16(&cpu, 0), 0, "CX 0: Windows may start");
    assert_eq!(read32(&cpu, 2), 0xF000_4050, "DS:SI points at the switch");
    assert_eq!(cpu.bus.read_8(0x20006), 0, "AX=0000h: CF clear");
    assert_eq!(read16(&cpu, 8) & 1, 0, "real mode: PE clear");
    assert_eq!(read32(&cpu, 0x18), 0x1234_5678, "EBP as it was");
    assert_eq!(cpu.bus.read_8(0x2000A), 0, "AX=0001h: CF clear");
    assert_eq!(read16(&cpu, 12) & 1, 1, "virtual-8086 mode: PE set");
    assert!(cpu.v86(), "under the monitor again");
}

/// Without EMS DOS runs in real mode with no memory manager, and the
/// broadcast leaves DS:SI 0000h:0000h, as plain DOS does.
#[test]
fn windows_init_broadcast_gets_no_switch_without_ems() {
    let mut cpu = machine(false);
    run(&mut cpu, |a| {
        a.push(ds)?;
        a.mov(ax, 0x1605)?;
        a.xor(bx, bx)?;
        a.xor(cx, cx)?;
        a.mov(ds, bx)?;
        a.mov(es, bx)?;
        a.xor(dx, dx)?;
        a.xor(si, si)?;
        a.mov(di, 0x030B)?;
        a.int(0x2F)?;
        a.mov(ax, ds)?;
        a.pop(ds)?;
        a.mov(word_ptr(0), si)?;
        a.mov(word_ptr(2), ax)?;
        a.mov(word_ptr(4), cx)?;
        a.hlt()
    });
    assert_eq!(read32(&cpu, 0), 0, "DS:SI stays 0000h:0000h");
    assert_eq!(read16(&cpu, 4), 0);
}

/// Under the monitor, Windows' standard mode (DX bit 0 set) gets no
/// switch, and neither does a broadcast whose DS:SI a handler further
/// down the chain set. The switch, which is in the ROM from DOS's start,
/// sets CF for an AX it doesn't know and leaves the mode as it is.
#[test]
fn windows_init_broadcast_switch_only_for_enhanced_mode() {
    let mut cpu = machine(true);
    run(&mut cpu, |a| {
        a.push(ds)?;
        a.xor(bx, bx)?;
        a.mov(es, bx)?;
        // Standard mode.
        a.mov(ax, 0x1605)?;
        a.mov(ds, bx)?;
        a.xor(si, si)?;
        a.mov(dx, 1)?;
        a.int(0x2F)?;
        a.mov(bp, ds)?;
        a.pop(ds)?;
        a.mov(word_ptr(0), si)?;
        a.mov(word_ptr(2), bp)?;
        // DS:SI already set.
        a.push(ds)?;
        a.mov(ax, 0x1605)?;
        a.mov(si, 0x1234)?;
        a.xor(dx, dx)?;
        a.int(0x2F)?;
        a.mov(bp, ds)?;
        a.pop(ds)?;
        a.mov(word_ptr(4), si)?;
        a.mov(word_ptr(6), bp)?;
        // A function the switch doesn't know.
        a.cli()?;
        a.mov(word_ptr(8), 0x4050)?;
        a.mov(word_ptr(10), 0xF000)?;
        a.mov(ax, 2)?;
        a.call(dword_ptr(8))?;
        a.setc(byte_ptr(12))?;
        a.hlt()
    });
    assert_eq!(read32(&cpu, 0), 0, "standard mode: DS:SI stays 0000h:0000h");
    assert_eq!(read16(&cpu, 4), 0x1234, "SI as the chain set it");
    assert_eq!(read16(&cpu, 6), 0x2000, "DS as the chain set it");
    assert_eq!(cpu.bus.read_8(0x2000C), 1, "AX=0002h: CF set");
    assert!(cpu.v86(), "still under the monitor");
}

/// Under a V86 monitor that isn't the built-in one, such as a VCPI client's
/// own, a program that looks for a key with interrupts off gets it too: DOS
/// lets the waiting IRQ 1 in where the processor's interrupt flag is the
/// program's (IOPL 3), as under EMM386. INT 16h AH=01h returns with
/// interrupts on. Where the monitor keeps the program's flag, INT 21h's
/// function runs at once, which is rust-dos's own choice (no probe tried
/// it).
#[test]
fn a_key_comes_under_another_v86_monitor_with_interrupts_off() {
    use rust_dos::bios::{DOS_ENTRY, IRET_HANDLER, hle_trap};
    use rust_dos::cpu::CpuFlags;
    let call = |vector: u8, function: u16, iopl: u16| {
        let mut cpu = machine(true);
        cpu.bus.io_write(0x21, 0xFD);
        // Another monitor's IDT.
        cpu.idtr.base = 0x3_0000;
        assert!(cpu.guest_v86());
        cpu.set_cpu_flag(CpuFlags::IOPL, iopl == 3);
        cpu.set_cpu_flag(CpuFlags::IF, false);
        rust_dos::keyboard::key_event(&mut cpu.bus, 0x1E, false, true, None);
        assert_eq!(cpu.bus.pic.pending(), Some(1));
        cpu.set_ss(STACK_SEG);
        cpu.set_sp(0x1000);
        for word in [iopl << 12 | 2, CODE_SEG, 0] {
            cpu.push(word);
        }
        cpu.set_ax(function << 8);
        cpu.set_cs(0xF000);
        cpu.set_ip(hle_trap(vector));
        cpu.step();
        cpu
    };
    let cpu = call(0x21, 0x0B, 3);
    assert_eq!((cpu.ip(), cpu.iopl()), (DOS_ENTRY, 3));
    assert!(cpu.get_cpu_flag(CpuFlags::IF), "DOS turned interrupts on");
    let cpu = call(0x21, 0x0B, 0);
    assert_eq!(cpu.ip(), IRET_HANDLER, "the function ran");
    assert!(!cpu.get_cpu_flag(CpuFlags::IF), "the monitor's flag stays");
    for iopl in [0, 3] {
        let cpu = call(0x16, 0x01, iopl);
        assert_eq!(cpu.ip(), IRET_HANDLER);
        let stacked = cpu.bus.read_16((STACK_SEG as usize) * 16 + 0xFFE);
        assert_ne!(stacked & 0x200, 0, "on again through the BIOS's IRET");
    }
}
