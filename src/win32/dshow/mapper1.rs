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
//! says that it is our own rule. EnumMatchingFilters reads them, and a
//! filter graph has this interface too (graph.rs).
//!
//! The interface passes its CLSIDs by value, as four double-words each.

use super::device::ansi_at;
use super::mapper::is_mapper;
use super::{E_INVALIDARG, E_NOTIMPL, E_POINTER, IID_IENUM_REG_FILTERS, S_FALSE, S_OK};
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
/// clsOutSub): an enumerator (IEnumRegFilters) of the filters under
/// `HKCR\Filter` whose merit is at least `dwMerit`, with an input pin of
/// the input type when one is needed, rendered when `bRender` asks for
/// it, and an output pin of the output type when one is needed. GUID_NULL
/// matches any type. The rules are the documented ones, as Wine's
/// filtermapper.c applies them. A filter without a merit isn't given:
/// our own rule. The filters come in the order the registry keeps them,
/// as a probe on Windows 98 SE gives them unsorted
/// (`tests/win32/data/win98-graph-renderer.txt`). The Dark engine's
/// games (Thief) find their own video renderer so (#2913).
pub fn enum_matching_filters(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_mapper(cpu, args[0]) {
        return Some(E_POINTER);
    }
    let out = args[1];
    if !crate::win32::com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    let merit = args[2];
    let input = (args[3] != 0).then(|| (guid(args, 4), guid(args, 8)));
    let render = args[12] != 0;
    let output = (args[13] != 0).then(|| (guid(args, 14), guid(args, 18)));
    let (registry, root) = classes(cpu);
    let mut found = Vec::new();
    if let Some(filters) = registry.find(root, "Filter") {
        for &key in &registry.key(filters).children {
            let Some(filter) = Guid::parse(&registry.key(key).name) else {
                continue;
            };
            let Some(m) = filter_merit(registry, root, &filter) else {
                continue;
            };
            if m < merit || !pins_match(registry, root, &filter, input, render, output) {
                continue;
            }
            let name = registry
                .value(key, "")
                .map_or_else(String::new, |v| v.text());
            found.push((filter.0, name));
        }
    }
    let id = super::add(
        cpu,
        super::Kind::RegEnum {
            e: RegEnum {
                filters: found,
                next: 0,
            },
        },
    );
    Some(super::give_new(cpu, id, &IID_IENUM_REG_FILTERS, out))
}

/// The `Merit` of the filter's class, if it has one.
fn filter_merit(registry: &Registry, root: u32, filter: &Guid) -> Option<u32> {
    let class = registry.find(root, &class_path(filter))?;
    let data = &registry.value(class, "Merit")?.data;
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
}

/// Whether the filter has the pins EnumMatchingFilters asks for: an
/// input pin with the type `input` (rendered if `render`), and an
/// output pin with the type `output`, each when asked for.
fn pins_match(
    registry: &Registry,
    root: u32,
    filter: &Guid,
    input: Option<(Guid, Guid)>,
    render: bool,
    output: Option<(Guid, Guid)>,
) -> bool {
    let Some(pins) = registry.find(root, &pins_path(filter)) else {
        return input.is_none() && output.is_none();
    };
    let flag = |key: u32, name: &str| {
        registry
            .value(key, name)
            .and_then(|v| v.data.get(..4))
            .is_some_and(|d| d != [0; 4])
    };
    // The pin with an empty name is the pins' key itself (`find_pin`).
    let mut keys: Vec<u32> = registry.key(pins).children.clone();
    if registry.value(pins, PIN_VALUES[0]).is_some() {
        keys.push(pins);
    }
    let (mut input_found, mut output_found) = (input.is_none(), output.is_none());
    for pin in keys {
        if registry.value(pin, PIN_VALUES[0]).is_none() {
            continue;
        }
        if flag(pin, "Direction") {
            if let Some(t) = output {
                output_found |= has_type(registry, pin, t);
            }
        } else if let Some(t) = input {
            input_found |= (!render || flag(pin, "IsRendered")) && has_type(registry, pin, t);
        }
    }
    input_found && output_found
}

