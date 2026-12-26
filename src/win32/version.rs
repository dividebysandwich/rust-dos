//! The version of Windows the built-in Windows is: Windows 95 (the
//! default), Windows 98 or Windows 98 Second Edition, by the
//! `windows_version` setting.
//!
//! The setting is read when the first program starts (`start`), and the
//! processes see that version until the last of them ends, so a change
//! of the setting doesn't reach a program halfway. It is kept in saved
//! states with the rest of the built-in Windows.
//!
//! The version shows in GetVersion and GetVersionEx, in MSVCRT's
//! `_osver` and `_winver`, and in the registry's version values. Windows
//! 98 also has functions Windows 95 doesn't: `ONLY_98` lists those of
//! the built-in DLLs, which their export tables have only under 98, so
//! GetProcAddress doesn't find them under 95 and a program that imports
//! one doesn't load, as on Windows 95.
//!
//! The desktop's depth, the `windows_color_depth` setting, is read at the
//! same time and kept the same way: the adapter's own, 8 bits a pixel with
//! a system palette (`palette_desktop`), 16 bits a pixel, or True Color of
//! 24 or 32 bits a pixel (`screen::desktop_bpp`). So is its size, the
//! `windows_resolution` setting (`own_size`). Display Properties changes
//! the depth halfway, for the running programs and as the setting for those
//! that start later (`sysparams::set_desktop_depth`), and
//! ChangeDisplaySettings for the running programs until the one that asked
//! ends (`screen::set_desktop_mode_for`).

use crate::cpu::Cpu;

pub use crate::config::WindowsVersion;

crate::state_enum!(WindowsVersion {
    WindowsVersion::Win95,
    WindowsVersion::Win98,
    WindowsVersion::Win98Se,
});

/// The version the running programs see.
pub fn current(cpu: &Cpu) -> WindowsVersion {
    cpu.bus.win32.os
}

/// The version the next program sees: the setting while no program
/// runs, else the version the running ones see.
pub fn shown(win32: &super::Win32) -> WindowsVersion {
    if win32.active() {
        win32.os
    } else {
        win32.version
    }
}

/// Whether the running programs see Windows 98 (either edition).
pub fn is_98(cpu: &Cpu) -> bool {
    current(cpu).is_98()
}

crate::state_enum!(crate::config::DesktopDepth {
    crate::config::DesktopDepth::Adapter,
    crate::config::DesktopDepth::Palette,
    crate::config::DesktopDepth::HighColor,
    crate::config::DesktopDepth::TrueColor24,
    crate::config::DesktopDepth::TrueColor32,
});

crate::state_enum!(crate::config::DesktopSize {
    crate::config::DesktopSize::Vga,
    crate::config::DesktopSize::Svga,
    crate::config::DesktopSize::Xga,
});

/// The W32 section's version that first keeps the desktop's own size:
/// the desktop of an older one was 640x480.
pub const SIZE_SAVED: u16 = 73;

/// The desktop's own size the running processes have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnSize(pub crate::config::DesktopSize);

