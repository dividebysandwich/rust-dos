//! Text between code pages and Unicode (UTF-16), which Windows 95 converts
//! though it has few other Unicode functions; the code pages themselves;
//! and the lstr functions on strings.

use super::utf::{Converted, Utf};
use super::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error};
use crate::cpu::Cpu;
use crate::win32::convert;
use crate::win32::nls::{self, CodePage};

/// Error codes of the text and locale functions.
pub(super) const ERROR_INVALID_FLAGS: u32 = 1004;
const ERROR_NO_UNICODE_TRANSLATION: u32 = 1113;

/// MultiByteToWideChar's flags.
const MB_PRECOMPOSED: u32 = 0x01;
const MB_COMPOSITE: u32 = 0x02;
const MB_USEGLYPHCHARS: u32 = 0x04;
const MB_ERR_INVALID_CHARS: u32 = 0x08;

/// WideCharToMultiByte's flags.
const WC_DISCARDNS: u32 = 0x10;
const WC_SEPCHARS: u32 = 0x20;
const WC_DEFAULTCHAR: u32 = 0x40;
const WC_COMPOSITECHECK: u32 = 0x200;
const WC_NO_BEST_FIT_CHARS: u32 = 0x400;

/// How far a string is read looking for its end before it counts as
/// having none.
const LONGEST: usize = 0x10_0000;

/// The `len` units of the string at `at`, or with -1 (any negative
/// length) up to and with its terminating zero. `unit` is its units'
/// size, 1 or 2 bytes.
pub(super) fn read_units(cpu: &mut Cpu, at: u32, len: u32, unit: u32) -> Option<Vec<u16>> {
    let read = |cpu: &mut Cpu, i: u32| match unit {
        1 => cpu.bus.guest_read_8(at.wrapping_add(i)) as u16,
        _ => cpu.bus.guest_read_16(at.wrapping_add(2 * i)),
    };
    let mut units = Vec::new();
    if (len as i32) < 0 {
        loop {
            let c = read(cpu, units.len() as u32);
            units.push(c);
            if c == 0 || cpu.bus.guest_faulted() || units.len() > LONGEST {
                break;
            }
        }
    } else {
        // A length past the memory there ends at the first fault.
        for i in 0..len {
            units.push(read(cpu, i));
            if cpu.bus.guest_faulted() {
                break;
            }
        }
    }
    (!cpu.bus.guest_faulted()).then_some(units)
}

/// The bytes of the string at `at` up to its zero, without it.
pub(super) fn read_string(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    let bytes = cpu.bus.guest_read_asciiz(at, LONGEST);
    (!cpu.bus.guest_faulted()).then_some(bytes)
}

/// The UTF-16 string at `at` up to its zero, without it.
pub(super) fn read_wide_string(cpu: &mut Cpu, at: u32) -> Option<Vec<u16>> {
    let mut units = read_units(cpu, at, u32::MAX, 2)?;
    if units.last() == Some(&0) {
        units.pop();
    }
    Some(units)
}

/// Text in the system's ANSI code page as UTF-16, and back, a character
/// the code page lacks becoming '?'.
pub(super) fn ansi_to_wide(cpu: &Cpu, bytes: &[u8]) -> Vec<u16> {
    nls::ansi(cpu).decode(bytes)
}

pub(super) fn wide_to_ansi(cpu: &Cpu, units: &[u16]) -> Vec<u8> {
    nls::ansi(cpu).encode(units)
}

