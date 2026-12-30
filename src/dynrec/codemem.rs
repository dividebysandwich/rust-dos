//! Executable memory for translated code: one region reserved up front,
//! with the space of code thrown away given back for new code, and emptied
//! all at once when nothing fits.
//!
//! The region is divided into pieces. Each is filled from its start with
//! the blocks' hot code and from its end with their cold code (slow paths
//! and exits that seldom run), so the hot code of many blocks shares the
//! host's pages and cache lines, and a block's two parts stay within a
//! piece's size of each other, which the host's branches must reach.
//!
//! Where the host allows it, the region is readable, writable and
//! executable at once. Where it doesn't (SELinux's execmem, OpenBSD), it
//! is executable and `write` makes the pages it writes writable for the
//! copy. On Apple Silicon the region is mapped with MAP_JIT, whose pages
//! the thread switches between writable and executable.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

/// Code is placed at multiples of this.
const ALIGN: usize = 16;
/// The smallest page the hosts have.
const PAGE: usize = 4096;

/// Space given back in one part of a piece, by offset (to its length) and
/// by (length, offset), for the smallest that fits.
#[derive(Default)]
struct Holes {
    at: BTreeMap<usize, usize>,
    by_len: BTreeSet<(usize, usize)>,
}

impl Holes {
    fn put(&mut self, at: usize, len: usize) {
        self.at.insert(at, len);
        self.by_len.insert((len, at));
    }

    fn take(&mut self, at: usize, len: usize) {
        self.at.remove(&at);
        self.by_len.remove(&(len, at));
    }

    /// The smallest hole of `len` bytes or more.
    fn find(&self, len: usize) -> Option<(usize, usize)> {
        self.by_len
            .range((len, 0)..)
            .next()
            .map(|&(hole, at)| (at, hole))
    }

    /// Use `len` bytes of a hole that `find` gave.
    fn fill(&mut self, (at, hole): (usize, usize), len: usize) -> usize {
        self.take(at, hole);
        if hole > len {
            self.put(at + len, hole - len);
        }
        at
    }

    /// Give back `len` bytes at `at`: one hole with its neighbours, which
    /// the caller puts back or returns to the free space.
    fn join(&mut self, mut at: usize, mut len: usize) -> (usize, usize) {
        if let Some((&before, &n)) = self.at.range(..at).next_back()
            && before + n == at
        {
            self.take(before, n);
            at = before;
            len += n;
        }
        if let Some(&n) = self.at.get(&(at + len)) {
            self.take(at + len, n);
            len += n;
        }
        (at, len)
    }
}

/// A piece of the region: hot code in `start..top` and cold code in
/// `low..end`, holes included.
struct Piece {
    start: usize,
    top: usize,
    low: usize,
    end: usize,
    hot: Holes,
    cold: Holes,
    /// Bytes in the holes.
    free: usize,
}

impl Piece {
    fn new(start: usize, end: usize) -> Piece {
        let (hot, cold) = (Holes::default(), Holes::default());
        Piece {
            start,
            top: start,
            low: end,
            end,
            hot,
            cold,
            free: 0,
        }
    }

    /// Where `hot` and `cold` bytes go (none for no bytes): each part in
    /// the smallest hole it fits, else at the end of its kind's code.
    fn place(&mut self, hot: usize, cold: usize) -> Option<(usize, usize)> {
        let gap = self.low - self.top;
        if gap + self.free < hot + cold {
            return None;
        }
        let hot_hole = self.hot.find(hot).filter(|_| hot != 0);
        let cold_hole = self.cold.find(cold).filter(|_| cold != 0);
        let more = hot_hole.map_or(hot, |_| 0) + cold_hole.map_or(cold, |_| 0);
        if more > gap {
            return None;
        }
        let hot_at = match hot_hole {
            Some(hole) => {
                self.free -= hot;
                self.hot.fill(hole, hot)
            }
            None => {
                self.top += hot;
                self.top - hot
            }
        };
        let cold_at = match cold_hole {
            Some(hole) => {
                self.free -= cold;
                self.cold.fill(hole, cold)
            }
            None => {
                self.low -= cold;
                self.low
            }
        };
        Some((hot_at, cold_at))
    }

    fn remove(&mut self, at: usize, len: usize) {
        self.free += len;
        let hot = at < self.top;
        let (at, len) = if hot {
            self.hot.join(at, len)
        } else {
            self.cold.join(at, len)
        };
        if hot && at + len == self.top {
            self.top = at;
            self.free -= len;
        } else if !hot && at == self.low {
            self.low = at + len;
            self.free -= len;
        } else if hot {
            self.hot.put(at, len);
        } else {
            self.cold.put(at, len);
        }
    }

    fn used(&self) -> usize {
        self.top - self.start + self.end - self.low - self.free
    }
}

