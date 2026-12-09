//! MOV to and from the debug registers: DR6's and DR7's reserved bits
//! read as the processor reads them (Intel SDM volume 3, "Debug Status
//! Register (DR6)" and "Debug Control Register (DR7)"), and DR4 and DR5
//! are DR6 and DR7 while CR4.DE is clear.

use crate::testrunners;

use rust_dos::cpu::{Cpu, CpuModel};
use testrunners::run_cpu_code;

fn cpu() -> Box<Cpu> {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.model = CpuModel::PentiumII;
    cpu
}

/// MOV EAX, DR`n` (0F 21 /r with mod 11, reg n, r/m EAX), at level 0 in
/// real mode.
fn read_dr(cpu: &mut Cpu, n: u8) -> u32 {
    cpu.set_ip(0x100);
    run_cpu_code(cpu, &[0x0F, 0x21, 0xC0 | n << 3]);
    cpu.eax()
}

/// MOV DR`n`, EAX (0F 23 /r).
fn write_dr(cpu: &mut Cpu, n: u8, value: u32) {
    cpu.set_eax(value);
    cpu.set_ip(0x100);
    run_cpu_code(cpu, &[0x0F, 0x23, 0xC0 | n << 3]);
}

#[test]
fn dr6_and_dr7_read_their_reset_values() {
    let mut cpu = cpu();
    assert_eq!(read_dr(&mut cpu, 6), 0xFFFF_0FF0);
    assert_eq!(read_dr(&mut cpu, 7), 0x0000_0400);
}

#[test]
fn reserved_bits_read_fixed_after_a_write() {
    let mut cpu = cpu();
    write_dr(&mut cpu, 7, 0);
    assert_eq!(read_dr(&mut cpu, 7), 0x400, "bit 10 reads as 1");
    write_dr(&mut cpu, 7, 0xFFFF_FFFF);
    assert_eq!(read_dr(&mut cpu, 7), 0xFFFF_27FF, "bits 11, 12, 14, 15 read as 0");
    write_dr(&mut cpu, 6, 0);
    assert_eq!(read_dr(&mut cpu, 6), 0xFFFF_0FF0);
    write_dr(&mut cpu, 6, 0xFFFF_FFFF);
    assert_eq!(read_dr(&mut cpu, 6), 0xFFFF_EFFF, "bit 12 reads as 0");
}

#[test]
fn breakpoint_addresses_read_back_as_written() {
    let mut cpu = cpu();
    for n in 0..4 {
        let value = 0x1234_5670 + n as u32;
        write_dr(&mut cpu, n, value);
        assert_eq!(read_dr(&mut cpu, n), value);
    }
}

#[test]
fn dr4_and_dr5_are_dr6_and_dr7() {
    let mut cpu = cpu();
    write_dr(&mut cpu, 5, 0x0000_0001);
    assert_eq!(read_dr(&mut cpu, 7), 0x0000_0401);
    write_dr(&mut cpu, 4, 0x0000_0002);
    assert_eq!(read_dr(&mut cpu, 6), 0xFFFF_0FF2);
    assert_eq!(read_dr(&mut cpu, 4), 0xFFFF_0FF2);
    assert_eq!(read_dr(&mut cpu, 5), 0x0000_0401);
}
