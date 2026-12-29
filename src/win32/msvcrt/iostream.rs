//! The old (pre-standard) iostream library of Visual C++ 2: `ios`,
//! `istream`, `ostream`, the string, file and stdio streams and their
//! buffers. Windows 95's and 98's MSVCRT20.DLL has these classes beside
//! its C functions; Visual C++ 4.2 moved them to MSVCIRT.DLL. The
//! built-in MSVCRT20.DLL and MSVCIRT.DLL are files of forwarders
//! (forwarders.rs), so the classes are functions of the built-in
//! MSVCRT.DLL, which only those files forward to: Windows' MSVCRT.DLL
//! doesn't have them, and the built-in one exports them for those two
//! alone. They share MSVCRT's heap,
//! which `operator new` allocates from, and its files: a file stream
//! reads and writes through the runtime's descriptors (io.rs), a stdio
//! stream through a FILE (stdio.rs).
//!
//! Members are thiscall, `this` in ECX. The program allocates the
//! objects, on its stack or as globals, and reads their members inline,
//! so they are laid out as Visual C++ 2 lays them out, which
//! DUKDLL95.DLL, the Duck video codec DLL of Magic: The Gathering -
//! BattleMage, shows: a stdiobuf in 50h bytes of its frame, an
//! ostrstream with its `ios` at 8, its own classes derived from
//! ifstream, ofstream and fstream with their `ios` at 0Ch, 8 and 14h
//! past those classes' parts, the buffer at `ios`+4 and the state at
//! `ios`+8, and the strstreambuf's `seekoff` called through its vtable
//! (slot 3). Windows 98 SE's MSVCIRT.DLL lays out its standard streams,
//! `cin`, `cout`, `cerr` and `clog`, in the same way
//! (fixtures/probe-msvcirt-streams), and DirectX 9's PSISDECD.DLL writes
//! to `cerr` through them.
//!
//! `ios` is a virtual base. A class's constructor takes a last, hidden
//! argument, nonzero when it builds the whole object: then it sets the
//! pointer to its table of virtual base offsets (`vbptr`, at the start
//! of each of its `istream` and `ostream` parts) and builds the `ios`;
//! else the derived class has done both. Every function finds the `ios`
//! through that table. A virtual destructor gets the `ios` as `this`;
//! the destructor a program calls itself (`??1ostrstream@@UAE@XZ` and
//! the others) gets the address the `ios` would have in an object of
//! that class, and the program calls `ios`'s destructor after it.
//!
//! The streams own the buffers they make, which `ios`'s destructor
//! deletes. The file and stdio buffers have no buffer of their own: each
//! write goes to the file at once, and a read ahead for `underflow`
//! keeps one byte in the buffer's last-character word, as Visual C++
//! keeps one for an unbuffered stream. A strstreambuf on the program's
//! array writes into it up to its end; one of its own grows on the
//! runtime's heap until `str` freezes it.
//!
//! The library has no streambuf constructor a program can derive its
//! own buffer from, so every buffer is one of these three, which the
//! functions here tell apart by their vtables. They don't call a
//! buffer's virtual functions through the program: one whose vtable
//! isn't theirs takes and gives no bytes.
//!
//! The runtime does no locking: `ios` and the buffers say so with a
//! lock flag of 0, so a program's inline `lock` leaves their critical
//! sections alone.

use super::io::{self, FdRead};
use super::stdio::{self, Got};
use super::{Writer, bytes, cstr, dll_index, heap_alloc, heap_free, put, read32, var_at, write32};
use crate::cpu::Cpu;

const EOF: u32 = u32::MAX;

/// The first ordinal of these functions: after Windows' last and the
/// built-in MSVCRT's other functions that Windows doesn't have, but for
/// CRTDLL.DLL's own, which come after these (`is_crtdlls`).
#[cfg(test)]
const FIRST_ORDINAL: u16 = 770;

// `ios`: its vtable, its buffer (`bp`), the state, the four words of
// special characters (`ispecial` and the others), whether it deletes
// its buffer, the stream tied to it, the format flags, the precision,
// the fill character, the width, the lock flag and its critical section.
const IOS_VTABLE: u32 = 0x00;
const IOS_BP: u32 = 0x04;
const IOS_STATE: u32 = 0x08;
const IOS_DELBUF: u32 = 0x1C;
const IOS_TIE: u32 = 0x20;
const IOS_FLAGS: u32 = 0x24;
const IOS_PRECISION: u32 = 0x28;
const IOS_FILL: u32 = 0x2C;
const IOS_WIDTH: u32 = 0x30;
const IOS_LOCK: u32 = 0x34;
const IOS_SIZE: u32 = 0x50;

// `istream`: its vbptr, a flag of `getline`'s and the count the last
// read took (`gcount`). `ostream`: its vbptr and a flag of its own.
const ISTREAM_FLAG: u32 = 0x04;
const ISTREAM_GCOUNT: u32 = 0x08;
const ISTREAM_SIZE: u32 = 0x0C;
const OSTREAM_FLAG: u32 = 0x04;
const OSTREAM_SIZE: u32 = 0x08;

// `streambuf`: its vtable, whether it allocated its buffer, whether it
// is unbuffered, the last character, the buffer, the put area
// (`pbase`, `pptr`, `epptr`), the get area (`eback`, `gptr`, `egptr`),
// the lock flag and its critical section. A filebuf adds the descriptor
// and whether it opened it, then, as only these functions make one,
// where its file was before the byte it read ahead; a stdiobuf adds its
// FILE; a strstreambuf, which only these functions make too, whether
// its buffer is its own and whether it is frozen.
const SB_VTABLE: u32 = 0x00;
const SB_LASTC: u32 = 0x0C;
const SB_BASE: u32 = 0x10;
const SB_PBASE: u32 = 0x18;
const SB_SIZE: u32 = 0x4C;
const FB_FD: u32 = SB_SIZE;
/// Whether the filebuf opened its file itself, which its destructor then
/// closes: 0 for one made on a descriptor, as the standard streams'.
const FB_OPENED: u32 = 0x50;
const FB_AHEAD: u32 = 0x54;
const FILEBUF_SIZE: u32 = 0x58;
const STDIO_FILE: u32 = SB_SIZE;
const STDIOBUF_SIZE: u32 = 0x50;
const SS_DYNAMIC: u32 = SB_SIZE;
const SS_FROZEN: u32 = 0x50;
const STRSTREAMBUF_SIZE: u32 = 0x54;

/// What a strstreambuf of its own takes first, and grows by at least.
const SS_GROWTH: u32 = 0x200;

// The state's bits.
const EOFBIT: u32 = 1;
const FAILBIT: u32 = 2;
const BADBIT: u32 = 4;

// The format flags.
const SKIPWS: u32 = 0x0001;
const LEFT: u32 = 0x0002;
const INTERNAL: u32 = 0x0008;
const DEC: u32 = 0x0010;
const OCT: u32 = 0x0020;
const HEX: u32 = 0x0040;
const BASEFIELD: u32 = DEC | OCT | HEX;
const SHOWBASE: u32 = 0x0080;
const UPPERCASE: u32 = 0x0200;
const SHOWPOS: u32 = 0x0400;
const UNITBUF: u32 = 0x2000;
const STDIO: u32 = 0x4000;

// The open modes.
const IN: u32 = 0x01;
const OUT: u32 = 0x02;
const ATE: u32 = 0x04;
const APP: u32 = 0x08;
const TRUNC: u32 = 0x10;
const NOCREATE: u32 = 0x20;
const NOREPLACE: u32 = 0x40;
const BINARY: u32 = 0x80;

// The places in the variable `iostream` (`TABLES_SIZE`): the tables of
// virtual base offsets of a class with an `ostream` (its `ios` 8 bytes
// on), an `istream` (0Ch) and an `iostream` (14h), the vtables of the
// stream classes (one slot each, the destructor), then those of the
// buffers.
const T_VB_OSTREAM: u32 = 0x00;
const T_VB_ISTREAM: u32 = 0x08;
const T_VB_IOSTREAM: u32 = 0x10;
const T_STREAM_VTABLES: u32 = 0x18;
const T_BUF_VTABLES: u32 = T_STREAM_VTABLES + 4 * STREAMS.len() as u32;
pub const TABLES_SIZE: u32 = T_BUF_VTABLES + 4 * (BUFS.len() * BUF_SLOTS.len()) as u32;

