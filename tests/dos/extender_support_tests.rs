//! What DOS extenders need from DOS and the BIOS before they switch to
//! protected mode: the program loader, the environment with the program's
//! path, command tails, the XMS driver, and the DOS calls their runtimes
//! make.

use iced_x86::Register;
use rust_dos::command::CommandDispatcher;
use rust_dos::cpu::{Cpu, CpuFlags};
use rust_dos::exec::{self, ExecHook, StopReason};
use rust_dos::interrupts::int21;
use rust_dos::xms;
use std::fs;
use std::path::PathBuf;

/// Fresh directory with the given files under target/.
fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let base = PathBuf::from("target/test_extender").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    base
}

/// An MZ program whose load module is `code`, followed by `overlay` bytes
/// the header's count of bytes leaves out (as a bound DOS extender's
/// protected-mode image is). DOS still loads those up to the end of the
/// last 512-byte page (`page_rest`).
fn mz(code: &[u8], overlay: &[u8]) -> Vec<u8> {
    let mut exe = vec![0u8; 0x20];
    let module = 0x20 + code.len();
    exe[0..2].copy_from_slice(b"MZ");
    exe[2..4].copy_from_slice(&((module % 512) as u16).to_le_bytes());
    exe[4..6].copy_from_slice(&(module.div_ceil(512) as u16).to_le_bytes());
    exe[8..10].copy_from_slice(&2u16.to_le_bytes()); // header paragraphs
    exe[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes()); // max alloc
    exe[14..16].copy_from_slice(&0x0010u16.to_le_bytes()); // SS
    exe[16..18].copy_from_slice(&0x0100u16.to_le_bytes()); // SP
    exe[24..26].copy_from_slice(&0x1Cu16.to_le_bytes()); // relocation table
    exe.extend_from_slice(code);
    exe.extend_from_slice(overlay);
    exe
}

fn psp_word(cpu: &Cpu, offset: usize) -> u16 {
    cpu.bus.read_16(cpu.current_psp as usize * 16 + offset)
}

/// The environment strings and the program path after them.
fn environment(cpu: &Cpu, env_seg: u16) -> (Vec<String>, String) {
    let mut at = env_seg as usize * 16;
    let read_z = |at: &mut usize| {
        let mut s = String::new();
        loop {
            let b = cpu.bus.read_8(*at);
            *at += 1;
            if b == 0 {
                return s;
            }
            s.push(b as char);
        }
    };
    let mut vars = Vec::new();
    loop {
        let var = read_z(&mut at);
        if var.is_empty() {
            break;
        }
        vars.push(var);
    }
    assert_eq!(cpu.bus.read_16(at), 1, "one string after the environment");
    at += 2;
    (vars, read_z(&mut at))
}

/// The bytes from the end of a load module of `code` to the end of its
/// last 512-byte page: in the file past the header's count of the last
/// page's bytes, and loaded with the module, as DOS loads whole pages.
fn page_rest(code: &[u8]) -> Vec<u8> {
    vec![0xBB; (512 - (0x20 + code.len()) % 512) % 512]
}

#[test]
fn exe_loader_copies_the_load_modules_pages_only() {
    // B4 4C CD 21 -> MOV AH, 4Ch ; INT 21h, padded to a paragraph
    let mut code = vec![0xB4, 0x4C, 0xCD, 0x21];
    code.resize(16, 0x90);
    let rest = page_rest(&code);
    let file = [rest.as_slice(), &[0xAA; 256]].concat();
    let dir = scratch("load_module", &[("PROG.EXE", &mz(&code, &file))]);
    let mut cpu = Cpu::new(dir);
    assert!(cpu.load_executable("PROG.EXE", None));

    let image = (cpu.current_psp as usize + 0x10) * 16;
    assert_eq!(cpu.bus.read_8(image), 0xB4);
    let end = 16 + rest.len();
    assert!(
        (16..end).all(|i| cpu.bus.read_8(image + i) == 0xBB),
        "the last page is loaded whole, past its count of bytes (#2858)"
    );
    assert!(
        (end..end + 256).all(|i| cpu.bus.read_8(image + i) != 0xAA),
        "the data after the load module's pages stays in the file"
    );
}

