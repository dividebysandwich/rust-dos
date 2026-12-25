//! The video codecs a program's setup installs: the DLLs that
//! SYSTEM.INI's `[drivers32]` names as `VIDC.<FourCC>=<file>`, behind
//! MSVFW32's ICOpen, ICLocate, ICSendMessage, ICDecompress, ICGetInfo
//! and ICClose. Mayday: Conflict Earth's setup installs one,
//! pvez32.drv, and the game's campaign waits for ICLocate to find it;
//! Worms 2 installs another, kmvidc32.dll (#3444).
//!
//! Such a codec is a DLL with a DriverProc, which runs as the program's
//! code, so a function that reaches one is a task (task.rs). What each
//! function sends the DriverProc is what Windows 98 SE's MSVFW32 sent a
//! codec that logs its messages (`fixtures/probe-vfw-installed-codec`).
//! ICOpen opens the driver through WINMM's OpenDriver, with no
//! parameter. It then calls the DriverProc itself: a second DRV_OPEN,
//! whose ICOPEN says which codec is wanted for what, gives the id that
//! every later message goes to.
//!
//! The codecs built in (codec.rs) come first, and answer without a
//! task: a FourCC that one of them has never loads a DLL. An installed
//! codec's handle is over the built-in ones' (`FIRST`), which tells the
//! two apart.

use super::msvfw32::{self, ICERR_BADHANDLE, ICERR_OK, ICINFO, ICTYPE_VIDEO};
use crate::cpu::Cpu;
use crate::win32::kernel32::virtual_memory::allows;
use crate::win32::msacm32::drivers::put_wide;
use crate::win32::task::{self, Next, Task};
use crate::win32::winmm;

/// An installed codec a process opened: its FourCC in lower case, as
/// SYSTEM.INI's list has it, WINMM's handle of its driver, and the id
/// its second DRV_OPEN returned.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub fourcc: u32,
    pub hdrvr: u32,
    pub id: u32,
}

crate::state_fields!(Installed { fourcc, hdrvr, id });

/// The W32 section's version that saves the installed codecs a process
/// has open (`State::installed`). An older state has none.
pub const INSTALLED_SAVED: u16 = 244;

/// The handle of the first installed codec. A handle fits 16 bits, as
/// the built-in codecs' do.
const FIRST: u32 = 0x4001;

/// The messages: DRV_OPEN and DRV_CLOSE, which MSVFW32 sends itself,
/// and those of the functions here.
const DRV_OPEN: u32 = 3;
const DRV_CLOSE: u32 = 4;
const ICM_COMPRESS_QUERY: u32 = 0x4006;
const ICM_DECOMPRESS_GET_FORMAT: u32 = 0x400A;
const ICM_DECOMPRESS_BEGIN: u32 = 0x400C;
const ICM_DECOMPRESS_END: u32 = 0x400E;
const ICM_DRAW_QUERY: u32 = 0x401F;
/// ICOpen's mode of a codec that draws its frames itself.
const ICMODE_DRAW: u32 = 8;

/// The variables of the tasks: the operation, then its own.
const V_OP: usize = 0;
const OP_OPEN: u32 = 0;
const OP_CLOSE: u32 = 1;
const OP_SEND: u32 = 2;
const OP_LOCATE: u32 = 3;
const OP_FILM: u32 = 4;

/// Where the scratch space of an ICOpen has its driver's name, the
/// section's and its ICOPEN (36 bytes).
const S_NAME: u32 = 0;
const S_SECTION: u32 = 0x20;
const S_ICOPEN: u32 = 0x40;
const ICOPEN: u32 = 36;
const SCRATCH_OPEN: u32 = S_ICOPEN + ICOPEN;
/// ICDECOMPRESS's size: dwFlags, lpbiInput, lpInput, lpbiOutput,
/// lpOutput and ckid.
const ICDECOMPRESS: u32 = 24;

fn list(cpu: &mut Cpu) -> &mut Vec<Option<Installed>> {
    &mut crate::win32::process(cpu).vfw.installed
}

