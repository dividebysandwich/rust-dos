//! XMS and EMS block moves, made as a real-mode program makes them: what
//! `benches/memory.rs` times and `benches/icount.rs` counts.

use super::{machine, scratch};
use iced_x86::Register;
use rust_dos::cpu::Cpu;
use rust_dos::{ems, xms};

/// Where the move's parameter block goes (1000:0000).
pub const PARAMS: usize = 0x10000;
/// The conventional memory buffer the moves fill or empty (2000:0000).
pub const BUFFER_SEGMENT: u16 = 0x2000;

/// XMS function `ah` with DX as given.
pub fn xms_call(cpu: &mut Cpu, ah: u8, dx: u16) {
    cpu.set_reg8(Register::AH, ah);
    cpu.set_dx(dx);
    xms::call(cpu);
    assert_eq!(
        cpu.ax(),
        1,
        "XMS function {ah:02X}h failed with {:02X}h",
        cpu.bx() as u8
    );
}

/// A new extended memory block of `kb` KB; returns its handle.
pub fn xms_allocate(cpu: &mut Cpu, kb: u16) -> u16 {
    xms_call(cpu, 0x09, kb);
    cpu.dx()
}

/// XMS function 0Bh: move `length` bytes from (`src_handle`, `src`) to
/// (`dst_handle`, `dst`); handle 0 takes a segment:offset.
pub fn xms_move(cpu: &mut Cpu, length: u32, src_handle: u16, src: u32, dst_handle: u16, dst: u32) {
    cpu.bus.write_32(PARAMS, length);
    cpu.bus.write_16(PARAMS + 4, src_handle);
    cpu.bus.write_32(PARAMS + 6, src);
    cpu.bus.write_16(PARAMS + 10, dst_handle);
    cpu.bus.write_32(PARAMS + 12, dst);
    cpu.set_ds((PARAMS >> 4) as u16);
    cpu.set_reg16(Register::SI, 0);
    xms_call(cpu, 0x0B, 0);
}

/// Fills `len` bytes from `addr` with a pattern.
pub fn fill(cpu: &mut Cpu, addr: usize, len: usize) {
    for i in 0..len {
        cpu.bus.write_8(addr + i, (i * 7 + i / 251) as u8);
    }
}

/// A machine with two 1 MB extended memory blocks, the first filled with
/// a pattern; returns it and the two blocks' handles.
pub fn xms_machine(name: &str) -> (Box<Cpu>, u16, u16) {
    let mut cpu = machine(&scratch(name));
    let from = xms_allocate(&mut cpu, 1024);
    let to = xms_allocate(&mut cpu, 1024);
    fill(&mut cpu, 0x10_0000 + 0x1_0000, 0x10_0000);
    (cpu, from, to)
}

/// The conventional memory buffer as an XMS segment:offset.
pub fn buffer() -> u32 {
    (BUFFER_SEGMENT as u32) << 16
}

/// INT 67h with AX; the status back.
pub fn ems_call(cpu: &mut Cpu, ax: u16) -> u8 {
    cpu.set_ax(ax);
    ems::handle(cpu);
    cpu.get_ah()
}

/// A machine with EMS on, 16 pages allocated, and a function 57h
/// parameter block at `PARAMS` that moves 64 KB from logical page 0 into
/// the conventional memory buffer, made once.
pub fn ems_machine(name: &str) -> Box<Cpu> {
    let mut cpu = machine(&scratch(name));
    ems::set_enabled(&mut cpu.bus, true);
    cpu.set_bx(16);
    assert_eq!(ems_call(&mut cpu, 0x4300), 0);
    let handle = cpu.dx();
    // Length, then the source (type 1: expanded, handle, offset, page) and
    // the destination (type 0: conventional, offset, segment).
    cpu.bus.write_32(PARAMS, 0x1_0000);
    cpu.bus.write_8(PARAMS + 4, 1);
    cpu.bus.write_16(PARAMS + 5, handle);
    cpu.bus.write_16(PARAMS + 7, 0);
    cpu.bus.write_16(PARAMS + 9, 0);
    cpu.bus.write_8(PARAMS + 0x0B, 0);
    cpu.bus.write_16(PARAMS + 0x0C, 0);
    cpu.bus.write_16(PARAMS + 0x0E, 0);
    cpu.bus.write_16(PARAMS + 0x10, BUFFER_SEGMENT);
    ems_move(&mut cpu);
    cpu
}

/// EMS function 57h, AL=0, with the parameter block `ems_machine` wrote.
pub fn ems_move(cpu: &mut Cpu) -> u8 {
    cpu.set_ds((PARAMS >> 4) as u16);
    cpu.set_reg16(Register::SI, 0);
    let status = ems_call(cpu, 0x5700);
    assert_eq!(status, 0, "EMS move failed");
    status
}
