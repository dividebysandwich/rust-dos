//! The built-in Windows's Win16 loader and memory: Windows 3.1 programs
//! with segments flagged 32-bit, and the selectors such programs make
//! 32-bit; libraries that load their own segments; what Windows does for
//! their CLI, STI and INT n; the real-mode code they run through DPMI
//! (INT 31h AX=0300h to 0304h); and the prologues of exported functions
//! the loader patches. The programs are made byte by byte
//! (tests/common/win16), or assembled.

use crate::win16;

use iced_x86::code_asm::*;
use rust_dos_ne as ne;
use win16::{CODE, Code, module, program, run};

/// KERNEL's ordinals.
const GLOBAL_ALLOC: u16 = 15;
const GLOBAL_REALLOC: u16 = 16;
const GLOBAL_COMPACT: u16 = 25;
const MAKE_PROC_INSTANCE: u16 = 51;
const ALLOC_DS_TO_CS_ALIAS: u16 = 171;
const ZERO_SELECTOR: u16 = 183;
const GLOBAL_DOS_ALLOC: u16 = 184;

/// `mov bx,cs` and `mov bx,si`.
const BX_CS: [u8; 2] = [0x8C, 0xCB];
const BX_SI: [u8; 2] = [0x8B, 0xDE];

/// The descriptor of the selector `mov_bx` loads into BX, at ES:DI on the
/// stack, with DPMI 000Bh.
fn get_descriptor(code: &mut Code, mov_bx: [u8; 2]) {
    code.emit(&[
        0x8C, 0xD0, // mov ax,ss
        0x8E, 0xC0, // mov es,ax
        0x83, 0xEC, 0x08, // sub sp,8
        0x8B, 0xFC, // mov di,sp
    ])
    .emit(&mov_bx)
    .emit(&[
        0xB8, 0x0B, 0x00, // mov ax,000Bh: get the descriptor
        0xCD, 0x31, // int 31h
    ]);
}

/// After `get_descriptor`: set the D bit and write the descriptor back
/// with DPMI 000Ch, the stack as it was.
fn set_d_bit(code: &mut Code) {
    code.emit(&[
        0x26, 0x80, 0x4D, 0x06, 0x40, // or byte es:[di+6],40h: the D bit
        0xB8, 0x0C, 0x00, // mov ax,000Ch: set the descriptor
        0xCD, 0x31, // int 31h
        0x83, 0xC4, 0x08, // add sp,8
    ]);
}

/// After `get_descriptor`: end with the D bit (40h) as the exit code.
fn exit_with_d_bit(code: &mut Code) {
    code.emit(&[
        0x26, 0x8A, 0x45, 0x06, // mov al,es:[di+6]
        0x24, 0x40, // and al,40h
    ])
    .exit_al();
}

/// A fixed data block of 100h bytes, its selector in SI.
fn alloc_block(code: &mut Code) {
    code.push(0) // GMEM_FIXED
        .push(0)
        .push(0x100)
        .call("KERNEL", GLOBAL_ALLOC)
        .emit(&[0x8B, 0xF0]); // mov si,ax
}

/// On demand (`builtin_windows=auto`), DOS loading a Windows 3.1 program
/// starts the built-in Windows for it, as for a Win32 one, and the machine
/// is plain DOS again once it has ended.
#[test]
fn on_demand_a_windows_3_1_program_starts_the_built_in_windows() {
    let mut code = Code::new();
    code.emit(&[0xB0, 0x2A]).exit_al(); // mov al,2Ah
    let (exit, log) = win16::run_with("auto16", program(&code, CODE), |cpu, _| {
        cpu.bus.win32.on_demand = true;
    });
    assert_eq!(exit, 0x2A, "{log}");
    let starts = log.lines().find(|l| l.starts_with("[W32] The built-in Windows starts for"));
    assert!(starts.is_some_and(|l| l.contains("T.EXE (builtin_windows=auto in [emulator])")), "{log}");
}

#[test]
fn a_segment_flagged_32_bit_loads_as_16_bit_and_can_make_itself_32_bit() {
    // Makes its own selector 32-bit, as Metal Marines' 32-bit segment
    // does, then ends with 20h if it runs as 32-bit code, or 10h if it
    // still runs as 16-bit. The IRET that ends the INT 31h loads CS
    // again, so the code after it is 32-bit at once; the game checks that
    // the same way, with the carry of ADD AX,AX.
    let mut code = Code::new();
    get_descriptor(&mut code, BX_CS);
    set_d_bit(&mut code);
    code.emit(&[
        0x33, 0xC0, // xor (e)ax,(e)ax
        0xB4, 0x80, // mov ah,80h
        0x03, 0xC0, // add (e)ax,(e)ax: a carry only in 16-bit code
        0xB0, 0x10, // mov al,10h
        0x72, 0x02, // jc over the next
        0xB0, 0x20, // mov al,20h
    ])
    .exit_al();
    let (exit, log) = run("seg32", program(&code, CODE | ne::SEG_32BIT));
    assert_eq!(exit, 0x20, "{log}");
}

#[test]
fn a_block_keeps_the_d_bit_its_program_set_when_it_moves() {
    // A block made 32-bit, then grown to 2000h bytes and let move: the
    // new selector's D bit is the exit code.
    let mut code = Code::new();
    alloc_block(&mut code);
    get_descriptor(&mut code, BX_SI);
    set_d_bit(&mut code);
    code.emit(&[0x56]) // push si
        .push(0)
        .push(0x2000)
        .push(2) // GMEM_MOVEABLE
        .call("KERNEL", GLOBAL_REALLOC)
        .emit(&[0x8B, 0xF0]); // mov si,ax
    get_descriptor(&mut code, BX_SI);
    exit_with_d_bit(&mut code);
    let (exit, log) = run("realloc_big", program(&code, CODE));
    assert_eq!(exit, 0x40, "{log}");
}

#[test]
fn an_alias_of_a_32_bit_selector_is_32_bit() {
    // A data block made 32-bit, then a code alias of it: the alias's D
    // bit is the exit code.
    let mut code = Code::new();
    alloc_block(&mut code);
    get_descriptor(&mut code, BX_SI);
    set_d_bit(&mut code);
    code.emit(&[0x56]) // push si
        .call("KERNEL", ALLOC_DS_TO_CS_ALIAS)
        .emit(&[0x8B, 0xF0]); // mov si,ax
    get_descriptor(&mut code, BX_SI);
    exit_with_d_bit(&mut code);
    let (exit, log) = run("alias_big", program(&code, CODE));
    assert_eq!(exit, 0x40, "{log}");
}

