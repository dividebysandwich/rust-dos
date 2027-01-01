//! C:\WINDOWS\RUNDLL32.EXE, which runs a function of a DLL from a
//! command line: The Tone Rebellion's "View History" shortcut plays the
//! game's intro with `RunDll32.exe amovie.ocx,RunDll D:\thing2\intro.avi`.
//! Every Windows 95 and 98 has it in the Windows folder, so a setup that
//! gives IShellLinkA::SetPath the bare name finds it there.
//!
//! Its command line is `rundll32 dllname,entrypoint arguments`. It loads
//! the DLL with LoadLibraryA, finds the entry point with GetProcAddress
//! and calls it as `void CALLBACK Entry(HWND hwnd, HINSTANCE hinst,
//! LPSTR cmdline, int nCmdShow)`: a hidden window of its own, the DLL's
//! instance, the text after the entry point's name and the blanks that
//! follow it, and the show state the program was started with
//! (SW_SHOWDEFAULT when its STARTUPINFO asks for none, as a C program's
//! WinMain gets). Then it destroys the window, frees the DLL and ends
//! with exit code 0. The DLL's name and the entry point's end at a
//! blank or a comma, and a name in quotes can hold either. Wine's
//! RUNDLL32 reads the common forms the same way: the name, a comma or
//! blanks, the entry point. A DLL that doesn't load, or an entry point
//! that isn't there, gets a message box and the program ends.
//!
//! The file is a PE image the emulator builds (`file`), shown in the
//! Windows folder with NOTEPAD.EXE (dll_files.rs). As REGSVR32.EXE's
//! (regsvr32.rs), its code is a loop around Rundll32Main, a function of
//! USER32 that USER32 doesn't export: each call takes the result of the
//! step before and says which step the program takes next (`Step`), and
//! the program takes it. The DLL's code runs in the program's own
//! process, as on Windows.

use crate::cpu::Cpu;
use rust_dos_pe::{self as pe, Builder, Imp};

/// Where the program is loaded.
const BASE: u32 = 0x40_0000;

/// The program's data, by offset: what Rundll32Main keeps between its
/// calls, and what the program's steps read.
const D_STEP: u32 = 0;
/// The DLL's module handle, once it is loaded.
const D_MODULE: u32 = 4;
/// The entry point's address.
const D_PROC: u32 = 8;
/// The hidden window.
const D_HWND: u32 = 12;
/// The entry point's nCmdShow.
const D_SHOW: u32 = 16;
/// The DLL's name, ANSI.
const D_DLL: u32 = 20;
const DLL_SIZE: u32 = 260;
/// The entry point's name.
const D_ENTRY: u32 = D_DLL + DLL_SIZE;
const ENTRY_SIZE: u32 = 256;
/// The command line the entry point gets.
const D_ARGS: u32 = D_ENTRY + ENTRY_SIZE;
const ARGS_SIZE: u32 = 4096;
/// The hidden window's class, "STATIC", and its title.
const D_CLASS: u32 = D_ARGS + ARGS_SIZE;
const CLASS_SIZE: u32 = 16;
const D_CAPTION: u32 = D_CLASS + CLASS_SIZE;
const CAPTION_SIZE: u32 = 16;
const D_TEXT: u32 = D_CAPTION + CAPTION_SIZE;
const TEXT_SIZE: u32 = 1024;
const DATA_SIZE: u32 = D_TEXT + TEXT_SIZE;

/// The caption of the message boxes and the hidden window's title.
const CAPTION: &str = "RUNDLL";

const MB_ICONERROR: u32 = 0x10;
const SW_SHOWDEFAULT: u32 = 10;

/// What the program does next, as Rundll32Main returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Step {
    /// ExitProcess(0).
    Exit = 0,
    /// LoadLibraryA of the DLL's name.
    Load = 1,
    /// GetProcAddress of the entry point's name in the DLL.
    Find = 2,
    /// CreateWindowExA of the hidden window.
    Window = 3,
    /// The entry point, with its four arguments.
    Call = 4,
    /// MessageBoxA with the caption and text.
    Message = 5,
    DestroyWindow = 6,
    FreeLibrary = 7,
}

