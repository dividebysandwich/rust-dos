//! BindToStorage of a URL moniker, and the IBinding its callback gets.
//!
//! Windows 98 SE binds a local file while BindToStorage runs, whatever the
//! flags that the callback gives and however large the file is: it calls
//! the callback for the start, the file's type, its size, its data and the
//! end, in the order that `fixtures/probe-url-moniker` logged, and then
//! returns the stream. What the callback returns counts only from
//! GetBindInfo and OnStartBinding.

use super::callback::{self, GET_PARAM, KEY_SIZE, QUERY_INTERFACE, RELEASE};
use super::{
    FN_BIND, dll_index, failed, method, mime, moniker, name, reach, stream, vtable, write_string,
};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, GUID_NULL, Guid,
    IID_IUNKNOWN, S_OK,
};
use crate::win32::kernel32::{self, files};
use crate::win32::ole32::{storage, stream::IID_ISTREAM};
use crate::win32::registry::{self, HKEY_CLASSES_ROOT};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32;

const E_FAIL: u32 = 0x8000_4005;
const MK_S_ASYNCHRONOUS: u32 = 0x0004_01E8;
const MK_E_SYNTAX: u32 = 0x8004_01E4;
/// ERROR_FILE_NOT_FOUND, by itself and as an HRESULT, and
/// ERROR_ACCESS_DENIED.
const FILE_NOT_FOUND: u32 = 2;
const HR_FILE_NOT_FOUND: u32 = 0x8007_0002;
const ACCESS_DENIED: u32 = 5;
/// ERROR_INVALID_PARAMETER.
const INVALID_PARAMETER: u32 = 87;
/// WININET's errors for a name without an address and for a server that
/// doesn't answer.
const INTERNET_NAME_NOT_RESOLVED: u32 = 12007;
const INTERNET_CANNOT_CONNECT: u32 = 12029;
/// STGM_READ and STGM_SHARE_DENY_WRITE, with which Windows opens a file's
/// IStorage.
const STORAGE_MODE: u32 = 0x20;
const INET_E_RESOURCE_NOT_FOUND: u32 = 0x800C_0005;
const INET_E_OBJECT_NOT_FOUND: u32 = 0x800C_0006;
const INET_E_DATA_NOT_AVAILABLE: u32 = 0x800C_0007;
const INET_E_DOWNLOAD_FAILURE: u32 = 0x800C_0008;
const INET_E_UNKNOWN_PROTOCOL: u32 = 0x800C_000D;
const INET_E_REDIRECT_TO_DIR: u32 = 0x800C_0015;

