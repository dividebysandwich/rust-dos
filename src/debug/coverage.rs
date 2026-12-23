//! Code coverage (`/api/coverage`): the instructions that ran while it was
//! on, by linear address (CS base + EIP), each with its length and how
//! often it ran. The hook records them before each instruction, so the
//! interpreter runs everything while it is on, as it does for the trace.
//!
//! A hit is a start of the instruction, so one that is restarted counts
//! each time: after a fault (a page fault the system handles, a debug
//! register's breakpoint), a service trap that waits (a key through INT 16h
//! or 21h runs its trap again, `hle_retry` in `exec.rs`: one call can be
//! thousands of hits), and a REP string instruction stopped at a timer
//! deadline (`instructions/string.rs`). An address keeps the first length
//! its instruction decodes to, though code loaded over it later (an
//! overlay) can differ. Entries are by linear address alone, so processes
//! with code at the same addresses (a launcher and the game it starts, both
//! at 00400000h) are merged unless a `cr3` filter keeps one. Each 4 KB page
//! of linear addresses that code ran on takes 36 KB of the table, up to
//! `MAX_PAGES` pages: code on pages past those isn't recorded, and the
//! summary says how much ran there (`skipped`).

use std::collections::HashMap;

use serde_json::{Value, json};

/// Bytes a page of the table covers.
const PAGE: usize = 0x1000;

/// The most pages the table takes: 16 MB of code, in about 150 MB.
const MAX_PAGES: usize = 4096;

/// What ran at each byte of one page of linear addresses.
struct Page {
    /// How often the instruction that starts at each byte ran (0: none
    /// started there).
    hits: Box<[u64; PAGE]>,
    /// The length of each one, in bytes (0: not known yet).
    lens: Box<[u8; PAGE]>,
    /// The bytes that an instruction which ran starts at (`hits` not 0),
    /// so that a reply counts a page without reading it.
    starts: u16,
}

