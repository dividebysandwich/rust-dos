//! Internet shortcuts: the InternetShortcut class
//! (CLSID_InternetShortcut), whose objects hold a URL and save it as a
//! .url file, a profile with an `[InternetShortcut]` section. Setups make
//! them for a publisher's web site in the Start Menu. InstallShield 5's
//! _WUTL951.DLL makes one, and releases it, only to see whether the class
//! is there, and Final Fantasy VIII's setup stops at that point when it
//! isn't: it then never runs the EAX installer.
//!
//! On Windows 98 SE, Internet Explorer's SHDOCVW.DLL serves the class;
//! here SHELL32 does, as the object is a shell link (link.rs) with two
//! more interfaces, IUniformResourceLocatorA and W. What the class does
//! follows fixtures/probe-internet-shortcut, run on Windows 98 SE in
//! 86Box:
//!
//! - SetURL takes a URL with a scheme as it is, and adds the "/" a host
//!   alone lacks. Without a scheme it fails with URL_E_INVALID_SYNTAX,
//!   unless the guess flag is set: "www." then gets "http://" and "ftp."
//!   "ftp://", and a name without either gets "http://" if the default
//!   flag is set too. A path names a file ("file:///C:/WINDOWS"), and
//!   NULL takes the URL away. The empty string gives the current
//!   directory if the URL is a file: one, fails if it is another, and
//!   changes nothing if there is none.
//! - Save writes, with WritePrivateProfileString's rules, the URL if it
//!   changed since the last save, and always `Modified`: the time of the
//!   last change (SetURL or one of IShellLinkA's setters, even one that
//!   left the value as it was), 0 if none, as a FILETIME's bytes in hex
//!   with their checksum. Every save leaves the object clean, whether it
//!   remembers the file or not. It answers S_OK when the folder isn't
//!   there.
//! - Load only names the current file: the URL stays as it was, and a
//!   file that isn't there loads too.
//! - IShellLinkA's GetPath and SetPath read and set the URL.
//!
//! The object also gives IPersistStream on Windows 98 SE, which this one
//! doesn't have.

use super::link::{self, Link};
use crate::cpu::Cpu;
use crate::win32::com::{self, E_INVALIDARG, E_POINTER, Guid, IID_IUNKNOWN, S_FALSE, S_OK};
use crate::win32::kernel32::{self, files};

pub const CLSID_INTERNET_SHORTCUT: Guid = Guid::new(
    0xFBF2_3B40,
    0xE3F0,
    0x101B,
    [0x84, 0x88, 0x00, 0xAA, 0x00, 0x3E, 0x56, 0xF8],
);
const IID_IUNIFORMRESOURCELOCATORA: Guid = Guid::new(
    0xFBF2_3B80,
    0xE3F0,
    0x101B,
    [0x84, 0x88, 0x00, 0xAA, 0x00, 0x3E, 0x56, 0xF8],
);
const IID_IUNIFORMRESOURCELOCATORW: Guid = Guid::new(
    0xCABB_0DA0,
    0xDA57,
    0x11CF,
    [0x99, 0x74, 0x00, 0x20, 0xAF, 0xD7, 0x97, 0x62],
);

/// URL_E_INVALID_SYNTAX: SetURL's answer to a URL it can't read.
const URL_E_INVALID_SYNTAX: u32 = 0x8004_1001;
/// SetURL's flags: guess the scheme, and use the default one.
const IURL_SETURL_FL_GUESS_PROTOCOL: u32 = 1;
const IURL_SETURL_FL_USE_DEFAULT_PROTOCOL: u32 = 2;
const E_NOTIMPL: u32 = 0x8000_4001;

/// What an Internet shortcut has besides a link's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcut {
    pub url: Option<String>,
    /// Something changed since the shortcut was last saved.
    pub dirty: bool,
    /// The URL changed since the shortcut was last saved.
    pub url_changed: bool,
    /// The FILETIME of the last change, 0 before one.
    pub modified: u64,
}

crate::state_fields!(Shortcut { url, dirty, url_changed, modified });

/// The class's create: a new shortcut, as the interface `iid` at `out`.
pub fn create(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    link::make(cpu, iid, out, Some(Shortcut::default()))
}

