//! The ReelMagic card, as a DOS program uses it: a small program of ours
//! finds the driver, installs a routine for its events, and plays a film
//! whose bytes the routine brings through DOS and extended memory, the way
//! Return to Zork's films play.

use crate::tempdir::TempDir;
use iced_x86::IcedError;
use iced_x86::code_asm::*;
use rust_dos::cpu::Cpu;
use rust_dos::diskio::{DiskSettings, DiskSpeed};
use rust_dos::exec::{self, NoHook};
use rust_dos::{savestate, scenario};
use rust_dos_reelmagic::sample;
use std::path::Path;

// Where the program has its data, in its own segment.
const VECTOR: u16 = 0x1000;
const HANDLE: u16 = 0x1002;
const FILM: u16 = 0x1004;
const FILE: u16 = 0x1006;
const SLOW: u16 = 0x1008;
/// What it writes to OUT.BIN: how often each event came, the most of the
/// film's states it saw, and whether a read of its own went wrong.
const OUT: u16 = 0x1010;
const OUT_LEN: u16 = 0x20;
const LAST_STATE: u16 = OUT + 0x18;
const BAD: u16 = OUT + 0x1A;
/// The XMS driver's parameters for a move, and its entry.
const MOVE: u16 = 0x1030;
const XMS: u16 = 0x1040;
const FILM_NAME: u16 = 0x1050;
const SLOW_NAME: u16 = 0x1060;
const OUT_NAME: u16 = 0x1070;
const DRIVER_NAME: u16 = 0x1080;
/// Its routine for the driver's events.
const ROUTINE: u16 = 0x0800;
const BUFFER: u16 = 0x2000;
const SLOW_BUFFER: u16 = 0x4000;
const PIECE: u16 = 0x1000;

/// The value the program opens its film with, and gets back.
const TOKEN: u32 = 0x1234_5678;

/// Call the driver: `command`, a function or item in CX, DX:AX set before.
/// The handle is in BL.
fn driver(a: &mut CodeAssembler, command: u32, function: u32) -> Result<(), IcedError> {
    a.mov(bh, command)?;
    a.mov(cx, function)?;
    // INT with the number found: PUSHF, then CALL FAR 0:[VECTOR].
    a.push(es)?;
    a.push(di)?;
    a.xor(di, di)?;
    a.mov(es, di)?;
    a.mov(di, word_ptr(VECTOR).cs())?;
    a.pushf()?;
    a.db(&[0x26, 0xFF, 0x1D])?; // call far es:[di]
    a.pop(di)?;
    a.pop(es)
}

/// Call the XMS driver.
fn xms(a: &mut CodeAssembler) -> Result<(), IcedError> {
    a.db(&[0xFF, 0x1E])?; // call far [XMS]
    a.db(&XMS.to_le_bytes())
}

fn dos(a: &mut CodeAssembler, function: u32) -> Result<(), IcedError> {
    a.mov(ax, function)?;
    a.int(0x21)
}

/// The program: PLAY.COM.
fn program() -> Vec<u8> {
    let assemble = |at: u16, code: fn(&mut CodeAssembler) -> Result<(), IcedError>| {
        let mut a = CodeAssembler::new(16).unwrap();
        code(&mut a).unwrap();
        a.assemble(at as u64).unwrap()
    };
    let mut com = assemble(0x100, code);
    com.resize(BUFFER as usize - 0x100, 0);
    let routine = assemble(ROUTINE, routine);
    com[ROUTINE as usize - 0x100..][..routine.len()].copy_from_slice(&routine);
    for (at, name) in [
        (DRIVER_NAME, "\x09FMPDriver"),
        (FILM_NAME, "FILM.MPG"),
        (SLOW_NAME, "SLOW.DAT"),
        (OUT_NAME, "OUT.BIN"),
    ] {
        com[at as usize - 0x100..][..name.len()].copy_from_slice(name.as_bytes());
    }
    com
}

