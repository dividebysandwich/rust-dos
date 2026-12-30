//! The timing of the picture the CRT controller sends to the monitor:
//! scanlines, display enable and vertical retrace, in emulated time. Programs
//! see it through Input Status 1 (port 3DAh) and time their page flips,
//! palette changes and even their timer calibration against it.

/// One frame of the display, as the CRTC counts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrtTiming {
    /// Length of a scanline, horizontal blanking and retrace included.
    pub line_ns: u32,
    /// The part of a scanline with display enable.
    pub hdisplay_ns: u32,
    /// Scanlines per frame.
    pub total: u32,
    /// Scanlines with display enable (Vertical Display End).
    pub display: u32,
    /// First scanline of the vertical retrace.
    pub retrace_start: u32,
    /// First scanline after it.
    pub retrace_end: u32,
}

/// What a Super VGA adds to the VGA's timing registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extension {
    /// The pixel clock the card's clock select picks, in Hz.
    pub clock: Option<u64>,
    /// Characters of 16 dots instead of 8 or 9.
    pub wide_chars: bool,
    /// Bit 8 of the Horizontal Total.
    pub htotal_high: u32,
    /// Bit 10 of the vertical total, display end, retrace start and line
    /// compare.
    pub vertical_high: [u32; 4],
}

/// The two pixel clocks of the VGA.
const CLOCK_25MHZ: u64 = 25_175_000;
const CLOCK_28MHZ: u64 = 28_322_000;

impl CrtTiming {
    /// Whether a monitor showing `old` has to sync again for this: its
    /// line or frame rate is more than 2% off. A multisync monitor blanks
    /// then, and many click a relay.
    pub fn resyncs_from(&self, old: &CrtTiming) -> bool {
        let off = |a: u64, b: u64| a.abs_diff(b) * 50 > b.max(1);
        let frame = |t: &CrtTiming| t.line_ns as u64 * t.total as u64;
        old.line_ns != 0 && (off(self.line_ns as u64, old.line_ns as u64) || off(frame(self), frame(old)))
    }

    /// 400 displayed scanlines at 70 Hz: the text modes, mode 13h and the
    /// 200 and 350-line modes (31.469 kHz, 449 lines).
    pub const VGA_400: Self = Self {
        line_ns: 31_778,
        hdisplay_ns: 25_422,
        total: 449,
        display: 400,
        retrace_start: 412,
        retrace_end: 414,
    };
    /// 640x480 at 60 Hz (31.469 kHz, 525 lines).
    pub const VESA_480: Self = Self {
        line_ns: 31_778,
        hdisplay_ns: 25_422,
        total: 525,
        display: 480,
        retrace_start: 490,
        retrace_end: 492,
    };
    /// 800x600 at 60 Hz (40 MHz pixel clock, 1056 dots, 37.879 kHz).
    pub const VESA_600: Self = Self {
        line_ns: 26_400,
        hdisplay_ns: 20_000,
        total: 628,
        display: 600,
        retrace_start: 601,
        retrace_end: 605,
    };
    /// 1024x768 at 60 Hz (65 MHz pixel clock, 1344 dots, 48.363 kHz).
    pub const VESA_768: Self = Self {
        line_ns: 20_677,
        hdisplay_ns: 15_754,
        total: 806,
        display: 768,
        retrace_start: 771,
        retrace_end: 777,
    };

    /// 1280x1024 at 60 Hz (108 MHz pixel clock, 1688 dots, 63.981 kHz).
    pub const VESA_1024: Self = Self {
        line_ns: 15_630,
        hdisplay_ns: 11_852,
        total: 1066,
        display: 1024,
        retrace_start: 1025,
        retrace_end: 1028,
    };
    /// 1600x1200 at 60 Hz (162 MHz pixel clock, 2160 dots, 75 kHz).
    pub const VESA_1200: Self = Self {
        line_ns: 13_333,
        hdisplay_ns: 9_877,
        total: 1250,
        display: 1200,
        retrace_start: 1201,
        retrace_end: 1204,
    };

