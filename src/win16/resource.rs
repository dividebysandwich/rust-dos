//! Resources. KERNEL's resource functions read a module's resources
//! from its NE file as they are. The 32-bit functions a 16-bit program's
//! calls go on to (LoadIconA, DialogBoxParamA, LoadMenuA, LoadStringA and
//! their family) find them in a PE image of resources the module gets
//! when they first need one (`image32`): the same resources with the
//! templates of dialogs and menus, the string tables and the accelerator
//! tables in their 32-bit forms, their strings wide. An instance handle a
//! 16-bit program passes them stands for that image's base.

use super::{Module16, State, global};
use crate::cpu::{Cpu, CpuModel};
use crate::win32::Module;
use crate::win32::memory::{PAGE, PRIVATE, SHARED, USER};
use crate::win32::nls::CodePage;
use crate::win32::shims::Shim;
use rust_dos_ne as ne;
use rust_dos_pe as pe;

/// The resource types whose 32-bit forms differ.
pub(super) const RT_MENU: u16 = 4;
const RT_DIALOG: u16 = 5;
const RT_STRING: u16 = 6;
const RT_ACCELERATOR: u16 = 9;

const DS_SETFONT: u32 = 0x40;
/// A resource that stays cached after the final FreeResource.
const RN_DISCARDABLE: u16 = 0x1000;
/// A resource that KERNEL reads in when it loads the module.
const RN_PRELOAD: u16 = 0x0040;
pub const REFS_SAVED: u16 = 206;

/// What a Win16 program's FindResource, SizeofResource, LoadResource
/// and LockResource took on Windows 98 SE, in instructions of the period
/// CPU, which `gdi32::upload::take` turns into time as it does an
/// upload's (fixtures/probe-win16-resource-time). LoadResource reads a
/// resource from the module's file when the module has no block for
/// it: a non-discardable one's FreeResource frees its block, so each
/// load reads it again; a discardable one's stays in memory until
/// Windows discards it. The probe timed FreeResource with LoadResource
/// and GlobalUnlock with LockResource, which take their time.
struct Costs {
    /// FindResource of a number: fixed, and an entry of its type before
    /// it (or, where it isn't there, each entry).
    find_number: [f64; 2],
    /// FindResource of a name: fixed, and a named entry before it; a
    /// numbered one takes `find_number`'s.
    find_name: [f64; 2],
    /// SizeofResource.
    size: f64,
    /// A LoadResource that reads the bytes: fixed, and a byte.
    read: [f64; 2],
    /// A LoadResource that reads a non-discardable resource of `LARGE`
    /// bytes or more, where it takes other costs than `read`'s: fixed,
    /// and a byte.
    large: Option<[f64; 2]>,
    /// A LoadResource of a resource whose block is in memory with no
    /// handle out (a discardable one, or a discarded one, whose bytes
    /// LockResource then reads).
    cached: f64,
    /// A LoadResource of a resource whose handle is held.
    held: f64,
    /// LockResource of a resource in memory.
    lock: f64,
}

/// A 486DX2-66 (13,569 instructions a ms, #4248): FindResource of a
/// number 26.2 us and 0.28 us an entry before it, of a name 48.6 us and
/// 3.7 us a named entry before it (names like the one looked for; others
/// took less, #4716); SizeofResource 17 us; a read 468 us
/// and 57.9 ns a byte (1.06 ms for 10 KB, 4.40 ms for 65 KB, the line
/// missing sizes from 200 bytes to 65 KB by up to 11%); a load of a
/// resource in memory 40.7 us, of one whose handle is held 31 us;
/// LockResource 9.8 us. The files' bytes came from Windows' disk cache:
/// the first read from the disk took longer (#4700), and so did the
/// program's first loads of discardable resources (#4716).
const I486: Costs = Costs {
    find_number: [356.0, 3.8],
    find_name: [659.0, 50.0],
    size: 231.0,
    read: [6_352.0, 0.786],
    large: None,
    cached: 553.0,
    held: 420.0,
    lock: 134.0,
};

/// A Pentium II 350 (102,494 instructions a ms, #4248): FindResource of
/// a number 2.5 us and 0.03 us an entry, of a name 4.2 us and 0.26 us a
/// named entry; SizeofResource 1.4 us; a read 48.8 us and 7.9 ns a
/// byte; a load of a resource in memory 3.2 us, of a held one 2.4 us;
/// LockResource 1.1 us. The families between the two weren't measured,
/// and take these instructions at their own speed (#4699, #4716).
const PENTIUM_II: Costs = Costs {
    find_number: [258.0, 3.2],
    find_name: [433.0, 26.9],
    size: 139.0,
    read: [5_004.0, 0.807],
    large: None,
    cached: 326.0,
    held: 250.0,
    lock: 116.0,
};

