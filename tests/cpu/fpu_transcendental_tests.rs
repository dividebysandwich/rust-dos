use rust_dos::cpu::{Cpu, FpuFlags};
use rust_dos::f80::F80;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4, PI};

use crate::testrunners;
use testrunners::run_cpu_code;

// Helper to push values
fn push_val(cpu: &mut Cpu, val: f64) {
    let mut f = F80::new();
    f.set_f64(val);
    cpu.fpu_push(f);
}

// Helper to assert float equality with epsilon
fn assert_f64_eq(val: f64, expected: f64, message: &str) {
    let diff = (val - expected).abs();
    assert!(diff < 0.00001, "{}: Expected {}, got {}", message, expected, val);
}

#[test]
fn test_fsin_sine_wave() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // 1. Test sin(PI/2) = 1.0
    push_val(&mut cpu, FRAC_PI_2);
    // D9 FE: FSIN
    run_cpu_code(&mut cpu, &[0xD9, 0xFE]);
    
    assert_f64_eq(cpu.fpu_get(0).get_f64(), 1.0, "sin(PI/2) should be 1.0");
    assert!(!cpu.get_fpu_flag(FpuFlags::C2)); // C2 Cleared on success

    // 2. Test sin(PI) ≈ 0.0
    push_val(&mut cpu, PI);
    run_cpu_code(&mut cpu, &[0xD9, 0xFE]);
    
    assert_f64_eq(cpu.fpu_get(0).get_f64(), 0.0, "sin(PI) should be ~0.0");
}

#[test]
fn test_fcos_cosine_wave() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // 1. Test cos(0) = 1.0
    push_val(&mut cpu, 0.0);
    // D9 FF: FCOS
    run_cpu_code(&mut cpu, &[0xD9, 0xFF]);

    assert_f64_eq(cpu.fpu_get(0).get_f64(), 1.0, "cos(0) should be 1.0");

    // 2. Test cos(PI) = -1.0
    push_val(&mut cpu, PI);
    run_cpu_code(&mut cpu, &[0xD9, 0xFF]);
    
    assert_f64_eq(cpu.fpu_get(0).get_f64(), -1.0, "cos(PI) should be -1.0");
}

#[test]
fn test_fsincos_simultaneous() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // Compute sin and cos of PI/4 (both should be ~0.7071)
    // Stack: Top -> PI/4
    push_val(&mut cpu, FRAC_PI_4);

    // D9 FB: FSINCOS
    // Expected behavior: 
    // 1. Calculate Sin and Cos.
    // 2. ST(0) becomes Cos.
    // 3. ST(1) becomes Sin. (Stack grows by 1)
    run_cpu_code(&mut cpu, &[0xD9, 0xFB]);

    // Check Cosine at ST(0)
    assert_f64_eq(cpu.fpu_get(0).get_f64(), FRAC_1_SQRT_2, "ST(0) should be Cosine");
    
    // Check Sine at ST(1)
    assert_f64_eq(cpu.fpu_get(1).get_f64(), FRAC_1_SQRT_2, "ST(1) should be Sine");
    
    // Check C2 cleared
    assert!(!cpu.get_fpu_flag(FpuFlags::C2));
}

#[test]
fn test_fptan_partial_tangent() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // tan(PI/4) = 1.0
    push_val(&mut cpu, FRAC_PI_4);

    // D9 F2: FPTAN
    // Expected behavior:
    // 1. Replace ST(0) with tan(ST(0)) -> 1.0
    // 2. Push 1.0 onto stack.
    // Final: ST(0)=1.0 (The constant), ST(1)=1.0 (The result)
    run_cpu_code(&mut cpu, &[0xD9, 0xF2]);

    assert_f64_eq(cpu.fpu_get(0).get_f64(), 1.0, "ST(0) should be the pushed 1.0 constant");
    assert_f64_eq(cpu.fpu_get(1).get_f64(), 1.0, "ST(1) should be tan(PI/4)");
}

#[test]
fn test_fpatan_arctangent_coordinate() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // FPATAN calculates atan2(Y, X) = atan2(ST(1), ST(0))
    // Let's compute angle of (1, 1) which is PI/4 (45 degrees)
    
    push_val(&mut cpu, 1.0); // Y (will become ST(1))
    push_val(&mut cpu, 1.0); // X (will become ST(0))

    // D9 F3: FPATAN
    // Result stored in ST(1), ST(0) popped.
    run_cpu_code(&mut cpu, &[0xD9, 0xF3]);

    // Stack should shrink by 1
    // New ST(0) holds the result
    assert_f64_eq(cpu.fpu_get(0).get_f64(), FRAC_PI_4, "atan2(1,1) should be PI/4");
    
    // Previous ST(0) should be gone (Tag empty)
    // Note: cpu.fpu_pop() moves the top pointer, but we access physical slots to check tags usually.
    // For this test, just ensuring the value is right is sufficient.
}

