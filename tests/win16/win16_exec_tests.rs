//! Win16 KERNEL's WinExec: the programs a Windows 3.1 program starts on
//! the built-in Windows, and where their DLLs are found. The programs
//! are made byte by byte (tests/common/win16).

use crate::win16;

use rust_dos::disk::MountOptions;
use rust_dos_ne as ne;
use rust_dos_pe as pe;
use std::fs;
use win16::{
    CODE, Code, dos_marker, program, program_named, program_named_flags, run, run_command, run_with,
};

/// KERNEL's ordinals.
const GET_MODULE_FILE_NAME: u16 = 49;
const LOAD_LIBRARY: u16 = 95;
const WIN_EXEC: u16 = 166;
const YIELD: u16 = 29;
const WAIT_EVENT: u16 = 30;
/// USER's.
const FIND_WINDOW: u16 = 50;
const POST_MESSAGE: u16 = 110;
const GET_WINDOW_WORD: u16 = 133;

/// A program named `name` that imports the DLL `dll` (calling nothing in
/// it) and ends at once: with exit code 1 if GetModuleFileName gives its
/// path with backslashes only, as Windows keeps it, or 2 if it has a `/`.
fn importer(name: &str, dll: &str) -> Vec<u8> {
    let mut b = ne::Builder::new(name, ne::MULTIPLEDATA);
    let kernel = b.import_module("KERNEL");
    b.import_module(dll);
    let code = vec![
        0x57, // push di: the instance
        0x1E, // push ds
        0x68, 0x20, 0x00, // push 20h: the buffer
        0x68, 0x80, 0x00, // push 80h: its size
        0x9A, 0xFF, 0xFF, 0x00, 0x00, // call far GetModuleFileName
        0xBE, 0x20, 0x00, // mov si,20h
        0xAC, // next: lodsb
        0x3C, b'/', // cmp al,'/'
        0x74, 0x08, // je slash
        0x0A, 0xC0, // or al,al
        0x75, 0xF7, // jnz next
        0xB0, 0x01, // mov al,1
        0xEB, 0x02, // jmp end
        0xB0, 0x02, // slash: mov al,2
        0xB4, 0x4C, 0xCD, 0x21, // end: mov ah,4Ch; int 21h
    ];
    let text = b.segment(ne::SegmentSpec {
        data: code,
        flags: CODE,
        alloc: 0,
        relocations: vec![ne::Relocation {
            source: ne::ADDR_FARPTR,
            additive: false,
            offset: 9,
            target: ne::Target::Ordinal {
                module: kernel,
                ordinal: GET_MODULE_FILE_NAME,
            },
        }],
    });
    let data = b.segment(ne::SegmentSpec {
        data: Vec::new(),
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0x100,
        relocations: Vec::new(),
    });
    b.auto_data(data, 0x400, 0x800);
    b.entry_point(text, 0);
    b.initial_stack(data, 0);
    b.build()
}

/// A DLL named `name` whose LibMain returns 1.
fn library(name: &str) -> Vec<u8> {
    let mut b = ne::Builder::new(name, ne::LIBMODULE);
    let text = b.segment(ne::SegmentSpec {
        data: vec![0xB8, 0x01, 0x00, 0xCB], // mov ax,1; retf
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    b.entry_point(text, 0);
    b.build()
}

#[test]
fn a_program_started_with_a_slash_path_finds_its_dlls_beside_it() {
    // WinExec("C:/SUB/CHILD.EXE"), whose HELPER.DLL is in C:\SUB only.
    // The child runs and ends before WinExec returns: with 1 when it
    // started and has its path as Windows keeps it. The program then
    // ends with WinExec's error if it failed (0Bh when the DLL isn't
    // found), or 10h.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", WIN_EXEC)
        .emit(&[
            0x3D, 0x20, 0x00, // cmp ax,20h
            0x72, 0x02, // jb over the next
            0xB0, 0x10, // mov al,10h
        ])
        .exit_al();
    let path = code.here();
    code.emit(b"C:/SUB/CHILD.EXE\0");
    code.patch(path_at, path);
    let (exit, log) = run_with("slash_path", program(&code, CODE), |_, base| {
        let sub = base.join("SUB");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("CHILD.EXE"), importer("CHILD", "HELPER")).unwrap();
        fs::write(sub.join("HELPER.DLL"), library("HELPER")).unwrap();
    });
    assert_eq!(exit, 0x10, "{log}");
    assert!(ended_with(&log, 1), "{log}");
}

/// Whether a task ended with the exit code `code`, as the log says.
fn ended_with(log: &str, code: u8) -> bool {
    ended_count(log, code) > 0
}

#[test]
fn a_program_loaded_again_after_its_task_ended_runs_in_its_own_data_segment() {
    // The program runs C:\CHILD.EXE, waits (Yield) until its module is
    // gone, and runs it again. The second CHILD is a new module, its
    // first instance, which gets the first one's handles: it runs in the
    // module's own automatic data segment, as Windows runs a module's
    // first instance. It ends with 7 when DS is the selector its code
    // was relocated with for that segment, and with 9 when it was given
    // a copy of the segment, as the second instance of a module that is
    // still running is. The program waits for the second CHILD to end
    // too, and ends with 1 when the second WinExec gave an instance
    // handle (32 or more), 3 when it gave an error.
    const GET_MODULE_HANDLE: u16 = 47;
    const YIELD: u16 = 29;
    let mut code = Code::new();
    let mut names = Vec::new();
    // Until GetModuleHandle("CHILD") gives 0, Yield.
    let wait_for_child = |code: &mut Code, names: &mut Vec<u16>| {
        let wait = code.here();
        names.push(code.here() + 2);
        code.push_far(0).call("KERNEL", GET_MODULE_HANDLE).emit(&[
            0x0B, 0xC0, // or ax,ax
            0x74, 0x07, // jz over the next two
        ]);
        code.call("KERNEL", YIELD);
        let back = wait.wrapping_sub(code.here() + 2) as u8;
        code.emit(&[0xEB, back]); // jmp wait
    };
    let first_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    wait_for_child(&mut code, &mut names);
    let second_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    wait_for_child(&mut code, &mut names);
    code.emit(&[
        0x83, 0xFE, 0x20, // cmp si,32
        0xB0, 0x01, // mov al,1
        0x73, 0x02, // jae over the next
        0xB0, 0x03, // mov al,3
    ])
    .exit_al();
    let path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    code.patch(first_at, path);
    code.patch(second_at, path);
    let name = code.here();
    code.emit(b"CHILD\0");
    for at in names {
        code.patch(at, name);
    }

    let mut child = Code::new();
    child
        .emit(&[
            0xB8, 0xFF, 0xFF, // mov ax,DGROUP
            0x8C, 0xDB, // mov bx,ds
            0x3B, 0xC3, // cmp ax,bx
            0xB0, 0x07, // mov al,7
            0x74, 0x02, // je over the next
            0xB0, 0x09, // mov al,9
        ])
        .exit_al();
    child.fixup(
        1,
        ne::ADDR_SELECTOR,
        ne::Target::Internal {
            segment: 2,
            offset: 0,
        },
    );
    let child = program_named("CHILD", &child, CODE);
    let (exit, log) = run_with("reloaded_module_data", program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    });
    // The second CHILD has the first one's handles, without which a copy
    // of its data segment can't be taken for the first's.
    let loads: Vec<&str> = log
        .lines()
        .filter(|l| l.contains("Loaded CHILD"))
        .map(|l| l.rsplit(' ').next().unwrap_or(""))
        .collect();
    assert_eq!(loads.len(), 2, "{log}");
    assert_eq!(loads[0], loads[1], "{log}");
    let ends: Vec<&str> = log
        .lines()
        .filter(|l| l.starts_with("[W16] Task") && l.contains("ended with exit code"))
        .map(|l| l.rsplit(' ').next().unwrap_or(""))
        .collect();
    // Both CHILDs, then the program.
    assert_eq!(ends.len(), 3, "{log}");
    assert_eq!(ends[1], "7", "{log}");
    assert_eq!(exit, 1, "{log}");
}

/// The program runs C:\CHILD.EXE twice while the first CHILD runs:
/// CHILD, a program with the module flags `module_flags`, yields three
/// times and ends with 7. The program waits (Yield) until
/// GetModuleUsage of the first instance is `left` or less. It ends with
/// 4 when the usage went below `left`, else with 3 when the first
/// WinExec failed, 1 when both gave the same instance and 2 when they
/// gave two. Its exit code and the log.
fn run_child_twice(test: &str, module_flags: u16, left: u8) -> (u8, String) {
    let mut code = Code::new();
    let first_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    let second_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[0x8B, 0xF8]); // mov di,ax
    let wait = code.here();
    code.emit(&[0x56]) // push si
        .call("KERNEL", GET_MODULE_USAGE)
        .emit(&[0x3D, left, 0x00, 0x76, 0x07]) // cmp ax,left; jbe done
        .call("KERNEL", YIELD);
    let back = wait as i32 - (code.here() as i32 + 2);
    code.emit(&[0xEB, back as i8 as u8]); // jmp wait
    code.emit(&[
        0x3D, left, 0x00, // done: cmp ax,left
        0xB0, 0x04, // mov al,4
        0x75, 0x0F, // jne end
        0xB0, 0x03, // mov al,3
        0x83, 0xFE, 0x20, // cmp si,20h
        0x72, 0x08, // jb end
        0xB0, 0x01, // mov al,1
        0x3B, 0xF7, // cmp si,di
        0x74, 0x02, // je end
        0xB0, 0x02, // mov al,2
    ])
    .exit_al();
    let path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    code.patch(first_at, path);
    code.patch(second_at, path);

    let mut child = Code::new();
    child.emit(&[0xBE, 0x03, 0x00]); // mov si,3
    let again = child.here();
    child.call("KERNEL", YIELD).emit(&[0x4E]); // dec si
    let back = again as i32 - (child.here() as i32 + 2);
    child.emit(&[0x75, back as i8 as u8, 0xB0, 0x07]); // jnz again; mov al,7
    child.exit_al();
    let child = program_named_flags("CHILD", &child, CODE, module_flags);
    run_with(test, program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    })
}

/// The tasks that ended with the exit code `code`, as the log says.
fn ended_count(log: &str, code: u8) -> usize {
    let line = format!(" ended with exit code {:X}", code);
    log.lines()
        .filter(|l| l.starts_with("[W16] Task ") && l.ends_with(&line))
        .count()
}

