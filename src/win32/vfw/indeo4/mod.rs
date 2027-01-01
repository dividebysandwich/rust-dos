//! Indeo Video Interactive 4 (IV41), the codec of Intel's that games
//! install as IR41_32.DLL, and that Windows 98 SE has as IR41_32.AX: a
//! picture in YVU9 (a luma plane, and two chroma planes of a quarter of
//! its width and height), each plane cut into tiles of macroblocks, coded
//! as transformed and quantized blocks with motion compensation from the
//! frame before. The luma plane can be split into four Haar wavelet bands
//! ("scalability").
//!
//! The decoder follows FFmpeg's (libavcodec/indeo4.c and ivi.c, LGPL 2.1
//! or later):
//!
//! Copyright (c) 2009-2011 Maxim Poliakovski
//!
//! Which picture each frame shows, and which frames it is made from,
//! follow Intel's codec as Windows 98 SE runs it (`References`).
//!
//! Every size and offset comes from the file, so each is checked before
//! it is used: a frame that doesn't decode is an error, and the picture
//! stays the one before, as with the other codecs (`codec.rs`).

mod dsp;
pub mod palette;
mod tables;

use dsp::Transform;
use std::sync::{Arc, OnceLock};

/// A Huffman codebook's descriptor: rows of codes, each of `xbits` bits
/// after a prefix of its row's number of ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desc {
    pub rows: u8,
    pub xbits: [u8; 16],
}

/// A run-value table: what each symbol of a block's codes means, and
/// the symbols that end a block and escape to a run and value coded
/// on their own.
#[derive(Clone, Copy, Debug)]
pub struct RvMap {
    pub eob: u8,
    pub esc: u8,
    pub run: [u8; 256],
    pub val: [i8; 256],
}

/// The frame types. A film with bidirectional frames sends each inter
/// frame ahead of the bidirectional ones that are shown before it.
const INTRA: u32 = 0;
const INTRA1: u32 = 1;
const INTER: u32 = 2;
const BIDIR: u32 = 3;
/// An inter frame that no other frame is made from.
const INTER_NOREF: u32 = 4;
/// Repeats the picture shown.
const NULL_FIRST: u32 = 5;
/// Shows the inter frame that was sent ahead last.
const NULL_LAST: u32 = 6;

/// The longest code.
const VLC_BITS: u32 = 13;

/// The JPEG zigzag scan.
static ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The scans by the band header's number: 0 to 4 for 8x8 blocks, 5 to
/// 9 for 4x4 ones, and the rest as FFmpeg guesses them.
fn scan(index: u32) -> &'static [u8] {
    use tables::*;
    match index {
        0 | 4 => &ZIGZAG,
        1 => &ALTERNATE_SCAN_8X8,
        2 => &HORIZONTAL_SCAN_8X8,
        3 => &VERTICAL_SCAN_8X8,
        5 | 9 => &DIRECT_SCAN_4X4,
        6 => &ALTERNATE_SCAN_4X4,
        7 => &VERTICAL_SCAN_4X4,
        8 => &HORIZONTAL_SCAN_4X4,
        _ => &HORIZONTAL_SCAN_8X8,
    }
}

/// Why a frame didn't decode.
/// Why a frame gives no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// It lacks a reference.
    Refused(&'static str),
    /// It is damaged, or of a form that isn't supported.
    Failed(&'static str),
    /// It isn't a key frame, and has another layout than the last one.
    Layout,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::Refused(what) | Error::Failed(what) => what,
            Error::Layout => "another layout than the key frame's",
        })
    }
}

impl From<&'static str> for Error {
    fn from(what: &'static str) -> Error {
        Error::Failed(what)
    }
}

fn bad<T>(what: &'static str) -> Result<T, Error> {
    Err(Error::Failed(what))
}

fn refused<T>(what: &'static str) -> Result<T, Error> {
    Err(Error::Refused(what))
}

/// A reader of bits, from the low bit of each byte up, as Indeo's are
/// packed. Past the end it reads zeros.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, pos: 0 }
    }

    /// The next 32 bits or fewer, without reading them.
    fn peek(&self, n: u32) -> u32 {
        let byte = self.pos >> 3;
        let mut word = [0u8; 8];
        let end = (byte + 8).min(self.data.len());
        if byte < end {
            word[..end - byte].copy_from_slice(&self.data[byte..end]);
        }
        let v = u64::from_le_bytes(word) >> (self.pos & 7);
        (v & ((1u64 << n) - 1)) as u32
    }

    fn read(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.pos += n as usize;
        v
    }

    fn bit(&mut self) -> bool {
        self.read(1) != 0
    }

    fn skip(&mut self, n: usize) {
        self.pos += n;
    }

    fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }

    fn seek(&mut self, pos: usize) {
        self.pos = pos;
    }

    fn count(&self) -> usize {
        self.pos
    }

    fn left(&self) -> isize {
        (self.data.len() * 8) as isize - self.pos as isize
    }
}

/// A Huffman decoding table: for the next 13 bits as the reader peeks
/// them, the symbol and the code's length, 0 where no code starts so.
struct Vlc {
    table: Vec<(u16, u8)>,
}

impl Vlc {
    /// The codebook of a descriptor, None if it has a code too long.
    fn new(desc: &Desc) -> Option<Vlc> {
        let mut table = vec![(0u16, 0u8); 1 << VLC_BITS];
        let mut pos = 0u32;
        for i in 0..desc.rows as u32 {
            let xbits = desc.xbits[i as usize] as u32;
            let not_last = u32::from(i != desc.rows as u32 - 1);
            let prefix = ((1u32 << i) - 1) << (xbits + not_last);
            for j in 0..1u32 << xbits {
                if pos >= 256 {
                    break;
                }
                let len = (i + xbits + not_last).max(1);
                if len > VLC_BITS {
                    return None;
                }
                // The code is read from its high bit first, which the
                // reader gives as the low bit of what it peeks.
                let code = prefix | j;
                let reversed = code.reverse_bits() >> (32 - len);
                for k in 0..1u32 << (VLC_BITS - len) {
                    table[(reversed | k << len) as usize] = (pos as u16, len as u8);
                }
                pos += 1;
            }
        }
        Some(Vlc { table })
    }

    fn read(&self, b: &mut Bits) -> Result<u32, Error> {
        let (sym, len) = self.table[b.peek(VLC_BITS) as usize];
        if len == 0 {
            return bad("invalid code");
        }
        b.skip(len as usize);
        Ok(sym as u32)
    }
}

/// The predefined codebooks: the 8 of macroblocks, then the 8 of
/// blocks.
fn static_vlcs() -> &'static [Arc<Vlc>; 16] {
    static TABLES: OnceLock<[Arc<Vlc>; 16]> = OnceLock::new();
    TABLES.get_or_init(|| {
        std::array::from_fn(|i| {
            let desc = if i < 8 {
                &tables::MB_HUFF[i]
            } else {
                &tables::BLK_HUFF[i - 8]
            };
            Arc::new(Vlc::new(desc).expect("the predefined codebooks are valid"))
        })
    })
}

/// A codebook as a header chooses it: a predefined one (the default, 7,
/// when it isn't coded), or one the header describes.
fn read_huffman(b: &mut Bits, coded: bool, blocks: bool) -> Result<Arc<Vlc>, Error> {
    let base = if blocks { 8 } else { 0 };
    if !coded {
        return Ok(static_vlcs()[base + 7].clone());
    }
    let sel = b.read(3) as usize;
    if sel != 7 {
        return Ok(static_vlcs()[base + sel].clone());
    }
    let rows = b.read(4) as u8;
    if rows == 0 {
        return bad("empty custom Huffman table");
    }
    let mut desc = Desc {
        rows,
        xbits: [0; 16],
    };
    for x in &mut desc.xbits[..rows as usize] {
        *x = b.read(4) as u8;
    }
    Vlc::new(&desc)
        .map(Arc::new)
        .ok_or(Error::Failed("invalid custom Huffman table"))
}

/// The value of a code whose sign is its low bit.
fn to_signed(v: u32) -> i32 {
    let v = v as i32;
    ((v >> 1) ^ (v & 1).wrapping_neg()).wrapping_neg()
}

/// A motion vector of the luma band scaled to a band of another size.
fn scale_mv(mv: i32, scale: i32) -> i32 {
    (mv + i32::from(mv > 0) + (scale - 1)) >> scale
}

/// A macroblock's information.
#[derive(Clone, Copy, Debug, Default)]
struct Mb {
    xpos: i32,
    ypos: i32,
    offset: usize,
    /// 0 intra, 1 inter, 2 backward, 3 bidirectional.
    kind: u8,
    cbp: u8,
    q_delta: i8,
    mv_x: i8,
    mv_y: i8,
    b_mv_x: i8,
    b_mv_y: i8,
}

#[derive(Clone, Debug, Default)]
struct Tile {
    xpos: i32,
    ypos: i32,
    width: i32,
    height: i32,
    mb_size: i32,
    mbs: Vec<Mb>,
}

/// What a band header sets, which inter frames keep from the frame
/// before.
#[derive(Clone)]
struct Params {
    mb_size: i32,
    blk_size: i32,
    halfpel: bool,
    inherit_mv: bool,
    inherit_qdelta: bool,
    glob_quant: i32,
    transform: Option<Transform>,
    scan: Option<&'static [u8]>,
    quant_mat: usize,
    rvmap_sel: usize,
    corr: Vec<(u8, u8)>,
}

impl Default for Params {
    fn default() -> Params {
        Params {
            mb_size: 0,
            blk_size: 0,
            halfpel: false,
            inherit_mv: false,
            inherit_qdelta: false,
            glob_quant: 0,
            transform: None,
            scan: None,
            quant_mat: 0,
            rvmap_sel: 8,
            corr: Vec::new(),
        }
    }
}

