//! A list box with room for only a part of its last row. Windows 98 SE
//! clips what it draws to the client area, scrolls the item that
//! LB_SETCURSEL picks wholly into view, and gives a list with LBS_NOSEL a
//! current item too (fixtures/probe-listbox-partial-row). The Tower II's
//! list of plugins drew its last row over the dialog under it. The program
//! is a PE file made with rust-dos-pe's builder, its code assembled with
//! iced. It ends with the number of the first check that fails, or 0.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const KERNEL32: &[&str] = &["ExitProcess"];
const USER32: &[&str] = &[
    "RegisterClassA",
    "CreateWindowExA",
    "DefWindowProcA",
    "UpdateWindow",
    "SendMessageA",
    "GetDC",
];
const GDI32: &[&str] = &[
    "CreateCompatibleDC",
    "CreateCompatibleBitmap",
    "GetStockObject",
    "SelectObject",
    "GetPixel",
];

const WM_MEASUREITEM: i32 = 0x2C;
const WM_MOUSEMOVE: u32 = 0x200;
const WM_LBUTTONDOWN: u32 = 0x201;
const WM_LBUTTONUP: u32 = 0x202;
const WM_PRINTCLIENT: u32 = 0x318;
const LB_ADDSTRING: u32 = 0x180;
const LB_SETSEL: u32 = 0x185;
const LB_SETCURSEL: u32 = 0x186;
const LB_GETSEL: u32 = 0x187;
const LB_GETCURSEL: u32 = 0x188;
const LB_GETTOPINDEX: u32 = 0x18E;
const LB_SETCOLUMNWIDTH: u32 = 0x195;
const LB_SETTOPINDEX: u32 = 0x197;
const LB_SETCARETINDEX: u32 = 0x19E;
const LB_GETITEMHEIGHT: u32 = 0x1A1;
const LBS_MULTIPLESEL: u32 = 0x0008;
const LBS_EXTENDEDSEL: u32 = 0x0800;
const LBS_MULTICOLUMN: u32 = 0x0200;
const LBS_OWNERDRAWVARIABLE: u32 = 0x0020;
const LBS_OWNERDRAWFIXED: u32 = 0x0010;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
const LBS_NOSEL: u32 = 0x4000;
const WS_CHILD_VISIBLE: u32 = 0x5000_0000;
const WS_POPUP_VISIBLE: u32 = 0x9000_0000;
const ANSI_FIXED_FONT: u32 = 11;
const WHITE: u32 = 0xFF_FFFF;

/// The data: the class's names, an item's text, the WNDCLASS, the item
/// that WM_MEASUREITEM asked for, and the program's handles.
const NAME: u32 = 0x00;
const LISTBOX: u32 = 0x10;
const TEXT: u32 = 0x20;
const CLASS: u32 = 0x30;
const MEASURED: u32 = 0x60;
const PARENT: u32 = 0x64;
const LIST: u32 = 0x68;
const DC: u32 = 0x6C;
const MEMORY_DC: u32 = 0x70;
const BITMAP: u32 = 0x74;
const FONT: u32 = 0x78;

fn point(x: u32, y: u32) -> u32 {
    y << 16 | x
}

/// An argument of a call: a number, or the value of a variable.
#[derive(Clone, Copy)]
enum Arg {
    N(u32),
    Var(u32),
}
use Arg::{N, Var};

struct Code {
    a: CodeAssembler,
    iat: Vec<u32>,
    data: u32,
    checks: i32,
}

impl Code {
    fn new(iat: &[u32], data: u32) -> Code {
        Code {
            a: CodeAssembler::new(32).unwrap(),
            iat: iat.to_vec(),
            data,
            checks: 0,
        }
    }

    fn import(&self, name: &str) -> AsmMemoryOperand {
        let names = [KERNEL32, USER32, GDI32].concat();
        let i = names.iter().position(|n| *n == name).unwrap();
        dword_ptr(self.iat[i] as u64)
    }

    fn var(&self, o: u32) -> AsmMemoryOperand {
        dword_ptr((self.data + o) as u64)
    }

    fn call(&mut self, name: &str, args: &[Arg]) {
        for arg in args.iter().rev() {
            match *arg {
                N(n) => self.a.push(n as i32).unwrap(),
                Var(o) => self.a.push(self.var(o)).unwrap(),
            }
        }
        self.a.call(self.import(name)).unwrap();
    }

    /// Keep the last call's result in the variable `to`.
    fn keep(&mut self, to: u32) {
        self.a.mov(self.var(to), eax).unwrap();
    }

