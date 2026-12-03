//! Reading parts of host files into the host's file cache before the
//! guest asks for them, for the views of file mappings
//! (`DiskController::warm_host_file`). One thread reads them all, in the
//! order they were asked for: a thread for each file would have the disk
//! take turns between them, a seek at each turn, and keep more reads
//! queued ahead of the emulation's own.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The unit that is read ahead and kept track of: each chunk of a file is
/// read ahead once.
const CHUNK: u64 = 1 << 20;

/// The chunks of each file read ahead so far, by the path its `FileId`
/// has. Nothing the guest sees: save states don't keep it.
#[derive(Default)]
pub(super) struct ReadAhead {
    read: HashMap<PathBuf, BTreeSet<u64>>,
}

impl ReadAhead {
    /// The parts of the `len` bytes at `offset` of the file `path` that
    /// weren't read ahead yet, as (offset, length) in whole chunks, which
    /// count as read ahead from now on.
    pub(super) fn take(&mut self, path: &Path, offset: u64, len: u64) -> Vec<(u64, u64)> {
        if len == 0 {
            return Vec::new();
        }
        let first = offset / CHUNK;
        let last = offset.saturating_add(len - 1) / CHUNK;
        let read = self.read.entry(path.to_path_buf()).or_default();
        let mut parts: Vec<(u64, u64)> = Vec::new();
        for chunk in first..=last {
            if !read.insert(chunk) {
                continue;
            }
            match parts.last_mut() {
                Some((start, len)) if *start + *len == chunk * CHUNK => *len += CHUNK,
                _ => parts.push((chunk * CHUNK, CHUNK)),
            }
        }
        parts
    }
}

/// Have the reading thread read `parts` of the host file `path`, which
/// `std::fs` opens with a handle of its own.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read(path: PathBuf, parts: Vec<(u64, u64)>) {
    use std::sync::OnceLock;
    use std::sync::mpsc::{Sender, channel};
    type Job = (PathBuf, Vec<(u64, u64)>);
    static QUEUE: OnceLock<Option<Sender<Job>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (send, receive) = channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("view read-ahead".into())
            .spawn(move || {
                let mut buffer = vec![0u8; CHUNK as usize];
                for (path, parts) in receive {
                    read_parts(&path, &parts, &mut buffer);
                }
            });
        thread.ok().map(|_| send)
    });
    if let Some(queue) = queue {
        let _ = queue.send((path, parts));
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn read(_path: PathBuf, _parts: Vec<(u64, u64)>) {}

/// Read `parts` of the file `path` into nothing, up to its end.
#[cfg(not(target_arch = "wasm32"))]
fn read_parts(path: &Path, parts: &[(u64, u64)], buffer: &mut [u8]) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return;
    };
    for &(offset, len) in parts {
        if file.seek(SeekFrom::Start(offset)).is_err() {
            return;
        }
        let mut left = len;
        while left > 0 {
            let want = left.min(buffer.len() as u64) as usize;
            match file.read(&mut buffer[..want]) {
                Ok(0) | Err(_) => return,
                Ok(n) => left -= n as u64,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_chunk_is_read_ahead_once() {
        let mut ahead = ReadAhead::default();
        let path = Path::new("GRAPHICS.DRS");
        // A view of 64 KB in the second chunk reads that chunk.
        assert_eq!(
            ahead.take(path, CHUNK + 0x1_0000, 0x1_0000),
            [(CHUNK, CHUNK)]
        );
        // A view of the whole file later reads the chunks around it, in
        // runs.
        assert_eq!(
            ahead.take(path, 0, 4 * CHUNK),
            [(0, CHUNK), (2 * CHUNK, 2 * CHUNK)]
        );
        assert_eq!(ahead.take(path, 0, 4 * CHUNK), []);
        // Another file has chunks of its own.
        assert_eq!(ahead.take(Path::new("SOUNDS.DRS"), 0, 1), [(0, CHUNK)]);
        assert_eq!(ahead.take(path, 5 * CHUNK, 0), []);
    }
}
