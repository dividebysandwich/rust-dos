//! The devices DirectInput has and the objects they are made of: the
//! keyboard's keys, the mouse's axes and buttons, a joystick's axes and
//! buttons; and data formats, which say where each object's value goes
//! in what GetDeviceState fills.
//!
//! The keyboard's objects are its keys, by their DIK codes, which are
//! the scan codes of the 8042 with 80h on for the extended ones (E0).
//! The mouse has two relative axes and three buttons, as the emulated
//! PS/2 mouse has no wheel. A joystick has the axes and buttons its
//! layout on the game port gives it (joystick.rs): X and Y, and Z and
//! Rz for the second stick of a four-axis one; it has no POV.

use super::DIERR_INVALIDPARAM;
use crate::cpu::Cpu;
use crate::win32::com::{E_POINTER, Guid};
use crate::win32::user32::input::key_name_text;

/// What a device is: its `kind`.
pub const KEYBOARD: u32 = 1;
pub const MOUSE: u32 = 2;
/// A joystick, with its index on the game port added.
pub const JOYSTICK: u32 = 0x10;

/// The object types (DIDFT_).
pub const DIDFT_RELAXIS: u32 = 0x01;
pub const DIDFT_ABSAXIS: u32 = 0x02;
pub const DIDFT_AXIS: u32 = 0x03;
pub const DIDFT_PSHBUTTON: u32 = 0x04;
pub const DIDFT_BUTTON: u32 = 0x0C;
pub const DIDFT_POV: u32 = 0x10;
const DIDFT_ANYINSTANCE: u32 = 0x00FF_FF00;
/// DirectX 3's DIDFT_ANYINSTANCE, from when instances had 8 bits: the
/// data formats of its dinput.lib (c_dfDIMouse) have it, and later
/// DirectInputs take it for any instance too.
const DIDFT_ANYINSTANCE_3: u32 = 0x0000_FF00;
const DIDFT_FFACTUATOR: u32 = 0x0100_0000;
const DIDFT_FFEFFECTTRIGGER: u32 = 0x0200_0000;
const DIDFT_OPTIONAL: u32 = 0x8000_0000;

/// DIDATAFORMAT's flags.
pub const DIDF_ABSAXIS: u32 = 1;
pub const DIDF_RELAXIS: u32 = 2;

const DIDOI_ASPECTPOSITION: u32 = 0x100;

const fn guid(d1: u32, d2: u16, d3: u16) -> Guid {
    Guid::new(d1, d2, d3, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0])
}

pub const GUID_SYS_MOUSE: Guid = guid(0x6F1D_2B60, 0xD5A0, 0x11CF);
pub const GUID_SYS_KEYBOARD: Guid = guid(0x6F1D_2B61, 0xD5A0, 0x11CF);
const GUID_JOYSTICK: Guid = guid(0x6F1D_2B70, 0xD5A0, 0x11CF);
const GUID_X_AXIS: Guid = guid(0xA36D_02E0, 0xC9F3, 0x11CF);
const GUID_Y_AXIS: Guid = guid(0xA36D_02E1, 0xC9F3, 0x11CF);
const GUID_Z_AXIS: Guid = guid(0xA36D_02E2, 0xC9F3, 0x11CF);
const GUID_RZ_AXIS: Guid = guid(0xA36D_02E3, 0xC9F3, 0x11CF);
const GUID_BUTTON: Guid = guid(0xA36D_02F0, 0xC9F3, 0x11CF);
const GUID_POV: Guid = guid(0xA36D_02F2, 0xC9F3, 0x11CF);
const GUID_KEY: Guid = guid(0x5572_8220, 0xD33C, 0x11CF);

/// The instance GUID of the joystick `index`: rust-dos's own, as each
/// Windows installation makes its own.
fn joystick_guid(index: u32) -> Guid {
    guid(0x6F1D_2B71 + index, 0xD5A0, 0x11CF)
}