/// Write `items` (bytes or UTF-16 units, `unit` bytes each) to the buffer
/// at `to` of `size` items, as the conversion functions do: with a size of
/// 0 only their count; when they don't fit, as many as fit, and an error.
pub(super) fn put_units(
    cpu: &mut Cpu,
    to: u32,
    size: u32,
    items: &[u16],
    unit: u32,
) -> Option<u32> {
    if size == 0 {
        return Some(items.len() as u32);
    }
    let fit = items.len().min(size as usize);
    for (i, &c) in items[..fit].iter().enumerate() {
        match unit {
            1 => cpu.bus.guest_write_8(to.wrapping_add(i as u32), c as u8),
            _ => cpu.bus.guest_write_16(to.wrapping_add(2 * i as u32), c),
        }
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    if fit < items.len() {
        set_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(0);
    }
    Some(items.len() as u32)
}

/// The result of a conversion to or from UTF-8 or UTF-7, in the buffer at
/// `to` of `size` items (0 asks only for their count) of `unit` bytes.
/// Windows writes the characters as it converts them, so a buffer that is
/// too small holds the first ones.
fn put_converted(cpu: &mut Cpu, to: u32, size: u32, c: Converted, unit: u32) -> Option<u32> {
    let count = c.items.len() as u32;
    if size != 0 {
        let rest = c.cut_off.filter(|_| count < size);
        for (i, item) in c.items.into_iter().chain(rest).enumerate() {
            let at = to.wrapping_add(unit * i as u32);
            match unit {
                1 => cpu.bus.guest_write_8(at, item as u8),
                _ => cpu.bus.guest_write_16(at, item),
            }
        }
        if cpu.bus.guest_faulted() {
            return None;
        }
    }
    if c.too_small {
        set_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(0);
    }
    Some(count)
}

/// The room in a buffer of `size` items, where 0 asks for the count.
fn room(size: u32) -> usize {
    match size {
        0 => usize::MAX,
        _ => size as usize,
    }
}

/// Whether a conversion's arguments are wrong: no source, an empty one, a
/// negative size or no buffer for a size.
fn bad_arguments(from: u32, len: u32, to: u32, size: u32) -> bool {
    from == 0 || len == 0 || (size as i32) < 0 || (size != 0 && to == 0)
}

/// The UTF-16 string `args[2]` (`args[3]` units, or -1) in the code page
/// `args[0]`, into `args[4]` (`args[5]` bytes; 0 asks for the size). A
/// character the code page lacks becomes the default character `args[6]`
/// points to, or '?', and sets the BOOL `args[7]` points to. With
/// WC_COMPOSITECHECK a letter and a combining mark become the accented
/// letter, if the code page has it; the mark is dropped with WC_DISCARDNS.
/// An accented letter the code page lacks becomes its bare letter unless
/// WC_NO_BEST_FIT_CHARS asks for the default character.
///
/// UTF-8 and UTF-7 (utf.rs) take no flags and neither of the default
/// character's arguments. Wrong arguments are found before wrong flags
/// (tests/win32/data/win98-utf8-conversion.md).
pub(super) fn wide_char_to_multi_byte(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[code_page, flags, from, len, to, size, default, used_default] = args else {
        unreachable!()
    };
    let utf = Utf::by_number(code_page);
    let page = nls::code_page(cpu, code_page);
    if (utf.is_none() && page.is_none())
        || (utf.is_some() && (default != 0 || used_default != 0))
        || bad_arguments(from, len, to, size)
    {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let known = match utf {
        Some(_) => 0,
        None => {
            WC_DISCARDNS | WC_SEPCHARS | WC_DEFAULTCHAR | WC_COMPOSITECHECK | WC_NO_BEST_FIT_CHARS
        }
    };
    if flags & !known != 0 {
        set_error(cpu, ERROR_INVALID_FLAGS);
        return Some(0);
    }
    if let Some(utf) = utf {
        let units = read_units(cpu, from, len, 2)?;
        let converted = utf.encode(&units, room(size));
        return put_converted(cpu, to, size, converted, 1);
    }
    let page = page?;
    let mut units = read_units(cpu, from, len, 2)?;
    if flags & WC_COMPOSITECHECK != 0 {
        let mut composed: Vec<u16> = Vec::with_capacity(units.len());
        for c in units {
            let previous = composed.last().copied();
            if convert::is_combining(c) {
                if let Some(p) = previous.and_then(|p| convert::compose(p, c)) {
                    *composed.last_mut().unwrap() = p;
                    continue;
                }
                if flags & WC_DISCARDNS != 0 {
                    continue;
                }
            }
            composed.push(c);
        }
        units = composed;
    }
    let default = match default {
        0 => b'?',
        at => cpu.bus.guest_read_8(at),
    };
    if cpu.bus.guest_faulted() {
        return None;
    }
    // Only the characters written count for the default's use. A
    // character of a double-byte code page may take two bytes.
    let room = room(size);
    let best_fit = flags & WC_NO_BEST_FIT_CHARS == 0;
    let mut used = false;
    let mut out: Vec<u8> = Vec::with_capacity(units.len());
    for &c in &units {
        let encoded = match best_fit {
            true => page.best_fit_encoded(c),
            false => page.encoded(c),
        };
        let encoded = encoded.unwrap_or_else(|| {
            used |= out.len() < room;
            nls::Encoded::One(default)
        });
        encoded.push_to(&mut out);
    }
    let bytes: Vec<u16> = out.iter().map(|&b| b as u16).collect();
    if used_default != 0 {
        cpu.bus.guest_write_32(used_default, used as u32);
    }
    put_units(cpu, to, size, &bytes, 1)
}

/// The string `args[2]` (`args[3]` bytes, or -1) of the code page `args[0]`
/// as UTF-16, into `args[4]` (`args[5]` units; 0 asks for the size). With
/// MB_COMPOSITE accented letters become a letter and a combining mark;
/// with MB_USEGLYPHCHARS the OEM control characters become their glyphs.
/// With MB_ERR_INVALID_CHARS a double-byte code page's lone lead byte or
/// undefined pair fails with ERROR_NO_UNICODE_TRANSLATION. UTF-8 and UTF-7
/// (utf.rs) take no flags, MB_ERR_INVALID_CHARS included.
pub(super) fn multi_byte_to_wide_char(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[code_page, flags, from, len, to, size] = args else {
        unreachable!()
    };
    let utf = Utf::by_number(code_page);
    let page = nls::code_page(cpu, code_page);
    if (utf.is_none() && page.is_none()) || bad_arguments(from, len, to, size) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let known = match utf {
        Some(_) => 0,
        None => MB_PRECOMPOSED | MB_COMPOSITE | MB_USEGLYPHCHARS | MB_ERR_INVALID_CHARS,
    };
    let both = MB_PRECOMPOSED | MB_COMPOSITE;
    if flags & !known != 0 || flags & both == both {
        set_error(cpu, ERROR_INVALID_FLAGS);
        return Some(0);
    }
    let bytes: Vec<u8> = read_units(cpu, from, len, 1)?
        .into_iter()
        .map(|b| b as u8)
        .collect();
    if let Some(utf) = utf {
        let converted = utf.decode(&bytes, room(size));
        return put_converted(cpu, to, size, converted, 2);
    }
    let page = page?;
    let mut units = Vec::new();
    let mut rest = &bytes[..];
    while let Some((c, n)) = page.char_at(rest) {
        // A lead byte without its trail byte, or a pair the code page
        // leaves undefined, fails with MB_ERR_INVALID_CHARS.
        let invalid = match n {
            1 => page.is_lead(rest[0]),
            _ => page.dbcs().and_then(|d| d.pair(rest[0], rest[1])).is_none(),
        };
        if invalid && flags & MB_ERR_INVALID_CHARS != 0 {
            set_error(cpu, ERROR_NO_UNICODE_TRANSLATION);
            return Some(0);
        }
        let c = match flags & MB_USEGLYPHCHARS {
            0 => c,
            _ if n == 1 => page.glyph(rest[0]),
            _ => c,
        };
        rest = &rest[n..];
        match convert::decompose(c).filter(|_| flags & MB_COMPOSITE != 0) {
            Some((base, mark)) => units.extend([base, mark]),
            None => units.push(c),
        }
    }
    put_units(cpu, to, size, &units, 2)
}

/// The system locale's ANSI code page (1252 for English, 1251 for
/// Russian).
pub(super) fn get_acp(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(nls::ansi(cpu).number())
}

/// The system locale's OEM code page, DOS's (437 for English, 866 for
/// Russian).
pub(super) fn get_oem_cp(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(nls::oem(cpu).number())
}

/// The code pages there are (nls.rs), under every locale, and UTF-7 and
/// UTF-8.
pub(super) fn is_valid_code_page(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    let valid = CodePage::by_number(args[0]).is_some() || Utf::by_number(args[0]).is_some();
    Some(valid as u32)
}

/// CPINFO: the most bytes a character takes (1, or 2 in a double-byte
/// code page), '?' for those the code page lacks, and the ranges of its
/// lead bytes, two bytes each, ended by two zeros. UTF-8 and UTF-7 have
/// no lead bytes.
pub(super) fn get_cp_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let Some(utf) = Utf::by_number(args[0]).filter(|_| args[1] != 0) {
        let mut info = [0u8; 18];
        info[0] = utf.max_char_size();
        info[4] = b'?';
        cpu.bus.guest_write_bytes(args[1], &info);
        return Some(TRUE);
    }
    let Some(page) = nls::code_page(cpu, args[0]).filter(|_| args[1] != 0) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    };
    let mut info = [0u8; 18];
    info[0] = page.max_char_size() as u8;
    info[4] = b'?';
    if let Some(d) = page.dbcs() {
        for (i, &(first, last)) in d.leads.iter().enumerate() {
            info[6 + 2 * i] = first;
            info[7 + 2 * i] = last;
        }
    }
    cpu.bus.guest_write_bytes(args[1], &info);
    Some(TRUE)
}

