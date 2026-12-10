//! How long disk access takes, as DOSBox Staging's `hard_disk_speed` and
//! `floppy_disk_speed` settings have it, and the settings for the noises
//! the drives make (see `disknoise`).
//!
//! DOS and BIOS services do their disk work at once and charge the time it
//! would have taken (`DiskIo::charge`). When the service is done,
//! `exec::service_trap` holds its return back for that long in emulated
//! time (`begin_wait`), with interrupts on: the machine keeps running, the
//! program waits.

use crate::cpu::{Cpu, CpuFlags};
use crate::disk::DriveKind;
use crate::timer::PIT_HZ;

/// What DOSBox charges for the file calls that move no data.
pub const CREATE_BYTES: u32 = 2048;
pub const OPEN_BYTES: u32 = 1024;
pub const SEEK_BYTES: u32 = 512;

/// A drive's speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiskSpeed {
    /// No slowdown.
    #[default]
    Maximum,
    Fast,
    Medium,
    Slow,
}

impl DiskSpeed {
    pub const ALL: [DiskSpeed; 4] = [DiskSpeed::Maximum, DiskSpeed::Fast, DiskSpeed::Medium, DiskSpeed::Slow];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|speed| speed.name().eq_ignore_ascii_case(s.trim()))
    }

    pub fn name(self) -> &'static str {
        match self {
            DiskSpeed::Maximum => "maximum",
            DiskSpeed::Fast => "fast",
            DiskSpeed::Medium => "medium",
            DiskSpeed::Slow => "slow",
        }
    }

    /// Transfer rate in KB per second: a mid-1990s, early 1990s and 1980s
    /// hard disk; an extra-high, high and double density floppy. None for
    /// no slowdown.
    pub fn kb_per_second(self, class: DiskClass) -> Option<u64> {
        match (class, self) {
            (_, DiskSpeed::Maximum) => None,
            (DiskClass::HardDisk, DiskSpeed::Fast) => Some(15_000),
            (DiskClass::HardDisk, DiskSpeed::Medium) => Some(2_500),
            (DiskClass::HardDisk, DiskSpeed::Slow) => Some(600),
            (DiskClass::Floppy, DiskSpeed::Fast) => Some(120),
            (DiskClass::Floppy, DiskSpeed::Medium) => Some(60),
            (DiskClass::Floppy, DiskSpeed::Slow) => Some(30),
        }
    }

    /// The setting as the settings window shows it: "slow (~600 kB/s)".
    pub fn describe(self, class: DiskClass) -> String {
        match self.kb_per_second(class) {
            None => self.name().to_string(),
            Some(kb) if kb >= 1000 => format!("{} (~{} MB/s)", self.name(), kb as f64 / 1000.0),
            Some(kb) => format!("{} (~{} kB/s)", self.name(), kb),
        }
    }
}

/// Which disk noises a drive makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoiseMode {
    #[default]
    Off,
    /// The heads moving, not the disk spinning.
    SeekOnly,
    On,
}

impl NoiseMode {
    pub const ALL: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::SeekOnly, NoiseMode::On];

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "yes" => Some(NoiseMode::On),
            "seek-only" => Some(NoiseMode::SeekOnly),
            "off" | "false" | "no" => Some(NoiseMode::Off),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            NoiseMode::Off => "off",
            NoiseMode::SeekOnly => "seek-only",
            NoiseMode::On => "on",
        }
    }
}

/// The two kinds of drive that are slow and make noises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskClass {
    Floppy,
    HardDisk,
}

impl DiskClass {
    /// CD-ROMs and the drives held in memory take no time.
    pub fn of(kind: DriveKind) -> Option<Self> {
        match kind {
            DriveKind::Floppy => Some(DiskClass::Floppy),
            DriveKind::HardDisk => Some(DiskClass::HardDisk),
            DriveKind::CdRom | DriveKind::Virtual => None,
        }
    }
}

/// The disk speed and noise settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskSettings {
    pub hard_disk_speed: DiskSpeed,
    pub floppy_disk_speed: DiskSpeed,
    pub hard_disk_noise: NoiseMode,
    pub floppy_disk_noise: NoiseMode,
    /// How a CD drive reads the first track's pregap where its image
    /// doesn't keep it, unless the drive's `-pregap` says (`cd_pregap`).
    pub cd_pregap: CdPregap,
    /// How fast the CD-ROM drives read (`cd_speed`).
    pub cd_speed: CdSpeed,
}

