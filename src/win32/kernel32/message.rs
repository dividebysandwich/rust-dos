//! FormatMessageA: messages from a string, a module's message table or
//! the system's table, with inserts (%1 to %99) formatted as wsprintf
//! formats them.

use super::set_error;
use super::system_messages::MESSAGES;
use super::text::{read_string, read_wide_string, wide_to_ansi};
use super::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY};
use crate::cpu::Cpu;
use crate::win32::{nls, with_process};

const FORMAT_MESSAGE_ALLOCATE_BUFFER: u32 = 0x100;
const FORMAT_MESSAGE_IGNORE_INSERTS: u32 = 0x200;
const FORMAT_MESSAGE_FROM_STRING: u32 = 0x400;
const FORMAT_MESSAGE_FROM_HMODULE: u32 = 0x800;
const FORMAT_MESSAGE_FROM_SYSTEM: u32 = 0x1000;
const FORMAT_MESSAGE_ARGUMENT_ARRAY: u32 = 0x2000;
const FORMAT_MESSAGE_MAX_WIDTH_MASK: u32 = 0xFF;

const ERROR_MR_MID_NOT_FOUND: u32 = 317;

/// The high word of the HRESULT of a Win32 error.
const WIN32_HRESULT: u32 = 0x8007;

/// Where an insert's arguments are: a va_list or an array of them.
struct Arguments {
    at: u32,
    array: bool,
}

impl Arguments {
    /// The `n`th argument (from 1). None if its page isn't there.
    fn get(&self, cpu: &mut Cpu, n: u32) -> Option<u32> {
        let base = match self.array {
            true => self.at,
            false => cpu.bus.guest_read_32(self.at),
        };
        let value = cpu.bus.guest_read_32(base.wrapping_add(4 * (n - 1)));
        (!cpu.bus.guest_faulted()).then_some(value)
    }
}

/// An insert's text, formatted by the wsprintf format `spec` (without its
/// '!'s; "s" for none). Windows 95's wsprintf takes no '*': where its
/// type should be, the rest of the format is copied as it is.
fn format_insert(cpu: &mut Cpu, spec: &[u8], value: u32) -> Option<Vec<u8>> {
    let mut i = 0;
    let (mut left, mut zero) = (false, false);
    while let Some(&c) = spec.get(i) {
        match c {
            b'-' => left = true,
            b'0' => zero = true,
            b'#' | b' ' | b'+' => {}
            _ => break,
        }
        i += 1;
    }
    let digits = |i: &mut usize| {
        let mut n = 0usize;
        while let Some(d) = spec.get(*i).filter(|d| d.is_ascii_digit()) {
            n = n * 10 + (d - b'0') as usize;
            *i += 1;
        }
        n
    };
    let width = digits(&mut i);
    let precision = match spec.get(i) {
        Some(b'.') => {
            i += 1;
            Some(digits(&mut i))
        }
        _ => None,
    };
    let wide = match spec.get(i) {
        Some(b'l' | b'w') => {
            i += 1;
            true
        }
        Some(b'h') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut number = false;
    let mut text = match spec.get(i) {
        Some(b's') if !wide => read_string(cpu, value)?,
        Some(b's' | b'S') => {
            let units = read_wide_string(cpu, value)?;
            wide_to_ansi(cpu, &units)
        }
        Some(b'c') if !wide => vec![value as u8],
        Some(b'c' | b'C') => wide_to_ansi(cpu, &[value as u16]),
        Some(&c @ (b'd' | b'i' | b'u' | b'x' | b'X')) => {
            number = true;
            let mut s = match c {
                b'd' | b'i' => (value as i32).unsigned_abs().to_string(),
                b'u' => value.to_string(),
                b'x' => format!("{:x}", value),
                _ => format!("{:X}", value),
            };
            if let Some(p) = precision.filter(|&p| p > s.len()) {
                s = "0".repeat(p - s.len()) + &s;
            }
            if matches!(c, b'd' | b'i') && (value as i32) < 0 {
                s.insert(0, '-');
            }
            s.into_bytes()
        }
        _ => return Some(spec[i.min(spec.len())..].to_vec()),
    };
    if !number && let Some(p) = precision {
        text.truncate(p);
    }
    if text.len() < width {
        let pad = width - text.len();
        if left {
            text.extend(std::iter::repeat_n(b' ', pad));
        } else {
            let fill = if zero && number { b'0' } else { b' ' };
            let at = if fill == b'0' && text.first() == Some(&b'-') {
                1
            } else {
                0
            };
            text.splice(at..at, std::iter::repeat_n(fill, pad));
        }
    }
    Some(text)
}

/// Why a message couldn't be formatted.
enum Failure {
    /// A guest page wasn't there.
    Fault,
    /// The message was wrong: a '%' at its end.
    Invalid,
}

/// The message `text` with its escapes and inserts done. The source's
/// line ends become "\r\n", or spaces with FORMAT_MESSAGE_MAX_WIDTH_MASK.
/// Without arguments, inserts are copied as they are, as Windows 95 does.
fn format(
    cpu: &mut Cpu,
    text: &[u8],
    flags: u32,
    args: Option<Arguments>,
) -> Result<Vec<u8>, Failure> {
    let ignore = flags & FORMAT_MESSAGE_IGNORE_INSERTS != 0;
    let one_line = flags & FORMAT_MESSAGE_MAX_WIDTH_MASK == FORMAT_MESSAGE_MAX_WIDTH_MASK;
    let line_end: &[u8] = if one_line { b" " } else { b"\r\n" };
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        i += 1;
        match c {
            b'\r' => {
                if text.get(i) == Some(&b'\n') {
                    i += 1;
                }
                out.extend(line_end);
                continue;
            }
            b'\n' => {
                out.extend(line_end);
                continue;
            }
            b'%' => {}
            _ => {
                out.push(c);
                continue;
            }
        }
        let start = i - 1;
        let Some(&e) = text.get(i) else {
            if ignore {
                out.push(b'%');
                break;
            }
            return Err(Failure::Invalid);
        };
        i += 1;
        match e {
            b'0' => break,
            b'n' => out.extend(b"\r\n"),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'1'..=b'9' if !ignore => {
                let mut n = (e - b'0') as u32;
                if let Some(d) = text.get(i).filter(|d| d.is_ascii_digit()) {
                    n = n * 10 + (d - b'0') as u32;
                    i += 1;
                }
                let mut spec: &[u8] = b"s";
                if text.get(i) == Some(&b'!')
                    && let Some(len) = text[i + 1..].iter().position(|&b| b == b'!')
                {
                    spec = &text[i + 1..i + 1 + len];
                    i += len + 2;
                }
                match &args {
                    None => out.extend(&text[start..i]),
                    Some(args) => {
                        let value = args.get(cpu, n).ok_or(Failure::Fault)?;
                        out.extend(format_insert(cpu, spec, value).ok_or(Failure::Fault)?);
                    }
                }
            }
            _ if ignore => out.extend([b'%', e]),
            _ => out.push(e),
        }
    }
    Ok(out)
}