    /// The timing of a mode of any size, at 60 Hz: VESA's own for the sizes
    /// above (Display Monitor Timings), and for others what VESA's formula
    /// gives (`cvt`). Modes less than 640 pixels wide are shown doubled,
    /// and have the timing of the doubled lines.
    pub fn for_size(width: u16, height: u16) -> Self {
        match (width, height) {
            (640, 480) => Self::VESA_480,
            (800, 600) => Self::VESA_600,
            (1024, 768) => Self::VESA_768,
            (1280, 1024) => Self::VESA_1024,
            (1600, 1200) => Self::VESA_1200,
            (..640, _) => Self::cvt(2 * width as u32, 2 * height as u32),
            _ => Self::cvt(width as u32, height as u32),
        }
    }

    /// The timing that VESA's Coordinated Video Timings standard (version
    /// 1.2, 5.2 and 5.3, the formula for CRT blanking) gives a picture of
    /// `width` by `height` at 60 Hz.
    pub fn cvt(width: u32, height: u32) -> Self {
        // The width in whole characters.
        let active = width / 8 * 8;
        // The sync's lines tell a monitor the picture's shape (table 3-2),
        // whose width is in whole characters too: 1360x768 is 16:9.
        let shape = |w: u32, h: u32| height * w / h / 8 * 8 == active;
        let sync = match () {
            _ if shape(4, 3) => 4,
            _ if shape(16, 9) => 5,
            _ if shape(16, 10) => 6,
            _ if matches!((width, height), (1280, 1024 | 768)) => 7,
            _ => 10,
        };
        // At least 550 us of sync and back porch, after a front porch of 3
        // lines, and a back porch of at least 6.
        let line_us = (1_000_000.0 / 60.0 - 550.0) / (height + 3) as f64;
        let after = ((550.0 / line_us) as u32 + 1).max(sync + 6);
        // The part of a line that is blank, in percent, and its dots in
        // steps of two characters.
        let blank = (30.0 - 0.3 * line_us).max(20.0);
        let dots = active + (active as f64 * blank / (100.0 - blank)) as u32 / 16 * 16;
        // The pixel clock in steps of 0.25 MHz.
        let mhz = (dots as f64 / line_us * 4.0).floor() / 4.0;
        Self {
            line_ns: (dots as f64 * 1000.0 / mhz).round() as u32,
            hdisplay_ns: (active as f64 * 1000.0 / mhz).round() as u32,
            total: height + 3 + after,
            display: height,
            retrace_start: height + 3,
            retrace_end: height + 3 + sync,
        }
    }

    /// The timing a VGA produces from its registers: the pixel clock from
    /// the Miscellaneous Output register (bits 2-3), 8 or 9-dot characters
    /// and the halved clock from the sequencer's Clocking Mode (`seq01`),
    /// and the horizontal and vertical counts from the CRTC. None if the
    /// registers describe no picture a monitor could show, as happens
    /// halfway through reprogramming them.
    pub fn from_registers(misc: u8, seq01: u8, crtc: &[u8]) -> Option<Self> {
        Self::from_extended_registers(misc, seq01, crtc, &Extension::default())
    }

