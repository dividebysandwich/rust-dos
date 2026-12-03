//! D3D9.DLL: Direct3D 9, as DirectX 9.0c has it, on the HAL devices of
//! Direct3D 8 (`d3d8`).
//!
//! It is a layer over Direct3D 8's, which is one over DirectDraw's
//! Direct3D. Its objects are in D3D8's table, with a flag (`nine`)
//! that gives them an interface of this DLL's: an IDirect3D9 makes
//! devices of Direct3D 9's, and what they make is Direct3D 9's too. The
//! first eight vtables are of the same kinds and in the same places as
//! D3D8's, so D3D8's methods take the interfaces of either DLL, and
//! where a method of Direct3D 9's is one of Direct3D 8's with the same
//! arguments, this DLL's vtable has D3D8's handler. The others are here:
//! those whose arguments changed, which call D3D8's with the arguments
//! Direct3D 8 had, and what Direct3D 9 added (`device.rs`,
//! `states.rs`, `decl.rs` and `objects.rs`).
//!
//! The device is the one Direct3D 8 has (`d3d8::caps`), with a few
//! things more: the scissor test, vertex declarations of Direct3D 9's
//! types, offsets into vertex buffers, StretchRect and ColorFill, and
//! event queries, and vs_1_0 and vs_1_1 vertex shaders, which Direct3D
//! 8's machine runs on the processor (`d3d8::shader`), their inputs
//! taken from the declaration by the usages their DCL instructions give.
//! The caps of a device that runs them there say so, as Direct3D 8's
//! do: one with software or mixed vertex processing, or any of a card
//! that doesn't transform. There are no pixel shaders, no multiple
//! render targets and no instancing, which needs vs_3_0.
//!
//! Parts of this follow Wine 1.2.3's d3d9 (device.c, directx.c,
//! vertexdeclaration.c and others), which is under the GNU Lesser
//! General Public License 2.1 or later: Copyright (c) 2002-2004 Jason
//! Edmeades, Copyright (c) 2003-2004 Raphael Junqueira, Copyright (c)
//! 2005 Oliver Stieber, Copyright (c) 2006-2008 Stefan Dösinger,
//! Copyright (c) 2007 Henri Verbeet, and others.

/// The value of a `Result` whose error is an HRESULT, or the method
/// returns the error.
macro_rules! hr {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return Some(e),
        }
    };
}

mod decl;
mod device;
mod direct3d;
mod objects;
pub mod states;

use super::com::{self, Guid};
use super::d3d8::{
    self, copy as d8copy, device as d8device, direct3d as d8direct3d, draw as d8draw,
    resource as d8resource, shader as d8shader, states as d8states,
};
use super::stubs::{Api, Conv, Dll, Vtable};
use crate::cpu::Cpu;

pub use states::Nine;