/// Whether `args[0]` is a lead byte of the system's ANSI code page.
pub(super) fn is_dbcs_lead_byte(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(nls::ansi(cpu).is_lead(args[0] as u8) as u32)
}

/// Whether `args[1]` is a lead byte of the code page `args[0]`.
pub(super) fn is_dbcs_lead_byte_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(page) = nls::code_page(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    };
    Some(page.is_lead(args[1] as u8) as u32)
}

/// The length of the string at `args[0]`, 0 for NULL.
fn lstrlen_a_unguarded(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(0);
    }
    Some(read_string(cpu, args[0])?.len() as u32)
}

fn lstrlen_w_unguarded(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(0);
    }
    Some(read_wide_string(cpu, args[0])?.len() as u32)
}

/// Copy the string at `args[1]` to `args[0]`: `args[0]`, or NULL when
/// either is NULL.
fn lstrcpy_a_unguarded(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, from] = args else { unreachable!() };
    if to == 0 || from == 0 {
        return Some(0);
    }
    let mut bytes = read_string(cpu, from)?;
    bytes.push(0);
    cpu.bus.guest_write_bytes(to, &bytes);
    Some(to)
}

/// Copy at most `args[2]` - 1 characters of the string at `args[1]` to
/// `args[0]`, and a zero if there is room for one.
fn lstrcpyn_a_unguarded(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, from, n] = args else { unreachable!() };
    if to == 0 || from == 0 {
        return Some(0);
    }
    if (n as i32) <= 0 {
        return Some(to);
    }
    let mut bytes = cpu.bus.guest_read_asciiz(from, n as usize - 1);
    if cpu.bus.guest_faulted() {
        return None;
    }
    bytes.push(0);
    cpu.bus.guest_write_bytes(to, &bytes);
    Some(to)
}

