//! MSVCRT.DLL: the C runtime of Visual C++ 4.2 to 6, which programs built
//! with `/MD` import instead of linking their own. Its functions are
//! written in Rust on what KERNEL32 and DOS have; its state is in the
//! DLL's data section and on a heap of its own, in the program's memory,
//! so it is per process and goes into saved states with the memory. The
//! heap goes at the last FreeLibrary (`term`), with every block on it, as
//! Windows 98 destroys the runtime's heap.
//!
//! The variables programs import as data (`_iob`, `_environ`, `_pctype`,
//! `__mb_cur_max` and the others) are in that section, filled for each
//! process when it is made (`init`). Per thread there is a block on the
//! heap with `errno`, `strtok`'s place, `rand`'s seed and the buffers
//! `asctime` and `_ecvt` return (`thread_block`).
//!
//! Functions that call back into the program (`qsort`, `_initterm`,
//! `exit`'s `atexit` functions, signal handlers, `_except_handler3`'s
//! filters) do so through `call` (call.rs): each step is a function in
//! `CONTS`, run when the program's function returns.

mod apis;
pub(super) mod cxx;
pub(super) mod format;
mod io;
mod iostream;
mod math;
mod mbcs;
pub(super) mod startup;
mod stdio;
mod strftime;
mod string;
mod time;
mod undname;

pub(super) use iostream::{class_of, is_iostream};
pub(super) use mbcs::{mbschr, mbspbrk};
pub(super) use startup::split_command_line;
pub(super) use stdio::vsnprintf;
pub(super) use strftime::strftime;
pub(super) use time::{localtime, time};

use super::call::{self, Call};
use super::heap::Heap;
use super::memory::{Memory, PAGE};
use super::stubs::{Dll, Handler, Var};
use crate::bus::Bus;
use crate::cpu::Cpu;

/// Windows 95's own DLLs are from BFB00000h up, KERNEL32 at the top;
/// MSVCRT goes below them, so the ones still to come get their places.
pub static DLL: Dll = Dll {
    name: "MSVCRT.DLL",
    base: 0xBF80_0000,
    apis: apis::APIS,
    vars: VARS,
    init: Some(init),
    term: Some(term),
    vtables: &[],
    resources: None,
};

/// Streams in `_iob`, and streams there can be at all (`_NSTREAM_`).
const IOB_ENTRIES: u32 = 20;
const MAX_STREAMS: u32 = 512;
/// A FILE's size, as `_iobuf` is laid out.
const FILE_SIZE: u32 = 32;
/// File descriptors there can be (64 blocks for `__pioinfo`'s 64
/// pointers), in blocks of `IOINFO_BLOCK`, and the size of each one's
/// `ioinfo` (`io.rs`).
const MAX_FDS: u32 = 2048;
const IOINFO_BLOCK: u32 = 32;
const IOINFO_SIZE: u32 = 36;
/// Threads whose blocks are kept, as (thread id, block).
const MAX_THREADS: u32 = 64;
/// `_sys_errlist`'s messages.
const SYS_NERR: u32 = 43;

/// The variables, by their place in `VARS`.
const V_IOB: usize = 0;
const V_ENVIRON: usize = 1;
const V_INITENV: usize = 2;
const V_ARGC: usize = 3;
const V_ARGV: usize = 4;
const V_ACMDLN: usize = 5;
const V_PGMPTR: usize = 6;
const V_FMODE: usize = 7;
const V_COMMODE: usize = 8;
const V_OSVER: usize = 10;
const V_WINVER: usize = 11;
const V_WINMAJOR: usize = 12;
const V_WINMINOR: usize = 13;
const V_CTYPE: usize = 14;
const V_PCTYPE: usize = 15;
const V_PWCTYPE: usize = 16;
const V_MB_CUR_MAX: usize = 17;
const V_MBCTYPE: usize = 18;
const V_SYS_NERR: usize = 19;
const V_SYS_ERRLIST: usize = 20;
const V_TIMEZONE: usize = 21;
const V_DAYLIGHT: usize = 22;
const V_TZNAME: usize = 24;
const V_HUGE: usize = 25;
const V_WENVIRON: usize = 26;
const V_WINITENV: usize = 27;
const V_WARGV: usize = 28;
const V_WCMDLN: usize = 29;
const V_WPGMPTR: usize = 30;
const V_LC_CODEPAGE: usize = 31;
const V_MBCASEMAP: usize = 34;
const V_WCTYPE: usize = 35;
const V_ERRTEXT: usize = 36;
const V_TZTEXT: usize = 37;
const V_PIOINFO: usize = 38;
const V_STREAMS: usize = 39;
const V_THREADS: usize = 40;
const V_STATE: usize = 41;
const V_RTTI: usize = 44;
const V_TYPE_INFO_COL: usize = 45;
const V_TYPE_INFO_VTABLE: usize = 46;
const V_EXCEPTION_COL: usize = 47;
const V_EXCEPTION_VTABLE: usize = 48;
const V_BAD_CAST_COL: usize = 49;
const V_BAD_CAST_VTABLE: usize = 50;
const V_BAD_TYPEID_COL: usize = 51;
const V_BAD_TYPEID_VTABLE: usize = 52;
const V_NON_RTTI_COL: usize = 53;
const V_NON_RTTI_VTABLE: usize = 54;
const V_BADIOINFO: usize = 55;
const V_LC_TIME_C: usize = 56;
const V_IOSTREAM: usize = 57;
const V_CTYPE_LOCALE: usize = 58;
const V_CIN: usize = 59;
const V_COUT: usize = 60;
const V_CERR: usize = 61;
const V_CLOG: usize = 62;
const V_ISTREAM_WITHASSIGN_VTABLE: usize = 63;
const V_OSTREAM_WITHASSIGN_VTABLE: usize = 64;
const V_STANDARD_FILEBUFS: usize = 65;
const V_FILEINFO: usize = 66;
const V_AEXIT_RTN: usize = 67;
const V_BASEMAJOR: usize = 68;
const V_BASEMINOR: usize = 69;
const V_BASEVERSION: usize = 70;
const V_CPUMODE: usize = 71;
const V_OSMAJOR: usize = 72;
const V_OSMINOR: usize = 73;
const V_OSMODE: usize = 74;
const V_OSVERSION: usize = 75;

const fn var(name: &'static str, ordinal: u16, size: u32) -> Var {
    Var {
        name,
        ordinal,
        size,
    }
}

