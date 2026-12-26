//! DirectX's files whose work the built-in DLLs do, shown in the system
//! directory (dll_files.rs) with the version of the DirectX the registry
//! gives: D3DIM.DLL and D3DIM700.DLL, Direct3D's immediate mode up to
//! DirectX 6 and from DirectX 7 on, which the built-in DDRAW.DLL has in it;
//! DDRAW16.DLL, DirectDraw's 16-bit half; DDHELP.EXE, DirectDraw's helper
//! process; DSOUND.VXD, the DirectSound driver; and, with DirectX 8.1 or
//! later, DPNHPAST.DLL and DPNHUPNP.DLL, DirectPlay 8's NAT helpers. A
//! machine with that DirectX has those files and the built-in DLLs do their
//! work.
//!
//! DirectX's setups look at these files. DirectX 3's DXSETUP.EXE, which
//! Amok's CD runs from its menu and Beasts and Bumpkins' setup runs when
//! the player asks for DirectX, loads D3DIM.DLL to show Direct3D's
//! version, and its DSETUP.DLL copies each of its files that is missing
//! or no newer than its own into the system directory through
//! WININIT.INI. Without these files it put DirectX 3's Direct3D and
//! DirectDraw helpers there at the next start; with them it leaves them
//! as a real machine with a newer DirectX does.
//!
//! Each file has a version resource and, but for the NAT helpers, no
//! exports: the two D3DIM DLLs with a DllMain that returns TRUE and
//! relocations, so that they load wherever there is room as the real ones
//! do, DDRAW16.DLL a 16-bit DLL whose LibMain returns 1, DDHELP.EXE a
//! program that ends at once, and DSOUND.VXD a version-only LE file. The
//! loader makes D3DXOF.DLL from its built-in exports, including
//! DirectXFileCreate.
//!
//! The NAT helpers come with DirectX 8.1. Windows 98 SE has neither with
//! its own DirectX 6.1 or once DirectX 8.0a is installed, and both once
//! DirectX 8.1 or 9.0c is (fixtures/probe-dpnh-win98). IGI 2: Covert
//! Strike loads DPNHPAST.DLL at start, frees it without calling anything
//! in it, and without the file said it needed DirectX 8.1 (#3895). The
//! helpers are made as the D3DIM DLLs are, with the real ones' five
//! functions (`nat_helper`), where the registry's DirectX is 8.1 or later:
//! Windows 98 and 98 SE's 9.0c, not Windows 95's 8.0a, which main doesn't
//! give them either.

use super::verdll;
use super::version::WindowsVersion;
use rust_dos_ne as ne;
use rust_dos_pe::{self as pe, Builder, Imp};

/// Where each 32-bit file wants to be loaded: where DirectX 6.1's
/// D3DIM.DLL and DDHELP.EXE are, as Windows 98 SE has them, and DirectX
/// 7's D3DIM700.DLL.
const D3DIM_BASE: u32 = 0x7EAC_0000;
const D3DIM700_BASE: u32 = 0x5666_0000;
const DDHELP_BASE: u32 = 0x0100_0000;
/// Whether `name` is one of the NAT helpers, which give way to a
/// `windows_dll_folder` DLL of their name (`dll_files::directx`).
pub fn is_nat_helper(name: &str) -> bool {
    NAT_HELPERS
        .iter()
        .any(|(helper, _)| helper.eq_ignore_ascii_case(name))
}

/// The NAT helpers, and where each wants to be loaded. The real ones ask
/// for 0x00400000, where programs go, and are always moved
/// (fixtures/probe-dpnh-win98); these ask for places that are free in
/// most processes, and move where they aren't.
const NAT_HELPERS: [(&str, u32); 2] =
    [("DPNHPAST.DLL", 0x6FE8_0000), ("DPNHUPNP.DLL", 0x6FEA_0000)];
