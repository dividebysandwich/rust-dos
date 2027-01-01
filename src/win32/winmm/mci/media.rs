//! The files the digital video devices (video.rs) play: AVI (avi.rs),
//! which AVIVideo opens, as Windows 98's MCIAVI does, and AVI and MPEG-1
//! (mpeg.rs), which MPEGVideo opens, as ActiveMovie's MCIQTZ does.

use super::{avi, mpeg};
use crate::win32::dsound::device::Format;

/// A file's streams, as far as the device needs them.
#[derive(Default)]
pub struct Media {
    /// The pictures' size and how many there are, and their rate in
    /// frames a second as a fraction.
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub rate: (u32, u32),
    pub video: Kind,
    /// The audio's format and samples, if it has audio.
    pub audio: Option<(Format, Vec<u8>)>,
    /// Whether the file has pictures that nothing here decodes, or sound
    /// that nothing here does and Windows 98 SE doesn't either.
    pub lacks_pictures: bool,
    pub lacks_sound: bool,
}

/// The video stream, in the file's own format.
#[derive(Default)]
pub enum Kind {
    #[default]
    None,
    Mpeg(mpeg::Video),
    Avi(avi::Video),
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.video {
            Kind::None => "no video",
            Kind::Mpeg(_) => "MPEG-1",
            Kind::Avi(_) => "AVI",
        };
        write!(
            f,
            "Media({kind}, {}x{}, {} frames)",
            self.width, self.height, self.frames
        )
    }
}

impl Media {
    /// Reads the file `d`, for MPEGVideo (`mpeg`) or AVIVideo. None when
    /// the device doesn't play it. MPEGVideo, which plays through
    /// DirectShow, also plays an AVI file's MPEG-1 Layer II and MPEG
    /// Layer-3 sound, and a WAV file, through the Wave Parser
    /// (fixtures/probe-dshow-render-pin).
    pub fn parse(d: &[u8], mpeg: bool) -> Option<Media> {
        if mpeg && d.starts_with(b"RIFF") && d.get(8..12) == Some(b"WAVE") {
            let audio = crate::win32::winmm::wave::parse_wav(d)?;
            return Some(Media {
                audio: Some(audio),
                ..Media::default()
            });
        }
        if d.starts_with(b"RIFF") {
            avi::parse_for(d, mpeg)
        } else if mpeg {
            mpeg::parse(d).ok()
        } else {
            None
        }
    }

    /// Whether its pictures take a codec that the program installed.
    pub fn needs_codec(&self) -> bool {
        matches!(&self.video, Kind::Avi(v) if v.needs_codec())
    }

    /// The file's sound without its pictures, or None when it has none.
    pub fn sound_only(&self) -> Option<Media> {
        Some(Media {
            audio: Some(self.audio.clone()?),
            ..Media::default()
        })
    }

    /// The length in milliseconds: the video's, or the audio's without
    /// video.
    pub fn length_ms(&self) -> u32 {
        if self.frames > 0 {
            self.frame_ms(self.frames)
        } else if let Some((f, data)) = &self.audio {
            (data.len() as u64 * 1000 / f.bytes_per_second().max(1) as u64) as u32
        } else {
            0
        }
    }

    /// When the frame `n` starts, in milliseconds, rounded down. Windows
    /// 98's MCIAVI reports a frame's time and the length rounded up
    /// (#1332).
    pub fn frame_ms(&self, n: u32) -> u32 {
        let (num, den) = self.rate;
        (n as u64 * den as u64 * 1000 / num.max(1) as u64) as u32
    }

    /// The first whole millisecond `frame_at` gives the frame `n` for:
    /// where a position kept in milliseconds has to be for the frame to
    /// show. At 15 frames a second, frame 1 starts 66.67 ms in, so at 66
    /// ms frame 0 still shows and frame 1 shows from 67.
    pub fn frame_shown_ms(&self, n: u32) -> u32 {
        let (num, den) = self.rate;
        (n as u64 * den as u64 * 1000).div_ceil(num.max(1) as u64) as u32
    }

