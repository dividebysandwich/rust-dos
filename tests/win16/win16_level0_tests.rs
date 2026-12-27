//! What Windows 3.1 shows programs that run their own code at level 0,
//! which the shim `Win31Vmm` gives the Win16 process
//! (src/win32/shims/win31.rs): the LDT's alias (`win16::ldt::LDT_ALIAS`),
//! VMM's pages and its page directory at 80000000h
//! (`win32::loader::WIN31_VMM`), and one set of debug registers for
//! every task (`win16::task::share_debug_registers`). Without it the
//! programs find Windows 98's, as every program does. The programs are
//! made byte by byte (tests/common/win16). They reach level 0 as such
//! programs do on Windows 3.1: a level 0 code descriptor over their own
//! code and a call gate to it, written through the LDT's alias. Each ends
//! with 0 when what it checks is there, or with the number of the check
//! that failed.

use crate::win16;

use rust_dos::win32::shims;
use std::fs;
use win16::{CODE, Code, program, program_named, run, run_command, run_with};

/// The line the log has when the Win16 process gets Windows 3.1's VMM
/// (the lines of a failure start differently).
const VMM_LINE: &str = concat!(
    "[W16] Windows 3.1's VMM: the LDT's alias, VMM's pages, ",
    "one set of debug registers for the tasks"
);

/// The size of the CHIP CD-ROM's shop, ESD.EXE, which the game fix
/// `chip-esd-win31` matches.
const ESD_SIZE: usize = 2_422_544;

