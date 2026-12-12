//! MSXML.DLL: the XML DOM of Windows 98 SE's Internet Explorer 5 (MSXML
//! 2), whose document Microsoft.XMLDOM makes. Etherlords loads its
//! effects with it.
//!
//! The behaviour is Windows 98 SE's, from a probe run there
//! (fixtures/probe-msxml-dom): the defaults of a new document, the
//! HRESULTs (S_FALSE and a NULL for what isn't there), what the text and
//! xml properties give with white space, the parse errors, and the
//! DISPIDs of IDispatch. dom.rs holds the tree and the parser, pattern.rs
//! the patterns of selectNodes.
//!
//! Each node the program holds is an object of this DLL's table, with an
//! interface block (com.rs) whose vtable is the one of its node type;
//! asking for a node twice gives the same object. A document's tree stays
//! while any of its objects does. The methods that aren't here fail with
//! E_NOTIMPL and a log line that names them.
//!
//! A setup that registers MSXML 3 (Etherlords II's) makes its MSXML3.DLL
//! the server of the document's class, and COM then makes the class's
//! objects from it (`com::yields_to_registry`), as Windows 98 SE does.

mod dom;
mod pattern;
mod table;

use super::com::{self, Guid};
use super::oleaut32::variant::{self, Val};
use super::stubs::{self, Dll, Handler};
use crate::cpu::Cpu;
use dom::{Failure, ROOT, Tree};

pub(super) const SAVED: u16 = 175;

pub(super) static DLL: Dll = Dll {
    name: "MSXML.DLL",
    base: 0xBF36_0000,
    apis: table::APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: table::VTABLES,
    resources: None,
};

const S_OK: u32 = com::S_OK;
const S_FALSE: u32 = com::S_FALSE;
const E_FAIL: u32 = 0x8000_4005;
const E_NOTIMPL: u32 = com::E_NOTIMPL;
const E_INVALIDARG: u32 = com::E_INVALIDARG;
const E_OUTOFMEMORY: u32 = com::E_OUTOFMEMORY;
const DISP_E_UNKNOWNINTERFACE: u32 = 0x8002_0001;
const DISP_E_MEMBERNOTFOUND: u32 = 0x8002_0003;
const DISP_E_PARAMNOTOPTIONAL: u32 = 0x8002_000F;
const DISP_E_UNKNOWNNAME: u32 = 0x8002_0006;
const DISP_E_BADPARAMCOUNT: u32 = 0x8002_000E;

// What load gives for a file it can't read (fixtures/probe-msxml-dom).
const INET_E_OBJECT_NOT_FOUND: u32 = 0x800C_0006;
const E_PATH_NOT_FOUND: u32 = 0x8007_0003;
const ERROR_PATH_NOT_FOUND: u32 = 3;

const VT_NULL: u16 = 1;
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_BOOL: u16 = 11;
const VT_VARIANT: u16 = 12;
const VT_BYREF: u16 = 0x4000;
const VARIANT_TRUE: u32 = 0xFFFF;

// The vtables, in table.rs's order.
const V_DOCUMENT: usize = 0;
const V_ELEMENT: usize = 1;
const V_ATTRIBUTE: usize = 2;
const V_TEXT: usize = 3;
const V_CDATA: usize = 4;
const V_COMMENT: usize = 5;
const V_PI: usize = 6;
const V_DOCTYPE: usize = 7;
const V_NODE: usize = 8;
const V_LIST: usize = 9;
const V_MAP: usize = 10;
const V_ERROR: usize = 11;

const fn dom_iid(n: u32) -> Guid {
    Guid::new(
        0x2933_BF80 + n,
        0x7B36,
        0x11D2,
        [0xB2, 0x0E, 0x00, 0xC0, 0x4F, 0x98, 0x3E, 0x60],
    )
}

const IID_IDISPATCH: Guid = Guid::new(0x0002_0400, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_NODE: Guid = dom_iid(0);
const IID_DOCUMENT: Guid = dom_iid(1);
const IID_NODE_LIST: Guid = dom_iid(2);
const IID_NAMED_NODE_MAP: Guid = dom_iid(3);
const IID_CHARACTER_DATA: Guid = dom_iid(4);
const IID_ATTRIBUTE: Guid = dom_iid(5);
const IID_ELEMENT: Guid = dom_iid(6);
const IID_TEXT: Guid = dom_iid(7);
const IID_COMMENT: Guid = dom_iid(8);
const IID_PI: Guid = dom_iid(9);
const IID_CDATA: Guid = dom_iid(0xA);
const IID_DOCUMENT_TYPE: Guid = dom_iid(0xB);
const IID_ENTITY_REFERENCE: Guid = dom_iid(0xE);
const IID_PARSE_ERROR: Guid = Guid::new(
    0x3EFA_A426,
    0x272F,
    0x11D2,
    [0x83, 0x6F, 0x00, 0x00, 0xF8, 0x7A, 0x77, 0x82],
);
const IID_DOCUMENT_FRAGMENT: Guid = Guid::new(
    0x3EFA_A413,
    0x272F,
    0x11D2,
    [0x83, 0x6F, 0x00, 0x00, 0xF8, 0x7A, 0x77, 0x82],
);

const IID_IPERSISTSTREAMINIT: Guid = Guid::new(
    0x7FD5_2380,
    0x4E07,
    0x101B,
    [0xAE, 0x2D, 0x08, 0x00, 0x2B, 0x2E, 0xC7, 0x13],
);
const IID_IPERSISTSTREAM: Guid = Guid::new(0x0000_0109, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOBJECTSAFETY: Guid = Guid::new(
    0xCB5B_DC81,
    0x93C1,
    0x11CF,
    [0x8F, 0x20, 0x00, 0x80, 0x5F, 0x2C, 0xD0, 0x64],
);

pub(super) const CLSID_DOM_DOCUMENT: Guid = dom_iid(0x10);
const CLSID_FREE_THREADED_DOM_DOCUMENT: Guid = dom_iid(0x11);

pub static CLASSES: &[com::Class] = &[
    com::Class {
        clsid: CLSID_DOM_DOCUMENT,
        dll: "MSXML.DLL",
        name: "XML DOM Document",
        create: create_document,
    },
    com::Class {
        clsid: CLSID_FREE_THREADED_DOM_DOCUMENT,
        dll: "MSXML.DLL",
        name: "Free Threaded XML DOM Document",
        create: create_document,
    },
];

/// The documents and the objects of a process.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    documents: Vec<Option<Document>>,
    objects: Vec<Option<Object>>,
}

crate::state_fields!(State { documents, objects });

#[derive(Clone, Debug, Default)]
struct Document {
    tree: Tree,
    /// The objects of the tree that are held.
    holders: u32,
    load_async: bool,
    validate: bool,
    resolve: bool,
    preserve: bool,
    url: Option<String>,
    error: Option<Failure>,
}

crate::state_fields!(Document {
    tree,
    holders,
    load_async,
    validate,
    resolve,
    preserve,
    url,
    error
});

#[derive(Clone, Debug, Default)]
struct Object {
    document: usize,
    refs: u32,
    iface: u32,
    kind: Kind,
}

crate::state_fields!(Object {
    document,
    refs,
    iface,
    kind
});

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// A node of the tree.
    Node { node: usize },
    /// childNodes, which follows the node's children as they change, or
    /// what selectNodes and getElementsByTagName found.
    List {
        parent: Option<usize>,
        nodes: Vec<usize>,
        cursor: usize,
    },
    /// The attributes of an element.
    Map { element: usize, cursor: usize },
    /// The document's parseError.
    Error {},
}

crate::win32::state_variants!(Kind {
    Node { node },
    List {
        parent,
        nodes,
        cursor
    },
    Map { element, cursor },
    Error {},
});

impl Default for Kind {
    fn default() -> Self {
        Kind::Error {}
    }
}

fn dll() -> usize {
    stubs::find_dll(DLL.name).expect("MSXML is a built-in DLL")
}

fn state(cpu: &mut Cpu) -> &mut State {
    &mut super::process(cpu).msxml.0
}

fn document(cpu: &mut Cpu, d: usize) -> &mut Document {
    state(cpu).documents[d].as_mut().expect("a live document")
}

fn tree(cpu: &mut Cpu, d: usize) -> &mut Tree {
    &mut document(cpu, d).tree
}

fn object(cpu: &mut Cpu, slot: usize) -> &mut Object {
    state(cpu).objects[slot].as_mut().expect("a live object")
}

/// The object whose interface `this` is: its place in the table.
fn lookup(cpu: &mut Cpu, this: u32) -> Option<usize> {
    let (_, id) = com::interface_of(cpu, dll(), this)?;
    let slot = (id as usize).checked_sub(1)?;
    (state(cpu).objects.get(slot)?.as_ref()?.iface == this).then_some(slot)
}

/// The document and the node of the node object `this`.
fn node_of(cpu: &mut Cpu, this: u32) -> Option<(usize, usize)> {
    let slot = lookup(cpu, this)?;
    let o = object(cpu, slot);
    match o.kind {
        Kind::Node { node } => Some((o.document, node)),
        _ => None,
    }
}

/// The vtable of the node `node`'s object.
fn vtable_of(tree: &Tree, node: usize) -> usize {
    match tree.nodes[node].kind {
        dom::DOCUMENT => V_DOCUMENT,
        dom::ELEMENT => V_ELEMENT,
        dom::ATTRIBUTE => V_ATTRIBUTE,
        dom::TEXT => V_TEXT,
        dom::CDATA => V_CDATA,
        dom::COMMENT => V_COMMENT,
        dom::PI => V_PI,
        dom::DOCTYPE => V_DOCTYPE,
        _ => V_NODE,
    }
}

/// A new object of the document `d`, with one reference: its interface,
/// or 0 when the heap is full.
fn new_object(cpu: &mut Cpu, d: usize, kind: Kind, vtable: usize) -> u32 {
    let objects = &state(cpu).objects;
    let slot = objects
        .iter()
        .position(Option::is_none)
        .unwrap_or(objects.len());
    let Some(iface) = com::new_interface(cpu, dll(), vtable, slot as u32 + 1, 0) else {
        return 0;
    };
    let entry = Some(Object {
        document: d,
        refs: 1,
        iface,
        kind,
    });
    let objects = &mut state(cpu).objects;
    if slot == objects.len() {
        objects.push(entry);
    } else {
        objects[slot] = entry;
    }
    document(cpu, d).holders += 1;
    iface
}