    /// The timing from the registers with a Super VGA's extensions to
    /// them (`ext`): its own clock, wider characters and more bits.
    pub fn from_extended_registers(misc: u8, seq01: u8, crtc: &[u8], ext: &Extension) -> Option<Self> {
        let mut clock = match ((misc >> 2) & 3, ext.clock) {
            (_, Some(clock)) => clock,
            (1, None) => CLOCK_28MHZ,
            _ => CLOCK_25MHZ,
        };
        if seq01 & 0x08 != 0 {
            clock /= 2;
        }
        let mut dots: u64 = if seq01 & 0x01 != 0 { 8 } else { 9 };
        if ext.wide_chars {
            dots *= 2;
        }
        let htotal = (crtc[0x00] as u64 | ext.htotal_high as u64) + 5;
        let hdisplay = crtc[0x01] as u64 + 1;

        // Bits 8 and 9 of the vertical counts are in the Overflow register.
        let overflow = crtc[0x07] as u32;
        let high = |bit8: u32, bit9: u32| ((overflow >> bit8) & 1) << 8 | ((overflow >> bit9) & 1) << 9;
        let [total_high, display_high, retrace_high, _] = ext.vertical_high;
        let mut total = (crtc[0x06] as u32 | high(0, 5) | total_high) + 2;
        let mut display = (crtc[0x12] as u32 | high(1, 6) | display_high) + 1;
        let mut retrace_start = crtc[0x10] as u32 | high(2, 7) | retrace_high;
        // The retrace ends when the low four bits of the line counter
        // match Vertical Retrace End.
        let length = match (crtc[0x11] as u32).wrapping_sub(retrace_start) & 0x0F {
            0 => 16,
            n => n,
        };
        let mut retrace_end = retrace_start + length;
        // CRTC Mode Control bit 2: the vertical counter advances every
        // second scanline.
        if crtc[0x17] & 0x04 != 0 {
            total *= 2;
            display *= 2;
            retrace_start *= 2;
            retrace_end *= 2;
        }

        let ns = |chars: u64| (chars * dots * 1_000_000_000 + clock / 2) / clock;
        let line_ns = ns(htotal);
        let timing = Self {
            line_ns: line_ns as u32,
            hdisplay_ns: ns(hdisplay) as u32,
            total,
            display,
            retrace_start,
            retrace_end,
        };
        let line_hz = 1_000_000_000 / line_ns.max(1);
        let frame_hz = 1_000_000_000 / timing.frame_ns().max(1);
        // A card's own clock drives modes past a VGA monitor's 70 kHz: a
        // Voodoo3's 1600x1200 at 100 Hz has lines at 125 kHz.
        let most = if ext.clock.is_some() { 130_000 } else { 70_000 };
        let sane = hdisplay <= htotal
            && display <= total
            && retrace_start < total
            && (15_000..=most).contains(&line_hz)
            && (40..=120).contains(&frame_hz);
        sane.then_some(timing)
    }

    /// The timing an EGA produces from its registers: the 14.318 or 16.257
    /// MHz clock (Miscellaneous Output bits 2-3), halved by the sequencer's
    /// Clocking Mode bit 3, 8 or 9-dot characters, and the CRTC's counts,
    /// which on the EGA are the totals less 2, with only bit 8 of the
    /// vertical ones in the Overflow register.
    pub fn from_ega_registers(misc: u8, seq01: u8, crtc: &[u8]) -> Option<Self> {
        let mut clock: u64 = if (misc >> 2) & 3 == 1 { 16_257_000 } else { 14_318_180 };
        if seq01 & 0x08 != 0 {
            clock /= 2;
        }
        let dots: u64 = if seq01 & 0x01 != 0 { 8 } else { 9 };
        let htotal = crtc[0x00] as u64 + 2;
        let hdisplay = (crtc[0x01] as u64 + 1).min(htotal);
        let overflow = crtc[0x07] as u32;
        let high = |bit: u32| ((overflow >> bit) & 1) << 8;
        let mut total = (crtc[0x06] as u32 | high(0)) + 2;
        let mut display = (crtc[0x12] as u32 | high(1)) + 1;
        let mut retrace_start = crtc[0x10] as u32 | high(2);
        let length = match (crtc[0x11] as u32).wrapping_sub(retrace_start) & 0x0F {
            0 => 16,
            n => n,
        };
        let mut retrace_end = retrace_start + length;
        if crtc[0x17] & 0x04 != 0 {
            total *= 2;
            display *= 2;
            retrace_start *= 2;
            retrace_end *= 2;
        }
        let ns = |chars: u64| (chars * dots * 1_000_000_000 + clock / 2) / clock;
        let timing = Self {
            line_ns: ns(htotal) as u32,
            hdisplay_ns: ns(hdisplay) as u32,
            total,
            display: display.min(total),
            retrace_start,
            retrace_end,
        };
        let line_hz = 1_000_000_000 / timing.line_ns.max(1) as u64;
        let frame_hz = 1_000_000_000 / timing.frame_ns().max(1);
        let sane = retrace_start < total && (15_000..=30_000).contains(&line_hz) && (40..=90).contains(&frame_hz);
        sane.then_some(timing)
    }

