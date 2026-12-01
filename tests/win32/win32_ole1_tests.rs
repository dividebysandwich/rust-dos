//! OLE 1's DDE conversation, between a client and a server in two
//! processes: a client that speaks raw DDE to OLESVR32.DLL, and OLECLI32.DLL
//! speaking to OLESVR32.DLL. #2643.
//!
//! The expected logs follow what a probe of ours recorded on Windows 98
//! SE, booted in rust-dos, between Microsoft's OLECLI32 and OLESVR32: every
//! DDE message with its atoms and blocks, and every callback each library
//! made. The probe's source and its log are in `data/win98-ole1-dde`.
//!
//! The programs are PE files made with rust-dos-pe's builder, their code
//! assembled with iced. S.EXE is an OLE 1 server of the class RdOle1 whose
//! callbacks print what they are called with. After the object's DoVerb it
//! does what a server does when its user saves and closes the document:
//! it tells OLESVR32's OLECLIENT that the object changed, calls
//! OleSavedServerDoc, tells the OLECLIENT that it closed, and revokes the
//! document. T.EXE is the client. Both print to the console, so their
//! lines come in the order they happen, "S:" for the server and "T:" for
//! the client.

use iced_x86::BlockEncoderOptions;
use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

const WM_USER: i32 = 0x400;
const WM_DDE_INITIATE: i32 = 0x3E0;
const WM_DDE_TERMINATE: i32 = 0x3E1;
const WM_DDE_ADVISE: i32 = 0x3E2;
const WM_DDE_ACK: i32 = 0x3E4;
const WM_DDE_DATA: i32 = 0x3E5;
const WM_DDE_EXECUTE: i32 = 0x3E8;
const HWND_BROADCAST: i32 = 0xFFFF;
const GMEM_MOVEABLE_DDESHARE: i32 = 0x2002;
const HKEY_CLASSES_ROOT: i32 = 0x8000_0000_u32 as i32;
const REG_SZ: i32 = 1;
const CF_METAFILEPICT: i32 = 3;

/// The client's CallBack codes.
const OLE_CHANGED: i32 = 0;
const OLE_CLOSED: i32 = 2;
const OLE_RELEASE: i32 = 5;

/// The functions every program imports. The OLE client adds
/// `OLECLI32_IMPORTS`, so that the others load without OLECLI32.DLL.
const IMPORTS: &[(&str, &[&str])] = &[
    (
        "KERNEL32.DLL",
        &[
            "ExitProcess",
            "GetStdHandle",
            "WriteFile",
            "GetCommandLineA",
            "WinExec",
            "GlobalAddAtomA",
            "GlobalGetAtomNameA",
            "GlobalAlloc",
            "GlobalFree",
            "GlobalLock",
            "GlobalUnlock",
            "GlobalSize",
            "lstrcpyA",
            "Sleep",
            "GetCurrentThreadId",
        ],
    ),
    (
        "USER32.DLL",
        &[
            "wvsprintfA",
            "RegisterClassA",
            "CreateWindowExA",
            "DefWindowProcA",
            "GetMessageA",
            "PeekMessageA",
            "DispatchMessageA",
            "PostMessageA",
            "SendMessageA",
            "PostThreadMessageA",
            "PostQuitMessage",
            "GetClassNameA",
            "RegisterClipboardFormatA",
            "GetClipboardFormatNameA",
            "PackDDElParam",
            "UnpackDDElParam",
            "FreeDDElParam",
            "FindWindowA",
        ],
    ),
    ("GDI32.DLL", &["SetMetaFileBitsEx"]),
    ("ADVAPI32.DLL", &["RegSetValueA"]),
    (
        "OLESVR32.DLL",
        &[
            "OleRegisterServer",
            "OleRevokeServer",
            "OleSavedServerDoc",
            "OleRevokeServerDoc",
        ],
    ),
];

const OLECLI32_IMPORTS: (&str, &[&str]) = (
    "OLECLI32.DLL",
    &[
        "OleRegisterClientDoc",
        "OleRevokeClientDoc",
        "OleCreate",
        "OleActivate",
        "OleRelease",
        "OleQueryReleaseStatus",
        "OleQueryReleaseMethod",
        "OleQueryReleaseError",
        "OleQueryOpen",
        "OleQueryType",
        "OleGetData",
        "OleSaveToStream",
        "OleLoadFromStream",
        "OleEnumFormats",
    ],
);

// The data's fixed places; the strings follow them.

/// The console's handle, and WriteFile's count.
const OUT: u32 = 0x00;
const WRITTEN: u32 = 0x04;
/// A MSG.
const MSG: u32 = 0x10;
const MSG_HWND: u32 = MSG;
const MSG_MESSAGE: u32 = MSG + 4;
const MSG_WPARAM: u32 = MSG + 8;
const MSG_LPARAM: u32 = MSG + 12;
/// The client's window, the server's and the document's windows, and the
/// lParam of the last sent ACK.
const WINDOW: u32 = 0x30;
const PEER: u32 = 0x34;
const DOC_PEER: u32 = 0x38;
const ACK_LPARAM: u32 = 0x3C;
/// The client's block, and UnpackDDElParam's outputs.
const BLOCK: u32 = 0x4C;
const LOW: u32 = 0x50;
const HIGH: u32 = 0x54;
/// The registered formats Native and OwnerLink.
const NATIVE: u32 = 0x58;
const OWNER_LINK: u32 = 0x5C;
/// The server's structures, each a pointer to its table, and its handles.
const SERVER: u32 = 0x60;
const DOCUMENT: u32 = 0x64;
const OBJECT: u32 = 0x68;
const SERVER_HANDLE: u32 = 0x6C;
const DOC_HANDLE: u32 = 0x70;
/// The OLECLIENT that GetObject gave the server.
const SERVER_CLIENT: u32 = 0x74;
/// The client's OLECLIENT, document handle and object, and the stream.
const CLIENT: u32 = 0x78;
const CLIENT_DOC: u32 = 0x7C;
const CLIENT_OBJECT: u32 = 0x80;
const STREAM: u32 = 0x84;
const STREAM_PUT: u32 = 0x88;
const STREAM_GET: u32 = 0x8C;
/// A dword for an output of a call, and another.
const OUTPUT: u32 = 0x90;
const OUTPUT2: u32 = 0x94;
/// How many times the client's CallBack got each code (0 to 7).
const SEEN: u32 = 0xA0;
/// A WNDCLASS.
const WNDCLASS: u32 = 0xC0;
/// The tables of callbacks.
const SERVER_TABLE: u32 = 0x100;
const DOC_TABLE: u32 = 0x120;
const OBJECT_TABLE: u32 = 0x140;
const CLIENT_TABLE: u32 = 0x1A0;
const STREAM_TABLE: u32 = 0x1A8;
/// A string read back: an atom's or a format's name, a class name.
const NAME: u32 = 0x200;
const NAME2: u32 = 0x300;
/// What the printing function writes.
const LINE: u32 = 0x400;
/// The stream's bytes.
const STREAM_BYTES: u32 = 0x800;
const STREAM_SIZE: u32 = 0x800;
/// Where the strings start, and how many bytes they may take.
const STRINGS: u32 = 0x1000;
const STRINGS_ROOM: usize = 0x2000;

