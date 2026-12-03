//! A device's state that Direct3D 9 has and Direct3D 8 hasn't (`Nine`),
//! and the methods that set and get it: sampler states, the scissor
//! rectangle, a stream's offset and frequency, the integer and boolean
//! shader constants, and the render states Direct3D 9 adds.
//!
//! Direct3D 8's texture stage states 13 to 21 and 25 are Direct3D 9's
//! sampler states: SetSamplerState sets them where Direct3D 8 has them,
//! and Direct3D 9's SetTextureStageState takes them and does nothing,
//! as Windows' does. What Direct3D 8 has nothing of goes in state blocks
//! as changes of the kind `d3d8::states::EXTRA`.

use super::super::ddraw::d3d::device::Change;
use super::{
    D3D_OK, D3DERR_INVALIDCALL, V_DECLARATION9, V_VERTEXSHADER9, d3d8, d8device, d8shader,
    d8states,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::d3d8::program::Program;
use std::sync::Arc;
use crate::win32::com;

/// The W32 version whose states have a device's vertex shader of
/// Direct3D 9's.
pub const VS_SAVED: u16 = 140;

/// What a device of Direct3D 9's has that Direct3D 8's hasn't.
#[derive(Clone, Debug, Default)]
pub struct Nine {
    /// The vertex declaration (an object of Direct3D 9's, 0 for none)
    /// and its elements' words (`decl.rs`).
    pub decl: u32,
    pub elements: Vec<u32>,
    /// Each stream's offset into its buffer, and its frequency.
    pub offsets: Vec<u32>,
    pub freq: Vec<u32>,
    /// The scissor rectangle: left, top, right, bottom.
    pub scissor: [u32; 4],
    /// Each stage's D3DTSS_CONSTANT.
    pub constant: Vec<u32>,
    /// Each sampler's D3DSAMP_SRGBTEXTURE, ELEMENTINDEX and DMAPOFFSET.
    pub samplers: Vec<u32>,
    /// The shaders' integer and boolean constants.
    pub vs_int: Vec<[u32; 4]>,
    pub vs_bool: Vec<u32>,
    pub ps_int: Vec<[u32; 4]>,
    pub ps_bool: Vec<u32>,
    /// Whether a device of mixed vertex processing processes vertices
    /// in software now, and the N-patch segments (a float).
    pub software: bool,
    pub npatch: u32,
    /// The device's swap chain as an object, once one was asked for
    /// (`device::swap_chain`).
    pub chain: u32,
    /// The vertex shader (an object of Direct3D 9's, 0 for none), its
    /// function's tokens, and the program made of them, which a state
    /// doesn't keep.
    pub vs: Since<VS_SAVED, u32>,
    pub vs_function: Since<VS_SAVED, Vec<u32>>,
    pub vs_program: Option<Arc<Program>>,
}

crate::state_fields!(Nine {
    decl,
    elements,
    offsets,
    freq,
    scissor,
    constant,
    samplers,
    vs_int,
    vs_bool,
    ps_int,
    ps_bool,
    software,
    npatch,
    chain,
    vs,
    vs_function
} skip { vs_program });

/// Direct3D 9's streams, stages and samplers, as Direct3D 8's.
const STREAMS: usize = d8device::STREAMS;
const STAGES: usize = d8device::STAGES;
/// The integer and boolean constants of vs_2_0 and ps_2_0.
const INT_CONSTANTS: usize = 16;
const BOOL_CONSTANTS: usize = 16;
/// The integer and boolean vertex shader constants of vs_2_sw and
/// vs_3_sw, which a device of software or mixed vertex processing takes
/// (`d8device::software_vs`). The device keeps the first 16 of each, as
/// it does for the float ones (`d8device::vs_constants`).
const SOFTWARE_INT_BOOL_CONSTANTS: usize = 2048;
/// The sampler states Direct3D 8 hasn't: SRGBTEXTURE, ELEMENTINDEX and
/// DMAPOFFSET.
const SAMP_EXTRA: [u32; 3] = [11, 12, 13];
/// D3DDMAPSAMPLER and the vertex shader's samplers, which the device
/// hasn't.
const OTHER_SAMPLERS: std::ops::RangeInclusive<u32> = 256..=260;
/// The pixel shader's samplers, 0 to 15, of which the device has the
/// first `STAGES`: the others take states and no texture, and draw
/// nothing, as there are no pixel shaders.
const PIXEL_SAMPLERS: u32 = 16;

/// Whether `sampler` is one the runtime takes and the device hasn't.
fn unused_sampler(sampler: u32) -> bool {
    OTHER_SAMPLERS.contains(&sampler) || (STAGES as u32..PIXEL_SAMPLERS).contains(&sampler)
}

impl Nine {
    /// Whether the device keeps the object `id`: its declaration or
    /// its vertex shader.
    pub fn uses(&self, id: u32) -> bool {
        self.decl == id || *self.vs == id
    }

    /// The object `id` went.
    pub fn forget(&mut self, id: u32) {
        if self.decl == id {
            self.decl = 0;
        }
        if *self.vs == id {
            self.vs = Since(0);
            self.vs_function.0.clear();
        }
    }

    /// The offset into the buffer of stream `k`.
    pub fn offset(&self, k: usize) -> u32 {
        self.offsets.get(k).copied().unwrap_or(0)
    }

    /// The declaration the device draws with, when no FVF code says it
    /// (`d3d8::shader::DECLARATION9`): None if it has a part the
    /// fixed-function pipeline can't draw.
    pub fn declaration(&self) -> Option<d8shader::Decl> {
        super::decl::inputs(&self.elements)
    }

    /// The registers the vertex shader's function reads and the
    /// function, while the device has a vertex shader: the elements of
    /// the declaration, or of the FVF code `fvf` the device draws with
    /// if it has none, go to the registers the function declares. None
    /// for transformed vertices too (`decl::transformed`), which the
    /// device draws as it does with no shader.
    pub fn shader(&self, fvf: u32) -> Option<(d8shader::Decl, Arc<Program>)> {
        let program = self.vs_program.as_ref().filter(|_| *self.vs != 0)?;
        let of_fvf;
        let elements = if self.decl != 0 {
            &self.elements
        } else {
            let code = !d8shader::is_handle(fvf) && fvf != d8shader::DECLARATION9;
            of_fvf = code.then(|| super::decl::from_fvf(fvf)).flatten()?;
            &of_fvf
        };
        if super::decl::transformed(elements) {
            return None;
        }
        let decl = super::decl::shader_inputs(elements, &program.inputs);
        Some((decl, program.clone()))
    }

    /// The program of the vertex shader's function, made again if a
    /// state left it out.
    pub fn program(&mut self) {
        if self.vs_program.is_none() && *self.vs != 0 && !self.vs_function.is_empty() {
            self.vs_program = Program::compile(&self.vs_function).map(Arc::new);
        }
    }
}

// Which EXTRA change: its `a`.
const X_SAMPLER: u32 = 1;
const X_CONSTANT: u32 = 2;
const X_SCISSOR: u32 = 3;
pub const X_DECL: u32 = 4;
const X_FREQ: u32 = 5;
const X_VS_INT: u32 = 6;
const X_VS_BOOL: u32 = 7;
const X_PS_INT: u32 = 8;
const X_PS_BOOL: u32 = 9;
pub const X_VS: u32 = 10;

fn extra(a: u32, b: u32, data: Vec<u32>) -> Change {
    d8states::change(d8states::EXTRA, a, b, data)
}

/// Whether the change `c` (of the kind EXTRA) has an object at its
/// first word: the declaration or the vertex shader.
pub fn holds_object(c: &Change) -> bool {
    c.a == X_DECL || c.a == X_VS
}

/// The device `id`'s state of Direct3D 9's.
fn nine(cpu: &mut Cpu, id: u32) -> Option<&mut Nine> {
    d8device::get(cpu, id)?.nine.as_mut()
}

/// Make the change `c` of the kind EXTRA (`d3d8::states::apply`).
pub fn apply(cpu: &mut Cpu, id: u32, c: &Change) {
    let value = c.data.first().copied().unwrap_or(0);
    let words = |n: usize| (c.data.len() == n).then_some(&c.data[..]);
    let b = c.b as usize;
    if c.a == X_DECL {
        set_decl_now(cpu, id, value);
        return;
    }
    if c.a == X_VS {
        set_vs_now(cpu, id, value);
        return;
    }
    let Some(n) = nine(cpu, id) else {
        return;
    };
    match c.a {
        X_SAMPLER => {
            if let Some(s) = n.samplers.get_mut(b) {
                *s = value;
            }
        }
        X_CONSTANT => {
            if let Some(s) = n.constant.get_mut(b) {
                *s = value;
            }
        }
        X_SCISSOR => {
            if let Some(w) = words(4) {
                n.scissor = [w[0], w[1], w[2], w[3]];
            }
        }
        X_FREQ => {
            if let Some(s) = n.freq.get_mut(b) {
                *s = value;
            }
        }
        X_VS_INT | X_PS_INT => {
            let list = if c.a == X_VS_INT {
                &mut n.vs_int
            } else {
                &mut n.ps_int
            };
            if let (Some(w), Some(r)) = (words(4), list.get_mut(b)) {
                *r = [w[0], w[1], w[2], w[3]];
            }
        }
        X_VS_BOOL | X_PS_BOOL => {
            let list = if c.a == X_VS_BOOL {
                &mut n.vs_bool
            } else {
                &mut n.ps_bool
            };
            if let Some(r) = list.get_mut(b) {
                *r = value;
            }
        }
        _ => {}
    }
}

/// The change `c` of the kind EXTRA as it is on the device `d` now
/// (`d3d8::states::current`).
pub fn current(d: &d3d8::Device, c: &Change) -> Change {
    let Some(n) = d.nine.as_ref() else {
        return c.clone();
    };
    let b = c.b as usize;
    let one = |list: &[u32]| vec![list.get(b).copied().unwrap_or(0)];
    let data = match c.a {
        X_SAMPLER => one(&n.samplers),
        X_CONSTANT => one(&n.constant),
        X_SCISSOR => n.scissor.to_vec(),
        X_DECL => vec![n.decl],
        X_VS => vec![*n.vs],
        X_FREQ => one(&n.freq),
        X_VS_INT => n.vs_int.get(b).map_or_else(Vec::new, |v| v.to_vec()),
        X_PS_INT => n.ps_int.get(b).map_or_else(Vec::new, |v| v.to_vec()),
        X_VS_BOOL => one(&n.vs_bool),
        X_PS_BOOL => one(&n.ps_bool),
        _ => c.data.clone(),
    };
    extra(c.a, c.b, data)
}

/// The changes of Direct3D 9's that a state block of the device's state
/// has (`d3d8::states::capture_new_block`): a pixel state block's, a
/// vertex state block's, or both for all of it.
pub fn block_extras(list: &mut Vec<Change>, pixel: bool, vertex: bool) {
    let render = |s: u32| d8states::change(d8states::RENDER, s, 0, Vec::new());
    if pixel {
        let states = [174, 175, 176]
            .into_iter()
            .chain(185..=195)
            .chain(206..=209);
        list.extend(states.map(render));
        for s in 0..STAGES as u32 {
            list.push(extra(X_CONSTANT, s, Vec::new()));
            for k in 0..SAMP_EXTRA.len() as u32 {
                list.push(extra(X_SAMPLER, s * 4 + k, Vec::new()));
            }
        }
        for r in 0..INT_CONSTANTS as u32 {
            list.push(extra(X_PS_INT, r, Vec::new()));
        }
        for r in 0..BOOL_CONSTANTS as u32 {
            list.push(extra(X_PS_BOOL, r, Vec::new()));
        }
    }
    if vertex {
        list.extend((178..=184).map(render));
        list.push(extra(X_DECL, 0, Vec::new()));
        list.push(extra(X_VS, 0, Vec::new()));
        for s in 0..STREAMS as u32 {
            list.push(extra(X_FREQ, s, Vec::new()));
        }
        for r in 0..INT_CONSTANTS as u32 {
            list.push(extra(X_VS_INT, r, Vec::new()));
        }
        for r in 0..BOOL_CONSTANTS as u32 {
            list.push(extra(X_VS_BOOL, r, Vec::new()));
        }
    }
    if pixel && vertex {
        list.push(extra(X_SCISSOR, 0, Vec::new()));
    }
}

/// The render states Direct3D 9 has.
pub fn render_state_valid(s: u32) -> bool {
    matches!(
        s,
        7..=9
            | 14..=16
            | 19..=20
            | 22..=29
            | 34..=38
            | 48
            | 52..=60
            | 128..=137
            | 139..=143
            | 145..=148
            | 151..=152
            | 154..=163
            | 165..=168
            | 170..=176
            | 178..=195
            | 198..=209
    )
}

/// The render states Direct3D 9 adds, as a device starts with them
/// (those not 0).
fn render_defaults() -> [(u32, u32); 14] {
    let one = 1.0f32.to_bits();
    [
        (178, one),
        (179, one),
        (182, one),
        (186, 1),
        (187, 1),
        (188, 1),
        (189, 8),
        (190, 0xF),
        (191, 0xF),
        (192, 0xF),
        (193, 0xFFFF_FFFF),
        (207, 2),
        (208, 1),
        (209, 1),
    ]
}

/// Give the device `id` the state of Direct3D 9's a new device has
/// (`d3d8::states::defaults` calls it, after Direct3D 8's): the
/// declaration goes, and the scissor rectangle is all of the target.
pub fn defaults(cpu: &mut Cpu, id: u32) {
    let (w, h) = d8device::inner(cpu, id).map_or((0, 0), |i| (i.viewport.width, i.viewport.height));
    let Some(n) = nine(cpu, id) else {
        return;
    };
    let chain = n.chain;
    let old = std::mem::take(&mut n.decl);
    let old_vs = std::mem::take(&mut n.vs.0);
    *n = Nine {
        chain,
        offsets: vec![0; STREAMS],
        freq: vec![1; STREAMS],
        scissor: [0, 0, w, h],
        constant: vec![0; STAGES],
        samplers: vec![0; STAGES * 4],
        vs_int: vec![[0; 4]; INT_CONSTANTS],
        vs_bool: vec![0; BOOL_CONSTANTS],
        ps_int: vec![[0; 4]; INT_CONSTANTS],
        ps_bool: vec![0; BOOL_CONSTANTS],
        ..Nine::default()
    };
    if let Some(i) = d8device::inner(cpu, id) {
        for (s, v) in render_defaults() {
            i.set_state(s, v);
        }
        i.scissor = None;
    }
    for o in [old, old_vs] {
        if o != 0 {
            d3d8::let_go(cpu, o);
        }
    }
}

/// Set the device's vertex shader to the object `vs` (0 for none): the
/// one before goes if nothing has it.
pub fn set_vs_now(cpu: &mut Cpu, id: u32, vs: u32) {
    let shader = d3d8::state(cpu)
        .object(vs)
        .filter(|o| o.vtable as usize == V_VERTEXSHADER9)
        .map(|o| (o.extra.0.clone(), o.program.clone()));
    let vs = if shader.is_some() { vs } else { 0 };
    let Some(n) = nine(cpu, id) else {
        return;
    };
    let old = std::mem::replace(&mut n.vs.0, vs);
    let (function, program) = shader.unwrap_or_default();
    n.vs_function = Since(function);
    n.vs_program = program;
    if old != 0 && old != vs {
        d3d8::let_go(cpu, old);
    }
}

/// Set the device's declaration to the object `decl` (0 for none): the
/// one before goes if nothing has it.
pub fn set_decl_now(cpu: &mut Cpu, id: u32, decl: u32) {
    let elements = d3d8::state(cpu)
        .object(decl)
        .filter(|o| o.vtable as usize == V_DECLARATION9)
        .map(|o| o.extra.0.clone());
    let decl = if elements.is_some() { decl } else { 0 };
    let Some(n) = nine(cpu, id) else {
        return;
    };
    let old = std::mem::replace(&mut n.decl, decl);
    n.elements = elements.unwrap_or_default();
    if old != 0 && old != decl {
        d3d8::let_go(cpu, old);
    }
}

/// D3DRS_SCISSORTESTENABLE.
const RS_SCISSORTESTENABLE: u32 = 174;

/// Give the inner device the scissor box the device draws with now: the
/// scissor rectangle while the scissor test is on, none otherwise. The
/// draws and Clear call it first.
pub fn sync_scissor(cpu: &mut Cpu, id: u32) {
    let Some(rect) = nine(cpu, id).map(|n| n.scissor) else {
        return;
    };
    let Some(i) = d8device::inner(cpu, id) else {
        return;
    };
    let want = (i.state(RS_SCISSORTESTENABLE) != 0).then_some(rect);
    if i.scissor != want {
        i.scissor = want;
    }
}

// The methods.

/// The device `this` is.
fn device_id(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    d8device::this_device(cpu, this).map(|(id, _)| id)
}

/// SetTexture(this, sampler, texture): of a stage, or NULL for one of
/// the samplers the device hasn't.
pub fn set_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, sampler, tex] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if unused_sampler(sampler) {
        hr!(device_id(cpu, this));
        return Some(if tex == 0 { D3D_OK } else { D3DERR_INVALIDCALL });
    }
    d8states::set_texture(cpu, args)
}