    /// The timing a Motorola 6845 (the CGA's and MDA's CRTC) produces from
    /// its registers R0-R9 at `char_clock` characters a second: R0 + 1
    /// characters a scanline, R1 of them shown; R4 + 1 character rows of
    /// R9 + 1 scanlines, and R5 more scanlines, a frame, R6 rows shown; the
    /// vertical sync from row R7 on, 16 scanlines long.
    pub fn from_6845(regs: &[u8], char_clock: u64) -> Option<Self> {
        let htotal = regs[0] as u64 + 1;
        let hdisplay = (regs[1] as u64).min(htotal);
        let row = (regs[9] & 0x1F) as u32 + 1;
        let total = (regs[4] & 0x7F) as u32 * row + row + (regs[5] & 0x1F) as u32;
        let display = ((regs[6] & 0x7F) as u32 * row).min(total);
        let retrace_start = (regs[7] & 0x7F) as u32 * row;
        let ns = |chars: u64| (chars * 1_000_000_000 + char_clock / 2) / char_clock;
        let timing = Self {
            line_ns: ns(htotal) as u32,
            hdisplay_ns: ns(hdisplay) as u32,
            total,
            display,
            retrace_start,
            retrace_end: retrace_start + 16,
        };
        let frame_hz = 1_000_000_000 / timing.frame_ns().max(1);
        let sane = retrace_start < total && (40..=120).contains(&frame_hz) && timing.line_ns > 0;
        sane.then_some(timing)
    }

    pub fn frame_ns(&self) -> u64 {
        self.line_ns as u64 * self.total as u64
    }

    pub fn hz(&self) -> f64 {
        1e9 / self.frame_ns() as f64
    }

    /// Input Status 1 at time `t_ns`: bit 3 during the vertical retrace,
    /// bit 0 whenever display enable is off (horizontal or vertical
    /// blanking). Lines below the display keep bit 0 set, so a program
    /// counting its 1-to-0 edges sees `display` of them per frame.
    pub fn status(&self, t_ns: u64) -> u8 {
        let pos = t_ns % self.frame_ns();
        let line = (pos / self.line_ns as u64) as u32;
        let column = pos % self.line_ns as u64;
        let mut status = 0;
        if self.in_retrace(line) {
            status |= 0x08;
        }
        if line >= self.display || column >= self.hdisplay_ns as u64 {
            status |= 0x01;
        }
        status
    }

    /// Where the beam is at time `t_ns`: the scanline, and how far into it.
    pub fn position(&self, t_ns: u64) -> (u32, u64) {
        let pos = t_ns % self.frame_ns();
        ((pos / self.line_ns as u64) as u32, pos % self.line_ns as u64)
    }

    fn in_retrace(&self, line: u32) -> bool {
        // A retrace may run past the last line into the next frame.
        (line + self.total - self.retrace_start) % self.total
            < self.retrace_end - self.retrace_start
    }

    /// When the bits `mask` of `status` next change after `t_ns`, or the
    /// next vertical retrace begins if that is sooner (a program polling
    /// the status can only tell times apart by those bits).
    pub fn next_status_change(&self, t_ns: u64, mask: u8) -> u64 {
        let frame = self.frame_ns();
        let line_ns = self.line_ns as u64;
        let start = t_ns - t_ns % frame;
        let pos = t_ns % frame;
        let line = (pos / line_ns) as u32;
        let column = pos % line_ns;
        let mut next = self.next_retrace(t_ns + 1);
        if mask & 0x08 != 0 {
            // The retrace's other end: the first line from the next on
            // whose retrace state differs.
            let now = self.in_retrace(line);
            if let Some(l) = (line + 1..line + 1 + self.total).find(|&l| self.in_retrace(l % self.total) != now) {
                next = next.min(start + l as u64 * line_ns);
            }
        }
        if mask & 0x01 != 0 {
            let edge = if line >= self.display {
                // Blanked to the end of the frame.
                start + frame
            } else if column < self.hdisplay_ns as u64 {
                start + line as u64 * line_ns + self.hdisplay_ns as u64
            } else if line + 1 >= self.display {
                // The last line shown: blanked to the end of the frame.
                start + frame
            } else {
                start + (line as u64 + 1) * line_ns
            };
            next = next.min(edge);
        }
        next
    }

