//! DINPUT.DLL: DirectInput: the keyboard, the mouse and the joystick of the
//! emulated PC as DirectInput devices, for programs of DirectX 3 to 7.
//!
//! DirectInputCreateA makes a DirectInput object, whose interface is
//! IDirectInputA, IDirectInput2A and IDirectInput7A in one: their methods
//! are a prefix of IDirectInput7A's, so one table serves all three, as in
//! Wine. Its CreateDevice makes a device: the system keyboard, the system
//! mouse or a joystick of the game port, with IDirectInputDeviceA, 2A and
//! 7A in one interface in the same way. Each object is a block in the
//! process heap (com.rs) whose id is its place in `State::objects`, where
//! its state is. A device holds a reference to the DirectInput object
//! that made it.
//!
//! The devices are read where USER32 reads them (poll.rs): the keys that
//! go down and up come from USER32's reading of the 8042 keyboard, the
//! mouse's motion and buttons and the game port are read when time
//! passes. Buffered data has the emulated clock's milliseconds and a
//! sequence number of DirectInput's own, so runs are deterministic.
//!
//! DINPUT8.DLL is DirectX 8's DirectInput, a DLL of its own as on Windows:
//! DirectInput8Create makes a DirectInput object with IDirectInput8A, whose
//! CreateDevice makes devices with IDirectInputDevice8A. Its objects are
//! DINPUT's, in the same list, and its methods are DINPUT's functions, with
//! the vtables in DINPUT8's image, which is how a method knows a
//! DirectInput 8 object. DirectInput 8 gives the devices its own
//! DI8DEVTYPE_ types, enumerates them by class, and has properties of its
//! own: a key's name and scan code (DIPROP_KEYNAME, DIPROP_SCANCODE), and
//! each object's DIPROP_APPDATA, which its buffered data carries as
//! uAppData. Action maps are in action_map.rs; what is missing of them, and
//! device images, is in #378.
//!
//! Each object has Unicode interfaces as well, as on Windows:
//! DirectInputCreateW and QueryInterface give IDirectInputW, 2W and 7W
//! (IDirectInput8W of DINPUT8), and a device has IDirectInputDeviceW, 2W
//! and 7W (IDirectInputDevice8W). They are a second block of the object,
//! made when the program first asks for one, with the same reference
//! count. Their vtables differ from the ANSI ones only in the methods
//! that give strings, EnumDevices, EnumObjects, GetDeviceInfo and
//! GetObjectInfo, whose structures have WCHAR names; a device that a
//! Unicode interface creates has the Unicode interface.
//!
//! ("Sound and input" in docs/builtin-windows-architecture.md.)

mod action_map;
mod device;
mod enumerate;
mod objects;
mod poll;

pub use action_map::step as semantics_step;
pub use enumerate::step;
pub use poll::{key, mouse_acquired, mouse_taken, poll};

use super::com::{
    self, CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, E_POINTER, Guid,
    IID_IUNKNOWN, REGDB_E_CLASSNOTREG, S_FALSE, S_OK,
};
use super::registry::{self, HKEY_CLASSES_ROOT, Open, REG_SZ, Registry};
use super::stubs::{Api, Conv, Dll, Vtable};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "DINPUT.DLL",
    base: 0xBFA8_0000,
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

/// A method of an interface: not exported.
const fn method(name: &'static str, args: u8, handler: super::stubs::Handler) -> Api {
    stdcall(name, 0, args, handler)
}

/// The functions. Append only (see `stubs`). The methods have ordinal
/// 0: they aren't exported.
static APIS: &[Api] = &[
    stdcall("DllCanUnloadNow", 3, 0, dll_can_unload_now),
    stdcall("DllGetClassObject", 4, 3, dll_get_class_object),
    stdcall("DirectInputCreateA", 1, 4, direct_input_create),
    stdcall("DirectInputCreateEx", 7, 5, direct_input_create_ex),
    method("DI_QueryInterface", 3, di_query_interface),
    method("DI_AddRef", 1, di_add_ref),
    method("DI_Release", 1, di_release),
    method("DI_CreateDevice", 4, di_create_device),
    method("DI_EnumDevices", 5, enumerate::enum_devices),
    method("DI_GetDeviceStatus", 2, di_get_device_status),
    method("DI_RunControlPanel", 3, di_run_control_panel),
    method("DI_Initialize", 3, di_initialize),
    method("DI_FindDevice", 4, di_find_device),
    method("DI_CreateDeviceEx", 5, di_create_device_ex),
    method("DID_QueryInterface", 3, device::query_interface),
    method("DID_AddRef", 1, device::add_ref),
    method("DID_Release", 1, device::release),
    method("DID_GetCapabilities", 2, device::get_capabilities),
    method("DID_EnumObjects", 4, enumerate::enum_objects),
    method("DID_GetProperty", 3, device::get_property),
    method("DID_SetProperty", 3, device::set_property),
    method("DID_Acquire", 1, device::acquire),
    method("DID_Unacquire", 1, device::unacquire),
    method("DID_GetDeviceState", 3, device::get_device_state),
    method("DID_GetDeviceData", 5, device::get_device_data),
    method("DID_SetDataFormat", 2, device::set_data_format),
    method(
        "DID_SetEventNotification",
        2,
        device::set_event_notification,
    ),
    method("DID_SetCooperativeLevel", 3, device::set_cooperative_level),
    method("DID_GetObjectInfo", 4, device::get_object_info),
    method("DID_GetDeviceInfo", 2, device::get_device_info),
    method("DID_RunControlPanel", 3, device::run_control_panel),
    method("DID_Initialize", 4, device::initialize),
    method("DID_CreateEffect", 5, device::create_effect),
    method("DID_EnumEffects", 4, device::enum_effects),
    method("DID_GetEffectInfo", 3, device::get_effect_info),
    method("DID_GetForceFeedbackState", 2, device::no_force_feedback),
    method("DID_SendForceFeedbackCommand", 2, device::no_force_feedback),
    method("DID_EnumCreatedEffectObjects", 4, device::enum_effects),
    method("DID_Escape", 2, device::no_force_feedback),
    method("DID_Poll", 1, device::poll_device),
    method("DID_SendDeviceData", 5, device::send_device_data),
    method("DID_EnumEffectsInFile", 5, device::effects_in_file),
    method("DID_WriteEffectToFile", 5, device::effects_in_file),
    stdcall("DirectInputCreateW", 2, 4, direct_input_create_w),
    method("DIW_EnumDevices", 5, enumerate::enum_devices_w),
    method("DIDW_EnumObjects", 4, enumerate::enum_objects_w),
    method("DIDW_GetObjectInfo", 4, device::get_object_info_w),
    method("DIDW_GetDeviceInfo", 2, device::get_device_info_w),
    stdcall("DllRegisterServer", 5, 0, register_server),
    stdcall("DllUnregisterServer", 6, 0, unregister_server),
];

/// DINPUT8.DLL, DirectX 8.1's, with its exports' ordinals.
pub static DLL8: Dll = Dll {
    name: "DINPUT8.DLL",
    base: 0xBFB8_0000,
    apis: APIS8,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES8,
    resources: None,
};

