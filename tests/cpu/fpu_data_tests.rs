use rust_dos::cpu::{Cpu, FPU_TAG_EMPTY};
use rust_dos::f80::F80;
use crate::testrunners;
use testrunners::run_cpu_code;

// Helper to check FPU top value
fn assert_top_f64(cpu: &Cpu, expected: f64) {
    let val = cpu.fpu_get(0).get_f64();
    assert!((val - expected).abs() < 0.0001, "Expected {}, got {}", expected, val);
}

#[track_caller]
fn assert_single_push(cpu: &Cpu) {
    assert_eq!(cpu.fpu_top, 7);
    assert_ne!(cpu.fpu_tags[7], FPU_TAG_EMPTY);
}

#[track_caller]
fn assert_popped(cpu: &Cpu) {
    assert_eq!(cpu.fpu_top, 0);
    assert_eq!(cpu.fpu_tags, [FPU_TAG_EMPTY; 8]);
}

#[test]
fn test_fld_fstp_float32() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;
    
    // Write 123.456 (f32) to memory
    let val_f32 = 123.456f32;
    cpu.bus.write_32(addr, val_f32.to_bits());

    // FLD DWORD PTR [1000] (D9 06 00 10)
    run_cpu_code(&mut cpu, &[0xD9, 0x06, 0x00, 0x10]);

    assert_single_push(&cpu);
    assert_eq!(cpu.fpu_get(0).get_f64(), f64::from(val_f32));
    assert_eq!(cpu.fpu_get(0).get(), 0x4005_F6E9_7900_0000_0000);

    // FSTP DWORD PTR [1004] (D9 1E 04 10)
    run_cpu_code(&mut cpu, &[0xD9, 0x1E, 0x04, 0x10]);

    // Verify memory at [1004]
    let read_back = f32::from_bits(cpu.bus.read_32(addr + 4));
    assert_eq!(read_back, val_f32);
    
    assert_popped(&cpu);
}

#[test]
fn test_fld_fstp_float64() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;

    // Write double precision PI
    let val_f64 = std::f64::consts::PI;
    cpu.bus.write_64(addr, val_f64.to_bits());

    // FLD QWORD PTR [1000] (DD 06 00 10)
    run_cpu_code(&mut cpu, &[0xDD, 0x06, 0x00, 0x10]);

    assert_single_push(&cpu);
    // The double has 53 significant bits. Its eleven new low bits
    // must be zero, unlike the extra precision of FLDPI.
    assert_eq!(cpu.fpu_get(0).get(), 0x4000_C90F_DAA2_2168_C000);
    assert_eq!(cpu.fpu_get(0).get_f64(), val_f64);

    // FSTP QWORD PTR [1008] (DD 1E 08 10)
    run_cpu_code(&mut cpu, &[0xDD, 0x1E, 0x08, 0x10]);

    // Verify
    let read_back = f64::from_bits(cpu.bus.read_64(addr + 8));
    assert_eq!(read_back, val_f64);
    assert_popped(&cpu);
}

#[test]
fn test_fld_fstp_float80() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;

    // 1.0 has just the explicit integer bit and a biased exponent of
    // 3FFFh. The significand comes first in guest memory.
    cpu.bus.write_64(addr, 0x8000_0000_0000_0000);
    cpu.bus.write_16(addr + 8, 0x3FFF);

    // FLD TBYTE PTR [1000] (DB 2E 00 10)
    run_cpu_code(&mut cpu, &[0xDB, 0x2E, 0x00, 0x10]);

    assert_single_push(&cpu);
    assert_eq!(cpu.fpu_get(0).get_f64(), 1.0);
    // FADD ST(0), ST(0) doubles the value and raises the exponent.
    run_cpu_code(&mut cpu, &[0xD8, 0xC0]);

    cpu.bus.write_64(0x1010, u64::MAX);
    cpu.bus.write_16(0x1018, u16::MAX);
    // FSTP TBYTE PTR [1010] (DB 3E 10 10)
    run_cpu_code(&mut cpu, &[0xDB, 0x3E, 0x10, 0x10]);

    assert_eq!(cpu.bus.read_64(0x1010), 0x8000_0000_0000_0000);
    assert_eq!(cpu.bus.read_16(0x1018), 0x4000);
    assert_popped(&cpu);
}

