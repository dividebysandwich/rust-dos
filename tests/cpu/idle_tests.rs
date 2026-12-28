//! Busy-wait loops skipped exactly (`idle`): small programs that wait in
//! loops run in lockstep, one machine skipping passes and the other running
//! them all, and must come out the same after every batch. Loops that
//! change something every pass must not be skipped.

use crate::cdimage;
use crate::dyndiff;
use crate::pmrig;
use crate::win16;

use chrono::NaiveDate;
use dyndiff::lockstep;
use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, CpuModel};
use rust_dos::idle::{HeadStats, IdleStats};
use rust_dos::keyboard::PcKey;
use std::fs;
use std::path::Path;

/// Where the programs keep their data, past their code.
const DATA: u64 = 0x0F00;

/// Where `zeros_to_mark` puts its zeros, and the word after them.
const TABLE: u64 = 0x1000;
const MARK: u64 = 0x2800;

/// Batches the programs run for, and the one before which a key is
/// pressed, which ends the keyboard loops.
const BATCHES: usize = 400;
const KEY_AT: usize = 250;

/// A machine that runs `T.COM`, the program `code` builds, from a
/// directory of its own.
fn machine(test: &str, name: &str, code: &[u8], core: CoreMode, skip: bool) -> Box<Cpu> {
    let mut cpu = machine_with(test, name, ("T.COM", code), core, skip);
    cpu.load_shell();
    cpu.pending_command = Some("T".to_string());
    cpu
}

/// A machine with the file `file` (its name and bytes) alone in a
/// directory of its own, its shell not loaded yet. The host's time is
/// fixed first, so machines built a moment apart start with the same
/// BIOS tick count.
fn machine_with(test: &str, name: &str, file: (&str, &[u8]), core: CoreMode, skip: bool) -> Box<Cpu> {
    let at = NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 34, 56).unwrap();
    rust_dos::hosttime::fix(Some(at));
    let dir = Path::new("target/idle_tests").join(test).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(file.0), file.1).unwrap();
    let mut cpu = Cpu::new(dir);
    cpu.core = core;
    cpu.bus.observe.enabled = skip;
    cpu
}

fn assemble(body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    body(&mut a).unwrap();
    a.assemble(0x100).unwrap()
}

