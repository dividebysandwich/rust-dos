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

/// How fast the CD-ROM drives read (`cd_speed`): almost at once, or as a
/// drive of a rated speed from 1x to 72x does
/// (`cdrom::timing::Drive::rated`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CdSpeed {
    /// DOS's and Windows' reads from the disc take 1 ms each, whatever
    /// their length (`timing::Head::read_at_max`), and the emulated IDE
    /// drive is the 40x drive it always was (`timing::Drive::default`).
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
            CdSpeed::Maximum => "max (1 ms a read)".to_string(),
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
    /// By the program that reads them (`win32::cd_pregap`): as sectors a
    /// drive can't read for one whose disc is taken to hold data there,
    /// which the image lost, and as zeros for any other.
    #[default]
    Auto,
    /// As a pressed disc's sectors of zeros.
    Zeros,
    /// As sectors a drive can't read.
    Unreadable,
}

impl CdPregap {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(CdPregap::Auto),
            "zeros" => Some(CdPregap::Zeros),
            "unreadable" => Some(CdPregap::Unreadable),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CdPregap::Auto => "auto",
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
    /// The CD drives whose heads that time moved on, each with when its
    /// head was busy until before (`Head::since`): a time that nothing
    /// waits for gives them back (`Bus::drop_cd_time`).
    cd_heads: Vec<(u8, f64)>,
    /// While set, reads from a CD take no time: the built-in Windows reads
    /// a whole media file for its player, which charges what a player
    /// reads itself (`media::open_file`).
    pub cd_quiet: bool,
    /// Until when, by the clock's microseconds, a thread of the built-in
    /// Windows is held for the CD (`thread::hold_for_cd`): the time that
    /// passes with no thread to run is the drive's
    /// (`Clock::disk_wait`). Only `cycles=auto` and `max` use it, for the
    /// program's own waits, so a state doesn't keep it, and loading one
    /// sets it to 0.
    pub cd_held_until: u64,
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
    /// `drive`'s head was busy until `busy` (seconds of emulated time)
    /// before the charge (`Bus::drop_cd_time`).
    pub fn charge_cd(&mut self, drive: u8, busy: f64, ns: u64) {
        self.cd_pending_ns += ns;
        if !self.cd_heads.iter().any(|&(d, _)| d == drive) {
            self.cd_heads.push((drive, busy));
        }
    }

    /// The CD drive's time charged so far, in nanoseconds.
    pub fn cd_pending(&self) -> u64 {
        self.cd_pending_ns
    }

    /// All the time charged, the CD drive's included, for a wait.
    pub fn take_pending(&mut self) -> u64 {
        std::mem::take(&mut self.pending_ns) + self.take_cd_pending()
    }

    /// The CD drive's time charged, for a wait.
    pub fn take_cd_pending(&mut self) -> u64 {
        self.cd_heads.clear();
        std::mem::take(&mut self.cd_pending_ns)
    }

    /// The CD drive's time charged, which nothing waits for, and the
    /// drives it moved on with when each was busy until before.
    pub fn drop_cd_pending(&mut self) -> Vec<(u8, f64)> {
        self.cd_pending_ns = 0;
        std::mem::take(&mut self.cd_heads)
    }

    /// Drop the floppy's and the hard disk's time charged: what it set is
    /// how long their noise goes on. The CD drive's goes with
    /// `Bus::clear_disk_time`.
    pub fn clear(&mut self) {
        self.pending_ns = 0;
    }
}

/// With the vector in a wait's frame: a DOS call that InDOS counts until
/// the wait is over. A state of an older build has waits without it.
const IN_DOS: u16 = 0x0100;

/// Instead of returning from the HLE service `vector`, wait `ns` of emulated
/// time first with interrupts on, in the ROM's wait loop (`wait`). The
/// service's return frame stays on the stack under the deadline and the
/// vector, so a disk service that an interrupt handler calls meanwhile
/// waits on its own. While an INT 21h call waits, the handler finds DOS
/// busy (InDOS 1), as on MS-DOS (fixtures/probe-dos-int21-interrupts).
pub fn begin_wait(cpu: &mut Cpu, vector: u8, ns: u64) {
    let mut service = vector as u16;
    if vector == 0x21 && cpu.dos_mode() {
        crate::dos_data::count_in_dos(&mut cpu.bus, 1);
        service |= IN_DOS;
    }
    enter_wait(cpu, service, ns);
}