#[test]
fn a_singledata_program_started_again_gives_the_running_copys_instance() {
    // A program with one automatic data segment for all its instances
    // (SINGLEDATA, as Borland's linker marks Memphis Math's MMAP.EXE)
    // starts once. KRNL386's LoadModule starts a second task of a loaded
    // program only when it is MULTIPLEDATA; for another it counts one
    // more user of the module and gives the loaded copy's instance. So
    // the second WinExec gives the first one's instance and one CHILD
    // runs. The module then stays loaded after CHILD ends, with the user
    // the second WinExec counted: the program waits for a usage of 1 and
    // ends with 4 if it fell to 0.
    let (exit, log) = run_child_twice("singledata_twice", ne::SINGLEDATA, 1);
    assert_eq!(ended_count(&log, 7), 1, "{log}");
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_multipledata_program_started_again_runs_as_a_second_task() {
    // The same with a MULTIPLEDATA CHILD: the second WinExec starts a
    // second task, with an automatic data segment of its own, whose
    // instance differs from the first's. The module goes when both
    // have ended.
    let (exit, log) = run_child_twice("multipledata_twice", ne::MULTIPLEDATA, 0);
    assert_eq!(ended_count(&log, 7), 2, "{log}");
    assert_eq!(exit, 2, "{log}");
}

/// A Win32 program whose entry point returns `code`, its exit code.
fn win32_program(code: u8) -> Vec<u8> {
    let mut b = pe::Builder::exe(0x40_0000);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let text = [0xB8, code, 0x00, 0x00, 0x00, 0xC3]; // mov eax,code; ret
    let rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    b.build()
}

#[test]
fn a_program_starts_a_win32_program() {
    // WinExec("C:\WIN32.EXE"): on Windows 98 a Windows 3.1 program
    // starts a Win32 one as a process of its own, as InstallShield's
    // setup launcher starts its engine, and WinExec gives the 16-bit
    // handle of its module, 32 or more. The Win32 program ends with 9,
    // before WinExec returns, as WinExec waits for it to be idle or to
    // end. The Windows 3.1 program then ends with 10h if WinExec gave
    // less, else with 1, which DOS gets: it is the process DOS started.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", WIN_EXEC)
        .emit(&[
            0x3D, 0x20, 0x00, // cmp ax,32
            0xB0, 0x01, // mov al,1
            0x73, 0x02, // jae over the next
            0xB0, 0x10, // mov al,10h
        ])
        .exit_al();
    let path = code.here();
    code.emit(b"C:\\WIN32.EXE\0");
    code.patch(path_at, path);
    let (exit, log) = run_with("win32_child", program(&code, CODE), |_, base| {
        fs::write(base.join("WIN32.EXE"), win32_program(9)).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("WIN32.EXE ended with exit code 9"), "{log}");
}

/// A Win32 GUI program that ends with 7 when GetStdHandle gives
/// INVALID_HANDLE_VALUE for standard output, and with 2 when it gives a
/// handle.
fn win32_std_output_check() -> Vec<u8> {
    let mut b = pe::Builder::exe(0x40_0000);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let iat = b.imports(&[("KERNEL32.dll", &[pe::Imp::Name("GetStdHandle")])]);
    let get = iat[0][0];
    let mut text = vec![0x6A, 0xF5, 0xFF, 0x15]; // push -11; call [GetStdHandle]
    text.extend_from_slice(&get.to_le_bytes());
    text.extend_from_slice(&[
        0x83, 0xF8, 0xFF, // cmp eax,-1
        0xB8, 0x07, 0x00, 0x00, 0x00, // mov eax,7
        0x74, 0x05, // je over the next
        0xB8, 0x02, 0x00, 0x00, 0x00, // mov eax,2
        0xC3, // ret
    ]);
    let rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    b.build()
}

#[test]
fn a_win32_gui_program_that_a_task_starts_has_no_standard_handles() {
    // WinExec("C:\WIN32.EXE") of a Win32 GUI program, which isn't given
    // standard handles: it has none, as one that a DOS box on Windows 98
    // SE starts has none (fixtures/probe-gui-std-handles), though the
    // Win16 process the task runs in has DOS's handles. It ends with 7
    // when GetStdHandle gives INVALID_HANDLE_VALUE.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", WIN_EXEC)
        .exit_al();
    let path = code.here();
    code.emit(b"C:\\WIN32.EXE\0");
    code.patch(path_at, path);
    let (_, log) = run_with("win32_child_std", program(&code, CODE), |_, base| {
        fs::write(base.join("WIN32.EXE"), win32_std_output_check()).unwrap();
    });
    assert!(log.contains("WIN32.EXE ended with exit code 7"), "{log}");
}

/// A Win32 program that makes the file C:\MARK.TXT and ends, without
/// waiting for input.
fn win32_marker() -> Vec<u8> {
    let mut b = pe::Builder::exe(0x40_0000);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let base = b.image_base();
    let data = pe::SCN_INITIALIZED_DATA | pe::SCN_READ;
    let name = base + b.section(".data", b"C:\\MARK.TXT\0", data);
    let iat = b.imports(&[("KERNEL32.dll", &[pe::Imp::Name("CreateFileA")])]);
    let create = iat[0][0];
    let mut text = vec![
        0x6A, 0x00, // push 0 (no template)
        0x68, 0x80, 0x00, 0x00, 0x00, // push FILE_ATTRIBUTE_NORMAL
        0x6A, 0x02, // push CREATE_ALWAYS
        0x6A, 0x00, // push 0 (no security)
        0x6A, 0x00, // push 0 (no sharing)
        0x68, 0x00, 0x00, 0x00, 0x40, // push GENERIC_WRITE
        0x68, // push name
    ];
    text.extend_from_slice(&name.to_le_bytes());
    text.extend_from_slice(&[0xFF, 0x15]); // call [CreateFileA]
    text.extend_from_slice(&create.to_le_bytes());
    text.extend_from_slice(&[0x31, 0xC0, 0xC3]); // xor eax,eax; ret
    let rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    b.build()
}

#[test]
fn win_exec_of_a_win32_program_returns_once_it_is_idle() {
    // WinExec("C:\WIN32.EXE"): as in Wine, whose WinExec16 starts a
    // Win32 program through WINOLDAP, which gives it 10 seconds to come
    // up (WaitForInputIdle), the program has run until it waits for
    // input, or here until it ended, when WinExec returns: a setup that
    // looks for an installer's window finds it.
    // The Win32 program makes C:\MARK.TXT. The Windows 3.1 program ends
    // with 1 when it can open that file once WinExec returned, 2 when it
    // can't, and 10h when WinExec failed.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    let mark_at = code.here() + 10;
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,32
        0xB0, 0x10, // mov al,10h
        0x72, 0x10, // jb end
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0xB8, 0x00, 0x3D, // mov ax,3D00h
        0xCD, 0x21, // int 21h
        0xB0, 0x01, // mov al,1
        0x73, 0x02, // jnc end
        0xB0, 0x02, // mov al,2
    ])
    .exit_al();
    let path = code.here();
    code.emit(b"C:\\WIN32.EXE\0");
    code.patch(path_at, path);
    let mark = code.here();
    code.emit(b"MARK.TXT\0");
    code.patch(mark_at, mark);
    let (exit, log) = run_with("win32_idle", program(&code, CODE), |_, base| {
        fs::write(base.join("WIN32.EXE"), win32_marker()).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

/// KERNEL's LoadModule.
const LOAD_MODULE: u16 = 45;

/// A program that starts `path` with LoadModule, or with INT 21h AX=4B00h
/// (`by_dos`), and a parameter block with an empty tail, and then has AX
/// below 32 for a failure.
fn load_module(path: &str, by_dos: bool) -> Code {
    let mut code = Code::new();
    code.emit(&[
        0x6A, 0x00, 0x6A, 0x00, // push 0:0, reserved
        0x6A, 0x00, 0x6A, 0x00, // push 0:0, no show state
        0x0E, // push cs
    ]);
    let tail_at = code.here() + 1;
    code.emit(&[
        0x68, 0xFF, 0xFF, // push tail
        0x6A, 0x00, // push 0, no environment
        0x89, 0xE3, // mov bx,sp
    ]);
    let path_at;
    if by_dos {
        path_at = code.here() + 5;
        code.emit(&[
            0x16, 0x07, // push ss; pop es
            0x0E, 0x1F, // push cs; pop ds
            0xBA, 0xFF, 0xFF, // mov dx,path
            0xB8, 0x00, 0x4B, // mov ax,4B00h
            0xCD, 0x21, // int 21h
            0x73, 0x02, // jnc over
            0x31, 0xC0, // xor ax,ax
        ]);
    } else {
        path_at = code.here() + 2;
        code.emit(&[
            0x0E, // push cs
            0x68, 0xFF, 0xFF, // push path
            0x16, 0x53, // push ss; push bx
        ])
        .call("KERNEL", LOAD_MODULE);
    }
    let over_at = code.here() + 1;
    code.emit(&[0xEB, 0xFF]); // jmp over the strings
    let strings = code.here();
    code.patch(path_at, strings);
    code.emit(path.as_bytes()).emit(&[0]);
    let tail = code.here();
    code.patch(tail_at, tail);
    code.emit(&[0, 0x0D]);
    // The jump, whose next byte is the string's first one.
    let length = (code.here() - strings) as u8;
    let first = path.as_bytes()[0];
    code.patch(over_at, u16::from_le_bytes([length, first]));
    code
}

/// LoadModule and INT 21h AX=4B00h of a Win32 program return once it waits
/// for input or has ended, as WinExec does (cases u7 and u8 of
/// fixtures/probe-dos-starts-windows). The program ends with 1 when it can
/// open the file that the Win32 program makes, else with 2, and with 10h
/// when the call failed.
#[test]
fn load_module_and_exec_of_a_win32_program_return_once_it_is_idle() {
    for (test, by_dos) in [("win32_load", false), ("win32_exec", true)] {
        let mut code = load_module("C:\\WIN32.EXE", by_dos);
        let mark_at = code.here() + 10;
        code.emit(&[
            0x3D, 0x20, 0x00, // cmp ax,32
            0xB0, 0x10, // mov al,10h
            0x72, 0x10, // jb end
            0x0E, 0x1F, // push cs; pop ds
            0xBA, 0xFF, 0xFF, // mov dx,mark
            0xB8, 0x00, 0x3D, // mov ax,3D00h
            0xCD, 0x21, // int 21h
            0xB0, 0x01, // mov al,1
            0x73, 0x02, // jnc end
            0xB0, 0x02, // mov al,2
        ])
        .exit_al();
        let mark = code.here();
        code.emit(b"C:\\MARK.TXT\0");
        code.patch(mark_at, mark);
        let (exit, log) = run_with(test, program(&code, CODE), |_, base| {
            fs::write(base.join("WIN32.EXE"), win32_marker()).unwrap();
        });
        assert_eq!(exit, 1, "{test}: {log}");
    }
}

/// LoadModule of a DOS program starts nothing and gives 22 (case y1).
#[test]
fn load_module_of_a_dos_program_gives_22() {
    let mut code = load_module("C:\\DOSPROG.COM", false);
    code.exit_al();
    let (exit, log) = run_with("dos_load", program(&code, CODE), |_, base| {
        fs::write(base.join("DOSPROG.COM"), dos_marker()).unwrap();
    });
    assert_eq!(exit, 22, "{log}");
}

/// A Win32 program that makes a hidden window titled MARK, of the class
/// STATIC with its image's base as the instance, and ends at WM_QUIT.
fn win32_window() -> Vec<u8> {
    let mut b = pe::Builder::exe(0x40_0000);
    b.subsystem(pe::SUBSYSTEM_GUI);
    let base = b.image_base();
    let data = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    // The class's name, the title, and a MSG at 16.
    let mut strings = b"STATIC\0MARK\0".to_vec();
    strings.resize(16 + 28, 0);
    let at = base + b.section(".data", &strings, data);
    let (class, title, msg) = (at, at + 7, at + 16);
    let iat = b.imports(&[(
        "USER32.dll",
        &[
            pe::Imp::Name("CreateWindowExA"),
            pe::Imp::Name("GetMessageA"),
        ],
    )]);
    let (create, get) = (iat[0][0], iat[0][1]);
    let mut text = vec![0x6A, 0x00, 0x68]; // push 0 (no parameter); push base
    text.extend_from_slice(&base.to_le_bytes());
    // No menu, parent, place, size or style.
    text.extend_from_slice(&[0x6A, 0x00].repeat(7));
    text.push(0x68); // push title
    text.extend_from_slice(&title.to_le_bytes());
    text.push(0x68); // push class
    text.extend_from_slice(&class.to_le_bytes());
    text.extend_from_slice(&[0x6A, 0x00, 0xFF, 0x15]); // push 0; call [CreateWindowExA]
    text.extend_from_slice(&create.to_le_bytes());
    // next: GetMessageA(msg, 0, 0, 0) until it gives 0.
    text.extend_from_slice(&[0x6A, 0x00, 0x6A, 0x00, 0x6A, 0x00, 0x68]);
    text.extend_from_slice(&msg.to_le_bytes());
    text.extend_from_slice(&[0xFF, 0x15]);
    text.extend_from_slice(&get.to_le_bytes());
    text.extend_from_slice(&[
        0x85, 0xC0, // test eax,eax
        0x75, 0xEB, // jnz next
        0x31, 0xC0, 0xC3, // xor eax,eax; ret
    ]);
    let rva = b.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    b.build()
}

#[test]
fn win_exec_of_a_win32_program_gives_its_modules_16_bit_handle() {
    // On Windows 98, WinExec of a Win32 program returns the 16-bit handle
    // of the program's module, which GetWindowWord(GWW_HINSTANCE) gives
    // for the program's windows and GetModuleUsage counts 1 for while it
    // runs (fixtures/probe-winexec-win32): how InstallShield 3 finds the
    // installer it waits for. The Windows 3.1 program WinExecs the Win32
    // one, finds its window, and ends with 1 when that window's
    // GWW_HINSTANCE is what WinExec gave and GetModuleUsage of it 1, 2
    // when the instance differs, 3 when the count does. Before it ends,
    // it posts WM_QUIT to the window, which ends the Win32 program.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    let title_at = code.push(0).push(0).here() + 2;
    code.push_far(0).call("USER", FIND_WINDOW);
    code.emit(&[0x8B, 0xF8, 0x57]); // mov di,ax; push di
    code.push(0xFFFA).call("USER", GET_WINDOW_WORD);
    let first_jump = code.here() + 6;
    code.emit(&[
        0x3B, 0xC6, // cmp ax,si
        0xB0, 0x02, // mov al,2
        0x0F, 0x85, 0xFF, 0xFF, // jne end
        0x56, // push si
    ]);
    code.call("KERNEL", GET_MODULE_USAGE);
    let second_jump = code.here() + 7;
    code.emit(&[
        0x3D, 0x01, 0x00, // cmp ax,1
        0xB0, 0x03, // mov al,3
        0x0F, 0x85, 0xFF, 0xFF, // jne end
        0xB0, 0x01, // mov al,1
    ]);
    // end: WM_QUIT goes to the window whatever was found, so that the
    // Win32 program ends and the run gives the exit code.
    let end = code.here();
    code.emit(&[0x50, 0x57]); // push ax; push di
    code.push(0x12)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE);
    code.emit(&[0x58]); // pop ax
    code.exit_al();
    code.patch(first_jump, end - (first_jump + 2));
    code.patch(second_jump, end - (second_jump + 2));
    let path = code.here();
    code.emit(b"C:\\WIN32.EXE\0");
    code.patch(path_at, path);
    let title = code.here();
    code.emit(b"MARK\0");
    code.patch(title_at, title);
    let (exit, log) = run_with("win32_handle", program(&code, CODE), |_, base| {
        fs::write(base.join("WIN32.EXE"), win32_window()).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn the_prompt_starts_a_screen_saver_by_its_scr_name() {
    // A screen saver is a Windows program named .SCR, which Windows
    // starts with /s to run it and /c for its settings. With the
    // built-in Windows on, the prompt starts SAVER.SCR as Windows would.
    // It ends with 7 when its command tail (ES is its PSP) is " /s", else
    // with 1.
    let mut code = Code::new();
    code.emit(&[
        0x26, 0x81, 0x3E, 0x81, 0x00, b' ', b'/', // cmp word es:[81h],'/ '
        0xB0, 0x01, // mov al,1
        0x75, 0x02, // jne over the next
        0xB0, 0x07, // mov al,7
    ])
    .exit_al();
    let saver = program(&code, CODE);
    let (exit, log) = run_command("scr_prompt", Vec::new(), "SAVER.SCR", "/s", |_, base| {
        fs::write(base.join("SAVER.SCR"), saver).unwrap();
    });
    assert_eq!(exit, 7, "{log}");
}

#[test]
fn the_prompt_runs_no_scr_without_the_builtin_windows() {
    // Without the built-in Windows, a .SCR is no program to COMMAND.COM.
    let base = std::path::PathBuf::from("target/test_win16/scr_no_windows");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("SAVER.SCR"), program(Code::new().exit_al(), CODE)).unwrap();
    let cpu = rust_dos::cpu::Cpu::new(base);
    assert_eq!(rust_dos::exec::find_program(&cpu, "SAVER.SCR"), None);
}

#[test]
fn a_command_with_non_ascii_bytes_is_looked_up() {
    // DOS bytes above 127 reach the shell as chars of two bytes, so a
    // name's last four bytes don't always start a char. Such a name has
    // no program, with the built-in Windows on or off.
    let base = std::path::PathBuf::from("target/test_win16/non_ascii_command");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let mut cpu = rust_dos::cpu::Cpu::new(base);
    for enabled in [false, true] {
        cpu.bus.win32.enabled = enabled;
        assert_eq!(rust_dos::exec::find_program(&cpu, "\u{e9}a12"), None);
    }
}

#[test]
fn a_program_with_a_loaded_module_name_runs_its_own_code() {
    // The program, module T, runs C:\SUB\CHILD.EXE, another program whose
    // module is named T too, as Sierra's setup runs its copy _SETUP.EXE.
    // That file loads as a module of its own and ends with 7, before
    // WinExec returns. Taken for a second instance of the program, it
    // would run the program's code again instead. The program ends with
    // 1 when WinExec gave an instance.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", WIN_EXEC)
        .emit(&[
            0x3D, 0x20, 0x00, // cmp ax,20h
            0xB0, 0x01, // mov al,1
            0x73, 0x02, // jae over the next
            0xB0, 0x10, // mov al,10h
        ])
        .exit_al();
    let path = code.here();
    code.emit(b"C:\\SUB\\CHILD.EXE\0");
    code.patch(path_at, path);
    let mut child = Code::new();
    child.emit(&[0xB0, 0x07]).exit_al(); // mov al,7
    let child = program(&child, CODE);
    let (exit, log) = run_with("same_module_name", program(&code, CODE), |_, base| {
        let sub = base.join("SUB");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("CHILD.EXE"), child).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert!(ended_with(&log, 7), "{log}");
}

#[test]
fn a_started_program_runs_until_it_yields_before_win_exec_returns() {
    // Windows 3.1's LoadModule gives the task it starts a DirectedYield,
    // and returns when the task yields back: the new program's startup
    // code runs first. Memphis Math's MEMPHIS starts its map, MMAP, and
    // at once posts it the show command through MCLIB.DLL, which finds
    // MMAP's task in a table MMAP fills as it starts; with the program
    // going on first, MMAP wasn't in it yet and never showed.
    //
    // CHILD.EXE calls WaitEvent(0), writes C:\MARK.TXT, yields and ends
    // with 7. The program ends with 1 if MARK.TXT is there when WinExec
    // returns, 2 if it isn't, and 10h if WinExec failed.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    let mark_at = code.here() + 10;
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,20h
        0xB0, 0x10, // mov al,10h
        0x72, 0x10, // jb end
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0xB8, 0x00, 0x3D, // mov ax,3D00h
        0xCD, 0x21, // int 21h
        0xB0, 0x01, // mov al,1
        0x73, 0x02, // jnc end
        0xB0, 0x02, // mov al,2
    ])
    .exit_al();
    let path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    code.patch(path_at, path);
    let mark = code.here();
    code.emit(b"C:\\MARK.TXT\0");
    code.patch(mark_at, mark);

    let mut child = Code::new();
    // WaitEvent(0) first, as the C runtime's startup code calls it after
    // InitTask: it takes the event LoadModule gave the task.
    child.push(0).call("KERNEL", WAIT_EVENT);
    let name_at = child.here() + 3;
    child
        .emit(&[
            0x0E, 0x1F, // push cs; pop ds
            0xBA, 0xFF, 0xFF, // mov dx,name
            0x33, 0xC9, // xor cx,cx
            0xB4, 0x3C, // mov ah,3Ch
            0xCD, 0x21, // int 21h
            0x72, 0x06, // jc over the close
            0x8B, 0xD8, // mov bx,ax
            0xB4, 0x3E, // mov ah,3Eh
            0xCD, 0x21, // int 21h
        ])
        .call("KERNEL", YIELD)
        .emit(&[0xB0, 0x07]) // mov al,7
        .exit_al();
    let name = child.here();
    child.emit(b"C:\\MARK.TXT\0");
    child.patch(name_at, name);
    let child = program(&child, CODE);
    let (_, log) = run_with("first_turn", program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    });
    assert!(ended_with(&log, 7), "{log}");
    assert!(ended_with(&log, 1), "{log}");
}

#[test]
fn a_library_with_a_loaded_module_name_loads_from_its_file() {
    // The program, module T, loads C:\RES.DLL, a library whose module is
    // named T too, as Sierra's setup loads its resources from SETUPL.DLL,
    // module SETUP. LoadLibrary gives the library's own instance, not the
    // program's (DI at the start): the program ends with 1, or 10h if
    // LoadLibrary gave its own instance or an error.
    let mut code = Code::new();
    code.emit(&[0x8B, 0xDF]); // mov bx,di
    let path_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY).emit(&[
        0x3B, 0xC3, // cmp ax,bx
        0x74, 0x09, // je bad
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x72, 0x04, // jb bad
        0xB0, 0x01, // mov al,1
        0xEB, 0x02, // jmp end
        0xB0, 0x10, // bad: mov al,10h
    ]);
    code.exit_al();
    let path = code.here();
    code.emit(b"C:\\RES.DLL\0");
    code.patch(path_at, path);
    let (exit, log) = run_with("same_library_name", program(&code, CODE), |_, base| {
        fs::write(base.join("RES.DLL"), library("T")).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_file_with_a_loaded_file_name_is_that_module() {
    // C:\RES.DLL (module R) loads, then C:\SUB\RES.DLL (module Q) is
    // asked for. KERNEL finds a loaded module by the base name of the
    // file asked for, wherever the file is, so the second LoadLibrary
    // gives the first library's instance: the program ends with 1, or
    // 10h if it got another instance or an error.
    let mut code = Code::new();
    let first_at = code.here() + 2;
    code.push_far(0)
        .call("KERNEL", LOAD_LIBRARY)
        .emit(&[0x8B, 0xD8]); // mov bx,ax
    let second_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY).emit(&[
        0x3B, 0xC3, // cmp ax,bx
        0x75, 0x09, // jne bad
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x72, 0x04, // jb bad
        0xB0, 0x01, // mov al,1
        0xEB, 0x02, // jmp end
        0xB0, 0x10, // bad: mov al,10h
    ]);
    code.exit_al();
    let first = code.here();
    code.emit(b"C:\\RES.DLL\0");
    code.patch(first_at, first);
    let second = code.here();
    code.emit(b"C:\\SUB\\RES.DLL\0");
    code.patch(second_at, second);
    let (exit, log) = run_with("same_file_name", program(&code, CODE), |_, base| {
        fs::write(base.join("RES.DLL"), library("R")).unwrap();
        let sub = base.join("SUB");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("RES.DLL"), library("Q")).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

/// A program that loads C:\\RES.DLL and calls WinExec for `line`: it ends
/// with 1 when WinExec gives the library's instance and it counts one user
/// more, 2 when it gives another instance and the library has its one
/// user, and 10h otherwise.
fn exec_with_a_library(test: &str, line: &str) -> (u8, String) {
    let mut code = Code::new();
    let library_at = code.here() + 2;
    code.push_far(0)
        .call("KERNEL", LOAD_LIBRARY)
        .emit(&[0x8B, 0xF0]); // mov si,ax
    let line_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC).emit(&[
        0x8B, 0xF8, // mov di,ax
        0x56, // push si
    ]);
    code.call("KERNEL", GET_MODULE_USAGE).emit(&[
        0x8B, 0xD0, // mov dx,ax
        0xB0, 0x10, // mov al,10h
        0x83, 0xFF, 0x20, // cmp di,32
        0x76, 0x15, // jbe end
        0x3B, 0xFE, // cmp di,si
        0x75, 0x09, // jne other
        0x83, 0xFA, 0x02, // cmp dx,2
        0x75, 0x0C, // jne end
        0xB0, 0x01, // mov al,1
        0xEB, 0x08, // jmp end
        0x90, // nop
        0x83, 0xFA, 0x01, // other: cmp dx,1
        0x75, 0x02, // jne end
        0xB0, 0x02, // mov al,2
    ]);
    code.exit_al();
    let library_name = code.here();
    code.emit(b"C:\\RES.DLL\0");
    code.patch(library_at, library_name);
    let line_text = code.here();
    code.emit(line.as_bytes()).emit(&[0]);
    code.patch(line_at, line_text);
    run_with(test, program(&code, CODE), |_, base| {
        let sub = base.join("SUB");
        fs::create_dir_all(&sub).unwrap();
        fs::write(base.join("RES.DLL"), library("RES")).unwrap();
        fs::write(sub.join("RES.EXE"), win32_program(5)).unwrap();
        fs::write(sub.join("RES.COM"), dos_marker()).unwrap();
    })
}

/// WinExec finds a loaded library by the base name of what it gets,
/// wherever and whatever that file is, and starts nothing: Windows 98 SE
/// and Windows for Workgroups 3.11 do so for a Win32 program and for a file
/// that isn't there too. A .COM file starts all the same
/// (fixtures/probe-win16-gdi-bitmap).
#[test]
fn win_exec_of_a_loaded_librarys_name_gives_its_instance() {
    let cases = [
        ("RES", 1),
        ("RES.EXE", 1),
        ("C:\\RES.DLL", 1),
        ("C:\\SUB\\RES.EXE", 1),
        ("C:\\NONE\\RES.EXE", 1),
        ("C:\\SUB\\RES.COM /X", 2),
    ];
    for (i, (line, expected)) in cases.into_iter().enumerate() {
        let (exit, log) = exec_with_a_library(&format!("exec_library_{i}"), line);
        assert_eq!(exit, expected, "{line}: {log}");
        let ran = log.contains("RES.COM ended with exit code 5");
        assert_eq!(ran, expected == 2, "{line}: {log}");
        assert!(!log.contains("RES.EXE ended"), "{line}: {log}");
    }
}

#[test]
fn a_program_starts_a_dos_program_and_sees_what_it_wrote() {
    // WinExec("C:\DOSPROG.COM /X"): Windows 98 runs a DOS program in a
    // DOS box, on the same drives, and WinExec gives 33 or more. The
    // built-in Windows runs it full screen while the Windows programs
    // wait, so when WinExec returns, the file it writes is there. The DOS
    // program changes to C:\SUB, which on Windows is its DOS machine's
    // own current directory: the program opens MARK.TXT in its own, C:\.
    // It ends with 1 when it can open that file, 2 when it can't, and 10h
    // when WinExec didn't give 33.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    let mark_at = code.here() + 10;
    code.emit(&[
        0x3D, 0x21, 0x00, // cmp ax,33
        0xB0, 0x10, // mov al,10h
        0x75, 0x10, // jne end
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0xB8, 0x00, 0x3D, // mov ax,3D00h
        0xCD, 0x21, // int 21h
        0xB0, 0x01, // mov al,1
        0x73, 0x02, // jnc end
        0xB0, 0x02, // mov al,2
    ])
    .exit_al();
    let path = code.here();
    code.emit(b"C:\\DOSPROG.COM /X\0");
    code.patch(path_at, path);
    let mark = code.here();
    code.emit(b"MARK.TXT\0");
    code.patch(mark_at, mark);
    let mut folder = None;
    let (exit, log) = run_with("dos_child", program(&code, CODE), |_, base| {
        fs::write(base.join("DOSPROG.COM"), dos_marker()).unwrap();
        fs::create_dir_all(base.join("SUB")).unwrap();
        folder = Some(base.to_path_buf());
    });
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("DOSPROG.COM ended with exit code 5"), "{log}");
    let written = fs::read(folder.unwrap().join("MARK.TXT")).unwrap();
    // Windows 4.x, and the command tail with its blank.
    assert_eq!(written[0], 4, "{written:?}");
    assert_eq!(&written[2..], b" /X");
}

/// KERNEL's GetModuleUsage.
const GET_MODULE_USAGE: u16 = 48;

#[test]
fn a_task_keeps_its_directories_when_the_task_it_started_changes_its_own() {
    // The program, started at C:\, starts CHILD.EXE, which changes to
    // C:\SUB and then to drive D: and ends with 7. On Windows 3.1 and
    // 9x each task has its own current drive and directory: once the
    // child has ended (GetModuleUsage of its instance is 0, the program
    // yielding until then), the program is still at C:\ and opens
    // MARK.TXT there, which C:\SUB and D:\ don't have. It ends with 1
    // when it can open the file, 2 when it can't, and 10h when WinExec
    // fails.
    let mut child = Code::new();
    let sub_at = child.here() + 3;
    child
        .emit(&[
            0x0E, 0x1F, // push cs; pop ds
            0xBA, 0xFF, 0xFF, // mov dx,sub
            0xB4, 0x3B, 0xCD, 0x21, // mov ah,3Bh; int 21h: CHDIR
            0xB4, 0x0E, 0xB2, 0x03, 0xCD, 0x21, // mov ah,0Eh; mov dl,3; int 21h
            0xB0, 0x07, // mov al,7
        ])
        .exit_al();
    let sub = child.here();
    child.emit(b"SUB\0");
    child.patch(sub_at, sub);

    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    code.emit(&[
        0x8B, 0xF0, // mov si,ax: the child's instance
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x73, 0x06, // jae wait
        0xB0, 0x10, // mov al,10h
    ])
    .exit_al();
    let wait = code.here();
    code.emit(&[0x56]) // push si
        .call("KERNEL", GET_MODULE_USAGE)
        .emit(&[0x0B, 0xC0, 0x74, 0x07]) // or ax,ax; jz done
        .call("KERNEL", YIELD);
    let back = wait as i32 - (code.here() as i32 + 2);
    code.emit(&[0xEB, back as i8 as u8]); // jmp wait
    let mark_at = code.here() + 3;
    code.emit(&[
        0x0E, 0x1F, // done: push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0xB8, 0x00, 0x3D, // mov ax,3D00h
        0xCD, 0x21, // int 21h
        0xB0, 0x01, // mov al,1
        0x73, 0x02, // jnc end
        0xB0, 0x02, // mov al,2
    ])
    .exit_al();
    let path = code.here();
    code.emit(b"CHILD.EXE\0");
    code.patch(path_at, path);
    let mark = code.here();
    code.emit(b"MARK.TXT\0");
    code.patch(mark_at, mark);
    let (exit, log) = run_with("own_directories", program(&code, CODE), |cpu, base| {
        fs::write(base.join("CHILD.EXE"), program_named("CHILD", &child, CODE)).unwrap();
        fs::write(base.join("MARK.TXT"), b"mark").unwrap();
        fs::create_dir_all(base.join("SUB")).unwrap();
        let d = base.join("d");
        fs::create_dir_all(&d).unwrap();
        cpu.bus
            .mount_drive(3, &d, MountOptions::default(), false)
            .unwrap();
    });
    assert!(log.contains("ended with exit code 7"), "{log}");
    assert_eq!(exit, 1, "{log}");
}

/// KERNEL's FreeLibrary and GetModuleHandle.
const FREE_LIBRARY: u16 = 96;
const GET_MODULE_HANDLE: u16 = 47;

/// The places a test puts copies of a DLL in, by the length of the path
/// GetModuleFileName gives for each: the current directory (C:\, where
/// the shell starts the program), the Windows directory, the system
/// directory, and C:\APP, where the program is.
const IN_CURRENT: u8 = 11; // C:\PICK.DLL
const IN_WINDOWS: u8 = 19; // C:\WINDOWS\PICK.DLL
const IN_SYSTEM: u8 = 26; // C:\WINDOWS\SYSTEM\PICK.DLL
const IN_APP: u8 = 15; // C:\APP\PICK.DLL

/// Code that ends the program with the length of the path of the module
/// whose handle or instance is in AX, or with 1 if AX is below 32.
fn exit_with_path_length(code: &mut Code) {
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x73, 0x06, // jae over the exit
        0xB0, 0x01, 0xB4, 0x4C, 0xCD, 0x21, // mov al,1; exit
        0x50, // push ax
        0x1E, // push ds
        0x68, 0x20, 0x00, // push 20h: the buffer
        0x68, 0x80, 0x00, // push 80h: its size
    ]);
    code.call("KERNEL", GET_MODULE_FILE_NAME).exit_al();
}

/// A program, started as C:\APP\T.EXE with C:\ the current directory,
/// that first loads and frees each of `first` (paths), then loads `name`
/// and ends with the length of its path. `places` are the directories
/// (under C:\) that get a copy of `name`'s DLL.
fn search(test: &str, first: &[&str], name: &str, places: &[&str]) -> (u8, String) {
    search_after(test, first, &[], name, places)
}

/// `search`, with the files `gone` (paths) deleted after the loads of
/// `first`.
fn search_after(
    test: &str,
    first: &[&str],
    gone: &[&str],
    name: &str,
    places: &[&str],
) -> (u8, String) {
    let mut code = Code::new();
    let mut strings = Vec::new();
    for path in first {
        let at = code.here() + 2;
        code.push_far(0).call("KERNEL", LOAD_LIBRARY);
        code.emit(&[0x50]).call("KERNEL", FREE_LIBRARY); // push ax
        strings.push((at, *path));
    }
    for path in gone {
        // push ds; push cs; pop ds; mov dx,path; mov ah,41h; int 21h;
        // pop ds.
        code.emit(&[0x1E, 0x0E, 0x1F, 0xBA]);
        let at = code.here();
        code.emit(&[0, 0, 0xB4, 0x41, 0xCD, 0x21, 0x1F]);
        strings.push((at, *path));
    }
    let at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    strings.push((at, name));
    exit_with_path_length(&mut code);
    for (at, text) in strings {
        let here = code.here();
        code.patch(at, here);
        code.emit(text.as_bytes()).emit(&[0]);
    }
    let exe = program(&code, CODE);
    let copy = exe.clone();
    let file = name.rsplit('\\').next().unwrap().to_string();
    run_command(test, exe, "APP\\T.EXE", "", move |_, base| {
        fs::create_dir_all(base.join("APP")).unwrap();
        fs::write(base.join("APP").join("T.EXE"), copy).unwrap();
        for place in places {
            let dir = base.join(place);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(&file), library("PICK")).unwrap();
        }
    })
}