fn code(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut search = a.create_label();
    let mut found = a.create_label();
    // The driver's interrupt, by the name its handler has.
    a.mov(di, 0x80 * 4u32)?;
    a.set_label(&mut search)?;
    a.push(di)?;
    a.xor(ax, ax)?;
    a.mov(es, ax)?;
    a.les(di, dword_ptr(di).es())?;
    a.inc(di)?;
    a.inc(di)?;
    a.mov(si, DRIVER_NAME as u32)?;
    a.mov(cx, 11u32)?;
    a.cld()?;
    a.repe().cmpsb()?;
    a.pop(di)?;
    a.je(found)?;
    a.add(di, 4)?;
    a.cmp(di, 0x400u32)?;
    a.jb(search)?;
    a.mov(ax, 0x4C01u32)?;
    a.int(0x21)?;
    a.set_label(&mut found)?;
    a.mov(word_ptr(VECTOR), di)?;

    // 16 KB of extended memory.
    a.push(es)?;
    a.mov(ax, 0x4310u32)?;
    a.int(0x2F)?;
    a.mov(word_ptr(XMS), bx)?;
    a.mov(word_ptr(XMS + 2), es)?;
    a.pop(es)?;
    a.mov(ah, 9u32)?;
    a.mov(dx, 16u32)?;
    xms(a)?;
    a.mov(word_ptr(HANDLE), dx)?;
    for (name, file) in [(FILM_NAME, FILE), (SLOW_NAME, SLOW)] {
        a.mov(dx, name as u32)?;
        dos(a, 0x3D00)?;
        a.mov(word_ptr(file), ax)?;
    }

    // Mode 13h: palette index 0 everywhere, and a bar of index 15 above.
    a.mov(ax, 0x13u32)?;
    a.int(0x10)?;
    a.mov(ax, 0xA000u32)?;
    a.mov(es, ax)?;
    a.xor(di, di)?;
    a.mov(ax, 0x0F0Fu32)?;
    a.mov(cx, 320 * 20 / 2u32)?;
    a.rep().stosw()?;

    // Reset, the routine with the words on the stack, the film by the
    // index key 0, and play it to its end, keeping the last picture.
    driver(a, 0x0E, 0)?;
    a.mov(dx, cs)?;
    a.mov(ax, ROUTINE as u32)?;
    driver(a, 0x0B, 0x2000)?;
    a.mov(dx, TOKEN >> 16)?;
    a.mov(ax, TOKEN & 0xFFFF)?;
    a.mov(bl, 0)?;
    driver(a, 1, 2)?;
    a.mov(word_ptr(FILM), ax)?;
    for (item, value) in [(0x40C, 0u32), (0x40D, 0), (0x409, 0), (0x40E, 4)] {
        a.mov(bl, byte_ptr(FILM))?;
        a.xor(dx, dx)?;
        a.mov(ax, value)?;
        driver(a, 9, item)?;
    }
    a.mov(bl, byte_ptr(FILM))?;
    driver(a, 3, 1)?;

    // Until it stands: read from a slow disk, over and over.
    let mut again = a.create_label();
    let mut good = a.create_label();
    a.set_label(&mut again)?;
    a.mov(bx, word_ptr(SLOW))?;
    a.xor(cx, cx)?;
    a.xor(dx, dx)?;
    dos(a, 0x4200)?;
    a.mov(bx, word_ptr(SLOW))?;
    a.mov(cx, 0x2000u32)?;
    a.mov(dx, SLOW_BUFFER as u32)?;
    dos(a, 0x3F00)?;
    a.push(ds)?;
    a.pop(es)?;
    a.cmp(ax, 0x2000u32)?;
    a.jne(good)?; // (counted below)
    a.mov(di, SLOW_BUFFER as u32)?;
    a.mov(cx, 0x2000u32)?;
    a.mov(al, 0x42u32)?;
    a.repe().scasb()?;
    a.set_label(&mut good)?;
    a.setne(byte_ptr(BAD + 1))?;
    a.mov(al, byte_ptr(BAD + 1))?;
    a.or(byte_ptr(BAD), al)?;
    a.mov(bl, byte_ptr(FILM))?;
    driver(a, 0x0A, 0x204)?;
    a.mov(word_ptr(LAST_STATE), ax)?;
    a.cmp(ax, 4u32)?;
    a.je(again)?;

    // The picture stays a second, by the timer.
    let mut wait = a.create_label();
    a.xor(ax, ax)?;
    a.mov(es, ax)?;
    a.mov(si, word_ptr(0x46C).es())?;
    a.add(si, 18)?;
    a.set_label(&mut wait)?;
    a.cmp(word_ptr(0x46C).es(), si)?;
    a.jne(wait)?;

    a.mov(bl, byte_ptr(FILM))?;
    driver(a, 2, 0)?;
    a.mov(dx, OUT_NAME as u32)?;
    a.xor(cx, cx)?;
    dos(a, 0x3C00)?;
    a.mov(bx, ax)?;
    a.mov(dx, OUT as u32)?;
    a.mov(cx, OUT_LEN as u32)?;
    dos(a, 0x4000)?;
    a.mov(ax, 3u32)?;
    a.int(0x10)?;
    dos(a, 0x4C00)
}

