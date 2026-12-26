//! DXDIAGN.DLL: DirectX's diagnostic provider, the DxDiag class
//! (IDxDiagProvider) that DirectX 9 documents and that DxDiag itself
//! uses. A program asks it about the machine through a tree of
//! containers (IDxDiagContainer), each with child containers and
//! properties by name.
//!
//! The Sims 2 reads the display adapter's memory here: it walks
//! `DxDiag_DisplayDevices`, takes the device whose `szDeviceIdentifier`
//! is the adapter's Direct3D device identifier, and reads
//! `szDisplayMemoryEnglish` ("64.0 MB"). Its Graphics Rules.sgr picks the
//! screen sizes it offers from that number, and without the class it
//! takes 32 MB and offers 800x600 alone (#3291).
//!
//! The tree has the display devices alone: the root's one child is
//! `DxDiag_DisplayDevices`, which has one device, `0`, the display
//! adapter. Its properties come from the emulated card: its identity as
//! DirectDraw's GetDeviceIdentifier and Direct3D's GetAdapterIdentifier
//! give it (`identity`), its video memory and the screen's mode. A
//! container or property the tree doesn't have is E_INVALIDARG, as it is
//! for one a real machine doesn't have.
//!
//! The containers hold no state of their own: an interface's id (com.rs)
//! says which container it is, so a saved state needs nothing more.
//! The methods' checks and results follow Wine's dxdiagn (container.c
//! and provider.c), under the GNU Lesser General Public License 2.1 or
//! later: Copyright 2004 Raphael Junqueira, Copyright 2010 Andrew
//! Nguyen.

use super::com::{self, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, Guid};
use super::stubs::{Api, Conv, Dll, Vtable};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "DXDIAGN.DLL",
    base: 0xBF3E_0000,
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

/// A method: DXDIAGN's own code, not exported. `args` counts `this`.
const fn method(name: &'static str, args: u8, handler: super::stubs::Handler) -> Api {
    stdcall(name, 0, args, handler)
}

/// The functions, in the order of their names, as DXDIAGN.DLL exports
/// the four of a COM server, then the methods. Append only (see
/// `stubs`).
static APIS: &[Api] = &[
    stdcall("DllCanUnloadNow", 1, 0, dll_can_unload_now),
    stdcall("DllGetClassObject", 2, 3, dll_get_class_object),
    stdcall("DllRegisterServer", 3, 0, dll_register_server),
    stdcall("DllUnregisterServer", 4, 0, dll_register_server),
    // IUnknown, of both interfaces.
    method("IUnknown_QueryInterface", 3, query_interface),
    method("IUnknown_AddRef", 1, add_ref),
    method("IUnknown_Release", 1, release),
    // IDxDiagProvider.
    method("Provider_Initialize", 2, initialize),
    method("Provider_GetRootContainer", 2, get_root_container),
    // IDxDiagContainer.
    method(
        "Container_GetNumberOfChildContainers",
        2,
        get_number_of_child_containers,
    ),
    method(
        "Container_EnumChildContainerNames",
        4,
        enum_child_container_names,
    ),
    method("Container_GetChildContainer", 3, get_child_container),
    method("Container_GetNumberOfProps", 2, get_number_of_props),
    method("Container_EnumPropNames", 4, enum_prop_names),
    method("Container_GetProp", 3, get_prop),
];

/// The vtables, in `VTABLES` order.
const VT_PROVIDER: usize = 0;
const VT_CONTAINER: usize = 1;

static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IDxDiagProvider",
        methods: &[
            "IUnknown_QueryInterface",
            "IUnknown_AddRef",
            "IUnknown_Release",
            "Provider_Initialize",
            "Provider_GetRootContainer",
        ],
    },
    Vtable {
        name: "IDxDiagContainer",
        methods: &[
            "IUnknown_QueryInterface",
            "IUnknown_AddRef",
            "IUnknown_Release",
            "Container_GetNumberOfChildContainers",
            "Container_EnumChildContainerNames",
            "Container_GetChildContainer",
            "Container_GetNumberOfProps",
            "Container_EnumPropNames",
            "Container_GetProp",
        ],
    },
];

pub const CLSID_DXDIAG_PROVIDER: Guid = Guid::new(
    0xA65B_8071,
    0x3BFE,
    0x4213,
    [0x9A, 0x5B, 0x49, 0x1D, 0xA4, 0x46, 0x1C, 0xA7],
);
pub const IID_IDXDIAG_PROVIDER: Guid = Guid::new(
    0x9C6B_4CB0,
    0x23F8,
    0x49CC,
    [0xA3, 0xED, 0x45, 0xA5, 0x50, 0x00, 0xA6, 0xD2],
);
pub const IID_IDXDIAG_CONTAINER: Guid = Guid::new(
    0x7D0F_462F,
    0x4064,
    0x4862,
    [0xBC, 0x7F, 0x93, 0x3E, 0x50, 0x58, 0xC1, 0x0F],
);

