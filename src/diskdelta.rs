//! A disk image's changes kept in a file of their own (`.rdelta`), which
//! leaves the image as it is: what the machine writes goes to the delta
//! file, a `BLOCK` at a time, and the blocks it never wrote are read from
//! the image below. One image can so be under many deltas, a Windows 95
//! install under each game's, and an image in an archive is written to
//! without copying all of it out first.
//!
//! The file: a header sector (`MAGIC`, the version, the block size, the
//! image's size and what it begins and ends with, hashed, and the image's
//! path where it fits, for messages), the block map (for each block of the
//! image, a little-endian u32: 0 for the image's, or the number from 1 of
//! the block in the file), then the blocks in the order they were first
//! written. A block goes in before its entry in the map, so a file cut
//! short where it was being written loses that write and nothing else.
//!
//! A copy of the file (`Delta::snapshot_to`) is the disk as it was then,
//! for a save state of a system booted from it, and `Delta::restore` takes
//! the disk back to one.

use crate::beside::Opening;
use crate::diskimage::{Chs, ImageFile};
use crate::host_guard::leads_to_other_share;
use crate::hostfs::{self, File, OpenOptions};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const BLOCK: usize = 64 << 10;
const MAGIC: &[u8; 8] = b"RDOSDLTA";
const VERSION: u32 = 1;
const HEADER: u64 = 512;
/// How much of the image's start and end the hash in the header covers.
const HASHED_START: u64 = 1 << 20;
const HASHED_END: u64 = 64 << 10;
/// Where the header has the image's path: its length in bytes (a u16; 0
/// for none, as in files from before it was there), then its UTF-8.
const BASE_PATH: usize = 56;
/// Where the header has the delta file's own number, 16 random bytes that
/// it and its snapshots share and no other delta file has (0 for none, as
/// in files from before it was there, whose path may reach into it).
const TAG: usize = 487;
/// Where the header has a byte that isn't 0 while `commit` writes the
/// changes into the image.
const COMMITTING: usize = 503;
/// Where the header has the image file's modification time when the
/// delta file was made, in nanoseconds since 1970 (a u64; 0 for none, as
/// in files from before it was there).
const BASE_MODIFIED: usize = 504;

/// Why a delta file can't be opened: it is another disk's changes (or no
/// changes at all), or something else went wrong.
enum Mismatch {
    Changes(String),
    Other(String),
}

pub struct Delta {
    base: ImageFile,
    base_path: PathBuf,
    /// The image file's modification time, if the host tells it: nothing
    /// writes the image while a delta is over it, so another time means
    /// another program wrote it.
    base_modified: Option<u64>,
    len: u64,
    path: PathBuf,
    /// What tells the image the delta was made over from another: its
    /// size, start and end, hashed.
    id: [u8; 32],
    /// The file, once there is one: it is made at the first write.
    file: RefCell<Option<File>>,
    writable: bool,
    /// The number in its header (`TAG`), given with the first snapshot.
    tag: Cell<[u8; 16]>,
    /// The snapshot that has the same contents (`has_contents_of`), until
    /// `restore`.
    same_as: RefCell<Option<PathBuf>>,
    map: RefCell<Vec<u32>>,
    /// The blocks in the file.
    blocks: Cell<u32>,
}

thread_local! {
    /// What `Delta::open` did that the user should hear of, for the
    /// drive's mount to tell (`take_notes`).
    static NOTES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// What opening deltas did since this was last called: the deltas set
/// aside, as they were of another disk, and what `note` was told.
pub fn take_notes() -> Vec<String> {
    NOTES.with(|notes| std::mem::take(&mut *notes.borrow_mut()))
}

/// Have the drive's mount tell `note` (`take_notes`).
pub fn note(note: String) {
    NOTES.with(|notes| notes.borrow_mut().push(note));
}

/// The modification time of the file at `path`, in nanoseconds since 1970,
/// if the host tells it.
fn modified(path: &Path) -> Option<u64> {
    let time = hostfs::metadata(path).ok()?.modified?;
    let nanos = time.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    u64::try_from(nanos).ok().filter(|&n| n != 0)
}

fn error(path: &Path, e: std::io::Error) -> String {
    format!("{}: {}", path.display(), e)
}

fn read_exact_at(mut file: &File, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(buf)
}

fn write_all_at(mut file: &File, at: u64, data: &[u8]) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(at))?;
    file.write_all(data)
}

#[allow(clippy::len_without_is_empty)]
impl Delta {
    /// The image `base` under the delta file `path`, which is made at the
    /// first write if it isn't there. A delta made over another image, or
    /// over this one since changed (a game's package, or the system it
    /// runs in, put in anew), is set aside beside it as
    /// `<name>.stale-<time>`, and the disk starts as the image has it; read
    /// only, it is refused.
    pub fn open(base: &Path, path: &Path, read_only: bool) -> Result<Delta, String> {
        match Self::open_as_is(base, path, read_only) {
            Err(Mismatch::Other(e)) => Err(e),
            Err(Mismatch::Changes(e)) if read_only => Err(e),
            Err(Mismatch::Changes(e)) => {
                let time = crate::hosttime::now().format("%Y%m%d-%H%M%S");
                // Two in one second don't get one name.
                let mut names = (1..=MOST_PLACES).map(|n| match n {
                    1 => with_suffix(path, &format!(".stale-{time}")),
                    _ => with_suffix(path, &format!(".stale-{time}-{n}")),
                });
                let aside = names.find(|name| !hostfs::exists(name));
                let aside = aside.ok_or_else(|| format!("{e} (and it can't be set aside)"))?;
                hostfs::rename(path, &aside).map_err(|io| format!("{} (and it can't be set aside: {})", e, io))?;
                NOTES.with(|notes| notes.borrow_mut().push(format!("{}; it is set aside as {}", e, aside.display())));
                Self::open_as_is(base, path, read_only).map_err(Mismatch::into_message)
            }
            Ok(delta) => Ok(delta),
        }
    }

    fn open_as_is(base: &Path, path: &Path, read_only: bool) -> Result<Delta, Mismatch> {
        let other = Mismatch::Other;
        let base_file = File::open(base).map_err(|e| other(error(base, e)))?;
        let base_file = ImageFile::new(base_file, base).map_err(|e| other(format!("{}: {}", base.display(), e)))?;
        let len = base_file.len().map_err(|e| other(error(base, e)))?;
        let id = identity(&base_file, len).map_err(|e| other(error(base, e)))?;
        let blocks_in_image = len.div_ceil(BLOCK as u64) as usize;
        let mut delta = Delta {
            base: base_file,
            base_path: base.to_path_buf(),
            base_modified: modified(base),
            len,
            path: path.to_path_buf(),
            id,
            file: RefCell::new(None),
            writable: !read_only,
            tag: Cell::default(),
            same_as: RefCell::default(),
            map: RefCell::new(vec![0; blocks_in_image]),
            blocks: Cell::new(0),
        };
        if hostfs::is_file(path) {
            let file = match read_only {
                true => File::open(path),
                false => OpenOptions::new().read(true).write(true).open(path),
            }
            .or_else(|_| {
                delta.writable = false;
                File::open(path)
            })
            .map_err(|e| other(error(path, e)))?;
            delta.load(&file)?;
            delta.tag.set(tag_of(&file).unwrap_or_default());
            *delta.file.borrow_mut() = Some(file);
        }
        Ok(delta)
    }

