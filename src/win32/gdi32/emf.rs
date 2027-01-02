//! Enhanced metafiles: a handle for one's bytes (SetEnhMetaFileBits) or
//! for a file of them (GetEnhMetaFileA), and PlayEnhMetaFile drawing its
//! records into a DC, scaled so that its frame fills a rectangle.
//! Skipper & Skito: 1,2,3 prints its worksheets this way, and its
//! screensaver draws its figures (#4241).
//!
//! What Windows 98 SE does is in fixtures/probe-enh-metafile. Playback
//! starts from a new DC's attributes, whatever the program set, and puts
//! the program's back at the end. A record that fails makes
//! PlayEnhMetaFile return FALSE with ERROR_INVALID_PARAMETER, and the
//! records after it are played all the same.

use super::dc::{self, Playback};
use super::{Brush, Kind, Rect, Region, add, bitmap, draw, font, gdi, palette, rgn};
use super::{ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error};
use crate::cpu::Cpu;

const ERROR_INVALID_DATA: u32 = 13;
const ERROR_BAD_PATHNAME: u32 = 161;
const ERROR_EXCEPTION_IN_SERVICE: u32 = 1064;

/// The header's bytes that every enhanced metafile has, and all that
/// GetEnhMetaFileHeader gives on Windows 98 SE.
const HEADER: usize = 88;
/// The header's type and signature (" EMF").
const EMR_HEADER: u32 = 1;
const SIGNATURE: u32 = 0x464D_4520;
/// How many bytes past a file's end GetEnhMetaFileA's metafile may go.
const PAST_THE_END: usize = 16 << 20;