    /// A position given in frames, in milliseconds: where the frame `n`
    /// shows (`frame_shown_ms`), and for the end, the frame after the
    /// last, the length, which a seek or a play may go to.
    pub fn frames_to_ms(&self, n: u32) -> u32 {
        if n >= self.frames {
            self.frame_ms(n)
        } else {
            self.frame_shown_ms(n)
        }
    }

    /// The bytes of the video stream: the frames' of an AVI file, the
    /// whole of an MPEG-1 one.
    pub fn video_bytes(&self) -> usize {
        match &self.video {
            Kind::None => 0,
            Kind::Mpeg(v) => v.bytes(),
            Kind::Avi(v) => v.bytes(),
        }
    }

    /// The frame shown at `ms` milliseconds.
    pub fn frame_at(&self, ms: u64) -> u32 {
        let (num, den) = self.rate;
        let n = ms * num as u64 / (den.max(1) as u64 * 1000);
        n.min(self.frames.saturating_sub(1) as u64) as u32
    }
}

/// The bytes of the file at `path`, as the running process opens it.
/// None if it can't be opened. Reading all of it takes a CD drive's time
/// (`cd_speed`).
pub fn read_file(cpu: &mut crate::cpu::Cpu, path: &str) -> Option<Vec<u8>> {
    read(cpu, path, Read::Whole).ok()
}

/// `read_file` of a media file that a player opens to play: only what
/// the player reads as it opens it takes the drive's time
/// (`opened_ranges`). The data it plays it reads as it plays, which
/// takes none (#3746).
pub fn open_file(cpu: &mut crate::cpu::Cpu, path: &str) -> Option<Vec<u8>> {
    try_open_file(cpu, path).ok()
}

/// `open_file`, or the Win32 error CreateFileA gives for the file.
pub fn try_open_file(cpu: &mut crate::cpu::Cpu, path: &str) -> Result<Vec<u8>, u32> {
    read(cpu, path, Read::Opened)
}

/// `read_file` of a media file a player has open, read again after a
/// restore: the drive reads nothing.
pub fn read_again(cpu: &mut crate::cpu::Cpu, path: &str) -> Option<Vec<u8>> {
    read(cpu, path, Read::Again).ok()
}

/// Which of a file's reads take a CD drive's time (`read_file`).
#[derive(Clone, Copy, PartialEq)]
enum Read {
    Whole,
    Opened,
    Again,
}

fn read(cpu: &mut crate::cpu::Cpu, path: &str, kind: Read) -> Result<Vec<u8>, u32> {
    use crate::win32::kernel32;
    let handle = kernel32::open_handle(cpu, path, 0x8000_0000, 1, 3)?;
    let quiet = std::mem::replace(&mut cpu.bus.disk_io.cd_quiet, kind != Read::Whole);
    let mut bytes = Vec::new();
    loop {
        match kernel32::read_file(cpu, handle, 1 << 20) {
            Ok(chunk) if !chunk.is_empty() => bytes.extend_from_slice(&chunk),
            _ => break,
        }
    }
    cpu.bus.disk_io.cd_quiet = quiet;
    if kind == Read::Opened
        && let Some(sft) = kernel32::sft_of(cpu, handle)
    {
        for (offset, len) in opened_ranges(&bytes) {
            cpu.bus.cd_handle_range(sft, offset, len);
        }
    }
    crate::win32::object::close(cpu, handle);
    Ok(bytes)
}

