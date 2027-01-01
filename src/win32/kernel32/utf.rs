//! UTF-8 (code page 65001) and UTF-7 (65000) of MultiByteToWideChar and
//! WideCharToMultiByte, as Windows 98 SE converts them
//! (tests/win32/data/win98-utf8-conversion.md).
//!
//! Windows 98's UTF-8 is older than today's rules. It knows no surrogate
//! pairs: each UTF-16 unit becomes bytes of its own, three for a
//! surrogate, and a sequence of four bytes gives one unit, the low 16
//! bits of its character. Reading never fails: a byte that fits nowhere
//! is left out, and overlong sequences are taken.
//!
//! Both directions stop at a full buffer. Any source that is left then,
//! even bytes that would give nothing, makes the buffer too small.

/// One of the two encodings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Utf {
    Seven,
    Eight,
}

/// Converted text.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Converted {
    /// Its units or bytes, which go to the start of the buffer.
    pub items: Vec<u16>,
    /// What the unit after them in the buffer is left with: the bits of a
    /// sequence that the text's end cut off. They don't count.
    pub cut_off: Option<u16>,
    /// Whether the buffer was full with source left.
    pub too_small: bool,
}

/// UTF-7's base64 digits.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const PLUS: u16 = b'+' as u16;
const MINUS: u16 = b'-' as u16;

impl Utf {
    /// The encoding whose code page is `number`.
    pub fn by_number(number: u32) -> Option<Utf> {
        match number {
            65000 => Some(Utf::Seven),
            65001 => Some(Utf::Eight),
            _ => None,
        }
    }

    /// The most bytes one of its characters takes, as GetCPInfo has it.
    pub fn max_char_size(self) -> u8 {
        match self {
            Utf::Seven => 5,
            Utf::Eight => 3,
        }
    }

    /// `bytes` as UTF-16, for a buffer of `room` units.
    pub fn decode(self, bytes: &[u8], room: usize) -> Converted {
        match self {
            Utf::Seven => decode_7(bytes, room),
            Utf::Eight => decode_8(bytes, room),
        }
    }

    /// The UTF-16 `units` in this encoding, for a buffer of `room` bytes.
    pub fn encode(self, units: &[u16], room: usize) -> Converted {
        match self {
            Utf::Seven => encode_7(units, room),
            Utf::Eight => encode_8(units, room),
        }
    }
}

/// A sequence that an ASCII byte cuts off is dropped. One that another
/// lead byte cuts off gives the bits it has, and that lead byte is
/// dropped, with the bytes that follow it in its sequence.
fn decode_8(bytes: &[u8], room: usize) -> Converted {
    let mut out = Converted::default();
    // The bits of the sequence under way, and how many bytes it lacks.
    let (mut bits, mut lacks) = (0u16, 0u32);
    for &b in bytes {
        if out.items.len() >= room {
            out.too_small = true;
            return out;
        }
        match b.leading_ones() {
            0 => {
                lacks = 0;
                out.items.push(b as u16);
            }
            1 if lacks == 0 => {}
            1 => {
                bits = bits << 6 | (b & 0x3F) as u16;
                lacks -= 1;
                if lacks == 0 {
                    out.items.push(bits);
                }
            }
            _ if lacks != 0 => {
                lacks = 0;
                out.items.push(bits);
            }
            n => {
                bits = b as u16 & 0xFF >> n;
                lacks = n - 1;
            }
        }
    }
    out.cut_off = (lacks != 0).then_some(bits);
    out
}

/// A unit goes into the buffer with all of its bytes or not at all.
fn encode_8(units: &[u16], room: usize) -> Converted {
    let mut out = Converted::default();
    let trail = |c: u16, shift: u32| 0x80 | (c >> shift & 0x3F);
    for &c in units {
        let bytes: &[u16] = match c {
            0..0x80 => &[c],
            0x80..0x800 => &[0xC0 | c >> 6, trail(c, 0)],
            _ => &[0xE0 | c >> 12, trail(c, 6), trail(c, 0)],
        };
        if out.items.len() + bytes.len() > room {
            out.too_small = true;
            break;
        }
        out.items.extend_from_slice(bytes);
    }
    out
}

/// '+' starts base64, which the first ASCII byte that is no digit of it
/// ends: a '-' goes with it, any other one is a character. "+-" is a '+'.
/// Bits that make no whole unit are dropped. A byte from 80h up is the
/// unit FF80h and up outside base64, and counts as the digit 0 within it.
fn decode_7(bytes: &[u8], room: usize) -> Converted {
    let mut out = Converted::default();
    // In base64: the bits that wait for more, how many, and whether a
    // digit came yet.
    let mut base64: Option<(u32, u32, bool)> = None;
    for &b in bytes {
        if out.items.len() >= room {
            out.too_small = true;
            return out;
        }
        let Some((bits, n, any)) = base64 else {
            match b {
                b'+' => base64 = Some((0, 0, false)),
                _ => out.items.push(b as i8 as u16),
            }
            continue;
        };
        let digit = match b {
            0x80.. => Some(0),
            _ => BASE64.iter().position(|&d| d == b),
        };
        if let Some(digit) = digit {
            let (bits, mut n) = (bits << 6 | digit as u32, n + 6);
            if n >= 16 {
                n -= 16;
                out.items.push((bits >> n) as u16);
            }
            base64 = Some((bits & ((1 << n) - 1), n, true));
            continue;
        }
        base64 = None;
        match b {
            b'-' if any => {}
            b'-' => out.items.push(PLUS),
            _ => out.items.push(b as u16),
        }
    }
    out
}

