//! Hooks of another process's threads: the DLL a hook's procedure is in
//! is loaded into the hooked process, as Carmen Sandiego USA's launcher
//! has QT2FIX.DLL loaded into the game (#2429), and goes with the hook.
//! The programs and the DLL are PE files made with rust-dos-pe's builder,
//! their code assembled with iced. Each program sets a bit of its exit
//! code for each check that passes.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const DLL_BASE: u32 = 0x1000_0000;
const BARE_BASE: u32 = 0x1100_0000;
const PLAIN_BASE: u32 = 0x1200_0000;
const CRT_BASE: u32 = 0x1300_0000;

const DONT_RESOLVE_DLL_REFERENCES: u32 = 1;
const WH_MSGFILTER: u32 = u32::MAX;
const WH_GETMESSAGE: u32 = 3;
const PM_REMOVE: u32 = 1;
const WM_MOUSEMOVE: u32 = 0x200;
const WS_POPUP_VISIBLE: u32 = 0x9000_0000;
const PAGE_READWRITE: u32 = 4;
const FILE_MAP_ALL_ACCESS: u32 = 0xF_001F;
const MEM_RESERVE: u32 = 0x2000;
const PAGE_NOACCESS: u32 = 1;
const INFINITE: u32 = u32::MAX;
const ERROR_MOD_NOT_FOUND: i32 = 126;
const ERROR_HOOK_NEEDS_HMOD: i32 = 1428;

/// The messages the hook's procedure gets, whose lParam is the hook: it
/// does nothing for the first, takes the hook away for the second, for
/// the third loads its DLL once more before that, for the fourth ends
/// its thread, for the fifth takes the hook away and jumps out without
/// returning, and for the sixth takes it away and runs for a while.
/// Where it takes the hook away and returns, it asks for other hooks in
/// between (CallMsgFilterA), which lets go of any DLL that can go.
const WM_LEAVE: u32 = 0x400;
const WM_UNHOOK: u32 = 0x401;
const WM_STAY: u32 = 0x402;
const WM_END: u32 = 0x403;
const WM_JUMP: u32 = 0x404;
const WM_SPIN: u32 = 0x405;

/// The message for which FREER.EXE sends itself another one once it
/// has freed HOOK.DLL. It is WM_LEAVE to the procedure.
const WM_AGAIN: u32 = 0x406;

/// What CHILD.EXE exits with, a bit each: the hook's procedure ran once,
/// in a DLL whose entry point had run once; a message after the hook had
/// gone came without it; HOOK.DLL was loaded after the first message;
/// and it was after the second. FREER.EXE adds one: the procedure ran
/// for its message in a HOOK.DLL loaded anew.
const HOOKED: u32 = 1;
const UNHOOKED: u32 = 2;
const LOADED: u32 = 4;
const STAYED: u32 = 8;
const AGAIN: u32 = 16;

/// How many instructions there are between the states of a run that
/// reloads them.
const RELOAD: u64 = 1_000_000;

/// The handle of the first hook set.
const FIRST_HOOK: u32 = 0x2000_0001;

type Asm = Result<(), IcedError>;

/// Where a program's data and imports are, for its code.
struct Layout {
    data: u32,
    names: Vec<&'static str>,
    iat: Vec<u32>,
}

impl Layout {
    fn at(&self, offset: u32) -> u32 {
        self.data + offset
    }

    fn var(&self, offset: u32) -> AsmMemoryOperand {
        dword_ptr(self.at(offset) as u64)
    }

    /// Call the function `name` with `args`, pushed last first.
    fn call(&self, a: &mut CodeAssembler, name: &str, args: &[Arg]) -> Asm {
        for arg in args.iter().rev() {
            match *arg {
                Arg::Is(value) => a.push(value as i32)?,
                Arg::In(offset) => a.push(self.var(offset))?,
                Arg::At(offset) => a.push(self.at(offset) as i32)?,
            }
        }
        let i = self.names.iter().position(|n| *n == name).unwrap();
        a.call(dword_ptr(self.iat[i] as u64))
    }
}

/// An argument: a value, what is in the data at an offset, or the
/// address there.
#[derive(Clone, Copy)]
enum Arg {
    Is(u32),
    In(u32),
    At(u32),
}
use Arg::{At, In, Is};

const KERNEL32: &[&str] = &[
    "CreateEventA",
    "CreateFileMappingA",
    "CreateProcessA",
    "CreateThread",
    "ExitProcess",
    "FreeLibrary",
    "GetCurrentThreadId",
    "GetExitCodeProcess",
    "GetLastError",
    "GetModuleHandleA",
    "GetProcAddress",
    "LoadLibraryA",
    "LoadLibraryExA",
    "MapViewOfFile",
    "SetEvent",
    "VirtualAlloc",
    "WaitForSingleObject",
];
const USER32: &[&str] = &[
    "CallMsgFilterA",
    "CreateWindowExA",
    "GetMessageA",
    "PeekMessageA",
    "PostThreadMessageA",
    "SetCapture",
    "SetCursorPos",
    "SetWindowsHookExA",
    "UnhookWindowsHookEx",
];

// The programs' data.
const READY: u32 = 0x00; // the names of the events and the mapping
const GO: u32 = 0x10;
const SHARED: u32 = 0x20;
const DLL: u32 = 0x30;
const PROC: u32 = 0x40;
const CHILD: u32 = 0x50;
const SETTER: u32 = 0x60;
const GOOD: u32 = 0x70;
const READY_EVENT: u32 = 0x80; // handles and results
const GO_EVENT: u32 = 0x84;
const VIEW: u32 = 0x88;
const MODULE: u32 = 0x8C;
const ADDRESS: u32 = 0x90;
const HOOK: u32 = 0x94;
const TID: u32 = 0x98;
const EXIT: u32 = 0x9C;
const MSG: u32 = 0xA0;
const WORKER: u32 = 0xC0; // a name again
const THREAD: u32 = 0xD0;
const OTHER: u32 = 0xE0; // two names
const LOADER: u32 = 0xF0;
const JUMPER: u32 = 0x1A0; // a name, and where to jump
const JUMP: u32 = 0x1B0;
const FREER: u32 = 0x1C0; // four names
const BARE: u32 = 0x1D0;
const RAW: u32 = 0x1E0;
const KEEPER: u32 = 0x1F0;
const PLAIN: u32 = 0x200; // four names
const WINMM: u32 = 0x210;
const OVER: u32 = 0x220;
const DROPPER: u32 = 0x230;
const CRT: u32 = 0x240; // three names
const MSVCRT: u32 = 0x250;
const CRT_OVER: u32 = 0x260;
const MOUSER: u32 = 0x270; // a name, a class's, and two names
const STATIC: u32 = 0x280;
const CORNER: u32 = 0x290;
const TAKER: u32 = 0x2A0;
const STARTUP: u32 = 0x100;
const INFO: u32 = 0x150; // the process, the thread and their ids

