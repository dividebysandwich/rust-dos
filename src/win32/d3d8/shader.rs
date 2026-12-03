//! Vertex shaders: declarations, which say where a vertex's registers
//! come from in the streams, and functions, vs.1.0 and 1.1 programs
//! (and Direct3D 9's up to vs_3_0), which run here on each vertex
//! (software vertex processing) in place of transform and lighting, as
//! the programs `program.rs` makes of them when the shader is made. A
//! shader without a function is drawn by the fixed-function pipeline,
//! its registers taken as the parts of an FVF vertex. Pixel shaders
//! there are none of: the caps say so, and CreatePixelShader fails.
//!
//! What a function writes goes to the HAL as the pipeline's vertices
//! do: oPos as clip coordinates, oD0 and oD1 as the colors, oT0 to oT7
//! as the texture coordinates and oFog as the vertex fog. oPts has no
//! effect, as the card draws points one pixel wide.

use std::sync::Arc;

use super::device::{self, Device, this_device};
use super::program::{Program, Version};
use super::{D3D_OK, D3DERR_INVALIDCALL};
use crate::cpu::Cpu;

/// A vertex shader: its declaration's tokens and its function's (none
/// for a fixed-function one), and the program made of the function,
/// which a state doesn't keep (`program`).
#[derive(Clone, Debug, Default)]
pub struct Shader {
    pub decl: Vec<u32>,
    pub function: Vec<u32>,
    pub program: Option<Arc<Program>>,
}

crate::state_fields!(Shader { decl, function } skip { program });

impl Shader {
    /// The program of its function, made again if a state left it out:
    /// None for a fixed-function shader.
    pub fn program(&mut self) -> Option<Arc<Program>> {
        if self.program.is_none() && !self.function.is_empty() {
            self.program = Program::compile(&self.function).map(Arc::new);
        }
        self.program.clone()
    }
}

/// The first handle of a shader's: handles below it are FVF codes.
const HANDLE_BASE: u32 = 0xF000_0000;

/// What a device of Direct3D 9's has for its vertex shader when it
/// draws with a vertex declaration that no FVF code says
/// (`d3d9::Nine::declaration`): neither an FVF code nor a handle.
pub const DECLARATION9: u32 = HANDLE_BASE;

/// Whether `h` is a vertex shader's handle (or an FVF code).
pub fn is_handle(h: u32) -> bool {
    h > HANDLE_BASE
}

/// The shader of the handle `h`.
pub fn get_shader(d: &Device, h: u32) -> Option<&Shader> {
    let i = h.checked_sub(HANDLE_BASE + 1)? as usize;
    d.shaders.get(i)?.as_ref()
}

/// The shader of the handle `h`, to change.
pub fn get_shader_mut(d: &mut Device, h: u32) -> Option<&mut Shader> {
    let i = h.checked_sub(HANDLE_BASE + 1)? as usize;
    d.shaders.get_mut(i)?.as_mut()
}

/// The pixel shader of the handle `h`: there are none.
pub fn get_pixel(_: &Device, _: u32) -> Option<()> {
    None
}

// Declarations.

/// The size in bytes of an input of a D3DVSDT_ type, or of one of the
/// D3DDECLTYPEs Direct3D 9 adds after them: UBYTE4N, SHORT2N, SHORT4N,
/// USHORT2N, USHORT4N, UDEC3, DEC3N, FLOAT16_2 and FLOAT16_4.
pub fn input_size(t: u32) -> Option<u32> {
    match t {
        8 | 9 | 11 | 13 | 14 | 15 => Some(4),
        10 | 12 | 16 => Some(8),
        _ => type_size(t),
    }
}

/// How many values an input of the type `t` loads (`input_size`): the
/// others of its register's four are 0, 0 and 1.
pub fn values(t: u32) -> usize {
    match t {
        0 => 1,
        1 | 6 | 9 | 11 | 15 => 2,
        2 | 13 | 14 => 3,
        _ => 4,
    }
}

/// D3DVSDT_ types: their sizes in bytes.
pub fn type_size(t: u32) -> Option<u32> {
    Some(match t {
        0 => 4,
        1 => 8,
        2 => 12,
        3 => 16,
        4 | 5 => 4,
        6 => 4,
        7 => 8,
        _ => return None,
    })
}

/// A register a declaration loads from a stream: the stream, the
/// offset in its vertices, the D3DVSDT_ type and the register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub stream: u32,
    pub offset: u32,
    pub kind: u32,
    pub reg: u32,
}

/// What a declaration says: the inputs, and the constants it loads.
#[derive(Clone, Debug, Default)]
pub struct Decl {
    pub inputs: Vec<Input>,
    pub constants: Vec<(u32, [u32; 4])>,
}

