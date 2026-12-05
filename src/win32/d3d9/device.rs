//! IDirect3DDevice9's methods that Direct3D 8's device has with other
//! arguments, or hasn't: they call Direct3D 8's with the arguments it
//! takes, or do the work on its device.

use super::{
    D3D_OK, D3DERR_INVALIDCALL, V_SWAPCHAIN9, d3d8, d8copy, d8device, d8draw, d8resource, states,
};
use crate::cpu::Cpu;
use crate::win32::com;
use crate::win32::gdi32::Rect;

/// The device `this` is, with what it has.
fn this_device(cpu: &mut Cpu, this: u32) -> Result<(u32, d3d8::Device), u32> {
    d8device::this_device(cpu, this)
}

/// The device `this` is (`d8device::this_id`).
fn this_id(cpu: &mut Cpu, this: u32) -> Result<u32, u32> {
    d8device::this_id(cpu, this)
}

/// An error unless `chain` is the device's swap chain: there is one.
fn implicit_chain(chain: u32) -> Result<(), u32> {
    if chain == 0 {
        Ok(())
    } else {
        Err(D3DERR_INVALIDCALL)
    }
}

/// An error unless `shared` is NULL: Direct3D 9 shares resources only
/// on Windows Vista and later.
fn not_shared(shared: u32) -> Result<(), u32> {
    if shared == 0 {
        Ok(())
    } else {
        Err(D3DERR_INVALIDCALL)
    }
}

/// EvictManagedResources(this): managed resources are in system memory
/// (`d3d8::device::discard_bytes`).
pub fn evict_managed_resources(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_id(cpu, args[0]));
    Some(D3D_OK)
}

/// GetDeviceCaps(this, caps): D3DCAPS9 of the device, of its software
/// vertex processing while it processes vertices in software: always
/// with D3DCREATE_SOFTWARE_VERTEXPROCESSING, and with
/// D3DCREATE_MIXED_VERTEXPROCESSING after SetSoftwareVertexProcessing
/// (TRUE). A mixed device in hardware has the card's caps, as Windows
/// gives them (the method's documentation; Wine's
/// test_vertex_shader_constant on Windows).
pub fn get_device_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let (_, d) = hr!(this_device(cpu, this));
    let mixed = d.behavior & d8device::CREATE_MIXED_VERTEXPROCESSING != 0;
    let behavior = if !mixed {
        d.behavior
    } else if d.nine.as_ref().is_some_and(|n| n.software) {
        d.behavior & !d8device::CREATE_MIXED_VERTEXPROCESSING
            | d8device::CREATE_SOFTWARE_VERTEXPROCESSING
    } else {
        d.behavior & !d8device::CREATE_MIXED_VERTEXPROCESSING
            | d8device::CREATE_HARDWARE_VERTEXPROCESSING
    };
    let whose = d3d8::caps::Whose::Device { behavior };
    Some(super::direct3d::write_caps(cpu, at, whose))
}

/// GetDisplayMode(this, swap chain, mode).
pub fn get_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, chain, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(implicit_chain(chain));
    d8device::get_display_mode(cpu, &[this, at])
}

/// The device `id`'s swap chain as an object: made the first time it
/// is asked for, implicit as its back buffers are (`d3d8::kept`), with
/// the back buffers and parameters the device has (`objects`).
pub fn swap_chain(cpu: &mut Cpu, id: u32) -> u32 {
    let made = d8device::get(cpu, id)
        .and_then(|d| d.nine.as_ref())
        .map_or(0, |n| n.chain);
    if made != 0 {
        return made;
    }
    let o = d3d8::Object {
        device: id,
        implicit: true,
        chain: Some(d3d8::SwapChain::default()),
        ..d3d8::Object::default()
    };
    let chain = d3d8::add(cpu, o, V_SWAPCHAIN9, 0);
    if let Some(n) = d8device::get(cpu, id).and_then(|d| d.nine.as_mut()) {
        n.chain = chain;
    }
    chain
}

/// GetSwapChain(this, index, out).
pub fn get_swap_chain(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    if !com::write_out(cpu, out, 0) || index != 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let chain = swap_chain(cpu, id);
    if chain == 0 {
        return Some(com::E_OUTOFMEMORY);
    }
    d3d8::give(cpu, chain, out);
    Some(D3D_OK)
}

/// GetNumberOfSwapChains(this): the device's own. Those
/// CreateAdditionalSwapChain makes aren't counted.
pub fn get_number_of_swap_chains(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(this_id(cpu, args[0]).map_or(0, |_| 1))
}

