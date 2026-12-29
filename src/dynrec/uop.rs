//! The operations translated instructions are made of, which each code
//! generator turns into host code. They mean what the interpreter's
//! handlers do, flags included (see `cpu::alu`), and an instruction checks
//! everything that can fault before it changes anything, as the handlers
//! do: a MemRef or CheckLimit never follows a Set, Store or flag change.

use iced_x86::ConditionCode;

use crate::cpu::Seg;
use crate::cpu::alu::ShiftOp;

/// A host register holding a 32-bit value while an instruction runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct T(pub u8);

pub const T0: T = T(0);
pub const T1: T = T(1);
pub const T2: T = T(2);

/// A general-purpose register: its slot (EAX..EDI), whether it is the
/// high byte of the slot's low word (AH..BH), and its size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gpr {
    pub index: u8,
    pub high: bool,
    pub size: u8,
}

/// Where a shift by a variable count (`Uop::ShiftVar`, and
/// `Uop::DoubleShiftVar`, which only takes CL) reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Count {
    /// A register: CL.
    Reg(Gpr),
    /// An immediate count of 0 of a dword's shift, which changes nothing
    /// (`translate::shift`).
    Const(u8),
    /// The byte of RAM at a physical address: the count of a shift by an
    /// immediate, which the program changes (see
    /// `translate::live_immediate`).
    Code(u32),
}

impl Gpr {
    pub const fn dword(index: u8) -> Gpr {
        Gpr { index, high: false, size: 4 }
    }

    pub const fn word(index: u8) -> Gpr {
        Gpr { index, high: false, size: 2 }
    }
}

/// A host register holding a double while an FPU instruction runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct X(pub u8);

/// When rounding an FPU register's double (itself the 80 bits rounded to
/// nearest) could give another result than rounding the 80 bits: rounding
/// to nearest is monotonic and keeps every double, so a second rounding of
/// the double comes out as one of the 80 bits unless the double is a
/// boundary of the second rounding (`Uop::FBailPrecise`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precise {
    /// To a double, where the control word rounds other than to nearest.
    Directed,
    /// To an integer, where the double in x is one or halfway between two
    /// (or is 2^52 or more, or not finite). A double of 0 needs no handler:
    /// rounding to nearest or chopping makes 0 of the 80 bits too, and
    /// `Uop::FToInt` calls the handlers' code for the other roundings.
    Int(X),
}

pub const X0: X = X(0);
pub const X1: X = X(1);

/// An MMX or SSE register: MMn (the significand of physical FPU register
/// n) or XMMn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vr {
    Mm(u8),
    Xmm(u8),
}

/// What `Uop::VLoad` puts in a host register, zero-extended to 128 bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VSrc {
    /// The register's 64 or 128 bits.
    R(Vr),
    /// A dword.
    T(T),
    /// The `size` bytes (8 or 16) at handle m, which is RAM's
    /// (`BailUnlessRam`).
    Mem { m: T, size: u8 },
}

/// Whether the code generators have inline code for sums under a control
/// word with the upper byte `rounding`: 24 or 53 bits, to nearest or toward
/// zero (their `fpu_sum`).
pub fn has_inline_sums(rounding: u8) -> bool {
    matches!(rounding & 0xF, 0 | 2 | 0xC | 0xE)
}

/// Whether what `uop` does depends on the FPU's precision or rounding, so
/// that a block's code is shorter where it knows them
/// (`BlockData::fpu_rounding`).
pub fn rounds(uop: &Uop) -> bool {
    matches!(
        uop,
        Uop::FAddSt { .. }
            | Uop::FAddValue { .. }
            | Uop::FToSingle { .. }
            | Uop::FToInt { .. }
            | Uop::FBailPrecise { when: Precise::Directed, .. }
    )
}