#[test]
fn a_program_the_prompt_starts_has_its_path_in_short_names() {
    // As on Windows 98 SE (fixtures/probe-dos-command-line). The program
    // ends with the length of C:\LONGFO~1\T.EXE, 3 less than that of its
    // long path.
    let mut code = Code::new();
    code.emit(&[0x8B, 0xC7]); // mov ax,di: the instance
    exit_with_path_length(&mut code);
    let exe = program(&code, CODE);
    let copy = exe.clone();
    let name = "\"Long Folder\\T.EXE\"";
    let (exit, log) = run_command("short_module_path", exe, name, "", move |_, base| {
        fs::create_dir_all(base.join("Long Folder")).unwrap();
        fs::write(base.join("Long Folder/T.EXE"), copy).unwrap();
    });
    assert_eq!(exit, "C:\\LONGFO~1\\T.EXE".len() as u8, "{log}");
}

#[test]
fn the_current_directory_comes_before_the_windows_directory() {
    let places = ["", "WINDOWS", "WINDOWS/SYSTEM", "APP"];
    let (exit, log) = search("search_current", &[], "PICK.DLL", &places);
    assert_eq!(exit, IN_CURRENT, "{log}");
}

#[test]
fn the_windows_directory_comes_before_the_system_directory() {
    let places = ["WINDOWS", "WINDOWS/SYSTEM", "APP"];
    let (exit, log) = search("search_windows", &[], "PICK.DLL", &places);
    assert_eq!(exit, IN_WINDOWS, "{log}");
}

