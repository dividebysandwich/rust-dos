//! The record of what a dump's drive read in the first track's pregap, LBA
//! -150 to -1, which disc-archiver writes beside a CUE sheet as
//! `<name>.pregap.json`.
//!
//! The format, `dinorefurb-first-track-pregap` version 1, is described in
//! `docs/pregap-record.md` of kibertoad/refurbished-dinosaurs-toolkit. The
//! file holds none of the disc's data: that of the sectors with data is in
//! the `(Track 0).bin` beside the sheet (`CdImage::attach_lead_file`).
//!
//! The file comes with the image, so anybody may have written it: whatever
//! it holds, `Record::parse` gives a whole record or says why not.

use super::LBA_OFFSET;
use serde_json::Value;

/// The largest file read as a record. One range for each of the 150
/// sectors takes about 10 KB.
pub const MAX_SIZE: u64 = 64 * 1024;

const FORMAT: &str = "dinorefurb-first-track-pregap";
const VERSION: u64 = 1;

/// What reading a sector of the pregap gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// A good sector with data.
    Data,
    /// A good sector whose data is all zero.
    Empty,
    /// Nothing, or a sector with errors: the record's `failed` and
    /// `damaged`.
    Fails,
    /// Nobody knows: the dump didn't read it, or the record says something
    /// of it that this rust-dos doesn't know.
    NotRead,
}

/// What reading each sector of the pregap gave, LBA -150 first.
#[derive(Clone, Debug)]
pub struct Record([Reading; LBA_OFFSET as usize]);

impl Record {
    /// The record in `file`, for an image whose first track has `sectors`
    /// sectors from its INDEX 01 to its end, or why the file isn't one.
    pub fn parse(file: &[u8], sectors: u32) -> Result<Self, String> {
        let record: Value =
            serde_json::from_slice(file).map_err(|_| "it isn't JSON".to_string())?;
        if record["format"].as_str() != Some(FORMAT) {
            return Err("it isn't a record of a pregap".into());
        }
        if record["version"].as_u64() != Some(VERSION) {
            return Err(format!(
                "its version isn't {VERSION}, the one that this rust-dos knows"
            ));
        }
        let Some(of) = record["track1Sectors"].as_u64() else {
            return Err("it doesn't say how long the image's first track is".into());
        };
        if of != sectors as u64 {
            return Err(format!(
                "it is another image's, whose first track has {of} sectors, and this one's has \
                 {sectors}"
            ));
        }
        let ranges = record["ranges"].as_array().map_or(&[][..], Vec::as_slice);
        Self::of_ranges(ranges).ok_or_else(|| {
            "its ranges don't go from sector -150 to sector -1, each after the one before".into()
        })
    }

    /// The record of `ranges`, if they cover the pregap in order.
    fn of_ranges(ranges: &[Value]) -> Option<Self> {
        let mut reads = [Reading::NotRead; LBA_OFFSET as usize];
        let mut next = -(LBA_OFFSET as i64);
        for range in ranges {
            let (first, last) = (range["first"].as_i64()?, range["last"].as_i64()?);
            if first != next || !(first..0).contains(&last) {
                return None;
            }
            let read = match range["read"].as_str()? {
                "data" => Reading::Data,
                "empty" => Reading::Empty,
                "damaged" | "failed" => Reading::Fails,
                _ => Reading::NotRead,
            };
            let index = |lba: i64| (lba + LBA_OFFSET as i64) as usize;
            reads[index(first)..=index(last)].fill(read);
            next = last + 1;
        }
        (next == 0).then_some(Record(reads))
    }

    /// What reading sector `lba` gave, where `lba` has wrapped below 0.
    pub fn read(&self, lba: u32) -> Reading {
        let index = lba.wrapping_add(LBA_OFFSET) as usize;
        self.0.get(index).copied().unwrap_or(Reading::NotRead)
    }

    /// How many of the pregap's sectors gave `read`.
    pub fn count(&self, read: Reading) -> usize {
        self.0.iter().filter(|r| **r == read).count()
    }
}

