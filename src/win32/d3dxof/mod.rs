//! D3DXOF.DLL's read-side DirectXFile interfaces. The X file's required
//! fields live in guest memory; child COM objects walk the same document.

pub(super) mod mesh;
mod parser;
mod tokens;

use super::com::{self, Guid};
use super::kernel32;
use super::stubs::{self, Api, Conv, Dll, Handler, Vtable};
use crate::cpu::Cpu;
use parser::{Child, Object, Parser, Templates};
use std::collections::BTreeMap;

// DXFILEERR_* of dxfile.h: MAKE_DDHRESULT(850) is BADOBJECT, 851
// BADVALUE and 854 BADALLOC.
const BAD_VALUE: u32 = 0x8876_0353;
const BAD_ALLOC: u32 = 0x8876_0356;
const NOT_FOUND: u32 = 0x8876_0357;
const NOT_DONE_YET: u32 = 0x8876_0358;
pub(super) const FILE_NOT_FOUND: u32 = 0x8876_0359;
pub(super) const RESOURCE_NOT_FOUND: u32 = 0x8876_035A;
pub(super) const URL_NOT_FOUND: u32 = 0x8876_035B;
const BAD_FILE_TYPE: u32 = 0x8876_035D;
const BAD_FILE_VERSION: u32 = 0x8876_035E;
const BAD_FILE_FLOAT_SIZE: u32 = 0x8876_035F;
const PARSE_ERROR: u32 = 0x8876_0362;
const BAD_DATA_REFERENCE: u32 = 0x8876_0365;
const NO_MORE_OBJECTS: u32 = 0x8876_0367;
const MAX_FILE_BYTES: u32 = 32 * 1024 * 1024;
pub(super) const SAVED: u16 = 161;

// CreateEnumObject's load options (DXFILELOAD_* of dxfile.h), which say
// what its source points to.
const LOAD_FROM_FILE: u32 = 0;
const LOAD_FROM_RESOURCE: u32 = 1;
const LOAD_FROM_MEMORY: u32 = 2;
const LOAD_FROM_STREAM: u32 = 4;
const LOAD_FROM_URL: u32 = 8;

/// The source that the load options `flags` name. The d3dxof.dll of
/// Windows 98 SE, DirectX 8.0a and DirectX 9.0c (one build, 4.6.2.436)
/// takes the resource's bit first, then the memory's, then the URL's,
/// then the stream's, and reads a file when none is set, whatever the
/// bits above the low 4 hold (`fixtures/probe-d3dxof-load-options`): 3,
/// 5, 7, 9, 0xB, 0xD and 0xF read a resource, 6, 0xA and 0xE memory, 0xC,
/// 0x18, 0x1C, 0xFFFFFFF8 and 0xFFFFFFFC a URL, and 0x10 or 0xFFFFFFF0 a
/// file (a `file:` URL given with them isn't found).
fn load_source(flags: u32) -> u32 {
    [
        LOAD_FROM_RESOURCE,
        LOAD_FROM_MEMORY,
        LOAD_FROM_URL,
        LOAD_FROM_STREAM,
    ]
    .into_iter()
    .find(|&bit| flags & bit != 0)
    .unwrap_or(LOAD_FROM_FILE)
}

const FILE: usize = 0;
const ENUM: usize = 1;
const OBJECT: usize = 2;
const DATA: usize = 3;
const REFERENCE: usize = 4;

pub(super) static DLL: Dll = Dll {
    name: "D3DXOF.DLL",
    base: 0xBF38_0000,
    apis: &[
        api("DirectXFileCreate", 1, 1, create),
        api("XFile_QueryInterface", 0, 3, query),
        api("XFile_AddRef", 0, 1, add_ref),
        api("XFile_Release", 0, 1, release),
        api("XFile_CreateEnumObject", 0, 4, create_enum),
        api("XFile_CreateSaveObject", 0, 4, create_save_object),
        api("XFile_RegisterTemplates", 0, 3, register),
        api("XFileEnum_GetNextDataObject", 0, 2, next_data),
        api("XFileEnum_GetDataObjectById", 0, 3, by_id),
        api("XFileEnum_GetDataObjectByName", 0, 3, by_name),
        api("XFileObject_GetName", 0, 3, get_name),
        api("XFileObject_GetId", 0, 2, get_id),
        api("XFileData_GetData", 0, 4, get_data),
        api("XFileData_GetType", 0, 2, get_type),
        api("XFileData_GetNextObject", 0, 2, next_child),
        api("XFileData_AddDataObject", 0, 2, add_data_object),
        api("XFileData_AddDataReference", 0, 3, add_data_reference),
        api("XFileData_AddBinaryObject", 0, 6, add_binary_object),
        api("XFileDataReference_Resolve", 0, 2, resolve),
    ],
    vars: &[],
    init: None,
    term: None,
    vtables: &[
        Vtable {
            name: "IDirectXFile",
            methods: &[
                "XFile_QueryInterface",
                "XFile_AddRef",
                "XFile_Release",
                "XFile_CreateEnumObject",
                "XFile_CreateSaveObject",
                "XFile_RegisterTemplates",
            ],
        },
        Vtable {
            name: "IDirectXFileEnumObject",
            methods: &[
                "XFile_QueryInterface",
                "XFile_AddRef",
                "XFile_Release",
                "XFileEnum_GetNextDataObject",
                "XFileEnum_GetDataObjectById",
                "XFileEnum_GetDataObjectByName",
            ],
        },
        Vtable {
            name: "IDirectXFileObject",
            methods: &[
                "XFile_QueryInterface",
                "XFile_AddRef",
                "XFile_Release",
                "XFileObject_GetName",
                "XFileObject_GetId",
            ],
        },
        Vtable {
            name: "IDirectXFileData",
            methods: &[
                "XFile_QueryInterface",
                "XFile_AddRef",
                "XFile_Release",
                "XFileObject_GetName",
                "XFileObject_GetId",
                "XFileData_GetData",
                "XFileData_GetType",
                "XFileData_GetNextObject",
                "XFileData_AddDataObject",
                "XFileData_AddDataReference",
                "XFileData_AddBinaryObject",
            ],
        },
        Vtable {
            name: "IDirectXFileDataReference",
            methods: &[
                "XFile_QueryInterface",
                "XFile_AddRef",
                "XFile_Release",
                "XFileObject_GetName",
                "XFileObject_GetId",
                "XFileDataReference_Resolve",
            ],
        },
    ],
    resources: None,
};

