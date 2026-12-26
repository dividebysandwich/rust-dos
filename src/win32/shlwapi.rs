//! SHLWAPI.DLL: the shell's light-weight helpers, which Internet Explorer 4
//! brought and Windows 98 has (version 5.00.2614.3500 in Windows 98 SE,
//! from Internet Explorer 5). Windows 95 has it only once Internet Explorer
//! 4 is installed, so it is there under Windows 98 alone, as MSIMG32 is
//! (`loader::from_windows_98`). The built-in Windows 95 has Internet
//! Explorer 4's registry key all the same
//! (`registry::INTERNET_EXPLORER_95`), so a program can find Internet
//! Explorer there and still not load the DLL.
//!
//! EA's installers of 2004, The Sims 2's among them, and DirectX 9's
//! DSETUP32.DLL import a few of its path and registry functions, and
//! didn't start without the DLL. Those are what is written: the path
//! functions on strings of single-byte characters, as the code pages the
//! built-in Windows has are, and SHDeleteKeyA, which on Windows 95 and 98
//! is RegDeleteKeyA: that deletes the keys under the key too.
//!
//! MSXML 3, which Etherlords II's setup registers, calls three of the
//! functions that SHLWAPI exports by ordinal alone, which let a program
//! call a Unicode function of Windows NT on Windows 9x too: 83,
//! GetModuleHandleWrapW, and 51, CreateEventWrapW, in its DllMain, and
//! 66, FindResourceWrapW, in its DllRegisterServer (Wine's names).
//! Windows 98 SE's (`fixtures/probe-reginstall`) gives for 83 what
//! GetModuleHandleA gives for the name in ANSI, and for 66 what
//! FindResourceA gives for the names in ANSI or the numbers. 51 makes
//! the event that CreateEventA makes, but it doesn't convert the name:
//! it takes the name's bytes as an ANSI string, so L"Event" names an
//! event "E".
//!
//! When a program loads an XML file by its path, MSXML 3 asks
//! PathIsURLW whether the path is a URL, and if not, takes the escapes
//! out with UrlUnescapeW and makes the path full with
//! PathSearchAndQualifyW. Etherlords II loads its resources so. What
//! Windows 98 SE's three do is in `fixtures/probe-shlwapi-url`; none of
//! them changes the last error, except PathSearchAndQualifyW's
//! ERROR_FILE_NOT_FOUND from its search, ERROR_BUFFER_OVERFLOW and
//! ERROR_BAD_PATHNAME.
//!
//! Flying Heroes' patch 1.10 imports SHGetValueA, which reads a value
//! of a subkey and gives a REG_EXPAND_SZ value expanded, as REG_SZ.
//! What Windows 98 SE's does is in `fixtures/probe-shgetvalue`.

use super::advapi32;
use super::kernel32;
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "SHLWAPI.DLL",
    base: 0xBF44_0000,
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
/// `stubs`).
static APIS: &[Api] = &[
    stdcall("PathFindExtensionA", 473, 1, path_find_extension_a),
    stdcall("PathFindFileNameA", 475, 1, path_find_file_name_a),
    stdcall("PathIsRootA", 505, 1, path_is_root_a),
    stdcall("PathIsUNCA", 511, 1, path_is_unc_a),
    stdcall("PathRemoveFileSpecA", 539, 1, path_remove_file_spec_a),
    stdcall("PathStripToRootA", 551, 1, path_strip_to_root_a),
    stdcall("SHDeleteKeyA", 569, 2, sh_delete_key_a),
    stdcall("GetModuleHandleWrapW", 83, 1, get_module_handle_wrap_w),
    stdcall("CreateEventWrapW", 51, 4, create_event_wrap_w),
    stdcall("FindResourceWrapW", 66, 3, find_resource_wrap_w),
    stdcall("PathIsURLW", 518, 1, path_is_url_w),
    stdcall("UrlUnescapeW", 706, 4, url_unescape_w),
    stdcall("PathSearchAndQualifyW", 544, 3, path_search_and_qualify_w),
    stdcall("UrlCreateFromPathW", 690, 4, url_create_from_path_w),
    stdcall("PathCreateFromUrlW", 470, 4, path_create_from_url_w),
    stdcall("UrlGetLocationW", 694, 1, url_get_location_w),
    stdcall("PathFindExtensionW", 474, 1, path_find_extension_w),
    stdcall("PathFindFileNameW", 476, 1, path_find_file_name_w),
    stdcall("UrlIsW", 704, 2, url_is_w),
    stdcall("CreateFileWrapW", 52, 7, create_file_wrap_w),
    stdcall("StrCmpNW", 640, 3, str_cmp_n_w),
    stdcall("CompareStringWrapW", 45, 6, compare_string_wrap_w),
    stdcall("StrCmpW", 641, 2, str_cmp_w),
    stdcall("StrCmpIW", 636, 2, str_cmp_i_w),
    stdcall("StrCmpNIW", 639, 3, str_cmp_n_i_w),
    stdcall("StrCmpNA", 637, 3, str_cmp_n_a),
    stdcall("StrCmpNIA", 638, 3, str_cmp_n_i_a),
    stdcall("SHGetValueA", 582, 6, sh_get_value_a),
];

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// The bytes of the string at `at`, without its zero. None if a page
/// isn't there.
fn path_at(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    super::user32::bytes_at(cpu, at)
}

