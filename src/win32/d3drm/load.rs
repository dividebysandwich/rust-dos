//! LoadTexture: the pictures that Retained Mode reads from a file itself,
//! Windows bitmaps and PPM files. fixtures/probe-d3drm-user has what
//! Windows 98 SE makes of each kind.

use super::{BAD_VALUE, Cpu, D3DRMERR_BADVALUE, E_OUTOFMEMORY, com, scene, visual};
use crate::win32::{d3dxof, kernel32};

const BAD_TYPE: u32 = 0x8876_030F;
const FILE_NOT_FOUND: u32 = 0x8876_0313;
const BAD_FILE: u32 = 0x8876_0314;

/// The colors of a D3DRMIMAGE's palette, with its flags in the last byte.
type Color = [u8; 4];
/// D3DRMPALETTE_READONLY, which the colors of a file have.
const FROM_FILE: u8 = 1;

/// What a D3DRMIMAGE says of a picture.
#[derive(Debug, PartialEq)]
struct Picture {
    size: [u32; 2],
    /// Bits a pixel. They are blue, green, red and 255 with 32, and else a
    /// place in the palette.
    depth: u32,
    pitch: u32,
    palette: Vec<Color>,
    pixels: Vec<u8>,
}

/// LoadTexture(name, out). Loading a file again makes another texture.
pub(super) fn texture(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, name, out] = args[..] else {
        return Some(D3DRMERR_BADVALUE);
    };
    let Some(root) = super::root(cpu, this) else {
        return Some(D3DRMERR_BADVALUE);
    };
    if !com::write_out(cpu, out, 0) || name == 0 {
        return Some(BAD_VALUE);
    }
    let name = crate::win32::user32::string_at(cpu, name)?;
    let Ok(bytes) = d3dxof::read_file(cpu, &name) else {
        return Some(FILE_NOT_FOUND);
    };
    let picture = match read(&bytes) {
        Ok(picture) => picture,
        Err(error) => return Some(error),
    };
    // The image, its palette and its pixels in one block of the program's.
    let palette = 4 * picture.palette.len();
    let size = visual::IMAGE_SIZE + palette + picture.pixels.len();
    let block = kernel32::global_alloc(cpu, 0, size as u32);
    if block == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let at = |place: usize| block + place as u32;
    let [colors, pixels] = [visual::IMAGE_SIZE, visual::IMAGE_SIZE + palette].map(at);
    let [width, height] = picture.size;
    let colored = picture.palette.is_empty();
    let masks = match colored {
        true => [0xff_0000, 0xff00, 0xff],
        false => [0xff; 3],
    };
    let words = [
        width,
        height,
        1,
        1,
        picture.depth,
        colored as u32,
        picture.pitch,
        pixels,
        0,
        masks[0],
        masks[1],
        masks[2],
        0,
        picture.palette.len() as u32,
        colors,
    ];
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend(picture.palette.as_flattened());
    bytes.extend(&picture.pixels);
    cpu.bus.guest_write_bytes(block, &bytes);
    let made = match cpu.bus.guest_faulted() {
        true => None,
        false => visual::make_texture(cpu, this, root, out, block, 0),
    };
    // The call runs again after a missing page.
    if made != Some(0) {
        kernel32::global_free(cpu, block);
        return made;
    }
    let texture = cpu.bus.guest_read_32(out);
    if let Some(base) = visual::texture(cpu, texture) {
        let name = crate::dosstr::to_bytes(&name);
        scene::state(cpu, |s| s.loaded.insert(base, (block, name)));
    }
    made
}

fn read(bytes: &[u8]) -> Result<Picture, u32> {
    match bytes {
        [b'B', b'M', ..] => bitmap(bytes),
        [b'P', b'6', ..] => ppm(bytes).ok_or(BAD_FILE),
        _ => Err(BAD_FILE),
    }
}

