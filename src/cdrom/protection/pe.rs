//! The parts of a Portable Executable on a disc that the protections'
//! marks are in: its section table, the data of a section, and the
//! overlay after the last section. Only what the marks need is read, so
//! opening an image reads a few sectors of each program it looks at.

use std::cell::RefCell;
use std::collections::HashMap;

/// Reads `len` bytes of a file from byte `at`, or fewer at its end.
pub type Read<'a> = dyn Fn(u64, usize) -> Option<Vec<u8>> + 'a;

/// The most of a section that a mark is looked for in. The marks are in
/// a protection's own sections or near their start, and a game's code
/// or resources can run to megabytes.
const SECTION_LIMIT: usize = 1 << 20;

pub use rust_dos_pe::Section;

/// A Portable Executable on the disc.
pub struct Program<'a> {
    /// Where it is on the disc ("SETUP.EXE", "GAME\\GAME.EXE").
    pub path: String,
    pub sections: Vec<Section>,
    /// Where the overlay starts: the byte after the last section's data.
    overlay: u64,
    read: Box<Read<'a>>,
    /// The sections' data read so far, as several marks look in one.
    cache: RefCell<HashMap<usize, Option<Vec<u8>>>>,
}

impl<'a> Program<'a> {
    /// The program at `path` whose bytes `read` gives, if it is a
    /// Portable Executable that `rust_dos_pe::Headers` reads. Only its
    /// headers are read here: the MS-DOS header, the PE file header, and
    /// then everything up to the end of the section table it describes.
    pub fn parse(path: &str, read: Box<Read<'a>>) -> Option<Self> {
        let dos = read(0, 64)?;
        if dos.get(..2)? != b"MZ" {
            return None;
        }
        let pe = u32::from_le_bytes(dos.get(0x3C..0x40)?.try_into().ok()?) as usize;
        // A file that ends inside the header reads short.
        let file = read(pe as u64, 24)?;
        if file.len() < 24 || &file[..4] != b"PE\0\0" {
            return None;
        }
        let count = u16::from_le_bytes([file[6], file[7]]) as usize;
        let optional = u16::from_le_bytes([file[20], file[21]]) as usize;
        // Windows loads at most 96 sections.
        if count > 96 {
            return None;
        }
        let headers = read(0, pe + 24 + optional + count * 40)?;
        let parsed = rust_dos_pe::Headers::parse(&headers).ok()?;
        let overlay = parsed
            .sections
            .iter()
            .map(|s| s.raw_offset as u64 + s.raw_size as u64)
            .max()
            .unwrap_or(0);
        Some(Program {
            path: path.to_string(),
            sections: parsed.sections,
            overlay,
            read,
            cache: RefCell::default(),
        })
    }

    /// The index of the first section named exactly `name`.
    pub fn section(&self, name: &str) -> Option<usize> {
        self.sections.iter().position(|s| s.name == name)
    }

    /// Whether a section's name starts with `prefix`.
    pub fn has_section_starting(&self, prefix: &str) -> bool {
        self.sections.iter().any(|s| s.name.starts_with(prefix))
    }

    /// The data of section `index`, up to `SECTION_LIMIT` bytes of it.
    pub fn data(&self, index: usize) -> Option<Vec<u8>> {
        let s = self.sections.get(index)?;
        if s.raw_size == 0 {
            return None;
        }
        let limit = (s.raw_size as usize).min(SECTION_LIMIT);
        self.cache
            .borrow_mut()
            .entry(index)
            .or_insert_with(|| (self.read)(s.raw_offset as u64, limit))
            .clone()
    }

    /// The first `len` bytes after the last section, if the file has any.
    pub fn overlay(&self, len: usize) -> Option<Vec<u8>> {
        (self.read)(self.overlay, len).filter(|d| !d.is_empty())
    }
}

/// Where `needle` first is in `hay`.
pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The runs of at least `min` printable ASCII characters in `data`, as a
/// strings tool finds text in a binary.
pub fn strings(data: &[u8], min: usize) -> Vec<String> {
    data.split(|b| !(0x20..0x7F).contains(b))
        .filter(|run| run.len() >= min)
        .map(|run| String::from_utf8_lossy(run).into_owned())
        .collect()
}

/// A Portable Executable with `sections`, each a name and its data, and
/// `overlay` after them.
#[cfg(test)]
pub(crate) fn test_program(sections: &[(&str, &[u8])], overlay: &[u8]) -> Vec<u8> {
    let mut builder = rust_dos_pe::Builder::exe(0x40_0000);
    for (name, data) in sections {
        builder.section(
            name,
            data,
            rust_dos_pe::SCN_INITIALIZED_DATA | rust_dos_pe::SCN_READ,
        );
    }
    let mut file = builder.build();
    file.extend_from_slice(overlay);
    file
}

/// `bytes` as a program at `path`.
#[cfg(test)]
pub(crate) fn in_memory(path: &str, bytes: Vec<u8>) -> Program<'static> {
    Program::parse(
        path,
        Box::new(move |at, len| {
            let at = (at as usize).min(bytes.len());
            Some(bytes[at..(at + len).min(bytes.len())].to_vec())
        }),
    )
    .expect("a Portable Executable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_and_overlay() {
        let file = test_program(&[(".text", b"code"), (".data", b"data")], b"AddD");
        let program = in_memory("GAME.EXE", file);
        let names: Vec<&str> = program.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, [".text", ".data"]);
        assert_eq!(&program.data(1).unwrap()[..4], b"data");
        assert_eq!(program.overlay(4).unwrap(), b"AddD");
        assert_eq!(program.section(".data"), Some(1));
        assert!(program.has_section_starting(".te"));
    }

    #[test]
    fn other_files_are_not_programs() {
        let read = |bytes: &'static [u8]| -> Box<Read<'static>> {
            Box::new(move |at, len| {
                let at = (at as usize).min(bytes.len());
                Some(bytes[at..(at + len).min(bytes.len())].to_vec())
            })
        };
        assert!(Program::parse("README.TXT", read(b"Hello")).is_none());
        // An MS-DOS program, with no PE header.
        let mut dos = vec![0u8; 64];
        dos[..2].copy_from_slice(b"MZ");
        let dos: &'static [u8] = Box::leak(dos.into_boxed_slice());
        assert!(Program::parse("GAME.EXE", read(dos)).is_none());
        // A file that ends inside the PE header.
        let mut cut = vec![0u8; 68];
        cut[..2].copy_from_slice(b"MZ");
        cut[0x3C..0x40].copy_from_slice(&64u32.to_le_bytes());
        cut[64..68].copy_from_slice(b"PE\0\0");
        let cut: &'static [u8] = Box::leak(cut.into_boxed_slice());
        assert!(Program::parse("GAME.EXE", read(cut)).is_none());
    }

    #[test]
    fn strings_of_a_binary() {
        assert_eq!(
            strings(b"\0\x01VOB ProtectCD 5\0ab\0", 4),
            ["VOB ProtectCD 5"]
        );
    }
}
