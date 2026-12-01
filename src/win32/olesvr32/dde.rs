//! OLESVR32's side of OLE 1's DDE conversation (#2643): the windows that
//! answer a client, and the calls of the server program's callbacks
//! that the client's messages lead to. `super::super::ole1` describes
//! the conversation.
//!
//! Each registered server gets a hidden window of the class
//! SrvrWndClass in its thread, which answers WM_DDE_INITIATE for its
//! class and the topic "OLEsystem". Each document gets one of the class
//! DocWndClass, which answers its name as the topic. What Windows 98 SE
//! did with our probe's messages, and so what this does:
//!
//! - StdNewDocument, StdEditDocument and StdOpenDocument call the
//!   server's Create, Edit and Open, and register the document they
//!   give. StdShowItem and StdDoVerbItem call the object's Show(TRUE)
//!   and DoVerb(verb, show, TRUE): Windows 98 SE's OLECLI32 writes FALSE
//!   as the last argument of StdDoVerbItem for a DoVerb that takes the
//!   focus, so FALSE means focus. StdCloseDocument calls the document's
//!   Close and StdExit the server's Exit. Other commands go to the
//!   document's or the server's Execute, with the block.
//! - The first ADVISE, POKE or REQUEST of an item calls the document's
//!   GetObject, with an OLECLIENT of the library's own. Each ADVISE then
//!   calls the object's EnumFormats from 0 until it gives the advised
//!   format.
//! - The ACK of an EXECUTE has 8000h when every call gave OLE_OK, 4000h
//!   when one gave OLE_BUSY, and 0 for another error.
//! - OleSavedServerDoc, and the OLECLIENT's CallBack with OLE_SAVED,
//!   OLE_CLOSED or OLE_CHANGED, call GetData for each format advised on
//!   "/Save", "/Close" or the item, and send it in WM_DDE_DATA with
//!   fRelease.
//! - OleRevokeServerDoc of a document with conversations calls its
//!   objects' Release, posts WM_DDE_TERMINATE to each client and gives
//!   OLE_WAIT_FOR_RELEASE. The document's Release comes once the clients
//!   have answered. A client's TERMINATE of the server's conversation
//!   gets one back, and once the server has no document and no
//!   conversation, its Release is called.
//! - While the server is blocked, the messages its windows take wait,
//!   and OleUnblockServer hands one at a time to its window.
//!
//! Our own choices where nothing was measured: a POKE's ACK is 8000h
//! when SetData gives OLE_OK and 0 otherwise; a client's TERMINATE of a
//! document's conversation that the server didn't revoke ends the
//! conversation and leaves the document; OleRevokeServer posts
//! WM_DDE_TERMINATE on each conversation of the server and its documents
//! before their windows go, and doesn't wait for the answers.

use super::{DLL, Servers, servers};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::ole1::{self, *};
use crate::win32::task::{self, Next, Task};
use crate::win32::{stub_tables, stubs, user32};

/// The save-state version from which a process keeps its conversations
/// (`Servers::dde`).
pub const SAVED: u16 = crate::win32::olecli32::SAVED;

/// The classes of the windows.
const SERVER_CLASS: &str = "SrvrWndClass";
const DOCUMENT_CLASS: &str = "DocWndClass";

/// The places of the callbacks in the tables of an OLESERVER, an
/// OLESERVERDOC and an OLEOBJECT, in bytes.
const SERVER_OPEN: u32 = 0;
const SERVER_CREATE: u32 = 4;
const SERVER_TEMPLATE: u32 = 8;
const SERVER_EDIT: u32 = 12;
const SERVER_EXIT: u32 = 16;
const SERVER_RELEASE: u32 = 20;
const SERVER_EXECUTE: u32 = 24;
const DOC_CLOSE: u32 = 4;
const DOC_GET_OBJECT: u32 = 16;
const DOC_RELEASE: u32 = 20;
const DOC_EXECUTE: u32 = 28;
const OBJECT_RELEASE: u32 = 4;
const OBJECT_SHOW: u32 = 8;
const OBJECT_DO_VERB: u32 = 12;
const OBJECT_GET_DATA: u32 = 16;
const OBJECT_SET_DATA: u32 = 20;
const OBJECT_ENUM_FORMATS: u32 = 32;

/// A window of the library: a server's, or a document's (`document` is
/// not 0).
#[derive(Clone, Debug, Default)]
pub struct Window {
    hwnd: u32,
    server: u32,
    document: u32,
}

/// A conversation: the library's window and the client's.
#[derive(Clone, Debug, Default)]
pub struct Conversation {
    ours: u32,
    client: u32,
    /// The library posted WM_DDE_TERMINATE, and waits for the answer.
    ending: bool,
}

/// An object that a document's GetObject gave, with the OLECLIENT the
/// library gave it.
#[derive(Clone, Debug, Default)]
pub struct Object {
    document: u32,
    item: String,
    object: u32,
    client: u32,
}

/// An advise loop: the client's window, the item as the client named it
/// ("/Save", "item1"), the format, and whether the client asked for an
/// ACK of the data.
#[derive(Clone, Debug, Default)]
pub struct Advise {
    document: u32,
    client: u32,
    item: String,
    format: u32,
    ack: bool,
}

/// A message that waits while its server is blocked.
#[derive(Clone, Debug, Default)]
pub struct Held {
    server: u32,
    message: [u32; 4],
}

