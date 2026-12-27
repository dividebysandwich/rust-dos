//! ScrollWindow and what it can't copy: what a window above covers, and
//! what still waits to be painted, isn't copied but left to paint, and
//! the children move with their pictures and paint nothing. Windows 98 SE
//! does so (fixtures/probe-scroll-covered). The map of Battleground:
//! Ardennes kept copies of its floating toolbar as it scrolled. The
//! programs are PE files made with rust-dos-pe's builder, their code
//! assembled with iced. The exit code has a bit for each check that
//! passes.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const IMPORTS: &[(&str, &[&str])] = &[
    ("KERNEL32.DLL", &["ExitProcess"]),
    (
        "USER32.DLL",
        &[
            "RegisterClassA",
            "CreateWindowExA",
            "DefWindowProcA",
            "ValidateRect",
            "InvalidateRect",
            "GetDC",
            "ScrollWindow",
            "ScrollWindowEx",
            "ScrollDC",
            "CreateCaret",
            "SetCaretPos",
            "ShowCaret",
            "GetCaretPos",
            "DestroyCaret",
            "ShowWindow",
            "SetWindowPos",
            "GetUpdateRgn",
            "GetUpdateRect",
            "GetWindowRect",
        ],
    ),
    (
        "GDI32.DLL",
        &[
            "PatBlt",
            "SetPixel",
            "GetPixel",
            "CreateRectRgn",
            "PtInRegion",
            "GetRgnBox",
            "SetViewportOrgEx",
            "SetWindowOrgEx",
            "SetMapMode",
            "SetViewportExtEx",
            "SetWindowExtEx",
        ],
    ),
];

const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WHITENESS: u32 = 0x00FF_0062;
const BLACKNESS: u32 = 0x0000_0042;
const WHITE: u32 = 0x00FF_FFFF;
const BLACK: u32 = 0;
const RED: u32 = 0xFF;
const SW_SCROLLCHILDREN: i32 = 1;
const SW_INVALIDATE: i32 = 2;

/// The data: the class and its name, a rectangle, the handles, and how
/// often a window got WM_MOVE and WM_WINDOWPOSCHANGING.
const CLASS: u32 = 0x00;
const NAME: u32 = 0x30;
const RECT: u32 = 0x40;
const TOP: u32 = 0x50;
const OTHER: u32 = 0x54;
const TOP_DC: u32 = 0x58;
const OTHER_DC: u32 = 0x5C;
const REGION: u32 = 0x60;
const MOVES: u32 = 0x64;
const PLACINGS: u32 = 0x68;

/// An argument of a call: a number, or a variable's value.
#[derive(Clone, Copy)]
enum Arg {
    N(i32),
    Var(u32),
    At(u32),
}
use Arg::{At, N, Var};

struct Guest {
    a: CodeAssembler,
    iat: Vec<u32>,
    data: u32,
}

impl Guest {
    fn import(&self, name: &str) -> AsmMemoryOperand {
        let mut names = IMPORTS.iter().flat_map(|(_, names)| names.iter());
        dword_ptr(self.iat[names.position(|n| *n == name).unwrap()] as u64)
    }

    fn var(&self, offset: u32) -> AsmMemoryOperand {
        dword_ptr((self.data + offset) as u64)
    }

    fn call(&mut self, name: &str, args: &[Arg]) {
        for &arg in args.iter().rev() {
            match arg {
                N(v) => self.a.push(v),
                Var(o) => self.a.push(self.var(o)),
                At(o) => self.a.push((self.data + o) as i32),
            }
            .unwrap();
        }
        self.a.call(self.import(name)).unwrap();
    }

    fn keep(&mut self, offset: u32) {
        self.a.mov(self.var(offset), eax).unwrap();
    }

    /// Set `bit` if the last call's result is `value`.
    fn check(&mut self, bit: u32, value: u32) {
        let mut no = self.a.create_label();
        self.a.cmp(eax, value as i32).unwrap();
        self.a.jne(no).unwrap();
        self.a.or(ebx, 1 << bit).unwrap();
        self.a.set_label(&mut no).unwrap();
        self.a.nop().unwrap();
    }

