//! OLESVR32.DLL, the OLE 1 server library: a program registers itself as
//! the server of a class and its open documents, and clients reach them
//! through DDE. QuickTime 2.1's QTOLE32.DLL, which its 32-bit movie
//! player loads, registers a server as it starts (#2430).
//!
//! This part has what a server does on its own: registering, blocking and
//! unblocking, and revoking, with the Release callbacks revoking makes.
//! The results are the ones a probe of ours measured on Windows 98 SE
//! (tests/win32/win32_olesvr_tests.rs lists them); the rest follows the
//! Windows 3.1 Programmer's Reference. No client can reach a server yet:
//! the DDE side comes next, with OLECLI32's client side (#2643). So a
//! request never waits while the server is blocked, and OleUnblockServer
//! always writes FALSE to its flag. OleRevokeObject, which cuts a
//! client's link to an object, isn't written.
//!
//! The handles are numbers of the process's own: Windows gives pointers,
//! and faults on one that isn't a handle, where these functions give
//! OLE_ERROR_HANDLE.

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
    stdcall("OleSavedServerDoc", 10, 1, document_ok),
    stdcall("OleRevokeObject", 11, 1, revoke_object),
    stdcall("OleQueryServerVersion", 12, 0, query_server_version),
];

super::not_written_handlers! {
    DLL.name;
    revoke_object: "OleRevokeObject" => OLE_ERROR_GENERIC,
}

pub(crate) const OLE_OK: u32 = 0;
pub(crate) const OLE_ERROR_HANDLE: u32 = 18;
const OLE_ERROR_GENERIC: u32 = 19;
pub(crate) const OLE_ERROR_CLASS: u32 = 20;
pub(crate) const OLE_ERROR_ADDRESS: u32 = 16;
const OLE_ERROR_SERVER_BLOCKED: u32 = 47;

/// The place of Release in a server's and a document's table of
/// callbacks (OLESERVERVTBL and OLESERVERDOCVTBL): the sixth in both.
pub(crate) const RELEASE: u32 = 5 * 4;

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

/// A process's servers and documents, and the last handle it gave. The
/// 16-bit OLESVR keeps a list of its own (win16/olesvr.rs).
#[derive(Clone, Debug, Default)]
pub struct Servers {
    servers: Vec<Server>,
    documents: Vec<Document>,
    last: u32,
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
    last
});

impl Servers {
    /// The handle the next server or document gets.
    pub(crate) fn next(&self) -> u32 {
        self.last + 1
    }

    /// Registers the program's OLESERVER `object` for `class`, with the
    /// handle `next` gives.
    pub(crate) fn add_server(&mut self, class: String, object: u32) {
        self.last += 1;
        self.servers.push(Server {
            handle: self.last,
            object,
            class,
            blocked: false,
        });
    }

    /// Registers the program's OLESERVERDOC `object` as the document
    /// `name` of `server`, with the handle `next` gives.
    pub(crate) fn add_document(&mut self, server: u32, name: String, object: u32) {
        self.last += 1;
        self.documents.push(Document {
            handle: self.last,
            server,
            object,
            name,
        });
    }

    pub(crate) fn has_server(&mut self, handle: u32) -> bool {
        self.server(handle).is_some()
    }

    pub(crate) fn has_document(&mut self, handle: u32) -> bool {
        self.document(handle).is_some()
    }

    /// OleBlockServer: a second block gives OLE_ERROR_SERVER_BLOCKED
    /// (measured).
    pub(crate) fn block(&mut self, handle: u32) -> u32 {
        match self.server(handle) {
            None => OLE_ERROR_HANDLE,
            Some(server) if server.blocked => OLE_ERROR_SERVER_BLOCKED,
            Some(server) => {
                server.blocked = true;
                OLE_OK
            }
        }
    }

    pub(crate) fn unblock(&mut self, handle: u32) {
        if let Some(server) = self.server(handle) {
            server.blocked = false;
        }
    }

    pub(crate) fn rename(&mut self, handle: u32, name: String) {
        if let Some(document) = self.document(handle) {
            document.name = name;
        }
    }

    /// The document `handle` goes: the objects whose Release is due, in
    /// turn, the document's and its server's. None without it.
    pub(crate) fn remove_document(&mut self, handle: u32) -> Option<Vec<u32>> {
        let i = self
            .documents
            .iter()
            .position(|d| d.handle == handle && handle != 0)?;
        let document = self.documents.remove(i);
        let server = self
            .servers
            .iter()
            .find(|s| s.handle == document.server)
            .map(|s| s.object);
        let mut objects = vec![document.object];
        objects.extend(server);
        Some(objects)
    }