pub static DLL: Dll = Dll {
    name: "D3D9.DLL",
    base: 0xBF42_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES,
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// A method: stdcall, not exported.
const fn method(name: &'static str, args: u8, handler: super::stubs::Handler) -> Api {
    stdcall(name, 0, args, handler)
}

/// The functions, the exports first on the ordinals of DirectX 9.0c's
/// D3D9.DLL. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall(
        "Direct3DShaderValidatorCreate9",
        1,
        0,
        shader_validator_create,
    ),
    stdcall("PSGPError", 2, 3, nothing),
    stdcall("PSGPSampleTexture", 3, 5, nothing),
    stdcall("D3DPERF_BeginEvent", 4, 2, perf_begin_event),
    stdcall("D3DPERF_EndEvent", 5, 0, perf_end_event),
    stdcall("D3DPERF_GetStatus", 6, 0, nothing),
    stdcall("D3DPERF_QueryRepeatFrame", 7, 0, nothing),
    stdcall("D3DPERF_SetMarker", 8, 2, nothing),
    stdcall("D3DPERF_SetOptions", 9, 1, nothing),
    stdcall("D3DPERF_SetRegion", 10, 2, nothing),
    stdcall("DebugSetLevel", 11, 0, nothing),
    stdcall("DebugSetMute", 12, 0, nothing),
    stdcall("Direct3DCreate9", 13, 1, direct3d::direct3d_create9),
    // IUnknown.
    method("D3D9_QueryInterface", 3, d3d8::query_interface),
    method("D3D9_AddRef", 1, d3d8::add_ref_method),
    method("D3D9_Release", 1, d3d8::release_method),
    // IDirect3D9.
    method(
        "IDirect3D9_RegisterSoftwareDevice",
        2,
        d8direct3d::register_software_device,
    ),
    method(
        "IDirect3D9_GetAdapterCount",
        1,
        d8direct3d::get_adapter_count,
    ),
    method(
        "IDirect3D9_GetAdapterIdentifier",
        4,
        direct3d::get_adapter_identifier,
    ),
    method(
        "IDirect3D9_GetAdapterModeCount",
        3,
        direct3d::get_adapter_mode_count,
    ),
    method(
        "IDirect3D9_EnumAdapterModes",
        5,
        direct3d::enum_adapter_modes,
    ),
    method(
        "IDirect3D9_GetAdapterDisplayMode",
        3,
        d8direct3d::get_adapter_display_mode,
    ),
    method("IDirect3D9_CheckDeviceType", 6, direct3d::check_device_type),
    method(
        "IDirect3D9_CheckDeviceFormat",
        7,
        direct3d::check_device_format,
    ),
    method(
        "IDirect3D9_CheckDeviceMultiSampleType",
        7,
        direct3d::check_multi_sample_type,
    ),
    method(
        "IDirect3D9_CheckDepthStencilMatch",
        6,
        d8direct3d::check_depth_stencil_match,
    ),
    method(
        "IDirect3D9_CheckDeviceFormatConversion",
        5,
        direct3d::check_format_conversion,
    ),
    method("IDirect3D9_GetDeviceCaps", 4, direct3d::get_device_caps),
    method(
        "IDirect3D9_GetAdapterMonitor",
        2,
        d8direct3d::get_adapter_monitor,
    ),
    method("IDirect3D9_CreateDevice", 7, direct3d::create_device),
    // IDirect3DDevice9.
    method(
        "Device9_TestCooperativeLevel",
        1,
        d8device::test_cooperative_level,
    ),
    method(
        "Device9_GetAvailableTextureMem",
        1,
        d8device::get_available_texture_mem,
    ),
    method(
        "Device9_EvictManagedResources",
        1,
        device::evict_managed_resources,
    ),
    method("Device9_GetDirect3D", 2, d8device::get_direct3d),
    method("Device9_GetDeviceCaps", 2, device::get_device_caps),
    method("Device9_GetDisplayMode", 3, device::get_display_mode),
    method(
        "Device9_GetCreationParameters",
        2,
        d8device::get_creation_parameters,
    ),
    method(
        "Device9_SetCursorProperties",
        4,
        d8device::set_cursor_properties,
    ),
    method(
        "Device9_SetCursorPosition",
        4,
        d8device::set_cursor_position,
    ),
    method("Device9_ShowCursor", 2, d8device::show_cursor),
    method(
        "Device9_CreateAdditionalSwapChain",
        3,
        d8device::create_additional_swap_chain,
    ),
    method("Device9_GetSwapChain", 3, device::get_swap_chain),
    method(
        "Device9_GetNumberOfSwapChains",
        1,
        device::get_number_of_swap_chains,
    ),
    method("Device9_Reset", 2, d8device::reset),
    method("Device9_Present", 5, d8device::present),
    method("Device9_GetBackBuffer", 5, device::get_back_buffer),
    method("Device9_GetRasterStatus", 3, device::get_raster_status),
    method("Device9_SetDialogBoxMode", 2, device::set_dialog_box_mode),
    method("Device9_SetGammaRamp", 4, device::set_gamma_ramp),
    method("Device9_GetGammaRamp", 3, device::get_gamma_ramp),
    method("Device9_CreateTexture", 9, device::create_texture),
    method(
        "Device9_CreateVolumeTexture",
        10,
        d8resource::create_volume_texture,
    ),
    method("Device9_CreateCubeTexture", 8, device::create_cube_texture),
    method(
        "Device9_CreateVertexBuffer",
        7,
        device::create_vertex_buffer,
    ),
    method("Device9_CreateIndexBuffer", 7, device::create_index_buffer),
    method(
        "Device9_CreateRenderTarget",
        9,
        device::create_render_target,
    ),
    method(
        "Device9_CreateDepthStencilSurface",
        9,
        device::create_depth_stencil,
    ),
    method("Device9_UpdateSurface", 5, device::update_surface),
    method("Device9_UpdateTexture", 3, d8copy::update_texture),
    method(
        "Device9_GetRenderTargetData",
        3,
        device::get_render_target_data,
    ),
    method(
        "Device9_GetFrontBufferData",
        3,
        device::get_front_buffer_data,
    ),
    method("Device9_StretchRect", 6, device::stretch_rect),
    method("Device9_ColorFill", 4, device::color_fill),
    method(
        "Device9_CreateOffscreenPlainSurface",
        7,
        device::create_offscreen_plain_surface,
    ),
    method("Device9_SetRenderTarget", 3, device::set_render_target),
    method("Device9_GetRenderTarget", 3, device::get_render_target),
    method(
        "Device9_SetDepthStencilSurface",
        2,
        device::set_depth_stencil_surface,
    ),
    method(
        "Device9_GetDepthStencilSurface",
        2,
        d8device::get_depth_stencil_surface,
    ),
    method("Device9_BeginScene", 1, d8device::begin_scene),
    method("Device9_EndScene", 1, d8device::end_scene),
    method("Device9_Clear", 7, device::clear),
    method("Device9_SetTransform", 3, d8states::set_transform),
    method("Device9_GetTransform", 3, d8states::get_transform),
    method("Device9_MultiplyTransform", 3, d8states::multiply_transform),
    method("Device9_SetViewport", 2, d8states::set_viewport),
    method("Device9_GetViewport", 2, d8states::get_viewport),
    method("Device9_SetMaterial", 2, d8states::set_material),
    method("Device9_GetMaterial", 2, d8states::get_material),
    method("Device9_SetLight", 3, d8states::set_light),
    method("Device9_GetLight", 3, d8states::get_light),
    method("Device9_LightEnable", 3, d8states::light_enable),
    method("Device9_GetLightEnable", 3, d8states::get_light_enable),
    method("Device9_SetClipPlane", 3, d8states::set_clip_plane),
    method("Device9_GetClipPlane", 3, d8states::get_clip_plane),
    method("Device9_SetRenderState", 3, d8states::set_render_state),
    method("Device9_GetRenderState", 3, d8states::get_render_state),
    method("Device9_CreateStateBlock", 3, objects::create_state_block),
    method("Device9_BeginStateBlock", 1, d8states::begin_state_block),
    method("Device9_EndStateBlock", 2, objects::end_state_block),
    method("Device9_SetClipStatus", 2, d8states::set_clip_status),
    method("Device9_GetClipStatus", 2, d8states::get_clip_status),
    method("Device9_GetTexture", 3, states::get_texture),
    method("Device9_SetTexture", 3, states::set_texture),
    method(
        "Device9_GetTextureStageState",
        4,
        states::get_texture_stage_state,
    ),
    method(
        "Device9_SetTextureStageState",
        4,
        states::set_texture_stage_state,
    ),
    method("Device9_GetSamplerState", 4, states::get_sampler_state),
    method("Device9_SetSamplerState", 4, states::set_sampler_state),
    method("Device9_ValidateDevice", 2, d8device::validate_device),
    method(
        "Device9_SetPaletteEntries",
        3,
        d8states::set_palette_entries,
    ),
    method(
        "Device9_GetPaletteEntries",
        3,
        d8states::get_palette_entries,
    ),
    method(
        "Device9_SetCurrentTexturePalette",
        2,
        d8states::set_current_texture_palette,
    ),
    method(
        "Device9_GetCurrentTexturePalette",
        2,
        d8states::get_current_texture_palette,
    ),
    method("Device9_SetScissorRect", 2, states::set_scissor_rect),
    method("Device9_GetScissorRect", 2, states::get_scissor_rect),
    method(
        "Device9_SetSoftwareVertexProcessing",
        2,
        states::set_software_vertex_processing,
    ),
    method(
        "Device9_GetSoftwareVertexProcessing",
        1,
        states::get_software_vertex_processing,
    ),
    method("Device9_SetNPatchMode", 2, states::set_npatch_mode),
    method("Device9_GetNPatchMode", 1, states::get_npatch_mode),
    method("Device9_DrawPrimitive", 4, device::draw_primitive),
    method(
        "Device9_DrawIndexedPrimitive",
        7,
        device::draw_indexed_primitive,
    ),
    method("Device9_DrawPrimitiveUP", 5, device::draw_primitive_up),
    method(
        "Device9_DrawIndexedPrimitiveUP",
        9,
        device::draw_indexed_primitive_up,
    ),
    method("Device9_ProcessVertices", 7, device::process_vertices),
    method(
        "Device9_CreateVertexDeclaration",
        3,
        decl::create_vertex_declaration,
    ),
    method(
        "Device9_SetVertexDeclaration",
        2,
        decl::set_vertex_declaration,
    ),
    method(
        "Device9_GetVertexDeclaration",
        2,
        decl::get_vertex_declaration,
    ),
    method("Device9_SetFVF", 2, decl::set_fvf),
    method("Device9_GetFVF", 2, decl::get_fvf),
    method(
        "Device9_CreateVertexShader",
        3,
        objects::create_vertex_shader,
    ),
    method("Device9_SetVertexShader", 2, objects::set_vertex_shader),
    method("Device9_GetVertexShader", 2, objects::get_vertex_shader),
    method(
        "Device9_SetVertexShaderConstantF",
        4,
        d8states::set_vertex_shader_constant,
    ),
    method(
        "Device9_GetVertexShaderConstantF",
        4,
        d8states::get_vertex_shader_constant,
    ),
    method(
        "Device9_SetVertexShaderConstantI",
        4,
        states::set_vs_constant_i,
    ),
    method(
        "Device9_GetVertexShaderConstantI",
        4,
        states::get_vs_constant_i,
    ),
    method(
        "Device9_SetVertexShaderConstantB",
        4,
        states::set_vs_constant_b,
    ),
    method(
        "Device9_GetVertexShaderConstantB",
        4,
        states::get_vs_constant_b,
    ),
    method("Device9_SetStreamSource", 5, states::set_stream_source),
    method("Device9_GetStreamSource", 5, states::get_stream_source),
    method(
        "Device9_SetStreamSourceFreq",
        3,
        states::set_stream_source_freq,
    ),
    method(
        "Device9_GetStreamSourceFreq",
        3,
        states::get_stream_source_freq,
    ),
    method("Device9_SetIndices", 2, states::set_indices),
    method("Device9_GetIndices", 2, states::get_indices),
    method("Device9_CreatePixelShader", 3, objects::create_pixel_shader),
    method("Device9_SetPixelShader", 2, objects::set_shader),
    method("Device9_GetPixelShader", 2, objects::get_shader),
    method(
        "Device9_SetPixelShaderConstantF",
        4,
        d8states::set_pixel_shader_constant,
    ),
    method(
        "Device9_GetPixelShaderConstantF",
        4,
        d8states::get_pixel_shader_constant,
    ),
    method(
        "Device9_SetPixelShaderConstantI",
        4,
        states::set_ps_constant_i,
    ),
    method(
        "Device9_GetPixelShaderConstantI",
        4,
        states::get_ps_constant_i,
    ),
    method(
        "Device9_SetPixelShaderConstantB",
        4,
        states::set_ps_constant_b,
    ),
    method(
        "Device9_GetPixelShaderConstantB",
        4,
        states::get_ps_constant_b,
    ),
    method("Device9_DrawRectPatch", 4, d8draw::draw_patch),
    method("Device9_DrawTriPatch", 4, d8draw::draw_patch),
    method("Device9_DeletePatch", 2, d8draw::delete_patch),
    method("Device9_CreateQuery", 3, objects::create_query),
    // IDirect3DSwapChain9.
    method("SwapChain9_Present", 6, objects::swap_chain_present),
    method(
        "SwapChain9_GetFrontBufferData",
        2,
        objects::swap_chain_get_front_buffer_data,
    ),
    method(
        "SwapChain9_GetBackBuffer",
        4,
        objects::swap_chain_get_back_buffer,
    ),
    method(
        "SwapChain9_GetRasterStatus",
        2,
        objects::swap_chain_get_raster_status,
    ),
    method(
        "SwapChain9_GetDisplayMode",
        2,
        objects::swap_chain_get_display_mode,
    ),
    method("SwapChain9_GetDevice", 2, d8resource::get_device),
    method(
        "SwapChain9_GetPresentParameters",
        2,
        objects::swap_chain_get_present_parameters,
    ),
    // IDirect3DResource9 and what is made of it.
    method("Resource9_GetDevice", 2, d8resource::get_device),
    method("Resource9_SetPrivateData", 5, d8resource::set_private_data),
    method("Resource9_GetPrivateData", 4, d8resource::get_private_data),
    method(
        "Resource9_FreePrivateData",
        2,
        d8resource::free_private_data,
    ),
    method("Resource9_SetPriority", 2, d8resource::set_priority),
    method("Resource9_GetPriority", 1, d8resource::get_priority),
    method("Resource9_PreLoad", 1, d8resource::preload),
    method("Resource9_GetType", 1, d8resource::get_type),
    method("Surface9_GetContainer", 3, d8resource::get_container),
    method("Surface9_GetDesc", 2, d8resource::surface_get_desc),
    method("Surface9_LockRect", 4, d8resource::surface_lock_rect),
    method("Surface9_UnlockRect", 1, d8resource::surface_unlock_rect),
    method("Surface9_GetDC", 2, objects::surface_get_dc),
    method("Surface9_ReleaseDC", 2, objects::surface_release_dc),
    method("BaseTexture9_SetLOD", 2, d8resource::set_lod),
    method("BaseTexture9_GetLOD", 1, d8resource::get_lod),
    method("BaseTexture9_GetLevelCount", 1, d8resource::get_level_count),
    method(
        "BaseTexture9_SetAutoGenFilterType",
        2,
        objects::set_auto_gen_filter_type,
    ),
    method(
        "BaseTexture9_GetAutoGenFilterType",
        1,
        objects::get_auto_gen_filter_type,
    ),
    method(
        "BaseTexture9_GenerateMipSubLevels",
        1,
        objects::generate_mip_sub_levels,
    ),
    method("Texture9_GetLevelDesc", 3, d8resource::get_level_desc),
    method("Texture9_GetSurfaceLevel", 3, d8resource::get_surface_level),
    method("Texture9_LockRect", 5, d8resource::texture_lock_rect),
    method("Texture9_UnlockRect", 2, d8resource::texture_unlock_rect),
    method("Texture9_AddDirtyRect", 2, d8resource::add_dirty_rect),
    method("CubeTexture9_GetLevelDesc", 3, d8resource::get_level_desc),
    method(
        "CubeTexture9_GetCubeMapSurface",
        4,
        d8resource::get_cube_map_surface,
    ),
    method("CubeTexture9_LockRect", 6, d8resource::cube_lock_rect),
    method("CubeTexture9_UnlockRect", 3, d8resource::cube_unlock_rect),
    method("CubeTexture9_AddDirtyRect", 3, d8resource::add_dirty_rect),
    method("Buffer9_Lock", 5, d8resource::buffer_lock),
    method("Buffer9_Unlock", 1, d8resource::buffer_unlock),
    method(
        "VertexBuffer9_GetDesc",
        2,
        d8resource::vertex_buffer_get_desc,
    ),
    method("IndexBuffer9_GetDesc", 2, d8resource::index_buffer_get_desc),
    // What only Direct3D 9 has.
    method("Object9_GetDevice", 2, d8resource::get_device),
    method("Declaration9_GetDeclaration", 3, decl::get_declaration),
    method("Query9_GetType", 1, objects::query_get_type),
    method("Query9_GetDataSize", 1, objects::query_get_data_size),
    method("Query9_Issue", 2, objects::query_issue),
    method("Query9_GetData", 4, objects::query_get_data),
    method("StateBlock9_Capture", 1, objects::state_block_capture),
    method("StateBlock9_Apply", 1, objects::state_block_apply),
    method("Shader9_GetFunction", 3, objects::shader_get_function),
    method("Validator9_QueryInterface", 3, validator_query_interface),
    method("Validator9_AddRef", 1, validator_add_ref),
    method("Validator9_Release", 1, validator_release),
    method("Validator9_Begin", 4, validator_ok),
    method("Validator9_Instruction", 5, validator_ok),
    method("Validator9_End", 1, validator_ok),
];

