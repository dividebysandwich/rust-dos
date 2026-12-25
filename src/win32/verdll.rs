//! VERSION.DLL: the version resources of files, and the functions setup
//! programs install files with (VerFindFileA, VerInstallFileA).
//!
//! A file's version resource (VS_VERSIONINFO) is read from its PE or NE
//! resources, expanded first when COMPRESS.EXE packed the file. 32-bit
//! files keep it in Unicode; Windows 9x's GetFileVersionInfoA gives it
//! in the ANSI layout 16-bit files have, which VerQueryValueA reads
//! directly, so the strings it returns point into the block. Blocks in
//! the Unicode layout, as a program's LoadResource gives them, are read
//! too: their strings are converted into memory of the process heap.
//! The built-in DLLs aren't files, so their version resources are made
//! from a table, with Windows 95's versions.
//!
//! The walk of the blocks follows Wine's version/info.c, and
//! VerFindFileA and VerInstallFileA its install.c (LGPL 2.1 or later):
//!
//! Copyright 1996 Marcus Meissner
//! Copyright 1997 David Cuthbert
//! Copyright 1999 Ulrich Weigand
//! Copyright 2004, 2005 Juan Lang

use super::stubs::{Api, Conv, Dll};
use super::version::WindowsVersion;
use super::kernel32;
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "VERSION.DLL",
    base: 0xBFD0_0000,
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

/// The functions. Append only (see `stubs`). Windows 95 has the Unicode
/// ones as stubs that fail.
static APIS: &[Api] = &[
    stdcall("GetFileVersionInfoA", 1, 4, get_file_version_info),
    stdcall("GetFileVersionInfoSizeA", 2, 2, get_file_version_info_size),
    stdcall("GetFileVersionInfoSizeW", 3, 2, not_implemented),
    stdcall("GetFileVersionInfoW", 4, 4, not_implemented),
    stdcall("VerFindFileA", 6, 8, ver_find_file),
    stdcall("VerFindFileW", 7, 8, not_implemented),
    stdcall("VerInstallFileA", 8, 8, ver_install_file),
    stdcall("VerInstallFileW", 9, 8, not_implemented),
    stdcall("VerLanguageNameA", 10, 3, ver_language_name),
    stdcall("VerLanguageNameW", 11, 3, not_implemented),
    stdcall("VerQueryValueA", 12, 4, ver_query_value),
    stdcall("VerQueryValueW", 13, 4, not_implemented),
];

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// Error codes (GetLastError).
const ERROR_BAD_FORMAT: u32 = 11;
const ERROR_INVALID_DATA: u32 = 13;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_BAD_PATHNAME: u32 = 161;
const ERROR_RESOURCE_DATA_NOT_FOUND: u32 = 1812;

fn set_error(cpu: &mut Cpu, code: u32) {
    super::set_last_error(cpu, code);
}

fn not_implemented(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(FALSE)
}

/// The string at `at`, or None for a null pointer; Err(()) if a page
/// isn't there.
fn opt_string(cpu: &mut Cpu, at: u32) -> Result<Option<String>, ()> {
    if at == 0 {
        return Ok(None);
    }
    super::user32::string_at(cpu, at).map(Some).ok_or(())
}

/// A version resource as a file has it.
#[derive(Debug, PartialEq, Eq)]
pub enum Resource {
    /// A 32-bit file's, in Unicode.
    Unicode(Vec<u8>),
    /// A 16-bit file's, in ANSI.
    Ansi(Vec<u8>),
}

impl Resource {
    fn bytes(&self) -> &[u8] {
        match self {
            Resource::Unicode(b) | Resource::Ansi(b) => b,
        }
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Reads `len` bytes of a file at an offset: None where the file ends
/// first.
type Read<'a> = kernel32::ReadAt<'a>;

/// The version resource of the executable file `file`: Err with
/// ERROR_BAD_FORMAT for a file that isn't one, and
/// ERROR_RESOURCE_DATA_NOT_FOUND for one without it.
pub fn find_resource(file: &[u8]) -> Result<Resource, u32> {
    find_resource_in(&mut |at, len| file.get(at..at.checked_add(len)?).map(<[u8]>::to_vec))
}

/// As find_resource, for a file that `read` reads: only its headers,
/// its resource directory and the version resource itself, so a large
/// program costs no more than a small one.
fn find_resource_in(read: &mut Read) -> Result<Resource, u32> {
    if read(0, 2).as_deref() != Some(b"MZ") {
        return Err(ERROR_BAD_FORMAT);
    }
    let header = read(0x3C, 4)
        .and_then(|b| u32_at(&b, 0))
        .ok_or(ERROR_BAD_FORMAT)? as usize;
    match read(header, 2).as_deref() {
        Some(b"PE") => pe_resource(read, header)
            .map(Resource::Unicode)
            .ok_or(ERROR_RESOURCE_DATA_NOT_FOUND),
        Some(b"NE") => ne_resource(read, header)
            .map(Resource::Ansi)
            .ok_or(ERROR_RESOURCE_DATA_NOT_FOUND),
        Some(b"LE") => vxd_resource(read, header)
            .map(Resource::Ansi)
            .ok_or(ERROR_RESOURCE_DATA_NOT_FOUND),
        _ => Err(ERROR_BAD_FORMAT),
    }
}

/// RT_VERSION, and the name of the version resource.
const RT_VERSION: u16 = 16;
const VS_VERSION_INFO: u16 = 1;

/// Offset of the file offset and size of the Windows resource in an LE
/// header, followed by the device ID and DDK version.
pub(super) const VXD_VERSION_DIR: usize = 0xB8;
/// The ordinal type and name of the LE version resource.
pub(super) const VXD_VERSION_IDS: [u8; 6] = [
    0xFF,
    RT_VERSION as u8,
    0,
    0xFF,
    VS_VERSION_INFO as u8,
    0,
];
/// The version entry has a 6-byte type and name, flags and a data size.
pub(super) const VXD_VERSION_ENTRY_LEN: usize = 12;

/// The ANSI version resource in a Windows 9x LE virtual device file.
fn vxd_resource(read: &mut Read, le: usize) -> Option<Vec<u8>> {
    let dir = read(le.checked_add(VXD_VERSION_DIR)?, 8)?;
    let offset = u32_at(&dir, 0)? as usize;
    let size = u32_at(&dir, 4)? as usize;
    if offset == 0 || size < VXD_VERSION_ENTRY_LEN {
        return None;
    }
    let entry = read(offset, VXD_VERSION_ENTRY_LEN)?;
    if !entry.starts_with(&VXD_VERSION_IDS) {
        return None;
    }
    let len = u32_at(&entry, 8)? as usize;
    if len < 4 || len > size - VXD_VERSION_ENTRY_LEN || len > u16::MAX as usize {
        return None;
    }
    read(offset.checked_add(VXD_VERSION_ENTRY_LEN)?, len)
}

/// The version resource of a PE file whose header is at `pe`: of its
/// first language.
fn pe_resource(read: &mut Read, pe: usize) -> Option<Vec<u8>> {
    let head = read(pe, 24)?;
    let sections = u16_at(&head, 6)? as usize;
    let optional = u16_at(&head, 20)? as usize;
    let opt = pe + 24;
    // The resource directory is the third of the data directories.
    let dirs = match u16_at(&read(opt, 2)?, 0)? {
        0x10B => opt + 96,
        0x20B => opt + 112,
        _ => return None,
    };
    let resources = read(dirs + 16, 8)?;
    let rva = u32_at(&resources, 0)?;
    if u32_at(&resources, 4)? == 0 {
        return None;
    }
    let table = read(opt + optional, 40 * sections)?;
    // The file offset of an RVA, by the section it is in.
    let offset = |rva: u32| -> Option<usize> {
        (0..sections).find_map(|i| {
            let s = 40 * i;
            let (va, raw_size, raw) = (
                u32_at(&table, s + 12)?,
                u32_at(&table, s + 16)?,
                u32_at(&table, s + 20)?,
            );
            (rva >= va && rva - va < raw_size).then(|| (rva - va) as usize + raw as usize)
        })
    };
    let root = offset(rva)?;
    // An entry of the directory at `dir` (offset from the root): by id,
    // or the first one.
    let mut entry = |dir: usize, id: Option<u16>| -> Option<u32> {
        let head = read(root + dir, 16)?;
        let named = u16_at(&head, 12)? as usize;
        let ids = u16_at(&head, 14)? as usize;
        let entries = read(root + dir + 16, 8 * (named + ids))?;
        (0..named + ids).find_map(|i| {
            let name = u32_at(&entries, 8 * i)?;
            let matches = match id {
                Some(id) => i >= named && name == id as u32,
                None => true,
            };
            matches.then(|| u32_at(&entries, 8 * i + 4)).flatten()
        })
    };
    let names = entry(0, Some(RT_VERSION))?;
    let languages = entry((names & 0x7FFF_FFFF) as usize, Some(VS_VERSION_INFO))?;
    let data = entry((languages & 0x7FFF_FFFF) as usize, None)?;
    if data & 0x8000_0000 != 0 {
        return None;
    }
    let data = read(root + data as usize, 8)?;
    let (rva, size) = (u32_at(&data, 0)?, u32_at(&data, 4)? as usize);
    read(offset(rva)?, size)
}

/// The version resource of an NE file whose header is at `ne`.
fn ne_resource(read: &mut Read, ne: usize) -> Option<Vec<u8>> {
    let head = read(ne, 0x28)?;
    let table = ne + u16_at(&head, 0x24)? as usize;
    let end = ne + u16_at(&head, 0x26)? as usize;
    if end <= table {
        return None;
    }
    let types = read(table, end - table)?;
    let shift = u16_at(&types, 0)? as u32;
    let mut at = 2;
    while at < types.len() {
        let kind = u16_at(&types, at)?;
        if kind == 0 {
            return None;
        }
        let count = u16_at(&types, at + 2)? as usize;
        if kind == RT_VERSION | 0x8000 {
            let (offset, length) = (0..count).find_map(|i| {
                let info = at + 8 + 12 * i;
                if u16_at(&types, info + 6)? != VS_VERSION_INFO | 0x8000 {
                    return None;
                }
                // In units of 1 << shift: a damaged file's shift can be
                // too large to take.
                let units = |at: usize| usize::from(u16_at(&types, at)?).checked_shl(shift);
                Some((units(info)?, units(info + 2)?))
            })?;
            return read(offset, length);
        }
        at += 8 + 12 * count;
    }
    None
}

/// A node of a version resource: its key, value (and whether it is
/// text) and children.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
    pub text: bool,
    pub children: Vec<Node>,
}

fn align(n: usize) -> usize {
    (n + 3) & !3
}

/// The node of the Unicode layout at `at` in `b`: its header (length,
/// value length in characters for text, type), its key, the value and
/// the children, each 32-bit aligned from the node's start. None when
/// it doesn't fit.
fn parse_unicode(b: &[u8], at: usize, depth: u32) -> Option<Node> {
    let len = u16_at(b, at)? as usize;
    let value_len = u16_at(b, at + 2)? as usize;
    let text = u16_at(b, at + 4)? != 0;
    let end = (at + len).min(b.len());
    if len < 6 || depth > 8 {
        return None;
    }
    let mut key = Vec::new();
    let mut p = at + 6;
    while p + 1 < end {
        let c = u16_at(b, p)?;
        p += 2;
        if c == 0 {
            break;
        }
        key.extend(wide_to_ansi(&[c]));
    }
    p = at + align(p - at);
    let bytes = if text { 2 * value_len } else { value_len };
    let value_end = (p + bytes).min(end);
    let value = b.get(p..value_end.max(p)).unwrap_or_default();
    let value = if text && value_len != 0 {
        let chars: Vec<u16> = value
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&c| c != 0)
            .collect();
        let mut v = wide_to_ansi(&chars);
        v.push(0);
        v
    } else {
        value.to_vec()
    };
    let mut children = Vec::new();
    p = at + align(value_end.max(p) - at);
    while p + 6 <= end {
        let child_len = u16_at(b, p)? as usize;
        if child_len == 0 {
            break;
        }
        children.push(parse_unicode(b, p, depth + 1)?);
        p += align(child_len);
    }
    Some(Node {
        key,
        value,
        text,
        children,
    })
}