/// Enter the wait loop for `ns` of emulated time, with `service`, the
/// vector to return from and `IN_DOS`, under the deadline on the stack.
fn enter_wait(cpu: &mut Cpu, service: u16, ns: u64) {
    let until = cpu.bus.clock.now_ticks() + ns * PIT_HZ / 1_000_000_000;
    cpu.push(service);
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
    enter_wait(cpu, 0x21, ns);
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
        clock.due_by(clock.icount_at(until));
        clock.disk_wait += clock.skip_to_deadline();
    } else {
        let service = cpu.pop();
        if service & IN_DOS != 0 {
            crate::dos_data::count_in_dos(&mut cpu.bus, -1);
        }
        crate::interrupts::return_from_hle(cpu, service as u8);
    }
}

// The delay a disk access still owes; how long they take is the
// configuration's.
/// How much of the program file `file` its loader reads as it starts it,
/// from the file's start, which takes a drive's time (`cd_speed`,
/// `hard_disk_speed`): DOS's EXEC (`windows` false) or the built-in
/// Windows' loader of programs and DLLs (`windows` true). Data appended
/// after the image, such as a self-extracting archive's or the program a
/// bound DOS extender loads, the program reads itself, and that read
/// takes its own time.
///
/// - An MZ program without a Windows header: the load module, as long
///   as the header's page count says (e_cp, e_cblp).
/// - An NE or PE program for EXEC: its headers (`headers_len`), which
///   show it is a Windows program; the Windows loader then reads it.
/// - An NE program or DLL for Windows: the headers and tables, and the
///   segments. Windows 3.1 loads the PRELOAD segments with the module
///   and the others when they are first called, which the built-in
///   Windows loads with the module too (#3746).
/// - A PE program or DLL for Windows: the headers and the sections'
///   data. Windows pages them in as the program touches them, which the
///   built-in Windows loads with the module too (#3746).
/// - An LE or LX one (a DOS extender's, a VxD): the MZ load module,
///   which reads the rest itself.
/// - Anything else, a COM program or a batch file: all of it.
pub fn program_image_len(file: &[u8], windows: bool) -> usize {
    let u16_at =
        |at: usize| file.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |at: usize| {
        file.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    if !(file.starts_with(b"MZ") || file.starts_with(b"ZM")) {
        return file.len();
    }
    let load_module = match (u16_at(2), u16_at(4)) {
        (Some(last), Some(pages)) if pages > 0 => {
            pages * 512 - if last % 512 != 0 { 512 - last % 512 } else { 0 }
        }
        _ => file.len(),
    };
    let image = (|| {
        // A new header only where the relocations start at 40h or later.
        if u16_at(0x18)? < 0x40 {
            return None;
        }
        let new = u32_at(0x3C)?;
        let kind = file.get(new..new + 2)?;
        if !windows && (kind == b"PE" || kind == b"NE") {
            return Some(headers_len(file));
        }
        match kind {
            b"PE" => {
                let sections = u16_at(new + 6)?;
                let optional = u16_at(new + 20)?;
                let mut end = u32_at(new + 24 + 60)?;
                let table = new + 24 + optional;
                for i in 0..sections {
                    let entry = table + i * 40;
                    let (size, at) = (u32_at(entry + 16)?, u32_at(entry + 20)?);
                    if size > 0 {
                        end = end.max(at.saturating_add(size));
                    }
                }
                Some(end)
            }
            b"NE" => {
                let shift = match u16_at(new + 0x32)? {
                    0 => 9,
                    shift => shift.min(16),
                };
                let entries = new + u16_at(new + 4)? + u16_at(new + 6)?;
                let names = u32_at(new + 0x2C)? + u16_at(new + 0x20)?;
                let mut end = entries.max(names);
                let table = new + u16_at(new + 0x22)?;
                for i in 0..u16_at(new + 0x1C)? {
                    let entry = table + i * 8;
                    let (sector, len) = (u16_at(entry)?, u16_at(entry + 2)?);
                    if sector > 0 {
                        let len = if len == 0 { 0x10000 } else { len };
                        end = end.max((sector << shift) + len);
                    }
                }
                Some(end)
            }
            _ => None,
        }
    })();
    image.unwrap_or(load_module).min(file.len())
}

/// How much of `file` a loader reads to see what kind of program it is:
/// the MZ header, and the 64 bytes of the new header it points to.
pub fn headers_len(file: &[u8]) -> usize {
    let new_header = file
        .get(0x3C..0x40)
        .map_or(0, |at| u32::from_le_bytes([at[0], at[1], at[2], at[3]]) as usize);
    file.len().min(new_header.saturating_add(0x40).max(0x40))
}

crate::state_fields!(DiskIo { pending_ns } skip { settings, cd_pending_ns, cd_heads, cd_quiet, cd_held_until });


#[cfg(test)]
mod tests {
    use super::*;

    /// An MZ header of a file `pages` 512-byte pages long, the last
    /// holding `last` bytes, with a new header at `new` (0 for none).
    fn mz(len: usize, pages: u16, last: u16, new: u32) -> Vec<u8> {
        let mut file = vec![0u8; len];
        file[..2].copy_from_slice(b"MZ");
        file[2..4].copy_from_slice(&last.to_le_bytes());
        file[4..6].copy_from_slice(&pages.to_le_bytes());
        if new != 0 {
            file[0x18] = 0x40;
            file[0x3C..0x40].copy_from_slice(&new.to_le_bytes());
        }
        file
    }

    fn put16(file: &mut [u8], at: usize, v: u16) {
        file[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn put32(file: &mut [u8], at: usize, v: u32) {
        file[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    #[test]
    fn exec_reads_a_dos_program_s_load_module_only() {
        // 3 pages, 100 bytes in the last: 1124 bytes, with an overlay of
        // 30 KB after them.
        let file = mz(32 * 1024, 3, 100, 0);
        assert_eq!(program_image_len(&file, false), 1124);
        // A last page that is full (0) counts whole.
        assert_eq!(program_image_len(&mz(4096, 2, 0, 0), false), 1024);
        // A COM program or a batch file: all of it.
        assert_eq!(program_image_len(b"@echo off\r\n", false), 11);
    }

    #[test]
    fn windows_reads_a_pe_file_s_headers_and_sections() {
        // A PE header at 80h with two sections, the last ending at
        // 3000h, and 1 MB of a self-extractor's archive after it.
        let mut file = mz(0x103000, 1, 0x80, 0x80);
        file[0x80..0x82].copy_from_slice(b"PE");
        put16(&mut file, 0x80 + 6, 2);
        put16(&mut file, 0x80 + 20, 0xE0);
        put32(&mut file, 0x80 + 24 + 60, 0x400);
        let table = 0x80 + 24 + 0xE0;
        put32(&mut file, table + 16, 0x1000);
        put32(&mut file, table + 20, 0x400);
        put32(&mut file, table + 40 + 16, 0x1C00);
        put32(&mut file, table + 40 + 20, 0x1400);
        assert_eq!(program_image_len(&file, true), 0x3000);
        // EXEC looks at its headers before it hands it over.
        assert_eq!(program_image_len(&file, false), 0xC0);
    }

    #[test]
    fn windows_reads_an_ne_file_s_tables_and_segments() {
        // An NE header at 80h, its segments in 512-byte units: one at
        // sector 4 of 300h bytes, one at sector 8 of 64 KB (0).
        let mut file = mz(0x30000, 1, 0x80, 0x80);
        file[0x80..0x82].copy_from_slice(b"NE");
        put16(&mut file, 0x80 + 4, 0x100); // entry table
        put16(&mut file, 0x80 + 6, 0x20);
        put16(&mut file, 0x80 + 0x1C, 2); // segments
        put16(&mut file, 0x80 + 0x22, 0x40); // segment table
        put16(&mut file, 0x80 + 0x32, 9);
        put32(&mut file, 0x80 + 0x2C, 0x200); // non-resident names
        put16(&mut file, 0x80 + 0x20, 0x10);
        let table = 0x80 + 0x40;
        put16(&mut file, table, 4);
        put16(&mut file, table + 2, 0x300);
        put16(&mut file, table + 8, 8);
        put16(&mut file, table + 10, 0);
        assert_eq!(program_image_len(&file, true), 0x1000 + 0x10000);
    }

    #[test]
    fn a_file_passed_over_is_read_as_far_as_its_headers() {
        // An MZ header pointing to a new header at 0x80: up to its end.
        let mut file = vec![0u8; 4096];
        file[0x3C] = 0x80;
        assert_eq!(headers_len(&file), 0xC0);
        // No pointer: the MZ header alone, and never past the file's end.
        assert_eq!(headers_len(&[0u8; 0x20]), 0x20);
        assert_eq!(headers_len(&[0u8; 0x200][..0x3C]), 0x3C);
        file[0x3C..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(headers_len(&file), 4096);
    }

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