#[test]
fn overlay_loader_copies_the_load_modules_pages_only_and_relocates_them() {
    // Include both partial and full final pages, and an image spanning
    // multiple pages. Appended extender data must not overwrite its caller.
    for code_len in [16, 480, 512] {
        let mut code = vec![0x90; code_len];
        code[0..2].copy_from_slice(&0x0010u16.to_le_bytes());
        let rest = page_rest(&code);
        let mut exe = mz(&code, &[rest.as_slice(), &[0xAA; 256]].concat());
        exe[6..8].copy_from_slice(&1u16.to_le_bytes());
        exe[0x1C..0x20].copy_from_slice(&[0, 0, 0, 0]);
        let dir = scratch(
            &format!("overlay_module_{code_len}"),
            &[("EXTENDER.EXE", &exe)],
        );
        let mut cpu = Cpu::new(dir);
        let image = 0x80000;
        let end = code_len + rest.len();
        cpu.bus.load_bytes(image, &vec![0xCC; end + 256]);

        // EXEC AL=03h uses independent load and relocation segments.
        cpu.bus.load_bytes(0x20000, b"EXTENDER.EXE\0");
        cpu.bus.write_16(0x20100, 0x8000);
        cpu.bus.write_16(0x20102, 0x1234);
        cpu.set_ds(0x2000);
        cpu.set_dx(0);
        cpu.set_es(0x2000);
        cpu.set_bx(0x100);
        cpu.set_ax(0x4B03);
        int21::handle(&mut cpu);

        assert!(!cf(&cpu), "overlay load succeeded");
        assert_eq!(cpu.bus.read_16(image), 0x1244, "relocation applied");
        assert!((2..code_len).all(|i| cpu.bus.read_8(image + i) == 0x90));
        assert!(
            (code_len..end).all(|i| cpu.bus.read_8(image + i) == 0xBB),
            "the last page is loaded whole, past its count of bytes"
        );
        assert!(
            (end..end + 256).all(|i| cpu.bus.read_8(image + i) == 0xCC),
            "the data after the load module's pages stays in the file"
        );
    }
}

#[test]
fn environment_ends_with_the_fully_qualified_program_path() {
    let code = [0xEB, 0xFE];
    let dir = scratch("env_path", &[("GAMES/PROG.EXE", &mz(&code, &[]))]);
    let mut cpu = Cpu::new(dir);
    assert!(cpu.bus.disk.set_current_directory("GAMES"));
    cpu.set_env("DOS4GVM", "1");
    assert!(cpu.load_executable("prog.exe", None));

    let env_seg = psp_word(&cpu, 0x2C);
    assert_ne!(env_seg, 0);
    let (vars, path) = environment(&cpu, env_seg);
    assert!(vars.iter().any(|v| v.starts_with("COMSPEC=")), "{:?}", vars);
    assert!(vars.contains(&"DOS4GVM=1".to_string()), "{:?}", vars);
    assert_eq!(path, "C:\\GAMES\\PROG.EXE");
}

/// Stops the execution loop once the shell has started a program.
struct StopInProgram;

impl ExecHook for StopInProgram {
    fn before_exec(&mut self, cpu: &Cpu, _phys_ip: usize, _ram: &[u8]) -> bool {
        cpu.cs() != 0
    }
}

#[test]
fn shell_passes_arguments_in_the_command_tail() {
    let dir = scratch("tail", &[("PROG.COM", &[0xEB, 0xFE])]);
    let mut cpu = Cpu::new(dir);
    cpu.load_shell();
    cpu.pending_command = Some("PROG -nosound  -verbose".to_string());
    cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
    let reason = exec::run_batch(&mut cpu, &mut StopInProgram, true);
    assert_eq!(reason, StopReason::Paused);

    let psp = cpu.current_psp as usize * 16;
    let len = cpu.bus.read_8(psp + 0x80) as usize;
    let tail: String = (0..len).map(|i| cpu.bus.read_8(psp + 0x81 + i) as char).collect();
    assert_eq!(tail, " -nosound  -verbose");
    assert_eq!(cpu.bus.read_8(psp + 0x81 + len), 0x0D);
}

#[test]
fn set_and_path_change_the_master_environment() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    let dispatcher = CommandDispatcher::new();
    assert!(dispatcher.dispatch(&mut cpu, "SET", "dos16m=@2"));
    assert_eq!(cpu.get_env("DOS16M"), Some("@2"));
    assert!(dispatcher.dispatch(&mut cpu, "SET", "DOS16M="));
    assert_eq!(cpu.get_env("DOS16M"), None);
    assert!(dispatcher.dispatch(&mut cpu, "PATH", "c:\\dos;c:\\bin"));
    assert_eq!(cpu.get_env("PATH"), Some("C:\\DOS;C:\\BIN"));
}