const DECL_END: u32 = 0xFFFF_FFFF;

/// The tokens of a declaration at `at`, up to and with its end: None
/// if it isn't one.
fn read_decl(cpu: &mut Cpu, at: u32) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    let mut p = at;
    loop {
        if out.len() > 0x1_0000 || !cpu.bus.guest_probe(p, 4, false) {
            return None;
        }
        let t = cpu.bus.guest_read_32(p);
        out.push(t);
        p = p.checked_add(4)?;
        if t == DECL_END {
            return Some(out);
        }
        let extra = match t >> 29 {
            4 => 4 * ((t >> 25) & 0xF),
            5 => (t >> 24) & 0x1F,
            _ => 0,
        };
        for _ in 0..extra {
            if !cpu.bus.guest_probe(p, 4, false) {
                return None;
            }
            out.push(cpu.bus.guest_read_32(p));
            p = p.checked_add(4)?;
        }
    }
}

/// Parse a declaration's tokens.
pub fn parse_decl(tokens: &[u32]) -> Option<Decl> {
    let mut d = Decl::default();
    let mut stream = 0;
    let mut offset = 0;
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        i += 1;
        match t >> 29 {
            0 => {}
            1 => {
                stream = t & 0xF;
                offset = 0;
            }
            2 => {
                if t & 0x1000_0000 != 0 {
                    offset += 4 * ((t >> 16) & 0xF);
                } else {
                    let kind = (t >> 16) & 0xF;
                    let reg = t & 0x1F;
                    let size = type_size(kind)?;
                    if reg as usize >= REGISTERS {
                        return None;
                    }
                    d.inputs.push(Input {
                        stream,
                        offset,
                        kind,
                        reg,
                    });
                    offset += size;
                }
            }
            3 => {}
            4 => {
                let count = (t >> 25) & 0xF;
                let addr = t & 0x7F;
                for k in 0..count {
                    let v: [u32; 4] = std::array::from_fn(|c| {
                        tokens.get(i + 4 * k as usize + c).copied().unwrap_or(0)
                    });
                    d.constants.push((addr + k, v));
                }
                i += 4 * count as usize;
            }
            5 => i += ((t >> 24) & 0x1F) as usize,
            7 => break,
            _ => return None,
        }
    }
    Some(d)
}

// Registers of a fixed-function declaration (D3DVSDE_).
pub const REG_POSITION: u32 = 0;
pub const REG_BLENDWEIGHT: u32 = 1;
pub const REG_BLENDINDICES: u32 = 2;
pub const REG_NORMAL: u32 = 3;
pub const REG_DIFFUSE: u32 = 5;
pub const REG_SPECULAR: u32 = 6;
pub const REG_TEXCOORD0: u32 = 7;
pub const REG_POSITION2: u32 = 15;
pub const REG_NORMAL2: u32 = 16;

/// The input registers a declaration can load: a function's v0 to v15,
/// and for the fixed-function pipeline NORMAL2 past them.
pub const REGISTERS: usize = 17;

/// The input registers a function reads.
pub const FUNCTION_INPUTS: u32 = 16;

/// Whether a declaration can be drawn by the fixed-function pipeline:
/// normals of three floats, colors of D3DCOLOR.
fn fixed_function_ok(d: &Decl) -> bool {
    d.inputs.iter().all(|i| match i.reg {
        REG_NORMAL | REG_NORMAL2 => i.kind == 2,
        REG_DIFFUSE | REG_SPECULAR => i.kind == 4,
        _ => true,
    })
}

