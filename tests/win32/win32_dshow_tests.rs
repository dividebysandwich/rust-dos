//! The built-in Windows' DirectShow: Win32 programs made here with
//! rust-dos-pe's builder make a filter graph and play a movie with it,
//! and read a movie's pictures through amstream's multimedia streams into
//! a DirectDraw surface, as Magic & Mayhem does. The results are those
//! Windows 98 SE's QUARTZ.DLL and AMSTREAM.DLL give.

use iced_x86::code_asm::*;
use rust_dos::cpu::{Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::path::PathBuf;

const BASE: u32 = 0x40_0000;

/// Where a test program's data and imports are, for its code.
struct Layout {
    data: u32,
    iat: Vec<u32>,
}

impl Layout {
    fn at(&self, offset: u32) -> u64 {
        (self.data + offset) as u64
    }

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
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(code_rva);
    b.build()
}

/// A machine with the program as T.EXE and `files` next to it.
fn machine(test: &str, program: Vec<u8>, files: &[(&str, Vec<u8>)]) -> Box<Cpu> {
    let base = PathBuf::from("target/test_win32_dshow").join(test);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("T.EXE"), program).unwrap();
    for (name, bytes) in files {
        fs::write(base.join(name), bytes).unwrap();
    }
    let mut cpu = Cpu::new(base);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

/// What the program and the system printed.
fn printed(cpu: &Cpu) -> String {
    let console = cpu.host_console.as_ref().unwrap();
    let mut text = console.stdout.clone();
    text.extend(&console.stderr);
    String::from_utf8_lossy(&text).into_owned()
}

/// Run the program to its end; its exit code.
fn run(cpu: &mut Cpu) -> u8 {
    for _ in 0..50_000 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        if run_batch(cpu, &mut NoHook, false) == StopReason::ShellReloaded {
            crate::assert_ended_by_itself(cpu);
            return cpu.errorlevel;
        }
    }
    panic!("the program didn't end");
}

/// An argument of a call.
#[derive(Clone, Copy)]
enum Arg {
    Imm(u32),
    /// The address of a place in the data.
    Ptr(u32),
    /// The number at a place in the data.
    Val(u32),
}
use Arg::{Imm, Ptr, Val};

fn push(a: &mut CodeAssembler, l: &Layout, args: &[Arg]) -> Result<(), IcedError> {
    for arg in args.iter().rev() {
        match *arg {
            Imm(v) => a.push(v as i32)?,
            Ptr(at) => a.push(l.at(at) as i32)?,
            Val(at) => a.push(dword_ptr(l.at(at)))?,
        }
    }
    Ok(())
}

/// End with exit code `step` unless EAX is `want`.
fn expect(a: &mut CodeAssembler, fail: CodeLabel, step: u32, want: u32) -> Result<(), IcedError> {
    a.mov(ebx, step)?;
    a.cmp(eax, want as i32)?;
    a.jne(fail)
}

/// Call the import `import` with `args`; its result must be `want`.
fn call(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: CodeLabel,
    step: u32,
    import: usize,
    args: &[Arg],
    want: u32,
) -> Result<(), IcedError> {
    push(a, l, args)?;
    a.call(l.import(import))?;
    expect(a, fail, step, want)
}

/// Call method `offset` of the object whose pointer is at `object` in the
/// data, with `args`, leaving its result in EAX.
fn invoke(
    a: &mut CodeAssembler,
    l: &Layout,
    (object, offset): (u32, i32),
    args: &[Arg],
) -> Result<(), IcedError> {
    push(a, l, args)?;
    a.mov(eax, dword_ptr(l.at(object)))?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + offset))
}

/// Call a method as `invoke` does; its result must be `want`.
fn method(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: CodeLabel,
    step: u32,
    target: (u32, i32),
    args: &[Arg],
    want: u32,
) -> Result<(), IcedError> {
    invoke(a, l, target, args)?;
    expect(a, fail, step, want)
}

/// The end: exit code `code`, or the step that failed.
fn exit(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: &mut CodeLabel,
    code: Arg,
) -> Result<(), IcedError> {
    push(a, l, &[code])?;
    a.call(l.import(EXIT))?;
    a.set_label(fail)?;
    a.push(ebx)?;
    a.call(l.import(EXIT))?;
    a.int3()
}

const IMPORTS: &[(&str, &[&str])] = &[
    (
        "KERNEL32.dll",
        &["ExitProcess", "WaitForSingleObject", "Sleep"],
    ),
    ("OLE32.dll", &["CoInitialize", "CoCreateInstance"]),
];
const EXIT: usize = 0;
const WAIT: usize = 1;
const SLEEP: usize = 2;
const CO_INITIALIZE: usize = 3;
const CO_CREATE: usize = 4;

const S_OK: u32 = 0;
const E_NOINTERFACE: u32 = 0x8000_4002;
const MS_S_ENDOFSTREAM: u32 = 0x0004_0003;
const MS_E_NOTRUNNING: u32 = 0x8004_040A;

/// A GUID's bytes.
const fn guid(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> [u8; 16] {
    let a = d1.to_le_bytes();
    let b = d2.to_le_bytes();
    let c = d3.to_le_bytes();
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d4[0], d4[1], d4[2], d4[3], d4[4], d4[5],
        d4[6], d4[7],
    ]
}

const fn quartz(d1: u32) -> [u8; 16] {
    guid(
        d1,
        0x0AD4,
        0x11CE,
        [0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70],
    )
}

const fn amstream(d1: u32, d2: u16) -> [u8; 16] {
    guid(
        d1,
        d2,
        0x11D0,
        [0x8F, 0xDE, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D],
    )
}

const CLSID_FILTER_GRAPH: [u8; 16] = guid(
    0xE436_EBB3,
    0x524F,
    0x11CE,
    [0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70],
);
const IID_IGRAPH_BUILDER: [u8; 16] = quartz(0x56A8_68A9);
const IID_IMEDIA_CONTROL: [u8; 16] = quartz(0x56A8_68B1);
const IID_IMEDIA_EVENT: [u8; 16] = quartz(0x56A8_68B6);
const CLSID_AM_MULTI_MEDIA_STREAM: [u8; 16] = guid(
    0x49C4_7CE5,
    0x9BA4,
    0x11D0,
    [0x82, 0x12, 0x00, 0xC0, 0x4F, 0xC3, 0x2C, 0x45],
);
const IID_IAM_MULTI_MEDIA_STREAM: [u8; 16] = amstream(0xBEBE_595C, 0x9A6F);
const IID_IDIRECT_DRAW_MEDIA_STREAM: [u8; 16] = amstream(0xF410_4FCE, 0x9A70);
const MSPID_PRIMARY_VIDEO: [u8; 16] = guid(
    0xA35F_F56A,
    0x9FDA,
    0x11D0,
    [0x8F, 0xDF, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D],
);

// The places in the programs' data.
const G_CLSID_GRAPH: u32 = 0x00;
const G_IID_GRAPH: u32 = 0x10;
const G_IID_CONTROL: u32 = 0x20;
const G_IID_EVENT: u32 = 0x30;
const G_CLSID_MMS: u32 = 0x40;
const G_IID_MMS: u32 = 0x50;
const G_IID_DDSTREAM: u32 = 0x60;
const G_VIDEO: u32 = 0x70;
const GRAPH: u32 = 0x100;
const CONTROL: u32 = 0x104;
const EVENT: u32 = 0x108;
const MMS: u32 = 0x10C;
const STREAM: u32 = 0x110;
const DDSTREAM: u32 = 0x114;
const SAMPLE: u32 = 0x118;
const SURFACE: u32 = 0x11C;
const VALUE: u32 = 0x120;
const COUNT: u32 = 0x128;
const PARAM1: u32 = 0x12C;
const PARAM2: u32 = 0x130;
const HANDLE: u32 = 0x134;
const FILE: u32 = 0x140;
const RECT: u32 = 0x180;
const FORMAT: u32 = 0x200;
const LOCKED: u32 = 0x280;
const SIZE: usize = 0x400;

fn data() -> Vec<u8> {
    let mut d = vec![0u8; SIZE];
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(G_CLSID_GRAPH, &CLSID_FILTER_GRAPH);
    put(G_IID_GRAPH, &IID_IGRAPH_BUILDER);
    put(G_IID_CONTROL, &IID_IMEDIA_CONTROL);
    put(G_IID_EVENT, &IID_IMEDIA_EVENT);
    put(G_CLSID_MMS, &CLSID_AM_MULTI_MEDIA_STREAM);
    put(G_IID_MMS, &IID_IAM_MULTI_MEDIA_STREAM);
    put(G_IID_DDSTREAM, &IID_IDIRECT_DRAW_MEDIA_STREAM);
    put(G_VIDEO, &MSPID_PRIMARY_VIDEO);
    let name: Vec<u8> = "CLIP.AVI\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put(FILE, &name);
    // A DDSURFACEDESC with DDSD_PIXELFORMAT: 32-bit RGB (DDPF_RGB).
    put(FORMAT, &108u32.to_le_bytes());
    put(FORMAT + 4, &0x1000u32.to_le_bytes());
    put(FORMAT + 72, &32u32.to_le_bytes());
    put(FORMAT + 76, &0x40u32.to_le_bytes());
    put(FORMAT + 84, &32u32.to_le_bytes());
    put(FORMAT + 88, &0xFF_0000u32.to_le_bytes());
    put(FORMAT + 92, &0xFF00u32.to_le_bytes());
    put(FORMAT + 96, &0xFFu32.to_le_bytes());
    put(LOCKED, &108u32.to_le_bytes());
    d
}

/// A movie of twelve 32 by 32 pictures at 25 a second, uncompressed
/// 24-bit, with an index: six red, then six blue.
fn clip() -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, id: &[u8], data: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    let le = |v: u32| v.to_le_bytes();
    let mut strh = vec![0; 56];
    strh[..4].copy_from_slice(b"vids");
    strh[20..24].copy_from_slice(&le(1));
    strh[24..28].copy_from_slice(&le(25));
    strh[32..36].copy_from_slice(&le(12));
    let mut bih = vec![0; 40];
    bih[..4].copy_from_slice(&le(40));
    bih[4..8].copy_from_slice(&le(32));
    bih[8..12].copy_from_slice(&le(32));
    bih[12..16].copy_from_slice(&[1, 0, 24, 0]);
    let mut strl = b"strl".to_vec();
    chunk(&mut strl, b"strh", &strh);
    chunk(&mut strl, b"strf", &bih);
    let mut hdrl = b"hdrl".to_vec();
    chunk(&mut hdrl, b"avih", &[0; 56]);
    chunk(&mut hdrl, b"LIST", &strl);
    let mut movi = b"movi".to_vec();
    let mut idx1 = Vec::new();
    for n in 0..12 {
        let px: [u8; 3] = if n < 6 { [0, 0, 255] } else { [255, 0, 0] };
        idx1.extend_from_slice(b"00db");
        idx1.extend_from_slice(&le(0x10));
        idx1.extend_from_slice(&le(movi.len() as u32));
        idx1.extend_from_slice(&le(32 * 32 * 3));
        chunk(&mut movi, b"00db", &px.repeat(32 * 32));
    }
    let mut body = b"AVI ".to_vec();
    chunk(&mut body, b"LIST", &hdrl);
    chunk(&mut body, b"LIST", &movi);
    chunk(&mut body, b"idx1", &idx1);
    let mut out = Vec::new();
    chunk(&mut out, b"RIFF", &body);
    out
}

// Methods, as vtable offsets.
const QUERY_INTERFACE: i32 = 0;
const RELEASE: i32 = 8;
const GRAPH_RENDER_FILE: i32 = 52;
const CONTROL_RUN: i32 = 28;
const EVENT_GET_EVENT_HANDLE: i32 = 28;
const EVENT_GET_EVENT: i32 = 32;
const EVENT_WAIT_FOR_COMPLETION: i32 = 36;
const MMS_GET_MEDIA_STREAM: i32 = 16;
const MMS_SET_STATE: i32 = 28;
const MMS_INITIALIZE: i32 = 48;
const MMS_ADD_MEDIA_STREAM: i32 = 60;
const MMS_OPEN_FILE: i32 = 64;
const DDSTREAM_SET_FORMAT: i32 = 40;
const DDSTREAM_CREATE_SAMPLE: i32 = 52;
const DDSTREAM_GET_TIME_PER_FRAME: i32 = 56;
const SAMPLE_UPDATE: i32 = 24;
const SAMPLE_GET_SURFACE: i32 = 32;
const SURFACE_LOCK: i32 = 100;
const SURFACE_UNLOCK: i32 = 128;