/// The installed codec open as `hic`.
fn open_as(cpu: &mut Cpu, hic: u32) -> Option<Installed> {
    let slot = hic.checked_sub(FIRST)? as usize;
    list(cpu).get(slot)?.clone()
}

/// The step after a call of the DriverProc of `codec` with `message`.
fn send(cpu: &mut Cpu, codec: &Installed, message: u32, p1: u32, p2: u32, step: u16) -> Next {
    match winmm::driver::proc_of(cpu, codec.hdrvr) {
        Some(proc) => Next::call(proc, &[codec.id, codec.hdrvr, message, p1, p2], step),
        None => Next::Done(ICERR_BADHANDLE),
    }
}

/// The step after a call of WINMM's function `name`.
fn winmm(cpu: &mut Cpu, name: &str, args: &[u32], step: u16) -> Next {
    if crate::win32::loader::map_builtin_named(cpu, "WINMM.DLL").is_none() {
        return Next::Done(0);
    }
    Next::call(winmm::address_of(cpu, name), args, step)
}

/// Start the task of the operation in `vars`.
fn start(cpu: &mut Cpu, vars: Vec<u32>, scratch: u32) -> Option<u32> {
    task::start(cpu, task::VFW, vars, scratch)
}

/// The step of the tasks here.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(V_OP) {
        OP_OPEN => open_step(cpu, t, value),
        OP_CLOSE => close_step(cpu, t),
        OP_SEND => send_step(cpu, t, value),
        OP_LOCATE => locate_step(cpu, t, value),
        _ => film_step(cpu, t, value),
    }
}

/// ICOpen(fccType, fccHandler, wMode): a handle to the codec built in
/// (`msvfw32::ic_open`) or else to the one SYSTEM.INI names, whatever
/// the mode, or 0. 0 comes at once when no line names it, and when the
/// DLL isn't there, has no DriverProc, or refuses DRV_LOAD or either
/// DRV_OPEN. As on Windows 98 SE, a driver that refuses DRV_ENABLE opens
/// all the same.
pub fn ic_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[kind, handler, mode] = args else {
        unreachable!()
    };
    if !msvfw32::video(kind) || msvfw32::installed(handler).is_some() {
        return msvfw32::ic_open(cpu, args);
    }
    let fourcc = lower(handler);
    if !codecs(cpu).contains(&fourcc) {
        return Some(0);
    }
    start(cpu, vec![OP_OPEN, fourcc, mode], SCRATCH_OPEN)
}

fn lower(fourcc: u32) -> u32 {
    u32::from_le_bytes(fourcc.to_le_bytes().map(|b| b.to_ascii_lowercase()))
}

/// The FourCCs of the installed codecs, in lower case.
fn codecs(cpu: &mut Cpu) -> Vec<u32> {
    let codecs = msvfw32::ini_codecs(cpu);
    codecs.iter().map(|&(f, _)| u32::from_le_bytes(f)).collect()
}

fn open_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    const V_FOURCC: usize = 1;
    const V_MODE: usize = 2;
    const V_HDRVR: usize = 3;
    let s = t.scratch;
    let fourcc = t.var(V_FOURCC);
    match t.step {
        0 => {
            let name = crate::dosstr::from_bytes(&fourcc.to_le_bytes());
            put_wide(cpu, s + S_NAME, &format!("vidc.{name}"), 16);
            put_wide(cpu, s + S_SECTION, "drivers32", 16);
            winmm(cpu, "OpenDriver", &[s + S_NAME, s + S_SECTION, 0], 1)
        }
        1 if value == 0 => Next::Done(0),
        1 => {
            t.set(V_HDRVR, value);
            // The ICM version is the one ICINFO has. Windows 98 SE leaves
            // what the stack had there.
            let version = msvfw32::ICVERSION;
            let mode = t.var(V_MODE);
            let fields = [ICOPEN, ICTYPE_VIDEO, fourcc, version, mode, 0, 0, 0, 0];
            for (i, field) in fields.into_iter().enumerate() {
                cpu.bus.guest_write_32(s + S_ICOPEN + 4 * i as u32, field);
            }
            let codec = Installed {
                fourcc,
                hdrvr: value,
                id: 0,
            };
            send(cpu, &codec, DRV_OPEN, 0, s + S_ICOPEN, 2)
        }
        2 if value == 0 => {
            let hdrvr = t.var(V_HDRVR);
            winmm(cpu, "CloseDriver", &[hdrvr, 0, 0], 3)
        }
        2 => {
            let codec = Installed {
                fourcc,
                hdrvr: t.var(V_HDRVR),
                id: value,
            };
            let codecs = list(cpu);
            let slot = super::free_slot(codecs);
            codecs[slot] = Some(codec);
            Next::Done(FIRST + slot as u32)
        }
        _ => Next::Done(0),
    }
}