    fn pixel(&mut self, bit: u32, x: i32, y: i32, color: u32) {
        self.call("GetPixel", &[Var(TOP_DC), N(x), N(y)]);
        self.check(bit, color);
    }

    fn waits(&mut self, bit: u32, x: i32, y: i32, expected: bool) {
        self.call("PtInRegion", &[Var(REGION), N(x), N(y)]);
        self.check(bit, expected as u32);
    }

    /// A window filled with one colour that has nothing to paint, and its
    /// DC.
    fn window(&mut self, style: u32, place: [i32; 4], parent: Arg, to: [u32; 2], fill: u32) {
        let [x, y, w, h] = place;
        let style = N((style | WS_VISIBLE) as i32);
        let (none, name) = (N(0), At(NAME));
        let args = [
            none,
            name,
            none,
            style,
            N(x),
            N(y),
            N(w),
            N(h),
            parent,
            none,
            none,
            none,
        ];
        self.call("CreateWindowExA", &args);
        self.keep(to[0]);
        self.call("ValidateRect", &[Var(to[0]), none]);
        self.call("GetDC", &[Var(to[0])]);
        self.keep(to[1]);
        let fill = N(fill as i32);
        self.call("PatBlt", &[Var(to[1]), none, none, N(w), N(h), fill]);
    }

    /// Set the four numbers at RECT.
    fn rect(&mut self, sides: [i32; 4]) {
        for (at, v) in (RECT..).step_by(4).zip(sides) {
            self.a.mov(self.var(at), v).unwrap();
        }
    }

    /// ScrollWindowEx by `by` with the rectangle at RECT, or without one.
    fn scroll_ex(&mut self, by: [i32; 2], rect: Arg, flags: i32) {
        let [across, down] = by.map(N);
        let (top, none) = (Var(TOP), N(0));
        let args = [top, across, down, rect, none, none, none, N(flags)];
        self.call("ScrollWindowEx", &args);
    }

    fn scroll(&mut self, by: i32) {
        self.call("ScrollWindow", &[Var(TOP), N(by), N(0), N(0), N(0)]);
        self.call("CreateRectRgn", &[N(0), N(0), N(0), N(0)]);
        self.keep(REGION);
        self.call("GetUpdateRgn", &[Var(TOP), Var(REGION), N(0)]);
    }
}

/// The errorlevel of a program with a white popup of 200 by 100 pixels at
/// the desktop's corner, and then `body`.
fn run(name: &str, body: impl Fn(&mut Guest)) -> u8 {
    run_class(name, 0, body)
}

/// `run` with a class of the style `style`.
fn run_class(name: &str, style: u32, body: impl Fn(&mut Guest)) -> u8 {
    let mut data = vec![0u8; 0x100];
    data[CLASS as usize..][..4].copy_from_slice(&style.to_le_bytes());
    data[NAME as usize..][..7].copy_from_slice(b"SCROLL\0");
    let mut b = Builder::exe(BASE);
    let lists: Vec<(&str, Vec<Imp>)> = IMPORTS
        .iter()
        .map(|(dll, names)| (*dll, names.iter().map(|n| Imp::Name(n)).collect()))
        .collect();
    let lists: Vec<(&str, &[Imp])> = lists.iter().map(|(dll, l)| (*dll, &l[..])).collect();
    let iat = b.imports(&lists).concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let at = BASE + b.section(".data", &data, flags);
    let code_rva = b.next_rva();
    let a = CodeAssembler::new(32).unwrap();
    let mut g = Guest { a, iat, data: at };
    let mut start = g.a.create_label();
    g.a.call(start).unwrap();
    // The window procedure.
    for (message, count) in [(0x0003, MOVES), (0x0046, PLACINGS)] {
        let mut other = g.a.create_label();
        g.a.cmp(dword_ptr(esp + 8), message).unwrap();
        g.a.jne(other).unwrap();
        g.a.inc(g.var(count)).unwrap();
        g.a.set_label(&mut other).unwrap();
        g.a.nop().unwrap();
    }
    g.a.jmp(g.import("DefWindowProcA")).unwrap();
    g.a.set_label(&mut start).unwrap();
    g.a.pop(eax).unwrap();
    g.keep(CLASS + 4);
    g.a.mov(g.var(CLASS + 16), BASE as i32).unwrap();
    g.a.mov(g.var(CLASS + 36), (at + NAME) as i32).unwrap();
    g.a.xor(ebx, ebx).unwrap();
    g.call("RegisterClassA", &[At(CLASS)]);
    let place = [0, 0, 200, 100];
    g.window(WS_POPUP, place, N(0), [TOP, TOP_DC], WHITENESS);
    body(&mut g);
    g.a.push(ebx).unwrap();
    g.a.call(g.import("ExitProcess")).unwrap();
    let code = g.a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);

    let dir = PathBuf::from(format!("target/test_win32_scroll_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("T.EXE"), b.build()).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            return cpu.errorlevel;
        }
    }
    panic!("the program didn't end");
}