/// Windows for Workgroups 3.11 on the 486DX2-66 of [`I486`], in its
/// instructions (fixtures/probe-win16-resource-time, its README's
/// "Windows for Workgroups 3.11", `fit.py --split 8100` of
/// `res16-486-trio64-8-wfw311.txt`): FindResource of a number 11.4 us
/// and 0.28 us an entry before it, of a name 21.4 us and 3.65 us a named
/// entry; SizeofResource 4.0 us; a read of up to 4,200 bytes 356 us and
/// 33.5 ns a byte (the line misses the six sizes by up to 30%); a
/// non-discardable resource of 8,100 bytes or more read again 7.14 ms
/// and 65.0 ns a byte (by 1% or less, up to 67 KB); a load of a resource
/// in memory 18.8 us, of a held one 12.8 us; LockResource 3.5 us.
/// [`Shim::Win31ResourceCosts`] charges these.
///
/// The size doesn't decide the 7 ms step alone: in `STEP16.EXE`, another
/// module that holds a 16 KB block, and in `RESP16.EXE`'s parts after its
/// loop, the same resources loaded in 0.6 to 1.3 ms, and GlobalAlloc and
/// GlobalFree took about as long (7.07 ms) only from 128 KB (`grow_`).
/// What decides it is open (#4731). The shim charges it from 8,100 bytes, the
/// smallest size RES16.EXE's loop took it at: that loop's next size down
/// was 4,200 bytes, and nothing between was timed in its state. A discarded
/// resource that LockResource reads again takes `read` (0.80 ms on WfW for
/// 10 KB, the line 0.70). Windows 98 SE's are [`I486`]'s.
///
/// [`Shim::Win31ResourceCosts`]: crate::win32::shims::Shim::Win31ResourceCosts
const WIN31_I486: Costs = Costs {
    find_number: [154.8, 3.7],
    find_name: [290.9, 49.6],
    size: 54.9,
    read: [4_834.4, 0.454],
    large: Some([96_884.5, 0.882]),
    cached: 255.1,
    held: 173.3,
    lock: 47.3,
};

/// Windows for Workgroups 3.11 on the Pentium II 350 of [`PENTIUM_II`]
/// (the same board, CPU and memory, a Trio64; `fit.py --split 8100` of
/// `res16-pii350-trio64-8-wfw311.txt`): FindResource of a number 1.11 us
/// and 0.03 us an entry, of a name 1.83 us and 0.30 us a named entry;
/// SizeofResource 0.31 us; a read of up to 4,200 bytes 40.5 us and 4.3 ns
/// a byte; a non-discardable one of 8,100 bytes or more 604 us and 9.7 ns
/// a byte (within 1.3%); a load of a resource in memory 1.56 us, of a
/// held one 1.13 us; LockResource 0.54 us. As with Windows 98's, the
/// families after the 486 take these instructions at their own speed.
const WIN31_PENTIUM_II: Costs = Costs {
    find_number: [113.3, 3.2],
    find_name: [188.1, 30.6],
    size: 31.6,
    read: [4_151.6, 0.442],
    large: Some([61_912.4, 0.991]),
    cached: 159.6,
    held: 115.9,
    lock: 55.4,
};

/// The bytes from which a non-discardable resource takes `Costs::large`.
const LARGE: usize = 8_100;

impl Costs {
    /// A read of `bytes` bytes: by LoadResource of a non-discardable
    /// resource with no block in memory, its first load or one after its
    /// FreeResource (`load`), or by LockResource of a discarded one.
    fn read(&self, bytes: usize, load: bool) -> f64 {
        let [fixed, byte] = match self.large {
            Some(large) if load && bytes >= LARGE => large,
            _ => self.read,
        };
        fixed + byte * bytes as f64
    }
}

/// Let the time of `of` the emulated CPU's family's costs pass: Windows
/// 98 SE's, or for a Win16 task with `Shim::Win31ResourceCosts`, Windows
/// for Workgroups 3.11's. The 386 takes the 486's instructions, the
/// families after the 486 the Pentium II's.
fn take(cpu: &mut Cpu, of: impl Fn(&Costs) -> f64) {
    let old = matches!(cpu.model, CpuModel::I386 | CpuModel::I486);
    let win31 = super::has_task_shim(cpu, Shim::Win31ResourceCosts);
    let costs = match (win31, old) {
        (false, true) => &I486,
        (false, false) => &PENTIUM_II,
        (true, true) => &WIN31_I486,
        (true, false) => &WIN31_PENTIUM_II,
    };
    crate::win32::gdi32::upload::take(cpu, of(costs));
}

/// Let FindResource's time pass, found or not: the entries of the
/// types of `kind` it passes before `name`, or all of them where it
/// isn't there.
pub fn take_find_time(cpu: &mut Cpu, module: u16, name: &ne::ResId, kind: &ne::ResId) {
    let (mut named, mut numbered) = (0u32, 0u32);
    if let Some(index) = super::module_index(cpu, module)
        && let Ok(parsed) = ne::Module::parse(&cpu.bus.win32.win16.modules[index].file)
    {
        'types: for rt in parsed
            .resources
            .iter()
            .filter(|rt| rt.type_id.matches(kind))
        {
            for r in &rt.resources {
                if r.id.matches(name) {
                    break 'types;
                }
                match r.id {
                    ne::ResId::Name(_) => named += 1,
                    ne::ResId::Int(_) => numbered += 1,
                }
            }
        }
    }
    let by_name = matches!(name, ne::ResId::Name(_));
    take(cpu, |c| {
        let numbers = c.find_number[1] * f64::from(numbered);
        if by_name {
            c.find_name[0] + c.find_name[1] * f64::from(named) + numbers
        } else {
            c.find_number[0] + c.find_number[1] * f64::from(named) + numbers
        }
    });
}

/// Let SizeofResource's time pass.
pub fn take_size_time(cpu: &mut Cpu) {
    take(cpu, |c| c.size);
}

#[derive(Clone, Copy, Debug)]
pub enum Block {
    /// Old states kept the block but have no record of outstanding
    /// calls. Existing holders keep that block and its old lifetime.
    Legacy { module: u16, id: u16 },
    Loaded { module: u16, id: u16, refs: u16 },
}

impl Default for Block {
    fn default() -> Self {
        Self::Legacy { module: 0, id: 0 }
    }
}

