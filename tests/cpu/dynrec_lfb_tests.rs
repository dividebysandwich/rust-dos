//! Translated code's own loads and stores into the VESA linear frame
//! buffer (`dynrec::helpers::card_state`, `Bus::lfb_direct`), on a
//! ToadForce whose host renderer has a surface ahead of card memory: the
//! interpreter and the recompiler side by side must leave the same card
//! memory, the same counts for `cycles=auto`, and hand the host the same
//! written pixels with the same stamps of its pages.

use crate::dyndiff::{State, batch, lockstep_with};
use crate::pmrig::*;
use chrono::NaiveDate;
use iced_x86::code_asm::*;
use rust_dos::cpu::CoreMode;
use rust_dos::dynrec::AVAILABLE;
use rust_dos::toadforce::command::encode;
use rust_dos::toadforce::format::{Format, Rect, Surface};
use rust_dos::toadforce::gpu::{Batch, Clear, Decline, Host, Pages};
use rust_dos::toadforce::level1::{self, CLEAR_COLOUR, Target};
use rust_dos::toadforce::pci::{INITIAL_MEMORY, INITIAL_REGISTERS};
use rust_dos::toadforce::raster::pipeline::DrawState;
use rust_dos::toadforce::regs;
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::bios;
use std::cell::RefCell;
use std::rc::Rc;

const MEMORY: u32 = INITIAL_MEMORY;

/// What the host was handed, in order.
type Log = Rc<RefCell<Vec<String>>>;

/// A host that takes every clear (so the surface cleared is ahead after
/// it), and logs the pixels the card hands it with the stamp of their
/// pages: a write the card or the code left out of `Written` or out of
/// `Pages` shows as a difference between two runs.
struct Recorder(Log);

impl Recorder {
    fn log(&self, line: String) {
        self.0.borrow_mut().push(line);
    }
}

fn range(s: &Surface) -> (u32, u32) {
    (s.offset, s.offset + s.pitch * s.height)
}

impl Host for Recorder {
    fn screen(&mut self, _size: Option<(u32, u32)>) {}

    fn name(&self) -> &str {
        "recorder"
    }

    fn declines(&self, _: &DrawState) -> Option<Decline> {
        None
    }

    fn draw(&mut self, _: &Batch, _: &[u8], _: &Pages) -> Vec<Surface> {
        Vec::new()
    }

    fn clear(&mut self, clear: &Clear, _: &[u8], pages: &Pages) -> Option<Surface> {
        let s = clear.surface;
        self.log(format!(
            "clear {s:?} {:?} {:#x} {:?}",
            clear.rects,
            clear.value,
            pages.stamp(range(&s))
        ));
        Some(s)
    }

    fn fill(&mut self, _: &Surface, _: &Rect, _: u32, _: &[u8], _: &Pages) -> Option<Surface> {
        None
    }

    fn blt(
        &mut self,
        _: &Surface,
        _: &Rect,
        _: &Surface,
        _: &Rect,
        _: Option<u32>,
        _: &[u8],
        _: &Pages,
    ) -> Option<Surface> {
        None
    }

    fn write(&mut self, surface: &Surface, rects: &[Rect], memory: &[u8]) -> bool {
        let (start, end) = range(surface);
        let sum: u64 = memory[start as usize..end as usize]
            .iter()
            .map(|&b| b as u64)
            .sum();
        self.log(format!("write {surface:?} {rects:?} sum {sum}"));
        true
    }

    fn read_back(&mut self, surface: &Surface, memory: &mut [u8], _: Option<&Pages>) -> bool {
        self.log(format!("read back {surface:?}"));
        let (start, end) = range(surface);
        memory[start as usize..end as usize].fill(0x5A);
        true
    }

    fn read_back_rows(
        &mut self,
        surface: &Surface,
        rows: (u32, u32),
        memory: &mut [u8],
        _: bool,
    ) -> bool {
        self.log(format!("read back rows {rows:?} of {surface:?}"));
        let at = |row: u32| (surface.offset + row * surface.pitch) as usize;
        memory[at(rows.0)..at(rows.1)].fill(0x5A);
        true
    }

    fn submit(&mut self) {}

