//! The "AVI" resources of SHELL32 and SETUPAPI, which programs show in an
//! animation control: a lens over a folder, a file or a computer while
//! they look for something, and pages that move while files are copied or
//! deleted. Delphi's TAnimate names them as its CommonAVI. It opens one
//! with ACM_OPEN, then finds the resource itself and reads the clip's
//! size and number of frames from its header.
//!
//! The pictures are drawn here, since Windows' own can't be shipped. Each
//! clip has the size, the number of frames and the time of a frame that
//! Windows 98 SE's has (fixtures/probe-shell-avi).

use std::sync::OnceLock;

use crate::win32::gdi32::surface::dib_stride;
use crate::win32::stubs::ResourceType;

/// The colours, as COLORREFs. The first is the one around the pictures,
/// which ACS_TRANSPARENT leaves out.
const COLORS: [u32; 9] = [
    0xFF_00FF, 0x00_0000, 0xFF_FFFF, 0x80_8080, 0xC0_C0C0, 0x80_FFFF, 0x00_8080, 0x80_8000,
    0xFF_FF00,
];
const AROUND: u8 = 0;
const BLACK: u8 = 1;
const WHITE: u8 = 2;
const GRAY: u8 = 3;
const SILVER: u8 = 4;
const YELLOW: u8 = 5;
const OLIVE: u8 = 6;
const TEAL: u8 = 7;
const CYAN: u8 = 8;

/// What a clip shows.
#[derive(Clone, Copy)]
enum Scene {
    FindFolder,
    FindFile,
    FindComputer,
    CopyFiles,
    CopyFile,
    Recycle,
    EmptyBin,
    Delete,
}

/// The clips of each DLL, by their numbers.
const SHELL32: [(u16, Clip); 8] = [
    (150, clip(Scene::FindFolder, 80, 50, 29, 166_666)),
    (151, clip(Scene::FindFile, 48, 50, 23, 142_857)),
    (152, clip(Scene::FindComputer, 48, 45, 8, 200_000)),
    (160, clip(Scene::CopyFiles, 272, 60, 34, 100_000)),
    (161, COPY_FILE),
    (162, RECYCLE),
    (163, clip(Scene::EmptyBin, 304, 60, 24, 100_000)),
    (164, clip(Scene::Delete, 304, 60, 24, 100_000)),
];
const SETUPAPI: [(u16, Clip); 2] = [(30, COPY_FILE), (31, RECYCLE)];
const COPY_FILE: Clip = clip(Scene::CopyFile, 272, 60, 26, 100_000);
const RECYCLE: Clip = clip(Scene::Recycle, 272, 60, 23, 83_333);

/// What a clip shows, its size, its number of frames and the time of one
/// in microseconds.
#[derive(Clone, Copy)]
struct Clip {
    scene: Scene,
    width: i32,
    height: i32,
    frames: i32,
    frame_us: u32,
}

const fn clip(scene: Scene, width: i32, height: i32, frames: i32, frame_us: u32) -> Clip {
    Clip {
        scene,
        width,
        height,
        frames,
        frame_us,
    }
}

type Resource = (ResourceType, u16, u16, Vec<u8>);

/// SHELL32's resources.
pub fn shell32() -> Vec<Resource> {
    static FILES: OnceLock<Vec<(u16, Vec<u8>)>> = OnceLock::new();
    resources(FILES.get_or_init(|| files(&SHELL32)))
}

/// SETUPAPI's resources.
pub fn setupapi() -> Vec<Resource> {
    static FILES: OnceLock<Vec<(u16, Vec<u8>)>> = OnceLock::new();
    resources(FILES.get_or_init(|| files(&SETUPAPI)))
}

fn files(clips: &[(u16, Clip)]) -> Vec<(u16, Vec<u8>)> {
    clips.iter().map(|(id, c)| (*id, c.file())).collect()
}

