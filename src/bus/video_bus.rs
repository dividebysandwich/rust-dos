//! The bus time of the CPU's accesses to video memory (#2885).
//!
//! A write or read of a display card's memory takes the card's time on
//! the bus it sits on, which an instruction count alone doesn't charge: on
//! a 486DX2-66 with a Cirrus Logic GD5428 on the VESA local bus, a copy of
//! 64,000 bytes into mode 13h's memory takes about 9 ms (#2879). The bus
//! charges that time as stalled instruction counts (`Clock::stalled`), as
//! it charges a port's (`IO_WRITE_NS`): the emulated time a program needs
//! to draw a frame then doesn't fall below what the card lets it.
//!
//! Each card has its time per access in its bus's clocks, for a byte, a
//! word and a dword written and read, as 86Box's `video_timings_t` tables
//! have them (86Box's `vid_cl54xx.c`, `vid_s3.c` and the others; the table
//! below names each one), and the bus's clock: an ISA bus's 8.33 MHz, the
//! VESA local bus's and PCI's 33 MHz, AGP's 66 MHz. 86Box charges a write
//! through the VGA's memory logic (its planes, chain 4, odd/even: modes
//! 13h, X, the EGA's and the text modes) byte by byte, whatever the
//! instruction's width (`svga_writel_common` when `svga->fast` is off),
//! and an access to a packed mode's memory (a VESA mode's window, the
//! linear frame buffer, a Banshee's memory) by its width. So does this,
//! and 86Box's GD5428 on the VLB comes out at the 9 ms measured in it.
//! The ToadForce alone takes write-combined writes to its linear frame
//! buffer as AGP 4x Fast Writes, in bursts (`TOADFORCE`), and a VESA
//! mode's window at A0000h has a path of its own (`Path::Window`) so that
//! those bursts don't reach it.
//!
//! The charges are fixed point, 16 bits of fraction of an instruction
//! count (`VideoCost::fp`), worked out for the speed whenever it changes,
//! and their fractions add up in `Clock::video_frac`: a byte that takes
//! 0.36 counts at 3000 cycles still costs that much on average. Reads
//! take a `&Bus`, so they add to `VideoCost::reads`, which the next write,
//! port access or batch charges (`Bus::charge_video_reads`).
//! Translated code charges its own accesses the same way, from the same
//! table (`dynrec::x64`'s `bus_time`).

use super::Bus;
use crate::cpu::CpuModel;
use crate::video::adapter::Adapter;

/// The bus a card sits on, and the length of its clock in picoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardBus {
    /// The AT bus, 8.33 MHz (86Box's `ISA_CYCLES`, a 486DX2-66's clock
    /// divided by 8).
    Isa,
    /// The VESA local bus, the 486's own bus at 33 MHz.
    Vlb,
    Pci,
    /// AGP's 66 MHz.
    Agp,
}

impl CardBus {
    fn clock_ps(self) -> u64 {
        match self {
            CardBus::Isa => 120_000,
            CardBus::Vlb | CardBus::Pci => 30_000,
            CardBus::Agp => 15_000,
        }
    }
}

/// A card's time per access, in its bus's clocks: a byte, a word and a
/// dword written, and read (86Box's `video_timings_t`), and whether the
/// card takes write-combined writes as AGP 4x Fast Writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timings {
    pub bus: CardBus,
    pub write: [u8; 3],
    pub read: [u8; 3],
    /// Whether writes to the linear frame buffer (`Path::Packed`) that
    /// reach the card write-combined go as AGP 4x Fast Writes:
    /// `FAST_WRITE_CLOCKS` for each `FAST_WRITE_BYTES`, whatever the
    /// width of the accesses that filled them, in place of `write`'s
    /// clocks for each access (`VideoCost::refresh`).
    pub fast_writes: bool,
}

/// A write-combined burst of AGP 4x Fast Writes: a P6's 32-byte
/// write-combining buffer, which bytes, words and dwords fill alike
/// (Intel's Software Developer's Manual, volume 3A, 11.3.1), in one
/// address clock and two clocks of 16 bytes (AGP 2.0, 3.5.3.4, p. 79,
/// and 3.5.3.5, p. 85): 5.625 ns a dword at best, since the spec allows
/// a wait state and a dead clock between transactions (pp. 87 and 96).
const FAST_WRITE_CLOCKS: u64 = 3;
const FAST_WRITE_BYTES: u64 = 32;

