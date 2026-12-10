//! WININET.DLL: the Internet functions of Internet Explorer 5, which
//! Windows 98 SE ships (version 5.00.2614.3500), on a machine with no
//! connection to the Internet. Windows 95 has the DLL only once Internet
//! Explorer 3 or later is installed, so it is there under Windows 98
//! alone, as SHLWAPI is (`loader::from_windows_98`).
//!
//! Programs ask it whether the machine is online before they offer
//! anything that goes there. EA's registration program (EReg.exe, run by
//! the setups of Need for Speed Underground 2 and The Sims 2) imports
//! InternetGetConnectedState, and without the DLL it didn't start: the
//! setup showed "Error executing 'D:\Support\EReg.exe'". QuickTime 5's
//! QuickTime.qts (Myth III installs it) loads the DLL for the same call.
//!
//! The emulated PC has no network card and no dial-up networking, so
//! there is neither a LAN connection nor a modem one, and no connection
//! is set up: the connected-state functions return FALSE with no flags.
//! Windows 98 SE's DLL also asks SENS whether a LAN is up, and may set
//! INTERNET_CONNECTION_LAN where this sets nothing; a probe on Windows 98
//! SE is to tell (#3378).
//!
//! Programs that fetch pages open a session with InternetOpenA, and a URL
//! in it with InternetOpenUrlA. MFC's CInternetSession opens the session
//! as it is made, and throws an exception when it gets none, so
//! Cyberswine's player, which makes one as it starts, needs the session
//! to open (#3743). Opening a session needs no network on Windows either:
//! it gets a handle, with the options and status callback below. A URL
//! then fails to open, since its server's name can't be resolved and no
//! address can be reached. What each function does is what Windows 98
//! SE's WININET 5.00.2614.3500 does on a PC with no network card
//! (`fixtures/probe-wininet-offline`). The handles are part of the
//! machine and saved with it.

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;
use std::collections::BTreeMap;

mod url;

pub static DLL: Dll = Dll {
    name: "WININET.DLL",
    base: 0xBF3C_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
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

/// The functions, with Windows 98 SE's ordinals. Append only (see
/// `stubs`). InternetGetConnectedStateEx is the ANSI function under
/// another name: Windows exports both names at the same address.
static APIS: &[Api] = &[
    stdcall(
        "InternetGetConnectedState",
        236,
        2,
        internet_get_connected_state,
    ),
    stdcall(
        "InternetGetConnectedStateEx",
        237,
        4,
        internet_get_connected_state_ex_a,
    ),
    stdcall(
        "InternetGetConnectedStateExA",
        238,
        4,
        internet_get_connected_state_ex_a,
    ),
    stdcall("InternetOpenA", 249, 5, internet_open_a),
    stdcall("InternetCloseHandle", 215, 1, internet_close_handle),
    stdcall(
        "InternetSetStatusCallback",
        272,
        2,
        internet_set_status_callback,
    ),
    stdcall(
        "InternetSetStatusCallbackA",
        273,
        2,
        internet_set_status_callback,
    ),
    stdcall("InternetQueryOptionA", 255, 4, internet_query_option_a),
    stdcall("InternetOpenUrlA", 250, 6, internet_open_url_a),
    stdcall("InternetReadFile", 257, 4, internet_read_file),
    stdcall("InternetWriteFile", 285, 4, internet_write_file),
    stdcall(
        "InternetQueryDataAvailable",
        253,
        4,
        internet_query_data_available,
    ),
    stdcall("InternetSetFilePointer", 267, 5, internet_set_file_pointer),
    stdcall(
        "InternetGetLastResponseInfoA",
        242,
        3,
        internet_get_last_response_info_a,
    ),
    stdcall(
        "InternetCanonicalizeUrlA",
        211,
        4,
        internet_canonicalize_url_a,
    ),
    stdcall("InternetCrackUrlA", 223, 4, internet_crack_url_a),
];

const FALSE: u32 = 0;
const ERROR_INVALID_PARAMETER: u32 = 87;

/// InternetGetConnectedState(flags, reserved): whether the machine has a
/// connection to the Internet, and how it would make one. It has none,
/// and no LAN, modem or proxy to make one with. Windows' function calls
/// InternetGetConnectedStateExA with no name buffer, and so does this.
fn internet_get_connected_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[flags, reserved] = args else {
        unreachable!()
    };
    connected_state(cpu, flags, 0, 0, reserved)
}