fn resources(files: &[(u16, Vec<u8>)]) -> Vec<Resource> {
    const LANG_ENGLISH_US: u16 = 0x0409;
    let named = |(id, file): &(u16, Vec<u8>)| {
        let kind = ResourceType::Named("AVI");
        (kind, *id, LANG_ENGLISH_US, file.clone())
    };
    files.iter().map(named).collect()
}

/// A RIFF chunk, or with a `list` type a list of `data`'s chunks.
fn chunk(id: &[u8; 4], list: &[u8], data: &[u8]) -> Vec<u8> {
    let size = (list.len() + data.len()) as u32;
    let mut out = [id, &size.to_le_bytes()[..], list, data].concat();
    out.resize(out.len().next_multiple_of(2), 0);
    out
}

fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

impl Clip {
    /// The bits of frame `n`, a bottom-up DIB's.
    fn frame(&self, n: i32) -> Vec<u8> {
        let mut c = Canvas::new(self.width, self.height);
        c.scene(self.scene, n, self.frames);
        c.bits
    }

    /// The clip as an AVI file, its frames in RLE8: the first one whole,
    /// the others what changed.
    fn file(&self) -> Vec<u8> {
        const AVIF_HASINDEX: u32 = 0x10;
        const AVIIF_KEYFRAME: u32 = 0x10;
        const BI_RLE8: u32 = 1;
        let (w, h, frames) = (self.width as u32, self.height as u32, self.frames as u32);
        let bits: Vec<Vec<u8>> = (0..self.frames).map(|n| self.frame(n)).collect();
        let stride = dib_stride(self.width, 8);
        let coded: Vec<Vec<u8>> = (0..bits.len())
            .map(|n| {
                let before = n.checked_sub(1).map(|n| &bits[n][..]);
                rle8(before, &bits[n], w as usize, stride)
            })
            .collect();
        let most = coded.iter().map(Vec::len).max().unwrap_or(0) as u32;
        let main = words(&[
            self.frame_us, 0, 0, AVIF_HASINDEX, frames, 0, 1, most, w, h, 0, 0, 0, 0,
        ]);
        let (video, rle) = (u32::from_le_bytes(*b"vids"), u32::from_le_bytes(*b"RLE "));
        let stream = words(&[
            video, rle, 0, 0, 0, self.frame_us, 1_000_000, 0, frames, most, 0, 0, 0, w | h << 16,
        ]);
        let mut format = words(&[
            40, w, h, 1 | 8 << 16, BI_RLE8, h * stride as u32, 0, 0, COLORS.len() as u32, 0,
        ]);
        // A COLORREF has red in its low byte, an RGBQUAD blue.
        format.extend(COLORS.iter().flat_map(|c| {
            let [red, green, blue, _] = c.to_le_bytes();
            [blue, green, red, 0]
        }));
        let stream = [chunk(b"strh", b"", &stream), chunk(b"strf", b"", &format)].concat();
        let header = [chunk(b"avih", b"", &main), chunk(b"LIST", b"strl", &stream)].concat();
        let (mut movie, mut index) = (Vec::new(), Vec::new());
        for (n, codes) in coded.iter().enumerate() {
            let key = if n == 0 { AVIIF_KEYFRAME } else { 0 };
            // The offsets count from the list's type.
            let entry = [u32::from_le_bytes(*b"00dc"), key, movie.len() as u32 + 4];
            index.extend(words(&entry));
            index.extend((codes.len() as u32).to_le_bytes());
            movie.extend(chunk(b"00dc", b"", codes));
        }
        let file = [
            chunk(b"LIST", b"hdrl", &header),
            chunk(b"LIST", b"movi", &movie),
            chunk(b"idx1", b"", &index),
        ];
        chunk(b"RIFF", b"AVI ", &file.concat())
    }
}

