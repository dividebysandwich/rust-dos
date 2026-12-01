//! Address-space dumps (`POST /api/memory/dump`) and entry captures
//! (`/api/capture`), for tools that replay a guest function in another CPU
//! emulator from the machine's state at its entry.
//!
//! A dump writes every page of the running linear address space, as the
//! page tables map it or, with paging off, as flat memory, to a blob, and
//! an index of its ranges and the registers to a JSON file beside it.
//!
//! A capture writes a dump once when it is armed (`base.json` and
//! `base.bin`), then records the machine at each entry to the functions it
//! was given, without stopping it, in `captures.bin`: the registers, the
//! top of the stack, and the memory changed since the capture before,
//! which with the dump and the records before it gives the whole address
//! space. The changes come from the generations of RAM's 64-byte blocks
//! (`Bus::page_gen`), which the interpreter bumps on every write. An armed
//! capture keeps the per-instruction hook on, and with it the machine on
//! the interpreter (`exec::run_batch`), so the recompiler's stores, which
//! bump only the blocks with code, don't run. docs/llm-debugging.md
//! describes the files.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Component, Path, PathBuf};

use rust_dos::bus::GEN_SHIFT;
use serde_json::{Value, json};

use crate::cpu::{CR0_PG, CR4_PSE, Cpu, CpuModel, Seg, SegCache};

/// A page's flags, in the dump's index and the capture's mapping records.
pub const PAGE_PRESENT: u32 = 1;
pub const PAGE_WRITABLE: u32 = 2;
pub const PAGE_USER: u32 = 4;
/// Mapped by a 4 MB page directory entry.
pub const PAGE_LARGE: u32 = 8;
/// Not plain RAM: video memory, a ROM, a card's window. Read once as the
/// debugger reads it, and not followed by a capture.
pub const PAGE_DEVICE: u32 = 16;

const PAGE: usize = 0x1000;
/// The 64-byte blocks of a page whose generations `Bus::page_gen` keeps.
const BLOCKS: usize = PAGE >> GEN_SHIFT;
/// The first bytes of `captures.bin`, then the format's version and the
/// size of a record's registers.
const MAGIC: &[u8; 8] = b"RDCAPT01";
const VERSION: u32 = 1;
/// The size of the registers in a record (`write_registers`).
pub const REGISTERS_SIZE: usize = 392;
/// A page directory or page table entry's bits a capture follows: a
/// change to the others (accessed, dirty, the operating system's own) maps
/// nothing new.
const PTE_KEPT: u32 = 0xFFFF_F007;
const PDE_LARGE_KEPT: u32 = 0xFFC0_0087;
const PS: u32 = 0x80;

/// Linear address ranges, inclusive, that a dump or a capture keeps:
/// the pages that overlap one. Empty keeps every page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ranges(Vec<(u32, u32)>);

impl Ranges {
    /// Ranges given as "START-END" in hex, END included, or as a single
    /// address.
    pub fn parse(list: &[String]) -> Result<Ranges, String> {
        let mut ranges = Vec::with_capacity(list.len());
        for item in list {
            let (start, end) = match item.split_once('-') {
                Some((a, b)) => (super::parse_hex(a)?, super::parse_hex(b)?),
                None => {
                    let a = super::parse_hex(item)?;
                    (a, a)
                }
            };
            if end < start {
                return Err(format!("range '{item}' ends before it starts"));
            }
            ranges.push((start, end));
        }
        ranges.sort_unstable();
        Ok(Ranges(ranges))
    }

    /// Whether the page with linear page number `page` is kept.
    fn keeps(&self, page: u32) -> bool {
        if self.0.is_empty() {
            return true;
        }
        let (first, last) = (page << 12, page << 12 | 0xFFF);
        self.0.iter().any(|&(s, e)| s <= last && e >= first)
    }

    fn json(&self) -> Value {
        let list: Vec<String> = self
            .0
            .iter()
            .map(|(s, e)| format!("{s:08X}-{e:08X}"))
            .collect();
        json!(list)
    }
}

/// A linear page's physical page and flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mapped {
    phys: u32,
    flags: u32,
}

/// What decides the mapping besides the tables' contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    paging: bool,
    /// The page directory's physical address.
    dir: u32,
    pse: bool,
    a20: u32,
    /// Linear pages with paging off: all of RAM, and the first megabyte.
    flat_pages: u32,
}