/// Where the extension of `path` starts: at its last '.' after the last
/// '\' or space, or at its end when it has none.
fn extension_at(path: &[u8]) -> usize {
    let mut dot = None;
    for (i, &c) in path.iter().enumerate() {
        match c {
            b'\\' | b' ' => dot = None,
            b'.' => dot = Some(i),
            _ => {}
        }
    }
    dot.unwrap_or(path.len())
}

/// Where the last part of `path` starts: after the last '\', '/' or ':'
/// that something other than another separator or the end follows, so
/// that "C:\GAMES\" gives "GAMES\".
fn file_name_at(path: &[u8]) -> usize {
    let mut start = 0;
    for (i, &c) in path.iter().enumerate() {
        let next = path.get(i + 1).copied().unwrap_or(0);
        if matches!(c, b'\\' | b'/' | b':') && !matches!(next, 0 | b'\\' | b'/') {
            start = i + 1;
        }
    }
    start
}

/// Whether `path` is a root: "\", "X:\", or "\\server" or
/// "\\server\share" with nothing after the share's name.
fn is_root(path: &[u8]) -> bool {
    match path {
        [b'\\'] => true,
        [b'\\', b'\\', rest @ ..] => rest.iter().filter(|&&c| c == b'\\').count() <= 1,
        [_, b':', b'\\'] => true,
        _ => false,
    }
}

/// Whether `path` is a UNC path: two '\' first, and not "\\?\".
fn is_unc(path: &[u8]) -> bool {
    path.starts_with(b"\\\\") && path.get(2) != Some(&b'?')
}

/// The length `path` is cut to by PathRemoveFileSpecA, or None when it
/// stays as it is. The last part goes with the '\' before it, but the
/// '\' of a root stays ("C:\" and "\"), and so does the second '\' of a
/// UNC path's start.
fn remove_file_spec(path: &[u8]) -> Option<usize> {
    let mut i = 0;
    let mut cut = 0;
    // A leading '\' and a UNC path's second one stay.
    for _ in 0..2 {
        if path.get(i) == Some(&b'\\') {
            i += 1;
            cut = i;
        }
    }
    while i < path.len() {
        match path[i] {
            b'\\' => cut = i,
            // A drive's ':' keeps the '\' after it, and the scan goes on
            // past that character, so the '\' of "C:\" isn't taken for
            // the one before a last part.
            b':' => {
                cut = i + 1;
                if path.get(i + 1) == Some(&b'\\') {
                    cut += 1;
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    (cut < path.len()).then_some(cut)
}

/// PathFindExtensionA(path): the address of the '.' that starts the
/// extension of the last part of `path`, or of its terminating zero when
/// it has none. NULL gives NULL.
fn path_find_extension_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let path = path_at(cpu, at)?;
    Some(at + extension_at(&path) as u32)
}

/// PathFindFileNameA(path): the address of the last part of `path`, the
/// name of its file. NULL gives NULL.
fn path_find_file_name_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let path = path_at(cpu, at)?;
    Some(at + file_name_at(&path) as u32)
}

/// PathIsRootA(path): whether `path` is a root ("\", "C:\" or a UNC
/// server or share). FALSE for NULL.
fn path_is_root_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(FALSE);
    }
    let path = path_at(cpu, args[0])?;
    Some(if is_root(&path) { TRUE } else { FALSE })
}

/// PathIsUNCA(path): whether `path` starts with "\\" (and isn't "\\?\").
/// FALSE for NULL.
fn path_is_unc_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(FALSE);
    }
    let path = path_at(cpu, args[0])?;
    Some(if is_unc(&path) { TRUE } else { FALSE })
}

/// PathRemoveFileSpecA(path): cut the last part off `path` in place,
/// with the '\' before it unless that belongs to a root. TRUE if
/// something was cut, FALSE for NULL or when nothing was.
fn path_remove_file_spec_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(FALSE);
    }
    let path = path_at(cpu, at)?;
    Some(match remove_file_spec(&path) {
        Some(cut) => {
            cpu.bus.guest_write_bytes(at + cut as u32, &[0]);
            TRUE
        }
        None => FALSE,
    })
}

/// PathStripToRootA(path): cut `path` down to its root ("C:\GAMES\X"
/// to "C:\") by cutting parts off until a root is left. FALSE for NULL,
/// or when no root is left: "GAMES\X" ends as "".
fn path_strip_to_root_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(FALSE);
    }
    let path = path_at(cpu, at)?;
    let (rooted, len) = strip_to_root(&path);
    // A path that is a root already isn't written to, as in Windows.
    if len < path.len() {
        cpu.bus.guest_write_bytes(at + len as u32, &[0]);
    }
    Some(if rooted { TRUE } else { FALSE })
}

/// What PathStripToRootA leaves of `path`: whether a root is left, and
/// the length it is cut to.
fn strip_to_root(path: &[u8]) -> (bool, usize) {
    let mut len = path.len();
    loop {
        if is_root(&path[..len]) {
            return (true, len);
        }
        match remove_file_spec(&path[..len]) {
            Some(cut) => len = cut,
            None => return (false, len),
        }
    }
}

/// SHDeleteKeyA(key, subkey): delete the subkey with every key under it.
/// Windows 95 and 98's RegDeleteKeyA does that already, and this is it.
fn sh_delete_key_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    advapi32::reg_delete_key(cpu, args)
}