/// Magic & Mayhem's check for DirectShow: a filter graph, released at
/// once; and then a graph that plays a movie to its end.
#[test]
fn a_filter_graph_plays_a_movie_to_its_end() {
    let exe = program(IMPORTS, &data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        method(a, l, fail, 3, (GRAPH, RELEASE), &[], 0)?;
        call(a, l, fail, 4, CO_CREATE, &args, S_OK)?;
        // A graph isn't a multimedia stream.
        let args = [Ptr(G_IID_MMS), Ptr(MMS)];
        method(
            a,
            l,
            fail,
            5,
            (GRAPH, QUERY_INTERFACE),
            &args,
            E_NOINTERFACE,
        )?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 6, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 7, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(G_IID_EVENT), Ptr(EVENT)];
        method(a, l, fail, 8, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 9, (CONTROL, CONTROL_RUN), &[], S_FALSE)?;
        // EC_COMPLETE, within the five seconds.
        let args = [Imm(5000), Ptr(VALUE)];
        method(
            a,
            l,
            fail,
            10,
            (EVENT, EVENT_WAIT_FOR_COMPLETION),
            &args,
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 11, 1)?;
        method(a, l, fail, 12, (EVENT, RELEASE), &[], 2)?;
        method(a, l, fail, 13, (CONTROL, RELEASE), &[], 1)?;
        method(a, l, fail, 14, (GRAPH, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// A program that waits on the graph's event handle rather than in
/// WaitForCompletion: the multimedia thread sees the play's end, sets
/// the event, and GetEvent gives EC_COMPLETE. The program sleeps before
/// Run, as one that pumps its messages does, so that the multimedia
/// thread has gone to sleep with nothing to do: Run must wake it.
#[test]
fn a_running_graph_sets_its_event_at_the_end() {
    let exe = program(IMPORTS, &data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(G_IID_EVENT), Ptr(EVENT)];
        method(a, l, fail, 5, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(HANDLE)];
        method(a, l, fail, 6, (EVENT, EVENT_GET_EVENT_HANDLE), &args, S_OK)?;
        push(a, l, &[Imm(100)])?;
        a.call(l.import(SLEEP))?;
        method(a, l, fail, 7, (CONTROL, CONTROL_RUN), &[], S_FALSE)?;
        // WAIT_OBJECT_0 within the five seconds: the clip is 480 ms.
        call(a, l, fail, 8, WAIT, &[Val(HANDLE), Imm(5000)], 0)?;
        let args = [Ptr(COUNT), Ptr(PARAM1), Ptr(PARAM2), Imm(0)];
        method(a, l, fail, 9, (EVENT, EVENT_GET_EVENT), &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(COUNT)))?;
        expect(a, fail, 10, 1)?;
        method(a, l, fail, 11, (EVENT, RELEASE), &[], 2)?;
        method(a, l, fail, 12, (CONTROL, RELEASE), &[], 1)?;
        method(a, l, fail, 13, (GRAPH, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-event", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// A program that ends while its graph plays, without releasing it: the
/// process's objects, device and window go with it.
#[test]
fn a_program_can_end_while_its_graph_plays() {
    let exe = program(IMPORTS, &data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        push(a, l, &[Imm(100)])?;
        a.call(l.import(SLEEP))?;
        method(a, l, fail, 5, (CONTROL, CONTROL_RUN), &[], S_FALSE)?;
        push(a, l, &[Imm(100)])?;
        a.call(l.import(SLEEP))?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-exit", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// What IMediaControl answers, as on Windows 98 SE
/// (fixtures/probe-dshow-run): a graph without filters neither runs nor
/// pauses, and a stopped one with a movie answers S_FALSE, as its renderers
/// aren't ready yet. Flying Heroes gives its movies up when Run answers
/// S_OK. GetState with a timeout waits for the renderers of a pause.
#[test]
fn a_stopped_graph_answers_that_it_gets_ready() {
    const VFW_S_STATE_INTERMEDIATE: u32 = 0x0004_0237;
    let exe = program(IMPORTS, &data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        // Another graph, with the movie if `file`.
        let graph = |a: &mut CodeAssembler, step: u32, file: bool| {
            let args = [
                Ptr(G_CLSID_GRAPH),
                Imm(0),
                Imm(1),
                Ptr(G_IID_GRAPH),
                Ptr(GRAPH),
            ];
            call(a, l, fail, step, CO_CREATE, &args, S_OK)?;
            let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
            method(a, l, fail, step, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
            if file {
                let args = [Ptr(FILE), Imm(0)];
                method(a, l, fail, step, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
            }
            Ok::<_, IcedError>(())
        };
        let control = |a: &mut CodeAssembler, step: u32, call: i32, answer: u32| {
            method(a, l, fail, step, (CONTROL, call), &[], answer)
        };
        // GetState with the timeout `wait`: its answer and the state.
        let state = |a: &mut CodeAssembler, step: u32, wait: u32, answer: u32, state: u32| {
            let args = [Imm(wait), Ptr(VALUE)];
            let get_state = (CONTROL, CONTROL_GET_STATE);
            method(a, l, fail, step, get_state, &args, answer)?;
            a.mov(eax, dword_ptr(l.at(VALUE)))?;
            expect(a, fail, step + 1, state)
        };
        let sleep = |a: &mut CodeAssembler, ms: u32| {
            push(a, l, &[Imm(ms)])?;
            a.call(l.import(SLEEP))
        };
        // Nothing in the graph.
        graph(a, 2, false)?;
        control(a, 10, CONTROL_RUN, E_NOINTERFACE)?;
        control(a, 11, CONTROL_PAUSE, E_NOINTERFACE)?;
        state(a, 12, 0, S_OK, 0)?;
        control(a, 14, CONTROL_STOP_WHEN_READY, E_NOINTERFACE)?;
        // Paused from its stop, and run once the pause is over.
        graph(a, 19, true)?;
        control(a, 20, CONTROL_PAUSE, S_FALSE)?;
        state(a, 21, 0, VFW_S_STATE_INTERMEDIATE, 1)?;
        state(a, 23, 2000, S_OK, 1)?;
        control(a, 25, CONTROL_RUN, S_OK)?;
        state(a, 26, 0, S_OK, 2)?;
        control(a, 28, CONTROL_STOP, S_OK)?;
        state(a, 29, 0, S_OK, 0)?;
        // Run again, a film without sound is ready at once.
        control(a, 31, CONTROL_RUN, S_FALSE)?;
        state(a, 32, 0, S_OK, 2)?;
        control(a, 34, CONTROL_RUN, S_OK)?;
        // Run from its stop, which GetState calls intermediate for longer.
        graph(a, 39, true)?;
        control(a, 40, CONTROL_RUN, S_FALSE)?;
        state(a, 41, 0, VFW_S_STATE_INTERMEDIATE, 2)?;
        sleep(a, 10)?;
        state(a, 43, 0, VFW_S_STATE_INTERMEDIATE, 2)?;
        sleep(a, 100)?;
        state(a, 45, 0, S_OK, 2)?;
        control(a, 47, CONTROL_PAUSE, S_OK)?;
        state(a, 48, 0, S_OK, 1)?;
        // A Pause before the first one is over doesn't start it again.
        graph(a, 50, true)?;
        control(a, 51, CONTROL_PAUSE, S_FALSE)?;
        for (step, ms, answer) in [(52, 1, S_FALSE), (53, 9, S_OK)] {
            sleep(a, ms)?;
            control(a, step, CONTROL_PAUSE, answer)?;
        }
        // Another Run right away, and one after a GetState with a timeout,
        // which waits for the renderers and still says intermediate.
        graph(a, 54, true)?;
        control(a, 55, CONTROL_RUN, S_FALSE)?;
        control(a, 56, CONTROL_RUN, S_FALSE)?;
        state(a, 57, u32::MAX, VFW_S_STATE_INTERMEDIATE, 2)?;
        control(a, 59, CONTROL_RUN, S_OK)?;
        state(a, 60, 0, S_OK, 2)?;
        // A pause is over within the shortest timeout, and the graph then
        // stops at once.
        graph(a, 62, true)?;
        control(a, 63, CONTROL_PAUSE, S_FALSE)?;
        state(a, 64, 1, S_OK, 1)?;
        control(a, 66, CONTROL_STOP_WHEN_READY, S_OK)?;
        state(a, 67, 0, S_OK, 0)?;
        // Stopped once it is ready, and stopped at once.
        graph(a, 70, true)?;
        control(a, 71, CONTROL_STOP_WHEN_READY, S_FALSE)?;
        state(a, 72, 0, VFW_S_STATE_INTERMEDIATE, 0)?;
        state(a, 74, 2000, VFW_S_STATE_INTERMEDIATE, 0)?;
        control(a, 76, CONTROL_STOP, S_OK)?;
        state(a, 77, 0, S_OK, 0)?;
        // The same for a graph whose pause isn't over.
        graph(a, 80, true)?;
        control(a, 81, CONTROL_PAUSE, S_FALSE)?;
        control(a, 82, CONTROL_STOP_WHEN_READY, S_FALSE)?;
        state(a, 83, 0, VFW_S_STATE_INTERMEDIATE, 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-answers", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// Lock the sample's surface and leave its first pixel in EAX.
fn first_pixel(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: CodeLabel,
    step: u32,
) -> Result<(), IcedError> {
    // DDLOCK_WAIT.
    let args = [Imm(0), Ptr(LOCKED), Imm(1), Imm(0)];
    method(a, l, fail, step, (SURFACE, SURFACE_LOCK), &args, S_OK)?;
    let args = [Imm(0)];
    method(a, l, fail, step + 1, (SURFACE, SURFACE_UNLOCK), &args, S_OK)?;
    a.mov(eax, dword_ptr(l.at(LOCKED + 36)))?;
    a.mov(eax, dword_ptr(eax))?;
    a.and(eax, 0xFF_FFFF)
}

/// Magic & Mayhem's movies: a multimedia stream of the file's pictures,
/// each update one of them in the sample's DirectDraw surface, at its
/// time, until the end of the stream.
#[test]
fn a_multimedia_stream_gives_each_picture_at_its_time() {
    let exe = program(IMPORTS, &data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 3, (MMS, MMS_INITIALIZE), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 5, (MMS, MMS_OPEN_FILE), &args, S_OK)?;
        let args = [Ptr(G_VIDEO), Ptr(STREAM)];
        method(a, l, fail, 6, (MMS, MMS_GET_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(G_IID_DDSTREAM), Ptr(DDSTREAM)];
        method(a, l, fail, 7, (STREAM, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(FORMAT), Imm(0)];
        method(a, l, fail, 8, (DDSTREAM, DDSTREAM_SET_FORMAT), &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0), Ptr(SAMPLE)];
        method(
            a,
            l,
            fail,
            9,
            (DDSTREAM, DDSTREAM_CREATE_SAMPLE),
            &args,
            S_OK,
        )?;
        let args = [Ptr(SURFACE), Ptr(RECT)];
        method(a, l, fail, 10, (SAMPLE, SAMPLE_GET_SURFACE), &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(RECT + 8)))?;
        expect(a, fail, 11, 32)?;
        // 40 ms a picture, in 100-nanosecond units.
        let args = [Ptr(VALUE)];
        method(
            a,
            l,
            fail,
            12,
            (DDSTREAM, DDSTREAM_GET_TIME_PER_FRAME),
            &args,
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 13, 400_000)?;
        // Not before the stream runs.
        let update = [Imm(0), Imm(0), Imm(0), Imm(0)];
        method(
            a,
            l,
            fail,
            14,
            (SAMPLE, SAMPLE_UPDATE),
            &update,
            MS_E_NOTRUNNING,
        )?;
        method(a, l, fail, 15, (MMS, MMS_SET_STATE), &[Imm(1)], S_OK)?;
        // The first picture is red.
        method(a, l, fail, 16, (SAMPLE, SAMPLE_UPDATE), &update, S_OK)?;
        first_pixel(a, l, fail, 17)?;
        expect(a, fail, 19, 0xFF_0000)?;
        a.mov(dword_ptr(l.at(COUNT)), 1)?;
        // The rest, until the end.
        let mut next = a.create_label();
        let mut end = a.create_label();
        a.set_label(&mut next)?;
        invoke(a, l, (SAMPLE, SAMPLE_UPDATE), &update)?;
        a.cmp(eax, MS_S_ENDOFSTREAM as i32)?;
        a.je(end)?;
        expect(a, fail, 20, S_OK)?;
        a.inc(dword_ptr(l.at(COUNT)))?;
        a.jmp(next)?;
        a.set_label(&mut end)?;
        // The last is blue.
        first_pixel(a, l, fail, 21)?;
        expect(a, fail, 23, 0xFF)?;
        method(a, l, fail, 24, (SURFACE, RELEASE), &[], 1)?;
        method(a, l, fail, 25, (SAMPLE, RELEASE), &[], 0)?;
        method(a, l, fail, 26, (DDSTREAM, RELEASE), &[], 2)?;
        method(a, l, fail, 27, (STREAM, RELEASE), &[], 1)?;
        method(a, l, fail, 28, (MMS, RELEASE), &[], 0)?;
        // 100 and how many pictures it gave.
        a.add(dword_ptr(l.at(COUNT)), 100)?;
        exit(a, l, &mut fail, Val(COUNT))
    });
    let mut cpu = machine("stream", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 112, "{}", printed(&cpu));
}

/// Hell-Copter's film after the helicopter is shot down, which it opens by
/// a wrong name: a multimedia stream without a film makes samples all the
/// same, 100 by 100 or as large as SetFormat says, and their updates give
/// the end of the stream. The results are Windows 98 SE's
/// (`fixtures/probe-amstream-no-film`, and `probe-amstream-ddraw` for
/// SetFormat's size). The game calls the sample without a look at them.
#[test]
fn a_multimedia_stream_without_a_film_makes_samples_that_end() {
    const MMS_GET_DURATION: i32 = 36;
    const MMS_SEEK: i32 = 40;
    const MMS_GET_END_OF_STREAM_EVENT: i32 = 44;
    const MS_E_BUSY: u32 = 0x8004_0406;
    const MS_E_SAMPLEALLOC: u32 = 0x8004_0401;
    const VFW_E_NOT_FOUND: u32 = 0x8004_0216;
    const VFW_E_CANNOT_CONNECT: u32 = 0x8004_0217;
    const E_ACCESSDENIED: u32 = 0x8007_0005;
    const NAMES: u32 = 0x300;
    // A folder, a file that isn't a film, and ERROR_BAD_PATHNAME for an
    // empty name.
    let names = [
        (".", E_ACCESSDENIED),
        ("TEXT.AVI", VFW_E_CANNOT_CONNECT),
        ("", 0x8007_00A1),
    ];
    let mut data = data();
    for (k, (name, _)) in names.iter().enumerate() {
        for (i, c) in name.encode_utf16().enumerate() {
            let at = NAMES as usize + 0x20 * k + 2 * i;
            data[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
    }
    let exe = program(IMPORTS, &data, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let none = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 3, (MMS, MMS_INITIALIZE), &none, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        let open = (MMS, MMS_OPEN_FILE);
        method(a, l, fail, 5, open, &args, VFW_E_NOT_FOUND)?;
        for (k, &(_, result)) in names.iter().enumerate() {
            let k = k as u32;
            let args = [Ptr(NAMES + 0x20 * k), Imm(0)];
            method(a, l, fail, 40 + k, open, &args, result)?;
        }
        let args = [Ptr(G_VIDEO), Ptr(STREAM)];
        method(a, l, fail, 6, (MMS, MMS_GET_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(G_IID_DDSTREAM), Ptr(DDSTREAM)];
        method(a, l, fail, 7, (STREAM, QUERY_INTERFACE), &args, S_OK)?;

        let create = (DDSTREAM, DDSTREAM_CREATE_SAMPLE);
        let sample = [Imm(0), Imm(0), Imm(0), Ptr(SAMPLE)];
        method(a, l, fail, 8, create, &sample, S_OK)?;
        let get_surface = (SAMPLE, SAMPLE_GET_SURFACE);
        let surface = [Ptr(SURFACE), Ptr(RECT)];
        method(a, l, fail, 9, get_surface, &surface, S_OK)?;
        for (step, at) in [(10, 8), (11, 12)] {
            a.mov(eax, dword_ptr(l.at(RECT + at)))?;
            expect(a, fail, step, 100)?;
        }
        let update = (SAMPLE, SAMPLE_UPDATE);
        let args = [Imm(0), Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 12, update, &args, MS_E_NOTRUNNING)?;
        // Only a stopped stream gives its end-of-stream event.
        let end_event = (MMS, MMS_GET_END_OF_STREAM_EVENT);
        method(a, l, fail, 50, end_event, &[Ptr(HANDLE)], S_OK)?;
        method(a, l, fail, 13, (MMS, MMS_SET_STATE), &[Imm(1)], S_OK)?;
        method(a, l, fail, 52, end_event, &[Ptr(VALUE)], MS_E_BUSY)?;
        method(a, l, fail, 14, update, &args, MS_S_ENDOFSTREAM)?;
        method(a, l, fail, 15, update, &args, MS_S_ENDOFSTREAM)?;
        a.mov(dword_ptr(l.at(VALUE)), 5)?;
        let duration = (MMS, MMS_GET_DURATION);
        method(a, l, fail, 16, duration, &[Ptr(VALUE)], S_FALSE)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 17, 0)?;
        let args = [Imm(0), Imm(0)];
        method(a, l, fail, 18, (MMS, MMS_SEEK), &args, E_NOTIMPL)?;
        method(a, l, fail, 19, (MMS, MMS_SET_STATE), &[Imm(0)], S_OK)?;
        method(a, l, fail, 20, (SURFACE, RELEASE), &[], 1)?;
        method(a, l, fail, 21, (SAMPLE, RELEASE), &[], 0)?;

        // DDSD_HEIGHT and DDSD_WIDTH, beside the pixel format and alone.
        let sizes: [(u32, u32, u32, u32); 2] = [(22, 0x1006, 48, 24), (30, 6, 40, 20)];
        for (step, flags, width, height) in sizes {
            a.mov(dword_ptr(l.at(FORMAT + 4)), flags)?;
            a.mov(dword_ptr(l.at(FORMAT + 8)), height)?;
            a.mov(dword_ptr(l.at(FORMAT + 12)), width)?;
            let args = [Ptr(FORMAT), Imm(0)];
            let set_format = (DDSTREAM, DDSTREAM_SET_FORMAT);
            method(a, l, fail, step, set_format, &args, S_OK)?;
            method(a, l, fail, step + 1, create, &sample, S_OK)?;
            method(a, l, fail, step + 2, get_surface, &surface, S_OK)?;
            a.mov(eax, dword_ptr(l.at(RECT + 8)))?;
            expect(a, fail, step + 3, width)?;
            a.mov(eax, dword_ptr(l.at(RECT + 12)))?;
            expect(a, fail, step + 4, height)?;
            a.mov(dword_ptr(l.at(FORMAT + 8)), 16)?;
            method(a, l, fail, step + 7, set_format, &args, MS_E_SAMPLEALLOC)?;
            method(a, l, fail, step + 5, (SURFACE, RELEASE), &[], 1)?;
            method(a, l, fail, step + 6, (SAMPLE, RELEASE), &[], 0)?;
        }

        exit(a, l, &mut fail, Imm(0))
    });
    let text = b"This isn't a film.".to_vec();
    let mut cpu = machine("stream_no_film", exe, &[("TEXT.AVI", text)]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const IID_IBASIC_AUDIO: [u8; 16] = quartz(0x56A8_68B3);
const MSPID_PRIMARY_AUDIO: [u8; 16] = guid(
    0xA35F_F56B,
    0x9FDA,
    0x11D0,
    [0x8F, 0xDF, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D],
);
const AMMSF_ADDDEFAULTRENDERER: u32 = 0x1;
const MMS_GET_STATE: i32 = 24;
const MMS_GET_FILTER_GRAPH: i32 = 52;
const CONTROL_GET_STATE: i32 = 40;
const AUDIO_PUT_VOLUME: i32 = 28;
const AUDIO_GET_VOLUME: i32 = 32;
const AUDIO_PUT_BALANCE: i32 = 36;
const AUDIO_GET_BALANCE: i32 = 40;

// The places the tests of a multimedia stream's graph add to the data.
const G_AUDIO: u32 = 0x80;
const G_IID_AUDIO: u32 = 0x90;
const BASIC_AUDIO: u32 = 0x138;

fn stream_graph_data() -> Vec<u8> {
    let mut d = data();
    d[G_AUDIO as usize..G_AUDIO as usize + 16].copy_from_slice(&MSPID_PRIMARY_AUDIO);
    d[G_IID_AUDIO as usize..G_IID_AUDIO as usize + 16].copy_from_slice(&IID_IBASIC_AUDIO);
    d
}

/// UltraFighters' movies: a multimedia stream with a DirectDraw stream
/// for the pictures and the default audio renderer for the sound, opened
/// on a file, then GetFilterGraph and the graph's IBasicAudio. The graph
/// is the stream's own, which holds the renderer AddMediaStream added
/// (DirectShow's reference: AddMediaStream with AMMSF_ADDDEFAULTRENDERER
/// adds the DirectSound Renderer to the filter graph, and GetFilterGraph
/// gives the graph the stream manages), so the volume and the balance
/// are the renderer's: they are set, and read back.
#[test]
fn a_multimedia_streams_graph_sets_its_audio_renderers_volume() {
    let exe = program(IMPORTS, &stream_graph_data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 3, (MMS, MMS_INITIALIZE), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_AUDIO), Imm(AMMSF_ADDDEFAULTRENDERER), Imm(0)];
        method(a, l, fail, 5, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 6, (MMS, MMS_OPEN_FILE), &args, S_OK)?;
        let args = [Ptr(GRAPH)];
        method(a, l, fail, 7, (MMS, MMS_GET_FILTER_GRAPH), &args, S_OK)?;
        let args = [Ptr(G_IID_AUDIO), Ptr(BASIC_AUDIO)];
        method(a, l, fail, 8, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let target = (BASIC_AUDIO, AUDIO_PUT_VOLUME);
        method(a, l, fail, 9, target, &[Imm(0)], S_OK)?;
        method(a, l, fail, 10, target, &[Imm(-1000i32 as u32)], S_OK)?;
        let target = (BASIC_AUDIO, AUDIO_GET_VOLUME);
        method(a, l, fail, 11, target, &[Ptr(VALUE)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 12, -1000i32 as u32)?;
        let target = (BASIC_AUDIO, AUDIO_PUT_BALANCE);
        method(a, l, fail, 13, target, &[Imm(2500)], S_OK)?;
        let target = (BASIC_AUDIO, AUDIO_GET_BALANCE);
        method(a, l, fail, 14, target, &[Ptr(VALUE)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 15, 2500)?;
        // Out of range.
        let target = (BASIC_AUDIO, AUDIO_PUT_VOLUME);
        method(a, l, fail, 16, target, &[Imm(1)], E_INVALIDARG)?;
        // The stream runs and stops with them.
        method(a, l, fail, 17, (MMS, MMS_SET_STATE), &[Imm(1)], S_OK)?;
        method(a, l, fail, 18, (MMS, MMS_SET_STATE), &[Imm(0)], S_OK)?;
        // The stream and the program hold the graph.
        method(a, l, fail, 19, (BASIC_AUDIO, RELEASE), &[], 2)?;
        method(a, l, fail, 20, (GRAPH, RELEASE), &[], 1)?;
        method(a, l, fail, 21, (MMS, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("stream-graph-audio", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// IBasicAudio on a graph without an audio renderer: a new filter
/// graph, and a multimedia stream's graph without the default renderer.
/// Each of its methods returns E_NOTIMPL, the result DirectShow's
/// reference gives for put_Volume, get_Volume, put_Balance and
/// get_Balance when "the filter graph does not contain an audio
/// renderer filter".
#[test]
fn a_graph_without_an_audio_renderer_has_no_volume() {
    let exe = program(IMPORTS, &stream_graph_data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 3, CO_CREATE, &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_INITIALIZE), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 5, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        // The new graph, then the stream's, in CONTROL's place; how many
        // references each has left once IBasicAudio is let go.
        for (step, graph, left) in [(10, GRAPH, 1), (20, CONTROL, 2)] {
            if graph == CONTROL {
                let target = (MMS, MMS_GET_FILTER_GRAPH);
                method(a, l, fail, step, target, &[Ptr(CONTROL)], S_OK)?;
            }
            let args = [Ptr(G_IID_AUDIO), Ptr(BASIC_AUDIO)];
            method(a, l, fail, step + 1, (graph, QUERY_INTERFACE), &args, S_OK)?;
            let calls = [
                (AUDIO_PUT_VOLUME, Imm(0)),
                (AUDIO_GET_VOLUME, Ptr(VALUE)),
                (AUDIO_PUT_BALANCE, Imm(0)),
                (AUDIO_GET_BALANCE, Ptr(VALUE)),
            ];
            for (k, (offset, arg)) in (2..).zip(calls) {
                let target = (BASIC_AUDIO, offset);
                method(a, l, fail, step + k, target, &[arg], E_NOTIMPL)?;
            }
            method(a, l, fail, step + 6, (BASIC_AUDIO, RELEASE), &[], left)?;
        }
        method(a, l, fail, 30, (CONTROL, RELEASE), &[], 1)?;
        method(a, l, fail, 31, (MMS, RELEASE), &[], 0)?;
        method(a, l, fail, 32, (GRAPH, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-no-audio", exe, &[]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// The multimedia stream's graph is the one that runs it: IMediaControl
/// on the graph GetFilterGraph gives runs, pauses and stops the stream,
/// and the stream's SetState shows in the graph's state.
#[test]
fn a_multimedia_streams_graph_runs_and_stops_the_stream() {
    let exe = program(IMPORTS, &stream_graph_data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 3, (MMS, MMS_INITIALIZE), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 5, (MMS, MMS_OPEN_FILE), &args, S_OK)?;
        let args = [Ptr(GRAPH)];
        method(a, l, fail, 6, (MMS, MMS_GET_FILTER_GRAPH), &args, S_OK)?;
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 7, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        // The graph's state (State_Stopped 0, State_Paused 1,
        // State_Running 2) and the stream's (STREAMSTATE_STOP 0,
        // STREAMSTATE_RUN 1).
        let states = |a: &mut CodeAssembler, step: u32, graph: u32, stream: u32| {
            let args = [Imm(0), Ptr(VALUE)];
            method(a, l, fail, step, (CONTROL, CONTROL_GET_STATE), &args, S_OK)?;
            a.mov(eax, dword_ptr(l.at(VALUE)))?;
            expect(a, fail, step + 1, graph)?;
            let args = [Ptr(VALUE)];
            method(a, l, fail, step + 2, (MMS, MMS_GET_STATE), &args, S_OK)?;
            a.mov(eax, dword_ptr(l.at(VALUE)))?;
            expect(a, fail, step + 3, stream)
        };
        states(a, 10, 0, 0)?;
        method(a, l, fail, 20, (CONTROL, CONTROL_RUN), &[], S_OK)?;
        states(a, 21, 2, 1)?;
        // Paused, the stream's clock stops where it is.
        method(a, l, fail, 30, (CONTROL, CONTROL_PAUSE), &[], S_OK)?;
        states(a, 31, 1, 0)?;
        method(a, l, fail, 40, (MMS, MMS_SET_STATE), &[Imm(1)], S_OK)?;
        states(a, 41, 2, 1)?;
        method(a, l, fail, 50, (CONTROL, CONTROL_STOP), &[], S_OK)?;
        states(a, 51, 0, 0)?;
        method(a, l, fail, 60, (CONTROL, CONTROL_RUN), &[], S_OK)?;
        method(a, l, fail, 61, (MMS, MMS_SET_STATE), &[Imm(0)], S_OK)?;
        states(a, 62, 0, 0)?;
        method(a, l, fail, 70, (CONTROL, RELEASE), &[], 2)?;
        method(a, l, fail, 71, (GRAPH, RELEASE), &[], 1)?;
        method(a, l, fail, 72, (MMS, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("stream-graph-control", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// The graph that runs a multimedia stream completes with it: once the
/// graph runs, WaitForCompletion returns EC_COMPLETE at the stream's
/// end, as the graph's renderers have then all reached theirs (the
/// DirectShow reference's EC_COMPLETE), rather than waiting for a
/// device the graph doesn't have.
#[test]
fn a_multimedia_streams_graph_completes_at_the_streams_end() {
    let exe = program(IMPORTS, &stream_graph_data(), |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 3, (MMS, MMS_INITIALIZE), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 5, (MMS, MMS_OPEN_FILE), &args, S_OK)?;
        let args = [Ptr(GRAPH)];
        method(a, l, fail, 6, (MMS, MMS_GET_FILTER_GRAPH), &args, S_OK)?;
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 7, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(G_IID_EVENT), Ptr(EVENT)];
        method(a, l, fail, 8, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 9, (CONTROL, CONTROL_RUN), &[], S_OK)?;
        // The clip lasts under half a second: EC_COMPLETE (1) within
        // five.
        let args = [Imm(5000), Ptr(VALUE)];
        let target = (EVENT, EVENT_WAIT_FOR_COMPLETION);
        method(a, l, fail, 10, target, &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 11, 1)?;
        method(a, l, fail, 12, (EVENT, RELEASE), &[], 3)?;
        method(a, l, fail, 13, (CONTROL, RELEASE), &[], 2)?;
        method(a, l, fail, 14, (GRAPH, RELEASE), &[], 1)?;
        method(a, l, fail, 15, (MMS, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("stream-graph-complete", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const IID_IMEDIA_SEEKING: [u8; 16] = guid(
    0x36B7_3880,
    0xC2C8,
    0x11CF,
    [0x8B, 0x46, 0x00, 0x80, 0x5F, 0x6C, 0xEF, 0x60],
);
const TIME_FORMAT_FRAME: [u8; 16] = guid(
    0x7B78_5570,
    0x8C82,
    0x11CF,
    [0xBC, 0x0C, 0x00, 0xAA, 0x00, 0xAC, 0x74, 0xF6],
);
const TIME_FORMAT_MEDIA_TIME: [u8; 16] = guid(
    0x7B78_5574,
    0x8C82,
    0x11CF,
    [0xBC, 0x0C, 0x00, 0xAA, 0x00, 0xAC, 0x74, 0xF6],
);
const SEEKING_IS_FORMAT_SUPPORTED: i32 = 20;
const SEEKING_QUERY_PREFERRED_FORMAT: i32 = 24;
const SEEKING_GET_TIME_FORMAT: i32 = 28;
const SEEKING_IS_USING_TIME_FORMAT: i32 = 32;
const SEEKING_SET_TIME_FORMAT: i32 = 36;
const SEEKING_GET_DURATION: i32 = 40;
const SEEKING_GET_CURRENT_POSITION: i32 = 48;
const SEEKING_CONVERT_TIME_FORMAT: i32 = 52;
const SEEKING_SET_POSITIONS: i32 = 56;
const AM_SEEKING_ABSOLUTE_RETURN: u32 = 0x09;

const G_IID_SEEKING: u32 = 0x300;
const G_FMT_FRAME: u32 = 0x310;
const G_FMT_MEDIA: u32 = 0x320;
const SEEKING: u32 = 0x330;
const FMT_OUT: u32 = 0x340;
const POS64: u32 = 0x350;

/// SWAT 3 GOTY's intro player (#4383): a multimedia stream opens an AVI,
/// retrieves its filter graph via GetFilterGraph, queries IMediaSeeking,
/// and switches to TIME_FORMAT_FRAME to query duration and seek by frame.
#[test]
fn a_multimedia_streams_graph_seeks_in_frames() {
    let mut d = stream_graph_data();
    d[G_IID_SEEKING as usize..G_IID_SEEKING as usize + 16].copy_from_slice(&IID_IMEDIA_SEEKING);
    d[G_FMT_FRAME as usize..G_FMT_FRAME as usize + 16].copy_from_slice(&TIME_FORMAT_FRAME);
    d[G_FMT_MEDIA as usize..G_FMT_MEDIA as usize + 16].copy_from_slice(&TIME_FORMAT_MEDIA_TIME);
    let exe = program(IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Imm(0), Imm(0), Imm(0)];
        method(a, l, fail, 3, (MMS, MMS_INITIALIZE), &args, S_OK)?;
        let args = [Imm(0), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 4, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 5, (MMS, MMS_OPEN_FILE), &args, S_OK)?;
        let args = [Ptr(GRAPH)];
        method(a, l, fail, 6, (MMS, MMS_GET_FILTER_GRAPH), &args, S_OK)?;
        let args = [Ptr(G_IID_SEEKING), Ptr(SEEKING)];
        method(a, l, fail, 7, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 8, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;

        // Both TIME_FORMAT_MEDIA_TIME and TIME_FORMAT_FRAME are supported.
        let is_sup = (SEEKING, SEEKING_IS_FORMAT_SUPPORTED);
        let is_use = (SEEKING, SEEKING_IS_USING_TIME_FORMAT);
        method(a, l, fail, 10, is_sup, &[Ptr(G_FMT_MEDIA)], S_OK)?;
        method(a, l, fail, 11, is_sup, &[Ptr(G_FMT_FRAME)], S_OK)?;
        method(a, l, fail, 12, is_use, &[Ptr(G_FMT_MEDIA)], S_OK)?;
        method(a, l, fail, 13, is_use, &[Ptr(G_FMT_FRAME)], S_FALSE)?;

        // Switch to TIME_FORMAT_FRAME while stopped.
        let set_fmt = (SEEKING, SEEKING_SET_TIME_FORMAT);
        method(a, l, fail, 14, set_fmt, &[Ptr(G_FMT_FRAME)], S_OK)?;
        method(a, l, fail, 15, is_use, &[Ptr(G_FMT_FRAME)], S_OK)?;
        method(a, l, fail, 16, is_use, &[Ptr(G_FMT_MEDIA)], S_FALSE)?;
        method(a, l, fail, 17, (SEEKING, SEEKING_GET_TIME_FORMAT), &[Ptr(FMT_OUT)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(FMT_OUT)))?;
        expect(a, fail, 18, 0x7B78_5570)?;
        let pref = (SEEKING, SEEKING_QUERY_PREFERRED_FORMAT);
        method(a, l, fail, 19, pref, &[Ptr(FMT_OUT)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(FMT_OUT)))?;
        expect(a, fail, 20, 0x7B78_5574)?;

        // Duration is 12 frames.
        method(a, l, fail, 21, (SEEKING, SEEKING_GET_DURATION), &[Ptr(POS64)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(POS64)))?;
        expect(a, fail, 22, 12)?;

        // Seek to frame 6 with AM_SEEKING_ReturnTime: writes back REFERENCE_TIME
        // (2_400_000 * 100 ns), while GetCurrentPosition returns 6 frames.
        a.mov(dword_ptr(l.at(POS64)), 6u32)?;
        a.mov(dword_ptr(l.at(POS64 + 4)), 0u32)?;
        let args = [Ptr(POS64), Imm(AM_SEEKING_ABSOLUTE_RETURN), Imm(0), Imm(0)];
        method(a, l, fail, 23, (SEEKING, SEEKING_SET_POSITIONS), &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(POS64)))?;
        expect(a, fail, 24, 2_400_000)?;
        let get_cur = (SEEKING, SEEKING_GET_CURRENT_POSITION);
        method(a, l, fail, 25, get_cur, &[Ptr(POS64)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(POS64)))?;
        expect(a, fail, 26, 6)?;

        // ConvertTimeFormat: frame 6 (NULL = active format) -> media time,
        // and media time 2_400_000 -> frame 6.
        let conv = (SEEKING, SEEKING_CONVERT_TIME_FORMAT);
        let args = [Ptr(POS64), Ptr(G_FMT_MEDIA), Imm(6), Imm(0), Imm(0)];
        method(a, l, fail, 27, conv, &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(POS64)))?;
        expect(a, fail, 28, 2_400_000)?;
        let args = [Ptr(POS64), Imm(0), Imm(2_400_000), Imm(0), Ptr(G_FMT_MEDIA)];
        method(a, l, fail, 29, conv, &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(POS64)))?;
        expect(a, fail, 30, 6)?;

        // While running, SetTimeFormat on an AMMultiMediaStream graph succeeds
        // on Windows 98 SE (fixtures/probe-dshow-seeking/results-win98se-86box.txt).
        method(a, l, fail, 31, (CONTROL, CONTROL_RUN), &[], S_OK)?;
        method(a, l, fail, 32, set_fmt, &[Ptr(G_FMT_MEDIA)], S_OK)?;
        method(a, l, fail, 33, (CONTROL, CONTROL_STOP), &[], S_OK)?;

        method(a, l, fail, 34, (CONTROL, RELEASE), &[], 3)?;
        method(a, l, fail, 35, (SEEKING, RELEASE), &[], 2)?;
        method(a, l, fail, 36, (GRAPH, RELEASE), &[], 1)?;
        method(a, l, fail, 37, (MMS, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("stream-graph-seeking", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

// A renderer filter of the program's own, as Omikron's "Psygnosis
// Renderer" is: the places in its program's data.
const R_IID_MEM_INPUT: u32 = 0x40;
const R_IID_SINK: u32 = 0x50;
const R_FILTER: u32 = 0x110;
const R_ENUM: u32 = 0x114;
const R_PIN: u32 = 0x118;
const R_INPUT: u32 = 0x11C;
const R_JOINED: u32 = 0x120;
const R_CLOCK: u32 = 0x124;
const R_ENUM_COUNT: u32 = 0x128;
const R_ATTEMPTS: u32 = 0x12C;
const R_CONNECTOR: u32 = 0x130;
const R_ALLOCATOR: u32 = 0x134;
const R_RECEIVED: u32 = 0x138;
const R_ACTUAL: u32 = 0x13C;
const R_START: u32 = 0x140;
const R_STOP: u32 = 0x148;
const R_EOS: u32 = 0x150;
const R_SEGMENTS: u32 = 0x154;
const R_STATE: u32 = 0x158;
const R_SINK: u32 = 0x15C;
const R_PIXEL: u32 = 0x160;
const R_SAMPLE: u32 = 0x164;
const R_POINTER: u32 = 0x168;
const R_RUNS: u32 = 0x16C;
const R_CODE: u32 = 0x170;
const R_NAME: u32 = 0x180;
const R_FILE: u32 = 0x1C0;
const R_TYPE: u32 = 0x200;
const R_FORMAT: u32 = 0x250;
const R_VT_FILTER: u32 = 0x300;
const R_VT_ENUM: u32 = 0x340;
const R_VT_PIN: u32 = 0x360;
const R_VT_INPUT: u32 = 0x3B0;
// The program's own allocator and its one sample, in "Renderer with its
// own allocator": the interfaces, how many references the program gave
// on the allocator, the calls counted, the sample's actual length,
// times, and the properties SetProperties set; the vtables, and the
// sample's buffer.
const A_ALLOC: u32 = 0x400;
const A_SAMPLE: u32 = 0x404;
const A_REFS: u32 = 0x408;
const A_COMMITS: u32 = 0x40C;
const A_DECOMMITS: u32 = 0x410;
const A_GETS: u32 = 0x414;
const A_RELEASES: u32 = 0x418;
const A_ACTUAL: u32 = 0x41C;
const A_START: u32 = 0x420;
const A_STOP: u32 = 0x428;
const A_SYNCS: u32 = 0x430;
const A_DISCONTINUITIES: u32 = 0x434;
const A_PROPS: u32 = 0x440;
const A_VT_ALLOC: u32 = 0x460;
const A_VT_SAMPLE: u32 = 0x490;
const A_BUFFER: u32 = 0x800;
const R_SIZE: usize = 0x1000;

const E_NOTIMPL: u32 = 0x8000_4001;
const VFW_E_NOT_CONNECTED: u32 = 0x8004_0209;
const VFW_E_NO_ALLOCATOR: u32 = 0x8004_020A;
const VFW_E_TYPE_NOT_ACCEPTED: u32 = 0x8004_022A;
const EVENT_EX_IID: [u8; 16] = quartz(0x56A8_68C0);
const GRAPH_ADD_FILTER: i32 = 12;
const CONTROL_STOP: i32 = 36;
const CONTROL_STOP_WHEN_READY: i32 = 60;

fn renderer_data() -> Vec<u8> {
    let mut d = vec![0u8; R_SIZE];
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(G_CLSID_GRAPH, &CLSID_FILTER_GRAPH);
    put(G_IID_GRAPH, &IID_IGRAPH_BUILDER);
    put(G_IID_CONTROL, &IID_IMEDIA_CONTROL);
    put(G_IID_EVENT, &EVENT_EX_IID);
    put(R_IID_MEM_INPUT, &quartz(0x56A8_689D));
    put(R_IID_SINK, &quartz(0x56A8_68A2));
    let wide = |s: &str| -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    };
    put(R_NAME, &wide("Test Renderer"));
    put(R_FILE, &wide("CLIP.MPG"));
    d
}

/// A method that returns `value` and takes `args` arguments with `this`.
fn returns(
    a: &mut CodeAssembler,
    label: &mut CodeLabel,
    value: u32,
    args: u32,
) -> Result<(), IcedError> {
    a.set_label(label)?;
    a.mov(eax, value)?;
    a.ret_1(4 * (args + 1) as i32)
}

/// Fill the vtable at `at` with `methods`, and leave its address in EAX.
/// 32-bit code can't take a label's address, so each entry is a jump to
/// its method that a call steps over, which pushes the jump's address.
fn vtable(
    a: &mut CodeAssembler,
    l: &Layout,
    at: u32,
    methods: &[CodeLabel],
) -> Result<(), IcedError> {
    for (k, &m) in methods.iter().enumerate() {
        let mut after = a.create_label();
        a.call(after)?;
        a.jmp(m)?;
        a.set_label(&mut after)?;
        a.pop(eax)?;
        a.mov(dword_ptr(l.at(at + 4 * k as u32)), eax)?;
    }
    a.mov(eax, l.at(at) as u32)?;
    Ok(())
}

/// Call method `offset` of the interface at the address `this` (an
/// object of the program's data), with `args` pushed before it.
fn call_on(a: &mut CodeAssembler, this: AsmMemoryOperand, offset: i32) -> Result<(), IcedError> {
    a.mov(eax, this)?;
    a.push(eax)?;
    a.mov(eax, dword_ptr(eax))?;
    a.call(dword_ptr(eax + offset))
}

/// End with exit code `step` unless the dword at `at` is `want`.
fn check(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: CodeLabel,
    step: u32,
    at: u32,
    want: u32,
) -> Result<(), IcedError> {
    a.mov(eax, dword_ptr(l.at(at)))?;
    expect(a, fail, step, want)
}

/// A renderer filter written as a program writes one with DirectShow's
/// base classes, but for its only pin's media types: an input pin that
/// takes RGB565 alone, as Omikron's renderer on a 16-bit display does,
/// and that keeps what it is given. The graph connects the MPEG video
/// decoder to it when it renders a movie, after the decoder's YV12,
/// YUY2, UYVY, RGB24 and RGB32, which it refuses; the pin gets twelve
/// 32 by 32 pictures, each in a sample from the decoder's own allocator
/// timed from the start, then EndOfStream, and tells the graph
/// EC_COMPLETE, which WaitForCompletion gives. Releasing the graph takes
/// the filter out of it.
#[test]
fn a_programs_renderer_filter_gets_the_movies_pictures() {
    let mut cpu = machine(
        "renderer",
        renderer_program(false, false),
        &[("CLIP.MPG", super::win32_winmm_tests::clip())],
    );
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// The renderer of `a_programs_renderer_filter_gets_the_movies_pictures`
/// with an allocator of its own, as a renderer that draws with DirectDraw
/// surfaces has (Submarine Titans' "DDX Video Renderer"): its input pin's
/// GetAllocator gives it. The decoder takes it, as the base classes'
/// DecideAllocator does: SetProperties sizes it for a picture and
/// NotifyAllocator gives it back. The decoder commits it when the graph
/// runs, and for each of the twelve pictures takes a sample with
/// GetBuffer, writes the picture at GetPointer's buffer, sets the
/// sample's times, length, sync point and discontinuity (the first
/// alone), hands it over with Receive and releases it. The decoder
/// decommits it when the graph stops, and again each time it
/// disconnects (Reconnect, then the graph's last Release), each time
/// letting go of the reference GetAllocator gave.
#[test]
fn a_renderer_with_its_own_allocator_gets_the_pictures_in_its_samples() {
    let mut cpu = machine(
        "renderer_allocator",
        renderer_program(true, false),
        &[("CLIP.MPG", super::win32_winmm_tests::clip())],
    );
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// Thief Gold's film player (#2913): the program renders the file
/// first, then takes the graph's video renderer out, adds its own
/// renderer and connects the pin the graph's renderer was connected to
/// with IGraphBuilder::Connect. The pictures go to its renderer as they
/// do when it is in the graph before RenderFile.
#[test]
fn connect_gives_the_pictures_to_a_renderer_put_in_place_of_the_graphs() {
    let mut cpu = machine(
        "renderer_replaced",
        renderer_program(false, true),
        &[("CLIP.MPG", super::win32_winmm_tests::clip())],
    );
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

// The places in the data of the renderer program that replaces the
// graph's renderer: the graph's renderer, its pin and the pin connected
// to it, the pins' enumerator, and the renderer's name.
const X_VR: u32 = 0x174;
const X_VR_PIN: u32 = 0x178;
const X_UP: u32 = 0x17C;
const X_VR_NAME: u32 = 0x1A0;
const X_VR_ENUM: u32 = 0x1D4;
/// The graph's filters' enumerator, and the filter it gave last.
const X_FILTERS: u32 = 0x1D8;
const X_FILTER: u32 = 0x1DC;

/// The program of the renderer tests: with its own allocator when
/// `given` says so, and putting its renderer in place of the graph's
/// after RenderFile when `replace` does.
fn renderer_program(given: bool, replace: bool) -> Vec<u8> {
    let mut data = renderer_data();
    let name = wide("Video Renderer");
    data[X_VR_NAME as usize..X_VR_NAME as usize + name.len()].copy_from_slice(&name);
    program(IMPORTS, &data, |a, l| {
        let mut fail = a.create_label();
        let mut start = a.create_label();
        a.jmp(start)?;

        // The filter's methods.
        let mut not_impl = [(); 4].map(|_| a.create_label());
        for (k, label) in not_impl.iter_mut().enumerate() {
            returns(a, label, E_NOTIMPL, k as u32)?;
        }
        let mut one = a.create_label();
        returns(a, &mut one, 1, 0)?;
        let mut no_interface = a.create_label();
        a.set_label(&mut no_interface)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), 0)?;
        a.mov(eax, E_NOINTERFACE)?;
        a.ret_1(12)?;
        let mut state = [(); 3].map(|_| a.create_label());
        for (k, label) in state.iter_mut().enumerate() {
            a.set_label(label)?;
            a.mov(dword_ptr(l.at(R_STATE)), k as u32)?;
            if k == 2 {
                a.inc(dword_ptr(l.at(R_RUNS)))?;
                a.xor(eax, eax)?;
                a.ret_1(12)?;
            } else {
                // The renderer with its own allocator has no picture to
                // show yet as it pauses.
                let waits = given && k == 1;
                a.mov(eax, if waits { S_FALSE } else { S_OK })?;
                a.ret_1(4)?;
            }
        }
        let mut set_sync_source = a.create_label();
        a.set_label(&mut set_sync_source)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(R_CLOCK)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        let mut enum_pins = a.create_label();
        a.set_label(&mut enum_pins)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), l.at(R_ENUM) as u32)?;
        a.mov(dword_ptr(l.at(R_ENUM_COUNT)), 0)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        let mut join = a.create_label();
        a.set_label(&mut join)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(R_JOINED)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        // IEnumPins::Next: the pin, once.
        let mut next = a.create_label();
        let mut none = a.create_label();
        let mut counted = a.create_label();
        a.set_label(&mut next)?;
        a.cmp(dword_ptr(l.at(R_ENUM_COUNT)), 0)?;
        a.jne(none)?;
        a.inc(dword_ptr(l.at(R_ENUM_COUNT)))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), l.at(R_PIN) as u32)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.test(eax, eax)?;
        a.jz(counted)?;
        a.mov(dword_ptr(eax), 1)?;
        a.set_label(&mut counted)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut none)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), 0)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;

        // The pin's QueryInterface: IMemInputPin.
        let mut pin_qi = a.create_label();
        a.set_label(&mut pin_qi)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        for k in 0..4u32 {
            a.mov(ecx, dword_ptr(eax + 4 * k as i32))?;
            a.cmp(ecx, dword_ptr(l.at(R_IID_MEM_INPUT + 4 * k)))?;
            a.jne(no_interface)?;
        }
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), l.at(R_INPUT) as u32)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        // ReceiveConnection: RGB565 alone, kept with its format.
        let mut receive_connection = a.create_label();
        let mut reject = a.create_label();
        a.set_label(&mut receive_connection)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.inc(dword_ptr(l.at(R_ATTEMPTS)))?;
        a.cmp(dword_ptr(eax + 16), 0xE436_EB7Bu32 as i32)?;
        a.jne(reject)?;
        for k in 0..18 {
            a.mov(ecx, dword_ptr(eax + 4 * k))?;
            a.mov(dword_ptr(l.at(R_TYPE + 4 * k as u32)), ecx)?;
        }
        a.mov(edx, dword_ptr(eax + 68))?;
        for k in 0..25 {
            a.mov(ecx, dword_ptr(edx + 4 * k))?;
            a.mov(dword_ptr(l.at(R_FORMAT + 4 * k as u32)), ecx)?;
        }
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(R_CONNECTOR)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        a.set_label(&mut reject)?;
        a.mov(eax, VFW_E_TYPE_NOT_ACCEPTED)?;
        a.ret_1(12)?;

        let mut connected_to = a.create_label();
        a.set_label(&mut connected_to)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), 0)?;
        a.mov(eax, VFW_E_NOT_CONNECTED)?;
        a.ret_1(8)?;
        let mut direction = a.create_label();
        a.set_label(&mut direction)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), 0)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        let mut new_segment = a.create_label();
        a.set_label(&mut new_segment)?;
        a.inc(dword_ptr(l.at(R_SEGMENTS)))?;
        a.xor(eax, eax)?;
        a.ret_1(28)?;
        let mut ok0 = a.create_label();
        returns(a, &mut ok0, S_OK, 0)?;

        // EndOfStream: EC_COMPLETE, through the graph's IMediaEventSink.
        let mut end_of_stream = a.create_label();
        a.set_label(&mut end_of_stream)?;
        a.inc(dword_ptr(l.at(R_EOS)))?;
        push(a, l, &[Ptr(R_IID_SINK), Ptr(R_SINK)])?;
        call_on(a, dword_ptr(l.at(R_JOINED)), 0)?;
        push(a, l, &[Imm(1), Imm(0), Ptr(R_FILTER)])?;
        call_on(a, dword_ptr(l.at(R_SINK)), 12)?;
        call_on(a, dword_ptr(l.at(R_SINK)), RELEASE)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;

        // IMemInputPin.
        let mut get_allocator = a.create_label();
        a.set_label(&mut get_allocator)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        if given {
            a.mov(dword_ptr(eax), l.at(A_ALLOC) as u32)?;
            a.inc(dword_ptr(l.at(A_REFS)))?;
            a.xor(eax, eax)?;
        } else {
            a.mov(dword_ptr(eax), 0)?;
            a.mov(eax, VFW_E_NO_ALLOCATOR)?;
        }
        a.ret_1(8)?;
        let mut notify_allocator = a.create_label();
        a.set_label(&mut notify_allocator)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(R_ALLOCATOR)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        let mut receive = a.create_label();
        let mut received = a.create_label();
        a.set_label(&mut receive)?;
        a.inc(dword_ptr(l.at(R_RECEIVED)))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(R_SAMPLE)), eax)?;
        // GetActualDataLength, GetTime, and the first sample's first
        // pixel through GetPointer.
        call_on(a, dword_ptr(l.at(R_SAMPLE)), 44)?;
        a.mov(dword_ptr(l.at(R_ACTUAL)), eax)?;
        push(a, l, &[Ptr(R_START), Ptr(R_STOP)])?;
        call_on(a, dword_ptr(l.at(R_SAMPLE)), 20)?;
        a.cmp(dword_ptr(l.at(R_RECEIVED)), 1)?;
        a.jne(received)?;
        push(a, l, &[Ptr(R_POINTER)])?;
        call_on(a, dword_ptr(l.at(R_SAMPLE)), 12)?;
        a.mov(eax, dword_ptr(l.at(R_POINTER)))?;
        a.movzx(eax, word_ptr(eax))?;
        a.mov(dword_ptr(l.at(R_PIXEL)), eax)?;
        a.set_label(&mut received)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;

        // The program's allocator (IMemAllocator) and its sample
        // (IMediaSample), which keeps its times and its length.
        let mut alloc_add_ref = a.create_label();
        a.set_label(&mut alloc_add_ref)?;
        a.inc(dword_ptr(l.at(A_REFS)))?;
        a.mov(eax, 1)?;
        a.ret_1(4)?;
        let mut alloc_release = a.create_label();
        a.set_label(&mut alloc_release)?;
        a.dec(dword_ptr(l.at(A_REFS)))?;
        a.mov(eax, 1)?;
        a.ret_1(4)?;
        let mut set_properties = a.create_label();
        a.set_label(&mut set_properties)?;
        for k in 0..4 {
            a.mov(eax, dword_ptr(esp + 8))?;
            a.mov(ecx, dword_ptr(eax + 4 * k))?;
            a.mov(dword_ptr(l.at(A_PROPS + 4 * k as u32)), ecx)?;
            a.mov(edx, dword_ptr(esp + 12))?;
            a.mov(dword_ptr(edx + 4 * k), ecx)?;
        }
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        let mut counters = [A_COMMITS, A_DECOMMITS, A_RELEASES].map(|_| a.create_label());
        for (label, at) in counters
            .iter_mut()
            .zip([A_COMMITS, A_DECOMMITS, A_RELEASES])
        {
            a.set_label(label)?;
            a.inc(dword_ptr(l.at(at)))?;
            a.xor(eax, eax)?;
            a.ret_1(4)?;
        }
        let [commit, decommit, sample_release] = counters;
        let mut get_buffer = a.create_label();
        a.set_label(&mut get_buffer)?;
        a.inc(dword_ptr(l.at(A_GETS)))?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), l.at(A_SAMPLE) as u32)?;
        a.xor(eax, eax)?;
        a.ret_1(20)?;
        let mut get_pointer = a.create_label();
        a.set_label(&mut get_pointer)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), l.at(A_BUFFER) as u32)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        let mut get_size = a.create_label();
        a.set_label(&mut get_size)?;
        a.mov(eax, dword_ptr(l.at(A_PROPS + 4)))?;
        a.ret_1(4)?;
        // GetTime and SetTime copy the times out of and into the sample.
        let mut times = [(); 2].map(|_| a.create_label());
        for (k, label) in times.iter_mut().enumerate() {
            a.set_label(label)?;
            for (arg, at) in [(8, A_START), (12, A_STOP)] {
                a.mov(edx, dword_ptr(esp + arg))?;
                for half in 0..2 {
                    if k == 0 {
                        a.mov(ecx, dword_ptr(l.at(at + 4 * half as u32)))?;
                        a.mov(dword_ptr(edx + 4 * half), ecx)?;
                    } else {
                        a.mov(ecx, dword_ptr(edx + 4 * half))?;
                        a.mov(dword_ptr(l.at(at + 4 * half as u32)), ecx)?;
                    }
                }
            }
            a.xor(eax, eax)?;
            a.ret_1(12)?;
        }
        let [get_time, set_time] = times;
        // SetSyncPoint and SetDiscontinuity count the TRUEs.
        let mut flags = [(); 2].map(|_| a.create_label());
        for (label, at) in flags.iter_mut().zip([A_SYNCS, A_DISCONTINUITIES]) {
            a.set_label(label)?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.add(dword_ptr(l.at(at)), eax)?;
            a.xor(eax, eax)?;
            a.ret_1(8)?;
        }
        let [set_sync_point, set_discontinuity] = flags;
        let mut get_actual = a.create_label();
        a.set_label(&mut get_actual)?;
        a.mov(eax, dword_ptr(l.at(A_ACTUAL)))?;
        a.ret_1(4)?;
        let mut set_actual = a.create_label();
        a.set_label(&mut set_actual)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(l.at(A_ACTUAL)), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        let mut ok1 = a.create_label();
        returns(a, &mut ok1, S_OK, 1)?;
        let mut ok2 = a.create_label();
        returns(a, &mut ok2, S_OK, 2)?;

        a.set_label(&mut start)?;
        let [n0, n1, n2, n3] = not_impl;
        if given {
            vtable(
                a,
                l,
                A_VT_ALLOC,
                &[
                    no_interface,
                    alloc_add_ref,
                    alloc_release,
                    set_properties,
                    n2,
                    commit,
                    decommit,
                    get_buffer,
                    ok1,
                ],
            )?;
            a.mov(dword_ptr(l.at(A_ALLOC)), eax)?;
            vtable(
                a,
                l,
                A_VT_SAMPLE,
                &[
                    no_interface,
                    one,
                    sample_release,
                    get_pointer,
                    get_size,
                    get_time,
                    set_time,
                    n0,
                    set_sync_point,
                    n0,
                    n1,
                    get_actual,
                    set_actual,
                    n1,
                    n1,
                    n0,
                    set_discontinuity,
                    n2,
                    ok2,
                ],
            )?;
            a.mov(dword_ptr(l.at(A_SAMPLE)), eax)?;
        }
        let [stop, pause, run_] = state;
        vtable(
            a,
            l,
            R_VT_FILTER,
            &[
                no_interface,
                one,
                one,
                n1,
                stop,
                pause,
                run_,
                n2,
                set_sync_source,
                n1,
                enum_pins,
                n2,
                n1,
                join,
                n1,
            ],
        )?;
        a.mov(dword_ptr(l.at(R_FILTER)), eax)?;
        vtable(
            a,
            l,
            R_VT_ENUM,
            &[no_interface, one, one, next, n1, ok0, n1],
        )?;
        a.mov(dword_ptr(l.at(R_ENUM)), eax)?;
        vtable(
            a,
            l,
            R_VT_PIN,
            &[
                pin_qi,
                one,
                one,
                n2,
                receive_connection,
                ok0,
                connected_to,
                n1,
                n1,
                direction,
                n1,
                n1,
                n1,
                n2,
                end_of_stream,
                ok0,
                ok0,
                new_segment,
            ],
        )?;
        a.mov(dword_ptr(l.at(R_PIN)), eax)?;
        vtable(
            a,
            l,
            R_VT_INPUT,
            &[
                no_interface,
                one,
                one,
                get_allocator,
                notify_allocator,
                n1,
                receive,
                n3,
                ok0,
            ],
        )?;
        a.mov(dword_ptr(l.at(R_INPUT)), eax)?;

        // The program.
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let add = |a: &mut CodeAssembler, step| -> Result<(), IcedError> {
            let args = [Ptr(R_FILTER), Ptr(R_NAME)];
            method(a, l, fail, step, (GRAPH, GRAPH_ADD_FILTER), &args, S_OK)?;
            // It joined the graph as the graph's IFilterGraph.
            a.mov(ebx, step + 1)?;
            a.mov(eax, dword_ptr(l.at(R_JOINED)))?;
            a.cmp(eax, dword_ptr(l.at(GRAPH)))?;
            a.jne(fail)
        };
        if !replace {
            add(a, 3)?;
        }
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 5, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(G_IID_EVENT), Ptr(EVENT)];
        method(a, l, fail, 6, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(R_FILE), Imm(0)];
        method(a, l, fail, 7, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        if replace {
            // Steps 60 on: Thief's calls, as in
            // `the_graphs_video_renderer_can_be_found_and_taken_out`.
            let args = [Ptr(X_VR_NAME), Ptr(X_VR)];
            let find = (GRAPH, GRAPH_FIND_FILTER_BY_NAME);
            method(a, l, fail, 60, find, &args, S_OK)?;
            let args = [Ptr(X_VR_ENUM)];
            method(a, l, fail, 61, (X_VR, FILTER_ENUM_PINS), &args, S_OK)?;
            let args = [Imm(1), Ptr(X_VR_PIN), Imm(0)];
            method(a, l, fail, 62, (X_VR_ENUM, ENUM_NEXT), &args, S_OK)?;
            method(a, l, fail, 63, (X_VR_ENUM, RELEASE), &[], 0)?;
            let args = [Ptr(X_UP)];
            method(a, l, fail, 64, (X_VR_PIN, PIN_CONNECTED_TO), &args, S_OK)?;
            for (step, pin) in [(65, X_UP), (66, X_VR_PIN)] {
                let args = [Val(pin)];
                method(a, l, fail, step, (GRAPH, GRAPH_DISCONNECT), &args, S_OK)?;
            }
            let args = [Val(X_VR)];
            method(a, l, fail, 67, (GRAPH, GRAPH_REMOVE_FILTER), &args, S_OK)?;
            method(a, l, fail, 68, (X_VR, RELEASE), &[], 0)?;
            method(a, l, fail, 69, (X_VR_PIN, RELEASE), &[], 0)?;
            add(a, 70)?;
            let args = [Val(X_UP), Ptr(R_PIN)];
            method(a, l, fail, 72, (GRAPH, GRAPH_CONNECT), &args, S_OK)?;
            // The upstream pin is the one connected to the program's.
            a.mov(ebx, 73)?;
            a.mov(eax, dword_ptr(l.at(R_CONNECTOR)))?;
            a.cmp(eax, dword_ptr(l.at(X_UP)))?;
            a.jne(fail)?;
            // EnumFilters gives the filter added last first: the
            // program's renderer, then the decoder, as Windows 98 SE gives
            // "Second Renderer" (`data/win98-graph-renderer.txt`).
            let args = [Ptr(X_FILTERS)];
            method(a, l, fail, 75, (GRAPH, GRAPH_ENUM_FILTERS), &args, S_OK)?;
            let args = [Imm(1), Ptr(X_FILTER), Imm(0)];
            method(a, l, fail, 76, (X_FILTERS, ENUM_NEXT), &args, S_OK)?;
            check(a, l, fail, 77, X_FILTER, l.at(R_FILTER) as u32)?;
            method(a, l, fail, 78, (X_FILTERS, ENUM_NEXT), &args, S_OK)?;
            // The graph's reference and the connection's.
            method(a, l, fail, 79, (X_FILTER, RELEASE), &[], 2)?;
            method(a, l, fail, 80, (X_FILTERS, ENUM_NEXT), &args, S_FALSE)?;
            method(a, l, fail, 81, (X_FILTERS, RELEASE), &[], 0)?;
        }
        // The decoder's types in order, RGB565 the sixth.
        check(a, l, fail, 8, R_ATTEMPTS, 6)?;
        check(a, l, fail, 9, R_TYPE, 0x7364_6976)?;
        check(a, l, fail, 10, R_TYPE + 16, 0xE436_EB7B)?;
        check(a, l, fail, 11, R_TYPE + 40, 32 * 32 * 2)?;
        check(a, l, fail, 12, R_TYPE + 44, 0x0558_9F80)?;
        check(a, l, fail, 13, R_TYPE + 64, 100)?;
        check(a, l, fail, 14, R_FORMAT + 52, 32)?;
        check(a, l, fail, 15, R_FORMAT + 56, 32)?;
        check(a, l, fail, 16, R_FORMAT + 64, 3)?;
        check(a, l, fail, 17, R_FORMAT + 88, 0xF800)?;
        a.movzx(eax, word_ptr(l.at(R_FORMAT + 62)))?;
        expect(a, fail, 18, 16)?;
        // The movie has no sound: the graph's answer is the renderer's.
        let answer = if given { S_FALSE } else { S_OK };
        method(a, l, fail, 19, (CONTROL, CONTROL_RUN), &[], answer)?;
        let args = [Imm(5000), Ptr(R_CODE)];
        method(
            a,
            l,
            fail,
            20,
            (EVENT, EVENT_WAIT_FOR_COMPLETION),
            &args,
            S_OK,
        )?;
        check(a, l, fail, 21, R_CODE, 1)?;
        method(a, l, fail, 22, (CONTROL, CONTROL_STOP), &[], S_OK)?;
        check(a, l, fail, 23, R_STATE, 0)?;
        check(a, l, fail, 24, R_RUNS, 1)?;
        check(a, l, fail, 25, R_RECEIVED, 12)?;
        check(a, l, fail, 26, R_ACTUAL, 32 * 32 * 2)?;
        // The last picture's time: 11 of 40 ms.
        check(a, l, fail, 27, R_START, 4_400_000)?;
        check(a, l, fail, 28, R_STOP, 4_800_000)?;
        check(a, l, fail, 29, R_EOS, 1)?;
        check(a, l, fail, 30, R_SEGMENTS, 1)?;
        // The pictures' first six are red.
        a.mov(eax, dword_ptr(l.at(R_PIXEL)))?;
        a.shr(eax, 11)?;
        a.mov(ebx, 31)?;
        a.cmp(eax, 28)?;
        a.jb(fail)?;
        for (step, at) in [(32, R_CLOCK), (33, R_ALLOCATOR), (34, R_CONNECTOR)] {
            a.mov(ebx, step)?;
            a.cmp(dword_ptr(l.at(at)), 0)?;
            a.je(fail)?;
        }
        if given {
            // NotifyAllocator got the program's allocator, sized for one
            // RGB565 picture in one buffer, aligned on 1.
            check(a, l, fail, 39, R_ALLOCATOR, l.at(A_ALLOC) as u32)?;
            check(a, l, fail, 40, A_PROPS, 1)?;
            check(a, l, fail, 41, A_PROPS + 4, 32 * 32 * 2)?;
            check(a, l, fail, 42, A_PROPS + 8, 1)?;
            check(a, l, fail, 43, A_COMMITS, 1)?;
            check(a, l, fail, 44, A_GETS, 12)?;
            check(a, l, fail, 45, A_RELEASES, 12)?;
            check(a, l, fail, 46, A_SYNCS, 12)?;
            check(a, l, fail, 47, A_DISCONTINUITIES, 1)?;
            check(a, l, fail, 48, A_DECOMMITS, 1)?;
            // Reconnect: the decoder's pin decommits the allocator and
            // lets go of it as it disconnects, then takes it again from
            // GetAllocator.
            a.mov(dword_ptr(l.at(R_ALLOCATOR)), 0)?;
            push(a, l, &[Ptr(R_PIN)])?;
            a.mov(eax, dword_ptr(l.at(GRAPH)))?;
            a.push(eax)?;
            a.mov(eax, dword_ptr(eax))?;
            a.call(dword_ptr(eax + GRAPH_RECONNECT))?;
            expect(a, fail, 51, S_OK)?;
            check(a, l, fail, 52, A_DECOMMITS, 2)?;
            check(a, l, fail, 53, A_REFS, 1)?;
            check(a, l, fail, 54, R_ALLOCATOR, l.at(A_ALLOC) as u32)?;
        }
        if replace {
            // The graph's reference and the connection's.
            method(a, l, fail, 74, (X_UP, RELEASE), &[], 2)?;
        }
        method(a, l, fail, 35, (EVENT, RELEASE), &[], 2)?;
        method(a, l, fail, 36, (CONTROL, RELEASE), &[], 1)?;
        method(a, l, fail, 37, (GRAPH, RELEASE), &[], 0)?;
        // The filter left the graph.
        check(a, l, fail, 38, R_JOINED, 0)?;
        if given {
            // Decommitted again as the decoder's pin disconnected, and
            // the reference GetAllocator gave let go of.
            check(a, l, fail, 49, A_DECOMMITS, 3)?;
            check(a, l, fail, 50, A_REFS, 0)?;
        }
        exit(a, l, &mut fail, Imm(0))
    })
}

// "Transform and renderer": the places in its program's data. A filter
// is its vtable, its pins' enumerator, the count Pause found, and the
// graph it joined; an enumerator its vtable, how far it got and its pins,
// ending with 0; a pin its vtable, its direction, its peer, how often
// Connect and Disconnect were called, its IMemInputPin (0 for none) and
// its filter.
const T_COUNTER: u32 = 0x110;
const T_TYPES: u32 = 0x114;
const T_TYPE: u32 = 0x118;
const T_FETCHED: u32 = 0x11C;
const T_TRANSFORM: u32 = 0x200;
const T_RENDERER: u32 = 0x220;
const T_TRANSFORM_ENUM: u32 = 0x240;
const T_RENDERER_ENUM: u32 = 0x260;
const T_IN: u32 = 0x280;
const T_OUT: u32 = 0x2A0;
const T_RENDERER_IN: u32 = 0x2C0;
const T_INPUT: u32 = 0x2E0;
const T_VT_FILTER: u32 = 0x400;
const T_VT_ENUM: u32 = 0x440;
const T_VT_PIN: u32 = 0x460;
const T_VT_INPUT: u32 = 0x4B0;
const T_SIZE: usize = 0x500;
const FILTER_PAUSED: u32 = 8;
const FILTER_JOINED: u32 = 16;
const PIN_PEER: u32 = 8;
const PIN_CONNECTS: u32 = 12;
const PIN_DISCONNECTS: u32 = 16;
const PIN_FILTER: u32 = 24;
const CONTROL_PAUSE: i32 = 32;
const GRAPH_RECONNECT: i32 = 32;
const PIN_ENUM_MEDIA_TYPES: i32 = 48;

/// A program's renderer and transform filter, added in that order. Both
/// input pins take the decoder's first type; the transform's output pin
/// connects with its own IPin::Connect. RenderFile tries the filter
/// added last first, as Windows' graph does: it connects the decoder to
/// the transform, then the transform's output pin to the renderer's
/// input pin, as the graph builder renders a filter's outputs after its
/// input (Wine's test_graph_builder_render, run on Windows, finds both).
/// The decoder's output pin enumerates its types, YV12 first, and
/// Reconnect connects it to the transform again, as a transform-in-place
/// filter's ReconnectPin asks, and the transform's output pin to the
/// renderer again. The graph pauses the renderer before the transform,
/// and as it goes it disconnects both ends of each connection and takes
/// both filters out of it.
#[test]
fn a_programs_transform_filter_gets_its_renderer_connected() {
    transform_and_renderer(false);
}

/// IGraphBuilder::Connect of the transform's output pin to the
/// renderer's input pin connects them with the output pin's
/// IPin::Connect, and the graph keeps the connection: RemoveFilter of
/// the renderer disconnects both ends, as Wine's RemoveFilter does for
/// each of the filter's connections.
#[test]
fn a_connection_the_program_asked_for_goes_with_its_filter() {
    transform_and_renderer(true);
}

/// The program of the two tests above: RenderFile, or, if `direct`,
/// Connect of the two filters' pins and RemoveFilter of the renderer.
fn transform_and_renderer(direct: bool) {
    let mut data = vec![0u8; T_SIZE];
    let mut put = |at: u32, bytes: &[u8]| {
        data[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(G_CLSID_GRAPH, &CLSID_FILTER_GRAPH);
    put(G_IID_GRAPH, &IID_IGRAPH_BUILDER);
    put(G_IID_CONTROL, &IID_IMEDIA_CONTROL);
    let file: Vec<u8> = "CLIP.MPG\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put(R_FILE, &file);
    // The output pin's direction.
    put(T_OUT + 4, &1u32.to_le_bytes());
    let exe = program(IMPORTS, &data, |a, l| {
        let mut fail = a.create_label();
        let mut start = a.create_label();
        a.jmp(start)?;
        let at = |o: u32| l.at(o) as u32;

        let mut not_impl = [(); 3].map(|_| a.create_label());
        for (k, label) in not_impl.iter_mut().enumerate() {
            returns(a, label, E_NOTIMPL, k as u32)?;
        }
        let [_, n1, n2] = not_impl;
        let mut ok = [(); 3].map(|_| a.create_label());
        for (k, label) in ok.iter_mut().enumerate() {
            returns(a, label, S_OK, k as u32)?;
        }
        let [ok0, ok1, ok2] = ok;
        let mut ok_segment = a.create_label();
        returns(a, &mut ok_segment, S_OK, 6)?;
        let mut one = a.create_label();
        returns(a, &mut one, 1, 0)?;
        let mut no_interface = a.create_label();
        a.set_label(&mut no_interface)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), 0)?;
        a.mov(eax, E_NOINTERFACE)?;
        a.ret_1(12)?;

        // IBaseFilter.
        let mut pause = a.create_label();
        a.set_label(&mut pause)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.inc(dword_ptr(l.at(T_COUNTER)))?;
        a.mov(ecx, dword_ptr(l.at(T_COUNTER)))?;
        a.mov(dword_ptr(eax + FILTER_PAUSED as i32), ecx)?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        let mut enum_pins = a.create_label();
        a.set_label(&mut enum_pins)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(eax + 4))?;
        a.mov(dword_ptr(ecx + 4), 0)?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(edx), ecx)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        let mut join = a.create_label();
        a.set_label(&mut join)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax + FILTER_JOINED as i32), ecx)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;

        // IEnumPins::Next: the enumerator's pins, one at a time.
        let mut next = a.create_label();
        let mut none = a.create_label();
        let mut counted = a.create_label();
        a.set_label(&mut next)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(eax + 4))?;
        a.mov(edx, dword_ptr(eax + ecx * 4 + 8))?;
        a.test(edx, edx)?;
        a.jz(none)?;
        a.inc(dword_ptr(eax + 4))?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), edx)?;
        a.mov(eax, dword_ptr(esp + 16))?;
        a.test(eax, eax)?;
        a.jz(counted)?;
        a.mov(dword_ptr(eax), 1)?;
        a.set_label(&mut counted)?;
        a.xor(eax, eax)?;
        a.ret_1(16)?;
        a.set_label(&mut none)?;
        a.mov(eax, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(eax), 0)?;
        a.mov(eax, 1)?;
        a.ret_1(16)?;

        // IPin.
        let mut pin_qi = a.create_label();
        let mut pin_qi_none = a.create_label();
        a.set_label(&mut pin_qi)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(eax + 20))?;
        a.mov(edx, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(edx), ecx)?;
        a.test(ecx, ecx)?;
        a.jz(pin_qi_none)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        a.set_label(&mut pin_qi_none)?;
        a.mov(eax, E_NOINTERFACE)?;
        a.ret_1(12)?;
        let mut connect = a.create_label();
        a.set_label(&mut connect)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax + PIN_PEER as i32), ecx)?;
        a.inc(dword_ptr(eax + PIN_CONNECTS as i32))?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        let mut receive_connection = a.create_label();
        a.set_label(&mut receive_connection)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax + PIN_PEER as i32), ecx)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        let mut disconnect = a.create_label();
        a.set_label(&mut disconnect)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(dword_ptr(eax + PIN_PEER as i32), 0)?;
        a.inc(dword_ptr(eax + PIN_DISCONNECTS as i32))?;
        a.xor(eax, eax)?;
        a.ret_1(4)?;
        let mut connected_to = a.create_label();
        let mut not_connected = a.create_label();
        a.set_label(&mut connected_to)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(eax + PIN_PEER as i32))?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(edx), ecx)?;
        a.test(ecx, ecx)?;
        a.jz(not_connected)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        a.set_label(&mut not_connected)?;
        a.mov(eax, VFW_E_NOT_CONNECTED)?;
        a.ret_1(8)?;
        let mut direction = a.create_label();
        a.set_label(&mut direction)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(ecx, dword_ptr(eax + 4))?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(edx), ecx)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;
        // QueryPinInfo: its filter, whose AddRef does nothing, and its
        // direction.
        let mut pin_info = a.create_label();
        a.set_label(&mut pin_info)?;
        a.mov(eax, dword_ptr(esp + 4))?;
        a.mov(edx, dword_ptr(esp + 8))?;
        a.mov(ecx, dword_ptr(eax + PIN_FILTER as i32))?;
        a.mov(dword_ptr(edx), ecx)?;
        a.mov(ecx, dword_ptr(eax + 4))?;
        a.mov(dword_ptr(edx + 4), ecx)?;
        a.xor(eax, eax)?;
        a.ret_1(8)?;

        // IMemInputPin: the decoder's own allocator, and every sample
        // taken.
        let mut get_allocator = a.create_label();
        a.set_label(&mut get_allocator)?;
        a.mov(eax, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(eax), 0)?;
        a.mov(eax, VFW_E_NO_ALLOCATOR)?;
        a.ret_1(8)?;

        a.set_label(&mut start)?;
        vtable(
            a,
            l,
            T_VT_FILTER,
            &[
                no_interface,
                one,
                one,
                n1,
                ok0,
                pause,
                ok2,
                n2,
                ok1,
                n1,
                enum_pins,
                n2,
                n1,
                join,
                n1,
            ],
        )?;
        for (filter, e) in [
            (T_TRANSFORM, T_TRANSFORM_ENUM),
            (T_RENDERER, T_RENDERER_ENUM),
        ] {
            a.mov(dword_ptr(l.at(filter)), eax)?;
            a.mov(dword_ptr(l.at(filter + 4)), at(e))?;
        }
        vtable(
            a,
            l,
            T_VT_ENUM,
            &[no_interface, one, one, next, n1, ok0, n1],
        )?;
        a.mov(dword_ptr(l.at(T_TRANSFORM_ENUM)), eax)?;
        a.mov(dword_ptr(l.at(T_RENDERER_ENUM)), eax)?;
        a.mov(dword_ptr(l.at(T_TRANSFORM_ENUM + 8)), at(T_IN))?;
        a.mov(dword_ptr(l.at(T_TRANSFORM_ENUM + 12)), at(T_OUT))?;
        a.mov(dword_ptr(l.at(T_RENDERER_ENUM + 8)), at(T_RENDERER_IN))?;
        vtable(
            a,
            l,
            T_VT_PIN,
            &[
                pin_qi,
                one,
                one,
                connect,
                receive_connection,
                disconnect,
                connected_to,
                n1,
                pin_info,
                direction,
                n1,
                ok1,
                n1,
                n2,
                ok0,
                ok0,
                ok0,
                ok_segment,
            ],
        )?;
        for (pin, filter) in [
            (T_IN, T_TRANSFORM),
            (T_OUT, T_TRANSFORM),
            (T_RENDERER_IN, T_RENDERER),
        ] {
            a.mov(dword_ptr(l.at(pin)), eax)?;
            a.mov(dword_ptr(l.at(pin + PIN_FILTER)), at(filter))?;
        }
        a.mov(dword_ptr(l.at(T_IN + 20)), at(T_INPUT))?;
        vtable(
            a,
            l,
            T_VT_INPUT,
            &[no_interface, one, one, get_allocator, ok2, n1, ok1, n2, ok0],
        )?;
        a.mov(dword_ptr(l.at(T_INPUT)), eax)?;

        // The program.
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        for (step, filter) in [(3, T_RENDERER), (4, T_TRANSFORM)] {
            let args = [Ptr(filter), Imm(0)];
            method(a, l, fail, step, (GRAPH, GRAPH_ADD_FILTER), &args, S_OK)?;
        }
        if direct {
            let args = [Ptr(T_OUT), Ptr(T_RENDERER_IN)];
            method(a, l, fail, 40, (GRAPH, GRAPH_CONNECT), &args, S_OK)?;
            check(a, l, fail, 41, T_OUT + PIN_PEER, at(T_RENDERER_IN))?;
            check(a, l, fail, 42, T_OUT + PIN_CONNECTS, 1)?;
            let args = [Ptr(T_RENDERER)];
            method(a, l, fail, 43, (GRAPH, GRAPH_REMOVE_FILTER), &args, S_OK)?;
            check(a, l, fail, 44, T_RENDERER_IN + PIN_DISCONNECTS, 1)?;
            check(a, l, fail, 45, T_OUT + PIN_DISCONNECTS, 1)?;
            check(a, l, fail, 46, T_RENDERER + FILTER_JOINED, 0)?;
            // The transform's pins were let go of with the connection:
            // the graph's release disconnects nothing more.
            method(a, l, fail, 47, (GRAPH, RELEASE), &[], 0)?;
            check(a, l, fail, 48, T_OUT + PIN_DISCONNECTS, 1)?;
            check(a, l, fail, 49, T_TRANSFORM + FILTER_JOINED, 0)?;
            return exit(a, l, &mut fail, Imm(0));
        }
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 5, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(R_FILE), Imm(0)];
        method(a, l, fail, 6, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        // The decoder took the transform's input, whose output pin
        // connected to the renderer's input pin once.
        a.mov(ebx, 7)?;
        a.cmp(dword_ptr(l.at(T_IN + PIN_PEER)), 0)?;
        a.je(fail)?;
        check(a, l, fail, 8, T_OUT + PIN_PEER, at(T_RENDERER_IN))?;
        check(a, l, fail, 9, T_OUT + PIN_CONNECTS, 1)?;
        check(a, l, fail, 10, T_RENDERER_IN + PIN_CONNECTS, 0)?;
        // The decoder's types: YV12 first.
        push(a, l, &[Ptr(T_TYPES)])?;
        call_on(a, dword_ptr(l.at(T_IN + PIN_PEER)), PIN_ENUM_MEDIA_TYPES)?;
        expect(a, fail, 22, S_OK)?;
        push(a, l, &[Imm(1), Ptr(T_TYPE), Ptr(T_FETCHED)])?;
        call_on(a, dword_ptr(l.at(T_TYPES)), 12)?;
        expect(a, fail, 23, S_OK)?;
        check(a, l, fail, 24, T_FETCHED, 1)?;
        a.mov(eax, dword_ptr(l.at(T_TYPE)))?;
        a.mov(eax, dword_ptr(eax + 16))?;
        expect(a, fail, 25, 0x3231_5659)?;
        call_on(a, dword_ptr(l.at(T_TYPES)), RELEASE)?;
        // Reconnect: the transform's input disconnects and connects
        // again.
        push(a, l, &[Ptr(T_IN)])?;
        a.mov(eax, dword_ptr(l.at(GRAPH)))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + GRAPH_RECONNECT))?;
        expect(a, fail, 26, S_OK)?;
        check(a, l, fail, 27, T_IN + PIN_DISCONNECTS, 1)?;
        a.mov(ebx, 28)?;
        a.cmp(dword_ptr(l.at(T_IN + PIN_PEER)), 0)?;
        a.je(fail)?;
        // Reconnect of the renderer's input pin: both ends of the
        // transform's connection to it disconnect, and the transform's
        // output pin connects to it again.
        push(a, l, &[Ptr(T_RENDERER_IN)])?;
        a.mov(eax, dword_ptr(l.at(GRAPH)))?;
        a.push(eax)?;
        a.mov(eax, dword_ptr(eax))?;
        a.call(dword_ptr(eax + GRAPH_RECONNECT))?;
        expect(a, fail, 29, S_OK)?;
        check(a, l, fail, 30, T_OUT + PIN_CONNECTS, 2)?;
        check(a, l, fail, 31, T_OUT + PIN_PEER, at(T_RENDERER_IN))?;
        check(a, l, fail, 32, T_RENDERER_IN + PIN_DISCONNECTS, 1)?;
        // The renderer pauses first. Both filters answer S_OK, and so
        // does the graph.
        method(a, l, fail, 11, (CONTROL, CONTROL_PAUSE), &[], S_OK)?;
        check(a, l, fail, 12, T_RENDERER + FILTER_PAUSED, 1)?;
        check(a, l, fail, 13, T_TRANSFORM + FILTER_PAUSED, 2)?;
        method(a, l, fail, 14, (CONTROL, CONTROL_STOP), &[], S_OK)?;
        method(a, l, fail, 15, (CONTROL, RELEASE), &[], 1)?;
        method(a, l, fail, 16, (GRAPH, RELEASE), &[], 0)?;
        // Both ends of each connection disconnected, and both filters
        // left the graph.
        check(a, l, fail, 17, T_IN + PIN_DISCONNECTS, 2)?;
        check(a, l, fail, 18, T_OUT + PIN_DISCONNECTS, 2)?;
        check(a, l, fail, 19, T_RENDERER_IN + PIN_DISCONNECTS, 2)?;
        check(a, l, fail, 20, T_TRANSFORM + FILTER_JOINED, 0)?;
        check(a, l, fail, 21, T_RENDERER + FILTER_JOINED, 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    // The two tests run at once, each in its own folder.
    let test = if direct { "transform-direct" } else { "transform" };
    let mut cpu = machine(
        test,
        exe,
        &[("CLIP.MPG", super::win32_winmm_tests::clip())],
    );
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const WINDOW_IMPORTS: &[(&str, &[&str])] = &[
    (
        "KERNEL32.dll",
        &["ExitProcess", "WaitForSingleObject", "Sleep"],
    ),
    ("OLE32.dll", &["CoInitialize", "CoCreateInstance"]),
    (
        "USER32.dll",
        &[
            "GetSystemMetrics",
            "CreateWindowExA",
            "GetActiveWindow",
            "GetWindowRect",
            "GetWindowLongA",
            "PostMessageA",
            "GetMessageA",
            "DispatchMessageA",
            "GetCursor",
            "SendMessageA",
            "keybd_event",
            "GetKeyState",
            "SetForegroundWindow",
        ],
    ),
];
const GET_SYSTEM_METRICS: usize = 5;
const CREATE_WINDOW: usize = 6;
const GET_ACTIVE_WINDOW: usize = 7;
const GET_WINDOW_RECT: usize = 8;
const GET_WINDOW_LONG: usize = 9;
const POST_MESSAGE: usize = 10;
const GET_MESSAGE: usize = 11;
const DISPATCH_MESSAGE: usize = 12;
const GET_CURSOR: usize = 13;
const SEND_MESSAGE: usize = 14;
const KEYBD_EVENT: usize = 15;
const GET_KEY_STATE: usize = 16;
const SET_FOREGROUND_WINDOW: usize = 17;

const IID_IVIDEO_WINDOW: [u8; 16] = quartz(0x56A8_68B4);
const IID_IBASIC_VIDEO: [u8; 16] = quartz(0x56A8_68B5);
const G_IID_VIDEO_WINDOW: u32 = 0x80;
const G_IID_BASIC_VIDEO: u32 = 0x90;
const VIDEO_WINDOW: u32 = 0x138;
const OWNER: u32 = 0x13C;
const SCREEN: u32 = 0x160;
const MOVIE: u32 = 0x168;
const BASIC_VIDEO: u32 = 0x16C;
const MSG: u32 = 0x320;
const CLASS: u32 = 0x300;

const WINDOW_GET_WINDOW_STYLE: i32 = 40;
const WINDOW_PUT_AUTO_SHOW: i32 = 52;
const WINDOW_PUT_VISIBLE: i32 = 76;
const WINDOW_GET_VISIBLE: i32 = 80;
const WINDOW_PUT_OWNER: i32 = 116;
const WINDOW_GET_OWNER: i32 = 120;
const WINDOW_PUT_MESSAGE_DRAIN: i32 = 124;
const WINDOW_GET_FULL_SCREEN_MODE: i32 = 140;
const WINDOW_PUT_FULL_SCREEN_MODE: i32 = 144;
const WINDOW_SET_WINDOW_POSITION: i32 = 156;
const WINDOW_GET_WINDOW_POSITION: i32 = 160;
const WINDOW_GET_RESTORE_POSITION: i32 = 172;
const VIDEO_GET_DESTINATION: i32 = 128;
const VIDEO_GET_VIDEO_SIZE: i32 = 136;

const OATRUE: u32 = 0xFFFF_FFFF;
const S_FALSE: u32 = 1;
const VFW_E_IN_FULLSCREEN_MODE: u32 = 0x8004_023B;
const GWL_STYLE: u32 = 0xFFFF_FFF0;
const WM_SETCURSOR: u32 = 0x20;
const WM_KEYDOWN: u32 = 0x100;
const WM_LBUTTONDOWN: u32 = 0x201;
const WS_CHILD: u32 = 0x4000_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;

/// End with exit code `step` unless the active window is the one at
/// OWNER.
fn expect_owner_active(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: CodeLabel,
    step: u32,
) -> Result<(), IcedError> {
    a.call(l.import(GET_ACTIVE_WINDOW))?;
    a.mov(ebx, step)?;
    a.cmp(eax, dword_ptr(l.at(OWNER)))?;
    a.jne(fail)
}

/// End with exit code `step` unless the four numbers at RECT are `want`;
/// None stands for the screen's width or height, at SCREEN.
fn expect_rect(
    a: &mut CodeAssembler,
    l: &Layout,
    fail: CodeLabel,
    step: u32,
    want: [Option<u32>; 4],
) -> Result<(), IcedError> {
    for (k, want) in want.into_iter().enumerate() {
        let k = k as u32;
        a.mov(eax, dword_ptr(l.at(RECT + 4 * k)))?;
        a.mov(ebx, step)?;
        match want {
            Some(v) => a.cmp(eax, v as i32)?,
            None => a.cmp(eax, dword_ptr(l.at(SCREEN + 4 * (k - 2))))?,
        }
        a.jne(fail)?;
    }
    Ok(())
}

/// Colin McRae Rally's intro film: the video window is made a child of
/// the program's window and placed in it, AutoShow is turned off, and
/// then full-screen mode is turned on. As on Windows 98 SE, the window
/// then covers the screen at once as a visible, active top-level window,
/// the other methods of IVideoWindow are refused, and IBasicVideo's
/// aren't. A key and a click go to the message drain, and the film stays
/// in front with the pointer hidden. A key that is sent to the window
/// doesn't go there. Turning the mode off puts the window back in its
/// owner, visible. Asking for the mode it is in gives S_FALSE
/// (fixtures/probe-dshow-full-screen).
#[test]
fn full_screen_mode_covers_the_screen_and_gives_the_window_back() {
    let mut d = data();
    d[G_IID_VIDEO_WINDOW as usize..][..16].copy_from_slice(&IID_IVIDEO_WINDOW);
    d[G_IID_BASIC_VIDEO as usize..][..16].copy_from_slice(&IID_IBASIC_VIDEO);
    d[CLASS as usize..][..7].copy_from_slice(b"STATIC\0");
    let exe = program(WINDOW_IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(G_IID_VIDEO_WINDOW), Ptr(VIDEO_WINDOW)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        // The screen's size, SM_CXSCREEN and SM_CYSCREEN.
        for k in 0..2 {
            push(a, l, &[Imm(k)])?;
            a.call(l.import(GET_SYSTEM_METRICS))?;
            a.mov(dword_ptr(l.at(SCREEN + 4 * k)), eax)?;
        }
        let args = [
            Imm(0),
            Ptr(CLASS),
            Imm(0),
            Imm(WS_POPUP | WS_VISIBLE),
            Imm(0),
            Imm(0),
            Imm(320),
            Imm(240),
            Imm(0),
            Imm(0),
            Imm(BASE),
            Imm(0),
        ];
        push(a, l, &args)?;
        a.call(l.import(CREATE_WINDOW))?;
        a.mov(dword_ptr(l.at(OWNER)), eax)?;
        expect_owner_active(a, l, fail, 31)?;
        let vw = |offset| (VIDEO_WINDOW, offset);
        let value = [Ptr(VALUE)];
        let (get_mode, put_mode) = (
            vw(WINDOW_GET_FULL_SCREEN_MODE),
            vw(WINDOW_PUT_FULL_SCREEN_MODE),
        );
        let (get_owner, get_style) = (vw(WINDOW_GET_OWNER), vw(WINDOW_GET_WINDOW_STYLE));
        let get_position = vw(WINDOW_GET_WINDOW_POSITION);
        let get_visible = vw(WINDOW_GET_VISIBLE);
        method(a, l, fail, 5, vw(WINDOW_PUT_OWNER), &[Val(OWNER)], S_OK)?;
        let args = [Imm(10), Imm(20), Imm(200), Imm(150)];
        method(a, l, fail, 6, vw(WINDOW_SET_WINDOW_POSITION), &args, S_OK)?;
        method(a, l, fail, 7, get_mode, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 8, 0)?;
        let drain = vw(WINDOW_PUT_MESSAGE_DRAIN);
        method(a, l, fail, 34, drain, &[Val(OWNER)], S_OK)?;
        method(a, l, fail, 35, vw(WINDOW_PUT_AUTO_SHOW), &[Imm(0)], S_OK)?;
        method(a, l, fail, 36, get_visible, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 37, 0)?;

        // On: a top-level window over the whole screen.
        method(a, l, fail, 9, put_mode, &[Imm(OATRUE)], S_OK)?;
        method(a, l, fail, 29, put_mode, &[Imm(OATRUE)], S_FALSE)?;
        method(a, l, fail, 10, get_mode, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 11, OATRUE)?;
        // The renderer's window is the active one.
        a.call(l.import(GET_ACTIVE_WINDOW))?;
        a.mov(dword_ptr(l.at(MOVIE)), eax)?;
        a.mov(ebx, 12)?;
        a.cmp(eax, dword_ptr(l.at(OWNER)))?;
        a.je(fail)?;
        call(a, l, fail, 13, GET_WINDOW_RECT, &[Val(MOVIE), Ptr(RECT)], 1)?;
        expect_rect(a, l, fail, 15, [Some(0), Some(0), None, None])?;
        push(a, l, &[Val(MOVIE), Imm(GWL_STYLE)])?;
        a.call(l.import(GET_WINDOW_LONG))?;
        a.and(eax, (WS_CHILD | WS_POPUP | WS_VISIBLE) as i32)?;
        expect(a, fail, 19, WS_POPUP | WS_VISIBLE)?;
        let refused = VFW_E_IN_FULLSCREEN_MODE;
        let rect = [Ptr(RECT), Ptr(RECT + 4), Ptr(RECT + 8), Ptr(RECT + 12)];
        method(a, l, fail, 14, get_position, &rect, refused)?;
        let get_restore = vw(WINDOW_GET_RESTORE_POSITION);
        method(a, l, fail, 16, get_restore, &rect, refused)?;
        method(a, l, fail, 17, vw(WINDOW_PUT_VISIBLE), &[Imm(0)], refused)?;
        method(a, l, fail, 18, vw(WINDOW_PUT_OWNER), &[Imm(0)], refused)?;
        let args = [Ptr(G_IID_BASIC_VIDEO), Ptr(BASIC_VIDEO)];
        method(a, l, fail, 47, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(VALUE), Ptr(VALUE + 4)];
        let get_size = (BASIC_VIDEO, VIDEO_GET_VIDEO_SIZE);
        method(a, l, fail, 48, get_size, &args, S_OK)?;
        check(a, l, fail, 49, VALUE, 32)?;
        check(a, l, fail, 50, VALUE + 4, 32)?;
        // The square picture is as high as the screen, in its middle.
        let get_dest = (BASIC_VIDEO, VIDEO_GET_DESTINATION);
        method(a, l, fail, 60, get_dest, &rect, S_OK)?;
        check(a, l, fail, 61, RECT + 4, 0)?;
        for (step, k) in [(62, 2), (63, 3)] {
            a.mov(eax, dword_ptr(l.at(RECT + 4 * k)))?;
            a.mov(ebx, step)?;
            a.cmp(eax, dword_ptr(l.at(SCREEN + 4)))?;
            a.jne(fail)?;
        }

        // The pointer is hidden, and stays so as the mouse moves.
        call(a, l, fail, 43, GET_CURSOR, &[], 0)?;
        let args = [Val(MOVIE), Imm(WM_SETCURSOR), Val(MOVIE), Imm(0x0200_0001)];
        call(a, l, fail, 44, SEND_MESSAGE, &args, 1)?;
        call(a, l, fail, 45, GET_CURSOR, &[], 0)?;

        // A key and a click: the renderer's window hands them to the
        // drain. The click there doesn't bring the drain's window in front
        // of the film, or show the pointer of its class.
        for (first, msg) in [(38, WM_KEYDOWN), (51, WM_LBUTTONDOWN)] {
            let args = [Val(MOVIE), Imm(msg), Imm(1), Imm(1)];
            call(a, l, fail, first, POST_MESSAGE, &args, 1)?;
            for (step, to) in [(first + 1, MOVIE), (first + 2, OWNER)] {
                let args = [Ptr(MSG), Imm(0), Imm(msg), Imm(msg)];
                call(a, l, fail, step, GET_MESSAGE, &args, 1)?;
                a.mov(eax, dword_ptr(l.at(MSG)))?;
                a.cmp(eax, dword_ptr(l.at(to)))?;
                a.jne(fail)?;
                push(a, l, &[Ptr(MSG)])?;
                a.call(l.import(DISPATCH_MESSAGE))?;
            }
        }
        a.call(l.import(GET_ACTIVE_WINDOW))?;
        a.mov(ebx, 54)?;
        a.cmp(eax, dword_ptr(l.at(MOVIE)))?;
        a.jne(fail)?;
        call(a, l, fail, 55, GET_CURSOR, &[], 0)?;

        // A key sent to the renderer's window stays there: the drain's
        // window then gets only the one posted to it.
        let args = [Val(MOVIE), Imm(WM_KEYDOWN), Imm(0x41), Imm(1)];
        call(a, l, fail, 56, SEND_MESSAGE, &args, 0)?;
        let args = [Val(OWNER), Imm(WM_KEYDOWN), Imm(0x42), Imm(1)];
        call(a, l, fail, 57, POST_MESSAGE, &args, 1)?;
        let args = [Ptr(MSG), Imm(0), Imm(WM_KEYDOWN), Imm(WM_KEYDOWN)];
        call(a, l, fail, 58, GET_MESSAGE, &args, 1)?;
        check(a, l, fail, 59, MSG + 8, 0x42)?;

        // Off: back in its owner, where it was.
        method(a, l, fail, 20, put_mode, &[Imm(0)], S_OK)?;
        method(a, l, fail, 30, put_mode, &[Imm(0)], S_FALSE)?;
        method(a, l, fail, 21, get_mode, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 22, 0)?;
        method(a, l, fail, 23, get_owner, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        a.mov(ebx, 24)?;
        a.cmp(eax, dword_ptr(l.at(OWNER)))?;
        a.jne(fail)?;
        method(a, l, fail, 25, get_position, &rect, S_OK)?;
        expect_rect(a, l, fail, 26, [Some(10), Some(20), Some(200), Some(150)])?;
        method(a, l, fail, 27, get_style, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        a.and(eax, (WS_CHILD | WS_POPUP) as i32)?;
        expect(a, fail, 28, WS_CHILD)?;
        method(a, l, fail, 41, get_visible, &value, S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 42, OATRUE)?;
        // The pointer stays hidden until a window under it sets one.
        call(a, l, fail, 46, GET_CURSOR, &[], 0)?;
        expect_owner_active(a, l, fail, 33)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("full-screen", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// A film that covers the screen, for a program whose loop takes only its
/// own window's messages: a key reaches the drain all the same, and
/// GetKeyState doesn't see it, since the film has no owner. The program's
/// window brought in front ends full-screen mode, with EC_FULLSCREEN_LOST.
/// WM_CLOSE, as Alt+F4 sends it, ends the mode too, and then hides the
/// window, with EC_USERABORT, and the window stays. WaitForCompletion
/// ends with EC_USERABORT (cases L to N, S to W, Y, AC and AE of
/// fixtures/probe-dshow-full-screen).
#[test]
fn a_full_screen_film_passes_its_keys_on_and_can_be_closed() {
    const WM_CLOSE: u32 = 0x0010;
    let mut d = data();
    d[G_IID_VIDEO_WINDOW as usize..][..16].copy_from_slice(&IID_IVIDEO_WINDOW);
    d[CLASS as usize..][..7].copy_from_slice(b"STATIC\0");
    let exe = program(WINDOW_IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(G_IID_VIDEO_WINDOW), Ptr(VIDEO_WINDOW)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [Ptr(G_IID_EVENT), Ptr(EVENT)];
        method(a, l, fail, 5, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let mut args = [Imm(0); 12];
        args[1] = Ptr(CLASS);
        args[3] = Imm(WS_POPUP | WS_VISIBLE);
        (args[6], args[7], args[10]) = (Imm(320), Imm(240), Imm(BASE));
        push(a, l, &args)?;
        a.call(l.import(CREATE_WINDOW))?;
        a.mov(dword_ptr(l.at(OWNER)), eax)?;
        let vw = |offset| (VIDEO_WINDOW, offset);
        let drain = vw(WINDOW_PUT_MESSAGE_DRAIN);
        method(a, l, fail, 6, drain, &[Val(OWNER)], S_OK)?;
        let put_mode = vw(WINDOW_PUT_FULL_SCREEN_MODE);
        method(a, l, fail, 7, put_mode, &[Imm(OATRUE)], S_OK)?;
        a.call(l.import(GET_ACTIVE_WINDOW))?;
        a.mov(dword_ptr(l.at(MOVIE)), eax)?;

        // The space bar, for a loop that asks for one window's messages.
        push(a, l, &[Imm(0x20), Imm(0x39), Imm(0), Imm(0)])?;
        a.call(l.import(KEYBD_EVENT))?;
        let args = [Ptr(MSG), Val(OWNER), Imm(WM_KEYDOWN), Imm(WM_KEYDOWN)];
        call(a, l, fail, 8, GET_MESSAGE, &args, 1)?;
        check(a, l, fail, 9, MSG + 8, 0x20)?;
        call(a, l, fail, 40, GET_KEY_STATE, &[Imm(0x20)], 0)?;

        // Another window in front: the mode is lost. The message that
        // ends it is the class's own.
        let args = [Val(OWNER)];
        call(a, l, fail, 41, SET_FOREGROUND_WINDOW, &args, 1)?;
        let args = [Ptr(MSG), Val(MOVIE), Imm(0x400), Imm(0x7FFF)];
        call(a, l, fail, 42, GET_MESSAGE, &args, 1)?;
        push(a, l, &[Ptr(MSG)])?;
        a.call(l.import(DISPATCH_MESSAGE))?;
        let args = [Ptr(COUNT), Ptr(PARAM1), Ptr(PARAM2), Imm(0)];
        method(a, l, fail, 43, (EVENT, EVENT_GET_EVENT), &args, S_OK)?;
        check(a, l, fail, 44, COUNT, 0x12)?;
        method(a, l, fail, 45, put_mode, &[Imm(0)], S_FALSE)?;
        method(a, l, fail, 46, put_mode, &[Imm(OATRUE)], S_OK)?;

        // Closed twice: out of full-screen mode, then hidden.
        let events: [&[u32]; 2] = [&[2, 0x12], &[2]];
        for (first, events) in [10, 20].into_iter().zip(events) {
            let args = [Val(MOVIE), Imm(WM_CLOSE), Imm(0), Imm(0)];
            call(a, l, fail, first, POST_MESSAGE, &args, 1)?;
            let args = [Ptr(MSG), Imm(0), Imm(WM_CLOSE), Imm(WM_CLOSE)];
            call(a, l, fail, first + 1, GET_MESSAGE, &args, 1)?;
            push(a, l, &[Ptr(MSG)])?;
            a.call(l.import(DISPATCH_MESSAGE))?;
            for (&event, step) in events.iter().zip([first + 2, first + 4]) {
                let args = [Ptr(COUNT), Ptr(PARAM1), Ptr(PARAM2), Imm(0)];
                method(a, l, fail, step, (EVENT, EVENT_GET_EVENT), &args, S_OK)?;
                check(a, l, fail, step + 1, COUNT, event)?;
            }
            let value = [Ptr(VALUE)];
            let get_mode = vw(WINDOW_GET_FULL_SCREEN_MODE);
            method(a, l, fail, first + 6, get_mode, &value, S_OK)?;
            check(a, l, fail, first + 7, VALUE, 0)?;
            let shown = if first == 10 { OATRUE } else { 0 };
            method(a, l, fail, first + 8, vw(WINDOW_GET_VISIBLE), &value, S_OK)?;
            check(a, l, fail, first + 9, VALUE, shown)?;
        }
        let args = [Val(MOVIE), Ptr(RECT)];
        call(a, l, fail, 30, GET_WINDOW_RECT, &args, 1)?;

        // Closed while the graph runs: a wait ends with that.
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 31, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 32, (CONTROL, CONTROL_RUN), &[], S_FALSE)?;
        let args = [Val(MOVIE), Imm(WM_CLOSE), Imm(0), Imm(0)];
        call(a, l, fail, 33, SEND_MESSAGE, &args, 0)?;
        let wait = (EVENT, EVENT_WAIT_FOR_COMPLETION);
        method(a, l, fail, 34, wait, &[Imm(0), Ptr(COUNT)], S_OK)?;
        check(a, l, fail, 35, COUNT, 2)?;
        let args = [Val(MOVIE), Imm(WM_CLOSE), Imm(0), Imm(0)];
        call(a, l, fail, 36, SEND_MESSAGE, &args, 0)?;
        method(a, l, fail, 37, wait, &[Imm(1500), Ptr(COUNT)], S_OK)?;
        check(a, l, fail, 38, COUNT, 2)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("full-screen-close", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// Formula 1's intro film: the video window is made a child of the
/// program's window, then given back to the desktop with put_Owner(NULL),
/// which makes it a top-level window and active. The graph's last Release
/// destroys it, and the program's window is active again, as on Windows
/// 98 SE (fixtures/probe-show-maximized, dsprb.c). A release in
/// full-screen mode also shows the pointer that the mode hid
/// (fixtures/probe-dshow-full-screen, case A).
#[test]
fn the_graphs_last_release_destroys_its_video_window() {
    let mut d = data();
    d[G_IID_VIDEO_WINDOW as usize..][..16].copy_from_slice(&IID_IVIDEO_WINDOW);
    d[CLASS as usize..][..7].copy_from_slice(b"STATIC\0");
    let exe = program(WINDOW_IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(G_IID_VIDEO_WINDOW), Ptr(VIDEO_WINDOW)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let args = [
            Imm(0),
            Ptr(CLASS),
            Imm(0),
            Imm(WS_POPUP | WS_VISIBLE),
            Imm(0),
            Imm(0),
            Imm(320),
            Imm(240),
            Imm(0),
            Imm(0),
            Imm(BASE),
            Imm(0),
        ];
        push(a, l, &args)?;
        a.call(l.import(CREATE_WINDOW))?;
        a.mov(dword_ptr(l.at(OWNER)), eax)?;
        expect_owner_active(a, l, fail, 5)?;
        let put_owner = (VIDEO_WINDOW, WINDOW_PUT_OWNER);
        method(a, l, fail, 6, put_owner, &[Val(OWNER)], S_OK)?;
        method(a, l, fail, 7, put_owner, &[Imm(0)], S_OK)?;
        // The video window is the active one now.
        a.call(l.import(GET_ACTIVE_WINDOW))?;
        a.mov(ebx, 8)?;
        a.cmp(eax, dword_ptr(l.at(OWNER)))?;
        a.je(fail)?;
        // Full-screen, it hides the pointer.
        let put_mode = (VIDEO_WINDOW, WINDOW_PUT_FULL_SCREEN_MODE);
        method(a, l, fail, 12, put_mode, &[Imm(OATRUE)], S_OK)?;
        call(a, l, fail, 13, GET_CURSOR, &[], 0)?;
        method(a, l, fail, 9, (VIDEO_WINDOW, RELEASE), &[], 1)?;
        method(a, l, fail, 10, (GRAPH, RELEASE), &[], 0)?;
        expect_owner_active(a, l, fail, 11)?;
        a.call(l.import(GET_CURSOR))?;
        a.mov(ebx, 14)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("last-release", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// A file rendered again gets a new renderer, whose window starts
/// outside full-screen mode: get_FullScreenMode says so, the pointer that
/// the mode hid shows again, and turning the mode on works on the new
/// window.
#[test]
fn a_file_rendered_again_starts_outside_full_screen_mode() {
    let mut d = data();
    d[G_IID_VIDEO_WINDOW as usize..][..16].copy_from_slice(&IID_IVIDEO_WINDOW);
    let exe = program(WINDOW_IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let render = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &render, S_OK)?;
        let args = [Ptr(G_IID_VIDEO_WINDOW), Ptr(VIDEO_WINDOW)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        let get_mode = (VIDEO_WINDOW, WINDOW_GET_FULL_SCREEN_MODE);
        let put_mode = (VIDEO_WINDOW, WINDOW_PUT_FULL_SCREEN_MODE);
        method(a, l, fail, 5, put_mode, &[Imm(OATRUE)], S_OK)?;
        method(a, l, fail, 6, (GRAPH, GRAPH_RENDER_FILE), &render, S_OK)?;
        a.call(l.import(GET_CURSOR))?;
        a.mov(ebx, 10)?;
        a.test(eax, eax)?;
        a.je(fail)?;
        method(a, l, fail, 7, get_mode, &[Ptr(VALUE)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 8, 0)?;
        method(a, l, fail, 9, put_mode, &[Imm(OATRUE)], S_OK)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("full-screen-again", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const CLSID_FILTER_MAPPER2: [u8; 16] = guid(
    0xCDA4_2200,
    0xBD88,
    0x11D0,
    [0xBD, 0x4E, 0x00, 0xA0, 0xC9, 0x11, 0xCE, 0x86],
);
const IID_IFILTER_MAPPER2: [u8; 16] = guid(
    0xB79B_B0B0,
    0x33C1,
    0x11D1,
    [0xAB, 0xE1, 0x00, 0xA0, 0xC9, 0x05, 0xF3, 0x75],
);

// IFilterMapper2's methods, by their offsets in its vtable.
const MAPPER_UNREGISTER_FILTER: i32 = 16;
const MAPPER_REGISTER_FILTER: i32 = 20;
// IMoniker::BindToStorage and IPropertyBag::Write.
const MONIKER_BIND_TO_STORAGE: i32 = 36;
const BAG_WRITE: i32 = 16;

/// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND).
const FILE_NOT_FOUND: u32 = 0x8007_0002;

// The places in the filter mapper program's data.
const M_CLSID: u32 = 0x00;
const M_IID: u32 = 0x10;
const M_FILTER: u32 = 0x20;
const M_MAJOR: u32 = 0x30;
const M_MINOR: u32 = 0x40;
const M_OTHER: u32 = 0x50;
const M_NAME: u32 = 0x60;
const M_MAPPER: u32 = 0x100;
const M_RF2: u32 = 0x110;
const M_PIN: u32 = 0x120;
const M_TYPES: u32 = 0x150;
const M_MONIKER: u32 = 0x104;
const M_BAG: u32 = 0x108;
const M_BAG_IID: u32 = 0x160;
const M_PROP: u32 = 0x170;
const M_VAR: u32 = 0x1A0;
const M_CATEGORY: u32 = 0x190;

/// IID_IPropertyBag.
const IID_IPROPERTY_BAG: [u8; 16] = guid(
    0x5527_2A00,
    0x42CB,
    0x11CE,
    [0x81, 0x35, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51],
);
/// CLSID_VideoCompressorCategory.
const VIDEO_COMPRESSORS: [u8; 16] = guid(
    0x33D9_A760,
    0x90C8,
    0x11D0,
    [0xBD, 0x43, 0x00, 0xA0, 0xC9, 0x11, 0xCE, 0x86],
);

const FILTER: [u8; 16] = guid(0x1234_5678, 0x9ABC, 0x11D0, [1, 2, 3, 4, 5, 6, 7, 8]);
const MAJOR: [u8; 16] = [0x11; 16];
const MINOR: [u8; 16] = [0x22; 16];

/// The value `name` of the key `key` in the registry file `text`, as
/// it is written after its `=`, with the lines it is continued on
/// joined.
fn registry_value(text: &str, key: &str, name: &str) -> Option<String> {
    let start = text.find(&format!("[{}]", key))?;
    let body = &text[start..];
    let body = &body[..body[1..].find("\n[").map_or(body.len(), |i| i + 1)];
    let at = body.find(&format!("\"{}\"=", name))?;
    let mut value = String::new();
    for line in body[at + name.len() + 3..].lines() {
        let line = line.trim();
        match line.strip_suffix('\\') {
            Some(part) => value.push_str(part),
            None => {
                value.push_str(line);
                break;
            }
        }
    }
    Some(value)
}

const CLSID_FILTER_MAPPER: [u8; 16] = guid(
    0xE436_EBB2,
    0x524F,
    0x11CE,
    [0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70],
);
const IID_IFILTER_MAPPER: [u8; 16] = quartz(0x56A8_68A3);
const IID_IFILTER_MAPPER3: [u8; 16] = guid(
    0xB79B_B0B1,
    0x33C1,
    0x11D1,
    [0xAB, 0xE1, 0x00, 0xA0, 0xC9, 0x05, 0xF3, 0x75],
);

// IFilterMapper's methods, by their offsets in its vtable.
const MAPPER1_REGISTER_FILTER: i32 = 12;
const MAPPER1_REGISTER_INSTANCE: i32 = 16;
const MAPPER1_REGISTER_PIN: i32 = 20;
const MAPPER1_REGISTER_PIN_TYPE: i32 = 24;
const MAPPER1_UNREGISTER_FILTER: i32 = 28;
const MAPPER1_UNREGISTER_INSTANCE: i32 = 32;
const MAPPER1_UNREGISTER_PIN: i32 = 36;

const E_POINTER: u32 = 0x8000_4003;
const E_INVALIDARG: u32 = 0x8007_0057;
/// What IFilterMapper returns for a filter or a pin that isn't there.
const NOT_REGISTERED: u32 = 0x8004_03F2;

// The places in IFilterMapper's programs' data, besides `M_CLSID` to
// `M_OTHER` (an unregistered filter). The zeros at `P_NONE` are a GUID
// too.
const P_NONE: u32 = 0x60;
const P_IID2: u32 = 0x70;
const P_IID3: u32 = 0x80;
const P_CLSID2: u32 = 0x90;
const P_NAME: u32 = 0xA0;
const P_AGAIN: u32 = 0xC0;
const P_IN: u32 = 0xE0;
const P_OUT: u32 = 0xE8;
const P_GONE: u32 = 0xF0;
const P_MAPPER: u32 = 0x100;
const P_MAPPER2: u32 = 0x104;
const P_FROM: u32 = 0x108;
const P_INSTANCE: u32 = 0x110;

/// A call's arguments from `parts`, where `Ok` is the place of a GUID,
/// passed by value, and `Err` an argument as it is.
fn by_value(parts: &[Result<u32, Arg>]) -> Vec<Arg> {
    parts
        .iter()
        .flat_map(|part| match *part {
            Ok(at) => vec![Val(at), Val(at + 4), Val(at + 8), Val(at + 12)],
            Err(arg) => vec![arg],
        })
        .collect()
}

/// The registry file after a program makes IFilterMapper and registers a
/// filter with it whose class is there, and takes it out again with
/// `undo`: the keys of the filter and of one that isn't registered,
/// sorted, each as its path followed by its values. Each call's result is
/// the one a probe got from Windows 98 SE's QUARTZ.DLL
/// (`tests/win32/data/win98-filter-mapper.md`). The probe made the calls
/// with no name after it took the filter out, and here it is there.
fn registered_with_the_first_mapper(test: &str, undo: bool) -> Vec<String> {
    let mut d = vec![0u8; 0x200];
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    let wide = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16().chain([0]);
        units.flat_map(u16::to_le_bytes).collect()
    };
    put(M_CLSID, &CLSID_FILTER_MAPPER);
    put(M_IID, &IID_IFILTER_MAPPER);
    put(M_FILTER, &FILTER);
    put(M_MAJOR, &MAJOR);
    put(M_MINOR, &MINOR);
    put(M_OTHER, &[0x33; 16]);
    put(P_IID2, &IID_IFILTER_MAPPER2);
    put(P_IID3, &IID_IFILTER_MAPPER3);
    put(P_CLSID2, &CLSID_FILTER_MAPPER2);
    put(P_NAME, &wide("Probe filter"));
    put(P_AGAIN, &wide("Probe again"));
    put(P_IN, &wide("In"));
    put(P_OUT, &wide("Out"));
    put(P_GONE, &wide("Gone"));
    let exe = program(IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        // Each class gives both interfaces, and each interface the other.
        let make = |clsid, iid, out| [Ptr(clsid), Imm(0), Imm(1), Ptr(iid), Ptr(out)];
        let args = make(P_CLSID2, M_IID, P_FROM);
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = make(M_CLSID, P_IID2, P_MAPPER2);
        call(a, l, fail, 3, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(M_IID), Ptr(P_FROM)];
        method(a, l, fail, 4, (P_MAPPER2, 0), &args, S_OK)?;
        let args = [Ptr(P_IID3), Ptr(P_FROM)];
        method(a, l, fail, 5, (P_MAPPER2, 0), &args, E_NOINTERFACE)?;
        let args = make(M_CLSID, M_IID, P_MAPPER);
        call(a, l, fail, 6, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(P_IID2), Ptr(P_FROM)];
        method(a, l, fail, 7, (P_MAPPER, 0), &args, S_OK)?;

        let mut step = 10;
        let mut mapper = |a: &mut CodeAssembler, offset, parts: &[Result<u32, Arg>], want| {
            step += 1;
            method(a, l, fail, step, (P_MAPPER, offset), &by_value(parts), want)
        };
        let filter = Ok(M_FILTER);
        let other = Ok(M_OTHER);
        let none = Ok(P_NONE);
        let (zero, null) = (Err(Imm(0)), Err(Imm(0)));
        let (pin_in, pin_out, gone) = (Err(Ptr(P_IN)), Err(Ptr(P_OUT)), Err(Ptr(P_GONE)));
        let pin = |filter, name| [filter, name, zero, zero, zero, zero, none, null];

        // Steps 11 to 15: what isn't there.
        mapper(a, MAPPER1_UNREGISTER_FILTER, &[other], S_OK)?;
        mapper(a, MAPPER1_UNREGISTER_PIN, &[other, pin_in], S_OK)?;
        mapper(a, MAPPER1_REGISTER_PIN, &pin(other, pin_in), NOT_REGISTERED)?;
        let args = [other, pin_in, Ok(M_MAJOR), Ok(M_MINOR)];
        mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, NOT_REGISTERED)?;
        // The class alone isn't a registered filter.
        mapper(a, MAPPER1_UNREGISTER_FILTER, &[filter], S_OK)?;

        // 16 to 24: the filter (the second time with another name and
        // merit), its pins and their types.
        let args = [filter, Err(Ptr(P_NAME)), Err(Imm(0x0060_0000))];
        mapper(a, MAPPER1_REGISTER_FILTER, &args, S_OK)?;
        let args = [filter, Err(Ptr(P_AGAIN)), Err(Imm(0x0040_0001))];
        mapper(a, MAPPER1_REGISTER_FILTER, &args, S_OK)?;
        mapper(a, MAPPER1_REGISTER_PIN, &pin(filter, pin_in), S_OK)?;
        mapper(a, MAPPER1_REGISTER_PIN, &pin(filter, pin_out), S_OK)?;
        let types = [
            (pin_in, M_MAJOR, M_MINOR),
            (pin_in, M_MAJOR, M_MINOR),
            (pin_in, M_MAJOR, P_NONE),
            (pin_out, P_NONE, P_NONE),
        ];
        for (pin, major, minor) in types {
            let args = [filter, pin, Ok(major), Ok(minor)];
            mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, S_OK)?;
        }
        let args = [filter, gone, Ok(M_MAJOR), Ok(M_MINOR)];
        mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, NOT_REGISTERED)?;

        // 25 to 31: the instances, and no names.
        let args = [filter, Err(Ptr(P_NAME)), Err(Ptr(P_INSTANCE))];
        mapper(a, MAPPER1_REGISTER_INSTANCE, &args, E_NOTIMPL)?;
        mapper(a, MAPPER1_UNREGISTER_INSTANCE, &[none], E_NOTIMPL)?;
        let args = [filter, null, Err(Ptr(P_INSTANCE))];
        mapper(a, MAPPER1_REGISTER_INSTANCE, &args, E_POINTER)?;
        let args = [filter, null, Err(Imm(0x0060_0000))];
        mapper(a, MAPPER1_REGISTER_FILTER, &args, E_POINTER)?;
        mapper(a, MAPPER1_REGISTER_PIN, &pin(filter, null), E_POINTER)?;
        let args = [filter, null, Ok(M_MAJOR), Ok(M_MINOR)];
        mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, E_POINTER)?;
        mapper(a, MAPPER1_UNREGISTER_PIN, &[filter, null], E_POINTER)?;

        if undo {
            // 32 to 35: a pin that isn't there, the filter, and the
            // filter again.
            mapper(a, MAPPER1_UNREGISTER_PIN, &[filter, gone], S_OK)?;
            mapper(a, MAPPER1_UNREGISTER_PIN, &[filter, pin_in], S_OK)?;
            mapper(a, MAPPER1_UNREGISTER_FILTER, &[filter], S_OK)?;
            mapper(a, MAPPER1_UNREGISTER_FILTER, &[filter], S_OK)?;
        }
        exit(a, l, &mut fail, Imm(0))
    });
    filter_keys(test, exe)
}

/// The registry file after `exe` runs with the class of `FILTER`
/// registered: the keys of that filter and of the one at `M_OTHER`,
/// sorted, each as its path followed by its values.
fn filter_keys(test: &str, exe: Vec<u8>) -> Vec<String> {
    let class = "REGEDIT4\r\n\r\n\
        [HKEY_CLASSES_ROOT\\CLSID\\{12345678-9ABC-11D0-0102-030405060708}]\r\n\
        @=\"Class\"\r\n\r\n\
        [HKEY_CLASSES_ROOT\\CLSID\\{12345678-9ABC-11D0-0102-030405060708}\\InprocServer32]\r\n\
        @=\"none.ax\"\r\n";
    let files = [("REGISTRY.REG", class.as_bytes().to_vec())];
    let mut cpu = machine(test, exe, &files);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));

    let path = PathBuf::from("target/test_win32_dshow")
        .join(test)
        .join("REGISTRY.REG");
    let text = rust_dos::dosstr::from_bytes(&fs::read(path).unwrap());
    let mut keys: Vec<String> = Vec::new();
    let mut about = false;
    for line in text.lines().filter(|l| !l.is_empty()) {
        if line.starts_with('[') {
            about = ["12345678-9ABC", "33333333-3333"]
                .iter()
                .any(|g| line.contains(g));
            if about {
                keys.push(line.replace("HKEY_LOCAL_MACHINE\\Software\\Classes\\", ""));
            }
        } else if about && let Some(key) = keys.last_mut() {
            key.push(' ');
            key.push_str(line);
        }
    }
    keys.sort();
    keys
}

/// The Indeo 4 codec IR41_32.AX asks for IFilterMapper when Age of
/// Empires Gold's setup registers it (#2193). Windows 98 SE's mapper
/// writes the filter's name under `HKCR\Filter`, and its merit and pins
/// under its class.
#[test]
fn the_first_filter_mapper_registers_a_filter_under_its_class() {
    let keys = registered_with_the_first_mapper("filter-mapper-1", false);
    let major = "{11111111-1111-1111-1111-111111111111}";
    let minor = "{22222222-2222-2222-2222-222222222222}";
    let none = "{00000000-0000-0000-0000-000000000000}";
    let class = "CLSID\\{12345678-9ABC-11D0-0102-030405060708}";
    let pin = "\"Direction\"=dword:00000000 \"IsRendered\"=dword:00000000 \
        \"AllowedZero\"=dword:00000000 \"AllowedMany\"=dword:00000000";
    let mut want = vec![
        "[Filter\\{12345678-9ABC-11D0-0102-030405060708}] @=\"Probe again\"".to_string(),
        format!("[{class}] @=\"Class\" \"Merit\"=dword:00400001"),
        format!("[{class}\\InprocServer32] @=\"none.ax\""),
        format!("[{class}\\Pins]"),
        format!("[{class}\\Pins\\In] {pin}"),
        format!("[{class}\\Pins\\In\\Types]"),
        format!("[{class}\\Pins\\In\\Types\\{major}]"),
        format!("[{class}\\Pins\\In\\Types\\{major}\\{minor}]"),
        format!("[{class}\\Pins\\In\\Types\\{major}\\{none}]"),
        format!("[{class}\\Pins\\Out] {pin}"),
        format!("[{class}\\Pins\\Out\\Types]"),
        format!("[{class}\\Pins\\Out\\Types\\{none}]"),
        format!("[{class}\\Pins\\Out\\Types\\{none}\\{none}]"),
    ];
    want.sort();
    assert_eq!(keys, want);
}

/// UnregisterFilter takes out what RegisterFilter and the pins' calls
/// wrote, and leaves the class the filter's DLL registers itself.
#[test]
fn the_first_filter_mapper_takes_a_filter_out_and_leaves_its_class() {
    let keys = registered_with_the_first_mapper("filter-mapper-1-undo", true);
    // Sorted: a backslash comes before the bracket.
    assert_eq!(
        keys,
        [
            "[CLSID\\{12345678-9ABC-11D0-0102-030405060708}\\InprocServer32] @=\"none.ax\"",
            "[CLSID\\{12345678-9ABC-11D0-0102-030405060708}] @=\"Class\"",
        ]
    );
}

/// RegisterPin as a second probe on Windows 98 SE found it
/// (`tests/win32/data/win98-filter-mapper.md`): a flag that isn't 0 is
/// written as 1, a pin to connect to is written with its filter if one is
/// given, and a filter to connect to needs a pin's name. A pin that is
/// there keeps its types, a filter registered again keeps its pins, and
/// an empty name writes the pin's values in the `Pins` key itself. Each
/// pin's name here is the letter of the probe's step.
#[test]
fn the_first_filter_mapper_writes_pins_as_windows_98_does() {
    let mut d = vec![0u8; 0x200];
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    let wide = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16().chain([0]);
        units.flat_map(u16::to_le_bytes).collect()
    };
    let names = ["B", "C", "D", "E", "J", "K", "L", "M", "P", "V", "R"];
    let name_at = |i: usize| 0x120 + 8 * i as u32;
    const P_PEER: u32 = 0x1C0;
    put(M_CLSID, &CLSID_FILTER_MAPPER);
    put(M_IID, &IID_IFILTER_MAPPER);
    put(M_FILTER, &FILTER);
    put(M_MAJOR, &MAJOR);
    put(M_MINOR, &MINOR);
    put(M_OTHER, &[0x33; 16]);
    put(P_NAME, &wide("Probe filter"));
    put(P_AGAIN, &wide("Probe again"));
    for (i, name) in names.iter().enumerate() {
        put(name_at(i), &wide(name));
    }
    put(P_PEER, &wide("Peer"));
    let exe = program(IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(M_CLSID), Imm(0), Imm(1), Ptr(M_IID), Ptr(P_MAPPER)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;

        let mut step = 10;
        let mut mapper = |a: &mut CodeAssembler, offset, parts: &[Result<u32, Arg>], want| {
            step += 1;
            method(a, l, fail, step, (P_MAPPER, offset), &by_value(parts), want)
        };
        let filter = Ok(M_FILTER);
        let (none, other) = (Ok(P_NONE), Ok(M_OTHER));
        // The zeros at `P_NONE` are an empty name too.
        let (null, empty, peer) = (Err(Imm(0)), Err(Ptr(P_NONE)), Err(Ptr(P_PEER)));
        let name = |i: usize| Err(Ptr(name_at(i)));
        let flag = |n: u32| Err(Imm(n));
        let pin = |i, [r, o, z, m]: [u32; 4], to, to_pin| {
            [
                filter,
                name(i),
                flag(r),
                flag(o),
                flag(z),
                flag(m),
                to,
                to_pin,
            ]
        };

        let args = [filter, Err(Ptr(P_NAME)), Err(Imm(0x0060_0000))];
        mapper(a, MAPPER1_REGISTER_FILTER, &args, S_OK)?;
        // B to E: each flag alone, as 2. J: all four.
        mapper(
            a,
            MAPPER1_REGISTER_PIN,
            &pin(0, [2, 0, 0, 0], none, null),
            S_OK,
        )?;
        mapper(
            a,
            MAPPER1_REGISTER_PIN,
            &pin(1, [0, 2, 0, 0], none, null),
            S_OK,
        )?;
        mapper(
            a,
            MAPPER1_REGISTER_PIN,
            &pin(2, [0, 0, 2, 0], none, null),
            S_OK,
        )?;
        mapper(
            a,
            MAPPER1_REGISTER_PIN,
            &pin(3, [0, 0, 0, 2], none, null),
            S_OK,
        )?;
        let args = pin(4, [1, 1, 1, 1], none, null);
        mapper(a, MAPPER1_REGISTER_PIN, &args, E_INVALIDARG)?;
        // K to V: what the pin connects to.
        mapper(a, MAPPER1_REGISTER_PIN, &pin(5, [0; 4], none, peer), S_OK)?;
        mapper(a, MAPPER1_REGISTER_PIN, &pin(6, [0; 4], none, empty), S_OK)?;
        mapper(a, MAPPER1_REGISTER_PIN, &pin(7, [0; 4], other, peer), S_OK)?;
        let args = pin(8, [0; 4], other, empty);
        mapper(a, MAPPER1_REGISTER_PIN, &args, E_INVALIDARG)?;
        let args = pin(9, [0; 4], other, null);
        mapper(a, MAPPER1_REGISTER_PIN, &args, E_INVALIDARG)?;
        // R and S: a pin with a type, registered again as an output.
        mapper(a, MAPPER1_REGISTER_PIN, &pin(10, [0; 4], none, null), S_OK)?;
        let args = [filter, name(10), Ok(M_MAJOR), Ok(M_MINOR)];
        mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, S_OK)?;
        mapper(
            a,
            MAPPER1_REGISTER_PIN,
            &pin(10, [0, 1, 0, 0], none, null),
            S_OK,
        )?;
        // U: no name. T: the filter again.
        let args = [
            filter,
            empty,
            flag(0),
            flag(0),
            flag(0),
            flag(0),
            none,
            null,
        ];
        mapper(a, MAPPER1_REGISTER_PIN, &args, S_OK)?;
        // U's pin takes a type like any other, in the `Types` key that
        // RegisterPin made for it. The probes didn't try this: it is our
        // own rule (`mapper1::find_pin`).
        let args = [filter, empty, Ok(M_MAJOR), Ok(M_MINOR)];
        mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, S_OK)?;
        let args = [filter, Err(Ptr(P_AGAIN)), Err(Imm(0x0040_0001))];
        mapper(a, MAPPER1_REGISTER_FILTER, &args, S_OK)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let keys = filter_keys("filter-mapper-1-pins", exe);

    let class = "CLSID\\{12345678-9ABC-11D0-0102-030405060708}";
    let flags = |[r, o, z, m]: [u32; 4]| {
        format!(
            "\"Direction\"=dword:0000000{o} \"IsRendered\"=dword:0000000{r} \
            \"AllowedZero\"=dword:0000000{z} \"AllowedMany\"=dword:0000000{m}"
        )
    };
    let none = flags([0; 4]);
    let major = "{11111111-1111-1111-1111-111111111111}";
    let minor = "{22222222-2222-2222-2222-222222222222}";
    let other = "{33333333-3333-3333-3333-333333333333}";
    let mut want = vec![
        "[Filter\\{12345678-9ABC-11D0-0102-030405060708}] @=\"Probe again\"".to_string(),
        format!("[{class}] @=\"Class\" \"Merit\"=dword:00400001"),
        format!("[{class}\\InprocServer32] @=\"none.ax\""),
        format!("[{class}\\Pins] {none}"),
        format!("[{class}\\Pins\\Types]"),
        format!("[{class}\\Pins\\Types\\{major}]"),
        format!("[{class}\\Pins\\Types\\{major}\\{minor}]"),
        format!("[{class}\\Pins\\B] {}", flags([1, 0, 0, 0])),
        format!("[{class}\\Pins\\C] {}", flags([0, 1, 0, 0])),
        format!("[{class}\\Pins\\D] {}", flags([0, 0, 1, 0])),
        format!("[{class}\\Pins\\E] {}", flags([0, 0, 0, 1])),
        format!("[{class}\\Pins\\K] {none} \"ConnectsToPin\"=\"Peer\""),
        format!("[{class}\\Pins\\L] {none}"),
        format!(
            "[{class}\\Pins\\M] {none} \"ConnectsToFilter\"=\"{other}\" \"ConnectsToPin\"=\"Peer\""
        ),
        format!("[{class}\\Pins\\R] {}", flags([0, 1, 0, 0])),
        format!("[{class}\\Pins\\R\\Types]"),
        format!("[{class}\\Pins\\R\\Types\\{major}]"),
        format!("[{class}\\Pins\\R\\Types\\{major}\\{minor}]"),
    ];
    for pin in ["B", "C", "D", "E", "K", "L", "M"] {
        want.push(format!("[{class}\\Pins\\{pin}\\Types]"));
    }
    want.sort();
    assert_eq!(keys, want);
}

/// DirectShow's base classes register a DLL's filters through the
/// filter mapper from its DllRegisterServer, as the Indeo 5 codec
/// IR50_32.DLL does when Leadfoot's setup self-registers it (#2182).
/// Windows 98 SE's mapper writes the filter under its category, the
/// DirectShow filters', with its name, CLSID and REGFILTER2.
#[test]
fn the_filter_mapper_registers_a_filter_in_its_category() {
    let mut d = vec![0u8; 0x200];
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(M_CLSID, &CLSID_FILTER_MAPPER2);
    put(M_IID, &IID_IFILTER_MAPPER2);
    put(M_FILTER, &FILTER);
    put(M_MAJOR, &MAJOR);
    put(M_MINOR, &MINOR);
    put(M_OTHER, &[0x33; 16]);
    let name: Vec<u8> = "Test Decoder\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put(M_NAME, &name);
    // REGFILTER2, version 1: one REGFILTERPINS, an input of one type.
    put(M_RF2, &1u32.to_le_bytes());
    put(M_RF2 + 4, &0x0060_0000u32.to_le_bytes());
    put(M_RF2 + 8, &1u32.to_le_bytes());
    put(M_PIN + 28, &1u32.to_le_bytes());
    put(M_BAG_IID, &IID_IPROPERTY_BAG);
    put(M_CATEGORY, &VIDEO_COMPRESSORS);
    let prop: Vec<u8> = "FccHandler\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put(M_PROP, &prop);
    // A VARIANT of VT_I4.
    put(M_VAR, &3u16.to_le_bytes());
    put(M_VAR + 8, &0x3035_5649u32.to_le_bytes());
    let exe = program(IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        let pointers = [
            (M_RF2 + 12, M_PIN),
            (M_PIN, M_NAME),
            (M_PIN + 32, M_TYPES),
            (M_TYPES, M_MAJOR),
            (M_TYPES + 4, M_MINOR),
        ];
        for (at, to) in pointers {
            a.mov(dword_ptr(l.at(at)), l.at(to) as i32)?;
        }
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [Ptr(M_CLSID), Imm(0), Imm(1), Ptr(M_IID), Ptr(M_MAPPER)];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let register = (M_MAPPER, MAPPER_REGISTER_FILTER);
        let args = [
            Ptr(M_FILTER),
            Ptr(M_NAME),
            Imm(0),
            Imm(0),
            Imm(0),
            Ptr(M_RF2),
        ];
        method(a, l, fail, 3, register, &args, S_OK)?;
        // A filter that isn't there can't go.
        let unregister = (M_MAPPER, MAPPER_UNREGISTER_FILTER);
        let args = [Imm(0), Imm(0), Ptr(M_OTHER)];
        method(a, l, fail, 4, unregister, &args, FILE_NOT_FOUND)?;
        // With a moniker asked for, as the Indeo 5 codec registers its
        // decoder among the video compressors, and a value of the
        // caller's own written through its property bag.
        let args = [
            Ptr(M_FILTER),
            Ptr(M_NAME),
            Ptr(M_MONIKER),
            Ptr(M_CATEGORY),
            Imm(0),
            Ptr(M_RF2),
        ];
        method(a, l, fail, 5, register, &args, S_OK)?;
        let bind = (M_MONIKER, MONIKER_BIND_TO_STORAGE);
        let args = [Imm(0), Imm(0), Ptr(M_BAG_IID), Ptr(M_BAG)];
        method(a, l, fail, 6, bind, &args, S_OK)?;
        let args = [Ptr(M_PROP), Ptr(M_VAR)];
        method(a, l, fail, 7, (M_BAG, BAG_WRITE), &args, S_OK)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("filter-mapper", exe, &[]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));

    let file = "target/test_win32_dshow/filter-mapper/REGISTRY.REG";
    let text = rust_dos::dosstr::from_bytes(&fs::read(file).unwrap());
    let key = "HKEY_LOCAL_MACHINE\\Software\\Classes\\CLSID\\\
        {083863F1-70DE-11D0-BD40-00A0C911CE86}\\Instance\\\
        {12345678-9ABC-11D0-0102-030405060708}";
    let value = |name: &str| registry_value(&text, key, name);
    assert_eq!(value("FriendlyName").as_deref(), Some("\"Test Decoder\""));
    assert_eq!(
        value("CLSID").as_deref(),
        Some("\"{12345678-9ABC-11D0-0102-030405060708}\"")
    );
    // The header, the pin, its type, then the two GUIDs.
    let mut data: Vec<u8> = Vec::new();
    for d in [2u32, 0x0060_0000, 1, 0] {
        data.extend(d.to_le_bytes());
    }
    data.extend(b"0pi3");
    for d in [0u32, 0, 1, 0, 0] {
        data.extend(d.to_le_bytes());
    }
    data.extend(b"0ty3");
    for d in [0u32, 56, 72] {
        data.extend(d.to_le_bytes());
    }
    data.extend(MAJOR);
    data.extend(MINOR);
    let hex: Vec<String> = data.iter().map(|b| format!("{:02x}", b)).collect();
    let want = format!("hex:{}", hex.join(","));
    assert_eq!(value("FilterData"), Some(want.clone()));

    let key = "HKEY_LOCAL_MACHINE\\Software\\Classes\\CLSID\\\
        {33D9A760-90C8-11D0-BD43-00A0C911CE86}\\Instance\\\
        {12345678-9ABC-11D0-0102-030405060708}";
    let value = |name: &str| registry_value(&text, key, name);
    assert_eq!(value("FriendlyName").as_deref(), Some("\"Test Decoder\""));
    assert_eq!(value("FilterData"), Some(want));
    assert_eq!(value("FccHandler").as_deref(), Some("dword:30355649"));
}

// IGraphBuilder's, IBaseFilter's, IEnumPins' and IPin's methods for the
// graph's video renderer, as vtable offsets.
const GRAPH_REMOVE_FILTER: i32 = 16;
const GRAPH_FIND_FILTER_BY_NAME: i32 = 24;
const GRAPH_DISCONNECT: i32 = 36;
const GRAPH_CONNECT: i32 = 44;
const FILTER_ENUM_PINS: i32 = 40;
const ENUM_NEXT: i32 = 12;
const ENUM_RESET: i32 = 20;
const PIN_CONNECTED_TO: i32 = 24;
const PIN_CONNECTION_MEDIA_TYPE: i32 = 28;
const PIN_QUERY_PIN_INFO: i32 = 32;
const VFW_E_NOT_FOUND: u32 = 0x8004_0216;

// The places in the renderer test's data, after `data`'s.
const V_IID_MAPPER: u32 = 0x300;
const V_VIDEO_RENDERER: u32 = 0x310;
const V_LG_RENDERER: u32 = 0x330;
const V_MAPPER: u32 = 0x360;
const V_FILTER: u32 = 0x364;
const V_ENUM: u32 = 0x368;
const V_PINS: u32 = 0x36C;
const V_FETCHED: u32 = 0x374;
const V_UPSTREAM: u32 = 0x378;
const V_PEER: u32 = 0x37C;
const V_SECOND: u32 = 0x380;
const V_PINS_AGAIN: u32 = 0x384;
const V_INFO: u32 = 0x400;
const V_TYPE: u32 = 0x510;
const V_SIZE: usize = 0x600;

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Thief finds the renderer RenderFile put in the graph by its name,
/// frees the output pin connected to its one pin, and takes it out, to
/// connect that pin to its own renderer (#2913). Each call's result is
/// the one a probe got from Windows 98 SE's QUARTZ.DLL
/// (`tests/win32/data/win98-graph-renderer.txt`), and the graph is the
/// filter mapper too, as there.
#[test]
fn the_graphs_video_renderer_can_be_found_and_taken_out() {
    let mut d = data();
    d.resize(V_SIZE, 0);
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(V_IID_MAPPER, &IID_IFILTER_MAPPER);
    put(V_VIDEO_RENDERER, &wide("Video Renderer"));
    put(V_LG_RENDERER, &wide("LG Video Renderer"));
    let exe = program(IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(V_IID_MAPPER), Ptr(V_MAPPER)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 5, (V_MAPPER, RELEASE), &[], 1)?;
        let find = GRAPH_FIND_FILTER_BY_NAME;
        let args = [Ptr(V_LG_RENDERER), Ptr(V_FILTER)];
        method(a, l, fail, 6, (GRAPH, find), &args, VFW_E_NOT_FOUND)?;
        let args = [Ptr(V_VIDEO_RENDERER), Ptr(V_FILTER)];
        method(a, l, fail, 7, (GRAPH, find), &args, S_OK)?;
        let args = [Ptr(V_ENUM)];
        method(a, l, fail, 8, (V_FILTER, FILTER_ENUM_PINS), &args, S_OK)?;
        // One pin of the two asked for.
        let args = [Imm(2), Ptr(V_PINS), Ptr(V_FETCHED)];
        method(a, l, fail, 9, (V_ENUM, ENUM_NEXT), &args, S_FALSE)?;
        a.mov(eax, dword_ptr(l.at(V_FETCHED)))?;
        expect(a, fail, 10, 1)?;
        method(a, l, fail, 11, (V_ENUM, RELEASE), &[], 0)?;
        let args = [Ptr(V_UPSTREAM)];
        method(a, l, fail, 12, (V_PINS, PIN_CONNECTED_TO), &args, S_OK)?;
        // The upstream pin names its filter, and both ends give the
        // connection's type.
        let (args, info) = ([Ptr(V_INFO)], PIN_QUERY_PIN_INFO);
        method(a, l, fail, 30, (V_UPSTREAM, info), &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(V_INFO)))?;
        a.test(eax, eax)?;
        a.mov(eax, 0u32)?;
        a.setne(al)?;
        expect(a, fail, 31, 1)?;
        method(a, l, fail, 32, (V_INFO, RELEASE), &[], 1)?;
        let media = PIN_CONNECTION_MEDIA_TYPE;
        let args = [Ptr(V_TYPE)];
        method(a, l, fail, 33, (V_UPSTREAM, media), &args, S_OK)?;
        method(a, l, fail, 34, (V_PINS, media), &args, S_OK)?;
        // Another enumerator gives the same pin.
        let args = [Ptr(V_SECOND)];
        method(a, l, fail, 35, (V_FILTER, FILTER_ENUM_PINS), &args, S_OK)?;
        let args = [Imm(1), Ptr(V_PINS_AGAIN), Imm(0)];
        method(a, l, fail, 36, (V_SECOND, ENUM_NEXT), &args, S_OK)?;
        method(a, l, fail, 37, (V_SECOND, RELEASE), &[], 0)?;
        a.mov(eax, dword_ptr(l.at(V_PINS_AGAIN)))?;
        a.cmp(eax, dword_ptr(l.at(V_PINS)))?;
        a.mov(eax, 0u32)?;
        a.sete(al)?;
        expect(a, fail, 38, 1)?;
        method(a, l, fail, 39, (V_PINS_AGAIN, RELEASE), &[], 3)?;
        let args = [Val(V_UPSTREAM)];
        method(a, l, fail, 13, (GRAPH, GRAPH_DISCONNECT), &args, S_OK)?;
        let args = [Val(V_PINS)];
        method(a, l, fail, 14, (GRAPH, GRAPH_DISCONNECT), &args, S_OK)?;
        let args = [Ptr(V_PEER)];
        let want = VFW_E_NOT_CONNECTED;
        method(a, l, fail, 15, (V_PINS, PIN_CONNECTED_TO), &args, want)?;
        let args = [Val(V_FILTER)];
        method(a, l, fail, 16, (GRAPH, GRAPH_REMOVE_FILTER), &args, S_OK)?;
        let args = [Ptr(V_VIDEO_RENDERER), Ptr(V_PEER)];
        method(a, l, fail, 17, (GRAPH, find), &args, VFW_E_NOT_FOUND)?;
        // Out of the graph, the filter still gives its own pin, which
        // names it.
        let args = [Ptr(V_SECOND)];
        method(a, l, fail, 40, (V_FILTER, FILTER_ENUM_PINS), &args, S_OK)?;
        let args = [Imm(1), Ptr(V_PINS_AGAIN), Imm(0)];
        method(a, l, fail, 41, (V_SECOND, ENUM_NEXT), &args, S_OK)?;
        method(a, l, fail, 42, (V_SECOND, RELEASE), &[], 0)?;
        a.mov(eax, dword_ptr(l.at(V_PINS_AGAIN)))?;
        a.cmp(eax, dword_ptr(l.at(V_PINS)))?;
        a.mov(eax, 0u32)?;
        a.sete(al)?;
        expect(a, fail, 43, 1)?;
        method(a, l, fail, 44, (V_PINS_AGAIN, RELEASE), &[], 2)?;
        let args = [Ptr(V_INFO)];
        method(a, l, fail, 45, (V_PINS, PIN_QUERY_PIN_INFO), &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(V_INFO)))?;
        a.cmp(eax, dword_ptr(l.at(V_FILTER)))?;
        a.mov(eax, 0u32)?;
        a.sete(al)?;
        expect(a, fail, 46, 1)?;
        method(a, l, fail, 47, (V_INFO, RELEASE), &[], 1)?;
        // The program's references are the last ones on the filter, then
        // on its pin, which the filter held; the graph keeps the
        // upstream pin.
        method(a, l, fail, 18, (V_FILTER, RELEASE), &[], 0)?;
        method(a, l, fail, 19, (V_PINS, RELEASE), &[], 0)?;
        method(a, l, fail, 20, (V_UPSTREAM, RELEASE), &[], 1)?;
        method(a, l, fail, 21, (GRAPH, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-renderer", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const OVERLAY_IMPORTS: &[(&str, &[&str])] = &[
    ("KERNEL32.dll", &["ExitProcess"]),
    ("USER32.dll", &["SetWindowPos", "IsWindowVisible"]),
    ("OLE32.dll", &["CoInitialize", "CoCreateInstance"]),
];
const O_SET_WINDOW_POS: usize = 1;
const O_IS_WINDOW_VISIBLE: usize = 2;
const O_CO_INITIALIZE: usize = 3;
const O_CO_CREATE: usize = 4;

const GRAPH_ENUM_FILTERS: i32 = 20;
const ENUM_SKIP: i32 = 16;
const ENUM_CLONE: i32 = 24;
const OVERLAY_GET_PALETTE: i32 = 12;
const OVERLAY_GET_DEFAULT_KEY: i32 = 20;
const OVERLAY_GET_COLOR_KEY: i32 = 24;
const OVERLAY_SET_COLOR_KEY: i32 = 28;
const OVERLAY_GET_WINDOW_HANDLE: i32 = 32;
const OVERLAY_GET_CLIP_LIST: i32 = 36;
const OVERLAY_GET_POSITION: i32 = 40;
const OVERLAY_UNADVISE: i32 = 48;
const VFW_E_ENUM_OUT_OF_SYNC: u32 = 0x8004_0203;
const VFW_E_NO_COLOR_KEY_SET: u32 = 0x8004_021A;
const VFW_E_NOT_OVERLAY_CONNECTION: u32 = 0x8004_021B;
const VFW_E_NO_PALETTE_AVAILABLE: u32 = 0x8004_0220;
const VFW_E_NO_ADVISE_SET: u32 = 0x8004_0239;
const VFW_E_NOT_STOPPED: u32 = 0x8004_0224;

// The places in the test's data, after `data`'s.
const W_IID_WINDOW: u32 = 0x300;
const W_IID_OVERLAY: u32 = 0x310;
const W_WINDOW: u32 = 0x320;
const W_FILTERS: u32 = 0x324;
const W_FILTER: u32 = 0x328;
const W_OWN: u32 = 0x32C;
const W_PINS: u32 = 0x330;
const W_PIN: u32 = 0x334;
const W_OVERLAY: u32 = 0x338;
const W_FILM: u32 = 0x33C;
const W_COPY: u32 = 0x340;
const W_FETCHED: u32 = 0x344;
const W_OTHER: u32 = 0x348;
const W_KEY: u32 = 0x350;
const W_DECODER_NAME: u32 = 0x360;
const W_PIN_NAME: u32 = 0x390;
const W_RENDERER_NAME: u32 = 0x3A0;
const W_SOURCE: u32 = 0x3C0;
const W_DEST: u32 = 0x3D0;

/// The Windows Media Player control (msdxm.ocx) shows a film by the
/// window that the video renderer's pin gives: it turns AutoShow off,
/// walks the graph's filters to the one with IVideoWindow, asks its pin's
/// IOverlay for the window and shows that with SetWindowPos. Without
/// EnumFilters the film in LEGO Knights' Kingdom was heard and never seen.
/// The results are Windows 98 SE's (fixtures/probe-dshow-enum-filters), but
/// for GetPalette's on a display with a palette and the filters that aren't
/// here.
#[test]
fn a_films_window_is_found_through_the_graphs_filters() {
    let mut d = data();
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(W_IID_WINDOW, &quartz(0x56A8_68B4));
    put(W_IID_OVERLAY, &quartz(0x56A8_68A1));
    let exe = program(OVERLAY_IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, O_CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, O_CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let args = [Ptr(W_IID_WINDOW), Ptr(W_WINDOW)];
        method(a, l, fail, 4, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 5, (W_WINDOW, WINDOW_PUT_AUTO_SHOW), &[Imm(0)], S_OK)?;

        // The first filter is the renderer, whose own IVideoWindow works
        // on the same window.
        method(a, l, fail, 6, (GRAPH, GRAPH_ENUM_FILTERS), &[Ptr(W_FILTERS)], S_OK)?;
        let args = [Imm(1), Ptr(W_FILTER), Ptr(W_FETCHED)];
        method(a, l, fail, 7, (W_FILTERS, ENUM_NEXT), &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(W_FETCHED)))?;
        expect(a, fail, 8, 1)?;
        let args = [Ptr(W_IID_WINDOW), Ptr(W_OWN)];
        method(a, l, fail, 9, (W_FILTER, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 10, (W_OWN, WINDOW_GET_VISIBLE), &[Ptr(VALUE)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(VALUE)))?;
        expect(a, fail, 11, 0)?;

        // Its pin gives the window, which the program shows.
        method(a, l, fail, 12, (W_FILTER, FILTER_ENUM_PINS), &[Ptr(W_PINS)], S_OK)?;
        let args = [Imm(1), Ptr(W_PIN), Imm(0)];
        method(a, l, fail, 13, (W_PINS, ENUM_NEXT), &args, S_OK)?;
        let args = [Ptr(W_IID_OVERLAY), Ptr(W_OVERLAY)];
        method(a, l, fail, 14, (W_PIN, QUERY_INTERFACE), &args, S_OK)?;
        let handle = OVERLAY_GET_WINDOW_HANDLE;
        method(a, l, fail, 15, (W_OVERLAY, handle), &[Ptr(W_FILM)], S_OK)?;
        let key = OVERLAY_GET_COLOR_KEY;
        let none = VFW_E_NO_COLOR_KEY_SET;
        method(a, l, fail, 16, (W_OVERLAY, key), &[Ptr(W_KEY)], none)?;
        call(a, l, fail, 17, O_IS_WINDOW_VISIBLE, &[Val(W_FILM)], 0)?;
        // SWP_NOSIZE, SWP_NOMOVE, SWP_NOZORDER, SWP_NOACTIVATE and
        // SWP_SHOWWINDOW.
        let args = [
            Val(W_FILM),
            Imm(0),
            Imm(0),
            Imm(0),
            Imm(0),
            Imm(0),
            Imm(0x57),
        ];
        call(a, l, fail, 18, O_SET_WINDOW_POS, &args, 1)?;
        call(a, l, fail, 19, O_IS_WINDOW_VISIBLE, &[Val(W_FILM)], 1)?;
        for (step, window) in [(20, W_WINDOW), (22, W_OWN)] {
            method(a, l, fail, step, (window, WINDOW_GET_VISIBLE), &[Ptr(VALUE)], S_OK)?;
            a.mov(eax, dword_ptr(l.at(VALUE)))?;
            expect(a, fail, step + 1, u32::MAX)?;
        }

        // The renderer has no overlay. Its position and what shows of it
        // are its window's, and full-screen mode is the graph's alone.
        let key = OVERLAY_GET_DEFAULT_KEY;
        method(a, l, fail, 50, (W_OVERLAY, key), &[Ptr(W_KEY)], S_OK)?;
        a.mov(eax, dword_ptr(l.at(W_KEY)))?;
        expect(a, fail, 51, 3)?;
        let key = OVERLAY_SET_COLOR_KEY;
        let none = VFW_E_NOT_OVERLAY_CONNECTION;
        method(a, l, fail, 52, (W_OVERLAY, key), &[Ptr(W_KEY)], none)?;
        let args = [Ptr(VALUE), Ptr(W_OTHER)];
        let none = VFW_E_NO_PALETTE_AVAILABLE;
        method(a, l, fail, 53, (W_OVERLAY, OVERLAY_GET_PALETTE), &args, none)?;
        let none = VFW_E_NO_ADVISE_SET;
        method(a, l, fail, 54, (W_OVERLAY, OVERLAY_UNADVISE), &[], none)?;
        let args = [Ptr(W_SOURCE), Ptr(W_DEST)];
        method(a, l, fail, 55, (W_OVERLAY, OVERLAY_GET_POSITION), &args, S_OK)?;
        let args = [Ptr(W_SOURCE), Ptr(W_DEST), Ptr(W_OTHER)];
        method(a, l, fail, 56, (W_OVERLAY, OVERLAY_GET_CLIP_LIST), &args, S_OK)?;
        // One rectangle, the whole destination.
        a.mov(ecx, dword_ptr(l.at(W_OTHER)))?;
        a.mov(eax, dword_ptr(ecx + 8))?;
        expect(a, fail, 57, 1)?;
        for (step, at) in [(58, 0), (59, 4), (60, 8), (61, 12)] {
            a.mov(ecx, dword_ptr(l.at(W_OTHER)))?;
            a.mov(eax, dword_ptr(ecx + 32 + at))?;
            a.sub(eax, dword_ptr(l.at(W_DEST + at)))?;
            expect(a, fail, step, 0)?;
        }
        let args = [Ptr(VALUE)];
        let get = (W_OWN, WINDOW_GET_FULL_SCREEN_MODE);
        method(a, l, fail, 62, get, &args, E_NOTIMPL)?;
        let put = (W_OWN, WINDOW_PUT_FULL_SCREEN_MODE);
        method(a, l, fail, 63, put, &[Imm(u32::MAX)], E_NOTIMPL)?;

        // The decoder is next, and then none is left.
        let args = [Imm(2), Ptr(W_OTHER), Imm(0)];
        method(a, l, fail, 24, (W_FILTERS, ENUM_NEXT), &args, E_INVALIDARG)?;
        let args = [Imm(1), Ptr(W_OTHER), Imm(0)];
        method(a, l, fail, 25, (W_FILTERS, ENUM_NEXT), &args, S_OK)?;
        method(a, l, fail, 26, (W_FILTERS, ENUM_NEXT), &args, S_FALSE)?;
        method(a, l, fail, 27, (W_FILTERS, ENUM_SKIP), &[Imm(1)], E_INVALIDARG)?;

        // A skip past the last goes to the end.
        method(a, l, fail, 40, (W_FILTERS, ENUM_RESET), &[], S_OK)?;
        method(a, l, fail, 41, (W_FILTERS, ENUM_SKIP), &[Imm(3)], S_FALSE)?;
        method(a, l, fail, 42, (W_FILTERS, ENUM_NEXT), &args, S_FALSE)?;

        // With a filter gone, the enumerator fails until it is reset; a
        // copy made of it fails too.
        method(a, l, fail, 28, (W_FILTERS, ENUM_RESET), &[], S_OK)?;
        let args = [Val(W_FILTER)];
        method(a, l, fail, 29, (GRAPH, GRAPH_REMOVE_FILTER), &args, S_OK)?;
        // Neither the graph nor the renderer has a film's window then.
        let none = [(64, W_WINDOW, E_NOINTERFACE), (65, W_OWN, VFW_E_NOT_CONNECTED)];
        for (step, window, none) in none {
            method(a, l, fail, step, (window, WINDOW_GET_VISIBLE), &[Ptr(VALUE)], none)?;
        }
        let args = [Imm(1), Ptr(W_OTHER), Ptr(W_FETCHED)];
        let gone = VFW_E_ENUM_OUT_OF_SYNC;
        method(a, l, fail, 30, (W_FILTERS, ENUM_NEXT), &args, gone)?;
        a.mov(eax, dword_ptr(l.at(W_FETCHED)))?;
        expect(a, fail, 31, 0)?;
        method(a, l, fail, 32, (W_FILTERS, ENUM_SKIP), &[Imm(1)], gone)?;
        method(a, l, fail, 33, (W_FILTERS, ENUM_CLONE), &[Ptr(W_COPY)], S_OK)?;
        method(a, l, fail, 34, (W_COPY, ENUM_NEXT), &args, gone)?;
        method(a, l, fail, 35, (W_COPY, RELEASE), &[], 0)?;
        method(a, l, fail, 36, (W_FILTERS, ENUM_RESET), &[], S_OK)?;
        method(a, l, fail, 37, (W_FILTERS, ENUM_NEXT), &args, S_OK)?;
        method(a, l, fail, 38, (W_FILTERS, ENUM_NEXT), &args, S_FALSE)?;
        method(a, l, fail, 39, (W_FILTERS, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-filters", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const FILTER_FIND_PIN: i32 = 44;

/// A program empties its graph by taking out the first filter that
/// EnumFilters gives until there is none. The decoder has to leave the
/// graph too, or the program never gets out of that loop. It is in the
/// graph after the renderer has gone, also when the program hadn't seen
/// it before, and the graph and the decoder find it and its pin by the
/// names they give.
#[test]
fn every_filter_of_a_graph_can_be_taken_out() {
    let mut d = data();
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(W_DECODER_NAME, &wide("MPEG Video Decoder"));
    put(W_PIN_NAME, &wide("Output"));
    put(W_RENDERER_NAME, &wide("Video Renderer"));
    let exe = program(IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(G_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(G_IID_GRAPH),
            Ptr(GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(FILE), Imm(0)];
        method(a, l, fail, 3, (GRAPH, GRAPH_RENDER_FILE), &args, S_OK)?;
        let find = (GRAPH, GRAPH_FIND_FILTER_BY_NAME);
        let args = [Ptr(W_RENDERER_NAME), Ptr(W_FILTER)];
        method(a, l, fail, 4, find, &args, S_OK)?;
        // Not while the film plays.
        let remove = (GRAPH, GRAPH_REMOVE_FILTER);
        let args = [Ptr(G_IID_CONTROL), Ptr(CONTROL)];
        method(a, l, fail, 20, (GRAPH, QUERY_INTERFACE), &args, S_OK)?;
        method(a, l, fail, 21, (CONTROL, CONTROL_RUN), &[], S_FALSE)?;
        let args = [Val(W_FILTER)];
        method(a, l, fail, 22, remove, &args, VFW_E_NOT_STOPPED)?;
        method(a, l, fail, 23, (CONTROL, CONTROL_STOP), &[], S_OK)?;
        method(a, l, fail, 24, (CONTROL, RELEASE), &[], 1)?;
        method(a, l, fail, 5, remove, &[Val(W_FILTER)], S_OK)?;
        method(a, l, fail, 6, (W_FILTER, RELEASE), &[], 0)?;

        // The decoder is left.
        let args = [Ptr(W_FILTERS)];
        method(a, l, fail, 7, (GRAPH, GRAPH_ENUM_FILTERS), &args, S_OK)?;
        let next = [Imm(1), Ptr(W_FILTER), Imm(0)];
        method(a, l, fail, 8, (W_FILTERS, ENUM_NEXT), &next, S_OK)?;
        let args = [Ptr(W_DECODER_NAME), Ptr(W_OTHER)];
        method(a, l, fail, 9, find, &args, S_OK)?;
        a.mov(eax, dword_ptr(l.at(W_OTHER)))?;
        a.mov(ebx, 10)?;
        a.cmp(eax, dword_ptr(l.at(W_FILTER)))?;
        a.jne(fail)?;
        method(a, l, fail, 11, (W_OTHER, RELEASE), &[], 2)?;
        let args = [Ptr(W_PIN_NAME), Ptr(W_PIN)];
        method(a, l, fail, 12, (W_FILTER, FILTER_FIND_PIN), &args, S_OK)?;
        method(a, l, fail, 13, (W_PIN, RELEASE), &[], 1)?;
        method(a, l, fail, 14, remove, &[Val(W_FILTER)], S_OK)?;
        method(a, l, fail, 15, (W_FILTER, RELEASE), &[], 0)?;
        method(a, l, fail, 16, (W_FILTERS, ENUM_RESET), &[], S_OK)?;
        method(a, l, fail, 17, (W_FILTERS, ENUM_NEXT), &next, S_FALSE)?;
        method(a, l, fail, 18, (W_FILTERS, RELEASE), &[], 0)?;
        method(a, l, fail, 19, (GRAPH, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("graph-emptied", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

const MAPPER_IMPORTS: &[(&str, &[&str])] = &[
    (
        "KERNEL32.dll",
        &["ExitProcess", "WaitForSingleObject", "Sleep"],
    ),
    (
        "OLE32.dll",
        &["CoInitialize", "CoCreateInstance", "CoTaskMemFree"],
    ),
];
const CO_TASK_MEM_FREE: usize = 5;

const MAPPER1_ENUM_MATCHING_FILTERS: i32 = 40;

// The places in the enumeration test's data.
const E_CLSID_GRAPH: u32 = 0x00;
const E_IID_GRAPH: u32 = 0x10;
const E_FILTER: u32 = 0x20;
const E_MAJOR: u32 = 0x30;
const E_LOW: u32 = 0x40;
const E_OUT_ONLY: u32 = 0x50;
const E_NONE: u32 = 0x60;
const E_IID_MAPPER: u32 = 0x70;
const E_NAME: u32 = 0x80;
const E_IN: u32 = 0xA0;
const E_OUT: u32 = 0xA8;
const E_OTHER_MAJOR: u32 = 0xB0;
const E_GRAPH: u32 = 0x100;
const E_MAPPER: u32 = 0x104;
const E_ENUM: u32 = 0x108;
const E_REGS: u32 = 0x10C;
const E_FETCHED: u32 = 0x114;

/// IFilterMapper::EnumMatchingFilters, through a graph, as Thief finds
/// the video renderer it registered (#2913): the filters of at least
/// the merit asked for with an input pin of the type asked for, each in
/// a REGFILTER whose name is in the same block of the task heap.
#[test]
fn the_first_filter_mapper_enumerates_the_matching_filters() {
    let mut d = vec![0u8; 0x200];
    let mut put = |at: u32, bytes: &[u8]| {
        d[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    };
    put(E_CLSID_GRAPH, &CLSID_FILTER_GRAPH);
    put(E_IID_GRAPH, &IID_IGRAPH_BUILDER);
    put(E_FILTER, &FILTER);
    put(E_MAJOR, &MAJOR);
    put(E_LOW, &[0x33; 16]);
    put(E_OUT_ONLY, &[0x44; 16]);
    put(E_IID_MAPPER, &IID_IFILTER_MAPPER);
    put(E_NAME, &wide("Probe filter"));
    put(E_IN, &wide("In"));
    put(E_OUT, &wide("Out"));
    put(E_OTHER_MAJOR, &[0x55; 16]);
    let exe = program(MAPPER_IMPORTS, &d, |a, l| {
        let mut fail = a.create_label();
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        let args = [
            Ptr(E_CLSID_GRAPH),
            Imm(0),
            Imm(1),
            Ptr(E_IID_GRAPH),
            Ptr(E_GRAPH),
        ];
        call(a, l, fail, 2, CO_CREATE, &args, S_OK)?;
        let args = [Ptr(E_IID_MAPPER), Ptr(E_MAPPER)];
        method(a, l, fail, 3, (E_GRAPH, QUERY_INTERFACE), &args, S_OK)?;

        let mut step = 10;
        let mut mapper = |a: &mut CodeAssembler, offset, parts: &[Result<u32, Arg>], want| {
            step += 1;
            method(a, l, fail, step, (E_MAPPER, offset), &by_value(parts), want)
        };
        let none = Ok(E_NONE);
        let (zero, one) = (Err(Imm(0)), Err(Imm(1)));
        let name = Err(Ptr(E_NAME));
        // The filter that matches, one of too low a merit, and one with
        // no input pin.
        let filters = [
            (E_FILTER, 0x0040_0000, E_IN, zero),
            (E_LOW, 0x003F_FFFF, E_IN, zero),
            (E_OUT_ONLY, 0x0080_0000, E_OUT, one),
        ];
        for (filter, merit, pin, output) in filters {
            let args = [Ok(filter), name, Err(Imm(merit))];
            mapper(a, MAPPER1_REGISTER_FILTER, &args, S_OK)?;
            let pin = Err(Ptr(pin));
            let args = [Ok(filter), pin, zero, output, zero, zero, none, zero];
            mapper(a, MAPPER1_REGISTER_PIN, &args, S_OK)?;
            let args = [Ok(filter), pin, Ok(E_MAJOR), none];
            mapper(a, MAPPER1_REGISTER_PIN_TYPE, &args, S_OK)?;
        }
        let enumerate = |major| {
            [
                Err(Ptr(E_ENUM)),
                Err(Imm(0x0040_0000)),
                one,
                Ok(major),
                none,
                zero,
                zero,
                none,
                none,
            ]
        };
        mapper(a, MAPPER1_ENUM_MATCHING_FILTERS, &enumerate(E_NONE), S_OK)?;

        // Steps 30 on: one filter of the two asked for, then none.
        let args = [Imm(2), Ptr(E_REGS), Ptr(E_FETCHED)];
        method(a, l, fail, 30, (E_ENUM, ENUM_NEXT), &args, S_FALSE)?;
        a.mov(eax, dword_ptr(l.at(E_FETCHED)))?;
        expect(a, fail, 31, 1)?;
        a.mov(ecx, dword_ptr(l.at(E_REGS)))?;
        a.mov(eax, dword_ptr(ecx))?;
        expect(a, fail, 32, 0x1234_5678)?;
        a.mov(eax, dword_ptr(ecx + 16))?;
        a.sub(eax, ecx)?;
        expect(a, fail, 33, 20)?;
        a.movzx(eax, word_ptr(ecx + 20))?;
        expect(a, fail, 34, 'P' as u32)?;
        push(a, l, &[Val(E_REGS)])?;
        a.call(l.import(CO_TASK_MEM_FREE))?;
        let args = [Imm(1), Ptr(E_REGS), Ptr(E_FETCHED)];
        method(a, l, fail, 36, (E_ENUM, ENUM_NEXT), &args, S_FALSE)?;
        a.mov(eax, dword_ptr(l.at(E_FETCHED)))?;
        expect(a, fail, 37, 0)?;
        method(a, l, fail, 38, (E_ENUM, ENUM_RESET), &[], S_OK)?;
        let args = [Imm(1), Ptr(E_REGS), Imm(0)];
        method(a, l, fail, 39, (E_ENUM, ENUM_NEXT), &args, S_OK)?;
        push(a, l, &[Val(E_REGS)])?;
        a.call(l.import(CO_TASK_MEM_FREE))?;
        method(a, l, fail, 41, (E_ENUM, RELEASE), &[], 0)?;

        // 42 on: an input type no filter has.
        let args = by_value(&enumerate(E_OTHER_MAJOR));
        let enum_matching = (E_MAPPER, MAPPER1_ENUM_MATCHING_FILTERS);
        method(a, l, fail, 42, enum_matching, &args, S_OK)?;
        let args = [Imm(1), Ptr(E_REGS), Ptr(E_FETCHED)];
        method(a, l, fail, 43, (E_ENUM, ENUM_NEXT), &args, S_FALSE)?;
        method(a, l, fail, 44, (E_ENUM, RELEASE), &[], 0)?;
        method(a, l, fail, 45, (E_MAPPER, RELEASE), &[], 1)?;
        method(a, l, fail, 46, (E_GRAPH, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))
    });
    let mut cpu = machine("filter-mapper-enum", exe, &[]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}

/// Motocross Madness 2 passes BLADE.DLL's DirectDraw COM wrapper to
/// IAMMultiMediaStream::AddMediaStream instead of a built-in IDirectDraw
/// pointer. AddMediaStream must query the object for IID_IDirectDraw,
/// keep the returned interface, and use it in GetDirectDraw,
/// SetDirectDraw, CreateSample (when surface is NULL), and Release.
#[test]
fn a_multimedia_stream_accepts_a_programs_ddraw_wrapper() {
    const IMPORTS_DD: &[(&str, &[&str])] = &[
        (
            "KERNEL32.dll",
            &["ExitProcess", "WaitForSingleObject", "Sleep"],
        ),
        ("OLE32.dll", &["CoInitialize", "CoCreateInstance"]),
        ("DDRAW.dll", &["DirectDrawCreate"]),
    ];
    const DD_CREATE: usize = 5;
    const DDSTREAM_GET_DIRECT_DRAW: i32 = 44;
    const DDSTREAM_SET_DIRECT_DRAW: i32 = 48;
    const DD_CREATE_SURFACE: i32 = 24;
    const DD_SET_COOP: i32 = 80;
    const IID_DD1: [u8; 16] = guid(
        0x6C14_DB80,
        0xA733,
        0x11CE,
        [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60],
    );
    // Wrapper COM object layout inside the 0x500-byte data section.
    const W_IID_DD1: u32 = 0x380;
    const W_REAL_DD: u32 = 0x390;
    const W_OUT_DD: u32 = 0x394;
    const W_OBJ: u32 = 0x3A0;
    const W_REFS: u32 = 0x3A4;
    const W_QI_CALLS: u32 = 0x3A8;
    const W_ADDREF_CALLS: u32 = 0x3AC;
    const W_RELEASE_CALLS: u32 = 0x3B0;
    const W_CREATE_CALLS: u32 = 0x3B4;
    const W_BAD_OBJ: u32 = 0x3B8;
    const W_VT: u32 = 0x3C0;
    const W_BAD_VT: u32 = 0x400;

    let mut d = data();
    d.resize(0x480, 0);
    d[W_IID_DD1 as usize..W_IID_DD1 as usize + 16].copy_from_slice(&IID_DD1);
    d[W_REFS as usize..W_REFS as usize + 4].copy_from_slice(&1u32.to_le_bytes());

    let exe = program(IMPORTS_DD, &d, |a, l| {
        let mut fail = a.create_label();
        let mut qi = a.create_label();
        let mut addref = a.create_label();
        let mut release = a.create_label();
        let mut create_surf = a.create_label();
        let mut bad_qi = a.create_label();
        let mut qi_no = a.create_label();

        // Populate W_OBJ -> W_VT and W_BAD_OBJ -> W_BAD_VT.
        vtable(
            a,
            l,
            W_VT,
            &[qi, addref, release, bad_qi, bad_qi, bad_qi, create_surf],
        )?;
        a.mov(dword_ptr(l.at(W_OBJ)), eax)?;
        vtable(a, l, W_BAD_VT, &[bad_qi])?;
        a.mov(dword_ptr(l.at(W_BAD_OBJ)), eax)?;

        // 1: CoInitialize + DirectDrawCreate for the inner built-in IDirectDraw.
        call(a, l, fail, 1, CO_INITIALIZE, &[Imm(0)], S_OK)?;
        call(
            a,
            l,
            fail,
            2,
            DD_CREATE,
            &[Imm(0), Ptr(W_REAL_DD), Imm(0)],
            S_OK,
        )?;
        method(
            a,
            l,
            fail,
            29,
            (W_REAL_DD, DD_SET_COOP),
            &[Imm(0), Imm(8)],
            S_OK,
        )?;
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(MMS)];
        call(a, l, fail, 3, CO_CREATE, &args, S_OK)?;
        method(
            a,
            l,
            fail,
            4,
            (MMS, MMS_INITIALIZE),
            &[Imm(0), Imm(0), Imm(0)],
            S_OK,
        )?;

        // 5: On Win98SE AMSTREAM.DLL, a guest COM object whose QueryInterface
        // declines IID_IDirectDraw still creates a video stream with no DirectDraw.
        let args = [Ptr(G_CLSID_MMS), Imm(0), Imm(1), Ptr(G_IID_MMS), Ptr(GRAPH)];
        call(a, l, fail, 34, CO_CREATE, &args, S_OK)?;
        method(
            a,
            l,
            fail,
            35,
            (GRAPH, MMS_INITIALIZE),
            &[Imm(0), Imm(0), Imm(0)],
            S_OK,
        )?;
        let args = [Ptr(W_BAD_OBJ), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 5, (GRAPH, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        method(a, l, fail, 36, (GRAPH, RELEASE), &[], 0)?;

        // 6: A guest COM wrapper that answers IID_IDirectDraw succeeds;
        // a duplicate video stream fails with MS_E_PURPOSEID without leaking a ref.
        let args = [Ptr(W_OBJ), Ptr(G_VIDEO), Imm(0), Imm(0)];
        method(a, l, fail, 6, (MMS, MMS_ADD_MEDIA_STREAM), &args, S_OK)?;
        method(
            a,
            l,
            fail,
            30,
            (MMS, MMS_ADD_MEDIA_STREAM),
            &args,
            0x8004_0402,
        )?;
        a.mov(eax, dword_ptr(l.at(W_QI_CALLS)))?;
        expect(a, fail, 7, 1)?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        expect(a, fail, 8, 2)?;

        // 9: OpenFile + GetMediaStream + QueryInterface(IDirectDrawMediaStream).
        method(
            a,
            l,
            fail,
            9,
            (MMS, MMS_OPEN_FILE),
            &[Ptr(FILE), Imm(0)],
            S_OK,
        )?;
        method(
            a,
            l,
            fail,
            10,
            (MMS, MMS_GET_MEDIA_STREAM),
            &[Ptr(G_VIDEO), Ptr(STREAM)],
            S_OK,
        )?;
        method(
            a,
            l,
            fail,
            11,
            (STREAM, QUERY_INTERFACE),
            &[Ptr(G_IID_DDSTREAM), Ptr(DDSTREAM)],
            S_OK,
        )?;

        // 12: GetDirectDraw returns the wrapper and calls AddRef on it.
        method(
            a,
            l,
            fail,
            12,
            (DDSTREAM, DDSTREAM_GET_DIRECT_DRAW),
            &[Ptr(W_OUT_DD)],
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_OUT_DD)))?;
        expect(a, fail, 13, l.at(W_OBJ) as u32)?;
        a.mov(eax, dword_ptr(l.at(W_ADDREF_CALLS)))?;
        expect(a, fail, 14, 1)?;
        method(a, l, fail, 15, (W_OUT_DD, RELEASE), &[], 2)?;

        // 16: CreateSample(NULL, ...) before SetFormat (v.format == None)
        // and after SetFormat both delegate CreateSurface through the wrapper.
        // While a sample is alive, SetDirectDraw with the same wrapper is a
        // no-op (S_OK, no AddRef) and a different pointer returns MS_E_SAMPLEALLOC.
        let args = [Imm(0), Imm(0), Imm(0), Ptr(SAMPLE)];
        method(
            a,
            l,
            fail,
            31,
            (DDSTREAM, DDSTREAM_CREATE_SAMPLE),
            &args,
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_CREATE_CALLS)))?;
        expect(a, fail, 32, 1)?;
        method(
            a,
            l,
            fail,
            37,
            (DDSTREAM, DDSTREAM_SET_DIRECT_DRAW),
            &[Ptr(W_OBJ)],
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        expect(a, fail, 38, 2)?;
        method(
            a,
            l,
            fail,
            39,
            (DDSTREAM, DDSTREAM_SET_DIRECT_DRAW),
            &[Ptr(W_BAD_OBJ)],
            0x8004_0401,
        )?;
        method(a, l, fail, 33, (SAMPLE, RELEASE), &[], 0)?;
        method(
            a,
            l,
            fail,
            16,
            (DDSTREAM, DDSTREAM_SET_FORMAT),
            &[Ptr(FORMAT), Imm(0)],
            S_OK,
        )?;
        method(
            a,
            l,
            fail,
            17,
            (DDSTREAM, DDSTREAM_CREATE_SAMPLE),
            &args,
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_CREATE_CALLS)))?;
        expect(a, fail, 18, 2)?;
        method(a, l, fail, 19, (SAMPLE, RELEASE), &[], 0)?;

        // 20: SetDirectDraw(NULL) releases the wrapper, and GetDirectDraw then
        // returns S_OK with *out == NULL (matching Win98SE AMSTREAM.DLL).
        method(
            a,
            l,
            fail,
            20,
            (DDSTREAM, DDSTREAM_SET_DIRECT_DRAW),
            &[Imm(0)],
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        expect(a, fail, 21, 1)?;
        method(
            a,
            l,
            fail,
            42,
            (DDSTREAM, DDSTREAM_GET_DIRECT_DRAW),
            &[Ptr(W_OUT_DD)],
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_OUT_DD)))?;
        expect(a, fail, 43, 0)?;

        // 22: SetDirectDraw(W_OBJ) re-attaches it via AddRef (not QueryInterface);
        // W_QI_CALLS is 2 (AddMediaStream + IUnknown identity check in step 39).
        // Releasing MMS and STREAM first leaves DDSTREAM to drop the last ref.
        method(
            a,
            l,
            fail,
            22,
            (DDSTREAM, DDSTREAM_SET_DIRECT_DRAW),
            &[Ptr(W_OBJ)],
            S_OK,
        )?;
        a.mov(eax, dword_ptr(l.at(W_ADDREF_CALLS)))?;
        expect(a, fail, 40, 2)?;
        a.mov(eax, dword_ptr(l.at(W_QI_CALLS)))?;
        expect(a, fail, 41, 2)?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        expect(a, fail, 23, 2)?;
        method(a, l, fail, 24, (MMS, RELEASE), &[], 0)?;
        method(a, l, fail, 25, (STREAM, RELEASE), &[], 1)?;
        method(a, l, fail, 26, (DDSTREAM, RELEASE), &[], 0)?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        expect(a, fail, 27, 1)?;
        method(a, l, fail, 28, (W_REAL_DD, RELEASE), &[], 0)?;
        exit(a, l, &mut fail, Imm(0))?;

        // Wrapper QueryInterface(this, riid, ppv): checks IID_DD1, increments refs, returns this.
        a.set_label(&mut qi)?;
        a.inc(dword_ptr(l.at(W_QI_CALLS)))?;
        a.push(esi)?;
        a.push(edi)?;
        a.mov(esi, dword_ptr(esp + 16))?; // riid
        a.mov(edi, l.at(W_IID_DD1) as u32)?;
        a.mov(ecx, 4)?;
        a.repe().cmpsd()?;
        a.pop(edi)?;
        a.pop(esi)?;
        a.jne(qi_no)?;
        a.inc(dword_ptr(l.at(W_REFS)))?;
        a.mov(eax, dword_ptr(esp + 4))?; // this
        a.mov(ecx, dword_ptr(esp + 12))?; // ppv
        a.mov(dword_ptr(ecx), eax)?;
        a.xor(eax, eax)?;
        a.ret_1(12)?;
        a.set_label(&mut qi_no)?;
        a.mov(ecx, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(ecx), 0)?;
        a.mov(eax, E_NOINTERFACE)?;
        a.ret_1(12)?;

        // Wrapper AddRef(this).
        a.set_label(&mut addref)?;
        a.inc(dword_ptr(l.at(W_ADDREF_CALLS)))?;
        a.inc(dword_ptr(l.at(W_REFS)))?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        a.ret_1(4)?;

        // Wrapper Release(this).
        a.set_label(&mut release)?;
        a.inc(dword_ptr(l.at(W_RELEASE_CALLS)))?;
        a.dec(dword_ptr(l.at(W_REFS)))?;
        a.mov(eax, dword_ptr(l.at(W_REFS)))?;
        a.ret_1(4)?;

        // Wrapper CreateSurface(this, desc, out, unk): delegates to W_REAL_DD->CreateSurface.
        a.set_label(&mut create_surf)?;
        a.inc(dword_ptr(l.at(W_CREATE_CALLS)))?;
        a.push(dword_ptr(esp + 16))?; // unk
        a.push(dword_ptr(esp + 16))?; // out (shifted +4)
        a.push(dword_ptr(esp + 16))?; // desc (shifted +8)
        a.mov(eax, dword_ptr(l.at(W_REAL_DD)))?;
        a.push(eax)?;
        a.mov(ecx, dword_ptr(eax))?;
        a.call(dword_ptr(ecx + DD_CREATE_SURFACE))?;
        a.ret_1(16)?;

        // Bad object QueryInterface: always returns E_NOINTERFACE.
        a.set_label(&mut bad_qi)?;
        a.mov(ecx, dword_ptr(esp + 12))?;
        a.mov(dword_ptr(ecx), 0)?;
        a.mov(eax, E_NOINTERFACE)?;
        a.ret_1(12)
    });
    let mut cpu = machine("stream-guest-ddraw", exe, &[("CLIP.AVI", clip())]);
    let code = run(&mut cpu);
    assert_eq!(code, 0, "{}", printed(&cpu));
}
