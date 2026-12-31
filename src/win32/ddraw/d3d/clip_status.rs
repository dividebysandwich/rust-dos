//! A device's clip status: what SetClipStatus and GetClipStatus set and
//! read, and what a draw, ProcessVertices and an execute buffer's
//! PROCESSVERTICES add to it, as Direct3D 6.1 and 7 do on Windows 98 SE
//! (`fixtures/probe-d3d-clip-status/`).
//!
//! `dwStatus` holds which sides of the viewport any vertex is outside of
//! (D3DSTATUS_CLIPUNIONALL) and which all are (CLIPINTERSECTIONALL). A
//! draw ORs its union into the first and ANDs its intersection into the
//! second, so a program sets the intersection bits before it asks:
//! Hidden & Dangerous sets them, processes an object's vertices and
//! draws the object only if none is left (#2905). No draw changes the
//! bits above those, D3DSTATUS_ZNOTVISIBLE included.

use super::pipeline::{
    CLIP_BACK, CLIP_BOTTOM, CLIP_FRONT, CLIP_GEN0, CLIP_LEFT, CLIP_RIGHT, CLIP_TOP,
};

/// D3DCLIPSTATUS's flags: the status and the 2D and 3D extents are given.
pub const STATUS: u32 = 1;
pub const EXTENTS2: u32 = 2;
pub const EXTENTS3: u32 = 4;

/// D3DSTATUS_CLIPINTERSECTIONALL. Its bits are the clip codes' 12 up.
const INTERSECTION_ALL: u32 = 0x00FF_F000;

/// The clip codes of the view volume's six sides, and of its near and
/// far ones alone.
pub const SIDES: u32 = CLIP_LEFT | CLIP_RIGHT | CLIP_TOP | CLIP_BOTTOM | CLIP_FRONT | CLIP_BACK;
pub const DEPTHS: u32 = CLIP_FRONT | CLIP_BACK;

/// And of the user's six clip planes.
pub const PLANES: u32 = CLIP_GEN0 * 0x3F;

/// The clip codes of the vertices that a draw leaves out of the extents:
/// those it cuts away. They are the ones in front of and behind the view
/// volume, and with a card that reports no guard band those past its
/// sides too. None where it doesn't clip.
pub fn left_out(clip: bool, guard_band: bool) -> u32 {
    match (clip, guard_band) {
        (false, _) => 0,
        (true, true) => DEPTHS,
        (true, false) => SIDES,
    }
}

/// D3DCLIPSTATUS's words as a device keeps them. The first is 0 until a
/// program sets or reads the clip status: until then the device's draws
/// add nothing, so programs that never ask don't pay for it
/// (`Device::keeps_clip_status`).
pub type ClipStatus = [u32; 8];

const KEPT: u32 = 1;

/// A new device's: D3DSTATUS_DEFAULT, and a rectangle from 2048 to 0.
pub const NEW: ClipStatus = [
    0,
    0x0100_0000 | INTERSECTION_ALL,
    2048f32.to_bits(),
    0,
    2048f32.to_bits(),
    0,
    0,
    0,
];

/// Take from D3DCLIPSTATUS's words `from` the members its flags name.
pub fn set(cs: &mut ClipStatus, from: &[u32; 8]) {
    if from[0] & STATUS != 0 {
        cs[1] = from[1];
    }
    if from[0] & (EXTENTS2 | EXTENTS3) != 0 {
        cs[2..6].copy_from_slice(&from[2..6]);
    }
}

/// Count the draws from now on, as the program sets or reads the clip
/// status.
pub fn keep(cs: &mut ClipStatus) {
    cs[0] = KEPT;
}

/// Take the intersection bits away, as `IDirect3DDevice7` does for draws
/// of triangles without indices (`draw::add_vertices`).
pub fn no_intersection(cs: &mut ClipStatus) {
    cs[1] &= !INTERSECTION_ALL;
}

/// Note a draw. While its vertices don't count (`KEPT`), it takes the
/// intersection bits away: some vertex of it may be in view, and what was
/// drawn must not count as out of view.
pub fn drew(cs: &mut ClipStatus) {
    if cs[0] == 0 {
        no_intersection(cs);
    }
}

/// The words GetClipStatus writes: the flags, always
/// D3DCLIPSTATUS_EXTENTS2, the status and the 2D extents. minz and maxz
/// stay as the program has them.
pub fn get(cs: &ClipStatus) -> [u32; 6] {
    [EXTENTS2, cs[1], cs[2], cs[3], cs[4], cs[5]]
}