/// SHGetValueA(key, subkey, value, type, data, size): the value of the
/// subkey, which REG_EXPAND_SZ gives expanded (`advapi32::sh_get_value`
/// has what Windows 98 SE does).
fn sh_get_value_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    advapi32::sh_get_value(cpu, args)
}

/// GetModuleHandleWrapW(name), ordinal 83: GetModuleHandleA of the name
/// in ANSI. NULL gives the program's handle; a module that isn't loaded
/// gives 0 with ERROR_MOD_NOT_FOUND, as GetModuleHandleA does.
fn get_module_handle_wrap_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = match args[0] {
        0 => None,
        at => {
            let units = kernel32::read_wide_string(cpu, at)?;
            Some(crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &units)))
        }
    };
    Some(kernel32::module_handle(cpu, name.as_deref()))
}

/// FindResourceWrapW(module, name, type), ordinal 66: FindResourceW,
/// which finds what FindResourceA finds for the names in ANSI.
fn find_resource_wrap_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kernel32::find_resource_w(cpu, args)
}

/// CreateEventWrapW(attributes, manual, initial, name), ordinal 51:
/// CreateEventA with the same arguments. Windows 98 SE's reads the name
/// as CreateEventA does, an ANSI string at that address, so a Unicode
/// name in ASCII gives its first character, the bytes before the first
/// zero. Passing the call on keeps the name read in one place.
fn create_event_wrap_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kernel32::create_event_a(cpu, args)
}

const S_OK: u32 = 0;
const E_POINTER: u32 = 0x8000_4003;
const E_INVALIDARG: u32 = 0x8007_0057;
const URL_UNESCAPE_INPLACE: u32 = 0x0010_0000;
const URL_DONT_UNESCAPE_EXTRA_INFO: u32 = 0x0200_0000;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_BUFFER_OVERFLOW: u32 = 111;
const ERROR_BAD_PATHNAME: u32 = 161;

/// Whether `url` starts with a scheme and a ':', as PathIsURLW asks: a
/// scheme of two or more letters, digits, '+', '-' or '.', so that "a:b"
/// is a path on drive A and "foo:bar" a URL.
fn has_scheme(url: &[u16]) -> bool {
    let scheme = url
        .iter()
        .take_while(|&&c| {
            u8::try_from(c).is_ok_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))
        })
        .count();
    scheme >= 2 && url.get(scheme) == Some(&u16::from(b':'))
}

/// `url` with each "%XX" of two hex digits made the character XX: other
/// '%'s and '+' stay. With `extra` false, nothing from the first '?' or
/// '#' on is unescaped (URL_DONT_UNESCAPE_EXTRA_INFO).
fn unescape(url: &[u16], extra: bool) -> Vec<u16> {
    let hex = |c: Option<&u16>| {
        c.and_then(|&c| char::from_u32(u32::from(c)))
            .and_then(|c| c.to_digit(16))
    };
    let mut out = Vec::with_capacity(url.len());
    let mut i = 0;
    while i < url.len() {
        let c = url[i];
        if !extra && (c == u16::from(b'?') || c == u16::from(b'#')) {
            out.extend_from_slice(&url[i..]);
            break;
        }
        if c == u16::from(b'%')
            && let (Some(high), Some(low)) = (hex(url.get(i + 1)), hex(url.get(i + 2)))
        {
            out.push((high * 16 + low) as u16);
            i += 3;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Write `units` and a zero at `at`.
fn put_wide(cpu: &mut Cpu, at: u32, units: &[u16]) {
    let bytes: Vec<u8> = units
        .iter()
        .chain(&[0])
        .flat_map(|u| u.to_le_bytes())
        .collect();
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// PathIsURLW(path): TRUE when the path starts with a URL's scheme and a
/// ':' (`has_scheme`), whether the scheme is known or not.
fn path_is_url_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(FALSE);
    }
    let url = kernel32::read_wide_string(cpu, args[0])?;
    Some(if has_scheme(&url) { TRUE } else { FALSE })
}

/// UrlUnescapeW(url, out, count, flags): `unescape` of the URL, into
/// itself with URL_UNESCAPE_INPLACE, or else into `out` as
/// `put_counted` says. The probe passed no NULL pointers; those give
/// E_INVALIDARG.
fn url_unescape_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[url, out, count, flags] = args else {
        unreachable!()
    };
    if url == 0 {
        return Some(E_INVALIDARG);
    }
    let text = kernel32::read_wide_string(cpu, url)?;
    let plain = unescape(&text, flags & URL_DONT_UNESCAPE_EXTRA_INFO == 0);
    if flags & URL_UNESCAPE_INPLACE != 0 {
        put_wide(cpu, url, &plain);
        return Some(S_OK);
    }
    put_counted(cpu, out, count, &plain)
}

/// PathSearchAndQualifyW(path, out, room): the full path. A bare file
/// name is looked for where SearchPathA looks, and if it isn't found,
/// taken as in the current directory with ERROR_FILE_NOT_FOUND; any
/// other path is made full as GetFullPathNameA makes it, with the
/// drive's letter in the case the path gives it. A path that
/// doesn't fit in `room` characters with its zero gives an empty string,
/// ERROR_BUFFER_OVERFLOW and still TRUE; an empty path gives an empty
/// string, ERROR_BAD_PATHNAME and FALSE.
fn path_search_and_qualify_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[path, out, room] = args else {
        unreachable!()
    };
    let units = if path == 0 {
        Vec::new()
    } else {
        kernel32::read_wide_string(cpu, path)?
    };
    let name = crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &units));
    if name.is_empty() {
        super::set_last_error(cpu, ERROR_BAD_PATHNAME);
        if room > 0 {
            put_wide(cpu, out, &[]);
        }
        return Some(FALSE);
    }
    let full = if name.contains(['\\', '/', ':']) {
        let mut full = kernel32::path::full_path(cpu, &name);
        // The drive's letter stays as the path writes it.
        if let [d, b':', ..] = name.as_bytes()
            && d.is_ascii_alphabetic()
            && full
                .as_bytes()
                .first()
                .is_some_and(|f| f.eq_ignore_ascii_case(d))
        {
            full.replace_range(..1, &name[..1]);
        }
        full
    } else {
        match kernel32::search_file(cpu, &name) {
            Some(found) => found,
            None => {
                super::set_last_error(cpu, ERROR_FILE_NOT_FOUND);
                kernel32::path::full_path(cpu, &name)
            }
        }
    };
    let full = kernel32::ansi_to_wide(cpu, &crate::dosstr::to_bytes(&full));
    if full.len() as u32 + 1 > room {
        super::set_last_error(cpu, ERROR_BUFFER_OVERFLOW);
        if room > 0 {
            put_wide(cpu, out, &[]);
        }
    } else {
        put_wide(cpu, out, &full);
    }
    Some(TRUE)
}