#[test]
fn test_integer_rounding_modes() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;
    
    // Load 1.6 onto stack
    let mut f = F80::new(); f.set_f64(1.6);
    cpu.fpu_push(f);

    // Default Control Word (0x037F) -> RC=00 (Round to Nearest)
    // FISTP WORD PTR [1000] (DF 1E 00 10)
    // 1.6 should round to 2
    run_cpu_code(&mut cpu, &[0xDF, 0x1E, 0x00, 0x10]);
    assert_eq!(cpu.bus.read_16(addr), 2);

    // Setup for Truncate Mode
    cpu.fpu_push(f); // Push 1.6 again
    // Set RC=11 (Truncate) -> Bits 10,11
    cpu.fpu_control |= 0x0C00; 

    // FISTP WORD PTR [1002]
    run_cpu_code(&mut cpu, &[0xDF, 0x1E, 0x02, 0x10]);
    // 1.6 truncated is 1
    assert_eq!(cpu.bus.read_16(addr + 2), 1);
}

#[test]
fn test_constants_loading() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));

    // D9 E8: FLD1
    run_cpu_code(&mut cpu, &[0xD9, 0xE8]);
    assert_top_f64(&cpu, 1.0);

    // D9 EB: FLDPI
    run_cpu_code(&mut cpu, &[0xD9, 0xEB]);
    assert_top_f64(&cpu, std::f64::consts::PI);
    
    // Stack should have 2 items. ST(0)=PI, ST(1)=1.0
    assert_eq!(cpu.fpu_get(1).get_f64(), 1.0);
}

/// FLDPI, FLDL2E, FLDL2T, FLDLG2 and FLDLN2 (D9 EB, EA, E9, EC and ED),
/// with the 80 bits that a 387 or later FPU pushes for each rounding
/// control: to nearest, down, up and toward zero (Intel SDM,
/// FLD1/FLDL2T/...).
const CONSTANTS: [(&str, u8, [u128; 4]); 5] = [
    (
        "FLDPI",
        0xEB,
        [
            0x4000_C90F_DAA2_2168_C235,
            0x4000_C90F_DAA2_2168_C234,
            0x4000_C90F_DAA2_2168_C235,
            0x4000_C90F_DAA2_2168_C234,
        ],
    ),
    (
        "FLDL2E",
        0xEA,
        [
            0x3FFF_B8AA_3B29_5C17_F0BC,
            0x3FFF_B8AA_3B29_5C17_F0BB,
            0x3FFF_B8AA_3B29_5C17_F0BC,
            0x3FFF_B8AA_3B29_5C17_F0BB,
        ],
    ),
    (
        "FLDL2T",
        0xE9,
        [
            0x4000_D49A_784B_CD1B_8AFE,
            0x4000_D49A_784B_CD1B_8AFE,
            0x4000_D49A_784B_CD1B_8AFF,
            0x4000_D49A_784B_CD1B_8AFE,
        ],
    ),
    (
        "FLDLG2",
        0xEC,
        [
            0x3FFD_9A20_9A84_FBCF_F799,
            0x3FFD_9A20_9A84_FBCF_F798,
            0x3FFD_9A20_9A84_FBCF_F799,
            0x3FFD_9A20_9A84_FBCF_F798,
        ],
    ),
    (
        "FLDLN2",
        0xED,
        [
            0x3FFE_B172_17F7_D1CF_79AC,
            0x3FFE_B172_17F7_D1CF_79AB,
            0x3FFE_B172_17F7_D1CF_79AC,
            0x3FFE_B172_17F7_D1CF_79AB,
        ],
    ),
];