/// A wavelet band of a plane: its size, its buffers (the frame being
/// decoded and the references, by `Reference::buffer`'s numbers) and its
/// tiles.
#[derive(Default)]
struct Band {
    plane: u32,
    number: u32,
    width: i32,
    height: i32,
    pitch: usize,
    aheight: usize,
    bufs: [Vec<i16>; 3],
    params: Params,
    vlc: Option<Arc<Vlc>>,
    tiles: Vec<Tile>,
}

impl Band {
    fn size(&self) -> usize {
        self.pitch * self.aheight
    }
}

#[derive(Default)]
struct Plane {
    width: i32,
    height: i32,
    bands: Vec<Band>,
}

/// The layout of the pictures, which a frame that changes it makes the
/// decoder start again with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Layout {
    width: i32,
    height: i32,
    tile_width: i32,
    tile_height: i32,
    luma_bands: u32,
    chroma_bands: u32,
}

/// A picture: the luma plane, and the two chroma planes of a quarter
/// of its width and height (rounded up), each a byte a pixel, and the
/// pixels that are transparent, for a frame with a transparency plane.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub transparency: Option<Transparency>,
}

/// A frame's transparency plane: for each pixel, from the top left row
/// by row, whether it is transparent, and the colour (red, green and
/// blue) the plane gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transparency {
    pub mask: Vec<bool>,
    pub colour: Option<[u8; 3]>,
}

impl Picture {
    pub fn chroma_width(&self) -> usize {
        self.width.div_ceil(4)
    }
}

/// A decoded frame that others are made from: its buffer's number in
/// `Band::bufs`, and its picture.
#[derive(Clone)]
struct Reference {
    buffer: usize,
    picture: Arc<Picture>,
}

/// The two references. They are the same frame unless `newer` was sent
/// ahead and hasn't been shown.
///
/// What each frame type does with them is what three of Intel's codecs did
/// on Windows 98 SE, in fixtures/probe-indeo4-frame-order: the ir41_32.ax
/// that Age of Empires installs (4.41.16.2), Windows' (4.31.16.2) and
/// ir41_32.dll (4.11.15.62). Its README has what they do otherwise.
///
/// - a key frame becomes both, and is shown. An inter frame can follow it
///   in its packet, which becomes the newer one and isn't shown yet;
/// - an inter frame sent ahead is made from the newer one, which then
///   becomes the older one and is shown in its place. Any other inter
///   frame is made from the older one, becomes both and is shown;
/// - a bidirectional frame is made from both and shown. It is refused
///   when they are the same;
/// - an inter frame that isn't a reference is made from the older one and
///   shown. The newer one is dropped;
/// - NULL_LAST shows the newer one, which becomes the older one too. When
///   they are the same already it is refused, and so is every frame after
///   it up to the next key frame;
/// - NULL_FIRST shows the last picture again;
/// - a frame that isn't a key frame and has another picture size in its
///   header is refused, and changes nothing. A key frame of another size
///   than the program's format is refused, and so is every frame after it
///   up to the next key frame.
///
/// INTRA1 goes as an inter frame does, as in a film of Civilization II's.
#[derive(Clone)]
struct References {
    older: Reference,
    newer: Reference,
}

/// The decoder: the planes and what the frames before left.
#[derive(Default)]
pub struct Decoder {
    layout: Layout,
    planes: [Plane; 3],
    frame_type: u32,
    /// Whether the frame has a transparency plane, after its others.
    transparent: bool,
    /// Whether the frame is sent ahead of bidirectional frames.
    ahead: bool,
    in_q: bool,
    mb_vlc: Option<Arc<Vlc>>,
    blk_vlc: Option<Arc<Vlc>>,
    rvmaps: Option<Box<[RvMap; 9]>>,
    /// None until a key frame decodes.
    references: Option<References>,
    /// Whether the last key frame had an inter frame in its packet.
    /// Without one, Intel's codec decodes the inter frames sent ahead
    /// but has no picture to show for them.
    paired: bool,
    picture: Option<Arc<Picture>>,
    /// The size of the pictures of the format the program decodes from.
    size: Option<(i32, i32)>,
    /// Whether the last key frame had another size than that, which Intel's
    /// codec refuses, and the frames after it too.
    resized: bool,
    /// What ICDecompress answers for the last frame: 0, or for one that
    /// shows nothing what ir41_32.ax gives.
    answer: i32,
}

impl Decoder {
    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// Takes the size of the format that the frames to come are of.
    pub fn expect(&mut self, width: u32, height: u32) {
        self.size = Some((width as i32, height as i32));
    }

    /// ir41_32.ax's answer to ICDecompress for the last frame: 0 when it
    /// gave a picture, 1 (ICERR_DONTDRAW) for a frame that lacks a
    /// reference, -100 for one that fails and -201 for one of another
    /// layout, and after a key frame of another size.
    pub fn answer(&self) -> i32 {
        self.answer
    }