/// DINPUT8's functions. Append only (see `stubs`).
static APIS8: &[Api] = &[
    stdcall("DirectInput8Create", 1, 5, direct_input8_create),
    stdcall("DllCanUnloadNow", 2, 0, dll_can_unload_now),
    stdcall("DllGetClassObject", 3, 3, dll_get_class_object_8),
    stdcall("DllRegisterServer", 4, 0, register_server_8),
    stdcall("DllUnregisterServer", 5, 0, unregister_server_8),
    method("DI8_QueryInterface", 3, di_query_interface),
    method("DI8_AddRef", 1, di_add_ref),
    method("DI8_Release", 1, di_release),
    method("DI8_CreateDevice", 4, di_create_device),
    method("DI8_EnumDevices", 5, enumerate::enum_devices),
    method("DI8_GetDeviceStatus", 2, di_get_device_status),
    method("DI8_RunControlPanel", 3, di_run_control_panel),
    method("DI8_Initialize", 3, di_initialize),
    method("DI8_FindDevice", 4, di_find_device),
    method(
        "DI8_EnumDevicesBySemantics",
        6,
        action_map::enum_by_semantics,
    ),
    method("DI8_ConfigureDevices", 5, di_configure_devices),
    method("DID8_QueryInterface", 3, device::query_interface),
    method("DID8_AddRef", 1, device::add_ref),
    method("DID8_Release", 1, device::release),
    method("DID8_GetCapabilities", 2, device::get_capabilities),
    method("DID8_EnumObjects", 4, enumerate::enum_objects),
    method("DID8_GetProperty", 3, device::get_property),
    method("DID8_SetProperty", 3, device::set_property),
    method("DID8_Acquire", 1, device::acquire),
    method("DID8_Unacquire", 1, device::unacquire),
    method("DID8_GetDeviceState", 3, device::get_device_state),
    method("DID8_GetDeviceData", 5, device::get_device_data),
    method("DID8_SetDataFormat", 2, device::set_data_format),
    method(
        "DID8_SetEventNotification",
        2,
        device::set_event_notification,
    ),
    method("DID8_SetCooperativeLevel", 3, device::set_cooperative_level),
    method("DID8_GetObjectInfo", 4, device::get_object_info),
    method("DID8_GetDeviceInfo", 2, device::get_device_info),
    method("DID8_RunControlPanel", 3, device::run_control_panel),
    method("DID8_Initialize", 4, device::initialize),
    method("DID8_CreateEffect", 5, device::create_effect),
    method("DID8_EnumEffects", 4, device::enum_effects),
    method("DID8_GetEffectInfo", 3, device::get_effect_info),
    method("DID8_GetForceFeedbackState", 2, device::no_force_feedback),
    method(
        "DID8_SendForceFeedbackCommand",
        2,
        device::no_force_feedback,
    ),
    method("DID8_EnumCreatedEffectObjects", 4, device::enum_effects),
    method("DID8_Escape", 2, device::no_force_feedback),
    method("DID8_Poll", 1, device::poll_device),
    method("DID8_SendDeviceData", 5, device::send_device_data),
    method("DID8_EnumEffectsInFile", 5, device::effects_in_file),
    method("DID8_WriteEffectToFile", 5, device::effects_in_file),
    method("DID8_BuildActionMap", 4, action_map::build_action_map),
    method("DID8_SetActionMap", 4, action_map::set_action_map),
    method("DID8_GetImageInfo", 2, device::get_image_info),
    method("DI8W_EnumDevices", 5, enumerate::enum_devices_w),
    method("DID8W_EnumObjects", 4, enumerate::enum_objects_w),
    method("DID8W_GetObjectInfo", 4, device::get_object_info_w),
    method("DID8W_GetDeviceInfo", 2, device::get_device_info_w),
];

/// DINPUT8's vtables, in the places DINPUT's have: IDirectInput8A,
/// IDirectInputDevice8A and their Unicode forms.
static VTABLES8: &[Vtable] = &[
    Vtable {
        name: "IDirectInput8A",
        methods: &[
            "DI8_QueryInterface",
            "DI8_AddRef",
            "DI8_Release",
            "DI8_CreateDevice",
            "DI8_EnumDevices",
            "DI8_GetDeviceStatus",
            "DI8_RunControlPanel",
            "DI8_Initialize",
            "DI8_FindDevice",
            "DI8_EnumDevicesBySemantics",
            "DI8_ConfigureDevices",
        ],
    },
    Vtable {
        name: "IDirectInputDevice8A",
        methods: &[
            "DID8_QueryInterface",
            "DID8_AddRef",
            "DID8_Release",
            "DID8_GetCapabilities",
            "DID8_EnumObjects",
            "DID8_GetProperty",
            "DID8_SetProperty",
            "DID8_Acquire",
            "DID8_Unacquire",
            "DID8_GetDeviceState",
            "DID8_GetDeviceData",
            "DID8_SetDataFormat",
            "DID8_SetEventNotification",
            "DID8_SetCooperativeLevel",
            "DID8_GetObjectInfo",
            "DID8_GetDeviceInfo",
            "DID8_RunControlPanel",
            "DID8_Initialize",
            "DID8_CreateEffect",
            "DID8_EnumEffects",
            "DID8_GetEffectInfo",
            "DID8_GetForceFeedbackState",
            "DID8_SendForceFeedbackCommand",
            "DID8_EnumCreatedEffectObjects",
            "DID8_Escape",
            "DID8_Poll",
            "DID8_SendDeviceData",
            "DID8_EnumEffectsInFile",
            "DID8_WriteEffectToFile",
            "DID8_BuildActionMap",
            "DID8_SetActionMap",
            "DID8_GetImageInfo",
        ],
    },
    Vtable {
        name: "IDirectInput8W",
        methods: &[
            "DI8_QueryInterface",
            "DI8_AddRef",
            "DI8_Release",
            "DI8_CreateDevice",
            "DI8W_EnumDevices",
            "DI8_GetDeviceStatus",
            "DI8_RunControlPanel",
            "DI8_Initialize",
            "DI8_FindDevice",
            "DI8_EnumDevicesBySemantics",
            "DI8_ConfigureDevices",
        ],
    },
    Vtable {
        name: "IDirectInputDevice8W",
        methods: &[
            "DID8_QueryInterface",
            "DID8_AddRef",
            "DID8_Release",
            "DID8_GetCapabilities",
            "DID8W_EnumObjects",
            "DID8_GetProperty",
            "DID8_SetProperty",
            "DID8_Acquire",
            "DID8_Unacquire",
            "DID8_GetDeviceState",
            "DID8_GetDeviceData",
            "DID8_SetDataFormat",
            "DID8_SetEventNotification",
            "DID8_SetCooperativeLevel",
            "DID8W_GetObjectInfo",
            "DID8W_GetDeviceInfo",
            "DID8_RunControlPanel",
            "DID8_Initialize",
            "DID8_CreateEffect",
            "DID8_EnumEffects",
            "DID8_GetEffectInfo",
            "DID8_GetForceFeedbackState",
            "DID8_SendForceFeedbackCommand",
            "DID8_EnumCreatedEffectObjects",
            "DID8_Escape",
            "DID8_Poll",
            "DID8_SendDeviceData",
            "DID8_EnumEffectsInFile",
            "DID8_WriteEffectToFile",
            "DID8_BuildActionMap",
            "DID8_SetActionMap",
            "DID8_GetImageInfo",
        ],
    },
];

