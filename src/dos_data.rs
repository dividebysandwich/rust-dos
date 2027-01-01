//! DOS's data segment, in low memory below the first MCB where DOS keeps
//! it: the List of Lists (SYSVARS) and what it points to, the device
//! drivers' headers, the FCB table, the drive parameter blocks, the current
//! directory structures and a disk buffer, and the swappable data area
//! (SDA) with the InDOS flag, at the offsets MS-DOS 5 and 6 have them.
//! Windows' DOSMGR takes the List of Lists' segment for the DOS data
//! segment, which it requires in the first 64 KB, walks the tables from
//! there, and finds the rest through the patch table INT 2Fh AX=1607h
//! BX=0015h hands it.

use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::disk::{DriveKind, LASTDRIVE};

/// Where it is: above the shell's stack (`cpu::SHELL_STACK`), below the
/// file table (`Layout::sft`).
pub const SEGMENT: u16 = 0x0160;
/// Which format the SDA has, for SHARE and other DOS utilities: 01h for
/// DOS 4.0 to 6.0.
const SDA_FORMAT: u16 = 0x0004;
/// The List of Lists, with the first MCB's segment in the word below it.
pub const SYSVARS: u16 = 0x0026;
/// The disk buffer information, inside the List of Lists in DOS 5.
const BUFFER_INFO: u16 = SYSVARS + 0x47;
/// SHARE's entry points, a far pointer for each of its 15 functions, right
/// after the List of Lists. Windows for Workgroups' VSHARE.386 puts its
/// own there, where MS-DOS 5 and 6 have the table. DOS services here run
/// in one step without SHARE and never call them.
const SHARE_HOOKS: u16 = SYSVARS + 0x6A;
const SHARE_HOOK_COUNT: u16 = 15;
/// A RETF, the strategy and interrupt entry of every device here: the
/// emulator does their I/O.
const DEVICE_RETF: u16 = SHARE_HOOKS + SHARE_HOOK_COUNT * 4;
/// The patch table of the DOSMGR interface (INT 2Fh AX=1607h BX=0015h).
pub const DOSMGR_PATCHES: u16 = 0x00D0;
/// The headers of the character devices DOS has built in, and of the
/// disk driver, in the order DOS chains them after NUL (`DEVICES`).
const DEVICE_HEADERS: u16 = 0x00E0;
const DEVICE_HEADER_SIZE: u16 = 0x12;
/// The FCB table (FCBS=4), an SFT block of its own.
const FCB_TABLE: u16 = 0x0160;
const FCBS: u16 = 4;
/// The verify flag (INT 21h AH=2Eh and 54h): 01h when DOS is to read
/// back what it writes to disk, 00h (as at boot) when not.
pub const VERIFY_FLAG: u16 = 0x0300;
/// The Ctrl+Break check flag (INT 21h AX=3300h to 3302h): 01h when DOS
/// checks for Ctrl+C in every call, 00h (as at boot) when only in the
/// console's.
pub const BREAK_FLAG: u16 = 0x0301;
/// A byte VSHARE.386 sets while Windows runs, at its MS-DOS 5 offset.
const VSHARE_FLAG: u16 = 0x0303;
/// The zero-terminated list of the places to patch for critical sections
/// (INT 2Ah AH=80h), before the SDA as in DOS 4 to 6. DOS services run in
/// one step here and need none.
const CRIT_PATCHES: u16 = SDA - 0x0B;
/// The swappable data area (INT 21h AX=5D06h), its size, and the part of
/// it at the start that is swapped even outside DOS.
pub const SDA: u16 = 0x0320;
pub const SDA_SIZE: u16 = 0x078C;
pub const SDA_ALWAYS: u16 = 0x001A;
/// The InDOS flag (AH=34h), after the critical error flag.
pub const INDOS: u16 = SDA + 0x01;
const SDA_AX: u16 = SDA + 0x1A;
/// The caller's SP while DOS runs its INT 23h handler, where it is again
/// when the handler returns with an IRET, and two less after a RETF.
pub const SDA_BREAK_SP: u16 = SDA + 0x12;
/// The machine number SHARE tells processes apart by.
const SDA_USER_ID: u16 = SDA + 0x1E;
/// The media ID byte AH=1Bh and 1Ch point DS:BX at.
pub const MEDIA_ID: u16 = SDA + 0x278;
/// The caller's BX and DS, saved on entry to INT 21h.
const SDA_SAVE_BX: u16 = SDA + 0x2CA;
const SDA_SAVE_DS: u16 = SDA + 0x2CC;
/// The drive parameter blocks, a `DPB_SIZE` slot for each drive letter.
const DPBS: u16 = 0x0B00;
const DPB_SIZE: u16 = 0x40;
/// The current directory structures, one for each drive letter.
const CDS: u16 = DPBS + LASTDRIVE as u16 * DPB_SIZE;
const CDS_SIZE: u16 = 0x58;
/// The one disk buffer, a 14h-byte header and a sector.
const DISK_BUFFER: u16 = CDS + LASTDRIVE as u16 * CDS_SIZE;
/// The lead byte table of double-byte character sets (INT 21h AX=6300h
/// and AX=6507h): a length word and the ranges, start and end byte each,
/// ending with a zero word. Code page 437 has none, so the length is 0
/// and the list is only its end, as in MS-DOS. It takes room left after
/// the disk buffer, so the packed layout (`HIGH`) and with it where
/// programs load stay as they were.
pub const DBCS_TABLE: u16 = DISK_BUFFER + 0x14 + 0x200;
const DBCS_TABLE_SIZE: u16 = 4;
/// DOS's INT 00h handler (`int00::install_entry`), here as in MS-DOS with
/// DOS=HIGH (fixtures/probe-dos-int0-vector).
pub const DIVIDE_ENTRY: u16 = MOUSE_ENTRY - 0x10;
/// The mouse driver's INT 33h handler (`mouse::install_entry`), in low
/// memory as a mouse driver's resident code is. Programs look at the
/// vector before they call the driver, and some, such as Wasteland, take
/// one whose segment has a zero low byte, as F000 has, for no driver.
pub const MOUSE_ENTRY: u16 = EMM_IMPORT - 0x10;
/// The expanded memory manager's Global EMM Import record for Windows
/// (`ems::ioctl_read`).
pub const EMM_IMPORT: u16 = 0x1D00;
/// The XMS driver's entry point (`xms::install_entry`), in low memory as
/// HIMEM's is, where programs can hook it.
pub const XMS_ENTRY: u16 = EMM_IMPORT + 0x200;
const END: u16 = XMS_ENTRY + 0x10;

