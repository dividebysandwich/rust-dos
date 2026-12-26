//! Windows 3.1's version (`Shim::Win31Version`, src/win32/shims/win31.rs):
//! a Win16 task with the shim gets 3.10 from GetVersion and INT 2Fh
//! AX=1600h, the others Windows 95's 3.95 and 4.0. The
//! `windows_shims=win31` setting gives it to every program, the game fix
//! `chip-esd-win31` to the CHIP CD-ROM's shop (ESD.EXE, by name
//! and size) alone, so a program running beside the shop keeps 3.95. The
//! programs are made byte by byte (tests/common/win16) and end with the
//! version they got (GetVersion's minor version, its AH), or with a
//! number of their own when a check before it failed.

use crate::win16;

use rust_dos::win32::shims;
use std::fs;
use win16::{CODE, Code, program, program_named, run_command, run_with};

/// KERNEL's ordinals the programs call.
const GET_VERSION: u16 = 3;
const YIELD: u16 = 29;
const GET_MODULE_HANDLE: u16 = 47;
const WIN_EXEC: u16 = 166;

/// The size of the shop's ESD.EXE, which the game fix matches.
const ESD_SIZE: usize = 2_422_544;

/// The minor versions: Windows 3.1's (3.10) and Windows 95's (3.95).
const WIN31: u8 = 10;
const WIN95: u8 = 95;

/// A program that ends with GetVersion's minor version.
fn version() -> Code {
    let mut code = Code::new();
    code.call("KERNEL", GET_VERSION);
    code.emit(&[0x88, 0xE0]); // mov al,ah
    code.exit_al();
    code
}

/// A program that ends with the version INT 2Fh AX=1600h gives, its
/// major version (AL) times 16 plus its minor one (AH): 3Ah for 3.10,
/// 40h for 4.0.
fn enhanced_version() -> Code {
    let mut code = Code::new();
    code.emit(&[
        0xB8, 0x00, 0x16, // mov ax,1600h
        0xCD, 0x2F, // int 2Fh
        0xC0, 0xE0, 0x04, // shl al,4
        0x00, 0xE0, // add al,ah
    ]);
    code.exit_al();
    code
}

/// `program`, as the file ESD.EXE of the module `name`, padded to the
/// shop's size.
fn as_esd(name: &str, code: &Code) -> Vec<u8> {
    let mut file = program_named(name, code, CODE);
    assert!(file.len() <= ESD_SIZE);
    file.resize(ESD_SIZE, 0);
    file
}

/// A program that makes C:\MARK.TXT when GetVersion's minor version is
/// `minor`, and ends with 0 either way.
fn marks_when(minor: u8) -> Code {
    let mut code = Code::new();
    code.call("KERNEL", GET_VERSION);
    let mark_at = code.here() + 8;
    code.emit(&[
        0x80, 0xFC, minor, // cmp ah,minor
        0x75, 0x0B, // jne end
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0x31, 0xC9, // xor cx,cx
        0xB4, 0x3C, // mov ah,3Ch
        0xCD, 0x21, // int 21h
        0xB0, 0x00, // end: mov al,0
    ]);
    code.exit_al();
    let mark = code.here();
    code.emit(b"C:\\MARK.TXT\0");
    code.patch(mark_at, mark);
    code
}

/// A program that starts C:\`file` (the module `module`), waits for it
/// to end, and ends with 2 when C:\MARK.TXT isn't there, else with
/// GetVersion's minor version.
fn starts(file: &str, module: &str) -> Code {
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    // Until GetModuleHandle(module) gives 0, Yield.
    let wait = code.here();
    let name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE).emit(&[
        0x0B, 0xC0, // or ax,ax
        0x74, 0x07, // jz over the next two
    ]);
    code.call("KERNEL", YIELD);
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0xEB, back]); // jmp wait
    let mark_at = code.here() + 3;
    code.emit(&[
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0xB8, 0x00, 0x3D, // mov ax,3D00h
        0xCD, 0x21, // int 21h
        0xB0, 0x02, // mov al,2
        0x72, 0x07, // jc end
    ]);
    code.call("KERNEL", GET_VERSION);
    code.emit(&[0x88, 0xE0]); // mov al,ah
    code.exit_al(); // end
    let path = code.here();
    code.emit(format!("C:\\{file}\0").as_bytes());
    code.patch(path_at, path);
    let name = code.here();
    code.emit(format!("{module}\0").as_bytes());
    code.patch(name_at, name);
    let mark = code.here();
    code.emit(b"MARK.TXT\0");
    code.patch(mark_at, mark);
    code
}