/// The RLE8 codes that draw the `width` columns of `bits`, rows of `stride`
/// bytes, over the picture `before`, or over none.
fn rle8(before: Option<&[u8]>, bits: &[u8], width: usize, stride: usize) -> Vec<u8> {
    let mut codes = Vec::new();
    // Where the decoder is.
    let (mut at, mut line) = (0, 0);
    for (y, row) in bits.chunks_exact(stride).enumerate() {
        let old = before.map(|b| &b[y * stride..][..stride]);
        let changed = |x: usize| old.is_none_or(|old| old[x] != row[x]);
        let mut x = 0;
        while x < width {
            if !changed(x) {
                x += 1;
                continue;
            }
            if line < y {
                codes.extend([0, 0]);
                (at, line) = (0, line + 1);
            }
            while line < y || at < x {
                let (dx, dy) = ((x - at).min(255), (y - line).min(255));
                codes.extend([0, 2, dx as u8, dy as u8]);
                (at, line) = (at + dx, line + dy);
            }
            let color = row[x];
            let most = row[x..width].iter().take(255);
            let run = most.take_while(|&&c| c == color).count();
            let run = (1..=run).rfind(|n| changed(x + n - 1)).unwrap_or(1);
            codes.extend([run as u8, color]);
            x += run;
            at = x;
        }
    }
    codes.extend([0, 1]);
    codes
}

/// One frame, as a bottom-up DIB's bits.
struct Canvas {
    width: i32,
    height: i32,
    bits: Vec<u8>,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Canvas {
        let bits = vec![AROUND; dib_stride(width, 8) * height as usize];
        Canvas {
            width,
            height,
            bits,
        }
    }