    /// Whether the delta holds no changes, and there is no file of another
    /// run that would.
    pub fn is_empty(&self) -> bool {
        self.blocks.get() == 0 && (self.file.borrow().is_some() || !hostfs::is_file(&self.path))
    }

    /// Whether `snapshot` was taken of this delta file, wherever it was
    /// then.
    pub fn is_of(&self, snapshot: &Path) -> bool {
        let tag = File::open(snapshot).ok().and_then(|file| tag_of(&file));
        tag.is_some_and(|tag| tag == self.tag.get())
    }

    /// Whether the delta file `file`, at `path`, is of this image, and if
    /// it isn't, why.
    fn check_header(&self, file: &File, path: &Path) -> Result<(), Mismatch> {
        let mut header = [0u8; HEADER as usize];
        read_exact_at(file, 0, &mut header).map_err(|e| Mismatch::Changes(error(path, e)))?;
        let u32_at = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        if &header[..8] != MAGIC || u32_at(8) != VERSION || u32_at(12) as usize != BLOCK {
            return Err(Mismatch::Changes(format!(
                "{} is not a disk image's changes",
                path.display()
            )));
        }
        // Before the image is compared: a commit cut short has written
        // some of the changes into it.
        if header[COMMITTING] != 0 {
            // A delta file in an overlay folder is named to the command.
            let elsewhere = match path == beside(&self.base_path) {
                true => String::new(),
                false => format!(" --delta {}", path.display()),
            };
            return Err(Mismatch::Other(format!(
                "{} was being committed into {} and the commit didn't finish: commit it again \
                 (rust-dos commit {}{})",
                path.display(),
                self.base_path.display(),
                self.base_path.display(),
                elsewhere
            )));
        }
        let len = u64::from_le_bytes(header[16..24].try_into().unwrap());
        if len != self.len || header[24..56] != self.id {
            let made_over = match header_base_path(&header) {
                Some(made) if Path::new(&made) != self.base_path => {
                    format!(" (they were made over {})", made)
                }
                _ => String::new(),
            };
            return Err(Mismatch::Changes(format!(
                "{} holds the changes of another disk than {}{}, or of the disk before it changed",
                path.display(),
                self.base_path.display(),
                made_over
            )));
        }
        let made = u64::from_le_bytes(header[BASE_MODIFIED..BASE_MODIFIED + 8].try_into().unwrap());
        if made != 0 && self.base_modified.is_some_and(|now| now != made) {
            return Err(Mismatch::Changes(format!(
                "{} was written since {} was made over it (by another program, with -inplace, \
                 or by COMMIT; a copy of the image must keep its modification time), so the \
                 changes no longer fit it",
                self.base_path.display(),
                path.display()
            )));
        }
        Ok(())
    }

    /// The header and map of `file`, if it is a delta over this image.
    fn load(&self, file: &File) -> Result<(), Mismatch> {
        let other = Mismatch::Other;
        self.check_header(file, &self.path)?;
        let mut raw = vec![0u8; self.map.borrow().len() * 4];
        read_exact_at(file, HEADER, &mut raw).map_err(|e| other(error(&self.path, e)))?;
        let file_len = file.len().map_err(|e| other(error(&self.path, e)))?;
        let data = self.data_start();
        let mut map = self.map.borrow_mut();
        map.fill(0);
        let mut blocks = 0;
        let mut lost = Vec::new();
        for (index, (entry, bytes)) in map.iter_mut().zip(raw.as_chunks::<4>().0).enumerate() {
            let n = u32::from_le_bytes(*bytes);
            // A block past the end of the file was being written when it
            // was cut short.
            if n != 0 && data + n as u64 * BLOCK as u64 <= file_len {
                *entry = n;
                blocks = blocks.max(n);
            } else if n != 0 {
                lost.push(index);
            }
        }
        // Out of the map, or the block's number would be another's too
        // once it is given out again.
        if self.writable {
            for index in lost {
                write_all_at(file, HEADER + index as u64 * 4, &[0; 4]).map_err(|e| other(error(&self.path, e)))?;
            }
        }
        self.blocks.set(blocks);
        Ok(())
    }

    /// Where the blocks start in the file: after the header and the map,
    /// on a sector.
    fn data_start(&self) -> u64 {
        HEADER + (self.map.borrow().len() as u64 * 4).next_multiple_of(512)
    }

    /// The geometry the image file states, if it states one.
    pub fn base_geometry(&self) -> Option<Chs> {
        self.base.geometry()
    }

    /// The floppy geometry the image file states, if it states one.
    pub fn base_floppy_geometry(&self) -> Option<Chs> {
        self.base.floppy_geometry()
    }

    /// The image's size.
    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether writes can go to the delta file.
    pub fn writable(&self) -> bool {
        self.writable
    }

    /// The blocks written so far.
    pub fn blocks(&self) -> u32 {
        self.blocks.get()
    }