const fn api(name: &'static str, ordinal: u16, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        handler,
        conv: Conv::Stdcall,
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    factories: Vec<Option<Factory>>,
    documents: Vec<Option<Document>>,
}

#[derive(Clone, Debug, Default)]
struct Factory {
    iface: u32,
    refs: u32,
    registrations: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, Default)]
struct Document {
    enum_iface: u32,
    enum_refs: u32,
    cursor: usize,
    roots: Vec<usize>,
    nodes: Vec<Node>,
    malformed: bool,
}

#[derive(Clone, Debug, Default)]
struct Node {
    parent: Option<usize>,
    name: Vec<u8>,
    id: Option<[u8; 16]>,
    guid: Option<[u8; 16]>,
    children: Vec<usize>,
    target: Option<usize>,
    cursor: usize,
    field_offsets: BTreeMap<Vec<u8>, (usize, usize)>,
    payload: Vec<u8>,
    strings: Vec<(usize, Vec<u8>)>,
    block: u32,
    refs: u32,
    object_iface: u32,
    specific_iface: u32,
}

crate::state_fields!(State {
    factories,
    documents
});
crate::state_fields!(Factory {
    iface,
    refs,
    registrations
});
crate::state_fields!(Document {
    enum_iface,
    enum_refs,
    cursor,
    roots,
    nodes,
    malformed
});
crate::state_fields!(Node {
    parent,
    name,
    id,
    guid,
    children,
    target,
    cursor,
    field_offsets,
    payload,
    strings,
    block,
    refs,
    object_iface,
    specific_iface
});

impl Document {
    fn new(mut parser: Parser<'_>, mut templates: Templates) -> Self {
        let mut document = Self {
            enum_refs: 1,
            ..Self::default()
        };
        loop {
            match parser.next_object(&mut templates) {
                Ok(Some(object)) => {
                    let index = document.insert(object, None);
                    document.roots.push(index);
                }
                Ok(None) => break,
                Err(_) => {
                    document.malformed = true;
                    break;
                }
            }
        }
        document
    }

    fn insert(&mut self, object: Object, parent: Option<usize>) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Node {
            parent,
            name: object.name.unwrap_or_default(),
            id: object.id.map(|guid| guid.0),
            guid: Some(object.guid.0),
            payload: object.payload.bytes,
            field_offsets: object.payload.fields,
            strings: object.payload.strings,
            ..Node::default()
        });
        for child in object.children {
            let child = match child {
                Child::Data(object) => self.insert(object, Some(index)),
                Child::Reference { name, id } => {
                    let id = id.map(|guid| guid.0);
                    let target = self.nodes.iter().position(|node| {
                        node.guid.is_some()
                            && name.as_deref().is_none_or(|name| name == node.name)
                            && id.is_none_or(|id| Some(id) == node.id)
                    });
                    let child = self.nodes.len();
                    self.nodes.push(Node {
                        parent: Some(index),
                        target,
                        ..Node::default()
                    });
                    child
                }
            };
            self.nodes[index].children.push(child);
        }
        index
    }
}

impl Node {
    fn specific_vtable(&self) -> usize {
        if self.guid.is_some() { DATA } else { REFERENCE }
    }
}

fn dll() -> usize {
    stubs::find_dll(DLL.name).expect("D3DXOF is a built-in DLL")
}

fn state(cpu: &mut Cpu) -> &mut State {
    &mut super::process(cpu).d3dxof.0
}

fn find_slot<T>(entries: &[Option<T>]) -> usize {
    entries
        .iter()
        .position(Option::is_none)
        .unwrap_or(entries.len())
}

fn insert<T>(entries: &mut Vec<Option<T>>, index: usize, entry: T) {
    if index == entries.len() {
        entries.push(Some(entry));
    } else {
        entries[index] = Some(entry);
    }
}

fn factory(cpu: &mut Cpu, slot: usize) -> &mut Factory {
    state(cpu).factories[slot].as_mut().expect("live factory")
}

fn document(cpu: &mut Cpu, slot: usize) -> &mut Document {
    state(cpu).documents[slot].as_mut().expect("live X file")
}