#[test]
fn a_32_bit_offset_is_relocated_whole() {
    // A dword relocated to offset 1234h of the code segment, read back
    // as two words: exit code 1 if it is 00001234h.
    let mut code = Code::new();
    let read = code.here();
    code.emit(&[
        0x2E, 0xA1, 0x00, 0x00, // mov ax,cs:[dword]
        0x2E, 0x8B, 0x16, 0x00, 0x00, // mov dx,cs:[dword+2]
        0x3D, 0x34, 0x12, // cmp ax,1234h
        0x75, 0x08, // jne bad
        0x0B, 0xD2, // or dx,dx
        0x75, 0x04, // jne bad
        0xB0, 0x01, // mov al,1
        0xEB, 0x02, // jmp over the next
        0xB0, 0x00, // bad: mov al,0
    ])
    .exit_al();
    let dword = code.here();
    code.emit(&[0xFF, 0xFF, 0x00, 0x00]);
    code.patch(read + 2, dword);
    code.patch(read + 7, dword + 2);
    let target = ne::Target::Internal {
        segment: 1,
        offset: 0x1234,
    };
    code.fixup(dword, ne::ADDR_OFFSET32, target);
    let (exit, log) = run("offset32", program(&code, CODE | ne::SEG_32BIT));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn an_iterated_segment_loads_expanded_and_relocated() {
    // The segment's data is three records: the code once, 5Ah 20h times,
    // and a word relocated to offset 1234h. The relocation's offset is in
    // the expanded data, as in Delphi 1's programs. Exit code 1 if the
    // code reads both back: 1234h, and 5Ah at the run's last byte.
    let mut code = Code::new();
    code.emit(&[
        0x2E, 0xA1, 0x00, 0x00, // mov ax,cs:[word]
        0x3D, 0x34, 0x12, // cmp ax,1234h
        0x75, 0x0C, // jne bad
        0x2E, 0xA0, 0x00, 0x00, // mov al,cs:[run+1Fh]
        0x3C, 0x5A, // cmp al,5Ah
        0x75, 0x04, // jne bad
        0xB0, 0x01, // mov al,1
        0xEB, 0x02, // jmp over the next
        0xB0, 0x00, // bad: mov al,0
    ])
    .exit_al();
    let run_at = code.here();
    let word = run_at + 0x20;
    code.patch(2, word);
    code.patch(11, run_at + 0x1F);
    let record = |repeat: u16, bytes: &[u8]| {
        let mut r = repeat.to_le_bytes().to_vec();
        r.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        r.extend_from_slice(bytes);
        r
    };
    let mut packed = record(1, &code.bytes);
    packed.extend(record(0x20, &[0x5A]));
    packed.extend(record(1, &[0xFF, 0xFF]));
    code.bytes = packed;
    code.alloc = word as u32 + 2;
    let target = ne::Target::Internal {
        segment: 1,
        offset: 0x1234,
    };
    code.fixup(word, ne::ADDR_OFFSET, target);
    let (exit, log) = run("iterated", program(&code, CODE | ne::SEG_ITERATED));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn cli_and_sti_go_on_in_a_task() {
    // Windows virtualizes the interrupt flag of its protected-mode
    // programs: CLI and STI at level 3 go on. Exit code 7 if they did.
    let mut code = Code::new();
    code.emit(&[
        0xFA, // cli
        0xFB, // sti
        0xB0, 0x07, // mov al,7
    ])
    .exit_al();
    let (exit, log) = run("cli_sti", program(&code, CODE));
    assert_eq!(exit, 7, "{log}");
}

/// A task goes on after the instructions only the system may run that
/// Windows 98 passes over (fixtures/probe-ring3-privileged), and reads
/// none of the system's registers: AL stays 7, which it also gets back
/// from DR1.
#[test]
fn a_task_goes_on_after_the_instructions_windows_98_passes_over() {
    let mut code = Code::new();
    code.emit(&[
        0xB0, 0x07, // mov al,7
        0x0F, 0x20, 0xE0, // mov eax,cr4
        0x0F, 0x20, 0xC0, // mov eax,cr0
        0x0F, 0x22, 0xC0, // mov cr0,eax
        0x0F, 0x06, // clts
        0x0F, 0x08, // invd
        0xF4, // hlt
        0x0F, 0x21, 0xF8, // mov eax,dr7
        0x0F, 0x23, 0xC8, // mov dr1,eax
        0xB0, 0x00, // mov al,0
        0x0F, 0x21, 0xC8, // mov eax,dr1
    ])
    .exit_al();
    let (exit, log) = run("passed_over", program(&code, CODE));
    assert_eq!(exit, 7, "{log}");
}

#[test]
fn cli_at_offset_28h_goes_on_in_a_task() {
    // The #GP of a task's CLI at offset 28h pushes an error code and an
    // EIP of 28h, where a frame from level 0 has its CS, the system's
    // level 0 code segment. It is still the task's fault, and CLI goes
    // on. Exit code 7 if it did.
    let mut code = Code::new();
    code.emit(&[0x90; 0x28]);
    assert_eq!(code.here(), 0x28);
    code.emit(&[
        0xFA, // cli
        0xFB, // sti
        0xB0, 0x07, // mov al,7
    ])
    .exit_al();
    let (exit, log) = run("cli_at_28h", program(&code, CODE));
    assert_eq!(exit, 7, "{log}");
}

#[test]
fn a_real_mode_handler_a_task_set_runs_for_its_int() {
    // Windows 98 Setup's way of running code in real mode: the code goes
    // into a block of GlobalDOSAlloc, its address into the real-mode
    // vector table through __0000H, and an INT of the task's runs it,
    // with the task's registers in and out. The handler gives AL = BL +
    // 1, so the exit code is 42h if it ran.
    let mut code = Code::new();
    code.push(0)
        .push(0x10)
        .call("KERNEL", GLOBAL_DOS_ALLOC)
        .emit(&[
            0x8E, 0xC0, // mov es,ax: the block's selector
            0x26, 0xC7, 0x06, 0x00, 0x00, 0x88, 0xD8, // mov es:[0],"mov al,bl"
            0x26, 0xC7, 0x06, 0x02, 0x00, 0xFE, 0xC0, // mov es:[2],"inc al"
            0x26, 0xC6, 0x06, 0x04, 0x00, 0xCF, // mov es:[4],"iret"
        ]);
    let zero = code.here() + 1;
    code.emit(&[
        0xBB, 0xFF, 0xFF, // mov bx,__0000H
        0x8E, 0xC3, // mov es,bx
        0xFA, // cli
        0x26, 0xC7, 0x06, 0x80, 0x01, 0x00, 0x00, // mov es:[180h],0: INT 60h
        0x26, 0x89, 0x16, 0x82, 0x01, // mov es:[182h],dx: the segment
        0xFB, // sti
        0xB3, 0x41, // mov bl,41h
        0xCD, 0x60, // int 60h
        0x26, 0x66, 0xC7, 0x06, 0x80, 0x01, 0, 0, 0, 0, // mov es:[180h],0
    ])
    .exit_al();
    let kernel = code.module("KERNEL");
    let target = ne::Target::Ordinal {
        module: kernel,
        ordinal: ZERO_SELECTOR,
    };
    code.fixup(zero, ne::ADDR_OFFSET, target);
    let (exit, log) = run("real_mode_handler", program(&code, CODE));
    assert_eq!(exit, 0x42, "{log}");
}

#[test]
fn an_int_0_instruction_of_a_task_doesnt_run_doss_handler() {
    // DOS's handler is in low memory, where a program's would be. It ends
    // the running DOS program, and with it Windows.
    let mut code = Code::new();
    code.emit(&[
        0xCD, 0x00, // int 0
        0xB0, 0x07, // mov al,7
    ])
    .exit_al();
    let (exit, log) = run("int_0", program(&code, CODE));
    assert_eq!(exit, 7, "{log}");
}

/// A program with the module flags `module_flags` that calls its
/// exported function through MakeProcInstance's thunk, kept at 10h of
/// its data segment, with DS 0. It passes MakeProcInstance its instance
/// if `instance`, else 0. The function has the "mov ax,ds; nop"
/// prologue, sets DS from AX and returns it; the program ends with 0 if
/// that was its data segment (SS) and 1 if not.
fn exported_callback_program(module_flags: u16, instance: bool) -> Vec<u8> {
    let mut code = Code::new();
    let function_at = code.here() + 2;
    code.push_far(0);
    if instance {
        code.emit(&[0x57]); // push di: the instance
    } else {
        code.push(0);
    }
    code.call("KERNEL", MAKE_PROC_INSTANCE)
        .emit(&[
            0x36, 0xA3, 0x10, 0x00, // mov ss:[10h],ax
            0x36, 0x89, 0x16, 0x12, 0x00, // mov ss:[12h],dx
            0x31, 0xC0, // xor ax,ax
            0x8E, 0xD8, // mov ds,ax
            0x36, 0xFF, 0x1E, 0x10, 0x00, // call far ss:[10h]
            0x8C, 0xD1, // mov cx,ss
            0x3B, 0xC1, // cmp ax,cx
            0xB0, 0x00, // mov al,0
            0x74, 0x02, // je over the next
            0xB0, 0x01, // mov al,1
        ])
        .exit_al();
    let function = code.here();
    code.emit(&[
        0x8C, 0xD8, 0x90, // mov ax,ds; nop: the prologue the loader patches
        0x45, // inc bp
        0x55, // push bp
        0x8B, 0xEC, // mov bp,sp
        0x1E, // push ds
        0x8E, 0xD8, // mov ds,ax
        0x8C, 0xD8, // mov ax,ds: the data segment it got
        0x1F, // pop ds
        0x5D, // pop bp
        0x4D, // dec bp
        0xCB, // retf
    ]);
    code.patch(function_at, function);
    module(&code, CODE, module_flags, &[], &[function])
}

#[test]
fn an_exported_function_of_a_singledata_program_gets_its_data_segment() {
    // Borland's linker marks some programs SINGLEDATA (Memphis Math's
    // MMAP.EXE and MINVEN.EXE) and flags their exports as exported only,
    // not as using the shared data segment. Windows still patches their
    // prologues: with "mov ax,ds" left in, a call through the thunk runs
    // the function with the caller's DS.
    let program = exported_callback_program(ne::SINGLEDATA, true);
    let (exit, log) = run("singledata_callback", program);
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn an_exported_function_of_a_multipledata_program_gets_its_data_segment() {
    let program = exported_callback_program(ne::MULTIPLEDATA, true);
    let (exit, log) = run("multipledata_callback", program);
    assert_eq!(exit, 0, "{log}");
}

/// MakeProcInstance with no instance makes a thunk for the caller's data
/// segment, as Wine's does: the program's export, whose prologue the
/// loader made "nop; nop", gets the program's data segment through it.
#[test]
fn make_proc_instance_without_an_instance_uses_the_callers_data_segment() {
    let program = exported_callback_program(ne::SINGLEDATA, false);
    let (exit, log) = run("callback_no_instance", program);
    assert_eq!(exit, 0, "{log}");
}

/// LIB.DLL, a SINGLEDATA library whose ordinal 1, flagged exported only,
/// has the "mov ax,ds; nop" prologue, sets DS from AX and returns the
/// word at 10h of that segment: 1772h in the library's data segment.
fn singledata_library() -> Vec<u8> {
    let mut b = ne::Builder::new("LIB", ne::LIBMODULE | ne::SINGLEDATA | ne::PROTMODE);
    let text = b.segment(ne::SegmentSpec {
        data: vec![
            0xB8, 0x01, 0x00, 0xCB, // LibMain: mov ax,1; retf
            0x8C, 0xD8, 0x90, // mov ax,ds; nop: the prologue patched
            0x45, // inc bp
            0x55, // push bp
            0x8B, 0xEC, // mov bp,sp
            0x1E, // push ds
            0x8E, 0xD8, // mov ds,ax
            0xA1, 0x10, 0x00, // mov ax,[10h]
            0x1F, // pop ds
            0x5D, // pop bp
            0x4D, // dec bp
            0xCB, // retf
        ],
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    let mut data = vec![0; 0x12];
    data[0x10..].copy_from_slice(&0x1772u16.to_le_bytes());
    let data = b.segment(ne::SegmentSpec {
        data,
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0x100,
        relocations: Vec::new(),
    });
    b.auto_data(data, 0, 0);
    b.entry_point(text, 0);
    let entry = ne::Entry::Code {
        segment: text as u8,
        offset: 4,
        flags: ne::ENTRY_EXPORTED,
        moveable: true,
    };
    b.entry(1, entry);
    b.build()
}

#[test]
fn an_exported_function_of_a_singledata_library_gets_its_data_segment() {
    // A library's exports are called directly, with the caller's DS (0
    // here), so its loader-patched prologue has to load the library's
    // own data segment even where the linker left out the shared-data
    // flag. The program ends with 0 if the function read the library's
    // 1772h, 1 if not.
    let mut code = Code::new();
    code.emit(&[
        0x31, 0xC0, // xor ax,ax
        0x8E, 0xD8, // mov ds,ax
    ])
    .call("LIB", 1)
    .emit(&[
        0x3D, 0x72, 0x17, // cmp ax,1772h
        0xB0, 0x00, // mov al,0
        0x74, 0x02, // je over the next
        0xB0, 0x01, // mov al,1
    ])
    .exit_al();
    let exe = program(&code, CODE);
    let (exit, log) = win16::run_with("singledata_library_export", exe, |_, dir| {
        std::fs::write(dir.join("LIB.DLL"), singledata_library()).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
}

/// The DPMI tests' places in the automatic data segment: the DOS block's
/// segment and selector, the callback's address and how many times its
/// procedure ran, and three real mode call structures.
const RM_SEG: u32 = 0x10;
const RM_SEL: u32 = 0x12;
const CB_ADDR: u32 = 0x14;
const CB_COUNT: u32 = 0x18;
const STRUCT: u32 = 0x20;
const STRUCT2: u32 = 0x60;
const STRUCT3: u32 = 0xA0;

/// The fields of a real mode call structure.
const RC_EDX: u32 = 0x14;
const RC_EBX: u32 = 0x10;
const RC_ECX: u32 = 0x18;
const RC_EAX: u32 = 0x1C;
const RC_FLAGS: u32 = 0x20;
const RC_IP: u32 = 0x2A;
const RC_CS: u32 = 0x2C;
const RC_SP: u32 = 0x2E;
const RC_SS: u32 = 0x30;

/// Where a callback's procedure is in the code segment.
const PROC: usize = 0x280;

/// Where the real-mode code is in the code segment, and its bytes. It is
/// copied to offset 0 of a block of DOS memory of `RM_PARAS`, whose
/// last bytes hold the callback's address (`RM_CB_PTR`) and a stack.
const REAL: usize = 0x300;
const REAL_LEN: usize = 0x100;
const RM_PARAS: u32 = 0x20;
const RM_CB_PTR: u16 = 0x1F0;
const RM_STACK: u32 = 0x1E0;

fn asm16(f: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>) -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    f(&mut a).unwrap();
    a.assemble(0).unwrap()
}

/// Real-mode code with `parts` at their offsets.
fn real_code(parts: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut code = vec![0xCC; REAL_LEN];
    for (at, bytes) in parts {
        code[*at..*at + bytes.len()].copy_from_slice(bytes);
    }
    code
}

/// Zero the call structure at `at` of the data segment.
fn clear_struct(a: &mut CodeAssembler, at: u32) -> Result<(), IcedError> {
    a.push(ds)?;
    a.pop(es)?;
    a.mov(di, at)?;
    a.mov(cx, 0x19)?;
    a.xor(ax, ax)?;
    a.cld()?;
    a.rep().stosw()
}

/// Point the real-mode vector `vector` at `offset` of the DOS block, with
/// DPMI 0201h.
fn set_vector(a: &mut CodeAssembler, vector: u32, offset: u32) -> Result<(), IcedError> {
    a.mov(ax, 0x0201)?;
    a.mov(bl, vector)?;
    a.mov(cx, word_ptr(RM_SEG))?;
    a.mov(dx, offset)?;
    a.int(0x31)
}

/// INT 31h function `function` with the structure at `at`, BX `bx` and
/// CX `words`, going to `fail` if it sets CF.
fn call_real(
    a: &mut CodeAssembler,
    function: u32,
    bx_value: u32,
    words: u32,
    at: u32,
    fail: CodeLabel,
) -> Result<(), IcedError> {
    a.mov(ax, function)?;
    a.mov(bx, bx_value)?;
    a.mov(cx, words)?;
    a.push(ds)?;
    a.pop(es)?;
    a.mov(di, at)?;
    a.int(0x31)?;
    a.jc(fail)
}

/// The structure's CS:IP: the DOS block's `offset`.
fn set_target(a: &mut CodeAssembler, at: u32, offset: u32) -> Result<(), IcedError> {
    a.mov(word_ptr(at + RC_IP), offset)?;
    a.mov(ax, word_ptr(RM_SEG))?;
    a.mov(word_ptr(at + RC_CS), ax)
}

/// A Windows 3.1 program that copies `real` to a block of DOS memory
/// (DPMI 0100h, through a data alias of its code segment) and runs
/// `body`, which ends it with AL as the exit code. A DPMI call that
/// fails ends it with EEh: `body` gets the label to go to for that.
/// `procedure` goes at `PROC`.
fn dpmi_program(
    real: Vec<u8>,
    procedure: Vec<u8>,
    body: impl FnOnce(&mut CodeAssembler, CodeLabel) -> Result<(), IcedError>,
) -> Vec<u8> {
    let main = asm16(|a| {
        let mut fail = a.create_label();
        a.mov(ax, 0x0100)?;
        a.mov(bx, RM_PARAS)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.mov(word_ptr(RM_SEG), ax)?;
        a.mov(word_ptr(RM_SEL), dx)?;
        a.mov(ax, 0x000A)?;
        a.mov(bx, cs)?;
        a.int(0x31)?;
        a.jc(fail)?;
        a.push(ds)?;
        a.mov(es, word_ptr(RM_SEL))?;
        a.mov(ds, ax)?;
        a.xor(di, di)?;
        a.mov(si, REAL as u32)?;
        a.mov(cx, REAL_LEN as u32)?;
        a.cld()?;
        a.rep().movsb()?;
        a.pop(ds)?;
        body(a, fail)?;
        a.mov(ah, 0x4C)?;
        a.int(0x21)?;
        a.set_label(&mut fail)?;
        a.mov(ax, 0x4CEE)?;
        a.int(0x21)
    });
    assert!(
        main.len() <= PROC,
        "the program's code runs into what follows"
    );
    assert!(PROC + procedure.len() <= REAL);
    let mut bytes = main;
    bytes.resize(PROC, 0xCC);
    bytes.extend_from_slice(&procedure);
    bytes.resize(REAL, 0xCC);
    bytes.extend_from_slice(&real);
    let mut code = Code::new();
    code.emit(&bytes);
    program(&code, CODE)
}

#[test]
fn dpmi_0300h_runs_a_handler_a_task_put_in_the_vector_table() {
    // The handler gives AL = BL + 1 and CF set, returning with RETF 2 as
    // DOS's handlers do: the structure gets both.
    let real = real_code(&[(0, vec![0x88, 0xD8, 0xFE, 0xC0, 0xF9, 0xCA, 0x02, 0x00])]);
    let (exit, log) = run(
        "dpmi_0300h_hooked",
        dpmi_program(real, Vec::new(), |a, fail| {
            set_vector(a, 0x60, 0)?;
            clear_struct(a, STRUCT)?;
            a.mov(byte_ptr(STRUCT + RC_EBX), 0x41)?;
            call_real(a, 0x0300, 0x60, 0, STRUCT, fail)?;
            a.test(byte_ptr(STRUCT + RC_FLAGS), 1)?;
            a.jz(fail)?;
            a.mov(al, byte_ptr(STRUCT + RC_EAX))
        }),
    );
    assert_eq!(exit, 0x42, "{log}");
}

/// The block at BX:CX and SI:DI, whose first byte is to be 5Ah, through the
/// selector at `RM_SEG`.
fn block_holds(a: &mut CodeAssembler, bad: CodeLabel) -> Result<(), IcedError> {
    a.cmp(bx, si)?;
    a.jne(bad)?;
    a.cmp(cx, di)?;
    a.jne(bad)?;
    a.mov(dx, cx)?;
    a.mov(cx, bx)?;
    a.mov(bx, word_ptr(RM_SEG))?;
    a.mov(ax, 0x0007)?; // the selector's base
    a.int(0x31)?;
    a.mov(es, bx)?;
    a.cmp(byte_ptr(0).es(), 0x5A)?;
    a.jne(bad)
}

/// DPMI 0503h, as Windows 98 SE has it (fixtures/probe-dpmi-resize): a
/// block that needs more pages moves with what it holds, and one that
/// doesn't stays. A resize to nothing, and one of the handle from before
/// the move, fail with AX as it was. The 32-bit engine of Chessmaster 4000
/// Turbo ran out of memory at once, as every resize failed. The block is
/// where one was freed before it, whose pages the processor mustn't find
/// there any more: what is written then goes to the block's own.
#[test]
fn dpmi_0503h_resizes_a_block() {
    const OLD: u32 = 0x20;
    let main = asm16(|a| {
        let mut bad = a.create_label();
        a.xor(ax, ax)?;
        a.mov(cx, 1)?;
        a.int(0x31)?;
        a.mov(word_ptr(RM_SEG), ax)?;
        a.mov(bx, ax)?;
        a.mov(ax, 0x0008)?; // its limit
        a.xor(cx, cx)?;
        a.mov(dx, 0xFFFF)?;
        a.int(0x31)?;
        a.jc(bad)?;
        a.mov(ax, 0x0501)?;
        a.xor(bx, bx)?;
        a.mov(cx, 0x2000)?;
        a.int(0x31)?;
        a.jc(bad)?;
        a.mov(dx, cx)?;
        a.mov(cx, bx)?;
        a.mov(bx, word_ptr(RM_SEG))?;
        a.mov(ax, 0x0007)?;
        a.int(0x31)?;
        a.mov(es, bx)?;
        a.mov(byte_ptr(0).es(), 1)?;
        a.mov(byte_ptr(0x1000).es(), 2)?;
        a.mov(ax, 0x0502)?;
        a.int(0x31)?;
        a.jc(bad)?;
        a.mov(ax, 0x0501)?;
        a.xor(bx, bx)?;
        a.mov(cx, 0x2000)?;
        a.int(0x31)?;
        a.jc(bad)?;
        a.mov(word_ptr(OLD), si)?;
        a.mov(word_ptr(OLD + 2), di)?;
        a.mov(dx, cx)?;
        a.mov(cx, bx)?;
        a.mov(bx, word_ptr(RM_SEG))?;
        a.mov(ax, 0x0007)?;
        a.int(0x31)?;
        a.mov(es, bx)?;
        a.mov(byte_ptr(0).es(), 0x5A)?;
        // To 3 pages: elsewhere.
        a.mov(ax, 0x0503)?;
        a.xor(bx, bx)?;
        a.mov(cx, 0x2001)?;
        a.int(0x31)?;
        a.jc(bad)?;
        a.mov(ax, si)?;
        a.xor(ax, word_ptr(OLD))?;
        a.mov(dx, di)?;
        a.xor(dx, word_ptr(OLD + 2))?;
        a.or(ax, dx)?;
        a.jz(bad)?;
        block_holds(a, bad)?;
        // To fewer bytes and to its 3 pages again: where it is.
        for size in [100, 0x3000] {
            a.push(si)?;
            a.push(di)?;
            a.mov(ax, 0x0503)?;
            a.xor(bx, bx)?;
            a.mov(cx, size)?;
            a.int(0x31)?;
            a.pop(dx)?;
            a.pop(ax)?;
            a.jc(bad)?;
            a.cmp(ax, si)?;
            a.jne(bad)?;
            a.cmp(dx, di)?;
            a.jne(bad)?;
            block_holds(a, bad)?;
        }
        // To nothing, and by the old handle.
        a.mov(ax, 0x0503)?;
        a.xor(bx, bx)?;
        a.xor(cx, cx)?;
        a.int(0x31)?;
        a.jnc(bad)?;
        a.cmp(ax, 0x0503)?;
        a.jne(bad)?;
        a.push(si)?;
        a.push(di)?;
        a.mov(si, word_ptr(OLD))?;
        a.mov(di, word_ptr(OLD + 2))?;
        a.mov(cx, 0x1000)?;
        a.int(0x31)?;
        a.pop(di)?;
        a.pop(si)?;
        a.jnc(bad)?;
        // The block is there still, and goes by its new handle.
        a.mov(ax, 0x0502)?;
        a.int(0x31)?;
        a.jc(bad)?;
        a.mov(ax, 0x4C01)?;
        a.int(0x21)?;
        a.set_label(&mut bad)?;
        a.mov(ax, 0x4C02)?;
        a.int(0x21)
    });
    let mut code = Code::new();
    code.emit(&main);
    let (exit, log) = run("dpmi_0503h", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn dpmi_0300h_runs_the_bios_for_a_vector_it_has() {
    // INT 12h through the vector table's own handler, the BIOS's: the
    // memory size at 40h:13h.
    let (exit, log) = run(
        "dpmi_0300h_bios",
        dpmi_program(real_code(&[]), Vec::new(), |a, fail| {
            clear_struct(a, STRUCT)?;
            call_real(a, 0x0300, 0x12, 0, STRUCT, fail)?;
            a.mov(ax, 0x0002)?;
            a.mov(bx, 0x40)?;
            a.int(0x31)?;
            a.jc(fail)?;
            a.mov(es, ax)?;
            a.mov(ax, word_ptr(0x13).es())?;
            a.cmp(ax, word_ptr(STRUCT + RC_EAX))?;
            a.jne(fail)?;
            a.cmp(ax, 0)?;
            a.je(fail)?;
            a.mov(al, 1)
        }),
    );
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn dpmi_0301h_calls_a_procedure_with_words_of_the_tasks_stack() {
    // The procedure gives the second word less the first: both copied,
    // in the order the task's stack has them.
    let procedure = asm16(|a| {
        a.push(bp)?;
        a.mov(bp, sp)?;
        a.mov(ax, word_ptr(bp + 8))?;
        a.sub(ax, word_ptr(bp + 6))?;
        a.pop(bp)?;
        a.retf()
    });
    let (exit, log) = run(
        "dpmi_0301h",
        dpmi_program(real_code(&[(0, procedure)]), Vec::new(), |a, fail| {
            clear_struct(a, STRUCT)?;
            set_target(a, STRUCT, 0)?;
            a.push(0x1234)?;
            a.push(0x0101)?;
            call_real(a, 0x0301, 0, 2, STRUCT, fail)?;
            a.add(sp, 4)?;
            a.cmp(word_ptr(STRUCT + RC_EAX), 0x1133)?;
            a.jne(fail)?;
            a.mov(al, 1)
        }),
    );
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn dpmi_0302h_calls_a_procedure_with_an_iret_frame() {
    // The procedure starts with IF and TF clear (DX), finds the word
    // copied above the IRET frame, and the flags it returns (CF, from
    // the frame, which has the structure's) go back in the structure.
    let procedure = asm16(|a| {
        a.pushf()?;
        a.pop(dx)?;
        a.push(bp)?;
        a.mov(bp, sp)?;
        a.mov(ax, word_ptr(bp + 8))?;
        a.pop(bp)?;
        a.iret()
    });
    let (exit, log) = run(
        "dpmi_0302h",
        dpmi_program(real_code(&[(0, procedure)]), Vec::new(), |a, fail| {
            clear_struct(a, STRUCT)?;
            set_target(a, STRUCT, 0)?;
            a.mov(word_ptr(STRUCT + RC_FLAGS), 0x0303)?;
            a.push(0x0042)?;
            call_real(a, 0x0302, 0, 1, STRUCT, fail)?;
            a.add(sp, 2)?;
            a.test(byte_ptr(STRUCT + RC_FLAGS), 1)?;
            a.jz(fail)?;
            a.test(word_ptr(STRUCT + RC_EDX), 0x0300)?;
            a.jnz(fail)?;
            a.mov(al, byte_ptr(STRUCT + RC_EAX))
        }),
    );
    assert_eq!(exit, 0x42, "{log}");
}

#[test]
fn dpmi_real_mode_code_runs_on_the_stack_its_structure_gives() {
    // The procedure gives its SS:SP: the structure's, under the return
    // address, and with SS:SP 0:0 the host's. The structure keeps its
    // SS:SP either way.
    let procedure = asm16(|a| {
        a.mov(ax, ss)?;
        a.mov(dx, sp)?;
        a.retf()
    });
    let (exit, log) = run(
        "dpmi_real_stack",
        dpmi_program(real_code(&[(0, procedure)]), Vec::new(), |a, fail| {
            clear_struct(a, STRUCT)?;
            set_target(a, STRUCT, 0)?;
            a.mov(ax, word_ptr(RM_SEG))?;
            a.mov(word_ptr(STRUCT + RC_SS), ax)?;
            a.mov(word_ptr(STRUCT + RC_SP), RM_STACK)?;
            call_real(a, 0x0301, 0, 0, STRUCT, fail)?;
            a.mov(ax, word_ptr(RM_SEG))?;
            a.cmp(word_ptr(STRUCT + RC_EAX), ax)?;
            a.jne(fail)?;
            a.cmp(word_ptr(STRUCT + RC_EDX), RM_STACK - 4)?;
            a.jne(fail)?;
            a.cmp(word_ptr(STRUCT + RC_SP), RM_STACK)?;
            a.jne(fail)?;
            a.mov(word_ptr(STRUCT + RC_SS), 0)?;
            a.mov(word_ptr(STRUCT + RC_SP), 0)?;
            call_real(a, 0x0301, 0, 0, STRUCT, fail)?;
            a.mov(ax, word_ptr(RM_SEG))?;
            a.cmp(word_ptr(STRUCT + RC_EAX), ax)?;
            a.je(fail)?;
            a.cmp(word_ptr(STRUCT + RC_EAX), 0)?;
            a.je(fail)?;
            a.cmp(word_ptr(STRUCT + RC_SS), 0)?;
            a.jne(fail)?;
            a.mov(al, 1)
        }),
    );
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn dpmi_real_mode_code_calls_back_into_a_task_that_calls_real_mode_again() {
    // INT 60h's handler calls the task's callback (0303h), whose
    // procedure runs INT 61h's handler through 0300h, nested, and gives
    // what that returned (BL doubled) to the first handler in CX, which
    // returns it in AL.
    let int60 = asm16(|a| {
        a.db(&[0x2E, 0xFF, 0x1E])?; // call far cs:[RM_CB_PTR]
        a.dw(&[RM_CB_PTR])?;
        a.mov(al, cl)?;
        a.iret()
    });
    let int61 = asm16(|a| {
        a.mov(al, bl)?;
        a.add(al, al)?;
        a.iret()
    });
    let real = real_code(&[(0, int60), (0x40, int61)]);
    // The callback's procedure: DS:SI the real-mode stack, ES:DI the
    // structure. It returns as the RETF would, and runs on the task's
    // stack, in the automatic data segment.
    let procedure = asm16(|a| {
        let mut fail = a.create_label();
        a.mov(ax, word_ptr(si))?;
        a.mov(word_ptr(di + RC_IP).es(), ax)?;
        a.mov(ax, word_ptr(si + 2))?;
        a.mov(word_ptr(di + RC_CS).es(), ax)?;
        a.add(word_ptr(di + RC_SP).es(), 4)?;
        a.push(es)?;
        a.push(di)?;
        a.push(ss)?;
        a.pop(ds)?;
        a.inc(byte_ptr(CB_COUNT))?;
        clear_struct(a, STRUCT3)?;
        a.mov(byte_ptr(STRUCT3 + RC_EBX), 0x21)?;
        call_real(a, 0x0300, 0x61, 0, STRUCT3, fail)?;
        a.pop(di)?;
        a.pop(es)?;
        a.mov(ax, word_ptr(STRUCT3 + RC_EAX))?;
        a.mov(word_ptr(di + RC_ECX).es(), ax)?;
        a.iret()?;
        a.set_label(&mut fail)?;
        a.mov(ax, 0x4CEE)?;
        a.int(0x21)
    });
    let (exit, log) = run(
        "dpmi_callback",
        dpmi_program(real, procedure, |a, fail| {
            set_vector(a, 0x60, 0)?;
            set_vector(a, 0x61, 0x40)?;
            a.push(ds)?;
            a.pop(es)?;
            a.push(ds)?;
            a.push(cs)?;
            a.pop(ds)?;
            a.mov(si, PROC as u32)?;
            a.mov(di, STRUCT2)?;
            a.mov(ax, 0x0303)?;
            a.int(0x31)?;
            a.pop(ds)?;
            a.jc(fail)?;
            a.mov(word_ptr(CB_ADDR), dx)?;
            a.mov(word_ptr(CB_ADDR + 2), cx)?;
            a.mov(es, word_ptr(RM_SEL))?;
            a.mov(word_ptr(RM_CB_PTR as u32).es(), dx)?;
            a.mov(word_ptr(RM_CB_PTR as u32 + 2).es(), cx)?;
            clear_struct(a, STRUCT)?;
            call_real(a, 0x0300, 0x60, 0, STRUCT, fail)?;
            a.cmp(byte_ptr(CB_COUNT), 1)?;
            a.jne(fail)?;
            // Free the callback; a second time fails.
            for freed in [false, true] {
                a.mov(ax, 0x0304)?;
                a.mov(cx, word_ptr(CB_ADDR + 2))?;
                a.mov(dx, word_ptr(CB_ADDR))?;
                a.int(0x31)?;
                if freed { a.jnc(fail)? } else { a.jc(fail)? }
            }
            a.mov(al, byte_ptr(STRUCT + RC_EAX))
        }),
    );
    assert_eq!(exit, 0x42, "{log}");
}

/// SELF.DLL, a library that loads its own segments, as a compressed one
/// does: its first segment is the loader (`loader_segment`), which loads
/// segment 2. Segment 2 has VALUE, which returns 42. With `dgroup`,
/// segment 2 is instead the library's automatic data segment.
fn self_loading_dll(dgroup: bool) -> Vec<u8> {
    self_loading_dll_that_loads(dgroup, None)
}

/// `self_loading_dll`, whose BootApp gives `value` and does nothing else.
fn failing_self_loading_dll(value: u8) -> Vec<u8> {
    let mut dll = self_loading_dll(false);
    let boot = [0x55, 0x8B, 0xEC, 0x1E, 0x56, 0x8E, 0x5E, 0x08]; // BootApp's start
    let at = dll.windows(8).position(|w| w == boot).unwrap();
    dll[at..at + 6].copy_from_slice(&[0xB8, value, 0x00, 0xCA, 0x04, 0x00]); // mov ax, value; retf 4
    dll
}

/// `self_loading_dll`, whose BootApp first loads the library `loads`.
fn self_loading_dll_that_loads(dgroup: bool, loads: Option<&[u8]>) -> Vec<u8> {
    let mut b = ne::Builder::new("SELF", ne::LIBMODULE | ne::SELFLOAD | ne::PROTMODE);
    let kernel = b.import_module("KERNEL");
    b.segment(loader_segment(kernel, 1, loads));
    b.segment(ne::SegmentSpec {
        // VALUE: mov ax, 42; retf.
        data: vec![0xB8, 0x2A, 0x00, 0xCB],
        flags: if dgroup {
            ne::SEG_MOVEABLE | ne::SEG_DATA
        } else {
            CODE
        },
        alloc: 0x10,
        relocations: Vec::new(),
    });
    if dgroup {
        b.auto_data(2, 0, 0);
    }
    b.entry(
        1,
        ne::Entry::Code {
            segment: 2,
            offset: 0,
            flags: ne::ENTRY_EXPORTED,
            moveable: true,
        },
    );
    b.export("VALUE", 1, true);
    b.build()
}

/// The loader segment of a self-loading module whose KERNEL module
/// reference is `kernel`, with the loader's table at its start. BootApp
/// allocates the `segments` segments after it with the MyAlloc KERNEL
/// put in the table, each as big as its minimum allocation, and writes
/// their handles into the module database; LoadAppSeg reads a segment
/// from the file into its block through a data alias. BootApp first
/// calls LoadLibrary for `loads`, if it is given.
fn loader_segment(kernel: u16, segments: u8, loads: Option<&[u8]>) -> ne::SegmentSpec {
    let mut relocations = Vec::new();
    let mut code = vec![0u8; 0x28];
    code[..2].copy_from_slice(b"A0");
    let mut call = |code: &mut Vec<u8>, ordinal: u16| {
        relocations.push(ne::Relocation {
            source: ne::ADDR_FARPTR,
            additive: false,
            offset: code.len() as u16 + 1,
            target: ne::Target::Ordinal {
                module: kernel,
                ordinal,
            },
        });
        code.extend_from_slice(&[0x9A, 0xFF, 0xFF, 0x00, 0x00]);
    };
    let name = code.len() as u16;
    code.extend_from_slice(loads.unwrap_or_default());
    // BootApp(module, file).
    let boot = code.len() as u16;
    code.extend_from_slice(&[
        0x55, 0x8B, 0xEC, // push bp; mov bp, sp
        0x1E, 0x56, // push ds; push si
        0x8E, 0x5E, 0x08, // mov ds, [bp+8] (the module database)
        0x8B, 0x36, 0x22, 0x00, // mov si, [22h] (the segment table)
    ]);
    if loads.is_some() {
        code.extend_from_slice(&[0x0E, 0x68, name as u8, (name >> 8) as u8]); // push cs; push name
        call(&mut code, 95); // LoadLibrary
    }
    for _ in 0..segments {
        code.extend_from_slice(&[
            0x83, 0xC6, 0x0A, // add si, 10 (the next segment's entry)
            0xFF, 0x74, 0x04, // push word [si+4] (its flags)
            0xFF, 0x74, 0x06, // push word [si+6] (its size)
            0x6A, 0x00, // push 0
            0x2E, 0xFF, 0x1E, 0x10, 0x00, // call far [cs:10h] (MyAlloc)
            0x89, 0x54, 0x08, // mov [si+8], dx
            0x83, 0x4C, 0x04, 0x02, // or word [si+4], 2 (allocated)
        ]);
    }
    code.extend_from_slice(&[
        0x5E, 0x1F, 0x5D, // pop si; pop ds; pop bp
        0xCA, 0x04, 0x00, // retf 4
    ]);
    // LoadAppSeg(module, file, segment).
    let load = code.len() as u16;
    code.extend_from_slice(&[
        0x55, 0x8B, 0xEC, // push bp; mov bp, sp
        0x1E, 0x56, 0x57, // push ds; push si; push di
        0x8E, 0x5E, 0x0A, // mov ds, [bp+0Ah]
        0x8B, 0x36, 0x22, 0x00, // mov si, [22h]
        0x8B, 0x46, 0x06, // mov ax, [bp+6]
        0x48, // dec ax
        0xB9, 0x0A, 0x00, // mov cx, 10
        0xF7, 0xE1, // mul cx
        0x03, 0xF0, // add si, ax
        0x6A, 0x00, // push 0
    ]);
    call(&mut code, 175); // AllocSelector
    code.extend_from_slice(&[
        0xFF, 0x74, 0x08, // push word [si+8]
        0x50, // push ax
    ]);
    call(&mut code, 177); // PrestoChangoSelector: a data alias
    code.extend_from_slice(&[
        0x8B, 0xF8, // mov di, ax
        0x8B, 0x04, // mov ax, [si] (the sector)
        0x33, 0xD2, // xor dx, dx
        0x8B, 0x0E, 0x32, 0x00, // mov cx, [32h] (the alignment shift)
        0xE3, 0x06, // jcxz +6
        0xD1, 0xE0, 0xD1, 0xD2, 0xE2, 0xFA, // shl ax, 1; rcl dx, 1; loop
        0xFF, 0x76, 0x08, // push word [bp+8]
        0x52, 0x50, // push dx; push ax
        0x6A, 0x00, // push 0
    ]);
    call(&mut code, 84); // _llseek
    code.extend_from_slice(&[
        0xFF, 0x76, 0x08, // push word [bp+8]
        0x57, 0x6A, 0x00, // push di; push 0
        0xFF, 0x74, 0x02, // push word [si+2] (the length)
    ]);
    call(&mut code, 82); // _lread
    code.push(0x57); // push di
    call(&mut code, 176); // FreeSelector
    code.extend_from_slice(&[
        0x83, 0x4C, 0x04, 0x04, // or word [si+4], 4 (loaded)
        0x8B, 0x44, 0x08, // mov ax, [si+8]
        0x5F, 0x5E, 0x1F, 0x5D, // pop di; pop si; pop ds; pop bp
        0xCA, 0x06, 0x00, // retf 6
    ]);
    let internal = |offset: u16| ne::Target::Internal { segment: 1, offset };
    for (at, offset) in [(4, boot), (8, load)] {
        code[at..at + 2].copy_from_slice(&[0xFF, 0xFF]);
        relocations.push(ne::Relocation {
            source: ne::ADDR_FARPTR,
            additive: false,
            offset: at as u16,
            target: internal(offset),
        });
    }
    ne::SegmentSpec {
        data: code,
        flags: CODE,
        alloc: 0,
        relocations,
    }
}

#[test]
fn a_self_loading_dll_loads_its_segments_with_its_own_loader() {
    // LoadLibrary("SELF.DLL"), GetProcAddress(it, "VALUE"), and the call
    // of VALUE, whose 42 is the exit code. 1 if the library didn't load.
    let mut code = Code::new();
    let dll_name = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 95);
    code.emit(&[0x3D, 0x20, 0x00, 0x73, 0x06, 0xB0, 0x01]); // cmp ax, 32; jae; mov al, 1
    code.exit_al();
    code.emit(&[0x50]); // push ax
    let value_name = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 50);
    code.emit(&[0x52, 0x50, 0x8B, 0xEC, 0xFF, 0x5E, 0x00]); // push dx; push ax; call far [bp]
    code.exit_al();
    let at = code.here();
    code.patch(dll_name, at);
    code.emit(b"SELF.DLL\0");
    let at = code.here();
    code.patch(value_name, at);
    code.emit(b"VALUE\0");
    let (exit, log) = win16::run_with("self_loading_dll", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), self_loading_dll(false)).unwrap();
    });
    assert_eq!(exit, 42, "{log}");
    assert!(
        log.contains("The loader of SELF loaded its segments"),
        "{log}"
    );
}

#[test]
fn load_library_gives_the_data_segment_a_self_loading_dlls_loader_made() {
    // LoadLibrary("SELF.DLL") of a library whose automatic data segment
    // its loader allocates returns that segment's handle, the instance,
    // as Windows does: not the module's handle, which is all there is
    // before the loader runs. 0 if they differ, 2 if they are the same.
    let mut code = Code::new();
    let dll_name = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 95);
    code.emit(&[0x3D, 0x20, 0x00, 0x73, 0x06, 0xB0, 0x01]); // cmp ax, 32; jae; mov al, 1
    code.exit_al();
    code.emit(&[0x50]); // push ax
    let module_name = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 47); // GetModuleHandle
    code.emit(&[0x59, 0x3B, 0xC1, 0xB0, 0x02, 0x74, 0x02, 0xB0, 0x00]); // pop cx; cmp; je
    code.exit_al();
    let at = code.here();
    code.patch(dll_name, at);
    code.emit(b"SELF.DLL\0");
    let at = code.here();
    code.patch(module_name, at);
    code.emit(b"SELF\0");
    let (exit, log) = win16::run_with("self_loading_dgroup", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), self_loading_dll(true)).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
    assert!(
        log.contains("The loader of SELF loaded its segments"),
        "{log}"
    );
}

/// SELFPROG.EXE, a program that loads its own segments: segment 1 is the
/// loader (`loader_segment`), segment 2 its code and segment 3 its
/// automatic data segment, which has its stack at its end and 42 in its
/// first byte. The code checks that DS and SS are that segment, as
/// Windows starts a program, and ends with the byte as its exit code; 1
/// if DS isn't SS. It refers to the modules `imports` after KERNEL.
fn self_loading_program(imports: &[&str]) -> Vec<u8> {
    let mut b = ne::Builder::new("SELFPROG", ne::SELFLOAD | ne::PROTMODE | ne::MULTIPLEDATA);
    let kernel = b.import_module("KERNEL");
    for module in imports {
        b.import_module(module);
    }
    b.segment(loader_segment(kernel, 2, None));
    let code = b.segment(ne::SegmentSpec {
        data: vec![
            0x8C, 0xD8, // mov ax, ds
            0x8C, 0xD3, // mov bx, ss
            0x3B, 0xC3, // cmp ax, bx
            0x75, 0x07, // jne fail
            0xA0, 0x00, 0x00, // mov al, [0]
            0xB4, 0x4C, 0xCD, 0x21, // mov ah, 4Ch; int 21h
            0xB0, 0x01, // fail: mov al, 1
            0xB4, 0x4C, 0xCD, 0x21, // mov ah, 4Ch; int 21h
        ],
        flags: CODE,
        alloc: 0,
        relocations: Vec::new(),
    });
    let data = b.segment(ne::SegmentSpec {
        data: vec![0x2A],
        flags: ne::SEG_DATA | 0x0C00,
        alloc: 0x1000,
        relocations: Vec::new(),
    });
    b.auto_data(data, 0, 0x400);
    b.entry_point(code, 0);
    b.initial_stack(data, 0x1000);
    b.build()
}

#[test]
fn a_self_loading_program_starts_with_the_segments_its_loader_loaded() {
    // The program's loader loads its code and its automatic data
    // segment, and the program starts at its entry point with DS and SS
    // that segment: its first byte, 42, is the exit code.
    let (exit, log) = win16::run_with("self_loading_program", self_loading_program(&[]), |_, _| {});
    assert_eq!(exit, 42, "{log}");
    assert!(
        log.contains("The loader of SELFPROG loaded its segments"),
        "{log}"
    );
}

#[test]
fn a_self_loading_librarys_loader_runs_before_that_of_the_program_that_imports_it() {
    // A program's loader relocates its imports, so the library's
    // functions need addresses by then: Windows 98's GetProcAddress gives
    // BootApp one (fixtures/probe-win16-self-loading). The setup of
    // Monty Python's Complete Waste of Time is such a program.
    let exe = self_loading_program(&["SELF"]);
    let (exit, log) = win16::run_with("self_loading_import", exe, |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), self_loading_dll(false)).unwrap();
    });
    assert_eq!(exit, 42, "{log}");
    let library = log.find("The loader of SELF loaded its segments");
    let program = log.find("Calling the loader of SELFPROG");
    assert!(library.is_some() && library < program, "{log}");
}

