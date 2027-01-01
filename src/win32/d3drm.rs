//! D3DRM.DLL: Direct3D Retained Mode, which every DirectX up to 8 puts in
//! the system directory, Windows 98 SE's DirectX 6.1 among them. A game
//! that imports Direct3DRMCreate doesn't start without it, whether it
//! draws with Retained Mode or not: Warhammer: Dark Omen's CD release
//! imports it and draws with Direct3D's immediate mode.
//!
//! The DLL exports Direct3DRMCreate and the math helpers on vectors,
//! quaternions and colors, with the ordinals DirectX 3's and 5's
//! D3DRM.DLL give them (the same 21, in alphabetical order). The helpers
//! are written, and compute as Wine's d3drm does, in single precision.
//! Direct3DRMCreate supplies all three Retained Mode interfaces.
//! Frames support identity, lifetime, parent and scene queries.
//! A frame can hold lights and transfer them to another frame, and it
//! lists its children, visuals and lights.
//! Devices wrap immediate-mode interfaces, report target dimensions
//! and keep their own quality settings.
//! Viewports keep their geometry, camera, projection, clipping
//! distances and field, and transform points with them.
//! Other slots report missing calls through `super::not_written`.
//!
//! Wine's d3drm math.c is under the LGPL 2.1 or later: Copyright 2007 David
//! Adam, Copyright 2007 Vijay Kiran Kamuju.

pub(super) mod builder;
mod device;
mod frame;
mod light;
mod load;
mod material;
mod names;
mod pick;
pub(super) mod render;
pub(super) mod scene;
pub(super) mod visual;
pub(super) mod viewport;

use super::com::{self, CLASS_E_CLASSNOTAVAILABLE, E_NOTIMPL, E_OUTOFMEMORY, Guid};
use super::stubs::{Api, Conv, Dll, Var, Vtable};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "D3DRM.DLL",
    base: 0xBF4E_0000,
    apis: APIS,
    vars: VARS,
    init: Some(init),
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

/// A method: D3DRM's own code, not exported. `args` counts `this`.
const fn method(name: &'static str, args: u8, handler: super::stubs::Handler) -> Api {
    stdcall(name, 0, args, handler)
}

// The SDK layouts have different signatures at several shared slots.
macro_rules! missing {
    ($name:literal, $args:literal) => {
        method($name, $args, |cpu, _| {
            super::not_written(cpu, DLL.name, $name, E_NOTIMPL)
        })
    };
}