impl Shape {
    fn of(cpu: &Cpu) -> Shape {
        let paging = cpu.cr0 & CR0_PG != 0;
        Shape {
            paging,
            dir: if paging {
                cpu.translate(cpu.cr3 & !0xFFF)
            } else {
                0
            },
            pse: cpu.model >= CpuModel::Pentium && cpu.cr4 & CR4_PSE != 0,
            a20: cpu.bus.a20_mask(),
            flat_pages: (cpu.bus.ram().len().div_ceil(PAGE) as u32).max(0x100),
        }
    }
}

/// The running address space, as its page tables had it when read: the
/// entries' bits that `PTE_KEPT` and `PDE_LARGE_KEPT` keep, and 0 for one
/// not present.
struct Space {
    shape: Shape,
    pdes: Vec<u32>,
    tables: Vec<Option<Box<[u32]>>>,
}

impl Space {
    fn read(cpu: &Cpu) -> Space {
        let shape = Shape::of(cpu);
        let mut space = Space {
            shape,
            pdes: vec![0; 1024],
            tables: vec![None; 1024],
        };
        if shape.paging {
            for i in 0..1024 {
                space.pdes[i] = space.read_pde(cpu, i);
                space.tables[i] = space.read_table(cpu, space.pdes[i]);
            }
        }
        space
    }

    fn entry(cpu: &Cpu, addr: u32) -> u32 {
        cpu.bus.read_32(cpu.translate(addr) as usize)
    }

    fn read_pde(&self, cpu: &Cpu, i: usize) -> u32 {
        let pde = Self::entry(cpu, self.shape.dir + 4 * i as u32);
        match pde {
            _ if pde & 1 == 0 => 0,
            _ if self.shape.pse && pde & PS != 0 => pde & PDE_LARGE_KEPT,
            _ => pde & PTE_KEPT,
        }
    }

    /// The table a kept PDE points at, if it points at one.
    fn read_table(&self, cpu: &Cpu, pde: u32) -> Option<Box<[u32]>> {
        if pde & 1 == 0 || pde & PS != 0 {
            return None;
        }
        let base = pde & !0xFFF;
        let table = (0..1024u32).map(|j| {
            let pte = Self::entry(cpu, base + 4 * j);
            if pte & 1 == 0 { 0 } else { pte & PTE_KEPT }
        });
        Some(table.collect())
    }

    /// A physical address through the A20 gate as it was when this space
    /// was read. The machine's gate may have changed since, and an old
    /// space compared with a new one maps as it did then.
    fn translate(&self, addr: u32) -> u32 {
        addr & self.shape.a20
    }

    /// The physical page of the table entry `j` of `pde` and `table` (or
    /// of the large page `pde`) maps, and its flags.
    fn mapped_in(&self, cpu: &Cpu, pde: u32, table: Option<&[u32]>, j: u32) -> Option<Mapped> {
        if pde & 1 == 0 {
            return None;
        }
        let (phys, flags) = if pde & PS != 0 {
            let phys = self.translate((pde & 0xFFC0_0000) | j << 12) >> 12;
            (phys, PAGE_LARGE | pde & 6)
        } else {
            let pte = table?[j as usize];
            if pte & 1 == 0 {
                return None;
            }
            (self.translate(pte & !0xFFF) >> 12, pde & pte & 6)
        };
        Some(Mapped {
            phys,
            flags: flags | PAGE_PRESENT | device(cpu, phys),
        })
    }

    /// Where linear page `page` is.
    fn get(&self, cpu: &Cpu, page: u32) -> Option<Mapped> {
        if !self.shape.paging {
            if page >= self.shape.flat_pages {
                return None;
            }
            let phys = self.translate(page << 12) >> 12;
            return Some(Mapped {
                phys,
                flags: PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER | device(cpu, phys),
            });
        }
        let i = (page >> 10) as usize;
        self.mapped_in(cpu, self.pdes[i], self.tables[i].as_deref(), page & 0x3FF)
    }

    /// Every mapped linear page that `ranges` keeps, lowest first.
    fn pages(&self, cpu: &Cpu, ranges: &Ranges, mut each: impl FnMut(u32, Mapped)) {
        if !self.shape.paging {
            for page in 0..self.shape.flat_pages {
                if let Some(m) = self.get(cpu, page).filter(|_| ranges.keeps(page)) {
                    each(page, m);
                }
            }
            return;
        }
        for i in 0..1024u32 {
            if self.pdes[i as usize] & 1 == 0 {
                continue;
            }
            for j in 0..1024 {
                let page = i << 10 | j;
                if let Some(m) = self.get(cpu, page).filter(|_| ranges.keeps(page)) {
                    each(page, m);
                }
            }
        }
    }