#[test]
fn constants_are_rounded_by_the_rounding_control() {
    for (name, opcode, values) in CONSTANTS {
        for (rc, want) in values.into_iter().enumerate() {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            cpu.fpu_control = 0x037F | (rc as u16) << 10;
            run_cpu_code(&mut cpu, &[0xD9, opcode]);
            let got = cpu.fpu_get(0).get();
            assert_eq!(got, want, "{name} with RC {rc}: {got:#x}");
        }
    }
}

/// The host's own x87, on a 64-bit x86 host, pushes the same 80 bits as
/// the table: the table is what a real FPU does.
#[cfg(target_arch = "x86_64")]
#[test]
fn constants_match_the_hosts_fpu() {
    fn host(opcode: u8, rc: u16) -> u128 {
        let control: u16 = 0x037F | rc << 10;
        let mut saved = 0u16;
        let mut out = [0u8; 10];
        macro_rules! load {
            ($ins:literal) => {
                // SAFETY: the x87 stack is empty between calls. The
                // constant is pushed and stored with FSTP, which empties
                // it again, and the control word is put back.
                unsafe {
                    std::arch::asm!(
                        "fnstcw word ptr [{saved}]",
                        "fldcw word ptr [{control}]",
                        $ins,
                        "fstp tbyte ptr [{out}]",
                        "fldcw word ptr [{saved}]",
                        saved = in(reg) &mut saved,
                        control = in(reg) &control,
                        out = in(reg) out.as_mut_ptr(),
                    )
                }
            };
        }
        match opcode {
            0xEB => load!("fldpi"),
            0xEA => load!("fldl2e"),
            0xE9 => load!("fldl2t"),
            0xEC => load!("fldlg2"),
            _ => load!("fldln2"),
        }
        let mut bytes = [0u8; 16];
        bytes[..10].copy_from_slice(&out);
        u128::from_le_bytes(bytes)
    }
    for (name, opcode, values) in CONSTANTS {
        for (rc, want) in values.into_iter().enumerate() {
            let got = host(opcode, rc as u16);
            assert_eq!(got, want, "{name} with RC {rc} on the host: {got:#x}");
        }
    }
}

#[test]
fn test_fxch_swap() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    
    // Push 1.0, then 2.0
    let mut f1 = F80::new(); f1.set_f64(1.0);
    let mut f2 = F80::new(); f2.set_f64(2.0);
    cpu.fpu_push(f1); // ST(1)
    cpu.fpu_push(f2); // ST(0)

    assert_top_f64(&cpu, 2.0);

    // D9 C9: FXCH ST(1)
    run_cpu_code(&mut cpu, &[0xD9, 0xC9]);

    // Now ST(0) should be 1.0
    assert_top_f64(&cpu, 1.0);
    // ST(1) should be 2.0
    assert_eq!(cpu.fpu_get(1).get_f64(), 2.0);
}

#[test]
fn fxch_st0_changes_nothing() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let mut f1 = F80::new(); f1.set_f64(1.0);
    let mut f2 = F80::new(); f2.set_f64(2.0);
    cpu.fpu_push(f1);
    cpu.fpu_push(f2);

    // D9 C8: FXCH ST(0)
    run_cpu_code(&mut cpu, &[0xD9, 0xC8]);

    assert_top_f64(&cpu, 2.0);
    assert_eq!(cpu.fpu_get(1).get_f64(), 1.0);
}

#[test]
fn test_undocumented_fstp_and_ffreep() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    for value in [1.0, 2.0, 3.0] {
        let mut f = F80::new();
        f.set_f64(value);
        cpu.fpu_push(f);
    }

    // D9 D9: FSTP ST(1) in its undocumented form (TFX pops with D9 D8)
    run_cpu_code(&mut cpu, &[0xD9, 0xD9]);
    assert_top_f64(&cpu, 3.0);
    assert_eq!(cpu.fpu_get(1).get_f64(), 1.0);

    // DF C0: FFREEP ST(0), free and pop
    run_cpu_code(&mut cpu, &[0xDF, 0xC0]);
    assert_top_f64(&cpu, 1.0);
    assert_eq!(cpu.fpu_tags[cpu.fpu_get_phys_index(7)], FPU_TAG_EMPTY);
}