/// Where Rundll32Main is in its work, kept in the data between calls.
mod stage {
    pub const START: u32 = 0;
    pub const LOADED: u32 = 1;
    pub const FOUND: u32 = 2;
    pub const WINDOW: u32 = 3;
    pub const CALLED: u32 = 4;
    pub const DESTROYED: u32 = 5;
    pub const SHOWN: u32 = 6;
    pub const FREED: u32 = 7;
}

/// The file of RUNDLL32.EXE: a program for the GUI subsystem that calls
/// Rundll32Main(data, result) and takes the step it returns, with the
/// step's result in the next call, until the step is ExitProcess.
pub fn file(bus: &crate::bus::Bus) -> Vec<u8> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let kernel32 = [
        Imp::Name("ExitProcess"),
        Imp::Name("LoadLibraryA"),
        Imp::Name("GetProcAddress"),
        Imp::Name("FreeLibrary"),
    ];
    let user32 = [
        Imp::Name("MessageBoxA"),
        Imp::Name("CreateWindowExA"),
        Imp::Name("DestroyWindow"),
    ];
    let iat = b.imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)]);
    let imp = Imports {
        exit: iat[0][0],
        load: iat[0][1],
        find: iat[0][2],
        free: iat[0][3],
        message_box: iat[1][0],
        create: iat[1][1],
        destroy: iat[1][2],
    };
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let data = BASE + b.section_sized(".data", &[], DATA_SIZE, flags);
    let main = super::user32::address_for_new(bus, "Rundll32Main");
    let text_rva = b.section(
        ".text",
        &code(data, main, imp),
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(text_rva);
    b.build()
}

/// The import address table slots the program calls through.
struct Imports {
    exit: u32,
    load: u32,
    find: u32,
    free: u32,
    message_box: u32,
    create: u32,
    destroy: u32,
}