/// The process's conversations.
#[derive(Clone, Debug, Default)]
pub struct Dde {
    windows: Vec<Window>,
    conversations: Vec<Conversation>,
    objects: Vec<Object>,
    advises: Vec<Advise>,
    held: Vec<Held>,
    /// The documents revoked while they had conversations, whose
    /// Release waits for the clients' TERMINATE.
    revoked: Vec<u32>,
    /// The window procedure runs the held message it is called with now.
    replaying: bool,
}

crate::state_fields!(Window {
    hwnd,
    server,
    document
});
crate::state_fields!(Conversation {
    ours,
    client,
    ending
});
crate::state_fields!(Object {
    document,
    item,
    object,
    client
});
crate::state_fields!(Advise {
    document,
    client,
    item,
    format,
    ack
});
crate::state_fields!(Held { server, message });
crate::state_fields!(Dde {
    windows,
    conversations,
    objects,
    advises,
    held,
    revoked,
    replaying
});

/// The `Since` of `Servers::dde`.
pub type Saved = Since<SAVED, Dde>;

fn dde(cpu: &mut Cpu) -> &mut Dde {
    &mut servers(cpu).dde
}

/// The address of the library's function `name`.
fn own(cpu: &Cpu, name: &str) -> u32 {
    let dll = stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("OLESVR32 is a built-in DLL");
    let api = super::APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("OLESVR32 has no {name}"));
    stub_tables::address(cpu, dll, api)
}

fn send_message(cpu: &Cpu) -> u32 {
    user32::address_of(cpu, "SendMessageA")
}

/// The server's OLESERVER and class.
fn server_of(cpu: &mut Cpu, handle: u32) -> Option<(u32, String)> {
    servers(cpu)
        .server(handle)
        .map(|s| (s.object, s.class.clone()))
}

/// The document's OLESERVERDOC and server.
fn document_of(cpu: &mut Cpu, handle: u32) -> Option<(u32, u32)> {
    servers(cpu).document(handle).map(|d| (d.object, d.server))
}

/// The object of `item` of the document, if GetObject gave it.
fn object_of(cpu: &mut Cpu, document: u32, item: &str) -> Option<u32> {
    dde(cpu)
        .objects
        .iter()
        .find(|o| o.document == document && o.item.eq_ignore_ascii_case(item))
        .map(|o| o.object)
}

/// The window of the server (`document` 0) or of the document.
fn window_of(cpu: &mut Cpu, server: u32, document: u32) -> u32 {
    dde(cpu)
        .windows
        .iter()
        .find(|w| w.server == server && w.document == document)
        .map_or(0, |w| w.hwnd)
}

/// Makes the server's window, as OleRegisterServer does.
pub fn server_registered(cpu: &mut Cpu, server: u32) {
    let hwnd = ole1::hidden_window(cpu, SERVER_CLASS, own(cpu, "SrvrWndProc"));
    if hwnd != 0 {
        dde(cpu).windows.push(Window {
            hwnd,
            server,
            document: 0,
        });
    }
}

/// Makes the document's window, as OleRegisterServerDoc does.
pub fn document_registered(cpu: &mut Cpu, server: u32, document: u32) {
    let hwnd = ole1::hidden_window(cpu, DOCUMENT_CLASS, own(cpu, "DocWndProc"));
    if hwnd != 0 {
        dde(cpu).windows.push(Window {
            hwnd,
            server,
            document,
        });
    }
}

/// Drops the conversations of `windows`, and posts WM_DDE_TERMINATE to
/// each client the library hasn't posted one to yet, so that it knows its
/// object's document or server went (OleRevokeServer with clients).
fn end_conversations(cpu: &mut Cpu, windows: &[u32]) {
    let mut posts = Vec::new();
    dde(cpu).conversations.retain(|c| {
        let its = windows.contains(&c.ours);
        if its && !c.ending {
            posts.push((c.client, c.ours));
        }
        !its
    });
    for (client, ours) in posts {
        ole1::post(cpu, client, WM_DDE_TERMINATE, ours, 0);
    }
}

/// The document went: its window, objects and advise loops go too, and
/// its clients are told. The OLECLIENTs the library gave its objects are
/// freed.
pub fn document_gone(cpu: &mut Cpu, document: u32) {
    let windows: Vec<u32> = dde(cpu)
        .windows
        .iter()
        .filter(|w| w.document == document && document != 0)
        .map(|w| w.hwnd)
        .collect();
    end_conversations(cpu, &windows);
    let d = dde(cpu);
    d.windows.retain(|w| w.document != document);
    d.advises.retain(|a| a.document != document);
    d.revoked.retain(|&r| r != document);
    let clients: Vec<u32> = d
        .objects
        .iter()
        .filter(|o| o.document == document)
        .map(|o| o.client)
        .collect();
    d.objects.retain(|o| o.document != document);
    for hwnd in windows {
        ole1::destroy_window(cpu, hwnd);
    }
    for client in clients {
        ole1::free_fixed(cpu, client);
    }
}

/// The objects of a document that goes with no conversation, for the
/// calls of their Release: the document's window, objects and loops go.
pub fn objects_gone(cpu: &mut Cpu, document: u32) -> Vec<(u32, u32)> {
    let objects = dde(cpu)
        .objects
        .iter()
        .filter(|o| o.document == document)
        .map(|o| (o.object, OBJECT_RELEASE))
        .collect();
    document_gone(cpu, document);
    objects
}