/// The object of the node `node`, with a reference for the caller: the
/// one the program holds already, or a new one.
fn node_object(cpu: &mut Cpu, d: usize, node: usize) -> u32 {
    let held = tree(cpu, d).nodes[node].object;
    if held != 0 {
        let o = object(cpu, held as usize - 1);
        o.refs += 1;
        return o.iface;
    }
    let vtable = vtable_of(tree(cpu, d), node);
    let iface = new_object(cpu, d, Kind::Node { node }, vtable);
    if iface != 0 {
        let slot = lookup(cpu, iface).expect("the object just made");
        tree(cpu, d).nodes[node].object = slot as u32 + 1;
    }
    iface
}

fn add_ref_object(cpu: &mut Cpu, slot: usize) -> u32 {
    let o = object(cpu, slot);
    o.refs += 1;
    o.refs
}

fn release_object(cpu: &mut Cpu, slot: usize) -> u32 {
    let o = object(cpu, slot);
    o.refs = o.refs.saturating_sub(1);
    if o.refs > 0 {
        return o.refs;
    }
    let o = state(cpu).objects[slot].take().expect("a live object");
    com::free_interface(cpu, o.iface);
    let doc = document(cpu, o.document);
    if let Kind::Node { node } = o.kind {
        doc.tree.nodes[node].object = 0;
    }
    doc.holders -= 1;
    if doc.holders == 0 {
        state(cpu).documents[o.document] = None;
    }
    0
}

/// Release the interface `this` if it is one of this DLL's.
fn release_iface(cpu: &mut Cpu, this: u32) {
    if let Some(slot) = lookup(cpu, this) {
        release_object(cpu, slot);
    }
}

/// Whether `at` can take `size` bytes of a result.
fn writable(cpu: &mut Cpu, at: u32, size: usize) -> bool {
    at != 0 && cpu.bus.guest_probe(at, size, true)
}

/// Give the node `node` at `out`: S_FALSE and NULL for none.
fn give_node(cpu: &mut Cpu, out: u32, d: usize, node: Option<usize>) -> u32 {
    if !writable(cpu, out, 4) {
        return E_INVALIDARG;
    }
    match node {
        None => {
            cpu.bus.guest_write_32(out, 0);
            S_FALSE
        }
        Some(n) => {
            let iface = node_object(cpu, d, n);
            give_iface(cpu, out, iface)
        }
    }
}

fn give_iface(cpu: &mut Cpu, out: u32, iface: u32) -> u32 {
    if !writable(cpu, out, 4) {
        if iface != 0 {
            release_iface(cpu, iface);
        }
        return E_INVALIDARG;
    }
    cpu.bus.guest_write_32(out, iface);
    if iface == 0 { E_OUTOFMEMORY } else { S_OK }
}

/// Give a BSTR of `text` at `out`: S_FALSE and NULL for none.
fn give_bstr(cpu: &mut Cpu, out: u32, text: Option<&str>) -> u32 {
    if !writable(cpu, out, 4) {
        return E_INVALIDARG;
    }
    let Some(text) = text else {
        cpu.bus.guest_write_32(out, 0);
        return S_FALSE;
    };
    let s = super::oleaut32::new_bstr(cpu, text);
    cpu.bus.guest_write_32(out, s);
    if s == 0 { E_OUTOFMEMORY } else { S_OK }
}

/// Give a VARIANT of `text` at `out`: S_FALSE and VT_NULL for none.
fn give_variant(cpu: &mut Cpu, out: u32, text: Option<&str>) -> u32 {
    if !writable(cpu, out, 16) {
        return E_INVALIDARG;
    }
    cpu.bus.guest_fill(out, 16, 0);
    let Some(text) = text else {
        cpu.bus.guest_write_16(out, VT_NULL);
        return S_FALSE;
    };
    let s = super::oleaut32::new_bstr(cpu, text);
    cpu.bus.guest_write_16(out, VT_BSTR);
    cpu.bus.guest_write_32(out + 8, s);
    if s == 0 { E_OUTOFMEMORY } else { S_OK }
}

fn give_bool(cpu: &mut Cpu, out: u32, value: bool) -> u32 {
    if !writable(cpu, out, 2) {
        return E_INVALIDARG;
    }
    cpu.bus
        .guest_write_16(out, if value { VARIANT_TRUE as u16 } else { 0 });
    S_OK
}

fn give_long(cpu: &mut Cpu, out: u32, value: u32) -> u32 {
    if !com::write_out(cpu, out, value) {
        return E_INVALIDARG;
    }
    S_OK
}

fn bstr(cpu: &mut Cpu, s: u32) -> String {
    variant::bstr_text(cpu, s)
}

/// The value of a VARIANT passed by value, as its four words `words`.
fn variant_arg(cpu: &mut Cpu, words: &[u32]) -> Result<Val, u32> {
    let size = 16;
    let Some(at) = super::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size)) else {
        return Err(E_OUTOFMEMORY);
    };
    for (i, w) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * i as u32, *w);
    }
    let value = variant::value(cpu, at);
    super::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, at));
    value
}

/// Log a method that this DLL doesn't have, and fail it with E_NOTIMPL.
fn missing(cpu: &mut Cpu, method: &str) -> Option<u32> {
    super::not_written(cpu, DLL.name, method, E_NOTIMPL)
}

super::not_written_handlers!(DLL.name;
    node_get_definition: "IXMLDOMNode::get_definition" => E_NOTIMPL,
    node_put_node_typed_value: "IXMLDOMNode::put_nodeTypedValue" => E_NOTIMPL,
    node_put_data_type: "IXMLDOMNode::put_dataType" => E_NOTIMPL,
    node_transform_node: "IXMLDOMNode::transformNode" => E_NOTIMPL,
    node_get_namespace_uri: "IXMLDOMNode::get_namespaceURI" => E_NOTIMPL,
    node_transform_node_to_object: "IXMLDOMNode::transformNodeToObject" => E_NOTIMPL,
    document_get_implementation: "IXMLDOMDocument::get_implementation" => E_NOTIMPL,
    document_node_from_id: "IXMLDOMDocument::nodeFromID" => E_NOTIMPL,
    document_put_onreadystatechange: "IXMLDOMDocument::put_onreadystatechange" => E_NOTIMPL,
    document_put_ondataavailable: "IXMLDOMDocument::put_ondataavailable" => E_NOTIMPL,
    document_put_ontransformnode: "IXMLDOMDocument::put_ontransformnode" => E_NOTIMPL,
    doctype_get_entities: "IXMLDOMDocumentType::get_entities" => E_NOTIMPL,
    doctype_get_notations: "IXMLDOMDocumentType::get_notations" => E_NOTIMPL,
    list_get_new_enum: "IXMLDOMNodeList::get__newEnum" => E_NOTIMPL,
    implementation_has_feature: "IXMLDOMImplementation::hasFeature" => E_NOTIMPL,
);

// The class and the DLL's exports.

/// A new document, the interface `iid` of it at `out`. Only Windows 98
/// SE has the class: its Internet Explorer 5 brought the XML DOM, while
/// the MSXML.DLL of Windows 98's Internet Explorer 4.01 has the older
/// IXMLDocument model, whose classes aren't written here.
fn create_document(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    if super::version::current(cpu) != super::version::WindowsVersion::Win98Se {
        return com::REGDB_E_CLASSNOTREG;
    }
    if !writable(cpu, out, 4) {
        return com::E_POINTER;
    }
    cpu.bus.guest_write_32(out, 0);
    let doc = Document {
        tree: Tree::default(),
        holders: 0,
        load_async: true,
        validate: true,
        resolve: true,
        preserve: false,
        url: None,
        error: None,
    };
    let documents = &mut state(cpu).documents;
    let d = documents
        .iter()
        .position(Option::is_none)
        .unwrap_or(documents.len());
    if d == documents.len() {
        documents.push(Some(doc));
    } else {
        documents[d] = Some(doc);
    }
    let iface = node_object(cpu, d, ROOT);
    if iface == 0 {
        state(cpu).documents[d] = None;
        return E_OUTOFMEMORY;
    }
    let slot = lookup(cpu, iface).expect("the document just made");
    if !supports(cpu, slot, iid) {
        release_object(cpu, slot);
        return com::E_NOINTERFACE;
    }
    cpu.bus.guest_write_32(out, iface);
    S_OK
}

fn dll_can_unload_now(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_FALSE)
}

fn dll_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::ole32::dll_get_class_object(cpu, DLL.name, args))
}

fn dll_register_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

// IUnknown and IDispatch.

/// Whether the object `slot` has the interface `iid`. Its one interface
/// block serves them all, as each vtable starts with those it derives
/// from.
fn supports(cpu: &mut Cpu, slot: usize, iid: &Guid) -> bool {
    if *iid == com::IID_IUNKNOWN || *iid == IID_IDISPATCH {
        return true;
    }
    let o = object(cpu, slot);
    let d = o.document;
    match o.kind.clone() {
        Kind::Node { node } => {
            let kind = tree(cpu, d).nodes[node].kind;
            *iid == IID_NODE
                || match kind {
                    dom::DOCUMENT => *iid == IID_DOCUMENT,
                    dom::ELEMENT => *iid == IID_ELEMENT,
                    dom::ATTRIBUTE => *iid == IID_ATTRIBUTE,
                    dom::TEXT => *iid == IID_TEXT || *iid == IID_CHARACTER_DATA,
                    dom::CDATA => {
                        *iid == IID_CDATA || *iid == IID_TEXT || *iid == IID_CHARACTER_DATA
                    }
                    dom::COMMENT => *iid == IID_COMMENT || *iid == IID_CHARACTER_DATA,
                    dom::PI => *iid == IID_PI,
                    dom::DOCTYPE => *iid == IID_DOCUMENT_TYPE,
                    dom::ENTITY_REFERENCE => *iid == IID_ENTITY_REFERENCE,
                    dom::FRAGMENT => *iid == IID_DOCUMENT_FRAGMENT,
                    _ => false,
                }
        }
        Kind::List { .. } => *iid == IID_NODE_LIST,
        Kind::Map { .. } => *iid == IID_NAMED_NODE_MAP,
        Kind::Error {} => *iid == IID_PARSE_ERROR,
    }
}

