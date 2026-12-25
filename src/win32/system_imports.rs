//! The DLLs each of Windows 98 SE's own DLLs imports, as their import
//! tables list them, with DirectX 9.0c installed: the DirectX the
//! built-in Windows reports under Windows 98 (version.rs). When a
//! program loads one of them, Windows loads these with it, so they are
//! in the process's module list, and what their entry points do
//! (MSVCRT.DLL's unhandled exception filter, for one) happens. The
//! loader does the same for the built-in DLLs that stand in for them
//! (`loader::load_builtin`). Which entry point runs first hasn't been
//! probed.
//!
//! For IPHLPAPI, tests/win32/data/getadaptersinfo records the import
//! table separately from the modules present at run time. The loader
//! skips unavailable dependencies.
//!
//! The other names are those the probe in `fixtures/probe-system-imports`
//! read from the DLLs of a Windows 98 SE installation, with DirectX 9.0c
//! installed from its redistributable, in import table order. MFC42
//! comes from the same directory on the Windows 98 SE reference
//! machine, read as fixtures/probe-mfc42-dialog describes, and STREAMCI
//! from the probe in fixtures/probe-streamci-setup. RASAPI32's are in
//! a log of fixtures/probe-rasapi32, URLMON's in
//! fixtures/probe-urlmon-server's README, and AVICAP32's in
//! fixtures/probe-avicap32. Delay-load imports, which Windows
//! loads only when they are first called, are left out. A DLL that
//! imports nothing (KERNEL32.DLL, IMM32.DLL), or that Windows 98 SE
//! doesn't have (GLIDE2X.DLL, GLIDE3X.DLL, WING32.DLL), has no entry. The
//! table applies to Windows 98 SE alone: Windows 95's DLLs (#4102) and
//! the first edition of Windows 98's, whose shell DLLs came with an older
//! Internet Explorer, haven't been read, so under those only the MFC42
//! redistributable brings its imports with it.

/// Whether the table applies under `version`: Windows 98 SE's.
pub(super) fn applies(version: crate::config::WindowsVersion) -> bool {
    matches!(version, crate::config::WindowsVersion::Win98Se)
}