/// GetTexture(this, sampler, out).
pub fn get_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, sampler, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if unused_sampler(sampler) {
        hr!(device_id(cpu, this));
        if !com::write_out(cpu, out, 0) {
            return Some(D3DERR_INVALIDCALL);
        }
        return Some(D3D_OK);
    }
    d8states::get_texture(cpu, args)
}

/// D3DTSS_CONSTANT.
const TSS_CONSTANT: u32 = 32;

/// Whether the texture stage state `kind` is one of Direct3D 8's that
/// Direct3D 9 made a sampler state.
fn sampler_kind(kind: u32) -> bool {
    matches!(kind, 13..=21 | 25)
}

/// SetTextureStageState(this, stage, type, value).
pub fn set_texture_stage_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, stage, kind, value] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if stage as usize >= STAGES {
        return Some(D3DERR_INVALIDCALL);
    }
    if sampler_kind(kind) || kind == 12 {
        return Some(D3D_OK);
    }
    if kind == TSS_CONSTANT {
        d8states::set(cpu, id, extra(X_CONSTANT, stage, vec![value]));
        return Some(D3D_OK);
    }
    d8states::set_texture_stage_state(cpu, args)
}

/// GetTextureStageState(this, stage, type, out).
pub fn get_texture_stage_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, stage, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if kind == TSS_CONSTANT && (stage as usize) < STAGES {
        let v = nine(cpu, id).map_or(0, |n| n.constant[stage as usize]);
        if !com::write_out(cpu, out, v) {
            return Some(D3DERR_INVALIDCALL);
        }
        return Some(D3D_OK);
    }
    d8states::get_texture_stage_state(cpu, args)
}