/// The node of the ANSI layout at `at`.
fn parse_ansi(b: &[u8], at: usize, depth: u32) -> Option<Node> {
    let len = u16_at(b, at)? as usize;
    let value_len = u16_at(b, at + 2)? as usize;
    let end = (at + len).min(b.len());
    if len < 4 || depth > 8 {
        return None;
    }
    let key_end = (at + 4..end).find(|&i| b[i] == 0).unwrap_or(end);
    let key = b[at + 4..key_end].to_vec();
    let p = at + align(key_end + 1 - at);
    let value_end = (p + value_len).min(end);
    let value = b.get(p..value_end.max(p)).unwrap_or_default().to_vec();
    let mut children = Vec::new();
    let mut p = at + align(value_end.max(p) - at);
    while p + 4 <= end {
        let child_len = u16_at(b, p)? as usize;
        if child_len == 0 {
            break;
        }
        children.push(parse_ansi(b, p, depth + 1)?);
        p += align(child_len);
    }
    Some(Node {
        key,
        value,
        text: false,
        children,
    })
}

/// The node in the ANSI layout, as Windows 9x's GetFileVersionInfoA
/// gives a 32-bit file's.
pub fn write_ansi(node: &Node) -> Vec<u8> {
    let mut b = vec![0u8; 4];
    b.extend_from_slice(&node.key);
    b.push(0);
    b.resize(align(b.len()), 0);
    b.extend_from_slice(&node.value);
    for child in &node.children {
        b.resize(align(b.len()), 0);
        b.extend(write_ansi(child));
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b[2..4].copy_from_slice(&(node.value.len() as u16).to_le_bytes());
    b
}

/// The node in the Unicode layout 32-bit files have. Its text is the
/// built-in DLLs' own, English in code page 1252.
pub fn write_unicode(node: &Node) -> Vec<u8> {
    let western = crate::win32::nls::CodePage::WESTERN;
    let mut b = vec![0u8; 6];
    for c in western.decode(&node.key).into_iter().chain([0]) {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.resize(align(b.len()), 0);
    let value_len = if node.text {
        let text = node.value.strip_suffix(&[0]).unwrap_or(&node.value);
        let wide = western.decode(text);
        for c in wide.iter().chain(&[0]) {
            b.extend_from_slice(&c.to_le_bytes());
        }
        wide.len() + 1
    } else {
        b.extend_from_slice(&node.value);
        node.value.len()
    };
    for child in &node.children {
        b.resize(align(b.len()), 0);
        b.extend(write_unicode(child));
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b[2..4].copy_from_slice(&(value_len as u16).to_le_bytes());
    b[4..6].copy_from_slice(&(node.text as u16).to_le_bytes());
    b
}

/// Unicode text in ANSI, a character each, '?' for those it lacks.
fn wide_to_ansi(chars: &[u16]) -> Vec<u8> {
    let text = String::from_utf16_lossy(chars);
    crate::dosstr::to_bytes(&text)
}

/// The tree of a version resource.
pub fn parse(resource: &Resource) -> Option<Node> {
    match resource {
        Resource::Unicode(b) => parse_unicode(b, 0, 0),
        Resource::Ansi(b) => parse_ansi(b, 0, 0),
    }
}

/// VS_FIXEDFILEINFO's signature, and its size.
const VS_FFI_SIGNATURE: u32 = 0xFEEF_04BD;
const FIXED_SIZE: usize = 52;

/// The version resource a built-in DLL has under `windows`: Windows 95's
/// version of the file unless the table says otherwise, with its name.
fn builtin_resource(name: &str, windows: WindowsVersion) -> Resource {
    let base = name.trim_end_matches(".DLL").trim_end_matches(".dll");
    Resource::Unicode(write_unicode(&builtin_node(
        name,
        base,
        windows,
        VOS_DOS_WINDOWS32,
        (VFT_DLL, 0),
    )))
}

/// VS_FIXEDFILEINFO's dwFileOS for a 16-bit and a 32-bit file, and its
/// dwFileType for a DLL and a driver.
const VOS_DOS_WINDOWS16: u32 = 0x0001_0001;
const VOS_DOS_WINDOWS32: u32 = 0x0001_0004;
/// dwFileOS of Windows 98 SE's REGSVR32.EXE, an NT file, and
/// dwFileType for a program.
const VOS_NT_WINDOWS32: u32 = 0x0004_0004;
const VFT_APP: u32 = 1;
const VFT_DLL: u32 = 2;
const VFT_DRV: u32 = 3;
const VFT_VXD: u32 = 5;

/// The DirectSound driver's virtual device ID, the file subtype of
/// Windows 98 SE's DSOUND.VXD and of those in the DirectX 7, 8.0 and
/// 9.0c runtimes (tests/win32/data/win98-directsound-vxd-version.txt).
pub(super) const DSOUND_VXD_DEVICE_ID: u16 = 0x357E;

/// DSOUND.VXD's version resource, with the version of the installed
/// DirectX as the DLLs have it (builtin_node). A DirectX runtime ships
/// the driver with its own version, as the probe above recorded: the
/// DirectX 7 runtime on Anakin's Speedway's disc has 4.07.00.0700, and
/// the game rejects Windows 98 SE's 4.06.03.0518 at startup (#3532).
pub(super) fn dsound_vxd_version(windows: WindowsVersion) -> Vec<u8> {
    write_ansi(&builtin_node(
        "DSOUND.VXD",
        "DSOUND",
        windows,
        VOS_DOS_WINDOWS16,
        (VFT_VXD, DSOUND_VXD_DEVICE_ID as u32),
    ))
}

/// The version resource, in the ANSI layout of 16-bit files, of the
/// built-in 16-bit module whose file is `file` ("MMSYSTEM.DLL",
/// "KRNL386.EXE"), as its file in the system directory has it
/// (win32/dll_files.rs): Windows 95's version, as the 32-bit DLLs'. A
/// driver is a VFT_DRV of its kind, the others VFT_DLL.
pub(crate) fn builtin16_version(file: &str, windows: WindowsVersion) -> Vec<u8> {
    let base = file.split('.').next().unwrap_or(file);
    // VFT2_DRV_KEYBOARD, _DISPLAY, _SYSTEM and _SOUND.
    let kind = match base.to_ascii_uppercase().as_str() {
        "KEYBOARD" => (VFT_DRV, 2),
        "DISPLAY" => (VFT_DRV, 4),
        "SYSTEM" => (VFT_DRV, 7),
        "SOUND" => (VFT_DRV, 9),
        // VFT2_DRV_INSTALLABLE: DirectX's DDRAW16.DLL (directx_files.rs),
        // as Windows 98 SE's is.
        "DDRAW16" => (VFT_DRV, 8),
        _ => (VFT_DLL, 0),
    };
    write_ansi(&builtin_node(file, base, windows, VOS_DOS_WINDOWS16, kind))
}

/// The tree of a built-in file's version resource: `name` the file's,
/// `base` the name without its extension, `os` the dwFileOS and `kind`
/// the dwFileType and dwFileSubtype.
fn builtin_node(
    name: &str,
    base: &str,
    windows: WindowsVersion,
    os: u32,
    kind: (u32, u32),
) -> Node {
    // Windows 95's own files are 4.00.950. DirectX's are those of the
    // DirectX the registry gives (version.rs): DirectX 8.0a and 9.0c give
    // the DLLs of their runtime their own version, as DxDiag shows them
    // on Windows 98 with 9.0c (DDRAW, DSOUND and DINPUT 4.09.00.0904).
    // DirectX's setups compare their files with these and replace those
    // that are missing or no newer than their own, so the files of
    // DirectX that have no functions here (directx_files.rs) have this
    // version too.
    let directx = super::version::directx(windows).file;
    let version: [u16; 4] = match base.to_ascii_uppercase().as_str() {
        "DDRAW" | "DSOUND" | "DINPUT" | "DPLAYX" | "D3D8" | "D3D9" | "DINPUT8" | "DPNET"
        | "DXDIAGN" => directx,
        "DMUSIC" | "DMIME" | "DMLOADER" | "DMSTYLE" | "DMBAND" | "DMCOMPOS" => directx,
        "D3DIM" | "D3DIM700" | "DDRAW16" | "DDHELP" => directx,
        // DirectPlay 8's NAT helpers in DirectX 9.0c are 4.09.00.0901, a
        // build older than its other files: the files in DirectX.cab of
        // the October 2006 redistributable, which its setup puts in
        // Windows 98 SE's system directory
        // (fixtures/probe-dpnh-win98).
        "DPNHPAST" | "DPNHUPNP" if directx == [4, 9, 0, 904] => [4, 9, 0, 901],
        "DPNHPAST" | "DPNHUPNP" => directx,
        // DirectX's file format library is DirectX 6.1's, 4.06.02.0436,
        // up to 9.0c: Windows 98 SE's copy and those in the cabinets of
        // DirectX 8.0a and 9.0c (October 2006) are one build, and the
        // setups of 8.0a and 9.0c leave Windows 98 SE's, of their own
        // version, in place (fixtures/probe-d3dxof-load-options,
        // dll-comparison.txt).
        "D3DXOF" => [4, 6, 2, 436],
        // DirectX 7 leaves DirectX 6.1's D3DRM.DLL as it is: Windows 98
        // SE and a Windows 95 OSR2.5 machine with DirectX 7 both have
        // 4.06.02.0436, newer than DirectX 3's and 5's setups' own.
        "D3DRM" => [4, 6, 2, 436],
        // DirectX 5 to 7 leave DirectX 3's DPLAY.DLL as it is: Windows 98
        // SE and a Windows 95 machine with DirectX 7 both have
        // 4.03.00.1096, of July 1997.
        "DPLAY" => [4, 3, 0, 1096],
        "COMCTL32" => [4, 70, 0, 1146],
        "OLE32" => [2, 10, 35, 35],
        "MSVCRT" => [6, 0, 8168, 0],
        // Windows 98 SE's MSVCIRT.DLL (forwarders.rs,
        // fixtures/probe-msvcirt-streams).
        "MSVCIRT" => [4, 20, 0, 6164],
        // Windows 98 SE's STREAMCI.DLL, with and without DirectX 9
        // (streamci.rs, fixtures/probe-streamci-setup).
        "STREAMCI" => [5, 0, 2020, 1],
        "GLIDE2X" => [2, 46, 0, 0],
        "GLIDE3X" => [3, 3, 0, 667],
        // Windows 98 SE's.
        "MSIMG32" => [5, 0, 1693, 1],
        // Windows 98 SE's SETUPAPI.DLL (setupapi.rs).
        "SETUPAPI" => [5, 0, 1671, 1],
        // And its WINTRUST.DLL (wintrust.rs).
        "WINTRUST" => [5, 131, 1877, 3],
        "IPHLPAPI" => [5, 0, 1717, 2],
        // Windows 98 SE's, from Internet Explorer 5.
        "SHLWAPI" | "WININET" | "SHFOLDER" | "MSXML" | "SHDOCVW" | "URLMON" => [5, 0, 2614, 3500],
        "CTL3D32" => [2, 31, 0, 0],
        // Its IEXPLORE.EXE (iexplore.rs, fixtures/probe-iexplore-exe).
        "IEXPLORE" => [5, 0, 2614, 3500],
        "MSACM32" | "DCIMAN32" | "AVICAP32" if windows.is_98() => [4, 3, 0, 1998],
        // Its two ADPCM codecs (msacm32/codec_files.rs), as Windows 98
        // SE has them in its system directory.
        "MSADP32" | "IMAADP32" if windows.is_98() => [4, 3, 0, 1998],
        // The 16-bit AVIFILE.DLL and MSVIDEO.DLL (win16/vfw.rs).
        "AVIFILE" | "MSVIDEO" if windows.is_98() => [4, 3, 0, 1998],
        "IMM32" | "NTDLL" if windows.is_98() => [4, 10, 0, 1998],
        // DirectX 6.1's DirectShow, as Windows 98 SE has it.
        "QUARTZ" => [6, 1, 5, 319],
        "AMSTREAM" => [6, 1, 5, 217],
        // Windows 98 SE's Rich Edit 1.0.
        "RICHED32" => [4, 0, 834, 839],
        // And its Rich Edit 2.0.
        "RICHED20" => [5, 0, 152, 0],
        // Windows 98 SE's REGSVR32.EXE, a file of Windows 2000's.
        "REGSVR32" => [5, 0, 1586, 1],
        _ => [4, 0, 0, 950],
    };
    let text = match version {
        [4, 0, 0, 950] => "4.00.950".to_string(),
        [5, 0, 1693, 1] => "5.00.1693.1".to_string(),
        [5, 0, 1671, 1] => "5.00.1671.1".to_string(),
        [5, 0, 1717, 2] => "5.00.1717.2".to_string(),
        [5, 131, 1877, 3] => "5.131.1877.3".to_string(),
        [5, 0, 1586, 1] => "5.00.1586.1".to_string(),
        [4, 3, 0, 1998] => "4.03.1998".to_string(),
        [4, 10, 0, 1998] => "4.10.1998".to_string(),
        [a, b, c, d] => format!("{}.{:02}.{:02}.{:04}", a, b, c, d),
    };
    let ms = (version[0] as u32) << 16 | version[1] as u32;
    let ls = (version[2] as u32) << 16 | version[3] as u32;
    let mut fixed = Vec::with_capacity(FIXED_SIZE);
    // Signature, structure version, file and product versions, flags
    // mask, flags, the system, the type and subtype, no date.
    let words = [
        VS_FFI_SIGNATURE,
        0x0001_0000,
        ms,
        ls,
        ms,
        ls,
        0x3F,
        0,
        os,
        kind.0,
        kind.1,
        0,
        0,
    ];
    for w in words {
        fixed.extend_from_slice(&w.to_le_bytes());
    }
    let string = |key: &str, value: &str| Node {
        key: key.as_bytes().to_vec(),
        value: [value.as_bytes(), &[0]].concat(),
        text: true,
        children: Vec::new(),
    };
    let file = name.to_ascii_uppercase();
    // US English in code page 1252, or in Unicode (1200) for the files
    // whose real version resource has it: Windows 98 SE's IEXPLORE.EXE
    // (fixtures/probe-iexplore-exe) and IPHLPAPI.DLL
    // (tests/win32/data/getadaptersinfo).
    let code_page: u16 = match base.to_ascii_uppercase().as_str() {
        "IEXPLORE" | "IPHLPAPI" => 1200,
        _ => 1252,
    };
    let strings = Node {
        key: format!("0409{code_page:04X}").into_bytes(),
        text: true,
        children: vec![
            string(
                "FileDescription",
                &format!("{} (built into rust-dos)", base),
            ),
            string("FileVersion", &text),
            string("InternalName", base),
            string("OriginalFilename", &file),
            string("ProductVersion", &text),
        ],
        ..Node::default()
    };
    Node {
        key: b"VS_VERSION_INFO".to_vec(),
        value: fixed,
        text: false,
        children: vec![
            Node {
                key: b"StringFileInfo".to_vec(),
                text: true,
                children: vec![strings],
                ..Node::default()
            },
            Node {
                key: b"VarFileInfo".to_vec(),
                text: true,
                children: vec![Node {
                    key: b"Translation".to_vec(),
                    value: [0x0409u16, code_page]
                        .iter()
                        .flat_map(|w| w.to_le_bytes())
                        .collect(),
                    ..Node::default()
                }],
                ..Node::default()
            },
        ],
    }
}

/// The version resource of the built-in DLL `name`, as its file in the
/// system directory has it (dll_files.rs).
pub(super) fn builtin_version(name: &str, windows: WindowsVersion) -> Vec<u8> {
    match builtin_resource(name, windows) {
        Resource::Unicode(b) | Resource::Ansi(b) => b,
    }
}

/// The version resource of the built-in program `name` (REGSVR32.EXE),
/// as its file in the system directory has it (dll_files.rs). Windows
/// 98 SE's REGSVR32.EXE is 5.00.1586.1, a VFT_APP of VOS_NT_WINDOWS32,
/// and setups and Wine's version tests read it.
pub(super) fn builtin_program_version(name: &str, windows: WindowsVersion) -> Vec<u8> {
    let base = name.trim_end_matches(".EXE").trim_end_matches(".exe");
    write_unicode(&builtin_node(
        name,
        base,
        windows,
        VOS_NT_WINDOWS32,
        (VFT_APP, 0),
    ))
}

/// The version resource of the ACM codec file `name` (MSADP32.ACM) that
/// the system directory shows (msacm32/codec_files.rs): an installable
/// driver of VOS_DOS_WINDOWS32, VFT_DRV with VFT2_DRV_INSTALLABLE, as
/// Windows 98 SE's codecs are.
pub(super) fn acm_codec_version(name: &str, windows: WindowsVersion) -> Vec<u8> {
    let base = name.split('.').next().unwrap_or(name);
    write_unicode(&builtin_node(name, base, windows, VOS_DOS_WINDOWS32, (VFT_DRV, 8)))
}

/// The version resource of DirectX's 32-bit file `name` (D3DIM.DLL,
/// DDHELP.EXE) that the system directory shows (directx_files.rs): a
/// VFT_DLL or, for a program, a VFT_APP of VOS_DOS_WINDOWS32, with the
/// version of the DirectX the registry gives. The NAT helpers, 32-bit
/// DLLs too, give VOS_DOS_WINDOWS16 as the real ones do
/// (fixtures/probe-dpnh-win98).
pub(super) fn directx_file_version(name: &str, windows: WindowsVersion) -> Vec<u8> {
    let (base, kind) = match name.split_once('.') {
        Some((base, ext)) if ext.eq_ignore_ascii_case("EXE") => (base, VFT_APP),
        Some((base, _)) => (base, VFT_DLL),
        None => (name, VFT_DLL),
    };
    let os = match base.to_ascii_uppercase().as_str() {
        "DPNHPAST" | "DPNHUPNP" => VOS_DOS_WINDOWS16,
        _ => VOS_DOS_WINDOWS32,
    };
    write_unicode(&builtin_node(name, base, windows, os, (kind, 0)))
}

/// The version resource of the file `name` names: a file on disk, found
/// where OpenFile looks, or a built-in DLL; or the error.
fn file_resource(cpu: &mut Cpu, name: &str) -> Result<Resource, u32> {
    match kernel32::search_file(cpu, name) {
        Some(path) => {
            // Only the parts of the file the resource is in, unless
            // COMPRESS.EXE packed it, which needs it all to expand.
            let found = kernel32::read_path_parts(cpu, &path, |read| {
                match read(0, 14).as_deref().and_then(super::kernel32::lz::header) {
                    Some((b'A', _, _)) => None,
                    _ => Some(find_resource_in(read)),
                }
            })?;
            match found {
                Some(found) => found,
                None => {
                    let (bytes, _, _) = kernel32::read_path(cpu, &path)?;
                    find_resource(&super::kernel32::lz::expand(&bytes[14..]))
                }
            }
        }
        None => {
            let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
            let dir = &name[..name.len() - file.len()];
            let dir = dir.trim_end_matches(['\\', '/']);
            let system = dir.is_empty()
                || dir.eq_ignore_ascii_case(super::loader::SYSTEM_DIR)
                || dir.eq_ignore_ascii_case(super::loader::WINDOWS_DIR);
            // As LoadLibrary finds it (MSIMG32, SHLWAPI, WININET,
            // SHFOLDER and MSXML from Windows 98 on).
            let file_name = super::loader::module_file_name(file);
            let shown = |&i: &usize| !super::dll_files::has_no_file(super::stubs::DLLS[i].name);
            match super::loader::builtin_for(&cpu.bus, &file_name).filter(shown) {
                Some(i) if system && !file.is_empty() => {
                    let windows = super::version::shown(&cpu.bus.win32);
                    Ok(builtin_resource(super::stubs::DLLS[i].name, windows))
                }
                _ => Err(not_found(cpu, name)),
            }
        }
    }
}

/// The error for a file that can't be found: its directory isn't there
/// either (ERROR_PATH_NOT_FOUND), or it is (ERROR_FILE_NOT_FOUND).
fn not_found(cpu: &mut Cpu, name: &str) -> u32 {
    let full = kernel32::full_path(cpu, name);
    let dir = match full.rfind('\\') {
        Some(i) if i <= 2 => &full[..3],
        Some(i) => &full[..i],
        None => &full,
    };
    if cpu.bus.disk.is_directory(&kernel32::dos_path(dir)) {
        2
    } else {
        3
    }
}

/// The resource of the file at `name`, for the two functions that read
/// it: None with the last error set.
fn resource_arg(cpu: &mut Cpu, name: u32) -> Option<Option<Resource>> {
    let Ok(name) = opt_string(cpu, name) else {
        return None;
    };
    let Some(name) = name else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(None);
    };
    if name.is_empty() {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(None);
    }
    match file_resource(cpu, &name) {
        Ok(resource) => Some(Some(resource)),
        Err(code) => {
            set_error(cpu, code);
            Some(None)
        }
    }
}

/// GetFileVersionInfoSizeA(name, handle): the size of the file's version
/// resource, which GetFileVersionInfoA needs room for; 0 with the error.
/// The handle is 0.
fn get_file_version_info_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, handle] = args else {
        unreachable!()
    };
    if handle != 0 && !super::com::write_out(cpu, handle, 0) {
        return None;
    }
    let Some(resource) = resource_arg(cpu, name)? else {
        return Some(0);
    };
    Some(resource.bytes().len() as u32)
}