/// The keys of the keyboard, by their DIK codes: the 128 that DirectX
/// 8.0a and 9.0c give a PS/2 keyboard on Windows 98 SE, the 102nd key,
/// the Brazilian keyboard's two (73h and 7Eh), the power keys and the
/// multimedia keys included (fixtures/probe-dinput-key-names). DirectX
/// 9.0c's DirectInput 8 leaves out the Brazilian keyboard's two, and
/// Windows 98 SE's own DirectX 6.1 the multimedia keys.
static KEYS: &[u8] = &[
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10,
    0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20,
    0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30,
    0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x53, 0x56, 0x57, 0x58, 0x73, 0x7E, 0x90, 0x99, 0x9C, 0x9D, 0xA0, 0xA1, 0xA2, 0xA4,
    0xAE, 0xB0, 0xB2, 0xB5, 0xB7, 0xB8, 0xC5, 0xC7, 0xC8, 0xC9, 0xCB, 0xCD, 0xCF, 0xD0, 0xD1, 0xD2,
    0xD3, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xE3, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED,
];

/// The keys' names, by their DIK codes, as DirectInput gives them on
/// Windows 98 SE: the same in its own DirectX 6.1, in 8.0a and in 9.0c,
/// for DirectInput 3 and 5 alike (fixtures/probe-dinput-key-names). They
/// are DirectInput's own, not GetKeyNameText's: games find their keys by
/// them, as Heavy Gear II finds "Numpad 8" and "Up Arrow" from its
/// bindings file. The keys that type a character are named after it, in
/// `key_name`.
static KEY_NAMES: &[(u8, &str)] = &[
    (0x01, "Escape"),
    (0x0E, "Backspace"),
    (0x0F, "Tab"),
    (0x1C, "Enter"),
    (0x1D, "Left Ctrl"),
    (0x2A, "Left Shift"),
    (0x36, "Right Shift"),
    (0x37, "Numpad *"),
    (0x38, "Left Alt"),
    (0x39, "Space"),
    (0x3A, "CapsLock"),
    (0x45, "NumLock"),
    (0x46, "ScrollLock"),
    (0x47, "Numpad 7"),
    (0x48, "Numpad 8"),
    (0x49, "Numpad 9"),
    (0x4A, "Numpad -"),
    (0x4B, "Numpad 4"),
    (0x4C, "Numpad 5"),
    (0x4D, "Numpad 6"),
    (0x4E, "Numpad +"),
    (0x4F, "Numpad 1"),
    (0x50, "Numpad 2"),
    (0x51, "Numpad 3"),
    (0x52, "Numpad 0"),
    (0x53, "Numpad ."),
    (0x56, "OEM Key 102"),
    (0x57, "F11"),
    (0x58, "F12"),
    (0x73, "Non-US / ?"),
    (0x7E, "Non-US Numpad ."),
    (0x90, "Prev Track"),
    (0x99, "Next Track"),
    (0x9C, "Numpad Enter"),
    (0x9D, "Right Ctrl"),
    (0xA0, "Mute"),
    (0xA1, "Calculator"),
    (0xA2, "Play/Pause"),
    (0xA4, "Media Stop"),
    (0xAE, "Volume -"),
    (0xB0, "Volume +"),
    (0xB2, "Web/Home"),
    (0xB5, "Numpad /"),
    (0xB7, "SysRq"),
    (0xB8, "Right Alt"),
    (0xC5, "Pause"),
    (0xC7, "Home"),
    (0xC8, "Up Arrow"),
    (0xC9, "PgUp"),
    (0xCB, "Left Arrow"),
    (0xCD, "Right Arrow"),
    (0xCF, "End"),
    (0xD0, "Down Arrow"),
    (0xD1, "PgDn"),
    (0xD2, "Insert"),
    (0xD3, "Delete"),
    (0xDB, "Left Win"),
    (0xDC, "Right Win"),
    (0xDD, "AppMenu"),
    (0xDE, "Power"),
    (0xDF, "Sleep"),
    (0xE3, "Wake"),
    (0xE5, "Search"),
    (0xE6, "Favorites"),
    (0xE7, "Refresh"),
    (0xE8, "Web Stop"),
    (0xE9, "Forward"),
    (0xEA, "Back"),
    (0xEB, "My Computer"),
    (0xEC, "Mail"),
    (0xED, "Media"),
];

