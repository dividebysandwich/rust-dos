//! Thread local storage, heaps and the interlocked functions, which are
//! x86 code.

use super::{
    ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY, FALSE, TRUE, set_error,
};
use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::win32::heap::Heap;
use crate::win32::loader::{TLS_ARRAY, TLS_SLOTS};
use crate::win32::memory::Memory;
use crate::win32::{process, with_process};

const TLS_OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// HeapCreate's, HeapAlloc's and HeapReAlloc's flags.
const HEAP_NO_SERIALIZE: u32 = 0x01;
const HEAP_GENERATE_EXCEPTIONS: u32 = 0x04;
pub(super) const HEAP_ZERO_MEMORY: u32 = 0x08;
pub(super) const HEAP_REALLOC_IN_PLACE_ONLY: u32 = 0x10;
/// The exception HEAP_GENERATE_EXCEPTIONS raises.
const STATUS_NO_MEMORY: u32 = 0xC000_0017;

/// The address of the thread's TLS slot `index`.
fn slot(cpu: &mut Cpu, index: u32) -> u32 {
    process(cpu).tib + TLS_ARRAY + 4 * index
}

/// The lowest free slot, its value set to 0.
pub(super) fn tls_alloc(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let used = process(cpu).tls_used;
    let Some(index) = (0..TLS_SLOTS).find(|&i| used & 1 << i == 0) else {
        return Some(TLS_OUT_OF_INDEXES);
    };
    super::threads::clear_tls_slot(cpu, index);
    process(cpu).tls_used |= 1 << index;
    Some(index)
}

pub(super) fn tls_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let index = args[0];
    if index >= TLS_SLOTS || process(cpu).tls_used & 1 << index == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    process(cpu).tls_used &= !(1 << index);
    super::threads::clear_tls_slot(cpu, index);
    Some(TRUE)
}

// TlsGetValue and TlsSetValue are x86 code, Windows 98 SE's: they read
// and write the slot in the TIB that `fs:[18h]` points to, with no trap,
// and TlsGetValue clears the last error there, so that a value of 0 can
// be told from a failure. Neither checks that the slot was allocated. The
// handlers below are for states saved when the functions were traps.

/// TlsGetValue(index): the value in the thread's slot `index`.
pub(super) const TLS_GET_VALUE: &[u8] = &[
    0x8B, 0x4C, 0x24, 0x04, //                   mov ecx, [esp+4]
    0x64, 0x8B, 0x15, 0x18, 0x00, 0x00, 0x00, // mov edx, fs:[18h]
    0x83, 0xF9, 0x50, //                         cmp ecx, 50h
    0x73, 0x11, //                               jae bad
    0x8B, 0x84, 0x8A, 0x88, 0x00, 0x00, 0x00, // mov eax, [edx+ecx*4+88h]
    0xC7, 0x42, 0x60, 0x00, 0x00, 0x00, 0x00, // mov dword [edx+60h], 0
    0xC2, 0x04, 0x00, //                         ret 4
    0xC7, 0x42, 0x60, 0x57, 0x00, 0x00, 0x00, // bad: mov dword [edx+60h], 57h
    0x31, 0xC0, //                               xor eax, eax
    0xC2, 0x04, 0x00, //                         ret 4
];

/// TlsSetValue(index, value): TRUE, or FALSE for an index past the
/// slots.
pub(super) const TLS_SET_VALUE: &[u8] = &[
    0x8B, 0x4C, 0x24, 0x04, //                   mov ecx, [esp+4]
    0x64, 0x8B, 0x15, 0x18, 0x00, 0x00, 0x00, // mov edx, fs:[18h]
    0x83, 0xF9, 0x50, //                         cmp ecx, 50h
    0x73, 0x13, //                               jae bad
    0x8B, 0x44, 0x24, 0x08, //                   mov eax, [esp+8]
    0x89, 0x84, 0x8A, 0x88, 0x00, 0x00, 0x00, // mov [edx+ecx*4+88h], eax
    0xB8, 0x01, 0x00, 0x00, 0x00, //             mov eax, 1
    0xC2, 0x08, 0x00, //                         ret 8
    0xC7, 0x42, 0x60, 0x57, 0x00, 0x00, 0x00, // bad: mov dword [edx+60h], 57h
    0x31, 0xC0, //                               xor eax, eax
    0xC2, 0x08, 0x00, //                         ret 8
];

