//! A triangle that a driver in Rust draws on a Banshee or Voodoo3
//! (Glide's grDrawTriangle, and Direct3D's HAL through it), handed to
//! the card whole instead of as the register writes that make it
//! (#538, #2904).
//!
//! The registers are the float ones: fvertexAx to fvertexCy, a start
//! and two gradients for each parameter, and ftriangleCMD. A write of
//! one of them stores its value as the card's fixed point and does
//! nothing else, so storing all of them and drawing leaves the card as
//! the writes one at a time do (`float_triangle`). Where something
//! could tell the two apart, `float_triangle` leaves the triangle to
//! its caller, which makes the writes (`Bus::voodoo_write_run`):
//!
//! * a swap waits for its retrace: each write then goes into the FIFO
//!   behind it, may find it full, and stalls the program until the
//!   retrace;
//! * the frame rate cap holds a swap back: the first write waits until
//!   it is due;
//! * a Voodoo Graphics or Voodoo2: its writes are recorded
//!   (`record_into`), go through a FIFO of its own, and can be aliased
//!   (fbiInit3) or left out (a Voodoo2's command FIFO).
//!
//! Nothing else can come between the writes. Glide's function runs
//! whole between two instructions of the program, so no save state, no
//! timer event and no debugger stop falls inside a triangle, and the
//! emulated time stands still. Glide writes the registers by the card,
//! not through the program's memory, where a watch could see them. The
//! parameters can't be read back: the card keeps them apart from its
//! registers.

use super::Voodoo;
use super::register::s24;
use super::regs::*;
use super::tables::{to_fixed32, to_fixed64};
use crate::fixed_vec::FixedVec;

/// The most parameters a triangle has: red, green, blue, alpha, Z and W,
/// and for each texture unit S, T and its own W.
pub const MAX_PARAMS: usize = 12;

/// The register writes that make a triangle at most: its six
/// coordinates, a start and two gradients for each parameter, and
/// ftriangleCMD.
pub const MAX_WRITES: usize = 6 + 3 * MAX_PARAMS + 1;

/// The register of a parameter's gradient in X is this many after its
/// start's, and that of its gradient in Y this many.
pub const DX: usize = FD_R_DX - FSTART_R;
pub const DY: usize = FD_R_DY - FSTART_R;

/// A parameter of a triangle.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    /// Its start register, FSTART_R to FSTART_W.
    pub start: usize,
    /// The chips it goes to, as bits 13:10 of the register's address have
    /// them: 0 for all of them.
    pub chips: u32,
    /// Its value at vertex A, and its gradients in X and in Y.
    pub values: [f32; 3],
}

/// The float registers that make a triangle.
#[derive(Clone, Copy)]
pub struct FloatTriangle {
    /// X and Y of vertices A, B and C.
    pub corners: [f32; 6],
    /// Its parameters in the order Glide writes them: of two that go to
    /// the same chip's register, the later one counts.
    pub params: FixedVec<Param, MAX_PARAMS>,
    /// What ftriangleCMD gets. The card draws by its sign; ours takes
    /// that from the vertices.
    pub area: f32,
}

impl FloatTriangle {
    pub fn new(corners: [f32; 6], area: f32) -> Self {
        let none = Param {
            start: 0,
            chips: 0,
            values: [0.0; 3],
        };
        Self {
            corners,
            params: FixedVec::new(none),
            area,
        }
    }

    /// The writes that make the triangle, in Glide's order: each a
    /// register, the chips it goes to and the value. Not a list of them:
    /// the older cards take every triangle this way, and would pay for
    /// another copy of it.
    pub fn writes(&self) -> impl Iterator<Item = (usize, u32, f32)> + '_ {
        let corners = (FVERTEX_AX..).zip(self.corners).map(|(reg, v)| (reg, 0, v));
        let params = self.params.iter().flat_map(|p| {
            let [start, dx, dy] = p.values;
            [
                (p.start, p.chips, start),
                (p.start + DX, p.chips, dx),
                (p.start + DY, p.chips, dy),
            ]
        });
        corners.chain(params).chain([(FTRIANGLE_CMD, 0, self.area)])
    }
}

