use rust_dos::cpu::{Cpu, FpuFlags};
use rust_dos::f80::F80;

use crate::testrunners;
use testrunners::run_cpu_code;

#[test]
fn test_fpu_arithmetic_matrix() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // Setup: ST(1) = 100.0, ST(0) = 20.0
    let mut f100 = F80::new(); f100.set_f64(100.0);
    let mut f20 = F80::new(); f20.set_f64(20.0);

    let reset_stack = |c: &mut Cpu, val0: F80, val1: F80| {
        while c.fpu_top != 0 { c.fpu_pop(); } // Clear stack
        c.fpu_push(val1); // ST(1)
        c.fpu_push(val0); // ST(0)
    };

    // --- 1. ADDITION ---
    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xD8, 0xC1]); // FADD ST(0), ST(1) -> ST(0)=120
    assert_eq!(cpu.fpu_get(0).get_f64(), 120.0);

    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xC1]); // FADD ST(1), ST(0) -> ST(1)=120
    assert_eq!(cpu.fpu_get(1).get_f64(), 120.0);

    // --- 2. SUBTRACTION (The "08" Killer) ---
    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xD8, 0xE1]); // FSUB ST(0), ST(1) -> 20 - 100 = -80
    assert_eq!(cpu.fpu_get(0).get_f64(), -80.0);

    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xE9]); // FSUB ST(1), ST(0) -> 100 - 20 = 80
    assert_eq!(cpu.fpu_get(1).get_f64(), 80.0);

    // --- 3. REVERSE SUBTRACTION ---
    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xD8, 0xE9]); // FSUBR ST(0), ST(1) -> 100 - 20 = 80
    assert_eq!(cpu.fpu_get(0).get_f64(), 80.0);

    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xE1]); // FSUBR ST(1), ST(0) -> 20 - 100 = -80
    assert_eq!(cpu.fpu_get(1).get_f64(), -80.0);

    // --- 4. DIVISION ---
    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xD8, 0xF1]); // FDIV ST(0), ST(1) -> 20 / 100 = 0.2
    assert_eq!(cpu.fpu_get(0).get_f64(), 0.2);

    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xF9]); // FDIV ST(1), ST(0) -> 100 / 20 = 5.0
    assert_eq!(cpu.fpu_get(1).get_f64(), 5.0);

    // --- 5. REVERSE DIVISION ---
    reset_stack(&mut cpu, f20, f100);
    testrunners::run_fpu_code(&mut cpu, &[0xD8, 0xF9]); // FDIVR ST(0), ST(1) -> 100 / 20 = 5.0
    assert_eq!(cpu.fpu_get(0).get_f64(), 5.0);
}

#[test]
fn test_fadd_and_fsub_real() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f1 = F80::new(); f1.set_f64(10.5);
    let mut f2 = F80::new(); f2.set_f64(2.5);
    
    cpu.fpu_push(f1); // ST(1) = 10.5
    cpu.fpu_push(f2); // ST(0) = 2.5

    // FADD ST(1), ST(0) -> 0xDC C1
    // Dest: ST(1)
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xC1]);
    
    // ST(0) remains 2.5
    assert_eq!(cpu.fpu_get(0).get_f64(), 2.5);
    // ST(1) becomes 13.0
    assert_eq!(cpu.fpu_get(1).get_f64(), 13.0);
}

#[test]
fn test_faddp_behavior() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f1 = F80::new(); f1.set_f64(5.0);
    let mut f2 = F80::new(); f2.set_f64(1.0);
    cpu.fpu_push(f1);
    cpu.fpu_push(f2); // ST(0)=1, ST(1)=5

    // FADDP ST(1), ST(0) -> DE C1
    testrunners::run_fpu_code(&mut cpu, &[0xDE, 0xC1]);

    // Result should be 6.0 and ST(0) should be popped
    assert_eq!(cpu.fpu_get(0).get_f64(), 6.0);
    // Check if tag of old ST(1) (now ST(0)) is valid and previous is empty
    assert_eq!(cpu.fpu_top, 7); // Pushed twice (-2), Popped once (+1) = 7 (mod 8)
}

#[test]
fn test_fiadd_integer_memory() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f0 = F80::new(); f0.set_f64(100.0);
    cpu.fpu_push(f0);

    // Setup memory: [0x2000] = 50 (Int32)
    let addr = 0x2000;
    cpu.bus.write_32(addr, 50);

    // DA 06 00 20 is FIADD dword [2000] in 16-bit mode
    testrunners::run_fpu_code(&mut cpu, &[0xDA, 0x06, 0x00, 0x20]);

    assert_eq!(cpu.fpu_get(0).get_f64(), 150.0);
}

#[test]
fn test_fsqrt_and_invalid_op() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // 1. Valid Case: sqrt(16.0) = 4.0
    let mut f16 = F80::new(); 
    f16.set_f64(16.0);
    cpu.fpu_push(f16);
    
    // D9 FA: FSQRT
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFA]); 
    
    assert_eq!(cpu.fpu_get(0).get_f64(), 4.0);
    // Ensure Invalid Operation (IE) is NOT set
    assert!(!cpu.get_fpu_flags().contains(FpuFlags::IE));

    // 2. Invalid Case: sqrt(-1.0) -> IE Exception
    let mut fneg = F80::new(); 
    fneg.set_f64(-1.0);
    cpu.fpu_push(fneg);
    
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFA]);
    
    // Result should be Real Indefinite (NaN)
    assert!(cpu.fpu_get(0).is_nan());
    // Ensure Invalid Operation (IE) IS set
    assert!(cpu.get_fpu_flags().contains(FpuFlags::IE));
}

#[test]
fn test_fprem_partial_remainder() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // 10.0 / 3.0 -> remainder 1.0 (Quotient = 3)
    let mut f3 = F80::new(); f3.set_f64(3.0);
    let mut f10 = F80::new(); f10.set_f64(10.0);
    cpu.fpu_push(f3);   // ST(1)
    cpu.fpu_push(f10);  // ST(0)

    // D9 F8: FPREM
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF8]); 

    assert_eq!(cpu.fpu_get(0).get_f64(), 1.0);

    // Quotient Q = 3 (Binary 011)
    // Bit 2 (4) -> C0: 0
    // Bit 1 (2) -> C3: 1
    // Bit 0 (1) -> C1: 1
    let flags = cpu.get_fpu_flags();
    
    assert!(flags.contains(FpuFlags::C3), "C3 should be set (Q bit 1 is 1)");
    assert!(flags.contains(FpuFlags::C1), "C1 should be set (Q bit 0 is 1)");
    assert!(!flags.contains(FpuFlags::C0), "C0 should be clear (Q bit 2 is 0)");
}