/// A bitmap keeps the order of its lines, the lowest one first. One of 4 or
/// 8 bits keeps its bytes too, padding included, though the image says that
/// a line has none. For one of 24 or 32 bits see `of_colors`.
fn bitmap(bytes: &[u8]) -> Result<Picture, u32> {
    let word = |at: usize| -> Result<u32, u32> {
        let word = bytes.get(at..at + 4).ok_or(BAD_FILE)?;
        Ok(u32::from_le_bytes(word.try_into().expect("4 bytes")))
    };
    let (from, header) = (word(10)? as usize, word(14)? as usize);
    let (width, height, bits) = (word(18)?, word(22)? as i32, word(26)? >> 16);
    if height < 0 {
        return Err(BAD_TYPE);
    }
    let height = height as u32;
    if width == 0 || height == 0 || width > MOST || height > MOST {
        return Err(BAD_FILE);
    }
    let line = (width * bits).div_ceil(32) as usize * 4;
    let all = line * height as usize;
    let pixels = bytes.get(from..).and_then(|rest| rest.get(..all));
    let pixels = pixels.ok_or(BAD_FILE)?;
    match bits {
        4 | 8 => {
            let count = 1usize << bits;
            let colors = bytes.get(14 + header..from).unwrap_or_default();
            let mut palette: Vec<Color> = colors
                .chunks_exact(4)
                .take(count)
                .map(|c| [c[2], c[1], c[0], FROM_FILE])
                .collect();
            palette.resize(count, [0, 0, 0, FROM_FILE]);
            Ok(Picture {
                size: [width, height],
                depth: bits,
                pitch: (width * bits).div_ceil(8),
                palette,
                pixels: pixels.to_vec(),
            })
        }
        24 | 32 => {
            // Windows doesn't skip what fills up a line to 4 bytes, so a
            // picture whose width isn't a multiple of 4 comes out slanted
            // (upright-win98se.txt).
            let colors = pixels
                .chunks_exact(bits as usize / 8)
                .take((width * height) as usize)
                .map(|c| [c[2], c[1], c[0]]);
            Ok(of_colors([width, height], colors))
        }
        _ => Err(BAD_FILE),
    }
}

/// The longest side that is read.
const MOST: u32 = 4096;

/// A PPM file of bytes ("P6").
fn ppm(bytes: &[u8]) -> Option<Picture> {
    let mut at = 2;
    let mut number = || {
        loop {
            match *bytes.get(at)? {
                b'#' => at += bytes[at..].iter().position(|&b| b == b'\n')?,
                b if b.is_ascii_whitespace() => at += 1,
                _ => break,
            }
        }
        let digits = bytes[at..].iter().take_while(|b| b.is_ascii_digit());
        let end = at + digits.count();
        let text = std::str::from_utf8(&bytes[at..end]).ok()?;
        at = end;
        text.parse::<u32>().ok()
    };
    let (width, height, most) = (number()?, number()?, number()?);
    if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) || most != 255 {
        return None;
    }
    let size = 3 * width as usize * height as usize;
    let colors = bytes.get(at + 1..)?.get(..size)?;
    let colors = colors.chunks_exact(3).map(|c| [c[0], c[1], c[2]]);
    Some(of_colors([width, height], colors))
}

/// The picture of these colors, line after line. Up to 256 of them make a
/// palette, in the order they come: 16 or fewer take 4 bits a pixel, the
/// first one in the low half. With more, each pixel is its own color.
fn of_colors(size: [u32; 2], colors: impl Iterator<Item = [u8; 3]> + Clone) -> Picture {
    let width = size[0];
    let Some((palette, mut pixels)) = indexed(colors.clone()) else {
        return Picture {
            size,
            depth: 32,
            pitch: 4 * width,
            palette: Vec::new(),
            pixels: colors.flat_map(|[r, g, b]| [b, g, r, 0xff]).collect(),
        };
    };
    let few = palette.len() <= 16;
    if few {
        pixels = pixels
            .chunks_exact(width as usize)
            .flat_map(|line| line.chunks(2))
            .map(|two| two[0] | two.get(1).map_or(0, |next| next << 4))
            .collect();
    }
    Picture {
        size,
        depth: if few { 4 } else { 8 },
        pitch: if few { width.div_ceil(2) } else { width },
        palette,
        pixels,
    }
}

