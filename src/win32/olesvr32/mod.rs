//! OLESVR32.DLL, the OLE 1 server library: a program registers itself as
//! the server of a class and its open documents, and clients reach them
//! through DDE. QuickTime 2.1's QTOLE32.DLL, which its 32-bit movie
//! player loads, registers a server as it starts (#2430).
//!
//! This file has what a server does on its own: registering, blocking
//! and unblocking, and revoking, with the Release callbacks revoking
//! makes. The results are the ones a probe of ours measured on Windows 98
//! SE (tests/win32/win32_olesvr_tests.rs lists them); the rest follows
//! the Windows 3.1 Programmer's Reference. `dde` has the conversation
//! with the clients, which OLECLI32 starts (#2643). OleRevokeObject,
//! which cuts a client's link to an object, isn't written.
//!
//! The handles are numbers of the process's own: Windows gives pointers,
//! and faults on one that isn't a handle, where these functions give
//! OLE_ERROR_HANDLE.

mod dde;

use super::call::{self, Call};
use super::stubs::{Api, Conv, Dll, Handler};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "OLESVR32.DLL",
    base: 0xBF48_0000,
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

/// The functions, with the ordinals Windows 98 SE's OLESVR32 gives them
/// (measured: there are no others). Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("WEP", 1, 1, wep),
    stdcall("OleRegisterServer", 2, 5, register_server),
    stdcall("OleRevokeServer", 3, 1, revoke_server),
    stdcall("OleBlockServer", 4, 1, block_server),
    stdcall("OleUnblockServer", 5, 2, unblock_server),
    stdcall("OleRegisterServerDoc", 6, 4, register_server_doc),
    stdcall("OleRevokeServerDoc", 7, 1, revoke_server_doc),
    stdcall("OleRenameServerDoc", 8, 2, rename_server_doc),
    stdcall("OleRevertServerDoc", 9, 1, document_ok),
    stdcall("OleSavedServerDoc", 10, 1, saved_server_doc),
    stdcall("OleRevokeObject", 11, 1, revoke_object),
    stdcall("OleQueryServerVersion", 12, 0, query_server_version),
    // The library's own, which it doesn't export.
    stdcall("SrvrWndProc", 0, 4, dde::server_proc),
    stdcall("DocWndProc", 0, 4, dde::document_proc),
    stdcall("SrvrClientCallBack", 0, 3, dde::client_callback),
];

super::not_written_handlers! {
    DLL.name;
    revoke_object: "OleRevokeObject" => OLE_ERROR_GENERIC,
}

use super::ole1::{
    OLE_ERROR_ADDRESS, OLE_ERROR_CLASS, OLE_ERROR_GENERIC, OLE_ERROR_HANDLE, OLE_OK,
};
const OLE_ERROR_SERVER_BLOCKED: u32 = 47;

pub(in crate::win32) use dde::step;

/// The place of Release in a server's and a document's table of
/// callbacks (OLESERVERVTBL and OLESERVERDOCVTBL): the sixth in both.
const RELEASE: u32 = 5 * 4;

/// The save-state version from which a process keeps its servers
/// (`Process::olesvr`).
pub const SAVED: u16 = 133;

/// A registered server: its handle, the program's OLESERVER, its class,
/// and whether it is blocked.
#[derive(Clone, Debug, Default)]
pub struct Server {
    handle: u32,
    object: u32,
    class: String,
    blocked: bool,
}

/// A registered document: its handle, its server's, the program's
/// OLESERVERDOC, and its name.
#[derive(Clone, Debug, Default)]
pub struct Document {
    handle: u32,
    server: u32,
    object: u32,
    name: String,
}

/// A process's servers and documents, the last handle it gave, and its
/// conversations with clients.
#[derive(Clone, Debug, Default)]
pub struct Servers {
    servers: Vec<Server>,
    documents: Vec<Document>,
    last: u32,
    dde: dde::Saved,
}

crate::state_fields!(Server {
    handle,
    object,
    class,
    blocked
});
crate::state_fields!(Document {
    handle,
    server,
    object,
    name
});
crate::state_fields!(Servers {
    servers,
    documents,
    last,
    dde
});