#[test]
fn test_fabs_fchs() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f_neg = F80::new(); f_neg.set_f64(-5.5);
    cpu.fpu_push(f_neg);

    // FABS
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xE1]);
    assert_eq!(cpu.fpu_get(0).get_f64(), 5.5);
    assert!(!cpu.fpu_get(0).get_sign());

    // FCHS (change back to negative)
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xE0]);
    assert_eq!(cpu.fpu_get(0).get_f64(), -5.5);
    assert!(cpu.fpu_get(0).get_sign());
}

#[test]
fn test_f2xm1_exponentiation() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // Test 2^0.5 - 1
    // 0.5 is within the required range (-1.0 to 1.0) for F2XM1
    let mut f_half = F80::new(); f_half.set_f64(0.5);
    cpu.fpu_push(f_half);

    // D9 F0: F2XM1
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF0]);

    let result = cpu.fpu_get(0).get_f64();
    let expected = 2.0f64.powf(0.5) - 1.0;
    
    // Check with small epsilon for float precision
    assert!((result - expected).abs() < 1e-12);
}

#[test]
fn test_fyl2x_logarithm() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // Calculate 3 * log2(8) = 3 * 3 = 9
    let mut f_y = F80::new(); f_y.set_f64(3.0);
    let mut f_x = F80::new(); f_x.set_f64(8.0);
    
    cpu.fpu_push(f_y); // ST(1)
    cpu.fpu_push(f_x); // ST(0)

    // D9 F1: FYL2X (Result in ST(1), Pops ST(0))
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF1]);

    assert_eq!(cpu.fpu_get(0).get_f64(), 9.0);
}

#[test]
fn test_fxtract_decomposition() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f12 = F80::new(); f12.set_f64(12.0); // 1.5 * 2^3
    cpu.fpu_push(f12);

    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF4]);

    assert_eq!(cpu.fpu_get(0).get_f64(), 1.5);
    assert_eq!(cpu.fpu_get(1).get_f64(), 3.0);
}

#[test]
fn test_fscale_powers_of_two() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f_exp = F80::new(); f_exp.set_f64(2.0);
    let mut f_val = F80::new(); f_val.set_f64(3.0);
    
    cpu.fpu_push(f_exp);
    cpu.fpu_push(f_val);

    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFD]);

    assert_eq!(cpu.fpu_get(0).get_f64(), 12.0);
}

#[test]
fn test_fadd_diagnostic() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f1 = F80::new(); f1.set_f64(10.5);
    let mut f2 = F80::new(); f2.set_f64(2.5);
    
    cpu.fpu_push(f1); 
    println!("After Push 1: TOP={}, Tags={:?}", cpu.fpu_top, cpu.fpu_tags);
    
    cpu.fpu_push(f2); 
    println!("After Push 2: TOP={}, Tags={:?}", cpu.fpu_top, cpu.fpu_tags);

    // FADD ST(1), ST(0)
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xC1]);

    println!("After FADD: TOP={}, ST(0)={:?}, ST(1)={:?}", 
        cpu.fpu_top, cpu.fpu_get(0).get_f64(), cpu.fpu_get(1).get_f64());
    
    for i in 0..8 {
        println!("Phys Reg {}: {:?} (Tag: {})", i, cpu.fpu_reg(i).get_f64(), cpu.fpu_tags[i]);
    }

    assert_eq!(cpu.fpu_get(1).get_f64(), 13.0);
}

#[test]
fn test_fsub_variants() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f10 = F80::new(); f10.set_f64(10.0);
    let mut f2 = F80::new(); f2.set_f64(2.0);
    cpu.fpu_push(f10); // ST(1)
    cpu.fpu_push(f2);  // ST(0)

    // Variant 1: D8 E1 -> FSUB ST(0), ST(1) 
    // ST(0) = 2.0 - 10.0 = -8.0
    testrunners::run_fpu_code(&mut cpu, &[0xD8, 0xE1]);
    assert_eq!(cpu.fpu_get(0).get_f64(), -8.0);

    // Variant 2: DC E9 -> FSUB ST(1), ST(0)
    // Resetting for test...
    cpu.fpu_set(0, f2); 
    cpu.fpu_set(1, f10);
    // ST(1) = 10.0 - 2.0 = 8.0
    testrunners::run_fpu_code(&mut cpu, &[0xDC, 0xE9]);
    assert_eq!(cpu.fpu_get(1).get_f64(), 8.0);
}

fn push_val(cpu: &mut Cpu, val: f64) {
    let mut f = F80::new();
    f.set_f64(val);
    cpu.fpu_push(f);
}

#[test]
fn test_fsubp_st2_st0() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    // Setup: ST(0)=1.0, ST(1)=10.0, ST(2)=100.0
    push_val(&mut cpu, 100.0);
    push_val(&mut cpu, 10.0);
    push_val(&mut cpu, 1.0);

    // DE EA: FSUBP ST(2), ST(0)
    // ST(2) = ST(2) - ST(0) -> 100.0 - 1.0 = 99.0
    // Pop ST(0)
    // New Stack: ST(0)=10.0, ST(1)=99.0
    testrunners::run_fpu_code(&mut cpu, &[0xDE, 0xEA]);

    assert_eq!(cpu.fpu_get(0).get_f64(), 10.0, "ST(1) should become ST(0)");
    assert_eq!(cpu.fpu_get(1).get_f64(), 99.0, "ST(2) should have been modified and become ST(1)");
}

#[test]
fn test_trigonometry() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // FSIN of PI/2
    push_val(&mut cpu, std::f64::consts::FRAC_PI_2);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFE]); // FSIN
    let val = cpu.fpu_get(0).get_f64();
    assert!((val - 1.0).abs() < 0.0001);

    // FPTAN of PI/4 (tan = 1.0)
    // Should result in ST(0)=1.0, ST(1)=1.0 (It pushes 1.0 after calc)
    push_val(&mut cpu, std::f64::consts::FRAC_PI_4);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF2]); // FPTAN
    
    assert!((cpu.fpu_get(0).get_f64() - 1.0).abs() < 0.0001); // The pushed 1.0
    assert!((cpu.fpu_get(1).get_f64() - 1.0).abs() < 0.0001); // The result tan(pi/4)
}

