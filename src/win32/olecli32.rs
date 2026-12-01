//! OLECLI32.DLL, the OLE 1 client library: a program keeps objects of
//! other programs in its documents, embedded (with the server's native
//! data) or as static pictures, draws them from the picture their server
//! gave, saves them to its own streams, and opens them in their server,
//! which it talks to in DDE through the server's OLESVR32 (#2439,
//! #2643). `ole1` describes the conversation.
//!
//! The results are those a probe of ours measured with Windows 98 SE's
//! libraries (tests/win32/data/win98-ole1-dde), which
//! tests/win32/win32_ole1_tests.rs checks:
//!
//! - OleCreate broadcasts WM_DDE_INITIATE for the class and
//!   "OLEsystem". With no answer, it starts the server that
//!   HKEY_CLASSES_ROOT\<class>\protocol\StdFileEditing\server names,
//!   with " -Embedding " after it, and asks again until it answers. It
//!   then has the server make the document "<client document's
//!   class>%<its file name>%<object's name>#nnn", whose number counts the
//!   objects of every process, opens the document's conversation, advises
//!   on "/Save" and "/Close" in Native and in the picture's format, one
//!   ADVISE after another's ACK, and shows the object. It gives
//!   OLE_WAIT_FOR_RELEASE, and the client's CallBack gets OLE_RELEASE at
//!   the end, with the release method OLE_CREATE.
//! - OleActivate of an open object runs the verb (OLE_RUN). One that
//!   isn't open starts its server as OleCreate does, has it edit a new
//!   document, pokes the native data, advises, and runs the verb
//!   (OLE_ACTIVATE).
//! - Data on "/Save" gives the CallBack OLE_SAVED once the last advised
//!   format has come; on "/Close" OLE_CHANGED and OLE_CLOSED. When the
//!   server ends the document's conversation, the library ends both, and
//!   the object isn't open any more (OleQueryOpen gives
//!   OLE_ERROR_NOT_OPEN).
//! - OleRelease and OleClose of an open object send StdCloseDocument and
//!   end the conversations, then call the CallBack with OLE_RELEASE.
//! - A stream holds OLE version 0501h, the format (2 for embedded), the
//!   class, topic and item as a length and text with its 0, the native
//!   data's size and bytes, then the picture: 0501h, format 5, the name
//!   "METAFILEPICT", its width and height (the second negated), its size,
//!   and a 16-bit METAFILEPICT before the metafile's bytes.
//!
//! What wasn't measured follows the Windows 3.1 Programmer's Reference:
//! links, the clipboard functions, drawing, and the errors. Linked
//! objects, object handlers and the functions that make objects from
//! files or templates aren't written. An object's OLEOBJECT has a table
//! of zeros: a program that calls its methods directly rather than
//! through the library's functions faults.

use crate::cpu::Cpu;
use crate::win32::ole1::{self, *};
use crate::win32::stubs::{Api, Conv, Dll, Handler};
use crate::win32::task::{self, Next, Task};
use crate::win32::{kernel32, registry, stub_tables, stubs, user32};

pub static DLL: Dll = Dll {
    name: "OLECLI32.DLL",
    base: 0xBF46_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(name: &'static str, ordinal: u16, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with the ordinals of Windows 98 SE's OLECLI32. Append
/// only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("WEP", 1, 1, wep),
    stdcall("OleDelete", 2, 1, delete),
    stdcall("OleSaveToStream", 3, 2, save_to_stream),
    stdcall("OleLoadFromStream", 4, 6, load_from_stream),
    stdcall("OleClone", 6, 5, clone),
    stdcall("OleCopyFromLink", 7, 6, copy_from_link),
    stdcall("OleEqual", 8, 2, equal),
    stdcall("OleQueryLinkFromClip", 9, 3, query_link_from_clip),
    stdcall("OleQueryCreateFromClip", 10, 3, query_create_from_clip),
    stdcall("OleCreateLinkFromClip", 11, 7, create_link_from_clip),
    stdcall("OleCreateFromClip", 12, 7, create_from_clip),
    stdcall("OleCopyToClipboard", 13, 1, copy_to_clipboard),
    stdcall("OleQueryType", 14, 2, query_type),
    stdcall("OleSetHostNames", 15, 3, object_ok),
    stdcall("OleSetTargetDevice", 16, 2, object_ok),
    stdcall("OleSetBounds", 17, 2, object_ok),
    stdcall("OleQueryBounds", 18, 2, query_bounds),
    stdcall("OleDraw", 19, 5, draw),
    stdcall("OleQueryOpen", 20, 1, query_open),
    stdcall("OleActivate", 21, 6, activate),
    stdcall("OleUpdate", 22, 1, object_ok),
    stdcall("OleReconnect", 23, 1, object_ok),
    stdcall("OleGetLinkUpdateOptions", 24, 2, get_link_update_options),
    stdcall("OleSetLinkUpdateOptions", 25, 2, set_link_update_options),
    stdcall("OleEnumFormats", 26, 2, enum_formats),
    stdcall("OleClose", 27, 1, close),
    stdcall("OleGetData", 28, 3, get_data),
    stdcall("OleSetData", 29, 3, set_data),
    stdcall("OleQueryProtocol", 30, 2, query_protocol),
    stdcall("OleQueryOutOfDate", 31, 1, object_ok),
    stdcall("OleObjectConvert", 32, 6, object_convert),
    stdcall("OleCreateFromTemplate", 33, 8, create_from_template),
    stdcall("OleCreate", 34, 8, create),
    stdcall("OleQueryReleaseStatus", 35, 1, query_release_status),
    stdcall("OleQueryReleaseError", 36, 1, query_release_error),
    stdcall("OleQueryReleaseMethod", 37, 1, query_release_method),
    stdcall("OleCreateFromFile", 38, 9, create_from_file),
    stdcall("OleCreateLinkFromFile", 39, 10, create_link_from_file),
    stdcall("OleRelease", 40, 1, release),
    stdcall("OleRegisterClientDoc", 41, 4, register_client_doc),
    stdcall("OleRevokeClientDoc", 42, 1, revoke_client_doc),
    stdcall("OleRenameClientDoc", 43, 2, rename_client_doc),
    stdcall("OleRevertClientDoc", 44, 1, client_doc_ok),
    stdcall("OleSavedClientDoc", 45, 1, client_doc_ok),
    stdcall("OleRename", 46, 2, rename),
    stdcall("OleEnumObjects", 47, 2, enum_objects),
    stdcall("OleQueryName", 48, 3, query_name),
    stdcall("OleSetColorScheme", 49, 2, object_ok),
    stdcall("OleRequestData", 50, 2, request_data),
    stdcall("OleLockServer", 54, 2, lock_server),
    stdcall("OleUnlockServer", 55, 1, unlock_server),
    stdcall("OleQuerySize", 56, 2, query_size),
    stdcall("OleExecute", 57, 3, execute),
    stdcall("OleCreateInvisible", 58, 9, create_invisible),
    stdcall("OleQueryClientVersion", 59, 0, query_client_version),
    stdcall("OleIsDcMeta", 60, 1, is_dc_meta),
    // The library's own, which it doesn't export.
    stdcall("OleSrvrWndProc", 0, 4, window_proc),
    stdcall("OleDocWndProc", 0, 4, window_proc),
];

super::not_written_handlers! {
    DLL.name;
    copy_from_link: "OleCopyFromLink" => OLE_ERROR_GENERIC,
    create_link_from_clip: "OleCreateLinkFromClip" => OLE_ERROR_GENERIC,
    object_convert: "OleObjectConvert" => OLE_ERROR_GENERIC,
    create_from_template: "OleCreateFromTemplate" => OLE_ERROR_GENERIC,
    create_from_file: "OleCreateFromFile" => OLE_ERROR_GENERIC,
    create_link_from_file: "OleCreateLinkFromFile" => OLE_ERROR_GENERIC,
    request_data: "OleRequestData" => OLE_ERROR_GENERIC,
    lock_server: "OleLockServer" => OLE_ERROR_GENERIC,
    unlock_server: "OleUnlockServer" => OLE_ERROR_GENERIC,
    create_invisible: "OleCreateInvisible" => OLE_ERROR_GENERIC,
}

/// The save-state version from which the W32 section keeps OLE 1's
/// clients, conversations and the pictures of DDE messages.
pub const SAVED: u16 = 134;

/// The object types of OleQueryType.
const OT_LINK: u32 = 1;
const OT_EMBEDDED: u32 = 2;
const OT_STATIC: u32 = 3;

/// The render options after none (0): a picture, a format the client
/// names.
const OLERENDER_DRAW: u32 = 1;
const OLERENDER_FORMAT: u32 = 2;

/// The release methods (OleQueryReleaseMethod).
const OLE_DELETE: u32 = 1;
const OLE_RUN: u32 = 5;
const OLE_ACTIVATE: u32 = 6;
const OLE_CLOSE: u32 = 8;
const OLE_OTHER: u32 = 15;
const OLE_CREATE: u32 = 16;

/// The version of OLE that streams hold.
const OLE_VERSION: u32 = 0x0501;
/// The format of a stream's picture.
const PICTURE_FORMAT: u32 = 5;
const PICTURE_NAME: &str = "METAFILEPICT";

/// The library's windows, for the server's conversation and the
/// document's.
const SERVER_CLASS: &str = "OleSrvrWndClass";
const DOCUMENT_CLASS: &str = "OleDocWndClass";

/// The size of an OLEOBJECT the library gives a program: its table's
/// address, then the table of the 41 methods.
const OBJECT_SIZE: u32 = 8 + 41 * 4;

/// A client document.
#[derive(Clone, Debug, Default)]
pub struct Document {
    handle: u32,
    class: String,
    name: String,
}

/// A step of an object's work with its server (`Object::queue`).
#[derive(Clone, Debug, Default)]
pub struct Action {
    kind: u32,
    text: String,
    format: u32,
}

const A_INIT_SYSTEM: u32 = 1;
const A_EXECUTE_SYSTEM: u32 = 2;
const A_INIT_DOCUMENT: u32 = 3;
const A_POKE: u32 = 4;
const A_ADVISE: u32 = 5;
const A_EXECUTE: u32 = 6;
const A_TERMINATE: u32 = 7;
/// The end: the release method in `format`.
const A_DONE: u32 = 8;

/// An object.
#[derive(Clone, Debug, Default)]
pub struct Object {
    /// The OLEOBJECT the program has, in its memory.
    handle: u32,
    document: u32,
    /// The program's OLECLIENT.
    client: u32,
    name: String,
    kind: u32,
    class: String,
    /// The server's document, and the item.
    topic: String,
    item: String,
    native: Option<Vec<u8>>,
    picture: Option<Picture>,
    render: u32,
    format: u32,
    /// The library's windows, and the server's.
    ours: u32,
    ours_document: u32,
    server: u32,
    server_document: u32,
    /// The library posted WM_DDE_TERMINATE on the server's and the
    /// document's conversation.
    ending: bool,
    ending_document: bool,
    queue: Vec<Action>,
    /// The block of the message whose ACK the queue waits for, or 0.
    waiting: u32,
    busy: bool,
    method: u32,
    error: u32,
    /// The blocks OleGetData gave, which go with the object, and those
    /// of them that are METAFILEPICTs, whose metafiles go too.
    given: Vec<u32>,
    given_pictures: Vec<u32>,
    /// The object goes once its work ends (OleRelease, OleDelete).
    freeing: bool,
}

/// A process's client documents and objects, and the last handle of a
/// document.
#[derive(Clone, Debug, Default)]
pub struct Clients {
    documents: Vec<Document>,
    objects: Vec<Object>,
    last: u32,
}

crate::state_fields!(Document {
    handle,
    class,
    name
});
crate::state_fields!(Action { kind, text, format });
crate::state_fields!(Object {
    handle,
    document,
    client,
    name,
    kind,
    class,
    topic,
    item,
    native,
    picture,
    render,
    format,
    ours,
    ours_document,
    server,
    server_document,
    ending,
    ending_document,
    queue,
    waiting,
    busy,
    method,
    error,
    given,
    given_pictures,
    freeing
});
crate::state_fields!(Clients {
    documents,
    objects,
    last
});

fn clients(cpu: &mut Cpu) -> &mut Clients {
    &mut super::process(cpu).olecli
}

fn object(cpu: &mut Cpu, handle: u32) -> Option<&mut Object> {
    clients(cpu)
        .objects
        .iter_mut()
        .find(|o| o.handle == handle && handle != 0)
}

fn document(cpu: &mut Cpu, handle: u32) -> Option<&mut Document> {
    clients(cpu)
        .documents
        .iter_mut()
        .find(|d| d.handle == handle && handle != 0)
}

/// The address of the library's function `name`.
fn own(cpu: &Cpu, name: &str) -> u32 {
    let dll = stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("OLECLI32 is a built-in DLL");
    let api = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("OLECLI32 has no {name}"));
    stub_tables::address(cpu, dll, api)
}

