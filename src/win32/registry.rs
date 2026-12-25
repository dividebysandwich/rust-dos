//! The registry: a tree of keys holding named values, the system's,
//! shared by its processes. ADVAPI32's functions (advapi32.rs) work on it
//! through handles, which each belong to the process that opened them.
//!
//! As on Windows 95, there are three trees: HKEY_LOCAL_MACHINE,
//! HKEY_USERS and HKEY_DYN_DATA. The other predefined keys are keys in
//! them: HKEY_CLASSES_ROOT is HKLM\Software\Classes, HKEY_CURRENT_USER is
//! HKU\.Default (Windows 95 without user profiles), HKEY_CURRENT_CONFIG is
//! HKLM\Config\0001. Names are found whatever their case, values keep the
//! order they were first set in, and there is no security.
//!
//! The registry is a text file on drive C:, `C:\REGISTRY.REG`, in the
//! REGEDIT4 format of Windows 95's REGEDIT, so it can be read and edited
//! by hand. When a program first uses the registry, it starts from the
//! keys Windows 95 programs read (`SEED`), with the file's keys and
//! values put over them. Changes are written back to the file when a key
//! is closed or flushed and when the last process ends. Setting a value
//! to the type and data it has is no change, except where the file may
//! have other data: after a failed save or the load of a save state,
//! until the next save. HKEY_DYN_DATA, which Windows 95 makes anew at
//! each start, isn't saved. Without a drive C:, or with one that can't be
//! written, the registry lives until the last process ends.

use crate::cpu::Cpu;

/// The predefined keys' handles.
pub const HKEY_CLASSES_ROOT: u32 = 0x8000_0000;
pub const HKEY_CURRENT_USER: u32 = 0x8000_0001;
pub const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
pub const HKEY_USERS: u32 = 0x8000_0003;
pub const HKEY_CURRENT_CONFIG: u32 = 0x8000_0005;
pub const HKEY_DYN_DATA: u32 = 0x8000_0006;

/// Value types.
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
pub const REG_DWORD: u32 = 4;

/// Where the registry is kept.
pub const FILE: &str = "C:\\REGISTRY.REG";

/// The trees, by the ids of their root keys.
const LOCAL_MACHINE: u32 = 0;
const USERS: u32 = 1;
const DYN_DATA: u32 = 2;
const ROOTS: [&str; 3] = ["HKEY_LOCAL_MACHINE", "HKEY_USERS", "HKEY_DYN_DATA"];
/// The parent of a root key.
const NO_PARENT: u32 = u32::MAX;

/// The handle of the first open key, and how far apart they are: small
/// multiples of four, as kernel objects' handles.
const FIRST_HANDLE: u32 = 0x100;

/// The keys Windows 95 programs read, as a fresh installation has them.
/// The ACM and ICM component records describe the built-in codec managers.
/// Setups use them even when they never load a codec driver by filename.
const SEED: &str = r#"REGEDIT4

; HKEY_CURRENT_CONFIG's display settings and the desktop's WindowMetrics
; as Windows 98 SE has them (fixtures/probe-display-dpi-registry). The
; DPI values are what GetDeviceCaps gives for LOGPIXELSX and LOGPIXELSY
; (DPI in gdi32/dc.rs), and the metrics, in twips, the sizes that
; GetSystemMetrics gives (user32/sysparams.rs): a change to one side
; needs the same change to the other. The fonts are 16-bit LOGFONTs; the
; bytes after the face name, which hold whatever was in memory on
; Windows, are 0 here.
[HKEY_LOCAL_MACHINE\Config\0001\Display\Settings]
"fonts.fon"="vgasys.fon"
"fixedfon.fon"="vgafix.fon"
"oemfonts.fon"="vgaoem.fon"
"DPILogicalX"="96"
"DPILogicalY"="96"
"DPIPhysicalX"="96"
"DPIPhysicalY"="96"
"BitsPerPixel"="8"
"Resolution"="640,480"

[HKEY_LOCAL_MACHINE\Network\Logon]
"username"="User"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID]

[HKEY_LOCAL_MACHINE\Software\Classes\.txt]
@="txtfile"
"Content Type"="text/plain"

[HKEY_LOCAL_MACHINE\Software\Classes\.hlp]
@="hlpfile"

[HKEY_LOCAL_MACHINE\Software\Classes\hlpfile]
@="Help File"

[HKEY_LOCAL_MACHINE\Software\Classes\hlpfile\shell\open\command]
@="C:\\WINDOWS\\winhlp32.exe %1"

[HKEY_LOCAL_MACHINE\Software\Microsoft\DirectX]
"Version"="4.08.00.0400"
"InstalledVersion"=hex:00,00,00,08,00,00,00,00

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion]
"VersionNumber"="4.00.950"
"Version"="Windows 95"
"ProductName"="Microsoft Windows 95"
"SubVersionNumber"=""
"ProductId"="12345-OEM-0012345-12345"
"RegisteredOwner"="User"
"RegisteredOrganization"=""
"SystemRoot"="C:\\WINDOWS"
"ProgramFilesDir"="C:\\Program Files"
"CommonFilesDir"="C:\\Program Files\\Common Files"
"MediaPath"="C:\\WINDOWS\\MEDIA"
"DevicePath"="C:\\WINDOWS\\INF"

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\App Paths]

; Present on Windows 98 SE (fixtures/probe-registry-fonts-key); left empty
; here so pre-installed font names don't interfere with outline loading.
[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Fonts]

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Run]

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\RunOnce]

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Uninstall]

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Setup]
"BootDir"="C:\\"
"WinDir"="C:\\WINDOWS"
"SysDir"="C:\\WINDOWS\\SYSTEM"

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Setup\OptionalComponents\acm]
"Installed"="1"

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Setup\OptionalComponents\icm]
"Installed"="1"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\ComputerName\ComputerName]
"ComputerName"="RUSTDOS"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\FileSystem\CDFS]
"CacheSize"=dword:0000026b
"Prefetch"=dword:000000e4
"PrefetchTail"=dword:00000080

; The video codecs built in (vfw/codec.rs), as Windows 98 SE lists its own
; (fixtures/probe-media-resources). The other versions have them too, as
; they have the codecs: Ancient Evil's setup looks for vidc.IV50 here.
[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources]
@=""

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources\icm]
@="Image Compression"
"Installer"="C:\\WINDOWS\\SYSTEM\\mmsys.cpl"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources\icm\vidc.CVID]
"Description"="Cinepak (TM)"
"Driver"="iccvid.dll"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources\icm\vidc.IV31]
"Description"="Indeo (TM) R3.1"
"Driver"="ir32_32.dll"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources\icm\vidc.IV32]
"Description"="Indeo (TM) R3.2"
"Driver"="ir32_32.dll"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources\icm\vidc.MSVC]
"Description"="Video 1"
"Driver"="msvidc32.dll"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\MediaResources\icm\vidc.IV50]
"Description"="Indeo® video 5.04"
"Driver"="ir50_32.dll"
"FriendlyName"="Indeo® video 5.04"

[HKEY_USERS\.Default\Control Panel\International]
"Locale"="00000409"

[HKEY_USERS\.Default\Control Panel\desktop\WindowMetrics]
"Shell Icon BPP"="16"
"IconSpacingFactor"="100"
"BorderWidth"="-15"
"ScrollWidth"="-240"
"ScrollHeight"="-240"
"CaptionWidth"="-270"
"CaptionHeight"="-270"
"SmCaptionWidth"="-195"
"SmCaptionHeight"="-225"
"MenuWidth"="-270"
"MenuHeight"="-270"
"CaptionFont"=hex:08,00,00,00,00,00,00,00,bc,02,00,00,00,00,00,00,00,00,4d,\
  53,20,53,61,6e,73,20,53,65,72,69,66,00,00,00,00,00,00,00,00,00,00,00,00,\
  00,00,00,00,00,00,00
"SmCaptionFont"=hex:04,00,00,00,00,00,00,00,90,01,00,00,00,00,00,00,00,00,\
  4d,53,20,53,61,6e,73,20,53,65,72,69,66,00,00,00,00,00,00,00,00,00,00,00,\
  00,00,00,00,00,00,00,00
"MenuFont"=hex:08,00,00,00,00,00,00,00,90,01,00,00,00,00,00,00,00,00,4d,53,\
  20,53,61,6e,73,20,53,65,72,69,66,00,00,00,00,00,00,00,00,00,00,00,00,00,\
  00,00,00,00,00,00
"StatusFont"=hex:08,00,00,00,00,00,00,00,90,01,00,00,00,00,00,00,00,00,4d,\
  53,20,53,61,6e,73,20,53,65,72,69,66,00,00,00,00,00,00,00,00,00,00,00,00,\
  00,00,00,00,00,00,00
"MessageFont"=hex:08,00,00,00,00,00,00,00,90,01,00,00,00,00,00,00,00,00,4d,\
  53,20,53,61,6e,73,20,53,65,72,69,66,00,00,00,00,00,00,00,00,00,00,00,00,\
  00,00,00,00,00,00,00
"IconFont"=hex:06,00,00,00,00,00,00,00,90,01,00,00,00,00,00,00,00,00,4d,53,\
  20,53,61,6e,73,20,53,65,72,69,66,00,00,00,00,00,00,00,00,00,00,00,00,00,\
  00,00,00,00,00,00
"IconSpacing"="-1125"
"IconVerticalSpacing"="-1125"

[HKEY_USERS\.Default\Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders]
"Desktop"="C:\\WINDOWS\\Desktop"
"Fonts"="C:\\WINDOWS\\FONTS"
"Programs"="C:\\WINDOWS\\Start Menu\\Programs"
"Start Menu"="C:\\WINDOWS\\Start Menu"
"Startup"="C:\\WINDOWS\\Start Menu\\Programs\\StartUp"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{0BE35203-8F91-11CE-9DE3-00AA004BB851}]
@="CLSID_StdFont"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{0BE35203-8F91-11CE-9DE3-00AA004BB851}\InprocServer32]
@="oleaut32.dll"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{0BE35203-8F91-11CE-9DE3-00AA004BB851}\ProgID]
@="StdFont"

[HKEY_LOCAL_MACHINE\Software\Classes\StdFont]
@="Standard Font"

[HKEY_LOCAL_MACHINE\Software\Classes\StdFont\CLSID]
@="{0BE35203-8F91-11CE-9DE3-00AA004BB851}"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{0BE35204-8F91-11CE-9DE3-00AA004BB851}]
@="CLSID_StdPict"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{0BE35204-8F91-11CE-9DE3-00AA004BB851}\InprocServer32]
@="oleaut32.dll"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{0BE35204-8F91-11CE-9DE3-00AA004BB851}\ProgID]
@="StdPicture"

[HKEY_LOCAL_MACHINE\Software\Classes\StdPicture\CLSID]
@="{0BE35204-8F91-11CE-9DE3-00AA004BB851}"

[HKEY_LOCAL_MACHINE\Software\Classes\Interface\{00000000-0000-0000-C000-000000000046}]
@="IUnknown"

[HKEY_LOCAL_MACHINE\Software\Classes\Interface\{00000000-0000-0000-C000-000000000046}\ProxyStubClsid32]
@="{00000320-0000-0000-C000-000000000046}"

[HKEY_LOCAL_MACHINE\Software\Classes\Interface\{00000001-0000-0000-C000-000000000046}]
@="IClassFactory"

[HKEY_LOCAL_MACHINE\Software\Classes\Interface\{00000001-0000-0000-C000-000000000046}\ProxyStubClsid32]
@="{00000320-0000-0000-C000-000000000046}"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\1.0]
@="OLE Automation"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\1.0\0\win32]
@="C:\\WINDOWS\\SYSTEM\\STDOLE32.TLB"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\1.0\FLAGS]
@="0"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\1.0\HELPDIR]
@="C:\\WINDOWS\\SYSTEM"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\2.0]
@="OLE Automation"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\2.0\0\win32]
@="C:\\WINDOWS\\SYSTEM\\STDOLE2.TLB"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\2.0\FLAGS]
@="0"

[HKEY_LOCAL_MACHINE\Software\Classes\TypeLib\{00020430-0000-0000-C000-000000000046}\2.0\HELPDIR]
@="C:\\WINDOWS\\SYSTEM"
"#;

/// The extensions a fresh Windows 98 SE has a key for under
/// HKEY_CLASSES_ROOT (classes98.reg), which Windows 98 gets too. They
/// go in before the seed and the registry file, so that RegEnumKeyEx
/// gives them first, in Windows' order, and a value that the seed or
/// the file sets wins.
const CLASSES_98_SEED: &str = include_str!("classes98.reg");

/// The same for Windows 95 OSR2.5 (classes95.reg).
const CLASSES_95_SEED: &str = include_str!("classes95.reg");

/// Whether a fresh Windows names the type `class` for one of its
/// extensions (classes98.reg and classes95.reg). Windows is taken to have
/// the keys of these types, which no probe has listed. The registry here
/// has only some of them (#4048).
pub fn windows_has_type(class: &str) -> bool {
    // The files write a backslash twice, as in `CLSID\\{...}`.
    let value = format!("@=\"{}\"", class.replace('\\', "\\\\"));
    [CLASSES_98_SEED, CLASSES_95_SEED]
        .iter()
        .any(|seed| seed.lines().any(|line| line.eq_ignore_ascii_case(&value)))
}

/// The types that WordPad and Notepad open, the same on Windows 98 SE and
/// 95 OSR2.5 (document_types.reg), so that ShellExecute of a readme starts
/// one of them. Metal Gear Solid's setup opens its README.RTF (#4048).
const DOCUMENT_TYPES: &str = include_str!("document_types.reg");

/// The registrations of MSXML.DLL's DOM document classes (msxml/mod.rs),
/// as Windows 98 SE has them from its Internet Explorer 5
/// (fixtures/probe-msxml-dom), without the type library that the
/// built-in DLL doesn't have. A setup that registers MSXML 3 makes its
/// MSXML3.DLL the classes' server, and their objects then come from
/// it, as on Windows. They go in before the registry file, so that its
/// keys win.
const MSXML_SEED: &str = r#"REGEDIT4

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF90-7B36-11d2-B20E-00C04F983E60}]
@="XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF90-7B36-11d2-B20E-00C04F983E60}\InProcServer32]
@="C:\\WINDOWS\\SYSTEM\\MSXML.DLL"
"ThreadingModel"="Both"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF90-7B36-11d2-B20E-00C04F983E60}\ProgID]
@="Microsoft.XMLDOM.1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF90-7B36-11d2-B20E-00C04F983E60}\VersionIndependentProgID]
@="Microsoft.XMLDOM"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF90-7B36-11d2-B20E-00C04F983E60}\Version]
@="1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.XMLDOM]
@="XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.XMLDOM\CLSID]
@="{2933BF90-7B36-11d2-B20E-00C04F983E60}"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.XMLDOM\CurVer]
@="Microsoft.XMLDOM.1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.XMLDOM.1.0]
@="XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.XMLDOM.1.0\CLSID]
@="{2933BF90-7B36-11d2-B20E-00C04F983E60}"

[HKEY_LOCAL_MACHINE\Software\Classes\MSXML.DOMDocument]
@="XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\MSXML.DOMDocument\CLSID]
@="{2933BF90-7B36-11d2-B20E-00C04F983E60}"