#[test]
fn test_fild_integer_load() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;

    // Write -500 (Int16) to memory
    // -500 = 0xFE0C
    cpu.bus.write_16(addr, 0xFE0C);

    // DF 06 00 10: FILD WORD PTR [1000]
    run_cpu_code(&mut cpu, &[0xDF, 0x06, 0x00, 0x10]);

    assert_top_f64(&cpu, -500.0);
}

#[test]
fn test_fbstp_bcd_store() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;

    // Load 123.0 onto stack
    let mut f = F80::new(); f.set_f64(123.0);
    cpu.fpu_push(f);

    // Fill even the unused digits and sign with nonzero bytes.
    for i in 0..10 {
        cpu.bus.write_8(addr + i, 0xA5);
    }
    // DF 36 00 10: FBSTP TBYTE PTR [1000]
    run_cpu_code(&mut cpu, &[0xDF, 0x36, 0x00, 0x10]);

    let bytes = std::array::from_fn(|i| cpu.bus.read_8(addr + i));
    assert_eq!(bytes, [0x23, 0x01, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn test_fbld_bcd_load() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;

    // -1234567890 as packed BCD: sign in bit 7 of byte 9
    let bcd = [0x90, 0x78, 0x56, 0x34, 0x12, 0x00, 0x00, 0x00, 0x00, 0x80];
    for (i, b) in bcd.iter().enumerate() {
        cpu.bus.write_8(addr + i, *b);
    }

    // DF 26 00 10: FBLD TBYTE PTR [1000]
    run_cpu_code(&mut cpu, &[0xDF, 0x26, 0x00, 0x10]);

    assert_top_f64(&cpu, -1234567890.0);
}

#[test]
fn fbld_keeps_the_last_digit_of_the_largest_negative_packed_magnitude() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let addr = 0x1000;

    // -999999999999999999: 18 digits, more than an f64 holds exactly
    let bcd = [0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x99, 0x80];
    for (i, b) in bcd.iter().enumerate() {
        cpu.bus.write_8(addr + i, *b);
    }

    // DF 26 00 10: FBLD TBYTE PTR [1000]
    run_cpu_code(&mut cpu, &[0xDF, 0x26, 0x00, 0x10]);
    assert_single_push(&cpu);
    // The magnitude is one below 10^18. With exponent 59, that
    // difference is 16 in the 64-bit significand.
    assert_eq!(cpu.fpu_get(0).get(), 0xC03A_DE0B_6B3A_763F_FFF0);
    // DF 36 10 10: FBSTP TBYTE PTR [1010]
    run_cpu_code(&mut cpu, &[0xDF, 0x36, 0x10, 0x10]);

    for (i, b) in bcd.iter().enumerate() {
        assert_eq!(cpu.bus.read_8(addr + 0x10 + i), *b, "byte {}", i);
    }
    assert_popped(&cpu);
}

/// FLD TBYTE of (sign << 15 | exponent, significand), then `store`, an
/// instruction that stores ST(0) at [1010]; whether it set IE.
fn store_extended(se: u16, man: u64, store: &[u8]) -> (Box<Cpu>, bool) {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_64(0x1000, man);
    cpu.bus.write_16(0x1008, se);
    // DB 2E 00 10: FLD TBYTE PTR [1000]
    run_cpu_code(&mut cpu, &[0xDB, 0x2E, 0x00, 0x10]);
    run_cpu_code(&mut cpu, store);
    let ie = cpu.get_fpu_flag(rust_dos::cpu::FpuFlags::IE);
    (cpu, ie)
}

