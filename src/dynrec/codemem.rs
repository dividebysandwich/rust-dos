//! Executable memory for translated code: one region reserved up front,
//! filled from the start, with the space of code thrown away given back
//! for new code, and emptied all at once when nothing fits.
//!
//! The region is address space only until code is written to it. Windows
//! counts committed memory against the system's commit limit whether or
//! not it was touched, so there the region is reserved, and committed in
//! steps of `COMMIT_STEP` as the code reaches it. On Linux the mapping
//! takes `MAP_NORESERVE`, which keeps it out of the overcommit check by
//! default; with strict overcommit (`vm.overcommit_memory=2`) the kernel
//! counts all of it anyway, and where it refuses the reservation the
//! recompiler asks for less (`MIN_CODE_SIZE` in `dynrec`).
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
/// Bytes committed at a time on Windows, as code reaches them.
#[cfg(windows)]
const COMMIT_STEP: usize = 4 << 20;

pub struct CodeMemory {
    base: *mut u8,
    size: usize,
    /// Bytes handed out from the start, holes included.
    top: usize,
    /// Bytes at the start that `clear` keeps (the trampoline).
    kept: usize,
    /// Space given back below `top`, by offset (to its length) and by
    /// (length, offset), for the smallest that fits.
    holes: BTreeMap<usize, usize>,
    by_len: BTreeSet<(usize, usize)>,
    /// Bytes in the holes.
    free: usize,
    /// Bytes at the start that are committed (Windows).
    #[cfg(windows)]
    committed: usize,
    /// The pages can't be writable and executable at once. (On Apple
    /// Silicon the thread switches MAP_JIT pages instead.)
    #[cfg_attr(all(target_os = "macos", target_arch = "aarch64"), allow(dead_code))]
    toggle: bool,
}

impl CodeMemory {
    /// Reserve `size` bytes.
    pub fn new(size: usize) -> io::Result<Self> {
        let (base, toggle) = map(size)?;
        Ok(CodeMemory {
            base,
            size,
            top: 0,
            kept: 0,
            holes: BTreeMap::new(),
            by_len: BTreeSet::new(),
            free: 0,
            // `map` commits the first step.
            #[cfg(windows)]
            committed: COMMIT_STEP.min(size),
            toggle,
        })
    }