pub struct CodeMemory {
    base: *mut u8,
    size: usize,
    /// The size of a piece (the last one can be smaller).
    piece: usize,
    pieces: Vec<Piece>,
    /// Bytes in use in all of them.
    used: usize,
    /// Bytes at the start that `clear` keeps (the trampoline).
    kept: usize,
    /// The pages can't be writable and executable at once. (On Apple
    /// Silicon the thread switches MAP_JIT pages instead.)
    #[cfg_attr(all(target_os = "macos", target_arch = "aarch64"), allow(dead_code))]
    toggle: bool,
}

impl CodeMemory {
    /// Reserve `size` bytes, in pieces of `piece` bytes.
    pub fn new(size: usize, piece: usize) -> io::Result<Self> {
        let (base, toggle) = map(size)?;
        let piece = piece.min(size);
        let mut mem = CodeMemory {
            base,
            size,
            piece,
            pieces: Vec::new(),
            used: 0,
            kept: 0,
            toggle,
        };
        mem.clear();
        Ok(mem)
    }

    /// Whether a block's code can be changed while translated code is on the
    /// call stack (`BlockData::sum_at`): without a system call that changes
    /// the pages' protection.
    pub fn patchable(&self) -> bool {
        !self.toggle
    }

    /// Find room for a block's `hot` and `cold` bytes, within a piece of
    /// each other, for `write` to fill. None if there is none.
    pub fn place(&mut self, hot: usize, cold: usize) -> Option<(*const u8, *const u8)> {
        let (hot, cold) = (hot.next_multiple_of(ALIGN), cold.next_multiple_of(ALIGN));
        let (hot_at, cold_at) = self.pieces.iter_mut().find_map(|p| p.place(hot, cold))?;
        self.used += hot + cold;
        // SAFETY: inside the mapping (or just behind it, for no bytes).
        unsafe { Some((self.base.add(hot_at), self.base.add(cold_at))) }
    }

    /// Fill `bytes.len()` bytes at `at`, which `place` gave.
    pub fn write(&mut self, at: *const u8, bytes: &[u8]) {
        let offset = (at as usize).wrapping_sub(self.base as usize);
        debug_assert!(offset < self.size && offset + bytes.len() <= self.size);
        // SAFETY: inside the mapping, and no translated code runs while we
        // write (the execution loop is in Rust here).
        unsafe {
            let dest = at as *mut u8;
            self.writable(dest, bytes.len(), true);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest, bytes.len());
            self.writable(dest, bytes.len(), false);
            dynasmrt::cache_control::synchronize_icache(std::slice::from_raw_parts(dest, bytes.len()));
        }
    }

    /// Place and write code that is all hot.
    pub fn add(&mut self, bytes: &[u8]) -> Option<*const u8> {
        let (at, _) = self.place(bytes.len(), 0)?;
        self.write(at, bytes);
        Some(at)
    }

    /// Write `bytes` over code at `at`, which is there already (a link's
    /// jump).
    pub fn patch(&mut self, at: *const u8, bytes: &[u8]) {
        self.write(at, bytes);
    }

    /// Give back the space of `len` bytes that `place` gave at `code`, for
    /// code added later. Nothing may run them any more.
    pub fn remove(&mut self, code: *const u8, len: usize) {
        if len == 0 {
            return;
        }
        let at = code as usize - self.base as usize;
        let len = len.next_multiple_of(ALIGN);
        debug_assert!(at >= self.kept);
        self.used -= len;
        self.pieces[at / self.piece].remove(at, len);
    }

    /// Keep what has been added so far through `clear`.
    pub fn keep(&mut self) {
        self.kept = self.pieces[0].top;
    }

    /// Forget everything added after `keep`.
    pub fn clear(&mut self) {
        // (Ends that are multiples of `ALIGN`, from which cold code goes
        // down.)
        self.pieces = (0..self.size)
            .step_by(self.piece)
            .map(|start| Piece::new(start, (start + self.piece).min(self.size) & !(ALIGN - 1)))
            .collect();
        self.pieces[0].top += self.kept;
        self.used = self.kept;
    }

    /// Bytes in use. (The engine asks after each block it translates or
    /// drops: `place` and `remove` keep count, as adding up the pieces
    /// reads all of them.)
    pub fn used(&self) -> usize {
        debug_assert_eq!(
            self.used,
            self.pieces.iter().map(Piece::used).sum::<usize>()
        );
        self.used
    }

    /// Make `len` bytes at `at` writable (or executable again).
    unsafe fn writable(&self, at: *mut u8, len: usize, write: bool) {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            let _ = (at, len);
            libc::pthread_jit_write_protect_np(if write { 0 } else { 1 });
        }
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        if self.toggle {
            unsafe { protect(at, len, write) };
        }
    }
}