#[test]
fn exec_gives_the_child_its_own_environment() {
    let dir = scratch(
        "exec_env",
        &[("PARENT.COM", &[0xEB, 0xFE]), ("CHILD.COM", &[0xEB, 0xFE])],
    );
    let mut cpu = Cpu::new(dir);
    cpu.set_env("BLASTER", "A220 I7 D1");
    assert!(cpu.load_executable("PARENT.COM", None));
    let parent = cpu.current_psp;
    let parent_base = parent as usize * 16;
    // The COM program shrinks its block, which holds all of memory.
    rust_dos::mcb::resize(&mut cpu.bus, parent, 0x1000).unwrap();

    // Name at PSP:0200, empty command tail at PSP:0210, parameter block
    // at PSP:0220 (environment 0: a copy of the parent's).
    cpu.bus.load_bytes(parent_base + 0x200, b"CHILD.COM\0");
    cpu.bus.load_bytes(parent_base + 0x210, &[0x00, 0x0D]);
    cpu.bus.load_bytes(parent_base + 0x220, &[0; 14]);
    cpu.bus.write_16(parent_base + 0x222, 0x210);
    cpu.bus.write_16(parent_base + 0x224, parent);
    cpu.set_ds(parent);
    cpu.set_dx(0x200);
    cpu.set_es(parent);
    cpu.set_bx(0x220);
    cpu.set_ax(0x4B00);
    int21::handle(&mut cpu);

    let child = cpu.current_psp;
    assert_ne!(child, parent);
    let env_seg = psp_word(&cpu, 0x2C);
    let (vars, path) = environment(&cpu, env_seg);
    assert!(vars.contains(&"BLASTER=A220 I7 D1".to_string()), "{:?}", vars);
    assert_eq!(path, "C:\\CHILD.COM");
    let env_mcb = rust_dos::mcb::read_mcb(&mut cpu.bus, env_seg - 1);
    assert_eq!(env_mcb.owner, child, "the child owns its environment");
}

/// Run from CS:IP until a HLT, through service traps and far calls.
fn run_to_hlt(cpu: &mut Cpu) {
    for _ in 0..1000 {
        let at = cpu.get_physical_addr(cpu.cs(), cpu.ip());
        if cpu.bus.read_8(at) == 0xF4 {
            return;
        }
        cpu.step();
    }
    panic!("no HLT reached");
}

#[test]
fn xms_driver_is_found_and_called_through_int_2fh() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_ss(0);
    cpu.set_sp(0x8000);
    cpu.set_ds(0);
    #[rustfmt::skip]
    let code = [
        0xB8, 0x00, 0x43,       // MOV AX, 4300h
        0xCD, 0x2F,             // INT 2Fh
        0xA2, 0x00, 0x06,       // MOV [0600h], AL
        0xB8, 0x10, 0x43,       // MOV AX, 4310h
        0xCD, 0x2F,             // INT 2Fh
        0x89, 0x1E, 0x04, 0x06, // MOV [0604h], BX
        0x8C, 0x06, 0x06, 0x06, // MOV [0606h], ES
        0xB4, 0x09,             // MOV AH, 09h (allocate)
        0xBA, 0x40, 0x00,       // MOV DX, 64 (KB)
        0xFF, 0x1E, 0x04, 0x06, // CALL FAR [0604h]
        0xA3, 0x08, 0x06,       // MOV [0608h], AX
        0xB4, 0x0C,             // MOV AH, 0Ch (lock)
        0xFF, 0x1E, 0x04, 0x06, // CALL FAR [0604h]
        0x89, 0x1E, 0x0A, 0x06, // MOV [060Ah], BX
        0x89, 0x16, 0x0C, 0x06, // MOV [060Ch], DX
        0xF4,                   // HLT
    ];
    cpu.bus.load_bytes(0x100, &code);
    run_to_hlt(&mut cpu);

    assert_eq!(cpu.bus.read_8(0x600), 0x80, "driver installed");
    assert_eq!(cpu.bus.read_16(0x608), 1, "allocation succeeded");
    let base = cpu.bus.read_16(0x60A) as u32 | (cpu.bus.read_16(0x60C) as u32) << 16;
    assert!(base >= 0x11_0000, "block above the HMA: {:08X}", base);
    assert_eq!(cpu.ip(), 0x100 + code.len() as u16 - 1, "back from the far calls");

    // The entry is in low memory, as HIMEM's is, starting with a short
    // jump over three NOPs that a program hooking the driver patches.
    let entry = cpu.get_physical_addr(cpu.bus.read_16(0x606), cpu.bus.read_16(0x604));
    assert!(entry < 0x1_0000, "entry at {entry:05X}");
    assert_eq!(cpu.bus.read_16(entry), 0x03EB);
    cpu.bus.write_8(entry, 0xEA);
    assert_eq!(cpu.bus.read_8(entry), 0xEA, "hooked");
}

fn xms_call(cpu: &mut Cpu, ah: u8) -> bool {
    cpu.set_reg8(Register::AH, ah);
    xms::call(cpu);
    cpu.ax() == 1
}