    /// The picture the frames so far show.
    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_deref()
    }

    /// A decoder whose frames so far show `picture`, for tests of what
    /// is made of a picture.
    #[cfg(test)]
    pub fn showing(picture: Picture) -> Decoder {
        Decoder {
            picture: Some(Arc::new(picture)),
            ..Decoder::new()
        }
    }

    /// Decodes one frame.
    pub fn decode(&mut self, data: &[u8]) -> Result<(), Error> {
        if self.rvmaps.is_none() {
            self.rvmaps = Some(Box::new(tables::RVMAPS));
        }
        let frame = self.frame(data);
        self.answer = match &frame {
            Ok(_) => 0,
            Err(Error::Refused(_)) => 1,
            Err(Error::Failed(_)) => -100,
            Err(Error::Layout) => -201,
        };
        self.picture = Some(frame?);
        Ok(())
    }

    /// Decodes the frame in `data`, and gives the picture to show.
    fn frame(&mut self, data: &[u8]) -> Result<Arc<Picture>, Error> {
        let mut b = Bits::new(data);
        self.picture_header(&mut b)?;
        match self.frame_type {
            INTRA => {
                // A key frame that fails leaves nothing to go on from. An
                // empty tile in one copies the older reference: no film is
                // known to have any, but the probe makes one.
                let before = self.references.take().map_or(0, |r| r.older.buffer);
                self.paired = false;
                let free = free_buffer(before, before);
                let key = self.coded(&mut b, free, (before, None))?;
                self.references = Some(References {
                    older: key.clone(),
                    newer: key.clone(),
                });
                self.paired = self.frame_in_packet(&mut b, data);
                Ok(key.picture)
            }
            BIDIR => {
                let refs = self.references()?;
                let (older, newer) = (refs.older.buffer, refs.newer.buffer);
                if older == newer {
                    return refused("a bidirectional frame without its second reference");
                }
                let free = free_buffer(older, newer);
                Ok(self.coded(&mut b, free, (older, Some(newer)))?.picture)
            }
            INTER_NOREF => {
                let refs = self.references()?;
                refs.newer = refs.older.clone();
                let older = refs.older.buffer;
                let free = free_buffer(older, older);
                Ok(self.coded(&mut b, free, (older, None))?.picture)
            }
            NULL_FIRST => {
                self.references()?;
                self.picture
                    .clone()
                    .ok_or(Error::Refused("a null frame before any picture"))
            }
            NULL_LAST => {
                let refs = self.references()?;
                if refs.older.buffer == refs.newer.buffer {
                    self.references = None;
                    return refused("a null frame without a picture to show");
                }
                refs.older = refs.newer.clone();
                Ok(refs.older.picture.clone())
            }
            INTRA1 | INTER => {
                if self.ahead {
                    let shown = self.inter(&mut b)?;
                    if !self.paired {
                        return bad("an inter frame sent ahead with no picture to show");
                    }
                    return Ok(shown);
                }
                // One that fails leaves the older reference as both.
                let refs = self.references()?;
                refs.newer = refs.older.clone();
                let older = refs.older.buffer;
                let frame = self.coded(&mut b, free_buffer(older, older), (older, None))?;
                let picture = frame.picture.clone();
                self.references = Some(References {
                    older: frame.clone(),
                    newer: frame,
                });
                Ok(picture)
            }
            _ => bad("invalid frame type"),
        }
    }

    /// Decodes an inter frame from the newer reference, which becomes the
    /// older one, and gives that one's picture. The frame becomes the
    /// newer one.
    fn inter(&mut self, b: &mut Bits) -> Result<Arc<Picture>, Error> {
        let refs = self.references()?;
        refs.older = refs.newer.clone();
        let Reference { buffer, picture } = refs.older.clone();
        let frame = self.coded(b, free_buffer(buffer, buffer), (buffer, None))?;
        self.references()?.newer = frame;
        Ok(picture)
    }

    fn references(&mut self) -> Result<&mut References, Error> {
        if self.resized {
            return Err(Error::Layout);
        }
        self.references
            .as_mut()
            .ok_or(Error::Refused("no key frame yet"))
    }

    /// Decodes the planes of the frame whose header `b` is past into the
    /// buffer `dst`, from the references in the buffers `refs`.
    fn coded(
        &mut self,
        b: &mut Bits,
        dst: usize,
        refs: (usize, Option<usize>),
    ) -> Result<Reference, Error> {
        for p in 0..3 {
            for i in 0..self.planes[p].bands.len() {
                self.band(b, (p, i), dst, refs)?;
            }
        }
        let mut picture = self.output(dst);
        if self.transparent {
            picture.transparency = transparency(b, picture.width, picture.height);
        }
        Ok(Reference {
            buffer: dst,
            picture: Arc::new(picture),
        })
    }

    /// Decodes the inter frame that follows the key frame in its packet,
    /// and says whether there is one. `b` is past the key frame's planes.
    fn frame_in_packet(&mut self, b: &mut Bits, data: &[u8]) -> bool {
        // The version string, then padding to 64 bits.
        while b.read(8) != 0 {
            if b.left() < 8 {
                return false;
            }
        }
        let left = b.count() & 0x18;
        b.skip(64 - left);
        if b.left() <= 18 || b.peek(21) != 0xB_FFF8 {
            return false;
        }
        let mut b = Bits::new(&data[(b.count() / 8).min(data.len())..]);
        // The key frame is shown even when this one fails.
        let _ = self
            .picture_header(&mut b)
            .and_then(|()| self.inter(&mut b));
        true
    }

    fn picture_header(&mut self, b: &mut Bits) -> Result<(), Error> {
        if b.read(18) != 0x3_FFF8 {
            return bad("no picture start code");
        }
        self.frame_type = b.read(3);
        self.transparent = b.bit();
        if b.bit() {
            return bad("sync bit set");
        }
        if b.bit() {
            b.skip(24); // the data size
        }
        if self.frame_type >= NULL_FIRST {
            // A null frame has no more, and type 7 is none there is.
            return Ok(());
        }
        if b.bit() {
            b.skip(32); // the key lock word
        }
        let size = b.read(3);
        let (height, width) = if size == 7 {
            (b.read(16) as i32, b.read(16) as i32)
        } else {
            let s = size as usize * 2;
            (tables::PIC_SIZES[s + 1] as i32, tables::PIC_SIZES[s] as i32)
        };
        let tiled = b.bit();
        let scale = |def: i32, f: u32| if f == 15 { def } else { (f as i32 + 1) << 5 };
        let (tile_height, tile_width) = if tiled {
            let h = scale(height, b.read(4));
            (h, scale(width, b.read(4)))
        } else {
            (height, width)
        };
        if b.read(2) != 0 {
            return bad("chroma other than YVU9");
        }
        let luma_bands = subdivision(b);
        let chroma_bands = if luma_bands != 0 { subdivision(b) } else { 0 };
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return bad("picture size out of range");
        }
        if !(luma_bands == 1 && chroma_bands == 1 || luma_bands == 4 && chroma_bands == 1) {
            return bad("unsupported band subdivision");
        }
        let layout = Layout {
            width,
            height,
            tile_width,
            tile_height,
            luma_bands,
            chroma_bands,
        };
        if self.frame_type == INTRA {
            self.resized = self.size.is_some_and(|size| size != (width, height));
        }
        if self.resized {
            self.references = None;
            return Err(Error::Layout);
        }
        if layout != self.layout {
            if self.frame_type != INTRA {
                return Err(Error::Layout);
            }
            self.init(layout)?;
        }
        if b.bit() {
            b.skip(20); // the frame number
        }
        if b.bit() {
            b.skip(8); // the decoding time estimate
        }
        let coded = b.bit();
        self.mb_vlc = Some(read_huffman(b, coded, false)?);
        let coded = b.bit();
        self.blk_vlc = Some(read_huffman(b, coded, true)?);
        let _rvmap_sel = if b.bit() { b.read(3) } else { 8 };
        let _in_imf = b.bit();
        self.in_q = b.bit();
        let _glob_quant = b.read(5);
        // Films with bidirectional frames have this field: 2 in the inter
        // frames, each of which has two bidirectional ones after it, and 0
        // in the others.
        self.ahead = b.bit() && b.read(3) != 0;
        if b.bit() {
            b.skip(16); // the checksum
        }
        while b.bit() {
            if b.left() < 10 {
                return bad("picture header extension runs out");
            }
            b.skip(8);
        }
        let _bad_blocks = b.bit();
        b.align();
        Ok(())
    }

    /// Starts again with the planes, bands and tiles of `layout`.
    fn init(&mut self, layout: Layout) -> Result<(), Error> {
        // As FFmpeg, the layout is kept only once it is set up.
        self.layout = Layout::default();
        let scalable = layout.luma_bands != 1;
        for (p, plane) in self.planes.iter_mut().enumerate() {
            let (w, h, n) = if p == 0 {
                (layout.width, layout.height, layout.luma_bands)
            } else {
                (
                    (layout.width + 3) >> 2,
                    (layout.height + 3) >> 2,
                    layout.chroma_bands,
                )
            };
            let (bw, bh) = if n == 1 {
                (w, h)
            } else {
                ((w + 1) >> 1, (h + 1) >> 1)
            };
            let align = if p == 0 { 16 } else { 8 };
            let pitch = (bw as usize).next_multiple_of(align);
            let aheight = (bh as usize).next_multiple_of(align);
            plane.width = w;
            plane.height = h;
            plane.bands = (0..n)
                .map(|i| Band {
                    plane: p as u32,
                    number: i,
                    width: bw,
                    height: bh,
                    pitch,
                    aheight,
                    params: Params {
                        mb_size: if p == 0 {
                            if scalable { 8 } else { 16 }
                        } else {
                            4
                        },
                        blk_size: if p == 0 { 8 } else { 4 },
                        ..Params::default()
                    },
                    ..Band::default()
                })
                .collect();
        }
        self.references = None;
        for p in 0..3 {
            let mut tw = if p == 0 {
                layout.tile_width
            } else {
                (layout.tile_width + 3) >> 2
            };
            let mut th = if p == 0 {
                layout.tile_height
            } else {
                (layout.tile_height + 3) >> 2
            };
            if p == 0 && layout.luma_bands == 4 {
                if tw % 2 != 0 || th % 2 != 0 {
                    return bad("odd tiles");
                }
                tw >>= 1;
                th >>= 1;
            }
            if tw <= 0 || th <= 0 {
                return bad("empty tiles");
            }
            for i in 0..self.planes[p].bands.len() {
                let band = &self.planes[p].bands[i];
                let mut tiles = Vec::new();
                let mb = band.params.mb_size;
                for y in (0..band.height).step_by(th as usize) {
                    for x in (0..band.width).step_by(tw as usize) {
                        let width = (band.width - x).min(tw);
                        let height = (band.height - y).min(th);
                        let count = ((width + mb - 1) / mb) * ((height + mb - 1) / mb);
                        tiles.push(Tile {
                            xpos: x,
                            ypos: y,
                            width,
                            height,
                            mb_size: mb,
                            mbs: vec![Mb::default(); count as usize],
                        });
                    }
                }
                if p != 0 || i != 0 {
                    let reference = &self.planes[0].bands[0].tiles;
                    if reference.len() < tiles.len()
                        || tiles
                            .iter()
                            .zip(reference)
                            .any(|(t, r)| t.mbs.len() != r.mbs.len())
                    {
                        return bad("tiles don't match the luma band's");
                    }
                }
                self.planes[p].bands[i].tiles = tiles;
            }
        }
        self.layout = layout;
        Ok(())
    }

    /// Decodes the band `i` of the plane `p` into the buffer `dst`.
    fn band(
        &mut self,
        b: &mut Bits,
        (p, i): (usize, usize),
        dst: usize,
        refs: (usize, Option<usize>),
    ) -> Result<(), Error> {
        let mut band = std::mem::take(&mut self.planes[p].bands[i]);
        let result = self.decode_band(b, &mut band, dst, refs);
        self.planes[p].bands[i] = band;
        result
    }

    fn decode_band(
        &mut self,
        b: &mut Bits,
        band: &mut Band,
        dst: usize,
        (ref1, ref2): (usize, Option<usize>),
    ) -> Result<(), Error> {
        let size = band.size();
        for k in [Some(dst), Some(ref1), ref2].into_iter().flatten() {
            if band.bufs[k].len() != size {
                band.bufs[k] = vec![0; size];
            }
        }
        self.band_header(b, band)?;
        let rvmaps = self.rvmaps.as_mut().expect("made in decode");
        let map = &mut rvmaps[band.params.rvmap_sel];
        apply_corrections(map, &band.params.corr, false);
        let map_copy = *map;
        let result = self.band_tiles(b, band, &map_copy, dst, ref1, ref2);
        let rvmaps = self.rvmaps.as_mut().expect("made in decode");
        apply_corrections(&mut rvmaps[band.params.rvmap_sel], &band.params.corr, true);
        b.align();
        result
    }

    fn band_header(&mut self, b: &mut Bits, band: &mut Band) -> Result<(), Error> {
        let plane = b.read(2);
        let number = b.read(4);
        if plane != band.plane || number != band.number {
            return bad("band headers out of order");
        }
        if b.bit() {
            return bad("an empty band");
        }
        let mut params = band.params.clone();
        let old_blk_size = params.blk_size;
        if b.bit() {
            b.skip(16); // the header's size
        }
        let halfpel = b.read(2);
        if halfpel >= 2 {
            return bad("motion vector resolution");
        }
        params.halfpel = halfpel == 1;
        if b.bit() {
            b.skip(16); // the checksum
        }
        let indx = b.read(2);
        if indx == 3 {
            return bad("block size");
        }
        params.mb_size = 16 >> indx;
        params.blk_size = 8 >> (indx >> 1);
        params.inherit_mv = b.bit();
        params.inherit_qdelta = b.bit();
        params.glob_quant = b.read(5) as i32;
        if !b.bit() || self.frame_type == INTRA {
            let id = b.read(5) as usize;
            let Some(transform) = dsp::TRANSFORMS.get(id).copied().flatten() else {
                return bad("unsupported transform");
            };
            if id < 10 && params.blk_size < 8 {
                return bad("transform size");
            }
            if params.blk_size as usize != transform.size {
                return bad("transform and block sizes differ");
            }
            params.transform = Some(transform);
            let scan_index = b.read(4);
            if scan_index == 15 {
                return bad("custom scan");
            }
            let four = scan_index > 4 && scan_index < 10;
            if four != (params.blk_size == 4) {
                return bad("scan and block sizes differ");
            }
            params.scan = Some(scan(scan_index));
            let quant_mat = b.read(5) as usize;
            if quant_mat >= tables::QUANT_INDEX_TO_TAB.len() {
                return bad("quantization matrix");
            }
            params.quant_mat = quant_mat;
        } else if old_blk_size != params.blk_size {
            return bad("block size differs from the inherited one");
        }
        if tables::QUANT_INDEX_TO_TAB[params.quant_mat] > 4 && params.blk_size == 4 {
            band.params.quant_mat = 0;
            return bad("quantization matrix for 4x4 blocks");
        }
        let Some(scan) = params.scan else {
            return bad("no scan");
        };
        if scan.len() != (params.blk_size * params.blk_size) as usize {
            return bad("scan and block sizes differ");
        }
        if params.transform.map(|t| t.size) != Some(params.blk_size as usize) {
            return bad("transform and block sizes differ");
        }
        let vlc = if b.bit() {
            read_huffman(b, true, true)?
        } else {
            self.blk_vlc.clone().ok_or("no block codebook")?
        };
        params.rvmap_sel = if b.bit() { b.read(3) as usize } else { 8 };
        params.corr.clear();
        if b.bit() {
            let n = b.read(8);
            if n > 61 {
                return bad("too many corrections");
            }
            for _ in 0..n {
                let a = b.read(8) as u8;
                params.corr.push((a, b.read(8) as u8));
            }
        }
        b.align();
        band.params = params;
        band.vlc = Some(vlc);
        Ok(())
    }

    fn band_tiles(
        &mut self,
        b: &mut Bits,
        band: &mut Band,
        map: &RvMap,
        dst: usize,
        ref1: usize,
        ref2: Option<usize>,
    ) -> Result<(), Error> {
        let mut pos = b.count();
        let luma_mb = if band.plane == 0 && band.number == 0 {
            band.params.mb_size
        } else {
            self.planes[0].bands[0].params.mb_size
        };
        let mv_scale = (luma_mb >> 3) - (band.params.mb_size >> 3);
        let mut out = std::mem::take(&mut band.bufs[dst]);
        let result = (|| {
            for t in 0..band.tiles.len() {
                if band.tiles[t].mb_size != band.params.mb_size {
                    return bad("macroblock sizes differ");
                }
                let reference = if band.plane == 0 && band.number == 0 {
                    None
                } else {
                    Some(self.planes[0].bands[0].tiles[t].mbs.clone())
                };
                if b.bit() {
                    empty_tile(band, t, reference.as_deref(), mv_scale, &mut out, ref1)?;
                } else {
                    let size = tile_data_size(b);
                    if size == 0 {
                        return bad("tile data size is zero");
                    }
                    self.mb_info(b, band, t, reference.as_deref(), mv_scale)?;
                    blocks(b, band, t, map, &mut out, ref1, ref2)?;
                    if (b.count() - pos) >> 3 != size {
                        return bad("tile data size mismatch");
                    }
                    pos += size << 3;
                }
            }
            Ok(())
        })();
        band.bufs[dst] = out;
        result
    }

    fn mb_info(
        &self,
        b: &mut Bits,
        band: &mut Band,
        t: usize,
        reference: Option<&[Mb]>,
        mv_scale: i32,
    ) -> Result<(), Error> {
        let mb_vlc = self.mb_vlc.as_ref().ok_or("no macroblock codebook")?;
        let prm = &band.params;
        let mb_size = prm.mb_size;
        let pitch = band.pitch as i32;
        let bufsize = band.size() as i32;
        let blks_per_mb = if prm.mb_size != prm.blk_size { 4 } else { 1 };
        let type_bits = if self.frame_type == BIDIR { 2 } else { 1 };
        let luma0 = band.plane == 0 && band.number == 0;
        let tile = &mut band.tiles[t];
        let count =
            ((tile.width + mb_size - 1) / mb_size) * ((tile.height + mb_size - 1) / mb_size);
        if count as usize != tile.mbs.len() {
            return bad("macroblock count mismatch");
        }
        // A vector of the luma band's in this band's pixels.
        let scaled = |x: i8, y: i8| -> (i8, i8) {
            if mv_scale != 0 {
                (
                    scale_mv(x as i32, mv_scale) as i8,
                    scale_mv(y as i32, mv_scale) as i8,
                )
            } else {
                (x, y)
            }
        };
        let (mut mv_x, mut mv_y) = (0i32, 0i32);
        let mut offs = tile.ypos * pitch + tile.xpos;
        let mut k = 0;
        for y in (tile.ypos..tile.ypos + tile.height).step_by(mb_size as usize) {
            let mut mb_offset = offs;
            for x in (tile.xpos..tile.xpos + tile.width).step_by(mb_size as usize) {
                let r = reference.and_then(|r| r.get(k)).copied();
                let mut mb = Mb {
                    xpos: x,
                    ypos: y,
                    offset: mb_offset as usize,
                    ..Mb::default()
                };
                if b.left() < 1 {
                    return bad("macroblock information runs out");
                }
                if b.bit() {
                    if self.frame_type == INTRA {
                        return bad("an empty macroblock in an intra frame");
                    }
                    mb.kind = 1;
                    mb.cbp = 0;
                    if luma0 && self.in_q {
                        mb.q_delta = to_signed(mb_vlc.read(b)?) as i8;
                    }
                    if let (true, Some(r)) = (prm.inherit_mv, r) {
                        (mb.mv_x, mb.mv_y) = scaled(r.mv_x, r.mv_y);
                    }
                } else {
                    if prm.inherit_mv {
                        let Some(r) = r else {
                            return bad("no reference macroblock");
                        };
                        mb.kind = r.kind;
                    } else if matches!(self.frame_type, INTRA | INTRA1) {
                        mb.kind = 0;
                    } else {
                        mb.kind = b.read(type_bits) as u8;
                    }
                    mb.cbp = b.read(blks_per_mb) as u8;
                    if prm.inherit_qdelta {
                        if let Some(r) = r {
                            mb.q_delta = r.q_delta;
                        }
                    } else if mb.cbp != 0 || luma0 && self.in_q {
                        mb.q_delta = to_signed(mb_vlc.read(b)?) as i8;
                    }
                    if mb.kind != 0 {
                        if prm.inherit_mv {
                            // Both vectors: a bidirectional frame's chroma
                            // follows the luma's from both references.
                            if let Some(r) = r {
                                (mb.mv_x, mb.mv_y) = scaled(r.mv_x, r.mv_y);
                                (mb.b_mv_x, mb.b_mv_y) = scaled(r.b_mv_x, r.b_mv_y);
                            }
                        } else {
                            mv_y = mv_y.wrapping_add(to_signed(mb_vlc.read(b)?));
                            mv_x = mv_x.wrapping_add(to_signed(mb_vlc.read(b)?));
                            mb.mv_x = mv_x as i8;
                            mb.mv_y = mv_y as i8;
                            if mb.kind == 3 {
                                mv_y = mv_y.wrapping_add(to_signed(mb_vlc.read(b)?));
                                mv_x = mv_x.wrapping_add(to_signed(mb_vlc.read(b)?));
                                mb.b_mv_x = mv_x.wrapping_neg() as i8;
                                mb.b_mv_y = mv_y.wrapping_neg() as i8;
                            }
                            if mb.kind == 2 {
                                mb.b_mv_x = mb.mv_x.wrapping_neg();
                                mb.b_mv_y = mb.mv_y.wrapping_neg();
                                mb.mv_x = 0;
                                mb.mv_y = 0;
                            }
                        }
                    }
                }
                let s = u32::from(prm.halfpel);
                if mb.kind != 0 {
                    let (mx, my) = (mb.mv_x as i32, mb.mv_y as i32);
                    let first = x + (mx >> s) + (y + (my >> s)) * pitch;
                    let last = x + ((mx + s as i32) >> s) + mb_size - 1
                        + (y + mb_size - 1 + ((my + s as i32) >> s)) * pitch;
                    if first < 0 || last > bufsize - 1 {
                        return bad("motion vector outside the reference");
                    }
                }
                tile.mbs[k] = mb;
                k += 1;
                mb_offset += mb_size;
            }
            offs += mb_size * pitch;
        }
        b.align();
        Ok(())
    }

    /// The planes decoded into the buffer `dst` as a picture.
    fn output(&self, dst: usize) -> Picture {
        let (w, h) = (self.layout.width as usize, self.layout.height as usize);
        let mut y = vec![0u8; w * h];
        let luma = &self.planes[0];
        if self.layout.luma_bands == 4 {
            let pitch = luma.bands[0].pitch;
            let bands: [&[i16]; 4] = std::array::from_fn(|i| luma.bands[i].bufs[dst].as_slice());
            // The recomposition writes pixel pairs: to an even size.
            let (ew, eh) = (w.next_multiple_of(2), h.next_multiple_of(2));
            let mut even = vec![0u8; ew * eh];
            if bands.iter().all(|b| b.len() >= pitch * eh / 2) {
                dsp::recompose_haar(bands, pitch, w, h, &mut even, ew);
            }
            for row in 0..h {
                y[row * w..row * w + w].copy_from_slice(&even[row * ew..row * ew + w]);
            }
        } else {
            plane_out(&luma.bands[0], dst, w, h, &mut y);
        }
        let (cw, ch) = (w.div_ceil(4), h.div_ceil(4));
        let mut u = vec![0u8; cw * ch];
        let mut v = vec![0u8; cw * ch];
        // Plane 1 is V and plane 2 is U: the planes of YVU9.
        plane_out(&self.planes[2].bands[0], dst, cw, ch, &mut u);
        plane_out(&self.planes[1].bands[0], dst, cw, ch, &mut v);
        Picture {
            width: w,
            height: h,
            y,
            u,
            v,
            transparency: None,
        }
    }
}

