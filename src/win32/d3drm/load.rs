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
    // The later versions turn a bitmap over. The first one leaves it as it
    // is in the file.
    let version = com::interface_of(cpu, super::dll_index(), this).map_or(0, |(table, _)| table);
    let picture = match read(&bytes, version > 0) {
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

fn read(bytes: &[u8], over: bool) -> Result<Picture, u32> {
    match bytes {
        [b'B', b'M', ..] => bitmap(bytes, over),
        [b'P', b'6', ..] => ppm(bytes).ok_or(BAD_FILE),
        _ => Err(BAD_FILE),
    }
}

/// A bitmap has its lowest line first, and its image too unless it is
/// turned `over`. Windows doesn't skip what fills up the file's lines to 4
/// bytes: the next line of the image starts there. For the image of 24 or
/// 32 bits see `of_colors`.
fn bitmap(bytes: &[u8], over: bool) -> Result<Picture, u32> {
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
    if !fits(width, height) || !matches!(bits, 4 | 8 | 24 | 32) {
        return Err(BAD_FILE);
    }
    let pitch = (width * bits).div_ceil(8);
    // Windows takes a file that ends before its last line, but not one that
    // ends before the first. What it doesn't have is black here, and on
    // Windows what was in memory (rest-win98se.txt).
    let pixels = bytes.get(from..).ok_or(BAD_FILE)?;
    let mut pixels = pixels[..pixels.len().min((pitch * height) as usize)].to_vec();
    pixels.resize((pitch * height) as usize, 0);
    let pixels = lines(&pixels, pitch, over);
    match bits {
        4 | 8 => {
            let count = 1usize << bits;
            let colors = bytes.get(14 + header..from).unwrap_or_default();
            let mut palette: Vec<Color> = colors
                .as_chunks::<4>()
                .0
                .iter()
                .take(count)
                .map(|c| [c[2], c[1], c[0], FROM_FILE])
                .collect();
            palette.resize(count, [0, 0, 0, FROM_FILE]);
            Ok(Picture {
                size: [width, height],
                depth: bits,
                pitch,
                palette,
                pixels,
            })
        }
        24 | 32 => {
            let colors = pixels
                .chunks_exact(bits as usize / 8)
                .map(|c| [c[2], c[1], c[0]]);
            Ok(of_colors([width, height], colors))
        }
        _ => Err(BAD_FILE),
    }
}

/// The lines of an image, the last one first if it is turned `over`.
fn lines(pixels: &[u8], pitch: u32, over: bool) -> Vec<u8> {
    if !over {
        return pixels.to_vec();
    }
    let lines = pixels.chunks_exact(pitch as usize);
    lines.rev().flatten().copied().collect()
}

/// Whether an image of this size is read. Windows takes wider ones than
/// 4096 (rest-win98se.txt). That these are the most is rust-dos's choice.
fn fits(width: u32, height: u32) -> bool {
    let side = 1..=0x4000;
    side.contains(&width) && side.contains(&height) && width * height <= 1 << 24
}

/// A PPM file of bytes ("P6"). Its highest value doesn't count: the bytes
/// are the colors (rest-win98se.txt).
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
    let (width, height, _) = (number()?, number()?, number()?);
    if !fits(width, height) {
        return None;
    }
    let size = 3 * width as usize * height as usize;
    let colors = bytes.get(at + 1..)?.get(..size)?;
    let colors = colors.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]);
    Some(of_colors([width, height], colors))
}