#[test]
fn xms_moves_lock_free_and_a20() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_dx(16);
    assert!(xms_call(&mut cpu, 0x09));
    let handle = cpu.dx();

    // Move 16 bytes from 0000:7000 to offset 4 of the block.
    cpu.bus.load_bytes(0x7000, b"extended memory!");
    let params = 0x6000;
    cpu.bus.write_32(params, 16);
    cpu.bus.write_16(params + 4, 0);
    cpu.bus.write_32(params + 6, 0x0000_7000);
    cpu.bus.write_16(params + 10, handle);
    cpu.bus.write_32(params + 12, 4);
    cpu.set_ds(0);
    cpu.set_si(params as u16);
    assert!(xms_call(&mut cpu, 0x0B));

    cpu.set_dx(handle);
    assert!(xms_call(&mut cpu, 0x0C));
    let base = (cpu.dx() as usize) << 16 | cpu.bx() as usize;
    let copied: Vec<u8> = (0..16).map(|i| cpu.bus.read_8(base + 4 + i)).collect();
    assert_eq!(&copied, b"extended memory!");

    // A locked block can't be freed.
    cpu.set_dx(handle);
    assert!(!xms_call(&mut cpu, 0x0A));
    assert_eq!(cpu.get_reg8(Register::BL), 0xAB);
    cpu.set_dx(handle);
    assert!(xms_call(&mut cpu, 0x0D));
    cpu.set_dx(handle);
    assert!(xms_call(&mut cpu, 0x0A));

    // Odd lengths are rejected.
    cpu.bus.write_32(params, 3);
    assert!(!xms_call(&mut cpu, 0x0B));
    assert_eq!(cpu.get_reg8(Register::BL), 0xA7);

    // Between two real-mode pointers, a length past the HMA is refused.
    cpu.bus.write_32(params, 0xFFFF_FFFE);
    cpu.bus.write_16(params + 10, 0);
    cpu.bus.write_32(params + 12, 0x0000_8000);
    assert!(!xms_call(&mut cpu, 0x0B));
    assert_eq!(cpu.get_reg8(Register::BL), 0xA4);

    // Local enables nest; the gate stays on until the last is undone.
    assert!(xms_call(&mut cpu, 0x05));
    assert!(xms_call(&mut cpu, 0x05));
    assert!(xms_call(&mut cpu, 0x06));
    assert!(cpu.bus.a20());
    xms_call(&mut cpu, 0x07);
    assert_eq!(cpu.ax(), 1);
    assert!(xms_call(&mut cpu, 0x06));
    assert!(!cpu.bus.a20());
}

/// XMS moves within a block copy the source as it was before the move,
/// overlapping or not; moves into the text screen show on it; a block
/// that grows into a new place keeps its contents.
#[test]
fn xms_moves_overlap_reach_video_memory_and_survive_a_resize() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_dx(16);
    assert!(xms_call(&mut cpu, 0x09));
    let handle = cpu.dx();
    // A second block right after it, so the first can't grow in place.
    cpu.set_dx(16);
    assert!(xms_call(&mut cpu, 0x09));
    let params = 0x6000;
    let do_move = |cpu: &mut Cpu, len: u32, src: (u16, u32), dst: (u16, u32)| {
        cpu.bus.write_32(params, len);
        cpu.bus.write_16(params + 4, src.0);
        cpu.bus.write_32(params + 6, src.1);
        cpu.bus.write_16(params + 10, dst.0);
        cpu.bus.write_32(params + 12, dst.1);
        cpu.set_ds(0);
        cpu.set_si(params as u16);
        assert!(xms_call(cpu, 0x0B));
    };
    let pattern: Vec<u8> = (0..0x2000u32).map(|i| (i * 7 + i / 256) as u8).collect();
    cpu.bus.load_bytes(0x30000, &pattern);
    do_move(&mut cpu, 0x2000, (0, 0x3000_0000), (handle, 0));
    // Forward and backward over itself.
    do_move(&mut cpu, 0x1000, (handle, 0), (handle, 0x100));
    do_move(&mut cpu, 0x1000, (handle, 0x100), (handle, 0x40));
    do_move(&mut cpu, 0x1000, (handle, 0x40), (0, 0x4000_0000));
    let back: Vec<u8> = (0..0x1000).map(|i| cpu.bus.read_8(0x40000 + i)).collect();
    assert_eq!(back, pattern[..0x1000]);

    // Into the text screen, through the video memory.
    cpu.bus.load_bytes(0x30000, b"H\x1Fi\x1F");
    do_move(&mut cpu, 4, (0, 0x3000_0000), (handle, 0x3000));
    do_move(&mut cpu, 4, (handle, 0x3000), (0, 0xB800_0000));
    assert_eq!(cpu.bus.vga.vram_text[..4], *b"H\x1Fi\x1F");

    // Grown to 64 KB: moved past the second block, contents and all.
    cpu.set_dx(handle);
    cpu.set_reg16(Register::BX, 64);
    assert!(xms_call(&mut cpu, 0x0F));
    do_move(&mut cpu, 0x1000, (handle, 0x40), (0, 0x5000_0000));
    let moved: Vec<u8> = (0..0x1000).map(|i| cpu.bus.read_8(0x50000 + i)).collect();
    assert_eq!(moved, pattern[..0x1000]);
}