/// The functions, by D3DRM.DLL's ordinals, then the methods. Append only
/// (see `stubs`).
static APIS: &[Api] = &[
    stdcall("D3DRMColorGetAlpha", 1, 1, color_get_alpha),
    stdcall("D3DRMColorGetBlue", 2, 1, color_get_blue),
    stdcall("D3DRMColorGetGreen", 3, 1, color_get_green),
    stdcall("D3DRMColorGetRed", 4, 1, color_get_red),
    stdcall("D3DRMCreateColorRGB", 5, 3, create_color_rgb),
    stdcall("D3DRMCreateColorRGBA", 6, 4, create_color_rgba),
    stdcall("D3DRMMatrixFromQuaternion", 7, 2, matrix_from_quaternion),
    stdcall(
        "D3DRMQuaternionFromRotation",
        8,
        3,
        quaternion_from_rotation,
    ),
    stdcall("D3DRMQuaternionMultiply", 9, 3, quaternion_multiply),
    stdcall("D3DRMQuaternionSlerp", 10, 4, quaternion_slerp),
    stdcall("D3DRMVectorAdd", 11, 3, vector_add),
    stdcall("D3DRMVectorCrossProduct", 12, 3, vector_cross_product),
    stdcall("D3DRMVectorDotProduct", 13, 2, vector_dot_product),
    stdcall("D3DRMVectorModulus", 14, 1, vector_modulus),
    stdcall("D3DRMVectorNormalize", 15, 1, vector_normalize),
    stdcall("D3DRMVectorRandom", 16, 1, vector_random),
    stdcall("D3DRMVectorReflect", 17, 3, vector_reflect),
    stdcall("D3DRMVectorRotate", 18, 4, vector_rotate),
    stdcall("D3DRMVectorScale", 19, 3, vector_scale),
    stdcall("D3DRMVectorSubtract", 20, 3, vector_subtract),
    stdcall("Direct3DRMCreate", 21, 1, direct3drm_create),
    // IUnknown, of every interface.
    method("IUnknown_QueryInterface", 3, query_interface),
    method("IUnknown_AddRef", 1, add_ref),
    method("IUnknown_Release", 1, release),
    // IDirect3DRM.
    method("D3DRM_CreateObject", 5, rm_create_object),
    method("D3DRM_CreateFrame", 3, frame::create),
    method("D3DRM_CreateMesh", 2, visual::create_mesh),
    method("D3DRM_CreateMeshBuilder", 2, builder::create),
    method("D3DRM_CreateFace", 2, builder::face::create),
    method("D3DRM_CreateAnimation", 2, rm_create_animation),
    method("D3DRM_CreateAnimationSet", 2, rm_create_animation_set),
    method("D3DRM_CreateTexture", 3, visual::create_texture),
    method("D3DRM_CreateLight", 4, light::create),
    method("D3DRM_CreateLightRGB", 6, light::create),
    method("D3DRM_CreateMaterial", 3, material::create),
    method("D3DRM_CreateDevice", 4, rm_create_device),
    method(
        "D3DRM_CreateDeviceFromSurface",
        5,
        device::from_surface,
    ),
    method("D3DRM_CreateDeviceFromD3D", 4, device::create),
    method(
        "D3DRM_CreateDeviceFromClipper",
        6,
        rm_create_device_from_clipper,
    ),
    method(
        "D3DRM_CreateTextureFromSurface",
        3,
        visual::create_from_surface,
    ),
    method("D3DRM_CreateShadow", 10, rm_create_shadow),
    method("D3DRM_CreateViewport", 8, viewport::create),
    method("D3DRM_CreateWrap", 17, rm_create_wrap),
    method("D3DRM_CreateUserVisual", 4, visual::create_user),
    method("D3DRM_LoadTexture", 3, load::texture),
    method(
        "D3DRM_LoadTextureFromResource",
        3,
        rm_load_texture_from_resource,
    ),
    method("D3DRM_SetSearchPath", 2, rm_set_search_path),
    method("D3DRM_AddSearchPath", 2, rm_add_search_path),
    method("D3DRM_GetSearchPath", 3, rm_get_search_path),
    method(
        "D3DRM_SetDefaultTextureColors",
        2,
        rm_set_default_texture_colors,
    ),
    method(
        "D3DRM_SetDefaultTextureShades",
        2,
        rm_set_default_texture_shades,
    ),
    method("D3DRM_GetDevices", 2, scene::devices),
    method("D3DRM_GetNamedObject", 3, rm_get_named_object),
    method("D3DRM_EnumerateObjects", 3, rm_enumerate_objects),
    method("D3DRM_Load", 11, rm_load),
    method("D3DRM_Tick", 2, render::tick),
    method("D3DRM2_LoadTextureFromResource", 5, rm2_load_texture_from_resource),
    method("D3DRM2_CreateProgressiveMesh", 2, rm2_create_progressive_mesh),
    method("D3DRM3_RegisterClient", 3, rm3_register_client),
    method("D3DRM3_UnregisterClient", 2, rm3_unregister_client),
    method("D3DRM3_CreateClippedVisual", 3, rm3_create_clipped_visual),
    method("D3DRM3_SetOptions", 2, rm3_set_options),
    method("D3DRM3_GetOptions", 2, rm3_get_options),
    method(
        "D3DRM3_CreateDeviceFromSurface",
        6,
        device::from_surface,
    ),
    method("Frame_QueryInterface", 3, frame::query),
    method("Frame_AddRef", 1, frame::add),
    method("Frame_Release", 1, |cpu, args| {
        let left = frame::release(cpu, args)?;
        visual::settle(cpu, left)
    }),
    missing!("Frame_Clone", 4),
    missing!("Frame_AddDestroyCallback", 3),
    missing!("Frame_DeleteDestroyCallback", 3),
    method("Frame_SetAppData", 2, scene::set_app_data),
    method("Frame_GetAppData", 1, scene::app_data),
    method("Frame_SetName", 2, names::set),
    method("Frame_GetName", 3, names::get),
    method("Frame_GetClassName", 3, names::class),
    method("Frame_AddChild", 2, frame::add_child),
    method("Frame_AddLight", 2, light::attach),
    missing!("Frame_AddMoveCallback", 3),
    method("Frame_AddTransform", 3, frame::transform::add),
    method("Frame_AddTranslation", 5, frame::place::add_translation),
    method("Frame_AddScale", 5, frame::place::add_scale),
    method("Frame_AddRotation", 6, frame::place::add_rotation),
    method("Frame_AddVisual", 2, scene::add_visual),
    method("Frame_GetChildren", 2, scene::list::<{ scene::FRAMES }>),
    method("Frame_GetColor", 1, scene::color),
    method("Frame_GetLights", 2, scene::list::<{ scene::LIGHTS }>),
    method("Frame_GetMaterialMode", 1, scene::material_mode),
    method("Frame_GetParent", 2, frame::parent),
    method("Frame_GetPosition", 3, frame::transform::position),
    method("Frame_GetRotation", 4, frame::place::rotation_of),
    method("Frame_GetScene", 2, frame::scene),
    method("Frame_GetSortMode", 1, scene::sort),
    method("Frame_GetTexture", 2, visual::frame_texture),
    method("Frame_GetTransform", 2, frame::transform::get),
    method("Frame_GetVelocity", 4, frame::place::velocity),
    method("Frame_GetOrientation", 4, frame::place::orientation),
    method("Frame_GetVisuals", 2, scene::list::<{ scene::VISUALS }>),
    missing!("Frame_GetTextureTopology", 3),
    method("Frame_InverseTransform", 3, frame::transform::point::<true>),
    missing!("Frame_Load", 6),
    method("Frame_LookAt", 4, frame::place::look_at),
    method("Frame_Move", 2, frame::place::step),
    method("Frame_DeleteChild", 2, |cpu, args| {
        let result = frame::delete_child(cpu, args)?;
        visual::settle(cpu, result)
    }),
    method("Frame_DeleteLight", 2, light::detach),
    missing!("Frame_DeleteMoveCallback", 3),
    method("Frame_DeleteVisual", 2, |cpu, args| {
        let result = scene::delete_visual(cpu, args)?;
        visual::settle(cpu, result)
    }),
    method("Frame_GetSceneBackground", 1, scene::background),
    missing!("Frame_GetSceneBackgroundDepth", 2),
    method("Frame_GetSceneFogColor", 1, scene::fog_color),
    method("Frame_GetSceneFogEnable", 1, scene::fog_enable),
    method("Frame_GetSceneFogMode", 1, scene::fog_mode),
    method("Frame_GetSceneFogParams", 4, scene::fog_params),
    method("Frame_SetSceneBackground", 2, scene::set_background),
    method("Frame_SetSceneBackgroundRGB", 4, scene::set_background_rgb),
    missing!("Frame_SetSceneBackgroundDepth", 2),
    method(
        "Frame_SetSceneBackgroundImage",
        2,
        visual::set_frame_texture::<1>,
    ),
    method("Frame_SetSceneFogEnable", 2, scene::set_fog_enable),
    method("Frame_SetSceneFogColor", 2, scene::set_fog_color),
    method("Frame_SetSceneFogMode", 2, scene::set_fog_mode),
    method("Frame_SetSceneFogParams", 4, scene::set_fog_params),
    method("Frame_SetColor", 2, scene::set_color),
    method("Frame_SetColorRGB", 4, scene::set_color_rgb),
    method("Frame_GetZbufferMode", 1, scene::depth),
    method("Frame_SetMaterialMode", 2, scene::set_material_mode),
    method("Frame_SetOrientation", 8, frame::place::set_orientation),
    method("Frame_SetPosition", 5, frame::place::set_position),
    method("Frame_SetRotation", 6, frame::place::set_rotation),
    method("Frame_SetSortMode", 2, scene::set_sort),
    method("Frame_SetTexture", 2, visual::set_frame_texture::<0>),
    missing!("Frame_SetTextureTopology", 3),
    method("Frame_SetVelocity", 6, frame::place::set_velocity),
    method("Frame_SetZbufferMode", 2, scene::set_depth),
    method("Frame_Transform", 3, frame::transform::point::<false>),
    missing!("Frame_AddMoveCallback2", 4),
    missing!("Frame_GetBox", 2),
    missing!("Frame_GetBoxEnable", 1),
    missing!("Frame_GetAxes", 3),
    missing!("Frame_GetMaterial", 2),
    missing!("Frame_GetInheritAxes", 1),
    missing!("Frame_GetHierarchyBox", 2),
    missing!("Frame_SetBox", 2),
    missing!("Frame_SetBoxEnable", 2),
    missing!("Frame_SetAxes", 7),
    missing!("Frame_SetInheritAxes", 2),
    missing!("Frame_SetMaterial", 2),
    method("Frame_SetQuaternion", 3, frame::place::set_quaternion),
    missing!("Frame_RayPick", 5),
    missing!("Frame_Save", 4),
    missing!("Frame3_AddMoveCallback", 4),
    method("Frame3_GetTransform", 3, frame::transform::get),
    method("Frame3_GetVisuals", 3, scene::visuals3),
    method("Frame3_TransformVectors", 5, frame::place::points::<false>),
    method("Frame3_InverseTransformVectors", 5, frame::place::points::<true>),
    missing!("Frame3_SetTraversalOptions", 2),
    missing!("Frame3_GetTraversalOptions", 2),
    method("Frame3_SetSceneFogMethod", 2, scene::set_fog_method),
    method("Frame3_GetSceneFogMethod", 2, scene::fog_method),
    missing!("Frame3_SetMaterialOverride", 2),
    missing!("Frame3_GetMaterialOverride", 2),
    missing!("Object2_AddDestroyCallback", 3),
    missing!("Object2_Clone", 4),
    missing!("Object2_DeleteDestroyCallback", 3),
    missing!("Object2_GetClientData", 3),
    missing!("Object2_GetDirect3DRM", 2),
    method("Object2_GetName", 3, names::get),
    missing!("Object2_SetClientData", 4),
    method("Object2_SetName", 2, names::set),
    missing!("Object2_GetAge", 3),
    method("Device_QueryInterface", 3, device::query),
    method("Device_AddRef", 1, device::add),
    method("Device_Release", 1, viewport::release),
    missing!("Device_Clone", 4),
    method("Device_AddDestroyCallback", 3, viewport::register),
    method("Device_DeleteDestroyCallback", 3, viewport::unregister),
    missing!("Device_SetAppData", 2),
    missing!("Device_GetAppData", 1),
    method("Device_SetName", 2, names::set),
    method("Device_GetName", 3, names::get),
    method("Device_GetClassName", 3, names::class),
    missing!("Device_Init", 3),
    missing!("Device_InitFromD3D", 3),
    missing!("Device_InitFromClipper", 5),
    // What a program draws is on the device's target already.
    method("Device_Update", 1, |cpu, args| {
        Some(device::base(cpu, args[0]).map_or(D3DRMERR_BADVALUE, |_| 0))
    }),
    missing!("Device_AddUpdateCallback", 3),
    missing!("Device_DeleteUpdateCallback", 3),
    method("Device_SetBufferCount", 2, device::set_buffers),
    method("Device_GetBufferCount", 1, device::buffers),
    method("Device_SetDither", 2, device::set_dither),
    method("Device_SetShades", 2, device::set_shades),
    method("Device_SetQuality", 2, device::set_quality),
    method("Device_SetTextureQuality", 2, device::set_texture_quality),
    method("Device_GetViewports", 2, scene::viewports),
    method("Device_GetDither", 1, device::dither),
    method("Device_GetShades", 1, device::shades),
    method("Device_GetHeight", 1, device::height),
    method("Device_GetWidth", 1, device::width),
    method("Device_GetTrianglesDrawn", 1, device::triangles),
    missing!("Device_GetWireframeOptions", 1),
    method("Device_GetQuality", 1, device::quality),
    method("Device_GetColorModel", 1, device::color_model),
    method("Device_GetTextureQuality", 1, device::texture_quality),
    method("Device_GetDirect3DDevice", 2, device::get),
    missing!("Device_InitFromD3D2", 3),
    missing!("Device_InitFromSurface", 4),
    method("Device_SetRenderMode", 2, device::set_render_mode),
    method("Device_GetRenderMode", 1, device::render_mode),
    method("Device_GetDirect3DDevice2", 2, device::get2),
    missing!("Device_FindPreferredTextureFormat", 4),
    missing!("Device_RenderStateChange", 4),
    missing!("Device_LightStateChange", 4),
    missing!("Device_GetStateChangeOptions", 4),
    missing!("Device_SetStateChangeOptions", 4),
    missing!("Device_HandlePaint", 2),
    missing!("Device_HandleActivate", 2),
    missing!("Device3_InitFromSurface", 5),
    method("Viewport_QueryInterface", 3, viewport::query),
    method("Viewport_AddRef", 1, viewport::add),
    method("Viewport_Release", 1, viewport::release),
    missing!("Viewport_Clone", 4),
    method("Viewport_AddDestroyCallback", 3, viewport::register),
    method("Viewport_DeleteDestroyCallback", 3, viewport::unregister),
    method("Viewport_SetAppData", 2, viewport::set_app_data),
    method("Viewport_GetAppData", 1, viewport::app_data),
    method("Viewport_SetName", 2, names::set),
    method("Viewport_GetName", 3, names::get),
    method("Viewport_GetClassName", 3, names::class),
    missing!("Viewport_Init", 7),
    method("Viewport_Clear", 1, render::clear),
    method("Viewport_Render", 2, render::render),
    method("Viewport_SetFront", 2, viewport::set_distance::<0>),
    method("Viewport_SetBack", 2, viewport::set_distance::<1>),
    method("Viewport_SetField", 2, viewport::set_distance::<2>),
    method("Viewport_SetUniformScaling", 2, viewport::set_uniform),
    method("Viewport_SetCamera", 2, viewport::set_camera),
    method("Viewport_SetProjection", 2, viewport::set_projection),
    method("Viewport_Transform", 3, viewport::transform),
    method("Viewport_InverseTransform", 3, viewport::inverse_transform),
    method("Viewport_Configure", 5, viewport::configure),
    // It marks a part of the target to update with the next frame, which
    // nothing here keeps track of.
    method("Viewport_ForceUpdate", 5, viewport::force_update),
    missing!("Viewport_SetPlane", 5),
    method("Viewport_GetCamera", 2, viewport::camera),
    method("Viewport_GetDevice", 2, viewport::device),
    missing!("Viewport_GetPlane", 5),
    method("Viewport_Pick", 4, pick::pick),
    method("Viewport_GetUniformScaling", 1, viewport::uniform),
    method("Viewport_GetX", 1, viewport::x),
    method("Viewport_GetY", 1, viewport::y),
    method("Viewport_GetWidth", 1, viewport::width),
    method("Viewport_GetHeight", 1, viewport::height),
    method("Viewport_GetField", 1, viewport::distance::<2>),
    method("Viewport_GetBack", 1, viewport::distance::<1>),
    method("Viewport_GetFront", 1, viewport::distance::<0>),
    method("Viewport_GetProjection", 1, viewport::projection),
    method("Viewport_GetDirect3DViewport", 2, viewport::immediate),
    missing!("Viewport_TransformVectors", 4),
    missing!("Viewport_InverseTransformVectors", 4),
    method("Viewport2_Clear", 2, render::clear),
    method("Light_QueryInterface", 3, light::query),
    method("Light_AddRef", 1, light::add),
    method("Light_Release", 1, light::release),
    missing!("Light_Clone", 4),
    missing!("Light_AddDestroyCallback", 3),
    missing!("Light_DeleteDestroyCallback", 3),
    missing!("Light_SetAppData", 2),
    missing!("Light_GetAppData", 1),
    method("Light_SetName", 2, names::set),
    method("Light_GetName", 3, names::get),
    method("Light_GetClassName", 3, names::class),
    method("Light_SetType", 2, light::set_kind),
    method("Light_SetColor", 2, light::set_color),
    method("Light_SetColorRGB", 4, light::set_color),
    method("Light_SetRange", 2, light::set_reach::<0>),
    method("Light_SetUmbra", 2, light::set_cone::<0>),
    method("Light_SetPenumbra", 2, light::set_cone::<1>),
    method("Light_SetConstantAttenuation", 2, light::set_reach::<1>),
    method("Light_SetLinearAttenuation", 2, light::set_reach::<2>),
    method("Light_SetQuadraticAttenuation", 2, light::set_reach::<3>),
    method("Light_GetRange", 1, light::reach_value::<0>),
    method("Light_GetUmbra", 1, light::angle::<0>),
    method("Light_GetPenumbra", 1, light::angle::<1>),
    method("Light_GetConstantAttenuation", 1, light::reach_value::<1>),
    method("Light_GetLinearAttenuation", 1, light::reach_value::<2>),
    method("Light_GetQuadraticAttenuation", 1, light::reach_value::<3>),
    method("Light_GetColor", 1, light::color),
    method("Light_GetType", 1, light::kind),
    missing!("Light_SetEnableFrame", 2),
    missing!("Light_GetEnableFrame", 2),
    // IDirect3DRMFrameArray, VisualArray and LightArray. On Windows 98 SE
    // their QueryInterface faults, so no program gets anything from it.
    method("Array_QueryInterface", 3, |_, _| Some(E_NOTIMPL)),
    method("Array_AddRef", 1, scene::array_add),
    method("Array_Release", 1, |cpu, args| {
        let left = scene::array_release(cpu, args)?;
        visual::settle(cpu, left)
    }),
    method("Array_GetSize", 1, scene::array_size),
    method("Array_GetElement", 3, scene::array_element),
    // Meshes and textures.
    method("Mesh_QueryInterface", 3, visual::query),
    method("Mesh_AddRef", 1, visual::add_ref),
    method("Mesh_Release", 1, visual::release),
    method("Mesh_Clone", 4, visual::clone_mesh),
    method("Mesh_AddDestroyCallback", 3, visual::add_callback),
    method("Mesh_DeleteDestroyCallback", 3, visual::delete_callback),
    method("Mesh_SetAppData", 2, visual::set_app_data),
    method("Mesh_GetAppData", 1, visual::app_data),
    method("Mesh_SetName", 2, names::set),
    method("Mesh_GetName", 3, names::get),
    method("Mesh_GetClassName", 3, names::class),
    method("Mesh_Scale", 4, visual::scale),
    method("Mesh_Translate", 4, visual::translate),
    method("Mesh_GetBox", 2, visual::mesh_box),
    method("Mesh_AddGroup", 6, visual::add_group),
    method("Mesh_SetVertices", 5, visual::set_vertices),
    method("Mesh_SetGroupColor", 3, visual::set_group_color),
    method("Mesh_SetGroupColorRGB", 5, visual::set_group_color_rgb),
    method("Mesh_SetGroupMapping", 3, visual::set_group_mapping),
    method("Mesh_SetGroupQuality", 3, visual::set_group_quality),
    method("Mesh_SetGroupMaterial", 3, material::set_group),
    method("Mesh_SetGroupTexture", 3, visual::set_group_texture),
    method("Mesh_GetGroupCount", 1, visual::group_count),
    method("Mesh_GetGroup", 7, visual::group),
    method("Mesh_GetVertices", 5, visual::vertices),
    method("Mesh_GetGroupColor", 2, visual::group_color),
    method("Mesh_GetGroupMapping", 2, visual::group_mapping),
    method("Mesh_GetGroupQuality", 2, visual::group_quality),
    method("Mesh_GetGroupMaterial", 3, material::of_group),
    method("Mesh_GetGroupTexture", 3, visual::group_texture),
    method("Texture_QueryInterface", 3, visual::query),
    method("Texture_AddRef", 1, visual::add_ref),
    method("Texture_Release", 1, visual::release),
    missing!("Texture_Clone", 4),
    method("Texture_AddDestroyCallback", 3, visual::add_callback),
    method("Texture_DeleteDestroyCallback", 3, visual::delete_callback),
    method("Texture_SetAppData", 2, visual::set_app_data),
    method("Texture_GetAppData", 1, visual::app_data),
    method("Texture_SetName", 2, names::set),
    method("Texture_GetName", 3, names::get),
    method("Texture_GetClassName", 3, names::class),
    missing!("Texture_InitFromFile", 2),
    missing!("Texture_InitFromSurface", 2),
    missing!("Texture_InitFromResource", 2),
    method("Texture_Changed", 3, visual::changed),
    method("Texture_SetColors", 2, visual::set_colors),
    method("Texture_SetShades", 2, visual::set_shades),
    method("Texture_SetDecalSize", 3, visual::set_decal_size),
    method("Texture_SetDecalOrigin", 3, visual::set_decal_origin),
    method("Texture_SetDecalScale", 2, visual::set_decal_scale),
    method("Texture_SetDecalTransparency", 2, visual::set_transparency),
    method("Texture_SetDecalTransparentColor", 2, visual::set_transparent_color),
    method("Texture_GetDecalSize", 3, visual::decal_size),
    method("Texture_GetDecalOrigin", 3, visual::decal_origin),
    method("Texture_GetImage", 1, visual::image),
    method("Texture_GetShades", 1, visual::shades),
    method("Texture_GetColors", 1, visual::colors),
    method("Texture_GetDecalScale", 1, visual::decal_scale),
    method("Texture_GetDecalTransparency", 1, visual::transparency),
    method("Texture_GetDecalTransparentColor", 1, visual::transparent_color),
    missing!("Texture_InitFromImage", 2),
    missing!("Texture_InitFromResource2", 4),
    missing!("Texture_GenerateMIPMap", 2),
    method("Texture3_Changed", 4, visual::changed3),
    method("Texture3_GetSurface", 3, visual::given_surface),
    missing!("Texture3_SetCacheOptions", 3),
    missing!("Texture3_GetCacheOptions", 3),
    missing!("Texture3_SetDownsampleCallback", 3),
    missing!("Texture3_SetValidationCallback", 3),
    // Materials.
    method("Material_QueryInterface", 3, visual::query),
    method("Material_AddRef", 1, visual::add_ref),
    method("Material_Release", 1, visual::release),
    missing!("Material_Clone", 4),
    method("Material_AddDestroyCallback", 3, visual::add_callback),
    method("Material_DeleteDestroyCallback", 3, visual::delete_callback),
    method("Material_SetAppData", 2, visual::set_app_data),
    method("Material_GetAppData", 1, visual::app_data),
    method("Material_SetName", 2, names::set),
    method("Material_GetName", 3, names::get),
    method("Material_GetClassName", 3, names::class),
    method("Material_SetPower", 2, material::set_power),
    method("Material_SetSpecular", 4, material::set::<{ material::SPECULAR }>),
    method("Material_SetEmissive", 4, material::set::<{ material::EMISSIVE }>),
    method("Material_GetPower", 1, material::power),
    method("Material_GetSpecular", 4, material::get::<{ material::SPECULAR }>),
    method("Material_GetEmissive", 4, material::get::<{ material::EMISSIVE }>),
    method("Material2_GetAmbient", 4, material::get::<{ material::AMBIENT }>),
    method("Material2_SetAmbient", 4, material::set::<{ material::AMBIENT }>),
    // IDirect3DRMPickedArray.
    missing!("Picked_QueryInterface", 3),
    method("Picked_AddRef", 1, pick::add_ref),
    method("Picked_Release", 1, pick::release),
    method("Picked_GetSize", 1, pick::size),
    method("Picked_GetPick", 5, pick::get),
    // IDirect3DRMMeshBuilder, its later versions' own and Texture3's.
    method("MeshBuilder_QueryInterface", 3, visual::query),
    method("MeshBuilder_AddRef", 1, visual::add_ref),
    method("MeshBuilder_Release", 1, visual::release),
    missing!("MeshBuilder_Clone", 4),
    method("MeshBuilder_AddDestroyCallback", 3, visual::add_callback),
    method("MeshBuilder_DeleteDestroyCallback", 3, visual::delete_callback),
    method("MeshBuilder_SetAppData", 2, visual::set_app_data),
    method("MeshBuilder_GetAppData", 1, visual::app_data),
    method("MeshBuilder_SetName", 2, names::set),
    method("MeshBuilder_GetName", 3, names::get),
    method("MeshBuilder_GetClassName", 3, names::class),
    method("MeshBuilder_Load", 6, builder::load),
    missing!("MeshBuilder_Save", 4),
    method("MeshBuilder_Scale", 4, builder::scale),
    method("MeshBuilder_Translate", 4, builder::translate),
    method("MeshBuilder_SetColorSource", 2, builder::set_source),
    method("MeshBuilder_GetBox", 2, builder::bounds),
    method("MeshBuilder_GenerateNormals", 1, builder::renew),
    method("MeshBuilder_GetColorSource", 1, builder::source),
    method("MeshBuilder_AddMesh", 2, builder::add_mesh),
    method("MeshBuilder_AddMeshBuilder", 2, builder::add_builder),
    missing!("MeshBuilder_AddFrame", 2),
    method("MeshBuilder_AddFace", 2, builder::face::add),
    method("MeshBuilder_AddFaces", 7, builder::add_faces),
    method("MeshBuilder_ReserveSpace", 4, builder::reserve),
    method("MeshBuilder_SetColorRGB", 4, builder::set_color),
    method("MeshBuilder_SetColor", 2, builder::set_color),
    method("MeshBuilder_SetTexture", 2, builder::set_held::<false>),
    method("MeshBuilder_SetMaterial", 2, builder::set_held::<true>),
    method("MeshBuilder_SetTextureTopology", 3, builder::set_topology),
    method("MeshBuilder_SetQuality", 2, builder::set_quality),
    method("MeshBuilder_SetPerspective", 2, builder::set_perspective),
    method("MeshBuilder_SetVertex", 5, builder::set_point),
    method("MeshBuilder_SetNormal", 5, builder::set_normal),
    method("MeshBuilder_SetTextureCoordinates", 4, builder::set_coordinates),
    method("MeshBuilder_SetVertexColor", 3, builder::set_point_color),
    method("MeshBuilder_SetVertexColorRGB", 5, builder::set_point_color),
    method("MeshBuilder_GetFaces", 2, builder::face::list),
    method("MeshBuilder_GetVertices", 7, builder::geometry),
    method("MeshBuilder_GetTextureCoordinates", 4, builder::coordinates),
    method("MeshBuilder_AddVertex", 4, builder::add_one::<false>),
    method("MeshBuilder_AddNormal", 4, builder::add_one::<true>),
    method("MeshBuilder_CreateFace", 2, builder::face::create_in),
    method("MeshBuilder_GetQuality", 1, builder::quality),
    method("MeshBuilder_GetPerspective", 1, builder::perspective),
    method("MeshBuilder_GetFaceCount", 1, builder::face_count),
    method("MeshBuilder_GetVertexCount", 1, builder::point_count),
    method("MeshBuilder_GetVertexColor", 2, builder::point_color),
    method("MeshBuilder_CreateMesh", 2, builder::create_mesh),
    method("MeshBuilder_GenerateNormals2", 3, builder::generate_normals),
    method("MeshBuilder_GetFace", 3, builder::face::one),
    method("MeshBuilder3_GenerateNormals", 3, builder::generate_normals),
    method("MeshBuilder3_AddMeshBuilder", 3, builder::add_builder),
    method("MeshBuilder3_GetGeometry", 7, builder::geometry),
    missing!("MeshBuilder3_GetVertex", 3),
    missing!("MeshBuilder3_GetNormal", 3),
    missing!("MeshBuilder3_DeleteVertices", 3),
    missing!("MeshBuilder3_DeleteNormals", 3),
    missing!("MeshBuilder3_DeleteFace", 2),
    method("MeshBuilder3_Empty", 2, builder::empty),
    missing!("MeshBuilder3_Optimize", 2),
    missing!("MeshBuilder3_AddFacesIndexed", 5),
    missing!("MeshBuilder3_CreateSubMesh", 2),
    missing!("MeshBuilder3_GetParentMesh", 3),
    missing!("MeshBuilder3_GetSubMeshes", 3),
    missing!("MeshBuilder3_DeleteSubMesh", 2),
    missing!("MeshBuilder3_Enable", 2),
    missing!("MeshBuilder3_GetEnable", 2),
    missing!("MeshBuilder3_AddTriangles", 5),
    missing!("MeshBuilder3_SetVertices", 4),
    missing!("MeshBuilder3_GetVertices", 4),
    missing!("MeshBuilder3_SetNormals", 4),
    missing!("MeshBuilder3_GetNormals", 4),
    method("MeshBuilder3_GetNormalCount", 1, builder::normal_count),
    method("UserVisual_QueryInterface", 3, visual::query),
    method("UserVisual_AddRef", 1, visual::add_ref),
    method("UserVisual_Release", 1, visual::release),
    missing!("UserVisual_Clone", 4),
    method("UserVisual_AddDestroyCallback", 3, visual::add_callback),
    method("UserVisual_DeleteDestroyCallback", 3, visual::delete_callback),
    method("UserVisual_SetAppData", 2, visual::set_app_data),
    method("UserVisual_GetAppData", 1, visual::app_data),
    method("UserVisual_SetName", 2, names::set),
    method("UserVisual_GetName", 3, names::get),
    method("UserVisual_GetClassName", 3, names::class),
    // CreateUserVisual did it already.
    method("UserVisual_Init", 3, |_, _| Some(D3DRMERR_BADVALUE)),
    method("Face_QueryInterface", 3, visual::query),
    method("Face_AddRef", 1, visual::add_ref),
    method("Face_Release", 1, visual::release),
    missing!("Face_Clone", 4),
    method("Face_AddDestroyCallback", 3, visual::add_callback),
    method("Face_DeleteDestroyCallback", 3, visual::delete_callback),
    method("Face_SetAppData", 2, visual::set_app_data),
    method("Face_GetAppData", 1, visual::app_data),
    method("Face_SetName", 2, names::set),
    method("Face_GetName", 3, names::get),
    method("Face_GetClassName", 3, names::class),
    method("Face_AddVertex", 4, builder::face::add_vertex),
    method("Face_AddVertexAndNormalIndexed", 3, builder::face::add_indexed),
    method("Face_SetColorRGB", 4, builder::face::set_color),
    method("Face_SetColor", 2, builder::face::set_color),
    method("Face_SetTexture", 2, builder::face::set_held::<false>),
    method("Face_SetTextureCoordinates", 4, builder::face::set_coordinates),
    method("Face_SetMaterial", 2, builder::face::set_held::<true>),
    method("Face_SetTextureTopology", 3, builder::face::set_topology),
    method("Face_GetVertex", 4, builder::face::vertex),
    method("Face_GetVertices", 4, builder::face::vertices),
    method("Face_GetTextureCoordinates", 4, builder::face::coordinates),
    method("Face_GetTextureTopology", 3, builder::face::topology),
    method("Face_GetNormal", 2, builder::face::normal),
    method("Face_GetTexture", 2, builder::face::held::<false>),
    method("Face_GetMaterial", 2, builder::face::held::<true>),
    method("Face_GetVertexCount", 1, builder::face::vertex_count),
    method("Face_GetVertexIndex", 2, builder::face::vertex_index),
    method("Face_GetTextureCoordinateIndex", 2, builder::face::vertex_index),
    method("Face_GetColor", 1, builder::face::color),
];