/// The program's code: the loop around Rundll32Main at `main`, with its
/// data at `data`.
fn code(data: u32, main: u32, imp: Imports) -> Vec<u8> {
    let mut code: Vec<u8> = Vec::new();
    let op = |code: &mut Vec<u8>, bytes: &[u8], value: Option<u32>| {
        code.extend_from_slice(bytes);
        if let Some(v) = value {
            code.extend_from_slice(&v.to_le_bytes());
        }
    };
    // The step's result goes to the next call; the first has 0.
    op(&mut code, &[0x31, 0xC0], None); // xor eax, eax
    let top = code.len();
    op(&mut code, &[0x50], None); // push eax
    op(&mut code, &[0x68], Some(data)); // push data
    op(&mut code, &[0xB8], Some(main)); // mov eax, Rundll32Main
    op(&mut code, &[0xFF, 0xD0], None); // call eax
    // A step for each value of eax, each ending with a jump to `top`.
    let mut steps: Vec<(Step, Vec<u8>)> = Vec::new();
    let mut s = Vec::new();
    op(&mut s, &[0x6A, 0], None); // push 0
    op(&mut s, &[0xFF, 0x15], Some(imp.exit)); // call [ExitProcess]
    steps.push((Step::Exit, s));
    let mut s = Vec::new();
    op(&mut s, &[0x68], Some(data + D_DLL)); // push name
    op(&mut s, &[0xFF, 0x15], Some(imp.load)); // call [LoadLibraryA]
    steps.push((Step::Load, s));
    let mut s = Vec::new();
    op(&mut s, &[0x68], Some(data + D_ENTRY)); // push entry
    op(&mut s, &[0xFF, 0x35], Some(data + D_MODULE)); // push dword [module]
    op(&mut s, &[0xFF, 0x15], Some(imp.find)); // call [GetProcAddress]
    steps.push((Step::Find, s));
    let mut s = Vec::new();
    // CreateWindowExA(0, "STATIC", "RUNDLL", 0, 0, 0, 0, 0, no parent,
    // no menu, the program's instance, no parameter): not WS_VISIBLE.
    op(&mut s, &[0x6A, 0], None); // push 0: parameter
    op(&mut s, &[0x68], Some(BASE)); // push instance
    // push 0, seven times: menu, parent, height, width, y, x, style.
    for _ in 0..7 {
        op(&mut s, &[0x6A, 0], None);
    }
    op(&mut s, &[0x68], Some(data + D_CAPTION)); // push title
    op(&mut s, &[0x68], Some(data + D_CLASS)); // push class
    op(&mut s, &[0x6A, 0], None); // push 0: extended style
    op(&mut s, &[0xFF, 0x15], Some(imp.create)); // call [CreateWindowExA]
    steps.push((Step::Window, s));
    let mut s = Vec::new();
    // The entry point is CALLBACK, but the stack is put back after it in
    // case it isn't.
    op(&mut s, &[0x89, 0xE6], None); // mov esi, esp
    op(&mut s, &[0xFF, 0x35], Some(data + D_SHOW)); // push dword [show]
    op(&mut s, &[0x68], Some(data + D_ARGS)); // push args
    op(&mut s, &[0xFF, 0x35], Some(data + D_MODULE)); // push dword [module]
    op(&mut s, &[0xFF, 0x35], Some(data + D_HWND)); // push dword [hwnd]
    op(&mut s, &[0xFF, 0x15], Some(data + D_PROC)); // call [proc]
    op(&mut s, &[0x89, 0xF4], None); // mov esp, esi
    steps.push((Step::Call, s));
    let mut s = Vec::new();
    op(&mut s, &[0x6A, MB_ICONERROR as u8], None); // push type
    op(&mut s, &[0x68], Some(data + D_CAPTION)); // push caption
    op(&mut s, &[0x68], Some(data + D_TEXT)); // push text
    op(&mut s, &[0x6A, 0], None); // push 0: no owner
    op(&mut s, &[0xFF, 0x15], Some(imp.message_box)); // call [MessageBoxA]
    steps.push((Step::Message, s));
    let mut s = Vec::new();
    op(&mut s, &[0xFF, 0x35], Some(data + D_HWND)); // push dword [hwnd]
    op(&mut s, &[0xFF, 0x15], Some(imp.destroy)); // call [DestroyWindow]
    steps.push((Step::DestroyWindow, s));
    let mut s = Vec::new();
    op(&mut s, &[0xFF, 0x35], Some(data + D_MODULE)); // push dword [module]
    op(&mut s, &[0xFF, 0x15], Some(imp.free)); // call [FreeLibrary]
    steps.push((Step::FreeLibrary, s));
    // The dispatch: cmp eax, step; je its code (rel32), for each step.
    let dispatch_len = steps.len() * (5 + 6);
    let mut at = code.len() + dispatch_len;
    let mut bodies = Vec::new();
    for (step, body) in &steps {
        let here = code.len();
        op(&mut code, &[0x3D], Some(*step as u32)); // cmp eax, step
        let rel = at as i64 - (here + 5 + 6) as i64;
        op(&mut code, &[0x0F, 0x84], Some(rel as i32 as u32)); // je body
        at += body.len() + 5;
        bodies.push(body);
    }
    for body in bodies {
        code.extend_from_slice(body);
        // jmp top (rel32), with the step's result in eax.
        let rel = top as i64 - (code.len() + 5) as i64;
        op(&mut code, &[0xE9], Some(rel as i32 as u32));
    }
    code
}

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Command {
    dll: String,
    entry: String,
    /// The entry point's command line.
    args: String,
}

/// Whether `c` ends a name: a blank or a comma.
fn ends_name(c: char) -> bool {
    matches!(c, ' ' | '\t' | ',')
}

