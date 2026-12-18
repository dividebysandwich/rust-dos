//! Microsoft cabinet files (`MSCF`), as SETUPAPI's SetupIterateCabinetA
//! reads them for DirectX 9.0c's DSETUP32.DLL (setupapi.rs): the header,
//! its folders and files, and a folder's data, stored or compressed with
//! MSZIP. Quantum and LZX, the other two methods, fail with
//! `Error::Method`; DirectX 9.0c's 43 cabinets for 32-bit Windows are
//! all MSZIP.
//!
//! A cabinet starts with its header: the cabinet's size and where its
//! files' entries are, its numbers of folders and files, flags (1, a
//! cabinet comes before it, and the header names it and its disk; 2, one
//! comes after it, named the same way; 4, the header, each folder and
//! each data block have reserved areas of the sizes the header gives),
//! the set's id and the cabinet's place in the set. Each folder gives
//! where its first data block is, its number of blocks and its method.
//! Each file gives its size, where it starts in its folder's data once
//! that is expanded, its folder, its DOS date, time and attributes, and
//! its name. A data block gives its checksum, its size in the cabinet and
//! expanded. In MSZIP each block is `CK` and a deflate stream of at most
//! 32 KB, which can refer back to the 32 KB before it in the folder.
//!
//! A file whose folder number is FFFDh to FFFFh is continued from the
//! cabinet before or in the one after. This reader leaves those out
//! (`Cabinet::files` has only the others, `Cabinet::continued` counts
//! them), and expands a folder only up to a block that goes on in the
//! next cabinet, as no other cabinet of a set is opened (#4593). A
//! folder that goes on from the cabinet before can't be expanded.

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};

/// What can be wrong with a cabinet.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    /// It doesn't start with `MSCF`, or its header, a folder or a file
    /// runs past its end.
    NotCabinet,
    /// A data block runs past the end, or doesn't expand to its size.
    Data,
    /// A folder's compression isn't stored or MSZIP.
    Method,
}

