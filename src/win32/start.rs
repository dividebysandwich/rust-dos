//! C:\WINDOWS\COMMAND\START.EXE, which starts a program from a batch file
//! or the DOS prompt: `START [/M] [/MAX] [/R] [/W] program [parameters]`,
//! with the longer /MIN, /RESTORED and /WAIT too.
//!
//! On Windows 98 SE (cases b5 and st1 to st5 of
//! fixtures/probe-dos-starts-windows) it starts what ShellExecuteEx does, a
//! console program, a DOS program and a batch file in a console of their
//! own, and ends at once with 0, or with /W once the program has ended, with
//! its exit code. A batch file or a DOS program gets the system's
//! environment, the others START's own. For a program that isn't there and
//! for a switch it doesn't know it ends with 255.
//!
//! The file is a console program that the emulator builds (`file`), as
//! RUNDLL32.EXE's (rundll32.rs). It calls StartMain, a function that USER32
//! has and doesn't export, writes the message that this leaves and waits for
//! the process it gives.

use crate::cpu::Cpu;
use rust_dos_pe::{self as pe, Builder, Imp};

/// Where the program is loaded.
const BASE: u32 = 0x40_0000;

/// The program's data, by offset: its exit code, the length of the message,
/// a word for WriteFile, and the message.
const D_CODE: u32 = 0;
const D_LENGTH: u32 = 4;
const D_WRITTEN: u32 = 8;
const D_TEXT: u32 = 12;
const TEXT_SIZE: u32 = 512;
const DATA_SIZE: u32 = D_TEXT + TEXT_SIZE;

/// The exit code for what it can't do.
const FAILED: u32 = 255;

const SW_SHOWNORMAL: u32 = 1;
const SW_SHOWMAXIMIZED: u32 = 3;
const SW_SHOWMINNOACTIVE: u32 = 7;

/// The file of START.EXE.
pub fn file(bus: &crate::bus::Bus) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let kernel32 = [
        Imp::Name("ExitProcess"),
        Imp::Name("GetStdHandle"),
        Imp::Name("WriteFile"),
        Imp::Name("WaitForSingleObject"),
        Imp::Name("GetExitCodeProcess"),
    ];
    // USER32 has StartMain, so it has to be there.
    let user32 = [Imp::Name("MessageBoxA")];
    let iat = b.imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)]);
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let data = BASE + b.section_sized(".data", &[], DATA_SIZE, flags);
    let main = super::user32::address_for_new(bus, "StartMain");
    let text_rva = b.section(
        ".text",
        &code(data, main, &iat[0]),
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(text_rva);
    b.build()
}

/// The program's code, with StartMain at `main`, its data at `data` and
/// KERNEL32's functions through `iat`.
fn code(data: u32, main: u32, iat: &[u32]) -> Vec<u8> {
    let mut code: Vec<u8> = Vec::new();
    let mut op = |bytes: &[u8], value: Option<u32>| {
        code.extend_from_slice(bytes);
        code.extend(value.into_iter().flat_map(u32::to_le_bytes));
    };
    op(&[0x68], Some(data)); // push data
    op(&[0xB8], Some(main)); // mov eax, StartMain
    op(&[0xFF, 0xD0], None); // call eax
    op(&[0x89, 0xC6], None); // mov esi, eax: the process
    op(&[0x6A, 0], None); // push 0
    op(&[0x68], Some(data + D_WRITTEN)); // push written
    op(&[0xFF, 0x35], Some(data + D_LENGTH)); // push [length]
    op(&[0x68], Some(data + D_TEXT)); // push text
    op(&[0x6A, 0xF4], None); // push STD_ERROR_HANDLE
    op(&[0xFF, 0x15], Some(iat[1])); // call [GetStdHandle]
    op(&[0x50], None); // push eax
    op(&[0xFF, 0x15], Some(iat[2])); // call [WriteFile]
    op(&[0x85, 0xF6], None); // test esi, esi
    op(&[0x74, 21], None); // jz end
    op(&[0x6A, 0xFF], None); // push INFINITE
    op(&[0x56], None); // push esi
    op(&[0xFF, 0x15], Some(iat[3])); // call [WaitForSingleObject]
    op(&[0x68], Some(data + D_CODE)); // push code
    op(&[0x56], None); // push esi
    op(&[0xFF, 0x15], Some(iat[4])); // call [GetExitCodeProcess]
    op(&[0xFF, 0x35], Some(data + D_CODE)); // end: push [code]
    op(&[0xFF, 0x15], Some(iat[0])); // call [ExitProcess]
    code
}

