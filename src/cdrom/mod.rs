//! CD-ROM images: CUE sheets with their BIN and WAV tracks, CHD files,
//! BlindWrite, CloneCD and Alcohol 120% images, and bare ISO, BIN or IMG
//! images of a data track; the ISO 9660 file system on them.

pub mod audio;
pub mod b6t;
pub mod ccd;
#[cfg(feature = "chd")]
pub mod chd;
pub mod cue;
#[cfg(feature = "cdaudio")]
pub mod decoded;
pub mod dpm;
pub mod folder;
pub mod image;
pub mod iso9660;
pub mod mds;
pub mod pregap_record;
pub mod protection;
pub mod timing;
pub mod tracks;
pub mod udf;

/// Bytes of user data in a data sector.
pub const DATA_SECTOR: usize = 2048;
/// Bytes of a whole sector, as audio tracks and raw reads have it.
pub const RAW_SECTOR: usize = 2352;
/// Sectors per second, the "frames" of Red Book addresses.
pub const FRAMES_PER_SECOND: u32 = 75;
/// Sector 0 (LBA 0) is at 00:02:00: the two-second pregap of track 1.
pub const LBA_OFFSET: u32 = 150;

/// The sync pattern that starts every raw data sector.
pub const SYNC: [u8; 12] = [
    0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00,
];

/// The EDC's CRC table: polynomial x^32 + x^31 + x^16 + x^15 + x^4 + x^3
/// + x + 1, bit-reversed.
const EDC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut e = i as u32;
        let mut bit = 0;
        while bit < 8 {
            e = (e >> 1) ^ if e & 1 != 0 { 0xD801_8001 } else { 0 };
            bit += 1;
        }
        table[i] = e;
        i += 1;
    }
    table
};

/// The error detection code a data sector stores over `data`.
pub fn edc(data: &[u8]) -> u32 {
    data.iter().fold(0, |e, &b| {
        (e >> 8) ^ EDC_TABLE[((e ^ b as u32) & 0xFF) as usize]
    })
}

/// Multiplication by x in GF(2^8) with the polynomial x^8 + x^4 + x^3 +
/// x^2 + 1 that the sector's ECC uses (ECMA-130, Annex A).
const ECC_F: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = ((i << 1) ^ if i & 0x80 != 0 { 0x11D } else { 0 }) as u8;
        i += 1;
    }
    table
};

/// The inverse of `ECC_F[i] ^ i`, multiplication by x + 1.
const ECC_B: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        table[i ^ ECC_F[i] as usize] = i as u8;
        i += 1;
    }
    table
};

/// One of the two Reed-Solomon product codes of a Mode 1 sector over the
/// bytes from its header on (`src`), into `dest`: the P parity (86
/// columns of 24 bytes) or the Q parity (52 diagonals of 43 bytes).
fn ecc_code(
    src: &[u8],
    major: usize,
    minor: usize,
    major_mult: usize,
    minor_inc: usize,
    dest: &mut [u8],
) {
    let size = major * minor;
    for m in 0..major {
        let mut index = (m >> 1) * major_mult + (m & 1);
        let (mut a, mut b) = (0u8, 0u8);
        for _ in 0..minor {
            let byte = src[index];
            index += minor_inc;
            if index >= size {
                index -= size;
            }
            a ^= byte;
            b ^= byte;
            a = ECC_F[a as usize];
        }
        a = ECC_B[(ECC_F[a as usize] ^ b) as usize];
        dest[m] = a;
        dest[m + major] = a ^ b;
    }
}

/// Store the P and Q parity (ECMA-130, 14.5) of the Mode 1 sector `raw`,
/// whose header, data and EDC are in place, as a pressed disc keeps them.
pub fn fill_mode1_ecc(raw: &mut [u8; RAW_SECTOR]) {
    let (head, p) = raw.split_at_mut(0x81C);
    ecc_code(&head[12..], 86, 24, 2, 86, &mut p[..172]);
    let (head, q) = raw.split_at_mut(0x8C8);
    ecc_code(&head[12..], 52, 43, 86, 88, &mut q[..104]);
}

