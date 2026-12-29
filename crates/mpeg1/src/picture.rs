//! MPEG-1 video (ISO/IEC 11172-2), decoded a picture at a time.
//!
//! `oxideav-mpeg12video`'s own sequence driver decodes a whole stream at
//! once and refuses a B picture that comes before two anchors, which a
//! closed group's first ones do: they predict backward only. So this
//! drives its per-picture functions itself, with the one anchor in the
//! place of both for those.

use crate::FrameBuffer;
use oxideav_mpeg12video::inter_reconstruction::ReferenceFrames;
use oxideav_mpeg12video::mpeg1_picture::{
    Mpeg1InterParams, Mpeg1PictureParams, decode_mpeg1_inter_picture, decode_mpeg1_intra_picture,
};
use oxideav_mpeg12video::picture_header::{Mpeg2PictureHeader, PictureCodingType};
use oxideav_mpeg12video::quant_matrix_extension::QuantiserMatrixPayload;
use oxideav_mpeg12video::sequence_header::Mpeg2SequenceHeader;

/// The rates of frame_rate_code 1 to 8, in frames a second.
const RATES: [(u32, u32); 8] = [
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
];

/// The largest picture decoded: MPEG-1's constrained parameters are
/// 768 by 576, and nothing bigger is wanted of a 1990s file.
const MAX_SIZE: u32 = 1024;

/// The frame rate of `code`, if the standard has one for it.
pub fn rate(code: u8) -> Option<(u32, u32)> {
    RATES.get((code as usize).wrapping_sub(1)).copied()
}

/// A sequence header: the pictures' geometry and quantiser matrices.
#[derive(Clone, Copy, Debug)]
pub struct Sequence {
    params: Mpeg1PictureParams,
    /// As it is in the header, whether the standard knows it or not.
    pub frame_rate_code: u8,
}

impl Sequence {
    /// The sequence header at the start of `region`.
    pub fn parse(region: &[u8]) -> Option<Sequence> {
        let h = Mpeg2SequenceHeader::parse(region).ok()?;
        let raster = |zz: [u8; 64]| QuantiserMatrixPayload { bytes: zz }.to_matrix();
        let intra = h
            .intra_quant
            .map(raster)
            .unwrap_or(oxideav_mpeg12video::dequantize::DEFAULT_INTRA_QUANT);
        let params = Mpeg1PictureParams::default()
            .with_width(h.width as usize)
            .with_height(h.height as usize)
            .with_intra_quant(intra)
            .with_non_intra_quant(h.non_intra_quant.map(raster).unwrap_or([[16; 8]; 8]));
        Some(Sequence {
            params,
            frame_rate_code: h.frame_rate_code,
        })
    }

    /// The pictures' width and height, if they are of a size to decode.
    pub fn size(&self) -> Option<(u32, u32)> {
        let (w, h) = (self.params.width as u32, self.params.height as u32);
        ((1..=MAX_SIZE).contains(&w) && (1..=MAX_SIZE).contains(&h)).then_some((w, h))
    }
}

/// Where the picture at the start of `region` shows in its group: its
/// temporal reference.
pub fn temporal_reference(region: &[u8]) -> Option<u16> {
    Some(Mpeg2PictureHeader::parse(region).ok()?.temporal_reference)
}

/// The f_codes of a stream as the standard has them (`Decoder::picture`).
pub fn standard(_temporal_reference: u16, f_code: u8) -> u8 {
    f_code
}

/// The anchors the next pictures are predicted from. `T` says when a
/// picture shows, in whatever its owner counts in.
#[derive(Clone)]
pub struct Decoder<T> {
    pub sequence: Option<Sequence>,
    /// The older and the newer anchor, and when the newer one shows, while
    /// it waits for the B pictures before it.
    pub past: Option<FrameBuffer>,
    pub future: Option<FrameBuffer>,
    pub held: Option<T>,
}

impl<T> Default for Decoder<T> {
    fn default() -> Self {
        Decoder {
            sequence: None,
            past: None,
            future: None,
            held: None,
        }
    }
}

impl<T> Decoder<T> {
    /// Decodes the picture `region`, which shows at `at`, and returns the
    /// one that shows next, if this one brings it: itself for a B picture,
    /// the anchor held so far for an anchor. `region` ends with the start
    /// code after the picture's last slice. `f_code` gives the true f_code
    /// for the picture's temporal reference and the one in its header.
    pub fn picture(
        &mut self,
        region: &[u8],
        at: T,
        f_code: impl Fn(u16, u8) -> u8,
    ) -> Option<(T, FrameBuffer)> {
        let params = self.sequence.filter(|s| s.size().is_some())?.params;
        let header = Mpeg2PictureHeader::parse(region).ok()?;
        let f_code = |f: Option<u8>| f.map_or(1, |f| f_code(header.temporal_reference, f));
        let inter = Mpeg1InterParams {
            base: params,
            picture_coding_type: header.picture_coding_type,
            forward_f_code: f_code(header.fwd_f_code),
            full_pel_forward_vector: header.full_pel_forward_vector.unwrap_or(false),
            backward_f_code: f_code(header.bwd_f_code),
            full_pel_backward_vector: header.full_pel_backward_vector.unwrap_or(false),
        };
        match header.picture_coding_type {
            PictureCodingType::Intra | PictureCodingType::Predictive => {
                let frame = if header.picture_coding_type == PictureCodingType::Intra {
                    decode_mpeg1_intra_picture(region, &params).ok()?.0
                } else {
                    let refs = ReferenceFrames::forward_only(self.future.as_ref()?);
                    decode_mpeg1_inter_picture(region, &inter, refs).ok()?.0
                };
                let shows = self.take_held();
                self.past = self.future.replace(frame);
                self.held = Some(at);
                shows
            }
            PictureCodingType::Bidirectional => {
                let future = self.future.as_ref()?;
                let past = self.past.as_ref().unwrap_or(future);
                let refs = ReferenceFrames::bidirectional(past, future);
                let frame = decode_mpeg1_inter_picture(region, &inter, refs).ok()?.0;
                Some((at, frame))
            }
            _ => None,
        }
    }

    /// The anchor held so far, once no picture shows before it any more.
    pub fn take_held(&mut self) -> Option<(T, FrameBuffer)> {
        let frame = self.held.as_ref().and(self.future.clone())?;
        Some((self.held.take()?, frame))
    }
}