/// QueryInterface(this, iid, out).
fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !writable(cpu, out, 4) {
        return Some(com::E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    let (Some(slot), Some(iid)) = (lookup(cpu, this), Guid::read(cpu, iid)) else {
        return Some(E_INVALIDARG);
    };
    if !supports(cpu, slot, &iid) {
        // The document's IPersistStreamInit, IPersistStream and
        // IObjectSafety, which Windows 98 SE's has, get a log line: a
        // program that needs them shows there. OLE32 asks for others,
        // such as IRunnableObject, that Windows 98 SE's hasn't either.
        if matches!(object(cpu, slot).kind, Kind::Node { node: ROOT })
            && [
                IID_IPERSISTSTREAMINIT,
                IID_IPERSISTSTREAM,
                IID_IOBJECTSAFETY,
            ]
            .contains(&iid)
        {
            cpu.bus.log_string(&format!(
                "[W32] MSXML.DLL: QueryInterface of a document for {iid}, which the built-in \
                 one doesn't have"
            ));
        }
        return Some(com::E_NOINTERFACE);
    }
    add_ref_object(cpu, slot);
    cpu.bus.guest_write_32(out, this);
    Some(S_OK)
}

fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(lookup(cpu, args[0]).map_or(0, |slot| add_ref_object(cpu, slot)))
}

fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(lookup(cpu, args[0]).map_or(0, |slot| release_object(cpu, slot)))
}

/// GetTypeInfoCount(this, out): none, as the built-in DLL has no type
/// library. Windows 98 SE's gives 1, from MSXML.DLL's own.
fn get_type_info_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(give_long(cpu, args[1], 0))
}

fn get_type_info(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    missing(cpu, "IDispatch::GetTypeInfo")
}

/// A member of IDispatch: its name and DISPID, and the methods that get
/// and put it with their signatures. A signature lists the types of the
/// parameters, then after "->" the result's: B a BSTR, L a long, O a
/// VARIANT_BOOL, D an interface, V a VARIANT.
type Member = (
    &'static str,
    i32,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// IXMLDOMNode's members, as Windows 98 SE numbers them.
const NODE_MEMBERS: &[Member] = &[
    ("nodeName", 2, "Node_get_nodeName", "->B", "", ""),
    (
        "nodeValue",
        3,
        "Node_get_nodeValue",
        "->V",
        "Node_put_nodeValue",
        "V",
    ),
    ("nodeType", 4, "Node_get_nodeType", "->L", "", ""),
    ("parentNode", 6, "Node_get_parentNode", "->D", "", ""),
    ("childNodes", 7, "Node_get_childNodes", "->D", "", ""),
    ("firstChild", 8, "Node_get_firstChild", "->D", "", ""),
    ("lastChild", 9, "Node_get_lastChild", "->D", "", ""),
    (
        "previousSibling",
        10,
        "Node_get_previousSibling",
        "->D",
        "",
        "",
    ),
    ("nextSibling", 11, "Node_get_nextSibling", "->D", "", ""),
    ("attributes", 12, "Node_get_attributes", "->D", "", ""),
    ("insertBefore", 13, "Node_insertBefore", "DV->D", "", ""),
    ("replaceChild", 14, "Node_replaceChild", "DD->D", "", ""),
    ("removeChild", 15, "Node_removeChild", "D->D", "", ""),
    ("appendChild", 16, "Node_appendChild", "D->D", "", ""),
    ("hasChildNodes", 17, "Node_hasChildNodes", "->O", "", ""),
    ("ownerDocument", 18, "Node_get_ownerDocument", "->D", "", ""),
    ("cloneNode", 19, "Node_cloneNode", "O->D", "", ""),
    (
        "nodeTypeString",
        21,
        "Node_get_nodeTypeString",
        "->B",
        "",
        "",
    ),
    ("specified", 22, "Node_get_specified", "->O", "", ""),
    ("definition", 23, "Node_get_definition", "->D", "", ""),
    ("text", 24, "Node_get_text", "->B", "Node_put_text", "B"),
    (
        "nodeTypedValue",
        25,
        "Node_get_nodeTypedValue",
        "->V",
        "Node_put_nodeTypedValue",
        "V",
    ),
    (
        "dataType",
        26,
        "Node_get_dataType",
        "->V",
        "Node_put_dataType",
        "B",
    ),
    ("xml", 27, "Node_get_xml", "->B", "", ""),
    ("transformNode", 28, "Node_transformNode", "D->B", "", ""),
    ("selectNodes", 29, "Node_selectNodes", "B->D", "", ""),
    (
        "selectSingleNode",
        30,
        "Node_selectSingleNode",
        "B->D",
        "",
        "",
    ),
    ("parsed", 31, "Node_get_parsed", "->O", "", ""),
    ("namespaceURI", 32, "Node_get_namespaceURI", "->B", "", ""),
    ("prefix", 33, "Node_get_prefix", "->B", "", ""),
    ("baseName", 34, "Node_get_baseName", "->B", "", ""),
    (
        "transformNodeToObject",
        35,
        "Node_transformNodeToObject",
        "DV",
        "",
        "",
    ),
];

const DOCUMENT_MEMBERS: &[Member] = &[
    ("doctype", 38, "Document_get_doctype", "->D", "", ""),
    (
        "implementation",
        39,
        "Document_get_implementation",
        "->D",
        "",
        "",
    ),
    (
        "documentElement",
        40,
        "Document_get_documentElement",
        "->D",
        "Document_putref_documentElement",
        "D",
    ),
    (
        "createElement",
        41,
        "Document_createElement",
        "B->D",
        "",
        "",
    ),
    (
        "createDocumentFragment",
        42,
        "Document_createDocumentFragment",
        "->D",
        "",
        "",
    ),
    (
        "createTextNode",
        43,
        "Document_createTextNode",
        "B->D",
        "",
        "",
    ),
    (
        "createComment",
        44,
        "Document_createComment",
        "B->D",
        "",
        "",
    ),
    (
        "createCDATASection",
        45,
        "Document_createCDATASection",
        "B->D",
        "",
        "",
    ),
    (
        "createProcessingInstruction",
        46,
        "Document_createProcessingInstruction",
        "BB->D",
        "",
        "",
    ),
    (
        "createAttribute",
        47,
        "Document_createAttribute",
        "B->D",
        "",
        "",
    ),
    (
        "createEntityReference",
        49,
        "Document_createEntityReference",
        "B->D",
        "",
        "",
    ),
    (
        "getElementsByTagName",
        50,
        "Document_getElementsByTagName",
        "B->D",
        "",
        "",
    ),
    ("createNode", 54, "Document_createNode", "VBB->D", "", ""),
    ("nodeFromID", 56, "Document_nodeFromID", "B->D", "", ""),
    ("load", 58, "Document_load", "V->O", "", ""),
    ("readyState", -525, "Document_get_readyState", "->L", "", ""),
    ("parseError", 59, "Document_get_parseError", "->D", "", ""),
    ("url", 60, "Document_get_url", "->B", "", ""),
    (
        "async",
        61,
        "Document_get_async",
        "->O",
        "Document_put_async",
        "O",
    ),
    ("abort", 62, "Document_abort", "", "", ""),
    ("loadXML", 63, "Document_loadXML", "B->O", "", ""),
    ("save", 64, "Document_save", "V", "", ""),
    (
        "validateOnParse",
        65,
        "Document_get_validateOnParse",
        "->O",
        "Document_put_validateOnParse",
        "O",
    ),
    (
        "resolveExternals",
        66,
        "Document_get_resolveExternals",
        "->O",
        "Document_put_resolveExternals",
        "O",
    ),
    (
        "preserveWhiteSpace",
        67,
        "Document_get_preserveWhiteSpace",
        "->O",
        "Document_put_preserveWhiteSpace",
        "O",
    ),
    (
        "onreadystatechange",
        68,
        "",
        "",
        "Document_put_onreadystatechange",
        "V",
    ),
    (
        "ondataavailable",
        69,
        "",
        "",
        "Document_put_ondataavailable",
        "V",
    ),
    (
        "ontransformnode",
        70,
        "",
        "",
        "Document_put_ontransformnode",
        "V",
    ),
];

const ELEMENT_MEMBERS: &[Member] = &[
    ("tagName", 97, "Element_get_tagName", "->B", "", ""),
    ("getAttribute", 99, "Element_getAttribute", "B->V", "", ""),
    ("setAttribute", 100, "Element_setAttribute", "BV", "", ""),
    (
        "removeAttribute",
        101,
        "Element_removeAttribute",
        "B",
        "",
        "",
    ),
    (
        "getAttributeNode",
        102,
        "Element_getAttributeNode",
        "B->D",
        "",
        "",
    ),
    (
        "setAttributeNode",
        103,
        "Element_setAttributeNode",
        "D->D",
        "",
        "",
    ),
    (
        "removeAttributeNode",
        104,
        "Element_removeAttributeNode",
        "D->D",
        "",
        "",
    ),
    (
        "getElementsByTagName",
        105,
        "Element_getElementsByTagName",
        "B->D",
        "",
        "",
    ),
    ("normalize", 106, "Element_normalize", "", "", ""),
];

const ATTRIBUTE_MEMBERS: &[Member] = &[
    ("name", 118, "Attribute_get_name", "->B", "", ""),
    (
        "value",
        120,
        "Attribute_get_value",
        "->V",
        "Attribute_put_value",
        "V",
    ),
];

const LIST_MEMBERS: &[Member] = &[
    ("item", 0, "List_get_item", "L->D", "", ""),
    ("length", 74, "List_get_length", "->L", "", ""),
    ("nextNode", 76, "List_nextNode", "->D", "", ""),
    ("reset", 77, "List_reset", "", "", ""),
    ("_newEnum", -4, "List_get__newEnum", "->D", "", ""),
];

const MAP_MEMBERS: &[Member] = &[
    ("getNamedItem", 83, "Map_getNamedItem", "B->D", "", ""),
    ("setNamedItem", 84, "Map_setNamedItem", "D->D", "", ""),
    ("removeNamedItem", 85, "Map_removeNamedItem", "B->D", "", ""),
    ("item", 0, "Map_get_item", "L->D", "", ""),
    ("length", 74, "Map_get_length", "->L", "", ""),
    (
        "getQualifiedItem",
        87,
        "Map_getQualifiedItem",
        "BB->D",
        "",
        "",
    ),
    (
        "removeQualifiedItem",
        88,
        "Map_removeQualifiedItem",
        "BB->D",
        "",
        "",
    ),
    ("nextNode", 89, "Map_nextNode", "->D", "", ""),
    ("reset", 90, "Map_reset", "", "", ""),
    ("_newEnum", -4, "Map_get__newEnum", "->D", "", ""),
];

const ERROR_MEMBERS: &[Member] = &[
    ("errorCode", 0, "Error_get_errorCode", "->L", "", ""),
    ("url", 179, "Error_get_url", "->B", "", ""),
    ("reason", 180, "Error_get_reason", "->B", "", ""),
    ("srcText", 181, "Error_get_srcText", "->B", "", ""),
    ("line", 182, "Error_get_line", "->L", "", ""),
    ("linepos", 183, "Error_get_linepos", "->L", "", ""),
    ("filepos", 184, "Error_get_filepos", "->L", "", ""),
];

/// The members of the interface `vtable`. The character data's, the
/// processing instruction's and the document type's own members, which
/// the probe didn't reach, aren't among them: their nodes' IDispatch has
/// IXMLDOMNode's.
fn members(vtable: usize) -> impl Iterator<Item = &'static Member> {
    let (first, second): (&[Member], &[Member]) = match vtable {
        V_DOCUMENT => (NODE_MEMBERS, DOCUMENT_MEMBERS),
        V_ELEMENT => (NODE_MEMBERS, ELEMENT_MEMBERS),
        V_ATTRIBUTE => (NODE_MEMBERS, ATTRIBUTE_MEMBERS),
        V_LIST => (LIST_MEMBERS, &[]),
        V_MAP => (MAP_MEMBERS, &[]),
        V_ERROR => (ERROR_MEMBERS, &[]),
        V_TEXT | V_CDATA | V_COMMENT | V_PI | V_DOCTYPE | V_NODE => (NODE_MEMBERS, &[]),
        _ => (&[], &[]),
    };
    first.iter().chain(second)
}