const IUNKNOWN: [&str; 3] = ["D3D9_QueryInterface", "D3D9_AddRef", "D3D9_Release"];

/// Lists of names one after the other, as one.
const fn concat<const A: usize, const B: usize, const N: usize>(
    a: [&'static str; A],
    b: [&'static str; B],
) -> [&'static str; N] {
    let mut out = [""; N];
    let mut i = 0;
    while i < A {
        out[i] = a[i];
        i += 1;
    }
    while i < A + B {
        out[i] = b[i - A];
        i += 1;
    }
    out
}

const DIRECT3D9: [&str; 17] = concat(
    IUNKNOWN,
    [
        "IDirect3D9_RegisterSoftwareDevice",
        "IDirect3D9_GetAdapterCount",
        "IDirect3D9_GetAdapterIdentifier",
        "IDirect3D9_GetAdapterModeCount",
        "IDirect3D9_EnumAdapterModes",
        "IDirect3D9_GetAdapterDisplayMode",
        "IDirect3D9_CheckDeviceType",
        "IDirect3D9_CheckDeviceFormat",
        "IDirect3D9_CheckDeviceMultiSampleType",
        "IDirect3D9_CheckDepthStencilMatch",
        "IDirect3D9_CheckDeviceFormatConversion",
        "IDirect3D9_GetDeviceCaps",
        "IDirect3D9_GetAdapterMonitor",
        "IDirect3D9_CreateDevice",
    ],
);

const DEVICE9: [&str; 119] = concat(
    IUNKNOWN,
    [
        "Device9_TestCooperativeLevel",
        "Device9_GetAvailableTextureMem",
        "Device9_EvictManagedResources",
        "Device9_GetDirect3D",
        "Device9_GetDeviceCaps",
        "Device9_GetDisplayMode",
        "Device9_GetCreationParameters",
        "Device9_SetCursorProperties",
        "Device9_SetCursorPosition",
        "Device9_ShowCursor",
        "Device9_CreateAdditionalSwapChain",
        "Device9_GetSwapChain",
        "Device9_GetNumberOfSwapChains",
        "Device9_Reset",
        "Device9_Present",
        "Device9_GetBackBuffer",
        "Device9_GetRasterStatus",
        "Device9_SetDialogBoxMode",
        "Device9_SetGammaRamp",
        "Device9_GetGammaRamp",
        "Device9_CreateTexture",
        "Device9_CreateVolumeTexture",
        "Device9_CreateCubeTexture",
        "Device9_CreateVertexBuffer",
        "Device9_CreateIndexBuffer",
        "Device9_CreateRenderTarget",
        "Device9_CreateDepthStencilSurface",
        "Device9_UpdateSurface",
        "Device9_UpdateTexture",
        "Device9_GetRenderTargetData",
        "Device9_GetFrontBufferData",
        "Device9_StretchRect",
        "Device9_ColorFill",
        "Device9_CreateOffscreenPlainSurface",
        "Device9_SetRenderTarget",
        "Device9_GetRenderTarget",
        "Device9_SetDepthStencilSurface",
        "Device9_GetDepthStencilSurface",
        "Device9_BeginScene",
        "Device9_EndScene",
        "Device9_Clear",
        "Device9_SetTransform",
        "Device9_GetTransform",
        "Device9_MultiplyTransform",
        "Device9_SetViewport",
        "Device9_GetViewport",
        "Device9_SetMaterial",
        "Device9_GetMaterial",
        "Device9_SetLight",
        "Device9_GetLight",
        "Device9_LightEnable",
        "Device9_GetLightEnable",
        "Device9_SetClipPlane",
        "Device9_GetClipPlane",
        "Device9_SetRenderState",
        "Device9_GetRenderState",
        "Device9_CreateStateBlock",
        "Device9_BeginStateBlock",
        "Device9_EndStateBlock",
        "Device9_SetClipStatus",
        "Device9_GetClipStatus",
        "Device9_GetTexture",
        "Device9_SetTexture",
        "Device9_GetTextureStageState",
        "Device9_SetTextureStageState",
        "Device9_GetSamplerState",
        "Device9_SetSamplerState",
        "Device9_ValidateDevice",
        "Device9_SetPaletteEntries",
        "Device9_GetPaletteEntries",
        "Device9_SetCurrentTexturePalette",
        "Device9_GetCurrentTexturePalette",
        "Device9_SetScissorRect",
        "Device9_GetScissorRect",
        "Device9_SetSoftwareVertexProcessing",
        "Device9_GetSoftwareVertexProcessing",
        "Device9_SetNPatchMode",
        "Device9_GetNPatchMode",
        "Device9_DrawPrimitive",
        "Device9_DrawIndexedPrimitive",
        "Device9_DrawPrimitiveUP",
        "Device9_DrawIndexedPrimitiveUP",
        "Device9_ProcessVertices",
        "Device9_CreateVertexDeclaration",
        "Device9_SetVertexDeclaration",
        "Device9_GetVertexDeclaration",
        "Device9_SetFVF",
        "Device9_GetFVF",
        "Device9_CreateVertexShader",
        "Device9_SetVertexShader",
        "Device9_GetVertexShader",
        "Device9_SetVertexShaderConstantF",
        "Device9_GetVertexShaderConstantF",
        "Device9_SetVertexShaderConstantI",
        "Device9_GetVertexShaderConstantI",
        "Device9_SetVertexShaderConstantB",
        "Device9_GetVertexShaderConstantB",
        "Device9_SetStreamSource",
        "Device9_GetStreamSource",
        "Device9_SetStreamSourceFreq",
        "Device9_GetStreamSourceFreq",
        "Device9_SetIndices",
        "Device9_GetIndices",
        "Device9_CreatePixelShader",
        "Device9_SetPixelShader",
        "Device9_GetPixelShader",
        "Device9_SetPixelShaderConstantF",
        "Device9_GetPixelShaderConstantF",
        "Device9_SetPixelShaderConstantI",
        "Device9_GetPixelShaderConstantI",
        "Device9_SetPixelShaderConstantB",
        "Device9_GetPixelShaderConstantB",
        "Device9_DrawRectPatch",
        "Device9_DrawTriPatch",
        "Device9_DeletePatch",
        "Device9_CreateQuery",
    ],
);

const SWAPCHAIN9: [&str; 10] = concat(
    IUNKNOWN,
    [
        "SwapChain9_Present",
        "SwapChain9_GetFrontBufferData",
        "SwapChain9_GetBackBuffer",
        "SwapChain9_GetRasterStatus",
        "SwapChain9_GetDisplayMode",
        "SwapChain9_GetDevice",
        "SwapChain9_GetPresentParameters",
    ],
);

const RESOURCE9: [&str; 11] = concat(
    IUNKNOWN,
    [
        "Resource9_GetDevice",
        "Resource9_SetPrivateData",
        "Resource9_GetPrivateData",
        "Resource9_FreePrivateData",
        "Resource9_SetPriority",
        "Resource9_GetPriority",
        "Resource9_PreLoad",
        "Resource9_GetType",
    ],
);

const SURFACE9: [&str; 17] = concat(
    RESOURCE9,
    [
        "Surface9_GetContainer",
        "Surface9_GetDesc",
        "Surface9_LockRect",
        "Surface9_UnlockRect",
        "Surface9_GetDC",
        "Surface9_ReleaseDC",
    ],
);

const BASETEXTURE9: [&str; 17] = concat(
    RESOURCE9,
    [
        "BaseTexture9_SetLOD",
        "BaseTexture9_GetLOD",
        "BaseTexture9_GetLevelCount",
        "BaseTexture9_SetAutoGenFilterType",
        "BaseTexture9_GetAutoGenFilterType",
        "BaseTexture9_GenerateMipSubLevels",
    ],
);

const TEXTURE9: [&str; 22] = concat(
    BASETEXTURE9,
    [
        "Texture9_GetLevelDesc",
        "Texture9_GetSurfaceLevel",
        "Texture9_LockRect",
        "Texture9_UnlockRect",
        "Texture9_AddDirtyRect",
    ],
);

const CUBETEXTURE9: [&str; 22] = concat(
    BASETEXTURE9,
    [
        "CubeTexture9_GetLevelDesc",
        "CubeTexture9_GetCubeMapSurface",
        "CubeTexture9_LockRect",
        "CubeTexture9_UnlockRect",
        "CubeTexture9_AddDirtyRect",
    ],
);

const VERTEXBUFFER9: [&str; 14] = concat(
    RESOURCE9,
    ["Buffer9_Lock", "Buffer9_Unlock", "VertexBuffer9_GetDesc"],
);

const INDEXBUFFER9: [&str; 14] = concat(
    RESOURCE9,
    ["Buffer9_Lock", "Buffer9_Unlock", "IndexBuffer9_GetDesc"],
);

const DECLARATION9: [&str; 5] = concat(
    IUNKNOWN,
    ["Object9_GetDevice", "Declaration9_GetDeclaration"],
);

const QUERY9: [&str; 8] = concat(
    IUNKNOWN,
    [
        "Object9_GetDevice",
        "Query9_GetType",
        "Query9_GetDataSize",
        "Query9_Issue",
        "Query9_GetData",
    ],
);

const STATEBLOCK9: [&str; 6] = concat(
    IUNKNOWN,
    [
        "Object9_GetDevice",
        "StateBlock9_Capture",
        "StateBlock9_Apply",
    ],
);

const SHADER9: [&str; 5] = concat(IUNKNOWN, ["Object9_GetDevice", "Shader9_GetFunction"]);
const VALIDATOR9: [&str; 6] = [
    "Validator9_QueryInterface",
    "Validator9_AddRef",
    "Validator9_Release",
    "Validator9_Begin",
    "Validator9_Instruction",
    "Validator9_End",
];

/// The vtables, by their places in this list: the first eight of the
/// kinds D3D8's have in the same places. Append only.
static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IDirect3D9",
        methods: &DIRECT3D9,
    },
    Vtable {
        name: "IDirect3DDevice9",
        methods: &DEVICE9,
    },
    Vtable {
        name: "IDirect3DSwapChain9",
        methods: &SWAPCHAIN9,
    },
    Vtable {
        name: "IDirect3DSurface9",
        methods: &SURFACE9,
    },
    Vtable {
        name: "IDirect3DTexture9",
        methods: &TEXTURE9,
    },
    Vtable {
        name: "IDirect3DVertexBuffer9",
        methods: &VERTEXBUFFER9,
    },
    Vtable {
        name: "IDirect3DIndexBuffer9",
        methods: &INDEXBUFFER9,
    },
    Vtable {
        name: "IDirect3DCubeTexture9",
        methods: &CUBETEXTURE9,
    },
    Vtable {
        name: "IDirect3DVertexDeclaration9",
        methods: &DECLARATION9,
    },
    Vtable {
        name: "IDirect3DQuery9",
        methods: &QUERY9,
    },
    Vtable {
        name: "IDirect3DStateBlock9",
        methods: &STATEBLOCK9,
    },
    Vtable {
        name: "IDirect3DVertexShader9",
        methods: &SHADER9,
    },
    Vtable {
        name: "IDirect3DPixelShader9",
        methods: &SHADER9,
    },
    Vtable {
        name: "IDirect3DShaderValidator9",
        methods: &VALIDATOR9,
    },
];

