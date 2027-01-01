//! Layer II sound: frames one after another, decoded as they come.

use oxideav_core::{CodecId, CodecParameters, Decoder, Frame, Packet, TimeBase};

const KBPS: [u32; 16] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 0,
];
const RATES: [u32; 4] = [44100, 48000, 32000, 0];

/// The samples of each channel in a Layer II frame (ISO/IEC 11172-3).
pub const SAMPLES: u64 = 1152;

/// A frame's header, as far as it is played: MPEG-1, Layer II.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub rate: u32,
    pub channels: u16,
    /// The frame's bytes, header included.
    pub len: usize,
}

/// The header at the start of `a`, if there is one.
pub fn header(a: &[u8]) -> Option<Header> {
    let a = a.first_chunk::<4>()?;
    // The sync word, MPEG-1, Layer II.
    if a[0] != 0xFF || a[1] & 0xFE != 0xFC {
        return None;
    }
    let kbps = KBPS[(a[2] >> 4) as usize];
    let rate = RATES[((a[2] >> 2) & 3) as usize];
    (kbps != 0 && rate != 0).then(|| Header {
        rate,
        channels: if a[3] >> 6 == 3 { 1 } else { 2 },
        len: (144 * kbps * 1000 / rate) as usize + ((a[2] >> 1) & 1) as usize,
    })
}

/// Whether the frame before `rest` took the first byte of the one in
/// `rest`. The films of Return to Zork's ReelMagic release have frames
/// whose header counts a padding byte that isn't there.
pub fn took_the_next(frame: &[u8], rest: &[u8]) -> bool {
    match (frame.last(), rest) {
        (Some(&sync), &[a, b, c, ..]) => header(&[sync, a, b, c]).is_some(),
        _ => false,
    }
}

/// What `LayerII::decode` did with the bytes it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    /// The stream plays; this many bytes are done with.
    Taken(usize),
    /// A frame of another rate or number of channels comes at this byte.
    Changed(usize),
    /// There is no decoder for it.
    Unsupported,
}

/// A decoder of one stream, whose rate and channels its first frame says.
#[derive(Default)]
pub struct LayerII {
    decoder: Option<Box<dyn Decoder>>,
    format: Option<(u32, u16)>,
}

impl LayerII {
    /// The rate and the channels, once a frame has come.
    pub fn format(&self) -> Option<(u32, u16)> {
        self.format
    }

    /// Decodes the whole frames in `a`, and adds their samples to `pcm`:
    /// 16-bit, little endian, the channels in turn.
    pub fn decode(&mut self, a: &[u8], pcm: &mut Vec<u8>) -> Decoded {
        // `next` is the place right after a frame.
        let (mut i, mut next) = (0, 0);
        while i + 4 <= a.len() {
            let Some(h) = header(&a[i..]) else {
                if i == next && took_the_next(&a[..i], &a[i..]) {
                    i -= 1;
                } else {
                    i += 1;
                }
                continue;
            };
            if i + h.len > a.len() {
                break;
            }
            if *self.format.get_or_insert((h.rate, h.channels)) != (h.rate, h.channels) {
                return Decoded::Changed(i);
            }
            if self.decoder.is_none() {
                let mut params = CodecParameters::audio(CodecId::new(oxideav_mp2::CODEC_ID_STR));
                params.channels = Some(h.channels);
                params.sample_rate = Some(h.rate);
                self.decoder = oxideav_mp2::make_decoder(&params).ok();
            }
            let Some(d) = &mut self.decoder else {
                return Decoded::Unsupported;
            };
            let packet = Packet::new(0, TimeBase::new(1, h.rate as i64), a[i..i + h.len].to_vec());
            if d.send_packet(&packet).is_ok() {
                while let Ok(Frame::Audio(frame)) = d.receive_frame() {
                    for s in 0..frame.samples as usize {
                        for c in 0..h.channels as usize {
                            let plane = frame.data.get(c).or(frame.data.first());
                            let sample = plane.and_then(|p| p.get(s * 2..s * 2 + 2));
                            pcm.extend_from_slice(sample.unwrap_or(&[0, 0]));
                        }
                    }
                }
            }
            i += h.len;
            next = i;
        }
        Decoded::Taken(i)
    }
}