// DF 1E 10 10: FISTP WORD PTR [1010]
const FISTP16: [u8; 4] = [0xDF, 0x1E, 0x10, 0x10];
// DB 1E 10 10: FISTP DWORD PTR [1010]
const FISTP32: [u8; 4] = [0xDB, 0x1E, 0x10, 0x10];
// DF 3E 10 10: FISTP QWORD PTR [1010]
const FISTP64: [u8; 4] = [0xDF, 0x3E, 0x10, 0x10];
// DF 36 10 10: FBSTP TBYTE PTR [1010]
const FBSTP: [u8; 4] = [0xDF, 0x36, 0x10, 0x10];

/// Integers that don't fit (and infinities and NaNs) store the integer
/// indefinite, the smallest negative integer, with IE set, as an x87 with
/// its exceptions masked does (the expected values are an x87's).
#[test]
fn test_fistp_out_of_range_stores_the_indefinite() {
    // (FLD's sign and exponent, its significand, the store, how many bits
    // it stores, and what it stores.)
    #[rustfmt::skip]
    let cases: [(u16, u64, &[u8; 4], u32, u64); 8] = [
        (0x400E, 0x9C40_0000_0000_0000, &FISTP16, 16, 0x8000), // 40000
        (0xC00E, 0x9C40_0000_0000_0000, &FISTP16, 16, 0x8000), // -40000
        (0x401E, 0xB2D0_5E00_0000_0000, &FISTP32, 32, 0x8000_0000), // 3e9
        (0x7FFF, 0xC000_0000_0000_0000, &FISTP32, 32, 0x8000_0000), // a NaN
        (0x7FFF, 0x8000_0000_0000_0000, &FISTP16, 16, 0x8000), // infinity
        (0x403F, 0x8000_0000_0000_0000, &FISTP64, 64, 0x8000_0000_0000_0000), // 2^64
        (0x3FFF + 200, 0x8000_0000_0000_0000, &FISTP64, 64, 0x8000_0000_0000_0000), // 2^200
        (0x7FFF, 0xC000_0000_0000_0000, &FISTP64, 64, 0x8000_0000_0000_0000), // a NaN
    ];
    for (se, man, store, bits, want) in cases {
        let (cpu, ie) = store_extended(se, man, store);
        assert_eq!(
            cpu.bus.read_64(0x1010) & u64::MAX >> (64 - bits),
            want,
            "{:04X}:{:016X}",
            se,
            man
        );
        assert!(ie, "IE for {:04X}:{:016X}", se, man);
    }
    // The ones that fit set no IE.
    let (cpu, ie) = store_extended(0xC00E, 0x9C40_0000_0000_0000, &FISTP32);
    assert_eq!(cpu.bus.read_32(0x1010), 0xFFFF_63C0);
    assert!(!ie);
}

/// FISTP QWORD stores the register's 64-bit integer whole: FILD QWORD,
/// FISTP QWORD copies any integer (a double has only 53 bits of it).
#[test]
fn test_fild_fistp_qword_keeps_all_64_bits() {
    // Signed integer and its exact extended representation. In
    // particular, -1 and the most negative integer have the same
    // significand but exponents 63 apart.
    for (value, extended) in [
        (0x1234_5678_90AB_CDEF, 0x403B_91A2_B3C4_855E_6F78),
        (0x8000_0000_0000_0000, 0xC03E_8000_0000_0000_0000),
        (0x7FFF_FFFF_FFFF_FFFF, 0x403D_FFFF_FFFF_FFFF_FFFE),
        (0xFFFF_FFFF_FFFF_FFFF, 0xBFFF_8000_0000_0000_0000),
    ] {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.write_64(0x1000, value);
        // DF 2E 00 10: FILD QWORD PTR [1000]
        run_cpu_code(&mut cpu, &[0xDF, 0x2E, 0x00, 0x10]);
        assert_eq!(cpu.fpu_get(0).get(), extended, "FILD {value:#018x}");
        run_cpu_code(&mut cpu, &FISTP64);
        assert_eq!(cpu.bus.read_64(0x1010), value, "FISTP {value:#018x}");
    }
}

