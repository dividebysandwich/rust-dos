//! Vertex shader functions as programs the processor runs: each
//! function (vs_1_0 to vs_3_0, and the software versions vs_2_sw and
//! vs_3_sw) is decoded once, when its shader is made, into a list of
//! operations whose operands name places in one register file, with
//! the swizzles, masks and modifiers taken apart and the constants it
//! defines folded in. A draw then runs that list on each vertex; no
//! token is looked at again.
//!
//! Flow control becomes jumps: `if` and `else` jump past what they
//! skip, a loop's end jumps back to its start while its count lasts,
//! `break` leaves the innermost loop, and `call` and `ret` use a stack
//! of return places. `loop`, `rep`, `if b#` and `call` read the integer
//! and boolean constants of the draw; `if_comp`, `break_comp`,
//! predicates and `setp` decide for each vertex.
//!
//! What it doesn't do: `texldl` reads no texture (the device has no
//! vertex textures, and its caps say so) and gives (0, 0, 0, 1).

use super::shader::{Output, REGISTERS};

/// A function's version: major and minor, minor 0xFF for the software
/// versions vs_2_sw and vs_3_sw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u8,
    pub minor: u8,
}

impl Version {
    pub fn of(token: u32) -> Option<Version> {
        if token >> 16 != 0xFFFE {
            return None;
        }
        let v = Version {
            major: (token >> 8) as u8,
            minor: token as u8,
        };
        match (v.major, v.minor) {
            (1, 0 | 1) | (2, 0 | 1 | 0xFF) | (3, 0 | 0xFF) => Some(v),
            _ => None,
        }
    }
}

const END: u32 = 0x0000_FFFF;
const COMMENT: u32 = 0xFFFE;

// Opcodes.
const NOP: u32 = 0;
const MOV: u32 = 1;
const ADD: u32 = 2;
const SUB: u32 = 3;
const MAD: u32 = 4;
const MUL: u32 = 5;
const RCP: u32 = 6;
const RSQ: u32 = 7;
const DP3: u32 = 8;
const DP4: u32 = 9;
const MIN: u32 = 10;
const MAX: u32 = 11;
const SLT: u32 = 12;
const SGE: u32 = 13;
const EXP: u32 = 14;
const LOG: u32 = 15;
const LIT: u32 = 16;
const DST: u32 = 17;
const LRP: u32 = 18;
const FRC: u32 = 19;
const M4X4: u32 = 20;
const M4X3: u32 = 21;
const M3X4: u32 = 22;
const M3X3: u32 = 23;
const M3X2: u32 = 24;
const CALL: u32 = 25;
const CALLNZ: u32 = 26;
const LOOP: u32 = 27;
const RET: u32 = 28;
const ENDLOOP: u32 = 29;
const LABEL: u32 = 30;
const DCL: u32 = 31;
const POW: u32 = 32;
const CRS: u32 = 33;
const SGN: u32 = 34;
const ABS: u32 = 35;
const NRM: u32 = 36;
const SINCOS: u32 = 37;
const REP: u32 = 38;
const ENDREP: u32 = 39;
const IF: u32 = 40;
const IFC: u32 = 41;
const ELSE: u32 = 42;
const ENDIF: u32 = 43;
const BREAK: u32 = 44;
const BREAKC: u32 = 45;
const MOVA: u32 = 46;
const DEFB: u32 = 47;
const DEFI: u32 = 48;
const EXPP: u32 = 78;
const LOGP: u32 = 79;
const DEF: u32 = 81;
const SETP: u32 = 94;
const TEXLDL: u32 = 95;
const BREAKP: u32 = 96;

// Register types.
const R_TEMP: u32 = 0;
const R_INPUT: u32 = 1;
const R_CONST: u32 = 2;
const R_ADDR: u32 = 3;
const R_RASTOUT: u32 = 4;
const R_ATTROUT: u32 = 5;
const R_OUTPUT: u32 = 6;
const R_CONSTINT: u32 = 7;
const R_SAMPLER: u32 = 10;
const R_CONST2: u32 = 11;
const R_CONST3: u32 = 12;
const R_CONST4: u32 = 13;
const R_CONSTBOOL: u32 = 14;
const R_LOOP: u32 = 15;
const R_LABEL: u32 = 18;
const R_PREDICATE: u32 = 19;

// D3DDECLUSAGE values of the outputs a vs_3_0 function declares.
const USAGE_POSITION: u32 = 0;
const USAGE_PSIZE: u32 = 4;
const USAGE_TEXCOORD: u32 = 5;
const USAGE_COLOR: u32 = 10;
const USAGE_FOG: u32 = 11;

// The register file: temporaries, inputs, then the outputs.
const TEMPS: usize = 32;
const T0: usize = 0;
const V0: usize = T0 + TEMPS;
const INPUTS: usize = 16;
const OPOS: usize = V0 + INPUTS;
const OFOG: usize = OPOS + 1;
const OPTS: usize = OPOS + 2;
const OD0: usize = OPOS + 3;
const OT0: usize = OD0 + 2;
/// vs_3_0's output registers o0 to o11, which its DCLs map to the
/// outputs above when the vertex is done.
const O0: usize = OT0 + 8;
pub const OUTPUTS3: usize = 12;
const FILE: usize = O0 + OUTPUTS3;

/// Where a source operand's value comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Loc {
    /// A register of the file.
    Reg(u16),
    /// A register of the file, `by` (an address) past `base`: vs_3_0's
    /// inputs addressed by aL.
    RegRel { base: u16, by: Addr },
    /// A constant the function defines (an index into `imm`).
    Imm(u16),
    /// A float constant of the device's.
    Const(u16),
    /// A float constant, `by` past `base`.
    ConstRel { base: u16, by: Addr },
    /// The address register a0, its component.
    A0,
    /// The loop counter aL.
    Al,
}

/// An address: a component of a0, or the loop counter aL.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Addr {
    A0(u8),
    Al,
}

/// A source operand: where, the component each of the four takes, and
/// the modifier.
#[derive(Clone, Copy, Debug)]
struct Src {
    loc: Loc,
    swizzle: [u8; 4],
    /// The swizzle is .xyzw.
    plain: bool,
    modifier: Modifier,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Modifier {
    None,
    Neg,
    Abs,
    AbsNeg,
}

/// Where a destination operand's value goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Reg(u16),
    /// vs_3_0's outputs addressed by aL.
    RegRel(u16),
    A0,
    P0,
}

#[derive(Clone, Copy, Debug)]
struct Dst {
    to: To,
    mask: u8,
    saturate: bool,
}

/// A predicate: the components of p0 each written component takes, and
/// whether it is negated.
#[derive(Clone, Copy, Debug)]
struct Pred {
    swizzle: [u8; 4],
    not: bool,
}

/// D3DSHADER_COMPARISON.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmp {
    Gt,
    Eq,
    Ge,
    Lt,
    Ne,
    Le,
}

impl Cmp {
    fn of(token: u32) -> Option<Cmp> {
        Some(match (token >> 16) & 7 {
            1 => Cmp::Gt,
            2 => Cmp::Eq,
            3 => Cmp::Ge,
            4 => Cmp::Lt,
            5 => Cmp::Ne,
            6 => Cmp::Le,
            _ => return None,
        })
    }

    fn test(self, a: f32, b: f32) -> bool {
        match self {
            Cmp::Gt => a > b,
            Cmp::Eq => a == b,
            Cmp::Ge => a >= b,
            Cmp::Lt => a < b,
            Cmp::Ne => a != b,
            Cmp::Le => a <= b,
        }
    }
}

