//! The environment block and its expansion, the computer's name, the
//! debugger's output, the performance counter and MulDiv.

use super::text::read_string;
use super::{ERROR_ENVVAR_NOT_FOUND, ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error};
use crate::cpu::Cpu;
use crate::win32::{process, with_process};

/// The computer's name, which Windows 95 keeps in the registry.
const COMPUTER_NAME: &[u8] = b"RUSTDOS";
const MAX_COMPUTERNAME_LENGTH: u32 = 15;
const ERROR_BUFFER_OVERFLOW: u32 = 111;

/// The value of the environment variable `name`, its name's case
/// ignored.
fn value_of(cpu: &mut Cpu, name: &[u8]) -> Option<Vec<u8>> {
    let name = crate::dosstr::from_bytes(name);
    crate::win32::variable_value(&process(cpu).environment, &name).map(crate::dosstr::to_bytes)
}

/// GetEnvironmentStrings(A): a copy of the environment, its strings one
/// after the other, each with its zero, and a zero after the last, in
/// the process's heap. NULL if there's no room.
pub(super) fn get_environment_strings(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut block = Vec::new();
    for s in &process(cpu).environment {
        block.extend(crate::dosstr::to_bytes(s));
        block.push(0);
    }
    block.push(0);
    if block.len() == 1 {
        block.push(0);
    }
    let size = block.len() as u32;
    let Some(at) = with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size)) else {
        set_error(cpu, super::ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    };
    cpu.bus.guest_write_bytes(at, &block);
    Some(at)
}

/// FreeEnvironmentStringsA: the copy goes back to the heap.
pub(super) fn free_environment_strings_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, args[0]));
    Some(TRUE)
}

/// A piece of a string that ExpandEnvironmentStringsA expands: text
/// that stays as it is, or a variable's value.
#[derive(Debug, PartialEq)]
enum Piece {
    Text(Vec<u8>),
    Value(Vec<u8>),
}

/// The pieces of `text`, with each %NAME% of a variable that `value_of`
/// finds replaced by its value, once (values aren't expanded again); and
/// whether a name wasn't found. A %NAME% that isn't found stays as it
/// is, both '%' included, and the text goes on after it: Windows 98 SE
/// leaves "%NOVAR%WINDIR%" as it is (`fixtures/probe-shgetvalue`). A '%'
/// without a second one after it is text.
fn pieces(text: &[u8], mut value_of: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> (Vec<Piece>, bool) {
    let mut out = Vec::new();
    let mut missing = false;
    let mut rest = text;
    while let Some(start) = rest.iter().position(|&b| b == b'%') {
        if start > 0 {
            out.push(Piece::Text(rest[..start].to_vec()));
        }
        let after = &rest[start + 1..];
        let Some(end) = after.iter().position(|&b| b == b'%') else {
            rest = &rest[start..];
            break;
        };
        match value_of(&after[..end]) {
            Some(value) => out.push(Piece::Value(value)),
            None => {
                missing = true;
                out.push(Piece::Text(rest[start..start + end + 2].to_vec()));
            }
        }
        rest = &after[end + 1..];
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest.to_vec()));
    }
    (out, missing)
}

/// What Windows 98 SE's ExpandEnvironmentStringsA writes into a buffer
/// of `room` bytes: the whole expansion with its zero when that fits.
/// Otherwise the pieces, in order, up to the first that doesn't fit: a
/// piece of text goes in while it and one byte more fit, without a zero
/// after it, and a variable's value while it and a zero fit, with that
/// zero, which the next piece of text writes over. So "ab%WINDIR%cd"
/// gives "ab" without a zero in 3 to 12 bytes, "abC:\WINDOWS" with its
/// zero in 13 and 14, and nothing in 2 (`fixtures/probe-shgetvalue`).
fn fit(pieces: &[Piece], room: u32) -> Vec<u8> {
    let room = room as usize;
    let mut out = Vec::new();
    // The length of what went in, without the zero after a value.
    let mut len = 0;
    for piece in pieces {
        let (Piece::Text(bytes) | Piece::Value(bytes)) = piece;
        if len + bytes.len() + 1 > room {
            break;
        }
        out.truncate(len);
        out.extend(bytes);
        len = out.len();
        if let Piece::Value(_) = piece {
            out.push(0);
        }
    }
    out
}

/// The string `text` with each %NAME% of a variable there replaced by
/// its value, as `pieces` says; and whether a name wasn't found.
pub(super) fn expand(cpu: &mut Cpu, text: &[u8]) -> (Vec<u8>, bool) {
    let (pieces, missing) = pieces(text, |name| value_of(cpu, name));
    let mut out = Vec::new();
    for piece in pieces {
        let (Piece::Text(bytes) | Piece::Value(bytes)) = piece;
        out.extend(bytes);
    }
    (out, missing)
}