/// FBSTP rounds as the control word says (to nearest here), and stores the
/// packed BCD indefinite for what has more than 18 digits, an infinity or a
/// NaN, with IE set (the expected bytes are an x87's).
#[test]
fn test_fbstp_rounds_and_stores_the_indefinite() {
    let indefinite = [0, 0, 0, 0, 0, 0, 0, 0xC0, 0xFF, 0xFF];
    #[rustfmt::skip]
    let cases: [(u16, u64, [u8; 10], bool); 8] = [
        (0x4000, 0xA000_0000_0000_0000, [2, 0, 0, 0, 0, 0, 0, 0, 0, 0], false), // 2.5
        (0x4000, 0xE000_0000_0000_0000, [4, 0, 0, 0, 0, 0, 0, 0, 0, 0], false), // 3.5
        (0xBFFE, 0xC000_0000_0000_0000, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0x80], false), // -0.75
        (0x403A, 0xDE0B_6B3A_7640_0000, indefinite, true), // 10^18
        (0x403F, 0x8000_0000_0000_0000, indefinite, true), // 2^64
        (0x3FFF + 200, 0x8000_0000_0000_0000, indefinite, true), // 2^200
        (0x7FFF, 0x8000_0000_0000_0000, indefinite, true), // infinity
        (0x7FFF, 0xC000_0000_0000_0000, indefinite, true), // a NaN
    ];
    for (se, man, want, want_ie) in cases {
        let (cpu, ie) = store_extended(se, man, &FBSTP);
        let got: Vec<u8> = (0..10).map(|i| cpu.bus.read_8(0x1010 + i)).collect();
        assert_eq!(got, want, "{:04X}:{:016X}", se, man);
        assert_eq!(ie, want_ie, "IE for {:04X}:{:016X}", se, man);
    }
}

/// 80-bit values stored as doubles round to nearest, ties to even, as an
/// x87 with its default control word stores them (the expected doubles are
/// what FLD TBYTE, FSTP QWORD gave on an x87).
#[test]
fn test_fstp_float64_rounds_to_nearest() {
    let cases: [(u16, u64, u64); 7] = [
        (0x3FFF, 0x8000_0000_0000_0001, 0x3FF0_0000_0000_0000), // 1 + 2^-63
        (0x3FFF, 0x8000_0000_0000_0400, 0x3FF0_0000_0000_0000), // a tie, even below
        (0x3FFF, 0x8000_0000_0000_0C00, 0x3FF0_0000_0000_0002), // a tie, odd below
        (0x3FFF, 0x8000_0000_0000_0401, 0x3FF0_0000_0000_0001), // just over a tie
        (0x3FFF, 0xFFFF_FFFF_FFFF_FFFF, 0x4000_0000_0000_0000), // up into 2
        (0x43FE, 0xFFFF_FFFF_FFFF_FFFF, 0x7FF0_0000_0000_0000), // up past the largest
        (0xC005, 0xA5A5_A5A5_A5A5_A5A5, 0xC054_B4B4_B4B4_B4B5), // -41.29...
    ];
    for (se, man, want) in cases {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.write_64(0x1000, man);
        cpu.bus.write_16(0x1008, se);
        // DB 2E 00 10: FLD TBYTE PTR [1000]
        run_cpu_code(&mut cpu, &[0xDB, 0x2E, 0x00, 0x10]);
        // DD 1E 10 10: FSTP QWORD PTR [1010]
        run_cpu_code(&mut cpu, &[0xDD, 0x1E, 0x10, 0x10]);
        assert_eq!(cpu.bus.read_64(0x1010), want, "{:04X}:{:016X}", se, man);
    }
}

/// 0.1 + 0.2 adds in 80 bits exactly and rounds up when stored as a
/// double: 0.30000000000000004 on an x87.
#[test]
fn test_sum_stored_as_double_rounds_to_nearest() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_64(0x1000, 0.1f64.to_bits());
    cpu.bus.write_64(0x1008, 0.2f64.to_bits());
    // DD 06 00 10: FLD QWORD PTR [1000]
    run_cpu_code(&mut cpu, &[0xDD, 0x06, 0x00, 0x10]);
    // DC 06 08 10: FADD QWORD PTR [1008]
    run_cpu_code(&mut cpu, &[0xDC, 0x06, 0x08, 0x10]);
    // DD 1E 10 10: FSTP QWORD PTR [1010]
    run_cpu_code(&mut cpu, &[0xDD, 0x1E, 0x10, 0x10]);
    assert_eq!(cpu.bus.read_64(0x1010), 0x3FD3_3333_3333_3334);
}