const _: () = assert!(DBCS_TABLE + DBCS_TABLE_SIZE <= DIVIDE_ENTRY);
// Neither half of the INT 33h vector may have a zero low byte (Wasteland).
const _: () = assert!(SEGMENT & 0xFF != 0 && MOUSE_ENTRY & 0xFF != 0);

const _: () = assert!(DEVICE_RETF < DOSMGR_PATCHES && DOSMGR_PATCHES + 0x0E <= DEVICE_HEADERS);
const _: () = assert!(
    DEVICE_HEADERS + DEVICES.len() as u16 * DEVICE_HEADER_SIZE <= FCB_TABLE
);
const _: () = assert!(FCB_TABLE + 6 + FCBS * crate::dos_files::ENTRY_SIZE as u16 <= VERIFY_FLAG);
const _: () = assert!(VERIFY_FLAG < BREAK_FLAG && BREAK_FLAG < VSHARE_FLAG);
const _: () = assert!(VSHARE_FLAG < CRIT_PATCHES);

/// What DOS keeps after its data segment, below the first MCB: the file
/// table with the system JFT after it, and the environment of programs
/// started from the shell, up to the first MCB. The paragraph before the
/// environment is its MCB (`Cpu::load_program_bytes` writes it), as the
/// environment DOS gives a program is a block of the program's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub sft: u16,
    pub environment: u16,
    pub first_mcb: u16,
}

impl Layout {
    /// The room the environment has, in bytes.
    pub const fn environment_bytes(&self) -> usize {
        (self.first_mcb - self.environment) as usize * 16
    }
}

/// Spread out, with programs from 64 KB on, as rust-dos always had it.
pub const LOW: Layout = Layout { sft: 0x0A20, environment: 0x0C00, first_mcb: 0x0FFF };

/// Packed (`dos_high`), as DOS=HIGH leaves conventional memory: the file
/// table right after the data segment and 2 KB of environment after it,
/// its MCB included. The HMA stays free for programs: DOS has no code
/// there to move.
pub const HIGH: Layout = {
    let sft = (address(END) as u16).div_ceil(16);
    let table_end = sft + (crate::dos_files::TABLE_BYTES as u16).div_ceil(16);
    Layout { sft, environment: table_end + 1, first_mcb: table_end + HIGH_ENVIRONMENT_PARAS }
};
const HIGH_ENVIRONMENT_PARAS: u16 = 0x80;