impl crate::savestate::State for OwnSize {
    fn save(&self, w: &mut crate::savestate::Writer) {
        crate::savestate::State::save(&self.0, w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        // Bytes outside a section are in this rust-dos's own layout.
        if r.version().is_some_and(|v| v < SIZE_SAVED) {
            *self = OwnSize::default();
            return Ok(());
        }
        crate::savestate::State::load(&mut self.0, r)
    }
}

/// The W32 section's version that first keeps the desktop's own depth
/// beside the one it has (`Win32::own_depth`): in an older one only
/// Display Properties changed the depth, which makes both the same.
pub const OWN_DEPTH_SAVED: u16 = 149;

/// A W32 section of `version` was loaded: one older than
/// `OWN_DEPTH_SAVED` has no own depth, which is the depth it has. What
/// programs wrote to DR0 to DR3 is in no state, and is 0 after each load.
pub fn loaded(win32: &mut super::Win32, version: u16) {
    win32.written_dr = Default::default();
    if version < OWN_DEPTH_SAVED {
        *win32.own_depth = win32.desktop_depth;
    }
    if version < super::wsock32::ANSWER_BLOCK_SAVED {
        super::wsock32::restore_answer_blocks(win32);
    }
    if version < super::kernel32::console::TITLE_SAVED {
        super::kernel32::console::restore_titles(win32);
    }
    super::ddraw::links::mend(win32, version);
}

/// The first program starts: the settings become the version the
/// processes see and the depth and size of their desktop.
pub fn start(win32: &mut super::Win32) {
    if win32.processes.is_empty() {
        win32.os = win32.version;
        win32.desktop_depth = win32.depth;
        *win32.own_depth = win32.depth;
        win32.own_size = OwnSize(win32.desktop);
    }
}

/// The desktop's own size, in pixels: the `windows_resolution` setting's
/// when the first running program started.
pub fn own_size(win32: &super::Win32) -> (u32, u32) {
    win32.own_size.0.size()
}

/// The registry's value of the desktop's own size (`own_size`), as a
/// .reg file to put over the seed and the registry file: the Resolution
/// of HKLM\Config\0001\Display\Settings, which Display Properties
/// writes on Windows, so it says what GetSystemMetrics does.
pub fn display_registry_values(win32: &super::Win32) -> String {
    let (w, h) = own_size(win32);
    format!(
        "REGEDIT4\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\Config\\0001\\Display\\Settings]\r\n\
         \"Resolution\"=\"{w},{h}\"\r\n"
    )
}

/// Whether the desktop has 256 colours from a palette
/// (`windows_color_depth=8`).
pub fn palette_desktop(cpu: &Cpu) -> bool {
    cpu.bus.win32.desktop_depth == crate::config::DesktopDepth::Palette
}

/// What a version of Windows reports about itself.
pub struct Info {
    /// GetVersion's value.
    pub get_version: u32,
    pub major: u32,
    pub minor: u32,
    /// GetVersionEx's dwBuildNumber: the version in the high word and
    /// the build in the low.
    pub build: u32,
    /// GetVersionEx's szCSDVersion.
    pub csd: &'static str,
    /// The registry's values in
    /// HKLM\Software\Microsoft\Windows\CurrentVersion.
    pub version_number: &'static str,
    pub version_name: &'static str,
    pub product_name: &'static str,
    pub sub_version: &'static str,
    /// MSVCRT's _osver: GetVersion's high word, which Windows 98's
    /// MSVCRT keeps with its top bit.
    pub osver: u32,
}

/// The DirectX installed: what the registry gives in
/// HKLM\Software\Microsoft\DirectX and the version resources of
/// DirectX's DLLs (verdll.rs) have, both from `file`. The built-in DLLs
/// are the same under every version of Windows and include D3D8.DLL,
/// DINPUT8.DLL and D3D9.DLL, so the DirectX is the newest a real machine
/// of that version could have: 9.0c for Windows 98 (4.09.00.0904), and
/// 8.0a for Windows 95, which 8.1 and 9 don't support (4.08.00.0400, as
/// 8.0's). A registry with the DirectX Windows came with (6.0 or 6.1)
/// told programs that check it, such as Black & White, that they can't
/// run, and one with 8.1 told The Sims 2's setup, which needs 9.0c, the
/// same.
///
/// DirectX 9.0c's redistributable (its DXVER.INF) writes Version
/// "4.09.00.0904", RC "0" and Debug "0", and nothing in it writes
/// InstalledVersion, which Windows 98 SE's own registry doesn't have
/// either (it has Version "4.06.03.0518" and RC "0"). Wine's
/// loader/wine.inf.in (commit 77360558) writes InstalledVersion
/// 00 00 00 09 00 00 00 00 with the same Version, which no 9.0c install
/// on Windows 98 does, so under 98 the value is deleted.
pub struct DirectX {
    /// The DLLs' file version, and the registry's Version from it.
    pub file: [u16; 4],
    /// Whether the registry has InstalledVersion.
    pub has_installed_version: bool,
}

impl DirectX {
    /// The registry's Version: "4.09.00.0904".
    pub fn version(&self) -> String {
        let [a, b, c, d] = self.file;
        format!("{}.{:02}.{:02}.{:04}", a, b, c, d)
    }