/// The stream classes the functions here make, which a program can
/// derive from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stream {
    Ios,
    Ostrstream,
    Ifstream,
    Ofstream,
    Fstream,
    // The classes of the standard streams `cin`, and `cout`, `cerr` and
    // `clog`, whose vtables are variables of their own, after the
    // `iostream` variable's.
    IstreamWithassign,
    OstreamWithassign,
}

/// The classes whose vtables are in the `iostream` variable.
const STREAMS: [Stream; 5] = [
    Stream::Ios,
    Stream::Ostrstream,
    Stream::Ifstream,
    Stream::Ofstream,
    Stream::Fstream,
];

impl Stream {
    fn index(self) -> usize {
        STREAMS.iter().position(|&s| s == self).unwrap()
    }

    fn vtable(self) -> u32 {
        match self {
            Stream::IstreamWithassign => var_at(super::V_ISTREAM_WITHASSIGN_VTABLE),
            Stream::OstreamWithassign => var_at(super::V_OSTREAM_WITHASSIGN_VTABLE),
            _ => tables() + T_STREAM_VTABLES + 4 * self.index() as u32,
        }
    }

    /// Where its `ios` is in an object of the class.
    fn ios_offset(self) -> u32 {
        match self {
            Stream::Ios => 0,
            Stream::Ostrstream | Stream::Ofstream | Stream::OstreamWithassign => OSTREAM_SIZE,
            Stream::Ifstream | Stream::IstreamWithassign => ISTREAM_SIZE,
            Stream::Fstream => ISTREAM_SIZE + OSTREAM_SIZE,
        }
    }

    /// Its deleting destructor, its vtable's slot.
    fn destructor(self) -> &'static str {
        match self {
            Stream::Ios => "??_Eios@@UAEPAXI@Z",
            Stream::Ostrstream => "??_Eostrstream@@UAEPAXI@Z",
            Stream::Ifstream => "??_Eifstream@@UAEPAXI@Z",
            Stream::Ofstream => "??_Eofstream@@UAEPAXI@Z",
            Stream::Fstream => "??_Efstream@@UAEPAXI@Z",
            Stream::IstreamWithassign => "??_Eistream_withassign@@UAEPAXI@Z",
            Stream::OstreamWithassign => "??_Eostream_withassign@@UAEPAXI@Z",
        }
    }
}

/// The buffers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Buf {
    Str,
    File,
    Stdio,
}

const BUFS: [Buf; 3] = [Buf::Str, Buf::File, Buf::Stdio];

/// A buffer's virtual functions after its deleting destructor, as
/// `streambuf` declares them: `sync`, `setbuf`, `seekoff`, `seekpos`,
/// `xsputn`, `xsgetn`, `overflow`, `underflow`, `pbackfail` and
/// `doallocate`. The three buffers share these functions, which tell
/// them apart by their vtables; they aren't exported.
const BUF_SLOTS: [&str; 11] = [
    "",
    "iostream: sync",
    "iostream: setbuf",
    "iostream: seekoff",
    "iostream: seekpos",
    "iostream: xsputn",
    "iostream: xsgetn",
    "iostream: overflow",
    "iostream: underflow",
    "iostream: pbackfail",
    "iostream: doallocate",
];

impl Buf {
    fn index(self) -> usize {
        BUFS.iter().position(|&b| b == self).unwrap()
    }

    fn vtable(self) -> u32 {
        tables() + T_BUF_VTABLES + 4 * (self.index() * BUF_SLOTS.len()) as u32
    }

    fn size(self) -> u32 {
        match self {
            Buf::Str => STRSTREAMBUF_SIZE,
            Buf::File => FILEBUF_SIZE,
            Buf::Stdio => STDIOBUF_SIZE,
        }
    }

    fn destructor(self) -> &'static str {
        match self {
            Buf::Str => "??_Estrstreambuf@@UAEPAXI@Z",
            Buf::File => "??_Efilebuf@@UAEPAXI@Z",
            Buf::Stdio => "??_Estdiobuf@@UAEPAXI@Z",
        }
    }
}

/// The classes whose members MSVCRT20.DLL exports: every function here
/// is a member of one of them or takes one, and none of MSVCRT's other
/// exports names one.
const CLASSES: [&str; 14] = [
    "ios",
    "istream",
    "ostream",
    "iostream",
    "streambuf",
    "strstreambuf",
    "ostrstream",
    "filebuf",
    "ifstream",
    "ofstream",
    "fstream",
    "stdiobuf",
    "istream_withassign",
    "ostream_withassign",
];

/// Whether `name` is one of these functions, which only MSVCRT20.DLL and
/// MSVCIRT.DLL forward: a member of one of the classes (`class_of`), or a
/// function that takes or gives one, whose decorated name reads
/// `V<class>@@` for a class an argument or the result is.
pub fn is_iostream(name: &str) -> bool {
    let class_of = class_of(name);
    CLASSES
        .iter()
        .any(|&class| class_of == Some(class) || name.contains(&format!("V{class}@@")))
}

/// The class of the member whose decorated name is `name`: after its own
/// name (`?str@strstreambuf@@`), or, for a constructor, a destructor, an
/// operator or a vtable, after the special name's code (`??0ios@@`,
/// `??_Eios@@`, `??6ostream@@`, `??_7exception@@`).
pub fn class_of(name: &str) -> Option<&str> {
    let scope = if let Some(rest) = name.strip_prefix("??_") {
        rest.get(1..)
    } else if let Some(rest) = name.strip_prefix("??") {
        rest.get(1..)
    } else if let Some(rest) = name.strip_prefix('?') {
        rest.split_once('@').map(|(_, scope)| scope)
    } else {
        None
    };
    scope
        .and_then(|s| s.split_once("@@"))
        .map(|(class, _)| class)
}

fn tables() -> u32 {
    var_at(super::V_IOSTREAM)
}

/// The address of the stub of MSVCRT's function `name`.
fn api_address(name: &str) -> u32 {
    let index = super::apis::APIS
        .iter()
        .position(|api| api.name == name)
        .unwrap_or_else(|| panic!("MSVCRT has no {name}"));
    crate::win32::stubs::stub_address(dll_index(), index)
}

/// Fill the tables for a process (`init`).
pub(super) fn init(w: &mut Writer) -> Option<()> {
    let at = tables();
    for (table, offset) in [
        (T_VB_OSTREAM, OSTREAM_SIZE),
        (T_VB_ISTREAM, ISTREAM_SIZE),
        (T_VB_IOSTREAM, ISTREAM_SIZE + OSTREAM_SIZE),
    ] {
        w.u32(at + table, 0)?;
        w.u32(at + table + 4, offset)?;
    }
    for stream in STREAMS
        .into_iter()
        .chain([Stream::IstreamWithassign, Stream::OstreamWithassign])
    {
        w.u32(stream.vtable(), api_address(stream.destructor()))?;
    }
    for buf in BUFS {
        w.u32(buf.vtable(), api_address(buf.destructor()))?;
        for (slot, name) in BUF_SLOTS.iter().enumerate().skip(1) {
            w.u32(buf.vtable() + 4 * slot as u32, api_address(name))?;
        }
    }
    standard_streams(w)
}