/// Each DLL and the DLLs it imports, by name, sorted by the DLL's name.
static IMPORTS: &[(&str, &[&str])] = &[
    ("ADVAPI32.DLL", &["KERNEL32.DLL"]),
    (
        "ADVPACK.DLL",
        &[
            "NTDLL.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
            "OLE32.DLL",
            "VERSION.DLL",
        ],
    ),
    (
        "AMSTREAM.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "OLE32.DLL",
            "OLEAUT32.DLL",
            "DDRAW.DLL",
            "MSVCRT.DLL",
        ],
    ),
    (
        "AVICAP32.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "WINMM.DLL",
            "MSVFW32.DLL",
            "MSVCRT20.DLL",
        ],
    ),
    (
        "AVIFIL32.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "CRTDLL.DLL",
            "GDI32.DLL",
            "SHELL32.DLL",
            "WINMM.DLL",
            "ADVAPI32.DLL",
            "MSVFW32.DLL",
            "MSACM32.DLL",
        ],
    ),
    (
        "COMCTL32.DLL",
        &["GDI32.DLL", "KERNEL32.DLL", "USER32.DLL", "ADVAPI32.DLL"],
    ),
    (
        "COMDLG32.DLL",
        &[
            "SHLWAPI.DLL",
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "ADVAPI32.DLL",
            "COMCTL32.DLL",
            "SHELL32.DLL",
        ],
    ),
    ("CTL3D32.DLL", &["KERNEL32.DLL", "USER32.DLL", "GDI32.DLL"]),
    (
        "D3D8.DLL",
        &[
            "USER32.DLL",
            "ADVAPI32.DLL",
            "VERSION.DLL",
            "GDI32.DLL",
            "DDRAW.DLL",
            "KERNEL32.DLL",
        ],
    ),
    (
        "D3D9.DLL",
        &[
            "USER32.DLL",
            "ADVAPI32.DLL",
            "VERSION.DLL",
            "GDI32.DLL",
            "DDRAW.DLL",
            "KERNEL32.DLL",
            "WINMM.DLL",
        ],
    ),
    (
        "D3DRM.DLL",
        &[
            "NTDLL.DLL",
            "KERNEL32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "GDI32.DLL",
            "DDRAW.DLL",
            "MSVFW32.DLL",
            "OLE32.DLL",
            "OLEAUT32.DLL",
        ],
    ),
    ("D3DXOF.DLL", &["KERNEL32.DLL"]),
    ("DCIMAN32.DLL", &["KERNEL32.DLL"]),
    (
        "DDRAW.DLL",
        &[
            "NTDLL.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "VERSION.DLL",
            "KERNEL32.DLL",
            "GDI32.DLL",
        ],
    ),
    (
        "DINPUT.DLL",
        &["KERNEL32.DLL", "ADVAPI32.DLL", "USER32.DLL", "WINMM.DLL"],
    ),
    (
        "DINPUT8.DLL",
        &["KERNEL32.DLL", "ADVAPI32.DLL", "USER32.DLL"],
    ),
    (
        "DMBAND.DLL",
        &["KERNEL32.DLL", "MSVCRT.DLL", "ADVAPI32.DLL", "OLE32.DLL"],
    ),
    (
        "DMCOMPOS.DLL",
        &["KERNEL32.DLL", "MSVCRT.DLL", "ADVAPI32.DLL", "OLE32.DLL"],
    ),
    (
        "DMIME.DLL",
        &[
            "KERNEL32.DLL",
            "MSVCRT.DLL",
            "WINMM.DLL",
            "ADVAPI32.DLL",
            "OLE32.DLL",
            "USER32.DLL",
            "DSOUND.DLL",
        ],
    ),
    (
        "DMLOADER.DLL",
        &["KERNEL32.DLL", "MSVCRT.DLL", "ADVAPI32.DLL", "OLE32.DLL"],
    ),
    (
        "DMSTYLE.DLL",
        &["KERNEL32.DLL", "MSVCRT.DLL", "ADVAPI32.DLL", "OLE32.DLL"],
    ),
    (
        "DMUSIC.DLL",
        &[
            "KERNEL32.DLL",
            "MSVCRT.DLL",
            "WINMM.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "RPCRT4.DLL",
            "OLE32.DLL",
            "MSACM32.DLL",
            "DSOUND.DLL",
        ],
    ),
    ("DPLAY.DLL", &["KERNEL32.DLL", "USER32.DLL", "ADVAPI32.DLL"]),
    (
        "DPLAYX.DLL",
        &[
            "KERNEL32.DLL",
            "RPCRT4.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "WINMM.DLL",
        ],
    ),
    (
        "DPNET.DLL",
        &[
            "KERNEL32.DLL",
            "WINMM.DLL",
            "OLE32.DLL",
            "MSVCRT.DLL",
            "WSOCK32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
        ],
    ),
    (
        "DSOUND.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "OLE32.DLL",
            "WINMM.DLL",
            "VERSION.DLL",
            "RPCRT4.DLL",
        ],
    ),
    (
        "DXDIAGN.DLL",
        &[
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "WINMM.DLL",
            "VERSION.DLL",
            "OLE32.DLL",
            "OLEAUT32.DLL",
        ],
    ),
    ("GDI32.DLL", &["KERNEL32.DLL", "ADVAPI32.DLL"]),
    (
        "GLU32.DLL",
        &["CRTDLL.DLL", "OPENGL32.DLL", "KERNEL32.DLL", "USER32.DLL"],
    ),
    ("IMAGEHLP.DLL", &["KERNEL32.DLL"]),
    (
        "IPHLPAPI.DLL",
        &[
            "MSVCRT.DLL",
            "KERNEL32.DLL",
            "WS2_32.DLL",
            "ICMP.DLL",
            "DHCPCSVC.DLL",
            "IPCFGDLL.DLL",
        ],
    ),
    ("LZ32.DLL", &["KERNEL32.DLL"]),
    (
        "MFC42.DLL",
        &["MSVCRT.DLL", "KERNEL32.DLL", "GDI32.DLL", "USER32.DLL"],
    ),
    ("MPR.DLL", &["KERNEL32.DLL", "USER32.DLL", "ADVAPI32.DLL"]),
    (
        "MSACM32.DLL",
        &[
            "GDI32.DLL",
            "USER32.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
            "WINMM.DLL",
        ],
    ),
    (
        "MSIMG32.DLL",
        &[
            "MSVCRT.DLL",
            "NTDLL.DLL",
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
        ],
    ),
    ("MSVCRT.DLL", &["KERNEL32.DLL"]),
    (
        "MSVFW32.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "GDI32.DLL",
            "WINMM.DLL",
            "DCIMAN32.DLL",
            "COMCTL32.DLL",
            "SHELL32.DLL",
            "MPR.DLL",
        ],
    ),
    ("MSXML.DLL", &["OLE32.DLL", "SHLWAPI.DLL", "KERNEL32.DLL"]),
    ("NETAPI32.DLL", &["NETBIOS.DLL"]),
    ("NTDLL.DLL", &["KERNEL32.DLL"]),
    (
        "OLE32.DLL",
        &["GDI32.DLL", "USER32.DLL", "ADVAPI32.DLL", "KERNEL32.DLL"],
    ),
    (
        "OLEAUT32.DLL",
        &[
            "OLE32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
        ],
    ),
    (
        "OLEDLG.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "ADVAPI32.DLL",
            "OLE32.DLL",
            "MSVCRT20.DLL",
        ],
    ),
    (
        "OLEPRO32.DLL",
        &[
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "OLE32.DLL",
            "ADVAPI32.DLL",
            "OLEAUT32.DLL",
        ],
    ),
    ("OLESVR32.DLL", &["KERNEL32.DLL"]),
    (
        "OPENGL32.DLL",
        &[
            "CRTDLL.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
            "GDI32.DLL",
            "GLU32.DLL",
            "DCIMAN32.DLL",
            "USER32.DLL",
        ],
    ),
    (
        "QUARTZ.DLL",
        &[
            "KERNEL32.DLL",
            "MSVCRT.DLL",
            "GDI32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "OLE32.DLL",
            "OLEAUT32.DLL",
            "WINMM.DLL",
            "RPCRT4.DLL",
        ],
    ),
    (
        "RASAPI32.DLL",
        &[
            "KERNEL32.DLL",
            "GDI32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "MPR.DLL",
            "NETAPI32.DLL",
            "TAPI32.DLL",
            "MSPWL32.DLL",
            "SVRAPI.DLL",
            "SECUR32.DLL",
            "WSOCK32.DLL",
        ],
    ),
    (
        "RICHED20.DLL",
        &[
            "CRTDLL.DLL",
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "ADVAPI32.DLL",
        ],
    ),
    (
        "RICHED32.DLL",
        &[
            "OLE32.DLL",
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "SHELL32.DLL",
        ],
    ),
    (
        "RPCRT4.DLL",
        &["ADVAPI32.DLL", "KERNEL32.DLL", "USER32.DLL"],
    ),
    (
        "SETUPAPI.DLL",
        &[
            "NTDLL.DLL",
            "KERNEL32.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "ADVAPI32.DLL",
            "SHELL32.DLL",
            "LZ32.DLL",
            "COMDLG32.DLL",
            "COMCTL32.DLL",
            "VERSION.DLL",
            "WINSPOOL.DRV",
            "CFGMGR32.DLL",
            "MPR.DLL",
            "RPCRT4.DLL",
        ],
    ),
    (
        "SHDOCVW.DLL",
        &[
            "KERNEL32.DLL",
            "SHLWAPI.DLL",
            "GDI32.DLL",
            "USER32.DLL",
            "ADVAPI32.DLL",
            "COMCTL32.DLL",
            "SHELL32.DLL",
        ],
    ),
    (
        "SHELL32.DLL",
        &[
            "GDI32.DLL",
            "USER32.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
            "SHLWAPI.DLL",
            "COMCTL32.DLL",
        ],
    ),
    (
        "SHFOLDER.DLL",
        &["USER32.DLL", "KERNEL32.DLL", "ADVAPI32.DLL"],
    ),
    (
        "SHLWAPI.DLL",
        &["GDI32.DLL", "KERNEL32.DLL", "USER32.DLL", "ADVAPI32.DLL"],
    ),
    (
        "STREAMCI.DLL",
        &[
            "SETUPAPI.DLL",
            "OLE32.DLL",
            "MSVCRT.DLL",
            "ADVAPI32.DLL",
            "KERNEL32.DLL",
        ],
    ),
    (
        "TAPI32.DLL",
        &[
            "USER32.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
            "MSVCRT.DLL",
            "RPCRT4.DLL",
        ],
    ),
    (
        "URLMON.DLL",
        &[
            "OLE32.DLL",
            "SHLWAPI.DLL",
            "USER32.DLL",
            "GDI32.DLL",
            "ADVAPI32.DLL",
            "KERNEL32.DLL",
            "VERSION.DLL",
        ],
    ),
    ("USER32.DLL", &["KERNEL32.DLL", "GDI32.DLL", "ADVAPI32.DLL"]),
    ("VERSION.DLL", &["KERNEL32.DLL"]),
    (
        "WININET.DLL",
        &["SHLWAPI.DLL", "ADVAPI32.DLL", "KERNEL32.DLL", "USER32.DLL"],
    ),
    ("WINMM.DLL", &["KERNEL32.DLL", "USER32.DLL", "ADVAPI32.DLL"]),
    ("WINSPOOL.DRV", &["KERNEL32.DLL", "GDI32.DLL", "USER32.DLL"]),
    (
        "WINTRUST.DLL",
        &[
            "MSVCRT.DLL",
            "CRYPT32.DLL",
            "MSOSS.DLL",
            "USER32.DLL",
            "KERNEL32.DLL",
            "ADVAPI32.DLL",
        ],
    ),
    ("WNASPI32.DLL", &["KERNEL32.DLL"]),
    ("WOW32.DLL", &["KERNEL32.DLL"]),
    (
        "WS2_32.DLL",
        &[
            "ADVAPI32.DLL",
            "KERNEL32.DLL",
            "MSVCRT.DLL",
            "USER32.DLL",
            "WS2HELP.DLL",
        ],
    ),
    ("WSOCK32.DLL", &["KERNEL32.DLL"]),
];