/// The tables of methods: IDirectInput7A's, which IDirectInputA's and
/// IDirectInput2A's are the start of, and IDirectInputDevice7A's, which
/// IDirectInputDeviceA's and IDirectInputDevice2A's are; then their
/// Unicode forms.
static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IDirectInput7A",
        methods: &[
            "DI_QueryInterface",
            "DI_AddRef",
            "DI_Release",
            "DI_CreateDevice",
            "DI_EnumDevices",
            "DI_GetDeviceStatus",
            "DI_RunControlPanel",
            "DI_Initialize",
            "DI_FindDevice",
            "DI_CreateDeviceEx",
        ],
    },
    Vtable {
        name: "IDirectInputDevice7A",
        methods: &[
            "DID_QueryInterface",
            "DID_AddRef",
            "DID_Release",
            "DID_GetCapabilities",
            "DID_EnumObjects",
            "DID_GetProperty",
            "DID_SetProperty",
            "DID_Acquire",
            "DID_Unacquire",
            "DID_GetDeviceState",
            "DID_GetDeviceData",
            "DID_SetDataFormat",
            "DID_SetEventNotification",
            "DID_SetCooperativeLevel",
            "DID_GetObjectInfo",
            "DID_GetDeviceInfo",
            "DID_RunControlPanel",
            "DID_Initialize",
            "DID_CreateEffect",
            "DID_EnumEffects",
            "DID_GetEffectInfo",
            "DID_GetForceFeedbackState",
            "DID_SendForceFeedbackCommand",
            "DID_EnumCreatedEffectObjects",
            "DID_Escape",
            "DID_Poll",
            "DID_SendDeviceData",
            "DID_EnumEffectsInFile",
            "DID_WriteEffectToFile",
        ],
    },
    Vtable {
        name: "IDirectInput7W",
        methods: &[
            "DI_QueryInterface",
            "DI_AddRef",
            "DI_Release",
            "DI_CreateDevice",
            "DIW_EnumDevices",
            "DI_GetDeviceStatus",
            "DI_RunControlPanel",
            "DI_Initialize",
            "DI_FindDevice",
            "DI_CreateDeviceEx",
        ],
    },
    Vtable {
        name: "IDirectInputDevice7W",
        methods: &[
            "DID_QueryInterface",
            "DID_AddRef",
            "DID_Release",
            "DID_GetCapabilities",
            "DIDW_EnumObjects",
            "DID_GetProperty",
            "DID_SetProperty",
            "DID_Acquire",
            "DID_Unacquire",
            "DID_GetDeviceState",
            "DID_GetDeviceData",
            "DID_SetDataFormat",
            "DID_SetEventNotification",
            "DID_SetCooperativeLevel",
            "DIDW_GetObjectInfo",
            "DIDW_GetDeviceInfo",
            "DID_RunControlPanel",
            "DID_Initialize",
            "DID_CreateEffect",
            "DID_EnumEffects",
            "DID_GetEffectInfo",
            "DID_GetForceFeedbackState",
            "DID_SendForceFeedbackCommand",
            "DID_EnumCreatedEffectObjects",
            "DID_Escape",
            "DID_Poll",
            "DID_SendDeviceData",
            "DID_EnumEffectsInFile",
            "DID_WriteEffectToFile",
        ],
    },
];

/// The places of the vtables in `VTABLES`, and of DirectInput 8's in
/// `VTABLES8`: the ANSI interfaces, then the Unicode ones at the same
/// places plus `WIDE`.
const DIRECT_INPUT: usize = 0;
const DEVICE: usize = 1;
const WIDE: usize = 2;

/// DirectInput's results.
pub const DI_OK: u32 = S_OK;
pub const DI_NOEFFECT: u32 = S_FALSE;
pub const DIERR_OLDDIRECTINPUTVERSION: u32 = 0x8007_047E;
pub const DIERR_BETADIRECTINPUTVERSION: u32 = 0x8007_0481;
pub const DIERR_DEVICENOTREG: u32 = REGDB_E_CLASSNOTREG;
pub const DIERR_NOTFOUND: u32 = 0x8007_0002;
pub const DIERR_INVALIDPARAM: u32 = E_INVALIDARG;
pub const DIERR_UNSUPPORTED: u32 = com::E_NOTIMPL;
pub const DIERR_NOTINITIALIZED: u32 = 0x8007_0015;
pub const DIERR_OTHERAPPHASPRIO: u32 = 0x8007_0005;
pub const DIERR_READONLY: u32 = 0x8007_0005;
pub const DIERR_INPUTLOST: u32 = 0x8007_001E;
pub const DIERR_ACQUIRED: u32 = 0x8007_00AA;
pub const DIERR_NOTACQUIRED: u32 = 0x8007_000C;
pub const DIERR_NOTBUFFERED: u32 = 0x8004_0207;
pub use super::com::E_HANDLE;

/// The versions of DirectInput a program may ask for, as DirectX 7's
/// DINPUT.DLL takes them: DirectX 3, 5, 5a, 5.2, 6, 6.1 and 7.
const VERSIONS: &[u32] = &[0x300, 0x500, 0x50A, 0x5B2, 0x602, 0x61A, 0x700];