/// A black popup covers 100 to 140 across, 20 to 60 down. Scrolled left by
/// 30, the window has no picture for 70 to 100 there: what was at 100 to
/// 130 is under the popup.
#[test]
fn a_window_above_is_not_copied() {
    let bits = run("covered", |g| {
        let place = [100, 20, 40, 40];
        g.window(WS_POPUP, place, N(0), [OTHER, OTHER_DC], BLACKNESS);
        g.call("SetPixel", &[Var(TOP_DC), N(60), N(30), N(RED as i32)]);
        g.scroll(-30);
        g.pixel(0, 85, 30, WHITE);
        g.pixel(1, 30, 30, RED);
        g.waits(2, 85, 30, true);
        g.waits(3, 185, 30, true);
        g.waits(4, 60, 30, false);
        g.waits(5, 85, 80, false);
    });
    assert_eq!(bits, 0b11_1111, "{bits:#08b}");
}

/// A black child at 50 to 90 across goes to 70 to 110 with its picture. It
/// gets WM_MOVE and no WM_WINDOWPOSCHANGING, and neither it nor its parent
/// has anything to paint there.
#[test]
fn a_child_moves_with_its_picture() {
    let bits = run("child", |g| {
        let place = [50, 20, 40, 40];
        g.window(WS_CHILD, place, Var(TOP), [OTHER, OTHER_DC], BLACKNESS);
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        for count in [MOVES, PLACINGS] {
            g.a.mov(g.var(count), 0).unwrap();
        }
        g.scroll(20);
        g.pixel(0, 100, 30, BLACK);
        g.pixel(1, 60, 30, WHITE);
        g.waits(2, 100, 30, false);
        g.waits(3, 10, 30, true);
        g.call("GetUpdateRect", &[Var(OTHER), N(0), N(0)]);
        g.check(4, 0);
        g.call("GetWindowRect", &[Var(OTHER), At(RECT)]);
        g.a.mov(eax, g.var(RECT)).unwrap();
        g.check(5, 70);
        g.a.mov(eax, g.var(MOVES)).unwrap();
        g.check(6, 1);
        g.a.mov(eax, g.var(PLACINGS)).unwrap();
        g.check(7, 0);
    });
    assert_eq!(bits, 0xFF, "{bits:#010b}");
}

/// The children move also where nothing can be copied: with an empty clip
/// rectangle, in a client area without height, and in a hidden window.
#[test]
fn a_child_moves_where_nothing_is_copied() {
    let bits = run("nothing", |g| {
        let place = [50, 20, 40, 40];
        g.window(WS_CHILD, place, Var(TOP), [OTHER, OTHER_DC], BLACKNESS);
        let left = |g: &mut Guest, bit, x| {
            g.call("GetWindowRect", &[Var(OTHER), At(RECT)]);
            g.a.mov(eax, g.var(RECT)).unwrap();
            g.check(bit, x);
        };
        g.rect([0; 4]);
        g.call("ScrollWindow", &[Var(TOP), N(20), N(0), N(0), At(RECT)]);
        left(g, 0, 70);
        let size = [N(0), N(0), N(200), N(0), N(0x16)];
        g.call("SetWindowPos", &[&[Var(TOP), N(0)][..], &size].concat());
        g.scroll(20);
        left(g, 1, 90);
        g.call("ShowWindow", &[Var(TOP), N(0)]);
        g.scroll(20);
        left(g, 2, 110);
    });
    assert_eq!(bits, 0b111, "{bits:#05b}");
}