/// The server went: its window goes, and its held messages, and its
/// clients are told.
pub fn server_gone(cpu: &mut Cpu, server: u32) {
    let windows: Vec<u32> = dde(cpu)
        .windows
        .iter()
        .filter(|w| w.server == server && w.document == 0)
        .map(|w| w.hwnd)
        .collect();
    end_conversations(cpu, &windows);
    let d = dde(cpu);
    d.windows
        .retain(|w| !(w.server == server && w.document == 0));
    d.held.retain(|h| h.server != server);
    for hwnd in windows {
        ole1::destroy_window(cpu, hwnd);
    }
}

/// Whether the document has a conversation.
pub fn has_conversation(cpu: &mut Cpu, document: u32) -> bool {
    let d = dde(cpu);
    d.windows
        .iter()
        .filter(|w| w.document == document)
        .any(|w| d.conversations.iter().any(|c| c.ours == w.hwnd))
}

/// Whether the server has no document and no conversation left: its
/// Release is due.
pub fn idle(cpu: &mut Cpu, server: u32) -> bool {
    let s: &mut Servers = servers(cpu);
    if s.documents.iter().any(|d| d.server == server) || s.server(server).is_none() {
        return false;
    }
    let hwnd = window_of(cpu, server, 0);
    !dde(cpu).conversations.iter().any(|c| c.ours == hwnd)
}

/// The held message to hand to its window next, for OleUnblockServer:
/// it and whether more wait after it.
pub fn next_held(cpu: &mut Cpu, server: u32) -> Option<([u32; 4], bool)> {
    let d = dde(cpu);
    let i = d.held.iter().position(|h| h.server == server)?;
    let held = d.held.remove(i);
    let more = d.held.iter().any(|h| h.server == server);
    Some((held.message, more))
}

// The tasks' operations (variable 0).
const OP_INITIATE: u32 = 1;
const OP_EXECUTE: u32 = 2;
const OP_ADVISE: u32 = 3;
const OP_POKE: u32 = 4;
const OP_REQUEST: u32 = 5;
const OP_SEND: u32 = 6;
const OP_REVOKE: u32 = 7;
const OP_TERMINATE: u32 = 8;
const OP_REPLAY: u32 = 9;
const OP_RELEASE: u32 = 10;

/// Scratch space of a task: where a callback writes what it gives.
const SCRATCH: u32 = 16;

/// SrvrWndProc(hwnd, message, wParam, lParam): the server window's
/// procedure.
pub fn server_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    window_proc(cpu, args)
}

/// DocWndProc(hwnd, message, wParam, lParam): a document window's
/// procedure.
pub fn document_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    window_proc(cpu, args)
}

fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    let Some(w) = dde(cpu).windows.iter().find(|w| w.hwnd == hwnd).cloned() else {
        return user32::defwnd::def_window_proc(cpu, args);
    };
    if !(WM_DDE_INITIATE..=WM_DDE_EXECUTE).contains(&msg) {
        return user32::defwnd::def_window_proc(cpu, args);
    }
    // A blocked server's messages wait, but for INITIATE, which is
    // sent, and the TERMINATE that answers the library's.
    let replaying = std::mem::take(&mut dde(cpu).replaying);
    let blocked = servers(cpu).server(w.server).is_some_and(|s| s.blocked)
        || dde(cpu).held.iter().any(|h| h.server == w.server);
    if blocked && !replaying && msg != WM_DDE_INITIATE && msg != WM_DDE_TERMINATE {
        dde(cpu).held.push(Held {
            server: w.server,
            message: [hwnd, msg, wp, lp],
        });
        return Some(0);
    }
    match msg {
        WM_DDE_INITIATE => initiate(cpu, &w, wp, lp),
        WM_DDE_EXECUTE => {
            let vars = vec![OP_EXECUTE, hwnd, wp, lp, w.document, w.server];
            task::start(cpu, task::OLESVR, vars, SCRATCH)
        }
        WM_DDE_ADVISE | WM_DDE_POKE | WM_DDE_REQUEST | WM_DDE_UNADVISE => {
            item_message(cpu, &w, msg, wp, lp)
        }
        WM_DDE_TERMINATE => {
            let vars = vec![OP_TERMINATE, hwnd, wp, w.document, w.server];
            task::start(cpu, task::OLESVR, vars, 0)
        }
        WM_DDE_ACK => {
            // The ACK of data the library sent with fAckReq.
            let (_, atom) = ole1::unpack(cpu, msg, lp);
            ole1::delete_atom(cpu, atom);
            Some(0)
        }
        _ => {
            // WM_DDE_DATA has nothing to do with a server.
            ddelparam_free(cpu, msg, lp);
            Some(0)
        }
    }
}

fn ddelparam_free(cpu: &mut Cpu, msg: u32, lp: u32) {
    let (block, atom) = ole1::unpack(cpu, msg, lp);
    if block != 0 {
        crate::win32::kernel32::global_free(cpu, block);
    }
    ole1::delete_atom(cpu, atom);
}