/// `cin`, `cout`, `cerr` and `clog` as Windows 98 SE's MSVCIRT.DLL
/// (4.20.0.6164) has them when it loads
/// (fixtures/probe-msvcirt-streams): each on a filebuf of its own, on
/// descriptor 0, 1, 2 and 2, which the stream deletes (`x_delbuf` 1).
/// `cin` skips white space, `cerr` has `ios::unitbuf`, and the three
/// but `cout` are tied to `cout`. The rest of each `ios` is as a new one
/// has it: state 0, precision 6, spaces to fill.
///
/// Windows makes the filebufs on its heap as MSVCIRT.DLL loads. These
/// are in MSVCRT's data, so that the heap of each program that uses
/// MSVCRT stays as it was; a program would only see the difference if
/// it deleted the standard streams themselves. Windows' filebuf has no
/// buffer until its first write, where these write each byte to the
/// descriptor at once, as all the filebufs here do (the module's
/// comment); and the lock flags are 0 here, -1 there, as for every
/// stream here.
fn standard_streams(w: &mut Writer) -> Option<()> {
    use super::{V_CERR, V_CIN, V_CLOG, V_COUT};
    let cout = var_at(V_COUT);
    let streams = [
        (V_CIN, Stream::IstreamWithassign, 0, cout, SKIPWS),
        (V_COUT, Stream::OstreamWithassign, 1, 0, 0),
        (V_CERR, Stream::OstreamWithassign, 2, cout, UNITBUF),
        (V_CLOG, Stream::OstreamWithassign, 2, cout, 0),
    ];
    for (i, (var, stream, fd, tie, flags)) in streams.into_iter().enumerate() {
        let sb = var_at(super::V_STANDARD_FILEBUFS) + i as u32 * FILEBUF_SIZE;
        let mut buf = vec![0u8; FILEBUF_SIZE as usize];
        let mut word = |at: u32, value: u32| {
            buf[at as usize..][..4].copy_from_slice(&value.to_le_bytes());
        };
        word(SB_VTABLE, Buf::File.vtable());
        word(SB_LASTC, EOF);
        word(FB_FD, fd);
        w.bytes(sb, &buf)?;
        let this = var_at(var);
        let ios = this + stream.ios_offset();
        let table = if stream == Stream::IstreamWithassign {
            T_VB_ISTREAM
        } else {
            T_VB_OSTREAM
        };
        // The vbptr, then `istream`'s or `ostream`'s fields, all 0.
        w.u32(this, tables() + table)?;
        let mut words = [0u32; (IOS_SIZE / 4) as usize];
        words[(IOS_VTABLE / 4) as usize] = stream.vtable();
        words[(IOS_BP / 4) as usize] = sb;
        words[(IOS_DELBUF / 4) as usize] = 1;
        words[(IOS_TIE / 4) as usize] = tie;
        words[(IOS_FLAGS / 4) as usize] = flags;
        words[(IOS_PRECISION / 4) as usize] = 6;
        words[(IOS_FILL / 4) as usize] = b' ' as u32;
        let data: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        w.bytes(ios, &data)?;
    }
    Some(())
}

// Objects.

/// The `ios` of the `istream` or `ostream` part at `this`, through its
/// table of virtual base offsets.
fn ios_of(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let table = read32(cpu, this)?;
    let offset = read32(cpu, table.wrapping_add(4))?;
    Some(this.wrapping_add(offset))
}

fn get(cpu: &mut Cpu, object: u32, field: u32) -> Option<u32> {
    read32(cpu, object.wrapping_add(field))
}

fn set(cpu: &mut Cpu, object: u32, field: u32, value: u32) -> Option<()> {
    write32(cpu, object.wrapping_add(field), value)
}

/// Set bits of the state of `ios`.
fn fail(cpu: &mut Cpu, ios: u32, bits: u32) -> Option<()> {
    let state = get(cpu, ios, IOS_STATE)?;
    set(cpu, ios, IOS_STATE, state | bits)
}

/// Build the `ios` at `ios` on the buffer `sb`, which may be 0: no
/// stream tied, no flags, a precision of 6, spaces to fill.
fn ios_construct(cpu: &mut Cpu, ios: u32, sb: u32) -> Option<()> {
    let mut words = [0u32; (IOS_LOCK / 4 + 1) as usize];
    words[(IOS_VTABLE / 4) as usize] = Stream::Ios.vtable();
    words[(IOS_BP / 4) as usize] = sb;
    words[(IOS_STATE / 4) as usize] = if sb == 0 { BADBIT } else { 0 };
    words[(IOS_PRECISION / 4) as usize] = 6;
    words[(IOS_FILL / 4) as usize] = b' ' as u32;
    let data: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    put(cpu, ios, &data)
}

/// `ios::init`: the stream's buffer is `sb` from now on, the one it
/// owned deleted.
fn ios_set_buffer(cpu: &mut Cpu, ios: u32, sb: u32) -> Option<()> {
    let old = get(cpu, ios, IOS_BP)?;
    if old != 0 && old != sb && get(cpu, ios, IOS_DELBUF)? != 0 {
        delete_buffer(cpu, old)?;
    }
    set(cpu, ios, IOS_BP, sb)?;
    let state = get(cpu, ios, IOS_STATE)?;
    let state = if sb == 0 {
        state | BADBIT
    } else {
        state & !BADBIT
    };
    set(cpu, ios, IOS_STATE, state)
}

/// `ios`'s destructor: the buffer it owns deleted, none left.
fn ios_destroy(cpu: &mut Cpu, ios: u32) -> Option<()> {
    let sb = get(cpu, ios, IOS_BP)?;
    if sb != 0 && get(cpu, ios, IOS_DELBUF)? != 0 {
        delete_buffer(cpu, sb)?;
    }
    set(cpu, ios, IOS_BP, 0)?;
    set(cpu, ios, IOS_STATE, BADBIT)
}

/// The `ios` of a stream whose constructor got `whole` (its hidden last
/// argument) at `this`: with `whole`, the vbptr set to `table` and the
/// `ios` built on `sb` past `size` bytes; else the derived class's, its
/// buffer set to `sb`.
fn base_construct(
    cpu: &mut Cpu,
    this: u32,
    whole: u32,
    table: u32,
    size: u32,
    sb: u32,
) -> Option<u32> {
    if whole != 0 {
        set(cpu, this, 0, tables() + table)?;
        let ios = this.wrapping_add(size);
        ios_construct(cpu, ios, sb)?;
        Some(ios)
    } else {
        let ios = ios_of(cpu, this)?;
        ios_set_buffer(cpu, ios, sb)?;
        Some(ios)
    }
}

/// `ostream(streambuf *)` at `this`.
fn ostream_construct(cpu: &mut Cpu, this: u32, whole: u32, sb: u32) -> Option<u32> {
    let ios = base_construct(cpu, this, whole, T_VB_OSTREAM, OSTREAM_SIZE, sb)?;
    set(cpu, this, OSTREAM_FLAG, 0)?;
    Some(ios)
}

/// `istream(streambuf *)` at `this`: it skips white space.
fn istream_construct(cpu: &mut Cpu, this: u32, whole: u32, sb: u32) -> Option<u32> {
    let ios = base_construct(cpu, this, whole, T_VB_ISTREAM, ISTREAM_SIZE, sb)?;
    set(cpu, this, ISTREAM_FLAG, 0)?;
    set(cpu, this, ISTREAM_GCOUNT, 0)?;
    let flags = get(cpu, ios, IOS_FLAGS)?;
    set(cpu, ios, IOS_FLAGS, flags | SKIPWS)?;
    Some(ios)
}

/// `iostream(streambuf *)` at `this`: an `istream`, then an `ostream` at
/// 0Ch, one `ios` past both.
fn iostream_construct(cpu: &mut Cpu, this: u32, whole: u32, sb: u32) -> Option<u32> {
    let size = ISTREAM_SIZE + OSTREAM_SIZE;
    let ios = base_construct(cpu, this, whole, T_VB_IOSTREAM, size, sb)?;
    let out = this.wrapping_add(ISTREAM_SIZE);
    if whole != 0 {
        set(cpu, out, 0, tables() + T_VB_OSTREAM)?;
    }
    set(cpu, this, ISTREAM_FLAG, 0)?;
    set(cpu, this, ISTREAM_GCOUNT, 0)?;
    set(cpu, out, OSTREAM_FLAG, 0)?;
    let flags = get(cpu, ios, IOS_FLAGS)?;
    set(cpu, ios, IOS_FLAGS, flags | SKIPWS)?;
    Some(ios)
}

/// The stream of class `stream` with the `ios` at `ios` owns its buffer.
fn own_buffer(cpu: &mut Cpu, ios: u32, stream: Stream) -> Option<()> {
    set(cpu, ios, IOS_VTABLE, stream.vtable())?;
    set(cpu, ios, IOS_DELBUF, 1)
}

// Buffers.

/// A buffer's pointers: its buffer (`base`, `ebuf`), put area and get
/// area.
#[derive(Clone, Copy)]
struct Areas {
    base: u32,
    ebuf: u32,
    pbase: u32,
    pptr: u32,
    epptr: u32,
    eback: u32,
    gptr: u32,
    egptr: u32,
}

