//! OleCreateMenuDescriptor makes a moveable global block of 52 bytes for
//! a combined menu and for a null one. OleDestroyMenuDescriptor frees
//! global blocks with data. It returns E_HANDLE for an invalid handle
//! or a moveable handle without a block. Compare against the Windows
//! 98 SE probe in data/win98-ole-menu.

use iced_x86::code_asm::*;
use rust_dos::cpu::Cpu;
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

#[test]
fn ole_menu_descriptor_owns_a_global_handle() {
    let path = std::env::temp_dir().join(format!("rust-dos-ole-menu-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("OLEMENU.EXE"), program().unwrap()).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.bus.win32.enabled = true;
    cpu.load_shell();
    assert!(cpu.load_executable("OLEMENU.EXE", None));
    for _ in 0..300 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let result = cpu.errorlevel;
            drop(cpu);
            fs::remove_dir_all(path).unwrap();
            assert_eq!(result, 0, "OLE menu descriptor probe failed");
            return;
        }
    }
    panic!("OLE menu descriptor probe did not exit");
}

fn program() -> Result<Vec<u8>, IcedError> {
    const BASE: u32 = 0x40_0000;
    let mut image = Builder::exe(BASE);
    image.subsystem(pe::SUBSYSTEM_CONSOLE);
    let iat = image.imports(&[
        (
            "KERNEL32.DLL",
            &[
                Imp::Name("ExitProcess"),
                Imp::Name("GlobalFlags"),
                Imp::Name("GlobalSize"),
                Imp::Name("GlobalAlloc"),
                Imp::Name("GlobalFree"),
            ],
        ),
        (
            "USER32.DLL",
            &[Imp::Name("CreateMenu"), Imp::Name("DestroyMenu")],
        ),
        (
            "OLE32.DLL",
            &[
                Imp::Name("OleCreateMenuDescriptor"),
                Imp::Name("OleDestroyMenuDescriptor"),
            ],
        ),
    ]);
    let widths = image.section(".data", &[0; 24], pe::SCN_INITIALIZED_DATA | pe::SCN_READ);
    let code = image.next_rva();
    let func = |dll: usize, index: usize| dword_ptr(iat[dll][index] as u64);

    let mut a = CodeAssembler::new(32)?;
    let mut fail = a.create_label();
    a.call(func(1, 0))?;
    a.mov(esi, eax)?;
    a.mov(ebx, 1)?;
    a.test(esi, esi)?;
    a.jz(fail)?;

    // Both a combined menu and a null menu get an owned descriptor.
    for (scenario, menu) in [(2, esi), (3, edx)] {
        a.mov(ebx, scenario)?;
        a.xor(edx, edx)?;
        a.push(BASE + widths)?;
        a.push(menu)?;
        a.call(func(2, 0))?;
        a.mov(edi, eax)?;
        a.test(edi, edi)?;
        a.jz(fail)?;
        a.push(edi)?;
        a.call(func(0, 1))?;
        a.cmp(eax, 0x8000)?;
        a.je(fail)?;
        a.push(edi)?;
        a.call(func(0, 2))?;
        a.cmp(eax, 52)?;
        a.jne(fail)?;
        a.push(edi)?;
        a.call(func(2, 1))?;
        a.test(eax, eax)?;
        a.jnz(fail)?;
        a.push(edi)?;
        a.call(func(0, 1))?;
        a.cmp(eax, 0x8000)?;
        a.jne(fail)?;
    }

    a.push(esi)?;
    a.call(func(1, 1))?;
    for (scenario, invalid_handle) in [(4, 0), (5, 1)] {
        a.mov(ebx, scenario)?;
        a.push(invalid_handle)?;
        a.call(func(2, 1))?;
        a.cmp(eax, 0x8007_0006u32 as i32)?;
        a.jne(fail)?;
    }

    // Win98 SE also frees a moveable block the caller allocated itself.
    a.mov(ebx, 6)?;
    a.push(8)?;
    a.push(0x42)?;
    a.call(func(0, 3))?;
    a.mov(edi, eax)?;
    a.test(edi, edi)?;
    a.jz(fail)?;
    a.push(edi)?;
    a.call(func(2, 1))?;
    a.test(eax, eax)?;
    a.jnz(fail)?;
    a.push(edi)?;
    a.call(func(0, 1))?;
    a.cmp(eax, 0x8000)?;
    a.jne(fail)?;

    // A moveable handle allocated with size zero holds no block.
    a.mov(ebx, 7)?;
    a.push(0)?;
    a.push(0x42)?;
    a.call(func(0, 3))?;
    a.mov(edi, eax)?;
    a.test(edi, edi)?;
    a.jz(fail)?;
    a.push(edi)?;
    a.call(func(2, 1))?;
    a.cmp(eax, 0x8007_0006u32 as i32)?;
    a.jne(fail)?;
    a.push(edi)?;
    a.call(func(0, 1))?;
    a.cmp(eax, 0x8000)?;
    a.je(fail)?;
    a.push(edi)?;
    a.call(func(0, 4))?;

    // A fixed block of 8 bytes is freed too, as Win98 SE frees it.
    a.mov(ebx, 8)?;
    a.push(8)?;
    a.push(0x40)?;
    a.call(func(0, 3))?;
    a.mov(edi, eax)?;
    a.test(edi, edi)?;
    a.jz(fail)?;
    a.push(edi)?;
    a.call(func(2, 1))?;
    a.test(eax, eax)?;
    a.jnz(fail)?;
    a.push(edi)?;
    a.call(func(0, 2))?;
    a.test(eax, eax)?;
    a.jnz(fail)?;
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.push(ebx)?;
    a.call(func(0, 0))?;
    a.int3()?;
    let text = a.assemble((BASE + code) as u64)?;
    image.section(
        ".text",
        &text,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    image.entry(code);
    Ok(image.build())
}