/// Whether the pin's key has the type (major, minor) under `Types`,
/// GUID_NULL on either side matching any.
fn has_type(registry: &Registry, pin: u32, (major, minor): (Guid, Guid)) -> bool {
    let null = Guid::default();
    let Some(types) = registry.child(pin, "Types") else {
        return major == null && minor == null;
    };
    let guids = |key: u32| {
        registry
            .key(key)
            .children
            .iter()
            .map(|&k| (k, Guid::parse(&registry.key(k).name).unwrap_or_default()))
            .collect::<Vec<_>>()
    };
    guids(types).into_iter().any(|(k, m)| {
        (major == null || m == null || m == major)
            && guids(k)
                .into_iter()
                .any(|(_, s)| minor == null || s == null || s == minor)
    })
}

/// IEnumRegFilters' enumerator: the filters found, each its CLSID and
/// name, and the place of the next one to give.
#[derive(Clone, Debug, Default)]
pub struct RegEnum {
    pub filters: Vec<([u8; 16], String)>,
    pub next: u32,
}

fn reg_enum(cpu: &mut Cpu, this: u32) -> Result<&mut RegEnum, u32> {
    let id = super::object_of(cpu, this).ok_or(E_POINTER)?;
    match super::kind(cpu, id) {
        Some(super::Kind::RegEnum { e }) => Ok(e),
        _ => Err(E_POINTER),
    }
}

/// The size of REGFILTER: its CLSID and its name's pointer.
const REGFILTER: u32 = 20;

/// IEnumRegFilters::Next(this, count, filters, fetched): up to `count`
/// REGFILTERs, each in a block of the task heap with its name after it,
/// which the caller frees with CoTaskMemFree, and their pointers in the
/// array `filters`. S_FALSE when fewer than `count` are given.
pub fn reg_enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, filters, fetched] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let e = hr!(reg_enum(cpu, this));
    if filters == 0 || (fetched == 0 && count != 1) {
        return Some(E_POINTER);
    }
    let from = e.next as usize;
    let given: Vec<([u8; 16], String)> = e
        .filters
        .iter()
        .skip(from)
        .take(count as usize)
        .cloned()
        .collect();
    let mut n = 0u32;
    for (clsid, name) in given {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let size = REGFILTER + wide.len() as u32 * 2;
        let at = crate::win32::ole32::task_alloc(cpu, size);
        if at == 0 {
            break;
        }
        cpu.bus.guest_write_bytes(at, &clsid);
        cpu.bus.guest_write_32(at + 16, at + REGFILTER);
        for (k, c) in wide.iter().enumerate() {
            cpu.bus.guest_write_16(at + REGFILTER + k as u32 * 2, *c);
        }
        if !crate::win32::com::write_out(cpu, filters + n * 4, at) {
            crate::win32::ole32::task_free(cpu, at);
            break;
        }
        n += 1;
    }
    hr!(reg_enum(cpu, this)).next += n;
    if fetched != 0 && !crate::win32::com::write_out(cpu, fetched, n) {
        return Some(E_POINTER);
    }
    Some(if n == count { S_OK } else { S_FALSE })
}

/// IEnumRegFilters::Skip(this, count).
pub fn reg_enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let e = hr!(reg_enum(cpu, args[0]));
    let left = e.filters.len() as u32 - e.next.min(e.filters.len() as u32);
    e.next += args[1].min(left);
    Some(if args[1] <= left { S_OK } else { S_FALSE })
}

/// IEnumRegFilters::Reset(this).
pub fn reg_enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(reg_enum(cpu, args[0])).next = 0;
    Some(S_OK)
}

/// IEnumRegFilters::Clone(this, out): E_NOTIMPL, which DirectShow's
/// documentation says it returns.
pub fn reg_enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(reg_enum(cpu, args[0]));
    crate::win32::com::write_out(cpu, args[1], 0);
    Some(E_NOTIMPL)
}

crate::state_fields!(RegEnum { filters, next });