/// The variables. Append only, as the functions.
static VARS: &[Var] = &[
    var("_iob", 276, IOB_ENTRIES * FILE_SIZE),
    var("_environ", 199, 4),
    var("__initenv", 90, 4),
    var("__argc", 80, 4),
    var("__argv", 81, 4),
    var("_acmdln", 144, 4),
    var("_pgmptr", 400, 4),
    var("_fmode", 232, 4),
    var("_commode", 182, 4),
    var("_adjust_fdiv", 158, 4),
    var("_osver", 394, 4),
    var("_winver", 525, 4),
    var("_winmajor", 523, 4),
    var("_winminor", 524, 4),
    var("_ctype", 190, 257 * 2),
    var("_pctype", 399, 4),
    var("_pwctype", 408, 4),
    var("__mb_cur_max", 98, 4),
    var("_mbctype", 342, 257),
    var("_sys_nerr", 463, 4),
    var("_sys_errlist", 462, SYS_NERR * 4),
    var("_timezone", 467, 4),
    var("_daylight", 192, 4),
    var("_dstbias", 193, 4),
    var("_tzname", 470, 8),
    var("_HUGE", 71, 8),
    var("_wenviron", 502, 4),
    var("__winitenv", 141, 4),
    var("__wargv", 139, 4),
    var("_wcmdln", 488, 4),
    var("_wpgmptr", 531, 4),
    var("__lc_codepage", 94, 4),
    var("__lc_collate_cp", 95, 4),
    var("__lc_handle", 96, 24),
    var("_mbcasemap", 332, 256),
    // The DLL's own: the wide character classes `_pwctype` points at,
    // the text `_sys_errlist` and `_tzname` point at; then the blocks of
    // file descriptors, exported for MSVCIRT; then the DLL's own again:
    // the streams there are, the threads' blocks and the rest (`S_*`).
    var("wctype", 0, 256 * 2),
    var("errtext", 0, 2048),
    var("tztext", 0, 64),
    var("__pioinfo", 128, MAX_FDS / IOINFO_BLOCK * 4),
    var("streams", 0, MAX_STREAMS * 4),
    var("threads", 0, MAX_THREADS * 8),
    var("state", 0, 0x200),
    // setlocale's guards: MSVCRT counts a thread in the first while it
    // changes the locale, and MSVCP60's locale code counts itself in the
    // second while it reads the locale without the lock. setlocale here
    // changes it in one go, so the first stays 0.
    var("__setlc_active", 131, 4),
    var("__unguarded_readlc_active", 138, 4),
    // The C++ classes' type descriptors, hierarchies and throw
    // information (cxx.rs), then each class's vtable after a word that
    // points to its complete object locator: type_info's, which isn't
    // exported, and the exception classes'.
    var("rtti", 0, cxx::RTTI_SIZE),
    var("type_info locator", 0, 8),
    var("type_info vtable", 0, 4),
    var("exception locator", 0, 8),
    var("??_7exception@@6B@", 26, 8),
    var("bad_cast locator", 0, 8),
    var("??_7bad_cast@@6B@", 24, 8),
    var("bad_typeid locator", 0, 8),
    var("??_7bad_typeid@@6B@", 25, 8),
    var("__non_rtti_object locator", 0, 8),
    var("??_7__non_rtti_object@@6B@", 23, 8),
    // The descriptor -1's entry, which MSVCIRT reads for a stream with
    // no descriptor.
    var("__badioinfo", 82, IOINFO_SIZE),
    // The "C" locale's names of days and months and its date and time
    // formats, as strftime takes them (strftime.rs).
    var("lc_time_c", 0, strftime::LC_TIME_C_SIZE),
    // The old iostream classes' tables of virtual base offsets and their
    // vtables (iostream.rs).
    var("iostream", 0, iostream::TABLES_SIZE),
    // Active LC_CTYPE table pointed to by `_pctype` when not in `"C"`,
    // leaving `_ctype` unchanged as real Windows 98 SE does.
    var("ctype_locale", 0, 257 * 2),
    // The old iostream library's standard streams, which MSVCIRT.DLL
    // forwards here, and their classes' vtables (iostream.rs): an
    // istream_withassign is a vbptr, `istream`'s two fields and its
    // `ios`, an ostream_withassign a vbptr, `ostream`'s field and its
    // `ios`.
    var("?cin@@3Vistream_withassign@@A", 818, 0x5C),
    var("?cout@@3Vostream_withassign@@A", 819, 0x58),
    var("?cerr@@3Vostream_withassign@@A", 820, 0x58),
    var("?clog@@3Vostream_withassign@@A", 821, 0x58),
    var("??_7istream_withassign@@6B@", 822, 4),
    var("??_7ostream_withassign@@6B@", 823, 4),
    // The standard streams' four filebufs.
    var("standard_filebufs", 0, 4 * 0x58),
    var("_fileinfo", 220, 4),
    var("_aexit_rtn", 159, 4),
    // The variables of CRTDLL.DLL's that MSVCRT doesn't have, for its
    // forwarders alone (forwarders.rs).
    var("_basemajor_dll", 827, 4),
    var("_baseminor_dll", 828, 4),
    var("_baseversion_dll", 829, 4),
    var("_cpumode_dll", 830, 4),
    var("_osmajor_dll", 831, 4),
    var("_osminor_dll", 832, 4),
    var("_osmode_dll", 833, 4),
    var("_osversion_dll", 834, 4),
];

/// Whether the export `name` is there for CRTDLL.DLL's forwarders alone:
/// Windows' MSVCRT.DLL doesn't have it.
pub fn is_crtdlls(name: &str) -> bool {
    name.ends_with("_dll") || name.ends_with("_crtdll") || name == "__GetMainArgs"
}

