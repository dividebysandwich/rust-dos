//! The double-byte code pages of the East Asian Windows: 932 (Japanese,
//! Shift-JIS), 936 (Simplified Chinese, GBK), 949 (Korean, Unified
//! Hangul Code) and 950 (Traditional Chinese, Big5). Their tables are in
//! dbcs.bin, which tools/gen_dbcs.py makes from the Unicode Consortium's
//! mapping files of Microsoft's code pages (that script says how the
//! file is laid out; the files' licence is in THIRD-PARTY-NOTICES,
//! section 8). Each is read from it the first time a program uses its
//! code page.

use std::collections::HashMap;
use std::sync::OnceLock;

static DATA: &[u8] = include_bytes!("dbcs.bin");

/// The code pages in the file, in its order.
const NUMBERS: [u16; 4] = [932, 936, 949, 950];

/// No row: the byte isn't a lead byte.
const NO_ROW: u8 = 0xFF;

/// The first trail byte of a row, and the row's length.
const FIRST_TRAIL: u8 = 0x40;
const ROW: usize = 0x100 - FIRST_TRAIL as usize;

/// A double-byte code page's tables.
pub struct Dbcs {
    /// The characters of the single bytes 80h to FFh, 0 for a lead byte.
    single: [u16; 128],
    /// The row of each byte 80h to FFh, NO_ROW for one that isn't a lead
    /// byte.
    rows: [u8; 128],
    /// The rows of double-byte characters, ROW of them a lead byte, 0
    /// for a pair the code page leaves undefined.
    double: Vec<u16>,
    /// The bytes of each character, one byte or two (the lead byte high).
    reverse: HashMap<u16, u16>,
    /// The lead bytes, as ranges from the first to the last.
    pub leads: &'static [(u8, u8)],
    /// The character a byte or a pair the code page doesn't define
    /// converts to.
    pub default_char: u16,
}

/// What each code page's file entry holds besides its tables: its lead
/// byte ranges, as GetCPInfo gives them, the character undefined bytes
/// convert to, and the lead bytes whose characters other rows have too
/// and which give way to them where WideCharToMultiByte picks a pair.
struct Extra {
    leads: &'static [(u8, u8)],
    default_char: u16,
    last: &'static [u8],
}

/// Code page 932 repeats characters: NEC's row 13 (87h) has some of JIS
/// X 0208's (81h), and NEC's selection of IBM's extensions (EDh and EEh)
/// all of IBM's own (FAh to FCh). Windows converts each to the first of
/// them, but to IBM's own over NEC's selection (U+7E8A is FA5Ch, not
/// ED40h), so those two rows come last. U+30FB, the katakana middle dot,
/// is what code page 932 converts undefined bytes to.
const EXTRA: [Extra; 4] = [
    Extra {
        leads: &[(0x81, 0x9F), (0xE0, 0xFC)],
        default_char: 0x30FB,
        last: &[0xED, 0xEE],
    },
    Extra {
        leads: &[(0x81, 0xFE)],
        default_char: b'?' as u16,
        last: &[],
    },
    Extra {
        leads: &[(0x81, 0xFE)],
        default_char: b'?' as u16,
        last: &[],
    },
    Extra {
        leads: &[(0x81, 0xFE)],
        default_char: b'?' as u16,
        last: &[],
    },
];

impl Dbcs {
    /// The code page numbered `number`, if it is one of these.
    pub fn by_number(number: u16) -> Option<&'static Dbcs> {
        static TABLES: [OnceLock<Dbcs>; 4] = [const { OnceLock::new() }; 4];
        let index = NUMBERS.iter().position(|&n| n == number)?;
        Some(TABLES[index].get_or_init(|| read(index)))
    }

    /// Whether `byte` is a lead byte.
    pub fn is_lead(&self, byte: u8) -> bool {
        byte >= 0x80 && self.rows[byte as usize - 0x80] != NO_ROW
    }

    /// The character of the single byte `byte`, 0 for a lead byte.
    pub fn single(&self, byte: u8) -> u16 {
        match byte {
            0..=0x7F => byte as u16,
            _ => self.single[byte as usize - 0x80],
        }
    }

    /// The character of the pair `lead`, `trail`, if the code page
    /// defines it.
    pub fn pair(&self, lead: u8, trail: u8) -> Option<u16> {
        if !self.is_lead(lead) || trail < FIRST_TRAIL {
            return None;
        }
        let row = self.rows[lead as usize - 0x80] as usize;
        match self.double[row * ROW + (trail - FIRST_TRAIL) as usize] {
            0 => None,
            c => Some(c),
        }
    }

    /// The bytes of the character `c`: one byte below 100h, else the lead
    /// byte high and the trail byte low.
    pub fn bytes(&self, c: u16) -> Option<u16> {
        if c < 0x80 {
            return Some(c);
        }
        self.reverse.get(&c).copied()
    }
}