/// InternetGetConnectedStateExA(flags, name, length, reserved): the same,
/// with the name of the dial-up connection in use, of which there is
/// none.
fn internet_get_connected_state_ex_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[flags, name, length, reserved] = args else {
        unreachable!()
    };
    connected_state(cpu, flags, name, length, reserved)
}

/// What Windows 98 SE's InternetGetConnectedStateExA does with its
/// arguments before it looks for a connection: it fails with
/// ERROR_INVALID_PARAMETER, writing nothing, when the 4 bytes at `flags`
/// or the `length` bytes at `name` can't be written (IsBadWritePtr, for
/// a pointer that isn't 0) or `reserved` isn't 0. Otherwise it sets the
/// flags to 0 and puts a 0 at `name`, even when `length` is 0. With no
/// connection it returns FALSE.
fn connected_state(
    cpu: &mut Cpu,
    flags: u32,
    name: u32,
    length: u32,
    reserved: u32,
) -> Option<u32> {
    use super::kernel32::virtual_memory::allows;
    let bad = |cpu: &Cpu, at: u32, len: u32| at != 0 && !allows(cpu, at, len, true);
    if bad(cpu, flags, 4) || bad(cpu, name, length) || reserved != 0 {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    if flags != 0 {
        cpu.bus.guest_write_32(flags, 0);
    }
    if name != 0 && cpu.bus.guest_probe(name, 1, true) {
        cpu.bus.guest_write_bytes(name, &[0]);
    }
    Some(FALSE)
}

/// The W32 version that saves the Internet handles (`State`).
pub const HANDLES_SAVED: u16 = 169;

const TRUE: u32 = 1;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_INTERNET_UNRECOGNIZED_SCHEME: u32 = 12006;
const ERROR_INTERNET_NAME_NOT_RESOLVED: u32 = 12007;
const ERROR_INTERNET_INVALID_OPERATION: u32 = 12016;
const ERROR_INTERNET_INCORRECT_HANDLE_TYPE: u32 = 12018;
const ERROR_INTERNET_CANNOT_CONNECT: u32 = 12029;
/// What InternetSetStatusCallback returns when it fails.
const INTERNET_INVALID_STATUS_CALLBACK: u32 = 0xFFFF_FFFF;
/// The first handle a process's session gets, as on Windows 98 SE. The
/// next one gets the handle 4 above.
const FIRST_HANDLE: u32 = 0x00CC_0004;

const INTERNET_OPEN_TYPE_PRECONFIG: u32 = 0;
const INTERNET_OPEN_TYPE_DIRECT: u32 = 1;
const INTERNET_OPEN_TYPE_PROXY: u32 = 3;
const INTERNET_OPEN_TYPE_PRECONFIG_WITH_NO_AUTOPROXY: u32 = 4;
/// INTERNET_HANDLE_TYPE_INTERNET: a session's handle.
const HANDLE_TYPE_INTERNET: u32 = 1;

/// A session InternetOpenA opened.
#[derive(Clone, Debug, Default)]
pub(crate) struct Session {
    /// The user agent, None for a null one.
    agent: Option<Vec<u8>>,
    /// The access type asked for (INTERNET_OPEN_TYPE_*).
    access: u32,
    proxy: Option<Vec<u8>>,
    bypass: Option<Vec<u8>>,
    /// The status callback (InternetSetStatusCallback), 0 for none.
    callback: u32,
}

/// The sessions open, by the process that opened each and its handle,
/// and the handle each process's next session gets. WININET's handles
/// are the process's own on Windows, so each process's first session
/// gets FIRST_HANDLE, whatever other processes opened.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    sessions: BTreeMap<(u32, u32), Session>,
    next: BTreeMap<u32, u32>,
}

crate::state_fields!(Session {
    agent,
    access,
    proxy,
    bypass,
    callback
});
crate::state_fields!(State { sessions, next });

fn state(cpu: &mut Cpu) -> &mut State {
    &mut cpu.bus.win32.wininet.0
}