fn int21(cpu: &mut Cpu, ax: u16) {
    cpu.set_ax(ax);
    int21::handle(cpu);
}

/// Put an ASCIIZ string at 2000:0000 and point DS:DX at it.
fn set_dsdx_string(cpu: &mut Cpu, s: &str) {
    cpu.bus.load_bytes(0x20000, s.as_bytes());
    cpu.bus.write_8(0x20000 + s.len(), 0);
    cpu.set_ds(0x2000);
    cpu.set_dx(0);
}

fn cf(cpu: &Cpu) -> bool {
    cpu.get_cpu_flag(CpuFlags::CF)
}

#[test]
fn file_calls_of_extender_runtimes() {
    let dir = scratch("files", &[("DATA.BIN", b"0123456789")]);
    let mut cpu = Cpu::new(dir.clone());

    // AH=5Bh: create new fails on an existing file.
    set_dsdx_string(&mut cpu, "DATA.BIN");
    int21(&mut cpu, 0x5B00);
    assert!(cf(&cpu));
    assert_eq!(cpu.ax(), 0x50);
    // AH=59h reports it.
    int21(&mut cpu, 0x5900);
    assert_eq!(cpu.ax(), 0x50);

    // AX=6C00h: open the existing file (action 1 = opened).
    cpu.bus.load_bytes(0x20000, b"DATA.BIN\0");
    cpu.set_ds(0x2000);
    cpu.set_si(0);
    cpu.set_bx(0x0000);
    cpu.set_dx(0x0001);
    int21(&mut cpu, 0x6C00);
    assert!(!cf(&cpu));
    assert_eq!(cpu.cx(), 1);
    let handle = cpu.ax();

    // AH=45h: the duplicate shares the file position.
    cpu.set_bx(handle);
    int21(&mut cpu, 0x4500);
    assert!(!cf(&cpu));
    let dup = cpu.ax();
    assert_ne!(dup, handle);
    cpu.set_bx(handle);
    cpu.set_cx(0);
    cpu.set_dx(4);
    int21(&mut cpu, 0x4200); // seek to 4
    cpu.set_bx(dup);
    cpu.set_cx(2);
    cpu.set_ds(0x3000);
    cpu.set_dx(0);
    int21(&mut cpu, 0x3F00);
    assert_eq!(cpu.ax(), 2);
    assert_eq!(cpu.bus.read_8(0x30000), b'4');

    // AX=5700h: a DOS date after 1980.
    cpu.set_bx(handle);
    int21(&mut cpu, 0x5700);
    assert!(!cf(&cpu));
    assert!(cpu.dx() >> 9 > 0);

    // AH=5Ah: a temporary file, its name appended to the directory.
    set_dsdx_string(&mut cpu, "C:\\");
    int21(&mut cpu, 0x5A00);
    assert!(!cf(&cpu));
    let name: String = (0..)
        .map(|i| cpu.bus.read_8(0x20000 + i))
        .take_while(|&b| b != 0)
        .map(|b| b as char)
        .collect();
    assert!(name.starts_with("C:\\") && name.len() == 11, "{}", name);
    let temp = name.trim_start_matches("C:\\").to_string();
    assert!(dir.join(&temp).exists());
    cpu.set_bx(cpu.ax());
    int21(&mut cpu, 0x3E00);

    // AH=56h renames, AH=41h deletes.
    set_dsdx_string(&mut cpu, &temp);
    cpu.bus.load_bytes(0x40000, b"VMM.SWP\0");
    cpu.set_es(0x4000);
    cpu.set_di(0);
    int21(&mut cpu, 0x5600);
    assert!(!cf(&cpu));
    assert!(dir.join("VMM.SWP").exists() && !dir.join(&temp).exists());
    set_dsdx_string(&mut cpu, "VMM.SWP");
    int21(&mut cpu, 0x4100);
    assert!(!cf(&cpu));
    assert!(!dir.join("VMM.SWP").exists());
    int21(&mut cpu, 0x4100);
    assert!(cf(&cpu));
    assert_eq!(cpu.ax(), 0x02);

    // AH=60h: the canonical name.
    cpu.bus.load_bytes(0x20000, b"data.bin\0");
    cpu.set_ds(0x2000);
    cpu.set_si(0);
    cpu.set_es(0x4000);
    cpu.set_di(0);
    int21(&mut cpu, 0x6000);
    assert!(!cf(&cpu));
    let full: String = (0..)
        .map(|i| cpu.bus.read_8(0x40000 + i))
        .take_while(|&b| b != 0)
        .map(|b| b as char)
        .collect();
    assert_eq!(full, "C:\\DATA.BIN");
}