/// The FPU registers known to hold a double and no more after `uop` ran in
/// translated code (`FpuRegs`: their 80 bits are stale), as ST(i) in bit i,
/// where `known` were before it. The code generators leave out what a
/// register that isn't stale needs. A register that an operation may leave
/// with 80 bits of its own, on any of its paths, isn't known after it.
///
/// That includes an instruction's handler, where the block goes on after
/// it (`BailUnlessRam`): it has to leave a double where this says one is.
/// The handlers of FXCH, FLD ST(i) and FST ST(i) don't, and are reached
/// only through `FpuGuard`, which ends the block. Those of fast mode's
/// sums do because `Cpu::set_fpu_fast` throws the blocks away.
pub fn known_doubles(known: u8, uop: &Uop) -> u8 {
    match *uop {
        Uop::FSet { i, .. } => known | 1 << i,
        Uop::FPush { .. } => known << 1 | 1,
        Uop::FPop { n } => known >> n,
        Uop::FCopy { dst: None, src } => known << 1 | known >> src & 1,
        Uop::FCopy { dst: Some(dst), src } => known & !(1 << dst) | (known >> src & 1) << dst,
        Uop::FXch { i, fast: true } => known | 1 | 1 << i,
        Uop::FXch { i, fast: false } => {
            let differ = (known ^ known >> i) & 1;
            known ^ (differ | differ << i)
        }
        // Pushes of 80 bits.
        Uop::FPushInt64 { .. } | Uop::FLoad80 { .. } | Uop::FLoadConst { .. } => known << 1,
        // (0 / 0 gives the 80 bits' real indefinite.)
        Uop::FDiv { i, .. } => known & !(1 << i),
        Uop::FAddSt { dst, .. } => known & !(1 << dst),
        Uop::FAddValue { .. } | Uop::FSqrt | Uop::FRndint => known & !1,
        // (`FpuRegs::neg` and `abs`: a double stays one.)
        Uop::FChs | Uop::FAbs => known,
        // (They push or pop, some only for some operands.)
        Uop::FTrig { .. } | Uop::FYl2x | Uop::FHandler { .. } => 0,
        // An MMX instruction makes the registers' 80 bits, and with
        // `EnterMmx` moves the stack top.
        Uop::EnterMmx | Uop::Emms | Uop::VSet { dst: Vr::Mm(_), .. } => 0,
        _ => known,
    }
}

/// Operations on two host registers' bits that leave the guest's MXCSR
/// alone (`Uop::VOp`): a = a OP b, as the SSE2 instruction of the name
/// does it on 128 bits, but where said. An MMX instruction's operands are
/// in the low quadwords, and only its result's low quadword counts.
/// `Rcp` and `Rsqrt` load the host's MXCSR around them, and leave it
/// with its exception flags clear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VOp {
    Andps,
    Andnps,
    Orps,
    Xorps,
    Unpcklps,
    Unpckhps,
    Shufps(u8),
    /// MOVSS between registers: b's low single into a.
    Movss,
    /// b's low quadword into a's (MOVLPS from memory).
    Movsd,
    Movlhps,
    Movhlps,
    Paddb,
    Paddw,
    Paddd,
    Paddsb,
    Paddsw,
    Paddusb,
    Paddusw,
    Psubb,
    Psubw,
    Psubd,
    Psubsb,
    Psubsw,
    Psubusb,
    Psubusw,
    Pmullw,
    Pmulhw,
    Pmulhuw,
    Pmaddwd,
    Pcmpeqb,
    Pcmpeqw,
    Pcmpeqd,
    Pcmpgtb,
    Pcmpgtw,
    Pcmpgtd,
    Pand,
    Pandn,
    Por,
    Pxor,
    Pavgb,
    Pavgw,
    Pminub,
    Pmaxub,
    Pminsw,
    Pmaxsw,
    Psadbw,
    /// Shifts by b's low quadword.
    Psllw,
    Pslld,
    Psllq,
    Psrlw,
    Psrld,
    Psrlq,
    Psraw,
    Psrad,
    /// Shifts of a by a constant (b unused).
    ShiftImm(VShift, u8),
    /// The MMX packs: a's low quadword's lanes, then b's, each saturated
    /// into a lane half as wide.
    Packsswb,
    Packssdw,
    Packuswb,
    /// The MMX unpacks: a's and b's low (or `high`) dwords' lanes,
    /// interleaved.
    Punpcklbw,
    Punpcklwd,
    Punpckldq,
    Punpckhbw,
    Punpckhwd,
    Punpckhdq,
    /// PSHUFW: a's low four words, from b's as the constant names them.
    Pshufw(u8),
    /// RCPPS, or RCPSS (`scalar`: b's low single into a's, the others
    /// stay): the reciprocal of each single, as
    /// `sse::float::reciprocal` approximates it.
    Rcp { scalar: bool },
    /// RSQRTPS and RSQRTSS: the reciprocal square root, as
    /// `sse::float::reciprocal_sqrt` approximates it.
    Rsqrt { scalar: bool },
}

/// The shift of `VOp::ShiftImm`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VShift {
    Psllw,
    Pslld,
    Psllq,
    Psrlw,
    Psrld,
    Psrlq,
    Psraw,
    Psrad,
}