#[test]
fn a_programs_import_from_a_self_loading_library_has_its_address() {
    // An ordinary program that calls SELF.DLL's VALUE, by ordinal, whose
    // 42 is the exit code: the library's loader allocates the segment
    // the import refers to after the program is loaded.
    let mut code = Code::new();
    code.call("SELF", 1).exit_al();
    let (exit, log) = win16::run_with("import_self_loading", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), self_loading_dll(false)).unwrap();
    });
    assert_eq!(exit, 42, "{log}");
}

/// M.DLL, an ordinary library whose CALL calls SELF.DLL's VALUE.
fn library_that_calls_self() -> Vec<u8> {
    let mut b = ne::Builder::new("M", ne::LIBMODULE | ne::PROTMODE);
    let library = b.import_module("SELF");
    b.segment(ne::SegmentSpec {
        // CALL: call far VALUE; retf.
        data: vec![0x9A, 0xFF, 0xFF, 0x00, 0x00, 0xCB],
        flags: CODE,
        alloc: 0,
        relocations: vec![ne::Relocation {
            source: ne::ADDR_FARPTR,
            additive: false,
            offset: 1,
            target: ne::Target::Ordinal {
                module: library,
                ordinal: 1,
            },
        }],
    });
    b.entry(
        1,
        ne::Entry::Code {
            segment: 1,
            offset: 0,
            flags: ne::ENTRY_EXPORTED,
            moveable: true,
        },
    );
    b.export("CALL", 1, true);
    b.build()
}