/// The transparency plane at `b`, of a picture of `width` by `height`, and
/// `b` after it. This was worked out from the frames of Civilization II:
/// Multiplayer Gold Edition's heralds, against the pixels that Intel's
/// ir41_32.dll (4.11.15.86) leaves alone when it is told to (`msvfw32`'s
/// ICM_SETSTATE): all 48 frames of four movies come out as the codec's.
/// Those frames have only one form of the plane. A plane of another form
/// gives None, as does one that doesn't decode, and then the picture has no
/// transparent pixels.
///
/// The plane starts at a byte with its number, 3, in 2 bits, then 11 bits
/// that are 8 in all of those frames, then a box around the pixels that
/// aren't transparent (left, top, width and height, 16 bits each). Then a
/// bit, set when the colour follows in 24 bits (red, green, blue), and a
/// bit, set when a Huffman codebook follows, described as a header's custom
/// one is (the number of rows in 4 bits, then each row's in 4). From the
/// next byte comes a tile, as a band's: a bit, set for an empty tile, and a
/// bit, set when the tile's size follows, in bytes from its first: 8 bits,
/// or the 24 bits after them when those are 255. The frames have a size and
/// no empty tile. From the next byte, a bit (0 in the frames), then the
/// codes of that codebook, a byte each in the frames: each is the length
/// of a run of pixels, transparent and opaque in turn and transparent
/// first, or 0 for 255 more pixels of the run. The runs cover the rows
/// from the top, each padded to a multiple of 32 pixels.
///
/// When the plane doesn't say where it ends, `b` goes back to its start,
/// where it was before the plane was read, so what the frame has after it
/// is looked for from there.
fn transparency(b: &mut Bits, width: usize, height: usize) -> Option<Transparency> {
    b.align();
    let start = b.count();
    let mut end = None;
    let plane = transparency_plane(b, width, height, &mut end);
    b.seek(end.unwrap_or(start));
    plane.ok()
}

