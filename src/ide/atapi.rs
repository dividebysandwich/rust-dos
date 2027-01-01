//! An ATAPI CD-ROM drive on an IDE channel, the secondary's master by
//! default, for systems booted from a disk image: Windows 95's
//! protected-mode IDE driver (ESDI_506.PDR) and CDFS, or a DOS ATAPI
//! driver, find the CD image of the machine's CD-ROM drive there.
//!
//! A port of the ATAPI half of DOSBox-X's ide.cpp: the task file and its
//! status bits, the packet protocol with its data blocks and interrupts,
//! the timing of commands (0.25 ms to take a packet, 1 ms for most
//! commands), the disc's spin-up and a new disc's insertion, and the
//! packet commands Windows 95 uses. Beyond DOSBox-X: the ATAPI
//! signature after a soft reset, READ CAPACITY's last sector (not the
//! lead-out), sense data for unknown commands, the relative address of
//! READ SUB-CHANNEL, the subchannel of READ CD and READ SUB-CHANNEL from
//! the image where it keeps it, the sessions of READ TOC, and reads and
//! seeks that take as long as the head and the disc take to reach and
//! read their sectors (`cdrom::timing`), where DOSBox-X waits 3 ms for
//! any read and 1 ms for a seek.
//!
//! DOSBox-X's ide.cpp is under the GPL 2.0 or later: Copyright (C)
//! 2012-2022 Jonathan Campbell.

use super::{BSY, DRDY, DRQ, DSC, ERR, Env, ticks};
use crate::cdrom::audio::PlayState;
use crate::cdrom::cue::TrackMode;
use crate::cdrom::image::{CdImage, QPosition, Unreadable};
use crate::cdrom::timing::{Drive, Geometry, Head};
use crate::cdrom::{DATA_SECTOR, LBA_OFFSET, RAW_SECTOR, lba_to_msf};

/// The largest data block, as DOSBox-X's buffer.
const BUFFER: usize = 512 * 128;
/// Sectors a read transfers at most per data block.
const SECTORS_PER_BLOCK: u32 = 16;

/// Delays, in ms.
const PACKET_DELAY: f64 = 0.25;
const IDENTIFY_DELAY: f64 = 0.01;
const COMMAND_DELAY: f64 = 1.0;
const SPINUP_RETRY: f64 = 100.0;
const INSERTION: f64 = 4000.0;
const SPINUP: f64 = 1000.0;
const SPINDOWN: f64 = 10000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ready,
    Busy,
    DataRead,
    DataWrite,
    Packet,
    AtapiBusy,
}

crate::state_enum!(State { State::Ready, State::Busy, State::DataRead, State::DataWrite, State::Packet, State::AtapiBusy });

/// What a delay leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delayed {
    None,
    /// PACKET: ready for the command packet.
    Packet,
    /// IDENTIFY PACKET DEVICE's data.
    Identify,
    /// A packet command's work.
    Busy,
}

crate::state_enum!(Delayed { Delayed::None, Delayed::Packet, Delayed::Identify, Delayed::Busy });

/// Where the disc is: none, going in, still, spinning up, just ready,
/// ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loading {
    NoDisc,
    InsertCd,
    Idle,
    SpinningUp,
    Readied,
    Ready,
}

crate::state_enum!(Loading {
    Loading::NoDisc,
    Loading::InsertCd,
    Loading::Idle,
    Loading::SpinningUp,
    Loading::Readied,
    Loading::Ready,
});

/// The byte count limit `Atapi::run_packet` gives the PACKET command:
/// the largest even count, as hosts ask for.
const PACKET_BYTE_COUNT: u16 = 0xFFFE;

/// What a packet command `Atapi::run_packet` ran gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PacketOutcome {
    /// The data the drive sent.
    pub data: Vec<u8>,
    /// The drive's sense data, when the command ended with an error
    /// (CHECK CONDITION).
    pub sense: Option<[u8; 18]>,
}

/// The drive's identification in INQUIRY data, each padded with spaces
/// to its field: vendor (8 bytes), product (16) and revision (4). Windows
/// 98 names the drive's registry key after them (`win32::registry`).
pub const INQUIRY_VENDOR: &str = "RUST-DOS";
pub const INQUIRY_PRODUCT: &str = "CD-ROM";
pub const INQUIRY_REVISION: &str = "1.0";

/// The CD-ROM drive.
#[derive(Clone, Debug)]
pub struct Atapi {
    /// The DOS drive whose CD image the drive has.
    pub drive: u8,
    // The drive's task file.
    feature: u8,
    count: u8,
    lba: [u8; 3],
    drivehead: u8,
    command: u8,
    status: u8,
    state: State,
    allow_writing: bool,
    irq_signal: bool,
    // The packet and its data.
    cdb: [u8; 12],
    cdb_len: usize,
    max_bytes: u32,
    buf: Vec<u8>,
    buf_pos: usize,
    buf_len: usize,
    // A read in data blocks: the next sector, the sectors left, the
    // sectors of this block, and READ CD's sector size.
    lba_next: u32,
    remaining: u32,
    xfer: u32,
    sector_size: u32,
    sense: [u8; 18],
    loading: Loading,
    has_changed: bool,
    /// The delayed command, and when it is due (PIT ticks).
    delayed: Delayed,
    delayed_at: u64,
    /// The disc's next change of state (insertion done, spun up, spun
    /// down).
    loading_at: Option<u64>,
    /// Where the head is on the disc, for the time of the next read.
    head: Head,
    /// Messages for the log.
    pub log: Vec<String>,
}

crate::state_fields!(Atapi {
    drive,
    feature, count, lba, drivehead, command, status, state, allow_writing, irq_signal,
    cdb, cdb_len, max_bytes, buf, buf_pos, buf_len,
    lba_next, remaining, xfer, sector_size, sense, loading, has_changed,
    delayed, delayed_at, loading_at, head,
} skip { log });

impl Default for Atapi {
    /// A drive of drive A: with no disc, for a saved state to fill in.
    fn default() -> Self {
        Self::new(0, false)
    }
}