#[derive(Clone, Copy)]
struct Interface {
    vtable: usize,
    slot: usize,
    node: usize,
}

fn interface(cpu: &mut Cpu, this: u32) -> Option<Interface> {
    let (vtable, id) = com::interface_of(cpu, dll(), this)?;
    let slot = (id as usize).checked_sub(1)?;
    let mut node = 0;
    if vtable == FILE {
        if state(cpu).factories.get(slot)?.as_ref()?.iface != this {
            return None;
        }
    } else {
        let doc = state(cpu).documents.get(slot)?.as_ref()?;
        if vtable == ENUM {
            if doc.enum_iface != this {
                return None;
            }
        } else {
            let extra = this.checked_add(com::HEADER)?;
            if !cpu.bus.guest_probe(extra, 4, false) {
                return None;
            }
            node = cpu.bus.guest_read_32(this + com::HEADER) as usize;
            let node = state(cpu).documents.get(slot)?.as_ref()?.nodes.get(node)?;
            let ptr = if vtable == OBJECT {
                node.object_iface
            } else {
                node.specific_iface
            };
            if ptr != this {
                return None;
            }
        }
    }
    Some(Interface { vtable, slot, node })
}

fn interface_for(cpu: &mut Cpu, this: u32, vtable: usize) -> Option<Interface> {
    interface(cpu, this).filter(|iface| iface.vtable == vtable)
}

fn object_interface(cpu: &mut Cpu, this: u32) -> Option<Interface> {
    interface(cpu, this).filter(|iface| iface.vtable >= OBJECT)
}

fn output(cpu: &mut Cpu, at: u32, size: usize) -> bool {
    at != 0 && cpu.bus.guest_probe(at, size, true)
}

fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[0];
    if !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    let slot = find_slot(&state(cpu).factories);
    let ptr = com::new_interface(cpu, dll(), FILE, slot as u32 + 1, 0).unwrap_or(0);
    cpu.bus.guest_write_32(out, ptr);
    if ptr == 0 {
        return Some(BAD_ALLOC);
    }
    insert(
        &mut state(cpu).factories,
        slot,
        Factory {
            iface: ptr,
            refs: 1,
            registrations: Vec::new(),
        },
    );
    Some(0)
}

fn parser_error(error: tokens::Error) -> u32 {
    match error {
        tokens::Error::FileType => BAD_FILE_TYPE,
        tokens::Error::FileVersion => BAD_FILE_VERSION,
        tokens::Error::FloatSize => BAD_FILE_FLOAT_SIZE,
        tokens::Error::Parse => PARSE_ERROR,
    }
}

fn templates(registrations: &[Vec<u8>]) -> Templates {
    let mut templates = Templates::new();
    for bytes in registrations {
        if let Ok(mut parser) = Parser::new(bytes) {
            let _ = parser.register(&mut templates);
        }
    }
    templates
}

fn register(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, size] = [args[0], args[1], args[2]];
    let Some(iface) = interface_for(cpu, this, FILE) else {
        return Some(BAD_VALUE);
    };
    let bytes = match guest_bytes(cpu, at, size) {
        Ok(bytes) => bytes,
        Err(error) => return Some(error),
    };
    let mut parser = match Parser::new(&bytes) {
        Ok(parser) => parser,
        Err(error) => return Some(parser_error(error)),
    };
    let factory = factory(cpu, iface.slot);
    let result = parser.register(&mut templates(&factory.registrations));
    if !factory.registrations.contains(&bytes) {
        factory.registrations.push(bytes);
    }
    Some(result.err().map_or(0, parser_error))
}

pub(super) fn read_file(cpu: &mut Cpu, path: &str) -> Result<Vec<u8>, u32> {
    let handle = kernel32::open_handle(
        cpu,
        path,
        kernel32::GENERIC_READ,
        kernel32::FILE_SHARE_READ,
        kernel32::OPEN_EXISTING,
    )
    .map_err(|_| FILE_NOT_FOUND)?;
    let result = kernel32::seek_file(cpu, handle, 0, 2)
        .and_then(|len| {
            if len > MAX_FILE_BYTES {
                return Ok(Vec::new());
            }
            kernel32::seek_file(cpu, handle, 0, 0)?;
            // A read can give fewer bytes than it was asked for.
            let mut bytes = Vec::with_capacity(len as usize);
            while bytes.len() < len as usize {
                let chunk = kernel32::read_file(cpu, handle, len - bytes.len() as u32)?;
                if chunk.is_empty() {
                    break;
                }
                bytes.extend(chunk);
            }
            Ok(bytes)
        })
        .map_err(|_| BAD_FILE_TYPE);
    kernel32::files::close(cpu, handle);
    result
}

/// The `size` bytes of guest memory at `at`: templates, or an X file in
/// memory or in a resource.
fn guest_bytes(cpu: &mut Cpu, at: u32, size: u32) -> Result<Vec<u8>, u32> {
    if size > MAX_FILE_BYTES || at == 0 || !cpu.bus.guest_probe(at, size as usize, false) {
        return Err(BAD_VALUE);
    }
    let mut bytes = vec![0; size as usize];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    Ok(bytes)
}

