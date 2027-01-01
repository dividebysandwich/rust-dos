//! MSCDEX, the CD-ROM extensions (INT 2Fh AH=15h), and the CD-ROM device
//! driver behind them: the requests programs send through MSCDEX (AX=1510h)
//! or straight to the driver, whose header they find with AX=1501h.
//!
//! Drives mounted from CD images answer everything a CD drive does: raw
//! and cooked sector reads, the volume descriptors, the table of contents
//! and audio playback. Drives backed by a host directory have only files,
//! and answer the few requests that make sense without sectors.

use crate::bus::Bus;
use crate::cdrom::audio::PlayState;
use crate::cdrom::image::{CdImage, is_unreadable};
use crate::cdrom::{self, DATA_SECTOR, RAW_SECTOR};
use crate::cpu::{Cpu, CpuFlags};
use crate::disk::DriveKind;
use crate::savestate::{Reader, State, Writer};
use iced_x86::Register;
use std::rc::Rc;

/// MSCDEX version reported by AX=150Ch (2.23).
const MSCDEX_VERSION: u16 = 0x0217;

/// The CD-ROM driver in the BIOS segment F000: its device header, and the
/// strategy and interrupt entries, which are emulator services.
pub const DEVICE_HEADER: u16 = 0x1160;
pub const STRATEGY_ENTRY: u16 = 0x1180;
pub const INTERRUPT_ENTRY: u16 = 0x1184;

/// Device driver request status: done, busy (playing audio), and errors:
/// bit 15, done, and the error code in the low byte.
const DONE: u16 = 0x0100;
const BUSY: u16 = 0x0200;
const UNKNOWN_UNIT: u16 = 0x8101;
const DRIVE_NOT_READY: u16 = 0x8102;
const UNKNOWN_COMMAND: u16 = 0x8103;
const CRC_ERROR: u16 = 0x8104;
const SECTOR_NOT_FOUND: u16 = 0x8108;
const GENERAL_FAILURE: u16 = 0x810C;

/// Errors of the INT 2Fh calls, in AX with CF set: DOS's error codes.
/// NOT_READY and DATA_ERROR are the device's errors 2 and 4 plus 19.
const INVALID_FUNCTION: u16 = 1;
const INVALID_DRIVE: u16 = 15;
const NOT_READY: u16 = 21;
const DATA_ERROR: u16 = 23;
const FILE_NOT_FOUND: u16 = 2;

/// Device status (IOCTL input 06h): cooked and raw reads, data and audio,
/// audio channel control, HSG and Red Book addressing. Bit 1 is set while
/// the door is unlocked.
const DEVICE_STATUS: u32 = 0x0314;
const UNLOCKED: u32 = 0x0002;
/// Bit 10 of the device status: the drive is playing audio, as the
/// request header's busy bit says too.
const AUDIO_PLAYING: u32 = 0x0400;
/// The ADR field of a TOC entry and a Q subchannel that gives a position,
/// which IOCTL input 0Bh reports in the low nibble of its control byte
/// beside the control bits, on MS-DOS and on Windows 98 SE alike.
const ADR_POSITION: u8 = 1;
/// Volume size of a drive without an image, in 2048-byte sectors.
const FOLDER_SECTORS: u32 = 0xFFFF;

/// What MSCDEX remembers per drive.
#[derive(Default)]
pub struct MscdexState {
    /// The request header the CD driver's strategy entry was given.
    request: (u16, u16),
    /// A disc was mounted that programs haven't asked about yet.
    changed: [bool; 26],
    locked: [bool; 26],
    /// The sector each drive's head is on while it isn't playing: the
    /// last one sought or read, or 0 on a disc just put in. The position
    /// queries report where the subchannel there says the head is. A
    /// state keeps the heads in a section of their own (`save_heads`).
    head: [u32; 26],
    /// What each drive last read, for the time its next read takes with
    /// `cd_speed` (`Bus::cd_read`): DOS's, MSCDEX's and the built-in
    /// Windows' reads all go through it. A state keeps them in a section
    /// of their own, only when one has read (`save_timing`).
    pub(crate) timing: [crate::cdrom::timing::Head; 26],
    /// The sectors the built-in Windows keeps of each drive's files with
    /// `cd_speed=max`. A state keeps them in a section of their own, only
    /// when there are some.
    pub(crate) kept: [crate::cdrom::timing::Kept; 26],
    /// The Win16 tasks' threads held for the CD (`thread::hold_for_cd`),
    /// with when each hold ends, by the clock's microseconds: one that
    /// makes its interrupt-time calls goes on waiting after them. A state
    /// keeps them with the heads.
    pub(crate) cd_holds: Vec<(u32, u64)>,
}