/// Run the program on a machine that skips (on the recompiler) and one
/// that doesn't (on the interpreter), pressing a key before batch
/// `KEY_AT`. Returns what the skipping one skipped.
fn compare(test: &str, body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> IdleStats {
    compare_on(test, CoreMode::Dynamic, body).unwrap_or_else(|e| panic!("{e}"))
}

/// As `compare`, with the machine that skips on `core`, and where the two
/// machines diverged as an error.
fn compare_on(
    test: &str,
    core: CoreMode,
    body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>,
) -> Result<IdleStats, String> {
    let code = assemble(body);
    let mut a = machine(test, "a", &code, CoreMode::Normal, false);
    let mut b = machine(test, "b", &code, core, true);
    let key = rust_dos::keyboard::lookup("a").unwrap();
    let press = |n: usize, cpu: &mut Cpu| {
        let k: PcKey = key;
        if n == KEY_AT {
            rust_dos::keyboard::apply_key(&mut cpu.bus, k, k.ascii, true);
        } else if n == KEY_AT + 1 {
            rust_dos::keyboard::apply_key(&mut cpu.bus, k, k.ascii, false);
        }
    };
    if let Err(e) = lockstep(&mut a, &mut b, BATCHES, 100_000, press) {
        return Err(format!("{}: {}\n  {:?}", test, e, b.bus.observe.stats));
    }
    println!("{}: {:?}", test, b.bus.observe.stats);
    Ok(b.bus.observe.stats)
}

/// Run `run` with each core for the machine that skips, and fail with what
/// went wrong on each of them, so that one core's failure doesn't hide the
/// other's: an error of `run`, or what `wrong` says of its stats.
fn on_each_core(
    run: impl Fn(CoreMode) -> Result<IdleStats, String>,
    wrong: impl Fn(&IdleStats) -> Option<&'static str>,
) {
    let failed: Vec<String> = [CoreMode::Dynamic, CoreMode::Normal]
        .into_iter()
        .filter_map(|core| match run(core) {
            Ok(stats) => wrong(&stats).map(|why| format!("{core:?}: {why}: {stats:?}")),
            Err(e) => Some(format!("{core:?}: {e}")),
        })
        .collect();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Read the key the loop waited for, leave it in the program's data, and
/// end.
fn finish(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(ah, 0)?;
    a.int(0x16)?;
    a.mov(byte_ptr(DATA), al)?;
    a.mov(ax, 0x4C00)?;
    a.int(0x21)
}

#[test]
fn a_keyboard_poll_is_skipped() {
    let stats = compare("keyboard", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_dos_direct_console_poll_is_skipped() {
    // Yendorian Tales 3 waits on INT 21h AH=06h DL=FFh, which reads the
    // keystrokes the BIOS status call does.
    let stats = compare("dos_console", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.mov(ah, 6)?;
        a.mov(dl, 0xFF)?;
        a.int(0x21)?;
        a.jz(wait)?;
        a.mov(byte_ptr(DATA), al)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_dos_input_status_poll_is_skipped() {
    let stats = compare("dos_status", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.mov(ah, 0x0B)?;
        a.int(0x21)?;
        a.test(al, al)?;
        a.jz(wait)?;
        finish(a)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

/// How the program of `a_handler_runs_translated` waits.
#[derive(Clone, Copy, PartialEq)]
enum Waits {
    /// In a loop that reads the count.
    Plain,
    /// The loop's first block is left at its first jump in every pass, for
    /// the block that reads the count.
    Left,
    /// The loop calls a function in another segment that reads the count.
    Far,
}

/// A program waits for the ticks its timer interrupt's handler counts, a
/// handler that runs some 6000 instructions each time, as one that plays
/// music does. The idle skip waits from the event for the CPU to come back
/// to the loop: the handler runs in translated code meanwhile. With
/// `apart`, the handler runs in another segment than the loop. Returns the
/// part of the time that was skipped, with the handler's loop run `passes`
/// times each `ticks` of the timer (0: 65536).
fn a_handler_runs_translated(
    test: &str,
    apart: bool,
    passes: u32,
    ticks: u32,
    waits: Waits,
) -> f64 {
    let left = waits == Waits::Left;
    let code = assemble(|a| {
        let [mut start, mut work, mut wait, mut check, mut done, mut far] =
            std::array::from_fn(|_| a.create_label());
        // The call's return address is the handler's, which follows it.
        a.call(start)?;
        a.push(ax)?;
        a.push(cx)?;
        a.push(ds)?;
        a.mov(cx, 0)?;
        a.mov(ds, cx)?;
        a.mov(cx, passes)?;
        a.set_label(&mut work)?;
        a.add(ax, cx)?;
        a.rol(ax, 1)?;
        a.loop_(work)?;
        a.pop(ds)?;
        a.inc(word_ptr(DATA))?;
        // Schedules the timer events anew, as reads of a sound card do.
        a.in_(al, 0)?;
        a.mov(al, 0x20)?;
        a.out(0x20, al)?;
        a.pop(cx)?;
        a.pop(ax)?;
        a.iret()?;
        a.set_label(&mut start)?;
        a.pop(dx)?;
        a.mov(ax, cs)?;
        if apart {
            // One paragraph up, for the same bytes.
            a.sub(dx, 0x10)?;
            a.inc(ax)?;
        }
        a.cli()?;
        a.xor(bx, bx)?;
        a.mov(es, bx)?;
        a.mov(word_ptr(0x20).es(), dx)?;
        a.mov(word_ptr(0x22).es(), ax)?;
        a.mov(al, 0x34)?;
        a.out(0x43, al)?;
        a.mov(al, ticks & 0xFF)?;
        a.out(0x40, al)?;
        a.mov(al, ticks >> 8)?;
        a.out(0x40, al)?;
        if waits == Waits::Far {
            // The call's return address is the function's. It is called
            // one paragraph up, for the same bytes.
            a.call(far)?;
            a.cmp(word_ptr(DATA), 0xF000)?;
            a.retf()?;
            a.set_label(&mut far)?;
            a.pop(dx)?;
            a.sub(dx, 0x10)?;
            a.mov(word_ptr(DATA + 2), dx)?;
            a.mov(ax, cs)?;
            a.inc(ax)?;
            a.mov(word_ptr(DATA + 4), ax)?;
        }
        a.sti()?;
        if left {
            a.jmp(wait)?;
        }
        a.set_label(&mut check)?;
        if waits == Waits::Far {
            // CALL FAR [DATA + 2].
            let [low, high] = ((DATA + 2) as u16).to_le_bytes();
            a.db(&[0xFF, 0x1E, low, high])?;
        } else {
            a.cmp(word_ptr(DATA), 0xF000)?;
        }
        a.je(done)?;
        a.set_label(&mut wait)?;
        if left {
            // (BX is 0.)
            a.or(bx, bx)?;
            a.je(check)?;
            for _ in 0..12 {
                a.inc(dx)?;
            }
        }
        a.jmp(check)?;
        a.set_label(&mut done)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    let mut a = machine(test, "a", &code, CoreMode::Normal, false);
    let mut b = machine(test, "b", &code, CoreMode::Dynamic, true);
    for cpu in [&mut a, &mut b] {
        cpu.bus.clock.set_cycles_per_ms(3000);
    }
    lockstep(&mut a, &mut b, BATCHES, 100_000, |_, _| {}).unwrap_or_else(|e| panic!("{e}"));
    let stats = b.bus.observe.stats;
    assert!(stats.skipped > a.executed / 2, "the wait is skipped: {stats:?}");
    let skipped = stats.skipped as f64 / a.executed as f64;
    if rust_dos::dynrec::AVAILABLE && passes > 1000 {
        let of = b.executed - stats.skipped;
        let interpreted = of - b.dynrec.stats().executed;
        assert!(interpreted < of / 4, "{interpreted} of {of} interpreted: {stats:?}");
    }
    skipped
}

#[test]
fn an_interrupt_handler_runs_translated_on_the_way_to_the_loop() {
    a_handler_runs_translated("handler", false, 2000, 0, Waits::Plain);
}

#[test]
fn an_interrupt_handler_in_another_segment_runs_translated_on_the_way_to_the_loop() {
    a_handler_runs_translated("handler_apart", true, 2000, 0, Waits::Plain);
}

/// With a timer event every 600 instructions, a handler that returned into
/// the loop unseen would leave the loop running for a good part of each,
/// and so would a loop whose blocks could run past its head, or one that
/// comes back to it with a far return.
#[test]
fn a_loop_is_met_as_soon_as_a_short_handler_returns_to_it() {
    for (test, apart, waits) in [
        ("short", false, Waits::Plain),
        ("short_apart", true, Waits::Plain),
        ("short_left", false, Waits::Left),
        ("short_far", false, Waits::Far),
    ] {
        let skipped = a_handler_runs_translated(test, apart, 20, 239, waits);
        assert!(skipped > 0.7, "{skipped} skipped in {test}");
    }
}

/// A stop for translated code stays where it is while the events are
/// scheduled anew or brought forward, and leaves the deadline they
/// have by then.
#[test]
fn a_stop_outlasts_the_events_scheduled_under_it() {
    use rust_dos::timer::{Clock, PIT_HZ};

    let mut clock = Clock::new(1000);
    clock.icount = 500;
    clock.schedule(Some(2 * PIT_HZ / 1000));
    assert_eq!(clock.deadline, clock.icount_at(2 * PIT_HZ / 1000));
    for ms in [1, 3] {
        clock.stop_here();
        clock.schedule(Some(ms * PIT_HZ / 1000));
        let due = clock.icount_at(ms * PIT_HZ / 1000);
        assert_eq!((clock.deadline, clock.due(), clock.stops()), (500, due, true));
        clock.release_stop();
        assert_eq!((clock.deadline, clock.due(), clock.stops()), (due, due, false));
    }
    clock.stop_here();
    clock.due_by(700);
    assert_eq!((clock.deadline, clock.due()), (500, 700));
    clock.release_stop();
    assert_eq!(clock.deadline, 700);
}

/// A timer interrupt's handler swaps a Voodoo's buffers, a write to memory
/// that schedules the timer events anew and doesn't end its block. The
/// handler returns into the loop that waits for its count, which is met
/// there all the same.
#[test]
fn a_loop_is_met_after_a_handler_that_writes_to_a_card() {
    const SWAPBUFFER_CMD: u32 = rust_dos::voodoo::INITIAL_BASE + 0x128;
    /// A GDT with a data segment of 4 GB at 8, and its pointer.
    const GDT: u64 = DATA + 0x10;
    const GDTR: u64 = DATA + 0x20;
    let code = assemble(|a| {
        let [mut start, mut wait, mut done] = std::array::from_fn(|_| a.create_label());
        // The call's return address is the handler's, which follows it.
        a.call(start)?;
        a.push(ax)?;
        a.mov(dword_ptr(ebx).fs(), 1u32)?;
        a.inc(word_ptr(DATA))?;
        a.mov(al, 0x20)?;
        a.out(0x20, al)?;
        a.pop(ax)?;
        a.iret()?;
        a.set_label(&mut start)?;
        a.pop(dx)?;
        a.cli()?;
        a.xor(si, si)?;
        a.mov(es, si)?;
        a.mov(word_ptr(0x20).es(), dx)?;
        a.mov(word_ptr(0x22).es(), cs)?;
        // FS gets a limit of 4 GB in protected mode, and keeps it.
        a.mov(dword_ptr(GDT + 8), 0x0000_FFFFu32)?;
        a.mov(dword_ptr(GDT + 12), 0x00CF_9200u32)?;
        a.xor(eax, eax)?;
        a.mov(ax, cs)?;
        a.shl(eax, 4)?;
        a.add(eax, GDT as i32)?;
        a.mov(word_ptr(GDTR), 15u32)?;
        a.mov(dword_ptr(GDTR + 2), eax)?;
        a.lgdt(ptr(GDTR))?;
        a.mov(eax, cr0)?;
        a.or(al, 1)?;
        a.mov(cr0, eax)?;
        a.mov(cx, 8)?;
        a.mov(fs, cx)?;
        a.and(al, 0xFE)?;
        a.mov(cr0, eax)?;
        a.mov(fs, si)?;
        a.mov(ebx, SWAPBUFFER_CMD)?;
        // 24 ms, longer than the frame the swap waits for.
        a.mov(al, 0x34)?;
        a.out(0x43, al)?;
        a.mov(al, 0)?;
        a.out(0x40, al)?;
        a.mov(al, 0x70)?;
        a.out(0x40, al)?;
        a.sti()?;
        a.set_label(&mut wait)?;
        a.cmp(word_ptr(DATA), 0xF000)?;
        a.je(done)?;
        a.jmp(wait)?;
        a.set_label(&mut done)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    let mut a = machine("card", "a", &code, CoreMode::Normal, false);
    let mut b = machine("card", "b", &code, CoreMode::Dynamic, true);
    for cpu in [&mut a, &mut b] {
        cpu.bus.configure_voodoo(Some(rust_dos::voodoo::Board::Max));
        cpu.bus.clock.set_cycles_per_ms(3000);
    }
    let mut swaps = 0;
    lockstep(&mut a, &mut b, BATCHES, 100_000, |_, cpu| {
        swaps += cpu.bus.voodoo.as_ref().unwrap().next_event().is_some() as u32;
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let stats = b.bus.observe.stats;
    let skipped = stats.skipped as f64 / a.executed as f64;
    assert!(swaps > 0, "no swap waited for its retrace");
    assert!(skipped > 0.9, "{skipped} skipped: {stats:?}");
}

#[test]
fn a_load_ends_what_was_armed_before_it() {
    // A head armed or a proof running when an older state is loaded
    // counts instructions of the run before the load, and the execution
    // loop would watch, on the interpreter, until the count caught up.
    let code = assemble(|a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    let mut cpu = machine("load", "a", &code, CoreMode::Dynamic, true);
    for _ in 0..5 {
        dyndiff::batch(&mut cpu, 100_000, false);
    }
    let older = rust_dos::savestate::machine::save(&cpu);
    let mut batches = 0;
    while !cpu.bus.observe.watching() {
        batches += 1;
        assert!(batches < 1000, "no loop was armed: {:?}", cpu.bus.observe.stats);
        dyndiff::batch(&mut cpu, 100_000, false);
    }
    rust_dos::savestate::machine::load(&mut cpu, &older).unwrap();
    assert!(!cpu.bus.observe.watching(), "the load kept a loop of the run after the state armed");
}

#[test]
fn watching_is_timed_within_the_batches() {
    // The host's time between batches isn't watching's, even where a
    // batch ends in the middle of a proof (`Observe::take_watched`).
    let code = assemble(|a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    let mut a = machine("watched", "a", &code, CoreMode::Normal, false);
    let mut b = machine("watched", "b", &code, CoreMode::Dynamic, true);
    let mut watched = 0;
    let each = |_: usize, cpu: &mut Cpu| {
        assert!(!cpu.bus.observe.in_watch(), "a span of watching outlived its batch");
        watched += cpu.bus.observe.take_watched().1;
    };
    if let Err(e) = lockstep(&mut a, &mut b, 50, 100_000, each) {
        panic!("{}", e);
    }
    assert!(watched > 0, "nothing was watched: {:?}", b.bus.observe.stats);
}

#[test]
fn a_wait_for_the_next_tick_is_skipped() {
    // Wait for 20 ticks of the BIOS's count, in a tight loop.
    let stats = compare("ticks", |a| {
        let mut tick = a.create_label();
        let mut same = a.create_label();
        a.xor(ax, ax)?;
        a.mov(es, ax)?;
        a.mov(cx, 20)?;
        a.set_label(&mut tick)?;
        a.mov(ax, word_ptr(0x46C).es())?;
        a.set_label(&mut same)?;
        a.cmp(ax, word_ptr(0x46C).es())?;
        a.je(same)?;
        a.loop_(tick)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_loop_that_flips_a_byte_is_skipped_by_twos() {
    // Each pass changes the byte, every second one puts it back.
    let stats = compare("flip", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.xor(byte_ptr(DATA), 1)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert!(stats.proofs > 0, "{:?}", stats);
}

#[test]
fn a_loop_that_counts_is_not_skipped() {
    let stats = compare("count", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.inc(word_ptr(DATA))?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

#[test]
fn a_loop_that_counts_down_is_skipped_until_its_count_runs_out() {
    // As MS-DOS 7's IO.SYS polls the keyboard: a count down each pass,
    // whose flags POPF puts back, with something done where it reaches 0.
    let stats = compare("count_down", |a| {
        let (mut wait, mut left) = (a.create_label(), a.create_label());
        a.mov(word_ptr(DATA + 2), 3000u32)?;
        a.set_label(&mut wait)?;
        a.pushf()?;
        a.dec(word_ptr(DATA + 2))?;
        a.jnz(left)?;
        a.inc(word_ptr(DATA + 4))?;
        a.mov(word_ptr(DATA + 2), 3000u32)?;
        a.set_label(&mut left)?;
        a.popf()?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_count_compared_each_pass_is_skipped_until_it_reaches_the_value() {
    // As MS-DOS 7 does between keyboard polls: a byte compared with FFh,
    // then counted up, with flags that a CMP sets again after it.
    let stats = compare("count_up", |a| {
        let (mut wait, mut below) = (a.create_label(), a.create_label());
        a.set_label(&mut wait)?;
        a.cmp(byte_ptr(DATA + 6), 0xFF)?;
        a.jne(below)?;
        a.inc(word_ptr(DATA + 8))?;
        a.set_label(&mut below)?;
        a.inc(word_ptr(DATA + 6))?;
        a.mov(al, 0)?;
        a.cmp(al, 2)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_count_with_string_stores_each_pass_is_skipped() {
    // The loop above, with a REP STOSB up and a REP MOVSW down in each
    // pass, whose bytes aren't the counts.
    let stats = compare("count_rep", |a| {
        let (mut wait, mut below) = (a.create_label(), a.create_label());
        a.set_label(&mut wait)?;
        a.cmp(byte_ptr(DATA + 6), 0xFF)?;
        a.jne(below)?;
        a.inc(word_ptr(DATA + 8))?;
        a.set_label(&mut below)?;
        a.inc(word_ptr(DATA + 6))?;
        a.mov(di, (DATA + 0x20) as i32)?;
        a.mov(cx, 16)?;
        a.mov(al, 0x55)?;
        a.rep().stosb()?;
        a.std()?;
        a.mov(si, (DATA + 0x2E) as i32)?;
        a.mov(di, (DATA + 0x4E) as i32)?;
        a.mov(cx, 8)?;
        a.rep().movsw()?;
        a.cld()?;
        a.mov(al, 0)?;
        a.cmp(al, 2)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_count_a_string_copy_reads_is_not_skipped() {
    // A REP MOVSB that copies the count elsewhere in each pass: the copy
    // changes with it, but isn't a counting instruction.
    let stats = compare("count_rep_read", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.inc(word_ptr(DATA + 6))?;
        a.mov(si, (DATA + 6) as i32)?;
        a.mov(di, (DATA + 0x40) as i32)?;
        a.mov(cx, 2)?;
        a.rep().movsb()?;
        a.mov(al, 0)?;
        a.cmp(al, 2)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

#[test]
fn a_count_read_into_a_register_is_not_skipped() {
    let stats = compare("count_read", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.inc(word_ptr(DATA + 2))?;
        a.mov(bx, word_ptr(DATA + 2))?;
        a.and(bx, 0)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

/// Zeros from `TABLE` to `MARK`, where a word of ones ends them, and a
/// pointer to the first in `DATA + 2`.
fn zeros_to_mark(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.cld()?;
    a.mov(di, TABLE as i32)?;
    a.mov(cx, (MARK - TABLE) as i32)?;
    a.mov(al, 0)?;
    a.rep().stosb()?;
    a.mov(word_ptr(MARK), 0xFFFFu32)?;
    a.mov(word_ptr(DATA + 2), TABLE as u32)
}

/// A loop that polls the keyboard and moves the pointer in `DATA + 2` on
/// in each pass. `look` clears ZF where the loop has come to its end:
/// the loop then counts that in `DATA + 4` and starts again. What it
/// leaves in AX, BX, CX and SI is cleared in each pass. It runs with the
/// machine that skips on each core, and `wrong` says what is wrong with
/// what each skipped.
fn walk(
    test: &str,
    look: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>,
    wrong: impl Fn(&IdleStats) -> Option<&'static str>,
) {
    let body = |a: &mut CodeAssembler| {
        let (mut wait, mut on) = (a.create_label(), a.create_label());
        zeros_to_mark(a)?;
        a.set_label(&mut wait)?;
        a.inc(word_ptr(DATA + 2))?;
        look(a)?;
        a.jz(on)?;
        a.inc(word_ptr(DATA + 4))?;
        a.mov(word_ptr(DATA + 2), TABLE as u32)?;
        a.set_label(&mut on)?;
        a.xor(bx, bx)?;
        a.xor(cx, cx)?;
        a.xor(si, si)?;
        a.xor(ax, ax)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    };
    on_each_core(
        |core| compare_on(&format!("{test}_{core:?}"), core, body),
        wrong,
    );
}

/// `walk`, which must not be skipped on either core. A proof must fail for
/// `why`, so that a loop that isn't watched, or that every event cuts
/// short, doesn't pass.
fn walk_runs(
    test: &str,
    why: &'static str,
    look: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>,
) {
    walk(test, look, |stats| refused(stats, why));
}

/// What is wrong with the stats of a loop that no proof may skip and one
/// must refuse for `why`.
fn refused(stats: &IdleStats, why: &str) -> Option<&'static str> {
    if stats.proofs != 0 {
        Some("skipped")
    } else {
        (!failed_for(stats, why)).then_some("not refused for what it should be")
    }
}

/// `walk`, which must be skipped on both cores.
fn walk_skips(test: &str, look: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) {
    walk(test, look, |stats| {
        (stats.proofs == 0 || stats.skipped == 0).then_some("not skipped")
    });
}

#[test]
fn a_count_that_is_the_address_of_a_load_over_it_is_not_skipped() {
    // As Civilization II finds the end of a string (#2446): the count is
    // a pointer, and the load through it replaces the register it was in.
    walk_runs("count_address", "counter", |a| {
        a.mov(bx, word_ptr(DATA + 2))?;
        a.movsx(bx, byte_ptr(bx))?;
        a.test(bx, bx)
    });
}

#[test]
fn a_count_that_a_mov_replaces_with_what_it_points_at_is_not_skipped() {
    // As above, with an instruction the model knows.
    walk_runs("count_address_mov", "counter", |a| {
        a.mov(bx, word_ptr(DATA + 2))?;
        a.mov(bx, word_ptr(bx))?;
        a.test(bx, bx)
    });
}

#[test]
fn a_count_in_part_of_an_address_is_not_skipped() {
    // The count is in BL alone. The load replaces it and leaves BH.
    walk_runs("count_address_low", "counter", |a| {
        a.mov(bx, TABLE as u32)?;
        a.mov(byte_ptr(TABLE + 0x80), 1u32)?;
        a.mov(bl, byte_ptr(DATA + 2))?;
        a.mov(bl, byte_ptr(bx))?;
        a.test(bl, bl)
    });
}

#[test]
fn a_count_in_a_32_bit_address_is_not_skipped() {
    walk_runs("count_address_32", "counter", |a| {
        a.xor(eax, eax)?;
        a.mov(ax, word_ptr(DATA + 2))?;
        a.movzx(eax, byte_ptr(eax))?;
        a.test(al, al)
    });
}

#[test]
fn a_count_that_an_lea_moves_on_over_itself_is_not_skipped() {
    walk_runs("count_address_lea", "counter", |a| {
        a.mov(bx, word_ptr(DATA + 2))?;
        a.lea(bx, word_ptr(bx + 1))?;
        a.mov(al, byte_ptr(bx))?;
        a.test(al, al)
    });
}

#[test]
fn a_count_that_a_movzx_extends_over_itself_is_not_skipped() {
    // The count is in BL, and BX is replaced with it. Bit 7 is set at
    // every 128th count, which starts the count again.
    walk_runs("count_movzx", "counter", |a| {
        a.mov(bl, byte_ptr(DATA + 2))?;
        a.movzx(bx, bl)?;
        a.test(bx, 0x80)
    });
}

#[test]
fn a_count_compared_with_what_it_points_at_is_not_skipped() {
    // BX is an operand of the CMP, which the model follows, and the
    // address of the other one. Only the word of ones is above it.
    walk_runs("count_operand_address", "counter", |a| {
        let mut end = a.create_label();
        a.mov(cx, 0)?;
        a.mov(bx, word_ptr(DATA + 2))?;
        a.cmp(bx, word_ptr(bx))?;
        a.jae(end)?;
        a.mov(cx, 1)?;
        a.set_label(&mut end)?;
        a.test(cx, cx)
    });
}

#[test]
fn a_count_that_xlat_looks_up_is_not_skipped() {
    walk_runs("count_xlat", "counter", |a| {
        a.mov(bx, TABLE as u32)?;
        a.mov(byte_ptr(TABLE + 0x80), 1u32)?;
        a.mov(al, byte_ptr(DATA + 2))?;
        a.db(&[0xD7])?; // xlat
        a.test(al, al)
    });
}

#[test]
fn a_count_a_string_load_reads_from_is_not_skipped() {
    walk_runs("count_lods", "counter", |a| {
        a.mov(si, word_ptr(DATA + 2))?;
        a.lodsb()?;
        a.test(al, al)
    });
}

#[test]
fn a_bit_test_that_reaches_a_count_past_its_operand_is_not_skipped() {
    // Bit 26 from DATA is bit 10 of the count in DATA + 2, which is clear
    // in TABLE's address.
    walk_runs("count_bit", "count", |a| {
        a.mov(cx, 26)?;
        a.bt(word_ptr(DATA), cx)?;
        a.mov(cx, 0)?;
        a.rcl(cx, 1)?;
        a.test(cx, cx)
    });
}

#[test]
fn a_count_that_is_the_constant_of_an_instruction_is_not_skipped() {
    // A MOV AX whose constant the loop counts up, and a RET. The loop
    // compares AX and clears it, so nothing at the end of a pass shows
    // that the count was read. Proofs run on the interpreter with either
    // core. Normal alone keeps the recompiler's handling of patched code
    // out of this test.
    const PATCHED: u64 = DATA + 0x20;
    let body = |a: &mut CodeAssembler| {
        let (mut wait, mut on) = (a.create_label(), a.create_label());
        a.mov(byte_ptr(PATCHED), 0xB8u32)?;
        a.mov(word_ptr(PATCHED + 1), 0u32)?;
        a.mov(byte_ptr(PATCHED + 3), 0xC3u32)?;
        a.set_label(&mut wait)?;
        a.inc(word_ptr(PATCHED + 1))?;
        a.mov(bx, PATCHED as u32)?;
        a.call(bx)?;
        a.cmp(ax, 0x1000)?;
        a.jne(on)?;
        a.inc(word_ptr(DATA + 4))?;
        a.set_label(&mut on)?;
        a.xor(ax, ax)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    };
    match compare_on("count_code", CoreMode::Normal, body) {
        Ok(stats) => assert_eq!(refused(&stats, "count code"), None, "{stats:?}"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn a_count_compared_beside_a_load_it_does_not_address_is_skipped() {
    // The load over its own address register reads the same byte in each
    // pass.
    walk_skips("count_beside_load", |a| {
        a.mov(bx, TABLE as u32)?;
        a.movsx(bx, byte_ptr(bx))?;
        a.mov(bx, word_ptr(DATA + 2))?;
        a.mov(cx, 0)?;
        a.cmp(bx, MARK as i32)?;
        a.rcl(cx, 1)?;
        a.xor(cx, 1)?;
        a.test(cx, cx)
    });
}

#[test]
fn a_count_masked_and_compared_is_skipped() {
    walk_skips("count_masked", |a| {
        a.mov(bx, word_ptr(DATA + 2))?;
        a.and(bx, 0x0800)?;
        a.test(bx, bx)
    });
}

#[test]
fn a_bit_test_of_its_own_operand_beside_a_count_is_skipped() {
    walk_skips("count_beside_bit", |a| {
        a.mov(cx, 3)?;
        a.bt(word_ptr(TABLE), cx)?;
        a.mov(bx, word_ptr(DATA + 2))?;
        a.and(bx, 0x0800)?;
        a.test(bx, bx)
    });
}

/// Where the protected-mode loops count their passes, and the mark that
/// ends them.
const PM_COUNT: u32 = pmrig::DATA;
const PM_MARK: u32 = pmrig::DATA + 4;

/// Where they go once the mark is set: a jump to itself, away from the
/// loops' own code, so that its proofs aren't taken for theirs.
const PM_AFTER: u32 = pmrig::RING3 + 0x1000;

/// Load the jump at `PM_AFTER`.
fn load_pm_after(rig: &mut pmrig::Rig) {
    let code = pmrig::asm32(PM_AFTER, |a| {
        let mut stay = a.create_label();
        a.set_label(&mut stay)?;
        a.jmp(stay)
    });
    rig.load(PM_AFTER, &code);
}

/// Load a loop at level 3 that counts its passes in `PM_COUNT`, makes the
/// far call `call` in each, and ends once `PM_MARK` isn't 0. `routine` is
/// what the call reaches, at `HANDLERS`.
///
/// The loop polls nothing. 64 reads of the VGA's status right before it
/// arm it (`STATUS_POLLS` in `idle`), so that a proof of it doesn't depend
/// on where timer events find the CPU. Port reads at level 3 need IOPL 3.
fn pm_wait(
    rig: &mut pmrig::Rig,
    call: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>,
    routine: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>,
) {
    let code = pmrig::asm32(pmrig::HANDLERS, routine);
    rig.load(pmrig::HANDLERS, &code);
    rig.ring3(|a| {
        a.mov(ax, pmrig::DATA32_R3 as u32)?;
        a.mov(ds, ax)?;
        a.mov(es, ax)?;
        a.mov(dx, 0x3DA)?;
        for _ in 0..64 {
            a.in_(al, dx)?;
        }
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.inc(dword_ptr(PM_COUNT))?;
        call(a)?;
        a.cmp(dword_ptr(PM_MARK), 0)?;
        a.je(wait)?;
        a.mov(eax, PM_AFTER)?;
        a.jmp(eax)
    });
    load_pm_after(rig);
    load_to_ring3(rig);
}

/// Load the code that goes to level 3 (`to_ring3`).
fn load_to_ring3(rig: &mut pmrig::Rig) {
    let code = pmrig::asm32(pmrig::CODE, to_ring3);
    rig.load(pmrig::CODE, &code);
}

/// Code that goes to level 3, as `pmrig::to_ring3` does, but with IOPL 3.
fn to_ring3(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.push(pmrig::DATA32_R3 as u32)?;
    a.push(pmrig::STACK3_TOP)?;
    a.pushfd()?;
    a.or(dword_ptr(esp), 0x3000u32)?;
    a.push(pmrig::CODE32_R3 as u32)?;
    a.push(pmrig::RING3)?;
    a.iretd()
}

/// Run the protected-mode program `setup` loads on a machine that skips,
/// on `core`, and on one that doesn't, on the interpreter. It has to set
/// the mark if `ends`, and not if not. Returns what the skipping one
/// skipped, or what went wrong.
fn compare_pm(
    core: CoreMode,
    ends: bool,
    setup: impl Fn(&mut pmrig::Rig),
) -> Result<IdleStats, String> {
    let at = NaiveDate::from_ymd_opt(1995, 4, 11)
        .unwrap()
        .and_hms_opt(12, 34, 56)
        .unwrap();
    rust_dos::hosttime::fix(Some(at));
    let machine = |core, skip| {
        let mut rig = pmrig::Rig::new();
        rig.cpu.core = core;
        rig.cpu.bus.observe.enabled = skip;
        setup(&mut rig);
        rig.enter_pm();
        rig
    };
    let mut a = machine(CoreMode::Normal, false);
    let mut b = machine(core, true);
    let run = lockstep(&mut a.cpu, &mut b.cpu, BATCHES, 100_000, |_, _| {});
    let stats = b.cpu.bus.observe.stats;
    if let Err(e) = run {
        return Err(format!("{e}\n  {stats:?}"));
    }
    if (a.read32(PM_MARK) != 0) != ends {
        return Err(format!(
            "the loop should end: {ends}; passes: {}\n  {stats:?}",
            a.read32(PM_COUNT)
        ));
    }
    Ok(stats)
}

/// Whether a proof at a head in the loop of `pm_wait`, or in its routine,
/// came to a result: it skipped passes, or it failed. (One that an event
/// cut short did neither. `proofs` counts only those that skipped, so a
/// loop that is rightly not skipped has none.)
fn pm_wait_tried(stats: &IdleStats) -> bool {
    stats
        .heads
        .iter()
        .any(|h| h.pe && h.eip != PM_AFTER && h.proofs + h.failures > 0)
}

/// Whether a proof failed for `why`. A head keeps only its last failure,
/// which can be another one.
fn failed_for(stats: &IdleStats, why: &str) -> bool {
    stats.failed_by.iter().any(|&(w, n)| w == why && n > 0)
}

#[test]
fn a_count_passed_through_a_call_gate_is_not_skipped_past_its_limit() {
    // The CPU copies the gate's parameter, the count, to the level 0
    // stack. The routine takes it from there, writes over the copy, and
    // sets the mark once the count is at the limit. Nothing at the end of
    // a pass shows that the count was read, so skipping past the limit
    // would set the mark too late.
    //
    // A pass has 13 instructions, so the limit comes after about a third
    // of the instructions run.
    const LIMIT: u32 = 1_000_000;
    let setup = |rig: &mut pmrig::Rig| {
        let gate = pmrig::gate_desc(pmrig::CODE32, pmrig::HANDLERS, pmrig::CALL_GATE32, 3, 1);
        rig.set_gdt(pmrig::FREE, gate);
        pm_wait(
            rig,
            |a| {
                a.mov(eax, dword_ptr(PM_COUNT))?;
                a.push(eax)?;
                a.xor(eax, eax)?;
                a.call_far(pmrig::FREE | 3, 0)
            },
            |a| {
                let mut below = a.create_label();
                // EIP and CS are below the parameter.
                a.mov(ebx, dword_ptr(esp + 8))?;
                a.mov(dword_ptr(esp + 8), 0u32)?;
                a.cmp(ebx, LIMIT)?;
                a.jb(below)?;
                a.mov(dword_ptr(PM_MARK), 1u32)?;
                a.set_label(&mut below)?;
                a.xor(ebx, ebx)?;
                a.retf_1(4)
            },
        );
    };
    on_each_core(
        |core| compare_pm(core, true, setup),
        |stats| {
            if !pm_wait_tried(stats) {
                Some("no proof came to a result")
            } else {
                (!failed_for(stats, "cpu read")).then_some("not refused for the parameter")
            }
        },
    );
}

/// A loop of `pm_wait` whose call to `selector` passes nothing, which must
/// be skipped on both cores.
fn pm_wait_skips(selector: u16, offset: u32, setup: impl Fn(&mut pmrig::Rig)) {
    let setup = |rig: &mut pmrig::Rig| {
        setup(rig);
        pm_wait(
            rig,
            |a| a.call_far(selector, offset),
            |a| {
                a.xor(ebx, ebx)?;
                a.retf()
            },
        );
    };
    on_each_core(
        |core| compare_pm(core, false, setup),
        |stats| {
            if !pm_wait_tried(stats) {
                Some("no proof came to a result")
            } else {
                (stats.proofs == 0 || stats.skipped == 0).then_some("not skipped")
            }
        },
    );
}

#[test]
fn a_count_beside_a_far_call_within_a_level_is_skipped() {
    pm_wait_skips(pmrig::CODE32_R3, pmrig::HANDLERS, |_| {});
}

#[test]
fn a_count_beside_a_call_gate_without_parameters_is_skipped() {
    pm_wait_skips(pmrig::FREE | 3, 0, |rig| {
        let gate = pmrig::gate_desc(pmrig::CODE32, pmrig::HANDLERS, pmrig::CALL_GATE32, 3, 0);
        rig.set_gdt(pmrig::FREE, gate);
    });
}

/// The count at which the loops below set the mark, as in the test of the
/// call gate's parameter.
const PM_LIMIT: u32 = 1_000_000;

/// Compare `program`, a loop that passes a value the CPU reads where the
/// instruction doesn't name it, on both cores. With true it passes what
/// changes from pass to pass, and sets the mark in the end: a proof must
/// fail for `why`. With false it passes the same value in each pass, and
/// must be skipped.
fn leak_and_control(leaks: bool, why: &str, program: impl Fn(&mut pmrig::Rig, bool)) {
    on_each_core(
        |core| compare_pm(core, leaks, |rig| program(rig, leaks)),
        |stats| leak_result(stats, leaks, why),
    );
}

/// What in `stats` breaks the rules that `leak_and_control` gives.
fn leak_result(stats: &IdleStats, leaks: bool, why: &str) -> Option<&'static str> {
    if !pm_wait_tried(stats) {
        Some("no proof came to a result")
    } else if leaks {
        (!failed_for(stats, why)).then_some("not refused for what the CPU reads")
    } else {
        (stats.proofs == 0 || stats.skipped == 0).then_some("not skipped")
    }
}

/// The routine of a call gate without parameters puts the count (or 5)
/// where its RETF to the outer level takes ESP from, beyond CS:EIP. The
/// loop compares ESP with the limit and puts it back.
fn count_in_an_outer_esp(rig: &mut pmrig::Rig, leaks: bool) {
    let gate = pmrig::gate_desc(pmrig::CODE32, pmrig::HANDLERS, pmrig::CALL_GATE32, 3, 0);
    rig.set_gdt(pmrig::FREE, gate);
    pm_wait(
        rig,
        |a| {
            let mut below = a.create_label();
            a.call_far(pmrig::FREE | 3, 0)?;
            a.mov(ebx, esp)?;
            a.mov(esp, pmrig::STACK3_TOP)?;
            a.cmp(ebx, PM_LIMIT)?;
            a.jb(below)?;
            a.mov(dword_ptr(PM_MARK), 1u32)?;
            a.set_label(&mut below)?;
            a.xor(ebx, ebx)
        },
        |a| {
            if leaks {
                a.mov(eax, dword_ptr(PM_COUNT))?;
            } else {
                a.mov(eax, 5u32)?;
            }
            // EIP and CS are below ESP.
            a.mov(dword_ptr(esp + 8), eax)?;
            a.xor(eax, eax)?;
            a.retf()
        },
    );
}

#[test]
fn a_count_returned_to_as_an_outer_esp_is_not_skipped_past_its_limit() {
    leak_and_control(true, "cpu read", count_in_an_outer_esp);
}

#[test]
fn a_count_beside_a_return_to_an_outer_level_is_skipped() {
    leak_and_control(false, "cpu read", count_in_an_outer_esp);
}

/// A far call to another task saves EAX, the count (or 5), in the calling
/// task's TSS. The other task takes it from there, writes over it, compares
/// it with the limit, and goes back with IRET.
fn count_in_a_task_state(rig: &mut pmrig::Rig, leaks: bool) {
    use pmrig::{CODE32, DATA32, FREE, HANDLERS, TSS, TSS2};
    // Where the calling task's EAX is saved.
    const SAVED_EAX: u32 = TSS + 0x28;
    rig.set_gdt(FREE, pmrig::sys_desc(TSS2, 0x67, pmrig::TSS32, 0));
    rig.write32(TSS2 + 0x20, HANDLERS); // EIP
    rig.write32(TSS2 + 0x24, 0x0002); // EFLAGS
    rig.write32(TSS2 + 0x38, pmrig::STACK0_TOP - 0x1000); // ESP
    let selectors = [DATA32, CODE32, DATA32, DATA32, DATA32, DATA32];
    for (i, selector) in selectors.into_iter().enumerate() {
        rig.write32(TSS2 + 0x48 + 4 * i as u32, selector as u32);
    }
    let code = pmrig::asm32(HANDLERS, |a| {
        let (mut start, mut below) = (a.create_label(), a.create_label());
        a.set_label(&mut start)?;
        a.mov(ebx, dword_ptr(SAVED_EAX))?;
        a.mov(dword_ptr(SAVED_EAX), 0u32)?;
        a.cmp(ebx, PM_LIMIT)?;
        a.jb(below)?;
        a.mov(dword_ptr(PM_MARK), 1u32)?;
        a.set_label(&mut below)?;
        a.xor(eax, eax)?;
        a.xor(ebx, ebx)?;
        a.iretd()?;
        // The next call goes on here.
        a.jmp(start)
    });
    rig.load(HANDLERS, &code);
    let code = pmrig::asm32(pmrig::CODE, |a| {
        // Arms the loop, as in `pm_wait`.
        a.mov(dx, 0x3DA)?;
        for _ in 0..64 {
            a.in_(al, dx)?;
        }
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.inc(dword_ptr(PM_COUNT))?;
        // The flags are saved too, so they can't come from the count.
        a.xor(ecx, ecx)?;
        if leaks {
            a.mov(eax, dword_ptr(PM_COUNT))?;
        } else {
            a.mov(eax, 5u32)?;
        }
        a.call_far(FREE, 0)?;
        a.cmp(dword_ptr(PM_MARK), 0)?;
        a.je(wait)?;
        a.mov(eax, PM_AFTER)?;
        a.jmp(eax)
    });
    rig.load(pmrig::CODE, &code);
    load_pm_after(rig);
}

/// Compare the loop above on both cores. A task switch ends every proof,
/// whatever the switch saves, so none of its passes may be skipped.
fn ends_at_a_task_switch(leaks: bool) {
    on_each_core(
        |core| compare_pm(core, leaks, |rig| count_in_a_task_state(rig, leaks)),
        |stats| {
            let skipped = |h: &HeadStats| h.pe && h.eip != PM_AFTER && h.proofs > 0;
            if !pm_wait_tried(stats) {
                Some("no proof came to a result")
            } else if stats.heads.iter().any(skipped) || !leaks && stats.skipped > 0 {
                // With the leak, the jump at `PM_AFTER` may be skipped.
                Some("skipped")
            } else {
                (!failed_for(stats, "task switch")).then_some("not ended by the task switch")
            }
        },
    );
}

#[test]
fn a_count_saved_by_a_task_switch_is_not_skipped_past_its_limit() {
    ends_at_a_task_switch(true);
}

#[test]
fn a_count_beside_a_task_switch_is_not_skipped() {
    ends_at_a_task_switch(false);
}

/// A loop that counts its passes in the low word of a segment's base in a
/// second GDT (or, without the leak, in plain RAM). Each pass loads that
/// GDT, loads FS from it, loads the first GDT again, reads a byte through
/// FS, and gives FS its old segment back. Only one base finds a byte that
/// isn't 0, which sets the mark. At the loop's head, the second GDT is
/// never the one loaded.
fn count_in_another_gdt(rig: &mut pmrig::Rig, leaks: bool) {
    use pmrig::{DATA_R0, DATA32, FREE, G32, GDT};
    const GDT2: u32 = 0x3000;
    const BYTES: u32 = pmrig::DATA + 0x100;
    // What LGDT loads: the second GDT, then the first.
    const TABLES: u32 = pmrig::DATA + 0x10;
    for (i, table) in [GDT2, GDT].into_iter().enumerate() {
        let at = TABLES + 8 * i as u32;
        rig.write16(at, 0x07FF);
        rig.write32(at + 2, table);
    }
    let free = pmrig::seg_desc(0, 0xFFFFF, DATA_R0, G32);
    rig.write32(GDT2 + FREE as u32, free as u32);
    rig.write32(GDT2 + FREE as u32 + 4, (free >> 32) as u32);
    rig.write32(BYTES + 0x8000, 1);
    let kept = if leaks {
        GDT2 + FREE as u32 + 2
    } else {
        pmrig::DATA + 8
    };
    let code = pmrig::asm32(pmrig::CODE, |a| {
        let (mut wait, mut on) = (a.create_label(), a.create_label());
        // Arms the loop, as in `pm_wait`.
        a.mov(dx, 0x3DA)?;
        for _ in 0..64 {
            a.in_(al, dx)?;
        }
        a.set_label(&mut wait)?;
        a.inc(word_ptr(kept))?;
        a.lgdt(ptr(TABLES))?;
        a.mov(cx, FREE as u32)?;
        a.mov(fs, cx)?;
        a.lgdt(ptr(TABLES + 8))?;
        a.mov(bl, byte_ptr(BYTES).fs())?;
        a.mov(cx, DATA32 as u32)?;
        a.mov(fs, cx)?;
        a.test(bl, bl)?;
        a.jz(on)?;
        a.mov(dword_ptr(PM_MARK), 1u32)?;
        a.inc(dword_ptr(PM_COUNT))?;
        a.set_label(&mut on)?;
        a.xor(ebx, ebx)?;
        a.jmp(wait)
    });
    rig.load(pmrig::CODE, &code);
}

/// Compare the loop above as `leak_and_control` does, but on Normal alone.
/// On the recompiler, the loop can stay in translated code until its next
/// block wouldn't fit before an event. The first proof can then start just
/// before that event, which cuts it. Whether a later one starts depends on
/// where events find the CPU.
fn another_gdt_on_normal(leaks: bool) {
    let setup = |rig: &mut pmrig::Rig| count_in_another_gdt(rig, leaks);
    match compare_pm(CoreMode::Normal, leaks, setup) {
        Ok(stats) => {
            let wrong = leak_result(&stats, leaks, "count table");
            assert_eq!(wrong, None, "{stats:?}");
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn a_count_in_a_descriptor_of_a_gdt_loaded_for_part_of_a_pass_is_not_skipped() {
    // `PM_COUNT` counts the passes that find the byte, so any of them
    // that is skipped shows.
    another_gdt_on_normal(true);
}

#[test]
fn a_count_beside_a_gdt_loaded_for_part_of_a_pass_is_skipped() {
    another_gdt_on_normal(false);
}

/// A loop of `pm_wait` that compares its count with a limit in RAM, and
/// sets the mark once the count reaches it. The limit is the same in each
/// pass. It is in an unused descriptor of the GDT, after the gate's, or
/// outside all the tables.
///
/// The loop must be skipped on both cores, and must end as on the machine
/// that doesn't skip. The jump at `PM_AFTER` may be skipped too, so only a
/// skip at another head counts.
///
/// Each pass also calls a gate to level 0, without parameters. On the
/// recompiler, translated code stops at that change of level. The reads
/// that arm the loop can then start a proof of it, wherever events find
/// the CPU.
fn limit_in_ram_skips(in_table: bool) {
    let limit = if in_table {
        pmrig::GDT + pmrig::FREE as u32 + 8
    } else {
        pmrig::DATA + 8
    };
    let setup = |rig: &mut pmrig::Rig| {
        let gate = pmrig::gate_desc(pmrig::CODE32, pmrig::HANDLERS, pmrig::CALL_GATE32, 3, 0);
        rig.set_gdt(pmrig::FREE, gate);
        rig.write32(limit, PM_LIMIT);
        pm_wait(
            rig,
            |a| {
                let mut below = a.create_label();
                // The flags at the call can't come from the count.
                a.xor(eax, eax)?;
                a.call_far(pmrig::FREE | 3, 0)?;
                a.mov(eax, dword_ptr(PM_COUNT))?;
                a.cmp(eax, dword_ptr(limit))?;
                a.jb(below)?;
                a.mov(dword_ptr(PM_MARK), 1u32)?;
                a.set_label(&mut below)?;
                a.xor(eax, eax)
            },
            |a| {
                a.xor(ebx, ebx)?;
                a.retf()
            },
        );
    };
    on_each_core(
        |core| compare_pm(core, true, setup),
        |stats| {
            let skipped = |h: &HeadStats| h.pe && h.eip != PM_AFTER && h.proofs > 0;
            if !pm_wait_tried(stats) {
                Some("no proof came to a result")
            } else {
                (!stats.heads.iter().any(skipped)).then_some("not skipped")
            }
        },
    );
}

#[test]
fn a_count_compared_with_a_limit_in_a_table_is_skipped() {
    // The limit is in the GDT. It isn't a value that the proof follows, so
    // the CPU's reads of the table pass on nothing of the count. This
    // shows nothing about followed values in a table.
    limit_in_ram_skips(true);
}

#[test]
fn a_count_compared_with_a_limit_in_plain_ram_is_skipped() {
    // The control for the test above, with the limit outside all the
    // tables. It shows that the rest of the loop can be skipped, and
    // nothing about the check of the tables.
    limit_in_ram_skips(false);
}

#[test]
fn a_count_in_a_descriptor_for_part_of_a_pass_is_not_skipped() {
    // Each pass puts the count's low word in the base of a level 3 data
    // segment, loads FS with that segment, and puts 0 back before it reads
    // a byte through FS. Only one base finds a byte that isn't 0, which
    // sets the mark. In a pass from the loop's start, the count is gone
    // from the descriptor by the end, so a check of only the bytes that
    // still hold a count would miss it. A pass from after the first write
    // and before FS is loaded ends with the count there, and such a check
    // would refuse it for "count table" too. From the second write until
    // FS gets its old segment back, FS has another base in each pass, so
    // no pass from there is recorded. The reasons that proofs failed count
    // for the whole run, so they don't show where a pass started. Of the
    // protected-mode heads with a slot in the stats, only `PM_AFTER` may
    // skip any pass.
    //
    // The gate to level 0 is called as in `limit_in_ram_skips`.
    use pmrig::{CALL_GATE32, CODE32, DATA_R3, DATA32_R3, FREE, G32, GDT, HANDLERS};
    const BYTES: u32 = pmrig::DATA + 0x100;
    const BASE: u32 = GDT + FREE as u32 + 2;
    const GATE: u16 = FREE + 8;
    let setup = |rig: &mut pmrig::Rig| {
        // Its accessed bit is set already.
        rig.set_gdt(FREE, pmrig::seg_desc(0, 0xFFFFF, DATA_R3 | 1, G32));
        rig.set_gdt(GATE, pmrig::gate_desc(CODE32, HANDLERS, CALL_GATE32, 3, 0));
        rig.write32(BYTES + 0x8000, 1);
        pm_wait(
            rig,
            |a| {
                let mut on = a.create_label();
                a.xor(eax, eax)?;
                a.call_far(GATE | 3, 0)?;
                a.mov(ax, word_ptr(PM_COUNT))?;
                a.mov(word_ptr(BASE), ax)?;
                a.mov(cx, (FREE | 3) as u32)?;
                a.mov(fs, cx)?;
                a.mov(word_ptr(BASE), 0u32)?;
                a.mov(bl, byte_ptr(BYTES).fs())?;
                a.mov(cx, DATA32_R3 as u32)?;
                a.mov(fs, cx)?;
                a.xor(eax, eax)?;
                a.test(bl, bl)?;
                a.jz(on)?;
                a.mov(dword_ptr(PM_MARK), 1u32)?;
                a.set_label(&mut on)?;
                a.xor(ebx, ebx)
            },
            |a| {
                a.xor(ebx, ebx)?;
                a.retf()
            },
        );
    };
    on_each_core(
        |core| compare_pm(core, true, setup),
        |stats| {
            let skipped = |h: &HeadStats| h.pe && h.eip != PM_AFTER && h.proofs > 0;
            if stats.heads.iter().any(skipped) {
                Some("skipped")
            } else {
                leak_result(stats, true, "count table")
            }
        },
    );
}

#[test]
fn a_loop_that_counts_in_an_xmm_register_is_not_skipped() {
    // No general register, flag or byte of RAM shows the count, only
    // XMM0. The loop adds 1 to it until it is at the limit.
    const ONE: u32 = pmrig::DATA + 8;
    const LIMIT: u32 = pmrig::DATA + 12;
    let setup = |rig: &mut pmrig::Rig| {
        rig.cpu.model = CpuModel::PentiumIII;
        rig.write32(ONE, 1f32.to_bits());
        rig.write32(LIMIT, 1_000_000f32.to_bits());
        let code = pmrig::asm32(pmrig::CODE, |a| {
            let mut wait = a.create_label();
            a.mov(eax, cr4)?;
            a.or(eax, 0x200)?; // OSFXSR
            a.mov(cr4, eax)?;
            a.xorps(xmm0, xmm0)?;
            // Arms the loop, as in `pm_wait`.
            a.mov(dx, 0x3DA)?;
            for _ in 0..64 {
                a.in_(al, dx)?;
            }
            a.set_label(&mut wait)?;
            a.addss(xmm0, dword_ptr(ONE))?;
            a.comiss(xmm0, dword_ptr(LIMIT))?;
            a.jb(wait)?;
            a.mov(dword_ptr(PM_MARK), 1u32)?;
            a.mov(eax, PM_AFTER)?;
            a.jmp(eax)
        });
        rig.load(pmrig::CODE, &code);
        load_pm_after(rig);
    };
    on_each_core(
        |core| compare_pm(core, true, setup),
        |stats| {
            let skipped = |h: &HeadStats| h.pe && h.eip != PM_AFTER && h.proofs > 0;
            if !pm_wait_tried(stats) {
                Some("no proof came to a result")
            } else {
                stats.heads.iter().any(skipped).then_some("skipped")
            }
        },
    );
}

/// A loop that reads the PIT's count and keeps its high byte in the low
/// byte of a segment's base in the GDT (or, without the leak, in plain
/// RAM). It loads FS with that segment, reads a byte through it, and gives
/// FS its old segment back. Only one base finds a byte that isn't 0, which
/// sets the mark. The 64 latches that arm it are the loop's own.
fn time_in_a_descriptor(rig: &mut pmrig::Rig, leaks: bool) {
    use pmrig::{DATA_R0, DATA32, FREE, G32, GDT};
    const BYTES: u32 = pmrig::DATA + 0x100;
    rig.set_gdt(FREE, pmrig::seg_desc(0, 0xFFFFF, DATA_R0, G32));
    rig.write32(BYTES + 0x80, 1);
    let kept = if leaks {
        GDT + FREE as u32 + 2
    } else {
        pmrig::DATA + 8
    };
    let code = pmrig::asm32(pmrig::CODE, |a| {
        let (mut wait, mut on) = (a.create_label(), a.create_label());
        pit(a, 0)?;
        a.set_label(&mut wait)?;
        a.xor(al, al)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.in_(al, 0x40)?;
        a.mov(byte_ptr(kept), al)?;
        a.mov(cx, FREE as u32)?;
        a.mov(fs, cx)?;
        a.mov(bl, byte_ptr(BYTES).fs())?;
        a.mov(cx, DATA32 as u32)?;
        a.mov(fs, cx)?;
        a.test(bl, bl)?;
        a.jz(on)?;
        a.mov(dword_ptr(PM_MARK), 1u32)?;
        a.inc(dword_ptr(PM_COUNT))?;
        a.set_label(&mut on)?;
        a.xor(ebx, ebx)?;
        a.jmp(wait)
    });
    rig.load(pmrig::CODE, &code);
}

#[test]
fn a_pit_count_in_a_descriptor_is_not_skipped_past_what_it_finds() {
    // `PM_COUNT` counts the passes that find the byte, so any of them
    // that is skipped shows.
    leak_and_control(true, "time table", time_in_a_descriptor);
}

#[test]
fn a_pit_count_beside_a_segment_load_is_skipped() {
    leak_and_control(false, "time table", time_in_a_descriptor);
}

/// The OUT that latches the PIT's count in the loop below, its first
/// instruction.
const PM_LATCH: u32 = pmrig::RING3 + 0x100;

/// A loop at level 3 that reads the PIT's count, keeps its high byte in
/// plain RAM, and passes that byte (or 5) through a call gate, which
/// copies it to the level 0 stack. The routine takes it from there, writes
/// over the copy, and compares it with 80h: if they are the same, it sets
/// the mark and counts the pass. The 64 latches that arm the loop are its
/// own.
fn time_through_a_call_gate(rig: &mut pmrig::Rig, leaks: bool) {
    use pmrig::{CALL_GATE32, CODE32, DATA32_R3, FREE, HANDLERS};
    rig.set_gdt(FREE, pmrig::gate_desc(CODE32, HANDLERS, CALL_GATE32, 3, 1));
    let code = pmrig::asm32(HANDLERS, |a| {
        let mut on = a.create_label();
        // EIP and CS are below the parameter.
        a.mov(ebx, dword_ptr(esp + 8))?;
        a.mov(dword_ptr(esp + 8), 0u32)?;
        a.cmp(ebx, 0x80)?;
        a.jne(on)?;
        a.mov(dword_ptr(PM_MARK), 1u32)?;
        a.inc(dword_ptr(PM_COUNT))?;
        a.set_label(&mut on)?;
        a.xor(ebx, ebx)?;
        a.retf_1(4)
    });
    rig.load(HANDLERS, &code);
    rig.ring3(|a| {
        a.mov(ax, DATA32_R3 as u32)?;
        a.mov(ds, ax)?;
        a.mov(es, ax)?;
        pit(a, 0)?;
        a.mov(ecx, PM_LATCH)?;
        a.xor(eax, eax)?;
        a.jmp(ecx)
    });
    let code = pmrig::asm32(PM_LATCH, |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.in_(al, 0x40)?;
        a.mov(byte_ptr(pmrig::DATA + 8), al)?;
        if leaks {
            a.push(eax)?;
        } else {
            a.push(5u32)?;
        }
        a.xor(eax, eax)?;
        a.call_far(FREE | 3, 0)?;
        a.jmp(wait)
    });
    rig.load(PM_LATCH, &code);
    load_to_ring3(rig);
}

/// As `leak_and_control`, for the loop above, whose result has to be a
/// time proof's. A time proof's head is the OUT that latches the count.
/// Any other proof there becomes a time proof at that OUT, so only a time
/// proof can come to a result at it.
fn time_leak_and_control(leaks: bool) {
    let latch = |h: &&HeadStats| {
        h.pe && (h.cs, h.eip) == (pmrig::CODE32_R3, PM_LATCH) && h.proofs + h.failures > 0
    };
    on_each_core(
        |core| compare_pm(core, leaks, |rig| time_through_a_call_gate(rig, leaks)),
        |stats| match stats.heads.iter().find(latch) {
            None => Some("no time proof came to a result"),
            Some(_) if leaks => {
                (!failed_for(stats, "time cpu read")).then_some("not refused for the parameter")
            }
            Some(h) => (h.proofs == 0 || stats.skipped == 0).then_some("not skipped"),
        },
    );
}

#[test]
fn a_pit_count_passed_through_a_call_gate_is_not_skipped_past_what_it_finds() {
    // `PM_COUNT` counts the passes that find the byte, so any of them
    // that is skipped shows.
    time_leak_and_control(true);
}

#[test]
fn a_pit_count_beside_a_call_gate_with_a_parameter_is_skipped() {
    time_leak_and_control(false);
}

/// Where `map_pages` puts its page directory, and its page table.
const PAGE_DIRECTORY: u32 = 0x80000;
const PAGE_TABLE: u32 = 0x81000;

/// The low byte of a page table entry that level 3 may read and write,
/// with its dirty bit set and its accessed bit clear.
const NOT_ACCESSED: u32 = 0x47;

/// Load page tables that map the first 4 MB to itself, open to level 3.
/// Their accessed and dirty bits are set already, so the CPU changes only
/// the entries whose bits a program clears.
fn map_pages(rig: &mut pmrig::Rig) {
    rig.write32(PAGE_DIRECTORY, PAGE_TABLE | 0x27);
    for page in 0..1024 {
        rig.write32(PAGE_TABLE + 4 * page, page << 12 | 0x67);
    }
}

/// Code that turns paging on, with the tables of `map_pages`.
fn enable_paging(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.mov(eax, PAGE_DIRECTORY)?;
    a.mov(cr3, eax)?;
    a.mov(eax, cr0)?;
    a.or(eax, 0x8000_0000u32)?;
    a.mov(cr0, eax)
}

/// A loop of `pm_wait` with paging on, whose call gate's routine puts bits
/// 17 to 19 of the count (or of a doubleword that stays 0) in the three
/// bits of a page table entry that the CPU ignores. The entry is page 0's,
/// where the GDT is (the IDT and the TSS are in other pages), and the
/// routine clears its accessed bit first. It then flushes the TLB and
/// loads FS. To read the descriptor, the CPU walks the page tables and
/// sets that bit, which writes the whole entry back.
///
/// The routine copies the bits from the entry to RAM: to an unused
/// descriptor of the GDT, after the gate's, or outside all the tables. It
/// compares the copy with 0 that the proof follows (a byte of the count,
/// ANDed with 0), sets the mark if they differ, and puts 0 back in the
/// copy and in the entry's bits.
///
/// A pass has 25 instructions, so the bits come after about 3.3 million.
fn count_in_a_page_entry(rig: &mut pmrig::Rig, in_table: bool, leaks: bool) {
    use pmrig::{CALL_GATE32, CODE32, DATA, DATA32_R3, FREE, GDT, HANDLERS};
    let copy = if in_table {
        GDT + FREE as u32 + 8
    } else {
        DATA + 8
    };
    let bits = if leaks { PM_COUNT + 2 } else { DATA + 16 };
    rig.set_gdt(FREE, pmrig::gate_desc(CODE32, HANDLERS, CALL_GATE32, 3, 0));
    map_pages(rig);
    pm_wait(
        rig,
        |a| {
            // The flags at the call can't come from the count.
            a.xor(eax, eax)?;
            a.call_far(FREE | 3, 0)
        },
        |a| {
            let mut same = a.create_label();
            a.mov(byte_ptr(PAGE_TABLE), NOT_ACCESSED)?;
            a.mov(al, byte_ptr(bits))?;
            a.and(al, 0x0E)?;
            a.mov(byte_ptr(PAGE_TABLE + 1), al)?;
            a.mov(eax, cr3)?;
            a.mov(cr3, eax)?;
            // A level 3 segment, which FS keeps across the RETF.
            a.mov(cx, DATA32_R3 as u32)?;
            a.mov(fs, cx)?;
            a.mov(al, byte_ptr(PAGE_TABLE + 1))?;
            a.mov(byte_ptr(copy), al)?;
            a.mov(bl, byte_ptr(PM_COUNT))?;
            a.and(bl, 0)?;
            a.cmp(bl, byte_ptr(copy))?;
            a.je(same)?;
            a.mov(dword_ptr(PM_MARK), 1u32)?;
            a.set_label(&mut same)?;
            a.mov(byte_ptr(copy), 0u32)?;
            a.mov(byte_ptr(PAGE_TABLE + 1), 0u32)?;
            a.xor(eax, eax)?;
            a.xor(ebx, ebx)?;
            a.xor(ecx, ecx)?;
            a.retf()
        },
    );
    // In place of `pm_wait`'s code there, which leaves paging off.
    let code = pmrig::asm32(pmrig::CODE, |a| {
        enable_paging(a)?;
        to_ring3(a)
    });
    rig.load(pmrig::CODE, &code);
}

/// Compare the loop above on both cores. With the leak, the mark ends it, a
/// proof must fail for "page walk", and no head of the loop may skip any
/// pass. Without it, a head of the loop must skip, and the mark stays
/// clear. The jump at `PM_AFTER` may be skipped, so it doesn't count, and
/// only heads with a slot in the stats can be looked at.
fn page_entry_leak_and_control(in_table: bool, leaks: bool) {
    let setup = |rig: &mut pmrig::Rig| count_in_a_page_entry(rig, in_table, leaks);
    on_each_core(
        |core| compare_pm(core, leaks, setup),
        |stats| {
            let skipped = |h: &HeadStats| h.pe && h.eip != PM_AFTER && h.proofs > 0;
            let skipped = stats.heads.iter().any(skipped);
            if !pm_wait_tried(stats) {
                Some("no proof came to a result")
            } else if leaks && skipped {
                Some("skipped")
            } else if leaks {
                (!failed_for(stats, "page walk")).then_some("not refused for the page walk")
            } else {
                (!skipped).then_some("not skipped")
            }
        },
    );
}

#[test]
fn a_count_in_a_page_entry_copied_to_a_table_is_not_skipped_past_its_limit() {
    // Without the check in the walk, the proof would stop following the
    // entry's bits there. The copy would then not be a value it follows,
    // and the check of the tables would miss it.
    page_entry_leak_and_control(true, true);
}

#[test]
fn a_count_beside_a_page_walk_with_a_copy_in_a_table_is_skipped() {
    page_entry_leak_and_control(true, false);
}

#[test]
fn a_count_in_a_page_entry_copied_to_plain_ram_is_not_skipped_past_its_limit() {
    // As above, but outside all the tables, where no check of the tables
    // looks.
    page_entry_leak_and_control(false, true);
}

#[test]
fn a_count_beside_a_page_walk_with_a_copy_in_plain_ram_is_skipped() {
    page_entry_leak_and_control(false, false);
}

/// A loop at level 0 with paging on that reads the PIT's count and puts its
/// high byte in the second byte of a page table entry (or, without the
/// leak, in plain RAM). The entry's accessed bit is clear. The loop flushes
/// the TLB and reads a byte of the entry's page, so the CPU sets that bit,
/// which writes the whole entry back. It then compares the entry's second
/// byte with 8: if they are the same, it sets the mark and counts the pass.
/// It puts the entry back, its accessed bit clear.
///
/// The PIT counts from F00h, so the high byte is 0Fh at most and changes
/// only bits that the CPU ignores: the page stays where it is. The 64
/// latches that arm the loop are its own, and the OUT that latches the
/// count is its first instruction, at `PM_LATCH`.
fn time_in_a_page_entry(rig: &mut pmrig::Rig, leaks: bool) {
    const PAGE: u32 = 0x30000;
    const ENTRY: u32 = PAGE_TABLE + (PAGE >> 10);
    let kept = if leaks { ENTRY + 1 } else { pmrig::DATA + 8 };
    map_pages(rig);
    rig.write32(ENTRY, PAGE | NOT_ACCESSED);
    let code = pmrig::asm32(pmrig::CODE, |a| {
        enable_paging(a)?;
        pit(a, 0x0F00)?;
        a.mov(ecx, PM_LATCH)?;
        a.xor(eax, eax)?;
        a.jmp(ecx)
    });
    rig.load(pmrig::CODE, &code);
    let code = pmrig::asm32(PM_LATCH, |a| {
        let (mut wait, mut on) = (a.create_label(), a.create_label());
        a.set_label(&mut wait)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.in_(al, 0x40)?;
        a.mov(byte_ptr(kept), al)?;
        a.mov(eax, cr3)?;
        a.mov(cr3, eax)?;
        a.mov(dl, byte_ptr(PAGE))?;
        a.mov(bl, byte_ptr(ENTRY + 1))?;
        a.cmp(bl, 8)?;
        a.jne(on)?;
        a.mov(dword_ptr(PM_MARK), 1u32)?;
        a.inc(dword_ptr(PM_COUNT))?;
        a.set_label(&mut on)?;
        a.mov(dword_ptr(ENTRY), PAGE | NOT_ACCESSED)?;
        a.xor(eax, eax)?;
        a.xor(ebx, ebx)?;
        a.xor(edx, edx)?;
        a.jmp(wait)
    });
    rig.load(PM_LATCH, &code);
}

/// Compare the loop above on both cores. As in `time_leak_and_control`,
/// only a time proof can come to a result at the OUT. With the leak, one
/// must fail for "time page walk", and nothing at all may be skipped.
/// Without it, passes must be skipped from the OUT.
fn time_page_entry_leak_and_control(leaks: bool) {
    let latch = |h: &&HeadStats| {
        h.pe && (h.cs, h.eip) == (pmrig::CODE32, PM_LATCH) && h.proofs + h.failures > 0
    };
    on_each_core(
        |core| compare_pm(core, leaks, |rig| time_in_a_page_entry(rig, leaks)),
        |stats| match stats.heads.iter().find(latch) {
            None => Some("no time proof came to a result"),
            Some(_) if leaks && stats.proofs > 0 => Some("skipped"),
            Some(_) if leaks => {
                (!failed_for(stats, "time page walk")).then_some("not refused for the page walk")
            }
            Some(h) => (h.proofs == 0 || stats.skipped == 0).then_some("not skipped"),
        },
    );
}

#[test]
fn a_pit_count_in_a_page_entry_is_not_skipped_past_what_it_finds() {
    // `PM_COUNT` counts the passes that find the byte, so any of them
    // that is skipped shows.
    time_page_entry_leak_and_control(true);
}

#[test]
fn a_pit_count_beside_a_page_walk_is_skipped() {
    time_page_entry_leak_and_control(false);
}

#[test]
fn a_loop_that_reads_a_port_is_not_skipped() {
    let stats = compare("port", |a| {
        let mut wait = a.create_label();
        a.set_label(&mut wait)?;
        a.in_(al, 0x61)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        finish(a)
    });
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

/// Wait for 30 vertical retraces as programs do: for the end of one, then
/// for the start of the next.
fn retraces(a: &mut CodeAssembler, look: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> Result<(), IcedError> {
    let mut end = a.create_label();
    let mut start = a.create_label();
    a.mov(dx, 0x3DA)?;
    a.mov(cx, 30)?;
    a.set_label(&mut end)?;
    a.in_(al, dx)?;
    look(a)?;
    a.jnz(end)?;
    a.set_label(&mut start)?;
    a.in_(al, dx)?;
    look(a)?;
    a.jz(start)?;
    a.loop_(end)?;
    a.mov(ax, 0x4C00)?;
    a.int(0x21)
}

#[test]
fn a_wait_for_the_retrace_is_skipped() {
    let stats = compare("retrace", |a| retraces(a, |a| a.test(al, 8)));
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_wait_that_masks_the_status_is_skipped() {
    let stats = compare("retrace_and", |a| retraces(a, |a| a.and(al, 8)));
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_wait_that_looks_at_the_whole_status_is_not_skipped() {
    // Bit 0 changes along every line: comparing all of AL tells them apart.
    let stats = compare("retrace_cmp", |a| retraces(a, |a| a.cmp(al, 8)));
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

#[test]
fn a_wait_that_keeps_the_status_is_not_skipped() {
    let stats = compare("retrace_store", |a| {
        retraces(a, |a| {
            a.mov(byte_ptr(DATA), al)?;
            a.test(al, 8)
        })
    });
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

#[test]
fn a_wait_for_the_display_after_the_retrace_is_skipped() {
    // After the retrace begins, wait for the first line shown (bit 0 clear):
    // the blanking runs to the end of the frame.
    let stats = compare("display", |a| {
        let mut end = a.create_label();
        let mut start = a.create_label();
        let mut shown = a.create_label();
        a.mov(dx, 0x3DA)?;
        a.mov(cx, 30)?;
        a.set_label(&mut end)?;
        a.in_(al, dx)?;
        a.test(al, 8)?;
        a.jnz(end)?;
        a.set_label(&mut start)?;
        a.in_(al, dx)?;
        a.test(al, 8)?;
        a.jz(start)?;
        a.set_label(&mut shown)?;
        a.in_(al, dx)?;
        a.test(al, 1)?;
        a.jnz(shown)?;
        a.loop_(end)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

#[test]
fn a_skipped_wait_across_the_retrace_misses_no_retrace() {
    // Raster code syncing to each line: wait for the display, then for the
    // blanking. In the vertical blanking the wait for the display runs
    // over the whole retrace pulse, reading the register all through it.
    // Its mask leaves bit 3 out, but a skip still stops where the retrace
    // begins (`CrtTiming::next_status_change`), so the passes after it
    // read it as the interpreter's do, and no retrace counts as missed.
    let code = assemble(|a| {
        let mut shown = a.create_label();
        let mut blank = a.create_label();
        a.mov(dx, 0x3DA)?;
        a.set_label(&mut shown)?;
        a.in_(al, dx)?;
        a.test(al, 1)?;
        a.jnz(shown)?;
        a.set_label(&mut blank)?;
        a.in_(al, dx)?;
        a.test(al, 1)?;
        a.jz(blank)?;
        a.jmp(shown)
    });
    let test = "line_waits";
    let mut a = machine(test, "a", &code, CoreMode::Normal, false);
    let mut b = machine(test, "b", &code, CoreMode::Dynamic, true);
    if let Err(e) = lockstep(&mut a, &mut b, BATCHES, 100_000, |_, _| {}) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    let stats = b.bus.observe.stats;
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
    assert_eq!(a.bus.activity.missed_retraces, 0);
    assert_eq!(b.bus.activity.missed_retraces, 0, "{:?}", stats);
}

#[test]
fn an_interrupt_in_a_retrace_wait_sees_the_status_it_would_have() {
    // A timer handler keeps the AL of the code it interrupted, the status
    // the wait read last, in a ring of bytes, and goes on to the BIOS's.
    const OLD: u64 = 0x0F10;
    const RING: u64 = 0x0F14;
    let stats = compare("retrace_irq", |a| {
        let mut start = a.create_label();
        a.jmp(start)?;
        // The handler, at 102h.
        a.push(bx)?;
        a.mov(bx, word_ptr(RING).cs())?;
        a.mov(byte_ptr(bx).cs(), al)?;
        a.inc(bx)?;
        a.and(bx, 0x0FFF)?;
        a.or(bx, 0x1000)?;
        a.mov(word_ptr(RING).cs(), bx)?;
        a.pop(bx)?;
        a.jmp(dword_ptr(OLD).cs())?;
        a.set_label(&mut start)?;
        a.mov(word_ptr(RING), 0x1000)?;
        a.mov(ax, 0x3508)?;
        a.int(0x21)?;
        a.mov(word_ptr(OLD), bx)?;
        a.mov(word_ptr(OLD + 2), es)?;
        a.mov(ax, 0x2508)?;
        a.mov(dx, 0x102)?;
        a.int(0x21)?;
        // The timer at 500 Hz, so that it comes in the waits often.
        pit(a, 2386)?;
        retraces_then(a)?;
        pit(a, 0)?;
        a.lds(dx, dword_ptr(OLD))?;
        a.mov(ax, 0x2508)?;
        a.int(0x21)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    assert!(stats.proofs > 0 && stats.skipped > 0, "{:?}", stats);
}

/// Wait for 200 ticks of the timer at 1 kHz as a Windows 98 game paces its
/// frames (#160), then end.
fn frame_limiter(a: &mut CodeAssembler) -> Result<(), IcedError> {
    limiter(a, 1193, 200)
}

/// Wait for `ticks` ticks of the timer counting `count`: a loop around a
/// call that reads the tick count, until the time since the start reaches
/// the frame's. The count moves at every timer interrupt, and with it AX
/// at the loop's head. Then end.
fn limiter(a: &mut CodeAssembler, count: u16, ticks: u32) -> Result<(), IcedError> {
    let (mut wait, mut read) = (a.create_label(), a.create_label());
    pit(a, count)?;
    a.xor(ax, ax)?;
    a.mov(es, ax)?;
    a.mov(ax, word_ptr(0x46C).es())?;
    a.mov(word_ptr(DATA), ax)?;
    a.set_label(&mut wait)?;
    a.call(read)?;
    a.sub(ax, word_ptr(DATA))?;
    a.cmp(ax, ticks)?;
    a.jb(wait)?;
    pit(a, 0)?;
    a.mov(ax, 0x4C00)?;
    a.int(0x21)?;
    // GetTickCount.
    a.set_label(&mut read)?;
    a.mov(ax, word_ptr(0x46C).es())?;
    a.xor(dx, dx)?;
    a.ret()
}

/// Instructions a frame limiter's tests skip at the least. A detector
/// that only arms where two events in a row find the same registers, with
/// one backoff for all loops (as before #160), skips under 150,000 in each
/// of them, as it arms the loop only where an event lands between two
/// ticks; it now skips millions.
const LIMITER_SKIPS: u64 = 1_000_000;

#[test]
fn a_frame_limiter_that_calls_for_the_time_is_skipped() {
    let stats = compare("tick_call", frame_limiter);
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

#[test]
fn a_frame_limiter_on_a_fast_timer_is_skipped() {
    // The timer at 5 kHz: nearly every event comes after a tick, so the
    // loop is seldom at an instruction with the registers it had at the
    // event before.
    let stats = compare("tick_call_fast", |a| limiter(a, 239, 2000));
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

#[test]
fn a_loop_that_failed_before_does_not_keep_another_from_being_skipped() {
    // As Windows 98 boots before a game: a keyboard poll that counts each
    // pass, whose proofs all fail, for 10 ticks of the BIOS's count, then
    // the frame limiter.
    let stats = compare("tick_call_after", |a| {
        let mut busy = a.create_label();
        a.xor(ax, ax)?;
        a.mov(es, ax)?;
        a.mov(ax, word_ptr(0x46C).es())?;
        a.mov(word_ptr(DATA + 4), ax)?;
        a.set_label(&mut busy)?;
        a.inc(word_ptr(DATA + 2))?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.mov(ax, word_ptr(0x46C).es())?;
        a.sub(ax, word_ptr(DATA + 4))?;
        a.cmp(ax, 10)?;
        a.jb(busy)?;
        frame_limiter(a)
    });
    assert!(stats.failures > 4, "{:?}", stats);
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

#[test]
fn a_loop_whose_proofs_fail_does_not_keep_another_from_being_skipped() {
    // A keyboard poll that writes a port every pass, for 20 ticks of the
    // timer at 1 kHz, then the frame limiter. The poll is armed every few
    // calls and each proof of it fails, so a backoff shared by all loops
    // would grow to let the limiter's chances pass.
    let stats = compare("port_poll_then_tick_call", |a| {
        let mut busy = a.create_label();
        pit(a, 1193)?;
        a.xor(ax, ax)?;
        a.mov(es, ax)?;
        a.mov(ax, word_ptr(0x46C).es())?;
        a.mov(word_ptr(DATA + 4), ax)?;
        a.set_label(&mut busy)?;
        a.out(0x80, al)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.mov(ax, word_ptr(0x46C).es())?;
        a.sub(ax, word_ptr(DATA + 4))?;
        a.cmp(ax, 20)?;
        a.jb(busy)?;
        frame_limiter(a)
    });
    assert!(stats.failures >= 8, "{:?}", stats);
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

/// Program the PIT's channel 0 to count `count` (0: 65536).
fn pit(a: &mut CodeAssembler, count: u16) -> Result<(), IcedError> {
    a.mov(al, 0x36)?;
    a.out(0x43, al)?;
    a.mov(ax, count as u32)?;
    a.out(0x40, al)?;
    a.mov(al, ah)?;
    a.out(0x40, al)
}

/// `retraces`' loops, without the exit.
fn retraces_then(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut end = a.create_label();
    let mut start = a.create_label();
    a.mov(dx, 0x3DA)?;
    a.mov(cx, 60)?;
    a.set_label(&mut end)?;
    a.in_(al, dx)?;
    a.test(al, 8)?;
    a.jnz(end)?;
    a.set_label(&mut start)?;
    a.in_(al, dx)?;
    a.test(al, 8)?;
    a.jz(start)?;
    a.loop_(end)
}

/// The PIT's channel 0 count Windows 98 runs it at, 200 times a second.
const VTD_COUNT: u16 = 5965;

/// Read the time as Windows 98's VTD does for QueryPerformanceCounter:
/// latch channel 0's count and read it, and add the counts gone since the
/// last reload to the BIOS's ticks times the reload, in EAX. The last
/// count read is in the program's data at `DATA + 4`, which the timer's
/// interrupt sets to FFFFh: a count above it means the counter reloaded
/// before the interrupt came, and reads as the end of the period.
fn vtd_read(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let (mut wrapped, mut store) = (a.create_label(), a.create_label());
    a.pushfd()?;
    a.xor(eax, eax)?;
    a.cli()?;
    a.out(0x43, al)?;
    a.in_(al, 0x40)?;
    a.mov(ah, al)?;
    a.in_(al, 0x40)?;
    a.xchg(ah, al)?;
    a.cmp(eax, dword_ptr(DATA + 4))?;
    a.ja(wrapped)?;
    a.set_label(&mut store)?;
    a.mov(dword_ptr(DATA + 4), eax)?;
    a.sub(eax, VTD_COUNT as u32)?;
    a.neg(eax)?;
    a.movzx(ebx, word_ptr(0x46C).es())?;
    a.imul_3(ebx, ebx, VTD_COUNT as i32)?;
    a.add(eax, ebx)?;
    a.popfd()?;
    a.ret()?;
    a.set_label(&mut wrapped)?;
    a.xor(eax, eax)?;
    a.jmp(store)
}

/// Wait with `vtd_read` until `length` counts have gone since the start,
/// `frames` times over, as a game paces its frames with
/// QueryPerformanceCounter. The PIT's channel 0 counts `VTD_COUNT` in
/// `mode`. Then end.
fn pit_limiter(a: &mut CodeAssembler, mode: u8, frames: u16, length: u32) -> Result<(), IcedError> {
    const OLD: u64 = DATA + 0x10;
    let (mut start, mut frame) = (a.create_label(), a.create_label());
    let (mut wait, mut read) = (a.create_label(), a.create_label());
    a.jmp(start)?;
    // The timer's handler, at 102h.
    a.mov(dword_ptr(DATA + 4).cs(), 0xFFFF)?;
    a.jmp(dword_ptr(OLD).cs())?;
    a.set_label(&mut start)?;
    a.mov(dword_ptr(DATA + 4), 0xFFFF)?;
    a.mov(ax, 0x3508)?;
    a.int(0x21)?;
    a.mov(word_ptr(OLD), bx)?;
    a.mov(word_ptr(OLD + 2), es)?;
    a.mov(ax, 0x2508)?;
    a.mov(dx, 0x102)?;
    a.int(0x21)?;
    a.mov(al, (0x30 | mode << 1) as u32)?;
    a.out(0x43, al)?;
    a.mov(ax, VTD_COUNT as u32)?;
    a.out(0x40, al)?;
    a.mov(al, ah)?;
    a.out(0x40, al)?;
    a.xor(ax, ax)?;
    a.mov(es, ax)?;
    a.mov(cx, frames as u32)?;
    a.set_label(&mut frame)?;
    a.call(read)?;
    a.mov(dword_ptr(DATA + 8), eax)?;
    a.set_label(&mut wait)?;
    a.call(read)?;
    a.sub(eax, dword_ptr(DATA + 8))?;
    a.mov(dword_ptr(DATA + 12), eax)?;
    a.cmp(eax, length)?;
    a.jb(wait)?;
    a.loop_(frame)?;
    pit(a, 0)?;
    a.lds(dx, dword_ptr(OLD))?;
    a.mov(ax, 0x2508)?;
    a.int(0x21)?;
    a.mov(ax, 0x4C00)?;
    a.int(0x21)?;
    a.set_label(&mut read)?;
    vtd_read(a)
}

#[test]
fn a_frame_limiter_that_reads_the_pit_is_skipped() {
    // 60 frames of 20,000 counts (about 17 ms each), the time read from
    // the PIT in every pass (#219): no pass leaves the machine as it was,
    // each leaves it the same function of the count it read.
    let stats = compare("pit_limiter", |a| pit_limiter(a, 2, 60, 20_000));
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

#[test]
fn a_frame_limiter_on_a_square_wave_count_is_skipped() {
    // In mode 3 the count runs down by two, twice a period: it reloads
    // halfway between two interrupts, where the skipped passes stop.
    let stats = compare("pit_limiter_mode_3", |a| pit_limiter(a, 3, 60, 20_000));
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

#[test]
fn a_delay_on_the_pit_count_is_skipped() {
    // A delay as DOS programs time short waits: latch the count, and wait
    // until it has gone down by the delay's counts, in 16 bits, with the
    // counts in registers.
    let stats = compare("pit_delay", |a| {
        let (mut delay, mut wait) = (a.create_label(), a.create_label());
        pit(a, 0)?;
        a.mov(cx, 300)?;
        a.set_label(&mut delay)?;
        a.xor(al, al)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.mov(bl, al)?;
        a.in_(al, 0x40)?;
        a.mov(bh, al)?;
        a.set_label(&mut wait)?;
        a.xor(al, al)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.mov(dl, al)?;
        a.in_(al, 0x40)?;
        a.mov(dh, al)?;
        a.mov(ax, bx)?;
        a.sub(ax, dx)?;
        a.cmp(ax, 10_000)?;
        a.jb(wait)?;
        a.loop_(delay)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    });
    assert!(stats.skipped > LIMITER_SKIPS, "{:?}", stats);
}

#[test]
fn a_bit_test_that_reaches_a_pit_count_past_its_operand_is_not_skipped() {
    // The delay above, until bit 13 of the counts gone is set: bit 29
    // from DATA, where they are in DATA + 2.
    let body = |a: &mut CodeAssembler| {
        let (mut delay, mut wait) = (a.create_label(), a.create_label());
        pit(a, 0)?;
        a.mov(si, 29)?;
        a.mov(cx, 100)?;
        a.set_label(&mut delay)?;
        a.xor(al, al)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.mov(bl, al)?;
        a.in_(al, 0x40)?;
        a.mov(bh, al)?;
        a.set_label(&mut wait)?;
        a.xor(al, al)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.mov(dl, al)?;
        a.in_(al, 0x40)?;
        a.mov(dh, al)?;
        a.mov(ax, bx)?;
        a.sub(ax, dx)?;
        a.mov(word_ptr(DATA + 2), ax)?;
        a.bt(word_ptr(DATA), si)?;
        a.jnc(wait)?;
        a.loop_(delay)?;
        a.mov(ax, 0x4C00)?;
        a.int(0x21)
    };
    on_each_core(
        |core| compare_on(&format!("pit_bit_{core:?}"), core, body),
        |stats| refused(stats, "time address"),
    );
}

#[test]
fn a_loop_that_adds_up_the_pit_count_is_not_skipped() {
    // Each pass adds the count it read to a sum: the machine after a pass
    // depends on every count read before, not on the last alone.
    let stats = compare("pit_sum", |a| {
        let mut wait = a.create_label();
        pit(a, VTD_COUNT)?;
        a.set_label(&mut wait)?;
        a.xor(al, al)?;
        a.out(0x43, al)?;
        a.in_(al, 0x40)?;
        a.mov(ah, al)?;
        a.in_(al, 0x40)?;
        a.xchg(ah, al)?;
        a.add(word_ptr(DATA + 16), ax)?;
        a.adc(word_ptr(DATA + 18), 0)?;
        a.mov(ah, 1)?;
        a.int(0x16)?;
        a.jz(wait)?;
        pit(a, 0)?;
        finish(a)
    });
    assert_eq!(stats.proofs, 0, "{:?}", stats);
}

/// A machine that runs the Windows 3.1 program `program` as T.EXE on the
/// built-in Windows, as `machine` runs a DOS one.
fn win16_machine(test: &str, name: &str, program: &[u8], core: CoreMode, skip: bool) -> Box<Cpu> {
    let mut cpu = machine_with(test, name, ("T.EXE", program), core, skip);
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(rust_dos::cpu::HostConsole::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    cpu
}

#[test]
fn a_windows_3_1_peek_message_loop_is_skipped() {
    // As Johnny Castaway's animation loop (#358): GetCurrentTime, and
    // PeekMessage(PM_NOREMOVE) finding nothing, until 300 ms passed, then
    // the exit code 1. Every service of the loop changes nothing but RAM
    // and registers, and the time it reads holds until the next
    // millisecond, which the passes skipped stop at.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("USER", 15).emit(&[0x8B, 0xF0]); // GetCurrentTime; mov si,ax
    let top = code.here();
    code.emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(0) // PM_NOREMOVE
        .call("USER", 109) // PeekMessage
        .call("USER", 15)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_peek";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    // What the skip moves on outside RAM and the registers, as the passes
    // would have, compared before every batch (`a` comes first): the count
    // of calls and when the task's turn started.
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    // A skip ends at the next millisecond, where GetCurrentTime gives
    // another value, and at the default speed a millisecond holds only a
    // few passes, so less is skipped than in the frame limiters.
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_win16_loop_that_asks_after_a_port_it_has_not_opened_is_skipped() {
    // As Battle Chess waits for a move: PeekMessage that finds nothing and
    // GetCommError of a port that isn't open. It answers -1 and changes
    // nothing. Until 300 ms passed, then the exit code 1.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("USER", 15).emit(&[0x8B, 0xF0]); // GetCurrentTime; mov si,ax
    let top = code.here();
    code.emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(0) // PM_NOREMOVE
        .call("USER", 109) // PeekMessage
        .push(u16::MAX)
        .push(0)
        .push(0)
        .call("USER", 203) // GetCommError
        .call("USER", 15)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_comm_error";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, |_, _| {}) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_windows_3_1_yield_loop_is_skipped() {
    // GetCurrentTime and Yield until 300 ms passed, then the exit code 1.
    // With no other task and nothing sent to it, Yield gives the turn
    // back at once and changes nothing but when the turn started, as a
    // PeekMessage that finds nothing does: its passes are skipped too.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("USER", 15).emit(&[0x8B, 0xF0]); // GetCurrentTime; mov si,ax
    let top = code.here();
    code.call("KERNEL", 29) // Yield
        .call("USER", 15)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_yield";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}
  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_windows_3_1_timegettime_loop_is_skipped() {
    // A loop that waits 300 ms with timeGetTime, which reads the same
    // clock as GetTickCount and changes nothing else: its passes are
    // skipped as the GetCurrentTime loop's are.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607).emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    let top = code.here();
    code.call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_timegettime";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, |_, _| {}) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_win16_loop_that_reads_the_time_in_two_places_is_skipped() {
    // This Means War!'s briefing waits in a PeekMessage(PM_REMOVE) loop
    // that calls GetTickCount from two places in every pass. The thunk
    // starts KERNEL32's GetTickCount with the same 32-bit registers from
    // both, which differ only in the 16-bit context the thunk keeps and
    // in the return address on the 16-bit stack. The proof has to tell
    // the two calls apart, or it takes the return address for a count
    // and fails at the RETF that reads it.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("USER", 13).emit(&[0x8B, 0xF0]); // GetTickCount; mov si,ax
    let top = code.here();
    code.emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(1) // PM_REMOVE
        .call("USER", 109) // PeekMessage
        .emit(&[0xBB, 0x05, 0x00]) // mov bx,5
        .call("USER", 13)
        .emit(&[0x8B, 0xF8]) // mov di,ax
        .emit(&[0xBB, 0x9A, 0xB1]) // mov bx,0B19Ah
        .call("USER", 13)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_two_clock_reads";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, |_, _| {}) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_win16_loop_that_counts_its_clock_reads_keeps_the_count() {
    // A calibration loop: it counts in SI how many times it reads
    // GetTickCount before 300 ms have gone by. The proof's head is in
    // KERNEL32's GetTickCount, where the thunk starts the 32-bit code
    // with the same registers in every pass, and SI waits in the 16-bit
    // context the thunk keeps. A skip that compared the registers only
    // took the passes for the same and lost the count; with the task's
    // frames in the key the passes differ, and the loop runs as it is.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.emit(&[0x31, 0xF6]) // xor si,si
        .call("USER", 13)
        .emit(&[0x8B, 0xF8]); // mov di,ax
    let top = code.here();
    code.emit(&[0x46]) // inc si
        .call("USER", 13)
        .emit(&[0x2B, 0xC7]) // sub ax,di
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0x8B, 0xC6]) // mov ax,si
        .emit(&[0x8A, 0xC4]) // mov al,ah
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_counted_clock_reads";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, |_, _| {}) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!(a.errorlevel, b.errorlevel, "the count");
}

#[test]
fn an_mfc_idle_loop_of_window_queries_is_skipped() {
    // Metal Marines' MFC message loop, which waits for 300 ms here: in
    // every pass Catch, PeekMessage finding nothing, GetActiveWindow,
    // GetParent of it, GetWindowWord(GWW_HINSTANCE) of that, IsIconic
    // and timeGetTime. They only read the windows and the clock (Catch
    // writes the same frame to its buffer in every pass), so the passes
    // are skipped as the plain PeekMessage loop's are.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607).emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    let top = code.here();
    code.emit(&[0x1E]) // push ds
        .push(0x20) // the CATCHBUF at DS:20h
        .call("KERNEL", 55) // Catch
        .emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(0) // PM_NOREMOVE
        .call("USER", 109) // PeekMessage
        .call("USER", 60) // GetActiveWindow
        .emit(&[0x50]) // push ax
        .call("USER", 46) // GetParent
        .emit(&[0x50]) // push ax
        .push(0xFFFA) // GWW_HINSTANCE
        .call("USER", 133) // GetWindowWord
        .push(0)
        .call("USER", 31) // IsIconic
        .call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_mfc_idle";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_win16_loop_that_waits_for_a_module_is_skipped() {
    // Memphis Math's INSTALL.EXE waits for the setup program it started
    // to end (#1775): in every pass PeekMessage finding nothing,
    // GetModuleHandle of the program's name and GetModuleUsage of the
    // module. Here the module is T itself, which stays loaded, and the
    // loop ends after 300 ms by timeGetTime. Both KERNEL functions only
    // read the module table, so the passes are skipped as the plain
    // PeekMessage loop's are.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.emit(&[0xC7, 0x06, 0x30, 0x00, 0x54, 0x00]) // mov word [30h],"T"
        .call("MMSYSTEM", 607)
        .emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    let top = code.here();
    code.emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(0) // PM_NOREMOVE
        .call("USER", 109) // PeekMessage
        .emit(&[0x1E]) // push ds
        .push(0x30) // the name at DS:30h
        .call("KERNEL", 47) // GetModuleHandle
        .emit(&[0x50]) // push ax
        .call("KERNEL", 48) // GetModuleUsage
        .emit(&[0x85, 0xC0]) // test ax,ax
        .emit(&[0x74, 0x00]); // jz gone
    let gone = code.here();
    code.call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    // A module that isn't there anymore ends the program with 2.
    let at = code.here();
    code.bytes[gone as usize - 1] = (at - gone) as u8;
    code.emit(&[0xB0, 0x02]).exit_al();
    let program = program(&code, CODE);
    let test = "win16_module_wait";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_win16_loop_that_asks_for_its_task_is_skipped() {
    // While the Moon's notebook is narrated, a message loop of The Magic
    // School Bus Explores the Solar System calls PeekMessage and
    // GetCurrentTask in every pass (#2436). Here PeekMessage finds
    // nothing, the task is kept in memory, and the loop ends after 300 ms
    // by timeGetTime. GetCurrentTask only reads the task list and which
    // task runs, so the passes are skipped as the plain PeekMessage
    // loop's are.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607).emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    let top = code.here();
    code.emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(1) // PM_REMOVE
        .call("USER", 109) // PeekMessage
        .call("KERNEL", 36) // GetCurrentTask
        .emit(&[0xA3, 0x30, 0x00]) // mov [30h],ax
        .emit(&[0x89, 0x16, 0x32, 0x00]) // mov [32h],dx
        .call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_current_task";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn two_win16_tasks_that_ask_for_their_task_each_get_their_own() {
    // The program starts CHILD.EXE, and both call PeekMessage and
    // GetCurrentTask in every pass: the child for 100 ms, the program for
    // 300 ms. While both run, a PeekMessage that finds nothing lets the
    // other task run, which a proof doesn't follow (`kernel::yield_turn`),
    // so none proves the loop and each task gets its own handle in every
    // pass. A task that gets another one ends with 2, and the program ends
    // with 10h if the child doesn't start. Once the child has ended, the
    // program's passes are skipped.
    use std::sync::{Arc, Mutex};
    use win16::{CODE, Code, program, program_named};
    let wait = |code: &mut Code, ms: u16, exit: u8| {
        code.call("MMSYSTEM", 607)
            .emit(&[0x8B, 0xF0]) // timeGetTime; mov si,ax
            .call("KERNEL", 36) // GetCurrentTask
            .emit(&[0xA3, 0x30, 0x00]); // mov [30h],ax
        let top = code.here();
        code.emit(&[0x1E]) // push ds
            .push(0x10) // the MSG at DS:10h
            .push(0)
            .push(0)
            .push(0)
            .push(1) // PM_REMOVE
            .call("USER", 109) // PeekMessage
            .call("KERNEL", 36)
            .emit(&[0x3B, 0x06, 0x30, 0x00]) // cmp ax,[30h]
            .emit(&[0x75, 0x00]); // jne other
        let other = code.here();
        let [lo, hi] = ms.to_le_bytes();
        code.call("MMSYSTEM", 607)
            .emit(&[0x2B, 0xC6]) // sub ax,si
            .emit(&[0x3D, lo, hi]); // cmp ax,ms
        let back = top as i32 - (code.here() as i32 + 2);
        code.emit(&[0x72, back as i8 as u8]) // jb top
            .emit(&[0xB0, exit])
            .exit_al();
        let at = code.here();
        code.bytes[other as usize - 1] = (at - other) as u8;
        code.emit(&[0xB0, 0x02]).exit_al();
    };
    let mut code = Code::new();
    let path_at = code.here() + 2;
    code.push_far(0)
        .push(1)
        .call("KERNEL", 166) // WinExec
        .emit(&[0x3D, 0x20, 0x00]) // cmp ax,20h
        .emit(&[0x73, 0x06]) // jae started
        .emit(&[0xB0, 0x10])
        .exit_al();
    wait(&mut code, 300, 1);
    let path = code.here();
    code.emit(b"C:\\CHILD.EXE\0");
    code.patch(path_at, path);
    let mut child = Code::new();
    child.push(0).call("KERNEL", 30); // WaitEvent
    wait(&mut child, 100, 7);
    let program = program(&code, CODE);
    let child = program_named("CHILD", &child, CODE);
    let test = "win16_two_tasks";
    let log = Arc::new(Mutex::new(Vec::new()));
    let machine = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = win16_machine(test, name, &program, core, skip);
        let dir = Path::new("target/idle_tests").join(test).join(name);
        fs::write(dir.join("CHILD.EXE"), &child).unwrap();
        let (sink, name) = (log.clone(), name.to_string());
        cpu.bus.log_hook = Some(Box::new(move |line: &str| {
            if line.starts_with("[W16] Task ") && line.contains(" ended with ") {
                let code = line.rsplit(' ').next().unwrap().to_string();
                sink.lock().unwrap().push((name.clone(), code));
            }
        }));
        cpu
    };
    let mut a = machine("a", CoreMode::Normal, false);
    let mut b = machine("b", CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    // What the skipping machine (`b`, which comes second) had counted
    // before the batch in which its child ends.
    let mut both = IdleStats::default();
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => {
            assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}");
            if !log.lock().unwrap().iter().any(|(name, _)| name == "b") {
                both = cpu.bus.observe.stats;
            }
        }
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    let log = log.lock().unwrap();
    for name in ["a", "b"] {
        let ended: Vec<&str> = log
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, code)| code.as_str())
            .collect();
        assert_eq!(ended, ["7", "1"], "{name}: the child ended, then T");
    }
    println!("{}: while both ran: {:?}", test, both);
    assert_eq!(both.proofs, 0, "while both ran: {:?}", both);
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_loop_that_polls_a_key_and_the_cursor_is_skipped() {
    // The War of the Worlds' film player waits for each frame's time in
    // a loop of timeGetTime and GetAsyncKeyState(VK_ESCAPE), and Shadow
    // of the Horned Rat's screens call GetCursorPos in theirs (#1284):
    // here all three, for 300 ms. With no key pressed and the mouse
    // still, the two reads of the devices change nothing but the POINT
    // written, so the passes are skipped as a PeekMessage loop's are.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607).emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    let top = code.here();
    code.push(0x1B) // VK_ESCAPE
        .call("USER", 249) // GetAsyncKeyState
        .emit(&[0x1E]) // push ds
        .push(0x10) // the POINT at DS:10h
        .call("USER", 17) // GetCursorPos
        .call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_async_key";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_loop_that_asks_where_the_cursor_is_on_a_window_is_skipped() {
    // Shadow of the Horned Rat waits on its screens in a loop that reads
    // the buttons' setting with SwapMouseButton(FALSE) twice, then asks
    // GetCursorPos, GetWindowRect and PtInRect whether the cursor is on a
    // window, and GetAsyncKeyState(VK_RETURN) (#1284): here all of them
    // and timeGetTime, for 300 ms. None changes anything but the POINT
    // and the RECT written, so the passes are skipped.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("USER", 286) // GetDesktopWindow
        .emit(&[0xA3, 0x30, 0x00]) // mov [30h],ax
        .call("MMSYSTEM", 607)
        .emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    let top = code.here();
    code.push(0) // FALSE
        .call("USER", 186) // SwapMouseButton
        .push(0)
        .call("USER", 186)
        .emit(&[0x1E]) // push ds
        .push(0x10) // the POINT at DS:10h
        .call("USER", 17) // GetCursorPos
        .emit(&[0xFF, 0x36, 0x30, 0x00]) // push word [30h]
        .emit(&[0x1E]) // push ds
        .push(0x20) // the RECT at DS:20h
        .call("USER", 32) // GetWindowRect
        .emit(&[0x1E]) // push ds
        .push(0x20)
        .emit(&[0xFF, 0x36, 0x12, 0x00]) // push word [12h], y
        .emit(&[0xFF, 0x36, 0x10, 0x00]) // push word [10h], x
        .call("USER", 76) // PtInRect
        .push(0x0D) // VK_RETURN
        .call("USER", 249) // GetAsyncKeyState
        .call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_cursor_on_window";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

/// A loop of GetAsyncKeyState(VK_ESCAPE) and GetCursorPos that ends
/// when the key is down or was pressed (exit code 1), when the cursor
/// left where it was at the start (2), or after 3 s (3). `input` acts on
/// the machine before batch 100, on both the skipping machine and the
/// one that runs every pass. Returns the exit code and the instructions
/// skipped before the input.
fn polled_input_ends_the_loop(test: &str, input: fn(&mut Cpu)) -> (u8, u64) {
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607)
        .emit(&[0x8B, 0xF0]) // timeGetTime; mov si,ax
        .emit(&[0x1E]) // push ds
        .push(0x10) // the POINT at DS:10h
        .call("USER", 17) // GetCursorPos
        .emit(&[0x8B, 0x3E, 0x10, 0x00]); // mov di,[10h]
    let top = code.here();
    code.push(0x1B) // VK_ESCAPE
        .call("USER", 249) // GetAsyncKeyState
        .emit(&[0xA9, 0x01, 0x80]) // test ax,8001h
        .emit(&[0x75, 0]); // jnz key
    let to_key = code.here() - 1;
    code.emit(&[0x1E]) // push ds
        .push(0x10)
        .call("USER", 17) // GetCursorPos
        .emit(&[0x39, 0x3E, 0x10, 0x00]) // cmp [10h],di
        .emit(&[0x75, 0]); // jne moved
    let to_moved = code.here() - 1;
    code.call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0xB8, 0x0B]); // cmp ax,3000
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x03])
        .exit_al();
    for (at, exit) in [(to_key, 1), (to_moved, 2)] {
        code.bytes[at as usize] = (code.here() - at - 1) as u8;
        code.emit(&[0xB0, exit]).exit_al();
    }
    let program = program(&code, CODE);
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    // USER takes the keyboard's and the mouse's input only with the
    // desktop on the screen.
    for cpu in [&mut a, &mut b] {
        rust_dos::win32::user32::paint::ensure_desktop(cpu);
    }
    let mut before = 0;
    let each = |n: usize, cpu: &mut Cpu| {
        if n == 100 {
            // `b` comes second: what it skipped so far.
            before = cpu.bus.observe.stats.skipped;
            input(cpu);
        }
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    println!("{}: {:?}", test, b.bus.observe.stats);
    assert_eq!(a.errorlevel, b.errorlevel, "{test}: the same end");
    (b.errorlevel, before)
}

#[test]
fn a_key_pressed_during_a_skipped_key_poll_is_seen_in_the_same_pass() {
    // The passes before the key are skipped; the key ends the loop at
    // the same instruction on both machines (`lockstep`).
    let (code, skipped) = polled_input_ends_the_loop("win16_async_key_press", |cpu| {
        rust_dos::keyboard::key_event(&mut cpu.bus, 0x01, false, true, None)
    });
    assert_eq!(code, 1, "the key ended the loop");
    assert!(skipped > 100_000, "skipped before the key: {}", skipped);
}

#[test]
fn a_mouse_moved_during_a_skipped_cursor_poll_is_seen_in_the_same_pass() {
    let (code, skipped) = polled_input_ends_the_loop("win16_cursor_move", |cpu| {
        let (x, y) = (cpu.bus.mouse.x, cpu.bus.mouse.y);
        cpu.bus.mouse.set_position(x + 7, y + 5);
    });
    assert_eq!(code, 2, "the move ended the loop");
    assert!(skipped > 100_000, "skipped before the move: {}", skipped);
}

#[test]
fn a_win16_loop_that_polls_the_cd_audio_mode_is_skipped_until_the_play_ends() {
    // This Means War!'s menu: the CD plays its music, and in every pass
    // the game asks the cdaudio device its mode with
    // mciSendCommand(MCI_STATUS), then PeekMessage and GetTickCount. The
    // mode stays MCI_MODE_PLAY until the mixer comes to the play's end,
    // which it does between the batches here, as the front end renders
    // the sound at its ticks. The skipping machine has to see the mode
    // change in the same pass as the one that runs every pass, and leave
    // the loop with the same mode: MCI_MODE_STOP (525, 20Dh).
    use win16::{CODE, Code, program};
    // MCI_OPEN_PARMS at DS:60h, MCI_SET_PARMS at DS:80h, MCI_PLAY_PARMS
    // at DS:A0h and MCI_STATUS_PARMS at DS:40h; the device's id comes
    // back at DS:64h.
    let send = |code: &mut Code, msg: u16, flags: u16, parms: u16| {
        code.emit(&[0xFF, 0x36, 0x64, 0x00]) // push word [64h]
            .push(msg)
            .push(0)
            .push(flags)
            .emit(&[0x1E]) // push ds
            .push(parms)
            .call("MMSYSTEM", 701); // mciSendCommand
    };
    let mut code = Code::new();
    // The device type by its number, MCI_DEVTYPE_CD_AUDIO.
    code.emit(&[0xC7, 0x06, 0x68, 0x00, 0x04, 0x02]); // mov word [68h],204h
    send(&mut code, 0x803, 0x3000, 0x60); // MCI_OPEN, _TYPE | _TYPE_ID
    code.emit(&[0xC7, 0x06, 0x84, 0x00, 0x0A, 0x00]); // mov word [84h],10
    send(&mut code, 0x80D, 0x400, 0x80); // MCI_SET_TIME_FORMAT, TMSF
    code.emit(&[0xC7, 0x06, 0xA4, 0x00, 0x02, 0x00]); // mov word [A4h],2
    send(&mut code, 0x806, 0x4, 0xA0); // MCI_PLAY from track 2
    code.emit(&[0xC7, 0x06, 0x48, 0x00, 0x04, 0x00]); // mov word [48h],4
    let top = code.here();
    send(&mut code, 0x814, 0x100, 0x40); // MCI_STATUS_ITEM, MCI_STATUS_MODE
    code.emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(1) // PM_REMOVE
        .call("USER", 109) // PeekMessage
        .call("USER", 13) // GetTickCount
        .emit(&[0x81, 0x3E, 0x44, 0x00, 0x0E, 0x02]); // cmp word [44h],20Eh
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x74, back as i8 as u8]) // je top
        .emit(&[0xA0, 0x44, 0x00]) // mov al,[44h]
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_cd_mode";
    let dir = cdimage::scratch(test);
    let iso = cdimage::iso("TESTDISC", &[cdimage::file("A.TXT", b"a")]);
    // 200 ms of audio in track 2.
    let cue = cdimage::mixed_disc(&dir, &iso, 15);
    let with_cd = |name: &str, core: CoreMode, skip: bool| {
        let mut cpu = machine_with(test, name, ("T.EXE", program.as_slice()), core, skip);
        let options = rust_dos::disk::MountOptions::default();
        cpu.bus.mount_drive(3, &cue, options, false).unwrap();
        cpu.bus.win32.enabled = true;
        cpu.host_console = Some(rust_dos::cpu::HostConsole::default());
        cpu.load_shell();
        assert!(cpu.load_executable("T.EXE", None));
        cpu
    };
    let mut a = with_cd("a", CoreMode::Normal, false);
    let mut b = with_cd("b", CoreMode::Dynamic, true);
    let each = |_: usize, cpu: &mut Cpu| cpu.bus.audio_catch_up();
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (0x0D, 0x0D), "the play ended");
    assert!(stats.proofs >= 10 && stats.skipped > 200_000, "{:?}", stats);
}

#[test]
fn a_win16_loop_with_a_long_count_on_its_stack_is_skipped() {
    // MFC's CWinThread::Run in a 16-bit program (Metal Marines) keeps its
    // idle count, a LONG, in its frame on the 16-bit stack: every pass
    // adds 1 to the low word and the carry to the high word (add/adc),
    // and OnIdle compares the high word with 0. The stack's top is a few
    // bytes below the count when the pass calls PeekMessage, whose stub
    // reads only its arguments: the proof follows the count through the
    // call, and the passes are skipped to the clock's next millisecond.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607).emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    code.push(0).push(0).emit(&[0x8B, 0xEC]); // the count at SS:BP; mov bp,sp
    let top = code.here();
    code.emit(&[0x83, 0x46, 0x00, 0x01]) // add word [bp],1
        .emit(&[0x83, 0x56, 0x02, 0x00]) // adc word [bp+2],0
        .emit(&[0x83, 0x7E, 0x02, 0x00]) // cmp word [bp+2],0
        .emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(0) // PM_NOREMOVE
        .call("USER", 109) // PeekMessage
        .call("MMSYSTEM", 607)
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0x3D, 0x2C, 0x01]); // cmp ax,300
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_long_count";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    // The batches of 100,000 instructions end the skips. After the first
    // proof, each starts from what it found (the count's cells and the
    // blocks its pass writes) and records one pass, where finding them
    // again would run about four: the head never backs off for the cost.
    // The one failure is where the loop ends, in the pass recorded then.
    assert!(stats.proofs >= 10 && stats.failures <= 1, "{:?}", stats);
    assert!(
        stats.shaped + 1 >= stats.proofs && stats.costly == 0,
        "{:?}",
        stats
    );
    assert!(stats.proving < 40 * stats.proofs, "{:?}", stats);
}

#[test]
fn a_win16_loop_that_works_out_a_progress_from_the_time_is_skipped_across_milliseconds() {
    // Metal Marines' title (#1372) waits in MFC's idle loop, which counts
    // its passes in a LONG on its stack, calls PeekMessage, and in every
    // pass reads timeGetTime and works out how far the wait is from it
    // with _lmul and _ldiv, into a progress value it keeps in RAM and
    // compares. The pass is the same in every millisecond but for the
    // time and what comes from it: the proof follows the clock's value
    // through it as it follows a count (MUL, DIV and the halves of DX:AX
    // Win16Return sets), and the passes skipped read the time each would,
    // up to where the compare comes out otherwise. A proof then holds for
    // many milliseconds, not to the next one.
    use win16::{CODE, Code, program};
    let mut code = Code::new();
    code.call("MMSYSTEM", 607).emit(&[0x8B, 0xF0]); // timeGetTime; mov si,ax
    code.push(0).push(0).emit(&[0x8B, 0xEC]); // the count at SS:BP; mov bp,sp
    let top = code.here();
    code.emit(&[0x83, 0x46, 0x00, 0x01]) // add word [bp],1
        .emit(&[0x83, 0x56, 0x02, 0x00]) // adc word [bp+2],0
        .emit(&[0x1E]) // push ds
        .push(0x10) // the MSG at DS:10h
        .push(0)
        .push(0)
        .push(0)
        .push(0) // PM_NOREMOVE
        .call("USER", 109) // PeekMessage
        .call("MMSYSTEM", 607) // timeGetTime
        .emit(&[0x2B, 0xC6]) // sub ax,si
        .emit(&[0xBB, 0x64, 0x00]) // mov bx,100
        .emit(&[0xF7, 0xE3]) // mul bx
        .emit(&[0xBB, 0xE8, 0x03]) // mov bx,1000
        .emit(&[0xF7, 0xF3]) // div bx: the progress, in tenths
        .emit(&[0xA3, 0x40, 0x00]) // mov ds:[40h],ax
        .emit(&[0x3D, 0x1E, 0x00]); // cmp ax,30
    let back = top as i32 - (code.here() as i32 + 2);
    code.emit(&[0x72, back as i8 as u8]) // jb top
        .emit(&[0xB0, 0x01])
        .exit_al();
    let program = program(&code, CODE);
    let test = "win16_progress";
    let mut a = win16_machine(test, "a", &program, CoreMode::Normal, false);
    let mut b = win16_machine(test, "b", &program, CoreMode::Dynamic, true);
    let host = |cpu: &Cpu| (cpu.bus.win32.calls, cpu.bus.win32.slice_start);
    let mut first = None;
    let each = |n: usize, cpu: &mut Cpu| match first.take() {
        None => first = Some(host(cpu)),
        Some(a) => assert_eq!(a, host(cpu), "{test}: calls, turn before batch {n}"),
    };
    if let Err(e) = lockstep(&mut a, &mut b, 600, 100_000, each) {
        panic!("{}: {}\n  {:?}", test, e, b.bus.observe.stats);
    }
    assert_eq!(host(&a), host(&b), "{test}: calls, turn at the end");
    let stats = b.bus.observe.stats;
    println!("{}: {:?}", test, stats);
    assert_eq!((a.errorlevel, b.errorlevel), (1, 1), "the loop ended");
    // A proof that held only to the clock's next millisecond would skip
    // less than a millisecond's instructions.
    let ms = b.bus.clock.cycles_per_ms() as u64;
    assert!(stats.proofs >= 1 && stats.skipped > 100 * ms, "{:?}", stats);
    assert!(stats.skipped / stats.proofs > 4 * ms, "{:?}", stats);
}

/// Reads of the built-in Windows's clock in a row arm their place, but not
/// when so much runs between them that the head armed would give up.
#[test]
fn only_reads_of_the_clock_close_together_arm_their_place() {
    let arms = |gap: u64| {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.observe.enabled = true;
        for _ in 0..32 {
            cpu.bus.clock.icount += gap;
            rust_dos::idle::clock_read(&mut cpu, 0x1B, 0x1000);
        }
        cpu.bus.observe.watching()
    };
    assert!(arms(20));
    assert!(!arms(30_000));
}