/// The URL UrlCreateFromPathW makes of the ANSI path `path`: the path
/// itself if it is a URL already (`has_scheme`), else "file:" with
/// "///" before a drive and nothing more before "\\server" or a relative
/// path, each '\' made '/', and ' ', '#', '%', '&', '?', control
/// characters and bytes from 80h made "%XX". The probe tried no other
/// characters that a file name can hold; '{', '}', '^', '`', '[' and ']'
/// stay as they are.
fn file_url(path: &[u8]) -> Vec<u8> {
    let units: Vec<u16> = path.iter().map(|&b| u16::from(b)).collect();
    if has_scheme(&units) {
        return path.to_vec();
    }
    let mut url = b"file:".to_vec();
    if matches!(path, [d, b':', ..] if d.is_ascii_alphabetic()) {
        url.extend_from_slice(b"///");
    }
    for &b in path {
        match b {
            b'\\' => url.push(b'/'),
            b' ' | b'#' | b'%' | b'&' | b'?' | ..0x20 | 0x7F.. => {
                url.extend_from_slice(format!("%{b:02X}").as_bytes());
            }
            _ => url.push(b),
        }
    }
    url
}

/// The ANSI path PathCreateFromUrlW makes of the file URL `url`, or None
/// if it isn't one ("file:" in any case). After "file:", "///" or "//"
/// before a drive go, "//" before anything else is a server's
/// "\\"; the path ends at '#', each '/' is made '\', a '|' after the
/// drive ':', and each "%XX" the byte XX.
fn url_file_path(url: &[u8]) -> Option<Vec<u8>> {
    let rest = url
        .get(..5)
        .filter(|s| s.eq_ignore_ascii_case(b"file:"))
        .map(|_| &url[5..])?;
    let rest = rest.split(|&b| b == b'#').next().unwrap_or(&[]);
    let drive = |p: &[u8]| matches!(p, [d, b':' | b'|', ..] if d.is_ascii_alphabetic());
    let (mut path, rest) = if let Some(after) = rest.strip_prefix(b"///") {
        (Vec::new(), after)
    } else if let Some(after) = rest.strip_prefix(b"//") {
        if drive(after) {
            (Vec::new(), after)
        } else {
            (b"\\\\".to_vec(), after)
        }
    } else {
        (Vec::new(), rest)
    };
    let units: Vec<u16> = rest.iter().map(|&b| u16::from(b)).collect();
    for (i, unit) in unescape(&units, true).into_iter().enumerate() {
        let b = unit as u8;
        path.push(match b {
            b'/' => b'\\',
            b'|' if i == 1 && drive(rest) => b':',
            _ => b,
        });
    }
    Some(path)
}

/// Put `text` and a zero at `out`, which holds `*count` characters with
/// the zero, as the URL functions do: S_OK and the length without the
/// zero in `*count`, or, when it doesn't fit, E_POINTER and the length
/// with the zero in `*count`, with `out` left as it is.
fn put_counted(cpu: &mut Cpu, out: u32, count: u32, text: &[u16]) -> Option<u32> {
    if out == 0 || count == 0 {
        return Some(E_INVALIDARG);
    }
    let room = cpu.bus.guest_read_32(count);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let len = text.len() as u32;
    if len + 1 > room {
        cpu.bus.guest_write_32(count, len + 1);
        return Some(E_POINTER);
    }
    put_wide(cpu, out, text);
    cpu.bus.guest_write_32(count, len);
    Some(S_OK)
}

/// The ANSI bytes of the Unicode string at `at`. None if a page isn't
/// there.
fn ansi_at(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    let units = kernel32::read_wide_string(cpu, at)?;
    Some(kernel32::wide_to_ansi(cpu, &units))
}