/// The places in the `state` variable: the application type, the
/// `atexit` table (its address, count and room), `_set_new_mode`'s mode,
/// the handler `__setusermatherr` set, `signal`'s handlers (one for each
/// signal number below 32), `_set_error_mode`'s mode and `_onexit`'s
/// `__dllonexit` lock. They are all here, in the order of their places,
/// so that a new one can't take a place another one has (#898).
const S_APP_TYPE: u32 = 0x00;
const S_ATEXIT: u32 = 0x04;
const S_ATEXIT_COUNT: u32 = 0x08;
const S_ATEXIT_ROOM: u32 = 0x0C;
const S_NEW_MODE: u32 = 0x10;
const S_MATHERR: u32 = 0x14;
const S_ERROR_MODE: u32 = 0x18;
const S_EXITING: u32 = 0x1C;
const S_UMASK: u32 = 0x20;
const S_TEMP_COUNT: u32 = 0x24;
const S_MBCP: u32 = 0x28;
/// When the process started, by GetTickCount, for `clock`.
const S_START: u32 = 0x2C;
/// tmpnam's calls so far.
const S_TMPNAM_COUNT: u32 = 0x30;
/// The handle of the runtime's heap.
const S_HEAP: u32 = 0x34;
/// The locale (0 "C", 1 the system's), and how many `__finally` blocks
/// an unwind is running (`startup.rs`).
const S_LOCALE: u32 = 0x38;
const S_ABNORMAL: u32 = 0x3C;
/// The handler `_set_new_handler` set.
const S_NEW_HANDLER: u32 = 0x40;
/// LC_CTYPE's locale (0 "C", 1 the system's), which the multibyte and
/// wide characters convert by, whatever the other categories are.
const S_CTYPE: u32 = 0x44;
/// The process's unhandled exception filter before `init` put the
/// runtime's in its place, which the runtime's calls.
const S_PREV_FILTER: u32 = 0x48;
/// Whether the runtime took the process's filter: `TAKEN` (`init`,
/// `take_filter`), or `LEFT` while it was loaded for CRTDLL.DLL's
/// forwarders only (`leave_filter`), when the last FreeLibrary leaves the
/// filter as it is. 0 in a save state of a build before these, where
/// `term` does what those builds did.
const S_FILTER_KEPT: u32 = 0x4C;
const LEFT: u32 = 1;
const TAKEN: u32 = 2;
const S_SIGNALS: u32 = 0x80;
/// The locale's names and `lconv`, and the texts it points to
/// (`startup.rs`).
const S_LOCALE_C: u32 = 0x100;
const S_LOCALE_NATIVE: u32 = 0x108;
const S_LCONV: u32 = 0x130;
const S_LCONV_TEXT: u32 = 0x160;

/// A thread's block: its errno and _doserrno, rand's seed, strtok's
/// place (_mbstok's too) and wcstok's, the translator _set_se_translator
/// set, the floating-point error signal's code, and the buffers of
/// gmtime, asctime, tmpnam, the ecvt family, _wasctime, the exception
/// the running catch block took (its record and context, for `throw;`),
/// the terminate and unexpected handlers, and room for what a function
/// writes for a KERNEL32 one it calls.
const T_ERRNO: u32 = 0x00;
const T_DOSERRNO: u32 = 0x04;
const T_RAND: u32 = 0x08;
const T_STRTOK: u32 = 0x0C;
const T_SE_TRANSLATOR: u32 = 0x10;
const T_FPECODE: u32 = 0x14;
const T_WCSTOK: u32 = 0x18;
const T_UNEXPECTED: u32 = 0x1C;
const T_TM: u32 = 0x20;
const T_ASCTIME: u32 = 0x50;
const T_TMPNAM: u32 = 0x80;
const T_CVT: u32 = 0x190;
const T_WASCTIME: u32 = 0x300;
const T_CXX: u32 = 0x334;
const T_TERMINATE: u32 = 0x33C;
const T_SCRATCH: u32 = 0x340;
const THREAD_BLOCK: u32 = 0x400;

/// errno's values.
const ENOENT: u32 = 2;
const ENOEXEC: u32 = 8;
const EBADF: u32 = 9;
const EAGAIN: u32 = 11;
const ENOMEM: u32 = 12;
const EACCES: u32 = 13;
const EEXIST: u32 = 17;
const EXDEV: u32 = 18;
const EINVAL: u32 = 22;
const EMFILE: u32 = 24;
const ENOSPC: u32 = 28;
const EDOM: u32 = 33;
const ERANGE: u32 = 34;
const ENOTEMPTY: u32 = 41;

/// The address of the variable `index` in the running process.
fn var_at(index: usize) -> u32 {
    super::stubs::var_address(dll_index(), index)
}

/// MSVCRT's place in `stubs::DLLS`.
fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| std::ptr::eq(*d, &DLL))
        .expect("MSVCRT is a built-in DLL")
}

fn state_at(offset: u32) -> u32 {
    var_at(V_STATE) + offset
}

/// The state value at `offset`.
fn state(cpu: &mut Cpu, offset: u32) -> u32 {
    cpu.bus.guest_read_32(state_at(offset))
}

fn set_state(cpu: &mut Cpu, offset: u32, value: u32) {
    cpu.bus.guest_write_32(state_at(offset), value);
}

/// The KERNEL32 function `name`'s Rust side, which functions here call as
/// the real MSVCRT calls KERNEL32.
fn kernel32_fn(name: &str) -> Option<Handler> {
    super::kernel32::DLL
        .apis
        .iter()
        .find(|api| api.name == name)
        .map(|api| api.handler)
}

/// The address of the stub of the KERNEL32 function `name`, for calling
/// it as the program does.
fn kernel32_stub(cpu: &Cpu, name: &str) -> Option<u32> {
    let api = super::kernel32::DLL
        .apis
        .iter()
        .position(|api| api.name == name)?;
    Some(super::stub_tables::address(cpu, 0, api))
}

/// Call the KERNEL32 function `name` with `args`. None if KERNEL32 doesn't
/// have it, or if it faulted.
fn kernel32(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let result = kernel32_fn(name)?(cpu, args);
    if cpu.bus.guest_faulted() {
        return None;
    }
    result
}

/// The string at `at`, without its 0. None if a page of it isn't there.
pub(super) fn cstr(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    cstr_n(cpu, at, usize::MAX)
}

/// The string at `at`, at most `max` bytes of it.
pub(super) fn cstr_n(cpu: &mut Cpu, at: u32, max: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 0x1000];
    let mut lin = at;
    while bytes.len() < max {
        let run = ((0x1000 - (lin & 0xFFF)) as usize).min(max - bytes.len());
        cpu.bus.guest_read_bytes(lin, &mut chunk[..run]);
        if cpu.bus.guest_faulted() {
            return None;
        }
        match chunk[..run].iter().position(|&b| b == 0) {
            Some(end) => {
                bytes.extend_from_slice(&chunk[..end]);
                return Some(bytes);
            }
            None => bytes.extend_from_slice(&chunk[..run]),
        }
        lin = lin.wrapping_add(run as u32);
    }
    Some(bytes)
}

/// The wide string at `at`, without its 0.
fn wstr(cpu: &mut Cpu, at: u32) -> Option<Vec<u16>> {
    wstr_n(cpu, at, usize::MAX)
}

fn wstr_n(cpu: &mut Cpu, at: u32, max: usize) -> Option<Vec<u16>> {
    let mut chars = Vec::new();
    while chars.len() < max {
        let c = cpu
            .bus
            .guest_read_16(at.wrapping_add(2 * chars.len() as u32));
        if cpu.bus.guest_faulted() {
            return None;
        }
        if c == 0 {
            break;
        }
        chars.push(c);
    }
    Some(chars)
}

/// `len` bytes at `at`, all of them there before any is read.
pub(super) fn bytes(cpu: &mut Cpu, at: u32, len: u32) -> Option<Vec<u8>> {
    if !cpu.bus.guest_probe(at, len as usize, false) {
        return None;
    }
    let mut data = vec![0; len as usize];
    cpu.bus.guest_read_bytes(at, &mut data);
    (!cpu.bus.guest_faulted()).then_some(data)
}