/// With the DC's origin at 10, 5, ScrollDC gives the uncovered region in the
/// client area's pixels and its rectangle in the DC's units.
#[test]
fn scroll_dc_gives_pixels_and_units() {
    let bits = run("units", |g| {
        g.call("SetViewportOrgEx", &[Var(TOP_DC), N(10), N(5), N(0)]);
        g.call("CreateRectRgn", &[N(0), N(0), N(0), N(0)]);
        g.keep(REGION);
        let args = [Var(TOP_DC), N(20), N(0), N(0), N(0), Var(REGION), At(RECT)];
        g.call("ScrollDC", &args);
        for (bit, x) in [(0, -10), (2, 10)] {
            g.a.mov(eax, g.var(RECT + 4 * bit)).unwrap();
            g.check(bit / 2, x as u32);
        }
        g.call("GetRgnBox", &[Var(REGION), At(RECT)]);
        for (bit, x) in [(0, 0), (2, 20)] {
            g.a.mov(eax, g.var(RECT + 4 * bit)).unwrap();
            g.check(2 + bit / 2, x);
        }
        // With the y axis up, the top is the greater number.
        g.call("SetViewportOrgEx", &[Var(TOP_DC), N(0), N(0), N(0)]);
        g.call("SetMapMode", &[Var(TOP_DC), N(8)]);
        g.call("SetViewportExtEx", &[Var(TOP_DC), N(1), N(-1), N(0)]);
        let args = [Var(TOP_DC), N(0), N(-20), N(0), N(0), N(0), At(RECT)];
        g.call("ScrollDC", &args);
        for (bit, y) in [(1, 0), (3, -20)] {
            g.a.mov(eax, g.var(RECT + 4 * bit)).unwrap();
            g.check(4 + bit / 2, y as u32);
        }
    });
    assert_eq!(bits, 0x3F, "{bits:#08b}");
}

/// The caret isn't part of the picture that is copied, and it goes along
/// where the children do: with ScrollWindow of the whole client area, and
/// with SW_SCROLLCHILDREN, but not with ScrollWindowEx alone.
#[test]
fn the_caret_moves_with_the_children_and_is_not_copied() {
    let bits = run("caret", |g| {
        g.call("CreateCaret", &[Var(TOP), N(0), N(2), N(10)]);
        g.call("SetCaretPos", &[N(60), N(50)]);
        g.call("ShowCaret", &[Var(TOP)]);
        let at = |g: &mut Guest, bit, x| {
            g.call("GetCaretPos", &[At(RECT)]);
            g.a.mov(eax, g.var(RECT)).unwrap();
            g.check(bit, x);
        };
        g.scroll(20);
        at(g, 0, 80);
        g.scroll_ex([20, 0], N(0), SW_SCROLLCHILDREN);
        at(g, 1, 100);
        g.scroll_ex([20, 0], N(0), 0);
        at(g, 2, 100);
        g.call("DestroyCaret", &[]);
        for (bit, x) in (3..).zip([61, 81, 101, 121]) {
            g.pixel(bit, x, 55, WHITE);
        }
    });
    assert_eq!(bits, 0x7F, "{bits:#09b}");
}

