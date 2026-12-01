//! Address-space dumps and entry captures (`capture.rs`), read back as a
//! tool reads the files: the dump's pages are the debugger's reads, and
//! the base with the records up to a capture is the machine at that
//! entry.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::super::capture::{
    self, PAGE_DEVICE, PAGE_PRESENT, PAGE_USER, PAGE_WRITABLE, REGISTERS_SIZE, Ranges,
};
use super::super::{CapturePlan, pm};
use super::*;
use crate::cpu::{CR0_PE, CR0_PG, Seg};

/// A linear address space as the files give it: each page's flags and
/// bytes, by page number.
type Image = BTreeMap<u32, (u32, Vec<u8>)>;

fn folder(name: &str) -> PathBuf {
    let dir = crate::test_dir::path("capture").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The dump `dir/name.json` and `.bin`: its index and its pages.
fn load_dump(dir: &Path, name: &str) -> (Value, Image) {
    let index: Value =
        serde_json::from_slice(&std::fs::read(dir.join(format!("{name}.json"))).unwrap()).unwrap();
    let blob = std::fs::read(dir.join(index["blob"].as_str().unwrap())).unwrap();
    let mut image = Image::new();
    for range in index["ranges"].as_array().unwrap() {
        let field = |k: &str| range[k].as_u64().unwrap() as usize;
        let (lin, len, offset) = (field("lin"), field("len"), field("offset"));
        for page in 0..len / 0x1000 {
            let bytes = blob[offset + page * 0x1000..][..0x1000].to_vec();
            image.insert((lin / 0x1000 + page) as u32, (field("flags") as u32, bytes));
        }
    }
    (index, image)
}

/// A record of `captures.bin`.
#[derive(Debug)]
struct Record {
    index: u32,
    entry: u32,
    hit: u32,
    icount: u64,
    registers: Vec<u8>,
    stack: Vec<u8>,
    maps: Vec<(u32, u32, u32)>,
    runs: Vec<(u32, Vec<u8>)>,
}

fn records(dir: &Path) -> Vec<Record> {
    let data = std::fs::read(dir.join("captures.bin")).unwrap();
    assert_eq!(&data[..8], b"RDCAPT01");
    let u32_at = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    assert_eq!((u32_at(8), u32_at(12)), (1, REGISTERS_SIZE as u32));
    let mut at = 16;
    let mut list = Vec::new();
    while at < data.len() {
        let end = at + 4 + u32_at(at) as usize;
        let mut p = at + 4;
        let mut take = |n: usize| {
            p += n;
            &data[p - n..p]
        };
        let word = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
        let (index, entry, hit) = (word(take(4)), word(take(4)), word(take(4)));
        let icount = u64::from_le_bytes(take(8).try_into().unwrap());
        take(8);
        let registers = take(REGISTERS_SIZE).to_vec();
        let n = word(take(4)) as usize;
        let stack = take(n).to_vec();
        let maps = (0..word(take(4)))
            .map(|_| (word(take(4)), word(take(4)), word(take(4))))
            .collect();
        let runs = (0..word(take(4)))
            .map(|_| {
                let lin = word(take(4));
                let len = word(take(4)) as usize;
                (lin, take(len).to_vec())
            })
            .collect();
        assert_eq!(p, end, "record {index} ends where its size says");
        list.push(Record {
            index,
            entry,
            hit,
            icount,
            registers,
            stack,
            maps,
            runs,
        });
        at = end;
    }
    list
}

/// Apply a record's changes to `image`.
fn apply(image: &mut Image, record: &Record) {
    for &(lin, _, flags) in &record.maps {
        if flags == 0 {
            image.remove(&(lin >> 12));
        } else {
            image.insert(lin >> 12, (flags, vec![0; 0x1000]));
        }
    }
    for (lin, bytes) in &record.runs {
        let page = image.get_mut(&(lin >> 12)).expect("a run on a mapped page");
        let at = (*lin & 0xFFF) as usize;
        page.1[at..at + bytes.len()].copy_from_slice(bytes);
    }
}

/// The address space as the debugger reads it now: each mapped page that
/// `pages` lists.
fn as_read(cpu: &Cpu, pages: impl Iterator<Item = u32>) -> Image {
    pages
        .filter_map(|page| {
            let bytes: Option<Vec<u8>> = (0..0x1000)
                .map(|i| pm::peek(cpu, (page << 12) + i))
                .collect();
            Some((page, (0, bytes?)))
        })
        .collect()
}

/// Whether two images hold the same pages with the same bytes.
fn same_bytes(a: &Image, b: &Image) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((pa, (_, ba)), (pb, (_, bb)))| pa == pb && ba == bb)
}