const CLSID_DIRECT_INPUT: Guid = Guid::new(
    0x25E6_09E0,
    0xB259,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const CLSID_DIRECT_INPUT_DEVICE: Guid = Guid::new(
    0x25E6_09E1,
    0xB259,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const IID_IDIRECT_INPUT_A: Guid = Guid::new(
    0x8952_1360,
    0xAA8A,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const IID_IDIRECT_INPUT_2A: Guid = Guid::new(
    0x5944_E662,
    0xAA8A,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const IID_IDIRECT_INPUT_7A: Guid = Guid::new(
    0x9A4C_B684,
    0x236D,
    0x11D3,
    [0x8E, 0x9D, 0x00, 0xC0, 0x4F, 0x68, 0x44, 0xAE],
);
const IID_IDIRECT_INPUT_8A: Guid = Guid::new(
    0xBF79_8030,
    0x483A,
    0x4DA2,
    [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00],
);
const IID_IDIRECT_INPUT_W: Guid = Guid::new(
    0x8952_1361,
    0xAA8A,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const IID_IDIRECT_INPUT_2W: Guid = Guid::new(
    0x5944_E663,
    0xAA8A,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const IID_IDIRECT_INPUT_7W: Guid = Guid::new(
    0x9A4C_B685,
    0x236D,
    0x11D3,
    [0x8E, 0x9D, 0x00, 0xC0, 0x4F, 0x68, 0x44, 0xAE],
);
const IID_IDIRECT_INPUT_8W: Guid = Guid::new(
    0xBF79_8031,
    0x483A,
    0x4DA2,
    [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00],
);

/// The W32 section's version that saves an object's Unicode interface
/// (`Object::wide`). An older state's objects load without one, and
/// make it when the program first asks for it.
pub const WIDE_SAVED: u16 = 116;

/// The one version of DirectInput DirectInput8Create takes.
const VERSION_8: u32 = 0x800;

/// The classes of DINPUT's that CoCreateInstance makes: objects that
/// need their Initialize before anything else.
pub static CLASSES: &[com::Class] = &[
    com::Class {
        clsid: CLSID_DIRECT_INPUT,
        dll: "DINPUT.DLL",
        name: "DirectInput",
        create: create_direct_input,
    },
    com::Class {
        clsid: CLSID_DIRECT_INPUT_DEVICE,
        dll: "DINPUT.DLL",
        name: "DirectInputDevice",
        create: device::create_uninitialized,
    },
];

const CLSID_DIRECT_INPUT_8: Guid = Guid::new(
    0x25E6_09E4,
    0xB259,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);
const CLSID_DIRECT_INPUT_DEVICE_8: Guid = Guid::new(
    0x25E6_09E5,
    0xB259,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0],
);

/// DINPUT8's classes, the same as DINPUT's with DirectInput 8's
/// interfaces. A list of their own at the end of `com::CLASSES`, so the
/// places of the classes before them stay as they were.
pub static CLASSES8: &[com::Class] = &[
    com::Class {
        clsid: CLSID_DIRECT_INPUT_8,
        dll: "DINPUT8.DLL",
        name: "DirectInput8",
        create: create_direct_input_8,
    },
    com::Class {
        clsid: CLSID_DIRECT_INPUT_DEVICE_8,
        dll: "DINPUT8.DLL",
        name: "DirectInputDevice8",
        create: device::create_uninitialized_8,
    },
];

/// A DirectInput object or a device.
#[derive(Clone, Debug, Default)]
pub struct Object {
    /// The process it is in.
    pub pid: u32,
    /// Its ANSI interface's block, which all its ANSI interfaces are.
    pub this: u32,
    /// Its Unicode interface's block, which all its Unicode interfaces
    /// are, or 0 before the program asks for one.
    pub wide: crate::savestate::Since<{ WIDE_SAVED }, u32>,
    pub refs: u32,
    /// The DirectInput version it was made for, or 0 before Initialize.
    pub version: u32,
    /// A device's state; None for a DirectInput object.
    pub device: Option<device::Device>,
}

/// DirectInput's state: the system's.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The objects of all processes, by their ids less 1.
    pub objects: Vec<Option<Object>>,
    /// The sequence number the last event had.
    pub sequence: u32,
    /// The mouse as DirectInput last read it.
    pub mouse: poll::MouseSeen,
    /// The users that have a device, by its kind, and the action maps
    /// that SetActionMap gave the devices for them.
    owners: crate::savestate::Since<{ super::IO_WAITS_SAVED }, Vec<(u32, Vec<u8>)>>,
    maps: crate::savestate::Since<{ super::IO_WAITS_SAVED }, Vec<action_map::UserMap>>,
}

impl State {
    fn object(&self, id: u32) -> Option<&Object> {
        self.objects.get(id.checked_sub(1)? as usize)?.as_ref()
    }

    fn object_mut(&mut self, id: u32) -> Option<&mut Object> {
        self.objects.get_mut(id.checked_sub(1)? as usize)?.as_mut()
    }

    /// Put `object` in a free place: its id.
    fn add(&mut self, object: Object) -> u32 {
        match self.objects.iter().position(Option::is_none) {
            Some(i) => {
                self.objects[i] = Some(object);
                i as u32 + 1
            }
            None => {
                self.objects.push(Some(object));
                self.objects.len() as u32
            }
        }
    }

    /// The next sequence number.
    fn next_sequence(&mut self) -> u32 {
        self.sequence = self.sequence.wrapping_add(1);
        self.sequence
    }

    /// Whether a device has the mouse exclusively: USER32 then leaves it
    /// alone, and Windows hides the cursor.
    pub fn mouse_taken(&self) -> bool {
        self.mouse_acquired() == Some(true)
    }

    /// Whether a device has the mouse acquired: Some(true) when one has
    /// it exclusively, Some(false) when the devices that have it share
    /// it, None when none has it.
    pub fn mouse_acquired(&self) -> Option<bool> {
        self.objects
            .iter()
            .filter_map(|o| o.as_ref()?.device.as_ref())
            .filter(|d| d.kind == objects::MOUSE && d.acquired)
            .map(|d| d.coop & device::DISCL_EXCLUSIVE != 0)
            .reduce(|a, b| a || b)
    }

    /// The devices, with their ids.
    fn devices_mut(&mut self) -> impl Iterator<Item = (u32, &mut device::Device)> {
        self.objects.iter_mut().enumerate().filter_map(|(i, o)| {
            let d = o.as_mut()?.device.as_mut()?;
            Some((i as u32 + 1, d))
        })
    }
}

fn state(cpu: &mut Cpu) -> &mut State {
    &mut cpu.bus.win32.dinput
}

/// A mouse device acquired in the foreground, exclusively or not, on no
/// window and with an empty data format, for tests of what reads the
/// devices: its id.
#[cfg(test)]
pub fn acquired_mouse(cpu: &mut Cpu, exclusive: bool) -> u32 {
    let mut device = device::Device::new(0, objects::MOUSE, (0, 0));
    device.coop = device::DISCL_FOREGROUND
        | if exclusive {
            device::DISCL_EXCLUSIVE
        } else {
            device::DISCL_NONEXCLUSIVE
        };
    device.acquired = true;
    device.format = Some(objects::Format::default());
    state(cpu).add(Object {
        device: Some(device),
        ..Object::default()
    })
}

fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("DINPUT is a built-in DLL")
}

fn dll8_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL8.name)
        .expect("DINPUT8 is a built-in DLL")
}

/// The interface `this` is, if it is DINPUT's or DINPUT8's: its vtable's
/// place, which is the same in both, and the object's id.
fn interface_of(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    com::interface_of(cpu, dll_index(), this).or_else(|| com::interface_of(cpu, dll8_index(), this))
}

/// Whether the object `id` is DirectInput 8's: its interface is in
/// DINPUT8's image.
fn is_eight(cpu: &mut Cpu, id: u32) -> bool {
    let Some(this) = state(cpu).object(id).map(|o| o.this) else {
        return false;
    };
    com::interface_of(cpu, dll8_index(), this).is_some()
}

/// The DirectInput version the object `id` was made for (0 before
/// Initialize).
fn version_of(cpu: &mut Cpu, id: u32) -> u32 {
    state(cpu).object(id).map_or(0, |o| o.version)
}

/// The object whose interface `this` is, if it is one of DINPUT's or
/// DINPUT8's with the vtable `vtable` or its Unicode form: its id.
fn object_of(cpu: &mut Cpu, this: u32, vtable: usize) -> Option<u32> {
    match interface_of(cpu, this)? {
        // A device's interface needs a device: the id in a forged one may
        // be that of the DirectInput object.
        (v, id)
            if v % WIDE == vtable
                && state(cpu)
                    .object(id)
                    .is_some_and(|o| vtable != DEVICE || o.device.is_some()) =>
        {
            Some(id)
        }
        _ => None,
    }
}

/// Whether `this` is a Unicode interface.
fn is_wide(cpu: &mut Cpu, this: u32) -> bool {
    interface_of(cpu, this).is_some_and(|(v, _)| v >= WIDE)
}

/// A new object of the running process, with one reference, DINPUT8's
/// if `eight`: its interface, the Unicode one if `wide`, or None when
/// the heap is full.
fn new_object(
    cpu: &mut Cpu,
    vtable: usize,
    eight: bool,
    version: u32,
    device: Option<device::Device>,
    wide: bool,
) -> Option<u32> {
    let pid = super::user32::current_pid(cpu);
    let id = state(cpu).add(Object {
        pid,
        refs: 1,
        version,
        device,
        ..Object::default()
    });
    let dll = if eight { dll8_index() } else { dll_index() };
    let Some(this) = com::new_interface(cpu, dll, vtable, id, 0) else {
        state(cpu).objects[id as usize - 1] = None;
        return None;
    };
    if let Some(o) = state(cpu).object_mut(id) {
        o.this = this;
    }
    if !wide {
        return Some(this);
    }
    let Some(it) = interface(cpu, id, true) else {
        // Undone as the failure above is, without `release_object`: a
        // device's parent hasn't had the reference yet that `destroyed`
        // would take away.
        com::free_interface(cpu, this);
        state(cpu).objects[id as usize - 1] = None;
        return None;
    };
    Some(it)
}

/// The interface of the object `id`, the Unicode one if `wide`, which is
/// made when it is first asked for; None when the heap is full.
fn interface(cpu: &mut Cpu, id: u32, wide: bool) -> Option<u32> {
    let o = state(cpu).object(id)?;
    if !wide {
        return Some(o.this);
    }
    if *o.wide != 0 {
        return Some(*o.wide);
    }
    let role = if o.device.is_some() {
        DEVICE
    } else {
        DIRECT_INPUT
    };
    let vtable = WIDE + role;
    let dll = if is_eight(cpu, id) {
        dll8_index()
    } else {
        dll_index()
    };
    let it = com::new_interface(cpu, dll, vtable, id, 0)?;
    if let Some(o) = state(cpu).object_mut(id) {
        *o.wide = it;
    }
    Some(it)
}

/// Take a reference of the object `id` away: it goes with the last one.
/// The count left.
fn release_object(cpu: &mut Cpu, id: u32) -> u32 {
    let Some(o) = state(cpu).object_mut(id) else {
        return 0;
    };
    o.refs = o.refs.saturating_sub(1);
    if o.refs > 0 {
        return o.refs;
    }
    let (this, wide) = (o.this, *o.wide);
    if let Some(d) = state(cpu).objects[id as usize - 1]
        .take()
        .and_then(|o| o.device)
    {
        device::destroyed(cpu, d);
    }
    com::free_interface(cpu, this);
    if wide != 0 {
        com::free_interface(cpu, wide);
    }
    0
}

/// A process ended: its objects go, with what they held. Their blocks
/// went with its memory.
pub fn process_ended(cpu: &mut Cpu, pid: u32, _tids: &[u32]) {
    for i in 0..state(cpu).objects.len() {
        let mine = state(cpu).objects[i].as_ref().is_some_and(|o| o.pid == pid);
        if !mine {
            continue;
        }
        if let Some(mut d) = state(cpu).objects[i].take().and_then(|o| o.device) {
            // Its DirectInput object is the process's too.
            d.parent = 0;
            device::destroyed(cpu, d);
        }
    }
}

/// Whether DirectInput takes `version` from the instance `hinst`, or
/// the error it gives; DirectInput 8 (`eight`) takes 800h alone, and
/// earlier versions are too old for it.
fn check_version(hinst: u32, version: u32, eight: bool) -> Result<(), u32> {
    if hinst == 0 {
        Err(DIERR_INVALIDPARAM)
    } else if version == 0 {
        Err(DIERR_NOTINITIALIZED)
    } else if eight {
        match version {
            VERSION_8 => Ok(()),
            v if v > VERSION_8 => Err(DIERR_OLDDIRECTINPUTVERSION),
            _ => Err(DIERR_BETADIRECTINPUTVERSION),
        }
    } else if version > 0x700 {
        Err(DIERR_OLDDIRECTINPUTVERSION)
    } else if !VERSIONS.contains(&version) {
        Err(DIERR_BETADIRECTINPUTVERSION)
    } else {
        Ok(())
    }
}

/// Whether `iid` is one of the DirectInput object's interfaces, and
/// whether it is a Unicode one: IDirectInput8A and 8W alone for
/// DirectInput 8's (`eight`). IUnknown is the ANSI interface, as in
/// Wine.
fn direct_input_iid(iid: &Guid, eight: bool) -> Option<bool> {
    let (ansi, wide): (&[Guid], &[Guid]) = if eight {
        (
            &[IID_IUNKNOWN, IID_IDIRECT_INPUT_8A],
            &[IID_IDIRECT_INPUT_8W],
        )
    } else {
        (
            &[
                IID_IUNKNOWN,
                IID_IDIRECT_INPUT_A,
                IID_IDIRECT_INPUT_2A,
                IID_IDIRECT_INPUT_7A,
            ],
            &[
                IID_IDIRECT_INPUT_W,
                IID_IDIRECT_INPUT_2W,
                IID_IDIRECT_INPUT_7W,
            ],
        )
    };
    if ansi.contains(iid) {
        Some(false)
    } else {
        wide.contains(iid).then_some(true)
    }
}

fn result(r: Result<u32, u32>) -> Option<u32> {
    Some(r.unwrap_or_else(|e| e))
}

fn dll_can_unload_now(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_FALSE)
}