impl Servers {
    fn handle(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    fn server(&mut self, handle: u32) -> Option<&mut Server> {
        self.servers
            .iter_mut()
            .find(|s| s.handle == handle && handle != 0)
    }

    fn document(&mut self, handle: u32) -> Option<&mut Document> {
        self.documents
            .iter_mut()
            .find(|d| d.handle == handle && handle != 0)
    }
}

fn servers(cpu: &mut Cpu) -> &mut Servers {
    &mut super::process(cpu).olesvr
}

use super::ole1::{string_at, write};

/// WEP(type): the DLL's exit procedure, which has nothing to do: TRUE.
fn wep(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// OleQueryServerVersion(): 1001h, as Windows 98 SE's gives.
fn query_server_version(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x1001)
}

/// OleRegisterServer(class, server, handle, instance, use): registers the
/// program's OLESERVER `server` for `class` and writes its handle. A class
/// with no key under HKEY_CLASSES_ROOT gives OLE_ERROR_CLASS and leaves
/// the handle alone. A class may be registered more than once, each time
/// with a handle of its own, whatever `use` says (measured with
/// OLE_SERVER_MULTI and SINGLE).
fn register_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (class, server, at) = (args[0], args[1], args[2]);
    let Some(class) = (class != 0)
        .then(|| string_at(cpu, class))
        .flatten()
        .filter(|c| !c.is_empty())
    else {
        return Some(OLE_ERROR_CLASS);
    };
    if !super::registry::key_exists(cpu, super::registry::HKEY_CLASSES_ROOT, &class) {
        return Some(OLE_ERROR_CLASS);
    }
    let handle = servers(cpu).last + 1;
    if server == 0 || !write(cpu, at, handle) {
        return Some(OLE_ERROR_ADDRESS);
    }
    let servers = servers(cpu);
    servers.handle();
    servers.servers.push(Server {
        handle,
        object: server,
        class,
        blocked: false,
    });
    dde::server_registered(cpu, handle);
    Some(OLE_OK)
}

/// OleBlockServer(server): requests from clients wait until the server
/// unblocks. A second block gives OLE_ERROR_SERVER_BLOCKED (measured).
fn block_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(server) = servers(cpu).server(args[0]) else {
        return Some(OLE_ERROR_HANDLE);
    };
    if server.blocked {
        return Some(OLE_ERROR_SERVER_BLOCKED);
    }
    server.blocked = true;
    Some(OLE_OK)
}

/// OleUnblockServer(server, request): unblocks the server, hands the
/// first message that waited while it was blocked to its window, and
/// writes whether more wait. The others wait until it is called again.
/// With none waiting it writes FALSE (measured, blocked or not). Handle
/// 0 leaves the flag alone. A flag that can't be written gives
/// OLE_ERROR_ADDRESS and leaves the server as it was.
fn unblock_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).server(args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    if !write(cpu, args[1], 0) {
        return Some(OLE_ERROR_ADDRESS);
    }
    if let Some(server) = servers(cpu).server(args[0]) {
        server.blocked = false;
    }
    match dde::next_held(cpu, args[0]) {
        Some((message, more)) => {
            write(cpu, args[1], u32::from(more));
            dde::replay(cpu, message)
        }
        None => Some(OLE_OK),
    }
}

/// OleRegisterServerDoc(server, name, document, handle): registers the
/// program's OLESERVERDOC `document` as an open document of `server`, and
/// writes its handle. Handle 0 leaves `handle` alone.
fn register_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (server, name, document, at) = (args[0], args[1], args[2], args[3]);
    if servers(cpu).server(server).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    let Some(name) = (name != 0).then(|| string_at(cpu, name)).flatten() else {
        return Some(OLE_ERROR_ADDRESS);
    };
    let handle = servers(cpu).last + 1;
    if document == 0 || !write(cpu, at, handle) {
        return Some(OLE_ERROR_ADDRESS);
    }
    let servers = servers(cpu);
    servers.handle();
    servers.documents.push(Document {
        handle,
        server,
        object: document,
        name,
    });
    dde::document_registered(cpu, server, handle);
    Some(OLE_OK)
}