/// Direct3D 8's texture stage state of a D3DSAMPLERSTATETYPE: ADDRESSU
/// to MAXANISOTROPY.
fn stage_of_sampler(kind: u32) -> Option<u32> {
    Some(match kind {
        1 => 13,
        2 => 14,
        3 => 25,
        4..=10 => kind + 11,
        _ => return None,
    })
}

/// SetSamplerState(this, sampler, type, value).
pub fn set_sampler_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, sampler, kind, value] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if unused_sampler(sampler) {
        return Some(D3D_OK);
    }
    if sampler as usize >= STAGES {
        return Some(D3DERR_INVALIDCALL);
    }
    if let Some(k) = stage_of_sampler(kind) {
        d8states::set(
            cpu,
            id,
            d8states::change(d8states::STAGE, sampler, k, vec![value]),
        );
    } else if let Some(k) = SAMP_EXTRA.iter().position(|&s| s == kind) {
        d8states::set(
            cpu,
            id,
            extra(X_SAMPLER, sampler * 4 + k as u32, vec![value]),
        );
    } else {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// GetSamplerState(this, sampler, type, out): the samplers the device
/// hasn't have their states as a new device's.
pub fn get_sampler_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, sampler, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(d8device::this_device(cpu, this));
    let Some(n) = d.nine.as_ref() else {
        return Some(D3DERR_INVALIDCALL);
    };
    let value = if unused_sampler(sampler) {
        // ADDRESSU to ADDRESSW wrap, MAGFILTER and MINFILTER point,
        // MAXANISOTROPY 1.
        match kind {
            1..=3 | 5 | 6 | 10 => 1,
            _ => 0,
        }
    } else if sampler as usize >= STAGES {
        return Some(D3DERR_INVALIDCALL);
    } else if let Some(k) = stage_of_sampler(kind) {
        d.stages[(sampler * 32 + k) as usize]
    } else if let Some(k) = SAMP_EXTRA.iter().position(|&s| s == kind) {
        n.samplers[sampler as usize * 4 + k]
    } else {
        return Some(D3DERR_INVALIDCALL);
    };
    if !com::write_out(cpu, out, value) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// SetScissorRect(this, rect).
pub fn set_scissor_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    let Some(r) = d8device::read_rect(cpu, at) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let rect = [r.left, r.top, r.right, r.bottom].map(|v| v.max(0) as u32);
    d8states::set(cpu, id, extra(X_SCISSOR, 0, rect.to_vec()));
    Some(D3D_OK)
}