#[test]
fn test_fpatan_negative_coordinates() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // atan2(-1.0, -1.0) should be -3*PI/4 (-135 degrees)
    push_val(&mut cpu, -1.0); // Y
    push_val(&mut cpu, -1.0); // X

    run_cpu_code(&mut cpu, &[0xD9, 0xF3]);

    let expected = -3.0 * FRAC_PI_4;
    assert_f64_eq(cpu.fpu_get(0).get_f64(), expected, "atan2(-1,-1) should be -3PI/4");
}

/// F2XM1, FYL2X and FYL2XP1 give what a real CPU gave for the same
/// registers and control word (data/x87-transcendental.md): the 64 bits to
/// one unit in the last place, and the exception flags. From a host's
/// doubles, 11 of the 64 bits were missing, PE stayed clear, and a denormal
/// counted as a zero.
#[test]
fn a_real_cpus_transcendental_results() {
    let register = |text: &str| {
        let (top, mantissa) = text.split_once('.').unwrap();
        let top = u128::from_str_radix(top, 16).unwrap();
        top << 64 | u128::from_str_radix(mantissa, 16).unwrap()
    };
    // A register's place among those of its sign.
    let place = |bits: u128| {
        let exponent = (bits >> 64 & 0x7FFF) as i128;
        let mantissa = (bits as u64) as i128;
        let magnitude = ((exponent - 1).max(0) << 63) + mantissa;
        if bits >> 79 != 0 { -magnitude } else { magnitude }
    };
    let (mut same, mut lines) = (0, 0);
    for line in include_str!("data/x87-transcendental.txt").lines() {
        // A STATE line has its control word, 37F, left out, both registers
        // for every instruction, and the tag word at its end.
        let state = line.starts_with("STATE ");
        let plain = line.strip_prefix("STATE ").map(|rest| rest.replacen(' ', " 37F ", 1));
        let mut fields: Vec<&str> = plain.as_deref().unwrap_or(line).split(' ').collect();
        let tags = state.then(|| u16::from_str_radix(fields.pop().unwrap(), 16).unwrap());
        let (code, two) = match fields[0] {
            "F2XM1" => ([0xD9, 0xF0], false),
            "FYL2X" => ([0xD9, 0xF1], true),
            "FYL2XP1" => ([0xD9, 0xF9], true),
            _ => continue,
        };
        let two = two || state;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.fpu_control = u16::from_str_radix(fields[1], 16).unwrap();
        // An empty register is a -.
        let empty: Vec<bool> = fields.iter().map(|&text| text == "-").collect();
        let mut push = |text: &str| {
            let mut value = F80::new();
            value.set(if text == "-" { 0 } else { register(text) });
            cpu.fpu_push(value);
        };
        if two {
            push(fields[3]);
        }
        push(fields[2]);
        if empty[2] {
            testrunners::run_fpu_code(&mut cpu, &[0xDD, 0xC0]); // ffree st(0)
        }
        if two && empty[3] {
            testrunners::run_fpu_code(&mut cpu, &[0xDD, 0xC1]); // ffree st(1)
        }
        // C1 is cleared where it isn't set.
        cpu.set_fpu_flag(FpuFlags::C1, true);
        testrunners::run_fpu_code(&mut cpu, &code);
        let want = register(fields[fields.len() - 2]);
        let flags = u16::from_str_radix(fields[fields.len() - 1], 16).unwrap();
        let got = cpu.fpu_get(0).get();
        assert_eq!(got >> 79, want >> 79, "{line}: {got:020X}");
        let apart = (place(got) - place(want)).abs();
        // Only a result that was rounded may differ.
        let allowed = (flags & 0x20 != 0) as i128;
        assert!(apart <= allowed, "{line}: {got:020X}");
        // The exception flags and SF, and C1 where nothing was rounded.
        let compared = if flags & 0x20 == 0 { 0x27F } else { 0x7F };
        let status = cpu.get_fpu_flags().bits();
        assert_eq!(status & compared, flags & compared, "{line}: status {status:04X}");
        if let Some(tags) = tags {
            // What was popped, and that the result's register is in use.
            let top = flags >> 11 & 7;
            assert_eq!(cpu.fpu_top as u16 & 7, top, "{line}");
            for i in 0..8 {
                let empty = tags >> (2 * ((top + i) & 7)) & 3 == 3;
                assert_eq!(cpu.fpu_is_empty(i as usize), empty, "{line}: ST({i})");
            }
        }
        same += (apart == 0) as u32;
        lines += 1;
    }
    assert_eq!(lines, 2762);
    assert!(same * 100 > lines * 98, "{same} of {lines} are the same");
}