[HKEY_LOCAL_MACHINE\Software\Classes\MSXML.DOMDocument\CurVer]
@="Microsoft.XMLDOM.1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF91-7B36-11d2-B20E-00C04F983E60}]
@="Free Threaded XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF91-7B36-11d2-B20E-00C04F983E60}\InProcServer32]
@="C:\\WINDOWS\\SYSTEM\\MSXML.DLL"
"ThreadingModel"="Both"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF91-7B36-11d2-B20E-00C04F983E60}\ProgID]
@="Microsoft.FreeThreadedXMLDOM.1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF91-7B36-11d2-B20E-00C04F983E60}\VersionIndependentProgID]
@="Microsoft.FreeThreadedXMLDOM"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{2933BF91-7B36-11d2-B20E-00C04F983E60}\Version]
@="1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.FreeThreadedXMLDOM]
@="Free Threaded XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.FreeThreadedXMLDOM\CLSID]
@="{2933BF91-7B36-11d2-B20E-00C04F983E60}"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.FreeThreadedXMLDOM\CurVer]
@="Microsoft.FreeThreadedXMLDOM.1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\MSXML.FreeThreadedDOMDocument]
@="Free Threaded XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\MSXML.FreeThreadedDOMDocument\CLSID]
@="{2933BF91-7B36-11d2-B20E-00C04F983E60}"

[HKEY_LOCAL_MACHINE\Software\Classes\MSXML.FreeThreadedDOMDocument\CurVer]
@="Microsoft.FreeThreadedXMLDOM.1.0"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.FreeThreadedXMLDOM.1.0]
@="Free Threaded XML DOM Document"

[HKEY_LOCAL_MACHINE\Software\Classes\Microsoft.FreeThreadedXMLDOM.1.0\CLSID]
@="{2933BF91-7B36-11d2-B20E-00C04F983E60}"
"#;

/// The user's start and search pages, which the WebBrowser control's
/// GoHome and GoSearch go to, as a fresh Windows 98 SE has them
/// (`fixtures/probe-webbrowser/fail-win98se-86box.txt`, 8f). Only a new
/// registry gets them, so that a program can delete them (8g).
const IE_PAGES_SEED: &str = r#"REGEDIT4

[HKEY_CURRENT_USER\Software\Microsoft\Internet Explorer\Main]
"Start Page"="http://www.msn.com"
"Search Page"="http://www.microsoft.com/isapi/redir.dll?prd=ie&ar=iesearch"
"#;

/// The machine's start and search pages, which GoHome and GoSearch go to
/// when the user has none: the values that
/// `fixtures/probe-webbrowser/fail-win98se-86box.txt` lists for this key
/// in 8f and 8g, whose lengths and hashes these addresses match. The
/// start page is a template whose `{SUB_*}` parts the control fills in
/// (shdocvw/mod.rs, `fill_page_template`).
const IE_MACHINE_PAGES_SEED: &str = r#"REGEDIT4

[HKEY_LOCAL_MACHINE\Software\Microsoft\Internet Explorer\Main]
"Start Page"="http://www.microsoft.com/isapi/redir.dll?prd={SUB_PRD}&clcid={SUB_CLSID}&pver={SUB_PVER}&ar=home"
"Search Page"="http://www.microsoft.com/isapi/redir.dll?prd=ie&ar=iesearch"
"Default_Page_URL"="http://www.msn.com"
"Default_Search_URL"="http://www.microsoft.com/isapi/redir.dll?prd=ie&ar=iesearch"
"#;

/// The registrations of SHDOCVW.DLL's WebBrowser ActiveX control
/// (shdocvw/mod.rs), as Windows 98 SE ships it with Internet Explorer 5:
/// the keys and values that
/// `fixtures/probe-webbrowser/props-win98se-86box.txt` lists (test 14).
const SHDOCVW_SEED: &str = r#"REGEDIT4

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}]
@="Microsoft Web Browser"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\Control]
@=""

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\InProcServer32]
@="C:\\WINDOWS\\SYSTEM\\SHDOCVW.DLL"
"ThreadingModel"="Apartment"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\MiscStatus]
@="0"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\MiscStatus\1]
@="131473"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\ProgID]
@="Shell.Explorer.2"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\ToolboxBitmap32]
@="C:\\WINDOWS\\SYSTEM\\SHDOCVW.DLL, 257"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\TypeLib]
@="{EAB22AC0-30C1-11CF-A7EB-0000C05BAE0B}"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\Version]
@="1.1"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{8856F961-340A-11D0-A96B-00C04FD705A2}\VersionIndependentProgID]
@="Shell.Explorer"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}]
@="Microsoft Web Browser Version 1"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\InProcServer32]
@="C:\\WINDOWS\\SYSTEM\\SHDOCVW.DLL"
"ThreadingModel"="Apartment"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\MiscStatus]
@="0"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\MiscStatus\1]
@="131473"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\ProgID]
@="Shell.Explorer.1"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\ToolboxBitmap32]
@="C:\\WINDOWS\\SYSTEM\\SHDOCVW.DLL, 257"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\TypeLib]
@="{EAB22AC0-30C1-11CF-A7EB-0000C05BAE0B}"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\Version]
@="1.1"

[HKEY_LOCAL_MACHINE\Software\Classes\CLSID\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\VersionIndependentProgID]
@="Shell.Explorer"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer]
@="Microsoft Web Browser"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer\CLSID]
@="{8856F961-340A-11D0-A96B-00C04FD705A2}"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer\CurVer]
@="Shell.Explorer.2"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer.1]
@="Microsoft Web Browser"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer.1\CLSID]
@="{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer.2]
@="Microsoft Web Browser"

[HKEY_LOCAL_MACHINE\Software\Classes\Shell.Explorer.2\CLSID]
@="{8856F961-340A-11D0-A96B-00C04FD705A2}"
"#;

/// The App Paths key of Internet Explorer's program (iexplore.rs), with
/// the values and in the order Windows 98 SE has them
/// (`fixtures/probe-iexplore-exe`). Setups find the browser through it.
const IEXPLORE_SEED: &str = r#"REGEDIT4

[HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\App Paths\IEXPLORE.EXE]
@="C:\\PROGRA~1\\INTERN~1\\iexplore.exe"
"Path"="C:\\PROGRA~1\\INTERN~1;"
"#;

/// Internet Explorer's key, where programs read `Version` to find out
/// whether Internet Explorer 4 or later is installed: Das Geheimnis der
/// Ringe's quiz doesn't start without it (#4193).
const INTERNET_EXPLORER: &str = "Software\\Microsoft\\Internet Explorer";

/// The processor's key, which `Registry::describe_processor` fills in.
const PROCESSOR: &str = "Hardware\\Description\\System\\CentralProcessor\\0";

/// A value of Internet Explorer's key: its name, type and data.
type IeValue = (&'static str, u32, &'static [u8]);

/// The values of Internet Explorer's key on a fresh English Windows 95
/// OSR2.5, from the Internet Explorer 4 it installs (4.72.2106.8), in the
/// order RegEnumValue gives them there (fixtures/probe-ie-version, in
/// 86Box; other languages: #4335).
/// `ProductID` is Internet Explorer's own product id, in the form of the
/// `ProductId` of Windows (`#####-OEM-#######-#####`) but not the same
/// one; the probe logs its digits as `#`, and its digits here are made up
/// as the seed's `ProductId`'s are. The built-in Windows 95 tells programs
/// it is the first release (4.00.950) and gets OSR2.5's key all the same,
/// as no probe ran on a first release with Internet Explorer 4 (#4332).
/// It has none of the DLLs that Internet Explorer 4 brings there
/// (SHLWAPI, WININET, MSXML, SHDOCVW, URLMON and MSHTML, in the probe's
/// log; `loader::from_windows_98`), with the key or without it: a program
/// that loads one there needs `windows_version=98`.
const INTERNET_EXPLORER_95: &[IeValue] = &[
    ("Build", REG_SZ, b"42106.8\0"),
    ("", REG_SZ, b"\0"),
    ("IVer", REG_SZ, b"103\0"),
    ("ProductID", REG_SZ, b"12345-OEM-0067890-12345\0"),
    ("Version", REG_SZ, b"4.72.2106.8\0"),
    ("IntegratedBrowser", REG_DWORD, &[1, 0, 0, 0]),
    ("MkEnabled", REG_SZ, b"Yes\0"),
];

/// The values of Internet Explorer's key on a fresh English Windows 98
/// SE, from its Internet Explorer 5, in the order RegEnumValue gives
/// them there (fixtures/probe-ie-version, in 86Box; other languages:
/// #4335). The built-in Windows 98 has them too, as it has Windows 98
/// SE's Internet Explorer 5 DLLs (SHLWAPI, WININET, SHFOLDER and MSXML,
/// verdll.rs). No probe ran on the first edition, so its values rest on
/// no evidence yet (#4333).
const INTERNET_EXPLORER_98: &[IeValue] = &[
    ("ChannelLocale", REG_SZ, b"0000\0"),
    ("Build", REG_SZ, b"52614.3500\0"),
    ("Version", REG_SZ, b"5.00.2614.3500\0"),
    ("", REG_SZ, b"\0"),
    ("IntegratedBrowser", REG_DWORD, &[1, 0, 0, 0]),
    ("MkEnabled", REG_SZ, b"Yes\0"),
];

/// A named value. The default value of a key has the empty name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Value {
    pub name: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

impl Value {
    /// The string the data holds, up to its first zero.
    pub fn text(&self) -> String {
        let end = self.data.iter().position(|&b| b == 0);
        crate::dosstr::from_bytes(&self.data[..end.unwrap_or(self.data.len())])
    }
}

#[derive(Clone, Debug, Default)]
pub struct Key {
    pub name: String,
    parent: u32,
    pub children: Vec<u32>,
    pub values: Vec<Value>,
}

/// An open key: None once the key is deleted.
#[derive(Clone, Debug, Default)]
pub struct Handle {
    key: Option<u32>,
    /// The id of the process it belongs to.
    process: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Registry {
    /// Whether the keys are there: the registry is read when a program
    /// first uses it.
    loaded: bool,
    /// The keys, by their ids; the trees' roots first.
    keys: Vec<Option<Key>>,
    handles: Vec<Option<Handle>>,
    /// Whether something changed since it was last saved.
    dirty: bool,
    /// Whether the registry was read from its file or saved to it, with
    /// no failed save since. Otherwise the file may have other data than
    /// the registry, so a value set to what it holds counts as a change.
    /// Save states leave this out, and it is false once one is loaded
    /// (`Win32::reset` clears it): the file may have been written since
    /// the state was saved.
    file_current: bool,
    /// Whether `save` failed, with no value set, nothing else changed and
    /// no `change_and_save` since. Closing a key doesn't try again then,
    /// or each close would while the file can't be written. Save states
    /// leave this out too: a loaded state's next close tries once more.
    save_failed: bool,
    /// The printer setting last reflected in the registry. A restored
    /// registry takes its printer setting from the running machine.
    printer_present: Option<bool>,
}

/// What a handle names, or the error a function returns for it.
pub enum Open {
    Key(u32),
    Error(u32),
}

const ERROR_BADKEY: u32 = 1010;
const ERROR_KEY_DELETED: u32 = 1018;

impl Registry {
    /// The three trees, empty.
    fn empty() -> Registry {
        let root = |name: &str| {
            Some(Key {
                name: name.to_string(),
                parent: NO_PARENT,
                ..Key::default()
            })
        };
        Registry {
            loaded: true,
            keys: ROOTS.iter().map(|n| root(n)).collect(),
            ..Registry::default()
        }
    }

    /// The registry of a fresh installation of `version`, with `text` (a
    /// .reg file) put over it, and the version's values over that.
    pub fn seeded(text: Option<&str>, version: super::version::WindowsVersion) -> Registry {
        let mut registry = Registry::empty();
        // The version's extension keys come first, so that RegEnumKeyEx
        // gives them in its order, .txt and .hlp among them.
        registry.import(if version.is_98() {
            CLASSES_98_SEED
        } else {
            CLASSES_95_SEED
        });
        registry.import(DOCUMENT_TYPES);
        registry.import(SEED);
        if version.is_98() {
            registry.import(MSXML_SEED);
            registry.import(SHDOCVW_SEED);
            registry.import(IE_MACHINE_PAGES_SEED);
            if text.is_none() {
                registry.import(IE_PAGES_SEED);
            }
            registry.import(IEXPLORE_SEED);
        }
        if super::directx_files::has_nat_helpers(version) {
            super::dpnet::nathelp::seed(&mut registry);
        }
        // DirectInput's classes, which DllUnregisterServer can delete:
        // a saved registry keeps them or their absence.
        if text.is_none() {
            super::dinput::seed(&mut registry, version);
        }
        if let Some(text) = text {
            registry.import(text);
        }
        registry.import(&super::version::registry_values(version));
        registry.follow_internet_explorer(version);
        registry.read_or_saved();
        registry
    }

    /// Give Internet Explorer's key the values of `version`'s Internet
    /// Explorer (INTERNET_EXPLORER_95 and _98), over the registry file, as
    /// the version values follow the setting. A key without `Version`,
    /// `IVer` and `Build`, as in a file saved before the key was seeded,
    /// gets the values it lacks in the probe's order, before those a
    /// program wrote there. A key that holds all of the other version's
    /// values and none of the names that only this version's values have,
    /// as a file saved under the other setting does, gets this version's
    /// in their place, in that order, and keeps the values it has besides.
    /// Any other key is a program's doing and stays as it is. A program
    /// that leaves the key in one of the first two forms finds it changed
    /// at the next start, as nothing in the file tells its key from a
    /// seeded one: one that deletes the key, or each of `Version`, `IVer`
    /// and `Build`, gets the seed back, and one that leaves all of the
    /// other version's values and none of the names only this version's
    /// have gets this version's (#4334).
    fn follow_internet_explorer(&mut self, version: super::version::WindowsVersion) {
        let (own, other) = if version.is_98() {
            (INTERNET_EXPLORER_98, INTERNET_EXPLORER_95)
        } else {
            (INTERNET_EXPLORER_95, INTERNET_EXPLORER_98)
        };
        let key = self.create(LOCAL_MACHINE, INTERNET_EXPLORER).0;
        let values = &self.key(key).values;
        let named = |table: &[IeValue], v: &Value| {
            table.iter().any(|(n, ..)| v.name.eq_ignore_ascii_case(n))
        };
        let holds = |&(name, kind, data): &IeValue| {
            values
                .iter()
                .any(|v| v.name.eq_ignore_ascii_case(name) && v.kind == kind && v.data == data)
        };
        let saved_under_other =
            other.iter().all(holds) && values.iter().all(|v| named(other, v) || !named(own, v));
        let unseeded = !values.iter().any(|v| {
            ["Version", "IVer", "Build"]
                .iter()
                .any(|n| v.name.eq_ignore_ascii_case(n))
        });
        if !unseeded && !saved_under_other {
            return;
        }
        // Either check leaves out the values of `own` the key has, so no
        // name comes twice in the key.
        let besides: Vec<Value> = values
            .iter()
            .filter(|v| if unseeded { true } else { !named(other, v) })
            .cloned()
            .collect();
        let lacks = |name: &str| !besides.iter().any(|v| v.name.eq_ignore_ascii_case(name));
        let mut values: Vec<Value> = own
            .iter()
            .filter(|(name, ..)| lacks(name))
            .map(|&(name, kind, data)| Value {
                name: name.to_string(),
                kind,
                data: data.to_vec(),
            })
            .collect();
        values.extend(besides);
        self.key_mut(key).values = values;
        self.changed();
    }