/// GetScissorRect(this, rect).
pub fn get_scissor_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if at == 0 || !cpu.bus.guest_probe(at, 16, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    let rect = nine(cpu, id).map_or([0; 4], |n| n.scissor);
    for (i, v) in rect.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *v);
    }
    Some(D3D_OK)
}

/// SetSoftwareVertexProcessing(this, software).
pub fn set_software_vertex_processing(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, software] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if let Some(n) = nine(cpu, id) {
        n.software = software != 0;
    }
    Some(D3D_OK)
}

/// GetSoftwareVertexProcessing(this).
pub fn get_software_vertex_processing(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(id) = device_id(cpu, args[0]) else {
        return Some(0);
    };
    Some(nine(cpu, id).is_some_and(|n| n.software) as u32)
}

/// SetNPatchMode(this, segments): kept. The card draws no N-patches,
/// and its caps say so.
pub fn set_npatch_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, segments] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if let Some(n) = nine(cpu, id) {
        n.npatch = segments;
    }
    Some(D3D_OK)
}

/// GetNPatchMode(this): the segments, a float, which the method returns
/// in ST(0) as a function returning a float does. A `this` that isn't a
/// device's gives 0.
pub fn get_npatch_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bits = device_id(cpu, args[0])
        .ok()
        .and_then(|id| nine(cpu, id).map(|n| n.npatch))
        .unwrap_or(0);
    cpu.fpu_push_f64(f32::from_bits(bits).into());
    Some(0)
}