/// The layout DOS has now.
pub fn layout(bus: &Bus) -> Layout {
    if bus.dos_high { HIGH } else { LOW }
}

const _: () = assert!(address(END) <= LOW.sft as usize * 16);
// The environment's MCB comes after the file table.
const _: () = assert!(
    LOW.sft as usize * 16 + crate::dos_files::TABLE_BYTES <= (LOW.environment - 1) as usize * 16
);
const _: () = assert!(
    HIGH.sft as usize * 16 + crate::dos_files::TABLE_BYTES <= (HIGH.environment - 1) as usize * 16
);

/// A device DOS has built in: its name and attributes.
struct Device {
    name: &'static [u8; 8],
    attributes: u16,
}

/// The devices after NUL, in the order DOS chains them. The disk driver's
/// "name" holds the number of drives it serves.
const DEVICES: [Device; 7] = [
    Device { name: b"CON     ", attributes: 0x8013 },
    Device { name: b"AUX     ", attributes: 0x8000 },
    Device { name: b"PRN     ", attributes: 0xA0C0 },
    Device { name: b"CLOCK$  ", attributes: 0x8008 },
    Device { name: b"\0\0\0\0\0\0\0\0", attributes: 0x08C2 },
    Device { name: b"COM1    ", attributes: 0x8000 },
    Device { name: b"LPT1    ", attributes: 0xA0C0 },
];
const CON_DEVICE: usize = 0;
const CLOCK_DEVICE: usize = 3;
const DISK_DEVICE: usize = 4;
const COM1_DEVICE: usize = 5;

/// The header of the built-in device `index` in `DEVICES`.
const fn device_header(index: usize) -> u16 {
    DEVICE_HEADERS + index as u16 * DEVICE_HEADER_SIZE
}

/// The header of a character device's driver, for the file table's
/// entries.
pub fn char_device(device: crate::disk::CharDevice, sft: u16) -> u32 {
    use crate::disk::{CharDevice, SFT_AUX, SFT_PRN};
    match device {
        CharDevice::Con => far(device_header(CON_DEVICE)),
        CharDevice::Emm => crate::ems::DEVICE_POINTER,
        CharDevice::Nul if sft == SFT_AUX => far(device_header(1)),
        CharDevice::Nul if sft == SFT_PRN => far(device_header(2)),
        CharDevice::Prn => far(device_header(2)),
        CharDevice::Nul | CharDevice::Pipe => far(NUL_DEVICE),
        CharDevice::Com1 | CharDevice::Com2 | CharDevice::Com3 | CharDevice::Com4 => far(device_header(COM1_DEVICE)),
    }
}

/// The address of `offset` in the DOS data segment.
pub const fn address(offset: u16) -> usize {
    SEGMENT as usize * 16 + offset as usize
}

/// A far pointer (segment in the high word) to `offset` in it.
pub const fn far(offset: u16) -> u32 {
    (SEGMENT as u32) << 16 | offset as u32
}

/// The offset of drive `drive`'s DPB.
pub const fn dpb(drive: u8) -> u16 {
    DPBS + drive as u16 * DPB_SIZE
}

/// The NUL device's header, in the List of Lists.
pub const NUL_DEVICE: u16 = SYSVARS + 0x22;

/// Write the code that DOS and the built-in drivers keep in DOS's data
/// segment, as resident drivers keep theirs in low memory: the XMS driver's
/// entry (`xms::install_entry`), the mouse driver's INT 33h handler
/// (`mouse::install_entry`) and DOS's INT 00h handler
/// (`int00::install_entry`). Called with DOS's memory set up afresh, not
/// while a program runs, which may have hooked one of them.
pub fn write_driver_code(bus: &mut Bus) {
    crate::xms::install_entry(bus);
    crate::mouse::install_entry(bus);
    crate::interrupts::int00::install_entry(bus);
}

/// Write the drivers' code that isn't there. A state of an older build may
/// lack it, whose drivers had their code in ROM, and from the prompt on
/// their addresses lead here.
pub fn write_missing_driver_code(bus: &mut Bus) {
    if bus.read_32(address(XMS_ENTRY)) == 0 {
        crate::xms::install_entry(bus);
    }
    if bus.read_32(address(MOUSE_ENTRY)) == 0 {
        crate::mouse::install_entry(bus);
    }
    if bus.read_32(address(DIVIDE_ENTRY)) == 0 {
        crate::interrupts::int00::install_entry(bus);
    }
}