/// The vtable of the interface `iid` that only a shortcut has, or its
/// IUnknown.
pub(super) fn interface_for(iid: &Guid) -> Option<usize> {
    if *iid == IID_IUNKNOWN || *iid == IID_IUNIFORMRESOURCELOCATORA {
        Some(link::URL_LOCATOR)
    } else if *iid == IID_IUNIFORMRESOURCELOCATORW {
        Some(link::URL_LOCATOR_W)
    } else {
        None
    }
}

fn shortcut(cpu: &mut Cpu, id: usize) -> Option<&mut Shortcut> {
    link::links(cpu)[id].as_mut()?.shortcut.as_mut()
}

/// The shortcut the interface `this` is of.
fn shortcut_id(cpu: &mut Cpu, this: u32) -> Option<usize> {
    let id = link::link_id(cpu, this)?;
    shortcut(cpu, id)?;
    Some(id)
}

/// The URL SetURL makes of `given` with `flags`, or None if it can't
/// read it. The empty string isn't one: `store` reads it.
fn canonical(given: &str, flags: u32) -> Option<String> {
    let b = given.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
        || given.starts_with("\\\\")
    {
        return Some(file_url(given));
    }
    if let Some(colon) = given.find(':')
        && colon >= 2
        && given[..colon]
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
        && given.as_bytes()[0].is_ascii_alphabetic()
    {
        return Some(with_root(given.to_string()));
    }
    if flags & IURL_SETURL_FL_GUESS_PROTOCOL == 0 {
        return None;
    }
    let lower = given.to_ascii_lowercase();
    let url = if lower.starts_with("www.") {
        format!("http://{given}")
    } else if lower.starts_with("ftp.") {
        format!("ftp://{given}")
    } else if flags & IURL_SETURL_FL_USE_DEFAULT_PROTOCOL != 0 {
        format!("http://{given}")
    } else {
        return None;
    };
    Some(with_root(url))
}