/// The file a URL that CreateEnumObject is given names, as the real
/// D3DXOF reads it through URLMON, or None where it gives
/// DXFILEERR_URLNOTFOUND. The probe (`fixtures/probe-d3dxof-load-options`,
/// run with COM started and without) tried these forms, which the unit
/// test below lists one by one:
///
/// - a path that starts with a drive (`C:\X.X`, `C:X.X`) reads the file;
/// - so does a `file:` URL (`file:` and `FILE:` were tried) with zero to
///   four slashes before its drive, or with a `localhost` host followed
///   by `/` after no slashes, two or four, or by `\` after two; `|` after
///   the drive letter is taken as `:` after zero to three slashes and
///   after `localhost/`, also escaped as `%7C`, and the colon may be
///   escaped as `%3A`;
/// - `%XX` escapes are decoded (`B%41.X` reads `BA.X`, and a file
///   named `B%41.X` isn't found by that name), a `%` without two hex
///   digits stays (`A%G2B.X`, `T%`,
///   `T%4`), and the name ends at a `?` (`X.X?x=1`, `X.X%3Fx`) or, in a
///   `file:` URL, an escaped NUL (`X.X%00x`); `%5C` is a `\` there; a `#`
///   stays part of the name;
/// - a name without a drive (`X.X`, `\X.X`, `\\SERVER\SHARE\X.X`,
///   `C|\X.X`, `C%3A\X.X`, `localhost/C:/X.X`), `localhost` after one or
///   three slashes, and a URL of any other scheme (http, https, ftp,
///   gopher, res and about were tried) aren't found, on the probe's
///   machine, which has no network, as the emulated PC has none
///   (wininet.rs).
///
/// Forms the probe didn't try follow the same rules: any case of `file`,
/// any number of slashes, `localhost` followed by either separator, and
/// escapes and NULs decoded alike in plain paths.
fn url_file(url: &[u8]) -> Option<String> {
    let has_drive = |s: &[u8]| s.len() >= 2 && s[0].is_ascii_alphabetic() && s[1] == b':';
    let scheme_end = url.iter().position(|&c| c == b':').filter(|&end| {
        end >= 2
            && url[0].is_ascii_alphabetic()
            && url[..end]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c))
    });
    let mut path = match scheme_end {
        Some(end) if url[..end].eq_ignore_ascii_case(b"file") => {
            let rest = &url[end + 1..];
            let slashes = rest.iter().take_while(|&&c| c == b'/').count();
            let mut rest = &rest[slashes..];
            let host = rest.get(..10).filter(|host| {
                host[..9].eq_ignore_ascii_case(b"localhost") && b"/\\".contains(&host[9])
            });
            if host.is_some() && matches!(slashes, 0 | 2 | 4) {
                rest = &rest[10..];
            }
            let mut path = percent_decoded(rest);
            if path.len() >= 2 && path[1] == b'|' {
                path[1] = b':';
            }
            path
        }
        Some(_) => return None,
        None if has_drive(url) => percent_decoded(url),
        None => return None,
    };
    if let Some(end) = path.iter().position(|&c| c == b'?' || c == 0) {
        path.truncate(end);
    }
    has_drive(&path).then(|| crate::dosstr::from_bytes(&path))
}

/// `text` with each `%XX` replaced by the byte XX; a `%` without two hex
/// digits after it stays as it is.
fn percent_decoded(text: &[u8]) -> Vec<u8> {
    let digit = |at: usize| text.get(at).and_then(|&c| (c as char).to_digit(16));
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        match (text[i], digit(i + 1), digit(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high << 4 | low) as u8);
                i += 3;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    out
}

/// The X file CreateEnumObject's `source` gives under the load option
/// `flags` (`load_source`), or the error it returns. None when the
/// program ends on an option that isn't written.
pub(super) fn source_bytes(cpu: &mut Cpu, source: u32, flags: u32) -> Option<Result<Vec<u8>, u32>> {
    // A NULL source gives DXFILEERR_BADVALUE under every option, the
    // stream's included.
    if source == 0 {
        return Some(Err(BAD_VALUE));
    }
    Some(match load_source(flags) {
        // A name that can't be read isn't found, with no exception in the
        // program. A page the system puts there keeps its fault, and the
        // call runs again after it.
        LOAD_FROM_FILE => match super::user32::string_at(cpu, source) {
            Some(path) => read_file(cpu, &path),
            None => {
                cpu.bus.take_access_violation();
                Err(FILE_NOT_FOUND)
            }
        },
        // A DXFILELOADRESOURCE: the module, the resource's name and its
        // type, as FindResourceA takes them. One that can't be read, or a
        // DXFILELOADMEMORY or its lpMemory, raises an access violation in
        // the program, as the fault guest_probe leaves does here.
        LOAD_FROM_RESOURCE => {
            if !cpu.bus.guest_probe(source, 12, false) {
                return Some(Err(BAD_VALUE));
            }
            let module = cpu.bus.guest_read_32(source);
            let name = cpu.bus.guest_read_32(source + 4);
            let kind = cpu.bus.guest_read_32(source + 8);
            match kernel32::resource_data(cpu, module, kind, name) {
                Some(Ok((at, size))) => guest_bytes(cpu, at, size),
                Some(Err(_)) => Err(RESOURCE_NOT_FOUND),
                // A name or type that points to memory the program can't
                // read isn't found either, and raises no exception in the
                // program. A page the system puts there keeps its fault,
                // and the call runs again after it.
                None => {
                    cpu.bus.take_access_violation();
                    Err(RESOURCE_NOT_FOUND)
                }
            }
        }
        // A DXFILELOADMEMORY: the file's address and its size.
        LOAD_FROM_MEMORY => {
            if !cpu.bus.guest_probe(source, 8, false) {
                return Some(Err(BAD_VALUE));
            }
            let at = cpu.bus.guest_read_32(source);
            let size = cpu.bus.guest_read_32(source + 4);
            guest_bytes(cpu, at, size)
        }
        // The real D3DXOF doesn't read streams: it returns
        // DXFILEERR_NOTDONEYET, whatever the pointer, and leaves the
        // stream's position and references as they were.
        LOAD_FROM_STREAM => Err(NOT_DONE_YET),
        // A URL that can't be read raises an access violation in the
        // program, as the fault bytes_at leaves does here.
        LOAD_FROM_URL => match super::user32::bytes_at(cpu, source) {
            Some(url) => match url_file(&url) {
                Some(path) => read_file(cpu, &path).map_err(|error| match error {
                    FILE_NOT_FOUND => URL_NOT_FOUND,
                    other => other,
                }),
                None => Err(URL_NOT_FOUND),
            },
            None => Err(BAD_VALUE),
        },
        _ => unreachable!(),
    })
}