/// `transparency`'s reading, which sets `end` to where the plane ends
/// once it knows.
fn transparency_plane(
    b: &mut Bits,
    width: usize,
    height: usize,
    end: &mut Option<usize>,
) -> Result<Transparency, Error> {
    if b.read(2) != 3 {
        return bad("a transparency plane without its number");
    }
    if b.read(11) != 8 {
        return bad("a transparency plane of another form");
    }
    b.skip(64); // the box of the pixels that aren't transparent
    let colour = b
        .bit()
        .then(|| [b.read(8), b.read(8), b.read(8)].map(|c| c as u8));
    if !b.bit() {
        return bad("a transparency plane without its own codebook");
    }
    let rows = b.read(4) as u8;
    if rows == 0 {
        return bad("an empty transparency codebook");
    }
    let mut desc = Desc {
        rows,
        xbits: [0; 16],
    };
    for x in &mut desc.xbits[..rows as usize] {
        *x = b.read(4) as u8;
    }
    let vlc = Vlc::new(&desc).ok_or("an invalid transparency codebook")?;
    b.align();
    let tile = b.count();
    if b.bit() {
        return bad("an empty transparency tile");
    }
    if !b.bit() {
        return bad("a transparency tile without its size");
    }
    let size = match b.read(8) {
        255 => b.read(24),
        size => size,
    } as usize;
    b.align();
    let tile_end = tile + 8 * size;
    if tile_end < b.count() {
        return bad("a transparency tile shorter than its header");
    }
    *end = Some(tile_end);
    if b.bit() {
        return bad("a transparency tile of another form");
    }
    let pitch = width.next_multiple_of(32);
    let mut padded = Vec::with_capacity(pitch * height);
    let mut transparent = true;
    while padded.len() < pitch * height {
        let run = vlc.read(b)? as usize;
        // Past the data, the reader gives zeros, which would be taken
        // for runs of 255.
        if b.count() > tile_end || b.left() < 0 {
            return bad("transparency runs past their tile");
        }
        let n = if run == 0 { 255 } else { run };
        padded.resize(padded.len() + n, transparent);
        if run != 0 {
            transparent = !transparent;
        }
    }
    if padded.len() != pitch * height {
        return bad("transparency runs past the picture");
    }
    let mask = padded
        .chunks_exact(pitch)
        .flat_map(|row| &row[..width])
        .copied()
        .collect();
    Ok(Transparency { mask, colour })
}

/// A buffer that neither `a` nor `b` is.
fn free_buffer(a: usize, b: usize) -> usize {
    (0..3).find(|&k| k != a && k != b).expect("three buffers")
}

/// The number of bands of a plane, by its subdivision code: 1, 4, or 0
/// for one not supported.
fn subdivision(b: &mut Bits) -> u32 {
    match b.read(2) {
        3 => 1,
        2 => {
            let mut ok = true;
            for _ in 0..4 {
                ok &= b.read(2) == 3;
            }
            if ok { 4 } else { 0 }
        }
        _ => 0,
    }
}

/// A tile's size in bytes: one byte, or 255 and three more.
fn tile_data_size(b: &mut Bits) -> usize {
    let mut len = 0;
    if b.bit() {
        len = b.read(8);
        if len == 255 {
            len = b.read(24);
        }
    }
    b.align();
    len as usize
}

/// Swaps the run-value table's pairs of entries a band header lists,
/// or swaps them back (`undo`, in reverse order).
fn apply_corrections(map: &mut RvMap, corr: &[(u8, u8)], undo: bool) {
    let mut swap = |&(a, b): &(u8, u8)| {
        let (a, b) = (a as usize, b as usize);
        map.run.swap(a, b);
        map.val.swap(a, b);
        let (a, b) = (a as u8, b as u8);
        if a == map.eob || b == map.eob {
            map.eob ^= a ^ b;
        }
        if a == map.esc || b == map.esc {
            map.esc ^= a ^ b;
        }
    };
    if undo {
        corr.iter().rev().for_each(&mut swap);
    } else {
        corr.iter().for_each(&mut swap);
    }
}

/// A plane's band 0 with its bias of 128 back, `w` by `h`.
fn plane_out(band: &Band, buf: usize, w: usize, h: usize, dst: &mut [u8]) {
    let src = &band.bufs[buf];
    if src.len() < band.pitch * h.saturating_sub(1) + w {
        return;
    }
    for y in 0..h {
        let row = &src[y * band.pitch..y * band.pitch + w];
        for (d, &s) in dst[y * w..y * w + w].iter_mut().zip(row) {
            *d = (s as i32 + 128).clamp(0, 255) as u8;
        }
    }
}

/// The motion compensation of one block: the prediction from `ref1`
/// (or from `ref2` alone, or the average of the two), put into `out`
/// or added to what is there.
#[allow(clippy::too_many_arguments)]
fn motion(
    band: &Band,
    out: &mut [i16],
    offs: usize,
    ref1: usize,
    ref2: Option<usize>,
    mv: (i32, i32, u32),
    mv2: Option<(i32, i32, u32)>,
    first: bool,
    add: bool,
) -> Result<(), Error> {
    let n = band.params.blk_size as usize;
    let pitch = band.pitch as i32;
    let at = |(x, y, _): (i32, i32, u32)| -> Result<usize, Error> {
        let r = offs as i32 + y * pitch + x;
        usize::try_from(r).map_err(|_| Error::Failed("motion vector before the buffer"))
    };
    let pred = |buf: usize, v: (i32, i32, u32)| -> Result<[i16; 64], Error> {
        dsp::predict(&band.bufs[buf], at(v)?, band.pitch, n, v.2)
            .ok_or(Error::Failed("motion vector past the buffer"))
    };
    let block = match (first, mv2) {
        (true, None) => pred(ref1, mv)?,
        (false, Some(v2)) => pred(ref2.ok_or("no second reference")?, v2)?,
        (true, Some(v2)) => dsp::average(
            &pred(ref1, mv)?,
            &pred(ref2.ok_or("no second reference")?, v2)?,
            n,
        ),
        (false, None) => return Ok(()),
    };
    if !dsp::put(out, offs, band.pitch, n, &block, add) {
        return bad("block past the buffer");
    }
    Ok(())
}