/// A URL of a scheme with a host ("http://host") with the "/" that
/// names the host's root added where the host ends, if no path follows
/// it: before a query or a fragment ("http://host?q" is "http://host/?q").
fn with_root(url: String) -> String {
    // Only a "://" right after the scheme starts a host: one later, as in
    // "mailto:a@b.c?body=http://d", is part of the rest.
    let Some((scheme, rest)) = url
        .split_once("://")
        .filter(|(s, _)| !s.contains(':'))
    else {
        return url;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if end == 0 || rest[end..].starts_with('/') {
        return url;
    }
    format!("{scheme}://{}/{}", &rest[..end], &rest[end..])
}

/// The file: URL of the DOS path `path`: "file:///C:/WINDOWS", and
/// "file://server/share" for a UNC path.
fn file_url(path: &str) -> String {
    match path.strip_prefix("\\\\") {
        Some(unc) => format!("file://{}", unc.replace('\\', "/")),
        None => format!("file:///{}", path.replace('\\', "/")),
    }
}

/// IUniformResourceLocatorA::SetURL(this, url, flags).
pub fn set_url(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, url, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = shortcut_id(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let given = match url {
        0 => None,
        at => Some(link::text(cpu, at)?),
    };
    Some(store(cpu, id, given.as_deref(), flags))
}

/// IUniformResourceLocatorW::SetURL(this, url, flags).
pub fn set_url_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, url, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = shortcut_id(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let given = match url {
        0 => None,
        at => Some(link::wide(cpu, at).unwrap_or_default()),
    };
    Some(store(cpu, id, given.as_deref(), flags))
}

/// Set the shortcut `id`'s URL to what SetURL makes of `given` (None
/// takes it away): the HRESULT. The empty string gives the current
/// directory's file: URL when the URL is a file: one, fails when it is
/// another, and changes nothing without one, as on Windows 98 SE
/// (`urlsave.c` in fixtures/probe-internet-shortcut).
fn store(cpu: &mut Cpu, id: usize, given: Option<&str>, flags: u32) -> u32 {
    let url = match given {
        None => None,
        Some("") => match shortcut(cpu, id).and_then(|s| s.url.clone()) {
            None => return S_OK,
            Some(url) if url.starts_with("file:") => {
                Some(file_url(&files::current_directory(cpu)))
            }
            Some(_) => return URL_E_INVALID_SYNTAX,
        },
        Some(given) => match canonical(given, flags) {
            Some(url) => Some(url),
            None => return URL_E_INVALID_SYNTAX,
        },
    };
    changed(cpu, id);
    if let Some(s) = shortcut(cpu, id)
        && s.url != url
    {
        s.url = url;
        s.url_changed = true;
    }
    S_OK
}

/// Mark the link `id`, if it is an Internet shortcut, as changed now:
/// SetURL and IShellLinkA's setters do, even when they leave the value as
/// it was. Its `Modified` is then the time of this change. The urlsave
/// probe shows it for SetURL and SetWorkingDirectory on Windows 98 SE;
/// the other setters are taken to do the same until a probe shows
/// otherwise (#4121). A shell link is left as it was, its setters
/// reading no clock.
pub(super) fn changed(cpu: &mut Cpu, id: usize) {
    if shortcut(cpu, id).is_none() {
        return;
    }
    let now = kernel32::time::file_time_now(cpu);
    // Reading the clock marks the call as one that changes nothing but
    // RAM (`idle::pure_call`). This one changes the shortcut, which isn't
    // in RAM, so an idle proof mustn't follow it.
    crate::idle::not_pure(cpu);
    if let Some(s) = shortcut(cpu, id) {
        s.dirty = true;
        s.modified = now;
    }
}

/// GetURL(this, out): a copy of the URL in the task allocator, or NULL
/// and S_FALSE without one; `wide` for IUniformResourceLocatorW's.
fn get(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = shortcut_id(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    let Some(url) = shortcut(cpu, id)?.url.clone() else {
        com::write_out(cpu, out, 0);
        return Some(S_FALSE);
    };
    let bytes = crate::dosstr::to_bytes(&url);
    let at = if wide {
        let mut units = crate::win32::nls::ansi(cpu).decode(&bytes);
        units.push(0);
        let at = crate::win32::ole32::task_alloc(cpu, 2 * units.len() as u32);
        for (i, u) in units.iter().enumerate().filter(|_| at != 0) {
            cpu.bus.guest_write_16(at + 2 * i as u32, *u);
        }
        at
    } else {
        let at = crate::win32::ole32::task_alloc(cpu, bytes.len() as u32 + 1);
        if at != 0 {
            cpu.bus.guest_write_bytes(at, &bytes);
            cpu.bus.guest_write_8(at + bytes.len() as u32, 0);
        }
        at
    };
    com::write_out(cpu, out, at);
    Some(if at == 0 { com::E_OUTOFMEMORY } else { S_OK })
}

pub fn get_url(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, false)
}

pub fn get_url_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get(cpu, args, true)
}

/// InvokeCommand(this, info): opening the URL takes a web browser, which
/// the built-in Windows doesn't have.
pub fn invoke_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = shortcut_id(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = shortcut(cpu, id)?.url.clone().unwrap_or_default();
    cpu.bus
        .log_string(&format!("[W32] InternetShortcut: no browser opens {url}"));
    Some(E_NOTIMPL)
}

/// IShellLinkA::SetPath of a shortcut: its URL, as SetURL sets it with
/// no flags, so NULL takes it away as SetURL's NULL does.
pub(super) fn set_path(cpu: &mut Cpu, id: usize, args: &[u32]) -> Option<u32> {
    let given = match args[1] {
        0 => None,
        at => Some(link::text(cpu, at)?),
    };
    Some(store(cpu, id, given.as_deref(), 0))
}

/// IShellLinkA::GetPath of a shortcut: its URL.
pub(super) fn get_path(cpu: &mut Cpu, id: usize, buffer: u32, size: u32) -> Option<u32> {
    let url = shortcut(cpu, id)?.url.clone().unwrap_or_default();
    link::put(cpu, buffer, size, &url);
    Some(if url.is_empty() { S_FALSE } else { S_OK })
}

/// IPersistFile::Load of a shortcut: `file` becomes its current file.
pub(super) fn load(cpu: &mut Cpu, id: usize, file: String) -> Option<u32> {
    link::links(cpu)[id].as_mut()?.file = Some(file);
    Some(S_OK)
}

/// IPersistFile::Save of a shortcut to `file`, which becomes its current
/// file if `remember`. Either way the shortcut is clean after it.
pub(super) fn save(cpu: &mut Cpu, id: usize, file: String, remember: bool) -> Option<u32> {
    let Shortcut { url, url_changed, modified: when, .. } = shortcut(cpu, id)?.clone();
    let d = link::links(cpu)[id].as_ref()?.data.clone();
    let modified = modified(when);
    let path = files::full_path(cpu, &file);
    kernel32::update_profile(
        cpu,
        &crate::dosstr::to_bytes(&path),
        b"InternetShortcut",
        |lines| {
            if url_changed && let Some(url) = url {
                set(lines, "URL", url);
            }
            // What IShellLinkA's setters gave it, in this order, each only
            // when it isn't the default (fixtures/probe-internet-shortcut).
            if !d.directory.is_empty() {
                set(lines, "WorkingDirectory", d.directory);
            }
            if d.hotkey != 0 {
                set(lines, "Hotkey", d.hotkey.to_string());
            }
            if d.show != link::SW_SHOWNORMAL {
                set(lines, "ShowCommand", d.show.to_string());
            }
            if !d.icon.is_empty() {
                set(lines, "IconIndex", d.icon_index.to_string());
                set(lines, "IconFile", d.icon);
            }
            set(lines, "Modified", modified);
        },
    );
    let link: &mut Link = link::links(cpu)[id].as_mut()?;
    if remember {
        link.file = Some(file);
    }
    if let Some(s) = link.shortcut.as_mut() {
        s.dirty = false;
        s.url_changed = false;
    }
    Some(S_OK)
}

/// Set `key` to `value` among a profile section's `lines`, at the end if
/// it isn't there.
fn set(lines: &mut Vec<(String, Option<String>)>, key: &str, value: String) {
    match lines.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        Some((_, v)) => *v = Some(value),
        None => lines.push((key.to_string(), Some(value))),
    }
}