fn vtable_index(cpu: &mut Cpu, this: u32) -> Option<usize> {
    com::interface_of(cpu, dll(), this).map(|(v, _)| v)
}

/// GetIDsOfNames(this, iid, names, count, lcid, ids): names match
/// without regard to case; the names after the first, a method's
/// parameters, aren't known.
fn get_ids_of_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, _, names, count, _, ids] = args else {
        unreachable!()
    };
    let Some(vtable) = lookup(cpu, this).and(vtable_index(cpu, this)) else {
        return Some(E_INVALIDARG);
    };
    if names == 0 || ids == 0 || count == 0 {
        return Some(E_INVALIDARG);
    }
    let mut hr = S_OK;
    for i in 0..count {
        let at = cpu.bus.guest_read_32(names + 4 * i);
        let name = super::kernel32::read_wide_string(cpu, at)
            .map(|u| String::from_utf16_lossy(&u))
            .unwrap_or_default();
        let id = (i == 0)
            .then(|| members(vtable).find(|m| m.0.eq_ignore_ascii_case(&name)))
            .flatten()
            .map(|m| m.1 as u32);
        let id = id.unwrap_or_else(|| {
            hr = DISP_E_UNKNOWNNAME;
            u32::MAX
        });
        cpu.bus.guest_write_32(ids + 4 * i, id);
    }
    Some(hr)
}

fn handler(name: &str) -> Option<Handler> {
    table::APIS
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.handler)
}

/// Invoke(this, dispid, iid, lcid, flags, params, result, excepinfo,
/// argerr): the member's method, called with the parameters changed to
/// its types, its result put in a VARIANT.
fn invoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, dispid, iid, _, flags, params, result, _, _] = args else {
        unreachable!()
    };
    let Some(vtable) = lookup(cpu, this).and(vtable_index(cpu, this)) else {
        return Some(E_INVALIDARG);
    };
    if Guid::read(cpu, iid) != Some(com::GUID_NULL) {
        return Some(DISP_E_UNKNOWNINTERFACE);
    }
    let Some(member) = members(vtable).find(|m| m.1 as u32 == dispid) else {
        return Some(DISP_E_MEMBERNOTFOUND);
    };
    // DISPATCH_PROPERTYPUT and DISPATCH_PROPERTYPUTREF.
    let (api, signature) = if flags & 0xC != 0 {
        (member.4, member.5)
    } else {
        (member.2, member.3)
    };
    let Some(call) = handler(api) else {
        return Some(DISP_E_MEMBERNOTFOUND);
    };
    let (inputs, output) = signature.split_once("->").unwrap_or((signature, ""));
    let (vars, count) = if params != 0 && cpu.bus.guest_probe(params, 16, false) {
        (
            cpu.bus.guest_read_32(params),
            cpu.bus.guest_read_32(params + 8),
        )
    } else {
        (0, 0)
    };
    if (count as usize) < inputs.len() {
        return Some(if count == 0 {
            DISP_E_PARAMNOTOPTIONAL
        } else {
            DISP_E_BADPARAMCOUNT
        });
    }
    let mut call_args = vec![this];
    let mut strings = Vec::new();
    for (i, ty) in inputs.chars().enumerate() {
        // The parameters are in DISPPARAMS last first.
        let mut at = vars + 16 * (count - 1 - i as u32);
        if cpu.bus.guest_read_16(at) == VT_BYREF | VT_VARIANT {
            at = cpu.bus.guest_read_32(at + 8);
        }
        if ty == 'V' {
            for w in 0..4 {
                call_args.push(cpu.bus.guest_read_32(at + 4 * w));
            }
            continue;
        }
        let value = match variant::value(cpu, at) {
            Ok(v) => v,
            Err(e) => return Some(e),
        };
        let word = match (ty, &value) {
            ('D', Val::Iface(_, p)) => *p,
            ('D', Val::Null | Val::Empty) => 0,
            ('B', v) => {
                let text = match variant::text(v) {
                    Ok(t) => t,
                    Err(e) => return Some(e),
                };
                let s = super::oleaut32::new_bstr(cpu, &text);
                strings.push(s);
                s
            }
            ('L', Val::Int(n)) => *n as u32,
            ('O', Val::Bool(b)) => {
                if *b {
                    VARIANT_TRUE
                } else {
                    0
                }
            }
            ('O' | 'L', Val::Str(_)) | ('O', Val::Int(_)) => {
                let n = variant::text(&value)
                    .ok()
                    .and_then(|t| t.trim().parse::<i32>().ok());
                match n {
                    Some(0) => 0,
                    Some(n) if ty == 'L' => n as u32,
                    Some(_) => VARIANT_TRUE,
                    None => return Some(variant::DISP_E_TYPEMISMATCH),
                }
            }
            _ => return Some(variant::DISP_E_TYPEMISMATCH),
        };
        call_args.push(word);
    }
    let out = if output.is_empty() {
        0
    } else {
        let Some(out) = super::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, 16))
        else {
            return Some(E_OUTOFMEMORY);
        };
        cpu.bus.guest_fill(out, 16, 0);
        call_args.push(out);
        out
    };
    let hr = call(cpu, &call_args);
    for s in strings {
        super::oleaut32::free_bstr(cpu, s);
    }
    if out != 0 {
        let word = cpu.bus.guest_read_32(out);
        let keep = result != 0 && writable(cpu, result, 16);
        if keep {
            cpu.bus.guest_fill(result, 16, 0);
            match output {
                "V" => {
                    let mut bytes = [0u8; 16];
                    cpu.bus.guest_read_bytes(out, &mut bytes);
                    cpu.bus.guest_write_bytes(result, &bytes);
                }
                "B" => {
                    cpu.bus.guest_write_16(result, VT_BSTR);
                    cpu.bus.guest_write_32(result + 8, word);
                }
                "L" => {
                    cpu.bus.guest_write_16(result, VT_I4);
                    cpu.bus.guest_write_32(result + 8, word);
                }
                "O" => {
                    cpu.bus.guest_write_16(result, VT_BOOL);
                    cpu.bus.guest_write_16(result + 8, word as u16);
                }
                _ => {
                    cpu.bus.guest_write_16(result, VT_DISPATCH);
                    cpu.bus.guest_write_32(result + 8, word);
                }
            }
        } else {
            match output {
                "B" => super::oleaut32::free_bstr(cpu, word),
                "D" => release_iface(cpu, word),
                "V" if cpu.bus.guest_read_16(out) == VT_BSTR => {
                    let s = cpu.bus.guest_read_32(out + 8);
                    super::oleaut32::free_bstr(cpu, s)
                }
                _ => {}
            }
        }
        super::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, out));
    }
    hr
}

// IXMLDOMNode.

/// The node object `this`, or the HRESULT for a pointer that isn't one.
macro_rules! node {
    ($cpu:expr, $this:expr) => {
        match node_of($cpu, $this) {
            Some(found) => found,
            None => return Some(E_INVALIDARG),
        }
    };
}

fn node_get_node_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let name = tree(cpu, d).node_name(n).to_string();
    Some(give_bstr(cpu, args[1], Some(&name)))
}

/// nodeValue: the text of a text, CDATA or comment node, an attribute's
/// value, a processing instruction's data; NULL for the others.
fn node_value(tree: &Tree, n: usize) -> Option<String> {
    let node = &tree.nodes[n];
    match node.kind {
        dom::TEXT | dom::CDATA | dom::COMMENT | dom::PI | dom::ATTRIBUTE => {
            Some(node.value.clone())
        }
        _ => None,
    }
}

fn node_get_node_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let value = node_value(tree(cpu, d), n);
    Some(give_variant(cpu, args[1], value.as_deref()))
}

/// put_nodeValue(this, VARIANT): fails on the nodes that have no value.
fn node_put_node_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let text = match variant_arg(cpu, &args[1..5]).and_then(|v| variant::text(&v)) {
        Ok(text) => text,
        Err(e) => return Some(e),
    };
    let tree = tree(cpu, d);
    if node_value(tree, n).is_none() {
        return Some(E_FAIL);
    }
    tree.set_value(n, &text);
    Some(S_OK)
}