pub const V_DIRECT3D9: usize = d3d8::V_DIRECT3D8;
pub const V_DEVICE9: usize = d3d8::V_DEVICE8;
pub const V_SWAPCHAIN9: usize = d3d8::V_SWAPCHAIN8;
pub const V_SURFACE9: usize = d3d8::V_SURFACE8;
pub const V_TEXTURE9: usize = d3d8::V_TEXTURE8;
pub const V_VERTEXBUFFER9: usize = d3d8::V_VERTEXBUFFER8;
pub const V_INDEXBUFFER9: usize = d3d8::V_INDEXBUFFER8;
pub const V_CUBETEXTURE9: usize = d3d8::V_CUBETEXTURE8;
pub const V_DECLARATION9: usize = 8;
pub const V_QUERY9: usize = 9;
pub const V_STATEBLOCK9: usize = 10;
pub const V_VERTEXSHADER9: usize = 11;
pub const V_PIXELSHADER9: usize = 12;
const V_VALIDATOR9: usize = 13;

pub use d3d8::{D3D_OK, D3DERR_INVALIDCALL, D3DERR_NOTAVAILABLE};

/// D3DOK_NOAUTOGEN: the format is there, but mipmaps aren't made for it.
pub const D3DOK_NOAUTOGEN: u32 = 0x0876_086F;