    /// End with this check's number unless EAX is `value`, or with
    /// `same` false, if it is.
    fn check(&mut self, value: u32, same: bool) {
        self.checks += 1;
        let mut ok = self.a.create_label();
        self.a.cmp(eax, value as i32).unwrap();
        if same {
            self.a.je(ok).unwrap();
        } else {
            self.a.jne(ok).unwrap();
        }
        let n = self.checks as u32;
        self.call("ExitProcess", &[N(n)]);
        self.a.set_label(&mut ok).unwrap();
        self.a.zero_bytes().unwrap();
    }

    fn send(&mut self, msg: u32, wp: u32, lp: u32) {
        self.call("SendMessageA", &[Var(LIST), N(msg), N(wp), N(lp)]);
    }

    /// A list box of 100 by 40 pixels with ten items, each 16 high in the
    /// system font: two rows and a half.
    fn list(&mut self, style: u32) {
        self.list_of(style, 100, 40);
    }

    /// `list` of another size.
    fn list_of(&mut self, style: u32, width: u32, height: u32) {
        let (name, text) = (self.data + LISTBOX, self.data + TEXT);
        let style = WS_CHILD_VISIBLE | LBS_NOINTEGRALHEIGHT | style;
        let place = [N(style), N(0), N(0), N(width), N(height)];
        let mut args = vec![N(0), N(name), N(0)];
        args.extend(place);
        args.extend([Var(PARENT), N(5), N(BASE), N(0)]);
        self.call("CreateWindowExA", &args);
        self.keep(LIST);
        for _ in 0..10 {
            self.send(LB_ADDSTRING, 0, text);
        }
    }

    fn top_row(&mut self, expected: u32) {
        self.send(LB_GETTOPINDEX, 0, 0);
        self.check(expected, true);
    }

    fn parent(&mut self) {
        let name = self.data + NAME;
        let size = [N(0), N(0), N(200), N(200)];
        let mut args = vec![N(0), N(name), N(0), N(WS_POPUP_VISIBLE)];
        args.extend(size);
        args.extend([N(0), N(0), N(BASE), N(0)]);
        self.call("CreateWindowExA", &args);
        self.keep(PARENT);
    }
}

/// The program with the checks `body` writes.
fn program(body: impl Fn(&mut Code)) -> Vec<u8> {
    let mut data = vec![0u8; 0x100];
    data[NAME as usize..][..8].copy_from_slice(b"Partial\0");
    data[LISTBOX as usize..][..8].copy_from_slice(b"LISTBOX\0");
    data[TEXT as usize..][..5].copy_from_slice(b"Item\0");
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let iat = b
        .imports(&[
            ("KERNEL32.DLL", &list(KERNEL32)),
            ("USER32.DLL", &list(USER32)),
            ("GDI32.DLL", &list(GDI32)),
        ])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let code_rva = b.next_rva();
    let start = BASE + code_rva;
    // The parent's window procedure, first in the code: rows of 15 pixels.
    let mut c = Code::new(&iat, at);
    let mut other = c.a.create_label();
    c.a.cmp(dword_ptr(esp + 8), WM_MEASUREITEM).unwrap();
    c.a.jne(other).unwrap();
    c.a.mov(eax, dword_ptr(esp + 16)).unwrap();
    c.a.mov(ecx, dword_ptr(eax + 8)).unwrap();
    c.a.mov(c.var(MEASURED), ecx).unwrap();
    c.a.mov(dword_ptr(eax + 16), 15).unwrap();
    c.a.set_label(&mut other).unwrap();
    c.a.jmp(c.import("DefWindowProcA")).unwrap();
    let mut code = c.a.assemble(start as u64).unwrap();
    let main = start + code.len() as u32;
    let mut c = Code::new(&iat, at);
    c.a.mov(c.var(CLASS + 4), start as i32).unwrap();
    c.a.mov(c.var(CLASS + 16), BASE as i32).unwrap();
    // The class's brush: COLOR_BTNFACE + 1.
    c.a.mov(c.var(CLASS + 28), 16).unwrap();
    c.a.mov(c.var(CLASS + 36), (at + NAME) as i32).unwrap();
    c.a.mov(c.var(MEASURED), 77).unwrap();
    c.call("RegisterClassA", &[N(at + CLASS)]);
    c.parent();
    body(&mut c);
    c.call("ExitProcess", &[N(0)]);
    code.extend(c.a.assemble(main as u64).unwrap());
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(main - BASE);
    b.build()
}