    fn forget(&mut self) {
        self.log("forget".to_string());
    }
}

/// Two surfaces of 256 by 64 16-bit pixels from 1 MB on, out of the
/// picture, which the host has ahead after a clear. The program writes
/// whole pixels of the first, which the host then gets as rectangles,
/// and parts of pixels of the second, which the card reads back first.
const AHEAD: Surface = Surface {
    offset: 0x10_0000,
    pitch: 512,
    width: 256,
    height: 64,
    format: Format::R5G6B5,
};

const MIXED: Surface = Surface {
    offset: 0x10_8000,
    ..AHEAD
};

/// Where the program writes out of every surface and of the picture
/// shown.
const OUT_OFFSET: u32 = 0x20_0000;

const WHOLE: Rect = Rect {
    left: 0,
    top: 0,
    width: 256,
    height: 64,
};

/// A rig on `core` with a ToadForce showing 640x480 at 16 bits from the
/// start of its memory, its host the recorder, and `AHEAD`, `MIXED` and
/// `extra`, in that order, ahead on it. Every rig sees the same fixed time:
/// the BIOS's tick count has the time of day, so rigs made a moment apart
/// could differ.
fn rig(core: CoreMode, code: &[u8], extra: &[Surface]) -> (Rig, Log) {
    let noon = NaiveDate::from_ymd_opt(1995, 4, 11)
        .unwrap()
        .and_hms_opt(12, 0, 0);
    rust_dos::hosttime::fix(noon);
    let mut rig = Rig::new();
    rig.cpu.core = core;
    // MMX and SSE, as a Pentium III with the OS's SSE support on.
    rig.cpu.model = rust_dos::cpu::CpuModel::PentiumIII;
    rig.cpu.cr4 |= 0x200;
    bios::install(
        &mut rig.cpu.bus,
        VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        },
    );
    let bus = &mut rig.cpu.bus;
    for (register, value) in [
        (regs::MODE_WIDTH, 640),
        (regs::MODE_HEIGHT, 480),
        (regs::MODE_FORMAT, Format::R5G6B5.code()),
        (regs::MODE_PITCH, 1280),
        (regs::MODE_REFRESH, 60),
        (regs::MODE_ENABLE, 1),
        // The commands of level 1, CLEAR among them.
        (regs::LEVEL, 1),
    ] {
        bus.write_32(INITIAL_REGISTERS as usize + register as usize, value);
    }
    assert_eq!(rust_dos::autospeed::picture(bus), Some((0, 640 * 480 * 2)));
    // The picture `cycles=auto` counts is the one shown before a flip
    // (the next retrace makes it the one shown): part of the memory the
    // program writes out of every surface, from the middle of a page.
    let counted = (OUT_OFFSET as u64 + 0x800, OUT_OFFSET as u64 + 0x9000);
    bus.activity.set_picture(Some(counted));
    let log = Log::default();
    bus.toadforce_set_host(Some(Box::new(Recorder(log.clone()))));
    let mut words = Vec::new();
    for &colour in [AHEAD, MIXED].iter().chain(extra) {
        let target = Target {
            colour,
            depth: None,
        };
        level1::encode::render_target(&mut words, Some(&target));
        level1::encode::clear(&mut words, CLEAR_COLOUR, 0x1234, 0.0, 0, &[WHOLE]);
    }
    bus.toadforce_submit(&words);
    bus.toadforce_flush();
    assert!(bus.toadforce_ahead());
    rig.load(CODE, code);
    rig.enter_pm();
    (rig, log)
}