impl Areas {
    fn load(cpu: &mut Cpu, sb: u32) -> Option<Areas> {
        let raw = bytes(cpu, sb.wrapping_add(SB_BASE), 32)?;
        let w = |i: usize| u32::from_le_bytes(raw[4 * i..4 * i + 4].try_into().unwrap());
        Some(Areas {
            base: w(0),
            ebuf: w(1),
            pbase: w(2),
            pptr: w(3),
            epptr: w(4),
            eback: w(5),
            gptr: w(6),
            egptr: w(7),
        })
    }

    fn store(&self, cpu: &mut Cpu, sb: u32) -> Option<()> {
        let words = [
            self.base, self.ebuf, self.pbase, self.pptr, self.epptr, self.eback, self.gptr,
            self.egptr,
        ];
        let data: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        put(cpu, sb.wrapping_add(SB_BASE), &data)
    }

    /// The bytes the put area has room for.
    fn put_room(&self) -> u32 {
        if self.pptr == 0 {
            0
        } else {
            self.epptr.saturating_sub(self.pptr)
        }
    }
}

/// A new buffer of kind `buf` at `sb`, `size` bytes, its fields 0 but
/// for the vtable and whether it is unbuffered.
fn buffer_construct(cpu: &mut Cpu, sb: u32, buf: Buf) -> Option<()> {
    let mut data = vec![0u8; buf.size() as usize];
    data[SB_VTABLE as usize..][..4].copy_from_slice(&buf.vtable().to_le_bytes());
    if buf != Buf::Str {
        // Unbuffered.
        data[8..12].copy_from_slice(&1u32.to_le_bytes());
    }
    put(cpu, sb, &data)
}

/// A new buffer of kind `buf` on the runtime's heap, as `operator new`
/// gives one; 0 when there is no memory.
fn new_buffer(cpu: &mut Cpu, buf: Buf) -> Option<u32> {
    let Some(sb) = heap_alloc(cpu, buf.size()) else {
        return Some(0);
    };
    buffer_construct(cpu, sb, buf)?;
    Some(sb)
}

/// Which of the buffers `sb` is, by its vtable; None for another one.
fn kind(cpu: &mut Cpu, sb: u32) -> Option<Option<Buf>> {
    if sb == 0 {
        return Some(None);
    }
    let vtable = get(cpu, sb, SB_VTABLE)?;
    Some(BUFS.into_iter().find(|b| b.vtable() == vtable))
}

/// The buffer's destructor: a strstreambuf frees the array it grew
/// unless `str` froze it, a filebuf closes the file it opened, a
/// stdiobuf flushes its FILE.
fn buffer_destroy(cpu: &mut Cpu, sb: u32, buf: Buf) -> Option<()> {
    match buf {
        Buf::Str => {
            let a = Areas::load(cpu, sb)?;
            if get(cpu, sb, SS_DYNAMIC)? != 0 && get(cpu, sb, SS_FROZEN)? == 0 && a.base != 0 {
                heap_free(cpu, a.base);
            }
            Areas {
                base: 0,
                ebuf: 0,
                pbase: 0,
                pptr: 0,
                epptr: 0,
                eback: 0,
                gptr: 0,
                egptr: 0,
            }
            .store(cpu, sb)
        }
        Buf::File => {
            file_close(cpu, sb)?;
            Some(())
        }
        Buf::Stdio => {
            sync(cpu, sb)?;
            Some(())
        }
    }
}

/// `delete sb`, for `ios` that owns it. Another program's buffer, which
/// can't be one, is left as it is.
fn delete_buffer(cpu: &mut Cpu, sb: u32) -> Option<()> {
    if let Some(buf) = kind(cpu, sb)? {
        buffer_destroy(cpu, sb, buf)?;
        heap_free(cpu, sb);
    }
    Some(())
}

/// Make room for `need` more bytes in a strstreambuf's put area, growing
/// its own array. False when there is none: an array of the program's
/// is full, or `str` froze the buffer.
fn str_room(cpu: &mut Cpu, sb: u32, need: u32) -> Option<bool> {
    let mut a = Areas::load(cpu, sb)?;
    if a.put_room() >= need {
        return Some(true);
    }
    if get(cpu, sb, SS_DYNAMIC)? == 0 || get(cpu, sb, SS_FROZEN)? != 0 {
        return Some(false);
    }
    let old = a.ebuf.wrapping_sub(a.base);
    let used = if a.base == 0 {
        0
    } else {
        a.pptr.max(a.egptr).wrapping_sub(a.base)
    };
    let size = (old + old.max(SS_GROWTH)).max(used + need);
    let Some(new) = heap_alloc(cpu, size) else {
        return Some(false);
    };
    if a.base == 0 {
        a = Areas {
            base: new,
            ebuf: new + size,
            pbase: new,
            pptr: new,
            epptr: new + size,
            eback: new,
            gptr: new,
            egptr: new,
        };
    } else {
        let data = bytes(cpu, a.base, used)?;
        put(cpu, new, &data)?;
        heap_free(cpu, a.base);
        let moved = |p: u32| if p == 0 { 0 } else { p - a.base + new };
        a = Areas {
            base: new,
            ebuf: new + size,
            pbase: moved(a.pbase),
            pptr: moved(a.pptr),
            epptr: new + size,
            eback: moved(a.eback),
            gptr: moved(a.gptr),
            egptr: moved(a.egptr),
        };
    }
    a.store(cpu, sb)?;
    Some(true)
}

/// Write `data` through the buffer `sb`: how many bytes it took.
fn sputn(cpu: &mut Cpu, sb: u32, data: &[u8]) -> Option<usize> {
    let Some(buf) = kind(cpu, sb)? else {
        return Some(0);
    };
    match buf {
        Buf::Str => {
            if !str_room(cpu, sb, data.len() as u32)? {
                // As much as the array has room for.
                let mut a = Areas::load(cpu, sb)?;
                let n = (a.put_room() as usize).min(data.len());
                put(cpu, a.pptr, &data[..n])?;
                a.pptr += n as u32;
                a.store(cpu, sb)?;
                return Some(n);
            }
            let mut a = Areas::load(cpu, sb)?;
            put(cpu, a.pptr, data)?;
            a.pptr += data.len() as u32;
            a.store(cpu, sb)?;
            Some(data.len())
        }
        Buf::File => {
            let fd = get(cpu, sb, FB_FD)?;
            if fd == EOF {
                return Some(0);
            }
            drop_read_ahead(cpu, sb, buf)?;
            Some(io::write_fd(cpu, fd, data).unwrap_or(0) as usize)
        }
        Buf::Stdio => {
            let file = get(cpu, sb, STDIO_FILE)?;
            drop_read_ahead(cpu, sb, buf)?;
            stdio::write_stream(cpu, file, data)
        }
    }
}

/// Read up to `count` bytes through the buffer `sb`: what its get area
/// holds first, then from its file, to the end of the file. A console
/// that has no line yet makes the call that reads wait for one and run
/// again (`io::wait_for_console`), however many bytes came, as Windows
/// 98 SE's MSVCIRT.DLL reads `cin` across lines until it has `count`
/// (fixtures/probe-msvcirt-streams): the bytes taken go back, those of
/// the get area to it and those of the console to its pending line. The
/// caller has changed nothing that running again would repeat.
fn sgetn(cpu: &mut Cpu, sb: u32, count: u32) -> Option<Vec<u8>> {
    let Some(buf) = kind(cpu, sb)? else {
        return Some(Vec::new());
    };
    let before = Areas::load(cpu, sb)?;
    let mut a = before;
    if buf == Buf::Str && a.pptr > a.egptr {
        a.egptr = a.pptr;
    }
    let held = if a.gptr == 0 {
        0
    } else {
        a.egptr.saturating_sub(a.gptr).min(count)
    };
    let mut out = Vec::new();
    if held != 0 {
        out = bytes(cpu, a.gptr, held)?;
        a.gptr += held;
        a.store(cpu, sb)?;
    }
    let want = count - held;
    if want == 0 {
        return Some(out);
    }
    match buf {
        Buf::Str => {}
        Buf::File => {
            let fd = get(cpu, sb, FB_FD)?;
            if fd != EOF {
                // A read in text mode gives fewer bytes than it asks for
                // when CR LFs become LFs, so it goes on to the end.
                while (out.len() as u32) < count {
                    let left = (count - out.len() as u32).min(0x1000);
                    match io::read_fd(cpu, fd, left) {
                        FdRead::Data(data) if !data.is_empty() => out.extend(data),
                        FdRead::Wait => {
                            before.store(cpu, sb)?;
                            for &b in out[held as usize..].iter().rev() {
                                cpu.con_pending.push_front(b);
                            }
                            return io::wait_for_console(cpu).map(|_| Vec::new());
                        }
                        _ => break,
                    }
                }
            }
        }
        Buf::Stdio => {
            let file = get(cpu, sb, STDIO_FILE)?;
            while (out.len() as u32) < count {
                match stdio::getc(cpu, file) {
                    Got::Byte(b) => out.push(b),
                    Got::Fault => return None,
                    // The console's line that hasn't come is the end,
                    // as a stream that can't wait has it.
                    Got::End | Got::Wait => break,
                }
            }
        }
    }
    Some(out)
}

