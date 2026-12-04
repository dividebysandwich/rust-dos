use super::tests::{draw_rows, dynamic, same_as_generic, two_unit_state};
use super::*;

/// A state: its registers, the units it draws with, and its full and
/// combine variants.
type State = ([u32; 6], usize, Option<usize>, Option<usize>);

/// The registers of Hardcore 4x4's triangles (the built-in GLIDE2X.DLL,
/// on a Voodoo3 and on a Voodoo Graphics), as the card has them:
/// fbzMode, fbzColorPath, alphaMode, fogMode and the textureMode of TMU 0
/// and TMU 1. The first is the one state it draws a whole race with
/// (`fixtures/hardcore-4x4/race.plan.json`). The others keep its colour
/// path with fog, without the alpha test, and with a texture of another
/// format, which the combine variant takes. TMU 0 ignores TMU 1 in all of
/// them, so they draw with one unit; TMU 1's mode isn't in the capture
/// and stands here as 0.
const RACE: [State; 4] = [
    (
        [0x94779, 0x0C00_2425, 0x0004_511D, 0, 0x0C26_1BCF, 0],
        1,
        Some(VariantId::V26 as usize),
        Some(VariantId::C9 as usize),
    ),
    (
        [0x94779, 0x0C00_2425, 0x0004_511D, 0x01, 0x0C26_1BCF, 0],
        1,
        None,
        Some(VariantId::C9 as usize),
    ),
    (
        [0x94779, 0x0C00_2425, 0x0004_5110, 0, 0x0C26_1BCF, 0],
        1,
        None,
        Some(VariantId::C9 as usize),
    ),
    (
        [0x94779, 0x0C00_2425, 0x0004_511D, 0, 0x0C26_1ACF, 0],
        1,
        None,
        Some(VariantId::C9 as usize),
    ),
];

#[test]
fn hardcore_4x4_states_take_their_variants() {
    for (regs, tmus, full, combine) in RACE {
        let st = two_unit_state(regs);
        assert_eq!(units(&st, 2), tmus, "{regs:08X?}");
        assert_eq!(variant(&st, tmus), full.or(combine), "{regs:08X?}");
    }
}

/// `dynamic`'s replacements, with the alpha test's reference kept at 0x3F
/// or below, so the race's alpha test (greater or equal) leaves pixels to
/// compare. `moving_parameters` keeps W at 1.0 and above, where the depth
/// from W is 0: with `dynamic`'s greater-or-equal depth function only the
/// one pixel whose stored depth is 0 passes, and a reference of 128 fails
/// it. A reference of 255 passes only texels with an alpha of 255.
fn dynamic_tested(regs: [u32; 6]) -> impl Iterator<Item = [u32; 6]> {
    dynamic(regs).map(|mut r| {
        if r[2] & 1 != 0 {
            r[2] = r[2] & AM_FIXED | (r[2] >> 24).min(0x3F) << 24;
        }
        r
    })
}

#[test]
fn hardcore_4x4_variants_draw_as_the_generic_code() {
    let mut alpha_failed = 0;
    for (state, tmus, full, combine) in RACE {
        for regs in dynamic_tested(state) {
            let st = two_unit_state(regs);
            assert_eq!(variant(&st, tmus), full.or(combine), "{regs:08X?}");
            for id in [full, combine].into_iter().flatten() {
                same_as_generic(regs, tmus, id);
            }
            alpha_failed += draw_rows(&st, tmus, None).1.afunc_fail;
        }
    }
    // The alpha test leaves some pixels out, so the comparison covers it.
    assert!(alpha_failed > 0);
}