/// The routine: event, handle and the value's two words on the stack.
fn routine(a: &mut CodeAssembler) -> Result<(), IcedError> {
    let mut other = a.create_label();
    let mut moved = a.create_label();
    a.push(bp)?;
    a.mov(bp, sp)?;
    a.push(ds)?;
    a.push(es)?;
    a.push(si)?;
    a.push(di)?;
    a.push(cs)?;
    a.pop(ds)?;
    a.mov(bx, word_ptr(bp + 6))?;
    a.shl(bx, 1)?;
    a.inc(word_ptr(bx + OUT as i32))?;
    a.cmp(bx, 2 * 2)?;
    a.je(moved)?;
    // Opening: the value it was opened with, or it is refused.
    a.cmp(bx, 4 * 2)?;
    a.jne(other)?;
    a.mov(ax, word_ptr(bp + 10))?;
    a.xor(ax, TOKEN & 0xFFFF)?;
    a.mov(dx, word_ptr(bp + 12))?;
    a.xor(dx, TOKEN >> 16)?;
    a.or(ax, dx)?;
    let mut done = a.create_label();
    a.jmp(done)?;

    // Bytes: 4 KB of the file from the value on, into extended memory at
    // the offset `PIECE`.
    a.set_label(&mut moved)?;
    a.mov(bx, word_ptr(FILE))?;
    a.mov(dx, word_ptr(bp + 10))?;
    a.mov(cx, word_ptr(bp + 12))?;
    dos(a, 0x4200)?;
    a.mov(cx, PIECE as u32)?;
    a.mov(dx, BUFFER as u32)?;
    dos(a, 0x3F00)?;
    a.push(ax)?;
    a.mov(word_ptr(MOVE), PIECE as u32)?;
    a.mov(word_ptr(MOVE + 2), 0u32)?;
    a.mov(word_ptr(MOVE + 4), 0u32)?;
    a.mov(word_ptr(MOVE + 6), BUFFER as u32)?;
    a.mov(word_ptr(MOVE + 8), ds)?;
    a.mov(ax, word_ptr(HANDLE))?;
    a.mov(word_ptr(MOVE + 10), ax)?;
    a.mov(word_ptr(MOVE + 12), PIECE as u32)?;
    a.mov(word_ptr(MOVE + 14), 0u32)?;
    a.mov(si, MOVE as u32)?;
    a.mov(ah, 0x0Bu32)?;
    xms(a)?;
    a.mov(dx, 2u32)?;
    a.mov(ax, word_ptr(HANDLE))?;
    a.mov(bl, byte_ptr(bp + 8))?;
    driver(a, 9, 0x307)?;
    a.mov(ax, PIECE as u32)?;
    a.xor(dx, dx)?;
    a.mov(bl, byte_ptr(bp + 8))?;
    driver(a, 9, 0x303)?;
    a.pop(ax)?;
    a.xor(dx, dx)?;
    a.mov(bl, byte_ptr(bp + 8))?;
    driver(a, 9, 0x304)?;
    a.set_label(&mut other)?;
    a.xor(ax, ax)?;
    a.set_label(&mut done)?;
    a.pop(di)?;
    a.pop(si)?;
    a.pop(es)?;
    a.pop(ds)?;
    a.pop(bp)?;
    a.retf()
}