/// A program's own drawing in the frame buffer: whole pixels into
/// `AHEAD`, bytes, words and dwords at every alignment into `MIXED`
/// (some of them across a word of its bits, and past its end), into
/// memory out of the picture and out of any surface (some across
/// pages), after a pause longer than a burst's gap, and into the
/// picture; then reads of `MIXED` and the rest into EBX.
fn program() -> Vec<u8> {
    const OUT: u32 = MEMORY + OUT_OFFSET;
    let ahead = MEMORY + AHEAD.offset;
    let mixed = MEMORY + MIXED.offset;
    asm32(CODE, |a| {
        let mut bytes = a.create_label();
        let mut pixels = a.create_label();
        let mut words = a.create_label();
        let mut dwords = a.create_label();
        let mut runs = a.create_label();
        let mut pause = a.create_label();
        let mut shown = a.create_label();
        let mut sums = a.create_label();
        // Bytes into `AHEAD`'s rows 2 to 9.
        a.mov(edi, ahead + 2 * 512)?;
        a.mov(ecx, 0x1000u32)?;
        a.set_label(&mut bytes)?;
        a.mov(byte_ptr(edi), cl)?;
        a.inc(edi)?;
        a.dec(ecx)?;
        a.jnz(bytes)?;
        // Its pixels in rows 20 to 27.
        a.mov(edi, ahead + 20 * 512)?;
        a.mov(ecx, 0x800u32)?;
        a.set_label(&mut pixels)?;
        a.mov(word_ptr(edi), cx)?;
        a.add(edi, 2)?;
        a.dec(ecx)?;
        a.jnz(pixels)?;
        // Words three bytes apart into `MIXED`'s rows 20 on, and the
        // bytes after each.
        a.mov(edi, mixed + 20 * 512 + 1)?;
        a.mov(ecx, 0x800u32)?;
        a.set_label(&mut words)?;
        a.mov(word_ptr(edi), cx)?;
        a.xor(byte_ptr(edi + 2), 0x5A)?;
        a.add(edi, 3)?;
        a.dec(ecx)?;
        a.jnz(words)?;
        // Dwords five bytes apart out of every surface, the last ones
        // across a page, and the same into `MIXED`'s last rows and past
        // its end.
        a.mov(edi, OUT + 0x0FF0)?;
        a.mov(esi, mixed + 60 * 512)?;
        a.mov(ecx, 0x400u32)?;
        a.set_label(&mut dwords)?;
        a.mov(dword_ptr(edi), ecx)?;
        a.add(dword_ptr(esi), ecx)?;
        a.add(edi, 5)?;
        a.add(esi, 5)?;
        a.dec(ecx)?;
        a.jnz(dwords)?;
        // MMX and SSE stores of 8 and 16 bytes into `AHEAD`'s rows 40
        // on, one across a word of its bits, and out of every surface,
        // some of them into the picture `cycles=auto` counts and the
        // last across a page.
        a.mov(edi, ahead + 40 * 512)?;
        a.mov(esi, OUT + 0x4004)?;
        a.mov(ecx, 0x100u32)?;
        a.movd(mm0, ecx)?;
        a.set_label(&mut runs)?;
        a.movd(mm1, ecx)?;
        a.paddd(mm0, mm1)?;
        a.movq(qword_ptr(edi), mm0)?;
        a.movq(qword_ptr(edi + 60), mm0)?;
        a.movq(qword_ptr(esi), mm0)?;
        a.movups(xmmword_ptr(esi + 0x8), xmm0)?;
        a.movups(xmm0, xmmword_ptr(edi))?;
        a.add(edi, 8)?;
        a.add(esi, 0x31)?;
        a.dec(ecx)?;
        a.jnz(runs)?;
        a.emms()?;
        // A pause longer than a burst's gap, and writes after it.
        a.mov(ecx, 4000u32)?;
        a.set_label(&mut pause)?;
        a.dec(ecx)?;
        a.jnz(pause)?;
        a.mov(dword_ptr(OUT as u64 + 0x8000), eax)?;
        a.mov(dword_ptr(OUT as u64 + 0x8004), ecx)?;
        // Bytes into the picture's last rows.
        a.mov(edi, MEMORY + 640 * 480 * 2 - 0x1800)?;
        a.mov(ecx, 0x2000u32)?;
        a.set_label(&mut shown)?;
        a.mov(byte_ptr(edi), cl)?;
        a.inc(edi)?;
        a.dec(ecx)?;
        a.jnz(shown)?;
        // `MIXED` and what is out of every surface read back.
        a.xor(ebx, ebx)?;
        a.mov(esi, mixed)?;
        a.mov(edi, OUT + 0x0FF0)?;
        a.mov(ecx, 0x2000u32)?;
        a.set_label(&mut sums)?;
        a.movzx(eax, byte_ptr(esi))?;
        a.add(ebx, eax)?;
        a.movzx(eax, word_ptr(esi + 0x2001))?;
        a.add(ebx, eax)?;
        a.add(ebx, dword_ptr(edi))?;
        a.rol(ebx, 1)?;
        a.add(esi, 3)?;
        a.add(edi, 1)?;
        a.dec(ecx)?;
        a.jnz(sums)?;
        a.hlt()
    })
}