impl MscdexState {
    /// A new disc is in `drive`: the next media check reports it, and the
    /// head is at the disc's start.
    pub fn disc_changed(&mut self, drive: u8) {
        if let Some(changed) = self.changed.get_mut(drive as usize) {
            *changed = true;
        }
        if let Some(head) = self.head.get_mut(drive as usize) {
            *head = 0;
        }
        if let Some(head) = self.timing.get_mut(drive as usize) {
            *head = Default::default();
        }
        if let Some(kept) = self.kept.get_mut(drive as usize) {
            *kept = Default::default();
        }
    }

    /// Whether a drive has read with `cd_speed`, which a state then
    /// keeps (`save_timing`).
    pub(crate) fn has_timing(&self) -> bool {
        self.timing.iter().any(|h| *h != Default::default()) || !self.cd_holds.is_empty()
    }

    /// Save what the drives last read with `cd_speed`, and the holds for
    /// it.
    pub(crate) fn save_timing(&self, w: &mut Writer) {
        for head in &self.timing {
            head.save(w);
        }
        self.cd_holds.save(w);
    }

    /// Load what `save_timing` saved, or with `None` (a state with none,
    /// or saved before they were kept) start every drive afresh.
    pub(crate) fn load_timing(&mut self, r: Option<&mut Reader>) -> crate::savestate::Result<()> {
        self.timing = Default::default();
        self.cd_holds.clear();
        if let Some(r) = r {
            for head in &mut self.timing {
                head.load(r)?;
            }
            self.cd_holds.load(r)?;
        }
        Ok(())
    }

    /// Save the sectors the built-in Windows keeps (`kept`).
    pub(crate) fn save_kept(&self, w: &mut Writer) {
        for kept in &self.kept {
            kept.save(w);
        }
    }

    /// Load what `save_kept` saved, or with `None` keep no sectors.
    pub(crate) fn load_kept(&mut self, r: Option<&mut Reader>) -> crate::savestate::Result<()> {
        self.kept = Default::default();
        if let Some(r) = r {
            for kept in &mut self.kept {
                kept.load(r)?;
            }
        }
        Ok(())
    }

    /// Save the drives' heads, which a state keeps in a section of their
    /// own so that states saved before they were kept still load.
    pub(crate) fn save_heads(&self, w: &mut Writer) {
        self.head.save(w);
    }

    /// Load the heads `save_heads` saved, or with `None` (a state saved
    /// before they were kept) put every head at sector 0.
    pub(crate) fn load_heads(&mut self, r: Option<&mut Reader>) -> crate::savestate::Result<()> {
        self.head = [0; 26];
        match r {
            Some(r) => self.head.load(r),
            None => Ok(()),
        }
    }
}

fn set_error(cpu: &mut Cpu, code: u16) {
    cpu.set_ax(code);
    cpu.set_cpu_flag(CpuFlags::CF, true);
}

fn clear_error(cpu: &mut Cpu) {
    cpu.set_cpu_flag(CpuFlags::CF, false);
}

/// The image in CD drive `drive` (0 = A:), or the INT 2Fh error for it.
fn drive_image(cpu: &Cpu, drive: u8) -> Result<Rc<CdImage>, u16> {
    if cpu.bus.disk.drive_kind(drive) != Some(DriveKind::CdRom) {
        return Err(INVALID_DRIVE);
    }
    cpu.bus.disk.cd_image(drive).ok_or(NOT_READY)
}

/// INT 2Fh AX=1100h, the network redirector's installation check, which
/// MSCDEX hooks for an installation check of its own. With a CD-ROM
/// drive mounted (MSCDEX loaded) it always answers AX=00FFh: AL=FFh
/// with AH cleared. A caller that pushed the word DADAh before the INT
/// also gets the word on its stack changed to ADADh, which is how
/// MSCDEX tells itself from a network redirector (a redirector answers
/// AL=FFh and leaves the word DADAh). Without a CD-ROM drive MSCDEX
/// isn't loaded and the call comes back unchanged. Probed on real
/// MSCDEX in 86Box (#1303): `fixtures/probe-mscdex-install/`.
pub fn redirector_check(cpu: &mut Cpu) {
    if cpu.bus.disk.drives_of_kind(DriveKind::CdRom).is_empty() {
        return;
    }
    // The caller's word is above the INT's frame: IP, CS and FLAGS.
    let word = cpu.get_physical_addr(cpu.ss(), cpu.sp().wrapping_add(6)) as u32;
    if cpu.bus.guest_read_16(word) == 0xDADA {
        cpu.bus.guest_write_16(word, 0xADAD);
    }
    cpu.set_ax(0x00FF);
    clear_error(cpu);
}