impl Block {
    pub(super) fn origin(self) -> (u16, u16) {
        match self {
            Self::Legacy { module, id } | Self::Loaded { module, id, .. } => (module, id),
        }
    }
}

crate::win32::state_variants!(Block {
    Legacy { module, id },
    Loaded { module, id, refs },
});

/// A resource type or name, in the order a PE directory has them: names
/// first, sorted, then numbers.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Name(String),
    Id(u16),
}

fn key(id: &ne::ResId) -> Key {
    match id {
        ne::ResId::Int(n) => Key::Id(*n),
        ne::ResId::Name(s) => Key::Name(s.to_ascii_uppercase()),
    }
}

fn wide(page: CodePage, bytes: &[u8]) -> Vec<u8> {
    page.decode(bytes)
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect()
}

/// A reader of a 16-bit resource's bytes.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> u8 {
        let b = self.bytes.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        b
    }

    fn u16(&mut self) -> u16 {
        self.u8() as u16 | (self.u8() as u16) << 8
    }

    fn u32(&mut self) -> u32 {
        self.u16() as u32 | (self.u16() as u32) << 16
    }

    fn sz(&mut self) -> &[u8] {
        let start = self.at.min(self.bytes.len());
        let len = self.bytes[start..]
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.bytes.len() - start);
        self.at = start + len + 1;
        &self.bytes[start..start + len]
    }

    fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }
}

/// A 32-bit resource being written, its text from the code page of the
/// 16-bit one's.
struct Writer(Vec<u8>, CodePage);

impl Writer {
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn wsz(&mut self, s: &[u8]) {
        self.0.extend_from_slice(&wide(self.1, s));
        self.u16(0);
    }

    fn align4(&mut self) {
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
    }
}

/// A 16-bit dialog template in its 32-bit form.
pub fn dialog32(page: CodePage, bytes: &[u8]) -> Vec<u8> {
    let mut r = Reader { bytes, at: 0 };
    let mut w = Writer(Vec::new(), page);
    let style = r.u32();
    let count = r.u8();
    w.u32(style);
    w.u32(0);
    w.u16(count as u16);
    for _ in 0..4 {
        w.u16(r.u16());
    }
    // The menu.
    match r.bytes.get(r.at).copied().unwrap_or(0) {
        0 => {
            r.at += 1;
            w.u16(0);
        }
        0xFF => {
            r.at += 1;
            let id = r.u16();
            w.u16(0xFFFF);
            w.u16(id);
        }
        _ => {
            let s = r.sz().to_vec();
            w.wsz(&s);
        }
    }
    // The class, the caption and the font.
    let class = r.sz().to_vec();
    w.wsz(&class);
    let caption = r.sz().to_vec();
    w.wsz(&caption);
    if style & DS_SETFONT != 0 {
        w.u16(r.u16());
        let face = r.sz().to_vec();
        w.wsz(&face);
    }
    for _ in 0..count {
        w.align4();
        let (x, y, cx, cy, id) = (r.u16(), r.u16(), r.u16(), r.u16(), r.u16());
        let style = r.u32();
        w.u32(style);
        w.u32(0);
        for v in [x, y, cx, cy, id] {
            w.u16(v);
        }
        let class = r.bytes.get(r.at).copied().unwrap_or(0);
        if class & 0x80 != 0 {
            r.at += 1;
            w.u16(0xFFFF);
            w.u16(class as u16);
        } else {
            let s = r.sz().to_vec();
            w.wsz(&s);
        }
        if r.bytes.get(r.at) == Some(&0xFF) {
            r.at += 1;
            let id = r.u16();
            w.u16(0xFFFF);
            w.u16(id);
        } else {
            let s = r.sz().to_vec();
            w.wsz(&s);
        }
        let extra = r.u8() as usize;
        w.u16(extra as u16);
        let data = r.bytes.get(r.at..r.at + extra).unwrap_or(&[]).to_vec();
        r.at += extra;
        w.0.extend_from_slice(&data);
    }
    w.0
}

const MF_POPUP: u16 = 0x0010;
const MF_END: u16 = 0x0080;

/// A 16-bit menu template in its 32-bit form. Its header gives the bytes
/// between itself and the first item (`offset` of the Windows SDK's
/// MENUITEMTEMPLATEHEADER), which the 32-bit form leaves out.
pub fn menu32(page: CodePage, bytes: &[u8]) -> Vec<u8> {
    menu32_texts(page, bytes).0
}

/// `menu32`, and where the text of each item is in the 16-bit template, in
/// the items' order there: None for an empty one.
pub fn menu32_texts(page: CodePage, bytes: &[u8]) -> (Vec<u8>, Vec<Option<u16>>) {
    let mut r = Reader { bytes, at: 0 };
    let mut w = Writer(Vec::new(), page);
    let mut texts = Vec::new();
    let (version, offset) = (r.u16(), r.u16());
    w.u16(version);
    r.at += offset as usize;
    if version == 1 {
        // A MENUEX template's header has the bar's help id too.
        w.u16(4);
        w.u32(0);
        menu_items_ex(&mut r, &mut w, &mut texts, 0);
    } else {
        w.u16(0);
        menu_items(&mut r, &mut w, &mut texts, 0);
    }
    (w.0, texts)
}

/// An item's text, whose place goes to `texts`.
fn menu_text(r: &mut Reader, w: &mut Writer, texts: &mut Vec<Option<u16>>) {
    let at = r.at as u16;
    let text = r.sz().to_vec();
    texts.push((!text.is_empty()).then_some(at));
    w.wsz(&text);
}