/// A metafile with SetWindowExt(100, 100) and Rectangle(0, 0, 100, 100),
/// the server's picture.
const METAFILE: &[u8] = &[
    0x01, 0x00, 0x09, 0x00, 0x00, 0x03, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x0C, 0x02, 0x64, 0x00, 0x64, 0x00, 0x07, 0x00, 0x00, 0x00,
    0x1B, 0x04, 0x64, 0x00, 0x64, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// An argument of `Prog::call` and `Prog::say`.
#[derive(Clone, Copy)]
enum Arg<'s> {
    /// A value.
    I(i32),
    /// The address of a string, made in the data.
    S(&'s str),
    /// The address of a place in the data.
    At(u32),
    /// The dword at a place in the data.
    Val(u32),
    /// A register.
    R(AsmRegister32),
    /// The function's argument `n`, from 0 (a function `Prog::func` makes).
    Param(u32),
}

/// What one pass of making a program knows and gathers: the strings, and
/// where the labels were in the last pass.
#[derive(Default)]
struct Pass {
    strings: RefCell<Vec<u8>>,
    known: RefCell<HashMap<String, u32>>,
    labels_then: HashMap<String, u32>,
}

/// A program being made: its assembler, where its data and imports are,
/// and its labels by name.
struct Prog<'p> {
    a: CodeAssembler,
    imports: Vec<(&'static str, &'static [&'static str])>,
    data: u32,
    iat: Vec<Vec<u32>>,
    pass: &'p Pass,
    labels: HashMap<String, CodeLabel>,
}

type R = Result<(), IcedError>;

impl Prog<'_> {
    fn at(&self, offset: u32) -> i32 {
        (self.data + offset) as i32
    }

    fn mem(&self, offset: u32) -> AsmMemoryOperand {
        dword_ptr((self.data + offset) as u64)
    }

    /// The address of `text`, with its zero, in the data.
    fn s(&self, text: &str) -> i32 {
        if let Some(&at) = self.pass.known.borrow().get(text) {
            return self.at(at);
        }
        let mut strings = self.pass.strings.borrow_mut();
        let at = STRINGS + strings.len() as u32;
        strings.extend_from_slice(text.as_bytes());
        strings.push(0);
        self.pass.known.borrow_mut().insert(text.to_string(), at);
        self.at(at)
    }

    fn f(&self, name: &str) -> AsmMemoryOperand {
        for (dll, (_, names)) in self.imports.iter().enumerate() {
            if let Some(i) = names.iter().position(|n| *n == name) {
                return dword_ptr(self.iat[dll][i] as u64);
            }
        }
        panic!("{name} isn't imported");
    }

    /// The label `name`, made the first time.
    fn label(&mut self, name: &str) -> CodeLabel {
        if let Some(&l) = self.labels.get(name) {
            return l;
        }
        let l = self.a.create_label();
        self.labels.insert(name.to_string(), l);
        l
    }

    /// Put the label `name` at the next instruction. The label is kept as
    /// `set_label` leaves it, which `label_ip` needs.
    fn place(&mut self, name: &str) -> R {
        let mut label = self.label(name);
        self.a.set_label(&mut label)?;
        self.labels.insert(name.to_string(), label);
        Ok(())
    }

    /// Where the label `name` is: its place in the last pass, or a
    /// stand-in of the same size in the first.
    fn address(&self, name: &str) -> i32 {
        self.pass
            .labels_then
            .get(name)
            .copied()
            .unwrap_or(BASE + 0x10_0000) as i32
    }

    fn push(&mut self, arg: Arg) -> R {
        match arg {
            Arg::I(v) => self.a.push(v),
            Arg::S(text) => {
                let at = self.s(text);
                self.a.push(at)
            }
            Arg::At(at) => {
                let at = self.at(at);
                self.a.push(at)
            }
            Arg::Val(at) => {
                let m = self.mem(at);
                self.a.push(m)
            }
            Arg::R(r) => self.a.push(r),
            Arg::Param(n) => self.a.push(dword_ptr(ebp + 8 + 4 * n)),
        }
    }

    /// Call the function `name` with `args`, the first one pushed last.
    fn call(&mut self, name: &str, args: &[Arg]) -> R {
        for &arg in args.iter().rev() {
            self.push(arg)?;
        }
        let f = self.f(name);
        self.a.call(f)
    }

    /// Print a line: `format`, for wvsprintfA, with `args`. Keeps every
    /// register.
    fn say(&mut self, format: &str, args: &[Arg]) -> R {
        let mut text = format.to_string();
        text.push_str("\r\n");
        for &arg in args.iter().rev() {
            self.push(arg)?;
        }
        let at = self.s(&text);
        self.a.push(at)?;
        let say = self.label("say");
        self.a.call(say)?;
        self.a.add(esp, 4 * (args.len() as i32 + 1))
    }

    /// The function `say` calls: wvsprintfA into LINE and WriteFile to the
    /// console.
    fn say_function(&mut self) -> R {
        self.place("say")?;
        self.a.push(ebp)?;
        self.a.mov(ebp, esp)?;
        self.a.pushad()?;
        self.a.pushfd()?;
        self.a.lea(eax, ptr(ebp + 12))?;
        self.a.push(eax)?;
        self.a.push(dword_ptr(ebp + 8))?;
        let line = self.at(LINE);
        self.a.push(line)?;
        let f = self.f("wvsprintfA");
        self.a.call(f)?;
        self.call(
            "WriteFile",
            &[
                Arg::Val(OUT),
                Arg::At(LINE),
                Arg::R(eax),
                Arg::At(WRITTEN),
                Arg::I(0),
            ],
        )?;
        self.a.popfd()?;
        self.a.popad()?;
        self.a.pop(ebp)?;
        self.a.ret()
    }

    /// A stdcall function at the label `name` that takes `args` dwords:
    /// `body` runs with EBP at its frame (`Arg::Param`), with EBX, ESI and
    /// EDI kept, and returns EAX.
    fn func(&mut self, name: &str, args: u32, body: impl FnOnce(&mut Self) -> R) -> R {
        self.place(name)?;
        self.a.push(ebp)?;
        self.a.mov(ebp, esp)?;
        self.a.push(ebx)?;
        self.a.push(esi)?;
        self.a.push(edi)?;
        body(self)?;
        self.a.pop(edi)?;
        self.a.pop(esi)?;
        self.a.pop(ebx)?;
        self.a.pop(ebp)?;
        if args == 0 {
            self.a.ret()
        } else {
            self.a.ret_1(4 * args as i32)
        }
    }

    /// Put the address of the label `name` at the data's `offset`.
    fn point(&mut self, offset: u32, name: &str) -> R {
        let to = self.address(name);
        let m = self.mem(offset);
        self.a.mov(m, to)
    }

    /// Print the name of the atom in EAX's low word, as `format`'s one %s.
    fn say_atom(&mut self, format: &str) -> R {
        self.a.movzx(eax, ax)?;
        self.call(
            "GlobalGetAtomNameA",
            &[Arg::R(eax), Arg::At(NAME), Arg::I(0x100)],
        )?;
        self.say(format, &[Arg::At(NAME)])
    }

    /// Print the name of the format in EAX, as `format`'s one %s: a
    /// registered format's name, or its number.
    fn say_format(&mut self, format: &str) -> R {
        let mut registered = self.a.create_label();
        let mut done = self.a.create_label();
        self.a.cmp(eax, 0xC000)?;
        self.a.jae(registered)?;
        self.say(&format.replace("%s", "%d"), &[Arg::R(eax)])?;
        self.a.jmp(done)?;
        self.a.set_label(&mut registered)?;
        self.call(
            "GetClipboardFormatNameA",
            &[Arg::R(eax), Arg::At(NAME2), Arg::I(0x100)],
        )?;
        self.say(format, &[Arg::At(NAME2)])?;
        self.a.set_label(&mut done)?;
        self.a.nop()
    }

    /// Start: the console's handle at OUT, and Native and OwnerLink
    /// registered.
    fn start(&mut self) -> R {
        self.call("GetStdHandle", &[Arg::I(-11)])?;
        let m = self.mem(OUT);
        self.a.mov(m, eax)?;
        for (name, at) in [("Native", NATIVE), ("OwnerLink", OWNER_LINK)] {
            self.call("RegisterClipboardFormatA", &[Arg::S(name)])?;
            let m = self.mem(at);
            self.a.mov(m, eax)?;
        }
        Ok(())
    }

    fn exit(&mut self) -> R {
        self.call("ExitProcess", &[Arg::I(0)])?;
        self.a.int3()
    }
}

/// A program, with OLECLI32's functions if `olecli32`: its code is what
/// `f` makes, run from the start. `f` is run
/// twice, the second time with the labels' places of the first; the data
/// has the same size both times, so the code is where it was.
fn program(olecli32: bool, f: impl Fn(&mut Prog) -> R) -> Vec<u8> {
    let mut imports = IMPORTS.to_vec();
    if olecli32 {
        imports.push(OLECLI32_IMPORTS);
    }
    let mut pass = Pass::default();
    for round in 0..2 {
        let mut b = Builder::exe(BASE);
        let lists: Vec<Vec<Imp>> = imports
            .iter()
            .map(|(_, names)| names.iter().map(|n| Imp::Name(n)).collect())
            .collect();
        let dlls: Vec<(&str, &[Imp])> = imports
            .iter()
            .zip(&lists)
            .map(|((dll, _), list)| (*dll, list.as_slice()))
            .collect();
        let iat = b.imports(&dlls);
        let strings = pass.strings.borrow().clone();
        assert!(strings.len() <= STRINGS_ROOM, "the strings don't fit");
        let mut data = vec![0u8; STRINGS as usize + STRINGS_ROOM];
        data[STRINGS as usize..STRINGS as usize + strings.len()].copy_from_slice(&strings);
        let data_rva = b.section(
            ".data",
            &data,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
        let code_rva = b.next_rva();
        let mut p = Prog {
            a: CodeAssembler::new(32).unwrap(),
            imports: imports.clone(),
            data: BASE + data_rva,
            iat,
            pass: &pass,
            labels: HashMap::new(),
        };
        p.start().unwrap();
        f(&mut p).unwrap();
        p.say_function().unwrap();
        let result =
            p.a.assemble_options(
                (BASE + code_rva) as u64,
                BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
            )
            .unwrap();
        let labels: HashMap<String, u32> = p
            .labels
            .iter()
            .map(|(name, label)| {
                let ip = result
                    .label_ip(label)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                (name.clone(), ip as u32)
            })
            .collect();
        if round == 1 {
            assert_eq!(labels, pass.labels_then, "the passes differ");
            b.section(
                ".text",
                &result.inner.code_buffer,
                pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
            );
            b.entry(code_rva);
            return b.build();
        }
        pass.labels_then = labels;
    }
    unreachable!()
}

/// Runs T.EXE, with S.EXE beside it, until every program has ended: what
/// they printed, one line each.
fn run(test: &str, client: Vec<u8>) -> Vec<String> {
    let base = PathBuf::from("target/test_win32_ole1").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), client).unwrap();
    fs::write(base.join("S.EXE"), server()).unwrap();
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    let mut ended = false;
    for _ in 0..2000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(&mut cpu, &mut NoHook, false) == StopReason::ShellReloaded
            && !cpu.bus.win32.active()
        {
            ended = true;
            break;
        }
    }
    let out = String::from_utf8_lossy(&cpu.host_console.as_ref().unwrap().stdout).to_string();
    assert!(ended, "{test}: the programs didn't end:\n{out}");
    out.lines().map(str::to_string).collect()
}

