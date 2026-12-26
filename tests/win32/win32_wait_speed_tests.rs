//! Programs that wait for a time in a loop, at a speed `cycles=auto`
//! picks and in batches of a frame, as they run in play. Nearly all of
//! the wait is to be skipped: a frontend that stops the machine more
//! often than its own timers do cuts the proofs of such loops short, and
//! the host then runs the passes (#5013).

use iced_x86::code_asm::*;
use rust_dos::cpu::{CoreMode, Cpu, HostConsole};
use rust_dos::exec::{NoHook, StopReason, run_batch};
use rust_dos::soundguard::SoundGuard;
use rust_dos_pe::{self as pe, Builder, Imp};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// The speed `auto` gave Grom, in instructions a millisecond, and a frame
/// of 1/60 s at it.
const SPEED: u32 = 177_000;
const FRAME: u64 = SPEED as u64 * 1000 / 60;
/// How long each program waits.
const WAIT_MS: u32 = 500;

#[derive(Clone, Copy, Debug)]
enum Clock {
    TickCount,
    MultimediaTime,
    /// Read into the stack, at `PIT_HZ` counts a second.
    PerformanceCounter,
}

/// A program that waits `WAIT_MS` by `clock` and ends with 2Ah.
fn wait_by(clock: Clock) -> Result<Vec<u8>, IcedError> {
    const BASE: u32 = 0x40_0000;
    let (dll, name, wait) = match clock {
        Clock::TickCount => ("KERNEL32.DLL", "GetTickCount", WAIT_MS),
        Clock::MultimediaTime => ("WINMM.DLL", "timeGetTime", WAIT_MS),
        Clock::PerformanceCounter => {
            let counts = rust_dos::timer::PIT_HZ * WAIT_MS as u64 / 1000;
            ("KERNEL32.DLL", "QueryPerformanceCounter", counts as u32)
        }
    };
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let iat = b.imports(&[
        ("KERNEL32.DLL", &[Imp::Name("ExitProcess")]),
        (dll, &[Imp::Name(name)]),
    ]);
    let exit = dword_ptr(iat[0][0] as u64);
    let read = dword_ptr(iat[1][0] as u64);
    let rva = b.next_rva();
    let mut a = CodeAssembler::new(32)?;
    // The clock's low half into EAX.
    let now = |a: &mut CodeAssembler| {
        if let Clock::PerformanceCounter = clock {
            a.push(esp)?;
            a.call(read)?;
            a.mov(eax, dword_ptr(esp))
        } else {
            a.call(read)
        }
    };
    let mut wait_on = a.create_label();
    a.sub(esp, 8)?;
    now(&mut a)?;
    a.mov(ebx, eax)?;
    a.set_label(&mut wait_on)?;
    now(&mut a)?;
    a.sub(eax, ebx)?;
    a.cmp(eax, wait as i32)?;
    a.jb(wait_on)?;
    a.push(0x2A)?;
    a.call(exit)?;
    let code = a.assemble((BASE + rva) as u64)?;
    b.section(
        ".text",
        &code,
        pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ,
    );
    b.entry(rva);
    Ok(b.build())
}

/// Run `clock`'s program in batches of a frame until it ends. Gives the
/// milliseconds the machine ran for, and the share of the wait's
/// instructions that were skipped. With `looks`, every batch hands over its
/// sound (`soundwatch`) as often as another thread can ask for it.
fn run(clock: Clock, looks: bool) -> (u64, f64) {
    let name = format!("rust-dos-wait-{clock:?}-{looks}-{}", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("WAIT.EXE"), wait_by(clock).unwrap()).unwrap();
    let mut cpu = Cpu::new(path.clone());
    cpu.core = CoreMode::Dynamic;
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(HostConsole::default());
    cpu.bus.set_cycles_per_ms(SPEED);
    cpu.load_shell();
    assert!(cpu.load_executable("WAIT.EXE", None));
    let ask = cpu.bus.audio_feed.looks.asker();
    let over = Arc::new(AtomicBool::new(!looks));
    let stop = over.clone();
    let asking = std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            ask();
            std::hint::spin_loop();
        }
    });
    let start = cpu.bus.clock.now_ns();
    let ended = (0..100).any(|_| {
        cpu.bus.start_batch(cpu.bus.clock.icount + FRAME);
        if looks {
            let now = Instant::now();
            let guard = SoundGuard::new(&mut cpu.bus, now, 20_000);
            cpu.bus.audio_feed.looks.begin(guard, now);
        }
        let reason = run_batch(&mut cpu, &mut NoHook, false);
        let ns = cpu.bus.clock.now_ns();
        cpu.bus.audio_feed.looks.end(Instant::now(), ns);
        reason == StopReason::ShellReloaded
    });
    over.store(true, Ordering::Relaxed);
    asking.join().unwrap();
    assert!(ended, "{clock:?}: the program didn't end");
    assert_eq!(cpu.errorlevel, 0x2A, "{clock:?}");
    let ms = (cpu.bus.clock.now_ns() - start) / 1_000_000;
    let wait = SPEED as f64 * WAIT_MS as f64;
    let share = cpu.bus.observe.stats.skipped as f64 / wait;
    drop(cpu);
    fs::remove_dir_all(path).unwrap();
    (ms, share)
}

/// The clocks that count milliseconds are skipped whole. The performance
/// counter moves on in every pass, and its proof costs more: 90 % of the
/// wait is skipped. Stopping every 177,000 instructions left 3 % of it,
/// as its proofs found too little to skip before the next stop, and the
/// loop backed off.
#[test]
fn a_wait_at_the_speed_auto_picks_is_skipped() {
    for (clock, least) in [
        (Clock::TickCount, 0.98),
        (Clock::MultimediaTime, 0.98),
        (Clock::PerformanceCounter, 0.85),
    ] {
        for looks in [false, true] {
            let (ms, share) = run(clock, looks);
            assert!((499..=505).contains(&ms), "{clock:?}, {looks}: {ms} ms");
            assert!(share > least, "{clock:?}, {looks}: {share:.3} skipped");
        }
    }
}