#[test]
fn an_import_from_a_library_whose_loader_runs_is_relocated_once() {
    // SELF.DLL's loader loads M.DLL, whose CALL calls SELF's VALUE. The
    // import has no address until the loader has ended. The program loads
    // both and calls CALL: VALUE's 42 is the exit code.
    let importer = library_that_calls_self();

    let mut code = Code::new();
    let self_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 95); // LoadLibrary
    let m_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 95);
    code.emit(&[0x50]); // push ax
    let call_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 50); // GetProcAddress
    code.emit(&[0x52, 0x50, 0x8B, 0xEC, 0xFF, 0x5E, 0x00]); // push dx; push ax; call far [bp]
    code.exit_al();
    for (at, text) in [
        (self_at, &b"SELF.DLL\0"[..]),
        (m_at, b"M.DLL\0"),
        (call_at, b"CALL\0"),
    ] {
        let here = code.here();
        code.emit(text);
        code.patch(at, here);
    }
    let (exit, log) = win16::run_with("self_loading_loads", program(&code, CODE), |_, dir| {
        let library = self_loading_dll_that_loads(false, Some(b"M.DLL\0"));
        std::fs::write(dir.join("SELF.DLL"), library).unwrap();
        std::fs::write(dir.join("M.DLL"), importer).unwrap();
    });
    assert_eq!(exit, 42, "{log}");
    let loaded = log.find("Loaded M (");
    let ended = log.find("The loader of SELF loaded its segments");
    assert!(loaded.is_some() && loaded < ended, "{log}");
}