pub fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("D3D9 is a built-in DLL")
}

// Interfaces.

const fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Guid {
    Guid::new(d1, d2, d3, d4)
}
pub const IID_DIRECT3D9: Guid = guid(
    0x81BD_CBCA,
    0x64D4,
    0x426D,
    [0xAE, 0x8D, 0xAD, 0x01, 0x47, 0xF4, 0x27, 0x5C],
);
pub const IID_DEVICE9: Guid = guid(
    0xD022_3B96,
    0xBF7A,
    0x43FD,
    [0x92, 0xBD, 0xA4, 0x3B, 0x0D, 0x82, 0xB9, 0xEB],
);
pub const IID_RESOURCE9: Guid = guid(
    0x05EE_C05D,
    0x8F7D,
    0x4362,
    [0xB9, 0x99, 0xD1, 0xBA, 0xF3, 0x57, 0xC7, 0x04],
);
pub const IID_VERTEXBUFFER9: Guid = guid(
    0xB64B_B1B5,
    0xFD70,
    0x4DF6,
    [0xBF, 0x91, 0x19, 0xD0, 0xA1, 0x24, 0x55, 0xE3],
);
pub const IID_SWAPCHAIN9: Guid = guid(
    0x7949_50F2,
    0xADFC,
    0x458A,
    [0x90, 0x5E, 0x10, 0xA1, 0x0B, 0x0B, 0x50, 0x3B],
);
pub const IID_SURFACE9: Guid = guid(
    0x0CFB_AF3A,
    0x9FF6,
    0x429A,
    [0x99, 0xB3, 0xA2, 0x79, 0x6A, 0xF8, 0xB8, 0x9B],
);
pub const IID_INDEXBUFFER9: Guid = guid(
    0x7C9D_D65E,
    0xD3F7,
    0x4529,
    [0xAC, 0xEE, 0x78, 0x58, 0x30, 0xAC, 0xDE, 0x35],
);
pub const IID_BASETEXTURE9: Guid = guid(
    0x580C_A87E,
    0x1D3C,
    0x4D54,
    [0x99, 0x1D, 0xB7, 0xD3, 0xE3, 0xC2, 0x98, 0xCE],
);
pub const IID_TEXTURE9: Guid = guid(
    0x85C3_1227,
    0x3DE5,
    0x4F00,
    [0x9B, 0x3A, 0xF1, 0x1A, 0xC3, 0x8C, 0x18, 0xB5],
);
pub const IID_CUBETEXTURE9: Guid = guid(
    0xFFF3_2F81,
    0xD953,
    0x473A,
    [0x92, 0x23, 0x93, 0xD6, 0x52, 0xAB, 0xA9, 0x3F],
);
pub const IID_DECLARATION9: Guid = guid(
    0xDD13_C59C,
    0x36FA,
    0x4098,
    [0xA8, 0xFB, 0xC7, 0xED, 0x39, 0xDC, 0x85, 0x46],
);
pub const IID_VERTEXSHADER9: Guid = guid(
    0xEFC5_557E,
    0x6265,
    0x4613,
    [0x8A, 0x94, 0x43, 0x85, 0x78, 0x89, 0xEB, 0x36],
);
pub const IID_PIXELSHADER9: Guid = guid(
    0x6D3B_DBDC,
    0x5B02,
    0x4415,
    [0xB8, 0x52, 0xCE, 0x5E, 0x8B, 0xCC, 0xB2, 0x89],
);
pub const IID_STATEBLOCK9: Guid = guid(
    0xB07C_4FE5,
    0x310D,
    0x4BA8,
    [0xA2, 0x3C, 0x4F, 0x0F, 0x20, 0x6F, 0x21, 0x8B],
);
pub const IID_QUERY9: Guid = guid(
    0xD977_1460,
    0xA695,
    0x4F26,
    [0xBB, 0xD3, 0x27, 0xB8, 0x40, 0xB5, 0x41, 0xCC],
);