fn native_format(cpu: &mut Cpu) -> u32 {
    ole1::format_id(cpu, "Native")
}

fn owner_link_format(cpu: &mut Cpu) -> u32 {
    ole1::format_id(cpu, "OwnerLink")
}

/// The format of the object's picture, 0 for none.
fn picture_format(o: &Object) -> u32 {
    match o.render {
        OLERENDER_DRAW => CF_METAFILEPICT,
        OLERENDER_FORMAT => o.format,
        _ => 0,
    }
}

fn wep(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// OleQueryClientVersion(): 2001h, as Windows 98 SE's gives (measured
/// in tests/win32/data/win98-olesvr).
fn query_client_version(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x2001)
}

/// OleIsDcMeta(hdc): whether it is a metafile's DC. The built-in GDI
/// records no metafiles: FALSE.
fn is_dc_meta(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// OleRegisterClientDoc(class, name, reserved, handle).
fn register_client_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (Some(class), Some(name)) = (string_at(cpu, args[0]), string_at(cpu, args[1])) else {
        return Some(OLE_ERROR_ADDRESS);
    };
    let handle = clients(cpu).last + 1;
    if !write(cpu, args[3], handle) {
        return Some(OLE_ERROR_ADDRESS);
    }
    let c = clients(cpu);
    c.last = handle;
    c.documents.push(Document {
        handle,
        class,
        name,
    });
    Some(OLE_OK)
}

/// OleRevokeClientDoc(document): OLE_ERROR_NOT_EMPTY while it has
/// objects.
fn revoke_client_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if document(cpu, args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    let c = clients(cpu);
    if c.objects.iter().any(|o| o.document == args[0]) {
        return Some(OLE_ERROR_NOT_EMPTY);
    }
    c.documents.retain(|d| d.handle != args[0]);
    Some(OLE_OK)
}

/// OleRenameClientDoc(document, name).
fn rename_client_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = string_at(cpu, args[1]) else {
        return Some(OLE_ERROR_ADDRESS);
    };
    match document(cpu, args[0]) {
        Some(d) => {
            d.name = name;
            Some(OLE_OK)
        }
        None => Some(OLE_ERROR_HANDLE),
    }
}

/// OleRevertClientDoc and OleSavedClientDoc(document).
fn client_doc_ok(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if document(cpu, args[0]).is_some() {
        OLE_OK
    } else {
        OLE_ERROR_HANDLE
    })
}

/// OleEnumObjects(document, object): the object after the one at
/// `object` (the first after 0), or 0 after the last.
fn enum_objects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if document(cpu, args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    let Some(current) = ole1::read(cpu, args[1]) else {
        return Some(OLE_ERROR_ADDRESS);
    };
    let ours: Vec<u32> = clients(cpu)
        .objects
        .iter()
        .filter(|o| o.document == args[0] && !o.freeing)
        .map(|o| o.handle)
        .collect();
    let next = if current == 0 {
        ours.first().copied()
    } else {
        let i = ours.iter().position(|&h| h == current);
        i.and_then(|i| ours.get(i + 1).copied())
    };
    write(cpu, args[1], next.unwrap_or(0));
    Some(OLE_OK)
}

/// A new object of the client document for the program: its OLEOBJECT,
/// written to `out`, or the error.
fn new_object(cpu: &mut Cpu, client: u32, doc: u32, name: u32, out: u32) -> Result<u32, u32> {
    if document(cpu, doc).is_none() {
        return Err(OLE_ERROR_HANDLE);
    }
    let Some(name) = string_at(cpu, name) else {
        return Err(OLE_ERROR_ADDRESS);
    };
    if client == 0 || ole1::read(cpu, out).is_none() {
        return Err(OLE_ERROR_ADDRESS);
    }
    let handle = kernel32::global_alloc(cpu, 0x40, OBJECT_SIZE);
    if handle == 0 {
        return Err(OLE_ERROR_MEMORY);
    }
    cpu.bus.guest_write_32(handle, handle + 8);
    write(cpu, out, handle);
    clients(cpu).objects.push(Object {
        handle,
        document: doc,
        client,
        name,
        ..Object::default()
    });
    Ok(handle)
}