/// The name of the key `dik` that DirectInput 3 to 7 give: KEY_NAMES's,
/// else the character the key types on a US keyboard, as "Q" or "[",
/// which is what Windows 98 SE gives for the other keys, F1 to F10
/// included.
fn key_name(dik: u8) -> Option<String> {
    if let Some(&(_, name)) = KEY_NAMES.iter().find(|&&(k, _)| k == dik) {
        return Some(name.to_string());
    }
    match dik {
        0x3B..=0x44 => Some(format!("F{}", dik - 0x3A)),
        0x02..=0x0D | 0x10..=0x1B | 0x1E..=0x29 | 0x2B..=0x35 => {
            const ROWS: &[(u8, &[u8])] = &[
                (0x02, b"1234567890-="),
                (0x10, b"QWERTYUIOP[]"),
                (0x1E, b"ASDFGHJKL;'`"),
                (0x2B, b"\\ZXCVBNM,./"),
            ];
            let &(first, row) = ROWS.iter().rev().find(|&&(first, _)| dik >= first)?;
            row.get((dik - first) as usize).map(|&c| (c as char).to_string())
        }
        _ => None,
    }
}

/// The name of the key `dik` that DirectInput 8 gives: GetKeyNameText's
/// name of its scan code, NumLock's and Pause's swapped as in
/// `scan_code`. The keys GetKeyNameText doesn't name, and the
/// multimedia keys, have DirectInput's own names, as in the earlier
/// versions, but for the Windows keys and the Application key, which
/// have names of their own here (DirectX 8.0a and 9.0c on Windows 98
/// SE, fixtures/probe-dinput-key-names).
fn key_name_8(dik: u8) -> Option<String> {
    let text = match dik {
        0x45 => key_name_text(0x45, true),
        0xC5 => key_name_text(0x45, false),
        // The multimedia keys, whose scan codes are those of letters
        // with E0 before them: GetKeyNameText names them after the
        // letter, and DirectInput 8 by DirectInput's names.
        0x90 | 0x99 | 0xA0..=0xA4 | 0xAE | 0xB0 | 0xB2 => None,
        _ => key_name_text(dik & 0x7F, dik & 0x80 != 0),
    };
    text.or_else(|| match dik {
        0xB7 => Some("SysRq".to_string()),
        0xDB => Some("Left Windows".to_string()),
        0xDC => Some("Right Windows".to_string()),
        0xDD => Some("Application".to_string()),
        _ => key_name(dik),
    })
}

/// The keys of the keyboard that states saved before W32 version 202
/// have: an enhanced 101-key keyboard with the three Windows keys. A
/// device keeps them, so the places that its data format and
/// DIPROP_APPDATA saved stay those of the same keys.
static OLD_KEYS: &[u8] = &[
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10,
    0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20,
    0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30,
    0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x53, 0x57, 0x58, 0x9C, 0x9D, 0xB5, 0xB7, 0xB8, 0xC5, 0xC7, 0xC8, 0xC9, 0xCB, 0xCD,
    0xCF, 0xD0, 0xD1, 0xD2, 0xD3, 0xDB, 0xDC, 0xDD,
];

/// The keys of a keyboard device whose shape has `count` keys: 128,
/// 126 without the Brazilian keyboard's two, or OLD_KEYS's 104.
fn keys(count: u32) -> Vec<u8> {
    match count as usize {
        n if n == OLD_KEYS.len() => OLD_KEYS.to_vec(),
        126 => KEYS.iter().copied().filter(|&k| k != 0x73 && k != 0x7E).collect(),
        _ => KEYS.to_vec(),
    }
}

/// The place of the key `dik` among the objects of a keyboard device
/// whose shape has `count` keys.
pub fn key_index(count: u32, dik: u8) -> Option<usize> {
    keys(count).iter().position(|&k| k == dik)
}

/// An object of a device.
#[derive(Clone, Copy, Debug)]
pub struct Obj {
    pub guid: Guid,
    /// Where its value is in the device's own data format (DIMOUSESTATE,
    /// DIJOYSTATE, the 256 keys).
    pub ofs: u32,
    /// Its type and instance (dwType).
    pub ty: u32,
    pub flags: u32,
}

impl Obj {
    pub fn is_axis(&self) -> bool {
        self.ty & DIDFT_AXIS != 0
    }

    pub fn is_button(&self) -> bool {
        self.ty & DIDFT_BUTTON != 0
    }

    pub fn instance(&self) -> u32 {
        self.ty >> 8 & 0xFFFF
    }
}

const fn make(guid: Guid, ofs: u32, ty: u32, instance: u32, flags: u32) -> Obj {
    Obj {
        guid,
        ofs,
        ty: ty | instance << 8,
        flags,
    }
}