    /// The physical pages that hold the tables, with the directory
    /// entries that point at each.
    fn table_pages(&self) -> HashMap<u32, Vec<u16>> {
        let mut pages: HashMap<u32, Vec<u16>> = HashMap::new();
        for (i, &pde) in self.pdes.iter().enumerate() {
            if self.tables[i].is_some() {
                // The page the table was read from, which is what the
                // blocks' generations are kept for.
                let page = self.translate(pde & !0xFFF) >> 12;
                pages.entry(page).or_default().push(i as u16);
            }
        }
        pages
    }
}

/// `PAGE_DEVICE` for a physical page that isn't plain RAM.
fn device(cpu: &Cpu, phys: u32) -> u32 {
    if cpu.bus.is_plain_ram((phys as usize) << 12, PAGE) {
        0
    } else {
        PAGE_DEVICE
    }
}

/// The 4 KB of physical page `phys`: RAM as it is, anything else as the
/// debugger reads it, without side effects.
fn page_bytes(cpu: &Cpu, phys: u32, flags: u32, out: &mut Vec<u8>) {
    let at = (phys as usize) << 12;
    if flags & PAGE_DEVICE == 0 {
        out.extend_from_slice(&cpu.bus.ram()[at..at + PAGE]);
    } else {
        out.extend((0..PAGE).map(|i| cpu.bus.peek_8(at + i)));
    }
}

/// A segment register's cache as the JSON files have it.
fn segment_json(c: &SegCache) -> Value {
    json!({"selector": c.selector, "base": c.base, "limit": c.limit, "attr": c.attr})
}

/// The registers, as a dump's index has them: numbers, but the 80-bit
/// FPU registers and the XMM registers in hex.
pub fn registers_json(cpu: &Cpu) -> Value {
    let mut segments = serde_json::Map::new();
    for seg in Seg::ALL {
        segments.insert(
            super::pm::seg_name(seg).into(),
            segment_json(cpu.seg_cache(seg)),
        );
    }
    let fpu: Vec<String> = (0..8)
        .map(|i| format!("{:020X}", cpu.fpu_reg(i).st & ((1u128 << 80) - 1)))
        .collect();
    let xmm: Vec<String> = cpu.sse.xmm.iter().map(|x| format!("{x:032X}")).collect();
    json!({
        "eax": cpu.eax(), "ecx": cpu.ecx(), "edx": cpu.edx(), "ebx": cpu.ebx(),
        "esp": cpu.esp(), "ebp": cpu.ebp(), "esi": cpu.esi(), "edi": cpu.edi(),
        "eip": cpu.eip(), "eflags": cpu.get_cpu_flags().bits(),
        "segments": segments,
        "ldtr": segment_json(&cpu.ldtr),
        "tr": segment_json(&cpu.tr),
        "gdtr": {"base": cpu.gdtr.base, "limit": cpu.gdtr.limit},
        "idtr": {"base": cpu.idtr.base, "limit": cpu.idtr.limit},
        "cr0": cpu.cr0, "cr2": cpu.cr2, "cr3": cpu.cr3, "cr4": cpu.cr4,
        "cpl": cpu.cpl,
        "a20": cpu.bus.a20(),
        "fpu": {
            "control": cpu.fpu_control,
            "status": cpu.fpu_status_word(),
            "tag": cpu.fpu_tag_word(),
            "regs": fpu,
        },
        "mxcsr": cpu.sse.mxcsr,
        "xmm": xmm,
    })
}