/// The doubleword at `at` of `data`.
fn dword(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The rectangle at `at` of `data`.
fn rect(data: &[u8], at: usize) -> Option<Rect> {
    let v = |i: usize| Some(dword(data, at + 4 * i)? as i32);
    Some(Rect::new(v(0)?, v(1)?, v(2)?, v(3)?))
}

/// The bytes of the enhanced metafile `handle`.
fn metafile(cpu: &mut Cpu, handle: u32) -> Option<Vec<u8>> {
    match &gdi(cpu).get(handle)?.kind {
        Kind::EnhMetaFile { data, .. } => Some(data.clone()),
        _ => None,
    }
}

/// The palette in the end record of the enhanced metafile `handle`, by
/// its entries' bytes; None for another handle.
pub fn palette_entries(cpu: &mut Cpu, handle: u32) -> Option<Vec<[u8; 4]>> {
    const END: u32 = 14;
    let data = metafile(cpu, handle)?;
    let mut at = 0;
    while let (Some(kind), Some(size)) = (dword(&data, at), dword(&data, at + 4)) {
        if kind == END || size < 8 {
            break;
        }
        at = at.saturating_add(size as usize);
    }
    let count = dword(&data, at + 8).unwrap_or(0) as usize;
    let first = at + dword(&data, at + 12).unwrap_or(0) as usize;
    let end = first.saturating_add(count.saturating_mul(4));
    let bytes = data.get(first..end).unwrap_or(&[]);
    Some(bytes.as_chunks::<4>().0.to_vec())
}

/// The frame of the enhanced metafile `handle`, in hundredths of a
/// millimeter.
pub fn frame(cpu: &mut Cpu, handle: u32) -> Option<Rect> {
    rect(&metafile(cpu, handle)?, 24)
}

/// SetEnhMetaFileBits(size, data): a handle for a copy of the metafile
/// at `data`. Windows 98 SE checks only that `size` holds as many bytes
/// as the header says.
pub fn set_enh_meta_file_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[size, at] = args else { unreachable!() };
    // Too few bytes for a header fail with error 87. Windows 98 SE gave
    // that for none; for 50 it gave 87 in some runs of the probe and no
    // error in others (fixtures/probe-enh-metafile, "set 50 bytes").
    if (size as usize) < HEADER {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    // The bytes have to be there before a buffer of their size is made.
    if !cpu.bus.guest_probe(at, size as usize, false) {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(at, &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let bytes = dword(&data, 48).unwrap_or(0) as usize;
    if bytes > data.len() || bytes < HEADER {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    data.truncate(bytes);
    Some(add(
        cpu,
        Kind::EnhMetaFile {
            data,
            file: String::new(),
        },
    ))
}

/// GetEnhMetaFileA(name): a handle for the metafile in the file `name`.
/// The file has to start with a header of the right type and signature.
/// Until the handle is deleted it can't be written, deleted or renamed
/// (`files`).
pub fn get_enh_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::kernel32::{self, files};
    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const OPEN_EXISTING: u32 = 3;
    if args[0] == 0 {
        return Some(0);
    }
    let name = crate::win32::user32::string_at(cpu, args[0])?;
    if name.is_empty() {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(0);
    }
    // Opened as Windows opens it, so that one another program writes
    // fails.
    let opened = kernel32::open_handle(cpu, &name, GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING);
    // A file whose first bytes aren't a metafile's header is read no
    // further.
    let header = |d: &[u8]| {
        d.len() < HEADER || (dword(d, 0) == Some(EMR_HEADER) && dword(d, 40) == Some(SIGNATURE))
    };
    let read = opened.and_then(|handle| {
        let data = files::read_while(cpu, &name, header);
        files::close(cpu, handle);
        data
    });
    let mut data = match read {
        Ok(data) => data,
        Err(code) => {
            set_error(cpu, code);
            return Some(0);
        }
    };
    let bytes = dword(&data, 48).unwrap_or(0) as usize;
    // GetEnhMetaFileBits gives the nBytes of its header (`nbytes`), with
    // zeros after a shorter file's bytes: Windows 98 SE took 80 and 5,000
    // past the end (fixtures/probe-enh-metafile, "file nBytes 80", "file
    // short by 5000"). How far past it goes wasn't probed further; the
    // emulator takes up to `PAST_THE_END`. A longer file keeps all its
    // bytes: GetEnhMetaFileHeader gives its 88 bytes and PlayEnhMetaFile
    // plays all its records ("header of nBytes 80").
    if data.len() < HEADER
        || dword(&data, 0) != Some(EMR_HEADER)
        || dword(&data, 40) != Some(SIGNATURE)
        || bytes == 0
        || bytes > data.len() + PAST_THE_END
    {
        return Some(0);
    }
    data.resize(bytes.max(data.len()), 0);
    let file = files::full_path(cpu, &name);
    Some(add(cpu, Kind::EnhMetaFile { data, file }))
}

/// The files GetEnhMetaFileA's handles have. Windows 98 SE keeps them
/// mapped, and treats them as a loaded program's (`loaded_module` in
/// kernel32/file.rs): opening one for writing is a sharing violation,
/// deleting it is denied.
pub fn files(state: &super::State) -> impl Iterator<Item = &String> {
    state
        .objects
        .iter()
        .flatten()
        .filter_map(|o| match &o.kind {
            Kind::EnhMetaFile { file, .. } if !file.is_empty() => Some(file),
            _ => None,
        })
}

/// The enhanced metafile `handle` goes to the system, as the clipboard
/// takes it: it stays when the program that made it ends.
pub fn give_to_system(cpu: &mut Cpu, handle: u32) {
    if let Some(o) = gdi(cpu).get_mut(handle)
        && matches!(o.kind, Kind::EnhMetaFile { .. })
    {
        o.pid = 0;
    }
}

/// Whether `handle` is an enhanced metafile the system owns
/// (`give_to_system`): a handle the program deleted itself may have
/// been given to another object since.
pub fn is_system_owned(cpu: &mut Cpu, handle: u32) -> bool {
    gdi(cpu)
        .get(handle)
        .is_some_and(|o| o.pid == 0 && matches!(o.kind, Kind::EnhMetaFile { .. }))
}

/// DeleteEnhMetaFile(metafile): anything else fails without an error.
pub fn delete_enh_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let enhanced = matches!(
        gdi(cpu).get(args[0]).map(|o| &o.kind),
        Some(Kind::EnhMetaFile { .. })
    );
    if enhanced {
        super::delete_object_now(cpu, args[0]);
    }
    Some(enhanced as u32)
}

/// GetEnhMetaFileHeader(metafile, size, buffer): the first 88 bytes of
/// the header, however large the buffer is; a smaller one gets nothing.
/// Without a buffer it gives the size, 88, when asked with a size of 0,
/// and 0 with a size of 100, with no error, as Windows 98 SE does five
/// times each in the probe's `repeats` ("header of size 0, no buffer"
/// and "header no buffer"). Its first case, of a header 100 bytes long,
/// gives 88 for a size of 100 in some boots and 0 in others.
pub fn get_enh_meta_file_header(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, size, buffer] = args else {
        unreachable!()
    };
    let Some(data) = metafile(cpu, handle) else {
        return Some(0);
    };
    if buffer == 0 && size == 0 {
        return Some(HEADER as u32);
    }
    if buffer == 0 || (size as usize) < HEADER {
        return Some(0);
    }
    cpu.bus.guest_write_bytes(buffer, &data[..HEADER]);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(HEADER as u32)
}

/// GetEnhMetaFileBits(metafile, size, buffer): the metafile's bytes, all
/// of them or none; without a buffer, how many there are.
pub fn get_enh_meta_file_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, size, buffer] = args else {
        unreachable!()
    };
    let Some(data) = metafile(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    let data = &data[..nbytes(&data)];
    if buffer != 0 {
        if (size as usize) < data.len() {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
        cpu.bus.guest_write_bytes(buffer, data);
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    Some(data.len() as u32)
}

/// How many of a metafile's bytes `data` are its own: its header's
/// nBytes, past which `get_enh_meta_file` keeps the rest of a file.
fn nbytes(data: &[u8]) -> usize {
    dword(data, 48).map_or(data.len(), |n| (n as usize).min(data.len()))
}

/// PlayEnhMetaFile(hdc, metafile, rect): draws the metafile so that its
/// frame fills the rectangle, in the DC's logical units. Without one it
/// fails, and so do its shapes where the program is making a path.
pub fn play_enh_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, handle, at] = args else {
        unreachable!()
    };
    let Some(data) = metafile(cpu, handle).filter(|_| at != 0) else {
        set_error(cpu, ERROR_INVALID_DATA);
        return Some(FALSE);
    };
    let target = Rect::read(cpu, at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    // A header whose device has no width or no height fails with error
    // 13 (fixtures/probe-enh-metafile, "device 0 by 400", "640 by 0").
    if dword(&data, 72) == Some(0) || dword(&data, 76) == Some(0) {
        set_error(cpu, ERROR_INVALID_DATA);
        return Some(FALSE);
    }
    let played = play(cpu, hdc, &data, target);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if let Err(code) = played {
        set_error(cpu, code);
        return Some(FALSE);
    }
    Some(TRUE)
}

/// Draw the enhanced metafile `handle` into the logical rectangle
/// `target` of the DC `hdc`, for USER's and OLE's pictures.
pub fn draw(cpu: &mut Cpu, hdc: u32, handle: u32, target: Rect) -> bool {
    let Some(data) = metafile(cpu, handle) else {
        return false;
    };
    play(cpu, hdc, &data, target).is_ok()
}

/// The guest memory playing the metafile `data` takes: room for its
/// longest record, and after a record for what it puts there, its
/// points widened (`Player::points`) or a pattern's DIB packed
/// (`Player::pattern`), up to twice its bytes. The others, a large DIB's
/// among them, need their own bytes alone.
pub(super) fn scratch_size(data: &[u8]) -> usize {
    let room = |record: &[u8]| {
        let after = match dword(record, 0) {
            Some(85..=91 | 93 | 94) => 2 * record.len(),
            _ => 0,
        };
        record.len().next_multiple_of(4) + after
    };
    records(data).flatten().map(room).max().unwrap_or(0) + 64
}

/// The records of the metafile `data` after its header, each with its
/// type and size, up to the last one (EMR_EOF) or the end of the data.
/// A record whose size is 0 ends them with error 87, and one whose size
/// is under 8 or not a multiple of 4 with error 1064, before it is
/// played. One past the data is played with the bytes there are, and
/// then ends them with error 1064. Windows 98 SE ends playback at such
/// a record with error 1064 and draws nothing after it, but whether it
/// draws the record itself varies, between boots and within one. A
/// RECTANGLE of size 4 or 10 wasn't drawn in 15 of the 16 runs of three
/// boots, and one past the end was in 14, ending with error 1064 in 10
/// of the 16 and with 87 in the others (fixtures/probe-enh-metafile,
/// "a RECTANGLE record of size" in results-win98se-86box.txt and the
/// `repeats` of results-depth-win98se-86box.txt and the boot2 section
/// of results-depth-runs-win98se-86box.txt); this does as most of those
/// runs did.
fn records(data: &[u8]) -> impl Iterator<Item = Result<&[u8], u32>> {
    let mut at = dword(data, 4).unwrap_or(0) as usize;
    let mut ended = false;
    let mut failing = false;
    std::iter::from_fn(move || {
        if ended {
            return None;
        }
        if failing {
            ended = true;
            return Some(Err(ERROR_EXCEPTION_IN_SERVICE));
        }
        let size = dword(data, at.checked_add(4)?)? as usize;
        if dword(data, at)? == EMR_EOF {
            return None;
        }
        let Some(record) = at.checked_add(size).and_then(|end| data.get(at..end)) else {
            failing = true;
            return Some(Ok(&data[at..]));
        };
        if size == 0 {
            ended = true;
            return Some(Err(ERROR_INVALID_PARAMETER));
        }
        if size < 8 || !size.is_multiple_of(4) {
            ended = true;
            return Some(Err(ERROR_EXCEPTION_IN_SERVICE));
        }
        at += size;
        Some(Ok(record))
    })
}

const EMR_EOF: u32 = 14;

/// Play the metafile `data`: whether every record could be, or the error
/// it fails with.
fn play(cpu: &mut Cpu, hdc: u32, data: &[u8], target: Rect) -> Result<(), u32> {
    let Some(program) = gdi(cpu).dc(hdc).cloned() else {
        return Err(ERROR_INVALID_PARAMETER);
    };
    let value = |at: usize| dword(data, at).unwrap_or(0) as i32;
    // The frame in pixels of the device it was recorded for.
    let frame = rect(data, 24).unwrap_or_default();
    let device = (value(72), value(76));
    let size = (value(80), value(84));
    // A device of a negative size draws nothing and isn't a failure
    // ("device -640 by 400"). Millimetres of 0 or fewer weren't probed:
    // they fail.
    if device.0 < 0 || device.1 < 0 {
        return Ok(());
    }
    if device.0 == 0 || device.1 == 0 || size.0 <= 0 || size.1 <= 0 {
        return Err(ERROR_INVALID_PARAMETER);
    }
    let pixels = |v: i32, device: i32, mm: i32| v as f64 * device as f64 / (100.0 * mm as f64);
    let (left, right) = (
        pixels(frame.left, device.0, size.0),
        pixels(frame.right, device.0, size.0),
    );
    let (top, bottom) = (
        pixels(frame.top, device.1, size.1),
        pixels(frame.bottom, device.1, size.1),
    );
    let (x0, y0) = program.to_device(target.left, target.top);
    let (x1, y1) = program.to_device(target.right, target.bottom);
    if right == left || bottom == top || x0 == x1 || y0 == y1 {
        // Nothing to see, which isn't a failure.
        return Ok(());
    }
    let scale = (
        (x1 as f64 - x0 as f64) / (right - left),
        (y1 as f64 - y0 as f64) / (bottom - top),
    );
    let playback = Playback {
        scale,
        offset: (x0 as f64 - left * scale.0, y0 as f64 - top * scale.1),
        ..Playback::default()
    };
    let Ok(need) = u32::try_from(scratch_size(data)) else {
        return Err(ERROR_INVALID_PARAMETER);
    };
    let scratch = crate::win32::ole32::task_alloc(cpu, need);
    if scratch == 0 {
        return Err(ERROR_INVALID_PARAMETER);
    }
    // Windows 98 SE gives the DC back with the program's path as it was:
    // one the metafile leaves open goes, and the metafile's path
    // records don't change the program's (fixtures/probe-enh-metafile,
    // "path left open" and the two after it). The records see the
    // program's open path, though, so shapes fail in it.
    let path = dc::with(cpu, hdc, |d| (d.path.clone(), d.path_state));
    dc::save_dc(cpu, &[hdc]);
    let level = dc::with(cpu, hdc, |d| {
        let a = std::mem::replace(&mut d.attrs, dc::default_attrs());
        // The program's clip region bounds what the metafile draws, and
        // its own clip regions come and go within it.
        d.attrs.meta = match (a.clip, a.meta) {
            (Some(clip), Some(meta)) => Some(clip.and(&meta)),
            (clip, meta) => clip.or(meta),
        };
        d.attrs.bitmap = a.bitmap;
        d.attrs.bitmap_size = a.bitmap_size;
        d.attrs.palette = a.palette;
        d.attrs.playback = Some(playback);
        d.saved.len() as i32
    })
    .unwrap_or(0);
    let mut player = Player {
        hdc,
        scratch,
        level,
        device,
        size,
        mirrored: scale.0 < 0.0 || scale.1 < 0.0,
        objects: vec![0; dword(data, 56).unwrap_or(0) as usize & 0xFFFF],
    };
    let mut result = Ok(());
    for record in records(data) {
        let played = record.and_then(|record| {
            player
                .play(cpu, record)
                .filter(|&good| good)
                .map(|_| ())
                .ok_or(ERROR_INVALID_PARAMETER)
        });
        if let Err(code) = played {
            result = Err(code);
        }
        // A fault in the program's memory ends playback; the caller
        // raises it once the DC is given back.
        if cpu.bus.guest_faulted() {
            result = Err(ERROR_INVALID_PARAMETER);
            break;
        }
    }
    dc::restore_dc(cpu, &[hdc, level as u32]);
    if let Some(path) = path {
        dc::with(cpu, hdc, |d| (d.path, d.path_state) = path);
    }
    for object in player.objects {
        if object != 0 {
            super::delete_object(cpu, &[object]);
        }
    }
    crate::win32::ole32::task_free(cpu, scratch);
    result
}

/// Whether a function drew or set what it was asked to: 0 is a failure.
fn done(result: Option<u32>) -> Option<bool> {
    Some(result? != 0)
}

/// Points of two signed words each as POINTs.
fn widened(points: &[u8]) -> Vec<u8> {
    points
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|w| (i16::from_le_bytes(*w) as i32).to_le_bytes())
        .collect()
}