/// Write `data` at `at`; None if a page isn't there.
fn put(cpu: &mut Cpu, at: u32, data: &[u8]) -> Option<()> {
    cpu.bus.guest_write_bytes(at, data);
    (!cpu.bus.guest_faulted()).then_some(())
}

/// Write `data` and a 0 at `at`.
fn put_cstr(cpu: &mut Cpu, at: u32, data: &[u8]) -> Option<()> {
    put(cpu, at, data)?;
    put(cpu, at.wrapping_add(data.len() as u32), &[0])
}

/// Write the wide string `data` and a 0 at `at`.
fn put_wstr(cpu: &mut Cpu, at: u32, data: &[u16]) -> Option<()> {
    let mut out: Vec<u8> = data.iter().flat_map(|c| c.to_le_bytes()).collect();
    out.extend([0, 0]);
    put(cpu, at, &out)
}

fn read32(cpu: &mut Cpu, at: u32) -> Option<u32> {
    let value = cpu.bus.guest_read_32(at);
    (!cpu.bus.guest_faulted()).then_some(value)
}

fn write32(cpu: &mut Cpu, at: u32, value: u32) -> Option<()> {
    cpu.bus.guest_write_32(at, value);
    (!cpu.bus.guest_faulted()).then_some(())
}

/// The double the arguments `args[i]` and `args[i + 1]` make.
fn f64_arg(args: &[u32], i: usize) -> f64 {
    f64::from_bits((args[i + 1] as u64) << 32 | args[i] as u64)
}

/// Return `value` as cdecl functions return a double: in ST(0).
fn ret_f64(cpu: &mut Cpu, value: f64) -> Option<u32> {
    cpu.fpu_push_f64(value);
    Some(0)
}

/// Return the 64-bit `value` in EDX:EAX.
fn ret_u64(cpu: &mut Cpu, value: u64) -> Option<u32> {
    cpu.set_edx((value >> 32) as u32);
    Some(value as u32)
}

/// Where the variable arguments of a cdecl function with `fixed`
/// arguments start: past its return address and those.
pub(super) fn varargs(cpu: &Cpu, fixed: u32) -> u32 {
    cpu.esp().wrapping_add(4 + 4 * fixed)
}

/// How the multibyte and wide characters of the locale the program set
/// (`setlocale`) convert, as `mbtowc` and `wctomb` do: by the system's
/// ANSI code page once `setlocale` picked the system's locale for
/// LC_CTYPE (LC_ALL or LC_CTYPE itself). The "C" locale has no code page:
/// its bytes are the first 256 characters, and a character above them
/// has no byte (#909).
#[derive(Clone, Copy)]
struct Conv(Option<super::nls::CodePage>);

impl Conv {
    fn widen(self, byte: u8) -> u16 {
        match self.0 {
            Some(page) => page.char(byte),
            None => byte as u16,
        }
    }

    fn narrow(self, c: u16) -> Option<u8> {
        match self.0 {
            Some(page) => page.byte(c),
            None => u8::try_from(c).ok(),
        }
    }
}

/// The conversions of the LC_CTYPE locale the program set.
fn conv(cpu: &mut Cpu) -> Conv {
    Conv((state(cpu, S_CTYPE) != 0).then(|| super::nls::ansi(cpu)))
}

/// The running thread's id.
fn thread_id(cpu: &mut Cpu) -> u32 {
    super::process(cpu).current_thread().map_or(0, |t| t.id)
}

/// The running thread's block (see `T_ERRNO`), made when it first needs
/// one. None when there is no memory for it, or a page isn't there.
fn thread_block(cpu: &mut Cpu) -> Option<u32> {
    let tid = thread_id(cpu);
    let table = var_at(V_THREADS);
    let mut free = None;
    for i in 0..MAX_THREADS {
        let at = table + 8 * i;
        let id = read32(cpu, at)?;
        if id == tid {
            return read32(cpu, at + 4);
        }
        if free.is_none() && (id == 0 || !thread_alive(cpu, id)) {
            free = Some(at);
        }
    }
    let slot = free?;
    let old = read32(cpu, slot + 4)?;
    let block = if old != 0 {
        old
    } else {
        heap_alloc(cpu, THREAD_BLOCK)?
    };
    cpu.bus.guest_fill(block, THREAD_BLOCK as usize, 0);
    write32(cpu, block + T_RAND, 1)?;
    write32(cpu, slot, tid)?;
    write32(cpu, slot + 4, block)?;
    Some(block)
}

/// Whether the thread `id` of the running process still runs.
fn thread_alive(cpu: &mut Cpu, id: u32) -> bool {
    super::process(cpu)
        .threads
        .iter()
        .any(|t| t.id == id && t.exit_code.is_none())
}

/// The address of the running thread's field `offset` of its block.
fn thread_field(cpu: &mut Cpu, offset: u32) -> Option<u32> {
    Some(thread_block(cpu)? + offset)
}

fn set_errno(cpu: &mut Cpu, errno: u32) {
    if let Some(at) = thread_field(cpu, T_ERRNO) {
        cpu.bus.guest_write_32(at, errno);
    }
}

fn set_doserrno(cpu: &mut Cpu, code: u32) {
    if let Some(at) = thread_field(cpu, T_DOSERRNO) {
        cpu.bus.guest_write_32(at, code);
    }
}

/// errno for the DOS or Win32 error `code`, as `_dosmaperr` maps them;
/// `_doserrno` gets the code.
fn set_dos_error(cpu: &mut Cpu, code: u32) {
    set_doserrno(cpu, code);
    let errno = match code {
        2 | 3 | 15 | 18 | 53 | 161 | 206 => ENOENT,
        4 => EMFILE,
        5 | 16 | 19 | 32 | 33 | 36 | 65 | 67 | 82 | 108 | 158 => EACCES,
        6 | 130 => EBADF,
        7..=9 => ENOMEM,
        17 => EXDEV,
        80 | 183 => EEXIST,
        89 => EAGAIN,
        112 => ENOSPC,
        145 => ENOTEMPTY,
        _ => EINVAL,
    };
    set_errno(cpu, errno);
}

/// What `f` gives for the runtime's heap. None when it has gone: a
/// program still calls here through a pointer it kept after the last
/// FreeLibrary, or it destroyed the heap itself.
fn with_heap<T>(
    cpu: &mut Cpu,
    f: impl FnOnce(&mut Heap, &mut Memory, &mut Bus) -> T,
) -> Option<T> {
    let handle = state(cpu, S_HEAP);
    super::with_process(cpu, |p, bus| {
        let heap = p.heaps.iter_mut().find(|h| h.base == handle)?;
        Some(f(heap, &mut p.memory, bus))
    })
}