    fn dot(&mut self, x: i32, y: i32, color: u8) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            let row = (self.height - 1 - y) as usize;
            self.bits[row * dib_stride(self.width, 8) + x as usize] = color;
        }
    }

    fn fill(&mut self, (x, y): (i32, i32), (w, h): (i32, i32), color: u8) {
        for y in y..y + h {
            (x..x + w).for_each(|x| self.dot(x, y, color));
        }
    }

    /// A box with a black edge.
    fn block(&mut self, (x, y): (i32, i32), (w, h): (i32, i32), color: u8) {
        self.fill((x, y), (w, h), BLACK);
        self.fill((x + 1, y + 1), (w - 2, h - 2), color);
    }

    /// A page with its corner folded and lines of text, 14 by 17.
    fn page(&mut self, (x, y): (i32, i32)) {
        self.block((x, y), (14, 17), WHITE);
        for i in 0..4 {
            self.fill((x + 10 + i, y), (4 - i, 1), AROUND);
            self.fill((x + 11 + i, y + i), (3 - i, 1), AROUND);
            self.dot(x + 10 + i, y + i, BLACK);
        }
        self.fill((x + 10, y + 1), (1, 4), BLACK);
        self.fill((x + 10, y + 4), (4, 1), BLACK);
        for i in 0..4 {
            self.fill((x + 3, y + 6 + 2 * i), (8, 1), GRAY);
        }
    }

    /// A folder, 32 by 24.
    fn folder(&mut self, (x, y): (i32, i32)) {
        self.block((x + 2, y), (13, 6), YELLOW);
        self.block((x, y + 3), (32, 21), YELLOW);
        self.fill((x + 3, y + 3), (11, 1), YELLOW);
        self.fill((x + 1, y + 4), (30, 1), WHITE);
        self.fill((x + 1, y + 4), (1, 18), WHITE);
        self.fill((x + 2, y + 22), (29, 1), OLIVE);
        self.fill((x + 30, y + 5), (1, 18), OLIVE);
    }

    /// A computer with its screen, 32 by 30.
    fn computer(&mut self, (x, y): (i32, i32)) {
        self.block((x + 2, y), (28, 21), SILVER);
        self.block((x + 5, y + 3), (22, 15), TEAL);
        self.block((x, y + 22), (32, 8), SILVER);
        self.fill((x + 20, y + 25), (8, 1), BLACK);
        self.fill((x + 4, y + 26), (3, 1), CYAN);
    }

    /// A waste bin 26 by 32, with pages in it if it is `full`.
    fn bin(&mut self, (x, y): (i32, i32), full: bool) {
        if full {
            self.page((x + 3, y - 6));
            self.page((x + 10, y - 4));
        }
        for i in 0..28 {
            let inset = i / 9;
            let (left, wide) = (x + 1 + inset, 24 - 2 * inset);
            self.fill((left, y + 4 + i), (wide, 1), SILVER);
            self.dot(left, y + 4 + i, BLACK);
            self.dot(left + wide - 1, y + 4 + i, BLACK);
            if i > 2 && i < 25 {
                for bar in 1..4 {
                    self.dot(left + bar * wide / 4, y + 4 + i, GRAY);
                }
            }
        }
        self.block((x, y), (26, 5), SILVER);
        self.fill((x + 4, y + 31), (18, 1), BLACK);
    }

    /// A lens whose middle is at `(x, y)`, with its handle.
    fn lens(&mut self, (x, y): (i32, i32)) {
        for i in 5..13 {
            self.fill((x + i, y + i), (3, 2), BLACK);
        }
        for (dy, dx) in (-8..=8).flat_map(|dy| (-8..=8).map(move |dx| (dy, dx))) {
            match dx * dx + dy * dy {
                52..=72 => self.dot(x + dx, y + dy, BLACK),
                38..=51 => self.dot(x + dx, y + dy, SILVER),
                _ => {}
            }
        }
        self.fill((x - 4, y - 3), (1, 3), CYAN);
        self.fill((x - 3, y - 4), (2, 1), CYAN);
    }

    /// The lens on its way around the middle `(x, y)`, `wide` and `high`
    /// to each side.
    fn looking(&mut self, (x, y): (i32, i32), (wide, high): (i32, i32), n: i32, frames: i32) {
        // Sixteen places on a circle, in 64ths.
        const SINE: [i32; 16] = [
            0, 24, 45, 59, 64, 59, 45, 24, 0, -24, -45, -59, -64, -59, -45, -24,
        ];
        let at = (n * 16 / frames) as usize;
        let (sin, cos) = (SINE[at % 16], SINE[(at + 4) % 16]);
        self.lens((x + wide * cos / 64, y + high * sin / 64));
    }

    /// A page `done` of `whole` on its way from `from` to `to`, in an arc.
    fn flying(&mut self, from: i32, to: i32, done: i32, whole: i32) {
        let x = from + (to - from) * done / whole;
        let up = 26 * 4 * done * (whole - done) / (whole * whole);
        self.page((x, 30 - up));
    }

    /// Frame `n` of `frames`.
    fn scene(&mut self, scene: Scene, n: i32, frames: i32) {
        let right = self.width - 44;
        match scene {
            Scene::FindFolder => {
                self.folder((24, 13));
                self.looking((37, 22), (18, 7), n, frames);
            }
            Scene::FindFile => {
                self.block((8, 5), (28, 38), WHITE);
                for i in 0..8 {
                    self.fill(
                        (12, 10 + 4 * i),
                        (if i % 3 == 2 { 12 } else { 20 }, 1),
                        GRAY,
                    );
                }
                self.looking((21, 22), (9, 10), n, frames);
            }
            Scene::FindComputer => {
                self.computer((4, 7));
                self.looking((22, 19), (9, 6), n, frames);
            }
            Scene::CopyFile | Scene::CopyFiles => {
                self.folder((10, 30));
                let pages = if matches!(scene, Scene::CopyFile) {
                    1
                } else {
                    3
                };
                for i in 0..pages {
                    let done = (n + i * frames / pages) % frames;
                    self.flying(20, right + 10, done, frames - 1);
                }
                self.folder((right, 30));
            }
            Scene::Recycle => {
                self.folder((10, 30));
                self.flying(20, right + 8, n, frames - 1);
                self.bin((right, 28), false);
            }
            Scene::EmptyBin => {
                for i in 0..3 {
                    let done = n - 3 * i;
                    if (0..16).contains(&done) {
                        self.flying(20 + 6 * i, 150 + 40 * i, done, 24);
                        self.crumble(done, 16);
                    }
                }
                self.bin((14, 27), n < 3);
            }
            Scene::Delete => {
                self.flying(20, right, n, frames);
                self.crumble(n, frames - 2);
                self.folder((10, 30));
            }
        }
    }

    /// Take `done` of `whole` of the dots drawn so far away again, spread
    /// over the picture.
    fn crumble(&mut self, done: i32, whole: i32) {
        for (i, dot) in self.bits.iter_mut().enumerate() {
            let place = (i as u32).wrapping_mul(2_654_435_761) >> 24;
            if (place as i32) < 256 * (2 * done - whole).max(0) / whole {
                *dot = AROUND;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Undo `rle8`, as a decoder that keeps the picture before does.
    fn draw(picture: &mut [u8], stride: usize, codes: &[u8]) {
        let (mut i, mut x, mut y) = (0, 0, 0);
        loop {
            match (codes[i], codes[i + 1]) {
                (0, 0) => (x, y) = (0, y + 1),
                (0, 1) => return assert_eq!(codes.len(), i + 2),
                (0, 2) => {
                    (x, y) = (x + codes[i + 2] as usize, y + codes[i + 3] as usize);
                    i += 2;
                }
                (0, _) => panic!("an absolute run"),
                (n, c) => {
                    picture[y * stride + x..][..n as usize].fill(c);
                    x += n as usize;
                }
            }
            i += 2;
        }
    }

    #[test]
    fn each_clip_moves_and_leaves_room_around_its_pictures() {
        for (id, clip) in SHELL32.iter().chain(&SETUPAPI) {
            let stride = dib_stride(clip.width, 8);
            let frames: Vec<Vec<u8>> = (0..clip.frames).map(|n| clip.frame(n)).collect();
            assert!(frames.windows(2).any(|w| w[0] != w[1]), "{id}");
            let mut picture = vec![0xFF; frames[0].len()];
            for (n, f) in frames.iter().enumerate() {
                // The dot that ACS_TRANSPARENT takes its colour from.
                assert_eq!(f[f.len() - stride], AROUND, "{id}");
                let drawn = f.iter().filter(|&&dot| dot != AROUND).count();
                assert!(drawn > 100, "{id}: {drawn}");
                let before = n.checked_sub(1).map(|n| &frames[n][..]);
                let codes = rle8(before, f, clip.width as usize, stride);
                draw(&mut picture, stride, &codes);
                let same = |a: &[u8], b: &[u8]| a[..clip.width as usize] == b[..clip.width as usize];
                let mut rows = picture.chunks_exact(stride).zip(f.chunks_exact(stride));
                assert!(rows.all(|(a, b)| same(a, b)), "{id}: frame {n}");
            }
        }
    }

    /// Delphi's TAnimate reads the number of frames, the width and the
    /// height at these places of the file. Windows 98 SE's clips have the
    /// values of `clips.py`'s log.
    #[test]
    fn the_clips_headers_are_windows_98s() {
        let log = include_str!("../../../fixtures/probe-shell-avi/headers-win98se.txt");
        for (dll, resources) in [("SHELL32.DLL", shell32()), ("SETUPAPI.DLL", setupapi())] {
            let mut has = String::new();
            for (_, id, _, file) in &resources {
                let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
                let (us, frames, w, h) = (word(32), word(48), word(64), word(68));
                let line = format!("{dll} {id}: {w}x{h}, 8 bits, {frames} frames, {us} us\n");
                has.push_str(&line);
                assert_eq!(word(4) as usize + 8, file.len(), "{id}");
            }
            let logged = log.lines().filter(|l| l.starts_with(dll));
            assert_eq!(has.lines().collect::<Vec<_>>(), logged.collect::<Vec<_>>());
            // Each DLL's image has to fit where it is loaded.
            let size: usize = resources.iter().map(|r| r.3.len()).sum();
            assert!(size < 0x1_8000, "{dll}: {size}");
        }
    }
}