/// The palette of `colors` in the order they come, and each one's place
/// there. None with more than 256.
fn indexed(colors: impl Iterator<Item = [u8; 3]>) -> Option<(Vec<Color>, Vec<u8>)> {
    let mut palette: Vec<Color> = Vec::new();
    let mut known = std::collections::HashMap::new();
    let mut pixels = Vec::new();
    for color in colors {
        let next = palette.len();
        let index = *known.entry(color).or_insert(next);
        if index == next {
            if next == 256 {
                return None;
            }
            let [r, g, b] = color;
            palette.push([r, g, b, FROM_FILE]);
        }
        pixels.push(index as u8);
    }
    Some((palette, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bitmap of `lines`, as they are in the file, with a palette for 4
    /// and 8 bits, as fixtures/probe-d3drm-user's user.c writes them.
    fn file(width: u32, height: i32, bits: u16, lines: &[u8]) -> Vec<u8> {
        let colors = if bits > 8 { 0 } else { 1u32 << bits };
        let mut file = b"BM".to_vec();
        for word in [0, 0, 54 + 4 * colors, 40, width, height as u32] {
            file.extend(word.to_le_bytes());
        }
        file.extend([1, 0, bits as u8, 0]);
        file.extend([0; 24]);
        file.extend((0..colors).flat_map(|i| [i as u8, 255 - i as u8, (3 * i) as u8, 0]));
        file.extend(lines);
        file
    }

    #[test]
    fn bitmaps_become_what_windows_makes_of_them() {
        // Ten pixels and two bytes of padding, which stay.
        let lines: Vec<u8> = (0..24).collect();
        let picture = read(&file(10, 2, 8, &lines)).unwrap();
        assert_eq!((picture.depth, picture.pitch), (8, 10));
        assert_eq!(picture.pixels, lines);
        assert_eq!(picture.palette.len(), 256);
        assert_eq!(picture.palette[1], [3, 254, 1, 1]);

        let picture = read(&file(8, 1, 4, &[0x01, 0x23, 0x45, 0x67])).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 4));
        assert_eq!(picture.palette.len(), 16);

        // Three bytes a pixel, blue first. What fills up the first line is
        // taken for the start of the second one.
        let lines = [0xF0, 0x41, 0x42, 0, 0xF1, 0x41, 0x42, 0];
        let picture = read(&file(1, 2, 24, &lines)).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 1));
        assert_eq!(picture.pixels, [0, 1]);
        let colors = [[0x42, 0x41, 0xF0, 1], [0x41, 0xF1, 0, 1]];
        assert_eq!(picture.palette, colors);

        assert_eq!(read(&file(1, -1, 8, &[0; 4])), Err(BAD_TYPE));
        for bits in [1, 16] {
            assert_eq!(read(&file(1, 1, bits, &[0; 4])), Err(BAD_FILE));
        }
        assert_eq!(read(b"nothing known"), Err(BAD_FILE));
    }

    /// changes-win98se.txt in fixtures/probe-d3drm-user, the pictures of 1
    /// to 1024 colors.
    #[test]
    fn the_number_of_colors_decides_the_depth() {
        for (count, depth) in [(1, 4), (16, 4), (17, 8), (256, 8), (257, 32), (1024, 32)] {
            let mut file = b"P6\n32 32\n255\n".to_vec();
            file.extend((0..1024u32).flat_map(|i| {
                let c = i % count;
                [(c * 7) as u8, c as u8, (c >> 8) as u8]
            }));
            let picture = read(&file).unwrap();
            assert_eq!(
                (picture.depth, picture.pitch),
                (depth, 4 * depth),
                "{count}"
            );
            let colors = if count > 256 { 0 } else { count as usize };
            assert_eq!(picture.palette.len(), colors, "{count}");
            if count > 256 {
                assert_eq!(picture.pixels[..8], [0, 0, 0, 255, 0, 1, 7, 255]);
            }
        }
    }

    #[test]
    fn a_ppm_of_few_colors_takes_4_bits_a_pixel() {
        let mut file = b"P6\n4 2\n255\n".to_vec();
        file.extend(0..24);
        let picture = read(&file).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 2));
        assert_eq!(picture.pixels, [0x10, 0x32, 0x54, 0x76]);
        assert_eq!(picture.palette.len(), 8);
        assert_eq!(picture.palette[2], [6, 7, 8, 1]);
    }
}