/// Write the DOS data segment afresh for the mounted drives: the List of
/// Lists and its tables, the drive parameter blocks, the current directory
/// structures and the SDA.
pub fn write(bus: &mut Bus) {
    // CD-ROMs are redirector drives and have no DPB.
    let with_dpb: Vec<u8> = (0..LASTDRIVE)
        .filter(|&d| bus.disk.drive_kind(d).is_some_and(|k| k != DriveKind::CdRom))
        .collect();
    for drive in 0..LASTDRIVE {
        let base = address(dpb(drive));
        bus.fill_ram(base..base + DPB_SIZE as usize, 0);
    }
    for (i, &drive) in with_dpb.iter().enumerate() {
        if let Some(layout) = bus.disk.layout(drive) {
            write_dpb(bus, drive, layout, with_dpb.get(i + 1).copied());
        }
    }
    write_list_of_lists(bus, &with_dpb);
    write_fcb_table(bus);
    write_disk_buffer(bus, with_dpb.first().copied());
    for drive in 0..LASTDRIVE {
        write_cds(bus, drive);
    }
    bus.write_8(address(SDA_FORMAT), 0x01);
    bus.write_16(address(CRIT_PATCHES), 0);
    bus.write_32(address(DBCS_TABLE), 0);
    write_dosmgr_patches(bus);
    // What the last DOS call wrote into the SDA may be gone (the shell
    // clears low memory after a program that was stopped): until the next
    // call writes it again, nothing in it counts as a program's.
    bus.sda_written = None;
}

/// Fill in the DOS 5 List of Lists for INT 21h AH=52h. Programs mostly
/// read the first MCB segment at offset -2 to walk the memory chain;
/// Windows' DOSMGR walks the file tables and the device chain.
fn write_list_of_lists(bus: &mut Bus, with_dpb: &[u8]) {
    let base = address(SYSVARS);
    // The List of Lists, and no SHARE after it.
    bus.fill_ram(base..address(DEVICE_RETF), 0);
    bus.write_16(base - 2, layout(bus).first_mcb); // -2: first MCB
    // 00: far pointer to the first DPB
    match with_dpb.first() {
        Some(&d) => bus.write_32(base, far(dpb(d))),
        None => bus.write_32(base, 0xFFFF_FFFF),
    }
    // 04: far pointer to the System File Table (dos_files.rs)
    bus.write_16(base + 0x04, 0);
    bus.write_16(base + 0x06, layout(bus).sft);
    // 08, 0C: the CLOCK$ and CON devices
    bus.write_32(base + 0x08, far(device_header(CLOCK_DEVICE)));
    bus.write_32(base + 0x0C, far(device_header(CON_DEVICE)));
    let max_sector = with_dpb.iter().filter_map(|&d| bus.disk.layout(d)).map(|l| l.bytes_per_sector).max();
    bus.write_16(base + 0x10, max_sector.unwrap_or(512)); // 10: max bytes per sector
    bus.write_32(base + 0x12, far(BUFFER_INFO)); // 12: disk buffer info
    bus.write_32(base + 0x16, far(CDS)); // 16: current directory structures
    bus.write_32(base + 0x1A, far(FCB_TABLE)); // 1A: FCB table
    bus.write_8(base + 0x20, with_dpb.len() as u8); // 20: block devices
    bus.write_8(base + 0x21, LASTDRIVE); // 21: LASTDRIVE
    // 22: NUL device header, the first driver in the chain, followed by
    // the ones DOS has built in.
    for (i, device) in DEVICES.iter().enumerate() {
        let at = address(device_header(i));
        let next = if i + 1 < DEVICES.len() { far(device_header(i + 1)) } else { 0xFFFF_FFFF };
        write_device_header(bus, at, next, device.attributes, device.name);
    }
    bus.write_8(address(device_header(DISK_DEVICE)) + 0x0A, with_dpb.len() as u8);
    let nul = address(NUL_DEVICE);
    write_device_header(bus, nul, far(device_header(0)), 0x8004, b"NUL     ");
    // The CD-ROM driver follows NUL when there are CD drives, and the
    // expanded memory manager's device comes before it.
    crate::interrupts::mscdex::install_device(bus, nul);
    crate::ems::install_device(bus, nul);
    bus.write_8(base + 0x43, 3); // 43: boot drive C:
    memory_changed(bus);
    bus.write_16(base + 0x68, layout(bus).first_mcb); // 68: where allocations search from
    bus.write_8(address(DEVICE_RETF), 0xCB); // RETF for the driver entries
}

