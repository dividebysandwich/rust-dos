//! What is erased as a child window is shown, before the call that shows it
//! returns. On Windows 98 SE a parent with WS_CLIPCHILDREN has the child
//! erased then (WM_NCPAINT and WM_ERASEBKGND), and the child's own children
//! if the child has the style too. In a parent without it, the parent is
//! erased under the child, and the child waits for its BeginPaint, after
//! the parent's WM_PAINT (fixtures/probe-setredraw-children and
//! fixtures/probe-shown-child-erase). Visual Basic 3 validates a form it
//! just showed with WM_SETREDRAW FALSE to its MDI client, so the erase at
//! once is all the form gets (Mordor, #3901). The Tower II's settings page
//! draws its controls in WM_ERASEBKGND, and its dialog paints over the page
//! afterwards. The program is a PE file made with rust-dos-pe's builder,
//! its code assembled with iced. It sets a bit of its exit code for each
//! check that passes.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

type Asm = Result<(), IcedError>;

const KERNEL32: &[&str] = &["ExitProcess"];
const USER32: &[&str] = &[
    "RegisterClassA",
    "CreateWindowExA",
    "DefWindowProcA",
    "ShowWindow",
    "InvalidateRect",
    "UpdateWindow",
];

const WM_ERASEBKGND: i32 = 0x14;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const SW_SHOW: u32 = 5;

/// The data: the class's name, its WNDCLASS, the erases counted, the
/// parent window, the parent's erases counted, and that count as the last
/// other window was erased.
const NAME: u32 = 0x00;
const CLASS: u32 = 0x20;
const ERASES: u32 = 0x60;
const PARENT: u32 = 0x64;
const PARENT_ERASES: u32 = 0x68;
const PARENT_SEEN: u32 = 0x6c;

/// The bits of the exit code. CREATED: a visible child was erased within
/// its CreateWindowEx, or not, as `Case::created` says. NOT_WHILE_HIDDEN: a
/// visible child made in a hidden one wasn't erased. SHOWN: that hidden
/// child shown was erased within ShowWindow with its child, or not, as
/// `Case::shown` says. PAINTED: UpdateWindow of the parent erased the rest,
/// each window once. PARENT_ERASED: the parent was erased in the ShowWindow if it
/// has no WS_CLIPCHILDREN, though it was painted before. PARENT_FIRST: a
/// parent with an erase pending was erased before the child shown in it.
const CREATED: u32 = 1;
const SHOWN: u32 = 2;
const NOT_WHILE_HIDDEN: u32 = 4;
const PARENT_FIRST: u32 = 8;
const PAINTED: u32 = 16;
const PARENT_ERASED: u32 = 32;

/// The styles of the parent and of the child shown in it, and how many
/// windows are erased at once as a visible child is made and as the hidden
/// one, which has a visible child of its own, is shown.
struct Case {
    parent: u32,
    child: u32,
    created: i32,
    shown: i32,
}