/// An arithmetic operation of one to three sources.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Alu {
    Mov,
    Add,
    Sub,
    Mad,
    Mul,
    Rcp,
    Rsq,
    Dp3,
    Dp4,
    Min,
    Max,
    Slt,
    Sge,
    Exp,
    Log,
    /// vs_1_x's EXPP and LOGP, with their four parts.
    Expp1,
    Logp1,
    Lit,
    Dst,
    Lrp,
    Frc,
    Pow,
    Crs,
    Sgn,
    Abs,
    Nrm,
    Sincos,
    Texldl,
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Alu {
        alu: Alu,
        dst: Dst,
        src: [Src; 3],
        pred: Option<Pred>,
    },
    /// m4x4 and the others: `rows` dot products of `a` with the rows,
    /// of three components or four.
    Matrix {
        dst: Dst,
        a: Src,
        rows: [Src; 4],
        count: u8,
        three: bool,
        pred: Option<Pred>,
    },
    /// MOV to a0 (vs_1_x, rounding down) or MOVA (rounding to nearest).
    SetA0 {
        mask: u8,
        src: Src,
        nearest: bool,
        pred: Option<Pred>,
    },
    Setp {
        mask: u8,
        cmp: Cmp,
        a: Src,
        b: Src,
        pred: Option<Pred>,
    },
    Jump(u32),
    /// Jump to `to` unless the boolean constant `b` is set.
    JumpUnlessBool {
        b: u8,
        to: u32,
    },
    JumpUnlessCmp {
        cmp: Cmp,
        a: Src,
        b: Src,
        to: u32,
    },
    JumpUnlessPred {
        pred: Pred,
        to: u32,
    },
    /// The start of a `rep` (no aL) or `loop` of the integer constant
    /// `int`; `end` is its ENDREP or ENDLOOP.
    LoopStart {
        int: u8,
        sets_al: bool,
        end: u32,
    },
    LoopEnd {
        start: u32,
    },
    Break,
    BreakCmp {
        cmp: Cmp,
        a: Src,
        b: Src,
    },
    BreakPred(Pred),
    Call {
        to: u32,
    },
    CallBool {
        b: u8,
        to: u32,
    },
    CallPred {
        pred: Pred,
        to: u32,
    },
    Ret,
}

/// Where vs_3_0's output register components go once the vertex is
/// done: the register, its mask, and the place in the file. A scalar
/// output (fog, point size) is the first component the mask names, which
/// goes to x, where the draw reads it.
#[derive(Clone, Copy, Debug)]
struct OutMap {
    from: u8,
    mask: u8,
    to: u16,
    scalar: bool,
}

/// A vs_3_0 output register as one DCL declares it: the register and
/// the components the DCL names (its write mask). HLSL packs several
/// outputs into one register, so the other components can hold another
/// output's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Declared {
    pub register: u8,
    pub mask: u8,
}

impl Declared {
    /// Its value among a vertex's output registers (`run_registers`):
    /// the components the DCL names in their places, as `OutMap` puts a
    /// fixed-function output's, and in the others a texture
    /// coordinate's default, (0, 0, 0, 1), whatever another output
    /// packed into the register left there.
    pub fn value(self, registers: &[[f32; 4]; OUTPUTS3]) -> [f32; 4] {
        let from = registers[self.register as usize];
        std::array::from_fn(|c| {
            if self.mask & 1 << c != 0 {
                from[c]
            } else if c == 3 {
                1.0
            } else {
                0.0
            }
        })
    }
}

/// A function made ready to run.
#[derive(Debug)]
pub struct Program {
    pub version: Version,
    ops: Vec<Op>,
    /// The constants the function defines with DEF: the register and
    /// the value, which `imm` holds too.
    defs: Vec<(u16, [f32; 4])>,
    imm: Vec<[f32; 4]>,
    /// The function's own integer and boolean constants (DEFI, DEFB).
    int_defs: Vec<(u8, [i32; 4])>,
    bool_defs: Vec<(u8, bool)>,
    /// Whether it reads a float constant by an address, which a DEF of
    /// the same register replaces.
    relative_defs: bool,
    /// The temporaries it uses: those cleared for each vertex.
    temps: usize,
    outputs: Vec<OutMap>,
    /// The input registers its DCLs declare: the usage (D3DDECLUSAGE),
    /// its index and the register.
    pub inputs: Vec<(u32, u32, u32)>,
    /// vs_3_0's output registers its DCLs declare, of every usage: the
    /// usage, its index and the register with its mask.
    declared_outputs: Vec<(u32, u32, Declared)>,
}

/// The constants a draw runs a program with: the device's float
/// constants (as their bits), and its first 16 integer and boolean
/// ones.
pub struct Bindings<'a> {
    pub floats: &'a [[u32; 4]],
    pub ints: [[i32; 4]; 16],
    pub bools: u32,
}

/// How deep loops and calls nest at most: more ends the vertex.
const MAX_DEPTH: usize = 16;

struct Decoder<'a> {
    t: &'a [u32],
    at: usize,
    version: Version,
}

fn swizzle(bits: u32) -> [u8; 4] {
    std::array::from_fn(|i| ((bits >> (2 * i)) & 3) as u8)
}

fn reg_type(t: u32) -> u32 {
    ((t >> 28) & 7) | ((t >> 8) & 0x18)
}

impl Decoder<'_> {
    fn next(&mut self) -> Option<u32> {
        let t = *self.t.get(self.at)?;
        self.at += 1;
        Some(t)
    }

    /// The address a relative operand `t` takes: a0.x in version 1,
    /// else the token after it.
    fn address(&mut self, t: u32) -> Option<Option<Addr>> {
        if t & 0x2000 == 0 {
            return Some(None);
        }
        if self.version.major < 2 {
            return Some(Some(Addr::A0(0)));
        }
        let a = self.next()?;
        let component = ((a >> 16) & 3) as u8;
        match reg_type(a) {
            R_ADDR => Some(Some(Addr::A0(component))),
            R_LOOP => Some(Some(Addr::Al)),
            _ => None,
        }
    }
}

/// A source operand's token taken apart, before its place is known.
#[derive(Clone, Copy)]
struct RawSrc {
    kind: u32,
    num: u32,
    by: Option<Addr>,
    swizzle: u32,
    modifier: u32,
}

/// A destination operand's.
#[derive(Clone, Copy)]
struct RawDst {
    kind: u32,
    num: u32,
    by: Option<Addr>,
    mask: u8,
    saturate: bool,
}

/// Flow control waiting for its end: where it starts, and the jumps to
/// patch.
enum Open {
    If {
        jump: usize,
        else_jump: Option<usize>,
    },
    Loop {
        start: usize,
    },
}

struct Builder {
    version: Version,
    ops: Vec<Op>,
    defs: Vec<(u16, [f32; 4])>,
    int_defs: Vec<(u8, [i32; 4])>,
    bool_defs: Vec<(u8, bool)>,
    relative_consts: bool,
    temps: usize,
    outputs: Vec<OutMap>,
    inputs: Vec<(u32, u32, u32)>,
    declared_outputs: Vec<(u32, u32, Declared)>,
    open: Vec<Open>,
    labels: Vec<(u32, usize)>,
    /// Calls to patch with their label's place: the op and the label.
    calls: Vec<(usize, u32)>,
}

impl Builder {
    fn src(&mut self, r: RawSrc) -> Option<Src> {
        let num = r.num as usize;
        let loc = match r.kind {
            R_TEMP if num < TEMPS && r.by.is_none() => {
                self.temps = self.temps.max(num + 1);
                Loc::Reg((T0 + num) as u16)
            }
            R_INPUT if num < INPUTS => match r.by {
                None => Loc::Reg((V0 + num) as u16),
                Some(by) => Loc::RegRel {
                    base: (V0 + num) as u16,
                    by,
                },
            },
            R_CONST | R_CONST2 | R_CONST3 | R_CONST4 => {
                let base = match r.kind {
                    R_CONST2 => 2048,
                    R_CONST3 => 4096,
                    R_CONST4 => 6144,
                    _ => 0,
                } + num;
                match r.by {
                    Some(by) => {
                        self.relative_consts = true;
                        Loc::ConstRel {
                            base: base as u16,
                            by,
                        }
                    }
                    None => Loc::Const(base as u16),
                }
            }
            R_ADDR if r.by.is_none() => Loc::A0,
            R_LOOP if r.by.is_none() => Loc::Al,
            // The sampler of texldl, which reads nothing.
            R_SAMPLER => Loc::Imm(0),
            _ => return None,
        };
        let modifier = match r.modifier {
            0 => Modifier::None,
            1 => Modifier::Neg,
            11 => Modifier::Abs,
            12 => Modifier::AbsNeg,
            _ => return None,
        };
        Some(Src {
            loc,
            swizzle: swizzle(r.swizzle),
            plain: r.swizzle == 0xE4,
            modifier,
        })
    }