/// The vtables, in `VTABLES` order.
const VT_D3DRM: usize = 0;

const VT_D3DRM2: usize = 1;
const VT_D3DRM3: usize = 2;

// DirectX 7 SDK d3drmobj.h: Frame2 extends Frame, whereas Frame3
// changes signatures and removes two texture topology methods.
const FRAME2_METHODS: &[&str] = &[
    "Frame_QueryInterface",
    "Frame_AddRef",
    "Frame_Release",
    "Frame_Clone",
    "Frame_AddDestroyCallback",
    "Frame_DeleteDestroyCallback",
    "Frame_SetAppData",
    "Frame_GetAppData",
    "Frame_SetName",
    "Frame_GetName",
    "Frame_GetClassName",
    "Frame_AddChild",
    "Frame_AddLight",
    "Frame_AddMoveCallback",
    "Frame_AddTransform",
    "Frame_AddTranslation",
    "Frame_AddScale",
    "Frame_AddRotation",
    "Frame_AddVisual",
    "Frame_GetChildren",
    "Frame_GetColor",
    "Frame_GetLights",
    "Frame_GetMaterialMode",
    "Frame_GetParent",
    "Frame_GetPosition",
    "Frame_GetRotation",
    "Frame_GetScene",
    "Frame_GetSortMode",
    "Frame_GetTexture",
    "Frame_GetTransform",
    "Frame_GetVelocity",
    "Frame_GetOrientation",
    "Frame_GetVisuals",
    "Frame_GetTextureTopology",
    "Frame_InverseTransform",
    "Frame_Load",
    "Frame_LookAt",
    "Frame_Move",
    "Frame_DeleteChild",
    "Frame_DeleteLight",
    "Frame_DeleteMoveCallback",
    "Frame_DeleteVisual",
    "Frame_GetSceneBackground",
    "Frame_GetSceneBackgroundDepth",
    "Frame_GetSceneFogColor",
    "Frame_GetSceneFogEnable",
    "Frame_GetSceneFogMode",
    "Frame_GetSceneFogParams",
    "Frame_SetSceneBackground",
    "Frame_SetSceneBackgroundRGB",
    "Frame_SetSceneBackgroundDepth",
    "Frame_SetSceneBackgroundImage",
    "Frame_SetSceneFogEnable",
    "Frame_SetSceneFogColor",
    "Frame_SetSceneFogMode",
    "Frame_SetSceneFogParams",
    "Frame_SetColor",
    "Frame_SetColorRGB",
    "Frame_GetZbufferMode",
    "Frame_SetMaterialMode",
    "Frame_SetOrientation",
    "Frame_SetPosition",
    "Frame_SetRotation",
    "Frame_SetSortMode",
    "Frame_SetTexture",
    "Frame_SetTextureTopology",
    "Frame_SetVelocity",
    "Frame_SetZbufferMode",
    "Frame_Transform",
    "Frame_AddMoveCallback2",
    "Frame_GetBox",
    "Frame_GetBoxEnable",
    "Frame_GetAxes",
    "Frame_GetMaterial",
    "Frame_GetInheritAxes",
    "Frame_GetHierarchyBox",
    "Frame_SetBox",
    "Frame_SetBoxEnable",
    "Frame_SetAxes",
    "Frame_SetInheritAxes",
    "Frame_SetMaterial",
    "Frame_SetQuaternion",
    "Frame_RayPick",
    "Frame_Save",
];