fn plan(dir: &Path, entries: &[&str], max_per_entry: u32) -> Cmd {
    Cmd::CaptureArm(CapturePlan {
        dir: dir.display().to_string(),
        entries: entries.iter().map(|e| (e.to_string(), None)).collect(),
        cr3: None,
        max_per_entry,
        max_total: 1000,
        stack_bytes: 16,
        ranges: Vec::new(),
    })
}

// ----- paging ------------------------------------------------------------

const DIRECTORY: usize = 0x1_0000;
const TABLE: usize = 0x1_1000;
const CODE: u32 = 0x40_0000;
const FIRST: usize = 0x2_0000;
const SECOND: usize = 0x3_0000;

/// A CPU with paging on and two pages mapped at 400000h: the first
/// writable and the user's, the second read-only, at physical pages that
/// aren't next to each other. The directory's last entry maps the
/// directory itself, at FFC00000h, as Windows 9x maps its tables.
fn paged() -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus
        .write_32(DIRECTORY + (CODE as usize >> 22) * 4, TABLE as u32 | 7);
    cpu.bus.write_32(DIRECTORY + 1023 * 4, DIRECTORY as u32 | 3);
    cpu.bus.write_32(TABLE, FIRST as u32 | 7);
    cpu.bus.write_32(TABLE + 4, SECOND as u32 | 1);
    for i in 0..0x1000 {
        cpu.bus.write_8(FIRST + i, i as u8);
        cpu.bus.write_8(SECOND + i, !(i as u8));
    }
    cpu.cr3 = DIRECTORY as u32;
    cpu.cr0 |= CR0_PE | CR0_PG;
    let cs = cpu.seg_cache(Seg::CS).base;
    cpu.set_eip(CODE.wrapping_sub(cs));
    cpu
}

#[test]
fn a_dump_holds_every_mapped_page_as_the_debugger_reads_it() {
    let cpu = paged();
    let dir = folder("dump");
    let written = capture::dump(&cpu, &dir, "dump", &Ranges::default()).unwrap();
    let (index, image) = load_dump(&dir, "dump");
    // The two code pages, the directory at FFC00000h and the table at
    // FFC01000h (the directory maps itself as the table of its last
    // 4 MB, and so the tables).
    let pages: Vec<u32> = image.keys().copied().collect();
    let directory_view = 0xFFC00 + (CODE >> 22);
    assert_eq!(pages, [0x400, 0x401, directory_view, 0xFFFFF]);
    assert_eq!(written["pages"], 4);
    assert!(same_bytes(&image, &as_read(&cpu, pages.iter().copied())));
    assert_eq!(image[&0x400].0, PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER);
    assert_eq!(image[&0x401].0, PAGE_PRESENT, "read-only and the system's");
    let ranges = index["ranges"].as_array().unwrap();
    assert_eq!(ranges[0]["phys"], FIRST, "{}", index);
    assert_eq!(
        (ranges[0]["len"].as_u64(), ranges[1]["phys"].as_u64()),
        (Some(0x1000), Some(SECOND as u64))
    );
    assert_eq!(index["registers"]["cr3"], DIRECTORY);
    assert_eq!(
        index["registers"]["eip"],
        CODE - cpu.seg_cache(Seg::CS).base
    );

    // A range keeps the pages it overlaps.
    let ranges = Ranges::parse(&["401800-401FFF".into()]).unwrap();
    capture::dump(&cpu, &dir, "part", &ranges).unwrap();
    assert_eq!(
        load_dump(&dir, "part")
            .1
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [0x401]
    );
}