/// The picture of these colors, line after line. Up to 256 of them make a
/// palette, in the order they come: 16 or fewer take 4 bits a pixel, the
/// first one in the low half. More take 8, and lines of 4, 8, 12 bytes and
/// so on. With more than 256, each pixel is its own color.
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
    } else if !width.is_multiple_of(4) {
        let fill = [0; 3];
        let fill = &fill[..(4 - width % 4) as usize];
        pixels = pixels
            .chunks_exact(width as usize)
            .flat_map(|line| line.iter().chain(fill).copied())
            .collect();
    }
    Picture {
        size,
        depth: if few { 4 } else { 8 },
        pitch: if few {
            width.div_ceil(2)
        } else {
            width.next_multiple_of(4)
        },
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
        // Ten pixels and two bytes that fill up the line, which the second
        // line of the image starts with.
        let lines: Vec<u8> = (0..24).collect();
        let picture = read(&file(10, 2, 8, &lines), false).unwrap();
        assert_eq!((picture.depth, picture.pitch), (8, 10));
        assert_eq!(picture.pixels, lines[..20]);
        assert_eq!(picture.palette.len(), 256);
        assert_eq!(picture.palette[1], [3, 254, 1, 1]);

        let picture = read(&file(8, 1, 4, &[0x01, 0x23, 0x45, 0x67]), false).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 4));
        assert_eq!(picture.palette.len(), 16);

        // Three bytes a pixel, blue first. What fills up the first line is
        // taken for the start of the second one.
        let lines = [0xF0, 0x41, 0x42, 0, 0xF1, 0x41, 0x42, 0];
        let picture = read(&file(1, 2, 24, &lines), false).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 1));
        assert_eq!(picture.pixels, [0, 1]);
        let colors = [[0x42, 0x41, 0xF0, 1], [0x41, 0xF1, 0, 1]];
        assert_eq!(picture.palette, colors);

        assert_eq!(read(&file(1, -1, 8, &[0; 4]), false), Err(BAD_TYPE));
        for bits in [1, 16] {
            assert_eq!(read(&file(1, 1, bits, &[0; 4]), false), Err(BAD_FILE));
        }
        assert_eq!(read(b"nothing known", false), Err(BAD_FILE));
    }

    /// upright-win98se.txt in fixtures/probe-d3drm-user, the "numbered"
    /// pictures of IDirect3DRM2: 3 by 4 with 8 and 24 bits, 6 by 4 with 4,
    /// and a PPM file, which stays as it is.
    #[test]
    fn later_versions_turn_bitmaps_over_like_windows() {
        let eight = [
            0x30, 0x31, 0x32, 0, 0x20, 0x21, 0x22, 0, 0x10, 0x11, 0x12, 0, 0, 1, 2, 0,
        ];
        let picture = read(&file(3, 4, 8, &eight), true).unwrap();
        let bytes = [
            0x11, 0x12, 0, 0x22, 0, 0x10, 0, 0x20, 0x21, 0x30, 0x31, 0x32,
        ];
        assert_eq!(picture.pixels, bytes);

        let picture = read(&file(6, 4, 4, &[1, 0x23, 0x45, 0].repeat(4)), true).unwrap();
        let bytes = [0x23, 0x45, 0, 0x45, 0, 1, 0, 1, 0x23, 1, 0x23, 0x45];
        assert_eq!(picture.pixels, bytes);

        let line = |y: u8| {
            let mut line: Vec<u8> = (0..3).flat_map(|x| [y + x, 0x41, 0x42]).collect();
            line.extend([0; 3]);
            line
        };
        let lines = [0x30, 0x20, 0x10, 0].map(line).concat();
        let picture = read(&file(3, 4, 24, &lines), true).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 2));
        let bytes = [0x10, 0x02, 0x23, 0x04, 0x52, 0x06, 0x87, 0x09];
        assert_eq!(picture.pixels, bytes);
        assert_eq!(picture.palette[0], [0x42, 0x41, 0x11, 1]);

        // Eighteen colors, in lines of 4 bytes.
        let lines: Vec<u8> = (0..72).map(|i| i / 4).collect();
        let picture = read(&file(3, 6, 32, &lines), true).unwrap();
        assert_eq!((picture.depth, picture.pitch), (8, 4));
        assert_eq!(picture.pixels[..8], [0, 1, 2, 0, 3, 4, 5, 0]);
        assert_eq!(picture.palette[0], [15, 15, 15, 1]);

        let ppm = b"P6\n1 2\n255\n\x01\x02\x03\x04\x05\x06";
        assert_eq!(read(ppm, true), read(ppm, false));
    }

    /// rest-win98se.txt in fixtures/probe-d3drm-user, "files": a bitmap can
    /// end anywhere in its lines, but not before them, and a PPM file's
    /// highest value doesn't count.
    #[test]
    fn short_bitmaps_and_other_maxima_are_read_like_windows() {
        let whole = file(4, 2, 8, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let lines = whole.len() - 8;
        let picture = read(&whole[..lines + 6], false).unwrap();
        assert_eq!(picture.pixels, [1, 2, 3, 4, 5, 6, 0, 0]);
        assert!(read(&whole[..lines], false).is_ok());
        assert_eq!(read(&whole[..lines - 1], false), Err(BAD_FILE));

        let ppm = |most: &str| {
            let mut file = format!("P6\n4 2\n{most}\n").into_bytes();
            file.extend(0..24);
            read(&file, false).unwrap()
        };
        for most in ["1", "15", "1023"] {
            assert_eq!(ppm(most), ppm("255"), "{most}");
        }
        assert!(read(&file(4097, 1, 8, &[0; 4100]), false).is_ok());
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
            let picture = read(&file, false).unwrap();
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
        let picture = read(&file, false).unwrap();
        assert_eq!((picture.depth, picture.pitch), (4, 2));
        assert_eq!(picture.pixels, [0x10, 0x32, 0x54, 0x76]);
        assert_eq!(picture.palette.len(), 8);
        assert_eq!(picture.palette[2], [6, 7, 8, 1]);
    }
}
