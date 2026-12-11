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
/// CreateEventA's event. Windows 98 SE's reads the name as CreateEventA
/// does, an ANSI string at that address, so a Unicode name in ASCII
/// gives its first character, the bytes before the first zero.
fn create_event_wrap_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = match args[3] {
        0 => None,
        at => {
            let bytes = cpu.bus.guest_read_asciiz(at, 0x1_0000);
            if cpu.bus.guest_faulted() {
                return None;
            }
            Some(crate::dosstr::from_bytes(&bytes))
        }
    };
    Some(kernel32::create_event(cpu, args[1] != 0, args[2] != 0, name))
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