#[test]
fn a_dump_with_paging_off_is_flat_memory() {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.write_8(0x12345, 0x5A);
    let dir = folder("flat");
    capture::dump(
        &cpu,
        &dir,
        "flat",
        &Ranges::parse(&["0-1FFFF".into(), "B8000".into()]).unwrap(),
    )
    .unwrap();
    let (index, image) = load_dump(&dir, "flat");
    assert_eq!(index["paging"], false);
    assert_eq!(image.len(), 33);
    assert_eq!(image[&0x12].1[0x345], 0x5A);
    assert_eq!(
        image[&0xB8].0 & PAGE_DEVICE,
        PAGE_DEVICE,
        "text memory isn't RAM"
    );
    assert!(same_bytes(&image, &as_read(&cpu, image.keys().copied())));
    // On Windows "C:x" is relative to drive C's current folder, which
    // `Path::join` would put in place of `dir`.
    let drive: &[&str] = if cfg!(windows) { &["C:x"] } else { &[] };
    for &name in ["..", "a/b", "", "."].iter().chain(drive) {
        let refused = capture::dump(&cpu, &dir, name, &Ranges::default());
        assert!(refused.is_err(), "name '{name}'");
    }
}

#[test]
fn records_follow_pages_mapped_unmapped_and_written() {
    let mut cpu = paged();
    let mut hub = DebugHub::for_tests(&cpu);
    let dir = folder("paged");
    reply(&mut cpu, &mut hub, plan(&dir, &["lin:400000"], 10)).unwrap();
    let (_, mut image) = load_dump(&dir, "base");
    let mut expected = Vec::new();
    let hit = |cpu: &Cpu, hub: &mut DebugHub, expected: &mut Vec<Image>| {
        let phys = cpu.peek_translate(CODE).unwrap() as usize;
        assert!(hub.begin_batch(cpu), "an armed capture needs the hook");
        assert!(!crate::exec::ExecHook::before_exec(
            hub,
            cpu,
            phys,
            cpu.bus.ram()
        ));
        expected.push(as_read(cpu, (0x400..0x410).chain(0xFFC00..0x100000)));
    };
    hit(&cpu, &mut hub, &mut expected);
    // A write, a third page mapped, the second unmapped.
    cpu.bus.write_8(FIRST + 0x123, 0xEE);
    cpu.bus.write_32(TABLE + 8, 0x5_0000 | 7);
    cpu.bus.write_8(0x5_0010, 0x77);
    cpu.bus.write_32(TABLE + 4, 0);
    hit(&cpu, &mut hub, &mut expected);
    // Only the accessed and dirty bits change: nothing is mapped anew.
    cpu.bus.write_32(TABLE, FIRST as u32 | 0x67);
    hit(&cpu, &mut hub, &mut expected);
    // Paging off: the address space is flat memory.
    cpu.cr0 &= !CR0_PG;
    let cs = cpu.seg_cache(Seg::CS).base;
    cpu.set_eip(CODE.wrapping_sub(cs));
    hit(&cpu, &mut hub, &mut expected);
    let status = reply(&mut cpu, &mut hub, Cmd::CaptureDisarm).unwrap();
    assert_eq!(
        (status["captures"].as_u64(), status["stopped"].as_str()),
        (Some(4), Some("disarmed"))
    );

    let list = records(&dir);
    assert_eq!(list.len(), 4);
    assert!(
        list[0].maps.is_empty() && list[0].runs.is_empty(),
        "nothing changed since the base"
    );
    assert_eq!(
        list[1].maps,
        [
            (0x401000, 0, 0),
            (0x402000, 0x5_0000, PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER)
        ]
    );
    let runs: Vec<u32> = list[1].runs.iter().map(|r| r.0).collect();
    // The written block of the first page, the new page, and the table's
    // blocks as the directory's last entry maps them.
    assert_eq!(runs, [0x400100, 0x402000, 0xFFC01000]);
    assert!(list[2].maps.is_empty(), "{:?}", list[2].maps);
    for (i, record) in list.iter().enumerate() {
        assert_eq!(
            (record.index, record.entry, record.hit),
            (i as u32, CODE, i as u32)
        );
        apply(&mut image, record);
        if i < 3 {
            let kept: Image = image
                .iter()
                .filter(|(p, _)| **p < 0x410 || **p >= 0xFFC00)
                .map(|(p, v)| (*p, v.clone()))
                .collect();
            assert!(same_bytes(&kept, &expected[i]), "capture {i}");
        }
    }
    let flat = &list[3];
    assert!(flat.maps.len() > 256, "flat memory mapped anew");
    let a20 = cpu.bus.a20_mask();
    assert!(
        flat.maps.iter().all(|m| m.2 == 0 || m.0 & a20 == m.1),
        "linear is physical"
    );
    assert_eq!(image[&0x50].1[0x10], 0x77);
    assert_eq!(
        &flat.registers[152..156],
        &cpu.cr0.to_le_bytes(),
        "CR0 in the registers"
    );
}