/// A client's WM_DDE_INITIATE: the server's window answers its class and
/// "OLEsystem", a document's its name, with an ACK it sends with atoms
/// of its own.
fn initiate(cpu: &mut Cpu, w: &Window, client: u32, lp: u32) -> Option<u32> {
    let app = ole1::atom_name(cpu, lp & 0xFFFF);
    let topic = ole1::atom_name(cpu, lp >> 16);
    let Some((_, class)) = server_of(cpu, w.server) else {
        return Some(0);
    };
    let name = if w.document == 0 {
        SYSTEM_TOPIC.to_string()
    } else {
        match servers(cpu).document(w.document) {
            Some(d) => d.name.clone(),
            None => return Some(0),
        }
    };
    let app_ok = app.is_empty() || app.eq_ignore_ascii_case(&class);
    if !app_ok || !topic.eq_ignore_ascii_case(&name) || client == 0 {
        return Some(0);
    }
    let lp = ole1::add_atom(cpu, &class) | ole1::add_atom(cpu, &name) << 16;
    dde(cpu).conversations.push(Conversation {
        ours: w.hwnd,
        client,
        ending: false,
    });
    task::start(cpu, task::OLESVR, vec![OP_INITIATE, client, w.hwnd, lp], 0)
}

/// ADVISE, POKE, REQUEST and UNADVISE, which name an item.
fn item_message(cpu: &mut Cpu, w: &Window, msg: u32, client: u32, lp: u32) -> Option<u32> {
    let (value, atom) = if msg == WM_DDE_REQUEST || msg == WM_DDE_UNADVISE {
        (lp & 0xFFFF, lp >> 16)
    } else {
        ole1::unpack(cpu, msg, lp)
    };
    let name = ole1::atom_name(cpu, atom);
    let document = w.document;
    if document == 0 {
        // The server's conversation has no items.
        if msg == WM_DDE_ADVISE || msg == WM_DDE_POKE {
            crate::win32::kernel32::global_free(cpu, value);
        }
        ole1::post_ack(cpu, client, w.hwnd, 0, atom);
        return Some(0);
    }
    match msg {
        WM_DDE_UNADVISE => {
            dde(cpu).advises.retain(|a| {
                !(a.document == document
                    && a.client == client
                    && (name.is_empty() || a.item.eq_ignore_ascii_case(&name))
                    && (value == 0 || a.format == value))
            });
            ole1::post_ack(cpu, client, w.hwnd, ACK_DONE, atom);
            Some(0)
        }
        WM_DDE_REQUEST => {
            let vars = vec![OP_REQUEST, w.hwnd, client, document, atom, value];
            task::start(cpu, task::OLESVR, vars, SCRATCH)
        }
        WM_DDE_ADVISE => {
            let bytes = ole1::block_bytes(cpu, value).unwrap_or_default();
            crate::win32::kernel32::global_free(cpu, value);
            let word = |i: usize| {
                bytes
                    .get(i..i + 2)
                    .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
            };
            let (flags, format) = (word(0), word(2) as u32);
            let ack = u32::from(flags & DDE_ACK_REQ != 0);
            let vars = vec![OP_ADVISE, w.hwnd, client, document, atom, format, ack];
            task::start(cpu, task::OLESVR, vars, SCRATCH)
        }
        _ => {
            // POKE: a DDEPOKE, flags and format, then the value.
            let bytes = ole1::block_bytes(cpu, value).unwrap_or_default();
            crate::win32::kernel32::global_free(cpu, value);
            let format = bytes
                .get(2..4)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32);
            let data = bytes.get(4..).unwrap_or_default();
            let handle = if ole1::is_handle_format(format) {
                data.get(..4)
                    .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
            } else {
                ole1::block_of(cpu, data)
            };
            let vars = vec![OP_POKE, w.hwnd, client, document, atom, format, handle];
            task::start(cpu, task::OLESVR, vars, SCRATCH)
        }
    }
}

/// The OLECLIENT the library gives an object: 8 bytes, its table's
/// address and the table, whose one entry is `ClientCallBack`. 0 when
/// there is no memory.
fn new_client(cpu: &mut Cpu) -> u32 {
    let at = crate::win32::kernel32::global_alloc(cpu, 0, 8);
    if at != 0 {
        let callback = own(cpu, "SrvrClientCallBack");
        cpu.bus.guest_write_32(at, at + 4);
        cpu.bus.guest_write_32(at + 4, callback);
    }
    at
}

/// SrvrClientCallBack(client, notification, object): the CallBack of
/// the OLECLIENT the library gave an object. OLE_SAVED, OLE_CLOSED and
/// OLE_CHANGED send the data advised on "/Save", "/Close" or the item.
/// It gives 0, as Windows 98 SE's does.
pub fn client_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[client, code, _] = args else {
        return Some(0);
    };
    let Some(o) = dde(cpu)
        .objects
        .iter()
        .find(|o| o.client == client)
        .cloned()
    else {
        return Some(0);
    };
    let event = match code {
        OLE_SAVED => Event::Save,
        OLE_CLOSED => Event::Close,
        OLE_CHANGED => Event::Change,
        _ => return Some(0),
    };
    send(cpu, o.document, event, &o.item, 0)
}

/// Sends the data of the document's advise loops for `event` (for
/// Change, those of `item`), then gives `result`.
pub fn send(cpu: &mut Cpu, document: u32, event: Event, item: &str, result: u32) -> Option<u32> {
    let event = match event {
        Event::Change => 0,
        Event::Save => 1,
        Event::Close => 2,
        Event::Rename => return Some(result),
    };
    let item = ole1::add_atom(cpu, item);
    let vars = vec![OP_SEND, document, event, item, result, 0];
    task::start(cpu, task::OLESVR, vars, SCRATCH)
}