/// INT 2Fh AH=15h.
pub fn handle(cpu: &mut Cpu, function: u8) {
    let cd_drives = cpu.bus.disk.drives_of_kind(DriveKind::CdRom);
    // Without CD-ROM drives MSCDEX isn't loaded: leave everything untouched.
    // A program that looks for one says so in the log, as a game that
    // needs its CD ends then, often with no word of why.
    if cd_drives.is_empty() {
        if function == 0x00 {
            cpu.bus.log_limited("mscdex-no-drive", || {
                "[MSCDEX] A program looked for CD-ROM drives (INT 2Fh AX=1500h), and none is \
                 mounted"
                    .to_string()
            });
        }
        return;
    }
    // MSCDEX 2.25 has functions 00h to 10h. Above them it returns AX=1,
    // invalid function, with CF set (load-module offset 32E6h). For its
    // own functions its dispatcher clears the caller's CF first (3344h),
    // and those that fail set it again.
    if function > 0x10 {
        cpu.bus.log_string(&format!("[MSCDEX] Unhandled INT 2Fh AX={:04X}", cpu.ax()));
        return set_error(cpu, INVALID_FUNCTION);
    }
    clear_error(cpu);
    let es_bx = cpu.get_physical_addr(cpu.es(), cpu.bx());
    // The functions that take a drive (0 = A:) look it up from CL alone,
    // as MSCDEX 2.25 does: it takes the low byte of the caller's CX and
    // widens it with `sub ah,ah` before the lookup. Ultimate Domain sends
    // its requests with garbage in CH (#1796). Of these functions only
    // 150Fh reads CH, whose bit 0 is a copy flag rust-dos ignores (#1807).
    let drive = cpu.get_reg8(Register::CL);

    match function {
        // Installation check: BX = number of CD-ROM drives, CX = first
        // one (0=A), and AL=FFh, so AX=15FFh: real MSCDEX answers so
        // (`fixtures/probe-mscdex-install/`), whatever Ralf Brown's
        // list says (it gives AX=15FFh to Novell's NWCDEX only).
        // 4-4-2 Soccer tests AL=FFh after this call and ends with
        // "MSCDEX not installed" without it.
        0x00 => {
            cpu.bus.log_limited("mscdex-install-check", || {
                "[MSCDEX] Install check (INT 2Fh AX=1500h)".to_string()
            });
            cpu.set_bx(cd_drives.len() as u16);
            cpu.set_cx(cd_drives[0] as u16);
            cpu.set_reg8(Register::AL, 0xFF);
        }
        // Drive device list: a subunit number and the driver's header for
        // each drive.
        0x01 => {
            for (unit, _) in cd_drives.iter().enumerate() {
                cpu.bus.guest_write_8((es_bx + unit * 5) as u32, unit as u8);
                cpu.bus.guest_write_16((es_bx + unit * 5 + 1) as u32, DEVICE_HEADER);
                cpu.bus.guest_write_16((es_bx + unit * 5 + 3) as u32, 0xF000);
            }
        }
        // Copyright, abstract and bibliographic file names from the
        // Primary Volume Descriptor: 37 characters in ISO 9660, 32 in
        // High Sierra, which has no bibliographic file.
        0x02..=0x04 => match drive_image(cpu, drive) {
            Ok(image) => match cdrom::iso9660::file_identifiers(&image) {
                Ok(ids) => {
                    let id = &ids[function as usize - 2];
                    for (i, &b) in id.iter().enumerate() {
                        cpu.bus.guest_write_8((es_bx + i) as u32, b);
                    }
                    cpu.bus.guest_write_8((es_bx + id.len()) as u32, 0);
                }
                Err(_) => set_error(cpu, NOT_READY),
            },
            Err(code) => set_error(cpu, code),
        },
        // Read volume descriptor DX (0 = the first, at sector 16). AX is
        // its type: 1 primary, FFh terminator, 0 others. High Sierra has
        // the type at byte 8, after the descriptor's sector number.
        0x05 => match drive_image(cpu, drive) {
            Ok(image) => {
                let start = image.data_track().map_or(0, |t| t.start);
                let mut sector = [0u8; DATA_SECTOR];
                if image.read_data(start + 16 + cpu.dx() as u32, &mut sector).is_err() {
                    set_error(cpu, NOT_READY);
                    return;
                }
                for (i, &b) in sector.iter().enumerate() {
                    cpu.bus.guest_write_8((es_bx + i) as u32, b);
                }
                let kind = match cdrom::iso9660::Format::of(&sector) {
                    Some(format) => format.kind(&sector),
                    None => sector[0],
                };
                cpu.set_ax(match kind {
                    1 => 1,
                    0xFF => 0xFF,
                    _ => 0,
                });
            }
            Err(code) => set_error(cpu, code),
        },
        // Debugging on and off, and the reserved 0Ah: nothing to do.
        0x06 | 0x07 | 0x0A => {}
        // Absolute read: DX sectors from SI:DI into ES:BX.
        0x08 => match drive_image(cpu, drive) {
            Ok(image) => {
                let start = (cpu.si() as u32) << 16 | cpu.di() as u32;
                let mut sector = [0u8; DATA_SECTOR];
                for i in 0..cpu.dx() as u32 {
                    if let Err(e) = image.read_data(start.wrapping_add(i), &mut sector) {
                        // With `cd_speed`, the drive's time for the sectors
                        // it reached, the one it failed on included, which
                        // the call waits for.
                        charge_reached(cpu, drive, &image, start, i + 1);
                        set_error(
                            cpu,
                            if is_unreadable(&e) {
                                DATA_ERROR
                            } else {
                                NOT_READY
                            },
                        );
                        return;
                    }
                    let at = es_bx + i as usize * DATA_SECTOR;
                    for (j, &b) in sector.iter().enumerate() {
                        cpu.bus.guest_write_8((at + j) as u32, b);
                    }
                }
                if cpu.dx() > 0 {
                    cpu.bus.cd_read(drive, start as i32 as i64, cpu.dx() as u32);
                }
            }
            Err(code) => set_error(cpu, code),
        },
        // Absolute write: MSCDEX 2.25 has none. It fails every call with
        // AX=1, invalid function, and doesn't look at the drive (27EFh).
        0x09 => set_error(cpu, INVALID_FUNCTION),
        // CD-ROM drive check: CL = drive. BX=ADADh marks MSCDEX; AX is
        // nonzero when the drive is a CD-ROM.
        0x0B => {
            let is_cd = cd_drives.contains(&drive);
            cpu.set_ax(if is_cd { 0x5AD8 } else { 0 });
            cpu.set_bx(0xADAD);
        }
        // MSCDEX version: BX = major/minor
        0x0C => cpu.set_bx(MSCDEX_VERSION),
        // Get CD-ROM drive letters: one byte (0=A) per drive at ES:BX
        0x0D => {
            for (i, &drive) in cd_drives.iter().enumerate() {
                cpu.bus.guest_write_8((es_bx + i) as u32, drive);
            }
        }
        // Volume descriptor preference of drive CL: BX=0 gets it in DX,
        // BX=1 sets it from DX (2869h). rust-dos reads only the primary
        // descriptor, so a get answers DX=0100h. MSCDEX takes a set to
        // the primary descriptor (DH=1) or to the Shift-JIS supplementary
        // one (DX=0201h), which rust-dos doesn't keep (#1807), and fails
        // any other with AX=1 and DX=0.
        0x0E if !cd_drives.contains(&drive) => set_error(cpu, INVALID_DRIVE),
        0x0E => match cpu.bx() {
            0 => cpu.set_dx(0x0100),
            1 if cpu.dx() >> 8 == 1 || cpu.dx() == 0x0201 => {}
            1 => {
                cpu.set_dx(0);
                set_error(cpu, INVALID_FUNCTION);
            }
            _ => set_error(cpu, INVALID_FUNCTION),
        },
        // Directory entry of the path at ES:BX, copied to SI:DI. AX is
        // the disc's format: 0 High Sierra, 1 ISO 9660.
        0x0F => get_directory_entry(cpu, drive, es_bx),
        // Send device driver request: CL = drive, ES:BX -> request header.
        // MSCDEX puts the drive's subunit in the header and calls the
        // driver. For a drive that isn't a CD drive it fails the call and
        // leaves the header as it was.
        0x10 => match cd_drives.iter().position(|&d| d == drive) {
            Some(unit) => {
                cpu.bus.guest_write_8((es_bx + 1) as u32, unit as u8);
                device_request(cpu, Some(drive), es_bx);
            }
            None => set_error(cpu, INVALID_DRIVE),
        },
        // Above 10h: answered before the match.
        _ => {}
    }
}

