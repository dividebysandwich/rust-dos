//! The video decompressors Video for Windows has: Indeo Video 3 (IV31,
//! IV32) and Indeo Video 5 (IV50), decoded by the `oxideav-indeo` crate,
//! Indeo Video Interactive 4 (IV41, indeo4/), Cinepak (CVID,
//! `iccvid.dll`, cinepak.rs) and Microsoft Video 1 (MSVC or CRAM,
//! `msvidc32.dll`, msvideo1.rs). Windows 98 SE installs codecs for all of
//! them but Indeo 4 (`INSTALLED`). A picture comes out as what
//! ICDecompress gives for a BI_RGB output of 24 bits: a bottom-up DIB. An
//! Indeo 5 movie with transparency has the stream's transparency colour in
//! its transparent pixels, for the program to key out.
//!
//! A save state doesn't keep a decoder's picture: a copy of a decoder
//! is empty, as one after a restore is, and its owner starts it again.

use super::msvideo1;
use crate::win32::gdi32::surface::dib_stride;
use oxideav_indeo::indeo3::{FrameHeader, Indeo3PictureDecoder};
use oxideav_indeo::indeo5::{Iv50Decoder, MAX_PICTURE_PIXELS};

const IV31: u32 = u32::from_le_bytes(*b"IV31");
const IV32: u32 = u32::from_le_bytes(*b"IV32");
const IV50: u32 = u32::from_le_bytes(*b"IV50");
const IV41: u32 = u32::from_le_bytes(*b"IV41");
const CVID: u32 = u32::from_le_bytes(*b"CVID");
const MSVC: u32 = u32::from_le_bytes(*b"MSVC");
const CRAM: u32 = u32::from_le_bytes(*b"CRAM");

/// The largest picture Indeo 3's decoder takes.
const INDEO3_MAX: (u32, u32) = (640, 480);

/// The widest and tallest Cinepak picture decoded. A frame's header gives
/// its size in 16 bits, and the decoder makes a picture of that size, so
/// a damaged header could ask for gigabytes.
const CINEPAK_MAX: u32 = 4096;

/// The decompressors installed: those of Windows 98 SE's SYSTEM.INI
/// [drivers32] (`VIDC.<FourCC>=<driver>`) that this module decodes, with
/// the FourCC in lower case as programs write it and the driver's file.
/// Windows 98 SE also lists VDOM, MRLE, M261 and M263
/// (fixtures/probe-media-resources), which no decoder here takes, so a
/// program that finds a codec in this list can play it. IV41 isn't in
/// Windows 98 SE's list: its system directory has IR41_32.AX, but
/// neither [drivers32], the registry nor ICInfo's list names it. It is
/// here as if a game's setup had installed it: Age of Empires asks for
/// it before it plays a movie. `Codec::new` and `supported` take each of
/// them.
pub const INSTALLED: &[(&[u8; 4], &str)] = &[
    (b"cvid", "iccvid.dll"),
    (b"iv31", "ir32_32.dll"),
    (b"iv32", "ir32_32.dll"),
    (b"iv41", "ir41_32.ax"),
    (b"iv50", "ir50_32.dll"),
    (b"msvc", "msvidc32.dll"),
];

/// BITMAPINFOHEADER's size.
pub const HEADER: usize = 40;

/// What a decoder needs of a stream's BITMAPINFO.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// biCompression, the FourCC.
    pub compression: u32,
    pub width: u32,
    pub height: u32,
    pub bits: u16,
    /// The colours of a format of 8 bits or fewer, as blue, green and
    /// red.
    pub palette: Vec<[u8; 3]>,
}

impl Format {
    /// The format a BITMAPINFO's bytes give: its BITMAPINFOHEADER, then
    /// for 8 bits or fewer its colours, as many of them as `info` holds.
    /// None if the header is cut short.
    pub fn parse(info: &[u8]) -> Option<Format> {
        let header: &[u8; HEADER] = info.get(..HEADER)?.try_into().ok()?;
        let le32 = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        let palette = info
            .get(colours_at(header)..)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .take(colours(header))
            .map(|&[b, g, r, _]| [b, g, r])
            .collect();
        Some(Format {
            compression: le32(16),
            width: (le32(4) as i32).unsigned_abs(),
            height: (le32(8) as i32).unsigned_abs(),
            bits: u16::from_le_bytes([header[14], header[15]]),
            palette,
        })
    }

    /// The bytes of a BITMAPINFO that `parse` reads, by its header: the
    /// header, and the colours of 8 bits or fewer.
    pub fn size(header: &[u8; HEADER]) -> usize {
        colours_at(header) + 4 * colours(header)
    }
}

/// Where a BITMAPINFO's colours start: after its header, whose biSize
/// says how long it is. A biSize past a page is taken as damage.
fn colours_at(header: &[u8; HEADER]) -> usize {
    (u32::from_le_bytes(header[..4].try_into().unwrap()) as usize).clamp(HEADER, 0x1000)
}

/// How many colours a BITMAPINFO of 8 bits or fewer has: biClrUsed, or
/// all the bits can index when that is 0. Up to 256.
fn colours(header: &[u8; HEADER]) -> usize {
    let used = u32::from_le_bytes(header[32..36].try_into().unwrap());
    match u16::from_le_bytes([header[14], header[15]]) {
        9.. => 0,
        bits if used == 0 => 1 << bits,
        _ => used.min(256) as usize,
    }
}

/// The FourCC `compression` in capitals, as ICOpen compares them.
pub fn upper(compression: u32) -> u32 {
    u32::from_le_bytes(compression.to_le_bytes().map(|b| b.to_ascii_uppercase()))
}

/// Whether a codec decompresses a stream of this format.
pub fn supported(format: &Format) -> bool {
    let (width, height) = (format.width, format.height);
    match upper(format.compression) {
        IV31 | IV32 => (1..=INDEO3_MAX.0).contains(&width) && (1..=INDEO3_MAX.1).contains(&height),
        // The decoder refuses a frame of a larger area.
        IV50 => width >= 1 && height >= 1 && width as u64 * height as u64 <= MAX_PICTURE_PIXELS,
        IV41 => (1..=4096).contains(&width) && (1..=4096).contains(&height),
        CVID => (1..=CINEPAK_MAX).contains(&width) && (1..=CINEPAK_MAX).contains(&height),
        MSVC | CRAM => {
            msvideo1::Depth::of(format.bits).is_some()
                && (1..=MS_VIDEO_1_MAX).contains(&width)
                && (1..=MS_VIDEO_1_MAX).contains(&height)
        }
        _ => false,
    }
}

/// The widest and tallest Microsoft Video 1 picture decoded, whose
/// frames don't give a size: the stream's format does.
const MS_VIDEO_1_MAX: u32 = 4096;

enum Decoder {
    /// With what the smooth dither keeps of the last picture it put in
    /// 8 bits.
    Indeo3(Box<Indeo3PictureDecoder>, Box<super::indeo3::Smooth>),
    /// It keeps its picture when a frame fails to decode, but for a
    /// key frame that changes the picture's size, chroma size or bands:
    /// that one clears it until the next key frame decodes.
    /// With the transparency colour (red, green and blue) that its stream
    /// gave last, or black. After a restore it is black until a key frame
    /// has a colour.
    Indeo5(Box<Iv50Decoder>, [u8; 3]),
    Indeo4(Box<super::indeo4::Decoder>),
    Cinepak(Box<super::cinepak::Decoder>),
    MsVideo1(Box<MsVideo1>),
}

impl Decoder {
    fn new(format: &Format) -> Option<Decoder> {
        Some(match upper(format.compression) {
            IV31 | IV32 => Decoder::Indeo3(Box::default(), Box::default()),
            IV50 => Decoder::Indeo5(Box::default(), [0; 3]),
            IV41 => Decoder::Indeo4(Box::new(super::indeo4::Decoder::new())),
            CVID => Decoder::Cinepak(Box::default()),
            MSVC | CRAM => {
                let (width, height) = (format.width, format.height);
                Decoder::MsVideo1(Box::new(MsVideo1 {
                    depth: msvideo1::Depth::of(format.bits)?,
                    width,
                    height,
                    palette: format.palette.clone(),
                    picture: vec![0; dib_size(24, width, height)? as usize],
                }))
            }
            _ => return None,
        })
    }
}