const IID_IBINDING: Guid = Guid::new(
    0x79EA_C9C0,
    0xBAF9,
    0x11CE,
    [0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B],
);
const IID_IINTERNETPROTOCOL: Guid = Guid::new(
    0x79EA_C9E4,
    0xBAF9,
    0x11CE,
    [0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B],
);
const IID_ISTORAGE: Guid = Guid::new(0xB, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// What a `javascript:` address asks the callback for.
const IID_SCRIPT: Guid = Guid::new(
    0x86D5_2E11,
    0x94A8,
    0x11D0,
    [0x82, 0xAF, 0x00, 0xC0, 0x4F, 0xD5, 0xAE, 0x38],
);

// The protocols' classes, which GetBindResult gives with an error.
const CLSID_FILE_PROTOCOL: Guid = own_protocol(0xE7);
const CLSID_HTTP_PROTOCOL: Guid = own_protocol(0xE2);
const CLSID_FTP_PROTOCOL: Guid = own_protocol(0xE3);
const CLSID_GOPHER_PROTOCOL: Guid = own_protocol(0xE4);
const CLSID_HTTPS_PROTOCOL: Guid = own_protocol(0xE5);
const CLSID_ABOUT_PROTOCOL: Guid = page_protocol(0x3050_F406);
const CLSID_SCRIPT_PROTOCOL: Guid = page_protocol(0x3050_F3B2);
const CLSID_RESOURCE_PROTOCOL: Guid = page_protocol(0x3050_F3BC);

/// One of URLMON's own protocols, which are numbered in a row.
const fn own_protocol(number: u32) -> Guid {
    Guid::new(
        0x79EA_C900 + number,
        0xBAF9,
        0x11CE,
        [0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B],
    )
}

/// One of MSHTML's protocols.
const fn page_protocol(first: u32) -> Guid {
    Guid::new(
        first,
        0x98B5,
        0x11CF,
        [0xBB, 0x82, 0x00, 0xAA, 0x00, 0xBD, 0xCE, 0x0B],
    )
}

// Places in IBindStatusCallback's vtable.
const ON_START_BINDING: u32 = 3;
const ON_PROGRESS: u32 = 6;
const ON_STOP_BINDING: u32 = 7;
const GET_BIND_INFO: u32 = 8;
const ON_DATA_AVAILABLE: u32 = 9;

// OnProgress' codes.
const FINDINGRESOURCE: u32 = 1;
const CONNECTING: u32 = 2;
const BEGINDOWNLOADDATA: u32 = 4;
const ENDDOWNLOADDATA: u32 = 6;
const SENDINGREQUEST: u32 = 11;
const MIMETYPEAVAILABLE: u32 = 13;
const CACHEFILENAMEAVAILABLE: u32 = 14;

/// GetBindInfo's flags.
const BINDF_ASYNCHRONOUS: u32 = 1;
/// BINDF_ASYNCSTORAGE and BINDF_PULLDATA, which count together.
const BINDF_PULLED: u32 = 0x82;
/// OnDataAvailable's flags: the first data, and the last.
const FIRST_AND_LAST: u32 = 5;
const TYMED_FILE: u32 = 2;
const TYMED_ISTREAM: u32 = 4;
const TYMED_ISTORAGE: u32 = 8;
const TYMED_HGLOBAL: u32 = 1;
const DVASPECT_CONTENT: u32 = 1;

/// The size of the about: protocol's empty page. One of another name has
/// the name in it, in UTF-16.
const BLANK_PAGE: u32 = 30;

// The binding's fields: its references, its priority, and GetBindResult's
// error and class.
const REFS: u32 = com::HEADER;
const PRIORITY: u32 = com::HEADER + 4;
const ERROR: u32 = com::HEADER + 8;
const CLASS: u32 = com::HEADER + 12;
const BINDING_SIZE: u32 = 28;

// What the program asks for.
const STREAM: u32 = 0;
const FILE: u32 = 1;
const STORAGE: u32 = 2;
const NOTHING: u32 = 3;

// Where the addresses go.
const LOCAL: u32 = 0;
const BLANK: u32 = 1;
/// An HTTP server.
const SERVER: u32 = 2;
/// A scheme that no one handles.
const UNKNOWN: u32 = 3;
const FTP: u32 = 4;
const SCRIPT: u32 = 5;
const MAIL: u32 = 6;
const RESOURCE: u32 = 7;
/// A server's scheme without a server.
const NO_SERVER: u32 = 8;
const GOPHER: u32 = 9;
/// An HTTPS server.
const SECURE: u32 = 10;

// The task's variables, after its function.
const CONTEXT: usize = 1;
const WANTED: usize = 2;
const OUT: usize = 3;
const PLACE: usize = 4;
const HOLDER: usize = 5;
const CALLBACK: usize = 6;
const BINDING: usize = 7;
const OBJECT: usize = 8;
const SIZE: usize = 9;
const RESULT: usize = 10;
const FLAGS: usize = 11;
/// Where the strings are in the scratch space: the address, the file's
/// path or the server's name, and the MIME type (0 when there is none).
const URL: usize = 12;
const PATH: usize = 13;
const MIME: usize = 14;
/// The moniker, which is there until the first call into the program.
const MONIKER: usize = 15;
/// How many times the server was tried.
const TRIES: usize = 16;
/// Where the server's IP address is in the scratch space, 0 when its name
/// has none.
const ADDRESS: usize = 17;
/// The error that the file's IStorage gave.
const STORAGE_ERROR: usize = 18;
/// Whether GetBindInfo has filled the BINDINFO.
const INFORMED: usize = 19;
/// Windows' error for a file that can't be opened.
const FILE_ERROR: usize = 20;

// The scratch space: a pointer that calls give, GetBindInfo's BINDF and
// BINDINFO, OnDataAvailable's FORMATETC and STGMEDIUM, an IID, the
// parameter's name, the MIME type in UTF-16 and in ANSI, an empty string,
// the address of `localhost`, and the other two strings.
const S_POINTER: u32 = 0;
const S_BINDF: u32 = 4;
const S_BINDINFO: u32 = 8;
const BINDINFO_SIZE: u32 = 84;
const S_FORMAT: u32 = S_BINDINFO + BINDINFO_SIZE;
const S_MEDIUM: u32 = S_FORMAT + 20;
const S_IID: u32 = S_MEDIUM + 12;
const S_KEY: u32 = S_IID + 16;
const S_MIME: u32 = S_KEY + KEY_SIZE;
const MIME_LENGTH: usize = 127;
const S_MIME_ANSI: u32 = S_MIME + 2 * (MIME_LENGTH as u32 + 1);
const S_EMPTY: u32 = S_MIME_ANSI + MIME_LENGTH as u32 + 1;
const S_LOCALHOST: u32 = S_EMPTY + 4;
const LOCALHOST: &str = "127.0.0.1";
const S_STRINGS: u32 = S_LOCALHOST + 2 * (LOCALHOST.len() as u32 + 1);

// The task's steps, each named after what has just been done.
const AT_START: u16 = 0;
const GOT_HOLDER: u16 = 1;
const GOT_INFO: u16 = 2;
const ASKED: u16 = 3;
const LET_GO: u16 = 4;
const STARTED: u16 = 5;
const ASKED_AGAIN: u16 = 6;
const LET_GO_AGAIN: u16 = 7;
const SENT: u16 = 8;
const SAID_TYPE: u16 = 9;
const BEGAN: u16 = 10;
const SAID_FILE: u16 = 11;
const ENDED: u16 = 12;
const GAVE_DATA: u16 = 13;
const FOUND_SERVER: u16 = 14;
const TRIED_SERVER: u16 = 15;
const STOPPED: u16 = 16;
const RELEASED: u16 = 17;
const ASKED_SCRIPT: u16 = 18;
const LET_GO_SCRIPT: u16 = 19;
const FREED_DATA: u16 = 20;
const FREED_INFO: u16 = 21;
const FREED_OWNER: u16 = 22;

/// Where the address `name` goes, and the file's path or the server's name.
fn place(name: &str) -> (u32, &str) {
    if let Some(path) = name.strip_prefix(name::FILE) {
        return (LOCAL, path);
    }
    let Some(scheme) = name::scheme(name) else {
        return (UNKNOWN, "");
    };
    let rest = &name[scheme.len() + 1..];
    match scheme {
        "about" => (BLANK, rest),
        "gopher" if rest.starts_with("//") => (GOPHER, ""),
        "http" | "https" | "ftp" if rest.starts_with("//") => {
            let host = rest[2..].split(['/', '?', '#']).next().unwrap_or("");
            let host = host.rsplit('@').next().unwrap_or("");
            let place = match scheme {
                "http" => SERVER,
                "https" => SECURE,
                _ => FTP,
            };
            (place, host.split(':').next().unwrap_or(""))
        }
        "http" | "https" | "ftp" | "gopher" => (NO_SERVER, ""),
        "javascript" => (SCRIPT, ""),
        "mailto" => (MAIL, ""),
        "res" => (RESOURCE, ""),
        _ => (UNKNOWN, ""),
    }
}

/// For an address whose binding ends right after its start: what
/// OnStopBinding gets and what BindToStorage gives, with a callback and
/// without one. `later` is what a binding without a stream returns.
fn ending(place: u32, later: u32) -> Option<(u32, u32, u32)> {
    let all = |hr| Some((hr, hr, hr));
    match place {
        FTP | GOPHER => all(INET_E_OBJECT_NOT_FOUND),
        // No resource is looked for in a module.
        RESOURCE => all(HR_FILE_NOT_FOUND),
        SCRIPT => all(E_NOINTERFACE),
        NO_SERVER => Some((S_OK, MK_E_SYNTAX, MK_E_SYNTAX)),
        // No mail program is started.
        MAIL => Some((S_OK, later, E_FAIL)),
        _ => None,
    }
}

/// BindToStorage(this, context, left, iid, out).
pub fn bind_to_storage(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, context, _, iid, out] = args else {
        unreachable!()
    };
    let Some(name) = moniker::name_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if context == 0 || out == 0 {
        return Some(E_INVALIDARG);
    }
    let iid = Guid::read(cpu, iid)?;
    if !cpu.bus.guest_probe(out, 4, true) {
        return None;
    }
    let wanted = match iid {
        IID_ISTREAM => STREAM,
        IID_IUNKNOWN => FILE,
        IID_ISTORAGE => STORAGE,
        _ => NOTHING,
    };
    let (place, path) = place(&name);
    let size = |text: &str| 2 * (text.encode_utf16().count() as u32 + 1);
    let path_at = S_STRINGS + size(&name);
    let scratch = path_at + size(path);
    if !reach(cpu, scratch, 6) {
        return None;
    }
    com::write_out(cpu, out, 0);
    let mut vars = vec![0; FILE_ERROR + 1];
    vars[0] = FN_BIND;
    for (i, value) in [
        (CONTEXT, context),
        (WANTED, wanted),
        (OUT, out),
        (PLACE, place),
        (URL, S_STRINGS),
        (PATH, path_at),
        (MONIKER, this),
    ] {
        vars[i] = value;
    }
    task::start(cpu, task::URLMON, vars, scratch)
}