/// The object goes: its windows, the blocks it gave and its memory.
fn free_object(cpu: &mut Cpu, handle: u32) {
    let c = clients(cpu);
    let Some(i) = c.objects.iter().position(|o| o.handle == handle) else {
        return;
    };
    let o = c.objects.remove(i);
    ole1::destroy_window(cpu, o.ours);
    ole1::destroy_window(cpu, o.ours_document);
    for block in o.given {
        if o.given_pictures.contains(&block) {
            free_picture_block(cpu, block);
        } else {
            kernel32::global_free(cpu, block);
        }
    }
    kernel32::global_free(cpu, handle);
}

/// Frees a METAFILEPICT block of the running process and its metafile.
fn free_picture_block(cpu: &mut Cpu, block: u32) {
    if let Some(bytes) = ole1::block_bytes(cpu, block)
        && bytes.len() >= 16
    {
        let metafile = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        crate::win32::gdi32::delete_object_now(cpu, metafile);
    }
    kernel32::global_free(cpu, block);
}

/// The name of a new document of the object's server.
fn new_topic(cpu: &mut Cpu, handle: u32) -> String {
    let count = {
        let n = &mut *cpu.bus.win32.ole1_objects;
        *n += 1;
        *n
    };
    let Some(o) = object(cpu, handle).cloned() else {
        return String::new();
    };
    let (class, path) = document(cpu, o.document)
        .map(|d| (d.class.clone(), d.name.clone()))
        .unwrap_or_default();
    let file = path.rsplit(['\\', '/', ':']).next().unwrap_or_default();
    format!("{class}%{file}%{}#{count:03}", o.name)
}

/// The ADVISEs of an object: "/Save" and "/Close", each in Native and in
/// the picture's format.
fn advises(cpu: &mut Cpu, o: &Object) -> Vec<Action> {
    let native = native_format(cpu);
    let mut actions = Vec::new();
    for item in ["/Save", "/Close"] {
        for format in [native, picture_format(o)] {
            if format != 0 {
                actions.push(Action {
                    kind: A_ADVISE,
                    text: item.to_string(),
                    format,
                });
            }
        }
    }
    actions
}

fn action(kind: u32, text: String) -> Action {
    Action {
        kind,
        text,
        format: 0,
    }
}

fn done(method: u32) -> Action {
    Action {
        kind: A_DONE,
        text: String::new(),
        format: method,
    }
}

/// The actions that start the object's server and open a document of
/// it: StdNewDocument for a new object, StdEditDocument with its native
/// data poked for one that has it.
fn launch(cpu: &mut Cpu, handle: u32, new: bool) -> Vec<Action> {
    let topic = new_topic(cpu, handle);
    let Some(o) = object(cpu, handle) else {
        return Vec::new();
    };
    o.topic = topic.clone();
    o.ending = false;
    o.ending_document = false;
    let o = o.clone();
    let mut actions = vec![action(A_INIT_SYSTEM, String::new())];
    let command = if new {
        ole1::command(
            "StdNewDocument",
            &[ole1::Arg::Text(&o.class), ole1::Arg::Text(&topic)],
        )
    } else {
        ole1::command("StdEditDocument", &[ole1::Arg::Text(&topic)])
    };
    actions.push(action(A_EXECUTE_SYSTEM, command));
    actions.push(action(A_INIT_DOCUMENT, String::new()));
    if !new && o.native.is_some() {
        actions.push(action(A_POKE, String::new()));
    }
    actions.extend(advises(cpu, &o));
    actions
}

/// Starts the object's work: `actions` go into its queue, and it gives
/// OLE_WAIT_FOR_RELEASE, or an error that stopped it before it waited.
/// A new object that fails goes.
fn begin(cpu: &mut Cpu, handle: u32, actions: Vec<Action>, created: bool) -> Option<u32> {
    let Some(o) = object(cpu, handle) else {
        return Some(OLE_ERROR_OBJECT);
    };
    o.queue = actions;
    o.busy = true;
    o.error = OLE_OK;
    let vars = vec![
        OP_RUN,
        handle,
        OLE_WAIT_FOR_RELEASE,
        0,
        0,
        1,
        u32::from(created),
    ];
    task::start(cpu, task::OLECLI, vars, 0)
}

/// OleCreate(protocol, client, class, document, name, object, render,
/// format).
fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[protocol, client, class, doc, name, out, render, format] = args else {
        return Some(OLE_ERROR_GENERIC);
    };
    if !string_at(cpu, protocol).is_some_and(|p| p.eq_ignore_ascii_case(PROTOCOL)) {
        return Some(OLE_ERROR_PROTOCOL);
    }
    let Some(class) = string_at(cpu, class).filter(|c| !c.is_empty()) else {
        return Some(OLE_ERROR_CLASS);
    };
    if !registry::key_exists(cpu, registry::HKEY_CLASSES_ROOT, &class) {
        return Some(OLE_ERROR_CLASS);
    }
    if render > OLERENDER_FORMAT {
        return Some(OLE_ERROR_GENERIC);
    }
    let handle = match new_object(cpu, client, doc, name, out) {
        Ok(h) => h,
        Err(e) => return Some(e),
    };
    if let Some(o) = object(cpu, handle) {
        o.kind = OT_EMBEDDED;
        o.class = class;
        o.render = render;
        o.format = format;
    }
    let mut actions = launch(cpu, handle, true);
    let show = ole1::command("StdShowItem", &[ole1::Arg::Text("")]);
    actions.push(action(A_EXECUTE, show));
    actions.push(done(OLE_CREATE));
    begin(cpu, handle, actions, true)
}

/// Whether the object has a conversation with its server.
fn is_open(o: &Object) -> bool {
    o.server_document != 0 && !o.ending_document
}

/// OleActivate(object, verb, show, focus, window, bounds).
fn activate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, verb, show, focus, ..] = args else {
        return Some(OLE_ERROR_GENERIC);
    };
    let Some(o) = object(cpu, handle).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    if o.busy {
        return Some(OLE_BUSY);
    }
    if o.kind == OT_STATIC {
        return Some(OLE_ERROR_STATIC);
    }
    let verb_command = ole1::command(
        "StdDoVerbItem",
        &[
            ole1::Arg::Text(&o.item),
            ole1::Arg::Number(verb),
            ole1::Arg::Bool(show != 0),
            // Windows 98 SE writes FALSE for a verb that takes the focus.
            ole1::Arg::Bool(focus == 0),
        ],
    );
    let (mut actions, method) = if is_open(&o) {
        (Vec::new(), OLE_RUN)
    } else {
        (launch(cpu, handle, false), OLE_ACTIVATE)
    };
    actions.push(action(A_EXECUTE, verb_command));
    actions.push(done(method));
    begin(cpu, handle, actions, false)
}

/// The actions that close an open object's document and end its
/// conversations.
fn closing(o: &Object, method: u32) -> Vec<Action> {
    let mut actions = Vec::new();
    if is_open(o) {
        actions.push(action(A_EXECUTE, "[StdCloseDocument]".to_string()));
    }
    actions.push(action(A_TERMINATE, String::new()));
    actions.push(done(method));
    actions
}

/// OleClose(object): closes the server's document.
fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    if o.busy {
        return Some(OLE_BUSY);
    }
    if !is_open(&o) {
        end_server(cpu, args[0]);
        return Some(OLE_OK);
    }
    begin(cpu, args[0], closing(&o, OLE_CLOSE), false)
}

/// OleRelease(object) and OleDelete(object): the object goes, once its
/// server's document is closed if it is open. OLE_BUSY while other work
/// of the object waits for its server, as OleActivate and OleClose give:
/// closing then would take that work's queue and its ACK.
fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    if o.freeing || o.busy {
        return Some(OLE_BUSY);
    }
    if !is_open(&o) {
        end_server(cpu, args[0]);
        free_object(cpu, args[0]);
        return Some(OLE_OK);
    }
    if let Some(o) = object(cpu, args[0]) {
        o.freeing = true;
    }
    begin(cpu, args[0], closing(&o, OLE_DELETE), false)
}

fn delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    release(cpu, args)
}

/// OleExecute(object, commands, reserved): the commands go to the open
/// object's document.
fn execute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    if !is_open(&o) {
        return Some(OLE_ERROR_NOT_OPEN);
    }
    if o.busy {
        return Some(OLE_BUSY);
    }
    let text = ole1::block_text(cpu, args[1]).unwrap_or_default();
    let actions = vec![action(A_EXECUTE, text), done(OLE_OTHER)];
    begin(cpu, args[0], actions, false)
}