// The third interface adds a flags argument to InitFromSurface.
const fn device_methods(v3: bool) -> [&'static str; 44] {
    [
        "Device_QueryInterface",
        "Device_AddRef",
        "Device_Release",
        "Device_Clone",
        "Device_AddDestroyCallback",
        "Device_DeleteDestroyCallback",
        "Device_SetAppData",
        "Device_GetAppData",
        "Device_SetName",
        "Device_GetName",
        "Device_GetClassName",
        "Device_Init",
        "Device_InitFromD3D",
        "Device_InitFromClipper",
        "Device_Update",
        "Device_AddUpdateCallback",
        "Device_DeleteUpdateCallback",
        "Device_SetBufferCount",
        "Device_GetBufferCount",
        "Device_SetDither",
        "Device_SetShades",
        "Device_SetQuality",
        "Device_SetTextureQuality",
        "Device_GetViewports",
        "Device_GetDither",
        "Device_GetShades",
        "Device_GetHeight",
        "Device_GetWidth",
        "Device_GetTrianglesDrawn",
        "Device_GetWireframeOptions",
        "Device_GetQuality",
        "Device_GetColorModel",
        "Device_GetTextureQuality",
        "Device_GetDirect3DDevice",
        "Device_InitFromD3D2",
        if v3 {
            "Device3_InitFromSurface"
        } else {
            "Device_InitFromSurface"
        },
        "Device_SetRenderMode",
        "Device_GetRenderMode",
        "Device_GetDirect3DDevice2",
        "Device_FindPreferredTextureFormat",
        "Device_RenderStateChange",
        "Device_LightStateChange",
        "Device_GetStateChangeOptions",
        "Device_SetStateChangeOptions",
    ]
}

// DirectX 7 d3drmobj.h. Viewport2 adds flags to Clear and appends
// the two vector methods.
const fn viewport_methods<const N: usize>() -> [&'static str; N] {
    let names = [
        "Viewport_QueryInterface",
        "Viewport_AddRef",
        "Viewport_Release",
        "Viewport_Clone",
        "Viewport_AddDestroyCallback",
        "Viewport_DeleteDestroyCallback",
        "Viewport_SetAppData",
        "Viewport_GetAppData",
        "Viewport_SetName",
        "Viewport_GetName",
        "Viewport_GetClassName",
        "Viewport_Init",
        "Viewport_Clear",
        "Viewport_Render",
        "Viewport_SetFront",
        "Viewport_SetBack",
        "Viewport_SetField",
        "Viewport_SetUniformScaling",
        "Viewport_SetCamera",
        "Viewport_SetProjection",
        "Viewport_Transform",
        "Viewport_InverseTransform",
        "Viewport_Configure",
        "Viewport_ForceUpdate",
        "Viewport_SetPlane",
        "Viewport_GetCamera",
        "Viewport_GetDevice",
        "Viewport_GetPlane",
        "Viewport_Pick",
        "Viewport_GetUniformScaling",
        "Viewport_GetX",
        "Viewport_GetY",
        "Viewport_GetWidth",
        "Viewport_GetHeight",
        "Viewport_GetField",
        "Viewport_GetBack",
        "Viewport_GetFront",
        "Viewport_GetProjection",
        "Viewport_GetDirect3DViewport",
        "Viewport_TransformVectors",
        "Viewport_InverseTransformVectors",
    ];
    let mut result = [""; N];
    let mut i = 0;
    while i < N {
        result[i] = names[i];
        i += 1;
    }
    if N == 41 {
        result[12] = "Viewport2_Clear";
    }
    result
}