#[test]
fn country_date_and_indos() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    // AH=38h: country information at DS:DX, 24 bytes of it as MS-DOS
    // copies, leaving what follows a 32-byte buffer alone.
    cpu.set_ds(0x3000);
    cpu.set_dx(0);
    cpu.bus.load_bytes(0x30018, &[0xAA; 10]);
    int21(&mut cpu, 0x3800);
    assert!(!cf(&cpu));
    assert_eq!((cpu.ax(), cpu.bx()), (1, 1));
    assert_eq!(cpu.bus.read_8(0x30002), b'$');
    assert_eq!(cpu.bus.read_8(0x30009), b'.');
    assert_eq!(cpu.bus.read_8(0x30016), b',');
    assert!((0x30018..0x30022).all(|a| cpu.bus.read_8(a) == 0xAA));

    // AH=65h AL=20h: upper case of a character.
    cpu.set_dx(b'q' as u16);
    int21(&mut cpu, 0x6520);
    assert_eq!(cpu.get_dl(), b'Q');

    // AH=2Ah: today.
    int21(&mut cpu, 0x2A00);
    assert!(cpu.cx() >= 2024);
    assert!((1..=12).contains(&(cpu.dx() >> 8)));

    // AH=37h: the switch character.
    int21(&mut cpu, 0x3700);
    assert_eq!((cpu.get_al(), cpu.get_dl()), (0, b'/'));

    // AH=34h: the InDOS flag is clear when a program looks.
    int21(&mut cpu, 0x3400);
    let flag = cpu.get_physical_addr(cpu.es(), cpu.bx());
    assert_eq!(cpu.bus.read_8(flag), 0);
}

/// The DBCS lead byte table, which Watcom's C runtime and DOS/4GW read at
/// startup: empty for code page 437, so no byte starts a two-byte
/// character. Birthright's DOS/4GW asks with DS:SI = 0000:0000, which
/// left alone would make the interrupt vectors the table.
#[test]
fn dbcs_lead_byte_table_is_empty() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.load_bytes(0, &[0x8B, 0x01, 0xBA, 0x05]);
    cpu.set_ds(0);
    cpu.set_si(0);
    cpu.set_cpu_flag(CpuFlags::CF, true);
    int21(&mut cpu, 0x6300);
    assert!(!cf(&cpu));
    assert_eq!(cpu.get_al(), 0);
    let ranges = cpu.get_physical_addr(cpu.ds(), cpu.si());
    assert_ne!(ranges, 0);
    assert_eq!(cpu.bus.read_16(ranges), 0, "the list ends at once");

    // AX=6507h: info ID 7 and a far pointer to the same table, with its
    // length word in front.
    cpu.set_es(0x3000);
    cpu.set_di(0);
    cpu.set_cx(5);
    int21(&mut cpu, 0x6507);
    assert!(!cf(&cpu));
    assert_eq!((cpu.bus.read_8(0x30000), cpu.cx()), (7, 5));
    assert_eq!(cpu.ax(), 437, "the active code page, as MS-DOS 6.22 returns");
    let (offset, segment) = (cpu.bus.read_16(0x30001), cpu.bus.read_16(0x30003));
    let table = cpu.get_physical_addr(segment, offset);
    assert_eq!(cpu.bus.read_16(table), 0, "length");
    assert_eq!(table + 2, ranges);

    // Less than 5 bytes of room: error 1, and nothing written.
    cpu.bus.write_8(0x30000, 0xAA);
    cpu.set_cx(4);
    int21(&mut cpu, 0x6507);
    assert!(cf(&cpu));
    assert_eq!((cpu.ax(), cpu.bus.read_8(0x30000)), (1, 0xAA));

    // The interim console flag of Far East DOS: MS-DOS without DBCS
    // support does nothing and succeeds.
    cpu.set_dx(0x1234);
    cpu.set_cpu_flag(CpuFlags::CF, true);
    int21(&mut cpu, 0x6302);
    assert!(!cf(&cpu));
    assert_eq!((cpu.ax(), cpu.dx()), (0x6302, 0x1234));
}