impl Page {
    fn new() -> Self {
        Page {
            hits: Box::new([0; PAGE]),
            lens: Box::new([0; PAGE]),
            starts: 0,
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

pub struct Coverage {
    /// Whether the hook records.
    pub enabled: bool,
    /// Only while CR3 holds this, if given (`records`).
    pub cr3: Option<u32>,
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
    /// The most pages the table takes (`MAX_PAGES`).
    max_pages: usize,
    /// Instructions run on pages the full table had no room for, each
    /// time.
    skipped: u64,
}

impl Default for Coverage {
    fn default() -> Self {
        Coverage {
            enabled: false,
            cr3: None,
            pages: Vec::new(),
            index: HashMap::new(),
            last: None,
            executed: 0,
            instructions: 0,
            max_pages: MAX_PAGES,
            skipped: 0,
        }
    }
}

impl Coverage {
    /// Forget everything recorded.
    pub fn clear(&mut self) {
        let (enabled, cr3, max_pages) = (self.enabled, self.cr3, self.max_pages);
        *self = Coverage {
            enabled,
            cr3,
            max_pages,
            ..Coverage::default()
        };
    }

    /// Whether the hook records an instruction that runs with `cr3` in
    /// CR3: while it is on, in the process its filter names if it has one.
    #[inline]
    pub fn records(&self, cr3: u32) -> bool {
        self.enabled && self.cr3.is_none_or(|want| cr3 & !0xFFF == want)
    }

    /// The instruction at linear address `lin` runs; `len` gives its
    /// length (None: not known yet, as for one whose bytes go on in a page
    /// that isn't present), asked for until it is known.
    #[inline]
    pub fn record(&mut self, lin: u32, len: impl FnOnce() -> Option<usize>) {
        let number = lin >> 12;
        let at = match self.last {
            Some((last, at)) if last == number => at,
            _ => {
                let at = match self.index.get(&number) {
                    Some(&at) => at,
                    None if self.pages.len() >= self.max_pages => {
                        self.skipped += 1;
                        return;
                    }
                    None => {
                        self.pages.push(Page::new());
                        self.index.insert(number, self.pages.len() - 1);
                        self.pages.len() - 1
                    }
                };
                self.last = Some((number, at));
                at
            }
        };
        let page = &mut self.pages[at];
        let offset = lin as usize & (PAGE - 1);
        if page.hits[offset] == 0 {
            self.instructions += 1;
            page.starts += 1;
        }
        if page.lens[offset] == 0 {
            page.lens[offset] = len().map_or(0, |len| len.clamp(1, 15) as u8);
        }
        page.hits[offset] += 1;
        self.executed += 1;
    }

    /// Each instruction that starts in `from..to`, in address order:
    /// (linear address, length, hits). One whose length isn't known yet
    /// is given as 1 byte.
    fn starts_in(&self, from: u32, to: u64) -> impl Iterator<Item = (u32, u8, u64)> + '_ {
        self.pages_in(from, to)
            .flat_map(move |(number, page)| starts_on(number, page, from, to))
    }

    /// The pages of the table with addresses in `from..to`, in address
    /// order, each with its page number.
    fn pages_in(&self, from: u32, to: u64) -> impl Iterator<Item = (u32, &Page)> + '_ {
        let mut numbers: Vec<u32> = self
            .index
            .keys()
            .copied()
            .filter(|&n| {
                let start = u64::from(n) << 12;
                start + PAGE as u64 > u64::from(from) && start < to
            })
            .collect();
        numbers.sort_unstable();
        numbers
            .into_iter()
            .map(move |number| (number, &self.pages[self.index[&number]]))
    }

    /// Whether it records, and how much it has: instructions run, the
    /// addresses they started at, and the 4 KB pages those are on. When
    /// the table is `full`, `skipped` counts the instructions run on pages
    /// it had no room for.
    pub fn summary(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "cr3": self.cr3.map(|cr3| format!("{cr3:08X}")),
            "executed": self.executed,
            "instructions": self.instructions,
            "pages": self.pages.len(),
            "full": self.pages.len() >= self.max_pages,
            "skipped": self.skipped,
        })
    }

    /// What `GET /api/coverage` gives: the summary, and what ran in
    /// `filter`, at most `limit` entries or ranges. It holds only those,
    /// for the server to turn into JSON (`CoveragePage::json`) away from
    /// the emulator's thread.
    pub fn page(
        &self,
        filter: CoverageFilter,
        format: CoverageFormat,
        limit: usize,
    ) -> CoveragePage {
        let mut matched = 0;
        let mut next = None;
        // Once the reply is full and has found where the next one starts,
        // a page that lies wholly in the window adds its count of starts
        // to `matched`, without its bytes being read: an unfiltered reply
        // from a full table would otherwise read all of its 128 MB of hits
        // while the machine waits.
        let counted = |next: &Option<u32>, number: u32| {
            let start = u64::from(number) << 12;
            next.is_some() && start >= u64::from(filter.from) && start + PAGE as u64 <= filter.to
        };
        let list = match format {
            CoverageFormat::Entries => {
                let mut entries = Vec::with_capacity(limit.min(PAGE));
                for (number, page) in self.pages_in(filter.from, filter.to) {
                    if counted(&next, number) {
                        matched += u64::from(page.starts);
                        continue;
                    }
                    for start in starts_on(number, page, filter.from, filter.to) {
                        matched += 1;
                        if entries.len() < limit {
                            entries.push(start);
                        } else if next.is_none() {
                            next = Some(start.0);
                        }
                    }
                }
                CoverageList::Entries(entries)
            }
            CoverageFormat::Ranges => {
                // The bytes of the window that ran: those of instructions
                // that start in it, and of those that start up to 14 bytes
                // before it and run into it. Merged over the whole window,
                // so that a page ends only where a range does.
                let from = u64::from(filter.from);
                let before = filter.from.saturating_sub(14);
                let mut ranges = Vec::with_capacity(limit.min(PAGE));
                let mut run: Option<(u64, u64)> = None;
                for (number, page) in self.pages_in(before, filter.to) {
                    if counted(&next, number) {
                        matched += u64::from(page.starts);
                        continue;
                    }
                    for (lin, len, _) in starts_on(number, page, before, filter.to) {
                        let (start, end) = (u64::from(lin), u64::from(lin) + u64::from(len));
                        if end <= from {
                            continue;
                        }
                        if start >= from {
                            matched += 1;
                        }
                        match &mut run {
                            // One that follows the run or overlaps it (code
                            // that jumps into the middle of another).
                            Some((_, run_end)) if *run_end >= start => {
                                *run_end = (*run_end).max(end);
                            }
                            _ => {
                                if let Some(done) = run.replace((start, end)) {
                                    keep_range(&mut ranges, &mut next, limit, filter, done);
                                }
                            }
                        }
                    }
                }
                if let Some(done) = run {
                    keep_range(&mut ranges, &mut next, limit, filter, done);
                }
                CoverageList::Ranges(ranges)
            }
        };
        CoveragePage {
            summary: self.summary(),
            matched,
            seg: filter.seg,
            list,
            next,
        }
    }
}