static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IDirect3DRM",
        methods: &methods::<35>(),
    },
    Vtable {
        name: "IDirect3DRM2",
        methods: &methods::<36>(),
    },
    Vtable {
        name: "IDirect3DRM3",
        methods: &methods::<41>(),
    },
    Vtable {
        name: "IDirect3DRMFrame",
        methods: FRAME2_METHODS.split_at(69).0,
    },
    Vtable {
        name: "IDirect3DRMFrame2",
        methods: FRAME2_METHODS,
    },
    Vtable {
        name: "IDirect3DRMFrame3",
        methods: &[
            "Frame_QueryInterface",
            "Frame_AddRef",
            "Frame_Release",
            "Frame_Clone",
            "Frame_AddDestroyCallback",
            "Frame_DeleteDestroyCallback",
            "Frame_SetAppData",
            "Frame_GetAppData",
            "Frame_SetName",
            "Frame_GetName",
            "Frame_GetClassName",
            "Frame_AddChild",
            "Frame_AddLight",
            "Frame3_AddMoveCallback",
            "Frame_AddTransform",
            "Frame_AddTranslation",
            "Frame_AddScale",
            "Frame_AddRotation",
            "Frame_AddVisual",
            "Frame_GetChildren",
            "Frame_GetColor",
            "Frame_GetLights",
            "Frame_GetMaterialMode",
            "Frame_GetParent",
            "Frame_GetPosition",
            "Frame_GetRotation",
            "Frame_GetScene",
            "Frame_GetSortMode",
            "Frame_GetTexture",
            "Frame3_GetTransform",
            "Frame_GetVelocity",
            "Frame_GetOrientation",
            "Frame3_GetVisuals",
            "Frame_InverseTransform",
            "Frame_Load",
            "Frame_LookAt",
            "Frame_Move",
            "Frame_DeleteChild",
            "Frame_DeleteLight",
            "Frame_DeleteMoveCallback",
            "Frame_DeleteVisual",
            "Frame_GetSceneBackground",
            "Frame_GetSceneBackgroundDepth",
            "Frame_GetSceneFogColor",
            "Frame_GetSceneFogEnable",
            "Frame_GetSceneFogMode",
            "Frame_GetSceneFogParams",
            "Frame_SetSceneBackground",
            "Frame_SetSceneBackgroundRGB",
            "Frame_SetSceneBackgroundDepth",
            "Frame_SetSceneBackgroundImage",
            "Frame_SetSceneFogEnable",
            "Frame_SetSceneFogColor",
            "Frame_SetSceneFogMode",
            "Frame_SetSceneFogParams",
            "Frame_SetColor",
            "Frame_SetColorRGB",
            "Frame_GetZbufferMode",
            "Frame_SetMaterialMode",
            "Frame_SetOrientation",
            "Frame_SetPosition",
            "Frame_SetRotation",
            "Frame_SetSortMode",
            "Frame_SetTexture",
            "Frame_SetVelocity",
            "Frame_SetZbufferMode",
            "Frame_Transform",
            "Frame_GetBox",
            "Frame_GetBoxEnable",
            "Frame_GetAxes",
            "Frame_GetMaterial",
            "Frame_GetInheritAxes",
            "Frame_GetHierarchyBox",
            "Frame_SetBox",
            "Frame_SetBoxEnable",
            "Frame_SetAxes",
            "Frame_SetInheritAxes",
            "Frame_SetMaterial",
            "Frame_SetQuaternion",
            "Frame_RayPick",
            "Frame_Save",
            "Frame3_TransformVectors",
            "Frame3_InverseTransformVectors",
            "Frame3_SetTraversalOptions",
            "Frame3_GetTraversalOptions",
            "Frame3_SetSceneFogMethod",
            "Frame3_GetSceneFogMethod",
            "Frame3_SetMaterialOverride",
            "Frame3_GetMaterialOverride",
        ],
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: &[
            "Frame_QueryInterface",
            "Frame_AddRef",
            "Frame_Release",
            "Object2_AddDestroyCallback",
            "Object2_Clone",
            "Object2_DeleteDestroyCallback",
            "Object2_GetClientData",
            "Object2_GetDirect3DRM",
            "Object2_GetName",
            "Object2_SetClientData",
            "Object2_SetName",
            "Object2_GetAge",
        ],
    },
    Vtable {
        name: "IUnknown",
        methods: &[
            "Frame_QueryInterface",
            "Frame_AddRef",
            "Frame_Release",
        ],
    },
    Vtable {
        name: "IDirect3DRMDevice",
        methods: device_methods(false).split_at(34).0,
    },
    Vtable {
        name: "IDirect3DRMDevice2",
        methods: device_methods(false).split_at(39).0,
    },
    Vtable {
        name: "IDirect3DRMDevice3",
        methods: &device_methods(true),
    },
    Vtable {
        name: "DeviceObject2",
        methods: &[
            "Device_QueryInterface",
            "Device_AddRef",
            "Device_Release",
            "Object2_AddDestroyCallback",
            "Object2_Clone",
            "Object2_DeleteDestroyCallback",
            "Object2_GetClientData",
            "Object2_GetDirect3DRM",
            "Object2_GetName",
            "Object2_SetClientData",
            "Object2_SetName",
            "Object2_GetAge",
        ],
    },
    Vtable {
        name: "IDirect3DRMWinDevice",
        methods: &[
            "Device_QueryInterface",
            "Device_AddRef",
            "Device_Release",
            "Device_Clone",
            "Device_AddDestroyCallback",
            "Device_DeleteDestroyCallback",
            "Device_SetAppData",
            "Device_GetAppData",
            "Device_SetName",
            "Device_GetName",
            "Device_GetClassName",
            "Device_HandlePaint",
            "Device_HandleActivate",
        ],
    },
    Vtable {
        name: "DeviceUnknown",
        methods: &[
            "Device_QueryInterface",
            "Device_AddRef",
            "Device_Release",
        ],
    },
    Vtable {
        name: "IDirect3DRMViewport",
        methods: &viewport_methods::<39>(),
    },
    Vtable {
        name: "IDirect3DRMViewport2",
        methods: &viewport_methods::<41>(),
    },
    Vtable {
        name: "ViewportObject2",
        methods: &[
            "Viewport_QueryInterface",
            "Viewport_AddRef",
            "Viewport_Release",
            "Object2_AddDestroyCallback",
            "Object2_Clone",
            "Object2_DeleteDestroyCallback",
            "Object2_GetClientData",
            "Object2_GetDirect3DRM",
            "Object2_GetName",
            "Object2_SetClientData",
            "Object2_SetName",
            "Object2_GetAge",
        ],
    },
    Vtable {
        name: "ViewportUnknown",
        methods: &[
            "Viewport_QueryInterface",
            "Viewport_AddRef",
            "Viewport_Release",
        ],
    },
    Vtable {
        name: "IDirect3DRMLight",
        methods: &[
            "Light_QueryInterface",
            "Light_AddRef",
            "Light_Release",
            "Light_Clone",
            "Light_AddDestroyCallback",
            "Light_DeleteDestroyCallback",
            "Light_SetAppData",
            "Light_GetAppData",
            "Light_SetName",
            "Light_GetName",
            "Light_GetClassName",
            "Light_SetType",
            "Light_SetColor",
            "Light_SetColorRGB",
            "Light_SetRange",
            "Light_SetUmbra",
            "Light_SetPenumbra",
            "Light_SetConstantAttenuation",
            "Light_SetLinearAttenuation",
            "Light_SetQuadraticAttenuation",
            "Light_GetRange",
            "Light_GetUmbra",
            "Light_GetPenumbra",
            "Light_GetConstantAttenuation",
            "Light_GetLinearAttenuation",
            "Light_GetQuadraticAttenuation",
            "Light_GetColor",
            "Light_GetType",
            "Light_SetEnableFrame",
            "Light_GetEnableFrame",
        ],
    },
    Vtable {
        name: "LightObject2",
        methods: &[
            "Light_QueryInterface",
            "Light_AddRef",
            "Light_Release",
            "Object2_AddDestroyCallback",
            "Object2_Clone",
            "Object2_DeleteDestroyCallback",
            "Object2_GetClientData",
            "Object2_GetDirect3DRM",
            "Object2_GetName",
            "Object2_SetClientData",
            "Object2_SetName",
            "Object2_GetAge",
        ],
    },
    Vtable {
        name: "LightUnknown",
        methods: &[
            "Light_QueryInterface",
            "Light_AddRef",
            "Light_Release",
        ],
    },
    Vtable {
        name: "IDirect3DRMFrameArray",
        methods: ARRAY_METHODS,
    },
    Vtable {
        name: "IDirect3DRMVisualArray",
        methods: ARRAY_METHODS,
    },
    Vtable {
        name: "IDirect3DRMLightArray",
        methods: ARRAY_METHODS,
    },
    Vtable {
        name: "IDirect3DRMMesh",
        methods: MESH_METHODS,
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: MESH_OBJECT2,
    },
    Vtable {
        name: "IUnknown",
        methods: MESH_OBJECT2.split_at(3).0,
    },
    Vtable {
        name: "IDirect3DRMTexture",
        methods: TEXTURE_METHODS.split_at(30).0,
    },
    Vtable {
        name: "IDirect3DRMTexture2",
        methods: TEXTURE_METHODS,
    },
    Vtable {
        name: "IDirect3DRMTexture3",
        methods: TEXTURE3_METHODS,
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: TEXTURE_OBJECT2,
    },
    Vtable {
        name: "IUnknown",
        methods: TEXTURE_OBJECT2.split_at(3).0,
    },
    Vtable {
        name: "IDirect3DRMMaterial",
        methods: MATERIAL_METHODS.split_at(17).0,
    },
    Vtable {
        name: "IDirect3DRMMaterial2",
        methods: MATERIAL_METHODS,
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: MATERIAL_OBJECT2,
    },
    Vtable {
        name: "IUnknown",
        methods: MATERIAL_OBJECT2.split_at(3).0,
    },
    Vtable {
        name: "IDirect3DRMDeviceArray",
        methods: ARRAY_METHODS,
    },
    Vtable {
        name: "IDirect3DRMViewportArray",
        methods: ARRAY_METHODS,
    },
    Vtable {
        name: "IDirect3DRMPickedArray",
        methods: PICKED_METHODS,
    },
    Vtable {
        name: "IDirect3DRMMeshBuilder",
        methods: BUILDER_METHODS.split_at(49).0,
    },
    Vtable {
        name: "IDirect3DRMMeshBuilder2",
        methods: BUILDER_METHODS,
    },
    Vtable {
        name: "IDirect3DRMMeshBuilder3",
        methods: BUILDER3_METHODS,
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: BUILDER_OBJECT2,
    },
    Vtable {
        name: "IUnknown",
        methods: BUILDER_OBJECT2.split_at(3).0,
    },
    Vtable {
        name: "IDirect3DRMUserVisual",
        methods: USER_METHODS,
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: USER_OBJECT2,
    },
    Vtable {
        name: "IUnknown",
        methods: USER_OBJECT2.split_at(3).0,
    },
    Vtable {
        name: "IDirect3DRMFace",
        methods: FACE_METHODS,
    },
    Vtable {
        name: "IDirect3DRMFace2",
        methods: FACE_METHODS,
    },
    Vtable {
        name: "IDirect3DRMObject2",
        methods: FACE_OBJECT2,
    },
    Vtable {
        name: "IUnknown",
        methods: FACE_OBJECT2.split_at(3).0,
    },
    Vtable {
        name: "IDirect3DRMFaceArray",
        methods: ARRAY_METHODS,
    },
];

const USER_METHODS: &[&str] = &[
    "UserVisual_QueryInterface",
    "UserVisual_AddRef",
    "UserVisual_Release",
    "UserVisual_Clone",
    "UserVisual_AddDestroyCallback",
    "UserVisual_DeleteDestroyCallback",
    "UserVisual_SetAppData",
    "UserVisual_GetAppData",
    "UserVisual_SetName",
    "UserVisual_GetName",
    "UserVisual_GetClassName",
    "UserVisual_Init",
];

const USER_OBJECT2: &[&str] = &[
    "UserVisual_QueryInterface",
    "UserVisual_AddRef",
    "UserVisual_Release",
    "Object2_AddDestroyCallback",
    "Object2_Clone",
    "Object2_DeleteDestroyCallback",
    "Object2_GetClientData",
    "Object2_GetDirect3DRM",
    "Object2_GetName",
    "Object2_SetClientData",
    "Object2_SetName",
    "Object2_GetAge",
];

const FACE_METHODS: &[&str] = &[
    "Face_QueryInterface",
    "Face_AddRef",
    "Face_Release",
    "Face_Clone",
    "Face_AddDestroyCallback",
    "Face_DeleteDestroyCallback",
    "Face_SetAppData",
    "Face_GetAppData",
    "Face_SetName",
    "Face_GetName",
    "Face_GetClassName",
    "Face_AddVertex",
    "Face_AddVertexAndNormalIndexed",
    "Face_SetColorRGB",
    "Face_SetColor",
    "Face_SetTexture",
    "Face_SetTextureCoordinates",
    "Face_SetMaterial",
    "Face_SetTextureTopology",
    "Face_GetVertex",
    "Face_GetVertices",
    "Face_GetTextureCoordinates",
    "Face_GetTextureTopology",
    "Face_GetNormal",
    "Face_GetTexture",
    "Face_GetMaterial",
    "Face_GetVertexCount",
    "Face_GetVertexIndex",
    "Face_GetTextureCoordinateIndex",
    "Face_GetColor",
];

const FACE_OBJECT2: &[&str] = &[
    "Face_QueryInterface",
    "Face_AddRef",
    "Face_Release",
    "Object2_AddDestroyCallback",
    "Object2_Clone",
    "Object2_DeleteDestroyCallback",
    "Object2_GetClientData",
    "Object2_GetDirect3DRM",
    "Object2_GetName",
    "Object2_SetClientData",
    "Object2_SetName",
    "Object2_GetAge",
];

const MATERIAL_METHODS: &[&str] = &[
    "Material_QueryInterface",
    "Material_AddRef",
    "Material_Release",
    "Material_Clone",
    "Material_AddDestroyCallback",
    "Material_DeleteDestroyCallback",
    "Material_SetAppData",
    "Material_GetAppData",
    "Material_SetName",
    "Material_GetName",
    "Material_GetClassName",
    "Material_SetPower",
    "Material_SetSpecular",
    "Material_SetEmissive",
    "Material_GetPower",
    "Material_GetSpecular",
    "Material_GetEmissive",
    "Material2_GetAmbient",
    "Material2_SetAmbient",
];