/// OleQueryOpen(object): OLE_OK while it has a conversation with its
/// server, else OLE_ERROR_NOT_OPEN (measured).
fn query_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match object(cpu, args[0]) {
        Some(o) if is_open(o) => OLE_OK,
        Some(_) => OLE_ERROR_NOT_OPEN,
        None => OLE_ERROR_OBJECT,
    })
}

/// OleQueryReleaseStatus(object): OLE_BUSY while its work goes on.
fn query_release_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match object(cpu, args[0]) {
        Some(o) if o.busy => OLE_BUSY,
        Some(_) => OLE_OK,
        None => OLE_ERROR_OBJECT,
    })
}

fn query_release_error(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(object(cpu, args[0]).map_or(OLE_ERROR_OBJECT, |o| o.error))
}

fn query_release_method(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(object(cpu, args[0]).map_or(OLE_ERROR_OBJECT, |o| o.method))
}

/// OleQueryType(object, type).
fn query_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(kind) = object(cpu, args[0]).map(|o| o.kind) else {
        return Some(OLE_ERROR_OBJECT);
    };
    Some(if write(cpu, args[1], kind) {
        OLE_OK
    } else {
        OLE_ERROR_ADDRESS
    })
}

/// The functions that change nothing the library keeps: OleSetHostNames,
/// OleSetTargetDevice, OleSetBounds, OleSetColorScheme, OleUpdate,
/// OleReconnect and OleQueryOutOfDate.
fn object_ok(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if object(cpu, args[0]).is_some() {
        OLE_OK
    } else {
        OLE_ERROR_OBJECT
    })
}

/// OleQueryProtocol(object, protocol): the object for StdFileEditing and
/// StdExecute, 0 for another.
fn query_protocol(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if object(cpu, args[0]).is_none() {
        return Some(0);
    }
    let protocol = string_at(cpu, args[1]).unwrap_or_default();
    let known = ["StdFileEditing", "StdExecute"]
        .iter()
        .any(|p| p.eq_ignore_ascii_case(&protocol));
    Some(if known { args[0] } else { 0 })
}

/// OleGetLinkUpdateOptions(object, options): only links have them.
fn get_link_update_options(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match object(cpu, args[0]).map(|o| o.kind) {
        Some(OT_LINK) => Some(if write(cpu, args[1], 0) {
            OLE_OK
        } else {
            OLE_ERROR_ADDRESS
        }),
        Some(_) => Some(OLE_ERROR_OBJECT),
        None => Some(OLE_ERROR_OBJECT),
    }
}

fn set_link_update_options(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match object(cpu, args[0]).map(|o| o.kind) {
        Some(OT_LINK) => Some(OLE_OK),
        _ => Some(OLE_ERROR_OBJECT),
    }
}

/// OleRename(object, name).
fn rename(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = string_at(cpu, args[1]) else {
        return Some(OLE_ERROR_ADDRESS);
    };
    match object(cpu, args[0]) {
        Some(o) => {
            o.name = name;
            Some(OLE_OK)
        }
        None => Some(OLE_ERROR_OBJECT),
    }
}

/// OleQueryName(object, buffer, size): the name, as much as `size`
/// says fits with its 0, and the size of what it wrote.
fn query_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = object(cpu, args[0]).map(|o| o.name.clone()) else {
        return Some(OLE_ERROR_OBJECT);
    };
    let Some(size) = ole1::read(cpu, args[2]) else {
        return Some(OLE_ERROR_ADDRESS);
    };
    let mut bytes = crate::dosstr::to_bytes(&name);
    bytes.truncate((size as usize).saturating_sub(1));
    bytes.push(0);
    if size == 0 || !cpu.bus.guest_probe(args[1], bytes.len(), true) {
        cpu.bus.guest_fault = None;
        return Some(OLE_ERROR_SIZE);
    }
    cpu.bus.guest_write_bytes(args[1], &bytes);
    write(cpu, args[2], bytes.len() as u32 - 1);
    Some(OLE_OK)
}

/// The formats the object has data in, in OleEnumFormats's order.
fn formats(cpu: &mut Cpu, o: &Object) -> Vec<u32> {
    let mut formats = Vec::new();
    if o.kind != OT_STATIC {
        formats.push(native_format(cpu));
        formats.push(owner_link_format(cpu));
    }
    if o.picture.is_some() {
        formats.push(CF_METAFILEPICT);
    }
    formats
}

/// OleEnumFormats(object, format): the format after `format`, the first
/// after 0, and 0 after the last (measured: Native, OwnerLink,
/// CF_METAFILEPICT).
fn enum_formats(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(0);
    };
    let formats = formats(cpu, &o);
    let next = if args[1] == 0 {
        formats.first()
    } else {
        let i = formats.iter().position(|&f| f == args[1]);
        i.and_then(|i| formats.get(i + 1))
    };
    Some(next.copied().unwrap_or(0))
}

/// The OwnerLink data of an object: class, topic and item, each with its
/// 0, and another 0.
fn owner_link(o: &Object) -> Vec<u8> {
    let mut bytes = Vec::new();
    for text in [&o.class, &o.topic, &o.item] {
        bytes.extend(crate::dosstr::to_bytes(text));
        bytes.push(0);
    }
    bytes.push(0);
    bytes
}

/// A block of the object's data in `format`, which goes with the object:
/// its handle, or None when it has no data in that format.
fn data_block(cpu: &mut Cpu, o: &Object, format: u32) -> Option<u32> {
    let block = if format == CF_METAFILEPICT {
        o.picture.as_ref()?.block(cpu)
    } else if format == native_format(cpu) {
        ole1::block_of(cpu, o.native.as_ref()?)
    } else if format == owner_link_format(cpu) && o.kind != OT_STATIC {
        ole1::block_of(cpu, &owner_link(o))
    } else {
        return None;
    };
    (block != 0).then_some(block)
}

/// OleGetData(object, format, handle): a block of the object's data,
/// which stays the object's. OLE_ERROR_FORMAT when it has none in that
/// format (measured for Native before the server sent it).
fn get_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    let Some(block) = data_block(cpu, &o, args[1]) else {
        return Some(OLE_ERROR_FORMAT);
    };
    if !write(cpu, args[2], block) {
        kernel32::global_free(cpu, block);
        return Some(OLE_ERROR_ADDRESS);
    }
    if let Some(o) = object(cpu, args[0]) {
        o.given.push(block);
        if args[1] == CF_METAFILEPICT {
            o.given_pictures.push(block);
        }
    }
    Some(OLE_OK)
}

/// OleSetData(object, format, data): the object's native data or
/// picture from the program's block, which the library then owns.
fn set_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if object(cpu, args[0]).is_none() {
        return Some(OLE_ERROR_OBJECT);
    }
    if args[1] == CF_METAFILEPICT {
        let picture = Picture::of(cpu, args[2]);
        let Some(picture) = picture else {
            return Some(OLE_ERROR_GENERIC);
        };
        free_picture_block(cpu, args[2]);
        if let Some(o) = object(cpu, args[0]) {
            o.picture = Some(picture);
        }
        return Some(OLE_OK);
    }
    if args[1] != native_format(cpu) {
        return Some(OLE_ERROR_FORMAT);
    }
    let Some(bytes) = ole1::block_bytes(cpu, args[2]) else {
        return Some(OLE_ERROR_GENERIC);
    };
    kernel32::global_free(cpu, args[2]);
    if let Some(o) = object(cpu, args[0]) {
        o.native = Some(bytes);
    }
    Some(OLE_OK)
}

/// OleQueryBounds(object, rect): the picture's extent, as the stream
/// keeps it (width, and the height negated).
fn query_bounds(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    let Some(p) = o.picture else {
        return Some(OLE_ERROR_BLANK);
    };
    let words = [0, 0, p.width as u32, p.height.wrapping_neg() as u32];
    if !cpu.bus.guest_probe(args[1], 16, true) {
        cpu.bus.guest_fault = None;
        return Some(OLE_ERROR_ADDRESS);
    }
    for (i, w) in words.iter().enumerate() {
        cpu.bus.guest_write_32(args[1] + 4 * i as u32, *w);
    }
    Some(OLE_OK)
}