/// Whether a drive can't read this whole data sector: its sync and header
/// make it a Mode 1 or Mode 2 sector, and the EDC stored in it doesn't
/// match its data. Copy protections master such sectors on purpose and
/// check that reading them fails. Sectors without the sync (audio, gaps),
/// and those with an EDC of 0, which images made without EDC and ECC have,
/// read as they are.
pub fn edc_fails(raw: &[u8; RAW_SECTOR]) -> bool {
    if raw[..12] != SYNC {
        return false;
    }
    let check = |covered: std::ops::Range<usize>| {
        let at = covered.end;
        let stored = u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]);
        stored != 0 && edc(&raw[covered]) != stored
    };
    match raw[15] {
        1 => check(0..2064),
        // XA sectors repeat their subheader, and the submode of one that
        // carries anything says video, audio or data (bits 1-3); its bit 5
        // is Form 2. A Mode 2 sector without that (formless, 2336 bytes of
        // data, or an empty XA gap) has no EDC to check: taking data that
        // happens to repeat for a subheader would fail a good sector.
        2 if raw[16..20] == raw[20..24] && raw[18] & 0x0E != 0 => check(if raw[18] & 0x20 == 0 {
            16..2072
        } else {
            16..2348
        }),
        _ => false,
    }
}

/// Whether this sector of a data track is one a dumper couldn't read:
/// all 2352 bytes zero, the sync included. Every sector of a data track
/// on a disc starts with the sync, so a drive that reads one never
/// returns this. Dumpers that don't keep unreadable sectors as redumper
/// does (`edc_fails`) write zeros where the drive gave a read error, so
/// such a sector of a raw image stands for that error. Copy protections
/// such as SafeDisc master sectors that fail to read and check that they
/// do.
pub fn zero_filled(raw: &[u8; RAW_SECTOR]) -> bool {
    raw.iter().all(|&b| b == 0)
}

/// Subchannel as a drive reads it raw, from `linear`, which has each of
/// P to W's 12 bytes after the one before: byte i holds bit i of every
/// channel, P's in bit 7.
pub fn interleave_subchannel(linear: &[u8; 96]) -> [u8; 96] {
    let mut raw = [0u8; 96];
    for (i, byte) in raw.iter_mut().enumerate() {
        for channel in 0..8 {
            let bit = linear[channel * 12 + i / 8] >> (7 - i % 8) & 1;
            *byte |= bit << (7 - channel);
        }
    }
    raw
}

/// The subchannel `interleave_subchannel` made `raw` from: each of P to
/// W's 12 bytes after the one before.
pub fn deinterleave_subchannel(raw: &[u8; 96]) -> [u8; 96] {
    let mut linear = [0u8; 96];
    for (i, byte) in raw.iter().enumerate() {
        for channel in 0..8 {
            let bit = byte >> (7 - channel) & 1;
            linear[channel * 12 + i / 8] |= bit << (7 - i % 8);
        }
    }
    linear
}

/// Minute, second and frame of a sector. One of the first track's pregap,
/// before 00:02:00, has wrapped below 0 and is at 00:00:00 to 00:01:74.
pub fn lba_to_msf(lba: u32) -> (u8, u8, u8) {
    let frames = lba.wrapping_add(LBA_OFFSET);
    let seconds = frames / FRAMES_PER_SECOND;
    ((seconds / 60) as u8, (seconds % 60) as u8, (frames % FRAMES_PER_SECOND) as u8)
}

/// The sector at minute, second and frame (none before 00:02:00).
pub fn msf_to_lba(minute: u32, second: u32, frame: u32) -> u32 {
    ((minute * 60 + second) * FRAMES_PER_SECOND + frame).saturating_sub(LBA_OFFSET)
}