/// The real NAT helpers' functions, with their ordinals there: the same
/// five in both (fixtures/probe-dpnh-win98).
const NAT_HELPER_EXPORTS: [(&str, u16); 5] = [
    ("DirectPlayNATHelpCreate", 1),
    ("DllRegisterServer", 2),
    ("DllCanUnloadNow", 3),
    ("DllGetClassObject", 4),
    ("DllUnregisterServer", 5),
];
/// Where DPNET has the work of each of `NAT_HELPER_EXPORTS`, in its
/// order, in the processes that load a helper now
/// (`dpnet::nathelp::entries`).
pub type NatEntries = [u32; 5];
/// DirectX 8.1's file version, whose redistributable installs the NAT
/// helpers.
const DIRECTX_8_1: [u16; 4] = [4, 8, 1, 0];

/// RT_VERSION, the version resource's name, and the language it is in.
const RT_VERSION: u16 = 16;
const VS_VERSION_INFO: u16 = 1;
const LANG_ENGLISH_US: u16 = 0x0409;

/// The files' names, as the system directory shows them under `windows`.
pub fn names(windows: WindowsVersion) -> Vec<&'static str> {
    let mut names = vec![
        "D3DIM.DLL",
        "D3DIM700.DLL",
        "DDRAW16.DLL",
        "DDHELP.EXE",
        "DSOUND.VXD",
    ];
    if has_nat_helpers(windows) {
        names.extend(NAT_HELPERS.map(|(name, _)| name));
    }
    names
}

/// Whether the DirectX of `windows` has the NAT helpers: 8.1 and later.
pub fn has_nat_helpers(windows: WindowsVersion) -> bool {
    super::version::directx(windows).file >= DIRECTX_8_1
}

/// The file `name`, one of `names`, under `windows`. A NAT helper's
/// functions go to DPNET's at `entries`.
pub fn file(name: &str, windows: WindowsVersion, entries: NatEntries) -> Vec<u8> {
    match name {
        "D3DIM.DLL" => d3dim(name, D3DIM_BASE, windows),
        "D3DIM700.DLL" => d3dim(name, D3DIM700_BASE, windows),
        "DDRAW16.DLL" => ddraw16(windows),
        "DDHELP.EXE" => ddhelp(windows),
        "DSOUND.VXD" => dsound_vxd(windows),
        _ => {
            let &(name, base) = NAT_HELPERS
                .iter()
                .find(|&&(helper, _)| helper == name)
                .unwrap_or_else(|| panic!("{name} isn't one of DirectX's files"));
            nat_helper(name, base, windows, entries)
        }
    }
}

/// A D3DIM DLL named `name` at `base`, with its DllMain alone.
fn d3dim(name: &str, base: u32, windows: WindowsVersion) -> Vec<u8> {
    dll_main_dll(name, base, windows, &[])
}

/// A NAT helper named `name` at `base`: a D3DIM DLL with the real
/// helpers' five functions, by name and ordinal, which imports
/// StringFromGUID2 from OLE32, as the real ones do, and DPNET. Each
/// function passes its arguments to DPNET's at `entries`, with the
/// helper's number (`nathelp::Helper`) before them, whose work is in
/// dpnet/nathelp.rs.
fn nat_helper(name: &str, base: u32, windows: WindowsVersion, entries: NatEntries) -> Vec<u8> {
    let helper = NAT_HELPERS
        .iter()
        .position(|&(n, _)| n == name)
        .expect("a NAT helper") as u8;
    let exports = NAT_HELPER_EXPORTS
        .iter()
        .zip(entries)
        .map(|(&(function, ordinal), entry)| (function, ordinal, pass_on(helper, entry)))
        .collect::<Vec<_>>();
    dll_main_dll(name, base, windows, &exports)
}

/// A stdcall function that calls the stdcall function at `entry` with
/// `helper` before its own arguments, which that one pops with its own,
/// and returns what it returns.
fn pass_on(helper: u8, entry: u32) -> Vec<u8> {
    // pop eax: the return address; push helper; push eax
    let mut code = vec![0x58, 0x6A, helper, 0x50];
    // mov eax, entry; jmp eax
    code.push(0xB8);
    code.extend_from_slice(&entry.to_le_bytes());
    code.extend_from_slice(&[0xFF, 0xE0]);
    code
}