#[test]
fn closing_the_a20_gate_maps_the_high_memory_area_anew() {
    let (mut cpu, mut hub) = real_mode();
    cpu.bus.set_a20(true);
    cpu.bus.write_8(0x10, 0xCD);
    cpu.bus.write_8(0x10_0010, 0xAB);
    cpu.set_eip(ENTRY - 0x1_0000);
    let dir = folder("a20");
    let arm = Cmd::CaptureArm(CapturePlan {
        ranges: vec!["100000-100FFF".into()],
        ..match plan(&dir, &["lin:1000D"], 10) {
            Cmd::CaptureArm(p) => p,
            _ => unreachable!(),
        }
    });
    reply(&mut cpu, &mut hub, arm).unwrap();
    let (_, mut image) = load_dump(&dir, "base");
    assert_eq!(image[&0x100].1[0x10], 0xAB);
    let hit = |cpu: &Cpu, hub: &mut DebugHub| {
        assert!(hub.begin_batch(cpu));
        let ram = cpu.bus.ram();
        assert!(!crate::exec::ExecHook::before_exec(
            hub,
            cpu,
            ENTRY as usize,
            ram
        ));
    };
    hit(&cpu, &mut hub);
    // Linear 100000h wraps to the first page now.
    cpu.bus.set_a20(false);
    hit(&cpu, &mut hub);
    reply(&mut cpu, &mut hub, Cmd::CaptureDisarm).unwrap();

    let list = records(&dir);
    assert_eq!(list.len(), 2);
    let flags = PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER;
    assert_eq!(list[1].maps, [(0x10_0000, 0, flags)]);
    for record in &list {
        apply(&mut image, record);
    }
    assert_eq!(image[&0x100].1[0x10], 0xCD);
    assert!(same_bytes(&image, &as_read(&cpu, 0x100..0x101)));
}

// ----- a real-mode program -----------------------------------------------

/// At 1000:0000: CX counts 50 down to 1, and each turn calls the function
/// at 1000:000D, which stores CX at 2000h + 2 * CX and counts its calls
/// at 3000h, with the stack at 2000:FFFE.
const PROGRAM: [u8; 26] = [
    0xFA, // cli
    0xB9, 0x32, 0x00, // mov cx, 50
    0x51, // push cx
    0xE8, 0x05, 0x00, // call 000D
    0x59, // pop cx
    0xE2, 0xF9, // loop 0004
    0xEB, 0xFE, // jmp $
    0x89, 0xCB, // mov bx, cx
    0xD1, 0xE3, // shl bx, 1
    0x89, 0x8F, 0x00, 0x20, // mov [bx+2000h], cx
    0xFF, 0x06, 0x00, 0x30, // inc word [3000h]
    0xC3, // ret
];
const ENTRY: u32 = 0x1_000D;