    fn dst(&mut self, r: RawDst) -> Option<Dst> {
        let num = r.num as usize;
        let two = self.version.major >= 2;
        let three = self.version.major >= 3;
        let to = match (r.kind, r.by) {
            (R_TEMP, None) if num < TEMPS => {
                self.temps = self.temps.max(num + 1);
                To::Reg((T0 + num) as u16)
            }
            (R_ADDR, None) if num == 0 => To::A0,
            (R_PREDICATE, None) if num == 0 && two => To::P0,
            (R_RASTOUT, None) if !three => match num {
                0 => To::Reg(OPOS as u16),
                1 => To::Reg(OFOG as u16),
                2 => To::Reg(OPTS as u16),
                _ => return None,
            },
            (R_ATTROUT, None) if !three && num < 2 => To::Reg((OD0 + num) as u16),
            (R_OUTPUT, None) if !three && num < 8 => To::Reg((OT0 + num) as u16),
            (R_OUTPUT, None) if three && num < OUTPUTS3 => To::Reg((O0 + num) as u16),
            (R_OUTPUT, Some(Addr::Al)) if three && num < OUTPUTS3 => To::RegRel((O0 + num) as u16),
            _ => return None,
        };
        Some(Dst {
            to,
            mask: r.mask,
            saturate: r.saturate,
        })
    }
}

fn raw_src(d: &mut Decoder) -> Option<RawSrc> {
    let t = d.next()?;
    if t & 0x8000_0000 == 0 {
        return None;
    }
    let by = d.address(t)?;
    Some(RawSrc {
        kind: reg_type(t),
        num: t & 0x7FF,
        by,
        swizzle: (t >> 16) & 0xFF,
        modifier: (t >> 24) & 0xF,
    })
}

fn raw_dst(d: &mut Decoder) -> Option<RawDst> {
    let t = d.next()?;
    if t & 0x8000_0000 == 0 {
        return None;
    }
    let by = d.address(t)?;
    Some(RawDst {
        kind: reg_type(t),
        num: t & 0x7FF,
        by,
        mask: ((t >> 16) & 0xF) as u8,
        saturate: (t >> 20) & 1 != 0,
    })
}

/// How many sources an arithmetic opcode has, and its operation.
fn alu_of(op: u32, version: Version) -> Option<(Alu, usize)> {
    let two = version.major >= 2;
    Some(match op {
        MOV => (Alu::Mov, 1),
        ADD => (Alu::Add, 2),
        SUB => (Alu::Sub, 2),
        MAD => (Alu::Mad, 3),
        MUL => (Alu::Mul, 2),
        RCP => (Alu::Rcp, 1),
        RSQ => (Alu::Rsq, 1),
        DP3 => (Alu::Dp3, 2),
        DP4 => (Alu::Dp4, 2),
        MIN => (Alu::Min, 2),
        MAX => (Alu::Max, 2),
        SLT => (Alu::Slt, 2),
        SGE => (Alu::Sge, 2),
        EXP => (Alu::Exp, 1),
        LOG => (Alu::Log, 1),
        // From version 2 they are EXP and LOG of less precision.
        EXPP if two => (Alu::Exp, 1),
        LOGP if two => (Alu::Log, 1),
        EXPP => (Alu::Expp1, 1),
        LOGP => (Alu::Logp1, 1),
        LIT => (Alu::Lit, 1),
        DST => (Alu::Dst, 2),
        LRP if two => (Alu::Lrp, 3),
        FRC => (Alu::Frc, 1),
        POW if two => (Alu::Pow, 2),
        CRS if two => (Alu::Crs, 2),
        // vs_2_0's SGN and SINCOS take two scratch registers more.
        SGN if version.major == 2 => (Alu::Sgn, 3),
        SGN if two => (Alu::Sgn, 1),
        ABS if two => (Alu::Abs, 1),
        NRM if two => (Alu::Nrm, 1),
        SINCOS if version.major == 2 => (Alu::Sincos, 3),
        SINCOS if two => (Alu::Sincos, 1),
        TEXLDL if version.major >= 3 => (Alu::Texldl, 2),
        _ => return None,
    })
}

const ZERO: Src = Src {
    loc: Loc::Imm(0),
    swizzle: [0, 1, 2, 3],
    plain: true,
    modifier: Modifier::None,
};

impl Program {
    /// The program of the function `tokens`, from its version token to
    /// its end; None if it isn't one this can run.
    pub fn compile(tokens: &[u32]) -> Option<Program> {
        let version = Version::of(*tokens.first()?)?;
        let mut d = Decoder {
            t: tokens,
            at: 1,
            version,
        };
        let mut b = Builder {
            version,
            ops: Vec::new(),
            defs: Vec::new(),
            int_defs: Vec::new(),
            bool_defs: Vec::new(),
            relative_consts: false,
            temps: 0,
            outputs: Vec::new(),
            inputs: Vec::new(),
            declared_outputs: Vec::new(),
            open: Vec::new(),
            labels: Vec::new(),
            calls: Vec::new(),
        };
        // The operands of each instruction are read first, as their
        // tokens come, then made into places once every DEF (which can
        // come after its uses in no valid function, but costs nothing to
        // allow) is known: a list of the decoded instructions.
        let mut decoded = Vec::new();
        loop {
            let t = d.next()?;
            if t == END {
                break;
            }
            let op = t & 0xFFFF;
            if op == COMMENT {
                d.at += ((t >> 16) & 0x7FFF) as usize;
                continue;
            }
            let start = d.at;
            let len = (t >> 24) & 0xF;
            let ins = decode(&mut d, t, version)?;
            if version.major >= 2 && d.at - start != len as usize {
                return None;
            }
            decoded.push(ins);
        }
        for ins in &decoded {
            match *ins {
                Ins::Def(c, v) => b.defs.push((c, v)),
                Ins::DefI(i, v) => b.int_defs.push((i, v)),
                Ins::DefB(i, v) => b.bool_defs.push((i, v)),
                _ => {}
            }
        }
        for ins in decoded {
            b.lower(ins)?;
        }
        if !b.open.is_empty() {
            return None;
        }
        // The end, where the main function and any subroutine that
        // doesn't return stop.
        b.ops.push(Op::Ret);
        for (at, label) in std::mem::take(&mut b.calls) {
            let to = b.labels.iter().find(|l| l.0 == label)?.1 as u32;
            match &mut b.ops[at] {
                Op::Call { to: t } | Op::CallBool { to: t, .. } | Op::CallPred { to: t, .. } => {
                    *t = to
                }
                _ => return None,
            }
        }
        let mut imm = vec![[0.0, 0.0, 0.0, 1.0]];
        imm.extend(b.defs.iter().map(|d| d.1));
        // Constants the function defines, read without an address, are
        // its own values.
        let defs = b.defs.clone();
        let fold = |s: &mut Src| {
            if let Loc::Const(c) = s.loc
                && let Some(i) = defs.iter().rposition(|d| d.0 == c)
            {
                s.loc = Loc::Imm(1 + i as u16);
            }
        };
        for op in &mut b.ops {
            match op {
                Op::Alu { src, .. } => src.iter_mut().for_each(fold),
                Op::Matrix { a, rows, .. } => {
                    fold(a);
                    rows.iter_mut().for_each(fold);
                }
                Op::SetA0 { src, .. } => fold(src),
                Op::Setp { a, b, .. }
                | Op::JumpUnlessCmp { a, b, .. }
                | Op::BreakCmp { a, b, .. } => {
                    fold(a);
                    fold(b);
                }
                _ => {}
            }
        }
        let relative_defs = b.relative_consts && !b.defs.is_empty();
        Some(Program {
            version,
            ops: b.ops,
            defs: b.defs,
            imm,
            int_defs: b.int_defs,
            bool_defs: b.bool_defs,
            relative_defs,
            temps: b.temps,
            outputs: b.outputs,
            inputs: b.inputs,
            declared_outputs: b.declared_outputs,
        })
    }
}

