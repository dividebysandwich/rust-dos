//! The objects Direct3D 9 has that Direct3D 8 hasn't, or has with
//! other methods: swap chains as objects, a surface's DC, a texture's
//! automatic mipmaps, queries, state blocks and shaders.

use super::{
    D3D_OK, D3DERR_INVALIDCALL, D3DERR_NOTAVAILABLE, V_QUERY9, V_STATEBLOCK9, V_SWAPCHAIN9,
    V_VERTEXSHADER9, d3d8, d8copy, d8device, d8resource, d8shader, d8states,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::com;
use crate::win32::d3d8::program::Program;
use crate::win32::ddraw;
use std::sync::Arc;

// IDirect3DSwapChain9.

/// The swap chain `this` is: its device, back buffers and presentation
/// parameters. The device's own chain (`device::swap_chain`) has the
/// device's.
fn chain_of(cpu: &mut Cpu, this: u32) -> Result<(u32, Vec<u32>, Vec<u32>), u32> {
    let (vtable, id) = d3d8::of(cpu, this).ok_or(D3DERR_INVALIDCALL)?;
    if vtable != V_SWAPCHAIN9 {
        return Err(D3DERR_INVALIDCALL);
    }
    let o = d3d8::state(cpu)
        .object(id)
        .cloned()
        .ok_or(D3DERR_INVALIDCALL)?;
    let c = o.chain.ok_or(D3DERR_INVALIDCALL)?;
    if o.implicit {
        let d = d8device::get(cpu, o.device).ok_or(D3DERR_INVALIDCALL)?;
        return Ok((o.device, d.backbuffers.clone(), d.params.clone()));
    }
    Ok((o.device, c.backbuffers, c.params))
}

/// Present(this, source rect, dest rect, window override, dirty
/// region, flags).
pub fn swap_chain_present(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, dst, window, _, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (device, backs, params) = hr!(chain_of(cpu, this));
    let Some(d) = d8device::get(cpu, device).cloned() else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some(&back) = backs.first() else {
        return Some(D3DERR_INVALIDCALL);
    };
    d8device::present_buffer(cpu, &d, back, &params, src, dst, window)
}

/// GetFrontBufferData(this, dest).
pub fn swap_chain_get_front_buffer_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, dst] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (device, _, _) = hr!(chain_of(cpu, this));
    let iface = d3d8::iface(cpu, device);
    d8copy::get_front_buffer(cpu, &[iface, dst])
}

/// GetBackBuffer(this, index, type, out).
pub fn swap_chain_get_back_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, backs, _) = hr!(chain_of(cpu, this));
    Some(d8device::give_back_buffer(cpu, &backs, index, kind, out))
}

/// GetRasterStatus(this, status).
pub fn swap_chain_get_raster_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (device, _, _) = hr!(chain_of(cpu, this));
    let iface = d3d8::iface(cpu, device);
    d8device::get_raster_status(cpu, &[iface, at])
}

/// GetDisplayMode(this, mode).
pub fn swap_chain_get_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(chain_of(cpu, this));
    Some(if d8device::write_display_mode(cpu, at) {
        D3D_OK
    } else {
        D3DERR_INVALIDCALL
    })
}

/// GetPresentParameters(this, out): D3DPRESENT_PARAMETERS, as the
/// device took them.
pub fn swap_chain_get_present_parameters(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, _, params) = hr!(chain_of(cpu, this));
    let size = (params.len() + 1) * 4;
    if at == 0 || !cpu.bus.guest_probe(at, size, true) {
        return Some(D3DERR_INVALIDCALL);
    }
    d8device::write_params(cpu, at, &params, true);
    Some(D3D_OK)
}

// IDirect3DSurface9.

/// GetDC(this, out): DirectDraw's DC of the surface.
pub fn surface_get_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, s) = hr!(d8resource::surface_of(cpu, this));
    if s.locked {
        return Some(D3DERR_INVALIDCALL);
    }
    let hr = ddraw::surface::get_dc(cpu, &[s.dd_iface, out]).unwrap_or(D3DERR_INVALIDCALL);
    Some(if hr == 0 { D3D_OK } else { D3DERR_INVALIDCALL })
}

/// ReleaseDC(this, dc).
pub fn surface_release_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, dc] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, s) = hr!(d8resource::surface_of(cpu, this));
    let hr = ddraw::surface::release_dc(cpu, &[s.dd_iface, dc]).unwrap_or(D3DERR_INVALIDCALL);
    if hr != 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    d8copy::changed(cpu, id);
    Some(D3D_OK)
}

// IDirect3DBaseTexture9's automatic mipmaps, which the device doesn't
// make: a texture of D3DUSAGE_AUTOGENMIPMAP has one level.