/// Whether the interface `iid` is one an object of Direct3D 9's of the
/// kind of `vtable` has.
pub fn has_interface(vtable: usize, iid: &Guid) -> bool {
    if *iid == com::IID_IUNKNOWN {
        return true;
    }
    match vtable {
        V_DIRECT3D9 => *iid == IID_DIRECT3D9,
        V_DEVICE9 => *iid == IID_DEVICE9,
        V_SWAPCHAIN9 => *iid == IID_SWAPCHAIN9,
        V_SURFACE9 => *iid == IID_SURFACE9 || *iid == IID_RESOURCE9,
        V_TEXTURE9 => [IID_RESOURCE9, IID_BASETEXTURE9, IID_TEXTURE9].contains(iid),
        V_CUBETEXTURE9 => [IID_RESOURCE9, IID_BASETEXTURE9, IID_CUBETEXTURE9].contains(iid),
        V_VERTEXBUFFER9 => *iid == IID_RESOURCE9 || *iid == IID_VERTEXBUFFER9,
        V_INDEXBUFFER9 => *iid == IID_RESOURCE9 || *iid == IID_INDEXBUFFER9,
        V_DECLARATION9 => *iid == IID_DECLARATION9,
        V_QUERY9 => *iid == IID_QUERY9,
        V_STATEBLOCK9 => *iid == IID_STATEBLOCK9,
        V_VERTEXSHADER9 => *iid == IID_VERTEXSHADER9,
        V_PIXELSHADER9 => *iid == IID_PIXELSHADER9,
        _ => false,
    }
}