/// Read the code page at `index` of the file.
fn read(index: usize) -> Dbcs {
    let mut at = 0;
    for _ in 0..index {
        at += table_len(at);
    }
    let word = |i: usize| u16::from_le_bytes([DATA[i], DATA[i + 1]]);
    let single: [u16; 128] = std::array::from_fn(|i| word(at + 2 * i));
    let rows: [u8; 128] = std::array::from_fn(|i| DATA[at + 256 + i]);
    let leads = rows.iter().filter(|&&r| r != NO_ROW).count();
    let start = at + 256 + 128;
    let double: Vec<u16> = (0..leads * ROW).map(|i| word(start + 2 * i)).collect();
    let extra = &EXTRA[index];
    let mut reverse = HashMap::new();
    for (i, &c) in single.iter().enumerate() {
        if c != 0 {
            reverse.entry(c).or_insert(0x80 + i as u16);
        }
    }
    let lead_bytes = (0x80..=0xFFu8).filter(|&b| rows[b as usize - 0x80] != NO_ROW);
    let (first, last): (Vec<u8>, Vec<u8>) = lead_bytes.partition(|b| !extra.last.contains(b));
    for lead in first.into_iter().chain(last) {
        let row = rows[lead as usize - 0x80] as usize;
        for t in 0..ROW {
            let c = double[row * ROW + t];
            if c != 0 {
                let code = (lead as u16) << 8 | (FIRST_TRAIL as u16 + t as u16);
                reverse.entry(c).or_insert(code);
            }
        }
    }
    Dbcs {
        single,
        rows,
        double,
        reverse,
        leads: extra.leads,
        default_char: extra.default_char,
    }
}

/// The length of the code page at `at` of the file.
fn table_len(at: usize) -> usize {
    let leads = DATA[at + 256..at + 256 + 128]
        .iter()
        .filter(|&&r| r != NO_ROW)
        .count();
    256 + 128 + leads * ROW * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_holds_the_four_code_pages() {
        let mut at = 0;
        for _ in NUMBERS {
            at += table_len(at);
        }
        assert_eq!(at, DATA.len());
        for (n, extra) in NUMBERS.iter().zip(&EXTRA) {
            let page = Dbcs::by_number(*n).unwrap();
            // The lead byte ranges are the file's lead bytes.
            for b in 0x80..=0xFFu8 {
                let listed = extra.leads.iter().any(|&(lo, hi)| (lo..=hi).contains(&b));
                assert_eq!(page.is_lead(b), listed, "{n}: {b:#X}");
            }
        }
    }

    #[test]
    fn shift_jis() {
        let p = Dbcs::by_number(932).unwrap();
        // "日本" is 93FAh 967Bh; half-width katakana are single bytes.
        assert_eq!(p.pair(0x93, 0xFA), Some(0x65E5));
        assert_eq!(p.pair(0x96, 0x7B), Some(0x672C));
        assert_eq!(p.single(0xB1), 0xFF71);
        assert_eq!(p.bytes(0x65E5), Some(0x93FA));
        // ソ's trail byte is a backslash.
        assert_eq!(p.bytes(0x30BD), Some(0x835C));
        // The repeated characters go to JIS X 0208's and IBM's rows.
        assert_eq!(p.pair(0x87, 0x90), Some(0x2252));
        assert_eq!(p.bytes(0x2252), Some(0x81E0));
        assert_eq!(p.pair(0xED, 0x40), Some(0x7E8A));
        assert_eq!(p.bytes(0x7E8A), Some(0xFA5C));
        assert_eq!(p.pair(0xEE, 0xF9), Some(0xFFE2));
        assert_eq!(p.bytes(0xFFE2), Some(0x81CA));
        assert_eq!(p.pair(0x85, 0x40), None);
    }

    #[test]
    fn the_others() {
        // 中 in GBK, Unified Hangul Code's 한 and Big5's 中.
        assert_eq!(Dbcs::by_number(936).unwrap().bytes(0x4E2D), Some(0xD6D0));
        assert_eq!(Dbcs::by_number(949).unwrap().bytes(0xD55C), Some(0xC7D1));
        assert_eq!(Dbcs::by_number(950).unwrap().bytes(0x4E2D), Some(0xA4A4));
        assert_eq!(Dbcs::by_number(936).unwrap().single(0x80), 0x20AC);
    }
}