/// One byte read ahead from the file of an unbuffered buffer, kept in
/// its last-character word, which becomes its get area. A console with
/// no line yet makes the call wait for one and run again.
fn read_ahead(cpu: &mut Cpu, sb: u32, buf: Buf) -> Option<u32> {
    let byte = match buf {
        Buf::Str => return Some(EOF),
        Buf::File => {
            let fd = get(cpu, sb, FB_FD)?;
            if fd == EOF {
                return Some(EOF);
            }
            let before = io::tell_fd(cpu, fd);
            match io::read_fd(cpu, fd, 1) {
                FdRead::Data(data) if !data.is_empty() => {
                    set(cpu, sb, FB_AHEAD, before.map_or(EOF, |at| at as u32))?;
                    data[0]
                }
                FdRead::Wait => return io::wait_for_console(cpu),
                _ => return Some(EOF),
            }
        }
        Buf::Stdio => {
            let file = get(cpu, sb, STDIO_FILE)?;
            match stdio::getc(cpu, file) {
                Got::Byte(b) => b,
                Got::Fault => return None,
                Got::End | Got::Wait => return Some(EOF),
            }
        }
    };
    let hold = sb.wrapping_add(SB_LASTC);
    set(cpu, sb, SB_LASTC, byte as u32)?;
    let mut a = Areas::load(cpu, sb)?;
    a.eback = hold;
    a.gptr = hold;
    a.egptr = hold + 1;
    a.store(cpu, sb)?;
    Some(byte as u32)
}

/// A byte read ahead and not taken goes back to the file, so that a
/// write or a seek is where the program's reads got to.
fn drop_read_ahead(cpu: &mut Cpu, sb: u32, buf: Buf) -> Option<()> {
    let mut a = Areas::load(cpu, sb)?;
    let hold = sb.wrapping_add(SB_LASTC);
    if a.gptr != hold || a.egptr != hold + 1 {
        return Some(());
    }
    let byte = get(cpu, sb, SB_LASTC)? as u8;
    match buf {
        Buf::Str => {}
        Buf::File => {
            // Back to where the file was before it: in text mode the
            // byte can have been a CR LF.
            let fd = get(cpu, sb, FB_FD)?;
            let _ = match get(cpu, sb, FB_AHEAD)? {
                EOF => io::seek_fd(cpu, fd, -1, 1),
                at => io::seek_fd(cpu, fd, at as i64, 0),
            };
        }
        Buf::Stdio => {
            let file = get(cpu, sb, STDIO_FILE)?;
            stdio::ungetc_byte(cpu, file, byte);
        }
    }
    a.eback = 0;
    a.gptr = 0;
    a.egptr = 0;
    a.store(cpu, sb)
}

/// `sync`: 0, or EOF.
fn sync(cpu: &mut Cpu, sb: u32) -> Option<u32> {
    let Some(buf) = kind(cpu, sb)? else {
        return Some(EOF);
    };
    match buf {
        Buf::Str => Some(0),
        Buf::File => {
            drop_read_ahead(cpu, sb, buf)?;
            Some(0)
        }
        Buf::Stdio => {
            drop_read_ahead(cpu, sb, buf)?;
            let file = get(cpu, sb, STDIO_FILE)?;
            Some(if stdio::flush(cpu, file)? { 0 } else { EOF })
        }
    }
}

/// `filebuf::close`: the file closed. False if none was open or closing
/// it failed.
fn file_close(cpu: &mut Cpu, sb: u32) -> Option<bool> {
    if get(cpu, sb, FB_OPENED)? == 0 {
        return Some(false);
    }
    drop_read_ahead(cpu, sb, Buf::File)?;
    let fd = get(cpu, sb, FB_FD)?;
    set(cpu, sb, FB_OPENED, 0)?;
    set(cpu, sb, FB_FD, EOF)?;
    Some(io::close_fd(cpu, fd).is_some())
}

/// `filebuf::open(name, mode, prot)`: the file opened as the open mode
/// says, in text mode unless it says binary. False if it can't be, if
/// the mode says neither `ios::in` nor `ios::out`, or if one is open
/// already.
///
/// As Visual C++'s filebuf has it, a missing file is made unless the
/// mode says `ios::nocreate`, reading included, so an ifstream of a
/// file that isn't there makes it empty; `ios::app` and `ios::trunc`
/// mean `ios::out` too, and writing alone, at neither the end nor a
/// place kept, and not `ios::noreplace`, empties the file.
fn file_open(cpu: &mut Cpu, sb: u32, name: u32, mode: u32) -> Option<bool> {
    if get(cpu, sb, FB_OPENED)? != 0 {
        return Some(false);
    }
    let mut mode = mode;
    if mode & (APP | TRUNC) != 0 {
        mode |= OUT;
    }
    if mode & OUT != 0 && mode & (IN | APP | ATE | NOREPLACE) == 0 {
        mode |= TRUNC;
    }
    let mut flags = match mode & (IN | OUT) {
        0 => return Some(false),
        IN => 0,
        OUT => io::O_WRONLY,
        _ => io::O_RDWR,
    };
    flags |= if mode & BINARY != 0 {
        io::O_BINARY
    } else {
        io::O_TEXT
    };
    if mode & NOCREATE == 0 {
        flags |= io::O_CREAT;
    }
    if mode & NOREPLACE != 0 {
        flags |= io::O_EXCL;
    }
    if mode & TRUNC != 0 {
        flags |= io::O_TRUNC;
    }
    if mode & APP != 0 {
        flags |= io::O_APPEND;
    }
    let name = cstr(cpu, name)?;
    let Some(fd) = io::open_path(cpu, &name, flags) else {
        return Some(false);
    };
    if mode & ATE != 0 {
        let _ = io::seek_fd(cpu, fd, 0, 2);
    }
    set(cpu, sb, FB_FD, fd)?;
    set(cpu, sb, FB_OPENED, 1)?;
    Some(true)
}

/// `seekoff(offset, dir, mode)`: the new position, or EOF. A
/// strstreambuf moves its put pointer for `ios::out` and its get pointer
/// for `ios::in`, from the start of its array, where the pointer is or
/// the end of what was written; a file buffer moves the file's position.
fn seekoff(cpu: &mut Cpu, sb: u32, offset: i32, dir: u32, mode: u32) -> Option<u32> {
    let Some(buf) = kind(cpu, sb)? else {
        return Some(EOF);
    };
    match buf {
        Buf::Str => {
            if mode & OUT != 0 && get(cpu, sb, SB_PBASE)? == 0 && !str_room(cpu, sb, 1)? {
                return Some(EOF);
            }
            let mut a = Areas::load(cpu, sb)?;
            // The end of what was written, which the get area keeps once
            // the put pointer moves back.
            let end = a.pptr.max(a.egptr);
            a.egptr = end;
            let mut pos = EOF;
            if mode & OUT != 0 {
                let from = match dir {
                    0 => a.pbase,
                    1 => a.pptr,
                    _ => end,
                };
                let to = from.wrapping_add(offset as u32);
                if to < a.pbase || to > a.epptr {
                    return Some(EOF);
                }
                a.pptr = to;
                pos = to - a.pbase;
            }
            if mode & IN != 0 {
                let from = match dir {
                    0 => a.eback,
                    1 => a.gptr,
                    _ => end,
                };
                let to = from.wrapping_add(offset as u32);
                if to < a.eback || to > end {
                    return Some(EOF);
                }
                a.gptr = to;
                pos = to - a.eback;
            }
            a.store(cpu, sb)?;
            Some(pos)
        }
        Buf::File => {
            let fd = get(cpu, sb, FB_FD)?;
            if fd == EOF {
                return Some(EOF);
            }
            drop_read_ahead(cpu, sb, buf)?;
            Some(io::seek_fd(cpu, fd, offset as i64, dir.min(2)).map_or(EOF, |p| p as u32))
        }
        Buf::Stdio => {
            drop_read_ahead(cpu, sb, buf)?;
            let file = get(cpu, sb, STDIO_FILE)?;
            if stdio::seek_stream(cpu, file, offset as i64, dir.min(2))? != 0 {
                return Some(EOF);
            }
            Some(stdio::tell_stream(cpu, file)?.map_or(EOF, |p| p as u32))
        }
    }
}