/// ExpandEnvironmentStringsA's work for a string the caller has: the
/// bytes it writes into `room` bytes (`fit`), and the size the whole
/// expansion needs with its zero. Sets ERROR_ENVVAR_NOT_FOUND when a
/// name isn't found.
pub(super) fn expand_into(cpu: &mut Cpu, text: &[u8], room: u32) -> (Vec<u8>, u32) {
    let (pieces, missing) = pieces(text, |name| value_of(cpu, name));
    if missing {
        set_error(cpu, ERROR_ENVVAR_NOT_FOUND);
    }
    let need = pieces
        .iter()
        .map(|p| match p {
            Piece::Text(b) | Piece::Value(b) => b.len(),
        })
        .sum::<usize>()
        + 1;
    let out = if need <= room as usize {
        let mut all = Vec::with_capacity(need);
        for piece in &pieces {
            let (Piece::Text(bytes) | Piece::Value(bytes)) = piece;
            all.extend(bytes);
        }
        all.push(0);
        all
    } else {
        fit(&pieces, room)
    };
    (out, need as u32)
}

/// ExpandEnvironmentStringsA: the string `args[0]` expanded into
/// `args[1]` (`args[2]` bytes). Returns the size it needs with its zero.
/// When that doesn't fit, it writes the pieces that do (`fit`). No
/// buffer or no string gives 0, which no probe has checked (#4507).
pub(super) fn expand_environment_strings_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[src, to, size] = args else {
        unreachable!()
    };
    if src == 0 || to == 0 {
        return Some(0);
    }
    let text = read_string(cpu, src)?;
    let (out, need) = expand_into(cpu, &text, size);
    if !out.is_empty() {
        if !cpu.bus.guest_probe(to, out.len(), true) {
            return None;
        }
        cpu.bus.guest_write_bytes(to, &out);
    }
    Some(need)
}

/// GetComputerNameA: the name into `args[0]`, its length without the
/// zero into the DWORD at `args[1]`, which holds the buffer's size. With
/// too small a buffer, ERROR_BUFFER_OVERFLOW and the size as it was.
pub(super) fn get_computer_name_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, size_at] = args else { unreachable!() };
    let size = cpu.bus.guest_read_32(size_at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let len = COMPUTER_NAME.len() as u32;
    if size <= len {
        set_error(cpu, ERROR_BUFFER_OVERFLOW);
        return Some(FALSE);
    }
    let mut name = COMPUTER_NAME.to_vec();
    name.push(0);
    if !cpu.bus.guest_probe(to, name.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &name);
    cpu.bus.guest_write_32(size_at, len);
    Some(TRUE)
}

/// SetComputerNameA: Windows 95 takes a new name for the next start;
/// this checks it and keeps the old one.
pub(super) fn set_computer_name_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let name = read_string(cpu, args[0])?;
    let bad = |b: &u8| b" \"/\\[]:|<>+=;,?*".contains(b) || *b < 0x20;
    if name.is_empty() || name.len() as u32 > MAX_COMPUTERNAME_LENGTH || name.iter().any(bad) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    Some(TRUE)
}

/// OutputDebugStringA: with no debugger, the string goes to the log.
pub(super) fn output_debug_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] != 0 {
        let text = read_string(cpu, args[0])?;
        let text = crate::dosstr::from_bytes(&text);
        cpu.bus
            .log_string(&format!("[W32] debug: {}", text.trim_end()));
    }
    Some(0)
}

/// Beep: Windows 95 plays the default sound whatever the tone; there is
/// none here.
pub(super) fn beep(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TRUE)
}

/// QueryPerformanceCounter: the PIT's ticks since Windows started
/// (`idle::performance_count`). On Windows 98, VTD latches channel 0's
/// count with an OUT to port 43h and reads it with two INs from port 40h,
/// and each access takes its time on the ISA bus: the count is the time
/// of the latch, and the call returns after the reads. A frame limiter
/// that calls it in a loop (MechCommander's) so makes a pass in some
/// microseconds, as on Windows 98, rather than in the few instructions of
/// the loop itself.
pub(super) fn query_performance_counter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::timer::{IO_READ_NS, IO_WRITE_NS};
    cpu.bus.clock.stall(IO_WRITE_NS);
    let ticks = crate::idle::performance_count(cpu, args[0]);
    cpu.bus.clock.stall(2 * IO_READ_NS);
    write_u64(cpu, args[0], ticks)
}

