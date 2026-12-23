//! OLESVR.DLL, the OLE 1 server library, for 16-bit programs: a program
//! registers itself as the server of a class and its open documents. The
//! Pythonizer of Monty Python's Complete Waste of Time does as it
//! starts, and QuickTime 2.1.2's 16-bit QTOLE.DLL imports from it
//! (#2506).
//!
//! The servers and documents are kept as OLESVR32's are
//! (win32/olesvr32.rs), and as there no client can reach them yet, so a
//! program that brings its own OLESVR.DLL gets that one
//! (`module::find_or_load`). The results are the ones
//! fixtures/probe-win16-olesvr shows on Windows 98 SE. They are
//! OLESVR32's, but for the registry entry a class needs. A revoked
//! server's handle, which wasn't tried there, gives OLE_ERROR_HANDLE, as
//! OLESVR32's does here.
//!
//! Windows' library also exports its window procedures and helpers
//! (ordinals 21 to 32), which programs don't import.

use super::builtin::{Def, missing, rust};
use super::thunk;
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::olesvr32::{
    OLE_ERROR_ADDRESS, OLE_ERROR_CLASS, OLE_ERROR_HANDLE, OLE_OK, RELEASE, Servers,
};
use crate::win32::registry;

/// The W32 section's version that saves the servers.
pub const OLESVR16_SAVED: u16 = 226;

pub static MODULE: Def = Def {
    name: "OLESVR",
    file: "OLESVR.DLL",
    apis: &[
        rust("WEP", 1, "w", wep),
        rust("OLEREGISTERSERVER", 2, "pSpww", register_server),
        rust("OLEREVOKESERVER", 3, "l", revoke_server),
        rust("OLEBLOCKSERVER", 4, "l", block_server),
        rust("OLEUNBLOCKSERVER", 5, "lp", unblock_server),
        rust("OLEREGISTERSERVERDOC", 6, "lpSp", register_server_doc),
        rust("OLEREVOKESERVERDOC", 7, "l", revoke_server_doc),
        rust("OLERENAMESERVERDOC", 8, "lp", rename_server_doc),
        rust("OLEREVERTSERVERDOC", 9, "l", document_ok),
        rust("OLESAVEDSERVERDOC", 10, "l", document_ok),
        missing("OLEREVOKEOBJECT", 11),
        rust("OLEQUERYSERVERVERSION", 12, "", query_server_version),
    ],
    library: true,
};

/// What a class needs under its key in HKEY_CLASSES_ROOT: the command
/// line of its server.
const SERVER_KEY: &str = "protocol\\StdFileEditing\\server";

fn servers(cpu: &mut Cpu) -> &mut Servers {
    &mut cpu.bus.win32.win16.olesvr
}

/// The library is unloaded: its servers go with it, without a call.
pub(super) fn unload(cpu: &mut Cpu) {
    *servers(cpu) = Servers::default();
}

/// WEP(type): the DLL's exit procedure, which has nothing to do: TRUE.
fn wep(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// OleQueryServerVersion(): 1001h.
fn query_server_version(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x1001)
}

/// OleRegisterServer(class, server, handle, instance, use): registers the
/// program's OLESERVER `server` for `class` and writes its handle. A class
/// without its server's command line in the registry gives
/// OLE_ERROR_CLASS and leaves the handle alone: OLESVR32 takes any class
/// that has a key.
fn register_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (class, server, at) = (super::string(cpu, args[0]), args[1], args[2]);
    let path = format!("{}\\{}", class, SERVER_KEY);
    let command = registry::string_value(cpu, registry::HKEY_CLASSES_ROOT, &path, "");
    if class.is_empty() || command.is_none_or(|c| c.is_empty()) {
        return Some(OLE_ERROR_CLASS);
    }
    let handle = servers(cpu).next();
    if server == 0 || !write(cpu, at, &handle.to_le_bytes()) {
        return Some(OLE_ERROR_ADDRESS);
    }
    servers(cpu).add_server(class, server);
    Some(OLE_OK)
}