const MATERIAL_OBJECT2: &[&str] = &[
    "Material_QueryInterface",
    "Material_AddRef",
    "Material_Release",
    "Object2_AddDestroyCallback",
    "Object2_Clone",
    "Object2_DeleteDestroyCallback",
    "Object2_GetClientData",
    "Object2_GetDirect3DRM",
    "Object2_GetName",
    "Object2_SetClientData",
    "Object2_SetName",
    "Object2_GetAge",
];

/// The first interface lacks the last two.
const BUILDER_METHODS: &[&str] = &[
    "MeshBuilder_QueryInterface",
    "MeshBuilder_AddRef",
    "MeshBuilder_Release",
    "MeshBuilder_Clone",
    "MeshBuilder_AddDestroyCallback",
    "MeshBuilder_DeleteDestroyCallback",
    "MeshBuilder_SetAppData",
    "MeshBuilder_GetAppData",
    "MeshBuilder_SetName",
    "MeshBuilder_GetName",
    "MeshBuilder_GetClassName",
    "MeshBuilder_Load",
    "MeshBuilder_Save",
    "MeshBuilder_Scale",
    "MeshBuilder_Translate",
    "MeshBuilder_SetColorSource",
    "MeshBuilder_GetBox",
    "MeshBuilder_GenerateNormals",
    "MeshBuilder_GetColorSource",
    "MeshBuilder_AddMesh",
    "MeshBuilder_AddMeshBuilder",
    "MeshBuilder_AddFrame",
    "MeshBuilder_AddFace",
    "MeshBuilder_AddFaces",
    "MeshBuilder_ReserveSpace",
    "MeshBuilder_SetColorRGB",
    "MeshBuilder_SetColor",
    "MeshBuilder_SetTexture",
    "MeshBuilder_SetMaterial",
    "MeshBuilder_SetTextureTopology",
    "MeshBuilder_SetQuality",
    "MeshBuilder_SetPerspective",
    "MeshBuilder_SetVertex",
    "MeshBuilder_SetNormal",
    "MeshBuilder_SetTextureCoordinates",
    "MeshBuilder_SetVertexColor",
    "MeshBuilder_SetVertexColorRGB",
    "MeshBuilder_GetFaces",
    "MeshBuilder_GetVertices",
    "MeshBuilder_GetTextureCoordinates",
    "MeshBuilder_AddVertex",
    "MeshBuilder_AddNormal",
    "MeshBuilder_CreateFace",
    "MeshBuilder_GetQuality",
    "MeshBuilder_GetPerspective",
    "MeshBuilder_GetFaceCount",
    "MeshBuilder_GetVertexCount",
    "MeshBuilder_GetVertexColor",
    "MeshBuilder_CreateMesh",
    "MeshBuilder_GenerateNormals2",
    "MeshBuilder_GetFace",
];

const BUILDER3_METHODS: &[&str] = &[
    "MeshBuilder_QueryInterface",
    "MeshBuilder_AddRef",
    "MeshBuilder_Release",
    "MeshBuilder_Clone",
    "MeshBuilder_AddDestroyCallback",
    "MeshBuilder_DeleteDestroyCallback",
    "MeshBuilder_SetAppData",
    "MeshBuilder_GetAppData",
    "MeshBuilder_SetName",
    "MeshBuilder_GetName",
    "MeshBuilder_GetClassName",
    "MeshBuilder_Load",
    "MeshBuilder_Save",
    "MeshBuilder_Scale",
    "MeshBuilder_Translate",
    "MeshBuilder_SetColorSource",
    "MeshBuilder_GetBox",
    "MeshBuilder3_GenerateNormals",
    "MeshBuilder_GetColorSource",
    "MeshBuilder_AddMesh",
    "MeshBuilder3_AddMeshBuilder",
    "MeshBuilder_AddFrame",
    "MeshBuilder_AddFace",
    "MeshBuilder_AddFaces",
    "MeshBuilder_ReserveSpace",
    "MeshBuilder_SetColorRGB",
    "MeshBuilder_SetColor",
    "MeshBuilder_SetTexture",
    "MeshBuilder_SetMaterial",
    "MeshBuilder_SetTextureTopology",
    "MeshBuilder_SetQuality",
    "MeshBuilder_SetPerspective",
    "MeshBuilder_SetVertex",
    "MeshBuilder_SetNormal",
    "MeshBuilder_SetTextureCoordinates",
    "MeshBuilder_SetVertexColor",
    "MeshBuilder_SetVertexColorRGB",
    "MeshBuilder_GetFaces",
    "MeshBuilder3_GetGeometry",
    "MeshBuilder_GetTextureCoordinates",
    "MeshBuilder_AddVertex",
    "MeshBuilder_AddNormal",
    "MeshBuilder_CreateFace",
    "MeshBuilder_GetQuality",
    "MeshBuilder_GetPerspective",
    "MeshBuilder_GetFaceCount",
    "MeshBuilder_GetVertexCount",
    "MeshBuilder_GetVertexColor",
    "MeshBuilder_CreateMesh",
    "MeshBuilder_GetFace",
    "MeshBuilder3_GetVertex",
    "MeshBuilder3_GetNormal",
    "MeshBuilder3_DeleteVertices",
    "MeshBuilder3_DeleteNormals",
    "MeshBuilder3_DeleteFace",
    "MeshBuilder3_Empty",
    "MeshBuilder3_Optimize",
    "MeshBuilder3_AddFacesIndexed",
    "MeshBuilder3_CreateSubMesh",
    "MeshBuilder3_GetParentMesh",
    "MeshBuilder3_GetSubMeshes",
    "MeshBuilder3_DeleteSubMesh",
    "MeshBuilder3_Enable",
    "MeshBuilder3_GetEnable",
    "MeshBuilder3_AddTriangles",
    "MeshBuilder3_SetVertices",
    "MeshBuilder3_GetVertices",
    "MeshBuilder3_SetNormals",
    "MeshBuilder3_GetNormals",
    "MeshBuilder3_GetNormalCount",
];

const BUILDER_OBJECT2: &[&str] = &[
    "MeshBuilder_QueryInterface",
    "MeshBuilder_AddRef",
    "MeshBuilder_Release",
    "Object2_AddDestroyCallback",
    "Object2_Clone",
    "Object2_DeleteDestroyCallback",
    "Object2_GetClientData",
    "Object2_GetDirect3DRM",
    "Object2_GetName",
    "Object2_SetClientData",
    "Object2_SetName",
    "Object2_GetAge",
];

const PICKED_METHODS: &[&str] = &[
    "Picked_QueryInterface",
    "Picked_AddRef",
    "Picked_Release",
    "Picked_GetSize",
    "Picked_GetPick",
];

const MESH_OBJECT2: &[&str] = &[
    "Mesh_QueryInterface",
    "Mesh_AddRef",
    "Mesh_Release",
    "Object2_AddDestroyCallback",
    "Object2_Clone",
    "Object2_DeleteDestroyCallback",
    "Object2_GetClientData",
    "Object2_GetDirect3DRM",
    "Object2_GetName",
    "Object2_SetClientData",
    "Object2_SetName",
    "Object2_GetAge",
];

const TEXTURE_OBJECT2: &[&str] = &[
    "Texture_QueryInterface",
    "Texture_AddRef",
    "Texture_Release",
    "Object2_AddDestroyCallback",
    "Object2_Clone",
    "Object2_DeleteDestroyCallback",
    "Object2_GetClientData",
    "Object2_GetDirect3DRM",
    "Object2_GetName",
    "Object2_SetClientData",
    "Object2_SetName",
    "Object2_GetAge",
];

const MESH_METHODS: &[&str] = &[
    "Mesh_QueryInterface",
    "Mesh_AddRef",
    "Mesh_Release",
    "Mesh_Clone",
    "Mesh_AddDestroyCallback",
    "Mesh_DeleteDestroyCallback",
    "Mesh_SetAppData",
    "Mesh_GetAppData",
    "Mesh_SetName",
    "Mesh_GetName",
    "Mesh_GetClassName",
    "Mesh_Scale",
    "Mesh_Translate",
    "Mesh_GetBox",
    "Mesh_AddGroup",
    "Mesh_SetVertices",
    "Mesh_SetGroupColor",
    "Mesh_SetGroupColorRGB",
    "Mesh_SetGroupMapping",
    "Mesh_SetGroupQuality",
    "Mesh_SetGroupMaterial",
    "Mesh_SetGroupTexture",
    "Mesh_GetGroupCount",
    "Mesh_GetGroup",
    "Mesh_GetVertices",
    "Mesh_GetGroupColor",
    "Mesh_GetGroupMapping",
    "Mesh_GetGroupQuality",
    "Mesh_GetGroupMaterial",
    "Mesh_GetGroupTexture",
];

const TEXTURE_METHODS: &[&str] = &[
    "Texture_QueryInterface",
    "Texture_AddRef",
    "Texture_Release",
    "Texture_Clone",
    "Texture_AddDestroyCallback",
    "Texture_DeleteDestroyCallback",
    "Texture_SetAppData",
    "Texture_GetAppData",
    "Texture_SetName",
    "Texture_GetName",
    "Texture_GetClassName",
    "Texture_InitFromFile",
    "Texture_InitFromSurface",
    "Texture_InitFromResource",
    "Texture_Changed",
    "Texture_SetColors",
    "Texture_SetShades",
    "Texture_SetDecalSize",
    "Texture_SetDecalOrigin",
    "Texture_SetDecalScale",
    "Texture_SetDecalTransparency",
    "Texture_SetDecalTransparentColor",
    "Texture_GetDecalSize",
    "Texture_GetDecalOrigin",
    "Texture_GetImage",
    "Texture_GetShades",
    "Texture_GetColors",
    "Texture_GetDecalScale",
    "Texture_GetDecalTransparency",
    "Texture_GetDecalTransparentColor",
    "Texture_InitFromImage",
    "Texture_InitFromResource2",
    "Texture_GenerateMIPMap",
];

const TEXTURE3_METHODS: &[&str] = &[
    "Texture_QueryInterface",
    "Texture_AddRef",
    "Texture_Release",
    "Texture_Clone",
    "Texture_AddDestroyCallback",
    "Texture_DeleteDestroyCallback",
    "Texture_SetAppData",
    "Texture_GetAppData",
    "Texture_SetName",
    "Texture_GetName",
    "Texture_GetClassName",
    "Texture_InitFromFile",
    "Texture_InitFromSurface",
    "Texture_InitFromResource",
    "Texture3_Changed",
    "Texture_SetColors",
    "Texture_SetShades",
    "Texture_SetDecalSize",
    "Texture_SetDecalOrigin",
    "Texture_SetDecalScale",
    "Texture_SetDecalTransparency",
    "Texture_SetDecalTransparentColor",
    "Texture_GetDecalSize",
    "Texture_GetDecalOrigin",
    "Texture_GetImage",
    "Texture_GetShades",
    "Texture_GetColors",
    "Texture_GetDecalScale",
    "Texture_GetDecalTransparency",
    "Texture_GetDecalTransparentColor",
    "Texture_InitFromImage",
    "Texture_InitFromResource2",
    "Texture_GenerateMIPMap",
    "Texture3_GetSurface",
    "Texture3_SetCacheOptions",
    "Texture3_GetCacheOptions",
    "Texture3_SetDownsampleCallback",
    "Texture3_SetValidationCallback",
];

