//! Compressing video: the compression messages of Microsoft Video 1's
//! driver, which ICOpen opens to compress (msvfw32.rs), and MSVFW32's
//! sequence functions, ICSeqCompressFrameStart, ICSeqCompressFrame,
//! ICSeqCompressFrameEnd and ICCompressorFree, which a program records
//! a film with through a COMPVARS and the driver's messages. What they
//! give follows Windows 98 SE's MSVFW32 and msvidc32.dll, as the probe
//! in fixtures/probe-vfw-write-win98 saw them.
//!
//! The driver takes uncompressed DIBs of 16 (RGB555), 24 or 32 bits and
//! gives 16-bit frames (`msvideo1::encode`), each a key frame. A
//! COMPVARS's buffers are in the process heap: the input format, and
//! the output format when the program gave none, which
//! ICSeqCompressFrameStart makes; the two buffers of compressed frames,
//! which ICSeqCompressFrameEnd frees; and the output format, which
//! ICCompressorFree frees. As Windows 98 SE's, ICCompressorFree leaves
//! `lpbiIn` set, and the next ICSeqCompressFrameStart frees it.

use super::msvideo1;
use crate::cpu::Cpu;

/// The compression messages: ICM_COMPRESS_GET_FORMAT, _GET_SIZE,
/// _QUERY, _BEGIN, ICM_COMPRESS itself and _END, and the quality ones.
pub const ICM_COMPRESS_GET_FORMAT: u32 = 0x4004;
pub const ICM_COMPRESS_GET_SIZE: u32 = 0x4005;
pub const ICM_COMPRESS_QUERY: u32 = 0x4006;
pub const ICM_COMPRESS_BEGIN: u32 = 0x4007;
pub const ICM_COMPRESS: u32 = 0x4008;
pub const ICM_COMPRESS_END: u32 = 0x4009;
pub const ICM_GETDEFAULTQUALITY: u32 = 0x501E;
pub const ICM_GETQUALITY: u32 = 0x501F;
pub const ICM_SETQUALITY: u32 = 0x5020;

const ICERR_OK: u32 = 0;
const ICERR_BADFORMAT: u32 = -2i32 as u32;
const ICERR_BADPARAM: u32 = -6i32 as u32;

/// The quality msvidc32.dll gives as its default, which
/// ICSeqCompressFrameStart puts in a COMPVARS of ICQUALITY_DEFAULT.
const DEFAULT_QUALITY: u32 = 7500;
const ICQUALITY_DEFAULT: u32 = u32::MAX;

/// biCompression of the frames: CRAM, as msvidc32.dll gives it.
const CRAM: u32 = u32::from_le_bytes(*b"CRAM");
const BI_RGB: u32 = 0;
const HEADER: u32 = 40;
/// AVIIF_KEYFRAME, which ICM_COMPRESS gives each frame in *lpdwFlags.
const AVIIF_KEYFRAME: u32 = 0x10;

/// An uncompressed DIB's header: its size, bits and compression.
struct Dib {
    width: i32,
    height: i32,
    bits: u16,
    compression: u32,
}

fn read_dib(cpu: &mut Cpu, at: u32) -> Option<Dib> {
    if at == 0 || !cpu.bus.guest_probe(at, HEADER as usize, false) {
        return None;
    }
    Some(Dib {
        width: cpu.bus.guest_read_32(at + 4) as i32,
        height: cpu.bus.guest_read_32(at + 8) as i32,
        bits: cpu.bus.guest_read_16(at + 14),
        compression: cpu.bus.guest_read_32(at + 16),
    })
}

/// Whether the driver compresses the DIB whose header is at `input`:
/// BI_RGB of 16, 24 or 32 bits, of a size of at least a block.
fn takes(cpu: &mut Cpu, input: u32) -> Result<Dib, u32> {
    let dib = read_dib(cpu, input).ok_or(ICERR_BADPARAM)?;
    let size_ok = dib.width >= 4 && dib.height.unsigned_abs() >= 4;
    if dib.compression != BI_RGB || !matches!(dib.bits, 16 | 24 | 32) || !size_ok {
        return Err(ICERR_BADFORMAT);
    }
    Ok(dib)
}

