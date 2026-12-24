//! The clips of SHELL32's and SETUPAPI's resources that programs show in
//! an animation control: a lens over a folder, a file or a computer while
//! they look for something, and pages that move while files are copied or
//! deleted. Delphi's TAnimate names them as its CommonAVI, and raises an
//! exception if ACM_OPEN doesn't find one.
//!
//! The pictures are drawn here, since Windows' own can't be shipped. Each
//! clip has the size, the number of frames and the time of a frame that
//! Windows 98 SE's has (fixtures/probe-shell-avi, which has the headers
//! of the "AVI" resources of its SHELL32.DLL and SETUPAPI.DLL).

use super::animate::Animate;
use crate::win32::gdi32::surface::dib_stride;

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

/// The clip `id` of SHELL32, or of SETUPAPI with `setup`.
pub fn clip(setup: bool, id: u32) -> Option<Animate> {
    let (scene, width, height, frames, frame_us) = match (setup, id) {
        (false, 150) => (Scene::FindFolder, 80, 50, 29, 166_666),
        (false, 151) => (Scene::FindFile, 48, 50, 23, 142_857),
        (false, 152) => (Scene::FindComputer, 48, 45, 8, 200_000),
        (false, 160) => (Scene::CopyFiles, 272, 60, 34, 100_000),
        (false, 161) | (true, 30) => (Scene::CopyFile, 272, 60, 26, 100_000),
        (false, 162) | (true, 31) => (Scene::Recycle, 272, 60, 23, 83_333),
        (false, 163) => (Scene::EmptyBin, 304, 60, 24, 100_000),
        (false, 164) => (Scene::Delete, 304, 60, 24, 100_000),
        _ => return None,
    };
    let size = dib_stride(width, 8) * height as usize;
    let data = (0..frames)
        .flat_map(|n| {
            let mut c = Canvas::new(width, height);
            c.scene(scene, n, frames);
            c.bits
        })
        .collect();
    Some(Animate {
        data,
        frames: (0..frames as u32)
            .map(|n| (n * size as u32, size as u32))
            .collect(),
        width,
        height,
        bpp: 8,
        colors: COLORS.to_vec(),
        frame_us,
        picture: vec![0; size],
        ..Animate::default()
    })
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

    /// Delphi's TAnimate sizes its window to the clip and plays its frames
    /// from the first to the last. The sizes are Windows 98 SE's.
    #[test]
    fn each_clip_moves_and_leaves_room_around_its_pictures() {
        for (setup, id) in (150..153)
            .chain(160..165)
            .map(|id| (false, id))
            .chain([(true, 30), (true, 31)])
        {
            let a = clip(setup, id).unwrap();
            let size = dib_stride(a.width, 8) * a.height as usize;
            assert_eq!(a.data.len(), size * a.frames.len(), "{id}");
            let frames: Vec<&[u8]> = a.data.chunks_exact(size).collect();
            assert!(frames.windows(2).any(|w| w[0] != w[1]), "{id}");
            for f in &frames {
                // The dot that ACS_TRANSPARENT takes its colour from.
                assert_eq!(f[size - dib_stride(a.width, 8)], AROUND, "{id}");
                let drawn = f.iter().filter(|&&dot| dot != AROUND).count();
                assert!(drawn > 100, "{id}: {drawn}");
            }
        }
        assert!(clip(false, 153).is_none());
        assert!(clip(true, 150).is_none());
    }
}