/// GetFileVersionInfoA(name, handle, size, data): the file's version
/// resource in the ANSI layout, cut to `size` bytes.
fn get_file_version_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, _, size, data] = args else {
        unreachable!()
    };
    if data == 0 {
        set_error(cpu, ERROR_INVALID_DATA);
        return Some(FALSE);
    }
    let Some(resource) = resource_arg(cpu, name)? else {
        return Some(FALSE);
    };
    let bytes = match &resource {
        Resource::Ansi(b) => b.clone(),
        Resource::Unicode(_) => match parse(&resource) {
            Some(node) => write_ansi(&node),
            None => resource.bytes().to_vec(),
        },
    };
    let n = bytes.len().min(size as usize);
    if !cpu.bus.guest_probe(data, n, true) {
        return None;
    }
    cpu.bus.guest_write_bytes(data, &bytes[..n]);
    Some(TRUE)
}

/// Where a node's value is in its block, and how long VerQueryValueA
/// says it is: the place of the value and its length field.
struct Found {
    value: usize,
    len: u32,
    /// For a text value of the Unicode layout: the text in ANSI.
    text: Option<Vec<u8>>,
}

/// The value at the path `path` of the block `b`, walked in its layout.
fn query(b: &[u8], path: &[u8], unicode: bool) -> Option<Found> {
    let mut at = 0usize;
    for part in path.split(|&c| c == b'\\').filter(|p| !p.is_empty()) {
        at = children(b, at, unicode)?
            .into_iter()
            .find(|&child| key_of(b, child, unicode).eq_ignore_ascii_case(part))?;
    }
    let (value, len, text) = value_of(b, at, unicode)?;
    let text = (text && len != 0).then(|| {
        let chars: Vec<u16> = b
            .get(value..)
            .unwrap_or_default()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take(len as usize)
            .take_while(|&c| c != 0)
            .collect();
        let mut ansi = wide_to_ansi(&chars);
        ansi.push(0);
        ansi
    });
    let len = text.as_ref().map_or(len, |t| t.len() as u32);
    Some(Found { value, len, text })
}