    fn retrace_ns(&self) -> u64 {
        self.retrace_start as u64 * self.line_ns as u64
    }

    /// The number of vertical retraces that began up to time `t_ns`.
    pub fn retraces(&self, t_ns: u64) -> u64 {
        (t_ns + self.frame_ns() - self.retrace_ns()) / self.frame_ns()
    }

    /// A number that goes up by one at the end of each vertical retrace,
    /// at time `t_ns`, for telling whether one ended between two times. It
    /// isn't a count from zero: a retrace may run past the last line and
    /// end in the next frame, and the number is offset so that it never
    /// goes below zero.
    pub fn retrace_ends(&self, t_ns: u64) -> u64 {
        let end_ns = self.retrace_end as u64 * self.line_ns as u64;
        (t_ns + 2 * self.frame_ns()).saturating_sub(end_ns) / self.frame_ns()
    }

    /// When the first vertical retrace after `t_ns` begins.
    pub fn next_retrace(&self, t_ns: u64) -> u64 {
        self.retraces(t_ns) * self.frame_ns() + self.retrace_ns()
    }

    /// When the picture's first line after `t_ns` begins: a frame's start,
    /// after the vertical retrace and blanking that latched the Start
    /// Address for it.
    pub fn next_display(&self, t_ns: u64) -> u64 {
        (t_ns / self.frame_ns() + 1) * self.frame_ns()
    }

    /// When the picture's first line begins, if `t_ns` lies between a
    /// vertical retrace and that line. Programs that flip or scroll at the
    /// retrace change the screen's memory there, where a monitor shows
    /// nothing. None more than a quarter of a frame before the line: a
    /// program can put the retrace early in its frame, and a frame held
    /// that long would be late for nothing.
    pub fn blanking_end(&self, t_ns: u64) -> Option<u64> {
        let phase = t_ns % self.frame_ns();
        (phase >= self.retrace_ns() && self.frame_ns() - phase <= self.frame_ns() / 4)
            .then(|| self.next_display(t_ns))
    }
}

crate::state_fields!(CrtTiming { line_ns, hdisplay_ns, total, display, retrace_start, retrace_end });


#[cfg(test)]
mod tests {
    use super::*;

    /// CRTC registers 00h-18h of the IBM BIOS mode 3.
    const MODE_3: [u8; 25] = [
        0x5F, 0x4F, 0x50, 0x82, 0x55, 0x81, 0xBF, 0x1F, 0x00, 0x4F, 0x0D, 0x0E, 0x00, 0x00, 0x00,
        0x00, 0x9C, 0x8E, 0x8F, 0x28, 0x1F, 0x96, 0xB9, 0xA3, 0xFF,
    ];

    /// The timings that VESA's CVT standard gives common sizes: the pixel
    /// clock in MHz, the dots of a line, the lines, and those of the sync.
    #[test]
    fn a_size_without_a_monitor_timing_has_the_formulas() {
        for (width, height, mhz, dots, lines, sync) in [
            (1920, 1080, 173.0, 2576.0, 1120, 1083..1088),
            (1280, 720, 74.5, 1664.0, 748, 723..728),
            (1280, 800, 83.5, 1680.0, 831, 803..809),
            (1920, 1200, 193.25, 2592.0, 1245, 1203..1209),
            (2560, 1440, 312.25, 3488.0, 1493, 1443..1448),
            // A width is rounded down to whole characters, and the shape
            // is that of the width rounded.
            (1366, 768, 84.75, 1776.0, 798, 771..776),
            (1224, 768, 76.0, 1592.0, 798, 771..777),
        ] {
            let timing = CrtTiming::for_size(width, height);
            assert_eq!(timing.line_ns, (dots * 1000.0_f64 / mhz).round() as u32, "{width}");
            assert_eq!(timing.total, lines, "{width}");
            assert_eq!(timing.retrace_start..timing.retrace_end, sync, "{width}");
            assert_eq!(timing.display, height as u32);
        }
        assert_eq!(CrtTiming::for_size(1600, 1200), CrtTiming::VESA_1200);
        assert_eq!(CrtTiming::for_size(1280, 1024), CrtTiming::VESA_1024);
        // Every size has a line for each of the picture's, and about 60 Hz:
        // the formula misses it by more the fewer lines there are.
        for (width, height) in [(320, 200), (854, 480), (4096, 200), (400, 4096), (4096, 4096)] {
            let timing = CrtTiming::for_size(width, height);
            assert!(timing.display >= height as u32 && timing.total > timing.retrace_end);
            assert!(timing.hdisplay_ns < timing.line_ns, "{width}x{height}: {timing:?}");
            let hz = 1e9 / (timing.line_ns as f64 * timing.total as f64);
            assert!((57.0..61.0).contains(&hz), "{width}x{height}: {hz}");
        }
    }