fn get_directory_entry(cpu: &mut Cpu, drive: u8, path_addr: usize) {
    let image = match drive_image(cpu, drive) {
        Ok(image) => image,
        Err(code) => return set_error(cpu, code),
    };
    let mut path = String::new();
    for i in 0..128 {
        match cpu.bus.guest_read_8((path_addr + i) as u32) {
            0 => break,
            b => path.push(b as char),
        }
    }
    let path = match path.as_bytes() {
        [_, b':', ..] => &path[2..],
        _ => &path[..],
    };
    match cdrom::iso9660::find_record(&image, path) {
        Some((format, record)) => {
            let buffer = cpu.get_physical_addr(cpu.si(), cpu.di());
            for (i, &b) in record.iter().take(255).enumerate() {
                cpu.bus.guest_write_8((buffer + i) as u32, b);
            }
            // The disc's format: 0 High Sierra, 1 ISO 9660.
            cpu.set_ax((format == cdrom::iso9660::Format::Iso9660) as u16);
        }
        None => set_error(cpu, FILE_NOT_FOUND),
    }
}

/// The CD driver's strategy entry: remember the request at ES:BX.
pub fn strategy(cpu: &mut Cpu) {
    cpu.bus.mscdex.request = (cpu.es(), cpu.bx());
}

/// The CD driver's interrupt entry: carry out the remembered request for
/// the drive its subunit number names.
pub fn interrupt(cpu: &mut Cpu) {
    let (seg, off) = cpu.bus.mscdex.request;
    let req = cpu.get_physical_addr(seg, off);
    let unit = cpu.bus.guest_read_8((req + 1) as u32) as usize;
    let drive = cpu.bus.disk.drives_of_kind(DriveKind::CdRom).get(unit).copied();
    device_request(cpu, drive, req);
}