/// ScrollWindow of a window with a DC of its own scrolls in that DC's
/// units: by 20 at 3 pixels to 2 units is 30 pixels, for the child too.
/// ScrollWindowEx scrolls it by pixels. By -1 it is 2 pixels to the left.
/// With the y axis up, a rectangle's top is the greater number.
#[test]
fn scroll_window_uses_the_windows_own_dc() {
    const CS_OWNDC: u32 = 0x20;
    let bits = run_class("own_dc", CS_OWNDC, |g| {
        let place = [50, 20, 40, 40];
        g.window(WS_CHILD, place, Var(TOP), [OTHER, OTHER_DC], BLACKNESS);
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        g.call("SetMapMode", &[Var(TOP_DC), N(8)]);
        g.call("SetWindowExtEx", &[Var(TOP_DC), N(2), N(2), N(0)]);
        g.call("SetViewportExtEx", &[Var(TOP_DC), N(3), N(3), N(0)]);
        g.scroll(20);
        g.waits(0, 25, 50, true);
        g.waits(1, 35, 50, false);
        let left = |g: &mut Guest, bit, x| {
            g.call("GetWindowRect", &[Var(OTHER), At(RECT)]);
            g.a.mov(eax, g.var(RECT)).unwrap();
            g.check(bit, x);
        };
        left(g, 2, 80);
        g.scroll_ex([20, 0], N(0), SW_SCROLLCHILDREN);
        left(g, 3, 100);
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        g.scroll(-1);
        left(g, 4, 98);
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        g.call("SetViewportExtEx", &[Var(TOP_DC), N(3), N(-3), N(0)]);
        for (bit, y) in [(5, [-60, -20]), (6, [-20, -60])] {
            g.rect([20, y[0], 60, y[1]]);
            let args = [Var(TOP), N(20), N(0), At(RECT), N(0)];
            g.call("ScrollWindow", &args);
            g.call("GetUpdateRect", &[Var(TOP), N(0), N(0)]);
            g.check(bit, (bit == 6) as u32);
        }
        g.call("SetViewportExtEx", &[Var(TOP_DC), N(3), N(3), N(0)]);
        // Its units are still those the program gave it.
        g.call("SetPixel", &[Var(TOP_DC), N(10), N(10), N(RED as i32)]);
        g.call("SetMapMode", &[Var(TOP_DC), N(1)]);
        g.pixel(7, 15, 15, RED);
    });
    assert_eq!(bits, 0xFF, "{bits:#010b}");
}

/// What ScrollWindow uncovers at 3 pixels to 2 units. 1 unit down is 2
/// pixels, also with a clip rectangle from unit 11, pixel 17, and so is 1
/// unit up where the y axis points up. The 100 pixels down the window are
/// 67 units, which are 101 pixels: 1 unit up uncovers 1. With the window
/// origin at unit 1, the units above it are 2 pixels and 1 in turn.
#[test]
fn a_scaled_scroll_uncovers_the_pixels_of_its_distance() {
    const CS_OWNDC: u32 = 0x20;
    let bits = run_class("scaled", CS_OWNDC, |g| {
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        g.call("SetMapMode", &[Var(TOP_DC), N(8)]);
        g.call("SetWindowExtEx", &[Var(TOP_DC), N(2), N(2), N(0)]);
        g.call("CreateRectRgn", &[N(0), N(0), N(0), N(0)]);
        g.keep(REGION);
        g.rect([0, 11, 60, 60]);
        // The window origin, the y axis, the distance, the clip rectangle,
        // and a row that is uncovered with one next to it that isn't.
        let cases = [
            (0, 3, -1, N(0), 99, 98),
            (0, 3, 1, At(RECT), 18, 19),
            (0, -3, -1, N(0), 1, 2),
            (1, -3, -1, N(0), 0, 1),
        ];
        for (bit, (org, axis, by, clip, yes, no)) in (0..).step_by(2).zip(cases) {
            g.call("SetWindowOrgEx", &[Var(TOP_DC), N(0), N(org), N(0)]);
            g.call("SetViewportExtEx", &[Var(TOP_DC), N(3), N(axis), N(0)]);
            g.call("ScrollWindow", &[Var(TOP), N(0), N(by), N(0), clip]);
            g.call("GetUpdateRgn", &[Var(TOP), Var(REGION), N(0)]);
            g.waits(bit, 5, yes, true);
            g.waits(bit + 1, 5, no, false);
            g.call("ValidateRect", &[Var(TOP), N(0)]);
        }
    });
    assert_eq!(bits, 0xFF, "{bits:#010b}");
}