/// The path that the scratch space has, as DOS names it.
fn dos_path(cpu: &mut Cpu, t: &Task) -> String {
    let at = t.scratch + t.var(PATH);
    let units = kernel32::read_wide_string(cpu, at).unwrap_or_default();
    crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &units))
}

/// The type of the file `path`, open as `handle`.
fn type_of(cpu: &mut Cpu, path: &str, handle: u32) -> Option<String> {
    let file = path.rsplit('\\').next().unwrap_or("");
    let mut known = false;
    if let Some((_, extension)) = file.rsplit_once('.') {
        let key = format!(".{extension}");
        if let Some(found) = registry::string_value(cpu, HKEY_CLASSES_ROOT, &key, "Content Type")
            && !found.is_empty()
        {
            return Some(found);
        }
        known = registry::key_exists(cpu, HKEY_CLASSES_ROOT, &key);
        match mime::of_extension(extension) {
            Some(Some(found)) => return Some(found.to_string()),
            Some(None) => known = true,
            None => {}
        }
    }
    let _ = kernel32::seek_file(cpu, handle, 0, 0);
    let bytes = kernel32::read_file(cpu, handle, mime::SAMPLE as u32).unwrap_or_default();
    mime::of_bytes(&bytes, known).map(str::to_string)
}