/// The `Modified` value of the FILETIME `ticks`: its eight bytes in hex,
/// then their sum's low byte, as every `Modified=` the probes saved has.
fn modified(ticks: u64) -> String {
    let bytes = ticks.to_le_bytes();
    let sum = bytes.iter().fold(0u8, |a, &b| a.wrapping_add(b));
    let mut text: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    text.push_str(&format!("{sum:02X}"));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What SetURL made of each string in fixtures/probe-internet-shortcut
    /// on Windows 98 SE.
    #[test]
    fn set_url_reads_urls_as_windows_98_se_does() {
        let cases: &[(&str, u32, Option<&str>)] = &[
            (
                "http://www.example.com/a b",
                0,
                Some("http://www.example.com/a b"),
            ),
            ("www.example.com", 0, None),
            ("www.example.com", 1, Some("http://www.example.com/")),
            ("ftp.example.com", 1, Some("ftp://ftp.example.com/")),
            ("example.com", 1, None),
            ("example.com", 2, None),
            ("example.com", 3, Some("http://example.com/")),
            ("mailto:a@example.com", 0, Some("mailto:a@example.com")),
            ("C:\\WINDOWS", 0, Some("file:///C:/WINDOWS")),
            ("www.example.com/x", 1, Some("http://www.example.com/x")),
            ("http://www.example.com", 0, Some("http://www.example.com/")),
            ("http://c.example/", 0, Some("http://c.example/")),
            ("http://example.com?id=1", 0, Some("http://example.com/?id=1")),
            ("http://example.com#top", 0, Some("http://example.com/#top")),
            (
                "mailto:a@example.com?body=see http://x.example",
                0,
                Some("mailto:a@example.com?body=see http://x.example"),
            ),
            (
                "\\\\server\\share\\f.htm",
                0,
                Some("file://server/share/f.htm"),
            ),
        ];
        for &(given, flags, want) in cases {
            assert_eq!(
                canonical(given, flags).as_deref(),
                want,
                "SetURL({given:?}, {flags})"
            );
        }
    }

    /// The `Modified` values of SAVED.URL and HAND.URL in the probe's
    /// output: the FILETIME's bytes and their checksum.
    #[test]
    fn modified_is_the_filetime_bytes_and_their_sum() {
        assert_eq!(modified(0x01DD_8AB8_608C_35C0), "C0358C60B88ADD0101");
        assert_eq!(modified(0x01DD_8AB8_632B_98C0), "C0982B63B88ADD0106");
        // A shortcut that never changed (urlsave.c's U1.URL).
        assert_eq!(modified(0), "000000000000000000");
    }
}
