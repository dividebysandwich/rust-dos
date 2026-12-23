//! Child window SetWindowPos z-order invalidation and WM_PAINT
//! pending-erase suppression after BeginPaint, against Windows 98 SE
//! (fixtures/probe-child-zorder).
//!
//! Air Warrior II's Briefing Room map overlay is a child dialog without
//! WS_CLIPSIBLINGS that restacks itself HWND_BOTTOM then HWND_TOP inside
//! WM_PAINT between BeginPaint and EndPaint (#4292). On Windows 98 SE,
//! restacking a child without WS_CLIPSIBLINGS in place invalidates
//! nothing, restacking a child with WS_CLIPSIBLINGS over an opaque
//! sibling invalidates the parent when it lacks WS_CLIPCHILDREN and only
//! the uncovered sibling or raised child when it has WS_CLIPCHILDREN, a
//! WS_EX_TRANSPARENT sibling causes no invalidation on restack, and
//! calling InvalidateRect inside WM_PAINT after BeginPaint does not run
//! WM_ERASEBKGND until the next WM_PAINT.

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
    "DestroyWindow",
    "DefWindowProcA",
    "CallWindowProcA",
    "SetWindowLongA",
    "SetWindowPos",
    "GetUpdateRect",
    "InvalidateRect",
    "RedrawWindow",
    "BeginPaint",
    "EndPaint",
    "PeekMessageA",
    "DispatchMessageA",
];

const GWL_WNDPROC: i32 = -4;

const WM_PAINT: i32 = 0x000F;
const WM_ERASEBKGND: i32 = 0x0014;
const WM_NCPAINT: i32 = 0x0085;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;

const HWND_TOP: u32 = 0;
const HWND_BOTTOM: u32 = 1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_IN_PLACE: u32 = SWP_NOSIZE | SWP_NOMOVE;

const RDW_INVALIDATE: u32 = 0x0001;
const RDW_ERASE: u32 = 0x0004;
const RDW_VALIDATE: u32 = 0x0008;
const RDW_NOINTERNALPAINT: u32 = 0x0010;
const RDW_NOERASE: u32 = 0x0020;
const RDW_FRAME: u32 = 0x0400;
const RDW_NOFRAME: u32 = 0x0800;
const RDW_ALLCHILDREN: u32 = 0x0080;
const RDW_CLEAR_ALL: u32 =
    RDW_VALIDATE | RDW_NOINTERNALPAINT | RDW_NOERASE | RDW_NOFRAME | RDW_ALLCHILDREN;

const PM_REMOVE: u32 = 1;

// Data layout offsets.
const NAME: u32 = 0x00;
const CLASS: u32 = 0x20;
const P_HWND: u32 = 0x60;
const A_HWND: u32 = 0x64;
const B_HWND: u32 = 0x68;
const T_HWND: u32 = 0x5C;
const LOGGING: u32 = 0x6C;
const PAINT_MODE: u32 = 0x70;
const A_PAINTS: u32 = 0x74;
const A_ERASE: u32 = 0x78;
const A_NCPAINT: u32 = 0x7C;
const P_ERASE: u32 = 0x58;
const RECT_BUF: u32 = 0x80;
const MSG_BUF: u32 = 0xA0;
const PS_BUF: u32 = 0xC0;

// Result bitmask flags (first test).
const NO_CLIPSIB_BOTTOM: u32 = 1 << 0;
const NO_CLIPSIB_TOP: u32 = 1 << 1;
const WM_PAINT_RESTACK: u32 = 1 << 2;
const CLIPSIB_NOCLIPCHILD_TOP: u32 = 1 << 3;
const CLIPSIB_CLIPCHILD_BOTTOM: u32 = 1 << 4;
const CLIPSIB_CLIPCHILD_TOP: u32 = 1 << 5;
const CLIPSIB_TRANSPARENT: u32 = 1 << 6;
const INVALIDATE_IN_PAINT: u32 = 1 << 7;

