use super::tests::{draw_rows, dynamic, same_as_generic, two_unit_state};
use super::*;

/// The registers of the built-in Direct3D HAL's triangles with the most
/// area in Omikron's first dialogue on a Voodoo3: fbzMode, fbzColorPath,
/// alphaMode, fogMode and the textureMode of TMU 0 and TMU 1, and the
/// units drawn with (`units`: TMU 0 ignores TMU 1). They are the card's in
/// the game, with fbzMode's dither bits as the HAL sets them (2x2, no
/// subtraction). Every one of them was drawn by the generic pipeline
/// before V16-V19.
const DIALOGUE: [([u32; 6], usize, usize); 4] = [
    (
        [
            0x14B91,
            0x0C00_2401,
            0x0004_4410,
            0,
            0x0C26_1A0F,
            0x0422_10C0,
        ],
        1,
        VariantId::V16 as usize,
    ),
    (
        [
            0x14B91,
            0x0C00_2401,
            0x0004_6010,
            0,
            0x0C26_1A0F,
            0x0422_10C0,
        ],
        1,
        VariantId::V17 as usize,
    ),
    (
        [0x04B81, 0x0400_0000, 0x0004_6010, 0, 0, 0],
        0,
        VariantId::V18 as usize,
    ),
    (
        [0x04B81, 0x0400_0000, 0x0004_4410, 0, 0, 0],
        0,
        VariantId::V19 as usize,
    ),
];

#[test]
fn the_hals_dialogue_states_take_their_variants() {
    for (regs, tmus, id) in DIALOGUE {
        let st = two_unit_state(regs);
        let card = if tmus == 0 { 0 } else { 2 };
        assert_eq!(units(&st, card), tmus, "{regs:08X?}");
        assert_eq!(variant(&st, tmus), Some(id), "{regs:08X?}");
    }
}

#[test]
fn the_hals_variants_draw_as_the_generic_code() {
    for (state, tmus, id) in DIALOGUE {
        for regs in dynamic(state) {
            assert_eq!(variant(&two_unit_state(regs), tmus), Some(id));
            same_as_generic(regs, tmus, id);
            if tmus == 1 {
                same_as_generic(regs, tmus, VariantId::C4 as usize);
            }
        }
    }
}

#[test]
fn the_hals_combine_variant_takes_its_other_states() {
    let (t0, t1) = (0x0C26_1A0F, 0x0422_10C0);
    // TMU 0's texture as other 16-bit formats (ARGB1555, ARGB4444, AI88)
    // and point sampled, with other blends, fog and the alpha test
    // (NOTEQUAL, which every reference of `dynamic` lets pixels pass).
    let format = |f: u32| t0 & !0xF00 | f << 8;
    let states = [
        [0x14B91, 0x0C00_2401, 0x0004_0400, 0, t0, t1],
        [0x14B91, 0x0C00_2401, 0x0004_4410, 0x01, format(0xB), t1],
        [0x14B91, 0x0C00_2401, 0x0004_441B, 0, format(0xC), t1],
        [0x14B91, 0x0C00_2401, 0x0004_5110, 0, format(0xD), t1],
        [0x14B91, 0x0C00_2401, 0x0004_4410, 0, t0 & !6, t1],
    ];
    let mut alpha_failed = 0;
    for state in states {
        for regs in dynamic(state) {
            let st = two_unit_state(regs);
            assert_eq!(units(&st, 2), 1, "{regs:08X?}");
            let index = variant(&st, 1);
            assert_eq!(index, Some(VariantId::C4 as usize), "{regs:08X?}");
            same_as_generic(regs, 1, VariantId::C4 as usize);
            alpha_failed += draw_rows(&st, 1, None).1.afunc_fail;
        }
    }
    // The alpha test leaves some pixels out, so the comparison covers it.
    assert!(alpha_failed > 0);
}