/// FRNDINT rounds halves to even, sets PE where the result is inexact, and
/// C1 where its magnitude went up.
#[test]
fn test_frndint_rounds_to_even_and_reports_the_rounding() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    for (value, rounded, up) in [(2.5, 2.0, false), (3.5, 4.0, true), (2.6, 3.0, true), (-2.6, -3.0, true), (-2.4, -2.0, false)] {
        cpu.set_fpu_flags(FpuFlags::empty());
        push_val(&mut cpu, value);
        // D9 FC: FRNDINT
        run_cpu_code(&mut cpu, &[0xD9, 0xFC]);
        assert_eq!(cpu.fpu_get(0).get_f64(), rounded, "{value}");
        let flags = cpu.get_fpu_flags();
        assert!(flags.contains(FpuFlags::PE), "{value}");
        assert_eq!(flags.contains(FpuFlags::C1), up, "{value}");
        cpu.fpu_pop();
    }
    cpu.set_fpu_flags(FpuFlags::C1);
    push_val(&mut cpu, 3.0);
    run_cpu_code(&mut cpu, &[0xD9, 0xFC]);
    assert_eq!(cpu.fpu_get(0).get_f64(), 3.0);
    assert!(!cpu.get_fpu_flags().intersects(FpuFlags::PE | FpuFlags::C1));
}

/// From the 80 bits: 2 + 2^-62 is past its double, and rounds up under RC=up.
#[test]
fn test_frndint_from_the_80_bits_reports_the_rounding() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f = F80::new();
    f.set(((16383u128 + 1) << 64) | 0x8000_0000_0000_0001);
    cpu.fpu_push(f);
    cpu.fpu_control = 0x0B7F;
    cpu.set_fpu_flags(FpuFlags::empty());
    run_cpu_code(&mut cpu, &[0xD9, 0xFC]);
    assert_eq!(cpu.fpu_get(0).get_f64(), 3.0);
    let flags = cpu.get_fpu_flags();
    assert!(flags.contains(FpuFlags::PE | FpuFlags::C1));
}

/// Values a double can't hold: under RC=up the least normal number and an
/// 80-bit denormal give 1 (their double is 0, which gave 0), and one near
/// the format's end stays as it is (its double is infinity).
#[test]
fn frndint_rounds_values_outside_a_doubles_range() {
    let one = 0x3FFF_8000_0000_0000_0000u128;
    let huge = 0x7FFE_FFFF_FFFF_FFFF_FFFFu128;
    let inexact = FpuFlags::PE | FpuFlags::C1;
    for (value, result, flags) in [
        (0x0001_8000_0000_0000_0000u128, one, inexact),
        (0x0000_0000_0000_0000_0001u128, one, inexact),
        (huge, huge, FpuFlags::empty()),
    ] {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut f = F80::new();
        f.set(value);
        cpu.fpu_push(f);
        cpu.fpu_control = 0x0B7F;
        cpu.set_fpu_flags(FpuFlags::empty());
        run_cpu_code(&mut cpu, &[0xD9, 0xFC]);
        assert_eq!(cpu.fpu_get(0).st, result, "{value:020X}");
        assert_eq!(cpu.get_fpu_flags() & inexact, flags, "{value:020X}");
    }
}

#[test]
fn fadd_fsub_of_infinities_and_nans() {
    // (ST(1), ST(0), FADD or FSUB ST(0),ST(1), the result's 80 bits, IE)
    let inf = 0x7FFF_8000_0000_0000_0000u128;
    let ninf = 0xFFFF_8000_0000_0000_0000u128;
    let indefinite = 0xFFFF_C000_0000_0000_0000u128;
    let qnan = 0x7FFF_C000_0000_0000_1234u128;
    let snan = 0x7FFF_8000_0000_0000_1234u128;
    let one = 0x3FFF_8000_0000_0000_0000u128;
    let max = 0x7FFE_FFFF_FFFF_FFFF_FFFFu128;
    let cases = [
        (inf, inf, [0xD8, 0xC1], inf, false),
        (ninf, ninf, [0xD8, 0xC1], ninf, false),
        (inf, ninf, [0xD8, 0xC1], indefinite, true),
        (inf, inf, [0xD8, 0xE1], indefinite, true),
        (one, inf, [0xD8, 0xC1], inf, false),
        (inf, one, [0xD8, 0xE1], ninf, false),
        (qnan, one, [0xD8, 0xC1], qnan, false),
        (one, qnan, [0xD8, 0xC1], qnan, false),
        (snan, one, [0xD8, 0xC1], qnan, true),
        (qnan, qnan, [0xD8, 0xC1], qnan, false),
        (max, max, [0xD8, 0xC1], inf, false),
    ];
    for (st1, st0, code, result, ie) in cases {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        for v in [st1, st0] {
            let mut f = F80::new();
            f.set(v);
            cpu.fpu_push(f);
        }
        testrunners::run_fpu_code(&mut cpu, &code);
        let what = format!("{st0:020X} {code:02X?} {st1:020X}");
        assert_eq!(cpu.fpu_get(0).get(), result, "{what}");
        assert_eq!(cpu.get_fpu_flag(FpuFlags::IE), ie, "{what}: IE");
    }
}

#[test]
fn fprem_quotient_bits_are_the_magnitudes_and_fprem1_ties_to_even() {
    // (ST(0), ST(1), FPREM (D9 F8) or FPREM1 (D9 F5), remainder, quotient)
    let cases = [
        (-5.0, 4.0, [0xD9, 0xF8], -1.0, 1),
        (5.0, -4.0, [0xD9, 0xF8], 1.0, 1),
        (-14.0, 4.0, [0xD9, 0xF8], -2.0, 3),
        (5.0, 2.0, [0xD9, 0xF5], 1.0, 2),
        (7.0, 2.0, [0xD9, 0xF5], -1.0, 4),
        (-7.0, 2.0, [0xD9, 0xF5], 1.0, 4),
        (-5.0, 4.0, [0xD9, 0xF5], -1.0, 1),
        (23.0, 3.0, [0xD9, 0xF5], -1.0, 0),
    ];
    for (st0, st1, code, rem, q) in cases {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        for v in [st1, st0] {
            let mut f = F80::new();
            f.set_f64(v);
            cpu.fpu_push(f);
        }
        testrunners::run_fpu_code(&mut cpu, &code);
        let what = format!("{st0} {code:02X?} {st1}");
        assert_eq!(cpu.fpu_get(0).get_f64(), rem, "{what}");
        let bits = [FpuFlags::C0, FpuFlags::C3, FpuFlags::C1].map(|f| cpu.get_fpu_flag(f) as u32);
        assert_eq!(bits[0] << 2 | bits[1] << 1 | bits[2], q, "{what}: quotient bits");
        assert!(!cpu.get_fpu_flag(FpuFlags::C2), "{what}: complete");
    }
}