/// The bytes a DIB's BITMAPINFO at `at` in `record` takes, its color
/// table of `usage` included, and those its rows take: all of them, or
/// `rows` of them. None for a header GDI doesn't take.
fn dib_sizes(record: &[u8], at: usize, usage: u32, rows: Option<u32>) -> Option<(u64, u64)> {
    let size = dword(record, at)?;
    let (width, height, bpp, compression, image, used) = if size == 12 {
        let w = dword(record, at + 4)?;
        let planes = dword(record, at + 8)?;
        let (w, h) = (w as u16 as i16 as i64, (w >> 16) as u16 as i16 as i64);
        (w, h, planes >> 16, 0, 0, 0)
    } else if size >= 40 {
        let d = |i: usize| dword(record, at + i);
        (
            d(4)? as i32 as i64,
            d(8)? as i32 as i64,
            d(12)? >> 16,
            d(16)?,
            d(20)?,
            d(32)?,
        )
    } else {
        return None;
    };
    let entries = match bpp {
        1 | 4 | 8 if used == 0 || used > 1 << bpp => 1u64 << bpp,
        1 | 4 | 8 => used as u64,
        _ => 0,
    };
    let entry = match (size, usage) {
        (12, _) => 3,
        (_, bitmap::DIB_PAL_COLORS) => 2,
        _ => 4,
    };
    let masks = if compression == bitmap::BI_BITFIELDS && size < 52 {
        12
    } else {
        0
    };
    let info = size as u64 + entries * entry + masks;
    let bits = match compression {
        bitmap::BI_RLE8 | bitmap::BI_RLE4 => image as u64,
        _ => {
            let stride = (width.max(0) as u64 * bpp as u64).div_ceil(32) * 4;
            let rows = rows.map_or(height.unsigned_abs(), |r| {
                (r as u64).min(height.unsigned_abs())
            });
            stride.saturating_mul(rows)
        }
    };
    Some((info, bits))
}

struct Player {
    hdc: u32,
    /// Guest memory for a record and its points.
    scratch: u32,
    /// How many states the DC had saved as playback started, the
    /// program's own among them: the metafile can't restore those.
    level: i32,
    /// The size of the device the metafile was recorded for, in pixels
    /// and in millimeters.
    device: (i32, i32),
    size: (i32, i32),
    /// The rectangle runs right to left or bottom to top.
    mirrored: bool,
    /// The handles the metafile's records made, by their index; 0 for
    /// none.
    objects: Vec<u32>,
}