/// A program with the code `f` makes, which starts with the events and
/// the mapping made, and the mapping's view at `VIEW`.
fn program(f: impl FnOnce(&mut CodeAssembler, &Layout) -> Asm) -> Vec<u8> {
    let mut data = vec![0u8; 0x300];
    let names: [(u32, &[u8]); 27] = [
        (READY, b"ready\0"),
        (GO, b"go\0"),
        (SHARED, b"shared\0"),
        (DLL, b"HOOK.DLL\0"),
        (PROC, b"Proc\0"),
        (CHILD, b"CHILD.EXE\0"),
        (SETTER, b"SETTER.EXE\0"),
        (GOOD, b"GOOD.DLL\0"),
        (WORKER, b"WORKER.EXE\0"),
        (OTHER, b"SUB\\HOOK.DLL\0"),
        (LOADER, b"LOADER.EXE\0"),
        (JUMPER, b"JUMPER.EXE\0"),
        (FREER, b"FREER.EXE\0"),
        (BARE, b"BARE.DLL\0"),
        (RAW, b"RAW.EXE\0"),
        (KEEPER, b"KEEPER.EXE\0"),
        (PLAIN, b"PLAIN.DLL\0"),
        (WINMM, b"WINMM.DLL\0"),
        (OVER, b"OVER.EXE\0"),
        (DROPPER, b"DROPPER.EXE\0"),
        (CRT, b"CRT.DLL\0"),
        (MSVCRT, b"MSVCRT.DLL\0"),
        (CRT_OVER, b"CRTOVER.EXE\0"),
        (MOUSER, b"MOUSER.EXE\0"),
        (STATIC, b"STATIC\0"),
        (CORNER, b"CORNER.EXE\0"),
        (TAKER, b"TAKER.EXE\0"),
    ];
    for (offset, name) in names {
        data[offset as usize..][..name.len()].copy_from_slice(name);
    }
    data[STARTUP as usize] = 68;
    let mut b = Builder::exe(BASE);
    let list = |names: &[&'static str]| names.iter().map(|n| Imp::Name(n)).collect::<Vec<_>>();
    let (kernel32, user32) = (list(KERNEL32), list(USER32));
    let iat = b
        .imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)])
        .concat();
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let layout = Layout {
        data: BASE + b.section(".data", &data, flags),
        names: [KERNEL32, USER32].concat(),
        iat,
    };
    let l = &layout;
    let mut a = CodeAssembler::new(32).unwrap();
    let start = |a: &mut CodeAssembler| -> Asm {
        for (name, event) in [(READY, READY_EVENT), (GO, GO_EVENT)] {
            l.call(a, "CreateEventA", &[Is(0), Is(0), Is(0), At(name)])?;
            a.mov(l.var(event), eax)?;
        }
        let mapping = [
            Is(u32::MAX),
            Is(0),
            Is(PAGE_READWRITE),
            Is(0),
            Is(0x1000),
            At(SHARED),
        ];
        l.call(a, "CreateFileMappingA", &mapping)?;
        a.mov(l.var(VIEW), eax)?;
        let view = [In(VIEW), Is(FILE_MAP_ALL_ACCESS), Is(0), Is(0), Is(0)];
        l.call(a, "MapViewOfFile", &view)?;
        a.mov(l.var(VIEW), eax)?;
        a.xor(ebx, ebx)
    };
    start(&mut a).unwrap();
    f(&mut a, l).unwrap();
    let rva = b.next_rva();
    let code = a.assemble((BASE + rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.entry(rva);
    b.build()
}

/// Set the bits `bits` of EBX if the flags say equal.
fn check(a: &mut CodeAssembler, bits: u32) -> Asm {
    let mut no = a.create_label();
    a.jne(no)?;
    a.or(ebx, bits as i32)?;
    a.set_label(&mut no)?;
    a.nop()
}

/// HOOK.DLL: its entry point counts DLL_PROCESS_ATTACH, and Proc, a
/// WH_GETMESSAGE hook's procedure, counts its calls. Proc adds the first
/// count times 100h and the second one to the message's wParam. Its code
/// works at any base, where its imports and data are at their RVAs. With
/// `picky`, its entry point fails at any base but its own.
fn hook_dll(picky: bool) -> Vec<u8> {
    unhooking_dll(picky, 0, 0)
}

/// HOOK.DLL, whose entry point asks for other hooks (CallMsgFilterA) and
/// then fails, when the DLL is loaded at another base than its own.
fn filtering_dll() -> Vec<u8> {
    dll(true, 0, 0, true, false, false)
}

/// HOOK.DLL, whose entry point loads the DLL again as it goes
/// (DLL_PROCESS_DETACH), and keeps it.
fn keeping_dll() -> Vec<u8> {
    dll(false, 0, 0, false, true, false)
}

/// HOOK.DLL, whose entry point asks for other hooks (CallMsgFilterA) as
/// the DLL goes (DLL_PROCESS_DETACH).
fn asking_dll() -> Vec<u8> {
    dll(false, 0, 0, false, false, true)
}

/// HOOK.DLL, whose entry point also takes the hook `attach` away when
/// the DLL is loaded at another base than its own, and `detach` when it
/// goes from there, unless they are 0.
fn unhooking_dll(picky: bool, attach: u32, detach: u32) -> Vec<u8> {
    dll(picky, attach, detach, false, false, false)
}

/// HOOK.DLL, as `picky`, `attach` and `detach` (`unhooking_dll`),
/// `filters` (`filtering_dll`), `keeps` (`keeping_dll`) and `asks`
/// (`asking_dll`) say.
fn dll(picky: bool, attach: u32, detach: u32, filters: bool, keeps: bool, asks: bool) -> Vec<u8> {
    let mut b = Builder::dll(DLL_BASE, "HOOK.DLL");
    let kernel32 = [
        Imp::Name("GetModuleFileNameA"),
        Imp::Name("LoadLibraryA"),
        Imp::Name("ExitThread"),
    ];
    let user32 = [
        Imp::Name("UnhookWindowsHookEx"),
        Imp::Name("CallMsgFilterA"),
    ];
    let iat = b
        .imports(&[("KERNEL32.DLL", &kernel32), ("USER32.DLL", &user32)])
        .concat();
    let slot = |i: usize| dword_ptr(ebx + (iat[i] - DLL_BASE) as i32);
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE;
    let data = b.section(".data", &[0; 0x200], flags) as i32;
    // The attaches, the calls, a pointer that makes the DLL one that can
    // be moved, its path, and a MSG.
    let (attached, calls, pointer, path) = (data, data + 4, data + 8, data + 0x10);
    let msg = data + 0x120;
    b.reloc(pointer as u32);

    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut base = a.create_label();
    let mut main = a.create_label();
    let mut proc = a.create_label();
    let mut code = || -> Asm {
        // EBX = the DLL's base: the call pushes the address after it.
        let mut here = a.create_label();
        a.set_label(&mut base)?;
        a.call(here)?;
        a.set_label(&mut here)?;
        a.pop(ebx)?;
        a.sub(ebx, rva as i32 + 5)?;
        a.ret()?;

        // DllMain(instance, reason, reserved).
        a.set_label(&mut main)?;
        let mut other = a.create_label();
        let mut done = a.create_label();
        a.push(ebx)?;
        a.call(base)?;
        a.cmp(dword_ptr(esp + 12), 1)?;
        a.jne(other)?;
        a.inc(dword_ptr(ebx + attached))?;
        if attach != 0 {
            a.cmp(ebx, DLL_BASE as i32)?;
            a.je(done)?;
            a.push(attach as i32)?;
            a.call(slot(3))?;
        }
        if filters {
            a.cmp(ebx, DLL_BASE as i32)?;
            a.je(done)?;
            a.push(0)?;
            a.lea(eax, ptr(ebx + msg))?;
            a.push(eax)?;
            a.call(slot(4))?;
        }
        a.jmp(done)?;
        a.set_label(&mut other)?;
        a.cmp(dword_ptr(esp + 12), 0)?;
        a.jne(done)?;
        if detach != 0 {
            a.cmp(ebx, DLL_BASE as i32)?;
            a.je(done)?;
            a.push(detach as i32)?;
            a.call(slot(3))?;
        }
        if keeps {
            a.push(260)?;
            a.lea(eax, ptr(ebx + path))?;
            a.push(eax)?;
            a.push(ebx)?;
            a.call(slot(0))?;
            a.lea(eax, ptr(ebx + path))?;
            a.push(eax)?;
            a.call(slot(1))?;
        }
        if asks {
            a.push(0)?;
            a.lea(eax, ptr(ebx + msg))?;
            a.push(eax)?;
            a.call(slot(4))?;
        }
        a.set_label(&mut done)?;
        a.mov(eax, 1)?;
        if picky {
            a.xor(eax, eax)?;
            a.cmp(ebx, DLL_BASE as i32)?;
            a.sete(al)?;
        }
        a.pop(ebx)?;
        a.ret_1(12)?;

        // Proc(code, wParam, MSG*).
        a.set_label(&mut proc)?;
        let mut unhook = a.create_label();
        let mut filter = a.create_label();
        let mut end = a.create_label();
        let mut jump = a.create_label();
        let mut spin = a.create_label();
        let mut spinning = a.create_label();
        let mut out = a.create_label();
        a.push(ebx)?;
        a.push(esi)?;
        a.call(base)?;
        a.mov(esi, dword_ptr(esp + 20))?;
        a.inc(dword_ptr(ebx + calls))?;
        a.mov(eax, dword_ptr(ebx + attached))?;
        a.shl(eax, 8)?;
        a.add(eax, dword_ptr(ebx + calls))?;
        a.add(dword_ptr(esi + 8), eax)?;
        a.cmp(dword_ptr(esi + 4), WM_UNHOOK as i32)?;
        a.je(unhook)?;
        a.cmp(dword_ptr(esi + 4), WM_END as i32)?;
        a.je(end)?;
        a.cmp(dword_ptr(esi + 4), WM_JUMP as i32)?;
        a.je(jump)?;
        a.cmp(dword_ptr(esi + 4), WM_SPIN as i32)?;
        a.je(spin)?;
        a.cmp(dword_ptr(esi + 4), WM_STAY as i32)?;
        a.jne(out)?;
        a.push(260)?;
        a.lea(eax, ptr(ebx + path))?;
        a.push(eax)?;
        a.push(ebx)?;
        a.call(slot(0))?;
        a.lea(eax, ptr(ebx + path))?;
        a.push(eax)?;
        a.call(slot(1))?;
        a.set_label(&mut unhook)?;
        a.push(dword_ptr(esi + 12))?;
        a.call(slot(3))?;
        a.set_label(&mut filter)?;
        a.push(0)?;
        a.push(esi)?;
        a.call(slot(4))?;
        a.set_label(&mut out)?;
        a.xor(eax, eax)?;
        a.pop(esi)?;
        a.pop(ebx)?;
        a.ret_1(12)?;

        // ExitThread doesn't return.
        a.set_label(&mut end)?;
        a.push(0)?;
        a.call(slot(2))?;

        a.set_label(&mut spin)?;
        a.push(dword_ptr(esi + 12))?;
        a.call(slot(3))?;
        a.mov(ecx, 3 * RELOAD as i32)?;
        a.set_label(&mut spinning)?;
        a.dec(ecx)?;
        a.jne(spinning)?;
        a.jmp(filter)?;

        // To the stack pointer and the address that the thread's
        // information block points at.
        a.set_label(&mut jump)?;
        a.push(dword_ptr(esi + 12))?;
        a.call(slot(3))?;
        a.mov(eax, dword_ptr(0x14u64).fs())?;
        a.mov(esp, dword_ptr(eax))?;
        a.jmp(dword_ptr(eax + 4))
    };
    code().unwrap();
    let ip = (DLL_BASE + rva) as u64;
    let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
    let assembled = a.assemble_options(ip, options).unwrap();
    let at = |label| (assembled.label_ip(&label).unwrap() - DLL_BASE as u64) as u32;
    let (main, proc) = (at(main), at(proc));
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let code = assembled.inner.code_buffer;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.export(Some("Proc"), 1, proc);
    b.entry(main);
    b.build()
}

/// BARE.DLL, which has no entry point and imports from HOOK.DLL. Its
/// Proc only adds 1 to the message's wParam.
fn bare_dll() -> Vec<u8> {
    let mut b = Builder::dll(BARE_BASE, "BARE.DLL");
    b.imports(&[("HOOK.DLL", &[Imp::Name("Proc")])]);
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut proc = || -> Asm {
        // Proc(code, wParam, MSG*).
        a.mov(eax, dword_ptr(esp + 12))?;
        a.inc(dword_ptr(eax + 8))?;
        a.xor(eax, eax)?;
        a.ret_1(12)
    };
    proc().unwrap();
    let code = a.assemble((BARE_BASE + rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.export(Some("Proc"), 1, rva);
    b.build()
}

/// PLAIN.DLL, which imports from WINMM.DLL (`importing_dll`).
fn plain_dll() -> Vec<u8> {
    importing_dll(PLAIN_BASE, "PLAIN.DLL", "WINMM.DLL", "timeGetTime")
}

/// CRT.DLL, which imports from MSVCRT.DLL (`importing_dll`).
fn crt_dll() -> Vec<u8> {
    importing_dll(CRT_BASE, "CRT.DLL", "MSVCRT.DLL", "rand")
}

/// The DLL `name`, which has no entry point and imports `function`,
/// which takes no arguments, from the built-in DLL `import`. Its Proc
/// calls that import, and adds what CHILD.EXE looks for to the message's
/// wParam.
fn importing_dll(base: u32, name: &str, import: &str, function: &str) -> Vec<u8> {
    let mut b = Builder::dll(base, name);
    let iat = b.imports(&[(import, &[Imp::Name(function)])]).concat();
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    let mut proc = || -> Asm {
        // Proc(code, wParam, MSG*).
        a.call(dword_ptr(iat[0] as u64))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.add(dword_ptr(eax + 8), 0x101)?;
        a.xor(eax, eax)?;
        a.ret_1(12)
    };
    proc().unwrap();
    let code = a.assemble((base + rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), rva);
    b.export(Some("Proc"), 1, rva);
    b.build()
}

/// CHILD.EXE: it keeps HOOK.DLL from its own base, says that its thread
/// has a message queue, and gets a message. Then it says so, waits until
/// it may go on, and sends itself another message. The bits it exits
/// with are above. With `loads`, it first loads the HOOK.DLL next to it,
/// with these flags of LoadLibraryExA.
fn child(loads: Option<u32>) -> Vec<u8> {
    child_after(|a, l| match loads {
        Some(flags) => l.call(a, "LoadLibraryExA", &[At(DLL), Is(0), Is(flags)]),
        None => Ok(()),
    })
}

/// KEEPER.EXE: CHILD.EXE, but it first loads HOOK.DLL (`keeping_dll`) and
/// frees it.
fn keeper() -> Vec<u8> {
    child_after(|a, l| {
        l.call(a, "LoadLibraryA", &[At(DLL)])?;
        free_dll(a, l)
    })
}

/// OVER.EXE (PLAIN.DLL and WINMM.DLL) and CRTOVER.EXE (CRT.DLL and
/// MSVCRT.DLL): CHILD.EXE, but it first loads the DLL whose name is at
/// `dll`, and frees the one whose name is at `import`, which only the
/// first one holds.
fn over(dll: u32, import: u32) -> Vec<u8> {
    child_after(|a, l| {
        l.call(a, "LoadLibraryA", &[At(dll)])?;
        l.call(a, "GetModuleHandleA", &[At(import)])?;
        a.push(eax)?;
        l.call(a, "FreeLibrary", &[])
    })
}

/// DROPPER.EXE: it loads HOOK.DLL, says that its thread has a message
/// queue, waits until it may go on, and frees HOOK.DLL. Of the bits
/// above, it exits with those for HOOK.DLL: STAYED if it was loaded
/// before that, and LOADED if it was after.
fn dropper() -> Vec<u8> {
    program(|a, l| {
        l.call(a, "LoadLibraryA", &[At(DLL)])?;
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "WaitForSingleObject", &[In(GO_EVENT), Is(INFINITE)])?;
        loaded(a, l, STAYED)?;
        free_dll(a, l)?;
        loaded(a, l, LOADED)?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])
    })
}