const fn timings(bus: CardBus, write: [u8; 3], read: [u8; 3]) -> Timings {
    Timings {
        bus,
        write,
        read,
        fast_writes: false,
    }
}

/// The ToadForce's: it is modelled on the GeForce4 MX that it reports by
/// default (`toadforce_identity` changes only names and IDs), which takes
/// the CPU's writes to its linear frame buffer as AGP 4x Fast Writes.
/// Intel's Accelerated Graphics Port Interface Specification, Revision
/// 2.0 (May 1998): 3.5.3.4, "4x Data Transfers" (p. 79), moves 16 bytes
/// in a 66 MHz clock, four pieces of 4 bytes; 3.5.3.5, "Fast Write
/// Transfers" (p. 83), has the core logic pass the CPU's data to the card
/// directly, not through main memory, at 4x too (p. 85), each transaction
/// after an address clock; and 4.1.1 (p. 155) gives 4x mode peak
/// bandwidths of up to 1066 MB/s. NVIDIA's technical brief "AGP 4X With
/// Fast Writes" (1999) gives the GeForce 256 Fast Writes, and GeForce4 MX
/// boards list AGP 4x with Fast Writes. A 32-byte write-combined burst
/// takes three clocks (`FAST_WRITE_CLOCKS`), 5.625 ns a dword, against
/// the Voodoo3's 15 ns: with the address clock, two thirds of that
/// mode's peak (about 711 MB/s), not a measured sustained rate.
///
/// Only write-combined writes come in such bursts, and only a board with
/// Fast Writes takes them as such. The rate needs a Pentium III, the
/// ToadForce's default: write-combining came with the P6, through its
/// MTRRs (SDM volume 3A, 11.3), but Fast Writes came with the Pentium
/// III's chipsets (NVIDIA's brief names the 820; the 440BX has none). It
/// also needs a frame buffer that the MTRRs map write-combining, as a
/// Windows display driver does. rust-dos models no MTRRs (#4116), so it
/// takes a running program of the built-in Windows, whose driver is
/// rust-dos's own, as the sign (`VideoCost::refresh`). A DOS program
/// usually finds the buffer uncached, and a Windows booted in the machine
/// has no ToadForce driver to map it, so each of their writes is a
/// transaction of its own, which Fast Writes don't speed up. Those keep
/// the Voodoo3's charge of one clock a dword, as do the A0000 window, in
/// the planar modes (`Path::Vga`) and a VESA mode's bank (`Path::Window`),
/// which is uncached, and reads (`timing_banshee_agp`), which no source
/// here replaces. That one clock is 86Box's table: AGP 2.0 gives a lone
/// write an address clock and a data clock (3.5.3.5.3.1.2, Figure 3-50,
/// p. 100), and #4116 records the difference.
const TOADFORCE: Timings = Timings {
    fast_writes: true,
    ..timings(CardBus::Agp, [2, 2, 1], [20, 20, 21])
};

/// 86Box's `timing_gd54xx_isa`, `_vlb` and `_pci`: the Super VGA's, as
/// #2879 measured a GD5428 in it.
const GD54XX_ISA: [[u8; 3]; 2] = [[3, 3, 6], [8, 8, 12]];
const GD54XX_LOCAL: [[u8; 3]; 2] = [[4, 4, 8], [10, 10, 20]];

/// 86Box's `timing_banshee_agp`: the Voodoo3's, and the Super VGA's in the
/// VESA modes a GD54xx has no counterpart of (`Bus::in_large_vesa_mode`).
/// No card of the GD54xx's time showed them. At its 240 ns a dword a
/// picture of 1920x1080 at 32 bits would take half a second to write, so
/// they have the time of a card that could show such a picture.
const BANSHEE_AGP: Timings = timings(CardBus::Agp, [2, 2, 1], [20, 20, 21]);