/// The value in slot `args[0]`, the last error cleared.
pub(super) fn tls_get_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] >= TLS_SLOTS {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let at = slot(cpu, args[0]);
    let value = cpu.bus.guest_read_32(at);
    set_error(cpu, 0);
    Some(value)
}

pub(super) fn tls_set_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] >= TLS_SLOTS {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let at = slot(cpu, args[0]);
    cpu.bus.guest_write_32(at, args[1]);
    Some(TRUE)
}

pub(super) fn get_process_heap(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(process(cpu).heap.base)
}

/// Run `f` with the running process's heap `handle` and its memory. None
/// if there is no such heap.
fn with_heap<T>(
    cpu: &mut Cpu,
    handle: u32,
    f: impl FnOnce(&mut Heap, &mut Memory, &mut Bus) -> T,
) -> Option<T> {
    with_process(cpu, |p, bus| {
        let heap = if p.heap.base == handle {
            &mut p.heap
        } else {
            p.heaps.iter_mut().find(|h| h.base == handle)?
        };
        Some(f(heap, &mut p.memory, bus))
    })
}

/// A block of `size` bytes in `heap`, zeroed with HEAP_ZERO_MEMORY; or the
/// error code.
pub(super) fn alloc(cpu: &mut Cpu, heap: u32, flags: u32, size: u32) -> Result<u32, u32> {
    match with_heap(cpu, heap, |h, m, bus| h.alloc(m, bus, size)) {
        None => Err(ERROR_INVALID_HANDLE),
        Some(None) => Err(ERROR_NOT_ENOUGH_MEMORY),
        Some(Some(at)) => {
            if flags & HEAP_ZERO_MEMORY != 0 {
                with_process(cpu, |p, bus| p.memory.zero(bus, at, size));
            }
            Ok(at)
        }
    }
}

/// Give the block at `at` of `heap` back.
pub(super) fn free(cpu: &mut Cpu, heap: u32, at: u32) -> Result<(), u32> {
    match with_heap(cpu, heap, |h, m, bus| at == 0 || h.free(m, bus, at)) {
        None => Err(ERROR_INVALID_HANDLE),
        Some(false) => Err(ERROR_INVALID_PARAMETER),
        Some(true) => Ok(()),
    }
}

/// The size of the block at `at` of `heap`.
pub(super) fn size(cpu: &mut Cpu, heap: u32, at: u32) -> Result<u32, u32> {
    match with_heap(cpu, heap, |h, _, _| h.size(at)) {
        None => Err(ERROR_INVALID_HANDLE),
        Some(None) => Err(ERROR_INVALID_PARAMETER),
        Some(Some(size)) => Ok(size),
    }
}

/// The block at `at` of `heap` made `size` bytes long: where it is if
/// there is room after it, else moved, unless HEAP_REALLOC_IN_PLACE_ONLY
/// says not to. With HEAP_ZERO_MEMORY the bytes it gains are zeroed. A
/// block with a range of its own (`Heap::adopt`), as a DirectDraw
/// surface's, can't be resized or moved: ERROR_INVALID_PARAMETER, as
/// when it is freed.
pub(super) fn realloc(
    cpu: &mut Cpu,
    heap: u32,
    flags: u32,
    at: u32,
    size: u32,
) -> Result<u32, u32> {
    let old = self::size(cpu, heap, at)?;
    let in_place = with_heap(cpu, heap, |h, m, bus| {
        if h.resize_in_place(m, bus, at, size) {
            Ok(true)
        } else if h.is_alone(at) {
            // `free` would leave it, and the copy would be a second block.
            Err(ERROR_INVALID_PARAMETER)
        } else {
            Ok(false)
        }
    })
    .ok_or(ERROR_INVALID_HANDLE)??;
    let to = if in_place {
        at
    } else if flags & HEAP_REALLOC_IN_PLACE_ONLY != 0 {
        return Err(ERROR_NOT_ENOUGH_MEMORY);
    } else {
        let to = alloc(cpu, heap, 0, size)?;
        let mut data = vec![0; old.min(size) as usize];
        cpu.bus.guest_read_bytes(at, &mut data);
        cpu.bus.guest_write_bytes(to, &data);
        let _ = free(cpu, heap, at);
        to
    };
    if flags & HEAP_ZERO_MEMORY != 0 && size > old {
        with_process(cpu, |p, bus| p.memory.zero(bus, to + old, size - old));
    }
    Ok(to)
}