/// A sector's Red Book address as MSCDEX passes it in a dword: the frame
/// in the low byte, then the second and the minute.
pub fn redbook(lba: u32) -> u32 {
    let (m, s, f) = lba_to_msf(lba);
    f as u32 | (s as u32) << 8 | (m as u32) << 16
}

/// The sector a Red Book address dword names.
pub fn redbook_to_lba(address: u32) -> u32 {
    msf_to_lba(address >> 16 & 0xFF, address >> 8 & 0xFF, address & 0xFF)
}

/// Where a file is on a CD, with what its directory entry says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// First sector of the data.
    pub lba: u32,
    /// Length in bytes.
    pub size: u32,
    /// DOS time and date.
    pub time: u16,
    pub date: u16,
    pub hidden: bool,
}

/// Mode 1 sector `lba` whose data is all `fill`, with its EDC.
#[cfg(test)]
pub(crate) fn mode1_sector(lba: u32, fill: u8) -> [u8; RAW_SECTOR] {
    let mut raw = [0u8; RAW_SECTOR];
    raw[..12].copy_from_slice(&SYNC);
    let (m, s, f) = lba_to_msf(lba);
    let bcd = |v: u8| ((v / 10) << 4) | (v % 10);
    raw[12..16].copy_from_slice(&[bcd(m), bcd(s), bcd(f), 1]);
    raw[16..16 + DATA_SECTOR].fill(fill);
    let edc = edc(&raw[..2064]);
    raw[2064..2068].copy_from_slice(&edc.to_le_bytes());
    raw
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode1_ecc_is_a_pressed_disc_s() {
        // Sector 0 and sector 5 of a pressed CD-ROM, both of zero data,
        // as a drive read them: the first and last bytes of their EDC,
        // P parity and Q parity.
        for (lba, edc, p, q_end) in [
            (0, [0xC5, 0x13, 0x68, 0x2B], [0x00, 0xF7, 0x00, 0xF5], [0x00, 0xC1, 0x00, 0x12]),
            (5, [0x13, 0xE0, 0xBA, 0x68], [0x00, 0xF7, 0x06, 0xF5], [0x75, 0xC1, 0x9F, 0x12]),
        ] {
            let mut raw = mode1_sector(lba, 0);
            fill_mode1_ecc(&mut raw);
            assert_eq!(raw[2064..2068], edc, "EDC of {lba}");
            assert_eq!(raw[2076..2080], p, "P of {lba}");
            assert_eq!(raw[0x8C8..0x8CC], [0x00, 0x41, 0x00, 0x00], "Q of {lba}");
            assert_eq!(raw[RAW_SECTOR - 4..], q_end, "Q's end of {lba}");
        }
    }

    #[test]
    fn addresses() {
        assert_eq!(lba_to_msf(0), (0, 2, 0));
        assert_eq!(lba_to_msf(103_153), (22, 57, 28));
        assert_eq!(msf_to_lba(22, 57, 28), 103_153);
        assert_eq!(redbook(0), 0x00_02_00);
        assert_eq!(redbook_to_lba(redbook(4711)), 4711);
        assert_eq!(msf_to_lba(0, 0, 0), 0);
    }

    /// A Mode 1 sector at 00:02:16 (LBA 16) whose data is `fill`, with its
    /// EDC.
    fn mode1(fill: u8) -> [u8; RAW_SECTOR] {
        mode1_sector(16, fill)
    }

    #[test]
    fn subchannel_interleaved() {
        let mut linear = [0u8; 96];
        // P all set; Q's first bit; W's last.
        linear[..12].fill(0xFF);
        linear[12] = 0x80;
        linear[95] = 0x01;
        let raw = interleave_subchannel(&linear);
        assert_eq!(raw[0], 0xC0);
        assert!(raw[1..95].iter().all(|&b| b == 0x80));
        assert_eq!(raw[95], 0x81);
        assert_eq!(deinterleave_subchannel(&raw), linear);
        let any: [u8; 96] = std::array::from_fn(|i| (i * 37 + 11) as u8);
        assert_eq!(deinterleave_subchannel(&interleave_subchannel(&any)), any);
    }

    #[test]
    fn edc_of_known_data() {
        // The CRC's check value, and a sector worked out with another
        // implementation of the EDC.
        assert_eq!(edc(b"123456789"), 0x6EC2_EDC4);
        assert_eq!(edc(&[0u8; 2064]), 0);
        assert_eq!(edc(&mode1(0x55)[..2064]), 0x0B2F_7816);
    }

    #[test]
    fn sectors_whose_edc_fails() {
        let mut raw = mode1(0x55);
        assert!(!edc_fails(&raw));
        raw[100] ^= 1;
        assert!(edc_fails(&raw), "a byte of data changed");
        raw[2064..2068].fill(0);
        assert!(!edc_fails(&raw), "an image without EDC");
        raw[2064] = 1;
        raw[0] = 0x12;
        assert!(!edc_fails(&raw), "no sync: not a data sector");

        // Mode 2: Form 1 has its EDC after 2048 bytes of data, Form 2 at
        // the end of the sector.
        for (submode, covered) in [(0x08u8, 16..2072usize), (0x28, 16..2348)] {
            let mut raw = [0x33u8; RAW_SECTOR];
            raw[..12].copy_from_slice(&SYNC);
            raw[15] = 2;
            raw[16..24].copy_from_slice(&[0, 0, submode, 0, 0, 0, submode, 0]);
            let edc = edc(&raw[covered.clone()]);
            raw[covered.end..covered.end + 4].copy_from_slice(&edc.to_le_bytes());
            assert!(!edc_fails(&raw), "submode {:02X}", submode);
            raw[30] ^= 0x80;
            assert!(edc_fails(&raw), "submode {:02X}", submode);
        }

        // A formless Mode 2 sector whose data starts with 8 zero bytes
        // looks like a subheader with submode 0; its bytes at 2072 are data.
        let mut raw = [0x33u8; RAW_SECTOR];
        raw[..12].copy_from_slice(&SYNC);
        raw[15] = 2;
        raw[16..24].fill(0);
        assert!(!edc_fails(&raw), "formless Mode 2");
    }

    #[test]
    fn sectors_a_dumper_filled_with_zeros() {
        assert!(zero_filled(&[0; RAW_SECTOR]));
        // A sector of zero data still has its sync and header.
        assert!(!zero_filled(&mode1(0)));
        let mut raw = [0u8; RAW_SECTOR];
        raw[RAW_SECTOR - 1] = 1;
        assert!(!zero_filled(&raw));
    }

    /// A sector as redumper writes one it couldn't read into a dump
    /// (Redump's "generated sectors (0x55)"): sync, header, and 55h for
    /// the rest, EDC and ECC included.
    fn generated(mode: u8) -> [u8; RAW_SECTOR] {
        let mut raw = [0x55u8; RAW_SECTOR];
        raw[..12].copy_from_slice(&SYNC);
        raw[12..16].copy_from_slice(&[0x00, 0x05, 0x01, mode]);
        raw
    }

    #[test]
    fn sectors_redumper_couldnt_read() {
        // Copy protections such as CopyLok master a band of these; their
        // EDC fails in Mode 1 and in Mode 2, whose subheader of 55h says
        // Form 1.
        assert!(edc_fails(&generated(1)), "Mode 1");
        assert!(edc_fails(&generated(2)), "Mode 2");
        // The same sector of zeros, as redumper fills optional tracks,
        // has an EDC of 0 and reads.
        let mut zeros = generated(1);
        zeros[16..].fill(0);
        assert!(!edc_fails(&zeros));
    }
}