/// A Microsoft Video 1 stream's picture, which each frame draws onto.
struct MsVideo1 {
    depth: msvideo1::Depth,
    width: u32,
    height: u32,
    palette: Vec<[u8; 3]>,
    /// A bottom-up 24-bit DIB.
    picture: Vec<u8>,
}

/// A decompressor, or none yet.
#[derive(Default)]
pub struct Codec(Option<Decoder>);

impl Clone for Codec {
    fn clone(&self) -> Codec {
        Codec(None)
    }
}

impl std::fmt::Debug for Codec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Some(Decoder::Indeo3(..)) => "Codec(Indeo 3)",
            Some(Decoder::Indeo5(..)) => "Codec(Indeo 5)",
            Some(Decoder::Indeo4(_)) => "Codec(Indeo 4)",
            Some(Decoder::Cinepak(_)) => "Codec(Cinepak)",
            Some(Decoder::MsVideo1(_)) => "Codec(Microsoft Video 1)",
            None => "Codec(None)",
        })
    }
}

impl Codec {
    /// A new decoder of a stream of `format`, or an empty Codec without
    /// one.
    pub fn new(format: &Format) -> Codec {
        Codec(supported(format).then(|| Decoder::new(format)).flatten())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// The length of the frame that starts with `head`, from its own
    /// header, for a codec whose driver reads the frame to there: Windows
    /// 98 SE's Cinepak reads a frame to the 24-bit length in its first
    /// four bytes, whatever the input format's biSizeImage says
    /// (fixtures/probe-cinepak-size-image). None for the others.
    pub fn own_length(&self, head: &[u8]) -> Option<usize> {
        match (&self.0, head) {
            (Some(Decoder::Cinepak(_)), [_, a, b, c, ..]) => {
                Some(usize::from(*a) << 16 | usize::from(*b) << 8 | usize::from(*c))
            }
            _ => None,
        }
    }

    /// Takes the colours and depth of `format`, a stream of the same
    /// codec and size as the decoder's, for the frames that follow. Only
    /// Microsoft Video 1 reads them: an 8-bit stream's frames are
    /// palette indexes, so another film of the same size drawn through
    /// one DrawDib handle needs its own colours.
    pub fn follow(&mut self, format: &Format) {
        if let Some(Decoder::MsVideo1(d)) = &mut self.0
            && let Some(depth) = msvideo1::Depth::of(format.bits)
        {
            d.depth = depth;
            if d.palette != format.palette {
                d.palette.clone_from(&format.palette);
            }
        }
    }

    /// Decompress one frame. After an error the picture stays the one
    /// before, but for Cinepak's, Microsoft Video 1's and one case of
    /// Indeo 5's: a Cinepak or Video 1 frame that fails partway keeps
    /// the blocks it drew, as FFmpeg's decoders do, and an Indeo 5 key
    /// frame that changes the size, the chroma's size or the bands and
    /// fails leaves no picture.
    pub fn decode(&mut self, frame: &[u8]) -> Result<(), String> {
        match &mut self.0 {
            Some(Decoder::Indeo3(d, _)) => {
                // The crate takes a NULL frame as a repeat once a frame
                // has passed its header checks, and panics when that
                // frame then failed and there is no picture to repeat.
                if d.previous().is_none()
                    && FrameHeader::parse(frame).is_ok_and(|h| h.bitstream.is_null_frame())
                {
                    return Err("a NULL frame with no picture before it".to_string());
                }
                d.decode(frame).map(|_| ()).map_err(|e| format!("{e:?}"))
            }
            Some(Decoder::Indeo5(d, colour)) => {
                d.decode(frame).map_err(|e| e.to_string())?;
                if let Some(given) = d.transparency().and_then(|t| t.colour) {
                    *colour = given;
                }
                Ok(())
            }
            Some(Decoder::Indeo4(d)) => d.decode(frame).map_err(|e| e.to_string()),
            Some(Decoder::Cinepak(d)) => d.decode(frame, CINEPAK_MAX as usize),
            Some(Decoder::MsVideo1(d)) => msvideo1::Target {
                pixels: &mut d.picture,
                width: d.width,
                height: d.height,
                output: msvideo1::Output::Rgb24,
                top_down: false,
            }
            .decode(frame, d.depth, &d.palette),
            None => Err("no decoder".to_string()),
        }
    }

    /// Takes the size of the format that the program decodes from. Indeo 4
    /// refuses a key frame of another size.
    pub fn expect(&mut self, width: u32, height: u32) {
        if let Some(Decoder::Indeo4(d)) = &mut self.0 {
            d.expect(width, height);
        }
    }

    /// What ICDecompress answers for the last frame of an Indeo 4 decoder
    /// that has given a picture: 0 for one that gave another, else
    /// ir41_32.ax's code. None for another codec, and before any picture,
    /// as after a restore.
    pub fn indeo_4_answer(&self) -> Option<i32> {
        match &self.0 {
            Some(Decoder::Indeo4(d)) => d.picture().map(|_| d.answer()),
            _ => None,
        }
    }

    /// The last picture of a Cinepak decoder as iccvid.dll gives it in 8
    /// bits, `zoom` times the size `width` by `height` (1 or 2): rows of
    /// indexes of `cinepak::palette_8` from the top. None for another
    /// codec, a picture of another size or another zoom.
    pub fn indexes_8(&self, width: u32, height: u32, zoom: u32) -> Option<Vec<u8>> {
        match self.0.as_ref()? {
            Decoder::Cinepak(d) => d.indexes(width as usize, height as usize, zoom as usize),
            _ => None,
        }
    }

    /// The last picture of an Indeo 3 decoder as ir32_32.dll gives it in
    /// 8 bits, `zoom` times its size (1 or 2): rows of indexes of its own
    /// palette from the top, by its own dither (`indeo3::indexes`), or by
    /// error diffusion with `smooth` (`indeo3::smooth_indexes`). None for
    /// another codec, a picture of another size, or a luma plane smaller
    /// than it needs (as `yuv_dib` refuses one).
    pub fn indeo_3_indexes(
        &mut self,
        width: u32,
        height: u32,
        zoom: u32,
        smooth: bool,
    ) -> Option<Vec<u8>> {
        match self.0.as_mut()? {
            Decoder::Indeo3(d, last) => {
                let p = d.previous()?;
                let pixels = width as usize * height as usize;
                if (p.width, p.height) != (width, height) || p.luma.len() < pixels {
                    return None;
                }
                let planes = (&p.luma[..], &p.chroma_u[..], &p.chroma_v[..]);
                let size = (width as usize, height as usize);
                let (chroma_width, zoom) = (p.chroma_width as usize, zoom as usize);
                Some(if smooth {
                    super::indeo3::smooth_indexes(planes, size, chroma_width, zoom, last)
                } else {
                    super::indeo3::indexes(planes, size, chroma_width, zoom)
                })
            }
            _ => None,
        }
    }

    /// The last picture of an Indeo 5 decoder as ir50_32.dll gives it
    /// in 8 bits, `zoom` times its size: rows of indexes of its own
    /// palette from the top (`indeo5`). None for another codec or a
    /// picture of another size.
    pub fn indeo_5_indexes(&self, width: u32, height: u32, zoom: u32) -> Option<Vec<u8>> {
        match self.0.as_ref()? {
            Decoder::Indeo5(d, _) => {
                let (y, u, v) = (d.y()?, d.u()?, d.v()?);
                if (y.width, y.height) != (width as usize, height as usize) {
                    return None;
                }
                fn plane<'a>(p: &oxideav_indeo::indeo5::Iv50Plane<'a>) -> super::indeo5::Plane<'a> {
                    (p.data, p.width, p.height, p.stride)
                }
                let planes = [plane(&y), plane(&u), plane(&v)];
                let ratio = d.chroma_ratio()?;
                Some(super::indeo5::indexes(planes, ratio, zoom as usize))
            }
            _ => None,
        }
    }

    /// The transparency of the last picture of an Indeo 5 decoder, if it
    /// is `width` by `height` and has one: its colour (red, green and blue)
    /// and which pixels are transparent, from the top left row by row.
    /// A key frame without a colour leaves the one before it, as
    /// ir50_32.dll does (fixtures/probe-indeo5-transparent).
    pub fn indeo_5_transparency(&self, width: u32, height: u32) -> Option<([u8; 3], Vec<bool>)> {
        let Decoder::Indeo5(d, colour) = self.0.as_ref()? else {
            return None;
        };
        let t = d.transparency()?;
        if (t.mask.width, t.mask.height) != (width as usize, height as usize) {
            return None;
        }
        let mask = (0..t.mask.height).flat_map(|y| t.mask.row(y).iter().map(|&o| o == 0));
        Some((*colour, mask.collect()))
    }

    /// The last picture of an Indeo 4 decoder as ir41.dll gives it in 8
    /// bits, `zoom` times its size: rows of indexes from the top, of its
    /// own palette (`indeo4::palette`), or dithered to the one a program
    /// gave it (`given`). None for another codec or a picture of another
    /// size. Its transparent pixels take the colour of the palette
    /// nearest to their own (`picture`): ir41_32.dll (4.11.15.86) gives
    /// index 253 (magenta) of its own palette to those of Civilization
    /// II's heralds, and the nearest of a palette the program gave it.
    pub fn indeo_4_indexes(
        &self,
        width: u32,
        height: u32,
        zoom: u32,
        given: Option<&super::indeo4::palette::Dither>,
    ) -> Option<Vec<u8>> {
        match self.0.as_ref()? {
            Decoder::Indeo4(d) => {
                let p = d.picture()?;
                if (p.width, p.height) != (width as usize, height as usize) {
                    return None;
                }
                let mut indexes = match given {
                    Some(dither) => super::indeo4::palette::dithered(p, zoom as usize, dither),
                    None => super::indeo4::palette::indexes(p, zoom as usize),
                };
                if let Some(super::indeo4::Transparency {
                    mask,
                    colour: Some(colour),
                }) = &p.transparency
                {
                    let own = given.is_none().then(|| {
                        super::indeo4::palette::palette_8(crate::win32::gdi32::static_colors())
                    });
                    let palette = given.map_or_else(|| &own.as_ref().unwrap()[..], |d| d.colours());
                    let index = nearest(palette, *colour);
                    let (w, z) = (p.width, zoom.max(1) as usize);
                    for (i, o) in indexes.iter_mut().enumerate() {
                        let (row, column) = (i / (w * z), i % (w * z));
                        if mask[row / z * w + column / z] {
                            *o = index;
                        }
                    }
                }
                Some(indexes)
            }
            _ => None,
        }
    }

    /// Which pixels of the last picture, of `width` by `height`, are
    /// transparent, from the top left row by row: those of an Indeo 4
    /// frame with a transparency plane.
    pub fn transparent(&self, width: u32, height: u32) -> Option<&[bool]> {
        match self.0.as_ref()? {
            Decoder::Indeo4(d) => {
                let p = d.picture()?;
                let mask = &p.transparency.as_ref()?.mask;
                let size = (width as usize, height as usize);
                ((p.width, p.height) == size).then_some(mask.as_slice())
            }
            _ => None,
        }
    }

    /// The last picture as a bottom-up 24-bit DIB, if it is `width` by
    /// `height`.
    pub fn picture(&self, width: u32, height: u32) -> Option<Vec<u8>> {
        let mut dib = self.whole_picture(width, height)?;
        if let Some((colour, mask)) = self.indeo_5_transparency(width, height) {
            fill_transparent(&mut dib, colour, &mask, width as usize);
        }
        Some(dib)
    }

    /// `picture`, but with an Indeo 5 stream's transparent pixels as the
    /// picture has them. ir50_32.dll gives them so in its YUV outputs
    /// (fixtures/probe-indeo5-transparent).
    pub fn whole_picture(&self, width: u32, height: u32) -> Option<Vec<u8>> {
        let size = (width as usize, height as usize);
        match self.0.as_ref()? {
            Decoder::Indeo3(d, _) => {
                let p = d.previous()?;
                if (p.width, p.height) != (width, height) {
                    return None;
                }
                let (w, cw) = (width as usize, p.chroma_width as usize);
                let planes = [(&p.luma[..], w), (&p.chroma_u, cw), (&p.chroma_v, cw)];
                yuv_dib(planes, size, 4)
            }
            Decoder::Indeo5(d, _) => {
                let (y, u, v) = (d.y()?, d.u()?, d.v()?);
                if (y.width, y.height) != size {
                    return None;
                }
                let planes = [(y.data, y.stride), (u.data, u.stride), (v.data, v.stride)];
                yuv_dib(planes, size, d.chroma_ratio()?)
            }
            Decoder::Indeo4(d) => {
                let p = d.picture()?;
                if (p.width, p.height) != size {
                    return None;
                }
                let cw = p.chroma_width();
                let mut dib = yuv_dib([(&p.y, p.width), (&p.u, cw), (&p.v, cw)], size, 4)?;
                // ir41_32.dll (4.11.15.86) gives transparent pixels the
                // plane's colour, unless the program told it to leave
                // them alone (`msvfw32`'s ICM_SETSTATE).
                if let Some(super::indeo4::Transparency {
                    mask,
                    colour: Some([r, g, b]),
                }) = &p.transparency
                {
                    fill_transparent(&mut dib, [*r, *g, *b], mask, p.width);
                }
                Some(dib)
            }
            Decoder::Cinepak(d) => {
                // A frame is coded in blocks of 4 by 4 pixels, so a movie
                // whose size isn't a multiple of 4 is coded larger. The
                // picture is the top left of it, as FFmpeg's decoder
                // gives, which goes by the stream's size too.
                let (w, h) = d.size();
                (w >= width as usize && h >= height as usize).then(|| cinepak_dib(d, width, height))
            }
            Decoder::MsVideo1(d) => {
                ((d.width, d.height) == (width, height)).then(|| d.picture.clone())
            }
        }
    }
}