/// A machine with the card, and the program and its film on C:.
fn machine(dir: &Path, film: &[u8]) -> Box<Cpu> {
    std::fs::write(dir.join("PLAY.COM"), program()).unwrap();
    std::fs::write(dir.join("FILM.MPG"), film).unwrap();
    std::fs::write(dir.join("SLOW.DAT"), [0x42; 0x2000]).unwrap();
    let mut cpu = Cpu::new(dir.to_path_buf());
    cpu.bus.set_cycles_per_ms(3000);
    let slow = DiskSettings {
        hard_disk_speed: DiskSpeed::Slow,
        ..Default::default()
    };
    cpu.bus.set_disk_settings(slow);
    cpu.bus.configure_reelmagic(true);
    cpu.load_shell();
    cpu
}

/// Run until `done`, or for `seconds` of emulated time.
fn run(cpu: &mut Cpu, seconds: f64, mut done: impl FnMut(&mut Cpu) -> bool) -> bool {
    let end = cpu.bus.clock.now_micros() + (seconds * 1e6) as u64;
    while cpu.bus.clock.now_micros() < end {
        if done(cpu) {
            return true;
        }
        let batch = cpu.bus.clock.icount + 3000;
        cpu.bus.start_batch(batch);
        exec::run_batch(cpu, &mut NoHook, false);
    }
    false
}

fn ended(cpu: &mut Cpu) -> bool {
    !cpu.batch.is_active() && cpu.pending_command.is_none() && cpu.shell_idle()
}

/// The picture's middle, and a pixel of the bar above.
fn pixels(cpu: &mut Cpu) -> ([u8; 3], [u8; 3]) {
    let frame = scenario::frame(&mut cpu.bus);
    let (w, h) = (frame.width as usize, frame.height as usize);
    let at = |y: usize| {
        let p = &frame.rgba[(y * w + w / 2) * 4..];
        [p[0], p[1], p[2]]
    };
    (at(h / 2), at(h / 20))
}

/// The grey a picture's luma comes out as.
fn grey(n: usize) -> i32 {
    (sample::luma(n) as i32 - 16) * 255 / 219
}