/// Revokes a document that has conversations: its objects' Release,
/// then a TERMINATE to each client, and OLE_WAIT_FOR_RELEASE.
pub fn revoke(cpu: &mut Cpu, document: u32) -> Option<u32> {
    task::start(cpu, task::OLESVR, vec![OP_REVOKE, document], 0)
}

/// OleUnblockServer's handing of a held message to its window, then
/// OLE_OK.
pub fn replay(cpu: &mut Cpu, message: [u32; 4]) -> Option<u32> {
    let mut vars = vec![OP_REPLAY];
    vars.extend(message);
    task::start(cpu, task::OLESVR, vars, 0)
}

/// Calls the Release of each of `objects`, each with the place of
/// Release in its table, then gives `result`.
pub fn release(cpu: &mut Cpu, objects: &[(u32, u32)], result: u32) -> Option<u32> {
    let mut vars = vec![OP_RELEASE, result];
    for &(object, slot) in objects {
        vars.extend([object, slot]);
    }
    task::start(cpu, task::OLESVR, vars, 0)
}

/// The place of Release in the tables of a server and a document.
pub const RELEASE: u32 = SERVER_RELEASE;

/// Whether the advise loop matches the event (0 Change, 1 Save, 2
/// Close) and, for Change, the item.
fn matches(a: &Advise, document: u32, event: u32, item: &str) -> bool {
    if a.document != document {
        return false;
    }
    let (its_item, its_event) = ole1::split_item(&a.item);
    match event {
        0 => its_event == Event::Change && its_item.eq_ignore_ascii_case(item),
        1 => its_event == Event::Save,
        _ => its_event == Event::Close,
    }
}

/// The task of the library's windows and callbacks: variable 0 the
/// operation.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        OP_INITIATE => initiate_step(cpu, t),
        OP_EXECUTE => execute_step(cpu, t, value),
        OP_ADVISE | OP_POKE | OP_REQUEST => item_step(cpu, t, value),
        OP_SEND => send_step(cpu, t, value),
        OP_REVOKE => revoke_step(cpu, t),
        OP_TERMINATE => terminate_step(cpu, t),
        OP_REPLAY => replay_step(cpu, t),
        OP_RELEASE => release_step(cpu, t),
        _ => Next::Done(0),
    }
}

/// OP_INITIATE: 1 the client's window, 2 ours, 3 the ACK's lParam.
fn initiate_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.step == 0 {
        let args = [t.var(1), WM_DDE_ACK, t.var(2), t.var(3)];
        return Next::call(send_message(cpu), &args, 1);
    }
    Next::Done(0)
}

// OP_EXECUTE: 1 our window, 2 the client's, 3 the commands' block, 4
// the document (0 on the server's conversation), 5 the server, 6 the
// command at hand, 7 the ACK's status (0 until set), 8 to 10 texts to
// free, 11 the document's handle a new document gets.
const X_NEXT: u16 = 0;
const X_DOCUMENT: u16 = 1;
const X_OBJECT: u16 = 2;
const X_RESULT: u16 = 3;

fn execute_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        X_NEXT => execute_next(cpu, t),
        X_DOCUMENT => {
            free_texts(cpu, t);
            if value == OLE_OK {
                let object = ole1::read(cpu, t.scratch).unwrap_or(0);
                let name = execute_command(cpu, t)
                    .and_then(|c| c.args.get(document_arg(&c.name)).cloned())
                    .unwrap_or_default();
                let (server, handle) = (t.var(5), t.var(11));
                if object != 0 {
                    servers(cpu).documents.push(super::Document {
                        handle,
                        server,
                        object,
                        name,
                    });
                    document_registered(cpu, server, handle);
                }
            }
            execute_result(cpu, t, value)
        }
        X_OBJECT => {
            let object = ole1::read(cpu, t.scratch).unwrap_or(0);
            let client = t.var(10);
            t.set(10, 0);
            if value != OLE_OK || object == 0 {
                ole1::free_fixed(cpu, client);
                free_texts(cpu, t);
                return execute_result(
                    cpu,
                    t,
                    if value == OLE_OK {
                        OLE_ERROR_GENERIC
                    } else {
                        value
                    },
                );
            }
            let item = execute_command(cpu, t)
                .and_then(|c| c.args.first().cloned())
                .unwrap_or_default();
            let document = t.var(4);
            dde(cpu).objects.push(Object {
                document,
                item,
                object,
                client,
            });
            free_texts(cpu, t);
            object_call(cpu, t, object)
        }
        _ => {
            free_texts(cpu, t);
            execute_result(cpu, t, value)
        }
    }
}

/// The place of the document's name among the arguments of a command
/// that makes a document: StdNewDocument("class","document"),
/// StdNewFromTemplate("class","document","template"), and
/// StdEditDocument("document") and StdOpenDocument("document").
fn document_arg(command: &str) -> usize {
    if command.eq_ignore_ascii_case("StdNewDocument")
        || command.eq_ignore_ascii_case("StdNewFromTemplate")
    {
        1
    } else {
        0
    }
}

/// The command at hand of an EXECUTE's block.
fn execute_command(cpu: &mut Cpu, t: &Task) -> Option<Command> {
    let text = ole1::block_text(cpu, t.var(3))?;
    ole1::parse_commands(&text)?
        .into_iter()
        .nth(t.var(6) as usize)
}

fn free_texts(cpu: &mut Cpu, t: &mut Task) {
    for i in 8..=10 {
        ole1::free_fixed(cpu, t.var(i));
        t.set(i, 0);
    }
}