/// A DLL named `name` at `base`, and the functions `exports` names, by
/// name and ordinal, each with its code. Its DllMain reads TRUE from its
/// data through an absolute address, which a relocation fixes up where
/// the loader puts it elsewhere.
fn dll_main_dll(
    name: &str,
    base: u32,
    windows: WindowsVersion,
    exports: &[(&str, u16, Vec<u8>)],
) -> Vec<u8> {
    let mut b = Builder::dll(base, name);
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ;
    let data = b.section(".data", &1u32.to_le_bytes(), flags);
    // mov eax, [data]; ret 12
    let mut code = vec![0xA1];
    code.extend_from_slice(&(base + data).to_le_bytes());
    code.extend_from_slice(&[0xC2, 0x0C, 0x00]);
    let mut at = Vec::new();
    for (_, _, function) in exports {
        at.push(code.len() as u32);
        code.extend_from_slice(function);
    }
    let text = b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.reloc(text + 1);
    b.entry(text);
    if !exports.is_empty() {
        // OLE32, which the real helpers import StringFromGUID2 from
        // (fixtures/probe-dpnh-win98, third round), and DPNET, whose
        // functions the exports call, which an import of it puts in the
        // process. The real helpers don't import DPNET, so loading one
        // there leaves DPNET out of the process. Loading a stand-in brings
        // DPNET and, under Windows 98 SE, the DLLs Windows 98 SE's DPNET
        // imports (system_imports.rs): KERNEL32, WINMM, OLE32, MSVCRT,
        // WSOCK32, USER32 and ADVAPI32. After a real helper loads, the
        // probe found OLE32, USER32, ADVAPI32 and WINMM there and DPNET
        // and WSOCK32 not, so those two are the modules GetModuleHandle
        // finds with a stand-in and not with a real helper; MSVCRT,
        // which DPNHUPNP doesn't import, may be a third (#4826).
        let ole32: &[Imp] = &[Imp::Name("StringFromGUID2")];
        let dpnet: &[Imp] = &[Imp::Name("DirectPlay8Create")];
        b.imports(&[("OLE32.DLL", ole32), ("DPNET.DLL", dpnet)]);
    }
    for (&(function, ordinal, _), at) in exports.iter().zip(at) {
        b.export(Some(function), ordinal, text + at);
    }
    let version = verdll::directx_file_version(name, windows);
    b.resource(RT_VERSION, VS_VERSION_INFO, LANG_ENGLISH_US, &version);
    b.build()
}

fn ddhelp(windows: WindowsVersion) -> Vec<u8> {
    let mut b = Builder::exe(DDHELP_BASE);
    b.subsystem(pe::SUBSYSTEM_GUI);
    // xor eax, eax; ret: the program ends with exit code 0.
    let text = b.section(
        ".text",
        &[0x31, 0xC0, 0xC3],
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(text);
    let version = verdll::directx_file_version("DDHELP.EXE", windows);
    b.resource(RT_VERSION, VS_VERSION_INFO, LANG_ENGLISH_US, &version);
    b.build()
}

/// A Windows LE header with a version resource and no loadable code.
/// DSOUND.DLL already does the work that would require this driver.
fn dsound_vxd(windows: WindowsVersion) -> Vec<u8> {
    const LE: usize = 0x40;
    const RESOURCE: usize = LE + 0xC4;
    let version = verdll::dsound_vxd_version(windows);
    let mut file = vec![0; RESOURCE];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C..0x40].copy_from_slice(&(LE as u32).to_le_bytes());
    file[LE..LE + 2].copy_from_slice(b"LE");
    // 386 CPU, Windows virtual device, with no entry point or pages.
    file[LE + 8..LE + 12].copy_from_slice(&[2, 0, 4, 0]);
    // Dynamic VxD, with the usual 4 KiB page size.
    file[LE + 0x10..LE + 0x14].copy_from_slice(&0x0003_8000u32.to_le_bytes());
    file[LE + 0x28..LE + 0x2C].copy_from_slice(&4096u32.to_le_bytes());
    let dir = LE + verdll::VXD_VERSION_DIR;
    let resource_size = verdll::VXD_VERSION_ENTRY_LEN + version.len();
    file[dir..dir + 4].copy_from_slice(&(RESOURCE as u32).to_le_bytes());
    file[dir + 4..dir + 8].copy_from_slice(&(resource_size as u32).to_le_bytes());
    file[dir + 8..dir + 10].copy_from_slice(&verdll::DSOUND_VXD_DEVICE_ID.to_le_bytes());
    file[dir + 10..dir + 12].copy_from_slice(&0x040Au16.to_le_bytes());
    file.extend_from_slice(&verdll::VXD_VERSION_IDS);
    file.extend_from_slice(&0x0030u16.to_le_bytes());
    file.extend_from_slice(&(version.len() as u32).to_le_bytes());
    file.extend_from_slice(&version);
    file
}

