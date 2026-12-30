//! What a TrueType font asks of the rasterizer for strokes thinner than a
//! pixel (`scan`): the values its programs give to SCANCTRL and SCANTYPE.
//!
//! The hinting (skrifa) runs those programs too, but doesn't tell what
//! they set. So the font program, `prep` and a glyph's own instructions run
//! here once more, as far as these two instructions depend on them: the
//! stack, storage, control values, functions, conditions and arithmetic.
//! Instructions that move or measure points take their operands off the
//! stack, and a measure gives 0.
//!
//! What Windows 98 makes of the values is in
//! fixtures/probe-truetype-dropout: a font that never uses SCANCTRL has no
//! dropout control, SCANTYPE 0 is what a font gets that doesn't use it, 0,
//! 1, 4 and 5 are the kinds there are, and any other turns it off.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// Whether a stroke that passes between pixel centers lights a pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropout {
    Off,
    /// The pixel left of or below the stroke, or with `smart` the one the
    /// stroke's middle is in; also where the stroke ends with `stubs`.
    On {
        smart: bool,
        stubs: bool,
    },
}

/// The scan converter's part of the graphics state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    on: bool,
    kind: i32,
}

impl State {
    fn dropout(self) -> Dropout {
        match (self.on, self.kind) {
            (true, 0) => Dropout::On {
                smart: false,
                stubs: true,
            },
            (true, 1) => Dropout::On {
                smart: false,
                stubs: false,
            },
            (true, 4) => Dropout::On {
                smart: true,
                stubs: true,
            },
            (true, 5) => Dropout::On {
                smart: true,
                stubs: false,
            },
            _ => Dropout::Off,
        }
    }
}

/// The most instructions one program runs, against one that never ends.
/// Those it passes over, in a condition that isn't met or a function's
/// definition, count too: a loop around many of them would take as long.
const MOST_STEPS: usize = 200_000;
/// The most values on the stack, and the deepest calls.
const MOST_VALUES: usize = 1 << 14;
const MOST_CALLS: usize = 32;

/// What GETINFO gives as the rasterizer's version on Windows 98.
const VERSION: i32 = 35;

/// A program that has no more values, instructions or steps than it uses.
struct Stop;

/// The font's programs. Some instructions work only in one or two of them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Program {
    Font,
    Prep,
    Glyph,
}

/// A font at a size, after its font program and `prep` ran.
pub struct ScanControl {
    x_ppem: i32,
    y_ppem: i32,
    state: State,
    /// INSTCTRL turned the glyphs' instructions off.
    glyphs_off: bool,
    functions: HashMap<i32, (Rc<[u8]>, Range<usize>)>,
    storage: HashMap<i32, i32>,
    /// The control values in 64ths of a pixel.
    values: Vec<i32>,
    /// The projection vector is on x.
    x_axis: bool,
    steps: usize,
    running: Program,
}

impl ScanControl {
    /// The font with the tables `fpgm`, `prep` and `cvt`, an em of
    /// `units_per_em` units, at `x_ppem` pixels to the em across and
    /// `y_ppem` upward.
    pub fn new(
        fpgm: &[u8],
        prep: &[u8],
        cvt: &[u8],
        units_per_em: i32,
        (x_ppem, y_ppem): (i32, i32),
    ) -> ScanControl {
        let scale = |v: &[u8]| {
            let v = i16::from_be_bytes([v[0], v[1]]) as i64;
            let em = units_per_em.max(1) as i64;
            ((v * 64 * y_ppem as i64 * 2 + em).div_euclid(2 * em)) as i32
        };
        let mut font = ScanControl {
            x_ppem,
            y_ppem,
            state: State { on: false, kind: 0 },
            glyphs_off: false,
            functions: HashMap::new(),
            storage: HashMap::new(),
            values: cvt.chunks_exact(2).map(scale).collect(),
            x_axis: true,
            steps: MOST_STEPS,
            running: Program::Font,
        };
        // A program that fails leaves what it set up to there.
        let _ = font.start(Program::Font, fpgm);
        font.steps = MOST_STEPS;
        let _ = font.start(Program::Prep, prep);
        font
    }