/// The running process's session with the handle `handle`, if there is
/// one.
fn session(cpu: &mut Cpu, handle: u32) -> Option<&mut Session> {
    let owner = super::process(cpu).id;
    state(cpu).sessions.get_mut(&(owner, handle))
}

/// A process's sessions close as it ends.
pub(super) fn process_ended(cpu: &mut Cpu, owner: u32) {
    let state = state(cpu);
    state.sessions.retain(|&(o, _), _| o != owner);
    state.next.remove(&owner);
}

/// The string at `at`, None for a null pointer.
fn string(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    (at != 0).then(|| cpu.bus.guest_read_asciiz(at, 0x1000))
}

/// InternetOpenA(agent, access type, proxy, bypass, flags): a session,
/// which needs no network. An access type other than the four Windows
/// defines fails with ERROR_INVALID_PARAMETER. Windows sets the last
/// error to 0 when it gives the handle. INTERNET_FLAG_ASYNC and
/// INTERNET_FLAG_OFFLINE change nothing here, as no URL opens.
fn internet_open_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[agent, access, proxy, bypass, _flags] = args else {
        unreachable!()
    };
    if ![
        INTERNET_OPEN_TYPE_PRECONFIG,
        INTERNET_OPEN_TYPE_DIRECT,
        INTERNET_OPEN_TYPE_PROXY,
        INTERNET_OPEN_TYPE_PRECONFIG_WITH_NO_AUTOPROXY,
    ]
    .contains(&access)
    {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let (proxy, bypass) = if access == INTERNET_OPEN_TYPE_PROXY {
        (string(cpu, proxy), string(cpu, bypass))
    } else {
        (None, None)
    };
    let owner = super::process(cpu).id;
    let session = Session {
        agent: string(cpu, agent),
        access,
        proxy,
        bypass,
        callback: 0,
    };
    let state = state(cpu);
    let next = state.next.entry(owner).or_insert(FIRST_HANDLE);
    let handle = *next;
    *next += 4;
    state.sessions.insert((owner, handle), session);
    super::set_last_error(cpu, 0);
    Some(handle)
}

/// InternetCloseHandle(handle): TRUE with the last error 0 for a session
/// of the process, else FALSE with ERROR_INVALID_HANDLE, a null handle
/// and one closed before included.
fn internet_close_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let owner = super::process(cpu).id;
    if state(cpu).sessions.remove(&(owner, args[0])).is_none() {
        super::set_last_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    super::set_last_error(cpu, 0);
    Some(TRUE)
}

/// InternetSetStatusCallback(handle, callback): the session's callback
/// before, 0 the first time, with the last error as it was. A null handle
/// fails with ERROR_INTERNET_INCORRECT_HANDLE_TYPE, another that isn't a
/// session with ERROR_INVALID_HANDLE. No URL opens, so the callback is
/// never called. InternetSetStatusCallbackA is the same function.
fn internet_set_status_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, callback] = args else {
        unreachable!()
    };
    let error = if handle == 0 {
        ERROR_INTERNET_INCORRECT_HANDLE_TYPE
    } else if let Some(session) = session(cpu, handle) {
        return Some(std::mem::replace(&mut session.callback, callback));
    } else {
        ERROR_INVALID_HANDLE
    };
    super::set_last_error(cpu, error);
    Some(INTERNET_INVALID_STATUS_CALLBACK)
}

/// What InternetQueryOptionA gives for an option: a value, or an error.
enum Answer {
    Bytes(Vec<u8>),
    /// A string, which takes its length and a 0. The length given back
    /// leaves the 0 out when it fits, and counts it when it doesn't.
    Text(Vec<u8>),
    /// An INTERNET_PROXY_INFO: the access type and the two strings,
    /// which follow the structure in the buffer.
    Proxy(u32, Option<Vec<u8>>, Option<Vec<u8>>),
    Error(u32),
}