/// A menu's items, to the one with MF_END, each popup's own items after
/// it.
fn menu_items(r: &mut Reader, w: &mut Writer, texts: &mut Vec<Option<u16>>, depth: u32) {
    while !r.done() {
        let flags = r.u16();
        w.u16(flags);
        if flags & MF_POPUP == 0 {
            w.u16(r.u16());
        }
        menu_text(r, w, texts);
        if flags & MF_POPUP != 0 && depth < 16 {
            menu_items(r, w, texts, depth + 1);
        }
        if flags & MF_END != 0 {
            return;
        }
    }
}

/// `menu_items` for a MENUEX template. A 16-bit item has its type and its
/// state in doublewords, its id in a word and a byte of flags (1 for a
/// popup, MF_END), with nothing aligned
/// (fixtures/probe-menu-template-data).
fn menu_items_ex(r: &mut Reader, w: &mut Writer, texts: &mut Vec<Option<u16>>, depth: u32) {
    while !r.done() {
        let (kind, state, id, flags) = (r.u32(), r.u32(), r.u16(), r.u8() as u16);
        w.u32(kind);
        w.u32(state);
        w.u32(id as u32);
        w.u16(flags);
        menu_text(r, w, texts);
        w.0.resize(w.0.len().next_multiple_of(4), 0);
        if flags & 1 != 0 {
            w.u32(r.u32());
            if depth < 16 {
                menu_items_ex(r, w, texts, depth + 1);
            }
        }
        if flags & MF_END != 0 {
            return;
        }
    }
}

/// A 16-bit string table block in its 32-bit form.
fn strings32(page: CodePage, bytes: &[u8]) -> Vec<u8> {
    let mut r = Reader { bytes, at: 0 };
    let mut w = Writer(Vec::new(), page);
    for _ in 0..16 {
        let len = r.u8() as usize;
        let text = r.bytes.get(r.at..r.at + len).unwrap_or(&[]).to_vec();
        r.at += len;
        let units = page.decode(&text);
        w.u16(units.len() as u16);
        for u in units {
            w.u16(u);
        }
    }
    w.0
}

/// A 16-bit accelerator table in its 32-bit form.
fn accelerators32(bytes: &[u8]) -> Vec<u8> {
    let mut w = Writer(Vec::new(), CodePage::WESTERN);
    for entry in bytes.as_chunks::<5>().0 {
        w.u16(entry[0] as u16);
        w.u16(u16::from_le_bytes([entry[1], entry[2]]));
        w.u16(u16::from_le_bytes([entry[3], entry[4]]));
        w.u16(0);
        if entry[0] & 0x80 != 0 {
            break;
        }
    }
    w.0
}

/// The 32-bit form of the resource `data` of the type `kind`.
fn convert(page: CodePage, kind: &Key, data: &[u8]) -> Vec<u8> {
    match kind {
        Key::Id(RT_DIALOG) => dialog32(page, data),
        Key::Id(RT_MENU) => menu32(page, data),
        Key::Id(RT_STRING) => strings32(page, data),
        Key::Id(RT_ACCELERATOR) => accelerators32(data),
        _ => data.to_vec(),
    }
}