/// The compressed format of `dib`, as msvidc32.dll gives it: 16 bits,
/// CRAM, and the largest frame's size.
fn output_format(dib: &Dib) -> [u8; HEADER as usize] {
    let (w, h) = (dib.width as u32, dib.height.unsigned_abs());
    let mut out = [0u8; HEADER as usize];
    out[0..4].copy_from_slice(&HEADER.to_le_bytes());
    out[4..8].copy_from_slice(&w.to_le_bytes());
    out[8..12].copy_from_slice(&h.to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&16u16.to_le_bytes());
    out[16..20].copy_from_slice(&CRAM.to_le_bytes());
    out[20..24].copy_from_slice(&msvideo1::max_encoded_size(w, h).to_le_bytes());
    out
}

/// Whether the format at `output` is one the driver gives for `dib`
/// (none at all is too).
fn gives(cpu: &mut Cpu, dib: &Dib, output: u32) -> bool {
    if output == 0 {
        return true;
    }
    match read_dib(cpu, output) {
        Some(o) => {
            super::codec::upper(o.compression) == CRAM
                && o.bits == 16
                && o.width == dib.width
                && o.height.unsigned_abs() == dib.height.unsigned_abs()
        }
        None => false,
    }
}

/// Microsoft Video 1's answer to a compression message, or None for a
/// message that isn't one.
pub fn message(cpu: &mut Cpu, msg: u32, dw1: u32, dw2: u32) -> Option<u32> {
    Some(match msg {
        ICM_COMPRESS_QUERY | ICM_COMPRESS_BEGIN => match takes(cpu, dw1) {
            Ok(dib) if gives(cpu, &dib, dw2) => ICERR_OK,
            Ok(_) => ICERR_BADFORMAT,
            Err(e) => e,
        },
        ICM_COMPRESS_GET_FORMAT => match takes(cpu, dw1) {
            Ok(_) if dw2 == 0 => HEADER,
            Ok(dib) => {
                if !cpu.bus.guest_probe(dw2, HEADER as usize, true) {
                    return Some(ICERR_BADPARAM);
                }
                cpu.bus.guest_write_bytes(dw2, &output_format(&dib));
                ICERR_OK
            }
            Err(e) => e,
        },
        ICM_COMPRESS_GET_SIZE => match takes(cpu, dw1) {
            Ok(dib) => msvideo1::max_encoded_size(dib.width as u32, dib.height.unsigned_abs()),
            Err(e) => e,
        },
        ICM_COMPRESS => compress(cpu, dw1, dw2),
        ICM_COMPRESS_END => ICERR_OK,
        ICM_GETDEFAULTQUALITY | ICM_GETQUALITY => {
            if dw1 != 0 && cpu.bus.guest_probe(dw1, 4, true) {
                cpu.bus.guest_write_32(dw1, DEFAULT_QUALITY);
            }
            ICERR_OK
        }
        ICM_SETQUALITY => ICERR_OK,
        _ => return None,
    })
}

/// ICM_COMPRESS(lpicc, cb): an ICCOMPRESS's input frame compressed to
/// its output, its size put in the output format's biSizeImage, and
/// AVIIF_KEYFRAME in *lpdwFlags.
fn compress(cpu: &mut Cpu, at: u32, size: u32) -> u32 {
    // dwFlags, lpbiOutput, lpOutput, lpbiInput, lpInput, lpckid,
    // lpdwFlags, lFrameNum, dwFrameSize, dwQuality, lpbiPrev, lpPrev.
    if size < 48 || at == 0 || !cpu.bus.guest_probe(at, 48, false) {
        return ICERR_BADPARAM;
    }
    let field = |cpu: &mut Cpu, n: u32| cpu.bus.guest_read_32(at + 4 * n);
    let (format_out, out) = (field(cpu, 1), field(cpu, 2));
    let (format_in, input) = (field(cpu, 3), field(cpu, 4));
    let flags_at = field(cpu, 6);
    let dib = match takes(cpu, format_in) {
        Ok(dib) => dib,
        Err(e) => return e,
    };
    if format_out == 0 || !cpu.bus.guest_probe(format_out, HEADER as usize, true) {
        return ICERR_BADPARAM;
    }
    let (w, h) = (dib.width as usize, dib.height.unsigned_abs() as usize);
    let bytes = dib.bits as usize / 8;
    let stride = (w * bytes).div_ceil(4) * 4;
    if input == 0 || !cpu.bus.guest_probe(input, stride * h, false) {
        return ICERR_BADPARAM;
    }
    let mut dib_bytes = vec![0u8; stride * h];
    cpu.bus.guest_read_bytes(input, &mut dib_bytes);
    let pixels = rgb555(&dib_bytes, w, h, stride, bytes, dib.height < 0);
    let frame = msvideo1::encode(&pixels, w as u32, h as u32);
    if out == 0 || !cpu.bus.guest_probe(out, frame.len(), true) {
        return ICERR_BADPARAM;
    }
    cpu.bus.guest_write_bytes(out, &frame);
    cpu.bus.guest_write_32(format_out + 20, frame.len() as u32);
    if flags_at != 0 && cpu.bus.guest_probe(flags_at, 4, true) {
        cpu.bus.guest_write_32(flags_at, AVIIF_KEYFRAME);
    }
    ICERR_OK
}