/// The object `id`, of a kind only Direct3D 9 has, went
/// (`d3d8::destroy`): its device forgets it, and a state block's block
/// goes with it.
pub fn destroyed(cpu: &mut Cpu, id: u32, o: &d3d8::Object) {
    if o.device == 0 {
        return;
    }
    d8device::forget(cpu, o.device, id);
    if o.vtable as usize == V_STATEBLOCK9
        && let Some(&handle) = o.extra.first()
        && let Some(d) = d8device::get(cpu, o.device)
        && let Some(slot) = d.blocks.get_mut(handle.wrapping_sub(1) as usize)
    {
        *slot = None;
    }
}

// The exported functions.

/// A function that does nothing and returns 0: D3DPERF_GetStatus says
/// no tool is watching, QueryRepeatFrame that no frame is to be drawn
/// again, and the rest are the debug runtime's or a tool's, which there
/// are none of.
fn nothing(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// Direct3DShaderValidatorCreate9(): an IDirect3DShaderValidator9,
/// with one reference, or NULL if the heap is full. D3DX asks for one
/// before it assembles or compiles a shader, and fails without it.
/// This one passes every shader, as Wine's does: the shaders the
/// device takes are checked when they are created.
fn shader_validator_create(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let Some(at) = com::new_interface(cpu, dll_index(), V_VALIDATOR9, 0, 4) else {
        return Some(0);
    };
    cpu.bus.guest_write_32(at + com::HEADER, 1);
    Some(at)
}

/// The validator `this`, if it is one: the address of its count.
fn validator_count(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let (vtable, _) = com::interface_of(cpu, dll_index(), this)?;
    (vtable == V_VALIDATOR9 && cpu.bus.guest_probe(this, 12, true)).then_some(this + com::HEADER)
}

/// QueryInterface(this, iid, out): IUnknown, which every COM object
/// gives, is the validator itself with another reference, as in Wine.
/// It gives no other interface: the SDK's headers don't declare
/// IDirect3DShaderValidator9, so programs have no IID to ask for it by.
fn validator_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(com::E_INVALIDARG);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(com::E_POINTER);
    }
    if Guid::read(cpu, iid) != Some(com::IID_IUNKNOWN) || validator_count(cpu, this).is_none() {
        return Some(com::E_NOINTERFACE);
    }
    validator_add_ref(cpu, &[this]);
    com::write_out(cpu, out, this);
    Some(com::S_OK)
}