fn node_get_node_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let kind = tree(cpu, d).nodes[n].kind;
    Some(give_long(cpu, args[1], kind as u32))
}

fn node_get_parent_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let tree = tree(cpu, d);
    let parent = tree.nodes[n]
        .parent
        .filter(|_| tree.nodes[n].kind != dom::ATTRIBUTE);
    Some(give_node(cpu, args[1], d, parent))
}

/// A new list object of the document `d`.
fn give_list(cpu: &mut Cpu, out: u32, d: usize, parent: Option<usize>, nodes: Vec<usize>) -> u32 {
    if !writable(cpu, out, 4) {
        return E_INVALIDARG;
    }
    let kind = Kind::List {
        parent,
        nodes,
        cursor: 0,
    };
    let iface = new_object(cpu, d, kind, V_LIST);
    give_iface(cpu, out, iface)
}

fn node_get_child_nodes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    Some(give_list(cpu, args[1], d, Some(n), Vec::new()))
}

fn node_get_first_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let first = tree(cpu, d).children(n).first().copied();
    Some(give_node(cpu, args[1], d, first))
}

fn node_get_last_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let last = tree(cpu, d).children(n).last().copied();
    Some(give_node(cpu, args[1], d, last))
}

fn node_get_previous_sibling(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let sibling = tree(cpu, d).sibling(n, -1);
    Some(give_node(cpu, args[1], d, sibling))
}

fn node_get_next_sibling(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let sibling = tree(cpu, d).sibling(n, 1);
    Some(give_node(cpu, args[1], d, sibling))
}

/// attributes: an element's map; NULL for the other nodes.
fn node_get_attributes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let out = args[1];
    if tree(cpu, d).nodes[n].kind != dom::ELEMENT {
        return Some(give_node(cpu, out, d, None));
    }
    if !writable(cpu, out, 4) {
        return Some(E_INVALIDARG);
    }
    let kind = Kind::Map {
        element: n,
        cursor: 0,
    };
    let iface = new_object(cpu, d, kind, V_MAP);
    Some(give_iface(cpu, out, iface))
}

/// The node object `iface` of the document `d`.
fn node_in(cpu: &mut Cpu, iface: u32, d: usize) -> Option<usize> {
    node_of(cpu, iface)
        .filter(|&(doc, _)| doc == d)
        .map(|(_, n)| n)
}

/// Put `child` under `parent`, before `before` or last: the nodes of a
/// fragment in its place. Fails, as MSXML does, for a node that can't
/// go there.
fn insert(tree: &mut Tree, parent: usize, child: usize, before: Option<usize>) -> bool {
    let kind = tree.nodes[child].kind;
    let parent_kind = tree.nodes[parent].kind;
    let allowed = match parent_kind {
        dom::ELEMENT | dom::FRAGMENT | dom::ENTITY_REFERENCE => {
            !matches!(kind, dom::ATTRIBUTE | dom::DOCUMENT | dom::DOCTYPE)
        }
        dom::DOCUMENT => {
            matches!(kind, dom::PI | dom::COMMENT | dom::FRAGMENT | dom::DOCTYPE)
                || (kind == dom::ELEMENT && tree.document_element().is_none())
        }
        dom::ATTRIBUTE => matches!(kind, dom::TEXT | dom::ENTITY_REFERENCE),
        _ => false,
    };
    if !allowed || tree.is_within(parent, child) {
        return false;
    }
    if before.is_some_and(|b| tree.nodes[b].parent != Some(parent)) {
        return false;
    }
    if kind == dom::FRAGMENT {
        for c in tree.nodes[child].children.clone() {
            tree.link(parent, c, before);
        }
    } else {
        tree.link(parent, child, before);
    }
    if parent_kind == dom::ATTRIBUTE {
        let value = tree.text(parent, true);
        tree.nodes[parent].value = value;
    }
    true
}

/// insertBefore(this, new, VARIANT before, out).
fn node_insert_before(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let before = match variant_arg(cpu, &args[2..6]) {
        Ok(Val::Iface(_, 0) | Val::Null | Val::Empty) => None,
        Ok(Val::Iface(_, p)) => match node_in(cpu, p, d) {
            Some(b) => Some(b),
            None => return Some(E_INVALIDARG),
        },
        Ok(_) => return Some(variant::DISP_E_TYPEMISMATCH),
        Err(e) => return Some(e),
    };
    add_child(cpu, d, n, args[1], before, args[6])
}

fn add_child(
    cpu: &mut Cpu,
    d: usize,
    parent: usize,
    new: u32,
    before: Option<usize>,
    out: u32,
) -> Option<u32> {
    let Some(child) = node_in(cpu, new, d) else {
        return Some(E_INVALIDARG);
    };
    if !insert(tree(cpu, d), parent, child, before) {
        return Some(E_FAIL);
    }
    if out == 0 {
        return Some(S_OK);
    }
    Some(give_node(cpu, out, d, Some(child)))
}

fn node_append_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    add_child(cpu, d, n, args[1], None, args[2])
}

/// replaceChild(this, new, old, out): `old` at `out`.
fn node_replace_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let Some(old) = node_in(cpu, args[2], d) else {
        return Some(E_INVALIDARG);
    };
    if tree(cpu, d).nodes[old].parent != Some(n) {
        return Some(E_INVALIDARG);
    }
    let Some(new) = node_in(cpu, args[1], d) else {
        return Some(E_INVALIDARG);
    };
    if new != old {
        let tree = tree(cpu, d);
        // The old node goes first, so that a new element can take the
        // document element's place. The new one goes before the node
        // after the old one, or before the next when that is the new
        // one, which leaves its place first.
        let children = &tree.nodes[n].children;
        let mut following = children.iter().skip_while(|&&c| c != old).skip(1).copied();
        let next = following.next();
        let after = if next == Some(new) {
            following.next()
        } else {
            next
        };
        tree.unlink(old);
        if !insert(tree, n, new, after) {
            tree.link(n, old, next);
            return Some(E_FAIL);
        }
    }
    if args[3] == 0 {
        return Some(S_OK);
    }
    Some(give_node(cpu, args[3], d, Some(old)))
}

/// removeChild(this, old, out).
fn node_remove_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let Some(old) = node_in(cpu, args[1], d) else {
        return Some(E_INVALIDARG);
    };
    let tree = tree(cpu, d);
    if tree.nodes[old].parent != Some(n) || tree.nodes[old].kind == dom::ATTRIBUTE {
        return Some(E_INVALIDARG);
    }
    tree.unlink(old);
    if args[2] == 0 {
        return Some(S_OK);
    }
    Some(give_node(cpu, args[2], d, Some(old)))
}

/// hasChildNodes: S_FALSE and false for none.
fn node_has_child_nodes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let has = !tree(cpu, d).children(n).is_empty();
    let hr = give_bool(cpu, args[1], has);
    Some(if hr == S_OK && !has { S_FALSE } else { hr })
}

fn node_get_owner_document(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let owner = (n != ROOT).then_some(ROOT);
    Some(give_node(cpu, args[1], d, owner))
}

/// cloneNode(this, deep, out): a copy outside the tree.
fn node_clone_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    if n == ROOT {
        return missing(cpu, "IXMLDOMNode::cloneNode of a document");
    }
    if !writable(cpu, args[2], 4) {
        return Some(E_INVALIDARG);
    }
    let copy = tree(cpu, d).clone_node(n, args[1] as u16 != 0);
    Some(give_node(cpu, args[2], d, Some(copy)))
}

fn node_get_node_type_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let name = match tree(cpu, d).nodes[n].kind {
        dom::ELEMENT => "element",
        dom::ATTRIBUTE => "attribute",
        dom::TEXT => "text",
        dom::CDATA => "cdatasection",
        dom::ENTITY_REFERENCE => "entityreference",
        dom::PI => "processinginstruction",
        dom::COMMENT => "comment",
        dom::DOCUMENT => "document",
        dom::DOCTYPE => "documenttype",
        _ => "documentfragment",
    };
    Some(give_bstr(cpu, args[1], Some(name)))
}

fn node_get_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let doc = document(cpu, d);
    let text = doc.tree.text(n, doc.preserve);
    Some(give_bstr(cpu, args[1], Some(&text)))
}

/// Set the text of the node `n`: an element's or a document fragment's
/// children become one text node.
fn set_text(tree: &mut Tree, n: usize, text: &str) -> u32 {
    match tree.nodes[n].kind {
        dom::ELEMENT | dom::FRAGMENT => {
            for c in tree.nodes[n].children.clone() {
                tree.unlink(c);
            }
            if !text.is_empty() {
                let t = tree.add(dom::TEXT, "", text);
                tree.link(n, t, None);
            }
            S_OK
        }
        dom::TEXT | dom::CDATA | dom::COMMENT | dom::PI | dom::ATTRIBUTE => {
            tree.set_value(n, text);
            S_OK
        }
        _ => E_FAIL,
    }
}

/// put_text(this, text), and put_data of character data and processing
/// instructions.
fn node_put_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let text = bstr(cpu, args[1]);
    Some(set_text(tree(cpu, d), n, &text))
}

/// specified: true, as nothing comes from a DTD's defaults.
fn node_get_specified(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let _ = node!(cpu, args[0]);
    Some(give_bool(cpu, args[1], true))
}

/// nodeTypedValue: with no data type, the text of an element or an
/// attribute, a VT_BSTR, and nodeValue for the other nodes.
fn node_get_node_typed_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let doc = document(cpu, d);
    let value = match doc.tree.nodes[n].kind {
        dom::ELEMENT | dom::ATTRIBUTE => Some(doc.tree.text(n, doc.preserve)),
        _ => node_value(&doc.tree, n),
    };
    Some(give_variant(cpu, args[1], value.as_deref()))
}

/// dataType: none, NULL, as no schema gives one.
fn node_get_data_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let _ = node!(cpu, args[0]);
    Some(give_variant(cpu, args[1], None))
}

fn node_get_xml(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let xml = tree(cpu, d).xml(n);
    Some(give_bstr(cpu, args[1], Some(&xml)))
}