/// The options' numbers (INTERNET_OPTION_*).
mod option {
    pub const CONNECT_TIMEOUT: u32 = 2;
    pub const CONNECT_RETRIES: u32 = 3;
    pub const SEND_TIMEOUT: u32 = 5;
    pub const RECEIVE_TIMEOUT: u32 = 6;
    pub const DATA_SEND_TIMEOUT: u32 = 7;
    pub const DATA_RECEIVE_TIMEOUT: u32 = 8;
    pub const HANDLE_TYPE: u32 = 9;
    pub const READ_BUFFER_SIZE: u32 = 12;
    pub const WRITE_BUFFER_SIZE: u32 = 13;
    pub const URL: u32 = 34;
    pub const PROXY: u32 = 38;
    pub const VERSION: u32 = 40;
    pub const USER_AGENT: u32 = 41;
    pub const CONTEXT_VALUE: u32 = 45;
    pub const CONNECTED_STATE: u32 = 50;
    pub const MAX_CONNS_PER_SERVER: u32 = 73;
    /// The highest option Windows 98 SE's WININET knows: Internet
    /// Explorer 5's wininet.h ends with INTERNET_OPTION_DIGEST_AUTH_UNLOAD.
    pub const LAST: u32 = 76;
}

/// The timeouts' default, 5 minutes in milliseconds, and the connect
/// retries'.
const TIMEOUT: u32 = 300_000;
const RETRIES: u32 = 5;
/// INTERNET_STATE_CONNECTED: the machine isn't set to work offline.
const STATE_CONNECTED: u32 = 1;

/// The answer to `option` on `handle`, a session or 0 for the process's
/// defaults.
fn answer(cpu: &mut Cpu, handle: u32, option: u32) -> Answer {
    use option::*;
    let dword = |v: u32| Answer::Bytes(v.to_le_bytes().to_vec());
    if option > LAST {
        return Answer::Error(ERROR_INVALID_PARAMETER);
    }
    match option {
        VERSION => return Answer::Bytes([1u32, 2].iter().flat_map(|v| v.to_le_bytes()).collect()),
        CONNECTED_STATE => return dword(STATE_CONNECTED),
        CONNECT_TIMEOUT | SEND_TIMEOUT | RECEIVE_TIMEOUT | DATA_SEND_TIMEOUT
        | DATA_RECEIVE_TIMEOUT => return dword(TIMEOUT),
        CONNECT_RETRIES => return dword(RETRIES),
        _ => {}
    }
    if handle == 0 {
        return Answer::Error(ERROR_INTERNET_INCORRECT_HANDLE_TYPE);
    }
    let Some(session) = session(cpu, handle) else {
        return Answer::Error(ERROR_INVALID_HANDLE);
    };
    match option {
        HANDLE_TYPE => dword(HANDLE_TYPE_INTERNET),
        // InternetOpenA takes no context, so a session's is 0.
        CONTEXT_VALUE => dword(0),
        USER_AGENT => Answer::Text(session.agent.clone().unwrap_or_default()),
        // A session that asked for a proxy has it, with Windows 98 SE's
        // bypass list: the proxy, a space and the list given. One that
        // takes the registry's settings has the direct access a machine
        // with no proxy set up has.
        PROXY if session.access == INTERNET_OPEN_TYPE_PROXY => {
            let bypass = session.bypass.as_ref().map(|b| {
                let mut list = session.proxy.clone().unwrap_or_default();
                list.push(b' ');
                list.extend_from_slice(b);
                list
            });
            Answer::Proxy(INTERNET_OPEN_TYPE_PROXY, session.proxy.clone(), bypass)
        }
        PROXY => Answer::Proxy(INTERNET_OPEN_TYPE_DIRECT, None, None),
        MAX_CONNS_PER_SERVER => Answer::Error(ERROR_INTERNET_INVALID_OPERATION),
        // A URL's, a connection's or a request's options, which a session
        // doesn't have (READ_BUFFER_SIZE, WRITE_BUFFER_SIZE and URL were
        // probed), and options the probe didn't ask for.
        READ_BUFFER_SIZE | WRITE_BUFFER_SIZE | URL => {
            Answer::Error(ERROR_INTERNET_INCORRECT_HANDLE_TYPE)
        }
        _ => Answer::Error(ERROR_INTERNET_INCORRECT_HANDLE_TYPE),
    }
}