/// Write the MIME type `mime` to the scratch space.
fn set_type(cpu: &mut Cpu, t: &mut Task, mime: &str) {
    let units: Vec<u16> = mime.encode_utf16().take(MIME_LENGTH).collect();
    write_string(cpu, t.scratch + S_MIME, &units);
    let ansi = kernel32::wide_to_ansi(cpu, &units);
    cpu.bus.guest_write_bytes(
        t.scratch + S_MIME_ANSI,
        &ansi[..ansi.len().min(MIME_LENGTH)],
    );
    t.set(MIME, S_MIME);
}

/// The file opened for the task: a stream or the storage of it if the
/// program wants one (`OBJECT`), its size and its type. Or the error.
fn open(cpu: &mut Cpu, t: &mut Task) -> Result<(), u32> {
    let path = dos_path(cpu, t);
    // `file:a.txt` names no file, also when the current folder has it.
    if !name::has_drive(&path) && !path.starts_with('\\') {
        t.set(FILE_ERROR, FILE_NOT_FOUND);
        return Err(INET_E_RESOURCE_NOT_FOUND);
    }
    let (handle, size) = match stream::open(cpu, &path) {
        Ok(file) => file,
        Err(error) => {
            // Windows 98 SE gives this for a server that isn't there, and
            // here none is.
            let share = path.starts_with(r"\\");
            t.set(FILE_ERROR, if share { ACCESS_DENIED } else { error });
            let directory = files::attributes(cpu, &path).is_ok_and(|a| a & 0x10 != 0);
            return Err(match directory {
                true => INET_E_REDIRECT_TO_DIR,
                false => INET_E_RESOURCE_NOT_FOUND,
            });
        }
    };
    t.set(SIZE, size);
    if let Some(mime) = type_of(cpu, &path, handle) {
        set_type(cpu, t, &mime);
    }
    if t.var(WANTED) != STREAM {
        files::close(cpu, handle);
        if t.var(WANTED) == STORAGE {
            let (path, out) = (t.scratch + t.var(PATH), t.scratch + S_POINTER);
            let args = [path, 0, STORAGE_MODE, 0, 0, out];
            match storage::stg_open_storage(cpu, &args).unwrap_or(E_FAIL) {
                S_OK => t.set(OBJECT, cpu.bus.guest_read_32(out)),
                error => t.set(STORAGE_ERROR, error),
            }
        }
        return Ok(());
    }
    let pulled = t.var(FLAGS) & BINDF_PULLED == BINDF_PULLED;
    let stream = stream::new(cpu, &path, handle, pulled).ok_or(E_OUTOFMEMORY)?;
    t.set(OBJECT, stream);
    Ok(())
}

/// Without a callback: everything at once.
fn alone(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hr = match (t.var(WANTED), t.var(PLACE)) {
        (NOTHING, _) => E_INVALIDARG,
        (_, BLANK) => INET_E_DATA_NOT_AVAILABLE,
        (_, SERVER | SECURE) => INET_E_RESOURCE_NOT_FOUND,
        (wanted, LOCAL) => match open(cpu, t) {
            Err(error) => error,
            Ok(()) if wanted == FILE => E_FAIL,
            Ok(()) => t.var(STORAGE_ERROR),
        },
        (_, place) => ending(place, S_OK).map_or(INET_E_UNKNOWN_PROTOCOL, |(_, _, hr)| hr),
    };
    finish(cpu, t, hr)
}

