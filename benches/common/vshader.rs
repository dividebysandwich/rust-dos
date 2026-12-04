//! Matrix-palette skinning in a vertex shader, run on the processor as
//! software vertex processing runs it: what `benches/icount.rs` counts
//! of a draw's vertices through a skinned character's shader.
//!
//! Each vertex has a position, four blend weights, four bone indices
//! (as a D3DCOLOR's bytes over 255), a normal and a texture coordinate.
//! The shader blends the position and the normal by four of 28 bones
//! (a 4x3 matrix each, from c10), transforms the position by the
//! view-projection matrix (c0 to c3), lights the normal with one
//! directional light and passes the texture coordinate on. It comes in
//! two forms: vs_1_1, with the four bones written out, and vs_2_0, with
//! a `rep` loop over them, as D3DX compiles a loop over the bones.

use rust_dos::win32::{self, VertexShaderBench};

/// The vertices a draw runs through the shader: a character's mesh.
pub const VERTICES: usize = 1024;

/// The bones, a 4x3 matrix (three constants) each.
const BONES: usize = 28;
/// The first bone's first constant.
const BONE_BASE: u32 = 10;

// Register types.
const TEMP: u32 = 0;
const INPUT: u32 = 1;
const CONST: u32 = 2;
const ADDR: u32 = 3;
const RASTOUT: u32 = 4;
const ATTROUT: u32 = 5;
const TEXCRDOUT: u32 = 6;
const CONSTINT: u32 = 7;

// Swizzles: each component's source, two bits each from x.
const XYZW: u32 = 0xE4;
const XXXX: u32 = 0x00;
const YYYY: u32 = 0x55;
const ZZZZ: u32 = 0xAA;
const WWWW: u32 = 0xFF;
/// .yzwx, which moves the next bone's index and weight to x.
const YZWX: u32 = 0x39;

const NEG: u32 = 1;

fn reg(kind: u32, num: u32) -> u32 {
    0x8000_0000 | (kind & 7) << 28 | (kind & 0x18) << 8 | num
}

fn dst(kind: u32, num: u32, mask: u32) -> u32 {
    reg(kind, num) | mask << 16
}

fn src(kind: u32, num: u32, swizzle: u32) -> u32 {
    reg(kind, num) | swizzle << 16
}

fn neg(t: u32) -> u32 {
    t | NEG << 24
}

/// A constant addressed by a0.x: vs_1_1 has no address token, vs_2_0
/// has one after the operand.
fn relative(out: &mut Vec<u32>, num: u32, two: bool) {
    out.push(src(CONST, num, XYZW) | 0x2000);
    if two {
        out.push(src(ADDR, 0, XXXX));
    }
}

/// An instruction: its opcode and operand tokens, with the length that
/// version 2's instruction tokens carry.
fn op(out: &mut Vec<u32>, code: u32, operands: &[u32], two: bool) {
    let len = if two { operands.len() as u32 } else { 0 };
    out.push(code | len << 24);
    out.extend_from_slice(operands);
}

const MOV: u32 = 1;
const ADD: u32 = 2;
const MAD: u32 = 4;
const MUL: u32 = 5;
const RSQ: u32 = 7;
const DP3: u32 = 8;
const MAX: u32 = 11;
const M4X4: u32 = 20;
const M4X3: u32 = 21;
const M3X3: u32 = 23;
const DCL: u32 = 31;
const NRM: u32 = 36;
const REP: u32 = 38;
const ENDREP: u32 = 39;
const MOVA: u32 = 46;
const DEFI: u32 = 48;
const DEF: u32 = 81;

/// DCL of the input register `v` with the usage `usage`.
fn dcl(out: &mut Vec<u32>, usage: u32, v: u32, two: bool) {
    op(out, DCL, &[0x8000_0000 | usage, dst(INPUT, v, 0xF)], two);
}

fn declarations(out: &mut Vec<u32>, two: bool) {
    // POSITION, BLENDWEIGHT, BLENDINDICES, NORMAL and TEXCOORD.
    for (usage, v) in [(0, 0), (1, 1), (2, 2), (3, 3), (5, 4)] {
        dcl(out, usage, v, two);
    }
}