/// AddRef(this): the new count.
fn validator_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = validator_count(cpu, args[0]) else {
        return Some(0);
    };
    let refs = cpu.bus.guest_read_32(at).wrapping_add(1);
    cpu.bus.guest_write_32(at, refs);
    Some(refs)
}

/// Release(this): the new count; the validator goes at 0.
fn validator_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = validator_count(cpu, args[0]) else {
        return Some(0);
    };
    let refs = cpu.bus.guest_read_32(at).saturating_sub(1);
    cpu.bus.guest_write_32(at, refs);
    if refs == 0 {
        com::free_interface(cpu, args[0]);
    }
    Some(refs)
}

/// Begin(this, callback, context, flags), Instruction(this, file, line,
/// tokens, count) and End(this): every shader passes.
fn validator_ok(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(D3D_OK)
}

/// D3DPERF_BeginEvent(color, name): the events begun and not ended
/// before it.
fn perf_begin_event(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let s = d3d8::state(cpu);
    let level = *s.perf_events;
    *s.perf_events = level.saturating_add(1);
    Some(level)
}

/// D3DPERF_EndEvent(): the events begun and not ended after it, or -1
/// when none was.
fn perf_end_event(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let s = d3d8::state(cpu);
    if *s.perf_events == 0 {
        return Some(u32::MAX);
    }
    *s.perf_events -= 1;
    Some(*s.perf_events)
}