impl VShift {
    /// The same shift by b's low quadword.
    pub fn by_quadword(self) -> VOp {
        match self {
            VShift::Psllw => VOp::Psllw,
            VShift::Pslld => VOp::Pslld,
            VShift::Psllq => VOp::Psllq,
            VShift::Psrlw => VOp::Psrlw,
            VShift::Psrld => VOp::Psrld,
            VShift::Psrlq => VOp::Psrlq,
            VShift::Psraw => VOp::Psraw,
            VShift::Psrad => VOp::Psrad,
        }
    }
}

/// Floating-point operations on two host registers (`Uop::VFloat`): a = a
/// OP b, as the SSE instruction does it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VFloatOp {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    Sqrt,
    /// CMPPS and CMPSS with predicate 0 to 7.
    Cmp(u8),
    /// CVTPS2PI and CVTTPS2PI (`truncate`): b's low two singles into
    /// dwords in a's low quadword. With `scalar`, CVTSS2SI and CVTTSS2SI:
    /// b's low single into a's low dword.
    ToInt { truncate: bool },
    /// CVTPI2PS: the two dwords in b's low quadword into a's low two
    /// singles. With `scalar`, CVTSI2SS: b's low dword into a's low
    /// single.
    FromInt,
    /// COMISS, or UCOMISS without `signaling`: a's and b's low singles
    /// compared, and a's low dword = ZF, PF and CF as the instruction sets
    /// them in EFLAGS, the other bits clear (`scalar` is true).
    Compare { signaling: bool },
}

/// What `Uop::VToT` takes from a host register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VExtract {
    /// The low dword.
    Low,
    /// The sign bits of the four singles (MOVMSKPS).
    Movmskps,
    /// The top bits of the low quadword's bytes (PMOVMSKB).
    Pmovmskb,
    /// Word n (0 to 3), zero-extended (PEXTRW).
    Word(u8),
}

/// What `Uop::FFromT` makes a double of, and `Uop::FToT` of a double.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FKind {
    /// A single's bits.
    Single,
    /// A signed dword.
    Int,
}

/// The instruction of a `Uop::FTrig`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FTrigOp {
    Sin,
    Cos,
    Tan,
    SinCos,
}

impl FTrigOp {
    /// Whether it pushes a register where ST(0) is in range: FPTAN's 1.0,
    /// FSINCOS's cosine.
    pub fn pushes(self) -> bool {
        matches!(self, FTrigOp::Tan | FTrigOp::SinCos)
    }

    /// Its code for `helpers::jit_fpu_reg_op` (`desc >> 13`), which picks
    /// the handler by these numbers.
    pub fn reg_op(self) -> u32 {
        match self {
            FTrigOp::Sin => 8,
            FTrigOp::Cos => 9,
            FTrigOp::Tan => 10,
            FTrigOp::SinCos => 11,
        }
    }
}

/// The code of `Uop::FYl2x` for `helpers::jit_fpu_reg_op` (`desc >> 13`).
pub const FYL2X_REG_OP: u32 = 12;

/// The constant of a `Uop::FLoadConst`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FConst {
    Pi,
    L2e,
    L2t,
    Lg2,
    Ln2,
}

impl FConst {
    /// Its code for `helpers::jit_fpu_reg_op` (`desc >> 13`), which picks
    /// the handler by these numbers.
    pub fn reg_op(self) -> u32 {
        match self {
            FConst::Pi => 13,
            FConst::L2e => 14,
            FConst::L2t => 15,
            FConst::Lg2 => 16,
            FConst::Ln2 => 17,
        }
    }
}

/// The instruction of a `Uop::FHandler`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FHandlerOp {
    F2xm1,
    Fscale,
    Fpatan,
}

impl FHandlerOp {
    /// Whether it pops: FPATAN, whose result goes to ST(1).
    pub fn pops(self) -> bool {
        self == FHandlerOp::Fpatan
    }

    /// Its code for `helpers::jit_fpu_reg_op` (`desc >> 13`), which picks
    /// the handler by these numbers.
    pub fn reg_op(self) -> u32 {
        match self {
            FHandlerOp::F2xm1 => 18,
            FHandlerOp::Fscale => 19,
            FHandlerOp::Fpatan => 20,
        }
    }
}

pub const ECX: u8 = 1;
pub const ESP: u8 = 4;

/// The flags POPF and POPFD load at CPL 0 (`Uop::LoadFlags`): CF, PF, AF,
/// ZF, SF, TF, IF, DF, OF, IOPL and NT, as `Cpu::load_flags_pm` has them.
pub const POPF_RING0: u32 = 0x7FD5;
/// The flags they load at a CPL above 0 that allows I/O (CPL <= IOPL):
/// those of ring 0 but IOPL.
pub const POPF_IOPL: u32 = 0x4FD5;
/// The flags they load at a CPL above IOPL: those but IF as well.
pub const POPF_USER: u32 = 0x4DD5;
/// The flags a translated POPFD leaves as they were: AC and ID.
pub const POPF_KEPT: u32 = 0x24_0000;