/// AX=6501h copies as much of the country information as CX has room for,
/// and the length word after the info ID says how much. The bytes are
/// what MS-DOS 6.22 wrote for CX=40 and 41 in 86Box, the case map
/// pointer apart, and AX is the active code page there.
#[test]
fn extended_country_info_fits_the_buffer() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_es(0x3000);
    cpu.set_di(0);
    cpu.bus.load_bytes(0x30000, &[0xAA; 48]);
    cpu.set_cx(9);
    int21(&mut cpu, 0x6501);
    assert!(!cf(&cpu));
    assert_eq!((cpu.ax(), cpu.cx()), (437, 9));
    assert_eq!((cpu.bus.read_8(0x30000), cpu.bus.read_16(0x30001)), (1, 6));
    assert_eq!((cpu.bus.read_16(0x30003), cpu.bus.read_16(0x30005)), (1, 437));
    assert_eq!(cpu.bus.read_16(0x30007), 0, "date format: USA");
    assert_eq!(cpu.bus.read_8(0x30009), 0xAA);

    cpu.set_cx(64);
    int21(&mut cpu, 0x6501);
    assert_eq!((cpu.cx(), cpu.bus.read_16(0x30001)), (41, 38));
    assert_eq!(cpu.bus.read_8(0x30009), b'$');
    assert_eq!(cpu.bus.read_8(0x30029), 0xAA);

    #[rustfmt::skip]
    let msdos: [u8; 41] = [
        0x01, 0x26, 0x00, 0x01, 0x00, 0xB5, 0x01, 0x00, 0x00, 0x24, 0x00, 0x00, 0x00,
        0x00, 0x2C, 0x00, 0x2E, 0x00, 0x2D, 0x00, 0x3A, 0x00, 0x00, 0x02, 0x00, 0, 0,
        0, 0, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    for cx in [40u16, 41] {
        cpu.bus.load_bytes(0x30000, &[0xAA; 48]);
        cpu.set_cx(cx);
        int21(&mut cpu, 0x6501);
        let mut got = [0u8; 42];
        for (i, b) in got.iter_mut().enumerate() {
            *b = cpu.bus.read_8(0x30000 + i);
        }
        got[25..29].fill(0); // the case map routine's far pointer
        let mut want = msdos;
        want[1] = (cx - 3) as u8;
        assert_eq!(&got[..cx as usize], &want[..cx as usize], "CX={cx}");
        assert_eq!(got[cx as usize], 0xAA, "CX={cx}: nothing past the buffer");
        assert_eq!((cpu.ax(), cpu.cx()), (437, cx));
    }
}

#[test]
fn the_shell_starts_in_real_mode_with_extended_memory_free() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.set_dx(8 * 1024);
    assert!(xms_call(&mut cpu, 0x09));
    cpu.bus.io_write(0x92, 0x02);
    cpu.bus.io_write(0x70, 0x0F);
    cpu.bus.io_write(0x71, 0x0A);
    // What a DOS extender killed in protected mode leaves behind.
    cpu.cr0 |= rust_dos::cpu::CR0_PE;
    cpu.cr3 = 0x0010_0000;
    cpu.idtr.base = 0x0020_0000;

    cpu.load_shell();
    assert_eq!(cpu.cr0 & rust_dos::cpu::CR0_PE, 0);
    assert_eq!(cpu.cr3, 0);
    assert_eq!((cpu.idtr.base, cpu.idtr.limit), (0, 0x3FF));
    assert!(!cpu.bus.a20());
    cpu.bus.io_write(0x70, 0x0F);
    assert_eq!(cpu.bus.io_read(0x71), 0, "a reset is a cold boot again");
    // All of extended memory is free again.
    xms_call(&mut cpu, 0x08);
    assert_eq!(cpu.ax(), 15 * 1024 - 64);
}

#[test]
fn device_names_open_devices_not_files() {
    let dir = scratch("devices", &[]);
    let mut cpu = Cpu::new(dir.clone());
    for name in ["NUL", "C:\\SUB\\nul.txt", "PRN"] {
        set_dsdx_string(&mut cpu, name);
        int21(&mut cpu, 0x3C00);
        assert!(!cf(&cpu), "{}", name);
        let handle = cpu.ax();
        // Writes vanish, reads find nothing, and the handle is a device.
        cpu.set_bx(handle);
        cpu.set_cx(4);
        int21(&mut cpu, 0x4000);
        assert_eq!(cpu.ax(), 4);
        cpu.set_bx(handle);
        int21(&mut cpu, 0x3F00);
        assert_eq!(cpu.ax(), 0);
        cpu.set_bx(handle);
        int21(&mut cpu, 0x4400);
        assert!(cpu.dx() & 0x80 != 0, "character device");
        cpu.set_bx(handle);
        int21(&mut cpu, 0x3E00);
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "no files created");
    // Directories aren't files.
    fs::create_dir(dir.join("SUB")).unwrap();
    for name in ["C:", "SUB"] {
        set_dsdx_string(&mut cpu, name);
        int21(&mut cpu, 0x3D00);
        assert!(cf(&cpu), "{}", name);
        assert_eq!(cpu.ax(), 5, "{}", name);
    }
}