#[test]
fn a_library_whose_boot_app_gives_0_fails_load_library_and_its_importers_start() {
    // As on Windows 98 (fixtures/probe-win16-self-loading): LoadLibrary
    // gives 0, and WinExec of a program that imports from the library
    // (SELFOE.EXE there) gives 8. The exit code is the sum of both.
    let mut code = Code::new();
    let dll_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 95); // LoadLibrary
    code.emit(&[0x8B, 0xF0]); // mov si, ax
    let child_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", 166); // WinExec
    code.emit(&[0x03, 0xC6]).exit_al(); // add ax, si
    for (at, text) in [(dll_at, &b"SELF.DLL\0"[..]), (child_at, b"C:\\CHILD.EXE\0")] {
        let here = code.here();
        code.emit(text);
        code.patch(at, here);
    }
    let mut child = Code::new();
    child.call("SELF", 1).exit_al();
    let child = win16::program_named("CHILD", &child, CODE);
    let (exit, log) = win16::run_with("self_loading_boot_0", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), failing_self_loading_dll(0)).unwrap();
        std::fs::write(dir.join("CHILD.EXE"), child).unwrap();
    });
    assert_eq!(exit, 8, "{log}");
    assert!(!log.contains(" of CHILD starts at "), "{log}");
}

#[test]
fn load_library_gives_1_when_the_librarys_boot_app_does() {
    // As on Windows 98 (fixtures/probe-win16-self-loading): WinExec of a
    // program that imports from the library gives 1 and the library
    // stays, and LoadLibrary of it gives 1 where it isn't loaded yet.
    let mut code = Code::new();
    let dll_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 95).exit_al(); // LoadLibrary
    let here = code.here();
    code.emit(b"SELF.DLL\0");
    code.patch(dll_at, here);
    let (exit, log) = win16::run_with("self_loading_boot_1", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), failing_self_loading_dll(1)).unwrap();
    });
    assert_eq!(exit, 1, "{log}");

    let mut code = Code::new();
    let child_at = code.here() + 2;
    code.push_far(0).push(1).call("KERNEL", 166); // WinExec
    code.emit(&[0x8B, 0xF0]); // mov si, ax
    let name_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 47); // GetModuleHandle
    code.emit(&[
        0xF7, 0xD8, // neg ax
        0x1B, 0xC0, // sbb ax, ax
        0x24, 0x20, // and al, 20h
        0x03, 0xC6, // add ax, si
    ])
    .exit_al();
    for (at, text) in [(child_at, &b"C:\\CHILD.EXE\0"[..]), (name_at, b"SELF\0")] {
        let here = code.here();
        code.emit(text);
        code.patch(at, here);
    }
    let mut child = Code::new();
    child.call("SELF", 1).exit_al();
    let child = win16::program_named("CHILD", &child, CODE);
    let (exit, log) = win16::run_with("self_loading_exec_1", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), failing_self_loading_dll(1)).unwrap();
        std::fs::write(dir.join("CHILD.EXE"), child).unwrap();
    });
    assert_eq!(exit, 0x21, "{log}");
    assert!(!log.contains(" of CHILD starts at "), "{log}");
}