/// InternetQueryOptionA(handle, option, buffer, length): the option's
/// value in the buffer and its size at `length`. A buffer that is null or
/// too small fails with ERROR_INSUFFICIENT_BUFFER and the size it needs,
/// and the other failures set the size to 0.
/// The last error stays as it was when the value is given, except for
/// INTERNET_OPTION_VERSION with no handle, which sets it to 0.
fn internet_query_option_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, option, buffer, length] = args else {
        unreachable!()
    };
    let fail = |cpu: &mut Cpu, error: u32, needed: Option<u32>| {
        if let Some(needed) = needed {
            cpu.bus.guest_write_32(length, needed);
        }
        super::set_last_error(cpu, error);
        Some(FALSE)
    };
    if length == 0 {
        return fail(cpu, ERROR_INVALID_PARAMETER, None);
    }
    let room = if buffer == 0 {
        0
    } else {
        cpu.bus.guest_read_32(length)
    };
    let (bytes, given) = match answer(cpu, handle, option) {
        Answer::Error(error) => return fail(cpu, error, Some(0)),
        Answer::Bytes(bytes) => {
            let len = bytes.len() as u32;
            (bytes, len)
        }
        Answer::Text(mut text) => {
            let len = text.len() as u32;
            text.push(0);
            (text, len)
        }
        Answer::Proxy(access, proxy, bypass) => {
            let mut tail = Vec::new();
            let pointer = |s: &Option<Vec<u8>>, tail: &mut Vec<u8>| {
                s.as_ref().map_or(0, |s| {
                    let at = buffer.wrapping_add(12 + tail.len() as u32);
                    tail.extend_from_slice(s);
                    tail.push(0);
                    at
                })
            };
            let p = pointer(&proxy, &mut tail);
            let b = pointer(&bypass, &mut tail);
            let mut bytes = Vec::new();
            for v in [access, p, b] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            bytes.extend_from_slice(&tail);
            let len = bytes.len() as u32;
            (bytes, len)
        }
    };
    if room < bytes.len() as u32 {
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER, Some(bytes.len() as u32));
    }
    cpu.bus.guest_write_bytes(buffer, &bytes);
    cpu.bus.guest_write_32(length, given);
    if handle == 0 && option == option::VERSION {
        super::set_last_error(cpu, 0);
    }
    Some(TRUE)
}

/// Whether `host` is an IPv4 address in dotted form.
fn is_address(host: &[u8]) -> bool {
    std::str::from_utf8(host).is_ok_and(|h| h.parse::<std::net::Ipv4Addr>().is_ok())
}

/// InternetOpenUrlA(session, url, headers, length, flags, context): no URL
/// opens with no network. A URL of HTTP, HTTPS, FTP or Gopher whose
/// server is named fails with ERROR_INTERNET_NAME_NOT_RESOLVED, and one
/// given by its address with ERROR_INTERNET_CANNOT_CONNECT. A URL with no
/// scheme Windows knows, or none, or with no server, fails with
/// ERROR_INTERNET_UNRECOGNIZED_SCHEME, as does a `file:` URL here, which
/// Windows opens as a file (#3744). A handle that isn't a session fails
/// with ERROR_INVALID_HANDLE, and a null URL with
/// ERROR_INVALID_PARAMETER. Windows calls the session's status callback
/// as it resolves the name and gives up when the context isn't 0, which
/// this doesn't (#3744).
fn internet_open_url_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, url, _headers, _length, _flags, _context] = args else {
        unreachable!()
    };
    let error = if session(cpu, handle).is_none() {
        ERROR_INVALID_HANDLE
    } else if url == 0 {
        ERROR_INVALID_PARAMETER
    } else {
        let url = cpu.bus.guest_read_asciiz(url, 0x1000).to_ascii_lowercase();
        let server = ["http://", "https://", "ftp://", "gopher://"]
            .iter()
            .find_map(|scheme| url.strip_prefix(scheme.as_bytes()))
            .map(|rest| {
                let end = rest.iter().position(|&c| c == b'/').unwrap_or(rest.len());
                let host = &rest[..end];
                // A user name and password come before the server's name,
                // and a port after it.
                let host = host.rsplit(|&c| c == b'@').next().unwrap_or(host);
                host.split(|&c| c == b':').next().unwrap_or(host).to_vec()
            });
        match server {
            Some(host) if host.is_empty() => ERROR_INTERNET_UNRECOGNIZED_SCHEME,
            Some(host) if is_address(&host) => ERROR_INTERNET_CANNOT_CONNECT,
            Some(_) => ERROR_INTERNET_NAME_NOT_RESOLVED,
            None => ERROR_INTERNET_UNRECOGNIZED_SCHEME,
        }
    };
    super::set_last_error(cpu, error);
    Some(0)
}