/// OleDraw(object, hdc, bounds, window, format DC): plays the picture
/// into `bounds`, its extents mapped onto the rectangle.
fn draw(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::gdi32::{dc, metafile};
    let &[handle, hdc, bounds, ..] = args else {
        return Some(OLE_ERROR_GENERIC);
    };
    let Some(o) = object(cpu, handle).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    let Some(p) = o.picture else {
        return Some(OLE_ERROR_BLANK);
    };
    if !cpu.bus.guest_probe(bounds, 16, false) {
        cpu.bus.guest_fault = None;
        return Some(OLE_ERROR_ADDRESS);
    }
    let r: Vec<i32> = (0..4)
        .map(|i| cpu.bus.guest_read_32(bounds + 4 * i) as i32)
        .collect();
    let metafile = metafile::new_metafile(cpu, p.bits.clone());
    if metafile == 0 {
        return Some(OLE_ERROR_BLANK);
    }
    dc::save_dc(cpu, &[hdc]);
    dc::set_map_mode(cpu, &[hdc, 8]);
    let (w, h) = (p.width.max(1), p.height.max(1));
    dc::set_window_ext_ex(cpu, &[hdc, w as u32, h as u32, 0]);
    dc::set_viewport_org_ex(cpu, &[hdc, r[0] as u32, r[1] as u32, 0]);
    let (vw, vh) = (r[2] - r[0], r[3] - r[1]);
    dc::set_viewport_ext_ex(cpu, &[hdc, vw as u32, vh as u32, 0]);
    metafile::play_meta_file(cpu, &[hdc, metafile]);
    dc::restore_dc(cpu, &[hdc, (-1i32) as u32]);
    crate::win32::gdi32::delete_object_now(cpu, metafile);
    Some(OLE_OK)
}

/// OleEqual(object, object): OLE_OK when the two have the same class,
/// item and native data, else OLE_ERROR_NOT_EQUAL.
fn equal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (Some(a), Some(b)) = (object(cpu, args[0]).cloned(), object(cpu, args[1]).cloned()) else {
        return Some(OLE_ERROR_OBJECT);
    };
    let same = a.kind == b.kind
        && a.class.eq_ignore_ascii_case(&b.class)
        && a.item == b.item
        && a.native == b.native;
    Some(if same { OLE_OK } else { OLE_ERROR_NOT_EQUAL })
}

/// OleClone(object, client, document, name, out): a copy of the object
/// that isn't open.
fn clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[from, client, doc, name, out] = args else {
        return Some(OLE_ERROR_GENERIC);
    };
    let Some(o) = object(cpu, from).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    let handle = match new_object(cpu, client, doc, name, out) {
        Ok(h) => h,
        Err(e) => return Some(e),
    };
    if let Some(n) = object(cpu, handle) {
        n.kind = o.kind;
        n.class = o.class;
        n.topic = o.topic;
        n.item = o.item;
        n.native = o.native;
        n.picture = o.picture;
        n.render = o.render;
        n.format = o.format;
    }
    Some(OLE_OK)
}

/// Whether the clipboard has data in `format`.
fn on_clipboard(cpu: &mut Cpu, format: u32) -> bool {
    user32::input::is_clipboard_format_available(cpu, &[format]) == Some(1)
}

/// The block the clipboard has for `format`, 0 for none.
fn clipboard_data(cpu: &mut Cpu, format: u32) -> u32 {
    let clip = &user32::user(cpu).clipboard;
    clip.formats
        .iter()
        .find(|f| f.0 == format)
        .map_or(0, |f| f.1)
}

/// OleQueryCreateFromClip(protocol, render, format): whether the
/// clipboard has what OleCreateFromClip needs: Native and OwnerLink for
/// StdFileEditing, a picture for Static.
fn query_create_from_clip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let protocol = string_at(cpu, args[0]).unwrap_or_default();
    let ok = if protocol.eq_ignore_ascii_case(PROTOCOL) {
        let (native, owner) = (native_format(cpu), owner_link_format(cpu));
        on_clipboard(cpu, native) && on_clipboard(cpu, owner)
    } else if protocol.eq_ignore_ascii_case("Static") {
        on_clipboard(cpu, CF_METAFILEPICT)
    } else {
        return Some(OLE_ERROR_PROTOCOL);
    };
    Some(if ok { OLE_OK } else { OLE_ERROR_FORMAT })
}

/// OleQueryLinkFromClip(protocol, render, format): whether the clipboard
/// has ObjectLink. Links aren't written, so this says there is none.
fn query_link_from_clip(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(OLE_ERROR_FORMAT)
}

/// OleCreateFromClip(protocol, client, document, name, object, render,
/// format): an object of what the clipboard has: embedded from Native
/// and OwnerLink for StdFileEditing, a static picture for Static. It
/// sends no DDE (measured).
fn create_from_clip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[protocol, client, doc, name, out, render, format] = args else {
        return Some(OLE_ERROR_GENERIC);
    };
    let protocol = string_at(cpu, protocol).unwrap_or_default();
    let embedded = protocol.eq_ignore_ascii_case(PROTOCOL);
    if !embedded && !protocol.eq_ignore_ascii_case("Static") {
        return Some(OLE_ERROR_PROTOCOL);
    }
    let block = clipboard_data(cpu, CF_METAFILEPICT);
    let picture = Picture::of(cpu, block);
    let (mut class, mut topic, mut item, mut native) = Default::default();
    if embedded {
        let (native_id, owner_id) = (native_format(cpu), owner_link_format(cpu));
        let owner = clipboard_data(cpu, owner_id);
        let Some(link) = ole1::block_bytes(cpu, owner) else {
            return Some(OLE_ERROR_FORMAT);
        };
        let mut parts = link.split(|&b| b == 0).map(crate::dosstr::from_bytes);
        class = parts.next().unwrap_or_default();
        topic = parts.next().unwrap_or_default();
        item = parts.next().unwrap_or_default();
        let block = clipboard_data(cpu, native_id);
        native = ole1::block_bytes(cpu, block);
        if native.is_none() {
            return Some(OLE_ERROR_FORMAT);
        }
    } else if picture.is_none() {
        return Some(OLE_ERROR_FORMAT);
    }
    let handle = match new_object(cpu, client, doc, name, out) {
        Ok(h) => h,
        Err(e) => return Some(e),
    };
    if let Some(o) = object(cpu, handle) {
        o.kind = if embedded { OT_EMBEDDED } else { OT_STATIC };
        o.class = class;
        o.topic = topic;
        o.item = item;
        o.native = native;
        o.render = if picture.is_some() {
            OLERENDER_DRAW
        } else {
            render.min(OLERENDER_FORMAT)
        };
        o.format = format;
        o.picture = picture;
    }
    Some(OLE_OK)
}

/// OleCopyToClipboard(object): the object's Native, OwnerLink and
/// picture go on the clipboard, which the program has opened and
/// emptied.
fn copy_to_clipboard(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    for format in formats(cpu, &o) {
        if let Some(block) = data_block(cpu, &o, format) {
            user32::input::set_clipboard_data(cpu, &[format, block]);
        }
    }
    Some(OLE_OK)
}

/// The pieces of an object's stream, each as one Put writes it.
fn stream_pieces(o: &Object) -> Vec<Vec<u8>> {
    let dword = |v: u32| v.to_le_bytes().to_vec();
    let text = |pieces: &mut Vec<Vec<u8>>, t: &str| {
        if t.is_empty() {
            pieces.push(dword(0));
        } else {
            let mut bytes = crate::dosstr::to_bytes(t);
            bytes.push(0);
            pieces.push(dword(bytes.len() as u32));
            pieces.push(bytes);
        }
    };
    let mut pieces = Vec::new();
    if o.kind != OT_STATIC {
        pieces.push(dword(OLE_VERSION));
        pieces.push(dword(o.kind));
        text(&mut pieces, &o.class);
        text(&mut pieces, &o.topic);
        text(&mut pieces, &o.item);
        let native = o.native.clone().unwrap_or_default();
        pieces.push(dword(native.len() as u32));
        if !native.is_empty() {
            pieces.push(native);
        }
    }
    pieces.push(dword(OLE_VERSION));
    let Some(p) = &o.picture else {
        pieces.push(dword(0));
        return pieces;
    };
    pieces.push(dword(if o.kind == OT_STATIC {
        OT_STATIC
    } else {
        PICTURE_FORMAT
    }));
    text(&mut pieces, PICTURE_NAME);
    pieces.push(dword(p.width as u32));
    pieces.push(dword(p.height.wrapping_neg() as u32));
    pieces.push(dword(8 + p.bits.len() as u32));
    let mut header = Vec::with_capacity(8);
    header.extend((p.mode as u16).to_le_bytes());
    header.extend((p.width as u16).to_le_bytes());
    header.extend((p.height as u16).to_le_bytes());
    header.extend(0u16.to_le_bytes());
    pieces.push(header);
    pieces.push(p.bits.clone());
    pieces
}

/// OleQuerySize(object, size): the size of its stream.
fn query_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(o) = object(cpu, args[0]).cloned() else {
        return Some(OLE_ERROR_OBJECT);
    };
    let size: usize = stream_pieces(&o).iter().map(Vec::len).sum();
    Some(if write(cpu, args[1], size as u32) {
        OLE_OK
    } else {
        OLE_ERROR_ADDRESS
    })
}

