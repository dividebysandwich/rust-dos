//! MPEG-1 (ISO/IEC 11172) taken apart and decoded piece by piece, for
//! what plays films in rust-dos: the built-in Windows' MPEGVideo device
//! and the ReelMagic card. `system` splits a system stream into its video
//! and its audio, `picture` decodes the pictures and `sound` the Layer II
//! audio. The `oxideav-mpeg12video` crate decodes a picture and
//! `oxideav-mp2` a frame of sound.

pub mod picture;
pub mod sound;
pub mod system;

pub use oxideav_mpeg12video::frame_assembly::FrameBuffer;
pub use oxideav_mpeg12video::sequence_extension::ChromaFormat;

/// The start codes.
pub const PICTURE: u8 = 0x00;
pub const SEQUENCE_HEADER: u8 = 0xB3;
pub const EXTENSION: u8 = 0xB5;
pub const SEQUENCE_END: u8 = 0xB7;
pub const GROUP: u8 = 0xB8;
pub const END: u8 = 0xB9;
pub const PACK: u8 = 0xBA;
pub const SYSTEM_HEADER: u8 = 0xBB;

/// The start code of `d` at `i`, if it has one there.
pub fn code_at(d: &[u8], i: usize) -> Option<u8> {
    match *d.get(i..i + 4)? {
        [0, 0, 1, code] => Some(code),
        _ => None,
    }
}

/// The next start code from `i`, and where it is.
pub fn next_code(d: &[u8], i: usize) -> Option<(usize, u8)> {
    let at = d.get(i..)?.windows(3).position(|w| w == [0, 0, 1])? + i;
    Some((at, *d.get(at + 3)?))
}

/// The next picture's boundary from `i`: a picture, group, sequence
/// header or sequence end start code.
pub fn next_boundary(v: &[u8], mut i: usize) -> Option<usize> {
    while let Some((at, code)) = next_code(v, i) {
        if matches!(code, PICTURE | GROUP | SEQUENCE_HEADER | SEQUENCE_END) {
            return Some(at);
        }
        i = at + 3;
    }
    None
}