/// The key of the node at `at`.
fn key_of(b: &[u8], at: usize, unicode: bool) -> Vec<u8> {
    if unicode {
        let chars: Vec<u16> = (0..)
            .map_while(|i| u16_at(b, at + 6 + 2 * i))
            .take_while(|&c| c != 0)
            .collect();
        wide_to_ansi(&chars)
    } else {
        b[(at + 4).min(b.len())..]
            .iter()
            .copied()
            .take_while(|&c| c != 0)
            .collect()
    }
}

/// The place of the value of the node at `at`, its length field, and
/// whether it is Unicode text.
fn value_of(b: &[u8], at: usize, unicode: bool) -> Option<(usize, u32, bool)> {
    let value_len = u16_at(b, at + 2)? as u32;
    if unicode {
        let text = u16_at(b, at + 4)? != 0;
        let mut p = at + 6;
        while u16_at(b, p)? != 0 {
            p += 2;
        }
        Some((at + align(p + 2 - at), value_len, text))
    } else {
        let mut p = at + 4;
        while *b.get(p)? != 0 {
            p += 1;
        }
        Some((at + align(p + 1 - at), value_len, false))
    }
}

/// The places of the children of the node at `at`.
fn children(b: &[u8], at: usize, unicode: bool) -> Option<Vec<usize>> {
    let len = u16_at(b, at)? as usize;
    let end = (at + len).min(b.len());
    let (value, value_len, text) = value_of(b, at, unicode)?;
    let bytes = if unicode && text {
        2 * value_len as usize
    } else {
        value_len as usize
    };
    let mut p = at + align(value + bytes - at);
    let mut found = Vec::new();
    while p + 4 <= end {
        let child = u16_at(b, p)? as usize;
        if child == 0 {
            break;
        }
        found.push(p);
        p += align(child);
    }
    Some(found)
}

