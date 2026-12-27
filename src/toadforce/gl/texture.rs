//! A texture's images in card memory as the texels the host keeps.
//!
//! The host's texture has what `raster::texel` decodes: four bytes a
//! texel, whatever the format, with the palette looked up and the
//! blocks taken apart by the software renderer's own decoder. A format
//! so reads the same in both renderers ("Texels" in
//! `docs/toadforce.md`). A texture with a colour key has a second
//! image, a byte a texel, that marks the texels whose pixel is the key:
//! the key is compared with the pixel, which the decoded texel no
//! longer is.

use crate::toadforce::format::Format;
use crate::toadforce::level1::Texture;
use crate::toadforce::raster::texel;

/// The `N` bytes at `at`, or zeroes when they aren't all in the
/// memory, as `raster::mem::Mem::read` gives them.
fn read<const N: usize>(memory: &[u8], at: usize) -> [u8; N] {
    at.checked_add(N)
        .and_then(|end| memory.get(at..end))
        .map_or([0; N], |bytes| bytes.try_into().unwrap())
}

/// One image of a texture as the host keeps it.
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red and alpha of each texel, a row after another.
    pub texels: Vec<u8>,
    /// For a texture with a colour key, 255 for each texel whose pixel
    /// has the key's value and 0 for the others.
    pub keyed: Option<Vec<u8>>,
}

/// Whether the colour key of a texture of `format` can be told from
/// its pixels. A block format has no pixel values.
pub fn has_key(format: Format) -> bool {
    format.block_bytes().is_none()
}

/// The pixels of an image that has no blocks, and where their texels
/// go.
struct Pixels<'a> {
    memory: &'a [u8],
    offset: usize,
    pitch: usize,
    width: usize,
    texels: &'a mut [u8],
    /// Where the texels whose pixel has the value `key`, in the bits
    /// `defined`, are marked.
    keyed: Option<&'a mut [u8]>,
    key: u32,
    defined: u32,
}

impl Pixels<'_> {
    /// Decode the image's pixels of `N` bytes with `texel`. A pixel whose
    /// bytes aren't all in the memory is 0.
    #[inline(always)]
    fn decode<const N: usize>(&mut self, texel: impl Fn(u32) -> texel::Rgba) {
        let width = self.width.max(1);
        let value = |pixel: &[u8; N]| {
            let mut word = [0; 4];
            word[..N].copy_from_slice(pixel);
            u32::from_le_bytes(word)
        };
        let mut past = Vec::new();
        for (y, row) in self.texels.chunks_exact_mut(width * 4).enumerate() {
            let at = self.offset + y * self.pitch;
            let whole = at
                .checked_add(width * N)
                .and_then(|end| self.memory.get(at..end));
            let bytes = match whole {
                Some(bytes) => bytes,
                None => {
                    past.clear();
                    past.extend((0..width).flat_map(|x| read::<N>(self.memory, at + x * N)));
                    &past
                }
            };
            let pixels = bytes.as_chunks::<N>().0;
            for (to, pixel) in row.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
                *to = texel(value(pixel));
            }
            if let Some(keyed) = &mut self.keyed {
                for (to, pixel) in keyed[y * width..][..width].iter_mut().zip(pixels) {
                    let is = value(pixel) & self.defined == self.key;
                    *to = if is { 255 } else { 0 };
                }
            }
        }
    }
}