/// The resource section of the resources `resources` (type, name, data)
/// at the RVA `rva`, and the length of its directories, data entries and
/// names, which come before the resources' data.
fn section(page: CodePage, resources: &[(Key, Key, Vec<u8>)], rva: u32) -> (Vec<u8>, usize) {
    use std::collections::BTreeMap;
    let mut tree: BTreeMap<&Key, BTreeMap<&Key, &[u8]>> = BTreeMap::new();
    for (kind, name, data) in resources {
        tree.entry(kind).or_default().entry(name).or_insert(data);
    }
    let dir_size = |n: usize| 16 + 8 * n;
    let mut at = dir_size(tree.len());
    let mut type_dirs = Vec::new();
    for names in tree.values() {
        type_dirs.push(at);
        at += dir_size(names.len());
    }
    // Each name's directory has one language.
    let mut name_dirs = Vec::new();
    for names in tree.values() {
        for _ in names.values() {
            name_dirs.push(at);
            at += dir_size(1);
        }
    }
    let leaves = name_dirs.len();
    let data_entries = at;
    at += 16 * leaves;
    // The names' strings.
    let mut strings: Vec<(&Key, usize)> = Vec::new();
    let mut string_bytes = Vec::new();
    for (kind, names) in &tree {
        for key in std::iter::once(*kind).chain(names.keys().copied()) {
            if let Key::Name(s) = key
                && !strings.iter().any(|(k, _)| *k == key)
            {
                strings.push((key, at + string_bytes.len()));
                let units = page.decode(s.as_bytes());
                string_bytes.extend_from_slice(&(units.len() as u16).to_le_bytes());
                for u in units {
                    string_bytes.extend_from_slice(&u.to_le_bytes());
                }
            }
        }
    }
    let mut out = vec![0u8; at];
    out.extend_from_slice(&string_bytes);
    let directory_len = out.len();
    let put32 = |out: &mut Vec<u8>, at: usize, v: u32| {
        out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let name_field = |key: &Key| match key {
        Key::Id(n) => *n as u32,
        Key::Name(_) => {
            0x8000_0000
                | strings
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map_or(0, |(_, at)| *at as u32)
        }
    };
    let directory = |out: &mut Vec<u8>, at: usize, keys: &[&Key], targets: &[u32]| {
        let named = keys.iter().filter(|k| matches!(k, Key::Name(_))).count();
        out[at + 12..at + 14].copy_from_slice(&(named as u16).to_le_bytes());
        out[at + 14..at + 16].copy_from_slice(&((keys.len() - named) as u16).to_le_bytes());
        for (i, (key, target)) in keys.iter().zip(targets).enumerate() {
            put32(out, at + 16 + 8 * i, name_field(key));
            put32(out, at + 20 + 8 * i, *target);
        }
    };
    let kinds: Vec<&Key> = tree.keys().copied().collect();
    let targets: Vec<u32> = type_dirs.iter().map(|&d| 0x8000_0000 | d as u32).collect();
    directory(&mut out, 0, &kinds, &targets);
    let mut leaf = 0;
    for (names, &type_dir) in tree.values().zip(&type_dirs) {
        let keys: Vec<&Key> = names.keys().copied().collect();
        let dirs: Vec<u32> = (0..keys.len())
            .map(|i| 0x8000_0000 | name_dirs[leaf + i] as u32)
            .collect();
        directory(&mut out, type_dir, &keys, &dirs);
        for data in names.values() {
            let entry = data_entries + 16 * leaf;
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
            let at = rva + out.len() as u32;
            put32(&mut out, entry, at);
            put32(&mut out, entry + 4, data.len() as u32);
            out.extend_from_slice(data);
            let neutral = Key::Id(0);
            directory(&mut out, name_dirs[leaf], &[&neutral], &[entry as u32]);
            leaf += 1;
        }
    }
    (out, directory_len)
}

/// Where the resource section of a 32-bit image of resources starts.
const RSRC_RVA: u32 = 0x1000;

/// The 32-bit image named `name` of the resource section `rsrc`, with
/// its base at `base`.
fn build_image32(name: &str, rsrc: &[u8], base: u32) -> Vec<u8> {
    let mut b = pe::Builder::dll(base, name);
    let rva = b.section(".rsrc", rsrc, pe::SCN_INITIALIZED_DATA | pe::SCN_READ);
    debug_assert_eq!(rva, RSRC_RVA);
    b.directory(pe::DIR_RESOURCE, rva, rsrc.len() as u32);
    b.build()
}

/// The resource section of the module's 32-bit image, and how much of
/// the image, from its start, comes before the resources' data.
fn section_of(page: CodePage, module: &Module16) -> (Vec<u8>, u32) {
    let (rsrc, directory_len) = section(page, &resources_of(page, module), RSRC_RVA);
    (rsrc, RSRC_RVA + directory_len as u32)
}

/// The base of the 32-bit image of the resources of the module at
/// `index`, made now if it has none yet. 0 if there is no memory for it.
///
/// Only the image's headers and resource directory get pages now. The
/// pages of a resource's data come in when a resource function first
/// asks for it (`page_in`), as Windows reads the pages of an image from
/// its file when they are first touched. A module's resources can be
/// much larger than what a program uses at once, as the 28 MB of sounds
/// of Metal Marines' METALENG.DLL, and they would otherwise take that
/// much of the machine's memory.
pub fn image32(cpu: &mut Cpu, index: usize) -> u32 {
    let page = crate::win32::nls::ansi(cpu);
    let module = &cpu.bus.win32.win16.modules[index];
    if module.resources32 != 0 {
        return module.resources32;
    }
    let name = format!("{}.16", module.name);
    let (rsrc, eager) = section_of(page, module);
    // The headers' page and the resource section: the image is built
    // only once its base is known.
    let size = (RSRC_RVA + rsrc.len() as u32).next_multiple_of(PAGE);
    let eager = eager.next_multiple_of(PAGE).min(size);
    let pid = cpu.bus.win32.win16.pid;
    let made = super::with_win16(cpu, pid, |p, bus| {
        let base = p.memory.reserve_image(None, size, PRIVATE, SHARED)?;
        let file = build_image32(&name, &rsrc, base);
        debug_assert_eq!(file.len() as u32, size);
        let written = p.memory.commit(bus, base, eager, USER).and_then(|()| {
            let end = (eager as usize).min(file.len());
            p.memory.write(bus, base, &file[..end])
        });
        if written.is_none() {
            p.memory.release_region(bus, base);
            return None;
        }
        p.modules.push(Module {
            name: name.clone(),
            path: String::new(),
            base,
            size,
            entry: 0,
            refs: 0,
            flags: crate::win32::loader::BUILTIN | crate::win32::loader::DATAFILE,
            deps: Vec::new(),
        });
        Some((base, file))
    })
    .flatten();
    let module = &mut cpu.bus.win32.win16.modules[index];
    match made {
        Some((base, file)) => {
            module.resources32 = base;
            module.image32 = Some(file.into());
            base
        }
        None => 0,
    }
}

/// Give pages to the part of the 32-bit image of resources at `base`
/// that the `len` bytes at `at` are in, and fill them from the image,
/// before a resource function hands out the address of a resource's
/// data. True when they have pages, or `base` isn't such an image; false
/// when there is no memory for them.
pub fn page_in(cpu: &mut Cpu, base: u32, at: u32, len: u32) -> bool {
    let page = crate::win32::nls::ansi(cpu);
    if !super::in_win16(cpu) {
        return true;
    }
    let win16 = &cpu.bus.win32.win16;
    let pid = win16.pid;
    let Some(index) = win16.modules.iter().position(|m| m.resources32 == base) else {
        return true;
    };
    let Some(Some(size)) = super::with_win16(cpu, pid, |p, _| {
        p.modules.iter().find(|m| m.base == base).map(|m| m.size)
    }) else {
        return true;
    };
    let first = at.saturating_sub(base) / PAGE * PAGE;
    let end = (at.saturating_sub(base) as u64 + len.max(1) as u64).min(size as u64) as u32;
    let missing: Vec<u32> = super::with_win16(cpu, pid, |p, bus| {
        (first..end)
            .step_by(PAGE as usize)
            .filter(|&offset| p.memory.translate(bus, base + offset).is_none())
            .collect()
    })
    .unwrap_or_default();
    if missing.is_empty() {
        return true;
    }
    // The image's bytes, built again after a saved state was loaded,
    // which doesn't keep them.
    let module = &cpu.bus.win32.win16.modules[index];
    let file = match &module.image32 {
        Some(file) => file.clone(),
        None => {
            let (rsrc, _) = section_of(page, module);
            let name = format!("{}.16", module.name);
            let file: std::sync::Arc<[u8]> = build_image32(&name, &rsrc, base).into();
            cpu.bus.win32.win16.modules[index].image32 = Some(file.clone());
            file
        }
    };
    super::with_win16(cpu, pid, |p, bus| {
        for offset in missing {
            p.memory.commit(bus, base + offset, PAGE, USER)?;
            let from = (offset as usize).min(file.len());
            let to = (offset as usize + PAGE as usize).min(file.len());
            p.memory.write(bus, base + offset, &file[from..to])?;
        }
        Some(())
    })
    .flatten()
    .is_some()
}

/// The module's resources, in their 32-bit forms.
fn resources_of(page: CodePage, module: &Module16) -> Vec<(Key, Key, Vec<u8>)> {
    let Ok(parsed) = ne::Module::parse(&module.file) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for kind in &parsed.resources {
        let k = key(&kind.type_id);
        for res in &kind.resources {
            let Ok(data) = parsed.resource_data(&module.file, res) else {
                continue;
            };
            out.push((k.clone(), key(&res.id), convert(page, &k, data)));
        }
    }
    // The names the name table gives resources, as the 32-bit functions
    // find them.
    for (kind, name, t, id) in name_table(&module.file, &parsed) {
        let (number, alias) = (
            (key(&ne::ResId::Int(t)), key(&ne::ResId::Int(id))),
            (key(&kind), key(&name)),
        );
        if out.iter().any(|(k, n, _)| (k, n) == (&alias.0, &alias.1)) {
            continue;
        }
        if let Some(data) = out
            .iter()
            .find(|(k, n, _)| (k, n) == (&number.0, &number.1))
            .map(|r| r.2.clone())
        {
            out.push((alias.0, alias.1, data));
        }
    }
    out
}

/// The resource a 16-bit program names: a number (a pointer whose
/// selector is 0), "#number" or a name, given the pointer's flat address
/// or the number.
pub fn res_id(cpu: &Cpu, arg: u32) -> ne::ResId {
    if arg < 0x1_0000 {
        return ne::ResId::Int(arg as u16);
    }
    let text = super::string(cpu, arg);
    match text.strip_prefix('#').and_then(|n| n.parse().ok()) {
        Some(n) => ne::ResId::Int(n),
        None => ne::ResId::Name(text),
    }
}

/// A resource handle (HRSRC): its type's place and its own in the
/// module's resource table, from 1, as one word.
fn hrsrc(type_index: usize, res_index: usize) -> u16 {
    ((type_index + 1) << 10 | res_index) as u16
}

/// FindResource(module, name, type): the resource's handle, or 0.
pub fn find(cpu: &Cpu, module: u16, name: &ne::ResId, kind: &ne::ResId) -> u16 {
    let Some(index) = super::module_index(cpu, module) else {
        return 0;
    };
    let file = &cpu.bus.win32.win16.modules[index].file;
    let Ok(parsed) = ne::Module::parse(file) else {
        return 0;
    };
    let named = name_table(file, &parsed)
        .into_iter()
        .find(|(k, n, _, _)| k.matches(kind) && n.matches(name));
    let (name, kind) = match named {
        Some((_, _, t, id)) => (&ne::ResId::Int(id), &ne::ResId::Int(t)),
        None => (name, kind),
    };
    for (t, rt) in parsed.resources.iter().enumerate() {
        if !rt.type_id.matches(kind) {
            continue;
        }
        if let Some(r) = rt.resources.iter().position(|r| r.id.matches(name)) {
            return hrsrc(t, r);
        }
    }
    0
}

/// A module's name table (RT_NAMETABLE, Windows 3.0's), which gives
/// resources names: for each name, the type and the name (numbers or
/// names) and the numbers they stand for. Each entry is its length, the
/// type and the id (a name's number with bit 15 set), then the type's
/// name and the id's name.
fn name_table(file: &[u8], parsed: &ne::Module) -> Vec<(ne::ResId, ne::ResId, u16, u16)> {
    const RT_NAMETABLE: u16 = 15;
    let Some(table) = parsed
        .resources
        .iter()
        .find(|t| t.type_id == ne::ResId::Int(RT_NAMETABLE))
        .and_then(|t| t.resources.first())
    else {
        return Vec::new();
    };
    let Ok(data) = parsed.resource_data(file, table) else {
        return Vec::new();
    };
    let word = |at: usize| Some(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]));
    let mut entries = Vec::new();
    let mut at = 0;
    while let (Some(len), Some(t), Some(id)) = (word(at), word(at + 2), word(at + 4)) {
        if len < 6 {
            break;
        }
        let end = (at + len as usize).min(data.len());
        let mut strings = data[(at + 6).min(end)..end].split(|&b| b == 0);
        let mut text = || String::from_utf8_lossy(strings.next().unwrap_or_default()).into_owned();
        let (type_name, id_name) = (text(), text());
        let entry = |value: u16, text: String| {
            if value & 0x8000 != 0 {
                ne::ResId::Name(text)
            } else {
                ne::ResId::Int(value)
            }
        };
        entries.push((
            entry(t, type_name),
            entry(id, id_name),
            t & 0x7FFF,
            id & 0x7FFF,
        ));
        at += len as usize;
    }
    entries
}