    /// The registry's InstalledVersion: the major and minor version as
    /// two big-endian double words, 8 and 1 for 8.1, 9 and 0 for 9.0c.
    pub fn installed(&self) -> [u8; 8] {
        [0, 0, 0, self.file[1] as u8, 0, 0, 0, self.file[2] as u8]
    }
}

static DIRECTX_8_0A: DirectX = DirectX {
    file: [4, 8, 0, 400],
    has_installed_version: true,
};
static DIRECTX_9_0C: DirectX = DirectX {
    file: [4, 9, 0, 904],
    has_installed_version: false,
};

/// The DirectX installed under `version`.
pub fn directx(version: WindowsVersion) -> &'static DirectX {
    match version {
        WindowsVersion::Win95 => &DIRECTX_8_0A,
        WindowsVersion::Win98 | WindowsVersion::Win98Se => &DIRECTX_9_0C,
    }
}

static WIN95: Info = Info {
    get_version: 0xC000_0004,
    major: 4,
    minor: 0,
    build: 0x0400_03B6,
    csd: "",
    version_number: "4.00.950",
    version_name: "Windows 95",
    product_name: "Microsoft Windows 95",
    sub_version: "",
    osver: 0x4000,
};

static WIN98: Info = Info {
    get_version: 0xC000_0A04,
    major: 4,
    minor: 10,
    build: 0x040A_07CE,
    csd: " ",
    version_number: "4.10.1998",
    version_name: "Windows 98",
    product_name: "Microsoft Windows 98",
    sub_version: " ",
    osver: 0xC000,
};

static WIN98SE: Info = Info {
    get_version: 0xC000_0A04,
    major: 4,
    minor: 10,
    build: 0x040A_08AE,
    csd: " A ",
    version_number: "4.10.2222",
    version_name: "Windows 98",
    product_name: "Microsoft Windows 98",
    sub_version: " A ",
    osver: 0xC000,
};

pub fn info(version: WindowsVersion) -> &'static Info {
    match version {
        WindowsVersion::Win95 => &WIN95,
        WindowsVersion::Win98 => &WIN98,
        WindowsVersion::Win98Se => &WIN98SE,
    }
}

/// The version values of the registry, as a .reg file to put over the
/// seed and the registry file: they are the system's, so a registry
/// saved under another version doesn't keep its own.
pub fn registry_values(version: WindowsVersion) -> String {
    let i = info(version);
    let dx = directx(version);
    let installed = if dx.has_installed_version {
        let bytes: Vec<String> = dx.installed().iter().map(|b| format!("{:02x}", b)).collect();
        format!("hex:{}", bytes.join(","))
    } else {
        "-".to_string()
    };
    format!(
        "REGEDIT4\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\DirectX]\r\n\
         \"Version\"=\"{}\"\r\n\
         \"InstalledVersion\"={}\r\n\
         \"RC\"=\"0\"\r\n\
         \"Debug\"=\"0\"\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion]\r\n\
         \"VersionNumber\"=\"{}\"\r\n\
         \"Version\"=\"{}\"\r\n\
         \"ProductName\"=\"{}\"\r\n\
         \"SubVersionNumber\"=\"{}\"\r\n",
        dx.version(),
        installed,
        i.version_number,
        i.version_name,
        i.product_name,
        i.sub_version
    )
}

