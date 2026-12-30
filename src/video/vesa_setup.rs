//! What a user sets of the Super VGA's VESA BIOS: modes of other sizes
//! than VESA's (`vesa_modes`) and how much video memory they are in
//! (`vesa_memory`).
//!
//! The mode numbers and what the BIOS says of a mode are the VBE
//! standard's. VBE 2.0 names no size over 1280x1024, and leaves it to a
//! program to ask the BIOS for its list of modes and for each one's size.
//! So a mode of any size is one that such a program finds, and the sizes
//! here are rust-dos's own.

use super::adapter::Adapter;
use super::crt::CrtTiming;
use super::vbe::{self, VbeMode};

/// The most video memory the BIOS has, in megabytes: what the Set Display
/// Start of the protected-mode interface reaches with CRTC 69h's bits.
pub const MOST_MEMORY: u32 = 64;
/// The values of `vesa_memory`, in megabytes.
pub const MEMORY_SIZES: [u32; 5] = [4, 8, 16, 32, MOST_MEMORY];
/// The most sizes `vesa_modes` takes: 16 have four numbers each from
/// `FIRST_NUMBER` on, which end before the numbers of DirectDraw's own
/// modes (1F0h).
pub const MOST_SIZES: usize = 16;
/// The first of the numbers of modes VESA has no number for. They are in
/// the 9 bits of VESA's numbers, as some programs look at no more.
const FIRST_NUMBER: u16 = 0x140;
/// The depths a size has where none is given.
const DEPTHS: [u8; 4] = [8, 15, 16, 32];

/// The values of `vesa_modes` that menus offer: VESA's higher sizes and
/// those of common screens. A configuration file takes any size.
pub const COMMON_MODES: [&str; 10] = [
    "none",
    "1280x720",
    "1280x800",
    "1280x1024",
    "1600x1200",
    "1920x1080",
    "1920x1200",
    "2560x1440",
    "3840x2160",
    "1280x720,1280x1024,1600x1200,1920x1080",
];

/// A size of `vesa_modes`, with one depth or all four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeSize {
    pub width: u16,
    pub height: u16,
    pub bpp: Option<u8>,
}

impl ModeSize {
    /// `1920x1080` or, with a depth, `1920x1080x16`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let parts: Vec<Option<u32>> = text
            .split(['x', 'X'])
            .map(|part| part.trim().parse().ok())
            .collect();
        let (width, height, bpp) = match parts[..] {
            [Some(width), Some(height)] => (width, height, None),
            [Some(width), Some(height), Some(bpp)] => (width, height, Some(bpp)),
            _ => return Err(format!("'{text}' isn't a size such as 1920x1080")),
        };
        if !(320..=4096).contains(&width) || !(200..=4096).contains(&height) {
            return Err(format!("{text} isn't between 320x200 and 4096x4096"));
        }
        let bpp = match bpp {
            None => None,
            // The frame buffer has a byte more for each "24-bit" pixel.
            Some(24) => Some(32),
            Some(bpp @ (8 | 15 | 16 | 32)) => Some(bpp as u8),
            Some(bpp) => return Err(format!("{text}: {bpp} bits a pixel isn't 8, 15, 16 or 32")),
        };
        Ok(Self {
            width: width as u16,
            height: height as u16,
            bpp,
        })
    }

    /// The size as `parse` reads it.
    pub fn text(self) -> String {
        let bpp = self.bpp.map_or(String::new(), |bpp| format!("x{bpp}"));
        format!("{}x{}{bpp}", self.width, self.height)
    }

    fn depths(self) -> impl Iterator<Item = u8> {
        DEPTHS
            .into_iter()
            .filter(move |&bpp| self.bpp.is_none_or(|only| only == bpp))
    }

    /// The bytes of a picture at `bpp` bits a pixel.
    fn bytes(self, bpp: u8) -> usize {
        vbe::pitch_of(self.width, bpp) as usize * self.height as usize
    }

    /// The bytes of a picture at the deepest of its depths.
    fn largest(self) -> usize {
        self.depths().map(|bpp| self.bytes(bpp)).max().unwrap_or(0)
    }
}

/// The settings of the VESA BIOS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VesaSetup {
    /// The sizes added to the BIOS's list (`vesa_modes`).
    pub modes: Vec<ModeSize>,
    /// The megabytes of video memory (`vesa_memory`), or None for as much
    /// as the modes need.
    pub memory: Option<u32>,
}