// The buffers' virtual functions.

/// The deleting destructor of the buffer `this` of kind `buf`: with bit
/// 0 of `flags` its memory is freed too.
fn buffer_delete(cpu: &mut Cpu, buf: Buf, flags: u32) -> Option<u32> {
    let this = cpu.ecx();
    buffer_destroy(cpu, this, buf)?;
    if flags & 1 != 0 {
        heap_free(cpu, this);
    }
    Some(this)
}

/// ??_Estrstreambuf@@UAEPAXI@Z(flags).
pub fn strstreambuf_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    buffer_delete(cpu, Buf::Str, args[0])
}

/// ??_Efilebuf@@UAEPAXI@Z(flags).
pub fn filebuf_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    buffer_delete(cpu, Buf::File, args[0])
}

/// ??_Estdiobuf@@UAEPAXI@Z(flags).
pub fn stdiobuf_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    buffer_delete(cpu, Buf::Stdio, args[0])
}

/// `sync()`.
pub fn buf_sync(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    sync(cpu, this)
}

/// `setbuf(buffer, length)`: none of the buffers takes the program's
/// array, so 0, as for a buffer that can't.
pub fn buf_setbuf(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// `seekoff(offset, dir, mode)`.
pub fn buf_seekoff(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    seekoff(cpu, this, args[0] as i32, args[1], args[2])
}

/// `seekpos(position, mode)`: `seekoff` from the start.
pub fn buf_seekpos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    seekoff(cpu, this, args[0] as i32, 0, args[1])
}

/// `xsputn(text, count)`: how many bytes went.
pub fn buf_xsputn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let count = (args[1] as i32).max(0) as u32;
    let data = bytes(cpu, args[0], count)?;
    Some(sputn(cpu, this, &data)? as u32)
}

/// `xsgetn(buffer, count)`: how many bytes came.
pub fn buf_xsgetn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let count = (args[1] as i32).max(0) as u32;
    if !cpu.bus.guest_probe(args[0], count as usize, true) {
        return None;
    }
    let data = sgetn(cpu, this, count)?;
    put(cpu, args[0], &data)?;
    Some(data.len() as u32)
}

/// `overflow(c)`: `c` written when the put area is full, or the buffer
/// synced for EOF. `c`, or 0 for EOF; EOF if it can't be written.
pub fn buf_overflow(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let c = args[0];
    if c == EOF {
        return Some(if sync(cpu, this)? == EOF { EOF } else { 0 });
    }
    Some(if sputn(cpu, this, &[c as u8])? == 1 {
        c & 0xFF
    } else {
        EOF
    })
}

/// `underflow()`: the next byte to read, not taken, or EOF.
pub fn buf_underflow(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let Some(buf) = kind(cpu, this)? else {
        return Some(EOF);
    };
    let mut a = Areas::load(cpu, this)?;
    if buf == Buf::Str && a.pptr > a.egptr {
        a.egptr = a.pptr;
        a.store(cpu, this)?;
    }
    if a.gptr != 0 && a.gptr < a.egptr {
        let byte = bytes(cpu, a.gptr, 1)?[0];
        return Some(byte as u32);
    }
    read_ahead(cpu, this, buf)
}

/// `pbackfail(c)`: no byte goes back past the get area.
pub fn buf_pbackfail(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(EOF)
}

/// `doallocate()`: a strstreambuf of its own takes its first array; the
/// others stay unbuffered. 1, or EOF.
pub fn buf_doallocate(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    if kind(cpu, this)? == Some(Buf::Str) && str_room(cpu, this, 1)? {
        return Some(1);
    }
    Some(EOF)
}

// strstreambuf and stdiobuf.

/// ?str@strstreambuf@@QAEPADXZ: the array, frozen, so that the buffer
/// neither grows nor frees it any more.
pub fn strstreambuf_str(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    set(cpu, this, SS_FROZEN, 1)?;
    get(cpu, this, SB_BASE)
}

/// ?freeze@strstreambuf@@QAEXH@Z(n): frozen, or not again.
pub fn strstreambuf_freeze(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    set(cpu, this, SS_FROZEN, (args[0] != 0) as u32)?;
    Some(0)
}

/// ??0stdiobuf@@QAE@PAU_iobuf@@@Z(file): an unbuffered buffer on the
/// FILE, in the program's memory.
pub fn stdiobuf_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    buffer_construct(cpu, this, Buf::Stdio)?;
    set(cpu, this, STDIO_FILE, args[0])?;
    Some(this)
}

/// ??1stdiobuf@@UAE@XZ: the FILE flushed.
pub fn stdiobuf_destroy(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    buffer_destroy(cpu, this, Buf::Stdio)?;
    Some(this)
}

// ios and the manipulators.

/// ??0ios@@IAE@XZ: an `ios` with no buffer, for a derived class.
pub fn ios_new(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    ios_construct(cpu, this, 0)?;
    Some(this)
}

/// ??1ios@@UAE@XZ.
pub fn ios_delete_members(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    ios_destroy(cpu, this)?;
    Some(this)
}

/// The deleting destructor of a stream of class `stream`, `this` its
/// `ios`: with bit 0 of `flags` the object is freed, from its start.
/// With bit 1 it is an array whose count is in the word before it, each
/// element destroyed from the last, and the block from that word freed
/// with bit 0.
fn stream_delete(cpu: &mut Cpu, stream: Stream, flags: u32) -> Option<u32> {
    let this = cpu.ecx();
    let start = this.wrapping_sub(stream.ios_offset());
    if flags & 2 == 0 {
        ios_destroy(cpu, this)?;
        if flags & 1 != 0 {
            heap_free(cpu, start);
        }
        return Some(start);
    }
    let block = start.wrapping_sub(4);
    let count = read32(cpu, block)?;
    let size = stream.ios_offset() + IOS_SIZE;
    for i in (0..count).rev() {
        ios_destroy(cpu, this.wrapping_add(i.wrapping_mul(size)))?;
    }
    if flags & 1 != 0 {
        heap_free(cpu, block);
    }
    Some(block)
}

pub fn ios_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::Ios, args[0])
}

pub fn ostrstream_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::Ostrstream, args[0])
}

pub fn ifstream_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::Ifstream, args[0])
}

pub fn ofstream_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::Ofstream, args[0])
}

pub fn fstream_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::Fstream, args[0])
}

pub fn istream_withassign_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::IstreamWithassign, args[0])
}

pub fn ostream_withassign_delete(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    stream_delete(cpu, Stream::OstreamWithassign, args[0])
}

/// The `istream`, `ostream` and derived classes' own destructors (`this`
/// where their `ios` would be): nothing of theirs to undo, as `ios`'s
/// destructor deletes the buffer.
pub fn stream_destroy(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(cpu.ecx())
}

/// The base field of the format flags of `ios` set to `base`.
fn set_base(cpu: &mut Cpu, ios: u32, base: u32) -> Option<u32> {
    let flags = get(cpu, ios, IOS_FLAGS)?;
    set(cpu, ios, IOS_FLAGS, flags & !BASEFIELD | base)?;
    Some(ios)
}

/// ?dec@@YAAAVios@@AAV1@@Z(ios &).
pub fn dec(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_base(cpu, args[0], DEC)
}

/// ?hex@@YAAAVios@@AAV1@@Z(ios &).
pub fn hex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_base(cpu, args[0], HEX)
}

/// ?oct@@YAAAVios@@AAV1@@Z(ios &).
pub fn oct(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_base(cpu, args[0], OCT)
}

// ostream.

/// `ostream::flush` of the stream with the `ios` at `ios`: its buffer
/// synced, the fail bit set if that fails.
fn flush_ios(cpu: &mut Cpu, ios: u32) -> Option<()> {
    let sb = get(cpu, ios, IOS_BP)?;
    if sb != 0 && sync(cpu, sb)? == EOF {
        fail(cpu, ios, FAILBIT)?;
    }
    Some(())
}