/// An input's value from the bytes of its vertex, as four floats.
pub fn fetch(kind: u32, b: &[u8]) -> [f32; 4] {
    let f = |k: usize| {
        b.get(4 * k..4 * k + 4)
            .map_or(0.0, |x| f32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    let s = |k: usize| {
        b.get(2 * k..2 * k + 2)
            .map_or(0.0, |x| i16::from_le_bytes([x[0], x[1]]) as f32)
    };
    let u = |k: usize| b.get(k).copied().unwrap_or(0) as f32;
    let us = |k: usize| {
        b.get(2 * k..2 * k + 2)
            .map_or(0.0, |x| u16::from_le_bytes([x[0], x[1]]) as f32)
    };
    let h = |k: usize| {
        b.get(2 * k..2 * k + 2)
            .map_or(0.0, |x| half(u16::from_le_bytes([x[0], x[1]])))
    };
    // A signed short as a fraction of 32767, down to -1.
    let sn = |v: f32| (v / 32767.0).max(-1.0);
    let dw = || {
        b.get(0..4)
            .map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    let field = |w: u32, at: u32| ((w >> at) & 0x3FF) as f32;
    match kind {
        0 => [f(0), 0.0, 0.0, 1.0],
        1 => [f(0), f(1), 0.0, 1.0],
        2 => [f(0), f(1), f(2), 1.0],
        3 => [f(0), f(1), f(2), f(3)],
        // D3DCOLOR: B, G, R, A in memory, as red, green, blue, alpha.
        4 => [u(2) / 255.0, u(1) / 255.0, u(0) / 255.0, u(3) / 255.0],
        5 => [u(0), u(1), u(2), u(3)],
        6 => [s(0), s(1), 0.0, 1.0],
        7 => [s(0), s(1), s(2), s(3)],
        // Direct3D 9's: bytes and shorts as fractions of their largest,
        // signed ones down to -1; 10-bit fields; half floats.
        8 => [u(0) / 255.0, u(1) / 255.0, u(2) / 255.0, u(3) / 255.0],
        9 => [sn(s(0)), sn(s(1)), 0.0, 1.0],
        10 => [sn(s(0)), sn(s(1)), sn(s(2)), sn(s(3))],
        11 => [us(0) / 65535.0, us(1) / 65535.0, 0.0, 1.0],
        12 => [
            us(0) / 65535.0,
            us(1) / 65535.0,
            us(2) / 65535.0,
            us(3) / 65535.0,
        ],
        13 => {
            let w = dw();
            [field(w, 0), field(w, 10), field(w, 20), 1.0]
        }
        14 => {
            let w = dw();
            let n = |at: u32| (((w >> at) as i32) << 22 >> 22).max(-511) as f32 / 511.0;
            [n(0), n(10), n(20), 1.0]
        }
        15 => [h(0), h(1), 0.0, 1.0],
        16 => [h(0), h(1), h(2), h(3)],
        _ => [0.0, 0.0, 0.0, 1.0],
    }
}

/// A half float's value.
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = (bits >> 10) & 0x1F;
    let man = (bits & 0x3FF) as f32;
    sign * match exp {
        0 => man * 2f32.powi(-24),
        0x1F if man == 0.0 => f32::INFINITY,
        0x1F => f32::NAN,
        e => (1.0 + man / 1024.0) * 2f32.powi(e as i32 - 15),
    }
}

// Functions.

const END: u32 = 0x0000_FFFF;
const COMMENT: u32 = 0xFFFE;
/// D3DSIO_DCL, which Direct3D 9's functions start with: which usage of
/// the vertex declaration's an input register loads.
const DCL: u32 = 31;

/// The operands each vs.1.x opcode has, the destination's with them:
/// version 2's instruction tokens carry their own count.
fn operands(op: u32) -> Option<usize> {
    Some(match op {
        0 => 0,
        1 | 6 | 7 | 14 | 15 | 16 | 19 | 78 | 79 => 2,
        2 | 3 | 5 | 8..=13 | 17 | 20..=24 => 3,
        4 | 18 => 4,
        // DCL: the usage, then the register.
        31 => 2,
        81 => 5,
        _ => return None,
    })
}

/// The tokens of a function at `at`, up to and with its end: None if it
/// isn't one. Direct3D 8's (not `nine`) are vs.1.0 and 1.1 without DCL
/// instructions; Direct3D 9's are any version up to vs_3_0, with them.
pub fn read_function(cpu: &mut Cpu, at: u32, nine: bool) -> Option<Vec<u32>> {
    if !cpu.bus.guest_probe(at, 4, false) {
        return None;
    }
    let version_token = cpu.bus.guest_read_32(at);
    let version = Version::of(version_token)?;
    if !nine && version.major != 1 {
        return None;
    }
    let mut out = vec![version_token];
    let mut p = at.checked_add(4)?;
    loop {
        if out.len() > 0x4_0000 || !cpu.bus.guest_probe(p, 4, false) {
            return None;
        }
        let t = cpu.bus.guest_read_32(p);
        out.push(t);
        p = p.checked_add(4)?;
        if t == END {
            return Some(out);
        }
        let extra = if t & 0xFFFF == COMMENT {
            (t >> 16) & 0x7FFF
        } else if t & 0xFFFF == DCL && !nine {
            return None;
        } else if version.major >= 2 {
            (t >> 24) & 0xF
        } else {
            operands(t & 0xFFFF)? as u32
        };
        for _ in 0..extra {
            if !cpu.bus.guest_probe(p, 4, false) {
                return None;
            }
            out.push(cpu.bus.guest_read_32(p));
            p = p.checked_add(4)?;
        }
    }
}

/// What a function wrote for a vertex.
#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub position: [f32; 4],
    pub colors: [[f32; 4]; 2],
    pub tex: [[f32; 4]; 8],
    pub fog: f32,
}

// The methods.

/// CreateVertexShader(this, declaration, function, out, usage).
pub fn create_vertex_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, decl_at, function_at, out, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _) = hr!(this_device(cpu, this));
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) || decl_at == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(decl) = read_decl(cpu, decl_at) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some(parsed) = parse_decl(&decl) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (function, program) = if function_at != 0 {
        let Some(f) = read_function(cpu, function_at, false) else {
            return Some(D3DERR_INVALIDCALL);
        };
        if parsed.inputs.iter().any(|i| i.reg >= FUNCTION_INPUTS) {
            return Some(D3DERR_INVALIDCALL);
        }
        let Some(program) = Program::compile(&f) else {
            return Some(D3DERR_INVALIDCALL);
        };
        (f, Some(Arc::new(program)))
    } else {
        if !fixed_function_ok(&parsed) {
            return Some(D3DERR_INVALIDCALL);
        }
        (Vec::new(), None)
    };
    let Some(d) = device::get(cpu, id) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let shader = Shader {
        decl,
        function,
        program,
    };
    let i = match d.shaders.iter().position(Option::is_none) {
        Some(i) => {
            d.shaders[i] = Some(shader);
            i
        }
        None => {
            d.shaders.push(Some(shader));
            d.shaders.len() - 1
        }
    };
    cpu.bus.guest_write_32(out, HANDLE_BASE + 1 + i as u32);
    Some(D3D_OK)
}