/// OleSaveToStream(object, stream): writes the stream through its Put.
fn save_to_stream(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if object(cpu, args[0]).is_none() {
        return Some(OLE_ERROR_OBJECT);
    }
    if ole1::method(cpu, args[1], 4) == 0 {
        return Some(OLE_ERROR_STREAM);
    }
    task::start(cpu, task::OLECLI, vec![OP_SAVE, args[0], args[1], 0, 0], 0)
}

/// OleLoadFromStream(stream, protocol, client, document, name, object):
/// an object of what the stream holds, read through its Get. It isn't
/// open, and its release method is OLE_NONE.
fn load_from_stream(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[stream, protocol, client, doc, name, out] = args else {
        return Some(OLE_ERROR_GENERIC);
    };
    let protocol = string_at(cpu, protocol).unwrap_or_default();
    if !protocol.eq_ignore_ascii_case(PROTOCOL) && !protocol.eq_ignore_ascii_case("Static") {
        return Some(OLE_ERROR_PROTOCOL);
    }
    if ole1::method(cpu, stream, 0) == 0 {
        return Some(OLE_ERROR_STREAM);
    }
    let handle = match new_object(cpu, client, doc, name, out) {
        Ok(h) => h,
        Err(e) => return Some(e),
    };
    task::start(
        cpu,
        task::OLECLI,
        vec![OP_LOAD, handle, stream, 0, 0, 0, out],
        0,
    )
}

/// OleSrvrWndProc and OleDocWndProc(hwnd, message, wParam, lParam): the
/// procedure of the library's windows.
fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    let found = clients(cpu)
        .objects
        .iter()
        .find(|o| o.ours == hwnd || o.ours_document == hwnd)
        .map(|o| (o.handle, o.ours_document == hwnd));
    let Some((handle, on_document)) = found else {
        if msg == WM_DDE_TERMINATE && wp != 0 {
            // A conversation of an object that went.
            return Some(0);
        }
        return user32::defwnd::def_window_proc(cpu, args);
    };
    match msg {
        WM_DDE_ACK => ack(cpu, handle, on_document, wp, lp),
        WM_DDE_DATA if on_document => data(cpu, handle, wp, lp),
        WM_DDE_TERMINATE => terminate(cpu, handle, on_document, wp),
        WM_DDE_DATA => {
            let (block, atom) = ole1::unpack(cpu, msg, lp);
            kernel32::global_free(cpu, block);
            ole1::delete_atom(cpu, atom);
            Some(0)
        }
        _ => user32::defwnd::def_window_proc(cpu, args),
    }
}

/// An ACK: the answer of an INITIATE the library broadcast (sent while
/// the object's work is at that INITIATE), or of the message the work
/// waits for.
fn ack(cpu: &mut Cpu, handle: u32, on_document: bool, from: u32, lp: u32) -> Option<u32> {
    let Some(o) = object(cpu, handle) else {
        return Some(0);
    };
    let front = o.queue.first().map(|a| a.kind);
    let initiate = if on_document {
        A_INIT_DOCUMENT
    } else {
        A_INIT_SYSTEM
    };
    if front == Some(initiate) && o.waiting == 0 {
        let ours = if on_document { o.ours_document } else { o.ours };
        let theirs = if on_document {
            &mut o.server_document
        } else {
            &mut o.server
        };
        let second = *theirs != 0 && *theirs != from;
        if *theirs == 0 {
            *theirs = from;
        }
        ole1::delete_atom(cpu, lp & 0xFFFF);
        ole1::delete_atom(cpu, lp >> 16);
        if second {
            // Another server answered too: its conversation ends at once.
            ole1::post(cpu, from, WM_DDE_TERMINATE, ours, 0);
        }
        return Some(0);
    }
    let waiting = o.waiting;
    let Some(kind) = front.filter(|_| waiting != 0) else {
        return Some(0);
    };
    let (status, value) = ole1::unpack(cpu, WM_DDE_ACK, lp);
    match kind {
        A_EXECUTE | A_EXECUTE_SYSTEM => {
            kernel32::global_free(cpu, if value != 0 { value } else { waiting });
        }
        _ => {
            ole1::delete_atom(cpu, value);
            if status & ACK_DONE == 0 {
                kernel32::global_free(cpu, waiting);
            }
        }
    }
    let Some(o) = object(cpu, handle) else {
        return Some(0);
    };
    o.waiting = 0;
    let (retry, error) = if status & ACK_DONE != 0 {
        o.queue.remove(0);
        (0, OLE_OK)
    } else if status & ACK_BUSY != 0 {
        (1, OLE_OK)
    } else {
        let error = match kind {
            A_ADVISE => OLE_ERROR_ADVISE_NATIVE,
            A_POKE => OLE_ERROR_POKE_NATIVE,
            _ => OLE_ERROR_COMMAND,
        };
        (0, error)
    };
    let vars = vec![OP_RUN, handle, 0, 0, 0, 0, 0, retry, error];
    task::start(cpu, task::OLECLI, vars, 0)
}

/// WM_DDE_DATA of the document's conversation: the object keeps it, and
/// its CallBack hears of it.
fn data(cpu: &mut Cpu, handle: u32, from: u32, lp: u32) -> Option<u32> {
    let (block, atom) = ole1::unpack(cpu, WM_DDE_DATA, lp);
    let item = ole1::atom_name(cpu, atom);
    let bytes = ole1::block_bytes(cpu, block).unwrap_or_default();
    let word = |i: usize| {
        bytes
            .get(i..i + 2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    };
    let (flags, format) = (word(0), word(2) as u32);
    let value = bytes.get(4..).unwrap_or_default().to_vec();
    let native = native_format(cpu);
    let mut picture = None;
    if format == CF_METAFILEPICT && value.len() >= 4 {
        let at = u32::from_le_bytes(value[..4].try_into().unwrap());
        picture = Picture::of(cpu, at);
        free_picture_block(cpu, at);
    }
    let Some(o) = object(cpu, handle) else {
        return Some(0);
    };
    let ours = o.ours_document;
    if format == native {
        o.native = Some(value);
    } else if picture.is_some() {
        o.picture = picture;
    }
    let last = if picture_format(o) != 0 {
        picture_format(o)
    } else {
        native
    };
    if flags & DDE_ACK_REQ != 0 {
        ole1::post_ack(cpu, from, ours, ACK_DONE, atom);
    } else {
        ole1::delete_atom(cpu, atom);
    }
    if flags & DDE_RELEASE != 0 {
        kernel32::global_free(cpu, block);
    }
    let codes = match ole1::split_item(&item).1 {
        Event::Save if format == last => vec![OLE_SAVED],
        Event::Close if format == last => vec![OLE_CHANGED, OLE_CLOSED],
        Event::Change if format == last => vec![OLE_CHANGED],
        _ => Vec::new(),
    };
    notify(cpu, handle, &codes)
}

/// Calls the object's CallBack with each of `codes`.
fn notify(cpu: &mut Cpu, handle: u32, codes: &[u32]) -> Option<u32> {
    if codes.is_empty() {
        return Some(0);
    }
    let mut vars = vec![OP_NOTIFY, handle];
    vars.extend(codes);
    task::start(cpu, task::OLECLI, vars, 0)
}

/// WM_DDE_TERMINATE: the server's end of a conversation, or its answer to
/// the library's. When the server ends the document's, the library ends
/// the server's too.
fn terminate(cpu: &mut Cpu, handle: u32, on_document: bool, from: u32) -> Option<u32> {
    let Some(o) = object(cpu, handle) else {
        return Some(0);
    };
    let (ours, ours_document, server) = (o.ours, o.ours_document, o.server);
    let mut posts = Vec::new();
    if on_document {
        if o.server_document != from {
            return Some(0);
        }
        if !o.ending_document {
            posts.push((from, ours_document));
        }
        o.server_document = 0;
        o.ending_document = false;
        if server != 0 && !o.ending {
            o.ending = true;
            posts.push((server, ours));
        }
    } else {
        if o.server != from {
            return Some(0);
        }
        if !o.ending {
            posts.push((from, ours));
        }
        o.server = 0;
        o.ending = false;
    }
    for (to, from) in posts {
        ole1::post(cpu, to, WM_DDE_TERMINATE, from, 0);
    }
    Some(0)
}

/// Ends the server's conversation of an object that isn't open, without
/// waiting for the answer: for an object that goes.
fn end_server(cpu: &mut Cpu, handle: u32) {
    let Some(o) = object(cpu, handle) else {
        return;
    };
    if o.server != 0 && !o.ending {
        o.ending = true;
        let (to, from) = (o.server, o.ours);
        ole1::post(cpu, to, WM_DDE_TERMINATE, from, 0);
    }
}

// The task's operations (variable 0).
const OP_RUN: u32 = 1;
const OP_NOTIFY: u32 = 2;
const OP_SAVE: u32 = 3;
const OP_LOAD: u32 = 4;

/// The task of the library's functions and windows: variable 0 the
/// operation, 1 the object.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        OP_RUN => run_step(cpu, t, value),
        OP_NOTIFY => notify_step(cpu, t),
        OP_SAVE => save_step(cpu, t, value),
        OP_LOAD => load_step(cpu, t, value),
        _ => Next::Done(0),
    }
}