#[test]
fn a_programs_drawing_into_a_toadforces_memory_is_the_interpreters() {
    let code = program();
    let (mut a, log_a) = rig(CoreMode::Normal, &code, &[]);
    let (mut b, log_b) = rig(CoreMode::Dynamic, &code, &[]);
    a.run_batched_to_halt();
    b.run_batched_to_halt();
    assert_ne!(b.cpu.ebx(), 0);
    assert_eq!(a.cpu.ebx(), b.cpu.ebx(), "the sums read back differ");
    for rig in [&mut a, &mut b] {
        // The card draws again: the host gets what was written first.
        let mut words = Vec::new();
        let first = Rect {
            left: 0,
            top: 0,
            width: 4,
            height: 1,
        };
        level1::encode::clear(&mut words, CLEAR_COLOUR, 7, 0.0, 0, &[first]);
        rig.cpu.bus.toadforce_submit(&words);
        rig.cpu.bus.toadforce_flush();
    }
    let memory = |rig: &Rig| rig.cpu.bus.vbe.vram[..0x30_0000].to_vec();
    assert!(memory(&a) == memory(&b), "card memory differs");
    // All of what `cycles=auto` counts, the burst's bytes in the picture
    // and the last write's time too.
    let activity = |rig: &Rig| format!("{:?}", rig.cpu.bus.activity);
    assert_eq!(activity(&a), activity(&b));
    assert_ne!(a.cpu.bus.activity.video_bytes, 0);
    // The interpreter writes an MMX store's 8 bytes as two dwords, the
    // recompiler as one run, as the bus counts `write_to_lfb`'s: one
    // write more of the page in the generation, the same pages written.
    // The host compares stamps only for a change.
    let log = |log: &Log| {
        log.borrow()
            .iter()
            .map(|l| without_generation(l))
            .collect::<Vec<_>>()
    };
    assert_eq!(log(&log_a), log(&log_b));
    assert!(
        log_b.borrow().iter().any(|l| l.starts_with("write")),
        "{:?}",
        log_b.borrow()
    );
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        // Of some 50,000 accesses the bus makes 25,065: the picture's
        // 2000h bytes, the reads of `MIXED`, whose pixels the host has,
        // and a few hundred stores (the first into each surface, which
        // makes its bits, those across a word of its bits, a page or its
        // end, and the first after the pause). The MMX and SSE stores
        // through the bus would add a thousand.
        let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev + c.slow);
        assert!(calls < 25_500, "{calls} calls");
    }
}

/// A log line without the generation of its stamp.
fn without_generation(line: &str) -> String {
    match line.find("generation: ") {
        Some(at) => {
            let rest = &line[at + 12..];
            let digits = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            format!("{}{}", &line[..at], &rest[digits..])
        }
        None => line.to_string(),
    }
}

/// `count` surfaces like `AHEAD` after `MIXED`, one after the other.
fn more(count: u32) -> Vec<Surface> {
    (0..count)
        .map(|k| Surface {
            offset: MIXED.offset + (k + 1) * 0x8000,
            ..AHEAD
        })
        .collect()
}

/// The rows of `count` surfaces like `AHEAD`, which `fill_program`
/// reads a dword of each of.
fn rows(count: u32) -> u32 {
    count * AHEAD.height
}