/// Run `program` as T.EXE on the built-in Windows to its end: its exit
/// code.
fn run(test: &str, program: Vec<u8>) -> u8 {
    let dir = PathBuf::from("target/test_win32_listbox_partial_row").join(test);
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
fn a_list_box_draws_no_part_of_its_last_row_under_itself() {
    let program = program(|c| {
        c.list(0);
        c.call("UpdateWindow", &[Var(PARENT)]);
        c.call("UpdateWindow", &[Var(LIST)]);
        c.call("GetDC", &[Var(PARENT)]);
        c.keep(DC);
        // 1: the third row shows down to the list's last line.
        c.call("GetPixel", &[Var(DC), N(60), N(39)]);
        c.check(WHITE, true);
        // 2: its other half isn't drawn on the parent.
        c.call("GetPixel", &[Var(DC), N(60), N(44)]);
        c.check(WHITE, false);
    });
    assert_eq!(run("paint", program), 0);
}

#[test]
fn a_dc_given_to_a_list_box_keeps_its_clipping_and_gets_its_font_back() {
    let program = program(|c| {
        c.list(0);
        c.call("GetDC", &[Var(PARENT)]);
        c.keep(DC);
        c.call("CreateCompatibleDC", &[Var(DC)]);
        c.keep(MEMORY_DC);
        c.call("CreateCompatibleBitmap", &[Var(DC), N(100), N(100)]);
        c.keep(BITMAP);
        c.call("SelectObject", &[Var(MEMORY_DC), Var(BITMAP)]);
        c.call("GetStockObject", &[N(ANSI_FIXED_FONT)]);
        c.keep(FONT);
        c.call("SelectObject", &[Var(MEMORY_DC), Var(FONT)]);
        c.call(
            "SendMessageA",
            &[Var(LIST), N(WM_PRINTCLIENT), Var(MEMORY_DC), N(4)],
        );
        // 1: the list is drawn. 2: GetPixel fails outside the clipping.
        c.call("GetPixel", &[Var(MEMORY_DC), N(60), N(39)]);
        c.check(WHITE, true);
        c.call("GetPixel", &[Var(MEMORY_DC), N(60), N(44)]);
        c.check(u32::MAX, true);
        // 3: the font that was in the DC is in it again.
        c.call("SelectObject", &[Var(MEMORY_DC), Var(FONT)]);
        c.a.sub(eax, c.var(FONT)).unwrap();
        c.check(0, true);
    });
    assert_eq!(run("given_dc", program), 0);
}

#[test]
fn lb_setcursel_scrolls_the_item_wholly_into_view() {
    let program = program(|c| {
        // 1, 2: row 2 shows in part at the end of the list.
        c.list(0);
        c.send(LB_SETCURSEL, 2, 0);
        c.check(2, true);
        c.top_row(1);
        // 3: an item further down.
        c.send(LB_SETCURSEL, 7, 0);
        c.top_row(6);
        // 4 to 6: LBS_NOSEL's list takes it as well.
        c.list(LBS_NOSEL);
        c.send(LB_SETCURSEL, 7, 0);
        c.check(7, true);
        c.send(LB_GETCURSEL, 0, 0);
        c.check(7, true);
        c.top_row(6);
        // 7, 8: an LBS_NOSEL list tells which item is current.
        c.send(LB_GETSEL, 7, 0);
        c.check(1, true);
        c.send(LB_GETSEL, 6, 0);
        c.check(0, true);
        // 9, 10: LB_SETCARETINDEX with TRUE is content with a part of the
        // row.
        c.list(LBS_MULTIPLESEL);
        c.send(LB_SETCARETINDEX, 2, 1);
        c.top_row(0);
        c.send(LB_SETCARETINDEX, 7, 1);
        c.top_row(5);
        // 11: with FALSE it isn't.
        c.send(LB_SETCARETINDEX, 8, 0);
        c.top_row(7);
    });
    assert_eq!(run("setcursel", program), 0);
}

#[test]
fn an_item_that_has_the_caret_scrolls_into_view_again() {
    let program = program(|c| {
        // 1: item 0 has the caret from the start.
        c.list(0);
        c.send(LB_SETTOPINDEX, 5, 0);
        c.send(LB_SETCURSEL, 0, 0);
        c.top_row(0);
        // 2, 3: row 2 is content with a part of the list, then isn't.
        c.list(LBS_EXTENDEDSEL);
        c.send(LB_SETSEL, 1, 2);
        c.top_row(0);
        c.send(LB_SETCARETINDEX, 2, 0);
        c.top_row(1);
    });
    assert_eq!(run("again", program), 0);
}

#[test]
fn a_part_of_an_item_is_enough_in_columns_and_rows_of_any_height() {
    let program = program(|c| {
        // Columns of 150 pixels with two items, the list 100 wide: item 5
        // is in the third one, which comes to the front.
        c.list(LBS_MULTIPLESEL | LBS_MULTICOLUMN);
        c.send(LB_SETCARETINDEX, 1, 1);
        c.top_row(0);
        c.send(LB_SETCARETINDEX, 5, 1);
        c.top_row(4);
        // Two columns of 50 pixels fill the list. The one after them is
        // shown enough for TRUE, and the last whole one for FALSE.
        c.list(LBS_MULTIPLESEL | LBS_MULTICOLUMN);
        c.send(LB_SETCOLUMNWIDTH, 50, 0);
        c.send(LB_SETCARETINDEX, 5, 1);
        c.top_row(0);
        c.send(LB_SETCARETINDEX, 5, 0);
        c.top_row(2);
        // Rows of 15 pixels: row 2 shows in part, row 4 comes wholly into
        // view.
        c.list(LBS_MULTIPLESEL | LBS_OWNERDRAWVARIABLE);
        c.send(LB_SETCARETINDEX, 2, 1);
        c.top_row(0);
        c.send(LB_SETCARETINDEX, 4, 1);
        c.top_row(3);
    });
    assert_eq!(run("columns", program), 0);
}

#[test]
fn a_drag_out_of_a_list_scrolls_a_row_or_a_column_each_time() {
    let program = program(|c| {
        // Two whole rows and a part of one, then two whole rows.
        for height in [40, 32] {
            c.list_of(0, 100, height);
            c.send(WM_LBUTTONDOWN, 1, point(10, 20));
            // Of ten items, 8 and 9 show in the end.
            for top in (1..=8).chain([8]) {
                c.send(WM_MOUSEMOVE, 1, point(10, 45));
                c.top_row(top);
                c.send(LB_GETCURSEL, 0, 0);
                c.check((top + 2).min(9), true);
            }
            for top in [7, 6] {
                c.send(WM_MOUSEMOVE, 1, point(10, 0xFFFB));
                c.top_row(top);
                c.send(LB_GETCURSEL, 0, 0);
                c.check(top, true);
            }
            c.send(WM_LBUTTONUP, 0, point(10, 45));
        }
        // Columns of two items, one whole and a part of another.
        c.list_of(LBS_MULTICOLUMN, 100, 40);
        c.send(LB_SETCOLUMNWIDTH, 80, 0);
        c.send(WM_LBUTTONDOWN, 1, point(10, 20));
        for top in [2, 4, 6, 8, 8] {
            c.send(WM_MOUSEMOVE, 1, point(105, 20));
            c.top_row(top);
            c.send(LB_GETCURSEL, 0, 0);
            c.check((top + 3).min(9), true);
        }
        for top in [6, 4] {
            c.send(WM_MOUSEMOVE, 1, point(0xFFFB, 20));
            c.top_row(top);
            c.send(LB_GETCURSEL, 0, 0);
            c.check(top + 1, true);
        }
        c.send(WM_LBUTTONUP, 0, point(105, 20));
        // Columns of 150 pixels: none is whole.
        c.list(LBS_MULTICOLUMN);
        c.send(WM_LBUTTONDOWN, 1, point(10, 20));
        for top in [2, 4, 6, 8, 8] {
            c.send(WM_MOUSEMOVE, 1, point(105, 20));
            c.top_row(top);
            c.send(LB_GETCURSEL, 0, 0);
            c.check(top + 1, true);
        }
        c.send(WM_LBUTTONUP, 0, point(105, 20));
        // Rows of any height, here two whole ones of 15 pixels.
        c.list(LBS_OWNERDRAWVARIABLE);
        c.send(WM_LBUTTONDOWN, 1, point(10, 20));
        for top in (1..=8).chain([8]) {
            c.send(WM_MOUSEMOVE, 1, point(10, 45));
            c.top_row(top);
            c.send(LB_GETCURSEL, 0, 0);
            c.check((top + 2).min(9), true);
        }
        c.send(WM_LBUTTONUP, 0, point(10, 45));
    });
    assert_eq!(run("drag", program), 0);
}

#[test]
fn an_owner_drawn_list_measures_item_0() {
    let program = program(|c| {
        c.list(LBS_OWNERDRAWFIXED);
        // 1: the item asked for. 2: the owner's answer.
        c.a.mov(eax, c.var(MEASURED)).unwrap();
        c.check(0, true);
        c.send(LB_GETITEMHEIGHT, 0, 0);
        c.check(15, true);
    });
    assert_eq!(run("measure", program), 0);
}