/// Write `bytes` over a block's code at `at` while translated code is on the
/// call stack. The data and instruction cache lines they are in are brought
/// up to date, no others. Translated code runs on this thread alone, so no
/// block can be entered while its bytes change.
///
/// # Safety
/// `at` is inside the code of a live block of a `CodeMemory` that is
/// `patchable`, and the code there isn't what the call returns into.
#[cfg(target_arch = "aarch64")]
pub unsafe fn patch_running(at: *mut u8, bytes: &[u8]) {
    unsafe {
        #[cfg(target_os = "macos")]
        libc::pthread_jit_write_protect_np(0);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        #[cfg(target_os = "macos")]
        libc::pthread_jit_write_protect_np(1);
        let code = std::slice::from_raw_parts(at, bytes.len());
        dynasmrt::cache_control::synchronize_icache(code);
        // (Discards what the processor has fetched of them already.)
        dynasmrt::cache_control::prepare_for_execution(code);
    }
}

impl Drop for CodeMemory {
    fn drop(&mut self) {
        unsafe { unmap(self.base, self.size) };
    }
}

/// The page range covering `len` bytes at `at`.
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn page_span(at: *mut u8, len: usize) -> (*mut u8, usize) {
    let start = at as usize & !(PAGE - 1);
    let end = (at as usize + len).next_multiple_of(PAGE);
    (start as *mut u8, end - start)
}

#[cfg(unix)]
fn map(size: usize) -> io::Result<(*mut u8, bool)> {
    use libc::{MAP_ANONYMOUS, MAP_FAILED, MAP_PRIVATE, PROT_EXEC, PROT_READ, PROT_WRITE};
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let flags = MAP_PRIVATE | MAP_ANONYMOUS | libc::MAP_JIT;
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let flags = MAP_PRIVATE | MAP_ANONYMOUS;
    // SAFETY: an anonymous mapping at an address of the kernel's choice.
    unsafe {
        let p = libc::mmap(std::ptr::null_mut(), size, PROT_READ | PROT_WRITE | PROT_EXEC, flags, -1, 0);
        if p != MAP_FAILED {
            return Ok((p as *mut u8, false));
        }
        let p = libc::mmap(std::ptr::null_mut(), size, PROT_READ | PROT_EXEC, flags, -1, 0);
        if p == MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        // Pages may be made writable and never executable again (iOS and
        // tvOS without a debugger's JIT): `protect` would fail on the first
        // block, so find out now, while the interpreter can take over.
        let page = PAGE as libc::size_t;
        if libc::mprotect(p, page, PROT_READ | PROT_WRITE) != 0 || libc::mprotect(p, page, PROT_READ | PROT_EXEC) != 0
        {
            let e = io::Error::last_os_error();
            libc::munmap(p, size);
            return Err(e);
        }
        Ok((p as *mut u8, true))
    }
}

#[cfg(all(unix, not(all(target_os = "macos", target_arch = "aarch64"))))]
unsafe fn protect(at: *mut u8, len: usize, write: bool) {
    use libc::{PROT_EXEC, PROT_READ, PROT_WRITE};
    let (start, len) = page_span(at, len);
    let prot = if write { PROT_READ | PROT_WRITE } else { PROT_READ | PROT_EXEC };
    let ok = unsafe { libc::mprotect(start as *mut libc::c_void, len, prot) } == 0;
    assert!(ok, "mprotect of translated code failed: {}", io::Error::last_os_error());
}

#[cfg(unix)]
unsafe fn unmap(base: *mut u8, size: usize) {
    unsafe { libc::munmap(base as *mut libc::c_void, size) };
}

#[cfg(windows)]
fn map(size: usize) -> io::Result<(*mut u8, bool)> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, VirtualAlloc,
    };
    // SAFETY: a fresh allocation at an address of the system's choice.
    unsafe {
        let p = VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
        if !p.is_null() {
            return Ok((p as *mut u8, false));
        }
        let p = VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READ);
        if p.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok((p as *mut u8, true))
    }
}

#[cfg(windows)]
unsafe fn protect(at: *mut u8, len: usize, write: bool) {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualProtect};
    let (start, len) = page_span(at, len);
    let mut old = 0;
    let prot = if write { PAGE_READWRITE } else { PAGE_EXECUTE_READ };
    let ok = unsafe { VirtualProtect(start as *const _, len, prot, &mut old) } != 0;
    assert!(ok, "VirtualProtect of translated code failed: {}", io::Error::last_os_error());
}

