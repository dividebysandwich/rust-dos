//! INT 21h's long file name functions (AX=71xxh), which Windows 95 and 98
//! give the DOS calls of the Windows 3.1 programs they run, on the
//! built-in Windows. The programs are made byte by byte
//! (tests/common/win16).

use crate::win16;

use std::fs;
use win16::{CODE, Code, program, run_with};

/// Where the program's find data and paths go, in its data segment.
const BUFFER: u16 = 0x100;
/// WIN32_FIND_DATA's size and its long and short names.
const FIND_SIZE: u16 = BUFFER + 32;
const FIND_NAME: u16 = BUFFER + 44;
const FIND_SHORT_NAME: u16 = BUFFER + 304;

/// Emit `op` (a MOV of a 16-bit register) with `value`, and return
/// where the value is, for a patch.
fn mov(code: &mut Code, op: u8, value: u16) -> u16 {
    let at = code.here() + 1;
    code.emit(&[op, value as u8, (value >> 8) as u8]);
    at
}

const MOV_AX: u8 = 0xB8;
const MOV_CX: u8 = 0xB9;
const MOV_DX: u8 = 0xBA;
const MOV_BX: u8 = 0xBB;
const MOV_SI: u8 = 0xBE;
const MOV_DI: u8 = 0xBF;

/// INT 21h, then end with `check` if CF is set.
fn int21_or_fail(code: &mut Code, check: u8) {
    code.emit(&[0xCD, 0x21, 0x73, 0x06]); // int 21h; jnc over the exit
    fail(code, check);
}