fn create_enum(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, source, flags, out] = [args[0], args[1], args[2], args[3]];
    if !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iface) = interface_for(cpu, this, FILE) else {
        return Some(BAD_VALUE);
    };
    let bytes = match source_bytes(cpu, source, flags)? {
        Ok(bytes) => bytes,
        Err(error) => return Some(error),
    };
    let parser = match Parser::new(&bytes) {
        Ok(parser) => parser,
        Err(error) => return Some(parser_error(error)),
    };
    let mut doc = Document::new(parser, templates(&factory(cpu, iface.slot).registrations));
    let slot = find_slot(&state(cpu).documents);
    let Some(ptr) = com::new_interface(cpu, dll(), ENUM, slot as u32 + 1, 0) else {
        return Some(BAD_ALLOC);
    };
    doc.enum_iface = ptr;
    insert(&mut state(cpu).documents, slot, doc);
    cpu.bus.guest_write_32(out, ptr);
    Some(0)
}

fn expose(cpu: &mut Cpu, slot: usize, index: usize, object: bool) -> Result<u32, u32> {
    let node = &document(cpu, slot).nodes[index];
    let vtable = if object {
        OBJECT
    } else {
        node.specific_vtable()
    };
    let mut ptr = if object {
        node.object_iface
    } else {
        node.specific_iface
    };
    if ptr == 0 {
        ptr = com::new_interface(cpu, dll(), vtable, slot as u32 + 1, 4).ok_or(BAD_ALLOC)?;
        cpu.bus.guest_write_32(ptr + com::HEADER, index as u32);
    }
    let node = &mut document(cpu, slot).nodes[index];
    if object {
        node.object_iface = ptr;
    } else {
        node.specific_iface = ptr;
    }
    node.refs += 1;
    Ok(ptr)
}

fn export_node(cpu: &mut Cpu, iface: Interface, index: usize, out: u32, object: bool) -> u32 {
    match expose(cpu, iface.slot, index, object) {
        Ok(ptr) => {
            cpu.bus.guest_write_32(out, ptr);
            0
        }
        Err(error) => error,
    }
}

fn iid(kind: usize) -> Guid {
    Guid::new(
        0x3D82_AB40 + kind as u32 + u32::from(kind >= OBJECT),
        0x62DA,
        0x11CF,
        [0xAB, 0x39, 0, 0x20, 0xAF, 0x71, 0xE4, 0x33],
    )
}

fn query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, requested, out] = [args[0], args[1], args[2]];
    if !output(cpu, out, 4) {
        return Some(com::E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(requested) = Guid::read(cpu, requested) else {
        return Some(com::E_POINTER);
    };
    let Some(iface) = interface(cpu, this) else {
        return Some(com::E_NOINTERFACE);
    };
    if iface.vtable < OBJECT {
        if requested != iid(iface.vtable) && requested != com::IID_IUNKNOWN {
            return Some(com::E_NOINTERFACE);
        }
        add_ref(cpu, &[this]);
        cpu.bus.guest_write_32(out, this);
        return Some(0);
    }
    let vtable = document(cpu, iface.slot).nodes[iface.node].specific_vtable();
    if requested == iid(OBJECT) {
        Some(export_node(cpu, iface, iface.node, out, true))
    } else if requested == iid(vtable) || requested == com::IID_IUNKNOWN {
        Some(export_node(cpu, iface, iface.node, out, false))
    } else {
        Some(com::E_NOINTERFACE)
    }
}

fn retained_refs(doc: &Document, index: usize) -> u32 {
    let node = &doc.nodes[index];
    let enum_owns = doc.enum_refs > 0;
    let parent_owns = node
        .parent
        .is_some_and(|parent| enum_owns || doc.nodes[parent].refs > 0);
    u32::from(enum_owns) + u32::from(parent_owns)
}

fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(iface) = interface(cpu, args[0]) else {
        return Some(0);
    };
    let count = match iface.vtable {
        FILE => {
            let factory = factory(cpu, iface.slot);
            factory.refs += 1;
            factory.refs
        }
        ENUM => {
            let doc = document(cpu, iface.slot);
            doc.enum_refs += 1;
            doc.enum_refs
        }
        _ => {
            let doc = document(cpu, iface.slot);
            doc.nodes[iface.node].refs += 1;
            doc.nodes[iface.node].refs + retained_refs(doc, iface.node)
        }
    };
    Some(count)
}