fn dll_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::ole32::dll_get_class_object(cpu, DLL.name, args))
}

fn dll_get_class_object_8(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::ole32::dll_get_class_object(cpu, DLL8.name, args))
}

/// The classes DINPUT's DllRegisterServer writes, with their names.
const REGISTERED: [(&str, &str); 2] = [
    (
        "{25E609E0-B259-11CF-BFC7-444553540000}",
        "Microsoft DirectInput",
    ),
    (
        "{25E609E1-B259-11CF-BFC7-444553540000}",
        "Microsoft DirectInputDevice",
    ),
];

/// DINPUT8's.
const REGISTERED_8: [(&str, &str); 2] = [
    (
        "{25E609E4-B259-11CF-BFC7-444553540000}",
        "Microsoft DirectInput8",
    ),
    (
        "{25E609E5-B259-11CF-BFC7-444553540000}",
        "Microsoft DirectInputDevice8",
    ),
];

const E_UNEXPECTED: u32 = 0x8000_FFFF;

/// What DllUnregisterServer returns when a class's key isn't there:
/// ERROR_FILE_NOT_FOUND, as an HRESULT of 2.
const NOT_REGISTERED: u32 = 2;

/// HKEY_CLASSES_ROOT's key in `registry`.
fn classes_root(registry: &mut Registry) -> Option<u32> {
    match registry.open(HKEY_CLASSES_ROOT, 0) {
        Open::Key(key) => Some(key),
        _ => None,
    }
}