/// The error a file call on `handle` fails with: a session isn't a URL's
/// handle (ERROR_INTERNET_INCORRECT_HANDLE_TYPE), and any other handle is
/// invalid, as no URL opens.
fn file_call_error(cpu: &mut Cpu, handle: u32) -> u32 {
    if session(cpu, handle).is_some() {
        ERROR_INTERNET_INCORRECT_HANDLE_TYPE
    } else {
        ERROR_INVALID_HANDLE
    }
}

/// InternetReadFile(handle, buffer, length, read): FALSE, as no URL is
/// open, with the count at `read` as it was.
fn internet_read_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let error = file_call_error(cpu, args[0]);
    super::set_last_error(cpu, error);
    Some(FALSE)
}

/// InternetWriteFile(handle, buffer, length, written): FALSE. On a
/// session Windows sets the count to 0 and fails with
/// ERROR_INVALID_HANDLE; on any other handle it leaves the count.
fn internet_write_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, _buffer, _length, written] = args else {
        unreachable!()
    };
    if session(cpu, handle).is_some() && written != 0 {
        cpu.bus.guest_write_32(written, 0);
    }
    super::set_last_error(cpu, ERROR_INVALID_HANDLE);
    Some(FALSE)
}

/// InternetQueryDataAvailable(handle, available, flags, context): FALSE.
/// On a session Windows sets the count to 0.
fn internet_query_data_available(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, available, _flags, _context] = args else {
        unreachable!()
    };
    let error = file_call_error(cpu, handle);
    if error == ERROR_INTERNET_INCORRECT_HANDLE_TYPE && available != 0 {
        cpu.bus.guest_write_32(available, 0);
    }
    super::set_last_error(cpu, error);
    Some(FALSE)
}

/// InternetSetFilePointer(handle, distance, high, method, context):
/// 0xFFFFFFFF on any handle that isn't an open URL's, with the last error
/// as it was.
fn internet_set_file_pointer(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(0xFFFF_FFFF)
}

/// InternetGetLastResponseInfoA(error, buffer, length): TRUE, with no
/// server's response to give: the code 0, the length 0 and an empty
/// string. The last error stays as it was.
fn internet_get_last_response_info_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[error, buffer, length] = args else {
        unreachable!()
    };
    if error != 0 {
        cpu.bus.guest_write_32(error, 0);
    }
    if length != 0 {
        if buffer != 0 && cpu.bus.guest_read_32(length) != 0 {
            cpu.bus.guest_write_bytes(buffer, &[0]);
        }
        cpu.bus.guest_write_32(length, 0);
    }
    Some(TRUE)
}

/// InternetCanonicalizeUrlA(url, buffer, length, flags): the URL in its
/// canonical form (`url::canonicalize`), and its length at `length`. A
/// size of 0 fails with ERROR_INVALID_PARAMETER, and a buffer too small
/// for the text and its 0 with ERROR_INSUFFICIENT_BUFFER and the size it
/// needs. The last error stays as it was when the text is given.
fn internet_canonicalize_url_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[url, buffer, length, flags] = args else {
        unreachable!()
    };
    let room = if length == 0 {
        0
    } else {
        cpu.bus.guest_read_32(length)
    };
    if url == 0 || buffer == 0 || room == 0 {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let text = url::canonicalize(&cpu.bus.guest_read_asciiz(url, 0x1000), flags);
    let needed = text.len() as u32 + 1;
    if room < needed {
        cpu.bus.guest_write_32(length, needed);
        super::set_last_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(FALSE);
    }
    cpu.bus.guest_write_bytes(buffer, &text);
    cpu.bus.guest_write_bytes(buffer + text.len() as u32, &[0]);
    cpu.bus.guest_write_32(length, text.len() as u32);
    Some(TRUE)
}