/// One bone's part: the position and the normal by the bone whose
/// index is r1.x, times the weight `weight`, added to r3 and r4 (or put
/// there for the first).
fn bone(out: &mut Vec<u32>, weight: u32, first: bool, two: bool) {
    if two {
        op(out, MOVA, &[dst(ADDR, 0, 1), src(TEMP, 1, XXXX)], two);
    } else {
        op(out, MOV, &[dst(ADDR, 0, 1), src(TEMP, 1, XXXX)], two);
    }
    let mut m = vec![dst(TEMP, 0, 7), src(INPUT, 0, XYZW)];
    relative(&mut m, BONE_BASE, two);
    op(out, M4X3, &m, two);
    let mut m = vec![dst(TEMP, 2, 7), src(INPUT, 3, XYZW)];
    relative(&mut m, BONE_BASE, two);
    op(out, M3X3, &m, two);
    for (sum, part) in [(3, 0), (4, 2)] {
        if first {
            op(
                out,
                MUL,
                &[dst(TEMP, sum, 7), src(TEMP, part, XYZW), weight],
                two,
            );
        } else {
            op(
                out,
                MAD,
                &[
                    dst(TEMP, sum, 7),
                    src(TEMP, part, XYZW),
                    weight,
                    src(TEMP, sum, XYZW),
                ],
                two,
            );
        }
    }
}

/// What both forms do after the bones: the position to clip space, the
/// normal normalized and lit, the texture coordinate passed on.
fn finish(out: &mut Vec<u32>, two: bool) {
    op(out, MOV, &[dst(TEMP, 3, 8), src(CONST, 5, XXXX)], two);
    op(
        out,
        M4X4,
        &[
            dst(RASTOUT, 0, 0xF),
            src(TEMP, 3, XYZW),
            src(CONST, 0, XYZW),
        ],
        two,
    );
    if two {
        op(out, NRM, &[dst(TEMP, 4, 7), src(TEMP, 4, XYZW)], two);
    } else {
        op(
            out,
            DP3,
            &[dst(TEMP, 4, 8), src(TEMP, 4, XYZW), src(TEMP, 4, XYZW)],
            two,
        );
        op(out, RSQ, &[dst(TEMP, 4, 8), src(TEMP, 4, WWWW)], two);
        op(
            out,
            MUL,
            &[dst(TEMP, 4, 7), src(TEMP, 4, XYZW), src(TEMP, 4, WWWW)],
            two,
        );
    }
    op(
        out,
        DP3,
        &[
            dst(TEMP, 6, 1),
            src(TEMP, 4, XYZW),
            neg(src(CONST, 4, XYZW)),
        ],
        two,
    );
    op(
        out,
        MAX,
        &[dst(TEMP, 6, 1), src(TEMP, 6, XXXX), src(CONST, 5, YYYY)],
        two,
    );
    op(
        out,
        MAD,
        &[
            dst(ATTROUT, 0, 0xF),
            src(TEMP, 6, XXXX),
            src(CONST, 6, XYZW),
            src(CONST, 8, XYZW),
        ],
        two,
    );
    op(out, MOV, &[dst(TEXCRDOUT, 0, 3), src(INPUT, 4, XYZW)], two);
    out.push(0x0000_FFFF);
}

/// The vs_1_1 form: the four bones written out, the last one's weight
/// what the other three leave of 1, the constants all the device's.
pub fn skinning_vs11() -> Vec<u32> {
    let mut out = vec![0xFFFE_0101];
    declarations(&mut out, false);
    // The indices times 765.01: each bone's first constant, from 0.
    op(
        &mut out,
        MUL,
        &[dst(TEMP, 1, 0xF), src(INPUT, 2, XYZW), src(CONST, 5, WWWW)],
        false,
    );
    bone(&mut out, src(INPUT, 1, XXXX), true, false);
    for w in [YYYY, ZZZZ] {
        op(&mut out, MOV, &[dst(TEMP, 1, 1), src(TEMP, 1, w)], false);
        bone(&mut out, src(INPUT, 1, w), false, false);
    }
    // The last weight: 1 less the sum of the others.
    op(
        &mut out,
        DP3,
        &[dst(TEMP, 5, 1), src(INPUT, 1, XYZW), src(CONST, 7, XYZW)],
        false,
    );
    op(
        &mut out,
        ADD,
        &[
            dst(TEMP, 5, 1),
            src(CONST, 5, XXXX),
            neg(src(TEMP, 5, XXXX)),
        ],
        false,
    );
    op(&mut out, MOV, &[dst(TEMP, 1, 1), src(TEMP, 1, WWWW)], false);
    // The fourth bone's index is r1.w, now in r1.x.
    bone(&mut out, src(TEMP, 5, XXXX), false, false);
    finish(&mut out, false);
    out
}