/// The nodes the pattern `pattern` selects from the node `n`, or None
/// for a pattern that fails, with a log line.
fn select(cpu: &mut Cpu, d: usize, n: usize, pattern: u32) -> Option<Vec<usize>> {
    let pattern = bstr(cpu, pattern);
    let doc = document(cpu, d);
    let found = pattern::select(&doc.tree, n, &pattern, doc.preserve);
    if found.is_none() {
        cpu.bus.log_string(&format!(
            "[W32] MSXML.DLL: selectNodes(\"{pattern}\"), a pattern the built-in DLL can't \
             read: it fails"
        ));
    }
    found
}

/// selectNodes(this, pattern, out): E_FAIL for a pattern that isn't
/// one, an empty list for one that finds nothing.
fn node_select_nodes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    if !writable(cpu, args[2], 4) {
        return Some(E_INVALIDARG);
    }
    let Some(nodes) = select(cpu, d, n, args[1]) else {
        return Some(E_FAIL);
    };
    Some(give_list(cpu, args[2], d, None, nodes))
}

/// selectSingleNode(this, pattern, out): S_FALSE for none, with `out`
/// left as it was, as on Windows 98 SE.
fn node_select_single_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    if !writable(cpu, args[2], 4) {
        return Some(E_INVALIDARG);
    }
    let Some(nodes) = select(cpu, d, n, args[1]) else {
        return Some(E_FAIL);
    };
    match nodes.first() {
        Some(&first) => Some(give_node(cpu, args[2], d, Some(first))),
        None => Some(S_FALSE),
    }
}

/// parsed: true, as loading ends before load returns.
fn node_get_parsed(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let _ = node!(cpu, args[0]);
    Some(give_bool(cpu, args[1], true))
}

/// prefix: the part of the name before its colon, empty for none.
fn node_get_prefix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let name = tree(cpu, d).node_name(n).to_string();
    let prefix = match name.split_once(':') {
        Some((prefix, _)) if !name.starts_with('#') => prefix,
        _ => "",
    };
    Some(give_bstr(cpu, args[1], Some(prefix)))
}

/// baseName: the name after its prefix.
fn node_get_base_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let tree = tree(cpu, d);
    let base = match tree.nodes[n].kind {
        dom::ELEMENT | dom::ATTRIBUTE | dom::PI | dom::ENTITY_REFERENCE | dom::DOCTYPE => {
            let name = &tree.nodes[n].name;
            name.split_once(':')
                .map_or(name.as_str(), |(_, b)| b)
                .to_string()
        }
        _ => String::new(),
    };
    Some(give_bstr(cpu, args[1], Some(&base)))
}

// IXMLDOMDocument.

/// The document object `this`.
macro_rules! doc {
    ($cpu:expr, $this:expr) => {
        match node_of($cpu, $this) {
            Some((d, ROOT)) => d,
            _ => return Some(E_INVALIDARG),
        }
    };
}

fn document_get_doctype(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let tree = tree(cpu, d);
    let doctype = tree
        .children(ROOT)
        .into_iter()
        .find(|&c| tree.nodes[c].kind == dom::DOCTYPE);
    Some(give_node(cpu, args[1], d, doctype))
}

fn document_get_document_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let root = tree(cpu, d).document_element();
    Some(give_node(cpu, args[1], d, root))
}

/// putref_documentElement(this, element): the element in place of the
/// document element, or after the other nodes when there is none.
fn document_putref_document_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let Some(element) = node_in(cpu, args[1], d) else {
        return Some(E_INVALIDARG);
    };
    let tree = tree(cpu, d);
    if tree.nodes[element].kind != dom::ELEMENT {
        return Some(E_INVALIDARG);
    }
    match tree.document_element() {
        Some(old) if old == element => {}
        Some(old) => {
            tree.link(ROOT, element, Some(old));
            tree.unlink(old);
        }
        None => tree.link(ROOT, element, None),
    }
    Some(S_OK)
}

/// A new node of the document, outside its tree.
fn create(cpu: &mut Cpu, args: &[u32], kind: u8, name: &str, value: &str, out: u32) -> u32 {
    let d = match node_of(cpu, args[0]) {
        Some((d, ROOT)) => d,
        _ => return E_INVALIDARG,
    };
    if !writable(cpu, out, 4) {
        return E_INVALIDARG;
    }
    let node = tree(cpu, d).add(kind, name, value);
    give_node(cpu, out, d, Some(node))
}

fn document_create_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = bstr(cpu, args[1]);
    Some(create(cpu, args, dom::ELEMENT, &name, "", args[2]))
}

fn document_create_document_fragment(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(create(cpu, args, dom::FRAGMENT, "", "", args[1]))
}

fn document_create_text_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = bstr(cpu, args[1]);
    Some(create(cpu, args, dom::TEXT, "", &text, args[2]))
}

fn document_create_comment(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = bstr(cpu, args[1]);
    Some(create(cpu, args, dom::COMMENT, "", &text, args[2]))
}

fn document_create_cdata_section(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = bstr(cpu, args[1]);
    Some(create(cpu, args, dom::CDATA, "", &text, args[2]))
}

fn document_create_pi(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let target = bstr(cpu, args[1]);
    let data = bstr(cpu, args[2]);
    Some(create(cpu, args, dom::PI, &target, &data, args[3]))
}

fn document_create_attribute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = bstr(cpu, args[1]);
    Some(create(cpu, args, dom::ATTRIBUTE, &name, "", args[2]))
}

fn document_create_entity_reference(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = bstr(cpu, args[1]);
    Some(create(cpu, args, dom::ENTITY_REFERENCE, &name, "", args[2]))
}

/// createNode(this, VARIANT type, name, namespace, out): the type as a
/// number or as nodeTypeString's name.
fn document_create_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let kind = match variant_arg(cpu, &args[1..5]) {
        Ok(Val::Int(n)) => n,
        Ok(Val::Str(units)) => {
            let names = [
                "element",
                "attribute",
                "text",
                "cdatasection",
                "entityreference",
                "entity",
                "processinginstruction",
                "comment",
                "document",
                "documenttype",
                "documentfragment",
            ];
            let name = String::from_utf16_lossy(&units);
            match names.iter().position(|n| n.eq_ignore_ascii_case(&name)) {
                Some(i) => i as i64 + 1,
                None => return Some(E_INVALIDARG),
            }
        }
        Ok(_) => return Some(variant::DISP_E_TYPEMISMATCH),
        Err(e) => return Some(e),
    };
    let name = bstr(cpu, args[5]);
    if args[6] != 0 && !bstr(cpu, args[6]).is_empty() {
        return missing(cpu, "IXMLDOMDocument::createNode in a namespace");
    }
    let out = args[7];
    let kind = match kind {
        1 => dom::ELEMENT,
        2 => dom::ATTRIBUTE,
        3 => dom::TEXT,
        4 => dom::CDATA,
        5 => dom::ENTITY_REFERENCE,
        7 => dom::PI,
        8 => dom::COMMENT,
        11 => dom::FRAGMENT,
        _ => return missing(cpu, "IXMLDOMDocument::createNode of this type"),
    };
    let (name, value) = match kind {
        dom::TEXT | dom::CDATA | dom::COMMENT | dom::FRAGMENT => ("", ""),
        _ => (name.as_str(), ""),
    };
    Some(create(cpu, args, kind, name, value, out))
}

fn document_get_elements_by_tag_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let found = tree(cpu, d).elements_named(ROOT, &name);
    Some(give_list(cpu, args[2], d, None, found))
}

/// What a load or loadXML leaves: the tree, or the error and an empty
/// document. Returns whether the document loaded.
fn finish_load(cpu: &mut Cpu, d: usize, parsed: Result<Tree, Failure>) -> bool {
    // The old tree's nodes stay only while an object holds one of them:
    // a node other than the document, a list or a map. A program that
    // loads file after file into one document doesn't keep them all.
    let held =
        state(cpu).objects.iter().flatten().any(|o| {
            o.document == d && !matches!(o.kind, Kind::Node { node: ROOT } | Kind::Error {})
        });
    let doc = document(cpu, d);
    match parsed {
        Ok(tree) => {
            doc.tree.replace_content(tree, held);
            doc.error = None;
            true
        }
        Err(failure) => {
            doc.tree.replace_content(Tree::default(), held);
            doc.error = Some(failure);
            false
        }
    }
}

fn parse(cpu: &mut Cpu, d: usize, text: &str) -> Result<Tree, Failure> {
    let doc = document(cpu, d);
    dom::parse(text, doc.preserve, doc.validate)
}

/// loadXML(this, text, out): S_FALSE and false when the text isn't a
/// document, which then is empty.
fn document_load_xml(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let text = bstr(cpu, args[1]);
    let parsed = parse(cpu, d, &text);
    document(cpu, d).url = None;
    let loaded = finish_load(cpu, d, parsed);
    if args[2] != 0 {
        give_bool(cpu, args[2], loaded);
    }
    Some(if loaded { S_OK } else { S_FALSE })
}

/// The text of a file's bytes: UTF-16 or UTF-8 with its byte order mark,
/// UTF-8, or else a byte for each character, as a document that names a
/// Windows code page in its declaration has them.
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_be_bytes(c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// The path of a file URL with its escapes (`%20` and the others)
/// replaced by the bytes they stand for.
fn unescape_url(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect())
}