impl Timings {
    /// The card `adapter` is, on the bus a machine with a `model` gives
    /// it, or None for a card in system memory (the Tandy's and PCjr's).
    pub fn of(adapter: Adapter, model: CpuModel) -> Option<Timings> {
        use CardBus::*;
        // A card made for the VESA local bus and PCI sits on the 486's
        // local bus, and on a Pentium's or later PCI bus (a 386's too had
        // local bus boards).
        let local = if matches!(model, CpuModel::I386 | CpuModel::I486) { Vlb } else { Pci };
        Some(match adapter {
            // A Super VGA on a 386 is an ISA card.
            Adapter::Svga if model == CpuModel::I386 => {
                timings(Isa, GD54XX_ISA[0], GD54XX_ISA[1])
            }
            Adapter::Svga => timings(local, GD54XX_LOCAL[0], GD54XX_LOCAL[1]),
            // `timing_s3_trio64_vlb` and `_pci`.
            Adapter::S3 => timings(local, [3, 2, 4], [25, 25, 40]),
            // `timing_virge_dx_pci`. 86Box has no Vérité: the ViRGE's.
            Adapter::S3Virge | Adapter::S3VirgeVx | Adapter::Verite => {
                timings(Pci, [2, 2, 3], [28, 28, 45])
            }
            // `timing_et4000_isa`.
            Adapter::Et4000 => timings(Isa, [3, 3, 6], [5, 5, 10]),
            Adapter::Voodoo3 => BANSHEE_AGP,
            // Fast Writes came with the Pentium III (`TOADFORCE`).
            Adapter::ToadForce => Timings {
                fast_writes: model >= CpuModel::PentiumIII,
                ..TOADFORCE
            },
            // `timing_banshee` (PCI).
            Adapter::Banshee => timings(Pci, [2, 2, 1], [20, 20, 21]),
            // `timing_mach64_pci`.
            Adapter::AtiRage | Adapter::AtiRage2 => timings(Pci, [2, 2, 1], [20, 20, 21]),
            // `timing_vga`, `timing_ega`, `timing_cga` and the MDA's and
            // Hercules': 8 ISA clocks a byte.
            Adapter::Vga | Adapter::Ega | Adapter::Cga | Adapter::Hercules => {
                timings(Isa, [8, 16, 32], [8, 16, 32])
            }
            Adapter::Tandy | Adapter::Pcjr => return None,
        })
    }
}

/// How an access reaches the card's memory: through the VGA's memory
/// logic, a byte at a time, or into packed memory at its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Vga,
    /// The linear frame buffer and a Banshee's memory.
    Packed,
    /// A VESA mode's window at A0000h: packed memory at its width, as
    /// `Packed`, but uncached on a real PC, so Fast Writes
    /// (`Timings::fast_writes`) don't speed its writes up.
    Window,
}

/// Indexes into `VideoCost::fp`: a path's writes, then its reads, each a
/// byte's, a word's and a dword's.
pub const fn slot(path: Path, write: bool, size: usize) -> usize {
    let base = match (path, write) {
        (Path::Vga, true) => 0,
        (Path::Vga, false) => 3,
        (Path::Packed, true) => 6,
        (Path::Packed, false) => 9,
        (Path::Window, true) => 12,
        (Path::Window, false) => 15,
    };
    base + match size {
        1 => 0,
        2 => 1,
        _ => 2,
    }
}

/// The card's charges at the current speed. Translated code reads `fp`
/// (`cpu::layout::VIDEO_COST`).
#[derive(Debug, Default)]
#[repr(C)]
pub struct VideoCost {
    /// What an access costs, in instruction counts with 16 bits of
    /// fraction, at `slot`'s index: 0 for none.
    pub fp: [u64; 18],
    /// The card's timings, None for none.
    timings: Option<Timings>,
    /// The speed `fp` is for.
    cycles_per_ms: u32,
    /// Whether `fp` is for a linear frame buffer mapped write-combining:
    /// while a program of the built-in Windows runs (`TOADFORCE`).
    write_combined: bool,
    /// Whether `fp` is for one of the Super VGA's large VESA modes
    /// (`BANSHEE_AGP`).
    large: bool,
    /// What reads cost that isn't charged yet, as `fp`.
    pub(crate) reads: std::cell::Cell<u64>,
}