/// GetBackBuffer(this, swap chain, index, type, out).
pub fn get_back_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, chain, index, kind, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if chain != 0 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    d8device::get_back_buffer(cpu, &[this, index, kind, out])
}

/// GetRasterStatus(this, swap chain, status).
pub fn get_raster_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, chain, at] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(implicit_chain(chain));
    d8device::get_raster_status(cpu, &[this, at])
}

/// SetDialogBoxMode(this, enable): GDI's dialogs over a full-screen
/// device, which the flip chain doesn't hide here.
pub fn set_dialog_box_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(this_id(cpu, args[0]));
    Some(D3D_OK)
}

/// SetGammaRamp(this, swap chain, flags, ramp).
pub fn set_gamma_ramp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, chain, flags, ramp] = args[..] else {
        return Some(0);
    };
    if chain != 0 {
        return Some(0);
    }
    d8device::set_gamma_ramp(cpu, &[this, flags, ramp])
}

/// GetGammaRamp(this, swap chain, ramp).
pub fn get_gamma_ramp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, chain, ramp] = args[..] else {
        return Some(0);
    };
    if chain != 0 {
        return Some(0);
    }
    d8device::get_gamma_ramp(cpu, &[this, ramp])
}

// Making resources.

/// The levels of a texture of the usage `usage` asked for with
/// `levels`: one of D3DUSAGE_AUTOGENMIPMAP has one, as the device makes
/// no mipmaps (`direct3d::check_device_format`), and can't be asked
/// for with more. An error clears `out`.
fn texture_levels(cpu: &mut Cpu, usage: u32, levels: u32, out: u32) -> Result<u32, u32> {
    if usage & 0x400 == 0 {
        return Ok(levels);
    }
    if levels > 1 {
        com::write_out(cpu, out, 0);
        return Err(D3DERR_INVALIDCALL);
    }
    Ok(1)
}

/// CreateTexture(this, width, height, levels, usage, format, pool, out,
/// shared).
pub fn create_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, levels, usage, format, pool, out, shared] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(not_shared(shared));
    let levels = hr!(texture_levels(cpu, usage, levels, out));
    d8resource::create_texture(cpu, &[this, w, h, levels, usage, format, pool, out])
}

/// CreateCubeTexture(this, edge, levels, usage, format, pool, out,
/// shared).
pub fn create_cube_texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, edge, levels, usage, format, pool, out, shared] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(not_shared(shared));
    let levels = hr!(texture_levels(cpu, usage, levels, out));
    d8resource::create_cube_texture(cpu, &[this, edge, levels, usage, format, pool, out])
}

/// CreateVertexBuffer(this, length, usage, fvf, pool, out, shared).
pub fn create_vertex_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(not_shared(args[6]));
    d8resource::create_vertex_buffer(cpu, &args[..6])
}

/// CreateIndexBuffer(this, length, usage, format, pool, out, shared).
pub fn create_index_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(not_shared(args[6]));
    d8resource::create_index_buffer(cpu, &args[..6])
}

/// CreateRenderTarget(this, width, height, format, multisample,
/// quality, lockable, out, shared): without multisampling, of quality
/// 0.
pub fn create_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, format, ms, quality, lockable, out, shared] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(not_shared(shared));
    if quality != 0 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    d8resource::create_render_target(cpu, &[this, w, h, format, ms, lockable, out])
}

/// CreateDepthStencilSurface(this, width, height, format, multisample,
/// quality, discard, out, shared).
pub fn create_depth_stencil(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, format, ms, quality, _, out, shared] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(not_shared(shared));
    if quality != 0 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    d8resource::create_depth_stencil(cpu, &[this, w, h, format, ms, out])
}

/// CreateOffscreenPlainSurface(this, width, height, format, pool, out,
/// shared): in any pool but the managed one.
pub fn create_offscreen_plain_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, w, h, format, pool, out, shared] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(not_shared(shared));
    if pool == d8resource::POOL_MANAGED || pool > d8resource::POOL_SCRATCH {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    if d8resource::is_depth(format) {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    Some(d8resource::create_surface(
        cpu,
        this,
        d8resource::Role::Offscreen,
        w,
        h,
        format,
        0,
        pool,
        out,
    ))
}

// Copying.

/// UpdateSurface(this, source, source rect, dest, dest point): Direct3D
/// 8's CopyRects of the one rectangle.
pub fn update_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, rect, dst, point] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let count = (rect != 0) as u32;
    d8copy::copy_rects(cpu, &[this, src, rect, count, dst, point])
}