/// SetAutoGenFilterType(this, filter).
pub fn set_auto_gen_filter_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(d8resource::texture_of(cpu, args[0]));
    Some(if args[1] == 0 {
        D3DERR_INVALIDCALL
    } else {
        D3D_OK
    })
}

/// GetAutoGenFilterType(this): D3DTEXF_LINEAR, a new texture's.
pub fn get_auto_gen_filter_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(d8resource::texture_of(cpu, args[0]).map_or(0, |_| 2))
}

/// GenerateMipSubLevels(this).
pub fn generate_mip_sub_levels(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

// IDirect3DQuery9.

/// D3DQUERYTYPE_EVENT: whether the card has done what it was given,
/// which it always has here, as the draws are done when they return.
const QUERY_EVENT: u32 = 8;
/// D3DISSUE_END.
const ISSUE_END: u32 = 1;

/// CreateQuery(this, type, out): only events. With no `out` it says
/// whether the device has the type.
pub fn create_query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(d8device::this_id(cpu, this));
    if out != 0 && !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    if kind != QUERY_EVENT {
        return Some(D3DERR_NOTAVAILABLE);
    }
    if out == 0 {
        return Some(D3D_OK);
    }
    let o = d3d8::Object {
        device: id,
        extra: Since(vec![kind, 0]),
        ..d3d8::Object::default()
    };
    let q = d3d8::add(cpu, o, V_QUERY9, 1);
    if q == 0 {
        return Some(com::E_OUTOFMEMORY);
    }
    let iface = d3d8::iface(cpu, q);
    com::write_out(cpu, out, iface);
    Some(D3D_OK)
}

/// The query `this` is: its id, type and whether it was issued.
fn query_of(cpu: &mut Cpu, this: u32) -> Result<(u32, u32, u32), u32> {
    match d3d8::of(cpu, this) {
        Some((V_QUERY9, id)) => {
            let o = d3d8::state(cpu).object(id).ok_or(D3DERR_INVALIDCALL)?;
            Ok((id, o.extra[0], o.extra[1]))
        }
        _ => Err(D3DERR_INVALIDCALL),
    }
}

/// GetType(this).
pub fn query_get_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(query_of(cpu, args[0]).map_or(0, |q| q.1))
}

/// GetDataSize(this): an event's BOOL.
pub fn query_get_data_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(query_of(cpu, args[0]).map_or(0, |_| 4))
}

/// Issue(this, flags): an event is issued at its end.
pub fn query_issue(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, flags] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, _, _) = hr!(query_of(cpu, this));
    if flags & ISSUE_END != 0
        && let Some(o) = d3d8::object(cpu, id)
    {
        o.extra[1] = 1;
    }
    Some(D3D_OK)
}

/// GetData(this, data, size, flags): an event has happened, TRUE.
pub fn query_get_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, size, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(query_of(cpu, this));
    if at != 0 && size >= 4 && !com::write_out(cpu, at, 1) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

// IDirect3DStateBlock9: a state block of Direct3D 8's, by its handle.

/// A state block object for the block `handle` of the device `id`,
/// given at `out`.
fn give_block(cpu: &mut Cpu, id: u32, handle: u32, out: u32) -> u32 {
    let o = d3d8::Object {
        device: id,
        extra: Since(vec![handle]),
        ..d3d8::Object::default()
    };
    let block = d3d8::add(cpu, o, V_STATEBLOCK9, 1);
    if block == 0 {
        if let Some(d) = d8device::get(cpu, id) {
            d.blocks[handle as usize - 1] = None;
        }
        return com::E_OUTOFMEMORY;
    }
    let iface = d3d8::iface(cpu, block);
    com::write_out(cpu, out, iface);
    D3D_OK
}

/// CreateStateBlock(this, type, out).
pub fn create_state_block(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, d) = hr!(d8device::this_device(cpu, this));
    if d.recording.is_some() || !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    let handle = hr!(d8states::capture_new_block(cpu, id, kind));
    Some(give_block(cpu, id, handle, out))
}

/// EndStateBlock(this, out).
pub fn end_state_block(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (id, d) = hr!(d8device::this_device(cpu, this));
    if d.recording.is_none() || !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(d) = d8device::get(cpu, id) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let block = d.recording.take().unwrap_or_default();
    let handle = d8states::new_block(d, block);
    Some(give_block(cpu, id, handle, out))
}

/// The state block `this` is: its device and its block's handle.
fn block_of(cpu: &mut Cpu, this: u32) -> Result<(u32, u32), u32> {
    match d3d8::of(cpu, this) {
        Some((V_STATEBLOCK9, id)) => {
            let o = d3d8::state(cpu).object(id).ok_or(D3DERR_INVALIDCALL)?;
            if o.device == 0 {
                return Err(D3DERR_INVALIDCALL);
            }
            Ok((o.device, o.extra[0]))
        }
        _ => Err(D3DERR_INVALIDCALL),
    }
}