impl Player {
    /// The handle of the object `index`, a stock one with the high bit
    /// set.
    fn object(&self, cpu: &mut Cpu, index: u32) -> Option<u32> {
        let handle = if index & 0x8000_0000 != 0 {
            super::get_stock_object(cpu, &[index & 0x7FFF_FFFF])?
        } else {
            *self.objects.get(index as usize)?
        };
        (handle != 0).then_some(handle)
    }

    /// Keep the object made for `index`; one that was there before goes.
    fn keep(&mut self, cpu: &mut Cpu, index: u32, handle: Option<u32>) -> Option<bool> {
        let handle = handle.filter(|&h| h != 0)?;
        let Some(slot) = self.objects.get_mut(index as usize).filter(|_| index != 0) else {
            super::delete_object(cpu, &[handle]);
            return Some(false);
        };
        let old = std::mem::replace(slot, handle);
        if old != 0 {
            super::delete_object(cpu, &[old]);
        }
        Some(true)
    }

    /// The device rectangle of a shape's: the recorded one has its right
    /// and bottom edges inside it, and Windows 98 SE adds that pixel on
    /// the device and takes it back to the metafile's units, which
    /// rounds it.
    fn shape(&self, cpu: &mut Cpu, r: Rect) -> Option<Rect> {
        let dc = gdi(cpu).dc(self.hdc)?;
        let mut r = dc.rect_to_device(&r);
        let (x, y) = dc.to_logical(r.right.saturating_add(1), r.bottom.saturating_add(1));
        (r.right, r.bottom) = dc.to_device(x, y);
        Some(r)
    }

    /// A region of the RGNDATA at `at` of the record, as a handle.
    fn region(&self, cpu: &mut Cpu, record: &[u8], at: usize, size: u32) -> Option<u32> {
        let count = dword(record, at + 8)? as usize;
        record.get(at..at.checked_add(count.checked_mul(16)?)?.checked_add(32)?)?;
        rgn::ext_create_region(cpu, &[0, size, self.scratch + at as u32]).filter(|&h| h != 0)
    }

    /// The DIB of a record: the offsets in the scratch memory of its
    /// BITMAPINFO and its bits, checked to be in the record.
    fn dib(
        &self,
        cpu: &mut Cpu,
        record: &[u8],
        at: usize,
        usage: u32,
        rows: Option<u32>,
    ) -> Option<(u32, u32)> {
        let [info, info_size, bits, bits_size] =
            [0, 4, 8, 12].map(|i| dword(record, at + i).unwrap_or(0));
        let inside = |offset: u32, size: u32| {
            size != 0
                && (offset as usize)
                    .checked_add(size as usize)
                    .is_some_and(|end| end <= record.len())
        };
        if !inside(info, info_size) || !inside(bits, bits_size) {
            return None;
        }
        // The header, its color table and the rows have to be in the
        // sizes the record gives them, or GDI would read the memory
        // after them.
        let (needed_info, needed_bits) = dib_sizes(record, info as usize, usage, rows)?;
        if needed_info > info_size as u64 || needed_bits > bits_size as u64 {
            return None;
        }
        // An RLE DIB without its size has the record's: Windows 98 SE
        // draws one that StretchDIBits itself refuses. A STRETCHDIBITS
        // record leaves error 87, a SETDIBITSTODEVICE record (`rows`)
        // none (fixtures/probe-enh-metafile, "STRETCHDIBITS of RLE8
        // without a size" and "SETDIBITSTODEVICE of ...").
        let header = info as usize;
        if dword(record, header).is_some_and(|size| size >= 40)
            && matches!(dword(record, header + 16), Some(1 | 2))
            && dword(record, header + 20) == Some(0)
        {
            cpu.bus.guest_write_32(self.scratch + info + 20, bits_size);
            if rows.is_none() {
                set_error(cpu, ERROR_INVALID_PARAMETER);
            }
        }
        Some((self.scratch + info, self.scratch + bits))
    }

    /// A blit to `dst` (x, y, width, height) with the raster operation
    /// `rop`: from the DIB whose offsets are at `dib`, its rectangle
    /// `src` counted from the DIB's top, or of the brush alone.
    fn blit(
        &self,
        cpu: &mut Cpu,
        record: &[u8],
        dst: [u32; 4],
        src: [u32; 4],
        rop: u32,
        (dib, usage): (usize, u32),
    ) -> Option<bool> {
        if self.mirrored {
            // Windows 98 SE draws no bitmap or pattern then, and calls it
            // a success.
            return Some(true);
        }
        let [x, y, w, h] = dst;
        if !draw::uses_source((rop >> 16) as u8) {
            // A PatBlt's record of negative size draws the pixels that
            // the call does ("enhanced metafile" in
            // fixtures/probe-patblt-negative). One with a bitmap wasn't
            // probed.
            let how = match dword(record, dib) {
                None | Some(0) => draw::BlitFrom::Before,
                _ => draw::BlitFrom::Mirrored,
            };
            let dst = dst.map(|v| v as i32);
            return Some(draw::blit(cpu, self.hdc, dst, how, rop));
        }
        let (info, bits) = self.dib(cpu, record, dib, usage, None)?;
        let height = bitmap::read_info(cpu, info, usage, self.hdc)?.abs_height();
        let [xs, ys, ws, hs] = src;
        let from_bottom = height.wrapping_sub(ys as i32).wrapping_sub(hs as i32) as u32;
        self.dib_blit(
            cpu,
            [
                self.hdc,
                x,
                y,
                w,
                h,
                xs,
                from_bottom,
                ws,
                hs,
                bits,
                info,
                usage,
                rop,
            ],
            true,
        )
    }

    /// StretchDIBits with `args` (the DC, the destination, the source,
    /// the bits, the BITMAPINFO, the usage and the raster operation): a
    /// DIB's record, a BITBLT or STRETCHBLT with a source if `blit` is
    /// set. Windows 98 SE plays it, and leaves error 87 after it as the
    /// call does, a BITBLT or STRETCHBLT at the DIB's size too
    /// (`bitmap::stretch_report`).
    fn dib_blit(&self, cpu: &mut Cpu, args: [u32; 13], blit: bool) -> Option<bool> {
        gdi(cpu).dc(self.hdc)?;
        let counts = bitmap::stretch_report(cpu, &args, false, blit);
        // Whether it drew, not the rows StretchDIBits gives back, which
        // are none for a record of no height.
        let drawn = bitmap::stretch_dib_done(cpu, &args, false, draw::Stretch::Gdi, blit)?;
        if bitmap::stretch_leaves(cpu, args[0], counts, drawn) {
            set_error(cpu, ERROR_INVALID_PARAMETER);
        }
        Some(drawn)
    }