/// Checks that `got` has the lines of `expected`, in their order.
fn check(got: &[String], expected: &[&str]) {
    assert_eq!(
        got,
        expected,
        "\ngot:\n{}\nexpected:\n{}",
        got.join("\n"),
        expected.join("\n")
    );
}

/// Sets up the registry for RdOle1: its key, and S.EXE as its server.
fn register_class(p: &mut Prog) -> R {
    p.call(
        "RegSetValueA",
        &[
            Arg::I(HKEY_CLASSES_ROOT),
            Arg::S("RdOle1"),
            Arg::I(REG_SZ),
            Arg::S("RdOle1 test object"),
            Arg::I(18),
        ],
    )?;
    p.call(
        "RegSetValueA",
        &[
            Arg::I(HKEY_CLASSES_ROOT),
            Arg::S("RdOle1\\protocol\\StdFileEditing\\server"),
            Arg::I(REG_SZ),
            Arg::S("S.EXE"),
            Arg::I(5),
        ],
    )
}

/// S.EXE, the server of RdOle1.
fn server() -> Vec<u8> {
    program(false, |p| {
        p.call("GetCommandLineA", &[])?;
        p.say("S: command line %s", &[Arg::R(eax)])?;
        // The tables.
        let server_table = [
            "srv_open",
            "srv_create",
            "srv_template",
            "srv_edit",
            "srv_exit",
            "srv_release",
            "srv_execute",
        ];
        for (i, name) in server_table.iter().enumerate() {
            p.point(SERVER_TABLE + 4 * i as u32, name)?;
        }
        let doc_table = [
            "doc_save",
            "doc_close",
            "doc_hostnames",
            "doc_dimensions",
            "doc_getobject",
            "doc_release",
            "doc_colors",
            "doc_execute",
        ];
        for (i, name) in doc_table.iter().enumerate() {
            p.point(DOC_TABLE + 4 * i as u32, name)?;
        }
        let object_table = [
            "obj_protocol",
            "obj_release",
            "obj_show",
            "obj_doverb",
            "obj_getdata",
            "obj_setdata",
            "obj_target",
            "obj_bounds",
            "obj_formats",
            "obj_colors",
        ];
        for (i, name) in object_table.iter().enumerate() {
            p.point(OBJECT_TABLE + 4 * i as u32, name)?;
        }
        for (place, table) in [
            (SERVER, SERVER_TABLE),
            (DOCUMENT, DOC_TABLE),
            (OBJECT, OBJECT_TABLE),
        ] {
            let m = p.mem(place);
            let t = p.at(table);
            p.a.mov(m, t)?;
        }
        p.call(
            "OleRegisterServer",
            &[
                Arg::S("RdOle1"),
                Arg::At(SERVER),
                Arg::At(SERVER_HANDLE),
                Arg::I(BASE as i32),
                Arg::I(0),
            ],
        )?;
        p.say("S: OleRegisterServer %d", &[Arg::R(eax)])?;
        // The message loop. A message of the thread's own is the
        // user's saving and closing.
        let mut top = p.a.create_label();
        let mut end = p.a.create_label();
        let mut dispatch = p.a.create_label();
        p.a.set_label(&mut top)?;
        p.call(
            "GetMessageA",
            &[Arg::At(MSG), Arg::I(0), Arg::I(0), Arg::I(0)],
        )?;
        p.a.test(eax, eax)?;
        p.a.jz(end)?;
        let m = p.mem(MSG_HWND);
        p.a.cmp(m, 0)?;
        p.a.jne(dispatch)?;
        let m = p.mem(MSG_MESSAGE);
        p.a.cmp(m, WM_USER)?;
        p.a.jne(dispatch)?;
        save_and_close(p)?;
        p.a.jmp(top)?;
        p.a.set_label(&mut dispatch)?;
        p.call("DispatchMessageA", &[Arg::At(MSG)])?;
        p.a.jmp(top)?;
        p.a.set_label(&mut end)?;
        p.say("S: end", &[])?;
        p.exit()?;
        server_functions(p)
    })
}