#[test]
fn load_library_fails_when_the_library_it_imports_from_does() {
    // As on Windows 98 (fixtures/probe-win16-self-loading, SELFDE.DLL).
    let mut code = Code::new();
    let dll_at = code.here() + 2;
    code.push_far(0).call("KERNEL", 95).exit_al(); // LoadLibrary
    let here = code.here();
    code.emit(b"M.DLL\0");
    code.patch(dll_at, here);
    let importer = library_that_calls_self();
    let (exit, log) = win16::run_with("self_loading_dll_0", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), failing_self_loading_dll(0)).unwrap();
        std::fs::write(dir.join("M.DLL"), importer).unwrap();
    });
    assert_eq!(exit, 0, "{log}");
    assert!(log.contains("BootApp returned 0000"), "{log}");
}

#[test]
fn a_self_loading_librarys_segments_outlive_the_task_that_started_its_importer() {
    // The program starts CHILD.EXE, which imports SELF.DLL's VALUE, and
    // ends. The library's loader ran in the program's task, but Windows
    // 98 gives the blocks it allocated to the new task, as it gives it a
    // self-loading program's (fixtures/probe-win16-self-loading). The
    // child yields until the program has ended, then calls VALUE.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", 166) // WinExec
        .emit(&[0xB0, 0x10]) // mov al,10h
        .exit_al();
    let path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    code.patch(path_at, path);

    let mut child = Code::new();
    for _ in 0..8 {
        child.call("KERNEL", 29); // Yield
    }
    child.call("SELF", 1).exit_al();
    let child = win16::program_named("CHILD", &child, CODE);
    let (exit, log) = win16::run_with("self_loading_owner", program(&code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), self_loading_dll(false)).unwrap();
        std::fs::write(dir.join("CHILD.EXE"), child).unwrap();
    });
    // The child ends last, with VALUE's 42.
    assert_eq!(exit, 42, "{log}");
    let started = log.find(" ended with exit code 10");
    let called = log.find(" ended with exit code 2A");
    assert!(started.is_some() && started < called, "{log}");
}

#[test]
fn win_exec_runs_a_self_loading_programs_loader_before_it_returns_the_instance() {
    // WinExec("C:\SELFPROG.EXE") from a task: the program's loader runs
    // in the calling task, as Windows 98 runs BootApp inside LoadModule,
    // and its BootApp's answer, the handle of the automatic data segment
    // it allocated last, is 32 or more. The task is made after it, and
    // WinExec gives its instance: the program ends with 10h for one,
    // else with WinExec's error. SELFPROG ends with 42.
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1) // SW_SHOWNORMAL
        .call("KERNEL", 166) // WinExec
        .emit(&[
            0x3D, 0x20, 0x00, // cmp ax,20h
            0x72, 0x02, // jb over the next
            0xB0, 0x10, // mov al,10h
        ])
        .exit_al();
    let path = code.here();
    code.emit(b"C:\\SELFPROG.EXE\0");
    code.patch(path_at, path);
    let (exit, log) = win16::run_with("self_loading_exec", program(&code, CODE), |_, base| {
        std::fs::write(base.join("SELFPROG.EXE"), self_loading_program(&[])).unwrap();
    });
    assert_eq!(exit, 0x10, "{log}");
    let booted = log.find("The loader of SELFPROG loaded its segments");
    let made = log.find(" of SELFPROG starts at ");
    assert!(booted.is_some() && booted < made, "{log}");
    assert!(log.contains(" ended with exit code 2A"), "{log}");
}

#[test]
fn entry_addr_proc_gives_a_stub_for_a_system_function_the_built_in_module_lacks() {
    // EntryAddrProc(USER, 275), an ordinal Windows 98's USER has
    // (GetProcAddress gives an address for it in
    // fixtures/probe-win16-self-loading) and the built-in one lacks,
    // gives the stub a relocation to it gets, not 0: GeoSafari History's
    // loader fails to load a segment that imports a function
    // EntryAddrProc gives 0 for. 0 for a stub, 1 for 0. The test rests
    // on the built-in USER lacking #275: one that adds it moves the test
    // to another ordinal Windows' USER has and the built-in one lacks.
    let mut code = Code::new();
    let user = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 47); // GetModuleHandle
    code.emit(&[0x50]).push(275); // push ax; push 275
    code.call("KERNEL", 667); // EntryAddrProc
    // or dx, dx; mov al, 1; je; mov al, 0
    code.emit(&[0x0B, 0xD2, 0xB0, 0x01, 0x74, 0x02, 0xB0, 0x00]);
    code.exit_al();
    let at = code.here();
    code.patch(user, at);
    code.emit(b"USER\0");
    let (exit, log) = win16::run("entry_addr_proc_missing", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
    assert!(
        log.contains("An import of USER.#275 the module doesn't have"),
        "{log}"
    );
}