    pub fn read_at(&self, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
        if at.checked_add(buf.len() as u64).is_none_or(|end| end > self.len) {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let map = self.map.borrow();
        let file = self.file.borrow();
        let data = self.data_start();
        let mut done = 0;
        while done < buf.len() {
            let pos = at + done as u64;
            let (index, offset) = ((pos / BLOCK as u64) as usize, (pos % BLOCK as u64) as usize);
            let n = (BLOCK - offset).min(buf.len() - done);
            let part = &mut buf[done..done + n];
            match (map[index], file.as_ref()) {
                (0, _) | (_, None) => self.base.read_at(pos, part)?,
                (block, Some(file)) => read_exact_at(file, data + (block as u64 - 1) * BLOCK as u64 + offset as u64, part)?,
            }
            done += n;
        }
        Ok(())
    }

    pub fn write_at(&self, at: u64, data: &[u8]) -> std::io::Result<()> {
        if !self.writable {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        if at.checked_add(data.len() as u64).is_none_or(|end| end > self.len) {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        self.make_file()?;
        let start = self.data_start();
        let mut done = 0;
        while done < data.len() {
            let pos = at + done as u64;
            let (index, offset) = ((pos / BLOCK as u64) as usize, (pos % BLOCK as u64) as usize);
            let n = (BLOCK - offset).min(data.len() - done);
            let block = self.block_for(index, n == BLOCK)?;
            let file = self.file.borrow();
            let file = file.as_ref().expect("made");
            write_all_at(file, start + (block as u64 - 1) * BLOCK as u64 + offset as u64, &data[done..done + n])?;
            done += n;
        }
        Ok(())
    }

    /// The number of block `index` in the file, put there with what the
    /// image has unless all of it is about to be written over.
    fn block_for(&self, index: usize, whole: bool) -> std::io::Result<u32> {
        let block = self.map.borrow()[index];
        if block != 0 {
            return Ok(block);
        }
        let mut contents = vec![0u8; BLOCK];
        if !whole {
            let at = index as u64 * BLOCK as u64;
            let n = (self.len - at).min(BLOCK as u64) as usize;
            self.base.read_at(at, &mut contents[..n])?;
        }
        let block = self.blocks.get() + 1;
        let file = self.file.borrow();
        let file = file.as_ref().expect("made");
        write_all_at(file, self.data_start() + (block as u64 - 1) * BLOCK as u64, &contents)?;
        write_all_at(file, HEADER + index as u64 * 4, &block.to_le_bytes())?;
        self.map.borrow_mut()[index] = block;
        self.blocks.set(block);
        Ok(block)
    }

    /// The delta file, with its header and an empty map, if there is none
    /// yet.
    fn make_file(&self) -> std::io::Result<()> {
        if self.file.borrow().is_some() {
            return Ok(());
        }
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            hostfs::create_dir_all(dir)?;
        }
        // Not truncated: a delta file there now was made since the disk
        // was opened (by another run that mounts the image, or a restore
        // whose file couldn't be read back), and holds changes.
        let file = OpenOptions::new().read(true).write(true).create(true).open(&self.path)?;
        if file.len()? != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} was made since the disk was opened", self.path.display()),
            ));
        }
        write_all_at(&file, 0, &self.header())?;
        file.set_len(self.data_start())?;
        *self.file.borrow_mut() = Some(file);
        Ok(())
    }

    /// The header sector of a delta file over this image.
    fn header(&self) -> [u8; HEADER as usize] {
        let mut header = [0u8; HEADER as usize];
        header[..8].copy_from_slice(MAGIC);
        header[8..12].copy_from_slice(&VERSION.to_le_bytes());
        header[12..16].copy_from_slice(&(BLOCK as u32).to_le_bytes());
        header[16..24].copy_from_slice(&self.len.to_le_bytes());
        header[24..56].copy_from_slice(&self.id);
        let modified = self.base_modified.unwrap_or(0);
        header[BASE_MODIFIED..BASE_MODIFIED + 8].copy_from_slice(&modified.to_le_bytes());
        // A path that doesn't fit, or isn't Unicode, is left out.
        let path = self
            .base_path
            .to_str()
            .map(str::as_bytes)
            .unwrap_or_default();
        if path.len() <= TAG - BASE_PATH - 2 {
            header[BASE_PATH..BASE_PATH + 2].copy_from_slice(&(path.len() as u16).to_le_bytes());
            header[BASE_PATH + 2..BASE_PATH + 2 + path.len()].copy_from_slice(path);
        }
        header[TAG..COMMITTING].copy_from_slice(&self.tag.get());
        header
    }

    /// Write the disk's changes as they are now to the delta file `dest`,
    /// which stays as it is whatever is written to the disk after: a copy
    /// of the delta file (or one with no changes, if there is none yet),
    /// whose header names the image as it is now. `restore` takes the disk
    /// back to it.
    pub fn snapshot_to(&self, dest: &Path) -> Result<(), String> {
        let error = |e: std::io::Error| error(dest, e);
        self.give_number();
        let partial = with_suffix(dest, ".partial");
        let copied = match self.file.borrow().is_some() {
            true => hostfs::copy(&self.path, &partial).map(drop),
            false => File::create(&partial).and_then(|file| file.set_len(self.data_start())),
        }
        .and_then(|()| OpenOptions::new().write(true).open(&partial))
        .and_then(|file| write_all_at(&file, 0, &self.header()));
        if let Err(e) = copied {
            let _ = hostfs::remove_file(&partial);
            return Err(error(e));
        }
        hostfs::rename(&partial, dest).map_err(error)
    }

    /// Give the delta file its number (`TAG`), if it has none and there is
    /// room: nothing else in the file changes. One that isn't made yet gets
    /// it with its header. Without one, only its path tells whose snapshots
    /// are of it.
    fn give_number(&self) {
        if !self.writable || self.tag.get() != [0; 16] {
            return;
        }
        let mut tag = [0u8; 16];
        crate::net::fill_random(&mut tag);
        if let Some(file) = self.file.borrow().as_ref() {
            let mut path = [0u8; 2];
            if let Some(given) = tag_of(file) {
                // By another run since.
                tag = given;
            } else if read_exact_at(file, BASE_PATH as u64, &mut path).is_err()
                || BASE_PATH + 2 + u16::from_le_bytes(path) as usize > TAG
                || write_all_at(file, TAG as u64, &tag).is_err()
            {
                return;
            }
        }
        self.tag.set(tag);
    }

    /// Whether the delta file at `path` (one `snapshot_to` wrote) is of
    /// this image as it is now, and if it isn't, why.
    pub fn check_snapshot(&self, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|e| error(path, e))?;
        self.check_header(&file, path)
            .map_err(Mismatch::into_message)
    }

    /// Whether a disk that can't be written has the contents already that
    /// it had at `snapshot`, block by block as the disk reads. `restore`
    /// counts on the answer. A disk that can be written isn't asked:
    /// another run may have written to its file since it was opened.
    pub fn has_contents_of(&self, snapshot: &Path) -> bool {
        if self.writable {
            return false;
        }
        if self.same_as.borrow().as_deref() == Some(snapshot) {
            return true;
        }
        let same = self.compare(snapshot).unwrap_or(false);
        *self.same_as.borrow_mut() = same.then(|| snapshot.to_path_buf());
        same
    }

    /// Whether the disk reads as it did at `snapshot`: the blocks that
    /// either of them has in its file. One whose end is missing isn't what
    /// the disk was.
    fn compare(&self, snapshot: &Path) -> std::io::Result<bool> {
        let file = File::open(snapshot)?;
        if self.check_header(&file, snapshot).is_err() {
            return Ok(false);
        }
        let ours = self.map.borrow().clone();
        let mut raw = vec![0u8; ours.len() * 4];
        read_exact_at(&file, HEADER, &mut raw)?;
        let (data, file_len) = (self.data_start(), file.len()?);
        let (mut now, mut then) = (vec![0u8; BLOCK], vec![0u8; BLOCK]);
        for (index, (our, bytes)) in ours.iter().zip(raw.as_chunks::<4>().0).enumerate() {
            let their = u32::from_le_bytes(*bytes);
            if (*our, their) == (0, 0) {
                continue;
            }
            if their != 0 && data + their as u64 * BLOCK as u64 > file_len {
                return Ok(false);
            }
            let at = index as u64 * BLOCK as u64;
            let n = (self.len - at).min(BLOCK as u64) as usize;
            self.read_at(at, &mut now[..n])?;
            match their {
                0 => self.base.read_at(at, &mut then[..n])?,
                block => {
                    read_exact_at(&file, data + (block as u64 - 1) * BLOCK as u64, &mut then[..n])?
                }
            }
            if now[..n] != then[..n] {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Make the disk's changes those of the delta file at `snapshot`, one
    /// `snapshot_to` wrote over this image: a copy of it goes in place of
    /// the delta file, which stays as it was if the copy can't be made.
    pub fn restore(&self, snapshot: &Path) -> Result<(), String> {
        if self.has_contents_of(snapshot) {
            self.same_as.take();
            return Ok(());
        }
        self.check_snapshot(snapshot)?;
        if !self.writable {
            return Err(format!("{} can't be written", self.path.display()));
        }
        let partial = with_suffix(&self.path, ".partial");
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            hostfs::create_dir_all(dir).map_err(|e| error(dir, e))?;
        }
        // One left there can be a link, which the copy would go through.
        hostfs::clear(&partial).map_err(|e| error(&partial, e))?;
        // The copy names the image as this run has it.
        let copied = hostfs::copy(snapshot, &partial)
            .and_then(|_| OpenOptions::new().write(true).open(&partial))
            .and_then(|file| write_all_at(&file, 0, &self.header()));
        if let Err(e) = copied {
            let _ = hostfs::remove_file(&partial);
            return Err(error(&partial, e));
        }
        // Closed first: Windows doesn't rename a file over an open one.
        drop(self.file.borrow_mut().take());
        let renamed = hostfs::rename(&partial, &self.path).map_err(|e| error(&self.path, e));
        if renamed.is_err() {
            let _ = hostfs::remove_file(&partial);
        }
        // The delta file there now: the snapshot's, or the old one if it
        // couldn't be replaced. Without it the disk is the image's.
        self.map.borrow_mut().fill(0);
        self.blocks.set(0);
        if hostfs::is_file(&self.path) {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.path)
                .map_err(|e| error(&self.path, e))?;
            self.load(&file).map_err(Mismatch::into_message)?;
            *self.file.borrow_mut() = Some(file);
        }
        renamed
    }
}