/// Set or get integer or boolean constants: `count` registers from
/// `first` at `at`, of four words each for integers and one for
/// booleans.
fn int_bool(cpu: &mut Cpu, args: &[u32], which: u32, write: bool) -> Option<u32> {
    let [this, first, at, count] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    let ints = matches!(which, X_VS_INT | X_PS_INT);
    // The registers the call takes, and those the device keeps: those
    // past the kept ones are taken and read as 0.
    let (kept, words) = if ints {
        (INT_CONSTANTS, 4)
    } else {
        (BOOL_CONSTANTS, 1)
    };
    let vertex = matches!(which, X_VS_INT | X_VS_BOOL);
    let software = vertex && d8device::get(cpu, id).is_some_and(|d| d8device::software_vs(d));
    let most = if software { SOFTWARE_INT_BOOL_CONSTANTS } else { kept };
    if first as u64 + count as u64 > most as u64 {
        return Some(D3DERR_INVALIDCALL);
    }
    if count == 0 {
        return Some(D3D_OK);
    }
    let size = count as usize * words * 4;
    if at == 0 || !cpu.bus.guest_probe(at, size, !write) {
        return Some(D3DERR_INVALIDCALL);
    }
    for r in 0..count {
        let reg = first + r;
        let base = at + r * words as u32 * 4;
        if reg as usize >= kept {
            if !write {
                for k in 0..words as u32 {
                    cpu.bus.guest_write_32(base + 4 * k, 0);
                }
            }
        } else if write {
            let mut v: Vec<u32> = (0..words as u32)
                .map(|k| cpu.bus.guest_read_32(base + 4 * k))
                .collect();
            if !ints {
                v[0] = (v[0] != 0) as u32;
            }
            d8states::set(cpu, id, extra(which, reg, v));
        } else {
            let d = d8device::get(cpu, id).cloned().unwrap_or_default();
            let c = current(&d, &extra(which, reg, Vec::new()));
            for (k, w) in c.data.iter().enumerate() {
                cpu.bus.guest_write_32(base + 4 * k as u32, *w);
            }
        }
    }
    Some(D3D_OK)
}