/// `opfx`, before output: false, with the fail bit set, if the stream
/// isn't good; the stream tied to it flushed.
fn opfx(cpu: &mut Cpu, ios: u32) -> Option<bool> {
    if get(cpu, ios, IOS_STATE)? != 0 {
        fail(cpu, ios, FAILBIT)?;
        return Some(false);
    }
    let tie = get(cpu, ios, IOS_TIE)?;
    if tie != 0 {
        let tied = ios_of(cpu, tie)?;
        if tied != ios {
            flush_ios(cpu, tied)?;
        }
    }
    Some(true)
}

/// `osfx`, after output: the width back to 0, the stream flushed with
/// `ios::unitbuf`, standard output and error with `ios::stdio`.
fn osfx(cpu: &mut Cpu, ios: u32) -> Option<()> {
    set(cpu, ios, IOS_WIDTH, 0)?;
    let flags = get(cpu, ios, IOS_FLAGS)?;
    if flags & UNITBUF != 0 {
        flush_ios(cpu, ios)?;
    }
    if flags & STDIO != 0 {
        stdio::flush(cpu, stdio::iob(1))?;
        stdio::flush(cpu, stdio::iob(2))?;
    }
    Some(())
}

/// Write `data` to the stream's buffer: the fail and bad bits set if not
/// all of it went.
fn write(cpu: &mut Cpu, ios: u32, data: &[u8]) -> Option<()> {
    if data.is_empty() {
        return Some(());
    }
    let sb = get(cpu, ios, IOS_BP)?;
    if sputn(cpu, sb, data)? != data.len() {
        fail(cpu, ios, FAILBIT | BADBIT)?;
    }
    Some(())
}

/// Write `prefix` (a sign or a base) and `body` padded to the width with
/// the fill character: after them with `ios::left`, between them with
/// `ios::internal`, else before them.
fn write_padded(cpu: &mut Cpu, ios: u32, prefix: &[u8], body: &[u8]) -> Option<()> {
    let flags = get(cpu, ios, IOS_FLAGS)?;
    let width = get(cpu, ios, IOS_WIDTH)? as i32;
    let fill = get(cpu, ios, IOS_FILL)? as u8;
    let len = (prefix.len() + body.len()) as i32;
    let padding = vec![fill; (width - len).max(0) as usize];
    let mut out = Vec::with_capacity(len as usize + padding.len());
    if flags & INTERNAL != 0 {
        out.extend_from_slice(prefix);
        out.extend_from_slice(&padding);
        out.extend_from_slice(body);
    } else if flags & LEFT != 0 {
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
        out.extend_from_slice(&padding);
    } else {
        out.extend_from_slice(&padding);
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
    }
    write(cpu, ios, &out)
}

/// Output to the `ostream` at `this`: `opfx`, what `f` writes to its
/// `ios`, `osfx`. The stream.
fn output(cpu: &mut Cpu, this: u32, f: impl FnOnce(&mut Cpu, u32) -> Option<()>) -> Option<u32> {
    let ios = ios_of(cpu, this)?;
    if opfx(cpu, ios)? {
        f(cpu, ios)?;
        osfx(cpu, ios)?;
    }
    Some(this)
}

/// An integer as the format flags say: in hexadecimal before octal
/// before decimal, `ios::showbase`'s "0x" or "0", `ios::showpos`'s "+"
/// for a decimal above 0. A negative number in hexadecimal or octal is
/// its bits, as C's %x and %o print it; `bits` is how many it has.
fn integer(flags: u32, value: i64, bits: u32) -> (Vec<u8>, Vec<u8>) {
    let unsigned = (value as u64) & (u64::MAX >> (64 - bits));
    let upper = flags & UPPERCASE != 0;
    if flags & HEX != 0 {
        let prefix: &[u8] = match (flags & SHOWBASE != 0, upper) {
            (false, _) => b"",
            (true, false) => b"0x",
            (true, true) => b"0X",
        };
        let digits = if upper {
            format!("{unsigned:X}")
        } else {
            format!("{unsigned:x}")
        };
        return (prefix.to_vec(), digits.into_bytes());
    }
    if flags & OCT != 0 {
        let prefix: &[u8] = if flags & SHOWBASE != 0 { b"0" } else { b"" };
        return (prefix.to_vec(), format!("{unsigned:o}").into_bytes());
    }
    let prefix: &[u8] = if flags & SHOWPOS != 0 && value > 0 {
        b"+"
    } else {
        b""
    };
    (prefix.to_vec(), value.to_string().into_bytes())
}

fn print_integer(cpu: &mut Cpu, value: i64, bits: u32) -> Option<u32> {
    let this = cpu.ecx();
    output(cpu, this, |cpu, ios| {
        let flags = get(cpu, ios, IOS_FLAGS)?;
        let (prefix, digits) = integer(flags, value, bits);
        write_padded(cpu, ios, &prefix, &digits)
    })
}

/// ??6ostream@@QAEAAV0@H@Z(int) and (long).
pub fn print_int(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    print_integer(cpu, args[0] as i32 as i64, 32)
}

/// ??6ostream@@QAEAAV0@I@Z(unsigned int) and (unsigned long).
pub fn print_unsigned(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    print_integer(cpu, args[0] as i64, 32)
}

/// ??6ostream@@QAEAAV0@F@Z(short).
pub fn print_short(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    print_integer(cpu, args[0] as i16 as i64, 16)
}

/// ??6ostream@@QAEAAV0@G@Z(unsigned short).
pub fn print_unsigned_short(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    print_integer(cpu, (args[0] & 0xFFFF) as i64, 16)
}

/// ??6ostream@@QAEAAV0@E@Z(unsigned char), which `operator<<(char)`
/// calls inline: the character, padded.
pub fn print_char(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let c = args[0] as u8;
    output(cpu, this, |cpu, ios| write_padded(cpu, ios, b"", &[c]))
}

/// ??6ostream@@QAEAAV0@PBD@Z(const char *): the text, padded.
pub fn print_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let text = cstr(cpu, args[0])?;
    output(cpu, this, |cpu, ios| write_padded(cpu, ios, b"", &text))
}

/// ??6ostream@@QAEAAV0@PBX@Z(const void *): "0x" and the address's
/// eight digits, in capitals as `%p` prints them ("0X" for an address
/// with `ios::uppercase`).
pub fn print_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let pointer = args[0];
    output(cpu, this, |cpu, ios| {
        let flags = get(cpu, ios, IOS_FLAGS)?;
        let prefix: &[u8] = if pointer != 0 && flags & UPPERCASE != 0 {
            b"0X"
        } else {
            b"0x"
        };
        let digits = format!("{pointer:08X}");
        write_padded(cpu, ios, prefix, digits.as_bytes())
    })
}

/// ??6ostream@@QAEAAV0@PAVstreambuf@@@Z(streambuf *): every byte the
/// buffer has to read, copied; the fail bit set if not all of them went.
pub fn print_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let from = args[0];
    output(cpu, this, |cpu, ios| {
        let to = get(cpu, ios, IOS_BP)?;
        // All of it at once: a console with no line yet makes the call
        // run again (`sgetn`), which bytes already copied mustn't see.
        let data = sgetn(cpu, from, u32::MAX)?;
        if sputn(cpu, to, &data)? != data.len() {
            return fail(cpu, ios, FAILBIT);
        }
        Some(())
    })
}

/// Put the byte `c` to the stream at `this`, as `ostream::put` does.
fn put_byte(cpu: &mut Cpu, this: u32, c: u8) -> Option<u32> {
    output(cpu, this, |cpu, ios| write(cpu, ios, &[c]))
}

/// ?put@ostream@@QAEAAV1@D@Z(char).
pub fn ostream_put(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    put_byte(cpu, this, args[0] as u8)
}

/// ?write@ostream@@QAEAAV1@PBDH@Z(text, count): the bytes, unpadded.
pub fn ostream_write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let data = bytes(cpu, args[0], (args[1] as i32).max(0) as u32)?;
    output(cpu, this, |cpu, ios| write(cpu, ios, &data))
}

/// ?flush@ostream@@QAEAAV1@XZ.
pub fn ostream_flush(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let ios = ios_of(cpu, this)?;
    flush_ios(cpu, ios)?;
    Some(this)
}