/// Bring the List of Lists' words about the machine's memory up to date,
/// after a change of the settings at the prompt: the extended memory, and
/// upper memory with its first MCB.
pub fn memory_changed(bus: &mut Bus) {
    let base = address(SYSVARS);
    bus.write_16(base + 0x45, extended_kb(bus)); // 45: extended memory
    // 63: whether upper memory is linked; 66: its first MCB, the one
    // that covers the memory below it.
    bus.write_8(base + 0x63, bus.umb.is_some_and(|u| u.linked) as u8);
    let cover = if bus.umb.is_some() { crate::mcb::umb_cover_seg(bus) } else { 0xFFFF };
    bus.write_16(base + 0x66, cover);
}

/// The extended memory DOS records in the List of Lists, in KB: what
/// INT 15h AH=88h said when DOS started, before HIMEM.SYS took the memory
/// and that call began to say 0 (`int15`). Windows 98's Setup takes the
/// machine's memory from here, and says it needs 16 MB when it is 0.
fn extended_kb(bus: &Bus) -> u16 {
    crate::interrupts::int15::extended_kb(bus).min(0xFFFF) as u16
}

/// A device driver's header: the next driver, its attributes, its
/// strategy and interrupt entries, and its name.
fn write_device_header(bus: &mut Bus, at: usize, next: u32, attributes: u16, name: &[u8; 8]) {
    bus.write_32(at, next);
    bus.write_16(at + 0x04, attributes);
    bus.write_16(at + 0x06, DEVICE_RETF);
    bus.write_16(at + 0x08, DEVICE_RETF);
    for (i, &b) in name.iter().enumerate() {
        bus.write_8(at + 0x0A + i, b);
    }
}

/// The FCB table: an SFT block of free entries, the last block.
fn write_fcb_table(bus: &mut Bus) {
    let at = address(FCB_TABLE);
    bus.fill_ram(at..at + 6 + FCBS as usize * crate::dos_files::ENTRY_SIZE, 0);
    bus.write_32(at, 0xFFFF_FFFF);
    bus.write_16(at + 4, FCBS);
}

/// The disk buffer information in the List of Lists, and the one buffer,
/// unused, in its chain of one.
fn write_disk_buffer(bus: &mut Bus, first_drive: Option<u8>) {
    let info = address(BUFFER_INFO);
    bus.write_32(info, far(DISK_BUFFER)); // 00: the least recently used buffer
    bus.write_16(info + 0x04, 0); // 04: dirty buffers
    bus.write_32(info + 0x06, 0); // 06: no lookahead buffer
    bus.write_16(info + 0x0A, 0); // 0A: lookahead sectors
    bus.write_8(info + 0x0C, 0); // 0C: buffers in base memory
    let at = address(DISK_BUFFER);
    bus.fill_ram(at..at + 0x14, 0);
    bus.write_16(at, DISK_BUFFER); // 00, 02: next and previous, itself
    bus.write_16(at + 0x02, DISK_BUFFER);
    bus.write_8(at + 0x04, 0xFF); // 04: not in use
    bus.write_32(at + 0x0D, first_drive.map_or(0xFFFF_FFFF, |d| far(dpb(d)))); // 0D: a DPB
}

