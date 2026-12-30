//! Win16's USER: what Windows 3.1 programs get from its functions on the
//! built-in Windows. The programs are made byte by byte
//! (tests/common/win16).

use crate::win16;

use rust_dos_ne as ne;
use win16::{
    CODE, Code, program, program_named, program_with_resources, run, run_with, run_with_prompts,
};

/// ExitWindows's code for restarting Windows.
const EW_RESTARTWINDOWS: u16 = 0x42;

/// USER's ordinals.
const EXIT_WINDOWS: u16 = 7;
const EXIT_WINDOWS_EXEC: u16 = 246;
const WINDOW_FROM_POINT: u16 = 30;
const GET_WINDOW_TEXT: u16 = 36;
const CREATE_WINDOW: u16 = 41;
const FIND_WINDOW: u16 = 50;
const GET_ACTIVE_WINDOW: u16 = 60;
const SET_SCROLL_RANGE: u16 = 64;
const GET_SCROLL_RANGE: u16 = 65;
const SEND_MESSAGE: u16 = 111;
const CALL_WINDOW_PROC: u16 = 122;
const GET_CLASS_LONG: u16 = 131;
const SET_WINDOW_LONG: u16 = 136;
const REGISTER_CLASS: u16 = 57;
const GET_CLASS_INFO: u16 = 404;
const DEF_WINDOW_PROC: u16 = 107;
const SET_WINDOWS_HOOK_EX: u16 = 291;
const POST_QUIT_MESSAGE: u16 = 6;
const GET_DLG_ITEM_INT: u16 = 95;
const GET_SYSTEM_DEBUG_STATE: u16 = 231;
const GET_SYS_COLOR: u16 = 180;
const SET_SYS_COLORS: u16 = 181;
const GET_MESSAGE: u16 = 108;
const PEEK_MESSAGE: u16 = 109;
const POST_MESSAGE: u16 = 110;
const WAIT_MESSAGE: u16 = 112;
const DISPATCH_MESSAGE: u16 = 114;

/// KERNEL's ordinals.
const GLOBAL_ALLOC: u16 = 15;
const GLOBAL_LOCK: u16 = 18;
const YIELD: u16 = 29;
const GET_MODULE_USAGE: u16 = 48;
const WIN_EXEC: u16 = 166;

/// Window styles.
const POPUP: u32 = 0x9000_0000; // WS_POPUP | WS_VISIBLE
const CHILD: u32 = 0x5000_0000; // WS_CHILD | WS_VISIBLE
const WS_TABSTOP: u32 = 0x0001_0000;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_GROUPBOX: u32 = 0x0007;

/// SBM_GETRANGE as Windows 3.1 numbers it.
const SBM_GETRANGE16: u16 = 0x0403;

#[test]
fn get_system_debug_state_ordinal_returns_zero_when_idle() {
    // Stock Windows 98 SE returns zero in DX:AX before creating a window.
    let mut code = Code::new();
    code.call("USER", GET_SYSTEM_DEBUG_STATE)
        .emit(&[
            0x09, 0xC2, // or dx,ax
            0xB0, 0x01, // mov al,1
            0x74, 0x02, // jz end
            0xB0, 0x02, // mov al,2
        ])
        .exit_al();
    let (exit, log) = run_with("user_debug_state", program(&code, CODE), |cpu, _| {
        cpu.bus.win32.version = rust_dos::config::WindowsVersion::Win98Se;
    });
    assert_eq!(exit, 1, "{log}");
}