/// How fast the CD-ROM drives read (`cd_speed`): at once, as they always
/// have, or as a drive of a rated speed from 1x to 72x does
/// (`cdrom::timing::Drive::rated`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CdSpeed {
    /// DOS's and Windows' reads take no time, and the emulated IDE drive
    /// is the 40x drive it always was (`timing::Drive::default`).
    #[default]
    Maximum,
    /// A drive of this speed, 1 to `timing::MAX_RATED`.
    Rated(u8),
}

impl CdSpeed {
    /// `max`, or a speed such as `2x` or `2`.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        if matches!(value.as_str(), "max" | "maximum") {
            return Some(CdSpeed::Maximum);
        }
        let n: u32 = value.strip_suffix('x').unwrap_or(&value).trim().parse().ok()?;
        (1..=crate::cdrom::timing::MAX_RATED).contains(&n).then_some(CdSpeed::Rated(n as u8))
    }

    /// The setting as the configuration writes it: `max` or `2x`.
    pub fn name(self) -> String {
        match self {
            CdSpeed::Maximum => "max".to_string(),
            CdSpeed::Rated(n) => format!("{n}x"),
        }
    }

    /// Every setting, as the settings window offers them: `max`, then 1x
    /// to 72x.
    pub fn all() -> impl Iterator<Item = Self> {
        let rated = (1..=crate::cdrom::timing::MAX_RATED).map(|n| CdSpeed::Rated(n as u8));
        std::iter::once(CdSpeed::Maximum).chain(rated)
    }

    /// The setting as the settings window shows it.
    pub fn describe(self) -> String {
        match self {
            CdSpeed::Maximum => "max (at once)".to_string(),
            CdSpeed::Rated(n) => format!("{n}x ({} KB/s)", 150 * n as u32),
        }
    }

    /// The drive the setting makes.
    pub fn drive(self) -> crate::cdrom::timing::Drive {
        match self {
            CdSpeed::Maximum => crate::cdrom::timing::Drive::default(),
            CdSpeed::Rated(n) => crate::cdrom::timing::Drive::rated(n as u32),
        }
    }
}

/// How a CD drive reads the sectors of the first track's pregap that its
/// image doesn't keep (`cd_pregap`, or a drive's `-pregap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CdPregap {
    /// As a pressed disc's sectors of zeros.
    #[default]
    Zeros,
    /// As sectors a drive can't read.
    Unreadable,
}

impl CdPregap {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "zeros" => Some(CdPregap::Zeros),
            "unreadable" => Some(CdPregap::Unreadable),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CdPregap::Zeros => "zeros",
            CdPregap::Unreadable => "unreadable",
        }
    }
}

impl DiskSettings {
    pub fn speed(&self, class: DiskClass) -> DiskSpeed {
        match class {
            DiskClass::Floppy => self.floppy_disk_speed,
            DiskClass::HardDisk => self.hard_disk_speed,
        }
    }
}

/// The time the disk work of the service running now takes.
#[derive(Debug, Default)]
pub struct DiskIo {
    pub settings: DiskSettings,
    pending_ns: u64,
    /// The part of it that a CD drive takes (`Bus::cd_read`), which the
    /// built-in Windows holds a thread for too, while it drops the rest
    /// (`exec::win32_trap`). It is taken when the service is done, before
    /// a state can be saved, so a state doesn't keep it.
    cd_pending_ns: u64,
}

impl DiskIo {
    /// Charge moving `bytes` on a `class` drive. Returns the time charged
    /// so far, in nanoseconds.
    pub fn charge(&mut self, class: DiskClass, bytes: u32) -> u64 {
        self.pending_ns += self.cost_ns(class, bytes);
        self.pending_ns
    }

    /// How long moving `bytes` on a `class` drive takes, in nanoseconds:
    /// what a device that takes its own time (an IDE hard disk) waits.
    pub fn cost_ns(&self, class: DiskClass, bytes: u32) -> u64 {
        self.settings.speed(class).kb_per_second(class).map_or(0, |kb| bytes as u64 * 1_000_000_000 / (kb * 1024))
    }

    /// Charge `ns` of a CD drive's time.
    pub fn charge_cd(&mut self, ns: u64) {
        self.cd_pending_ns += ns;
    }

    /// The CD drive's time charged so far, in nanoseconds.
    pub fn cd_pending(&self) -> u64 {
        self.cd_pending_ns
    }

    /// All the time charged, the CD drive's included.
    pub fn take_pending(&mut self) -> u64 {
        std::mem::take(&mut self.pending_ns) + std::mem::take(&mut self.cd_pending_ns)
    }