/// `child`, which first does what `first` does.
fn child_after(first: impl FnOnce(&mut CodeAssembler, &Layout) -> Asm) -> Vec<u8> {
    program(|a, l| {
        first(a, l)?;
        let reserve = [
            Is(DLL_BASE),
            Is(0x1_0000),
            Is(MEM_RESERVE),
            Is(PAGE_NOACCESS),
        ];
        l.call(a, "VirtualAlloc", &reserve)?;
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "GetMessageA", &[At(MSG), Is(0), Is(0), Is(0)])?;
        a.cmp(l.var(MSG + 8), 0x101)?;
        check(a, HOOKED)?;
        loaded(a, l, LOADED)?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "WaitForSingleObject", &[In(GO_EVENT), Is(INFINITE)])?;
        l.call(a, "GetCurrentThreadId", &[])?;
        a.mov(l.var(TID), eax)?;
        let post = [In(TID), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        a.mov(l.var(MSG + 8), -1)?;
        let peek = [At(MSG), Is(0), Is(0), Is(0), Is(PM_REMOVE)];
        l.call(a, "PeekMessageA", &peek)?;
        a.cmp(l.var(MSG + 8), 0)?;
        check(a, UNHOOKED)?;
        loaded(a, l, STAYED)?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])
    })
}