impl VideoCost {
    /// Work `fp` out for `cycles_per_ms` instructions a millisecond, with
    /// the linear frame buffer mapped write-combining or not, and for a
    /// large VESA mode or not.
    fn refresh(&mut self, cycles_per_ms: u32, write_combined: bool, large: bool) {
        self.cycles_per_ms = cycles_per_ms;
        self.write_combined = write_combined;
        self.large = large;
        let Some(card) = self.timings else {
            self.fp = [0; 18];
            return;
        };
        let t = if large { BANSHEE_AGP } else { card };
        let per_ps = |clocks: u64, per_clock: u64| {
            clocks * t.bus.clock_ps() * cycles_per_ms as u64 * 65536 / 1_000_000_000 / per_clock
        };
        for (write, clocks) in [(true, t.write), (false, t.read)] {
            // Fast Writes speed up only the linear frame buffer's writes,
            // in bursts that cost the same for each byte, whatever the
            // width of the writes that filled them.
            let bursts = write && t.fast_writes && write_combined;
            // The VGA's memory logic: a byte at a time.
            let byte = per_ps(clocks[0] as u64, 1);
            for (i, size) in [1, 2, 4].into_iter().enumerate() {
                self.fp[slot(Path::Vga, write, size)] = byte * size as u64;
                self.fp[slot(Path::Packed, write, size)] = if bursts {
                    per_ps(FAST_WRITE_CLOCKS * size as u64, FAST_WRITE_BYTES)
                } else {
                    per_ps(clocks[i] as u64, 1)
                };
                self.fp[slot(Path::Window, write, size)] = per_ps(clocks[i] as u64, 1);
            }
        }
    }

    /// The card's timings.
    pub fn timings(&self) -> Option<Timings> {
        self.timings
    }

    /// What reads cost that isn't charged yet, for a save state.
    pub(crate) fn pending_reads(&self) -> u64 {
        self.reads.get()
    }

    pub(crate) fn set_pending_reads(&self, fp: u64) {
        self.reads.set(fp);
    }
}

impl Bus {
    /// Charge the CPU's accesses to video memory with the time on the bus
    /// of `timings`' card from now on (None: none).
    pub fn set_video_timings(&mut self, timings: Option<Timings>) {
        self.video_cost.timings = timings;
        let (speed, write_combined) = (self.clock.cycles_per_ms(), self.win32.active());
        let large = self.in_large_vesa_mode();
        self.video_cost.refresh(speed, write_combined, large);
    }

    /// Charge the bus time of the card installed (`vga.adapter`) on the
    /// bus a machine with a `model` gives it.
    pub fn set_video_card(&mut self, model: CpuModel) {
        self.set_video_timings(Timings::of(*self.vga.adapter, model));
    }

    /// Whether the Super VGA is in one of the VESA modes that a GD54xx has
    /// none like: 1280x1024, 1600x1200 or one of the user's
    /// (`vbe::is_large`), which a DOS program sets, one that a Windows
    /// program started included. The built-in Windows' own modes have other
    /// numbers (`win32::screen`) and stay at the card's own time.
    #[inline]
    fn in_large_vesa_mode(&self) -> bool {
        let large = |m: crate::video::vbe::VbeMode| crate::video::vbe::is_large(m.number);
        self.vbe.mode.is_some_and(large) && *self.vga.adapter == Adapter::Svga
    }

    /// Work the charges out again where the speed changed, a program of
    /// the built-in Windows started or the last one ended, or a large
    /// VESA mode was set or left.
    #[inline]
    pub(crate) fn refresh_video_cost(&mut self) {
        let speed = self.clock.cycles_per_ms();
        let write_combined = self.win32.active();
        let large = self.in_large_vesa_mode();
        if self.video_cost.cycles_per_ms != speed
            || self.video_cost.write_combined != write_combined
            || self.video_cost.large != large
        {
            self.video_cost.refresh(speed, write_combined, large);
        }
    }

    /// Charge `count` accesses of `size` bytes on `path`, written.
    #[inline]
    pub(crate) fn charge_video_writes(&mut self, path: Path, size: usize, count: u64) {
        let fp = self.video_cost.fp[slot(path, true, size)] * count;
        self.charge_video(fp + self.video_cost.reads.take());
    }

    /// What the next write into the linear frame buffer is charged before
    /// its own time, and that of each write of `size` bytes, in
    /// instruction counts with 16 bits of fraction
    /// (`charge_video_writes`).
    #[cfg_attr(not(dynrec), allow(dead_code))]
    pub(crate) fn lfb_write_time(&self, size: usize) -> (u64, u64) {
        let pending = self.clock.video_frac as u64 + self.video_cost.reads.get();
        (pending, self.video_cost.fp[slot(Path::Packed, true, size)])
    }