/// GetRenderTargetData(this, render target, dest): all of the target
/// into a surface in system memory of its size and format.
pub fn get_render_target_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, dst] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(this_id(cpu, this));
    let (src_id, s) = hr!(d8resource::surface_of(cpu, src));
    let (dst_id, d) = hr!(d8resource::surface_of(cpu, dst));
    if s.usage & d8resource::USAGE_RENDERTARGET == 0 || d.pool != d8resource::POOL_SYSTEMMEM {
        return Some(D3DERR_INVALIDCALL);
    }
    if (s.width, s.height, s.format) != (d.width, d.height, d.format) || d.locked {
        return Some(D3DERR_INVALIDCALL);
    }
    let (Some((from, _)), Some((to, _))) = (d8copy::dd(cpu, src_id), d8copy::dd(cpu, dst_id))
    else {
        return Some(D3DERR_INVALIDCALL);
    };
    crate::win32::ddraw::d3d::shadow::expose(cpu, from);
    d8copy::copy_all(cpu, from, to);
    d8copy::changed(cpu, dst_id);
    Some(D3D_OK)
}

/// GetFrontBufferData(this, swap chain, dest).
pub fn get_front_buffer_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, chain, dst] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(implicit_chain(chain));
    d8copy::get_front_buffer(cpu, &[this, dst])
}

// DDBLT_WAIT.
const DDBLT_WAIT: u32 = 0x100_0000;

/// StretchRect(this, source, source rect, dest, dest rect, filter): a
/// rectangle of a surface onto one of a render target, stretched as
/// DirectDraw's Blt does, from a surface of the same format. The filter
/// is the point filter whatever `filter` says.
pub fn stretch_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, src, src_rect, dst, dst_rect, _] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(this_id(cpu, this));
    let (src_id, s) = hr!(d8resource::surface_of(cpu, src));
    let (dst_id, t) = hr!(d8resource::surface_of(cpu, dst));
    if src_id == dst_id || s.locked || t.locked {
        return Some(D3DERR_INVALIDCALL);
    }
    // Into a render target, or between surfaces of the default pool
    // that are no textures; of one format.
    let dst_target = t.usage & d8resource::USAGE_RENDERTARGET != 0;
    if s.pool != d8resource::POOL_DEFAULT || t.pool != d8resource::POOL_DEFAULT {
        return Some(D3DERR_INVALIDCALL);
    }
    let level = |cpu: &mut Cpu, id: u32| {
        d3d8::state(cpu)
            .object(id)
            .is_some_and(|o| o.container != 0)
    };
    if !dst_target && level(cpu, dst_id) || s.format != t.format {
        return Some(D3DERR_INVALIDCALL);
    }
    let hr = crate::win32::ddraw::blt::blt(
        cpu,
        &[t.dd_iface, dst_rect, s.dd_iface, src_rect, DDBLT_WAIT, 0],
    )
    .unwrap_or(D3DERR_INVALIDCALL);
    if hr != 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    d8copy::changed(cpu, dst_id);
    Some(D3D_OK)
}

/// ColorFill(this, surface, rect, color): a rectangle of a surface of
/// the default pool, all of it with none, filled with the color.
pub fn color_fill(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, surface, rect, color] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    hr!(this_id(cpu, this));
    let (id, s) = hr!(d8resource::surface_of(cpu, surface));
    if s.pool != d8resource::POOL_DEFAULT || s.locked {
        return Some(D3DERR_INVALIDCALL);
    }
    let whole = Rect::new(0, 0, s.width as i32, s.height as i32);
    let r = match d8device::read_rect(cpu, rect) {
        Some(r) => r,
        None if rect == 0 => whole,
        None => return Some(D3DERR_INVALIDCALL),
    };
    if r.left < 0 || r.top < 0 || r.left >= r.right || r.top >= r.bottom {
        return Some(D3DERR_INVALIDCALL);
    }
    if r.right as u32 > s.width || r.bottom as u32 > s.height {
        return Some(D3DERR_INVALIDCALL);
    }
    if !d8copy::fill_rect(cpu, id, &r, color) {
        return Some(D3DERR_INVALIDCALL);
    }
    Some(D3D_OK)
}

// Render targets.