/// A block of `size` bytes from the runtime's heap, as malloc gives them.
pub(super) fn heap_alloc(cpu: &mut Cpu, size: u32) -> Option<u32> {
    with_heap(cpu, |heap, memory, bus| heap.alloc(memory, bus, size)).flatten()
}

pub(super) fn heap_free(cpu: &mut Cpu, at: u32) -> bool {
    with_heap(cpu, |heap, memory, bus| heap.free(memory, bus, at)).unwrap_or(false)
}

fn heap_size(cpu: &mut Cpu, at: u32) -> Option<u32> {
    with_heap(cpu, |heap, _, _| heap.size(at)).flatten()
}

/// Whether the block at `at` could be made `size` bytes long where it is.
fn heap_resize(cpu: &mut Cpu, at: u32, size: u32) -> bool {
    with_heap(cpu, |heap, memory, bus| {
        heap.resize_in_place(memory, bus, at, size)
    })
    .unwrap_or(false)
}

/// The block at `at` made `size` bytes long, moved if it has to be: its
/// address, or None, the block as it was, when there is no room.
fn heap_realloc(cpu: &mut Cpu, at: u32, size: u32) -> Option<u32> {
    let old = heap_size(cpu, at)?;
    if heap_resize(cpu, at, size) {
        return Some(at);
    }
    let to = heap_alloc(cpu, size)?;
    let data = bytes(cpu, at, old.min(size))?;
    put(cpu, to, &data)?;
    heap_free(cpu, at);
    Some(to)
}

/// What runs when a call into the program returns, by the first word of
/// the call's data. Append only.
static CONTS: &[call::Then] = &[
    startup::initterm_returned,
    startup::atexit_returned,
    string::qsort_returned,
    string::bsearch_returned,
    startup::signal_returned,
    startup::filter_returned,
    startup::finally_returned,
    startup::rtl_unwound,
    string::lfind_returned,
    startup::spawned,
    startup::cxx_returned,
    cxx::undname_allocated,
    startup::longjmp_unwound,
    startup::previous_filter_returned,
];

const C_INITTERM: u32 = 0;
const C_ATEXIT: u32 = 1;
const C_QSORT: u32 = 2;
const C_BSEARCH: u32 = 3;
const C_SIGNAL: u32 = 4;
const C_FILTER: u32 = 5;
const C_FINALLY: u32 = 6;
const C_UNWOUND: u32 = 7;
const C_LFIND: u32 = 8;
const C_SPAWNED: u32 = 9;
const C_CXX: u32 = 10;
const C_UNDNAME: u32 = 11;
const C_LONGJMP: u32 = 12;
const C_PREV_FILTER: u32 = 13;

/// Call the program's function at `target` with `args`; when it returns,
/// `CONTS[cont]` runs with the call, whose data is `data` after the
/// continuation's number. False if the stack isn't there.
fn call_program(
    cpu: &mut Cpu,
    target: u32,
    args: &[u32],
    cont: u32,
    resume: (u32, u32),
    data: &[u32],
) -> bool {
    let mut words = vec![cont];
    words.extend_from_slice(data);
    call::call(cpu, target, args, call::MSVCRT, resume, words)
}

/// A call `call_program` made returned (call.rs).
pub fn returned(cpu: &mut Cpu, value: u32, mut call: Call) {
    if call.data.is_empty() {
        return;
    }
    let cont = call.data.remove(0);
    match CONTS.get(cont as usize) {
        Some(then) => then(cpu, value, call),
        None => super::fatal(cpu, "a return to an unknown place in MSVCRT", None),
    }
}

/// The classes of a character, as in the entries of `_ctype`.
const UPPER: u16 = 0x01;
const LOWER: u16 = 0x02;
const DIGIT: u16 = 0x04;
const SPACE: u16 = 0x08;
const PUNCT: u16 = 0x10;
const CONTROL: u16 = 0x20;
const BLANK: u16 = 0x40;
const HEX: u16 = 0x80;
const ALPHA: u16 = 0x100;
const LEADBYTE: u16 = 0x8000;

/// Update `_pctype` (`V_PCTYPE`) and `__mb_cur_max` (`V_MB_CUR_MAX`) to match
/// the active `LC_CTYPE` code page (`None` for the `"C"` locale).
///
/// Confirmed on Windows 98 SE (US and Japanese,
/// `fixtures/probe-msvcrt-isleadbyte/results-win98se*-86box.txt`):
/// - `_ctype` stays unchanged (all zero lead-byte bits).
/// - `*_pctype` switches to a separate table for a non-`"C"` locale and
///   switches back to `_ctype + 1` (byte offset `+2`) for `"C"`.
/// - `__mb_cur_max` rises to `2` for a DBCS locale and stays `2` after
///   switching back to `"C"`.
fn update_ctype_for_locale(cpu: &mut Cpu, page: Option<super::nls::CodePage>) -> Option<()> {
    match page {
        Some(p) => {
            let ctype: Vec<u8> = std::iter::once(0)
                .chain((0..=255u8).map(|b| {
                    let lead = if p.is_lead(b) { LEADBYTE } else { 0 };
                    ctype_of(b) | lead
                }))
                .flat_map(u16::to_le_bytes)
                .collect();
            put(cpu, var_at(V_CTYPE_LOCALE), &ctype)?;
            write32(cpu, var_at(V_PCTYPE), var_at(V_CTYPE_LOCALE) + 2)?;
            let max_bytes = read32(cpu, var_at(V_MB_CUR_MAX))?.max(p.max_char_size());
            write32(cpu, var_at(V_MB_CUR_MAX), max_bytes)?;
        }
        None => {
            write32(cpu, var_at(V_PCTYPE), var_at(V_CTYPE) + 2)?;
        }
    }
    Some(())
}

/// What `_pctype` and `_pwctype` hold in the "C" locale, on Windows 98 SE
/// (fixtures/probe-crtdll-startup): letters have no `ALPHA` there, and a
/// tab no `BLANK`.
fn c_ctype_of(c: u8) -> u16 {
    match c {
        b'\t' => SPACE | CONTROL,
        _ => ctype_of(c) & !ALPHA,
    }
}

fn ctype_of(c: u8) -> u16 {
    match c {
        b'\t' => SPACE | CONTROL | BLANK,
        b'\n'..=b'\r' => SPACE | CONTROL,
        0..=0x1F | 0x7F => CONTROL,
        b' ' => SPACE | BLANK,
        b'0'..=b'9' => DIGIT | HEX,
        b'A'..=b'F' => UPPER | HEX | ALPHA,
        b'G'..=b'Z' => UPPER | ALPHA,
        b'a'..=b'f' => LOWER | HEX | ALPHA,
        b'g'..=b'z' => LOWER | ALPHA,
        0x21..=0x7E => PUNCT,
        _ => 0,
    }
}

