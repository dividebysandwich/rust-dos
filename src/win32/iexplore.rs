//! C:\Program Files\Internet Explorer\IEXPLORE.EXE. Windows 98 SE has
//! Internet Explorer 5 there, file version 5.00.2614.3500, and its App
//! Paths key names it by its DOS names, `C:\PROGRA~1\INTERN~1\iexplore.exe`,
//! with `Path` `C:\PROGRA~1\INTERN~1;` (`fixtures/probe-iexplore-exe`).
//! Setups find the browser through that key: the Intel Indeo 5.11 setup on
//! F1 World Grand Prix's CD reads it, puts its plugin in the folder's
//! Plugins folder, and installs its DirectShow filter only when the file's
//! version is 4.71.913.4 or later (#4545). Under `windows_version=98` the
//! file and the key are 98 SE's too, as Internet Explorer's registry key
//! is there (registry.rs), which no probe covers (#4333). Under 95 neither
//! is there, as the built-in Windows 95 has none of the files of OSR2.5's
//! Internet Explorer 4.
//!
//! On Windows 98 SE the Internet Explorer a program starts opens its window
//! and runs until the window is closed, then ends with exit code 0 (the
//! probe). The built-in Windows has no browser window of its own: the
//! WebBrowser control (shdocvw) lives in a program's window, and opening a
//! page in a window of its own is #4461's. So this program opens nothing
//! and ends at once with exit code 0, as Explorer here ends without its
//! folder window (explorer.rs). The file is a PE image the emulator builds
//! (`file`), with the version resource GetFileVersionInfo reads (verdll.rs),
//! shown in its folder as WORDPAD.EXE is in Accessories (dll_files.rs); the
//! boot makes the folder and its Plugins folder (boot.rs).

use rust_dos_pe::{self as pe, Builder, Imp};

/// Where the program is loaded.
const BASE: u32 = 0x40_0000;

/// The exit code of Windows 98 SE's Internet Explorer once its window is
/// closed.
const EXIT_CODE: u8 = 0;

/// RT_VERSION, the version resource's name, and the language it is in.
const RT_VERSION: u16 = 16;
const VS_VERSION_INFO: u16 = 1;
const LANG_ENGLISH_US: u16 = 0x0409;

/// The folder of Internet Explorer on Windows 98 and 98 SE.
pub(super) const DIR: &str = "C:\\Program Files\\Internet Explorer";

/// The folder in it where browser plugins go.
pub(super) const PLUGINS_DIR: &str = "C:\\Program Files\\Internet Explorer\\PLUGINS";

/// The program's file.
pub fn file(bus: &crate::bus::Bus) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let iat = b.imports(&[("KERNEL32.DLL", &[Imp::Name("ExitProcess")])]);
    let mut code = vec![0x6A, EXIT_CODE]; // push EXIT_CODE
    code.extend_from_slice(&[0xFF, 0x15]); // call [ExitProcess]
    code.extend_from_slice(&iat[0][0].to_le_bytes());
    let text_rva = b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(text_rva);
    let windows = super::version::shown(&bus.win32);
    let version = super::verdll::builtin_program_version("IEXPLORE.EXE", windows);
    b.resource(RT_VERSION, VS_VERSION_INFO, LANG_ENGLISH_US, &version);
    b.build()
}