/// How much a media file's player reads of `file` as it opens it, as
/// byte ranges in the file's order. Of a RIFF file (AVI, WAVE), every
/// chunk but the data it plays: an AVI file's headers and its index at
/// the end (`idx1`), which AVIFile reads at the open, without the `movi`
/// list's frames; a WAVE file's format, without its samples. Of another
/// format (MPEG), whose player finds the streams at the start and the
/// length at the end, the first and the last `MEDIA_PROBE` bytes.
pub fn opened_ranges(file: &[u8]) -> Vec<(u64, u32)> {
    const MEDIA_PROBE: usize = 64 * 1024;
    let len = file.len();
    if len < 12 || &file[..4] != b"RIFF" {
        if len <= 2 * MEDIA_PROBE {
            return vec![(0, len as u32)];
        }
        return vec![
            (0, MEDIA_PROBE as u32),
            ((len - MEDIA_PROBE) as u64, MEDIA_PROBE as u32),
        ];
    }
    let mut ranges: Vec<(u64, u32)> = vec![(0, 12)];
    let mut add = |at: usize, n: usize| match ranges.last_mut() {
        Some(last) if last.0 as usize + last.1 as usize == at => last.1 += n as u32,
        _ => ranges.push((at as u64, n as u32)),
    };
    let mut at = 12;
    while at + 8 <= len {
        let id = &file[at..at + 4];
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = (at + 8).saturating_add(size).saturating_add(size & 1).min(len);
        let movi = id == b"LIST" && file.get(at + 8..at + 12) == Some(b"movi");
        // The chunk's header (and the list's type) of the data that
        // plays; all of any other chunk.
        let read = match (id == b"data", movi) {
            (true, _) => 8,
            (_, true) => 12,
            _ => end - at,
        };
        add(at, read.min(end - at));
        at = end;
    }
    ranges
}

/// A file's picture decoder, made for its format when the first frame
/// is asked for. A copy is empty, as one after a restore is.
#[derive(Default)]
pub enum Pictures {
    #[default]
    None,
    Mpeg(Box<mpeg::Pictures>),
    Avi(avi::Pictures),
}

impl Clone for Pictures {
    fn clone(&self) -> Pictures {
        Pictures::None
    }
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Pictures::None => f.write_str("Pictures(None)"),
            Pictures::Mpeg(p) => p.fmt(f),
            Pictures::Avi(p) => p.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A RIFF chunk `id` holding `data`.
    fn chunk(id: &[u8], data: &[u8]) -> Vec<u8> {
        let mut c = id.to_vec();
        c.extend((data.len() as u32).to_le_bytes());
        c.extend(data);
        if data.len() % 2 == 1 {
            c.push(0);
        }
        c
    }

    fn riff(kind: &[u8], chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut file = b"RIFF".to_vec();
        file.extend((body.len() as u32 + 4).to_le_bytes());
        file.extend(kind);
        file.extend(body);
        file
    }

    /// A graph's device (MPEGVideo) plays an MP3 file and a WAV file, which
    /// AVIVideo doesn't. Both were refused, and a program's MP3 music, as
    /// Soldiers of Anarchy's, stayed silent.
    #[cfg(feature = "cdaudio")]
    #[test]
    fn a_graph_plays_mp3_and_wav_files() {
        let mp3 = include_bytes!("../../../../tests/common/cdimage/audio/tone.mp3");
        let wav = include_bytes!("../../../../tests/common/cdimage/audio/tone.wav");
        for file in [&mp3[..], &wav[..]] {
            let m = Media::parse(file, true).expect("a file it plays");
            let (format, data) = m.audio.expect("its sound");
            assert_eq!((format.rate, format.bits), (44100, 16));
            assert!(data.iter().any(|&b| b != 0));
            assert!(Media::parse(file, false).is_none());
        }
    }

    #[test]
    fn an_avi_file_is_opened_without_its_frames() {
        let hdrl = chunk(b"LIST", &[b"hdrl".as_slice(), &[0; 100]].concat());
        let movi = chunk(b"LIST", &[b"movi".as_slice(), &[0; 5000]].concat());
        let idx1 = chunk(b"idx1", &[0; 64]);
        let file = riff(b"AVI ", &[hdrl.clone(), movi.clone(), idx1.clone()]);
        let movi_at = 12 + hdrl.len();
        let idx1_at = movi_at + movi.len();
        assert_eq!(
            opened_ranges(&file),
            vec![(0, movi_at as u32 + 12), (idx1_at as u64, idx1.len() as u32)]
        );
    }

    #[test]
    fn a_wave_file_is_opened_without_its_samples() {
        let fmt = chunk(b"fmt ", &[0; 16]);
        let data = chunk(b"data", &[0x80; 9999]);
        let file = riff(b"WAVE", &[fmt.clone(), data]);
        assert_eq!(opened_ranges(&file), vec![(0, 12 + fmt.len() as u32 + 8)]);
    }

