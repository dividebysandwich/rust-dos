//! COM between processes, as InstallShield 6's setup uses it: a class the
//! registry names a local server for, started with "-Embedding" when a
//! client asks for it, whose class object and objects the client calls
//! through proxies; an object of one thread's apartment that another thread
//! calls through a proxy; CoTreatAsClass writing the registry's TreatAs
//! key; the SAFEARRAY functions its engine imports; a docfile written and
//! read back; and a class's active object in the Running Object Table, as
//! Tiberian Sun registers it. Each runs on the interpreter and on the
//! dynamic recompiler. The programs are PE files made with rust-dos-pe's
//! builder, their code assembled with iced.

use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;
const CORES: [CoreMode; 2] = [CoreMode::Normal, CoreMode::Dynamic];

const HKEY_CLASSES_ROOT: i32 = 0x8000_0000_u32 as i32;
const REG_SZ: i32 = 1;
const CLSCTX_LOCAL_SERVER: i32 = 4;
const REGCLS_MULTIPLEUSE: i32 = 1;
const REGDB_E_CLASSNOTREG: i32 = 0x8004_0154_u32 as i32;
const E_NOTIMPL: i32 = 0x8000_4001_u32 as i32;

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    /// The address of byte `offset` of the data.
    fn at(&self, offset: u32) -> i32 {
        (self.data + offset) as i32
    }

    /// The dword at byte `offset` of the data.
    fn var(&self, offset: u32) -> AsmMemoryOperand {
        dword_ptr((self.data + offset) as u64)
    }

    /// The import address table slot of the function `index`.
    fn import(&self, index: usize) -> AsmMemoryOperand {
        dword_ptr(self.iat[index] as u64)
    }
}

/// A program importing `imports`, with `data` and the code `f` makes.
fn program(
    imports: &[(&str, &[&str])],
    data: &[u8],
    f: impl FnOnce(&mut CodeAssembler, &Layout) -> Result<(), IcedError>,
) -> Vec<u8> {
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
    let iat = b.imports(&dlls).concat();
    let data_rva = b.section(
        ".data",
        data,
        pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
    );
    let layout = Layout {
        data: BASE + data_rva,
        iat,
    };
    let code_rva = b.next_rva();
    let mut a = CodeAssembler::new(32).unwrap();
    f(&mut a, &layout).unwrap();
    let code = a.assemble((BASE + code_rva) as u64).unwrap();
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    assert_eq!(b.section(".text", &code, flags), code_rva);
    b.entry(code_rva);
    b.build()
}

/// A fresh folder for a test's drive C:, with the program as T.EXE.
fn scratch(name: &str, program: &[u8]) -> PathBuf {
    let base = PathBuf::from("target/test_win32_com_server").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    base
}

/// A machine on `core` with the built-in Windows on and `program`
/// loaded from the shell as C:\T.EXE.
fn machine(test: &str, core: CoreMode, program: &[u8]) -> Box<Cpu> {
    let mut cpu = Cpu::new(scratch(test, program));
    cpu.core = core;
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// Run the machine until the program ends, and fail if a fault ended
/// it.
fn run_to_exit(cpu: &mut Cpu) {
    for _ in 0..20_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            // A fault ends the program with the exit code 0xFF, which is
            // also what a program with all of its checks met gives, so
            // the message the fault prints is what tells them apart.
            let text = printed(cpu);
            assert!(!text.contains(" ended: "), "the program faulted: {text}");
            crate::assert_ended_by_itself(cpu);
            return;
        }
    }
    panic!("the program didn't end: {:?}", printed(cpu));
}

/// What the program printed, to standard output and error.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
}

/// Put `bytes` at `offset` of `data`.
fn put(data: &mut [u8], offset: usize, bytes: &[u8]) {
    data[offset..offset + bytes.len()].copy_from_slice(bytes);
}

/// A GUID whose first field is `d1` and whose last eight bytes are
/// those of COM's own (C0 00 ... 46).
fn guid(d1: u32) -> Vec<u8> {
    let mut g = d1.to_le_bytes().to_vec();
    g.extend([0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    g
}

/// `text` as a zero-ended UTF-16 string.
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(|c| c.to_le_bytes())
        .collect()
}

/// Call the import `slot` with `args`, pushed last first.
fn call(a: &mut CodeAssembler, slot: AsmMemoryOperand, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.call(slot)
}

/// Call method `index` of the interface whose pointer is at `at`, with
/// `args` after the interface.
fn call_method(a: &mut CodeAssembler, at: i32, index: i32, args: &[i32]) -> Result<(), IcedError> {
    for &arg in args.iter().rev() {
        a.push(arg)?;
    }
    a.mov(eax, dword_ptr(at as u64))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + 4 * index))
}

/// Set bit `bit` of EBX when EAX is `value`.
fn check_eax(a: &mut CodeAssembler, value: i32, bit: u32) -> Result<(), IcedError> {
    let mut skip = a.create_label();
    a.cmp(eax, value)?;
    a.jne(skip)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut skip)?;
    a.nop()
}

/// Set bit `bit` of EBX when the dword `at` is `value`.
fn check_var(
    a: &mut CodeAssembler,
    at: AsmMemoryOperand,
    value: i32,
    bit: u32,
) -> Result<(), IcedError> {
    a.mov(eax, at)?;
    check_eax(a, value, bit)
}

/// End the program with EBX as its exit code.
fn exit(a: &mut CodeAssembler, slot: AsmMemoryOperand) -> Result<(), IcedError> {
    a.push(ebx)?;
    a.call(slot)?;
    a.int3()
}

/// A method that returns `result` and takes `args` bytes of arguments,
/// `this` included.
fn method_returning(a: &mut CodeAssembler, result: i32, args: u32) -> Result<(), IcedError> {
    a.mov(eax, result)?;
    a.ret_1(args)
}