    /// The processor's key, as a start of Windows 98 SE leaves it
    /// (`fixtures/probe-hardware-key`, in 86Box). On a processor with
    /// CPUID it writes `VendorIdentifier`, CPUID's vendor, over what is
    /// there, and keeps `Identifier` and the values it doesn't know. On a
    /// 486 without CPUID it doesn't make the key, and one that is there
    /// keeps the vendor it has. A 386, which has no CPUID either, is taken
    /// to be the same.
    ///
    /// Two values that an installed system can have are left out.
    /// `Identifier`, the processor's name, comes from System Properties as
    /// it opens, which the built-in Windows doesn't have. `Update Status`
    /// comes with the second start, and no probe has shown what decides
    /// its value: 7 in the Pentium II runs, 1 in the 486DX2 runs. There is
    /// no `~MHz`.
    ///
    /// Impossible Creatures' ICConfig.exe looks for `~MHz` here. It
    /// doesn't check that the key opened, and without the key it asks
    /// RegEnumValueA for the next value of a null key forever (#5062).
    fn describe_processor(&mut self, model: crate::cpu::CpuModel) {
        if model < crate::cpu::CpuModel::Pentium {
            return;
        }
        let vendor = if model.is_amd() {
            "AuthenticAMD"
        } else {
            "GenuineIntel"
        };
        let key = self.create(LOCAL_MACHINE, PROCESSOR).0;
        self.keep_text(key, "VendorIdentifier", vendor);
    }

    /// The printer registrations under HKCC and HKLM, as Windows 98 SE
    /// has them for its default printer (the probe in
    /// tests/win32/data/win98-printer-name.c). Windows 98 SE keeps the
    /// printer list and its `Default` value even with no printer
    /// installed. Values that already hold what they should aren't set
    /// again, so a registry restored from a state doesn't count as
    /// changed and isn't written to the file for this.
    fn sync_printer(&mut self, present: bool) {
        use super::gdi32::print::{DEVICE, DRIVER};

        if self.printer_present == Some(present) {
            return;
        }
        self.printer_present = Some(present);
        const PRINTERS: &str = r"SYSTEM\CurrentControlSet\Control\Print\Printers";
        let current_config = self.predefined(HKEY_CURRENT_CONFIG).unwrap();
        let (printers, _) = self.create(current_config, PRINTERS);
        let guest_default = self.value(printers, "Default").map(Value::text);
        if guest_default
            .as_deref()
            .is_none_or(|name| name.is_empty() || name.eq_ignore_ascii_case(DEVICE))
        {
            let name = if present { DEVICE } else { "" };
            self.keep_text(printers, "Default", name);
        }

        let machine_path = format!(r"{PRINTERS}\{DEVICE}");
        if present {
            self.create(printers, DEVICE);
            let (driver, _) = self.create(LOCAL_MACHINE, &machine_path);
            self.keep_text(driver, "Printer Driver", DRIVER);
        } else {
            if let Some(key) = self.child(printers, DEVICE) {
                self.delete(key);
            }
            if let Some(key) = self.find(LOCAL_MACHINE, &machine_path) {
                self.delete(key);
            }
        }
    }

    /// Set the string value `name` of `key` to `text`, unless it holds
    /// that already: unlike `set_value`, that is no change even when the
    /// file may have other data.
    fn keep_text(&mut self, key: u32, name: &str, text: &str) {
        let data = format!("{text}\0").into_bytes();
        if self
            .value(key, name)
            .is_some_and(|value| value.kind == REG_SZ && value.data == data)
        {
            return;
        }
        self.set_value(key, name, REG_SZ, data);
    }

    /// Something changed, so the next close of a key saves.
    fn changed(&mut self) {
        self.dirty = true;
        self.save_failed = false;
    }

    /// The registry was read from its file or saved to it, so there is
    /// nothing to save.
    fn read_or_saved(&mut self) {
        self.dirty = false;
        self.file_current = true;
        self.save_failed = false;
    }

    /// Whether `key` is `ancestor` or one of its subkeys, at any depth.
    pub fn is_within(&self, key: u32, ancestor: u32) -> bool {
        let mut at = key;
        while at != NO_PARENT {
            if at == ancestor {
                return true;
            }
            at = self.key(at).parent;
        }
        false
    }

    pub fn key(&self, id: u32) -> &Key {
        self.keys[id as usize].as_ref().expect("a key")
    }

    fn key_mut(&mut self, id: u32) -> &mut Key {
        self.keys[id as usize].as_mut().expect("a key")
    }

    /// The subkey `name` of `key`.
    pub fn child(&self, key: u32, name: &str) -> Option<u32> {
        self.key(key)
            .children
            .iter()
            .copied()
            .find(|&c| self.key(c).name.eq_ignore_ascii_case(name))
    }

    /// The key at `path` under `key`, its names separated by backslashes.
    pub fn find(&self, key: u32, path: &str) -> Option<u32> {
        path.split('\\')
            .filter(|n| !n.is_empty())
            .try_fold(key, |k, name| self.child(k, name))
    }

    /// The key at `path` under `key`, made with the keys on the way to
    /// it where they aren't there; and whether it was made.
    pub fn create(&mut self, key: u32, path: &str) -> (u32, bool) {
        let mut key = key;
        let mut created = false;
        for name in path.split('\\').filter(|n| !n.is_empty()) {
            key = match self.child(key, name) {
                Some(child) => child,
                None => {
                    created = true;
                    self.add_key(key, name)
                }
            };
        }
        if created {
            self.changed();
        }
        (key, created)
    }

    fn add_key(&mut self, parent: u32, name: &str) -> u32 {
        let key = Key {
            name: name.to_string(),
            parent,
            ..Key::default()
        };
        let id = match self.keys.iter().position(Option::is_none) {
            Some(i) => {
                self.keys[i] = Some(key);
                i as u32
            }
            None => {
                self.keys.push(Some(key));
                self.keys.len() as u32 - 1
            }
        };
        self.key_mut(parent).children.push(id);
        id
    }

    /// Whether `key` has neither values nor subkeys.
    pub fn is_empty(&self, key: u32) -> bool {
        let k = self.key(key);
        k.values.is_empty() && k.children.is_empty()
    }

    /// The numbers of values and of subkeys of `key`.
    pub fn counts(&self, key: u32) -> (u32, u32) {
        let k = self.key(key);
        (k.values.len() as u32, k.children.len() as u32)
    }

    /// Whether `key` is a tree's root.
    pub fn is_root(&self, key: u32) -> bool {
        self.key(key).parent == NO_PARENT
    }

    /// Delete `key` with its subkeys, as Windows 95 does; the handles of
    /// them name a deleted key from now on.
    pub fn delete(&mut self, key: u32) {
        let parent = self.key(key).parent;
        if parent != NO_PARENT {
            self.key_mut(parent).children.retain(|&c| c != key);
        }
        let mut doomed = vec![key];
        let mut i = 0;
        while i < doomed.len() {
            doomed.extend(self.key(doomed[i]).children.iter().copied());
            i += 1;
        }
        for &id in &doomed {
            self.keys[id as usize] = None;
        }
        for handle in self.handles.iter_mut().flatten() {
            if handle.key.is_some_and(|k| doomed.contains(&k)) {
                handle.key = None;
            }
        }
        self.changed();
    }

    /// Whether `key` is a Shell Folders key under Explorer (the user's,
    /// or the one under HKEY_LOCAL_MACHINE for the folders all users
    /// share), whose values are the paths of the special folders
    /// (shell32/folders.rs).
    pub fn is_shell_folders(&self, key: u32) -> bool {
        let k = self.key(key);
        k.name.eq_ignore_ascii_case("Shell Folders")
            && k.parent != NO_PARENT
            && self.key(k.parent).name.eq_ignore_ascii_case("Explorer")
    }

    /// The value `name` of `key`.
    pub fn value(&self, key: u32, name: &str) -> Option<&Value> {
        self.key(key)
            .values
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
    }

    /// Set the value `name` of `key`, where it is if it is there already.
    /// Set to the type and data it has, that is no change, unless the
    /// file may have others (`file_current`).
    pub fn set_value(&mut self, key: u32, name: &str, kind: u32, data: Vec<u8>) {
        let file_current = self.file_current;
        let values = &mut self.key_mut(key).values;
        match values
            .iter_mut()
            .find(|v| v.name.eq_ignore_ascii_case(name))
        {
            Some(value) if file_current && value.kind == kind && value.data == data => return,
            Some(value) => {
                value.kind = kind;
                value.data = data;
            }
            None => values.push(Value {
                name: name.to_string(),
                kind,
                data,
            }),
        }
        self.changed();
    }

    /// Delete the value `name` of `key`: false if there is none.
    pub fn delete_value(&mut self, key: u32, name: &str) -> bool {
        let values = &mut self.key_mut(key).values;
        let before = values.len();
        values.retain(|v| !v.name.eq_ignore_ascii_case(name));
        let deleted = values.len() < before;
        if deleted {
            self.changed();
        }
        deleted
    }

    /// The key a predefined key's handle names, if `hkey` is one Windows
    /// 95 has. Made if it isn't there.
    fn predefined(&mut self, hkey: u32) -> Option<u32> {
        let (root, path) = match hkey {
            HKEY_CLASSES_ROOT => (LOCAL_MACHINE, "Software\\Classes"),
            HKEY_CURRENT_USER => (USERS, ".Default"),
            HKEY_LOCAL_MACHINE => (LOCAL_MACHINE, ""),
            HKEY_USERS => (USERS, ""),
            HKEY_CURRENT_CONFIG => (LOCAL_MACHINE, "Config\\0001"),
            HKEY_DYN_DATA => (DYN_DATA, ""),
            _ => return None,
        };
        Some(match self.find(root, path) {
            Some(key) => key,
            None => self.create(root, path).0,
        })
    }

    /// The key the handle `hkey` of the process `process` names: a
    /// predefined key or one the process opened. A handle that names
    /// neither gives ERROR_BADKEY, as RegOpenKeyExA, RegQueryValueExA and
    /// RegCloseKey give for 1234h on Windows 98 SE
    /// (`fixtures/probe-shgetvalue`).
    pub fn open(&mut self, hkey: u32, process: u32) -> Open {
        if hkey == 0 {
            return Open::Error(ERROR_BADKEY);
        }
        if let Some(key) = self.predefined(hkey) {
            return Open::Key(key);
        }
        match self.handle(hkey, process) {
            Some(Handle { key: Some(key), .. }) => Open::Key(*key),
            Some(Handle { key: None, .. }) => Open::Error(ERROR_KEY_DELETED),
            None => Open::Error(ERROR_BADKEY),
        }
    }

    fn handle(&self, hkey: u32, process: u32) -> Option<&Handle> {
        if hkey < FIRST_HANDLE || !hkey.is_multiple_of(4) {
            return None;
        }
        let handle = self.handles.get(((hkey - FIRST_HANDLE) / 4) as usize)?;
        handle.as_ref().filter(|h| h.process == process)
    }

    /// A new handle of `key` for the process `process`.
    pub fn new_handle(&mut self, key: u32, process: u32) -> u32 {
        let handle = Some(Handle {
            key: Some(key),
            process,
        });
        let i = match self.handles.iter().position(Option::is_none) {
            Some(i) => {
                self.handles[i] = handle;
                i
            }
            None => {
                self.handles.push(handle);
                self.handles.len() - 1
            }
        };
        FIRST_HANDLE + i as u32 * 4
    }

    /// Close the handle `hkey` of the process `process`: false if it has
    /// no such handle.
    pub fn close(&mut self, hkey: u32, process: u32) -> bool {
        if self.handle(hkey, process).is_none() {
            return false;
        }
        self.handles[((hkey - FIRST_HANDLE) / 4) as usize] = None;
        true
    }

    /// The process `process` ended: its handles close.
    fn close_process(&mut self, process: u32) {
        for slot in &mut self.handles {
            if slot.as_ref().is_some_and(|h| h.process == process) {
                *slot = None;
            }
        }
    }

    /// The root key a .reg file's name of a tree names, and the path in it.
    fn tree(name: &str) -> Option<(u32, &'static str)> {
        Registry::tree_named(name).map(|(root, path, _)| (root, path))
    }

    /// The root key a .reg file's name of a tree names, the path in it,
    /// and the tree's full name, which REGEDIT writes.
    fn tree_named(name: &str) -> Option<(u32, &'static str, &'static str)> {
        let upper = name.to_ascii_uppercase();
        Some(match upper.as_str() {
            "HKEY_LOCAL_MACHINE" | "HKLM" => (LOCAL_MACHINE, "", "HKEY_LOCAL_MACHINE"),
            "HKEY_USERS" | "HKU" => (USERS, "", "HKEY_USERS"),
            "HKEY_DYN_DATA" => (DYN_DATA, "", "HKEY_DYN_DATA"),
            "HKEY_CLASSES_ROOT" | "HKCR" => {
                (LOCAL_MACHINE, "Software\\Classes", "HKEY_CLASSES_ROOT")
            }
            "HKEY_CURRENT_USER" | "HKCU" => (USERS, ".Default", "HKEY_CURRENT_USER"),
            "HKEY_CURRENT_CONFIG" | "HKCC" => {
                (LOCAL_MACHINE, "Config\\0001", "HKEY_CURRENT_CONFIG")
            }
            _ => return None,
        })
    }

    /// Put the keys and values of `text`, a registration file of
    /// Windows 3.1's REGEDIT, into the registry. After its first line,
    /// `REGEDIT`, each line is a key and the string its default value
    /// gets: `HKEY_CLASSES_ROOT\mplayer\shell\open\command = mplayer.exe
    /// /play /close %1`. A line without `=` makes the key alone. Windows
    /// 3.1's registration database is HKEY_CLASSES_ROOT alone, so a line
    /// that starts with another tree is left out, as are those that name
    /// no key (comments).
    pub fn import_win31(&mut self, text: &str) {
        for line in text.lines().skip(1) {
            let line = line.trim_start();
            let (path, value) = match line.split_once('=') {
                Some((path, value)) => {
                    let value = value.trim_end_matches(['\r', '\n']);
                    let value = value.strip_prefix(' ').unwrap_or(value);
                    (path.trim_end(), Some(value))
                }
                None => (line.trim_end(), None),
            };
            let (tree, rest) = path.split_once('\\').unwrap_or((path, ""));
            if !tree.eq_ignore_ascii_case("HKEY_CLASSES_ROOT") {
                continue;
            }
            let Some((root, base)) = Registry::tree(tree) else {
                continue;
            };
            let base = self.create(root, base).0;
            let key = self.create(base, rest).0;
            if let Some(value) = value {
                let mut data = crate::dosstr::to_bytes(value);
                data.push(0);
                self.set_value(key, "", REG_SZ, data);
            }
        }
    }

    /// Put the keys and values of `text`, a .reg file (REGEDIT4, or
    /// REGEDIT5's ANSI form), into the registry. `[-key]` deletes a key
    /// and `"name"=-` a value. Lines it doesn't understand are left out.
    pub fn import(&mut self, text: &str) {
        let mut current = None;
        for line in logical_lines(text) {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                let path = rest.strip_suffix(']').unwrap_or(rest);
                let (delete, path) = match path.strip_prefix('-') {
                    Some(path) => (true, path),
                    None => (false, path),
                };
                let (tree, rest) = path.split_once('\\').unwrap_or((path, ""));
                current = None;
                let Some((root, base)) = Registry::tree(tree) else {
                    continue;
                };
                if delete {
                    let found = self.find(root, base).and_then(|k| self.find(k, rest));
                    if let Some(key) = found.filter(|&k| !self.is_root(k)) {
                        self.delete(key);
                    }
                } else {
                    let base = self.create(root, base).0;
                    current = Some(self.create(base, rest).0);
                }
                continue;
            }
            let Some(key) = current else {
                continue;
            };
            let (name, rest) = match line.strip_prefix('@') {
                Some(rest) => (String::new(), rest),
                None => match quoted(line) {
                    Some(parsed) => parsed,
                    None => continue,
                },
            };
            let Some(data) = rest.trim_start().strip_prefix('=') else {
                continue;
            };
            match parse_data(data.trim()) {
                Some(Some((kind, data))) => self.set_value(key, &name, kind, data),
                Some(None) => {
                    self.delete_value(key, &name);
                }
                None => {}
            }
        }
    }