pub static CLASSES: &[com::Class] = &[com::Class {
    clsid: CLSID_DXDIAG_PROVIDER,
    dll: "DXDIAGN.DLL",
    name: "DxDiagProvider",
    create: create_provider,
}];

/// DXDIAG_DX9_SDK_VERSION, the header version Initialize takes, and the
/// size of DXDIAG_INIT_PARAMS.
const DX9_SDK_VERSION: u32 = 111;
const INIT_PARAMS_SIZE: u32 = 16;

/// DXDIAG_E_INSUFFICIENT_BUFFER:
/// HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER).
const DXDIAG_E_INSUFFICIENT_BUFFER: u32 = 0x8007_007A;
const E_POINTER: u32 = com::E_POINTER;

/// Bytes of an object's block after com.rs's header: its reference count,
/// and for the provider whether Initialize was called.
const EXTRA: u32 = 8;
const REFS: u32 = com::HEADER;
const INITIALIZED: u32 = com::HEADER + 4;

/// The provider's id. A container's id is its `Node`.
const PROVIDER: u32 = 0;

/// The containers of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Node {
    Root,
    DisplayDevices,
    /// The display adapter, `DxDiag_DisplayDevices.0`.
    Display,
}

impl Node {
    fn id(self) -> u32 {
        match self {
            Node::Root => 1,
            Node::DisplayDevices => 2,
            Node::Display => 3,
        }
    }

    fn from_id(id: u32) -> Option<Node> {
        [Node::Root, Node::DisplayDevices, Node::Display]
            .into_iter()
            .find(|n| n.id() == id)
    }

    /// The child containers, by name.
    fn children(self) -> &'static [(&'static str, Node)] {
        match self {
            Node::Root => &[("DxDiag_DisplayDevices", Node::DisplayDevices)],
            Node::DisplayDevices => &[("0", Node::Display)],
            Node::Display => &[],
        }
    }

    fn child(self, name: &str) -> Option<Node> {
        self.children()
            .iter()
            .find(|(n, _)| *n == name)
            .map(|&(_, node)| node)
    }
}

/// A property's value, as GetProp gives it in a VARIANT.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Text(String),
    Number(u32),
}

/// The properties of the container `node`, by name.
fn props(cpu: &Cpu, node: Node) -> Vec<(&'static str, Value)> {
    if node != Node::Display {
        return Vec::new();
    }
    let identity = super::identity::of(cpu);
    let [product, version, subversion, build] = identity.version;
    let ids =
        |f: fn(&super::identity::Pci) -> String| identity.pci.as_ref().map_or(String::new(), f);
    let guid = guid_of(identity.guid());
    // DxDiag shows the card's memory, in MB of 2^20 bytes with one
    // decimal: "64.0 MB" on a 64 MB card.
    let memory = format!(
        "{:.1} MB",
        f64::from(super::screen::memory_size(cpu)) / 1048576.0
    );
    let mode = super::screen::mode(cpu).unwrap_or_else(|| super::screen::desktop(cpu));
    let text = |s: &str| Value::Text(s.to_string());
    vec![
        ("szDescription", text(identity.description)),
        ("szDeviceName", text(r"\\.\Display1")),
        ("szManufacturer", text(identity.manufacturer)),
        ("szDriverName", text(identity.driver)),
        (
            "szDriverVersion",
            Value::Text(format!("{product}.{version}.{subversion:04}.{build:04}")),
        ),
        (
            "szVendorId",
            Value::Text(ids(|p| format!("0x{:04X}", p.vendor))),
        ),
        (
            "szDeviceId",
            Value::Text(ids(|p| format!("0x{:04X}", p.device))),
        ),
        (
            "szSubSysId",
            Value::Text(ids(|p| format!("0x{:08X}", p.subsystem))),
        ),
        (
            "szRevisionId",
            Value::Text(ids(|p| format!("0x{:04X}", p.revision))),
        ),
        ("szDeviceIdentifier", Value::Text(guid.to_string())),
        ("szDisplayMemoryLocalized", Value::Text(memory.clone())),
        ("szDisplayMemoryEnglish", Value::Text(memory)),
        ("dwWidth", Value::Number(mode.width)),
        ("dwHeight", Value::Number(mode.height)),
        ("dwBpp", Value::Number(mode.bpp)),
    ]
}