/// ScrollWindow by 20 units down where 100 units are 96 pixels, in a
/// rectangle of rows 16 to 40, and rows 20 to 30 wait to be painted. The
/// distance is 19 pixels, so rows 16 to 35 are uncovered, and 39 to 49 wait
/// too.
#[test]
fn what_waits_scrolls_by_the_pixels_of_the_distance() {
    const CS_OWNDC: u32 = 0x20;
    let bits = run_class("band", CS_OWNDC, |g| {
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        g.rect([0, 20, 200, 30]);
        g.call("InvalidateRect", &[Var(TOP), At(RECT), N(0)]);
        g.call("SetMapMode", &[Var(TOP_DC), N(8)]);
        g.call("SetWindowExtEx", &[Var(TOP_DC), N(100), N(100), N(0)]);
        g.call("SetViewportExtEx", &[Var(TOP_DC), N(96), N(-96), N(0)]);
        g.rect([20, -17, 60, -42]);
        let args = [Var(TOP), N(0), N(-20), At(RECT), N(0)];
        g.call("ScrollWindow", &args);
        g.call("CreateRectRgn", &[N(0), N(0), N(0), N(0)]);
        g.keep(REGION);
        g.call("GetUpdateRgn", &[Var(TOP), Var(REGION), N(0)]);
        for (bit, y) in (0..).zip([34, 35, 38, 39, 48, 49, 59]) {
            g.waits(bit, 30, y, matches!(y, 34 | 39 | 48));
        }
    });
    assert_eq!(bits, 0x7F, "{bits:#09b}");
}

/// A rectangle that starts outside the client area moves the child there
/// and uncovers where it gets to. Without a region or a rectangle to give,
/// ScrollWindowEx answers with SIMPLEREGION for the two strips of a
/// diagonal scroll.
#[test]
fn a_rectangle_outside_the_client_area_scrolls_into_it() {
    let bits = run("outside", |g| {
        let place = [-50, 20, 40, 40];
        g.window(WS_CHILD, place, Var(TOP), [OTHER, OTHER_DC], BLACKNESS);
        g.call("ValidateRect", &[Var(TOP), N(0)]);
        g.rect([-60, 0, -10, 100]);
        g.scroll_ex([20, 0], At(RECT), SW_SCROLLCHILDREN | SW_INVALIDATE);
        g.check(0, 2);
        g.call("GetUpdateRect", &[Var(TOP), At(RECT), N(0)]);
        g.a.mov(eax, g.var(RECT + 8)).unwrap();
        g.check(1, 10);
        g.call("GetWindowRect", &[Var(OTHER), At(RECT)]);
        g.a.mov(eax, g.var(RECT)).unwrap();
        g.check(2, -30_i32 as u32);
        // One with its sides the wrong way round is empty.
        g.rect([10, 0, -40, 100]);
        g.scroll_ex([20, 0], At(RECT), SW_SCROLLCHILDREN);
        g.check(5, 1);
        g.call("GetWindowRect", &[Var(OTHER), At(RECT)]);
        g.a.mov(eax, g.var(RECT)).unwrap();
        g.check(6, -30_i32 as u32);
        g.scroll_ex([20, 10], N(0), 0);
        g.check(3, 2);
        g.scroll_ex([20, 10], N(0), SW_INVALIDATE);
        g.check(4, 3);
    });
    assert_eq!(bits, 0x7F, "{bits:#09b}");
}

/// What waits to be painted, 50 to 100 across, isn't copied, and where it
/// would go waits too.
#[test]
fn what_waits_to_be_painted_is_not_copied() {
    let bits = run("waiting", |g| {
        for x in [60, 110] {
            g.call("SetPixel", &[Var(TOP_DC), N(x), N(50), N(RED as i32)]);
        }
        g.rect([50, 40, 100, 80]);
        g.call("InvalidateRect", &[Var(TOP), At(RECT), N(0)]);
        g.scroll(20);
        g.pixel(0, 80, 50, WHITE);
        g.pixel(1, 130, 50, RED);
        g.waits(2, 60, 50, true);
        g.waits(3, 110, 50, true);
        g.waits(4, 130, 50, false);
    });
    assert_eq!(bits, 0b1_1111, "{bits:#07b}");
}