    /// The registry as a REGEDIT4 file: HKEY_LOCAL_MACHINE's and
    /// HKEY_USERS's keys, each with its values.
    pub fn export(&self) -> String {
        let mut out = String::from("REGEDIT4\r\n");
        for root in [LOCAL_MACHINE, USERS] {
            self.export_keys(&mut out, root, ROOTS[root as usize].to_string());
        }
        out
    }

    /// The key at `path` (`HKEY_CLASSES_ROOT\mplayer`, its tree first)
    /// and its subkeys as a REGEDIT4 file, as Windows 95's REGEDIT
    /// exports a branch: the tree by its full name, the keys by the names
    /// they were made with. None if the key isn't there.
    pub fn export_branch(&self, path: &str) -> Option<String> {
        let path = path.trim_matches('\\');
        let (tree, rest) = path.split_once('\\').unwrap_or((path, ""));
        let (root, base, tree_name) = Registry::tree_named(tree)?;
        let mut name = tree_name.to_string();
        let mut key = self.find(root, base)?;
        for part in rest.split('\\').filter(|n| !n.is_empty()) {
            key = self.child(key, part)?;
            name.push('\\');
            name.push_str(&self.key(key).name);
        }
        let mut out = String::from("REGEDIT4\r\n");
        self.export_keys(&mut out, key, name);
        Some(out)
    }

    /// Write `key` and its subkeys to `out`, each with its values, `key`
    /// named `path`. A tree's root has no line of its own.
    fn export_keys(&self, out: &mut String, key: u32, path: String) {
        let mut stack = vec![(key, path)];
        while let Some((id, path)) = stack.pop() {
            let k = self.key(id);
            if !self.is_root(id) {
                out.push_str(&format!("\r\n[{}]\r\n", path));
                for value in &k.values {
                    out.push_str(&export_value(value));
                }
            }
            for &child in k.children.iter().rev() {
                stack.push((child, format!("{}\\{}", path, self.key(child).name)));
            }
        }
    }
}

/// The kinds of registration file REGEDIT imports, which their first
/// line tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    /// Windows 95's, `REGEDIT4`.
    Regedit4,
    /// Windows 3.1's, `REGEDIT`.
    Win31,
}

/// The kind of registration file `text` is, by its first line, or None
/// if it is none that Windows 95's REGEDIT imports.
pub fn script_kind(text: &str) -> Option<Script> {
    let first = text.lines().next()?.trim();
    if first.eq_ignore_ascii_case("REGEDIT4") {
        Some(Script::Regedit4)
    } else if first.eq_ignore_ascii_case("REGEDIT") {
        Some(Script::Win31)
    } else {
        None
    }
}

/// The lines of a .reg file, a line that ends with a backslash joined
/// with the next, as REGEDIT wraps long hex values.
fn logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut joined = String::new();
    for line in text.lines() {
        let line = line.trim_end();
        let part = if joined.is_empty() {
            line
        } else {
            line.trim_start()
        };
        match part.strip_suffix('\\') {
            Some(start) => joined.push_str(start),
            None => {
                joined.push_str(part);
                lines.push(std::mem::take(&mut joined));
            }
        }
    }
    if !joined.is_empty() {
        lines.push(joined);
    }
    lines
}

/// The quoted string `text` starts with, its `\\` and `\"` undone, and
/// what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let rest = text.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &rest[i + 1..])),
            '\\' => out.push(chars.next()?.1),
            c => out.push(c),
        }
    }
    None
}