/// EntryAddrProc leaves AX OR DX in CX, as on Windows 98 SE
/// (fixtures/probe-win16-loader-registers): the loader of a program that
/// Blinker compressed takes 0 there for a missing function, whatever AX
/// and DX are. ZF is set only without an address. The exit code has bit 0
/// for a wrong CX or ZF with an address, and bit 1 for a clear ZF or
/// anything but 0 in AX, DX and CX without one.
#[test]
fn entry_addr_proc_tells_in_cx_whether_it_has_an_address() {
    let mut code = Code::new();
    let user = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 47); // GetModuleHandle
    code.emit(&[0x8B, 0xF0, 0x56]).push(1); // mov si, ax; push si; push 1
    code.emit(&[0xB9, 0x00, 0x00]); // mov cx, 0
    code.call("KERNEL", 667); // EntryAddrProc(USER, 1)
    code.emit(&[
        0x75, 0x02, // jnz +2
        0x33, 0xC9, // xor cx, cx
        0x0B, 0xC2, // or ax, dx
        0x33, 0xC1, // xor ax, cx
        0xE3, 0x02, // jcxz +2
        0xEB, 0x03, // jmp +3
        0xB8, 0x01, 0x00, // mov ax, 1: no address
        0xF7, 0xD8, // neg ax: CF for a CX other than AX OR DX
        0x1B, 0xC0, // sbb ax, ax
        0x25, 0x01, 0x00, // and ax, 1
        0x50, // push ax
        0x56, // push si
    ]);
    code.push(0).emit(&[0xB9, 0x34, 0x12]); // push 0; mov cx, 1234h
    code.call("KERNEL", 667); // EntryAddrProc(USER, 0)
    code.emit(&[
        0x74, 0x02, // jz +2
        0xB1, 0x01, // mov cl, 1
        0x0B, 0xC2, // or ax, dx
        0x0B, 0xC1, // or ax, cx
        0xF7, 0xD8, // neg ax: CF for anything but 0
        0x1B, 0xC0, // sbb ax, ax
        0x25, 0x02, 0x00, // and ax, 2
        0x59, // pop cx
        0x0B, 0xC1, // or ax, cx
    ]);
    code.exit_al();
    let at = code.here();
    code.patch(user, at);
    code.emit(b"USER\0");
    let (exit, log) = win16::run("entry_addr_proc_cx", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

/// A program whose data, stack and heap don't fit into a segment, the
/// stack being at least 5 KB: WinExec gives 8, out of memory, as on
/// Windows 98 SE (fixtures/probe-win16-self-loading, SELFN3 to SELFND),
/// though the header's stack would fit. A minimum allocation of 0 starts.
#[test]
fn a_program_without_room_for_5_kb_of_stack_does_not_start() {
    for (alloc, heap, starts) in [
        (0xEF10u32, 0x400, false),
        (0xE000, 0x1000, false),
        (0xE800, 0x400, false),
        (0xEC00, 0, false),
        (0xE7FE, 0x400, false),
        (0xE7F0, 0x400, true),
        (0x1_0000, 0, true), // 0 in the header
    ] {
        let mut b = ne::Builder::new("BIG", ne::PROTMODE | ne::MULTIPLEDATA);
        let code = b.segment(ne::SegmentSpec {
            data: vec![0xB8, 0x00, 0x4C, 0xCD, 0x21], // mov ax, 4C00h; int 21h
            flags: CODE,
            alloc: 0,
            relocations: Vec::new(),
        });
        let data = b.segment(ne::SegmentSpec {
            data: vec![0],
            flags: ne::SEG_DATA,
            alloc,
            relocations: Vec::new(),
        });
        b.auto_data(data, heap, 0x800);
        b.entry_point(code, 0);
        b.initial_stack(data, 0);
        let big = b.build();

        let mut code = Code::new();
        let name = code.here() + 2;
        code.push_far(0).push(1);
        code.call("KERNEL", 166); // WinExec
        code.emit(&[
            0x3D, 0x20, 0x00, // cmp ax, 32
            0x72, 0x02, // jb +2
            0xB0, 0x20, // mov al, 32
        ]);
        code.exit_al();
        let at = code.here();
        code.patch(name, at);
        code.emit(b"BIG.EXE\0");
        let (exit, log) = win16::run_with("no_room_for_stack", program(&code, CODE), |_, dir| {
            std::fs::write(dir.join("BIG.EXE"), &big).unwrap();
        });
        assert_eq!(exit, if starts { 32 } else { 8 }, "{alloc:04X} {heap:04X}\n{log}");
    }
}

/// call far [es:24h] with ES from SI: FarSetOwner from a loader's table.
const CALL_SET_OWNER: &[u8] = &[0x8E, 0xC6, 0x26, 0xFF, 0x1E, 0x24, 0x00];

/// Load SELF.DLL and put the selector of its loader's segment into SI,
/// where KERNEL has written the functions for loaders. Gives what writes
/// the names it uses, for after the code.
fn loader_table_in_si(code: &mut Code) -> impl FnOnce(&mut Code) + use<> {
    let file = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 95); // LoadLibrary
    let module = code.here() + 2;
    code.push_far(0);
    code.call("KERNEL", 47); // GetModuleHandle
    code.emit(&[
        0x8E, 0xC0, // mov es, ax
        0x26, 0x8B, 0x1E, 0x22, 0x00, // mov bx, es:[22h]: the segment table
        0x26, 0x8B, 0x77, 0x08, // mov si, es:[bx+8]: segment 1's handle
        0x83, 0xCE, 0x01, // or si, 1
    ]);
    move |code| {
        for (at, name) in [(file, "SELF.DLL\0"), (module, "SELF\0")] {
            let here = code.here();
            code.patch(at, here);
            code.emit(name.as_bytes());
        }
    }
}

/// Run `code` with SELF.DLL beside it.
fn run_with_self_dll(name: &str, code: &Code) -> (u8, String) {
    win16::run_with(name, program(code, CODE), |_, dir| {
        std::fs::write(dir.join("SELF.DLL"), self_loading_dll(false)).unwrap();
    })
}

/// MyAlloc gives a moveable block's selector in AX and its handle in DX
/// and CX, and FarSetOwner the handle in AX and the selector in DX, as on
/// Windows 98 SE (fixtures/probe-win16-loader-registers). The exit code
/// has bit 0 for wrong registers after MyAlloc and bit 1 after
/// FarSetOwner.
#[test]
fn my_alloc_and_far_set_owner_give_the_selector_and_the_handle() {
    let mut code = Code::new();
    let names = loader_table_in_si(&mut code);
    code.push(0x1D50).push(0x120).push(0);
    code.emit(&[0xB9, 0x00, 0x00]); // mov cx, 0
    code.call("KERNEL", 668); // MyAlloc
    code.emit(&[
        0x8B, 0xFA, // mov di, dx
        0x8B, 0xDA, // mov bx, dx
        0x83, 0xCB, 0x01, // or bx, 1
        0x33, 0xC3, // xor ax, bx: 0 for the selector
        0x33, 0xCA, // xor cx, dx: 0 for the handle
        0x0B, 0xC1, // or ax, cx
        0xF7, 0xD8, // neg ax: CF for a wrong register
        0x1B, 0xC0, // sbb ax, ax
        0x25, 0x01, 0x00, // and ax, 1
        0x50, // push ax
        0x57, 0x57, // push di; push di
    ]);
    code.emit(CALL_SET_OWNER); // FarSetOwner(the block, its handle)
    code.emit(&[
        0x33, 0xC7, // xor ax, di: 0 for the handle
        0x83, 0xCF, 0x01, // or di, 1
        0x33, 0xD7, // xor dx, di: 0 for the selector
        0x0B, 0xC2, // or ax, dx
        0xF7, 0xD8, // neg ax: CF for a wrong register
        0x1B, 0xC0, // sbb ax, ax
        0x25, 0x02, 0x00, // and ax, 2
        0x59, // pop cx
        0x0B, 0xC1, // or ax, cx
    ]);
    code.exit_al();
    names(&mut code);
    let (exit, log) = run_with_self_dll("my_alloc_registers", &code);
    assert_eq!(exit, 0, "{log}");
}

/// MyAlloc and FarSetOwner for the blocks whose handle and selector don't
/// differ in bit 0, as on Windows 98 SE
/// (fixtures/probe-win16-loader-registers): a fixed block, an empty fixed
/// one, one there is no memory for, and an empty moveable one, whose
/// flags CX has. The exit code is the number of the first check that
/// fails.
#[test]
fn my_alloc_and_far_set_owner_of_fixed_and_empty_blocks() {
    const JE: u8 = 0x74;
    const JNE: u8 = 0x75;
    // Over "mov al, n; mov ah, 4Ch; int 21h" when the jump is taken.
    fn check(code: &mut Code, jump: u8, n: u8) {
        code.emit(&[jump, 0x06, 0xB0, n, 0xB4, 0x4C, 0xCD, 0x21]);
    }
    fn my_alloc(code: &mut Code, flags: u16, size: u16, shift: u16) {
        code.push(flags).push(size).push(shift);
        code.emit(&[0xB9, 0x34, 0x12]); // mov cx, 1234h
        code.call("KERNEL", 668);
    }
    let mut code = Code::new();
    let names = loader_table_in_si(&mut code);
    my_alloc(&mut code, 0x0C40, 0x120, 0);
    code.emit(&[0x3B, 0xC2]); // cmp ax, dx
    check(&mut code, JE, 1);
    code.emit(&[0x3B, 0xC1]); // cmp ax, cx
    check(&mut code, JE, 2);
    code.emit(&[0x0B, 0xC0]); // or ax, ax
    check(&mut code, JNE, 3);
    for (n, flags, size, shift) in [(4, 0x0C40, 0, 0), (5, 0x0D50, 0xFFFF, 15)] {
        my_alloc(&mut code, flags, size, shift);
        code.emit(&[0x0B, 0xC2, 0x0B, 0xC1]); // or ax, dx; or ax, cx
        check(&mut code, JE, n);
    }
    my_alloc(&mut code, 0x1D50, 0, 0);
    code.emit(&[0x0B, 0xC0]); // or ax, ax
    check(&mut code, JE, 6);
    code.emit(&[0x0B, 0xD2]); // or dx, dx
    check(&mut code, JNE, 7);
    code.emit(&[0x83, 0xF9, 0x49]); // cmp cx, 49h
    check(&mut code, JE, 10);
    code.emit(&[0x8B, 0xFA, 0x57, 0x57]); // mov di, dx; push di; push di
    code.emit(CALL_SET_OWNER); // FarSetOwner(the block, its handle)
    code.emit(&[0x3B, 0xC7]); // cmp ax, di
    check(&mut code, JE, 8);
    code.emit(&[0x0B, 0xD2]); // or dx, dx
    check(&mut code, JE, 9);
    // KERNEL's own FarSetOwner leaves the registers.
    code.emit(&[0x57, 0x57]); // push di; push di
    code.emit(&[0xB8, 0x78, 0x56, 0xBA, 0x78, 0x56]); // mov ax, 5678h; mov dx, 5678h
    code.call("KERNEL", 403);
    code.emit(&[0x3D, 0x78, 0x56]); // cmp ax, 5678h
    check(&mut code, JE, 11);
    code.emit(&[0x3B, 0xC2]); // cmp ax, dx
    check(&mut code, JE, 12);
    code.emit(&[0xB0, 0x00]).exit_al(); // mov al, 0
    names(&mut code);
    let (exit, log) = run_with_self_dll("my_alloc_fixed_and_empty", &code);
    assert_eq!(exit, 0, "{log}");
}

/// The handle of module T the loader logged, and how many selectors the
/// Win16 process reserved for a link to another machine (0 for none).
fn t_handle_and_reserved(log: &str) -> (u16, u16) {
    let handle = log
        .lines()
        .find_map(|l| l.split("[W16] Loaded T (").nth(1))
        .and_then(|rest| rest.rsplit("module ").next())
        .and_then(|h| u16::from_str_radix(h.trim(), 16).ok())
        .unwrap_or_else(|| panic!("T's load isn't logged:\n{log}"));
    let reserved = log
        .lines()
        .find_map(|l| l.split("[W16] Linked to another machine: ").nth(1))
        .and_then(|rest| rest.split(' ').next())
        .map_or(0, |n| n.parse().unwrap());
    (handle, reserved)
}

#[test]
fn two_linked_machines_give_a_program_different_selectors() {
    // Two machines on a null modem cable through a LAN room, one hosting
    // it and one joining, neither in the room yet, run the same program:
    // each gives it its selectors from further on, by an amount of its
    // own (`Net::link_end` and `ldt::reserved_for` test that the two
    // ends' amounts differ), as two real PCs' differ, since Metal Marines
    // tells its own message from the other side's by a far pointer in it
    // (#661). A machine with no link lays them out as before.
    use rust_dos::serial::PortType;
    let code = {
        let mut code = Code::new();
        code.emit(&[0xB0, 0x00]).exit_al(); // mov al,0
        code
    };
    let run_linked = |test: &str, link: Option<fn(&mut rust_dos::net::NetSettings)>| {
        let (exit, log) = win16::run_with(test, program(&code, CODE), |cpu, _| {
            if let Some(link) = link {
                cpu.bus.net.serial.settings.ports[0] = PortType::NullModem;
                link(&mut cpu.bus.net.settings);
            }
        });
        assert_eq!(exit, 0, "{log}");
        t_handle_and_reserved(&log)
    };
    let alone = run_linked("link_none", None);
    let host = run_linked("link_host", Some(|net| net.lan_host = Some(23661)));
    let join = run_linked(
        "link_join",
        Some(|net| net.lan = Some("127.0.0.1:23661".into())),
    );
    assert_eq!(alone.1, 0, "a machine with no link reserves none");
    for (linked, reserved) in [host, join] {
        assert!((256..320).contains(&reserved), "{reserved}");
        assert_eq!(linked, alone.0 + 8 * reserved, "{alone:?} {linked:X}");
    }
}