    /// The server `handle` goes, with its documents: the objects whose
    /// Release is due, in turn, the documents' and the server's. None
    /// without it.
    pub(crate) fn remove_server(&mut self, handle: u32) -> Option<Vec<u32>> {
        let i = self
            .servers
            .iter()
            .position(|s| s.handle == handle && handle != 0)?;
        let server = self.servers.remove(i);
        let mut objects = Vec::new();
        self.documents.retain(|d| {
            let its = d.server == server.handle;
            if its {
                objects.push(d.object);
            }
            !its
        });
        objects.push(server.object);
        Some(objects)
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

/// The program's text at `at`: None if it can't be read.
fn string_at(cpu: &mut Cpu, at: u32) -> Option<String> {
    let bytes = cpu.bus.guest_read_asciiz(at, 0x1_0000);
    if cpu.bus.guest_faulted() {
        cpu.bus.guest_fault = None;
        return None;
    }
    Some(crate::dosstr::from_bytes(&bytes))
}

/// Writes `value` to the program's `at`: false if it can't be written.
fn write(cpu: &mut Cpu, at: u32, value: u32) -> bool {
    if at == 0 || !cpu.bus.guest_probe(at, 4, true) {
        cpu.bus.guest_fault = None;
        return false;
    }
    cpu.bus.guest_write_32(at, value);
    true
}

/// WEP(type): the DLL's exit procedure, which has nothing to do: TRUE.
fn wep(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// OleQueryServerVersion(): 1001h, as Windows 98 SE's gives.
fn query_server_version(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x1001)
}

/// Whether the registry has the command line of a server for `class`,
/// which OleRegisterServer of this library and of the 16-bit one needs
/// (fixtures/probe-win16-olesvr).
pub(crate) fn has_server_key(cpu: &mut Cpu, class: &str) -> bool {
    use super::registry;
    let path = format!("{}\\protocol\\StdFileEditing\\server", class);
    let command = registry::string_value(cpu, registry::HKEY_CLASSES_ROOT, &path, "");
    !class.is_empty() && command.is_some_and(|c| !c.is_empty())
}

/// OleRegisterServer(class, server, handle, instance, use): registers the
/// program's OLESERVER `server` for `class` and writes its handle. A class
/// without a server in the registry (`has_server_key`) gives
/// OLE_ERROR_CLASS and leaves the handle alone. A class may be registered more than once, each time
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
    if !has_server_key(cpu, &class) {
        return Some(OLE_ERROR_CLASS);
    }
    let handle = servers(cpu).next();
    if server == 0 || !write(cpu, at, handle) {
        return Some(OLE_ERROR_ADDRESS);
    }
    servers(cpu).add_server(class, server);
    Some(OLE_OK)
}

/// OleBlockServer(server): requests from clients wait until the server
/// unblocks. A second block gives OLE_ERROR_SERVER_BLOCKED (measured).
fn block_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(servers(cpu).block(args[0]))
}

/// OleUnblockServer(server, request): handles a request that waited while
/// the server was blocked, and writes whether more wait. No request can
/// wait yet (see the module's notes), so it unblocks the server and writes
/// FALSE, as Windows does with none waiting (measured, blocked or not).
/// Handle 0 leaves the flag alone. A flag that can't be written gives
/// OLE_ERROR_ADDRESS and leaves the server as it was.
fn unblock_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).server(args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    if !write(cpu, args[1], 0) {
        return Some(OLE_ERROR_ADDRESS);
    }
    servers(cpu).unblock(args[0]);
    Some(OLE_OK)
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
    let handle = servers(cpu).next();
    if document == 0 || !write(cpu, at, handle) {
        return Some(OLE_ERROR_ADDRESS);
    }
    servers(cpu).add_document(server, name, document);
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
    servers(cpu).rename(args[0], name);
    Some(OLE_OK)
}

/// OleSavedServerDoc and OleRevertServerDoc(document): tell the
/// document's clients that it was saved or went back to its saved state.
/// With no client, there is no one to tell: OLE_OK (measured).
fn document_ok(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if servers(cpu).document(args[0]).is_none() {
        return Some(OLE_ERROR_HANDLE);
    }
    Some(OLE_OK)
}

/// OleRevokeServerDoc(document): the document goes, and the library
/// calls its Release and then its server's, before it returns OLE_OK
/// (measured, with the server still registered).
fn revoke_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(objects) = servers(cpu).remove_document(args[0]) else {
        return Some(OLE_ERROR_HANDLE);
    };
    release(cpu, objects)
}

/// OleRevokeServer(server): the server goes, with its documents. The
/// library calls each document's Release, then the server's, before it
/// returns OLE_OK (measured).
fn revoke_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(objects) = servers(cpu).remove_server(args[0]) else {
        return Some(OLE_ERROR_HANDLE);
    };
    release(cpu, objects)
}

/// Calls the Release of each of `objects` in turn (a server's or a
/// document's: the place in their tables is the same), then returns
/// OLE_OK: no value now (None) while they run.
fn release(cpu: &mut Cpu, objects: Vec<u32>) -> Option<u32> {
    let resume = call::here(cpu);
    if call_next(cpu, resume, objects) {
        None
    } else {
        Some(OLE_OK)
    }
}

/// Calls the Release of the first of `objects`, and keeps the others for
/// when it returns: false when none is left to call. An object whose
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