/// Drive `drive`'s current directory structure: its current directory,
/// what kind of drive it is and its DPB. Written as DOS writes it, through
/// the page tables while a service runs with paging on, where Windows'
/// DOSMGR may keep the structures of each virtual machine apart.
pub fn write_cds(bus: &mut Bus, drive: u8) {
    let at = address(CDS + drive as u16 * CDS_SIZE) as u32;
    bus.guest_fill(at, CDS_SIZE as usize, 0);
    let letter = crate::disk::drive_letter(drive) as u8;
    let dir = bus.disk.get_current_directory_of(drive).unwrap_or_default();
    let mut path = vec![letter, b':', b'\\'];
    path.extend(crate::dosstr::to_bytes(&dir).into_iter().take(0x43 - 4));
    bus.guest_write_bytes(at, &path);
    // 43: physical drive; with the network redirector's bit and
    // MSCDEX's for a CD-ROM; nothing for a drive that isn't there.
    let attributes = match bus.disk.drive_kind(drive) {
        None => 0x0000,
        Some(DriveKind::CdRom) => 0xC080,
        Some(_) => 0x4000,
    };
    bus.guest_write_16(at + 0x43, attributes);
    if attributes == 0x4000 {
        bus.guest_write_32(at + 0x45, far(dpb(drive))); // 45: DPB
    }
    bus.guest_write_16(at + 0x49, 0xFFFF); // 49: current directory's cluster unknown
    bus.guest_write_16(at + 0x4B, 0xFFFF);
    bus.guest_write_16(at + 0x4D, 0xFFFF);
    bus.guest_write_16(at + 0x4F, 2); // 4F: the backslash of the root
}

/// Set or clear the physical drive bit of drive `drive`'s current
/// directory structure, as INT 21h AX=5F07h and 5F08h do in DOS 5+.
/// False for a drive without a DPB: one that isn't there, or a CD-ROM.
pub fn set_drive_enabled(bus: &mut Bus, drive: u8, enabled: bool) -> bool {
    let kind = bus.disk.drive_kind(drive);
    if drive >= LASTDRIVE || kind.is_none_or(|k| k == DriveKind::CdRom) {
        return false;
    }
    let at = address(CDS + drive as u16 * CDS_SIZE) as u32 + 0x43;
    let attributes = bus.guest_read_16(at) & !0x4000;
    bus.guest_write_16(at, if enabled { attributes | 0x4000 } else { attributes });
    true
}

/// Say in the List of Lists whether upper memory is linked.
pub fn set_upper_linked(bus: &mut Bus, linked: bool) {
    bus.guest_write_8(address(SYSVARS + 0x63) as u32, linked as u8);
}

/// Fill in a DOS 4+ style Drive Parameter Block with the drive's FAT
/// layout: a disk image's own, or a plausible one for its geometry.
fn write_dpb(bus: &mut Bus, drive: u8, layout: crate::disk::FatLayout, next: Option<u8>) {
    let spc = layout.sectors_per_cluster;
    let base = address(dpb(drive));

    bus.write_8(base, drive); // 00: drive number (0=A)
    bus.write_8(base + 0x01, drive); // 01: unit within driver
    bus.write_16(base + 0x02, layout.bytes_per_sector); // 02: bytes per sector
    bus.write_8(base + 0x04, (spc - 1) as u8); // 04: sectors per cluster - 1
    bus.write_8(base + 0x05, spc.trailing_zeros() as u8); // 05: cluster shift
    bus.write_16(base + 0x06, layout.reserved_sectors); // 06: reserved sectors
    bus.write_8(base + 0x08, layout.fats as u8); // 08: number of FATs
    bus.write_16(base + 0x09, layout.root_entries); // 09: root directory entries
    // FAT32's don't fit: MS-DOS 7.1 has 0 sectors per FAT in the DPB of a
    // FAT32 drive, which programs of before it can't use (AX=7302h has
    // the whole of it).
    let word = |n: u32| n.min(0xFFFF) as u16;
    let per_fat = if layout.fat32.is_some() { 0 } else { word(layout.sectors_per_fat) };
    bus.write_16(base + 0x0B, word(layout.first_data_sector())); // 0B: first data sector
    bus.write_16(base + 0x0D, word(layout.clusters + 1)); // 0D: highest cluster
    bus.write_16(base + 0x0F, per_fat); // 0F: sectors per FAT
    bus.write_16(base + 0x11, word(layout.first_dir_sector())); // 11: first directory sector
    bus.write_8(base + 0x17, layout.media); // 17: media ID
    bus.write_8(base + 0x18, 0x00); // 18: disk accessed
    // 19: far pointer to the next DPB, FFFF:FFFF ends the chain
    bus.write_32(base + 0x19, next.map_or(0xFFFF_FFFF, |n| far(dpb(n))));
    bus.write_16(base + 0x1D, 2); // 1D: cluster to start free search
    bus.write_16(base + 0x1F, 0xFFFF); // 1F: free clusters unknown
}

/// Tell programs the DOS version `version` from now on (`dos_version`).
/// A booted system's memory is its own DOS's.
pub fn set_version(bus: &mut Bus, version: crate::config::DosVersion) {
    bus.dos_version = version;
    if bus.boot.is_none() {
        write_dosmgr_patches(bus);
    }
}

