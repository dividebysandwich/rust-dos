//! 7z archives for `?zip=` and for archives dropped on the page: their
//! files, decoded here with the program's own reader
//! (`rust_dos::archive::sevenz`), for the page to use as it uses a zip's
//! (web/www/zip.js `unzip`).

use std::io::Cursor;

use rust_dos::archive::sevenz::SevenZ;
use wasm_bindgen::prelude::*;

/// A file of the archive: its path (`/`-separated), the time it was
/// changed in milliseconds since 1970 (NaN if the archive has none), its
/// CRC-32 and its contents, until the page takes them.
struct File {
    path: String,
    modified: f64,
    crc: u32,
    data: Vec<u8>,
}

/// The files of a 7z archive, in the archive's order, and the folders it
/// lists.
#[wasm_bindgen]
pub struct SevenZFiles {
    files: Vec<File>,
    folders: Vec<String>,
}

#[wasm_bindgen]
impl SevenZFiles {
    /// The paths of the folders the archive lists, each with a `/` at the
    /// end, as a zip lists them.
    pub fn folders(&self) -> Vec<String> {
        self.folders.clone()
    }

    pub fn count(&self) -> u32 {
        self.files.len() as u32
    }

    pub fn path(&self, i: u32) -> String {
        self.files[i as usize].path.clone()
    }

    pub fn modified(&self, i: u32) -> f64 {
        self.files[i as usize].modified
    }

    pub fn crc(&self, i: u32) -> u32 {
        self.files[i as usize].crc
    }

    /// The file's contents, which it then no longer holds. Until the page
    /// has taken them all, the emulator's memory holds the archive and
    /// every file of it.
    pub fn take(&mut self, i: u32) -> Vec<u8> {
        std::mem::take(&mut self.files[i as usize].data)
    }
}

/// The most that the archive and its files may take together in the
/// emulator's memory, which has 4 GB at most and holds the emulated PC as
/// well. A damaged header's sizes are refused here too, before memory is
/// asked for them.
const MEMORY_BYTES: u64 = 3 << 30;

/// Decode the 7z archive `bytes` whole: each block once, as a solid block
/// can only be read from its start.
#[wasm_bindgen]
pub fn un7z(bytes: &[u8]) -> Result<SevenZFiles, JsError> {
    read(bytes).map_err(|e| JsError::new(&e))
}

fn read(bytes: &[u8]) -> Result<SevenZFiles, String> {
    read_within(bytes, MEMORY_BYTES)
}

/// `read`, for an archive and files of at most `limit` bytes together.
fn read_within(bytes: &[u8], limit: u64) -> Result<SevenZFiles, String> {
    let mut source = Cursor::new(bytes);
    let archive = SevenZ::read(&mut source)?;
    let entries = archive.entries();
    let unpacked = entries
        .iter()
        .map(|e| e.size)
        .fold(0u64, u64::saturating_add);
    if unpacked.saturating_add(bytes.len() as u64) > limit {
        return Err(format!(
            "it unpacks to {} MB, more than the browser can hold beside it",
            unpacked >> 20
        ));
    }
    let mut data: Vec<Option<Vec<u8>>> = vec![None; entries.len()];
    let mut blocks: Vec<usize> = entries.iter().filter_map(|e| e.block).collect();
    blocks.sort_unstable();
    blocks.dedup();
    for block in blocks {
        for (i, contents) in archive.read_block(&mut source, block)? {
            if entries[i].size != contents.len() as u64 {
                return Err(format!("{} is damaged", entries[i].name));
            }
            data[i] = Some(contents);
        }
    }
    let folders = entries
        .iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| format!("{}/", entry.name.trim_end_matches('/')))
        .collect();
    let files = entries
        .into_iter()
        .zip(data)
        .filter(|(entry, _)| !entry.is_dir)
        .map(|(entry, data)| {
            let data = data.unwrap_or_default();
            let modified = entry
                .modified
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(f64::NAN, |d| d.as_millis() as f64);
            File {
                crc: crc32fast::hash(&data),
                path: entry.name,
                modified,
                data,
            }
        })
        .collect();
    Ok(SevenZFiles { files, folders })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};

    /// A solid 7z archive of a folder and `files` (name, contents).
    fn sevenz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        writer
            .push_archive_entry::<&[u8]>(ArchiveEntry::new_directory("GAME"), None)
            .unwrap();
        let entries = files
            .iter()
            .map(|(name, _)| ArchiveEntry::new_file(name))
            .collect();
        let readers = files
            .iter()
            .map(|(_, data)| SourceReader::new(*data))
            .collect();
        writer.push_archive_entries(entries, readers).unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn a_7z_gives_its_files_without_folders() {
        let cue = b"FILE \"GAME.BIN\" BINARY\r\n";
        let bytes = sevenz(&[
            ("GAME/GAME.CUE", cue),
            ("GAME/GAME.BIN", &[7; 5000]),
            ("GAME/EMPTY.TXT", b""),
        ]);
        let mut files = read(&bytes).unwrap();
        let listed: Vec<String> = (0..files.count()).map(|i| files.path(i)).collect();
        assert_eq!(listed, ["GAME/GAME.CUE", "GAME/GAME.BIN", "GAME/EMPTY.TXT"]);
        assert_eq!(files.folders(), ["GAME/"]);
        assert_eq!(files.crc(0), crc32fast::hash(cue));
        assert_eq!(files.take(1), vec![7; 5000]);
        assert!(
            files.take(1).is_empty(),
            "the contents are handed over once"
        );
        assert!(files.take(2).is_empty());
    }

    #[test]
    fn what_isnt_a_7z_is_refused() {
        let mut zip = b"PK\x03\x04".to_vec();
        zip.resize(64, 0);
        assert!(read(&zip).is_err());
        let bytes = sevenz(&[("GAME/A.TXT", &[1; 4000])]);
        assert!(
            read(&bytes[..bytes.len() - 10]).is_err(),
            "a cut archive is refused"
        );
        let size = bytes.len() as u64 + 4000;
        assert!(read_within(&bytes, size).is_ok());
        assert!(
            read_within(&bytes, size - 1).is_err(),
            "files that don't fit beside the archive are refused"
        );
    }
}