impl Mismatch {
    fn into_message(self) -> String {
        match self {
            Mismatch::Changes(e) | Mismatch::Other(e) => e,
        }
    }
}

/// The number of the delta file `file` (`TAG`), if it has one.
fn tag_of(file: &File) -> Option<[u8; 16]> {
    let mut header = [0u8; HEADER as usize];
    read_exact_at(file, 0, &mut header).ok()?;
    let path = u16::from_le_bytes([header[BASE_PATH], header[BASE_PATH + 1]]) as usize;
    let tag: [u8; 16] = header[TAG..COMMITTING].try_into().unwrap();
    (BASE_PATH + 2 + path <= TAG && tag != [0; 16]).then_some(tag)
}

/// `path` with `suffix` after its name.
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Where the changes of the image at `image` go by default, a hard disk
/// image's when its mount has no overlay folder: `<image>.rdelta` beside
/// it.
pub fn beside(image: &Path) -> PathBuf {
    with_suffix(image, ".rdelta")
}

/// What else is in the drives, by which `place` tells the delta files of
/// images with one file name apart.
#[derive(Default)]
pub struct Others {
    /// The images of all drives.
    pub images: Vec<PathBuf>,
    /// The delta files, there or not yet, that the disks in the other
    /// drives and those with open files write to, each with its image.
    pub written: Vec<(PathBuf, PathBuf)>,
}

/// The most delta files of one name in a folder.
const MOST_PLACES: usize = 99;

/// The delta file of `image` in a folder that others keep theirs in too:
/// `plain`, or `GAME.IMG.2.rdelta` and so on while that is of another image
/// with the same file name (`Disk 2/GAME.IMG`). The first that is of this
/// image, or else the first that isn't there. So one from before these
/// names stays that of the image it was made over, in whatever order the
/// images go in.
pub fn place(image: &Path, plain: &Path, others: &Others) -> PathBuf {
    let is_free = |path: &Path| {
        !others
            .written
            .iter()
            .any(|(of, delta)| delta == path && of != image)
    };
    // A link to another computer isn't looked into: who opens it asks
    // whether it may be used (beside.rs).
    if leads_to_other_share(plain) {
        return plain.to_path_buf();
    }
    // As a rule there is one.
    if is_free(plain) && names(plain, image) {
        return plain.to_path_buf();
    }
    let there = names_beside(plain);
    let numbers = (1..=MOST_PLACES)
        .map(|n| if n == 1 { plain.to_path_buf() } else { numbered(plain, n) });
    let (mut files, free): (Vec<PathBuf>, Vec<PathBuf>) = numbers
        .filter(|path| is_free(path))
        .partition(|path| there.contains(&lower_name(path)));
    files.retain(|path| !leads_to_other_share(path));
    // One that names the image goes before one that would fit it too, and
    // of those the one made over an image in the most similar place: twins
    // can have moved together.
    let found = files.iter().find(|path| names(path, image));
    let found = found.or_else(|| {
        let fitting = files
            .iter()
            .rev()
            .filter(|path| fits(path, image, &others.images));
        fitting.max_by_key(|path| nearness(path, image))
    });
    found.or(free.first()).cloned().unwrap_or_else(|| plain.to_path_buf())
}

/// `GAME.IMG.rdelta` as `GAME.IMG.2.rdelta`.
fn numbered(plain: &Path, n: usize) -> PathBuf {
    with_suffix(&plain.with_extension(""), &format!(".{n}.rdelta"))
}

fn lower_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The names of the files in the folder of `path`, in lower case.
fn names_beside(path: &Path) -> std::collections::HashSet<String> {
    let entries = path.parent().and_then(|dir| hostfs::read_dir(dir).ok()).unwrap_or_default();
    let files = entries.into_iter().filter(|entry| !entry.is_dir);
    files.map(|entry| entry.name.to_string_lossy().to_lowercase()).collect()
}

/// Whether the delta file `path` says that it was made over `image`: it is
/// the image's, also if that changed since (`Delta::open` says what becomes
/// of it then).
fn names(path: &Path, image: &Path) -> bool {
    base_named_in(path).is_some_and(|named| !hostfs::is_layer(&named) && same_file(&named, image))
}

/// Whether the delta file `path` fits `image`, which was moved or copied
/// since it was made. `others` can have a twin of the image, such as
/// another blank disk, that the file is of.
fn fits(path: &Path, image: &Path, others: &[PathBuf]) -> bool {
    // One in an archive has its whole path there in the file's name, which
    // an image of the host can have too.
    let of_archive = || base_named_in(path).is_none_or(|named| hostfs::is_layer(&named));
    let holds_its = |image: &Path| match Delta::open_as_is(image, path, true) {
        Ok(_) => true,
        // A commit that was cut short, of who knows which image.
        Err(Mismatch::Other(_)) => base_named_in(path).is_none(),
        Err(Mismatch::Changes(_)) => false,
    };
    let near = nearness(path, image);
    let is_of = |other: &PathBuf| {
        // What `other` is opened with isn't opened with `image`.
        let _opening = Opening::as_around();
        !same_file(other, image)
            && (names(path, other) || nearness(path, other) > near && holds_its(other))
    };
    if others.iter().any(is_of) {
        return false;
    }
    hostfs::is_layer(image) && of_archive() || holds_its(image)
}