/// A sector address in the addressing mode of a request: 0 is HSG (the
/// sector number), 1 Red Book (minute, second, frame).
fn sector(mode: u8, address: u32) -> u32 {
    if mode == 1 { cdrom::redbook_to_lba(address) } else { address }
}

/// The real-mode far pointer at `at`, as a physical address.
fn far(cpu: &mut Cpu, at: usize) -> usize {
    let (segment, offset) = (cpu.bus.guest_read_16((at + 2) as u32), cpu.bus.guest_read_16(at as u32));
    cpu.get_physical_addr(segment, offset)
}

/// Carry out the device driver request at `req` for CD drive `drive`.
fn device_request(cpu: &mut Cpu, drive: Option<u8>, req: usize) {
    // Audio and its position must be up to date for what follows.
    cpu.bus.audio_catch_up();
    let status = match drive {
        None => UNKNOWN_UNIT,
        Some(drive) => match cpu.bus.disk.cd_image(drive) {
            Some(image) => image_request(cpu, drive, &image, req),
            None => folder_request(cpu, req),
        },
    };
    let busy = drive.is_some_and(|d| cpu.bus.cdaudio.is_busy(d));
    cpu.bus.guest_write_16((req + 3) as u32, status | if busy { BUSY } else { 0 });
}

/// A drive backed by a host directory: it opens and closes, and answers
/// the IOCTL queries that need no sectors.
fn folder_request(cpu: &mut Cpu, req: usize) -> u16 {
    match cpu.bus.guest_read_8((req + 2) as u32) {
        0x03 => {
            let buf = far(cpu, req + 0x0E);
            match cpu.bus.guest_read_8(buf as u32) {
                0x06 => {
                    cpu.bus.guest_write_32((buf + 1) as u32, DEVICE_STATUS | UNLOCKED);
                }
                0x07 => {
                    cpu.bus.guest_write_8((buf + 1) as u32, 0); // cooked mode
                    cpu.bus.guest_write_16((buf + 2) as u32, DATA_SECTOR as u16);
                }
                0x08 => {
                    cpu.bus.guest_write_32((buf + 1) as u32, FOLDER_SECTORS);
                }
                // Media not changed.
                0x09 => {
                    cpu.bus.guest_write_8((buf + 1) as u32, 1);
                }
                _ => return UNKNOWN_COMMAND,
            }
            DONE
        }
        // Input flush, device open, device close: nothing to do
        0x07 | 0x0D | 0x0E => DONE,
        _ => UNKNOWN_COMMAND,
    }
}

fn image_request(cpu: &mut Cpu, drive: u8, image: &Rc<CdImage>, req: usize) -> u16 {
    let command = cpu.bus.guest_read_8((req + 2) as u32);
    let mode = cpu.bus.guest_read_8((req + 0x0D) as u32);
    match command {
        0x03 => {
            let buf = far(cpu, req + 0x0E);
            ioctl_input(cpu, drive, image, buf)
        }
        0x0C => {
            let buf = far(cpu, req + 0x0E);
            ioctl_output(cpu, drive, buf)
        }
        // Input flush, device open, device close, output flush.
        0x07 | 0x0B | 0x0D | 0x0E => DONE,
        // Read Long: sectors cooked (2048 bytes) or raw (2352).
        0x80 => {
            let buffer = far(cpu, req + 0x0E);
            let count = cpu.bus.guest_read_16((req + 0x12) as u32) as u32;
            let start = sector(mode, cpu.bus.guest_read_32((req + 0x14) as u32));
            let raw = cpu.bus.guest_read_8((req + 0x18) as u32) != 0;
            // A play that has ended leaves the head where it ended, until
            // the head moves to the sectors read. One playing or paused
            // goes on, and the position queries report it.
            let player = &mut cpu.bus.cdaudio;
            if player.drive() == Some(drive) && player.state() == PlayState::Stopped {
                player.reset();
            }
            read_long(cpu, drive, image, buffer, start, count, raw)
        }
        // Read Long Prefetch: a hint.
        0x82 => DONE,
        // Seek: the drive stops playing, and the head goes to the sector,
        // if the disc has it (`move_head`).
        0x83 => {
            cpu.bus.cdaudio.stop_drive(drive);
            let to = sector(mode, cpu.bus.guest_read_32((req + 0x14) as u32));
            // With `cd_speed`, the seek's time, to a sector the disc has.
            if image.on_disc(to) {
                cpu.bus.cd_seek(drive, to as i32 as i64);
            }
            move_head(cpu, drive, image, to);
            DONE
        }
        // Play Audio: from a sector, for a number of sectors.
        0x84 => {
            let start = sector(mode, cpu.bus.guest_read_32((req + 0x0E) as u32));
            let count = cpu.bus.guest_read_32((req + 0x12) as u32);
            cpu.bus.log_string(&format!(
                "[MSCDEX] Play audio on {}: sector {} for {}",
                crate::disk::drive_letter(drive),
                start,
                count
            ));
            // Like DOSBox, a play starting in a data track does nothing (and isn't busy).
            if count == 0 || image.track_at(start).is_some_and(|t| !t.is_audio()) {
                cpu.bus.cdaudio.stop_drive(drive);
            } else {
                cpu.bus.cdaudio.play(drive, image.clone(), start, count);
            }
            DONE
        }
        // Stop Audio: pauses; a second stop forgets the position.
        0x85 => {
            if cpu.bus.cdaudio.drive() == Some(drive) {
                cpu.bus.cdaudio.stop();
            }
            DONE
        }
        // Resume Audio after a stop.
        0x88 => {
            if cpu.bus.cdaudio.drive() == Some(drive) && cpu.bus.cdaudio.resume() {
                DONE
            } else {
                GENERAL_FAILURE
            }
        }
        _ => UNKNOWN_COMMAND,
    }
}