#[test]
fn a_win16_program_gets_windows_95_s_version() {
    let (exit, log) = run_with("version_95", program(&version(), CODE), |_, _| {});
    assert_eq!(exit, WIN95, "{log}");
}

#[test]
fn the_win31_shims_give_windows_3_1_s_version() {
    let (exit, log) = run_with("version_win31", program(&version(), CODE), |cpu, _| {
        cpu.bus.win32.shims = shims::win31::WIN31;
    });
    assert_eq!(exit, WIN31, "{log}");
}

#[test]
fn a_win16_program_gets_windows_95_s_enhanced_mode_version() {
    let file = program(&enhanced_version(), CODE);
    let (exit, log) = run_with("version_2f_95", file, |_, _| {});
    assert_eq!(exit, 0x40, "{log}");
}

#[test]
fn the_win31_shims_give_windows_3_1_s_enhanced_mode_version() {
    let file = program(&enhanced_version(), CODE);
    let (exit, log) = run_with("version_2f_win31", file, |cpu, _| {
        cpu.bus.win32.shims = shims::win31::WIN31;
    });
    assert_eq!(exit, 0x3A, "{log}");
}

#[test]
fn the_chip_shop_gets_windows_3_1_s_version() {
    let esd = as_esd("ESD", &version());
    let (exit, log) = run_command("version_esd", esd.clone(), "ESD.EXE", "", |_, base| {
        fs::write(base.join("ESD.EXE"), esd).unwrap();
    });
    assert_eq!(exit, WIN31, "{log}");
    assert!(log.contains("[game fix] chip-esd-win31"), "{log}");
}

#[test]
fn the_chip_shop_keeps_windows_95_s_version_without_game_fixes() {
    let esd = as_esd("ESD", &version());
    let (exit, log) = run_command(
        "version_esd_off",
        esd.clone(),
        "ESD.EXE",
        "",
        |cpu, base| {
            cpu.bus.game_fixes = false;
            fs::write(base.join("ESD.EXE"), esd).unwrap();
        },
    );
    assert_eq!(exit, WIN95, "{log}");
}

#[test]
fn another_size_keeps_windows_95_s_version() {
    let mut esd = as_esd("ESD", &version());
    esd.push(0);
    let (exit, log) = run_command("version_esd_size", esd.clone(), "ESD.EXE", "", |_, base| {
        fs::write(base.join("ESD.EXE"), esd).unwrap();
    });
    assert_eq!(exit, WIN95, "{log}");
}

#[test]
fn a_program_that_starts_the_shop_keeps_windows_95_s_version() {
    // T.EXE starts ESD.EXE, which makes C:\MARK.TXT when it got 3.10,
    // and then asks for the version itself.
    let esd = as_esd("ESD", &marks_when(WIN31));
    let (exit, log) = run_with(
        "version_beside_esd",
        program(&starts("ESD.EXE", "ESD"), CODE),
        |_, base| {
            fs::write(base.join("ESD.EXE"), esd).unwrap();
        },
    );
    assert_eq!(exit, WIN95, "{log}");
}

#[test]
fn a_program_the_shop_starts_keeps_windows_95_s_version() {
    // ESD.EXE starts CHILD.EXE, which makes C:\MARK.TXT when it got 3.95,
    // and then asks for the version itself.
    let esd = as_esd("ESD", &starts("CHILD.EXE", "CHILD"));
    let child = program_named("CHILD", &marks_when(WIN95), CODE);
    let (exit, log) = run_command(
        "version_esd_starts",
        esd.clone(),
        "ESD.EXE",
        "",
        |_, base| {
            fs::write(base.join("ESD.EXE"), esd).unwrap();
            fs::write(base.join("CHILD.EXE"), child).unwrap();
        },
    );
    assert_eq!(exit, WIN31, "{log}");
}