/// FPREM and FPREM1 on operands they don't reduce, and a few they do,
/// with C0 to C3 all set or all clear before and IE masked: the status
/// word and ST(0) after, as the host's x87 (a Ryzen 7 7700X) gave them
/// for the same operands and stack. An invalid or NaN operand clears C1
/// and C2 and keeps C0 and C3; C2 left set would make a loop that repeats
/// FPREM while C2 is set (fmod's) run forever. `empty`: 1 ST(1) empty,
/// 2 both, 3 ST(0) (FFREE'd).
#[test]
fn fprem_on_operands_it_does_not_reduce_as_the_x87() {
    const FPREM: [u8; 2] = [0xD9, 0xF8];
    const FPREM1: [u8; 2] = [0xD9, 0xF5];
    const ZERO: u128 = 0;
    const FIVE: u128 = 0x4001_A000_0000_0000_0000;
    const THREE: u128 = 0x4000_C000_0000_0000_0000;
    const INF: u128 = 0x7FFF_8000_0000_0000_0000;
    const NINF: u128 = 0xFFFF_8000_0000_0000_0000;
    const QNAN: u128 = 0x7FFF_C000_0000_0000_0000;
    const SNAN: u128 = 0x7FFF_A000_0000_0000_0000;
    const UNNORMAL: u128 = 0x4001_4000_0000_0000_0000;
    const PSEUDONAN: u128 = 0x7FFF_4000_0000_0000_0000;
    const PSEUDOINF: u128 = 0x7FFF_0000_0000_0000_0000;
    // (instruction, ST(0), ST(1), empty, C3-C0 before, status word after,
    // ST(0) after)
    type Case = ([u8; 2], u128, u128, u32, u16, u16, u128);
    let cases: [Case; 96] = [
        (FPREM, FIVE, ZERO, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 5/0
        (FPREM, FIVE, ZERO, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 5/0
        (FPREM, INF, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // inf/3
        (FPREM, INF, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // inf/3
        (FPREM, NINF, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // -inf/3
        (FPREM, NINF, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // -inf/3
        (FPREM, ZERO, ZERO, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 0/0
        (FPREM, ZERO, ZERO, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 0/0
        (FPREM, INF, ZERO, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // inf/0
        (FPREM, INF, ZERO, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // inf/0
        (FPREM, INF, INF, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // inf/inf
        (FPREM, INF, INF, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // inf/inf
        (FPREM, QNAN, THREE, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // qnan/3
        (FPREM, QNAN, THREE, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // qnan/3
        (FPREM, FIVE, QNAN, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // 5/qnan
        (FPREM, FIVE, QNAN, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // 5/qnan
        (FPREM, SNAN, THREE, 0, 0x4700, 0x7101, 0x7fff_e000_0000_0000_0000), // snan/3
        (FPREM, SNAN, THREE, 0, 0x0000, 0x3001, 0x7fff_e000_0000_0000_0000), // snan/3
        (FPREM, FIVE, SNAN, 0, 0x4700, 0x7101, 0x7fff_e000_0000_0000_0000), // 5/snan
        (FPREM, FIVE, SNAN, 0, 0x0000, 0x3001, 0x7fff_e000_0000_0000_0000), // 5/snan
        (FPREM, QNAN, ZERO, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // qnan/0
        (FPREM, QNAN, ZERO, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // qnan/0
        (FPREM, INF, QNAN, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // inf/qnan
        (FPREM, INF, QNAN, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // inf/qnan
        (FPREM, UNNORMAL, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // unnormal/3
        (FPREM, UNNORMAL, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // unnormal/3
        (FPREM, FIVE, UNNORMAL, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 5/unnormal
        (FPREM, FIVE, UNNORMAL, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 5/unnormal
        (FPREM, PSEUDONAN, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // pseudonan/3
        (FPREM, PSEUDONAN, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // pseudonan/3
        (FPREM, PSEUDOINF, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // pseudoinf/3
        (FPREM, PSEUDOINF, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // pseudoinf/3
        (FPREM, FIVE, PSEUDOINF, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 5/pseudoinf
        (FPREM, FIVE, PSEUDOINF, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 5/pseudoinf
        (FPREM, FIVE, THREE, 1, 0x4700, 0x7941, 0xffff_c000_0000_0000_0000), // 5/empty
        (FPREM, FIVE, THREE, 1, 0x0000, 0x3841, 0xffff_c000_0000_0000_0000), // 5/empty
        (FPREM, FIVE, THREE, 2, 0x4700, 0x4141, 0xffff_c000_0000_0000_0000), // empty/empty
        (FPREM, FIVE, THREE, 2, 0x0000, 0x0041, 0xffff_c000_0000_0000_0000), // empty/empty
        (FPREM, FIVE, THREE, 3, 0x4700, 0x7141, 0xffff_c000_0000_0000_0000), // empty/3
        (FPREM, FIVE, THREE, 3, 0x0000, 0x3041, 0xffff_c000_0000_0000_0000), // empty/3
        (FPREM, FIVE, THREE, 0, 0x4700, 0x3200, 0x4000_8000_0000_0000_0000), // 5/3
        (FPREM, FIVE, THREE, 0, 0x0000, 0x3200, 0x4000_8000_0000_0000_0000), // 5/3
        (FPREM, FIVE, INF, 0, 0x4700, 0x3000, 0x4001_a000_0000_0000_0000), // 5/inf
        (FPREM, FIVE, INF, 0, 0x0000, 0x3000, 0x4001_a000_0000_0000_0000), // 5/inf
        (FPREM, ZERO, INF, 0, 0x4700, 0x3000, 0x0000_0000_0000_0000_0000), // 0/inf
        (FPREM, ZERO, INF, 0, 0x0000, 0x3000, 0x0000_0000_0000_0000_0000), // 0/inf
        (FPREM, ZERO, THREE, 0, 0x4700, 0x3000, 0x0000_0000_0000_0000_0000), // 0/3
        (FPREM, ZERO, THREE, 0, 0x0000, 0x3000, 0x0000_0000_0000_0000_0000), // 0/3
        (FPREM1, FIVE, ZERO, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 5/0
        (FPREM1, FIVE, ZERO, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 5/0
        (FPREM1, INF, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // inf/3
        (FPREM1, INF, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // inf/3
        (FPREM1, NINF, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // -inf/3
        (FPREM1, NINF, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // -inf/3
        (FPREM1, ZERO, ZERO, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 0/0
        (FPREM1, ZERO, ZERO, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 0/0
        (FPREM1, INF, ZERO, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // inf/0
        (FPREM1, INF, ZERO, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // inf/0
        (FPREM1, INF, INF, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // inf/inf
        (FPREM1, INF, INF, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // inf/inf
        (FPREM1, QNAN, THREE, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // qnan/3
        (FPREM1, QNAN, THREE, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // qnan/3
        (FPREM1, FIVE, QNAN, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // 5/qnan
        (FPREM1, FIVE, QNAN, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // 5/qnan
        (FPREM1, SNAN, THREE, 0, 0x4700, 0x7101, 0x7fff_e000_0000_0000_0000), // snan/3
        (FPREM1, SNAN, THREE, 0, 0x0000, 0x3001, 0x7fff_e000_0000_0000_0000), // snan/3
        (FPREM1, FIVE, SNAN, 0, 0x4700, 0x7101, 0x7fff_e000_0000_0000_0000), // 5/snan
        (FPREM1, FIVE, SNAN, 0, 0x0000, 0x3001, 0x7fff_e000_0000_0000_0000), // 5/snan
        (FPREM1, QNAN, ZERO, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // qnan/0
        (FPREM1, QNAN, ZERO, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // qnan/0
        (FPREM1, INF, QNAN, 0, 0x4700, 0x7100, 0x7fff_c000_0000_0000_0000), // inf/qnan
        (FPREM1, INF, QNAN, 0, 0x0000, 0x3000, 0x7fff_c000_0000_0000_0000), // inf/qnan
        (FPREM1, UNNORMAL, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // unnormal/3
        (FPREM1, UNNORMAL, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // unnormal/3
        (FPREM1, FIVE, UNNORMAL, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 5/unnormal
        (FPREM1, FIVE, UNNORMAL, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 5/unnormal
        (FPREM1, PSEUDONAN, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // pseudonan/3
        (FPREM1, PSEUDONAN, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // pseudonan/3
        (FPREM1, PSEUDOINF, THREE, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // pseudoinf/3
        (FPREM1, PSEUDOINF, THREE, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // pseudoinf/3
        (FPREM1, FIVE, PSEUDOINF, 0, 0x4700, 0x7101, 0xffff_c000_0000_0000_0000), // 5/pseudoinf
        (FPREM1, FIVE, PSEUDOINF, 0, 0x0000, 0x3001, 0xffff_c000_0000_0000_0000), // 5/pseudoinf
        (FPREM1, FIVE, THREE, 1, 0x4700, 0x7941, 0xffff_c000_0000_0000_0000), // 5/empty
        (FPREM1, FIVE, THREE, 1, 0x0000, 0x3841, 0xffff_c000_0000_0000_0000), // 5/empty
        (FPREM1, FIVE, THREE, 2, 0x4700, 0x4141, 0xffff_c000_0000_0000_0000), // empty/empty
        (FPREM1, FIVE, THREE, 2, 0x0000, 0x0041, 0xffff_c000_0000_0000_0000), // empty/empty
        (FPREM1, FIVE, THREE, 3, 0x4700, 0x7141, 0xffff_c000_0000_0000_0000), // empty/3
        (FPREM1, FIVE, THREE, 3, 0x0000, 0x3041, 0xffff_c000_0000_0000_0000), // empty/3
        (FPREM1, FIVE, THREE, 0, 0x4700, 0x7000, 0xbfff_8000_0000_0000_0000), // 5/3
        (FPREM1, FIVE, THREE, 0, 0x0000, 0x7000, 0xbfff_8000_0000_0000_0000), // 5/3
        (FPREM1, FIVE, INF, 0, 0x4700, 0x3000, 0x4001_a000_0000_0000_0000), // 5/inf
        (FPREM1, FIVE, INF, 0, 0x0000, 0x3000, 0x4001_a000_0000_0000_0000), // 5/inf
        (FPREM1, ZERO, INF, 0, 0x4700, 0x3000, 0x0000_0000_0000_0000_0000), // 0/inf
        (FPREM1, ZERO, INF, 0, 0x0000, 0x3000, 0x0000_0000_0000_0000_0000), // 0/inf
        (FPREM1, ZERO, THREE, 0, 0x4700, 0x3000, 0x0000_0000_0000_0000_0000), // 0/3
        (FPREM1, ZERO, THREE, 0, 0x0000, 0x3000, 0x0000_0000_0000_0000_0000), // 0/3
    ];
    let c = [FpuFlags::C0, FpuFlags::C1, FpuFlags::C2, FpuFlags::C3];
    for (code, st0, st1, empty, before, sw, result) in cases {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let pushed: &[u128] = match empty {
            1 => &[st0],
            2 => &[],
            _ => &[st1, st0],
        };
        for &v in pushed {
            let mut f = F80::new();
            f.set(v);
            cpu.fpu_push(f);
        }
        for flag in c {
            cpu.set_fpu_flag(flag, before & flag.bits() != 0);
        }
        if empty == 3 {
            testrunners::run_fpu_code(&mut cpu, &[0xDD, 0xC0]); // FFREE ST(0)
        }
        testrunners::run_fpu_code(&mut cpu, &code);
        let what = format!("{code:02X?} {st0:020X} {st1:020X} empty {empty} before {before:04X}");
        assert_eq!(cpu.fpu_status_word(), sw, "{what}: status word");
        assert_eq!(cpu.fpu_get(0).get(), result, "{what}: ST(0)");
        assert!(!cpu.fpu_is_empty(0), "{what}: ST(0) valid");
    }
}

#[test]
fn fyl2x_of_zero_and_negative_values() {
    // (y, x, the result's 80 bits, ZE, IE)
    let indefinite = 0xFFFF_C000_0000_0000_0000u128;
    let ninf = 0xFFFF_8000_0000_0000_0000u128;
    let inf = 0x7FFF_8000_0000_0000_0000u128;
    let cases = [
        (2.0, 0.0, ninf, true, false),
        (-2.0, -0.0, inf, true, false),
        (0.0, 0.0, indefinite, false, true),
        (2.0, -1.0, indefinite, false, true),
        (f64::INFINITY, 1.0, indefinite, false, true),
    ];
    for (y, x, result, ze, ie) in cases {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        for v in [y, x] {
            let mut f = F80::new();
            f.set_f64(v);
            cpu.fpu_push(f);
        }
        testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF1]);
        assert_eq!(cpu.fpu_get(0).get(), result, "{y} * log2({x})");
        assert_eq!(cpu.get_fpu_flag(FpuFlags::ZE), ze, "{y} * log2({x}): ZE");
        assert_eq!(cpu.get_fpu_flag(FpuFlags::IE), ie, "{y} * log2({x}): IE");
    }

    // FYL2XP1 (D9 F9) keeps a tiny x: 1 * log2(1 + 2^-60).
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    for v in [1.0, 2f64.powi(-60)] {
        let mut f = F80::new();
        f.set_f64(v);
        cpu.fpu_push(f);
    }
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF9]);
    let r = cpu.fpu_get(0).get_f64();
    assert!((r / (2f64.powi(-60) * std::f64::consts::LOG2_E) - 1.0).abs() < 1e-12, "{r}");
}

#[test]
fn fscale_fxtract_fchs_and_trigonometry_edges() {
    let fresh = |values: &[u128]| {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        for &v in values {
            let mut f = F80::new();
            f.set(v);
            cpu.fpu_push(f);
        }
        cpu
    };
    let bits = |v: f64| {
        let mut f = F80::new();
        f.set_f64(v);
        f.get()
    };

    // FSCALE (D9 FD) keeps all 64 bits and goes past a double's range.
    let x = 0x3FFF_8000_0000_0000_0001u128;
    let mut cpu = fresh(&[bits(-2000.0), x]);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFD]);
    assert_eq!(cpu.fpu_get(0).get(), x - (2000 << 64));

    // FXTRACT (D9 F4) of -0: ST(1) -infinity, ST(0) -0, ZE.
    let mut cpu = fresh(&[bits(-0.0)]);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xF4]);
    assert_eq!(cpu.fpu_get(0).get(), bits(-0.0));
    assert_eq!(cpu.fpu_get(1).get(), bits(f64::NEG_INFINITY));
    assert!(cpu.get_fpu_flag(FpuFlags::ZE));

    // FCHS (D9 E0) clears C1.
    let mut cpu = fresh(&[bits(1.0)]);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xE0]);
    assert!(!cpu.get_fpu_flag(FpuFlags::C1));

    // FSIN (D9 FE) and FPTAN (D9 F2) of 2^63: C2, nothing changed.
    for code in [[0xD9, 0xFE], [0xD9, 0xF2]] {
        let big = 0x403E_8000_0000_0000_0000u128;
        let mut cpu = fresh(&[big]);
        let top = cpu.fpu_top;
        testrunners::run_fpu_code(&mut cpu, &code);
        assert!(cpu.get_fpu_flag(FpuFlags::C2), "{code:02X?}");
        assert_eq!(cpu.fpu_get(0).get(), big, "{code:02X?}");
        assert_eq!(cpu.fpu_top, top, "{code:02X?}");
    }

    // FSIN of an infinity: the real indefinite, IE.
    let mut cpu = fresh(&[bits(f64::INFINITY)]);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFE]);
    assert_eq!(cpu.fpu_get(0).get(), 0xFFFF_C000_0000_0000_0000);
    assert!(cpu.get_fpu_flag(FpuFlags::IE));
}

#[test]
fn fscale_of_zeros_infinities_and_results_past_the_range() {
    let bits = |v: f64| {
        let mut f = F80::new();
        f.set_f64(v);
        f.get()
    };
    // FSCALE (D9 FD) of ST(0) by ST(1): the result's bits and the
    // exceptions it raises (IE, OE, UE).
    let scale = |value: u128, power: u128| {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        for v in [power, value] {
            let mut f = F80::new();
            f.set(v);
            cpu.fpu_push(f);
        }
        testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFD]);
        let flags = [FpuFlags::IE, FpuFlags::OE, FpuFlags::UE].map(|f| cpu.get_fpu_flag(f));
        (cpu.fpu_get(0).get(), flags)
    };
    let indefinite = 0xFFFF_C000_0000_0000_0000u128;
    let none = [false; 3];
    let cases = [
        // A zero stays a zero, however far it is scaled: MSVC's pow
        // scales an underflowed 0 by 2^1536 to tell how far it fell.
        (bits(0.0), bits(1536.0), bits(0.0), none),
        (bits(-0.0), bits(1e6), bits(-0.0), none),
        (bits(0.0), bits(f64::NEG_INFINITY), bits(0.0), none),
        (bits(0.0), bits(f64::INFINITY), indefinite, [true, false, false]),
        // An infinity stays one, but scaled down without end.
        (bits(f64::INFINITY), bits(-5.0), bits(f64::INFINITY), none),
        (bits(f64::INFINITY), bits(f64::NEG_INFINITY), indefinite, [true, false, false]),
        // A finite number by an infinite power.
        (bits(-3.0), bits(f64::NEG_INFINITY), bits(-0.0), none),
        (bits(3.0), bits(f64::INFINITY), bits(f64::INFINITY), none),
        // Past the 80 bits' range: an infinity, and a zero.
        (bits(1.0), bits(20000.0), bits(f64::INFINITY), [false, true, false]),
        (bits(0.75), bits(-17175.0), bits(0.0), [false, false, true]),
        // Below the normal numbers, a denormal that keeps its bits.
        (bits(1.0), bits(-16400.0), 1 << 45, none),
        // The smallest denormal, rounded to nearest from three quarters
        // of it.
        (bits(1.5), bits(-16446.0), 1, [false, false, true]),
    ];
    for (value, power, result, flags) in cases {
        let r = scale(value, power);
        assert_eq!(r, (result, flags), "{value:020X} * 2^{power:020X}");
    }
}

#[test]
fn fscale_truncates_all_64_bits_and_flags_denormals_and_empty_registers() {
    let bits = |v: f64| {
        let mut f = F80::new();
        f.set_f64(v);
        f.get()
    };
    // FSCALE (D9 FD) of ST(0) by ST(1) as the control word `control`
    // says: the result's bits, and DE, IE, SF, OE and C1.
    let scale = |stack: &[u128], control: u16| {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.fpu_control = control;
        for &v in stack {
            let mut f = F80::new();
            f.set(v);
            cpu.fpu_push(f);
        }
        testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xFD]);
        let flags = [FpuFlags::DE, FpuFlags::IE, FpuFlags::SF, FpuFlags::OE, FpuFlags::C1];
        (cpu.fpu_get(0).get(), flags.map(|f| cpu.get_fpu_flag(f)))
    };
    let nearest = 0x037F;
    let none = [false; 5];
    // 4 - 2^-62 truncates to 3; as a double it would round to 4 first.
    let below_four = 0x4000_FFFF_FFFF_FFFF_FFFFu128;
    assert_eq!(scale(&[below_four, bits(1.0)], nearest), (bits(8.0), none));
    // A power of 0 or -0 isn't a denormal operand.
    assert_eq!(scale(&[bits(0.0), bits(1.5)], nearest), (bits(1.5), none));
    assert_eq!(scale(&[bits(-0.0), bits(1.5)], nearest), (bits(1.5), none));
    // A denormal power is 0, with DE.
    let de = [true, false, false, false, false];
    assert_eq!(scale(&[1, bits(1.5)], nearest), (bits(1.5), de));
    // DE also where the result is a zero's or an infinity's.
    assert_eq!(scale(&[1, bits(0.0)], nearest), (bits(0.0), de));
    assert_eq!(scale(&[bits(f64::INFINITY), 1], nearest), (bits(f64::INFINITY), de));
    // Overflow rounded toward 0: the largest finite number, C1 clear.
    let overflow = scale(&[bits(20000.0), bits(1.0)], nearest | 0x0C00);
    assert_eq!(overflow, (0x7FFE_FFFF_FFFF_FFFF_FFFF, [false, false, false, true, false]));
    // An empty ST(1): a stack underflow, the real indefinite in ST(0).
    let indefinite = 0xFFFF_C000_0000_0000_0000u128;
    let underflow = [false, true, true, false, false];
    assert_eq!(scale(&[bits(1.0)], nearest), (indefinite, underflow));
}

/// The sum of the doubles `a` and `b` rounded once to `bits` bits of
/// significand, to nearest and ties to even, worked out on integers.
/// The operands' exponents are within 60 of each other.
fn sum_rounded_to(a: f64, b: f64, bits: u32) -> f64 {
    let parts = |v: f64| {
        let w = v.to_bits();
        let man = (w & ((1 << 52) - 1) | 1 << 52) as i128;
        ((w >> 52 & 0x7FF) as i32, if v < 0.0 { -man } else { man })
    };
    let ((ea, ma), (eb, mb)) = (parts(a), parts(b));
    let low = ea.min(eb);
    let total = (ma << (ea - low)) + (mb << (eb - low));
    if total == 0 {
        return 0.0;
    }
    let (negative, mut man) = (total < 0, total.unsigned_abs());
    // The value is man * 2^(low - 1075).
    let mut exp = low - 1075;
    let len = 128 - man.leading_zeros();
    if len > bits {
        let cut = len - bits;
        let (half, rest) = (1u128 << (cut - 1), man & ((1u128 << cut) - 1));
        man >>= cut;
        exp += cut as i32;
        if rest > half || (rest == half && man & 1 == 1) {
            man += 1;
        }
    }
    let value = man as f64 * 2f64.powi(exp);
    if negative { -value } else { value }
}

/// The 80 bits' sum of the doubles `a` and `b` under `control`
/// (`F80::add`), and the double that is exactly it, if any.
fn wide_sum(control: u16, a: f64, b: f64) -> (F80, Option<f64>) {
    let (mut x, mut y) = (F80::new(), F80::new());
    x.set_f64(a);
    y.set_f64(b);
    x.add(y, control);
    let value = x.get_f64();
    let mut back = F80::new();
    back.set_f64(value);
    // (A double's own 80 bits; zero or normal, as `narrow_sum` gives.)
    let exact = back.st == x.st && (value == 0.0 || value.is_normal());
    (x, exact.then_some(value))
}

/// Whether `narrow_sum` takes a + b under `control` where its result is a
/// double: at 64 bits (and the reserved precision, which rounds as 64)
/// only where the double sum is exact, at 53 and 24 always.
fn narrow_takes(control: u16, a: f64, b: f64) -> bool {
    let (sum, part) = (a + b, a + b - a);
    let error = (a - (sum - part)) + (b - part);
    control & 0x0100 == 0 || error == 0.0
}

#[test]
fn narrow_sums_are_the_exact_sum_rounded_once() {
    use rust_dos::instructions::fpu::arithmetic::narrow_sum;
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut halfway = 0;
    for round in 0..400_000 {
        // Two doubles with exponents up to 60 apart; every other pair
        // made of few bits, whose sums land halfway between two singles
        // (or on one) far more often.
        let coarse = round % 2 == 0;
        let mut double = |exp: u64| {
            let man = if coarse { next() & 0xF_FF00_0010_0000 } else { next() & ((1 << 52) - 1) };
            f64::from_bits(next() & 1 << 63 | exp << 52 | man)
        };
        let base = 1023 - 30 + round % 60;
        let (a, b) = (double(base), double(base - 30 + round / 60 % 60));
        // Rounded to nearest: the integers' sum.
        for (control, bits) in [(0x027F, 53), (0x007F, 24)] {
            let expected = sum_rounded_to(a, b, bits);
            assert_eq!(
                narrow_sum(control, a, b).map(f64::to_bits),
                Some(expected.to_bits()),
                "{a:e} + {b:e} at {bits} bits"
            );
        }
        // Every precision and rounding: the 80 bits' sum where that is
        // a double, else none.
        for control in (0..16).map(|c| 0x007F | c << 8) {
            let (wide, exact) = wide_sum(control, a, b);
            let narrow = narrow_sum(control, a, b);
            assert_eq!(
                narrow.map(f64::to_bits),
                exact
                    .filter(|_| narrow_takes(control, a, b))
                    .map(f64::to_bits),
                "{a:e} + {b:e} at {control:04X}: {:020X}",
                wide.st
            );
        }
        if (a + b).to_bits() & 0x0FFF_FFFF == 0 {
            halfway += 1;
        }
    }
    assert!(
        halfway > 1000,
        "only {halfway} sums on a single or halfway between two"
    );
}

#[test]
fn narrow_sums_take_every_rounding_at_the_edges() {
    use rust_dos::instructions::fpu::arithmetic::narrow_sum;
    let min_single = f32::MIN_POSITIVE as f64;
    let values = [
        0.0,
        1.0,
        1.5,
        0.1,
        3.0,
        2f64.powi(-24),
        2f64.powi(-25),
        2f64.powi(-53),
        2f64.powi(-54),
        2f64.powi(-80),
        1.0 + 2f64.powi(-23),
        1.0 + 2f64.powi(-52),
        min_single,
        2f64.powi(-150),
        f64::MIN_POSITIVE,
        3.0 * f64::MIN_POSITIVE,
        2.5 * f64::MIN_POSITIVE,
        f64::MAX,
        f32::MAX as f64,
        1e300,
        1e-300,
        f64::INFINITY,
        f64::NAN,
    ];
    let signed: Vec<f64> = values.iter().flat_map(|&v| [v, -v]).collect();
    for &a in &signed {
        for &b in &signed {
            for control in (0..16).map(|c| 0x007F | c << 8) {
                let narrow = narrow_sum(control, a, b);
                if !a.is_finite() || !b.is_finite() {
                    assert_eq!(narrow, None, "{a:e} + {b:e} at {control:04X}");
                    continue;
                }
                let (wide, exact) = wide_sum(control, a, b);
                let exact = exact.filter(|_| narrow_takes(control, a, b));
                assert_eq!(
                    narrow.map(f64::to_bits),
                    exact.map(f64::to_bits),
                    "{a:e} + {b:e} at {control:04X}: {:020X}",
                    wide.st
                );
            }
        }
    }
    // Some by hand. A sum below the smallest normal single, which a 387
    // keeps with 24 bits and its 15 bits of exponent.
    assert_eq!(
        narrow_sum(0x007F, min_single, -(2f64.powi(-150))),
        Some(min_single - 2f64.powi(-150))
    );
    // Above a single's range, the same.
    assert!(narrow_sum(0x007F, 1e300, 1e300).is_some_and(|v| v.to_bits() & 0x1FFF_FFFF == 0));
    // 1 + 2^-24 at 24 bits: a tie, to even; chopped and down, 1; up, the
    // single above.
    let (one, tie, above) = (1.0, 2f64.powi(-24), 1.0 + 2f64.powi(-23));
    assert_eq!(narrow_sum(0x007F, one, tie), Some(one));
    assert_eq!(narrow_sum(0x0C7F, one, tie), Some(one));
    assert_eq!(narrow_sum(0x047F, one, tie), Some(one));
    assert_eq!(narrow_sum(0x087F, one, tie), Some(above));
    // Negative, down is away from 0.
    assert_eq!(narrow_sum(0x047F, -one, -tie), Some(-above));
    // 1 - 2^-80 at 53 bits: nearest 1, chopped the double below.
    let below = 1.0 - 2f64.powi(-53);
    assert_eq!(narrow_sum(0x027F, one, -(2f64.powi(-80))), Some(one));
    assert_eq!(narrow_sum(0x0E7F, one, -(2f64.powi(-80))), Some(below));
    // At 64 bits, an exact sum only.
    assert_eq!(narrow_sum(0x037F, one, tie), Some(one + tie));
    assert_eq!(narrow_sum(0x037F, one, 2f64.powi(-80)), None);
    // A cancellation is -0 only rounding down.
    assert_eq!(narrow_sum(0x037F, 1.5, -1.5).map(f64::to_bits), Some(0));
    assert_eq!(
        narrow_sum(0x077F, 1.5, -1.5).map(f64::to_bits),
        Some((-0.0f64).to_bits())
    );
    assert_eq!(
        narrow_sum(0x0C7F, -0.0, -0.0).map(f64::to_bits),
        Some((-0.0f64).to_bits())
    );
}

/// A whole number to a whole power, as a C runtime's `pow` puts it
/// together at 53 bits of precision (FYL2X, FRNDINT, FSUBR, F2XM1, FLD1,
/// FADDP, FSCALE): a 387 gives the exact power, because FYL2X and F2XM1
/// fill the register's 64 bits. From a host's doubles, 10^2 was
/// 99.99999999999997, which a program's conversion to an integer cut to
/// 99.
#[test]
fn pow_of_whole_numbers_is_exact() {
    const POW: [[u8; 2]; 11] = [
        [0xD9, 0xF1], // fyl2x
        [0xD9, 0xC0], // fld st(0)
        [0xD9, 0xFC], // frndint
        [0xDC, 0xE1], // fsubr st(1), st(0)
        [0xD9, 0xC9], // fxch st(1)
        [0xD9, 0xE0], // fchs
        [0xD9, 0xF0], // f2xm1
        [0xD9, 0xE8], // fld1
        [0xDE, 0xC1], // faddp st(1), st(0)
        [0xD9, 0xFD], // fscale
        [0xDD, 0xD9], // fstp st(1)
    ];
    let pairs = [
        (10.0, 2), (10.0, 3), (10.0, 15), (33.0, 3), (3.0, 5), (7.0, 3), (6.0, 4),
        (12.0, 5), (100.0, 4), (17.0, 6), (3.0, 20), (1.5, 7),
    ];
    for (x, n) in pairs {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.fpu_control = 0x027F;
        let (mut fy, mut fx) = (F80::new(), F80::new());
        fy.set_f64(n as f64);
        fx.set_f64(x);
        cpu.fpu_push(fy);
        cpu.fpu_push(fx);
        for code in POW {
            testrunners::run_fpu_code(&mut cpu, &code);
        }
        assert_eq!(cpu.fpu_get(0).get_f64(), f64::powi(x, n), "{x}^{n}");
    }
}