/// Put the head of `drive` on sector `lba`, if it is on the disc: before
/// the lead-out. A drive's head doesn't go past it, and the position
/// queries' sector numbers then stay in range of their addresses.
fn move_head(cpu: &mut Cpu, drive: u8, image: &CdImage, lba: u32) {
    if lba < image.leadout() {
        cpu.bus.mscdex.head[drive as usize] = lba;
    }
}

/// With `cd_speed`, the drive's time for a read from sector `start` that
/// reached `reached` sectors and failed on the last: those of them that
/// the disc has. A drive finds no sector at or past the lead-out, so it
/// neither seeks there nor waits for one to come round.
fn charge_reached(cpu: &mut Cpu, drive: u8, image: &CdImage, start: u32, reached: u32) {
    let on_disc = |k: &u32| image.on_disc(start.wrapping_add(*k));
    let Some(first) = (0..reached).find(on_disc) else {
        return;
    };
    let sectors = (first..reached).take_while(on_disc).count() as u32;
    cpu.bus.cd_read(drive, start.wrapping_add(first) as i32 as i64, sectors);
}

/// Read `count` sectors from `start` into `buffer`. The head of `drive`
/// stays on the last sector it reached, as a drive's does: the last one
/// read, or the one it failed on. With `cd_speed`, the drive's time for
/// the sectors it reached, which the call waits for.
fn read_long(
    cpu: &mut Cpu,
    drive: u8,
    image: &CdImage,
    buffer: usize,
    start: u32,
    count: u32,
    raw: bool,
) -> u16 {
    let mut data = [0u8; RAW_SECTOR];
    let size = if raw { RAW_SECTOR } else { DATA_SECTOR };
    for i in 0..count {
        // A read from the first track's pregap, below sector 0, goes on
        // to sector 0 and up.
        let lba = start.wrapping_add(i);
        move_head(cpu, drive, image, lba);
        let read = if raw {
            image.read_raw(lba, &mut data)
        } else {
            image.read_data(lba, (&mut data[..DATA_SECTOR]).try_into().unwrap())
        };
        if let Err(e) = read {
            charge_reached(cpu, drive, image, start, i + 1);
            return if is_unreadable(&e) {
                CRC_ERROR
            } else {
                SECTOR_NOT_FOUND
            };
        }
        let at = buffer + i as usize * size;
        for (j, &b) in data[..size].iter().enumerate() {
            cpu.bus.guest_write_8((at + j) as u32, b);
        }
    }
    if count > 0 {
        cpu.bus.cd_read(drive, start as i32 as i64, count);
    }
    DONE
}

/// Minute, second and frame of a time in sectors, without the two-second
/// offset of disc addresses.
fn duration_msf(sectors: u32) -> [u8; 3] {
    let seconds = sectors / cdrom::FRAMES_PER_SECOND;
    [(seconds / 60) as u8, (seconds % 60) as u8, (sectors % cdrom::FRAMES_PER_SECOND) as u8]
}