impl Voodoo {
    /// Draw `t` on a Banshee or Voodoo3 whose FIFO is idle, as its
    /// register writes would. False, with nothing done, where the writes
    /// have to be made one after another (the module's comment).
    pub(crate) fn float_triangle(&mut self, t: &FloatTriangle) -> bool {
        if self.banshee.is_none() || !self.swaps.is_empty() || self.deferred.is_some() {
            return false;
        }
        self.whole_triangles += 1;
        let f = &mut self.fbi;
        [f.ax, f.ay, f.bx, f.by, f.cx, f.cy] = t.corners.map(|v| to_fixed32::<4>(v) as i16);
        for p in t.params.iter() {
            let chips = if p.chips == 0 { 0xF } else { p.chips } & self.chipmask;
            let fbi = chips & 1 != 0;
            match p.start {
                // Colours 12.12 and Z 20.12, which the FBI alone has.
                FSTART_R | FSTART_G | FSTART_B | FSTART_A if fbi => {
                    let f = &mut self.fbi;
                    let [start, dx, dy] = p.values.map(|v| s24(to_fixed32::<12>(v) as u32));
                    match p.start {
                        FSTART_R => (f.startr, f.drdx, f.drdy) = (start, dx, dy),
                        FSTART_G => (f.startg, f.dgdx, f.dgdy) = (start, dx, dy),
                        FSTART_B => (f.startb, f.dbdx, f.dbdy) = (start, dx, dy),
                        _ => (f.starta, f.dadx, f.dady) = (start, dx, dy),
                    }
                }
                FSTART_Z if fbi => {
                    let f = &mut self.fbi;
                    [f.startz, f.dzdx, f.dzdy] = p.values.map(to_fixed32::<12>);
                }
                // S, T and W, as 16.32.
                FSTART_S | FSTART_T | FSTART_W => {
                    let [start, dx, dy] = p.values.map(to_fixed64::<32>);
                    if p.start == FSTART_W && fbi {
                        let f = &mut self.fbi;
                        (f.startw, f.dwdx, f.dwdy) = (start, dx, dy);
                    }
                    for (unit, tmu) in self.tmu.iter_mut().enumerate() {
                        if chips & (2 << unit) == 0 {
                            continue;
                        }
                        match p.start {
                            FSTART_S => (tmu.starts, tmu.dsdx, tmu.dsdy) = (start, dx, dy),
                            FSTART_T => (tmu.startt, tmu.dtdx, tmu.dtdy) = (start, dx, dy),
                            _ => (tmu.startw, tmu.dwdx, tmu.dwdy) = (start, dx, dy),
                        }
                    }
                }
                _ => debug_assert!(!fbi, "no parameter starts at register {:X}", p.start),
            }
        }
        // As the write of any register but bltData does.
        self.blt_queue_stale();
        self.triangle();
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::{Board, Now};
    use super::*;

    /// The values the parameter registers hold as fixed point, which no
    /// register reads back.
    pub(crate) fn iterators(v: &Voodoo) -> Vec<i64> {
        let f = &v.fbi;
        let mut out: Vec<i64> = [f.ax, f.ay, f.bx, f.by, f.cx, f.cy].map(i64::from).into();
        let starts = [f.startr, f.startg, f.startb, f.starta, f.startz];
        let dx = [f.drdx, f.dgdx, f.dbdx, f.dadx, f.dzdx];
        let dy = [f.drdy, f.dgdy, f.dbdy, f.dady, f.dzdy];
        out.extend([starts, dx, dy].concat().into_iter().map(i64::from));
        out.extend([f.startw, f.dwdx, f.dwdy]);
        for t in &v.tmu {
            out.extend([t.starts, t.dsdx, t.dsdy, t.startt, t.dtdx, t.dtdy]);
            out.extend([t.startw, t.dwdx, t.dwdy]);
        }
        out
    }

    /// What the OpenGL renderer was told to draw since the last call.
    pub(crate) fn commands(v: &mut Voodoo) -> String {
        let mirror = v.mirror.get_mut().as_mut().expect("a recording card");
        format!("{:?}", mirror.take_commands())
    }

    fn triangle() -> FloatTriangle {
        let mut t = FloatTriangle::new([1.0, 2.0, 30.0, 2.0, 1.0, 40.0], 1.0);
        t.params.push(Param {
            start: FSTART_R,
            chips: 0,
            values: [200.0, 1.0, -1.0],
        });
        t
    }

    /// A swap waiting for its retrace, and one the frame rate cap holds
    /// back, stall or queue the writes after them: the triangle is left
    /// to be written, and nothing of it is stored. So is every triangle
    /// of the cards with a FIFO of their own.
    #[test]
    fn a_card_that_would_queue_the_writes_takes_no_whole_triangle() {
        for case in ["idle", "waiting", "held back", "voodoo 1", "voodoo 2"] {
            let board = match case {
                "voodoo 1" => Board::Standard,
                "voodoo 2" => Board::Voodoo2,
                _ => Board::Voodoo3,
            };
            let mut v = Voodoo::with_workers(board, 0);
            match case {
                "waiting" => {
                    let swap = 0x20_0000 + 4 * SWAPBUFFER_CMD as u32;
                    v.write(swap, 1, u32::MAX, Now::default());
                    assert!(!v.swaps.is_empty());
                }
                "held back" => *v.deferred = Some((0, 1000)),
                _ => {}
            }
            let before = iterators(&v);
            let drawn = v.float_triangle(&triangle());
            assert_eq!(drawn, case == "idle", "{case}");
            assert_eq!(iterators(&v) != before, drawn, "{case}");
            assert_eq!(v.whole_triangles, drawn as u64, "{case}");
        }
    }

    /// Every register `writes` names is one the chip takes from the
    /// window with nothing to do but store it (`banshee_parameter`).
    #[test]
    fn a_whole_triangle_stands_for_plain_parameter_writes() {
        let v = Voodoo::with_workers(Board::Voodoo3, 0);
        let mut t = triangle();
        t.params.clear();
        for start in FSTART_R..=FSTART_W {
            t.params.push(Param {
                start,
                chips: 0,
                values: [0.0; 3],
            });
        }
        let regs: Vec<usize> = t.writes().map(|w| w.0).collect();
        for reg in FVERTEX_AX..=FTRIANGLE_CMD {
            assert_eq!(regs.iter().filter(|&&r| r == reg).count(), 1, "{reg:X}");
            assert!(v.banshee_parameter(0x20_0000 + 4 * reg as u32).is_some());
        }
    }
}