/// A dword of each row of `surfaces`, which lie one after the other,
/// read into EBX, and then dwords into every byte of them.
fn fill_program(surfaces: &[Surface]) -> Vec<u8> {
    asm32(CODE, |a| {
        let mut reads = a.create_label();
        a.xor(ebx, ebx)?;
        a.mov(esi, MEMORY + surfaces[0].offset)?;
        a.mov(ecx, rows(surfaces.len() as u32))?;
        a.set_label(&mut reads)?;
        a.add(ebx, dword_ptr(esi))?;
        a.add(esi, AHEAD.pitch)?;
        a.dec(ecx)?;
        a.jnz(reads)?;
        for s in surfaces {
            let mut dwords = a.create_label();
            a.mov(edi, MEMORY + s.offset)?;
            a.mov(ecx, s.pitch * s.height / 4)?;
            a.set_label(&mut dwords)?;
            a.mov(dword_ptr(edi), ecx)?;
            a.add(edi, 4)?;
            a.dec(ecx)?;
            a.jnz(dwords)?;
        }
        a.hlt()
    })
}

/// Nine surfaces ahead on the host, as a game with three buffers, depth
/// buffers and render targets on it has: the code reads all of them
/// through the bus, which answers with the host's pixels, notes its
/// writes into the first seven by itself and leaves those into the
/// others to the bus, which notes them, and the host gets the same
/// pixels as from the interpreter.
#[test]
fn the_code_writes_seven_surfaces_ahead_and_leaves_the_rest_to_the_bus() {
    let extra = more(7);
    let all: Vec<Surface> = [AHEAD, MIXED].iter().chain(&extra).copied().collect();
    let code = fill_program(&all);
    let (mut a, log_a) = rig(CoreMode::Normal, &code, &extra);
    let (mut b, log_b) = rig(CoreMode::Dynamic, &code, &extra);
    a.run_batched_to_halt();
    b.run_batched_to_halt();
    let calls = b.cpu.dynrec.calls().map_or(0, |c| c.dev + c.slow);
    // Every dword read is the host's, which `Recorder` reads back as
    // 5Ah bytes.
    let reads = rows(all.len() as u32);
    assert_eq!(a.cpu.ebx(), 0x5A5A_5A5Au32.wrapping_mul(reads));
    assert_eq!(b.cpu.ebx(), a.cpu.ebx());
    for rig in [&mut a, &mut b] {
        // The card draws again: the host gets what was written first.
        let mut words = Vec::new();
        let first = Rect {
            left: 0,
            top: 0,
            width: 4,
            height: 1,
        };
        level1::encode::clear(&mut words, CLEAR_COLOUR, 7, 0.0, 0, &[first]);
        rig.cpu.bus.toadforce_submit(&words);
        rig.cpu.bus.toadforce_flush();
    }
    let memory = |rig: &Rig| rig.cpu.bus.vbe.vram[..0x30_0000].to_vec();
    assert!(memory(&a) == memory(&b), "card memory differs");
    let activity = |rig: &Rig| format!("{:?}", rig.cpu.bus.activity);
    assert_eq!(activity(&a), activity(&b));
    let log = |log: &Log| {
        log.borrow()
            .iter()
            .map(|l| without_generation(l))
            .collect::<Vec<_>>()
    };
    assert_eq!(log(&log_a), log(&log_b));
    assert!(
        log_b.borrow().iter().any(|l| l.starts_with("write")),
        "{:?}",
        log_b.borrow()
    );
    if AVAILABLE && cfg!(target_arch = "x86_64") {
        // The reads, the 2 x 2000h dwords into the last two surfaces,
        // and the first into each of the others, which makes its bits.
        let bus = u64::from(reads) + 2 * 0x2000;
        assert!((bus - 64..bus + 64).contains(&calls), "{calls} calls");
    }
}

/// Where `fills` has its page directory and its tables, the flags its page
/// faults found, by page, and the RAM it fills.
const TABLES: u32 = 0x20_0000;
const FAULT_FLAGS: u32 = TABLES + 0x3000;
const FILLED: u32 = 0x30_0000;
/// The pages of it that aren't present until a store there faults: one in
/// the way of a loop going up, and one in the way of one going down.
const ABSENT: [u32; 2] = [FILLED + 0x2000, FILLED + 0x1_7000];