/// Selector 0040h is in the GDT, as on Windows 98 SE: a data segment at
/// level 3 over the BIOS data area, linear 400h, with a limit of 2FFh
/// (fixtures/probe-win16-selector-0040). The Magic School Bus Explores
/// the Human Body's setup loads 40h into ES itself to change the
/// equipment bits around an INT 10h mode set. The exit code has bit 0
/// for LSL's limit of 2FFh, bit 1 for LAR's access byte F3h, bit 2 for
/// the equipment word read through it matching the one read through
/// DPMI's selector of segment 0040h, and bit 3 for ES still holding
/// 0040h after the INT 31h, as the setup's ES does across its INT 10h.
#[test]
fn selector_0040h_is_the_bios_data_area() {
    let mut code = Code::new();
    code.emit(&[
        0xB8, 0x40, 0x00, // mov ax,0040h
        0x8E, 0xC0, // mov es,ax
        0x32, 0xDB, // xor bl,bl
        0x0F, 0x03, 0xC8, // lsl cx,ax
        0x81, 0xF9, 0xFF, 0x02, // cmp cx,02FFh
        0x75, 0x03, // jne over the next
        0x80, 0xCB, 0x01, // or bl,1
        0x0F, 0x02, 0xD0, // lar dx,ax
        0x80, 0xFE, 0xF3, // cmp dh,0F3h
        0x75, 0x03, // jne over the next
        0x80, 0xCB, 0x02, // or bl,2
        0x26, 0x8B, 0x36, 0x10, 0x00, // mov si,es:[10h]
        0x53, // push bx
        0xB8, 0x02, 0x00, // mov ax,0002h: segment to descriptor
        0xBB, 0x40, 0x00, // mov bx,0040h
        0xCD, 0x31, // int 31h
        0x5B, // pop bx
        0x26, 0x8B, 0x3E, 0x10, 0x00, // mov di,es:[10h]
        0x3B, 0xFE, // cmp di,si
        0x75, 0x03, // jne over the next
        0x80, 0xCB, 0x08, // or bl,8
        0x8E, 0xC0, // mov es,ax
        0x26, 0x3B, 0x36, 0x10, 0x00, // cmp si,es:[10h]
        0x75, 0x03, // jne over the next
        0x80, 0xCB, 0x04, // or bl,4
        0x8A, 0xC3, // mov al,bl
    ])
    .exit_al();
    let (exit, log) = run("selector_0040", program(&code, CODE));
    assert_eq!(exit, 15, "{log}");
}

/// KERNEL's GetSelectorLimit gives selector 0040h's limit, 2FFh, and
/// GetSelectorBase gives 0 for it, as on Windows 98 SE
/// (fixtures/probe-win16-selector-0040). The exit code has bit 0 for a
/// wrong limit and bit 1 for a base other than 0.
#[test]
fn selector_0040h_has_its_limit_and_no_base_in_kernel() {
    let mut code = Code::new();
    code.push(0x40).call("KERNEL", 188); // GetSelectorLimit
    code.emit(&[
        0x2D, 0xFF, 0x02, // sub ax,02FFh
        0x0B, 0xC2, // or ax,dx
        0xF7, 0xD8, // neg ax: CF for a wrong limit
        0x1B, 0xC0, // sbb ax,ax
        0x25, 0x01, 0x00, // and ax,1
        0x50, // push ax
    ]);
    code.push(0x40).call("KERNEL", 186); // GetSelectorBase
    code.emit(&[
        0x0B, 0xC2, // or ax,dx
        0xF7, 0xD8, // neg ax: CF for a base other than 0
        0x1B, 0xC0, // sbb ax,ax
        0x25, 0x02, 0x00, // and ax,2
        0x59, // pop cx
        0x0B, 0xC1, // or ax,cx
    ])
    .exit_al();
    let (exit, log) = run("selector_0040_kernel", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

/// A program that sets VGA mode 13h itself between INT 2Fh AX=4001h
/// and AX=4002h, as The Magic School Bus Explores the Human Body's setup
/// does around its animation test, gets the desktop back in its own mode
/// at 4002h, and 4001h and 4002h leave AX as it was, as on Windows 98 SE
/// (fixtures/probe-win16-display-switch). The exit code has bit 0 if
/// 4001h changed AX and bit 1 if 4002h did.
#[test]
fn the_foreground_switch_gives_the_desktop_back() {
    // A shown window first, which puts the desktop on the screen.
    const CREATE_WINDOW: u16 = 41;
    const POPUP_VISIBLE: u32 = 0x9000_0000;
    let mut code = Code::new();
    let class_at = code.here() + 2;
    code.push_far(0);
    let title_at = code.here() + 2;
    code.push_far(0)
        .push((POPUP_VISIBLE >> 16) as u16)
        .push(POPUP_VISIBLE as u16)
        .push(0)
        .push(0)
        .push(100)
        .push(50)
        .push(0) // no parent
        .push(0) // no menu
        .push(0) // instance
        .push(0)
        .push(0) // no parameter
        .call("USER", CREATE_WINDOW);
    code.emit(&[
        0x32, 0xDB, // xor bl,bl
        0xB8, 0x01, 0x40, // mov ax,4001h
        0xCD, 0x2F, // int 2Fh
        0x3D, 0x01, 0x40, // cmp ax,4001h
        0x74, 0x03, // je over the next
        0x80, 0xCB, 0x01, // or bl,1
        0x53, // push bx
        0xB8, 0x13, 0x00, // mov ax,0013h
        0xCD, 0x10, // int 10h
        0xB8, 0x02, 0x40, // mov ax,4002h
        0xCD, 0x2F, // int 2Fh
        0x5B, // pop bx
        0x3D, 0x02, 0x40, // cmp ax,4002h
        0x74, 0x03, // je over the next
        0x80, 0xCB, 0x02, // or bl,2
        0x8A, 0xC3, // mov al,bl
    ])
    .exit_al();
    let class = code.here();
    code.emit(b"BUTTON\0");
    let title = code.here();
    code.emit(b"\0");
    code.patch(class_at, class);
    code.patch(title_at, title);
    let (exit, log) = run("display_switch", program(&code, CODE));
    // The desktop's mode comes back after the program's mode 13h.
    let vga = log.find("(320x200)").expect("mode 13h set");
    assert!(log[vga..].contains("[BIOS] Switch to VESA"), "{log}");
    assert_eq!(exit, 0, "{log}");
}

/// A task sets DAC registers 1 to 4 with INT 10h AX=1012h from a buffer
/// on its stack, which it addresses as SS:SP in ES:DX, as The Magic
/// School Bus Explores the Human Body sets the colours of its full-screen
/// animations, and reads them back with AX=1017h into another buffer on
/// the stack. Windows 98 SE copies both buffers through its own below
/// 1 MB, and gives DX back (fixtures/probe-win16-int10-buffers). Exit
/// code 1 if the colours came back.
#[test]
fn int_10h_sets_and_reads_the_dac_through_a_tasks_buffer() {
    let mut code = Code::new();
    // The twelve bytes 10h, 14h, ... 3Ch, pushed from the last word.
    for word in [0x3C38u16, 0x3430, 0x2C28, 0x2420, 0x1C18, 0x1410] {
        code.push(word);
    }
    code.emit(&[
        0x8B, 0xD4, // mov dx,sp
        0x16, 0x07, // push ss / pop es
        0xB8, 0x12, 0x10, // mov ax,1012h
        0xBB, 0x01, 0x00, // mov bx,1
        0xB9, 0x04, 0x00, // mov cx,4
        0xCD, 0x10, // int 10h
        0x83, 0xEC, 0x0C, // sub sp,12
        0x8B, 0xD4, // mov dx,sp
        0xB8, 0x17, 0x10, // mov ax,1017h
        0xBB, 0x01, 0x00, // mov bx,1
        0xB9, 0x04, 0x00, // mov cx,4
        0xCD, 0x10, // int 10h
        0x32, 0xC0, // xor al,al
        0x3B, 0xD4, // cmp dx,sp
        0x75, 0x13, // jne done
        0x8B, 0xF4, // mov si,sp
        0x8B, 0xFE, // mov di,si
        0x83, 0xC7, 0x0C, // add di,12
        0x16, 0x1F, // push ss / pop ds
        0xB9, 0x06, 0x00, // mov cx,6
        0xFC, // cld
        0xF3, 0xA7, // repe cmpsw
        0x75, 0x02, // jne done
        0xB0, 0x01, // mov al,1
        // done:
        0x83, 0xC4, 0x18, // add sp,24
    ])
    .exit_al();
    let (exit, log) = run("int10_dac", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// INT 10h AX=1130h gives a task the offset of a font in BP and leaves
/// ES as it was, as Windows 98 SE does (fixtures/probe-win16-int10-buffers):
/// exit code 1 if ES, null before the call, is still null and BP changed.
#[test]
fn int_10h_gives_a_fonts_offset_and_keeps_es() {
    let mut code = Code::new();
    code.emit(&[
        0x6A, 0x00, // push 0
        0x07, // pop es
        0xBD, 0x34, 0x12, // mov bp,1234h
        0xB8, 0x30, 0x11, // mov ax,1130h
        0xB7, 0x06, // mov bh,6
        0xCD, 0x10, // int 10h
        0x32, 0xD2, // xor dl,dl
        0x8C, 0xC0, // mov ax,es
        0x0B, 0xC0, // or ax,ax
        0x75, 0x08, // jnz done
        0x81, 0xFD, 0x34, 0x12, // cmp bp,1234h
        0x74, 0x02, // je done
        0xB2, 0x01, // mov dl,1
        // done:
        0x8A, 0xC2, // mov al,dl
    ])
    .exit_al();
    let (exit, log) = run("int10_font", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn global_alloc_gives_the_block_global_compact_reports() {
    // GlobalAlloc(GMEM_MOVEABLE, GlobalCompact(0)): Windows 98 SE gives
    // it, 16 MB less 64 KB (fixtures/probe-win16-memmaninfo). Ends with
    // 1 if it did.
    let mut code = Code::new();
    code.push(0).push(0).call("KERNEL", GLOBAL_COMPACT);
    code.push(2).emit(&[0x52, 0x50]); // GMEM_MOVEABLE, then the size
    code.call("KERNEL", GLOBAL_ALLOC).emit(&[
        0x85, 0xC0, // test ax,ax
        0xB0, 0x00, // mov al,0
        0x74, 0x02, // jz over the next
        0xB0, 0x01, // mov al,1
    ]);
    code.exit_al();
    let (exit, log) = win16::run_in_memory("global_compact_alloc", program(&code, CODE), 64);
    assert_eq!(exit, 1, "{log}");
}