fn free_document_if_unused(cpu: &mut Cpu, slot: usize) {
    let doc = document(cpu, slot);
    if doc.enum_refs > 0 || doc.nodes.iter().any(|node| node.refs > 0) {
        return;
    }
    let doc = state(cpu).documents[slot].take().expect("live X file");
    for node in doc.nodes {
        for ptr in [node.object_iface, node.specific_iface] {
            if ptr != 0 {
                com::free_interface(cpu, ptr);
            }
        }
        if node.block != 0 {
            super::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, node.block));
        }
    }
}

fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let Some(iface) = interface(cpu, this) else {
        return Some(0);
    };
    if iface.vtable == FILE {
        let factory = factory(cpu, iface.slot);
        factory.refs = factory.refs.saturating_sub(1);
        let count = factory.refs;
        if count == 0 {
            state(cpu).factories[iface.slot] = None;
            com::free_interface(cpu, this);
        }
        return Some(count);
    }
    let doc = document(cpu, iface.slot);
    let count = if iface.vtable == ENUM {
        doc.enum_refs = doc.enum_refs.saturating_sub(1);
        let count = doc.enum_refs;
        if count == 0 {
            doc.enum_iface = 0;
            com::free_interface(cpu, this);
        }
        count
    } else {
        let node = &mut doc.nodes[iface.node];
        node.refs = node.refs.saturating_sub(1);
        node.refs + retained_refs(doc, iface.node)
    };
    free_document_if_unused(cpu, iface.slot);
    Some(count)
}

fn next_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[1];
    if !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iface) = interface_for(cpu, args[0], ENUM) else {
        return Some(BAD_VALUE);
    };
    let doc = document(cpu, iface.slot);
    let Some(&next) = doc.roots.get(doc.cursor) else {
        return Some(if doc.malformed {
            PARSE_ERROR
        } else {
            NO_MORE_OBJECTS
        });
    };
    let result = export_node(cpu, iface, next, out, false);
    if result == 0 {
        document(cpu, iface.slot).cursor += 1;
    }
    Some(result)
}

fn next_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[1];
    if !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iface) = interface_for(cpu, args[0], DATA) else {
        return Some(BAD_VALUE);
    };
    let node = &document(cpu, iface.slot).nodes[iface.node];
    let Some(&next) = node.children.get(node.cursor) else {
        return Some(NO_MORE_OBJECTS);
    };
    let result = export_node(cpu, iface, next, out, true);
    if result == 0 {
        document(cpu, iface.slot).nodes[iface.node].cursor += 1;
    }
    Some(result)
}

fn lookup(cpu: &mut Cpu, this: u32, out: u32, find: impl Fn(&Node) -> bool) -> u32 {
    if !output(cpu, out, 4) {
        return BAD_VALUE;
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iface) = interface_for(cpu, this, ENUM) else {
        return BAD_VALUE;
    };
    let doc = document(cpu, iface.slot);
    let Some(index) = doc
        .nodes
        .iter()
        .position(|node| node.guid.is_some() && find(node))
    else {
        doc.cursor = doc.roots.len();
        return NOT_FOUND;
    };
    // Lookup can read ahead. Later GetNextDataObject calls start
    // after the matching top-level object.
    doc.cursor = doc
        .cursor
        .max(doc.roots.partition_point(|&root| root <= index));
    export_node(cpu, iface, index, out, false)
}

fn by_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = super::user32::string_at(cpu, args[1]) else {
        return Some(BAD_VALUE);
    };
    Some(lookup(cpu, args[0], args[2], |node| {
        node.name == name.as_bytes()
    }))
}

fn by_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = Guid::read(cpu, args[1]) else {
        return Some(BAD_VALUE);
    };
    Some(lookup(cpu, args[0], args[2], |node| node.id == Some(id.0)))
}

fn resolve(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[1];
    if !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iface) = interface_for(cpu, args[0], REFERENCE) else {
        return Some(BAD_VALUE);
    };
    let Some(target) = document(cpu, iface.slot).nodes[iface.node].target else {
        return Some(NOT_FOUND);
    };
    Some(export_node(cpu, iface, target, out, false))
}

fn get_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out, size] = [args[0], args[1], args[2]];
    if !output(cpu, size, 4) {
        return Some(BAD_VALUE);
    }
    let Some(iface) = object_interface(cpu, this) else {
        return Some(BAD_VALUE);
    };
    let name = &document(cpu, iface.slot).nodes[iface.node].name;
    let len = if name.is_empty() { 0 } else { name.len() + 1 };
    if out != 0 {
        let mut data = name.clone();
        let capacity = cpu.bus.guest_read_32(size) as usize;
        if capacity < len {
            return Some(BAD_VALUE);
        }
        if capacity > 0 {
            data.push(0);
            if !output(cpu, out, data.len()) {
                return Some(BAD_VALUE);
            }
            cpu.bus.guest_write_bytes(out, &data);
        }
    }
    cpu.bus.guest_write_32(size, len as u32);
    Some(0)
}