/// A joystick's axes, in the order it has them, and where DIJOYSTATE
/// has each.
const JOYSTICK_AXES: [(Guid, u32, &str); 4] = [
    (GUID_X_AXIS, 0, "X Axis"),
    (GUID_Y_AXIS, 4, "Y Axis"),
    (GUID_Z_AXIS, 8, "Z Axis"),
    (GUID_RZ_AXIS, 20, "Z Rotation"),
];

/// The objects of a device of `kind` with `shape` (a joystick's axes and
/// buttons).
pub fn objects(kind: u32, shape: (u32, u32)) -> Vec<Obj> {
    match kind {
        KEYBOARD => keys(shape.1)
            .into_iter()
            .map(|k| make(GUID_KEY, k as u32, DIDFT_PSHBUTTON, k as u32, 0))
            .collect(),
        MOUSE => {
            let mut list = vec![
                make(GUID_X_AXIS, 0, DIDFT_RELAXIS, 0, 0),
                make(GUID_Y_AXIS, 4, DIDFT_RELAXIS, 1, 0),
            ];
            for b in 0..3 {
                list.push(make(GUID_BUTTON, 12 + b, DIDFT_PSHBUTTON, 3 + b, 0));
            }
            list
        }
        _ => {
            let (axes, buttons) = shape;
            let mut list: Vec<Obj> = JOYSTICK_AXES[..axes.min(4) as usize]
                .iter()
                .enumerate()
                .map(|(i, &(g, ofs, _))| {
                    make(g, ofs, DIDFT_ABSAXIS, i as u32, DIDOI_ASPECTPOSITION)
                })
                .collect();
            for b in 0..buttons.min(32) {
                list.push(make(GUID_BUTTON, 48 + b, DIDFT_PSHBUTTON, b, 0));
            }
            list
        }
    }
}

/// The name of the object `obj` of a device of `kind`, made by
/// DirectInput 8 if `eight`: the keys have other names there.
pub fn object_name(kind: u32, obj: &Obj, eight: bool) -> String {
    match kind {
        KEYBOARD => {
            let dik = obj.ofs as u8;
            let name = if eight { key_name_8(dik) } else { key_name(dik) };
            name.unwrap_or_else(|| format!("Key {}", dik))
        }
        MOUSE => match obj.ofs {
            0 => "X Axis".to_string(),
            4 => "Y Axis".to_string(),
            o => format!("Button {}", o - 12),
        },
        _ if obj.is_axis() => JOYSTICK_AXES
            .iter()
            .find(|a| a.1 == obj.ofs)
            .map_or("Axis", |a| a.2)
            .to_string(),
        _ => format!("Button {}", obj.instance() + 1),
    }
}

/// DIPROP_SCANCODE of the key `dik`: its scan code, with E0 in the low
/// byte and the code after it for an extended key. Windows swaps
/// NumLock's and Pause's: NumLock gets Pause's E1 1D 45 and Pause gets
/// 45.
pub fn scan_code(dik: u8) -> u32 {
    match dik {
        0x45 => 0x45_1DE1,
        0xC5 => 0x45,
        k if k < 0x80 => k as u32,
        k => ((k & 0x7F) as u32) << 8 | 0xE0,
    }
}

/// The devices there are, in the order EnumDevices gives them; for
/// DirectInput 3, which has no joysticks, the keyboard and mouse alone.
pub fn present(cpu: &Cpu, version: u32) -> Vec<u32> {
    let mut kinds = vec![MOUSE, KEYBOARD];
    if version >= 0x500 {
        let joysticks = cpu.bus.joystick.joysticks().len() as u32;
        kinds.extend((0..joysticks).map(|i| JOYSTICK + i));
    }
    kinds
}

/// The device whose instance GUID is `guid`, if it is there. A program
/// that passes GUID_Joystick gets the first joystick.
pub fn kind_of(cpu: &Cpu, guid: &Guid, version: u32) -> Option<u32> {
    let guid = if *guid == GUID_JOYSTICK {
        joystick_guid(0)
    } else {
        *guid
    };
    present(cpu, version)
        .into_iter()
        .find(|&k| instance_guid(k) == guid)
}

/// The axes and buttons of a device of `kind`, as it is now, made by
/// DirectInput 8 if `eight`.
pub fn shape(cpu: &Cpu, kind: u32, eight: bool) -> (u32, u32) {
    match kind {
        // DirectX 9.0c's DirectInput 8, under Windows 98 and 98 SE, has
        // two keys fewer than 8.0a's, under Windows 95.
        KEYBOARD => {
            let version = crate::win32::version::current(cpu);
            let nine = crate::win32::version::directx(version).file[1] >= 9;
            (0, if eight && nine { 126 } else { KEYS.len() as u32 })
        }
        MOUSE => (2, 3),
        _ => cpu.bus.joystick.shape((kind - JOYSTICK) as usize),
    }
}