/// DeleteVertexShader(this, handle): the device draws with none if it
/// was the one.
pub fn delete_vertex_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, d) = hr!(this_device(cpu, this));
    if get_shader(&d, handle).is_none() {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(d) = device::get(cpu, id) else {
        return Some(D3DERR_INVALIDCALL);
    };
    d.shaders[(handle - HANDLE_BASE - 1) as usize] = None;
    if d.vertex_shader == handle {
        d.vertex_shader = 0;
    }
    Some(D3D_OK)
}

/// Give a shader's tokens: their size at `size_at`, and the tokens at
/// `at` if it has room for them. Direct3D 9's GetFunction gives them so
/// too.
pub fn give_tokens(cpu: &mut Cpu, tokens: &[u32], at: u32, size_at: u32) -> u32 {
    if size_at == 0 || !cpu.bus.guest_probe(size_at, 4, true) {
        return D3DERR_INVALIDCALL;
    }
    let size = tokens.len() as u32 * 4;
    if at == 0 {
        cpu.bus.guest_write_32(size_at, size);
        return D3D_OK;
    }
    if cpu.bus.guest_read_32(size_at) < size || !cpu.bus.guest_probe(at, size as usize, true) {
        return D3DERR_INVALIDCALL;
    }
    for (i, t) in tokens.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *t);
    }
    cpu.bus.guest_write_32(size_at, size);
    D3D_OK
}

/// GetVertexShaderDeclaration(this, handle, data, size).
pub fn get_declaration(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle, at, size_at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(this_device(cpu, this));
    let Some(s) = get_shader(&d, handle) else {
        return Some(D3DERR_INVALIDCALL);
    };
    Some(give_tokens(cpu, &s.decl, at, size_at))
}

/// GetVertexShaderFunction(this, handle, data, size): none (0 bytes)
/// for a fixed-function shader.
pub fn get_function(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle, at, size_at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(this_device(cpu, this));
    let Some(s) = get_shader(&d, handle) else {
        return Some(D3DERR_INVALIDCALL);
    };
    Some(give_tokens(cpu, &s.function, at, size_at))
}

/// The constants the shader `handle`'s declaration loads, put in the
/// device's registers: SetVertexShader does it.
pub fn load_constants(d: &mut Device, handle: u32) {
    let Some(decl) = get_shader(d, handle).map(|s| s.decl.clone()) else {
        return;
    };
    let Some(parsed) = parse_decl(&decl) else {
        return;
    };
    let list = d.constants.make_mut();
    for (reg, v) in parsed.constants {
        if let Some(c) = list.get_mut(reg as usize) {
            *c = v;
        }
    }
}

/// CreatePixelShader(this, function, out): the card has none.
pub fn create_pixel_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_device(cpu, args[0]));
    Some(D3DERR_INVALIDCALL)
}

/// DeletePixelShader(this, handle).
pub fn delete_pixel_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_device(cpu, args[0]));
    Some(D3DERR_INVALIDCALL)
}

/// GetPixelShaderFunction(this, handle, data, size).
pub fn get_pixel_function(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_device(cpu, args[0]));
    Some(D3DERR_INVALIDCALL)
}