impl VesaSetup {
    /// The value of `vesa_modes`: sizes between commas or blanks, or
    /// `none`.
    pub fn parse_modes(value: &str) -> Result<Vec<ModeSize>, String> {
        let mut modes = Vec::new();
        if value.trim().eq_ignore_ascii_case("none") {
            return Ok(modes);
        }
        for part in value.split([',', ' ', '\t']).filter(|p| !p.is_empty()) {
            let mode = ModeSize::parse(part)?;
            if !modes.contains(&mode) {
                modes.push(mode);
            }
        }
        if modes.len() > MOST_SIZES {
            return Err(format!("{} sizes are more than {MOST_SIZES}", modes.len()));
        }
        Ok(modes)
    }

    /// The choices of the modes for a menu: `COMMON_MODES`, and what is
    /// set if it isn't one of them.
    pub fn mode_choices(&self) -> Vec<Vec<ModeSize>> {
        let common = COMMON_MODES.iter();
        let mut out: Vec<_> = common.filter_map(|v| Self::parse_modes(v).ok()).collect();
        if !out.contains(&self.modes) {
            out.insert(1, self.modes.clone());
        }
        out
    }

    /// `modes` as `parse_modes` reads them.
    pub fn modes_text(&self) -> String {
        if self.modes.is_empty() {
            return "none".to_string();
        }
        let sizes: Vec<String> = self.modes.iter().map(|m| m.text()).collect();
        sizes.join(",")
    }

    /// The value of `vesa_memory`: megabytes, or `auto`.
    pub fn parse_memory(value: &str) -> Option<Option<u32>> {
        if value.eq_ignore_ascii_case("auto") {
            return Some(None);
        }
        let megabytes = value.parse().ok()?;
        MEMORY_SIZES
            .contains(&megabytes)
            .then_some(Some(megabytes))
    }

    pub fn memory_text(&self) -> String {
        self.memory
            .map_or("auto".to_string(), |megabytes| megabytes.to_string())
    }

    /// The bytes of video memory: those `vesa_memory` sets, or else 4 MB,
    /// and more where the largest mode set needs it, with room for a
    /// second picture to flip to.
    pub fn memory_bytes(&self) -> usize {
        let most = (MOST_MEMORY as usize) << 20;
        match self.memory {
            Some(megabytes) => (megabytes as usize) << 20,
            None => {
                let largest = self.modes.iter().map(|m| m.largest()).max();
                let two = 2 * largest.unwrap_or(0);
                two.next_power_of_two().clamp(vbe::VRAM_SIZE, most)
            }
        }
    }

    /// The modes that `adapter`'s BIOS lists after `vbe::modes`, those that
    /// a picture of fits in `memory` bytes: on the plain Super VGA
    /// `vbe::HIGHER_MODES`, and then the sizes set, with VESA's number for
    /// a mode that has one. The other cards copy real ones, and list more
    /// than those only where the user asks for it.
    pub fn modes_for(&self, adapter: Adapter, memory: usize) -> Vec<VbeMode> {
        let mut out: Vec<VbeMode> = Vec::new();
        if !adapter.takes_vesa_modes() {
            return out;
        }
        if adapter == Adapter::Svga {
            let higher = vbe::HIGHER_MODES.iter().copied();
            out.extend(higher.filter(|m| m.picture_bytes() <= memory));
        }
        let same = |m: &VbeMode, size: ModeSize, bpp: u8| {
            (m.width, m.height, m.bpp) == (size.width, size.height, bpp)
        };
        for (index, &size) in self.modes.iter().enumerate() {
            for bpp in size.depths().filter(|&bpp| size.bytes(bpp) <= memory) {
                let listed = vbe::modes(adapter).any(|m| same(m, size, bpp));
                if listed || out.iter().any(|m| same(m, size, bpp)) {
                    continue;
                }
                let own = vbe::HIGHER_MODES.iter().find(|m| same(m, size, bpp));
                let depth = DEPTHS.iter().position(|&d| d == bpp).unwrap_or(0) as u16;
                out.push(own.copied().unwrap_or_else(|| VbeMode {
                    number: FIRST_NUMBER + 4 * index as u16 + depth,
                    width: size.width,
                    height: size.height,
                    bpp,
                    timing: CrtTiming::for_size(size.width, size.height),
                }));
            }
        }
        out
    }