/// Whether UTF-7 writes `c` as it is: letters, digits, `'(),-./:?`, the
/// space, the tab, the line ends and the zero.
fn is_direct(c: u16) -> bool {
    u8::try_from(c)
        .is_ok_and(|b| b.is_ascii_alphanumeric() || b"'(),-./:? \t\r\n\0".contains(&b))
}

/// Each byte goes into the buffer by itself, but the digit of base64's
/// last bits goes with the '-' after it. Where no bits are left, Windows
/// writes that '-' without looking at the buffer's size, one byte past a
/// full one, and counts it.
fn encode_7(units: &[u16], room: usize) -> Converted {
    let mut out = Converted::default();
    // In base64: the bits that wait for more, and how many.
    let mut base64: Option<(u32, u32)> = None;
    let digit = |bits: u32| BASE64[(bits & 0x3F) as usize] as u16;
    let end = |out: &mut Converted, (bits, n): (u32, u32)| {
        if n == 0 {
            out.items.push(MINUS);
        } else if out.items.len() + 2 <= room {
            out.items.extend([digit(bits << (6 - n)), MINUS]);
        } else {
            out.too_small = true;
        }
    };
    'units: for &c in units {
        if out.items.len() >= room {
            out.too_small = true;
            break;
        }
        if is_direct(c) || c == PLUS {
            if let Some(left) = base64.take() {
                end(&mut out, left);
            }
            let written: &[u16] = if c == PLUS { &[PLUS, MINUS] } else { &[c] };
            for &b in written {
                out.too_small |= out.items.len() >= room;
                if out.too_small {
                    break 'units;
                }
                out.items.push(b);
            }
            continue;
        }
        let (mut bits, mut n) = base64.unwrap_or_else(|| {
            out.items.push(PLUS);
            (0, 0)
        });
        bits = bits << 16 | c as u32;
        n += 16;
        while n >= 6 && out.items.len() < room {
            n -= 6;
            out.items.push(digit(bits >> n));
        }
        if n >= 6 {
            out.too_small = true;
            return out;
        }
        base64 = Some((bits & ((1 << n) - 1), n));
    }
    if let Some(left) = base64 {
        end(&mut out, left);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows 98 SE's answers, as its probe logged them.
    const RESULTS: &str =
        include_str!("../../../tests/win32/data/win98-utf8-conversion.txt");

    /// Every conversion in the log that takes no flags, no default
    /// character and no wrong argument gives the same count, the same
    /// error and the same buffer.
    #[test]
    fn conversions_are_windows_98s() {
        let mut compared = [0; 2];
        for line in RESULTS.lines() {
            let word = |after: &str| -> Option<i64> {
                let (_, rest) = line.split_once(after)?;
                rest.split(' ').next()?.parse().ok()
            };
            let to_wide = line.starts_with("M2W ");
            let page = line.split(' ').nth(1).and_then(|n| n.parse().ok());
            let Some(utf) = page.and_then(Utf::by_number) else {
                continue;
            };
            if !line.contains(" f000 [") || line.contains(" error 87") {
                continue;
            }
            let (source, rest) = line.split_once('[').unwrap().1.split_once(']').unwrap();
            let hex = |s: &str| u16::from_str_radix(s, 16).unwrap();
            let size = word(" size ").unwrap() as usize;
            let room = if size == 0 { usize::MAX } else { size };
            let got = if to_wide {
                let pairs = source.as_bytes().chunks(2);
                let bytes: Vec<u8> = pairs
                    .map(|p| hex(std::str::from_utf8(p).unwrap()) as u8)
                    .collect();
                utf.decode(&bytes, room)
            } else {
                let units: Vec<u16> = source.split(' ').map(hex).collect();
                utf.encode(&units, room)
            };
            let count = if got.too_small { 0 } else { got.items.len() };
            assert_eq!(word(" = "), Some(count as i64), "{line}");
            assert_eq!(rest.contains(" error 122"), got.too_small, "{line}");
            if let Some((_, buffer)) = rest.split_once(" -> ") {
                let untouched = if to_wide { 0xAAAA } else { 0xAA };
                let mut expected: Vec<u16> = got.items.clone();
                if got.items.len() < room {
                    expected.extend(got.cut_off);
                }
                let buffer: Vec<u16> = buffer.split(' ').map(hex).collect();
                let n = buffer.len().max(expected.len());
                expected.resize(n, untouched);
                assert_eq!(buffer, expected, "{line}");
            }
            compared[to_wide as usize] += 1;
        }
        assert!(compared[0] > 130 && compared[1] > 170, "{compared:?}");
    }
}