/// IOCTL input: the control block at `buf` starts with its code.
fn ioctl_input(cpu: &mut Cpu, drive: u8, image: &CdImage, buf: usize) -> u16 {
    // The sector under the head: the one playing (or paused at, or where
    // a play ended), or else the last one sought or read. The position
    // queries report what its Q subchannel says, as a drive does.
    let player = &cpu.bus.cdaudio;
    let position = match player.drive() {
        Some(d) if d == drive => player.position(),
        _ => cpu.bus.mscdex.head[drive as usize],
    };
    let windows = cpu.bus.win32.active();
    let bus = &mut cpu.bus;
    match bus.guest_read_8(buf as u32) {
        // Address of the device header.
        0x00 => {
            bus.guest_write_16((buf + 1) as u32, DEVICE_HEADER);
            bus.guest_write_16((buf + 3) as u32, 0xF000);
        }
        // Location of the head, in the addressing mode asked for: the
        // absolute time of the Q subchannel there. Where that Q can't be
        // used (a bad CRC, as copy protections master on purpose), where
        // the disc's layout has the sector.
        0x01 => {
            let at = image.q_position(position).map_or(position, |q| q.absolute);
            let red_book = bus.guest_read_8((buf + 1) as u32) == 1;
            let address = if red_book { cdrom::redbook(at) } else { at };
            bus.guest_write_32((buf + 2) as u32, address);
        }
        // Audio channel info: input channel and volume per output.
        0x04 => {
            let channels = bus.cdaudio.channels;
            for (i, (input, volume)) in channels.into_iter().chain([(2, 0), (3, 0)]).enumerate() {
                bus.guest_write_8((buf + 1 + i * 2) as u32, input);
                bus.guest_write_8((buf + 2 + i * 2) as u32, volume);
            }
        }
        // Drive bytes: none.
        0x05 => {
            bus.guest_write_8((buf + 1) as u32, 0);
        }
        0x06 => {
            let unlocked = if bus.mscdex.locked[drive as usize] { 0 } else { UNLOCKED };
            let playing = if bus.cdaudio.is_busy(drive) { AUDIO_PLAYING } else { 0 };
            bus.guest_write_32((buf + 1) as u32, DEVICE_STATUS | unlocked | playing);
        }
        // Sector size in the read mode asked for.
        0x07 => {
            let size = if bus.guest_read_8((buf + 1) as u32) == 1 { RAW_SECTOR } else { DATA_SECTOR };
            bus.guest_write_16((buf + 2) as u32, size as u16);
        }
        // Volume size: the sectors up to the lead-out. Windows 98 SE
        // counts the lead-out's frames from 00:00:00, 150 more, and stops
        // at the lead-out it reports (`CdImage::windows_toc`).
        0x08 => {
            let (_, leadout) = track_list(image, windows);
            let size = if windows {
                leadout + cdrom::LBA_OFFSET
            } else {
                leadout
            };
            bus.guest_write_32((buf + 1) as u32, size);
        }
        // Media changed: once after a new disc, then not.
        0x09 => {
            let changed = std::mem::take(&mut bus.mscdex.changed[drive as usize]);
            bus.guest_write_8((buf + 1) as u32, if changed { 0xFF } else { 1 });
        }
        // Audio disk info: first and last track, lead-out address.
        0x0A => {
            let (tracks, leadout) = track_list(image, windows);
            bus.guest_write_8((buf + 1) as u32, tracks.first().map_or(1, |t| t.number));
            bus.guest_write_8((buf + 2) as u32, tracks.last().map_or(1, |t| t.number));
            bus.guest_write_32((buf + 3) as u32, cdrom::redbook(leadout));
        }
        // Audio track info: where a track starts, and its control bits in
        // the high nibble (40h for data) over the ADR in the low one.
        // Windows 98 SE fails a track it doesn't list with error 2, drive
        // not ready.
        0x0B => {
            let number = bus.guest_read_8((buf + 1) as u32);
            let (tracks, _) = track_list(image, windows);
            let Some(track) = tracks.iter().find(|t| t.number == number) else {
                return if windows {
                    DRIVE_NOT_READY
                } else {
                    SECTOR_NOT_FOUND
                };
            };
            bus.guest_write_32((buf + 2) as u32, cdrom::redbook(track.start));
            bus.guest_write_8((buf + 6) as u32, track.control << 4 | ADR_POSITION);
        }
        // Q channel: the track, index and times at the head, as the IDE
        // drive's READ SUB-CHANNEL reports them.
        0x0C => {
            let (control, number, index, relative, absolute) = match image.q_position(position) {
                Some(q) => (q.control, q.track, q.index, q.relative, q.absolute),
                None => (4, 0, 0, 0, position),
            };
            bus.guest_write_8((buf + 1) as u32, control << 4 | 1);
            bus.guest_write_8((buf + 2) as u32, number);
            bus.guest_write_8((buf + 3) as u32, index);
            for (i, b) in duration_msf(relative).into_iter().enumerate() {
                bus.guest_write_8((buf + 4 + i) as u32, b);
            }
            bus.guest_write_8((buf + 7) as u32, 0);
            let (m, s, f) = cdrom::lba_to_msf(absolute);
            for (i, b) in [m, s, f].into_iter().enumerate() {
                bus.guest_write_8((buf + 8 + i) as u32, b);
            }
        }
        // UPC/EAN code: the disc's catalog number, its 13 digits in BCD
        // (the last in the high nibble of the seventh byte), or zeros.
        0x0E => {
            bus.guest_write_8((buf + 1) as u32, 0x02);
            for i in 2..11 {
                bus.guest_write_8((buf + i) as u32, 0);
            }
            if let Some(mcn) = image.mcn() {
                let digits: Vec<u8> = mcn.bytes().map(|b| b - b'0').chain([0]).collect();
                for (i, pair) in digits.chunks(2).enumerate() {
                    bus.guest_write_8((buf + 2 + i) as u32, pair[0] << 4 | pair[1]);
                }
            }
        }
        // Audio status: paused, and the range of the last Play.
        0x0F => {
            let paused = bus.cdaudio.drive() == Some(drive) && bus.cdaudio.state() == PlayState::Paused;
            let (start, end) = bus.cdaudio.range();
            bus.guest_write_16((buf + 1) as u32, paused as u16);
            bus.guest_write_32((buf + 3) as u32, cdrom::redbook(start));
            bus.guest_write_32((buf + 7) as u32, cdrom::redbook(end));
        }
        _ => return UNKNOWN_COMMAND,
    }
    DONE
}