/// OleRenameServerDoc(document, name): the document's new name, which
/// its clients would be told.
fn rename_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).document(args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    let Some(name) = (args[1] != 0).then(|| string_at(cpu, args[1])).flatten() else {
        return Some(OLE_ERROR_ADDRESS);
    };
    if let Some(document) = servers(cpu).document(args[0]) {
        document.name = name;
    }
    Some(OLE_OK)
}

/// OleSavedServerDoc(document): the data its clients advised on "/Save"
/// goes to them. With no client, there is no one to tell: OLE_OK
/// (measured).
fn saved_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).document(args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    dde::send(cpu, args[0], super::ole1::Event::Save, "", OLE_OK)
}

/// OleRevertServerDoc(document): the document went back to its saved
/// state, which its clients have: OLE_OK (measured with none).
fn document_ok(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).document(args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    Some(OLE_OK)
}

/// OleRevokeServerDoc(document): the document goes. With no client,
/// the library calls its Release and then its server's, once the server
/// has no other document and no conversation, before it returns OLE_OK
/// (measured, with the server still registered). With clients, `dde`
/// ends the conversations first.
fn revoke_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).document(args[0]).is_some() && dde::has_conversation(cpu, args[0]) {
        return dde::revoke(cpu, args[0]);
    }
    let list = servers(cpu);
    let Some(i) = list
        .documents
        .iter()
        .position(|d| d.handle == args[0] && args[0] != 0)
    else {
        return Some(OLE_ERROR_HANDLE);
    };
    let document = list.documents.remove(i);
    let mut objects = dde::objects_gone(cpu, document.handle);
    objects.push((document.object, dde::RELEASE));
    if dde::idle(cpu, document.server)
        && let Some(server) = servers(cpu).server(document.server)
    {
        objects.push((server.object, dde::RELEASE));
    }
    dde::release(cpu, &objects, OLE_OK)
}

/// OleRevokeServer(server): the server goes, with its documents. The
/// library calls each document's Release, then the server's, before it
/// returns OLE_OK (measured).
fn revoke_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let servers = servers(cpu);
    let Some(i) = servers
        .servers
        .iter()
        .position(|s| s.handle == args[0] && args[0] != 0)
    else {
        return Some(OLE_ERROR_HANDLE);
    };
    let server = servers.servers.remove(i);
    let mut documents = Vec::new();
    servers.documents.retain(|d| {
        let its = d.server == server.handle;
        if its {
            documents.push((d.handle, d.object));
        }
        !its
    });
    let mut objects = Vec::new();
    for (handle, object) in documents {
        objects.extend(dde::objects_gone(cpu, handle));
        objects.push((object, dde::RELEASE));
    }
    dde::server_gone(cpu, server.handle);
    objects.push((server.object, dde::RELEASE));
    dde::release(cpu, &objects, OLE_OK)
}

/// Calls the Release of the first of `objects`, and keeps the others for
/// when it returns (for states saved while a revoke ran, before `dde`'s
/// task did this): false when none is left to call. An object whose
/// table or Release can't be read, or is 0, is passed over, where
/// Windows would fault. A thread whose stack isn't there ends the
/// program, as a DLL's entry point's call does (kernel32/module.rs).
fn call_next(cpu: &mut Cpu, resume: (u32, u32), mut objects: Vec<u32>) -> bool {
    while !objects.is_empty() {
        let object = objects.remove(0);
        let table = cpu.bus.guest_read_32(object);
        let target = cpu.bus.guest_read_32(table.wrapping_add(RELEASE));
        if cpu.bus.guest_faulted() || target == 0 {
            cpu.bus.guest_fault = None;
            continue;
        }
        cpu.set_esp(resume.1);
        if !call::call(cpu, target, &[object], call::OLESVR, resume, objects) {
            super::fatal(cpu, "a thread's stack isn't there", None);
        }
        return true;
    }
    false
}

/// A Release that `release` called returned: on to the next, and when
/// none is left the revoking function returns OLE_OK.
pub(in crate::win32) fn released(cpu: &mut Cpu, _: u32, call: Call) {
    if !call_next(cpu, call.resume, call.data) {
        call::finish(cpu, call.resume, OLE_OK);
    }
}