/// Each instruction that starts on `page`, page number `number`, in
/// `from..to`: (linear address, length, hits). One whose length isn't
/// known yet is given as 1 byte.
fn starts_on(
    number: u32,
    page: &Page,
    from: u32,
    to: u64,
) -> impl Iterator<Item = (u32, u8, u64)> + '_ {
    let offsets = page.hits.iter().zip(page.lens.iter()).enumerate();
    offsets.filter_map(move |(offset, (&hits, &len))| {
        let lin = (number << 12) | offset as u32;
        let inside = hits != 0 && lin >= from && u64::from(lin) < to;
        inside.then_some((lin, len.max(1), hits))
    })
}

/// Adds the part of `run`, a run of bytes that ran, that is in `filter`'s
/// window to `ranges`, or, with `limit` of them there, notes where the
/// next reply starts.
fn keep_range(
    ranges: &mut Vec<(u32, u64)>,
    next: &mut Option<u32>,
    limit: usize,
    filter: CoverageFilter,
    (start, end): (u64, u64),
) {
    let (start, end) = (start.max(u64::from(filter.from)), end.min(filter.to));
    // Nothing of it is left in a window whose `from` is past its end.
    if end <= start {
        return;
    }
    if ranges.len() < limit {
        ranges.push((start as u32, end - start));
    } else if next.is_none() {
        *next = Some(start as u32);
    }
}

/// A reply to `GET /api/coverage` (`Coverage::page`).
pub struct CoveragePage {
    summary: Value,
    /// The instructions that start in the filter.
    matched: u64,
    /// The filter's real-mode segment, for each entry's CS:IP.
    seg: Option<u16>,
    list: CoverageList,
    /// Where the next page starts, if `limit` left some out.
    next: Option<u32>,
}

enum CoverageList {
    /// (linear address, length, hits).
    Entries(Vec<(u32, u8, u64)>),
    /// Runs of bytes: (start, length).
    Ranges(Vec<(u32, u64)>),
}

