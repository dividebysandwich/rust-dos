//! The filter mapper of DirectShow's first versions (CLSID_FilterMapper,
//! IFilterMapper), which DLLs built with their base classes register
//! their filters through. The Indeo 4 codec, IR41_32.AX, asks for it when
//! Age of Empires Gold's setup registers it (#2193). Each mapper's class
//! makes an object with both interfaces, as Windows 98 SE's do
//! (`Kind::Mapper`; `mapper` has IFilterMapper2's methods).
//!
//! The filters go where Windows 98 SE's QUARTZ.DLL puts them, apart from
//! IFilterMapper2's: the name is the default value of
//! `HKCR\Filter\{filter}`, and `HKCR\CLSID\{filter}` has its `Merit` and
//! the `Pins` key. A pin's key under `Pins` has its flags, and under
//! `Types` a key for each major type with one for each minor type in it.
//! What the methods return and write is from two probes
//! (`tests/win32/data/win98-filter-mapper.md`), except where a comment
//! says that it is our own rule. The built-in graph doesn't read these
//! keys.
//!
//! The interface passes its CLSIDs by value, as four double-words each.

use super::device::ansi_at;
use super::mapper::is_mapper;
use super::{E_INVALIDARG, E_NOTIMPL, E_POINTER, S_OK};
use crate::cpu::Cpu;
use crate::win32::com::Guid;
use crate::win32::registry::{self, HKEY_CLASSES_ROOT, Open, REG_DWORD, REG_SZ, Registry};

/// What a call that needs a filter or a pin returns when it isn't there.
const NOT_REGISTERED: u32 = 0x8004_03F2;

/// The GUID passed by value in `args` from `first` on.
fn guid(args: &[u32], first: usize) -> Guid {
    let mut bytes = [0; 16];
    for (to, from) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(&args[first..]) {
        *to = from.to_le_bytes();
    }
    Guid(bytes)
}

/// The registry, and its key HKEY_CLASSES_ROOT.
fn classes(cpu: &mut Cpu) -> (&mut Registry, u32) {
    let registry = registry::get(cpu);
    let Open::Key(root) = registry.open(HKEY_CLASSES_ROOT, 0) else {
        unreachable!("a predefined key is made where it isn't there");
    };
    (registry, root)
}

/// The path of the filter's name's key under HKEY_CLASSES_ROOT.
fn name_path(filter: &Guid) -> String {
    format!("Filter\\{filter}")
}

/// The path of the filter's class's key under HKEY_CLASSES_ROOT.
fn class_path(filter: &Guid) -> String {
    format!("CLSID\\{filter}")
}

/// The path of the filter's pins' key under HKEY_CLASSES_ROOT.
fn pins_path(filter: &Guid) -> String {
    format!("CLSID\\{filter}\\Pins")
}

/// The values RegisterPin writes in a pin's key.
const PIN_VALUES: [&str; 6] = [
    "Direction",
    "IsRendered",
    "AllowedZero",
    "AllowedMany",
    "ConnectsToFilter",
    "ConnectsToPin",
];

/// The key of the filter's pin `name`, if it is there, and whether it is
/// the pins' key itself. RegisterPin writes a pin with an empty name in
/// the pins' key, so an empty name finds that key once it has the pin's
/// `Direction`. The probes didn't call RegisterPinType or UnregisterPin
/// with an empty name: finding that pin like any other is our own rule.
fn find_pin(registry: &Registry, root: u32, filter: &Guid, name: &str) -> Option<(u32, bool)> {
    let pins = registry.find(root, &pins_path(filter))?;
    let pin = registry.find(pins, name)?;
    let in_pins = pin == pins;
    (!in_pins || registry.value(pins, PIN_VALUES[0]).is_some()).then_some((pin, in_pins))
}

/// IFilterMapper::RegisterFilter(this, clsid, Name, dwMerit): the
/// filter's name and merit, and the key its pins go in. A filter that is
/// there already gets the new name and merit, and keeps its pins.
pub fn register_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    let filter = guid(args, 1);
    let Some(name) = ansi_at(cpu, args[5]) else {
        return Some(E_POINTER);
    };
    let (registry, root) = classes(cpu);
    let (key, _) = registry.create(root, &name_path(&filter));
    registry.set_value(key, "", REG_SZ, super::mapper::sz(&name));
    let (key, _) = registry.create(root, &class_path(&filter));
    registry.set_value(key, "Merit", REG_DWORD, args[6].to_le_bytes().to_vec());
    registry.create(root, &pins_path(&filter));
    Some(S_OK)
}

/// IFilterMapper::RegisterFilterInstance(this, clsid, Name, MRId):
/// E_NOTIMPL, as Windows 98 SE's returns.
pub fn register_filter_instance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) || args[5] == 0 || args[6] == 0 {
        return Some(E_POINTER);
    }
    Some(E_NOTIMPL)
}