/// Capture(this): the block takes the device's state for what it has.
pub fn state_block_capture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (device, handle) = hr!(block_of(cpu, args[0]));
    let Some(d) = d8device::get(cpu, device).cloned() else {
        return Some(D3DERR_INVALIDCALL);
    };
    if d.recording.is_some() {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(b) = d8states::block(&d, handle) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let captured = d8states::current_all(cpu, device, &b);
    if let Some(d) = d8device::get(cpu, device) {
        d.blocks[handle as usize - 1] = Some(captured);
    }
    Some(D3D_OK)
}

/// Apply(this).
pub fn state_block_apply(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (device, handle) = hr!(block_of(cpu, args[0]));
    let Some(d) = d8device::get(cpu, device).cloned() else {
        return Some(D3DERR_INVALIDCALL);
    };
    if d.recording.is_some() {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(b) = d8states::block(&d, handle) else {
        return Some(D3DERR_INVALIDCALL);
    };
    for c in &b {
        d8states::apply(cpu, device, c);
    }
    Some(D3D_OK)
}

// Shaders: vertex shaders up to vs_3_0, which run on the processor as
// Direct3D 8's do (`d3d8::program`), and no pixel shaders: the caps say
// so.

/// CreateVertexShader(this, function, out): a function with its DCL
/// instructions, vs_1_0 or vs_1_1 on any device, and up to vs_3_0 (the
/// software versions vs_2_sw and vs_3_sw included) on a device of
/// software or mixed vertex processing, whose shaders Direct3D can run
/// on the processor whatever SetSoftwareVertexProcessing says (Wine's
/// test_create_vertex_shader on Windows). It is made into the program
/// a draw runs once, here.
pub fn create_vertex_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(d8device::this_id(cpu, this));
    if !com::write_out(cpu, out, 0) || at == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(function) = d8shader::read_function(cpu, at, true) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let Some(program) = Program::compile(&function) else {
        return Some(D3DERR_INVALIDCALL);
    };
    let software = d8device::get(cpu, id).is_some_and(|d| d8device::software_vs(d));
    if program.version.major >= 2 && !software {
        return Some(D3DERR_INVALIDCALL);
    }
    let o = d3d8::Object {
        device: id,
        extra: Since(function),
        program: Some(Arc::new(program)),
        ..d3d8::Object::default()
    };
    let shader = d3d8::add(cpu, o, V_VERTEXSHADER9, 1);
    if shader == 0 {
        return Some(com::E_OUTOFMEMORY);
    }
    let iface = d3d8::iface(cpu, shader);
    com::write_out(cpu, out, iface);
    Some(D3D_OK)
}

/// CreatePixelShader(this, function, out): there are none.
pub fn create_pixel_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8device::this_id(cpu, this));
    com::write_out(cpu, out, 0);
    Some(D3DERR_INVALIDCALL)
}

/// SetVertexShader(this, shader): NULL for none, the fixed-function
/// pipeline.
pub fn set_vertex_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, shader] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(d8device::this_id(cpu, this));
    let object = match shader {
        0 => 0,
        _ => match d3d8::of(cpu, shader) {
            Some((V_VERTEXSHADER9, o)) => o,
            _ => return Some(D3DERR_INVALIDCALL),
        },
    };
    let c = d8states::change(d8states::EXTRA, super::states::X_VS, 0, vec![object]);
    d8states::set(cpu, id, c);
    Some(D3D_OK)
}

/// GetVertexShader(this, out): the shader, with a reference, or NULL.
pub fn get_vertex_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(d8device::this_device(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    let vs = d.nine.as_ref().map_or(0, |n| *n.vs);
    if vs != 0 {
        d3d8::give(cpu, vs, out);
    }
    Some(D3D_OK)
}

/// SetPixelShader(this, shader): only none.
pub fn set_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, shader] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8device::this_id(cpu, this));
    Some(if shader == 0 {
        D3D_OK
    } else {
        D3DERR_INVALIDCALL
    })
}

/// GetPixelShader(this, out): none.
pub fn get_shader(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(d8device::this_id(cpu, this));
    if !com::write_out(cpu, out, 0) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

/// GetFunction(this, data, size) of a vertex shader: the function's
/// size in bytes at `size`, and its tokens at `data` if it isn't NULL
/// and the size there has room for them (`d3d8::shader::give_tokens`).
pub fn shader_get_function(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, size_at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let tokens = match d3d8::of(cpu, this) {
        Some((V_VERTEXSHADER9, id)) => d3d8::state(cpu).object(id).map(|o| o.extra.0.clone()),
        _ => None,
    };
    let Some(tokens) = tokens else {
        return Some(D3DERR_INVALIDCALL);
    };
    Some(d8shader::give_tokens(cpu, &tokens, at, size_at))
}