pub fn set_vs_constant_i(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_VS_INT, true)
}

pub fn get_vs_constant_i(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_VS_INT, false)
}

pub fn set_vs_constant_b(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_VS_BOOL, true)
}

pub fn get_vs_constant_b(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_VS_BOOL, false)
}

pub fn set_ps_constant_i(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_PS_INT, true)
}

pub fn get_ps_constant_i(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_PS_INT, false)
}

pub fn set_ps_constant_b(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_PS_BOOL, true)
}

pub fn get_ps_constant_b(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    int_bool(cpu, args, X_PS_BOOL, false)
}

// Streams and indices.

/// SetStreamSource(this, stream, buffer, offset, stride): the vertices
/// start `offset` bytes into the buffer.
pub fn set_stream_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, stream, vb, offset, stride] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if stream as usize >= STREAMS {
        return Some(D3DERR_INVALIDCALL);
    }
    let b = if vb != 0 {
        match d3d8::of(cpu, vb) {
            Some((super::V_VERTEXBUFFER9, b)) => b,
            _ => return Some(D3DERR_INVALIDCALL),
        }
    } else {
        0
    };
    let c = d8states::change(d8states::STREAM, stream, 0, vec![b, stride, offset]);
    d8states::set(cpu, id, c);
    Some(D3D_OK)
}