/// The GUID whose four little-endian words are `words`, as
/// `identity::write` writes the device identifier.
fn guid_of(words: [u32; 4]) -> Guid {
    let mut bytes = [0; 16];
    for (i, w) in words.iter().enumerate() {
        bytes[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    Guid(bytes)
}

/// The place of this DLL in `stubs::DLLS`.
fn dll_index() -> usize {
    super::stubs::find_dll(DLL.name).expect("DXDIAGN.DLL is a built-in DLL")
}

/// A new interface `vtable` with the id `id` and one reference.
fn new_object(cpu: &mut Cpu, vtable: usize, id: u32) -> Option<u32> {
    let this = com::new_interface(cpu, dll_index(), vtable, id, EXTRA)?;
    cpu.bus.guest_write_32(this + REFS, 1);
    Some(this)
}

/// The provider `this` is, if it is one.
fn provider_of(cpu: &mut Cpu, this: u32) -> Option<u32> {
    match com::interface_of(cpu, dll_index(), this)? {
        (VT_PROVIDER, _) => Some(this),
        _ => None,
    }
}

/// The container `this` is, if it is one.
fn container_of(cpu: &mut Cpu, this: u32) -> Option<Node> {
    match com::interface_of(cpu, dll_index(), this)? {
        (VT_CONTAINER, id) => Node::from_id(id),
        _ => None,
    }
}

/// The class's `create`: a provider, not initialized yet.
fn create_provider(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    com::write_out(cpu, out, 0);
    if *iid != com::IID_IUNKNOWN && *iid != IID_IDXDIAG_PROVIDER {
        return E_NOINTERFACE;
    }
    let Some(this) = new_object(cpu, VT_PROVIDER, PROVIDER) else {
        return E_OUTOFMEMORY;
    };
    if !com::write_out(cpu, out, this) {
        com::free_interface(cpu, this);
        return E_POINTER;
    }
    com::S_OK
}

fn dll_can_unload_now(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(com::S_FALSE)
}

fn dll_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::ole32::dll_get_class_object(cpu, DLL.name, args))
}

fn dll_register_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(com::S_OK)
}

/// QueryInterface(this, iid, out): the object's own interface, for its
/// IID or IUnknown's.
fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some((vtable, _)) = com::interface_of(cpu, dll_index(), this) else {
        return Some(E_INVALIDARG);
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let own = if vtable == VT_PROVIDER {
        IID_IDXDIAG_PROVIDER
    } else {
        IID_IDXDIAG_CONTAINER
    };
    match Guid::read(cpu, iid) {
        Some(g) if g == com::IID_IUNKNOWN || g == own => {
            add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            Some(com::S_OK)
        }
        _ => Some(E_NOINTERFACE),
    }
}

/// AddRef(this): the new count, or 0 for a pointer that isn't one of
/// this DLL's objects, as DirectShow's gives.
fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if com::interface_of(cpu, dll_index(), this).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).wrapping_add(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

/// Release(this): the count left; the object goes with the last. 0 for
/// a pointer that isn't one of this DLL's objects.
fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if com::interface_of(cpu, dll_index(), this).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    if refs == 0 {
        com::free_interface(cpu, this);
    } else {
        cpu.bus.guest_write_32(this + REFS, refs);
    }
    Some(refs)
}

/// Initialize(this, params): DXDIAG_INIT_PARAMS, whose size and header
/// version have to be DirectX 9's. A second call does nothing more.
fn initialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, params] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(this) = provider_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if params == 0
        || !cpu
            .bus
            .guest_probe(params, INIT_PARAMS_SIZE as usize, false)
    {
        return Some(E_POINTER);
    }
    let size = cpu.bus.guest_read_32(params);
    let version = cpu.bus.guest_read_32(params + 4);
    if size != INIT_PARAMS_SIZE || version != DX9_SDK_VERSION {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(this + INITIALIZED, 1);
    Some(com::S_OK)
}

/// GetRootContainer(this, out): the tree's root, once Initialize was
/// called.
fn get_root_container(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(this) = provider_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_INVALIDARG);
    }
    if cpu.bus.guest_read_32(this + INITIALIZED) == 0 {
        return Some(com::CO_E_NOTINITIALIZED);
    }
    Some(give_container(cpu, Node::Root, out))
}

/// A new interface of the container `node` at `out`.
fn give_container(cpu: &mut Cpu, node: Node, out: u32) -> u32 {
    match new_object(cpu, VT_CONTAINER, node.id()) {
        Some(this) => {
            com::write_out(cpu, out, this);
            com::S_OK
        }
        None => E_OUTOFMEMORY,
    }
}

/// GetNumberOfChildContainers(this, count).
fn get_number_of_child_containers(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(node) = container_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let n = node.children().len() as u32;
    Some(if com::write_out(cpu, count, n) {
        com::S_OK
    } else {
        E_INVALIDARG
    })
}