/// Loops that fill memory with one value, which the recompiler does many
/// iterations of at once (`dynrec::fill`), with the flags of each pushed
/// after it: into a surface out of the picture, into one the host has
/// ahead, into the picture and into RAM, up and down, with the value in a
/// register, a constant and loaded each time, ended by a counter and by
/// comparisons. One writes over code that ran, one over its own value on the
/// way, and the last over its own code.
fn fills() -> Vec<u8> {
    const OUT: u32 = MEMORY + OUT_OFFSET;
    let ahead = MEMORY + AHEAD.offset;
    asm32(CODE, |a| {
        // Reads of the card's memory, whose time the first write after them
        // takes: more than what is left before most of the deadlines.
        let mut reads = a.create_label();
        a.mov(esi, OUT)?;
        a.mov(ecx, 600u32)?;
        a.set_label(&mut reads)?;
        a.add(ebx, dword_ptr(esi))?;
        a.add(esi, 4)?;
        a.dec(ecx)?;
        a.jne(reads)?;
        // MOV r,[ESP+n]; MOV [EAX],r; ADD EAX,4; DEC EDX; JNE.
        for (at, count) in [
            (OUT + 0x10, 3000u32),
            (OUT + 0x5002, 1500),
            (ahead + 512, 700),
            (MEMORY + 0x4000, 1100),
            (FILLED + 0x3F0, 5000),
            (FILLED + 0x8001, 40),
            (FILLED + 0x9000, 1),
        ] {
            let mut top = a.create_label();
            a.mov(eax, at)?;
            a.mov(edx, count)?;
            a.push(at ^ 0x1234_5678)?;
            a.stc()?;
            a.set_label(&mut top)?;
            a.mov(ebp, dword_ptr(esp))?;
            a.mov(dword_ptr(eax), ebp)?;
            a.add(eax, 4)?;
            a.dec(edx)?;
            a.jne(top)?;
            a.pushfd()?;
        }
        // MOV [EDI+ECX*2],BX; INC ECX; CMP ECX,ESI; JL, from below 0.
        let mut top = a.create_label();
        a.mov(edi, OUT + 0x1_0000)?;
        a.mov(ecx, -700i32)?;
        a.mov(esi, 900)?;
        a.set_label(&mut top)?;
        a.mov(word_ptr(edi + ecx * 2), bx)?;
        a.inc(ecx)?;
        a.cmp(ecx, esi)?;
        a.jl(top)?;
        a.pushfd()?;
        // ADD EDI,4; MOV [EDI-4],imm; CMP EDI,imm; JB, whose limit isn't a
        // whole number of steps away. Its first page has been read, so
        // that the TLB holds it, but not for writes: the first one sets
        // the page's dirty bit.
        let mut top = a.create_label();
        a.mov(eax, dword_ptr(FILLED as u64 + 0x1_0000))?;
        a.mov(edi, FILLED + 0x1_0000)?;
        a.set_label(&mut top)?;
        a.add(edi, 4)?;
        a.mov(dword_ptr(edi - 4), 0x0BAD_F00Du32)?;
        a.cmp(edi, FILLED + 0x1_2345)?;
        a.jb(top)?;
        a.pushfd()?;
        // MOV [EAX],CL; DEC EAX; DEC EDX; JNE: down, with CF as it was.
        for at in [OUT + 0x1_8123, FILLED + 0x1_8123] {
            let mut top = a.create_label();
            a.mov(eax, at)?;
            a.mov(edx, 0x2100u32)?;
            a.stc()?;
            a.set_label(&mut top)?;
            a.mov(byte_ptr(eax), cl)?;
            a.dec(eax)?;
            a.dec(edx)?;
            a.jne(top)?;
            a.pushfd()?;
        }
        // Over a routine that ran, NOP and RET, which is INC EBX and RET
        // after it.
        let mut top = a.create_label();
        a.mov(ecx, FILLED + 0x3_0100)?;
        a.mov(dword_ptr(ecx), 0xC390_C390u32)?;
        a.call(ecx)?;
        a.mov(eax, FILLED + 0x3_0000)?;
        a.mov(edx, 0x80u32)?;
        a.set_label(&mut top)?;
        a.mov(dword_ptr(eax), 0xC343_C343u32)?;
        a.add(eax, 4)?;
        a.sub(edx, 1)?;
        a.jne(top)?;
        a.pushfd()?;
        a.call(ecx)?;
        // The value is in the memory it fills.
        let mut top = a.create_label();
        a.mov(ebx, FILLED + 0x2_0400)?;
        a.mov(dword_ptr(ebx), 0x55AA_1234u32)?;
        a.mov(edi, FILLED + 0x2_0003)?;
        a.mov(edx, 0x300u32)?;
        a.set_label(&mut top)?;
        a.mov(ecx, dword_ptr(ebx))?;
        a.mov(dword_ptr(edi), ecx)?;
        a.lea(edi, dword_ptr(edi + 4))?;
        a.dec(edx)?;
        a.jne(top)?;
        a.pushfd()?;
        // MOV [EAX],EBP; ADD EAX,4; DEC EDX; JNE; RET at `own`, called to
        // fill from before it: its first store into itself makes its next
        // instruction a RET.
        let own = FILLED + 0x3_2100;
        a.mov(dword_ptr(own as u64), 0xC083_2889u32)?;
        a.mov(dword_ptr(own as u64 + 4), 0xF875_4A04u32)?;
        a.mov(byte_ptr(own as u64 + 8), 0xC3u32)?;
        a.mov(eax, own - 0x100)?;
        a.mov(edx, 0x400u32)?;
        a.mov(ebp, 0xC3C3_C3C3u32)?;
        a.mov(ecx, own)?;
        a.call(ecx)?;
        a.pushfd()?;
        a.hlt()
    })
}