/// An instruction decoded from its tokens.
enum Ins {
    Nop,
    Def(u16, [f32; 4]),
    DefI(u8, [i32; 4]),
    DefB(u8, bool),
    /// DCL of an input or (vs_3_0) output register: usage token, the
    /// register.
    Dcl(u32, RawDst),
    Alu {
        alu: Alu,
        dst: RawDst,
        src: Vec<RawSrc>,
        pred: Option<RawSrc>,
    },
    Matrix {
        op: u32,
        dst: RawDst,
        a: RawSrc,
        b: RawSrc,
        pred: Option<RawSrc>,
    },
    SetA0 {
        dst: RawDst,
        src: RawSrc,
        nearest: bool,
        pred: Option<RawSrc>,
    },
    Setp {
        cmp: Cmp,
        dst: RawDst,
        a: RawSrc,
        b: RawSrc,
        pred: Option<RawSrc>,
    },
    If(RawSrc),
    Ifc(Cmp, RawSrc, RawSrc),
    Else,
    EndIf,
    Rep(RawSrc),
    Loop(RawSrc),
    EndLoop,
    Break,
    Breakc(Cmp, RawSrc, RawSrc),
    Breakp(RawSrc),
    Call(RawSrc),
    Callnz(RawSrc, RawSrc),
    Ret,
    Label(RawSrc),
}

fn decode(d: &mut Decoder, t: u32, version: Version) -> Option<Ins> {
    let op = t & 0xFFFF;
    let two = version.major >= 2;
    let predicated = t & 0x1000_0000 != 0;
    if predicated && !two {
        return None;
    }
    // An instruction with a destination, its predicate, its sources.
    let with = |d: &mut Decoder, n: usize| -> Option<(RawDst, Option<RawSrc>, Vec<RawSrc>)> {
        let dst = raw_dst(d)?;
        let pred = if predicated { Some(raw_src(d)?) } else { None };
        let src = (0..n).map(|_| raw_src(d)).collect::<Option<Vec<_>>>()?;
        Some((dst, pred, src))
    };
    Some(match op {
        NOP => Ins::Nop,
        DCL => {
            let usage = d.next()?;
            Ins::Dcl(usage, raw_dst(d)?)
        }
        DEF => {
            let r = raw_dst(d)?;
            let v: [f32; 4] = [
                f32::from_bits(d.next()?),
                f32::from_bits(d.next()?),
                f32::from_bits(d.next()?),
                f32::from_bits(d.next()?),
            ];
            if r.kind != R_CONST || r.by.is_some() {
                return None;
            }
            Ins::Def(r.num as u16, v)
        }
        DEFI if two => {
            let r = raw_dst(d)?;
            let v = [
                d.next()? as i32,
                d.next()? as i32,
                d.next()? as i32,
                d.next()? as i32,
            ];
            if r.kind != R_CONSTINT || r.num >= 16 {
                return None;
            }
            Ins::DefI(r.num as u8, v)
        }
        DEFB if two => {
            let r = raw_dst(d)?;
            let v = d.next()? != 0;
            if r.kind != R_CONSTBOOL || r.num >= 16 {
                return None;
            }
            Ins::DefB(r.num as u8, v)
        }
        M4X4 | M4X3 | M3X4 | M3X3 | M3X2 => {
            let (dst, pred, src) = with(d, 2)?;
            Ins::Matrix {
                op,
                dst,
                a: src[0],
                b: src[1],
                pred,
            }
        }
        MOVA if two => {
            let (dst, pred, src) = with(d, 1)?;
            if dst.kind != R_ADDR {
                return None;
            }
            Ins::SetA0 {
                dst,
                src: src[0],
                nearest: true,
                pred,
            }
        }
        SETP if two => {
            let (dst, pred, src) = with(d, 2)?;
            Ins::Setp {
                cmp: Cmp::of(t)?,
                dst,
                a: src[0],
                b: src[1],
                pred,
            }
        }
        IF if two => Ins::If(raw_src(d)?),
        IFC if two => Ins::Ifc(Cmp::of(t)?, raw_src(d)?, raw_src(d)?),
        ELSE if two => Ins::Else,
        ENDIF if two => Ins::EndIf,
        REP if two => Ins::Rep(raw_src(d)?),
        ENDREP if two => Ins::EndLoop,
        LOOP if two => {
            let al = raw_src(d)?;
            if al.kind != R_LOOP {
                return None;
            }
            Ins::Loop(raw_src(d)?)
        }
        ENDLOOP if two => Ins::EndLoop,
        BREAK if two => Ins::Break,
        BREAKC if two => Ins::Breakc(Cmp::of(t)?, raw_src(d)?, raw_src(d)?),
        BREAKP if two => Ins::Breakp(raw_src(d)?),
        CALL if two => Ins::Call(raw_src(d)?),
        CALLNZ if two => Ins::Callnz(raw_src(d)?, raw_src(d)?),
        RET if two => Ins::Ret,
        LABEL if two => Ins::Label(raw_src(d)?),
        _ => {
            let (alu, n) = alu_of(op, version)?;
            let (dst, pred, src) = with(d, n)?;
            if dst.kind == R_ADDR {
                // vs_1_x sets a0 with MOV.
                if alu != Alu::Mov || two {
                    return None;
                }
                return Some(Ins::SetA0 {
                    dst,
                    src: src[0],
                    nearest: false,
                    pred,
                });
            }
            Ins::Alu {
                alu,
                dst,
                src,
                pred,
            }
        }
    })
}

impl Builder {
    fn pred(&mut self, p: Option<RawSrc>) -> Option<Option<Pred>> {
        let Some(p) = p else {
            return Some(None);
        };
        if p.kind != R_PREDICATE || p.num != 0 || p.by.is_some() {
            return None;
        }
        // NOT is the only modifier a predicate takes.
        let not = match p.modifier {
            0 => false,
            13 => true,
            _ => return None,
        };
        Some(Some(Pred {
            swizzle: swizzle(p.swizzle),
            not,
        }))
    }

    /// A boolean constant's number, of an `if` or `callnz` source.
    fn bool_reg(p: RawSrc) -> Option<u8> {
        (p.kind == R_CONSTBOOL && p.num < 16 && p.by.is_none()).then_some(p.num as u8)
    }

    fn here(&self) -> u32 {
        self.ops.len() as u32
    }