/// Add the string at `args[1]` to the end of the one at `args[0]`.
fn lstrcat_a_unguarded(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, from] = args else { unreachable!() };
    if to == 0 || from == 0 {
        return Some(0);
    }
    let end = read_string(cpu, to)?.len() as u32;
    let mut bytes = read_string(cpu, from)?;
    bytes.push(0);
    // A page the system has to bring in makes the call run again, which
    // has to find the string at `to` as it was: nothing is written until
    // every page is there. Its first byte replaces the string's NUL.
    let at = to.wrapping_add(end);
    if !cpu.bus.guest_probe(at, bytes.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(at, &bytes);
    Some(to)
}

/// lstrcmpA and lstrcmpiA: CompareStringA's answer for the system's
/// locale, less 2: negative, 0 or positive. Windows 95 can't compare
/// NULL, which makes it -2.
fn lstrcmp(cpu: &mut Cpu, args: &[u32], flags: u32) -> Option<u32> {
    if args[0] == 0 || args[1] == 0 {
        return Some(-2i32 as u32);
    }
    let a = read_string(cpu, args[0])?;
    let b = read_string(cpu, args[1])?;
    let (a, b) = (ansi_to_wide(cpu, &a), ansi_to_wide(cpu, &b));
    Some(super::sort::compare(flags, &a, &b) as i32 as u32)
}

pub(super) fn lstrcmp_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    lstrcmp(cpu, args, 0)
}

pub(super) fn lstrcmpi_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    lstrcmp(cpu, args, super::sort::NORM_IGNORECASE)
}

pub(super) fn lstrlen_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guarded(cpu, args, lstrlen_a_unguarded)
}

pub(super) fn lstrlen_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guarded(cpu, args, lstrlen_w_unguarded)
}

pub(super) fn lstrcpy_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guarded(cpu, args, lstrcpy_a_unguarded)
}

pub(super) fn lstrcpyn_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guarded(cpu, args, lstrcpyn_a_unguarded)
}

pub(super) fn lstrcat_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    guarded(cpu, args, lstrcat_a_unguarded)
}

/// Run the string function `f`, which Windows runs inside an exception
/// handler: a pointer the program can't reach makes it return 0 (NULL)
/// instead of raising an exception in the program. A page the system
/// brings back from the page file makes it run again.
fn guarded(cpu: &mut Cpu, args: &[u32], f: fn(&mut Cpu, &[u32]) -> Option<u32>) -> Option<u32> {
    let result = f(cpu, args);
    if cpu.bus.take_access_violation() {
        return Some(0);
    }
    result
}