/// Take in the clip codes of some vertices: the sides that all are
/// outside of, and those that any is.
pub fn add_codes(cs: &mut ClipStatus, (intersection, union): (u32, u32)) {
    cs[1] = cs[1] & (!INTERSECTION_ALL | intersection << 12) | union;
}

/// The rectangle kept: x from, to, y from, to.
fn rectangle(cs: &ClipStatus) -> [f32; 4] {
    [cs[2], cs[3], cs[4], cs[5]].map(f32::from_bits)
}

/// Grow the rectangle to take in `e`.
pub fn grow(cs: &mut ClipStatus, e: Option<[f32; 4]>) {
    if let Some(e) = e {
        let r = rectangle(cs);
        let r = [
            r[0].min(e[0]),
            r[1].max(e[1]),
            r[2].min(e[2]),
            r[3].max(e[3]),
        ];
        cs[2..6].copy_from_slice(&r.map(f32::to_bits));
    }
}

/// Widen the rectangle by a pixel on each side, and keep it in the
/// viewport `view`. Direct3D does this once for each call whose vertices
/// it transforms, to all of the rectangle, whatever the call added.
pub fn widen(cs: &mut ClipStatus, view: [f32; 4]) {
    let r = widened(rectangle(cs), view);
    cs[2..6].copy_from_slice(&r.map(f32::to_bits));
}

fn widened(r: [f32; 4], view: [f32; 4]) -> [f32; 4] {
    [
        (r[0] - 1.0).max(view[0]),
        (r[1] + 1.0).min(view[1]),
        (r[2] - 1.0).max(view[2]),
        (r[3] + 1.0).min(view[3]),
    ]
}

/// D3DSTATUS's words after an Execute in the viewport `view`, for its
/// D3DEXECUTEDATA: no flags, the device's status, and its rectangle
/// in the nearest whole numbers, a half going to the even one, and then
/// widened once more (x and y from, x and y to).
pub fn executed(cs: &ClipStatus, view: [f32; 4]) -> [u32; 6] {
    let r = widened(rectangle(cs).map(f32::round_ties_even), view);
    let whole = |v: f32| v as i32 as u32;
    [0, cs[1], whole(r[0]), whole(r[2]), whole(r[1]), whole(r[3])]
}

/// The clip codes of transformed vertices with the extents `e` in the
/// viewport `view`, as `add_codes` takes them. The right and bottom edges
/// are outside, and a depth isn't looked at.
pub fn screen_codes(e: Option<[f32; 4]>, view: [f32; 4]) -> (u32, u32) {
    let Some(e) = e else {
        return (0, 0);
    };
    // The corner with the least x and y, or the one with the greatest,
    // is outside of a side if any vertex is, and the other if all are.
    let code = |left: f32, right: f32, top: f32, bottom: f32| {
        let mut c = 0;
        for (out, code) in [
            (left < view[0], CLIP_LEFT),
            (right >= view[1], CLIP_RIGHT),
            (top < view[2], CLIP_TOP),
            (bottom >= view[3], CLIP_BOTTOM),
        ] {
            if out {
                c |= code;
            }
        }
        c
    };
    (code(e[1], e[0], e[3], e[2]), code(e[0], e[1], e[2], e[3]))
}