/// Give the transparent pixels of a bottom-up 24-bit DIB of `width` the
/// colour of the stream (red, green and blue). `mask` has a flag for each
/// pixel, from the top left row by row. ir50_32.dll does this for an Indeo
/// 5 stream, with black if it has no colour
/// (fixtures/probe-indeo5-transparent), and the program keys the colour
/// out, as Rent-A-Hero does.
fn fill_transparent(dib: &mut [u8], [r, g, b]: [u8; 3], mask: &[bool], width: usize) {
    let stride = dib_stride(width as i32, 24);
    let rows = mask.chunks(width.max(1));
    for (row, mask) in dib.chunks_exact_mut(stride).rev().zip(rows) {
        for (pixel, &transparent) in row.as_chunks_mut::<3>().0.iter_mut().zip(mask) {
            if transparent {
                *pixel = [b, g, r];
            }
        }
    }
}

/// The index of the colour of `palette` (COLORREFs) nearest to
/// `colour` (red, green and blue), the first of those as near.
pub(super) fn nearest(palette: &[u32], [r, g, b]: [u8; 3]) -> u8 {
    let distance = |c: &u32| {
        let [cr, cg, cb, _] = c.to_le_bytes().map(i32::from);
        let [dr, dg, db] = [cr - i32::from(r), cg - i32::from(g), cb - i32::from(b)];
        dr * dr + dg * dg + db * db
    };
    (0..palette.len())
        .min_by_key(|&i| distance(&palette[i]))
        .unwrap_or(0) as u8
}

/// The top left `width` by `height` of a Cinepak picture, as a DIB.
fn cinepak_dib(d: &super::cinepak::Decoder, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let stride = dib_stride(width as i32, 24);
    let mut out = vec![0; stride * h];
    for y in 0..h {
        let row = out[(h - 1 - y) * stride..][..w * 3].as_chunks_mut::<3>().0;
        for (o, [r, g, b]) in row.iter_mut().zip(d.row(y)) {
            *o = [b, g, r];
        }
    }
    out
}

/// The bytes of the rows of a DIB, which a file or a program can size so
/// that they don't fit 32 bits: None then.
pub fn dib_size(bits: u16, width: u32, height: u32) -> Option<u32> {
    let stride = dib_stride(width.try_into().ok()?, bits as u32) as u64;
    stride.checked_mul(height as u64)?.try_into().ok()
}