// OP_RUN: 2 the value the function gives, 3 the INITIATEs left after
// the server was started, 4 an INITIATE's lParam, 5 whether the
// function hasn't waited yet, 6 whether it made the object, 7 whether
// to ask the CallBack about a busy server first, 8 an error to end with
// at once, 9 the server's command line.
const R_NEXT: u16 = 0;
const R_SYSTEM_SENT: u16 = 1;
const R_LAUNCHED: u16 = 2;
const R_DOCUMENT_SENT: u16 = 3;
const R_END: u16 = 4;
const R_RETRY: u16 = 5;
const R_ASKED: u16 = 6;

/// The INITIATEs after the server was started, 50 ms apart: our own
/// choice, about 10 seconds.
const INITIATES: u32 = 200;

fn run_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let handle = t.var(1);
    loop {
        if object(cpu, handle).is_none() {
            return Next::Done(t.var(2));
        }
        match t.step {
            R_NEXT => {
                if t.var(8) != 0 {
                    let error = t.var(8);
                    t.set(8, 0);
                    return fail(cpu, t, error);
                }
                if t.var(7) != 0 {
                    t.set(7, 0);
                    let client = object(cpu, handle).map_or(0, |o| o.client);
                    let target = ole1::method(cpu, client, 0);
                    return Next::call(target, &[client, OLE_QUERY_RETRY, handle], R_ASKED);
                }
                return run_action(cpu, t);
            }
            R_ASKED => {
                if value == 0 {
                    return fail(cpu, t, OLE_BUSY);
                }
                t.step = R_NEXT;
            }
            R_SYSTEM_SENT => {
                let lp = t.var(4);
                ole1::delete_atom(cpu, lp & 0xFFFF);
                ole1::delete_atom(cpu, lp >> 16);
                let o = object(cpu, handle).unwrap().clone();
                if o.server != 0 {
                    object(cpu, handle).unwrap().queue.remove(0);
                    t.step = R_NEXT;
                    continue;
                }
                if t.var(9) == 0 && t.var(3) == 0 {
                    // Nobody answered: start the server.
                    let key = format!("{}\\protocol\\{PROTOCOL}\\server", o.class);
                    let hkcr = registry::HKEY_CLASSES_ROOT;
                    let Some(server) = registry::string_value(cpu, hkcr, &key, "") else {
                        return fail(cpu, t, OLE_ERROR_LAUNCH);
                    };
                    let line = ole1::text_in(cpu, &format!("{server} -Embedding "));
                    t.set(9, line);
                    let win_exec = kernel32::address_of(cpu, "WinExec");
                    return Next::call(win_exec, &[line, 1], R_LAUNCHED);
                }
                if t.var(3) == 0 {
                    return fail(cpu, t, OLE_ERROR_LAUNCH);
                }
                t.set(3, t.var(3) - 1);
                let sleep = kernel32::address_of(cpu, "Sleep");
                return Next::call(sleep, &[50], R_RETRY);
            }
            R_LAUNCHED => {
                ole1::free_fixed(cpu, t.var(9));
                t.set(9, 1);
                if value <= 31 {
                    return fail(cpu, t, OLE_ERROR_LAUNCH);
                }
                t.set(3, INITIATES);
                t.step = R_NEXT;
            }
            R_RETRY => t.step = R_NEXT,
            R_DOCUMENT_SENT => {
                let lp = t.var(4);
                ole1::delete_atom(cpu, lp & 0xFFFF);
                ole1::delete_atom(cpu, lp >> 16);
                let o = object(cpu, handle).unwrap();
                if o.server_document == 0 {
                    return fail(cpu, t, OLE_ERROR_COMM);
                }
                o.queue.remove(0);
                t.step = R_NEXT;
            }
            _ => {
                let freeing = object(cpu, handle).is_some_and(|o| o.freeing && !o.busy);
                if freeing {
                    free_object(cpu, handle);
                }
                return Next::Done(t.var(2));
            }
        }
    }
}

/// The object's work stops with `error`. Before the function waited it
/// gives the error, and a new object goes; after, the CallBack gets
/// OLE_RELEASE.
fn fail(cpu: &mut Cpu, t: &mut Task, error: u32) -> Next {
    let handle = t.var(1);
    let Some(o) = object(cpu, handle) else {
        return Next::Done(error);
    };
    o.queue.clear();
    o.busy = false;
    o.error = error;
    o.waiting = 0;
    if t.var(5) != 0 {
        if t.var(6) != 0 {
            end_server(cpu, handle);
            free_object(cpu, handle);
        }
        return Next::Done(error);
    }
    let client = o.client;
    let target = ole1::method(cpu, client, 0);
    Next::call(target, &[client, OLE_RELEASE, handle], R_END)
}

/// Runs the object's next action: those that post a message wait for its
/// ACK, and the function returns.
fn run_action(cpu: &mut Cpu, t: &mut Task) -> Next {
    let handle = t.var(1);
    let o = object(cpu, handle).unwrap().clone();
    let Some(a) = o.queue.first().cloned() else {
        return Next::Done(t.var(2));
    };
    match a.kind {
        A_INIT_SYSTEM | A_INIT_DOCUMENT => {
            let system = a.kind == A_INIT_SYSTEM;
            let (class, proc_name) = if system {
                (SERVER_CLASS, "OleSrvrWndProc")
            } else {
                (DOCUMENT_CLASS, "OleDocWndProc")
            };
            let mut ours = if system { o.ours } else { o.ours_document };
            if ours == 0 || user32::user(cpu).window(ours).is_none() {
                ours = ole1::hidden_window(cpu, class, own(cpu, proc_name));
                let o = object(cpu, handle).unwrap();
                if system {
                    o.ours = ours;
                } else {
                    o.ours_document = ours;
                }
            }
            let topic = if system {
                SYSTEM_TOPIC.to_string()
            } else {
                o.topic.clone()
            };
            let lp = ole1::add_atom(cpu, &o.class) | ole1::add_atom(cpu, &topic) << 16;
            t.set(4, lp);
            let send = user32::address_of(cpu, "SendMessageA");
            let step = if system {
                R_SYSTEM_SENT
            } else {
                R_DOCUMENT_SENT
            };
            Next::call(send, &[0xFFFF, WM_DDE_INITIATE, ours, lp], step)
        }
        A_EXECUTE_SYSTEM | A_EXECUTE => {
            let (to, from) = if a.kind == A_EXECUTE {
                (o.server_document, o.ours_document)
            } else {
                (o.server, o.ours)
            };
            let mut bytes = crate::dosstr::to_bytes(&a.text);
            bytes.push(0);
            let block = ole1::block_of(cpu, &bytes);
            if to == 0 || block == 0 || !ole1::post(cpu, to, WM_DDE_EXECUTE, from, block) {
                kernel32::global_free(cpu, block);
                if to == 0 && a.kind == A_EXECUTE {
                    // The document's conversation ended already.
                    object(cpu, handle).unwrap().queue.remove(0);
                    return run_action(cpu, t);
                }
                return fail(cpu, t, OLE_ERROR_COMM);
            }
            wait(cpu, t, block)
        }
        A_ADVISE | A_POKE => {
            let native = native_format(cpu);
            let (message, mut bytes) = if a.kind == A_ADVISE {
                let mut bytes = DDE_ACK_REQ.to_le_bytes().to_vec();
                bytes.extend((a.format as u16).to_le_bytes());
                (WM_DDE_ADVISE, bytes)
            } else {
                let mut bytes = DDE_RELEASE.to_le_bytes().to_vec();
                bytes.extend((native as u16).to_le_bytes());
                (WM_DDE_POKE, bytes)
            };
            if a.kind == A_POKE {
                bytes.extend(o.native.clone().unwrap_or_default());
            }
            let block = ole1::block_of(cpu, &bytes);
            let atom = ole1::add_atom(cpu, &a.text);
            let lp = user32::ddelparam::pack(cpu, message, block, atom);
            if block == 0 || !ole1::post(cpu, o.server_document, message, o.ours_document, lp) {
                kernel32::global_free(cpu, block);
                ole1::delete_atom(cpu, atom);
                return fail(cpu, t, OLE_ERROR_COMM);
            }
            wait(cpu, t, block)
        }
        A_TERMINATE => {
            let o = object(cpu, handle).unwrap();
            o.queue.remove(0);
            let mut posts = Vec::new();
            if o.server_document != 0 && !o.ending_document {
                o.ending_document = true;
                posts.push((o.server_document, o.ours_document));
            }
            if o.server != 0 && !o.ending {
                o.ending = true;
                posts.push((o.server, o.ours));
            }
            for (to, from) in posts {
                ole1::post(cpu, to, WM_DDE_TERMINATE, from, 0);
            }
            run_action(cpu, t)
        }
        _ => {
            let o = object(cpu, handle).unwrap();
            o.queue.remove(0);
            o.busy = false;
            o.method = a.format;
            o.error = OLE_OK;
            let client = o.client;
            let target = ole1::method(cpu, client, 0);
            Next::call(target, &[client, OLE_RELEASE, handle], R_END)
        }
    }
}