/// ?endl@@YAAAVostream@@AAV1@@Z(ostream &): a line feed, then a flush.
pub fn endl(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    put_byte(cpu, this, b'\n')?;
    let ios = ios_of(cpu, this)?;
    flush_ios(cpu, ios)?;
    Some(this)
}

/// ?ends@@YAAAVostream@@AAV1@@Z(ostream &): a 0, which ends a string
/// stream's text.
pub fn ends(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_byte(cpu, args[0], 0)
}

/// ?flush@@YAAAVostream@@AAV1@@Z(ostream &).
pub fn flush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let ios = ios_of(cpu, this)?;
    flush_ios(cpu, ios)?;
    Some(this)
}

// istream.

/// ?read@istream@@QAEAAV1@PADH@Z(buffer, count): `count` bytes, or the
/// end-of-file and fail bits when fewer came; `gcount` how many.
pub fn istream_read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let (buffer, count) = (args[0], (args[1] as i32).max(0) as u32);
    let ios = ios_of(cpu, this)?;
    if !cpu.bus.guest_probe(buffer, count as usize, true) {
        return None;
    }
    set(cpu, this, ISTREAM_GCOUNT, 0)?;
    if get(cpu, ios, IOS_STATE)? != 0 {
        fail(cpu, ios, FAILBIT)?;
        return Some(this);
    }
    let tie = get(cpu, ios, IOS_TIE)?;
    if tie != 0 {
        let tied = ios_of(cpu, tie)?;
        flush_ios(cpu, tied)?;
    }
    let sb = get(cpu, ios, IOS_BP)?;
    let data = sgetn(cpu, sb, count)?;
    put(cpu, buffer, &data)?;
    set(cpu, this, ISTREAM_GCOUNT, data.len() as u32)?;
    if (data.len() as u32) < count {
        fail(cpu, ios, EOFBIT | FAILBIT)?;
    }
    Some(this)
}

// The streams' constructors and members.

/// The length a strstreambuf on the program's array at `buffer` of
/// `size` bytes takes: `size`, the text's when it is 0, and as far as
/// memory goes when it is below 0.
fn array_length(cpu: &mut Cpu, buffer: u32, size: i32) -> Option<u32> {
    Some(match size {
        1.. => size as u32,
        0 => cstr(cpu, buffer)?.len() as u32,
        _ => u32::MAX - buffer,
    })
}

/// ??0ostrstream@@QAE@PADHH@Z(buffer, size, mode, whole): a stream that
/// writes into the program's array, from its start, or after the text
/// it holds with `ios::ate` or `ios::app`.
pub fn ostrstream_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let &[buffer, size, mode, whole] = args else {
        unreachable!()
    };
    let length = array_length(cpu, buffer, size as i32)?;
    let start = if mode & (ATE | APP) != 0 {
        buffer.wrapping_add((cstr(cpu, buffer)?.len() as u32).min(length))
    } else {
        buffer
    };
    let sb = new_buffer(cpu, Buf::Str)?;
    if sb != 0 {
        let end = buffer.wrapping_add(length);
        Areas {
            base: buffer,
            ebuf: end,
            pbase: buffer,
            pptr: start,
            epptr: end,
            eback: buffer,
            gptr: buffer,
            egptr: buffer,
        }
        .store(cpu, sb)?;
    }
    let ios = ostream_construct(cpu, this, whole, sb)?;
    own_buffer(cpu, ios, Stream::Ostrstream)?;
    Some(this)
}

/// ??0ostrstream@@QAE@XZ(whole): a stream that writes into an array of
/// its own, which grows.
pub fn ostrstream_new_dynamic(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let sb = new_buffer(cpu, Buf::Str)?;
    if sb != 0 {
        set(cpu, sb, SS_DYNAMIC, 1)?;
    }
    let ios = ostream_construct(cpu, this, args[0], sb)?;
    own_buffer(cpu, ios, Stream::Ostrstream)?;
    Some(this)
}

/// A file stream of class `stream` at `this` on a new filebuf, the file
/// `name` opened as `mode` says: the fail bit set if it isn't.
fn file_stream_new(cpu: &mut Cpu, stream: Stream, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let &[name, mode, _prot, whole] = args else {
        unreachable!()
    };
    let sb = new_buffer(cpu, Buf::File)?;
    if sb != 0 {
        set(cpu, sb, FB_FD, EOF)?;
    }
    let (ios, mode) = match stream {
        Stream::Ifstream => (istream_construct(cpu, this, whole, sb)?, mode | IN),
        Stream::Ofstream => (ostream_construct(cpu, this, whole, sb)?, mode | OUT),
        _ => (iostream_construct(cpu, this, whole, sb)?, mode),
    };
    own_buffer(cpu, ios, stream)?;
    if sb != 0 && !file_open(cpu, sb, name, mode)? {
        fail(cpu, ios, FAILBIT)?;
    }
    Some(this)
}

/// ??0ifstream@@QAE@PBDHH@Z(name, mode, prot, whole): read the file.
pub fn ifstream_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    file_stream_new(cpu, Stream::Ifstream, args)
}

/// ??0ofstream@@QAE@PBDHH@Z(name, mode, prot, whole): write the file.
pub fn ofstream_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    file_stream_new(cpu, Stream::Ofstream, args)
}

/// ??0fstream@@QAE@PBDHH@Z(name, mode, prot, whole): the file opened as
/// `mode` says alone.
pub fn fstream_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    file_stream_new(cpu, Stream::Fstream, args)
}

/// ?close@ifstream@@QAEXXZ and the others': the file closed; the state
/// cleared, or the fail bit alone if there was none open.
pub fn file_stream_close(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let ios = ios_of(cpu, this)?;
    let sb = get(cpu, ios, IOS_BP)?;
    let closed = kind(cpu, sb)? == Some(Buf::File) && file_close(cpu, sb)?;
    set(cpu, ios, IOS_STATE, if closed { 0 } else { FAILBIT })?;
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_print_as_the_flags_say() {
        let s = |(p, d): (Vec<u8>, Vec<u8>)| String::from_utf8([p, d].concat()).unwrap();
        assert_eq!(s(integer(0, -42, 32)), "-42");
        assert_eq!(s(integer(SHOWPOS, 42, 32)), "+42");
        assert_eq!(s(integer(SHOWPOS, 0, 32)), "0");
        assert_eq!(s(integer(HEX, 255, 32)), "ff");
        assert_eq!(s(integer(HEX | SHOWBASE | UPPERCASE, 255, 32)), "0XFF");
        assert_eq!(s(integer(HEX, -1, 32)), "ffffffff");
        assert_eq!(s(integer(HEX, -1, 16)), "ffff");
        assert_eq!(s(integer(OCT | SHOWBASE, 8, 32)), "010");
        // Hexadecimal wins over octal, as the flags are tested.
        assert_eq!(s(integer(HEX | OCT, 8, 32)), "8");
    }

    #[test]
    fn the_classes_functions_are_told_from_msvcrts_own() {
        assert!(is_iostream("??0ostrstream@@QAE@PADHH@Z"));
        assert!(is_iostream("?hex@@YAAAVios@@AAV1@@Z"));
        assert!(is_iostream("?endl@@YAAAVostream@@AAV1@@Z"));
        assert!(is_iostream("??0stdiobuf@@QAE@PAU_iobuf@@@Z"));
        assert!(is_iostream("?read@istream@@QAEAAV1@PADH@Z"));
        assert!(is_iostream("??_Eios@@UAEPAXI@Z"));
        assert!(is_iostream("??6ostream@@QAEAAV0@E@Z"));
        assert!(is_iostream("??1fstream@@UAE@XZ"));
        assert!(!is_iostream("??2@YAPAXI@Z"));
        assert!(!is_iostream("??_U@YAPAXI@Z"));
        assert!(!is_iostream("??1type_info@@UAE@XZ"));
        assert!(!is_iostream("??0exception@@QAE@XZ"));
        assert!(!is_iostream("malloc"));
        for api in super::super::apis::APIS.iter().filter(|a| a.ordinal != 0) {
            let ours = api.ordinal >= FIRST_ORDINAL && !super::super::is_crtdlls(api.name);
            assert_eq!(is_iostream(api.name), ours, "{}", api.name);
        }
    }
}
