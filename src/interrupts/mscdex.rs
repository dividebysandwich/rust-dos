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
use crate::cdrom::timing::{self, Geometry, Head};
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
    /// Where each drive's optics are and what its buffer holds, for the
    /// time its reads take (`cdrom::timing`), and the read the drive is
    /// busy with. A state keeps them in a section of their own
    /// (`save_timing`).
    optics: [Head; 26],
    busy: Option<Busy>,
}

/// A read the drive hasn't finished: the caller waits in MSCDEX until
/// `until` (PIT ticks), as it waits on a real drive, and then gets
/// `error` (0 for none) in AX and the carry, for an absolute read
/// (1508h). A request through the driver has its status in its header
/// already.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Busy {
    until: u64,
    error: u16,
}

crate::state_fields!(Busy { until, error });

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
        if let Some(optics) = self.optics.get_mut(drive as usize) {
            *optics = Head::default();
        }
    }

    /// Save the drives' optics and the read under way, in a section of
    /// their own so that states saved before they were kept still load.
    pub(crate) fn save_timing(&self, w: &mut Writer) {
        self.optics.save(w);
        self.busy.save(w);
    }

    /// Load what `save_timing` saved, or with `None` (a state saved before
    /// it was kept) start every drive's optics at the disc's start, with
    /// no read under way.
    pub(crate) fn load_timing(&mut self, r: Option<&mut Reader>) -> crate::savestate::Result<()> {
        self.optics = [Head::default(); 26];
        self.busy = None;
        match r {
            Some(r) => {
                self.optics.load(r)?;
                self.busy.load(r)
            }
            None => Ok(()),
        }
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
/// MSCDEX hooks for an installation check of its own: a caller that
/// pushed the word DADAh before the INT gets AL=FFh, and the word on its
/// stack changed to ADADh. MSCDEX tells itself from a network redirector
/// by that word: a redirector answers AL=FFh and leaves it DADAh.
///
/// A call without DADAh comes back unchanged, as every call does with no
/// CD-ROM drive (MSCDEX doesn't load then). MSCDEX is a redirector itself
/// and may answer that call with AL=FFh too, as DOSBox does: #1303 is to
/// settle it with a trace of the real one.
pub fn redirector_check(cpu: &mut Cpu) {
    if cpu.bus.disk.drives_of_kind(DriveKind::CdRom).is_empty() {
        return;
    }
    // The caller's word is above the INT's frame: IP, CS and FLAGS.
    let word = cpu.get_physical_addr(cpu.ss(), cpu.sp().wrapping_add(6)) as u32;
    if cpu.bus.guest_read_16(word) == 0xDADA {
        cpu.bus.guest_write_16(word, 0xADAD);
        cpu.set_reg8(Register::AL, 0xFF);
    }
}

/// INT 2Fh AH=15h.
pub fn handle(cpu: &mut Cpu, function: u8) {
    let cd_drives = cpu.bus.disk.drives_of_kind(DriveKind::CdRom);
    // Without CD-ROM drives MSCDEX isn't loaded: leave everything untouched.
    if cd_drives.is_empty() {
        return;
    }
    // A read the drive is still busy with: wait, and then return.
    if let Some(error) = waiting(cpu) {
        if function == 0x08 {
            match error {
                Some(0) => clear_error(cpu),
                Some(code) => set_error(cpu, code),
                None => {}
            }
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
        // Installation check: BX = number of CD-ROM drives, CX = first one (0=A)
        0x00 => {
            cpu.set_bx(cd_drives.len() as u16);
            cpu.set_cx(cd_drives[0] as u16);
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
        // The caller waits until the drive has read them
        // (`drive_busy`), and gets the error then.
        0x08 => match drive_image(cpu, drive) {
            Ok(image) => {
                let start = (cpu.si() as u32) << 16 | cpu.di() as u32;
                let count = cpu.dx() as u32;
                let mut sector = [0u8; DATA_SECTOR];
                let mut error = 0;
                let mut read = 0;
                for i in 0..count {
                    if let Err(e) = image.read_data(start.wrapping_add(i), &mut sector) {
                        error = if is_unreadable(&e) {
                            DATA_ERROR
                        } else {
                            NOT_READY
                        };
                        read = i + 1;
                        break;
                    }
                    let at = es_bx + i as usize * DATA_SECTOR;
                    for (j, &b) in sector.iter().enumerate() {
                        cpu.bus.guest_write_8((at + j) as u32, b);
                    }
                    read = i + 1;
                }
                drive_busy(cpu, drive, &image, start, read, DATA_SECTOR);
                match (waiting(cpu), &mut cpu.bus.mscdex.busy) {
                    (Some(None), Some(busy)) => busy.error = error,
                    _ if error != 0 => set_error(cpu, error),
                    _ => {}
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
    if waiting(cpu).is_some() {
        return;
    }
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

/// Read `count` sectors from `start` into `buffer`. The head of `drive`
/// stays on the last sector it reached, as a drive's does: the last one
/// read, or the one it failed on.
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
    let (status, read) = read_sectors(cpu, drive, image, buffer, start, count, size, &mut data);
    drive_busy(cpu, drive, image, start, read, size);
    // The caller waits for the drive in the driver (`waiting`): the
    // request's status is in its header by then.
    waiting(cpu);
    status
}

/// `read_long`'s reads: its status, and how many sectors the drive went
/// through, the one it failed on included.
#[allow(clippy::too_many_arguments)]
fn read_sectors(
    cpu: &mut Cpu,
    drive: u8,
    image: &CdImage,
    buffer: usize,
    start: u32,
    count: u32,
    size: usize,
    data: &mut [u8; RAW_SECTOR],
) -> (u16, u32) {
    let raw = size == RAW_SECTOR;
    for i in 0..count {
        // A read from the first track's pregap, below sector 0, goes on
        // to sector 0 and up.
        let lba = start.wrapping_add(i);
        move_head(cpu, drive, image, lba);
        let read = if raw {
            image.read_raw(lba, data)
        } else {
            image.read_data(lba, (&mut data[..DATA_SECTOR]).try_into().unwrap())
        };
        if let Err(e) = read {
            let status = if is_unreadable(&e) {
                CRC_ERROR
            } else {
                SECTOR_NOT_FOUND
            };
            return (status, i + 1);
        }
        let at = buffer + i as usize * size;
        for (j, &b) in data[..size].iter().enumerate() {
            cpu.bus.guest_write_8((at + j) as u32, b);
        }
    }
    (DONE, count)
}

/// The drive reads `count` sectors from `start` on `image` and sends
/// them, `size` bytes each, to the host: from now it is busy for as long
/// as a drive takes to reach the sectors, read them as the disc turns,
/// and send them (`cdrom::timing`, the model the IDE drive's reads
/// follow). A real MSCDEX returns once its driver has the data, so the
/// caller waits that long (`waiting`). Copy protections time such reads,
/// as Battle Isle: The Andosia War's does, and a read that takes no time
/// fails them.
fn drive_busy(cpu: &mut Cpu, drive: u8, image: &CdImage, start: u32, count: u32, size: usize) {
    let Some(optics) = cpu.bus.mscdex.optics.get_mut(drive as usize) else {
        return;
    };
    if count == 0 {
        return;
    }
    let now = cpu.bus.clock.now_ticks();
    let at = now as f64 / crate::timer::PIT_HZ as f64;
    let disc = Geometry::new(image.dpm());
    // A sector of the first track's pregap, below sector 0, is where it
    // is on the disc, near its start, as for the IDE drive.
    let lba = start as i32 as i64;
    let ms = optics.read(&disc, at, lba, count) + timing::transfer_ms(count as usize * size);
    cpu.bus.mscdex.busy = Some(Busy {
        until: now + crate::ide::ticks(ms),
        error: 0,
    });
}

/// A read under way (`drive_busy`): while the drive is busy the call
/// waits, with interrupts on, and runs again (`Cpu::hle_wait`), and this
/// gives `Some(None)`. Once it is done this ends the wait and gives
/// `Some(Some(error))`. With no read under way, `None`.
fn waiting(cpu: &mut Cpu) -> Option<Option<u16>> {
    let busy = cpu.bus.mscdex.busy?;
    let now = cpu.bus.clock.now_ticks();
    if now >= busy.until {
        cpu.bus.mscdex.busy = None;
        return Some(Some(busy.error));
    }
    cpu.hle_wait();
    let clock = &mut cpu.bus.clock;
    clock.deadline = clock.deadline.min(clock.icount_at(busy.until));
    Some(None)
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
        // Volume size: the sectors up to the lead-out.
        0x08 => {
            bus.guest_write_32((buf + 1) as u32, image.leadout());
        }
        // Media changed: once after a new disc, then not.
        0x09 => {
            let changed = std::mem::take(&mut bus.mscdex.changed[drive as usize]);
            bus.guest_write_8((buf + 1) as u32, if changed { 0xFF } else { 1 });
        }
        // Audio disk info: first and last track, lead-out address.
        0x0A => {
            let tracks = image.tracks();
            bus.guest_write_8((buf + 1) as u32, tracks.first().map_or(1, |t| t.number));
            bus.guest_write_8((buf + 2) as u32, tracks.last().map_or(1, |t| t.number));
            bus.guest_write_32((buf + 3) as u32, cdrom::redbook(image.leadout()));
        }
        // Audio track info: where a track starts and its control bits in
        // the high nibble (40h for data).
        0x0B => {
            let number = bus.guest_read_8((buf + 1) as u32);
            let Some(track) = image.tracks().iter().find(|t| t.number == number) else {
                return SECTOR_NOT_FOUND;
            };
            bus.guest_write_32((buf + 2) as u32, cdrom::redbook(track.start));
            bus.guest_write_8((buf + 6) as u32, track.control << 4);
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

// The heads are saved in a section of their own: `save_heads`.
crate::state_fields!(MscdexState { request, changed, locked } skip { head, optics, busy });