/// Runs `fills` on both cores in batches of `len` counts, with paging on
/// or off, at a speed at which each write's bus time counts, and compares
/// the machines after each batch. Returns the iterations the recompiler
/// did at once.
fn compare_fills(len: u64, paging: bool) -> u64 {
    let code = fills();
    let machine = |core| {
        let (mut rig, log) = rig(core, &code, &[]);
        rig.cpu.bus.set_cycles_per_ms(100_000);
        rig.cpu.bus.set_video_card(rig.cpu.model);
        if paging {
            // The first 4 MB and those of the card's memory where they are.
            for (k, base) in [0, MEMORY].into_iter().enumerate() {
                let table = TABLES + 0x1000 * (k as u32 + 1);
                rig.write32(TABLES + (base >> 22) * 4, table | 7);
                for page in 0..1024 {
                    rig.write32(table + page * 4, (base + page * 0x1000) | 7);
                }
            }
            for page in ABSENT {
                rig.write32(TABLES + 0x1000 + (page >> 12) * 4, page | 6);
            }
            // #PF: note the flags it finds, and have the page there.
            rig.handler(14, 0, |a| {
                a.push(eax)?;
                a.push(ecx)?;
                a.mov(eax, cr2)?;
                a.shr(eax, 12)?;
                a.or(dword_ptr(eax * 4 + (TABLES + 0x1000)), 1)?;
                a.mov(ecx, dword_ptr(esp + 20))?;
                a.mov(dword_ptr(eax * 4 + FAULT_FLAGS), ecx)?;
                a.pop(ecx)?;
                a.pop(eax)?;
                a.add(esp, 4)?;
                a.iretd()
            });
            rig.cpu.cr3 = TABLES;
            rig.cpu.cr0 |= 0x8000_0000;
            rig.cpu.tlb.flush();
        }
        (rig, log)
    };
    let (mut a, log_a) = machine(CoreMode::Normal);
    let (mut b, log_b) = machine(CoreMode::Dynamic);
    let run = lockstep_with(&mut a.cpu, &mut b.cpu, 400_000, len, true, |_, _| {});
    let run = run.unwrap_or_else(|e| panic!("batches of {len}, paging {paging}: {e}"));
    assert!(run.batches < 400_000, "no HLT");
    for page in ABSENT.map(|page| page >> 12) {
        // (IF, TF and the others apart, bit 1 is always set.)
        assert_eq!(
            paging,
            a.read32(FAULT_FLAGS + page * 4) & 2 != 0,
            "page {page:X}"
        );
    }
    let activity = |rig: &Rig| format!("{:?}", rig.cpu.bus.activity);
    assert_eq!(
        activity(&a),
        activity(&b),
        "batches of {len}, paging {paging}"
    );
    for rig in [&mut a, &mut b] {
        // The host gets what was written into its surfaces.
        let mut words = Vec::new();
        level1::encode::clear(&mut words, CLEAR_COLOUR, 7, 0.0, 0, &[WHOLE]);
        rig.cpu.bus.toadforce_submit(&words);
        rig.cpu.bus.toadforce_flush();
    }
    // (The recompiler counts a run as one write of its pages.)
    let log =
        |log: &Log| -> Vec<String> { log.borrow().iter().map(|l| without_generation(l)).collect() };
    assert_eq!(log(&log_a), log(&log_b));
    b.cpu.dynrec.calls().map_or(0, |c| c.filled)
}