/// A DIB's pixels as RGB555, its rows from the bottom.
fn rgb555(dib: &[u8], w: usize, h: usize, stride: usize, bytes: usize, top_down: bool) -> Vec<u16> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = if top_down { h - 1 - y } else { y };
        let line = &dib[row * stride..];
        for x in 0..w {
            let p = &line[x * bytes..];
            out.push(match bytes {
                2 => u16::from_le_bytes([p[0], p[1]]) & 0x7FFF,
                _ => {
                    let (b, g, r) = (p[0] as u16, p[1] as u16, p[2] as u16);
                    (r >> 3) << 10 | (g >> 3) << 5 | b >> 3
                }
            });
        }
    }
    out
}

/// COMPVARS's size, and the offsets of its fields.
const COMPVARS: u32 = 64;
const CV_FLAGS: u32 = 4;
const CV_HIC: u32 = 8;
const CV_IN: u32 = 20;
const CV_OUT: u32 = 24;
const CV_BITS_OUT: u32 = 28;
const CV_BITS_PREV: u32 = 32;
const CV_FRAME: u32 = 36;
const CV_KEY: u32 = 40;
const CV_QUALITY: u32 = 48;
const CV_KEY_COUNT: u32 = 52;

/// A COMPVARS at `at` that can be read and written.
fn compvars(cpu: &mut Cpu, at: u32) -> bool {
    at != 0 && cpu.bus.guest_probe(at, COMPVARS as usize, true)
}

fn alloc(cpu: &mut Cpu, size: u32) -> Option<u32> {
    crate::win32::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size))
}

fn free(cpu: &mut Cpu, at: u32) {
    if at != 0 {
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, at));
    }
}

/// Sends `msg` to the codec `hic`, as ICSendMessage does.
fn send(cpu: &mut Cpu, hic: u32, msg: u32, dw1: u32, dw2: u32) -> u32 {
    super::msvfw32::ic_send_message(cpu, &[hic, msg, dw1, dw2]).unwrap_or(ICERR_BADPARAM)
}