/// DllRegisterServer of DINPUT.DLL and DINPUT8.DLL, the same in DirectX
/// 8.0a and 9.0c on Windows 98 SE (fixtures/probe-dx-register-server):
/// each class's key under HKEY_CLASSES_ROOT\CLSID with its name, and its
/// InProcServer32 with the DLL's path and the threading model "Both",
/// written over what those values held, and the keys' other values and
/// subkeys left as they are; S_OK.
fn register(cpu: &mut Cpu, dll: &str, classes: &[(&str, &str)]) -> u32 {
    let registry = registry::get(cpu);
    let Some(root) = classes_root(registry) else {
        return E_UNEXPECTED;
    };
    let path = format!("{}\\{dll}", super::loader::SYSTEM_DIR);
    for (clsid, name) in classes {
        let (class, _) = registry.create(root, &format!("CLSID\\{clsid}"));
        registry.set_value(class, "", REG_SZ, sz(name));
        let (server, _) = registry.create(class, "InProcServer32");
        registry.set_value(server, "", REG_SZ, sz(&path));
        registry.set_value(server, "ThreadingModel", REG_SZ, sz("Both"));
    }
    S_OK
}

/// Their DllUnregisterServer, class by class: ERROR_FILE_NOT_FOUND (2)
/// for a class whose key isn't there; else the class's name, and its
/// server's path and ThreadingModel, go, whatever they hold, then the
/// InProcServer32 key if nothing else is left in it, and the class's
/// key goes with S_OK if nothing is left in it, or stays, and the
/// class's result is the number of values left in it ORed with the
/// number of its subkeys (1 for one of each, 7 for three and five). It
/// returns the last class's result: a missing first class gives S_OK
/// if the second goes (fixtures/probe-dx-register-server; #4855 lists
/// the states the probe didn't set up).
fn unregister(cpu: &mut Cpu, classes: &[(&str, &str)]) -> u32 {
    let registry = registry::get(cpu);
    let Some(root) = classes_root(registry) else {
        return E_UNEXPECTED;
    };
    let mut result = S_OK;
    for (clsid, _) in classes {
        let class = registry
            .child(root, "CLSID")
            .and_then(|all| registry.child(all, clsid));
        let Some(class) = class else {
            result = NOT_REGISTERED;
            continue;
        };
        registry.delete_value(class, "");
        if let Some(server) = registry.child(class, "InProcServer32") {
            registry.delete_value(server, "");
            registry.delete_value(server, "ThreadingModel");
            if registry.is_empty(server) {
                registry.delete(server);
            }
        }
        let (values, subkeys) = registry.counts(class);
        result = values | subkeys;
        if result == 0 {
            registry.delete(class);
        }
    }
    result
}

/// The DirectInput classes of Windows 98 SE with DirectX 9.0c, as its
/// DllRegisterServer writes them, for the registry of a fresh built-in
/// Windows 98, whose DirectX is 9.0c (fixtures/probe-dx-register-server,
/// the first DllUnregisterServer of each DLL). What Windows 95 with
/// DirectX 8.0a has wasn't probed (#4853), so its registry gets none.
pub fn seed(registry: &mut Registry, windows: super::version::WindowsVersion) {
    if !windows.is_98() {
        return;
    }
    let Some(root) = classes_root(registry) else {
        return;
    };
    for (classes, dll) in [(&REGISTERED, DLL.name), (&REGISTERED_8, DLL8.name)] {
        let server = format!("{}\\{dll}", super::loader::SYSTEM_DIR);
        for (clsid, name) in classes {
            let (class, _) = registry.create(root, &format!("CLSID\\{clsid}"));
            registry.set_value(class, "", REG_SZ, sz(name));
            let (key, _) = registry.create(class, "InProcServer32");
            registry.set_value(key, "", REG_SZ, sz(&server));
            registry.set_value(key, "ThreadingModel", REG_SZ, sz("Both"));
        }
    }
}

fn sz(text: &str) -> Vec<u8> {
    let mut data = text.as_bytes().to_vec();
    data.push(0);
    data
}

fn register_server(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(register(cpu, DLL.name, &REGISTERED))
}

fn unregister_server(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(unregister(cpu, &REGISTERED))
}

fn register_server_8(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(register(cpu, DLL8.name, &REGISTERED_8))
}

fn unregister_server_8(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(unregister(cpu, &REGISTERED_8))
}

/// CoCreateInstance's DirectInput object, which needs its Initialize.
fn create_direct_input(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    create_uninitialized(cpu, iid, out, false)
}

/// The same of DINPUT8's.
fn create_direct_input_8(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    create_uninitialized(cpu, iid, out, true)
}

fn create_uninitialized(cpu: &mut Cpu, iid: &Guid, out: u32, eight: bool) -> u32 {
    let Some(wide) = direct_input_iid(iid, eight) else {
        return E_NOINTERFACE;
    };
    let Some(this) = new_object(cpu, DIRECT_INPUT, eight, 0, None, wide) else {
        return E_OUTOFMEMORY;
    };
    if !com::write_out(cpu, out, this) {
        di_release(cpu, &[this]);
        return E_POINTER;
    }
    S_OK
}

/// DirectInputCreateA(hinst, version, out, outer).
fn direct_input_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hinst, version, out, outer) = (args[0], args[1], args[2], args[3]);
    Some(create(
        cpu,
        hinst,
        version,
        &IID_IDIRECT_INPUT_A,
        out,
        outer,
        false,
    ))
}

/// DirectInputCreateW(hinst, version, out, outer): the same with
/// IDirectInputW.
fn direct_input_create_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hinst, version, out, outer) = (args[0], args[1], args[2], args[3]);
    Some(create(
        cpu,
        hinst,
        version,
        &IID_IDIRECT_INPUT_W,
        out,
        outer,
        false,
    ))
}

/// DirectInputCreateEx(hinst, version, iid, out, outer), DirectX 7's.
fn direct_input_create_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hinst, version, iid, out, outer) = (args[0], args[1], args[2], args[3], args[4]);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_POINTER);
    };
    Some(create(cpu, hinst, version, &iid, out, outer, false))
}

/// DirectInput8Create(hinst, version, iid, out, outer), DINPUT8's.
fn direct_input8_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hinst, version, iid, out, outer) = (args[0], args[1], args[2], args[3], args[4]);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_POINTER);
    };
    Some(create(cpu, hinst, version, &iid, out, outer, true))
}

fn create(
    cpu: &mut Cpu,
    hinst: u32,
    version: u32,
    iid: &Guid,
    out: u32,
    outer: u32,
    eight: bool,
) -> u32 {
    if !com::write_out(cpu, out, 0) {
        return E_POINTER;
    }
    if outer != 0 {
        return CLASS_E_NOAGGREGATION;
    }
    let Some(wide) = direct_input_iid(iid, eight) else {
        return E_NOINTERFACE;
    };
    if let Err(e) = check_version(hinst, version, eight) {
        return e;
    }
    match new_object(cpu, DIRECT_INPUT, eight, version, None, wide) {
        Some(this) => {
            com::write_out(cpu, out, this);
            DI_OK
        }
        None => E_OUTOFMEMORY,
    }
}