/// ICClose(hic): DRV_CLOSE to the codec, then CloseDriver.
pub fn ic_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hic = args[0];
    let Some(codec) = open_as(cpu, hic) else {
        return Some(msvfw32::ic_close_handle(cpu, hic));
    };
    list(cpu)[(hic - FIRST) as usize] = None;
    start(cpu, vec![OP_CLOSE, codec.id, codec.hdrvr], 0)
}

fn close_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let (id, hdrvr) = (t.var(1), t.var(2));
    match t.step {
        0 => {
            let codec = Installed {
                fourcc: 0,
                hdrvr,
                id,
            };
            send(cpu, &codec, DRV_CLOSE, 0, 0, 1)
        }
        1 => winmm(cpu, "CloseDriver", &[hdrvr, 0, 0], 2),
        _ => Next::Done(ICERR_OK),
    }
}

/// ICSendMessage(hic, msg, dw1, dw2): what the codec's DriverProc
/// returns.
pub fn ic_send_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hic, msg, dw1, dw2] = args else {
        unreachable!()
    };
    if open_as(cpu, hic).is_none() {
        return msvfw32::ic_send_message(cpu, args);
    }
    start(cpu, vec![OP_SEND, hic, msg, dw1, dw2], 0)
}

/// ICDecompress(hic, dwFlags, lpbiFormat, lpData, lpbi, lpBits):
/// ICM_DECOMPRESS to the codec, with an ICDECOMPRESS whose ckid is 0.
pub fn ic_decompress(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hic = args[0];
    if open_as(cpu, hic).is_none() {
        return msvfw32::ic_decompress(cpu, args);
    }
    let mut vars = vec![OP_SEND, hic, msvfw32::ICM_DECOMPRESS, 0, ICDECOMPRESS];
    vars.extend_from_slice(&args[1..]);
    start(cpu, vars, ICDECOMPRESS)
}

/// ICGetInfo(hic, lpicinfo, cb): ICM_GETINFO to the codec, with the
/// ICINFO's dwSize and szDriver, the path of the codec's file, filled in
/// before, whatever `cb` is.
pub fn ic_get_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hic, info, size] = args else {
        unreachable!()
    };
    let Some(codec) = open_as(cpu, hic) else {
        return msvfw32::ic_get_info(cpu, args);
    };
    if info == 0 {
        // Windows 98 SE's writes to the address 0, a page fault.
        return Some(msvfw32::MMSYSERR_INVALPARAM);
    }
    if allows(cpu, info, ICINFO, true) {
        cpu.bus.guest_write_32(info, ICINFO);
        let path = winmm::driver::module_of(cpu, codec.hdrvr)
            .and_then(|base| crate::win32::kernel32::module::path_of(cpu, base))
            .unwrap_or_default();
        put_wide(cpu, info + ICINFO - 2 * 128, &path, 128);
    }
    start(cpu, vec![OP_SEND, hic, msvfw32::ICM_GETINFO, info, size], 0)
}

fn send_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step != 0 {
        return Next::Done(value);
    }
    let Some(codec) = open_as(cpu, t.var(1)) else {
        return Next::Done(ICERR_BADHANDLE);
    };
    let (msg, mut p1, p2) = (t.var(2), t.var(3), t.var(4));
    if t.scratch != 0 {
        p1 = t.scratch;
        for i in 0..5 {
            let field = t.var(5 + i as usize);
            cpu.bus.guest_write_32(p1 + 4 * i, field);
        }
    }
    send(cpu, &codec, msg, p1, p2, 1)
}