/// The tracks IOCTL input 0Ah, 0Bh and 08h report, and the lead-out:
/// the disc's own on MS-DOS, and those Windows lists
/// (`CdImage::windows_toc`) while the built-in Windows runs.
fn track_list(image: &CdImage, windows: bool) -> (&[cdrom::image::Track], u32) {
    if windows {
        image.windows_toc()
    } else {
        (image.tracks(), image.leadout())
    }
}

/// IOCTL output: the control block at `buf` starts with its code.
fn ioctl_output(cpu: &mut Cpu, drive: u8, buf: usize) -> u16 {
    let bus = &mut cpu.bus;
    match bus.guest_read_8(buf as u32) {
        // Eject, reset: the drive stops playing.
        0x00 | 0x02 => bus.cdaudio.stop_drive(drive),
        // Lock or unlock the door.
        0x01 => bus.mscdex.locked[drive as usize] = bus.guest_read_8((buf + 1) as u32) != 0,
        // Audio channel control: input channel and volume per output.
        0x03 => {
            for i in 0..2 {
                bus.cdaudio.channels[i] = (bus.guest_read_8((buf + 1 + i * 2) as u32), bus.guest_read_8((buf + 2 + i * 2) as u32));
            }
        }
        // Close the tray.
        0x05 => {}
        _ => return UNKNOWN_COMMAND,
    }
    DONE
}

/// Put the CD driver's device header in the ROM, filled in for the
/// mounted CD drives, and chain it after NUL (at `nul`) when there are any.
pub fn install_device(bus: &mut Bus, nul: usize) {
    let header = 0xF0000 + DEVICE_HEADER as usize;
    let cd_drives = bus.disk.drives_of_kind(DriveKind::CdRom);
    // In front of whatever NUL led to.
    let next = bus.read_32(nul);
    let mut rom = [0u8; 0x16];
    rom[0x00..0x04].copy_from_slice(&next.to_le_bytes());
    rom[0x04..0x06].copy_from_slice(&0xC800u16.to_le_bytes()); // character device, IOCTL, open/close
    rom[0x06..0x08].copy_from_slice(&STRATEGY_ENTRY.to_le_bytes());
    rom[0x08..0x0A].copy_from_slice(&INTERRUPT_ENTRY.to_le_bytes());
    rom[0x0A..0x12].copy_from_slice(b"MSCD001 ");
    rom[0x14] = cd_drives.first().map_or(0, |d| d + 1);
    rom[0x15] = cd_drives.len() as u8;
    bus.write_rom(header, &rom);
    for (entry, service) in [(STRATEGY_ENTRY, crate::bios::SERVICE_CD_STRATEGY), (INTERRUPT_ENTRY, crate::bios::SERVICE_CD_INTERRUPT)] {
        bus.write_rom(0xF0000 + entry as usize, &[0xFE, 0x39, service, 0xCB]);
    }
    if !cd_drives.is_empty() {
        bus.write_16(nul, DEVICE_HEADER);
        bus.write_16(nul + 2, 0xF000);
    }
}

// The heads are saved in sections of their own: `save_heads`,
// `save_timing`.
crate::state_fields!(MscdexState { request, changed, locked }
    skip { head, timing, kept, cd_holds });

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrom::timing::Head;

    #[test]
    fn a_state_keeps_what_the_drives_last_read_only_once_one_has() {
        let mut state = MscdexState::default();
        assert!(!state.has_timing());
        state.timing[3] = Head { start: 20, next: 50, since: 1.25 };
        assert!(state.has_timing());
        let mut w = Writer::new();
        state.save_timing(&mut w);
        let mut loaded = MscdexState::default();
        loaded.load_timing(Some(&mut Reader::new(&w.buf))).unwrap();
        assert_eq!(loaded.timing, state.timing);
        state.kept[3].add(20, 30);
        let mut w = Writer::new();
        state.save_kept(&mut w);
        loaded.load_kept(Some(&mut Reader::new(&w.buf))).unwrap();
        assert_eq!(loaded.kept, state.kept);
        loaded.load_kept(None).unwrap();
        assert!(loaded.kept[3].is_empty());
        // A state without them starts every drive afresh.
        loaded.load_timing(None).unwrap();
        assert!(!loaded.has_timing());
    }

    #[test]
    fn a_new_disc_starts_its_drive_afresh() {
        let mut state = MscdexState::default();
        state.timing[3] = Head { start: 20, next: 50, since: 1.25 };
        state.disc_changed(3);
        assert!(!state.has_timing());
    }
}