/// FISTP QWORD of 3 - 2^-60 under chop stores 2, as an x87 does: from the
/// 80 bits, not from their double (3.0).
#[test]
fn test_fistp_int64_chops_the_80_bits() {
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_64(0x1000, 0xBFFF_FFFF_FFFF_FFF0);
    cpu.bus.write_16(0x1008, 0x4000);
    cpu.bus.write_16(0x1020, 0x0F7F);
    // D9 2E 20 10: FLDCW [1020]
    run_cpu_code(&mut cpu, &[0xD9, 0x2E, 0x20, 0x10]);
    // DB 2E 00 10: FLD TBYTE PTR [1000]
    run_cpu_code(&mut cpu, &[0xDB, 0x2E, 0x00, 0x10]);
    // DF 3E 10 10: FISTP QWORD PTR [1010]
    run_cpu_code(&mut cpu, &[0xDF, 0x3E, 0x10, 0x10]);
    assert_eq!(cpu.bus.read_64(0x1010), 2);
}
/// FISTP of a value that doesn't fit, or of a NaN, is an invalid operation:
/// with it masked the FPU stores the integer indefinite and sets IE.
#[test]
fn test_fistp_stores_the_integer_indefinite() {
    use rust_dos::cpu::FpuFlags;
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    let store = |cpu: &mut Cpu, value: f64, code: &[u8]| {
        cpu.set_fpu_flags(FpuFlags::empty());
        let mut f = F80::new();
        f.set_f64(value);
        cpu.fpu_push(f);
        run_cpu_code(cpu, code);
        cpu.get_fpu_flags().contains(FpuFlags::IE)
    };
    // DF 1E 00 10: FISTP WORD PTR [1000]
    assert!(store(&mut cpu, 40000.0, &[0xDF, 0x1E, 0x00, 0x10]));
    assert_eq!(cpu.bus.read_16(0x1000), 0x8000);
    assert!(!store(&mut cpu, -32768.0, &[0xDF, 0x1E, 0x00, 0x10]));
    assert_eq!(cpu.bus.read_16(0x1000), 0x8000);
    assert!(!store(&mut cpu, -1.0, &[0xDF, 0x1E, 0x00, 0x10]));
    assert_eq!(cpu.bus.read_16(0x1000), 0xFFFF);
    // DB 1E 04 10: FISTP DWORD PTR [1004]
    assert!(store(&mut cpu, 3e9, &[0xDB, 0x1E, 0x04, 0x10]));
    assert_eq!(cpu.bus.read_32(0x1004), 0x8000_0000);
    // DF 3E 08 10: FISTP QWORD PTR [1008]
    assert!(store(&mut cpu, f64::NAN, &[0xDF, 0x3E, 0x08, 0x10]));
    assert_eq!(cpu.bus.read_64(0x1008), 0x8000_0000_0000_0000);
    assert!(store(&mut cpu, f64::INFINITY, &[0xDF, 0x3E, 0x08, 0x10]));
    assert!(!store(&mut cpu, -9.223_372_036_854_776e18, &[0xDF, 0x3E, 0x08, 0x10]));
    assert_eq!(cpu.bus.read_64(0x1008), 0x8000_0000_0000_0000);
}

