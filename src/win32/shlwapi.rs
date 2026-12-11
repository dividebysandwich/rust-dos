//! SHLWAPI.DLL: the shell's light-weight helpers, which Internet
//! Explorer 4 brought and Windows 98 has (version 5.00.2614.3500 in
//! Windows 98 SE, from Internet Explorer 5). Windows 95 has it only once
//! Internet Explorer 4 is installed, so it is there under Windows 98
//! alone, as MSIMG32 is (`loader::from_windows_98`).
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
/// itself with URL_UNESCAPE_INPLACE, or else into `out`, which holds
/// `*count` characters with the zero. That gives S_OK and the length
/// without the zero in `*count`; a buffer too small is left as it is,
/// with E_POINTER and the length with the zero in `*count`. The probe
/// passed no NULL pointers; those give E_INVALIDARG.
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
    if out == 0 || count == 0 {
        return Some(E_INVALIDARG);
    }
    let room = cpu.bus.guest_read_32(count);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let len = plain.len() as u32;
    if len + 1 > room {
        cpu.bus.guest_write_32(count, len + 1);
        return Some(E_POINTER);
    }
    put_wide(cpu, out, &plain);
    cpu.bus.guest_write_32(count, len);
    Some(S_OK)
}

/// PathSearchAndQualifyW(path, out, room): the full path. A bare file
/// name is looked for where SearchPathA looks, and if it isn't found,
/// taken as in the current directory with ERROR_FILE_NOT_FOUND; any
/// other path is made full as GetFullPathNameA makes it. A path that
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
        kernel32::path::full_path(cpu, &name)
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
        for path in [".\\resources\\Effects.xml", "C:\\WINDOWS\\WIN.INI", "a:b", ""] {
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