#[test]
fn a_local_server_is_started_and_called_from_another_process() {
    // 0x00: the class, 0x10: IID_IClassFactory, 0x20: IID_IDispatch,
    // 0x30: IID_NULL.
    let mut data = vec![0u8; 0x300];
    put(&mut data, 0x00, &guid(0x7E57_C0DE));
    put(&mut data, 0x10, &guid(0x0000_0001));
    put(&mut data, 0x20, &guid(0x0002_0400));
    let key = b"CLSID\\{7E57C0DE-0000-0000-C000-000000000046}\\LocalServer32\0";
    put(&mut data, 0x40, key);
    put(&mut data, 0x90, b"C:\\T.EXE\0");
    // 0xA0: the class factory, 0xA4: the object, 0xA8: the count of
    // type information, 0xAC: the class object's cookie, 0xB0: the
    // name's ID, 0xB4: the list of names, 0xC0: the name.
    put(&mut data, 0xC0, &wide("Zed"));
    // 0xD0: a MSG. 0x200: the server's class factory, 0x204: its
    // object, 0x210: the factory's vtable, 0x240: the object's.
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess", "GetCommandLineA"]),
        (
            "OLE32.dll",
            &[
                "CoInitialize",
                "CoUninitialize",
                "CoGetClassObject",
                "CoRegisterClassObject",
                "CoRevokeClassObject",
            ],
        ),
        ("ADVAPI32.dll", &["RegSetValueA"]),
        (
            "USER32.dll",
            &["GetMessageA", "DispatchMessageA", "PostQuitMessage"],
        ),
    ];
    let code = program(imports, &data.clone(), |a, l| {
        // The vtables need the methods' addresses: the code is assembled
        // once to learn them, then again with them.
        let code = |a: &mut CodeAssembler, at: [u32; 8]| -> Result<[CodeLabel; 8], IcedError> {
            let mut server = a.create_label();
            let mut query = a.create_label();
            let mut add_ref = a.create_label();
            let mut create = a.create_label();
            let mut lock = a.create_label();
            let mut count = a.create_label();
            let mut not_impl = a.create_label();
            let mut ids = a.create_label();
            let mut invoke = a.create_label();

            // The server is started with "-Embedding" after its name.
            a.call(l.import(1))?;
            let mut scan = a.create_label();
            let mut client = a.create_label();
            a.set_label(&mut scan)?;
            a.mov(cl, byte_ptr(eax))?;
            a.inc(eax)?;
            a.cmp(cl, b'-' as i32)?;
            a.je(server)?;
            a.test(cl, cl)?;
            a.jne(scan)?;

            // The client: the class's local server is this program.
            a.set_label(&mut client)?;
            a.xor(ebx, ebx)?;
            call(a, l.import(2), &[0])?;
            call(
                a,
                l.import(7),
                &[HKEY_CLASSES_ROOT, l.at(0x40), REG_SZ, l.at(0x90), 8],
            )?;
            call(
                a,
                l.import(4),
                &[l.at(0), CLSCTX_LOCAL_SERVER, 0, l.at(0x10), l.at(0xA0)],
            )?;
            check_eax(a, 0, 0)?;
            // LockServer(TRUE) returns the server's own success code.
            call_method(a, l.at(0xA0), 4, &[1])?;
            check_eax(a, 0x0004_1234, 1)?;
            // CreateInstance(NULL, IID_IDispatch, &object).
            call_method(a, l.at(0xA0), 3, &[0, l.at(0x20), l.at(0xA4)])?;
            check_eax(a, 0, 2)?;
            // GetTypeInfoCount(&count): the server writes 7.
            call_method(a, l.at(0xA4), 3, &[l.at(0xA8)])?;
            check_eax(a, 0, 3)?;
            check_var(a, l.var(0xA8), 7, 4)?;
            // GetIDsOfNames(IID_NULL, names, 1, 0, &id): the server gives
            // the name's first character and 100h times the count.
            a.mov(l.var(0xB4), l.at(0xC0))?;
            call_method(
                a,
                l.at(0xA4),
                5,
                &[l.at(0x30), l.at(0xB4), 1, 0, l.at(0xB0)],
            )?;
            check_eax(a, 0, 5)?;
            check_var(a, l.var(0xB0), 0x15A, 6)?;
            // Invoke fails in the server, and the client gets its HRESULT.
            call_method(
                a,
                l.at(0xA4),
                6,
                &[0, l.at(0x30), 0, 1, l.at(0x100), 0, 0, 0],
            )?;
            check_eax(a, E_NOTIMPL, 7)?;
            call_method(a, l.at(0xA4), 2, &[])?;
            // LockServer(FALSE) tells the server to end.
            call_method(a, l.at(0xA0), 4, &[0])?;
            call_method(a, l.at(0xA0), 2, &[])?;
            call(a, l.import(3), &[])?;
            exit(a, l.import(0))?;

            // The server: its objects' vtables, its class object registered
            // for other processes, and messages until LockServer(FALSE).
            a.set_label(&mut server)?;
            call(a, l.import(2), &[0])?;
            // The methods' addresses, in the order `code` gives the labels.
            for (i, m) in [0, 1, 1, 2, 3].into_iter().enumerate() {
                a.mov(l.var(0x210 + 4 * i as u32), at[m] as i32)?;
            }
            for (i, m) in [0, 1, 1, 4, 5, 6, 7].into_iter().enumerate() {
                a.mov(l.var(0x240 + 4 * i as u32), at[m] as i32)?;
            }
            a.mov(l.var(0x200), l.at(0x210))?;
            a.mov(l.var(0x204), l.at(0x240))?;
            call(
                a,
                l.import(5),
                &[
                    l.at(0),
                    l.at(0x200),
                    CLSCTX_LOCAL_SERVER,
                    REGCLS_MULTIPLEUSE,
                    l.at(0xAC),
                ],
            )?;
            let mut pump = a.create_label();
            let mut done = a.create_label();
            a.set_label(&mut pump)?;
            call(a, l.import(8), &[l.at(0xD0), 0, 0, 0])?;
            a.test(eax, eax)?;
            a.je(done)?;
            call(a, l.import(9), &[l.at(0xD0)])?;
            a.jmp(pump)?;
            a.set_label(&mut done)?;
            a.push(l.var(0xAC))?;
            a.call(l.import(6))?;
            call(a, l.import(3), &[])?;
            a.xor(ebx, ebx)?;
            exit(a, l.import(0))?;

            // QueryInterface(this, iid, out): this for any interface.
            a.set_label(&mut query)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(eax), ecx)?;
            method_returning(a, 0, 12)?;
            // AddRef(this) and Release(this).
            a.set_label(&mut add_ref)?;
            method_returning(a, 1, 4)?;
            // CreateInstance(this, outer, iid, out): the object.
            a.set_label(&mut create)?;
            a.mov(eax, dword_ptr(esp + 16))?;
            a.mov(dword_ptr(eax), l.at(0x204))?;
            method_returning(a, 0, 16)?;
            // LockServer(this, lock): FALSE ends the server.
            a.set_label(&mut lock)?;
            let mut keep = a.create_label();
            a.cmp(dword_ptr(esp + 8), 0)?;
            a.jne(keep)?;
            call(a, l.import(10), &[0])?;
            a.set_label(&mut keep)?;
            method_returning(a, 0x0004_1234, 8)?;
            // GetTypeInfoCount(this, out).
            a.set_label(&mut count)?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(eax), 7)?;
            method_returning(a, 0, 8)?;
            // GetTypeInfo(this, index, lcid, out).
            a.set_label(&mut not_impl)?;
            method_returning(a, E_NOTIMPL, 16)?;
            // GetIDsOfNames(this, iid, names, count, lcid, ids).
            a.set_label(&mut ids)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(eax, dword_ptr(eax))?;
            a.movzx(eax, word_ptr(eax))?;
            a.mov(ecx, dword_ptr(esp + 16))?;
            a.shl(ecx, 8)?;
            a.add(eax, ecx)?;
            a.mov(ecx, dword_ptr(esp + 24))?;
            a.mov(dword_ptr(ecx), eax)?;
            method_returning(a, 0, 24)?;
            // Invoke(this, id, iid, lcid, flags, params, result, excepinfo,
            // argument).
            a.set_label(&mut invoke)?;
            method_returning(a, E_NOTIMPL, 36)?;
            Ok([query, add_ref, create, lock, count, not_impl, ids, invoke])
        };
        let labels = code(a, [0; 8])?;
        let ip = (l.data + data.len() as u32).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 8];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    for core in CORES {
        let mut cpu = machine("local_server", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

/// An object of a thread's single-threaded apartment, marshalled with
/// CoMarshalInterThreadInterfaceInStream and unmarshalled in another
/// thread, is called through a proxy and its method runs in its own
/// thread; the thread that made it gets the object itself back. Windows
/// 98 SE does both (`data/win98-sta-marshal.c` and its `.txt`), and
/// InstallShield 6's engine relies on the first: its user interface
/// object makes its windows in the thread that runs its methods, which
/// gets their messages while the main thread copies files (#1477).
#[test]
#[ignore = "its program faults: #4033"]
fn a_method_of_another_apartments_object_runs_in_its_thread() {
    const WM_QUIT: i32 = 0x12;
    // 0x00: IID_IDispatch, 0x40: the object's vtable, 0x60: the object,
    // 0x70: the stream, 0x74: what the main thread unmarshals, 0x78: the
    // thread GetTypeInfoCount ran in, 0x7C: the main thread, 0x80: the
    // object's thread, 0x84: the event the object's thread sets when it
    // has marshalled the object, 0x88: its id, 0x8C: its handle, 0x90: a
    // MSG, 0xC0: the main thread's own stream, 0xC4: what it unmarshals
    // from it, 0xC8: the object's references, 0xCC: those it had when
    // the proxy's Release returned.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &guid(0x0002_0400));
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "ExitProcess",
                "GetCurrentThreadId",
                "CreateEventA",
                "CreateThread",
                "WaitForSingleObject",
                "SetEvent",
            ],
        ),
        (
            "OLE32.dll",
            &[
                "CoInitialize",
                "CoUninitialize",
                "CoMarshalInterThreadInterfaceInStream",
                "CoGetInterfaceAndReleaseStream",
            ],
        ),
        (
            "USER32.dll",
            &["GetMessageA", "DispatchMessageA", "PostThreadMessageA"],
        ),
    ];
    let code = program(imports, &data.clone(), |a, l| {
        let tid = l.import(1);
        let (marshal, unmarshal) = (l.import(8), l.import(9));
        // The vtable and the thread need the code's addresses: it is
        // assembled once to learn them, then again with them.
        let code = |a: &mut CodeAssembler, at: [u32; 6]| -> Result<[CodeLabel; 6], IcedError> {
            let mut thread = a.create_label();
            let mut query = a.create_label();
            let mut add_ref = a.create_label();
            let mut release = a.create_label();
            let mut count = a.create_label();
            let mut not_impl = a.create_label();

            a.xor(ebx, ebx)?;
            for (i, m) in [1, 2, 3, 4, 5, 5, 5].into_iter().enumerate() {
                a.mov(l.var(0x40 + 4 * i as u32), at[m] as i32)?;
            }
            a.mov(l.var(0x60), l.at(0x40))?;
            a.mov(l.var(0xC8), 1)?;
            call(a, l.import(6), &[0])?;
            a.call(tid)?;
            a.mov(l.var(0x7C), eax)?;
            call(a, l.import(2), &[0, 0, 0, 0])?;
            a.mov(l.var(0x84), eax)?;
            call(a, l.import(3), &[0, 0, at[0] as i32, 0, 0, l.at(0x88)])?;
            a.mov(l.var(0x8C), eax)?;
            a.push(-1)?;
            a.push(l.var(0x84))?;
            a.call(l.import(4))?;
            // Another thread's object: a proxy, whose method runs in the
            // object's thread.
            a.push(l.at(0x74))?;
            a.push(l.at(0))?;
            a.push(l.var(0x70))?;
            a.call(unmarshal)?;
            check_eax(a, 0, 0)?;
            let mut same = a.create_label();
            a.mov(eax, l.var(0x74))?;
            a.cmp(eax, l.at(0x60))?;
            a.je(same)?;
            a.test(eax, eax)?;
            a.je(same)?;
            a.or(ebx, 1 << 1)?;
            a.set_label(&mut same)?;
            call_method(a, l.at(0x74), 3, &[l.at(0x78)])?;
            check_eax(a, 0, 2)?;
            let mut elsewhere = a.create_label();
            a.mov(eax, l.var(0x78))?;
            a.cmp(eax, l.var(0x80))?;
            a.jne(elsewhere)?;
            a.or(ebx, 1 << 3)?;
            a.set_label(&mut elsewhere)?;
            // The proxy's last Release waits for the object's thread to
            // release COM's reference.
            call_method(a, l.at(0x74), 2, &[])?;
            a.mov(eax, l.var(0xC8))?;
            a.mov(l.var(0xCC), eax)?;
            a.push(0)?;
            a.push(0)?;
            a.push(WM_QUIT)?;
            a.push(l.var(0x88))?;
            a.call(l.import(12))?;
            a.push(-1)?;
            a.push(l.var(0x8C))?;
            a.call(l.import(4))?;
            // The thread's own object: the object itself.
            call(a, marshal, &[l.at(0), l.at(0x60), l.at(0xC0)])?;
            check_eax(a, 0, 4)?;
            a.push(l.at(0xC4))?;
            a.push(l.at(0))?;
            a.push(l.var(0xC0))?;
            a.call(unmarshal)?;
            check_eax(a, 0, 5)?;
            check_var(a, l.var(0xC4), l.at(0x60), 6)?;
            call_method(a, l.at(0xC4), 2, &[])?;
            // Every reference COM took went again, and the proxy's had
            // when its Release returned: 1 each.
            let mut late = a.create_label();
            a.mov(eax, l.var(0xCC))?;
            a.cmp(eax, 1)?;
            a.jne(late)?;
            check_var(a, l.var(0xC8), 1, 7)?;
            a.set_label(&mut late)?;
            call(a, l.import(7), &[])?;
            exit(a, l.import(0))?;

            // The object's thread: its apartment, the object marshalled
            // for the main thread, then messages until WM_QUIT.
            a.set_label(&mut thread)?;
            call(a, l.import(6), &[0])?;
            a.call(tid)?;
            a.mov(l.var(0x80), eax)?;
            call(a, marshal, &[l.at(0), l.at(0x60), l.at(0x70)])?;
            a.push(l.var(0x84))?;
            a.call(l.import(5))?;
            let mut pump = a.create_label();
            let mut done = a.create_label();
            a.set_label(&mut pump)?;
            call(a, l.import(10), &[l.at(0x90), 0, 0, 0])?;
            a.test(eax, eax)?;
            a.je(done)?;
            call(a, l.import(11), &[l.at(0x90)])?;
            a.jmp(pump)?;
            a.set_label(&mut done)?;
            call(a, l.import(7), &[])?;
            a.xor(eax, eax)?;
            a.ret_1(4)?;

            // QueryInterface(this, iid, out): this, for IDispatch.
            a.set_label(&mut query)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(eax), ecx)?;
            a.inc(l.var(0xC8))?;
            method_returning(a, 0, 12)?;
            // AddRef(this) and Release(this).
            a.set_label(&mut add_ref)?;
            a.inc(l.var(0xC8))?;
            a.mov(eax, l.var(0xC8))?;
            a.ret_1(4)?;
            a.set_label(&mut release)?;
            a.dec(l.var(0xC8))?;
            a.mov(eax, l.var(0xC8))?;
            a.ret_1(4)?;
            // GetTypeInfoCount(this, out): the thread it runs in.
            a.set_label(&mut count)?;
            a.call(tid)?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx), eax)?;
            method_returning(a, 0, 8)?;
            // GetTypeInfo, GetIDsOfNames and Invoke, which aren't called.
            a.set_label(&mut not_impl)?;
            a.int3()?;
            Ok([thread, query, add_ref, release, count, not_impl])
        };
        let labels = code(a, [0; 6])?;
        let ip = (l.data + data.len() as u32).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 6];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    for core in CORES {
        let mut cpu = machine("apartment_thread", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn co_treat_as_class_writes_the_registrys_treat_as_key() {
    // 0x00: the class, 0x10: the one it is treated as, 0x20: one not
    // registered, 0x30: GUID_NULL, 0x40: CoGetTreatAsClass's answer.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &guid(0x7E57_0001));
    put(&mut data, 0x10, &guid(0x7E57_0002));
    put(&mut data, 0x20, &guid(0x7E57_0003));
    put(
        &mut data,
        0x60,
        b"CLSID\\{7E570001-0000-0000-C000-000000000046}\0",
    );
    put(&mut data, 0xA0, b"T\0");
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &["CoInitialize", "CoTreatAsClass", "CoGetTreatAsClass"],
        ),
        ("ADVAPI32.dll", &["RegSetValueA"]),
    ];
    let code = program(imports, &data, |a, l| {
        let (treat_as, get_treat_as) = (l.import(2), l.import(3));
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[0])?;
        call(
            a,
            l.import(4),
            &[HKEY_CLASSES_ROOT, l.at(0x60), REG_SZ, l.at(0xA0), 1],
        )?;
        call(a, treat_as, &[l.at(0), l.at(0x10)])?;
        check_eax(a, 0, 0)?;
        call(a, get_treat_as, &[l.at(0), l.at(0x40)])?;
        check_eax(a, 0, 1)?;
        check_var(a, l.var(0x40), 0x7E57_0002, 2)?;
        // GUID_NULL takes the key away: the class is itself again.
        call(a, treat_as, &[l.at(0), l.at(0x30)])?;
        check_eax(a, 0, 3)?;
        call(a, get_treat_as, &[l.at(0), l.at(0x40)])?;
        check_eax(a, 1, 4)?;
        check_var(a, l.var(0x40), 0x7E57_0001, 5)?;
        // A class the registry doesn't have.
        call(a, treat_as, &[l.at(0x20), l.at(0x10)])?;
        check_eax(a, REGDB_E_CLASSNOTREG, 6)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("treat_as", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn a_safearray_of_bstrs_keeps_copies_of_its_elements() {
    const VT_BSTR: i32 = 8;
    // 0x00: the bounds (3 elements from 1), 0x08: the array, 0x0C: the
    // index, 0x10: the BSTR put, 0x14: the one got back, 0x18: a bound,
    // 0x1C: the copy, 0x40: the text.
    let mut data = vec![0u8; 0x80];
    put(&mut data, 0x00, &[3, 0, 0, 0, 1, 0, 0, 0]);
    put(&mut data, 0x40, &wide("abc"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &[
                "SafeArrayCreate",
                "SafeArrayPutElement",
                "SafeArrayGetElement",
                "SafeArrayGetUBound",
                "SafeArrayGetLBound",
                "SafeArrayCopy",
                "SafeArrayDestroy",
                "SysAllocString",
                "SysFreeString",
                "SysStringLen",
                "SafeArrayGetDim",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        let create = l.import(1);
        let (put_element, get_element) = (l.import(2), l.import(3));
        let (ubound, lbound) = (l.import(4), l.import(5));
        let (copy, destroy) = (l.import(6), l.import(7));
        let (alloc, free, len, dims) = (l.import(8), l.import(9), l.import(10), l.import(11));
        a.xor(ebx, ebx)?;
        call(a, create, &[VT_BSTR, 1, l.at(0)])?;
        a.mov(l.var(0x08), eax)?;
        a.test(eax, eax)?;
        let mut made = a.create_label();
        a.je(made)?;
        a.or(ebx, 1)?;
        a.set_label(&mut made)?;
        a.push(l.var(0x08))?;
        a.call(dims)?;
        check_eax(a, 1, 1)?;
        call(a, alloc, &[l.at(0x40)])?;
        a.mov(l.var(0x10), eax)?;
        // Element 3, the last; 4 is past the end.
        a.mov(l.var(0x0C), 3)?;
        a.push(l.var(0x10))?;
        a.push(l.at(0x0C))?;
        a.push(l.var(0x08))?;
        a.call(put_element)?;
        check_eax(a, 0, 2)?;
        a.mov(l.var(0x0C), 4)?;
        a.push(l.var(0x10))?;
        a.push(l.at(0x0C))?;
        a.push(l.var(0x08))?;
        a.call(put_element)?;
        check_eax(a, 0x8002_000B_u32 as i32, 3)?;
        // The array holds its own copy: the program's may go.
        a.push(l.var(0x10))?;
        a.call(free)?;
        a.mov(l.var(0x0C), 3)?;
        a.push(l.at(0x14))?;
        a.push(l.at(0x0C))?;
        a.push(l.var(0x08))?;
        a.call(get_element)?;
        check_eax(a, 0, 4)?;
        a.push(l.var(0x14))?;
        a.call(len)?;
        check_eax(a, 3, 5)?;
        a.push(l.var(0x14))?;
        a.call(free)?;
        a.push(l.at(0x18))?;
        a.push(1)?;
        a.push(l.var(0x08))?;
        a.call(ubound)?;
        check_var(a, l.var(0x18), 3, 6)?;
        a.push(l.at(0x18))?;
        a.push(1)?;
        a.push(l.var(0x08))?;
        a.call(lbound)?;
        check_var(a, l.var(0x18), 1, 7)?;
        a.push(l.at(0x1C))?;
        a.push(l.var(0x08))?;
        a.call(copy)?;
        check_eax(a, 0, 8)?;
        a.push(l.var(0x1C))?;
        a.call(destroy)?;
        a.push(l.var(0x08))?;
        a.call(destroy)?;
        check_eax(a, 0, 9)?;
        // The exit code has eight bits: all ten checks passed is FFh.
        let mut all = a.create_label();
        let mut end = a.create_label();
        a.cmp(ebx, 0x3FF)?;
        a.je(all)?;
        a.and(ebx, 0x7F)?;
        a.jmp(end)?;
        a.set_label(&mut all)?;
        a.mov(ebx, 0xFF)?;
        a.set_label(&mut end)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("safearray", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn a_docfile_keeps_its_streams_and_classes() {
    const STGM_CREATE_RW: i32 = 0x1012;
    const STGM_RW_EXCLUSIVE: i32 = 0x12;
    const STGM_READ_EXCLUSIVE: i32 = 0x10;
    // 0x00: the file, 0x40: the stream's name, 0x60: its bytes, 0x70:
    // the storage, 0x74: the stream, 0x78: what is read back, 0x80: the
    // count read, 0x90: the class written, 0xA0: the class read.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &wide("C:\\T.STG"));
    put(&mut data, 0x40, &wide("Data"));
    put(&mut data, 0x60, b"hello");
    put(&mut data, 0x90, &guid(0x7E57_0010));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &[
                "StgCreateDocfile",
                "StgOpenStorage",
                "StgIsStorageFile",
                "WriteClassStm",
                "ReadClassStm",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0), STGM_CREATE_RW, 0, l.at(0x70)])?;
        check_eax(a, 0, 0)?;
        // CreateStream(name, mode, 0, 0, &stream).
        call_method(
            a,
            l.at(0x70),
            3,
            &[l.at(0x40), STGM_RW_EXCLUSIVE, 0, 0, l.at(0x74)],
        )?;
        check_eax(a, 0, 1)?;
        a.push(l.at(0x90))?;
        a.push(l.var(0x74))?;
        a.call(l.import(4))?;
        check_eax(a, 0, 2)?;
        call_method(a, l.at(0x74), 4, &[l.at(0x60), 5, 0])?;
        call_method(a, l.at(0x74), 2, &[])?;
        // The root storage's last Release writes the file.
        call_method(a, l.at(0x70), 2, &[])?;
        call(a, l.import(3), &[l.at(0)])?;
        check_eax(a, 0, 3)?;
        call(
            a,
            l.import(2),
            &[l.at(0), 0, STGM_READ_EXCLUSIVE, 0, 0, l.at(0x70)],
        )?;
        check_eax(a, 0, 4)?;
        // OpenStream(name, 0, mode, 0, &stream).
        call_method(
            a,
            l.at(0x70),
            4,
            &[l.at(0x40), 0, STGM_READ_EXCLUSIVE, 0, l.at(0x74)],
        )?;
        check_eax(a, 0, 5)?;
        a.push(l.at(0xA0))?;
        a.push(l.var(0x74))?;
        a.call(l.import(5))?;
        a.mov(eax, l.var(0xA0))?;
        check_eax(a, 0x7E57_0010, 6)?;
        call_method(a, l.at(0x74), 3, &[l.at(0x78), 8, l.at(0x80)])?;
        check_var(a, l.var(0x80), 5, 7)?;
        call_method(a, l.at(0x74), 2, &[])?;
        call_method(a, l.at(0x70), 2, &[])?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("docfile", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
        let file = fs::read(PathBuf::from("target/test_win32_com_server/docfile/T.STG"));
        assert!(
            file.is_ok_and(|f| f.starts_with(&[0xD0, 0xCF, 0x11, 0xE0])),
            "{core:?}: the file is a compound file"
        );
    }
}

/// A docfile opened twice for reading with STGM_SHARE_DENY_WRITE, as
/// Windows Installer opens a package, and refused to an open for writing
/// while those are open: each open lets the others do only what its
/// share mode allows, as the file under it does. A second writer is
/// refused even with STGM_SHARE_DENY_NONE, since each open writes back a
/// copy of its own.
#[test]
fn a_docfile_opens_again_as_its_share_modes_allow() {
    const STGM_CREATE_RW: i32 = 0x1012;
    const STGM_READ_DENY_WRITE: i32 = 0x20;
    const STGM_RW_EXCLUSIVE: i32 = 0x12;
    const STGM_RW_DENY_NONE: i32 = 0x42;
    const STG_E_SHAREVIOLATION: u32 = 0x8003_0020;
    // 0x00: the file, 0x70: the storage made, 0x74 and 0x78: the two
    // opened, 0x7C: the one refused.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &wide("C:\\T.STG"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLE32.dll", &["StgCreateDocfile", "StgOpenStorage"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0), STGM_CREATE_RW, 0, l.at(0x70)])?;
        check_eax(a, 0, 0)?;
        call_method(a, l.at(0x70), 2, &[])?;
        for (bit, out) in [(1, 0x74), (2, 0x78)] {
            let args = [l.at(0), 0, STGM_READ_DENY_WRITE, 0, 0, l.at(out)];
            call(a, l.import(2), &args)?;
            check_eax(a, 0, bit)?;
        }
        let args = [l.at(0), 0, STGM_RW_EXCLUSIVE, 0, 0, l.at(0x7C)];
        call(a, l.import(2), &args)?;
        check_eax(a, STG_E_SHAREVIOLATION as i32, 3)?;
        call_method(a, l.at(0x74), 2, &[])?;
        call_method(a, l.at(0x78), 2, &[])?;
        // Closed, it opens for writing.
        call(a, l.import(2), &args)?;
        check_eax(a, 0, 4)?;
        call_method(a, l.at(0x7C), 2, &[])?;
        // Two writers are refused even when neither denies the other:
        // each would write back its own copy of the file.
        let args = [l.at(0), 0, STGM_RW_DENY_NONE, 0, 0, l.at(0x7C)];
        call(a, l.import(2), &args)?;
        check_eax(a, 0, 5)?;
        let args = [l.at(0), 0, STGM_RW_DENY_NONE, 0, 0, l.at(0x74)];
        call(a, l.import(2), &args)?;
        check_eax(a, STG_E_SHAREVIOLATION as i32, 6)?;
        call_method(a, l.at(0x7C), 2, &[])?;
        a.or(ebx, 0x80)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("docfile_shared", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

/// ITypeInfo::Invoke of the IShape object at 0x50 with the DISPPARAMS at
/// 0x90: `count` arguments at 0xB0, the first `named` of them named by
/// the DISPIDs at 0xA0; the result at 0xE0, the EXCEPINFO at 0xF0.
fn invoke_shape(
    a: &mut CodeAssembler,
    l: &Layout,
    memid: i32,
    flags: i32,
    count: i32,
    named: i32,
) -> Result<(), IcedError> {
    a.mov(l.var(0x90), l.at(0xB0))?;
    a.mov(l.var(0x94), l.at(0xA0))?;
    a.mov(l.var(0x98), count)?;
    a.mov(l.var(0x9C), named)?;
    call_method(
        a,
        l.at(0x44),
        11,
        &[
            l.at(0x50),
            memid,
            flags,
            l.at(0x90),
            l.at(0xE0),
            l.at(0xF0),
            l.at(0x110),
        ],
    )
}

#[test]
fn type_info_invoke_calls_a_method_by_its_description() {
    const DISPATCH_METHOD: i32 = 1;
    const DISPATCH_PROPERTYGET: i32 = 2;
    const DISPATCH_PROPERTYPUT: i32 = 4;
    const E_FAIL: i32 = 0x8000_4005_u32 as i32;
    const DISP_E_EXCEPTION: i32 = 0x8002_0009_u32 as i32;
    const DISP_E_BADPARAMCOUNT: i32 = 0x8002_000E_u32 as i32;
    const DISP_E_MEMBERNOTFOUND: i32 = 0x8002_0003_u32 as i32;
    // 0x00: IShape's IID, a dual interface of the test library, 0x10:
    // the library's file, 0x40: the library, 0x44: IShape's ITypeInfo.
    // 0x50: the object (its vtable, then its width and where Move puts
    // dx * 100 + dy), 0x60: its vtable, 0xA0: DISPID_PROPERTYPUT for a
    // put's named argument, 0x120: the name.
    let mut data = vec![0u8; 0x140];
    let mut iid = 0x1111_1111_u32.to_le_bytes().to_vec();
    iid.extend([0x22, 0x22, 0x33, 0x33, 0x44, 0x44, 0, 0, 0, 0, 0, 1]);
    put(&mut data, 0x00, &iid);
    put(&mut data, 0x10, &wide("C:\\RDMSFT.TLB"));
    put(&mut data, 0xA0, &(-3i32).to_le_bytes());
    put(&mut data, 0x120, &wide("Zed"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLEAUT32.dll", &["LoadTypeLib", "SysAllocString"]),
    ];
    let code = program(imports, &data.clone(), |a, l| {
        // The vtable needs the methods' addresses: the code is assembled
        // once to learn them, then again with them.
        let code = |a: &mut CodeAssembler, at: [u32; 6]| -> Result<[CodeLabel; 6], IcedError> {
            let mut query = a.create_label();
            let mut add_ref = a.create_label();
            let mut get_width = a.create_label();
            let mut put_width = a.create_label();
            let mut move_by = a.create_label();
            let mut name = a.create_label();

            a.xor(ebx, ebx)?;
            call(a, l.import(1), &[l.at(0x10), l.at(0x40)])?;
            a.mov(esi, eax)?;
            // GetTypeInfoOfGuid: the dispinterface side.
            call_method(a, l.at(0x40), 6, &[l.at(0), l.at(0x44)])?;
            a.or(eax, esi)?;
            check_eax(a, 0, 0)?;
            // IUnknown's, IDispatch's (never called), then IShape's.
            for (i, m) in [0, 1, 1, 1, 1, 1, 1, 2, 3, 4, 5].into_iter().enumerate() {
                a.mov(l.var(0x60 + 4 * i as u32), at[m] as i32)?;
            }
            a.mov(l.var(0x50), l.at(0x60))?;

            // Width = 42, from a VT_I2 named DISPID_PROPERTYPUT.
            a.mov(l.var(0xB0), 2)?;
            a.mov(l.var(0xB8), 42)?;
            invoke_shape(a, l, 1, DISPATCH_PROPERTYPUT, 1, 1)?;
            a.mov(esi, eax)?;
            a.mov(eax, l.var(0x54))?;
            a.sub(eax, 42)?;
            a.or(eax, esi)?;
            check_eax(a, 0, 1)?;
            // Width's get: its [retval] as a VT_I4.
            invoke_shape(a, l, 1, DISPATCH_PROPERTYGET, 0, 0)?;
            a.mov(esi, eax)?;
            a.mov(eax, l.var(0xE0))?;
            a.sub(eax, 3)?;
            a.or(esi, eax)?;
            a.mov(eax, l.var(0xE8))?;
            a.sub(eax, 42)?;
            a.or(eax, esi)?;
            check_eax(a, 0, 2)?;
            // Move(5): dy is its default, 3.
            a.mov(l.var(0xB0), 3)?;
            a.mov(l.var(0xB8), 5)?;
            invoke_shape(a, l, 2, DISPATCH_METHOD, 1, 0)?;
            a.mov(esi, eax)?;
            a.mov(eax, l.var(0x58))?;
            a.sub(eax, 503)?;
            a.or(eax, esi)?;
            check_eax(a, 0, 3)?;
            // Name: a BSTR [retval].
            invoke_shape(a, l, 3, DISPATCH_METHOD, 0, 0)?;
            let mut no_name = a.create_label();
            a.test(eax, eax)?;
            a.jne(no_name)?;
            a.mov(eax, l.var(0xE0))?;
            a.sub(eax, 8)?;
            a.mov(esi, eax)?;
            a.mov(eax, l.var(0xE8))?;
            a.movzx(eax, word_ptr(eax))?;
            a.sub(eax, b'Z' as i32)?;
            a.or(eax, esi)?;
            check_eax(a, 0, 4)?;
            a.set_label(&mut no_name)?;
            // Move(0, 1) fails: DISP_E_EXCEPTION, with its HRESULT.
            a.mov(l.var(0xB0), 3)?;
            a.mov(l.var(0xB8), 1)?;
            a.mov(l.var(0xC0), 3)?;
            a.mov(l.var(0xC8), 0)?;
            invoke_shape(a, l, 2, DISPATCH_METHOD, 2, 0)?;
            a.sub(eax, DISP_E_EXCEPTION)?;
            a.mov(esi, eax)?;
            a.mov(eax, l.var(0xF0 + 28))?;
            a.sub(eax, E_FAIL)?;
            a.or(eax, esi)?;
            check_eax(a, 0, 5)?;
            // Three arguments for two parameters.
            a.mov(l.var(0xD0), 3)?;
            invoke_shape(a, l, 2, DISPATCH_METHOD, 3, 0)?;
            check_eax(a, DISP_E_BADPARAMCOUNT, 6)?;
            invoke_shape(a, l, 99, DISPATCH_METHOD, 0, 0)?;
            check_eax(a, DISP_E_MEMBERNOTFOUND, 7)?;
            exit(a, l.import(0))?;

            // QueryInterface(this, iid, out).
            a.set_label(&mut query)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(eax), ecx)?;
            method_returning(a, 0, 12)?;
            // AddRef(this) and Release(this).
            a.set_label(&mut add_ref)?;
            method_returning(a, 1, 4)?;
            // get_Width(this, out).
            a.set_label(&mut get_width)?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(ecx + 4))?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx), eax)?;
            method_returning(a, 0, 8)?;
            // put_Width(this, value).
            a.set_label(&mut put_width)?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx + 4), eax)?;
            method_returning(a, 0, 8)?;
            // Move(this, dx, dy): E_FAIL for dx 0.
            a.set_label(&mut move_by)?;
            let mut moves = a.create_label();
            a.mov(eax, dword_ptr(esp + 8))?;
            a.test(eax, eax)?;
            a.jne(moves)?;
            method_returning(a, E_FAIL, 12)?;
            a.set_label(&mut moves)?;
            a.imul_3(eax, eax, 100)?;
            a.add(eax, dword_ptr(esp + 12))?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(ecx + 8), eax)?;
            method_returning(a, 0, 12)?;
            // Name(this, out).
            a.set_label(&mut name)?;
            call(a, l.import(2), &[l.at(0x120)])?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx), eax)?;
            method_returning(a, 0, 8)?;
            Ok([query, add_ref, get_width, put_width, move_by, name])
        };
        let labels = code(a, [0; 6])?;
        let ip = (l.data + data.len() as u32).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 6];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    for core in CORES {
        let mut cpu = machine("invoke", core, &code);
        fs::write(
            "target/test_win32_com_server/invoke/RDMSFT.TLB",
            include_bytes!("../../src/win32/oleaut32/testdata/rdtest-msft.tlb"),
        )
        .unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

/// IMaker of the test library derives from IDispatch but isn't dual.
/// Windows' ITypeInfo::Invoke gives its Make's [retval], an IMaker*, as
/// VT_DISPATCH (tests/win32/data/win11-invoke-dispatchable.c), which
/// InstallShield 6's script needs: it asks VariantChangeType for
/// VT_DISPATCH of what the engine's objects return.
#[test]
fn type_info_invoke_returns_a_dispatchable_interface_as_vt_dispatch() {
    const VT_DISPATCH: i32 = 9;
    // 0x00: IMaker's IID, 0x10: the library's file, 0x40: the library,
    // 0x44: IMaker's ITypeInfo, 0x50: the object, 0x60: its vtable,
    // 0x90: the DISPPARAMS, with no arguments; the result at 0xE0, the
    // EXCEPINFO at 0xF0.
    let mut data = vec![0u8; 0x140];
    let mut iid = 0x1111_1111_u32.to_le_bytes().to_vec();
    iid.extend([0x22, 0x22, 0x33, 0x33, 0x44, 0x44, 0, 0, 0, 0, 0, 6]);
    put(&mut data, 0x00, &iid);
    put(&mut data, 0x10, &wide("C:\\RDMSFT.TLB"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLEAUT32.dll", &["LoadTypeLib"]),
    ];
    let code = program(imports, &data.clone(), |a, l| {
        // The vtable needs the methods' addresses: the code is assembled
        // once to learn them, then again with them.
        let code = |a: &mut CodeAssembler, at: [u32; 4]| -> Result<[CodeLabel; 4], IcedError> {
            let mut query = a.create_label();
            let mut add_ref = a.create_label();
            let mut not_impl = a.create_label();
            let mut make = a.create_label();

            a.xor(ebx, ebx)?;
            call(a, l.import(1), &[l.at(0x10), l.at(0x40)])?;
            a.mov(esi, eax)?;
            call_method(a, l.at(0x40), 6, &[l.at(0), l.at(0x44)])?;
            a.or(eax, esi)?;
            check_eax(a, 0, 0)?;
            // IUnknown's, IDispatch's (never called), then Make.
            for (i, m) in [0, 1, 1, 2, 2, 2, 2, 3].into_iter().enumerate() {
                a.mov(l.var(0x60 + 4 * i as u32), at[m] as i32)?;
            }
            a.mov(l.var(0x50), l.at(0x60))?;
            // Make as a method, then as InstallShield's script calls it,
            // a method or a property's get.
            for (flags, bit) in [(1, 1), (3, 4)] {
                a.mov(l.var(0xE0), 0)?;
                a.mov(l.var(0xE8), 0)?;
                call_method(
                    a,
                    l.at(0x44),
                    11,
                    &[
                        l.at(0x50),
                        1,
                        flags,
                        l.at(0x90),
                        l.at(0xE0),
                        l.at(0xF0),
                        l.at(0x110),
                    ],
                )?;
                check_eax(a, 0, bit)?;
                check_var(a, l.var(0xE0), VT_DISPATCH, bit + 1)?;
                check_var(a, l.var(0xE8), l.at(0x50), bit + 2)?;
            }
            exit(a, l.import(0))?;

            // QueryInterface(this, iid, out).
            a.set_label(&mut query)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(eax), ecx)?;
            method_returning(a, 0, 12)?;
            // AddRef(this) and Release(this).
            a.set_label(&mut add_ref)?;
            method_returning(a, 1, 4)?;
            // IDispatch's methods.
            a.set_label(&mut not_impl)?;
            method_returning(a, E_NOTIMPL, 4)?;
            // Make(this, out): the object itself.
            a.set_label(&mut make)?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(ecx), eax)?;
            method_returning(a, 0, 8)?;
            Ok([query, add_ref, not_impl, make])
        };
        let labels = code(a, [0; 4])?;
        let ip = (l.data + data.len() as u32).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 4];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    for core in CORES {
        let mut cpu = machine("invoke_dispatchable", core, &code);
        fs::write(
            "target/test_win32_com_server/invoke_dispatchable/RDMSFT.TLB",
            include_bytes!("../../src/win32/oleaut32/testdata/rdtest-msft.tlb"),
        )
        .unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}: {}", printed(&cpu));
    }
}

/// A property get with no parameters, given an argument, is applied to
/// the object it returns, as Windows 98 SE's ITypeInfo::Invoke does
/// (fixtures/probe-invoke-propget, whose type library this is): the
/// object's Invoke gets DISPID_VALUE with the flags and the arguments,
/// and its result is the call's. A property that isn't an object gives
/// DISP_E_NOTACOLLECT. InstallShield 6's script reads `Errors(i)` so.
#[test]
fn type_info_invoke_applies_a_property_gets_arguments_to_its_object() {
    const VT_I4: i32 = 3;
    const DISP_E_NOTACOLLECT: i32 = 0x8002_0011_u32 as i32;
    // 0x00: IOuter's IID, 0x10: the library's file, 0x40: the library,
    // 0x44: IOuter's ITypeInfo, 0x50: the outer object, 0x60: its
    // vtable, 0x80: the inner object, 0x84: its vtable, 0xC0: the
    // DISPPARAMS with one argument, 0xD0: the argument (VT_I4 5), 0xE0:
    // the result, 0xF0: the EXCEPINFO, 0x110: argerr; what the inner
    // Invoke got: 0x120: the DISPID, 0x124: the flags, 0x128: the IID's
    // dwords ORed, 0x12C: the locale, 0x130: whether the result was the
    // caller's (0) or not (1).
    let mut data = vec![0u8; 0x140];
    let mut iid = 0x6c1d_6d10_u32.to_le_bytes().to_vec();
    iid.extend([
        0x8a, 0x2b, 0x1d, 0x4e, 0x9b, 0x31, 0x5a, 0x77, 0x10, 0x42, 0x13, 0x01,
    ]);
    put(&mut data, 0x00, &iid);
    put(&mut data, 0x10, &wide("C:\\PROPGET.TLB"));
    put(&mut data, 0xD0, &[3, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0]);
    put(&mut data, 0x120, &[0xFF; 20]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        ("OLEAUT32.dll", &["LoadTypeLib"]),
    ];
    let code = program(imports, &data.clone(), |a, l| {
        let code = |a: &mut CodeAssembler, at: [u32; 7]| -> Result<[CodeLabel; 7], IcedError> {
            let mut query = a.create_label();
            let mut add_ref = a.create_label();
            let mut not_impl = a.create_label();
            let mut get_errors = a.create_label();
            let mut get_num = a.create_label();
            let mut get_obj = a.create_label();
            let mut invoke = a.create_label();

            a.xor(ebx, ebx)?;
            call(a, l.import(1), &[l.at(0x10), l.at(0x40)])?;
            a.mov(esi, eax)?;
            call_method(a, l.at(0x40), 6, &[l.at(0), l.at(0x44)])?;
            a.or(eax, esi)?;
            check_eax(a, 0, 0)?;
            // IOuter: IUnknown's, get_Errors, get_Obj, get_Num, Item.
            for (i, m) in [0, 1, 1, 3, 6, 4, 2].into_iter().enumerate() {
                a.mov(l.var(0x60 + 4 * i as u32), at[m] as i32)?;
            }
            a.mov(l.var(0x50), l.at(0x60))?;
            // The inner object: IUnknown's, IDispatch's, then Invoke.
            for (i, m) in [0, 1, 1, 2, 2, 2, 5].into_iter().enumerate() {
                a.mov(l.var(0x84 + 4 * i as u32), at[m] as i32)?;
            }
            a.mov(l.var(0x80), l.at(0x84))?;
            a.mov(l.var(0xC0), l.at(0xD0))?;
            a.mov(l.var(0xC8), 1)?;
            // Errors(5), as the script asks it: a method or a get.
            call_method(
                a,
                l.at(0x44),
                11,
                &[
                    l.at(0x50),
                    1,
                    3,
                    l.at(0xC0),
                    l.at(0xE0),
                    l.at(0xF0),
                    l.at(0x110),
                ],
            )?;
            check_eax(a, 0, 1)?;
            check_var(a, l.var(0xE0), VT_I4, 2)?;
            check_var(a, l.var(0xE8), 105, 3)?;
            check_var(a, l.var(0x120), 0, 4)?;
            check_var(a, l.var(0x124), 3, 5)?;
            // Num(5): a long, not an object.
            call_method(
                a,
                l.at(0x44),
                11,
                &[
                    l.at(0x50),
                    3,
                    2,
                    l.at(0xC0),
                    l.at(0xE0),
                    l.at(0xF0),
                    l.at(0x110),
                ],
            )?;
            check_eax(a, DISP_E_NOTACOLLECT, 6)?;
            // The exit code has 8 bits: bit 0 now says all those held.
            let mut partial = a.create_label();
            a.cmp(ebx, 0x7F)?;
            a.mov(ebx, 0)?;
            a.jne(partial)?;
            a.or(ebx, 1)?;
            a.set_label(&mut partial)?;
            // What the inner Invoke got for Errors(5).
            check_var(a, l.var(0x128), 0, 1)?;
            check_var(a, l.var(0x12C), 0x409, 2)?;
            check_var(a, l.var(0x130), 0, 3)?;
            // Obj(5), an IDispatch*, with no result VARIANT: the inner
            // Invoke gets one of Invoke's own.
            a.mov(l.var(0x120), -1)?;
            call_method(
                a,
                l.at(0x44),
                11,
                &[l.at(0x50), 2, 2, l.at(0xC0), 0, l.at(0xF0), l.at(0x110)],
            )?;
            check_eax(a, 0, 4)?;
            check_var(a, l.var(0x120), 0, 5)?;
            check_var(a, l.var(0x130), 1, 6)?;
            exit(a, l.import(0))?;

            // QueryInterface(this, iid, out).
            a.set_label(&mut query)?;
            a.mov(eax, dword_ptr(esp + 12))?;
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(dword_ptr(eax), ecx)?;
            method_returning(a, 0, 12)?;
            // AddRef(this) and Release(this).
            a.set_label(&mut add_ref)?;
            method_returning(a, 1, 4)?;
            // The methods not called.
            a.set_label(&mut not_impl)?;
            method_returning(a, E_NOTIMPL, 4)?;
            // get_Errors(this, out): a VARIANT with the inner object.
            a.set_label(&mut get_errors)?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx), 9)?;
            a.mov(dword_ptr(ecx + 8), l.at(0x80))?;
            method_returning(a, 0, 8)?;
            // get_Num(this, out): 42.
            a.set_label(&mut get_num)?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx), 42)?;
            method_returning(a, 0, 8)?;
            // get_Obj(this, out): the inner object.
            a.set_label(&mut get_obj)?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(dword_ptr(ecx), l.at(0x80))?;
            method_returning(a, 0, 8)?;
            // Invoke(this, dispid, riid, lcid, flags, params, result,
            // excepinfo, argerr): the result is 100 plus the argument.
            a.set_label(&mut invoke)?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.mov(l.var(0x120), eax)?;
            a.mov(eax, dword_ptr(esp + 20))?;
            a.mov(l.var(0x124), eax)?;
            a.mov(ecx, dword_ptr(esp + 12))?;
            a.mov(eax, dword_ptr(ecx))?;
            for k in 1..4 {
                a.or(eax, dword_ptr(ecx + 4 * k))?;
            }
            a.mov(l.var(0x128), eax)?;
            a.mov(eax, dword_ptr(esp + 16))?;
            a.mov(l.var(0x12C), eax)?;
            a.xor(eax, eax)?;
            a.cmp(dword_ptr(esp + 28), l.at(0xE0))?;
            a.setne(al)?;
            a.mov(l.var(0x130), eax)?;
            a.mov(eax, dword_ptr(esp + 24))?;
            a.mov(eax, dword_ptr(eax))?;
            a.mov(eax, dword_ptr(eax + 8))?;
            a.add(eax, 100)?;
            a.mov(ecx, dword_ptr(esp + 28))?;
            a.mov(dword_ptr(ecx), VT_I4)?;
            a.mov(dword_ptr(ecx + 8), eax)?;
            method_returning(a, 0, 36)?;
            Ok([
                query, add_ref, not_impl, get_errors, get_num, invoke, get_obj,
            ])
        };
        let labels = code(a, [0; 7])?;
        let ip = (l.data + data.len() as u32).next_multiple_of(0x1000) as u64;
        let options = iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let result = a.assemble_options(ip, options)?;
        let mut at = [0; 7];
        for (i, label) in labels.iter().enumerate() {
            at[i] = result.label_ip(label)? as u32;
        }
        a.reset();
        code(a, at)?;
        Ok(())
    });
    for core in CORES {
        let mut cpu = machine("invoke_propget_args", core, &code);
        fs::write(
            "target/test_win32_com_server/invoke_propget_args/PROPGET.TLB",
            include_bytes!("data/propget-win98se.tlb"),
        )
        .unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0x7F, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn an_empty_safearray_grown_by_redim_holds_its_elements() {
    const VT_VARIANT: i32 = 12;
    // 0x00: the bounds (none from 0), 0x08: the new bounds (3 from 0),
    // 0x10: the array, 0x14: the index, 0x18: the bound, 0x20: the
    // VARIANT put, 0x30: the one got back, 0x40: the elements, 0x44:
    // the task allocator.
    let mut data = vec![0u8; 0x50];
    put(&mut data, 0x08, &[3, 0, 0, 0, 0, 0, 0, 0]);
    put(&mut data, 0x20, &[3, 0, 0, 0, 0, 0, 0, 0, 77, 0, 0, 0]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &[
                "SafeArrayCreate",
                "SafeArrayRedim",
                "SafeArrayPutElement",
                "SafeArrayGetElement",
                "SafeArrayGetUBound",
                "SafeArrayDestroy",
                "SafeArrayAccessData",
                "SafeArrayUnaccessData",
            ],
        ),
        ("OLE32.dll", &["CoGetMalloc"]),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[VT_VARIANT, 1, l.at(0)])?;
        a.mov(l.var(0x10), eax)?;
        a.push(l.at(0x08))?;
        a.push(eax)?;
        a.call(l.import(2))?;
        check_eax(a, 0, 0)?;
        a.push(l.at(0x18))?;
        a.push(1)?;
        a.push(l.var(0x10))?;
        a.call(l.import(5))?;
        // The elements' block, from the task allocator, has room for 3.
        a.push(l.at(0x40))?;
        a.push(l.var(0x10))?;
        a.call(l.import(7))?;
        a.push(l.var(0x10))?;
        a.call(l.import(8))?;
        call(a, l.import(9), &[1, l.at(0x44)])?;
        // IMalloc::GetSize(elements).
        a.push(l.var(0x40))?;
        a.mov(eax, l.var(0x44))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + 4 * 6))?;
        a.cmp(eax, 48)?;
        let mut small = a.create_label();
        a.jb(small)?;
        check_var(a, l.var(0x18), 2, 1)?;
        a.set_label(&mut small)?;
        a.mov(l.var(0x14), 2)?;
        a.push(l.at(0x20))?;
        a.push(l.at(0x14))?;
        a.push(l.var(0x10))?;
        a.call(l.import(3))?;
        check_eax(a, 0, 2)?;
        a.push(l.at(0x30))?;
        a.push(l.at(0x14))?;
        a.push(l.var(0x10))?;
        a.call(l.import(4))?;
        check_eax(a, 0, 3)?;
        check_var(a, l.var(0x30), 3, 4)?;
        check_var(a, l.var(0x38), 77, 5)?;
        a.push(l.var(0x10))?;
        a.call(l.import(6))?;
        check_eax(a, 0, 6)?;
        a.or(ebx, 1 << 7)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("safearray_redim", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

/// SafeArrayDestroyData of a FADF_STATIC array zeroes the program's own
/// block and keeps it, as OLEAUT32 does, rather than freeing it.
#[test]
fn destroying_a_static_safearray_zeroes_its_data_in_place() {
    const FADF_STATIC: i32 = 2;
    // 0x00: the array, 0x10: its 2 elements, the program's own.
    let mut data = vec![0u8; 0x20];
    put(&mut data, 0x10, &[0x55; 8]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &[
                "SafeArrayAllocDescriptor",
                "SafeArrayDestroyData",
                "SafeArrayDestroyDescriptor",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[1, l.at(0)])?;
        check_eax(a, 0, 0)?;
        a.mov(eax, l.var(0))?;
        a.mov(word_ptr(eax + 2), FADF_STATIC)?;
        a.mov(dword_ptr(eax + 4), 4)?;
        a.mov(dword_ptr(eax + 12), l.at(0x10))?;
        a.mov(dword_ptr(eax + 16), 2)?;
        a.mov(dword_ptr(eax + 20), 0)?;
        a.push(eax)?;
        a.call(l.import(2))?;
        check_eax(a, 0, 1)?;
        check_var(a, l.var(0x10), 0, 2)?;
        check_var(a, l.var(0x14), 0, 3)?;
        // The block stays the array's.
        a.mov(eax, l.var(0))?;
        a.mov(eax, dword_ptr(eax + 12))?;
        check_eax(a, l.at(0x10), 4)?;
        a.push(l.var(0))?;
        a.call(l.import(3))?;
        check_eax(a, 0, 5)?;
        a.or(ebx, 0xC0)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("safearray_static", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

const MK_E_UNAVAILABLE: i32 = 0x8004_01E3_u32 as i32;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const CO_E_NOTINITIALIZED: i32 = 0x8004_01F0_u32 as i32;
const MK_S_MONIKERALREADYREGISTERED: i32 = 0x0004_01E7;
const ROTFLAGS_ALLOWANYCLIENT: i32 = 2;
const MKSYS_ITEMMONIKER: i32 = 4;

/// An argument of `call_with`: a number, or a dword of the data.
enum Arg {
    Imm(i32),
    Var(AsmMemoryOperand),
}

/// `call_method` with arguments that may be the program's variables.
fn call_with(a: &mut CodeAssembler, at: i32, index: i32, args: &[Arg]) -> Result<(), IcedError> {
    for arg in args.iter().rev() {
        match arg {
            Arg::Imm(value) => a.push(*value)?,
            Arg::Var(var) => a.push(*var)?,
        }
    }
    call_method(a, at, index, &[])
}

/// Set bit `bit` of EBX when the dwords `x` and `y` are equal.
fn check_same(
    a: &mut CodeAssembler,
    x: AsmMemoryOperand,
    y: AsmMemoryOperand,
    bit: u32,
) -> Result<(), IcedError> {
    let mut skip = a.create_label();
    a.mov(eax, x)?;
    a.cmp(eax, y)?;
    a.jne(skip)?;
    a.or(ebx, 1 << bit)?;
    a.set_label(&mut skip)?;
    a.nop()
}

#[test]
fn monikers_compare_by_name_and_the_running_object_table_finds_them() {
    // 0x00: a path, 0x40: the same in other case, 0x80: "!", 0x84:
    // "Zed", 0xA0 and 0xA4: the two file monikers, 0xA8: the item
    // moniker, 0xAC: the table, 0xB0 and 0xB4: the hashes, 0xB8: the
    // display name, 0xBC: the kind, 0xC0 and 0xC4: the cookies, 0xC8:
    // the object found.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &wide("C:\\Dir\\File.txt"));
    put(&mut data, 0x40, &wide("c:\\dir\\FILE.TXT"));
    put(&mut data, 0x80, &wide("!"));
    put(&mut data, 0x84, &wide("Zed"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &[
                "CoInitialize",
                "CreateFileMoniker",
                "CreateItemMoniker",
                "GetRunningObjectTable",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        use Arg::{Imm, Var};
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[0])?;
        call(a, l.import(2), &[l.at(0), l.at(0xA0)])?;
        call(a, l.import(2), &[l.at(0x40), l.at(0xA4)])?;
        call(a, l.import(3), &[l.at(0x80), l.at(0x84), l.at(0xA8)])?;
        check_eax(a, 0, 0)?;
        // IsEqual(other), and Hash(&hash) alike: equal but for case.
        call_with(a, l.at(0xA0), 13, &[Var(l.var(0xA4))])?;
        check_eax(a, 0, 1)?;
        call_method(a, l.at(0xA0), 14, &[l.at(0xB0)])?;
        call_method(a, l.at(0xA4), 14, &[l.at(0xB4)])?;
        check_same(a, l.var(0xB0), l.var(0xB4), 2)?;
        // GetDisplayName(bc, left, &name): the delimiter, then the item.
        call_method(a, l.at(0xA8), 20, &[0, 0, l.at(0xB8)])?;
        a.mov(eax, l.var(0xB8))?;
        a.mov(eax, dword_ptr(eax))?;
        check_eax(a, 0x005A_0021, 3)?;
        call_method(a, l.at(0xA8), 22, &[l.at(0xBC)])?;
        check_var(a, l.var(0xBC), MKSYS_ITEMMONIKER, 4)?;
        // Register(flags, object, moniker, &cookie), twice: a file
        // moniker stands for the object.
        call(a, l.import(4), &[0, l.at(0xAC)])?;
        let register = |a: &mut CodeAssembler, cookie: u32| {
            let args = [
                Imm(ROTFLAGS_ALLOWANYCLIENT),
                Var(l.var(0xA0)),
                Var(l.var(0xA8)),
                Imm(l.at(cookie)),
            ];
            call_with(a, l.at(0xAC), 3, &args)
        };
        register(a, 0xC0)?;
        check_eax(a, 0, 5)?;
        register(a, 0xC4)?;
        check_eax(a, MK_S_MONIKERALREADYREGISTERED, 6)?;
        // GetObject(moniker, &object): in this process, the object.
        call_with(a, l.at(0xAC), 6, &[Var(l.var(0xA8)), Imm(l.at(0xC8))])?;
        check_same(a, l.var(0xC8), l.var(0xA0), 7)?;
        // Revoked twice, it is no longer found.
        call_with(a, l.at(0xAC), 4, &[Var(l.var(0xC0))])?;
        call_with(a, l.at(0xAC), 4, &[Var(l.var(0xC4))])?;
        call_with(a, l.at(0xAC), 6, &[Var(l.var(0xA8)), Imm(l.at(0xC8))])?;
        let mut gone = a.create_label();
        a.cmp(eax, MK_E_UNAVAILABLE)?;
        a.je(gone)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut gone)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("moniker_rot", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn another_process_finds_an_object_in_the_running_object_table() {
    // As InstallShield's setup and its engine: the server registers an
    // object under an item moniker, and the client asks the table for it
    // until it is there, then gets a proxy of it. When the server ends,
    // its entry goes.
    //
    // 0x00: "!", 0x04: "Zed", 0x10: the server's command line, 0x20: the
    // event's name, 0x40: STARTUPINFO, 0x90: PROCESS_INFORMATION, 0xA0:
    // the moniker, 0xA4: the table, 0xA8: the cookie, 0xAC: the object
    // found, 0xB0: the event, 0xC0: a MSG.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &wide("!"));
    put(&mut data, 0x04, &wide("Zed"));
    put(&mut data, 0x10, b"C:\\T.EXE -s\0");
    put(&mut data, 0x20, b"RotDone\0");
    data[0x40] = 68;
    let imports: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &[
                "ExitProcess",
                "GetCommandLineA",
                "CreateProcessA",
                "WaitForSingleObject",
                "Sleep",
                "CreateEventA",
                "SetEvent",
            ],
        ),
        (
            "OLE32.dll",
            &["CoInitialize", "CreateItemMoniker", "GetRunningObjectTable"],
        ),
        (
            "USER32.dll",
            &[
                "MsgWaitForMultipleObjects",
                "PeekMessageA",
                "DispatchMessageA",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        use Arg::{Imm, Var};
        let mut server = a.create_label();
        a.xor(ebx, ebx)?;
        call(a, l.import(7), &[0])?;
        call(a, l.import(5), &[0, 1, 0, l.at(0x20)])?;
        a.mov(l.var(0xB0), eax)?;
        call(a, l.import(8), &[l.at(0), l.at(4), l.at(0xA0)])?;
        call(a, l.import(9), &[0, l.at(0xA4)])?;
        call(a, l.import(1), &[])?;
        let mut scan = a.create_label();
        a.set_label(&mut scan)?;
        a.mov(cl, byte_ptr(eax))?;
        a.inc(eax)?;
        a.cmp(cl, b'-' as i32)?;
        a.je(server)?;
        a.test(cl, cl)?;
        a.jne(scan)?;

        // The client.
        let (startup, info) = (l.at(0x40), l.at(0x90));
        call(
            a,
            l.import(2),
            &[0, l.at(0x10), 0, 0, 0, 0, 0, 0, startup, info],
        )?;
        a.test(eax, eax)?;
        let mut failed = a.create_label();
        a.je(failed)?;
        a.or(ebx, 1)?;
        a.set_label(&mut failed)?;
        // GetObject(moniker, &object) every 50 ms, up to 100 times.
        a.mov(esi, 100)?;
        let mut poll = a.create_label();
        let mut found = a.create_label();
        a.set_label(&mut poll)?;
        call(a, l.import(4), &[50])?;
        call_with(a, l.at(0xA4), 6, &[Var(l.var(0xA0)), Imm(l.at(0xAC))])?;
        a.test(eax, eax)?;
        a.je(found)?;
        a.dec(esi)?;
        a.jne(poll)?;
        a.set_label(&mut found)?;
        check_eax(a, 0, 1)?;
        a.mov(eax, l.var(0xAC))?;
        a.test(eax, eax)?;
        let mut none = a.create_label();
        a.je(none)?;
        a.or(ebx, 1 << 2)?;
        a.set_label(&mut none)?;
        // IsRunning(moniker).
        call_with(a, l.at(0xA4), 5, &[Var(l.var(0xA0))])?;
        check_eax(a, 0, 3)?;
        // The proxy goes, the server is told to end, and its entry goes
        // with it.
        call_method(a, l.at(0xAC), 2, &[])?;
        a.push(l.var(0xB0))?;
        a.call(l.import(6))?;
        a.push(-1)?;
        a.push(l.var(0x90))?;
        a.call(l.import(3))?;
        call_with(a, l.at(0xA4), 6, &[Var(l.var(0xA0)), Imm(l.at(0xAC))])?;
        check_eax(a, MK_E_UNAVAILABLE, 4)?;
        call_with(a, l.at(0xA4), 5, &[Var(l.var(0xA0))])?;
        check_eax(a, 1, 5)?;
        a.or(ebx, 0xC0)?;
        exit(a, l.import(0))?;

        // The server: the moniker stands for the object. It handles
        // messages until the event is set, then ends without revoking.
        a.set_label(&mut server)?;
        let args = [
            Imm(ROTFLAGS_ALLOWANYCLIENT),
            Var(l.var(0xA0)),
            Var(l.var(0xA0)),
            Imm(l.at(0xA8)),
        ];
        call_with(a, l.at(0xA4), 3, &args)?;
        let mut wait = a.create_label();
        let mut peek = a.create_label();
        let mut end = a.create_label();
        a.set_label(&mut wait)?;
        // MsgWaitForMultipleObjects(1, &event, FALSE, INFINITE,
        // QS_ALLINPUT).
        call(a, l.import(10), &[1, l.at(0xB0), 0, -1, 0x4FF])?;
        a.test(eax, eax)?;
        a.je(end)?;
        a.set_label(&mut peek)?;
        call(a, l.import(11), &[l.at(0xC0), 0, 0, 0, 1])?;
        a.test(eax, eax)?;
        a.je(wait)?;
        call(a, l.import(12), &[l.at(0xC0)])?;
        a.jmp(peek)?;
        a.set_label(&mut end)?;
        a.push(0)?;
        a.call(l.import(0))?;
        a.int3()
    });
    for core in CORES {
        let mut cpu = machine("rot_between_processes", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn revoke_releases_the_object_and_register_sets_its_time() {
    // 0x00: "!", 0x04: "Test", 0x20: a path, 0xA0: the item moniker,
    // 0xA4: the file moniker that stands for the object, 0xA8: the
    // table, 0xAC: the hash, 0xB0: the cookie, 0xB8: a FILETIME.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &wide("!"));
    put(&mut data, 0x04, &wide("Test"));
    put(&mut data, 0x20, &wide("C:\\A.TXT"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &[
                "CoInitialize",
                "CreateFileMoniker",
                "CreateItemMoniker",
                "GetRunningObjectTable",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        use Arg::{Imm, Var};
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[0])?;
        call(a, l.import(3), &[l.at(0), l.at(4), l.at(0xA0)])?;
        call(a, l.import(2), &[l.at(0x20), l.at(0xA4)])?;
        // Hash(&hash): Windows' of the item "Test", as Wine's tests have.
        call_method(a, l.at(0xA0), 14, &[l.at(0xAC)])?;
        check_var(a, l.var(0xAC), 0x73C, 0)?;
        call(a, l.import(4), &[0, l.at(0xA8)])?;
        let args = [Imm(0), Var(l.var(0xA4)), Var(l.var(0xA0)), Imm(l.at(0xB0))];
        call_with(a, l.at(0xA8), 3, &args)?;
        check_eax(a, 0, 1)?;
        // GetTimeOfLastChange(moniker, &time): Register's time.
        call_with(a, l.at(0xA8), 8, &[Var(l.var(0xA0)), Imm(l.at(0xB8))])?;
        check_eax(a, 0, 2)?;
        // Revoke(cookie) releases the table's reference before it
        // returns, so the program's Release is the last.
        call_with(a, l.at(0xA8), 4, &[Var(l.var(0xB0))])?;
        check_eax(a, 0, 3)?;
        call_method(a, l.at(0xA4), 2, &[])?;
        check_eax(a, 0, 4)?;
        a.or(ebx, 0xE0)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("rot_revoke_release", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}

#[test]
fn an_active_object_is_found_by_its_class_until_it_is_revoked() {
    // As Command & Conquer: Tiberian Sun at its start. The table keeps
    // the object under the item moniker "!" and the CLSID in braces, as
    // Windows 98 SE does (fixtures/probe-win32-active-object).
    //
    // 0x00: "!", 0x04: the CLSID as text, 0x60: the CLSID, 0x80: a path,
    // 0xA0: the file moniker that stands for the object, 0xA4: the item
    // moniker, 0xA8: the table, 0xAC and 0xB0: the cookies, 0xB4: the
    // object found.
    let mut data = vec![0u8; 0x100];
    put(&mut data, 0x00, &wide("!"));
    put(&mut data, 0x04, &wide("{7E57AC71-0001-0002-0304-05060708090A}"));
    put(&mut data, 0x60, &[0x71, 0xAC, 0x57, 0x7E, 1, 0, 2, 0]);
    put(&mut data, 0x68, &[3, 4, 5, 6, 7, 8, 9, 10]);
    put(&mut data, 0x80, &wide("C:\\A.TXT"));
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLE32.dll",
            &[
                "CoInitialize",
                "CreateFileMoniker",
                "CreateItemMoniker",
                "GetRunningObjectTable",
            ],
        ),
        (
            "OLEAUT32.dll",
            &[
                "RegisterActiveObject",
                "RevokeActiveObject",
                "GetActiveObject",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        use Arg::{Imm, Var};
        let (register, revoke, get) = (l.import(5), l.import(6), l.import(7));
        let clsid = l.at(0x60);
        a.xor(ebx, ebx)?;
        // Before CoInitialize: CO_E_NOTINITIALIZED, and `found` as it
        // was. A failure here, and of a revoke of a cookie the table
        // doesn't have, is carried by ESI to the end.
        a.xor(esi, esi)?;
        a.mov(l.var(0xB4), 1)?;
        call(a, get, &[clsid, 0, l.at(0xB4)])?;
        let mut uninit = a.create_label();
        let mut uninit_bad = a.create_label();
        a.cmp(eax, CO_E_NOTINITIALIZED)?;
        a.jne(uninit_bad)?;
        a.cmp(l.var(0xB4), 1)?;
        a.je(uninit)?;
        a.set_label(&mut uninit_bad)?;
        a.inc(esi)?;
        a.set_label(&mut uninit)?;
        // RegisterActiveObject fails as well, before it looks at the
        // object, which the path stands in for.
        call(a, register, &[l.at(0x80), clsid, 0, l.at(0xAC)])?;
        let mut uninit_register = a.create_label();
        a.cmp(eax, CO_E_NOTINITIALIZED)?;
        a.je(uninit_register)?;
        a.inc(esi)?;
        a.set_label(&mut uninit_register)?;
        // RevokeActiveObject too, and GetRunningObjectTable, which
        // writes 0 for the table.
        call(a, revoke, &[1, 0])?;
        let mut uninit_revoke = a.create_label();
        a.cmp(eax, CO_E_NOTINITIALIZED)?;
        a.je(uninit_revoke)?;
        a.inc(esi)?;
        a.set_label(&mut uninit_revoke)?;
        a.mov(l.var(0xA8), 1)?;
        call(a, l.import(4), &[0, l.at(0xA8)])?;
        let mut uninit_table = a.create_label();
        let mut uninit_table_bad = a.create_label();
        a.cmp(eax, CO_E_NOTINITIALIZED)?;
        a.jne(uninit_table_bad)?;
        a.cmp(l.var(0xA8), 0)?;
        a.je(uninit_table)?;
        a.set_label(&mut uninit_table_bad)?;
        a.inc(esi)?;
        a.set_label(&mut uninit_table)?;
        call(a, l.import(1), &[0])?;
        call(a, l.import(2), &[l.at(0x80), l.at(0xA0)])?;
        call(a, l.import(3), &[l.at(0), l.at(4), l.at(0xA4)])?;
        call(a, l.import(4), &[0, l.at(0xA8)])?;
        // RevokeActiveObject of a cookie the table doesn't have.
        call(a, revoke, &[0, 0])?;
        let mut revoke_none = a.create_label();
        a.cmp(eax, E_INVALIDARG)?;
        a.je(revoke_none)?;
        a.inc(esi)?;
        a.set_label(&mut revoke_none)?;
        // GetActiveObject(clsid, 0, &found) before it is registered.
        a.mov(l.var(0xB4), 1)?;
        call(a, get, &[clsid, 0, l.at(0xB4)])?;
        check_eax(a, MK_E_UNAVAILABLE, 0)?;
        // RegisterActiveObject(object, clsid, ACTIVEOBJECT_STRONG,
        // &cookie), and the table has it under the item moniker.
        a.push(l.at(0xAC))?;
        a.push(0)?;
        a.push(clsid)?;
        a.push(l.var(0xA0))?;
        a.call(register)?;
        check_eax(a, 0, 1)?;
        call_with(a, l.at(0xA8), 6, &[Var(l.var(0xA4)), Imm(l.at(0xB4))])?;
        check_same(a, l.var(0xB4), l.var(0xA0), 2)?;
        call_method(a, l.at(0xB4), 2, &[])?;
        // GetActiveObject gives the object itself.
        call(a, get, &[clsid, 0, l.at(0xB4)])?;
        check_same(a, l.var(0xB4), l.var(0xA0), 3)?;
        call_method(a, l.at(0xB4), 2, &[])?;
        // Once more, weakly: the class had an object already.
        a.push(l.at(0xB0))?;
        a.push(1)?;
        a.push(clsid)?;
        a.push(l.var(0xA0))?;
        a.call(register)?;
        check_eax(a, MK_S_MONIKERALREADYREGISTERED, 4)?;
        // RevokeActiveObject(cookie, 0), then the same cookie again.
        a.push(0)?;
        a.push(l.var(0xAC))?;
        a.call(revoke)?;
        check_eax(a, 0, 5)?;
        a.push(0)?;
        a.push(l.var(0xAC))?;
        a.call(revoke)?;
        let mut revoked = a.create_label();
        a.cmp(eax, E_INVALIDARG)?;
        a.je(revoked)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut revoked)?;
        a.push(0)?;
        a.push(l.var(0xB0))?;
        a.call(revoke)?;
        check_eax(a, 0, 6)?;
        // Gone, and the table's references with it: the program's
        // Release is the last.
        call(a, get, &[clsid, 0, l.at(0xB4)])?;
        let mut gone = a.create_label();
        a.cmp(eax, MK_E_UNAVAILABLE)?;
        a.je(gone)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut gone)?;
        check_var(a, l.var(0xB4), 0, 7)?;
        call_method(a, l.at(0xA0), 2, &[])?;
        let mut last = a.create_label();
        a.test(eax, eax)?;
        a.je(last)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut last)?;
        let mut init_ok = a.create_label();
        a.test(esi, esi)?;
        a.je(init_ok)?;
        a.xor(ebx, ebx)?;
        a.set_label(&mut init_ok)?;
        // 0 when every check passed: a call of a function the built-in
        // Windows doesn't have ends the program with FF.
        a.xor(ebx, 0xFF)?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("active_object", core, &code);
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0, "{core:?}: {}", printed(&cpu));
    }
}

/// An IRecordInfo of a record type of a type library: its size, a
/// RecordCopy, GetField and PutField by the field's name, PutField
/// changing a VT_I2 to the field's VT_I4, an array of such records that
/// keeps it, and a VARIANT of VT_RECORD copied and cleared. The VT_I2 is
/// -1, so a copy of its bytes without the change (FFFF) fails the check.
/// The library is the probe's of fixtures/probe-safearray-records,
/// written by Windows 98 SE's CreateTypeLib2: its type 0 is `Inner`, an
/// I4 `x` and a BSTR `t` at offsets 0 and 4, with a GUID, which
/// GetRecordInfoFromTypeInfo needs.
#[test]
fn a_record_info_copies_and_changes_a_typelib_record() {
    const VT_I2: i32 = 2;
    const VT_I4: i32 = 3;
    const VT_RECORD: i32 = 36;
    const INVOKE_PROPERTYPUT: i32 = 4;
    // 0x00: the library's path, 0x40: ITypeLib, 0x44: ITypeInfo, 0x48:
    // IRecordInfo, 0x4C: the size, 0x50: a record (3, NULL), 0x60: a
    // record of zeros, 0x70: the VARIANT GetField fills, 0x80: "x",
    // 0x90: a VARIANT of VT_I2 -1, 0xA0: "x", 0xB0: the bounds (2 from
    // 0), 0xB8: the array, 0xBC: its IRecordInfo, 0xC0: a VARIANT of
    // VT_RECORD of the record, 0xD0: its copy.
    let mut data = vec![0u8; 0xE0];
    put(&mut data, 0x00, &wide("C:\\RDTEST.TLB"));
    put(&mut data, 0x50, &[3, 0, 0, 0, 0, 0, 0, 0]);
    put(&mut data, 0x80, &wide("x"));
    put(
        &mut data,
        0x90,
        &[VT_I2 as u8, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF],
    );
    put(&mut data, 0xA0, &wide("x"));
    put(&mut data, 0xB0, &[2, 0, 0, 0, 0, 0, 0, 0]);
    put(&mut data, 0xC0, &[VT_RECORD as u8]);
    let imports: &[(&str, &[&str])] = &[
        ("KERNEL32.dll", &["ExitProcess"]),
        (
            "OLEAUT32.dll",
            &[
                "LoadTypeLib",
                "GetRecordInfoFromTypeInfo",
                "SafeArrayCreateEx",
                "SafeArrayGetRecordInfo",
                "SafeArrayDestroy",
                "VariantCopy",
                "VariantClear",
            ],
        ),
    ];
    let code = program(imports, &data, |a, l| {
        a.xor(ebx, ebx)?;
        call(a, l.import(1), &[l.at(0), l.at(0x40)])?;
        // ITypeLib::GetTypeInfo(0).
        call_method(a, l.at(0x40), 4, &[0, l.at(0x44)])?;
        a.push(l.at(0x48))?;
        a.push(l.var(0x44))?;
        a.call(l.import(2))?;
        check_eax(a, 0, 0)?;
        // GetSize.
        call_method(a, l.at(0x48), 8, &[l.at(0x4C)])?;
        check_var(a, l.var(0x4C), 8, 1)?;
        // RecordCopy(the record, the zeros).
        call_method(a, l.at(0x48), 5, &[l.at(0x50), l.at(0x60)])?;
        check_var(a, l.var(0x60), 3, 2)?;
        // GetField(the record, "x").
        call_method(a, l.at(0x48), 10, &[l.at(0x50), l.at(0x80), l.at(0x70)])?;
        check_var(a, l.var(0x70), VT_I4, 3)?;
        check_var(a, l.var(0x78), 3, 4)?;
        // PutField(INVOKE_PROPERTYPUT, the copy, "x", VT_I2 -1).
        call_method(
            a,
            l.at(0x48),
            12,
            &[INVOKE_PROPERTYPUT, l.at(0x60), l.at(0xA0), l.at(0x90)],
        )?;
        check_var(a, l.var(0x60), -1, 5)?;
        // SafeArrayCreateEx(VT_RECORD, 1, bounds, the IRecordInfo).
        a.push(l.var(0x48))?;
        a.push(l.at(0xB0))?;
        a.push(1)?;
        a.push(VT_RECORD)?;
        a.call(l.import(3))?;
        a.mov(l.var(0xB8), eax)?;
        a.mov(eax, l.var(0xB8))?;
        a.push(l.at(0xBC))?;
        a.push(eax)?;
        a.call(l.import(4))?;
        a.mov(eax, l.var(0xBC))?;
        a.cmp(eax, l.var(0x48))?;
        let mut other = a.create_label();
        a.jne(other)?;
        // The elements are the record's size.
        a.mov(eax, l.var(0xB8))?;
        a.mov(eax, dword_ptr(eax + 4))?;
        check_eax(a, 8, 6)?;
        a.set_label(&mut other)?;
        a.push(l.var(0xB8))?;
        a.call(l.import(5))?;
        check_eax(a, 0, 7)?;
        // VariantCopy of a VARIANT of VT_RECORD copies the record into a
        // block of its own, and VariantClear lets the copy go. The exit
        // code has no bits left, so each of these clears bit 7 when it
        // fails.
        let mut failed = a.create_label();
        let mut done = a.create_label();
        a.mov(l.var(0xC8), l.at(0x50))?;
        a.mov(eax, l.var(0x48))?;
        a.mov(l.var(0xCC), eax)?;
        call(a, l.import(6), &[l.at(0xD0), l.at(0xC0)])?;
        a.test(eax, eax)?;
        a.jne(failed)?;
        a.mov(eax, l.var(0xD8))?;
        a.cmp(eax, l.at(0x50))?;
        a.je(failed)?;
        a.cmp(dword_ptr(eax), 3)?;
        a.jne(failed)?;
        call(a, l.import(7), &[l.at(0xD0)])?;
        a.test(eax, eax)?;
        a.je(done)?;
        a.set_label(&mut failed)?;
        a.and(ebx, 0x7F)?;
        a.set_label(&mut done)?;
        // Release the IRecordInfo SafeArrayGetRecordInfo added, and ours.
        call_method(a, l.at(0xBC), 2, &[])?;
        call_method(a, l.at(0x48), 2, &[])?;
        exit(a, l.import(0))
    });
    for core in CORES {
        let mut cpu = machine("record_info", core, &code);
        fs::write(
            "target/test_win32_com_server/record_info/RDTEST.TLB",
            include_bytes!("../../fixtures/probe-safearray-records/r-win98se.tlb"),
        )
        .unwrap();
        run_to_exit(&mut cpu);
        assert_eq!(cpu.errorlevel, 0xFF, "{core:?}: {}", printed(&cpu));
    }
}