/// The patch table of MS-DOS 5's DOSMGR interface: the DOS version and
/// where in the DOS data segment the INT 21h dispatcher saves the
/// caller's DS and BX, the InDOS flag, the user ID, the critical section
/// patches and the last MCB of conventional memory (UMB_HEAD) are.
fn write_dosmgr_patches(bus: &mut Bus) {
    let at = address(DOSMGR_PATCHES);
    bus.write_8(at, bus.dos_version.major);
    bus.write_8(at + 0x01, bus.dos_version.minor);
    for (i, offset) in [SDA_SAVE_DS, SDA_SAVE_BX, INDOS, SDA_USER_ID, CRIT_PATCHES, SYSVARS + 0x66].into_iter().enumerate() {
        bus.write_16(at + 0x02 + 2 * i, offset);
    }
}

/// What DOS's INT 21h dispatcher keeps in the SDA on entry: the caller's
/// AX, BX and DS.
pub fn enter_dos(cpu: &mut Cpu) {
    load_process_state(cpu);
    let (ax, bx, ds) = (cpu.ax(), cpu.bx(), cpu.ds());
    let bus = &mut cpu.bus;
    bus.guest_write_16(address(SDA_AX) as u32, ax);
    bus.guest_write_16(address(SDA_SAVE_BX) as u32, bx);
    bus.guest_write_16(address(SDA_SAVE_DS) as u32, ds);
}

/// The state of DOS the SDA holds, as it is after a DOS call: the DTA, the
/// running process and the current drive, the last error and the return
/// code of the last process that ended.
pub fn leave_dos(cpu: &mut Cpu) {
    store_process_state(cpu);
}

/// Add `calls` to the InDOS flag, which counts the DOS calls under way: a
/// call runs in one step here, so it only counts those that let an
/// interrupt in before it (`interrupts::let_interrupts_in`) and those that
/// wait for their disk (`diskio::begin_wait`).
pub fn count_in_dos(bus: &mut Bus, calls: i8) {
    let at = address(INDOS) as u32;
    let count = bus.guest_read_8(at).saturating_add_signed(calls);
    bus.guest_write_8(at, count);
}

/// DOS has left every call, as when a program ends, whose interrupt
/// handler may have ended it during one.
pub fn clear_in_dos(bus: &mut Bus) {
    bus.guest_write_8(address(INDOS) as u32, 0);
}

/// The state of DOS that the SDA holds for the process running: the last
/// error (SDA+04h), the DTA (+0Ch), the running process's PSP (+10h), the
/// return code of the last process that ended (+14h) and the current
/// drive (+16h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessState {
    error: u16,
    dta: (u16, u16),
    psp: u16,
    returned: u16,
    drive: u8,
}

impl ProcessState {
    /// The emulator's copies.
    fn of(cpu: &Cpu) -> Self {
        let bus = &cpu.bus;
        ProcessState {
            error: cpu.last_dos_error,
            dta: (bus.dta_segment, bus.dta_offset),
            psp: cpu.current_psp,
            returned: cpu.last_child_exit,
            drive: bus.disk.get_current_drive(),
        }
    }

    /// The SDA's, or None if a page of it is missing.
    fn read(bus: &mut Bus) -> Option<Self> {
        let sda = address(SDA) as u32;
        let state = ProcessState {
            error: bus.guest_read_16(sda + 0x04),
            dta: (bus.guest_read_16(sda + 0x0E), bus.guest_read_16(sda + 0x0C)),
            psp: bus.guest_read_16(sda + 0x10),
            returned: bus.guest_read_16(sda + 0x14),
            drive: bus.guest_read_8(sda + 0x16),
        };
        (!bus.guest_faulted()).then_some(state)
    }

    fn write(&self, bus: &mut Bus) {
        let sda = address(SDA) as u32;
        bus.guest_write_16(sda + 0x04, self.error);
        bus.guest_write_16(sda + 0x0C, self.dta.1);
        bus.guest_write_16(sda + 0x0E, self.dta.0);
        bus.guest_write_16(sda + 0x10, self.psp);
        bus.guest_write_16(sda + 0x14, self.returned);
        bus.guest_write_8(sda + 0x16, self.drive);
    }
}

