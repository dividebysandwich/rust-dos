//! Win16 MDI message translation: WM_MDIACTIVATE, WM_MDIGETACTIVE, and
//! WM_MDISETMENU match Windows 98 SE (`fixtures/probe-win16-mdi`).

use crate::win16;
use rust_dos::config::WindowsVersion;

use win16::{CODE, Code, program, run_with};

const WM_MDICREATE: u16 = 0x0220;
const WM_MDIDESTROY: u16 = 0x0221;
const WM_MDIACTIVATE: u16 = 0x0222;
const WM_MDIRESTORE: u16 = 0x0223;
const WM_MDIMAXIMIZE: u16 = 0x0225;
const WM_MDIGETACTIVE: u16 = 0x0229;
const WM_MDISETMENU: u16 = 0x0230;

// Data-segment offsets (kept below 0x0100, outside the task stack at 0x0100..0x0900).
const HINST: u16 = 0x0020;
const FRAME: u16 = 0x0022;
const CLIENT: u16 = 0x0024;
const C1: u16 = 0x0026;
const C2: u16 = 0x0028;
const MAIN_MENU: u16 = 0x002A;
const WIN_MENU: u16 = 0x002C;
const ALT_MENU: u16 = 0x002E;
const ALT_WIN: u16 = 0x0030;
const WC: u16 = 0x0034; // 26 bytes (0x0034..0x004E)
const CCS: u16 = 0x0050; // 4 bytes (0x0050..0x0054)
const MCS: u16 = 0x0054; // 26 bytes (0x0054..0x006E)
const ACT_COUNT: u16 = 0x0070;
/// Recorded WM_MDIACTIVATE deliveries (up to 8): 4 words each (hwnd, wp, lp_lo, lp_hi).
const ACT_LOG: u16 = 0x0072; // 0x0072..0x00B2
const ACT_CAP: u8 = 8;

fn place_str(code: &mut Code, s: &[u8]) -> u16 {
    let at = code.here();
    code.emit(s).emit(&[0]);
    at
}

fn lo(v: u16) -> u8 {
    v as u8
}

fn hi(v: u16) -> u8 {
    (v >> 8) as u8
}