/// GetStreamSource(this, stream, buffer, offset, stride).
pub fn get_stream_source(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, stream, out, offset_at, stride_at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(d8device::this_device(cpu, this));
    if stream as usize >= STREAMS {
        return Some(D3DERR_INVALIDCALL);
    }
    let offset = d.nine.as_ref().map_or(0, |n| n.offset(stream as usize));
    if !com::write_out(cpu, offset_at, offset) {
        return Some(D3DERR_INVALIDCALL);
    }
    d8states::get_stream_source(cpu, &[this, stream, out, stride_at])
}

/// SetStreamSourceFreq(this, stream, setting): kept. Instancing is for
/// vs_3_0, which the device hasn't, and without it the frequency
/// changes no draw.
pub fn set_stream_source_freq(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, stream, setting] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if stream as usize >= STREAMS {
        return Some(D3DERR_INVALIDCALL);
    }
    d8states::set(cpu, id, extra(X_FREQ, stream, vec![setting]));
    Some(D3D_OK)
}

/// GetStreamSourceFreq(this, stream, out).
pub fn get_stream_source_freq(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, stream, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device_id(cpu, this));
    if stream as usize >= STREAMS {
        return Some(D3DERR_INVALIDCALL);
    }
    let v = nine(cpu, id).map_or(1, |n| n.freq[stream as usize]);
    if !com::write_out(cpu, out, v) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// SetIndices(this, buffer): the base vertex index is
/// DrawIndexedPrimitive's.
pub fn set_indices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, ib] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    d8states::set_indices(cpu, &[this, ib, 0])
}

/// GetIndices(this, out).
pub fn get_indices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(d8device::this_device(cpu, this));
    let b = d.indices.0;
    if b == 0 {
        if !com::write_out(cpu, out, 0) {
            return Some(D3DERR_INVALIDCALL);
        }
    } else if !d3d8::give(cpu, b, out) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}