/// ICSeqCompressFrameStart(pc, lpbiIn): ready the COMPVARS to compress
/// frames of the format `lpbiIn` with its codec. As Windows 98 SE's, it
/// fails with no codec and changes nothing then. It copies the input
/// format, asks the codec for the output one when the COMPVARS has none,
/// makes the two buffers of compressed frames, sets the frame to 0, the
/// key frame count to lKey and a default quality to the codec's, and
/// sends ICM_COMPRESS_BEGIN: TRUE if the codec takes it.
pub fn seq_start(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[pc, input] = args else { unreachable!() };
    if !compvars(cpu, pc) {
        return Some(0);
    }
    let hic = cpu.bus.guest_read_32(pc + CV_HIC);
    if hic == 0 || send(cpu, hic, ICM_COMPRESS_QUERY, input, 0) != ICERR_OK {
        return Some(0);
    }
    let Some(dib) = read_dib(cpu, input) else {
        return Some(0);
    };
    let colours = if dib.bits <= 8 { 4u32 << dib.bits } else { 0 };
    let in_size = HEADER + colours;
    let mut format = vec![0u8; in_size as usize];
    cpu.bus.guest_read_bytes(input, &mut format);
    let Some(copy) = alloc(cpu, in_size) else {
        return Some(0);
    };
    cpu.bus.guest_write_bytes(copy, &format);
    let mut out = cpu.bus.guest_read_32(pc + CV_OUT);
    if out == 0 {
        let size = send(cpu, hic, ICM_COMPRESS_GET_FORMAT, copy, 0);
        let Some(made) = (size as i32 > 0).then(|| alloc(cpu, size)).flatten() else {
            free(cpu, copy);
            return Some(0);
        };
        if send(cpu, hic, ICM_COMPRESS_GET_FORMAT, copy, made) != ICERR_OK {
            free(cpu, copy);
            free(cpu, made);
            return Some(0);
        }
        out = made;
    }
    // The frames' buffers hold the largest frame the codec gives. The
    // output format's biSizeImage alone can be smaller: ICM_COMPRESS
    // leaves the last frame's size there, and a program's own format
    // can have 0.
    let largest = send(cpu, hic, ICM_COMPRESS_GET_SIZE, copy, out);
    let largest = if (largest as i32) > 0 { largest } else { 0 };
    let image = cpu.bus.guest_read_32(out + 20).max(largest).max(1);
    let bits_out = alloc(cpu, image);
    let bits_prev = alloc(cpu, image);
    let (Some(bits_out), Some(bits_prev)) = (bits_out, bits_prev) else {
        for at in [bits_out, bits_prev, Some(copy)].into_iter().flatten() {
            free(cpu, at);
        }
        if out != cpu.bus.guest_read_32(pc + CV_OUT) {
            free(cpu, out);
        }
        return Some(0);
    };
    let old_in = cpu.bus.guest_read_32(pc + CV_IN);
    free(cpu, old_in);
    let key = cpu.bus.guest_read_32(pc + CV_KEY);
    let mut quality = cpu.bus.guest_read_32(pc + CV_QUALITY);
    if quality == ICQUALITY_DEFAULT {
        let at = alloc(cpu, 4).unwrap_or(0);
        if at != 0 {
            send(cpu, hic, ICM_GETDEFAULTQUALITY, at, 0);
            quality = cpu.bus.guest_read_32(at);
            free(cpu, at);
        }
    }
    for (field, value) in [
        (CV_IN, copy),
        (CV_OUT, out),
        (CV_BITS_OUT, bits_out),
        (CV_BITS_PREV, bits_prev),
        (CV_FRAME, 0),
        (CV_QUALITY, quality),
        (CV_KEY_COUNT, key),
    ] {
        cpu.bus.guest_write_32(pc + field, value);
    }
    Some((send(cpu, hic, ICM_COMPRESS_BEGIN, copy, out) == ICERR_OK) as u32)
}

/// ICSeqCompressFrame(pc, uiFlags, lpBits, pfKey, plSize): the frame
/// `lpBits` compressed into the COMPVARS's lpBitsOut, which it returns,
/// with *pfKey AVIIF_KEYFRAME for a key frame and *plSize its size; NULL,
/// with neither written, when the COMPVARS isn't started or the codec
/// fails. The frame count goes up by one, and the key frame count is 1
/// after a key frame, as Windows 98 SE leaves them.
pub fn seq_frame(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[pc, _, bits, key_at, size_at] = args else {
        unreachable!()
    };
    if !compvars(cpu, pc) {
        return Some(0);
    }
    let read = |cpu: &mut Cpu, field: u32| cpu.bus.guest_read_32(pc + field);
    let (hic, input, out) = (read(cpu, CV_HIC), read(cpu, CV_IN), read(cpu, CV_OUT));
    let (bits_out, bits_prev) = (read(cpu, CV_BITS_OUT), read(cpu, CV_BITS_PREV));
    let (frame, key_count) = (read(cpu, CV_FRAME), read(cpu, CV_KEY_COUNT));
    let quality = read(cpu, CV_QUALITY);
    if hic == 0 || input == 0 || out == 0 || bits_out == 0 {
        return Some(0);
    }
    // A key frame first, and then one each lKey frames at most.
    let every = read(cpu, CV_KEY);
    let key_wanted = frame == 0 || (every != 0 && key_count >= every);
    let Some(icc) = alloc(cpu, 48 + 8) else {
        return Some(0);
    };
    let (ckid, flags) = (icc + 48, icc + 52);
    let fields = [
        key_wanted as u32,
        out,
        bits_out,
        input,
        bits,
        ckid,
        flags,
        frame,
        0,
        quality,
        input,
        bits_prev,
    ];
    for (n, value) in fields.into_iter().enumerate() {
        cpu.bus.guest_write_32(icc + 4 * n as u32, value);
    }
    cpu.bus.guest_write_32(ckid, 0);
    cpu.bus.guest_write_32(flags, 0);
    let result = send(cpu, hic, ICM_COMPRESS, icc, 48);
    let given = cpu.bus.guest_read_32(flags);
    free(cpu, icc);
    if result != ICERR_OK {
        return Some(0);
    }
    let key = given & AVIIF_KEYFRAME;
    let size = cpu.bus.guest_read_32(out + 20);
    for (at, value) in [(key_at, key), (size_at, size)] {
        if at != 0 && cpu.bus.guest_probe(at, 4, true) {
            cpu.bus.guest_write_32(at, value);
        }
    }
    cpu.bus.guest_write_32(pc + CV_FRAME, frame + 1);
    let count = if key != 0 { 1 } else { key_count + 1 };
    cpu.bus.guest_write_32(pc + CV_KEY_COUNT, count);
    Some(bits_out)
}

