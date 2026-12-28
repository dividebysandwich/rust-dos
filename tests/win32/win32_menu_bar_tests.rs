//! A window that builds its menu bar anew while a menu opens, as Flight
//! Simulator 2000 does for WM_ENTERMENULOOP. Windows 98 SE's side is in
//! fixtures/probe-menu-bar-rebuilt.

use iced_x86::code_asm::*;
use rust_dos::cpu::Cpu;
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;

const BASE: u32 = 0x40_0000;
const DATA: u32 = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
const SC_KEYMENU: u32 = 0xF100;
const WM_ENTERMENULOOP: u32 = 0x0211;
const WM_INITMENU: u32 = 0x0116;
const WM_INITMENUPOPUP: u32 = 0x0117;
const WM_MENUSELECT: u32 = 0x011F;

/// The new bar's first title is wider, so the point that names the old
/// bar's second item is on the new one's first. Rebuilt for
/// WM_ENTERMENULOOP, the menu that opens is the new bar's, by the mouse
/// and by a letter that only the new bar has. Rebuilt for WM_INITMENU,
/// no menu opens, and the window gets WM_MENUSELECT once after a click,
/// for the end, and never after a letter. When the old bar still exists
/// then, its menu opens.
#[test]
fn a_menu_bar_rebuilt_as_its_menu_opens_is_the_one_used() {
    let path = std::env::temp_dir().join(format!("rust-dos-menu-bar-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("MENUBAR.EXE"), program().unwrap()).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.bus.win32.enabled = true;
    cpu.load_shell();
    assert!(cpu.load_executable("MENUBAR.EXE", None));
    for _ in 0..600 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let result = cpu.errorlevel;
            drop(cpu);
            fs::remove_dir_all(path).unwrap();
            assert_eq!(result, 0, "the step whose menu was wrong");
            return;
        }
    }
    panic!("the program did not exit: a menu that it doesn't expect may be open");
}

