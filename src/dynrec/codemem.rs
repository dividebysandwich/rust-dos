//! Executable memory for translated code: one region reserved up front,
//! filled from the start, with the space of code thrown away given back
//! for new code, and emptied all at once when nothing fits.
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
            None if self.top + len <= self.size => {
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

    /// Whether `patch_running` can write here: without a system call that
    /// changes the pages' protection.
    pub fn patchable(&self) -> bool {
        !self.toggle && cfg!(target_arch = "aarch64")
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
}