/// How much the place of `image` is like that of the image which the delta
/// file `path` was made over: how many names at the end of the two paths
/// are the same. `E:\Game\Disk 2\S.IMG` is `D:\Game\Disk 2\S.IMG` moved,
/// more than `E:\Game\Disk 1\S.IMG` is.
fn nearness(path: &Path, image: &Path) -> usize {
    let Some(named) = base_named_in(path) else {
        return 0;
    };
    let ends = named.components().rev().zip(image.components().rev());
    ends.take_while(|(a, b)| a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
        .count()
}

/// Whether `a`, which a delta file can name, is `b`. The file can have come
/// with a game, and only looking for what it names on another computer
/// would sign in there.
fn same_file(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| hostfs::canonicalize(path).ok();
    a == b || !hostfs::is_other_share(a, b) && real(a).zip(real(b)).is_some_and(|(a, b)| a == b)
}

/// Before each image had a delta file of its own, one's was set aside
/// (`Delta::open`) as another with its file name went in. `to`, which isn't
/// there yet, is the place of `image`: put there what was set aside of it
/// last, if it still fits. Only where the files beside `plain` are of
/// several images: otherwise it was set aside for another reason. `may`
/// says whether a file can be used.
pub fn bring_back(image: &Path, plain: &Path, to: &Path, may: impl Fn(&Path) -> bool) {
    let prefix = lower_name(plain);
    let entries = plain.parent().and_then(|dir| hostfs::read_dir(dir).ok()).unwrap_or_default();
    let mut files: Vec<PathBuf> = entries
        .into_iter()
        .map(|entry| entry.path)
        .filter(|path| {
            let name = lower_name(path);
            name.strip_prefix(&prefix).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(".stale-") && !rest.ends_with(OLDER)
            })
        })
        .filter(|path| !leads_to_other_share(path) && may(path))
        .collect();
    let of_another = |path: &PathBuf| {
        base_named_in(path).is_some_and(|named| {
            !hostfs::is_layer(&named)
                && !hostfs::is_other_share(&named, image)
                && hostfs::is_file(&named)
                && !same_file(&named, image)
        })
    };
    if !files.iter().any(of_another) {
        return;
    }
    // By the time in the name, the latest first.
    files.sort();
    let mut its = files.into_iter().rev().filter(|path| {
        path != plain && names(path, image) && Delta::open_as_is(image, path, true).is_ok()
    });
    let Some(found) = its.next() else { return };
    let shown = crate::mount::display_host_path;
    if let Err(e) = hostfs::rename(&found, to) {
        note(format!("{} can't be renamed to {}: {}", shown(&found), shown(to), e));
        return;
    }
    note(format!(
        "The changes of {} that were set aside as {} are back, in {}",
        shown(image),
        shown(&found),
        shown(to)
    ));
    // Those before it stay aside, also once somebody deletes this one to
    // start the disk again.
    for path in its {
        let _ = hostfs::rename(&path, with_suffix(&path, OLDER));
    }
}

/// The end of the name of a file that `bring_back` leaves aside for good.
const OLDER: &str = ".older";

/// Write the changes in the delta file `path` into the image `base` it is
/// over, and delete the delta file: the image is then the disk as the
/// delta showed it, for other programs. Returns how many blocks were
/// written. The checks of a mount come first; while the image is written
/// the delta file's header says so, so a commit cut short is refused by a
/// mount and taken up again by the next commit. The image mustn't be
/// mounted meanwhile.
pub fn commit(base: &Path, path: &Path) -> Result<u32, String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| error(path, e))?;
    let mut header = [0u8; HEADER as usize];
    read_exact_at(&file, 0, &mut header).map_err(|e| error(path, e))?;
    if &header[..8] != MAGIC {
        return Err(format!("{} is not a disk image's changes", path.display()));
    }
    if header[COMMITTING] == 0 {
        Delta::open_as_is(base, path, true).map_err(Mismatch::into_message)?;
        write_all_at(&file, COMMITTING as u64, &[1])
            .and_then(|()| file.sync_all())
            .map_err(|e| error(path, e))?;
    }
    let image = OpenOptions::new()
        .read(true)
        .write(true)
        .open(base)
        .map_err(|e| error(base, e))?;
    let image = ImageFile::new(image, base).map_err(|e| format!("{}: {}", base.display(), e))?;
    let len = u64::from_le_bytes(header[16..24].try_into().unwrap());
    if image.len().map_err(|e| error(base, e))? != len {
        return Err(format!(
            "{} isn't the size of the disk {} holds the changes of",
            base.display(),
            path.display()
        ));
    }
    let blocks = len.div_ceil(BLOCK as u64) as usize;
    let mut raw = vec![0u8; blocks * 4];
    read_exact_at(&file, HEADER, &mut raw).map_err(|e| error(path, e))?;
    let data = HEADER + (blocks as u64 * 4).next_multiple_of(512);
    let file_len = file.len().map_err(|e| error(path, e))?;
    let mut block = vec![0u8; BLOCK];
    let mut written = 0;
    for (index, bytes) in raw.as_chunks::<4>().0.iter().enumerate() {
        let n = u32::from_le_bytes(*bytes);
        // A block past the end of the file was lost as it was written.
        if n == 0 || data + n as u64 * BLOCK as u64 > file_len {
            continue;
        }
        let at = index as u64 * BLOCK as u64;
        let part = &mut block[..(len - at).min(BLOCK as u64) as usize];
        read_exact_at(&file, data + (n as u64 - 1) * BLOCK as u64, part)
            .map_err(|e| error(path, e))?;
        image.write_at(at, part).map_err(|e| error(base, e))?;
        written += 1;
    }
    image.sync().map_err(|e| error(base, e))?;
    drop(file);
    hostfs::remove_file(path).map_err(|e| error(path, e))?;
    Ok(written)
}

/// The image's path a delta file's header names, if it names one.
fn header_base_path(header: &[u8]) -> Option<String> {
    let len = u16::from_le_bytes([header[BASE_PATH], header[BASE_PATH + 1]]) as usize;
    let path = header
        .get(BASE_PATH + 2..BASE_PATH + 2 + len)
        .filter(|_| len > 0)?;
    String::from_utf8(path.to_vec()).ok()
}

/// The image the delta file at `path` names in its header as the one it
/// is over, if it names one.
pub fn base_named_in(path: &Path) -> Option<PathBuf> {
    let file = File::open(path).ok()?;
    let mut header = [0u8; HEADER as usize];
    read_exact_at(&file, 0, &mut header).ok()?;
    (&header[..8] == MAGIC)
        .then(|| header_base_path(&header))
        .flatten()
        .map(PathBuf::from)
}

