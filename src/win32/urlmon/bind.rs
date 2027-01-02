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
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN,
    S_OK,
};
use crate::win32::kernel32::{self, files};
use crate::win32::ole32::stream::IID_ISTREAM;
use crate::win32::registry::{self, HKEY_CLASSES_ROOT};
use crate::win32::task::{self, Next, Task};
use crate::win32::user32;

const E_FAIL: u32 = 0x8000_4005;
const MK_S_ASYNCHRONOUS: u32 = 0x0004_01E8;
/// What Windows gives for the IStorage of a file that has none. One that
/// has one wasn't probed, and gets the same here.
const STG_E_FILEALREADYEXISTS: u32 = 0x8003_0050;
const INET_E_RESOURCE_NOT_FOUND: u32 = 0x800C_0005;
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
const DVASPECT_CONTENT: u32 = 1;

/// The size of the about: protocol's empty page.
const BLANK_PAGE: u32 = 30;

// The binding's fields: its references and its priority.
const REFS: u32 = com::HEADER;
const PRIORITY: u32 = com::HEADER + 4;

// What the program asks for.
const STREAM: u32 = 0;
const FILE: u32 = 1;
const STORAGE: u32 = 2;
const NOTHING: u32 = 3;

// Where the addresses go.
const LOCAL: u32 = 0;
const BLANK: u32 = 1;
const SERVER: u32 = 2;
const UNKNOWN: u32 = 3;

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

// The scratch space: a pointer that calls give, GetBindInfo's BINDF and
// BINDINFO, OnDataAvailable's FORMATETC and STGMEDIUM, an IID, the
// parameter's name, the MIME type in UTF-16 and in ANSI, an empty string
// and the other two strings.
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
const S_STRINGS: u32 = S_EMPTY + 4;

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
        "about" => (BLANK, ""),
        "http" | "https" | "ftp" | "gopher" if rest.starts_with("//") => {
            let host = rest[2..].split(['/', '?', '#']).next().unwrap_or("");
            let host = host.rsplit('@').next().unwrap_or("");
            (SERVER, host.split(':').next().unwrap_or(""))
        }
        _ => (UNKNOWN, ""),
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
    let mut vars = vec![0; TRIES + 1];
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
    let mut path = kernel32::wide_to_ansi(cpu, &units);
    // A drive in a URL can have a `|` after it.
    if path.get(1) == Some(&b'|') {
        path[1] = b':';
    }
    crate::dosstr::from_bytes(&path)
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

/// The file opened for the task: a stream of it if the program wants one
/// (`OBJECT`), its size and its type. Or the error.
fn open(cpu: &mut Cpu, t: &mut Task) -> Result<(), u32> {
    let path = dos_path(cpu, t);
    let (handle, size) = match stream::open(cpu, &path) {
        Ok(file) => file,
        Err(_) => {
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
        return Ok(());
    }
    let pulled = t.var(FLAGS) & BINDF_PULLED == BINDF_PULLED;
    let stream = stream::new(cpu, &path, handle, size, pulled).ok_or(E_OUTOFMEMORY)?;
    t.set(OBJECT, stream);
    Ok(())
}

/// Without a callback: everything at once.
fn alone(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hr = match (t.var(WANTED), t.var(PLACE)) {
        (NOTHING, _) => E_INVALIDARG,
        (_, BLANK) => INET_E_DATA_NOT_AVAILABLE,
        (_, SERVER) => INET_E_RESOURCE_NOT_FOUND,
        (_, UNKNOWN) => INET_E_UNKNOWN_PROTOCOL,
        (wanted, _) => match open(cpu, t) {
            Err(error) => error,
            Ok(()) if wanted == STREAM => S_OK,
            Ok(()) if wanted == FILE => E_FAIL,
            Ok(()) => STG_E_FILEALREADYEXISTS,
        },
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
            stream::release(cpu, &[object]);
        }
    }
    release(cpu, &[t.var(BINDING)]);
    match t.var(HOLDER) {
        0 => Next::Done(hr),
        holder => method(cpu, holder, RELEASE, &[], RELEASED),
    }
}