/// The vs_2_0 form: a `rep` of i0 (4) over the bones, each turn moving
/// the next index and weight to x; c5 defined by the shader.
pub fn skinning_vs20() -> Vec<u32> {
    let mut out = vec![0xFFFE_0200];
    let c5 = [1.0f32, 0.0, 0.5, 765.01].map(f32::to_bits);
    op(
        &mut out,
        DEF,
        &[dst(CONST, 5, 0xF), c5[0], c5[1], c5[2], c5[3]],
        true,
    );
    op(&mut out, DEFI, &[dst(CONSTINT, 0, 0xF), 4, 0, 0, 0], true);
    declarations(&mut out, true);
    op(
        &mut out,
        MUL,
        &[dst(TEMP, 1, 0xF), src(INPUT, 2, XYZW), src(CONST, 5, WWWW)],
        true,
    );
    op(
        &mut out,
        MOV,
        &[dst(TEMP, 7, 0xF), src(INPUT, 1, XYZW)],
        true,
    );
    for sum in [3, 4] {
        op(
            &mut out,
            MOV,
            &[dst(TEMP, sum, 7), src(CONST, 5, YYYY)],
            true,
        );
    }
    op(&mut out, REP, &[src(CONSTINT, 0, XYZW)], true);
    bone(&mut out, src(TEMP, 7, XXXX), false, true);
    op(
        &mut out,
        MOV,
        &[dst(TEMP, 1, 0xF), src(TEMP, 1, YZWX)],
        true,
    );
    op(
        &mut out,
        MOV,
        &[dst(TEMP, 7, 0xF), src(TEMP, 7, YZWX)],
        true,
    );
    op(&mut out, ENDREP, &[], true);
    finish(&mut out, true);
    out
}

/// A small generator of values that repeat from run to run.
fn values(seed: u32) -> impl FnMut() -> f32 {
    let mut x = seed;
    move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x >> 8) as f32 / (1 << 24) as f32
    }
}

/// The mesh's vertices: inputs v0 to v4 of each.
fn inputs() -> Vec<[[f32; 4]; 16]> {
    let mut r = values(0x2926);
    (0..VERTICES)
        .map(|_| {
            let mut v = [[0.0, 0.0, 0.0, 1.0]; 16];
            v[0] = [r() * 2.0 - 1.0, r() * 2.0, r() * 2.0 - 1.0, 1.0];
            let w = [r(), r(), r(), r()];
            let sum: f32 = w.iter().sum();
            v[1] = w.map(|x| x / sum);
            v[2] = std::array::from_fn(|_| (r() * BONES as f32).floor() / 255.0);
            v[3] = [r() - 0.5, r() - 0.5, r() - 0.5, 1.0];
            v[4] = [r(), r(), 0.0, 1.0];
            v
        })
        .collect()
}

/// The device's float constants, as their bits: the view-projection
/// matrix, the light, the numbers the vs_1_1 form takes from c5 and c7,
/// the light's colors and the bones.
pub fn constants() -> Vec<[u32; 4]> {
    let mut c = vec![[0.0f32; 4]; 96];
    c[0] = [1.2, 0.0, 0.0, 0.0];
    c[1] = [0.0, 1.6, 0.0, 0.0];
    c[2] = [0.0, 0.0, 1.0, 5.0];
    c[3] = [0.0, 0.0, 1.0, 6.0];
    c[4] = [0.3, -0.8, 0.5, 0.0];
    c[5] = [1.0, 0.0, 0.5, 765.01];
    c[6] = [0.8, 0.7, 0.6, 1.0];
    c[7] = [1.0; 4];
    c[8] = [0.2, 0.2, 0.25, 0.0];
    let mut r = values(0x0B0E);
    for b in 0..BONES {
        let at = BONE_BASE as usize + 3 * b;
        for row in 0..3 {
            c[at + row] = std::array::from_fn(|k| {
                let diagonal = if k == row { 1.0 } else { 0.0 };
                diagonal + (r() - 0.5) * 0.2
            });
        }
    }
    c.iter().map(|v| v.map(f32::to_bits)).collect()
}

/// The shader `tokens` made ready to run on the mesh.
pub fn ready(tokens: &[u32]) -> (VertexShaderBench, Vec<[u32; 4]>) {
    (win32::vertex_shader_bench(tokens, &inputs()), constants())
}

/// Run the mesh through the shader, as a draw does.
pub fn draw(b: &(VertexShaderBench, Vec<[u32; 4]>)) -> Vec<[f32; 4]> {
    win32::vertex_shader_bench_run(&b.0, &b.1)
}