/// Run `program` as T.EXE with the `windows_shims=win31` setting, with the
/// files `files` beside it.
fn run_win31(test: &str, program: Vec<u8>, files: Vec<(&'static str, Vec<u8>)>) -> (u8, String) {
    run_with(test, program, |cpu, base| {
        cpu.bus.win32.shims = shims::win31::WIN31;
        for (name, file) in files {
            fs::write(base.join(name), file).unwrap();
        }
    })
}

/// `code` as the file ESD.EXE of the module ESD, padded to the shop's
/// size.
fn as_esd(code: &Code) -> Vec<u8> {
    let mut file = program_named("ESD", code, CODE);
    assert!(file.len() <= ESD_SIZE);
    file.resize(ESD_SIZE, 0);
    file
}

/// KERNEL's ordinals the programs call.
const GET_VERSION: u16 = 3;
const YIELD: u16 = 29;
const GET_MODULE_HANDLE: u16 = 47;
const WIN_EXEC: u16 = 166;

/// What the programs put in DR1.
const VALUE: [u8; 4] = 0x1234_5678u32.to_le_bytes();

/// Two selectors from DPMI: the first a level 0, 32-bit code descriptor
/// over the program's code, the second a level 3 386 call gate to the
/// routine at the offset at `SETUP_ROUTINE`, both written through the
/// LDT's alias (00F7h); then a far call through the gate. EDI is kept.
const SETUP: [u8; 87] = [
    0x8C, 0xCB, // mov bx,cs
    0xB8, 0x06, 0x00, 0xCD, 0x31, // mov ax,6; int 31h: CX:DX = its base
    0x51, 0x52, // push cx; push dx
    0x31, 0xC0, 0xB9, 0x02, 0x00, 0xCD, 0x31, // xor ax,ax; mov cx,2; int 31h
    0x5A, 0x59, // pop dx; pop cx
    0x89, 0xC6, 0x83, 0xE6, 0xF8, // mov si,ax; and si,0FFF8h
    0x1E, 0x68, 0xF7, 0x00, 0x1F, // push ds; push 00F7h; pop ds
    0xC7, 0x04, 0xFF, 0xFF, // mov word [si],0FFFFh
    0x89, 0x54, 0x02, // mov [si+2],dx
    0x88, 0x4C, 0x04, // mov [si+4],cl
    0xC6, 0x44, 0x05, 0x9B, // mov byte [si+5],9Bh
    0xC6, 0x44, 0x06, 0x40, // mov byte [si+6],40h
    0x88, 0x6C, 0x07, // mov [si+7],ch
    0xC7, 0x44, 0x08, 0xFF, 0xFF, // mov word [si+8],routine
    0x89, 0xF0, 0x83, 0xC8, 0x04, // mov ax,si; or ax,4
    0x89, 0x44, 0x0A, // mov [si+10],ax
    0xC7, 0x44, 0x0C, 0x00, 0xEC, // mov word [si+12],0EC00h
    0xC7, 0x44, 0x0E, 0x00, 0x00, // mov word [si+14],0
    0x1F, // pop ds
    0x8D, 0x44, 0x0F, // lea ax,[si+15]: the gate, LDT, RPL 3
    0x50, 0x6A, 0x00, // push ax; push 0
    0x89, 0xE5, 0xFF, 0x5E, 0x00, // mov bp,sp; call far [bp]
    0x83, 0xC4, 0x04, // add sp,4
];

/// Where in `SETUP` the routine's offset goes.
const SETUP_ROUTINE: u16 = 52;

/// The level 0 routines: `mov dr1,edi` and `mov edi,dr1`.
const SET_DR1: [u8; 3] = [0x0F, 0x23, 0xCF];
const GET_DR1: [u8; 3] = [0x0F, 0x21, 0xCF];

/// Run `routine`, 32-bit code, at level 0, through `SETUP`.
fn level0(code: &mut Code, routine: &[u8]) {
    let setup = code.here();
    code.emit(&SETUP);
    let over = code.here();
    code.emit(&[0xE9, 0xFF, 0xFF]); // jmp after
    let at = code.here();
    code.emit(routine).emit(&[0xCB]); // retf, 32-bit
    let after = code.here();
    code.patch(over + 1, after - (over + 3));
    code.patch(setup + SETUP_ROUTINE, at);
}

/// `mov edi,VALUE`.
fn load_value(code: &mut Code) {
    code.emit(&[0x66, 0xBF]).emit(&VALUE);
}

/// `cmp edi,VALUE`.
fn compare_value(code: &mut Code) {
    code.emit(&[0x66, 0x81, 0xFF]).emit(&VALUE);
}

/// Start C:\`file` (the module `module`) and Yield until it ended.
fn start_and_wait(code: &mut Code, file: &str, module: &str) {
    start(code, file);
    wait_for(code, module);
}

/// Start C:\`file`.
fn start(code: &mut Code, file: &str) {
    let path_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", WIN_EXEC);
    let over = code.here();
    code.emit(&[0xE9, 0xFF, 0xFF]); // jmp past the path
    let path = code.here();
    code.emit(format!("C:\\{file}\0").as_bytes());
    let after = code.here();
    code.patch(over + 1, after - (over + 3));
    code.patch(path_at, path);
}

/// The file the programs make to say what they found.
const MARK: &str = "C:\\MARK.TXT";

/// End with 0 when the file `path` is there, else with `failed`.
fn end_by_mark(code: &mut Code, path: &str, failed: u8) {
    let mark_at = code.here() + 3;
    code.emit(&[
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,mark
        0xB8, 0x00, 0x3D, // mov ax,3D00h
        0xCD, 0x21, // int 21h
        0xB0, 0x00, // mov al,0
        0x73, 0x02, // jnc end
        0xB0, failed, // mov al,failed
    ]);
    code.exit_al(); // end
    let mark = code.here();
    code.emit(format!("{path}\0").as_bytes());
    code.patch(mark_at, mark);
}

/// Make the file `path` when EDI is `VALUE`; end with 0 either way.
fn mark_when_value(code: &mut Code, path: &str) {
    compare_value(code);
    mark_when_equal(code, path);
}

/// Make the file `path` when the flags say equal; end with 0 either way.
fn mark_when_equal(code: &mut Code, path: &str) {
    let mark_at = code.here() + 5;
    code.emit(&[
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
    code.emit(format!("{path}\0").as_bytes());
    code.patch(mark_at, mark);
}

/// Check the LDT's alias at 00F7h: AL 0 when it is there, a level 3
/// data selector through which DS's descriptor reads as it is, else the
/// number of the check that failed (1: no level 3 data selector there).
fn alias_check(code: &mut Code) {
    code.emit(&[
        0xBB, 0xF7, 0x00, // mov bx,00F7h
        0xB2, 0x01, // mov dl,1
        0x66, 0x0F, 0x02, 0xC3, // lar eax,bx
        0x75, 0x27, // jnz end
        0x66, 0xC1, 0xE8, 0x08, // shr eax,8
        0x3C, 0xF3, // cmp al,0F3h: level 3 data, writable
        0x75, 0x1F, // jne end
        0xB2, 0x02, // mov dl,2
        0x8C, 0xDE, // mov si,ds
        0x0F, 0x03, 0xCE, // lsl cx,si
        0x83, 0xE6, 0xF8, // and si,0FFF8h
        0x8E, 0xC3, // mov es,bx
        0x26, 0x39, 0x0C, // cmp [es:si],cx: DS's limit, through it
        0x75, 0x0E, // jne end
        0xB2, 0x03, // mov dl,3
        0x26, 0x8A, 0x44, 0x05, // mov al,[es:si+5]
        0x24, 0x7F, // and al,7Fh
        0x3C, 0x73, // cmp al,73h: DS's access byte
        0x75, 0x02, // jne end
        0xB2, 0x00, // mov dl,0
        0x88, 0xD0, // end: mov al,dl
    ]);
}

#[test]
fn the_ldt_alias_is_there_with_the_shim() {
    let mut code = Code::new();
    alias_check(&mut code);
    code.exit_al();
    let (exit, log) = run_win31("level0_alias", program(&code, CODE), vec![]);
    assert_eq!(exit, 0, "{log}");
    assert!(log.contains(VMM_LINE), "{log}");
}

/// Without the shim the entry is empty, and the log has no line of
/// Windows 3.1's VMM, so VMM's pages aren't there either (a program that
/// read them would fault).
#[test]
fn without_the_shim_there_is_no_ldt_alias_nor_vmm() {
    let mut code = Code::new();
    alias_check(&mut code);
    code.exit_al();
    let (exit, log) = run("level0_no_alias", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
    assert!(!log.contains(VMM_LINE), "{log}");
}

/// Check VMM's pages and page directory as the shim gives them: AL 0
/// when they are there, else the number of the check that failed.
/// Through a flat data selector, 80001000h reads as zeros (where Windows
/// 3.1 has VMM's data), the page directory at 80038000h (where Windows
/// for Workgroups 3.11 has it on 86Box, tests/win16/data/win31-vmm/)
/// holds the directory entry of the program's own code (present,
/// writable, level 3), and that of 78000000h, which the Win16 process
/// leaves free, is 0.
fn vmm_check(code: &mut Code) {
    code.emit(&[
        0x31, 0xC0, 0xB9, 0x01, 0x00, 0xCD, 0x31, // DPMI 0000h: one selector
        0x89, 0xC7, 0x89, 0xC3, // mov di,ax; mov bx,ax
        0xB8, 0x07, 0x00, 0x31, 0xC9, 0x31, 0xD2, 0xCD, 0x31, // base 0
        0x89, 0xFB, // mov bx,di
        0xB8, 0x08, 0x00, 0xB9, 0xFF, 0xFF, 0xBA, 0xFF, 0xFF, 0xCD, 0x31, // limit 4 GB
        0x8C, 0xCB, 0xB8, 0x06, 0x00, 0xCD, 0x31, // CX:DX = CS's base
        0x8E, 0xC7, // mov es,di
        0xB3, 0x01, // mov bl,1
        0x66, 0xBE, 0x00, 0x10, 0x00, 0x80, // mov esi,80001000h
        0x26, 0x66, 0x67, 0x83, 0x3E, 0x00, // cmp dword [es:esi],0
        0x75, 0x31, // jne end
        0xB3, 0x02, // mov bl,2
        0xC1, 0xE9, 0x06, // shr cx,6: the directory entry's number
        0x66, 0x0F, 0xB7, 0xF1, // movzx esi,cx
        0x66, 0xC1, 0xE6, 0x02, // shl esi,2
        0x66, 0x81, 0xC6, 0x00, 0x80, 0x03, 0x80, // add esi,80038000h
        0x26, 0x66, 0x67, 0x8B, 0x06, // mov eax,[es:esi]
        0x24, 0x07, 0x3C, 0x07, // and al,7; cmp al,7
        0x75, 0x12, // jne end
        0xB3, 0x03, // mov bl,3
        0x66, 0xBE, 0x80, 0x87, 0x03, 0x80, // mov esi,80038000h+1E0h*4
        0x26, 0x66, 0x67, 0x83, 0x3E, 0x00, // cmp dword [es:esi],0
        0x75, 0x02, // jne end
        0xB3, 0x00, // mov bl,0
        0x88, 0xD8, // end: mov al,bl
    ]);
}

#[test]
fn vmm_s_pages_and_page_directory_are_at_80000000h() {
    let mut code = Code::new();
    vmm_check(&mut code);
    code.exit_al();
    let (exit, log) = run_win31("level0_vmm", program(&code, CODE), vec![]);
    assert_eq!(exit, 0, "{log}");
}

/// Level 3 writes the page directory, as on Windows for Workgroups 3.11
/// on 86Box (W31DIR, tests/win16/data/win31-vmm/). After the checks
/// pass (AL 0), the program writes the directory's first entry back as
/// it is, and ends with 0 if that didn't fault.
#[test]
fn level_3_writes_the_page_directory() {
    let mut code = Code::new();
    vmm_check(&mut code);
    code.emit(&[
        0x84, 0xC0, // test al,al
        0x75, 0x12, // jnz exit: a check failed
        0x66, 0xBE, 0x00, 0x80, 0x03, 0x80, // mov esi,80038000h
        0x26, 0x66, 0x67, 0x8B, 0x06, // mov eax,[es:esi]
        0x26, 0x66, 0x67, 0x89, 0x06, // mov [es:esi],eax
    ]);
    code.emit(&[0xB0, 0x00]); // mov al,0
    code.exit_al();
    let (exit, log) = run_win31("level0_directory_write", program(&code, CODE), vec![]);
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn level_0_code_runs_and_keeps_dr1() {
    // Sets DR1 at level 0 and reads it back there.
    let mut code = Code::new();
    load_value(&mut code);
    level0(&mut code, &SET_DR1);
    code.emit(&[0x66, 0x31, 0xFF]); // xor edi,edi
    level0(&mut code, &GET_DR1);
    compare_value(&mut code);
    code.emit(&[0xB0, 0x00, 0x74, 0x02, 0xB0, 0x01]); // al = 0 if equal, else 1
    code.exit_al();
    let (exit, log) = run_win31("level0_dr1", program(&code, CODE), vec![]);
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn a_task_that_ends_leaves_its_debug_registers_to_the_others() {
    // CHILD.EXE sets DR1 and ends; T.EXE then finds it there.
    let mut child = Code::new();
    load_value(&mut child);
    level0(&mut child, &SET_DR1);
    child.emit(&[0xB0, 0x00]);
    child.exit_al();
    let child = program_named("CHILD", &child, CODE);
    let mut code = Code::new();
    start_and_wait(&mut code, "CHILD.EXE", "CHILD");
    level0(&mut code, &GET_DR1);
    compare_value(&mut code);
    code.emit(&[0xB0, 0x00, 0x74, 0x02, 0xB0, 0x01]); // al = 0 if equal, else 1
    code.exit_al();
    let files = vec![("CHILD.EXE", child)];
    let (exit, log) = run_win31("level0_dr_end", program(&code, CODE), files);
    assert_eq!(exit, 0, "{log}");
}

/// T.EXE's and the child's code for a new task: T.EXE sets DR1 and
/// starts C:\`child`.EXE, which makes the file `mark` when it finds it
/// there. T.EXE ends with 0 when `mark` is there, else with 1.
fn new_task_programs(child: &str, mark: &str) -> (Code, Code) {
    let mut kid = Code::new();
    level0(&mut kid, &GET_DR1);
    mark_when_value(&mut kid, mark);
    let mut code = Code::new();
    load_value(&mut code);
    level0(&mut code, &SET_DR1);
    start_and_wait(&mut code, &format!("{child}.EXE"), child);
    end_by_mark(&mut code, mark, 1);
    (code, kid)
}

/// T.EXE's and the child's code for a task that yields: T.EXE starts
/// C:\`child`.EXE, then sets DR1 and yields; the child yields and looks
/// at DR1 up to 50 times, and makes the file `mark` when it finds T.EXE's
/// there. T.EXE ends with 0 when `mark` is there, else with 1.
fn yield_programs(child: &str, mark: &str) -> (Code, Code) {
    let mut kid = Code::new();
    kid.emit(&[0xB9, 0x32, 0x00]); // mov cx,50
    let top = kid.here();
    kid.emit(&[0x51]); // push cx
    kid.call("KERNEL", YIELD);
    level0(&mut kid, &GET_DR1);
    kid.emit(&[0x59]); // pop cx
    compare_value(&mut kid);
    kid.emit(&[0x74, 0x05]); // je found
    kid.emit(&[0x49]); // dec cx
    let back = top.wrapping_sub(kid.here() + 4);
    kid.emit(&[0x0F, 0x85]).emit(&back.to_le_bytes()); // jnz top
    mark_when_value(&mut kid, mark); // found
    let mut code = Code::new();
    start(&mut code, &format!("{child}.EXE"));
    load_value(&mut code);
    level0(&mut code, &SET_DR1);
    wait_for(&mut code, child);
    end_by_mark(&mut code, mark, 1);
    (code, kid)
}

#[test]
fn a_new_task_starts_with_the_debug_registers_of_the_others() {
    let (code, child) = new_task_programs("CHILD", MARK);
    let files = vec![("CHILD.EXE", program_named("CHILD", &child, CODE))];
    let (exit, log) = run_win31("level0_dr_new", program(&code, CODE), files);
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn a_task_that_yields_leaves_its_debug_registers_to_the_others() {
    let (code, child) = yield_programs("CHILD", MARK);
    let files = vec![("CHILD.EXE", program_named("CHILD", &child, CODE))];
    let (exit, log) = run_win31("level0_dr_yield", program(&code, CODE), files);
    assert_eq!(exit, 0, "{log}");
}

/// Yield until the module `module` ended.
fn wait_for(code: &mut Code, module: &str) {
    let wait = code.here();
    let name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", GET_MODULE_HANDLE).emit(&[
        0x0B, 0xC0, // or ax,ax
        0x74, 0x07, // jz over the next two
    ]);
    code.call("KERNEL", YIELD);
    let back = wait.wrapping_sub(code.here() + 2) as u8;
    code.emit(&[0xEB, back]); // jmp wait
    let over = code.here();
    code.emit(&[0xE9, 0xFF, 0xFF]); // jmp past the name
    let name = code.here();
    code.emit(format!("{module}\0").as_bytes());
    let after = code.here();
    code.patch(over + 1, after - (over + 3));
    code.patch(name_at, name);
}

#[test]
fn the_chip_shop_brings_windows_3_1_s_vmm() {
    // The game fix gives the shop the shim: ESD.EXE finds the alias.
    let mut code = Code::new();
    alias_check(&mut code);
    code.exit_al();
    let esd = as_esd(&code);
    let (exit, log) = run_command("level0_esd", esd.clone(), "ESD.EXE", "", |_, base| {
        fs::write(base.join("ESD.EXE"), esd).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
    assert!(log.contains("[game fix] chip-esd-win31"), "{log}");
    assert!(log.contains(VMM_LINE), "{log}");
}

#[test]
fn the_chip_shop_finds_windows_98_s_vmm_without_game_fixes() {
    let mut code = Code::new();
    alias_check(&mut code);
    code.exit_al();
    let esd = as_esd(&code);
    let (exit, log) = run_command("level0_esd_off", esd.clone(), "ESD.EXE", "", |cpu, base| {
        cpu.bus.game_fixes = false;
        fs::write(base.join("ESD.EXE"), esd).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert!(!log.contains(VMM_LINE), "{log}");
}

#[test]
fn the_shop_started_later_brings_the_vmm_for_every_task() {
    // T.EXE, without the shim, starts ESD.EXE, which the game fix gives
    // it: ESD.EXE finds VMM's pages in their place, and makes
    // C:\MARK.TXT then; once it ended, T.EXE finds the LDT's alias.
    let mut esd = Code::new();
    vmm_check(&mut esd);
    esd.emit(&[0x3C, 0x00]); // cmp al,0
    mark_when_equal(&mut esd, MARK);
    let esd = as_esd(&esd);
    let mut code = Code::new();
    start_and_wait(&mut code, "ESD.EXE", "ESD");
    alias_check(&mut code);
    code.emit(&[0x84, 0xC0, 0x74, 0x04]); // test al,al; jz over the exit
    code.exit_al();
    end_by_mark(&mut code, MARK, 9);
    let (exit, log) = run_with("level0_esd_later", program(&code, CODE), |_, base| {
        fs::write(base.join("ESD.EXE"), esd).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
}

/// Write the `count` bytes on the stack to the file `path`, and take
/// them off it.
fn save_stack(code: &mut Code, path: &str, count: u8) {
    let path_at = code.here() + 3;
    code.emit(&[
        0x0E, 0x1F, // push cs; pop ds
        0xBA, 0xFF, 0xFF, // mov dx,path
        0x31, 0xC9, // xor cx,cx
        0xB4, 0x3C, // mov ah,3Ch
        0xCD, 0x21, // int 21h
        0x89, 0xC3, // mov bx,ax
        0x16, 0x1F, // push ss; pop ds
        0x89, 0xE2, // mov dx,sp
        0xB9, count, 0x00, // mov cx,count
        0xB4, 0x40, // mov ah,40h
        0xCD, 0x21, // int 21h
        0xB4, 0x3E, // mov ah,3Eh
        0xCD, 0x21, // int 21h
        0x83, 0xC4, count, // add sp,count
    ]);
    let over = code.here();
    code.emit(&[0xE9, 0xFF, 0xFF]); // jmp past the path
    let at = code.here();
    code.emit(format!("{path}\0").as_bytes());
    let after = code.here();
    code.patch(over + 1, after - (over + 3));
    code.patch(path_at, at);
}

/// INT 2Fh AX=168Ah with the vendor "MS-DOS": AL 0 and ES:DI the entry
/// point when there is one, else AL stays 8Ah.
fn ms_dos_extensions(code: &mut Code) {
    let name_at = code.here() + 4;
    code.emit(&[
        0x1E, 0x0E, 0x1F, // push ds; push cs; pop ds
        0xBE, 0xFF, 0xFF, // mov si,name
        0xB8, 0x8A, 0x16, 0xCD, 0x2F, // mov ax,168Ah; int 2Fh
        0x1F, // pop ds
        0xEB, 0x07, // jmp past the name
    ]);
    let name = code.here();
    code.emit(b"MS-DOS\0");
    code.patch(name_at, name);
}

/// With the shim, a task finds the LDT's alias as on Windows 3.1:
/// through 168Ah's "MS-DOS" entry with AX=0100h, and its level 0 code
/// runs through descriptors written there (`level0_real`, as the probes
/// do), keeping DR1.
#[test]
fn the_ms_dos_extensions_give_the_ldt_alias_with_the_shim() {
    let mut code = Code::new();
    load_value(&mut code);
    level0_real(&mut code, &SET_DR1);
    code.emit(&[0x66, 0x31, 0xFF]); // xor edi,edi
    level0_real(&mut code, &GET_DR1);
    compare_value(&mut code);
    code.emit(&[0xB0, 0x00, 0x74, 0x02, 0xB0, 0x01]); // al = 0 if equal, else 1
    code.exit_al();
    let (exit, log) = run_win31("level0_168a", program(&code, CODE), vec![]);
    assert_eq!(exit, 0, "{log}");
}

/// The entry gives the alias, 00F7h, with CF clear and ZF and PF set,
/// as WfW 3.11's does (flags 0246h in `data/win31-vmm/results.txt`),
/// and nothing for another function (CF set).
#[test]
fn the_ms_dos_extensions_entry_gives_00f7h_for_function_0100h() {
    let mut code = Code::new();
    ms_dos_extensions(&mut code);
    code.emit(&[
        0x06, 0x57, 0x89, 0xE5, // push es; push di; mov bp,sp
        0xB8, 0x00, 0x02, 0xFF, 0x5E, 0x00, // mov ax,0200h; call far [bp]
        0xB2, 0x01, // mov dl,1
        0x73, 0x21, // jnc end: function 0200h gave something
        0xB8, 0x00, 0x01, 0xFF, 0x5E, 0x00, // mov ax,0100h; call far [bp]
        0x9C, 0x5B, // pushf; pop bx
        0xB2, 0x02, // mov dl,2
        0x72, 0x15, // jc end
        0xB2, 0x03, // mov dl,3
        0x3D, 0xF7, 0x00, // cmp ax,00F7h
        0x75, 0x0E, // jne end
        0xB2, 0x04, // mov dl,4
        0x81, 0xE3, 0x45, 0x00, // and bx,0045h: CF, PF, ZF
        0x81, 0xFB, 0x44, 0x00, // cmp bx,0044h: PF and ZF set, CF clear
        0x75, 0x02, // jne end
    ]);
    code.emit(&[0xB2, 0x00, 0x88, 0xD0]); // mov dl,0; end: mov al,dl
    code.exit_al();
    let (exit, log) = run_win31("level0_168a_entry", program(&code, CODE), vec![]);
    assert_eq!(exit, 0, "{log}");
}

/// Without the shim there is no "MS-DOS" entry: AL stays 8Ah, as for
/// any vendor (#3488 is about answering it for every program).
#[test]
fn without_the_shim_the_ms_dos_extensions_aren_t_there() {
    let mut code = Code::new();
    ms_dos_extensions(&mut code);
    code.exit_al();
    let (exit, log) = run("level0_no_168a", program(&code, CODE));
    assert_eq!(exit, 0x8A, "{log}");
}

/// For the probes: `level0`, with the LDT's alias that Windows gives
/// (INT 2Fh AX=168Ah "MS-DOS", its entry called with AX=0100h) in place
/// of 00F7h, through GS. EDI is kept.
fn level0_real(code: &mut Code, routine: &[u8]) {
    let name_at = code.here() + 6;
    code.emit(&[
        0x66, 0x57, // push edi
        0x1E, 0x0E, 0x1F, // push ds; push cs; pop ds
        0xBE, 0xFF, 0xFF, // mov si,name
        0xB8, 0x8A, 0x16, 0xCD, 0x2F, // mov ax,168Ah; int 2Fh
        0x1F, // pop ds
        0x06, 0x57, 0x89, 0xE5, // push es; push di; mov bp,sp
        0xB8, 0x00, 0x01, 0xFF, 0x5E, 0x00, // mov ax,0100h; call far [bp]
        0x83, 0xC4, 0x04, // add sp,4
        0x8E, 0xE8, // mov gs,ax
        0x66, 0x5F, // pop edi
        0xEB, 0x07, // jmp past the name
    ]);
    let name = code.here();
    code.emit(b"MS-DOS\0");
    code.patch(name_at, name);
    let mut setup = SETUP;
    assert_eq!(setup[24..27], [0x68, 0xF7, 0x00]);
    setup[24..27].copy_from_slice(&[0x0F, 0xA8, 0x90]); // push gs; nop
    let at = code.here();
    code.emit(&setup);
    let over = code.here();
    code.emit(&[0xE9, 0xFF, 0xFF]); // jmp after
    let routine_at = code.here();
    code.emit(routine).emit(&[0xCB]); // retf, 32-bit
    let after = code.here();
    code.patch(over + 1, after - (over + 3));
    code.patch(at + SETUP_ROUTINE, routine_at);
}

/// The probe programs, run on Windows for Workgroups 3.11
/// (tests/win16/data/win31-vmm/README.md): with `W31_PROBE_DIR` set,
/// this writes them there. Each writes what it finds to a file in C:\.
#[test]
#[ignore = "writes the probe programs for Windows 3.11; set W31_PROBE_DIR"]
fn write_the_windows_3_11_probe_programs() {
    let dir = std::path::PathBuf::from(std::env::var("W31_PROBE_DIR").expect("W31_PROBE_DIR"));
    let write = |name: &str, code: &Code| {
        fs::write(
            dir.join(format!("{name}.EXE")),
            program_named(name, code, CODE),
        )
        .unwrap();
    };
    // W31VMM, to VMM.TXT, through a flat data selector: the dwords at
    // 80001000h, at the page directory entry of the program's code
    // (through 80038000h), at those of 78000000h and 80000000h, and a
    // word 1 once it wrote the dword at 80001000h back.
    let mut code = Code::new();
    code.emit(&[
        0x31, 0xC0, 0xB9, 0x01, 0x00, 0xCD, 0x31, // DPMI 0000h: one selector
        0x89, 0xC7, 0x89, 0xC3, // mov di,ax; mov bx,ax
        0xB8, 0x07, 0x00, 0x31, 0xC9, 0x31, 0xD2, 0xCD, 0x31, // base 0
        0x89, 0xFB, // mov bx,di
        0xB8, 0x08, 0x00, 0xB9, 0xFF, 0xFF, 0xBA, 0xFF, 0xFF, 0xCD, 0x31, // limit 4 GB
        0x8C, 0xCB, 0xB8, 0x06, 0x00, 0xCD, 0x31, // CX:DX = CS's base
        0x8E, 0xC7, // mov es,di
        0x66, 0xBE, 0x00, 0x10, 0x00, 0x80, // mov esi,80001000h
        0x26, 0x66, 0x67, 0xFF, 0x36, // push dword [es:esi]
        0xC1, 0xE9, 0x06, // shr cx,6: the directory entry's number
        0x66, 0x0F, 0xB7, 0xF1, // movzx esi,cx
        0x66, 0xC1, 0xE6, 0x02, // shl esi,2
        0x66, 0x81, 0xC6, 0x00, 0x80, 0x03, 0x80, // add esi,80038000h
        0x26, 0x66, 0x67, 0xFF, 0x36, // push dword [es:esi]
        0x66, 0xBE, 0x80, 0x87, 0x03, 0x80, // mov esi,80038000h+1E0h*4
        0x26, 0x66, 0x67, 0xFF, 0x36, // push dword [es:esi]
        0x66, 0xBE, 0x00, 0x88, 0x03, 0x80, // mov esi,80038000h+200h*4
        0x26, 0x66, 0x67, 0xFF, 0x36, // push dword [es:esi]
        0x66, 0xBE, 0x00, 0x10, 0x00, 0x80, // mov esi,80001000h
        0x26, 0x66, 0x67, 0x8B, 0x06, // mov eax,[es:esi]
        0x26, 0x66, 0x67, 0x89, 0x06, // mov [es:esi],eax: faults if read-only
        0x6A, 0x01, // push 1: it didn't
    ]);
    save_stack(&mut code, "C:\\VMM.TXT", 18);
    code.emit(&[0xB0, 0x00]).exit_al();
    write("W31VMM", &code);
    // W31DIR finds the page directory among VMM's pages, wherever it
    // is: the first page from 80001000h on whose 1024 dwords are all 0
    // or present 4 KB directory entries, with those of the program's
    // code (present, level 3) and of 80000000h present. To DIR.TXT: its
    // address (0 if none), then its entries of the program's code, of
    // 78000000h and of 80000000h. Then it writes the directory's first
    // dword back from level 3, and writes a word 1 to DIRW.TXT if that
    // didn't fault.
    let mut code = Code::new();
    code.emit(&[
        0x31, 0xC0, 0xB9, 0x01, 0x00, 0xCD, 0x31, // DPMI 0000h: one selector
        0x89, 0xC7, 0x89, 0xC3, // mov di,ax; mov bx,ax
        0xB8, 0x07, 0x00, 0x31, 0xC9, 0x31, 0xD2, 0xCD, 0x31, // base 0
        0x89, 0xFB, // mov bx,di
        0xB8, 0x08, 0x00, 0xB9, 0xFF, 0xFF, 0xBA, 0xFF, 0xFF, 0xCD, 0x31, // limit 4 GB
        0x8C, 0xCB, 0xB8, 0x06, 0x00, 0xCD, 0x31, // CX:DX = CS's base
        0x8E, 0xC7, // mov es,di
        0xC1, 0xE9, 0x06, // shr cx,6: the directory entry's number
        0x66, 0x0F, 0xB7, 0xD9, // movzx ebx,cx
        0x66, 0xC1, 0xE3, 0x02, // shl ebx,2
        0x66, 0xBE, 0x00, 0x10, 0x00, 0x80, // mov esi,80001000h
    ]);
    // Near jumps: the place of each rel16, patched to `to`.
    let jump = |code: &mut Code, op: &[u8]| {
        code.emit(op).emit(&[0xFF, 0xFF]);
        code.here() - 2
    };
    let land = |code: &mut Code, at: u16, to: u16| code.patch(at, to.wrapping_sub(at + 2));
    let scan = code.here();
    code.emit(&[
        0x26, 0x66, 0x67, 0x8B, 0x04, 0x1E, // mov eax,[es:esi+ebx]
        0x24, 0x05, 0x3C, 0x05, // and al,5; cmp al,5: present, level 3
    ]);
    let not1 = jump(&mut code, &[0x0F, 0x85]); // jne next
    code.emit(&[
        0x26, 0x66, 0x67, 0x8B, 0x86, 0x00, 0x08, 0x00, 0x00, // mov eax,[es:esi+800h]
        0xA8, 0x01, // test al,1
    ]);
    let not2 = jump(&mut code, &[0x0F, 0x84]); // jz next
    code.emit(&[0x66, 0x31, 0xFF]); // xor edi,edi
    let each = code.here();
    code.emit(&[
        0x26, 0x66, 0x67, 0x8B, 0x04, 0xBE, // mov eax,[es:esi+edi*4]
        0x66, 0x85, 0xC0, // test eax,eax
    ]);
    let zero = jump(&mut code, &[0x0F, 0x84]); // jz fine
    code.emit(&[0xA8, 0x01]); // test al,1
    let not3 = jump(&mut code, &[0x0F, 0x84]); // jz next: not present, not 0
    code.emit(&[0xA8, 0x80]); // test al,80h
    let not4 = jump(&mut code, &[0x0F, 0x85]); // jnz next: a 4 MB page
    let fine = code.here();
    land(&mut code, zero, fine);
    code.emit(&[0x47, 0x81, 0xFF, 0x00, 0x04]); // inc di; cmp di,400h
    let again = jump(&mut code, &[0x0F, 0x82]); // jb each
    land(&mut code, again, each);
    let found = jump(&mut code, &[0xE9]); // jmp found
    let next = code.here();
    for at in [not1, not2, not3, not4] {
        land(&mut code, at, next);
    }
    code.emit(&[
        0x66, 0x81, 0xC6, 0x00, 0x10, 0x00, 0x00, // add esi,1000h
        0x66, 0x81, 0xFE, 0x00, 0x00, 0x04, 0x80, // cmp esi,80040000h
    ]);
    let back = jump(&mut code, &[0x0F, 0x82]); // jb scan
    land(&mut code, back, scan);
    code.emit(&[0x66, 0x31, 0xF6]); // xor esi,esi: none
    let end = code.here();
    land(&mut code, found, end);
    code.emit(&[
        0x26, 0x66, 0x67, 0xFF, 0xB6, 0x00, 0x08, 0x00, 0x00, // push dword [es:esi+800h]
        0x26, 0x66, 0x67, 0xFF, 0xB6, 0x80, 0x07, 0x00, 0x00, // push dword [es:esi+780h]
        0x26, 0x66, 0x67, 0xFF, 0x34, 0x1E, // push dword [es:esi+ebx]
        0x66, 0x56, // push esi
        0x66, 0x89, 0xF5, // mov ebp,esi: kept past the save
    ]);
    save_stack(&mut code, "C:\\DIR.TXT", 16);
    code.emit(&[
        0x66, 0x89, 0xEE, // mov esi,ebp
        0x66, 0x85, 0xF6, // test esi,esi
    ]);
    let none = jump(&mut code, &[0x0F, 0x84]); // jz done
    code.emit(&[
        0x26, 0x66, 0x67, 0x8B, 0x06, // mov eax,[es:esi]
        0x26, 0x66, 0x67, 0x89, 0x06, // mov [es:esi],eax: faults if read-only
        0x6A, 0x01, // push 1: it didn't
    ]);
    save_stack(&mut code, "C:\\DIRW.TXT", 2);
    let done = code.here();
    land(&mut code, none, done);
    code.emit(&[0xB0, 0x00]).exit_al();
    write("W31DIR", &code);
    // W31DRP sets DR1, writes what it reads back to DRP.TXT, and starts
    // W31DRC, which writes the DR1 it finds to DRC.TXT.
    let mut child = Code::new();
    level0_real(&mut child, &GET_DR1);
    child.emit(&[0x66, 0x57]); // push edi
    save_stack(&mut child, "C:\\DRC.TXT", 4);
    child.emit(&[0xB0, 0x00]).exit_al();
    write("W31DRC", &child);
    let mut code = Code::new();
    load_value(&mut code);
    level0_real(&mut code, &SET_DR1);
    level0_real(&mut code, &GET_DR1);
    code.emit(&[0x66, 0x57]); // push edi
    save_stack(&mut code, "C:\\DRP.TXT", 4);
    start_and_wait(&mut code, "W31DRC.EXE", "W31DRC");
    code.emit(&[0xB0, 0x00]).exit_al();
    write("W31DRP", &code);
    // W31DRS starts W31DRT, then sets DR1 and waits for it; W31DRT
    // yields 20 times, then writes the DR1 it finds to DRT.TXT.
    let mut child = Code::new();
    child.emit(&[0xB9, 0x14, 0x00]); // mov cx,20
    let top = child.here();
    child.emit(&[0x51]); // push cx
    child.call("KERNEL", YIELD);
    child.emit(&[0x59, 0x49]); // pop cx; dec cx
    let back = top.wrapping_sub(child.here() + 4);
    child.emit(&[0x0F, 0x85]).emit(&back.to_le_bytes()); // jnz top
    level0_real(&mut child, &GET_DR1);
    child.emit(&[0x66, 0x57]); // push edi
    save_stack(&mut child, "C:\\DRT.TXT", 4);
    child.emit(&[0xB0, 0x00]).exit_al();
    write("W31DRT", &child);
    let mut code = Code::new();
    start(&mut code, "W31DRT.EXE");
    load_value(&mut code);
    level0_real(&mut code, &SET_DR1);
    wait_for(&mut code, "W31DRT");
    code.emit(&[0xB0, 0x00]).exit_al();
    write("W31DRS", &code);
    // W31168A, to 168A.TXT: INT 2Fh AX=168Ah with "MS-DOS" (AX, DI,
    // ES), then the entry it gives called with AX=0100h (AX, the flags),
    // then DS's descriptor read through the selector that gave (zeros
    // when it failed).
    let mut code = Code::new();
    let name_at = code.here() + 4;
    code.emit(&[
        0x1E, 0x0E, 0x1F, // push ds; push cs; pop ds
        0xBE, 0xFF, 0xFF, // mov si,name
        0xB8, 0x8A, 0x16, 0xCD, 0x2F, // mov ax,168Ah; int 2Fh
        0x1F, // pop ds
        0x06, 0x57, 0x50, // push es; push di; push ax
        0x06, 0x57, 0x89, 0xE5, // push es; push di; mov bp,sp
        0xB8, 0x00, 0x01, 0xFF, 0x5E, 0x00, // mov ax,0100h; call far [bp]
        0x9C, 0x5B, // pushf; pop bx
        0x83, 0xC4, 0x04, // add sp,4
        0x50, 0x53, // push ax; push bx: AX, then the flags
        0xF6, 0xC3, 0x01, // test bl,1 (CF)
        0x75, 0x12, // jnz failed
        0x8E, 0xC0, // mov es,ax
        0x8C, 0xDE, 0x83, 0xE6, 0xF8, // mov si,ds; and si,0FFF8h
        0x26, 0x66, 0xFF, 0x74, 0x04, // push dword [es:si+4]
        0x26, 0x66, 0xFF, 0x34, // push dword [es:si]
        0xEB, 0x06, // jmp done
        0x66, 0x6A, 0x00, 0x66, 0x6A, 0x00, // failed: two zero dwords
    ]);
    save_stack(&mut code, "C:\\168A.TXT", 18);
    code.emit(&[0xB0, 0x00]).exit_al();
    let name = code.here();
    code.emit(b"MS-DOS\0");
    code.patch(name_at, name);
    write("W31168A", &code);
    // W31VER, to VER.TXT: GetVersion's AX, and AX after INT 2Fh
    // AX=1600h.
    let mut code = Code::new();
    code.call("KERNEL", GET_VERSION);
    code.emit(&[
        0x50, // push ax
        0xB8, 0x00, 0x16, 0xCD, 0x2F, // mov ax,1600h; int 2Fh
        0x50, // push ax
    ]);
    save_stack(&mut code, "C:\\VER.TXT", 4);
    code.emit(&[0xB0, 0x00]).exit_al();
    write("W31VER", &code);
    // W31V160A, to V160A.TXT: AX, BX and CX after INT 2Fh AX=160Ah.
    let mut code = Code::new();
    code.emit(&[
        0xB8, 0x0A, 0x16, // mov ax,160Ah
        0xCD, 0x2F, // int 2Fh
        0x51, 0x53, 0x50, // push cx; push bx; push ax
    ]);
    save_stack(&mut code, "C:\\V160A.TXT", 6);
    code.emit(&[0xB0, 0x00]).exit_al();
    write("W31V160A", &code);
}