/// The object waits for the ACK of the message with `block`.
fn wait(cpu: &mut Cpu, t: &mut Task, block: u32) -> Next {
    if let Some(o) = object(cpu, t.var(1)) {
        o.waiting = block;
    }
    Next::Done(t.var(2))
}

// OP_NOTIFY: 2 on the codes left.
fn notify_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let handle = t.var(1);
    if t.vars.len() <= 2 {
        return Next::Done(0);
    }
    let code = t.vars.remove(2);
    let Some(client) = object(cpu, handle).map(|o| o.client) else {
        return Next::Done(0);
    };
    let target = ole1::method(cpu, client, 0);
    Next::call(target, &[client, code, handle], 1)
}

// OP_SAVE: 2 the stream, 3 the piece at hand, 4 the buffer it is in.
fn save_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let Some(o) = object(cpu, t.var(1)).cloned() else {
        return Next::Done(OLE_ERROR_OBJECT);
    };
    let pieces = stream_pieces(&o);
    if t.step == 1 {
        ole1::free_fixed(cpu, t.var(4));
        t.set(4, 0);
        let size = pieces.get(t.var(3) as usize).map_or(0, Vec::len) as u32;
        if value != size {
            return Next::Done(OLE_ERROR_STREAM);
        }
        t.set(3, t.var(3) + 1);
    }
    let Some(piece) = pieces.get(t.var(3) as usize) else {
        return Next::Done(OLE_OK);
    };
    let buffer = ole1::bytes_in(cpu, piece);
    if buffer == 0 {
        return Next::Done(OLE_ERROR_MEMORY);
    }
    t.set(4, buffer);
    let stream = t.var(2);
    let put = ole1::method(cpu, stream, 4);
    Next::call(put, &[stream, buffer, piece.len() as u32], 1)
}

// OP_LOAD: 2 the stream, 3 the field at hand, 4 the buffer, 5 the size
// of the field read next (a text's or data's), 6 where the object goes,
// 7 the picture's width, 8 its height.
const L_VERSION: u32 = 0;
const L_FORMAT: u32 = 1;
const L_CLASS_SIZE: u32 = 2;
const L_CLASS: u32 = 3;
const L_TOPIC_SIZE: u32 = 4;
const L_TOPIC: u32 = 5;
const L_ITEM_SIZE: u32 = 6;
const L_ITEM: u32 = 7;
const L_NATIVE_SIZE: u32 = 8;
const L_NATIVE: u32 = 9;
const L_PICTURE_VERSION: u32 = 10;
const L_PICTURE_FORMAT: u32 = 11;
const L_NAME_SIZE: u32 = 12;
const L_NAME: u32 = 13;
const L_WIDTH: u32 = 14;
const L_HEIGHT: u32 = 15;
const L_DATA_SIZE: u32 = 16;
const L_DATA: u32 = 17;
const L_END: u32 = 18;

/// The largest piece a stream may give: our own limit.
const MAX_PIECE: u32 = 64 << 20;

fn load_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let handle = t.var(1);
    loop {
        let field = t.var(3);
        let size = match field {
            L_CLASS | L_TOPIC | L_ITEM | L_NATIVE | L_NAME | L_DATA => t.var(5),
            L_END => {
                if let Some(o) = object(cpu, handle) {
                    o.method = 0;
                }
                return Next::Done(OLE_OK);
            }
            _ => 4,
        };
        if t.step == 1 {
            // The Get of this field returned.
            t.step = 0;
            let buffer = t.var(4);
            t.set(4, 0);
            let mut bytes = vec![0u8; size as usize];
            if value == size {
                cpu.bus.guest_read_bytes(buffer, &mut bytes);
            }
            ole1::free_fixed(cpu, buffer);
            if value != size {
                return load_fail(cpu, t, OLE_ERROR_STREAM);
            }
            if let Err(e) = load_field(cpu, t, field, &bytes) {
                return load_fail(cpu, t, e);
            }
            continue;
        }
        if size == 0 {
            if let Err(e) = load_field(cpu, t, field, &[]) {
                return load_fail(cpu, t, e);
            }
            continue;
        }
        if size > MAX_PIECE {
            return load_fail(cpu, t, OLE_ERROR_STREAM);
        }
        let buffer = kernel32::global_alloc(cpu, 0, size);
        if buffer == 0 {
            return load_fail(cpu, t, OLE_ERROR_MEMORY);
        }
        t.set(4, buffer);
        let stream = t.var(2);
        let get = ole1::method(cpu, stream, 0);
        return Next::call(get, &[stream, buffer, size], 1);
    }
}

fn load_fail(cpu: &mut Cpu, t: &mut Task, error: u32) -> Next {
    let handle = t.var(1);
    free_object(cpu, handle);
    write(cpu, t.var(6), 0);
    Next::Done(error)
}

/// Takes in the field `field` of a stream, and moves on to the next.
fn load_field(cpu: &mut Cpu, t: &mut Task, field: u32, bytes: &[u8]) -> Result<(), u32> {
    let handle = t.var(1);
    let dword = || {
        bytes
            .get(..4)
            .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    let text = || {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        crate::dosstr::from_bytes(&bytes[..end])
    };
    let o = object(cpu, handle).ok_or(OLE_ERROR_OBJECT)?;
    let next = match field {
        L_VERSION | L_PICTURE_VERSION => field + 1,
        L_FORMAT => match dword() {
            OT_EMBEDDED => {
                o.kind = OT_EMBEDDED;
                L_CLASS_SIZE
            }
            OT_STATIC => {
                o.kind = OT_STATIC;
                L_NAME_SIZE
            }
            _ => return Err(OLE_ERROR_STREAM),
        },
        L_CLASS_SIZE | L_TOPIC_SIZE | L_ITEM_SIZE | L_NATIVE_SIZE | L_NAME_SIZE | L_DATA_SIZE => {
            t.set(5, dword());
            field + 1
        }
        L_CLASS => {
            o.class = text();
            L_TOPIC_SIZE
        }
        L_TOPIC => {
            o.topic = text();
            L_ITEM_SIZE
        }
        L_ITEM => {
            o.item = text();
            L_NATIVE_SIZE
        }
        L_NATIVE => {
            o.native = Some(bytes.to_vec());
            L_PICTURE_VERSION
        }
        L_PICTURE_FORMAT => match dword() {
            0 => L_END,
            _ => L_NAME_SIZE,
        },
        L_NAME => {
            if !text().eq_ignore_ascii_case(PICTURE_NAME) {
                return Err(OLE_ERROR_STREAM);
            }
            L_WIDTH
        }
        L_WIDTH => {
            t.set(7, dword());
            L_HEIGHT
        }
        L_HEIGHT => {
            t.set(8, dword());
            L_DATA_SIZE
        }
        _ => {
            // The 16-bit METAFILEPICT, then the metafile.
            if bytes.len() < 8 {
                return Err(OLE_ERROR_STREAM);
            }
            let word = |i: usize| i16::from_le_bytes([bytes[i], bytes[i + 1]]);
            o.picture = Some(Picture {
                mode: word(0) as u16 as u32,
                width: word(2) as i32,
                height: word(4) as i32,
                bits: bytes[8..].to_vec(),
            });
            o.render = OLERENDER_DRAW;
            L_END
        }
    };
    t.set(3, next);
    Ok(())
}