/// The file URL of the path `path`, as load gives it: the full path
/// with forward slashes, after "file:///".
fn file_url(cpu: &mut Cpu, path: &str) -> String {
    let path = path.replace('/', "\\");
    let full = if path.len() >= 2 && path.as_bytes()[1] == b':' {
        path
    } else {
        let dir = super::kernel32::files::current_directory(cpu);
        let dir = dir.trim_end_matches('\\');
        match path.strip_prefix('\\') {
            Some(rest) => format!("{}\\{}", &dir[..2.min(dir.len())], rest),
            None => format!("{dir}\\{path}"),
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split('\\') {
        match part {
            "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    format!("file:///{}", parts.join("/"))
}

/// load(this, VARIANT source, out): a file, by its path or its file
/// URL, read before load returns, as Windows 98 SE reads one even with
/// async set.
fn document_load(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let out = args[5];
    // Windows 98 SE loads nothing without a place for the result.
    if !writable(cpu, out, 2) {
        return Some(E_INVALIDARG);
    }
    let source = match variant_arg(cpu, &args[1..5]) {
        Ok(Val::Iface(..)) => return missing(cpu, "IXMLDOMDocument::load from an object"),
        Ok(v) => match variant::text(&v) {
            Ok(text) => text,
            Err(e) => return Some(e),
        },
        Err(e) => return Some(e),
    };
    let lower = source.to_ascii_lowercase();
    if lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("ftp:") {
        return missing(cpu, "IXMLDOMDocument::load from the network");
    }
    let path = match lower.strip_prefix("file:") {
        Some(_) => unescape_url(source[5..].trim_start_matches('/')).replace('/', "\\"),
        None => source.clone(),
    };
    let failure = |code: u32, reason: &str, url: Option<String>| {
        let mut f = dom::failure(code, format!("{reason}\r\n"));
        f.url = url;
        f
    };
    let parsed = if path.is_empty() {
        document(cpu, d).url = Some(String::new());
        Err(failure(E_INVALIDARG, "The parameter is incorrect.", None))
    } else {
        let url = file_url(cpu, &path);
        document(cpu, d).url = Some(url.clone());
        match super::kernel32::files::read_whole(cpu, &path) {
            Ok(bytes) => {
                let text = decode(&bytes);
                parse(cpu, d, &text).map_err(|mut f| {
                    f.url = Some(url);
                    f
                })
            }
            Err(ERROR_PATH_NOT_FOUND) => Err(failure(
                E_PATH_NOT_FOUND,
                "The system cannot find the path specified.",
                Some(source.clone()),
            )),
            Err(_) => Err(failure(
                INET_E_OBJECT_NOT_FOUND,
                "The system cannot locate the object specified.",
                Some(source.clone()),
            )),
        }
    };
    let loaded = finish_load(cpu, d, parsed);
    give_bool(cpu, out, loaded);
    Some(if loaded { S_OK } else { S_FALSE })
}

/// readyState: 4, complete, as loading ends before load returns.
fn document_get_ready_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let _ = doc!(cpu, args[0]);
    Some(give_long(cpu, args[1], 4))
}

fn document_get_parse_error(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    if !writable(cpu, args[1], 4) {
        return Some(E_INVALIDARG);
    }
    let iface = new_object(cpu, d, Kind::Error {}, V_ERROR);
    Some(give_iface(cpu, args[1], iface))
}

fn document_get_url(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    // NULL until a load names a file, "" after load of an empty name.
    let url = document(cpu, d).url.clone();
    Some(give_bstr(cpu, args[1], url.as_deref()))
}

/// The document's flag that `field` picks, got or put.
fn flag(cpu: &mut Cpu, args: &[u32], put: bool, field: fn(&mut Document) -> &mut bool) -> u32 {
    let d = match node_of(cpu, args[0]) {
        Some((d, ROOT)) => d,
        _ => return E_INVALIDARG,
    };
    if put {
        *field(document(cpu, d)) = args[1] as u16 != 0;
        return S_OK;
    }
    let value = *field(document(cpu, d));
    give_bool(cpu, args[1], value)
}

fn document_get_async(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, false, |d| &mut d.load_async))
}

fn document_put_async(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, true, |d| &mut d.load_async))
}

fn document_get_validate_on_parse(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, false, |d| &mut d.validate))
}

fn document_put_validate_on_parse(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, true, |d| &mut d.validate))
}

fn document_get_resolve_externals(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, false, |d| &mut d.resolve))
}

fn document_put_resolve_externals(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, true, |d| &mut d.resolve))
}

fn document_get_preserve_white_space(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, false, |d| &mut d.preserve))
}

fn document_put_preserve_white_space(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(flag(cpu, args, true, |d| &mut d.preserve))
}

/// abort: nothing, as no load is under way after load returns.
fn document_abort(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let _ = doc!(cpu, args[0]);
    Some(S_OK)
}

/// save(this, VARIANT destination): to a file, by its path, the
/// document's xml as it is, with no byte order mark.
fn document_save(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let d = doc!(cpu, args[0]);
    let path = match variant_arg(cpu, &args[1..5]) {
        Ok(Val::Str(units)) => String::from_utf16_lossy(&units),
        Ok(_) => return missing(cpu, "IXMLDOMDocument::save to an object"),
        Err(e) => return Some(e),
    };
    let xml = tree(cpu, d).xml(ROOT);
    match super::kernel32::files::write_whole(cpu, &path, xml.as_bytes()) {
        Ok(()) => Some(S_OK),
        Err(e) => Some(0x8007_0000 | (e & 0xFFFF)),
    }
}

// IXMLDOMElement.

/// The element object `this`.
macro_rules! element {
    ($cpu:expr, $this:expr) => {{
        let (d, n) = node!($cpu, $this);
        if tree($cpu, d).nodes[n].kind != dom::ELEMENT {
            return Some(E_INVALIDARG);
        }
        (d, n)
    }};
}

fn element_get_tag_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    node_get_node_name(cpu, args)
}

/// getAttribute(this, name, out): S_FALSE and VT_NULL for a name the
/// element doesn't have.
fn element_get_attribute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let tree = tree(cpu, d);
    let value = tree
        .attribute(n, &name)
        .map(|a| tree.nodes[a].value.clone());
    Some(give_variant(cpu, args[2], value.as_deref()))
}

/// setAttribute(this, name, VARIANT value).
fn element_set_attribute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let value = match variant_arg(cpu, &args[2..6]).and_then(|v| variant::text(&v)) {
        Ok(text) => text,
        Err(e) => return Some(e),
    };
    tree(cpu, d).set_attribute(n, &name, &value);
    Some(S_OK)
}

fn element_remove_attribute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let tree = tree(cpu, d);
    match tree.attribute(n, &name) {
        Some(a) => {
            tree.unlink(a);
            Some(S_OK)
        }
        None => Some(S_FALSE),
    }
}

fn element_get_attribute_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let a = tree(cpu, d).attribute(n, &name);
    Some(give_node(cpu, args[2], d, a))
}

/// Put the attribute node `iface` on the element `n`: the one of its
/// name that it replaces at `out`, or NULL.
fn put_attribute(cpu: &mut Cpu, d: usize, n: usize, iface: u32, out: u32) -> Option<u32> {
    let Some(a) = node_in(cpu, iface, d) else {
        return Some(E_INVALIDARG);
    };
    let tree = tree(cpu, d);
    if tree.nodes[a].kind != dom::ATTRIBUTE || tree.nodes[a].parent.is_some_and(|p| p != n) {
        return Some(E_INVALIDARG);
    }
    let name = tree.nodes[a].name.clone();
    let old = tree.attribute(n, &name).filter(|&o| o != a);
    let at = old.and_then(|o| tree.nodes[n].attributes.iter().position(|&x| x == o));
    if let Some(o) = old {
        tree.unlink(o);
    }
    if tree.nodes[a].parent.is_none() {
        let attributes = &mut tree.nodes[n].attributes;
        attributes.insert(at.unwrap_or(attributes.len()), a);
        tree.nodes[a].parent = Some(n);
    }
    if out == 0 {
        return Some(S_OK);
    }
    Some(give_node(cpu, out, d, old))
}

fn element_set_attribute_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    put_attribute(cpu, d, n, args[1], args[2])
}

fn element_remove_attribute_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    let Some(a) = node_in(cpu, args[1], d) else {
        return Some(E_INVALIDARG);
    };
    let tree = tree(cpu, d);
    if !tree.nodes[n].attributes.contains(&a) {
        return Some(E_INVALIDARG);
    }
    tree.unlink(a);
    if args[2] == 0 {
        return Some(S_OK);
    }
    Some(give_node(cpu, args[2], d, Some(a)))
}

fn element_get_elements_by_tag_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let found = tree(cpu, d).elements_named(n, &name);
    Some(give_list(cpu, args[2], d, None, found))
}

/// normalize: neighbouring text nodes under the element become one.
fn element_normalize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = element!(cpu, args[0]);
    normalize(tree(cpu, d), n);
    Some(S_OK)
}

fn normalize(tree: &mut Tree, n: usize) {
    let mut previous: Option<usize> = None;
    for c in tree.nodes[n].children.clone() {
        let node = &tree.nodes[c];
        if node.kind == dom::TEXT && !node.hidden {
            if let Some(p) = previous {
                let text = tree.nodes[c].value.clone();
                tree.nodes[p].value.push_str(&text);
                tree.unlink(c);
                continue;
            }
            previous = Some(c);
        } else {
            previous = None;
            if node.kind == dom::ELEMENT {
                normalize(tree, c);
            }
        }
    }
}

// IXMLDOMCharacterData and IXMLDOMText, by UTF-16 units as the DOM
// counts.

fn units(cpu: &mut Cpu, d: usize, n: usize) -> Vec<u16> {
    tree(cpu, d).nodes[n].value.encode_utf16().collect()
}

fn set_units(cpu: &mut Cpu, d: usize, n: usize, units: &[u16]) {
    tree(cpu, d).set_value(n, &String::from_utf16_lossy(units));
}

fn char_get_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let value = tree(cpu, d).nodes[n].value.clone();
    Some(give_bstr(cpu, args[1], Some(&value)))
}

fn char_get_length(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let len = units(cpu, d, n).len() as u32;
    Some(give_long(cpu, args[1], len))
}

/// The range of `count` units from `offset` in a text of `len` units,
/// cut at its end; None for an offset past it or a negative one.
fn range(offset: u32, count: u32, len: usize) -> Option<std::ops::Range<usize>> {
    let (offset, count) = (offset as i32, count as i32);
    if offset < 0 || count < 0 || offset as usize > len {
        return None;
    }
    let start = offset as usize;
    Some(start..(start + count as usize).min(len))
}

fn char_substring_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let u = units(cpu, d, n);
    let Some(r) = range(args[1], args[2], u.len()) else {
        return Some(E_INVALIDARG);
    };
    let text = String::from_utf16_lossy(&u[r]);
    Some(give_bstr(cpu, args[3], Some(&text)))
}

fn char_append_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let mut u = units(cpu, d, n);
    u.extend(bstr(cpu, args[1]).encode_utf16());
    set_units(cpu, d, n, &u);
    Some(S_OK)
}

fn char_insert_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let mut u = units(cpu, d, n);
    let Some(r) = range(args[1], 0, u.len()) else {
        return Some(E_INVALIDARG);
    };
    let add: Vec<u16> = bstr(cpu, args[2]).encode_utf16().collect();
    u.splice(r, add);
    set_units(cpu, d, n, &u);
    Some(S_OK)
}