/// What a command's call gave: on to the next, or the ACK.
fn execute_result(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match value {
        OLE_OK => {
            t.set(6, t.var(6) + 1);
            execute_next(cpu, t)
        }
        OLE_BUSY => execute_ack(cpu, t, ACK_BUSY),
        _ => execute_ack(cpu, t, 0),
    }
}

fn execute_ack(cpu: &mut Cpu, t: &mut Task, status: u32) -> Next {
    ole1::post_ack(cpu, t.var(2), t.var(1), status, t.var(3));
    Next::Done(0)
}

/// Calls what the command at hand asks for, or posts the ACK when none
/// is left.
fn execute_next(cpu: &mut Cpu, t: &mut Task) -> Next {
    let text = ole1::block_text(cpu, t.var(3)).unwrap_or_default();
    let Some(commands) = ole1::parse_commands(&text) else {
        return execute_ack(cpu, t, 0);
    };
    let Some(command) = commands.get(t.var(6) as usize).cloned() else {
        return execute_ack(cpu, t, ACK_DONE);
    };
    let (document, server) = (t.var(4), t.var(5));
    let Some((server_object, class)) = server_of(cpu, server) else {
        return execute_ack(cpu, t, 0);
    };
    let arg = |i: usize| command.args.get(i).cloned().unwrap_or_default();
    let name = command.name.to_ascii_lowercase();
    let out = t.scratch;
    match name.as_str() {
        "stdnewdocument" | "stdeditdocument" | "stdopendocument" | "stdnewfromtemplate"
            if document == 0 =>
        {
            let handle = servers(cpu).handle();
            t.set(11, handle);
            let (slot, args): (u32, Vec<String>) = match name.as_str() {
                "stdnewdocument" => (SERVER_CREATE, vec![arg(0), arg(1)]),
                "stdeditdocument" => (SERVER_EDIT, vec![class, arg(0)]),
                "stdopendocument" => (SERVER_OPEN, vec![arg(0)]),
                _ => (SERVER_TEMPLATE, vec![arg(0), arg(1), arg(2)]),
            };
            let mut call = vec![server_object, handle];
            for (i, text) in args.iter().enumerate() {
                let at = ole1::text_in(cpu, text);
                t.set(8 + i, at);
                call.push(at);
            }
            call.push(out);
            let target = ole1::method(cpu, server_object, slot);
            Next::call(target, &call, X_DOCUMENT)
        }
        "stdshowitem" | "stddoverbitem" if document != 0 => {
            let item = arg(0);
            if let Some(object) = object_of(cpu, document, &item) {
                return object_call(cpu, t, object);
            }
            let Some((doc_object, _)) = document_of(cpu, document) else {
                return execute_ack(cpu, t, 0);
            };
            let client = new_client(cpu);
            let at = ole1::text_in(cpu, &item);
            t.set(8, at);
            t.set(10, client);
            let target = ole1::method(cpu, doc_object, DOC_GET_OBJECT);
            Next::call(target, &[doc_object, at, out, client], X_OBJECT)
        }
        "stdclosedocument" if document != 0 => {
            if dde(cpu).revoked.contains(&document) {
                return execute_result(cpu, t, OLE_OK);
            }
            let Some((doc_object, _)) = document_of(cpu, document) else {
                return execute_ack(cpu, t, 0);
            };
            let target = ole1::method(cpu, doc_object, DOC_CLOSE);
            Next::call(target, &[doc_object], X_RESULT)
        }
        "stdexit" if document == 0 => {
            let target = ole1::method(cpu, server_object, SERVER_EXIT);
            Next::call(target, &[server_object], X_RESULT)
        }
        _ => {
            // The program's own commands: its Execute gets the block, once.
            t.set(6, commands.len() as u32 - 1);
            let (object, slot) = match document_of(cpu, document) {
                Some((doc_object, _)) if document != 0 => (doc_object, DOC_EXECUTE),
                _ => (server_object, SERVER_EXECUTE),
            };
            let target = ole1::method(cpu, object, slot);
            Next::call(target, &[object, t.var(3)], X_RESULT)
        }
    }
}

/// Calls the object's Show or DoVerb, as the command at hand says.
fn object_call(cpu: &mut Cpu, t: &mut Task, object: u32) -> Next {
    let Some(command) = execute_command(cpu, t) else {
        return execute_ack(cpu, t, 0);
    };
    if command.name.eq_ignore_ascii_case("StdShowItem") {
        let focus = command.args.get(1).is_none_or(|a| ole1::is_true(Some(a)));
        let target = ole1::method(cpu, object, OBJECT_SHOW);
        return Next::call(target, &[object, u32::from(focus)], X_RESULT);
    }
    let verb = command
        .args
        .get(1)
        .and_then(|a| a.parse::<u32>().ok())
        .unwrap_or(0);
    let show = command.args.get(2).is_none_or(|a| ole1::is_true(Some(a)));
    let focus = !ole1::is_true(command.args.get(3));
    let target = ole1::method(cpu, object, OBJECT_DO_VERB);
    let args = [object, verb, u32::from(show), u32::from(focus)];
    Next::call(target, &args, X_RESULT)
}

// OP_ADVISE, OP_POKE and OP_REQUEST: 1 our window, 2 the client's, 3
// the document, 4 the item's atom, 5 the format, 6 ADVISE's fAckReq or
// POKE's data, 7 the object, 8 the format EnumFormats gave last, 9 an
// OLECLIENT made for GetObject, 10 its text.
const I_START: u16 = 0;
const I_OBJECT: u16 = 1;
const I_CALL: u16 = 2;
const I_DONE: u16 = 3;

