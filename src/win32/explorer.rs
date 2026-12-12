//! C:\WINDOWS\EXPLORER.EXE. Every Windows 95 and 98 has it in the Windows
//! folder, and setups start it on the Start menu folder they made, as
//! Business Tycoon's Wise setup does with ShellExecuteExA("EXPLORER.EXE",
//! the folder). Without the file that call fails and the setup ends on
//! "Could not execute the external program EXPLORER.EXE".
//!
//! On Windows 98 SE the Explorer a program starts hands the folder to the
//! shell's Explorer, which opens its window, and ends at once with exit
//! code 1, whether or not the folder is there
//! (`fixtures/probe-explorer-exe`). The built-in Windows shows no folder
//! windows, as a folder ShellExecute opens shows none
//! (`shell32::exec::open_folder`), so its Explorer only ends, with the
//! same exit code. The file is a PE image the emulator builds (`file`),
//! shown in the Windows folder with NOTEPAD.EXE (dll_files.rs).

use rust_dos_pe::{self as pe, Builder, Imp};

/// Where the program is loaded.
const BASE: u32 = 0x40_0000;

/// The exit code of Windows 98 SE's Explorer started on a folder.
const EXIT_CODE: u8 = 1;

/// The program's file.
pub fn file() -> Vec<u8> {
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
    b.build()
}