/// SetSysColors takes 16-bit indices, and ignores one past the last color.
/// A palette's color becomes the default palette's (Windows for Workgroups
/// 3.11 keeps the COLORREF). Iron Helix gives the 20 system colors values
/// of its own this way, so that its dialogs can be read in its palette. The
/// colors are Windows 98 SE's (fixtures/probe-win16-sys-colors).
#[test]
fn set_sys_colors_changes_the_colors_it_names() {
    let mut code = Code::new();
    code.push(5);
    let indices_at = code.here() + 2;
    code.push_far(0);
    let colors_at = code.here() + 2;
    code.push_far(0).call("USER", SET_SYS_COLORS);
    // It returns 1, and GetSysColor gives each color: BL counts the ones
    // that aren't as expected.
    code.emit(&[0x48, 0x8B, 0xD8]); // dec ax; mov bx,ax
    for (index, color) in [(15, 0x80_u32), (5, 0x12_3456), (2, 0x8080), (18, 0)] {
        code.emit(&[0x53]) // push bx
            .push(index)
            .call("USER", GET_SYS_COLOR)
            .emit(&[0x5B]); // pop bx
        let [a, b, c, d] = color.to_le_bytes();
        code.emit(&[
            0x3D, a, b, // cmp ax,low
            0x75, 0x06, // jne count
            0x81, 0xFA, c, d, // cmp dx,high
            0x74, 0x02, // je next
            0xFE, 0xC3, // count: inc bl
        ]);
    }
    code.emit(&[0x8A, 0xC3]).exit_al(); // mov al,bl
    let indices = code.here();
    for index in [15u16, 60, 5, 2, 18] {
        code.emit(&index.to_le_bytes());
    }
    code.patch(indices_at, indices);
    let colors = code.here();
    // The last two are PALETTEINDEX(3) and PALETTERGB(1, 2, 3).
    for color in [0x80_u32, 0x01_0203, 0x12_3456, 0x0100_0003, 0x0203_0201] {
        code.emit(&color.to_le_bytes());
    }
    code.patch(colors_at, colors);
    let (exit, log) = run("user_set_sys_colors", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

/// A program's code, and the strings that go after it.
#[derive(Default)]
struct Program {
    code: Code,
    /// Where the code pushes a string's offset, and the string.
    strings: Vec<(u16, &'static [u8])>,
}

impl Program {
    /// Push the far pointer to `text` (NUL-terminated).
    fn push_string(&mut self, text: &'static [u8]) {
        self.strings.push((self.code.here() + 2, text));
        self.code.push_far(0);
    }

    /// CreateWindow(class, "", style, rect, parent, id): the parent is
    /// the window in SI, or none. The window comes back in AX.
    fn create_window(
        &mut self,
        class: &'static [u8],
        style: u32,
        rect: [u16; 4],
        parent: bool,
        id: u16,
    ) {
        self.push_string(class);
        self.push_string(b"\0");
        let code = &mut self.code;
        code.push((style >> 16) as u16).push(style as u16);
        for v in rect {
            code.push(v);
        }
        if parent {
            code.emit(&[0x56]); // push si
        } else {
            code.push(0);
        }
        code.push(id)
            .push(0) // instance
            .push(0)
            .push(0) // no parameter
            .call("USER", CREATE_WINDOW);
    }

    /// The program's file: the code, then the strings.
    fn build(mut self) -> Vec<u8> {
        self.place_strings();
        program(&self.code, CODE)
    }

    /// `build`, with the module name `name`.
    fn build_named(mut self, name: &str) -> Vec<u8> {
        self.place_strings();
        program_named(name, &self.code, CODE)
    }

    /// Put the strings after the code.
    fn place_strings(&mut self) {
        for (at, text) in std::mem::take(&mut self.strings) {
            let offset = self.code.here();
            self.code.emit(text);
            self.code.patch(at, offset);
        }
    }
}

/// End with exit code 1 when WindowFromPoint(x, y) gives the window in
/// DI, 2 when it gives the one in SI, 0 otherwise.
fn exit_with_window_at(code: &mut Code, x: u16, y: u16) {
    code.push(y).push(x).call("USER", WINDOW_FROM_POINT).emit(&[
        0x3B, 0xC7, // cmp ax,di
        0x75, 0x04, // jne not_di
        0xB0, 0x01, // mov al,1
        0xEB, 0x0A, // jmp done
        0x3B, 0xC6, // not_di: cmp ax,si
        0x75, 0x04, // jne other
        0xB0, 0x02, // mov al,2
        0xEB, 0x02, // jmp done
        0xB0, 0x00, // other: mov al,0
    ]);
    code.exit_al();
}

/// End with exit code 1 when AX is 3 and DX is 90 (the range the tests
/// set), 0 otherwise.
fn exit_with_range(code: &mut Code) {
    code.emit(&[
        0x3D, 0x03, 0x00, // cmp ax,3
        0x75, 0x09, // jne bad
        0x83, 0xFA, 0x5A, // cmp dx,90
        0x75, 0x04, // jne bad
        0xB0, 0x01, // mov al,1
        0xEB, 0x02, // jmp done
        0xB0, 0x00, // bad: mov al,0
    ]);
    code.exit_al();
}

#[test]
fn with_no_window_active_get_active_window_gives_program_managers() {
    // Exit code 1 when GetActiveWindow gives the window FindWindow finds
    // for Program Manager's class, 0 when it gives another or none.
    let mut code = Code::new();
    code.call("USER", GET_ACTIVE_WINDOW).emit(&[0x50]); // push ax
    let class_at = code.here() + 2;
    code.push_far(0)
        .push(0)
        .push(0) // no title
        .call("USER", FIND_WINDOW)
        .emit(&[
            0x59, // pop cx
            0x3B, 0xC1, // cmp ax,cx
            0x75, 0x08, // jne bad
            0x0B, 0xC0, // or ax,ax
            0x74, 0x04, // jz bad
            0xB0, 0x01, // mov al,1
            0xEB, 0x02, // jmp over the next
            0xB0, 0x00, // bad: mov al,0
        ])
        .exit_al();
    let class = code.here();
    code.emit(b"Progman\0");
    code.patch(class_at, class);
    let (exit, log) = run("active_none", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn window_from_point_passes_over_a_group_box_to_the_check_box_in_it() {
    // A window with a group box and an auto check box inside it, made in
    // that order as a dialog makes them, so the group box is above the
    // check box. Windows 3.1 and 98 give the point on the check box to
    // the check box: the group box's WM_NCHITTEST answers HTTRANSPARENT.
    // Exit code 1 for the check box, 2 for the group box.
    let mut p = Program::default();
    p.create_window(b"BUTTON\0", POPUP, [0, 0, 200, 100], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    p.create_window(b"BUTTON\0", CHILD | BS_GROUPBOX, [10, 10, 150, 60], true, 1);
    p.code.emit(&[0x50]); // push ax
    let check = CHILD | WS_TABSTOP | BS_AUTOCHECKBOX;
    p.create_window(b"BUTTON\0", check, [20, 30, 100, 12], true, 2);
    p.code.emit(&[
        0x8B, 0xF8, // mov di,ax
        0x5E, // pop si (the group box)
    ]);
    exit_with_window_at(&mut p.code, 30, 35);
    let (exit, log) = run("group_box_click", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn window_from_point_passes_over_a_static_label() {
    // A static control without SS_NOTIFY over a push button: its
    // WM_NCHITTEST answers HTTRANSPARENT too, and the button below gets
    // the point. Exit code 1 for the button, 2 for the static.
    let mut p = Program::default();
    p.create_window(b"BUTTON\0", POPUP, [0, 0, 200, 100], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    p.create_window(b"STATIC\0", CHILD, [10, 10, 100, 20], true, 1);
    p.code.emit(&[0x50]); // push ax
    p.create_window(b"BUTTON\0", CHILD, [10, 10, 100, 20], true, 2);
    p.code.emit(&[
        0x8B, 0xF8, // mov di,ax
        0x5E, // pop si (the static)
    ]);
    exit_with_window_at(&mut p.code, 20, 15);
    let (exit, log) = run("static_click", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn sbm_getrange_returns_the_range_in_dx_ax() {
    // Windows 3.1's SBM_GETRANGE (WM_USER+3) sent to a scroll bar
    // control returns its range as MAKELONG(min, max). Exit code 1 for
    // 3 and 90.
    let mut p = Program::default();
    p.create_window(b"SCROLLBAR\0", POPUP, [0, 0, 100, 12], false, 0);
    p.code
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x56]) // push si
        .push(2) // SB_CTL
        .push(3)
        .push(90)
        .push(0) // no redraw
        .call("USER", SET_SCROLL_RANGE)
        .emit(&[0x56]) // push si
        .push(SBM_GETRANGE16)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE);
    exit_with_range(&mut p.code);
    let (exit, log) = run("sbm_getrange16", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn get_scroll_range_reads_a_scroll_bar_with_a_16_bit_window_procedure() {
    // A scroll bar control subclassed with a 16-bit window procedure, as
    // MFC's DDX_Control does, which passes every message on to the
    // class's procedure. SetScrollRange and GetScrollRange go through it
    // as SBM_SETRANGE and SBM_GETRANGE, which Windows 3.1 packs in lParam
    // and the return value. Exit code 1 when GetScrollRange gives 3 and
    // 90.
    let mut p = Program::default();
    p.create_window(b"SCROLLBAR\0", POPUP, [0, 0, 100, 12], false, 0);
    p.code
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x56]) // push si
        .push(0xFFFC); // GWL_WNDPROC
    let proc_at = p.code.here() + 2;
    p.code
        .push_far(0)
        .call("USER", SET_WINDOW_LONG)
        .emit(&[0x56]) // push si
        .push(2) // SB_CTL
        .push(3)
        .push(90)
        .push(0) // no redraw
        .call("USER", SET_SCROLL_RANGE)
        .emit(&[0x56]) // push si
        .push(2) // SB_CTL
        .emit(&[0x1E]) // push ds
        .push(0x20)
        .emit(&[0x1E]) // push ds
        .push(0x22)
        .call("USER", GET_SCROLL_RANGE)
        .emit(&[
            0xA1, 0x20, 0x00, // mov ax,[20h]
            0x8B, 0x16, 0x22, 0x00, // mov dx,[22h]
        ]);
    exit_with_range(&mut p.code);
    // The window procedure: CallWindowProc(the class's procedure, hwnd,
    // msg, wParam, lParam).
    let proc = p.code.here();
    p.code
        .emit(&[
            0x55, // push bp
            0x8B, 0xEC, // mov bp,sp
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
        ])
        .push(0xFFE8) // GCL_WNDPROC
        .call("USER", GET_CLASS_LONG)
        .emit(&[
            0x52, // push dx
            0x50, // push ax
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[
            0x5D, // pop bp
            0xCA, 0x0A, 0x00, // retf 0Ah
        ]);
    p.code.patch(proc_at, proc);
    let (exit, log) = run("scroll_range_16", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_superclass_of_listbox_takes_windows_3_1s_list_box_messages() {
    // A class of the program's own made from LISTBOX, as Delphi makes
    // TListBox: GetClassInfo, its window procedure passing every message
    // on to LISTBOX's with CallWindowProc. LB_ADDSTRING, LB_SETITEMDATA
    // and LB_GETITEMDATA, numbered from WM_USER as Windows 3.1 numbers
    // them, reach the list box. Exit code 1, or which check failed.
    const LB_ADDSTRING16: u16 = 0x0401;
    const LB_GETITEMDATA16: u16 = 0x041A;
    const LB_SETITEMDATA16: u16 = 0x041B;
    const CS_GLOBALCLASS: u16 = 0x4000;
    // The WNDCLASS at 20h, LISTBOX's procedure kept at 40h.
    const WC: u8 = 0x20;
    const BASE: u8 = 0x40;
    let mut p = Program::default();
    p.code.push(0);
    p.push_string(b"LISTBOX\0");
    p.code
        .emit(&[0x1E]) // push ds
        .push(WC as u16)
        .call("USER", GET_CLASS_INFO)
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the next
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xA1, WC + 2, 0x00, 0xA3, BASE, 0x00]) // the procedure
        .emit(&[0xA1, WC + 4, 0x00, 0xA3, BASE + 2, 0x00])
        .emit(&[0xC7, 0x06, WC, 0x00])
        .emit(&CS_GLOBALCLASS.to_le_bytes())
        .emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    let name_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS)
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    p.create_window(b"TLIST\0", POPUP | 0x40, [0, 0, 100, 60], false, 0);
    p.code
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);
    for (i, text) in [b"one\0", b"two\0"].into_iter().enumerate() {
        p.code.emit(&[0x56]).push(LB_ADDSTRING16).push(0);
        p.push_string(text);
        p.code
            .call("USER", SEND_MESSAGE)
            .emit(&[0x3D, i as u8, 0x00, 0x74, 0x06]) // cmp ax,i
            .emit(&[0xB0, 5 + i as u8, 0xB4, 0x4C, 0xCD, 0x21]);
    }
    p.code
        .emit(&[0x56])
        .push(LB_SETITEMDATA16)
        .push(1)
        .push(0x1234)
        .push(0x5678)
        .call("USER", SEND_MESSAGE)
        .emit(&[0x56])
        .push(LB_GETITEMDATA16)
        .push(1)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE)
        .emit(&[0x3D, 0x78, 0x56, 0x75, 0x09]) // cmp ax,5678h; jne bad
        .emit(&[0x81, 0xFA, 0x34, 0x12, 0x75, 0x03]) // cmp dx,1234h; jne bad
        .emit(&[0xB0, 0x01])
        .exit_al()
        .emit(&[0xB0, 7])
        .exit_al();
    // The window procedure: CallWindowProc(LISTBOX's procedure, hwnd,
    // msg, wParam, lParam).
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0xFF, 0x36, BASE + 2, 0x00]) // push word [BASE+2]
        .emit(&[0xFF, 0x36, BASE, 0x00])
        .emit(&[
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    let name = p.code.here();
    p.code.emit(b"TLIST\0");
    p.code.patch(name_at, name);
    let (exit, log) = run("listbox_superclass", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_superclass_of_scrollbar_is_a_scroll_bar_control() {
    // A class of the program's own made from SCROLLBAR, as Delphi makes
    // TScrollBar: GetClassInfo, its window procedure passing every
    // message on to SCROLLBAR's with CallWindowProc. Its window is a
    // scroll bar control, whose range SetScrollRange and GetScrollRange
    // with SB_CTL set and read. Exit code 1 when GetScrollRange gives 3
    // and 90; 2 and 3 are calls that failed, 4 no window. SetScrollPos
    // comes between the two, so that a minimum GetScrollRange doesn't
    // get can't be read back from the 3 that SetScrollRange's call left
    // on the 32-bit stack.
    const CS_GLOBALCLASS: u16 = 0x4000;
    const SET_SCROLL_POS: u16 = 62;
    // The WNDCLASS at 20h, SCROLLBAR's procedure kept at 40h.
    const WC: u8 = 0x20;
    const BASE: u8 = 0x40;
    let mut p = Program::default();
    p.code.push(0);
    p.push_string(b"SCROLLBAR\0");
    p.code
        .emit(&[0x1E]) // push ds
        .push(WC as u16)
        .call("USER", GET_CLASS_INFO)
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the next
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xA1, WC + 2, 0x00, 0xA3, BASE, 0x00]) // the procedure
        .emit(&[0xA1, WC + 4, 0x00, 0xA3, BASE + 2, 0x00])
        .emit(&[0xC7, 0x06, WC, 0x00])
        .emit(&CS_GLOBALCLASS.to_le_bytes())
        .emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    let name_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS)
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    p.create_window(b"TSCROLL\0", POPUP, [0, 0, 100, 12], false, 0);
    p.code
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0x56]) // push si
        .push(2) // SB_CTL
        .push(3)
        .push(90)
        .push(0) // no redraw
        .call("USER", SET_SCROLL_RANGE)
        .emit(&[0x56]) // push si
        .push(2) // SB_CTL
        .push(50)
        .push(0) // no redraw
        .call("USER", SET_SCROLL_POS)
        .emit(&[0x56]) // push si
        .push(2) // SB_CTL
        .emit(&[0x1E]) // push ds
        .push(0x20)
        .emit(&[0x1E]) // push ds
        .push(0x22)
        .call("USER", GET_SCROLL_RANGE)
        .emit(&[
            0xA1, 0x20, 0x00, // mov ax,[20h]
            0x8B, 0x16, 0x22, 0x00, // mov dx,[22h]
        ]);
    exit_with_range(&mut p.code);
    // The window procedure: CallWindowProc(SCROLLBAR's procedure, hwnd,
    // msg, wParam, lParam).
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0xFF, 0x36, BASE + 2, 0x00]) // push word [BASE+2]
        .emit(&[0xFF, 0x36, BASE, 0x00])
        .emit(&[
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    let name = p.code.here();
    p.code.emit(b"TSCROLL\0");
    p.code.patch(name_at, name);
    let (exit, log) = run("scrollbar_superclass", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// Where the subclass tests keep a buffer in their data segment.
const BUFFER: u16 = 0x20;

/// Subclass the control in SI with a 16-bit window procedure that
/// passes every message on to its class's procedure, as CTL3D, BWCC and
/// Memphis Math's SDSC.DLL do: USER32 then sends the control's messages
/// to 16-bit code, and they come back to 32-bit code through
/// CallWindowProc. Returns where the procedure's offset is to be
/// patched in.
fn subclass(p: &mut Program) -> u16 {
    p.code
        .emit(&[0x56]) // push si
        .push(0xFFFC); // GWL_WNDPROC
    let proc_at = p.code.here() + 2;
    p.code.push_far(0).call("USER", SET_WINDOW_LONG);
    proc_at
}

/// The procedure `subclass` installs: CallWindowProc(the class's
/// procedure, hwnd, msg, wParam, lParam).
fn pass_on_procedure(p: &mut Program, proc_at: u16) {
    let proc = p.code.here();
    p.code
        .emit(&[
            0x55, // push bp
            0x8B, 0xEC, // mov bp,sp
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
        ])
        .push(0xFFE8) // GCL_WNDPROC
        .call("USER", GET_CLASS_LONG)
        .emit(&[
            0x52, // push dx
            0x50, // push ax
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[
            0x5D, // pop bp
            0xCA, 0x0A, 0x00, // retf 0Ah
        ]);
    p.code.patch(proc_at, proc);
}

/// SendMessage(SI, msg, wParam, the string `text`).
fn send_string(p: &mut Program, msg: u16, wp: u16, text: &'static [u8]) {
    p.code.emit(&[0x56]).push(msg).push(wp);
    p.push_string(text);
    p.code.call("USER", SEND_MESSAGE);
}

/// SendMessage(SI, msg, wParam, DS:BUFFER).
fn send_buffer(p: &mut Program, msg: u16, wp: u16) {
    p.code
        .emit(&[0x56])
        .push(msg)
        .push(wp)
        .emit(&[0x1E]) // push ds
        .push(BUFFER)
        .call("USER", SEND_MESSAGE);
}

/// End with `fail` unless AX is `value`.
fn expect_ax(code: &mut Code, value: u16, fail: u8) {
    let [lo, hi] = value.to_le_bytes();
    code.emit(&[0x3D, lo, hi]) // cmp ax,value
        .emit(&[0x74, 0x06]) // je over the next
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// End with `fail` unless the bytes at DS:BUFFER are `text`, compared a
/// word at a time (`text` has an even length).
fn expect_buffer(code: &mut Code, text: &[u8], fail: u8) {
    for (i, pair) in text.chunks(2).enumerate() {
        let [at_lo, at_hi] = (BUFFER + 2 * i as u16).to_le_bytes();
        code.emit(&[0x81, 0x3E, at_lo, at_hi, pair[0], pair[1]]) // cmp word
            .emit(&[0x74, 0x06])
            .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
    }
}

#[test]
fn a_subclassed_list_box_takes_and_gives_back_its_strings() {
    // LB_ADDSTRING, LB_FINDSTRING and LB_GETTEXT sent to a list box with
    // a 16-bit window procedure, which gets the caller's strings and
    // buffer and passes them on to the list box's 32-bit procedure with
    // CallWindowProc. Exit code 1, or which check failed.
    const LB_ADDSTRING16: u16 = 0x0401;
    const LB_GETTEXT16: u16 = 0x040A;
    const LB_FINDSTRING16: u16 = 0x0410;
    let mut p = Program::default();
    p.create_window(b"LISTBOX\0", POPUP, [0, 0, 100, 60], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    let proc_at = subclass(&mut p);
    send_string(&mut p, LB_ADDSTRING16, 0, b"alpha\0");
    expect_ax(&mut p.code, 0, 2);
    send_string(&mut p, LB_ADDSTRING16, 0, b"beta\0");
    expect_ax(&mut p.code, 1, 3);
    send_string(&mut p, LB_FINDSTRING16, 0xFFFF, b"be\0");
    expect_ax(&mut p.code, 1, 4);
    send_buffer(&mut p, LB_GETTEXT16, 1);
    expect_ax(&mut p.code, 4, 5);
    expect_buffer(&mut p.code, b"beta\0\0", 6);
    // LB_ERR for an item the list doesn't have, the buffer as it was.
    send_buffer(&mut p, LB_GETTEXT16, 5);
    expect_ax(&mut p.code, 0xFFFF, 7);
    expect_buffer(&mut p.code, b"beta\0\0", 8);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    pass_on_procedure(&mut p, proc_at);
    let (exit, log) = run("listbox_subclass_strings", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_subclassed_list_box_without_strings_gives_back_item_data() {
    // An owner-drawn list box without LBS_HASSTRINGS keeps a DWORD for
    // each item: LB_ADDSTRING's lParam is the data, which goes to the
    // 16-bit window procedure as it is, and LB_GETTEXT writes the DWORD
    // into the caller's buffer, or nothing for an item it doesn't have.
    // Exit code 1, or which check failed.
    const LB_ADDSTRING16: u16 = 0x0401;
    const LB_GETTEXT16: u16 = 0x040A;
    const LBS_OWNERDRAWFIXED: u32 = 0x0010;
    let mut p = Program::default();
    p.create_window(
        b"LISTBOX\0",
        POPUP | LBS_OWNERDRAWFIXED,
        [0, 0, 100, 60],
        false,
        0,
    );
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    let proc_at = subclass(&mut p);
    p.code
        .emit(&[0x56])
        .push(LB_ADDSTRING16)
        .push(0)
        .push(0x1234)
        .push(0x5678)
        .call("USER", SEND_MESSAGE);
    expect_ax(&mut p.code, 0, 2);
    send_buffer(&mut p, LB_GETTEXT16, 0);
    expect_ax(&mut p.code, 4, 3);
    expect_buffer(&mut p.code, &[0x78, 0x56, 0x34, 0x12], 4);
    send_buffer(&mut p, LB_GETTEXT16, 3);
    expect_ax(&mut p.code, 0xFFFF, 5);
    expect_buffer(&mut p.code, &[0x78, 0x56, 0x34, 0x12], 6);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    pass_on_procedure(&mut p, proc_at);
    let (exit, log) = run("listbox_subclass_item_data", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_subclassed_combo_box_gives_back_the_selected_items_text() {
    // Memphis Math's Objective Selection: SDSC.DLL subclasses the combo
    // box after the game added its objectives, and the game reads the
    // first one's text with CB_GETLBTEXT to find it in its database. The
    // text has to reach the game's buffer through the 16-bit procedure.
    // Exit code 1, or which check failed.
    const CB_ADDSTRING16: u16 = 0x0403;
    const CB_GETLBTEXT16: u16 = 0x0408;
    const CB_SETCURSEL16: u16 = 0x040E;
    const CBS_DROPDOWNLIST: u32 = 0x0003;
    let mut p = Program::default();
    p.create_window(
        b"COMBOBOX\0",
        POPUP | CBS_DROPDOWNLIST,
        [0, 0, 200, 100],
        false,
        0,
    );
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    send_string(&mut p, CB_ADDSTRING16, 0, b"FEQ01 - fractions\0");
    expect_ax(&mut p.code, 0, 2);
    let proc_at = subclass(&mut p);
    send_string(&mut p, CB_ADDSTRING16, 0, b"FLT01\0");
    expect_ax(&mut p.code, 1, 3);
    p.code
        .emit(&[0x56])
        .push(CB_SETCURSEL16)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE);
    send_buffer(&mut p, CB_GETLBTEXT16, 0);
    expect_ax(&mut p.code, 17, 4);
    expect_buffer(&mut p.code, b"FEQ01 - fractions\0", 5);
    send_buffer(&mut p, CB_GETLBTEXT16, 1);
    expect_ax(&mut p.code, 5, 6);
    expect_buffer(&mut p.code, b"FLT01\0", 7);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    pass_on_procedure(&mut p, proc_at);
    let (exit, log) = run("combobox_subclass_strings", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// SendMessage(SI, msg, wParam, lParam).
fn send(p: &mut Program, msg: u16, wp: u16, lp: u32) {
    p.code
        .emit(&[0x56])
        .push(msg)
        .push(wp)
        .push((lp >> 16) as u16)
        .push(lp as u16)
        .call("USER", SEND_MESSAGE);
}

/// Windows 3.1's numbers of the list box's and combo box's messages.
const LB_ADDSTRING16: u16 = 0x0401;
const LB_SETSEL16: u16 = 0x0406;
const LB_SETCURSEL16: u16 = 0x0407;
const LB_GETCURSEL16: u16 = 0x0409;
const LB_GETSELCOUNT16: u16 = 0x0411;
const LB_SETTOPINDEX16: u16 = 0x0418;
const LB_GETTOPINDEX16: u16 = 0x040F;
const LB_GETITEMDATA16: u16 = 0x041A;
const LB_SETITEMDATA16: u16 = 0x041B;
const LB_SETCARETINDEX16: u16 = 0x041F;
const LB_GETCARETINDEX16: u16 = 0x0420;
const CB_ADDSTRING16: u16 = 0x0403;
const CB_GETCURSEL16: u16 = 0x0407;
const CB_SETCURSEL16: u16 = 0x040E;
const LBS_EXTENDEDSEL: u32 = 0x0800;

/// A list box (`style`) with the items "a", "b" and "c", its window in SI.
fn list_of_three(p: &mut Program, class: &'static [u8], style: u32, add: u16) {
    p.create_window(class, POPUP | style, [0, 0, 100, 40], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    send_string(p, add, 0, b"a\0");
    send_string(p, add, 0, b"b\0");
    send_string(p, add, 0, b"c\0");
}

#[test]
fn lb_setcursel_ffff_from_win16_clears_the_selection() {
    // NFL Football for Windows (#4017) clears the other list of its Open
    // dialog with LB_SETCURSEL FFFFh. On Windows 98 SE a Win16 program's
    // FFFFh is -1: the list box returns LB_ERR and has no selection
    // (fixtures/probe-win16-listbox-index). Exit code 1, or which check
    // failed.
    let mut p = Program::default();
    list_of_three(&mut p, b"LISTBOX\0", 0, LB_ADDSTRING16);
    send(&mut p, LB_SETCURSEL16, 1, 0);
    expect_ax(&mut p.code, 1, 2);
    send(&mut p, LB_SETCURSEL16, 0xFFFF, 0);
    expect_ax(&mut p.code, 0xFFFF, 3);
    send(&mut p, LB_GETCURSEL16, 0, 0);
    expect_ax(&mut p.code, 0xFFFF, 4);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("lb_setcursel_ffff", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn cb_setcursel_ffff_from_win16_clears_the_selection() {
    // As LB_SETCURSEL: CB_SETCURSEL FFFFh empties a drop-down list's
    // selection on Windows 98 SE (fixtures/probe-win16-listbox-index).
    // Exit code 1, or which check failed.
    const CBS_DROPDOWNLIST: u32 = 0x0003;
    let mut p = Program::default();
    p.create_window(
        b"COMBOBOX\0",
        POPUP | CBS_DROPDOWNLIST,
        [0, 0, 100, 100],
        false,
        0,
    );
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    send_string(&mut p, CB_ADDSTRING16, 0, b"a\0");
    send_string(&mut p, CB_ADDSTRING16, 0, b"b\0");
    send(&mut p, CB_SETCURSEL16, 1, 0);
    expect_ax(&mut p.code, 1, 2);
    send(&mut p, CB_SETCURSEL16, 0xFFFF, 0);
    expect_ax(&mut p.code, 0xFFFF, 3);
    send(&mut p, CB_GETCURSEL16, 0, 0);
    expect_ax(&mut p.code, 0xFFFF, 4);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("cb_setcursel_ffff", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn lb_setsel_with_ffff_in_lparam_selects_every_item() {
    // Windows 3.1's LB_SETSEL takes the index in lParam's low word, and
    // FFFFh there is every item, on Windows 98 SE
    // (fixtures/probe-win16-listbox-index). Exit code 1, or which check
    // failed.
    let mut p = Program::default();
    list_of_three(&mut p, b"LISTBOX\0", LBS_EXTENDEDSEL, LB_ADDSTRING16);
    send(&mut p, LB_SETSEL16, 1, 0xFFFF);
    expect_ax(&mut p.code, 0, 2);
    send(&mut p, LB_GETSELCOUNT16, 0, 0);
    expect_ax(&mut p.code, 3, 3);
    send(&mut p, LB_SETSEL16, 0, 0xFFFF);
    expect_ax(&mut p.code, 0, 4);
    send(&mut p, LB_GETSELCOUNT16, 0, 0);
    expect_ax(&mut p.code, 0, 5);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("lb_setsel_ffff", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_list_box_takes_an_index_of_ffff_as_windows_98_does() {
    // Windows 98 SE, for a Win16 program's FFFFh and a Win32 one's -1
    // alike (fixtures/probe-win16-listbox-index): LB_SETITEMDATA gives
    // every item the data and returns 1, LB_SETTOPINDEX returns LB_ERR
    // and keeps the top item, and LB_SETCARETINDEX returns 0, takes the
    // caret off every item and scrolls back to the first. Exit code 1, or
    // which check failed.
    let mut p = Program::default();
    list_of_three(&mut p, b"LISTBOX\0", 0, LB_ADDSTRING16);
    send(&mut p, LB_SETITEMDATA16, 0xFFFF, 0x77);
    expect_ax(&mut p.code, 1, 2);
    send(&mut p, LB_GETITEMDATA16, 2, 0);
    expect_ax(&mut p.code, 0x77, 3);
    send(&mut p, LB_SETTOPINDEX16, 0xFFFF, 0);
    expect_ax(&mut p.code, 0xFFFF, 4);
    send(&mut p, LB_GETTOPINDEX16, 0, 0);
    expect_ax(&mut p.code, 0, 5);
    send(&mut p, LB_SETCARETINDEX16, 2, 0);
    expect_ax(&mut p.code, 0, 6);
    send(&mut p, LB_SETCARETINDEX16, 0xFFFF, 0);
    expect_ax(&mut p.code, 0, 7);
    send(&mut p, LB_GETCARETINDEX16, 0, 0);
    expect_ax(&mut p.code, 0xFFFF, 8);
    // The caret at the last item scrolled the list; -1 scrolls it back.
    send(&mut p, LB_GETTOPINDEX16, 0, 0);
    expect_ax(&mut p.code, 0, 9);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("lb_index_ffff", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_subclassed_edit_control_replaces_and_gives_back_a_line() {
    // EM_REPLACESEL's string and EM_GETLINE's buffer, whose first word
    // is its size, through a 16-bit window procedure: the buffer gets
    // what the edit control writes, the line and a NUL after it where
    // the buffer has room, and keeps its other bytes. Exit code 1, or
    // which check failed.
    const EM_REPLACESEL16: u16 = 0x0412;
    const EM_GETLINE16: u16 = 0x0414;
    let mut p = Program::default();
    p.create_window(b"EDIT\0", POPUP, [0, 0, 200, 20], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    let proc_at = subclass(&mut p);
    send_string(&mut p, EM_REPLACESEL16, 0, b"hello!\0");
    // The buffer: 16 bytes, and 'xx' after where the line ends, of
    // which the NUL replaces the first.
    let [at_lo, at_hi] = BUFFER.to_le_bytes();
    p.code
        .emit(&[0xC7, 0x06, at_lo, at_hi, 16, 0]) // mov word [BUFFER],16
        .emit(&[0xC7, 0x06, at_lo + 6, at_hi, b'x', b'x']);
    send_buffer(&mut p, EM_GETLINE16, 0);
    expect_ax(&mut p.code, 6, 2);
    expect_buffer(&mut p.code, b"hello!\0x", 3);
    // A size of 0 copies nothing.
    p.code.emit(&[0xC7, 0x06, at_lo, at_hi, 0, 0]); // mov word [BUFFER],0
    send_buffer(&mut p, EM_GETLINE16, 0);
    expect_ax(&mut p.code, 0, 4);
    expect_buffer(&mut p.code, b"\0\0llo!\0x", 5);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    pass_on_procedure(&mut p, proc_at);
    let (exit, log) = run("edit_subclass_line", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn em_setsel_takes_the_selection_in_lparam() {
    // Windows 3.1's EM_SETSEL (WM_USER+1) takes the start and the end in
    // lParam's two words, and wParam says whether to leave the caret out
    // of view. Through a 16-bit window procedure, as Delphi's TMemo
    // inserts a line: select 2 to 4 of "hello!" and replace it with
    // "XY". Exit code 1, or which check failed.
    const EM_GETSEL16: u16 = 0x0400;
    const EM_SETSEL16: u16 = 0x0401;
    const EM_REPLACESEL16: u16 = 0x0412;
    const EM_GETLINE16: u16 = 0x0414;
    let mut p = Program::default();
    p.create_window(b"EDIT\0", POPUP, [0, 0, 200, 20], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    let proc_at = subclass(&mut p);
    send_string(&mut p, EM_REPLACESEL16, 0, b"hello!\0");
    p.code
        .emit(&[0x56]) // push si
        .push(EM_SETSEL16)
        .push(1) // don't scroll
        .push(4) // the end
        .push(2) // the start
        .call("USER", SEND_MESSAGE);
    send_string(&mut p, EM_REPLACESEL16, 0, b"XY\0");
    // The caret is after "XY": EM_GETSEL gives MAKELONG(4, 4).
    p.code
        .emit(&[0x56])
        .push(EM_GETSEL16)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE);
    expect_ax(&mut p.code, 4, 2);
    p.code.emit(&[0x92]); // xchg ax,dx
    expect_ax(&mut p.code, 4, 3);
    let [at_lo, at_hi] = BUFFER.to_le_bytes();
    p.code.emit(&[0xC7, 0x06, at_lo, at_hi, 16, 0]); // mov word [BUFFER],16
    send_buffer(&mut p, EM_GETLINE16, 0);
    expect_ax(&mut p.code, 6, 4);
    expect_buffer(&mut p.code, b"heXYo!", 5);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    pass_on_procedure(&mut p, proc_at);
    let (exit, log) = run("edit_setsel16", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_posted_em_setsel_keeps_its_selection_in_lparam() {
    // PostMessage(EM_SETSEL) queues Win32's message. PeekMessage gives
    // it back as Windows 3.1's, the selection in lParam's words, and
    // DispatchMessage takes it from there: select 2 to 4 of "hello!"
    // and replace it with "XY". Exit code 1, or which check failed.
    const EM_GETSEL16: u16 = 0x0400;
    const EM_SETSEL16: u16 = 0x0401;
    const EM_REPLACESEL16: u16 = 0x0412;
    const EM_GETLINE16: u16 = 0x0414;
    // Where the MSG goes, after BUFFER's 16 bytes.
    const MSG: u16 = 0x40;
    let expect_word = |code: &mut Code, at: u16, value: u16, fail: u8| {
        let [at_lo, at_hi] = at.to_le_bytes();
        let [v_lo, v_hi] = value.to_le_bytes();
        code.emit(&[0x81, 0x3E, at_lo, at_hi, v_lo, v_hi]) // cmp word [at],value
            .emit(&[0x74, 0x06])
            .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
    };
    let expect_nonzero = |code: &mut Code, fail: u8| {
        code.emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the next
            .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
    };
    let mut p = Program::default();
    p.create_window(b"EDIT\0", POPUP, [0, 0, 200, 20], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    send_string(&mut p, EM_REPLACESEL16, 0, b"hello!\0");
    p.code
        .emit(&[0x56]) // push si
        .push(EM_SETSEL16)
        .push(0)
        .push(4) // the end
        .push(2) // the start
        .call("USER", POST_MESSAGE);
    expect_nonzero(&mut p.code, 2);
    // PeekMessage(DS:MSG, SI, 0, 0, PM_REMOVE): a posted message comes
    // before the edit control's WM_PAINT.
    p.code
        .emit(&[0x1E])
        .push(MSG)
        .emit(&[0x56])
        .push(0)
        .push(0)
        .push(1)
        .call("USER", PEEK_MESSAGE);
    expect_nonzero(&mut p.code, 3);
    expect_word(&mut p.code, MSG + 2, EM_SETSEL16, 4);
    expect_word(&mut p.code, MSG + 6, 2, 5);
    expect_word(&mut p.code, MSG + 8, 4, 6);
    p.code
        .emit(&[0x1E])
        .push(MSG)
        .call("USER", DISPATCH_MESSAGE);
    send_string(&mut p, EM_REPLACESEL16, 0, b"XY\0");
    p.code
        .emit(&[0x56])
        .push(EM_GETSEL16)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", SEND_MESSAGE);
    expect_ax(&mut p.code, 4, 7);
    let [at_lo, at_hi] = BUFFER.to_le_bytes();
    p.code.emit(&[0xC7, 0x06, at_lo, at_hi, 16, 0]); // mov word [BUFFER],16
    send_buffer(&mut p, EM_GETLINE16, 0);
    expect_ax(&mut p.code, 6, 8);
    expect_buffer(&mut p.code, b"heXYo!", 9);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("edit_setsel16_posted", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_window_procedure_gets_the_stack_in_ds_and_its_instance_in_ax() {
    // A window whose instance is a global block of its own, as Delphi
    // makes a TMemo's edit control. USER calls its procedure with DS the
    // task's stack and AX the instance's data segment, so a procedure
    // that frees the block while it runs restores a DS that is still
    // there. The procedure notes a call with DS other than SS at 60h and
    // the last AX at 62h. Exit code 1, or which check failed.
    const CS_GLOBALCLASS: u16 = 0x4000;
    // GMEM_MOVEABLE | GMEM_ZEROINIT | GMEM_DDESHARE, Delphi's flags.
    const BLOCK_FLAGS: u16 = 0x2042;
    const WC: u8 = 0x20;
    const BAD_DS: u8 = 0x60;
    const LAST_AX: u8 = 0x62;
    const BLOCK: u8 = 0x64;
    let mut p = Program::default();
    p.code
        .push(BLOCK_FLAGS)
        .push(0)
        .push(0x100)
        .call("KERNEL", GLOBAL_ALLOC)
        .emit(&[0xA3, BLOCK, 0x00]) // mov [BLOCK],ax
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the next
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xC7, 0x06, WC, 0x00])
        .emit(&CS_GLOBALCLASS.to_le_bytes())
        .emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    let name_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS)
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    // CreateWindow(class, "", WS_POPUP, rect, no parent, no menu, the
    // block, no parameter).
    p.push_string(b"DSCHK\0");
    p.push_string(b"\0");
    p.code.push((POPUP >> 16) as u16).push(POPUP as u16);
    for v in [0, 0, 100, 60] {
        p.code.push(v);
    }
    p.code
        .push(0)
        .push(0)
        .emit(&[0xFF, 0x36, BLOCK, 0x00]) // push word [BLOCK]
        .push(0)
        .push(0)
        .call("USER", CREATE_WINDOW)
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0x80, 0x3E, BAD_DS, 0x00, 0x00]) // cmp byte [BAD_DS],0
        .emit(&[0x74, 0x06]) // je over the next
        .emit(&[0xB0, 5, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xFF, 0x36, BLOCK, 0x00])
        .call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x3B, 0x16, LAST_AX, 0x00]) // cmp dx,[LAST_AX]
        .emit(&[0x74, 0x06])
        .emit(&[0xB0, 6, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xB0, 0x01])
        .exit_al();
    // The window procedure: DS and SS compared, AX kept, both through
    // SS (the program's data segment), then DefWindowProc.
    let proc = p.code.here();
    p.code
        .emit(&[0x8C, 0xDB, 0x8C, 0xD1]) // mov bx,ds; mov cx,ss
        .emit(&[0x39, 0xCB, 0x74, 0x06]) // cmp bx,cx; je over the next
        .emit(&[0x36, 0xC6, 0x06, BAD_DS, 0x00, 0x01]) // mov ss:[BAD_DS],1
        .emit(&[0x36, 0xA3, LAST_AX, 0x00]) // mov ss:[LAST_AX],ax
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", DEF_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    let name = p.code.here();
    p.code.emit(b"DSCHK\0");
    p.code.patch(name_at, name);
    let (exit, log) = run("wndproc_ds", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// A program with a window of its own class, whose 16-bit procedure
/// answers WM_GETTEXT as Memphis Math's answer field does: it writes
/// "42" into lParam's buffer, notes the lParam it got at `GOT`, and
/// returns 0. The program sends WM_GETTEXT with its buffer, then calls
/// GetWindowText. With `hook`, a WH_CALLWNDPROC hook counts the
/// WM_GETTEXTs it sees at `HOOKED` first. Exit code 1, or which check
/// failed.
fn own_buffer_program(hook: bool) -> Vec<u8> {
    const WM_GETTEXT: u16 = 0x000D;
    const WH_CALLWNDPROC: u16 = 4;
    // The WNDCLASS at 40h; the lParam the procedure got, and the hook's
    // count.
    const WC: u8 = 0x40;
    const GOT: u8 = 0x60;
    const HOOKED: u8 = 0x64;
    let [buf_lo, buf_hi] = BUFFER.to_le_bytes();
    let mut p = Program::default();
    let mut hook_at = None;
    if hook {
        p.code.push(WH_CALLWNDPROC);
        hook_at = Some(p.code.here() + 2);
        p.code
            .push_far(0)
            .emit(&[0x57]) // push di (the instance)
            .push(0) // every task
            .call("USER", SET_WINDOWS_HOOK_EX)
            .emit(&[0x0B, 0xC2]); // or ax,dx
        exit_if_ax_zero(&mut p.code, 2);
    }
    p.code.emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    let name_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS);
    exit_if_ax_zero(&mut p.code, 3);
    p.create_window(b"ANSWER\0", POPUP, [0, 0, 100, 60], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    exit_if_ax_zero(&mut p.code, 4);
    send_buffer(&mut p, WM_GETTEXT, 0x14);
    expect_ax(&mut p.code, 0, 5);
    expect_buffer(&mut p.code, b"42", 6);
    // The procedure got the caller's own buffer: DS:BUFFER.
    p.code
        .emit(&[0x81, 0x3E, GOT, 0x00, buf_lo, buf_hi]) // cmp [GOT],BUFFER
        .emit(&[0x74, 0x06])
        .emit(&[0xB0, 7, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0x8C, 0xD8]) // mov ax,ds
        .emit(&[0x3B, 0x06, GOT + 2, 0x00]) // cmp ax,[GOT+2]
        .emit(&[0x74, 0x06])
        .emit(&[0xB0, 8, 0xB4, 0x4C, 0xCD, 0x21]);
    if hook {
        p.code
            .emit(&[0x80, 0x3E, HOOKED, 0x00, 0x01]) // cmp byte [HOOKED],1
            .emit(&[0x74, 0x06])
            .emit(&[0xB0, 9, 0xB4, 0x4C, 0xCD, 0x21]);
    }
    // GetWindowText(SI, DS:BUFFER, 14h) sends WM_GETTEXT the same way.
    p.code
        .emit(&[0xC7, 0x06, buf_lo, buf_hi, 0x00, 0x00]) // mov word [BUFFER],0
        .emit(&[0xC7, 0x06, GOT, 0x00, 0x00, 0x00]) // mov word [GOT],0
        .emit(&[0x56]) // push si
        .emit(&[0x1E]) // push ds
        .push(BUFFER)
        .push(0x14)
        .call("USER", GET_WINDOW_TEXT);
    expect_ax(&mut p.code, 0, 10);
    expect_buffer(&mut p.code, b"42", 11);
    p.code
        .emit(&[0x81, 0x3E, GOT, 0x00, buf_lo, buf_hi]) // cmp [GOT],BUFFER
        .emit(&[0x74, 0x06])
        .emit(&[0xB0, 12, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xB0, 0x01])
        .exit_al();
    // The window procedure: WM_GETTEXT answered, the rest to
    // DefWindowProc. DS and SS are the program's data segment.
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0x83, 0x7E, 0x0C, WM_GETTEXT as u8]) // cmp [bp+0Ch] (msg)
        .emit(&[0x75, 0x1F]) // jne other
        .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6] (lParam)
        .emit(&[0x36, 0x89, 0x1E, GOT, 0x00]) // mov ss:[GOT],bx
        .emit(&[0x36, 0x8C, 0x06, GOT + 2, 0x00]) // mov ss:[GOT+2],es
        .emit(&[0x26, 0xC7, 0x07, b'4', b'2']) // mov word es:[bx],'42'
        .emit(&[0x26, 0xC6, 0x47, 0x02, 0x00]) // mov byte es:[bx+2],0
        .emit(&[0x31, 0xC0, 0x31, 0xD2]) // xor ax,ax; xor dx,dx
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]) // pop bp; retf 0Ah
        .emit(&[
            0xFF, 0x76, 0x0E, // other: push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", DEF_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    if let Some(at) = hook_at {
        // The hook (code, wParam, lParam): counts the WM_GETTEXTs in
        // the CWPSTRUCT16 (lParam, wParam, message, hwnd) it gets.
        let hook = p.code.here();
        p.code
            .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
            .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
            .emit(&[0x26, 0x83, 0x7F, 0x06, WM_GETTEXT as u8]) // cmp es:[bx+6]
            .emit(&[0x75, 0x05]) // jne done
            .emit(&[0x36, 0xFE, 0x06, HOOKED, 0x00]) // inc byte ss:[HOOKED]
            .emit(&[0x31, 0xC0, 0x31, 0xD2]) // done: xor ax,ax; xor dx,dx
            .emit(&[0x5D, 0xCA, 0x08, 0x00]); // pop bp; retf 8
        p.code.patch(at, hook);
    }
    let name = p.code.here();
    p.code.emit(b"ANSWER\0");
    p.code.patch(name_at, name);
    p.build()
}

/// End with `fail` if AX is 0.
fn exit_if_ax_zero(code: &mut Code, fail: u8) {
    code.emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the next
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

#[test]
fn send_message_gives_a_16_bit_window_procedure_the_callers_buffer() {
    // Windows 3.1's USER calls a 16-bit window procedure with the
    // message 16-bit code sends as it is, and Windows 95 does the same
    // between 16-bit code and a 16-bit procedure: the procedure writes
    // into the caller's own buffer, whatever it returns.
    let (exit, log) = run("own_buffer", own_buffer_program(false));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_call_window_proc_hook_sees_a_message_sent_to_a_16_bit_procedure() {
    // The WH_CALLWNDPROC hook runs before the procedure, once, and the
    // procedure still gets the caller's buffer.
    let (exit, log) = run("own_buffer_hook", own_buffer_program(true));
    assert_eq!(exit, 1, "{log}");
}

/// Point the short jump whose displacement is at `at` to `target`.
fn jump_here(code: &mut Code, at: u16, target: u16) {
    code.bytes[at as usize] = target.wrapping_sub(at + 1) as u8;
}

/// Register the class DIGITS (at DS:40h), whose window procedure
/// `digits_procedure` writes, and make a popup of it, in SI, and a
/// child of the popup with the id 5. End with 2, 3 or 4 if one fails.
/// Returns where the procedure's offset is to be patched in.
fn digits_windows(p: &mut Program) -> u16 {
    const WC: u8 = 0x40;
    p.code.emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    p.strings.push((p.code.here() + 4, b"DIGITS\0"));
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS);
    exit_if_ax_zero(&mut p.code, 2);
    p.create_window(b"DIGITS\0", POPUP, [0, 0, 100, 60], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    exit_if_ax_zero(&mut p.code, 3);
    p.create_window(b"DIGITS\0", CHILD, [0, 0, 50, 20], true, 5);
    exit_if_ax_zero(&mut p.code, 4);
    proc_at
}

/// The window procedure of DIGITS: WM_GETTEXT writes "1234" into
/// lParam's buffer and returns the word at SS:DIGITS_RETURN (in the
/// task's data segment), or 2 with `long`. With `long`, a WM_GETTEXT
/// for more than 255 characters fills the buffer with wParam - 1 B's
/// instead and returns their count, and WM_SETTEXT sets the word at
/// SS:DIGITS_SET and returns its string's length. WM_DESTROY quits; the
/// rest goes to DefWindowProc.
fn digits_procedure(p: &mut Program, long: bool) -> u16 {
    const WM_SETTEXT: u8 = 0x0C;
    const WM_GETTEXT: u8 = 0x0D;
    const WM_DESTROY: u8 = 0x02;
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC, 0x57]) // push bp; mov bp,sp; push di
        .emit(&[0x8B, 0x46, 0x0C]) // mov ax,[bp+0Ch] (msg)
        .emit(&[0x3D, WM_GETTEXT, 0x00, 0x74, 0x00]); // cmp ax; je gettext
    let to_get = p.code.here() - 1;
    p.code.emit(&[0x3D, WM_SETTEXT, 0x00, 0x74, 0x00]); // je settext
    let to_set = p.code.here() - 1;
    p.code.emit(&[0x3D, WM_DESTROY, 0x00, 0x74, 0x00]); // je destroy
    let to_destroy = p.code.here() - 1;
    // Other messages, and WM_SETTEXT without `long`.
    let other = p.code.here();
    p.code
        .emit(&[
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", DEF_WINDOW_PROC)
        .emit(&[0xEB, 0x00]); // jmp done
    let mut to_done = vec![p.code.here() - 1];
    let here = p.code.here();
    jump_here(&mut p.code, to_destroy, here);
    p.code
        .push(0)
        .call("USER", POST_QUIT_MESSAGE)
        .emit(&[0x31, 0xC0, 0x31, 0xD2]) // xor ax,ax; xor dx,dx
        .emit(&[0xEB, 0x00]);
    to_done.push(p.code.here() - 1);
    let here = p.code.here();
    jump_here(&mut p.code, to_get, here);
    p.code.emit(&[0xC4, 0x7E, 0x06]); // les di,[bp+6] (lParam)
    if long {
        p.code
            .emit(&[0x8B, 0x4E, 0x0A]) // mov cx,[bp+0Ah] (wParam)
            .emit(&[0x81, 0xF9, 0x00, 0x01, 0x72, 0x00]); // cmp cx,100h; jb short
        let to_short = p.code.here() - 1;
        p.code
            .emit(&[0x49, 0x51]) // dec cx; push cx
            .emit(&[0xB0, b'B', 0xFC, 0xF3, 0xAA]) // mov al,'B'; cld; rep stosb
            .emit(&[0x26, 0xC6, 0x05, 0x00]) // mov byte es:[di],0
            .emit(&[0x58, 0x31, 0xD2]) // pop ax; xor dx,dx
            .emit(&[0xEB, 0x00]);
        to_done.push(p.code.here() - 1);
        let here = p.code.here();
        jump_here(&mut p.code, to_short, here);
    }
    p.code
        .emit(&[0x26, 0xC7, 0x05, b'1', b'2']) // mov word es:[di],'12'
        .emit(&[0x26, 0xC7, 0x45, 0x02, b'3', b'4']) // mov word es:[di+2],'34'
        .emit(&[0x26, 0xC6, 0x45, 0x04, 0x00]); // mov byte es:[di+4],0
    if long {
        p.code.emit(&[0xB8, 0x02, 0x00]); // mov ax,2
    } else {
        p.code.emit(&[0x36, 0xA1, DIGITS_RETURN, 0x00]); // mov ax,ss:[DIGITS_RETURN]
    }
    p.code.emit(&[0x31, 0xD2, 0xEB, 0x00]); // xor dx,dx; jmp done
    to_done.push(p.code.here() - 1);
    let here = p.code.here();
    jump_here(&mut p.code, to_set, here);
    if long {
        p.code
            .emit(&[0x36, 0xC7, 0x06, DIGITS_SET, 0x00, 0x01, 0x00]) // mov word ss:[DIGITS_SET],1
            .emit(&[0xC4, 0x7E, 0x06]) // les di,[bp+6]
            .emit(&[0x31, 0xC0, 0xB9, 0xFF, 0xFF]) // xor ax,ax; mov cx,0FFFFh
            .emit(&[0xFC, 0xF2, 0xAE]) // cld; repne scasb
            .emit(&[0xF7, 0xD1, 0x49]) // not cx; dec cx: the length
            .emit(&[0x8B, 0xC1, 0x31, 0xD2]) // mov ax,cx; xor dx,dx
            .emit(&[0xEB, 0x00]);
        to_done.push(p.code.here() - 1);
    } else {
        let back = other.wrapping_sub(p.code.here() + 2) as u8;
        p.code.emit(&[0xEB, back]); // jmp other
    }
    let done = p.code.here();
    p.code.emit(&[0x5F, 0x5D, 0xCA, 0x0A, 0x00]); // pop di; pop bp; retf 0Ah
    for at in to_done {
        jump_here(&mut p.code, at, done);
    }
    proc
}

/// Where the DIGITS procedure of `digits_procedure` without `long`
/// finds what it returns for WM_GETTEXT.
const DIGITS_RETURN: u8 = 0x60;

/// The word the DIGITS procedure of `digits_procedure` with `long` sets
/// to 1 when it gets WM_SETTEXT.
const DIGITS_SET: u8 = 0x66;

#[test]
fn get_dlg_item_int_reads_what_a_16_bit_control_writes() {
    // Windows 98's 16-bit GetDlgItemInt sends WM_GETTEXT as SendMessage
    // does, and takes the number from its buffer when the procedure
    // returns a length other than 0: "1234" with a length of 2 is 1234,
    // with a length of 0 no number. Exit code 1, or which check failed.
    const TRANSLATED: u8 = 0x62;
    let mut p = Program::default();
    let proc_at = digits_windows(&mut p);
    for (ret, value, translated, fail) in [(2u16, 1234u16, 1u8, 5u8), (0, 0, 0, 7)] {
        let [ret_lo, ret_hi] = ret.to_le_bytes();
        p.code
            .emit(&[0xC7, 0x06, DIGITS_RETURN, 0x00, ret_lo, ret_hi])
            .emit(&[0xC7, 0x06, TRANSLATED, 0x00, 0xEF, 0xBE]) // 0BEEFh
            .emit(&[0x56]) // push si
            .push(5)
            .emit(&[0x1E]) // push ds
            .push(TRANSLATED as u16)
            .push(0) // unsigned
            .call("USER", GET_DLG_ITEM_INT);
        expect_ax(&mut p.code, value, fail);
        p.code
            .emit(&[0x83, 0x3E, TRANSLATED, 0x00, translated]) // cmp word [TRANSLATED]
            .emit(&[0x74, 0x06])
            .emit(&[0xB0, fail + 1, 0xB4, 0x4C, 0xCD, 0x21]);
    }
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let proc = digits_procedure(&mut p, false);
    p.code.patch(proc_at, proc);
    let (exit, log) = run("get_dlg_item_int_16", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// A program that starts SRV.EXE (`intertask_server`), finds its DIGITS
/// window and sends it messages: WM_GETTEXT with its buffer, which gets
/// "1234" and 2; GetWindowText; GetDlgItemInt of the window's child;
/// WM_GETTEXT for 3000 bytes in a global block, which gets 2999 B's;
/// and WM_SETTEXT with those, whose length comes back. Then it closes
/// the window and ends with 1, or with which check failed.
fn intertask_client() -> Vec<u8> {
    const WM_SETTEXT: u16 = 0x0C;
    const WM_GETTEXT: u16 = 0x0D;
    const WM_CLOSE: u16 = 0x10;
    const TRANSLATED: u8 = 0x40;
    const BIG: u8 = 0x44;
    let [buf_lo, buf_hi] = BUFFER.to_le_bytes();
    let [buf2_lo, buf2_hi] = (BUFFER + 2).to_le_bytes();
    let mut p = Program::default();
    let mut fails = Vec::new();
    // Go on if the short jump `jcc` is taken, else end with `fail`.
    let check = |p: &mut Program, fails: &mut Vec<u16>, jcc: u8, fail: u8| {
        p.code.emit(&[jcc, 0x05, 0xB3, fail, 0xE9]); // jcc; mov bl,fail; jmp
        fails.push(p.code.here());
        p.code.emit(&[0x00, 0x00]);
    };
    p.code
        .push(0x40) // GMEM_ZEROINIT
        .push(0)
        .push(0x1000)
        .call("KERNEL", GLOBAL_ALLOC);
    exit_if_ax_zero(&mut p.code, 2);
    p.code
        .emit(&[0x50]) // push ax
        .call("KERNEL", GLOBAL_LOCK)
        .emit(&[0xA3, BIG, 0x00]) // mov [BIG],ax
        .emit(&[0x89, 0x16, BIG + 2, 0x00]); // mov [BIG+2],dx
    p.push_string(b"C:\\SRV.EXE\0");
    p.code
        .push(1)
        .call("KERNEL", WIN_EXEC)
        .emit(&[0x3D, 0x20, 0x00, 0x73, 0x06]) // cmp ax,20h; jae over
        .emit(&[0xB0, 0x03, 0xB4, 0x4C, 0xCD, 0x21]);
    // Until SRV's window is there: FindWindow("DIGITS", NULL), Yield.
    let find = p.code.here();
    p.push_string(b"DIGITS\0");
    p.code
        .push(0)
        .push(0)
        .call("USER", FIND_WINDOW)
        .emit(&[0x0B, 0xC0, 0x75, 0x08]) // or ax,ax; jnz found
        .call("KERNEL", YIELD);
    let back = find.wrapping_sub(p.code.here() + 3);
    p.code.emit(&[0xE9]).emit(&back.to_le_bytes());
    p.code.emit(&[0x8B, 0xF0]); // found: mov si,ax

    // SendMessage(SI, WM_GETTEXT, 14h, DS:BUFFER).
    send_buffer(&mut p, WM_GETTEXT, 0x14);
    p.code.emit(&[0x3D, 0x02, 0x00]); // cmp ax,2
    check(&mut p, &mut fails, 0x74, 4);
    p.code.emit(&[0x81, 0x3E, buf_lo, buf_hi, b'1', b'2']);
    check(&mut p, &mut fails, 0x74, 5);
    p.code.emit(&[0x81, 0x3E, buf2_lo, buf2_hi, b'3', b'4']);
    check(&mut p, &mut fails, 0x74, 6);

    // GetWindowText(SI, DS:BUFFER, 14h).
    p.code
        .emit(&[0xC7, 0x06, buf_lo, buf_hi, 0x00, 0x00])
        .emit(&[0xC7, 0x06, buf2_lo, buf2_hi, 0x00, 0x00])
        .emit(&[0x56, 0x1E])
        .push(BUFFER)
        .push(0x14)
        .call("USER", GET_WINDOW_TEXT)
        .emit(&[0x3D, 0x02, 0x00]);
    check(&mut p, &mut fails, 0x74, 7);
    p.code.emit(&[0x81, 0x3E, buf_lo, buf_hi, b'1', b'2']);
    check(&mut p, &mut fails, 0x74, 8);
    p.code.emit(&[0x81, 0x3E, buf2_lo, buf2_hi, b'3', b'4']);
    check(&mut p, &mut fails, 0x74, 9);

    // GetDlgItemInt(SI, 5, DS:TRANSLATED, FALSE).
    p.code
        .emit(&[0x56])
        .push(5)
        .emit(&[0x1E])
        .push(TRANSLATED as u16)
        .push(0)
        .call("USER", GET_DLG_ITEM_INT)
        .emit(&[0x3D, 0xD2, 0x04]); // cmp ax,1234
    check(&mut p, &mut fails, 0x74, 10);
    p.code.emit(&[0x83, 0x3E, TRANSLATED, 0x00, 0x01]);
    check(&mut p, &mut fails, 0x74, 11);

    // SendMessage(SI, WM_GETTEXT, 3000, the block).
    p.code
        .emit(&[0x56])
        .push(WM_GETTEXT)
        .push(3000)
        .emit(&[0xFF, 0x36, BIG + 2, 0x00, 0xFF, 0x36, BIG, 0x00])
        .call("USER", SEND_MESSAGE)
        .emit(&[0x3D, 0xB7, 0x0B]); // cmp ax,2999
    check(&mut p, &mut fails, 0x74, 12);
    p.code
        .emit(&[0xC4, 0x1E, BIG, 0x00]) // les bx,[BIG]
        .emit(&[0x26, 0x80, 0xBF, 0xB6, 0x0B, b'B']); // cmp byte es:[bx+2998]
    check(&mut p, &mut fails, 0x74, 13);
    p.code.emit(&[0x26, 0x80, 0xBF, 0xB7, 0x0B, 0x00]); // es:[bx+2999]
    check(&mut p, &mut fails, 0x74, 14);

    // SendMessage(SI, WM_SETTEXT, 0, the block's 2999 B's).
    p.code
        .emit(&[0x56])
        .push(WM_SETTEXT)
        .push(0)
        .emit(&[0xFF, 0x36, BIG + 2, 0x00, 0xFF, 0x36, BIG, 0x00])
        .call("USER", SEND_MESSAGE)
        .emit(&[0x3D, 0xB7, 0x0B]);
    check(&mut p, &mut fails, 0x74, 15);
    p.code.emit(&[0xB3, 0x01]); // mov bl,1

    // The end: PostMessage(SI, WM_CLOSE, 0, 0), and BL the exit code.
    let end = p.code.here();
    for at in fails {
        p.code.patch(at, end.wrapping_sub(at + 2));
    }
    p.code
        .emit(&[0x53, 0x56]) // push bx; push si
        .push(WM_CLOSE)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE)
        .emit(&[0x5B, 0x8A, 0xC3]) // pop bx; mov al,bl
        .exit_al();
    p.build()
}

/// How SRV.EXE (`intertask_server`) waits for the client's messages.
#[derive(Clone, Copy, PartialEq)]
enum Waits {
    /// In GetMessage, dispatching what it gets.
    GetMessage,
    /// In one Yield, then it ends with 34h if its procedure got
    /// WM_SETTEXT by then, else with 35h.
    Yield,
    /// It takes and dispatches what its queue holds with PeekMessage, and
    /// then calls WaitMessage until its procedure got WM_SETTEXT, and ends
    /// with 34h.
    WaitMessage,
    /// In one PeekMessage without PM_NOYIELD for WM_CLOSE only, which
    /// finds nothing and yields. The client posts WM_CLOSE during that
    /// yield, after its sends. Then it ends with 34h if PeekMessage
    /// returned FALSE and its procedure got WM_SETTEXT by then, 35h if
    /// it hadn't, 36h if PeekMessage returned TRUE.
    Peek,
}

/// SRV.EXE: the DIGITS windows of `digits_windows`, whose procedure
/// answers long texts too (`digits_procedure`), waiting as `waits` says.
/// With a message loop it ends with 33h when its window is destroyed.
fn intertask_server(waits: Waits) -> Vec<u8> {
    const MSG: u16 = 0x70;
    let mut p = Program::default();
    let proc_at = digits_windows(&mut p);
    if waits == Waits::Yield {
        p.code
            .call("KERNEL", YIELD)
            .emit(&[0x83, 0x3E, DIGITS_SET, 0x00, 0x00]) // cmp word [DIGITS_SET],0
            .emit(&[0xB0, 0x34, 0x75, 0x02, 0xB0, 0x35]) // mov al,34h; jne; mov al,35h
            .exit_al();
    }
    if waits == Waits::Peek {
        const WM_CLOSE: u16 = 0x10;
        p.code
            .emit(&[0x1E])
            .push(MSG)
            .push(0)
            .push(WM_CLOSE)
            .push(WM_CLOSE)
            .push(1) // PM_REMOVE
            .call("USER", PEEK_MESSAGE)
            .emit(&[0x0B, 0xC0, 0xB0, 0x36, 0x75, 0x0B]) // or ax,ax; mov al,36h; jnz end
            .emit(&[0x83, 0x3E, DIGITS_SET, 0x00, 0x00]) // cmp word [DIGITS_SET],0
            .emit(&[0xB0, 0x34, 0x75, 0x02, 0xB0, 0x35]) // mov al,34h; jne end; mov al,35h
            .exit_al();
    }
    if waits == Waits::WaitMessage {
        // WaitMessage returns at once while messages wait, as the
        // window's first WM_PAINT does.
        let peek = p.code.here();
        p.code
            .emit(&[0x1E])
            .push(MSG)
            .push(0)
            .push(0)
            .push(0)
            .push(1) // PM_REMOVE
            .call("USER", PEEK_MESSAGE)
            .emit(&[0x0B, 0xC0, 0x74, 0x0B]) // or ax,ax; jz waits
            .emit(&[0x1E])
            .push(MSG)
            .call("USER", DISPATCH_MESSAGE);
        let back = peek.wrapping_sub(p.code.here() + 2) as u8;
        p.code.emit(&[0xEB, back]); // jmp peek
        let again = p.code.here();
        p.code
            .call("USER", WAIT_MESSAGE)
            .emit(&[0x83, 0x3E, DIGITS_SET, 0x00, 0x00]); // cmp word [DIGITS_SET],0
        let back = again.wrapping_sub(p.code.here() + 2) as u8;
        p.code.emit(&[0x74, back]); // je again
        p.code.emit(&[0xB0, 0x34]).exit_al();
    }
    let get = p.code.here();
    p.code
        .emit(&[0x1E])
        .push(MSG)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", GET_MESSAGE)
        .emit(&[0x0B, 0xC0, 0x74, 0x0C]) // or ax,ax; jz quit
        .emit(&[0x1E])
        .push(MSG)
        .call("USER", DISPATCH_MESSAGE);
    let back = get.wrapping_sub(p.code.here() + 3);
    p.code.emit(&[0xE9]).emit(&back.to_le_bytes());
    p.code.emit(&[0xB0, 0x33]).exit_al(); // quit
    let proc = digits_procedure(&mut p, true);
    p.code.patch(proc_at, proc);
    p.build_named("SRV")
}

/// Whether a task ended with the exit code `code`, as the log says.
fn ended_with(log: &str, code: u8) -> bool {
    ended_at(log, code).is_some()
}

/// The line of the log that says a task ended with the exit code `code`.
fn ended_at(log: &str, code: u8) -> Option<usize> {
    let line = format!(" ended with exit code {:X}", code);
    log.lines()
        .position(|l| l.starts_with("[W16] Task ") && l.ends_with(&line))
}

#[test]
fn a_message_to_another_tasks_window_reaches_its_procedure_as_it_is() {
    // Windows 3.1 switches to the task whose window it is and calls its
    // procedure with the sender's wParam and lParam, and Windows 98's
    // 16-bit USER queues the message for that task untranslated: the
    // procedure writes into the sender's own buffer, all of it, whatever
    // length it returns, and gets the sender's string whole.
    let (_, log) = run_with("intertask", intertask_client(), |_, base| {
        std::fs::write(base.join("SRV.EXE"), intertask_server(Waits::GetMessage)).unwrap();
    });
    assert!(ended_with(&log, 1), "{log}");
    assert!(ended_with(&log, 0x33), "{log}");
}

#[test]
fn a_task_that_yields_receives_what_another_task_sends() {
    // Windows 3.1's Yield goes through USER's UserYield, which handles
    // the messages other tasks sent to the task (Wine's Yield16 calls
    // UserYield16). On Windows 95 a message sent while the task is in
    // Yield is handled there, and the reply lets the sender run on to its
    // end before Yield returns (#1913's measurements in 86Box): the
    // client's sends all reach the server's procedure during its one
    // Yield, and the client ends first.
    let (_, log) = run_with("intertask_yield", intertask_client(), |_, base| {
        std::fs::write(base.join("SRV.EXE"), intertask_server(Waits::Yield)).unwrap();
    });
    assert!(ended_with(&log, 1), "{log}");
    assert!(ended_with(&log, 0x34), "{log}");
    assert!(ended_at(&log, 1) < ended_at(&log, 0x34), "{log}");
}

#[test]
fn a_task_that_peeks_receives_what_another_task_sends_while_it_yields() {
    // A PeekMessage without PM_NOYIELD that finds no message yields
    // through UserYield, as Yield does. On Windows 95 a message another
    // task sends meanwhile is handled, the reply lets the sender run on
    // to its end, and PeekMessage then returns FALSE without looking at
    // the queue again (QPEEK's measurements in 86Box, #1914): the
    // client's sends all reach the server's procedure during its one
    // PeekMessage, the client ends first, and the WM_CLOSE it posted
    // meanwhile isn't returned.
    let (_, log) = run_with("intertask_peek", intertask_client(), |_, base| {
        std::fs::write(base.join("SRV.EXE"), intertask_server(Waits::Peek)).unwrap();
    });
    assert!(ended_with(&log, 1), "{log}");
    assert!(ended_with(&log, 0x34), "{log}");
    assert!(ended_at(&log, 1) < ended_at(&log, 0x34), "{log}");
}

#[test]
fn a_task_that_waits_for_a_message_receives_what_another_task_sends() {
    // Windows' WaitMessage handles the messages other tasks sent to the
    // task while it waits, as GetMessage does, and waits on: a server
    // that only calls WaitMessage answers the client's sends.
    let (_, log) = run_with("intertask_wait", intertask_client(), |_, base| {
        let server = intertask_server(Waits::WaitMessage);
        std::fs::write(base.join("SRV.EXE"), server).unwrap();
    });
    assert!(ended_with(&log, 1), "{log}");
    assert!(ended_with(&log, 0x34), "{log}");
}

#[test]
fn exit_windows_exec_runs_the_dos_program_after_windows() {
    // ExitWindowsExec("C:\D.COM", "/X") ends Windows, and D.COM then
    // runs at the prompt with "/X" as its command line: it ends with 5Ah
    // when it got it, 5Bh when not. Should the call come back, T.EXE
    // ends with 9.
    let mut code = Code::new();
    code.push_far(0);
    let exe_at = code.here() - 2;
    code.push_far(0);
    let params_at = code.here() - 2;
    code.call("USER", EXIT_WINDOWS_EXEC)
        .emit(&[0xB0, 0x09]) // mov al,9
        .exit_al();
    let exe = code.here();
    code.emit(b"C:\\D.COM\0");
    code.patch(exe_at, exe);
    let params = code.here();
    code.emit(b"/X\0");
    code.patch(params_at, params);
    let (exit, log) = run_with_prompts("exit_windows_exec", program(&code, CODE), 2, |_, dir| {
        std::fs::write(dir.join("D.COM"), D_COM).unwrap();
    });
    assert_eq!(exit, 0x5A, "{log}");
}

/// The DOS program ExitWindowsExec runs in these tests, C:\D.COM: it
/// ends with 5Ah when its command line is "/X", else with 5Bh.
const D_COM: [u8; 15] = [
    0x81, 0x3E, 0x82, 0x00, 0x2F, 0x58, // cmp word [82h],"/X"
    0xB8, 0x5A, 0x4C, // mov ax,4C5Ah
    0x74, 0x02, // je +2
    0xB0, 0x5B, // mov al,5Bh
    0xCD, 0x21, // int 21h
];

/// The owner-drawn item of the menu a window gets from its class points to
/// its text in the module's resource, as LoadMenu's do on Windows 98 SE
/// (fixtures/probe-menu-template-data). Its data was 1 before, and a
/// program that takes it for that pointer, as Chessmaster 4000 Turbo does,
/// ended with a protection fault.
#[test]
fn a_class_menus_owner_drawn_item_points_to_its_text() {
    const RT_MENU: u16 = 4;
    const WC: u8 = 0x20;
    // One item on the bar: MF_OWNERDRAW | MF_END, the ID 101, "One".
    let menu = b"\0\0\0\0\x80\x01\x65\0One\0";
    let mut p = Program::default();
    p.code.emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]) // mov [WC+4],cs
        .emit(&[0xC7, 0x06, WC + 18, 0x00, 0x01, 0x00]); // its menu, 1
    let name_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS)
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the next
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    p.push_string(b"ODMENU\0");
    p.push_string(b"\0");
    p.code.push((POPUP >> 16) as u16).push(POPUP as u16);
    for v in [0, 0, 200, 100, 0, 0] {
        p.code.push(v);
    }
    p.code
        .emit(&[0x57]) // push di: the instance
        .push(0)
        .push(0)
        .call("USER", CREATE_WINDOW)
        .emit(&[0xB0, 3]) // the owner was never asked
        .exit_al();
    // The window procedure ends the program with the first letter of the
    // text that WM_MEASUREITEM's itemData points to.
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0x83, 0x7E, 0x0C, 0x2C]) // cmp word [bp+0Ch],WM_MEASUREITEM
        .emit(&[0x75, 0x0E]) // jne default
        .emit(&[0xC4, 0x5E, 0x06]) // les bx,[bp+6]
        .emit(&[0x26, 0xC4, 0x5F, 0x0A]) // les bx,es:[bx+0Ah]
        .emit(&[0x26, 0x8A, 0x07]) // mov al,es:[bx]
        .exit_al()
        .emit(&[
            0xFF, 0x76, 0x0E, // default: push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", DEF_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    let name = p.code.here();
    p.code.emit(b"ODMENU\0");
    p.code.patch(name_at, name);
    p.place_strings();
    let exe = program_with_resources(
        &p.code,
        CODE,
        &[(ne::ResId::Int(RT_MENU), ne::ResId::Int(1), menu)],
    );
    let (exit, log) = run("class_menu_owner_drawn", exe);
    assert_eq!(exit, b'O', "{log}");
}

/// A program whose top-level window, of the class NOEND, refuses
/// WM_QUERYENDSESSION when its lParam is 0, as Windows 3.1's and
/// Windows 98's are for a 16-bit ExitWindows. It ends with 2 or 3 when
/// the class or the window can't be made. The code goes on after the
/// window is made.
fn refusing_window() -> Program {
    const WM_QUERYENDSESSION: u8 = 0x11;
    const WC: u8 = 0x20;
    let mut p = Program::default();
    p.code.emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    let name_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS)
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);
    p.push_string(b"NOEND\0");
    p.push_string(b"\0");
    p.code.push((POPUP >> 16) as u16).push(POPUP as u16);
    for v in [0, 0, 100, 60] {
        p.code.push(v);
    }
    p.code
        .push(0)
        .push(0)
        .emit(&[0x57]) // push di: the instance
        .push(0)
        .push(0)
        .call("USER", CREATE_WINDOW)
        .emit(&[0x0B, 0xC0, 0x75, 0x06])
        .emit(&[0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);
    let go_on = p.code.here() + 1;
    p.code.emit(&[0xE9, 0x00, 0x00]); // jmp over the procedure
    // The window procedure: 0 for WM_QUERYENDSESSION with lParam 0,
    // DefWindowProc's answer for the rest.
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0x83, 0x7E, 0x0C, WM_QUERYENDSESSION]) // cmp word [bp+0Ch],11h
        .emit(&[0x75, 0x10]) // jne default
        .emit(&[0x8B, 0x46, 0x06]) // mov ax,[bp+6]
        .emit(&[0x0B, 0x46, 0x08]) // or ax,[bp+8]
        .emit(&[0x75, 0x08]) // jnz default
        .emit(&[0x31, 0xC0, 0x31, 0xD2]) // xor ax,ax; xor dx,dx
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]) // pop bp; retf 0Ah
        .emit(&[
            0xFF, 0x76, 0x0E, // default: push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", DEF_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    let name = p.code.here();
    p.code.emit(b"NOEND\0");
    p.code.patch(name_at, name);
    let here = p.code.here();
    p.code.patch(go_on, here.wrapping_sub(go_on + 2));
    p
}

#[test]
fn exit_windows_exec_does_not_ask_the_calling_tasks_windows() {
    // Windows 98 leaves the calling task's windows out of a 16-bit
    // ExitWindows: a probe whose own window refuses WM_QUERYENDSESSION
    // calls ExitWindows(0, 0) on Windows 98 SE, and its window gets no
    // message while Windows shuts down (#1542). Microsoft Test's frame
    // refuses while its script runs, and Microsoft Setup's scripts call
    // ExitWindowsExec from that script to restart Windows.
    //
    // T.EXE's own window refuses, and ExitWindowsExec("C:\D.COM", "/X")
    // ends Windows all the same: D.COM runs and ends with 5Ah. 7 is a
    // call that returned FALSE, 9 one that returned TRUE.
    let mut p = refusing_window();
    p.push_string(b"C:\\D.COM\0");
    p.push_string(b"/X\0");
    p.code
        .call("USER", EXIT_WINDOWS_EXEC)
        .emit(&[0x0B, 0xC0, 0x74, 0x04]) // or ax,ax; jz refused
        .emit(&[0xB0, 0x09, 0xEB, 0x02]) // mov al,9; jmp done
        .emit(&[0xB0, 0x07]) // refused: mov al,7
        .exit_al();
    let (exit, log) = run_with_prompts("exit_windows_exec_own", p.build(), 2, |_, dir| {
        std::fs::write(dir.join("D.COM"), D_COM).unwrap();
    });
    assert_eq!(exit, 0x5A, "{log}");
}

/// T.EXE: the window of `refusing_window`, then it starts C:\X.EXE and
/// yields until X has ended, and ends with 20h (4 when X didn't start).
fn refusing_task() -> Vec<u8> {
    const X: u8 = 0x50;
    let mut p = refusing_window();
    p.push_string(b"C:\\X.EXE\0");
    p.code
        .push(1)
        .call("KERNEL", WIN_EXEC)
        .emit(&[0x3D, 0x20, 0x00, 0x73, 0x06]) // cmp ax,20h; jae started
        .emit(&[0xB0, 0x04, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0xA3, X, 0x00]); // started: mov [X],ax
    let wait = p.code.here();
    p.code
        .call("KERNEL", YIELD)
        .emit(&[0xFF, 0x36, X, 0x00]) // push word [X]
        .call("KERNEL", GET_MODULE_USAGE)
        .emit(&[0x0B, 0xC0]); // or ax,ax
    let back = wait.wrapping_sub(p.code.here() + 2) as u8;
    p.code.emit(&[0x75, back]); // jnz wait
    p.code.emit(&[0xB0, 0x20]).exit_al();
    p.build()
}

/// X.EXE: `call` pushes its arguments and calls ExitWindows or
/// ExitWindowsExec; X ends with 7 when the call returned FALSE, 9 when
/// it returned TRUE.
fn ending_task(call: impl FnOnce(&mut Program)) -> Vec<u8> {
    let mut p = Program::default();
    call(&mut p);
    p.code
        .emit(&[0x0B, 0xC0, 0x74, 0x04]) // or ax,ax; jz refused
        .emit(&[0xB0, 0x09, 0xEB, 0x02]) // mov al,9; jmp done
        .emit(&[0xB0, 0x07]) // refused: mov al,7
        .exit_al();
    p.build_named("X")
}

#[test]
fn exit_windows_exec_runs_nothing_when_another_tasks_window_refuses() {
    // T.EXE's window refuses WM_QUERYENDSESSION, so X.EXE's
    // ExitWindowsExec("C:\D.COM", "/X") returns FALSE and X ends with 7.
    // The command line must not be left to run at the prompt.
    let x = ending_task(|p| {
        p.push_string(b"C:\\D.COM\0");
        p.push_string(b"/X\0");
        p.code.call("USER", EXIT_WINDOWS_EXEC);
    });
    let (exit, log) = run_with("exit_windows_exec_refused", refusing_task(), |_, dir| {
        std::fs::write(dir.join("X.EXE"), x).unwrap();
        std::fs::write(dir.join("D.COM"), D_COM).unwrap();
    });
    assert_eq!(exit, 0x20, "{log}");
    assert!(ended_with(&log, 7), "{log}");
    assert!(!log.contains("ExitWindowsExec: DOS runs"), "{log}");
}

#[test]
fn exit_windows_asks_another_tasks_window_with_lparam_0() {
    // ExitWindows(0, 0) from a 16-bit task asks the other tasks' windows
    // with lParam 0, as Windows 98 SE does (#1542's probe): T.EXE's
    // window refuses only then, and X.EXE's call returns FALSE.
    let x = ending_task(|p| {
        p.code.push(0).push(0).push(0).call("USER", EXIT_WINDOWS);
    });
    let (exit, log) = run_with("exit_windows_refused", refusing_task(), |_, dir| {
        std::fs::write(dir.join("X.EXE"), x).unwrap();
    });
    assert_eq!(exit, 0x20, "{log}");
    assert!(ended_with(&log, 7), "{log}");
}

#[test]
fn exit_windows_ends_the_program() {
    // ExitWindows(EW_RESTARTWINDOWS, 0) comes back only when a window
    // refuses, and then the exit code is 9.
    let mut code = Code::new();
    code.push(0)
        .push(EW_RESTARTWINDOWS)
        .push(0)
        .call("USER", EXIT_WINDOWS)
        .emit(&[0xB0, 0x09]) // mov al,9
        .exit_al();
    let (exit, log) = run("exit_windows", program(&code, CODE));
    assert_eq!(exit, 0, "{log}");
}

#[test]
fn a_multi_line_edit_keeps_what_was_drawn_on_it_below_its_lines() {
    // A multi-line edit control erases its background in WM_ERASEBKGND,
    // and its WM_PAINT draws only its lines: each one's band, out to the
    // right edge, in the background color, an empty first line too.
    // Windows 98's USER.EXE does that, and a program that draws on the
    // control between the erase and the WM_PAINT keeps what it drew below
    // the lines, as Memphis Math does with an objective's sample. Here
    // RedrawWindow erases the empty control and leaves WM_PAINT to come,
    // the program blackens it through GetDC, and UpdateWindow paints it.
    // Exit code 1, or which check failed.
    const GET_DC: u16 = 66;
    const RELEASE_DC: u16 = 68;
    const UPDATE_WINDOW: u16 = 124;
    const REDRAW_WINDOW: u16 = 290;
    const PAT_BLT: u16 = 29;
    const GET_PIXEL: u16 = 83;
    const ES_MULTILINE: u32 = 0x0004;
    const RDW_INVALIDATE_ERASE_ERASENOW: u16 = 0x0205;
    const BLACKNESS: u16 = 0x0042;
    let mut p = Program::default();
    p.create_window(b"EDIT\0", POPUP | ES_MULTILINE, [0, 0, 200, 100], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    p.code.emit(&[0x56]).call("USER", UPDATE_WINDOW); // push si
    p.code
        .emit(&[0x56])
        .push(0) // no rectangle
        .push(0)
        .push(0) // no region
        .push(RDW_INVALIDATE_ERASE_ERASENOW)
        .call("USER", REDRAW_WINDOW);
    p.code.emit(&[0x56]).call("USER", GET_DC);
    p.code
        .emit(&[0x8B, 0xF8]) // mov di,ax
        .emit(&[0x57]) // push di
        .push(0)
        .push(0)
        .push(200)
        .push(100)
        .push(0) // the raster operation's high word
        .push(BLACKNESS)
        .call("GDI", PAT_BLT);
    p.code
        .emit(&[0x56, 0x57]) // push si, push di
        .call("USER", RELEASE_DC);
    p.code.emit(&[0x56]).call("USER", UPDATE_WINDOW);
    p.code.emit(&[0x56]).call("USER", GET_DC);
    p.code.emit(&[0x8B, 0xF8]); // mov di,ax
    // Below the first line: still black.
    p.code
        .emit(&[0x57])
        .push(100)
        .push(60)
        .call("GDI", GET_PIXEL);
    expect_ax(&mut p.code, 0, 2);
    p.code.emit(&[0x8B, 0xC2]); // mov ax,dx
    expect_ax(&mut p.code, 0, 3);
    // The empty first line: the window's color, white.
    p.code
        .emit(&[0x57])
        .push(100)
        .push(3)
        .call("GDI", GET_PIXEL);
    expect_ax(&mut p.code, 0xFFFF, 4);
    p.code.emit(&[0x8B, 0xC2]); // mov ax,dx
    expect_ax(&mut p.code, 0x00FF, 5);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("edit_keeps_drawing", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// The exit code `edit_colors_program` gives: the WM_CTLCOLOR types its
/// parent was asked for, bit 1 for CTLCOLOR_EDIT and bit 6 for
/// CTLCOLOR_STATIC; bit 0 if some of the text is black, bit 7 if some
/// is gray (COLOR_GRAYTEXT).
const ASKED_EDIT: u8 = 1 << 1;
const ASKED_STATIC: u8 = 1 << 6;
const BLACK_TEXT: u8 = 1 << 0;
const GRAY_TEXT: u8 = 1 << 7;

/// A program for the Windows `version` (0x030A, 0x0400) with an edit
/// control of the style `style` showing "WWWW", in a popup of its own
/// class whose procedure notes the type (lParam's high word) of each
/// WM_CTLCOLOR it gets and passes it on to DefWindowProc. The program
/// paints the edit with UpdateWindow, looks for black and gray pixels
/// through GetDC and GetPixel, and ends with the code ASKED_* and *_TEXT
/// say.
fn edit_colors_program(style: u32, version: u16) -> Vec<u8> {
    const SET_WINDOW_TEXT: u16 = 37;
    const GET_DC: u16 = 66;
    const UPDATE_WINDOW: u16 = 124;
    const GET_PIXEL: u16 = 83;
    const WM_CTLCOLOR: u8 = 0x19;
    // The WNDCLASS at 40h; the types asked for, the gray and black
    // pixels' counts, and where GetPixel looks.
    const WC: u8 = 0x40;
    const ASKED: u8 = 0x60;
    const GRAY: u8 = 0x62;
    const X: u8 = 0x64;
    const Y: u8 = 0x66;
    const BLACK: u8 = 0x68;
    let mut p = Program::default();
    p.code.emit(&[0x89, 0x3E, WC + 10, 0x00]); // mov [WC+10],di: the instance
    let proc_at = p.code.here() + 4;
    p.code
        .emit(&[0xC7, 0x06, WC + 2, 0x00, 0x00, 0x00]) // its procedure
        .emit(&[0x8C, 0x0E, WC + 4, 0x00]); // mov [WC+4],cs
    p.strings.push((p.code.here() + 4, b"COLORS\0"));
    p.code
        .emit(&[0xC7, 0x06, WC + 22, 0x00, 0x00, 0x00]) // its name
        .emit(&[0x8C, 0x0E, WC + 24, 0x00])
        .emit(&[0x1E])
        .push(WC as u16)
        .call("USER", REGISTER_CLASS);
    exit_if_ax_zero(&mut p.code, 2);
    p.create_window(b"COLORS\0", POPUP, [0, 0, 200, 100], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    exit_if_ax_zero(&mut p.code, 3);
    p.create_window(b"EDIT\0", CHILD | style, [0, 0, 100, 40], true, 5);
    exit_if_ax_zero(&mut p.code, 4);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    p.code.emit(&[0x56]); // push si
    p.push_string(b"WWWW\0");
    p.code.call("USER", SET_WINDOW_TEXT);
    p.code.emit(&[0x56]).call("USER", UPDATE_WINDOW);
    p.code.emit(&[0x56]).call("USER", GET_DC);
    p.code.emit(&[0x8B, 0xF8]); // mov di,ax
    // Every pixel of the first 20 rows and 60 columns.
    p.code.emit(&[0xC7, 0x06, Y, 0x00, 0x00, 0x00]); // mov word [Y],0
    let rows = p.code.here();
    p.code.emit(&[0xC7, 0x06, X, 0x00, 0x00, 0x00]); // mov word [X],0
    let columns = p.code.here();
    p.code
        .emit(&[0x57]) // push di
        .emit(&[0xFF, 0x36, X, 0x00]) // push word [X]
        .emit(&[0xFF, 0x36, Y, 0x00]) // push word [Y]
        .call("GDI", GET_PIXEL)
        .emit(&[0x8B, 0xC8, 0x0B, 0xCA]) // mov cx,ax; or cx,dx
        .emit(&[0x75, 0x06]) // jnz not black
        .emit(&[0xFF, 0x06, BLACK, 0x00]) // inc word [BLACK]
        .emit(&[0xEB, 0x0F]) // jmp next
        .emit(&[0x3D, 0x80, 0x80]) // not black: cmp ax,8080h
        .emit(&[0x75, 0x0A]) // jne next
        .emit(&[0x81, 0xFA, 0x80, 0x00]) // cmp dx,80h
        .emit(&[0x75, 0x04]) // jne next
        .emit(&[0xFF, 0x06, GRAY, 0x00]) // inc word [GRAY]
        .emit(&[0xFF, 0x06, X, 0x00]) // next: inc word [X]
        .emit(&[0x83, 0x3E, X, 0x00, 60]) // cmp word [X],60
        .emit(&[0x72, 0x00]); // jb columns
    let here = p.code.here();
    jump_here(&mut p.code, here - 1, columns);
    p.code
        .emit(&[0xFF, 0x06, Y, 0x00]) // inc word [Y]
        .emit(&[0x83, 0x3E, Y, 0x00, 20]) // cmp word [Y],20
        .emit(&[0x72, 0x00]); // jb rows
    let here = p.code.here();
    jump_here(&mut p.code, here - 1, rows);
    // AL: the types asked for, and the text's colors.
    p.code
        .emit(&[0xA0, ASKED, 0x00]) // mov al,[ASKED]
        .emit(&[0x83, 0x3E, BLACK, 0x00, 0x00]) // cmp word [BLACK],0
        .emit(&[0x74, 0x02, 0x0C, BLACK_TEXT]) // je over; or al,BLACK_TEXT
        .emit(&[0x83, 0x3E, GRAY, 0x00, 0x00]) // cmp word [GRAY],0
        .emit(&[0x74, 0x02, 0x0C, GRAY_TEXT]) // je over; or al,GRAY_TEXT
        .exit_al();
    // The window procedure: WM_CTLCOLOR's type noted as a bit at
    // SS:ASKED (the task's data segment), then DefWindowProc for every
    // message.
    let proc = p.code.here();
    p.code
        .emit(&[0x55, 0x8B, 0xEC]) // push bp; mov bp,sp
        .emit(&[0x83, 0x7E, 0x0C, WM_CTLCOLOR]) // cmp word [bp+0Ch] (msg)
        .emit(&[0x75, 0x0D]) // jne other
        .emit(&[0x8A, 0x4E, 0x08]) // mov cl,[bp+8] (lParam's high word)
        .emit(&[0xB8, 0x01, 0x00, 0xD3, 0xE0]) // mov ax,1; shl ax,cl
        .emit(&[0x36, 0x09, 0x06, ASKED, 0x00]) // or ss:[ASKED],ax
        .emit(&[
            0xFF, 0x76, 0x0E, // other: push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam)
            0xFF, 0x76, 0x06, // push [bp+6]
        ])
        .call("USER", DEF_WINDOW_PROC)
        .emit(&[0x5D, 0xCA, 0x0A, 0x00]); // pop bp; retf 0Ah
    p.code.patch(proc_at, proc);
    let mut file = p.build();
    let ne = u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()) as usize;
    file[ne + 0x3E..ne + 0x40].copy_from_slice(&version.to_le_bytes());
    file
}

const ES_MULTILINE: u32 = 0x0004;
const ES_READONLY: u32 = 0x0800;
const WS_DISABLED: u32 = 0x0800_0000;

#[test]
fn a_windows_3_programs_read_only_edit_asks_for_edit_colors() {
    // Windows 98's USER.EXE sends a program made for a Windows before
    // 4.0 WM_CTLCOLOR with CTLCOLOR_EDIT for a read-only edit, in the
    // multi-line edit's WM_ERASEBKGND and in WM_PAINT, as Windows 3.1
    // did. Memphis Math's CTL3D answers its read-only boxes that way.
    let program = edit_colors_program(ES_MULTILINE | ES_READONLY, 0x030A);
    let (exit, log) = run("edit_colors_read_only_3", program);
    assert_eq!(exit, ASKED_EDIT | BLACK_TEXT, "{log}");
}

#[test]
fn a_windows_3_programs_disabled_multi_line_edit_keeps_black_text() {
    // A disabled multi-line edit of a Windows 3.x program asks for
    // CTLCOLOR_EDIT too, and Windows 98 draws its text in the color
    // WM_CTLCOLOR set, black here.
    let program = edit_colors_program(ES_MULTILINE | WS_DISABLED, 0x030A);
    let (exit, log) = run("edit_colors_disabled_3", program);
    assert_eq!(exit, ASKED_EDIT | BLACK_TEXT, "{log}");
}

#[test]
fn a_windows_3_programs_disabled_single_line_edit_has_gray_text() {
    // A disabled single-line edit asks for CTLCOLOR_EDIT, and its text
    // is gray whatever version the program was made for.
    let program = edit_colors_program(WS_DISABLED, 0x030A);
    let (exit, log) = run("edit_colors_disabled_single_3", program);
    assert_eq!(exit, ASKED_EDIT | GRAY_TEXT, "{log}");
}

#[test]
fn a_windows_4_programs_read_only_or_disabled_edit_asks_for_static_colors() {
    // A program made for Windows 4.0 gets CTLCOLOR_STATIC for a
    // read-only or disabled edit, and a disabled one's text is gray.
    let program = edit_colors_program(ES_MULTILINE | WS_DISABLED, 0x0400);
    let (exit, log) = run("edit_colors_disabled_4", program);
    assert_eq!(exit, ASKED_STATIC | GRAY_TEXT, "{log}");
    let program = edit_colors_program(ES_MULTILINE | ES_READONLY, 0x0400);
    let (exit, log) = run("edit_colors_read_only_4", program);
    assert_eq!(exit, ASKED_STATIC | BLACK_TEXT, "{log}");
}

#[test]
fn the_desktops_instance_is_users_dgroup() {
    // GetWindowWord(GetDesktopWindow(), GWW_HINSTANCE) gives USER's
    // instance, its DGROUP, as LoadLibrary("USER.EXE") does, on Windows
    // 95 too (16CEh both). Civilization II's CIVJUMP.DLL reads and writes
    // the word at hwnd+6 in it, as a Windows 3.1 WND's hwndOwner: it must
    // be there for any HWND. GetWindowLong(GWL_HINSTANCE) gives the same
    // instance in AX. Exit code 1 when all holds.
    const GET_DESKTOP_WINDOW: u16 = 286;
    const GET_WINDOW_WORD: u16 = 133;
    const GET_WINDOW_LONG: u16 = 135;
    const LOAD_LIBRARY: u16 = 95;
    const GWW_HINSTANCE: u16 = 0xFFFA;
    let mut code = Code::new();
    code.call("USER", GET_DESKTOP_WINDOW)
        .emit(&[0x8B, 0xD8, 0x53, 0x50]) // mov bx,ax; push bx; push ax
        .push(GWW_HINSTANCE)
        .call("USER", GET_WINDOW_WORD)
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x0B, 0xC0, 0x75, 0x06, 0xB0, 0x02, 0xB4, 0x4C, 0xCD, 0x21]);
    let name_at = code.here() + 2;
    code.push_far(0)
        .call("KERNEL", LOAD_LIBRARY)
        .emit(&[0x3B, 0xC6, 0x74, 0x06, 0xB0, 0x03, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[0x5B, 0x53, 0x53]) // pop bx; push bx; push bx
        .push(GWW_HINSTANCE)
        .call("USER", GET_WINDOW_LONG)
        .emit(&[0x3B, 0xC6, 0x74, 0x06, 0xB0, 0x05, 0xB4, 0x4C, 0xCD, 0x21])
        .emit(&[
            0x5B, // pop bx
            0x8E, 0xC6, // mov es,si
            0x26, 0x8B, 0x47, 0x06, // mov ax,es:[bx+6]
            0x26, 0x89, 0x5F, 0x06, // mov es:[bx+6],bx
            0x26, 0x3B, 0x5F, 0x06, // cmp bx,es:[bx+6]
            0x74, 0x06, 0xB0, 0x04, 0xB4, 0x4C, 0xCD, 0x21, // je; or exit 4
            0xB0, 0x01, // mov al,1
        ])
        .exit_al();
    let name = code.here();
    code.patch(name_at, name);
    code.emit(b"USER.EXE\0");
    let (exit, log) = run("desktop_instance", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// A Windows 3.1 dialog with 8-point Helv uses seven pixels for
/// four horizontal dialog units. With six, Invention Studio's
/// heading wraps outside its control. Windows 98 SE uses six for the
/// same template in a program made for Windows 4.0
/// (fixtures/probe-dialog-units).
#[test]
fn win31_dialog_uses_bold_font_to_size_its_controls() {
    const CREATE_DIALOG_INDIRECT: u16 = 219;
    const GET_DLG_ITEM: u16 = 91;
    const GET_CLIENT_RECT: u16 = 33;
    let mut p = Program::default();
    p.code.emit(&[0x57]); // push di: instance
    p.push_string(&[
        0x40, 0, 0xC0, 0x80, // WS_POPUP | WS_CAPTION | DS_SETFONT
        1, 10, 0, 10, 0, 227, 0, 174, 0, // one control, dialog bounds
        0, 0, 0, 8, 0, b'H', b'e', b'l', b'v', 0, // 8-point Helv
        65, 0, 5, 0, 158, 0, 25, 0, 9, 0, // control bounds and ID
        0, 0, 0, 0x50, 0x82, 0, 0, // visible child, STATIC
    ]);
    p.code
        .push(0) // no owner
        .push(0)
        .push(0) // no dialog procedure
        .call("USER", CREATE_DIALOG_INDIRECT)
        .emit(&[0x50]) // push ax: dialog
        .push(9)
        .call("USER", GET_DLG_ITEM)
        .emit(&[0x50, 0x1E]) // push ax: control, push ds
        .push(0x80)
        .call("USER", GET_CLIENT_RECT)
        .emit(&[0xA1, 0x84, 0x00]) // mov ax,[84h]: right
        .exit_al();
    let mut exe = p.build();
    let ne = u32::from_le_bytes(exe[0x3C..0x40].try_into().unwrap()) as usize;
    for (version, width) in [(0x030Au16, 277u16), (0x0400, 237)] {
        exe[ne + 0x3E..ne + 0x40].copy_from_slice(&version.to_le_bytes());
        let (exit, log) = run(&format!("dialog_units_{version:x}"), exe.clone());
        assert_eq!(exit, width as u8, "version {version:x}: {log}");
    }
}

/// IsDialogMessage sends WM_GETDLGCODE with lParam pointing to MSG. When
/// the target is a 16-bit subclassed control, lParam must be thunked to a
/// 16:16 pointer to a MSG16 (and back to a 32-bit MSG in CallWindowProc),
/// otherwise dereferencing lParam as LPMSG faults with #GP.
#[test]
fn win16_wm_getdlgcode_thunks_msg_pointer() {
    const IS_DIALOG_MESSAGE: u16 = 90;
    const GWL_WNDPROC: u16 = 0xFFFC;
    const WM_GETDLGCODE: u16 = 0x0087;
    const WM_KEYDOWN: u16 = 0x0100;
    const VK_DOWN: u16 = 0x0028;

    let mut p = Program::default();
    p.create_window(b"STATIC\0", POPUP, [0, 0, 200, 100], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax (dialog)
    p.create_window(b"EDIT\0", CHILD | WS_TABSTOP, [10, 10, 100, 20], true, 1);
    p.code.emit(&[0x8B, 0xF8]); // mov di,ax (edit)
    p.code.emit(&[0x57]).push(GWL_WNDPROC).emit(&[0x0E]); // push di; push -4; push cs
    let proc_at = p.code.here() + 1;
    p.code
        .push(0)
        .call("USER", SET_WINDOW_LONG)
        .emit(&[
            0xA3,
            0x40,
            0x00, // mov [40h],ax
            0x89,
            0x16,
            0x42,
            0x00, // mov [42h],dx
            0x33,
            0xC0, // xor ax,ax
            0xA3,
            0x44,
            0x00, // mov [44h],ax (observed message)
            0xA3,
            0x46,
            0x00, // mov [46h],ax (observed wParam)
            0x89,
            0x3E,
            0x50,
            0x00, // mov [50h],di (MSG16.hwnd)
            0xC7,
            0x06,
            0x52,
            0x00, // mov word [52h],WM_KEYDOWN
            WM_KEYDOWN as u8,
            (WM_KEYDOWN >> 8) as u8,
            0xC7,
            0x06,
            0x54,
            0x00, // mov word [54h],VK_DOWN
            VK_DOWN as u8,
            (VK_DOWN >> 8) as u8,
            0xA3,
            0x56,
            0x00, // mov [56h],ax (lParam low)
            0xA3,
            0x58,
            0x00, // mov [58h],ax (lParam high)
            0xA3,
            0x5A,
            0x00, // mov [5Ah],ax (time low)
            0xA3,
            0x5C,
            0x00, // mov [5Ch],ax (time high)
            0xA3,
            0x5E,
            0x00, // mov [5Eh],ax (pt.x)
            0xA3,
            0x60,
            0x00, // mov [60h],ax (pt.y)
            0x56, // push si (dialog)
            0x1E, // push ds
        ])
        .push(0x0050)
        .call("USER", IS_DIALOG_MESSAGE)
        .emit(&[
            0x81,
            0x3E,
            0x44,
            0x00, // cmp word [44h],WM_KEYDOWN
            WM_KEYDOWN as u8,
            (WM_KEYDOWN >> 8) as u8,
            0x75,
            0x0C, // jne fail2 (+12)
            0x81,
            0x3E,
            0x46,
            0x00, // cmp word [46h],VK_DOWN
            VK_DOWN as u8,
            (VK_DOWN >> 8) as u8,
            0x75,
            0x08, // jne fail3 (+8)
            0xB0,
            0x01, // mov al,1
            0xEB,
            0x06, // jmp exit (+6)
            // fail2:
            0xB0,
            0x02, // mov al,2
            0xEB,
            0x02, // jmp exit (+2)
            // fail3:
            0xB0,
            0x03, // mov al,3
        ])
        .exit_al();

    let proc = p.code.here();
    p.code
        .emit(&[
            0x55, // push bp
            0x8B, 0xEC, // mov bp,sp
            0xFF, 0x36, 0x42, 0x00, // push [42h] (old proc seg)
            0xFF, 0x36, 0x40, 0x00, // push [40h] (old proc off)
            0xFF, 0x76, 0x0E, // push [bp+0Eh] (hwnd)
            0xFF, 0x76, 0x0C, // push [bp+0Ch] (msg)
            0xFF, 0x76, 0x0A, // push [bp+0Ah] (wParam)
            0xFF, 0x76, 0x08, // push [bp+8] (lParam high)
            0xFF, 0x76, 0x06, // push [bp+6] (lParam low)
        ])
        .call("USER", CALL_WINDOW_PROC)
        .emit(&[
            0x52, // push dx
            0x50, // push ax
            0x81,
            0x7E,
            0x0C, // cmp word [bp+0Ch],WM_GETDLGCODE
            WM_GETDLGCODE as u8,
            (WM_GETDLGCODE >> 8) as u8,
            0x75,
            0x19, // jne done (+25)
            0x8B,
            0x46,
            0x08, // mov ax,[bp+8]
            0x0B,
            0x46,
            0x06, // or ax,[bp+6]
            0x74,
            0x11, // jz done (+17)
            0xC4,
            0x5E,
            0x06, // les bx,[bp+6]
            0x26,
            0x8B,
            0x47,
            0x02, // mov ax,es:[bx+2] (MSG16.message)
            0xA3,
            0x44,
            0x00, // mov [44h],ax
            0x26,
            0x8B,
            0x47,
            0x04, // mov ax,es:[bx+4] (MSG16.wParam)
            0xA3,
            0x46,
            0x00, // mov [46h],ax
            // done:
            0x58, // pop ax
            0x5A, // pop dx
            0x5D, // pop bp
            0xCA,
            0x0A,
            0x00, // retf 0Ah
        ]);
    p.code.patch(proc_at, proc);
    let (exit, log) = run("wm_getdlgcode_msg16", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_combo_box_takes_an_index_of_ffff_as_windows_98_does() {
    // Windows 98 SE (fixtures/probe-win16-listbox-index): CB_SETITEMDATA
    // FFFFh gives every item the data and returns 1, CB_GETITEMHEIGHT
    // FFFFh gives the selection field's height, and CB_SETITEMHEIGHT
    // FFFFh sets it and returns 0. Exit code 1, or which check failed.
    const CB_GETITEMDATA16: u16 = 0x0410;
    const CB_SETITEMDATA16: u16 = 0x0411;
    const CB_SETITEMHEIGHT16: u16 = 0x0413;
    const CB_GETITEMHEIGHT16: u16 = 0x0414;
    const CBS_DROPDOWNLIST: u32 = 0x0003;
    let mut p = Program::default();
    p.create_window(
        b"COMBOBOX\0",
        POPUP | CBS_DROPDOWNLIST,
        [0, 0, 100, 100],
        false,
        0,
    );
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    send_string(&mut p, CB_ADDSTRING16, 0, b"a\0");
    send_string(&mut p, CB_ADDSTRING16, 0, b"b\0");
    send(&mut p, CB_SETITEMDATA16, 0xFFFF, 0x77);
    expect_ax(&mut p.code, 1, 2);
    send(&mut p, CB_GETITEMDATA16, 1, 0);
    expect_ax(&mut p.code, 0x77, 3);
    send(&mut p, CB_SETITEMHEIGHT16, 0xFFFF, 30);
    expect_ax(&mut p.code, 0, 4);
    send(&mut p, CB_GETITEMHEIGHT16, 0xFFFF, 0);
    expect_ax(&mut p.code, 30, 5);
    send(&mut p, CB_SETITEMHEIGHT16, 0xFFFF, 256);
    expect_ax(&mut p.code, 0xFFFF, 6);
    send(&mut p, CB_GETITEMHEIGHT16, 0xFFFE, 0);
    expect_ax(&mut p.code, 16, 7);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("cb_index_ffff", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn lb_setsel_moves_the_caret_to_the_item_it_selects() {
    // Windows 98 SE (fixtures/probe-win16-listbox-index): LB_SETSEL with
    // TRUE moves the caret and the anchor to the item, and with FALSE, or
    // for every item, leaves the caret. Exit code 1, or which check failed.
    const LB_GETANCHORINDEX16: u16 = 0x041E;
    let mut p = Program::default();
    list_of_three(&mut p, b"LISTBOX\0", LBS_EXTENDEDSEL, LB_ADDSTRING16);
    send(&mut p, LB_SETSEL16, 1, 2);
    send(&mut p, LB_GETCARETINDEX16, 0, 0);
    expect_ax(&mut p.code, 2, 2);
    send(&mut p, LB_GETANCHORINDEX16, 0, 0);
    expect_ax(&mut p.code, 2, 5);
    send(&mut p, LB_SETSEL16, 0, 1);
    send(&mut p, LB_GETCARETINDEX16, 0, 0);
    expect_ax(&mut p.code, 2, 3);
    send(&mut p, LB_SETSEL16, 1, 0xFFFF);
    send(&mut p, LB_GETCARETINDEX16, 0, 0);
    expect_ax(&mut p.code, 2, 4);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("lb_setsel_caret", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn a_single_selection_list_refuses_lb_setsel_and_a_top_index_past_the_end() {
    // Windows 98 SE (fixtures/probe-win16-listbox-index): LB_SETSEL
    // returns LB_ERR in a single-selection list and keeps the selection,
    // and so does LB_SETTOPINDEX with the count. Exit code 1, or which
    // check failed.
    let mut p = Program::default();
    list_of_three(&mut p, b"LISTBOX\0", 0, LB_ADDSTRING16);
    send(&mut p, LB_SETCURSEL16, 0, 0);
    send(&mut p, LB_SETSEL16, 1, 1);
    expect_ax(&mut p.code, 0xFFFF, 2);
    send(&mut p, LB_GETCURSEL16, 0, 0);
    expect_ax(&mut p.code, 0, 3);
    send(&mut p, LB_SETTOPINDEX16, 3, 0);
    expect_ax(&mut p.code, 0xFFFF, 4);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("lb_single_setsel", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn functions_new_in_windows_3_1_do_what_windows_98_does() {
    // As Windows 98 SE answers (fixtures/probe-win16-user-31). DX has the
    // high word of GetMessageExtraInfo's long. Exit code 1, or which
    // check failed.
    const CLIP_CURSOR: u16 = 16;
    const VALIDATE_RECT: u16 = 127;
    const OPEN_CLIPBOARD: u16 = 137;
    const LOAD_MENU_INDIRECT: u16 = 220;
    const GET_OPEN_CLIPBOARD_WINDOW: u16 = 248;
    const GET_MENU_ITEM_COUNT: u16 = 263;
    const GET_MENU_ITEM_ID: u16 = 264;
    const GET_MESSAGE_EXTRA_INFO: u16 = 288;
    const GET_CLIP_CURSOR: u16 = 309;
    const SCROLL_WINDOW_EX: u16 = 319;
    const ENABLE_HARDWARE_INPUT: u16 = 331;
    const GET_PRIORITY_CLIPBOARD_FORMAT: u16 = 402;
    const DLG_DIR_SELECT_EX: u16 = 422;
    const PUSH_BUFFER: [u8; 4] = [0x1E, 0x68, BUFFER as u8, (BUFFER >> 8) as u8];
    // A popup of New (101), a separator and Exit (102), then Help (103).
    const TEMPLATE: &[u8] =
        b"\0\0\0\0\x10\0Game\0\0\0\x65\0New\0\0\0\0\0\0\x80\0\x66\0Exit\0\x80\0\x67\0Help\0";
    let mut p = Program::default();
    p.create_window(b"LISTBOX\0", POPUP, [0, 0, 100, 100], false, 7);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax

    p.code.push(0).call("USER", ENABLE_HARDWARE_INPUT);
    expect_ax(&mut p.code, 1, 2);
    p.code.push(1).call("USER", ENABLE_HARDWARE_INPUT);
    expect_ax(&mut p.code, 0, 3);

    p.push_string(TEMPLATE);
    p.code
        .call("USER", LOAD_MENU_INDIRECT)
        .emit(&[0x8B, 0xF8, 0x57]) // mov di,ax; push di
        .call("USER", GET_MENU_ITEM_COUNT);
    expect_ax(&mut p.code, 2, 4);
    p.code
        .emit(&[0x57]) // push di
        .push(1)
        .call("USER", GET_MENU_ITEM_ID);
    expect_ax(&mut p.code, 103, 5);

    p.code.call("USER", GET_OPEN_CLIPBOARD_WINDOW);
    expect_ax(&mut p.code, 0, 6);
    p.code
        .emit(&[0x56]) // push si
        .call("USER", OPEN_CLIPBOARD)
        .call("USER", GET_OPEN_CLIPBOARD_WINDOW)
        .emit(&[0x2B, 0xC6]); // sub ax,si
    expect_ax(&mut p.code, 0, 7);
    p.push_string(b"\x01\0");
    p.code.push(1).call("USER", GET_PRIORITY_CLIPBOARD_FORMAT);
    expect_ax(&mut p.code, 0, 8);

    p.code
        .call("USER", GET_MESSAGE_EXTRA_INFO)
        .emit(&[0x0B, 0xC2]); // or ax,dx
    expect_ax(&mut p.code, 0, 9);

    // A clip past the screen's edges comes back as it was given.
    p.push_string(b"\xEC\xFF\xE2\xFF\xDC\0\x82\0");
    p.code
        .call("USER", CLIP_CURSOR)
        .emit(&PUSH_BUFFER)
        .call("USER", GET_CLIP_CURSOR);
    expect_buffer(&mut p.code, b"\xEC\xFF\xE2\xFF\xDC\0\x82\0", 10);

    // The strip on the left that a scroll by 5 uncovers. The list box's
    // client area is 98 by 98 at most. It has nothing to paint, or no part
    // of it would be copied.
    p.code
        .emit(&[0x56]) // push si
        .push(0)
        .push(0)
        .call("USER", VALIDATE_RECT);
    p.code.emit(&[0x56]).push(5).push(0); // push si
    p.push_string(b"\x0A\0\x0A\0\x32\0\x28\0");
    p.push_string(b"\x0A\0\x0A\0\x32\0\x28\0");
    p.code
        .push(0)
        .emit(&PUSH_BUFFER)
        .push(0)
        .call("USER", SCROLL_WINDOW_EX);
    expect_ax(&mut p.code, 2, 11);
    expect_buffer(&mut p.code, b"\x0A\0\x0A\0\x0F\0\x28\0", 12);

    // No such list box in the list box: nothing is written.
    p.code
        .emit(&[0x56]) // push si
        .emit(&PUSH_BUFFER)
        .push(8)
        .push(7)
        .call("USER", DLG_DIR_SELECT_EX);
    expect_ax(&mut p.code, 0, 13);
    expect_buffer(&mut p.code, b"\x0A\0", 14);
    // One with nothing selected gives an empty string. Windows writes to
    // the buffer too, but the probe's log doesn't say what.
    p.create_window(b"LISTBOX\0", CHILD, [0, 0, 50, 50], true, 8);
    p.code
        .emit(&[0x56]) // push si
        .emit(&PUSH_BUFFER)
        .push(8)
        .push(8)
        .call("USER", DLG_DIR_SELECT_EX);
    expect_ax(&mut p.code, 0, 15);
    expect_buffer(&mut p.code, b"\0\0", 16);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("user_31_functions", p.build());
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn null_pointers_to_windows_3_1_functions_are_left_alone() {
    // A null buffer: the program goes on, and the interrupt vectors at
    // linear address 0 stay as they are. Exit code 1, or which check
    // failed.
    const ZERO_SELECTOR: u16 = 183; // KERNEL's __0000H
    const DLG_DIR_SELECT_EX: u16 = 422;
    const DLG_DIR_SELECT_COMBO_BOX_EX: u16 = 423;
    let mut p = Program::default();
    p.create_window(b"LISTBOX\0", POPUP, [0, 0, 100, 100], false, 7);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    p.create_window(b"LISTBOX\0", CHILD, [0, 0, 50, 50], true, 8);
    p.create_window(b"COMBOBOX\0", CHILD, [0, 50, 50, 50], true, 9);

    let zero = p.code.here() + 1;
    p.code.emit(&[
        0xBF, 0xFF, 0xFF, // mov di,__0000H
        0x8E, 0xC7, // mov es,di
        0x26, 0x66, 0xFF, 0x36, 0x00, 0x00, // push dword es:[0]
        0x26, 0x66, 0xFF, 0x36, 0x04, 0x00, // push dword es:[4]
    ]);
    let kernel = p.code.module("KERNEL");
    let target = ne::Target::Ordinal {
        module: kernel,
        ordinal: ZERO_SELECTOR,
    };
    p.code.fixup(zero, ne::ADDR_OFFSET, target);

    for (ordinal, id, fail) in [
        (DLG_DIR_SELECT_EX, 8, 3),
        (DLG_DIR_SELECT_COMBO_BOX_EX, 9, 4),
    ] {
        p.code
            .emit(&[0x56]) // push si
            .push(0)
            .push(0)
            .push(8)
            .push(id)
            .call("USER", ordinal);
        expect_ax(&mut p.code, 0, fail);
    }

    p.code.emit(&[0x8E, 0xC7]); // mov es,di
    for (at, fail) in [(4, 5), (0, 6)] {
        p.code
            .emit(&[0x66, 0x58]) // pop eax
            .emit(&[0x26, 0x66, 0x3B, 0x06, at, 0x00]) // cmp eax,es:[at]
            .emit(&[0x74, 0x06]) // je over the next
            .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
    }
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("user_31_null_pointers", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// GetMessageExtraInfo gives what DI and SI had at the keybd_event or
/// mouse_event of the last message, as on Windows 98 SE
/// (fixtures/probe-win16-user-31), and 0 after one without any. Exit code
/// 1, or which check failed.
#[test]
fn a_message_has_the_extra_information_of_its_event() {
    const SET_CAPTURE: u16 = 18;
    const SET_FOCUS: u16 = 22;
    const PEEK_MESSAGE: u16 = 109;
    const GET_MESSAGE_EXTRA_INFO: u16 = 288;
    const KEYBD_EVENT: u16 = 289;
    const MOUSE_EVENT: u16 = 299;
    const WM_KEYDOWN: u16 = 0x0100;
    const WM_KEYUP: u16 = 0x0101;
    const WM_LBUTTONDOWN: u16 = 0x0201;
    let mut p = Program::default();
    p.create_window(b"LISTBOX\0", POPUP, [0, 0, 100, 100], false, 7);
    p.code
        .emit(&[0x50, 0x50]) // push ax; push ax
        .call("USER", SET_FOCUS)
        .call("USER", SET_CAPTURE);
    // A key down with 5678:1234, its release with nothing and a button
    // with 0:4321.
    for (ax, event, si, di, msg, fail) in [
        (0x0041, KEYBD_EVENT, 0x1234, 0x5678, WM_KEYDOWN, 2),
        (0x8041, KEYBD_EVENT, 0, 0, WM_KEYUP, 5),
        (0x0002, MOUSE_EVENT, 0x4321, 0, WM_LBUTTONDOWN, 8),
    ] {
        let bx: u16 = if event == KEYBD_EVENT { 0x1E } else { 0 };
        for (mov, v) in [(0xB8, ax), (0xBB, bx), (0xB9, 0u16), (0xBE, si), (0xBF, di)] {
            let [lo, hi] = v.to_le_bytes();
            p.code.emit(&[mov, lo, hi]); // mov ax, bx, cx, si, di
        }
        p.code
            .call("USER", event)
            .emit(&[0x1E]) // push ds
            .push(BUFFER)
            .push(0) // any window
            .push(msg)
            .push(msg)
            .push(1) // PM_REMOVE
            .call("USER", PEEK_MESSAGE);
        expect_ax(&mut p.code, 1, fail);
        p.code.call("USER", GET_MESSAGE_EXTRA_INFO).emit(&[0x52]); // push dx
        expect_ax(&mut p.code, si, fail + 1);
        p.code.emit(&[0x58]); // pop ax
        expect_ax(&mut p.code, di, fail + 2);
    }
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("user_31_extra_info", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// GetClipCursor and SPI_GETWORKAREA with a selector that isn't there
/// give 0, as on Windows 98 SE (fixtures/probe-win16-user-31). Exit code
/// 1, or which check failed.
#[test]
fn a_rectangle_with_a_bad_selector_gives_0() {
    const GET_CLIP_CURSOR: u16 = 309;
    const SYSTEM_PARAMETERS_INFO: u16 = 483;
    const SPI_GETWORKAREA: u16 = 48;
    const BAD: u16 = 0xFFF7;
    let mut p = Program::default();
    p.code.push(BAD).push(0).call("USER", GET_CLIP_CURSOR);
    expect_ax(&mut p.code, 0, 2);
    p.code.push(SPI_GETWORKAREA).push(0).push(BAD).push(0).push(0);
    p.code.call("USER", SYSTEM_PARAMETERS_INFO);
    expect_ax(&mut p.code, 0, 3);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("user_31_bad_selector", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// A program that calls USER's `ordinal` with a null pointer.
fn null_pointer(test: &str, ordinal: u16) {
    let mut p = Program::default();
    p.code.push(0).push(0).call("USER", ordinal);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    run(test, p.build());
}

/// Windows 98 SE ends a program that gives GetClipCursor a null pointer
/// (fixtures/probe-win16-user-31).
#[test]
#[should_panic(expected = "ended: a general protection fault")]
fn a_null_rectangle_for_get_clip_cursor_ends_the_program() {
    null_pointer("user_31_null_rect", 309);
}

/// The same for LoadMenuIndirect.
#[test]
#[should_panic(expected = "ended: a general protection fault")]
fn a_null_template_for_load_menu_indirect_ends_the_program() {
    null_pointer("user_31_null_menu", 220);
}

/// And for LoadMenuIndirect with a selector that isn't there.
#[test]
#[should_panic(expected = "ended: a general protection fault")]
fn a_bad_selector_for_load_menu_indirect_ends_the_program() {
    let mut p = Program::default();
    p.code.push(0xFFF7).push(0).call("USER", 220);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    run("user_31_bad_menu", p.build());
}

/// SetWindowWord(GWL_STYLE) changes the style's low half alone, as on
/// Windows 98 (fixtures/probe-window-word): the window stays a child.
/// Chessmaster 4000 Turbo's lists do this as they are created, and the
/// game then asks for their parent. Another window has its menu in place of
/// an ID, and the window procedure stays.
#[test]
fn set_window_word_changes_the_styles_low_half() {
    const GET_PARENT: u16 = 46;
    const GET_WINDOW_WORD: u16 = 133;
    const SET_WINDOW_WORD: u16 = 134;
    const CREATE_MENU: u16 = 151;
    const GET_MENU: u16 = 157;
    const SET_MENU: u16 = 158;
    const GWL_WNDPROC: u16 = 0xFFFC;
    const GWL_ID: u16 = 0xFFF4;
    const GWL_STYLE: u16 = 0xFFF0;
    const PUSH_SI: u8 = 0x56;
    const PUSH_DI: u8 = 0x57;
    fn get(p: &mut Program, window: u8, index: u16) {
        p.code.emit(&[window]).push(index).call("USER", GET_WINDOW_WORD);
    }
    fn set(p: &mut Program, window: u8, index: u16, value: u16) {
        p.code.emit(&[window]).push(index).push(value).call("USER", SET_WINDOW_WORD);
    }
    let mut p = Program::default();
    p.create_window(b"STATIC\0", POPUP, [0, 0, 100, 60], false, 0);
    p.code.emit(&[0x8B, 0xF0]); // mov si,ax
    p.create_window(b"STATIC\0", CHILD | 0x0002, [0, 0, 50, 20], true, 0x1234);
    p.code.emit(&[0x8B, 0xF8]); // mov di,ax
    set(&mut p, PUSH_DI, GWL_STYLE, 0x0001);
    expect_ax(&mut p.code, 0x0002, 2);
    get(&mut p, PUSH_DI, GWL_STYLE);
    expect_ax(&mut p.code, 0x0001, 3);
    p.code
        .emit(&[PUSH_DI])
        .call("USER", GET_PARENT)
        .emit(&[0x2B, 0xC6]); // sub ax,si
    expect_ax(&mut p.code, 0, 4);
    set(&mut p, PUSH_DI, GWL_ID, 0x0077);
    expect_ax(&mut p.code, 0x1234, 5);
    get(&mut p, PUSH_DI, GWL_ID);
    expect_ax(&mut p.code, 0x0077, 6);
    set(&mut p, PUSH_SI, GWL_ID, 0x0077);
    get(&mut p, PUSH_SI, GWL_ID);
    expect_ax(&mut p.code, 0, 7);
    // With a menu from SetMenu, the word is that menu. A number that is
    // none takes it away.
    p.code
        .call("USER", CREATE_MENU)
        .emit(&[0x50, PUSH_SI, 0x50]) // push ax: kept, then the arguments
        .call("USER", SET_MENU);
    get(&mut p, PUSH_SI, GWL_ID);
    p.code.emit(&[0x59, 0x51, 0x2B, 0xC1]); // pop cx; push cx; sub ax,cx
    expect_ax(&mut p.code, 0, 10);
    set(&mut p, PUSH_SI, GWL_ID, 0x0077);
    p.code.emit(&[0x59, 0x2B, 0xC1]); // pop cx; sub ax,cx
    expect_ax(&mut p.code, 0, 11);
    p.code.emit(&[PUSH_SI]).call("USER", GET_MENU);
    expect_ax(&mut p.code, 0, 12);
    // Its offset is the same before and after.
    get(&mut p, PUSH_DI, GWL_WNDPROC);
    p.code.emit(&[0x50]); // push ax
    set(&mut p, PUSH_DI, GWL_WNDPROC, 0x0099);
    expect_ax(&mut p.code, 0, 8);
    get(&mut p, PUSH_DI, GWL_WNDPROC);
    p.code.emit(&[0x59, 0x2B, 0xC1]); // pop cx; sub ax,cx
    expect_ax(&mut p.code, 0, 9);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("user_window_word", p.build());
    assert_eq!(exit, 1, "{log}");
}

/// In a program for Windows 4.0 SetWindowWord(GWL_STYLE) replaces the whole
/// style (fixtures/probe-window-word): the high word, WS_POPUP here, goes.
#[test]
fn set_window_word_replaces_the_style_for_a_program_for_windows_4() {
    const SET_WINDOW_WORD: u16 = 134;
    const GET_WINDOW_LONG: u16 = 135;
    const GWL_STYLE: u16 = 0xFFF0;
    const PUSH_DI: u8 = 0x57;
    let mut p = Program::default();
    p.create_window(b"STATIC\0", POPUP | 0x0002, [0, 0, 50, 20], false, 0);
    p.code
        .emit(&[0x8B, 0xF8, PUSH_DI]) // mov di,ax
        .push(GWL_STYLE)
        .push(0x0001)
        .call("USER", SET_WINDOW_WORD);
    expect_ax(&mut p.code, 0x0002, 2);
    p.code
        .emit(&[PUSH_DI])
        .push(GWL_STYLE)
        .call("USER", GET_WINDOW_LONG);
    expect_ax(&mut p.code, 0x0001, 3);
    p.code
        .emit(&[PUSH_DI])
        .push(GWL_STYLE)
        .call("USER", GET_WINDOW_LONG)
        // The high half, without what USER adds to a top-level window.
        .emit(&[0x8B, 0xC2, 0x25, 0x00, 0x80]); // mov ax,dx; and ax,8000h
    expect_ax(&mut p.code, 0, 4);
    p.code.emit(&[0xB0, 0x01]).exit_al();
    let mut exe = p.build();
    let ne = u32::from_le_bytes(exe[0x3C..0x40].try_into().unwrap()) as usize;
    exe[ne + 0x3E..ne + 0x40].copy_from_slice(&0x0400u16.to_le_bytes());
    let (exit, log) = run("user_window_word_40", exe);
    assert_eq!(exit, 1, "{log}");
}

/// A BS_USERBUTTON of a program for Windows 3.10 or later has the style
/// BS_PUSHBUTTON once it is made. One of an older program stays a user
/// button, which its parent draws on BN_PAINT, and so does one with BS_ICON
/// before 4.0 (fixtures/probe-button-settext).
#[test]
fn a_user_button_is_a_push_button_for_a_program_for_windows_3_10() {
    const GET_WINDOW_LONG: u16 = 135;
    const GWL_STYLE: u16 = 0xFFF0;
    const BS_USERBUTTON: u32 = 0x0008;
    const BS_ICON: u32 = 0x0040;
    for (style, kinds) in [(0, [8, 0, 0]), (BS_ICON, [8, 8, 0])] {
        let mut p = Program::default();
        p.create_window(b"BUTTON\0", POPUP | BS_USERBUTTON | style, [0, 0, 50, 20], false, 0);
        p.code
            .emit(&[0x50]) // push ax
            .push(GWL_STYLE)
            .call("USER", GET_WINDOW_LONG)
            .emit(&[0x24, 0x0F]) // and al,0Fh
            .exit_al();
        let mut exe = p.build();
        let ne = u32::from_le_bytes(exe[0x3C..0x40].try_into().unwrap()) as usize;
        for (version, kind) in [0x0300u16, 0x030A, 0x0400].into_iter().zip(kinds) {
            exe[ne + 0x3E..ne + 0x40].copy_from_slice(&version.to_le_bytes());
            let (exit, log) = run(&format!("user_button_{version:x}_{style:x}"), exe.clone());
            assert_eq!(exit, kind, "version {version:x}, style {style:x}: {log}");
        }
    }
}