/// VerQueryValueA(block, path, out, length): the address of the value
/// at `path` ("\" for VS_FIXEDFILEINFO, "\VarFileInfo\Translation",
/// "\StringFileInfo\040904E4\FileVersion") and its length. When there
/// is none, Windows 9x leaves the last error as it was and the length
/// 0.
fn ver_query_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[block, path, out, length] = args else {
        unreachable!()
    };
    if block == 0 {
        return Some(FALSE);
    }
    let path = if path == 0 {
        b"\\".to_vec()
    } else {
        super::user32::bytes_at(cpu, path)?
    };
    if !cpu.bus.guest_probe(block, 6, false) {
        return None;
    }
    let size = cpu.bus.guest_read_16(block) as usize;
    let mut b = vec![0u8; size.max(6)];
    if !cpu.bus.guest_probe(block, b.len(), false) {
        return None;
    }
    cpu.bus.guest_read_bytes(block, &mut b);
    // The ANSI layout's key starts at 4, the Unicode one's type is there.
    let unicode = b[4] < b' ';
    let Some(found) = query(&b, &path, unicode) else {
        if length != 0 && !super::com::write_out(cpu, length, 0) {
            return None;
        }
        return Some(FALSE);
    };
    let at = match &found.text {
        Some(text) => match converted(cpu, block + found.value as u32, text) {
            Some(at) => at,
            None => return Some(FALSE),
        },
        None => block + found.value as u32,
    };
    if !super::com::write_out(cpu, out, at) {
        return None;
    }
    if length != 0 && !super::com::write_out(cpu, length, found.len) {
        return None;
    }
    Some(TRUE)
}

/// The address of `text`, the ANSI form of the Unicode value at
/// `from`: written over the value, which has room for it. None when the
/// block can't be written.
fn converted(cpu: &mut Cpu, from: u32, text: &[u8]) -> Option<u32> {
    if !cpu.bus.guest_probe(from, text.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(from, text);
    Some(from)
}

/// VerLanguageNameA(language, buffer, size): the language's name, as
/// much as fits; its length.
fn ver_language_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lang, buffer, size] = args else {
        unreachable!()
    };
    let name = language_name(lang as u16);
    if buffer == 0 || size == 0 {
        return Some(name.len() as u32);
    }
    let n = name.len().min(size as usize - 1);
    if !cpu.bus.guest_probe(buffer, n + 1, true) {
        return None;
    }
    cpu.bus
        .guest_write_bytes(buffer, &[&name.as_bytes()[..n], &[0]].concat());
    Some(n as u32)
}