/// The next name of `line`: what is in quotes, or up to a blank or a
/// comma, and the rest after it.
fn next_name(line: &str) -> (String, &str) {
    let line = line.trim_start_matches(ends_name);
    if let Some(quoted) = line.strip_prefix('"') {
        let end = quoted.find('"').unwrap_or(quoted.len());
        let rest = quoted.get(end + 1..).unwrap_or("");
        return (quoted[..end].to_string(), rest);
    }
    let end = line.find(ends_name).unwrap_or(line.len());
    (line[..end].to_string(), &line[end..])
}

/// The command the command line `line` gives, the program's name first;
/// none when it names no DLL.
fn parse(line: &str) -> Option<Command> {
    // The program's name, in quotes or up to a blank.
    let line = line.trim_start();
    let rest = match line.strip_prefix('"') {
        Some(quoted) => quoted.find('"').map_or("", |end| &quoted[end + 1..]),
        None => line.find([' ', '\t']).map_or("", |end| &line[end..]),
    };
    let (dll, rest) = next_name(rest);
    if dll.is_empty() {
        return None;
    }
    let (entry, rest) = next_name(rest);
    // The blank that ended the entry point's name, and those after it.
    let args = rest.trim_start_matches([' ', '\t']).to_string();
    Some(Command { dll, entry, args })
}

/// The program's data, read and written field by field.
struct Data(u32);

impl Data {
    fn get(&self, cpu: &mut Cpu, offset: u32) -> u32 {
        cpu.bus.guest_read_32(self.0 + offset)
    }

    fn set(&self, cpu: &mut Cpu, offset: u32, value: u32) {
        cpu.bus.guest_write_32(self.0 + offset, value);
    }

    /// Put `text`, ended by a zero, at `offset`, cut to fit `size`.
    fn put(&self, cpu: &mut Cpu, offset: u32, size: u32, text: &str) {
        let mut bytes = crate::dosstr::to_bytes(text);
        bytes.truncate(size as usize - 1);
        bytes.push(0);
        cpu.bus.guest_write_bytes(self.0 + offset, &bytes);
    }

    fn text(&self, cpu: &mut Cpu, offset: u32, size: u32) -> String {
        let bytes = cpu.bus.guest_read_asciiz(self.0 + offset, size as usize);
        crate::dosstr::from_bytes(&bytes)
    }
}

/// The program's command line.
pub(super) fn command_line(cpu: &mut Cpu) -> String {
    match crate::win32::process(cpu).command_line {
        0 => String::new(),
        at => {
            let bytes = cpu.bus.guest_read_asciiz(at, 0x1_0000);
            crate::dosstr::from_bytes(&bytes)
        }
    }
}

/// The show state the program was started with: STARTUPINFO's
/// wShowWindow with STARTF_USESHOWWINDOW, else SW_SHOWDEFAULT.
fn show_state(cpu: &mut Cpu) -> u32 {
    let startup = &crate::win32::process(cpu).startup;
    super::kernel32::startup_show(startup).map_or(SW_SHOWDEFAULT, u32::from)
}