fn char_delete_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let mut u = units(cpu, d, n);
    let Some(r) = range(args[1], args[2], u.len()) else {
        return Some(E_INVALIDARG);
    };
    u.drain(r);
    set_units(cpu, d, n, &u);
    Some(S_OK)
}

fn char_replace_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let mut u = units(cpu, d, n);
    let Some(r) = range(args[1], args[2], u.len()) else {
        return Some(E_INVALIDARG);
    };
    let add: Vec<u16> = bstr(cpu, args[3]).encode_utf16().collect();
    u.splice(r, add);
    set_units(cpu, d, n, &u);
    Some(S_OK)
}

/// splitText(this, offset, out): the text after `offset` in a new text
/// node after this one.
fn text_split_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, n) = node!(cpu, args[0]);
    let u = units(cpu, d, n);
    let Some(r) = range(args[1], u32::MAX >> 1, u.len()) else {
        return Some(E_INVALIDARG);
    };
    let tail = String::from_utf16_lossy(&u[r.clone()]);
    set_units(cpu, d, n, &u[..r.start]);
    let tree = tree(cpu, d);
    let kind = tree.nodes[n].kind;
    let new = tree.add(kind, "", &tail);
    if let Some(parent) = tree.nodes[n].parent {
        let after = tree.nodes[parent]
            .children
            .iter()
            .position(|&c| c == n)
            .and_then(|i| tree.nodes[parent].children.get(i + 1).copied());
        tree.link(parent, new, after);
    }
    if args[2] == 0 {
        return Some(S_OK);
    }
    Some(give_node(cpu, args[2], d, Some(new)))
}

// IXMLDOMNodeList and IXMLDOMNamedNodeMap.

/// The nodes of the list or map object `this`, its document and place.
fn list_of(cpu: &mut Cpu, this: u32) -> Option<(usize, usize, Vec<usize>)> {
    let slot = lookup(cpu, this)?;
    let o = object(cpu, slot);
    let d = o.document;
    let nodes = match &o.kind {
        Kind::List {
            parent: Some(p), ..
        } => {
            let p = *p;
            tree(cpu, d).children(p)
        }
        Kind::List { nodes, .. } => nodes.clone(),
        Kind::Map { element, .. } => {
            let e = *element;
            tree(cpu, d).nodes[e].attributes.clone()
        }
        _ => return None,
    };
    Some((slot, d, nodes))
}

macro_rules! list {
    ($cpu:expr, $this:expr) => {
        match list_of($cpu, $this) {
            Some(found) => found,
            None => return Some(E_INVALIDARG),
        }
    };
}

fn cursor(o: &mut Object) -> &mut usize {
    match &mut o.kind {
        Kind::List { cursor, .. } | Kind::Map { cursor, .. } => cursor,
        _ => unreachable!("a list's object"),
    }
}

/// item(this, index, out): S_FALSE and NULL out of range.
fn list_get_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, d, nodes) = list!(cpu, args[0]);
    let node = usize::try_from(args[1] as i32)
        .ok()
        .and_then(|i| nodes.get(i).copied());
    Some(give_node(cpu, args[2], d, node))
}

fn list_get_length(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, _, nodes) = list!(cpu, args[0]);
    Some(give_long(cpu, args[1], nodes.len() as u32))
}

/// nextNode(this, out): S_FALSE and NULL after the last.
fn list_next_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (slot, d, nodes) = list!(cpu, args[0]);
    let at = *cursor(object(cpu, slot));
    let node = nodes.get(at).copied();
    if node.is_some() && writable(cpu, args[1], 4) {
        *cursor(object(cpu, slot)) += 1;
    }
    Some(give_node(cpu, args[1], d, node))
}

fn list_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (slot, _, _) = list!(cpu, args[0]);
    *cursor(object(cpu, slot)) = 0;
    Some(S_OK)
}

/// The element of the map object `this`.
fn map_of(cpu: &mut Cpu, this: u32) -> Option<(usize, usize)> {
    let slot = lookup(cpu, this)?;
    let o = object(cpu, slot);
    match o.kind {
        Kind::Map { element, .. } => Some((o.document, element)),
        _ => None,
    }
}

macro_rules! map {
    ($cpu:expr, $this:expr) => {
        match map_of($cpu, $this) {
            Some(found) => found,
            None => return Some(E_INVALIDARG),
        }
    };
}

/// getNamedItem(this, name, out): S_FALSE and NULL for none.
fn map_get_named_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, e) = map!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let a = tree(cpu, d).attribute(e, &name);
    Some(give_node(cpu, args[2], d, a))
}

fn map_set_named_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, e) = map!(cpu, args[0]);
    put_attribute(cpu, d, e, args[1], args[2])
}

/// removeNamedItem(this, name, out): the attribute taken off, or
/// S_FALSE and NULL.
fn map_remove_named_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, e) = map!(cpu, args[0]);
    let name = bstr(cpu, args[1]);
    let a = tree(cpu, d).attribute(e, &name);
    if let Some(a) = a {
        tree(cpu, d).unlink(a);
    }
    if args[2] == 0 {
        return Some(if a.is_some() { S_OK } else { S_FALSE });
    }
    Some(give_node(cpu, args[2], d, a))
}

/// getQualifiedItem(this, base, namespace, out): attributes in no
/// namespace only, as no document here has namespaces.
fn map_get_qualified_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[2] != 0 && !bstr(cpu, args[2]).is_empty() {
        return missing(cpu, "IXMLDOMNamedNodeMap::getQualifiedItem in a namespace");
    }
    map_get_named_item(cpu, &[args[0], args[1], args[3]])
}

fn map_remove_qualified_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[2] != 0 && !bstr(cpu, args[2]).is_empty() {
        return missing(
            cpu,
            "IXMLDOMNamedNodeMap::removeQualifiedItem in a namespace",
        );
    }
    map_remove_named_item(cpu, &[args[0], args[1], args[3]])
}

// IXMLDOMParseError: the document's last load's error, or S_FALSE with
// 0 or NULL after one that loaded.

fn failure_of(cpu: &mut Cpu, this: u32) -> Option<Option<Failure>> {
    let slot = lookup(cpu, this)?;
    let o = object(cpu, slot);
    if o.kind != (Kind::Error {}) {
        return None;
    }
    let d = o.document;
    Some(document(cpu, d).error.clone())
}

macro_rules! failure {
    ($cpu:expr, $this:expr) => {
        match failure_of($cpu, $this) {
            Some(found) => found,
            None => return Some(E_INVALIDARG),
        }
    };
}

fn error_long(cpu: &mut Cpu, args: &[u32], field: fn(&Failure) -> u32) -> Option<u32> {
    let failure = failure!(cpu, args[0]);
    let value = failure.as_ref().map_or(0, field);
    let hr = give_long(cpu, args[1], value);
    // S_FALSE when the load had no error. After one, a field that is 0,
    // as the place of an error with none, gives S_OK.
    Some(if hr == S_OK && failure.is_none() {
        S_FALSE
    } else {
        hr
    })
}

fn error_get_error_code(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    error_long(cpu, args, |f| f.code)
}

fn error_get_line(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    error_long(cpu, args, |f| f.line)
}

fn error_get_linepos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    error_long(cpu, args, |f| f.linepos)
}

fn error_get_filepos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    error_long(cpu, args, |f| f.filepos)
}

fn error_get_url(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let failure = failure!(cpu, args[0]);
    let url = failure.and_then(|f| f.url).filter(|u| !u.is_empty());
    Some(give_bstr(cpu, args[1], url.as_deref()))
}

fn error_get_reason(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let failure = failure!(cpu, args[0]);
    Some(give_bstr(
        cpu,
        args[1],
        failure.map(|f| f.reason).as_deref(),
    ))
}

fn error_get_src_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let failure = failure!(cpu, args[0]);
    let text = failure.and_then(|f| f.src_text);
    Some(give_bstr(cpu, args[1], text.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every vtable's methods are among the DLL's functions, and the
    /// node interfaces start with IXMLDOMNode's 43.
    #[test]
    fn vtables_name_functions() {
        for vtable in table::VTABLES {
            for method in vtable.methods {
                assert!(handler(method).is_some(), "{} in {}", method, vtable.name);
            }
        }
        for v in [V_DOCUMENT, V_ELEMENT, V_ATTRIBUTE, V_TEXT, V_PI, V_DOCTYPE] {
            assert_eq!(
                table::VTABLES[v].methods[..43],
                table::VTABLES[V_NODE].methods[..]
            );
        }
        assert_eq!(table::VTABLES[V_DOCUMENT].methods.len(), 76);
        assert_eq!(table::VTABLES[V_ELEMENT].methods.len(), 52);
    }

    /// Each IDispatch member's methods are there, and take as many
    /// arguments as its signature says.
    #[test]
    fn members_match_their_methods() {
        for v in 0..table::VTABLES.len() {
            for m in members(v) {
                for (api, signature) in [(m.2, m.3), (m.4, m.5)] {
                    if api.is_empty() {
                        continue;
                    }
                    let f = table::APIS.iter().find(|a| a.name == api).expect(api);
                    let (inputs, output) = signature.split_once("->").unwrap_or((signature, ""));
                    let words: usize = inputs
                        .chars()
                        .map(|c| if c == 'V' { 4 } else { 1 })
                        .sum::<usize>()
                        + 1
                        + usize::from(!output.is_empty());
                    assert_eq!(f.args as usize, words, "{api}");
                }
            }
        }
    }

    #[test]
    fn files_decode_as_text() {
        assert_eq!(decode(b"\xEF\xBB\xBF<a/>"), "<a/>");
        assert_eq!(decode(b"<a>\xE9</a>"), "<a>\u{e9}</a>");
        assert_eq!(decode(b"\xFF\xFE<\0a\0/\0>\0"), "<a/>");
    }

    #[test]
    fn file_urls_unescape() {
        assert_eq!(
            unescape_url("C:/Program%20Files/a.xml"),
            "C:/Program Files/a.xml"
        );
        assert_eq!(unescape_url("C:/100%/a%2"), "C:/100%/a%2");
        assert_eq!(unescape_url("C:/a%+1"), "C:/a%+1");
    }
}