/// Windows 3.1 looks in the directory of the current task's executable
/// only after the system directory, so a program's older copy of a
/// system DLL beside it isn't the one loaded.
#[test]
fn the_system_directory_comes_before_the_programs_directory() {
    let places = ["WINDOWS/SYSTEM", "APP"];
    let (exit, log) = search("search_system", &[], "PICK.DLL", &places);
    assert_eq!(exit, IN_SYSTEM, "{log}");
}

#[test]
fn the_programs_directory_is_searched() {
    let (exit, log) = search("search_app", &[], "PICK.DLL", &["APP"]);
    assert_eq!(exit, IN_APP, "{log}");
}

/// Windows 95 makes a DLL loaded from the system directory one of
/// Known16DLLs, and looks for those there first, before the current
/// directory: once C:\WINDOWS\SYSTEM\PICK.DLL was loaded, C:\PICK.DLL
/// isn't the one LoadLibrary("PICK.DLL") loads.
#[test]
fn a_known_dll_is_looked_for_in_the_system_directory_first() {
    let places = ["", "WINDOWS/SYSTEM"];
    let first = ["C:\\WINDOWS\\SYSTEM\\PICK.DLL"];
    let (exit, log) = search("search_known", &first, "PICK.DLL", &places);
    assert_eq!(exit, IN_SYSTEM, "{log}");
    // Without it, the current directory's comes first.
    let (exit, log) = search("search_unknown", &[], "PICK.DLL", &places);
    assert_eq!(exit, IN_CURRENT, "{log}");
}

/// A value of Known16DLLs stays when its file leaves the system
/// directory, and Windows 95 then looks in the Windows directory before
/// the current one (Microsoft's articles Q141969 and Q149430): the
/// system directory, the Windows directory, the current directory, the
/// task's directory, PATH.
#[test]
fn a_known_dll_moved_away_is_looked_for_in_the_windows_directory_next() {
    let places = ["", "WINDOWS", "WINDOWS/SYSTEM"];
    let system = "C:\\WINDOWS\\SYSTEM\\PICK.DLL";
    let (exit, log) = search_after("search_moved", &[system], &[system], "PICK.DLL", &places);
    assert_eq!(exit, IN_WINDOWS, "{log}");
}

/// A program, started as C:\APP\T.EXE with C:\ the current directory,
/// that runs WinExec("CHILD") and ends with 10h when it gave an
/// instance, or with its error. `places` (directories under C:\) get a
/// CHILD.EXE each, which ends with the place's number in `places` plus
/// 1. The log tells which one ran.
fn exec_search(test: &str, places: &[&str]) -> (u8, String) {
    let mut code = Code::new();
    let name_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", WIN_EXEC)
        .emit(&[
            0x3D, 0x20, 0x00, // cmp ax,20h
            0x72, 0x02, // jb over the next
            0xB0, 0x10, // mov al,10h
        ])
        .exit_al();
    let name = code.here();
    code.emit(b"CHILD\0");
    code.patch(name_at, name);
    let exe = program(&code, CODE);
    let copy = exe.clone();
    let places: Vec<String> = places.iter().map(|p| p.to_string()).collect();
    run_command(test, exe, "APP\\T.EXE", "", move |_, base| {
        fs::create_dir_all(base.join("APP")).unwrap();
        fs::write(base.join("APP").join("T.EXE"), copy).unwrap();
        for (i, place) in places.iter().enumerate() {
            let dir = base.join(place);
            fs::create_dir_all(&dir).unwrap();
            let mut child = Code::new();
            child.emit(&[0xB0, i as u8 + 1]).exit_al(); // mov al,place
            fs::write(dir.join("CHILD.EXE"), program_named("CHILD", &child, CODE)).unwrap();
        }
    })
}

/// WinExec looks for a program named without a directory where
/// LoadLibrary looks for a DLL (Windows 3.1's LoadModule does both),
/// so a program finds one beside itself in its task's directory.
/// Microsoft Setup's bootstrapper starts `_MSTEST` from the CD that way
/// (#1851).
#[test]
fn win_exec_looks_for_a_program_in_the_tasks_directory() {
    let (exit, log) = exec_search("exec_search_app", &["APP"]);
    assert_eq!(exit, 0x10, "{log}");
    assert!(ended_with(&log, 1), "{log}");
}

/// The system directory comes before the task's directory for programs
/// too.
#[test]
fn win_exec_looks_in_the_system_directory_before_the_tasks_directory() {
    let (exit, log) = exec_search("exec_search_system", &["APP", "WINDOWS/SYSTEM"]);
    assert_eq!(exit, 0x10, "{log}");
    assert!(ended_with(&log, 2), "{log}");
    assert!(!ended_with(&log, 1), "{log}");
}

/// A program found nowhere gives error 2, file not found.
#[test]
fn win_exec_of_a_program_found_nowhere_gives_file_not_found() {
    let (exit, log) = exec_search("exec_search_none", &[]);
    assert_eq!(exit, 2, "{log}");
}

/// A DLL that imports another is in C:\LIBS, with a copy of the other
/// beside it and one in C:\APP, the program's directory. Windows looks
/// for the import in the current task's directory, not in that of the
/// DLL that imports it, so C:\APP\INNER.DLL is loaded (16 characters,
/// where C:\LIBS\INNER.DLL has 17).
#[test]
fn a_dlls_import_is_looked_for_in_the_tasks_directory() {
    let mut code = Code::new();
    let outer_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x73, 0x06, // jae over the exit
        0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21, // mov al,2; exit
    ]);
    let inner_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE);
    exit_with_path_length(&mut code);
    let here = code.here();
    code.patch(outer_at, here);
    code.emit(b"C:\\LIBS\\OUTER.DLL\0");
    let here = code.here();
    code.patch(inner_at, here);
    code.emit(b"INNER\0");
    let exe = program(&code, CODE);
    let copy = exe.clone();
    let (exit, log) = run_command("search_import", exe, "APP\\T.EXE", "", move |_, base| {
        let (app, libs) = (base.join("APP"), base.join("LIBS"));
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&libs).unwrap();
        fs::write(app.join("T.EXE"), copy).unwrap();
        fs::write(libs.join("OUTER.DLL"), library_importing("OUTER", "INNER")).unwrap();
        fs::write(libs.join("INNER.DLL"), library("INNER")).unwrap();
        fs::write(app.join("INNER.DLL"), library("INNER")).unwrap();
    });
    assert_eq!(exit, 16, "{log}");
}

/// A program that loads C:\LIBS\PACKED.DLL, then ends with the
/// length of the path of the module that
/// GetModuleHandle(`name`) gives, or 1 for none (2 if the load failed).
fn module_handle_of(test: &str, name: &str, library_name: &str) -> (u8, String) {
    let mut code = Code::new();
    let dll_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x73, 0x06, // jae over the exit
        0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21, // mov al,2; exit
    ]);
    let name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE);
    exit_with_path_length(&mut code);
    let here = code.here();
    code.patch(dll_at, here);
    code.emit(b"C:\\LIBS\\PACKED.DLL\0");
    let here = code.here();
    code.patch(name_at, here);
    code.emit(name.as_bytes()).emit(&[0]);
    run_with(test, program(&code, CODE), |_, base| {
        let libs = base.join("LIBS");
        fs::create_dir_all(&libs).unwrap();
        fs::write(libs.join("PACKED.DLL"), library(library_name)).unwrap();
    })
}

/// KRNL386.EXE finds KERNEL through its loaded filename.
/// Its path is C:\WINDOWS\SYSTEM\KRNL386.EXE (29 characters).
#[test]
fn get_module_handle_finds_kernel_by_its_file_name() {
    let (exit, log) = module_handle_of("handle_krnl386", "krnl386.exe", "PICK");
    assert_eq!(exit, 29, "{log}");
}