/// BT.601 limited range to RGB, in 16.16 fixed point.
const CY: i32 = 76309; // 255 / 219
const CRV: i32 = 104597; // 1.402 * 255 / 224
const CGU: i32 = 25675; // 0.344136 * 255 / 224
const CGV: i32 = 53279; // 0.714136 * 255 / 224
const CBU: i32 = 132201; // 1.772 * 255 / 224

/// One pixel in a DIB's order: blue, green, red.
#[inline]
pub fn bgr(y: u8, u: u8, v: u8) -> [u8; 3] {
    let (u, v) = (u as i32 - 128, v as i32 - 128);
    let l = CY * (y as i32 - 16) + (1 << 15);
    let r = (l + CRV * v) >> 16;
    let g = (l - CGU * u - CGV * v) >> 16;
    let b = (l + CBU * u) >> 16;
    [b, g, r].map(|c| c.clamp(0, 255) as u8)
}

/// A picture of Indeo 3, 4 or 5 as a DIB, from its luma, U and V planes:
/// each is its bytes and the distance between its rows. Each chroma
/// sample colours a block of `ratio` by `ratio` pixels: 4 for YVU9, and 2
/// in an Indeo 5 stream with half-size chroma. None if a plane is smaller
/// than a picture of `w` by `h` needs.
fn yuv_dib(planes: [(&[u8], usize); 3], (w, h): (usize, usize), ratio: usize) -> Option<Vec<u8>> {
    let (cw, ch) = (w.div_ceil(ratio), h.div_ceil(ratio));
    let fits = |(data, stride): (&[u8], usize), w: usize, h: usize| {
        h == 0 || (stride >= w && data.len() >= (h - 1) * stride + w)
    };
    let [luma, u, v] = planes;
    if !fits(luma, w, h) || !fits(u, cw, ch) || !fits(v, cw, ch) {
        return None;
    }
    let stride = dib_stride(w as i32, 24);
    let mut out = vec![0; stride * h];
    let shift = ratio.trailing_zeros();
    for y in 0..h {
        let ys = &luma.0[y * luma.1..][..w];
        let us = &u.0[y / ratio * u.1..][..cw];
        let vs = &v.0[y / ratio * v.1..][..cw];
        let row = &mut out[(h - 1 - y) * stride..][..w * 3];
        for (x, (&yv, d)) in ys.iter().zip(row.as_chunks_mut::<3>().0).enumerate() {
            *d = bgr(yv, us[x >> shift], vs[x >> shift]);
        }
    }
    Some(out)
}

/// What Windows 98 SE's iccvid.dll gave for Cinepak streams of 8 bits
/// and of 24 (#681): the output of the probe
/// `tests/win32/data/win98-cinepak-8bit.c`, and its frames and formats.
#[cfg(test)]
pub mod iccvid_probe {
    use super::{CVID, Format};

    /// The probe's output, with LF line ends.
    const RESULTS: &str = include_str!("../../../tests/win32/data/win98-cinepak-8bit.txt");

    pub const WIDTH: u32 = 16;
    pub const HEIGHT: u32 = 4;

    /// The probe's grey V1 codebook: four samples an entry.
    #[rustfmt::skip]
    pub const GREY: [u8; 16] = [
        5, 17, 40, 41,
        100, 101, 102, 103,
        200, 201, 250, 255,
        0, 64, 128, 192,
    ];

    /// The probe's colour V1 codebook: four luma samples, then the blue
    /// and red chroma, an entry. Entries 2 and 3 put red or blue far
    /// outside 0 to 255, where iccvid.dll doesn't clamp (#2616).
    #[rustfmt::skip]
    pub const COLOUR: [u8; 24] = [
        5, 17, 40, 41, 0, 0,
        100, 101, 102, 103, 0x20, 0xE0,
        200, 201, 250, 255, 0xC0, 0x30,
        0, 64, 128, 192, 0x7F, 0x80,
    ];

    /// The probe's key frame of one strip, `WIDTH` by `HEIGHT`: the V1
    /// codebook chunk `id` of `book`, then a chunk 0x32 whose block k
    /// takes entry k.
    pub fn frame(id: u8, book: &[u8]) -> Vec<u8> {
        let sized = |id: u8, body: &[u8]| {
            let mut out = vec![id];
            out.extend_from_slice(&(4 + body.len() as u32).to_be_bytes()[1..]);
            out.extend_from_slice(body);
            out
        };
        let blocks = sized(0x32, &[0, 1, 2, 3]);
        let mut strip = vec![0, 0, 0, 0, 0, HEIGHT as u8, 0, WIDTH as u8];
        strip.extend(sized(id, book));
        strip.extend(blocks);
        let mut frame = vec![0, WIDTH as u8, 0, HEIGHT as u8, 0, 1];
        frame.extend(sized(0x10, &strip));
        sized(0, &frame)
    }

    /// The probe's stream of 8 bits: its palette's colour i is red i,
    /// green 255 - i and blue 7 i, none of them grey (colour 0 is
    /// green).
    pub fn format_8() -> Format {
        Format {
            compression: CVID,
            width: WIDTH,
            height: HEIGHT,
            bits: 8,
            palette: (0..=255u8)
                .map(|i| [i.wrapping_mul(7), 255 - i, i])
                .collect(),
        }
    }

    /// The probe's stream of 24 bits.
    pub fn format_24() -> Format {
        Format {
            bits: 24,
            palette: Vec::new(),
            ..format_8()
        }
    }