    /// Note `count` reads of `size` bytes on `path`, charged with the next
    /// write, port access or batch (`charge_video_reads`).
    #[inline]
    pub(crate) fn charge_video_read(&self, path: Path, size: usize, count: u64) {
        let fp = self.video_cost.fp[slot(path, false, size)] * count;
        let reads = &self.video_cost.reads;
        reads.set(reads.get() + fp);
    }

    /// Charge what reads of video memory cost since the last charge.
    #[inline]
    pub(crate) fn charge_video_reads(&mut self) {
        let fp = self.video_cost.reads.take();
        if fp != 0 {
            self.charge_video(fp);
        }
    }

    /// How many elements of `size` bytes a string instruction can move
    /// or store through video memory before its charges pass the timer
    /// deadline, at most: each at the dearer path's write, and a read
    /// too with `read`, so the element that passes the deadline is the
    /// last of a run that long, as one at a time it would be the one the
    /// instruction stops after. At least 1; None where accesses aren't
    /// charged.
    pub(crate) fn video_elements_to_deadline(&self, size: usize, read: bool) -> Option<u32> {
        let fp = &self.video_cost.fp;
        let dearer = |write| {
            [Path::Vga, Path::Packed, Path::Window]
                .into_iter()
                .map(|path| fp[slot(path, write, size)])
                .max()
                .unwrap_or(0)
        };
        let each = dearer(true) + if read { dearer(false) } else { 0 };
        if each == 0 {
            return None;
        }
        let left = self.clock.due().saturating_sub(self.clock.icount).min(u64::MAX >> 17) << 16;
        let charged = self.clock.video_frac as u64 + self.video_cost.reads.get();
        let n = left.saturating_sub(charged).div_ceil(each);
        Some(n.clamp(1, u32::MAX as u64) as u32)
    }

    /// Let `fp` (instruction counts with 16 bits of fraction) pass
    /// without executing anything, with the fraction left of the last
    /// charge. The program's bursts of writes to video memory are counted
    /// in instructions (`autospeed::BURST_GAP`), so the time doesn't
    /// count between two writes either.
    #[inline]
    fn charge_video(&mut self, fp: u64) {
        let total = self.clock.video_frac as u64 + fp;
        let n = total >> 16;
        self.clock.video_frac = (total & 0xFFFF) as u32;
        self.clock.icount += n;
        self.clock.stalled += n;
        self.activity.bus_time(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gd5428_on_the_local_bus_copies_mode_13h_in_9_ms() {
        // #2879: 64,000 bytes in 16,000 dwords into mode 13h's memory
        // take 7.7 ms of bus time (and about 1 ms of instructions) on a
        // 486DX2-66 in 86Box.
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(52_800);
        bus.set_video_timings(Timings::of(Adapter::Svga, CpuModel::I486));
        let before = bus.clock.icount;
        bus.charge_video_writes(Path::Vga, 4, 16_000);
        let ms = (bus.clock.icount - before) as f64 / 52_800.0;
        assert!((ms - 7.68).abs() < 0.01, "{ms} ms");
        assert_eq!(bus.clock.stalled, bus.clock.icount - before);
    }

    #[test]
    fn fractions_add_up() {
        // 120 ns at 3000 cycles is 0.36 counts a byte.
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(3000);
        bus.set_video_timings(Timings::of(Adapter::Svga, CpuModel::I486));
        let before = bus.clock.icount;
        for _ in 0..1000 {
            bus.charge_video_writes(Path::Vga, 1, 1);
        }
        assert_eq!(bus.clock.icount - before, 359);
    }

    #[test]
    fn reads_wait_for_the_next_charge() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(100_000);
        bus.set_video_timings(Timings::of(Adapter::Et4000, CpuModel::I486));
        let before = bus.clock.icount;
        // 5 ISA clocks, 600 ns: 60 counts.
        bus.charge_video_read(Path::Packed, 1, 1);
        assert_eq!(bus.clock.icount, before);
        bus.charge_video_reads();
        assert_eq!(bus.clock.icount - before, 60);
    }

    #[test]
    fn a_dword_read_through_a_vesa_window_is_one_access() {
        // A Trio64 on the local bus reads a dword in 40 clocks (1200 ns),
        // and a byte in 25 (750 ns), as 86Box charges a packed mode.
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        let mode = crate::video::vbe::find_mode(0x101, false).unwrap();
        bus.vbe.set_mode(&mode, false, false);
        bus.video_mode = crate::video::VideoMode::Vesa;
        bus.set_cycles_per_ms(100_000);
        bus.set_video_timings(Timings::of(Adapter::S3, CpuModel::I486));
        bus.vbe.vram[..4].copy_from_slice(&[1, 2, 3, 4]);
        let before = bus.clock.icount;
        assert_eq!(bus.read_32(0xA0000), 0x0403_0201);
        bus.charge_video_reads();
        assert_eq!(bus.clock.icount - before, 120);
        assert_eq!(bus.read_8(0xA0003), 4);
        bus.charge_video_reads();
        assert_eq!(bus.clock.icount - before, 195);
    }

    #[test]
    fn speed_changes_change_the_charge() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_video_timings(Timings::of(Adapter::Vga, CpuModel::I386));
        bus.set_cycles_per_ms(10_000);
        let a = bus.video_cost.fp[slot(Path::Vga, true, 1)];
        bus.set_cycles_per_ms(20_000);
        // (Each rounded down on its own.)
        assert_eq!(bus.video_cost.fp[slot(Path::Vga, true, 1)], 2 * a + 1);
        // 960 ns at 10,000 cycles: 9.6 counts.
        assert_eq!(a, 9 * 65536 + 39321);
    }