/// SetRenderTarget(this, index, surface): the one target there is, at
/// 0, which can't be NULL. The viewport and the scissor rectangle
/// become all of it.
pub fn set_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, surface] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    if index != 0 || surface == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let (t, s) = hr!(d8resource::surface_of(cpu, surface));
    if s.usage & d8resource::USAGE_RENDERTARGET == 0 {
        return Some(D3DERR_INVALIDCALL);
    }
    let depth = d8device::get(cpu, id).map_or(0, |d| d.depth);
    d8device::set_targets(cpu, id, t, depth);
    if let Some(n) = d8device::get(cpu, id).and_then(|d| d.nine.as_mut()) {
        n.scissor = [0, 0, s.width, s.height];
    }
    Some(D3D_OK)
}

/// GetRenderTarget(this, index, out).
pub fn get_render_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, out] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    if index != 0 {
        com::write_out(cpu, out, 0);
        return Some(D3DERR_INVALIDCALL);
    }
    d8device::get_render_target(cpu, &[this, out])
}

/// SetDepthStencilSurface(this, surface): NULL for none.
pub fn set_depth_stencil_surface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, surface] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    let z = if surface != 0 {
        let (z, s) = hr!(d8resource::surface_of(cpu, surface));
        if s.usage & d8resource::USAGE_DEPTHSTENCIL == 0 {
            return Some(D3DERR_INVALIDCALL);
        }
        z
    } else {
        0
    };
    // Setting the depth buffer leaves the viewport as it is.
    let viewport = d8device::inner(cpu, id).map(|i| i.viewport);
    let target = d8device::get(cpu, id).map_or(0, |d| d.target);
    d8device::set_targets(cpu, id, target, z);
    if let (Some(v), Some(i)) = (viewport, d8device::inner(cpu, id)) {
        i.viewport = v;
    }
    Some(D3D_OK)
}

/// Clear(this, count, rects, flags, color, z, stencil): within the
/// scissor rectangle when the scissor test is on.
pub fn clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    states::sync_scissor(cpu, id);
    d8device::clear(cpu, args)
}

// Drawing.

/// DrawPrimitive(this, type, start vertex, primitives).
pub fn draw_primitive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    states::sync_scissor(cpu, id);
    d8draw::draw_primitive(cpu, args)
}

/// DrawIndexedPrimitive(this, type, base vertex index, min index,
/// vertices, start index, primitives): Direct3D 8's, with the base
/// vertex index SetIndices took there.
pub fn draw_indexed_primitive(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, kind, base, min, count, start, prims] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(this_id(cpu, this));
    if let Some(d) = d8device::get(cpu, id) {
        d.indices.1 = base;
    }
    states::sync_scissor(cpu, id);
    d8draw::draw_indexed_primitive(cpu, &[this, kind, min, count, start, prims])
}

/// The UP methods leave stream 0 with no buffer, at offset 0.
fn reset_offset(cpu: &mut Cpu, id: u32) {
    if let Some(n) = d8device::get(cpu, id).and_then(|d| d.nine.as_mut())
        && let Some(o) = n.offsets.first_mut()
    {
        *o = 0;
    }
}

/// DrawPrimitiveUP(this, type, primitives, vertices, stride).
pub fn draw_primitive_up(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    states::sync_scissor(cpu, id);
    let hr = d8draw::draw_primitive_up(cpu, args);
    reset_offset(cpu, id);
    hr
}

/// DrawIndexedPrimitiveUP(this, type, min index, vertices, primitives,
/// indices, index format, vertices, stride).
pub fn draw_indexed_primitive_up(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = hr!(this_id(cpu, args[0]));
    states::sync_scissor(cpu, id);
    let hr = d8draw::draw_indexed_primitive_up(cpu, args);
    reset_offset(cpu, id);
    hr
}

/// ProcessVertices(this, source start, dest index, count, dest buffer,
/// declaration, flags): with a vertex shader set, the shader's outputs,
/// laid out as the declaration's elements say (`decl::out_layout`), or
/// without one as the buffer's FVF code does; without a shader,
/// Direct3D 8's, into a buffer with an FVF code, whatever the
/// declaration is.
pub fn process_vertices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, start, index, count, dest, decl, flags] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let out = if decl == 0 {
        Ok(None)
    } else {
        let words = match d3d8::of(cpu, decl) {
            Some((super::V_DECLARATION9, id)) => {
                d3d8::state(cpu).object(id).map(|o| o.extra.0.clone())
            }
            _ => None,
        };
        let out = words.and_then(|w| super::decl::out_layout(&w));
        out.map(Some).ok_or(())
    };
    let args = [this, start, index, count, dest, flags];
    if let Some(hr) = d8draw::process_vertices_shader(cpu, &args, out) {
        return Some(hr);
    }
    d8draw::process_vertices(cpu, &args)
}