    fn lower(&mut self, ins: Ins) -> Option<()> {
        match ins {
            Ins::Nop | Ins::Def(..) | Ins::DefI(..) | Ins::DefB(..) => {}
            Ins::Dcl(usage, r) => {
                let (u, index) = (usage & 0x1F, (usage >> 16) & 0xF);
                match r.kind {
                    R_INPUT if r.num < INPUTS as u32 => self.inputs.push((u, index, r.num)),
                    R_OUTPUT if self.version.major >= 3 && r.num < OUTPUTS3 as u32 => {
                        let declared = Declared {
                            register: r.num as u8,
                            mask: r.mask,
                        };
                        self.declared_outputs.push((u, index, declared));
                        let to = match (u, index) {
                            (USAGE_POSITION, 0) => Some(OPOS),
                            (USAGE_COLOR, 0 | 1) => Some(OD0 + index as usize),
                            (USAGE_TEXCOORD, 0..=7) => Some(OT0 + index as usize),
                            (USAGE_FOG, 0) => Some(OFOG),
                            (USAGE_PSIZE, 0) => Some(OPTS),
                            _ => None,
                        };
                        if let Some(to) = to {
                            self.outputs.push(OutMap {
                                from: r.num as u8,
                                mask: r.mask,
                                to: to as u16,
                                scalar: matches!(u, USAGE_FOG | USAGE_PSIZE),
                            });
                        }
                    }
                    // Samplers and the others: nothing to keep.
                    _ => {}
                }
            }
            Ins::Alu {
                alu,
                dst,
                src,
                pred,
            } => {
                let dst = self.dst(dst)?;
                if matches!(dst.to, To::A0 | To::P0) {
                    return None;
                }
                let pred = self.pred(pred)?;
                let mut s = [ZERO; 3];
                for (k, r) in src.into_iter().enumerate() {
                    s[k] = self.src(r)?;
                }
                self.ops.push(Op::Alu {
                    alu,
                    dst,
                    src: s,
                    pred,
                });
            }
            Ins::Matrix {
                op,
                dst,
                a,
                b,
                pred,
            } => {
                let (count, three) = match op {
                    M4X4 => (4, false),
                    M4X3 => (3, false),
                    M3X4 => (4, true),
                    M3X3 => (3, true),
                    _ => (2, true),
                };
                let dst = self.dst(dst)?;
                if matches!(dst.to, To::A0 | To::P0) {
                    return None;
                }
                let pred = self.pred(pred)?;
                let a = self.src(a)?;
                let mut rows = [ZERO; 4];
                for (k, row) in rows.iter_mut().enumerate().take(count) {
                    *row = self.src(RawSrc {
                        num: b.num + k as u32,
                        ..b
                    })?;
                }
                self.ops.push(Op::Matrix {
                    dst,
                    a,
                    rows,
                    count: count as u8,
                    three,
                    pred,
                });
            }
            Ins::SetA0 {
                dst,
                src,
                nearest,
                pred,
            } => {
                let pred = self.pred(pred)?;
                let src = self.src(src)?;
                self.ops.push(Op::SetA0 {
                    mask: if self.version.major < 2 { 1 } else { dst.mask },
                    src,
                    nearest,
                    pred,
                });
            }
            Ins::Setp {
                cmp,
                dst,
                a,
                b,
                pred,
            } => {
                if dst.kind != R_PREDICATE || dst.num != 0 {
                    return None;
                }
                let pred = self.pred(pred)?;
                let (a, b) = (self.src(a)?, self.src(b)?);
                self.ops.push(Op::Setp {
                    mask: dst.mask,
                    cmp,
                    a,
                    b,
                    pred,
                });
            }
            Ins::If(c) => {
                let jump = self.ops.len();
                let op = match Self::bool_reg(c) {
                    Some(b) => Op::JumpUnlessBool { b, to: 0 },
                    None => Op::JumpUnlessPred {
                        pred: self.pred(Some(c))?.unwrap(),
                        to: 0,
                    },
                };
                self.ops.push(op);
                self.open.push(Open::If {
                    jump,
                    else_jump: None,
                });
            }
            Ins::Ifc(cmp, a, b) => {
                let jump = self.ops.len();
                let (a, b) = (self.src(a)?, self.src(b)?);
                self.ops.push(Op::JumpUnlessCmp { cmp, a, b, to: 0 });
                self.open.push(Open::If {
                    jump,
                    else_jump: None,
                });
            }
            Ins::Else => {
                let here = self.ops.len();
                let Some(Open::If { jump, else_jump }) = self.open.last_mut() else {
                    return None;
                };
                if else_jump.is_some() {
                    return None;
                }
                *else_jump = Some(here);
                let jump = *jump;
                self.ops.push(Op::Jump(0));
                // The `if` jumps to what follows the `else`.
                set_target(&mut self.ops[jump], here as u32 + 1);
            }
            Ins::EndIf => {
                let here = self.here();
                let Some(Open::If { jump, else_jump }) = self.open.pop() else {
                    return None;
                };
                match else_jump {
                    Some(e) => set_target(&mut self.ops[e], here),
                    None => set_target(&mut self.ops[jump], here),
                }
            }
            Ins::Rep(i) | Ins::Loop(i) => {
                let sets_al = matches!(ins, Ins::Loop(_));
                if i.kind != R_CONSTINT || i.num >= 16 || i.by.is_some() {
                    return None;
                }
                let start = self.ops.len();
                self.ops.push(Op::LoopStart {
                    int: i.num as u8,
                    sets_al,
                    end: 0,
                });
                self.open.push(Open::Loop { start });
            }
            Ins::EndLoop => {
                let end = self.here();
                let Some(Open::Loop { start }) = self.open.pop() else {
                    return None;
                };
                if let Op::LoopStart { end: e, .. } = &mut self.ops[start] {
                    *e = end;
                }
                self.ops.push(Op::LoopEnd {
                    start: start as u32,
                });
            }
            Ins::Break | Ins::Breakc(..) | Ins::Breakp(_) => {
                if !self.open.iter().any(|o| matches!(o, Open::Loop { .. })) {
                    return None;
                }
                let op = match ins {
                    Ins::Breakc(cmp, a, b) => Op::BreakCmp {
                        cmp,
                        a: self.src(a)?,
                        b: self.src(b)?,
                    },
                    Ins::Breakp(p) => Op::BreakPred(self.pred(Some(p))?.unwrap()),
                    _ => Op::Break,
                };
                self.ops.push(op);
            }
            Ins::Call(l) => {
                let label = label_of(l)?;
                self.calls.push((self.ops.len(), label));
                self.ops.push(Op::Call { to: 0 });
            }
            Ins::Callnz(l, c) => {
                let label = label_of(l)?;
                self.calls.push((self.ops.len(), label));
                let op = match Self::bool_reg(c) {
                    Some(b) => Op::CallBool { b, to: 0 },
                    None => Op::CallPred {
                        pred: self.pred(Some(c))?.unwrap(),
                        to: 0,
                    },
                };
                self.ops.push(op);
            }
            Ins::Ret => self.ops.push(Op::Ret),
            Ins::Label(l) => {
                let label = label_of(l)?;
                self.labels.push((label, self.ops.len()));
            }
        }
        Some(())
    }
}

fn label_of(l: RawSrc) -> Option<u32> {
    (l.kind == R_LABEL).then_some(l.num)
}

fn set_target(op: &mut Op, here: u32) {
    match op {
        Op::Jump(to)
        | Op::JumpUnlessBool { to, .. }
        | Op::JumpUnlessCmp { to, .. }
        | Op::JumpUnlessPred { to, .. } => *to = here,
        _ => {}
    }
}

/// A loop or a call on its stack.
#[derive(Clone, Copy, Default)]
struct Frame {
    left: i32,
    step: i32,
    /// aL before the loop, which it gets back when the loop ends.
    al: i32,
    sets_al: bool,
    end: u32,
}

/// A vertex as the program runs it.
struct Machine<'a> {
    p: &'a Program,
    b: &'a Bindings<'a>,
    ints: [[i32; 4]; 16],
    bools: u32,
    r: [[f32; 4]; FILE],
    a0: [i32; 4],
    al: i32,
    p0: [bool; 4],
    loops: [Frame; MAX_DEPTH],
    depth: usize,
    calls: [u32; MAX_DEPTH],
    call_depth: usize,
}

