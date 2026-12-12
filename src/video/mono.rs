//! Monochrome monitors (`monochrome`): the picture as a tube with a single
//! phosphor shows it. A monochrome monitor on a colour card sees only how
//! bright each colour is, so every pixel becomes its luminance in the
//! phosphor's colour: white, the amber of the P3 phosphor, or the green of
//! the P1.

use super::Frame;

/// The monitor's phosphor, or `Off` for a colour monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Monochrome {
    #[default]
    Off,
    White,
    Amber,
    Green,
}

impl Monochrome {
    pub const ALL: [Monochrome; 4] = [Monochrome::Off, Monochrome::White, Monochrome::Amber, Monochrome::Green];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mono| mono.name().eq_ignore_ascii_case(s.trim()))
    }

    pub fn name(self) -> &'static str {
        match self {
            Monochrome::Off => "off",
            Monochrome::White => "white",
            Monochrome::Amber => "amber",
            Monochrome::Green => "green",
        }
    }

    /// The monitor as the settings window shows it.
    pub fn describe(self) -> &'static str {
        match self {
            Monochrome::Off => "off (colour)",
            Monochrome::White => "white",
            Monochrome::Amber => "amber",
            Monochrome::Green => "green",
        }
    }

    /// The phosphor's colour at full brightness, if the monitor has one.
    pub fn phosphor(self) -> Option<[u8; 3]> {
        match self {
            Monochrome::Off => None,
            Monochrome::White => Some([0xFF, 0xFF, 0xFF]),
            Monochrome::Amber => Some([0xFF, 0xB0, 0x00]),
            Monochrome::Green => Some([0x33, 0xFF, 0x33]),
        }
    }
}

/// How bright a colour looks: its luma, weighted as television and the
/// VGA BIOS's gray-scale summing weigh red, green and blue (30%, 59% and
/// 11%).
fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((77 * r as u32 + 150 * g as u32 + 29 * b as u32 + 128) >> 8) as u8
}

/// The phosphor's colour at each luma, black to full brightness.
fn ramp(phosphor: [u8; 3]) -> [[u8; 3]; 256] {
    let mut ramp = [[0; 3]; 256];
    for (y, entry) in ramp.iter_mut().enumerate() {
        *entry = phosphor.map(|c| ((y as u32 * c as u32 + 127) / 255) as u8);
    }
    ramp
}

/// Show `frame` as the monitor `mono` would. A colour monitor leaves it as
/// it is.
pub fn apply(frame: &mut Frame, mono: Monochrome) {
    apply_rows(frame, mono, 0..frame.height as usize);
}

/// Apply the monitor to restored rows, leaving the rest of an already
/// composed picture alone. Applying it twice to a tinted row darkens it.
pub fn apply_rows(frame: &mut Frame, mono: Monochrome, rows: std::ops::Range<usize>) {
    let Some(phosphor) = mono.phosphor() else {
        return;
    };
    let ramp = ramp(phosphor);
    let bytes = frame.width as usize * 4;
    for pixel in frame.rgba[rows.start * bytes..rows.end * bytes].as_chunks_mut::<4>().0 {
        let [r, g, b, _] = *pixel;
        let [r, g, b] = ramp[luma(r, g, b) as usize];
        *pixel = [r, g, b, 255];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tinted(mono: Monochrome, pixels: &[[u8; 3]]) -> Vec<[u8; 3]> {
        let mut frame = Frame::from_rgb(pixels.len() as u32, 1, pixels.concat());
        apply(&mut frame, mono);
        frame.rgba.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect()
    }

    #[test]
    fn monitor_names_select_the_expected_phosphor() {
        for (name, mono) in [
            ("off", Monochrome::Off),
            ("white", Monochrome::White),
            ("amber", Monochrome::Amber),
            ("green", Monochrome::Green),
        ] {
            assert_eq!(mono.name(), name, "{mono:?}");
            assert_eq!(Monochrome::parse(name), Some(mono), "{name}");
        }
        assert_eq!(Monochrome::parse(" Amber "), Some(Monochrome::Amber));
        assert_eq!(Monochrome::parse("paper"), None);
    }

    #[test]
    fn a_colour_monitor_changes_nothing() {
        let pixels = [[0xAA, 0x55, 0x00], [0x12, 0x34, 0x56]];
        assert_eq!(tinted(Monochrome::Off, &pixels), pixels);
    }

    #[test]
    fn black_one_third_and_full_brightness_use_the_selected_phosphor() {
        // At one third brightness the amber tube's green component
        // rounds from 176/3 to 59. Both weak green-tube channels
        // divide evenly, from 51 to 17.
        for (mono, dim, full) in [
            (Monochrome::White, [85; 3], [255; 3]),
            (Monochrome::Amber, [85, 59, 0], [255, 176, 0]),
            (Monochrome::Green, [17, 85, 17], [51, 255, 51]),
        ] {
            let out = tinted(mono, &[[0; 3], [85; 3], [255; 3]]);
            assert_eq!(out, [[0; 3], dim, full], "{mono:?}");
        }
    }

    #[test]
    fn a_white_monitor_weights_the_primary_colours_by_luma() {
        // Green is the brightest of the three, blue the darkest.
        let out = tinted(Monochrome::White, &[[0xFF, 0, 0], [0, 0xFF, 0], [0, 0, 0xFF]]);
        assert_eq!(out, [[77; 3], [149; 3], [29; 3]]);
    }
}