/// The functions of the built-in DLLs that Windows 98 has and Windows
/// 95 doesn't, by DLL. Microsoft's documentation of each names Windows
/// 98 as the first of the 9x line to have it, or Windows 95 OSR2.5's
/// KERNEL32 or ADVAPI32 doesn't export it and Windows 98 SE's does
/// (IsProcessorFeaturePresent, SetThreadExecutionState).
pub static ONLY_98: &[(&str, &[&str])] = &[
    (
        "USER32.DLL",
        &[
            "GetAncestor",
            "SendInput",
            "TrackMouseEvent",
            "EnumDisplayDevicesA",
            "ChangeDisplaySettingsExA",
            "GetMenuInfo",
            "SetMenuInfo",
            "GetAltTabInfo",
            "GetComboBoxInfo",
            "GetTitleBarInfo",
            "GetWindowInfo",
            "GetGUIThreadInfo",
            "MonitorFromWindow",
            "MonitorFromPoint",
            "MonitorFromRect",
            "GetMonitorInfoA",
            "GetMonitorInfoW",
            "EnumDisplayMonitors",
            "AnimateWindow",
            "GetCursorInfo",
        ],
    ),
    (
        "KERNEL32.DLL",
        &[
            "IsDebuggerPresent",
            "InterlockedCompareExchange",
            "InterlockedExchangeAdd",
            "TryEnterCriticalSection",
            "GetFileAttributesExA",
            "GetFileAttributesExW",
            "GetLongPathNameA",
            "IsProcessorFeaturePresent",
            "SetThreadExecutionState",
            // Windows 98's shared stubs that Windows 95 OSR2.5's KERNEL32
            // (4.00.1111) doesn't export.
            "ConvertThreadToFiber",
            "CreateFiber",
            "DeleteFiber",
            "SwitchToFiber",
            "CopyFileExA",
            "CopyFileExW",
            "CreateWaitableTimerW",
            "EnumCalendarInfoExW",
            "EnumDateFormatsExW",
            "FindFirstFileExA",
            "FindFirstFileExW",
            "GetCPInfoExW",
            "GetCalendarInfoW",
            "GetLongPathNameW",
            "GetProcessPriorityBoost",
            "GetThreadPriorityBoost",
            "OpenWaitableTimerW",
            "ReadDirectoryChangesW",
            "ReadFileScatter",
            "SetCalendarInfoW",
            "SetCriticalSectionSpinCount",
            "SetProcessAffinityMask",
            "SetProcessPriorityBoost",
            "SetThreadIdealProcessor",
            "SetThreadPriorityBoost",
            "SignalObjectAndWait",
            "SwitchToThread",
            "VirtualAllocEx",
            "VirtualFreeEx",
            "WriteFileGather",
        ],
    ),
    (
        "ADVAPI32.DLL",
        // Shared stubs too, which Windows 95 OSR2.5's ADVAPI32 doesn't
        // export (fixtures/probe-advapi32-stubs).
        &[
            "BuildExplicitAccessWithNameA",
            "BuildExplicitAccessWithNameW",
            "BuildImpersonateExplicitAccessWithNameA",
            "BuildImpersonateExplicitAccessWithNameW",
            "BuildImpersonateTrusteeA",
            "BuildImpersonateTrusteeW",
            "BuildSecurityDescriptorA",
            "BuildSecurityDescriptorW",
            "BuildTrusteeWithNameA",
            "BuildTrusteeWithNameW",
            "BuildTrusteeWithSidA",
            "BuildTrusteeWithSidW",
            "CancelOverlappedAccess",
            "ConvertAccessToSecurityDescriptorA",
            "ConvertAccessToSecurityDescriptorW",
            "ConvertSecurityDescriptorToAccessA",
            "ConvertSecurityDescriptorToAccessNamedA",
            "ConvertSecurityDescriptorToAccessNamedW",
            "ConvertSecurityDescriptorToAccessW",
            "DuplicateTokenEx",
            "GetAccessPermissionsForObjectA",
            "GetAccessPermissionsForObjectW",
            "GetAuditedPermissionsFromAclA",
            "GetAuditedPermissionsFromAclW",
            "GetCurrentHwProfileA",
            "GetCurrentHwProfileW",
            "GetEffectiveRightsFromAclA",
            "GetEffectiveRightsFromAclW",
            "GetExplicitEntriesFromAclA",
            "GetExplicitEntriesFromAclW",
            "GetMultipleTrusteeA",
            "GetMultipleTrusteeOperationA",
            "GetMultipleTrusteeOperationW",
            "GetMultipleTrusteeW",
            "GetNamedSecurityInfoA",
            "GetNamedSecurityInfoExA",
            "GetNamedSecurityInfoExW",
            "GetNamedSecurityInfoW",
            "GetOverlappedAccessResults",
            "GetSecurityInfo",
            "GetSecurityInfoExA",
            "GetSecurityInfoExW",
            "GetTrusteeNameA",
            "GetTrusteeNameW",
            "GetTrusteeTypeA",
            "GetTrusteeTypeW",
            "LookupSecurityDescriptorPartsA",
            "LookupSecurityDescriptorPartsW",
            "ObjectDeleteAuditAlarmA",
            "ObjectDeleteAuditAlarmW",
            "SetEntriesInAccessListA",
            "SetEntriesInAccessListW",
            "SetEntriesInAclA",
            "SetEntriesInAclW",
            "SetEntriesInAuditListA",
            "SetEntriesInAuditListW",
            "SetNamedSecurityInfoA",
            "SetNamedSecurityInfoExA",
            "SetNamedSecurityInfoExW",
            "SetNamedSecurityInfoW",
            "SetSecurityInfo",
            "SetSecurityInfoExA",
            "SetSecurityInfoExW",
            "TrusteeAccessToObjectA",
            "TrusteeAccessToObjectW",
        ],
    ),
];