/// Set the bit `bit` of EBX if HOOK.DLL is in the process.
fn loaded(a: &mut CodeAssembler, l: &Layout, bit: u32) -> Asm {
    l.call(a, "GetModuleHandleA", &[At(DLL)])?;
    a.test(eax, eax)?;
    a.setne(al)?;
    a.cmp(al, 1)?;
    check(a, bit)
}

/// WORKER.EXE: its second thread says in the mapping what its id is, and
/// gets a message, whose hook's procedure ends that thread. Then
/// WORKER.EXE sends itself a message. Of the bits above, it exits with
/// those for HOOK.DLL: loaded when the thread had ended, and after the
/// message.
fn worker() -> Vec<u8> {
    program(|a, l| {
        // CreateThread's last three arguments, then its start address,
        // which the call pushes: the code after it, the thread's.
        let mut create = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(create)?;
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "GetCurrentThreadId", &[])?;
        a.mov(ecx, l.var(VIEW))?;
        a.mov(dword_ptr(ecx), eax)?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "GetMessageA", &[At(MSG), Is(0), Is(0), Is(0)])?;
        a.ret_1(4)?;
        a.set_label(&mut create)?;
        l.call(a, "CreateThread", &[Is(0), Is(0)])?;
        a.mov(l.var(THREAD), eax)?;
        l.call(a, "WaitForSingleObject", &[In(THREAD), Is(INFINITE)])?;
        loaded(a, l, LOADED)?;
        l.call(a, "GetCurrentThreadId", &[])?;
        a.mov(l.var(TID), eax)?;
        let post = [In(TID), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        let peek = [At(MSG), Is(0), Is(0), Is(0), Is(PM_REMOVE)];
        l.call(a, "PeekMessageA", &peek)?;
        loaded(a, l, STAYED)?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])
    })
}

/// MOUSER.EXE: its second thread, whose window has the mouse, says in
/// the mapping what its id is, and gets a message, whose hook has
/// HOOK.DLL loaded. Then it says so and waits until it may go on. It
/// moves the mouse, and takes that message with 12 bytes of its stack's
/// committed part left once the function is called. The stack can still
/// grow. Then it sends itself a message. Of the bits above, it exits with
/// HOOKED, LOADED for before it takes the mouse's message, UNHOOKED if it
/// got that message, and STAYED for after its own.
fn mouser() -> Vec<u8> {
    program(|a, l| {
        let mut create = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(create)?;
        a.xor(ebx, ebx)?;
        let window = [
            Is(0),
            At(STATIC),
            Is(0),
            Is(WS_POPUP_VISIBLE),
            Is(0),
            Is(0),
            Is(100),
            Is(100),
            Is(0),
            Is(0),
            Is(0),
            Is(0),
        ];
        l.call(a, "CreateWindowExA", &window)?;
        a.push(eax)?;
        l.call(a, "SetCapture", &[])?;
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "GetCurrentThreadId", &[])?;
        a.mov(ecx, l.var(VIEW))?;
        a.mov(dword_ptr(ecx), eax)?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        let get = [At(MSG), Is(0), Is(WM_LEAVE), Is(WM_LEAVE)];
        l.call(a, "GetMessageA", &get)?;
        a.cmp(l.var(MSG + 8), 0x101)?;
        check(a, HOOKED)?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "WaitForSingleObject", &[In(GO_EVENT), Is(INFINITE)])?;
        loaded(a, l, LOADED)?;
        l.call(a, "SetCursorPos", &[Is(50), Is(50)])?;
        // The TIB's stack limit, and the five arguments and the return
        // address above those 12 bytes.
        a.mov(edi, esp)?;
        a.mov(eax, dword_ptr(8u64).fs())?;
        a.lea(esp, dword_ptr(eax + 36))?;
        let peek = [
            At(MSG),
            Is(0),
            Is(WM_MOUSEMOVE),
            Is(WM_MOUSEMOVE),
            Is(PM_REMOVE),
        ];
        l.call(a, "PeekMessageA", &peek)?;
        a.mov(esp, edi)?;
        a.cmp(eax, 1)?;
        check(a, UNHOOKED)?;
        post_itself(a, l)?;
        loaded(a, l, STAYED)?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])?;
        a.set_label(&mut create)?;
        l.call(a, "CreateThread", &[Is(0), Is(0)])?;
        a.mov(l.var(THREAD), eax)?;
        l.call(a, "WaitForSingleObject", &[In(THREAD), Is(INFINITE)])
    })
}