fn get_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(iface) = object_interface(cpu, args[0]) else {
        return Some(BAD_VALUE);
    };
    let id = document(cpu, iface.slot).nodes[iface.node]
        .id
        .unwrap_or_default();
    Some(if Guid(id).write(cpu, args[1]) {
        0
    } else {
        BAD_VALUE
    })
}

fn block(cpu: &mut Cpu, iface: Interface) -> Result<u32, u32> {
    let node = &document(cpu, iface.slot).nodes[iface.node];
    if node.block != 0 {
        return Ok(node.block);
    }
    let guid = node.guid.ok_or(BAD_VALUE)?;
    let mut bytes = guid.to_vec();
    bytes.extend(&node.payload);
    let mut pointers = Vec::new();
    for (offset, value) in &node.strings {
        pointers.push((offset + 16, bytes.len()));
        bytes.extend(value);
        bytes.push(0);
    }
    let ptr = super::with_process(cpu, |p, bus| {
        p.heap.alloc(&mut p.memory, bus, bytes.len() as u32)
    })
    .ok_or(BAD_ALLOC)?;
    for (field, string) in pointers {
        bytes[field..field + 4].copy_from_slice(&(ptr + string as u32).to_le_bytes());
    }
    cpu.bus.guest_write_bytes(ptr, &bytes);
    document(cpu, iface.slot).nodes[iface.node].block = ptr;
    Ok(ptr)
}

fn get_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[1];
    if !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    let Some(iface) = interface_for(cpu, args[0], DATA) else {
        return Some(BAD_VALUE);
    };
    Some(match block(cpu, iface) {
        Ok(ptr) => {
            cpu.bus.guest_write_32(out, ptr);
            0
        }
        Err(error) => error,
    })
}

fn get_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, member, size, out] = [args[0], args[1], args[2], args[3]];
    if !output(cpu, size, 4) || !output(cpu, out, 4) {
        return Some(BAD_VALUE);
    }
    let Some(iface) = interface_for(cpu, this, DATA) else {
        return Some(BAD_VALUE);
    };
    let (offset, len) = if member == 0 {
        (0, document(cpu, iface.slot).nodes[iface.node].payload.len())
    } else {
        let Some(name) = super::user32::string_at(cpu, member) else {
            return Some(BAD_VALUE);
        };
        let node = &document(cpu, iface.slot).nodes[iface.node];
        let Some(&field) = node.field_offsets.get(name.to_ascii_uppercase().as_bytes()) else {
            return Some(BAD_DATA_REFERENCE);
        };
        field
    };
    Some(match block(cpu, iface) {
        Ok(ptr) => {
            cpu.bus.guest_write_32(size, len as u32);
            cpu.bus.guest_write_32(out, ptr + 16 + offset as u32);
            0
        }
        Err(error) => error,
    })
}