#[test]
fn loops_that_fill_memory_are_the_interpreters_when_done_at_once() {
    // (Every iteration but some 40 at the ends of the pages, and those of
    // the fills over code and over a value of their own. Batches of 211
    // leave room for runs of a few at a time.)
    for (len, least) in [
        (1_000_000, 30_000),
        (20_011, 25_000),
        (997, 15_000),
        (211, 1_000),
    ] {
        for paging in [false, true] {
            let filled = compare_fills(len, paging);
            if AVAILABLE {
                assert!(
                    filled >= least,
                    "{filled} at once, batches of {len}, paging {paging}"
                );
            }
        }
    }
}

/// The first write into the card's memory runs the commands that wait for
/// the card. A flip at the next vertical blank among them is a timer event
/// that the clock didn't know of before it, and the iterations done at once
/// end before it too: the flip comes at the same instruction in both cores,
/// which `cycles=auto` notes.
#[test]
fn a_fill_that_runs_the_cards_queue_ends_before_the_flip_in_it() {
    // MOV [EDI],EAX; ADD EDI,4; DEC ECX; JNE, over and over.
    let code = asm32(CODE, |a| {
        let (mut again, mut top) = (a.create_label(), a.create_label());
        a.set_label(&mut again)?;
        a.mov(edi, MEMORY + OUT_OFFSET)?;
        a.mov(ecx, 0x4_0000u32)?;
        a.set_label(&mut top)?;
        a.mov(dword_ptr(edi), eax)?;
        a.add(edi, 4)?;
        a.dec(ecx)?;
        a.jne(top)?;
        a.jmp(again)
    });
    let machine = |core| {
        let mut rig = rig(core, &code, &[]).0;
        rig.cpu.bus.set_cycles_per_ms(100_000);
        rig.cpu.bus.set_video_card(rig.cpu.model);
        rig
    };
    let queue_flip = |rig: &mut Rig| {
        let mut words = Vec::new();
        encode::flip(&mut words, AHEAD.offset, true);
        rig.cpu.bus.toadforce_submit(&words);
    };
    // When the vertical blank comes.
    let mut first = machine(CoreMode::Normal);
    queue_flip(&mut first);
    first.cpu.bus.toadforce_flush();
    first.cpu.bus.start_batch(u64::MAX >> 20);
    let blank = first.cpu.bus.clock.deadline;
    // (A page takes some 6,600 counts, wherever in one the flip is queued.)
    for before in [500, 1500, 2500, 3500] {
        let run = |core| {
            let mut rig = machine(core);
            let left = blank - before - rig.cpu.bus.clock.icount;
            batch(&mut rig.cpu, left, false);
            queue_flip(&mut rig);
            batch(&mut rig.cpu, 20_000, false);
            assert_eq!(rig.cpu.bus.vbe.start, AHEAD.offset, "no flip");
            let activity = format!("{:?}", rig.cpu.bus.activity);
            let filled = rig.cpu.dynrec.calls().map_or(0, |c| c.filled);
            (State::of(&rig.cpu), activity, filled)
        };
        let (a, b) = (run(CoreMode::Normal), run(CoreMode::Dynamic));
        assert!(
            a.0 == b.0,
            "queued {before} counts before the blank:\n{}",
            a.0.diff(&b.0)
        );
        assert_eq!(a.1, b.1, "queued {before} counts before the blank");
        assert!(!AVAILABLE || b.2 > 100_000, "{} at once", b.2);
    }
}