/// Give the program what it gets with `hr`, and let go of the binding and
/// the callback's holder.
fn finish(cpu: &mut Cpu, t: &mut Task, hr: u32) -> Next {
    t.set(RESULT, hr);
    let (out, object) = (t.var(OUT), t.var(OBJECT));
    if object != 0 {
        if hr == S_OK {
            com::write_out(cpu, out, object);
        } else {
            release_object(cpu, t);
        }
    }
    release(cpu, &[t.var(BINDING)]);
    if t.var(INFORMED) != 0 {
        t.set(INFORMED, 0);
        return free_info(cpu, t);
    }
    let_go_of_holder(cpu, t)
}

/// Free the data to send that GetBindInfo gave, as ReleaseStgMedium does:
/// a stream or a storage is released, a global block freed unless it has an
/// owner, and the owner released. Then release pUnk. Windows does so however
/// the binding ends, also where GetBindInfo fails. The two strings stay, as
/// there. Other kinds of data aren't freed.
fn free_info(cpu: &mut Cpu, t: &Task) -> Next {
    let [tymed, data, owner] =
        [8, 12, 16].map(|offset| cpu.bus.guest_read_32(t.scratch + S_BINDINFO + offset));
    match tymed {
        TYMED_ISTREAM | TYMED_ISTORAGE if data != 0 => {
            return method(cpu, data, RELEASE, &[], FREED_DATA);
        }
        TYMED_HGLOBAL if data != 0 && owner == 0 => {
            kernel32::global_free(cpu, data);
        }
        _ => {}
    }
    free_owner(cpu, t)
}

fn free_owner(cpu: &mut Cpu, t: &Task) -> Next {
    match cpu.bus.guest_read_32(t.scratch + S_BINDINFO + 16) {
        0 => free_unknown(cpu, t),
        owner => method(cpu, owner, RELEASE, &[], FREED_OWNER),
    }
}

fn free_unknown(cpu: &mut Cpu, t: &Task) -> Next {
    const UNKNOWN_FIELD: u32 = 76;
    match cpu
        .bus
        .guest_read_32(t.scratch + S_BINDINFO + UNKNOWN_FIELD)
    {
        0 => let_go_of_holder(cpu, t),
        unknown => method(cpu, unknown, RELEASE, &[], FREED_INFO),
    }
}

fn let_go_of_holder(cpu: &mut Cpu, t: &Task) -> Next {
    let hr = t.var(RESULT);
    match t.var(HOLDER) {
        0 => Next::Done(hr),
        holder => method(cpu, holder, RELEASE, &[], RELEASED),
    }
}

/// OnStopBinding with `hr`; BindToStorage returns `result`.
fn stop(cpu: &mut Cpu, t: &mut Task, hr: u32, result: u32) -> Next {
    t.set(RESULT, result);
    let no_server = match t.var(ADDRESS) {
        0 => INTERNET_NAME_NOT_RESOLVED,
        _ => INTERNET_CANNOT_CONNECT,
    };
    let (class, error) = match t.var(PLACE) {
        _ if hr == S_OK => (GUID_NULL, S_OK),
        // OnStartBinding refused.
        _ if t.step == STARTED => (GUID_NULL, result),
        LOCAL if hr == INET_E_RESOURCE_NOT_FOUND => (CLSID_FILE_PROTOCOL, t.var(FILE_ERROR)),
        LOCAL => (CLSID_FILE_PROTOCOL, hr),
        BLANK => (CLSID_ABOUT_PROTOCOL, hr),
        SERVER => (CLSID_HTTP_PROTOCOL, no_server),
        SECURE => (CLSID_HTTPS_PROTOCOL, no_server),
        FTP => (CLSID_FTP_PROTOCOL, no_server),
        GOPHER => (CLSID_GOPHER_PROTOCOL, INVALID_PARAMETER),
        SCRIPT => (CLSID_SCRIPT_PROTOCOL, hr),
        RESOURCE => (CLSID_RESOURCE_PROTOCOL, hr),
        _ => (GUID_NULL, hr),
    };
    let binding = t.var(BINDING);
    cpu.bus.guest_write_32(binding + ERROR, error);
    class.write(cpu, binding + CLASS);
    method(cpu, t.var(CALLBACK), ON_STOP_BINDING, &[hr, 0], STOPPED)
}

/// OnProgress of `size` bytes with `code` and the string at `text` in the
/// scratch space.
fn progress(cpu: &mut Cpu, t: &Task, size: u32, code: u32, text: u32, step: u16) -> Next {
    let args = [size, size, code, t.scratch + text];
    method(cpu, t.var(CALLBACK), ON_PROGRESS, &args, step)
}

/// Ask the callback for IInternetProtocol, as Windows does: a callback
/// that has it is the handler of a protocol of its own, which isn't used
/// here.
fn ask(cpu: &mut Cpu, t: &Task, step: u16) -> Next {
    let s = t.scratch;
    cpu.bus.guest_write_32(s + S_POINTER, 0);
    IID_IINTERNETPROTOCOL.write(cpu, s + S_IID);
    let args = [s + S_IID, s + S_POINTER];
    method(cpu, t.var(CALLBACK), QUERY_INTERFACE, &args, step)
}