/// The classes of the wide characters 0 to 255 that the `isw` functions
/// test: `ctype_of`'s below 128, Latin-1's above.
fn wctype_of(c: u16) -> u16 {
    match c {
        0..=0x7F => ctype_of(c as u8),
        0x80..=0x9F => CONTROL,
        0xA0 => SPACE | BLANK,
        0xAA | 0xB5 | 0xBA | 0xDF..=0xF6 | 0xF8..=0xFF => LOWER | ALPHA,
        0xC0..=0xD6 | 0xD8..=0xDE => UPPER | ALPHA,
        0xB2 | 0xB3 | 0xB9 => DIGIT | PUNCT,
        _ => PUNCT,
    }
}

/// `_sys_errlist`'s messages, by errno, as MSVCRT has them.
const ERRORS: [&str; SYS_NERR as usize] = [
    "No error",
    "Operation not permitted",
    "No such file or directory",
    "No such process",
    "Interrupted function call",
    "Input/output error",
    "No such device or address",
    "Arg list too long",
    "Exec format error",
    "Bad file descriptor",
    "No child processes",
    "Resource temporarily unavailable",
    "Not enough space",
    "Permission denied",
    "Bad address",
    "Unknown error",
    "Resource device",
    "File exists",
    "Improper link",
    "No such device",
    "Not a directory",
    "Is a directory",
    "Invalid argument",
    "Too many open files in system",
    "Too many open files",
    "Inappropriate I/O control operation",
    "Unknown error",
    "File too large",
    "No space left on device",
    "Invalid seek",
    "Read-only file system",
    "Too many links",
    "Broken pipe",
    "Domain error",
    "Result too large",
    "Unknown error",
    "Resource deadlock avoided",
    "Unknown error",
    "Filename too long",
    "No locks available",
    "Function not implemented",
    "Directory not empty",
    "Illegal byte sequence",
];

/// The message of errno `errno`, as strerror gives it.
fn error_text(errno: u32) -> &'static str {
    ERRORS
        .get(errno as usize)
        .copied()
        .unwrap_or("Unknown error")
}