/// UrlCreateFromPathW(path, url, count, flags): `file_url` of the path,
/// put as `put_counted` says. A URL given as the path is copied with
/// S_OK.
fn url_create_from_path_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[path, out, count, _flags] = args else {
        unreachable!()
    };
    if path == 0 {
        return Some(E_INVALIDARG);
    }
    let path = ansi_at(cpu, path)?;
    let url = kernel32::ansi_to_wide(cpu, &file_url(&path));
    put_counted(cpu, out, count, &url)
}

/// PathCreateFromUrlW(url, path, count, flags): `url_file_path` of the
/// URL, put as `put_counted` says. A URL other than a file URL, or a
/// path, gives E_INVALIDARG and changes nothing.
fn path_create_from_url_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[url, out, count, _flags] = args else {
        unreachable!()
    };
    if url == 0 {
        return Some(E_INVALIDARG);
    }
    let url = ansi_at(cpu, url)?;
    let Some(path) = url_file_path(&url) else {
        return Some(E_INVALIDARG);
    };
    let path = kernel32::ansi_to_wide(cpu, &path);
    put_counted(cpu, out, count, &path)
}

/// Where the location of `url` starts, as UrlGetLocationW finds it: the
/// first '#', after the query, or None when there is none or the string
/// isn't a URL (`has_scheme`).
fn location_at(url: &[u16]) -> Option<usize> {
    if !has_scheme(url) {
        return None;
    }
    url.iter().position(|&c| c == u16::from(b'#'))
}

/// UrlGetLocationW(url): the address of `location_at` in the URL, or
/// NULL.
fn url_get_location_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let url = kernel32::read_wide_string(cpu, at)?;
    Some(location_at(&url).map_or(0, |i| at + 2 * i as u32))
}

/// Whether `url` is of the kind `kind` asks, as UrlIsW answers: a URL
/// (URLIS_URL, 0), one with no '/' after its scheme's ':' (URLIS_OPAQUE,
/// 1), a file URL (URLIS_FILEURL, 3), one that ends with '/'
/// (URLIS_DIRECTORY, 5) or one with a '?' (URLIS_HASQUERY, 6). The probe
/// found no URL that is URLIS_NOHISTORY (2) or URLIS_APPLIABLE (4), nor
/// any kind of a string that isn't a URL; those are FALSE.
fn url_is(url: &[u16], kind: u32) -> bool {
    if !has_scheme(url) {
        return false;
    }
    let colon = url.iter().position(|&c| c == u16::from(b':')).unwrap_or(0);
    let ascii = ascii_units(url);
    match kind {
        0 => true,
        1 => url.get(colon + 1) != Some(&u16::from(b'/')),
        3 => ascii[..colon].eq_ignore_ascii_case(b"file"),
        5 => ascii.last() == Some(&b'/'),
        6 => ascii.contains(&b'?'),
        _ => false,
    }
}

/// UrlIsW(url, kind): `url_is`. NULL gives FALSE.
fn url_is_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[url, kind] = args else { unreachable!() };
    if url == 0 {
        return Some(FALSE);
    }
    let url = kernel32::read_wide_string(cpu, url)?;
    Some(if url_is(&url, kind) { TRUE } else { FALSE })
}

/// A Unicode string as bytes for the ANSI path functions: each
/// character in its place, those past 7Fh as 'a', which none of them
/// looks for.
fn ascii_units(units: &[u16]) -> Vec<u8> {
    units
        .iter()
        .map(|&c| u8::try_from(c).ok().filter(u8::is_ascii).unwrap_or(b'a'))
        .collect()
}

/// PathFindExtensionW(path): PathFindExtensionA's on Unicode.
fn path_find_extension_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let path = ascii_units(&kernel32::read_wide_string(cpu, at)?);
    Some(at + 2 * extension_at(&path) as u32)
}

/// PathFindFileNameW(path): PathFindFileNameA's on Unicode.
fn path_find_file_name_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let path = ascii_units(&kernel32::read_wide_string(cpu, at)?);
    Some(at + 2 * file_name_at(&path) as u32)
}

/// CreateFileWrapW(name, access, share, security, disposition, flags,
/// template), ordinal 52: CreateFileA of the name in ANSI. NULL gives
/// INVALID_HANDLE_VALUE and ERROR_PATH_NOT_FOUND, as CreateFileA does.
fn create_file_wrap_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        super::set_last_error(cpu, ERROR_PATH_NOT_FOUND);
        return Some(u32::MAX);
    }
    let name = ansi_at(cpu, args[0])?;
    kernel32::create_file_named(cpu, &crate::dosstr::from_bytes(&name), args)
}

/// The Unicode string at `at`, without its zero, or an empty one for
/// NULL. None if a page isn't there.
fn wide_or_empty(cpu: &mut Cpu, at: u32) -> Option<Vec<u16>> {
    if at == 0 {
        Some(Vec::new())
    } else {
        kernel32::read_wide_string(cpu, at)
    }
}

/// The count argument of an N form: None for 0 or less, whose answer
/// is 0.
fn positive_count(count: u32) -> Option<usize> {
    usize::try_from(count as i32).ok().filter(|&n| n > 0)
}