/// A record with `ranges` (first, last, `read`) for an image whose first
/// track has `sectors` sectors, as disc-archiver writes one.
#[cfg(test)]
pub(crate) fn json(sectors: u32, ranges: &[(i32, i32, &str)]) -> String {
    let ranges: Vec<Value> = ranges
        .iter()
        .map(|(first, last, read)| serde_json::json!({"first": first, "last": last, "read": read}))
        .collect();
    serde_json::json!({
        "format": FORMAT,
        "version": VERSION,
        "track1Sectors": sectors,
        "ranges": ranges,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_sector_reads_as_its_range_says() {
        let ranges = [
            (-150, -136, "notRead"),
            (-135, -20, "empty"),
            (-19, -10, "data"),
            (-9, -6, "damaged"),
            (-5, -3, "failed"),
            // A word of a later rust-dos's.
            (-2, -1, "scratched"),
        ];
        let record = Record::parse(json(7, &ranges).as_bytes(), 7).unwrap();
        let read = |lba: i32| record.read(lba as u32);
        assert_eq!([read(-150), read(-136)], [Reading::NotRead; 2]);
        assert_eq!([read(-135), read(-20)], [Reading::Empty; 2]);
        assert_eq!([read(-19), read(-10)], [Reading::Data; 2]);
        assert_eq!(
            [read(-9), read(-6), read(-5), read(-3)],
            [Reading::Fails; 4]
        );
        assert_eq!([read(-2), read(-1)], [Reading::NotRead; 2]);
        // No sector of the pregap's.
        assert_eq!([read(-151), read(0), read(i32::MAX)], [Reading::NotRead; 3]);
        assert_eq!(record.count(Reading::Fails), 7);
    }

    /// A file that isn't a whole record of this image's is refused, with
    /// the reason, and none makes rust-dos panic.
    #[test]
    fn a_file_that_is_no_record_of_the_image_is_refused() {
        let whole = json(7, &[(-150, -1, "empty")]);
        let why = |file: &str| Record::parse(file.as_bytes(), 7).unwrap_err();
        assert!(Record::parse(whole.as_bytes(), 7).is_ok());
        for file in ["", "{", "\u{feff}{}", &whole[..whole.len() - 1]] {
            assert!(why(file).contains("isn't JSON"), "{file}");
        }
        for file in ["[]", "7", "{}", &whole.replace(FORMAT, "other")] {
            assert!(why(file).contains("isn't a record"), "{file}");
        }
        for version in ["2", "1.0", "\"1\"", "-1", "null"] {
            let file = whole.replace("\"version\":1", &format!("\"version\":{version}"));
            assert!(why(&file).contains("its version"), "{file}");
        }
        assert!(why(&whole.replace("track1Sectors", "sectors")).contains("how long"));
        assert!(why(&json(8, &[(-150, -1, "empty")])).contains("another image's"));
        let odd: [&[(i32, i32, &str)]; 8] = [
            &[],
            &[(-149, -1, "empty")],
            &[(-150, -2, "empty")],
            &[(-150, 0, "empty")],
            &[(-150, -151, "empty"), (-150, -1, "empty")],
            &[(-150, -100, "empty"), (-98, -1, "empty")],
            &[(-150, -100, "empty"), (-100, -1, "empty")],
            &[(-150, -1, "empty"), (0, 5, "empty")],
        ];
        for ranges in odd {
            assert!(why(&json(7, ranges)).contains("its ranges"), "{ranges:?}");
        }
        let replaced = [
            ("-1,", "-1e99,"),
            ("-1,", "9223372036854775807,"),
            ("-150", "-9223372036854775808"),
            ("\"empty\"", "null"),
            ("{\"first\"", "{\"start\""),
        ];
        for (from, to) in replaced {
            let file = whole.replacen(from, to, 1);
            assert_ne!(file, whole);
            assert!(why(&file).contains("its ranges"), "{file}");
        }
    }
}