    /// What of the settings `adapter` can't show, for the user.
    pub fn problems(&self, adapter: Adapter) -> Vec<String> {
        if self.modes.is_empty() {
            return Vec::new();
        }
        if !adapter.takes_vesa_modes() {
            return vec![format!(
                "vesa_modes adds nothing with machine={}: only svga, svga_toadforce, \
                 svga_voodoo3 and svga_banshee take more VESA modes",
                adapter.name()
            )];
        }
        let memory = self.memory_bytes();
        let mut out = Vec::new();
        for size in &self.modes {
            let large: Vec<u8> = size
                .depths()
                .filter(|&bpp| size.bytes(bpp) > memory)
                .collect();
            let Some(&least) = large.first() else {
                continue;
            };
            let depths: Vec<String> = large.iter().map(|bpp| bpp.to_string()).collect();
            out.push(format!(
                "vesa_modes: {}x{} at {} bits a pixel needs {:.1} MB or more, and the card has \
                 {} MB (vesa_memory), so programs don't get it",
                size.width,
                size.height,
                depths.join(", "),
                size.bytes(least) as f64 / (1 << 20) as f64,
                memory >> 20
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(modes: &str, memory: &str) -> VesaSetup {
        VesaSetup {
            modes: VesaSetup::parse_modes(modes).unwrap(),
            memory: VesaSetup::parse_memory(memory).unwrap(),
        }
    }

    #[test]
    fn the_memory_grows_to_two_pictures_of_the_largest_mode() {
        let megabytes = |modes: &str, memory: &str| setup(modes, memory).memory_bytes() >> 20;
        assert_eq!(megabytes("none", "auto"), 4);
        // 1920 x 1080: 2 MB at 8 bits a pixel, 4 at 16 and 8 at 32, each
        // a little less than that many, twice.
        assert_eq!(megabytes("1920x1080x8", "auto"), 4);
        assert_eq!(megabytes("1920x1080x16", "auto"), 8);
        assert_eq!(megabytes("1920x1080", "auto"), 16);
        assert_eq!(megabytes("1920x1200", "auto"), 32);
        assert_eq!(megabytes("4096x4096x16, 640x480", "auto"), 64);
        assert_eq!(megabytes("1920x1080", "4"), 4);
        assert_eq!(megabytes("none", "32"), 32);
    }

    #[test]
    fn a_size_that_cant_work_says_why() {
        let error = |value: &str| VesaSetup::parse_modes(value).unwrap_err();
        assert!(error("1080p").contains("isn't a size"));
        assert!(error("1920").contains("isn't a size"));
        assert!(error("1920x1080x32x2").contains("isn't a size"));
        assert!(error("5120x1440").contains("between 320x200 and 4096x4096"));
        assert!(error("160x100").contains("between 320x200 and 4096x4096"));
        assert!(error("1920x1080x12").contains("12 bits a pixel isn't"));
        let many: Vec<String> = (0..17).map(|i| format!("{}x480", 400 + 8 * i)).collect();
        assert!(error(&many.join(",")).contains("more than 16"));

        // Too little memory for some depths, and a card with a BIOS list
        // of its own.
        let few = setup("1920x1080", "4").problems(Adapter::Svga);
        assert_eq!(few.len(), 1);
        assert!(few[0].contains("at 32 bits a pixel needs 7.9 MB"), "{}", few[0]);
        assert!(setup("1920x1080", "auto").problems(Adapter::Svga).is_empty());
        let trio = setup("1920x1080", "auto").problems(Adapter::S3);
        assert!(trio[0].contains("machine=svga_s3"), "{}", trio[0]);
    }

    #[test]
    fn the_menus_choices_work_and_have_the_one_set() {
        let own = setup("854x480", "auto");
        assert_eq!(own.mode_choices().len(), COMMON_MODES.len() + 1);
        assert_eq!(own.mode_choices()[1], own.modes);
        for value in COMMON_MODES {
            let set = setup(value, "auto");
            assert_eq!(set.modes_text(), value);
            assert_eq!(set.problems(Adapter::Svga), [""; 0], "{value}");
            assert_eq!(set.mode_choices().len(), COMMON_MODES.len());
        }
    }

    #[test]
    fn sizes_with_vesa_numbers_have_those_and_others_their_own() {
        let set = setup("640x480, 1280x1024, 854x480x16, 1920x1080", "auto");
        let modes = set.modes_for(Adapter::Svga, set.memory_bytes());
        let of = |w: u16, h: u16| -> Vec<(u16, u8)> {
            let own = modes.iter().filter(|m| (m.width, m.height) == (w, h));
            own.map(|m| (m.number, m.bpp)).collect()
        };
        assert_eq!(of(640, 480), []);
        assert_eq!(of(1280, 1024), [(0x107, 8), (0x119, 15), (0x11A, 16), (0x11B, 32)]);
        assert_eq!(of(854, 480), [(0x14A, 16)]);
        assert_eq!(of(1920, 1080), [(0x14C, 8), (0x14D, 15), (0x14E, 16), (0x14F, 32)]);
        assert!(set.modes_for(Adapter::S3, 64 << 20).is_empty());
        // Of the four, one doesn't fit in 4 MB.
        let fixed = setup("1920x1080", "4");
        let depths: Vec<u8> = fixed
            .modes_for(Adapter::Svga, fixed.memory_bytes())
            .iter()
            .filter(|m| m.width == 1920)
            .map(|m| m.bpp)
            .collect();
        assert_eq!(depths, [8, 15, 16]);
    }
}