/// What tells an image from another, or from itself after it changed where
/// it is most likely to: its size, its first MB (the partition table, boot
/// sector and FATs of most disks) and its last 64 KB.
fn identity(base: &ImageFile, len: u64) -> std::io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(len.to_le_bytes());
    let mut start = vec![0u8; len.min(HASHED_START) as usize];
    base.read_at(0, &mut start)?;
    hash.update(&start);
    let end_at = len.saturating_sub(HASHED_END).max(start.len() as u64);
    let mut end = vec![0u8; (len - end_at) as usize];
    base.read_at(end_at, &mut end)?;
    hash.update(&end);
    Ok(hash.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-diskdelta").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An image whose every byte tells where it is.
    fn image(dir: &Path, len: usize) -> PathBuf {
        let path = dir.join("base.img");
        std::fs::write(&path, (0..len).map(|i| (i / 512) as u8 ^ i as u8).collect::<Vec<_>>()).unwrap();
        path
    }

    fn read(delta: &Delta, at: u64, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        delta.read_at(at, &mut buf).unwrap();
        buf
    }

    #[test]
    fn writes_go_to_the_delta_and_the_image_stays() {
        let dir = scratch("writes");
        let base = image(&dir, 3 * BLOCK + 1536);
        let before = std::fs::read(&base).unwrap();
        let path = dir.join("C.rdelta");
        let delta = Delta::open(&base, &path, false).unwrap();
        assert_eq!(read(&delta, 1000, 3000), before[1000..4000]);
        assert!(!path.exists(), "made at the first write");
        // Across two blocks, and the short last one.
        delta.write_at(BLOCK as u64 - 512, &[0xAA; 1024]).unwrap();
        delta.write_at(3 * BLOCK as u64 + 512, &[0xBB; 1024]).unwrap();
        assert_eq!(delta.blocks(), 3);
        let mut expected = before.clone();
        expected[BLOCK - 512..BLOCK + 512].fill(0xAA);
        expected[3 * BLOCK + 512..3 * BLOCK + 1536].fill(0xBB);
        assert_eq!(read(&delta, 0, expected.len()), expected);
        assert_eq!(std::fs::read(&base).unwrap(), before, "the image is as it was");
        assert!(delta.write_at(expected.len() as u64 - 512, &[0; 1024]).is_err());

        // Opened again, the changes are there.
        drop(delta);
        let again = Delta::open(&base, &path, true).unwrap();
        assert_eq!(read(&again, 0, expected.len()), expected);
        assert!(again.write_at(0, &[0; 512]).is_err(), "read-only");
    }

    #[test]
    fn a_delta_goes_over_a_dynamic_vhd() {
        let dir = scratch("vhd");
        let base = dir.join("disk.vhd");
        std::fs::write(&base, crate::vhd::make_dynamic(4 << 20, 2 << 20)).unwrap();
        let before = std::fs::read(&base).unwrap();
        let delta = Delta::open(&base, &dir.join("disk.vhd.rdelta"), false).unwrap();
        assert_eq!(delta.len(), 4 << 20);
        delta.write_at(3 << 20, &[0x77; 512]).unwrap();
        assert_eq!(read(&delta, (3 << 20) - 512, 1024), [[0u8; 512], [0x77; 512]].concat());
        assert_eq!(std::fs::read(&base).unwrap(), before, "the image is as it was");
    }

    /// Each image has the delta file that names it, or that fits it alone,
    /// and one that has none takes no other's: neither that of a twin with
    /// the same contents nor one that another drive is about to make.
    #[test]
    fn images_of_one_name_have_places_of_their_own() {
        let dir = scratch("places");
        let images = ["one", "two"].map(|folder| {
            let folder = dir.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join("GAME.IMG");
            std::fs::write(&path, vec![0u8; 2 * BLOCK]).unwrap();
            touch(&path, 1_000_000);
            path
        });
        let plain = dir.join("GAME.IMG.rdelta");
        let second = dir.join("GAME.IMG.2.rdelta");
        let others = |written: &[&PathBuf]| Others {
            images: images.to_vec(),
            written: written
                .iter()
                .map(|path| (images[0].clone(), path.to_path_buf()))
                .collect(),
        };
        assert_eq!(place(&images[1], &plain, &others(&[])), plain);
        assert_eq!(place(&images[1], &plain, &others(&[&plain])), second);
        assert_eq!(place(&images[0], &plain, &others(&[&plain])), plain, "its own");
        Delta::open(&images[0], &plain, false).unwrap().write_at(0, &[1; 512]).unwrap();
        for _ in 0..2 {
            assert_eq!(place(&images[0], &plain, &others(&[])), plain);
            assert_eq!(place(&images[1], &plain, &others(&[])), second);
            // The second time with a file there.
            Delta::open(&images[1], &second, false).unwrap().write_at(0, &[2; 512]).unwrap();
        }
        // The first one's is gone: the other keeps its own.
        std::fs::remove_file(&plain).unwrap();
        assert_eq!(place(&images[1], &plain, &others(&[])), second);
        assert_eq!(place(&images[0], &plain, &others(&[])), plain);
        // A moved image is known by what it holds.
        let moved = dir.join("GAME.IMG");
        std::fs::rename(&images[1], &moved).unwrap();
        assert_eq!(place(&moved, &plain, &Others::default()), second);
        // One that changed keeps its place, where `open` sets the file aside.
        std::fs::write(&moved, vec![7u8; 2 * BLOCK]).unwrap();
        std::fs::write(&images[0], vec![7u8; 2 * BLOCK]).unwrap();
        Delta::open(&images[0], &plain, false).unwrap().write_at(0, &[1; 512]).unwrap();
        std::fs::write(&images[0], vec![9u8; 2 * BLOCK]).unwrap();
        assert_eq!(place(&images[0], &plain, &Others::default()), plain);
    }

    /// Two disks with the same contents, such as blank ones for saves,
    /// whose folder moved (a USB disk with another drive letter): each has
    /// the changes that were made over the one in its place.
    #[test]
    fn moved_twins_keep_their_own_changes() {
        let dir = scratch("moved_twins");
        let images =
            |root: &str| ["Disk 1", "Disk 2"].map(|n| dir.join(root).join(n).join("S.IMG"));
        for image in images("old") {
            std::fs::create_dir_all(image.parent().unwrap()).unwrap();
            std::fs::write(&image, vec![0u8; 2 * BLOCK]).unwrap();
            touch(&image, 1_000_000);
        }
        let plain = dir.join("S.IMG.rdelta");
        let second = dir.join("S.IMG.2.rdelta");
        for (image, delta) in images("old").iter().zip([&plain, &second]) {
            Delta::open(image, delta, false)
                .unwrap()
                .write_at(0, &[1; 512])
                .unwrap();
        }
        std::fs::rename(dir.join("old"), dir.join("new")).unwrap();
        let moved = images("new");
        let others = Others {
            images: moved.to_vec(),
            written: Vec::new(),
        };
        assert_eq!(place(&moved[1], &plain, &others), second);
        assert_eq!(place(&moved[0], &plain, &others), plain);
        // Alone, as the player mounts one of them.
        assert_eq!(place(&moved[1], &plain, &Others::default()), second);
        // One that has no changes yet doesn't get the other's.
        std::fs::remove_file(&second).unwrap();
        assert_eq!(place(&moved[1], &plain, &others), second);
        assert_eq!(place(&moved[0], &plain, &others), plain);
    }

    /// A delta file can come with a game, and name an image on another
    /// computer: only a look at that would sign in there.
    #[cfg(windows)]
    #[test]
    fn a_delta_file_leads_to_no_other_computer() {
        let dir = scratch("share");
        let base = image(&dir, 2 * BLOCK);
        let plain = dir.join("base.img.rdelta");
        Delta::open(&base, &plain, false)
            .unwrap()
            .write_at(0, &[1; 512])
            .unwrap();
        let file = std::fs::read(&plain).unwrap();
        for share in [r"\\127.0.0.1\none\base.img", r"\\.\UNC\127.0.0.1\none\base.img"] {
            let mut file = file.clone();
            file[BASE_PATH..BASE_PATH + 2].copy_from_slice(&(share.len() as u16).to_le_bytes());
            file[BASE_PATH + 2..BASE_PATH + 2 + share.len()].copy_from_slice(share.as_bytes());
            std::fs::write(&plain, file).unwrap();
            let calls = hostfs::SHARE_CALLS.get();
            // It fits the image all the same, as after a move.
            assert_eq!(place(&base, &plain, &Others::default()), plain);
            bring_back(&base, &plain, &dir.join("base.img.2.rdelta"), |_| true);
            assert_eq!(hostfs::SHARE_CALLS.get(), calls, "{share}");
        }
    }

    #[test]
    fn a_delta_over_another_image_is_set_aside() {
        let dir = scratch("other");
        let base = image(&dir, 2 * BLOCK);
        let path = dir.join("C.rdelta");
        Delta::open(&base, &path, false).unwrap().write_at(0, &[1; 512]).unwrap();
        let mut changed = std::fs::read(&base).unwrap();
        changed[100] ^= 0xFF;
        std::fs::write(&base, changed).unwrap();
        assert!(Delta::open(&base, &path, true).is_err());
        // Set aside, never lost: the disk is the image's again.
        take_notes();
        let delta = Delta::open(&base, &path, false).unwrap();
        assert_eq!(delta.blocks(), 0);
        assert!(!path.exists());
        let notes = take_notes();
        assert!(notes.len() == 1 && notes[0].contains("set aside"), "{:?}", notes);
        let aside: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("C.rdelta.stale-")).collect();
        assert_eq!(aside.len(), 1);
        std::fs::write(&path, b"not a delta").unwrap();
        assert!(Delta::open(&base, &path, true).is_err());
    }

    #[test]
    fn a_block_cut_short_is_lost_alone() {
        let dir = scratch("cut");
        let base = image(&dir, 4 * BLOCK);
        let before = std::fs::read(&base).unwrap();
        let path = dir.join("C.rdelta");
        let delta = Delta::open(&base, &path, false).unwrap();
        delta.write_at(0, &[0xAA; 512]).unwrap();
        delta.write_at(2 * BLOCK as u64, &[0xBB; 512]).unwrap();
        drop(delta);
        let len = std::fs::metadata(&path).unwrap().len();
        std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(len - 100).unwrap();
        let delta = Delta::open(&base, &path, false).unwrap();
        assert_eq!(read(&delta, 0, 512), vec![0xAA; 512]);
        assert_eq!(read(&delta, 2 * BLOCK as u64, 512), before[2 * BLOCK..2 * BLOCK + 512]);
        // The lost block's number goes to the next one written, alone.
        delta.write_at(3 * BLOCK as u64, &[0xCC; 512]).unwrap();
        drop(delta);
        let delta = Delta::open(&base, &path, true).unwrap();
        assert_eq!(read(&delta, 2 * BLOCK as u64, 512), before[2 * BLOCK..2 * BLOCK + 512]);
        assert_eq!(read(&delta, 3 * BLOCK as u64, 512), vec![0xCC; 512]);
    }

    /// The first snapshot gives a delta file its number, and changes nothing
    /// else in it. The number tells its snapshots from another's, and stays
    /// its own when the snapshot of another goes into it.
    #[test]
    fn a_delta_file_has_a_number_of_its_own() {
        let dir = scratch("number");
        let base = image(&dir, 2 * BLOCK);
        let [one, two] = ["one.rdelta", "two.rdelta"].map(|name| dir.join(name));
        let open = |path: &Path| Delta::open(&base, path, false).unwrap();
        for path in [&one, &two] {
            let delta = open(path);
            assert!(delta.is_empty());
            delta.write_at(0, &[0xAA; 512]).unwrap();
        }
        let before = std::fs::read(&one).unwrap();
        let snapshot = dir.join("state.rdelta");
        open(&one).snapshot_to(&snapshot).unwrap();
        let mut after = std::fs::read(&one).unwrap();
        assert_ne!(after, before);
        after[TAG..COMMITTING].fill(0);
        assert_eq!(after, before);

        let moved = dir.join("moved.rdelta");
        std::fs::rename(&one, &moved).unwrap();
        assert!(open(&moved).is_of(&snapshot));
        assert!(!open(&two).is_of(&snapshot));
        open(&two).restore(&snapshot).unwrap();
        assert!(!open(&two).is_of(&snapshot));

        // One that isn't made yet gets its number with its first write.
        let new = dir.join("new.rdelta");
        let delta = open(&new);
        delta.snapshot_to(&snapshot).unwrap();
        assert!(!new.exists());
        delta.write_at(0, &[0xBB; 512]).unwrap();
        drop(delta);
        assert!(open(&new).is_of(&snapshot));

        // One that another run made since isn't empty.
        let late = open(&dir.join("late.rdelta"));
        std::fs::copy(&moved, dir.join("late.rdelta")).unwrap();
        assert!(!late.is_empty());
        drop(late);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A write-protected disk has a snapshot's contents if it reads the same,
    /// whatever blocks are in the two files, and nothing is written to go
    /// back to it. One that is cut short or gone isn't the same.
    #[test]
    fn a_write_protected_disk_is_compared_as_it_reads() {
        let dir = scratch("protected");
        let base = image(&dir, 3 * BLOCK + 1024);
        let before = std::fs::read(&base).unwrap();
        let path = dir.join("C.rdelta");
        let end = 3 * BLOCK as u64 + 512;
        let delta = Delta::open(&base, &path, false).unwrap();
        delta.write_at(0, &[0xAA; 512]).unwrap();
        delta.write_at(end, &[0xBB; 512]).unwrap();
        let snapshot = dir.join("state.rdelta");
        delta.snapshot_to(&snapshot).unwrap();
        assert!(!delta.has_contents_of(&snapshot), "one that can be written");
        // A block in one of the two files alone, as the image has it.
        delta.write_at(BLOCK as u64, &before[BLOCK..BLOCK + 512]).unwrap();
        let protected = || Delta::open(&base, &path, true).unwrap();
        let file = std::fs::read(&path).unwrap();
        let disk = protected();
        assert!(disk.has_contents_of(&snapshot));
        disk.restore(&snapshot).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), file);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "no other file");

        delta.write_at(BLOCK as u64, &[0xCC; 512]).unwrap();
        assert!(!protected().has_contents_of(&snapshot));
        protected().restore(&snapshot).unwrap_err();
        delta.write_at(BLOCK as u64, &before[BLOCK..BLOCK + 512]).unwrap();
        delta.write_at(end, &[0xCC; 512]).unwrap();
        assert!(!protected().has_contents_of(&snapshot), "the short last block");
        delta.write_at(end, &[0xBB; 512]).unwrap();
        assert!(protected().has_contents_of(&snapshot));

        let whole = std::fs::read(&snapshot).unwrap();
        std::fs::write(&snapshot, &whole[..whole.len() - 512]).unwrap();
        assert!(!protected().has_contents_of(&snapshot), "cut short");
        std::fs::remove_file(&snapshot).unwrap();
        assert!(!protected().has_contents_of(&snapshot), "gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A snapshot is the disk as it was when it was taken, whatever is
    /// written after, and `restore` takes the disk back to it, over the
    /// image it was taken over alone.
    #[test]
    fn a_snapshot_takes_the_disk_back() {
        let dir = scratch("snapshot");
        let base = image(&dir, 4 * BLOCK);
        let before = std::fs::read(&base).unwrap();
        let path = dir.join("C.rdelta");
        let delta = Delta::open(&base, &path, false).unwrap();
        // Before any write there is no delta file: the snapshot has no
        // changes.
        let empty = dir.join("empty.rdelta");
        delta.snapshot_to(&empty).unwrap();
        assert!(!path.exists());
        assert_eq!(base_named_in(&empty).as_deref(), Some(base.as_path()));
        delta.write_at(512, &[0xAA; 512]).unwrap();
        let snapshot = dir.join("state.C.rdelta");
        delta.snapshot_to(&snapshot).unwrap();
        assert!(!with_suffix(&snapshot, ".partial").exists());
        let len = std::fs::metadata(&snapshot).unwrap().len();
        assert!(len < 2 * BLOCK as u64, "only the block written");
        delta.write_at(512, &[0xBB; 512]).unwrap();
        delta.write_at(3 * BLOCK as u64, &[0xCC; 512]).unwrap();

        // A link at the name of the unfinished copy goes, unfollowed.
        std::fs::write(dir.join("other"), "mine").unwrap();
        let unfinished = with_suffix(&path, ".partial");
        hostfs::tests::link_file(&dir.join("other"), &unfinished);
        delta.restore(&snapshot).unwrap();
        assert_eq!(std::fs::read(dir.join("other")).unwrap(), b"mine");
        assert_eq!(read(&delta, 512, 512), vec![0xAA; 512]);
        assert_eq!(
            read(&delta, 3 * BLOCK as u64, 512),
            before[3 * BLOCK..3 * BLOCK + 512]
        );
        assert_eq!(delta.blocks(), 1);
        // Written again after, and opened again: the snapshot stays as it
        // was, and the delta file has the writes.
        delta.write_at(2 * BLOCK as u64, &[0xDD; 512]).unwrap();
        drop(delta);
        let delta = Delta::open(&base, &path, false).unwrap();
        assert_eq!(
            (
                read(&delta, 512, 1)[0],
                read(&delta, 2 * BLOCK as u64, 1)[0]
            ),
            (0xAA, 0xDD)
        );
        assert_eq!(Delta::open(&base, &snapshot, true).unwrap().blocks(), 1);
        delta.restore(&empty).unwrap();
        assert_eq!(read(&delta, 0, before.len()), before);
        assert_eq!(
            std::fs::read(&base).unwrap(),
            before,
            "the image is as it was"
        );

        // Over another image the snapshot is refused, naming the image it
        // was taken over, and the disks stay as they are.
        delta.write_at(0, &[0xEE; 512]).unwrap();
        let other = dir.join("other.img");
        let mut changed = before.clone();
        changed[100] ^= 0xFF;
        std::fs::write(&other, &changed).unwrap();
        let over_other = Delta::open(&other, &dir.join("other.rdelta"), false).unwrap();
        let error = over_other.restore(&snapshot).unwrap_err();
        let named = error.contains(&base.display().to_string());
        assert!(error.contains("another disk") && named, "{}", error);
        assert!(over_other.check_snapshot(&dir.join("gone.rdelta")).is_err());
        assert_eq!(read(&over_other, 0, 512), changed[..512]);
        assert_eq!(read(&delta, 0, 1)[0], 0xEE);
    }

    /// Set the modification time of the file at `path`, `secs` seconds
    /// after a fixed time, as another program's write would change it.
    fn touch(path: &Path, secs: u64) {
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + secs);
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    /// A commit writes the changes into the image and deletes the delta
    /// file; one cut short is refused by a mount and finished by the next
    /// commit.
    #[test]
    fn a_commit_writes_the_changes_into_the_image() {
        let dir = scratch("commit");
        let base = image(&dir, 3 * BLOCK + 1536);
        let mut expected = std::fs::read(&base).unwrap();
        let path = beside(&base);
        assert_eq!(path, dir.join("base.img.rdelta"));
        let delta = Delta::open(&base, &path, false).unwrap();
        delta.write_at(BLOCK as u64 - 512, &[0xAA; 1024]).unwrap();
        delta
            .write_at(3 * BLOCK as u64 + 512, &[0xBB; 1024])
            .unwrap();
        expected[BLOCK - 512..BLOCK + 512].fill(0xAA);
        expected[3 * BLOCK + 512..3 * BLOCK + 1536].fill(0xBB);
        drop(delta);
        assert_eq!(commit(&base, &path).unwrap(), 3);
        assert_eq!(std::fs::read(&base).unwrap(), expected);
        assert!(!path.exists());
        // With no changes the disk is the image again.
        let delta = Delta::open(&base, &path, false).unwrap();
        assert_eq!(read(&delta, 0, expected.len()), expected);

        // Cut short: the header says the commit started.
        delta.write_at(0, &[0xCC; 512]).unwrap();
        expected[..512].fill(0xCC);
        drop(delta);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        write_all_at(&file, COMMITTING as u64, &[1]).unwrap();
        drop(file);
        let mut half = std::fs::read(&base).unwrap();
        half[..256].fill(0xCC);
        std::fs::write(&base, &half).unwrap();
        let error = Delta::open(&base, &path, false).err().unwrap();
        assert!(error.contains("didn't finish"), "{}", error);
        assert!(path.exists(), "not set aside");
        assert_eq!(commit(&base, &path).unwrap(), 1);
        assert_eq!(std::fs::read(&base).unwrap(), expected);
        assert!(commit(&base, &path).is_err(), "nothing left to commit");
    }

    /// A delta file another run made after this one opened the disk isn't
    /// made again over it: the write fails, and the other run's changes
    /// stay.
    #[test]
    fn a_delta_file_made_meanwhile_stays() {
        let dir = scratch("meanwhile");
        let base = image(&dir, 4 * BLOCK);
        let path = dir.join("C.rdelta");
        let first = Delta::open(&base, &path, false).unwrap();
        let second = Delta::open(&base, &path, false).unwrap();
        first.write_at(0, &[0xAA; 512]).unwrap();
        assert!(second.write_at(BLOCK as u64, &[0xBB; 512]).is_err());
        drop((first, second));
        let again = Delta::open(&base, &path, true).unwrap();
        assert_eq!(read(&again, 0, 512), vec![0xAA; 512]);
        assert_eq!(again.blocks(), 1);
    }

    /// A commit cut short of a delta file in an overlay folder tells the
    /// command with the delta file named.
    #[test]
    fn a_commit_cut_short_elsewhere_names_the_delta_file() {
        let dir = scratch("commit_elsewhere");
        let base = image(&dir, 2 * BLOCK);
        let path = dir.join("saves").join("base.img.rdelta");
        Delta::open(&base, &path, false).unwrap().write_at(0, &[1; 512]).unwrap();
        let file = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        write_all_at(&file, COMMITTING as u64, &[1]).unwrap();
        drop(file);
        let error = Delta::open(&base, &path, false).err().unwrap();
        assert!(error.contains(&format!("--delta {}", path.display())), "{}", error);
    }

    /// An image written since its delta file was made (by another program)
    /// is told by its modification time, where the hash of its start and
    /// end can't tell it: the delta file is set aside, and a snapshot made
    /// over the image before is refused.
    #[test]
    fn an_image_written_since_its_delta_was_made_is_told() {
        let dir = scratch("modified");
        let base = image(&dir, 40 * BLOCK);
        touch(&base, 0);
        let path = dir.join("C.rdelta");
        let delta = Delta::open(&base, &path, false).unwrap();
        delta.write_at(0, &[1; 512]).unwrap();
        let snapshot = dir.join("state.C.rdelta");
        delta.snapshot_to(&snapshot).unwrap();
        drop(delta);
        // Written in the middle, past what the hash covers.
        let mut bytes = std::fs::read(&base).unwrap();
        bytes[20 * BLOCK] ^= 0xFF;
        std::fs::write(&base, &bytes).unwrap();
        touch(&base, 60);
        let error = Delta::open(&base, &path, true).err().unwrap();
        assert!(error.contains("was written since"), "{}", error);
        take_notes();
        let delta = Delta::open(&base, &path, false).unwrap();
        assert_eq!(delta.blocks(), 0, "the disk is the image's");
        assert!(take_notes().iter().any(|n| n.contains("set aside")));
        let error = delta.check_snapshot(&snapshot).unwrap_err();
        assert!(error.contains("was written since"), "{}", error);
        // A delta file from before the time was recorded has none to check.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&snapshot)
            .unwrap();
        write_all_at(&file, BASE_MODIFIED as u64, &[0; 8]).unwrap();
        drop(file);
        assert!(delta.check_snapshot(&snapshot).is_ok());
    }
}