/// The type of the resource `hrsrc` in a module's resource table.
pub(super) fn type_of(parsed: &ne::Module, hrsrc: u16) -> Option<&ne::ResourceType> {
    let t = (hrsrc >> 10) as usize;
    parsed.resources.get(t.checked_sub(1)?)
}

/// The entry of the resource `hrsrc` in a module's resource table.
fn entry(parsed: &ne::Module, hrsrc: u16) -> Option<&ne::Resource> {
    type_of(parsed, hrsrc)?
        .resources
        .get((hrsrc & 0x3FF) as usize)
}

/// The data of the resource `hrsrc` of the module at `index`.
fn data(cpu: &Cpu, index: usize, hrsrc: u16) -> Option<(Vec<u8>, u16)> {
    let file = &cpu.bus.win32.win16.modules[index].file;
    let parsed = ne::Module::parse(file).ok()?;
    let res = entry(&parsed, hrsrc)?;
    let bytes = parsed.resource_data(file, res).ok()?.to_vec();
    Some((bytes, res.flags))
}

/// Where the data of the resource `hrsrc` of `module` is in the
/// module's file, and its length in bytes, as the module's resource
/// table gives them, whether or not the file holds that much.
fn place(cpu: &Cpu, module: u16, hrsrc: u16) -> Option<(u32, u32)> {
    let index = super::module_index(cpu, module)?;
    let parsed = ne::Module::parse(&cpu.bus.win32.win16.modules[index].file).ok()?;
    entry(&parsed, hrsrc).map(|r| (r.offset, r.length))
}