/// A second operand: a register value or a constant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Src {
    T(T),
    Imm(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AluOp {
    Add,
    Or,
    Adc,
    Sbb,
    And,
    Sub,
    Xor,
    Cmp,
    Test,
}

impl AluOp {
    /// CMP and TEST only set the flags.
    pub fn writes(self) -> bool {
        !matches!(self, AluOp::Cmp | AluOp::Test)
    }
}

/// What BT, BTS, BTR and BTC do with the bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BitKind {
    Test,
    Set,
    Reset,
    Complement,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnOp {
    Inc,
    Dec,
    Neg,
    Not,
}

/// When a conditional exit is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cond {
    /// A condition code on the flags.
    Flags(ConditionCode),
    /// The register is 0 (JCXZ), not 0 (LOOP), or not 0 with ZF set
    /// (LOOPE) or clear (LOOPNE).
    Zero(T),
    NonZero(T),
    NonZeroZf(T, bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Uop {
    /// t = the register, zero-extended.
    Get { t: T, r: Gpr },
    /// The register = the low bytes of t (the rest of its slot stays).
    Set { r: Gpr, t: T },
    Const { t: T, v: u32 },
    /// t = the `size` bytes of RAM at physical address `phys`, zero- or
    /// sign-extended: an immediate read from the instruction's own bytes,
    /// which the program changes (see `translate::live_immediate`).
    LoadCode { t: T, phys: u32, size: u8, signed: bool },
    Copy { dst: T, src: T },
    /// t += v, wrapped to `size` bytes (2 or 4), without flags. With a
    /// `size` of 8, t is a handle, which goes on to the bytes `v` (under
    /// 4096) further in its page and keeps its `DEV_BIT`.
    AddConst { t: T, v: u32, size: u8 },
    /// t >>= count, arithmetically, without flags.
    SarConst { t: T, count: u8 },
    /// t += `step`, or -= where DF is set, wrapped to `size` bytes (2 or
    /// 4), without flags: a string instruction's index moved past its
    /// element in the direction DF says.
    AddDir { t: T, step: u8, size: u8 },
    /// t += src << `shift` (0 to 3), wrapped to `size` bytes (2 or 4),
    /// without flags: an offset moved by a number of words or dwords.
    AddShifted {
        t: T,
        src: T,
        shift: u8,
        size: u8,
    },
    /// Zero- or sign-extend t's low `from` bytes to 32 bits.
    Extend { t: T, from: u8, signed: bool },
    /// t = the offset of a memory operand: disp + base + index * scale,
    /// wrapped to 16 bits unless `a32`.
    Ea { t: T, base: Option<Gpr>, index: Option<Gpr>, scale: u8, disp: u32, a32: bool },
    /// Check an access of `size` bytes at seg:t, as `Cpu::mem_ref` does
    /// (it may fault); t then stands for the operand in Load and Store.
    /// `slot` (0..4) tells operands of one instruction apart.
    MemRef { t: T, seg: Seg, size: u8, write: bool, slot: u8 },
    Load { dst: T, m: T, size: u8 },
    Store { m: T, src: T, size: u8 },
    /// a = a OP b, and the flags as the interpreter's ALU sets them.
    Alu { op: AluOp, size: u8, a: T, b: Src },
    Unary { op: UnOp, size: u8, t: T },
    /// Reverse the bytes of dword t, without flags (BSWAP).
    Bswap { t: T },
    /// Shift or rotate by a count of 1 to size * 8 - 1.
    Shift { op: ShiftOp, size: u8, t: T, count: u8 },
    /// SHLD (`left`) or SHRD of `dst` by a count of 1 to size * 8 - 1,
    /// filling in from `src`.
    DoubleShift { left: bool, size: u8, dst: T, src: T, count: u8 },
    /// Shift or rotate by `count` & 31: if that is 0, nothing changes and
    /// the instruction ends here, without the operations after this one.
    /// For bytes and words, a `Bail` has made it less than the width.
    ShiftVar { op: ShiftOp, size: u8, t: T, count: Count },
    /// SHLD or SHRD by `count` & 31, as `ShiftVar` and `DoubleShift`.
    DoubleShiftVar { left: bool, size: u8, dst: T, src: T, count: Count },
    /// If t & `mask` isn't 0, the instruction's handler runs it instead of
    /// the operations after this one (a case they don't cover). Nothing
    /// before it may change anything, or fault.
    Bail { t: T, mask: u32 },
    /// The instruction's handler runs it instead of the operations after
    /// this one unless handle t (a `MemRef`'s) is RAM's: an operand of
    /// plain RAM within a page. Nothing before it may change anything.
    BailUnlessRam { t: T },
    /// The instruction's handler runs it instead of the operations after
    /// this one unless handle t (a `MemRef`'s) is of an operand within a
    /// page, plain RAM or not (`DEV_BIT`): its bytes are then at the
    /// handles after t (`AddConst`), for stores of a dword at a time.
    /// Nothing before it may change anything.
    BailAcrossPages { t: T },
    /// a = a * b, signed, cut to `size` (2 or 4) bytes: the two- and
    /// three-operand IMUL. Only CF and OF change.
    Imul { size: u8, a: T, b: Src },
    /// MUL or IMUL (`signed`) of AL, AX or EAX by t, into AX, DX:AX or
    /// EDX:EAX. Only CF and OF change.
    MulWide { signed: bool, size: u8, t: T },
    /// DIV or IDIV (`signed`) of AX, DX:AX or EDX:EAX by t: the quotient
    /// into AL, AX or EAX and the remainder into AH, DX or EDX, or #DE
    /// before anything changes if t is 0 or the quotient doesn't fit. The
    /// flags stay, as the interpreter leaves them.
    DivWide { signed: bool, size: u8, t: T },
    /// Set (Some(true)), clear or complement (None) the flags in `mask`.
    Flag { mask: u32, set: Option<bool> },
    /// The arithmetic flags in `mask` = those bits of t, the others as
    /// they were (SAHF).
    FlagsFrom { t: T, mask: u32 },
    /// t = 1 if condition `cc` holds on the flags, else 0 (SETcc).
    SetCond { t: T, cc: ConditionCode },
    /// t = src if condition `cc` holds on the flags, else t stays
    /// (CMOVcc).
    CondMove {
        t: T,
        src: T,
        cc: ConditionCode,
    },
    /// BT, BTS, BTR or BTC of bit `bit` (modulo size * 8) of t, a `size`
    /// byte value: CF the bit and OF as `logic::bit_test` sets them (the
    /// others stay), and t the value with the bit set, cleared or
    /// complemented.
    BitOp { op: BitKind, size: u8, t: T, bit: Src },
    /// BSF (`forward`) or BSR of src, as `logic::bit_scan`: where src isn't
    /// 0, dst = the index of its lowest or highest set bit and ZF clear;
    /// where it is, ZF set and dst as it was. The other flags stay.
    BitScan {
        forward: bool,
        dst: T,
        src: T,
    },
    /// #GP(0) if the value is past the CS limit (a near jump's target).
    CheckLimit { src: Src },
    /// #GP(0) in protected mode if CPL is above IOPL (CLI).
    CheckIopl,
    /// #GP(0) in virtual-8086 mode if IOPL is below 3 (PUSHF, POPF).
    CheckV86Iopl,
    /// t = the flags as PUSHF pushes them: their low word (`size` 2), or
    /// all but VM and RF.
    GetFlags { t: T, size: u8 },
    /// t = the segment register's selector.
    GetSeg { t: T, seg: Seg },
    /// In real or virtual-8086 mode, before a far transfer: the
    /// instruction's handler runs it instead unless loading CS changes only
    /// its selector and base, as `Cpu::load_seg_real` does once CS is a
    /// plain data-like segment (that isn't flat, which a load could make
    /// it, changing the block's environment), and `Cpu::load_seg_v86` once
    /// it is a 64 KB level-3 one.
    CsReal,
    /// Load CS with the selector in t as `Cpu::load_seg_real` or
    /// `load_seg_v86` does, after `CsReal`, noting the block and the CS
    /// base it ran under for the engine (`JitCtx::far_block`).
    LoadCsReal { t: T },
    /// RETF in protected mode to CS:EIP `sel:off`, read from the stack
    /// (their accesses checked), through `helpers::jit_far_ret`, which
    /// loads CS and EIP; the handler's after all where that can't (the
    /// block stops after it). The stack pointer is the code's to set, then
    /// `FarExit` leaves the block.
    FarRetPm { sel: T, off: T },
    /// A far CALL in protected mode to `sel:off`: its checks before the
    /// pushes (`helpers::jit_far_call`), the handler's after all where it
    /// isn't a direct call (the block stops after it); then CS and EIP
    /// loaded after the pushes.
    FarCallCheck { sel: T, off: T },
    /// `next`: the return address, for the profiler's note of a thunk.
    FarCallLoad { next: u32 },
    /// Leave the block after `FarRetPm` or `FarCallLoad`: through the links a return takes,
    /// or back to the execution loop where `jit_far_ret` said so.
    FarExit,
    /// Keep t in the context's `slot` (0 or 1), and get it back: a value
    /// an instruction needs past operations that use all temporaries.
    Spill { t: T, slot: u8 },
    Unspill { t: T, slot: u8 },
    /// Leave the block with EIP = the value.
    Exit { eip: Src },
    /// Load segment register `seg` (not CS) with the selector in t, as
    /// `Cpu::load_segment` does (it may fault). In real and virtual-8086
    /// mode the code changes the selector and base itself where the
    /// register holds the segment such a load keeps (see `CsReal`), and
    /// sets the interrupt shadow a load of SS leaves.
    LoadSeg { seg: Seg, t: T },
    /// The end of a MOV or POP into SS (whose `LoadSeg` left the interrupt
    /// shadow): the block stops after the instruction where the stack's
    /// width is no longer `stack32`, which it was translated for; else the
    /// shadow ends in the block, at the next instruction.
    SsLoaded { stack32: bool },
    /// LAR of the selector in `sel` (`helpers::jit_lar`, which may fault):
    /// `val`, holding the destination's value, gets the access rights for
    /// a 32-bit destination (`wide`) or a 16-bit one, or stays as it is
    /// where the selector isn't valid; `zf` gets ZF in its place.
    Lar { sel: T, val: T, zf: T, wide: bool },
    /// The time stamp counter into `lo` and `hi`, with the instruction
    /// count up to date (`helpers::jit_tsc`). The handler runs the
    /// instruction where CR4.TSD keeps it to level 0.
    Tsc { lo: T, hi: T },
    /// IN of `size` bytes from the port into t, or OUT of t, with the
    /// instruction count up to date: the I/O permission may fault, and the
    /// block stops after the instruction where the port access changed what
    /// the execution loop checks (see `helpers::jit_port`).
    In { size: u8, port: Src, t: T },
    Out { size: u8, port: Src, t: T },
    /// POPF or POPFD's flags from t, a `size` byte value, as
    /// `Cpu::load_flags_pm` loads them: the arithmetic flags, TF, DF and
    /// NT, IF where CPL <= IOPL, and IOPL at CPL 0 (`POPF_RING0`,
    /// `POPF_IOPL`, `POPF_USER`). Virtual-8086 mode runs at CPL 3, so the
    /// same rule holds there. The instruction's handler runs it instead of
    /// the operations after this one where a POPFD would change AC or ID
    /// (as CPUID's detection does). Nothing before it may change anything.
    LoadFlags { t: T, size: u8 },
    /// After `LoadFlags` and the stack pointer: the block stops after the
    /// instruction where TF is set (its trap comes from the execution loop)
    /// or IF is set with an interrupt waiting, as `jit_fallback` stops it.
    FlagsLoaded,
    /// STI after its `CheckIopl`: IF set, the interrupt shadow where it was
    /// clear, and the block stopped after it where an interrupt waits.
    Sti,
    /// Leave the block at `taken` if the condition holds (#GP(0) if that
    /// is past the CS limit), else at `next`; either way first set `commit`
    /// (LOOP's counter).
    ExitIf { cond: Cond, taken: u32, next: u32, commit: Option<(Gpr, T)> },
    /// The start of a REP MOVS, STOS, CMPS or SCAS: t = the `count`
    /// register. Where TF is set (a trap after each iteration) or the count
    /// is above `max`, the instruction's handler runs it instead, all at
    /// once; with a count of 0 the instruction ends here. The operations up
    /// to `RepEnd` are an iteration, which leaves the count left in t. An
    /// iteration that sets flags has them in the code generator's flags
    /// register from the instruction's start, so that a fault, or a count
    /// of 0, finds those the iterations before left.
    RepStart { t: T, count: Gpr, max: u32 },
    /// Back to the iteration after `RepStart` while t isn't 0 and, with
    /// `zf`, ZF is `zf` (REPE's true, REPNE's false).
    RepEnd { t: T, zf: Option<bool> },
    /// The start of an FPU instruction: its handler runs it instead of the
    /// operations after this one where CR0's EM or TS is set (#NM), or one
    /// of the registers ST(i) with bit i set in `valid` is empty (it then
    /// reads as the real indefinite). The operations below read and write
    /// the registers as doubles (`f80::FpuRegs`), as the handlers do.
    FpuGuard { valid: u8 },
    /// The handler runs the instruction instead of the operations after
    /// this one where one of the registers ST(i) with bit i set in `regs`
    /// holds more than its double (`FpuRegs::beyond_double`), which the
    /// handler then rounds from the 80 bits, and `when` says that rounding
    /// the double instead could come out different. Nothing before it may
    /// change anything. The block stops after it, as after an `FpuGuard`'s.
    FBailPrecise { regs: u8, when: Precise },
    /// x = ST(i).
    FGet { x: X, i: u8 },
    /// ST(i) = x, the result of an `FMul` or `FAdd`. It needs no
    /// `f80::canon_f64`: a NaN the host's arithmetic gives is quiet,
    /// whatever its operands were.
    FSet { i: u8, x: X },
    /// Push x; with `canon`, x may be a signalling NaN (`f80::canon_f64`
    /// makes it what a register holds).
    FPush { x: X, canon: bool },
    /// Pop `n` (1 or 2) registers.
    FPop { n: u8 },
    /// ST(dst) = ST(src), or with no `dst` push ST(src): all a register
    /// holds.
    FCopy { dst: Option<u8>, src: u8 },
    /// Exchange ST(0) and ST(i), and clear C1; with `fast`, only their
    /// doubles, which leaves both stale (fast mode's FXCH).
    FXch { i: u8, fast: bool },
    /// x = the single or the signed dword in t.
    FFromT { x: X, t: T, kind: FKind },
    /// x = the double at handle m, which is RAM's (`BailUnlessRam`); with
    /// `canon` a NaN made quiet (the handlers' `canon_f64` of an operand).
    FLoad64 { x: X, m: T, canon: bool },
    /// Push the signed qword at handle m, which is RAM's (`BailUnlessRam`),
    /// as FILD's handler does: its exact 80 bits, which every qword has,
    /// and the double they round to.
    FPushInt64 { m: T },
    /// t = the low dword of x's bits, or the high one with `high`.
    FToHalf { t: T, x: X, high: bool },
    /// t = the single FST stores of ST(0), whose double x holds
    /// (`data::st0_single_bits`): x rounded as the control word says
    /// (`data::double_to_single_bits`), or where ST(0)'s 80 bits hold
    /// more than x and rounding x could come out different (the control
    /// word rounds other than to nearest, or x has 25 significant bits or
    /// fewer), the 80 bits rounded through the handlers' code. The block
    /// goes on after it either way.
    FToSingle { t: T, x: X },
    /// t = dword `part` (0 or 1) of ST(0)'s 80 bits, or (2) its sign and
    /// exponent, as `FpuRegs::get` makes them.
    FToX80 { t: T, part: u8 },
    /// t = the word or dword (`size` 2 or 4) FIST stores of ST(0), whose
    /// double x holds (`data::st0_int_bits`): x converted where the
    /// control word rounds to nearest or chops and the value fits, else
    /// through the handlers' code.
    FToInt { t: T, x: X, size: u8 },
    /// lo and hi = the low and high dwords of the qword FISTP stores of
    /// ST(0), whose double x holds (`data::st0_int_bits`): x converted
    /// where the register holds no more than it, the control word rounds
    /// to nearest or chops and the value fits; the integer the 80 bits
    /// hold where it is from 2^53 to 2^63; x converted, under the same
    /// roundings, where the 80 bits hold more but x is under 2^52 and
    /// neither an integer nor halfway between two (`Precise::Int`), as
    /// the 80 bits then round to the same integer; else through the
    /// handlers' code, which sets IE for the integer indefinite. The block
    /// goes on after it either way.
    FToInt64 { lo: T, hi: T, x: X },
    /// a *= b.
    FMul { a: X, b: X },
    /// a += b, or -= with `sub` (fast mode's `arithmetic::sum`).
    FAdd { a: X, b: X, sub: bool },
    /// ST(i) = num / den, a divisor of 0 then finished by
    /// `fpu::arithmetic::divided_by_zero`.
    FDiv { i: u8, num: X, den: X },
    /// ST(dst) = ST(a) + ST(b), or - with `sub`, as their 80 bits add
    /// (`fpu::arithmetic::addsub_st`).
    FAddSt { dst: u8, a: u8, b: u8, sub: bool },
    /// ST(0) and x: `fpu::arithmetic::addsub_value` of `kind`.
    FAddValue { kind: u32, x: X },
    /// FCHS: `fpu::arithmetic::fchs`.
    FChs,
    /// FSQRT: `fpu::arithmetic::fsqrt`, which takes the root of ST(0)'s
    /// double.
    FSqrt,
    /// FRNDINT: `fpu::arithmetic::frndint`, which rounds ST(0) by the
    /// control word's rounding mode. (The x86-64 code rounds to nearest a
    /// double below 2^52 itself.)
    FRndint,
    /// FABS: `fpu::arithmetic::fabs`.
    FAbs,
    /// FSIN, FCOS, FPTAN or FSINCOS: the handler in
    /// `fpu::transcendental`. Out of range, it sets C2 and changes nothing
    /// else; in range, FPTAN and FSINCOS push a register.
    FTrig { op: FTrigOp },
    /// FYL2X: `fpu::arithmetic::fyl2x`, which sets ST(1) to its product
    /// with the base-2 logarithm of ST(0), and pops.
    FYl2x,
    /// F2XM1, FSCALE or FPATAN: its handler in `fpu::arithmetic` or
    /// `fpu::transcendental`. F2XM1 and FSCALE change ST(0); FPATAN sets
    /// ST(1) and pops.
    FHandler { op: FHandlerOp },
    /// FLDPI, FLDL2E, FLDL2T, FLDLG2 or FLDLN2: the handler in `fpu::data`,
    /// which pushes the constant's 80 bits.
    FLoadConst { c: FConst },
    /// Push the 80 bits at handle m, which is RAM's (`BailUnlessRam`), as
    /// FLD's handler does.
    FLoad80 { m: T },
    /// Compare a with b, the doubles of the registers in `regs` (bit i for
    /// ST(i)) and of a memory operand, into C0, C2 and C3, and clear C1.
    /// The handler runs the instruction instead where the doubles don't
    /// say: where they are unordered (a NaN, which sets IE or not as its
    /// kind and the instruction say), where they are equal and a register
    /// in `regs` holds more than its double, and, whatever the doubles,
    /// where one holds a format the FPU doesn't take
    /// (`F80::is_unsupported`, IE), whose double is a number. Nothing
    /// before it may change anything, as for `FBailPrecise`.
    FCom { a: X, b: X, regs: u8 },
    /// t = the status word.
    FStatus { t: T },
    /// t = the control word, and the control word = t's low word.
    FGetControl { t: T },
    FSetControl { t: T },
    /// The start of an MMX or SSE instruction: its handler runs it instead
    /// of the operations after this one where CR0's EM or TS is set, or
    /// with `xmm` CR4's OSFXSR is clear, or one of MMn with bit n set in
    /// `mm` is stale (`f80::FpuRegs`: its 80 bits are made from its double,
    /// which the handler does). The block stops after it, as after an
    /// `FpuGuard`'s.
    SimdGuard { xmm: bool, mm: u8 },
    /// Before the `MemRef` of a 16-byte operand that must be aligned: the
    /// handler runs the instruction instead where segment `seg`'s base plus
    /// offset t isn't a multiple of 16 (#GP(0)). Nothing before it may
    /// change anything.
    BailMisaligned { t: T, seg: Seg },
    /// The handler runs the instruction instead unless handle t is one
    /// `VStore` takes: RAM of a block without code (not one in
    /// `Bus::code_blocks`), or an operand within one page that isn't
    /// plain RAM (`DEV_BIT`), such as the linear frame buffer. Nothing
    /// before it may change anything.
    BailUnlessStorable { t: T },
    /// x = the source, zero-extended to 128 bits.
    VLoad { x: X, src: VSrc },
    /// a = a OP b.
    VOp { op: VOp, a: X, b: X },
    /// a = a OP b, on all four singles or the low one (`scalar`), rounded
    /// and flushed as MXCSR says, with the exceptions raised added to its
    /// flags. Where one of them isn't masked, the handler runs the
    /// instruction instead of the operations after this one (it raises
    /// #XM), as `Bail`: nothing before it may change anything. So does
    /// ADD, SUB, MUL or DIV with underflow unmasked.
    VFloat { op: VFloatOp, scalar: bool, a: X, b: X },
    /// t = what `op` takes from x.
    VToT { t: T, x: X, op: VExtract },
    /// The register = x: all of it for XMMn; for MMn, the low quadword, as
    /// `mmx::set_mm` sets it.
    VSet { dst: Vr, x: X },
    /// Store x's low `size` bytes (8 or 16) at handle m, which
    /// `BailUnlessStorable` let through: into RAM as they are, or with
    /// `DEV_BIT` a dword at a time from the lowest, as the handlers write
    /// them (`Cpu::mem_write` or `Cpu::lin_write_32` each), through
    /// `jit_dev_write`. Where they all go into the VESA linear frame
    /// buffer or a 3dfx card's memory, they go in one call that writes what
    /// those dwords would (`jit_dev_write_run`).
    VStore { m: T, x: X, size: u8 },
    /// What every MMX instruction but EMMS does to the FPU: the stack top
    /// 0, all registers valid (`mmx::enter_mmx`).
    EnterMmx,
    /// EMMS: all FPU registers empty.
    Emms,
}