    /// The indented lines after the probe's line that starts with
    /// `title`.
    fn section(title: &str) -> impl Iterator<Item = &'static str> {
        let mut lines = RESULTS.lines().skip_while(move |l| !l.starts_with(title));
        assert!(lines.next().is_some(), "no {title} in the results");
        lines.take_while(|l| l.starts_with(' '))
    }

    /// The three bytes the probe printed as six hex digits, in the
    /// order printed: red first for a colour of a palette, blue first
    /// for a pixel of a 24-bit DIB.
    fn hex(t: &str) -> [u8; 3] {
        let b = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).unwrap();
        [b(0), b(2), b(4)]
    }

    /// The DIB the probe printed under `title`, such as "in8 grey to
    /// 24": its rows, bottom-up, without padding (the rows of 16 pixels
    /// need none). A 24-bit pixel is printed as its bytes, blue first.
    pub fn picture(title: &str) -> Vec<u8> {
        section(title)
            .filter_map(|l| l.trim().strip_prefix("row "))
            .flat_map(|l| l.split_once(':').unwrap().1.split_whitespace())
            .flat_map(|t| match t.len() {
                6 => hex(t).to_vec(),
                _ => vec![t.parse().unwrap()],
            })
            .collect()
    }

    /// The colours the probe printed under `title`, such as "in8:
    /// get_palette", as COLORREFs.
    pub fn palette(title: &str) -> Vec<u32> {
        section(title)
            .filter_map(|l| l.trim().strip_prefix("pal "))
            .flat_map(|l| l.split_once(':').unwrap().1.split_whitespace())
            .map(|t| {
                let [r, g, b] = hex(t);
                u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 24-bit stream of `compression` and this size.
    fn format(compression: u32, width: u32, height: u32) -> Format {
        Format {
            compression,
            width,
            height,
            bits: 24,
            palette: Vec::new(),
        }
    }

    #[test]
    fn yvu9_rows_go_bottom_up_with_padding() {
        // Two rows of 2 pixels, white then black, in a plane whose rows
        // are 3 apart. Chroma of 128 is grey.
        let luma: (&[u8], usize) = (&[235, 235, 99, 16, 16, 99], 3);
        let chroma: (&[u8], usize) = (&[128], 1);
        let dib = yuv_dib([luma, chroma, chroma], (2, 2), 4).unwrap();
        assert_eq!(
            dib,
            [0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0]
        );
        // A picture larger than its planes has no DIB.
        assert!(yuv_dib([luma, chroma, chroma], (4, 2), 4).is_none());
        assert!(yuv_dib([luma, chroma, chroma], (2, 8), 4).is_none());
    }

    /// An Indeo 5 key frame of 16 by 16 with half-size chroma, whose
    /// planes are four flat blocks each. Each quarter of the picture has
    /// the colours of its own blocks, in 24 bits and in 8.
    #[test]
    fn half_size_chroma_reaches_the_pictures() {
        const FRAME: [u8; 53] = [
            31, 0, 2, 120, 8, 0, 1, 0, 2, 0, 0, 16, 0, 0, 0, 0, 254, 47, 0, 0, 0, 30, 46, 44, 149,
            128, 0, 0, 0, 254, 47, 0, 0, 0, 30, 137, 128, 4, 66, 2, 0, 0, 254, 47, 0, 0, 0, 30, 40,
            40, 157, 144, 0,
        ];
        let mut codec = Codec::new(&format(IV50, 16, 16));
        codec.decode(&FRAME).unwrap();
        let dib = codec.picture(16, 16).unwrap();
        let indexes = codec.indeo_5_indexes(16, 16, 1).unwrap();
        let Some(Decoder::Indeo5(d, _)) = &codec.0 else {
            unreachable!()
        };
        let planes = [d.y().unwrap(), d.u().unwrap(), d.v().unwrap()];
        let mut colours = std::collections::HashSet::new();
        for (left, top) in [(0, 0), (8, 0), (0, 8), (8, 8)] {
            let at = |p: usize, of: usize| planes[p].row(top / of)[left / of];
            let (y, u, v) = (at(0, 1), at(1, 2), at(2, 2));
            colours.insert((u, v));
            let flat = [([y; 64], 8), ([u; 64], 2), ([v; 64], 2)];
            let flat = [0, 1, 2].map(|i| (&flat[i].0[..], flat[i].1, flat[i].1, flat[i].1));
            let quarter = super::super::indeo5::indexes(flat, 4, 1);
            for y_in in 0..7 {
                for x_in in 0..7 {
                    let (x, row) = (left + x_in, top + y_in);
                    let from = (15 - row) * 48 + 3 * x;
                    assert_eq!(dib[from..from + 3], bgr(y, u, v), "{x}, {row}");
                    let index = indexes[row * 16 + x];
                    assert_eq!(index, quarter[y_in * 8 + x_in], "{x}, {row}");
                }
            }
        }
        assert_eq!(colours.len(), 4, "the quarters differ");
    }

    /// Four chroma samples colour the quarters of a 4 by 4 picture where
    /// the stream has half-size chroma, and the first one all of it where
    /// it has a quarter.
    #[test]
    fn each_chroma_sample_colours_its_own_block() {
        let luma = [128; 16];
        let (u, v) = ([128, 90, 160, 200], [128, 200, 90, 60]);
        let planes = [(&luma[..], 4), (&u[..], 2), (&v[..], 2)];
        for (ratio, sample) in [(2, [0, 1, 2, 3]), (4, [0; 4])] {
            let dib = yuv_dib(planes, (4, 4), ratio).unwrap();
            for y in 0..4 {
                for x in 0..4 {
                    let i = sample[y / 2 * 2 + x / 2];
                    let at = (3 - y) * 12 + 3 * x;
                    assert_eq!(dib[at..at + 3], bgr(128, u[i], v[i]), "{ratio}: {x}, {y}");
                }
            }
        }
    }

    /// An Indeo 4 codec showing a grey picture of 8 by 2 whose pixels
    /// 1 and 10 (the second of the top row and the third of the bottom
    /// one) are transparent, in the colour of Civilization II's heralds'
    /// planes. The rows differ, so a mask turned upside down or shifted
    /// doesn't pass for the right one.
    fn transparent_indeo_4() -> Codec {
        let mut mask = vec![false; 16];
        mask[1] = true;
        mask[10] = true;
        let picture = super::super::indeo4::Picture {
            width: 8,
            height: 2,
            y: vec![128; 16],
            u: vec![128; 2],
            v: vec![128; 2],
            transparency: Some(super::super::indeo4::Transparency {
                mask,
                colour: Some([255, 39, 251]),
            }),
        };
        let decoder = super::super::indeo4::Decoder::showing(picture);
        Codec(Some(Decoder::Indeo4(Box::new(decoder))))
    }

    /// ir41_32.dll (4.11.15.86), not told to leave transparent pixels
    /// alone, gives them the plane's colour: FB 27 FF in 24 bits, and
    /// index 253 (the static magenta) of its own palette in 8.
    #[test]
    fn transparent_indeo_4_pixels_take_the_planes_colour() {
        let codec = transparent_indeo_4();
        let dib = codec.picture(8, 2).unwrap();
        // Bottom-up: the second row is first.
        let magenta = [0xFB, 0x27, 0xFF];
        assert_eq!(dib[6..9], magenta);
        assert_eq!(dib[24 + 3..24 + 6], magenta);
        for at in [0, 3, 9, 24, 24 + 6] {
            assert_ne!(dib[at..at + 3], magenta, "at {at}");
        }
        let indexes = codec.indeo_4_indexes(8, 2, 1, None).unwrap();
        let transparent: Vec<usize> = (0..16).filter(|&i| indexes[i] == 253).collect();
        assert_eq!(transparent, [1, 10]);
        // Twice the size: each transparent pixel is four.
        let indexes = codec.indeo_4_indexes(8, 2, 2, None).unwrap();
        let transparent: Vec<usize> = (0..64).filter(|&i| indexes[i] == 253).collect();
        assert_eq!(transparent, [2, 3, 18, 19, 36, 37, 52, 53]);
        // In a palette the program gave: the nearest of its colours, a
        // magenta at 7 among greys.
        let mut given: Vec<u32> = (0..256).map(|i| (i as u32 & 0xFC) * 0x01_0101).collect();
        given[7] = 0x00FF_00FF;
        let dither = super::super::indeo4::palette::Dither::new(&given);
        let indexes = codec.indeo_4_indexes(8, 2, 1, Some(&dither)).unwrap();
        assert_eq!([indexes[1], indexes[10]], [7, 7]);
        let mask = codec.transparent(8, 2).unwrap();
        assert_eq!((0..16).filter(|&i| mask[i]).collect::<Vec<_>>(), [1, 10]);
        assert!(codec.transparent(8, 4).is_none());
    }

    #[test]
    fn transparent_pixels_take_the_colour() {
        // Two rows of 3 pixels: the middle of the top row and the left of
        // the bottom row are transparent. The rows go bottom-up, padded to
        // 12 bytes, in blue, green, red.
        let mask = [false, true, false, true, false, false];
        let mut dib = [255; 24];
        fill_transparent(&mut dib, [1, 2, 3], &mask, 3);
        let mut expected = [255; 24];
        expected[..3].copy_from_slice(&[3, 2, 1]);
        expected[15..18].copy_from_slice(&[3, 2, 1]);
        assert_eq!(dib, expected);
    }

    /// An intra frame of a 16 by 8 Indeo 5 movie with transparency,
    /// built bit by bit: one coded macroblock, the colour red 1, green
    /// 2, blue 3, and a run-coded mask whose first two pixels are
    /// transparent and the rest opaque.
    const IV50_TRANSPARENT: [u8; 48] = [
        31, 0, 8, 120, 4, 0, 1, 0, 3, 3, 4, 6, 0, 0, 0, 16, 0, 0, 0, 0, 0, 30, 191, 84, 126, 169,
        252, 119, 249, 128, 0, 1, 1, 1, 0, 0, 0, 128, 0, 64, 0, 112, 224, 14, 0, 2, 254, 5,
    ];

    #[test]
    fn indeo5_pictures_carry_the_transparency_colour() {
        let mut codec = Codec::new(&format(IV50, 16, 8));
        codec.decode(&IV50_TRANSPARENT).unwrap();
        let dib = codec.picture(16, 8).unwrap();
        let plain = codec.whole_picture(16, 8).unwrap();
        // The top row is the DIB's last: its first two pixels take the
        // colour, and every other pixel is the picture's.
        let top = 7 * 48;
        assert_eq!(dib[top..top + 6], [3, 2, 1, 3, 2, 1]);
        assert_ne!(plain[top..top + 3], [3, 2, 1]);
        assert_eq!(dib[..top], plain[..top]);
        assert_eq!(dib[top + 6..], plain[top + 6..]);
    }

    /// Prints a hash of every picture of the first video stream of the
    /// AVI file that RUST_DOS_AVI names, and how many of its chunks gave
    /// one. Two builds that print the same line decode the movie to the
    /// same pictures, which checks a change of a decoder:
    /// `RUST_DOS_AVI=movie.avi cargo test --lib vfw::codec -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore = "needs a movie: set RUST_DOS_AVI"]
    fn hash_of_a_movies_pictures() {
        let path = std::env::var("RUST_DOS_AVI").expect("RUST_DOS_AVI names an AVI file");
        let file = std::fs::read(path).unwrap();
        let bytes = |at: u32, len: u32| file.get(at as usize..)?.get(..len as usize);
        let mut read = |at: u32, len: u32| bytes(at, len).map(<[u8]>::to_vec);
        let avi = crate::win32::vfw::avi::parse(file.len() as u32, &mut read).unwrap();
        let vids = u32::from_le_bytes(*b"vids");
        let video = avi.streams.iter().find(|s| s.kind() == vids).unwrap();
        let format = Format::parse(&video.format).unwrap();
        let (width, height) = (format.width, format.height);
        let mut codec = Codec::new(&format);
        assert!(!codec.is_empty(), "no decoder for the stream");
        // FNV-1a over the DIBs.
        let (mut hash, mut pictures) = (0xcbf2_9ce4_8422_2325u64, 0);
        for chunk in &video.chunks {
            let _ = codec.decode(bytes(chunk.offset, chunk.size).unwrap());
            if let Some(dib) = codec.picture(width, height) {
                pictures += 1;
                for b in dib {
                    hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
        println!(
            "pictures of {} chunks: {pictures}, hash {hash:016x}",
            video.chunks.len()
        );
    }

    #[test]
    fn dib_sizes_pad_rows_and_stop_at_32_bits() {
        assert_eq!(dib_size(24, 2, 3), Some(24));
        assert_eq!(dib_size(16, 3, 2), Some(16));
        assert_eq!(dib_size(32, 640, 480), Some(640 * 480 * 4));
        assert_eq!(dib_size(24, 0x10000, 0x10000), None);
        assert_eq!(dib_size(24, u32::MAX, 1), None);
    }

    /// The headers of an Indeo 3 frame of 64 by 64 with no plane data.
    fn indeo3_frame(flags: u16, data_bits: u32) -> Vec<u8> {
        use oxideav_indeo::indeo3::{
            COMBINED_HEADER_LEN, FRAME_HEADER_LEN, MAGIC_FRMH, REQUIRED_DEC_VERSION,
        };
        let mut frame = vec![0; COMBINED_HEADER_LEN];
        let size = COMBINED_HEADER_LEN as u32;
        frame[8..12].copy_from_slice(&(size ^ MAGIC_FRMH).to_le_bytes());
        frame[12..16].copy_from_slice(&size.to_le_bytes());
        let b = &mut frame[FRAME_HEADER_LEN..];
        b[0..2].copy_from_slice(&REQUIRED_DEC_VERSION.to_le_bytes());
        b[2..4].copy_from_slice(&flags.to_le_bytes());
        b[4..8].copy_from_slice(&data_bits.to_le_bytes());
        b[0x0C..0x0E].copy_from_slice(&64u16.to_le_bytes());
        b[0x0E..0x10].copy_from_slice(&64u16.to_le_bytes());
        // Each plane within the bits the header says there are, and past
        // the end of the frame's bytes.
        for plane in 0..3 {
            b[0x10 + 4 * plane..0x14 + 4 * plane].copy_from_slice(&0x200u32.to_le_bytes());
        }
        frame
    }

    #[test]
    fn a_null_frame_after_a_failed_first_frame_is_refused() {
        const INTRA: u16 = 4;
        let mut codec = Codec::new(&format(IV32, 64, 64));
        assert!(codec.decode(&indeo3_frame(INTRA, 4096)).is_err());
        let null = oxideav_indeo::indeo3::NULL_FRAME_DATA_SIZE_BITS;
        assert!(codec.decode(&indeo3_frame(0, null)).is_err());
        assert!(codec.picture(64, 64).is_none());
    }

    /// An Indeo 3 frame of `width` by 16 whose luma plane is one cell,
    /// `cell` (its mode byte and codes), and whose chroma planes copy
    /// the row above. With `mc`, each plane's leaf takes motion vector
    /// 0 from the previous picture first.
    fn indeo3_coded_frame(number: u32, flags: u16, width: u16, cell: &[u8], mc: bool) -> Vec<u8> {
        use oxideav_indeo::indeo3::{
            BITSTREAM_HEADER_LEN, FRAME_HEADER_LEN, MAGIC_FRMH, REQUIRED_DEC_VERSION,
        };
        // Tree bits, first bit highest: an MC-tree leaf (1) with a
        // vector (1, then the vector's index byte) or without (0); then
        // a VQ-tree leaf (1) with data (1), or null (0) copying the row
        // above (0 0).
        let (luma_tree, chroma_tree) = if mc {
            (vec![0b1111_0000, 0], vec![0b1110_0000, 0])
        } else {
            (vec![0b1011_0000], vec![0b1010_0000])
        };
        // The vector count, then (vertical, horizontal) per vector.
        let vectors: &[u8] = if mc { &[1, 0, 0, 0, 0, 0] } else { &[0; 4] };
        let mut body = Vec::new();
        let mut offsets = [0u32; 3];
        for (plane, offset) in offsets.iter_mut().enumerate() {
            *offset = (BITSTREAM_HEADER_LEN + body.len()) as u32;
            body.extend_from_slice(vectors);
            if plane == 0 {
                body.extend_from_slice(&luma_tree);
                body.extend_from_slice(cell);
            } else {
                body.extend_from_slice(&chroma_tree);
            }
        }
        let size = (FRAME_HEADER_LEN + BITSTREAM_HEADER_LEN + body.len()) as u32;
        let mut frame = Vec::new();
        frame.extend_from_slice(&number.to_le_bytes());
        frame.extend_from_slice(&0u32.to_le_bytes());
        frame.extend_from_slice(&(number ^ size ^ MAGIC_FRMH).to_le_bytes());
        frame.extend_from_slice(&size.to_le_bytes());
        frame.extend_from_slice(&REQUIRED_DEC_VERSION.to_le_bytes());
        frame.extend_from_slice(&flags.to_le_bytes());
        frame.extend_from_slice(&(size * 8).to_le_bytes());
        // cb_offset 0, a reserved byte and the checksum, then the
        // height and the width.
        frame.extend_from_slice(&[0; 4]);
        frame.extend_from_slice(&16u16.to_le_bytes());
        frame.extend_from_slice(&width.to_le_bytes());
        for offset in offsets {
            frame.extend_from_slice(&offset.to_le_bytes());
        }
        // A reserved word, then alt_quant.
        frame.extend_from_slice(&[0; 20]);
        frame.extend_from_slice(&body);
        frame
    }

    /// The luma planes of two frames, intra then inter, whose luma is
    /// one cell `width` by 16: of `modes[0]` coded `intra`, then of
    /// `modes[1]` coded `inter`.
    fn indeo3_lumas(width: u16, modes: [u8; 2], intra: &[u8], inter: &[u8]) -> [Vec<u8>; 2] {
        // Periodic intra and intra; then inter, into the other bank.
        const INTRA: u16 = 0x0005;
        const OTHER_BANK: u16 = 0x0200;
        let mut decoder = oxideav_indeo::indeo3::Indeo3PictureDecoder::new();
        let mut luma = |number, flags, mode, codes: &[u8], mc| {
            let cell = [&[mode], codes].concat();
            let frame = indeo3_coded_frame(number, flags, width, &cell, mc);
            decoder.decode(&frame).unwrap().luma
        };
        [
            luma(0, INTRA, modes[0], intra, false),
            luma(1, OTHER_BANK, modes[1], inter, true),
        ]
    }

    /// Indeo 3's 4 by 8 cells (families C and D, issue 3317) are its 8
    /// by 8 cells (E and F) without the horizontal doubling: a cell 16
    /// wide of C, then of D, gives the pictures of a cell 32 wide of E,
    /// then of F, coded the same, halved. In the C cell, each row pair
    /// holds a code's row and its average with the row above. The
    /// codes are literals, the escapes that fill a block's rows (FF, FE
    /// and FB), and for D, deltas onto the previous picture.
    #[test]
    fn indeo_3_decodes_its_4_by_8_cells() {
        let intra = [
            0xc4, 0xd8, 0xec, 0xd0, 0xe4, 0xc8, 0xdc, 0xf0, 0xff, 0xe8, 0xcc, 0xd4, 0xfe, 0xe0,
            0xfb, 0x01, 0xd8, 0xec, 0xd0, 0xe4, 0xc8, 0xdc, 0xf0, 0xd4, 0xe8, 0xcc, 0xe0,
        ];
        let inter = [
            0x78, 0x7c, 0x84, 0x8c, 0x90, 0xc4, 0xc8, 0xcc, 0xff, 0xd0, 0xd4, 0xd8, 0xfe, 0xdc,
            0xfb, 0x01, 0xe0, 0xe4, 0xe8, 0xec, 0xf0, 0xf4, 0x78, 0x7c, 0x84, 0x8c, 0x90,
        ];
        // Mode bytes of band 0: 0x30 is C, 0xB0 with a vector D, and
        // 0xA0 E, or F with a vector.
        let narrow = indeo3_lumas(16, [0x30, 0xb0], &intra, &inter);
        let wide = indeo3_lumas(32, [0xa0, 0xa0], &intra, &inter);
        for (n, (narrow, wide)) in narrow.iter().zip(&wide).enumerate() {
            let doubled: Vec<u8> = narrow.iter().flat_map(|&p| [p, p]).collect();
            assert_eq!(&doubled, wide, "frame {n}");
            assert!(narrow.iter().any(|&p| p != narrow[0]), "frame {n} is flat");
        }
        // Rows 2, 4, ... average the rows around them, in the plane's
        // 7 bits (the picture's pixels are those shifted left by one).
        let row = |y: usize| &narrow[0][y * 16..][..16];
        for y in (2..16).step_by(2) {
            for x in 0..16 {
                let (above, below) = (row(y - 1)[x] >> 1, row(y + 1)[x] >> 1);
                assert_eq!(row(y)[x] >> 1, (above + below) >> 1, "row {y}, column {x}");
            }
        }
    }

    #[test]
    fn cinepak_pictures_come_out_as_bottom_up_dibs() {
        // A key frame of 8 by 8 pixels, four macroblocks, coded by the
        // crate's encoder: the top four rows red, the bottom four blue.
        let mut rgb = Vec::new();
        for y in 0..8 {
            for _ in 0..8 {
                rgb.extend_from_slice(if y < 4 { &[255, 0, 0] } else { &[0, 0, 255] });
            }
        }
        let frame = oxideav_cinepak::encode_rgb24(&rgb, 8, 8, Default::default()).unwrap();
        let mut codec = Codec::new(&format(u32::from_le_bytes(*b"cvid"), 8, 8));
        codec.decode(&frame).unwrap();
        assert!(codec.picture(16, 8).is_none());
        assert!(codec.picture(8, 12).is_none());
        let dib = codec.picture(8, 8).unwrap();
        let stride = dib_stride(8, 24);
        // The DIB's first row is the picture's bottom one: blue, as blue,
        // green and red.
        let px = |row: usize| -> [u8; 3] { dib[row * stride..][..3].try_into().unwrap() };
        let (bottom, top) = (px(0), px(7));
        assert!(bottom[0] > 200 && bottom[2] < 60, "bottom {bottom:?}");
        assert!(top[2] > 200 && top[0] < 60, "top {top:?}");
    }

    /// An 8 by 8 picture, `top` above `bottom`, as rows of `n` bytes a
    /// pixel.
    fn halves(n: usize, top: &[u8], bottom: &[u8]) -> Vec<u8> {
        (0..64)
            .flat_map(|i| if i < 32 { &top[..n] } else { &bottom[..n] })
            .copied()
            .collect()
    }

    #[test]
    fn a_cinepak_movie_of_a_size_not_a_multiple_of_4_is_the_top_left() {
        let rgb = halves(3, &[255, 0, 0], &[0, 0, 255]);
        let frame = oxideav_cinepak::encode_rgb24(&rgb, 8, 8, Default::default()).unwrap();
        let mut codec = Codec::new(&format(CVID, 8, 8));
        codec.decode(&frame).unwrap();
        // A 6 by 6 movie is coded as 8 by 8: its rows 4 and 5 are blue.
        let dib = codec.picture(6, 6).unwrap();
        let stride = dib_stride(6, 24);
        assert_eq!(dib.len(), stride * 6);
        let px = |row: usize| -> [u8; 3] { dib[row * stride + 15..][..3].try_into().unwrap() };
        let (bottom, top) = (px(0), px(5));
        assert!(bottom[0] > 200 && bottom[2] < 60, "bottom {bottom:?}");
        assert!(top[2] > 200 && top[0] < 60, "top {top:?}");
    }

    #[test]
    fn grey_cinepak_pictures_come_out_grey() {
        let grey = halves(1, &[230], &[20]);
        let frame = oxideav_cinepak::encode_gray8(&grey, 8, 8, Default::default()).unwrap();
        let mut codec = Codec::new(&format(CVID, 8, 8));
        codec.decode(&frame).unwrap();
        let dib = codec.picture(8, 8).unwrap();
        let stride = dib_stride(8, 24);
        let (bottom, top) = (&dib[..3], &dib[7 * stride..][..3]);
        assert!(
            bottom.iter().all(|&c| c == bottom[0] && c < 60),
            "bottom {bottom:?}"
        );
        assert!(top.iter().all(|&c| c == top[0] && c > 200), "top {top:?}");
    }

    #[test]
    fn a_cinepak_frame_too_large_is_refused_before_it_is_decoded() {
        let rgb = halves(3, &[255, 0, 0], &[0, 0, 255]);
        let frame = oxideav_cinepak::encode_rgb24(&rgb, 8, 8, Default::default()).unwrap();
        let mut codec = Codec::new(&format(CVID, 8, 8));
        codec.decode(&frame).unwrap();
        // 65532 by 65532, which would be 12 GB of pixels.
        let huge = [0, 0, 0, 10, 0xFF, 0xFC, 0xFF, 0xFC, 0, 1];
        assert!(codec.decode(&huge).is_err());
        assert!(codec.picture(8, 8).is_some());
        assert!(!supported(&format(CVID, 8192, 8)));
    }

    #[test]
    fn a_cinepak_frame_with_no_strip_leaves_the_decoder_as_it_was() {
        let rgb = halves(3, &[255, 0, 0], &[0, 0, 255]);
        let key = oxideav_cinepak::encode_rgb24(&rgb, 8, 8, Default::default()).unwrap();
        // A frame that keeps the codebooks: one inter strip with no
        // codebook chunk, whose four blocks are the V1 codebook's entry 0.
        #[rustfmt::skip]
        let next = [
            1, 0, 0, 30, 0, 8, 0, 8, 0, 1,
            0x11, 0x00, 0, 20, 0, 0, 0, 0, 0, 8, 0, 8,
            0x32, 0x00, 0, 8, 0, 0, 0, 0,
        ];
        let mut reference = Codec::new(&format(CVID, 8, 8));
        reference.decode(&key).unwrap();
        reference.decode(&next).unwrap();
        let mut codec = Codec::new(&format(CVID, 8, 8));
        codec.decode(&key).unwrap();
        // A header of one strip, and no strip.
        assert!(codec.decode(&[0, 0, 0, 10, 0, 8, 0, 8, 0, 1]).is_err());
        codec.decode(&next).unwrap();
        let picture = reference.picture(8, 8).unwrap();
        // The entry the key frame gave isn't an empty one's black.
        assert!(picture.iter().any(|&c| c > 100), "{picture:?}");
        assert_eq!(codec.picture(8, 8).unwrap(), picture);
    }

    #[test]
    fn codecs_go_by_fourcc_in_either_case() {
        let iv50 = u32::from_le_bytes(*b"iv50");
        assert!(supported(&format(iv50, 640, 480)));
        assert!(supported(&format(u32::from_le_bytes(*b"cvid"), 320, 240)));
        // Microsoft Video 1 codes 8 and 16 bits only.
        let msvc = u32::from_le_bytes(*b"msvc");
        assert!(!supported(&format(msvc, 320, 240)));
        assert!(supported(&Format {
            bits: 8,
            ..format(CRAM, 320, 240)
        }));
        assert!(!supported(&format(IV32, 800, 600)));
        assert!(supported(&format(iv50, 4096, 4096)));
        assert!(!supported(&format(iv50, 4097, 4096)));
        assert!(!Codec::new(&format(iv50, 320, 240)).is_empty());
        assert!(Codec::new(&format(0, 320, 240)).is_empty());
    }

    /// The built-in codecs that ICInfo lists are what the decoders take,
    /// and the other way round. Those that SYSTEM.INI names come after
    /// them, with no decoder.
    #[test]
    fn installed_codecs_are_the_decoded_ones() {
        for (fourcc, _) in INSTALLED {
            let fourcc = u32::from_le_bytes(**fourcc);
            let format = Format {
                bits: if upper(fourcc) == MSVC { 16 } else { 24 },
                ..format(fourcc, 320, 240)
            };
            assert!(!Codec::new(&format).is_empty());
            assert!(supported(&format));
        }
        for fourcc in [IV31, IV32, IV41, IV50, CVID, MSVC] {
            let listed = INSTALLED
                .iter()
                .any(|(f, _)| upper(u32::from_le_bytes(**f)) == fourcc);
            assert!(listed);
        }
    }

    #[test]
    fn a_bitmapinfo_gives_its_size_and_colours() {
        // 4 by -2 (top-down), 8 bits, CRAM, biClrUsed 2, then 3 colours.
        let mut info = vec![0u8; 40];
        info[0] = 40;
        info[4] = 4;
        info[8..12].copy_from_slice(&(-2i32).to_le_bytes());
        info[14] = 8;
        info[16..20].copy_from_slice(b"CRAM");
        info[32] = 2;
        info.extend([1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0]);
        let header: &[u8; HEADER] = info[..HEADER].try_into().unwrap();
        assert_eq!(Format::size(header), 48);
        let f = Format::parse(&info).unwrap();
        assert_eq!((f.compression, f.width, f.height, f.bits), (CRAM, 4, 2, 8));
        assert_eq!(f.palette, [[1, 2, 3], [4, 5, 6]]);
        // biClrUsed 0: all 256, as many as there are.
        info[32] = 0;
        assert_eq!(Format::size(info[..HEADER].try_into().unwrap()), 40 + 1024);
        assert_eq!(Format::parse(&info).unwrap().palette.len(), 3);
        assert!(Format::parse(&info[..39]).is_none());
    }

    #[test]
    fn microsoft_video_1_pictures_go_through_the_streams_palette() {
        // 8 by 4, 8 bits: the left block colour 1, the right colour 2.
        let format = Format {
            bits: 8,
            palette: vec![[0, 0, 0], [0xFF, 0, 0], [0, 0, 0xFF]],
            ..format(CRAM, 8, 4)
        };
        let mut codec = Codec::new(&format);
        codec.decode(&[1, 0x80, 2, 0x80]).unwrap();
        assert!(codec.picture(8, 8).is_none());
        let dib = codec.picture(8, 4).unwrap();
        let blue_then_red = [[0xFF, 0, 0]; 4]
            .concat()
            .into_iter()
            .chain([[0, 0, 0xFF]; 4].concat());
        for row in dib.chunks(24) {
            assert!(row.iter().copied().eq(blue_then_red.clone()));
        }
        // A frame that skips both blocks keeps the picture.
        codec.decode(&[2, 0x84]).unwrap();
        assert_eq!(codec.picture(8, 4).unwrap(), dib);
        // Another film's colours: colour 1 is now green.
        codec.follow(&Format {
            palette: vec![[0, 0, 0], [0, 0xFF, 0]],
            ..format.clone()
        });
        codec.decode(&[1, 0x80, 1, 0x84]).unwrap();
        let dib = codec.picture(8, 4).unwrap();
        assert_eq!(dib[..3], [0, 0xFF, 0]);
        assert_eq!(dib[12..15], [0, 0, 0xFF]);
    }

    /// The probe's frames: the grey one and the colour one, each with the
    /// name the probe's output gives it.
    fn probe_frames() -> [(&'static str, Vec<u8>); 2] {
        use iccvid_probe::{COLOUR, GREY, frame};
        [
            ("grey", frame(0x26, &GREY)),
            ("colour", frame(0x22, &COLOUR)),
        ]
    }

    /// The bytes of the left `columns` pixels of each row of a 24-bit
    /// DIB `iccvid_probe::WIDTH` wide.
    fn left_columns(dib: &[u8], columns: usize) -> Vec<u8> {
        let stride = 3 * iccvid_probe::WIDTH as usize;
        dib.chunks(stride)
            .flat_map(|r| &r[..3 * columns])
            .copied()
            .collect()
    }

    /// iccvid.dll decodes a stream of 8 bits as one of 24: its samples
    /// are luma and chroma, and the stream's palette goes unused. The
    /// picture in 24 bits is the same for both formats, and the same as
    /// iccvid.dll's.
    #[test]
    fn an_8_bit_cinepak_stream_decodes_as_iccvid_does_without_its_palette() {
        use iccvid_probe::{HEIGHT, WIDTH, format_8, format_24, picture};
        for (name, frame) in probe_frames() {
            let windows = picture(&format!("in8 {name} to 24:"));
            assert_eq!(windows.len(), (3 * WIDTH * HEIGHT) as usize);
            assert_eq!(windows, picture(&format!("in24 {name} to 24:")));
            let mut codec = Codec::new(&format_8());
            assert!(!codec.is_empty());
            codec.decode(&frame).unwrap();
            let dib = codec.picture(WIDTH, HEIGHT).unwrap();
            let mut deep = Codec::new(&format_24());
            deep.decode(&frame).unwrap();
            assert_eq!(dib, deep.picture(WIDTH, HEIGHT).unwrap(), "{name}");
            // The colour frame's last two blocks have red or blue past
            // what iccvid.dll clamps (#2616).
            let columns = if name == "grey" { 16 } else { 8 };
            assert_eq!(
                left_columns(&dib, columns),
                left_columns(&windows, columns),
                "{name}"
            );
        }
    }

    /// In 8 bits, iccvid.dll gives a stream of 8 bits the indexes of its
    /// own dither, as for one of 24 (`cinepak::Decoder::indexes`), not
    /// the stream's samples or indexes of the stream's palette.
    #[test]
    fn an_8_bit_cinepak_stream_gives_iccvids_8_bit_indexes() {
        use iccvid_probe::{HEIGHT, WIDTH, format_8, picture};
        for (name, frame) in probe_frames() {
            // The probe's DIB is bottom-up, `indexes_8` from the top.
            let windows: Vec<u8> = picture(&format!("in8 {name} to 8:"))
                .chunks(WIDTH as usize)
                .rev()
                .flatten()
                .copied()
                .collect();
            let mut codec = Codec::new(&format_8());
            codec.decode(&frame).unwrap();
            assert_eq!(
                codec.indexes_8(WIDTH, HEIGHT, 1).unwrap(),
                windows,
                "{name}"
            );
        }
    }

    /// ICM_DECOMPRESS_GET_PALETTE of iccvid.dll gives a stream of 8 bits
    /// its 236 greys, and one of 24 its lattice of colours, whatever the
    /// stream's palette: `cinepak::palette_8`, which MCIAVI and DrawDib
    /// draw an 8-bit stream's pictures in. The first and last ten are the
    /// system's static colours.
    #[test]
    fn an_8_bit_cinepak_streams_palette_is_iccvids_greys() {
        use iccvid_probe::palette;
        let statics = crate::win32::gdi32::static_colors();
        for (title, grey) in [("in8: get_palette", true), ("in24: get_palette", false)] {
            let windows = palette(title);
            assert_eq!(windows.len(), 256);
            let ours = super::super::cinepak::palette_8(statics, grey);
            assert_eq!(ours[10..246], windows[10..246], "{title}");
        }
    }
}