    /// Set a mapping mode as it was on the device the metafile was
    /// recorded for: its size in the mode's units is its size in pixels.
    fn set_map_mode(&self, cpu: &mut Cpu, mode: u32) -> Option<bool> {
        // The units in ten inches, or in 254 mm.
        let units = match mode {
            dc::MM_TEXT | dc::MM_ANISOTROPIC => {
                return done(dc::set_map_mode(cpu, &[self.hdc, mode]));
            }
            dc::MM_LOMETRIC | dc::MM_ISOTROPIC => 2540,
            dc::MM_HIMETRIC => 25400,
            dc::MM_LOENGLISH => 1000,
            dc::MM_HIENGLISH => 10000,
            dc::MM_TWIPS => 14400,
            _ => return Some(false),
        };
        let extent = |mm: i32| ((mm as i64 * units + 127) / 254).clamp(1, i32::MAX as i64) as i32;
        let window = (extent(self.size.0), extent(self.size.1));
        // Windows 9x's coordinates have 16 bits: MM_HIMETRIC fails for a
        // device more than 327 mm wide.
        if window.0.max(window.1) > i16::MAX as i32 {
            return Some(false);
        }
        let device = self.device;
        dc::with(cpu, self.hdc, |d| {
            d.attrs.map_mode = mode;
            d.attrs.window_ext = window;
            d.attrs.viewport_ext = (device.0, -device.1);
        });
        Some(true)
    }

    /// SetWorldTransform's and ModifyWorldTransform's matrix `m` (eM11,
    /// eM12, eM21, eM22, eDx, eDy). Windows 98 SE keeps its scale and
    /// offset alone: one that turns or shears counts as a failure, and
    /// what it draws is scaled all the same.
    fn set_world(&self, cpu: &mut Cpu, m: [f64; 6], mode: u32) -> Option<bool> {
        const MWT_IDENTITY: u32 = 1;
        const MWT_LEFTMULTIPLY: u32 = 2;
        const MWT_RIGHTMULTIPLY: u32 = 3;
        const MWT_SET: u32 = 4;
        let new = [m[0], m[3], m[4], m[5]];
        // First `a`, then `b`.
        let then = |a: [f64; 4], b: [f64; 4]| {
            [
                a[0] * b[0],
                a[1] * b[1],
                a[2] * b[0] + b[2],
                a[3] * b[1] + b[3],
            ]
        };
        dc::with(cpu, self.hdc, |d| {
            let Some(p) = &mut d.attrs.playback else {
                return false;
            };
            p.world = match mode {
                MWT_IDENTITY => dc::IDENTITY,
                MWT_LEFTMULTIPLY => then(new, p.world),
                MWT_RIGHTMULTIPLY => then(p.world, new),
                MWT_SET => new,
                _ => return false,
            };
            mode == MWT_IDENTITY || (m[1] == 0.0 && m[2] == 0.0)
        })
    }

    /// Text's record: ExtTextOutA's or ExtTextOutW's.
    fn text(&self, cpu: &mut Cpu, record: &[u8], wide: bool) -> Option<bool> {
        let u = |at: usize| dword(record, at);
        let (x, y) = (u(36)?, u(40)?);
        let (count, text, options) = (u(44)?, u(48)?, u(52)?);
        let dx = u(72)?;
        let inside = |offset: u32, size: u32| {
            (count as usize)
                .checked_mul(size as usize)
                .and_then(|n| n.checked_add(offset as usize))
                .is_some_and(|end| end <= record.len())
        };
        // A record without advances (offDx 0) has none to check, at any
        // length (fixtures/probe-enh-metafile: "text without dx").
        if !inside(text, 1 + wide as u32) || (dx != 0 && !inside(dx, 4)) {
            return Some(false);
        }
        let at = |offset: u32| self.scratch + offset;
        // The rectangle counts only with ETO_OPAQUE or ETO_CLIPPED.
        let bounds = if options & 6 != 0 { at(56) } else { 0 };
        let advances = if dx != 0 { at(dx) } else { 0 };
        let args = [self.hdc, x, y, options, bounds, at(text), count, advances];
        done(if wide {
            font::ext_text_out_w(cpu, &args)
        } else {
            font::ext_text_out(cpu, &args)
        })
    }

    /// Points of a record, `count` of them at `at` as words, widened
    /// after the record: their address.
    fn points(&self, cpu: &mut Cpu, record: &[u8], at: usize, count: u32) -> Option<u32> {
        let end = (count as usize).checked_mul(4)?.checked_add(at)?;
        let wide = widened(record.get(at..end)?);
        let to = self.scratch + record.len().next_multiple_of(4) as u32;
        cpu.bus.guest_write_bytes(to, &wide);
        Some(to)
    }