    #[test]
    fn no_card_no_charge() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_video_timings(Timings::of(Adapter::Tandy, CpuModel::I386));
        let before = bus.clock.icount;
        bus.charge_video_writes(Path::Vga, 4, 1000);
        assert_eq!(bus.clock.icount, before);
    }

    #[test]
    fn the_toadforce_takes_write_combined_frame_buffer_writes_at_agp_4x_fast_writes() {
        // A 1600x1200 frame at 32 bits, 1,920,000 dwords, written to the
        // linear frame buffer in 32-byte bursts of three 66 MHz clocks,
        // 5.625 ns a dword: 10.8 ms, against the Voodoo3's 28.8 ms.
        let cycles = 100_000;
        let bus_with = |adapter, model, windows: bool| {
            let mut bus = Bus::new(std::path::PathBuf::from("."));
            bus.set_cycles_per_ms(cycles);
            if windows {
                bus.win32.processes.push(Default::default());
            }
            bus.set_video_timings(Timings::of(adapter, model));
            bus
        };
        let ms = |adapter, model, windows, path, size, count| {
            let mut bus = bus_with(adapter, model, windows);
            let before = bus.clock.icount;
            bus.charge_video_writes(path, size, count);
            (bus.clock.icount - before) as f64 / cycles as f64
        };
        use CpuModel::{PentiumII, PentiumIII, PentiumMmx, PentiumPro};
        let frame =
            |adapter, model, windows| ms(adapter, model, windows, Path::Packed, 4, 1_920_000);
        let packed = frame(Adapter::ToadForce, PentiumIII, true);
        assert!((packed - 10.8).abs() < 0.01, "{packed} ms");
        // Bytes and words fill the bursts as dwords do: the same frame
        // costs the same written in any width.
        for size in [1, 2] {
            let count = 1_920_000 * 4 / size as u64;
            let narrow = ms(
                Adapter::ToadForce,
                PentiumIII,
                true,
                Path::Packed,
                size,
                count,
            );
            assert!((narrow - 10.8).abs() < 0.01, "{size}: {narrow} ms");
        }
        let voodoo = frame(Adapter::Voodoo3, PentiumIII, true);
        assert!((voodoo - 28.8).abs() < 0.01, "{voodoo} ms");
        // With no program of the built-in Windows running (a DOS program,
        // or a Windows booted in the machine), or a processor before the
        // Pentium III, writes cost what they cost on the Voodoo3.
        assert_eq!(frame(Adapter::ToadForce, PentiumIII, false), voodoo);
        for model in [PentiumMmx, PentiumPro, PentiumII] {
            assert_eq!(frame(Adapter::ToadForce, model, true), voodoo, "{model:?}");
        }
        // The charge follows the programs: the first one's start makes
        // writes cheaper at the next refresh, and the last one's end puts
        // them back.
        let mut bus = bus_with(Adapter::ToadForce, PentiumIII, false);
        let charge = |bus: &mut Bus| {
            bus.refresh_video_cost();
            let before = bus.clock.icount;
            bus.charge_video_writes(Path::Packed, 4, 1_920_000);
            (bus.clock.icount - before) as f64 / cycles as f64
        };
        assert!((charge(&mut bus) - 28.8).abs() < 0.01);
        bus.win32.processes.push(Default::default());
        assert!((charge(&mut bus) - 10.8).abs() < 0.01);
        bus.win32.processes.clear();
        assert!((charge(&mut bus) - 28.8).abs() < 0.01);
        // The A0000 window, in the planar modes and a VESA mode's bank,
        // keeps the Voodoo3's charge, a write at a time, as do reads.
        for path in [Path::Vga, Path::Window] {
            for size in [1, 2, 4] {
                assert_eq!(
                    ms(Adapter::ToadForce, PentiumIII, true, path, size, 64_000),
                    ms(Adapter::Voodoo3, PentiumIII, true, path, size, 64_000)
                );
            }
        }
        let window = ms(
            Adapter::ToadForce,
            PentiumIII,
            true,
            Path::Window,
            4,
            16_384,
        );
        assert!((window - 0.245_76).abs() < 0.001, "{window} ms");
        // Reads cost what they cost on the Voodoo3, on every path.
        let toadforce = bus_with(Adapter::ToadForce, PentiumIII, true).video_cost.fp;
        let voodoo = bus_with(Adapter::Voodoo3, PentiumIII, true).video_cost.fp;
        for path in [Path::Vga, Path::Packed, Path::Window] {
            for size in [1, 2, 4] {
                let read = slot(path, false, size);
                assert_eq!(toadforce[read], voodoo[read], "{path:?} {size}");
            }
        }
    }

    /// The Super VGA's writes in a VESA mode larger than its real card
    /// had take a Voodoo3's time, and its own again in the others, the
    /// built-in Windows' included.
    #[test]
    fn a_large_vesa_mode_is_written_in_a_later_cards_time() {
        use crate::video::vbe::find_mode;
        let bus_with = |adapter| {
            let mut bus = Bus::new(std::path::PathBuf::from("."));
            bus.set_cycles_per_ms(100_000);
            bus.set_video_timings(Timings::of(adapter, CpuModel::Pentium));
            bus
        };
        let mut bus = bus_with(Adapter::Svga);
        let mut charge = |number: Option<u16>, windows: bool| {
            bus.vbe.mode = number.map(|n| find_mode(n, false).unwrap());
            bus.win32.processes.clear();
            if windows {
                bus.win32.processes.push(Default::default());
            }
            bus.refresh_video_cost();
            bus.video_cost.fp[slot(Path::Packed, true, 4)]
        };
        let own = charge(None, false);
        assert_eq!(charge(Some(0x118), false), own);
        let large = charge(Some(0x107), false);
        // 8 PCI clocks of 30 ns against one AGP clock of 15 ns.
        assert!(own.abs_diff(16 * large) <= 16, "{own} {large}");
        assert_eq!(charge(Some(0x11E), false), large);
        assert_eq!(charge(Some(0x118), false), own);
        // A DOS program that a Windows program started sets them too.
        assert_eq!(charge(Some(0x107), true), large);
        assert_eq!(charge(Some(0x118), true), own);
        assert!(!crate::video::vbe::is_large(0x1F0), "DirectDraw's own");
        let voodoo = bus_with(Adapter::Voodoo3);
        assert_eq!(voodoo.video_cost.fp[slot(Path::Packed, true, 4)], large);
    }

    /// The charge changes with the mode set itself, so what a program's
    /// writes cost doesn't depend on where the batch around it ends.
    #[test]
    fn a_mode_set_changes_the_charge_at_once() {
        use crate::cpu::Cpu;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(100_000);
        let timings = Timings::of(Adapter::Svga, CpuModel::Pentium);
        cpu.bus.set_video_timings(timings);
        let charge = |cpu: &Cpu| cpu.bus.video_cost.fp[slot(Path::Packed, true, 4)];
        let own = charge(&cpu);
        let mode = crate::video::vbe::find_mode(0x107, false).unwrap();
        crate::interrupts::vbe::enter_mode(&mut cpu.bus, &mode, true, false);
        assert!(charge(&cpu) < own);
        crate::interrupts::int10::set_mode(&mut cpu, 0x03);
        assert_eq!(charge(&cpu), own);
    }
}