/// OnDataAvailable with the whole file: a stream or the storage of it, or
/// its path. The format has the MIME type's name. The medium has a
/// reference to the object and, as its owner, one to the binding (`hold`),
/// which a callback that calls ReleaseStgMedium releases, and `let_go`
/// otherwise.
fn give_data(cpu: &mut Cpu, t: &Task) -> Next {
    let s = t.scratch;
    let format = match t.var(MIME) {
        0 => 0,
        _ => user32::input::register_clipboard_format(cpu, &[s + S_MIME_ANSI]).unwrap_or(0),
    };
    let (tymed, data) = match t.var(WANTED) {
        STREAM => (TYMED_ISTREAM, t.var(OBJECT)),
        STORAGE => (TYMED_ISTORAGE, t.var(OBJECT)),
        _ => (TYMED_FILE, s + t.var(PATH)),
    };
    hold(cpu, t);
    let fields = [format, 0, DVASPECT_CONTENT, u32::MAX, tymed];
    for (i, value) in fields.into_iter().enumerate() {
        cpu.bus.guest_write_32(s + S_FORMAT + 4 * i as u32, value);
    }
    for (i, value) in [tymed, data, t.var(BINDING)].into_iter().enumerate() {
        cpu.bus.guest_write_32(s + S_MEDIUM + 4 * i as u32, value);
    }
    let args = [FIRST_AND_LAST, t.var(SIZE), s + S_FORMAT, s + S_MEDIUM];
    method(cpu, t.var(CALLBACK), ON_DATA_AVAILABLE, &args, GAVE_DATA)
}

/// The references that `give_data`'s medium has.
fn hold(cpu: &mut Cpu, t: &Task) {
    match t.var(WANTED) {
        STREAM => stream::add_ref(cpu, &[t.var(OBJECT)]),
        STORAGE => storage::storage_add_ref(cpu, &[t.var(OBJECT)]),
        _ => None,
    };
    add_ref(cpu, &[t.var(BINDING)]);
}

/// Release the stream or the storage once.
fn release_object(cpu: &mut Cpu, t: &Task) {
    match t.var(WANTED) {
        STREAM => stream::release(cpu, &[t.var(OBJECT)]),
        _ => storage::storage_release(cpu, &[t.var(OBJECT)]),
    };
}

/// Release what the medium still has of them. ReleaseStgMedium sets the
/// type and the owner to 0, so a callback that called it has left nothing:
/// another Release would free the stream that BindToStorage returns.
fn let_go(cpu: &mut Cpu, t: &Task) {
    let medium = t.scratch + S_MEDIUM;
    if matches!(
        cpu.bus.guest_read_32(medium),
        TYMED_ISTREAM | TYMED_ISTORAGE
    ) {
        release_object(cpu, t);
    }
    if cpu.bus.guest_read_32(medium + 8) != 0 {
        release(cpu, &[t.var(BINDING)]);
    }
}