/// Whether the DLL `dll` exports `function` under `version`.
pub fn exports(version: WindowsVersion, dll: &str, function: &str) -> bool {
    version.is_98()
        || !ONLY_98
            .iter()
            .any(|(d, names)| d.eq_ignore_ascii_case(dll) && names.contains(&function))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// USER32's TrackMouseEvent is Windows 98's, and COMCTL32's
    /// _TrackMouseEvent is there under Windows 95 too, as COMCTL32 has it
    /// from 4.70 on (Windows 95 OSR2, NT 4.0, Internet Explorer 3.01).
    #[test]
    fn comctl32_tracks_the_mouse_under_every_version() {
        use WindowsVersion::*;
        assert!(!exports(Win95, "USER32.DLL", "TrackMouseEvent"));
        assert!(exports(Win98, "USER32.DLL", "TrackMouseEvent"));
        for version in [Win95, Win98, Win98Se] {
            assert!(exports(version, "COMCTL32.DLL", "_TrackMouseEvent"));
        }
    }

    /// Windows 95 OSR2.5's KERNEL32 exports neither of these, and
    /// Windows 98 SE's does. Both have QueueUserAPC and PeekNamedPipe.
    #[test]
    fn processor_features_and_execution_state_are_windows_98s() {
        use WindowsVersion::*;
        for name in ["IsProcessorFeaturePresent", "SetThreadExecutionState"] {
            assert!(!exports(Win95, "KERNEL32.DLL", name));
            assert!(exports(Win98Se, "KERNEL32.DLL", name));
        }
        for name in ["QueueUserAPC", "PeekNamedPipe"] {
            assert!(exports(Win95, "KERNEL32.DLL", name));
        }
    }

    /// A state keeps the desktop's own size; one of a W32 section older
    /// than `SIZE_SAVED` has none, and its desktop was 640x480.
    #[test]
    fn a_state_keeps_the_desktops_own_size_and_an_older_one_is_640x480() {
        use crate::config::DesktopSize;
        use crate::savestate::{Reader, State, Writer};
        let size = OwnSize(DesktopSize::Xga);
        let mut w = Writer::new();
        w.section(b"TEST", SIZE_SAVED, |w| size.save(w));
        let mut back = OwnSize::default();
        let mut r = Reader::new(&w.buf);
        back.load(&mut r.section(b"TEST", SIZE_SAVED).unwrap())
            .unwrap();
        assert_eq!(back, size);
        // Version 72 saved nothing of it: nothing is read.
        let mut w = Writer::new();
        w.section(b"TEST", 72, |_| {});
        let mut r = Reader::new(&w.buf);
        let mut section = r.section_of(b"TEST", &[72, SIZE_SAVED]).unwrap();
        let mut old = OwnSize(DesktopSize::Svga);
        old.load(&mut section).unwrap();
        assert!(section.is_empty());
        assert_eq!(old, OwnSize(DesktopSize::Vga));
        // Bytes read outside a section are this build's layout.
        let mut w = Writer::new();
        size.save(&mut w);
        let mut r = Reader::new(&w.buf);
        let mut bare = OwnSize::default();
        bare.load(&mut r).unwrap();
        assert!(r.is_empty());
        assert_eq!(bare, size);
    }

    /// A W32 section older than `OWN_DEPTH_SAVED` has no own depth: its
    /// desktop's depth, which only Display Properties changed, is the
    /// own one. A newer one keeps the own depth it saved.
    #[test]
    fn an_older_states_own_depth_is_the_one_it_has() {
        use crate::config::DesktopDepth;
        let mut win32 = super::super::Win32 {
            desktop_depth: DesktopDepth::HighColor,
            written_dr: [1; 4],
            ..Default::default()
        };
        loaded(&mut win32, OWN_DEPTH_SAVED - 1);
        assert_eq!(*win32.own_depth, DesktopDepth::HighColor);
        assert_eq!(win32.written_dr, [0; 4]);
        win32.desktop_depth = DesktopDepth::Palette;
        loaded(&mut win32, OWN_DEPTH_SAVED);
        assert_eq!(*win32.own_depth, DesktopDepth::HighColor);
    }
}