#[cfg(windows)]
unsafe fn unmap(base: *mut u8, _size: usize) {
    use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
    unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_given_back_is_joined_with_its_neighbours_and_filled_again() {
        let mut mem = CodeMemory::new(4096, 4096).unwrap();
        let at = |mem: &CodeMemory, p: *const u8| p as usize - mem.base as usize;
        let a = mem.add(&[1; 40]).unwrap();
        let b = mem.add(&[2; 100]).unwrap();
        let c = mem.add(&[3; 16]).unwrap();
        let d = mem.add(&[4; 16]).unwrap();
        assert_eq!((at(&mem, a), at(&mem, b), at(&mem, c), at(&mem, d)), (0, 48, 160, 176));
        assert_eq!(mem.used(), 192);

        // A and B go: one hole of 160 bytes, whose start the smallest
        // code that fits takes.
        mem.remove(b, 100);
        mem.remove(a, 40);
        assert_eq!(mem.used(), 32);
        let e = mem.add(&[5; 120]).unwrap();
        assert_eq!(at(&mem, e), 0);
        // Too big for the 32 bytes left of it: after everything.
        let f = mem.add(&[6; 40]).unwrap();
        assert_eq!(at(&mem, f), 192);
        assert_eq!(mem.used(), 128 + 32 + 48);

        // Space given back at the end, and the hole before it with it,
        // goes back to the free space there.
        mem.remove(f, 40);
        mem.remove(d, 16);
        mem.remove(c, 16);
        assert_eq!(mem.used(), 128);
        assert_eq!(mem.add(&[7; 64]).map(|p| at(&mem, p)), Some(128));
    }

    #[test]
    fn hot_and_cold_code_grow_towards_each_other_in_one_piece() {
        // Two pieces of 256 bytes. What `keep` keeps is in the first.
        let mut mem = CodeMemory::new(512, 256).unwrap();
        let at = |mem: &CodeMemory, p: *const u8| p as usize - mem.base as usize;
        let place = |mem: &mut CodeMemory, hot, cold| {
            mem.place(hot, cold).map(|(h, c)| (at(mem, h), at(mem, c)))
        };
        mem.add(&[0; 16]).unwrap();
        mem.keep();
        let a = place(&mut mem, 60, 40);
        let b = place(&mut mem, 16, 16);
        assert_eq!((a, b), (Some((16, 208)), Some((80, 192))));
        // 96 bytes are left between them. A block whose parts don't both
        // fit there goes into the next piece as a whole.
        assert_eq!(place(&mut mem, 64, 48), Some((256, 464)));
        assert_eq!(mem.used(), 16 + 64 + 48 + 32 + 112);

        // A goes. Its hot hole takes the hot code of the next block, its
        // cold one the cold code, whichever is left.
        let p = |mem: &CodeMemory, at: usize| unsafe { mem.base.add(at) as *const u8 };
        let (hot, cold) = (p(&mem, 16), p(&mem, 208));
        mem.remove(hot, 60);
        mem.remove(cold, 40);
        assert_eq!(place(&mut mem, 32, 64), Some((16, 128)));
        assert_eq!(place(&mut mem, 16, 48), Some((48, 208)));
        // B goes. Its hot code was the last, so the hole before it goes back
        // to the free space with it. Its cold code leaves a hole.
        let (hot, cold) = (p(&mem, 80), p(&mem, 192));
        mem.remove(hot, 16);
        mem.remove(cold, 16);
        assert_eq!(place(&mut mem, 48, 16), Some((64, 192)));
        // Nothing is left for a big one until all is thrown away.
        assert_eq!(place(&mut mem, 200, 100), None);
        mem.clear();
        assert_eq!(mem.used(), 16);
        assert_eq!(place(&mut mem, 16, 0).map(|(hot, _)| hot), Some(16));
    }

    #[test]
    fn a_smaller_last_piece_is_filled_and_its_space_given_back() {
        // Pieces of 256, 256 and 88 bytes. The last one's cold code starts
        // from a multiple of 16, 8 bytes before its end.
        let mut mem = CodeMemory::new(600, 256).unwrap();
        let base = mem.base as usize;
        let place = |mem: &mut CodeMemory, hot, cold| {
            let (hot, cold) = mem.place(hot, cold)?;
            Some((hot as usize - base, cold as usize - base))
        };
        assert_eq!(place(&mut mem, 200, 40), Some((0, 208)));
        assert_eq!(place(&mut mem, 200, 40), Some((256, 464)));
        assert_eq!(place(&mut mem, 40, 40), None);
        assert_eq!(place(&mut mem, 16, 40), Some((512, 544)));
        assert_eq!(mem.used(), 256 + 256 + 64);

        // Each address leads back to its piece, at both ends of it.
        let at = |at: usize| (base + at) as *const u8;
        mem.remove(at(512), 16);
        mem.remove(at(544), 40);
        assert_eq!(place(&mut mem, 32, 48), Some((512, 544)));
        mem.remove(at(464), 40);
        mem.remove(at(256), 200);
        assert_eq!(place(&mut mem, 240, 16), Some((256, 496)));
        assert_eq!(mem.used(), 256 + 256 + 80);
    }
}