fn real_mode() -> (Box<Cpu>, DebugHub) {
    // Outside deterministic mode a new machine reads the host's clock:
    // the BIOS takes its tick count from it, and DOS stamps the devices'
    // entries in the file table with it, in 2-second steps. With this
    // thread's clock fixed, every machine a test builds starts with the
    // same memory, however far apart in host time the two are built.
    rust_dos::hosttime::fix(Some(rust_dos::deterministic::default_start()));
    let mut cpu = Cpu::new(PathBuf::from("."));
    for (i, &b) in PROGRAM.iter().enumerate() {
        cpu.bus.write_8(0x1_0000 + i, b);
    }
    // At 2000:0000, where the 16-bit stack wraps to past 2000:FFFF.
    cpu.bus.write_8(0x2_0000, 0x5A);
    cpu.load_seg_real(Seg::CS, 0x1000);
    cpu.load_seg_real(Seg::DS, 0x1000);
    cpu.load_seg_real(Seg::SS, 0x2000);
    cpu.set_eip(0);
    cpu.set_esp(0xFFFE);
    let hub = DebugHub::for_tests(&cpu);
    (cpu, hub)
}

/// Run `frames` batches of `size` instructions, or until the machine stops.
fn batches(cpu: &mut Cpu, hub: &mut DebugHub, frames: usize, size: u64) {
    for _ in 0..frames {
        hub.poll(cpu);
        if hub.paused {
            return;
        }
        let hot = hub.begin_batch(cpu);
        cpu.bus.start_batch(cpu.bus.clock.icount + size);
        exec::run_batch(cpu, hub, hot);
        hub.end_batch(cpu);
    }
}

#[test]
fn the_base_and_the_records_are_the_machine_at_each_entry() {
    let (mut cpu, mut hub) = real_mode();
    let dir = folder("real");
    let ranges = vec!["0-3FFFF".to_string()];
    let arm = Cmd::CaptureArm(CapturePlan {
        ranges,
        ..match plan(&dir, &["1000:000D"], 5) {
            Cmd::CaptureArm(p) => p,
            _ => unreachable!(),
        }
    });
    reply(&mut cpu, &mut hub, arm).unwrap();
    // A breakpoint at the entry stops the machine before the capture is
    // made there, as the machine is then.
    reply(
        &mut cpu,
        &mut hub,
        Cmd::AddBreakpoint {
            addr: "1000:000D".into(),
            once: false,
        },
    )
    .unwrap();
    let mut truth = Vec::new();
    while truth.len() < 5 {
        batches(&mut cpu, &mut hub, 10, 1000);
        assert!(hub.paused, "stopped at the entry");
        let mut registers = Vec::new();
        capture::write_registers(&cpu, &mut registers);
        truth.push((cpu.executed, registers, as_read(&cpu, 0..0x40)));
        reply(
            &mut cpu,
            &mut hub,
            Cmd::Resume {
                until: None,
                until_ms: None,
            },
        )
        .unwrap();
    }
    reply(&mut cpu, &mut hub, Cmd::RemoveBreakpoint(None)).unwrap();
    batches(&mut cpu, &mut hub, 3, 1000);
    // The limit ended it, and the next frame wrote its files.
    let status = reply(&mut cpu, &mut hub, Cmd::CaptureStatus).unwrap();
    assert_eq!(
        (
            status["armed"].as_bool(),
            status["last"]["stopped"].as_str()
        ),
        (Some(false), Some("max_per_entry")),
        "{}",
        status
    );
    let summary: Value =
        serde_json::from_slice(&std::fs::read(dir.join("capture.json")).unwrap()).unwrap();
    assert_eq!(summary["entries"][0]["hits"], 5);

    let (_, mut image) = load_dump(&dir, "base");
    let list = records(&dir);
    assert_eq!(list.len(), 5);
    for (record, (icount, registers, memory)) in list.iter().zip(&truth) {
        apply(&mut image, record);
        assert_eq!(
            (record.entry, record.icount, &record.registers),
            (ENTRY, *icount, registers)
        );
        assert!(same_bytes(&image, memory), "capture {}", record.index);
        // The return address on top of the stack, then the pushed CX.
        assert_eq!(record.stack[..4], [0x08, 0x00, 50 - record.index as u8, 0]);
        // SP is FFFAh: the seventh byte is at 2000:0000.
        assert_eq!(record.stack[6], 0x5A, "the stack wraps at 64 KB");
        // Only what the function and the call wrote, after the first.
        if record.index > 0 {
            let runs: Vec<u32> = record.runs.iter().map(|r| r.0).collect();
            assert_eq!(
                runs,
                [
                    0x12000 + 0x40 * ((51 - record.index) / 32),
                    0x13000,
                    0x2FFC0
                ],
                "{}",
                record.index
            );
        }
    }
}

