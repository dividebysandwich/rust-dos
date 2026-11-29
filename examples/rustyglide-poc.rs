//! Headless Redguard runner that sends the DOS Voodoo mirror to wgpu.
use rust_dos::{
    cpu::{CoreMode, Cpu},
    exec::{ExecHook, StopReason},
    voodoo::{Board, mirror},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[path = "rustyglide/adapter.rs"]
mod adapter;
use adapter::Backend;

struct Hook;
impl ExecHook for Hook {
    fn before_exec(&mut self, _: &Cpu, _: usize, _: &[u8]) -> bool {
        false
    }
}
fn png(path: &Path, size: (u32, u32), pixels: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let mut e = png::Encoder::new(std::fs::File::create(path)?, size.0, size.1);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()?.write_image_data(pixels)?;
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let dir = PathBuf::from(
        args.get(1)
            .ok_or("usage: rustyglide-poc GAME_COPY OUTPUT [SECONDS] [continue]")?,
    );
    let out = PathBuf::from(args.get(2).ok_or("missing OUTPUT")?);
    std::fs::create_dir_all(&out)?;
    let seconds: u64 = args.get(3).map(|s| s.parse()).transpose()?.unwrap_or(60);
    let mut cpu = Cpu::with_memory(dir, 64);
    cpu.core = CoreMode::Dynamic;
    cpu.bus.log_hook = Some(Box::new(|line| eprintln!("{line}")));
    cpu.bus.configure_voodoo(Some(Board::Standard));
    cpu.bus.voodoo.as_mut().unwrap().set_mirror(true);
    cpu.load_shell();
    rust_dos::voodoo::overlay::provide(&mut cpu.bus);
    assert!(
        cpu.load_executable("RGFX.EXE", None),
        "could not load RGFX.EXE"
    );
    let mut backend = Backend::new()?;
    let started = Instant::now();
    let mut frames = 0;
    let mut hook = Hook;
    let gameplay = args.get(4).is_some_and(|s| s == "continue");
    let events = [
        (20.0, 0x1c, false, true),
        (20.15, 0x1c, false, false),
        (40.0, 0x48, true, true),
        (41.0, 0x48, true, false),
        (45.0, 0x4d, true, true),
        (45.5, 0x4d, true, false),
    ];
    let mut event = 0;
    let mut stage = 0;
    let mut failure = None;
    while started.elapsed() < Duration::from_secs(seconds) {
        let elapsed = started.elapsed().as_secs_f64();
        while gameplay && event < events.len() && elapsed >= events[event].0 {
            let (_, scan, extended, down) = events[event];
            rust_dos::keyboard::key_event(&mut cpu.bus, scan, extended, down, None);
            eprintln!("input elapsed={elapsed:.3} scan={scan:#x} down={down}");
            event += 1;
        }
        if stage < 3 && elapsed >= [19.0, 39.0, 49.0][stage] {
            if let Some((size, pixels)) = backend.picture() {
                png(
                    &out.join(["menu.png", "continued.png", "moved.png"][stage]),
                    size,
                    &pixels,
                )?;
            }
            stage += 1;
        }
        let end = cpu.bus.clock.icount.saturating_add(250_000);
        cpu.bus.start_batch(end);
        let reason = rust_dos::exec::run_batch(&mut cpu, &mut hook, false);
        if let Some(frame) = cpu.bus.voodoo.as_mut().unwrap().take_mirror() {
            frames += 1;
            if let Err(e) = backend.run(frame) {
                failure = Some(format!(
                    "mirror frame {frames}, draws {}: {e}",
                    backend.draws
                ));
                break;
            }
        }
        if matches!(reason, StopReason::Exit | StopReason::ShellReloaded) {
            eprintln!("stopped: {reason:?}");
            break;
        }
    }
    if let Some((size, pixels)) = backend.picture() {
        png(&out.join("rustyglide.png"), size, &pixels)?;
    }
    let size = rust_dos::video::frame_size(&cpu.bus);
    let mut software = rust_dos::video::Frame::new(size.0, size.1);
    rust_dos::video::render_screen(&mut software, &cpu.bus);
    png(&out.join("vga-diagnostic.png"), size, &software.rgba)?;
    let text = cpu
        .bus
        .text_mem()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| {
            if v[0].is_ascii_graphic() || v[0] == b' ' {
                v[0] as char
            } else {
                ' '
            }
        })
        .collect::<String>();
    std::fs::write(out.join("dos-text.txt"), text)?;
    println!(
        "elapsed={:?} icount={} frames={frames} draws={} vertices={} state={:?}",
        started.elapsed(),
        cpu.bus.clock.icount,
        backend.draws,
        backend.vertices,
        cpu.state
    );
    if let Some(error) = failure {
        return Err(error.into());
    }
    Ok(())
}