/// -(2^63 + 1) doesn't fit a qword, though its double (-2^63) does.
#[test]
fn test_fistp_int64_past_its_range_from_the_80_bits() {
    use rust_dos::cpu::FpuFlags;
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    cpu.bus.write_64(0x1000, 0x8000_0000_0000_0001);
    cpu.bus.write_16(0x1008, 0xC000 | (16383 + 63));
    cpu.set_fpu_flags(FpuFlags::empty());
    // DB 2E 00 10: FLD TBYTE PTR [1000]
    run_cpu_code(&mut cpu, &[0xDB, 0x2E, 0x00, 0x10]);
    // DF 3E 10 10: FISTP QWORD PTR [1010]
    run_cpu_code(&mut cpu, &[0xDF, 0x3E, 0x10, 0x10]);
    assert_eq!(cpu.bus.read_64(0x1010), 0x8000_0000_0000_0000);
    assert!(cpu.get_fpu_flags().contains(FpuFlags::IE));
}

#[test]
fn infinity_has_the_integer_bit() {
    // A double's infinity (and NaN) in 80 bits has the integer bit set, as
    // the 387 makes it; DJGPP's printf says "nan" for one without it.
    for (value, top) in [(f64::INFINITY, 0x7FFFu16), (f64::NEG_INFINITY, 0xFFFF), (f64::NAN, 0x7FFF)] {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.write_32(0x1000, value.to_bits() as u32);
        cpu.bus.write_32(0x1004, (value.to_bits() >> 32) as u32);

        // FLD QWORD PTR [1000], FSTP TBYTE PTR [1010]
        run_cpu_code(&mut cpu, &[0xDD, 0x06, 0x00, 0x10]);
        run_cpu_code(&mut cpu, &[0xDB, 0x3E, 0x10, 0x10]);

        let mantissa = cpu.bus.read_32(0x1010) as u64 | (cpu.bus.read_32(0x1014) as u64) << 32;
        assert_eq!(cpu.bus.read_16(0x1018), top, "{value}");
        if value.is_nan() {
            assert_eq!(mantissa, 0xC000_0000_0000_0000, "{value}");
        } else {
            assert_eq!(mantissa, 0x8000_0000_0000_0000, "{value}");
        }

        // FLD TBYTE PTR [1010] gives the value back.
        run_cpu_code(&mut cpu, &[0xDB, 0x2E, 0x10, 0x10]);
        let back = cpu.fpu_get(0).get_f64();
        assert!(back.is_nan() == value.is_nan() && (value.is_nan() || back == value), "{value}: {back}");
    }
}

#[test]
fn fst_sti_and_fxch_make_their_registers_valid() {
    let push = |cpu: &mut Cpu, v: f64| {
        let mut f = F80::new();
        f.set_f64(v);
        cpu.fpu_push(f);
    };
    // FST ST(2) (DD D2), FSTP ST(2) (DD DA) and its alias DF D2, from 3.0
    // into an empty ST(2).
    for (code, pops) in [([0xDD, 0xD2], 0), ([0xDD, 0xDA], 1), ([0xDF, 0xD2], 1)] {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        push(&mut cpu, 3.0);
        testrunners::run_fpu_code(&mut cpu, &code);
        assert_eq!(cpu.fpu_get(2 - pops).get_f64(), 3.0, "{code:02X?}");
    }

    // FXCH ST(1) with ST(1) empty: ST(0) the indefinite, ST(1) the value,
    // both valid, IE and SF.
    let mut cpu = Cpu::new(std::path::PathBuf::from("."));
    push(&mut cpu, 3.0);
    testrunners::run_fpu_code(&mut cpu, &[0xD9, 0xC9]);
    assert_eq!(cpu.fpu_get(0).get(), 0xFFFF_C000_0000_0000_0000);
    assert_eq!(cpu.fpu_get(1).get_f64(), 3.0);
    let physical = |i: usize| (cpu.fpu_top + i) & 7;
    assert_ne!(cpu.fpu_tags[physical(0)], FPU_TAG_EMPTY);
    assert_ne!(cpu.fpu_tags[physical(1)], FPU_TAG_EMPTY);
    assert!(cpu.get_fpu_flag(rust_dos::cpu::FpuFlags::IE | rust_dos::cpu::FpuFlags::SF));
}