fn dp3(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn dp4(a: [f32; 4], b: [f32; 4]) -> f32 {
    dp3(a, b) + a[3] * b[3]
}

impl Machine<'_> {
    #[inline(always)]
    fn addr(&self, by: Addr) -> i32 {
        match by {
            Addr::A0(c) => self.a0[c as usize & 3],
            Addr::Al => self.al,
        }
    }

    /// A float constant of the device's, as the function sees it.
    #[inline(always)]
    fn constant(&self, c: i32) -> [f32; 4] {
        let Ok(c) = usize::try_from(c) else {
            return [0.0; 4];
        };
        if self.p.relative_defs
            && let Some(d) = self.p.defs.iter().rev().find(|d| d.0 as usize == c)
        {
            return d.1;
        }
        self.b
            .floats
            .get(c)
            .map_or([0.0; 4], |v| v.map(f32::from_bits))
    }

    #[inline(always)]
    fn src(&self, s: &Src) -> [f32; 4] {
        let raw = match s.loc {
            Loc::Reg(i) => self.r[i as usize],
            Loc::Imm(i) => self.p.imm[i as usize],
            Loc::Const(c) => self
                .b
                .floats
                .get(c as usize)
                .map_or([0.0; 4], |v| v.map(f32::from_bits)),
            Loc::ConstRel { base, by } => self.constant(base as i32 + self.addr(by)),
            Loc::RegRel { base, by } => {
                let i = base as i32 + self.addr(by);
                if (V0 as i32..(V0 + INPUTS) as i32).contains(&i) {
                    self.r[i as usize]
                } else {
                    [0.0; 4]
                }
            }
            Loc::A0 => self.a0.map(|a| a as f32),
            Loc::Al => [self.al as f32; 4],
        };
        let v = if s.plain {
            raw
        } else {
            let w = s.swizzle;
            [
                raw[w[0] as usize],
                raw[w[1] as usize],
                raw[w[2] as usize],
                raw[w[3] as usize],
            ]
        };
        match s.modifier {
            Modifier::None => v,
            Modifier::Neg => v.map(|x| -x),
            Modifier::Abs => v.map(f32::abs),
            Modifier::AbsNeg => v.map(|x| -x.abs()),
        }
    }

    /// The components the predicate `p` lets through of `mask`.
    #[inline(always)]
    fn allowed(&self, mask: u8, p: &Option<Pred>) -> u8 {
        let Some(p) = p else {
            return mask;
        };
        let mut m = 0;
        for i in 0..4 {
            if self.p0[p.swizzle[i] as usize] != p.not {
                m |= 1 << i;
            }
        }
        mask & m
    }

    #[inline(always)]
    fn write(&mut self, d: &Dst, value: [f32; 4], pred: &Option<Pred>) {
        let mask = self.allowed(d.mask, pred);
        let i = match d.to {
            To::Reg(i) => i as usize,
            To::RegRel(base) => {
                let i = base as i32 + self.al;
                if !(O0 as i32..(O0 + OUTPUTS3) as i32).contains(&i) {
                    return;
                }
                i as usize
            }
            _ => return,
        };
        let value = if d.saturate {
            value.map(|x| x.clamp(0.0, 1.0))
        } else {
            value
        };
        let r = &mut self.r[i];
        if mask == 0xF {
            *r = value;
        } else {
            for (k, c) in r.iter_mut().enumerate() {
                if mask & 1 << k != 0 {
                    *c = value[k];
                }
            }
        }
    }

    fn alu(&self, alu: Alu, s: &[Src; 3]) -> [f32; 4] {
        let a = self.src(&s[0]);
        let pair = |f: fn(f32, f32) -> f32| {
            let b = self.src(&s[1]);
            [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
        };
        match alu {
            Alu::Mov => a,
            Alu::Add => pair(|x, y| x + y),
            Alu::Sub => pair(|x, y| x - y),
            Alu::Mul => pair(|x, y| x * y),
            Alu::Mad => {
                let (b, c) = (self.src(&s[1]), self.src(&s[2]));
                std::array::from_fn(|k| a[k] * b[k] + c[k])
            }
            Alu::Rcp => {
                let x = a[3];
                [if x == 1.0 { 1.0 } else { 1.0 / x }; 4]
            }
            Alu::Rsq => {
                let x = a[3].abs();
                [if x == 1.0 { 1.0 } else { 1.0 / x.sqrt() }; 4]
            }
            Alu::Dp3 => [dp3(a, self.src(&s[1])); 4],
            Alu::Dp4 => [dp4(a, self.src(&s[1])); 4],
            Alu::Min => pair(f32::min),
            Alu::Max => pair(f32::max),
            Alu::Slt => pair(|x, y| (x < y) as u32 as f32),
            Alu::Sge => pair(|x, y| (x >= y) as u32 as f32),
            Alu::Exp => [a[3].exp2(); 4],
            Alu::Log => {
                let x = a[3].abs();
                [if x == 0.0 {
                    f32::NEG_INFINITY
                } else {
                    x.log2()
                }; 4]
            }
            Alu::Expp1 => {
                let x = a[3];
                let fl = x.floor();
                [fl.exp2(), x - fl, x.exp2(), 1.0]
            }
            Alu::Logp1 => {
                let x = a[3].abs();
                if x == 0.0 {
                    [f32::NEG_INFINITY, 1.0, f32::NEG_INFINITY, 1.0]
                } else {
                    let e = x.log2().floor();
                    [e, x / e.exp2(), x.log2(), 1.0]
                }
            }
            Alu::Lit => {
                let power = a[3].clamp(-128.0, 128.0);
                let diffuse = a[0].max(0.0);
                let specular = if a[0] > 0.0 && a[1] > 0.0 {
                    a[1].powf(power)
                } else {
                    0.0
                };
                [1.0, diffuse, specular, 1.0]
            }
            Alu::Dst => {
                let b = self.src(&s[1]);
                [1.0, a[1] * b[1], a[2], b[3]]
            }
            Alu::Lrp => {
                let (b, c) = (self.src(&s[1]), self.src(&s[2]));
                std::array::from_fn(|k| a[k] * (b[k] - c[k]) + c[k])
            }
            Alu::Frc => a.map(|x| x - x.floor()),
            Alu::Pow => [a[3].abs().powf(self.src(&s[1])[3]); 4],
            Alu::Crs => {
                let b = self.src(&s[1]);
                [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                    0.0,
                ]
            }
            Alu::Sgn => a.map(|x| {
                if x > 0.0 {
                    1.0
                } else if x < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }),
            Alu::Abs => a.map(f32::abs),
            Alu::Nrm => {
                let l = dp3(a, a);
                let f = if l == 0.0 { 0.0 } else { 1.0 / l.sqrt() };
                a.map(|x| x * f)
            }
            Alu::Sincos => {
                let x = a[3];
                [x.cos(), x.sin(), 0.0, 0.0]
            }
            Alu::Texldl => [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn int(&self, i: u8) -> [i32; 4] {
        self.ints[i as usize & 15]
    }

    fn bool(&self, b: u8) -> bool {
        self.bools & 1 << (b & 15) != 0
    }

    fn pred_any(&self, p: &Pred) -> bool {
        // A predicate that decides flow takes one component.
        self.p0[p.swizzle[0] as usize] != p.not
    }

    /// Leave the innermost loop: the place after its end.
    fn leave(&mut self) -> Option<u32> {
        self.depth = self.depth.checked_sub(1)?;
        let f = self.loops[self.depth];
        if f.sets_al {
            self.al = f.al;
        }
        Some(f.end + 1)
    }

    fn run(&mut self) {
        let ops = &self.p.ops;
        let mut pc = 0usize;
        // A bound on the operations a vertex runs, past which it stops:
        // about 256 times the 65535 instructions the caps let a function
        // run (MaxVShaderInstructionsExecuted), which only a broken one
        // passes.
        let mut budget: u32 = 1 << 24;
        while let Some(op) = ops.get(pc) {
            pc += 1;
            budget -= 1;
            if budget == 0 {
                return;
            }
            match op {
                Op::Alu {
                    alu,
                    dst,
                    src,
                    pred,
                } => {
                    let v = self.alu(*alu, src);
                    self.write(dst, v, pred);
                }
                Op::Matrix {
                    dst,
                    a,
                    rows,
                    count,
                    three,
                    pred,
                } => {
                    let a = self.src(a);
                    let mut v = [0.0; 4];
                    for (k, row) in rows.iter().enumerate().take(*count as usize) {
                        let r = self.src(row);
                        v[k] = if *three { dp3(a, r) } else { dp4(a, r) };
                    }
                    self.write(dst, v, pred);
                }
                Op::SetA0 {
                    mask,
                    src,
                    nearest,
                    pred,
                } => {
                    let v = self.src(src);
                    let mask = self.allowed(*mask, pred);
                    for (k, x) in v.iter().enumerate() {
                        if mask & 1 << k != 0 {
                            let x = if *nearest { x.round() } else { x.floor() };
                            self.a0[k] = x as i32;
                        }
                    }
                }
                Op::Setp {
                    mask,
                    cmp,
                    a,
                    b,
                    pred,
                } => {
                    let (a, b) = (self.src(a), self.src(b));
                    let mask = self.allowed(*mask, pred);
                    for k in 0..4 {
                        if mask & 1 << k != 0 {
                            self.p0[k] = cmp.test(a[k], b[k]);
                        }
                    }
                }
                Op::Jump(to) => pc = *to as usize,
                Op::JumpUnlessBool { b, to } => {
                    if !self.bool(*b) {
                        pc = *to as usize;
                    }
                }
                Op::JumpUnlessCmp { cmp, a, b, to } => {
                    if !cmp.test(self.src(a)[0], self.src(b)[0]) {
                        pc = *to as usize;
                    }
                }
                Op::JumpUnlessPred { pred, to } => {
                    if !self.pred_any(pred) {
                        pc = *to as usize;
                    }
                }
                Op::LoopStart { int, sets_al, end } => {
                    let i = self.int(*int);
                    let count = i[0].clamp(0, 255);
                    if count == 0 {
                        pc = *end as usize + 1;
                        continue;
                    }
                    if self.depth == MAX_DEPTH {
                        return;
                    }
                    self.loops[self.depth] = Frame {
                        left: count,
                        step: i[2],
                        al: self.al,
                        sets_al: *sets_al,
                        end: *end,
                    };
                    self.depth += 1;
                    if *sets_al {
                        self.al = i[1];
                    }
                }
                Op::LoopEnd { start } => {
                    let Some(f) = self.depth.checked_sub(1).map(|d| &mut self.loops[d]) else {
                        return;
                    };
                    f.left -= 1;
                    if f.left > 0 {
                        if f.sets_al {
                            self.al += f.step;
                        }
                        pc = *start as usize + 1;
                    } else {
                        let Some(next) = self.leave() else {
                            return;
                        };
                        pc = next as usize;
                    }
                }
                Op::Break => {
                    let Some(next) = self.leave() else {
                        return;
                    };
                    pc = next as usize;
                }
                Op::BreakCmp { cmp, a, b } => {
                    if cmp.test(self.src(a)[0], self.src(b)[0]) {
                        let Some(next) = self.leave() else {
                            return;
                        };
                        pc = next as usize;
                    }
                }
                Op::BreakPred(p) => {
                    if self.pred_any(p) {
                        let Some(next) = self.leave() else {
                            return;
                        };
                        pc = next as usize;
                    }
                }
                Op::Call { to } | Op::CallBool { to, .. } | Op::CallPred { to, .. } => {
                    let go = match op {
                        Op::CallBool { b, .. } => self.bool(*b),
                        Op::CallPred { pred, .. } => self.pred_any(pred),
                        _ => true,
                    };
                    if go {
                        if self.call_depth == MAX_DEPTH {
                            return;
                        }
                        self.calls[self.call_depth] = pc as u32;
                        self.call_depth += 1;
                        pc = *to as usize;
                    }
                }
                Op::Ret => {
                    if self.call_depth == 0 {
                        return;
                    }
                    self.call_depth -= 1;
                    pc = self.calls[self.call_depth] as usize;
                }
            }
        }
    }
}

/// The value an output has where the function doesn't write it.
const OUTPUT_DEFAULTS: [[f32; 4]; O0 - OPOS] = {
    let mut o = [[0.0, 0.0, 0.0, 1.0]; O0 - OPOS];
    o[OFOG - OPOS] = [1.0, 0.0, 0.0, 0.0];
    o[OD0 - OPOS] = [1.0; 4];
    o[OD0 + 1 - OPOS] = [0.0; 4];
    o
};

impl Program {
    /// The integer and boolean constants a draw runs the program with:
    /// the device's, and the function's own in their place.
    pub fn bindings<'a>(
        &self,
        floats: &'a [[u32; 4]],
        ints: &[[u32; 4]],
        bools: &[u32],
    ) -> Bindings<'a> {
        let mut b = Bindings {
            floats,
            ints: [[0; 4]; 16],
            bools: 0,
        };
        for (i, v) in ints.iter().take(16).enumerate() {
            b.ints[i] = v.map(|x| x as i32);
        }
        for (i, v) in bools.iter().take(16).enumerate() {
            if *v != 0 {
                b.bools |= 1 << i;
            }
        }
        for (i, v) in &self.int_defs {
            b.ints[*i as usize] = *v;
        }
        for &(i, v) in &self.bool_defs {
            b.bools = b.bools & !(1 << i) | (v as u32) << i;
        }
        b
    }

    /// The output register a vs_3_0 function declares with the usage
    /// (D3DDECLUSAGE) and index, and its mask, whose value
    /// `Declared::value` takes from what `run_registers` gives.
    pub fn declared_output(&self, usage: u32, index: u32) -> Option<Declared> {
        self.declared_outputs
            .iter()
            .find(|&&(u, i, _)| u == usage && i == index)
            .map(|&(_, _, d)| d)
    }

    /// Run the program on each vertex of `regs` (its input registers
    /// v0 to v15 first): what each wrote.
    pub fn run(&self, b: &Bindings, regs: &[[[f32; 4]; REGISTERS]]) -> Vec<Output> {
        self.execute(b, regs, |_, o| o)
    }

    /// `run`, with each vertex's vs_3_0 output registers o0 to o11 as
    /// the function left them, for ProcessVertices's outputs of usages
    /// that no fixed-function output has.
    pub fn run_registers(
        &self,
        b: &Bindings,
        regs: &[[[f32; 4]; REGISTERS]],
    ) -> Vec<(Output, [[f32; 4]; OUTPUTS3])> {
        self.execute(b, regs, |r, o| (o, std::array::from_fn(|k| r[O0 + k])))
    }

    fn execute<T>(
        &self,
        b: &Bindings,
        regs: &[[[f32; 4]; REGISTERS]],
        pick: impl Fn(&[[f32; 4]; FILE], Output) -> T,
    ) -> Vec<T> {
        let mut m = Machine {
            p: self,
            b,
            ints: b.ints,
            bools: b.bools,
            r: [[0.0; 4]; FILE],
            a0: [0; 4],
            al: 0,
            p0: [false; 4],
            loops: [Frame::default(); MAX_DEPTH],
            depth: 0,
            calls: [0; MAX_DEPTH],
            call_depth: 0,
        };
        let three = self.version.major >= 3;
        regs.iter()
            .map(|v| {
                m.r[T0..T0 + self.temps].fill([0.0; 4]);
                m.r[V0..V0 + INPUTS].copy_from_slice(&v[..INPUTS]);
                m.r[OPOS..O0].copy_from_slice(&OUTPUT_DEFAULTS);
                if three {
                    m.r[O0..FILE].fill([0.0; 4]);
                }
                m.a0 = [0; 4];
                m.al = 0;
                m.p0 = [false; 4];
                m.depth = 0;
                m.call_depth = 0;
                m.run();
                for o in &self.outputs {
                    let from = m.r[O0 + o.from as usize];
                    let to = &mut m.r[o.to as usize];
                    if o.scalar {
                        to[0] = from[o.mask.trailing_zeros() as usize & 3];
                        continue;
                    }
                    // The components the DCL names, in their places, as
                    // a pixel shader's DCL of the same mask reads them.
                    for (c, v) in from.iter().enumerate() {
                        if o.mask & 1 << c != 0 {
                            to[c] = *v;
                        }
                    }
                }
                let output = Output {
                    position: m.r[OPOS],
                    colors: [m.r[OD0], m.r[OD0 + 1]],
                    tex: std::array::from_fn(|k| m.r[OT0 + k]),
                    fog: m.r[OFOG][0],
                    point_size: m.r[OPTS][0],
                };
                pick(&m.r, output)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMP: u32 = 0;
    const INPUT: u32 = 1;
    const CONST: u32 = 2;
    const RASTOUT: u32 = 4;
    const ATTROUT: u32 = 5;
    const OUTPUT: u32 = 6;
    const CONSTINT: u32 = 7;
    const CONSTBOOL: u32 = 14;
    const LOOP: u32 = 15;
    const LABEL: u32 = 18;
    const PREDICATE: u32 = 19;
    const XYZW: u32 = 0xE4;

    fn reg(kind: u32, num: u32) -> u32 {
        0x8000_0000 | (kind & 7) << 28 | (kind & 0x18) << 8 | num
    }
    fn dst(kind: u32, num: u32) -> u32 {
        reg(kind, num) | 0xF << 16
    }
    fn src(kind: u32, num: u32) -> u32 {
        reg(kind, num) | XYZW << 16
    }
    /// An instruction of version 2 or 3, with its operands' length.
    fn op(out: &mut Vec<u32>, code: u32, operands: &[u32]) {
        out.push(code | (operands.len() as u32) << 24);
        out.extend_from_slice(operands);
    }
    fn def(out: &mut Vec<u32>, code: u32, d: u32, v: [u32; 4]) {
        op(out, code, &[d, v[0], v[1], v[2], v[3]]);
    }
    fn f(v: f32) -> u32 {
        v.to_bits()
    }

    fn run_one(tokens: &[u32], floats: &[[u32; 4]], v0: [f32; 4]) -> Output {
        let p = Program::compile(tokens).expect("the shader compiles");
        let b = p.bindings(floats, &[], &[]);
        let mut regs = [[[0.0; 4]; REGISTERS]];
        regs[0][0] = v0;
        p.run(&b, &regs).remove(0)
    }

    /// vs_2_0: a `rep` of four under `if b0` adds c1 to r0, a call to a
    /// subroutine doubles it, and r0 goes to oD0: 8.
    #[test]
    fn a_vs_2_0_repeats_branches_and_calls() {
        let mut t = vec![0xFFFE_0200];
        op(&mut t, 0x1F, &[0x8000_0000, dst(INPUT, 0)]);
        op(&mut t, 0x2F, &[dst(CONSTBOOL, 0), 1]);
        def(&mut t, 0x30, dst(CONSTINT, 0), [4, 0, 0, 0]);
        def(&mut t, 0x51, dst(CONST, 1), [f(1.0); 4]);
        op(&mut t, 0x01, &[dst(TEMP, 0), src(CONST, 0)]);
        op(&mut t, 0x26, &[src(CONSTINT, 0)]);
        op(&mut t, 0x28, &[src(CONSTBOOL, 0)]);
        op(&mut t, 0x02, &[dst(TEMP, 0), src(TEMP, 0), src(CONST, 1)]);
        op(&mut t, 0x2B, &[]);
        op(&mut t, 0x27, &[]);
        op(&mut t, 0x19, &[src(LABEL, 0)]);
        op(&mut t, 0x01, &[dst(RASTOUT, 0), src(INPUT, 0)]);
        op(&mut t, 0x01, &[dst(ATTROUT, 0), src(TEMP, 0)]);
        op(&mut t, 0x1C, &[]);
        op(&mut t, 0x1E, &[src(LABEL, 0)]);
        op(&mut t, 0x02, &[dst(TEMP, 0), src(TEMP, 0), src(TEMP, 0)]);
        op(&mut t, 0x1C, &[]);
        t.push(0xFFFF);
        let out = run_one(&t, &[[0; 4]], [1.0, 2.0, 3.0, 1.0]);
        assert_eq!(out.position, [1.0, 2.0, 3.0, 1.0]);
        assert_eq!(out.colors[0], [8.0; 4]);
    }

    /// vs_3_0: outputs declared by usage, a `loop` that sums c1[aL] to
    /// c3[aL], and a move predicated on that sum being above 0.
    #[test]
    fn a_vs_3_0_loops_by_al_and_predicates() {
        let mut t = vec![0xFFFE_0300];
        op(&mut t, 0x1F, &[0x8000_0000, dst(INPUT, 0)]);
        op(&mut t, 0x1F, &[0x8000_0000, dst(OUTPUT, 0)]);
        op(&mut t, 0x1F, &[0x8000_000A, dst(OUTPUT, 1)]);
        def(&mut t, 0x30, dst(CONSTINT, 0), [3, 1, 1, 0]);
        op(&mut t, 0x01, &[dst(OUTPUT, 0), src(INPUT, 0)]);
        op(&mut t, 0x01, &[dst(TEMP, 0), src(CONST, 0)]);
        op(&mut t, 0x1B, &[src(LOOP, 0), src(CONSTINT, 0)]);
        let relative = src(CONST, 0) | 0x2000;
        op(
            &mut t,
            0x02,
            &[dst(TEMP, 0), src(TEMP, 0), relative, reg(LOOP, 0)],
        );
        op(&mut t, 0x1D, &[]);
        // setp_gt p0, r0, c0
        op(
            &mut t,
            0x5E | 1 << 16,
            &[dst(PREDICATE, 0), src(TEMP, 0), src(CONST, 0)],
        );
        op(
            &mut t,
            0x01 | 1 << 28,
            &[dst(OUTPUT, 1), src(PREDICATE, 0), src(TEMP, 0)],
        );
        t.push(0xFFFF);
        let c = |v: f32| [f(v); 4];
        let floats = [c(0.0), c(1.0), c(2.0), c(4.0)];
        let out = run_one(&t, &floats, [1.0, 2.0, 3.0, 1.0]);
        assert_eq!(out.position, [1.0, 2.0, 3.0, 1.0]);
        assert_eq!(out.colors[0], [7.0; 4]);
    }

    /// vs_3_0: an output declared as a normal, which no fixed-function
    /// output has, is found by its usage and given as the components of
    /// its register that its DCL names; fog packed into the register's
    /// w stays out of it.
    #[test]
    fn a_vs_3_0_gives_an_output_of_any_usage() {
        let mut t = vec![0xFFFE_0300];
        op(&mut t, 0x1F, &[0x8000_0000, dst(INPUT, 0)]);
        op(&mut t, 0x1F, &[0x8000_0000, dst(OUTPUT, 0)]);
        // dcl_normal o2.xyz and dcl_fog o2.w.
        op(&mut t, 0x1F, &[0x8000_0003, reg(OUTPUT, 2) | 0x7 << 16]);
        op(&mut t, 0x1F, &[0x8000_000B, reg(OUTPUT, 2) | 0x8 << 16]);
        op(&mut t, 0x01, &[dst(OUTPUT, 0), src(INPUT, 0)]);
        op(&mut t, 0x01, &[dst(OUTPUT, 2), src(INPUT, 0)]);
        t.push(0xFFFF);
        let p = Program::compile(&t).expect("the shader compiles");
        let normal = Declared {
            register: 2,
            mask: 0x7,
        };
        assert_eq!(p.declared_output(3, 0), Some(normal));
        assert_eq!(p.declared_output(3, 1), None);
        let b = p.bindings(&[], &[], &[]);
        let mut regs = [[[0.0; 4]; REGISTERS]];
        regs[0][0] = [1.0, 2.0, 3.0, 4.0];
        let (out, registers) = p.run_registers(&b, &regs).remove(0);
        assert_eq!(out.position, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(out.fog, 4.0);
        assert_eq!(registers[2], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(normal.value(&registers), [1.0, 2.0, 3.0, 1.0]);
    }
}