/// The text of the system's message `id`, with its line end, in
/// `language`, where the built-in Windows has the language `system`. US
/// English Windows 98 SE gives its messages for 409h and for the neutral
/// languages (0, the user's default 400h and the system's 800h); any
/// other finds none, US English's primary language alone (9) included
/// (`fixtures/probe-system-messages`). No Windows in another language was
/// probed. For those, the messages are there for the system's own
/// language, and still for US English, since the texts here are in it
/// whatever the system's language is.
fn system_message(id: u32, language: u16, system: u16) -> Option<Vec<u8>> {
    const US_ENGLISH: u16 = 0x409;
    if ![0, 0x400, 0x800, US_ENGLISH, system].contains(&language) {
        return None;
    }
    let text = system_text(id)?;
    Some([text.as_bytes(), b"\r\n"].concat())
}

/// The text of the system's message `id`, without the line end that ends
/// it and with its inserts (`%1`) as they are.
pub(crate) fn system_text(id: u32) -> Option<&'static str> {
    let id = match id >> 16 {
        WIN32_HRESULT => id & 0xFFFF,
        _ => id,
    };
    let at = MESSAGES.binary_search_by_key(&id, |&(n, _)| n).ok()?;
    Some(MESSAGES[at].1)
}

/// The text of message `id` in a message table (the data of an
/// RT_MESSAGETABLE resource, `table`), as ANSI bytes up to its first
/// zero: its block's entries are counted from the block's first id, and
/// a Unicode entry is converted. None if no block has `id`, or the table
/// ends early. A damaged count of blocks or entry length can't make the
/// search run past the table or for longer than its size.
fn table_message(cpu: &Cpu, table: &[u8], id: u32) -> Option<Vec<u8>> {
    let word = |at: usize| {
        let bytes = table.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes(bytes.try_into().ok()?))
    };
    let count = u32::from_le_bytes(table.get(..4)?.try_into().ok()?) as usize;
    // Each block's header: its first and last id and its entries' offset.
    let (low, mut at) = table
        .get(4..)?
        .as_chunks::<12>()
        .0
        .iter()
        .take(count)
        .map(|header| {
            let field = |i: usize| u32::from_le_bytes(header.as_chunks::<4>().0[i]);
            (field(0), field(1), field(2))
        })
        .find(|&(low, high, _)| (low..=high).contains(&id))
        .map(|(low, _, at)| (low, at as usize))?;
    // An entry of length 0 would hold the walk on it to the end, so the
    // walk stops there.
    for _ in low..id {
        match word(at)? {
            0 => break,
            length => at = at.checked_add(length as usize)?,
        }
    }
    let (length, unicode) = (word(at)? as usize, word(at + 2)? & 1 != 0);
    let text = table.get(at + 4..at.checked_add(length.max(4))?)?;
    Some(if unicode {
        let units: Vec<u16> = text
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&u| u != 0)
            .collect();
        wide_to_ansi(cpu, &units)
    } else {
        text.iter().copied().take_while(|&b| b != 0).collect()
    })
}