/// What a heap function that failed with `error` returns, 0: the last
/// error set, or with HEAP_GENERATE_EXCEPTIONS (in `flags` or the heap's
/// own) for want of memory, STATUS_NO_MEMORY raised. `args` is how many
/// arguments the function takes.
fn failed(cpu: &mut Cpu, heap: u32, flags: u32, error: u32, args: u32) -> Option<u32> {
    let own = with_heap(cpu, heap, |h, _, _| h.flags).unwrap_or(0);
    if error == ERROR_NOT_ENOUGH_MEMORY && (flags | own) & HEAP_GENERATE_EXCEPTIONS != 0 {
        return super::super::seh::raise_on_return(cpu, args, STATUS_NO_MEMORY);
    }
    set_error(cpu, error);
    Some(0)
}

pub(super) fn heap_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[heap, flags, size] = args else {
        unreachable!()
    };
    match alloc(cpu, heap, flags, size) {
        Ok(at) => Some(at),
        Err(error) => failed(cpu, heap, flags, error, 3),
    }
}

pub(super) fn heap_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[heap, _, at] = args else { unreachable!() };
    match free(cpu, heap, at) {
        Ok(()) => Some(TRUE),
        Err(error) => {
            set_error(cpu, error);
            Some(FALSE)
        }
    }
}

pub(super) fn heap_realloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[heap, flags, at, size] = args else {
        unreachable!()
    };
    match realloc(cpu, heap, flags, at, size) {
        Ok(to) => Some(to),
        Err(error) => failed(cpu, heap, flags, error, 4),
    }
}

pub(super) fn heap_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[heap, _, at] = args else { unreachable!() };
    match size(cpu, heap, at) {
        Ok(size) => Some(size),
        Err(error) => {
            set_error(cpu, error);
            Some(u32::MAX)
        }
    }
}

/// HeapCreate(flags, initial, maximum): a heap of `maximum` bytes, or with
/// 0 one that grows, `initial` bytes of it committed. Its handle is its
/// address, as on Windows 95.
pub(super) fn heap_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[flags, initial, max] = args else {
        unreachable!()
    };
    let created = with_process(cpu, |p, bus| {
        let mut heap = Heap::create(&mut p.memory, bus, initial, max)?;
        heap.flags = flags & (HEAP_NO_SERIALIZE | HEAP_GENERATE_EXCEPTIONS);
        let base = heap.base;
        p.heaps.push(heap);
        Some(base)
    });
    match created {
        Some(base) => Some(base),
        None => {
            set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
            Some(0)
        }
    }
}

/// HeapDestroy(heap): its memory goes. The process heap stays.
pub(super) fn heap_destroy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    let destroyed = with_process(cpu, |p, bus| {
        let i = p.heaps.iter().position(|h| h.base == handle)?;
        let mut heap = p.heaps.remove(i);
        heap.destroy(&mut p.memory, bus);
        Some(())
    });
    if destroyed.is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    cpu.tlb.flush();
    Some(TRUE)
}

/// HeapValidate(heap, flags, block): whether the block is one of the
/// heap's, or with NULL whether the heap is there. Blocks' sizes are kept
/// outside the heap's memory, so there is nothing in it to spoil.
pub(super) fn heap_validate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[heap, _, at] = args else { unreachable!() };
    match with_heap(cpu, heap, |h, _, _| at == 0 || h.has(at)) {
        Some(valid) => Some(valid as u32),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(FALSE)
        }
    }
}

/// HeapCompact(heap, flags): the size of the largest block it could give
/// out without growing.
pub(super) fn heap_compact(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match with_heap(cpu, args[0], |h, _, _| h.largest_free()) {
        Some(size) => Some(size),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(0)
        }
    }
}

/// HeapLock and HeapUnlock: one thread runs at a time between traps, so
/// there is nothing to hold; they succeed for any heap there is.
pub(super) fn heap_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match with_heap(cpu, args[0], |_, _, _| ()) {
        Some(()) => Some(TRUE),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(FALSE)
        }
    }
}