/// The Unicode forms: -1, 0 or 1 as the string at `a` sorts before, with
/// or after the one at `b`, cut to `count` characters if there is one,
/// by lstrcmpA's word sort, which lstrcmpiA's is without case: "abc"
/// before "ABC", "ab" before "a-b", 'é' before 'f'. NULL is taken as an
/// empty string; the probe passed none.
fn str_cmp_wide(
    cpu: &mut Cpu,
    a: u32,
    b: u32,
    count: Option<usize>,
    ignore_case: bool,
) -> Option<u32> {
    let mut first = wide_or_empty(cpu, a)?;
    let mut second = wide_or_empty(cpu, b)?;
    if let Some(count) = count {
        first.truncate(count);
        second.truncate(count);
    }
    Some(kernel32::compare_units(ignore_case, &first, &second) as i32 as u32)
}

/// StrCmpW(a, b): `str_cmp_wide` of the whole strings, with case.
fn str_cmp_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    str_cmp_wide(cpu, args[0], args[1], None, false)
}

/// StrCmpIW(a, b): `str_cmp_wide` of the whole strings, without case.
fn str_cmp_i_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    str_cmp_wide(cpu, args[0], args[1], None, true)
}

/// StrCmpNW(a, b, count): `str_cmp_wide` of the first `count`
/// characters, with case. A count of 0 or less gives 0.
fn str_cmp_n_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(count) = positive_count(args[2]) else {
        return Some(0);
    };
    str_cmp_wide(cpu, args[0], args[1], Some(count), false)
}

/// StrCmpNIW(a, b, count): as StrCmpNW, without case.
fn str_cmp_n_i_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(count) = positive_count(args[2]) else {
        return Some(0);
    };
    str_cmp_wide(cpu, args[0], args[1], Some(count), true)
}

/// At most `count` bytes of the ANSI string at `at`, without its zero,
/// as Unicode; empty for NULL. None if a page isn't there.
fn ansi_prefix(cpu: &mut Cpu, at: u32, count: usize) -> Option<Vec<u16>> {
    let mut bytes = Vec::new();
    while at != 0 && bytes.len() < count {
        let byte = cpu.bus.guest_read_8(at.wrapping_add(bytes.len() as u32));
        if cpu.bus.guest_faulted() {
            return None;
        }
        if byte == 0 {
            break;
        }
        bytes.push(byte);
    }
    Some(kernel32::ansi_to_wide(cpu, &bytes))
}

/// StrCmpNA(a, b, count) and StrCmpNIA: unlike the Unicode forms, they
/// go character by character and sort only the first pair that differs
/// (without case for StrCmpNIA), each character alone, a string's end
/// before any character. So "a-b" sorts before "ab", as '-' does before
/// 'b', and StrCmpNA puts "ABC" after "abd", as 'A' comes after 'a'. A
/// count of 0 or less gives 0.
fn str_cmp_n_ansi(cpu: &mut Cpu, args: &[u32], ignore_case: bool) -> Option<u32> {
    let Some(count) = positive_count(args[2]) else {
        return Some(0);
    };
    let first = ansi_prefix(cpu, args[0], count)?;
    let second = ansi_prefix(cpu, args[1], count)?;
    Some(by_character(&first, &second, ignore_case) as i32 as u32)
}

/// The order of the first pair of characters that differ, each sorted
/// alone, as `str_cmp_n_ansi` says; Equal when there is none.
fn by_character(first: &[u16], second: &[u16], ignore_case: bool) -> std::cmp::Ordering {
    for i in 0..first.len().max(second.len()) {
        let x = first.get(i..=i).unwrap_or(&[]);
        let y = second.get(i..=i).unwrap_or(&[]);
        let order = kernel32::compare_units(ignore_case, x, y);
        if x != y && (order.is_ne() || x.is_empty() || y.is_empty()) {
            return order;
        }
    }
    std::cmp::Ordering::Equal
}

/// StrCmpNA(a, b, count): `str_cmp_n_ansi` with case.
fn str_cmp_n_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    str_cmp_n_ansi(cpu, args, false)
}

/// StrCmpNIA(a, b, count): `str_cmp_n_ansi` without case.
fn str_cmp_n_i_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    str_cmp_n_ansi(cpu, args, true)
}