/// IFilterMapper::RegisterPin(this, Filter, Name, bRendered, bOutput,
/// bZero, bMany, ConnectsToFilter, ConnectsToPin): the pin's key with its
/// flags, each 1 or 0, what it connects to, and the key its types go in.
/// A pin that is there gets the new flags and keeps its types. A pin with
/// an empty name has all of it in the `Pins` key itself. A filter to
/// connect to needs a pin's name, and is written only when it isn't
/// zeros; a pin's name is written when it isn't empty.
///
/// Windows 98 SE refuses all four flags together, and each one alone
/// works. Which pairs it refuses wasn't measured. Refusing a pin that is
/// both rendered and an output, which covers the measured calls, is our
/// own rule: DirectShow says only an input pin is rendered. So is keeping
/// what a pin that is there connects to when the new call gives nothing.
pub fn register_pin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    let filter = guid(args, 1);
    let Some(name) = ansi_at(cpu, args[5]) else {
        return Some(E_POINTER);
    };
    let to_filter = guid(args, 10);
    // NULL is no pin to connect to, as an empty name is; a name that
    // can't be read is refused before anything is written.
    let to_pin = match args[14] {
        0 => None,
        p => match ansi_at(cpu, p) {
            Some(pin) => Some(pin).filter(|pin| !pin.is_empty()),
            None => return Some(E_POINTER),
        },
    };
    let (registry, root) = classes(cpu);
    let Some(pins) = registry.find(root, &pins_path(&filter)) else {
        return Some(NOT_REGISTERED);
    };
    let [rendered, output, zero, many] = [6, 7, 8, 9].map(|i| u32::from(args[i] != 0));
    let connects_to_filter = to_filter.0 != [0; 16];
    if rendered == 1 && output == 1 || connects_to_filter && to_pin.is_none() {
        return Some(E_INVALIDARG);
    }
    // An empty name gives the pins' key itself.
    let (pin, _) = registry.create(pins, &name);
    let flags = [
        ("Direction", output),
        ("IsRendered", rendered),
        ("AllowedZero", zero),
        ("AllowedMany", many),
    ];
    for (value, flag) in flags {
        registry.set_value(pin, value, REG_DWORD, flag.to_le_bytes().to_vec());
    }
    if connects_to_filter {
        let text = super::mapper::sz(&to_filter.to_string());
        registry.set_value(pin, "ConnectsToFilter", REG_SZ, text);
    }
    if let Some(to_pin) = to_pin {
        let text = super::mapper::sz(&to_pin);
        registry.set_value(pin, "ConnectsToPin", REG_SZ, text);
    }
    registry.create(pin, "Types");
    Some(S_OK)
}

/// IFilterMapper::RegisterPinType(this, clsFilter, strName, clsMajor,
/// clsSub): the type's keys under the pin's. Zeros are a type like any
/// other.
pub fn register_pin_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    let (filter, major, minor) = (guid(args, 1), guid(args, 6), guid(args, 10));
    let Some(name) = ansi_at(cpu, args[5]) else {
        return Some(E_POINTER);
    };
    let (registry, root) = classes(cpu);
    let Some((pin, _)) = find_pin(registry, root, &filter, &name) else {
        return Some(NOT_REGISTERED);
    };
    registry.create(pin, &format!("Types\\{major}\\{minor}"));
    Some(S_OK)
}

/// IFilterMapper::UnregisterFilter(this, Filter): what RegisterFilter and
/// the pins' methods wrote goes, if it is there. The class's other values
/// and keys, which its DLL writes itself, stay.
pub fn unregister_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    let filter = guid(args, 1);
    let (registry, root) = classes(cpu);
    for path in [name_path(&filter), pins_path(&filter)] {
        if let Some(key) = registry.find(root, &path) {
            registry.delete(key);
        }
    }
    if let Some(class) = registry.find(root, &class_path(&filter)) {
        registry.delete_value(class, "Merit");
    }
    Some(S_OK)
}

/// IFilterMapper::UnregisterFilterInstance(this, MRId): E_NOTIMPL, as
/// Windows 98 SE's returns.
pub fn unregister_filter_instance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    Some(E_NOTIMPL)
}

/// IFilterMapper::UnregisterPin(this, Filter, Name): the pin goes with
/// its types, if it is there. The pin with an empty name, in the pins'
/// key, loses its values and types and leaves the other pins: our own
/// rule, as `find_pin` says.
pub fn unregister_pin(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    let filter = guid(args, 1);
    let Some(name) = ansi_at(cpu, args[5]) else {
        return Some(E_POINTER);
    };
    let (registry, root) = classes(cpu);
    match find_pin(registry, root, &filter, &name) {
        Some((pins, true)) => {
            for value in PIN_VALUES {
                registry.delete_value(pins, value);
            }
            if let Some(types) = registry.child(pins, "Types") {
                registry.delete(types);
            }
        }
        Some((pin, false)) => registry.delete(pin),
        None => {}
    }
    Some(S_OK)
}

/// IFilterMapper::EnumMatchingFilters(this, ppEnum, dwMerit,
/// bInputNeeded, clsInMaj, clsInSub, bRender, bOutputNeeded, clsOutMaj,
/// clsOutSub): not written, as IFilterMapper2's isn't. The probe didn't
/// call it, so E_NOTIMPL is our own rule.
pub fn enum_matching_filters(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::com::write_out(cpu, args[1], 0);
    Some(E_NOTIMPL)
}