/// The server's user saves and closes the document.
fn save_and_close(p: &mut Prog) -> R {
    client_callback(p, OLE_CHANGED)?;
    p.say("S: client CallBack OLE_CHANGED gave %d", &[Arg::R(eax)])?;
    p.call("OleSavedServerDoc", &[Arg::Val(DOC_HANDLE)])?;
    p.say("S: OleSavedServerDoc %d", &[Arg::R(eax)])?;
    client_callback(p, OLE_CLOSED)?;
    p.say("S: client CallBack OLE_CLOSED gave %d", &[Arg::R(eax)])?;
    p.call("OleRevokeServerDoc", &[Arg::Val(DOC_HANDLE)])?;
    p.say("S: OleRevokeServerDoc %d", &[Arg::R(eax)])
}

/// Calls the CallBack of the OLECLIENT that GetObject gave, with `code`
/// and the object.
fn client_callback(p: &mut Prog, code: i32) -> R {
    let object = p.at(OBJECT);
    p.a.push(object)?;
    p.a.push(code)?;
    let m = p.mem(SERVER_CLIENT);
    p.a.mov(eax, m)?;
    p.a.push(eax)?;
    p.a.mov(eax, dword_ptr(eax))?;
    p.a.call(dword_ptr(eax))
}

/// The server's callbacks.
fn server_functions(p: &mut Prog) -> R {
    p.func("srv_open", 4, |p| {
        p.say("S: server Open", &[])?;
        p.a.mov(eax, 19)
    })?;
    // Create(server, handle, class, document, out).
    p.func("srv_create", 5, |p| {
        p.say("S: server Create %s %s", &[Arg::Param(2), Arg::Param(3)])?;
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        let m = p.mem(DOC_HANDLE);
        p.a.mov(m, eax)?;
        p.a.mov(eax, dword_ptr(ebp + 24))?;
        let doc = p.at(DOCUMENT);
        p.a.mov(dword_ptr(eax), doc)?;
        p.a.xor(eax, eax)
    })?;
    p.func("srv_template", 6, |p| {
        p.say("S: server CreateFromTemplate", &[])?;
        p.a.mov(eax, 19)
    })?;
    // Edit(server, handle, class, document, out).
    p.func("srv_edit", 5, |p| {
        p.say("S: server Edit %s %s", &[Arg::Param(2), Arg::Param(3)])?;
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        let m = p.mem(DOC_HANDLE);
        p.a.mov(m, eax)?;
        p.a.mov(eax, dword_ptr(ebp + 24))?;
        let doc = p.at(DOCUMENT);
        p.a.mov(dword_ptr(eax), doc)?;
        p.a.xor(eax, eax)
    })?;
    p.func("srv_exit", 1, |p| {
        p.say("S: server Exit", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("srv_release", 1, |p| {
        p.say("S: server Release", &[])?;
        p.call("PostQuitMessage", &[Arg::I(0)])?;
        p.a.xor(eax, eax)
    })?;
    p.func("srv_execute", 2, |p| {
        p.say("S: server Execute", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_save", 1, |p| {
        p.say("S: document Save", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_close", 1, |p| {
        p.say("S: document Close", &[])?;
        p.call("OleRevokeServerDoc", &[Arg::Val(DOC_HANDLE)])?;
        p.say("S: OleRevokeServerDoc %d", &[Arg::R(eax)])?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_hostnames", 3, |p| {
        p.say(
            "S: document SetHostNames %s %s",
            &[Arg::Param(1), Arg::Param(2)],
        )?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_dimensions", 2, |p| {
        p.say("S: document SetDocDimensions", &[])?;
        p.a.xor(eax, eax)
    })?;
    // GetObject(document, item, out, client).
    p.func("doc_getobject", 4, |p| {
        p.say("S: document GetObject \"%s\"", &[Arg::Param(1)])?;
        p.a.mov(eax, dword_ptr(ebp + 20))?;
        let m = p.mem(SERVER_CLIENT);
        p.a.mov(m, eax)?;
        p.a.mov(eax, dword_ptr(ebp + 16))?;
        let object = p.at(OBJECT);
        p.a.mov(dword_ptr(eax), object)?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_release", 1, |p| {
        p.say("S: document Release", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_colors", 2, |p| {
        p.say("S: document SetColorScheme", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("doc_execute", 2, |p| {
        p.say("S: document Execute", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("obj_protocol", 2, |p| {
        p.say("S: object QueryProtocol %s", &[Arg::Param(1)])?;
        let object = p.at(OBJECT);
        p.a.mov(eax, object)
    })?;
    p.func("obj_release", 1, |p| {
        p.say("S: object Release", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("obj_show", 2, |p| {
        p.say("S: object Show %d", &[Arg::Param(1)])?;
        p.a.xor(eax, eax)
    })?;
    // DoVerb(object, verb, show, focus): the user saves and closes once
    // the call has returned.
    p.func("obj_doverb", 4, |p| {
        p.say(
            "S: object DoVerb %d %d %d",
            &[Arg::Param(1), Arg::Param(2), Arg::Param(3)],
        )?;
        p.call("GetCurrentThreadId", &[])?;
        p.call(
            "PostThreadMessageA",
            &[Arg::R(eax), Arg::I(WM_USER), Arg::I(0), Arg::I(0)],
        )?;
        p.a.xor(eax, eax)
    })?;
    // GetData(object, format, out): Native, a block with "native data";
    // CF_METAFILEPICT, the metafile's METAFILEPICT.
    p.func("obj_getdata", 3, |p| {
        let mut picture = p.a.create_label();
        let mut done = p.a.create_label();
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        p.say_format("S: object GetData %s")?;
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        p.a.cmp(eax, CF_METAFILEPICT)?;
        p.a.je(picture)?;
        p.call("GlobalAlloc", &[Arg::I(GMEM_MOVEABLE_DDESHARE), Arg::I(16)])?;
        p.a.mov(ebx, eax)?;
        p.call("GlobalLock", &[Arg::R(ebx)])?;
        p.call("lstrcpyA", &[Arg::R(eax), Arg::S("native data")])?;
        p.call("GlobalUnlock", &[Arg::R(ebx)])?;
        p.a.jmp(done)?;
        p.a.set_label(&mut picture)?;
        p.call(
            "SetMetaFileBitsEx",
            &[Arg::I(METAFILE.len() as i32), Arg::S(metafile_text())],
        )?;
        p.a.mov(esi, eax)?;
        p.call("GlobalAlloc", &[Arg::I(GMEM_MOVEABLE_DDESHARE), Arg::I(16)])?;
        p.a.mov(ebx, eax)?;
        p.call("GlobalLock", &[Arg::R(ebx)])?;
        p.a.mov(dword_ptr(eax), 8)?;
        p.a.mov(dword_ptr(eax + 4), 1000)?;
        p.a.mov(dword_ptr(eax + 8), 1000)?;
        p.a.mov(dword_ptr(eax + 12), esi)?;
        p.call("GlobalUnlock", &[Arg::R(ebx)])?;
        p.a.set_label(&mut done)?;
        p.a.mov(eax, dword_ptr(ebp + 16))?;
        p.a.mov(dword_ptr(eax), ebx)?;
        p.a.xor(eax, eax)
    })?;
    // SetData(object, format, block): prints the block's text.
    p.func("obj_setdata", 3, |p| {
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        p.say_format("S: object SetData %s")?;
        p.call("GlobalLock", &[Arg::Param(2)])?;
        p.say("S:   data \"%s\"", &[Arg::R(eax)])?;
        p.call("GlobalUnlock", &[Arg::Param(2)])?;
        p.a.xor(eax, eax)
    })?;
    p.func("obj_target", 2, |p| {
        p.say("S: object SetTargetDevice", &[])?;
        p.a.xor(eax, eax)
    })?;
    p.func("obj_bounds", 2, |p| {
        p.say("S: object SetBounds", &[])?;
        p.a.xor(eax, eax)
    })?;
    // EnumFormats(object, format): Native, OwnerLink, CF_METAFILEPICT.
    p.func("obj_formats", 2, |p| {
        let mut after_native = p.a.create_label();
        let mut after_owner = p.a.create_label();
        let mut done = p.a.create_label();
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        p.say_format("S: object EnumFormats %s")?;
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        let m = p.mem(NATIVE);
        p.a.cmp(eax, m)?;
        p.a.je(after_native)?;
        let m = p.mem(OWNER_LINK);
        p.a.cmp(eax, m)?;
        p.a.je(after_owner)?;
        p.a.test(eax, eax)?;
        p.a.mov(eax, 0)?;
        p.a.jnz(done)?;
        let m = p.mem(NATIVE);
        p.a.mov(eax, m)?;
        p.a.jmp(done)?;
        p.a.set_label(&mut after_native)?;
        let m = p.mem(OWNER_LINK);
        p.a.mov(eax, m)?;
        p.a.jmp(done)?;
        p.a.set_label(&mut after_owner)?;
        p.a.mov(eax, CF_METAFILEPICT)?;
        p.a.set_label(&mut done)?;
        Ok(())
    })?;
    p.func("obj_colors", 2, |p| {
        p.say("S: object SetColorScheme", &[])?;
        p.a.xor(eax, eax)
    })
}

/// The metafile's bytes as a string for `Prog::s`, which copies them as
/// they are: the zeros in them end nothing there.
fn metafile_text() -> &'static str {
    std::str::from_utf8(METAFILE).unwrap()
}

/// The lines of the program whose prefix is `who` ("S:" or "T:"), in their
/// order: each program's own order is what the tests check, as the two
/// programs' lines interleave as the scheduler runs them.
fn lines_of(all: &[String], who: &str) -> Vec<String> {
    all.iter().filter(|l| l.starts_with(who)).cloned().collect()
}

/// Registers the class RdClient, whose procedure keeps the first sent ACK's
/// wParam at PEER and the next one's at DOC_PEER, with its lParam at
/// ACK_LPARAM, and makes its window, kept at WINDOW.
fn client_window(p: &mut Prog) -> R {
    p.point(WNDCLASS + 4, "client_proc")?;
    let m = p.mem(WNDCLASS + 16);
    p.a.mov(m, BASE as i32)?;
    let name = p.s("RdClient");
    let m = p.mem(WNDCLASS + 36);
    p.a.mov(m, name)?;
    p.call("RegisterClassA", &[Arg::At(WNDCLASS)])?;
    let mut args = [Arg::I(0); 12];
    args[1] = Arg::S("RdClient");
    args[2] = Arg::S("");
    args[10] = Arg::I(BASE as i32);
    p.call("CreateWindowExA", &args)?;
    let m = p.mem(WINDOW);
    p.a.mov(m, eax)
}

/// The procedure of RdClient's window.
fn client_proc(p: &mut Prog) -> R {
    p.func("client_proc", 4, |p| {
        let mut other = p.a.create_label();
        let mut doc = p.a.create_label();
        let mut done = p.a.create_label();
        p.a.cmp(dword_ptr(ebp + 12), WM_DDE_ACK)?;
        p.a.jne(other)?;
        p.a.mov(eax, dword_ptr(ebp + 16))?;
        let m = p.mem(PEER);
        p.a.cmp(m, 0)?;
        p.a.jne(doc)?;
        let m = p.mem(PEER);
        p.a.mov(m, eax)?;
        p.a.jmp(done)?;
        p.a.set_label(&mut doc)?;
        let m = p.mem(DOC_PEER);
        p.a.mov(m, eax)?;
        p.a.set_label(&mut done)?;
        p.a.mov(eax, dword_ptr(ebp + 20))?;
        let m = p.mem(ACK_LPARAM);
        p.a.mov(m, eax)?;
        p.a.xor(eax, eax)?;
        let mut out = p.a.create_label();
        p.a.jmp(out)?;
        p.a.set_label(&mut other)?;
        p.call(
            "DefWindowProcA",
            &[Arg::Param(0), Arg::Param(1), Arg::Param(2), Arg::Param(3)],
        )?;
        p.a.set_label(&mut out)?;
        Ok(())
    })
}

/// Broadcasts WM_DDE_INITIATE for RdOle1 and `topic` until a window
/// answers (every 50 ms, at most 200 times: the server may not have
/// registered yet), and prints who answered (the window at `peer`) and
/// with which atoms.
fn initiate(p: &mut Prog, topic: &str, peer: u32, what: &str) -> R {
    let mut again = p.a.create_label();
    let mut answered = p.a.create_label();
    p.a.mov(edi, 200)?;
    p.a.set_label(&mut again)?;
    p.call("GlobalAddAtomA", &[Arg::S("RdOle1")])?;
    p.a.movzx(esi, ax)?;
    p.call("GlobalAddAtomA", &[Arg::S(topic)])?;
    p.a.movzx(eax, ax)?;
    p.a.shl(eax, 16)?;
    p.a.or(eax, esi)?;
    p.call(
        "SendMessageA",
        &[
            Arg::I(HWND_BROADCAST),
            Arg::I(WM_DDE_INITIATE),
            Arg::Val(WINDOW),
            Arg::R(eax),
        ],
    )?;
    let m = p.mem(peer);
    p.a.cmp(m, 0)?;
    p.a.jne(answered)?;
    p.call("Sleep", &[Arg::I(50)])?;
    p.a.dec(edi)?;
    p.a.jnz(again)?;
    p.a.set_label(&mut answered)?;
    p.call(
        "GetClassNameA",
        &[Arg::Val(peer), Arg::At(NAME2), Arg::I(64)],
    )?;
    p.say(&format!("T: {what} answered by %s"), &[Arg::At(NAME2)])?;
    let m = p.mem(ACK_LPARAM);
    p.a.mov(eax, m)?;
    p.say_atom("T:   application %s")?;
    let m = p.mem(ACK_LPARAM);
    p.a.mov(eax, m)?;
    p.a.shr(eax, 16)?;
    p.say_atom("T:   topic %s")
}

/// Waits for a message `msg` and takes it, at MSG, leaving the others.
fn take(p: &mut Prog, msg: i32) -> R {
    p.call(
        "GetMessageA",
        &[Arg::At(MSG), Arg::I(0), Arg::I(msg), Arg::I(msg)],
    )
}

/// Takes an ACK and unpacks it to LOW and HIGH.
fn take_ack(p: &mut Prog) -> R {
    take(p, WM_DDE_ACK)?;
    p.call(
        "UnpackDDElParam",
        &[
            Arg::I(WM_DDE_ACK),
            Arg::Val(MSG_LPARAM),
            Arg::At(LOW),
            Arg::At(HIGH),
        ],
    )?;
    p.call("FreeDDElParam", &[Arg::I(WM_DDE_ACK), Arg::Val(MSG_LPARAM)])
}

/// A block of `bytes`, GMEM_MOVEABLE and GMEM_DDESHARE, kept at BLOCK.
fn make_block(p: &mut Prog, bytes: &[u8]) -> R {
    p.call(
        "GlobalAlloc",
        &[Arg::I(GMEM_MOVEABLE_DDESHARE), Arg::I(bytes.len() as i32)],
    )?;
    let m = p.mem(BLOCK);
    p.a.mov(m, eax)?;
    p.call("GlobalLock", &[Arg::Val(BLOCK)])?;
    for (i, &byte) in bytes.iter().enumerate() {
        p.a.mov(byte_ptr(eax + i as i32), byte as u32)?;
    }
    p.call("GlobalUnlock", &[Arg::Val(BLOCK)])
}

/// Posts the commands `text` to the window at `peer` and prints the ACK's
/// status and whether it gave the commands' block back.
fn execute(p: &mut Prog, peer: u32, text: &str) -> R {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    make_block(p, &bytes)?;
    p.call(
        "PostMessageA",
        &[
            Arg::Val(peer),
            Arg::I(WM_DDE_EXECUTE),
            Arg::Val(WINDOW),
            Arg::Val(BLOCK),
        ],
    )?;
    take_ack(p)?;
    let m = p.mem(HIGH);
    p.a.mov(eax, m)?;
    let m = p.mem(BLOCK);
    p.a.cmp(eax, m)?;
    p.a.sete(al)?;
    p.a.movzx(eax, al)?;
    p.say("T: ACK %04X, commands %d", &[Arg::Val(LOW), Arg::R(eax)])?;
    p.call("GlobalFree", &[Arg::Val(BLOCK)])
}

/// Posts WM_DDE_ADVISE for `item` in Native, with fAckReq, to the
/// document, and prints the ACK's status and item.
fn advise(p: &mut Prog, item: &str) -> R {
    make_block(p, &[0, 0x80, 0, 0])?;
    p.call("GlobalLock", &[Arg::Val(BLOCK)])?;
    let m = p.mem(NATIVE);
    p.a.mov(ecx, m)?;
    p.a.mov(word_ptr(eax + 2), cx)?;
    p.call("GlobalUnlock", &[Arg::Val(BLOCK)])?;
    p.call("GlobalAddAtomA", &[Arg::S(item)])?;
    p.a.movzx(eax, ax)?;
    p.call(
        "PackDDElParam",
        &[Arg::I(WM_DDE_ADVISE), Arg::Val(BLOCK), Arg::R(eax)],
    )?;
    p.call(
        "PostMessageA",
        &[
            Arg::Val(DOC_PEER),
            Arg::I(WM_DDE_ADVISE),
            Arg::Val(WINDOW),
            Arg::R(eax),
        ],
    )?;
    take_ack(p)?;
    let m = p.mem(HIGH);
    p.a.mov(eax, m)?;
    p.a.movzx(eax, ax)?;
    p.call(
        "GlobalGetAtomNameA",
        &[Arg::R(eax), Arg::At(NAME), Arg::I(0x100)],
    )?;
    p.say("T: ACK %04X, item %s", &[Arg::Val(LOW), Arg::At(NAME)])
}

/// Takes a WM_DDE_DATA and prints its item, flags, format and text, then
/// frees it as its fRelease says.
fn take_data(p: &mut Prog) -> R {
    take(p, WM_DDE_DATA)?;
    p.call(
        "UnpackDDElParam",
        &[
            Arg::I(WM_DDE_DATA),
            Arg::Val(MSG_LPARAM),
            Arg::At(LOW),
            Arg::At(HIGH),
        ],
    )?;
    p.call(
        "FreeDDElParam",
        &[Arg::I(WM_DDE_DATA), Arg::Val(MSG_LPARAM)],
    )?;
    let m = p.mem(HIGH);
    p.a.mov(eax, m)?;
    p.a.movzx(eax, ax)?;
    p.call(
        "GlobalGetAtomNameA",
        &[Arg::R(eax), Arg::At(NAME), Arg::I(0x100)],
    )?;
    p.call("GlobalLock", &[Arg::Val(LOW)])?;
    p.a.mov(esi, eax)?;
    p.a.movzx(eax, word_ptr(esi))?;
    p.say("T: DATA %s, flags %04X", &[Arg::At(NAME), Arg::R(eax)])?;
    p.a.movzx(eax, word_ptr(esi + 2))?;
    p.say_format("T:   format %s")?;
    p.a.lea(eax, ptr(esi + 4))?;
    p.say("T:   \"%s\"", &[Arg::R(eax)])?;
    p.call("GlobalUnlock", &[Arg::Val(LOW)])?;
    p.call("GlobalFree", &[Arg::Val(LOW)])?;
    Ok(())
}

/// Takes a WM_DDE_TERMINATE and prints whether it came from the window at
/// `peer`, then answers it.
fn take_terminate(p: &mut Prog, peer: u32, what: &str) -> R {
    take(p, WM_DDE_TERMINATE)?;
    let m = p.mem(MSG_WPARAM);
    p.a.mov(eax, m)?;
    let m = p.mem(peer);
    p.a.cmp(eax, m)?;
    p.a.sete(al)?;
    p.a.movzx(eax, al)?;
    p.say(&format!("T: TERMINATE from the {what} %d"), &[Arg::R(eax)])
}

fn post_terminate(p: &mut Prog, peer: u32) -> R {
    p.call(
        "PostMessageA",
        &[
            Arg::Val(peer),
            Arg::I(WM_DDE_TERMINATE),
            Arg::Val(WINDOW),
            Arg::I(0),
        ],
    )
}

/// A client that speaks raw DDE to S.EXE through OLESVR32, as OLECLI32
/// does: it starts the server, opens the server's conversation and makes
/// a document, opens the document's, advises on /Save and /Close, shows
/// the object and runs its verb, then reads the data the server sends as
/// its user saves and closes, and ends both conversations.
fn raw_client() -> Vec<u8> {
    program(false, |p| {
        register_class(p)?;
        client_window(p)?;
        p.call("WinExec", &[Arg::S("S.EXE -Embedding"), Arg::I(1)])?;
        p.say("T: WinExec %d", &[Arg::R(eax)])?;
        initiate(p, "OLEsystem", PEER, "system topic")?;
        execute(p, PEER, "[StdNewDocument(\"RdOle1\",\"doc1\")]")?;
        initiate(p, "doc1", DOC_PEER, "document topic")?;
        advise(p, "/Save")?;
        advise(p, "/Close")?;
        execute(p, DOC_PEER, "[StdShowItem(\"\")]")?;
        execute(p, DOC_PEER, "[StdDoVerbItem(\"\",0,TRUE,FALSE)]")?;
        take_data(p)?;
        take_data(p)?;
        take_terminate(p, DOC_PEER, "document")?;
        post_terminate(p, DOC_PEER)?;
        post_terminate(p, PEER)?;
        take_terminate(p, PEER, "server")?;
        p.exit()?;
        client_proc(p)
    })
}

/// S.EXE's lines when a client makes a document of RdOle1, advises on
/// /Save and /Close in Native, shows the object and runs its verb 0, and
/// the server's user saves and closes it, as Windows 98 SE's OLESVR32
/// calls the server. `line` is the command line the client started it
/// with, `document` the document's name, and `formats` the EnumFormats
/// calls of each ADVISE after the first (each walks from 0 to its format).
fn server_lines(line: &str, document: &str, advises: &[&[&str]], data: &[&str]) -> Vec<String> {
    let mut lines = vec![
        format!("S: command line {line}"),
        "S: OleRegisterServer 0".to_string(),
        format!("S: server Create RdOle1 {document}"),
        "S: document GetObject \"\"".to_string(),
    ];
    for walk in advises {
        for format in *walk {
            lines.push(format!("S: object EnumFormats {format}"));
        }
    }
    lines.push("S: object Show 1".to_string());
    lines.push("S: object DoVerb 0 1 1".to_string());
    lines.push("S: client CallBack OLE_CHANGED gave 0".to_string());
    for format in data {
        lines.push(format!("S: object GetData {format}"));
    }
    lines.push("S: OleSavedServerDoc 0".to_string());
    for format in data {
        lines.push(format!("S: object GetData {format}"));
    }
    lines.extend(
        [
            "S: client CallBack OLE_CLOSED gave 0",
            "S: object Release",
            "S: OleRevokeServerDoc 1",
            "S: document Release",
            "S: server Release",
            "S: end",
        ]
        .map(str::to_string),
    );
    lines
}

/// A client speaking raw DDE makes, shows and runs an object of S.EXE
/// through OLESVR32, and gets its data as the server's user saves and
/// closes the document. OLESVR32 answers the system topic and the
/// document's topic from windows of the classes SrvrWndClass and
/// DocWndClass with the client's atoms, ACKs each EXECUTE with 8000h and
/// the commands' block, calls the server's Create for StdNewDocument,
/// GetObject on the first ADVISE and EnumFormats until the advised format
/// on each, sends the advised data with fRelease (2000h) on
/// OleSavedServerDoc and on the OLECLIENT's OLE_CLOSED, revokes the
/// document with a TERMINATE and gives OLE_WAIT_FOR_RELEASE, and calls
/// the document's Release once the client answers it and the server's
/// once the client ends the system topic's conversation.
#[test]
fn a_raw_dde_client_reaches_an_ole1_server() {
    let all = run("raw", raw_client());
    check(
        &lines_of(&all, "T:"),
        &[
            "T: WinExec 33",
            "T: system topic answered by SrvrWndClass",
            "T:   application RdOle1",
            "T:   topic OLEsystem",
            "T: ACK 8000, commands 1",
            "T: document topic answered by DocWndClass",
            "T:   application RdOle1",
            "T:   topic doc1",
            "T: ACK 8000, item /Save",
            "T: ACK 8000, item /Close",
            "T: ACK 8000, commands 1",
            "T: ACK 8000, commands 1",
            "T: DATA /Save, flags 2000",
            "T:   format Native",
            "T:   \"native data\"",
            "T: DATA /Close, flags 2000",
            "T:   format Native",
            "T:   \"native data\"",
            "T: TERMINATE from the document 1",
            "T: TERMINATE from the server 1",
        ],
    );
    let expected = server_lines("S.EXE -Embedding", "doc1", &[&["0"], &["0"]], &["Native"]);
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    check(&lines_of(&all, "S:"), &expected);
}

/// The OLECLIENT's CallBack: counts the code at SEEN and prints it.
fn client_callback_function(p: &mut Prog) -> R {
    p.func("cli_callback", 3, |p| {
        p.a.mov(eax, dword_ptr(ebp + 12))?;
        p.a.and(eax, 7)?;
        let seen = p.at(SEEN);
        p.a.inc(dword_ptr(eax * 4 + seen))?;
        p.say("T: CallBack %d", &[Arg::Param(1)])?;
        p.a.mov(eax, 1)
    })
}

/// The stream's Get and Put: they read and write STREAM_BYTES, from the
/// places at STREAM_GET and STREAM_PUT.
fn stream_functions(p: &mut Prog) -> R {
    for (name, place, to_stream) in [
        ("stm_get", STREAM_GET, false),
        ("stm_put", STREAM_PUT, true),
    ] {
        p.func(name, 3, |p| {
            let mut fits = p.a.create_label();
            let m = p.mem(place);
            p.a.mov(eax, m)?;
            p.a.mov(ecx, dword_ptr(ebp + 16))?;
            p.a.lea(edx, ptr(eax + ecx))?;
            p.a.cmp(edx, STREAM_SIZE as i32)?;
            p.a.jbe(fits)?;
            p.a.xor(ecx, ecx)?;
            p.a.set_label(&mut fits)?;
            let bytes = p.at(STREAM_BYTES);
            if to_stream {
                p.a.mov(esi, dword_ptr(ebp + 12))?;
                p.a.lea(edi, ptr(eax + bytes))?;
            } else {
                p.a.lea(esi, ptr(eax + bytes))?;
                p.a.mov(edi, dword_ptr(ebp + 12))?;
            }
            let m = p.mem(place);
            p.a.add(m, ecx)?;
            p.a.mov(eax, ecx)?;
            p.a.cld()?;
            p.a.rep().movsb()
        })?;
    }
    Ok(())
}

/// Takes and dispatches messages until the client's CallBack has had
/// `code` `count` times.
fn pump_until(p: &mut Prog, code: i32, count: i32) -> R {
    let mut top = p.a.create_label();
    let mut done = p.a.create_label();
    p.a.set_label(&mut top)?;
    let m = p.mem(SEEN + 4 * code as u32);
    p.a.cmp(m, count)?;
    p.a.jae(done)?;
    p.call(
        "GetMessageA",
        &[Arg::At(MSG), Arg::I(0), Arg::I(0), Arg::I(0)],
    )?;
    p.call("DispatchMessageA", &[Arg::At(MSG)])?;
    p.a.jmp(top)?;
    p.a.set_label(&mut done)?;
    p.a.nop()
}

/// Takes and dispatches messages until OleQueryOpen of the object gives
/// OLE_ERROR_NOT_OPEN (34): its conversations have ended.
fn pump_until_closed(p: &mut Prog) -> R {
    let mut top = p.a.create_label();
    let mut done = p.a.create_label();
    p.a.set_label(&mut top)?;
    p.call("OleQueryOpen", &[Arg::Val(CLIENT_OBJECT)])?;
    p.a.cmp(eax, 34)?;
    p.a.je(done)?;
    p.call(
        "GetMessageA",
        &[Arg::At(MSG), Arg::I(0), Arg::I(0), Arg::I(0)],
    )?;
    p.call("DispatchMessageA", &[Arg::At(MSG)])?;
    p.a.jmp(top)?;
    p.a.set_label(&mut done)?;
    p.a.nop()
}

fn say_release(p: &mut Prog) -> R {
    p.call("OleQueryReleaseError", &[Arg::Val(CLIENT_OBJECT)])?;
    p.a.push(eax)?;
    p.call("OleQueryReleaseMethod", &[Arg::Val(CLIENT_OBJECT)])?;
    p.a.push(eax)?;
    p.call("OleQueryReleaseStatus", &[Arg::Val(CLIENT_OBJECT)])?;
    p.a.pop(ecx)?;
    p.a.pop(edx)?;
    p.say(
        "T: release %d %d %d",
        &[Arg::R(eax), Arg::R(ecx), Arg::R(edx)],
    )
}

/// Prints OleQueryType's result and type, OleQueryOpen's, and the native
/// data OleGetData gives.
fn say_object(p: &mut Prog) -> R {
    p.call("OleQueryType", &[Arg::Val(CLIENT_OBJECT), Arg::At(OUTPUT2)])?;
    p.say("T: OleQueryType %d %d", &[Arg::R(eax), Arg::Val(OUTPUT2)])?;
    p.call("OleQueryOpen", &[Arg::Val(CLIENT_OBJECT)])?;
    p.say("T: OleQueryOpen %d", &[Arg::R(eax)])?;
    p.call(
        "OleGetData",
        &[Arg::Val(CLIENT_OBJECT), Arg::Val(NATIVE), Arg::At(OUTPUT)],
    )?;
    p.a.mov(esi, eax)?;
    p.call("GlobalLock", &[Arg::Val(OUTPUT)])?;
    p.say("T: OleGetData %d \"%s\"", &[Arg::R(esi), Arg::R(eax)])?;
    p.call("GlobalUnlock", &[Arg::Val(OUTPUT)])
}

/// A client of OLECLI32: it makes an object of RdOle1 with OleCreate,
/// activates it, gets the data its server sends as the user saves and
/// closes it, saves it to a stream, releases it, loads it back and
/// releases it again.
fn ole_client() -> Vec<u8> {
    program(true, |p| {
        register_class(p)?;
        p.point(CLIENT_TABLE, "cli_callback")?;
        p.point(STREAM_TABLE, "stm_get")?;
        p.point(STREAM_TABLE + 4, "stm_put")?;
        for (place, table) in [(CLIENT, CLIENT_TABLE), (STREAM, STREAM_TABLE)] {
            let m = p.mem(place);
            let t = p.at(table);
            p.a.mov(m, t)?;
        }
        p.call(
            "OleRegisterClientDoc",
            &[
                Arg::S("RdCliDoc"),
                Arg::S("C:\\CLIENT.DOC"),
                Arg::I(0),
                Arg::At(CLIENT_DOC),
            ],
        )?;
        p.say("T: OleRegisterClientDoc %d", &[Arg::R(eax)])?;
        p.call(
            "OleCreate",
            &[
                Arg::S("StdFileEditing"),
                Arg::At(CLIENT),
                Arg::S("RdOle1"),
                Arg::Val(CLIENT_DOC),
                Arg::S("obj1"),
                Arg::At(CLIENT_OBJECT),
                Arg::I(1),
                Arg::I(0),
            ],
        )?;
        p.say("T: OleCreate %d", &[Arg::R(eax)])?;
        pump_until(p, OLE_RELEASE, 1)?;
        say_release(p)?;
        p.call(
            "OleActivate",
            &[
                Arg::Val(CLIENT_OBJECT),
                Arg::I(0),
                Arg::I(1),
                Arg::I(1),
                Arg::I(0),
                Arg::I(0),
            ],
        )?;
        p.say("T: OleActivate %d", &[Arg::R(eax)])?;
        pump_until(p, OLE_RELEASE, 2)?;
        say_release(p)?;
        pump_until(p, OLE_CLOSED, 1)?;
        pump_until_closed(p)?;
        say_object(p)?;
        p.call(
            "OleSaveToStream",
            &[Arg::Val(CLIENT_OBJECT), Arg::At(STREAM)],
        )?;
        p.say("T: OleSaveToStream %d", &[Arg::R(eax)])?;
        p.say(
            "T: stream %08X %08X %d %s",
            &[
                Arg::Val(STREAM_BYTES),
                Arg::Val(STREAM_BYTES + 4),
                Arg::Val(STREAM_BYTES + 8),
                Arg::At(STREAM_BYTES + 12),
            ],
        )?;
        p.call("OleRelease", &[Arg::Val(CLIENT_OBJECT)])?;
        p.say("T: OleRelease %d", &[Arg::R(eax)])?;
        p.call(
            "OleLoadFromStream",
            &[
                Arg::At(STREAM),
                Arg::S("StdFileEditing"),
                Arg::At(CLIENT),
                Arg::Val(CLIENT_DOC),
                Arg::S("obj2"),
                Arg::At(CLIENT_OBJECT),
            ],
        )?;
        p.say("T: OleLoadFromStream %d", &[Arg::R(eax)])?;
        say_object(p)?;
        p.call("OleRelease", &[Arg::Val(CLIENT_OBJECT)])?;
        p.say("T: OleRelease %d", &[Arg::R(eax)])?;
        p.call("OleRevokeClientDoc", &[Arg::Val(CLIENT_DOC)])?;
        p.say("T: OleRevokeClientDoc %d", &[Arg::R(eax)])?;
        p.exit()?;
        client_callback_function(p)?;
        stream_functions(p)
    })
}

/// OLECLI32 makes an object of S.EXE's class with OleCreate, activates
/// it, and follows its server's saving and closing, as Windows 98 SE's
/// OLECLI32 does with its OLESVR32. OleCreate starts the server with
/// "-Embedding " when no server answers the system topic, names the
/// document "<client class>%<client document's file name>%<object>#001",
/// advises on /Save and /Close in Native and CF_METAFILEPICT, shows the
/// object, and gives OLE_WAIT_FOR_RELEASE, with the CallBack's
/// OLE_RELEASE at the end. OleActivate runs verb 0. The server's /Save
/// data gives OLE_SAVED, its /Close data OLE_CHANGED and OLE_CLOSED. The
/// release method is OLE_CREATE (16) after OleCreate and OLE_RUN (5)
/// after OleActivate. The object keeps its native data, and saves to a
/// stream that starts with version 0501h, format 2 (embedded) and the
/// class; loaded back, it has the same data and no conversation.
#[test]
fn olecli32_reaches_an_ole1_server() {
    let all = run("olecli32", ole_client());
    check(
        &lines_of(&all, "T:"),
        &[
            "T: OleRegisterClientDoc 0",
            "T: OleCreate 1",
            "T: CallBack 5",
            "T: release 0 16 0",
            "T: OleActivate 1",
            "T: CallBack 5",
            "T: release 0 5 0",
            "T: CallBack 1",
            "T: CallBack 0",
            "T: CallBack 2",
            "T: OleQueryType 0 2",
            "T: OleQueryOpen 34",
            "T: OleGetData 0 \"native data\"",
            "T: OleSaveToStream 0",
            "T: stream 00000501 00000002 7 RdOle1",
            "T: OleRelease 0",
            "T: OleLoadFromStream 0",
            "T: OleQueryType 0 2",
            "T: OleQueryOpen 34",
            "T: OleGetData 0 \"native data\"",
            "T: OleRelease 0",
            "T: OleRevokeClientDoc 0",
        ],
    );
    let expected = server_lines(
        "S.EXE -Embedding ",
        "RdCliDoc%CLIENT.DOC%obj1#001",
        &[
            &["0"],
            &["0", "Native", "OwnerLink"],
            &["0"],
            &["0", "Native", "OwnerLink"],
        ],
        &["Native", "3"],
    );
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    check(&lines_of(&all, "S:"), &expected);
}