fn be16(b: &[u8]) -> u32 {
    (b[0] as u32) << 8 | b[1] as u32
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// Bytes of READ CD's sectors: by expected sector type (byte 1 bits
/// 4:2, less 1, type 0 as 1) and the fields byte 9 asks for, bits 7:3
/// (DOSBox-X's `ReadCDTransferSectorSizeTable`).
const READ_CD_SIZE: [[u16; 32]; 5] = [
    [
        0, 0, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 0, 0, 2352, 2352,
        2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352, 2352,
    ],
    [
        0, 0, 2048, 2336, 4, 0, 2052, 2340, 0, 0, 2048, 2336, 4, 0, 2052, 2340, 0, 0, 0, 0, 16, 0, 2064, 2352, 0, 0, 0,
        0, 16, 0, 2064, 2352,
    ],
    [
        0, 0, 2336, 2336, 4, 0, 2340, 2340, 0, 0, 2336, 2336, 4, 4, 12, 12, 0, 0, 0, 0, 16, 0, 2352, 2352, 0, 0, 0, 0,
        16, 0, 2352, 2352,
    ],
    [
        0, 0, 2048, 2328, 4, 0, 0, 0, 8, 0, 2056, 2336, 12, 0, 2060, 2340, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 24, 0,
        2072, 2352,
    ],
    [
        0, 0, 2328, 2328, 4, 0, 0, 0, 8, 0, 2336, 2336, 12, 0, 2340, 2340, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 24, 0,
        2352, 2352,
    ],
];

/// Bytes of subchannel READ CD returns after each sector for the
/// selection in byte 10 of its packet: none, raw P-W, formatted Q, or
/// R-W. None for the selections MMC reserves.
fn subchannel_bytes(selection: u8) -> Option<u32> {
    match selection & 7 {
        0 => Some(0),
        1 | 4 => Some(96),
        2 => Some(16),
        _ => None,
    }
}

/// Where in a raw sector of type `kind` (READ CD's 1 to 5) the fields
/// that byte 9 of READ CD's packet asks for lie, in the order a drive
/// returns them: sync (bit 7), header (bit 5), subheader (bit 6), user
/// data (bit 4) and EDC and ECC (bit 3). A field the sector type hasn't
/// is empty: a formless Mode 2 sector's user data runs to its end, and
/// so does a Form 2 one's, its EDC included, as `READ_CD_SIZE` counts
/// them. Audio has no fields, and any of them is the whole sector.
fn read_cd_fields(kind: u8, flags: u8) -> Vec<std::ops::Range<usize>> {
    if kind == 1 {
        return if flags & 0xF8 != 0 { std::iter::once(0..RAW_SECTOR).collect() } else { vec![] };
    }
    let (subheader, user, edc) = match kind {
        2 => (16..16, 16..2064, 2064..RAW_SECTOR),
        3 => (16..16, 16..RAW_SECTOR, RAW_SECTOR..RAW_SECTOR),
        4 => (16..24, 24..2072, 2072..RAW_SECTOR),
        _ => (16..24, 24..RAW_SECTOR, RAW_SECTOR..RAW_SECTOR),
    };
    [(0x80, 0..12), (0x20, 12..16), (0x40, subheader), (0x10, user), (0x08, edc)]
        .into_iter()
        .filter(|(bit, r)| flags & bit != 0 && !r.is_empty())
        .map(|(_, r)| r)
        .collect()
}

/// Frames from address 00:00:00 to the minute, second and frame in the
/// three bytes `b`, as READ CD MSF gives its addresses.
fn msf_frames(b: &[u8]) -> u32 {
    (b[0] as u32 * 60 + b[1] as u32) * 75 + b[2] as u32
}

/// The descriptors of READ TOC's full TOC (format 2) from session
/// `first_session` on (0 as 1), as the Q subchannel of each session's
/// lead-in has them: point A0 with the session's first track and the
/// disc's type, A1 with its last track, A2 with where its lead-out
/// starts, then a point for each track with where it starts. Their
/// addresses are minutes, seconds and frames in binary, whatever the
/// packet's MSF bit says. The lead-in's own time in each is 0, as drives
/// commonly report it.
fn full_toc(image: &CdImage, first_session: u8) -> Vec<[u8; 11]> {
    let tracks = image.tracks();
    let mut out = Vec::new();
    let last_session = tracks.last().map_or(1, |t| t.session);
    for session in first_session.max(1)..=last_session {
        let ours: Vec<_> = tracks.iter().filter(|t| t.session == session).collect();
        let (Some(first), Some(last)) = (ours.first(), ours.last()) else {
            continue;
        };
        let entry = |control: u8, point: u8, p: [u8; 3]| {
            [session, 0x10 | control, 0, point, 0, 0, 0, 0, p[0], p[1], p[2]]
        };
        let msf = |lba: u32| {
            let (m, s, f) = lba_to_msf(lba);
            [m, s, f]
        };
        // CD-ROM XA when the session has a Mode 2 track, else CD-DA or
        // CD-ROM.
        let xa = ours
            .iter()
            .any(|t| matches!(t.mode, TrackMode::Mode2_2336 | TrackMode::Mode2_2352));
        let disc_type = if xa { 0x20 } else { 0 };
        let leadout = if session == last_session {
            image.leadout()
        } else {
            last.end
        };
        out.push(entry(first.control, 0xA0, [first.number, disc_type, 0]));
        out.push(entry(last.control, 0xA1, [last.number, 0, 0]));
        out.push(entry(last.control, 0xA2, msf(leadout)));
        for t in &ours {
            out.push(entry(t.control, t.number, msf(t.start)));
        }
    }
    out
}

impl Atapi {
    /// The drive as a booted machine's BIOS leaves it, with the CD of
    /// `drive` in it (`has_disc`), standing still.
    pub fn new(drive: u8, has_disc: bool) -> Self {
        let mut ide = Self {
            drive,
            feature: 0,
            count: 0,
            lba: [0; 3],
            drivehead: 0,
            command: 0,
            status: DRDY | DSC,
            state: State::Ready,
            allow_writing: true,
            irq_signal: false,
            cdb: [0; 12],
            cdb_len: 0,
            max_bytes: 0,
            buf: vec![0; BUFFER],
            buf_pos: 0,
            buf_len: 0,
            lba_next: 0,
            remaining: 0,
            xfer: 0,
            sector_size: 0,
            sense: [0; 18],
            loading: if has_disc { Loading::Idle } else { Loading::NoDisc },
            has_changed: false,
            delayed: Delayed::None,
            delayed_at: 0,
            loading_at: None,
            head: Head::default(),
            log: Vec::new(),
        };
        ide.set_sense(0, 0, 0);
        ide
    }

    /// The drive's interrupt request, which the channel passes on while
    /// the drive is selected.
    pub fn irq_signal(&self) -> bool {
        self.irq_signal
    }

    pub fn status(&self) -> u8 {
        self.status
    }

    pub fn drivehead(&self) -> u8 {
        self.drivehead
    }

    /// When the drive next needs attention (PIT ticks).
    pub fn next_event(&self) -> Option<u64> {
        let delayed = (self.delayed != Delayed::None).then_some(self.delayed_at);
        [delayed, self.loading_at].into_iter().flatten().min()
    }

    /// Carry out what came due.
    pub fn service(&mut self, env: &mut Env) {
        if let Some(at) = self.loading_at
            && at <= env.now
        {
            self.loading_at = None;
            match self.loading {
                Loading::InsertCd => {
                    self.loading = Loading::SpinningUp;
                    self.loading_at = Some(env.now + ticks(SPINUP));
                }
                Loading::SpinningUp => {
                    self.loading = Loading::Readied;
                    self.loading_at = Some(self.spindown_at(env));
                }
                // A disc that plays audio is spinning: the drive stops it
                // `SPINDOWN` after the play ends.
                Loading::Readied | Loading::Ready if env.player.is_busy(self.drive) => {
                    self.loading_at = Some(self.spindown_at(env));
                }
                Loading::Readied | Loading::Ready => self.loading = Loading::Idle,
                _ => {}
            }
        }
        if self.delayed != Delayed::None && self.delayed_at <= env.now {
            let delayed = std::mem::replace(&mut self.delayed, Delayed::None);
            self.run_delayed(delayed, env);
        }
    }

    /// The disc changed (`has_disc`: a new one went in; otherwise it was
    /// taken out): the drive reports it as a real one does, not present
    /// while it goes in, then spinning up, then changed. Its buffer held
    /// the old disc's sectors: it starts empty, and the next read moves
    /// the head.
    pub fn media_changed(&mut self, has_disc: bool, now: u64) {
        self.has_changed = true;
        self.head = Head::default();
        if has_disc {
            self.loading = Loading::InsertCd;
            self.loading_at = Some(now + ticks(INSERTION));
        } else {
            self.loading = Loading::NoDisc;
            self.loading_at = None;
        }
    }

    /// When the spinning disc stops if no command comes (PIT ticks):
    /// `SPINDOWN` after now, or after the end of the audio the drive
    /// plays, which keeps the disc turning until then.
    fn spindown_at(&self, env: &Env) -> u64 {
        let playing = if env.player.is_busy(self.drive) {
            let (_, end) = env.player.range();
            end.saturating_sub(env.player.position()) as f64 * 1000.0 / 75.0
        } else {
            0.0
        };
        env.now + ticks(playing + SPINDOWN)
    }

    fn schedule(&mut self, delayed: Delayed, ms: f64, now: u64) {
        self.delayed = delayed;
        self.delayed_at = now + ticks(ms);
    }

    // --- The interrupt line ---

    fn raise_irq(&mut self) {
        self.irq_signal = true;
    }

    fn lower_irq(&mut self) {
        self.irq_signal = false;
    }

    // --- Registers ---

    /// A byte read from task file register `reg` (0-7) while the drive is
    /// selected.
    pub fn read_register(&mut self, reg: u16, env: &mut Env) -> u8 {
        let reg = if self.status & BSY != 0 { 7 } else { reg };
        match reg {
            0 => self.data_read(1, env) as u8,
            1 => self.feature,
            2 => self.count,
            3 => self.lba[0],
            4 => self.lba[1],
            5 => self.lba[2],
            6 => self.drivehead,
            _ => {
                // Reading the status clears the interrupt.
                if self.status & BSY == 0 {
                    self.lower_irq();
                }
                self.status
            }
        }
    }

    /// The data port read a word at a time.
    pub fn read_data(&mut self, env: &mut Env) -> u32 {
        if self.status & BSY != 0 {
            return self.read_register(7, env) as u32;
        }
        self.data_read(2, env)
    }

    /// A byte written to task file register `reg` (0-5, 7) while the drive
    /// is selected and not busy.
    pub fn write_register(&mut self, reg: u16, value: u8, env: &mut Env) {
        match reg {
            0 => self.data_write(value as u32, 1, env),
            1..=5 if self.allow_writing => match reg {
                1 => self.feature = value,
                2 => self.count = value,
                _ => self.lba[(reg - 3) as usize] = value,
            },
            7 => self.command(value, env),
            _ => {}
        }
    }

    /// The drive/head register written, selecting this drive.
    pub fn select(&mut self, value: u8) {
        if self.allow_writing {
            self.drivehead = value;
        }
    }

    /// The data port written a word at a time.
    pub fn write_data(&mut self, value: u32, env: &mut Env) {
        if self.status & BSY == 0 {
            self.data_write(value, 2, env);
        }
    }

    /// The soft reset (SRST) begins.
    pub fn reset_begin(&mut self) {
        self.status = 0xFF;
        self.allow_writing = true;
        self.state = State::Busy;
        self.delayed = Delayed::None;
    }

    /// The soft reset ends: diagnostics passed, and the signature of a
    /// packet device.
    pub fn reset_complete(&mut self) {
        self.allow_writing = true;
        self.state = State::Ready;
        self.feature = 0x01;
        self.signature();
        self.status = DRDY | DSC;
    }

    fn signature(&mut self) {
        self.count = 0x01;
        self.lba = [0x01, 0x14, 0xEB];
    }

    // --- Commands ---

    fn abort_error(&mut self) {
        self.state = State::Ready;
        self.allow_writing = true;
        self.command = 0;
        self.status = ERR | DRDY | DSC;
    }

    /// Whether command `cmd` may begin (`command_interruption_ok`).
    fn may_begin(&mut self, cmd: u8) -> bool {
        if cmd == self.command {
            return true;
        }
        if self.state != State::Ready && self.state != State::Busy && cmd == 0x08 {
            self.state = State::Ready;
            self.allow_writing = true;
            self.command = 0;
            self.status = ERR | DRDY | DSC;
            self.delayed = Delayed::None;
            return true;
        }
        if self.state != State::Ready {
            self.abort_error();
            self.delayed = Delayed::None;
            return false;
        }
        true
    }

    fn command(&mut self, cmd: u8, env: &mut Env) {
        if !self.may_begin(cmd) {
            return;
        }
        self.allow_writing = false;
        self.command = cmd;
        match cmd {
            // DEVICE RESET: no interrupt.
            0x08 => {
                self.status = 0;
                self.drivehead &= 0x10;
                self.feature = 0x01;
                self.signature();
                self.allow_writing = true;
            }
            // READ SECTOR and IDENTIFY DEVICE: aborted, with the signature
            // of a packet device, which is how Windows 95 tells one.
            0x20 | 0xEC => {
                self.state = State::Ready;
                self.command = 0;
                self.status = ERR | DRDY;
                self.drivehead &= 0x30;
                self.feature = 0x04;
                self.signature();
                self.raise_irq();
                self.allow_writing = true;
            }
            0xA0 => {
                if self.feature & 1 != 0 {
                    // No DMA.
                    self.abort_error();
                    self.count = 0x03;
                    self.feature = 0xF4;
                    self.raise_irq();
                } else {
                    self.state = State::Busy;
                    self.status = BSY;
                    self.max_bytes = match (self.lba[2] as u32) << 8 | self.lba[1] as u32 {
                        0 => 0x10000,
                        n => n,
                    };
                    self.schedule(Delayed::Packet, PACKET_DELAY, env.now);
                }
            }
            0xA1 => {
                self.state = State::Busy;
                self.status = BSY;
                self.schedule(Delayed::Identify, IDENTIFY_DELAY, env.now);
            }
            // SET FEATURES: transfer modes and power-on defaults.
            0xEF => {
                if matches!(self.feature, 0x66 | 0xCC | 0x03) {
                    self.status = DRDY | DSC;
                    self.state = State::Ready;
                } else {
                    self.abort_error();
                }
                self.allow_writing = true;
                self.raise_irq();
            }
            _ => {
                self.abort_error();
                self.allow_writing = true;
                self.count = 0x03;
                self.feature = 0xF4;
                self.raise_irq();
            }
        }
    }

    fn run_delayed(&mut self, delayed: Delayed, env: &mut Env) {
        match delayed {
            Delayed::Packet => {
                self.state = State::Packet;
                self.status = DRDY | DSC | DRQ;
                // Command/data 1, input/output 0: the packet, please. No
                // interrupt.
                self.count = 0x01;
                self.cdb_len = 0;
            }
            Delayed::Identify => {
                self.identify();
                self.prepare_read(512);
                self.state = State::DataRead;
                self.status = DRQ | DRDY | DSC;
                self.raise_irq();
            }
            Delayed::Busy => self.busy_time(env),
            Delayed::None => {}
        }
    }

    fn prepare_read(&mut self, len: usize) {
        self.buf_pos = 0;
        self.buf_len = len.min(BUFFER);
    }

    /// Data from the drive (`data_read`).
    fn data_read(&mut self, len: u8, env: &mut Env) -> u32 {
        if self.state != State::DataRead || self.status & DRQ == 0 || self.buf_pos >= self.buf_len {
            return 0xFFFF;
        }
        env.moved += len as u64;
        let mut value = 0u32;
        for i in 0..len.min(4) as usize {
            value |= (*self.buf.get(self.buf_pos + i).unwrap_or(&0) as u32) << (8 * i);
        }
        self.buf_pos += len as usize;
        if self.buf_pos >= self.buf_len {
            self.io_completion(env);
        }
        value
    }

    /// Data to the drive: the command packet, or MODE SELECT's page data.
    fn data_write(&mut self, value: u32, len: u8, env: &mut Env) {
        if self.state == State::Packet {
            for i in 0..len as usize {
                if self.cdb_len < 12 {
                    self.cdb[self.cdb_len] = (value >> (8 * i)) as u8;
                    self.cdb_len += 1;
                }
            }
            if self.cdb_len >= 12 {
                self.packet(env);
            }
            return;
        }
        if self.state != State::DataWrite || self.status & DRQ == 0 || self.buf_pos + len as usize > self.buf_len {
            return;
        }
        env.moved += len as u64;
        for i in 0..len as usize {
            self.buf[self.buf_pos + i] = (value >> (8 * i)) as u8;
        }
        self.buf_pos += len as usize;
        if self.buf_pos >= self.buf_len {
            self.io_completion(env);
        }
    }

    /// A data block went through.
    fn io_completion(&mut self, env: &mut Env) {
        self.status &= !DRQ;
        if self.command != 0xA0 {
            self.status = DRDY | DSC;
            self.state = State::Ready;
            self.allow_writing = true;
            self.count = 0x03;
            return;
        }
        if self.count != 0x03 && matches!(self.cdb[0], 0x28 | 0xA8 | 0xBE | 0xB9) {
            // A read goes on with the next block, as large as the last.
            let size = if matches!(self.cdb[0], 0xBE | 0xB9) {
                self.sector_size.max(1)
            } else {
                DATA_SECTOR as u32
            };
            let last = (self.lba[1] as u32 | (self.lba[2] as u32) << 8) / size;
            self.xfer = self.remaining.min(SECTORS_PER_BLOCK).min(BUFFER as u32 / size).min(last);
            self.remaining -= self.xfer;
            if self.xfer != 0 {
                self.count = 0x02;
                self.state = State::AtapiBusy;
                self.status = BSY;
                let ms = self.read_ms(env);
                self.schedule(Delayed::Busy, ms, env.now);
                return;
            }
        }
        self.count = 0x03;
        self.status = DRDY | DSC;
        self.state = State::Ready;
        self.allow_writing = true;
        // Drives interrupt again at the end of the transfer, and DOS
        // drivers wait for it.
        self.raise_irq();
    }

    fn set_sense(&mut self, key: u8, asc: u8, ascq: u8) {
        self.sense = [0; 18];
        self.sense[0] = 0x70;
        self.sense[2] = key & 0xF;
        self.sense[7] = 10;
        self.sense[12] = asc;
        self.sense[13] = ascq;
    }

    /// End a command with the error its sense data says.
    fn sense_error(&mut self) {
        let key = self.sense[2] & 0xF;
        self.count = 0x03;
        self.state = State::Ready;
        self.feature = key << 4 | if key != 0 { 0x04 } else { 0 };
        self.status = DRDY | if key != 0 { ERR } else { DSC };
        self.raise_irq();
        self.allow_writing = true;
    }

    /// Whether the disc can be used now: spinning it up if `trigger`,
    /// reporting a disc not there, one becoming ready (unless the command
    /// `wait`s for it) and one that changed (`common_spinup_response`).
    fn disc_ready(&mut self, trigger: bool, wait: bool, env: &Env) -> bool {
        match self.loading {
            Loading::Idle if trigger => {
                self.loading = Loading::SpinningUp;
                self.loading_at = Some(env.now + ticks(SPINUP));
            }
            Loading::Ready if trigger => self.loading_at = Some(self.spindown_at(env)),
            _ => {}
        }
        if env.cd(self.drive).is_none() {
            self.set_sense(0x02, 0x3A, 0);
            return false;
        }
        match self.loading {
            Loading::NoDisc | Loading::InsertCd => {
                self.set_sense(0x02, 0x3A, 0);
                false
            }
            Loading::SpinningUp if self.has_changed && !wait => {
                self.set_sense(0x02, 0x04, 0x01);
                false
            }
            Loading::Readied => {
                self.loading = Loading::Ready;
                if self.has_changed {
                    if trigger {
                        self.has_changed = false;
                    }
                    self.set_sense(0x02, 0x28, 0);
                    return false;
                }
                true
            }
            _ => true,
        }
    }

    /// The command packet arrived (`atapi_cmd_completion`).
    fn packet(&mut self, env: &mut Env) {
        let op = self.cdb[0];
        match op {
            0x00 => {
                if self.disc_ready(false, false, env) {
                    self.set_sense(0, 0, 0);
                }
                self.sense_error();
            }
            // Commands that need the disc, spun up.
            0x28 | 0xA8 | 0xBE | 0xB9 | 0x2B | 0x42 | 0x43 | 0x45 | 0x47 | 0x4B | 0x4E | 0xA5 => {
                if !self.disc_ready(true, true, env) {
                    self.sense_error();
                    return;
                }
                self.set_sense(0, 0, 0);
                // MMC: a READ CD MSF whose starting address is after its
                // ending one fails with ILLEGAL REQUEST, INVALID FIELD IN
                // CDB. An equal one is no error and reads nothing.
                if op == 0xB9 && msf_frames(&self.cdb[3..6]) > msf_frames(&self.cdb[6..9]) {
                    self.set_sense(0x05, 0x24, 0);
                    self.sense_error();
                    return;
                }
                let delay = match op {
                    0x28 | 0xA8 | 0xBE | 0xB9 => {
                        self.start_read(env);
                        self.read_ms(env)
                    }
                    0x2B => self.seek_ms(env),
                    _ => COMMAND_DELAY,
                };
                self.count = 0x02;
                self.state = State::AtapiBusy;
                self.status = BSY;
                self.schedule(Delayed::Busy, delay, env.now);
            }
            0x03 | 0x12 | 0x1B | 0x1E | 0x25 | 0x55 | 0x5A | 0xBD => {
                self.count = if op == 0x55 { 0x00 } else { 0x02 };
                self.state = State::AtapiBusy;
                self.status = BSY;
                self.schedule(Delayed::Busy, COMMAND_DELAY, env.now);
            }
            _ => {
                self.log.push(format!("[IDE] Unknown ATAPI command {:02X?}", self.cdb));
                self.set_sense(0x05, 0x20, 0);
                self.abort_error();
                self.count = 0x03;
                self.feature = 0xF4;
                self.raise_irq();
                self.allow_writing = true;
            }
        }
    }

    /// READ(10), READ(12), READ CD and READ CD MSF: the sectors, and the
    /// first data block's, as large as the byte count the host allows.
    fn start_read(&mut self, env: &mut Env) {
        let cdb = self.cdb;
        let limit = self.lba[1] as u32 | (self.lba[2] as u32) << 8;
        self.lba_next = be32(&cdb[2..6]);
        // READ CD MSF has READ CD's fields, but addresses its sectors
        // from a starting MSF up to, and without, an ending one (not
        // before it: `packet` refuses that). Its addresses count the
        // first track's two-second pregap, which READ CD's logical ones
        // start after: MSF 00:02:00 is sector 0.
        let msf_count = (cdb[0] == 0xB9).then(|| {
            let (start, end) = (msf_frames(&cdb[3..6]), msf_frames(&cdb[6..9]));
            self.lba_next = start.wrapping_sub(LBA_OFFSET);
            end.saturating_sub(start)
        });
        let (count, size) = match cdb[0] {
            0x28 => (be16(&cdb[7..9]), DATA_SECTOR as u32),
            0xA8 => (be32(&cdb[6..10]), DATA_SECTOR as u32),
            _ => {
                // An expected sector type of 0 is any: the sector's
                // own, which sets the bytes each of its fields has.
                let kind = match (cdb[1] >> 2) & 7 {
                    0 => env.cd(self.drive).and_then(|i| i.sector_type(self.lba_next)),
                    k => Some(k),
                };
                let kind = kind.unwrap_or(1) as usize;
                let mut size =
                    if kind <= 5 { READ_CD_SIZE[kind.max(1) - 1][(cdb[9] >> 3) as usize] as u32 } else { 0 };
                if size > 0 {
                    if cdb[9] & 4 != 0 {
                        size += 296;
                    } else if cdb[9] & 2 != 0 {
                        size += 294;
                    }
                }
                size += subchannel_bytes(cdb[10]).unwrap_or(0);
                self.sector_size = size;
                let count = (cdb[6] as u32) << 16 | (cdb[7] as u32) << 8 | cdb[8] as u32;
                (msf_count.unwrap_or(count), size)
            }
        };
        self.remaining = if size == 0 { 0 } else { count };
        self.xfer = self.remaining.min(SECTORS_PER_BLOCK).min(BUFFER as u32 / size.max(1)).min(limit / size.max(1));
        self.remaining -= self.xfer;
    }

    /// How long, in ms, the block of a read the drive is to read next
    /// (`xfer` sectors from `lba_next`) takes to reach and read, from now
    /// (`cdrom::timing`). The head moves to the block's end. A read of no
    /// sectors has none to reach and leaves the head where it is.
    fn read_ms(&mut self, env: &Env) -> f64 {
        if self.xfer == 0 {
            return COMMAND_DELAY;
        }
        // A sector before sector 0, in the first track's pregap, which
        // READ CD MSF's addresses before 00:02:00 reach, wraps round to
        // the top of `lba_next`'s range. Taken as signed, it is where it
        // is on the disc, near its start, and the head moves there.
        let (lba, count) = (self.lba_next as i32 as i64, self.xfer);
        self.head_ms(env, |head, drive, disc, at| head.read(drive, disc, at, lba, count))
    }

    /// The head's work ended by `now` (PIT ticks) at the latest: for a host
    /// that finishes a command in no emulated time, such as a WNASPI32
    /// request without an event (#636), the drive reads on from where it
    /// is then.
    pub fn head_done_by(&mut self, now: u64) {
        self.head.done_by(now as f64 / crate::timer::PIT_HZ as f64);
    }

    /// How long, in ms, SEEK takes to move the head to its sector.
    fn seek_ms(&mut self, env: &Env) -> f64 {
        // A sector of the first track's pregap is below 0, as in
        // `read_ms`.
        let lba = be32(&self.cdb[2..6]) as i32 as i64;
        self.head_ms(env, |head, drive, disc, at| head.seek(drive, disc, at, lba))
    }

    /// How long, in ms, the head's work `work` takes from now: it starts
    /// once the disc is up to speed, at the end of a spin-up the command
    /// came during.
    fn head_ms(
        &mut self,
        env: &Env,
        work: impl FnOnce(&mut Head, &Drive, &Geometry, f64) -> f64,
    ) -> f64 {
        let Some(image) = env.cd(self.drive) else {
            return COMMAND_DELAY;
        };
        let disc = Geometry::new(image.dpm());
        let start = match (self.loading, self.loading_at) {
            (Loading::SpinningUp, Some(at)) => at.max(env.now),
            _ => env.now,
        };
        let seconds = |ticks: u64| ticks as f64 / crate::timer::PIT_HZ as f64;
        let spin_up = (seconds(start) - seconds(env.now)) * 1000.0;
        spin_up + work(&mut self.head, &env.cd_speed.drive(), &disc, seconds(start))
    }

    /// A packet command's work, after its delay (`on_atapi_busy_time`).
    fn busy_time(&mut self, env: &mut Env) {
        let op = self.cdb[0];
        // Commands wait while the disc spins up.
        let immediate = matches!(op, 0x00 | 0x03 | 0x12);
        if self.loading == Loading::SpinningUp && !immediate {
            self.schedule(Delayed::Busy, SPINUP_RETRY, env.now);
            return;
        }
        if self.loading == Loading::Readied && !immediate && !self.disc_ready(true, false, env) {
            self.sense_error();
            return;
        }
        let mut data = true;
        match op {
            0x03 => {
                let len = 18.min(self.max_bytes as usize);
                self.buf[..18].copy_from_slice(&self.sense);
                self.prepare_read(len);
            }
            0x12 => {
                self.inquiry();
                self.prepare_read(36.min(self.max_bytes as usize));
            }
            0x25 => {
                // The last sector's address, and the sector size.
                let last = env.cd(self.drive).as_ref().map_or(0, |i| i.leadout().saturating_sub(1));
                self.buf[..4].copy_from_slice(&last.to_be_bytes());
                self.buf[4..8].copy_from_slice(&(DATA_SECTOR as u32).to_be_bytes());
                self.prepare_read(8.min(self.max_bytes as usize));
            }
            0x28 | 0xA8 | 0xBE | 0xB9 => {
                if !self.read_sectors(env) {
                    return;
                }
            }
            0x42 => self.read_subchannel(env),
            0x43 => {
                if !self.read_toc(env) {
                    return;
                }
            }
            0x5A => self.mode_sense(),
            0xBD => {
                self.buf[..8].fill(0);
                self.prepare_read(8.min(self.max_bytes as usize));
            }
            0x55 => {
                // The mode pages are taken and ignored (Windows 95 asks
                // to send FFFFh bytes; 512 will do).
                let len = (self.lba[1] as u32 | (self.lba[2] as u32) << 8).min(512);
                self.lba[1] = len as u8;
                self.lba[2] = (len >> 8) as u8;
                self.buf_pos = 0;
                self.buf_len = ((len + 1) & !1) as usize;
                self.feature = 0;
                self.state = State::DataWrite;
                self.status = DRDY | DRQ | DSC;
                self.raise_irq();
                self.allow_writing = true;
                return;
            }
            _ => {
                self.no_data_command(env);
                data = false;
            }
        }
        if data {
            self.feature = 0;
            self.state = State::DataRead;
            self.status = DRDY | DRQ | DSC;
            self.lba[1] = self.buf_len as u8;
            self.lba[2] = (self.buf_len >> 8) as u8;
            self.raise_irq();
            self.allow_writing = true;
        }
    }

    /// The commands without data: start/stop, lock, seek, play, pause.
    fn no_data_command(&mut self, env: &mut Env) {
        let cdb = self.cdb;
        let image = env.cd(self.drive);
        match cdb[0] {
            0x1B => {
                if cdb[4] & 3 == 2 {
                    self.log.push("[IDE] The CD-ROM drive is asked to eject; the disc stays in".to_string());
                }
            }
            // SEEK stops CD audio: Windows 95's CD Player stops playing
            // with it. The head is then at the sector sought (moved there
            // by `seek_ms` when the command came), which READ SUB-CHANNEL
            // reports as it does the last sector read.
            0x2B => {
                if env.player.state() == PlayState::Playing {
                    env.player.reset();
                }
                self.lba_next = be32(&cdb[2..6]).wrapping_add(1);
            }
            0x45 | 0xA5 | 0x47 => {
                let (start, end) = match cdb[0] {
                    0x45 => {
                        let start = be32(&cdb[2..6]);
                        (start, start.wrapping_add(be16(&cdb[7..9])))
                    }
                    0xA5 => {
                        let start = be32(&cdb[2..6]);
                        (start, start.wrapping_add(be32(&cdb[6..10])))
                    }
                    _ => {
                        let msf = |m: u8, s: u8, f: u8| {
                            if (m, s, f) == (0xFF, 0xFF, 0xFF) {
                                u32::MAX
                            } else {
                                ((m as u32 * 60 + s as u32) * 75 + f as u32).saturating_sub(LBA_OFFSET)
                            }
                        };
                        (msf(cdb[3], cdb[4], cdb[5]), msf(cdb[6], cdb[7], cdb[8]))
                    }
                };
                if start == u32::MAX {
                    env.player.resume();
                } else if let Some(image) = image
                    && end > start
                {
                    env.player.play(self.drive, image, start, end - start);
                }
            }
            0x4B => {
                if cdb[8] & 1 != 0 {
                    env.player.resume();
                } else if env.player.state() == PlayState::Playing {
                    env.player.stop();
                }
            }
            0x4E => env.player.reset(),
            _ => {}
        }
        // A play that starts or resumes keeps the disc turning to its end.
        if matches!(self.loading, Loading::Readied | Loading::Ready)
            && env.player.is_busy(self.drive)
        {
            self.loading_at = Some(self.spindown_at(env));
        }
        self.count = 0x03;
        self.feature = 0;
        self.buf_len = 0;
        self.state = State::DataRead;
        self.status = DRDY | DSC;
        self.lba[1] = 0;
        self.lba[2] = 0;
        self.raise_irq();
        self.allow_writing = true;
    }

    /// A data block of sectors. False if the command ended with an error.
    fn read_sectors(&mut self, env: &mut Env) -> bool {
        if self.xfer == 0 {
            // Reading nothing is allowed; MSCDEX tests the drive that way.
            self.feature = 0;
            self.count = 0x03;
            self.buf_len = 0;
            self.state = State::Ready;
            self.status = DRDY;
            self.lba[1] = 0;
            self.lba[2] = 0;
            self.raise_irq();
            self.allow_writing = true;
            return false;
        }
        // The bytes of each sector and of its subchannel: READ CD reads
        // the fields of each sector that byte 9 asks for, then C2 error
        // flags (bits 2:1), which are zeros as this drive finds no
        // errors, then subchannel or none.
        let read_cd = matches!(self.cdb[0], 0xBE | 0xB9);
        let c2 = match self.cdb[9] & 6 {
            _ if !read_cd => 0,
            0 => 0,
            f if f & 4 != 0 => 296,
            _ => 294,
        };
        let (main, sub) = match read_cd {
            true => match subchannel_bytes(self.cdb[10]) {
                Some(sub) => match self.sector_size.checked_sub(sub + c2) {
                    Some(main) => (Some(main as usize), sub as usize),
                    None => (None, 0),
                },
                None => (None, 0),
            },
            false => (Some(DATA_SECTOR), 0),
        };
        let c2 = c2 as usize;
        let size = main.map_or(0, |m| m + c2) + sub;
        let mut ok = main.is_some() && env.cd(self.drive).is_some();
        let mut unreadable = None;
        let mut wrong_type = false;
        let mut no_layout = false;
        if ok {
            let image = env.cd(self.drive).unwrap();
            let selection = self.cdb[10] & 7;
            let expected = (self.cdb[1] >> 2) & 7;
            let main = main.unwrap();
            for i in 0..self.xfer as usize {
                // A read from the first track's pregap, below sector 0,
                // goes on to sector 0 and up.
                let lba = self.lba_next.wrapping_add(i as u32);
                let at = i * size;
                // With an expected type of 0, each sector's fields are
                // those of its own type. One whose fields don't make
                // the size the first sector set ends the read, as when
                // it goes on from Form 1 sectors to Form 2 ones.
                let fields = match (read_cd, main) {
                    (false, _) => std::iter::once(16..16 + DATA_SECTOR).collect(),
                    (true, 0) => vec![],
                    (true, _) => {
                        let kind = match expected {
                            0 => image.sector_type(lba).unwrap_or(1),
                            k => k,
                        };
                        read_cd_fields(kind, self.cdb[9])
                    }
                };
                if fields.iter().map(|r| r.len()).sum::<usize>() != main {
                    // A sector after the first that a drive can't find
                    // (one the image keeps as zeros or without its sync)
                    // fails as one, whatever type the bytes kept for it
                    // would give, as the drive doesn't get to read its
                    // header. One whose EDC fails has a header to read.
                    if i > 0
                        && let Err(e) = image.read_raw(lba, &mut [0u8; RAW_SECTOR])
                        && let Some(kind) = crate::cdrom::image::unreadable_kind(&e)
                            .filter(|&k| k != Unreadable::EdcFails)
                    {
                        self.log.push(format!("[IDE] CD-ROM read error: {}", e));
                        unreadable = Some((lba, kind));
                        self.lba_next = lba.wrapping_add(1);
                        ok = false;
                        break;
                    }
                    // On the first sector, a combination of fields whose
                    // layout this drive doesn't make.
                    wrong_type = i > 0;
                    no_layout = i == 0;
                    ok = false;
                    break;
                }
                let user = (fields.len() == 1 && fields[0].len() == DATA_SECTOR)
                    .then(|| fields[0].start)
                    .filter(|&s| s == 16 || s == 24);
                let read = match (main, user) {
                    // The subchannel alone, of a sector the drive reaches.
                    (0, _) => image.check_reach(lba),
                    // Form 1 or Mode 1 user data alone: what an image
                    // of 2048-byte sectors holds.
                    (_, Some(_)) => {
                        let mut sector = [0u8; DATA_SECTOR];
                        let read = image.read_data(lba, &mut sector);
                        read.map(|()| self.buf[at..at + DATA_SECTOR].copy_from_slice(&sector))
                    }
                    _ => {
                        let mut sector = [0u8; RAW_SECTOR];
                        image.read_raw(lba, &mut sector).map(|()| {
                            let mut to = at;
                            for r in fields {
                                let len = r.len();
                                self.buf[to..to + len].copy_from_slice(&sector[r]);
                                to += len;
                            }
                        })
                    }
                };
                self.buf[at + main..at + main + c2].fill(0);
                let at = at + main + c2;
                let read = read.and_then(|()| match sub {
                    0 => Ok(()),
                    _ => {
                        let mut linear = [0u8; 96];
                        image.read_subchannel(lba, &mut linear)?;
                        let out = &mut self.buf[at..at + sub];
                        match selection {
                            // Formatted Q: its 12 bytes, then zeros.
                            2 => {
                                out.fill(0);
                                out[..12].copy_from_slice(&linear[12..24]);
                            }
                            // R-W without P and Q, in the raw order: MMC
                            // asks for de-interleaved, corrected packs
                            // (issue #594).
                            4 => {
                                let raw = crate::cdrom::interleave_subchannel(&linear);
                                out.iter_mut().zip(raw).for_each(|(o, r)| *o = r & 0x3F);
                            }
                            _ => out.copy_from_slice(&crate::cdrom::interleave_subchannel(&linear)),
                        }
                        Ok(())
                    }
                });
                if let Err(e) = read {
                    if let Some(kind) = crate::cdrom::image::unreadable_kind(&e) {
                        self.log.push(format!("[IDE] CD-ROM read error: {}", e));
                        unreadable = Some((lba, kind));
                    }
                    // The head stays at the sector that failed, for READ
                    // SUB-CHANNEL.
                    self.lba_next = lba.wrapping_add(1);
                    ok = false;
                    break;
                }
            }
        }
        if env.cd(self.drive).is_some_and(|image| image.first_guess()) {
            self.log.push(
                "[IDE] A program reads the first track's pregap, which the image doesn't keep: \
                 it reads as zeros (cd_pregap=auto). If the program then crashes or asks for \
                 its disc, try cd_pregap=unreadable"
                    .to_string(),
            );
        }
        if !ok {
            if env.cd(self.drive).is_none() {
                self.set_sense(0x02, 0x3A, 0);
            } else if wrong_type {
                // ILLEGAL REQUEST, ILLEGAL MODE FOR THIS TRACK: a read of
                // any type reached a sector of another type than its
                // first one's.
                self.set_sense(0x05, 0x64, 0);
            } else if main.is_none() || no_layout {
                // ILLEGAL REQUEST, INVALID FIELD IN CDB: a subchannel
                // selection MMC reserves, or fields of READ CD whose
                // layout this drive doesn't make. The disc isn't at fault,
                // as a medium error would say.
                self.set_sense(0x05, 0x24, 0);
            } else if let Some((_, Unreadable::OutOfReach)) = unreadable {
                // The first 50 sectors of the first track's pregap, which
                // an LG BU40N doesn't reach: READ CD MSF fails at once with
                // ILLEGAL REQUEST, INVALID FIELD IN CDB, and READ CD by
                // LBA with MEDIUM ERROR, NO SEEK COMPLETE
                // (`tests/devices/data/cd-drive-pregap.md`). READ(10) and
                // READ(12) address it by LBA too.
                match self.cdb[0] {
                    0xB9 => self.set_sense(0x05, 0x24, 0),
                    _ => self.set_sense(0x03, 0x02, 0),
                }
            } else if let Some((lba, _)) = unreadable {
                // MEDIUM ERROR, L-EC UNCORRECTABLE ERROR (11h/05h): what
                // a real drive (an LG BU40N) says of a pressed disc's
                // sector it can't read, to READ(10) and READ CD, and what
                // copy protections expect. READ CD MSF reads the same
                // sectors, so it fails the same way.
                self.set_sense(0x03, 0x11, 0x05);
                // The information field holds the sector that failed.
                self.sense[0] |= 0x80;
                self.sense[3..7].copy_from_slice(&lba.to_be_bytes());
            } else {
                // MEDIUM ERROR, UNRECOVERED READ ERROR: the image failed
                // to give a sector for another reason, such as a host
                // read error or a sector past its end (issue #2916).
                // No sector failed its error correction, so this claims
                // no L-EC error.
                self.set_sense(0x03, 0x11, 0);
            }
            self.buf_len = 0;
            self.remaining = 0;
            self.xfer = 0;
            self.lba[1] = 0;
            self.lba[2] = 0;
            self.sense_error();
            return false;
        }
        self.prepare_read((self.xfer as usize * size).min(self.max_bytes as usize));
        self.lba_next = self.lba_next.wrapping_add(self.xfer);
        self.count = 0x02;
        true
    }

    /// READ SUB-CHANNEL: the Q subchannel at the head, where CD audio
    /// plays or else at the last sector read, as the image keeps it or
    /// as the disc's layout makes it; or the media catalog number.
    fn read_subchannel(&mut self, env: &mut Env) {
        let cdb = self.cdb;
        let list = cdb[3];
        self.buf[..24].fill(0);
        if !matches!(list, 1 | 2) {
            self.prepare_read(8.min(self.max_bytes as usize));
            return;
        }
        let playing = env.player.drive() == Some(self.drive);
        let status = match env.player.state() {
            PlayState::Playing if playing => 0x11,
            PlayState::Paused if playing => 0x12,
            _ => 0x13,
        };
        let position = if playing {
            env.player.position()
        } else {
            self.lba_next.saturating_sub(1)
        };
        let image = env.cd(self.drive);
        let q = image.as_ref().and_then(|i| i.q_position(position));
        let mcn = image
            .as_ref()
            .and_then(|i| i.mcn().map(|m| m.as_bytes().to_vec()));
        let b = &mut self.buf;
        b[1] = status;
        let mut len = 4;
        if cdb[2] & 0x40 != 0 && list == 2 {
            b[4] = 0x02;
            if let Some(mcn) = mcn {
                b[8] = 0x80;
                b[9..22].copy_from_slice(&mcn);
            }
            len = 24;
        } else if cdb[2] & 0x40 != 0 {
            let q = q.unwrap_or(QPosition {
                control: 4,
                track: 0,
                index: 0,
                relative: 0,
                absolute: position,
            });
            b[4] = 0x01;
            b[5] = 0x10 | q.control;
            b[6] = q.track;
            b[7] = q.index;
            if cdb[1] & 2 != 0 {
                let (m, s, f) = lba_to_msf(q.absolute);
                b[8..12].copy_from_slice(&[0, m, s, f]);
                // The time into the track, or in a pregap left until it,
                // a duration.
                let relative = q.relative;
                let (m, s, f) = (relative / 75 / 60, relative / 75 % 60, relative % 75);
                b[12..16].copy_from_slice(&[0, m as u8, s as u8, f as u8]);
            } else {
                b[8..12].copy_from_slice(&q.absolute.to_be_bytes());
                // Negative in a pregap: the sector less the track's start,
                // -1 for the pregap's last sector, whose Q has 0.
                let relative = if q.index == 0 {
                    -(q.relative as i32) - 1
                } else {
                    q.relative as i32
                };
                b[12..16].copy_from_slice(&relative.to_be_bytes());
            }
            len = 16;
        }
        b[3] = (len - 4) as u8;
        self.prepare_read(len.min(self.max_bytes as usize));
    }

    /// READ TOC: the tracks (format 0), the first session (format 1) or the
    /// full TOC (format 2), no longer than the host allows (OAKCDROM.SYS
    /// rejects more). False when the command ends in an error.
    fn read_toc(&mut self, env: &mut Env) -> bool {
        let cdb = self.cdb;
        let allocation = be16(&cdb[7..9]) as usize;
        // Byte 2's format, or the top two bits of byte 9 when that is 0:
        // drives built to SFF-8020 take it from there, and MMC keeps it.
        let format = match cdb[2] & 0xF {
            0 => cdb[9] >> 6,
            format => format,
        };
        let first_track = cdb[6];
        let msf = cdb[1] & 2 != 0;
        self.buf[..8].fill(0);
        let Some(image) = env.cd(self.drive) else {
            self.prepare_read(8.min(self.max_bytes as usize));
            return true;
        };
        let tracks = image.tracks();
        let address = |lba: u32| -> [u8; 4] {
            if msf {
                let (m, s, f) = lba_to_msf(lba);
                [0, m, s, f]
            } else {
                lba.to_be_bytes()
            }
        };
        let mut out = vec![0u8, 0];
        match format {
            0 => {
                out.push(tracks.first().map_or(1, |t| t.number));
                out.push(tracks.last().map_or(1, |t| t.number));
                for t in tracks.iter().filter(|t| t.number >= first_track) {
                    if out.len() + 8 > allocation {
                        break;
                    }
                    out.extend([0, 0x10 | t.control, t.number, 0]);
                    out.extend(address(t.start));
                }
                if out.len() + 8 <= allocation {
                    // The lead-out has the last track's control bits, as
                    // a drive reports them.
                    let control = tracks.last().map_or(4, |t| t.control);
                    out.extend([0, 0x10 | control, 0xAA, 0]);
                    out.extend(address(image.leadout()));
                }
            }
            // The first track of the last session.
            1 => {
                let last = tracks.last().map_or(1, |t| t.session);
                out.extend([1, last]);
                let t = tracks.iter().find(|t| t.session == last);
                out.extend([0, t.map_or(0x14, |t| 0x10 | t.control), t.map_or(1, |t| t.number), 0]);
                out.extend(address(t.map_or(0, |t| t.start)));
            }
            // Every descriptor from the session byte 6 names. The length
            // in the header counts them all, as MMC has it, when the
            // allocation length cuts the reply short: a host may read the
            // header alone first to learn how much to ask for.
            2 => {
                let last = tracks.last().map_or(1, |t| t.session);
                if first_track > last {
                    // ILLEGAL REQUEST, INVALID FIELD IN CDB: a session
                    // the disc doesn't have.
                    self.set_sense(0x05, 0x24, 0);
                    self.buf_len = 0;
                    self.lba[1] = 0;
                    self.lba[2] = 0;
                    self.sense_error();
                    return false;
                }
                out.extend([tracks.first().map_or(1, |t| t.session), last]);
                out.extend(full_toc(&image, first_track).concat());
            }
            _ => {
                self.log.push(format!("[IDE] READ TOC format {} isn't supported", format));
                self.prepare_read(8.min(self.max_bytes as usize));
                return true;
            }
        }
        let len = out.len() - 2;
        out[0] = (len >> 8) as u8;
        out[1] = len as u8;
        self.buf[..out.len()].copy_from_slice(&out);
        self.prepare_read(out.len().min(self.max_bytes as usize).min(allocation));
        true
    }

    /// MODE SENSE(10): the error recovery, audio control and capabilities
    /// pages.
    fn mode_sense(&mut self) {
        let page = self.cdb[2] & 0x3F;
        let mut out = vec![0u8; 8];
        out.extend([page, 0]);
        match page {
            0x01 => out.extend([0x00, 3, 0, 0, 0, 0, 0, 0, 0, 0]),
            0x0E => out.extend([0x04, 0, 0, 0, 0, 75, 0x01, 0xFF, 0x02, 0xFF, 0, 0, 0, 0]),
            0x2A => {
                out.extend([0x07, 0x00, 0x71, 0xFF, 0x2F, 0x03]);
                for v in [176u16 * 8, 256, 6 * 256, 176 * 8] {
                    out.extend(v.to_be_bytes());
                }
                out.extend([0, 0, 0, 0, 0, 0]);
            }
            _ => out.extend([0; 6]),
        }
        let len = out.len() - 2;
        out[0] = (len >> 8) as u8;
        out[1] = len as u8;
        out[9] = (out.len() - 10) as u8;
        self.buf[..out.len()].copy_from_slice(&out);
        self.prepare_read(out.len().min(self.max_bytes as usize));
    }

    fn inquiry(&mut self) {
        let b = &mut self.buf[..36];
        b.fill(0);
        b[0] = 0x05;
        b[1] = 0x80;
        b[3] = 0x21;
        b[4] = 36 - 5;
        let pad = |dst: &mut [u8], s: &str| {
            for (i, d) in dst.iter_mut().enumerate() {
                *d = *s.as_bytes().get(i).unwrap_or(&b' ');
            }
        };
        pad(&mut b[8..16], INQUIRY_VENDOR);
        pad(&mut b[16..32], INQUIRY_PRODUCT);
        pad(&mut b[32..36], INQUIRY_REVISION);
    }

    // --- A host without a channel ---

    /// Run the packet command `cdb` to its end at once, the way a host's
    /// driver does on an IDE channel: the PACKET command with a byte
    /// count limit of `PACKET_BYTE_COUNT`, the packet, then each data
    /// block through the data port, `out` the data of a command that
    /// takes some (MODE SELECT). For a system with no IDE channel, whose
    /// drive this is (the built-in Windows's ASPI, `win32::wnaspi32`).
    ///
    /// The drive's delays pass at once: `env.now` moves on to each of
    /// them, and is where the command ended when it returns.
    pub fn run_packet(&mut self, cdb: &[u8], out: &[u8], env: &mut Env) -> PacketOutcome {
        // The timers that fell due between commands (a disc going in, the
        // drive spinning up) run now. Nothing else runs them on a drive
        // with no channel, and otherwise the drive would never get ready
        // after a disc change.
        while self.next_event().is_some_and(|at| at <= env.now) {
            self.service(env);
        }
        let mut data = Vec::new();
        let mut sent = 0;
        let mut issued = false;
        // Each round moves a block or a delay along; a command that
        // stalls ends as aborted.
        for _ in 0..1_000_000 {
            if self.status & BSY != 0 {
                match self.next_event() {
                    Some(at) => {
                        env.now = env.now.max(at);
                        self.service(env);
                        continue;
                    }
                    None => break,
                }
            }
            match self.state {
                // What a command before left half done is given up.
                _ if !issued && self.state != State::Ready => self.abort_error(),
                State::Ready if !issued => {
                    issued = true;
                    self.select(0xA0 | self.drivehead & 0x10);
                    self.write_register(1, 0, env);
                    let [low, high] = PACKET_BYTE_COUNT.to_le_bytes();
                    self.write_register(4, low, env);
                    self.write_register(5, high, env);
                    self.write_register(7, 0xA0, env);
                }
                State::Ready => {
                    // Reading the status ends the command's interrupt.
                    let status = self.read_register(7, env);
                    let sense = (status & ERR != 0).then_some(self.sense);
                    return PacketOutcome { data, sense };
                }
                State::Packet if self.status & DRQ != 0 => {
                    let mut packet = [0u8; 12];
                    let len = cdb.len().min(12);
                    packet[..len].copy_from_slice(&cdb[..len]);
                    for pair in packet.chunks(2) {
                        self.write_data(u16::from_le_bytes([pair[0], pair[1]]) as u32, env);
                    }
                }
                State::DataRead if self.status & DRQ != 0 => {
                    // The interrupt of the block, then the block, as long
                    // as the byte count says.
                    self.read_register(7, env);
                    let len = self.byte_count(env);
                    for _ in 0..len.div_ceil(2) {
                        let word = self.read_data(env) as u16;
                        data.extend_from_slice(&word.to_le_bytes());
                    }
                    data.truncate(data.len() - len % 2);
                }
                State::DataWrite if self.status & DRQ != 0 => {
                    self.read_register(7, env);
                    let len = self.byte_count(env);
                    for i in 0..len.div_ceil(2) {
                        let byte = |n: usize| out.get(sent + 2 * i + n).copied().unwrap_or(0);
                        self.write_data(u16::from_le_bytes([byte(0), byte(1)]) as u32, env);
                    }
                    sent += len;
                }
                _ => break,
            }
        }
        // It went nowhere: the drive gives the command up.
        self.log.push(format!("[IDE] Packet command {:02X?} stalled", cdb));
        self.abort_error();
        self.set_sense(0x0B, 0x00, 0x00);
        self.delayed = Delayed::None;
        PacketOutcome {
            data,
            sense: Some(self.sense),
        }
    }

    /// The byte count registers, which say how long a data block is.
    fn byte_count(&mut self, env: &mut Env) -> usize {
        self.read_register(4, env) as usize | (self.read_register(5, env) as usize) << 8
    }

    /// IDENTIFY PACKET DEVICE's 512 bytes.
    fn identify(&mut self) {
        let b = &mut self.buf[..512];
        b.fill(0);
        let word = |b: &mut [u8], w: usize, v: u16| b[w * 2..w * 2 + 2].copy_from_slice(&v.to_le_bytes());
        // A removable packet device of type 5 (CD-ROM), 12-byte packets.
        word(b, 0, 0x85C0);
        let text = |b: &mut [u8], w: usize, len: usize, s: &str| {
            for i in 0..len {
                b[w * 2 + (i ^ 1)] = *s.as_bytes().get(i).unwrap_or(&b' ');
            }
        };
        text(b, 10, 20, "RDS0001");
        text(b, 23, 8, "1.0");
        text(b, 27, 40, "Rust-DOS ATAPI CD-ROM");
        word(b, 49, 0x0A00);
        word(b, 50, 0x4000);
        word(b, 51, 0x00F0);
        word(b, 52, 0x00F0);
        word(b, 53, 0x0006);
        word(b, 64, 0x0003);
        word(b, 67, 0x0078);
        word(b, 68, 0x0078);
        word(b, 80, 0x007E);
        word(b, 81, 0x0022);
        word(b, 82, 0x4008);
        word(b, 85, 0x4208);
        b[510] = 0xA5;
        let sum = b[..511].iter().fold(0u8, |s, &x| s.wrapping_add(x));
        b[511] = sum.wrapping_neg();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify_carries_its_checksum_and_model() {
        let mut ide = Atapi::new(3, true);
        ide.identify();
        assert_eq!(u16::from_le_bytes([ide.buf[0], ide.buf[1]]), 0x85C0);
        assert_eq!(ide.buf[..512].iter().fold(0u8, |s, &x| s.wrapping_add(x)), 0);
        // Words are big-endian pairs of characters.
        assert_eq!(&ide.buf[54..58], b"uRts");
    }

    #[test]
    fn read_cd_sector_sizes() {
        assert_eq!(READ_CD_SIZE[1][0x10 >> 3], 2048);
        assert_eq!(READ_CD_SIZE[0][0xF8 >> 3], 2352);
    }

    /// The fields READ CD copies out of a raw sector make the size the
    /// table gives, for each sector type and each combination it allows.
    /// The two of a formless sector's header, subheader and user data
    /// that the table gives 12 bytes have no layout here, and fail.
    #[test]
    fn read_cd_fields_fill_the_sizes_of_the_table() {
        for kind in 1..=5u8 {
            for index in 0..32u8 {
                let size = READ_CD_SIZE[kind as usize - 1][index as usize] as usize;
                let fields = read_cd_fields(kind, index << 3);
                let made: usize = fields.iter().map(|r| r.len()).sum();
                if size == 0 || (kind == 3 && (14..=15).contains(&index)) {
                    continue;
                }
                assert_eq!(made, size, "type {kind}, fields {:02X}", index << 3);
            }
        }
        // Form 2 user data runs to the sector's end; Form 1's EDC and ECC
        // follow its 2048 bytes.
        assert_eq!(read_cd_fields(5, 0x10), [24..RAW_SECTOR]);
        assert_eq!(read_cd_fields(4, 0x58), [16..24, 24..2072, 2072..RAW_SECTOR]);
        assert_eq!(read_cd_fields(2, 0xA0), [0..12, 12..16]);
    }
}