/// Where the data of the resource `hrsrc` of `module` is in the
/// module's file.
pub fn offset(cpu: &Cpu, module: u16, hrsrc: u16) -> Option<u32> {
    place(cpu, module, hrsrc).map(|(offset, _)| offset)
}

/// SizeofResource: the length the module's resource table gives, in
/// bytes, even where it runs past the end of the file, as it does for
/// the last resource of Mordor's UNWIP.EXE. Windows 98 SE's does so,
/// while its LoadResource fails for such a resource
/// (fixtures/probe-ne-resource-eof).
pub fn size(cpu: &Cpu, module: u16, hrsrc: u16) -> u32 {
    place(cpu, module, hrsrc).map_or(0, |(_, length)| length)
}

/// LoadResource: acquire a reference to the module's block. Read a
/// resource's bytes when the module has no block for it yet.
pub fn load(cpu: &mut Cpu, module: u16, hrsrc: u16) -> u16 {
    let Some(index) = super::module_index(cpu, module) else {
        return 0;
    };
    let owner = cpu.bus.win32.win16.modules[index].handle;
    let cached = cpu.bus.win32.win16.modules[index]
        .loaded
        .iter()
        .find(|&&(r, h)| r == hrsrc && h != 0)
        .and_then(|&(_, h)| global::get(cpu, h))
        .filter(|a| match a.resource.0 {
            Some(Block::Loaded { module, id, .. }) => module == owner && id == hrsrc,
            Some(Block::Legacy { module, id }) => module == owner && id == hrsrc && a.base != 0,
            None => false,
        });
    if let Some(a) = cached {
        let held = matches!(a.resource.0, Some(Block::Loaded { refs, .. }) if refs > 0);
        acquire(&mut cpu.bus.win32.win16, a.handle, owner, hrsrc);
        take(cpu, |c| if held { c.held } else { c.cached });
        return a.handle;
    }
    let Some((bytes, flags)) = data(cpu, index, hrsrc) else {
        return 0;
    };
    // A non-discardable PRELOAD resource is in memory from the module's
    // start, so its first load reads nothing: 0 ms against 1 to 9 ms for
    // the same bitmap without PRELOAD, on WfW 3.11 (`first_P10K`,
    // fixtures/probe-win16-resource-time). Once freed, it is read again
    // as any other. `loaded` keeps (resource, 0) once one is read. Only
    // `Shim::Win31ResourceCosts` charges it so: Windows 98 SE's first
    // load took 0 ms too, which its costs don't model yet (#4737).
    let preloaded = flags & RN_PRELOAD != 0
        && flags & RN_DISCARDABLE == 0
        && super::has_task_shim(cpu, Shim::Win31ResourceCosts)
        && !cpu.bus.win32.win16.modules[index].loaded.iter().any(|&(r, h)| r == hrsrc && h == 0);
    let size = (bytes.len() as u32).max(1);
    let handle = if flags & RN_DISCARDABLE != 0 {
        // Windows 98 SE leaves a fresh discardable resource discarded
        // until LockResource reads it in (Win98 SE in 86Box).
        if size > global::MAX_ALLOC {
            return 0;
        }
        let rounded = (size + 0x1F) & !0x1F;
        match global::create_block(
            cpu,
            global::GMEM_MOVEABLE | global::GMEM_DISCARDABLE,
            0,
            rounded,
            owner,
            false,
            false,
        ) {
            Some(handle) => {
                take(cpu, |c| c.cached);
                handle
            }
            None => return 0,
        }
    } else {
        let handle = global::alloc(cpu, global::GMEM_MOVEABLE, size, owner, false);
        let Some(a) = global::get(cpu, handle) else {
            return 0;
        };
        if !super::poke(cpu, a.base, &bytes) {
            global::free(cpu, handle);
            return 0;
        }
        take(cpu, |c| {
            if preloaded {
                c.cached
            } else {
                c.read(bytes.len(), true)
            }
        });
        handle
    };
    acquire(&mut cpu.bus.win32.win16, handle, owner, hrsrc);
    let module = &mut cpu.bus.win32.win16.modules[index];
    module.loaded.retain(|&(r, h)| r != hrsrc || h == 0);
    module.loaded.push((hrsrc, handle));
    if preloaded {
        module.loaded.push((hrsrc, 0));
    }
    handle
}