const ARRAY_METHODS: &[&str] = &[
    "Array_QueryInterface",
    "Array_AddRef",
    "Array_Release",
    "Array_GetSize",
    "Array_GetElement",
];

const fn methods<const N: usize>() -> [&'static str; N] {
    let names = [
        "IUnknown_QueryInterface",
        "IUnknown_AddRef",
        "IUnknown_Release",
        "D3DRM_CreateObject",
        "D3DRM_CreateFrame",
        "D3DRM_CreateMesh",
        "D3DRM_CreateMeshBuilder",
        "D3DRM_CreateFace",
        "D3DRM_CreateAnimation",
        "D3DRM_CreateAnimationSet",
        "D3DRM_CreateTexture",
        "D3DRM_CreateLight",
        "D3DRM_CreateLightRGB",
        "D3DRM_CreateMaterial",
        "D3DRM_CreateDevice",
        "D3DRM_CreateDeviceFromSurface",
        "D3DRM_CreateDeviceFromD3D",
        "D3DRM_CreateDeviceFromClipper",
        "D3DRM_CreateTextureFromSurface",
        "D3DRM_CreateShadow",
        "D3DRM_CreateViewport",
        "D3DRM_CreateWrap",
        "D3DRM_CreateUserVisual",
        "D3DRM_LoadTexture",
        "D3DRM_LoadTextureFromResource",
        "D3DRM_SetSearchPath",
        "D3DRM_AddSearchPath",
        "D3DRM_GetSearchPath",
        "D3DRM_SetDefaultTextureColors",
        "D3DRM_SetDefaultTextureShades",
        "D3DRM_GetDevices",
        "D3DRM_GetNamedObject",
        "D3DRM_EnumerateObjects",
        "D3DRM_Load",
        "D3DRM_Tick",
        "D3DRM2_CreateProgressiveMesh",
        "D3DRM3_RegisterClient",
        "D3DRM3_UnregisterClient",
        "D3DRM3_CreateClippedVisual",
        "D3DRM3_SetOptions",
        "D3DRM3_GetOptions",
    ];
    let mut result = [""; N];
    let mut i = 0;
    while i < N {
        result[i] = names[i];
        i += 1;
    }
    if N > 35 {
        result[24] = "D3DRM2_LoadTextureFromResource";
    }
    if N == 41 {
        // Version 3 adds a flags word before the device output pointer.
        result[15] = "D3DRM3_CreateDeviceFromSurface";
    }
    result
}

/// Per-process data shared by all Retained Mode roots.
static VARS: &[Var] = &[
    Var {
        name: "seed",
        ordinal: 0,
        size: 4,
    },
    Var {
        name: "frame_owner",
        ordinal: 0,
        size: 8,
    },
    Var {
        name: "device_owner",
        ordinal: 0,
        size: 8,
    },
    Var {
        name: "texture_defaults",
        ordinal: 0,
        size: 8,
    },
    Var {
        name: "viewports",
        ordinal: 0,
        size: 4,
    },
    Var {
        name: "viewport_callbacks",
        ordinal: 0,
        size: 4,
    },
    Var {
        name: "attached_lights",
        ordinal: 0,
        size: 4,
    },
];

const VAR_SEED: usize = 0;
const VAR_FRAME_OWNER: usize = 1;
const VAR_DEVICE_OWNER: usize = 2;
const VAR_TEXTURE_DEFAULTS: usize = 3;
const VAR_VIEWPORTS: usize = 4;
const VAR_CALLBACKS: usize = 5;
const VAR_LIGHTS: usize = 6;

/// The DLL's `init`: the seed starts at 1, as the C runtime's rand()'s
/// does, so the first vector comes from 41, 18467 and 6334.
fn init(bus: &mut crate::bus::Bus, process: &mut super::Process) -> Option<()> {
    let seed_at = super::stubs::var_address(dll_index(), VAR_SEED);
    process.memory.write_32(bus, seed_at, 1)
}

const OBJECT: Guid = Guid::new(
    0xeb16cb00,
    0xd271,
    0x11ce,
    [0xac, 0x48, 0, 0, 0xc0, 0x38, 0x25, 0xa1],
);
const OBJECT2: Guid = Guid::new(
    0x4516ec7c,
    0x8f20,
    0x11d0,
    [0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3],
);

pub const IID_IDIRECT3DRM: Guid = Guid::new(
    0x2BC4_9361,
    0x8327,
    0x11CF,
    [0xAC, 0x4A, 0x00, 0x00, 0xC0, 0x38, 0x25, 0xA1],
);

const IID_IDIRECT3DRM2: Guid = Guid::new(
    0x4516_ECC8,
    0x8F20,
    0x11D0,
    [0x9B, 0x6D, 0x00, 0x00, 0xC0, 0x78, 0x1B, 0xC3],
);
const IID_IDIRECT3DRM3: Guid = Guid::new(
    0x4516_EC83,
    0x8F20,
    0x11D0,
    [0x9B, 0x6D, 0x00, 0x00, 0xC0, 0x78, 0x1B, 0xC3],
);

/// Bytes of an object's block after com.rs's header: its reference
/// count. The objects keep all their state in their blocks, so they need
/// none on the Rust side.
const EXTRA: u32 = 4;
const REFS: u32 = com::HEADER;

/// The place of this DLL in `stubs::DLLS`.
fn dll_index() -> usize {
    // Every method asks for it, for each object it looks up.
    static INDEX: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *INDEX.get_or_init(|| {
        super::stubs::find_dll(DLL.name).expect("D3DRM.DLL is a built-in DLL")
    })
}

// The methods not written yet. Each returns an HRESULT, so from guest code
// it fails with E_NOTIMPL: 0 would be D3DRM_OK.
super::not_written_handlers! {
    DLL.name;
    rm_create_object: "IDirect3DRM::CreateObject" => E_NOTIMPL,
    rm_create_animation: "IDirect3DRM::CreateAnimation" => E_NOTIMPL,
    rm_create_animation_set: "IDirect3DRM::CreateAnimationSet" => E_NOTIMPL,
    rm_create_device: "IDirect3DRM::CreateDevice" => E_NOTIMPL,
    rm_create_device_from_clipper: "IDirect3DRM::CreateDeviceFromClipper" => E_NOTIMPL,
    rm_create_shadow: "IDirect3DRM::CreateShadow" => E_NOTIMPL,
    rm_create_wrap: "IDirect3DRM::CreateWrap" => E_NOTIMPL,
    rm_load_texture_from_resource: "IDirect3DRM::LoadTextureFromResource" => E_NOTIMPL,
    rm_set_search_path: "IDirect3DRM::SetSearchPath" => E_NOTIMPL,
    rm_add_search_path: "IDirect3DRM::AddSearchPath" => E_NOTIMPL,
    rm_get_search_path: "IDirect3DRM::GetSearchPath" => E_NOTIMPL,
    rm_get_named_object: "IDirect3DRM::GetNamedObject" => E_NOTIMPL,
    rm_enumerate_objects: "IDirect3DRM::EnumerateObjects" => E_NOTIMPL,
    rm_load: "IDirect3DRM::Load" => E_NOTIMPL,
    rm2_load_texture_from_resource: "IDirect3DRM2::LoadTextureFromResource" => E_NOTIMPL,
    rm2_create_progressive_mesh: "IDirect3DRM2::CreateProgressiveMesh" => E_NOTIMPL,
    rm3_register_client: "IDirect3DRM3::RegisterClient" => E_NOTIMPL,
    rm3_unregister_client: "IDirect3DRM3::UnregisterClient" => E_NOTIMPL,
    rm3_create_clipped_visual: "IDirect3DRM3::CreateClippedVisual" => E_NOTIMPL,
    rm3_set_options: "IDirect3DRM3::SetOptions" => E_NOTIMPL,
    rm3_get_options: "IDirect3DRM3::GetOptions" => E_NOTIMPL,
}

// The three interfaces change independent defaults for future
// textures, even on a different root. Releasing the last root does
// not reset either value. See fixtures/probe-d3drm-defaults.
//
// XOR with the initial value so a zero-filled record (including in
// an older loaded DLL) means 8 colors and 16 shades, while a caller
// can still request zero.
fn rm_set_default_texture_colors(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = super::stubs::var_address(dll_index(), VAR_TEXTURE_DEFAULTS);
    cpu.bus.guest_write_32(at, args[1] ^ 8);
    Some(D3DRM_OK)
}

fn rm_set_default_texture_shades(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = super::stubs::var_address(dll_index(), VAR_TEXTURE_DEFAULTS);
    cpu.bus.guest_write_32(at + 4, args[1] ^ 16);
    Some(D3DRM_OK)
}

/// Direct3DRMCreate(lplpDirect3DRM): a new Direct3DRM object, its
/// IDirect3DRM at `lplpDirect3DRM`, with one reference.
fn direct3drm_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[0];
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(D3DRMERR_BADVALUE);
    }
    let Some(this) = com::new_interface(cpu, dll_index(), VT_D3DRM, 0, EXTRA) else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(this + REFS, 1);
    com::write_out(cpu, out, this);
    Some(D3DRM_OK)
}

const D3DRM_OK: u32 = 0;
/// D3DRMERR_BADOBJECT, MAKE_DDHRESULT(781), in spite of its name here.
const D3DRMERR_BADVALUE: u32 = 0x8876_030D;
/// D3DRMERR_BADTYPE: MAKE_DDHRESULT(782).
const BAD_TYPE: u32 = 0x8876_030E;
/// D3DRMERR_NOTFOUND: MAKE_DDHRESULT(785).
const NOT_FOUND: u32 = 0x8876_0311;
/// D3DRMERR_BADVALUE, MAKE_DDHRESULT(790).
const BAD_VALUE: u32 = 0x8876_0316;

// Windows 98 SE uses a separate count per interface and keeps
// each pointer stable even when its own count returns to zero.
// See fixtures/probe-d3drm-identity. The original interface's
// unused ID links to a pair of newer interfaces allocated together
// on demand. This also works for an existing single-interface object.
const STRIDE: u32 = com::HEADER + EXTRA;

fn root(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let (vt, id) = com::interface_of(cpu, dll_index(), this)?;
    match vt {
        VT_D3DRM => Some(this),
        VT_D3DRM2 | VT_D3DRM3 => Some(id),
        _ => None,
    }
}

fn newer(cpu: &mut Cpu, first: u32) -> Option<u32> {
    let pair = cpu.bus.guest_read_32(first + 4);
    if pair != 0 {
        return Some(pair);
    }
    let dll = dll_index();
    let pair = com::new_interface(cpu, dll, VT_D3DRM2, first, EXTRA + STRIDE)?;
    let table = super::stubs::vtable_address(dll, VT_D3DRM3);
    cpu.bus.guest_write_32(pair + STRIDE, table);
    cpu.bus.guest_write_32(pair + STRIDE + 4, first);
    cpu.bus.guest_write_32(first + 4, pair);
    Some(pair)
}

fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(first) = root(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(D3DRMERR_BADVALUE);
    }
    let selected = match Guid::read(cpu, iid) {
        Some(g) if g == com::IID_IUNKNOWN || g == IID_IDIRECT3DRM => first,
        Some(g) if g == IID_IDIRECT3DRM2 || g == IID_IDIRECT3DRM3 => {
            let Some(pair) = newer(cpu, first) else {
                return Some(E_OUTOFMEMORY);
            };
            pair + if g == IID_IDIRECT3DRM2 { 0 } else { STRIDE }
        }
        Some(_) => return Some(CLASS_E_CLASSNOTAVAILABLE),
        // Preserve the existing fallback for an unreadable identifier.
        None => return Some(com::E_NOINTERFACE),
    };
    add_ref(cpu, &[selected]);
    com::write_out(cpu, out, selected);
    Some(D3DRM_OK)
}

fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if root(cpu, this).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).wrapping_add(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

/// Bring in what the release of a root interface touches
/// (`frame::reach`): it, the first interface and its two newer ones.
fn reach(cpu: &mut Cpu, this: u32) {
    let Some(first) = root(cpu, this) else {
        return;
    };
    if cpu.bus.guest_probe(this, STRIDE as usize, true)
        && cpu.bus.guest_probe(first, STRIDE as usize, true)
    {
        let pair = cpu.bus.guest_read_32(first + 4);
        if pair != 0 {
            cpu.bus.guest_probe(pair, 2 * STRIDE as usize, true);
        }
    }
}

fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let Some(first) = root(cpu, this) else {
        return Some(0);
    };
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 && cpu.bus.guest_read_32(first + REFS) == 0 {
        let pair = cpu.bus.guest_read_32(first + 4);
        if pair != 0 {
            if cpu.bus.guest_read_32(pair + REFS) != 0
                || cpu.bus.guest_read_32(pair + STRIDE + REFS) != 0
            {
                return Some(0);
            }
            cpu.bus.guest_write_32(pair + STRIDE, 0);
            com::free_interface(cpu, pair);
        }
        com::free_interface(cpu, first);
    }
    Some(refs)
}

// The math helpers. D3DVALUE is a float, a D3DVECTOR three of them, a
// D3DRMQUATERNION the scalar and then the vector, a D3DRMMATRIX4D 16 in
// rows. Functions returning a D3DVALUE return it in ST(0); the others
// return the pointer they were given for the result.

type Vector = [f32; 3];

/// The float of the argument `word`.
fn float(word: u32) -> f32 {
    f32::from_bits(word)
}

/// The `N` floats at `at`, or None if a page of them is missing.
fn read_floats<const N: usize>(cpu: &mut Cpu, at: u32) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    for (i, value) in out.iter_mut().enumerate() {
        *value = f32::from_bits(cpu.bus.guest_read_32(at.wrapping_add(4 * i as u32)));
    }
    (!cpu.bus.guest_faulted()).then_some(out)
}

fn write_floats(cpu: &mut Cpu, at: u32, values: &[f32]) {
    for (i, value) in values.iter().enumerate() {
        cpu.bus
            .guest_write_32(at.wrapping_add(4 * i as u32), value.to_bits());
    }
}

/// Return `value` as a D3DVALUE function does: in ST(0).
fn ret_float(cpu: &mut Cpu, value: f32) -> Option<u32> {
    cpu.fpu_push_f64(value as f64);
    Some(0)
}

fn add(a: Vector, b: Vector) -> Vector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vector, factor: f32) -> Vector {
    [a[0] * factor, a[1] * factor, a[2] * factor]
}

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The vector of length 1 in the direction of `v`; a vector of length 0
/// becomes (1, 0, 0).
fn normalize(v: Vector) -> Vector {
    let modulus = dot(v, v).sqrt();
    if modulus == 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        scale(v, 1.0 / modulus)
    }
}

/// A quaternion: the scalar and the vector.
type Quaternion = (f32, Vector);

fn read_quaternion(cpu: &mut Cpu, at: u32) -> Option<Quaternion> {
    let [s, x, y, z] = read_floats::<4>(cpu, at)?;
    Some((s, [x, y, z]))
}

fn write_quaternion(cpu: &mut Cpu, at: u32, (s, v): Quaternion) {
    write_floats(cpu, at, &[s, v[0], v[1], v[2]]);
}

fn multiply((sa, va): Quaternion, (sb, vb): Quaternion) -> Quaternion {
    let c = cross(va, vb);
    (
        sa * sb - dot(va, vb),
        [
            sa * vb[0] + sb * va[0] + c[0],
            sa * vb[1] + sb * va[1] + c[1],
            sa * vb[2] + sb * va[2] + c[2],
        ],
    )
}

/// D3DRMColorGetAlpha(color): the alpha of the D3DCOLOR, 0.0 to 1.0.
fn color_get_alpha(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ret_float(cpu, (args[0] >> 24 & 0xFF) as f32 / 255.0)
}

fn color_get_red(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ret_float(cpu, (args[0] >> 16 & 0xFF) as f32 / 255.0)
}

fn color_get_green(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ret_float(cpu, (args[0] >> 8 & 0xFF) as f32 / 255.0)
}

fn color_get_blue(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ret_float(cpu, (args[0] & 0xFF) as f32 / 255.0)
}

/// A component of a D3DCOLOR from 0.0 to 1.0, clamped, and cut to a
/// whole number of 255ths.
fn component(value: f32) -> u32 {
    if value <= 0.0 {
        0
    } else if value >= 1.0 {
        0xFF
    } else {
        (value * 255.0) as u32
    }
}

fn color(red: f32, green: f32, blue: f32, alpha: f32) -> u32 {
    component(alpha) << 24 | component(red) << 16 | component(green) << 8 | component(blue)
}

/// D3DRMCreateColorRGB(red, green, blue): the opaque D3DCOLOR.
fn create_color_rgb(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(color(float(args[0]), float(args[1]), float(args[2]), 1.0))
}

/// D3DRMCreateColorRGBA(red, green, blue, alpha).
fn create_color_rgba(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(color(
        float(args[0]),
        float(args[1]),
        float(args[2]),
        float(args[3]),
    ))
}

/// D3DRMMatrixFromQuaternion(m, q): the rotation of the unit quaternion
/// `q` as a matrix for row vectors. Returns nothing.
fn matrix_from_quaternion(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let m = rotation(read_quaternion(cpu, args[1])?);
    write_floats(cpu, args[0], &m);
    Some(0)
}

/// The matrix of a quaternion.
fn rotation((w, [x, y, z]): Quaternion) -> [f32; 16] {
    #[rustfmt::skip]
    let m = [
        1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w), 0.0,
        2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w), 0.0,
        2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y), 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    m
}

/// D3DRMQuaternionFromRotation(q, v, theta): the rotation by `theta`
/// about the axis `v`. Native D3DRM normalizes `v` where it is, as Wine's
/// tests show, and so does this.
fn quaternion_from_rotation(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [q, v, theta] = args[..] else {
        return Some(0);
    };
    let axis = normalize(read_floats::<3>(cpu, v)?);
    let half = float(theta) / 2.0;
    write_floats(cpu, v, &axis);
    write_quaternion(cpu, q, (half.cos(), scale(axis, half.sin())));
    Some(q)
}

/// D3DRMQuaternionMultiply(q, a, b): a times b.
fn quaternion_multiply(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = read_quaternion(cpu, args[1])?;
    let b = read_quaternion(cpu, args[2])?;
    write_quaternion(cpu, args[0], multiply(a, b));
    Some(args[0])
}

/// D3DRMQuaternionSlerp(q, a, b, alpha): the spherical interpolation from
/// `a` (alpha 0) to `b` (alpha 1), along the shorter arc.
fn quaternion_slerp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (sa, va) = read_quaternion(cpu, args[1])?;
    let (sb, vb) = read_quaternion(cpu, args[2])?;
    let alpha = float(args[3]);
    let mut d = sa * sb + dot(va, vb);
    let mut epsilon = 1.0;
    if d < 0.0 {
        epsilon = -1.0;
        d = -d;
    }
    let (mut from, mut to) = (1.0 - alpha, alpha);
    if 1.0 - d > 0.001 {
        let theta = d.acos();
        from = (theta * from).sin() / theta.sin();
        to = (theta * alpha).sin() / theta.sin();
    }
    let s = from * sa + epsilon * to * sb;
    let v = add(scale(va, from), scale(vb, epsilon * to));
    write_quaternion(cpu, args[0], (s, v));
    Some(args[0])
}

/// The two vectors at `args[1]` and `args[2]`.
fn two_vectors(cpu: &mut Cpu, args: &[u32]) -> Option<(Vector, Vector)> {
    Some((read_floats(cpu, args[1])?, read_floats(cpu, args[2])?))
}

fn vector_add(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (a, b) = two_vectors(cpu, args)?;
    write_floats(cpu, args[0], &add(a, b));
    Some(args[0])
}

fn vector_subtract(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (a, b) = two_vectors(cpu, args)?;
    write_floats(cpu, args[0], &sub(a, b));
    Some(args[0])
}

fn vector_cross_product(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (a, b) = two_vectors(cpu, args)?;
    write_floats(cpu, args[0], &cross(a, b));
    Some(args[0])
}

/// D3DRMVectorDotProduct(a, b).
fn vector_dot_product(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = read_floats(cpu, args[0])?;
    let b = read_floats(cpu, args[1])?;
    ret_float(cpu, dot(a, b))
}

/// D3DRMVectorModulus(v): its length.
fn vector_modulus(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v: Vector = read_floats(cpu, args[0])?;
    ret_float(cpu, dot(v, v).sqrt())
}

/// D3DRMVectorNormalize(v): `v` made length 1 where it is, or (1, 0, 0)
/// if it has none.
fn vector_normalize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = read_floats(cpu, args[0])?;
    write_floats(cpu, args[0], &normalize(v));
    Some(args[0])
}

/// D3DRMVectorRandom(d): a random vector of length 1, from the C
/// runtime's rand(), which D3DRM.DLL has its own copy of: each process
/// starts the same series.
fn vector_random(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let seed_at = super::stubs::var_address(dll_index(), VAR_SEED);
    let mut seed = cpu.bus.guest_read_32(seed_at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mut rand = || {
        seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (seed >> 16 & 0x7FFF) as f32
    };
    let v = [rand(), rand(), rand()];
    // The vector first: if its page is missing, the call runs again once
    // it is there, and the seed, which a fault leaves unwritten, gives the
    // same numbers then.
    write_floats(cpu, args[0], &normalize(v));
    cpu.bus.guest_write_32(seed_at, seed);
    Some(args[0])
}

/// D3DRMVectorReflect(r, ray, norm): `ray` reflected about the normal
/// `norm`, 2 (ray . norm) norm - ray.
fn vector_reflect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (ray, norm) = two_vectors(cpu, args)?;
    write_floats(cpu, args[0], &sub(scale(norm, 2.0 * dot(ray, norm)), ray));
    Some(args[0])
}

/// D3DRMVectorRotate(r, v, axis, theta): `v` rotated by `theta` about
/// `axis`, made length 1 as native D3DRM makes it (Wine's tests). Like
/// D3DRMQuaternionFromRotation it normalizes `axis` where it is.
fn vector_rotate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (r, v, axis_at, theta) = (args[0], args[1], args[2], float(args[3]));
    let v = read_floats(cpu, v)?;
    let axis = normalize(read_floats::<3>(cpu, axis_at)?);
    let (sin, cos) = (theta * 0.5).sin_cos();
    let q1 = (cos, scale(axis, sin));
    let q2 = (cos, scale(axis, -sin));
    let (_, rotated) = multiply(multiply(q1, (0.0, v)), q2);
    write_floats(cpu, axis_at, &axis);
    write_floats(cpu, r, &normalize(rotated));
    Some(r)
}

/// D3DRMVectorScale(d, s, factor).
fn vector_scale(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let v = read_floats(cpu, args[1])?;
    write_floats(cpu, args[0], &scale(v, float(args[2])));
    Some(args[0])
}