    /// Whether `prep` turned the glyphs' own instructions off.
    pub fn glyphs_off(&self) -> bool {
        self.glyphs_off
    }

    /// Whether the glyph with the instructions `programs` gets dropout
    /// control: what `prep` set, unless the glyph sets its own. A composite
    /// glyph's parts have a program each, which run before its own.
    pub fn of_glyph(&mut self, programs: &[&[u8]]) -> Dropout {
        const SCANCTRL: u8 = 0x85;
        const SCANTYPE: u8 = 0x8D;
        const CALL: u8 = 0x2B;
        const LOOPCALL: u8 = 0x2A;
        let sets = |b: &u8| matches!(*b, SCANCTRL | SCANTYPE | CALL | LOOPCALL);
        if self.glyphs_off || !programs.iter().any(|p| p.iter().any(sets)) {
            return self.state.dropout();
        }
        let before = self.state;
        let storage = self.storage.clone();
        let values = self.values.clone();
        // One count for all of them: a font can have thousands of parts.
        self.steps = MOST_STEPS;
        for program in programs {
            let _ = self.start(Program::Glyph, program);
        }
        self.storage = storage;
        self.values = values;
        std::mem::replace(&mut self.state, before).dropout()
    }

    fn start(&mut self, which: Program, program: &[u8]) -> Result<(), Stop> {
        self.running = which;
        self.x_axis = true;
        let code: Rc<[u8]> = program.into();
        self.run(&code, 0..code.len(), &mut Vec::new(), 0)
    }

    /// Count an instruction, a call or one passed over.
    fn step(&mut self) -> Result<(), Stop> {
        self.steps = self.steps.checked_sub(1).ok_or(Stop)?;
        Ok(())
    }

    /// Past the instructions from `at` that a condition leaves out: up to
    /// its EIF, or with `to_else` to its ELSE if it has one.
    fn skip(
        &mut self,
        code: &[u8],
        mut at: usize,
        end: usize,
        to_else: bool,
    ) -> Result<usize, Stop> {
        let mut inside = 0;
        while at < end {
            self.step()?;
            let op = code[at];
            at = after(code, at).ok_or(Stop)?;
            match op {
                0x58 => inside += 1,
                0x59 if inside == 0 => return Ok(at),
                0x59 => inside -= 1,
                0x1B if inside == 0 && to_else => return Ok(at),
                _ => {}
            }
        }
        Err(Stop)
    }

    /// SCANCTRL: always or never on, or up to a size upward, whichever
    /// way the projection vector is, or for a stretched glyph. Each
    /// SCANCTRL decides anew, and the conditions that a font can turn it
    /// off by, 0800h, 1000h and 2000h, have no effect of their own.
    fn control(&mut self, n: i32) {
        let stretched = self.x_ppem != self.y_ppem;
        let has = |bit: i32| n & bit != 0;
        self.state.on = match n & 0xFF {
            0xFF => true,
            0 => false,
            most => has(0x100) && self.y_ppem <= most || has(0x400) && stretched,
        };
    }

    fn ppem(&self) -> i32 {
        if self.x_axis {
            self.x_ppem
        } else {
            self.y_ppem
        }
    }