/// The image of `face` of `level` of `t`, from card memory.
pub fn decode(t: &Texture, level: u32, face: u32, memory: &[u8]) -> Image {
    let (width, height) = t.level_size(level);
    let (offset, pitch) = t.image(level, face);
    let (offset, pitch) = (offset as usize, pitch as usize);
    let mut texels = vec![0u8; (width * height * 4) as usize];
    let key = t.key.filter(|_| has_key(t.format));
    let mut keyed = key.map(|_| vec![0u8; (width * height) as usize]);
    if let Some(size) = t.format.block_bytes() {
        let size = size as usize;
        for by in 0..height.div_ceil(4) {
            for bx in 0..width.div_ceil(4) {
                let at = offset + by as usize * pitch + bx as usize * size;
                let block = if size == 8 {
                    texel::block(t.format, &read::<8>(memory, at))
                } else {
                    texel::block(t.format, &read::<16>(memory, at))
                };
                for (i, texel) in block.iter().enumerate() {
                    let (x, y) = (bx * 4 + i as u32 % 4, by * 4 + i as u32 / 4);
                    if x < width && y < height {
                        let to = ((y * width + x) * 4) as usize;
                        texels[to..to + 4].copy_from_slice(texel);
                    }
                }
            }
        }
    } else {
        let mut pixels = Pixels {
            memory,
            offset,
            pitch,
            width: width as usize,
            texels: &mut texels,
            keyed: keyed.as_deref_mut(),
            key: key.unwrap_or(0),
            defined: t.format.defined_bits(),
        };
        // Each format has a loop of its own, whose decoder is made for
        // the format alone.
        macro_rules! decode {
            ($n:literal, $format:ident) => {
                pixels.decode::<$n>(|v| texel::decode(Format::$format, v))
            };
        }
        match t.format {
            Format::P8 => {
                let palette = t.palette.unwrap_or(0) as usize;
                let colours: [_; 256] = std::array::from_fn(|i| read::<4>(memory, palette + i * 4));
                pixels.decode::<1>(|v| colours[v as usize & 0xFF]);
            }
            Format::A8 => decode!(1, A8),
            Format::L8 => decode!(1, L8),
            Format::A8L8 => decode!(2, A8L8),
            Format::R5G6B5 => decode!(2, R5G6B5),
            Format::X1R5G5B5 => decode!(2, X1R5G5B5),
            Format::A1R5G5B5 => decode!(2, A1R5G5B5),
            Format::A4R4G4B4 => decode!(2, A4R4G4B4),
            Format::X8R8G8B8 => decode!(4, X8R8G8B8),
            Format::A8R8G8B8 => decode!(4, A8R8G8B8),
            format => match format.bytes() {
                1 => pixels.decode::<1>(|v| texel::decode(format, v)),
                2 => pixels.decode::<2>(|v| texel::decode(format, v)),
                _ => pixels.decode::<4>(|v| texel::decode(format, v)),
            },
        }
    }
    Image {
        width,
        height,
        texels,
        keyed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toadforce::raster::mem::Mem;
    use crate::toadforce::raster::sample::{Sampler, Tex};

    /// Every format's image is what the software sampler reads texel
    /// by texel, with a palette, a pitch wider than a row, and an image
    /// that ends past the memory.
    #[test]
    fn an_image_has_the_texels_the_software_sampler_reads() {
        use Format::*;
        let formats = [
            P8, A8, L8, A8L8, R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4, X8R8G8B8, A8R8G8B8, V8U8,
            L6V5U5, X8L8V8U8, DXT1, DXT2, DXT3, DXT4, DXT5,
        ];
        for format in formats {
            let mut memory: Vec<u8> = (0..4096u32)
                .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
                .collect();
            let line = format.line_bytes(8) as u32;
            let texture = Texture {
                format,
                width: 8,
                height: 4,
                levels: 2,
                palette: (format == P8).then_some(1024),
                key: Some(memory[0] as u32),
                images: vec![(0, line + 4), (4096 - line - 2, line)],
                ..Texture::default()
            };
            let images = [0, 1].map(|level| decode(&texture, level, 0, &memory));
            let tex = Tex::new(texture.clone());
            let mut sampled = memory.clone();
            let sampler = Sampler::new(Mem::new(&mut sampled), &tex);
            for (level, image) in images.iter().enumerate() {
                assert_eq!((image.width, image.height), (8 >> level, 4 >> level));
                for y in 0..image.height {
                    for x in 0..image.width {
                        let i = ((y * image.width + x) * 4) as usize;
                        let want = sampler.fetch(level as u32, 0, x, y);
                        assert_eq!(image.texels[i..i + 4], want, "{format:?} {level} {x} {y}");
                        let Some(keyed) = &image.keyed else { continue };
                        // The pixel's bytes, 0 where they aren't all in
                        // the memory.
                        let bytes = format.bytes() as usize;
                        let (start, pitch) = texture.image(level as u32, 0);
                        let at = (start + y * pitch) as usize + x as usize * bytes;
                        let pixel = memory.get(at..at + bytes).unwrap_or(&[0; 4][..bytes]);
                        let value = (0..bytes).fold(0, |v, i| v | (pixel[i] as u32) << (8 * i));
                        let is = Some(value & format.defined_bits()) == texture.key;
                        assert_eq!(keyed[i / 4] == 255, is, "{format:?} {level} {x} {y}");
                    }
                }
                assert_eq!(image.keyed.is_some(), has_key(format));
            }
            // The first pixel has the key's value in a one-byte format.
            if format.bytes() == 1 {
                assert_eq!(images[0].keyed.as_ref().unwrap()[0], 255);
            }
        }
    }
}