/// The names of languages, by LANGID, as VERSION.DLL gives them.
fn language_name(lang: u16) -> &'static str {
    match lang {
        0x0000 => "Language Neutral",
        0x0401 => "Arabic",
        0x0402 => "Bulgarian",
        0x0403 => "Catalan",
        0x0404 => "Traditional Chinese",
        0x0405 => "Czech",
        0x0406 => "Danish",
        0x0407 => "German",
        0x0408 => "Greek",
        0x0409 => "English (United States)",
        0x040A => "Spanish (Traditional Sort)",
        0x040B => "Finnish",
        0x040C => "French",
        0x040D => "Hebrew",
        0x040E => "Hungarian",
        0x040F => "Icelandic",
        0x0410 => "Italian",
        0x0411 => "Japanese",
        0x0412 => "Korean",
        0x0413 => "Dutch",
        0x0414 => "Norwegian (Bokmal)",
        0x0415 => "Polish",
        0x0416 => "Portuguese (Brazil)",
        0x0418 => "Romanian",
        0x0419 => "Russian",
        0x041A => "Croatian",
        0x041B => "Slovak",
        0x041D => "Swedish",
        0x041F => "Turkish",
        0x0804 => "Simplified Chinese",
        0x0807 => "German (Switzerland)",
        0x0809 => "English (United Kingdom)",
        0x080A => "Spanish (Mexico)",
        0x080C => "French (Belgium)",
        0x0810 => "Italian (Switzerland)",
        0x0813 => "Dutch (Belgium)",
        0x0814 => "Norwegian (Nynorsk)",
        0x0816 => "Portuguese",
        0x0C07 => "German (Austria)",
        0x0C09 => "English (Australia)",
        0x0C0A => "Spanish (Modern Sort)",
        0x0C0C => "French (Canada)",
        0x1009 => "English (Canada)",
        0x100C => "French (Switzerland)",
        _ => match lang & 0x3FF {
            0x07 => "German",
            0x09 => "English",
            0x0A => "Spanish",
            0x0C => "French",
            0x10 => "Italian",
            _ => "Language Neutral",
        },
    }
}

/// VerFindFileA's flag and return bits.
const VFFF_ISSHAREDFILE: u32 = 1;
const VFF_CURNEDEST: u32 = 1;
const VFF_FILEINUSE: u32 = 2;
const VFF_BUFFTOOSMALL: u32 = 4;

#[derive(Clone, Copy)]
enum FindFileAbi {
    Win16,
    Win32,
}

/// Write one directory only if the caller's buffer is large enough.
/// The returned size includes the terminating NUL and any final slash
/// removed from the destination. A Win16 NULL application directory
/// can leave the destination string alone while updating its size.
fn find_file_directory(
    cpu: &mut Cpu,
    buffer: u32,
    len: u32,
    directory: Option<&str>,
    destination: bool,
    abi: FindFileAbi,
) -> Option<bool> {
    if buffer == 0 || len == 0 {
        return Some(false);
    }
    let len_width = match abi {
        FindFileAbi::Win16 => 2,
        FindFileAbi::Win32 => 4,
    };
    if !cpu.bus.guest_probe(len, len_width, true) {
        return None;
    }
    let size = match abi {
        FindFileAbi::Win16 => u32::from(cpu.bus.guest_read_16(len)),
        FindFileAbi::Win32 => cpu.bus.guest_read_32(len),
    };
    let mut bytes = crate::dosstr::to_bytes(directory.unwrap_or_default());
    let required = bytes.len() as u32 + 1;
    let fits = size >= required;
    if fits && directory.is_some() {
        if destination {
            while bytes.last() == Some(&b'\\') {
                bytes.pop();
            }
        }
        if !cpu.bus.guest_probe(buffer, bytes.len() + 1, true) {
            return None;
        }
        super::user32::copy_out(cpu, buffer, size, &bytes);
    }
    match abi {
        FindFileAbi::Win16 => cpu.bus.guest_write_16(len, required as u16),
        FindFileAbi::Win32 => cpu.bus.guest_write_32(len, required),
    }
    Some(fits)
}

/// VerFindFileA(flags, name, windows dir, app dir, cur, cur size, dest,
/// dest size): where a copy is now and where the installer should put
/// it. Windows 98 SE requires an existing application path.
fn ver_find_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_file(cpu, args, FindFileAbi::Win32)
}

pub(crate) fn ver_find_file16(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    find_file(cpu, args, FindFileAbi::Win16)
}

/// Preserve the existing Win16 destination-first lookup and spelling
/// of the directory in a match there, then the usual file search.
fn find_file16_location<'a>(
    cpu: &mut Cpu,
    name: &str,
    dest: Option<&'a str>,
) -> Option<(String, Option<&'a str>)> {
    if let Some(dest) = dest.filter(|dest| !dest.is_empty()) {
        let path = format!("{}\\{name}", dest.trim_end_matches('\\'));
        let full = kernel32::full_path(cpu, &path);
        if cpu.bus.disk.is_file(&kernel32::dos_path(&full)) {
            return Some((full, Some(dest.trim_end_matches('\\'))));
        }
    }
    kernel32::search_file(cpu, name).map(|path| (path, None))
}

fn find_file(cpu: &mut Cpu, args: &[u32], abi: FindFileAbi) -> Option<u32> {
    let &[flags, name, _, app, cur, cur_len, dest, dest_len] = args else {
        unreachable!()
    };
    let (Ok(name), Ok(mut app)) = (opt_string(cpu, name), opt_string(cpu, app)) else {
        return None;
    };
    if matches!(abi, FindFileAbi::Win32) {
        let Some(app) = app.as_mut().filter(|path| !path.is_empty()) else {
            return Some(VFF_BUFFTOOSMALL);
        };
        *app = app.replace('/', "\\");
        let full_app = kernel32::full_path(cpu, app);
        if !cpu.bus.disk.exists(&kernel32::dos_path(&full_app)) {
            return Some(VFF_BUFFTOOSMALL);
        }
    }
    let shared = flags & VFFF_ISSHAREDFILE != 0;
    let dest_dir = if shared {
        Some(super::loader::SYSTEM_DIR)
    } else {
        app.as_deref()
    };
    let found = name
        .filter(|name| !name.is_empty())
        .and_then(|name| match abi {
            FindFileAbi::Win16 => find_file16_location(cpu, &name, dest_dir),
            FindFileAbi::Win32 => {
                kernel32::find_version_file(cpu, &name, app.as_deref().unwrap_or_default(), shared)
                    .map(|path| (path, None))
            }
        });
    let cur_dir = found.as_ref().map_or("", |(path, stated_dir)| {
        match (stated_dir, path.rfind('\\')) {
            (Some(dir), _) => *dir,
            (None, Some(2)) => &path[..3],
            (None, Some(last)) => &path[..last],
            (None, None) => "",
        }
    });
    let cur_fits = find_file_directory(cpu, cur, cur_len, Some(cur_dir), false, abi)?;
    let dest_fits = find_file_directory(cpu, dest, dest_len, dest_dir, true, abi)?;
    if !dest_fits {
        return Some(VFF_BUFFTOOSMALL);
    }
    // A missing file and a current directory too short to return both
    // compare as an empty current location against the destination.
    let mut result = if cur_fits { 0 } else { VFF_BUFFTOOSMALL };
    if matches!(abi, FindFileAbi::Win16)
        && found
            .as_ref()
            .is_some_and(|(path, _)| kernel32::path_in_use(cpu, path))
    {
        result |= VFF_FILEINUSE;
    }
    if !cur_fits
        || dest_dir.is_none_or(|dest| !cur_dir.eq_ignore_ascii_case(dest.trim_end_matches('\\')))
    {
        result |= VFF_CURNEDEST;
    }
    Some(result)
}

/// VerInstallFileA's flags and results.
const VIFF_FORCEINSTALL: u32 = 1;
const VIFF_DONTDELETEOLD: u32 = 2;
const VIF_TEMPFILE: u32 = 0x1;
const VIF_MISMATCH: u32 = 0x2;
const VIF_SRCOLD: u32 = 0x4;
const VIF_DIFFTYPE: u32 = 0x20;
const VIF_WRITEPROT: u32 = 0x40;
const VIF_OUTOFSPACE: u32 = 0x100;
const VIF_ACCESSVIOLATION: u32 = 0x200;
const VIF_SHARINGVIOLATION: u32 = 0x400;
const VIF_CANNOTCREATE: u32 = 0x800;
const VIF_CANNOTDELETE: u32 = 0x1000;
const VIF_CANNOTRENAME: u32 = 0x2000;
const VIF_CANNOTDELETECUR: u32 = 0x4000;
const VIF_CANNOTREADSRC: u32 = 0x10000;
const VIF_BUFFTOOSMALL: u32 = 0x40000;

/// The VIF_ bit of a file error.
fn vif_error(code: u32) -> u32 {
    match code {
        5 => VIF_ACCESSVIOLATION,
        32 => VIF_SHARINGVIOLATION,
        _ => 0,
    }
}

/// The DOS path of a Win32 path.
fn dos(cpu: &mut Cpu, path: &str) -> String {
    let full = kernel32::full_path(cpu, path);
    kernel32::dos_path(&full)
}