/// Rundll32Main(data, result): the next step of RUNDLL32's work, given
/// the result of the step before (`Step`).
pub fn main(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (d, result) = (Data(args[0]), args[1]);
    let step = match d.get(cpu, D_STEP) {
        stage::START => start(cpu, &d),
        stage::LOADED => {
            if result == 0 {
                let dll = d.text(cpu, D_DLL, DLL_SIZE);
                let error = crate::win32::last_error(cpu);
                cpu.bus.log_string(&format!(
                    "[W32] RUNDLL32: {} doesn't load (error {})",
                    dll, error
                ));
                // Why, in the system's words for LoadLibraryA's error: a
                // DLL that is there can fail too, as when its DllMain
                // returns FALSE.
                let text = match super::kernel32::system_text(error) {
                    Some(why) => format!("Error loading {dll}\n{why}"),
                    None => format!("Error loading {dll}"),
                };
                message(cpu, &d, &text)
            } else {
                d.set(cpu, D_MODULE, result);
                d.set(cpu, D_STEP, stage::FOUND);
                Step::Find
            }
        }
        stage::FOUND => {
            if result == 0 {
                let dll = d.text(cpu, D_DLL, DLL_SIZE);
                let entry = d.text(cpu, D_ENTRY, ENTRY_SIZE);
                cpu.bus
                    .log_string(&format!("[W32] RUNDLL32: {} has no {}", dll, entry));
                let text = format!("Error in {dll}\nMissing entry:{entry}");
                message(cpu, &d, &text)
            } else {
                d.set(cpu, D_PROC, result);
                d.set(cpu, D_STEP, stage::WINDOW);
                Step::Window
            }
        }
        stage::WINDOW => {
            d.set(cpu, D_HWND, result);
            d.set(cpu, D_STEP, stage::CALLED);
            Step::Call
        }
        stage::CALLED => {
            if d.get(cpu, D_HWND) != 0 {
                d.set(cpu, D_STEP, stage::DESTROYED);
                Step::DestroyWindow
            } else {
                free(cpu, &d)
            }
        }
        stage::DESTROYED | stage::SHOWN => free(cpu, &d),
        _ => Step::Exit,
    };
    Some(step as u32)
}

/// The first call: the command line read, and the first step.
fn start(cpu: &mut Cpu, d: &Data) -> Step {
    let line = command_line(cpu);
    cpu.bus
        .log_string(&format!("[W32] RUNDLL32: {}", line.trim()));
    let Some(command) = parse(&line) else {
        return Step::Exit;
    };
    d.put(cpu, D_DLL, DLL_SIZE, &command.dll);
    d.put(cpu, D_ENTRY, ENTRY_SIZE, &command.entry);
    d.put(cpu, D_ARGS, ARGS_SIZE, &command.args);
    d.put(cpu, D_CLASS, CLASS_SIZE, "STATIC");
    d.put(cpu, D_CAPTION, CAPTION_SIZE, CAPTION);
    let show = show_state(cpu);
    d.set(cpu, D_SHOW, show);
    d.set(cpu, D_STEP, stage::LOADED);
    Step::Load
}

/// A message box with `text`, then the DLL freed if it was loaded.
fn message(cpu: &mut Cpu, d: &Data, text: &str) -> Step {
    d.put(cpu, D_TEXT, TEXT_SIZE, text);
    d.set(cpu, D_STEP, stage::SHOWN);
    Step::Message
}

/// The DLL freed if it was loaded, then the exit.
fn free(cpu: &mut Cpu, d: &Data) -> Step {
    d.set(cpu, D_STEP, stage::FREED);
    if d.get(cpu, D_MODULE) != 0 {
        Step::FreeLibrary
    } else {
        Step::Exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(dll: &str, entry: &str, args: &str) -> Option<Command> {
        Some(Command {
            dll: dll.to_string(),
            entry: entry.to_string(),
            args: args.to_string(),
        })
    }

    #[test]
    fn the_command_line_gives_the_dll_the_entry_point_and_its_text() {
        assert_eq!(
            parse(r"D:\SETUP\RunDll32.exe amovie.ocx,RunDll D:\thing2\intro.avi"),
            command("amovie.ocx", "RunDll", r"D:\thing2\intro.avi")
        );
        assert_eq!(
            parse(r#""C:\WINDOWS\RUNDLL32.EXE" "C:\A B\X.DLL",Go  a b"#),
            command(r"C:\A B\X.DLL", "Go", "a b")
        );
        // A blank in place of the comma, and no text for the entry point.
        assert_eq!(
            parse("rundll32 shell32.dll Control_RunDLL"),
            command("shell32.dll", "Control_RunDLL", "")
        );
        // No entry point: GetProcAddress of "" fails, and says so.
        assert_eq!(parse("rundll32 x.dll"), command("x.dll", "", ""));
        assert_eq!(parse("rundll32"), None);
        assert_eq!(parse("rundll32   "), None);
    }
}