/// CORNER.EXE: its second thread says in the mapping what its id is, and
/// gets a message, whose hook has HOOK.DLL loaded. Then it says so and
/// waits until it may go on. It sends itself two messages, and takes the
/// first with 36 bytes of its stack's committed part left once the
/// function is called, and the second with 40. The stack can still grow.
/// Of the bits above, it exits with HOOKED, and with those for HOOK.DLL:
/// LOADED before the first message, AGAIN after it, and STAYED after the
/// second.
fn corner() -> Vec<u8> {
    program(|a, l| {
        let mut create = a.create_label();
        a.push(0)?;
        a.push(0)?;
        a.push(0)?;
        a.call(create)?;
        a.xor(ebx, ebx)?;
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "GetCurrentThreadId", &[])?;
        a.mov(ecx, l.var(VIEW))?;
        a.mov(dword_ptr(ecx), eax)?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "GetMessageA", &[At(MSG), Is(0), Is(0), Is(0)])?;
        a.cmp(l.var(MSG + 8), 0x101)?;
        check(a, HOOKED)?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "WaitForSingleObject", &[In(GO_EVENT), Is(INFINITE)])?;
        loaded(a, l, LOADED)?;
        a.mov(edi, esp)?;
        for (left, bit) in [(36i32, AGAIN), (40, STAYED)] {
            // PeekMessageA's five arguments and its return address are
            // above what is left.
            a.mov(eax, dword_ptr(8u64).fs())?;
            a.lea(esp, dword_ptr(eax + (left + 24)))?;
            post_itself(a, l)?;
            a.mov(esp, edi)?;
            loaded(a, l, bit)?;
        }
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])?;
        a.set_label(&mut create)?;
        l.call(a, "CreateThread", &[Is(0), Is(0)])?;
        a.mov(l.var(THREAD), eax)?;
        l.call(a, "WaitForSingleObject", &[In(THREAD), Is(INFINITE)])
    })
}

/// JUMPER.EXE: it gets a message, whose hook's procedure jumps back into
/// it. Then it has the system call a DLL's entry point, so that the call
/// it left is seen to be gone, and asks for other hooks. Of the bits
/// above, it exits with those for HOOK.DLL: loaded after the jump, and
/// after that. A procedure that returns makes it exit with UNHOOKED.
/// With `takes`, it is TAKER.EXE: it takes a message it sends itself,
/// and asks for no other hooks.
fn jumper(takes: bool) -> Vec<u8> {
    program(|a, l| {
        let mut wait = a.create_label();
        a.call(wait)?;

        // The jump comes here.
        a.xor(ebx, ebx)?;
        loaded(a, l, LOADED)?;
        l.call(a, "LoadLibraryA", &[At(GOOD)])?;
        if takes {
            post_itself(a, l)?;
        } else {
            l.call(a, "CallMsgFilterA", &[At(MSG), Is(0)])?;
        }
        loaded(a, l, STAYED)?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])?;

        a.set_label(&mut wait)?;
        a.pop(eax)?;
        a.mov(l.var(JUMP + 4), eax)?;
        a.mov(l.var(JUMP), esp)?;
        a.mov(dword_ptr(0x14u64).fs(), (l.data + JUMP) as i32)?;
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "GetMessageA", &[At(MSG), Is(0), Is(0), Is(0)])?;
        l.call(a, "ExitProcess", &[Is(UNHOOKED)])
    })
}

/// FREER.EXE: it gets a message, whose hook has HOOK.DLL loaded, and
/// frees HOOK.DLL, though it didn't load it. After WM_AGAIN, it sends
/// itself a message while the hook is still set, and frees HOOK.DLL
/// again. Then it loads HOOK.DLL itself, says so, waits until it may go
/// on, and sends itself another message. The bits it exits with are
/// above, LOADED being for after the first time it freed HOOK.DLL.
fn freer() -> Vec<u8> {
    program(|a, l| {
        let mut once = a.create_label();
        l.call(a, "PeekMessageA", &[At(MSG), Is(0), Is(0), Is(0), Is(0)])?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "GetMessageA", &[At(MSG), Is(0), Is(0), Is(0)])?;
        a.cmp(l.var(MSG + 8), 0x101)?;
        check(a, HOOKED)?;
        a.mov(esi, l.var(MSG + 4))?;
        free_dll(a, l)?;
        loaded(a, l, LOADED)?;
        a.cmp(esi, WM_AGAIN as i32)?;
        a.jne(once)?;
        post_itself(a, l)?;
        a.cmp(l.var(MSG + 8), 0x101)?;
        check(a, AGAIN)?;
        free_dll(a, l)?;
        a.set_label(&mut once)?;
        l.call(a, "LoadLibraryA", &[At(DLL)])?;
        l.call(a, "SetEvent", &[In(READY_EVENT)])?;
        l.call(a, "WaitForSingleObject", &[In(GO_EVENT), Is(INFINITE)])?;
        post_itself(a, l)?;
        a.cmp(l.var(MSG + 8), 0)?;
        check(a, UNHOOKED)?;
        loaded(a, l, STAYED)?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])
    })
}

/// Free HOOK.DLL once.
fn free_dll(a: &mut CodeAssembler, l: &Layout) -> Asm {
    l.call(a, "GetModuleHandleA", &[At(DLL)])?;
    a.push(eax)?;
    l.call(a, "FreeLibrary", &[])
}

/// Post WM_LEAVE to the running thread and get it.
fn post_itself(a: &mut CodeAssembler, l: &Layout) -> Asm {
    l.call(a, "GetCurrentThreadId", &[])?;
    a.mov(l.var(TID), eax)?;
    let post = [In(TID), Is(WM_LEAVE), Is(0), Is(0)];
    l.call(a, "PostThreadMessageA", &post)?;
    a.mov(l.var(MSG + 8), -1)?;
    let peek = [At(MSG), Is(0), Is(0), Is(0), Is(PM_REMOVE)];
    l.call(a, "PeekMessageA", &peek)
}

/// Load the DLL whose name is at `dll` and find Proc.
fn find_proc(a: &mut CodeAssembler, l: &Layout, dll: u32) -> Asm {
    l.call(a, "LoadLibraryA", &[At(dll)])?;
    a.mov(l.var(MODULE), eax)?;
    l.call(a, "GetProcAddress", &[In(MODULE), At(PROC)])?;
    a.mov(l.var(ADDRESS), eax)
}

/// Start the program whose name is at `name`.
fn start(a: &mut CodeAssembler, l: &Layout, name: u32) -> Asm {
    let none = Is(0);
    let args = [
        none,
        At(name),
        none,
        none,
        none,
        none,
        none,
        none,
        At(STARTUP),
        At(INFO),
    ];
    l.call(a, "CreateProcessA", &args)
}

/// SETTER.EXE: it has no window, hooks the thread whose id is in the
/// mapping, and ends.
fn setter() -> Vec<u8> {
    program(|a, l| {
        find_proc(a, l, DLL)?;
        a.mov(eax, l.var(VIEW))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(l.var(TID), eax)?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(TID)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        a.test(eax, eax)?;
        a.setne(al)?;
        a.movzx(eax, al)?;
        a.push(eax)?;
        l.call(a, "ExitProcess", &[])
    })
}