/// The DirectInput object `this`, and its version (0 before
/// Initialize); or the error a method of it gives.
fn direct_input(cpu: &mut Cpu, this: u32) -> Result<(u32, u32), u32> {
    let id = object_of(cpu, this, DIRECT_INPUT).ok_or(E_POINTER)?;
    Ok((id, version_of(cpu, id)))
}

/// The same, once initialized.
fn initialized(cpu: &mut Cpu, this: u32) -> Result<(u32, u32), u32> {
    match direct_input(cpu, this)? {
        (_, 0) => Err(DIERR_NOTINITIALIZED),
        found => Ok(found),
    }
}

/// IDirectInput::QueryInterface(iid, out).
fn di_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, iid, out) = (args[0], args[1], args[2]);
    let r = (|| {
        let (id, _) = direct_input(cpu, this)?;
        let iid = Guid::read(cpu, iid).ok_or(E_POINTER)?;
        if !com::write_out(cpu, out, 0) {
            return Err(E_POINTER);
        }
        let eight = is_eight(cpu, id);
        let wide = direct_input_iid(&iid, eight).ok_or(E_NOINTERFACE)?;
        let it = interface(cpu, id, wide).ok_or(E_OUTOFMEMORY)?;
        if let Some(o) = state(cpu).object_mut(id) {
            o.refs += 1;
        }
        com::write_out(cpu, out, it);
        Ok(S_OK)
    })();
    result(r)
}

fn di_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = object_of(cpu, args[0], DIRECT_INPUT) else {
        return Some(0);
    };
    let o = state(cpu).object_mut(id)?;
    o.refs += 1;
    Some(o.refs)
}

fn di_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = object_of(cpu, args[0], DIRECT_INPUT) else {
        return Some(0);
    };
    Some(release_object(cpu, id))
}

/// IDirectInput::CreateDevice(guid, out, outer).
fn di_create_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, guid, out, outer) = (args[0], args[1], args[2], args[3]);
    result(create_device(cpu, this, guid, None, out, outer))
}

/// IDirectInput7::CreateDeviceEx(guid, iid, out, outer).
fn di_create_device_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, guid, iid, out, outer) = (args[0], args[1], args[2], args[3], args[4]);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_POINTER);
    };
    result(create_device(cpu, this, guid, Some(&iid), out, outer))
}

/// A device of the DirectInput object `this`, with the interface `iid`,
/// or with the one its CreateDevice gives for None: the Unicode one of a
/// Unicode `this`.
fn create_device(
    cpu: &mut Cpu,
    this: u32,
    guid: u32,
    iid: Option<&Guid>,
    out: u32,
    outer: u32,
) -> Result<u32, u32> {
    let (id, version) = direct_input(cpu, this)?;
    let guid = Guid::read(cpu, guid);
    if !com::write_out(cpu, out, 0) {
        return Err(E_POINTER);
    }
    let guid = guid.ok_or(E_POINTER)?;
    if version == 0 {
        return Err(DIERR_NOTINITIALIZED);
    }
    if outer != 0 {
        return Err(CLASS_E_NOAGGREGATION);
    }
    let eight = is_eight(cpu, id);
    let wide = match iid {
        Some(iid) => device::device_interface(iid, eight).ok_or(E_NOINTERFACE)?,
        None => is_wide(cpu, this),
    };
    let kind = objects::kind_of(cpu, &guid, version).ok_or(DIERR_DEVICENOTREG)?;
    let device = device::Device::new(id, kind, objects::shape(cpu, kind, eight));
    let this = new_object(cpu, DEVICE, eight, version, Some(device), wide).ok_or(E_OUTOFMEMORY)?;
    if let Some(o) = state(cpu).object_mut(id) {
        o.refs += 1;
    }
    com::write_out(cpu, out, this);
    Ok(DI_OK)
}

/// IDirectInput::GetDeviceStatus(guid): DI_OK for a device that is
/// there.
fn di_get_device_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = (|| {
        let (_, version) = initialized(cpu, args[0])?;
        let guid = Guid::read(cpu, args[1]).ok_or(E_POINTER)?;
        objects::kind_of(cpu, &guid, version).ok_or(DIERR_DEVICENOTREG)?;
        Ok(DI_OK)
    })();
    result(r)
}

/// IDirectInput::RunControlPanel(hwnd, flags): there is no control panel
/// to run.
fn di_run_control_panel(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = (|| {
        initialized(cpu, args[0])?;
        if args[2] != 0 {
            return Err(DIERR_INVALIDPARAM);
        }
        Ok(DI_OK)
    })();
    result(r)
}

/// IDirectInput::Initialize(hinst, version).
fn di_initialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = (|| {
        let (id, _) = direct_input(cpu, args[0])?;
        check_version(args[1], args[2], is_eight(cpu, id))?;
        if let Some(o) = state(cpu).object_mut(id) {
            o.version = args[2];
        }
        Ok(DI_OK)
    })();
    result(r)
}

/// IDirectInput2::FindDevice(class, name, out): it finds HID devices by
/// their names, and the emulated PC has none.
fn di_find_device(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = (|| {
        initialized(cpu, args[0])?;
        Guid::read(cpu, args[1]).ok_or(E_POINTER)?;
        if args[2] == 0 || args[3] == 0 {
            return Err(E_POINTER);
        }
        Err(DIERR_DEVICENOTREG)
    })();
    result(r)
}

/// IDirectInput8::ConfigureDevices(callback, params, flags, ref), which
/// shows the action maps for the user to change: it isn't there
/// (DIERR_UNSUPPORTED, which is E_NOTIMPL).
fn di_configure_devices(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let r = (|| {
        initialized(cpu, args[0])?;
        Err(DIERR_UNSUPPORTED)
    })();
    result(r)
}

crate::state_fields!(Object {
    pid,
    this,
    wide,
    refs,
    version,
    device
});
crate::state_fields!(State {
    objects,
    sequence,
    mouse,
    owners,
    maps
});

#[cfg(test)]
mod registration_tests {
    use super::*;

    /// The name and InProcServer32 values of `clsid`'s key, or None
    /// when the key isn't there.
    fn class(cpu: &mut Cpu, clsid: &str) -> Option<(String, String, String)> {
        let registry = registry::get(cpu);
        let root = classes_root(registry).unwrap();
        let class = registry.find(root, &format!("CLSID\\{clsid}"))?;
        let server = registry.child(class, "InProcServer32").unwrap();
        let text = |key, name| {
            let data = &registry.value(key, name).unwrap().data;
            String::from_utf8(data.strip_suffix(&[0]).unwrap().to_vec()).unwrap()
        };
        Some((
            text(class, ""),
            text(server, ""),
            text(server, "ThreadingModel"),
        ))
    }

    /// Set the string value `name` of the key at `path` under
    /// HKEY_CLASSES_ROOT, made if it isn't there.
    fn set(cpu: &mut Cpu, path: &str, name: &str, data: &str) {
        let registry = registry::get(cpu);
        let root = classes_root(registry).unwrap();
        let (key, _) = registry.create(root, path);
        registry.set_value(key, name, REG_SZ, sz(data));
    }