fn item_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (op, document) = (t.var(0), t.var(3));
    let name = ole1::atom_name(cpu, t.var(4));
    let item = if op == OP_ADVISE {
        ole1::split_item(&name).0.to_string()
    } else {
        name.clone()
    };
    match t.step {
        I_START => {
            if let Some(object) = object_of(cpu, document, &item) {
                t.set(7, object);
                return item_call(cpu, t, 0);
            }
            let Some((doc_object, _)) = document_of(cpu, document) else {
                return item_fail(cpu, t);
            };
            let client = new_client(cpu);
            let at = ole1::text_in(cpu, &item);
            t.set(9, client);
            t.set(10, at);
            let target = ole1::method(cpu, doc_object, DOC_GET_OBJECT);
            Next::call(target, &[doc_object, at, t.scratch, client], I_OBJECT)
        }
        I_OBJECT => {
            ole1::free_fixed(cpu, t.var(10));
            let object = ole1::read(cpu, t.scratch).unwrap_or(0);
            let client = t.var(9);
            if value != OLE_OK || object == 0 {
                ole1::free_fixed(cpu, client);
                return item_fail(cpu, t);
            }
            dde(cpu).objects.push(Object {
                document,
                item,
                object,
                client,
            });
            t.set(7, object);
            item_call(cpu, t, 0)
        }
        I_CALL => item_call(cpu, t, value),
        _ => item_done(cpu, t, value, &name),
    }
}

/// The call of the object an item message makes: SetData for POKE,
/// GetData for REQUEST, and for ADVISE EnumFormats until it gives the
/// advised format (`value` is what the last call gave).
fn item_call(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (op, object, format) = (t.var(0), t.var(7), t.var(5));
    match op {
        OP_POKE => {
            let target = ole1::method(cpu, object, OBJECT_SET_DATA);
            Next::call(target, &[object, format, t.var(6)], I_DONE)
        }
        OP_REQUEST => {
            let target = ole1::method(cpu, object, OBJECT_GET_DATA);
            Next::call(target, &[object, format, t.scratch], I_DONE)
        }
        _ => {
            if t.step == I_CALL && (value == format || value == 0) {
                let found = u32::from(value == format && format != 0);
                return item_done(cpu, t, found, "");
            }
            let target = ole1::method(cpu, object, OBJECT_ENUM_FORMATS);
            Next::call(target, &[object, value], I_CALL)
        }
    }
}

fn item_fail(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.var(0) == OP_POKE && !ole1::is_handle_format(t.var(5)) {
        crate::win32::kernel32::global_free(cpu, t.var(6));
    }
    ole1::post_ack(cpu, t.var(2), t.var(1), 0, t.var(4));
    Next::Done(0)
}

/// An item message's last call gave `value`: the ADVISE's loop starts
/// (`value` 1 when EnumFormats gave the format), the REQUEST's data goes
/// back, and each gets its ACK.
fn item_done(cpu: &mut Cpu, t: &mut Task, value: u32, _: &str) -> Next {
    let (ours, client, atom, format) = (t.var(1), t.var(2), t.var(4), t.var(5));
    match t.var(0) {
        OP_ADVISE => {
            if value == 0 {
                ole1::post_ack(cpu, client, ours, 0, atom);
                return Next::Done(0);
            }
            let item = ole1::atom_name(cpu, atom);
            let d = dde(cpu);
            let document = t.var(3);
            d.advises.retain(|a| {
                !(a.document == document
                    && a.client == client
                    && a.item.eq_ignore_ascii_case(&item)
                    && a.format == format)
            });
            d.advises.push(Advise {
                document,
                client,
                item,
                format,
                ack: t.var(6) != 0,
            });
            ole1::post_ack(cpu, client, ours, ACK_DONE, atom);
        }
        OP_POKE => {
            let status = if value == OLE_OK { ACK_DONE } else { 0 };
            ole1::post_ack(cpu, client, ours, status, atom);
        }
        _ => {
            let handle = ole1::read(cpu, t.scratch).unwrap_or(0);
            let data = (value == OLE_OK)
                .then(|| ole1::value_of(cpu, format, handle))
                .flatten();
            if data.is_some() {
                free_got(cpu, format, handle);
            }
            let item = ole1::atom_name(cpu, atom);
            match data {
                Some(data) => {
                    ole1::delete_atom(cpu, atom);
                    let flags = DDE_RESPONSE | DDE_RELEASE;
                    ole1::post_data(cpu, client, ours, &item, format, flags, &data);
                }
                None => {
                    ole1::post_ack(cpu, client, ours, 0, atom);
                }
            }
        }
    }
    Next::Done(0)
}

/// Frees the block an object's GetData gave, once its bytes are copied
/// into the DDEDATA that goes to the client: the server allocates it
/// and the library frees it (Windows 3.1 Programmer's Reference). A
/// format whose data is a handle (CF_METAFILEPICT) goes in the DDEDATA
/// as it is, and stays.
fn free_got(cpu: &mut Cpu, format: u32, handle: u32) {
    if handle != 0 && !ole1::is_handle_format(format) {
        crate::win32::kernel32::global_free(cpu, handle);
    }
}