// The save side isn't written yet. Each method returns an HRESULT, so from
// guest code it fails with E_NOTIMPL.
super::not_written_handlers! {
    DLL.name;
    create_save_object: "IDirectXFile::CreateSaveObject" => com::E_NOTIMPL,
    add_data_object: "IDirectXFileData::AddDataObject" => com::E_NOTIMPL,
    add_data_reference: "IDirectXFileData::AddDataReference" => com::E_NOTIMPL,
    add_binary_object: "IDirectXFileData::AddBinaryObject" => com::E_NOTIMPL,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_options_name_their_source_as_on_windows_98() {
        // fixtures/probe-d3dxof-load-options.
        for (flags, source) in [
            (0, LOAD_FROM_FILE),
            (0x10, LOAD_FROM_FILE),
            (0xFFFF_FFF0, LOAD_FROM_FILE),
            (1, LOAD_FROM_RESOURCE),
            (0xFFFF_FFF1, LOAD_FROM_RESOURCE),
            (3, LOAD_FROM_RESOURCE),
            (7, LOAD_FROM_RESOURCE),
            (2, LOAD_FROM_MEMORY),
            (0xFFFF_FFF2, LOAD_FROM_MEMORY),
            (6, LOAD_FROM_MEMORY),
            (5, LOAD_FROM_RESOURCE),
            (9, LOAD_FROM_RESOURCE),
            (0xA, LOAD_FROM_MEMORY),
            (0xE, LOAD_FROM_MEMORY),
            (0xB, LOAD_FROM_RESOURCE),
            (0xD, LOAD_FROM_RESOURCE),
            (0xF, LOAD_FROM_RESOURCE),
            (0xC, LOAD_FROM_URL),
            (0x1C, LOAD_FROM_URL),
            (0xFFFF_FFFC, LOAD_FROM_URL),
            (8, LOAD_FROM_URL),
            (0x18, LOAD_FROM_URL),
            (0xFFFF_FFF8, LOAD_FROM_URL),
            (4, LOAD_FROM_STREAM),
            (0xFFFF_FFF4, LOAD_FROM_STREAM),
        ] {
            assert_eq!(load_source(flags), source, "{flags:#x}");
        }
    }

    #[test]
    fn urls_name_files_as_on_windows_98() {
        // Each URL the probe gave (fixtures/probe-d3dxof-load-options),
        // with the file Windows 98 SE read, or None for
        // DXFILEERR_URLNOTFOUND. PROBE.X#X, PROBE%2GX and the folder
        // aren't there, so read_file doesn't find them either.
        let file = |p: &str| Some(p.to_string());
        for (url, found) in [
            ("file:///C:/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file://C:\\XOPTS\\PROBE.X", file("C:\\XOPTS\\PROBE.X")),
            ("FILE:///C:/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file:///C:/XOPTS/PROBE%2EX", file("C:/XOPTS/PROBE.X")),
            ("file:C:\\XOPTS\\PROBE.X", file("C:\\XOPTS\\PROBE.X")),
            ("file:/C:/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file:////C:/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            (
                "file://localhost/C:/XOPTS/PROBE.X",
                file("C:/XOPTS/PROBE.X"),
            ),
            ("file:///C|/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file:///C:/XOPTS/PROBE.X?x=1", file("C:/XOPTS/PROBE.X")),
            ("file:///C:/XOPTS/PROBE.X#x", file("C:/XOPTS/PROBE.X#x")),
            ("file:///C:/XOPTS/PROBE%2GX", file("C:/XOPTS/PROBE%2GX")),
            ("file:///C:/XOPTS/", file("C:/XOPTS/")),
            ("C:\\XOPTS\\PROBE.X", file("C:\\XOPTS\\PROBE.X")),
            ("C:\\XOPTS\\PROBE%2EX", file("C:\\XOPTS\\PROBE.X")),
            ("file:///C:/XOPTS/A#B.X", file("C:/XOPTS/A#B.X")),
            ("C:\\XOPTS\\A#B.X", file("C:\\XOPTS\\A#B.X")),
            ("file:///C:/XOPTS/A%2GB.X", file("C:/XOPTS/A%2GB.X")),
            ("C:\\XOPTS\\A%2GB.X", file("C:\\XOPTS\\A%2GB.X")),
            ("C:\\XOPTS\\PROBE.X?x=1", file("C:\\XOPTS\\PROBE.X")),
            ("C|\\XOPTS\\PROBE.X", None),
            ("C:PROBE.X", file("C:PROBE.X")),
            ("file:C:PROBE.X", file("C:PROBE.X")),
            ("file:localhost/C:/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file:///localhost/C:/XOPTS/PROBE.X", None),
            (
                "file://LOCALHOST/C:/XOPTS/PROBE.X",
                file("C:/XOPTS/PROBE.X"),
            ),
            ("localhost/C:/XOPTS/PROBE.X", None),
            ("file:/localhost/C:/XOPTS/PROBE.X", None),
            (
                "file:////localhost/C:/XOPTS/PROBE.X",
                file("C:/XOPTS/PROBE.X"),
            ),
            (
                "file://localhost\\C:\\XOPTS\\PROBE.X",
                file("C:\\XOPTS\\PROBE.X"),
            ),
            ("file:C|\\XOPTS\\PROBE.X", file("C:\\XOPTS\\PROBE.X")),
            ("file:/C|/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file://C|/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            (
                "file://localhost/C|/XOPTS/PROBE.X",
                file("C:/XOPTS/PROBE.X"),
            ),
            ("file:///C%7C/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("C%3A\\XOPTS\\PROBE.X", None),
            ("file:///C%3A/XOPTS/PROBE.X", file("C:/XOPTS/PROBE.X")),
            ("file:///C:%5CXOPTS%5CPROBE.X", file("C:\\XOPTS\\PROBE.X")),
            ("file:///C:/XOPTS/PROBE.X%00x", file("C:/XOPTS/PROBE.X")),
            ("file:///C:/XOPTS/PROBE.X%3Fx", file("C:/XOPTS/PROBE.X")),
            ("C:\\XOPTS\\PROBE.X%3Fx", file("C:\\XOPTS\\PROBE.X")),
            ("C:\\XOPTS\\A%G2B.X", file("C:\\XOPTS\\A%G2B.X")),
            ("file:///C:/XOPTS/A%G2B.X", file("C:/XOPTS/A%G2B.X")),
            ("C:\\XOPTS\\B%41.X", file("C:\\XOPTS\\BA.X")),
            ("file:///C:/XOPTS/B%41.X", file("C:/XOPTS/BA.X")),
            ("C:\\XOPTS\\T%", file("C:\\XOPTS\\T%")),
            ("file:///C:/XOPTS/T%4", file("C:/XOPTS/T%4")),
            ("res://XOPTS.EXE/#10/#300", None),
            ("about:blank", None),
            ("\\XOPTS\\PROBE.X", None),
            ("PROBE.X", None),
            ("\\\\PROBE\\SHARE\\PROBE.X", None),
            ("http://127.0.0.1/PROBE.X", None),
            ("http://probe.invalid/PROBE.X", None),
            ("https://127.0.0.1/PROBE.X", None),
            ("ftp://127.0.0.1/PROBE.X", None),
            ("gopher://127.0.0.1/PROBE.X", None),
            ("res://XOPTS.EXE/300", None),
        ] {
            assert_eq!(url_file(url.as_bytes()), found, "{url}");
        }
    }
}