/// Decodes the blocks of the tile `t`'s macroblocks into `out`.
fn blocks(
    b: &mut Bits,
    band: &Band,
    t: usize,
    map: &RvMap,
    out: &mut [i16],
    ref1: usize,
    ref2: Option<usize>,
) -> Result<(), Error> {
    let prm = &band.params;
    let vlc = band.vlc.as_ref().ok_or("no block codebook")?;
    let transform = prm.transform.ok_or("no transform")?;
    let scan = prm.scan.ok_or("no scan")?;
    let blk = prm.blk_size as usize;
    let pitch = band.pitch;
    let num_blocks = if prm.mb_size as usize != blk { 4 } else { 1 };
    let quant_tab = tables::QUANT_INDEX_TO_TAB[prm.quant_mat] as usize;
    let (intra_base, inter_base): (&[u16], &[u16]) = if blk == 8 {
        (
            &tables::QUANT_8X8_INTRA[quant_tab],
            &tables::QUANT_8X8_INTER[quant_tab],
        )
    } else {
        (
            &tables::QUANT_4X4_INTRA[quant_tab.min(4)],
            &tables::QUANT_4X4_INTER[quant_tab.min(4)],
        )
    };
    let mut prev_dc = 0i32;
    let halfpel = u32::from(prm.halfpel);
    for mb in &band.tiles[t].mbs {
        let intra = mb.kind == 0;
        let quant = (prm.glob_quant + mb.q_delta as i32).clamp(0, 31) as u32;
        // The vectors in whole pixels and their half-pixel kinds.
        let split = |x: i8, y: i8| -> (i32, i32, u32) {
            let (x, y) = (x as i32, y as i32);
            if prm.halfpel {
                (x >> 1, y >> 1, (((y & 1) << 1) | (x & 1)) as u32)
            } else {
                (x, y, 0)
            }
        };
        let (mv, mv2) = if intra {
            ((0, 0, 0), None)
        } else {
            for (x, y) in [(mb.mv_x, mb.mv_y), (mb.b_mv_x, mb.b_mv_y)]
                .into_iter()
                .take(if matches!(mb.kind, 2 | 3) { 2 } else { 1 })
                .skip(if mb.kind == 2 { 1 } else { 0 })
            {
                let (dx, dy) = ((x as i32) >> halfpel, (y as i32) >> halfpel);
                let (cx, cy) = ((x as i32) & halfpel as i32, (y as i32) & halfpel as i32);
                if mb.xpos + dx < 0
                    || mb.xpos + dx + prm.mb_size + cx > pitch as i32
                    || mb.ypos + dy < 0
                    || mb.ypos + dy + prm.mb_size + cy > band.aheight as i32
                {
                    return bad("motion vector out of bounds");
                }
            }
            let second = matches!(mb.kind, 2 | 3).then(|| split(mb.b_mv_x, mb.b_mv_y));
            (split(mb.mv_x, mb.mv_y), second)
        };
        let first = mb.kind != 2;
        let mut cbp = mb.cbp;
        let mut offs = mb.offset;
        for k in 0..num_blocks {
            if k & 1 == 1 {
                offs += blk;
            } else if k == 2 {
                offs = offs - blk + blk * pitch;
            }
            if offs + (blk - 1) * pitch + blk > band.size() {
                return bad("block past the buffer");
            }
            if cbp & 1 != 0 {
                let base = if intra { intra_base } else { inter_base };
                let mut coeffs = [0i32; 64];
                let mut flags = [0u8; 8];
                let n = blk * blk;
                let mut scan_pos: i32 = -1;
                let mut sym;
                loop {
                    sym = vlc.read(b)?;
                    if sym == map.eob as u32 {
                        break;
                    }
                    let (run, val) = if sym == map.esc as u32 {
                        let run = vlc.read(b)? as i32 + 1;
                        let lo = vlc.read(b)?;
                        let hi = vlc.read(b)?;
                        (run, to_signed((hi << 6) | lo))
                    } else {
                        if sym >= 256 {
                            return bad("invalid symbol");
                        }
                        (map.run[sym as usize] as i32, map.val[sym as usize] as i32)
                    };
                    scan_pos += run;
                    if scan_pos >= n as i32 || scan_pos < 0 {
                        break;
                    }
                    let pos = scan[scan_pos as usize] as usize;
                    let q = (base[pos] as u32 * quant) >> 9;
                    let mut val = val;
                    if q > 1 {
                        let sign: i32 = if val > 0 { 1 } else { -1 };
                        val = val
                            .wrapping_mul(q as i32)
                            .wrapping_add(sign.wrapping_mul((((q ^ 1) - 1) >> 1) as i32));
                    }
                    // Kept within what a 16-bit picture can use, so that
                    // the transforms can't overflow on a damaged frame.
                    coeffs[pos] = val.clamp(-(1 << 20), 1 << 20);
                    flags[pos & (blk - 1)] |= u8::from(val != 0);
                    if scan_pos > n as i32 {
                        break;
                    }
                }
                if scan_pos < 0 || scan_pos >= n as i32 && sym != map.eob as u32 {
                    return bad("corrupt block");
                }
                if intra && transform.two_d {
                    prev_dc = prev_dc.wrapping_add(coeffs[0]).clamp(-(1 << 20), 1 << 20);
                    coeffs[0] = prev_dc;
                    flags[0] |= u8::from(prev_dc != 0);
                }
                let mut px = [0i16; 64];
                (transform.inverse)(&coeffs[..n], &flags, &mut px);
                dsp::put(out, offs, pitch, blk, &px[..n], false);
                if !intra {
                    motion(band, out, offs, ref1, ref2, mv, mv2, first, true)?;
                }
            } else if intra {
                let mut px = [0i16; 64];
                (transform.dc)(prev_dc, blk, &mut px);
                dsp::put(out, offs, pitch, blk, &px[..blk * blk], false);
            } else {
                motion(band, out, offs, ref1, ref2, mv, mv2, first, false)?;
            }
            cbp >>= 1;
        }
    }
    b.align();
    Ok(())
}