/// Keep the state of DOS in the SDA, where `load_process_state` finds it:
/// the DTA, the running process and the current drive, the last error and
/// the return code of the last process that ended.
pub fn store_process_state(cpu: &mut Cpu) {
    let state = ProcessState::of(cpu);
    state.write(&mut cpu.bus);
    cpu.bus.sda_written = Some(state);
}

/// Take the state of DOS the SDA holds as the one to work on, as DOS keeps
/// it there and nowhere else.
///
/// With paging on, all of it: in Windows' 386 enhanced mode each virtual
/// machine has an SDA of its own (DOSMGR swaps it with the machine), and
/// with it its own running process, DTA, current drive, last error and
/// return code, which the emulator's copies are of the machine that
/// called DOS last.
///
/// Without paging, what a program changed there since the last DOS call
/// wrote it: the emulator changes its own copies between calls too (the
/// shell starting a program), and those stay. DOS/4GW's virtual memory
/// manager finds the current PSP's word in the SDA (it sets the PSP to its
/// complement with AH=50h and looks for it), then writes its own PSP there
/// to open its swap file as itself.
pub fn load_process_state(cpu: &mut Cpu) {
    let paged = cpu.bus.guest_paging.is_some();
    if !paged && cpu.bus.sda_written.is_none() {
        return;
    }
    let Some(sda) = ProcessState::read(&mut cpu.bus) else { return };
    let state = match cpu.bus.sda_written {
        Some(written) if !paged => {
            if sda == written {
                return;
            }
            let ours = ProcessState::of(cpu);
            // The program's value where it changed the SDA's, else ours.
            fn pick<T: PartialEq>(theirs: T, written: T, ours: T) -> T {
                if theirs != written { theirs } else { ours }
            }
            ProcessState {
                error: pick(sda.error, written.error, ours.error),
                dta: pick(sda.dta, written.dta, ours.dta),
                psp: pick(sda.psp, written.psp, ours.psp),
                returned: pick(sda.returned, written.returned, ours.returned),
                drive: pick(sda.drive, written.drive, ours.drive),
            }
        }
        _ => sda,
    };
    (cpu.bus.dta_segment, cpu.bus.dta_offset) = state.dta;
    cpu.bus.disk.set_current_drive(state.drive);
    cpu.current_psp = state.psp;
    cpu.last_child_exit = state.returned;
    cpu.last_dos_error = state.error;
    if paged {
        load_current_directories(&mut cpu.bus);
    }
}

/// Take each drive's current directory from its current directory
/// structure, which CHDIR writes (`write_cds`) and Windows' DOSMGR keeps
/// for each virtual machine: another machine's CD leaves this one's where
/// it was.
fn load_current_directories(bus: &mut Bus) {
    let drives: Vec<u8> = (0..LASTDRIVE).filter(|&d| bus.disk.is_mounted(d)).collect();
    for drive in drives {
        let mut path = [0u8; 0x43];
        bus.guest_read_bytes(address(CDS + drive as u16 * CDS_SIZE) as u32, &mut path);
        if bus.guest_faulted() {
            return;
        }
        let path = &path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())];
        let letter = crate::disk::drive_letter(drive) as u8;
        let Some(dir) = path.strip_prefix(&[letter, b':', b'\\'][..]) else { continue };
        let dir = crate::dosstr::from_bytes(dir);
        if bus.disk.get_current_directory_of(drive).is_some_and(|current| current != dir) {
            bus.disk.set_current_directory(&format!("{}:\\{}", letter as char, dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::cpu::Cpu;
    use std::path::PathBuf;

    /// The extended memory in the List of Lists (INT 21h AH=52h) of a
    /// machine with `mb` MB.
    fn extended_kb(mb: usize) -> u16 {
        let mut cpu = Cpu::with_memory(PathBuf::from("."), mb);
        super::write(&mut cpu.bus);
        cpu.set_ax(0x5200);
        crate::interrupts::handle_hle(&mut cpu, 0x21);
        let at = cpu.get_physical_addr(cpu.es(), cpu.bx()) + 0x45;
        cpu.bus.read_16(at)
    }

    #[test]
    fn the_list_of_lists_has_the_memory_above_1_mb() {
        // Windows 98's Setup takes (KB >> 10) + 1 for the machine's MB,
        // and wants at least 12.
        assert_eq!(extended_kb(16), 15 * 1024);
        assert_eq!(extended_kb(64), 63 * 1024);
        assert_eq!(extended_kb(128), 0xFFFF, "a word, as INT 15h AH=88h gives");
    }
}
