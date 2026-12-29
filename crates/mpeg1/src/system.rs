//! A system stream (ISO/IEC 11172-1): packs, each with the time it is
//! due, of packets of a video and an audio stream, with time stamps.

use crate::{END, PACK, SYSTEM_HEADER, next_code};

/// Times are in this many units a second.
pub const HZ: i64 = 90_000;

/// One piece of a system stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// A pack's header, with the system clock reference: when the pack is
    /// due at the decoder. None for an MPEG-2 pack.
    Pack(Option<i64>),
    /// A packet of the video, with the presentation time of the first
    /// picture that starts in it.
    Video(Option<i64>, &'a [u8]),
    /// A packet of the audio, with the presentation time of the first
    /// frame that starts in it.
    Audio(Option<i64>, &'a [u8]),
    /// The end code: the stream is over, whatever follows it.
    End,
    /// Anything else: another stream's packet, a header, or bytes with no
    /// start code among them.
    Other,
}

/// Which of a system stream's streams are played: the first video
/// (0xE0..0xEF) and the first audio (0xC0..0xDF) that come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Streams {
    pub video: Option<u8>,
    pub audio: Option<u8>,
}

impl Streams {
    /// The piece at the start of `d`, and how many bytes it takes. None
    /// if `d` ends before the piece does, unless `whole` says that no more
    /// comes: a packet cut off then has what is there of it.
    pub fn next<'a>(&mut self, d: &'a [u8], whole: bool) -> Option<(Part<'a>, usize)> {
        let Some((at, code)) = next_code(d, 0) else {
            // Up to three bytes may be the start of a start code.
            let skip = d.len().saturating_sub(3);
            return (skip > 0).then_some((Part::Other, skip));
        };
        match code {
            PACK => {
                let Some(head) = d.get(at + 4..at + 14) else {
                    return whole.then_some((Part::Other, d.len()));
                };
                // MPEG-1's pack header is 12 bytes; MPEG-2's has '01'
                // first and stuffing.
                if head[0] >> 6 == 1 {
                    let end = (at + 14 + (head[9] & 7) as usize).min(d.len());
                    return Some((Part::Pack(None), end));
                }
                Some((Part::Pack(Some(time(head))), at + 12))
            }
            END => Some((Part::End, at + 4)),
            SYSTEM_HEADER.. => {
                let Some(len) = d.get(at + 4..at + 6) else {
                    return whole.then_some((Part::Other, d.len()));
                };
                let start = at + 6;
                let mut end = start + u16::from_be_bytes([len[0], len[1]]) as usize;
                if end > d.len() {
                    if !whole {
                        return None;
                    }
                    end = d.len();
                }
                let packet = |id: &mut Option<u8>| {
                    (*id.get_or_insert(code) == code)
                        .then(|| payload(&d[start..end]))
                        .flatten()
                };
                let part = match code {
                    0xE0..=0xEF => packet(&mut self.video).map(|(t, p)| Part::Video(t, p)),
                    0xC0..=0xDF => packet(&mut self.audio).map(|(t, p)| Part::Audio(t, p)),
                    _ => None,
                };
                Some((part.unwrap_or(Part::Other), end))
            }
            _ => Some((Part::Other, at + 3)),
        }
    }
}

/// The 33-bit time stamp in the first five bytes of `b`, which has marker
/// bits between its parts. Encoders let the first pack start before 0,
/// which wraps round: the upper half is negative.
fn time(b: &[u8]) -> i64 {
    let bits = |i: usize| b[i] as i64;
    let t = ((bits(0) >> 1) & 7) << 30
        | bits(1) << 22
        | (bits(2) >> 1) << 15
        | bits(3) << 7
        | bits(4) >> 1;
    if t >> 32 == 1 { t - (1 << 33) } else { t }
}

/// A packet's presentation time and its data, after its stuffing, its
/// buffer size and its time stamps.
fn payload(p: &[u8]) -> Option<(Option<i64>, &[u8])> {
    let mut j = p.iter().position(|&b| b != 0xFF)?;
    if p[j] >> 6 == 1 {
        j += 2;
    }
    let kind = p.get(j)? >> 4;
    let stamp = p.get(j..j + 5).filter(|_| matches!(kind, 2 | 3)).map(time);
    j += match kind {
        2 => 5,
        3 => 10,
        _ => 1,
    };
    Some((stamp, p.get(j..)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The five bytes of a time stamp.
    fn stamp(t: u64) -> [u8; 5] {
        [
            0x21 | (t >> 29) as u8 & 0x0E,
            (t >> 22) as u8,
            (t >> 14) as u8 | 1,
            (t >> 7) as u8,
            (t << 1) as u8 | 1,
        ]
    }

    /// A pack due at 1 s, a packet of video for 1.5 s with a buffer size
    /// and stuffing, one of a second video stream, one of sound.
    fn stream() -> Vec<u8> {
        let mut d = vec![0, 0, 1, PACK];
        d.extend(stamp(90_000));
        d.extend([0x80, 0x18, 0x01]);
        d.extend([0, 0, 1, 0xE0, 0, 12, 0xFF, 0xFF, 0x60, 0x20]);
        d.extend(stamp(135_000));
        d.extend([7, 8, 9]);
        d.extend([0, 0, 1, 0xE1, 0, 2, 0x0F, 1]);
        d.extend([0, 0, 1, 0xC0, 0, 3, 0x0F, 5, 6]);
        d.extend([0, 0, 1, END]);
        d
    }

    #[test]
    fn a_stream_comes_apart_with_its_times() {
        let d = stream();
        let (mut streams, mut i, mut got) = (Streams::default(), 0, Vec::new());
        while let Some((part, n)) = streams.next(&d[i..], true) {
            i += n;
            got.push(part);
        }
        let expected = [
            Part::Pack(Some(90_000)),
            Part::Video(Some(135_000), &[7, 8, 9][..]),
            Part::Other,
            Part::Audio(None, &[5, 6]),
            Part::End,
        ];
        assert_eq!(got, expected);
    }

    /// However the bytes arrive, no piece is lost, cut or given twice.
    #[test]
    fn pieces_wait_until_they_are_whole() {
        let d = stream();
        for step in [1, 7] {
            let (mut streams, mut i, mut got) = (Streams::default(), 0, Vec::new());
            for have in (0..d.len()).step_by(step).chain([d.len()]) {
                while let Some((part, n)) = streams.next(&d[i..have], have == d.len()) {
                    i += n;
                    match part {
                        Part::Pack(t) => got.push((t, vec![])),
                        Part::Video(t, p) | Part::Audio(t, p) => got.push((t, p.to_vec())),
                        Part::End | Part::Other => {}
                    }
                }
            }
            let expected = [
                (Some(90_000), vec![]),
                (Some(135_000), vec![7, 8, 9]),
                (None, vec![5, 6]),
            ];
            assert_eq!(got, expected, "in steps of {step}");
        }
    }

    /// Some encoders start the clock just before 0.
    #[test]
    fn a_time_before_zero_is_negative() {
        assert_eq!(time(&stamp((1 << 33) - 33_596)), -33_596);
        assert_eq!(time(&stamp(5_000_000_000 - (1 << 32))), 705_032_704);
    }
}
