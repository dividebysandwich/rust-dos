//! MOV to and from the debug registers: DR6's and DR7's reserved bits
//! read as the processor reads them (Intel SDM volume 3, "Debug Status
//! Register (DR6)" and "Debug Control Register (DR7)", and for the 486
//! "Differences in Debug Register DR6" and "... DR7"), and DR4 and DR5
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
    // All but GD (bit 13), which would make the read fault.
    write_dr(&mut cpu, 7, 0xFFFF_DFFF);
    assert_eq!(
        read_dr(&mut cpu, 7),
        0xFFFF_07FF,
        "bits 11, 12, 14, 15 read as 0"
    );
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

#[test]
fn bit_12_keeps_a_written_1_on_a_486() {
    let mut cpu = cpu();
    cpu.model = CpuModel::I486;
    write_dr(&mut cpu, 6, 0xFFFF_FFFF);
    assert_eq!(read_dr(&mut cpu, 6), 0xFFFF_FFFF);
    write_dr(&mut cpu, 7, 0xFFFF_DFFF);
    assert_eq!(
        read_dr(&mut cpu, 7),
        0xFFFF_17FF,
        "bits 11, 14, 15 read as 0"
    );
}

/// GetThreadContext and an exception's CONTEXT give `cpu.dr`, so a
/// program that writes back the value it read, with the fixed bits,
/// leaves only the bits it set there.
#[test]
fn stored_values_leave_out_the_fixed_bits() {
    let mut cpu = cpu();
    let dr7 = read_dr(&mut cpu, 7);
    write_dr(&mut cpu, 7, dr7 | 1);
    let dr6 = read_dr(&mut cpu, 6);
    write_dr(&mut cpu, 6, dr6 | 0x4000);
    assert_eq!(cpu.dr[7], 1);
    assert_eq!(cpu.dr[6], 0x4000);
}

/// With DR7.GD set, MOV to or from a debug register raises a debug
/// exception before it runs, a fault with DR6.BD set, and GD is clear
/// in the handler (Intel SDM volume 3, "Debug Control Register (DR7)").
#[test]
fn general_detect_faults_before_the_mov() {
    let mut cpu = cpu();
    // #DB handler at 0000:0600 (vector 1).
    cpu.bus.write_16(4, 0x0600);
    cpu.bus.write_16(6, 0x0000);
    write_dr(&mut cpu, 7, 0x2000);
    cpu.set_eax(0x1234_5678);
    cpu.set_ip(0x100);
    run_cpu_code(&mut cpu, &[0x0F, 0x21, 0xC0 | 7 << 3]);
    assert_eq!((cpu.cs(), cpu.ip()), (0x0000, 0x0600));
    // The return address is the MOV.
    assert_eq!(cpu.bus.read_16(cpu.sp() as usize), 0x0100);
    assert_eq!(cpu.eax(), 0x1234_5678, "the MOV didn't run");
    assert_eq!(read_dr(&mut cpu, 6) & 0x2000, 0x2000, "DR6.BD");
    assert_eq!(read_dr(&mut cpu, 7), 0x400, "GD cleared");
}