impl CoveragePage {
    /// The reply: the summary, `matched`, the `entries` or `ranges`, and
    /// whether `limit` left some out (`truncated`), with the address to
    /// ask for next as the filter's `from` (`next`).
    pub fn json(&self) -> Value {
        let mut reply = self.summary.clone();
        reply["matched"] = self.matched.into();
        let (key, list) = match &self.list {
            CoverageList::Entries(entries) => {
                let entries = entries.iter().map(|&(lin, len, hits)| {
                    let mut entry = json!({"lin": format!("{lin:08X}"), "len": len, "hits": hits});
                    if let Some(seg) = self.seg {
                        let ip = lin - (u32::from(seg) << 4);
                        entry["cs_ip"] = json!(format!("{seg:04X}:{ip:04X}"));
                    }
                    entry
                });
                ("entries", entries.collect())
            }
            CoverageList::Ranges(ranges) => {
                let ranges = ranges
                    .iter()
                    .map(|&(lin, len)| json!({"lin": format!("{lin:08X}"), "len": len}));
                ("ranges", ranges.collect())
            }
        };
        reply[key] = Value::Array(list);
        reply["truncated"] = self.next.is_some().into();
        reply["next"] = self.next.map(|lin| format!("{lin:08X}")).into();
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Coverage {
        fn starts(&self, filter: CoverageFilter) -> Vec<(u32, u8, u64)> {
            self.starts_in(filter.from, filter.to).collect()
        }

        fn json(&self, filter: CoverageFilter, format: CoverageFormat, limit: usize) -> Value {
            self.page(filter, format, limit).json()
        }
    }

    #[test]
    fn an_instruction_s_length_is_asked_for_once() {
        let mut coverage = Coverage::default();
        let mut asked = 0;
        for _ in 0..3 {
            coverage.record(0x1234, || {
                asked += 1;
                Some(3)
            });
        }
        assert_eq!(asked, 1);
        assert_eq!(coverage.starts(CoverageFilter::ALL), [(0x1234, 3, 3)]);
        assert_eq!((coverage.executed, coverage.instructions), (3, 1));
    }

    #[test]
    fn a_length_not_known_yet_is_asked_for_again() {
        // A 5-byte CALL 2 bytes before a page that isn't present yet: the
        // fetch faults after the hook, and the instruction restarts once
        // the page is in.
        let mut coverage = Coverage::default();
        coverage.record(0x1FFE, || None);
        assert_eq!(coverage.starts(CoverageFilter::ALL), [(0x1FFE, 1, 1)]);
        coverage.record(0x1FFE, || Some(5));
        coverage.record(0x1FFE, || panic!("asked again"));
        assert_eq!(coverage.starts(CoverageFilter::ALL), [(0x1FFE, 5, 3)]);
        assert_eq!((coverage.executed, coverage.instructions), (3, 1));
    }

    #[test]
    fn a_full_table_takes_no_new_pages_and_says_so() {
        let mut coverage = Coverage {
            max_pages: 2,
            ..Coverage::default()
        };
        // Runaway code that slides on past the pages there is room for.
        for lin in [0x1000, 0x2000, 0x3000, 0x2004, 0x3001] {
            coverage.record(lin, || Some(1));
        }
        assert_eq!(
            coverage.starts(CoverageFilter::ALL),
            [(0x1000, 1, 1), (0x2000, 1, 1), (0x2004, 1, 1)]
        );
        let summary = coverage.summary();
        assert_eq!(
            (&summary["pages"], &summary["full"], &summary["skipped"]),
            (&json!(2), &json!(true), &json!(2)),
            "{summary}"
        );
        assert_eq!(summary["executed"], 3);
        coverage.clear();
        assert_eq!(coverage.summary()["full"], false);
    }

    #[test]
    fn ranges_join_instructions_that_touch_or_overlap() {
        let mut coverage = Coverage::default();
        // Two that follow each other across a page, one that overlaps the
        // second (code that jumps into the middle of another), and one
        // after a gap.
        for (lin, len) in [(0x0FFE, 2), (0x1000, 4), (0x1002, 1), (0x1010, 2)] {
            coverage.record(lin, || Some(len));
        }
        let ranges =
            coverage.json(CoverageFilter::ALL, CoverageFormat::Ranges, 10)["ranges"].clone();
        let expected = json!([{"lin": "00000FFE", "len": 6}, {"lin": "00001010", "len": 2}]);
        assert_eq!(ranges, expected);
    }

    #[test]
    fn ranges_cover_the_bytes_of_the_window_that_ran() {
        let mut coverage = Coverage::default();
        // A CALL that runs into the window, one that follows it, and one
        // that runs out of it.
        for (lin, len) in [(0x84FFE, 5), (0x85003, 2), (0x8FFFE, 5)] {
            coverage.record(lin, || Some(len));
        }
        let window = CoverageFilter {
            from: 0x85000,
            to: 0x90000,
            seg: None,
        };
        let ranges = coverage.json(window, CoverageFormat::Ranges, 10);
        let expected = json!([{"lin": "00085000", "len": 5}, {"lin": "0008FFFE", "len": 2}]);
        assert_eq!(ranges["ranges"], expected, "{ranges}");
        // Entries are those that start in it.
        let entries = coverage.json(window, CoverageFormat::Entries, 10);
        let starts: Vec<_> = entries["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["lin"].clone())
            .collect();
        assert_eq!(starts, [json!("00085003"), json!("0008FFFE")]);
        assert_eq!(
            (&ranges["matched"], &entries["matched"]),
            (&json!(2), &json!(2))
        );
    }

    #[test]
    fn ranges_from_past_the_window_s_end_are_none() {
        let mut coverage = Coverage::default();
        // A long instruction that runs out of the window, past a `from`
        // just after its end (a `next` from another window's reply).
        coverage.record(0x8FFFE, || Some(15));
        let past = CoverageFilter {
            from: 0x90005,
            to: 0x90000,
            seg: None,
        };
        let ranges = coverage.json(past, CoverageFormat::Ranges, 10);
        assert_eq!(ranges["ranges"], json!([]), "{ranges}");
        assert_eq!(ranges["truncated"], false, "{ranges}");
        // At the end exactly, none of length 0.
        let at_end = CoverageFilter {
            from: 0x90000,
            ..past
        };
        let ranges = coverage.json(at_end, CoverageFormat::Ranges, 10);
        assert_eq!(ranges["ranges"], json!([]), "{ranges}");
    }

    #[test]
    fn a_segment_gives_its_own_64_kb_and_their_cs_ip() {
        let mut coverage = Coverage::default();
        for lin in [0x0FFFF, 0x10000, 0x1FFFF, 0x20000] {
            coverage.record(lin, || Some(1));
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
        coverage.record(0x100, || Some(1));
        coverage.clear();
        assert!(coverage.enabled);
        assert_eq!(
            coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 10)["entries"],
            json!([])
        );
        // The page cache went with the table.
        coverage.record(0x100, || Some(2));
        assert_eq!(coverage.starts(CoverageFilter::ALL), [(0x100, 2, 1)]);
    }

    #[test]
    fn hits_count_past_4_billion() {
        let mut coverage = Coverage::default();
        coverage.record(0x100, || Some(1));
        // As a loop of one instruction leaves it after a few minutes.
        coverage.pages[0].hits[0x100] = u64::from(u32::MAX);
        coverage.record(0x100, || Some(1));
        let entries = coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 10);
        assert_eq!(entries["entries"][0]["hits"], u64::from(u32::MAX) + 1);
    }

    #[test]
    fn a_limited_reply_says_where_to_go_on() {
        let mut coverage = Coverage::default();
        // Three instructions in a row, then two after a gap.
        for lin in [0x100, 0x101, 0x102, 0x200, 0x201] {
            coverage.record(lin, || Some(1));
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

    #[test]
    fn a_full_reply_counts_the_pages_after_it_without_reading_them() {
        let mut coverage = Coverage::default();
        // Ten pages, each with instructions at its start, in its middle
        // and at its end, one of them running into the next page.
        for number in 0x10..0x1A_u32 {
            for (offset, len) in [(0, 2), (0x7F0, 3), (0xFFE, 4)] {
                coverage.record((number << 12) | offset, || Some(len));
            }
        }
        let windows = [
            CoverageFilter::ALL,
            // Cut in the middle of its first and last pages.
            CoverageFilter {
                from: 0x107F0,
                to: 0x187F1,
                seg: None,
            },
            CoverageFilter::segment(0x1100),
        ];
        for window in windows {
            let all = coverage.starts(window).len() as u64;
            for format in [CoverageFormat::Entries, CoverageFormat::Ranges] {
                for limit in [1, 2, 5, 1000] {
                    let reply = coverage.json(window, format, limit);
                    assert_eq!(reply["matched"], all, "{window:?} {format:?} {limit}");
                }
            }
        }
        // The pages after a full reply are counted, not read: a count
        // made wrong on purpose shows in `matched`.
        let last = coverage.index[&0x19];
        coverage.pages[last].starts += 100;
        let full = coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 1);
        assert_eq!(full["matched"], 130);
        let ranges = coverage.json(CoverageFilter::ALL, CoverageFormat::Ranges, 1);
        assert_eq!(ranges["matched"], 130);
        // A reply that isn't full reads them.
        let read = coverage.json(CoverageFilter::ALL, CoverageFormat::Entries, 1000);
        assert_eq!(read["matched"], 30);
    }
}