/// GetProcessHeaps(count, heaps): the process heap and those HeapCreate
/// made, as many as fit in the array; how many there are.
pub(super) fn get_process_heaps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[count, array] = args else {
        unreachable!()
    };
    let process = process(cpu);
    let heaps: Vec<u32> = std::iter::once(process.heap.base)
        .chain(process.heaps.iter().map(|h| h.base))
        .collect();
    for (i, &heap) in heaps.iter().take(count as usize).enumerate() {
        cpu.bus
            .guest_write_32(array.wrapping_add(4 * i as u32), heap);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(heaps.len() as u32)
}

// The interlocked functions are x86 code, so that the recompiler runs
// them with the program's code instead of trapping on every call. A
// thread is switched only between instructions, and each function
// changes the variable in one (XADD, XCHG or CMPXCHG), so none needs a
// LOCK prefix on the one emulated processor. XADD and CMPXCHG need a 486,
// as Windows 98 does. Windows 95 has only the first three, and its
// InterlockedIncrement and Decrement return only the new value's sign,
// which the new value agrees with. The handlers below are for states
// saved when the functions were traps, whose memory still has those
// stubs.

/// InterlockedIncrement(at): the variable's new value.
pub(super) const INTERLOCKED_INCREMENT: &[u8] = &[
    0x8B, 0x54, 0x24, 0x04, //       mov edx, [esp+4]
    0xB8, 0x01, 0x00, 0x00, 0x00, // mov eax, 1
    0x0F, 0xC1, 0x02, //             xadd [edx], eax
    0x40, //                         inc eax
    0xC2, 0x04, 0x00, //             ret 4
];

/// InterlockedDecrement(at): the variable's new value.
pub(super) const INTERLOCKED_DECREMENT: &[u8] = &[
    0x8B, 0x54, 0x24, 0x04, //       mov edx, [esp+4]
    0xB8, 0xFF, 0xFF, 0xFF, 0xFF, // mov eax, -1
    0x0F, 0xC1, 0x02, //             xadd [edx], eax
    0x48, //                         dec eax
    0xC2, 0x04, 0x00, //             ret 4
];

/// InterlockedExchange(at, value): the variable's old value.
pub(super) const INTERLOCKED_EXCHANGE: &[u8] = &[
    0x8B, 0x54, 0x24, 0x04, // mov edx, [esp+4]
    0x8B, 0x44, 0x24, 0x08, // mov eax, [esp+8]
    0x87, 0x02, //             xchg [edx], eax
    0xC2, 0x08, 0x00, //       ret 8
];

/// InterlockedCompareExchange(at, exchange, comperand): the variable's
/// old value, `exchange` stored where it was `comperand`.
pub(super) const INTERLOCKED_COMPARE_EXCHANGE: &[u8] = &[
    0x8B, 0x54, 0x24, 0x04, // mov edx, [esp+4]
    0x8B, 0x4C, 0x24, 0x08, // mov ecx, [esp+8]
    0x8B, 0x44, 0x24, 0x0C, // mov eax, [esp+0Ch]
    0x0F, 0xB1, 0x0A, //       cmpxchg [edx], ecx
    0xC2, 0x0C, 0x00, //       ret 0Ch
];

/// InterlockedExchangeAdd(at, value): the variable's old value, `value`
/// added.
pub(super) const INTERLOCKED_EXCHANGE_ADD: &[u8] = &[
    0x8B, 0x54, 0x24, 0x04, // mov edx, [esp+4]
    0x8B, 0x44, 0x24, 0x08, // mov eax, [esp+8]
    0x0F, 0xC1, 0x02, //       xadd [edx], eax
    0xC2, 0x08, 0x00, //       ret 8
];

/// Add `delta` to the variable at `at`: its new value.
fn interlocked_add(cpu: &mut Cpu, at: u32, delta: i32) -> Option<u32> {
    let value = cpu.bus.guest_read_32(at).wrapping_add(delta as u32);
    cpu.bus.guest_write_32(at, value);
    Some(value)
}

pub(super) fn interlocked_increment(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    interlocked_add(cpu, args[0], 1)
}

pub(super) fn interlocked_decrement(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    interlocked_add(cpu, args[0], -1)
}