    /// The CD drive's time charged, which `clear` would drop.
    pub fn take_cd_pending(&mut self) -> u64 {
        std::mem::take(&mut self.cd_pending_ns)
    }

    pub fn clear(&mut self) {
        self.pending_ns = 0;
        self.cd_pending_ns = 0;
    }
}

/// Instead of returning from the HLE service `vector`, wait `ns` of emulated
/// time first with interrupts on, in the ROM's wait loop (`wait`). The
/// service's return frame stays on the stack under the deadline and the
/// vector, so a disk service that an interrupt handler calls meanwhile
/// waits on its own.
pub fn begin_wait(cpu: &mut Cpu, vector: u8, ns: u64) {
    let until = cpu.bus.clock.now_ticks() + ns * PIT_HZ / 1_000_000_000;
    cpu.push(vector as u16);
    for shift in [48, 32, 16, 0] {
        cpu.push((until >> shift) as u16);
    }
    cpu.set_cs(0xF000);
    cpu.set_ip(crate::bios::IO_WAIT);
    cpu.set_cpu_flag(CpuFlags::IF, true);
}

/// Make the code at CS:IP wait `ns` of emulated time before it runs, as a
/// program the shell loaded from a slow disk does.
pub fn wait_before(cpu: &mut Cpu, ns: u64) {
    let flags = cpu.get_cpu_flags().bits() as u16;
    cpu.push(flags);
    cpu.push(cpu.cs());
    cpu.push(cpu.ip());
    begin_wait(cpu, 0x21, ns);
}

/// The ROM wait loop (`FE 39 SERVICE_IO_WAIT`), entered with IP past it:
/// until the deadline on the stack, go round again after the interrupts
/// that come; then return from the service as it would have.
pub fn wait(cpu: &mut Cpu) {
    // The deadline's low word is on top.
    let words = [cpu.pop(), cpu.pop(), cpu.pop(), cpu.pop()];
    let until = words.iter().rev().fold(0u64, |acc, &w| acc << 16 | w as u64);
    if cpu.bus.clock.now_ticks() < until {
        for &w in words.iter().rev() {
            cpu.push(w);
        }
        cpu.set_ip(cpu.ip().wrapping_sub(3));
        // Time passes to the deadline or the next timer event, counted
        // apart from the halts a program asks for (`Clock::disk_wait`).
        let clock = &mut cpu.bus.clock;
        clock.deadline = clock.deadline.min(clock.icount_at(until));
        clock.disk_wait += clock.skip_to_deadline();
    } else {
        let vector = cpu.pop() as u8;
        crate::interrupts::return_from_hle(cpu, vector);
    }
}

// The delay a disk access still owes; how long they take is the
// configuration's.
crate::state_fields!(DiskIo { pending_ns } skip { settings, cd_pending_ns });


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_parse_and_rates() {
        assert_eq!(DiskSpeed::parse(" Slow "), Some(DiskSpeed::Slow));
        assert_eq!(DiskSpeed::parse("warp"), None);
        assert_eq!(NoiseMode::parse("seek-only"), Some(NoiseMode::SeekOnly));
        assert_eq!(NoiseMode::parse("true"), Some(NoiseMode::On));
        assert_eq!(DiskSpeed::Medium.kb_per_second(DiskClass::Floppy), Some(60));
        assert_eq!(DiskSpeed::Fast.describe(DiskClass::HardDisk), "fast (~15 MB/s)");
        assert_eq!(DiskSpeed::Slow.describe(DiskClass::Floppy), "slow (~30 kB/s)");
        assert_eq!(DiskSpeed::Medium.describe(DiskClass::HardDisk), "medium (~2.5 MB/s)");
    }

    #[test]
    fn time_adds_up_until_taken() {
        let mut io = DiskIo::default();
        assert_eq!(io.charge(DiskClass::Floppy, 512), 0);
        io.settings.floppy_disk_speed = DiskSpeed::Slow;
        // 30 KB/s: a 512-byte sector takes 1/60 s.
        assert_eq!(io.charge(DiskClass::Floppy, 512), 16_666_666);
        assert_eq!(io.charge(DiskClass::HardDisk, 1_000_000), 16_666_666);
        assert_eq!(io.charge(DiskClass::Floppy, 512), 33_333_332);
        assert_eq!(io.take_pending(), 33_333_332);
        assert_eq!(io.take_pending(), 0);
    }
}