/// Fill the variables for `process`, which has just been made: the
/// standard streams and descriptors, the character tables, the version,
/// the command line split into arguments and the environment.
fn init(bus: &mut Bus, process: &mut super::Process) -> Option<()> {
    // The filter in place, first, so that a failure below, which `term`
    // follows, leaves it in place. Outside Windows 98 SE, whose runtime
    // the probes ran on, the record is 0 and the earlier rule holds: the
    // runtime's filter goes in place only of none.
    let current = process.exception_filter;
    let probed = probed(bus);
    let (previous, kept) = if probed { (current, TAKEN) } else { (0, 0) };
    process.memory.write_32(bus, state_at(S_PREV_FILTER), previous)?;
    process.memory.write_32(bus, state_at(S_FILTER_KEPT), kept)?;
    let created = Heap::create(&mut process.memory, bus, PAGE, 0)?;
    let heap = created.base;
    process.heaps.push(created);
    let mut w = Writer { bus, process, heap };
    w.u32(state_at(S_HEAP), heap)?;
    // MSVCRT.DLL's entry point puts its filter in place of the process's,
    // whatever was there, and keeps that one, which its filter calls
    // (fixtures/probe-msvcrt-filter).
    let own = startup::cxx_unhandled_filter_address();
    if probed {
        w.u32(state_at(S_PREV_FILTER), if current == own { 0 } else { current })?;
        w.process.exception_filter = own;
    } else if current == 0 {
        w.process.exception_filter = own;
    }
    // The standard streams: stdin reads, stdout and stderr write.
    for (i, flag) in [stdio::IOREAD, stdio::IOWRT, stdio::IOWRT]
        .into_iter()
        .enumerate()
    {
        let file = var_at(V_IOB) + FILE_SIZE * i as u32;
        w.u32(file + stdio::F_FLAG, flag)?;
        w.u32(file + stdio::F_FILE, i as u32)?;
    }
    for i in 0..IOB_ENTRIES {
        let file = var_at(V_IOB) + FILE_SIZE * i;
        w.u32(var_at(V_STREAMS) + 4 * i, file)?;
        if i >= 3 {
            w.u32(file + stdio::F_FILE, u32::MAX)?;
        }
    }
    w.bytes(var_at(V_BADIOINFO), &io::bad_ioinfo())?;
    w.fd_entry(0)?;
    // The descriptors the parent's C runtime passed in lpReserved2: their
    // count, a byte of flags each, then a handle each. The standard ones
    // it didn't pass are the standard handles.
    let size = super::kernel32::STARTUPINFO_SIZE as usize;
    let block = w.process.startup.get(size..).unwrap_or(&[]).to_vec();
    let word = |at: usize| {
        block
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    let count = word(0).unwrap_or(0) as usize;
    let mut passed = [false; 3];
    for fd in 0..count.min(MAX_FDS as usize) {
        let (Some(&flags), Some(handle)) = (block.get(4 + fd), word(4 + count + 4 * fd)) else {
            break;
        };
        let flags = flags as u32;
        if flags & io::FOPEN == 0 || w.process.handles.of(handle).is_none() {
            continue;
        }
        let mut flags = flags & !(io::FDEV | io::FNOINHERIT);
        if io::is_device(w.bus, w.process, handle) {
            flags |= io::FDEV;
        }
        let entry = w.fd_entry(fd as u32)?;
        w.u32(entry, handle)?;
        w.bytes(entry + 4, &[flags as u8])?;
        if let Some(p) = passed.get_mut(fd) {
            *p = true;
        }
    }
    let std = w.process.std;
    for (fd, handle) in std.into_iter().enumerate() {
        if passed[fd] {
            continue;
        }
        // A standard handle the process doesn't have (a GUI program's) is
        // INVALID_HANDLE_VALUE, open as a device, as Windows 98 SE's
        // MSVCRT.DLL has it (fixtures/probe-gui-std-handles), so a write
        // to it fails with EBADF.
        let (handle, device) = match handle {
            0 => (u32::MAX, true),
            h => (h, io::is_device(w.bus, w.process, h)),
        };
        let flags = io::FOPEN | io::FTEXT | if device { io::FDEV } else { 0 };
        let entry = w.fd_entry(fd as u32)?;
        w.u32(entry, handle)?;
        w.bytes(entry + 4, &[flags as u8])?;
    }

    // The character classes, and the case map of the multibyte code page.
    let ctype: Vec<u8> = std::iter::once(0)
        .chain((0..=255u8).map(c_ctype_of))
        .flat_map(u16::to_le_bytes)
        .collect();
    w.bytes(var_at(V_CTYPE), &ctype)?;
    w.u32(var_at(V_PCTYPE), var_at(V_CTYPE) + 2)?;
    let wctype: Vec<u8> = (0..=255u8)
        .map(c_ctype_of)
        .flat_map(u16::to_le_bytes)
        .collect();
    w.bytes(var_at(V_WCTYPE), &wctype)?;
    w.u32(var_at(V_PWCTYPE), var_at(V_WCTYPE))?;
    w.u32(var_at(V_MB_CUR_MAX), 1)?;
    let acp = super::nls::of(w.bus.win32.os_locale).ansi;
    w.bytes(var_at(V_MBCTYPE), &mbcs::table(acp).unwrap())?;
    let casemap: Vec<u8> = (0..=255u8)
        .map(|c| match c {
            b'a'..=b'z' => c - 32,
            b'A'..=b'Z' => c + 32,
            _ => 0,
        })
        .collect();
    w.bytes(var_at(V_MBCASEMAP), &casemap)?;

    // The version, from GetVersion's value as MSVCRT's startup takes
    // it.
    let v = super::version::info(w.bus.win32.os);
    w.u32(var_at(V_OSVER), v.osver)?;
    w.u32(var_at(V_WINVER), v.major << 8 | v.minor)?;
    w.u32(var_at(V_WINMAJOR), v.major)?;
    w.u32(var_at(V_WINMINOR), v.minor)?;
    w.u32(var_at(V_FILEINFO), u32::MAX)?;

    // CRTDLL's: the same two halves of GetVersion's value under other
    // names, the modes, and what _amsg_exit ends the program with. The
    // values are Windows 98 SE's (fixtures/probe-crtdll-startup).
    let [major, minor, base_minor, base_major] = v.get_version.to_le_bytes().map(u32::from);
    w.u32(var_at(V_OSMAJOR), major)?;
    w.u32(var_at(V_OSMINOR), minor)?;
    w.u32(var_at(V_OSVERSION), v.get_version & 0xFFFF)?;
    w.u32(var_at(V_BASEMAJOR), base_major)?;
    w.u32(var_at(V_BASEMINOR), base_minor)?;
    w.u32(var_at(V_BASEVERSION), v.get_version >> 16)?;
    w.u32(var_at(V_CPUMODE), 2)?;
    w.u32(var_at(V_OSMODE), 2)?;
    w.u32(var_at(V_AEXIT_RTN), cxx::api_address("_exit"))?;

    // The error messages, and the time zone's names: there are no time
    // zones, local time is UTC (kernel32's time.rs).
    let mut text = Vec::new();
    for (i, message) in ERRORS.iter().enumerate() {
        w.u32(
            var_at(V_SYS_ERRLIST) + 4 * i as u32,
            var_at(V_ERRTEXT) + text.len() as u32,
        )?;
        text.extend_from_slice(message.as_bytes());
        text.push(0);
    }
    w.bytes(var_at(V_ERRTEXT), &text)?;
    w.u32(var_at(V_SYS_NERR), SYS_NERR)?;
    w.bytes(var_at(V_TZTEXT), b"GMT\0\0\0\0\0GMT\0")?;
    w.u32(var_at(V_TZNAME), var_at(V_TZTEXT))?;
    w.u32(var_at(V_TZNAME) + 4, var_at(V_TZTEXT) + 8)?;
    w.u32(state_at(S_START), (w.bus.clock.now_micros() / 1000) as u32)?;
    w.bytes(var_at(V_HUGE), &f64::INFINITY.to_le_bytes())?;
    w.bytes(var_at(V_LC_TIME_C), &strftime::lc_time_c(var_at(V_LC_TIME_C)))?;
    w.u32(state_at(S_ATEXIT), 0)?;
    let acp = super::nls::of(w.bus.win32.os_locale).ansi;
    w.u32(state_at(S_MBCP), acp)?;
    cxx::init(&mut w)?;
    iostream::init(&mut w)?;

    // The command line, the program's path, the arguments and the
    // environment.
    let line = w.process.command_line;
    w.u32(var_at(V_ACMDLN), line)?;
    let path = crate::dosstr::to_bytes(&w.process.path);
    let pgmptr = w.cstr(&path)?;
    w.u32(var_at(V_PGMPTR), pgmptr)?;
    let mut text = Vec::new();
    let mut at = line;
    loop {
        let b = w.process.memory.translate(w.bus, at)?;
        let byte = w.bus.read_8(b as usize);
        if byte == 0 {
            break;
        }
        text.push(byte);
        at += 1;
    }
    let args = startup::split_command_line(&text);
    let argv = w.array(&args)?;
    w.u32(var_at(V_ARGC), args.len() as u32)?;
    w.u32(var_at(V_ARGV), argv)?;
    // Without the strings whose name starts with "=", each drive's current
    // directory among them, as MSVCRT's startup leaves them out.
    let environment: Vec<Vec<u8>> = w
        .process
        .environment
        .iter()
        .filter(|s| !s.starts_with('='))
        .map(|s| crate::dosstr::to_bytes(s))
        .collect();
    let environ = w.array(&environment)?;
    w.u32(var_at(V_ENVIRON), environ)?;
    w.u32(var_at(V_INITENV), environ)
}

/// The last FreeLibrary: the runtime's heap goes, with what it held. The
/// blocks `init` took and those the program left go with it. Streams
/// aren't flushed and their files stay open, as on Windows 98. The
/// filter there was before `init` goes back in place, whatever filter
/// is in place now, as Windows 98 SE's MSVCRT.DLL does at its detach
/// (fixtures/probe-msvcrt-filter, `crtuef2.c`'s steps 2 and 3). A
/// runtime that never took the filter (`leave_filter`) leaves it. One
/// from a save state of an earlier build, one outside Windows 98 SE, and
/// one that replaced no filter clear its own filter alone: no probe shows
/// what Windows 98 SE's does with a filter the program set after it
/// loaded when there was none before (#4641).
fn term(bus: &mut Bus, process: &mut super::Process) {
    let kept = process.memory.read_32(bus, state_at(S_FILTER_KEPT));
    let previous = process.memory.read_32(bus, state_at(S_PREV_FILTER));
    let own = startup::cxx_unhandled_filter_address();
    match (kept, previous) {
        (Some(TAKEN), Some(previous)) if previous != 0 => {
            process.exception_filter = previous
        }
        (Some(LEFT), _) => {}
        _ if process.exception_filter == own => process.exception_filter = 0,
        _ => {}
    }
    let handle = process.memory.read_32(bus, state_at(S_HEAP));
    if let Some(i) = process.heaps.iter().position(|h| Some(h.base) == handle) {
        let mut heap = process.heaps.remove(i);
        heap.destroy(&mut process.memory, bus);
    }
}

/// Put back the filter `init` replaced, for MSVCRT.DLL that has just
/// been loaded into `process` (whose memory is `memory`) only to follow
/// CRTDLL.DLL's forwarders, or as data. On Windows 98 SE CRTDLL.DLL is
/// a runtime of its own, which doesn't bring MSVCRT.DLL and never
/// touches the filter, with one set or none (fixtures/probe-msvcrt-filter,
/// `crtuef2.c`'s step 1 and `crtuef3.c`'s step 5), and a data load runs
/// no entry point (step 9). Until `take_filter`, the runtime's last
/// FreeLibrary leaves the filter as it is.
pub(crate) fn leave_filter(bus: &mut Bus, memory: &Memory, process: &mut super::Process) {
    if !probed(bus) {
        return;
    }
    let Some(previous) = memory.read_32(bus, state_at(S_PREV_FILTER)) else {
        return;
    };
    if process.exception_filter == startup::cxx_unhandled_filter_address() {
        process.exception_filter = previous;
    }
    memory.write_32(bus, state_at(S_PREV_FILTER), 0);
    memory.write_32(bus, state_at(S_FILTER_KEPT), LEFT);
}

/// MSVCRT.DLL, which `leave_filter` kept from the filter, is loaded in
/// `process` (whose memory is `memory`) for a module that uses it as
/// MSVCRT.DLL: it takes the filter, as its entry point does on Windows
/// 98 SE when it loads after CRTDLL.DLL (fixtures/probe-msvcrt-filter,
/// `crtuef3.c`'s step 6). It takes it too for MSVCRT20.DLL's and
/// MSVCRT40.DLL's forwarders, since those runtimes take the filter on
/// Windows 98 SE (steps 7 and 8); what differs there is in #4641.
pub(crate) fn take_filter(bus: &mut Bus, memory: &Memory, process: &mut super::Process) {
    if memory.read_32(bus, state_at(S_FILTER_KEPT)) != Some(LEFT) {
        return;
    }
    let own = startup::cxx_unhandled_filter_address();
    let current = std::mem::replace(&mut process.exception_filter, own);
    let previous = if current == own { 0 } else { current };
    memory.write_32(bus, state_at(S_PREV_FILTER), previous);
    memory.write_32(bus, state_at(S_FILTER_KEPT), TAKEN);
}

/// The process's filter and MSVCRT.DLL's record of it, before a load
/// that may change them (`take_filter`) and fail (`restore_filter`).
pub(crate) struct SavedFilter {
    filter: u32,
    previous: Option<u32>,
    kept: Option<u32>,
}

/// The filter of `process` (whose memory is `memory`) and MSVCRT.DLL's
/// record of it, if MSVCRT.DLL is there.
pub(crate) fn save_filter(bus: &mut Bus, memory: &Memory, process: &super::Process) -> SavedFilter {
    SavedFilter {
        filter: process.exception_filter,
        previous: memory.read_32(bus, state_at(S_PREV_FILTER)),
        kept: memory.read_32(bus, state_at(S_FILTER_KEPT)),
    }
}

/// Put back `saved` in `process`, after a load that failed, which takes
/// back what it did, as the filter was before it. No probe shows what
/// Windows 98 SE leaves in place then (#4641).
pub(crate) fn restore_filter(
    bus: &mut Bus,
    memory: &Memory,
    process: &mut super::Process,
    saved: &SavedFilter,
) {
    process.exception_filter = saved.filter;
    if let (Some(previous), Some(kept)) = (saved.previous, saved.kept) {
        memory.write_32(bus, state_at(S_PREV_FILTER), previous);
        memory.write_32(bus, state_at(S_FILTER_KEPT), kept);
    }
}

/// Whether the built-in MSVCRT.DLL follows Windows 98 SE's with the
/// unhandled exception filter: the probes (fixtures/probe-msvcrt-filter)
/// ran on it alone.
fn probed(bus: &Bus) -> bool {
    matches!(
        crate::win32::version::shown(&bus.win32),
        crate::config::WindowsVersion::Win98Se
    )
}

/// Writes into a process that isn't the running one, through its own
/// page tables, and takes blocks from the runtime's heap there.
struct Writer<'a> {
    bus: &'a mut Bus,
    process: &'a mut super::Process,
    heap: u32,
}

