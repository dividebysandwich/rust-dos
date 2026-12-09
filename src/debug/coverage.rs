//! Code coverage (`/api/coverage`): the instructions that ran while it was
//! on, by linear address (CS base + EIP), each with its length and how
//! often it ran. The hook records them before each instruction, so the
//! interpreter runs everything while it is on, as it does for the trace.
//!
//! A hit is a start of the instruction: one that faults and is restarted
//! (a page fault the system handles, a debug register's breakpoint) counts
//! each time. An address keeps the length its instruction had the first
//! time it ran, though code loaded over it later (an overlay, a new
//! process's pages at the same linear address) can differ. Each 4 KB page
//! of linear addresses that code ran on takes 36 KB of the table.

use std::collections::HashMap;

use serde_json::{Value, json};

/// Bytes a page of the table covers.
const PAGE: usize = 0x1000;

/// What ran at each byte of one page of linear addresses.
struct Page {
    /// How often the instruction that starts at each byte ran (0: none
    /// started there).
    hits: Box<[u64; PAGE]>,
    /// The length of each one, in bytes.
    lens: Box<[u8; PAGE]>,
}

impl Page {
    fn new() -> Self {
        Page {
            hits: Box::new([0; PAGE]),
            lens: Box::new([0; PAGE]),
        }
    }
}

/// Which instructions to report: those starting in `from..to` of the
/// linear addresses, and, for a real-mode or V86 segment `seg`, their
/// CS:IP in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverageFilter {
    pub from: u32,
    /// The end, exclusive (`u64` so that it can be past 4 GB).
    pub to: u64,
    pub seg: Option<u16>,
}

impl CoverageFilter {
    pub const ALL: CoverageFilter = CoverageFilter {
        from: 0,
        to: 1 << 32,
        seg: None,
    };

    /// The 64 KB at real-mode segment `seg`, whatever CS ran them.
    pub fn segment(seg: u16) -> Self {
        let from = u32::from(seg) << 4;
        CoverageFilter {
            from,
            to: u64::from(from) + 0x1_0000,
            seg: Some(seg),
        }
    }
}

/// How `/api/coverage` gives what ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverageFormat {
    /// Each instruction: its address, length and hits.
    Entries,
    /// Runs of bytes that instructions which ran cover without a gap.
    Ranges,
}

#[derive(Default)]
pub struct Coverage {
    /// Whether the hook records.
    pub enabled: bool,
    /// The pages of the table, and where each one's linear page number
    /// (address >> 12) is in it.
    pages: Vec<Page>,
    index: HashMap<u32, usize>,
    /// The page the last instruction was on, as (page number, index):
    /// code runs on the same page most of the time.
    last: Option<(u32, usize)>,
    /// Instructions recorded, each time it ran.
    executed: u64,
    /// Addresses with an instruction that ran.
    instructions: u64,
}

impl Coverage {
    /// Forget everything recorded.
    pub fn clear(&mut self) {
        let enabled = self.enabled;
        *self = Coverage {
            enabled,
            ..Coverage::default()
        };
    }

    /// The instruction at linear address `lin` runs; `len` gives its
    /// length, asked for only the first time it runs.
    #[inline]
    pub fn record(&mut self, lin: u32, len: impl FnOnce() -> usize) {
        let number = lin >> 12;
        let at = match self.last {
            Some((last, at)) if last == number => at,
            _ => {
                let pages = &mut self.pages;
                let at = *self.index.entry(number).or_insert_with(|| {
                    pages.push(Page::new());
                    pages.len() - 1
                });
                self.last = Some((number, at));
                at
            }
        };
        let page = &mut self.pages[at];
        let offset = lin as usize & (PAGE - 1);
        if page.hits[offset] == 0 {
            page.lens[offset] = len().clamp(1, 15) as u8;
            self.instructions += 1;
        }
        page.hits[offset] += 1;
        self.executed += 1;
    }

    /// Each instruction that ran in `filter`, in address order: (linear
    /// address, length, hits).
    fn starts(&self, filter: CoverageFilter) -> Vec<(u32, u8, u64)> {
        let mut numbers: Vec<u32> = self
            .index
            .keys()
            .copied()
            .filter(|&n| {
                let start = u64::from(n) << 12;
                start + PAGE as u64 > u64::from(filter.from) && start < filter.to
            })
            .collect();
        numbers.sort_unstable();
        let mut out = Vec::new();
        for number in numbers {
            let page = &self.pages[self.index[&number]];
            for (offset, (&hits, &len)) in page.hits.iter().zip(page.lens.iter()).enumerate() {
                let lin = (number << 12) | offset as u32;
                if hits != 0 && lin >= filter.from && u64::from(lin) < filter.to {
                    out.push((lin, len, hits));
                }
            }
        }
        out
    }