pub fn instance_guid(kind: u32) -> Guid {
    match kind {
        KEYBOARD => GUID_SYS_KEYBOARD,
        MOUSE => GUID_SYS_MOUSE,
        _ => joystick_guid(kind - JOYSTICK),
    }
}

/// DIDEVTYPE_ with its subtype: an enhanced keyboard, a traditional
/// mouse and joystick. DirectInput 8 numbers the types anew
/// (DI8DEVTYPE_): the same devices are 13h, 12h and 14h there, with the
/// same subtypes.
pub fn device_type(kind: u32, version: u32) -> u32 {
    let (keyboard, mouse, joystick) = if version >= 0x800 {
        (0x13, 0x12, 0x14)
    } else {
        (3, 2, 4)
    };
    match kind {
        KEYBOARD => keyboard | 4 << 8,
        MOUSE => mouse | 2 << 8,
        _ => joystick | 2 << 8,
    }
}

/// Whether EnumDevices of DirectInput 8 takes a device of DI8DEVTYPE_
/// `ty` for its `filter`: a class of devices (DI8DEVCLASS_, 0 to 4) or
/// one type (11h to 1Ch). None for a filter that is neither.
pub fn in_class_8(ty: u32, filter: u32) -> Option<bool> {
    let ty = ty & 0xFF;
    Some(match filter {
        // DI8DEVCLASS_ALL.
        0 => true,
        // DI8DEVCLASS_DEVICE: devices of none of the classes below.
        1 => matches!(ty, 0x11 | 0x19 | 0x1B | 0x1C),
        // DI8DEVCLASS_POINTER: mice and screen pointers.
        2 => ty == 0x12 || ty == 0x1A,
        // DI8DEVCLASS_KEYBOARD.
        3 => ty == 0x13,
        // DI8DEVCLASS_GAMECTRL: joysticks, gamepads, wheels, flight
        // controls and first-person controls.
        4 => (0x14..=0x18).contains(&ty),
        0x11..=0x1C => ty == filter,
        _ => return None,
    })
}

/// The size of DIDEVICEINSTANCEA, DirectX 5's and 3's.
pub const INSTANCE_SIZE: u32 = 580;
pub const INSTANCE_SIZE_DX3: u32 = 560;
/// What DIDEVICEINSTANCEW's two names of MAX_PATH WCHARs add.
const INSTANCE_WIDER: u32 = 2 * MAX_PATH;
/// The sizes DIDEVICEINSTANCE has, and whether each is the W form's.
pub const INSTANCE_SIZES: [(u32, bool); 4] = [
    (INSTANCE_SIZE, false),
    (INSTANCE_SIZE_DX3, false),
    (INSTANCE_SIZE + INSTANCE_WIDER, true),
    (INSTANCE_SIZE_DX3 + INSTANCE_WIDER, true),
];

/// The length of the names in the structures, in characters.
const MAX_PATH: u32 = 260;

/// The size of the structure of `size` bytes in its other form: the A
/// one of a W one (`wide`), which has its `names` names in WCHARs.
const fn ansi_size(size: u32, wide: bool, names: u32) -> u32 {
    if wide { size - names * MAX_PATH } else { size }
}

/// The W form of the A structure `a`, whose names of MAX_PATH
/// characters are at `names`, `size` bytes of it: each name's
/// characters as WCHARs, and the size in its first DWORD.
fn widen(a: &[u8], names: &[usize], size: u32) -> Vec<u8> {
    let mut w = Vec::with_capacity(size as usize);
    let mut from = 0;
    for &at in names {
        w.extend_from_slice(&a[from..at]);
        for &c in &a[at..at + MAX_PATH as usize] {
            w.extend_from_slice(&u16::from(c).to_le_bytes());
        }
        from = at + MAX_PATH as usize;
    }
    w.extend_from_slice(&a[from..]);
    w[0..4].copy_from_slice(&size.to_le_bytes());
    w
}