/// A tile with no data: its macroblocks inherit what the luma band's
/// have, and it is the reference moved by their vectors, or copied.
fn empty_tile(
    band: &mut Band,
    t: usize,
    reference: Option<&[Mb]>,
    mv_scale: i32,
    out: &mut [i16],
    ref1: usize,
) -> Result<(), Error> {
    let prm = band.params.clone();
    let mb_size = prm.mb_size;
    let pitch = band.pitch as i32;
    let clear_first = band.plane == 0 && band.number == 0;
    let aheight = band.aheight as i32;
    let tile = &mut band.tiles[t];
    let count = ((tile.width + mb_size - 1) / mb_size) * ((tile.height + mb_size - 1) / mb_size);
    if count as usize != tile.mbs.len() {
        return bad("macroblock count mismatch");
    }
    let mut need_mc = false;
    let mut offs = tile.ypos * pitch + tile.xpos;
    let mut k = 0;
    for y in (tile.ypos..tile.ypos + tile.height).step_by(mb_size as usize) {
        let mut mb_offset = offs;
        for x in (tile.xpos..tile.xpos + tile.width).step_by(mb_size as usize) {
            let mb = &mut tile.mbs[k];
            mb.xpos = x;
            mb.ypos = y;
            mb.offset = mb_offset as usize;
            mb.kind = 1;
            mb.cbp = 0;
            if clear_first {
                mb.q_delta = prm.glob_quant as i8;
                mb.mv_x = 0;
                mb.mv_y = 0;
            }
            if let Some(r) = reference.and_then(|r| r.get(k)) {
                if prm.inherit_qdelta {
                    mb.q_delta = r.q_delta;
                }
                if prm.inherit_mv {
                    if mv_scale != 0 {
                        mb.mv_x = scale_mv(r.mv_x as i32, mv_scale) as i8;
                        mb.mv_y = scale_mv(r.mv_y as i32, mv_scale) as i8;
                    } else {
                        mb.mv_x = r.mv_x;
                        mb.mv_y = r.mv_y;
                    }
                    need_mc |= mb.mv_x != 0 || mb.mv_y != 0;
                    let s = u32::from(prm.halfpel);
                    let (dx, dy) = ((mb.mv_x as i32) >> s, (mb.mv_y as i32) >> s);
                    let (cx, cy) = ((mb.mv_x as i32) & s as i32, (mb.mv_y as i32) & s as i32);
                    if x + dx < 0
                        || x + dx + mb_size + cx > pitch
                        || y + dy < 0
                        || y + dy + mb_size + cy > aheight
                    {
                        return bad("motion vector out of bounds");
                    }
                }
            }
            k += 1;
            mb_offset += mb_size;
        }
        offs += mb_size * pitch;
    }
    let band = &*band;
    let tile = &band.tiles[t];
    if prm.inherit_mv && need_mc {
        let blk = prm.blk_size as usize;
        let num_blocks = if mb_size as usize != blk { 4 } else { 1 };
        for mb in &tile.mbs {
            let (mut x, mut y) = (mb.mv_x as i32, mb.mv_y as i32);
            let kind = if prm.halfpel {
                let k = (((y & 1) << 1) | (x & 1)) as u32;
                x >>= 1;
                y >>= 1;
                k
            } else {
                0
            };
            for k in 0..num_blocks {
                let o = mb.offset + blk * ((k & 1) + usize::from(k & 2 != 0) * band.pitch);
                motion(band, out, o, ref1, None, (x, y, kind), None, true, false)?;
            }
        }
    } else {
        let src = &band.bufs[ref1];
        for row in 0..tile.height as usize {
            let at = (tile.ypos as usize + row) * band.pitch + tile.xpos as usize;
            let w = tile.width as usize;
            if at + w > src.len() || at + w > out.len() {
                return bad("tile past the buffer");
            }
            out[at..at + w].copy_from_slice(&src[at..at + w]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_come_from_the_low_bit_up() {
        let mut b = Bits::new(&[0xF8, 0xFF, 0x03]);
        assert_eq!(b.read(18), 0x3_FFF8);
        assert_eq!(b.read(8), 0);
        assert_eq!(b.left(), -2);
    }

    #[test]
    fn codes_are_read_from_their_high_bit() {
        // Descriptor {2 rows: 1 bit, 1 bit}: codes 00, 01 (row 0, with
        // its 0) and 10, 11 (row 1, the last, no 0).
        let desc = Desc {
            rows: 2,
            xbits: [1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        };
        let vlc = Vlc::new(&desc).unwrap();
        // The bits 1, 1 (symbol 3) then 0, 1 (symbol 1), low bit first.
        let mut b = Bits::new(&[0b1011]);
        assert_eq!(vlc.read(&mut b).unwrap(), 3);
        assert_eq!(vlc.read(&mut b).unwrap(), 1);
    }

    #[test]
    fn signed_codes_have_their_sign_in_the_low_bit() {
        assert_eq!([0, 1, 2, 3, 4].map(to_signed), [0, 1, -1, 2, -2]);
    }

    #[test]
    fn the_header_selects_the_codebook_and_leaves_the_next_bits_for_the_decoder() {
        // With no selector, 0101 starts with macroblock symbol 0
        // (one bit) or block symbol 5 (0 followed by 101).
        for (blocks, symbol, used) in [(false, 0, 1), (true, 5, 4)] {
            let mut bits = Bits::new(&[0b1010]);
            let table = read_huffman(&mut bits, false, blocks).unwrap();
            assert_eq!(table.read(&mut bits).unwrap(), symbol);
            assert_eq!(bits.count(), used);
        }

        // Block table 1 takes two bits after the leading zero. The
        // selector 1 (low bit first), code 011 and next code 000.
        let mut bits = Bits::new(&[0b0011_0001, 0]);
        let table = read_huffman(&mut bits, true, true).unwrap();
        assert_eq!(table.read(&mut bits).unwrap(), 3);
        assert_eq!(table.read(&mut bits).unwrap(), 0);
        assert_eq!(bits.count(), 9);
    }

    #[test]
    fn a_custom_codebook_with_no_rows_is_refused() {
        let mut bits = Bits::new(&[7]);
        assert!(read_huffman(&mut bits, true, false).is_err());
    }

    /// A writer of bits, from the low bit of each byte up.
    #[derive(Default)]
    struct Writer {
        bytes: Vec<u8>,
        pos: usize,
    }

    impl Writer {
        fn put(&mut self, n: u32, value: u32) {
            for i in 0..n {
                if self.pos.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                let bit = (value >> i & 1) as u8;
                *self.bytes.last_mut().unwrap() |= bit << (self.pos % 8);
                self.pos += 1;
            }
        }

        fn align(&mut self) {
            self.pos = self.pos.next_multiple_of(8);
        }

        /// A code of the codebook of one row of 8 bits: the symbol, from
        /// its high bit.
        fn code(&mut self, symbol: u8) {
            for i in (0..8).rev() {
                self.put(1, u32::from(symbol >> i & 1));
            }
        }
    }

    /// A transparency plane with the colour (255, 39, 251) and a
    /// codebook of one row of 8 bits, whose tile holds `runs`, and then
    /// a byte of 0xAA after it.
    fn plane(runs: &[u8]) -> Vec<u8> {
        let mut w = Writer::default();
        w.put(2, 3);
        w.put(11, 8);
        w.put(32, 0);
        w.put(32, 0);
        w.put(1, 1);
        for c in [255, 39, 251] {
            w.put(8, c);
        }
        w.put(1, 1);
        w.put(4, 1);
        w.put(4, 8);
        w.align();
        let tile = w.bytes.len();
        w.put(1, 0);
        w.put(1, 1);
        w.put(8, 0); // the size, set below
        w.align();
        w.put(1, 0);
        for &r in runs {
            w.code(r);
        }
        w.align();
        let size = w.bytes.len() - tile;
        let mut bytes = w.bytes;
        bytes[tile] |= (size << 2) as u8;
        bytes[tile + 1] |= (size >> 6) as u8;
        bytes.push(0xAA);
        bytes
    }

    #[test]
    fn a_transparency_plane_gives_runs_of_transparent_and_opaque_pixels() {
        // 4 by 2, so rows of 32: 2 transparent pixels, 1 opaque, then
        // 255 + 6 transparent, which pass the picture.
        let data = plane(&[2, 1, 0, 6]);
        let mut b = Bits::new(&data);
        assert_eq!(transparency(&mut b, 4, 2), None);
        // Then 29 + 32: to the end of the picture.
        let data = plane(&[2, 1, 61]);
        let mut b = Bits::new(&data);
        let t = transparency(&mut b, 4, 2).unwrap();
        assert_eq!(t.colour, Some([255, 39, 251]));
        let (t_, o_) = (true, false);
        assert_eq!(t.mask, [t_, t_, o_, t_, t_, t_, t_, t_]);
        // The reader is after the tile.
        assert_eq!(b.read(8), 0xAA);
    }

    #[test]
    fn a_code_of_0_is_255_more_pixels_of_the_run() {
        // 32 by 32 (rows of 32, 1024 pixels): 3 transparent, 255 + 255
        // + 2 opaque, then 509 transparent.
        let data = plane(&[3, 0, 0, 2, 0, 254]);
        let mut b = Bits::new(&data);
        let t = transparency(&mut b, 32, 32).unwrap();
        let opaque: Vec<usize> = (0..1024).filter(|&i| !t.mask[i]).collect();
        assert_eq!(opaque, (3..515).collect::<Vec<_>>());
        // Rows of 8 are padded to 32 too.
        let data = plane(&[3, 0, 0, 2, 0, 254]);
        let t = transparency(&mut Bits::new(&data), 8, 32).unwrap();
        let opaque_at = |x: usize, y: usize| !t.mask[y * 8 + x];
        assert!(!opaque_at(2, 0) && opaque_at(3, 0) && opaque_at(7, 0));
        assert!(opaque_at(0, 15) && opaque_at(2, 16) && !opaque_at(3, 16));
    }

    #[test]
    fn a_transparency_plane_of_another_form_gives_none() {
        // Bits 2 to 12 other than 8. Where the plane ends isn't known,
        // so the reader goes back to its start.
        let mut data = plane(&[2, 1, 61]);
        data[0] |= 0x10;
        let mut b = Bits::new(&data);
        assert_eq!(transparency(&mut b, 4, 2), None);
        assert_eq!(b.count(), 0);
        // A tile's size of 1 byte, less than its header's 2 (at bytes
        // 14 and 15): that isn't where the plane ends either.
        let mut data = plane(&[2, 1, 61]);
        data[14] = 1 << 2 | 2;
        data[15] = 0;
        let mut b = Bits::new(&data);
        assert_eq!(transparency(&mut b, 4, 2), None);
        assert_eq!(b.count(), 0);
        // A tile whose first bit after its size is 1 (at byte 16, after
        // a header of 111 bits and the tile's 10). The tile has its
        // size, so the reader goes past it.
        let mut data = plane(&[2, 1, 61]);
        data[16] |= 1;
        let mut b = Bits::new(&data);
        assert_eq!(transparency(&mut b, 4, 2), None);
        assert_eq!(b.read(8), 0xAA);
    }

    #[test]
    fn a_transparency_plane_cut_short_gives_none() {
        // 32 by 8: 1 transparent pixel, then 255 opaque. Its codes are
        // in bytes 16 to 18.
        let data = plane(&[1, 0]);
        let t = transparency(&mut Bits::new(&data), 32, 8).unwrap();
        assert_eq!(t.mask, [vec![true], vec![false; 255]].concat());
        // Without byte 18, the reader's zeros would make the same runs.
        let mut data = plane(&[1, 0]);
        data.truncate(18);
        assert_eq!(transparency(&mut Bits::new(&data), 32, 8), None);
    }

    #[test]
    fn chroma_inherits_both_vectors_of_a_bidirectional_macroblock() {
        // With the second one left at 0, Age of Empires' moving films had
        // red and blue blotches in every bidirectional frame.
        let d = Decoder {
            frame_type: BIDIR,
            mb_vlc: Some(static_vlcs()[7].clone()),
            ..Decoder::new()
        };
        let mut band = Band {
            plane: 1,
            width: 32,
            height: 32,
            pitch: 32,
            aheight: 32,
            params: Params {
                mb_size: 4,
                blk_size: 4,
                inherit_mv: true,
                ..Params::default()
            },
            tiles: vec![Tile {
                xpos: 16,
                ypos: 16,
                width: 4,
                height: 4,
                mb_size: 4,
                mbs: vec![Mb::default()],
            }],
            ..Band::default()
        };
        for kind in [2, 3] {
            let luma = Mb {
                kind,
                mv_x: 4,
                mv_y: -4,
                b_mv_x: -8,
                b_mv_y: 12,
                ..Mb::default()
            };
            // A macroblock that isn't empty, of no coded block.
            d.mb_info(&mut Bits::new(&[0]), &mut band, 0, Some(&[luma]), 2)
                .unwrap();
            let mb = band.tiles[0].mbs[0];
            assert_eq!((mb.kind, mb.mv_x, mb.mv_y), (kind, 1, -1));
            assert_eq!((mb.b_mv_x, mb.b_mv_y), (-2, 3));
        }
    }

    #[test]
    fn a_frame_without_a_start_code_is_refused() {
        let mut d = Decoder::new();
        assert!(d.decode(&[0; 16]).is_err());
        assert!(d.picture().is_none());
        // A null frame before any picture.
        assert!(d.decode(&[0xF8, 0xFF, 0x17, 0]).is_err());
    }

    /// What the one macroblock of each plane of a test frame is.
    #[derive(Clone, Copy)]
    enum Block {
        /// A flat picture of this level.
        Level(i8),
        /// The reference's.
        Reference,
        /// A bidirectional frame's second reference's.
        Second,
        /// None: each band is one empty tile.
        Empty,
    }

    /// A frame of 16 by 16 pixels. `field` is the header's field that is 2
    /// in an inter frame sent ahead.
    fn frame(kind: u32, field: Option<u32>, block: Block) -> Vec<u8> {
        let mut w = Writer::default();
        w.put(18, 0x3_FFF8);
        w.put(3, kind);
        w.put(4, 0); // no transparency, sync bit, size or lock word
        if kind >= NULL_FIRST {
            w.bytes.resize(14, 0);
            return w.bytes;
        }
        w.put(3, 7);
        w.put(16, 16);
        w.put(16, 16);
        w.put(3, 0); // one tile, YVU9
        w.put(4, 0xF); // a band in each plane
        w.put(7, 0); // the default codebooks, no number, in_q or such
        w.put(5, 31); // the quantizer
        w.put(1, field.is_some().into());
        if let Some(field) = field {
            w.put(3, field);
        }
        w.put(3, 0);
        w.align();
        // The bits of a block's code, which give its symbol.
        let map = &tables::RVMAPS[8];
        let code = |symbol: u16| {
            let table = &static_vlcs()[15].table;
            let at = table.iter().position(|&(s, n)| s == symbol && n != 0);
            let at = at.unwrap();
            (table[at].1.into(), at as u32)
        };
        for plane in 0..3 {
            w.put(2, plane);
            w.put(9, 0);
            w.put(2, if plane == 0 { 0 } else { 2 }); // the blocks' size
            w.put(2, 0);
            w.put(5, 31);
            w.put(1, 0);
            w.put(5, if plane == 0 { 0 } else { 10 }); // Haar
            w.put(4, if plane == 0 { 0 } else { 5 }); // the scan
            w.put(5, 0);
            w.put(3, 0);
            w.align();
            if matches!(block, Block::Empty) {
                w.put(1, 1);
                w.align();
                continue;
            }
            let tile = w.bytes.len();
            w.put(2, 2); // a tile with its size
            w.put(8, 0);
            w.align();
            let coded = plane == 0 && matches!(block, Block::Level(_));
            w.put(1, matches!(block, Block::Reference).into());
            if !matches!(block, Block::Reference) {
                let second = matches!(block, Block::Second);
                match kind {
                    INTRA | INTRA1 => {}
                    BIDIR => w.put(2, if second { 2 } else { 0 }),
                    _ => w.put(1, 0),
                }
                w.put(if plane == 0 { 4 } else { 1 }, coded.into());
                // The quantizer's change, or the vector: codes of 0.
                let zeros = if coded { 1 } else { 2 * u32::from(second) };
                w.put(zeros, 0);
            }
            w.align();
            if let (true, Block::Level(level)) = (coded, block) {
                // 16 for each level: twice that less 1, as its sign is the
                // low bit, in the run's escape of a low and a high part.
                let value = 32 * level as u16 - 1;
                let symbols = [map.esc.into(), 0, value & 63, value >> 6, map.eob.into()];
                for (n, bits) in symbols.map(code) {
                    w.put(n, bits);
                }
                w.align();
            }
            let size = (w.bytes.len() - tile) as u8;
            w.bytes[tile] |= size << 2;
            w.bytes[tile + 1] |= size >> 6;
        }
        w.bytes
    }

    /// A key frame of `level`, with the inter frame of the level `hidden`
    /// in its packet.
    fn key(level: i8, hidden: Option<i8>) -> Vec<u8> {
        let mut data = frame(INTRA, Some(0), Block::Level(level));
        data.push(0); // the version string
        data.resize(data.len() + 8 - (data.len() & 3), 0);
        if let Some(level) = hidden {
            data.extend(frame(INTER, Some(2), Block::Level(level)));
        }
        data
    }

    /// The level of the picture shown after each packet, or None after one
    /// that is refused.
    fn shown(packets: &[Vec<u8>]) -> Vec<Option<i8>> {
        let luma = |level: i8| {
            let mut d = Decoder::new();
            d.decode(&key(level, None)).unwrap();
            d.picture().unwrap().y.clone()
        };
        let levels: Vec<Vec<u8>> = (1..=5).map(luma).collect();
        for (i, l) in levels.iter().enumerate() {
            assert!(l.iter().all(|p| *p == l[0]) && !levels[..i].contains(l));
        }
        let mut d = Decoder::new();
        packets
            .iter()
            .map(|p| {
                d.decode(p).ok()?;
                let y = &d.picture().unwrap().y;
                Some(levels.iter().position(|l| l == y).unwrap() as i8 + 1)
            })
            .collect()
    }

    fn ahead(level: i8) -> Vec<u8> {
        frame(INTER, Some(2), Block::Level(level))
    }

    fn bidir(block: Block) -> Vec<u8> {
        frame(BIDIR, Some(0), block)
    }

    fn droppable() -> Vec<u8> {
        frame(INTER_NOREF, Some(0), Block::Reference)
    }

    fn null_last() -> Vec<u8> {
        frame(NULL_LAST, None, Block::Reference)
    }

    #[test]
    fn inter_frames_sent_ahead_show_after_their_bidirectional_frames() {
        // Age of Empires' films: with each inter frame shown at once, the
        // film jumped ahead, and back to the key frame's at the null one.
        let packets = [
            key(1, Some(2)),
            bidir(Block::Reference),
            bidir(Block::Second),
            ahead(3),
            bidir(Block::Reference),
            bidir(Block::Second),
            ahead(4),
            null_last(),
            droppable(),
            key(5, Some(1)),
            null_last(),
        ];
        let levels = [1, 1, 2, 2, 2, 3, 3, 4, 4, 5, 1];
        assert_eq!(shown(&packets), levels.map(Some));
    }

    #[test]
    fn inter_frames_of_a_film_without_bidirectional_ones_show_at_once() {
        let inter = |level| frame(INTER, None, Block::Level(level));
        let null = frame(NULL_FIRST, None, Block::Reference);
        let packets = [key(1, None), null.clone(), inter(2), inter(3), null];
        assert_eq!(shown(&packets), [1, 1, 2, 3, 3].map(Some));
        // Nor is there a picture to show for one sent ahead, but what
        // comes after it can be made from it.
        let packets = [key(1, None), ahead(2), bidir(Block::Second), null_last()];
        assert_eq!(shown(&packets), [Some(1), None, Some(2), Some(2)]);
    }

    #[test]
    fn an_empty_tile_of_a_key_frame_copies_the_older_reference() {
        // Refusing the key frame would stop the film up to the next one.
        let empty = frame(INTRA, Some(0), Block::Empty);
        assert!(Decoder::new().decode(&empty).is_ok());
        let after = frame(INTER, None, Block::Reference);
        let packets = [key(1, None), empty.clone(), after];
        assert_eq!(shown(&packets), [1, 1, 1].map(Some));
        let packets = [key(1, Some(2)), ahead(3), empty];
        assert_eq!(shown(&packets), [1, 2, 2].map(Some));
    }

    #[test]
    fn a_frame_without_its_references_is_refused() {
        // The null frame has shown the newer picture, so the bidirectional
        // one lacks its second reference.
        let packets = [
            key(1, Some(2)),
            null_last(),
            bidir(Block::Reference),
            ahead(3),
            bidir(Block::Second),
            // This one is made from the older picture, and drops the newer.
            droppable(),
            ahead(4),
        ];
        let levels = [1, 2, 0, 2, 3, 2, 2].map(|l| (l != 0).then_some(l));
        assert_eq!(shown(&packets), levels);
        // After a second null frame, nothing decodes up to a key frame.
        let packets = [
            key(1, Some(2)),
            null_last(),
            null_last(),
            ahead(3),
            droppable(),
            key(4, Some(5)),
            bidir(Block::Second),
        ];
        let levels = [1, 2, 0, 0, 0, 4, 5].map(|l| (l != 0).then_some(l));
        assert_eq!(shown(&packets), levels);
    }

    #[test]
    fn an_inter_frame_not_sent_ahead_is_made_from_the_older_reference() {
        for field in [None, Some(0)] {
            let packets = [
                key(1, Some(2)),
                frame(INTER, field, Block::Reference),
                // It is both references now.
                droppable(),
                bidir(Block::Second),
            ];
            let levels = [Some(1), Some(1), Some(1), None];
            assert_eq!(shown(&packets), levels, "{field:?}");
        }
    }

    #[test]
    fn a_frame_without_a_picture_has_the_codec_s_answer() {
        let mut d = Decoder::new();
        let mut answer = |packet: &[u8]| {
            let _ = d.decode(packet);
            d.answer()
        };
        assert_eq!(answer(&key(1, None)), 0);
        assert_eq!(answer(&bidir(Block::Second)), 1);
        // With no picture sent ahead of it, this one has none to show.
        assert_eq!(answer(&ahead(2)), -100);
        // A height of 24, 16 bits after the 30 of the header before it.
        let mut larger = ahead(3);
        larger[3] ^= 0b0010_0000;
        assert_eq!(answer(&larger), -201);
        // That one changed nothing.
        assert_eq!(answer(&bidir(Block::Second)), 0);
        assert_eq!(answer(&[0; 20]), -100);
        assert_eq!(answer(&null_last()), 0);
        assert_eq!(answer(&null_last()), 1);
    }

    #[test]
    fn a_damaged_frame_in_the_key_frame_s_packet_still_counts_as_one() {
        let mut packet = key(1, Some(2));
        let end = packet.len() - 20;
        packet.truncate(end);
        let packets = [packet, bidir(Block::Second), ahead(3), bidir(Block::Second)];
        assert_eq!(shown(&packets), [Some(1), None, Some(1), Some(3)]);
    }

    #[test]
    fn a_repeat_is_refused_once_the_references_are_lost() {
        let repeat = || frame(NULL_FIRST, None, Block::Reference);
        let packets = [key(1, None), repeat(), null_last(), repeat()];
        assert_eq!(shown(&packets), [Some(1), Some(1), None, None]);
    }

    #[test]
    fn a_key_frame_shows_without_the_end_of_its_version_string() {
        let mut packet = key(1, None);
        let end = packet.len() - 8;
        packet.truncate(end);
        packet.extend([0xFF; 24]);
        assert_eq!(shown(&[packet, droppable()]), [Some(1), Some(1)]);
    }

    #[test]
    fn a_damaged_inter_frame_not_sent_ahead_leaves_the_older_reference() {
        let mut damaged = frame(INTER, Some(0), Block::Level(3));
        damaged.truncate(20);
        let packets = [
            key(1, Some(2)),
            damaged,
            bidir(Block::Second),
            droppable(),
            ahead(4),
            bidir(Block::Second),
        ];
        let levels = [Some(1), None, None, Some(1), Some(1), Some(4)];
        assert_eq!(shown(&packets), levels);
    }

    #[test]
    fn a_key_frame_of_another_size_stops_the_film_up_to_the_next_one() {
        let mut d = Decoder::new();
        d.expect(16, 16);
        // A height of 24, as above.
        let mut larger = key(3, None);
        larger[3] ^= 0b0010_0000;
        let packets = [
            key(1, Some(2)),
            larger,
            bidir(Block::Second),
            null_last(),
            key(4, None),
        ];
        let answers = packets.map(|p| {
            let _ = d.decode(&p);
            d.answer()
        });
        assert_eq!(answers, [0, -201, -201, -201, 0]);
    }

    #[test]
    fn a_damaged_inter_frame_leaves_the_one_before_as_the_reference() {
        let mut damaged = ahead(3);
        damaged.truncate(20);
        let packets = [
            key(1, Some(2)),
            damaged,
            bidir(Block::Reference),
            ahead(4),
            bidir(Block::Second),
        ];
        let levels = [1, 0, 0, 2, 4].map(|l| (l != 0).then_some(l));
        assert_eq!(shown(&packets), levels);
    }
}