/// The registers as a capture's record has them: `REGISTERS_SIZE` bytes,
/// little-endian, laid out as docs/llm-debugging.md says.
pub fn write_registers(cpu: &Cpu, out: &mut Vec<u8>) {
    let start = out.len();
    let gprs = [
        cpu.eax(),
        cpu.ecx(),
        cpu.edx(),
        cpu.ebx(),
        cpu.esp(),
        cpu.ebp(),
        cpu.esi(),
        cpu.edi(),
    ];
    for v in gprs
        .into_iter()
        .chain([cpu.eip(), cpu.get_cpu_flags().bits()])
    {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let segment = |out: &mut Vec<u8>, c: &SegCache| {
        out.extend_from_slice(&c.selector.to_le_bytes());
        out.extend_from_slice(&c.attr.to_le_bytes());
        out.extend_from_slice(&c.base.to_le_bytes());
        out.extend_from_slice(&c.limit.to_le_bytes());
    };
    for seg in Seg::ALL {
        segment(out, cpu.seg_cache(seg));
    }
    segment(out, &cpu.ldtr);
    segment(out, &cpu.tr);
    for table in [cpu.gdtr, cpu.idtr] {
        out.extend_from_slice(&table.base.to_le_bytes());
        out.extend_from_slice(&table.limit.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
    }
    for v in [cpu.cr0, cpu.cr2, cpu.cr3, cpu.cr4] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[cpu.cpl, cpu.bus.a20() as u8, 0, 0]);
    for v in [
        cpu.fpu_control,
        cpu.fpu_status_word(),
        cpu.fpu_tag_word(),
        0,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for i in 0..8 {
        out.extend_from_slice(&cpu.fpu_reg(i).st.to_le_bytes()[..10]);
    }
    out.extend_from_slice(&cpu.sse.mxcsr.to_le_bytes());
    for x in cpu.sse.xmm {
        out.extend_from_slice(&x.to_le_bytes());
    }
    debug_assert_eq!(out.len() - start, REGISTERS_SIZE);
}

fn io_error(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Write a dump of the running address space as `dir/name.json`, its
/// index, and `dir/name.bin`, its pages. Returns what it wrote.
pub fn dump(cpu: &Cpu, dir: &Path, name: &str, ranges: &Ranges) -> Result<Value, String> {
    let space = Space::read(cpu);
    dump_space(cpu, &space, dir, name, ranges)
}

fn dump_space(
    cpu: &Cpu,
    space: &Space,
    dir: &Path,
    name: &str,
    ranges: &Ranges,
) -> Result<Value, String> {
    // One plain component: "..", a drive ("C:x" on Windows) or a folder
    // would put the files somewhere other than `dir`.
    let mut parts = Path::new(name).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    if !plain || name.contains(['/', '\\']) {
        return Err(format!("name '{name}': a file name without a folder"));
    }
    std::fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
    let (index_path, blob_path) = (
        dir.join(format!("{name}.json")),
        dir.join(format!("{name}.bin")),
    );
    let file = File::create(&blob_path).map_err(|e| io_error(&blob_path, e))?;
    let mut blob = BufWriter::with_capacity(1 << 20, file);
    // Pages in a row whose physical pages follow each other with the same
    // flags make one range.
    let mut list: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut bytes = Vec::with_capacity(PAGE);
    let mut error = None;
    space.pages(cpu, ranges, |page, m| {
        match list.last_mut() {
            Some((lin, n, phys, flags))
                if *lin + *n == page && *phys + *n == m.phys && *flags == m.flags =>
            {
                *n += 1
            }
            _ => list.push((page, 1, m.phys, m.flags)),
        }
        bytes.clear();
        page_bytes(cpu, m.phys, m.flags, &mut bytes);
        if error.is_none()
            && let Err(e) = blob.write_all(&bytes)
        {
            error = Some(e);
        }
    });
    if let Some(e) = error {
        return Err(io_error(&blob_path, e));
    }
    blob.flush().map_err(|e| io_error(&blob_path, e))?;
    let mut offset = 0u64;
    let index: Vec<Value> = list
        .iter()
        .map(|&(lin, n, phys, flags)| {
            let range = json!({
                "lin": lin << 12,
                "len": n << 12,
                "phys": phys << 12,
                "flags": flags,
                "offset": offset,
            });
            offset += (n as u64) << 12;
            range
        })
        .collect();
    let doc = json!({
        "format": "rust-dos address space",
        "version": VERSION,
        "blob": format!("{name}.bin"),
        "icount": cpu.executed,
        "emu_ns": cpu.bus.clock.now_ns(),
        "paging": space.shape.paging,
        "ranges_kept": ranges.json(),
        "registers": registers_json(cpu),
        "ranges": index,
    });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    std::fs::write(&index_path, text + "\n").map_err(|e| io_error(&index_path, e))?;
    Ok(json!({
        "index": index_path.display().to_string(),
        "blob": blob_path.display().to_string(),
        "ranges": list.len(),
        "pages": offset >> 12,
        "bytes": offset,
    }))
}

/// What a capture records, as `POST /api/capture` gives it.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The folder the files go in.
    pub dir: PathBuf,
    /// Linear entry addresses, each with the most captures to make there.
    pub entries: Vec<(u32, u32)>,
    /// Capture only where CR3 (its page directory's address) is this.
    pub cr3: Option<u32>,
    /// The most captures in all.
    pub max_total: u64,
    /// The bytes from SS:ESP to copy into each record.
    pub stack_bytes: u32,
    pub ranges: Ranges,
}

/// An entry address being watched.
struct Entry {
    max: u32,
    hits: u32,
}

/// Linear pages that hold a watched entry: a bit for each of the 4 GB's
/// pages, which the per-instruction check looks at first.
struct PageBits(Vec<u64>);

impl PageBits {
    fn new() -> Self {
        PageBits(vec![0; 1 << 14])
    }

    fn set(&mut self, lin: u32) {
        self.0[(lin >> 18) as usize] |= 1 << ((lin >> 12) & 63);
    }

    #[inline(always)]
    fn has(&self, lin: u32) -> bool {
        // SAFETY: lin >> 18 is below 1 << 14.
        unsafe { self.0.get_unchecked((lin >> 18) as usize) >> ((lin >> 12) & 63) & 1 != 0 }
    }
}

/// An armed capture.
pub struct Capture {
    plan: Plan,
    pages: PageBits,
    entries: HashMap<u32, Entry>,
    /// Entries still under their limit.
    open: usize,
    total: u64,
    /// Bytes written to `captures.bin`.
    written: u64,
    out: BufWriter<File>,
    /// Why it stopped recording, once it has.
    stopped: Option<String>,
    space: Space,
    /// Where each physical page of RAM is mapped (its first linear page,
    /// `NONE` for none), and the other linear pages of those mapped more
    /// than once.
    first: Vec<u32>,
    more: HashMap<u32, Vec<u32>>,
    /// The tables' physical pages, and the directory entries that point at
    /// each.
    table_pages: HashMap<u32, Vec<u16>>,
    /// `Bus::page_gen` as the last capture saw it.
    gens: Vec<u32>,
    /// The dirty physical pages, a bit each, while a capture is made.
    dirty: Vec<u64>,
    record: Vec<u8>,
}

const NONE: u32 = u32::MAX;

impl Capture {
    /// Arm a capture: write the base dump, and start watching the entries.
    pub fn arm(cpu: &Cpu, plan: Plan) -> Result<(Capture, Value), String> {
        let space = Space::read(cpu);
        let base = dump_space(cpu, &space, &plan.dir, "base", &plan.ranges)?;
        let path = plan.dir.join("captures.bin");
        let file = File::create(&path).map_err(|e| io_error(&path, e))?;
        let mut out = BufWriter::with_capacity(1 << 20, file);
        let mut header = MAGIC.to_vec();
        header.extend_from_slice(&VERSION.to_le_bytes());
        header.extend_from_slice(&(REGISTERS_SIZE as u32).to_le_bytes());
        out.write_all(&header).map_err(|e| io_error(&path, e))?;
        let mut pages = PageBits::new();
        let mut entries = HashMap::with_capacity(plan.entries.len());
        for &(lin, max) in &plan.entries {
            pages.set(lin);
            entries.insert(lin, Entry { max, hits: 0 });
        }
        let ram_pages = cpu.bus.ram().len() / PAGE;
        let mut capture = Capture {
            open: entries.values().filter(|e| e.max > 0).count(),
            plan,
            pages,
            entries,
            total: 0,
            written: header.len() as u64,
            out,
            stopped: None,
            space,
            first: Vec::new(),
            more: HashMap::new(),
            table_pages: HashMap::new(),
            gens: cpu.bus.page_gen.clone(),
            dirty: vec![0; ram_pages.div_ceil(64)],
            record: Vec::with_capacity(1 << 16),
        };
        capture.mapped(cpu);
        if capture.plan.max_total == 0 {
            capture.stop("max_total");
        } else if capture.open == 0 {
            capture.stop("max_per_entry");
        }
        capture
            .write_plan(None)
            .map_err(|e| io_error(&capture.plan.dir, e))?;
        Ok((capture, base))
    }

    /// Whether it still records.
    #[inline(always)]
    pub fn active(&self) -> bool {
        self.stopped.is_none()
    }

    /// Stop recording, for `reason`.
    pub fn stop(&mut self, reason: &str) {
        if self.stopped.is_none() {
            self.stopped = Some(reason.into());
        }
    }

    /// Before an instruction runs: record it if it is at a watched entry.
    #[inline(always)]
    pub fn before_exec(&mut self, cpu: &Cpu) {
        let lin = cpu.seg_cache(Seg::CS).base.wrapping_add(cpu.eip());
        if self.pages.has(lin) {
            self.at(cpu, lin);
        }
    }

    #[cold]
    #[inline(never)]
    fn at(&mut self, cpu: &Cpu, lin: u32) {
        if self.plan.cr3.is_some_and(|cr3| cpu.cr3 & !0xFFF != cr3) {
            return;
        }
        let Some(entry) = self.entries.get_mut(&lin) else {
            return;
        };
        if entry.hits >= entry.max {
            return;
        }
        let hit = entry.hits;
        entry.hits += 1;
        if entry.hits == entry.max {
            self.open -= 1;
        }
        if let Err(e) = self.record(cpu, lin, hit) {
            self.stop(&format!("error: {e}"));
            return;
        }
        self.total += 1;
        if self.total >= self.plan.max_total {
            self.stop("max_total");
        } else if self.open == 0 {
            self.stop("max_per_entry");
        }
    }

    fn record(&mut self, cpu: &Cpu, lin: u32, hit: u32) -> std::io::Result<()> {
        if cpu.bus.page_gen.len() != self.gens.len() {
            return Err(std::io::Error::other("the machine's memory changed size"));
        }
        let mut rec = std::mem::take(&mut self.record);
        rec.clear();
        rec.extend_from_slice(&[0; 4]);
        rec.extend_from_slice(&(self.total as u32).to_le_bytes());
        rec.extend_from_slice(&lin.to_le_bytes());
        rec.extend_from_slice(&hit.to_le_bytes());
        rec.extend_from_slice(&cpu.executed.to_le_bytes());
        rec.extend_from_slice(&cpu.bus.clock.now_ns().to_le_bytes());
        write_registers(cpu, &mut rec);
        let ss = cpu.seg_cache(Seg::SS).base;
        let n = self.plan.stack_bytes;
        rec.extend_from_slice(&n.to_le_bytes());
        if cpu.stack32() {
            rec.extend(super::pm::read_lin(
                cpu,
                ss.wrapping_add(cpu.esp()),
                n as usize,
            ));
        } else {
            // A 16-bit stack's offsets wrap at 64 KB, as the program's
            // own reads from it do.
            let sp = cpu.esp();
            rec.extend((0..n).map(|i| {
                let lin = ss.wrapping_add(sp.wrapping_add(i) & 0xFFFF);
                super::pm::peek(cpu, lin).unwrap_or(0xFF)
            }));
        }
        self.changes(cpu, &mut rec);
        let size = (rec.len() - 4) as u32;
        rec[..4].copy_from_slice(&size.to_le_bytes());
        let result = self.out.write_all(&rec);
        if result.is_ok() {
            self.written += rec.len() as u64;
        }
        self.record = rec;
        result
    }

    /// The memory changes since the last capture, appended to `rec`: the
    /// linear pages mapped anew, moved or unmapped, then the bytes
    /// written, in runs of 64-byte blocks, and the pages mapped anew.
    fn changes(&mut self, cpu: &Cpu, rec: &mut Vec<u8>) {
        let gens = &cpu.bus.page_gen;
        // The blocks written since the last capture, a page at a time.
        let mut written: Vec<(u32, u64)> = Vec::new();
        let pairs = self
            .gens
            .as_chunks_mut::<BLOCKS>()
            .0
            .iter_mut()
            .zip(gens.as_chunks::<BLOCKS>().0);
        for (page, (old, new)) in pairs.enumerate() {
            if old != new {
                let mask = old
                    .iter()
                    .zip(new)
                    .enumerate()
                    .fold(0u64, |m, (i, (a, b))| m | ((a != b) as u64) << i);
                old.copy_from_slice(new);
                written.push((page as u32, mask));
                self.dirty[page / 64] |= 1 << (page % 64);
            }
        }
        let moved = self.remap(cpu);
        for &(page, _) in &written {
            self.dirty[page as usize / 64] = 0;
        }

        rec.extend_from_slice(&(moved.len() as u32).to_le_bytes());
        for &(page, m) in &moved {
            let (phys, flags) = m.map_or((0, 0), |m| (m.phys << 12, m.flags));
            rec.extend_from_slice(&(page << 12).to_le_bytes());
            rec.extend_from_slice(&phys.to_le_bytes());
            rec.extend_from_slice(&flags.to_le_bytes());
        }
        // Runs of written blocks: linear address, the physical one, and
        // the length; a page mapped anew is all one run.
        let mut runs: Vec<(u32, u32, u32, u32)> = Vec::new();
        let renewed: HashSet<u32> = moved
            .iter()
            .filter(|(_, m)| m.is_some())
            .map(|&(p, _)| p)
            .collect();
        for &(page, m) in &moved {
            if let Some(m) = m {
                runs.push((page << 12, m.phys << 12, PAGE as u32, m.flags));
            }
        }
        for &(phys, mask) in &written {
            let lins = self
                .first
                .get(phys as usize)
                .copied()
                .filter(|&l| l != NONE);
            let more = self.more.get(&phys).map(Vec::as_slice).unwrap_or(&[]);
            for lin in lins.into_iter().chain(more.iter().copied()) {
                if renewed.contains(&lin) {
                    continue;
                }
                let mut i = 0;
                while i < BLOCKS {
                    if mask >> i & 1 == 0 {
                        i += 1;
                        continue;
                    }
                    let start = i;
                    while i < BLOCKS && mask >> i & 1 != 0 {
                        i += 1;
                    }
                    let offset = (start << GEN_SHIFT) as u32;
                    let len = ((i - start) << GEN_SHIFT) as u32;
                    runs.push(((lin << 12) + offset, (phys << 12) + offset, len, 0));
                }
            }
        }
        runs.sort_unstable();
        rec.extend_from_slice(&(runs.len() as u32).to_le_bytes());
        for (lin, phys, len, flags) in runs {
            rec.extend_from_slice(&lin.to_le_bytes());
            rec.extend_from_slice(&len.to_le_bytes());
            if len as usize == PAGE {
                page_bytes(cpu, phys >> 12, flags, rec);
            } else {
                rec.extend_from_slice(&cpu.bus.ram()[phys as usize..(phys + len) as usize]);
            }
        }
    }

    /// Read the tables again where they may have changed, and return the
    /// linear pages whose mapping did, with where each is now.
    fn remap(&mut self, cpu: &Cpu) -> Vec<(u32, Option<Mapped>)> {
        let mut moved = Vec::new();
        let shape = Shape::of(cpu);
        if shape != self.space.shape {
            let old = std::mem::replace(&mut self.space, Space::read(cpu));
            let mut was = HashMap::new();
            old.pages(cpu, &self.plan.ranges, |page, m| {
                was.insert(page, m);
            });
            self.space.pages(cpu, &self.plan.ranges, |page, m| {
                if was.remove(&page) != Some(m) {
                    moved.push((page, Some(m)));
                }
            });
            moved.extend(was.into_keys().map(|page| (page, None)));
            self.table_pages = self.space.table_pages();
        } else if shape.paging {
            let dirty = |page: u32| {
                self.dirty
                    .get(page as usize / 64)
                    .is_some_and(|w| w >> (page % 64) & 1 != 0)
            };
            let mut changed: Vec<usize> = Vec::new();
            if dirty(shape.dir >> 12) {
                for i in 0..1024 {
                    if self.space.read_pde(cpu, i) != self.space.pdes[i] {
                        changed.push(i);
                    }
                }
            }
            for (&page, list) in &self.table_pages {
                if dirty(page) {
                    changed.extend(list.iter().map(|&i| i as usize));
                }
            }
            changed.sort_unstable();
            changed.dedup();
            let mut retabled = false;
            for i in changed {
                let pde = self.space.read_pde(cpu, i);
                // A directory entry can point at another table, or at
                // none, with every page it maps the same.
                retabled |= pde != self.space.pdes[i];
                let table = self.space.read_table(cpu, pde);
                for j in 0..1024u32 {
                    let page = (i as u32) << 10 | j;
                    if !self.plan.ranges.keeps(page) {
                        continue;
                    }
                    let old = self.space.mapped_in(
                        cpu,
                        self.space.pdes[i],
                        self.space.tables[i].as_deref(),
                        j,
                    );
                    let new = self.space.mapped_in(cpu, pde, table.as_deref(), j);
                    if old != new {
                        moved.push((page, new));
                    }
                }
                self.space.pdes[i] = pde;
                self.space.tables[i] = table;
            }
            if retabled {
                self.table_pages = self.space.table_pages();
            }
        }
        if !moved.is_empty() {
            moved.sort_unstable_by_key(|&(page, _)| page);
            self.mapped(cpu);
        }
        moved
    }

    /// Note where each physical page of RAM is mapped.
    fn mapped(&mut self, cpu: &Cpu) {
        self.first.clear();
        self.first.resize(cpu.bus.ram().len() / PAGE, NONE);
        self.more.clear();
        let (first, more) = (&mut self.first, &mut self.more);
        self.space.pages(cpu, &self.plan.ranges, |page, m| {
            if m.flags & PAGE_DEVICE != 0 {
                return;
            }
            let Some(slot) = first.get_mut(m.phys as usize) else {
                return;
            };
            if *slot == NONE {
                *slot = page;
            } else {
                more.entry(m.phys).or_default().push(page);
            }
        });
        self.table_pages = self.space.table_pages();
    }

    /// `capture.json`: the plan, and once it ended, the captures made.
    fn write_plan(&self, end: Option<&str>) -> std::io::Result<()> {
        let mut entries: Vec<(&u32, &Entry)> = self.entries.iter().collect();
        entries.sort_unstable_by_key(|(lin, _)| **lin);
        let list: Vec<Value> = entries
            .iter()
            .map(|(lin, e)| json!({"lin": lin, "max": e.max, "hits": e.hits}))
            .collect();
        let doc = json!({
            "format": "rust-dos entry capture",
            "version": VERSION,
            "state": if end.is_some() { "ended" } else { "armed" },
            "stopped": end,
            "cr3": self.plan.cr3,
            "max_total": self.plan.max_total,
            "stack_bytes": self.plan.stack_bytes,
            "ranges_kept": self.plan.ranges.json(),
            "captures": self.total,
            "registers_size": REGISTERS_SIZE,
            "entries": list,
        });
        let text = serde_json::to_string_pretty(&doc).map_err(std::io::Error::other)?;
        std::fs::write(self.plan.dir.join("capture.json"), text + "\n")
    }

    /// What `GET /api/capture` tells.
    pub fn status(&self) -> Value {
        json!({
            "armed": self.active(),
            "dir": self.plan.dir.display().to_string(),
            "captures": self.total,
            "entries": self.entries.len(),
            "entries_hit": self.entries.values().filter(|e| e.hits > 0).count(),
            "bytes": self.written,
            "stopped": self.stopped,
        })
    }

    /// End the capture: flush its records and write `capture.json` with
    /// what it made. Returns its last status.
    pub fn finish(mut self, reason: &str) -> Value {
        self.stop(reason);
        let mut error = self.out.flush().err().map(|e| e.to_string());
        let end = self.stopped.clone().unwrap_or_default();
        if let Err(e) = self.write_plan(Some(&end)) {
            error.get_or_insert(e.to_string());
        }
        let mut status = self.status();
        status["error"] = json!(error);
        status
    }
}

/// The linear address an entry names: hex, `lin:` and hex, or a
/// SEG:OFF address, which the machine's mode resolves.
pub fn entry_address(cpu: &Cpu, s: &str) -> Result<u32, String> {
    if s.contains(':') {
        return super::parse_addr(cpu, s)?
            .lin
            .ok_or_else(|| format!("'{s}': not a linear address"));
    }
    super::parse_hex(s)
}

impl super::DebugHub {
    /// `POST /api/capture`: resolve the plan's addresses, write the base
    /// dump and start recording.
    pub(super) fn capture_arm(&mut self, cpu: &Cpu, p: super::CapturePlan) -> super::Reply {
        use super::Reply;
        if self.capture.is_some() {
            return Reply::Error(
                409,
                "a capture is armed: DELETE /api/capture ends it".into(),
            );
        }
        if p.dir.is_empty() {
            return Reply::bad("a dir is needed");
        }
        if p.entries.is_empty() {
            return Reply::bad("no entries");
        }
        let mut entries = Vec::with_capacity(p.entries.len());
        let mut seen = HashSet::new();
        for (addr, max) in &p.entries {
            let lin = match entry_address(cpu, addr) {
                Ok(lin) => lin,
                Err(e) => return Reply::bad(e),
            };
            if !seen.insert(lin) {
                return Reply::bad(format!("entry {lin:08X} is given twice"));
            }
            entries.push((lin, max.unwrap_or(p.max_per_entry)));
        }
        let cr3 = match p.cr3.as_deref().map(super::parse_hex).transpose() {
            Ok(cr3) => cr3.map(|v| v & !0xFFF),
            Err(e) => return Reply::bad(e),
        };
        let ranges = match Ranges::parse(&p.ranges) {
            Ok(r) => r,
            Err(e) => return Reply::bad(e),
        };
        let plan = Plan {
            dir: PathBuf::from(&p.dir),
            entries,
            cr3,
            max_total: p.max_total,
            stack_bytes: p.stack_bytes,
            ranges,
        };
        match Capture::arm(cpu, plan) {
            Ok((capture, base)) => {
                let mut status = capture.status();
                status["base"] = base;
                self.capture = Some(Box::new(capture));
                Reply::Json(status)
            }
            Err(e) => Reply::Error(500, e),
        }
    }

    /// `GET /api/capture`: the capture armed, or the last one's end.
    pub(super) fn capture_status(&self) -> Value {
        match &self.capture {
            Some(c) => c.status(),
            None => json!({"armed": false, "last": self.capture_last}),
        }
    }

    /// End a capture that stopped recording: its limits were reached, its
    /// file couldn't be written, or a state was loaded.
    pub(super) fn end_stopped_capture(&mut self) {
        if self.capture.as_ref().is_some_and(|c| !c.active())
            && let Some(capture) = self.capture.take()
        {
            self.capture_last = Some(capture.finish(""));
        }
    }

    /// Stop the capture's recording: the machine is another one now, which
    /// its base and records don't describe.
    pub(super) fn stop_capture(&mut self, reason: &str) {
        if let Some(capture) = &mut self.capture {
            capture.stop(reason);
        }
    }
}