/// The DIDEVICEINSTANCE of a device of `kind` with `shape`, `size` bytes
/// of it, as DirectInput `version` describes it: the W form if `wide`.
pub fn instance(kind: u32, shape: (u32, u32), size: u32, version: u32, wide: bool) -> Vec<u8> {
    let b = instance_a(kind, shape, ansi_size(size, wide, 2), version);
    if wide { widen(&b, &[40, 300], size) } else { b }
}

/// The DIDEVICEINSTANCEA, `size` bytes of it.
fn instance_a(kind: u32, shape: (u32, u32), size: u32, version: u32) -> Vec<u8> {
    let mut b = vec![0u8; size as usize];
    b[0..4].copy_from_slice(&size.to_le_bytes());
    b[4..20].copy_from_slice(&instance_guid(kind).0);
    let product = match kind {
        KEYBOARD | MOUSE => instance_guid(kind),
        _ => GUID_JOYSTICK,
    };
    b[20..36].copy_from_slice(&product.0);
    b[36..40].copy_from_slice(&device_type(kind, version).to_le_bytes());
    let (name, product_name) = match kind {
        KEYBOARD => ("Keyboard".to_string(), "Keyboard".to_string()),
        MOUSE => ("Mouse".to_string(), "Mouse".to_string()),
        _ => (
            format!("Joystick {}", kind - JOYSTICK + 1),
            format!("{}-axis, {}-button joystick", shape.0, shape.1),
        ),
    };
    b[40..40 + name.len()].copy_from_slice(name.as_bytes());
    b[300..300 + product_name.len()].copy_from_slice(product_name.as_bytes());
    if size >= INSTANCE_SIZE {
        // No force feedback driver; the HID usage page and usage of the
        // kind of device.
        let usage: u16 = match kind {
            KEYBOARD => 6,
            MOUSE => 2,
            _ => 4,
        };
        b[576..578].copy_from_slice(&1u16.to_le_bytes());
        b[578..580].copy_from_slice(&usage.to_le_bytes());
    }
    b
}

/// The size of DIDEVICEOBJECTINSTANCEA, DirectX 5's and 3's.
pub const OBJECT_SIZE: u32 = 316;
pub const OBJECT_SIZE_DX3: u32 = 292;
/// The sizes DIDEVICEOBJECTINSTANCE has, and whether each is the W
/// form's, whose name is MAX_PATH WCHARs.
pub const OBJECT_SIZES: [(u32, bool); 4] = [
    (OBJECT_SIZE, false),
    (OBJECT_SIZE_DX3, false),
    (OBJECT_SIZE + MAX_PATH, true),
    (OBJECT_SIZE_DX3 + MAX_PATH, true),
];

/// The DIDEVICEOBJECTINSTANCE of `obj` of a device of `kind`, where the
/// data format has it at `ofs`, `size` bytes of it: the W form if
/// `wide`. `eight` for a device that DirectInput 8 made.
pub fn object_instance(
    kind: u32,
    obj: &Obj,
    ofs: u32,
    size: u32,
    wide: bool,
    eight: bool,
) -> Vec<u8> {
    let b = object_instance_a(kind, obj, ofs, ansi_size(size, wide, 1), eight);
    if wide { widen(&b, &[32], size) } else { b }
}

/// The DIDEVICEOBJECTINSTANCEA, `size` bytes of it.
fn object_instance_a(kind: u32, obj: &Obj, ofs: u32, size: u32, eight: bool) -> Vec<u8> {
    let mut b = vec![0u8; size as usize];
    b[0..4].copy_from_slice(&size.to_le_bytes());
    b[4..20].copy_from_slice(&obj.guid.0);
    b[20..24].copy_from_slice(&ofs.to_le_bytes());
    b[24..28].copy_from_slice(&obj.ty.to_le_bytes());
    b[28..32].copy_from_slice(&obj.flags.to_le_bytes());
    let name = object_name(kind, obj, eight);
    let name = &name.as_bytes()[..name.len().min(259)];
    b[32..32 + name.len()].copy_from_slice(name);
    b
}

/// A data format the program set: how many bytes it has, its flags,
/// where each of the device's objects is in it (`NONE` for those it
/// doesn't have), and the places of the POVs it has that the device
/// doesn't, which are -1.
#[derive(Clone, Debug, Default)]
pub struct Format {
    pub size: u32,
    pub flags: u32,
    pub offsets: Vec<u32>,
    pub povs: Vec<u32>,
}

pub const NONE: u32 = u32::MAX;