/// Writes `bytes` at the program's `at`: false if they can't be written.
fn write(cpu: &mut Cpu, at: u32, bytes: &[u8]) -> bool {
    at != 0 && super::poke(cpu, at, bytes)
}

/// OleBlockServer(server): requests from clients wait until the server
/// unblocks.
fn block_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(servers(cpu).block(args[0]))
}

/// OleUnblockServer(server, request): unblocks the server and writes
/// whether more requests wait: FALSE, as none can.
fn unblock_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !servers(cpu).has_server(args[0]) {
        return Some(OLE_ERROR_HANDLE);
    }
    if !write(cpu, args[1], &[0, 0]) {
        return Some(OLE_ERROR_ADDRESS);
    }
    servers(cpu).unblock(args[0]);
    Some(OLE_OK)
}

/// OleRegisterServerDoc(server, name, document, handle): registers the
/// program's OLESERVERDOC `document` as an open document of `server`, and
/// writes its handle.
fn register_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (server, name, document, at) = (args[0], args[1], args[2], args[3]);
    if !servers(cpu).has_server(server) {
        return Some(OLE_ERROR_HANDLE);
    }
    let handle = servers(cpu).next();
    if name == 0 || document == 0 || !write(cpu, at, &handle.to_le_bytes()) {
        return Some(OLE_ERROR_ADDRESS);
    }
    let name = super::string(cpu, name);
    servers(cpu).add_document(server, name, document);
    Some(OLE_OK)
}

/// OleRenameServerDoc(document, name): the document's new name.
fn rename_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !servers(cpu).has_document(args[0]) {
        return Some(OLE_ERROR_HANDLE);
    }
    if args[1] == 0 {
        return Some(OLE_ERROR_ADDRESS);
    }
    let name = super::string(cpu, args[1]);
    servers(cpu).rename(args[0], name);
    Some(OLE_OK)
}

/// OleSavedServerDoc and OleRevertServerDoc(document): there is no client
/// to tell.
fn document_ok(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if servers(cpu).has_document(args[0]) {
        OLE_OK
    } else {
        OLE_ERROR_HANDLE
    })
}

/// OleRevokeServerDoc(document): the document goes, and the library
/// calls its Release and then its server's before it returns OLE_OK.
fn revoke_server_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let objects = servers(cpu).remove_document(args[0]);
    release(cpu, objects)
}

/// OleRevokeServer(server): the server goes, with its documents. The
/// library calls each document's Release, then the server's, before it
/// returns OLE_OK, whatever they return.
fn revoke_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let objects = servers(cpu).remove_server(args[0]);
    release(cpu, objects)
}

fn release(cpu: &mut Cpu, objects: Option<Vec<u32>>) -> Option<u32> {
    let Some(objects) = objects else {
        return Some(OLE_ERROR_HANDLE);
    };
    let mut resume = Context::of(cpu);
    then_released(cpu, 0, &objects, &mut resume)
}

/// Calls the Release of the first of `objects`, 16:16 pointers, with the
/// others for when it returns (and this then again), and gives OLE_OK
/// when none is left. An object without a Release is passed over, where
/// Windows would fault.
pub(super) fn then_released(
    cpu: &mut Cpu,
    _: u32,
    objects: &[u32],
    ctx: &mut Context,
) -> Option<u32> {
    for (i, &object) in objects.iter().enumerate() {
        let table = super::read_32(cpu, super::linear(cpu, object));
        let table = super::linear(cpu, table);
        if table == 0 {
            continue;
        }
        let target = super::read_32(cpu, table + RELEASE);
        if target == 0 {
            continue;
        }
        let args = [(object >> 16) as u16, object as u16];
        let rest = objects[i + 1..].to_vec();
        thunk::call16(cpu, target, &args, 0, *ctx, thunk::THEN_OLESVR, rest);
        return None;
    }
    Some(OLE_OK)
}