/// BindToStorage's steps.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let found = cpu.bus.guest_read_32(s + S_POINTER);
    let callback = t.var(CALLBACK);
    // What a binding that gave no stream returns.
    let later = match t.var(FLAGS) & BINDF_ASYNCHRONOUS {
        0 => S_OK,
        _ => MK_S_ASYNCHRONOUS,
    };
    match t.step {
        AT_START => {
            let name = moniker::name_of(cpu, t.var(MONIKER)).unwrap_or_default();
            let (place, path) = place(&name);
            // A drive in a URL can have a `|` after it.
            let path = match place {
                LOCAL if name::has_drive(path) => path.replacen('|', ":", 1),
                _ => path.to_string(),
            };
            if matches!(place, SERVER | SECURE | FTP) {
                t.set(
                    ADDRESS,
                    match path.parse::<std::net::Ipv4Addr>() {
                        Ok(_) => t.var(PATH),
                        Err(_) if path == "localhost" => S_LOCALHOST,
                        Err(_) => 0,
                    },
                );
            }
            let strings = [
                (t.var(URL), name.as_str()),
                (t.var(PATH), &path),
                (S_LOCALHOST, LOCALHOST),
            ];
            for (at, text) in strings {
                let units: Vec<u16> = text.encode_utf16().collect();
                write_string(cpu, s + at, &units);
            }
            callback::write_key(cpu, s + S_KEY);
            let args = [s + S_KEY, s + S_POINTER];
            method(cpu, t.var(CONTEXT), GET_PARAM, &args, GOT_HOLDER)
        }
        GOT_HOLDER => {
            if value == S_OK {
                t.set(HOLDER, found);
            }
            let Some(callback) = callback::held(cpu, t.var(HOLDER)) else {
                return alone(cpu, t);
            };
            t.set(CALLBACK, callback);
            cpu.bus.guest_write_32(s + S_BINDINFO, BINDINFO_SIZE);
            let args = [s + S_BINDF, s + S_BINDINFO];
            method(cpu, callback, GET_BIND_INFO, &args, GOT_INFO)
        }
        GOT_INFO => {
            t.set(INFORMED, 1);
            t.set(FLAGS, cpu.bus.guest_read_32(s + S_BINDF));
            match t.var(WANTED) {
                _ if failed(value) => finish(cpu, t, value),
                NOTHING => finish(cpu, t, E_INVALIDARG),
                _ => ask(cpu, t, ASKED),
            }
        }
        ASKED if value == S_OK && found != 0 => method(cpu, found, RELEASE, &[], LET_GO),
        ASKED | LET_GO => {
            if t.var(PLACE) == UNKNOWN {
                return finish(cpu, t, INET_E_UNKNOWN_PROTOCOL);
            }
            let at = com::new_interface(cpu, dll_index(), vtable("IUrlBinding"), 0, BINDING_SIZE);
            let Some(binding) = at else {
                return finish(cpu, t, E_OUTOFMEMORY);
            };
            cpu.bus.guest_fill(binding + REFS, BINDING_SIZE as usize, 0);
            cpu.bus.guest_write_32(binding + REFS, 1);
            t.set(BINDING, binding);
            // Windows passes FFh as the reserved argument.
            method(cpu, callback, ON_START_BINDING, &[0xFF, binding], STARTED)
        }
        STARTED if value == E_FAIL => stop(cpu, t, INET_E_DOWNLOAD_FAILURE, value),
        STARTED if failed(value) => stop(cpu, t, value, value),
        STARTED => ask(cpu, t, ASKED_AGAIN),
        ASKED_AGAIN if value == S_OK && found != 0 => {
            method(cpu, found, RELEASE, &[], LET_GO_AGAIN)
        }
        ASKED_AGAIN | LET_GO_AGAIN => match t.var(PLACE) {
            LOCAL => progress(cpu, t, 0, SENDINGREQUEST, S_EMPTY, SENT),
            BLANK => {
                let at = s + t.var(PATH);
                let name = kernel32::read_wide_string(cpu, at).unwrap_or_default();
                let named = name.iter().copied().ne("blank".encode_utf16());
                let more = if named { 2 * name.len() as u32 } else { 0 };
                t.set(SIZE, BLANK_PAGE + more);
                set_type(cpu, t, "text/html");
                progress(cpu, t, 0, MIMETYPEAVAILABLE, S_MIME, SAID_TYPE)
            }
            SERVER | SECURE => progress(cpu, t, 0, FINDINGRESOURCE, t.var(PATH), FOUND_SERVER),
            SCRIPT => {
                cpu.bus.guest_write_32(s + S_POINTER, 0);
                IID_SCRIPT.write(cpu, s + S_IID);
                let args = [s + S_IID, s + S_POINTER];
                method(cpu, callback, QUERY_INTERFACE, &args, ASKED_SCRIPT)
            }
            place => {
                let (hr, result, _) = ending(place, later).unwrap_or((E_FAIL, E_FAIL, E_FAIL));
                stop(cpu, t, hr, result)
            }
        },
        // No script is run, also for a callback that has what it takes.
        ASKED_SCRIPT if value == S_OK && found != 0 => {
            method(cpu, found, RELEASE, &[], LET_GO_SCRIPT)
        }
        ASKED_SCRIPT | LET_GO_SCRIPT => stop(cpu, t, E_NOINTERFACE, E_NOINTERFACE),
        SENT => match open(cpu, t) {
            Err(error) => stop(cpu, t, error, error),
            Ok(()) if t.var(MIME) != 0 => progress(cpu, t, 0, MIMETYPEAVAILABLE, S_MIME, SAID_TYPE),
            Ok(()) => progress(cpu, t, t.var(SIZE), BEGINDOWNLOADDATA, t.var(URL), BEGAN),
        },
        SAID_TYPE => progress(cpu, t, t.var(SIZE), BEGINDOWNLOADDATA, t.var(URL), BEGAN),
        BEGAN if t.var(PLACE) == LOCAL => {
            let (size, path) = (t.var(SIZE), t.var(PATH));
            progress(cpu, t, size, CACHEFILENAMEAVAILABLE, path, SAID_FILE)
        }
        BEGAN | SAID_FILE => progress(cpu, t, t.var(SIZE), ENDDOWNLOADDATA, t.var(URL), ENDED),
        ENDED if t.var(PLACE) == BLANK => stop(cpu, t, INET_E_DATA_NOT_AVAILABLE, later),
        ENDED if t.var(STORAGE_ERROR) != 0 => stop(cpu, t, t.var(STORAGE_ERROR), later),
        ENDED => give_data(cpu, t),
        GAVE_DATA => {
            let_go(cpu, t);
            let result = if t.var(OBJECT) != 0 { S_OK } else { later };
            stop(cpu, t, S_OK, result)
        }
        FOUND_SERVER if t.var(ADDRESS) != 0 => {
            progress(cpu, t, 0, CONNECTING, t.var(ADDRESS), TRIED_SERVER)
        }
        // Windows tries an HTTP server twice that is given by its IP
        // address, unless the binding is asynchronous.
        TRIED_SERVER
            if t.var(PLACE) == SERVER
                && later == S_OK
                && t.var(ADDRESS) == t.var(PATH)
                && t.var(TRIES) == 0 =>
        {
            t.set(TRIES, 1);
            progress(cpu, t, 0, FINDINGRESOURCE, t.var(PATH), FOUND_SERVER)
        }
        FOUND_SERVER | TRIED_SERVER => {
            let hr = INET_E_RESOURCE_NOT_FOUND;
            stop(cpu, t, hr, hr)
        }
        STOPPED => {
            let result = t.var(RESULT);
            finish(cpu, t, result)
        }
        FREED_DATA => free_owner(cpu, t),
        FREED_OWNER => free_unknown(cpu, t),
        FREED_INFO => let_go_of_holder(cpu, t),
        _ => Next::Done(t.var(RESULT)),
    }
}