impl Writer<'_> {
    fn bytes(&mut self, at: u32, data: &[u8]) -> Option<()> {
        self.process.memory.write(self.bus, at, data)
    }

    fn u32(&mut self, at: u32, value: u32) -> Option<()> {
        self.process.memory.write_32(self.bus, at, value)
    }

    fn alloc(&mut self, size: u32) -> Option<u32> {
        let p = &mut *self.process;
        let heap = p.heaps.iter_mut().find(|h| h.base == self.heap)?;
        heap.alloc(&mut p.memory, self.bus, size)
    }

    /// The address of descriptor `fd`'s `ioinfo`, with its block and
    /// those before it made, as MSVCRT's startup makes them for the
    /// descriptors it inherits.
    fn fd_entry(&mut self, fd: u32) -> Option<u32> {
        for i in 0..=fd / IOINFO_BLOCK {
            let slot = var_at(V_PIOINFO) + 4 * i;
            if self.process.memory.read_32(self.bus, slot)? == 0 {
                let block = self.alloc(IOINFO_BLOCK * IOINFO_SIZE)?;
                self.bytes(block, &io::fresh_block())?;
                self.u32(slot, block)?;
            }
        }
        let block = var_at(V_PIOINFO) + 4 * (fd / IOINFO_BLOCK);
        let block = self.process.memory.read_32(self.bus, block)?;
        Some(block + IOINFO_SIZE * (fd % IOINFO_BLOCK))
    }

    /// A copy of `text` and a 0 on the heap.
    fn cstr(&mut self, text: &[u8]) -> Option<u32> {
        let at = self.alloc(text.len() as u32 + 1)?;
        self.bytes(at, text)?;
        self.bytes(at + text.len() as u32, &[0])?;
        Some(at)
    }

    /// An array of pointers to copies of `strings`, ended by NULL.
    fn array(&mut self, strings: &[Vec<u8>]) -> Option<u32> {
        let array = self.alloc(4 * (strings.len() as u32 + 1))?;
        for (i, s) in strings.iter().enumerate() {
            let at = self.cstr(s)?;
            self.u32(array + 4 * i as u32, at)?;
        }
        self.u32(array + 4 * strings.len() as u32, 0)?;
        Some(array)
    }
}