/// QueryPerformanceFrequency: Windows 98 SE's 1193180
/// (`idle::PERFORMANCE_FREQUENCY`).
pub(super) fn query_performance_frequency(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    write_u64(cpu, args[0], crate::idle::PERFORMANCE_FREQUENCY)
}

fn write_u64(cpu: &mut Cpu, at: u32, value: u64) -> Option<u32> {
    if !cpu.bus.guest_probe(at, 8, true) {
        return None;
    }
    cpu.bus.guest_write_32(at, value as u32);
    cpu.bus
        .guest_write_32(at.wrapping_add(4), (value >> 32) as u32);
    Some(TRUE)
}

/// MulDiv: a * b / c in 64 bits, rounded half away from zero; -1 when c
/// is 0 or the result doesn't fit.
pub(super) fn mul_div(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [a, b, c] = [args[0], args[1], args[2]].map(|v| v as i32 as i64);
    if c == 0 {
        return Some(u32::MAX);
    }
    let (a, c) = if c < 0 { (-a, -c) } else { (a, c) };
    let product = a * b;
    let result = if product < 0 {
        (product - c / 2) / c
    } else {
        (product + c / 2) / c
    };
    if !(-0x7FFF_FFFF..=0x7FFF_FFFF).contains(&result) {
        return Some(u32::MAX);
    }
    Some(result as i32 as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What ExpandEnvironmentStringsA writes for `text` into `room`
    /// bytes, with WINDIR "C:\WINDOWS" and SHGVS "s", as the probe had.
    fn written(text: &str, room: u32) -> Vec<u8> {
        let (pieces, _) = pieces(text.as_bytes(), |name| match name {
            b"WINDIR" => Some(b"C:\\WINDOWS".to_vec()),
            b"SHGVS" => Some(b"s".to_vec()),
            _ => None,
        });
        let need: usize = pieces
            .iter()
            .map(|p| match p {
                Piece::Text(b) | Piece::Value(b) => b.len(),
            })
            .sum();
        if need < room as usize {
            let mut all: Vec<u8> = pieces
                .into_iter()
                .flat_map(|p| match p {
                    Piece::Text(b) | Piece::Value(b) => b,
                })
                .collect();
            all.push(0);
            return all;
        }
        fit(&pieces, room)
    }

    /// Windows 98 SE's results (`fixtures/probe-shgetvalue`).
    #[test]
    fn a_short_buffer_gets_the_pieces_that_fit() {
        let cases: &[(&str, u32, &[u8])] = &[
            ("%WINDIR%\\x", 10, b""),
            ("%WINDIR%\\x", 11, b"C:\\WINDOWS\0"),
            ("%WINDIR%\\x", 12, b"C:\\WINDOWS\0"),
            ("%WINDIR%\\x", 13, b"C:\\WINDOWS\\x\0"),
            ("ab%WINDIR%cd", 2, b""),
            ("ab%WINDIR%cd", 3, b"ab"),
            ("ab%WINDIR%cd", 12, b"ab"),
            ("ab%WINDIR%cd", 13, b"abC:\\WINDOWS\0"),
            ("ab%WINDIR%cd", 15, b"abC:\\WINDOWScd\0"),
            ("a%SHGVS%b%SHGVS%", 2, b"a"),
            ("a%SHGVS%b%SHGVS%", 3, b"as\0"),
            ("a%SHGVS%b%SHGVS%", 4, b"asb"),
            ("abc", 3, b""),
            ("50%", 3, b"50"),
            ("%NOVAR%xy", 7, b""),
            ("%NOVAR%xy", 9, b"%NOVAR%"),
            ("%NOVAR%WINDIR%", 14, b"%NOVAR%WINDIR"),
            ("a%%b", 3, b"a"),
            ("a%%b", 4, b"a%%"),
            ("%WINDIR%%WINDIR%", 20, b"C:\\WINDOWS\0"),
        ];
        for &(text, room, want) in cases {
            assert_eq!(written(text, room), want, "{text:?} in {room}");
        }
    }

    /// A name that isn't there stays with both its '%', and the text
    /// goes on after the second: "%NOVAR%WINDIR%" isn't
    /// "%NOVARC:\WINDOWS", as Windows 98 SE shows.
    #[test]
    fn a_name_not_found_stays_whole() {
        assert_eq!(written("%NOVAR%WINDIR%", 64), b"%NOVAR%WINDIR%\0");
        assert_eq!(written("a%%b", 64), b"a%%b\0");
        assert_eq!(written("50%", 64), b"50%\0");
    }
}