impl Format {
    /// The place in `objs` of the object at `ofs`.
    pub fn object_at(&self, ofs: u32) -> Option<usize> {
        self.offsets.iter().position(|&o| o == ofs)
    }
}

/// Whether the format's object of `guid` (None for any) and `ty` names
/// `obj`.
fn names(guid: Option<Guid>, ty: u32, obj: &Obj) -> bool {
    if guid.is_some_and(|g| g != obj.guid) {
        return false;
    }
    let types = ty & 0xFF;
    if types != 0 && obj.ty & types == 0 {
        return false;
    }
    if ty & (DIDFT_FFACTUATOR | DIDFT_FFEFFECTTRIGGER) != 0 {
        return false;
    }
    let instance = ty & DIDFT_ANYINSTANCE;
    instance == DIDFT_ANYINSTANCE
        || instance == DIDFT_ANYINSTANCE_3
        || instance >> 8 == obj.instance()
}

/// Read the DIDATAFORMAT at `at` for a device with the objects `objs`:
/// each of its objects takes the first of the device's that it names
/// and no other took. One the device lacks fails the format unless it
/// is optional.
pub fn read_format(cpu: &mut Cpu, at: u32, objs: &[Obj]) -> Result<Format, u32> {
    if at == 0 {
        return Err(E_POINTER);
    }
    if !cpu.bus.guest_probe(at, 24, false) {
        return Err(DIERR_INVALIDPARAM);
    }
    let w: Vec<u32> = (0..6).map(|i| cpu.bus.guest_read_32(at + 4 * i)).collect();
    let (size, obj_size, flags, data_size, count, list) = (w[0], w[1], w[2], w[3], w[4], w[5]);
    if size != 24 || obj_size != 16 || data_size % 4 != 0 || count > 1024 {
        return Err(DIERR_INVALIDPARAM);
    }
    if flags & !(DIDF_ABSAXIS | DIDF_RELAXIS) != 0 || flags == DIDF_ABSAXIS | DIDF_RELAXIS {
        return Err(DIERR_INVALIDPARAM);
    }
    if count > 0 && !cpu.bus.guest_probe(list, 16 * count as usize, false) {
        return Err(DIERR_INVALIDPARAM);
    }
    let mut format = Format {
        size: data_size,
        flags,
        offsets: vec![NONE; objs.len()],
        povs: Vec::new(),
    };
    for i in 0..count {
        let o: Vec<u32> = (0..4)
            .map(|k| cpu.bus.guest_read_32(list + 16 * i + 4 * k))
            .collect();
        let (guid_at, ofs, ty) = (o[0], o[1], o[2]);
        let guid = if guid_at == 0 {
            None
        } else {
            Some(Guid::read(cpu, guid_at).ok_or(DIERR_INVALIDPARAM)?)
        };
        let found =
            (0..objs.len()).find(|&k| format.offsets[k] == NONE && names(guid, ty, &objs[k]));
        let pov = ty & DIDFT_POV != 0 || guid == Some(GUID_POV);
        let wide = match found {
            Some(k) => !objs[k].is_button(),
            None => ty & (DIDFT_AXIS | DIDFT_POV) != 0 || pov,
        };
        let bytes = if wide { 4 } else { 1 };
        if ofs.checked_add(bytes).is_none_or(|end| end > data_size) || (wide && ofs % 4 != 0) {
            return Err(DIERR_INVALIDPARAM);
        }
        match found {
            Some(k) => format.offsets[k] = ofs,
            None if pov => format.povs.push(ofs),
            None if ty & DIDFT_OPTIONAL != 0 => {}
            None => return Err(DIERR_INVALIDPARAM),
        }
    }
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keyboard's keys and their names, against what DirectX 8.0a's
    /// and 9.0c's DirectInput gave on Windows 98 SE in
    /// fixtures/probe-dinput-key-names: 128 keys, named by DirectInput's
    /// own names in DirectInput 5, as Heavy Gear II's bindings need, and
    /// mostly by GetKeyNameText's in DirectInput 8, where 9.0c has 126.
    /// Taking GetKeyNameText's in every version left the game's keypad
    /// and arrows unbound.
    #[test]
    fn keys_are_named_as_directx_names_them() {
        let logs = [
            (
                include_str!(
                    "../../../fixtures/probe-dinput-key-names/results-win98se-dx8a-86box.txt"
                ),
                128,
            ),
            (
                include_str!(
                    "../../../fixtures/probe-dinput-key-names/results-win98se-dx9c-86box.txt"
                ),
                126,
            ),
        ];
        // "  enum instance 200 type 0000C804 ofs 200 "Up Arrow""
        let names = |part: &str| -> Vec<(u32, String)> {
            part.lines()
                .filter_map(|l| l.trim().strip_prefix("enum instance "))
                .map(|l| {
                    let ofs = l.split(" ofs ").nth(1).expect("ofs");
                    let (ofs, name) = ofs.split_once(' ').expect("name");
                    (ofs.parse().expect("number"), name.trim_matches('"').to_string())
                })
                .collect()
        };
        let ours = |count: u32, eight: bool| -> Vec<(u32, String)> {
            objects(KEYBOARD, (0, count))
                .iter()
                .map(|o| (o.ofs, object_name(KEYBOARD, o, eight)))
                .collect()
        };
        for (log, count_8) in logs {
            let (five, eight) = log.split_once("DirectInput8Create 00000000").expect("both");
            let five = &five[five.rfind("DirectInputCreateA").expect("version 5")..];
            assert_eq!(ours(128, false), names(five));
            assert_eq!(ours(count_8, true), names(eight));
        }
        // A device of a state saved before W32 version 202 keeps its 104
        // keys at their places.
        let old = objects(KEYBOARD, (0, 104));
        assert_eq!(old.len(), 104);
        assert_eq!(key_index(104, 0xC8), Some(92));
        assert_eq!(key_index(128, 0xC8), Some(104));
    }

    #[test]
    fn directx_3s_any_instance_names_any_object() {
        let x = Obj {
            guid: Guid::default(),
            ofs: 0,
            ty: DIDFT_AXIS | 1 << 8,
            flags: 0,
        };
        assert!(names(None, DIDFT_AXIS | DIDFT_ANYINSTANCE, &x));
        assert!(names(None, DIDFT_AXIS | DIDFT_ANYINSTANCE_3, &x));
        assert!(names(None, DIDFT_AXIS | 1 << 8, &x));
        assert!(!names(None, DIDFT_AXIS | 2 << 8, &x));
    }

    #[test]
    fn directinput_8_numbers_the_device_types_anew() {
        assert_eq!(device_type(KEYBOARD, 0x700), 0x403);
        assert_eq!(device_type(MOUSE, 0x700), 0x202);
        assert_eq!(device_type(JOYSTICK, 0x500), 0x204);
        assert_eq!(device_type(KEYBOARD, 0x800), 0x413);
        assert_eq!(device_type(MOUSE, 0x800), 0x212);
        assert_eq!(device_type(JOYSTICK, 0x800), 0x214);
    }

    #[test]
    fn directinput_8_enumerates_by_class_or_type() {
        let (keyboard, mouse, joystick) = (0x413, 0x212, 0x214);
        for ty in [keyboard, mouse, joystick] {
            assert_eq!(in_class_8(ty, 0), Some(true));
            assert_eq!(in_class_8(ty, 1), Some(false));
        }
        assert_eq!(in_class_8(mouse, 2), Some(true));
        assert_eq!(in_class_8(keyboard, 2), Some(false));
        assert_eq!(in_class_8(keyboard, 3), Some(true));
        assert_eq!(in_class_8(joystick, 4), Some(true));
        assert_eq!(in_class_8(mouse, 4), Some(false));
        assert_eq!(in_class_8(keyboard, 0x13), Some(true));
        assert_eq!(in_class_8(keyboard, 0x12), Some(false));
        // DirectInput 7's DIDEVTYPE_ numbers are neither.
        assert_eq!(in_class_8(keyboard, 5), None);
        assert_eq!(in_class_8(keyboard, 0x1D), None);
    }

    #[test]
    fn scan_codes_put_e0_before_an_extended_key() {
        // A, the keypad's Enter, the left arrow and Print Screen.
        assert_eq!(scan_code(0x1E), 0x1E);
        assert_eq!(scan_code(0x9C), 0x1CE0);
        assert_eq!(scan_code(0xCB), 0x4BE0);
        assert_eq!(scan_code(0xB7), 0x37E0);
        // NumLock and Pause, swapped as on Windows.
        assert_eq!(scan_code(0x45), 0x45_1DE1);
        assert_eq!(scan_code(0xC5), 0x45);
    }
}