/// The file version (MS, LS), type and subtype of a version resource.
fn fixed_info(resource: &Resource) -> Option<(u64, u32, u32)> {
    let node = parse(resource)?;
    let v = &node.value;
    if u32_at(v, 0)? != VS_FFI_SIGNATURE {
        return None;
    }
    let version = (u32_at(v, 8)? as u64) << 32 | u32_at(v, 12)? as u64;
    Some((version, u32_at(v, 36)?, u32_at(v, 40)?))
}

/// The file version (MS, LS) of the file at the full path `path`, or of
/// the first file of a bare name in the folders SearchPathA looks in
/// (`kernel32::search_file`): a file on disk or a built-in DLL the
/// system folder shows; None for a file without a version resource.
pub(super) fn file_version(cpu: &mut Cpu, path: &str) -> Option<u64> {
    let resource = file_resource(cpu, path).ok()?;
    fixed_info(&resource).map(|(version, _, _)| version)
}

/// The file version (MS, LS) of the executable file `bytes`.
pub(super) fn bytes_version(bytes: &[u8]) -> Option<u64> {
    let resource = find_resource(bytes).ok()?;
    fixed_info(&resource).map(|(version, _, _)| version)
}

/// VerInstallFileA(flags, source name, dest name, source dir, dest dir,
/// current dir, temp name, temp size): copy the source, expanded if
/// COMPRESS.EXE packed it, over the file in the destination directory.
/// Unless forced, a destination file with a newer version or another
/// type stays, and the copy is left as a temporary file whose name is
/// returned with VIF_TEMPFILE; a later forced call with that name puts
/// it in place.
fn ver_install_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[
        flags,
        src_name,
        dest_name,
        src_dir,
        dest_dir,
        cur_dir,
        tmp,
        tmp_len,
    ] = args
    else {
        unreachable!()
    };
    let mut strings = [src_name, dest_name, src_dir, dest_dir, cur_dir]
        .into_iter()
        .map(|at| opt_string(cpu, at));
    let mut next = || strings.next().unwrap_or(Ok(None));
    let (Ok(src_name), Ok(dest_name), Ok(src_dir), Ok(dest_dir), Ok(cur_dir)) =
        (next(), next(), next(), next(), next())
    else {
        return None;
    };
    let (Some(src_name), Some(dest_name), Some(src_dir)) = (src_name, dest_name, src_dir) else {
        return Some(VIF_CANNOTREADSRC);
    };
    let dest_dir = match dest_dir {
        Some(d) if !d.is_empty() => d,
        _ => src_dir.clone(),
    };
    let join = |dir: &str, name: &str| format!("{}\\{}", dir.trim_end_matches('\\'), name);
    let source = join(&src_dir, &src_name);
    let dest = join(&dest_dir, &dest_name);
    let Ok((bytes, stamp, _)) = kernel32::read_path(cpu, &source) else {
        return Some(VIF_CANNOTREADSRC);
    };
    let bytes = match super::kernel32::lz::header(&bytes) {
        Some((b'A', _, _)) => super::kernel32::lz::expand(&bytes[14..]),
        Some(_) => return Some(VIF_CANNOTREADSRC),
        None => bytes,
    };
    let dest_dos = dos(cpu, &dest);
    if cpu
        .bus
        .disk
        .get_file_attribute(&dest_dos)
        .is_ok_and(|a| a & 0x01 != 0)
    {
        return Some(VIF_WRITEPROT);
    }
    // A forced install of a temporary file an earlier call left.
    let mut tmp_file = None;
    if flags & VIFF_FORCEINSTALL != 0 && tmp != 0 {
        let name = super::user32::string_at(cpu, tmp)?;
        if !name.is_empty() {
            let path = join(&dest_dir, &name);
            let path_dos = dos(cpu, &path);
            if cpu.bus.disk.is_file(&path_dos) {
                tmp_file = Some((path, name));
            }
        }
    }
    let (tmp_path, tmp_name) = match tmp_file {
        Some(found) => found,
        None => {
            let seed = cpu.bus.clock.icount as u32;
            let Some(name) = (0..0x1000u32)
                .map(|n| format!("VER{:04X}.TMP", (seed + n) & 0xFFFF))
                .find(|n| {
                    let path = dos(cpu, &join(&dest_dir, n));
                    !cpu.bus.disk.exists(&path)
                })
            else {
                return Some(VIF_CANNOTCREATE);
            };
            let path = join(&dest_dir, &name);
            let path_dos = dos(cpu, &path);
            match cpu
                .bus
                .disk
                .write_whole_file(&path_dos, &bytes, Some(stamp))
            {
                Ok(()) => {}
                Err(0x27) => return Some(VIF_OUTOFSPACE),
                Err(_) => return Some(VIF_CANNOTCREATE),
            }
            (path, name)
        }
    };
    let tmp_dos = dos(cpu, &tmp_path);
    let mut result = 0;
    if flags & VIFF_FORCEINSTALL == 0
        && let Ok(old) = file_resource(cpu, &dest)
    {
        let new = file_resource(cpu, &tmp_path);
        match (fixed_info(&old), new.as_ref().ok().and_then(fixed_info)) {
            (Some((old_version, old_type, old_sub)), Some((new_version, new_type, new_sub))) => {
                if old_version > new_version {
                    result |= VIF_MISMATCH | VIF_SRCOLD;
                }
                if (old_type, old_sub) != (new_type, new_sub) {
                    result |= VIF_MISMATCH | VIF_DIFFTYPE;
                }
            }
            (Some(_), None) => result |= VIF_MISMATCH | VIF_SRCOLD,
            _ => {}
        }
    }
    if result != 0 {
        let size = if tmp_len == 0 {
            0
        } else {
            if !cpu.bus.guest_probe(tmp_len, 4, true) {
                return None;
            }
            cpu.bus.guest_read_32(tmp_len)
        };
        if size < tmp_name.len() as u32 + 1 || tmp == 0 {
            let _ = cpu.bus.disk.delete_file(&tmp_dos);
            return Some(result | VIF_BUFFTOOSMALL);
        }
        super::user32::copy_out(cpu, tmp, size, tmp_name.as_bytes());
        cpu.bus.guest_write_32(tmp_len, tmp_name.len() as u32 + 1);
        return Some(result | VIF_TEMPFILE);
    }
    if cpu.bus.disk.exists(&dest_dos) {
        if kernel32::path_in_use(cpu, &dest) {
            let _ = cpu.bus.disk.delete_file(&tmp_dos);
            return Some(vif_error(32) | VIF_CANNOTDELETE);
        }
        if let Err(code) = cpu.bus.disk.delete_file(&dest_dos) {
            let _ = cpu.bus.disk.delete_file(&tmp_dos);
            return Some(vif_error(code as u32) | VIF_CANNOTDELETE);
        }
    }
    if flags & VIFF_DONTDELETEOLD == 0
        && let Some(cur) = cur_dir.filter(|c| !c.is_empty())
        && !cur
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(dest_dir.trim_end_matches('\\'))
    {
        let old = dos(cpu, &join(&cur, &dest_name));
        if cpu.bus.disk.is_file(&old)
            && let Err(code) = cpu.bus.disk.delete_file(&old)
        {
            result |= vif_error(code as u32) | VIF_CANNOTDELETECUR;
        }
    }
    let (from, to) = (
        kernel32::full_path(cpu, &tmp_path),
        kernel32::full_path(cpu, &dest),
    );
    // The installed file's name keeps the case it is given, as MoveFileA
    // keeps it.
    let (from, to) = (kernel32::dos_path(&from), kernel32::dos_path(&to));
    if let Err(code) = cpu
        .bus
        .disk
        .long_name_call(|disk| disk.rename_file(&from, &to))
    {
        result |= vif_error(code as u32) | VIF_CANNOTRENAME;
        let _ = cpu.bus.disk.delete_file(&tmp_dos);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_resource_converts_to_the_ansi_layout() {
        let resource = builtin_resource("KERNEL32.DLL", WindowsVersion::Win95);
        let node = parse(&resource).unwrap();
        assert_eq!(node.key, b"VS_VERSION_INFO");
        assert_eq!(u32_at(&node.value, 0), Some(VS_FFI_SIGNATURE));
        let ansi = write_ansi(&node);
        let found = query(&ansi, b"\\StringFileInfo\\040904e4\\FileVersion", false).unwrap();
        assert_eq!(
            &ansi[found.value..found.value + found.len as usize],
            b"4.00.950\0"
        );
        let root = query(&ansi, b"\\", false).unwrap();
        assert_eq!(root.len, FIXED_SIZE as u32);
        let translation = query(&ansi, b"\\VarFileInfo\\Translation", false).unwrap();
        assert_eq!(translation.len, 4);
        // The Unicode layout answers the same, its text converted.
        let b = resource.bytes();
        let found = query(b, b"\\StringFileInfo\\040904E4\\InternalName", true).unwrap();
        assert_eq!(found.text.as_deref(), Some(&b"KERNEL32\0"[..]));
        assert!(query(&ansi, b"\\StringFileInfo\\040904E4\\FileVers", false).is_none());
    }

    #[test]
    fn iphlpapi_reports_the_98_se_versions_without_zero_padding_the_revision() {
        let resource = builtin_resource("IPHLPAPI.DLL", WindowsVersion::Win98Se);
        let node = parse(&resource).unwrap();
        for offset in [8, 16] {
            assert_eq!(u32_at(&node.value, offset), Some(5 << 16));
            assert_eq!(u32_at(&node.value, offset + 4), Some((1717 << 16) | 2));
        }
        for field in ["FileVersion", "ProductVersion"] {
            let key = format!("\\StringFileInfo\\040904B0\\{field}");
            let value = query(resource.bytes(), key.as_bytes(), true).unwrap();
            assert_eq!(value.text.unwrap(), b"5.00.1717.2\0");
        }
    }

    #[test]
    fn msacm32s_file_is_that_of_its_windows() {
        let file_version = |windows| {
            let resource = builtin_resource("MSACM32.DLL", windows);
            let bytes = resource.bytes();
            let key = b"\\StringFileInfo\\040904E4\\FileVersion";
            query(bytes, key, true).unwrap().text.unwrap()
        };
        assert_eq!(file_version(WindowsVersion::Win95), b"4.00.950\0");
        assert_eq!(file_version(WindowsVersion::Win98), b"4.03.1998\0");
        assert_eq!(file_version(WindowsVersion::Win98Se), b"4.03.1998\0");
    }

    #[test]
    fn ntdlls_file_is_that_of_its_windows() {
        // Windows 95 OSR2.5's NTDLL.DLL is 4.00.950, Windows 98's and 98
        // SE's 4.10.1998.
        let file_version = |windows| {
            let resource = builtin_resource("NTDLL.DLL", windows);
            let key = b"\\StringFileInfo\\040904E4\\FileVersion";
            query(resource.bytes(), key, true).unwrap().text.unwrap()
        };
        assert_eq!(file_version(WindowsVersion::Win95), b"4.00.950\0");
        assert_eq!(file_version(WindowsVersion::Win98), b"4.10.1998\0");
        assert_eq!(file_version(WindowsVersion::Win98Se), b"4.10.1998\0");
    }

    #[test]
    fn dplays_file_is_directx_3s() {
        let resource = builtin_resource("DPLAY.DLL", WindowsVersion::Win98Se);
        let key = b"\\StringFileInfo\\040904E4\\FileVersion";
        let found = query(resource.bytes(), key, true).unwrap();
        assert_eq!(found.text.unwrap(), b"4.03.00.1096\0");
    }

    /// DirectX's DLLs have the version the registry gives: 8.0a's under
    /// Windows 95, 9.0c's under 98.
    #[test]
    fn directxs_files_have_the_registrys_version() {
        let key = b"\\StringFileInfo\\040904E4\\FileVersion";
        for (windows, version) in [
            (WindowsVersion::Win95, &b"4.08.00.0400\0"[..]),
            (WindowsVersion::Win98, b"4.09.00.0904\0"),
            (WindowsVersion::Win98Se, b"4.09.00.0904\0"),
        ] {
            for name in [
                "DDRAW.DLL",
                "DSOUND.DLL",
                "DINPUT.DLL",
                "D3D8.DLL",
                "D3D9.DLL",
                "DMUSIC.DLL",
            ] {
                let resource = builtin_resource(name, windows);
                let found = query(resource.bytes(), key, true).unwrap();
                assert_eq!(found.text.unwrap(), version, "{name} {windows:?}");
            }
            // D3DRM.DLL is DirectX 6.1's, which DirectX 3's setup, with
            // its own 4.03.00.1096, leaves as it is. D3DXOF.DLL is DirectX
            // 6.1's too: DirectX 8.0a and 9.0c bring the same build.
            for name in ["D3DRM.DLL", "D3DXOF.DLL"] {
                let resource = builtin_resource(name, windows);
                let found = query(resource.bytes(), key, true).unwrap();
                assert_eq!(found.text.unwrap(), b"4.06.02.0436\0", "{name} {windows:?}");
            }
        }
    }

    /// find_resource_in over `file`, and the bytes it read.
    fn read_counted(file: &[u8]) -> (Result<Resource, u32>, usize) {
        let mut total = 0;
        let found = find_resource_in(&mut |at, len| {
            let part = file.get(at..at.checked_add(len)?)?;
            total += part.len();
            Some(part.to_vec())
        });
        (found, total)
    }

    /// A program of 8 MB, most of it code, with its version resource in
    /// a section after the code, as a large game's executable has it:
    /// the resource is found from its headers, its resource directory
    /// and the resource's own bytes, a few KB.
    #[test]
    fn a_large_programs_resource_is_read_from_a_few_parts() {
        use rust_dos_pe::{self as pe, Builder};
        let version = builtin_version("KERNEL32.DLL", WindowsVersion::Win98Se);
        let mut b = Builder::exe(0x40_0000);
        let code = vec![0x90; 8 << 20];
        let text = b.section(
            ".text",
            &code,
            pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
        );
        b.entry(text);
        b.resource(RT_VERSION, VS_VERSION_INFO, 0x409, &version);
        let file = b.build();
        assert!(file.len() > 8 << 20);
        let (found, total) = read_counted(&file);
        assert_eq!(found, Ok(Resource::Unicode(version.clone())));
        assert_eq!(find_resource(&file), Ok(Resource::Unicode(version.clone())));
        assert!(total < version.len() + 0x1000, "read {total} bytes");
    }

    /// A 16-bit file's resource is read from its headers, its resource
    /// table and the resource, past a large segment.
    #[test]
    fn a_16_bit_files_resource_is_read_from_a_few_parts() {
        use rust_dos_ne as ne;
        let version = builtin16_version("DDRAW16.DLL", WindowsVersion::Win98Se);
        let mut b = ne::Builder::new("BIG16", ne::LIBMODULE | ne::PROTMODE);
        let code = b.segment(ne::SegmentSpec {
            data: vec![0x90; 0xFFF0],
            flags: ne::SEG_READONLY,
            alloc: 0,
            relocations: Vec::new(),
        });
        b.entry_point(code, 0);
        b.resource(
            ne::ResId::Int(RT_VERSION),
            ne::ResId::Int(VS_VERSION_INFO),
            0,
            &version,
        );
        let file = b.build();
        let (found, total) = read_counted(&file);
        let Ok(Resource::Ansi(found)) = found else {
            panic!("no ANSI resource");
        };
        assert_eq!(&found[..version.len()], &version[..]);
        assert_eq!(find_resource(&file), Ok(Resource::Ansi(found)));
        assert!(total < 0x2000, "read {total} bytes");
    }

    /// A file cut short in its headers, or not a program, gives the
    /// errors it gave when it was read whole.
    #[test]
    fn short_and_foreign_files_give_the_same_errors() {
        assert_eq!(find_resource(b"M"), Err(ERROR_BAD_FORMAT));
        assert_eq!(find_resource(b"MZ"), Err(ERROR_BAD_FORMAT));
        assert_eq!(find_resource(b"just text"), Err(ERROR_BAD_FORMAT));
        let mut file = vec![0; 0x80];
        file[..2].copy_from_slice(b"MZ");
        file[0x3C] = 0x40;
        file[0x40..0x42].copy_from_slice(b"PE");
        assert_eq!(find_resource(&file), Err(ERROR_RESOURCE_DATA_NOT_FOUND));
    }
}