#[test]
fn console_input_returns_extended_keys_as_zero_then_scan_code() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.keyboard_buffer.extend([0x5000, 0x1C0D]); // Down, Enter
    for (ah, expect) in [(0x0B, 0xFF), (0x08, 0x00), (0x0B, 0xFF), (0x07, 0x50), (0x08, 0x0D), (0x0B, 0x00)] {
        int21(&mut cpu, (ah as u16) << 8);
        assert_eq!(cpu.get_al(), expect, "AH={:02X}", ah);
    }
    // Direct console input and a flush.
    cpu.bus.keyboard_buffer.push_back(0x4800); // Up
    cpu.set_dx(0xFF);
    int21(&mut cpu, 0x0600);
    assert_eq!((cpu.get_al(), zf(&cpu)), (0x00, false));
    int21(&mut cpu, 0x0C00);
    int21(&mut cpu, 0x0B00);
    assert_eq!(cpu.get_al(), 0x00, "flushed with the pending scan code");
}

fn zf(cpu: &Cpu) -> bool {
    cpu.get_cpu_flag(CpuFlags::ZF)
}

#[test]
fn mouse_driver_swaps_saves_and_restores_its_state() {
    use rust_dos::interrupts::int33;
    let mut cpu = Cpu::new(PathBuf::from("."));
    let call = |cpu: &mut Cpu, ax: u16| {
        cpu.set_ax(ax);
        int33::handle(cpu);
    };
    call(&mut cpu, 0x0000);
    cpu.set_cx(0x0002);
    cpu.set_es(0x1234);
    cpu.set_dx(0x0010);
    call(&mut cpu, 0x000C);

    // AX=15h sizes the buffer; AX=16h saves into it.
    cpu.set_bx(0);
    call(&mut cpu, 0x0015);
    assert!(cpu.bx() > 0);
    cpu.set_es(0x3000);
    cpu.set_dx(0);
    call(&mut cpu, 0x0016);

    // AX=14h swaps in a new handler and hands back the old one.
    cpu.set_cx(0x001F);
    cpu.set_es(0x5678);
    cpu.set_dx(0x0020);
    call(&mut cpu, 0x0014);
    assert_eq!((cpu.cx(), cpu.es(), cpu.dx()), (0x0002, 0x1234, 0x0010));
    assert_eq!(cpu.bus.mouse.callback_cs, 0x5678);

    // AX=17h brings the saved handler back.
    cpu.set_es(0x3000);
    cpu.set_dx(0);
    call(&mut cpu, 0x0017);
    let m = &cpu.bus.mouse;
    assert_eq!((m.callback_mask, m.callback_cs, m.callback_ip), (0x0002, 0x1234, 0x0010));
}

#[test]
fn a_dos_extender_s_code_at_the_shell_s_number_is_no_prompt() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.load_shell();
    assert!(cpu.shell_idle() && cpu.at_shell_prompt());
    // In protected mode 0070h is a selector, DOS/4GW's code segment's: the
    // program runs, and a batch file's next lines wait for it.
    cpu.cr0 |= rust_dos::cpu::CR0_PE;
    assert_eq!(cpu.cs(), rust_dos::cpu::SHELL_SEGMENT);
    assert!(!cpu.shell_idle());
    assert!(!cpu.at_shell_prompt());
}

#[test]
fn xms_2_query_reports_only_memory_below_64_mb() {
    // DOS/4GW 1.97 allocates what function 08h reports, up to FBFEh KB,
    // and maps only the first 64 MB.
    let mut cpu = Cpu::with_memory(PathBuf::from("."), 128);
    xms_call(&mut cpu, 0x08);
    assert_eq!((cpu.ax(), cpu.dx()), (0xFBC0, 0xFBC0));
    xms_call(&mut cpu, 0x88);
    assert_eq!(cpu.eax(), 127 * 1024 - 64);

    // A block below 64 MB leaves the rest of it.
    cpu.set_dx(0x8000);
    assert!(xms_call(&mut cpu, 0x09));
    xms_call(&mut cpu, 0x08);
    assert_eq!((cpu.ax(), cpu.dx()), (0x7BC0, 0x7BC0));
}