// Result bitmask flags (second test).
const UNCLIPPED_SIBLING_C5B: u32 = 1 << 0;
const SYNC_ERASE_C3: u32 = 1 << 1;
const SYNC_ERASE_C3B: u32 = 1 << 2;
const PARTIAL_OVERLAP_C3P: u32 = 1 << 3;
const NO_BEGINPAINT_C8A2_C8F: u32 = 1 << 4;
const TRANSPARENT_SIBLING_C12: u32 = 1 << 5;
const NO_PREEXISTING_ERASE_FLUSH: u32 = 1 << 6;

fn program(extra: bool) -> Vec<u8> {
    let mut data = vec![0u8; 0x140];
    data[NAME as usize..][..11].copy_from_slice(b"ChildZPrb!\0");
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

    // Window procedure.
    let mut a = CodeAssembler::new(32).unwrap();
    let mut check_a = a.create_label();
    let mut check_erase = a.create_label();
    let mut check_paint = a.create_label();
    let mut check_mode2 = a.create_label();
    let mut check_mode3 = a.create_label();
    let mut end_paint_lbl = a.create_label();
    let mut def_proc = a.create_label();

    // Track WM_ERASEBKGND on P when logging.
    a.mov(eax, dword_ptr(esp + 4)).unwrap();
    a.cmp(eax, var(P_HWND)).unwrap();
    a.jne(check_a).unwrap();
    a.cmp(dword_ptr(esp + 8), WM_ERASEBKGND).unwrap();
    a.jne(def_proc).unwrap();
    a.cmp(var(LOGGING), 0).unwrap();
    a.je(def_proc).unwrap();
    a.inc(var(P_ERASE)).unwrap();
    a.jmp(def_proc).unwrap();

    // Track messages for A.
    a.set_label(&mut check_a).unwrap();
    a.cmp(eax, var(A_HWND)).unwrap();
    a.jne(def_proc).unwrap();

    // WM_NCPAINT
    a.cmp(dword_ptr(esp + 8), WM_NCPAINT).unwrap();
    a.jne(check_erase).unwrap();
    a.cmp(var(LOGGING), 0).unwrap();
    a.je(def_proc).unwrap();
    a.inc(var(A_NCPAINT)).unwrap();
    a.jmp(def_proc).unwrap();

    // WM_ERASEBKGND
    a.set_label(&mut check_erase).unwrap();
    a.cmp(dword_ptr(esp + 8), WM_ERASEBKGND).unwrap();
    a.jne(check_paint).unwrap();
    a.cmp(var(LOGGING), 0).unwrap();
    a.je(def_proc).unwrap();
    a.inc(var(A_ERASE)).unwrap();
    a.jmp(def_proc).unwrap();

    // WM_PAINT when PAINT_MODE != 0
    a.set_label(&mut check_paint).unwrap();
    a.cmp(dword_ptr(esp + 8), WM_PAINT).unwrap();
    a.jne(def_proc).unwrap();
    a.cmp(var(PAINT_MODE), 0).unwrap();
    a.je(def_proc).unwrap();
    // Mode 3: return 0 without BeginPaint or ValidateRect
    a.cmp(var(PAINT_MODE), 3).unwrap();
    a.jne(check_mode3).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret_1(16).unwrap();

    a.set_label(&mut check_mode3).unwrap();
    // BeginPaint(A, &PS)
    a.push((at + PS_BUF) as i32).unwrap();
    a.push(var(A_HWND)).unwrap();
    a.call(import("BeginPaint")).unwrap();
    a.inc(var(A_PAINTS)).unwrap();
    // Mode 1: restack BOTTOM then TOP (cap at 3)
    a.cmp(var(PAINT_MODE), 1).unwrap();
    a.jne(check_mode2).unwrap();
    a.cmp(var(A_PAINTS), 4).unwrap();
    a.jge(end_paint_lbl).unwrap();
    for v in [SWP_IN_PLACE, 0, 0, 0, 0, HWND_BOTTOM] {
        a.push(v as i32).unwrap();
    }
    a.push(var(A_HWND)).unwrap();
    a.call(import("SetWindowPos")).unwrap();
    for v in [SWP_IN_PLACE, 0, 0, 0, 0, HWND_TOP] {
        a.push(v as i32).unwrap();
    }
    a.push(var(A_HWND)).unwrap();
    a.call(import("SetWindowPos")).unwrap();
    a.jmp(end_paint_lbl).unwrap();

    // Mode 2: InvalidateRect(A, NULL, TRUE) on first paint
    a.set_label(&mut check_mode2).unwrap();
    a.cmp(var(PAINT_MODE), 2).unwrap();
    a.jne(end_paint_lbl).unwrap();
    a.cmp(var(A_PAINTS), 1).unwrap();
    a.jne(end_paint_lbl).unwrap();
    a.push(1).unwrap();
    a.push(0).unwrap();
    a.push(var(A_HWND)).unwrap();
    a.call(import("InvalidateRect")).unwrap();

    a.set_label(&mut end_paint_lbl).unwrap();
    a.push((at + PS_BUF) as i32).unwrap();
    a.push(var(A_HWND)).unwrap();
    a.call(import("EndPaint")).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret_1(16).unwrap();

    a.set_label(&mut def_proc).unwrap();
    a.jmp(import("DefWindowProcA")).unwrap();

    let mut code = a.assemble(start as u64).unwrap();
    // Subclass proc: forwards all messages via CallWindowProcA(start, hwnd, msg, wp, lp).
    let subproc = start + code.len() as u32;
    let mut sub = CodeAssembler::new(32).unwrap();
    sub.push(dword_ptr(esp + 16)).unwrap();
    sub.push(dword_ptr(esp + 16)).unwrap();
    sub.push(dword_ptr(esp + 16)).unwrap();
    sub.push(dword_ptr(esp + 16)).unwrap();
    sub.push(start as i32).unwrap();
    sub.call(import("CallWindowProcA")).unwrap();
    sub.ret_1(16).unwrap();
    code.extend(sub.assemble(subproc as u64).unwrap());
    let main = start + code.len() as u32;

    let call = |a: &mut CodeAssembler, name: &str, args: &[u32]| -> Asm {
        for &v in args.iter().rev() {
            a.push(v as i32)?;
        }
        a.call(import(name))
    };

    // Helper: drain up to `limit` messages.
    let drain = |a: &mut CodeAssembler, limit: i32| -> Asm {
        let mut loop_lbl = a.create_label();
        let mut done_lbl = a.create_label();
        a.mov(esi, limit)?;
        a.set_label(&mut loop_lbl)?;
        a.test(esi, esi)?;
        a.jle(done_lbl)?;
        call(a, "PeekMessageA", &[at + MSG_BUF, 0, 0, 0, PM_REMOVE])?;
        a.test(eax, eax)?;
        a.je(done_lbl)?;
        call(a, "DispatchMessageA", &[at + MSG_BUF])?;
        a.dec(esi)?;
        a.jmp(loop_lbl)?;
        a.set_label(&mut done_lbl)
    };

    // Helper: validate P, A, B and drain queue.
    let validate_all = |a: &mut CodeAssembler| -> Asm {
        a.mov(var(LOGGING), 0)?;
        a.mov(var(PAINT_MODE), 0)?;
        for slot in [P_HWND, A_HWND, B_HWND] {
            a.push(RDW_CLEAR_ALL as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(var(slot))?;
            a.call(import("RedrawWindow"))?;
        }
        drain(a, 40)
    };

    // Helper: create P, A, B with given styles and place A at HWND_TOP.
    let make_pair =
        |a: &mut CodeAssembler, p_extra: u32, a_extra: u32, b_extra: u32, b_ex: u32| -> Asm {
            a.mov(var(LOGGING), 0)?;
            a.mov(var(PAINT_MODE), 0)?;
            call(
                a,
                "CreateWindowExA",
                &[
                    0,
                    at + NAME,
                    at + NAME,
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE | p_extra,
                    40,
                    40,
                    400,
                    300,
                    0,
                    0,
                    BASE,
                    0,
                ],
            )?;
            a.mov(var(P_HWND), eax)?;
            // Create A
            for v in [
                0,
                BASE,
                1,
                0,
                160,
                200,
                40,
                40,
                WS_CHILD | WS_VISIBLE | WS_BORDER | a_extra,
                at + NAME,
                at + NAME,
                0,
            ]
            .iter()
            {
                a.push(*v as i32)?;
            }
            a.mov(eax, var(P_HWND))?;
            a.mov(dword_ptr(esp + 32), eax)?;
            a.call(import("CreateWindowExA"))?;
            a.mov(var(A_HWND), eax)?;
            // Create B
            for v in [
                0,
                BASE,
                2,
                0,
                240,
                360,
                0,
                0,
                WS_CHILD | WS_VISIBLE | b_extra,
                at + NAME,
                at + NAME,
                b_ex,
            ]
            .iter()
            {
                a.push(*v as i32)?;
            }
            a.mov(eax, var(P_HWND))?;
            a.mov(dword_ptr(esp + 32), eax)?;
            a.call(import("CreateWindowExA"))?;
            a.mov(var(B_HWND), eax)?;
            // Put A on top of B
            for v in [SWP_IN_PLACE | SWP_NOACTIVATE, 0, 0, 0, 0, HWND_TOP] {
                a.push(v as i32)?;
            }
            a.push(var(A_HWND))?;
            a.call(import("SetWindowPos"))?;
            validate_all(a)
        };

    // Helper: compute 3-bit mask of GetUpdateRect(P), GetUpdateRect(A), GetUpdateRect(B) into edi.
    let upd_mask = |a: &mut CodeAssembler| -> Asm {
        a.xor(edi, edi)?;
        for (bit, slot) in [(1i32, P_HWND), (2, A_HWND), (4, B_HWND)] {
            let mut skip = a.create_label();
            a.push(0)?;
            a.push((at + RECT_BUF) as i32)?;
            a.push(var(slot))?;
            a.call(import("GetUpdateRect"))?;
            a.test(eax, eax)?;
            a.je(skip)?;
            a.or(edi, bit)?;
            a.set_label(&mut skip)?;
        }
        Ok(())
    };

    let swp_a = |a: &mut CodeAssembler, after: u32| -> Asm {
        for v in [SWP_IN_PLACE, 0, 0, 0, 0, after] {
            a.push(v as i32)?;
        }
        a.push(var(A_HWND))?;
        a.call(import("SetWindowPos"))
    };

    let destroy_pair = |a: &mut CodeAssembler| -> Asm {
        a.mov(var(LOGGING), 0)?;
        a.mov(var(PAINT_MODE), 0)?;
        a.push(var(P_HWND))?;
        a.call(import("DestroyWindow"))?;
        a.mov(var(P_HWND), 0)?;
        a.mov(var(A_HWND), 0)?;
        a.mov(var(B_HWND), 0)?;
        drain(a, 40)
    };

    let set_if_edi_eq = |a: &mut CodeAssembler, expected: i32, bit: u32| -> Asm {
        let mut no = a.create_label();
        a.cmp(edi, expected)?;
        a.jne(no)?;
        a.or(ebx, bit as i32)?;
        a.set_label(&mut no)
    };

    let body = |a: &mut CodeAssembler| -> Asm {
        a.xor(ebx, ebx)?;
        a.mov(var(CLASS + 4), start as i32)?;
        a.mov(var(CLASS + 16), BASE as i32)?;
        a.mov(var(CLASS + 24), 6)?; // COLOR_WINDOW + 1
        a.mov(var(CLASS + 36), (at + NAME) as i32)?;
        call(a, "RegisterClassA", &[at + CLASS])?;

        if extra {
            // --- C5b: P=WS_CLIPCHILDREN, A=WS_CLIPSIBLINGS, B=0 ---
            // Lowering A under unclipped opaque B invalidates both B and A (mask = 6)
            // and runs synchronous frame repaint on A without erasing P.
            make_pair(a, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, 0, 0)?;
            a.mov(var(A_NCPAINT), 0)?;
            a.mov(var(P_ERASE), 0)?;
            a.mov(var(LOGGING), 1)?;
            swp_a(a, HWND_BOTTOM)?;
            a.mov(var(LOGGING), 0)?;
            upd_mask(a)?;
            {
                let mut fail = a.create_label();
                a.cmp(edi, 6)?;
                a.jne(fail)?;
                a.cmp(var(A_NCPAINT), 1)?;
                a.jne(fail)?;
                a.cmp(var(P_ERASE), 0)?;
                a.jne(fail)?;
                a.or(ebx, UNCLIPPED_SIBLING_C5B as i32)?;
                a.set_label(&mut fail)?;
            }
            destroy_pair(a)?;

            // --- C3 sync erase: P=0, A=WS_CLIPSIBLINGS, B=WS_CLIPSIBLINGS|WS_CLIPCHILDREN ---
            // SetWindowPos(A, HWND_BOTTOM) sends WM_ERASEBKGND to P synchronously, not A.
            make_pair(a, 0, WS_CLIPSIBLINGS, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0)?;
            a.mov(var(A_ERASE), 0)?;
            a.mov(var(P_ERASE), 0)?;
            a.mov(var(LOGGING), 1)?;
            swp_a(a, HWND_BOTTOM)?;
            a.mov(var(LOGGING), 0)?;
            {
                let mut fail = a.create_label();
                a.cmp(var(P_ERASE), 1)?;
                a.jne(fail)?;
                a.cmp(var(A_ERASE), 0)?;
                a.jne(fail)?;
                a.or(ebx, SYNC_ERASE_C3 as i32)?;
                a.set_label(&mut fail)?;
            }
            destroy_pair(a)?;

            // --- C3b sync erase: P=WS_CLIPCHILDREN, A=WS_CLIPSIBLINGS, B=WS_CLIPSIBLINGS|WS_CLIPCHILDREN ---
            // SetWindowPos(A, HWND_TOP) sends WM_ERASEBKGND to A synchronously, not P.
            make_pair(
                a,
                WS_CLIPCHILDREN,
                WS_CLIPSIBLINGS,
                WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                0,
            )?;
            swp_a(a, HWND_BOTTOM)?;
            validate_all(a)?;
            a.mov(var(A_ERASE), 0)?;
            a.mov(var(P_ERASE), 0)?;
            a.mov(var(LOGGING), 1)?;
            swp_a(a, HWND_TOP)?;
            a.mov(var(LOGGING), 0)?;
            {
                let mut fail = a.create_label();
                a.cmp(var(A_ERASE), 1)?;
                a.jne(fail)?;
                a.cmp(var(P_ERASE), 0)?;
                a.jne(fail)?;
                a.or(ebx, SYNC_ERASE_C3B as i32)?;
                a.set_label(&mut fail)?;
            }
            destroy_pair(a)?;

            // --- C3p: partial overlap (A at 40,40..240,200; B moved to 120,80..320,240) ---
            // Only the overlap (120,80,240,200) is invalidated on P.
            make_pair(a, 0, WS_CLIPSIBLINGS, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0)?;
            for v in [SWP_NOACTIVATE, 160, 200, 80, 120, HWND_BOTTOM] {
                a.push(v as i32)?;
            }
            a.push(var(B_HWND))?;
            a.call(import("SetWindowPos"))?;
            validate_all(a)?;
            swp_a(a, HWND_BOTTOM)?;
            a.push(0)?;
            a.push((at + RECT_BUF) as i32)?;
            a.push(var(P_HWND))?;
            a.call(import("GetUpdateRect"))?;
            {
                let mut fail = a.create_label();
                a.test(eax, eax)?;
                a.je(fail)?;
                a.cmp(var(RECT_BUF), 120)?;
                a.jne(fail)?;
                a.cmp(var(RECT_BUF + 4), 80)?;
                a.jne(fail)?;
                a.cmp(var(RECT_BUF + 8), 240)?;
                a.jne(fail)?;
                a.cmp(var(RECT_BUF + 12), 200)?;
                a.jne(fail)?;
                a.or(ebx, PARTIAL_OVERLAP_C3P as i32)?;
                a.set_label(&mut fail)?;
            }
            destroy_pair(a)?;

            // --- C8a2 & C8f: WM_PAINT returns 0 without BeginPaint ---
            // Direct CallWindowProcA sends neither WM_NCPAINT nor WM_ERASEBKGND (C8f);
            // DispatchMessageA(WM_PAINT) still runs pending WM_NCPAINT and WM_ERASEBKGND (C8a2).
            make_pair(a, 0, 0, 0, 0)?;
            a.mov(var(A_ERASE), 0)?;
            a.mov(var(A_NCPAINT), 0)?;
            a.mov(var(LOGGING), 1)?;
            a.mov(var(PAINT_MODE), 3)?;
            a.push((RDW_INVALIDATE | RDW_FRAME | RDW_ERASE) as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(var(A_HWND))?;
            a.call(import("RedrawWindow"))?;
            // Direct CallWindowProcA (C8f): must not run pending frame/erase.
            a.push(0)?;
            a.push(0)?;
            a.push(WM_PAINT)?;
            a.push(var(A_HWND))?;
            a.push(start as i32)?;
            a.call(import("CallWindowProcA"))?;
            {
                let mut fail = a.create_label();
                a.cmp(var(A_NCPAINT), 0)?;
                a.jne(fail)?;
                a.cmp(var(A_ERASE), 0)?;
                a.jne(fail)?;
                // DispatchMessageA (C8a2): runs both pending WM_NCPAINT and WM_ERASEBKGND.
                a.push(PM_REMOVE as i32)?;
                a.push(WM_PAINT)?;
                a.push(WM_PAINT)?;
                a.push(var(A_HWND))?;
                a.push((at + MSG_BUF) as i32)?;
                a.call(import("PeekMessageA"))?;
                call(a, "DispatchMessageA", &[at + MSG_BUF])?;
                a.cmp(var(A_NCPAINT), 1)?;
                a.jne(fail)?;
                a.cmp(var(A_ERASE), 1)?;
                a.jne(fail)?;
                a.or(ebx, NO_BEGINPAINT_C8A2_C8F as i32)?;
                a.set_label(&mut fail)?;
            }
            destroy_pair(a)?;

            // --- C12: P=CLIPCHILD, T=EX_TRANSPARENT (no CLIPSIB) above A=CLIPSIB above B=CLIPSIB ---
            // Lowering A to HWND_BOTTOM invalidates T and B, NOT P or A.
            make_pair(a, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_CLIPSIBLINGS, 0)?;
            for v in [
                0,
                BASE,
                3,
                0,
                200,
                240,
                20,
                20,
                WS_CHILD | WS_VISIBLE,
                at + NAME,
                at + NAME,
                WS_EX_TRANSPARENT,
            ] {
                a.push(v as i32)?;
            }
            a.mov(eax, var(P_HWND))?;
            a.mov(dword_ptr(esp + 32), eax)?;
            a.call(import("CreateWindowExA"))?;
            a.mov(var(T_HWND), eax)?;
            for v in [SWP_IN_PLACE | SWP_NOACTIVATE, 0, 0, 0, 0, HWND_TOP] {
                a.push(v as i32)?;
            }
            a.push(var(T_HWND))?;
            a.call(import("SetWindowPos"))?;
            validate_all(a)?;
            a.push(RDW_CLEAR_ALL as i32)?;
            a.push(0)?;
            a.push(0)?;
            a.push(var(T_HWND))?;
            a.call(import("RedrawWindow"))?;
            drain(a, 20)?;
            swp_a(a, HWND_BOTTOM)?;
            upd_mask(a)?;
            a.push(0)?;
            a.push((at + RECT_BUF) as i32)?;
            a.push(var(T_HWND))?;
            a.call(import("GetUpdateRect"))?;
            {
                let mut fail = a.create_label();
                // upd_mask: P=0, A=0, B=1 -> 4; and T=1 -> eax != 0
                a.cmp(edi, 4)?;
                a.jne(fail)?;
                a.test(eax, eax)?;
                a.je(fail)?;
                a.or(ebx, TRANSPARENT_SIBLING_C12 as i32)?;
                a.set_label(&mut fail)?;
            }
            a.mov(var(T_HWND), 0)?;
            destroy_pair(a)?;

            // --- Pre-existing dirty parent is NOT flushed by WS_CLIPCHILDREN child restack
            //     or by a no-op restack of a child without WS_CLIPSIBLINGS ---
            make_pair(
                a,
                WS_CLIPCHILDREN,
                WS_CLIPSIBLINGS,
                WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                0,
            )?;
            a.push(1)?;
            a.push(0)?;
            a.push(var(P_HWND))?;
            a.call(import("InvalidateRect"))?;
            a.mov(var(P_ERASE), 0)?;
            a.mov(var(LOGGING), 1)?;
            swp_a(a, HWND_BOTTOM)?;
            a.mov(var(LOGGING), 0)?;
            a.push(var(P_ERASE))?;
            destroy_pair(a)?;

            make_pair(a, 0, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0)?;
            a.push(1)?;
            a.push(0)?;
            a.push(var(P_HWND))?;
            a.call(import("InvalidateRect"))?;
            a.mov(var(P_ERASE), 0)?;
            a.mov(var(LOGGING), 1)?;
            swp_a(a, HWND_BOTTOM)?;
            a.mov(var(LOGGING), 0)?;
            a.pop(ecx)?;
            a.or(ecx, var(P_ERASE))?;
            {
                let mut fail = a.create_label();
                a.test(ecx, ecx)?;
                a.jne(fail)?;
                a.or(ebx, NO_PREEXISTING_ERASE_FLUSH as i32)?;
                a.set_label(&mut fail)?;
            }
            destroy_pair(a)?;

            a.push(ebx)?;
            return a.call(import("ExitProcess"));
        }

        // --- C1: P=0, A=0 (no WS_CLIPSIBLINGS), B=WS_CLIPSIBLINGS|WS_CLIPCHILDREN ---
        make_pair(a, 0, 0, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0)?;
        swp_a(a, HWND_BOTTOM)?;
        upd_mask(a)?;
        set_if_edi_eq(a, 0, NO_CLIPSIB_BOTTOM)?;

        validate_all(a)?;
        swp_a(a, HWND_TOP)?;
        upd_mask(a)?;
        set_if_edi_eq(a, 0, NO_CLIPSIB_TOP)?;

        // Air Warrior II WM_PAINT restack: paint once, no erase, no ncpaint, no remaining update
        validate_all(a)?;
        a.mov(var(A_PAINTS), 0)?;
        a.mov(var(A_ERASE), 0)?;
        a.mov(var(A_NCPAINT), 0)?;
        a.mov(var(LOGGING), 1)?;
        a.mov(var(PAINT_MODE), 1)?;
        a.push(0)?;
        a.push(0)?;
        a.push(var(A_HWND))?;
        a.call(import("InvalidateRect"))?;
        drain(a, 15)?;
        upd_mask(a)?;
        {
            let mut fail = a.create_label();
            a.cmp(var(A_PAINTS), 1)?;
            a.jne(fail)?;
            a.cmp(var(A_ERASE), 0)?;
            a.jne(fail)?;
            a.cmp(var(A_NCPAINT), 0)?;
            a.jne(fail)?;
            a.cmp(edi, 0)?;
            a.jne(fail)?;
            a.or(ebx, WM_PAINT_RESTACK as i32)?;
            a.set_label(&mut fail)?;
        }
        destroy_pair(a)?;

        // --- C3: P=0, A=WS_CLIPSIBLINGS, B=WS_CLIPSIBLINGS|WS_CLIPCHILDREN ---
        make_pair(a, 0, WS_CLIPSIBLINGS, WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0)?;
        swp_a(a, HWND_BOTTOM)?;
        upd_mask(a)?;
        // P, A, and B all invalidated on HWND_BOTTOM (mask = 7)
        a.push(edi)?;
        validate_all(a)?;
        swp_a(a, HWND_TOP)?;
        upd_mask(a)?;
        // P, A, and B all invalidated on HWND_TOP too (both masks = 7)
        a.pop(ecx)?;
        {
            let mut fail = a.create_label();
            a.cmp(ecx, 7)?;
            a.jne(fail)?;
            a.cmp(edi, 7)?;
            a.jne(fail)?;
            a.or(ebx, CLIPSIB_NOCLIPCHILD_TOP as i32)?;
            a.set_label(&mut fail)?;
        }
        destroy_pair(a)?;

        // --- C3b: P=WS_CLIPCHILDREN, A=WS_CLIPSIBLINGS, B=WS_CLIPSIBLINGS|WS_CLIPCHILDREN ---
        make_pair(
            a,
            WS_CLIPCHILDREN,
            WS_CLIPSIBLINGS,
            WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
        )?;
        swp_a(a, HWND_BOTTOM)?;
        upd_mask(a)?;
        // Only B invalidated (mask = 4)
        set_if_edi_eq(a, 4, CLIPSIB_CLIPCHILD_BOTTOM)?;
        validate_all(a)?;
        swp_a(a, HWND_TOP)?;
        upd_mask(a)?;
        // Only A invalidated (mask = 2)
        set_if_edi_eq(a, 2, CLIPSIB_CLIPCHILD_TOP)?;
        destroy_pair(a)?;

        // --- C7: P=0, A=WS_CLIPSIBLINGS, B=WS_EX_TRANSPARENT ---
        make_pair(a, 0, WS_CLIPSIBLINGS, 0, WS_EX_TRANSPARENT)?;
        swp_a(a, HWND_BOTTOM)?;
        upd_mask(a)?;
        a.push(edi)?;
        validate_all(a)?;
        swp_a(a, HWND_TOP)?;
        upd_mask(a)?;
        a.pop(ecx)?;
        a.or(edi, ecx)?;
        set_if_edi_eq(a, 0, CLIPSIB_TRANSPARENT)?;
        destroy_pair(a)?;

        // --- C8: InvalidateRect(A, NULL, TRUE) inside subclassed WM_PAINT (CallWindowProcA) ---
        make_pair(a, 0, 0, 0, 0)?;
        a.push(subproc as i32)?;
        a.push(GWL_WNDPROC)?;
        a.push(var(A_HWND))?;
        a.call(import("SetWindowLongA"))?;
        a.mov(var(A_PAINTS), 0)?;
        a.mov(var(A_ERASE), 0)?;
        a.mov(var(LOGGING), 1)?;
        a.mov(var(PAINT_MODE), 2)?;
        a.push(0)?;
        a.push(0)?;
        a.push(var(A_HWND))?;
        a.call(import("InvalidateRect"))?;
        // Dispatch first WM_PAINT only
        a.push(PM_REMOVE as i32)?;
        a.push(WM_PAINT)?;
        a.push(WM_PAINT)?;
        a.push(var(A_HWND))?;
        a.push((at + MSG_BUF) as i32)?;
        a.call(import("PeekMessageA"))?;
        call(a, "DispatchMessageA", &[at + MSG_BUF])?;
        {
            let mut fail = a.create_label();
            // No immediate WM_ERASEBKGND right after DispatchMessageA(WM_PAINT)
            a.cmp(var(A_ERASE), 0)?;
            a.jne(fail)?;
            // A still has an update rect for the next WM_PAINT
            a.push(0)?;
            a.push((at + RECT_BUF) as i32)?;
            a.push(var(A_HWND))?;
            a.call(import("GetUpdateRect"))?;
            a.test(eax, eax)?;
            a.je(fail)?;
            // Dispatch second WM_PAINT -> now WM_ERASEBKGND runs inside BeginPaint
            drain(a, 10)?;
            a.cmp(var(A_ERASE), 1)?;
            a.jne(fail)?;
            a.cmp(var(A_PAINTS), 2)?;
            a.jne(fail)?;
            a.or(ebx, INVALIDATE_IN_PAINT as i32)?;
            a.set_label(&mut fail)?;
        }
        destroy_pair(a)?;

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

fn run(test: &str, program: Vec<u8>) -> u8 {
    let dir = PathBuf::from("target/test_win32_child_zorder_paint").join(test);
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
fn child_zorder_restack_and_wm_paint_pending_erase_match_win98() {
    let all = NO_CLIPSIB_BOTTOM
        | NO_CLIPSIB_TOP
        | WM_PAINT_RESTACK
        | CLIPSIB_NOCLIPCHILD_TOP
        | CLIPSIB_CLIPCHILD_BOTTOM
        | CLIPSIB_CLIPCHILD_TOP
        | CLIPSIB_TRANSPARENT
        | INVALIDATE_IN_PAINT;
    assert_eq!(run("child_zorder", program(false)) as u32, all);
}

#[test]
fn child_zorder_unclipped_sibling_partial_sync_erase_and_no_beginpaint() {
    let all = UNCLIPPED_SIBLING_C5B
        | SYNC_ERASE_C3
        | SYNC_ERASE_C3B
        | PARTIAL_OVERLAP_C3P
        | NO_BEGINPAINT_C8A2_C8F
        | TRANSPARENT_SIBLING_C12
        | NO_PREEXISTING_ERASE_FLUSH;
    assert_eq!(run("child_zorder_extra", program(true)) as u32, all);
}