fn ddraw16(windows: WindowsVersion) -> Vec<u8> {
    let mut b = ne::Builder::new("DDRAW16", ne::LIBMODULE | ne::PROTMODE);
    // mov ax, 1; retf: LibMain succeeds.
    let code = b.segment(ne::SegmentSpec {
        data: vec![0xB8, 0x01, 0x00, 0xCB],
        flags: ne::SEG_READONLY,
        alloc: 0,
        relocations: Vec::new(),
    });
    b.entry_point(code, 0);
    b.description("DDRAW16.DLL");
    let version = verdll::builtin16_version("DDRAW16.DLL", windows);
    b.resource(
        ne::ResId::Int(RT_VERSION),
        ne::ResId::Int(VS_VERSION_INFO),
        0,
        &version,
    );
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use verdll::Resource;

    /// Where the tests' NAT helpers find DPNET's functions.
    const ENTRIES: NatEntries = [
        0xBF52_0010,
        0xBF52_0020,
        0xBF52_0030,
        0xBF52_0040,
        0xBF52_0050,
    ];

    /// The files, by name, as the system directory shows them under
    /// `windows`.
    fn files(windows: WindowsVersion) -> Vec<(String, Vec<u8>)> {
        names(windows)
            .into_iter()
            .map(|name| (name.to_string(), file(name, windows, ENTRIES)))
            .collect()
    }

    /// The file version (MS, LS) and the dwFileType and dwFileSubtype of
    /// a version resource's fixed part.
    fn version_of(resource: Resource) -> ((u32, u32), (u32, u32)) {
        let node = verdll::parse(&resource).unwrap();
        let at = |i: usize| u32::from_le_bytes(node.value[i..i + 4].try_into().unwrap());
        ((at(8), at(12)), (at(36), at(40)))
    }

    /// The dwFileOS of a version resource's fixed part.
    fn os_of(resource: &Resource) -> u32 {
        let node = verdll::parse(resource).unwrap();
        u32::from_le_bytes(node.value[32..36].try_into().unwrap())
    }

    #[test]
    fn vxd_version_cannot_read_past_its_resource() {
        let mut file = dsound_vxd(WindowsVersion::Win98Se);
        let header = u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()) as usize;
        let size = header + verdll::VXD_VERSION_DIR + 4;
        file[size..size + 4]
            .copy_from_slice(&(verdll::VXD_VERSION_ENTRY_LEN as u32).to_le_bytes());
        assert!(verdll::find_resource(&file).is_err());
    }

    /// The NAT helpers come with DirectX 8.1 and later alone: Windows 98's
    /// and 98 SE's 9.0c has them, Windows 95's 8.0a doesn't.
    #[test]
    fn the_nat_helpers_come_with_directx_8_1() {
        for (name, _) in NAT_HELPERS {
            let has = |windows| files(windows).iter().any(|(n, _)| n == name);
            assert!(!has(WindowsVersion::Win95), "{name}");
            assert!(has(WindowsVersion::Win98), "{name}");
            assert!(has(WindowsVersion::Win98Se), "{name}");
        }
    }

    /// The NAT helpers export the real ones' five functions at their
    /// ordinals (fixtures/probe-dpnh-win98), each passing its call on to
    /// DPNET's function for it with the helper's number, and import OLE32,
    /// as the real ones do, and DPNET, which puts that function in the
    /// process, where the real ones don't. The D3DIM DLLs export and
    /// import nothing.
    #[test]
    fn the_nat_helpers_export_what_the_real_ones_do() {
        for (name, file) in files(WindowsVersion::Win98Se) {
            if !name.ends_with(".DLL") || name == "DDRAW16.DLL" {
                continue;
            }
            let image = pe::Image::load(&file).unwrap();
            let exports = image.exports().unwrap();
            let imports = image.imports().unwrap();
            if !is_nat_helper(&name) {
                assert!(exports.is_none(), "{name}");
                assert!(imports.is_empty(), "{name}");
                continue;
            }
            let dlls: Vec<&str> = imports.iter().map(|d| d.name.as_str()).collect();
            assert_eq!(dlls, ["OLE32.DLL", "DPNET.DLL"], "{name}");
            let helper = NAT_HELPERS.iter().position(|&(n, _)| n == name).unwrap() as u8;
            let exports = exports.unwrap();
            assert_eq!(exports.exports.len(), 5, "{name}");
            for ((function, ordinal), entry) in NAT_HELPER_EXPORTS.into_iter().zip(ENTRIES) {
                let export = exports.by_name(function).unwrap();
                assert_eq!(export.ordinal, ordinal, "{name} {function}");
                let pe::ExportTarget::Rva(rva) = export.target else {
                    panic!("{name} forwards {function}");
                };
                let rva = rva as usize;
                let wanted = pass_on(helper, entry);
                assert_eq!(file[rva..rva + wanted.len()], wanted, "{name} {function}");
            }
        }
    }

    /// A function passed on puts the helper's number under the return
    /// address, so the stdcall function at the entry pops it with the
    /// caller's arguments, and jumps there.
    #[test]
    fn a_call_passed_on_gets_the_helper_first() {
        let code = pass_on(1, 0xBF91_0040);
        // pop eax; push 1; push eax
        assert_eq!(code[..4], [0x58, 0x6A, 1, 0x50]);
        // mov eax, entry; jmp eax
        assert_eq!(code[4], 0xB8);
        assert_eq!(code[5..9], 0xBF91_0040u32.to_le_bytes());
        assert_eq!(code[9..], [0xFF, 0xE0]);
    }

    /// Each file has the type of the corresponding DirectX file and
    /// the version of the installed runtime, but for the NAT helpers,
    /// which have 9.0c's 4.09.00.0901 (fixtures/probe-dpnh-win98).
    #[test]
    fn the_files_have_the_directx_version() {
        for windows in [WindowsVersion::Win95, WindowsVersion::Win98Se] {
            let [a, b, c, d] = super::super::version::directx(windows).file;
            let runtime = ((a as u32) << 16 | b as u32, (c as u32) << 16 | d as u32);
            for (name, file) in files(windows) {
                let wanted = if is_nat_helper(&name) {
                    assert!(matches!(windows, WindowsVersion::Win98Se));
                    (0x0004_0009, 0x0000_0385)
                } else {
                    runtime
                };
                let resource = verdll::find_resource(&file).unwrap();
                if name == "DSOUND.VXD" {
                    assert!(matches!(resource, Resource::Ansi(_)));
                    let header = u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()) as usize;
                    assert_eq!(&file[header..header + 2], b"LE");
                    assert_eq!(version_of(resource), (wanted, (5, 0x357E)));
                    continue;
                }
                let kind = if name == "DDRAW16.DLL" {
                    assert!(matches!(resource, Resource::Ansi(_)));
                    let module = ne::Module::parse(&file).unwrap();
                    assert_eq!(module.name(), "DDRAW16");
                    assert!(module.is_dll());
                    (3, 8)
                } else {
                    assert!(matches!(resource, Resource::Unicode(_)));
                    let image = pe::Image::load(&file).unwrap();
                    let dll = name.ends_with(".DLL");
                    assert_eq!(image.headers.is_dll(), dll, "{name}");
                    // The DLLs load wherever there is room.
                    assert_eq!(image.headers.relocatable(), dll, "{name}");
                    // VOS_DOS_WINDOWS16 for the NAT helpers, as the real
                    // ones give, VOS_DOS_WINDOWS32 for the others.
                    let os = if is_nat_helper(&name) {
                        0x0001_0001
                    } else {
                        0x0001_0004
                    };
                    assert_eq!(os_of(&resource), os, "{name}");
                    if dll { (2, 0) } else { (1, 0) }
                };
                assert_eq!(version_of(resource), (wanted, kind), "{name}");
            }
        }
    }
}