/// OnStopBinding with `hr`; BindToStorage returns `result`.
fn stop(cpu: &mut Cpu, t: &mut Task, hr: u32, result: u32) -> Next {
    t.set(RESULT, result);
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

/// OnDataAvailable with the whole file: a stream of it, or its path. The
/// format has the MIME type's name. The medium and its owner have
/// references of their own (`hold`), which a callback that calls
/// ReleaseStgMedium releases, and `let_go` otherwise.
fn give_data(cpu: &mut Cpu, t: &Task) -> Next {
    let s = t.scratch;
    let format = match t.var(MIME) {
        0 => 0,
        _ => user32::input::register_clipboard_format(cpu, &[s + S_MIME_ANSI]).unwrap_or(0),
    };
    let (tymed, data, owner) = match t.var(WANTED) {
        STREAM => (TYMED_ISTREAM, t.var(OBJECT), t.var(OBJECT)),
        _ => (TYMED_FILE, s + t.var(PATH), t.var(BINDING)),
    };
    hold(cpu, t);
    let fields = [format, 0, DVASPECT_CONTENT, u32::MAX, tymed];
    for (i, value) in fields.into_iter().enumerate() {
        cpu.bus.guest_write_32(s + S_FORMAT + 4 * i as u32, value);
    }
    for (i, value) in [tymed, data, owner].into_iter().enumerate() {
        cpu.bus.guest_write_32(s + S_MEDIUM + 4 * i as u32, value);
    }
    let args = [FIRST_AND_LAST, t.var(SIZE), s + S_FORMAT, s + S_MEDIUM];
    method(cpu, t.var(CALLBACK), ON_DATA_AVAILABLE, &args, GAVE_DATA)
}

/// The references that `give_data`'s medium has.
fn hold(cpu: &mut Cpu, t: &Task) {
    if t.var(WANTED) == STREAM {
        stream::add_ref(cpu, &[t.var(OBJECT)]);
        stream::add_ref(cpu, &[t.var(OBJECT)]);
    } else {
        add_ref(cpu, &[t.var(BINDING)]);
    }
}

/// Release what the medium still has of them. ReleaseStgMedium sets the
/// type and the owner to 0, so a callback that called it has left nothing:
/// another Release would free the stream that BindToStorage returns.
fn let_go(cpu: &mut Cpu, t: &Task) {
    let medium = t.scratch + S_MEDIUM;
    if cpu.bus.guest_read_32(medium) == TYMED_ISTREAM {
        stream::release(cpu, &[t.var(OBJECT)]);
    }
    if cpu.bus.guest_read_32(medium + 8) != 0 {
        match t.var(WANTED) {
            STREAM => stream::release(cpu, &[t.var(OBJECT)]),
            _ => release(cpu, &[t.var(BINDING)]),
        };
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
            for (at, text) in [(URL, name.as_str()), (PATH, place(&name).1)] {
                let units: Vec<u16> = text.encode_utf16().collect();
                write_string(cpu, s + t.var(at), &units);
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
        GOT_INFO if failed(value) => finish(cpu, t, value),
        GOT_INFO if t.var(WANTED) == NOTHING => finish(cpu, t, E_INVALIDARG),
        GOT_INFO => {
            t.set(FLAGS, cpu.bus.guest_read_32(s + S_BINDF));
            ask(cpu, t, ASKED)
        }
        ASKED if value == S_OK && found != 0 => method(cpu, found, RELEASE, &[], LET_GO),
        ASKED | LET_GO => {
            if t.var(PLACE) == UNKNOWN {
                return finish(cpu, t, INET_E_UNKNOWN_PROTOCOL);
            }
            let at = com::new_interface(cpu, dll_index(), vtable("IUrlBinding"), 0, 8);
            let Some(binding) = at else {
                return finish(cpu, t, E_OUTOFMEMORY);
            };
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
                t.set(SIZE, BLANK_PAGE);
                set_type(cpu, t, "text/html");
                progress(cpu, t, 0, MIMETYPEAVAILABLE, S_MIME, SAID_TYPE)
            }
            _ => progress(cpu, t, 0, FINDINGRESOURCE, t.var(PATH), FOUND_SERVER),
        },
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
        ENDED if t.var(WANTED) == STORAGE => stop(cpu, t, STG_E_FILEALREADYEXISTS, later),
        ENDED => give_data(cpu, t),
        GAVE_DATA => {
            let_go(cpu, t);
            let result = if t.var(WANTED) == STREAM { S_OK } else { later };
            stop(cpu, t, S_OK, result)
        }
        FOUND_SERVER => progress(cpu, t, 0, CONNECTING, t.var(PATH), TRIED_SERVER),
        // Windows tries the server twice, and once for an asynchronous
        // binding.
        TRIED_SERVER if later == S_OK && t.var(TRIES) == 0 => {
            t.set(TRIES, 1);
            progress(cpu, t, 0, FINDINGRESOURCE, t.var(PATH), FOUND_SERVER)
        }
        TRIED_SERVER => {
            let hr = INET_E_RESOURCE_NOT_FOUND;
            stop(cpu, t, hr, hr)
        }
        STOPPED => {
            let result = t.var(RESULT);
            finish(cpu, t, result)
        }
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
/// a reserved argument that isn't null. Else there is no error to tell, as
/// OnStopBinding has told it.
pub fn get_bind_result(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, protocol, result, text, reserved] = args else {
        unreachable!()
    };
    if reserved != 0 || protocol == 0 || result == 0 || text == 0 {
        return Some(E_INVALIDARG);
    }
    com::GUID_NULL.write(cpu, protocol);
    com::write_out(cpu, result, 0);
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
        assert_eq!(place("about:blank"), (BLANK, ""));
        for unknown in ["a.txt", "nowhere://a/b", "mailto:someone", "http:a"] {
            assert_eq!(place(unknown), (UNKNOWN, ""), "{unknown}");
        }
    }
}