/// Whether the screen position is in the viewport `view` or on its edge.
/// One on the right or the bottom edge is outside for the clip codes, but
/// a cut leaves it where it is.
pub fn on_screen(view: [f32; 4], x: f32, y: f32) -> bool {
    x >= view[0] && x <= view[1] && y >= view[2] && y <= view[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: [f32; 4] = [0.0, 64.0, 0.0, 64.0];

    /// The probe's `tri left from 1fff000`, `... then top` and the start
    /// `0000000`: a union only gains bits and an intersection only loses
    /// them, and ZNOTVISIBLE stays.
    #[test]
    fn union_bits_or_and_intersection_bits_and() {
        let mut cs = NEW;
        add_codes(&mut cs, (CLIP_LEFT, CLIP_LEFT));
        assert_eq!(cs[1], 0x0100_1001);
        add_codes(&mut cs, (CLIP_TOP, CLIP_TOP));
        assert_eq!(cs[1], 0x0100_0005);
        add_codes(&mut cs, (CLIP_LEFT, CLIP_LEFT));
        assert_eq!(cs[1], 0x0100_0005);
        cs[1] = 0;
        add_codes(&mut cs, (CLIP_LEFT, CLIP_LEFT));
        assert_eq!(cs[1], CLIP_LEFT);
    }

    /// The probe's `set flags N over 3/111111/1,2`.
    #[test]
    fn only_the_members_the_flags_name_are_set() {
        let words = |flags: u32, status: u32, lo: f32, hi: f32| {
            let e = [lo, hi, lo, hi, lo, hi].map(f32::to_bits);
            [flags, status, e[0], e[1], e[2], e[3], e[4], e[5]]
        };
        for (flags, status, extents) in [
            (0, 0x111111, [1.0, 2.0]),
            (1, 0xABC, [1.0, 2.0]),
            (2, 0x111111, [7.0, 8.0]),
            (3, 0xABC, [7.0, 8.0]),
            (4, 0x111111, [7.0, 8.0]),
        ] {
            let mut cs = NEW;
            set(&mut cs, &words(3, 0x111111, 1.0, 2.0));
            set(&mut cs, &words(flags, 0xABC, 7.0, 8.0));
            let [lo, hi] = extents.map(f32::to_bits);
            assert_eq!(get(&cs), [2, status, lo, hi, lo, hi], "{flags}");
        }
    }

    /// What was drawn before the program first asked may have been in
    /// view, so no intersection bit is left then. Once it has asked, the
    /// draws count their vertices, and the bits are what those left.
    #[test]
    fn draws_before_the_program_asked_leave_no_intersection_bits() {
        let mut cs = NEW;
        keep(&mut cs);
        drew(&mut cs);
        assert_eq!(get(&cs)[1], 0x01FF_F000);
        let mut cs = NEW;
        drew(&mut cs);
        keep(&mut cs);
        assert_eq!(get(&cs)[1], 0x0100_0000);
    }

    /// The probe's `tri in, nothing set` and `tri left, nothing set`, on
    /// the RGB device, and its `tri left` from an empty rectangle.
    #[test]
    fn each_draw_widens_the_whole_rectangle_inside_the_viewport() {
        let mut cs = NEW;
        let (inside, left) = ([16.0, 48.0, 16.0, 48.0], [-64.0, -32.0, 16.0, 48.0]);
        grow(&mut cs, Some(inside));
        widen(&mut cs, VIEW);
        assert_eq!(rectangle(&cs), [15.0, 49.0, 15.0, 49.0]);
        grow(&mut cs, Some(left));
        widen(&mut cs, VIEW);
        assert_eq!(rectangle(&cs), [0.0, 50.0, 14.0, 50.0]);
        let mut cs = NEW;
        cs[2..6].copy_from_slice(&[1e6f32, -1e6, 1e6, -1e6].map(f32::to_bits));
        grow(&mut cs, Some(left));
        widen(&mut cs, VIEW);
        assert_eq!(rectangle(&cs), [0.0, -31.0, 15.0, 49.0]);
    }

    /// The probe's `frac` and `half` of `ex TRANSFORMLIGHT`, and `left` and
    /// `half` of `ex COPY`.
    #[test]
    fn execute_data_gets_the_rectangle_in_the_nearest_whole_numbers() {
        let mut cs = NEW;
        for (r, want) in [
            ([14.36, 49.64, 14.36, 49.64], [13, 13, 51, 51]),
            ([-64.0, -32.0, 16.0, 48.0], [0, 15, -31, 49]),
            ([15.5, 49.5, 17.5, 49.5], [15, 17, 51, 51]),
            ([14.5, 50.5, 16.5, 50.5], [13, 15, 51, 51]),
        ] {
            cs[2..6].copy_from_slice(&r.map(f32::to_bits));
            assert_eq!(executed(&cs, VIEW)[2..], want.map(|v: i32| v as u32));
        }
    }

    /// The probe's `small viewport, rhw in`, `left` and `xtop`: a
    /// viewport from 8 to 48, whose far edges are outside.
    #[test]
    fn transformed_vertices_have_codes_from_the_screen() {
        let view = [8.0, 48.0, 8.0, 48.0];
        for (e, want) in [
            ([16.0, 48.0, 16.0, 48.0], (0, 0xA)),
            ([-64.0, -32.0, 16.0, 48.0], (0x1, 0x9)),
            ([16.0, 48.0, -16.0, 48.0], (0, 0xE)),
        ] {
            assert_eq!(screen_codes(Some(e), view), want);
        }
    }
}