#[test]
fn two_runs_in_other_frames_write_the_same_files() {
    let run = |name: &str, size: u64| {
        let (mut cpu, mut hub) = real_mode();
        let dir = folder(name);
        reply(
            &mut cpu,
            &mut hub,
            plan(&dir, &["1000:000D", "1000:0004"], 1000),
        )
        .unwrap();
        batches(&mut cpu, &mut hub, 20_000 / size as usize, size);
        reply(&mut cpu, &mut hub, Cmd::CaptureDisarm).unwrap();
        ["base.json", "base.bin", "captures.bin", "capture.json"]
            .map(|f| std::fs::read(dir.join(f)).unwrap())
    };
    let (a, b) = (run("frames-a", 997), run("frames-b", 50));
    assert_eq!(
        records(&folder_path("frames-a")).len(),
        100,
        "every call and every turn"
    );
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        let at = x.iter().zip(y).position(|(p, q)| p != q);
        assert!(
            x == y,
            "file {i}: {} and {} bytes, first difference at {at:?}",
            x.len(),
            y.len()
        );
    }
}

fn folder_path(name: &str) -> PathBuf {
    crate::test_dir::path("capture").join(name)
}

#[test]
fn a_capture_refuses_a_second_one_and_bad_plans() {
    let (mut cpu, mut hub) = real_mode();
    let dir = folder("refused");
    let err = reply(&mut cpu, &mut hub, plan(&dir, &[], 1)).unwrap_err();
    assert_eq!(err.0, 400);
    let err = reply(&mut cpu, &mut hub, plan(&dir, &["1000D", "1000:000D"], 1)).unwrap_err();
    assert!(err.1.contains("twice"), "{}", err.1);
    reply(&mut cpu, &mut hub, plan(&dir, &["1000D"], 1)).unwrap();
    assert_eq!(
        reply(&mut cpu, &mut hub, plan(&dir, &["1000D"], 1))
            .unwrap_err()
            .0,
        409
    );
    reply(&mut cpu, &mut hub, Cmd::CaptureDisarm).unwrap();
    assert_eq!(
        reply(&mut cpu, &mut hub, Cmd::CaptureDisarm).unwrap_err().0,
        404
    );
    assert!(!hub.begin_batch(&cpu), "nothing is left to need the hook");
}

#[test]
fn deterministic_mode_arms_and_disarms_only_while_paused() {
    let (mut cpu, mut hub) = real_mode();
    hub.deterministic = Some(rust_dos::deterministic::default_start());
    let dir = folder("deterministic");
    let err = reply(&mut cpu, &mut hub, plan(&dir, &["1000D"], 1)).unwrap_err();
    assert_eq!(err.0, 409);
    hub.pause_at_start(&cpu);
    reply(&mut cpu, &mut hub, plan(&dir, &["1000D"], 1)).unwrap();
}