/// ICSeqCompressFrameEnd(pc): ICM_COMPRESS_END to the codec, and the
/// buffers of compressed frames freed. The formats stay.
pub fn seq_end(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pc = args[0];
    if !compvars(cpu, pc) {
        return Some(0);
    }
    let hic = cpu.bus.guest_read_32(pc + CV_HIC);
    if hic != 0 {
        send(cpu, hic, ICM_COMPRESS_END, 0, 0);
    }
    for field in [CV_BITS_OUT, CV_BITS_PREV] {
        let at = cpu.bus.guest_read_32(pc + field);
        free(cpu, at);
        cpu.bus.guest_write_32(pc + field, 0);
    }
    Some(0)
}

/// ICCompressorFree(pc): a COMPVARS of the right size has its codec
/// closed, whether built in or installed (`driver::ic_close`), its
/// output format and buffers freed, and its flags cleared. Windows 98 SE
/// leaves lpbiIn as it was.
pub fn compressor_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pc = args[0];
    if !compvars(cpu, pc) || cpu.bus.guest_read_32(pc) != COMPVARS {
        return Some(0);
    }
    let hic = cpu.bus.guest_read_32(pc + CV_HIC);
    for field in [CV_HIC, CV_OUT, CV_BITS_OUT, CV_BITS_PREV, CV_FLAGS] {
        let at = cpu.bus.guest_read_32(pc + field);
        if matches!(field, CV_OUT | CV_BITS_OUT | CV_BITS_PREV) {
            free(cpu, at);
        }
        cpu.bus.guest_write_32(pc + field, 0);
    }
    if hic == 0 {
        return Some(0);
    }
    // Last, since an installed codec's DriverProc runs after this.
    super::driver::ic_close(cpu, &[hic]).map(|_| 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_format_is_msvidc32s() {
        // The probe's lpbiOut for 32 by 16.
        let dib = Dib {
            width: 32,
            height: 16,
            bits: 24,
            compression: BI_RGB,
        };
        let f = output_format(&dib);
        assert_eq!(
            &f[..16],
            &[40, 0, 0, 0, 32, 0, 0, 0, 16, 0, 0, 0, 1, 0, 16, 0]
        );
        assert_eq!(&f[16..24], &[0x43, 0x52, 0x41, 0x4D, 0x82, 2, 0, 0]);
        assert!(f[24..].iter().all(|&b| b == 0));
    }

    #[test]
    fn dibs_of_each_depth_become_rgb555_from_the_bottom() {
        // 1 by 2: a red pixel at the bottom, white at the top.
        let bottom_up = [0, 0, 0xFF, 0, 0xFF, 0xFF, 0xFF, 0];
        assert_eq!(rgb555(&bottom_up, 1, 2, 4, 3, false), [0x7C00, 0x7FFF]);
        let top_down = [0xFF, 0xFF, 0xFF, 0, 0, 0, 0xFF, 0];
        assert_eq!(rgb555(&top_down, 1, 2, 4, 4, true), [0x7C00, 0x7FFF]);
        let sixteen = [0x00, 0xFC, 0, 0];
        assert_eq!(rgb555(&sixteen, 1, 1, 4, 2, false), [0x7C00]);
    }
}