/// Exits with 0, or with the number of the first step that went wrong:
/// 1 by the mouse and 2 by a letter, rebuilt for WM_ENTERMENULOOP, and 3
/// by the mouse and 4 by a letter, rebuilt for WM_INITMENU, and 5 by the
/// mouse so, with the old bar kept.
fn program() -> Result<Vec<u8>, IcedError> {
    let mut image = Builder::exe(BASE);
    let user = [
        "RegisterClassA",
        "CreateWindowExA",
        "DefWindowProcA",
        "SendMessageA",
        "PostMessageA",
        "CreateMenu",
        "CreatePopupMenu",
        "AppendMenuA",
        "SetMenu",
        "DestroyMenu",
    ];
    let names = user.map(Imp::Name);
    let iat = image.imports(&[
        ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
        ("USER32.DLL", &names),
    ]);
    let api = |name: &str| {
        let at = user.iter().position(|n| *n == name).expect("an import");
        dword_ptr(iat[1][at] as u64)
    };
    // The texts, then the class (its name at 0), then the variables.
    let mut bytes = b"MenuBar\0&File\0\0\0&Second\0&Long first title\0\0\0\0".to_vec();
    let (class_name, old_first, second, new_first) = (0, 8, 16, 24);
    bytes.resize(48 + 40 + 32, 0);
    let data = BASE + image.section(".data", &bytes, DATA);
    let class = data + 48;
    let var = |i: u32| dword_ptr((data + 88 + i * 4) as u64);
    // The message that rebuilds the bar, the first title's address, the
    // bar, its first menu, the menu that opened, how many did and how
    // many WM_MENUSELECT came, and whether the old bar is kept.
    let (when, title, bar, first) = (var(0), var(1), var(2), var(3));
    let (opened, count, selects, keep) = (var(4), var(5), var(6), var(7));
    let code = image.next_rva();

    let mut a = CodeAssembler::new(32)?;
    let mut start = a.create_label();
    let mut kept = a.create_label();
    let mut make = a.create_label();
    let mut fail = a.create_label();

    // The window procedure follows the call, which leaves its address.
    a.call(start)?;
    let mut popup = a.create_label();
    let mut other = a.create_label();
    let mut default = a.create_label();
    a.mov(eax, dword_ptr(esp + 8))?;
    a.cmp(eax, WM_MENUSELECT as i32)?;
    a.jne(other)?;
    a.inc(selects)?;
    a.jmp(default)?;
    a.set_label(&mut other)?;
    a.cmp(eax, WM_INITMENUPOPUP as i32)?;
    a.je(popup)?;
    a.cmp(eax, when)?;
    a.jne(default)?;
    a.mov(when, 0)?;
    a.mov(title, (data + new_first) as i32)?;
    a.push(esi)?;
    a.mov(esi, dword_ptr(esp + 8))?;
    a.call(make)?;
    a.pop(esi)?;
    a.jmp(default)?;
    // Notes the menu, and closes it and the bar with Esc.
    a.set_label(&mut popup)?;
    a.mov(eax, dword_ptr(esp + 12))?;
    a.mov(opened, eax)?;
    a.inc(count)?;
    for _ in 0..2 {
        a.mov(eax, dword_ptr(esp + 4))?;
        for arg in [1, 0x1B, 0x100] {
            a.push(arg)?;
        }
        a.push(eax)?;
        a.call(api("PostMessageA"))?;
    }
    a.set_label(&mut default)?;
    a.jmp(api("DefWindowProcA"))?;

    // make: gives the window a new bar and destroys the one it had.
    a.set_label(&mut make)?;
    a.push(edi)?;
    a.push(ebp)?;
    a.push(bar)?;
    a.call(api("CreateMenu"))?;
    a.mov(edi, eax)?;
    for name in [None, Some(second)] {
        a.call(api("CreatePopupMenu"))?;
        a.mov(ebp, eax)?;
        if name.is_none() {
            a.mov(first, eax)?;
        }
        for arg in [data + second, 1, 0] {
            a.push(arg as i32)?;
        }
        a.push(ebp)?;
        a.call(api("AppendMenuA"))?;
        match name {
            None => a.push(title)?,
            Some(at) => a.push((data + at) as i32)?,
        }
        a.push(ebp)?;
        a.push(0x10)?;
        a.push(edi)?;
        a.call(api("AppendMenuA"))?;
    }
    a.mov(bar, edi)?;
    a.push(edi)?;
    a.push(esi)?;
    a.call(api("SetMenu"))?;
    // The old bar's handle is still on the stack.
    a.pop(eax)?;
    a.cmp(keep, 0)?;
    a.jne(kept)?;
    a.push(eax)?;
    a.call(api("DestroyMenu"))?;
    a.set_label(&mut kept)?;
    a.pop(ebp)?;
    a.pop(edi)?;
    a.ret()?;

    a.set_label(&mut start)?;
    a.pop(eax)?;
    a.mov(dword_ptr((class + 4) as u64), eax)?;
    a.mov(dword_ptr((class + 16) as u64), BASE as i32)?;
    a.mov(dword_ptr((class + 36) as u64), (data + class_name) as i32)?;
    a.push(class as i32)?;
    a.call(api("RegisterClassA"))?;
    // WS_OVERLAPPEDWINDOW and WS_VISIBLE.
    for arg in [
        0,
        BASE,
        0,
        0,
        260,
        420,
        60,
        60,
        0x10CF_0000,
        0,
        data + class_name,
        0,
    ] {
        a.push(arg as i32)?;
    }
    a.call(api("CreateWindowExA"))?;
    a.mov(esi, eax)?;

    // A click at (58, 32) in the window, on the bar, or Alt+L.
    let click = (0x00A1, 5, (60 + 32) << 16 | (60 + 58));
    let letter = (0x0112, SC_KEYMENU, b'l' as u32);
    // How many menus open, and with none how many WM_MENUSELECT come.
    let steps = [
        (WM_ENTERMENULOOP, click, 1, None),
        (WM_ENTERMENULOOP, letter, 1, None),
        (WM_INITMENU, click, 0, Some(1)),
        (WM_INITMENU, letter, 0, Some(0)),
        (WM_INITMENU, click, 1, None),
    ];
    for (i, (message, (msg, wp, lp), menus, notes)) in steps.into_iter().enumerate() {
        a.mov(ebx, i as i32 + 1)?;
        a.mov(title, (data + old_first) as i32)?;
        a.call(make)?;
        a.mov(count, 0)?;
        a.mov(selects, 0)?;
        a.mov(keep, (i == 4) as i32)?;
        a.mov(when, message as i32)?;
        for arg in [lp, wp, msg] {
            a.push(arg as i32)?;
        }
        a.push(esi)?;
        a.call(api("SendMessageA"))?;
        // The bar was rebuilt, and as many menus opened as should.
        a.cmp(when, 0)?;
        a.jne(fail)?;
        a.cmp(count, menus)?;
        a.jne(fail)?;
        if menus != 0 {
            a.mov(eax, opened)?;
            a.cmp(eax, first)?;
            if i == 4 {
                a.je(fail)?;
            } else {
                a.jne(fail)?;
            }
        }
        if let Some(notes) = notes {
            a.cmp(selects, notes)?;
            a.jne(fail)?;
        }
    }
    a.xor(ebx, ebx)?;
    a.set_label(&mut fail)?;
    a.push(ebx)?;
    a.call(dword_ptr(iat[0][0] as u64))?;

    let code_bytes = a.assemble((BASE + code) as u64)?;
    let rva = image.section(
        ".text",
        &code_bytes,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    assert_eq!(rva, code);
    image.entry(rva);
    Ok(image.build())
}