#[test]
fn a_program_plays_a_film_that_its_routine_brings() {
    let dir = TempDir::new("reelmagic-events");
    let mut cpu = machine(&dir, &sample::film(50));
    cpu.queue_batch_lines(["FMPDRV", "PLAY"]);
    let showing = |cpu: &mut Cpu| matches!(pixels(cpu), (film, [252, 252, 252]) if film != [0; 3]);
    let shows = run(&mut cpu, 20.0, showing);
    let out = std::fs::read(dir.join("OUT.BIN"));
    assert!(
        shows,
        "{:?}, exit code {}, {out:?}",
        pixels(&mut cpu),
        cpu.errorlevel
    );

    // A second in, the film is where its time stamps say, behind the bar.
    let start = pixels(&mut cpu).0;
    let first = (0..3).any(|n| (start[0] as i32 - grey(n)).abs() <= 4);
    assert!(first, "{start:?}");
    cpu.bus.audio_catch_up();
    cpu.bus.audio_out.clear();
    run(&mut cpu, 0.4, |_| false);
    let (film, bar) = pixels(&mut cpu);
    assert_eq!(bar, [252; 3]);
    let near = (9..=13).any(|n| (film[0] as i32 - grey(n)).abs() <= 4);
    assert!(near, "{film:?}");
    cpu.bus.audio_catch_up();
    let loudest = cpu.bus.audio_out.iter().map(|s| s.unsigned_abs()).max();
    assert!(loudest > Some(4000), "{loudest:?}");

    // A state from the middle plays on to the same end.
    let state = savestate::machine::save(&cpu);
    let mut other = machine(&dir, &sample::film(50));
    savestate::machine::load(&mut other, &state).unwrap();
    for cpu in [&mut cpu, &mut other] {
        run(cpu, 0.5, |_| false);
    }
    assert_eq!(pixels(&mut cpu), pixels(&mut other));

    drop(other);
    assert!(run(&mut cpu, 20.0, ended));
    let out = std::fs::read(dir.join("OUT.BIN")).unwrap();
    let count = |event: usize| u16::from_le_bytes([out[2 * event], out[2 * event + 1]]);
    // It moved to its start when it was opened and when it played, and
    // stopped at its end and when it was closed, before the file was
    // written. Bytes came as often as 4 KB go into the film.
    assert_eq!([3, 4, 5, 7].map(count), [2, 1, 1, 2]);
    let pieces = std::fs::metadata(dir.join("FILM.MPG")).unwrap().len() / PIECE as u64;
    let asked = count(2) as u64;
    assert!(
        (pieces..=pieces + 3).contains(&asked),
        "{asked} for {pieces}"
    );
    // Reading ahead comes after each of them, and after each move.
    assert_eq!(count(1), count(2) + 2);
    assert_eq!(out[(LAST_STATE - OUT) as usize], 1, "paused at its end");
    assert_eq!(out[(BAD - OUT) as usize], 0, "the program's own reads");
    assert_eq!(cpu.bus.sync_film(), None, "the film closed");
}

fn text(cpu: &Cpu) -> String {
    let rows = cpu.bus.vga.vram_text.chunks(160).take(25);
    rows.map(|row| {
        row.iter()
            .step_by(2)
            .map(|&b| b as char)
            .collect::<String>()
            + "\n"
    })
    .collect()
}

/// The driver's own program, as the discs' loaders use it.
#[test]
fn the_driver_stays_resident_once_and_goes() {
    let dir = TempDir::new("reelmagic-load");
    // The one on a game's disc isn't run.
    std::fs::write(dir.join("FMPDRV.EXE"), b"MZ but no program").unwrap();
    let mut cpu = machine(&dir, &[]);
    let vector = |cpu: &Cpu| cpu.bus.read_32(0x80 * 4);
    let line = |cpu: &mut Cpu, line: &str, level: u8| {
        cpu.queue_batch_lines(["CLS", line]);
        assert!(run(cpu, 5.0, ended), "{line}");
        assert_eq!(cpu.errorlevel, level, "{line}: {}", text(cpu));
        text(cpu)
    };
    assert!(line(&mut cpu, "C:\\FMPDRV.EXE", 0).contains("driver installed"));
    assert_ne!(vector(&cpu), 0);
    assert!(line(&mut cpu, "FMPDRV", 1).contains("installed already"));
    assert!(line(&mut cpu, "FMPDRV /u", 0).contains("removed"));
    assert_eq!(vector(&cpu), 0);
    assert!(line(&mut cpu, "FMPDRV /u", 1).contains("isn't installed"));
}

/// Without the setting there is nothing of it to find.
#[test]
fn a_machine_without_the_card_shows_none() {
    let dir = TempDir::new("reelmagic-off");
    let mut cpu = machine(&dir, &[]);
    let ask = |cpu: &mut Cpu| {
        cpu.set_ax(0x9800);
        cpu.set_bx(0);
        rust_dos::interrupts::int2f::handle(cpu);
        cpu.ax()
    };
    assert_eq!(ask(&mut cpu), 0x524D);
    assert!(cpu.bus.disk.is_file("Z:\\FMPDRV.EXE"));
    cpu.bus.configure_reelmagic(false);
    assert_eq!(ask(&mut cpu), 0x9800);
    assert!(!cpu.bus.disk.is_file("Z:\\FMPDRV.EXE"));
}