    /// Whether it records, and how much it has: instructions run, the
    /// addresses they started at, and the 4 KB pages those are on.
    pub fn summary(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "executed": self.executed,
            "instructions": self.instructions,
            "pages": self.pages.len(),
        })
    }

    /// The reply to `GET /api/coverage`: the summary, and what ran in
    /// `filter` (`matched` instructions), at most `limit` entries or
    /// ranges. When there are more, `truncated` is true and `next` is the
    /// address to ask for next as the filter's `from`.
    pub fn json(&self, filter: CoverageFilter, format: CoverageFormat, limit: usize) -> Value {
        let starts = self.starts(filter);
        let mut reply = self.summary();
        reply["matched"] = starts.len().into();
        let (key, list, next) = match format {
            CoverageFormat::Entries => {
                let next = starts.get(limit).map(|&(lin, _, _)| lin);
                let entries = starts.iter().take(limit).map(|&(lin, len, hits)| {
                    let mut entry = json!({"lin": format!("{lin:08X}"), "len": len, "hits": hits});
                    if let Some(seg) = filter.seg {
                        let ip = lin - (u32::from(seg) << 4);
                        entry["cs_ip"] = json!(format!("{seg:04X}:{ip:04X}"));
                    }
                    entry
                });
                ("entries", entries.collect::<Vec<_>>(), next)
            }
            CoverageFormat::Ranges => {
                // Merged over the whole filter first, so that a page ends
                // only where a range does.
                let runs = merge(&starts);
                let next = runs.get(limit).map(|&(lin, _)| lin);
                let ranges = runs
                    .into_iter()
                    .take(limit)
                    .map(|(lin, len)| json!({"lin": format!("{lin:08X}"), "len": len}));
                ("ranges", ranges.collect(), next)
            }
        };
        reply[key] = Value::Array(list);
        reply["truncated"] = next.is_some().into();
        reply["next"] = next.map(|lin| format!("{lin:08X}")).into();
        reply
    }
}

/// Runs of bytes covered by the instructions `starts` (in address order),
/// merged where one ends where the next starts or overlaps it: (start,
/// length).
fn merge(starts: &[(u32, u8, u64)]) -> Vec<(u32, u64)> {
    let mut runs: Vec<(u32, u64)> = Vec::new();
    for &(lin, len, _) in starts {
        let end = u64::from(lin) + u64::from(len);
        match runs.last_mut() {
            Some((start, run)) if u64::from(*start) + *run >= u64::from(lin) => {
                *run = (*run).max(end - u64::from(*start));
            }
            _ => runs.push((lin, u64::from(len))),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instruction_s_length_is_asked_for_once() {
        let mut coverage = Coverage::default();
        let mut asked = 0;
        for _ in 0..3 {
            coverage.record(0x1234, || {
                asked += 1;
                3
            });
        }
        assert_eq!(asked, 1);
        assert_eq!(coverage.starts(CoverageFilter::ALL), [(0x1234, 3, 3)]);
        assert_eq!((coverage.executed, coverage.instructions), (3, 1));
    }

    #[test]
    fn ranges_join_instructions_that_touch_or_overlap() {
        let mut coverage = Coverage::default();
        // Two that follow each other across a page, one that overlaps the
        // second (code that jumps into the middle of another), and one
        // after a gap.
        for (lin, len) in [(0x0FFE, 2), (0x1000, 4), (0x1002, 1), (0x1010, 2)] {
            coverage.record(lin, || len);
        }
        let ranges =
            coverage.json(CoverageFilter::ALL, CoverageFormat::Ranges, 10)["ranges"].clone();
        let expected = json!([{"lin": "00000FFE", "len": 6}, {"lin": "00001010", "len": 2}]);
        assert_eq!(ranges, expected);
    }

    #[test]
    fn a_segment_gives_its_own_64_kb_and_their_cs_ip() {
        let mut coverage = Coverage::default();
        for lin in [0x0FFFF, 0x10000, 0x1FFFF, 0x20000] {
            coverage.record(lin, || 1);
        }
        let v = coverage.json(CoverageFilter::segment(0x1000), CoverageFormat::Entries, 10);
        let at: Vec<_> = v["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["cs_ip"].clone())
            .collect();
        assert_eq!(at, [json!("1000:0000"), json!("1000:FFFF")]);
        assert_eq!(
            (v["matched"].as_u64(), v["instructions"].as_u64()),
            (Some(2), Some(4))
        );
    }

    #[test]
    fn clearing_keeps_it_on() {
        let mut coverage = Coverage {
            enabled: true,
            ..Coverage::default()
        };
        coverage.record(0x100, || 1);
        coverage.clear();
        assert!(coverage.enabled);
        assert_eq!(
            coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 10)["entries"],
            json!([])
        );
        // The page cache went with the table.
        coverage.record(0x100, || 2);
        assert_eq!(coverage.starts(CoverageFilter::ALL), [(0x100, 2, 1)]);
    }

    #[test]
    fn hits_count_past_4_billion() {
        let mut coverage = Coverage::default();
        coverage.record(0x100, || 1);
        // As a loop of one instruction leaves it after a few minutes.
        coverage.pages[0].hits[0x100] = u64::from(u32::MAX);
        coverage.record(0x100, || 1);
        let entries = coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 10);
        assert_eq!(entries["entries"][0]["hits"], u64::from(u32::MAX) + 1);
    }

    #[test]
    fn a_limited_reply_says_where_to_go_on() {
        let mut coverage = Coverage::default();
        // Three instructions in a row, then two after a gap.
        for lin in [0x100, 0x101, 0x102, 0x200, 0x201] {
            coverage.record(lin, || 1);
        }
        let first = coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 2);
        assert_eq!(
            (first["truncated"].as_bool(), first["next"].as_str()),
            (Some(true), Some("00000102"))
        );
        assert_eq!(first["entries"].as_array().map(Vec::len), Some(2));
        let from = CoverageFilter {
            from: 0x102,
            ..CoverageFilter::ALL
        };
        let rest = coverage.json(from, CoverageFormat::Entries, 10);
        assert_eq!(
            (rest["truncated"].as_bool(), rest["next"].as_str()),
            (Some(false), None)
        );
        assert_eq!(rest["entries"].as_array().map(Vec::len), Some(3));
        // A page of ranges ends where a range does.
        let ranges = coverage.json(CoverageFilter::ALL, CoverageFormat::Ranges, 1);
        assert_eq!(ranges["ranges"], json!([{"lin": "00000100", "len": 3}]));
        assert_eq!(ranges["next"], "00000200");
    }
}