/// A cabinet's header, folders and files.
#[derive(Debug, Default, Clone)]
pub struct Cabinet {
    pub set_id: u16,
    pub index: u16,
    /// The next cabinet of the set and its disk, from the header, or "".
    pub next_cabinet: String,
    pub next_disk: String,
    pub folders: Vec<Folder>,
    pub files: Vec<Member>,
    /// The files left out, as they go on from or into another cabinet.
    pub continued: usize,
    /// The size of each data block's reserved area.
    data_reserve: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Folder {
    /// Where its first data block is, and its number of blocks.
    pub first_block: u32,
    pub blocks: u16,
    /// Its compression: 0 stored, 1 MSZIP, 2 Quantum, 3 LZX, in the low
    /// four bits.
    pub method: u16,
}

#[derive(Debug, Default, Clone)]
pub struct Member {
    pub name: String,
    pub size: u32,
    /// Where it starts in its folder's expanded data.
    pub offset: u32,
    pub folder: u16,
    pub date: u16,
    pub time: u16,
    pub attributes: u16,
}

fn u8_at(b: &[u8], at: usize) -> Result<u8, Error> {
    b.get(at).copied().ok_or(Error::NotCabinet)
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, Error> {
    let bytes = b.get(at..at + 2).ok_or(Error::NotCabinet)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, Error> {
    let bytes = b.get(at..at + 4).ok_or(Error::NotCabinet)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The zero-ended name at `at`, as code page bytes made text, and where
/// it ends.
fn name_at(b: &[u8], at: usize) -> Result<(String, usize), Error> {
    let rest = b.get(at..).ok_or(Error::NotCabinet)?;
    let len = rest.iter().position(|&c| c == 0).ok_or(Error::NotCabinet)?;
    Ok((crate::dosstr::from_bytes(&rest[..len]), at + len + 1))
}

const PREV_CABINET: u16 = 1;
const NEXT_CABINET: u16 = 2;
const RESERVE_PRESENT: u16 = 4;
/// The folder numbers of files continued from or into another cabinet.
const CONTINUED: u16 = 0xFFFD;

pub const STORED: u16 = 0;
pub const MSZIP: u16 = 1;

impl Cabinet {
    /// Read the header, folders and files of the cabinet `b`.
    pub fn parse(b: &[u8]) -> Result<Cabinet, Error> {
        if !b.starts_with(b"MSCF") {
            return Err(Error::NotCabinet);
        }
        let files_at = u32_at(b, 16)? as usize;
        let folders = u16_at(b, 26)?;
        let files = u16_at(b, 28)?;
        let flags = u16_at(b, 30)?;
        let mut cab = Cabinet {
            set_id: u16_at(b, 32)?,
            index: u16_at(b, 34)?,
            ..Cabinet::default()
        };
        let mut at = 36;
        let mut folder_reserve = 0;
        if flags & RESERVE_PRESENT != 0 {
            let header_reserve = u16_at(b, 36)? as usize;
            folder_reserve = u8_at(b, 38)? as usize;
            cab.data_reserve = u8_at(b, 39)? as usize;
            at = 40 + header_reserve;
        }
        if flags & PREV_CABINET != 0 {
            at = name_at(b, at)?.1;
            at = name_at(b, at)?.1;
        }
        if flags & NEXT_CABINET != 0 {
            let (name, end) = name_at(b, at)?;
            let (disk, end) = name_at(b, end)?;
            (cab.next_cabinet, cab.next_disk, at) = (name, disk, end);
        }
        for _ in 0..folders {
            cab.folders.push(Folder {
                first_block: u32_at(b, at)?,
                blocks: u16_at(b, at + 4)?,
                method: u16_at(b, at + 6)?,
            });
            at += 8 + folder_reserve;
        }
        let mut at = files_at;
        for _ in 0..files {
            let (name, end) = name_at(b, at + 16)?;
            let member = Member {
                size: u32_at(b, at)?,
                offset: u32_at(b, at + 4)?,
                folder: u16_at(b, at + 8)?,
                date: u16_at(b, at + 10)?,
                time: u16_at(b, at + 12)?,
                attributes: u16_at(b, at + 14)?,
                name,
            };
            at = end;
            if member.folder < CONTINUED {
                cab.files.push(member);
            } else {
                cab.continued += 1;
            }
        }
        Ok(cab)
    }

    /// The expanded data of the folder `index` of the cabinet `b`.
    pub fn folder_data(&self, b: &[u8], index: usize) -> Result<Vec<u8>, Error> {
        let folder = self.folders.get(index).ok_or(Error::NotCabinet)?;
        let method = folder.method & 0x0F;
        if method != STORED && method != MSZIP {
            return Err(Error::Method);
        }
        let mut out = Vec::new();
        let mut at = folder.first_block as usize;
        for _ in 0..folder.blocks {
            let packed = u16_at(b, at + 4).map_err(|_| Error::Data)? as usize;
            let size = u16_at(b, at + 6).map_err(|_| Error::Data)? as usize;
            let start = at + 8 + self.data_reserve;
            let data = b.get(start..start + packed).ok_or(Error::Data)?;
            // A block's checksum, if it has one, is over its data, then
            // its two sizes; Windows 98 SE refused a block whose
            // checksum was wrong.
            let stored = u32_at(b, at).map_err(|_| Error::Data)?;
            if stored != 0 && checksum(&b[at + 4..at + 8], checksum(data, 0)) != stored {
                return Err(Error::Data);
            }
            at = start + packed;
            // The first part of a block that the next cabinet ends.
            if size == 0 {
                break;
            }
            if method == STORED {
                if packed != size {
                    return Err(Error::Data);
                }
                out.extend_from_slice(data);
            } else {
                inflate_block(&mut out, data, size)?;
            }
        }
        Ok(out)
    }
}

/// MS-CAB's checksum of `bytes`, from `seed`: the XOR of their
/// little-endian 32-bit words, and of the last one to three bytes taken
/// as a number with the first of them highest.
fn checksum(bytes: &[u8], seed: u32) -> u32 {
    let (words, rest) = bytes.as_chunks::<4>();
    let sum = words.iter().fold(seed, |a, w| a ^ u32::from_le_bytes(*w));
    sum ^ rest.iter().fold(0u32, |a, &b| a << 8 | b as u32)
}

/// The window of earlier data a block of MSZIP can refer back to.
const WINDOW: usize = 32 * 1024;

/// Expand an MSZIP block, `CK` and a deflate stream of `size` bytes once
/// expanded, onto the end of `out`, whose last 32 KB it can refer to.
fn inflate_block(out: &mut Vec<u8>, data: &[u8], size: usize) -> Result<(), Error> {
    let stream = data.strip_prefix(b"CK").ok_or(Error::Data)?;
    let history = out.len().saturating_sub(WINDOW);
    let mut buffer = out[history..].to_vec();
    let start = buffer.len();
    buffer.resize(start + size, 0);
    let mut state = DecompressorOxide::new();
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let (status, _, written) = decompress(&mut state, stream, &mut buffer, start, flags);
    if status != TINFLStatus::Done || written != size {
        return Err(Error::Data);
    }
    out.extend_from_slice(&buffer[start..]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The array `name` of the probe's cabs.h, the cabinets Windows 98 SE
    /// extracted in fixtures/probe-setupapi-cabinet.
    fn probe_cabinet(name: &str) -> Vec<u8> {
        let header = include_str!("../../fixtures/probe-setupapi-cabinet/cabs.h");
        let start = header.find(&format!("{name}[")).expect("the array");
        let body = &header[start..];
        let body = &body[body.find('{').unwrap() + 1..body.find("};").unwrap()];
        body.split(',')
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(|b| u8::from_str_radix(b.trim_start_matches("0x"), 16).unwrap())
            .collect()
    }

    /// A `#define` of cabs.h, a size or a sum.
    fn probe_value(name: &str) -> u32 {
        let header = include_str!("../../fixtures/probe-setupapi-cabinet/cabs.h");
        let line = header
            .lines()
            .find(|l| l.starts_with(&format!("#define {name} ")))
            .unwrap();
        let value = line.rsplit(' ').next().unwrap().trim_end_matches("UL");
        match value.strip_prefix("0x") {
            Some(hex) => u32::from_str_radix(hex, 16).unwrap(),
            None => value.parse().unwrap(),
        }
    }

    fn sum(bytes: &[u8]) -> u32 {
        bytes.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32))
    }

    /// The MSZIP cabinet's big file takes four blocks, which refer back
    /// across their ends: each file comes out whole, as Windows 98 SE
    /// extracted it.
    #[test]
    fn mszip_folders_expand_across_blocks() {
        let bytes = probe_cabinet("zip_cab");
        let cab = Cabinet::parse(&bytes).unwrap();
        assert_eq!(cab.folders.len(), 1);
        assert_eq!(cab.folders[0].method, MSZIP);
        assert!(cab.folders[0].blocks > 1);
        let names: Vec<&str> = cab.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["SMALL.TXT", "BIG.TXT"]);
        let data = cab.folder_data(&bytes, 0).unwrap();
        for (file, size, check) in [(0, "SMALL_SIZE", "SMALL_SUM"), (1, "BIG_SIZE", "BIG_SUM")] {
            let m = &cab.files[file];
            let got = &data[m.offset as usize..(m.offset + m.size) as usize];
            assert_eq!(got.len() as u32, probe_value(size));
            assert_eq!(sum(got), probe_value(check));
        }
        assert_eq!((cab.files[0].date, cab.files[0].time), (0x5D92, 0x8B12));
    }

    #[test]
    fn stored_folders_are_copied() {
        let bytes = probe_cabinet("stored_cab");
        let cab = Cabinet::parse(&bytes).unwrap();
        let data = cab.folder_data(&bytes, 0).unwrap();
        assert_eq!(sum(&data), probe_value("SMALL_SUM"));
    }

    #[test]
    fn damage_and_other_files_are_errors() {
        assert_eq!(
            Cabinet::parse(b"[Version]\r\n").unwrap_err(),
            Error::NotCabinet
        );
        let mut bytes = probe_cabinet("zip_cab");
        let cab = Cabinet::parse(&bytes).unwrap();
        let first = cab.folders[0].first_block as usize;
        // The first block's stream, past its `CK`.
        bytes[first + 8 + 2] ^= 0xFF;
        assert!(cab.folder_data(&bytes, 0).is_err());
        // A block's checksum changed, as the probe's CHECK.CAB.
        let mut check = probe_cabinet("zip_cab");
        check[first] ^= 0x5A;
        assert_eq!(cab.folder_data(&check, 0).unwrap_err(), Error::Data);
        let mut lzx = probe_cabinet("zip_cab");
        let folder_at = 36;
        lzx[folder_at + 6] = 3;
        let cab = Cabinet::parse(&lzx).unwrap();
        assert_eq!(cab.folder_data(&lzx, 0).unwrap_err(), Error::Method);
        // The probe's LZX cabinet, which Windows 98 SE didn't expand
        // either.
        let lzx = probe_cabinet("lzx_cab");
        let cab = Cabinet::parse(&lzx).unwrap();
        assert_eq!(cab.folder_data(&lzx, 0).unwrap_err(), Error::Method);
    }
}