/// A DLL's file name finds its module whatever the module is named:
/// C:\LIBS\PACKED.DLL (18 characters) holds the module PICK, which its
/// module name finds too.
#[test]
fn get_module_handle_finds_a_dll_by_its_file_name() {
    let (exit, log) = module_handle_of("handle_file", "C:\\ELSEWHERE\\Packed.Dll", "PICK");
    assert_eq!(exit, 18, "{log}");
    let (exit, log) = module_handle_of("handle_module", "PICK", "PICK");
    assert_eq!(exit, 18, "{log}");
    let (exit, log) = module_handle_of("handle_qualified_module", "PICK.DLL", "PICK");
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn get_module_handle_prefers_a_loaded_timer() {
    let (exit, log) = module_handle_of("handle_loaded_timer", "TIMER", "TIMER");
    assert_eq!(exit, 18, "{log}"); // The path of PACKED.DLL.
    let (exit, log) = module_handle_of("handle_qualified_timer", "TIMER.DLL", "TIMER");
    assert_eq!(exit, 1, "{log}");
}

/// When no TIMER module is loaded, Windows 98 SE gives the caller's CS
/// for the bare name.
#[test]
fn get_module_handle_timer_uses_the_caller_cs() {
    for (name, returns_cs) in [
        ("TIMER", true),
        ("timer", true),
        ("TIMER.DRV", false),
        ("TIMER.DLL", false),
        ("TIMER.EXE", false),
        ("C:\\WINDOWS\\SYSTEM\\TIMER", false),
        ("C:\\WINDOWS\\SYSTEM\\TIMER.DRV", false),
        ("TIMERX", false),
    ] {
        let mut code = Code::new();
        let name_at = code.here() + 2;
        code.push_far(0).call("KERNEL", GET_MODULE_HANDLE);
        if returns_cs {
            code.emit(&[0x0E, 0x5B, 0x39, 0xD8]); // push cs; pop bx; cmp ax,bx
        } else {
            code.emit(&[0x85, 0xC0]); // test ax,ax
        }
        code.emit(&[0x74, 0x06, 0xB0, 0x02]).exit_al(); // je success; mov al,2
        code.emit(&[0xB0, 0x01]).exit_al();
        let here = code.here();
        code.patch(name_at, here);
        code.emit(name.as_bytes()).emit(&[0]);
        let (exit, log) = run("get_module_handle_timer", program(&code, CODE));
        assert_eq!(exit, 1, "{name}: {log}");
    }
}

/// On Windows 98 SE, an unloaded bare MSDOS returns 1 without a module.
#[test]
fn get_module_handle_msdos_uses_a_sentinel() {
    for (name, expected) in [
        ("MSDOS", 1),
        ("msdos", 1),
        ("MSDOS.EXE", 0),
        ("MSDOS.DLL", 0),
        ("C:\\MSDOS", 0),
        ("MSDOSX", 0),
    ] {
        let mut code = Code::new();
        let name_at = code.here() + 2;
        code.push_far(0).call("KERNEL", GET_MODULE_HANDLE);
        code.emit(&[0x3D, expected, 0x00]); // cmp ax,expected
        code.emit(&[0x74, 0x06, 0xB0, 0x02]).exit_al(); // je matched; mov al,2
        if expected == 1 {
            code.emit(&[0x50]).call("KERNEL", GET_MODULE_USAGE); // push ax
            code.emit(&[0x85, 0xC0]); // test ax,ax
            code.emit(&[0x74, 0x06, 0xB0, 0x03]).exit_al(); // je success; mov al,3
        }
        code.emit(&[0xB0, 0x01]).exit_al();
        let here = code.here();
        code.patch(name_at, here);
        code.emit(name.as_bytes()).emit(&[0]);
        let (exit, log) = run("get_module_handle_msdos", program(&code, CODE));
        assert_eq!(exit, 1, "{name}: {log}");
    }

    for (name, expected) in [
        ("MSDOS", 18),
        ("MSDOS.EXE", 1),
        ("MSDOS.DLL", 1),
        ("C:\\MSDOS", 1),
        ("C:\\ELSEWHERE\\PACKED.DLL", 18),
    ] {
        let (exit, log) = module_handle_of("handle_loaded_msdos", name, "MSDOS");
        assert_eq!(exit, expected, "{name}: {log}");
    }
}

#[test]
fn get_module_handle_msdos_sentinel_does_not_match_an_absent_dgroup() {
    let mut code = Code::new();
    let dll_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[0x3D, 0x20, 0x00]); // cmp ax,20h
    code.emit(&[0x73, 0x06, 0xB0, 0x02]).exit_al(); // jae loaded; mov al,2
    code.push(0).push(1).call("KERNEL", GET_MODULE_HANDLE);
    code.emit(&[0x85, 0xC0]); // test ax,ax
    code.emit(&[0x74, 0x06, 0xB0, 0x03]).exit_al(); // je success; mov al,3
    code.emit(&[0xB0, 0x01]).exit_al();
    let here = code.here();
    code.patch(dll_at, here);
    code.emit(b"C:\\PICK.DLL\0");
    let (exit, log) = run_with(
        "get_module_handle_msdos_numeric",
        program(&code, CODE),
        |_, base| fs::write(base.join("PICK.DLL"), library("PICK")).unwrap(),
    );
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn kernel_clears_the_msdos_sentinel_name_buffers() {
    const GET_MODULE_NAME: u16 = 27;
    for ordinal in [GET_MODULE_NAME, GET_MODULE_FILE_NAME] {
        let mut code = Code::new();
        code.emit(&[0xC6, 0x06, 0x20, 0x00, b'X']); // mov byte ptr [20h],'X'
        code.push(1).emit(&[0x1E]).push(0x20).push(0x80);
        code.call("KERNEL", ordinal);
        code.emit(&[0x0A, 0x06, 0x20, 0x00]); // or al,[20h]
        code.emit(&[0x85, 0xC0]); // test ax,ax
        code.emit(&[0x74, 0x06, 0xB0, 0x02]).exit_al(); // je success; mov al,2
        code.emit(&[0xB0, 0x01]).exit_al();
        let (exit, log) = run("get_module_name_msdos", program(&code, CODE));
        assert_eq!(exit, 1, "KERNEL.{ordinal}: {log}");
    }
}

#[test]
fn kernel_reports_no_version_or_heap_for_the_msdos_sentinel() {
    const LOCAL_INIT: u16 = 4;
    const GET_HEAP_SPACES: u16 = 138;
    const GET_EXP_WIN_VER: u16 = 167;
    for ordinal in [GET_HEAP_SPACES, GET_EXP_WIN_VER] {
        let mut code = Code::new();
        if ordinal == GET_HEAP_SPACES {
            code.push(0).push(0x200).push(0x600).call("KERNEL", LOCAL_INIT);
            code.emit(&[0x1E]).call("KERNEL", GET_HEAP_SPACES); // push ds
            code.emit(&[0x09, 0xD0]); // or ax,dx
            code.emit(&[0x75, 0x06, 0xB0, 0x03]).exit_al(); // jne heap; mov al,3
        }
        code.push(1).call("KERNEL", ordinal);
        if ordinal == GET_HEAP_SPACES {
            code.emit(&[0x09, 0xD0]); // or ax,dx
        }
        code.emit(&[0x85, 0xC0]); // test ax,ax
        code.emit(&[0x74, 0x06, 0xB0, 0x02]).exit_al(); // je success; mov al,2
        code.emit(&[0xB0, 0x01]).exit_al();
        let (exit, log) = run("get_module_properties_msdos", program(&code, CODE));
        assert_eq!(exit, 1, "KERNEL.{ordinal}: {log}");
    }
}

/// A DLL named `name` that imports the DLL `dll`, whose LibMain returns
/// 1.
fn library_importing(name: &str, dll: &str) -> Vec<u8> {
    library_importing_all(name, &[dll])
}

/// A DLL named `name` that imports the DLLs `dlls`, in that order, whose
/// LibMain returns 1.
fn library_importing_all(name: &str, dlls: &[&str]) -> Vec<u8> {
    let mut b = ne::Builder::new(name, ne::LIBMODULE);
    for dll in dlls {
        b.import_module(dll);
    }
    let text = b.segment(ne::SegmentSpec {
        data: vec![0xB8, 0x01, 0x00, 0xCB], // mov ax,1; retf
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    b.entry_point(text, 0);
    b.build()
}

/// Code that ends the program with `fail` unless a module of the name
/// is loaded, when `loaded`, or isn't, when not. It returns where the
/// name's offset goes, which is patched once the name has its place.
fn check_loaded(code: &mut Code, loaded: bool, fail: u8) -> u16 {
    let name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE);
    let skip = if loaded { 0x75 } else { 0x74 }; // jnz or jz
    code.emit(&[
        0x0B, 0xC0, // or ax,ax
        skip, 0x06, // over the exit
        0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21, // mov al,fail; exit
    ]);
    name_at
}

#[test]
fn dlls_that_import_each_other_go_with_their_last_user() {
    // A.DLL and B.DLL import each other, as MS Setup's MSSHLSTF and
    // MSCOMSTF do, and C.DLL imports B. The program loads A, then C,
    // then frees A: B and A stay, since C imports B and B imports A.
    // Then it frees C, and all three go, as KERNEL counts each module
    // once for each load that reaches it (IncExeUsage), not for each
    // import. It ends with 1, or with the number of the check that
    // failed.
    let mut code = Code::new();
    let a_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    let c_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[0x8B, 0xF8]); // mov di,ax
    code.emit(&[0x56]).call("KERNEL", FREE_LIBRARY); // push si
    let names = [
        check_loaded(&mut code, true, 2),
        check_loaded(&mut code, true, 3),
    ];
    code.emit(&[0x57]).call("KERNEL", FREE_LIBRARY); // push di
    let gone = [
        check_loaded(&mut code, false, 4),
        check_loaded(&mut code, false, 5),
        check_loaded(&mut code, false, 6),
    ];
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    for (at, text) in [(a_at, &b"C:\\A.DLL\0"[..]), (c_at, b"C:\\C.DLL\0")] {
        let here = code.here();
        code.patch(at, here);
        code.emit(text);
    }
    for (at, text) in names.iter().zip([b"A\0", b"B\0"]) {
        let here = code.here();
        code.patch(*at, here);
        code.emit(text);
    }
    for (at, text) in gone.iter().zip([b"A\0", b"B\0", b"C\0"]) {
        let here = code.here();
        code.patch(*at, here);
        code.emit(text);
    }
    let (exit, log) = run_with("circular_imports", program(&code, CODE), |_, base| {
        fs::write(base.join("A.DLL"), library_importing("A", "B")).unwrap();
        fs::write(base.join("B.DLL"), library_importing("B", "A")).unwrap();
        fs::write(base.join("C.DLL"), library_importing("C", "B")).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_load_that_fails_takes_away_the_modules_it_loaded() {
    // A.DLL imports B.DLL, then MISSING.DLL, which isn't there, and B
    // and C.DLL import each other. LoadLibrary of A fails, and A, B and
    // C go with it, as none of them has a user. It ends with 1, or with
    // the number of the check that failed.
    let mut code = Code::new();
    let a_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,32
        0x72, 0x06, // jb over the exit
        0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21, // mov al,2; exit
    ]);
    let gone = [
        check_loaded(&mut code, false, 3),
        check_loaded(&mut code, false, 4),
        check_loaded(&mut code, false, 5),
    ];
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let here = code.here();
    code.patch(a_at, here);
    code.emit(b"C:\\A.DLL\0");
    for (at, text) in gone.iter().zip([b"A\0", b"B\0", b"C\0"]) {
        let here = code.here();
        code.patch(*at, here);
        code.emit(text);
    }
    let (exit, log) = run_with("failed_import", program(&code, CODE), |_, base| {
        let a = library_importing_all("A", &["B", "MISSING"]);
        fs::write(base.join("A.DLL"), a).unwrap();
        fs::write(base.join("B.DLL"), library_importing("B", "C")).unwrap();
        fs::write(base.join("C.DLL"), library_importing("C", "B")).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

/// USER's CreateWindow, RegisterClass and DefWindowProc.
const CREATE_WINDOW: u16 = 41;
const REGISTER_CLASS: u16 = 57;
const DEF_WINDOW_PROC: u16 = 107;

/// The places in a code segment that `register_probe` and
/// `create_probe` read: the class's name and its window procedure.
#[derive(Default)]
struct Probe {
    names_at: Vec<u16>,
    proc_at: Option<u16>,
}

/// Code that registers the class "Probe", global (CS_GLOBALCLASS) if
/// `global`, with the instance in AX, from a WNDCLASS on the stack: AX
/// is then RegisterClass's atom, or 0. `finish_probe` writes the name
/// and the procedure.
fn register_probe(code: &mut Code, probe: &mut Probe, global: bool) {
    register_probe_styled(code, probe, if global { 0x4000 } else { 0 });
}

/// `register_probe`, with the class style `style`.
fn register_probe_styled(code: &mut Code, probe: &mut Probe, style: u16) {
    register_probe_named(code, probe, style, None);
}

fn register_probe_named(code: &mut Code, probe: &mut Probe, style: u16, number: Option<u16>) {
    let [lo, hi] = style.to_le_bytes();
    code.emit(&[
        0x83, 0xEC, 0x1A, // sub sp,26
        0x8B, 0xDC, // mov bx,sp
        0x36, 0xC7, 0x07, lo, hi, // mov word [ss:bx],style
    ]);
    probe.proc_at = Some(code.here() + 4);
    code.emit(&[
        0x36, 0xC7, 0x47, 0x02, 0x00, 0x00, // mov word [ss:bx+2],proc
        0x36, 0x8C, 0x4F, 0x04, // mov [ss:bx+4],cs
        0x36, 0x89, 0x47, 0x0A, // mov [ss:bx+10],ax: the instance
    ]);
    // No extra bytes, icon, cursor, brush or menu.
    for at in [6, 8, 12, 14, 16, 18, 20] {
        code.emit(&[0x36, 0xC7, 0x47, at, 0x00, 0x00]);
    }
    let [lo, hi] = number.unwrap_or(0).to_le_bytes();
    if number.is_none() {
        probe.names_at.push(code.here() + 4);
    }
    code.emit(&[0x36, 0xC7, 0x47, 0x16, lo, hi]); // mov word [ss:bx+22],name
    if number.is_some() {
        code.emit(&[0x36, 0xC7, 0x47, 0x18, 0x00, 0x00]); // mov word [ss:bx+24],0
    } else {
        code.emit(&[0x36, 0x8C, 0x4F, 0x18]); // mov [ss:bx+24],cs
    }
    code.emit(&[0x16, 0x53]); // push ss; push bx
    code.call("USER", REGISTER_CLASS);
    code.emit(&[0x83, 0xC4, 0x1A]); // add sp,26
}

/// Code that makes a popup window of the class "Probe" with the
/// instance in DI, and leaves it there: AX is then its handle, or 0.
fn create_probe(code: &mut Code, probe: &mut Probe) {
    create_probe_at(code, probe, false, [0, 0, 10, 10]);
}

/// `create_probe`, the window shown at once (WS_VISIBLE) if `visible`,
/// at `place`: x, y, width and height on the screen.
fn create_probe_at(code: &mut Code, probe: &mut Probe, visible: bool, place: [u16; 4]) {
    create_probe_owned(code, probe, visible, place, false);
}

/// `create_probe_at`, the window owned by the one whose handle is in SI
/// if `owned`.
fn create_probe_owned(
    code: &mut Code,
    probe: &mut Probe,
    visible: bool,
    place: [u16; 4],
    owned: bool,
) {
    probe.names_at.push(code.here() + 2);
    code.push_far(0); // the class
    probe.names_at.push(code.here() + 2);
    code.push_far(0); // the title: the class's name too
    code.push(if visible { 0x9000 } else { 0x8000 }).push(0); // WS_POPUP
    for v in place {
        code.push(v); // the place and the size
    }
    if owned {
        code.emit(&[0x56]); // push si: the owner
    } else {
        code.push(0); // no parent
    }
    code.push(0); // no menu
    code.emit(&[0x57]); // push di: the instance
    code.push(0).push(0).call("USER", CREATE_WINDOW);
}

/// The class's name, and its window procedure (a jump to
/// DefWindowProc), at the end of `code`.
fn finish_probe(code: &mut Code, probe: Probe) {
    finish_named_probe(code, probe, b"Probe\0");
}

fn finish_named_probe(code: &mut Code, probe: Probe, name: &[u8]) {
    let here = code.here();
    for at in probe.names_at {
        code.patch(at, here);
    }
    code.emit(name);
    if let Some(at) = probe.proc_at {
        let here = code.here();
        code.patch(at, here);
        let user = code.module("USER");
        let target = ne::Target::Ordinal {
            module: user,
            ordinal: DEF_WINDOW_PROC,
        };
        let at = code.here() + 1;
        code.emit(&[0xEA, 0xFF, 0xFF, 0x00, 0x00]); // jmp far DefWindowProc
        code.fixup(at, ne::ADDR_FARPTR, target);
    }
}

#[test]
fn an_integer_window_class_can_be_created_by_its_decimal_name() {
    let mut code = Code::new();
    let mut probe = Probe::default();
    code.emit(&[0x8B, 0xC7]); // mov ax,di: its instance
    register_probe_named(&mut code, &mut probe, 0, Some(500));
    code.emit(&[
        0x3D, 0xF4, 0x01, // cmp ax,500
        0x74, 0x06, // je over the exit
        0xB0, 0x01, 0xB4, 0x4C, 0xCD, 0x21, // exit 1
    ]);
    create_probe(&mut code, &mut probe);
    exit_if_zero(&mut code, 2);
    code.emit(&[0x8B, 0xF0]); // mov si,ax: the created window
    code.push(0).push(500).push(0).push(0).call("USER", FIND_WINDOW);
    code.emit(&[
        0x3B, 0xC6, // cmp ax,si
        0xB0, 0x03, // mov al,3
        0x75, 0x02, // jne over xor al,al
        0x30, 0xC0, // xor al,al
    ]).exit_al();
    finish_named_probe(&mut code, probe, b"#000500\0");
    let (exit, log) = run("integer_window_class", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn an_application_cannot_unregister_the_system_dialog_class() {
    const UNREGISTER_CLASS: u16 = 403;
    const GET_CLASS_INFO: u16 = 404;
    let mut code = Code::new();
    let name = code.here() + 2;
    code.push_far(0).emit(&[0x57]).call("USER", UNREGISTER_CLASS);
    code.emit(&[
        0x09, 0xC0, // or ax,ax
        0x74, 0x06, // jz over the exit
        0xB0, 0x01, 0xB4, 0x4C, 0xCD, 0x21, // exit 1
    ]);
    code.push(0).push(0).push(32770).emit(&[0x1E]).push(0x40);
    code.call("USER", GET_CLASS_INFO);
    exit_if_zero(&mut code, 2);
    code.emit(&[0x31, 0xC0]).exit_al(); // exit 0
    code.patch(name, code.here());
    code.emit(b"#00032770\0");
    let (exit, log) = run("system_dialog_class_is_retained", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn windows_30_classes_return_boolean_registration_results() {
    let mut code = Code::new();
    let cases = [
        (Some(500), 1, true),
        (None, 1, true),
        (Some(500), 0, true),
        (Some(501), 0, false),
    ];
    let mut probes: [_; 4] = std::array::from_fn(|_| Probe::default());
    for (index, (probe, (number, expected, has_owner))) in
        probes.iter_mut().zip(cases).enumerate()
    {
        if has_owner {
            code.emit(&[0x8B, 0xC7]); // mov ax,di: its instance
        } else {
            code.emit(&[0x31, 0xC0]); // xor ax,ax: no owning instance
        }
        register_probe_named(&mut code, probe, 0, number);
        code.emit(&[
            0x83, 0xF8, expected, // cmp ax,expected
            0x74, 0x06, // je over the exit
            0xB0, (index + 1) as u8, 0xB4, 0x4C, 0xCD, 0x21, // exit
        ]);
    }
    code.emit(&[0x31, 0xC0]).exit_al(); // exit 0
    for probe in probes {
        finish_probe(&mut code, probe);
    }
    let mut exe = program(&code, CODE);
    let ne = u32::from_le_bytes(exe[0x3C..0x40].try_into().unwrap()) as usize;
    exe[ne + 0x3E..ne + 0x40].copy_from_slice(&0x0300_u16.to_le_bytes());
    let (exit, log) = run("windows_30_class_bool", exe);
    assert_eq!(exit, 0, "{log}");
}

/// `mov al,exit`, and the end of the program, if AX is 0.
fn exit_if_zero(code: &mut Code, exit: u8) {
    code.emit(&[
        0x0B, 0xC0, // or ax,ax
        0x75, 0x06, // jnz over the exit
        0xB0, exit, 0xB4, 0x4C, 0xCD, 0x21, // mov al,exit; exit
    ]);
}

/// A library's classes are unregistered when the library is freed, as
/// Windows 3.1's and Windows 95's USER does when KERNEL frees a module:
/// a global class registered with the instance of C:\PROBE.DLL is gone
/// once FreeLibrary has freed it, so the program can register its own
/// global class of that name. Exit code 1, 2 if LoadLibrary failed, 3 if
/// the library's class wasn't registered, 4 if the program's wasn't.
#[test]
fn a_freed_librarys_classes_are_unregistered() {
    let mut code = Code::new();
    let mut probe = Probe::default();
    let path_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x73, 0x06, // jae over the exit
        0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21, // mov al,2; exit
        0x8B, 0xF0, // mov si,ax: the library
    ]);
    register_probe(&mut code, &mut probe, true);
    exit_if_zero(&mut code, 3);
    code.emit(&[0x56]).call("KERNEL", FREE_LIBRARY); // push si
    code.emit(&[0x8B, 0xC7]); // mov ax,di: the program's instance
    register_probe(&mut code, &mut probe, true);
    exit_if_zero(&mut code, 4);
    code.emit(&[0xB0, 0x01]).exit_al();
    let path = code.here();
    code.patch(path_at, path);
    code.emit(b"C:\\PROBE.DLL\0");
    finish_probe(&mut code, probe);
    let (exit, log) = run_with("freed_library_classes", program(&code, CODE), |_, base| {
        fs::write(base.join("PROBE.DLL"), library("PROBE")).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

/// C:\CHILD.EXE: it registers the class "Probe" with its instance,
/// global if `global`, makes a window of it if `window` and leaves it
/// there, and ends with 5; with 6 if RegisterClass failed, 7 if
/// CreateWindow did.
fn probe_child(global: bool, window: bool) -> Vec<u8> {
    let mut child = Code::new();
    let mut probe = Probe::default();
    child.emit(&[0x8B, 0xC7]); // mov ax,di: its instance
    register_probe(&mut child, &mut probe, global);
    exit_if_zero(&mut child, 6);
    if window {
        create_probe(&mut child, &mut probe);
        exit_if_zero(&mut child, 7);
    }
    child.emit(&[0xB0, 0x05]).exit_al();
    finish_probe(&mut child, probe);
    program(&child, CODE)
}

/// Code that starts C:\CHILD.EXE and waits until it has ended and its
/// module is gone (Yield, GetModuleUsage), or ends with 2 if WinExec
/// failed. The place of the path's offset is put in `paths_at`.
fn run_child(code: &mut Code, paths_at: &mut Vec<u16>) {
    paths_at.push(code.here() + 2);
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC); // SW_SHOWNORMAL
    code.emit(&[
        0x3D, 0x20, 0x00, // cmp ax,20h
        0x73, 0x06, // jae over the exit
        0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21, // mov al,2; exit
        0x8B, 0xF0, // mov si,ax: the child's instance
    ]);
    let wait = code.here();
    code.call("KERNEL", YIELD).emit(&[0x56]); // push si
    code.call("KERNEL", GET_MODULE_USAGE);
    let back = wait as i32 - (code.here() as i32 + 4);
    code.emit(&[0x0B, 0xC0, 0x75, back as u8]); // or ax,ax; jnz wait
}

/// A program runs C:\CHILD.EXE (`probe_child(true, window)`) to its
/// end, then registers a global class "Probe" itself: 1, or 4 if that
/// failed.
fn after_global_child(test: &str, window: bool) -> (u8, String) {
    let mut code = Code::new();
    let mut probe = Probe::default();
    let mut paths_at = Vec::new();
    run_child(&mut code, &mut paths_at);
    code.emit(&[0x8B, 0xC7]); // mov ax,di: the program's instance
    register_probe(&mut code, &mut probe, true);
    exit_if_zero(&mut code, 4);
    code.emit(&[0xB0, 0x01]).exit_al();
    let path = code.here();
    for at in paths_at {
        code.patch(at, path);
    }
    code.emit(b"C:\\CHILD.EXE\0");
    finish_probe(&mut code, probe);
    let child = probe_child(true, window);
    run_with(test, program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    })
}

/// A program's classes are unregistered when it ends while other
/// programs go on: once C:\CHILD.EXE, which registered the global class
/// "Probe", has ended, the program registers a global class of that
/// name.
#[test]
fn an_ended_programs_classes_are_unregistered() {
    let (exit, log) = after_global_child("ended_program_classes", false);
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// The windows a program leaves when it ends go with it, and so its
/// classes, which those windows kept, are unregistered too.
#[test]
fn an_ended_programs_classes_go_with_the_windows_it_left() {
    let (exit, log) = after_global_child("ended_program_window_classes", true);
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// USER's ShowWindow, ValidateRect, GetUpdateRect and SetWindowPos,
/// SW_SHOWNA, and SetWindowPos's flags SWP_NOSIZE, SWP_NOMOVE,
/// SWP_NOACTIVATE and SWP_SHOWWINDOW together.
const SHOW_WINDOW: u16 = 42;
const VALIDATE_RECT: u16 = 127;
const GET_UPDATE_RECT: u16 = 190;
const SET_WINDOW_POS: u16 = 232;
const SW_SHOWNA: u16 = 8;
const SWP_SHOW_IN_PLACE: u16 = 0x53;

/// Where the window C:\CHILD.EXE leaves is, against the program's at
/// (100, 100), 50 by 50.
#[derive(Clone, Copy, PartialEq)]
enum ChildWindow {
    /// No window.
    None,
    /// Over the program's, in the same place.
    Over,
    /// Over it, in the same place, of a class with CS_SAVEBITS.
    OverSavingBits,
    /// Beside it, at (200, 100): they don't overlap.
    Beside,
    /// Under it, at (80, 80), at the bottom of the windows: the
    /// program's covers part of it.
    Under,
}

/// A program shows a window at (100, 100) and validates it, runs
/// C:\CHILD.EXE to its end, and ends with 10 if its window has nothing
/// to paint then (GetUpdateRect), 11 if it has; 3 if RegisterClass
/// failed, 4 if CreateWindow did. The child registers "Probe", shows a
/// window of it where `window` says and leaves it there, and ends with
/// 5.
fn update_after_child(test: &str, window: ChildWindow) -> (u8, String) {
    let mut code = Code::new();
    let mut probe = Probe::default();
    let mut paths_at = Vec::new();
    code.emit(&[0x8B, 0xC7]); // mov ax,di: the program's instance
    register_probe(&mut code, &mut probe, false);
    exit_if_zero(&mut code, 3);
    create_probe_at(&mut code, &mut probe, true, [100, 100, 50, 50]);
    exit_if_zero(&mut code, 4);
    let [a, b] = HWND.to_le_bytes();
    code.emit(&[0xA3, a, b]); // mov [HWND],ax
    code.emit(&[0xFF, 0x36, a, b]) // push word [HWND]
        .push(0)
        .push(0) // the whole window
        .call("USER", VALIDATE_RECT);
    run_child(&mut code, &mut paths_at);
    code.emit(&[0xFF, 0x36, a, b]) // push word [HWND]
        .push(0)
        .push(0) // no rectangle
        .push(0) // no erasing
        .call("USER", GET_UPDATE_RECT);
    code.emit(&[0x04, 0x0A]).exit_al(); // add al,10
    let path = code.here();
    for at in paths_at {
        code.patch(at, path);
    }
    code.emit(b"C:\\CHILD.EXE\0");
    finish_probe(&mut code, probe);
    let mut child = Code::new();
    let mut probe = Probe::default();
    child.emit(&[0x8B, 0xC7]); // mov ax,di: its instance
    let style = if window == ChildWindow::OverSavingBits {
        0x0800 // CS_SAVEBITS
    } else {
        0
    };
    register_probe_styled(&mut child, &mut probe, style);
    exit_if_zero(&mut child, 6);
    let place = match window {
        ChildWindow::None => None,
        ChildWindow::Over | ChildWindow::OverSavingBits => Some([100, 100, 50, 50]),
        ChildWindow::Beside => Some([200, 100, 50, 50]),
        ChildWindow::Under => Some([80, 80, 50, 50]),
    };
    if let Some(place) = place {
        // Shown without taking the activation, which would wait for the
        // program, busy in its loop, to answer.
        create_probe_at(&mut child, &mut probe, false, place);
        exit_if_zero(&mut child, 7);
        child.emit(&[0x50]); // push ax: the window
        if window == ChildWindow::Under {
            child
                .push(1) // HWND_BOTTOM
                .push(0)
                .push(0)
                .push(0)
                .push(0)
                .push(SWP_SHOW_IN_PLACE)
                .call("USER", SET_WINDOW_POS);
        } else {
            child.push(SW_SHOWNA).call("USER", SHOW_WINDOW);
        }
    }
    child.emit(&[0xB0, 0x05]).exit_al();
    finish_probe(&mut child, probe);
    let child = program(&child, CODE);
    run_with(test, program(&code, CODE), |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    })
}

/// A program that ends without windows changes nothing on the screen,
/// as on Windows 3.1 and 95: the other programs' windows have nothing
/// new to paint. The emulator painted the whole screen again whenever a
/// task ended, and a window painted then with a palette realized in the
/// background kept those colors once its palette came to the
/// foreground (MS Setup's background in Video for Windows' setup, after
/// its display profiler ended).
#[test]
fn an_ended_program_without_windows_leaves_the_others_painted() {
    let (exit, log) = update_after_child("ended_program_no_repaint", ChildWindow::None);
    assert_eq!(exit, 10, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// The window a program leaves when it ends goes with it, and what was
/// under it paints again: the window under it needs painting.
#[test]
fn an_ended_programs_window_uncovers_the_one_under_it() {
    let (exit, log) = update_after_child("ended_program_uncovers", ChildWindow::Over);
    assert_eq!(exit, 11, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// Only what an ended program's windows showed paints again: a window
/// beside them has nothing to paint.
#[test]
fn an_ended_programs_window_leaves_one_beside_it_painted() {
    let (exit, log) = update_after_child("ended_program_beside", ChildWindow::Beside);
    assert_eq!(exit, 10, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// A window of a CS_SAVEBITS class that an ended program leaves gives
/// back the screen it kept as it goes, as DestroyWindow's hide does on
/// Windows: the window under it, which changed nothing while it was
/// covered, has nothing to paint.
#[test]
fn an_ended_programs_window_that_saves_bits_gives_them_back() {
    let (exit, log) = update_after_child("ended_program_saves_bits", ChildWindow::OverSavingBits);
    assert_eq!(exit, 10, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// A window over an ended program's window covered that part of it, so
/// nothing changes there as it goes, as when DestroyWindow hides a
/// window on Windows: the window above has nothing to paint.
#[test]
fn an_ended_programs_window_leaves_the_one_over_it_painted() {
    let (exit, log) = update_after_child("ended_program_under", ChildWindow::Under);
    assert_eq!(exit, 10, "{log}");
    assert!(log.contains("ended with exit code 5"), "{log}");
}

/// What a program does to its window at (80, 80), 50 by 50, which its
/// window at (100, 100) overlaps: `update_after_change`.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// ShowWindow(SW_HIDE), with the window at (100, 100) above it.
    Hide,
    /// SetWindowPos moves it to (0, 0), with the window at (100, 100)
    /// above it.
    Move,
    /// SetWindowPos(HWND_BOTTOM) takes it under the window at (100, 100)
    /// from above it, in place.
    Lower,
    /// SetWindowPos(HWND_BOTTOM) takes its owner, at (0, 0), 30 by 30,
    /// to the bottom, and it goes with it, under the window at
    /// (100, 100) from above it, in place.
    LowerOwner,
}

/// A program shows a window at (80, 80) and one at (100, 100), the
/// second above the first, or under it for `Change::Lower` and
/// `Change::LowerOwner`, validates the one at (100, 100), changes the
/// one at (80, 80) as `change` says, and ends with 10 if the window at
/// (100, 100) has nothing to paint then (GetUpdateRect), 11 if it has;
/// 3 if RegisterClass failed, 4 if CreateWindow did.
fn update_after_change(test: &str, change: Change) -> (u8, String) {
    let mut code = Code::new();
    let mut probe = Probe::default();
    code.emit(&[0x8B, 0xC7]); // mov ax,di: the program's instance
    register_probe(&mut code, &mut probe, false);
    exit_if_zero(&mut code, 3);
    let [a, b] = HWND.to_le_bytes();
    let create_other = |code: &mut Code, probe: &mut Probe| {
        create_probe_at(code, probe, true, [80, 80, 50, 50]);
        exit_if_zero(code, 4);
        code.emit(&[0x8B, 0xF0]); // mov si,ax
    };
    if matches!(change, Change::Hide | Change::Move) {
        create_other(&mut code, &mut probe);
    }
    create_probe_at(&mut code, &mut probe, true, [100, 100, 50, 50]);
    exit_if_zero(&mut code, 4);
    code.emit(&[0xA3, a, b]); // mov [HWND],ax
    match change {
        Change::Lower => create_other(&mut code, &mut probe),
        Change::LowerOwner => {
            create_probe_at(&mut code, &mut probe, true, [0, 0, 30, 30]);
            exit_if_zero(&mut code, 4);
            code.emit(&[0x8B, 0xF0]); // mov si,ax: the owner
            create_probe_owned(&mut code, &mut probe, true, [80, 80, 50, 50], true);
            exit_if_zero(&mut code, 4);
        }
        Change::Hide | Change::Move => {}
    }
    code.emit(&[0xFF, 0x36, a, b]) // push word [HWND]
        .push(0)
        .push(0) // the whole window
        .call("USER", VALIDATE_RECT);
    code.emit(&[0x56]); // push si: the window at (80, 80), or its owner
    match change {
        Change::Hide => {
            code.push(0).call("USER", SHOW_WINDOW); // SW_HIDE
        }
        Change::Move => {
            // SWP_NOSIZE, SWP_NOZORDER and SWP_NOACTIVATE.
            code.push(0)
                .push(0)
                .push(0)
                .push(0)
                .push(0)
                .push(0x15)
                .call("USER", SET_WINDOW_POS);
        }
        Change::Lower | Change::LowerOwner => {
            // HWND_BOTTOM; SWP_NOSIZE, SWP_NOMOVE and SWP_NOACTIVATE.
            code.push(1)
                .push(0)
                .push(0)
                .push(0)
                .push(0)
                .push(0x13)
                .call("USER", SET_WINDOW_POS);
        }
    }
    code.emit(&[0xFF, 0x36, a, b]) // push word [HWND]
        .push(0)
        .push(0) // no rectangle
        .push(0) // no erasing
        .call("USER", GET_UPDATE_RECT);
    code.emit(&[0x04, 0x0A]).exit_al(); // add al,10
    finish_probe(&mut code, probe);
    run(test, program(&code, CODE))
}

/// A window that hides uncovers only what showed of it: the window
/// above it, which covered the rest, has nothing to paint, as on
/// Windows.
#[test]
fn a_hidden_window_leaves_the_one_over_it_painted() {
    let (exit, log) = update_after_change("hide_under", Change::Hide);
    assert_eq!(exit, 10, "{log}");
}

/// The same for a window that moves away from under another.
#[test]
fn a_moved_window_leaves_the_one_over_it_painted() {
    let (exit, log) = update_after_change("move_under", Change::Move);
    assert_eq!(exit, 10, "{log}");
}

/// A window that goes down under another in place uncovers it where it
/// showed over it: that one has that part to paint.
#[test]
fn a_lowered_window_uncovers_the_one_it_went_under() {
    let (exit, log) = update_after_change("lower_over", Change::Lower);
    assert_eq!(exit, 11, "{log}");
}

/// The same for a window that goes down with its owner: HWND_BOTTOM
/// takes the windows a window owns down with it, just above it, and
/// those that come above them show where they showed.
#[test]
fn a_window_lowered_with_its_owner_uncovers_the_one_it_went_under() {
    let (exit, log) = update_after_change("lower_owned_over", Change::LowerOwner);
    assert_eq!(exit, 11, "{log}");
}

/// Where the class test keeps the library's instance and its WNDCLASS.
const LIB: u16 = 0x20;
const WNDCLASS: u16 = 0x40;

/// `mov word [at],value`. Where `value` is, to patch.
fn store_word(code: &mut Code, at: u16, value: u16) -> u16 {
    let [a, b] = at.to_le_bytes();
    let [v, w] = value.to_le_bytes();
    let operand = code.here() + 4;
    code.emit(&[0xC7, 0x06, a, b, v, w]);
    operand
}

/// `mov [at],cs`.
fn store_cs(code: &mut Code, at: u16) {
    let [a, b] = at.to_le_bytes();
    code.emit(&[0x8C, 0x0E, a, b]);
}

/// Code that registers a class for the instance in [LIB], with its
/// WNDCLASS at WNDCLASS: the atom in AX. Where the offsets of its window
/// procedure and its name (both in the code segment) go, to patch.
fn register_class(code: &mut Code) -> (u16, u16) {
    store_word(code, WNDCLASS, 0); // style
    let proc = store_word(code, WNDCLASS + 2, 0);
    store_cs(code, WNDCLASS + 4);
    store_word(code, WNDCLASS + 6, 0); // cbClsExtra
    store_word(code, WNDCLASS + 8, 0); // cbWndExtra
    let [a, b] = LIB.to_le_bytes();
    code.emit(&[0xA1, a, b]); // mov ax,[LIB]
    let [a, b] = (WNDCLASS + 10).to_le_bytes();
    code.emit(&[0xA3, a, b]); // mov [hInstance],ax
    for at in [12, 14, 16, 18, 20] {
        store_word(code, WNDCLASS + at, 0); // icon, cursor, brush, menu
    }
    let name = store_word(code, WNDCLASS + 22, 0);
    store_cs(code, WNDCLASS + 24);
    code.emit(&[0x1E])
        .push(WNDCLASS)
        .call("USER", REGISTER_CLASS);
    (proc, name)
}

/// Windows 3.1 frees a module's window classes with the module. A class
/// registered for a library's instance goes when FreeLibrary frees the
/// library, so the library loaded again registers its class again. A
/// class left behind kept the name, and the new instance could be the
/// old one's: its RegisterClass failed and its windows got the old
/// class, with a window procedure in code that had gone (Memphis Math's
/// MMAP after STORYBRD). The program ends with 1 if the first
/// RegisterClass fails, 2 if the second does, else with 0.
#[test]
fn a_freed_librarys_classes_go_with_it() {
    let mut code = Code::new();
    let mut paths = Vec::new();
    let mut operands = Vec::new();
    for fail in [1u8, 2] {
        paths.push(code.here() + 2);
        code.push_far(0).call("KERNEL", LOAD_LIBRARY);
        let [a, b] = LIB.to_le_bytes();
        code.emit(&[0xA3, a, b]); // mov [LIB],ax
        operands.push(register_class(&mut code));
        code.emit(&[0x85, 0xC0]) // test ax,ax
            .emit(&[0x75, 0x06]) // jnz over the exit
            .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
        if fail == 1 {
            code.emit(&[0xFF, 0x36, a, b]) // push word [LIB]
                .call("KERNEL", FREE_LIBRARY);
        }
    }
    code.emit(&[0xB0, 0x00]).exit_al();
    let proc = code.here();
    code.emit(&[0x33, 0xC0, 0x99, 0xCA, 0x0A, 0x00]); // xor ax,ax; cwd; retf 10
    let name = code.here();
    code.emit(b"MINE\0");
    let path = code.here();
    code.emit(b"C:\\LIB.DLL\0");
    for at in paths {
        code.patch(at, path);
    }
    for (proc_at, name_at) in operands {
        code.patch(proc_at, proc);
        code.patch(name_at, name);
    }
    let (exit, log) = run_with("freed_classes", program(&code, CODE), |_, base| {
        fs::write(base.join("LIB.DLL"), library("LIB")).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
}

/// USER's IsWindow, SetWindowLong and KERNEL's GetProcAddress.
const IS_WINDOW: u16 = 47;
const SET_WINDOW_LONG: u16 = 136;
const GET_PROC_ADDRESS: u16 = 50;

/// Where these tests keep the program's instance and its window.
const INSTANCE: u16 = 0x22;
const HWND: u16 = 0x24;

/// `push word [at]`.
fn push_word(code: &mut Code, at: u16) {
    let [a, b] = at.to_le_bytes();
    code.emit(&[0xFF, 0x36, a, b]);
}

/// `mov [at],ax`.
fn keep_ax(code: &mut Code, at: u16) {
    let [a, b] = at.to_le_bytes();
    code.emit(&[0xA3, a, b]);
}

/// Code that makes a hidden window of the class whose name's offset goes
/// where it says, for the instance at `instance`: [HWND].
fn make_window(code: &mut Code, instance: u16) -> u16 {
    let class_at = code.here() + 2;
    code.push_far(0)
        .push(0) // title
        .push(0)
        .push(0x8000) // WS_POPUP
        .push(0)
        .push(0)
        .push(0)
        .push(10)
        .push(10)
        .push(0) // parent
        .push(0); // menu
    push_word(code, instance);
    code.push(0).push(0).call("USER", CREATE_WINDOW);
    keep_ax(code, HWND);
    class_at
}

/// A window procedure in the program that calls DefWindowProc: its offset.
fn def_procedure(code: &mut Code) -> u16 {
    let proc = code.here();
    code.emit(&[
        0x55, 0x8B, 0xEC, // push bp; mov bp,sp
        0xFF, 0x76, 0x0E, // push word [bp+0Eh]: hwnd
        0xFF, 0x76, 0x0C, // push word [bp+0Ch]: msg
        0xFF, 0x76, 0x0A, // push word [bp+0Ah]: wParam
        0xFF, 0x76, 0x08, // push word [bp+8]: lParam
        0xFF, 0x76, 0x06, // push word [bp+6]
    ])
    .call("USER", DEF_WINDOW_PROC)
    .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 10
    proc
}

/// A freed library takes the windows of its classes with it, as Windows 98
/// SE does (fixtures/probe-win16-freed-library). Macromedia's MACROMIX.DLL
/// leaves a hidden one: it stayed here, and its next message ran freed
/// code. The program ends with 1 or 2 when RegisterClass or CreateWindow
/// fails, 3 when the window is still there, else with 0.
#[test]
fn a_freed_librarys_window_goes_with_it() {
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    keep_ax(&mut code, LIB);
    let (proc_at, name_at) = register_class(&mut code);
    exit_if_zero(&mut code, 1);
    let class_at = make_window(&mut code, LIB);
    exit_if_zero(&mut code, 2);
    push_word(&mut code, LIB);
    code.call("KERNEL", FREE_LIBRARY);
    push_word(&mut code, HWND);
    code.call("USER", IS_WINDOW).emit(&[
        0x85, 0xC0, // test ax,ax
        0xB0, 0x00, // mov al,0
        0x74, 0x02, // jz end
        0xB0, 0x03, // mov al,3
    ]);
    code.exit_al();
    let proc = def_procedure(&mut code);
    let name = code.here();
    code.emit(b"MINE\0");
    let path = code.here();
    code.emit(b"C:\\LIB.DLL\0");
    code.patch(path_at, path);
    code.patch(class_at, name);
    code.patch(proc_at, proc);
    code.patch(name_at, name);
    let (exit, log) = run_with("freed_window", program(&code, CODE), |_, base| {
        fs::write(base.join("LIB.DLL"), library("LIB")).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
}

/// A window of the program's that a library subclassed gets DefWindowProc
/// when the library is freed, as on Windows 98 SE
/// (fixtures/probe-win16-freed-library): its messages ran freed code here.
/// The program ends with 1 to 3 when RegisterClass, CreateWindow or
/// GetProcAddress fails, 4 when the library's procedure doesn't answer 7
/// before, else with the answer after: 0.
#[test]
fn a_window_a_freed_library_subclassed_gets_defwindowproc() {
    const WM_USER: u16 = 0x0400;
    let mut code = Code::new();
    let [a, b] = INSTANCE.to_le_bytes();
    code.emit(&[0x89, 0x3E, a, b]); // mov [INSTANCE],di
    code.emit(&[0x89, 0x3E, LIB as u8, 0]); // mov [LIB],di
    let (proc_at, name_at) = register_class(&mut code);
    exit_if_zero(&mut code, 1);
    let class_at = make_window(&mut code, INSTANCE);
    exit_if_zero(&mut code, 2);
    let path_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    keep_ax(&mut code, LIB);
    push_word(&mut code, LIB);
    code.push(0).push(1).call("KERNEL", GET_PROC_ADDRESS); // ordinal 1
    code.emit(&[0x8B, 0xF2]); // mov si,dx
    exit_if_zero(&mut code, 3);
    code.emit(&[0x8B, 0xD8]); // mov bx,ax
    push_word(&mut code, HWND);
    code.push((-4i16) as u16) // GWL_WNDPROC
        .emit(&[0x56, 0x53]) // push si; push bx
        .call("USER", SET_WINDOW_LONG);
    push_word(&mut code, HWND);
    code.push(WM_USER)
        .push(0)
        .push(0) // lParam
        .push(0)
        .call("USER", SEND_MESSAGE);
    code.emit(&[
        0x3D, 0x07, 0x00, // cmp ax,7
        0x74, 0x06, // je over the exit
        0xB0, 0x04, 0xB4, 0x4C, 0xCD, 0x21, // mov al,4; exit
    ]);
    push_word(&mut code, LIB);
    code.call("KERNEL", FREE_LIBRARY);
    push_word(&mut code, HWND);
    code.push(WM_USER)
        .push(0)
        .push(0) // lParam
        .push(0)
        .call("USER", SEND_MESSAGE)
        .exit_al();
    let proc = def_procedure(&mut code);
    let name = code.here();
    code.emit(b"MINE\0");
    let path = code.here();
    code.emit(b"C:\\LIB.DLL\0");
    code.patch(path_at, path);
    code.patch(class_at, name);
    code.patch(proc_at, proc);
    code.patch(name_at, name);
    let (exit, log) = run_with("freed_subclass", program(&code, CODE), |_, base| {
        fs::write(base.join("LIB.DLL"), subclassing_library()).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
}

/// A BUTTON that a library subclassed gets its own procedure back when the
/// library is freed, and a window with the library's instance keeps that
/// number, as on Windows 98 SE (fixtures/probe-win16-freed-library). The
/// program ends with 1 or 2 when CreateWindow or GetProcAddress fails, 3
/// when the procedure isn't the button's, 4 when the instance changed,
/// else with 0.
#[test]
fn a_button_a_freed_library_subclassed_gets_its_procedure_back() {
    const GWL_WNDPROC: u16 = (-4i16) as u16;
    const GWW_HINSTANCE: u16 = (-6i16) as u16;
    const GET_WINDOW_WORD: u16 = 133;
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).call("KERNEL", LOAD_LIBRARY);
    keep_ax(&mut code, LIB);
    let class_at = make_window(&mut code, LIB);
    exit_if_zero(&mut code, 1);
    push_word(&mut code, LIB);
    code.push(0).push(1).call("KERNEL", GET_PROC_ADDRESS); // ordinal 1
    code.emit(&[0x8B, 0xF2]); // mov si,dx
    exit_if_zero(&mut code, 2);
    code.emit(&[0x8B, 0xD8]); // mov bx,ax
    push_word(&mut code, HWND);
    code.push(GWL_WNDPROC)
        .emit(&[0x56, 0x53]) // push si; push bx
        .call("USER", SET_WINDOW_LONG);
    code.emit(&[0x8B, 0xF0, 0x8B, 0xFA]); // mov si,ax; mov di,dx: the old one
    push_word(&mut code, LIB);
    code.call("KERNEL", FREE_LIBRARY);
    push_word(&mut code, HWND);
    code.push(GWL_WNDPROC).call("USER", GET_WINDOW_LONG);
    code.emit(&[
        0x2B, 0xC6, 0x2B, 0xD7, 0x0B, 0xC2, // sub ax,si; sub dx,di; or ax,dx
        0x74, 0x06, // jz over the exit
        0xB0, 0x03, 0xB4, 0x4C, 0xCD, 0x21, // mov al,3; exit
    ]);
    push_word(&mut code, HWND);
    code.push(GWW_HINSTANCE).call("USER", GET_WINDOW_WORD);
    let [a, b] = LIB.to_le_bytes();
    code.emit(&[
        0x3B, 0x06, a, b, // cmp ax,[LIB]
        0xB0, 0x00, // mov al,0
        0x74, 0x02, // je end
        0xB0, 0x04, // mov al,4
    ]);
    code.exit_al();
    let name = code.here();
    code.emit(b"BUTTON\0");
    let path = code.here();
    code.emit(b"C:\\LIB.DLL\0");
    code.patch(path_at, path);
    code.patch(class_at, name);
    let (exit, log) = run_with("freed_button", program(&code, CODE), |_, base| {
        fs::write(base.join("LIB.DLL"), subclassing_library()).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
}

/// The last FreeLibrary calls the library's WEP with 0, and one before it
/// doesn't (fixtures/probe-win16-freed-library). The WEP ends the program
/// with [HWND] and its argument: 40, or 0 when the first call runs it. The
/// program ends with 1 when both calls return.
#[test]
fn the_last_free_library_calls_the_librarys_wep() {
    let mut code = Code::new();
    let mut paths = Vec::new();
    for _ in 0..2 {
        paths.push(code.here() + 2);
        code.push_far(0).call("KERNEL", LOAD_LIBRARY);
        keep_ax(&mut code, LIB);
    }
    push_word(&mut code, LIB);
    code.call("KERNEL", FREE_LIBRARY);
    // The first call came back.
    let [a, b] = HWND.to_le_bytes();
    code.emit(&[0xC7, 0x06, a, b, 40, 0]); // mov word [HWND],40
    push_word(&mut code, LIB);
    code.call("KERNEL", FREE_LIBRARY);
    code.emit(&[0xB0, 0x01]).exit_al();
    let path = code.here();
    code.emit(b"C:\\LIB.DLL\0");
    for at in paths {
        code.patch(at, path);
    }
    let (exit, log) = run_with("freed_wep", program(&code, CODE), |_, base| {
        fs::write(base.join("LIB.DLL"), library_with_wep()).unwrap();
    });
    assert_eq!(exit, 40, "{log}");
}

/// A WEP that calls FreeLibrary for its own library and then faults runs
/// once for each load, and the program goes on
/// (fixtures/probe-win16-freed-library, cases 35 and 42). The WEP adds 1 to
/// [HWND]: 2 after two loads. The library has a data segment, so that its
/// instance isn't its module's handle.
#[test]
fn a_wep_that_frees_its_library_and_faults_ends_alone() {
    check_wep_fault("freed_wep_faults", false);
}

#[test]
fn a_wep_whose_window_callback_faults_ends_alone() {
    check_wep_fault("freed_wep_callback_faults", true);
}

fn check_wep_fault(name: &str, through_callback: bool) {
    let [a, b] = HWND.to_le_bytes();
    let [low, high] = LIB.to_le_bytes();
    let mut lib = Code::new();
    lib.emit(&[0xB8, 0x01, 0x00, 0xCB]); // mov ax,1; retf
    let wep = lib.here();
    lib.emit(&[0x36, 0xFF, 0x06, a, b]); // inc word ss:[HWND]
    lib.emit(&[0x36, 0xFF, 0x36, low, high]); // push word ss:[LIB]
    lib.call("KERNEL", FREE_LIBRARY);
    if through_callback {
        lib.emit(&[0x0E]); // push cs
        let address = lib.here() + 1;
        lib.push(0).push(0).push(0).push(0).push(0).push(0);
        lib.call("USER", 122); // CallWindowProc
        lib.emit(&[0x36, 0x83, 0x06, a, b, 32]); // add word ss:[HWND],32
        lib.emit(&[0xCA, 0x02, 0x00]); // retf 2
        let procedure = lib.here();
        lib.patch(address, procedure);
        lib.emit(&[0x36, 0x83, 0x06, a, b, 4]); // add word ss:[HWND],4
    }
    lib.emit(&[0xB8, 0xF8, 0xFF, 0x8E, 0xC0]); // mov ax,FFF8h; mov es,ax
    let argument_bytes = if through_callback { 10 } else { 2 };
    lib.emit(&[0xCA, argument_bytes, 0x00]); // retf, if reached

    let mut code = Code::new();
    code.emit(&[0xC7, 0x06, a, b, 0, 0]); // mov word [HWND],0
    let mut paths = Vec::new();
    for _ in 0..2 {
        paths.push(code.here() + 2);
        code.push_far(0).call("KERNEL", LOAD_LIBRARY);
        keep_ax(&mut code, LIB);
        push_word(&mut code, LIB);
        code.call("KERNEL", FREE_LIBRARY);
    }
    code.emit(&[0xA0, a, b]).exit_al(); // mov al,[HWND]
    let path = code.here();
    code.emit(b"C:\\LIB.DLL\0");
    for at in paths {
        code.patch(at, path);
    }
    let (exit, log) = run_with(name, program(&code, CODE), |_, base| {
        fs::write(base.join("LIB.DLL"), win16::library("LIB", &lib, &[("WEP", wep)])).unwrap();
    });
    // Each callback contributes four before its fault. A normal return
    // to the WEP would contribute another 32.
    assert_eq!(exit, if through_callback { 10 } else { 2 }, "{log}");
}

/// LIB.DLL, whose WEP ends the program with its argument and the word at
/// HWND in the program's data, which is its stack's segment too.
fn library_with_wep() -> Vec<u8> {
    let mut b = ne::Builder::new("LIB", ne::LIBMODULE);
    let [low, high] = HWND.to_le_bytes();
    let text = b.segment(ne::SegmentSpec {
        data: vec![
            0xB8, 0x01, 0x00, 0xCB, // mov ax,1; retf
            0x8B, 0xDC, // mov bx,sp
            0x36, 0x8A, 0x47, 0x04, // mov al,ss:[bx+4]
            0x36, 0x02, 0x06, low, high, // add al,ss:[HWND]
            0xB4, 0x4C, 0xCD, 0x21, // mov ah,4Ch; int 21h
        ],
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    b.entry_point(text, 0);
    b.entry(
        1,
        ne::Entry::Code {
            segment: text as u8,
            offset: 4,
            flags: ne::ENTRY_EXPORTED,
            moveable: true,
        },
    );
    b.export("WEP", 1, true);
    b.build()
}

/// LIB.DLL, whose export 1 is a window procedure that answers 7.
fn subclassing_library() -> Vec<u8> {
    let mut b = ne::Builder::new("LIB", ne::LIBMODULE);
    let text = b.segment(ne::SegmentSpec {
        data: vec![
            0xB8, 0x01, 0x00, 0xCB, // mov ax,1; retf
            0xB8, 0x07, 0x00, 0x99, 0xCA, 0x0A, 0x00, // mov ax,7; cwd; retf 10
        ],
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    b.entry_point(text, 0);
    b.entry(
        1,
        ne::Entry::Code {
            segment: text as u8,
            offset: 4,
            flags: ne::ENTRY_EXPORTED,
            moveable: true,
        },
    );
    b.build()
}

/// USER's SendMessage, CallWindowProc and GetWindowLong.
const SEND_MESSAGE: u16 = 111;
const CALL_WINDOW_PROC: u16 = 122;
const GET_WINDOW_LONG: u16 = 135;

/// A SINGLEDATA program's window procedure runs with the data segment of
/// the window's instance, as Windows' loader makes the "mov ax,ds; nop"
/// prologue of a program's export "nop; nop", which takes DS from the AX
/// USER loads. The program, T (SINGLEDATA, as Borland's linker marks
/// Memphis Math's MMAP.EXE), registers the global class "Probe" with its
/// exported procedure and runs C:\CHILD.EXE, which makes a window of that
/// class with its own instance and passes it WM_USER: with SendMessage,
/// or with CallWindowProc and DS 0 if `call_window_proc`. The procedure
/// answers with the DS its prologue set up. CHILD ends with 5 if that
/// was its own data segment (its SS), 6 if not, 7 if CreateWindow
/// failed. T ends with 1, or 3 if RegisterClass failed.
fn window_procedure_data_segment(
    test: &str,
    call_window_proc: bool,
    exported: bool,
) -> (u8, String) {
    let mut code = Code::new();
    let mut probe = Probe::default();
    let mut paths_at = Vec::new();
    code.emit(&[0x8B, 0xC7]); // mov ax,di: the program's instance
    register_probe(&mut code, &mut probe, true);
    let proc_at = probe.proc_at.take().unwrap();
    exit_if_zero(&mut code, 3);
    run_child(&mut code, &mut paths_at);
    code.emit(&[0xB0, 0x01]).exit_al();
    let path = code.here();
    for at in paths_at {
        code.patch(at, path);
    }
    code.emit(b"C:\\CHILD.EXE\0");
    let proc = code.here();
    code.patch(proc_at, proc);
    code.emit(&[
        0x8C, 0xD8, 0x90, // mov ax,ds; nop: the prologue the loader patches
        0x45, // inc bp
        0x55, // push bp
        0x8B, 0xEC, // mov bp,sp
        0x1E, // push ds
        0x8E, 0xD8, // mov ds,ax
        0x81, 0x7E, 0x0C, 0x00, 0x04, // cmp word [bp+0Ch],400h: WM_USER
        0x75, 0x06, // jne to DefWindowProc
        0x8C, 0xD8, // mov ax,ds: the data segment it got
        0x8C, 0xC2, // mov dx,es: the other data selector
        0xEB, 0x14, // jmp to the epilogue
        0xFF, 0x76, 0x0E, // push word [bp+0Eh]: hwnd
        0xFF, 0x76, 0x0C, // push word [bp+0Ch]: msg
        0xFF, 0x76, 0x0A, // push word [bp+0Ah]: wParam
        0xFF, 0x76, 0x08, // push word [bp+8]: lParam
        0xFF, 0x76, 0x06, // push word [bp+6]
    ])
    .call("USER", DEF_WINDOW_PROC)
    .emit(&[
        0x1F, // pop ds
        0x5D, // pop bp
        0x4D, // dec bp
        0xCA, 0x0A, 0x00, // retf 10
    ]);
    finish_probe(&mut code, probe);
    let entries = [proc];
    let exports = if exported { &entries[..] } else { &[] };
    let program = win16::module(&code, CODE, ne::SINGLEDATA, &[], exports);

    let mut child = Code::new();
    let mut probe = Probe::default();
    create_probe(&mut child, &mut probe);
    exit_if_zero(&mut child, 7);
    if call_window_proc {
        child
            .emit(&[0x8B, 0xF0, 0x56]) // mov si,ax: the window; push si
            .push(0xFFFC) // GWL_WNDPROC
            .call("USER", GET_WINDOW_LONG)
            .emit(&[0x52, 0x50, 0x56]) // push dx; push ax; push si
            .push(0x400)
            .push(0)
            .push(0)
            .push(0)
            .emit(&[0x31, 0xC0, 0x8E, 0xD8, 0x8E, 0xC0]) // null DS and ES
            .call("USER", CALL_WINDOW_PROC)
            .emit(&[
                0x8C, 0xDB, // mov bx,ds
                0x09, 0xDB, // or bx,bx
                0x74, 0x06, // jz over the exit: the caller's DS is restored
                0xB0, 0x08, 0xB4, 0x4C, 0xCD, 0x21, // exit 8
                0x8C, 0xC3, // mov bx,es: ES the callback left behind
                0x3B, 0xDA, // cmp bx,dx
                0x74, 0x06, // je over the exit
                0xB0, 0x09, 0xB4, 0x4C, 0xCD, 0x21, // exit 9
                0x8C, 0xD3, // mov bx,ss: the expected callback ES
                0x3B, 0xDA, // cmp bx,dx
                0x74, 0x06, // je over the exit
                0xB0, 0x0A, 0xB4, 0x4C, 0xCD, 0x21, // exit 10
            ]);
    } else {
        child
            .emit(&[0x50]) // push ax: the window
            .push(0x400)
            .push(0)
            .push(0)
            .push(0)
            .call("USER", SEND_MESSAGE);
    }
    child
        .emit(&[
            0x8C, 0xD1, // mov cx,ss
            0x3B, 0xC1, // cmp ax,cx
            0xB0, 0x05, // mov al,5
            0x74, 0x02, // je over the next
            0xB0, 0x06, // mov al,6
        ])
        .exit_al();
    finish_probe(&mut child, probe);
    let child = program_named("CHILD", &child, CODE);
    run_with(test, program, |_, base| {
        fs::write(base.join("CHILD.EXE"), child).unwrap();
    })
}

#[test]
fn a_singledata_programs_window_procedure_runs_on_the_windows_instance() {
    let (exit, log) = window_procedure_data_segment("singledata_window_proc", false, true);
    assert_eq!(exit, 1, "{log}");
    assert!(ended_with(&log, 5), "{log}");
}

/// CallWindowProc loads AX with the data segment of the window's
/// instance, as Windows' does, whatever DS its caller (a DLL's subclass
/// procedure, say) has.
#[test]
fn call_window_proc_gives_a_programs_procedure_the_windows_instance() {
    let (exit, log) = window_procedure_data_segment("call_window_proc_ds", true, true);
    assert_eq!(exit, 1, "{log}");
    assert!(ended_with(&log, 5), "{log}");
}

/// A private callback may load AX from DS in its unpatched prologue,
/// as Beat the House does when CTL3D forwards a dialog message.
#[test]
fn call_window_proc_sets_ds_for_an_unexported_procedure() {
    let (exit, log) = window_procedure_data_segment("call_private_window_proc_ds", true, false);
    assert_eq!(exit, 1, "{log}");
    assert!(ended_with(&log, 5), "{log}");
}

#[test]
fn call_window_proc_without_a_window_uses_null_data_selectors() {
    let mut code = Code::new();
    code.emit(&[0x16, 0x1F, 0x16, 0x07]); // push ss; pop ds; push ss; pop es
    let proc = code.here() + 2;
    code.push_far(0).push(0).push(0x0400).push(0).push(0).push(0)
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[
            0x09, 0xD0, // or ax,dx: both callback selectors must be null
            0x75, 0x0C, // jnz failure
            0x8C, 0xDB, // mov bx,ds
            0x8C, 0xD1, // mov cx,ss
            0x3B, 0xD9, // cmp bx,cx: the caller's DS is restored
            0x75, 0x04, // jne failure
            0x8C, 0xC0, // mov ax,es: the callback's ES remains
            0x09, 0xC0, // or ax,ax
            0xB0, 0x01, // failure: mov al,1
        ]);
    // On success ZF is set by the final test and survives MOV.
    code.emit(&[0x75, 0x02, 0x30, 0xC0]).exit_al();
    code.patch(proc, code.here());
    code.emit(&[
        0x8C, 0xD8, // mov ax,ds
        0x8C, 0xC2, // mov dx,es
        0xCA, 0x0A, 0x00, // retf 10
    ]);
    let (exit, log) = run("call_null_window_proc", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

/// As on Windows 98 SE, the desktop supplies USER's instance in AX
/// and the current task's instance in DS and ES.
#[test]
fn desktop_call_window_proc_uses_the_user_and_task_instances() {
    const GET_DESKTOP_WINDOW: u16 = 286;
    let mut code = Code::new();
    code.call("USER", GET_DESKTOP_WINDOW)
        .emit(&[0x8B, 0xF0, 0x50]) // mov si,ax; push ax
        .push(0xFFFA) // GWL_HINSTANCE
        .call("USER", GET_WINDOW_WORD)
        .emit(&[0x0C, 0x01, 0x8B, 0xF8]); // or al,1; mov di,ax: USER's selector
    let proc = code.here() + 2;
    code.push_far(0)
        .emit(&[0x56]) // push si: desktop window
        .push(0x0400).push(0).push(0).push(0)
        .emit(&[0x31, 0xC0, 0x8E, 0xD8, 0x8E, 0xC0]) // null DS and ES
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[
            0x3B, 0xC7, // cmp ax,di: AX received USER's selector
            0x74, 0x06, // je over the exit
            0xB0, 0x01, 0xB4, 0x4C, 0xCD, 0x21, // exit 1
            0x8C, 0xD1, // mov cx,ss: the task's data selector
            0x3B, 0xD1, // cmp dx,cx: the callback's DS
            0x74, 0x06, // je over the exit
            0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21, // exit 2
            0x8C, 0xC0, // mov ax,es: the callback's ES
            0x3B, 0xC1, // cmp ax,cx
            0x74, 0x06, // je over the exit
            0xB0, 0x03, 0xB4, 0x4C, 0xCD, 0x21, // exit 3
            0x8C, 0xD8, // mov ax,ds: the caller's DS is restored
            0x09, 0xC0, // or ax,ax
            0xB0, 0x00, 0x74, 0x02, // mov al,0; jz over the failure
            0xB0, 0x04, // mov al,4
        ])
        .exit_al();
    code.patch(proc, code.here());
    code.emit(&[
        0x8C, 0xDA, // mov dx,ds
        0xCA, 0x0A, 0x00, // retf 10
    ]);
    let (exit, log) = run("call_desktop_window_proc", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

/// Throw abandons the inner CallWindowProc. The enclosing SendMessage
/// callback must still return to its own sender.
#[test]
fn throw_unwinds_call_window_proc_to_an_equal_catch_stack_pointer() {
    const CATCH: u16 = 55;
    const THROW: u16 = 56;
    const BUFFER: u16 = 0x40;
    let mut code = Code::new();
    let mut probe = Probe::default();

    code.emit(&[0x8B, 0xC7]); // mov ax,di: the instance
    register_probe(&mut code, &mut probe, false);
    let outer_at = probe.proc_at.take().unwrap();
    exit_if_zero(&mut code, 1);
    create_probe(&mut code, &mut probe);
    exit_if_zero(&mut code, 2);
    code.emit(&[0x50]) // push ax: the window
        .push(0x0400).push(0).push(0).push(0)
        .call("USER", SEND_MESSAGE)
        .emit(&[
            0x83, 0xF8, 0x29, // cmp ax,29h
            0xB0, 0x05, // mov al,5
            0x74, 0x02, // je over the failure code
            0xB0, 0x06, // mov al,6
        ]).exit_al();

    code.patch(outer_at, code.here());
    code.emit(&[0x55, 0x8B, 0xEC, 0x16]) // push bp; mov bp,sp; push ss
        .push(BUFFER).call("KERNEL", CATCH)
        .emit(&[0x09, 0xC0]); // or ax,ax
    let jnz = code.here() + 2;
    code.emit(&[0x0F, 0x85, 0, 0]); // jnz caught
    let inner_at = code.here() + 2;
    code.push_far(0)
        .emit(&[0xFF, 0x76, 0x0E]) // push word [bp+0Eh]: hwnd
        .push(0x0401).push(0).push(0).push(0)
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[0xB8, 0x07, 0x00, 0xEB, 0x03]); // mov ax,7; jmp epilogue
    code.patch(jnz, code.here().wrapping_sub(jnz + 2));
    code.emit(&[
        0xB8, 0x29, 0x00, // caught: mov ax,29h
        0x5D, 0xCA, 0x0A, 0x00, // epilogue: pop bp; retf 10
    ]);

    code.patch(inner_at, code.here());
    code.emit(&[0x16]).push(BUFFER).push(1).call("KERNEL", THROW);
    code.emit(&[0xB0, 0x09]).exit_al();
    finish_probe(&mut code, probe);
    let (exit, log) = run("call_window_proc_throw", program(&code, CODE));
    assert_eq!(exit, 5, "{log}");
}