    #[test]
    fn mode_3_is_the_70_hz_timing() {
        // 100 characters of 9 dots at 28.322 MHz: 31.777 µs, 449 lines.
        let t = CrtTiming::from_registers(0x67, 0x00, &MODE_3).unwrap();
        assert_eq!((t.line_ns, t.hdisplay_ns), (31_777, 25_422));
        assert_eq!((t.total, t.display, t.retrace_start, t.retrace_end), (449, 400, 412, 414));
        assert!((t.hz() - 70.09).abs() < 0.01);
    }

    #[test]
    fn nonsense_registers_give_no_timing() {
        let mut crtc = MODE_3;
        crtc[0x06] = 0;
        crtc[0x07] = 0;
        assert_eq!(CrtTiming::from_registers(0x67, 0x00, &crtc), None);
    }

    #[test]
    fn blanking_ends_at_the_picture_and_stays_short() {
        let vga = CrtTiming::VGA_400;
        let frame = vga.frame_ns();
        assert_eq!(vga.blanking_end(frame - 1), Some(frame));
        assert_eq!(vga.blanking_end(vga.retrace_ns()), Some(frame));
        assert_eq!(vga.blanking_end(vga.retrace_ns() - 1), None);
        assert_eq!(vga.blanking_end(frame), None);
        let early = CrtTiming { retrace_start: 10, ..vga };
        assert_eq!(early.blanking_end(early.retrace_ns()), None);
        assert_eq!(early.blanking_end(frame - 1), Some(frame));
    }

    #[test]
    fn retrace_ends_step_at_the_end_of_each_retrace() {
        let vga = CrtTiming::VGA_400;
        let (line, frame) = (vga.line_ns as u64, vga.frame_ns());
        let end = 414 * line;
        assert_eq!(vga.retrace_ends(end - 1) + 1, vga.retrace_ends(end));
        assert_eq!(vga.retrace_ends(end), vga.retrace_ends(end + frame - 1));
        assert_eq!(vga.retrace_ends(end) + 1, vga.retrace_ends(end + frame));
        // A retrace that runs past the last line ends 7 lines into the
        // next frame.
        let late = CrtTiming { retrace_start: 440, retrace_end: 456, ..vga };
        let end = 7 * line;
        assert_eq!(late.retrace_ends(0), late.retrace_ends(end - 1));
        assert_eq!(late.retrace_ends(end - 1) + 1, late.retrace_ends(end));
        assert_eq!(late.retrace_ends(end) + 1, late.retrace_ends(end + frame));
    }

    #[test]
    fn retrace_and_display_enable() {
        let t = CrtTiming::VGA_400;
        let line = t.line_ns as u64;
        assert_eq!(t.status(0), 0);
        assert_eq!(t.status(t.hdisplay_ns as u64), 0x01);
        assert_eq!(t.status(400 * line), 0x01);
        assert_eq!(t.status(412 * line), 0x09);
        assert_eq!(t.status(414 * line), 0x01);
        assert_eq!(t.retraces(412 * line - 1), 0);
        assert_eq!(t.retraces(412 * line), 1);
        assert_eq!(t.next_retrace(0), 412 * line);
        assert_eq!(t.next_retrace(412 * line), 412 * line + t.frame_ns());
        assert_eq!(t.next_display(0), t.frame_ns());
        assert_eq!(t.next_display(412 * line), t.frame_ns());
        assert_eq!(t.next_display(t.frame_ns()), 2 * t.frame_ns());
    }
}