fn is_binding(cpu: &mut Cpu, this: u32) -> bool {
    com::interface_of(cpu, dll_index(), this).is_some_and(|(v, _)| v == vtable("IUrlBinding"))
}

/// The binding's QueryInterface. Windows' has IServiceProvider and
/// IInternetBindInfo too.
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_POINTER);
    }
    match Guid::read(cpu, iid) {
        Some(iid) if (iid == IID_IUNKNOWN || iid == IID_IBINDING) && is_binding(cpu, this) => {
            add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            Some(S_OK)
        }
        _ => Some(E_NOINTERFACE),
    }
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_binding(cpu, args[0]) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(args[0] + REFS) + 1;
    cpu.bus.guest_write_32(args[0] + REFS, refs);
    Some(refs)
}

pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_binding(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 {
        com::free_interface(cpu, this);
    }
    Some(refs)
}

/// Abort: S_OK, and a file's binding goes on.
pub fn abort(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// Suspend and Resume.
pub fn not_implemented(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}

pub fn set_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_binding(cpu, args[0]) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(args[0] + PRIORITY, args[1]);
    Some(S_OK)
}

pub fn get_priority(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_binding(cpu, args[0]) {
        return Some(E_INVALIDARG);
    }
    let priority = cpu.bus.guest_read_32(args[0] + PRIORITY);
    Some(match com::write_out(cpu, args[1], priority) {
        true => S_OK,
        false => E_INVALIDARG,
    })
}

/// GetBindResult(this, protocol, result, text, reserved): E_INVALIDARG for
/// a reserved argument that isn't null. Else the protocol's class and its
/// error, from just before OnStopBinding on, and zeros until then or where
/// the binding ends well or OnStartBinding refuses, where the error is what
/// it gave. There is no text. The logs have no value for `file:a.txt`.
pub fn get_bind_result(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, protocol, result, text, reserved] = args else {
        unreachable!()
    };
    if reserved != 0 || protocol == 0 || result == 0 || text == 0 || !is_binding(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let class = Guid::read(cpu, this + CLASS)?;
    class.write(cpu, protocol);
    let error = cpu.bus.guest_read_32(this + ERROR);
    com::write_out(cpu, result, error);
    com::write_out(cpu, text, 0);
    Some(S_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An address on a server mustn't be looked for as a file, and the
    /// progress of its binding names the server alone.
    #[test]
    fn addresses_go_to_their_places() {
        assert_eq!(place("file://C:\\A\\b.txt"), (LOCAL, "C:\\A\\b.txt"));
        assert_eq!(place("http://user:Pw@a.com:81/b"), (SERVER, "a.com"));
        assert_eq!(place("about:blank"), (BLANK, "blank"));
        assert_eq!(place("http:a"), (NO_SERVER, ""));
        assert_eq!(place("ftp://a.com/b"), (FTP, "a.com"));
        assert_eq!(place("https://a.com/b"), (SECURE, "a.com"));
        assert_eq!(place("mailto:someone"), (MAIL, ""));
        for unknown in ["a.txt", "nowhere://a/b"] {
            assert_eq!(place(unknown), (UNKNOWN, ""), "{unknown}");
        }
    }
}