    #[test]
    fn another_file_is_opened_at_its_start_and_its_end() {
        assert_eq!(opened_ranges(&[0; 1000]), vec![(0, 1000)]);
        let file = vec![0; 1 << 20];
        assert_eq!(
            opened_ranges(&file),
            vec![(0, 0x10000), ((1 << 20) - 0x10000, 0x10000)]
        );
    }

    fn media(rate: (u32, u32), frames: u32) -> Media {
        Media {
            frames,
            rate,
            ..Media::default()
        }
    }

    #[test]
    fn a_frame_shows_from_the_millisecond_it_starts_in() {
        // 15 a second (Fields of Fire's films), NTSC's 29.97 and a whole
        // 25: each frame shows at its own millisecond and not before.
        for rate in [(15, 1), (30000, 1001), (25, 1)] {
            let m = media(rate, 400);
            for n in 1..400 {
                let at = m.frame_shown_ms(n);
                assert_eq!(m.frame_at(at as u64), n, "{rate:?} frame {n}");
                assert_eq!(m.frame_at(at as u64 - 1), n - 1, "{rate:?} frame {n}");
            }
        }
    }

    #[test]
    fn a_frame_starts_rounded_down_and_shows_rounded_up() {
        let m = media((15, 1), 136);
        assert_eq!((m.frame_ms(1), m.frame_shown_ms(1)), (66, 67));
        assert_eq!((m.frame_ms(3), m.frame_shown_ms(3)), (200, 200));
        assert_eq!(m.length_ms(), 9066);
    }

    #[test]
    fn the_end_in_frames_is_the_length() {
        // 136 frames at 15 a second end at 9066.67 ms: a seek to frame
        // 136 is the length, 9066, which is in range, and frame 137 is
        // past it.
        let m = media((15, 1), 136);
        assert_eq!(m.frames_to_ms(135), m.frame_shown_ms(135));
        assert_eq!(m.frames_to_ms(136), m.length_ms());
        assert!(m.frames_to_ms(137) > m.length_ms());
    }
}

impl Pictures {
    /// The frame `n` of a Cinepak movie as iccvid.dll decodes it to 8
    /// bits, at `zoom` times the size: rows of indexes of the codec's
    /// palette from the top. None for another movie.
    pub fn cinepak_8(&mut self, media: &Media, n: u32, zoom: u32) -> Option<Vec<u8>> {
        let Kind::Avi(v) = &media.video else {
            return None;
        };
        if !matches!(self, Pictures::Avi(_)) {
            *self = Pictures::Avi(avi::Pictures::default());
        }
        let Pictures::Avi(p) = self else {
            return None;
        };
        p.cinepak_8(v, (media.width, media.height), n, zoom)
    }

    /// The frame `n` of `media` as rows of 24-bit pixels from the top,
    /// `stride` bytes each, in a DIB's order: blue, green, red.
    pub fn rows(&mut self, media: &Media, n: u32, stride: usize) -> Option<Vec<u8>> {
        self.rows_for(media, n, stride, false)
    }

    /// `rows`, of a picture that goes to a YUV output if `yuv`: there an
    /// Indeo 5 film's transparent pixels don't take their colour.
    pub fn rows_for(
        &mut self,
        media: &Media,
        n: u32,
        stride: usize,
        yuv: bool,
    ) -> Option<Vec<u8>> {
        match &media.video {
            Kind::None => None,
            Kind::Mpeg(v) => {
                if !matches!(self, Pictures::Mpeg(_)) {
                    *self = Pictures::Mpeg(Box::default());
                }
                let Pictures::Mpeg(p) = self else {
                    return None;
                };
                let size = (media.width as usize, media.height as usize);
                p.frame(v, n).map(|f| mpeg::bgr_rows(f, size, stride))
            }
            Kind::Avi(v) => {
                if !matches!(self, Pictures::Avi(p) if p.whole() == yuv) {
                    *self = Pictures::Avi(avi::Pictures::new(yuv));
                }
                let Pictures::Avi(p) = self else {
                    return None;
                };
                p.frame(v, (media.width, media.height), n)
                    .map(<[u8]>::to_vec)
            }
        }
    }
}