/// The DLLs Windows 98 SE's `dll` imports, in import table order: none
/// for a DLL the table doesn't have.
pub(super) fn of(dll: &str) -> &'static [&'static str] {
    IMPORTS
        .binary_search_by(|(name, _)| name.cmp(&dll))
        .map_or(&[], |i| IMPORTS[i].1)
}

#[cfg(test)]
mod tests {
    use super::{IMPORTS, of};

    #[test]
    fn the_table_is_sorted_and_finds_each_dll() {
        assert!(IMPORTS.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(of("QUARTZ.DLL")[1], "MSVCRT.DLL");
        assert!(of("KERNEL32.DLL").is_empty());
    }

    #[test]
    fn every_dll_in_the_table_is_built_in() {
        for (name, _) in IMPORTS {
            assert!(super::super::stubs::find_dll(name).is_some(), "{name}");
        }
    }

    /// A built-in DLL added later gets its row, from the probe, or a place
    /// among those the module comment names.
    #[test]
    fn every_built_in_dll_has_a_row_or_a_reason() {
        let none = [
            "KERNEL32.DLL",
            "IMM32.DLL",
            "GLIDE2X.DLL",
            "GLIDE3X.DLL",
            "WING32.DLL",
        ];
        for dll in super::super::stubs::DLLS {
            let row = IMPORTS
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(dll.name));
            let exempt = none.iter().any(|name| name.eq_ignore_ascii_case(dll.name));
            assert!(row != exempt, "{}", dll.name);
        }
    }
}
