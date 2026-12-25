//! A film whose codec a program's setup installed (`vfw::driver`), as
//! AVIVideo plays it. The codec is a DLL that runs as the program's
//! code, so its frames come from calls: opening the device calls
//! MSVFW32's FilmOpen (`vfw::driver::film_open`), and the process's
//! multimedia thread, which draws a play's frames, makes the codec's
//! calls between two looks at the devices (`video::poll`). The device
//! says which frame it needs, and draws it once it is there. A play
//! that the codec can't keep up with shows every frame it decodes,
//! late, and ends in time.
//!
//! The formats, a frame's bytes and the picture are in one block of the
//! program's memory, which the thread frees after the codec closed.

use super::media::{Kind, Media};
use super::{avi, device};
use crate::cpu::Cpu;
use crate::win32::winmm::callback;

/// The block: the picture's format, a BITMAPINFOHEADER with up to 256
/// colours; the ICDECOMPRESS; the film's format; then the frame's bytes
/// (`data_at`) and the picture.
const OUTPUT: u32 = 0;
const REQUEST: u32 = 0x430;
const INPUT: u32 = 0x450;
const FORMAT: usize = 40 + 4 * 256;

const ICM_DECOMPRESS: u32 = 0x400D;
const ICM_DECOMPRESS_END: u32 = 0x400E;
const ICDECOMPRESS_NOTKEYFRAME: u32 = 0x0800_0000;
const ICDECOMPRESS_SIZE: u32 = 24;

/// GMEM_FIXED | GMEM_ZEROINIT.
const GPTR: u32 = 0x40;

/// A film's codec: its HIC, the block, where the block has the picture,
/// the frame the picture is, the frame the thread decodes now, and the
/// one the device waits for while it doesn't play. `began` is when the
/// frame being decoded was asked for, and `rest` when the next one can be,
/// in the devices' microseconds.
#[derive(Clone, Debug, Default)]
pub struct Film {
    pub hic: u32,
    pub block: u32,
    pub picture: u32,
    pub at: Option<u32>,
    pub decoding: Option<u32>,
    pub wanted: Option<u32>,
    pub began: u64,
    pub rest: u64,
}

crate::state_fields!(Film {
    hic,
    block,
    picture,
    at,
    decoding,
    wanted,
    began,
    rest
});

/// The W32 section's version that saves a device's film. An older
/// state's devices play built-in codecs' films only.
pub const SAVED: u16 = 244;

/// Where the block has the frame's bytes: after the film's format, whole
/// as the file has it. A codec can keep data of its own there, which
/// makes it longer than a header with its colours.
fn data_at(video: &avi::Video) -> u32 {
    let format = video.format_bytes().len().max(FORMAT);
    INPUT + (format as u32).next_multiple_of(16)
}

/// Opens the codec of the film `m`, of the device being opened. None
/// while the command's calls are made (`video::made`), and Some(None)
/// when no codec takes the film.
pub(super) fn open(cpu: &mut Cpu, m: &Media) -> Option<Option<Film>> {
    let Kind::Avi(video) = &m.video else {
        return Some(None);
    };
    let picture = data_at(video) + video.largest_frame().next_multiple_of(16);
    let size = picture + m.width.next_multiple_of(4) * m.height * 4;
    let kernel = |cpu: &Cpu, name| crate::win32::kernel32::address_of(cpu, name);
    let alloc = kernel(cpu, "GlobalAlloc");
    let block = super::video::made_at(cpu, alloc, &[GPTR, size], &[])?;
    if block == 0 {
        return Some(None);
    }
    crate::win32::loader::map_builtin_named(cpu, "MSVFW32.DLL");
    let args = [video.handler(), block + INPUT, block + OUTPUT];
    let open = crate::win32::vfw::msvfw32::address_of(cpu, "FilmOpen");
    // The command runs again after each of its calls. Without a codec the
    // block is freed by then, and may be the program's.
    if !super::video::was_made(cpu, open, &args) {
        let format = video.format_bytes();
        cpu.bus.guest_write_bytes(block + INPUT, &format);
    }
    let hic = super::video::made_at(cpu, open, &args, &[])?;
    if hic == 0 {
        let free = kernel(cpu, "GlobalFree");
        super::video::made_at(cpu, free, &[block], &[])?;
        return Some(None);
    }
    Some(Some(Film {
        hic,
        block,
        picture: block + picture,
        ..Film::default()
    }))
}