/// Store `args[1]` in the variable at `args[0]`: its old value.
pub(super) fn interlocked_exchange(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let old = cpu.bus.guest_read_32(args[0]);
    cpu.bus.guest_write_32(args[0], args[1]);
    Some(old)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_x86::code_asm::*;

    /// The interlocked functions' bytes are the instructions their
    /// comments list, assembled.
    #[test]
    fn the_interlocked_functions_are_their_listings() {
        let assemble = |f: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
            let mut a = CodeAssembler::new(32).unwrap();
            f(&mut a).unwrap();
            a.assemble(0).unwrap()
        };
        let increment = assemble(&|a| {
            a.mov(edx, dword_ptr(esp + 4))?;
            a.mov(eax, 1)?;
            a.xadd(dword_ptr(edx), eax)?;
            a.inc(eax)?;
            a.ret_1(4)
        });
        assert_eq!(increment, INTERLOCKED_INCREMENT);
        let decrement = assemble(&|a| {
            a.mov(edx, dword_ptr(esp + 4))?;
            a.mov(eax, -1)?;
            a.xadd(dword_ptr(edx), eax)?;
            a.dec(eax)?;
            a.ret_1(4)
        });
        assert_eq!(decrement, INTERLOCKED_DECREMENT);
        let exchange = assemble(&|a| {
            a.mov(edx, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.xchg(dword_ptr(edx), eax)?;
            a.ret_1(8)
        });
        assert_eq!(exchange, INTERLOCKED_EXCHANGE);
        let compare_exchange = assemble(&|a| {
            a.mov(edx, dword_ptr(esp + 4))?;
            a.mov(ecx, dword_ptr(esp + 8))?;
            a.mov(eax, dword_ptr(esp + 0xC))?;
            a.cmpxchg(dword_ptr(edx), ecx)?;
            a.ret_1(0xC)
        });
        assert_eq!(compare_exchange, INTERLOCKED_COMPARE_EXCHANGE);
        let exchange_add = assemble(&|a| {
            a.mov(edx, dword_ptr(esp + 4))?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.xadd(dword_ptr(edx), eax)?;
            a.ret_1(8)
        });
        assert_eq!(exchange_add, INTERLOCKED_EXCHANGE_ADD);
    }

    /// TlsGetValue's, TlsSetValue's, GetLastError's and SetLastError's
    /// bytes are their listings, with the slots and the last error where
    /// the TIB has them.
    #[test]
    fn the_tls_and_last_error_functions_are_their_listings() {
        use crate::win32::loader::{TIB_LAST_ERROR, TLS_ARRAY};
        let assemble = |f: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
            let mut a = CodeAssembler::new(32).unwrap();
            f(&mut a).unwrap();
            a.assemble(0).unwrap()
        };
        let slot = || dword_ptr(edx + ecx * 4 + TLS_ARRAY as i32);
        let error = || dword_ptr(edx + TIB_LAST_ERROR as i32);
        let get = assemble(&|a| {
            let mut bad = a.create_label();
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(edx, dword_ptr(0x18).fs())?;
            a.cmp(ecx, TLS_SLOTS as i32)?;
            a.jae(bad)?;
            a.mov(eax, slot())?;
            a.mov(error(), 0)?;
            a.ret_1(4)?;
            a.set_label(&mut bad)?;
            a.mov(error(), ERROR_INVALID_PARAMETER as i32)?;
            a.xor(eax, eax)?;
            a.ret_1(4)
        });
        assert_eq!(get, TLS_GET_VALUE);
        let set = assemble(&|a| {
            let mut bad = a.create_label();
            a.mov(ecx, dword_ptr(esp + 4))?;
            a.mov(edx, dword_ptr(0x18).fs())?;
            a.cmp(ecx, TLS_SLOTS as i32)?;
            a.jae(bad)?;
            a.mov(eax, dword_ptr(esp + 8))?;
            a.mov(slot(), eax)?;
            a.mov(eax, 1)?;
            a.ret_1(8)?;
            a.set_label(&mut bad)?;
            a.mov(error(), ERROR_INVALID_PARAMETER as i32)?;
            a.xor(eax, eax)?;
            a.ret_1(8)
        });
        assert_eq!(set, TLS_SET_VALUE);
        let get_error = assemble(&|a| {
            a.mov(edx, dword_ptr(0x18).fs())?;
            a.mov(eax, error())?;
            a.ret()
        });
        assert_eq!(get_error, super::super::GET_LAST_ERROR);
        let set_error = assemble(&|a| {
            a.mov(eax, dword_ptr(esp + 4))?;
            a.mov(edx, dword_ptr(0x18).fs())?;
            a.mov(error(), eax)?;
            a.ret_1(4)
        });
        assert_eq!(set_error, super::super::SET_LAST_ERROR);
    }
}