    fn run(
        &mut self,
        code: &Rc<[u8]>,
        part: Range<usize>,
        stack: &mut Vec<i32>,
        depth: usize,
    ) -> Result<(), Stop> {
        if depth > MOST_CALLS {
            return Err(Stop);
        }
        let end = part.end;
        let mut at = part.start;
        // How many points the next instruction that repeats takes.
        let mut repeat = 1usize;
        while at < end {
            self.step()?;
            if stack.len() > MOST_VALUES {
                return Err(Stop);
            }
            let start = at;
            let op = code[at];
            let next = after(code, at).filter(|&n| n <= end).ok_or(Stop)?;
            at = next;
            let mut pop = || stack.pop().ok_or(Stop);
            match op {
                0x00 | 0x02 => self.x_axis = false,
                0x01 | 0x03 => self.x_axis = true,
                0x0C | 0x0D => stack.extend([0x4000, 0]),
                0x17 => repeat = pop()?.clamp(0, MOST_VALUES as i32) as usize,
                // ELSE, met at the end of the part before it.
                0x1B => at = self.skip(code, at, end, false)?,
                0x1C => at = jump(start, pop()?, end)?,
                0x20 => {
                    let v = pop()?;
                    stack.extend([v, v]);
                }
                0x21 => {
                    pop()?;
                }
                0x22 => stack.clear(),
                0x23 => {
                    let (b, a) = (pop()?, pop()?);
                    stack.extend([b, a]);
                }
                0x24 => stack.push(stack.len() as i32),
                0x25 | 0x26 => {
                    let k = pop()?;
                    let i = usize::try_from(k)
                        .ok()
                        .filter(|&k| k > 0)
                        .and_then(|k| stack.len().checked_sub(k))
                        .ok_or(Stop)?;
                    let v = if op == 0x25 {
                        stack[i]
                    } else {
                        stack.remove(i)
                    };
                    stack.push(v);
                }
                0x2A | 0x2B => {
                    let f = pop()?;
                    let times = if op == 0x2A { pop()? } else { 1 };
                    let (code, part) = self.functions.get(&f).cloned().ok_or(Stop)?;
                    for _ in 0..times {
                        self.step()?;
                        self.run(&code, part.clone(), stack, depth + 1)?;
                    }
                }
                // A glyph can't define a function, which the next ones
                // would call too.
                0x2C | 0x89 if self.running == Program::Glyph => return Err(Stop),
                0x2C | 0x89 => {
                    let f = pop()?;
                    let body = at;
                    while code.get(at).is_some_and(|&op| op != 0x2D) {
                        self.step()?;
                        at = after(code, at).ok_or(Stop)?;
                    }
                    if at >= end {
                        return Err(Stop);
                    }
                    if op == 0x2C {
                        self.functions.insert(f, (code.clone(), body..at));
                    }
                    at += 1;
                }
                0x2D => return Ok(()),
                0x32 | 0x33 | 0x39 | 0x3C | 0x80 => {
                    for _ in 0..std::mem::replace(&mut repeat, 1) {
                        pop()?;
                    }
                }
                0x38 => {
                    for _ in 0..=std::mem::replace(&mut repeat, 1) {
                        pop()?;
                    }
                }
                0x40 | 0x41 | 0xB0..=0xBF => {
                    let (first, words) = match op {
                        0x40 | 0x41 => (start + 2, op == 0x41),
                        _ => (start + 1, op >= 0xB8),
                    };
                    let values = &code[first..next];
                    if words {
                        let word = |w: &[u8]| i16::from_be_bytes([w[0], w[1]]) as i32;
                        stack.extend(values.chunks_exact(2).map(word));
                    } else {
                        stack.extend(values.iter().map(|&b| b as i32));
                    }
                }
                0x42 => {
                    let (v, i) = (pop()?, pop()?);
                    self.storage.insert(i, v);
                }
                0x43 => {
                    let i = pop()?;
                    stack.push(self.storage.get(&i).copied().unwrap_or(0));
                }
                0x44 | 0x70 => {
                    let (v, i) = (pop()?, pop()?);
                    if let Some(value) =
                        usize::try_from(i).ok().and_then(|i| self.values.get_mut(i))
                    {
                        *value = v;
                    }
                }
                0x45 => {
                    let i = usize::try_from(pop()?).ok();
                    let value = i.and_then(|i| self.values.get(i));
                    stack.push(value.copied().unwrap_or(0));
                }
                // GC, and MD, measure.
                0x46 | 0x47 => {
                    pop()?;
                    stack.push(0);
                }
                0x49 | 0x4A => {
                    pop()?;
                    pop()?;
                    stack.push(0);
                }
                0x4B => stack.push(self.ppem()),
                0x4C => stack.push(self.ppem() * 64),
                0x50..=0x55 | 0x5A | 0x5B | 0x60..=0x63 | 0x8B | 0x8C => {
                    let (b, a) = (pop()?, pop()?);
                    let wide = (a as i64, b as i64);
                    stack.push(match op {
                        0x50 => (a < b) as i32,
                        0x51 => (a <= b) as i32,
                        0x52 => (a > b) as i32,
                        0x53 => (a >= b) as i32,
                        0x54 => (a == b) as i32,
                        0x55 => (a != b) as i32,
                        0x5A => (a != 0 && b != 0) as i32,
                        0x5B => (a != 0 || b != 0) as i32,
                        0x60 => a.wrapping_add(b),
                        0x61 => a.wrapping_sub(b),
                        0x62 if b == 0 => return Err(Stop),
                        0x62 => (wide.0 * 64 / wide.1) as i32,
                        0x63 => ((wide.0 * wide.1 + 32) >> 6) as i32,
                        0x8B => a.max(b),
                        _ => a.min(b),
                    });
                }
                0x56 | 0x57 | 0x5C | 0x64..=0x6F => {
                    let v = pop()?;
                    let odd = v.wrapping_add(32) >> 6 & 1;
                    stack.push(match op {
                        0x56 => odd,
                        0x57 => 1 - odd,
                        0x5C => (v == 0) as i32,
                        0x64 => v.wrapping_abs(),
                        0x65 => v.wrapping_neg(),
                        0x66 => v & !63,
                        0x67 => v.wrapping_add(63) & !63,
                        0x68..=0x6B => v.wrapping_add(32) & !63,
                        _ => v,
                    });
                }
                0x58 => {
                    if pop()? == 0 {
                        at = self.skip(code, at, end, true)?;
                    }
                }
                0x5D | 0x71..=0x75 => {
                    for _ in 0..pop()?.max(0) {
                        pop()?;
                        pop()?;
                    }
                }
                0x78 | 0x79 => {
                    let (test, by) = (pop()?, pop()?);
                    if (test != 0) == (op == 0x78) {
                        at = jump(start, by, end)?;
                    }
                }
                0x85 => {
                    let n = pop()?;
                    self.control(n);
                }
                0x88 => {
                    let asked = pop()?;
                    let stretched = asked & 4 != 0 && self.x_ppem != self.y_ppem;
                    let version = if asked & 1 != 0 { VERSION } else { 0 };
                    stack.push(version | (stretched as i32) << 9);
                }
                0x8A => {
                    let (c, b, a) = (pop()?, pop()?, pop()?);
                    stack.extend([b, c, a]);
                }
                0x8D => self.state.kind = pop()? & 0xFFFF,
                0x8E => {
                    let (selector, value) = (pop()?, pop()?);
                    if self.running == Program::Prep && selector == 1 {
                        self.glyphs_off = value != 0;
                    }
                }
                _ => {
                    for _ in 0..operands(op) {
                        pop()?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// How many values the instructions that only take some take: those that
/// set vectors, move points, or change how the ones that do work.
fn operands(op: u8) -> usize {
    match op {
        0x0F => 5,
        0x06..=0x0B | 0x27 | 0x3A | 0x3B | 0x3E | 0x3F | 0x48 | 0x81 | 0x82 | 0x86 | 0x87 => 2,
        0xE0..=0xFF => 2,
        0x10..=0x16 | 0x1A | 0x1D..=0x1F | 0x29 | 0x2E | 0x2F | 0x34..=0x37 => 1,
        0x4F | 0x5E | 0x5F | 0x76 | 0x77 | 0x7E | 0x7F | 0xC0..=0xDF => 1,
        _ => 0,
    }
}

/// Where the instruction after the one at `at` is, past the values that a
/// push has in the code.
fn after(code: &[u8], at: usize) -> Option<usize> {
    let count = |at: usize| code.get(at).map(|&n| n as usize);
    let next = at
        + match *code.get(at)? {
            0x40 => 2 + count(at + 1)?,
            0x41 => 2 + 2 * count(at + 1)?,
            op @ 0xB0..=0xB7 => 2 + (op - 0xB0) as usize,
            op @ 0xB8..=0xBF => 3 + 2 * (op - 0xB8) as usize,
            _ => 1,
        };
    (next <= code.len()).then_some(next)
}

/// Where a jump by `by` from the instruction at `from` goes.
fn jump(from: usize, by: i32, end: usize) -> Result<usize, Stop> {
    let to = from as i64 + by as i64;
    usize::try_from(to)
        .ok()
        .filter(|&to| by != 0 && to <= end)
        .ok_or(Stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a font with the font program and `prep` gets at a size.
    fn at(fpgm: &[u8], prep: &[u8], sizes: (i32, i32)) -> ScanControl {
        ScanControl::new(fpgm, prep, &[], 1000, sizes)
    }

    fn kind(prep: &[u8], sizes: (i32, i32)) -> Dropout {
        at(&[], prep, sizes).of_glyph(&[])
    }

    const SIMPLE: Dropout = Dropout::On {
        smart: false,
        stubs: true,
    };
    const SMART: Dropout = Dropout::On {
        smart: true,
        stubs: false,
    };

    /// PUSHW a, SCANCTRL; PUSHB b, SCANTYPE.
    fn prep(control: u16, types: &[u8]) -> Vec<u8> {
        let [high, low] = control.to_be_bytes();
        let mut p = vec![0xB8, high, low, 0x85];
        for t in types {
            p.extend([0xB0, *t, 0x8D]);
        }
        p
    }

    #[test]
    fn a_font_that_doesnt_ask_gets_no_dropout_control() {
        assert_eq!(kind(&[], (13, 13)), Dropout::Off);
        assert_eq!(kind(&[0xB0, 5, 0x8D], (13, 13)), Dropout::Off);
        assert_eq!(kind(&prep(0, &[5]), (13, 13)), Dropout::Off);
    }

    #[test]
    fn scantype_picks_the_kind() {
        assert_eq!(kind(&prep(0x1FF, &[]), (13, 13)), SIMPLE);
        assert_eq!(kind(&prep(0x1FF, &[5]), (13, 13)), SMART);
        assert_eq!(kind(&prep(0x1FF, &[2]), (13, 13)), Dropout::Off);
        assert_eq!(kind(&prep(0x1FF, &[6]), (13, 13)), Dropout::Off);
    }

    /// The threshold is the size upward, and a stretched glyph can have it
    /// on by itself.
    #[test]
    fn scanctrl_goes_by_the_size() {
        let small = prep(0x110, &[]);
        assert_eq!(kind(&small, (30, 16)), SIMPLE);
        assert_eq!(kind(&small, (16, 17)), Dropout::Off);
        let stretched = prep(0x410, &[]);
        assert_eq!(kind(&stretched, (30, 40)), SIMPLE);
        assert_eq!(kind(&stretched, (40, 40)), Dropout::Off);
        // A condition for "off" is none for "on", and has no say over one.
        for off in [0x0801, 0x1001, 0x2001] {
            let twice = [prep(0x1FF, &[]), prep(off, &[])].concat();
            assert_eq!(kind(&twice, (16, 16)), Dropout::Off);
            assert_eq!(kind(&twice, (30, 16)), Dropout::Off);
        }
        assert_eq!(kind(&prep(0x2120, &[]), (16, 16)), SIMPLE);
    }

    /// `prep` can set it in a function of the font program, under a
    /// condition, and a glyph can set its own, for itself only.
    #[test]
    fn functions_conditions_and_glyphs_count() {
        // PUSHB 7, FDEF, PUSHW 0x1FF, SCANCTRL, ENDF.
        let fpgm = [0xB0, 7, 0x2C, 0xB8, 1, 0xFF, 0x85, 0x2D];
        // MPPEM, PUSHB 20, LT, IF, PUSHB 7, CALL, EIF.
        let prep_ = [0x4B, 0xB0, 20, 0x50, 0x58, 0xB0, 7, 0x2B, 0x59];
        assert_eq!(at(&fpgm, &prep_, (13, 13)).of_glyph(&[]), SIMPLE);
        assert_eq!(at(&fpgm, &prep_, (20, 20)).of_glyph(&[]), Dropout::Off);
        let mut font = at(&fpgm, &prep_, (13, 13));
        assert_eq!(font.of_glyph(&[&prep(0x1FF, &[5])]), SMART);
        assert_eq!(font.of_glyph(&[&prep(0, &[])]), Dropout::Off);
        assert_eq!(font.of_glyph(&[]), SIMPLE);
        // A composite glyph's part asks for the whole glyph.
        let mut font = at(&[], &prep(0, &[]), (13, 13));
        assert_eq!(font.of_glyph(&[&prep(0x1FF, &[]), &[]]), SIMPLE);
        assert_eq!(font.of_glyph(&[&[]]), Dropout::Off);
    }

    /// A glyph's program doesn't change a function that the next glyphs
    /// call.
    #[test]
    fn a_glyph_doesnt_define_functions() {
        // PUSHB 7, FDEF, PUSHW 0x1FF, SCANCTRL, ENDF.
        let fpgm = [0xB0, 7, 0x2C, 0xB8, 1, 0xFF, 0x85, 0x2D];
        let mut font = at(&fpgm, &[], (13, 13));
        // PUSHB 7, FDEF, ENDF, PUSHB 7, CALL.
        font.of_glyph(&[&[0xB0, 7, 0x2C, 0x2D, 0xB0, 7, 0x2B]]);
        assert_eq!(font.of_glyph(&[&[0xB0, 7, 0x2B]]), SIMPLE);
    }

    /// The instructions that a condition passes over count as run, so a
    /// loop around thousands of them ends after a few rounds.
    #[test]
    fn instructions_passed_over_count() {
        // PUSHB 0 0, RS, PUSHB 1, ADD, WS: count the round.
        let mut prep = vec![0xB1, 0, 0, 0x43, 0xB0, 1, 0x60, 0x42];
        // PUSHB 0, IF, many FLIPON, EIF.
        prep.extend([0xB0, 0, 0x58]);
        prep.extend([0x4D; 30_000]);
        prep.push(0x59);
        // PUSHW, JMPR: back to the start.
        let [high, low] = (-(prep.len() as i16 + 3)).to_be_bytes();
        prep.extend([0xB8, high, low, 0x1C]);
        let rounds = at(&[], &prep, (13, 13)).storage[&0];
        assert!((2..10).contains(&rounds), "{rounds}");
    }

    /// Programs that never end or take what isn't there stop.
    #[test]
    fn bad_programs_stop() {
        // PUSHW -3, JMPR: back to the push.
        assert_eq!(kind(&[0xB8, 0xFF, 0xFD, 0x1C], (13, 13)), Dropout::Off);
        assert_eq!(kind(&[0x85], (13, 13)), Dropout::Off);
        // A function that calls itself.
        let fpgm = [0xB0, 7, 0x2C, 0xB0, 7, 0x2B, 0x2D];
        let prep = [0xB0, 7, 0x2B];
        assert_eq!(at(&fpgm, &prep, (13, 13)).of_glyph(&[]), Dropout::Off);
    }
}