    /// Play one record: whether it did what it says, None for one that
    /// is too short or names what isn't there.
    fn play(&mut self, cpu: &mut Cpu, record: &[u8]) -> Option<bool> {
        let hdc = self.hdc;
        let u = |at: usize| dword(record, at);
        let float = |at: usize| Some(f32::from_bits(dword(record, at)?) as f64);
        cpu.bus.guest_write_bytes(self.scratch, record);
        match u(0)? {
            // SETWINDOWEXTEX, SETWINDOWORGEX, SETVIEWPORTEXTEX and
            // SETVIEWPORTORGEX, and OFFSETCLIPRGN: Windows 9x's mapping and
            // regions have 16 bits, and a record whose values don't fit
            // in them fails and changes nothing (fixtures/
            // probe-enh-metafile, "viewport extent 1000000", "viewport
            // origin -2000000000", "window extent 1000000", "window
            // origin -2000000000", "OFFSETCLIPRGN 40000").
            9..=12 | 26
                if [u(8)?, u(12)?]
                    .iter()
                    .any(|&v| i16::try_from(v as i32).is_err()) =>
            {
                Some(false)
            }
            // A window extent of -32768 fails too, where the others take
            // it, but is set: the square after it isn't drawn where it
            // would be without it (EMF16.EXE, "record 9 of -32768,1").
            9 if [u(8)?, u(12)?].contains(&0xFFFF_8000) => {
                dc::set_window_ext_ex(cpu, &[hdc, u(8)?, u(12)?, 0])?;
                Some(false)
            }
            9 => done(dc::set_window_ext_ex(cpu, &[hdc, u(8)?, u(12)?, 0])),
            10 => done(dc::set_window_org_ex(cpu, &[hdc, u(8)?, u(12)?, 0])),
            11 => done(dc::set_viewport_ext_ex(cpu, &[hdc, u(8)?, u(12)?, 0])),
            12 => done(dc::set_viewport_org_ex(cpu, &[hdc, u(8)?, u(12)?, 0])),
            // SETBRUSHORGEX
            13 => done(dc::set_brush_org_ex(cpu, &[hdc, u(8)?, u(12)?, 0])),
            // SETPIXELV
            15 => done(draw::set_pixel_v(cpu, &[hdc, u(8)?, u(12)?, u(16)?])),
            // SETMAPPERFLAGS
            16 => {
                dc::set_mapper_flags(cpu, &[hdc, u(8)?]);
                Some(true)
            }
            17 => self.set_map_mode(cpu, u(8)?),
            18 => done(dc::set_bk_mode(cpu, &[hdc, u(8)?])),
            19 => done(dc::set_poly_fill_mode(cpu, &[hdc, u(8)?])),
            20 => done(dc::set_rop2(cpu, &[hdc, u(8)?])),
            21 => done(dc::set_stretch_blt_mode(cpu, &[hdc, u(8)?])),
            // SETTEXTALIGN, whose old value can be 0.
            22 => {
                dc::set_text_align(cpu, &[hdc, u(8)?]);
                Some(true)
            }
            // SETTEXTCOLOR and SETBKCOLOR, the same.
            24 => {
                dc::set_text_color(cpu, &[hdc, u(8)?]);
                Some(true)
            }
            25 => {
                dc::set_bk_color(cpu, &[hdc, u(8)?]);
                Some(true)
            }
            26 => done(dc::offset_clip_rgn(cpu, &[hdc, u(8)?, u(12)?])),
            27 => done(draw::move_to_ex(cpu, &[hdc, u(8)?, u(12)?, 0])),
            28 => done(dc::set_meta_rgn(cpu, &[hdc])),
            29 => done(dc::exclude_clip_rect(
                cpu,
                &[hdc, u(8)?, u(12)?, u(16)?, u(20)?],
            )),
            30 => done(dc::intersect_clip_rect(
                cpu,
                &[hdc, u(8)?, u(12)?, u(16)?, u(20)?],
            )),
            // SCALEVIEWPORTEXTEX and SCALEWINDOWEXTEX: a factor past 16
            // bits fails as the mapping records' values do, and the others
            // scale as a program's call does, a denominator of 0 included
            // (EMF16.EXE, "record 31 of 3 by 65540/2" and "of 3 by 3/0").
            31 | 32
                if [8, 12, 16, 20]
                    .iter()
                    .any(|&at| u(at).is_some_and(|v| i16::try_from(v as i32).is_err())) =>
            {
                Some(false)
            }
            31 => done(dc::scale_viewport_ext_16(
                cpu,
                &[hdc, u(8)?, u(12)?, u(16)?, u(20)?, 0],
            )),
            32 => done(dc::scale_window_ext_16(
                cpu,
                &[hdc, u(8)?, u(12)?, u(16)?, u(20)?, 0],
            )),
            33 => done(dc::save_dc(cpu, &[hdc])),
            // RESTOREDC: so many states back, of the metafile's own.
            34 => {
                let back = u(8)? as i32;
                if back >= 0 {
                    return Some(false);
                }
                let count = gdi(cpu).dc(hdc)?.saved.len() as i32;
                let level = count.checked_add(back)?.checked_add(1)?;
                if level <= self.level {
                    return Some(false);
                }
                done(dc::restore_dc(cpu, &[hdc, level as u32]))
            }
            // SETWORLDTRANSFORM and MODIFYWORLDTRANSFORM
            kind @ (35 | 36) => {
                let mut m = [0.0; 6];
                for (i, m) in m.iter_mut().enumerate() {
                    *m = float(8 + 4 * i)?;
                }
                let mode = if kind == 35 { 4 } else { u(32)? };
                self.set_world(cpu, m, mode)
            }
            // SELECTOBJECT
            37 => {
                let object = self.object(cpu, u(8)?)?;
                done(dc::select_object(cpu, &[hdc, object]))
            }
            // CREATEPEN: a LOGPEN.
            38 => {
                u(24)?;
                let pen = super::create_pen_indirect(cpu, &[self.scratch + 12]);
                self.keep(cpu, u(8)?, pen)
            }
            // CREATEBRUSHINDIRECT: a LOGBRUSH without memory of its own.
            39 => {
                let (style, color, hatch) = (u(12)?, u(16)?, u(20)?);
                let brush = match style {
                    super::BS_SOLID => super::create_solid_brush(cpu, &[color]),
                    super::BS_HATCHED => super::create_hatch_brush(cpu, &[hatch, color]),
                    super::BS_NULL => super::create_brush_indirect(cpu, &[self.scratch + 12]),
                    _ => return Some(false),
                };
                self.keep(cpu, u(8)?, brush)
            }
            // DELETEOBJECT: one still selected goes once it isn't.
            40 => {
                let slot = self.objects.get_mut(u(8)? as usize)?;
                let object = std::mem::take(slot);
                done(super::delete_object(cpu, &[object])).filter(|_| object != 0)
            }
            // ELLIPSE, RECTANGLE, ROUNDRECT, ARC, CHORD and PIE, which
            // Windows 9x doesn't take into a path.
            kind @ (42..=47) => {
                let dc = gdi(cpu).dc(hdc)?.clone();
                if draw::in_path(&dc) {
                    return Some(false);
                }
                let r = self.shape(cpu, rect(record, 8)?)?;
                let start = |x: usize| {
                    Some(dc.to_device(dword(record, x)? as i32, dword(record, x + 4)? as i32))
                };
                done(match kind {
                    42 => draw::ellipse_in(cpu, hdc, &dc, r),
                    43 => draw::rectangle_in(cpu, hdc, &dc, r),
                    44 => {
                        let corner = (u(24)? as i32, u(28)? as i32);
                        draw::round_rect_in(cpu, hdc, &dc, r, corner)
                    }
                    _ => {
                        let arc = match kind {
                            45 => draw::ArcKind::Arc,
                            46 => draw::ArcKind::Chord,
                            _ => draw::ArcKind::Pie,
                        };
                        draw::arc_in(cpu, hdc, &dc, r, [start(24)?, start(32)?], arc)
                    }
                })
            }
            // SELECTPALETTE
            48 => {
                let palette = self.object(cpu, u(8)?)?;
                done(palette::select_palette(cpu, &[hdc, palette, TRUE]))
            }
            // CREATEPALETTE: a LOGPALETTE.
            49 => {
                let count = u(12)? >> 16;
                record.get(16..16 + 4 * count as usize)?;
                let palette = palette::create_palette(cpu, &[self.scratch + 12]);
                self.keep(cpu, u(8)?, palette)
            }
            // SETPALETTEENTRIES
            50 => {
                let palette = self.object(cpu, u(8)?)?;
                let (start, count) = (u(12)?, u(16)?);
                record.get(20..(count as usize).checked_mul(4)?.checked_add(20)?)?;
                let entries = self.scratch + 20;
                done(palette::set_palette_entries(
                    cpu,
                    &[palette, start, count, entries],
                ))
            }
            // RESIZEPALETTE
            51 => {
                let palette = self.object(cpu, u(8)?)?;
                done(palette::resize_palette(cpu, &[palette, u(12)?]))
            }
            // REALIZEPALETTE: how many entries it mapped, often 0.
            // RealizePalette sends WM_PALETTECHANGED from a task, which
            // calls into the program and ends this call: playback runs
            // in one call, so the windows get it in their queues.
            52 => {
                palette::realize_posted(cpu, hdc);
                Some(true)
            }
            // EXTFLOODFILL
            53 => done(draw::ext_flood_fill(
                cpu,
                &[hdc, u(8)?, u(12)?, u(16)?, u(20)?],
            )),
            54 => done(draw::line_to(cpu, &[hdc, u(8)?, u(12)?])),
            // SETARCDIRECTION: checked, and arcs go counterclockwise all
            // the same.
            57 => Some(matches!(u(8)?, 1 | 2)),
            // SETMITERLIMIT: GDI here joins lines without miters.
            58 => Some(float(8)? >= 1.0),
            59 => done(draw::begin_path(cpu, &[hdc])),
            60 => done(draw::end_path(cpu, &[hdc])),
            61 => done(draw::close_figure(cpu, &[hdc])),
            62 => done(draw::fill_path(cpu, &[hdc])),
            63 => done(draw::stroke_and_fill_path(cpu, &[hdc])),
            64 => done(draw::stroke_path(cpu, &[hdc])),
            // FLATTENPATH and WIDENPATH
            65 => done(draw::flatten_path(cpu, &[hdc])),
            66 => done(draw::widen_path(cpu, &[hdc])),
            67 => done(draw::select_clip_path(cpu, &[hdc, u(8)?])),
            68 => done(draw::abort_path(cpu, &[hdc])),
            // GDICOMMENT
            70 => Some(true),
            // FILLRGN and FRAMERGN
            kind @ (71 | 72) => {
                let brush = self.object(cpu, u(28)?)?;
                let at = if kind == 71 { 32 } else { 40 };
                let region = self.region(cpu, record, at, u(24)?)?;
                let drawn = if kind == 71 {
                    draw::fill_rgn(cpu, &[hdc, region, brush])
                } else {
                    // Windows 98 SE scales the frame's width and height
                    // twice: 2 and 3 are 8 and 12 in a metafile drawn
                    // twice as large.
                    let dc = gdi(cpu).dc(hdc)?;
                    let (_, top) = dc.to_device(0, 0);
                    let mut h = u(36)? as i32;
                    for _ in 0..2 {
                        h = dc.to_device(0, h).1.saturating_sub(top).saturating_abs();
                    }
                    let w = dc.width_to_device(dc.width_to_device(u(32)? as i32));
                    let (w, h) = (w as u32, h as u32);
                    draw::frame_rgn(cpu, &[hdc, region, brush, w, h])
                };
                super::delete_object(cpu, &[region]);
                done(drawn)
            }
            // INVERTRGN and PAINTRGN
            kind @ (73 | 74) => {
                let region = self.region(cpu, record, 28, u(24)?)?;
                let drawn = if kind == 73 {
                    draw::invert_rgn(cpu, &[hdc, region])
                } else {
                    draw::paint_rgn(cpu, &[hdc, region])
                };
                super::delete_object(cpu, &[region]);
                done(drawn)
            }
            // EXTSELECTCLIPRGN: a region in the recording device's
            // pixels, or none, which leaves the program's own.
            75 => {
                let (bytes, mode) = (u(8)?, u(12)?);
                let region = if bytes == 0 {
                    None
                } else {
                    let playback = gdi(cpu).dc(hdc)?.attrs.playback?;
                    let mut region = Region::new();
                    for i in 0..u(24)? as usize {
                        let r = rect(record, i.checked_mul(16)?.checked_add(48)?)?;
                        region = region.or_rect(&playback.rect(&r));
                    }
                    Some(region)
                };
                done(Some(dc::select_clip(cpu, hdc, region, mode)))
            }
            // BITBLT and STRETCHBLT
            kind @ (76 | 77) => {
                let dst = [u(24)?, u(28)?, u(32)?, u(36)?];
                let rop = u(40)?;
                let (ws, hs) = if kind == 77 && draw::uses_source((rop >> 16) as u8) {
                    (u(100)?, u(104)?)
                } else {
                    (dst[2], dst[3])
                };
                // The source DC's own scale and offset.
                let at = |v: u32, scale: f64, offset: f64| {
                    (v as i32 as f64 * scale + offset).round() as i32 as u32
                };
                let (sx, sy) = (float(52)?, float(64)?);
                let src = [
                    at(u(44)?, sx, float(68)?),
                    at(u(48)?, sy, float(72)?),
                    at(ws, sx, 0.0),
                    at(hs, sy, 0.0),
                ];
                self.blit(cpu, record, dst, src, rop, (84, u(80)?))
            }
            // SETDIBITSTODEVICE, which scales as the rest does.
            80 => {
                if self.mirrored {
                    return Some(true);
                }
                let (w, h) = (u(40)?, u(44)?);
                let (usage, start, lines) = (u(64)?, u(68)?, u(72)?);
                // Windows 98 SE draws nothing of a DIB with a
                // BITMAPCOREHEADER and plays on ("SETDIBITSTODEVICE core
                // 1 by 1").
                let at = u(48)? as usize;
                if u(at)? == 12 {
                    return Some(true);
                }
                let (info, bits) = self.dib(cpu, record, 48, usage, Some(lines))?;
                // The record has `lines` scan lines of the DIB, from
                // `start` on, and its header says so to StretchDIBits,
                // which would read all of the DIB's.
                let height = u(at + 8)? as i32;
                // Windows 98 SE plays a top-down DIB's rows as a bottom-up
                // one's, from the bottom, where the call itself turns them
                // (fixtures/probe-enh-metafile "SetDIBitsToDevice
                // top-down"): the band's height is given as positive.
                let band = lines.min(height.unsigned_abs());
                cpu.bus.guest_write_32(info + 8, band);
                let ys = u(36)?.wrapping_sub(start);
                // It draws from the point the record gives down and to the
                // right on the device, under a mapping that turns either
                // way too ("SETDIBITSTODEVICE under a mapping upside
                // down"), so a width or height the mapping turns goes the
                // other way here.
                let (x, y) = (u(24)? as i32, u(28)? as i32);
                let dc = gdi(cpu).dc(hdc)?;
                let (x0, y0) = dc.to_device(x, y);
                let (x1, y1) = dc.to_device(x.wrapping_add(w as i32), y.wrapping_add(h as i32));
                let turned = |a: i32, b: i32, n: u32| (b < a) != ((n as i32) < 0);
                let dw = if turned(x0, x1, w) {
                    w.wrapping_neg()
                } else {
                    w
                };
                let dh = if turned(y0, y1, h) {
                    h.wrapping_neg()
                } else {
                    h
                };
                self.dib_blit(
                    cpu,
                    [
                        hdc,
                        u(24)?,
                        u(28)?,
                        dw,
                        dh,
                        u(32)?,
                        ys,
                        w,
                        h,
                        bits,
                        info,
                        usage,
                        0x00CC_0020,
                    ],
                    false,
                )
            }
            // STRETCHDIBITS
            81 => {
                if self.mirrored {
                    return Some(true);
                }
                let rop = u(68)?;
                // Without a DIB it draws nothing, not even a pattern
                // ("STRETCHDIBITS PATCOPY without a DIB").
                if u(52)? == 0 {
                    return Some(true);
                }
                let (info, bits) = if draw::uses_source((rop >> 16) as u8) {
                    // One with SRCCOPY and a header whose biSize is 0
                    // leaves no error and doesn't use up a memory DC's
                    // first stretch ("first after a STRETCHDIBITS record
                    // of biSize 0: made 1 played 1 err DEADBEEF, then 5
                    // by 2 2 err DEADBEEF" in
                    // results-pass-win98se-86box.txt). What it draws
                    // wasn't read; it is passed over here. Other bad
                    // headers weren't probed (#4792).
                    if dword(record, u(48)? as usize) == Some(0) {
                        return Some(true);
                    }
                    self.dib(cpu, record, 48, u(64)?, None)?
                } else {
                    let dst = [u(24)?, u(28)?, u(72)?, u(76)?];
                    return self.blit(cpu, record, dst, [0; 4], rop, (48, 0));
                };
                self.dib_blit(
                    cpu,
                    [
                        hdc,
                        u(24)?,
                        u(28)?,
                        u(72)?,
                        u(76)?,
                        u(32)?,
                        u(36)?,
                        u(40)?,
                        u(44)?,
                        bits,
                        info,
                        u(64)?,
                        rop,
                    ],
                    false,
                )
            }
            // EXTCREATEFONTINDIRECTW: a LOGFONTW, and more that isn't
            // needed.
            82 => {
                let log = record.get(12..104)?;
                let face: Vec<u16> = log[28..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .take_while(|&c| c != 0)
                    .collect();
                let mut logfont = log[..28].to_vec();
                logfont.extend(crate::win32::kernel32::wide_to_ansi(cpu, &face));
                let font = font::new_font(cpu, logfont);
                self.keep(cpu, u(8)?, Some(font))
            }
            83 => self.text(cpu, record, false),
            84 => self.text(cpu, record, true),
            // POLYBEZIER16 to POLYLINETO16
            kind @ (85..=89) => {
                let count = u(24)?;
                let at = self.points(cpu, record, 28, count)?;
                let args = [hdc, at, count];
                done(match kind {
                    85 => draw::poly_bezier(cpu, &args),
                    86 => draw::polygon(cpu, &args),
                    87 => draw::polyline(cpu, &args),
                    88 => draw::poly_bezier_to(cpu, &args),
                    _ => draw::polyline_to(cpu, &args),
                })
            }
            // POLYPOLYLINE16 and POLYPOLYGON16: the figures' point
            // counts, then the points.
            kind @ (90 | 91) => {
                let figures = u(24)?;
                let points = (figures as usize).checked_mul(4)?.checked_add(32)?;
                let mut total = 0u32;
                // PolyPolygon's recorder writes each figure with its
                // first point again at its end. Windows 98 SE draws the
                // outlines alone of figures that don't have it.
                let mut closed = true;
                for i in 0..figures as usize {
                    let count = u(32 + 4 * i)?;
                    if count != 0 {
                        let at = |n: u32| u((n as usize).checked_mul(4)?.checked_add(points)?);
                        closed &= at(total)? == at(total.checked_add(count - 1)?)?;
                    }
                    total = total.checked_add(count)?;
                }
                let at = self.points(cpu, record, points, total)?;
                let args = [hdc, at, self.scratch + 32, figures];
                done(if kind == 90 || !closed {
                    draw::poly_polyline(cpu, &args)
                } else {
                    draw::poly_polygon(cpu, &args)
                })
            }
            // CREATEMONOBRUSH and CREATEDIBPATTERNBRUSHPT: a DIB.
            kind @ (93 | 94) => {
                let brush = self.pattern(cpu, record, kind == 93);
                self.keep(cpu, u(8)?, brush)
            }
            // EXTCREATEPEN, which 98 SE's own recorder doesn't write: it
            // records an ExtCreatePen pen, geometric or cosmetic, as a
            // CREATEPEN ("recorded ExtCreatePen geometric solid 5: 180
            // bytes, types 1 27 38 37 54 14"). Played, one of a blue
            // geometric PS_SOLID pen 5 wide draws black lines a pixel
            // wide, and a cosmetic solid one, a dashed one and a PS_NULL
            // one, geometric or cosmetic, draw nothing on white, where the
            // pen selected before drew red ("EXTCREATEPEN record geometric
            // solid 5", "cosmetic solid", "geometric dash 1", "cosmetic
            // null" in results-pass-win98se-86box.txt). Every probed
            // record was blue with its brush fields zeroed, and played
            // 1:1, where a black pen 0 and one 1 logical unit wide both
            // draw a pixel wide: the pen made here is 0 wide, which is
            // unsettled. Other colours, widths, styles and brushes weren't
            // probed (#4792).
            95 => {
                let style = u(28)?;
                let solid = style & super::PS_STYLE_MASK == super::PS_SOLID;
                let geometric = style & super::PS_TYPE_MASK == super::PS_GEOMETRIC;
                let line = if solid && geometric { 0 } else { super::PS_NULL };
                let pen = super::create_pen(cpu, &[line, 0, 0]);
                self.keep(cpu, u(8)?, pen)
            }
            // SETICMMODE
            98 => Some(true),
            // The other records Windows 98 SE knows fail, the polygons
            // and curves of 32-bit points among them, and it passes over
            // those it doesn't.
            kind => Some(kind > 119),
        }
    }

    /// A brush of the DIB of a record, whose bits may be apart from its
    /// BITMAPINFO: the DIB's colors, or with `mono` a monochrome
    /// pattern, which the text and background colors draw.
    fn pattern(&self, cpu: &mut Cpu, record: &[u8], mono: bool) -> Option<u32> {
        // A monochrome one's usage (DIB_PAL_INDICES) says nothing of the
        // color table it has, black and white.
        let usage = if mono { 0 } else { dword(record, 12)? };
        let (info, _) = self.dib(cpu, record, 16, usage, None)?;
        let slice = |at: usize| {
            let start = dword(record, at)? as usize;
            record.get(start..start.checked_add(dword(record, at + 4)? as usize)?)
        };
        let head = bitmap::read_info(cpu, info, usage, self.hdc)?;
        // Windows 9x makes no brush of a smaller picture.
        if head.width < 8 || head.abs_height() < 8 {
            return None;
        }
        let mut packed = slice(16)?.to_vec();
        packed.extend(slice(24)?);
        let to = self.scratch + record.len().next_multiple_of(4) as u32;
        cpu.bus.guest_write_bytes(to, &packed);
        if !mono {
            return super::create_dib_pattern_brush_pt(cpu, &[to, usage]);
        }
        let mut pattern = bitmap::pattern_of_packed_dib(cpu, to, usage)?;
        pattern.mono = true;
        for pixel in &mut pattern.pixels {
            // Without the marks of `Surface::marked_color`.
            *pixel = (*pixel & 0xFF_FFFF != 0) as u32;
        }
        let brush = Brush {
            style: super::BS_PATTERN,
            pattern: Some(pattern),
            ..Brush::default()
        };
        Some(add(cpu, Kind::Brush { brush }))
    }
}
