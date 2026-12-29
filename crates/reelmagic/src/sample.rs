//! Films made up for the tests: flat colours and a tone, coded and packed
//! as the games' films are.

use crate::fcode;
use oxideav_core::{AudioFrame, CodecId, CodecParameters, Frame};
use oxideav_mpeg12video::mpeg1_encoder::encode_mpeg1_display_order_sequence;
use oxideav_mpeg12video::mpeg1_stream_writer::Mpeg1SequenceParams;
use rust_dos_mpeg1::system::HZ;
use rust_dos_mpeg1::{ChromaFormat, END, FrameBuffer, PACK, next_code};

/// Pictures a second.
pub const FPS: i64 = 25;
/// When the first picture shows after the first pack is due.
pub const LEAD: i64 = HZ * 3 / 10;
/// The bytes a pack takes up.
pub const PACK_BYTES: usize = 2048;

/// A flat picture: luma `y`, in two colours that a test tells apart.
pub fn flat(w: usize, h: usize, y: u8) -> FrameBuffer {
    let mut f = FrameBuffer::new(w, h, ChromaFormat::Yuv420);
    for (plane, v) in [(&mut f.y, y), (&mut f.cb, 128), (&mut f.cr, 128)] {
        for row in 0..plane.height() {
            for col in 0..plane.width() {
                plane.put_sample(col, row, v);
            }
        }
    }
    f
}

/// The luma of picture `n`: each one's own, up to 20 of them.
pub fn luma(n: usize) -> u8 {
    30 + 10 * (n % 20) as u8
}

/// `n` flat pictures, each lighter than the one before, as a video stream.
pub fn video(w: usize, h: usize, n: usize) -> Vec<u8> {
    let frames: Vec<_> = (0..n).map(|i| flat(w, h, luma(i))).collect();
    coded(&frames, 1)
}

/// `frames` as a video stream of I, P and B pictures.
pub fn coded(frames: &[FrameBuffer], f_code: u8) -> Vec<u8> {
    let seq = Mpeg1SequenceParams::default()
        .with_horizontal_size(frames[0].width as _)
        .with_vertical_size(frames[0].height as _)
        .with_picture_rate_code(3);
    encode_mpeg1_display_order_sequence(frames, 2, 2, &seq, 4, f_code, f_code).unwrap()
}

/// Alter a video stream as the games' films are, for `key`.
pub fn alter(video: &mut [u8], key: u32) {
    let mut i = 0;
    while let Some((at, code)) = next_code(video, i) {
        i = at + 4;
        if code == 0xB3 {
            video[at + 7] |= fcode::ALTERED;
        }
        let Some(h) = video.get(at + 4..at + 9).filter(|_| code == 0) else {
            continue;
        };
        // temporal_reference 10, type 3, delay 16, then a full-pel bit and
        // the f_code for each direction.
        let t = (h[0] as u16) << 2 | (h[1] >> 6) as u16;
        let kind = (h[1] >> 3) & 7;
        let stored = |f: u8| (1..8).find(|&s| fcode::mend(key, t, s) == f).unwrap_or(f);
        if kind >= 2 {
            let f = stored((h[3] & 3) << 1 | h[4] >> 7);
            video[at + 7] = video[at + 7] & !3 | f >> 1;
            video[at + 8] = video[at + 8] & 0x7F | f << 7;
        }
        if kind == 3 {
            let f = stored((video[at + 8] >> 3) & 7);
            video[at + 8] = video[at + 8] & !0x38 | f << 3;
        }
    }
}

/// `seconds` of a 1 kHz tone in Layer II, 44100 Hz stereo.
pub fn tone(seconds: f64) -> Vec<u8> {
    let mut params = CodecParameters::audio(CodecId::new(oxideav_mp2::CODEC_ID_STR));
    params.sample_rate = Some(44100);
    params.channels = Some(2);
    params.bit_rate = Some(192_000);
    let mut e = oxideav_mp2::make_encoder(&params).unwrap();
    let n = (seconds * 44100.0) as usize;
    let plane: Vec<u8> = (0..n)
        .flat_map(|i| {
            let t = i as f64 / 44100.0;
            let v = (t * 1000.0 * std::f64::consts::TAU).sin() * 8000.0;
            (v as i16).to_le_bytes()
        })
        .collect();
    let frame = AudioFrame {
        samples: n as u32,
        pts: None,
        data: vec![plane.clone(), plane],
    };
    e.send_frame(&Frame::Audio(frame)).unwrap();
    e.flush().unwrap();
    std::iter::from_fn(|| e.receive_packet().ok())
        .flat_map(|p| p.data.clone())
        .collect()
}

/// The five bytes of the time stamp `t`, with `mark` in the first one.
pub(crate) fn stamp(mark: u8, t: i64) -> [u8; 5] {
    [
        mark | (t >> 29) as u8 & 0x0E | 1,
        (t >> 22) as u8,
        (t >> 14) as u8 | 1,
        (t >> 7) as u8,
        (t << 1) as u8 | 1,
    ]
}

/// A system stream of `PACK_BYTES` packs, each due at its place in the
/// `seconds` the film lasts, with a packet of video and one of sound. The
/// first of each says that it plays `LEAD` after the first pack.
pub fn system(video: &[u8], audio: &[u8], seconds: f64) -> Vec<u8> {
    let packs = (video.len() + audio.len()).div_ceil(PACK_BYTES - 64);
    let share = |d: &[u8], i: usize| (d.len() * i / packs, d.len() * (i + 1) / packs);
    let mut out = Vec::new();
    for i in 0..packs {
        let start = out.len();
        let due = HZ + (i as f64 / packs as f64 * seconds * HZ as f64) as i64;
        out.extend([0, 0, 1, PACK]);
        out.extend(stamp(0x20, due));
        out.extend([0x80, 0x18, 0x01]);
        for (id, data) in [(0xE0, video), (0xC0, audio)] {
            let (from, to) = share(data, i);
            if from == to {
                continue;
            }
            let mut head = vec![0x0F];
            if i == 0 {
                head = stamp(0x20, HZ + LEAD).to_vec();
            }
            out.extend([0, 0, 1, id]);
            out.extend(((head.len() + to - from) as u16).to_be_bytes());
            out.extend(head);
            out.extend(&data[from..to]);
        }
        // Padding, a stream of its own.
        let left = PACK_BYTES - (out.len() - start) - 6;
        out.extend([0, 0, 1, 0xBE]);
        out.extend((left as u16).to_be_bytes());
        out.resize(start + PACK_BYTES, 0xFF);
    }
    out.extend([0, 0, 1, END]);
    out
}

/// A film of `n` flat pictures of 32 by 32 with a tone, altered for the
/// card's default key.
pub fn film(n: usize) -> Vec<u8> {
    let seconds = n as f64 / FPS as f64;
    let mut video = video(32, 32, n);
    alter(&mut video, fcode::DEFAULT_KEY);
    system(&video, &tone(seconds), seconds)
}