    /// Delete the key at `path` under HKEY_CLASSES_ROOT.
    fn delete(cpu: &mut Cpu, path: &str) {
        let registry = registry::get(cpu);
        let root = classes_root(registry).unwrap();
        let key = registry.find(root, path).unwrap();
        registry.delete(key);
    }

    /// Whether the key at `path` under HKEY_CLASSES_ROOT is there.
    fn exists(cpu: &mut Cpu, path: &str) -> bool {
        let registry = registry::get(cpu);
        let root = classes_root(registry).unwrap();
        registry.find(root, path).is_some()
    }

    /// What fixtures/probe-dx-register-server shows DirectX 9.0c's
    /// DINPUT.DLL and DINPUT8.DLL do on Windows 98 SE, case by case.
    #[test]
    fn registration_writes_and_removes_the_classes() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.os = super::super::version::WindowsVersion::Win98Se;
        type Call = fn(&mut Cpu, &[u32]) -> Option<u32>;
        let dlls: [(Call, Call, &[(&str, &str)], &str); 2] = [
            (
                register_server,
                unregister_server,
                &REGISTERED,
                "C:\\WINDOWS\\SYSTEM\\DINPUT.DLL",
            ),
            (
                register_server_8,
                unregister_server_8,
                &REGISTERED_8,
                "C:\\WINDOWS\\SYSTEM\\DINPUT8.DLL",
            ),
        ];
        for (register, unregister, classes, path) in dlls {
            let check = |cpu: &mut Cpu| {
                for (clsid, name) in classes {
                    let want = (name.to_string(), path.to_string(), "Both".to_string());
                    assert_eq!(class(cpu, clsid), Some(want), "{clsid}");
                }
            };
            let first = format!("CLSID\\{}", classes[0].0);
            let second = format!("CLSID\\{}", classes[1].0);
            // DirectX's setup left the classes: the first unregistering
            // takes them out, a second finds none.
            check(&mut cpu);
            assert_eq!(unregister(&mut cpu, &[]), Some(S_OK));
            for (clsid, _) in classes {
                assert_eq!(class(&mut cpu, clsid), None, "{clsid}");
            }
            assert_eq!(unregister(&mut cpu, &[]), Some(NOT_REGISTERED));
            for _ in 0..2 {
                assert_eq!(register(&mut cpu, &[]), Some(S_OK));
                check(&mut cpu);
            }
            // Registering writes over the values it writes and leaves
            // the others.
            set(&mut cpu, &first, "", "Probe name");
            set(&mut cpu, &first, "ProbeValue", "probe");
            set(&mut cpu, &format!("{first}\\InProcServer32"), "", "C:\\PROBE.DLL");
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            check(&mut cpu);
            // Unregistering leaves a key with values or keys it didn't
            // write, and gives the last class's result: 2 when it is
            // missing.
            delete(&mut cpu, &second);
            assert_eq!(unregister(&mut cpu, &[]), Some(NOT_REGISTERED));
            assert!(exists(&mut cpu, &first));
            assert!(!exists(&mut cpu, &format!("{first}\\InProcServer32")));
            let registry = registry::get(&mut cpu);
            let root = classes_root(registry).unwrap();
            let key = registry.find(root, &first).unwrap();
            assert!(registry.value(key, "").is_none());
            assert!(registry.value(key, "ProbeValue").is_some());
            // A missing first class: S_OK once the second goes.
            delete(&mut cpu, &first);
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            delete(&mut cpu, &first);
            assert_eq!(unregister(&mut cpu, &[]), Some(S_OK));
            assert!(!exists(&mut cpu, &second));
            // A last class with something of its own stays, and gives
            // the number of values left in it ORed with its subkeys'.
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            set(&mut cpu, &format!("{second}\\ProbeKey"), "", "probe");
            assert_eq!(unregister(&mut cpu, &[]), Some(1));
            assert!(!exists(&mut cpu, &first));
            assert!(exists(&mut cpu, &format!("{second}\\ProbeKey")));
            delete(&mut cpu, &second);
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            let server = format!("{second}\\InProcServer32");
            set(&mut cpu, &server, "ProbeValue", "probe");
            assert_eq!(unregister(&mut cpu, &[]), Some(1));
            assert!(exists(&mut cpu, &server));
            delete(&mut cpu, &second);
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            set(&mut cpu, &server, "ProbeValue", "probe");
            set(&mut cpu, &second, "ProbeValue", "probe");
            set(&mut cpu, &format!("{second}\\ProbeKey"), "", "probe");
            assert_eq!(unregister(&mut cpu, &[]), Some(3));
            delete(&mut cpu, &second);
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            for n in 1..=3 {
                set(&mut cpu, &second, &format!("ProbeValue{n}"), "probe");
            }
            for n in 1..=5 {
                set(&mut cpu, &format!("{second}\\ProbeKey{n}"), "", "probe");
            }
            assert_eq!(unregister(&mut cpu, &[]), Some(7));
            delete(&mut cpu, &second);
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            set(&mut cpu, &second, "ProbeValue", "probe");
            set(&mut cpu, &format!("{second}\\ProbeKey"), "", "probe");
            assert_eq!(unregister(&mut cpu, &[]), Some(1));
            delete(&mut cpu, &second);
            // Another server's name, path and threading model go too.
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            set(&mut cpu, &first, "", "Probe name");
            set(&mut cpu, &format!("{first}\\InProcServer32"), "", "C:\\PROBE.DLL");
            assert_eq!(unregister(&mut cpu, &[]), Some(S_OK));
            assert!(!exists(&mut cpu, &first));
            assert_eq!(register(&mut cpu, &[]), Some(S_OK));
            check(&mut cpu);
        }
    }

    /// A fresh registry of the built-in Windows 98 SE has the DirectInput
    /// classes that DirectX 9.0c leaves (fixtures/probe-dx-register-
    /// server); Windows 95's has none, a choice no probe backs (#4853);
    /// a saved registry keeps the classes DllUnregisterServer deleted
    /// deleted.
    #[test]
    fn a_fresh_registry_has_the_directinput_classes() {
        use super::super::version::WindowsVersion;
        let system = "C:\\WINDOWS\\SYSTEM";
        let want = |name: &str, file: &str| {
            Some((name.to_string(), format!("{system}\\{file}"), "Both".to_string()))
        };
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.os = WindowsVersion::Win98Se;
        assert_eq!(class(&mut cpu, REGISTERED[0].0), want("Microsoft DirectInput", "DINPUT.DLL"));
        assert_eq!(
            class(&mut cpu, REGISTERED_8[1].0),
            want("Microsoft DirectInputDevice8", "DINPUT8.DLL")
        );
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.os = WindowsVersion::Win95;
        assert_eq!(class(&mut cpu, REGISTERED[0].0), None);
        let mut saved = registry::Registry::seeded(Some(""), WindowsVersion::Win98Se);
        let root = classes_root(&mut saved).unwrap();
        assert!(saved.find(root, &format!("CLSID\\{}", REGISTERED[0].0)).is_none());
    }
}