/// A value's data as a .reg file has it: Some(None) to delete the value,
/// None if it isn't understood.
fn parse_data(text: &str) -> Option<Option<(u32, Vec<u8>)>> {
    if text == "-" {
        return Some(None);
    }
    if text.starts_with('"') {
        let (s, _) = quoted(text)?;
        let mut data = crate::dosstr::to_bytes(&s);
        data.push(0);
        return Some(Some((REG_SZ, data)));
    }
    let lower = text.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix("dword:") {
        let value = u32::from_str_radix(digits.trim(), 16).ok()?;
        return Some(Some((REG_DWORD, value.to_le_bytes().to_vec())));
    }
    let (kind, bytes) = if let Some(bytes) = lower.strip_prefix("hex:") {
        (REG_BINARY, bytes)
    } else {
        let rest = lower.strip_prefix("hex(")?;
        let (kind, bytes) = rest.split_once("):")?;
        (u32::from_str_radix(kind, 16).ok()?, bytes)
    };
    let data = bytes
        .split(',')
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(|b| u8::from_str_radix(b, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    Some(Some((kind, data)))
}

/// A value's line in a .reg file: a string in quotes when it is one
/// without zeros or line breaks in it, else hex bytes.
fn export_value(value: &Value) -> String {
    let escape = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let name = if value.name.is_empty() {
        "@".to_string()
    } else {
        format!("\"{}\"", escape(&value.name))
    };
    let text = match value.data.split_last() {
        Some((0, text)) if !text.iter().any(|b| matches!(b, 0 | b'\r' | b'\n')) => Some(text),
        _ => None,
    };
    let data = match (value.kind, text) {
        (REG_SZ, Some(text)) => format!("\"{}\"", escape(&crate::dosstr::from_bytes(text))),
        (REG_DWORD, _) if value.data.len() == 4 => {
            let dword = u32::from_le_bytes(value.data[..4].try_into().unwrap());
            format!("dword:{:08x}", dword)
        }
        (kind, _) => {
            let prefix = match kind {
                REG_BINARY => "hex:".to_string(),
                kind => format!("hex({:x}):", kind),
            };
            let mut line = format!("{}={}", name, prefix);
            let mut out = String::new();
            for (i, byte) in value.data.iter().enumerate() {
                let last = i + 1 == value.data.len();
                let part = format!("{:02x}{}", byte, if last { "" } else { "," });
                if line.len() + part.len() > 76 && !last {
                    out.push_str(&line);
                    out.push_str("\\\r\n");
                    line = "  ".to_string();
                }
                line.push_str(&part);
            }
            out.push_str(&line);
            out.push_str("\r\n");
            return out;
        }
    };
    format!("{}={}\r\n", name, data)
}

/// The text of the current user's value `name` in the key `path`, read
/// without changing anything: from the registry as programs left it when
/// it is loaded, or else from its file on C:. None where it isn't there.
pub fn user_text(cpu: &Cpu, path: &str, name: &str) -> Option<String> {
    let full = format!(".Default\\{}", path);
    let read = |registry: &Registry| {
        let key = registry.find(USERS, &full)?;
        let value = registry.value(key, name)?;
        (value.kind == REG_SZ).then(|| value.text())
    };
    if cpu.bus.win32.registry.loaded {
        return read(&cpu.bus.win32.registry);
    }
    let bytes = cpu.bus.disk.file_data(FILE)?.read().ok()?;
    read(&Registry::seeded(
        Some(&crate::dosstr::from_bytes(&bytes)),
        cpu.bus.win32.os,
    ))
}

/// `user_text` in the registry file `bytes` (a C:'s REGISTRY.REG that
/// isn't mounted).
pub fn user_text_in(bytes: &[u8], cpu: &Cpu, path: &str, name: &str) -> Option<String> {
    let registry = Registry::seeded(Some(&crate::dosstr::from_bytes(bytes)), cpu.bus.win32.os);
    let key = registry.find(USERS, &format!(".Default\\{}", path))?;
    let value = registry.value(key, name)?;
    (value.kind == REG_SZ).then(|| value.text())
}

/// The registry, read when a program first uses it.
pub fn get(cpu: &mut Cpu) -> &mut Registry {
    let printer_present = cpu.bus.windows_printer();
    if !cpu.bus.win32.registry.loaded {
        let file = cpu.bus.disk.file_data(FILE).and_then(|f| f.read().ok());
        let text = file.map(|bytes| crate::dosstr::from_bytes(&bytes));
        let version = cpu.bus.win32.os;
        // The CD-ROM drive ASPI shows, and where it is on the IDE
        // channels: from the secondary master on without MOUNT's -ide.
        let cd = super::wnaspi32::cd_drive(cpu).map(|(drive, _)| {
            let slot = cpu.bus.disk.ide_slot(drive);
            (drive, slot.unwrap_or(crate::ide::IdeSlot::CD_ORDER[0]))
        });
        let mut registry = Registry::seeded(text.as_deref(), version);
        registry.import(&devices(cd));
        let identity = super::identity::of(cpu);
        let memory = super::screen::memory_size(cpu);
        // The Vérité and the mach64 have their keys under Enum\PCI,
        // though DirectDraw gives none of their IDs.
        let pci = identity.pci.map(|p| p.registers()).or(cpu.bus.display_pci_ids());
        let display = (identity.description, identity.manufacturer);
        registry.import(&cards(display, pci, memory));
        registry.import(&super::nls::registry_values(cpu.bus.win32.os_locale));
        registry.import(&super::version::display_registry_values(&cpu.bus.win32));
        if version.is_98() {
            registry.describe_processor(cpu.model);
        }
        registry.sync_printer(printer_present);
        registry.read_or_saved();
        cpu.bus.win32.registry = registry;
    } else {
        cpu.bus.win32.registry.sync_printer(printer_present);
    }
    &mut cpu.bus.win32.registry
}

/// The device keys of the CD-ROM drive `cd` (its DOS drive and its IDE
/// slot), the one WNASPI32 shows, as Windows 98 SE has them for an ATAPI
/// drive on an IDE channel: the drive's key under HKLM\Enum\SCSI, named
/// after its INQUIRY data; its channel's controller under
/// HKLM\Enum\BIOS\*PNP0600; and their device nodes in
/// HKEY_DYN_DATA\Config Manager\Enum, which name those keys.
///
/// Copy protections find the drive letter of an ASPI target this way.
/// SafeDisc 2 goes through Config Manager's nodes to the CDROM-class keys,
/// reads their SCSITargetID, SCSILUN and CurrentDriveLetterAssignment, and
/// the DeviceDesc of the controller the instance name points to; with no
/// such key it finds no CD-ROM drive ("Missing CD-ROM").
///
/// The values are those Windows 98 SE made for rust-dos's drive on the
/// secondary master. ESDI_506 names a drive's instance after its
/// controller's (0F for the primary channel, 10 for the secondary), its
/// target (0 master, 1 slave) and its LUN. Windows remakes these keys at
/// each start, so they are made each time the registry is read.
///
/// The keys under HKLM\Enum go into the registry file with the rest, so
/// the drive's keys from an earlier run are deleted first: a drive that
/// moved to the other channel, or is gone, leaves no second CDROM-class
/// key with a stale drive letter behind. Without a CD-ROM drive that
/// deletion is all there is.
fn devices(cd: Option<(u8, crate::ide::IdeSlot)>) -> String {
    use crate::ide::ChannelId;
    use crate::ide::atapi::{INQUIRY_PRODUCT, INQUIRY_REVISION, INQUIRY_VENDOR};
    // The SCSI hardware id: vendor (8) and product (16), spaces as
    // underscores, and the revision's first character.
    let id: String = format!("{INQUIRY_VENDOR:<8.8}{INQUIRY_PRODUCT:<16.16}")
        .replace(' ', "_")
        + &INQUIRY_REVISION[..1];
    let stale = format!("REGEDIT4\n\n[-HKEY_LOCAL_MACHINE\\Enum\\SCSI\\{id}]\n");
    let Some((drive, slot)) = cd else {
        return stale;
    };
    let (controller, hdc) = match slot.channel {
        ChannelId::Primary => ("0F", "0000"),
        ChannelId::Secondary => ("10", "0001"),
    };
    let target = u8::from(slot.slave);
    let instance = format!("BIOS&*PNP0600&{controller}{target}0");
    let letter = (b'A' + drive) as char;
    let master = u8::from(!slot.slave);
    format!(
        r#"{stale}
[HKEY_LOCAL_MACHINE\Enum\BIOS\*PNP0600\{controller}]
"Capabilities"=hex:14,00,00,00
"HardwareID"="BIOS\\*PNP0600,*PNP0600"
"ClassGUID"="{{4d36e96a-e325-11ce-bfc1-08002be10318}}"
"Class"="hdc"
"Driver"="hdc\\{hdc}"
"Mfg"="(Standard hard disk drivers)"
"DeviceDesc"="Standard IDE/ESDI Hard Disk Controller"
"ConfigFlags"=hex:00,00,00,00

[HKEY_LOCAL_MACHINE\Enum\SCSI\{id}\{instance}]
"Capabilities"=hex:14,00,00,00
"AutoInsertNotification"=hex:01
"SCSITargetID"="{target}"
"SCSILUN"="0"
"RevisionLevel"="{INQUIRY_REVISION:<4.4}"
"ProductId"="{INQUIRY_PRODUCT:<16.16}"
"Manufacturer"="{INQUIRY_VENDOR}"
"DeviceType"=hex:05
"Removable"=hex:01
"CurrentDriveLetterAssignment"="{letter}"
"IDEMaster"=hex:{master:02x}
"HardwareID"="{id},GenCD,SCSI\\{id}"
"Class"="CDROM"
"ClassGUID"="{{4d36e965-e325-11ce-bfc1-08002be10318}}"
"Driver"="CDROM\\0000"
"Mfg"="(Standard CD-ROM device)"
"DeviceDesc"="{INQUIRY_VENDOR} {INQUIRY_PRODUCT:<16.16}"
"ConfigFlags"=hex:00,00,00,00

[HKEY_DYN_DATA\Config Manager\Enum\{HDC_DEVNODE}]
"HardWareKey"="BIOS\\*PNP0600\\{controller}"
"Problem"=hex:00,00,00,00
"Status"=hex:0a,60,00,00

[HKEY_DYN_DATA\Config Manager\Enum\{CD_DEVNODE}]
"HardWareKey"="SCSI\\{id}\\{instance}"
"Problem"=hex:00,00,00,00
"Status"=hex:0a,60,00,00
"#
    )
}

/// The names of the controller's and the CD-ROM drive's device nodes
/// under Config Manager\Enum. Windows 98 names a node by its address in
/// the configuration manager's memory; these are two such addresses.
const HDC_DEVNODE: &str = "C29FF000";
const CD_DEVNODE: &str = "C2A01000";
/// The sound card's node, Windows 98 SE's in rust-dos's svga_s3
/// machine, and the display adapter's.
const SOUND_DEVNODE: &str = "C29A61B0";
const DISPLAY_DEVNODE: &str = "C29A4C40";

/// The device keys of the sound card and of the display adapter named
/// `display` (its name and manufacturer), with its PCI IDs (vendor and
/// device, subsystem, revision) when it is on the PCI bus, and their
/// device nodes in HKEY_DYN_DATA\Config Manager\Enum.
///
/// The built-in WINMM always has its wave device, and its mixer has the
/// Sound Blaster 16 driver's devices, so the sound card is the Sound
/// Blaster 16, with the values Windows 98 SE has for it in rust-dos's
/// machine: a card that setup detected, under Enum\Root\*PNPB003. A
/// display adapter on the PCI bus has its key under Enum\PCI, named
/// after its IDs and its place (device 1), with the hardware IDs that
/// Windows 98 SE gives the S3 Trio64. Another has its key under
/// Enum\Root\*PNP0900, the VGA's ID. Its DeviceDesc is the name that
/// DirectDraw's GetDeviceIdentifier gives. Its driver's key,
/// Class\Display\0000, has the same name and, under INFO, the bytes of
/// video memory `memory`, where Windows 98 SE's S3 driver puts them.
///
/// Interstate '76's setup shows these on its System Requirements page:
/// the DeviceDesc of the first MEDIA-class key under HKLM\Enum with
/// "Sound" in it, that of the first started device whose Driver has
/// "DISPLAY" in it, and the first VideoMemory value under the Display
/// class's keys, which its "OK" for the video card needs. The registry
/// file keeps the keys under HKLM\Enum from an earlier run, so all of
/// Enum\PCI, which holds only the display adapter's key, and
/// Enum\Root\*PNP0900 are deleted first: a machine with another card
/// doesn't keep the old card's key.
fn cards(display: (&str, &str), pci: Option<(u32, u32, u8)>, memory: u32) -> String {
    let (display, manufacturer) = display;
    let (key, hardware_id) = match pci {
        Some((ids, subsys, rev)) => {
            let dev = format!("PCI\\VEN_{:04X}&DEV_{:04X}", ids & 0xFFFF, ids >> 16);
            let ids = [
                format!("{dev}&SUBSYS_{subsys:08X}&REV_{rev:02X}"),
                format!("{dev}&SUBSYS_{subsys:08X}"),
                format!("{dev}&REV_{rev:02X}"),
                dev.clone(),
                format!("{dev}&REV_{rev:02X}&CC_0300"),
                format!("{dev}&CC_030000"),
                format!("{dev}&CC_0300"),
            ];
            let place = crate::pci::DISPLAY_DEVICE;
            let key = format!("{}\\BUS_00&DEV_{place:02X}&FUNC_00", ids[0]);
            (key, ids.join(","))
        }
        None => (r"Root\*PNP0900\0000".to_string(), "*PNP0900".to_string()),
    };
    let escape = |s: &str| s.replace('\\', "\\\\");
    let (key_value, hardware_id) = (escape(&key), escape(&hardware_id));
    let (display, manufacturer) = (escape(display), escape(manufacturer));
    format!(
        r#"REGEDIT4

[-HKEY_LOCAL_MACHINE\Enum\PCI]
[-HKEY_LOCAL_MACHINE\Enum\Root\*PNP0900]

[HKEY_LOCAL_MACHINE\Enum\Root\*PNPB003\0000]
"InfName"="sb16awe.inf"
"DeviceDesc"="Sound Blaster 16 or AWE-32 or compatible"
"Class"="MEDIA"
"HardwareID"="*PNPB003"
"DetFunc"="*:DETECTSB"
"NoSetupUI"="1"
"Capabilities"=hex:14,00,00,00
"ClassGUID"="{{4d36e96c-e325-11ce-bfc1-08002be10318}}"
"Driver"="MEDIA\\0000"
"Mfg"="Creative"
"ConfigFlags"=hex:00,00,00,00

[HKEY_LOCAL_MACHINE\Enum\{key}]
"Capabilities"=hex:14,00,00,00
"HardwareID"="{hardware_id}"
"DeviceDesc"="{display}"
"ClassGUID"="{{4d36e968-e325-11ce-bfc1-08002be10318}}"
"Class"="Display"
"Driver"="Display\\0000"
"Mfg"="{manufacturer}"
"ConfigFlags"=hex:00,00,00,00

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Services\Class\Display\0000]
"DriverDesc"="{display}"

[HKEY_LOCAL_MACHINE\System\CurrentControlSet\Services\Class\Display\0000\INFO]
"VideoMemory"=dword:{memory:08x}

[HKEY_DYN_DATA\Config Manager\Enum\{SOUND_DEVNODE}]
"HardWareKey"="Root\\*PNPB003\\0000"
"Problem"=hex:00,00,00,00
"Status"=hex:0a,60,00,00

[HKEY_DYN_DATA\Config Manager\Enum\{DISPLAY_DEVNODE}]
"HardWareKey"="{key_value}"
"Problem"=hex:00,00,00,00
"Status"=hex:0a,60,00,00
"#
    )
}

/// Write the registry to its file, whether it changed or not. If that
/// fails, the registry is marked as changed, so the next close of a key
/// tries again, unless the write was `save`'s.
fn write(cpu: &mut Cpu) -> Result<(), u8> {
    let bytes = crate::dosstr::to_bytes(&cpu.bus.win32.registry.export());
    let saved = cpu.bus.disk.write_whole_file(FILE, &bytes, None);
    let registry = &mut cpu.bus.win32.registry;
    if saved.is_ok() {
        registry.read_or_saved();
    } else {
        registry.changed();
        registry.file_current = false;
    }
    saved
}

/// Write the registry to its file if it changed, for the close of a key.
/// After this failed, it waits for the next value set, other change or
/// failed `change_and_save`; `flush` doesn't.
pub fn save(cpu: &mut Cpu) {
    let registry = &cpu.bus.win32.registry;
    if !registry.loaded || !registry.dirty || registry.save_failed {
        return;
    }
    if write(cpu).is_err() {
        cpu.bus.win32.registry.save_failed = true;
        cpu.bus
            .log_string(&format!("[W32] The registry can't be saved to {}", FILE));
    }
}

/// Write the registry to its file, if it changed, also when the last try
/// failed.
pub fn flush(cpu: &mut Cpu) {
    cpu.bus.win32.registry.save_failed = false;
    save(cpu);
}

/// The string the value `name` ("" for the default) of the key `path`
/// under the predefined key `hkey` holds, as RegQueryValueA reads it;
/// None if the key or the value isn't there.
pub fn string_value(cpu: &mut Cpu, hkey: u32, path: &str, name: &str) -> Option<String> {
    let registry = get(cpu);
    let Open::Key(root) = registry.open(hkey, 0) else {
        return None;
    };
    let key = registry.find(root, path)?;
    Some(registry.value(key, name)?.text())
}

/// The data of the value `name` of the key `path` under the predefined
/// key `hkey`, if it is there with the type `kind`.
pub fn value_data(cpu: &mut Cpu, hkey: u32, path: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
    let registry = get(cpu);
    let Open::Key(root) = registry.open(hkey, 0) else {
        return None;
    };
    let key = registry.find(root, path)?;
    let value = registry.value(key, name)?;
    (value.kind == kind).then(|| value.data.clone())
}

/// Whether the key `path` is under the predefined key `hkey`.
pub fn key_exists(cpu: &mut Cpu, hkey: u32, path: &str) -> bool {
    let registry = get(cpu);
    let Open::Key(root) = registry.open(hkey, 0) else {
        return false;
    };
    registry.find(root, path).is_some()
}

/// Put the .reg file `text` into the registry and save it.
pub fn import_file(cpu: &mut Cpu, text: &str) -> Result<(), String> {
    let ((), saved) = change_and_save(cpu, |registry| registry.import(text));
    saved.map_err(|_| format!("the registry can't be saved to {}", FILE))
}

/// Put the registration file `text` into the registry, as REGEDIT
/// imports it, and save it: false, with nothing changed, if `text` is
/// no registration file of a kind `script_kind` knows.
pub fn import_script(cpu: &mut Cpu, text: &str) -> bool {
    let Some(kind) = script_kind(text) else {
        return false;
    };
    let ((), saved) = change_and_save(cpu, |registry| match kind {
        Script::Regedit4 => registry.import(text),
        Script::Win31 => registry.import_win31(text),
    });
    if saved.is_err() {
        cpu.bus
            .log_string(&format!("[W32] The registry can't be saved to {}", FILE));
    }
    true
}

/// The registry as REGEDIT exports it: the whole of it, or the branch
/// at `path` (`Registry::export_branch`). None if that isn't there.
pub fn export_script(cpu: &mut Cpu, path: Option<&str>) -> Option<String> {
    let registry = get(cpu);
    match path {
        Some(path) => registry.export_branch(path),
        None => Some(registry.export()),
    }
}

/// Change the registry with `f` and save it at once, whether a program
/// runs or not. With no program running, the registry is read from its
/// file for this and let go after, so the next program reads it again,
/// as after `process_ended`. With one running, the next close of a key
/// tries again if the file can't be written. What `f` returns, and
/// whether the file was written.
fn change_and_save<T>(cpu: &mut Cpu, f: impl FnOnce(&mut Registry) -> T) -> (T, Result<(), u8>) {
    let idle = cpu.bus.win32.processes.is_empty();
    let result = f(get(cpu));
    let saved = write(cpu);
    if idle {
        cpu.bus.win32.registry = Registry::default();
    }
    (result, saved)
}

/// The string values (REG_SZ and REG_EXPAND_SZ) of each key of `keys`,
/// a path under a predefined key, as (name, text), in the order they
/// were set: the order RegEnumValueA gives them in. Nothing for a key
/// that isn't there. The registry is read once for all of them, and with
/// no program running it is let go after, as by `change_and_save`.
pub fn string_values(cpu: &mut Cpu, keys: &[(u32, &str)]) -> Vec<Vec<(String, String)>> {
    let idle = cpu.bus.win32.processes.is_empty();
    let registry = get(cpu);
    let values = keys
        .iter()
        .map(|&(hkey, path)| {
            let Open::Key(root) = registry.open(hkey, 0) else {
                return Vec::new();
            };
            registry.find(root, path).map_or_else(Vec::new, |key| {
                registry
                    .key(key)
                    .values
                    .iter()
                    .filter(|v| v.kind == REG_SZ || v.kind == REG_EXPAND_SZ)
                    .map(|v| (v.name.clone(), v.text()))
                    .collect()
            })
        })
        .collect();
    if idle {
        cpu.bus.win32.registry = Registry::default();
    }
    values
}

/// The subkeys of the key `path` under the predefined key `hkey`, as
/// (subkey's name, text of its string value `name` if it has one), in the
/// order RegEnumKeyA lists them: MSACM32's drivers under
/// MediaResources\ACM, a class's verbs. As `string_values`, the registry
/// is let go after with no program running.
pub fn subkey_strings(
    cpu: &mut Cpu,
    hkey: u32,
    path: &str,
    name: &str,
) -> Vec<(String, Option<String>)> {
    let idle = cpu.bus.win32.processes.is_empty();
    let registry = get(cpu);
    let found = match registry.open(hkey, 0) {
        Open::Key(root) => registry.find(root, path).map_or_else(Vec::new, |key| {
            registry
                .key(key)
                .children
                .iter()
                .map(|&child| {
                    let text = registry
                        .value(child, name)
                        .filter(|v| v.kind == REG_SZ || v.kind == REG_EXPAND_SZ)
                        .map(|v| v.text());
                    (registry.key(child).name.clone(), text)
                })
                .collect()
        }),
        _ => Vec::new(),
    };
    if idle {
        cpu.bus.win32.registry = Registry::default();
    }
    found
}

/// Whether the key `path` under the predefined key `hkey` has a value
/// named `name` (in any case), of any type. As `string_values`, the
/// registry is let go after with no program running.
pub fn has_value(cpu: &mut Cpu, hkey: u32, path: &str, name: &str) -> bool {
    let idle = cpu.bus.win32.processes.is_empty();
    let registry = get(cpu);
    let found = match registry.open(hkey, 0) {
        Open::Key(root) => registry
            .find(root, path)
            .is_some_and(|key| registry.value(key, name).is_some()),
        _ => false,
    };
    if idle {
        cpu.bus.win32.registry = Registry::default();
    }
    found
}

/// Delete the value `name` of the key `path` under the predefined key
/// `hkey`, and save the registry at once: false if there was no such
/// value.
pub fn delete_value_now(cpu: &mut Cpu, hkey: u32, path: &str, name: &str) -> bool {
    let (deleted, saved) = change_and_save(cpu, |registry| {
        let Open::Key(root) = registry.open(hkey, 0) else {
            return false;
        };
        registry
            .find(root, path)
            .is_some_and(|key| registry.delete_value(key, name))
    });
    if saved.is_err() {
        cpu.bus
            .log_string(&format!("[W32] The registry can't be saved to {}", FILE));
    }
    deleted
}

/// Set the string value `name` of the key `path` under the predefined key
/// `hkey` to `text`, making the key if it isn't there, and save the
/// registry at once.
pub fn set_string_now(cpu: &mut Cpu, hkey: u32, path: &str, name: &str, text: &str) {
    let mut data = crate::dosstr::to_bytes(text);
    data.push(0);
    set_value_now(cpu, hkey, path, name, REG_SZ, data);
}

/// `set_string_now` for a value of any type.
pub fn set_value_now(
    cpu: &mut Cpu,
    hkey: u32,
    path: &str,
    name: &str,
    kind: u32,
    data: Vec<u8>,
) {
    let ((), saved) = change_and_save(cpu, |registry| {
        let Open::Key(root) = registry.open(hkey, 0) else {
            return;
        };
        let (key, _) = registry.create(root, path);
        registry.set_value(key, name, kind, data);
    });
    if saved.is_err() {
        cpu.bus
            .log_string(&format!("[W32] The registry can't be saved to {}", FILE));
    }
}

/// The process `id` ended: its keys close. After the last process, the
/// registry is saved and read again by the next program, which sees what
/// was changed in the file meanwhile.
pub fn process_ended(cpu: &mut Cpu, id: u32) {
    cpu.bus.win32.registry.close_process(id);
    if cpu.bus.win32.processes.is_empty() {
        flush(cpu);
        cpu.bus.win32.registry = Registry::default();
    }
}

crate::state_fields!(Value { name, kind, data });
crate::state_fields!(Key {
    name,
    parent,
    children,
    values
});
crate::state_fields!(Handle { key, process });
crate::state_fields!(Registry {
    loaded,
    keys,
    handles,
    dirty
} skip {
    file_current,
    save_failed,
    printer_present
});

#[cfg(test)]
mod tests {
    use super::super::version::WindowsVersion::{Win95, Win98, Win98Se};
    use super::*;

    #[test]
    fn the_printer_keys_follow_the_configured_output() {
        use crate::printer::PrinterOutput;
        use crate::win32::gdi32::print::{DEVICE, DRIVER};

        let dir = crate::test_dir::path("registry-default-printer");
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.os = Win98Se;
        cpu.bus.printer_settings.output = PrinterOutput::Pdf;
        let config_path = r"Config\0001\SYSTEM\CurrentControlSet\Control\Print\Printers";
        let machine_path = r"SYSTEM\CurrentControlSet\Control\Print\Printers";

        let registry = get(&mut cpu);
        let config = registry.find(LOCAL_MACHINE, config_path).unwrap();
        let machine = registry.find(LOCAL_MACHINE, machine_path).unwrap();
        assert_eq!(registry.value(config, "Default").unwrap().text(), DEVICE);
        assert!(registry.child(config, DEVICE).is_some());
        let printer = registry.child(machine, DEVICE).unwrap();
        assert_eq!(
            registry.value(printer, "Printer Driver").unwrap().text(),
            DRIVER
        );

        cpu.bus.printer_settings.output = PrinterOutput::None;
        let registry = get(&mut cpu);
        assert_eq!(registry.value(config, "Default").unwrap().text(), "");
        assert!(registry.child(config, DEVICE).is_none());
        assert!(registry.child(machine, DEVICE).is_none());
    }

    /// The processor's key as `fixtures/probe-hardware-key` found it on
    /// Windows 98 SE after the start that makes it: the vendor alone, and
    /// no key at all without CPUID. Without the key, Impossible Creatures'
    /// ICConfig.exe never shows its window (#5062). It opens the key by a
    /// path with a backslash at its end.
    #[test]
    fn windows_98_describes_the_processor() {
        use crate::cpu::CpuModel;

        let path = format!("{PROCESSOR}\\");
        let values = |registry: &Registry| -> Option<Vec<(String, String)>> {
            let key = registry.find(LOCAL_MACHINE, &path)?;
            let values = &registry.key(key).values;
            Some(values.iter().map(|v| (v.name.clone(), v.text())).collect())
        };
        let named = |values: &[(&str, &str)]| -> Vec<(String, String)> {
            let owned = |&(name, text): &(&str, &str)| (name.to_string(), text.to_string());
            values.iter().map(owned).collect()
        };
        for (model, vendor) in [
            (CpuModel::I486, None),
            (CpuModel::K6_2, Some("AuthenticAMD")),
            (CpuModel::PentiumII, Some("GenuineIntel")),
        ] {
            let mut cpu = Cpu::new(crate::test_dir::path("registry-processor"));
            cpu.bus.win32.os = Win98Se;
            cpu.model = model;
            let expected = vendor.map(|vendor| named(&[("VendorIdentifier", vendor)]));
            assert_eq!(values(get(&mut cpu)), expected, "{model:?}");
        }

        // The values that are there: a start writes the vendor again, if
        // there is CPUID, and keeps the rest.
        let planted = [
            ("VendorIdentifier", "planted vendor"),
            ("Identifier", "planted name"),
            ("Planted", "here"),
        ];
        let mut started = planted;
        started[0].1 = "GenuineIntel";
        for (model, expected) in [(CpuModel::I486, planted), (CpuModel::PentiumII, started)] {
            let mut registry = Registry::empty();
            let key = registry.create(LOCAL_MACHINE, PROCESSOR).0;
            for (name, text) in planted {
                registry.keep_text(key, name, text);
            }
            registry.describe_processor(model);
            assert_eq!(values(&registry), Some(named(&expected)), "{model:?}");
        }
    }

    #[test]
    fn the_seed_has_windows_95s_version() {
        let registry = Registry::seeded(None, Win95);
        let key = registry
            .find(
                LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion",
            )
            .unwrap();
        let value = registry.value(key, "versionnumber").unwrap();
        assert_eq!(value.data, b"4.00.950\0");
        assert!(registry.find(USERS, ".Default\\Software").is_some());
    }

    /// The built-in MSXML.DLL, with Windows 98 SE's XML DOM, serves
    /// both editions of Windows 98. Windows 95 has none.
    #[test]
    fn windows_98_has_the_xml_dom_and_95_hasnt() {
        for (version, has) in [(Win95, false), (Win98, true), (Win98Se, true)] {
            let registry = Registry::seeded(None, version);
            let key = registry.find(LOCAL_MACHINE, "Software\\Classes\\Microsoft.XMLDOM");
            assert_eq!(key.is_some(), has, "{version:?}");
        }
    }

    /// The WebBrowser control's keys under HKEY_CLASSES_ROOT, as
    /// `fixtures/probe-webbrowser/props-win98se-86box.txt` (test 14) lists
    /// them from Windows 98 SE: each key, then its values.
    #[test]
    fn the_web_browser_keys_are_windows_98_ses() {
        let registry = Registry::seeded(None, Win98Se);
        let mut lines = Vec::new();
        for path in [
            "CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}",
            "CLSID\\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}",
            "Shell.Explorer",
            "Shell.Explorer.1",
            "Shell.Explorer.2",
        ] {
            let classes = registry.find(LOCAL_MACHINE, "Software\\Classes").unwrap();
            let mut queue = vec![(path.to_string(), registry.find(classes, path).unwrap())];
            while let Some((name, key)) = queue.pop() {
                lines.push(format!("[{name}]"));
                for v in &registry.key(key).values {
                    let shown = if v.name.is_empty() { "@" } else { &v.name };
                    lines.push(format!("  {shown}={}", v.text()));
                }
                let mut kids: Vec<_> = registry
                    .key(key)
                    .children
                    .iter()
                    .map(|&c| (format!("{name}\\{}", registry.key(c).name), c))
                    .collect();
                kids.sort_by_key(|(n, _)| std::cmp::Reverse(n.to_ascii_lowercase()));
                queue.extend(kids);
            }
        }
        let control = |c: &str, name: &str, progid: &str, has_control: bool| {
            let k = format!("CLSID\\{{{c}}}");
            let mut out = vec![format!("[{k}]"), format!("  @={name}")];
            if has_control {
                out.extend([format!("[{k}\\Control]"), "  @=".to_string()]);
            }
            out.extend([
                format!("[{k}\\InProcServer32]"),
                "  @=C:\\WINDOWS\\SYSTEM\\SHDOCVW.DLL".to_string(),
                "  ThreadingModel=Apartment".to_string(),
                format!("[{k}\\MiscStatus]"),
                "  @=0".to_string(),
                format!("[{k}\\MiscStatus\\1]"),
                "  @=131473".to_string(),
                format!("[{k}\\ProgID]"),
                format!("  @={progid}"),
                format!("[{k}\\ToolboxBitmap32]"),
                "  @=C:\\WINDOWS\\SYSTEM\\SHDOCVW.DLL, 257".to_string(),
                format!("[{k}\\TypeLib]"),
                "  @={EAB22AC0-30C1-11CF-A7EB-0000C05BAE0B}".to_string(),
                format!("[{k}\\Version]"),
                "  @=1.1".to_string(),
                format!("[{k}\\VersionIndependentProgID]"),
                "  @=Shell.Explorer".to_string(),
            ]);
            out
        };
        let mut want = control(
            "8856F961-340A-11D0-A96B-00C04FD705A2",
            "Microsoft Web Browser",
            "Shell.Explorer.2",
            true,
        );
        want.extend(control(
            "EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B",
            "Microsoft Web Browser Version 1",
            "Shell.Explorer.1",
            false,
        ));
        for (name, clsid, cur) in [
            (
                "Shell.Explorer",
                "8856F961-340A-11D0-A96B-00C04FD705A2",
                true,
            ),
            (
                "Shell.Explorer.1",
                "EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B",
                false,
            ),
            (
                "Shell.Explorer.2",
                "8856F961-340A-11D0-A96B-00C04FD705A2",
                false,
            ),
        ] {
            want.extend([
                format!("[{name}]"),
                "  @=Microsoft Web Browser".to_string(),
                format!("[{name}\\CLSID]"),
                format!("  @={{{clsid}}}"),
            ]);
            if cur {
                want.extend([
                    format!("[{name}\\CurVer]"),
                    "  @=Shell.Explorer.2".to_string(),
                ]);
            }
        }
        assert_eq!(lines, want);
    }

    /// Internet Explorer's values of a registry, with their types.
    fn internet_explorer(registry: &Registry) -> Vec<(String, u32, Vec<u8>)> {
        let key = registry
            .find(LOCAL_MACHINE, INTERNET_EXPLORER)
            .expect("the key");
        let values = &registry.key(key).values;
        values
            .iter()
            .map(|v| (v.name.clone(), v.kind, v.data.clone()))
            .collect()
    }

    fn owned(values: &[IeValue]) -> Vec<(String, u32, Vec<u8>)> {
        values
            .iter()
            .map(|&(n, k, d)| (n.to_string(), k, d.to_vec()))
            .collect()
    }

    /// Das Geheimnis der Ringe's quiz reads Internet Explorer's
    /// `Version` and asks for Internet Explorer 4 or later without it
    /// (#4193). Windows 95 OSR2.5 has its Internet Explorer 4's values
    /// and Windows 98 SE its Internet Explorer 5's, in their order
    /// (fixtures/probe-ie-version); both editions of 98 get 98 SE's. The
    /// expected values are the probe's logs, copied here, and not the
    /// tables the seeding reads; Windows 95's `ProductID` has the form the
    /// log shows, with made-up digits, as the probe masks the real ones.
    #[test]
    fn internet_explorers_version_is_the_windows_versions() {
        let one = &[1, 0, 0, 0][..];
        let ie4: &[IeValue] = &[
            ("Build", REG_SZ, b"42106.8\0"),
            ("", REG_SZ, b"\0"),
            ("IVer", REG_SZ, b"103\0"),
            ("ProductID", REG_SZ, b"12345-OEM-0067890-12345\0"),
            ("Version", REG_SZ, b"4.72.2106.8\0"),
            ("IntegratedBrowser", REG_DWORD, one),
            ("MkEnabled", REG_SZ, b"Yes\0"),
        ];
        let ie5: &[IeValue] = &[
            ("ChannelLocale", REG_SZ, b"0000\0"),
            ("Build", REG_SZ, b"52614.3500\0"),
            ("Version", REG_SZ, b"5.00.2614.3500\0"),
            ("", REG_SZ, b"\0"),
            ("IntegratedBrowser", REG_DWORD, one),
            ("MkEnabled", REG_SZ, b"Yes\0"),
        ];
        for (version, values) in [(Win95, ie4), (Win98, ie5), (Win98Se, ie5)] {
            let registry = Registry::seeded(None, version);
            assert_eq!(internet_explorer(&registry), owned(values), "{version:?}");
        }
    }

    /// The registry file holds the key too, so a file saved under one
    /// version and read under the other gives that version's values, in
    /// the probe's order, both ways, and keeps a value a program added.
    #[test]
    fn internet_explorer_follows_the_setting_over_the_file() {
        for (saved, read, values) in [
            (Win98Se, Win95, INTERNET_EXPLORER_95),
            (Win95, Win98Se, INTERNET_EXPLORER_98),
        ] {
            let mut registry = Registry::seeded(None, saved);
            let key = registry.find(LOCAL_MACHINE, INTERNET_EXPLORER).unwrap();
            registry.set_value(key, "Download Complete", REG_SZ, b"Yes\0".to_vec());
            let registry = Registry::seeded(Some(&registry.export()), read);
            let mut want = owned(values);
            want.push(("Download Complete".to_string(), REG_SZ, b"Yes\0".to_vec()));
            let got = internet_explorer(&registry);
            assert_eq!(got, want, "saved under {saved:?}, read under {read:?}");
        }
    }

    /// A key whose values a program set stays as the program left it,
    /// also where they equal some of the other version's, and a value a
    /// program deleted stays deleted.
    #[test]
    fn an_installed_internet_explorers_values_stay() {
        let some = "REGEDIT4\r\n\r\n\
                   [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Internet Explorer]\r\n\
                   \"Version\"=\"5.00.2614.3500\"\r\n\"Build\"=\"52614.3500\"\r\n";
        let ie55 = "REGEDIT4\r\n\r\n\
                    [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Internet Explorer]\r\n\
                    \"Version\"=\"5.50.4134.0600\"\r\n";
        let installed = |file: &str| -> Vec<(String, u32, Vec<u8>)> {
            let mut lines = Registry::empty();
            lines.import(file);
            internet_explorer(&lines)
        };
        for (file, version) in [(some, Win95), (ie55, Win95), (ie55, Win98Se)] {
            let registry = Registry::seeded(Some(file), version);
            assert_eq!(internet_explorer(&registry), installed(file), "{version:?}");
        }
        let mut registry = Registry::seeded(None, Win98Se);
        let key = registry.find(LOCAL_MACHINE, INTERNET_EXPLORER).unwrap();
        registry.delete_value(key, "ChannelLocale");
        let again = Registry::seeded(Some(&registry.export()), Win98Se);
        let key = again.find(LOCAL_MACHINE, INTERNET_EXPLORER).unwrap();
        assert!(again.value(key, "ChannelLocale").is_none());
    }

    /// A file saved on main, where a program wrote a value of its own to
    /// the key that had no `Version`, gets the seed's values before it,
    /// so a program that looks for Internet Explorer finds it.
    #[test]
    fn a_key_without_version_gets_the_seed() {
        let file = "REGEDIT4\r\n\r\n\
                    [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Internet Explorer]\r\n\
                    \"Download Complete\"=\"Yes\"\r\n";
        for (version, values) in [(Win95, INTERNET_EXPLORER_95), (Win98Se, INTERNET_EXPLORER_98)] {
            let registry = Registry::seeded(Some(file), version);
            let mut want = owned(values);
            want.push(("Download Complete".to_string(), REG_SZ, b"Yes\0".to_vec()));
            assert_eq!(internet_explorer(&registry), want, "{version:?}");
        }
    }

    /// A key with `IVer` and `Build` but no `Version` is a program's doing
    /// and stays as it is under every setting.
    #[test]
    fn a_key_with_iver_and_build_stays() {
        let file = "REGEDIT4\r\n\r\n\
                    [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Internet Explorer]\r\n\
                    \"IVer\"=\"103\"\r\n\"Build\"=\"1300\"\r\n";
        let mut lines = Registry::empty();
        lines.import(file);
        for version in [Win95, Win98, Win98Se] {
            let registry = Registry::seeded(Some(file), version);
            let want = internet_explorer(&lines);
            assert_eq!(internet_explorer(&registry), want, "{version:?}");
        }
    }

    /// A program under `95` that writes all of Windows 98 SE's values over
    /// the seed's leaves IVer and ProductID beside them, and a program
    /// under `98se` can add a ProductID, which only Windows 95's seed has.
    /// Neither key is the other version's seed, so under `95` each stays
    /// as the program left it, the first with Version 5.00.2614.3500, and
    /// no value is there twice.
    #[test]
    fn a_key_with_values_only_this_versions_seed_has_stays() {
        let mut over = Registry::seeded(None, Win95);
        let key = over.find(LOCAL_MACHINE, INTERNET_EXPLORER).unwrap();
        for &(name, kind, data) in INTERNET_EXPLORER_98 {
            over.set_value(key, name, kind, data.to_vec());
        }
        let mut added = Registry::seeded(None, Win98Se);
        let key = added.find(LOCAL_MACHINE, INTERNET_EXPLORER).unwrap();
        let id = b"54321-OEM-0054321-54321\0".to_vec();
        added.set_value(key, "ProductID", REG_SZ, id);
        for (what, registry) in [
            ("98 SE's over 95's", over),
            ("ProductID under 98 SE", added),
        ] {
            let again = Registry::seeded(Some(&registry.export()), Win95);
            let left = internet_explorer(&registry);
            assert_eq!(internet_explorer(&again), left, "{what}");
        }
    }

    #[test]
    fn the_seed_says_where_windows_is() {
        let registry = Registry::seeded(None, Win95);
        let key = registry
            .find(
                LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Setup",
            )
            .unwrap();
        let value = |name| registry.value(key, name).unwrap().data.clone();
        assert_eq!(value("WinDir"), b"C:\\WINDOWS\0");
        assert_eq!(value("SysDir"), b"C:\\WINDOWS\\SYSTEM\0");
        assert_eq!(value("BootDir"), b"C:\\\0");
    }

    #[test]
    fn the_seed_has_the_fonts_key() {
        let path = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Fonts";
        for version in [Win95, Win98, Win98Se] {
            let registry = Registry::seeded(None, version);
            assert!(registry.find(LOCAL_MACHINE, path).is_some(), "{version:?}");

            // An existing REGISTRY.REG without the key still inherits it.
            let old = "REGEDIT4\r\n\r\n[HKEY_LOCAL_MACHINE\\Software\\Other]\r\n\"A\"=\"1\"\r\n";
            let registry = Registry::seeded(Some(old), version);
            assert!(registry.find(LOCAL_MACHINE, path).is_some(), "{version:?} old");

            // An existing font value in REGISTRY.REG is preserved.
            let with_font = "REGEDIT4\r\n\r\n[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Fonts]\r\n\"Test (TrueType)\"=\"TEST.TTF\"\r\n";
            let registry = Registry::seeded(Some(with_font), version);
            let key = registry.find(LOCAL_MACHINE, path).unwrap();
            let val = registry.value(key, "Test (TrueType)").unwrap();
            assert_eq!(val.kind, REG_SZ);
            assert_eq!(val.data, b"TEST.TTF\0");
        }
    }

    #[test]
    fn the_seed_reports_the_builtin_codec_components_as_installed() {
        let registry = Registry::seeded(None, Win98Se);
        for component in ["acm", "icm"] {
            let path = format!(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Setup\\\
                 OptionalComponents\\{component}"
            );
            let key = registry.find(LOCAL_MACHINE, &path).unwrap();
            let installed = registry.value(key, "Installed").unwrap();
            assert_eq!(installed.kind, REG_SZ);
            assert_eq!(installed.data, b"1\0");
        }
    }

    /// The codecs built in that Windows 98 SE has are where its registry
    /// lists them. Ancient Evil's setup says that the Indeo 5 drivers
    /// aren't installed when it can't open vidc.IV50's key. 98 SE
    /// lists no IV41 driver.
    #[test]
    fn the_seed_lists_the_builtin_video_codecs() {
        let icm = "System\\CurrentControlSet\\control\\MediaResources\\icm";
        for windows in [Win95, Win98Se] {
            let registry = Registry::seeded(None, windows);
            for (fourcc, driver) in crate::win32::vfw::codec::INSTALLED {
                let name = String::from_utf8_lossy(*fourcc).to_ascii_uppercase();
                let key = registry.find(LOCAL_MACHINE, &format!("{icm}\\vidc.{name}"));
                if name == "IV41" {
                    assert!(key.is_none());
                    continue;
                }
                let text = |value| registry.value(key.unwrap(), value).unwrap().text();
                assert_eq!(text("Driver"), *driver, "{name}");
                assert_ne!(text("Description"), "", "{name}");
                if name == "IV50" {
                    assert_eq!(text("Description"), "Indeo® video 5.04");
                }
            }
        }
    }

    /// Every installed Windows has a product id. Moto Racer's setup keeps
    /// a checksum of it, and the game says it is "incorrectly installed"
    /// when the checksum of the id it reads (or of "12345", without one)
    /// differs. A different id breaks the games installed with this one.
    #[test]
    fn the_seed_has_a_product_id() {
        let registry = Registry::seeded(None, Win98Se);
        let path = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion";
        let key = registry.find(LOCAL_MACHINE, path).unwrap();
        let id = &registry.value(key, "ProductId").unwrap().data;
        assert_eq!(id, b"12345-OEM-0012345-12345\0");
    }

    #[test]
    fn the_version_values_follow_the_setting_over_the_file() {
        let file = "REGEDIT4\r\n\r\n\
                    [HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion]\r\n\
                    \"VersionNumber\"=\"4.00.950\"\r\n\"RegisteredOwner\"=\"Someone\"\r\n";
        let registry = Registry::seeded(Some(file), Win98Se);
        let path = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion";
        let key = registry.find(LOCAL_MACHINE, path).unwrap();
        let value = |name| registry.value(key, name).unwrap().data.clone();
        assert_eq!(value("VersionNumber"), b"4.10.2222\0");
        assert_eq!(value("SubVersionNumber"), b" A \0");
        assert_eq!(value("RegisteredOwner"), b"Someone\0");
        // The values keep their places.
        assert_eq!(registry.key(key).values[0].name, "VersionNumber");
    }

    /// Display Properties writes the desktop's size to the registry, so
    /// its Resolution follows `windows_resolution`, over what the file has.
    #[test]
    fn the_resolution_follows_the_desktops_own_size() {
        let file = "REGEDIT4\r\n\r\n\
                    [HKEY_LOCAL_MACHINE\\Config\\0001\\Display\\Settings]\r\n\
                    \"Resolution\"=\"640,480\"\r\n";
        let mut registry = Registry::seeded(Some(file), Win98Se);
        let mut win32 = crate::win32::Win32 {
            desktop: crate::config::DesktopSize::Svga,
            ..Default::default()
        };
        crate::win32::version::start(&mut win32);
        registry.import(&crate::win32::version::display_registry_values(&win32));
        let key = registry
            .find(LOCAL_MACHINE, "Config\\0001\\Display\\Settings")
            .unwrap();
        let value = |name| registry.value(key, name).unwrap().data.clone();
        assert_eq!(value("Resolution"), b"800,600\0");
        assert_eq!(value("BitsPerPixel"), b"8\0");
    }

    /// HKEY_CURRENT_CONFIG's display settings give the screen's dots per
    /// inch, and HKEY_CURRENT_USER has the desktop's window metrics, as
    /// on Windows 98 SE (fixtures/probe-display-dpi-registry), also under
    /// a registry file that has neither. Rowan's Battle of Britain scales
    /// its dialogs by 96 / DPILogicalX, with no default (#3755).
    #[test]
    fn the_display_dpi_and_window_metrics_are_there() {
        let file = "REGEDIT4\r\n\r\n\
                    [HKEY_LOCAL_MACHINE\\Config\\0001\\Display\\Settings]\r\n\
                    \"Resolution\"=\"640,480\"\r\n";
        let mut registry = Registry::seeded(Some(file), Win98Se);
        let config = registry.predefined(HKEY_CURRENT_CONFIG).unwrap();
        let user = registry.predefined(HKEY_CURRENT_USER).unwrap();
        let settings = registry.find(config, "Display\\Settings").unwrap();
        let metrics = registry
            .find(user, "Control Panel\\desktop\\WindowMetrics")
            .unwrap();
        let value = |key, name| registry.value(key, name).unwrap();
        for name in ["DPILogicalX", "DPILogicalY", "DPIPhysicalX", "DPIPhysicalY"] {
            assert_eq!(value(settings, name).data, b"96\0", "{name}");
        }
        assert_eq!(value(settings, "fonts.fon").data, b"vgasys.fon\0");
        assert_eq!(value(metrics, "ScrollWidth").data, b"-240\0");
        assert_eq!(value(metrics, "ScrollHeight").data, b"-240\0");
        let font = value(metrics, "CaptionFont");
        assert_eq!((font.kind, font.data.len()), (3, 50));
        assert_eq!(&font.data[18..31], b"MS Sans Serif");
    }

    /// The newest DirectX the built-in DLLs allow is installed: 8.0a
    /// under Windows 95, which 8.1 and 9 don't support, 9.0c under 98,
    /// with what their installers write. 9.0c's writes Version, RC and
    /// Debug, and no InstalledVersion.
    #[test]
    fn directxs_version_follows_the_setting() {
        for (windows, version, installed) in [
            (Win95, &b"4.08.00.0400\0"[..], Some([0, 0, 0, 8, 0, 0, 0, 0])),
            (Win98, b"4.09.00.0904\0", None),
            (Win98Se, b"4.09.00.0904\0", None),
        ] {
            let registry = Registry::seeded(None, windows);
            let dx = registry
                .find(LOCAL_MACHINE, "SOFTWARE\\Microsoft\\DirectX")
                .unwrap();
            let value = |name| registry.value(dx, name).unwrap().data.clone();
            assert_eq!(value("Version"), version, "{windows:?}");
            let found = registry.value(dx, "InstalledVersion").map(|v| v.data.clone());
            assert_eq!(found, installed.map(|i| i.to_vec()), "{windows:?}");
            assert_eq!(value("RC"), b"0\0", "{windows:?}");
            assert_eq!(value("Debug"), b"0\0", "{windows:?}");
        }
    }

    /// DirectX 9.0c's registry has the NAT helpers registered, as its
    /// setup leaves them on Windows 98 SE (fixtures/probe-dpnh-win98):
    /// their classes, ProgIDs and DirectPlayNATHelp keys, DPNHUPnP's first.
    /// Windows 95's 8.0a has none of them.
    #[test]
    fn directx_9_registers_the_nat_helpers() {
        let past = "Software\\Classes\\CLSID\\{963AB779-16A1-477C-A36D-CB5E711938F7}";
        let upnp = "Software\\Classes\\CLSID\\{B9C2E9C4-68C1-4D42-A7A1-E76A26982AD6}";
        let nat = "Software\\Microsoft\\DirectPlayNATHelp";
        let registry = Registry::seeded(None, Win95);
        for path in [past, upnp, nat] {
            assert!(registry.find(LOCAL_MACHINE, path).is_none(), "{path}");
        }
        let registry = Registry::seeded(None, Win98Se);
        let server = registry
            .find(LOCAL_MACHINE, &format!("{past}\\InProcServer32"))
            .unwrap();
        assert_eq!(registry.value(server, "").unwrap().data, b"dpnhpast.dll\0");
        assert_eq!(registry.value(server, "ThreadingModel").unwrap().data, b"Both\0");
        let server = registry
            .find(LOCAL_MACHINE, &format!("{upnp}\\InProcServer32"))
            .unwrap();
        assert_eq!(registry.value(server, "").unwrap().data, b"dpnhupnp.dll\0");
        for progid in [
            "DirectPlayNATHelperPAST",
            "DirectPlayNATHelperPAST.1",
            "DirectPlayNATHelperUPnP",
            "DirectPlayNATHelperUPnP.1",
        ] {
            let key = format!("Software\\Classes\\{progid}\\CLSID");
            assert!(registry.find(LOCAL_MACHINE, &key).is_some(), "{progid}");
        }
        let nat = registry.find(LOCAL_MACHINE, nat).unwrap();
        let names: Vec<&str> = registry
            .key(nat)
            .children
            .iter()
            .map(|&k| registry.key(k).name.as_str())
            .collect();
        assert_eq!(names, ["DPNHUPnP", "DPNHPAST"]);
        let past = registry.find(nat, "DPNHPAST").unwrap();
        let dword = |name| registry.value(past, name).unwrap().data.clone();
        assert_eq!(dword("DirectPlay8Priority"), 2u32.to_le_bytes());
        assert_eq!(dword("DirectPlay8InitFlags"), 2u32.to_le_bytes());
    }

    #[test]
    fn shell_folders_is_known_by_its_name_under_explorer() {
        let mut registry = Registry::seeded(None, Win95);
        let explorer = ".Default\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer";
        let parent = registry.find(USERS, explorer).unwrap();
        let key = registry.find(parent, "Shell Folders").unwrap();
        assert!(registry.is_shell_folders(key));
        assert!(!registry.is_shell_folders(parent));
        let (other, _) = registry.create(USERS, ".Default\\Software\\Shell Folders");
        assert!(!registry.is_shell_folders(other));
        let value = registry.value(key, "Start Menu").unwrap();
        assert_eq!(value.text(), "C:\\WINDOWS\\Start Menu");
    }

    #[test]
    fn a_reg_file_survives_the_round_trip() {
        let mut registry = Registry::seeded(None, Win95);
        let (key, created) = registry.create(USERS, ".Default\\Software\\Test\\Sub");
        assert!(created);
        registry.set_value(key, "", REG_SZ, b"default\0".to_vec());
        registry.set_value(key, "Quote\"d", REG_SZ, b"a\\b\"c\0".to_vec());
        registry.set_value(key, "Dword", REG_DWORD, vec![1, 2, 3, 4]);
        registry.set_value(key, "Zeros", REG_SZ, b"a\0b\0".to_vec());
        registry.set_value(key, "Long", REG_BINARY, (0..100).collect());
        registry.set_value(key, "Multi", 7, b"a\0b\0\0".to_vec());
        let text = registry.export();
        assert!(text.contains("\"Dword\"=dword:04030201\r\n"));
        assert!(text.contains("@=\"default\"\r\n"));
        let again = Registry::seeded(Some(&text), Win95);
        let key = again.find(USERS, ".Default\\Software\\Test\\Sub").unwrap();
        assert_eq!(again.key(key).values, registry.key(key).values);
        assert_eq!(again.export(), text);
    }

    #[test]
    fn a_reg_file_deletes_keys_and_values() {
        let text = "REGEDIT4\r\n\r\n[HKEY_CURRENT_USER\\A\\B]\r\n\"x\"=\"1\"\r\n\"y\"=\"2\"\r\n\
                    \r\n[HKEY_CURRENT_USER\\A]\r\n\"z\"=hex:01,\\\r\n  02\r\n\
                    [HKEY_CURRENT_USER\\A\\B]\r\n\"x\"=-\r\n";
        let registry = Registry::seeded(Some(text), Win95);
        let a = registry.find(USERS, ".Default\\A").unwrap();
        assert_eq!(registry.value(a, "z").unwrap().data, [1, 2]);
        let b = registry.find(a, "b").unwrap();
        assert!(registry.value(b, "x").is_none());
        assert!(registry.value(b, "y").is_some());
        let deleted = Registry::seeded(Some(&format!("{}[-HKCU\\A]\r\n", text)), Win95);
        assert!(deleted.find(USERS, ".Default\\A").is_none());
    }

    #[test]
    fn handles_of_a_deleted_key_name_a_deleted_key() {
        let mut registry = Registry::seeded(None, Win95);
        let (key, _) = registry.create(LOCAL_MACHINE, "Software\\Doomed\\Child");
        let handle = registry.new_handle(key, 7);
        assert!(matches!(registry.open(handle, 7), Open::Key(k) if k == key));
        assert!(matches!(
            registry.open(handle, 8),
            Open::Error(ERROR_BADKEY)
        ));
        let doomed = registry.find(LOCAL_MACHINE, "software\\doomed").unwrap();
        registry.delete(doomed);
        assert!(matches!(
            registry.open(handle, 7),
            Open::Error(ERROR_KEY_DELETED)
        ));
        assert!(registry.close(handle, 7));
        assert!(!registry.close(handle, 7));
        assert!(matches!(registry.open(0, 7), Open::Error(ERROR_BADKEY)));
    }

    /// A string value's text, without its terminating zero.
    fn text(registry: &Registry, key: u32, name: &str) -> String {
        let data = &registry.value(key, name).unwrap().data;
        String::from_utf8(data.strip_suffix(b"\0").unwrap_or(data).to_vec()).unwrap()
    }

    #[test]
    fn a_cd_drive_is_found_as_safedisc_looks_for_it() {
        use crate::ide::{ChannelId, IdeSlot};
        let mut registry = Registry::seeded(None, Win98Se);
        registry.import(&devices(Some((3, IdeSlot::new(ChannelId::Primary, true)))));
        // Config Manager's nodes name the device keys under HKLM\Enum.
        let nodes = registry.find(DYN_DATA, r"Config Manager\Enum").unwrap();
        let cd = registry
            .key(nodes)
            .children
            .iter()
            .filter(|&&node| registry.value(node, "HardWareKey").is_some())
            .map(|&node| text(&registry, node, "HardWareKey"))
            .filter_map(|path| registry.find(LOCAL_MACHINE, &format!(r"Enum\{path}")))
            .find(|&key| registry.value(key, "Class").is_some_and(|v| v.data.starts_with(b"CDROM")))
            .unwrap();
        assert_eq!(text(&registry, cd, "CurrentDriveLetterAssignment"), "D");
        assert_eq!(text(&registry, cd, "SCSITargetID"), "1");
        assert_eq!(text(&registry, cd, "SCSILUN"), "0");
        // The instance names its controller: the primary channel's, 0F.
        let instance = registry.key(cd).name.clone();
        assert_eq!(instance, "BIOS&*PNP0600&0F10");
        let hdc = registry.find(LOCAL_MACHINE, r"Enum\BIOS\*PNP0600\0F").unwrap();
        assert_eq!(text(&registry, hdc, "Class"), "hdc");
        // A run without the drive deletes the drive's key the registry file
        // kept, and Config Manager's node, made anew each time, isn't there.
        let mut later = Registry::seeded(Some(&registry.export()), Win98Se);
        later.import(&devices(None));
        let scsi = later.find(LOCAL_MACHINE, r"Enum\SCSI").unwrap();
        assert!(later.key(scsi).children.is_empty());
        assert!(later.find(DYN_DATA, r"Config Manager\Enum").is_none());
    }

    /// The HKLM\Enum keys that Config Manager's device nodes name, for
    /// the nodes with no problem, in the nodes' order.
    fn device_keys(registry: &Registry) -> Vec<u32> {
        let Some(nodes) = registry.find(DYN_DATA, r"Config Manager\Enum") else {
            return Vec::new();
        };
        registry
            .key(nodes)
            .children
            .iter()
            .filter(|&&node| registry.value(node, "Problem").is_some_and(|v| v.data == [0; 4]))
            .filter(|&&node| registry.value(node, "HardWareKey").is_some())
            .map(|&node| text(registry, node, "HardWareKey"))
            .filter_map(|path| registry.find(LOCAL_MACHINE, &format!(r"Enum\{path}")))
            .collect()
    }

    /// The sound card and the display adapter, as Interstate '76's setup
    /// (InstallShield 3, its GETINFO.DLL) looks for them on its System
    /// Requirements page: the first MEDIA-class key under HKLM\Enum whose
    /// DeviceDesc has "Sound" in it, and the DeviceDesc of the first
    /// started device in Config Manager whose Driver has "DISPLAY" in
    /// it, in any case. Windows 98 SE in rust-dos's svga_s3 machine has
    /// the Sound Blaster 16's key under Enum\Root\*PNPB003 and the S3's
    /// under Enum\PCI, named after its PCI IDs, and the setup shows both.
    #[test]
    fn the_sound_card_and_display_adapter_are_found_as_setups_look() {
        use crate::video::adapter::Adapter;
        let s3 = r"PCI\VEN_5333&DEV_8811&SUBSYS_00000000&REV_00\BUS_00&DEV_01&FUNC_00";
        for (adapter, pci) in [(Adapter::S3, Some(s3)), (Adapter::Svga, None)] {
            let dir = std::env::temp_dir().join(format!(
                "rust-dos-registry-devices-{}-{adapter:?}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut cpu = Cpu::new(dir.clone());
            *cpu.bus.vga.adapter = adapter;
            let registry = get(&mut cpu).clone();
            let _ = std::fs::remove_dir_all(&dir);
            // HKLM\Enum's keys, depth first, as RegEnumKey walks them.
            let mut media = Vec::new();
            let mut stack = vec![registry.find(LOCAL_MACHINE, "Enum").unwrap()];
            while let Some(key) = stack.pop() {
                let class = registry.value(key, "Class").map(|v| v.text());
                if class.is_some_and(|c| c.to_ascii_uppercase().starts_with("MEDIA")) {
                    media.push(key);
                }
                stack.extend(registry.key(key).children.iter().rev());
            }
            let has = |key: u32, name: &str, part: &str| {
                registry
                    .value(key, name)
                    .is_some_and(|v| v.text().to_ascii_uppercase().contains(part))
            };
            // The setup's search for "Sound" heeds the case.
            let sound = media
                .into_iter()
                .find(|&key| {
                    let desc = registry.value(key, "DeviceDesc");
                    desc.is_some_and(|v| v.text().contains("Sound"))
                })
                .unwrap_or_else(|| panic!("{adapter:?}: no sound card"));
            assert_eq!(
                text(&registry, sound, "DeviceDesc"),
                "Sound Blaster 16 or AWE-32 or compatible"
            );
            let display = device_keys(&registry)
                .into_iter()
                .find(|&key| has(key, "Driver", "DISPLAY"))
                .unwrap_or_else(|| panic!("{adapter:?}: no display adapter"));
            let name = adapter.windows_name();
            assert_eq!(registry.value(display, "DeviceDesc").unwrap().text(), name);
            if let Some(pci) = pci {
                let key = registry.find(LOCAL_MACHINE, &format!(r"Enum\{pci}"));
                assert_eq!(key, Some(display), "{adapter:?}");
            }
            // The video memory, the VESA BIOS's 4 MB, where the S3's
            // driver has it.
            let info = r"System\CurrentControlSet\Services\Class\Display\0000\INFO";
            let info = registry.find(LOCAL_MACHINE, info).unwrap();
            let memory = &registry.value(info, "VideoMemory").unwrap().data;
            assert_eq!(memory[..], (4u32 << 20).to_le_bytes(), "{adapter:?}");
        }
        // A run with a card off the PCI bus deletes the S3's key that the
        // registry file kept, and a run with the S3 after it the VGA's.
        const STANDARD: &str = "(Standard display types)";
        let s3_ids = Some((0x8811_5333, 0, 0));
        let mut registry = Registry::seeded(None, Win98Se);
        registry.import(&cards(("S3 Trio64", STANDARD), s3_ids, 4 << 20));
        let mut later = Registry::seeded(Some(&registry.export()), Win98Se);
        later.import(&cards(("VGA", STANDARD), None, 256 << 10));
        assert!(later.find(LOCAL_MACHINE, r"Enum\PCI").is_none());
        assert!(later.find(LOCAL_MACHINE, r"Enum\Root\*PNP0900\0000").is_some());
        let mut again = Registry::seeded(Some(&later.export()), Win98Se);
        again.import(&cards(("S3 Trio64", STANDARD), s3_ids, 4 << 20));
        assert!(again.find(LOCAL_MACHINE, r"Enum\Root\*PNP0900").is_none());
        assert!(again.find(LOCAL_MACHINE, &format!(r"Enum\{s3}")).is_some());
    }

    /// A ToadForce with a preset identity has the preset card's key under
    /// Enum\PCI, named after its IDs, with its name and maker, and its
    /// name in the driver's key.
    #[test]
    fn a_toadforce_preset_names_its_card_in_the_device_keys() {
        use crate::video::adapter::Adapter;
        use crate::win32::identity::ToadForceIdentity;
        let dir = crate::test_dir::path("registry-identity");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        *cpu.bus.vga.adapter = Adapter::ToadForce;
        cpu.bus.toadforce_identity = ToadForceIdentity::GeForce4Mx;
        let registry = get(&mut cpu).clone();
        let _ = std::fs::remove_dir_all(&dir);
        let key = r"Enum\PCI\VEN_10DE&DEV_0171&SUBSYS_00000000&REV_A3\BUS_00&DEV_01&FUNC_00";
        let key = registry.find(LOCAL_MACHINE, key).expect("the GeForce4 MX's key");
        assert_eq!(text(&registry, key, "DeviceDesc"), "NVIDIA GeForce4 MX 440");
        assert_eq!(text(&registry, key, "Mfg"), "NVIDIA");
        let driver = r"System\CurrentControlSet\Services\Class\Display\0000";
        let driver = registry.find(LOCAL_MACHINE, driver).unwrap();
        assert_eq!(text(&registry, driver, "DriverDesc"), "NVIDIA GeForce4 MX 440");
    }

    /// A registration file of Windows 3.1's REGEDIT, as Video for
    /// Windows 1.1's MPLAYER.REG has it: each line sets a key's default
    /// value, `= ` with nothing after it the empty string; comment lines
    /// name no key, and a line of a tree other than HKEY_CLASSES_ROOT is
    /// left out.
    #[test]
    fn a_windows_31_file_sets_default_values() {
        let file = [
            "REGEDIT",
            r"HKEY_CLASSES_ROOT\mplayer = Media Clip",
            r"HKEY_CLASSES_ROOT\mplayer\protocol\StdFileEditing\PackageObjects = ",
            r"HKEY_CLASSES_ROOT\mplayer\shell\open\command = mplayer.exe /play %1",
            "",
            ";OLE2 Compatibility entries.",
            "// a comment",
            r"HKEY_CLASSES_ROOT\MPlayer\CLSID = {0003000E-0000-0000-C000-000000000046}",
            r"HKEY_CLASSES_ROOT\.avi = mplayer",
            r"HKEY_LOCAL_MACHINE\Software\Win31 = no such tree in 3.1",
        ]
        .join("\r\n");
        assert_eq!(script_kind(&file), Some(Script::Win31));
        assert_eq!(script_kind("REGEDIT4\r\n"), Some(Script::Regedit4));
        assert_eq!(script_kind("[HKEY_USERS\\x]\r\n"), None);
        let mut registry = Registry::seeded(None, Win95);
        registry.import_win31(&file);
        let classes = registry.find(LOCAL_MACHINE, r"Software\Classes").unwrap();
        let default = |path: &str| {
            let key = registry.find(classes, path).unwrap();
            registry.value(key, "").unwrap().data.clone()
        };
        assert_eq!(default("mplayer"), b"Media Clip\0");
        let objects = r"mplayer\protocol\StdFileEditing\PackageObjects";
        assert_eq!(default(objects), b"\0");
        let command = r"mplayer\shell\open\command";
        assert_eq!(default(command), b"mplayer.exe /play %1\0");
        let clsid = b"{0003000E-0000-0000-C000-000000000046}\0";
        assert_eq!(default(r"mplayer\CLSID"), clsid);
        assert_eq!(default(".avi"), b"mplayer\0");
        let comment = registry.find(classes, ";OLE2 Compatibility entries.");
        assert!(comment.is_none());
        assert!(registry.find(LOCAL_MACHINE, r"Software\Win31").is_none());
    }

    /// REGEDIT /e of a branch names its keys from the tree's full name,
    /// whatever the case the path was given in.
    #[test]
    fn a_branch_exports_under_its_trees_full_name() {
        let mut registry = Registry::seeded(None, Win95);
        registry.import_win31("REGEDIT\r\nHKEY_CLASSES_ROOT\\Clip\\shell = Play\r\n");
        let out = registry.export_branch("hkcr\\CLIP").unwrap();
        assert_eq!(
            out,
            "REGEDIT4\r\n\r\n[HKEY_CLASSES_ROOT\\Clip]\r\n\
             \r\n[HKEY_CLASSES_ROOT\\Clip\\shell]\r\n@=\"Play\"\r\n"
        );
        assert!(registry.export_branch("HKEY_CLASSES_ROOT\\None").is_none());
        assert!(registry.export_branch("HKEY_NOWHERE").is_none());
    }

    /// Setting a value to the type and data it already has leaves the
    /// registry as it was, so there is nothing to save. A new value, and
    /// one given other data or another type, are changes.
    #[test]
    fn a_value_set_to_what_it_holds_is_no_change() {
        let mut registry = Registry::seeded(None, Win98Se);
        let (key, _) = registry.create(USERS, r".Default\Software\Test");
        let mut changes = |name: &str, kind: u32, data: &[u8]| {
            registry.dirty = false;
            registry.set_value(key, name, kind, data.to_vec());
            registry.dirty
        };
        assert!(changes("Scene", REG_SZ, b"1\0"), "a new value");
        assert!(!changes("Scene", REG_SZ, b"1\0"), "the same data");
        assert!(!changes("SCENE", REG_SZ, b"1\0"), "the name's case");
        assert!(changes("Scene", REG_SZ, b"2\0"), "other data");
        assert!(changes("Scene", REG_BINARY, b"2\0"), "another type");
        assert!(!changes("Scene", REG_BINARY, b"2\0"), "the same again");
    }

    /// Set the value Scene of a key of the user's to `text`, as a program
    /// does with RegSetValueEx.
    fn set_scene(cpu: &mut Cpu, text: &str) {
        let registry = get(cpu);
        let (key, _) = registry.create(USERS, r".Default\Software\Test");
        let data = format!("{text}\0").into_bytes();
        registry.set_value(key, "Scene", REG_SZ, data);
    }

    /// After a close's save failed, closing a key tries again only once a
    /// value is set, also one set to the data it has, or something else
    /// changes. A flush and the end of the last process always try. After
    /// a change that is saved at once, as REGEDIT's import is, failed to
    /// save, the next close tries once.
    #[test]
    fn a_failed_save_is_tried_again_after_a_set_or_at_a_flush() {
        let dir = crate::test_dir::path("registry-failed-save");
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("REGISTRY.REG");
        // A folder of that name can't be replaced with a file.
        let block = || std::fs::create_dir_all(&file).unwrap();
        let unblock = || std::fs::remove_dir(&file).unwrap();
        let read = || crate::dosstr::from_bytes(&std::fs::read(&file).unwrap());
        let saved = |text: &str| read().contains(text);
        block();
        let mut cpu = Cpu::new(dir.clone());
        set_scene(&mut cpu, "1");
        save(&mut cpu);
        unblock();
        save(&mut cpu);
        assert!(!file.exists(), "a close alone doesn't try again");
        set_scene(&mut cpu, "1");
        save(&mut cpu);
        assert!(saved("\"Scene\"=\"1\""), "a set to the same data does");

        std::fs::remove_file(&file).unwrap();
        block();
        set_scene(&mut cpu, "2");
        save(&mut cpu);
        unblock();
        flush(&mut cpu);
        assert!(saved("\"Scene\"=\"2\""), "so does a flush");

        // A new key, a deleted value and a deleted key.
        let test = r".Default\Software\Test";
        let changes: [&dyn Fn(&mut Registry); 3] = [
            &|r| assert!(r.create(USERS, &format!(r"{test}\Sub")).1),
            &|r| assert!(r.delete_value(r.find(USERS, test).unwrap(), "Scene")),
            &|r| r.delete(r.find(USERS, &format!(r"{test}\Sub")).unwrap()),
        ];
        for (i, change) in changes.iter().enumerate() {
            std::fs::remove_file(&file).unwrap();
            block();
            set_scene(&mut cpu, &format!("change {i}"));
            save(&mut cpu);
            unblock();
            change(get(&mut cpu));
            save(&mut cpu);
            assert!(file.exists(), "a close after change {i} tries again");
        }

        // With a process, so that the registry stays after the import.
        cpu.bus.win32.processes.push(Default::default());
        let import = |cpu: &mut Cpu, text: &str| {
            let key = r"HKEY_CURRENT_USER\Software\Test";
            let script = format!("REGEDIT4\r\n\r\n[{key}]\r\n\"Scene\"=\"{text}\"\r\n");
            assert!(import_script(cpu, &script));
        };
        std::fs::remove_file(&file).unwrap();
        block();
        import(&mut cpu, "3");
        unblock();
        save(&mut cpu);
        assert!(saved("\"Scene\"=\"3\""), "a close after a failed import");

        std::fs::remove_file(&file).unwrap();
        block();
        import(&mut cpu, "4");
        save(&mut cpu);
        unblock();
        save(&mut cpu);
        assert!(!file.exists(), "only the first close after it tries");
        cpu.bus.win32.processes.clear();
        process_ended(&mut cpu, 0);
        assert!(saved("\"Scene\"=\"4\""), "the last process's end does");
    }

    /// The file can have been written since a state was saved. Once the
    /// state is loaded, a value set to what it holds is saved, so that
    /// the file has it too. After that save, such a set is no change.
    #[test]
    fn a_value_set_after_a_state_loads_is_saved() {
        use crate::savestate::{Reader, State, Writer};
        let dir = crate::test_dir::path("registry-loaded-state");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("REGISTRY.REG");
        let read = || crate::dosstr::from_bytes(&std::fs::read(&file).unwrap());
        let saved = |text: &str| read().contains(text);
        let mut cpu = Cpu::new(dir.clone());
        set_scene(&mut cpu, "1");
        save(&mut cpu);
        let mut state = Writer::new();
        State::save(&cpu.bus.win32.registry, &mut state);
        set_scene(&mut cpu, "2");
        save(&mut cpu);
        assert!(saved("\"Scene\"=\"2\""));

        // As `Bus::load_state` loads the W32 section.
        cpu.bus.win32.reset();
        let mut state = Reader::new(&state.buf);
        State::load(&mut cpu.bus.win32.registry, &mut state).unwrap();
        // A program's first registry call after the load puts the
        // printer's keys in again, which the state already has.
        get(&mut cpu);
        save(&mut cpu);
        assert!(saved("\"Scene\"=\"2\""), "the load itself changes nothing");
        set_scene(&mut cpu, "1");
        save(&mut cpu);
        assert!(saved("\"Scene\"=\"1\""), "the file has the value set");

        std::fs::remove_file(&file).unwrap();
        set_scene(&mut cpu, "1");
        save(&mut cpu);
        assert!(!file.exists(), "the same again is no change");

        // A state saved after a failed save still has the change to save.
        // A folder of that name can't be replaced with a file.
        std::fs::create_dir_all(&file).unwrap();
        set_scene(&mut cpu, "3");
        save(&mut cpu);
        let mut state = Writer::new();
        State::save(&cpu.bus.win32.registry, &mut state);
        std::fs::remove_dir(&file).unwrap();
        cpu.bus.win32.reset();
        let mut state = Reader::new(&state.buf);
        State::load(&mut cpu.bus.win32.registry, &mut state).unwrap();
        save(&mut cpu);
        assert!(saved("\"Scene\"=\"3\""), "the next close tries again");
    }
}