/// URL_COMPONENTSA's size, and the offsets of its pointer and length
/// fields: the scheme, the host, the user, the password, the path and
/// the extra information. nScheme is at 0x0C and nPort at 0x18.
const URL_COMPONENTS_SIZE: u32 = 0x3C;
const COMPONENTS: [u32; 6] = [0x04, 0x10, 0x1C, 0x24, 0x2C, 0x34];

/// InternetCrackUrlA(url, length, flags, components): the URL's parts
/// (`url::crack`). The URL is read up to its 0 whatever the length
/// given, as Windows 98 SE does. For each part the structure asks for,
/// a buffer gets the text and its 0 and the length the text's, and a
/// null pointer with a length that isn't 0 gets a pointer into the URL
/// and the part's length; a part the URL hasn't is an empty text, or a
/// null pointer. A URL with no extra part asked for keeps its query in
/// the path, its text and its length both.
/// ICU_DECODE and ICU_ESCAPE turn escape sequences into characters,
/// and with ICU_DECODE the length stays the one before. A buffer too
/// small for its part gets the size it needs, the other parts are still
/// given, and the call fails with ERROR_INSUFFICIENT_BUFFER. A structure
/// of another size fails with ERROR_INVALID_PARAMETER, and a URL that
/// doesn't crack with ERROR_INTERNET_UNRECOGNIZED_SCHEME. The last error
/// stays as it was when the call succeeds.
fn internet_crack_url_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, _length, flags, comps] = args else {
        unreachable!()
    };
    if at == 0 || comps == 0 || cpu.bus.guest_read_32(comps) != URL_COMPONENTS_SIZE {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let text = cpu.bus.guest_read_asciiz(at, 0x1000);
    let Some(mut cracked) = url::crack(&text) else {
        super::set_last_error(cpu, ERROR_INTERNET_UNRECOGNIZED_SCHEME);
        return Some(FALSE);
    };
    let extra_asked =
        cpu.bus.guest_read_32(comps + 0x34) != 0 || cpu.bus.guest_read_32(comps + 0x38) != 0;
    if !extra_asked && let Some(extra) = cracked.extra.take() {
        // The query follows the path in the URL, so a pointer to the path
        // covers it too.
        cracked.path.text.extend_from_slice(&extra.text);
        cracked.path.len += extra.len;
    }
    cpu.bus.guest_write_32(comps + 0x0C, cracked.number as u32);
    cpu.bus.guest_write_16(comps + 0x18, cracked.port);
    let parts = [
        Some(cracked.scheme),
        cracked.host,
        cracked.user,
        cracked.password,
        Some(cracked.path),
        cracked.extra,
    ];
    let mut short = false;
    for (offset, part) in COMPONENTS.into_iter().zip(parts) {
        let pointer = cpu.bus.guest_read_32(comps + offset);
        let room = cpu.bus.guest_read_32(comps + offset + 4);
        if pointer == 0 {
            if room != 0 {
                let (to, len) = part.map_or((0, 0), |p| (at + p.at as u32, p.len as u32));
                cpu.bus.guest_write_32(comps + offset, to);
                cpu.bus.guest_write_32(comps + offset + 4, len);
            }
            continue;
        }
        let raw = part.map(|p| p.text).unwrap_or_default();
        let (text, len) = if flags & url::ESCAPE != 0 {
            let text = url::unescape(&raw);
            let len = text.len();
            (text, len)
        } else if flags & url::DECODE != 0 {
            (url::unescape(&raw), raw.len())
        } else {
            let len = raw.len();
            (raw, len)
        };
        if room < text.len() as u32 + 1 {
            cpu.bus
                .guest_write_32(comps + offset + 4, text.len() as u32 + 1);
            short = true;
            continue;
        }
        cpu.bus.guest_write_bytes(pointer, &text);
        cpu.bus.guest_write_bytes(pointer + text.len() as u32, &[0]);
        cpu.bus.guest_write_32(comps + offset + 4, len as u32);
    }
    if short {
        super::set_last_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(FALSE);
    }
    Some(TRUE)
}