// OP_SEND: 1 the document, 2 the event (0 Change, 1 Save, 2 Close), 3
// the item's atom (Change), 4 the result, 5 the advise loop at hand.
fn send_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (document, event) = (t.var(1), t.var(2));
    let item = ole1::atom_name(cpu, t.var(3));
    let loops: Vec<Advise> = dde(cpu)
        .advises
        .iter()
        .filter(|a| matches(a, document, event, &item))
        .cloned()
        .collect();
    if t.step == 1 {
        // GetData of the loop at hand returned.
        let at = t.var(5) as usize;
        let handle = ole1::read(cpu, t.scratch).unwrap_or(0);
        if let Some(a) = loops.get(at)
            && value == OLE_OK
            && let Some(data) = ole1::value_of(cpu, a.format, handle)
        {
            free_got(cpu, a.format, handle);
            let ours = dde(cpu)
                .windows
                .iter()
                .find(|w| w.document == document)
                .map_or(0, |w| w.hwnd);
            // Without fAckReq whatever the ADVISE asked (measured).
            ole1::post_data(cpu, a.client, ours, &a.item, a.format, DDE_RELEASE, &data);
        }
        t.set(5, at as u32 + 1);
    }
    let at = t.var(5) as usize;
    let Some(a) = loops.get(at) else {
        ole1::delete_atom(cpu, t.var(3));
        return Next::Done(t.var(4));
    };
    let its_item = ole1::split_item(&a.item).0.to_string();
    let Some(object) = object_of(cpu, document, &its_item) else {
        t.set(5, at as u32 + 1);
        t.step = 0;
        return send_step(cpu, t, 0);
    };
    let target = ole1::method(cpu, object, OBJECT_GET_DATA);
    Next::call(target, &[object, a.format, t.scratch], 1)
}

// OP_REVOKE: 1 the document. Its objects' Release, one at a time.
fn revoke_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let document = t.var(1);
    let d = dde(cpu);
    if let Some(i) = d.objects.iter().position(|o| o.document == document) {
        let o = d.objects.remove(i);
        ole1::free_fixed(cpu, o.client);
        let target = ole1::method(cpu, o.object, OBJECT_RELEASE);
        return Next::call(target, &[o.object], 1);
    }
    let windows: Vec<u32> = d
        .windows
        .iter()
        .filter(|w| w.document == document)
        .map(|w| w.hwnd)
        .collect();
    d.advises.retain(|a| a.document != document);
    d.revoked.push(document);
    let mut posts = Vec::new();
    for c in d
        .conversations
        .iter_mut()
        .filter(|c| windows.contains(&c.ours))
    {
        c.ending = true;
        posts.push((c.client, c.ours));
    }
    for (client, ours) in posts {
        ole1::post(cpu, client, WM_DDE_TERMINATE, ours, 0);
    }
    Next::Done(OLE_WAIT_FOR_RELEASE)
}

// OP_TERMINATE: 1 our window, 2 the client's, 3 the document (0 for the
// server's window), 4 the server. Step 1: the document's Release
// returned; 2: the server's.
fn terminate_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let (ours, client, document, server) = (t.var(1), t.var(2), t.var(3), t.var(4));
    match t.step {
        0 => {
            let d = dde(cpu);
            let Some(i) = d
                .conversations
                .iter()
                .position(|c| c.ours == ours && c.client == client)
            else {
                return Next::Done(0);
            };
            let c = d.conversations.remove(i);
            d.advises
                .retain(|a| !(a.document == document && a.client == client));
            if !c.ending {
                ole1::post(cpu, client, WM_DDE_TERMINATE, ours, 0);
            }
            let revoked = document != 0 && dde(cpu).revoked.contains(&document);
            if revoked && !has_conversation(cpu, document) {
                let object = document_of(cpu, document).map(|(o, _)| o);
                servers(cpu).documents.retain(|d| d.handle != document);
                document_gone(cpu, document);
                if let Some(object) = object {
                    let target = ole1::method(cpu, object, DOC_RELEASE);
                    return Next::call(target, &[object], 1);
                }
            }
            terminate_server(cpu, server)
        }
        1 => terminate_server(cpu, server),
        _ => Next::Done(0),
    }
}

/// Calls the server's Release once it has nothing left.
fn terminate_server(cpu: &mut Cpu, server: u32) -> Next {
    if !idle(cpu, server) {
        return Next::Done(0);
    }
    let Some((object, _)) = server_of(cpu, server) else {
        return Next::Done(0);
    };
    let target = ole1::method(cpu, object, SERVER_RELEASE);
    Next::call(target, &[object], 2)
}

// OP_REPLAY: 1 to 4 the held message.
fn replay_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.step == 0 {
        let hwnd = t.var(1);
        let proc = user32::user(cpu).window(hwnd).map_or(0, |w| w.proc);
        if proc == 0 {
            return Next::Done(OLE_OK);
        }
        dde(cpu).replaying = true;
        let args = [hwnd, t.var(2), t.var(3), t.var(4)];
        return Next::call(proc, &args, 1);
    }
    Next::Done(OLE_OK)
}

// OP_RELEASE: 1 the result, 2 on the objects whose Release is left,
// each with the place of Release in its table.
fn release_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    while t.vars.len() > 3 {
        let object = t.vars.remove(2);
        let slot = t.vars.remove(2);
        let target = ole1::method(cpu, object, slot);
        if target != 0 {
            return Next::call(target, &[object], 1);
        }
    }
    Next::Done(t.var(1))
}