/// ICLocate(fccType, fccHandler, lpbiIn, lpbiOut, wFlags): a handle to
/// the first codec that says it can do what `wFlags` asks with the
/// formats, or 0. As in Windows, the codec `fccHandler` is asked first,
/// then the one of `lpbiIn`'s biCompression, then every codec in turn;
/// one of those can be asked again. The codecs built in come before the
/// installed ones in that turn, and answer for themselves
/// (`msvfw32::locate`). An installed codec is opened, asked and, when it
/// refuses, closed.
pub fn ic_locate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[kind, handler, input, output, mode] = args else {
        unreachable!()
    };
    if !msvfw32::video(kind) || query(mode).is_none() || codecs(cpu).is_empty() {
        return msvfw32::ic_locate(cpu, args);
    }
    start(cpu, vec![OP_LOCATE, handler, input, output, mode], 0)
}

/// The message that asks a codec whether it can do what ICLocate's mode
/// `mode` is for: None for ICMODE_QUERY, which finds no codec.
fn query(mode: u32) -> Option<u32> {
    match mode {
        msvfw32::ICMODE_DECOMPRESS | msvfw32::ICMODE_FASTDECOMPRESS => {
            Some(msvfw32::ICM_DECOMPRESS_QUERY)
        }
        msvfw32::ICMODE_COMPRESS | msvfw32::ICMODE_FASTCOMPRESS => Some(ICM_COMPRESS_QUERY),
        ICMODE_DRAW => Some(ICM_DRAW_QUERY),
        _ => None,
    }
}

fn locate_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    /// How many codecs were asked, and the handle of the one asked now.
    const V_NEXT: usize = 5;
    const V_HIC: usize = 6;
    let (handler, input, output, mode) = (t.var(1), t.var(2), t.var(3), t.var(4));
    match t.step {
        1 if value != 0 => {
            t.set(V_HIC, value);
            let msg = query(mode).unwrap_or_default();
            let args = [value, msg, input, output];
            return Next::call(msvfw32::address_of(cpu, "ICSendMessage"), &args, 2);
        }
        2 if value == ICERR_OK => return Next::Done(t.var(V_HIC)),
        2 => {
            let hic = t.var(V_HIC);
            return Next::call(msvfw32::address_of(cpu, "ICClose"), &[hic], 3);
        }
        _ => {}
    }
    // The next codec: the two named, those built in, the installed ones.
    let named = [handler, msvfw32::compression_at(cpu, input)];
    let installed = codecs(cpu);
    loop {
        let n = t.var(V_NEXT) as usize;
        t.set(V_NEXT, n as u32 + 1);
        let fourcc = match n {
            0 | 1 => named[n],
            2 => 0,
            _ => match installed.get(n - 3) {
                Some(&fourcc) => fourcc,
                None => return Next::Done(0),
            },
        };
        let built_in = match n {
            2 => msvfw32::locate_any(cpu, input, output, mode),
            _ => msvfw32::locate(cpu, fourcc, input, output, mode),
        };
        if let Some(hic) = built_in {
            return Next::Done(hic);
        }
        if installed.contains(&lower(fourcc)) {
            let args = [ICTYPE_VIDEO, fourcc, mode];
            return Next::call(msvfw32::address_of(cpu, "ICOpen"), &args, 1);
        }
    }
}

/// The depths a film's picture is asked for in, after one another.
const DEPTHS: [u16; 4] = [24, 32, 16, 8];