/// What a command line asks for.
#[derive(Debug, PartialEq, Eq)]
struct Command {
    file: String,
    parameters: String,
    show: u32,
    wait: bool,
}

/// The command line `line`, without START's own name; or the message for
/// one that START can't carry out.
fn parse(line: &str) -> Result<Command, String> {
    let (mut show, mut wait) = (SW_SHOWNORMAL, false);
    let mut rest = line.trim_start();
    while let Some(switch) = rest.strip_prefix('/') {
        let end = switch.find([' ', '\t', '/']).unwrap_or(switch.len());
        match switch[..end].to_ascii_uppercase().as_str() {
            "M" | "MIN" | "MINIMIZED" => show = SW_SHOWMINNOACTIVE,
            "MAX" | "MAXIMIZED" => show = SW_SHOWMAXIMIZED,
            "R" | "RESTORED" => show = SW_SHOWNORMAL,
            "W" | "WAIT" => wait = true,
            other => return Err(format!("START has no switch /{other}.")),
        }
        rest = switch[end..].trim_start();
    }
    let (file, parameters) = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => rest.split_at(rest.find([' ', '\t']).unwrap_or(rest.len())),
    };
    if file.is_empty() {
        return Err("START [/MIN | /MAX | /R] [/W] program [parameters]".to_string());
    }
    Ok(Command {
        file: file.to_string(),
        // The blank before a redirection stays (case c9 of
        // fixtures/probe-dos-starts-windows).
        parameters: parameters.trim_start().to_string(),
        show,
        wait,
    })
}

/// StartMain(data): starts what the command line says, and leaves the exit
/// code and a message in `data`. The process's handle, if START waits for
/// it, or 0.
pub fn main(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data = args[0];
    let line = super::rundll32::command_line(cpu);
    // Its own name comes first, in quotes if it has a blank.
    let line = line.trim_start();
    let own = match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map_or("", |(_, rest)| rest),
        None => line.find([' ', '\t']).map_or("", |at| &line[at..]),
    };
    let started = parse(own).and_then(|command| {
        let (file, parameters) = (&command.file, &command.parameters);
        super::shell32::start(cpu, file, parameters, command.show)
            .map(|process| process.filter(|_| command.wait))
            .map_err(|error| format!("START can't start {file} (error {error})."))
    });
    let process = match started {
        Ok(process) => process.unwrap_or(0),
        Err(message) => {
            let mut text = crate::dosstr::to_bytes(&message);
            text.truncate(TEXT_SIZE as usize - 2);
            text.extend_from_slice(b"\r\n");
            cpu.bus.guest_write_32(data + D_CODE, FAILED);
            cpu.bus.guest_write_32(data + D_LENGTH, text.len() as u32);
            cpu.bus.guest_write_bytes(data + D_TEXT, &text);
            0
        }
    };
    Some(process)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The switches in either length and case, the program's name with and
    /// without quotes, and what follows it.
    #[test]
    fn command_lines() {
        let command = |file: &str, parameters: &str, show, wait| {
            Ok(Command {
                file: file.to_string(),
                parameters: parameters.to_string(),
                show,
                wait,
            })
        };
        assert_eq!(parse(" GAME 1 /W"), command("GAME", "1 /W", 1, false));
        assert_eq!(parse(" /w /Min GAME"), command("GAME", "", 7, true));
        assert_eq!(
            parse(" /max/wait \"C:\\My Game\\GAME.EXE\"  -x"),
            command("C:\\My Game\\GAME.EXE", "-x", 3, true)
        );
        assert_eq!(parse(" /W CHC c9 0 5 "), command("CHC", "c9 0 5 ", 1, true));
        assert!(parse(" /Q GAME").is_err());
        assert!(parse(" /W").is_err());
    }
}