/// Message `id` of the message table of the module `module` (0: the
/// program) in `language`, as FORMAT_MESSAGE_FROM_HMODULE reads it.
/// Some(None) if the module has no table in that language or the table
/// has no such message; None if a page of the table isn't there.
fn module_message(cpu: &mut Cpu, module: u32, id: u32, language: u16) -> Option<Option<Vec<u8>>> {
    let Ok((at, size)) = super::module::message_table(cpu, module, language) else {
        return Some(None);
    };
    let mut table = vec![0; size as usize];
    cpu.bus.guest_read_bytes(at, &mut table);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(table_message(cpu, &table, id))
}

/// FormatMessageA: the message from the string `args[1]`
/// (FORMAT_MESSAGE_FROM_STRING), else message `args[2]` in language
/// `args[3]` of the message table of the module `args[1]`
/// (FORMAT_MESSAGE_FROM_HMODULE; 0 is the program), and if that has none
/// and FORMAT_MESSAGE_FROM_SYSTEM is set, the system's message, with
/// the arguments `args[6]`, into `args[4]` (`args[5]` bytes), or with
/// FORMAT_MESSAGE_ALLOCATE_BUFFER into a buffer of the heap whose address
/// goes to `args[4]`. Returns the length without the zero; 0 when the
/// message is empty, without an error.
pub(super) fn format_message_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[flags, source, id, language, to, size, arguments] = args else {
        unreachable!()
    };
    let from =
        FORMAT_MESSAGE_FROM_STRING | FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_FROM_HMODULE;
    if flags & from == 0 || to == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let text = if flags & FORMAT_MESSAGE_FROM_STRING != 0 {
        read_string(cpu, source)?
    } else {
        // KERNEL32's messages are the system's.
        let module = flags & FORMAT_MESSAGE_FROM_HMODULE != 0 && source != super::DLL.base;
        let system = flags & FORMAT_MESSAGE_FROM_SYSTEM != 0 || source == super::DLL.base;
        let mut text = None;
        if module {
            text = module_message(cpu, source, id, language as u16)?;
        }
        if text.is_none() && system {
            let default = nls::current(cpu).lang_id() as u16;
            text = system_message(id, language as u16, default);
        }
        let Some(text) = text else {
            set_error(cpu, ERROR_MR_MID_NOT_FOUND);
            return Some(0);
        };
        text
    };
    let inserts =
        (arguments != 0 && flags & FORMAT_MESSAGE_IGNORE_INSERTS == 0).then_some(Arguments {
            at: arguments,
            array: flags & FORMAT_MESSAGE_ARGUMENT_ARRAY != 0,
        });
    let mut out = match format(cpu, &text, flags, inserts) {
        Ok(out) => out,
        Err(Failure::Fault) => return None,
        Err(Failure::Invalid) => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
    };
    let len = out.len() as u32;
    out.push(0);
    if flags & FORMAT_MESSAGE_ALLOCATE_BUFFER != 0 {
        if !cpu.bus.guest_probe(to, 4, true) {
            return None;
        }
        if len == 0 {
            cpu.bus.guest_write_32(to, 0);
            return Some(0);
        }
        let room = (len + 1).max(size);
        let Some(at) = with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, room)) else {
            set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
            return Some(0);
        };
        cpu.bus.guest_write_bytes(at, &out);
        cpu.bus.guest_write_32(to, at);
        return Some(len);
    }
    if len == 0 {
        return Some(0);
    }
    if len >= size {
        set_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(0);
    }
    if !cpu.bus.guest_probe(to, out.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &out);
    Some(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The messages of Windows 98 SE that take inserts, and how many.
    const INSERTS: &[(u32, usize)] = &[
        (34, 3),
        (106, 1),
        (129, 1),
        (182, 1),
        (188, 1),
        (189, 1),
        (190, 1),
        (191, 1),
        (192, 1),
        (193, 1),
        (194, 1),
        (195, 1),
        (198, 1),
        (201, 1),
        (202, 1),
        (317, 2),
        (0x8003_0002, 1),
        (0x8003_0003, 1),
        (0x8003_0050, 1),
        (0x8003_00FB, 1),
        (0x8003_00FC, 1),
        (0x8003_0104, 1),
        (0x8003_0105, 1),
    ];

    /// A message is there for each id that Windows 98 SE has one for, and
    /// for no other, in each range of ids that its probe asked for
    /// (`fixtures/probe-system-messages`). Each ends with one line end, and
    /// a Win32 error's HRESULT has the error's own text.
    #[test]
    fn the_system_messages_have_windows_98_se_ids() {
        let results =
            include_str!("../../../fixtures/probe-system-messages/results-win98se-86box.txt");
        let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
        let mut wanted = Vec::new();
        let mut ranges = 0;
        for line in results.lines() {
            let fields: Vec<&str> = line.split(' ').collect();
            if let [range, _, "messages"] = fields[..] {
                let (first, last) = range.trim_end_matches(':').split_once('-').unwrap();
                let mut found = Vec::new();
                for id in hex(first)..=hex(last) {
                    let Some(text) = system_message(id, 0, 0x409) else {
                        continue;
                    };
                    found.push(id);
                    let text = text.strip_suffix(b"\r\n").unwrap();
                    assert!(text.ends_with(b"."), "{id:X}");
                    assert!(text.iter().all(|b| (b' '..=b'~').contains(b)), "{id:X}");
                    if id >> 16 == WIN32_HRESULT {
                        assert_eq!(system_text(id), system_text(id & 0xFFFF));
                    }
                }
                assert_eq!(found, wanted, "{range}");
                wanted.clear();
                ranges += 1;
            } else if let [id, _, _] = fields[..] {
                wanted.push(hex(id));
            }
        }
        assert_eq!(ranges, 23);
    }

    /// The messages that take inserts on Windows 98 SE take as many here,
    /// and no other message has any.
    #[test]
    fn the_system_messages_take_windows_98_se_inserts() {
        let inserts: Vec<(u32, usize)> = MESSAGES
            .iter()
            .filter(|(_, text)| text.contains('%'))
            .map(|&(id, text)| {
                let count = text.matches('%').count();
                for n in 1..=count {
                    assert!(text.contains(&format!("%{n}")), "{id:X}");
                }
                (id, count)
            })
            .collect();
        assert_eq!(inserts, INSERTS);
    }

    /// A program that takes a message into a buffer of a fixed size gets
    /// nothing when it doesn't fit, so each message fits, with its line
    /// end and its zero, in the sizes that Windows 98 SE's fits in
    /// (`fixtures/probe-system-messages`, whose log has the lengths).
    #[test]
    fn the_system_messages_fit_where_windows_98_se_ones_do() {
        let results =
            include_str!("../../../fixtures/probe-system-messages/results-win98se-86box.txt");
        let mut checked = 0;
        for line in results.lines() {
            let fields: Vec<&str> = line.split(' ').collect();
            let [id, length, _] = fields[..] else {
                continue;
            };
            let (Ok(id), Ok(length)) = (u32::from_str_radix(id, 16), length.parse::<usize>())
            else {
                continue;
            };
            let text = system_message(id, 0, 0x409).unwrap();
            for size in [64, 80, 100, 128, 200, 256] {
                assert!(length >= size || text.len() < size, "{id:X} in {size}");
            }
            checked += 1;
        }
        assert!(checked >= MESSAGES.len());
    }

    /// A US English system's messages are there in its own language and
    /// the neutral ones, and in no other (`fixtures/probe-system-messages`).
    /// A German one, which no probe ran on, gives them for German and for
    /// US English, the language of the texts.
    #[test]
    fn the_system_messages_have_one_language() {
        for (language, there) in [
            (0, true),
            (0x400, true),
            (0x800, true),
            (0x409, true),
            (0x809, false),
            (0x9, false),
            (0x407, false),
            (0x7F, false),
        ] {
            let found = system_message(31, language, 0x409).is_some();
            assert_eq!(found, there, "{language:X}");
        }
        for (language, there) in [(0x407, true), (0x409, true), (0x40C, false)] {
            let found = system_message(31, language, 0x407).is_some();
            assert_eq!(found, there, "{language:X} on a German system");
        }
    }
}