/// Copy `name` to the buffer `at` of `chars` characters, cut to fit with
/// its 0 as lstrcpynW does: DXDIAG_E_INSUFFICIENT_BUFFER when it was
/// cut.
fn copy_name(cpu: &mut Cpu, name: &str, at: u32, chars: u32) -> u32 {
    let len = name.encode_utf16().count() as u32;
    let written = (len + 1).min(chars);
    if !cpu.bus.guest_probe(at, 2 * written as usize, true) {
        return E_INVALIDARG;
    }
    super::dmusic::write_wide(cpu, at, name, chars as usize);
    if chars <= len {
        DXDIAG_E_INSUFFICIENT_BUFFER
    } else {
        com::S_OK
    }
}

/// EnumChildContainerNames(this, index, name, chars): the name of the
/// child at `index`. Past the last, the buffer is emptied and the call
/// fails.
fn enum_child_container_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, at, chars] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(node) = container_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if at == 0 || chars == 0 {
        return Some(E_INVALIDARG);
    }
    match node.children().get(index as usize) {
        Some((name, _)) => Some(copy_name(cpu, name, at, chars)),
        None => {
            if cpu.bus.guest_probe(at, 2, true) {
                cpu.bus.guest_write_16(at, 0);
            }
            Some(E_INVALIDARG)
        }
    }
}

/// The longest name read from a program, in characters.
const NAME_MAX: usize = 256;

/// The name at `at`, or None for one longer than `NAME_MAX`, which no
/// container or property of the tree has. Cutting it short instead
/// could make a long name match the one it starts with.
fn read_name(cpu: &mut Cpu, at: u32) -> Option<String> {
    let name = super::dmusic::read_wide(cpu, at, NAME_MAX + 1);
    (name.encode_utf16().count() <= NAME_MAX).then_some(name)
}

/// GetChildContainer(this, name, out): the child `name`, or a deeper one
/// by a path of names between dots ("DxDiag_DisplayDevices.0"), a dot at
/// the end left out. A name the tree doesn't have is E_INVALIDARG.
fn get_child_container(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, name, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(node) = container_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if name == 0 || out == 0 || !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let Some(path) = read_name(cpu, name) else {
        return Some(E_INVALIDARG);
    };
    // An empty name on a container without children is that container.
    if path.is_empty() && node.children().is_empty() {
        return Some(give_container(cpu, node, out));
    }
    let path = path.strip_suffix('.').unwrap_or(&path);
    let mut found = node;
    for part in path.split('.') {
        match found.child(part) {
            Some(child) => found = child,
            None => return Some(E_INVALIDARG),
        }
    }
    Some(give_container(cpu, found, out))
}

/// GetNumberOfProps(this, count).
fn get_number_of_props(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(node) = container_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let n = props(cpu, node).len() as u32;
    Some(if com::write_out(cpu, count, n) {
        com::S_OK
    } else {
        E_INVALIDARG
    })
}

/// EnumPropNames(this, index, name, chars): the name of the property at
/// `index`.
fn enum_prop_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, index, at, chars] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(node) = container_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if at == 0 || chars == 0 {
        return Some(E_INVALIDARG);
    }
    match props(cpu, node).get(index as usize) {
        Some((name, _)) => Some(copy_name(cpu, name, at, chars)),
        None => Some(E_INVALIDARG),
    }
}

/// VARIANT's types: VT_UI4 and VT_BSTR.
const VT_UI4: u16 = 19;
const VT_BSTR: u16 = 8;

/// GetProp(this, name, variant): the property `name`, by its exact name,
/// in the VARIANT at `variant`: a string as a new BSTR (VT_BSTR), which
/// the program frees with VariantClear, a number as VT_UI4. The VARIANT
/// is set without freeing what it held, as VariantInit does.
fn get_prop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, name, variant] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(node) = container_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if name == 0 || variant == 0 || !cpu.bus.guest_probe(variant, 16, true) {
        return Some(E_INVALIDARG);
    }
    let Some(wanted) = read_name(cpu, name) else {
        return Some(E_INVALIDARG);
    };
    let Some((_, value)) = props(cpu, node).into_iter().find(|(n, _)| *n == wanted) else {
        return Some(E_INVALIDARG);
    };
    cpu.bus.guest_fill(variant, 16, 0);
    match value {
        Value::Text(text) => {
            let bstr = super::oleaut32::new_bstr(cpu, &text);
            if bstr == 0 {
                return Some(E_OUTOFMEMORY);
            }
            cpu.bus.guest_write_16(variant, VT_BSTR);
            cpu.bus.guest_write_32(variant + 8, bstr);
        }
        Value::Number(n) => {
            cpu.bus.guest_write_16(variant, VT_UI4);
            cpu.bus.guest_write_32(variant + 8, n);
        }
    }
    Some(com::S_OK)
}