fn acquire(state: &mut State, handle: u16, module: u16, id: u16) {
    let a = global::arena_mut(state, handle).expect("resource block");
    match &mut a.resource.0 {
        Some(Block::Loaded { refs, .. }) => *refs = refs.saturating_add(1),
        Some(Block::Legacy { .. }) => {}
        slot @ None => *slot = Some(Block::Loaded { module, id, refs: 1 }),
    }
}

/// Restore a discarded resource's bytes from its module without
/// changing its lock count. Returns whether the block is present.
pub(super) fn materialize(cpu: &mut Cpu, handle: u16) -> bool {
    let Some(a) = global::get(cpu, handle) else {
        return false;
    };
    if a.base != 0 {
        return true;
    }
    let Some(Block::Loaded { module, id, .. }) = a.resource.0 else {
        return false;
    };
    let Some(index) = super::module_index(cpu, module) else {
        return false;
    };
    let Some((bytes, _)) = data(cpu, index, id) else {
        return false;
    };
    let size = (bytes.len() as u32).max(1);
    let restored = global::restore_resource(cpu, &a, size);
    let Some(a) = global::get(cpu, restored) else {
        return false;
    };
    if !super::poke(cpu, a.base, &bytes) {
        global::realloc(cpu, restored, 0, global::GMEM_MOVEABLE);
        return false;
    }
    take(cpu, |c| c.read(bytes.len(), false));
    true
}

/// LockResource restores the contents of a discarded resource from its
/// module. GlobalLock alone cannot bring the bytes back.
pub fn lock(cpu: &mut Cpu, handle: u16) -> u16 {
    if !materialize(cpu, handle) {
        return 0;
    }
    take(cpu, |c| c.lock);
    lock_global(cpu, handle)
}

pub(super) fn lock_global(cpu: &mut Cpu, handle: u16) -> u16 {
    if let Some(a) = global::get(cpu, handle)
        && a.base != 0
        && a.flags & global::GA_DISCARDABLE == 0
    {
        return global::handle_to_sel(a.handle);
    }
    global::lock(cpu, handle)
}

/// FreeResource returns the block's handle while another LoadResource
/// reference remains. The final release frees a non-discardable block
/// and leaves a discardable one in the cache. Win98 SE also frees an
/// ordinary global block passed here (fixtures/probe-win16-resource-lifetime).
pub fn free(cpu: &mut Cpu, handle: u16) -> u16 {
    let state = &mut cpu.bus.win32.win16;
    let Some(a) = global::arena_mut(state, handle) else {
        return 0;
    };
    if handle != a.handle && handle != global::handle_to_sel(a.handle) {
        return 0;
    }
    match &mut a.resource.0 {
        Some(Block::Legacy { module, .. }) => {
            let (module, block) = (*module, a.handle);
            rebind(state, module, block, None);
            return 0;
        }
        Some(Block::Loaded { refs, .. }) => {
            *refs = refs.saturating_sub(1);
            if *refs != 0 {
                return a.handle;
            }
            if a.flags & global::GA_DISCARDABLE != 0 {
                return 0;
            }
        }
        None => {}
    }
    global::free(cpu, handle);
    0
}

/// Update the cache when the heap frees a block or changes its handle.
pub(super) fn rebind(state: &mut State, owner: u16, old: u16, new: Option<u16>) {
    let Some(module) = state.modules.iter_mut().find(|m| m.handle == owner) else {
        return;
    };
    if let Some(new) = new {
        if let Some((_, block)) = module.loaded.iter_mut().find(|(_, block)| *block == old) {
            *block = new;
        }
    } else {
        module.loaded.retain(|&(_, block)| block != old);
    }
}

/// Old states did not count references. Preserve their shared blocks
/// until a release. Stop handing out that block then, but keep its
/// memory for any old callers whose references were never recorded.
pub(crate) fn restore_legacy(state: &mut State) {
    for module in &mut state.modules {
        module.loaded.retain(|&(id, block)| {
            let selector = global::handle_to_sel(block);
            if let Some(a) = state.arena.get_mut(&super::ldt::index(selector))
                && a.handle == block
                && a.owner == module.handle
                && a.resource.is_none()
                && a.flags & (global::GA_MOVEABLE | global::GA_DISCARDABLE)
                    == (global::GA_MOVEABLE | global::GA_DISCARDABLE)
            {
                a.resource.0 = Some(Block::Legacy { module: module.handle, id });
                return true;
            }
            false
        });
    }
}

/// A menu template whose items start after other bytes, as its header
/// says, gives the menu of the one without them. The 32-bit form kept the
/// offset without the bytes, so USER32 looked for its items past the first
/// one's start.
#[test]
fn a_menu_template_s_items_start_where_its_header_says() {
    const ITEMS: &[u8] = b"\0\0\x65\0New\0\x80\0\x66\0Exit\0";
    let template = |header: &[u8]| menu32(CodePage::WESTERN, &[header, ITEMS].concat());
    let plain = template(b"\0\0\0\0");
    assert_eq!(plain[..8], [0, 0, 0, 0, 0, 0, 0x65, 0]);
    assert_eq!(template(b"\0\0\x03\0\xFF\xFF\xFF"), plain);
}