fn or_fail(code: &mut Code, fail: u8) {
    code.emit(&[0x74, 0x06]) // je +6
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

fn expect_ax(code: &mut Code, val: u16, fail: u8) {
    code.emit(&[0x3D, lo(val), hi(val)]);
    or_fail(code, fail);
}

fn expect_dx(code: &mut Code, val: u16, fail: u8) {
    code.emit(&[0x81, 0xFA, lo(val), hi(val)]);
    or_fail(code, fail);
}

fn expect_ax_mem(code: &mut Code, mem: u16, fail: u8) {
    // cmp ax, [mem]
    code.emit(&[0x3B, 0x06, lo(mem), hi(mem)]);
    or_fail(code, fail);
}

fn expect_mem_val(code: &mut Code, mem: u16, val: u16, fail: u8) {
    code.emit(&[0x81, 0x3E, lo(mem), hi(mem), lo(val), hi(val)]);
    or_fail(code, fail);
}

fn expect_mem_eq_mem(code: &mut Code, a: u16, b: u16, fail: u8) {
    // mov ax,[a]; cmp ax,[b]
    code.emit(&[0xA1, lo(a), hi(a), 0x3B, 0x06, lo(b), hi(b)]);
    or_fail(code, fail);
}

fn push_mem(code: &mut Code, mem: u16) {
    code.emit(&[0xFF, 0x36, lo(mem), hi(mem)]);
}

/// Check how many items the frame's menu bar has.
fn expect_items(code: &mut Code, count: u16, fail: u8) {
    push_mem(code, MAIN_MENU);
    code.call("USER", 263); // GetMenuItemCount
    expect_ax(code, count, fail);
}

/// Check recorded activation record `idx` (0-based):
/// (expected_hwnd_mem, expected_wp, expected_lo_mem, expected_hi_mem_or_zero).
fn check_act(
    code: &mut Code,
    idx: u16,
    hwnd_mem: u16,
    wp: u16,
    lo_mem: u16,
    hi_mem: Option<u16>,
    base_fail: u8,
) {
    let rec = ACT_LOG + idx * 8;
    expect_mem_eq_mem(code, rec, hwnd_mem, base_fail);
    expect_mem_val(code, rec + 2, wp, base_fail + 1);
    expect_mem_eq_mem(code, rec + 4, lo_mem, base_fail + 2);
    match hi_mem {
        Some(m) => expect_mem_eq_mem(code, rec + 6, m, base_fail + 3),
        None => expect_mem_val(code, rec + 6, 0, base_fail + 3),
    }
}

#[test]
fn win16_mdi_activate_getactive_and_setmenu_translate() {
    let mut code = Code::new();
    // Save hInstance (DI at Win16 entry).
    code.emit(&[0x89, 0x3E, lo(HINST), hi(HINST)]);

    // Register Frame class (WC: proc = frame_proc, hInst = DI, name = "F16").
    // mov word [WC+4], cs; mov [WC+10], di; mov [WC+24], cs
    let frame_proc_patch = code.here() + 4;
    code.emit(&[0xC7, 0x06, lo(WC + 2), hi(WC + 2), 0, 0]);
    code.emit(&[0x8C, 0x0E, lo(WC + 4), hi(WC + 4)]);
    code.emit(&[0x89, 0x3E, lo(WC + 10), hi(WC + 10)]);
    let frame_cls_patch = code.here() + 4;
    code.emit(&[0xC7, 0x06, lo(WC + 22), hi(WC + 22), 0, 0]);
    code.emit(&[0x8C, 0x0E, lo(WC + 24), hi(WC + 24)]);
    code.emit(&[0x1E]).push(WC).call("USER", 57); // RegisterClass
    code.emit(&[0x09, 0xC0, 0x75, 0x06, 0xB0, 2, 0xB4, 0x4C, 0xCD, 0x21]);

    // Register Child class ("C16", proc = child_proc).
    let child_proc_patch = code.here() + 4;
    code.emit(&[0xC7, 0x06, lo(WC + 2), hi(WC + 2), 0, 0]);
    let child_cls_patch = code.here() + 4;
    code.emit(&[0xC7, 0x06, lo(WC + 22), hi(WC + 22), 0, 0]);
    code.emit(&[0x1E]).push(WC).call("USER", 57);
    code.emit(&[0x09, 0xC0, 0x75, 0x06, 0xB0, 3, 0xB4, 0x4C, 0xCD, 0x21]);

    // Create menus: main_menu + win_menu, alt_menu + alt_win.
    code.call("USER", 151); // CreateMenu
    code.emit(&[0xA3, lo(MAIN_MENU), hi(MAIN_MENU)]);
    code.call("USER", 415); // CreatePopupMenu
    code.emit(&[0xA3, lo(WIN_MENU), hi(WIN_MENU)]);
    push_mem(&mut code, MAIN_MENU);
    code.push(0x0010); // MF_POPUP
    push_mem(&mut code, WIN_MENU);
    let win_lbl_patch = code.here() + 2;
    code.push_far(0).call("USER", 411); // AppendMenu

    code.call("USER", 151);
    code.emit(&[0xA3, lo(ALT_MENU), hi(ALT_MENU)]);
    code.call("USER", 415);
    code.emit(&[0xA3, lo(ALT_WIN), hi(ALT_WIN)]);
    push_mem(&mut code, ALT_MENU);
    code.push(0x0010);
    push_mem(&mut code, ALT_WIN);
    let alt_lbl_patch = code.here() + 2;
    code.push_far(0).call("USER", 411);

    // Create frame window with MAIN_MENU.
    let frame_cls2_patch = code.here() + 2;
    code.push_far(0);
    let empty_patch1 = code.here() + 2;
    code.push_far(0)
        .push(0x10CF) // WS_OVERLAPPEDWINDOW | WS_VISIBLE (hi)
        .push(0x0000)
        .push(0)
        .push(0)
        .push(400)
        .push(300)
        .push(0);
    push_mem(&mut code, MAIN_MENU);
    push_mem(&mut code, HINST);
    code.push(0).push(0).call("USER", 41); // CreateWindow
    code.emit(&[0xA3, lo(FRAME), hi(FRAME)]);
    code.emit(&[0x09, 0xC0, 0x75, 0x06, 0xB0, 4, 0xB4, 0x4C, 0xCD, 0x21]);

    // Fill CLIENTCREATESTRUCT and create MDICLIENT.
    code.emit(&[0xA1, lo(WIN_MENU), hi(WIN_MENU), 0xA3, lo(CCS), hi(CCS)]);
    code.emit(&[0xC7, 0x06, lo(CCS + 2), hi(CCS + 2), lo(500), hi(500)]);
    let mdi_cls_patch = code.here() + 2;
    code.push_far(0);
    let empty_patch2 = code.here() + 2;
    code.push_far(0)
        .push(0x5200) // WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN
        .push(0x0000)
        .push(0)
        .push(0)
        .push(380)
        .push(260);
    push_mem(&mut code, FRAME);
    code.push(1);
    push_mem(&mut code, HINST);
    code.emit(&[0x1E]).push(CCS).call("USER", 41);
    code.emit(&[0xA3, lo(CLIENT), hi(CLIENT)]);
    code.emit(&[0x09, 0xC0, 0x75, 0x06, 0xB0, 5, 0xB4, 0x4C, 0xCD, 0x21]);

    // Empty WM_MDIGETACTIVE -> 0 (AX=0, DX=0).
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIGETACTIVE)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", 111);
    expect_ax(&mut code, 0, 6);
    expect_dx(&mut code, 0, 7);

    // Fill MDICREATESTRUCT for C1.
    let child_cls2_patch = code.here() + 4;
    code.emit(&[0xC7, 0x06, lo(MCS), hi(MCS), 0, 0]);
    code.emit(&[0x8C, 0x0E, lo(MCS + 2), hi(MCS + 2)]);
    let c1_title_patch = code.here() + 4;
    code.emit(&[0xC7, 0x06, lo(MCS + 4), hi(MCS + 4), 0, 0]);
    code.emit(&[0x8C, 0x0E, lo(MCS + 6), hi(MCS + 6)]);
    code.emit(&[0xA1, lo(HINST), hi(HINST), 0xA3, lo(MCS + 8), hi(MCS + 8)]);
    code.emit(&[0xC7, 0x06, lo(MCS + 14), hi(MCS + 14), 200, 0]);
    code.emit(&[0xC7, 0x06, lo(MCS + 16), hi(MCS + 16), 150, 0]);

    // Create C1.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDICREATE)
        .push(0)
        .emit(&[0x1E])
        .push(MCS)
        .call("USER", 111);
    code.emit(&[0xA3, lo(C1), hi(C1)]);
    code.emit(&[0x09, 0xC0, 0x75, 0x06, 0xB0, 8, 0xB4, 0x4C, 0xCD, 0x21]);

    // Check WM_MDIGETACTIVE normal -> AX=C1, DX=0.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIGETACTIVE)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", 111);
    expect_ax_mem(&mut code, C1, 9);
    expect_dx(&mut code, 0, 10);

    // Maximize C1 -> WM_MDIGETACTIVE returns AX=C1, DX=1.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIMAXIMIZE);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIGETACTIVE)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", 111);
    expect_ax_mem(&mut code, C1, 11);
    expect_dx(&mut code, 1, 12);
    // The child's icon and its three buttons are on the bar with "Window".
    expect_items(&mut code, 5, 70);

    // Restore C1 -> WM_MDIGETACTIVE returns AX=C1, DX=0.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIRESTORE);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIGETACTIVE)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", 111);
    expect_ax_mem(&mut code, C1, 13);
    expect_dx(&mut code, 0, 14);
    // They went, as on Windows 98 SE (fixtures/probe-menu-bar-rows): the
    // buttons stayed.
    expect_items(&mut code, 1, 71);

    // Create C2 -> C1 gets (wp=0, lo=C2, hi=C1), C2 gets (wp=1, lo=C2, hi=C1).
    push_mem(&mut code, CLIENT);
    code.push(WM_MDICREATE)
        .push(0)
        .emit(&[0x1E])
        .push(MCS)
        .call("USER", 111);
    code.emit(&[0xA3, lo(C2), hi(C2)]);
    code.emit(&[0x09, 0xC0, 0x75, 0x06, 0xB0, 15, 0xB4, 0x4C, 0xCD, 0x21]);

    // Activate C1 via WM_MDIACTIVATE to MDICLIENT -> C2 gets wp=0, C1 gets wp=1.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIACTIVATE);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);

    // Check recorded activations: 5 total (c1 create; c1 deact + c2 act; c2 deact + c1 act).
    expect_mem_val(&mut code, ACT_COUNT, 5, 16);
    check_act(&mut code, 0, C1, 1, C1, None, 20);
    check_act(&mut code, 1, C1, 0, C2, Some(C1), 24);
    check_act(&mut code, 2, C2, 1, C2, Some(C1), 28);
    check_act(&mut code, 3, C2, 0, C1, Some(C2), 32);
    check_act(&mut code, 4, C1, 1, C1, Some(C2), 36);

    // Maximizing C2 while C1 is maximized delivers one deactivation
    // and one activation, even if window positioning re-enters USER.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIMAXIMIZE);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIMAXIMIZE);
    push_mem(&mut code, C2);
    code.push(0).push(0).call("USER", 111);
    expect_mem_val(&mut code, ACT_COUNT, 7, 44);
    check_act(&mut code, 5, C1, 0, C2, Some(C1), 45);
    check_act(&mut code, 6, C2, 1, C2, Some(C1), 49);

    // Directly activating C1 also switches a maximized pair once.
    code.emit(&[0xC7, 0x06, lo(ACT_COUNT), hi(ACT_COUNT), 0, 0]);
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIACTIVATE);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);
    expect_mem_val(&mut code, ACT_COUNT, 2, 53);
    check_act(&mut code, 0, C2, 0, C1, Some(C2), 54);
    check_act(&mut code, 1, C1, 1, C1, Some(C2), 58);

    push_mem(&mut code, CLIENT);
    code.push(WM_MDIRESTORE);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);

    // WM_MDISETMENU swap: wParam=0, lParam=MAKELONG(ALT_MENU, ALT_WIN) -> returns MAIN_MENU.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDISETMENU).push(0);
    push_mem(&mut code, ALT_WIN); // hi word
    push_mem(&mut code, ALT_MENU); // lo word
    code.call("USER", 111);
    expect_ax_mem(&mut code, MAIN_MENU, 40);
    push_mem(&mut code, FRAME);
    code.call("USER", 157); // GetMenu
    expect_ax_mem(&mut code, ALT_MENU, 41);

    // WM_MDISETMENU refresh: wParam=1, lParam=0 -> returns ALT_MENU.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDISETMENU)
        .push(1)
        .push(0)
        .push(0)
        .call("USER", 111);
    expect_ax_mem(&mut code, ALT_MENU, 42);

    // Destroy C1 -> activates C2 cleanly.
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIDESTROY);
    push_mem(&mut code, C1);
    code.push(0).push(0).call("USER", 111);
    push_mem(&mut code, CLIENT);
    code.push(WM_MDIGETACTIVE)
        .push(0)
        .push(0)
        .push(0)
        .call("USER", 111);
    expect_ax_mem(&mut code, C2, 43);

    push_mem(&mut code, FRAME);
    code.call("USER", 53); // DestroyWindow
    code.emit(&[0xB0, 1]).exit_al();

    // FrameProc(hwnd, msg, wp, lp) -> DefFrameProc(hwnd, [CLIENT], msg, wp, lp).
    let frame_proc = code.here();
    code.patch(frame_proc_patch, frame_proc);
    code.emit(&[0x55, 0x89, 0xE5]); // push bp; mov bp,sp
    code.emit(&[0xFF, 0x76, 0x0E]); // push [bp+14] hwnd
    push_mem(&mut code, CLIENT); // push [CLIENT]
    code.emit(&[0xFF, 0x76, 0x0C]); // push [bp+12] msg
    code.emit(&[0xFF, 0x76, 0x0A]); // push [bp+10] wp
    code.emit(&[0xFF, 0x76, 0x08]); // push [bp+8]  lp_hi
    code.emit(&[0xFF, 0x76, 0x06]); // push [bp+6]  lp_lo
    code.call("USER", 445); // DefFrameProc
    code.emit(&[0x5D, 0xCA, 10, 0]); // pop bp; retf 10

    // ChildProc(hwnd, msg, wp, lp): record WM_MDIACTIVATE, then DefMDIChildProc.
    let child_proc = code.here();
    code.patch(child_proc_patch, child_proc);
    code.emit(&[0x55, 0x89, 0xE5]); // push bp; mov bp,sp
    code.emit(&[0x81, 0x7E, 0x0C, lo(WM_MDIACTIVATE), hi(WM_MDIACTIVATE)]);
    let skip_patch = code.here() + 1;
    code.emit(&[0x75, 0x00]); // jne skip
    // bx = [ACT_COUNT]; if bx < ACT_CAP { inc [ACT_COUNT]; record }
    code.emit(&[0x8B, 0x1E, lo(ACT_COUNT), hi(ACT_COUNT)]);
    code.emit(&[0x83, 0xFB, ACT_CAP]); // cmp bx, ACT_CAP
    let cap_patch = code.here() + 1;
    code.emit(&[0x73, 0x00]); // jae skip
    code.emit(&[0xFF, 0x06, lo(ACT_COUNT), hi(ACT_COUNT)]);
    code.emit(&[0xC1, 0xE3, 3]); // shl bx,3
    code.emit(&[0x8B, 0x46, 0x0E, 0x89, 0x87, lo(ACT_LOG), hi(ACT_LOG)]); // hwnd
    code.emit(&[
        0x8B,
        0x46,
        0x0A,
        0x89,
        0x87,
        lo(ACT_LOG + 2),
        hi(ACT_LOG + 2),
    ]); // wp
    code.emit(&[
        0x8B,
        0x46,
        0x06,
        0x89,
        0x87,
        lo(ACT_LOG + 4),
        hi(ACT_LOG + 4),
    ]); // lp_lo
    code.emit(&[
        0x8B,
        0x46,
        0x08,
        0x89,
        0x87,
        lo(ACT_LOG + 6),
        hi(ACT_LOG + 6),
    ]); // lp_hi
    let after_rec = code.here();
    code.bytes[skip_patch as usize] = (after_rec - (skip_patch + 1)) as u8;
    code.bytes[cap_patch as usize] = (after_rec - (cap_patch + 1)) as u8;
    code.emit(&[0xFF, 0x76, 0x0E]); // hwnd
    code.emit(&[0xFF, 0x76, 0x0C]); // msg
    code.emit(&[0xFF, 0x76, 0x0A]); // wp
    code.emit(&[0xFF, 0x76, 0x08]); // lp_hi
    code.emit(&[0xFF, 0x76, 0x06]); // lp_lo
    code.call("USER", 447); // DefMDIChildProc
    code.emit(&[0x5D, 0xCA, 10, 0]);

    // Strings in CS.
    let s_frame = place_str(&mut code, b"F16");
    code.patch(frame_cls_patch, s_frame);
    code.patch(frame_cls2_patch, s_frame);
    let s_child = place_str(&mut code, b"C16");
    code.patch(child_cls_patch, s_child);
    code.patch(child_cls2_patch, s_child);
    let s_mdi = place_str(&mut code, b"MDICLIENT");
    code.patch(mdi_cls_patch, s_mdi);
    let s_empty = place_str(&mut code, b"");
    code.patch(empty_patch1, s_empty);
    code.patch(empty_patch2, s_empty);
    let s_win = place_str(&mut code, b"&Window");
    code.patch(win_lbl_patch, s_win);
    let s_alt = place_str(&mut code, b"&AltWin");
    code.patch(alt_lbl_patch, s_alt);
    let s_c1 = place_str(&mut code, b"C1");
    code.patch(c1_title_patch, s_c1);

    let (exit, log) = run_with("win16_mdi_messages", program(&code, CODE), |cpu, _| {
        cpu.bus.win32.version = WindowsVersion::Win98Se;
    });
    assert_eq!(exit, 1, "{log}");
}