/// The program: the window procedure counts the WM_ERASEBKGND of the
/// parent and of the other windows apart, and the main code makes the
/// windows and checks the counts.
fn program(case: &Case) -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[NAME as usize..][..10].copy_from_slice(b"ShowErase\0");
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let (kernel32, user32) = (list(KERNEL32), list(USER32));
    let iat = b
        .imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let import = |name: &str| {
        let names = [KERNEL32, USER32].concat();
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(iat[i] as u64)
    };
    let var = |o: u32| dword_ptr((at + o) as u64);
    let code_rva = b.next_rva();
    let start = BASE + code_rva;
    // The window procedure, first in the code.
    let mut a = CodeAssembler::new(32).unwrap();
    let mut other = a.create_label();
    let mut kid = a.create_label();
    a.cmp(dword_ptr(esp + 8), WM_ERASEBKGND).unwrap();
    a.jne(other).unwrap();
    a.mov(eax, dword_ptr(esp + 4)).unwrap();
    a.cmp(eax, var(PARENT)).unwrap();
    a.jne(kid).unwrap();
    a.inc(var(PARENT_ERASES)).unwrap();
    a.jmp(other).unwrap();
    a.set_label(&mut kid).unwrap();
    a.inc(var(ERASES)).unwrap();
    a.mov(ecx, var(PARENT_ERASES)).unwrap();
    a.mov(var(PARENT_SEEN), ecx).unwrap();
    a.set_label(&mut other).unwrap();
    a.jmp(import("DefWindowProcA")).unwrap();
    let mut code = a.assemble(start as u64).unwrap();
    let main = start + code.len() as u32;
    let call = |a: &mut CodeAssembler, name: &str, args: &[u32]| -> Asm {
        for &v in args.iter().rev() {
            a.push(v as i32)?;
        }
        a.call(import(name))
    };
    // A window of the class: a 50x50 child at `x`, 10 of `parent`.
    let window = |a: &mut CodeAssembler, style: u32, x: u32, parent: AsmRegister32| -> Asm {
        for v in [0, 0, 0, 0, 50, 50, 10, x, style, 0, at + NAME, 0].iter() {
            a.push(*v as i32)?;
        }
        a.mov(dword_ptr(esp + 32), parent)?;
        a.call(import("CreateWindowExA"))
    };
    let check = |a: &mut CodeAssembler, count: i32, bit: u32| -> Asm {
        let mut no = a.create_label();
        a.cmp(var(ERASES), count)?;
        a.jne(no)?;
        a.or(ebx, bit as i32)?;
        a.set_label(&mut no)?;
        a.mov(var(ERASES), 0)
    };
    let body = |a: &mut CodeAssembler| -> Asm {
        a.xor(ebx, ebx)?;
        a.mov(var(CLASS + 4), start as i32)?;
        a.mov(var(CLASS + 16), BASE as i32)?;
        a.mov(var(CLASS + 36), (at + NAME) as i32)?;
        call(a, "RegisterClassA", &[at + CLASS])?;
        let parent = [
            0,
            at + NAME,
            0,
            WS_POPUP | WS_VISIBLE | case.parent,
            0,
            0,
            200,
            200,
            0,
            0,
            0,
            0,
        ];
        call(a, "CreateWindowExA", &parent)?;
        a.mov(var(PARENT), eax)?;
        a.mov(esi, eax)?;
        a.mov(var(ERASES), 0)?;
        // A visible child.
        window(a, WS_CHILD | WS_VISIBLE, 10, esi)?;
        check(a, case.created, CREATED)?;
        a.push(esi)?;
        a.call(import("UpdateWindow"))?;
        a.mov(var(ERASES), 0)?;
        // A hidden child with a visible child of its own, neither erased
        // as they are made, then shown.
        window(a, WS_CHILD | case.child, 70, esi)?;
        a.mov(edi, eax)?;
        window(a, WS_CHILD | WS_VISIBLE, 5, edi)?;
        check(a, 0, NOT_WHILE_HIDDEN)?;
        a.mov(var(PARENT_ERASES), 0)?;
        a.push(SW_SHOW as i32)?;
        a.push(edi)?;
        a.call(import("ShowWindow"))?;
        check(a, case.shown, SHOWN)?;
        let mut no = a.create_label();
        a.cmp(var(PARENT_ERASES), 1)?;
        a.jne(no)?;
        a.or(ebx, PARENT_ERASED as i32)?;
        a.set_label(&mut no)?;
        a.push(esi)?;
        a.call(import("UpdateWindow"))?;
        check(a, 2 - case.shown, PAINTED)?;
        // The parent invalidated to be erased, then a hidden child shown.
        a.push(1)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(import("InvalidateRect"))?;
        a.mov(var(PARENT_ERASES), 0)?;
        a.mov(var(PARENT_SEEN), 0)?;
        window(a, WS_CHILD, 130, esi)?;
        a.push(SW_SHOW as i32)?;
        a.push(eax)?;
        a.call(import("ShowWindow"))?;
        let mut no = a.create_label();
        a.cmp(var(PARENT_SEEN), 1)?;
        a.jne(no)?;
        a.or(ebx, PARENT_FIRST as i32)?;
        a.set_label(&mut no)?;
        a.push(ebx)?;
        a.call(import("ExitProcess"))
    };
    let mut a = CodeAssembler::new(32).unwrap();
    body(&mut a).unwrap();
    code.extend(a.assemble(main as u64).unwrap());
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(main - BASE);
    b.build()
}

/// Run `program` as T.EXE on the built-in Windows to its end: its exit
/// code.
fn run(test: &str, program: Vec<u8>) -> u8 {
    let dir = PathBuf::from("target/test_win32_show_erase").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), program).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(&cpu);
            return cpu.errorlevel;
        }
    }
    panic!("the program didn't end");
}

#[test]
fn a_child_of_a_parent_that_clips_it_is_erased_as_it_is_shown() {
    let all = CREATED | SHOWN | NOT_WHILE_HIDDEN | PARENT_FIRST | PAINTED;
    let case = |child, shown| Case {
        parent: WS_CLIPCHILDREN,
        child,
        created: 1,
        shown,
    };
    assert_eq!(run("clips", program(&case(0, 1))) as u32, all);
    let both = program(&case(WS_CLIPCHILDREN, 2));
    assert_eq!(run("both_clip", both) as u32, all);
}

#[test]
fn a_child_of_a_parent_that_draws_under_it_waits_for_its_beginpaint() {
    let all = CREATED | SHOWN | NOT_WHILE_HIDDEN | PAINTED | PARENT_ERASED;
    for child in [0, WS_CLIPCHILDREN] {
        let case = Case {
            parent: 0,
            child,
            created: 0,
            shown: 0,
        };
        assert_eq!(run("no_clip", program(&case)) as u32, all, "{child:x}");
    }
}