/// FilmOpen(fccHandler, lpbiIn, lpbiOut), a function of this module's
/// own: a handle to the codec that decompresses a film of the format
/// `lpbiIn`, ready for ICM_DECOMPRESS, with the format it gives the
/// pictures in at `lpbiOut`, which has room for a BITMAPINFOHEADER and
/// 256 colours; or 0. As MCIAVI does on Windows 98 SE
/// (`fixtures/probe-vfw-installed-codec`), it asks the codecs in
/// ICMODE_FASTDECOMPRESS and, when all refuse, in ICMODE_DECOMPRESS, and
/// asks the one it finds for its own choice of format first. MCIAVI then,
/// on the probe's screen, asks for 8, 16, 24 and 32 bits in the window's size, and in the film's
/// when the codec refuses those. Here the pictures are drawn from 24
/// bits, so that is asked for first, and 8 bits, in the codec's colours
/// (ICM_DECOMPRESS_GET_PALETTE), last. The size is always the film's,
/// with the rows from the bottom, which is what the caller has room for.
pub fn film_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![OP_FILM];
    vars.extend_from_slice(args);
    start(cpu, vars, 0)
}

fn film_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    /// The codec, and how many of `DEPTHS` were asked for.
    const V_HIC: usize = 4;
    const V_NEXT: usize = 5;
    let (handler, input, output, hic) = (t.var(1), t.var(2), t.var(3), t.var(V_HIC));
    let send = msvfw32::address_of(cpu, "ICSendMessage");
    let locate = msvfw32::address_of(cpu, "ICLocate");
    match t.step {
        0 => {
            let mode = msvfw32::ICMODE_FASTDECOMPRESS;
            let args = [ICTYPE_VIDEO, handler, input, 0, mode];
            return Next::call(locate, &args, 1);
        }
        1 if value == 0 => {
            let mode = msvfw32::ICMODE_DECOMPRESS;
            let args = [ICTYPE_VIDEO, handler, input, 0, mode];
            return Next::call(locate, &args, 7);
        }
        7 if value == 0 => return Next::Done(0),
        1 | 7 => {
            t.set(V_HIC, value);
            // A codec that gives no format is asked for the film's size.
            let mut header = [0; 40];
            cpu.bus.guest_read_bytes(input, &mut header);
            header[..4].copy_from_slice(&40u32.to_le_bytes());
            header[32..40].fill(0);
            cpu.bus.guest_write_bytes(output, &header);
            let args = [value, ICM_DECOMPRESS_GET_FORMAT, input, output];
            return Next::call(send, &args, 2);
        }
        // The last depth, 8 bits: the codec can leave the colours out of
        // its own format. One that doesn't know the message has them there.
        3 if value == ICERR_OK && t.var(V_NEXT) as usize == DEPTHS.len() => {
            let args = [hic, msvfw32::ICM_DECOMPRESS_GET_PALETTE, input, output];
            return Next::call(send, &args, 8);
        }
        3 | 8 if value == ICERR_OK || t.step == 8 => {
            let args = [hic, ICM_DECOMPRESS_BEGIN, input, output];
            return Next::call(send, &args, 4);
        }
        4 if value == ICERR_OK => return Next::Done(hic),
        4 => return Next::call(send, &[hic, ICM_DECOMPRESS_END, 0, 0], 5),
        6 => return Next::Done(0),
        _ => {}
    }
    let n = t.var(V_NEXT);
    let depth = DEPTHS.get(n as usize).filter(|_| t.step != 5);
    let Some(&depth) = depth else {
        return Next::call(msvfw32::address_of(cpu, "ICClose"), &[hic], 6);
    };
    t.set(V_NEXT, n + 1);
    let side = |cpu: &mut Cpu, at| (cpu.bus.guest_read_32(input + at) as i32).unsigned_abs();
    let (width, height) = (side(cpu, 4), side(cpu, 8));
    let size = super::codec::dib_size(depth, width, height).unwrap_or(0);
    cpu.bus.guest_write_32(output + 4, width);
    cpu.bus.guest_write_32(output + 8, height);
    cpu.bus.guest_write_16(output + 14, depth);
    cpu.bus.guest_write_32(output + 16, 0);
    cpu.bus.guest_write_32(output + 20, size);
    Next::call(send, &[hic, msvfw32::ICM_DECOMPRESS_QUERY, input, output], 3)
}