/// Wait for CHILD.EXE, then exit with what it did.
fn exit_as_child(a: &mut CodeAssembler, l: &Layout) -> Asm {
    l.call(a, "SetEvent", &[In(GO_EVENT)])?;
    l.call(a, "WaitForSingleObject", &[In(INFO), Is(INFINITE)])?;
    l.call(a, "GetExitCodeProcess", &[In(INFO), At(EXIT)])?;
    l.call(a, "ExitProcess", &[In(EXIT)])
}

/// Starts CHILD.EXE, hooks its thread and sends that the message
/// `message`. With `unhook`, the hook is taken away from here.
fn hooks_child(message: u32, unhook: bool) -> Vec<u8> {
    hooks(CHILD, message, unhook)
}

/// `hooks_child` with the program whose name is at `target`.
fn hooks(target: u32, message: u32, unhook: bool) -> Vec<u8> {
    hooks_with(DLL, target, message, unhook)
}

/// `hooks` with Proc of the DLL whose name is at `dll`.
fn hooks_with(dll: u32, target: u32, message: u32, unhook: bool) -> Vec<u8> {
    program(|a, l| {
        find_proc(a, l, dll)?;
        start(a, l, target)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(INFO + 12)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        a.mov(l.var(HOOK), eax)?;
        let post = [In(INFO + 12), Is(message), Is(0), In(HOOK)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        if unhook {
            l.call(a, "UnhookWindowsHookEx", &[In(HOOK)])?;
        }
        exit_as_child(a, l)
    })
}

/// Starts CHILD.EXE, sets a WH_MSGFILTER and a WH_GETMESSAGE hook on its
/// thread, both with Proc of the DLL whose name is at `dll`, and sends
/// the thread a message.
fn hooks_child_twice(dll: u32) -> Vec<u8> {
    program(|a, l| {
        find_proc(a, l, dll)?;
        start(a, l, CHILD)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        for kind in [WH_MSGFILTER, WH_GETMESSAGE] {
            let hook = [Is(kind), In(ADDRESS), In(MODULE), In(INFO + 12)];
            l.call(a, "SetWindowsHookExA", &hook)?;
        }
        let post = [In(INFO + 12), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        exit_as_child(a, l)
    })
}

/// Run `program` as C:\T.EXE, with the other programs, HOOK.DLL,
/// BARE.DLL, PLAIN.DLL, CRT.DLL and GOOD.DLL, which is HOOK.DLL by
/// another name, next to it, and another HOOK.DLL in C:\SUB, to its end:
/// its exit code. An exception prints a message.
fn run(test: &str, program: Vec<u8>) -> u32 {
    run_with(test, program, hook_dll(false))
}

/// `run` with `dll` as HOOK.DLL.
fn run_with(test: &str, program: Vec<u8>, dll: Vec<u8>) -> u32 {
    run_batches(test, program, dll, false)
}

/// `run_with`, and with `reload`, the machine is saved every `RELOAD`
/// instructions, and a new one goes on from its state: a load into the
/// same machine would leave what the state doesn't have as it was.
fn run_batches(test: &str, program: Vec<u8>, dll: Vec<u8>, reload: bool) -> u32 {
    let dir = PathBuf::from("target/test_win32_hooks").join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let files = [
        ("T.EXE", program),
        ("CHILD.EXE", child(None)),
        ("LOADER.EXE", child(Some(0))),
        ("RAW.EXE", child(Some(DONT_RESOLVE_DLL_REFERENCES))),
        ("SETTER.EXE", setter()),
        ("WORKER.EXE", worker()),
        ("JUMPER.EXE", jumper(false)),
        ("TAKER.EXE", jumper(true)),
        ("MOUSER.EXE", mouser()),
        ("CORNER.EXE", corner()),
        ("FREER.EXE", freer()),
        ("KEEPER.EXE", keeper()),
        ("OVER.EXE", over(PLAIN, WINMM)),
        ("CRTOVER.EXE", over(CRT, MSVCRT)),
        ("DROPPER.EXE", dropper()),
        ("HOOK.DLL", dll),
        ("BARE.DLL", bare_dll()),
        ("PLAIN.DLL", plain_dll()),
        ("CRT.DLL", crt_dll()),
        ("GOOD.DLL", hook_dll(false)),
        ("SUB/HOOK.DLL", hook_dll(true)),
    ];
    fs::create_dir(dir.join("SUB")).unwrap();
    for (name, bytes) in files {
        fs::write(dir.join(name), bytes).unwrap();
    }
    let machine = || {
        let mut cpu = Cpu::new(dir.clone());
        cpu.bus.win32.enabled = true;
        cpu.host_console = Some(HostConsole::default());
        cpu.load_shell();
        cpu
    };
    let mut cpu = machine();
    assert!(cpu.load_executable("T.EXE", None));
    let mut reloaded = cpu.bus.clock.icount;
    for _ in 0..400 {
        if reload && cpu.bus.clock.icount >= reloaded + RELOAD {
            let state = rust_dos::savestate::machine::save(&cpu);
            // What was printed isn't in the state.
            let console = cpu.host_console.take();
            cpu = machine();
            rust_dos::savestate::machine::load(&mut cpu, &state).unwrap();
            cpu.host_console = console;
            reloaded = cpu.bus.clock.icount;
        }
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            let console = cpu.host_console.as_ref().unwrap();
            let printed = [&console.stdout[..], &console.stderr[..]].concat();
            assert!(printed.is_empty(), "{}", String::from_utf8_lossy(&printed));
            return cpu.errorlevel.into();
        }
    }
    let console = cpu.host_console.as_ref().unwrap();
    let printed = [&console.stdout[..], &console.stderr[..]].concat();
    panic!("no end: {}", String::from_utf8_lossy(&printed));
}

/// The procedure of a hook on another process's thread runs in that
/// process: the DLL is loaded there, away from its base, its entry point
/// runs, and the procedure is found where the DLL is. When the process
/// that set the hook takes it away, the DLL goes.
#[test]
fn a_hook_of_another_process_has_its_dll_loaded_there() {
    let code = run("unhooked_by_its_owner", hooks_child(WM_LEAVE, true));
    assert_eq!(code, HOOKED | UNHOOKED | LOADED);
}

/// A procedure can take its own hook away, and its DLL stays until it
/// has returned, though other hooks are asked for before that. Then the
/// DLL goes.
#[test]
fn a_hook_that_takes_itself_away_returns_before_its_dll_goes() {
    let code = run("unhooks_itself", hooks_child(WM_UNHOOK, false));
    assert_eq!(code & !LOADED, HOOKED | UNHOOKED);
}

/// The DLL stays when the procedure loaded it once more, as QT2FIX.DLL
/// does before it takes its hook away: the hook held one reference.
#[test]
fn a_hooks_dll_that_loads_itself_again_stays() {
    let code = run("stays", hooks_child(WM_STAY, false));
    assert_eq!(code, HOOKED | UNHOOKED | LOADED | STAYED);
}

/// A hook goes with the process that set it, though no process has a
/// window: the message comes without it, and the DLL isn't loaded.
#[test]
fn a_hook_goes_with_a_process_without_windows() {
    let t = program(|a, l| {
        start(a, l, CHILD)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        // CHILD.EXE's process handle and thread id are kept in EDI and
        // ESI while SETTER.EXE starts.
        a.mov(edi, l.var(INFO))?;
        a.mov(esi, l.var(INFO + 12))?;
        a.mov(eax, l.var(VIEW))?;
        a.mov(dword_ptr(eax), esi)?;
        start(a, l, SETTER)?;
        l.call(a, "WaitForSingleObject", &[In(INFO), Is(INFINITE)])?;
        l.call(a, "GetExitCodeProcess", &[In(INFO), At(EXIT)])?;
        a.mov(l.var(INFO), edi)?;
        a.mov(l.var(INFO + 12), esi)?;
        // SETTER.EXE set its hook, or this exits with 80h.
        let mut set = a.create_label();
        a.cmp(l.var(EXIT), 1)?;
        a.je(set)?;
        l.call(a, "ExitProcess", &[Is(0x80)])?;
        a.set_label(&mut set)?;
        let post = [In(INFO + 12), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        exit_as_child(a, l)
    });
    assert_eq!(run("owner_ended", t), UNHOOKED);
}

/// A hook of another process's thread needs the DLL its procedure is in:
/// without one, or with a handle that isn't a module's, it isn't set.
#[test]
fn a_hook_of_another_process_needs_its_module() {
    let t = program(|a, l| {
        find_proc(a, l, DLL)?;
        start(a, l, CHILD)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        let errors = [(0, ERROR_HOOK_NEEDS_HMOD), (0x1234, ERROR_MOD_NOT_FOUND)];
        for (i, (module, error)) in errors.into_iter().enumerate() {
            let hook = [Is(WH_GETMESSAGE), In(ADDRESS), Is(module), In(INFO + 12)];
            l.call(a, "SetWindowsHookExA", &hook)?;
            a.test(eax, eax)?;
            check(a, 1 << (2 * i))?;
            l.call(a, "GetLastError", &[])?;
            a.cmp(eax, error)?;
            check(a, 2 << (2 * i))?;
        }
        let post = [In(INFO + 12), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        l.call(a, "SetEvent", &[In(GO_EVENT)])?;
        l.call(a, "WaitForSingleObject", &[In(INFO), Is(INFINITE)])?;
        a.push(ebx)?;
        l.call(a, "ExitProcess", &[])
    });
    assert_eq!(run("no_module", t), 0xF);
}

/// A hook whose DLL doesn't load in the hooked process isn't called, and
/// the message comes. HOOK.DLL loads in the program that sets the hook,
/// at its own base, but its entry point fails in CHILD.EXE.
#[test]
fn a_hook_whose_dll_does_not_load_is_passed_over() {
    let program = hooks_child(WM_LEAVE, true);
    let code = run_with("does_not_load", program, hook_dll(true));
    assert_eq!(code, UNHOOKED);
}

/// A hook isn't called in a DLL whose entry point failed, and the DLL
/// goes, though another hook in it was asked for while the entry point
/// ran.
#[test]
fn a_hook_is_not_called_in_a_dll_whose_entry_point_failed() {
    let t = hooks_child_twice(DLL);
    assert_eq!(run_with("fails_while_asked", t, filtering_dll()), UNHOOKED);
}

/// A DLL without an entry point doesn't load when the entry point of a
/// DLL it imports from fails. A hook isn't called in it, and both DLLs
/// go, though another hook in it was asked for while that entry point
/// ran.
#[test]
fn a_hook_is_not_called_in_a_dll_whose_import_failed() {
    let t = hooks_child_twice(BARE);
    assert_eq!(run_with("import_fails", t, filtering_dll()), UNHOOKED);
}

/// A hook isn't called in a DLL that the process loaded without its
/// imports, which its procedure couldn't call. RAW.EXE's own reference
/// to the DLL stays.
#[test]
fn a_hook_is_not_called_in_a_dll_loaded_without_its_imports() {
    let code = run("unresolved", hooks(RAW, WM_LEAVE, false));
    assert_eq!(code, UNHOOKED | LOADED | STAYED);
}

/// A hook is called in a DLL that stays though its entry point was told
/// that it goes: the entry point loaded the DLL again. LoadLibrary
/// doesn't call an entry point again for a DLL that is there. What
/// Windows does isn't known.
#[test]
fn a_hook_is_called_in_a_dll_kept_as_it_was_detached() {
    let program = hooks(KEEPER, WM_LEAVE, true);
    let code = run_with("kept", program, keeping_dll());
    assert_eq!(code, HOOKED | UNHOOKED | LOADED | STAYED);
}

/// A hook isn't called in a DLL that imports from one that a FreeLibrary
/// lets go of, and both go. HOOK.DLL's entry point, told that HOOK.DLL
/// goes, asks for a hook in BARE.DLL, which loads only then. If the hook
/// were called, its reference to BARE.DLL would keep HOOK.DLL too.
#[test]
fn a_hook_is_not_called_in_a_dll_whose_import_goes() {
    let t = program(|a, l| {
        find_proc(a, l, BARE)?;
        start(a, l, DROPPER)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        let hook = [Is(WH_MSGFILTER), In(ADDRESS), In(MODULE), In(INFO + 12)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        exit_as_child(a, l)
    });
    assert_eq!(run_with("import_goes", t, asking_dll()), STAYED);
}

/// A hook is called in a DLL without an entry point that imports from a
/// built-in DLL the program freed too often: the built-in one's
/// functions go on working. HOOK.DLL isn't loaded.
#[test]
fn a_hook_is_called_in_a_dll_whose_builtin_import_was_freed() {
    let code = run("over_freed", hooks_with(PLAIN, OVER, WM_LEAVE, true));
    assert_eq!(code, HOOKED | UNHOOKED);
}

/// A hook isn't called in a DLL without an entry point that imports from
/// MSVCRT.DLL, which the program freed too often: the heap that
/// MSVCRT.DLL's functions need has gone. HOOK.DLL isn't loaded.
#[test]
fn a_hook_is_not_called_in_a_dll_whose_msvcrt_was_freed() {
    let t = hooks_with(CRT, CRT_OVER, WM_LEAVE, true);
    assert_eq!(run("msvcrt_freed", t), UNHOOKED);
}

/// A program that frees a hook's DLL though it didn't load it takes the
/// hook's reference. The DLL goes, and when the hook goes, the reference
/// the program took since with LoadLibrary stays.
#[test]
fn a_dll_freed_too_often_is_not_freed_again_for_its_hook() {
    let code = run("freed_once", hooks(FREER, WM_LEAVE, true));
    assert_eq!(code, HOOKED | UNHOOKED | STAYED);
}

/// With its DLL freed too often, a hook's next call loads the DLL again,
/// and isn't made where the DLL was. What Windows does isn't known.
#[test]
fn a_hook_whose_dll_was_freed_too_often_loads_it_again() {
    let code = run("freed_twice", hooks(FREER, WM_AGAIN, true));
    assert_eq!(code, HOOKED | AGAIN | UNHOOKED | STAYED);
}

/// Starts CHILD.EXE, sets `older` hooks of GOOD.DLL on its thread and
/// then one of HOOK.DLL, the newest, and sends the thread a message. The
/// hooks' handles are `FIRST_HOOK` on, in the order they are set.
fn hooks_child_with_both(older: u32) -> Vec<u8> {
    program(|a, l| {
        // HOOK.DLL loads first, as it needs its own base. Its handle and
        // its Proc are kept in ESI and EDI while GOOD.DLL's are set.
        find_proc(a, l, DLL)?;
        a.mov(esi, l.var(MODULE))?;
        a.mov(edi, l.var(ADDRESS))?;
        find_proc(a, l, GOOD)?;
        start(a, l, CHILD)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(INFO + 12)];
        for _ in 0..older {
            l.call(a, "SetWindowsHookExA", &hook)?;
        }
        a.mov(l.var(MODULE), esi)?;
        a.mov(l.var(ADDRESS), edi)?;
        l.call(a, "SetWindowsHookExA", &hook)?;
        let post = [In(INFO + 12), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        exit_as_child(a, l)
    })
}

/// The hook after one whose DLL doesn't load is called. HOOK.DLL's hook
/// is the newer one, and its entry point fails in CHILD.EXE.
#[test]
fn the_hook_after_one_whose_dll_does_not_load_is_called() {
    let code = run_with("next_is_called", hooks_child_with_both(1), hook_dll(true));
    // GOOD.DLL's Proc sees the second message as well.
    assert_eq!(code, HOOKED);
}

/// When HOOK.DLL's entry point takes a hook away, the next one that is
/// still set is called: whether HOOK.DLL loads or not, and whether its
/// own hook went or the one after it. That one can also go later, when
/// HOOK.DLL is let go of because its own hook went.
#[test]
fn a_hook_after_one_taken_away_while_a_dll_loads_is_called() {
    let (next, own) = (FIRST_HOOK + 1, FIRST_HOOK + 2);
    for (test, picky, attach, detach) in [
        ("own_goes_and_loads", false, own, 0),
        ("own_goes_and_fails", true, own, 0),
        ("next_goes_and_fails", true, next, 0),
        ("own_goes_then_next", false, own, next),
    ] {
        let dll = unhooking_dll(picky, attach, detach);
        let code = run_with(test, hooks_child_with_both(2), dll);
        // Neither message finds HOOK.DLL loaded, and GOOD.DLL's Proc
        // sees both.
        assert_eq!(code, HOOKED, "{test}");
    }
}

/// A hook's procedure isn't called in another DLL of the same file name:
/// LOADER.EXE has C:\HOOK.DLL, and the hook is in C:\SUB\HOOK.DLL.
#[test]
fn a_hook_is_not_called_in_another_dll_of_the_same_name() {
    let t = program(|a, l| {
        find_proc(a, l, OTHER)?;
        start(a, l, LOADER)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(INFO + 12)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        let post = [In(INFO + 12), Is(WM_LEAVE), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        exit_as_child(a, l)
    });
    // LOADER.EXE's own HOOK.DLL stays.
    assert_eq!(run("same_name", t), UNHOOKED | LOADED | STAYED);
}

/// A procedure that ended its thread doesn't keep its DLL loaded, and
/// nor does the hook of that thread, which is still set.
#[test]
fn a_procedure_that_ends_its_thread_lets_its_dll_go() {
    let t = program(|a, l| {
        find_proc(a, l, DLL)?;
        start(a, l, WORKER)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        a.mov(eax, l.var(VIEW))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(l.var(TID), eax)?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(TID)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        let post = [In(TID), Is(WM_END), Is(0), Is(0)];
        l.call(a, "PostThreadMessageA", &post)?;
        exit_as_child(a, l)
    });
    assert_eq!(run("ends_its_thread", t), LOADED);
}

/// Loading a state saved during a procedure that took its hook away
/// keeps its DLL until it returns, though other hooks are asked for
/// after the load. Then the DLL goes.
#[test]
fn a_state_saved_in_a_procedure_keeps_its_dll_until_it_returns() {
    let t = hooks_child(WM_SPIN, false);
    let code = run_batches("reloaded", t, hook_dll(false), true);
    assert_eq!(code & !LOADED, HOOKED | UNHOOKED);
}

/// A procedure that took its hook away and jumped out without returning
/// doesn't keep its DLL loaded.
#[test]
fn a_procedure_that_jumps_out_lets_its_dll_go() {
    assert_eq!(run("jumps_out", hooks_and_jumps(JUMPER)), LOADED);
}

/// The thread of a procedure that jumped out still counts as in hooks of
/// its kind. The DLL goes all the same when that thread takes a message,
/// though no other hooks are asked for.
#[test]
fn a_dll_goes_with_a_message_after_its_procedure_jumped_out() {
    let code = run("jumps_out_and_takes", hooks_and_jumps(TAKER));
    assert_eq!(code, LOADED);
}

/// Starts the program whose name is at `target`, hooks its thread and
/// sends that WM_JUMP.
fn hooks_and_jumps(target: u32) -> Vec<u8> {
    program(|a, l| {
        find_proc(a, l, DLL)?;
        start(a, l, target)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(INFO + 12)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        a.mov(l.var(HOOK), eax)?;
        let post = [In(INFO + 12), Is(WM_JUMP), Is(0), In(HOOK)];
        l.call(a, "PostThreadMessageA", &post)?;
        exit_as_child(a, l)
    })
}

/// A thread with no hook gets its mouse message while a hook's DLL waits
/// to go from its process, though there is no room on the stack for what
/// a mouse hook gets. The DLL goes later.
#[test]
fn a_mouse_message_is_not_lost_while_a_hooks_dll_waits_to_go() {
    let code = run("mouse_message", hooks_thread_until_go(MOUSER));
    assert_eq!(code, HOOKED | LOADED | UNHOOKED);
}

/// A hook's DLL goes when a message is taken only if the system's calls
/// for that fit on the committed part of the stack: CallHooks and its
/// arguments take 20 bytes, the call that frees the DLL 4, and its entry
/// point with its arguments 16. With less room, the program goes on, and
/// the DLL waits.
#[test]
fn a_hooks_dll_goes_only_where_its_calls_fit_on_the_stack() {
    let code = run("corner", hooks_thread_until_go(CORNER));
    assert_eq!(code, HOOKED | LOADED | AGAIN);
}

/// Starts the program whose name is at `target`, hooks the thread whose
/// id it puts in the mapping, and sends that a message. Then it takes the
/// hook away, and the program may go on.
fn hooks_thread_until_go(target: u32) -> Vec<u8> {
    program(|a, l| {
        find_proc(a, l, DLL)?;
        start(a, l, target)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        a.mov(eax, l.var(VIEW))?;
        a.mov(eax, dword_ptr(eax))?;
        a.mov(l.var(TID), eax)?;
        let hook = [Is(WH_GETMESSAGE), In(ADDRESS), In(MODULE), In(TID)];
        l.call(a, "SetWindowsHookExA", &hook)?;
        a.mov(l.var(HOOK), eax)?;
        let post = [In(TID), Is(WM_LEAVE), Is(0), In(HOOK)];
        l.call(a, "PostThreadMessageA", &post)?;
        l.call(a, "WaitForSingleObject", &[In(READY_EVENT), Is(INFINITE)])?;
        l.call(a, "UnhookWindowsHookEx", &[In(HOOK)])?;
        exit_as_child(a, l)
    })
}

/// The DLL stays between a hook's calls, and the hooked process can end
/// before the one that set the hook.
#[test]
fn a_hooked_process_can_end_before_the_hook_goes() {
    let code = run("target_ends_first", hooks_child(WM_LEAVE, false));
    assert_eq!(code, HOOKED | LOADED | STAYED);
}