/// The calls that close a film's codec and free its block, each a
/// function and its arguments.
fn closing(cpu: &Cpu, film: &Film) -> [(u32, Vec<u32>); 3] {
    use crate::win32::vfw::msvfw32::address_of;
    let send = address_of(cpu, "ICSendMessage");
    let shut = address_of(cpu, "ICClose");
    let free = crate::win32::kernel32::address_of(cpu, "GlobalFree");
    [
        (send, vec![film.hic, ICM_DECOMPRESS_END, 0, 0]),
        (shut, vec![film.hic]),
        (free, vec![film.block]),
    ]
}

/// Closes the codec of a device that closes, and frees its block, once
/// the calls queued before are made. Those of a process that ended go
/// unmade.
pub(super) fn close(cpu: &mut Cpu, pid: u32, film: &Film) {
    for (address, args) in closing(cpu, film) {
        callback::queue_call(cpu, pid, address, args);
    }
}

/// Closes the codec of a film whose device doesn't open after all, and
/// frees its block. None while the command's calls are made
/// (`video::made`).
pub(super) fn give_up(cpu: &mut Cpu, film: &Film) -> Option<()> {
    for (address, args) in closing(cpu, film) {
        super::video::made_at(cpu, address, &args, &[])?;
    }
    Some(())
}

/// On the multimedia thread: the call it made for the device `i` is done.
pub(super) fn decoded(cpu: &mut Cpu, i: usize, now: u64) {
    if let Some(film) = device(cpu, i).video.film.as_mut()
        && let Some(done) = film.decoding.take()
    {
        film.at = Some(done);
        film.rest = now + now.saturating_sub(film.began);
    }
}

/// On the multimedia thread, after `decoded`: the call for the next frame
/// on the way to `target` is queued. True once the picture is `target`.
///
/// The thread is time critical, so nothing else of the program runs while
/// its codec does. A codec that takes longer for a frame than the film
/// shows it would keep the program from its input until the film ends, so
/// the thread rests after each frame of a play for as long as the frame
/// took. This is rust-dos's own choice.
pub(super) fn decode(cpu: &mut Cpu, i: usize, m: &Media, target: u32, now: u64) -> bool {
    let playing = device(cpu, i).video.started.is_some();
    let Kind::Avi(video) = &m.video else {
        return false;
    };
    let pid = device(cpu, i).pid;
    let Some(film) = device(cpu, i).video.film.as_mut() else {
        return false;
    };
    let (hic, block, picture) = (film.hic, film.block, film.picture);
    let bytes = block + data_at(video);
    while film.at != Some(target) {
        let n = video.next_frame(film.at, target);
        let (data, key) = video.frame(n);
        if data.is_empty() {
            // It repeats the frame before, so the codec isn't asked, which
            // no probe has checked.
            film.at = Some(n);
            continue;
        }
        if playing && now < film.rest {
            return false;
        }
        film.decoding = Some(n);
        film.began = now;
        let flags = if key { 0 } else { ICDECOMPRESS_NOTKEYFRAME };
        let request = [flags, block + INPUT, bytes, block + OUTPUT, picture, 0];
        let len = data.len() as u32;
        cpu.bus.guest_write_bytes(bytes, data);
        cpu.bus.guest_write_32(block + INPUT + 20, len);
        for (k, value) in request.into_iter().enumerate() {
            let at = block + REQUEST + 4 * k as u32;
            cpu.bus.guest_write_32(at, value);
        }
        let send = crate::win32::vfw::msvfw32::address_of(cpu, "ICSendMessage");
        let args = [hic, ICM_DECOMPRESS, block + REQUEST, ICDECOMPRESS_SIZE];
        callback::queue_call(cpu, pid, send, args);
        return false;
    }
    true
}

/// The picture of the film as rows of 24-bit pixels from the top.
pub(super) fn rows(cpu: &mut Cpu, film: &Film, m: &Media) -> Option<Vec<u8>> {
    let mut output = vec![0; FORMAT];
    cpu.bus.guest_read_bytes(film.block + OUTPUT, &mut output);
    avi::picture_of(&output, (m.width, m.height), &mut |len| {
        let mut bits = vec![0; len];
        cpu.bus.guest_read_bytes(film.picture, &mut bits);
        bits
    })
}