    /// Place `bytes` in the smallest hole they fit, else after everything,
    /// and return where they went, or None if they don't fit.
    pub fn add(&mut self, bytes: &[u8]) -> Option<*const u8> {
        let len = bytes.len().next_multiple_of(ALIGN);
        let at = match self.by_len.range((len, 0)..).next().copied() {
            Some((hole, at)) => {
                self.take_hole(at, hole);
                if hole > len {
                    self.put_hole(at + len, hole - len);
                }
                at
            }
            None if self.top + len <= self.size && self.commit(self.top + len) => {
                self.top += len;
                self.top - len
            }
            None => return None,
        };
        // SAFETY: at..at+len is inside the mapping, and no translated code
        // runs while we write (the execution loop is in Rust here).
        unsafe {
            let dest = self.base.add(at);
            self.writable(dest, bytes.len(), true);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest, bytes.len());
            self.writable(dest, bytes.len(), false);
            dynasmrt::cache_control::synchronize_icache(std::slice::from_raw_parts(dest, bytes.len()));
        }
        Some(unsafe { self.base.add(at) as *const u8 })
    }

    /// Make sure the first `end` bytes are committed: false if the system
    /// has no more to give, and the code doesn't fit.
    #[cfg(windows)]
    fn commit(&mut self, end: usize) -> bool {
        if end <= self.committed {
            return true;
        }
        let to = end.next_multiple_of(COMMIT_STEP).min(self.size);
        let prot = if self.toggle { PAGE_EXECUTE_READ } else { PAGE_EXECUTE_READWRITE };
        // SAFETY: within the reserved region.
        let at = unsafe { self.base.add(self.committed) };
        if !unsafe { commit(at, to - self.committed, prot) } {
            return false;
        }
        self.committed = to;
        true
    }

    /// The mapping is in use as it is touched.
    #[cfg(not(windows))]
    fn commit(&mut self, _end: usize) -> bool {
        true
    }

    /// Write `bytes` over code at `at`, which `add` placed (a link's jump).
    pub fn patch(&mut self, at: *const u8, bytes: &[u8]) {
        debug_assert!(at as usize >= self.base as usize && at as usize + bytes.len() <= self.base as usize + self.top);
        // SAFETY: inside code `add` placed, and no translated code runs
        // while we write.
        unsafe {
            let dest = at as *mut u8;
            self.writable(dest, bytes.len(), true);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest, bytes.len());
            self.writable(dest, bytes.len(), false);
            dynasmrt::cache_control::synchronize_icache(std::slice::from_raw_parts(dest, bytes.len()));
        }
    }

    /// Give back the space of `len` bytes that `add` placed at `code`, for
    /// code added later. Nothing may run them any more.
    pub fn remove(&mut self, code: *const u8, len: usize) {
        let mut at = code as usize - self.base as usize;
        let mut len = len.next_multiple_of(ALIGN);
        debug_assert!(at >= self.kept && at + len <= self.top);
        // One hole with its neighbours.
        if let Some((&before, &n)) = self.holes.range(..at).next_back()
            && before + n == at
        {
            self.take_hole(before, n);
            at = before;
            len += n;
        }
        if let Some(&n) = self.holes.get(&(at + len)) {
            self.take_hole(at + len, n);
            len += n;
        }
        if at + len == self.top {
            self.top = at;
        } else {
            self.put_hole(at, len);
        }
    }

    fn put_hole(&mut self, at: usize, len: usize) {
        self.holes.insert(at, len);
        self.by_len.insert((len, at));
        self.free += len;
    }

    fn take_hole(&mut self, at: usize, len: usize) {
        self.holes.remove(&at);
        self.by_len.remove(&(len, at));
        self.free -= len;
    }

    /// Keep what has been added so far through `clear`.
    pub fn keep(&mut self) {
        self.kept = self.top;
    }

    /// Forget everything added after `keep`.
    pub fn clear(&mut self) {
        self.top = self.kept;
        self.holes.clear();
        self.by_len.clear();
        self.free = 0;
    }

    /// Bytes in use.
    pub fn used(&self) -> usize {
        self.top - self.free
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
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let flags = MAP_PRIVATE | MAP_ANONYMOUS | libc::MAP_NORESERVE;
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        target_os = "linux",
        target_os = "android"
    )))]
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
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE};

/// Reserve `size` bytes, and commit the first step, which also finds out
/// whether pages may be writable and executable at once.
#[cfg(windows)]
fn map(size: usize) -> io::Result<(*mut u8, bool)> {
    use windows_sys::Win32::System::Memory::{MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc};
    // SAFETY: a fresh reservation at an address of the system's choice,
    // and a commit within it.
    unsafe {
        let p = VirtualAlloc(std::ptr::null(), size, MEM_RESERVE, PAGE_NOACCESS) as *mut u8;
        if p.is_null() {
            return Err(io::Error::last_os_error());
        }
        let first = COMMIT_STEP.min(size);
        if commit(p, first, PAGE_EXECUTE_READWRITE) {
            return Ok((p, false));
        }
        if commit(p, first, PAGE_EXECUTE_READ) {
            return Ok((p, true));
        }
        let e = io::Error::last_os_error();
        unmap(p, size);
        Err(e)
    }
}

/// Commit `len` bytes of the reservation at `at`.
#[cfg(windows)]
unsafe fn commit(at: *mut u8, len: usize, prot: u32) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, VirtualAlloc};
    !unsafe { VirtualAlloc(at as *const _, len, MEM_COMMIT, prot) }.is_null()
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
        let mut mem = CodeMemory::new(4096).unwrap();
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

    /// Code goes past the part committed at first (on Windows, where the
    /// rest is committed as code reaches it) up to the end of the
    /// reservation, and no further.
    #[test]
    fn code_fills_the_whole_reservation() {
        let mut mem = CodeMemory::new(12 << 20).unwrap();
        let block = vec![0xC3; 3 << 20];
        let mut last = std::ptr::null();
        for _ in 0..4 {
            last = mem.add(&block).expect("room");
        }
        // SAFETY: written by `add` just now, and readable.
        assert_eq!(unsafe { *last.add(block.len() - 1) }, 0xC3);
        assert!(mem.add(&[0xC3; 16]).is_none());
    }
}