/// CompareStringWrapW(locale, flags, a, a_len, b, b_len), ordinal 45:
/// CompareStringA's answer for the Unicode strings, 1, 2 or 3, or 0 with
/// the error.
fn compare_string_wrap_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    kernel32::compare_string_wide(cpu, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(path: &str) -> Option<&str> {
        remove_file_spec(path.as_bytes()).map(|n| &path[..n])
    }

    fn strip(path: &str) -> (bool, &str) {
        let (rooted, len) = strip_to_root(path.as_bytes());
        (rooted, &path[..len])
    }

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// The probe's PathIsURLW cases on Windows 98 SE.
    #[test]
    fn a_url_has_a_scheme_of_two_characters_or_more() {
        for url in [
            "http://host/a.xml",
            "HTTP://host/a.xml",
            "file:///C:/a.xml",
            "file:C:\\a.xml",
            "res://x.dll/a",
            "mk:@MSITStore:a.chm::/b.htm",
            "foo:bar",
            "ab:c",
            "x-y.z+1:q",
            "http:",
        ] {
            assert!(has_scheme(&w(url)), "{url}");
        }
        for path in [
            ".\\resources\\Effects.xml",
            "C:\\WINDOWS\\WIN.INI",
            "a:b",
            "",
        ] {
            assert!(!has_scheme(&w(path)), "{path}");
        }
    }

    /// The probe's UrlUnescapeW cases on Windows 98 SE.
    #[test]
    fn unescaping_takes_out_two_digit_escapes() {
        let u = |s: &str, extra| String::from_utf16(&unescape(&w(s), extra)).unwrap();
        assert_eq!(u("a%20b%41%7e", true), "a bA~");
        assert_eq!(u("a%2", true), "a%2");
        assert_eq!(u("a%zzb%", true), "a%zzb%");
        assert_eq!(u("a%25b", true), "a%b");
        assert_eq!(u("a%e9b", true), "a\u{e9}b");
        assert_eq!(u("a+b", true), "a+b");
        assert_eq!(u("a%20b?c%20d#e%20f", true), "a b?c d#e f");
        assert_eq!(u("a%20b?c%20d#e%20f", false), "a b?c%20d#e%20f");
        assert_eq!(u("a%20b#e%20f", false), "a b#e%20f");
    }

    /// The probe's UrlCreateFromPathW cases on Windows 98 SE.
    #[test]
    fn a_path_becomes_a_file_url() {
        let url = |p: &[u8]| String::from_utf8(file_url(p)).unwrap();
        assert_eq!(
            url(b"C:\\URLPROBE\\THERE.XML"),
            "file:///C:/URLPROBE/THERE.XML"
        );
        assert_eq!(
            url(b"C:\\Program Files\\a b.xml"),
            "file:///C:/Program%20Files/a%20b.xml"
        );
        assert_eq!(
            url(b"C:\\a#b%c&d?e;f=g+h'i~j.xml"),
            "file:///C:/a%23b%25c%26d%3Fe;f=g+h'i~j.xml"
        );
        assert_eq!(url(b"C:\\a\xe9b.xml"), "file:///C:/a%E9b.xml");
        assert_eq!(url(b"c:/a/b.xml"), "file:///c:/a/b.xml");
        assert_eq!(url(b"C:\\"), "file:///C:/");
        assert_eq!(
            url(b"\\\\server\\share\\a.xml"),
            "file://server/share/a.xml"
        );
        assert_eq!(url(b"SUB\\THERE.XML"), "file:SUB/THERE.XML");
        assert_eq!(url(b"http://host/a.xml"), "http://host/a.xml");
        assert_eq!(url(b"file:///C:/a.xml"), "file:///C:/a.xml");
        assert_eq!(url(b""), "file:");
    }

    /// The probe's PathCreateFromUrlW cases on Windows 98 SE.
    #[test]
    fn a_file_url_becomes_a_path() {
        let path = |u: &[u8]| url_file_path(u).map(|p| String::from_utf8(p).unwrap());
        let some = |p: &str| Some(p.to_string());
        assert_eq!(
            path(b"file:///C:/URLPROBE/THERE.XML"),
            some("C:\\URLPROBE\\THERE.XML")
        );
        assert_eq!(
            path(b"file:///C:/Program%20Files/a%20b.xml"),
            some("C:\\Program Files\\a b.xml")
        );
        assert_eq!(path(b"file://C:\\a\\b.xml"), some("C:\\a\\b.xml"));
        assert_eq!(path(b"file:C:/a/b.xml"), some("C:\\a\\b.xml"));
        assert_eq!(path(b"file:///C|/a/b.xml"), some("C:\\a\\b.xml"));
        assert_eq!(
            path(b"file://server/share/a.xml"),
            some("\\\\server\\share\\a.xml")
        );
        assert_eq!(path(b"file:///C:/a.xml#frag"), some("C:\\a.xml"));
        assert_eq!(path(b"FILE:///C:/a.xml"), some("C:\\a.xml"));
        assert_eq!(path(b"http://host/a.xml"), None);
        assert_eq!(path(b"C:\\a.xml"), None);
    }

    /// The probe's UrlIsW cases on Windows 98 SE, kinds 0 to 6.
    #[test]
    fn kinds_of_urls() {
        let kinds = |u: &str| {
            (0..7)
                .map(|k| u8::from(url_is(&w(u), k)))
                .collect::<Vec<_>>()
        };
        assert_eq!(kinds("file:///C:/a.xml"), [1, 0, 0, 1, 0, 0, 0]);
        assert_eq!(kinds("file:///C:/dir/"), [1, 0, 0, 1, 0, 1, 0]);
        assert_eq!(kinds("http://host/a.xml?q=1"), [1, 0, 0, 0, 0, 0, 1]);
        assert_eq!(kinds("mailto:a@b"), [1, 1, 0, 0, 0, 0, 0]);
        assert_eq!(kinds("C:\\a.xml"), [0, 0, 0, 0, 0, 0, 0]);
    }

    /// The probe's UrlGetLocationW cases on Windows 98 SE.
    #[test]
    fn the_location_is_the_first_hash_of_a_url() {
        let at = |u: &str| location_at(&w(u));
        assert_eq!(at("http://host/a.xml#frag"), Some(17));
        assert_eq!(at("http://host/a.xml?q#frag"), Some(19));
        assert_eq!(at("http://host/a.xml"), None);
        assert_eq!(at("file:///C:/a.xml#frag"), Some(16));
        assert_eq!(at("C:\\a.xml#b"), None);
    }

    #[test]
    fn the_extension_is_the_last_dot_of_the_last_part() {
        fn ext(p: &str) -> &str {
            &p[extension_at(p.as_bytes())..]
        }
        assert_eq!(ext("C:\\GAMES\\SETUP.EXE"), ".EXE");
        assert_eq!(ext("a.tar.gz"), ".gz");
        assert_eq!(ext("C:\\DIR.X\\FILE"), "");
        assert_eq!(ext("file. name"), "");
        assert_eq!(ext("noext"), "");
        assert_eq!(ext(""), "");
    }

    #[test]
    fn the_file_name_is_the_last_part() {
        fn name(p: &str) -> &str {
            &p[file_name_at(p.as_bytes())..]
        }
        assert_eq!(name("C:\\GAMES\\SETUP.EXE"), "SETUP.EXE");
        assert_eq!(name("C:SETUP.EXE"), "SETUP.EXE");
        assert_eq!(name("D:/x/y.txt"), "y.txt");
        assert_eq!(name("file:///C:/a/b.xml"), "b.xml");
        assert_eq!(name("C:\\GAMES\\"), "GAMES\\");
        assert_eq!(name("C:\\"), "C:\\");
        assert_eq!(name("SETUP.EXE"), "SETUP.EXE");
        assert_eq!(name(""), "");
    }

    #[test]
    fn roots_and_unc_paths() {
        for root in ["\\", "C:\\", "\\\\server", "\\\\server\\share"] {
            assert!(is_root(root.as_bytes()), "{root}");
        }
        for other in ["", "C:", "C:\\X", "\\X", "\\\\server\\share\\dir", "X"] {
            assert!(!is_root(other.as_bytes()), "{other}");
        }
        assert!(is_unc(b"\\\\server\\share"));
        assert!(is_unc(b"\\\\"));
        assert!(!is_unc(b"\\\\?\\C:\\"));
        assert!(!is_unc(b"C:\\"));
    }

    /// The probe's StrCmp cases on Windows 98 SE: the Unicode forms sort
    /// the whole strings, the ANSI N forms the first characters that
    /// differ.
    #[test]
    fn str_cmp_sorts_as_windows_98_does() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let whole = |a: &str, b: &str, nocase| kernel32::compare_units(nocase, &w(a), &w(b));
        let chars = |a: &str, b: &str, nocase| by_character(&w(a), &w(b), nocase);
        for (a, b, with_case, without_case) in [
            ("abc", "abc", Equal, Equal),
            ("abc", "abd", Less, Less),
            ("abc", "ABC", Less, Equal),
            ("ABC", "abd", Less, Less),
            ("a-b", "ab", Greater, Greater),
            ("abcd", "abc", Greater, Greater),
            ("abcd", "ABC", Greater, Greater),
            ("a", "b", Less, Less),
            ("\u{e9}", "f", Less, Less),
            ("\u{e9}", "\u{c9}", Less, Equal),
            ("_", "a", Less, Less),
        ] {
            assert_eq!(whole(a, b, false), with_case, "StrCmpW({a:?}, {b:?})");
            assert_eq!(whole(a, b, true), without_case, "StrCmpIW({a:?}, {b:?})");
        }
        for (a, b, with_case, without_case) in [
            ("abc", "abc", Equal, Equal),
            ("abc", "abd", Less, Less),
            ("abc", "ABC", Less, Equal),
            ("ABC", "abd", Greater, Less),
            ("a-b", "ab", Less, Less),
            ("abcd", "ABC", Less, Greater),
            ("\u{e9}", "f", Less, Less),
            ("\u{e9}", "\u{c9}", Less, Equal),
            ("_", "a", Less, Less),
        ] {
            assert_eq!(chars(a, b, false), with_case, "StrCmpNA({a:?}, {b:?})");
            assert_eq!(chars(a, b, true), without_case, "StrCmpNIA({a:?}, {b:?})");
        }
        assert_eq!(positive_count(0), None);
        assert_eq!(positive_count(u32::MAX), None);
        assert_eq!(positive_count(3), Some(3));
    }

    #[test]
    fn removing_the_file_spec_keeps_the_root() {
        assert_eq!(cut("C:\\GAMES\\SETUP.EXE"), Some("C:\\GAMES"));
        assert_eq!(cut("C:\\SETUP.EXE"), Some("C:\\"));
        assert_eq!(cut("C:\\GAMES\\"), Some("C:\\GAMES"));
        assert_eq!(cut("C:SETUP.EXE"), Some("C:"));
        assert_eq!(cut("\\SETUP.EXE"), Some("\\"));
        assert_eq!(cut("\\\\server\\share"), Some("\\\\server"));
        assert_eq!(cut("\\\\server"), Some("\\\\"));
        assert_eq!(cut("SETUP.EXE"), Some(""));
        assert_eq!(cut("C:\\"), None);
        assert_eq!(cut("\\"), None);
        assert_eq!(cut(""), None);
    }

    #[test]
    fn stripping_to_the_root() {
        assert_eq!(strip("C:\\GAMES\\SIMS2\\SETUP.EXE"), (true, "C:\\"));
        assert_eq!(strip("C:\\GAMES"), (true, "C:\\"));
        assert_eq!(
            strip("\\\\server\\share\\dir\\f"),
            (true, "\\\\server\\share")
        );
        assert_eq!(strip("\\dir\\f"), (true, "\\"));
        assert_eq!(strip("C:\\"), (true, "C:\\"));
        assert_eq!(strip("C:"), (false, "C:"));
        assert_eq!(strip("GAMES\\X"), (false, ""));
    }
}