/// End the program with `check`.
fn fail(code: &mut Code, check: u8) {
    code.emit(&[0xB0, check, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// End with `check` unless the byte at ES:`at` is `value`.
fn expect_byte(code: &mut Code, at: u16, value: u8, check: u8) {
    code.emit(&[0x26, 0x80, 0x3E, at as u8, (at >> 8) as u8, value]);
    code.emit(&[0x74, 0x06]); // je over the exit
    fail(code, check);
}

/// A Windows 3.1 program makes C:\Long Folder, creates "A long name.txt"
/// in it and writes 4 bytes, finds it by a pattern with its long name and
/// size and its 8.3 alias, finds nothing more, gets the folder's 8.3
/// path, no 8.3 path for a file that isn't there and no long path for one
/// in a folder that isn't, and renames the file to "Renamed long
/// name.txt". It ends with 1, or with the number of the check that
/// failed.
#[test]
fn a_windows_program_makes_finds_and_renames_files_by_long_names() {
    let mut code = Code::new();
    let mut strings = Vec::new();
    code.emit(&[0x1E, 0x07, 0x0E, 0x1F]); // push ds; pop es; push cs; pop ds

    // 7139h: make C:\Long Folder.
    mov(&mut code, MOV_AX, 0x7139);
    strings.push((mov(&mut code, MOV_DX, 0), "C:\\Long Folder"));
    int21_or_fail(&mut code, 2);

    // 716Ch: create the file, for reading and writing, replacing one.
    mov(&mut code, MOV_AX, 0x716C);
    mov(&mut code, MOV_BX, 0x0002);
    mov(&mut code, MOV_CX, 0);
    mov(&mut code, MOV_DX, 0x0012);
    strings.push((
        mov(&mut code, MOV_SI, 0),
        "C:\\Long Folder\\A long name.txt",
    ));
    int21_or_fail(&mut code, 3);
    code.emit(&[0x8B, 0xD8]); // mov bx,ax
    mov(&mut code, MOV_AX, 0x4000);
    mov(&mut code, MOV_CX, 4);
    strings.push((mov(&mut code, MOV_DX, 0), "data"));
    int21_or_fail(&mut code, 4);
    mov(&mut code, MOV_AX, 0x3E00);
    int21_or_fail(&mut code, 5);

    // 714Eh: find *.txt in it, with DOS times (SI=1).
    mov(&mut code, MOV_AX, 0x714E);
    mov(&mut code, MOV_CX, 0);
    mov(&mut code, MOV_SI, 1);
    mov(&mut code, MOV_DI, BUFFER);
    strings.push((mov(&mut code, MOV_DX, 0), "C:\\Long Folder\\*.txt"));
    int21_or_fail(&mut code, 6);
    code.emit(&[0x8B, 0xD8]); // mov bx,ax: the search
    expect_byte(&mut code, FIND_NAME, b'A', 7);
    expect_byte(&mut code, FIND_NAME + 2, b'l', 8);
    expect_byte(&mut code, FIND_SIZE, 4, 9);
    expect_byte(&mut code, FIND_SHORT_NAME + 6, b'~', 10);

    // 714Fh: no more, error 12h; 71A1h ends the search.
    mov(&mut code, MOV_AX, 0x714F);
    code.emit(&[0xCD, 0x21, 0x72, 0x06]); // int 21h; jc over the exit
    fail(&mut code, 11);
    code.emit(&[0x3D, 0x12, 0x00, 0x74, 0x06]); // cmp ax,12h; je over
    fail(&mut code, 12);
    mov(&mut code, MOV_AX, 0x71A1);
    int21_or_fail(&mut code, 13);

    // 7160h CL=01h: C:\LONGFO~1\ALONGN~1.TXT, '~' at 9.
    mov(&mut code, MOV_AX, 0x7160);
    mov(&mut code, MOV_CX, 1);
    mov(&mut code, MOV_DI, BUFFER);
    strings.push((
        mov(&mut code, MOV_SI, 0),
        "C:\\Long Folder\\A long name.txt",
    ));
    int21_or_fail(&mut code, 14);
    expect_byte(&mut code, BUFFER + 9, b'~', 15);

    // 7160h CL=01h reads the names on the drive: a file that isn't
    // there fails with error 2, as GetShortPathNameA does.
    mov(&mut code, MOV_AX, 0x7160);
    mov(&mut code, MOV_CX, 1);
    mov(&mut code, MOV_DI, BUFFER);
    strings.push((mov(&mut code, MOV_SI, 0), "C:\\Long Folder\\Not here.txt"));
    code.emit(&[0xCD, 0x21, 0x72, 0x06]); // int 21h; jc over the exit
    fail(&mut code, 17);
    code.emit(&[0x3D, 0x02, 0x00, 0x74, 0x06]); // cmp ax,2; je over
    fail(&mut code, 18);

    // CL=02h too, and a file whose folder isn't there fails with error 3.
    mov(&mut code, MOV_AX, 0x7160);
    mov(&mut code, MOV_CX, 2);
    mov(&mut code, MOV_DI, BUFFER);
    strings.push((mov(&mut code, MOV_SI, 0), "C:\\No folder\\Not here.txt"));
    code.emit(&[0xCD, 0x21, 0x72, 0x06]); // int 21h; jc over the exit
    fail(&mut code, 19);
    code.emit(&[0x3D, 0x03, 0x00, 0x74, 0x06]); // cmp ax,3; je over
    fail(&mut code, 20);

    // 7156h: rename it, DS:DX to ES:DI, both in the code segment.
    code.emit(&[0x0E, 0x07]); // push cs; pop es
    mov(&mut code, MOV_AX, 0x7156);
    strings.push((
        mov(&mut code, MOV_DX, 0),
        "C:\\Long Folder\\A long name.txt",
    ));
    strings.push((
        mov(&mut code, MOV_DI, 0),
        "C:\\Long Folder\\Renamed long name.txt",
    ));
    int21_or_fail(&mut code, 16);
    code.emit(&[0xB0, 0x01]).exit_al();

    for (at, text) in strings {
        let here = code.here();
        code.patch(at, here);
        code.emit(text.as_bytes()).emit(&[0]);
    }
    let mut folder = None;
    let (exit, log) = run_with("lfn_files", program(&code, CODE), |_, base| {
        folder = Some(base.join("Long Folder"));
    });
    assert_eq!(exit, 1, "check {exit} failed:\n{log}");
    let folder = folder.unwrap();
    assert_eq!(
        fs::read(folder.join("Renamed long name.txt")).unwrap(),
        b"data"
    );
    assert!(!folder.join("A long name.txt").exists());
}

/// 71A0h says C: is VFAT's: FAT, with the long name functions, names of
/// up to 255 characters and paths of 260. It ends with 1, or with the
/// number of the check that failed.
#[test]
fn a_windows_program_is_told_the_drive_has_long_names() {
    let mut code = Code::new();
    let mut strings = Vec::new();
    code.emit(&[0x1E, 0x07, 0x0E, 0x1F]); // push ds; pop es; push cs; pop ds
    mov(&mut code, MOV_AX, 0x71A0);
    mov(&mut code, MOV_CX, 32);
    mov(&mut code, MOV_DI, BUFFER);
    strings.push((mov(&mut code, MOV_DX, 0), "C:\\"));
    int21_or_fail(&mut code, 2);
    code.emit(&[0x81, 0xFB, 0x06, 0x40, 0x74, 0x06]); // cmp bx,4006h; je
    fail(&mut code, 3);
    code.emit(&[0x81, 0xF9, 0xFF, 0x00, 0x74, 0x06]); // cmp cx,255; je
    fail(&mut code, 4);
    code.emit(&[0x81, 0xFA, 0x04, 0x01, 0x74, 0x06]); // cmp dx,260; je
    fail(&mut code, 5);
    expect_byte(&mut code, BUFFER, b'F', 6);
    expect_byte(&mut code, BUFFER + 3, 0, 7);
    code.emit(&[0xB0, 0x01]).exit_al();
    for (at, text) in strings {
        let here = code.here();
        code.patch(at, here);
        code.emit(text.as_bytes()).emit(&[0]);
    }
    let (exit, log) = run_with("lfn_volume", program(&code, CODE), |_, _| {});
    assert_eq!(exit, 1, "check {exit} failed:\n{log}");
}
