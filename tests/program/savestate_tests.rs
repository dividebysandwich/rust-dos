//! Save states of a running machine: a machine a state is loaded into
//! goes on exactly as the one that saved it, whatever it was doing, and a
//! state that can't be loaded leaves the machine as it was.

use crate::dyndiff;
use crate::pmrig;

use chrono::NaiveDate;
use iced_x86::code_asm::*;
use pmrig::*;
use rust_dos::cpu::Cpu;
use rust_dos::exec::{self, NoHook};
use rust_dos::interrupts::int10;
use rust_dos::joystick::{JoystickSettings, JoystickType};
use rust_dos::savestate::{StateError, machine};
use rust_dos::video::adapter::{Adapter, VideoSetup};
use rust_dos::video::vesa_setup::VesaSetup;
use rust_dos::video::{self, Frame, bios};
use std::fs;
use std::path::{Path, PathBuf};

fn fix_time() {
    let at = NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 34, 56).unwrap();
    rust_dos::hosttime::fix(Some(at));
}

fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let base = PathBuf::from("target/test_savestate").join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        fs::write(base.join(file), bytes).unwrap();
    }
    base
}

fn machine_in(dir: &Path) -> Box<Cpu> {
    let mut cpu = Cpu::new(dir.to_path_buf());
    cpu.bus.set_cycles_per_ms(1000);
    cpu.load_shell();
    cpu
}

/// Run a millisecond of emulated time.
fn run_ms(cpu: &mut Cpu) {
    let end = cpu.bus.clock.icount + 1000;
    cpu.bus.start_batch(end);
    exec::run_batch(cpu, &mut NoHook, false);
}

/// A program that prints a dot on each of 40 timer ticks, waiting for
/// them with HLT, then waits for a key and exits with 3.
fn dots_program() -> Vec<u8> {
    let mut a = CodeAssembler::new(16).unwrap();
    let mut next = a.create_label();
    a.mov(cx, 40u32).unwrap();
    a.set_label(&mut next).unwrap();
    a.mov(ah, 2u32).unwrap();
    a.mov(dl, b'.' as u32).unwrap();
    a.int(0x21).unwrap();
    a.hlt().unwrap();
    a.loop_(next).unwrap();
    a.mov(ah, 0u32).unwrap();
    a.int(0x16).unwrap();
    a.mov(ax, 0x4C03u32).unwrap();
    a.int(0x21).unwrap();
    a.assemble(0x100).unwrap()
}

/// The text screen, from the BIOS's text memory.
fn screen(cpu: &Cpu) -> String {
    cpu.bus.vga.vram_text.chunks(2).take(80 * 25).map(|cell| if cell[0] == 0 { ' ' } else { cell[0] as char }).collect()
}

#[test]
fn a_loaded_dos_machine_goes_on_as_the_one_that_saved_it() {
    fix_time();
    let dir = scratch(
        "dos",
        &[
            ("DOTS.COM", &dots_program()),
            ("RUN.BAT", b"@echo off\r\ndots\r\nif errorlevel 3 echo three\r\necho done\r\n"),
        ],
    );
    let mut a = machine_in(&dir);
    a.pending_command = Some("RUN".to_string());
    for _ in 0..800 {
        run_ms(&mut a);
    }
    assert!(a.batch.is_active() && a.current_psp != 0, "the batch file's program runs");

    // The state goes into a fresh machine, and back into the one that
    // saved it, so both start with empty caches.
    let state = machine::save(&a);
    let mut b = machine_in(&dir);
    machine::load(&mut b, &state).unwrap();
    machine::load(&mut a, &state).unwrap();
    assert!(machine::save(&b) == state, "a loaded state saves as the same bytes");

    let enter = rust_dos::keyboard::lookup("enter").unwrap();
    for n in 0..4000 {
        for cpu in [&mut a, &mut b] {
            if n == 2500 {
                rust_dos::keyboard::apply_key(&mut cpu.bus, enter, enter.ascii, true);
            }
            if n == 2550 {
                rust_dos::keyboard::apply_key(&mut cpu.bus, enter, enter.ascii, false);
            }
            run_ms(cpu);
        }
        let (sa, sb) = (dyndiff::State::of(&a), dyndiff::State::of(&b));
        assert!(sa == sb, "diverged after {} ms:\n{}", n, sa.diff(&sb));
        if let Some(difference) = dyndiff::memory_difference(&a, &b) {
            panic!("diverged after {} ms: {}", n, difference);
        }
        if n % 500 == 0 {
            assert!(machine::save(&a) == machine::save(&b), "the states diverged after {} ms", n);
        }
    }
    assert!(!b.batch.is_active(), "the batch file ended");
    let text = screen(&b);
    assert!(text.contains("three") && text.contains("done"), "{}", text.trim_end());
}

#[test]
fn a_loaded_protected_mode_machine_goes_on_as_the_one_that_saved_it() {
    fix_time();
    let mut rig = Rig::new();
    rig.handler(0x08, 0, |a| {
        a.push(eax)?;
        a.inc(edi)?;
        a.mov(al, 0x20)?;
        a.out(0x20, al)?;
        a.pop(eax)?;
        a.iretd()
    });
    let code = asm32(CODE, |a| {
        a.mov(al, 0xFE)?;
        a.out(0x21, al)?;
        a.mov(al, 0x34)?;
        a.out(0x43, al)?;
        a.mov(al, 0x00)?;
        a.out(0x40, al)?;
        a.mov(al, 0x01)?;
        a.out(0x40, al)?;
        a.xor(edi, edi)?;
        a.mov(ecx, 100_000u32)?;
        a.sti()?;
        let mut top = a.create_label();
        a.set_label(&mut top)?;
        a.mov(eax, ecx)?;
        a.imul_3(eax, eax, 7)?;
        a.xor(dword_ptr(DATA), eax)?;
        a.fild(dword_ptr(DATA))?;
        a.fstp(dword_ptr(DATA + 8))?;
        a.dec(ecx)?;
        a.jnz(top)?;
        a.cli()?;
        a.hlt()
    });
    rig.load(CODE, &code);
    rig.enter_pm();
    let mut a = rig.cpu;
    for _ in 0..100 {
        dyndiff::batch(&mut a, 5_000, true);
    }
    assert!(a.edi() > 0 && a.ecx() != 0, "the timer interrupts the loop");

    // A machine that never ran the program (with every interrupt masked,
    // as the rig starts) gets all it needs from the state: the descriptor
    // tables in RAM, the segment caches, the PIC's and the PIT's
    // programming.
    let state = machine::save(&a);
    let mut b = Rig::new().cpu;
    machine::load(&mut b, &state).unwrap();
    machine::load(&mut a, &state).unwrap();
    dyndiff::lockstep_with(&mut a, &mut b, 400, 5_000, true, |_, _| {}).unwrap();
    assert_eq!(b.ecx(), 0, "the loop ran to the end");
}

#[test]
fn a_state_that_cant_be_loaded_leaves_the_machine_as_it_was() {
    fix_time();
    let dir = scratch("refused", &[]);
    let mut small = Cpu::with_memory(dir.clone(), 4);
    small.load_shell();
    let before = machine::save(&small);

    // Cut short after its memory: the machine had taken the state's size.
    let state = machine::save(&machine_in(&dir));
    assert_eq!(machine::load(&mut small, &state[..state.len() - 20]), Err(StateError::Truncated));
    assert_eq!(small.bus.ram().len(), 4 << 20);
    assert!(machine::save(&small) == before, "a 16 MB state cut short leaves a 4 MB machine alone");

    // A failed load of the same size must undo both register and
    // memory writes. Give the running machine newer values to lose.
    small.set_bx(0xBEEF);
    small.bus.write_16(0x50000, 0x1234);
    let newer = machine::save(&small);
    assert_eq!(
        machine::load(&mut small, &before[..before.len() - 20]),
        Err(StateError::Truncated)
    );
    assert_eq!(small.bx(), 0xBEEF);
    assert_eq!(small.bus.read_16(0x50000), 0x1234);
    assert!(machine::save(&small) == newer, "same-size rollback");
}

#[test]
fn a_state_brings_its_memory_size() {
    fix_time();
    let dir = scratch("memsize", &[]);
    let mut small = Cpu::with_memory(dir.clone(), 4);
    small.load_shell();
    let own = machine::save(&small);

    let mut big = machine_in(&dir);
    run_ms(&mut big);
    let state = machine::save(&big);
    machine::load(&mut small, &state).unwrap();
    assert_eq!(small.bus.ram().len(), 16 << 20);
    assert!(machine::save(&small) == state, "the 4 MB machine is the 16 MB one");
    run_ms(&mut small);
    run_ms(&mut big);
    assert!(machine::save(&small) == machine::save(&big), "and runs on as it does");

    machine::load(&mut small, &own).unwrap();
    assert_eq!(small.bus.ram().len(), 4 << 20);
    assert!(machine::save(&small) == own, "and goes back to 4 MB");
}

/// The mouse as a joystick keeps its place through a state while a program
/// steers with it, though the program has the cursor back in the middle.
#[test]
fn a_state_keeps_the_mouse_joystick_that_a_program_steers() {
    fix_time();
    let dir = scratch("mouse_joystick", &[]);
    let mouse_machine = || {
        let mut cpu = machine_in(&dir);
        cpu.bus.set_joystick(JoystickSettings {
            kind: JoystickType::Mouse,
            ..Default::default()
        });
        cpu
    };
    let mut a = mouse_machine();
    let now = a.bus.clock.now_ns();
    a.bus.mouse.note_steering(now);
    a.bus.mouse.set_position(639, 0);
    a.bus.mouse.warp(320, 100);
    let stick = a.bus.mouse_stick();
    assert_eq!(stick.at, (639, 0));

    let state = machine::save(&a);
    let mut b = mouse_machine();
    machine::load(&mut b, &state).unwrap();
    assert_eq!(b.bus.mouse_stick(), stick);
    assert_eq!((b.bus.mouse.x, b.bus.mouse.y), (320, 100));
}

/// A machine with `adapter`, at the prompt.
fn video_machine(adapter: Adapter) -> Box<Cpu> {
    let mut cpu = Cpu::new(PathBuf::from("."));
    cpu.bus.set_cycles_per_ms(1000);
    bios::install(&mut cpu.bus, VideoSetup { adapter, ..Default::default() });
    cpu.load_shell();
    cpu
}

fn picture(cpu: &mut Cpu) -> Vec<u8> {
    let (width, height) = video::frame_size(&cpu.bus);
    let mut frame = Frame::new(width, height);
    cpu.bus.vga.mark_dirty_full();
    video::render_screen(&mut frame, &cpu.bus);
    frame.rgba
}

/// INT 10h with AX and BX.
fn int10(cpu: &mut Cpu, ax_value: u16, bx_value: u16) {
    cpu.set_ax(ax_value);
    cpu.set_bx(bx_value);
    int10::handle(cpu);
}

/// Save `a`, load the state into a fresh machine with the same adapter,
/// and check that it shows the same picture and saves the same state.
fn shows_the_same_after_a_load(what: &str, adapter: Adapter, a: &mut Cpu) {
    let before = picture(a);
    let colours: std::collections::HashSet<&[u8]> = before.chunks(4).collect();
    assert!(colours.len() > 1, "{}: the picture has something in it", what);
    let state = machine::save(a);
    let mut b = video_machine(adapter);
    assert!(picture(&mut b) != before, "{}: the fresh machine shows something else", what);
    machine::load(&mut b, &state).unwrap();
    assert!(machine::save(&b) == state, "{}: the loaded state saves as the same bytes", what);
    assert!(picture(&mut b) == before, "{}: the loaded machine shows the same picture", what);
}

#[test]
fn a_loaded_machine_shows_the_same_picture() {
    // VGA 256 colours, with a palette of the program's own.
    let mut a = video_machine(Adapter::Vga);
    int10::set_mode(&mut a, 0x13);
    a.bus.io_write(0x3C8, 1);
    for value in [63, 20, 0] {
        a.bus.io_write(0x3C9, value);
    }
    for i in 0..64_000 {
        a.bus.write_8(0xA0000 + i, (i % 7) as u8);
    }
    shows_the_same_after_a_load("mode 13h", Adapter::Vga, &mut a);

    // VGA planes, written through the map mask, with a scrolled start.
    let mut a = video_machine(Adapter::Vga);
    int10::set_mode(&mut a, 0x12);
    for (plane, offset) in [(1u8, 0usize), (2, 4000), (4, 8000), (8, 12000)] {
        a.bus.io_write(0x3C4, 2);
        a.bus.io_write(0x3C5, plane);
        for i in 0..6000 {
            a.bus.write_8(0xA0000 + offset + i, 0xF0);
        }
    }
    a.bus.io_write(0x3D4, 0x0D);
    a.bus.io_write(0x3D5, 80);
    a.bus.vga.latch_start_address();
    shows_the_same_after_a_load("mode 12h", Adapter::Vga, &mut a);

    // VESA direct colour in the linear frame buffer, shown from a line on.
    let mut a = video_machine(Adapter::Svga);
    int10(&mut a, 0x4F02, 0x4111);
    for i in 0..640 * 400 {
        let pixel = ((i * 37) & 0xFFFF) as u16;
        a.bus.write_8(video::vbe::LFB_BASE + i * 2, pixel as u8);
        a.bus.write_8(video::vbe::LFB_BASE + i * 2 + 1, (pixel >> 8) as u8);
    }
    a.set_cx(0);
    a.set_dx(3);
    int10(&mut a, 0x4F07, 0);
    a.bus.vga.latch_start_address();
    shows_the_same_after_a_load("VESA 111h", Adapter::Svga, &mut a);

    // A mode of a size the user added, in more memory than the card has
    // without it: the state brings both.
    let mut a = video_machine(Adapter::Svga);
    a.bus.vesa.modes = VesaSetup::parse_modes("1920x1080x32").unwrap();
    a.bus.fit_vesa();
    let number = a.bus.vbe.added.last().unwrap().number;
    int10(&mut a, 0x4F02, 0x4000 | number);
    let last = video::vbe::LFB_BASE + 1920 * 1080 * 4 - 4;
    for i in 0..4 {
        a.bus.write_8(last + i, 0x80 + i as u8);
    }
    a.bus.vga.latch_start_address();
    let timing = a.bus.vga.timing();
    shows_the_same_after_a_load("VESA 1920x1080", Adapter::Svga, &mut a);
    let mut b = video_machine(Adapter::Svga);
    machine::load(&mut b, &machine::save(&mut a)).unwrap();
    assert_eq!((b.bus.vbe.memory, b.bus.vbe.vram.len()), (32 << 20, 32 << 20));
    assert_eq!(b.bus.vbe.added, a.bus.vbe.added);
    assert_eq!(b.bus.vga.timing(), timing);
    int10(&mut b, 0x4F02, 0x4000 | number);
    assert_eq!(b.ax(), 0x004F);
    // And a state of a machine without it takes both away.
    let mut plain = video_machine(Adapter::Svga);
    machine::load(&mut b, &machine::save(&mut plain)).unwrap();
    assert_eq!((b.bus.vbe.memory, b.bus.vbe.vram.len()), (4 << 20, 4 << 20));
    assert_eq!(b.bus.vbe.added, plain.bus.vbe.added);
    assert!(b.bus.vbe.added.iter().all(|m| m.width != 1920));
    // So does one with neither in it, as all were before the settings, up
    // to the next prompt: there the BIOS has what the settings give it.
    let settled = b.bus.vbe.added.clone();
    assert!(!settled.is_empty());
    plain.bus.vesa.modes = VesaSetup::parse_modes("none").unwrap();
    plain.bus.fit_vesa();
    let old = machine::save(&mut plain);
    assert!(!old.windows(4).any(|tag| tag == b"VESM"));
    machine::load(&mut b, &old).unwrap();
    assert_eq!((b.bus.vbe.memory, b.bus.vbe.vram.len()), (4 << 20, 4 << 20));
    assert!(b.bus.vbe.added.is_empty());
    bios::reset_for_shell(&mut b.bus);
    assert_eq!(b.bus.vbe.added, settled);

    // A larger mode without a setting: its own memory comes with it, and
    // goes with the mode.
    let mut a = video_machine(Adapter::Svga);
    int10(&mut a, 0x4F02, 0x411C);
    a.bus.write_8(video::vbe::LFB_BASE + 1600 * 1200 - 1, 15);
    a.bus.write_8(video::vbe::LFB_BASE + 3 * 1600 * 1200 - 1, 0x5A);
    a.bus.vga.latch_start_address();
    shows_the_same_after_a_load("VESA 11Ch", Adapter::Svga, &mut a);
    // Into a machine in text mode, in an old mode and in a mode with more.
    let saved = machine::save(&mut a);
    for before in [0x0003, 0x4101, 0x411E] {
        let mut b = video_machine(Adapter::Svga);
        int10(&mut b, 0x4F02, before);
        machine::load(&mut b, &saved).unwrap();
        let vbe = &b.bus.vbe;
        assert_eq!((vbe.memory, vbe.vram.len(), vbe.total), (8 << 20, 8 << 20, 4 << 20));
        assert_eq!(b.bus.read_8(video::vbe::LFB_BASE + 3 * 1600 * 1200 - 1), 0x5A);
        assert!(machine::save(&mut b) == saved, "{before:X}");
        int10(&mut b, 0x4F02, 0x4101);
        assert_eq!((b.bus.vbe.memory, b.bus.vbe.vram.len()), (4 << 20, 4 << 20));
    }

    // Text with colours, on the VGA and on a Hercules card.
    for adapter in [Adapter::Vga, Adapter::Hercules] {
        let mut a = video_machine(adapter);
        int10::set_mode(&mut a, if adapter == Adapter::Hercules { 0x07 } else { 0x03 });
        for (i, c) in b"Saved and loaded".iter().enumerate() {
            a.bus.write_8(0xB8000 + i * 2, *c);
            a.bus.write_8(0xB8000 + i * 2 + 1, 0x1E);
            a.bus.write_8(0xB0000 + i * 2, *c);
            a.bus.write_8(0xB0000 + i * 2 + 1, 0x0F);
        }
        shows_the_same_after_a_load(&format!("text on {:?}", adapter), adapter, &mut a);
    }

    // CGA 4 colours in the other palette, and the Tandy's 16 colours in
    // system memory.
    let mut a = video_machine(Adapter::Cga);
    int10::set_mode(&mut a, 0x04);
    a.bus.io_write(0x3D9, 0x21);
    for i in 0..8000 {
        a.bus.write_8(0xB8000 + i, 0x1B);
        a.bus.write_8(0xBA000 + i, 0xE4);
    }
    shows_the_same_after_a_load("CGA mode 4", Adapter::Cga, &mut a);

    let mut a = video_machine(Adapter::Tandy);
    int10::set_mode(&mut a, 0x09);
    for i in 0..0x8000 {
        a.bus.write_8(0xB8000 + i, (i * 13) as u8);
    }
    shows_the_same_after_a_load("Tandy mode 9", Adapter::Tandy, &mut a);
}

/// A machine at the prompt with the default Sound Blaster 16 and
/// Ultrasound, and the Tandy's sound chip.
fn sound_machine() -> Box<Cpu> {
    sound_machine_in(Path::new("."))
}

fn sound_machine_in(dir: &Path) -> Box<Cpu> {
    let mut cpu = Cpu::new(dir.to_path_buf());
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.configure_sound(Some(rust_dos::sb::SbConfig::default()), true);
    cpu.bus.configure_tandy_sound(rust_dos::sn76489::TandySound::On);
    cpu.load_shell();
    cpu
}

/// The sound of the millisecond since the last call.
fn sound(cpu: &mut Cpu) -> Vec<i16> {
    cpu.bus.audio_catch_up();
    cpu.bus.audio_out.drain(..).collect()
}

#[test]
fn a_loaded_machine_sounds_the_same() {
    fix_time();
    let mut a = sound_machine();
    let bus = &mut a.bus;
    // The Sound Blaster plays a sawtooth from memory over and over.
    for i in 0..4096 {
        bus.write_8(0x20000 + i, (i * 7) as u8);
    }
    bus.io_write(0x226, 1);
    bus.io_write(0x226, 0);
    let dsp = |bus: &mut rust_dos::bus::Bus, value: u8| bus.io_write(0x22C, value);
    dsp(bus, 0xD1);
    dsp(bus, 0x40);
    dsp(bus, 211);
    bus.io_write(0x0A, 0x05);
    bus.io_write(0x0C, 0x00);
    bus.io_write(0x0B, 0x59);
    for value in [0x00, 0x00, 0x02] {
        bus.io_write(if value == 0x02 { 0x83 } else { 0x02 }, value);
    }
    bus.io_write(0x03, 0xFF);
    bus.io_write(0x03, 0x0F);
    bus.io_write(0x0A, 0x01);
    dsp(bus, 0x48);
    dsp(bus, 0xFF);
    dsp(bus, 0x07);
    dsp(bus, 0x1C);
    // The FM chip holds a note.
    for (reg, value) in [(0x20, 0x01), (0x40, 0x10), (0x60, 0xF0), (0x80, 0x77), (0x23, 0x01), (0x43, 0x00), (0x63, 0xF0), (0x83, 0x77), (0xA0, 0x98), (0xB0, 0x31)] {
        bus.io_write(0x388, reg);
        bus.io_write(0x389, value);
    }
    // The Ultrasound loops a sample at a quarter of its volume.
    let gus = |bus: &mut rust_dos::bus::Bus, reg: u8, value: u16, wide: bool| {
        bus.io_write(0x343, reg);
        if wide {
            bus.io_write(0x344, value as u8);
        }
        bus.io_write(0x345, (value >> 8) as u8);
    };
    for addr in 0..256u32 {
        gus(bus, 0x43, addr as u16, true);
        gus(bus, 0x44, 0, false);
        bus.io_write(0x347, (addr * 3) as u8);
    }
    bus.io_write(0x342, 0);
    for (reg, sample) in [(0x02, 0u32), (0x04, 255), (0x0A, 0)] {
        let pos = sample << 9;
        gus(bus, reg, (pos >> 16) as u16 & 0x1FFF, true);
        gus(bus, reg + 1, pos as u16, true);
    }
    gus(bus, 0x01, 1 << 10, true);
    gus(bus, 0x09, 0xC000, true);
    gus(bus, 0x0D, 0x0300, false);
    gus(bus, 0x00, 0x0800, false);
    // The Tandy's chip holds a tone.
    for value in [0x8E, 0x0F, 0x92] {
        bus.io_write(0xC0, value);
    }
    for _ in 0..300 {
        run_ms(&mut a);
    }

    let state = machine::save(&a);
    let mut b = sound_machine();
    machine::load(&mut b, &state).unwrap();
    machine::load(&mut a, &state).unwrap();
    assert!(machine::save(&b) == state, "a loaded state saves as the same bytes");
    let mut loudest = 0;
    for n in 0..300 {
        run_ms(&mut a);
        run_ms(&mut b);
        let (sa, sb) = (sound(&mut a), sound(&mut b));
        assert!(sa == sb, "the sound differs after {} ms", n);
        loudest = sa.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0).max(loudest);
        if n % 100 == 0 {
            assert!(machine::save(&a) == machine::save(&b), "the states diverged after {} ms", n);
        }
    }
    assert!(loudest > 1000, "there is something to hear: {}", loudest);
}

/// A machine at the prompt with a Game Blaster in place of the Sound
/// Blaster, or with none.
fn game_blaster_machine(with: bool) -> Box<Cpu> {
    let mut cpu = Cpu::new(Path::new(".").to_path_buf());
    cpu.bus.set_cycles_per_ms(1000);
    cpu.bus.configure_sound(None, true);
    let config = rust_dos::gameblaster::CmsConfig { base: 0x220, detection: true };
    cpu.bus.configure_cms(with.then_some(config));
    cpu.load_shell();
    cpu
}

/// The Game Blaster's chips and detection latch come back from a state,
/// and play on as they did; a machine without the card refuses the state.
#[test]
fn a_loaded_game_blaster_sounds_the_same() {
    fix_time();
    let mut a = game_blaster_machine(true);
    let bus = &mut a.bus;
    let mut set = |chip: u16, reg: u8, value: u8| {
        bus.io_write(0x221 + 2 * chip, reg);
        bus.io_write(0x220 + 2 * chip, value);
    };
    // A tone with noise on the first chip, an enveloped tone on the
    // second.
    let first = [(0x00, 0x9F), (0x08, 40), (0x10, 0x03), (0x14, 0x01), (0x15, 0x01), (0x16, 0x02)];
    for (reg, value) in first.into_iter().chain([(0x1C, 0x01)]) {
        set(0, reg, value);
    }
    let second = [(0x02, 0xFF), (0x0A, 200), (0x11, 0x04), (0x09, 100), (0x10, 0x20), (0x14, 0x04)];
    for (reg, value) in second.into_iter().chain([(0x18, 0x8A), (0x1C, 0x01)]) {
        set(1, reg, value);
    }
    bus.io_write(0x226, 0x5C);
    for _ in 0..300 {
        run_ms(&mut a);
    }

    let state = machine::save(&a);
    let mut b = game_blaster_machine(true);
    machine::load(&mut b, &state).unwrap();
    machine::load(&mut a, &state).unwrap();
    assert!(machine::save(&b) == state, "a loaded state saves as the same bytes");
    assert_eq!(b.bus.io_read(0x22A), 0x5C);
    // The machines run the same instructions, but a batch can end an
    // instruction apart between them, so the sound is compared as one
    // stream rather than a millisecond at a time.
    let (mut sa, mut sb) = (Vec::new(), Vec::new());
    for _ in 0..300 {
        run_ms(&mut a);
        run_ms(&mut b);
        sa.extend(sound(&mut a));
        sb.extend(sound(&mut b));
    }
    let common = sa.len().min(sb.len());
    assert!(sa.len().abs_diff(sb.len()) <= 4, "{} and {} samples", sa.len(), sb.len());
    assert!(sa[..common] == sb[..common], "the sound differs");
    let loudest = sa.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    assert!(loudest > 1000, "there is something to hear: {}", loudest);

    let mut without = game_blaster_machine(false);
    assert!(matches!(machine::load(&mut without, &state), Err(StateError::Mismatch(_))));
}

/// INT 21h with AX, BX, CX and DS:DX at 2000:0000, with `text` there as
/// an ASCIIZ string. Returns AX, or the error with CF set.
fn dos(cpu: &mut Cpu, function: u16, bx_value: u16, cx_value: u16, text: &str) -> Result<u16, u16> {
    for (i, b) in text.bytes().chain(std::iter::once(0)).enumerate() {
        cpu.bus.write_8(0x20000 + i, b);
    }
    cpu.set_ds(0x2000);
    cpu.set_dx(0);
    cpu.set_ax(function);
    cpu.set_bx(bx_value);
    cpu.set_cx(cx_value);
    rust_dos::interrupts::int21::handle(cpu);
    if cpu.get_cpu_flag(rust_dos::cpu::CpuFlags::CF) { Err(cpu.ax()) } else { Ok(cpu.ax()) }
}

/// Read `count` bytes from `handle`.
fn read(cpu: &mut Cpu, handle: u16, count: u16) -> Vec<u8> {
    let read = dos(cpu, 0x3F00, handle, count, "").unwrap() as usize;
    (0..read).map(|i| cpu.bus.read_8(0x20000 + i)).collect()
}

#[test]
fn a_loaded_machine_has_its_drives_files_and_memory() {
    fix_time();
    let data: Vec<u8> = (0..1024u32).map(|i| i as u8).collect();
    let dir = scratch("files", &[("DATA.BIN", &data), ("TEMP.BIN", b"gone soon")]);
    fs::create_dir_all(dir.join("SUB")).unwrap();
    let d_dir = scratch("files_d", &[("ON_D.TXT", b"d")]);
    let e_dir = scratch("files_e", &[]);
    let machine = || {
        let mut cpu = machine_in(&dir);
        rust_dos::ems::set_enabled(&mut cpu.bus, true);
        cpu
    };
    let mut a = machine();
    a.bus.disk.mount(3, &d_dir, Default::default(), false).unwrap();
    dos(&mut a, 0x3B00, 0, 0, "SUB").unwrap();
    let data_handle = dos(&mut a, 0x3D00, 0, 0, "..\\DATA.BIN").unwrap();
    assert_eq!(read(&mut a, data_handle, 10), &data[..10]);
    let duplicate = dos(&mut a, 0x4500, data_handle, 0, "").unwrap();
    let temp_handle = dos(&mut a, 0x3D02, 0, 0, "C:\\TEMP.BIN").unwrap();
    let on_d = dos(&mut a, 0x3D00, 0, 0, "D:ON_D.TXT").unwrap();
    // Expanded memory with a page mapped and written.
    a.set_bx(4);
    a.set_ax(0x4300);
    rust_dos::ems::handle(&mut a);
    let ems_handle = a.dx();
    a.set_bx(2);
    a.set_ax(0x4401);
    rust_dos::ems::handle(&mut a);
    assert_eq!(a.get_ah(), 0);
    a.bus.write_8(0xE4000, 0x5A);

    let state = machine::save(&a);
    fs::remove_file(dir.join("TEMP.BIN")).unwrap();
    let mut b = machine();
    b.bus.disk.mount(4, &e_dir, Default::default(), false).unwrap();
    machine::load(&mut b, &state).unwrap();
    // The file table is written again after the next service, without
    // touching the shell's handles after it.
    rust_dos::dos_files::flush(&mut b.bus);

    // The drives as they were: D: mounted, E: gone, SUB current on C:.
    assert!(b.bus.disk.is_mounted(3) && !b.bus.disk.is_mounted(4));
    assert_eq!(b.bus.disk.get_current_directory_of(2).as_deref(), Some("SUB"));
    // The file and its duplicate share their position again; the file
    // that went is closed.
    assert_eq!(read(&mut b, duplicate, 5), &data[10..15]);
    assert_eq!(read(&mut b, data_handle, 5), &data[15..20]);
    assert_eq!(read(&mut b, on_d, 5), b"d");
    assert!(!b.bus.disk.is_open(temp_handle));
    // The expanded memory's handle and its page in the frame.
    let handles = b.bus.ems.as_ref().unwrap().handles();
    assert!(handles.iter().any(|&(h, pages, _)| h == ems_handle && pages == 4), "{:?}", handles);
    assert_eq!(b.bus.read_8(0xE4000), 0x5A);
    b.set_bx(0);
    b.set_ax(0x4401);
    b.set_dx(ems_handle);
    rust_dos::ems::handle(&mut b);
    assert_eq!(b.get_ah(), 0, "the handle can be mapped");
}

/// A machine as rust-dos starts one with `settings`' hardware.
fn configured_machine(dir: &Path, settings: &rust_dos::config::Settings) -> (Box<Cpu>, rust_dos::hardware::Hardware) {
    let mut cpu = machine_in(dir);
    let defaults = rust_dos::config::Settings::default();
    rust_dos::sound::apply_config(&mut cpu, &defaults.sound, None);
    let mut hardware = rust_dos::hardware::Hardware::of(&defaults);
    hardware.apply(&mut cpu, settings);
    (cpu, hardware)
}

#[test]
fn a_slot_brings_its_hardware() {
    use rust_dos::savestate::slots;
    fix_time();
    let dir = scratch("hardware", &[]);
    let mut settings = rust_dos::config::Settings::default();
    settings.sound.sb.model = rust_dos::sb::SbModel::SbPro2;
    settings.sound.gus.enabled = false;
    settings.machine = Adapter::Cga;
    let (a, _) = configured_machine(&dir, &settings);
    let header = slots::header(&a, &settings, None);
    let file = slots::encode(&header, &[], &machine::save(&a));

    // A machine with the default hardware, an Ultrasound among it, can't
    // take the state as it is.
    let defaults = rust_dos::config::Settings::default();
    let (mut b, mut hardware) = configured_machine(&dir, &defaults);
    let (header, state) = slots::decode(&file).unwrap();
    assert!(matches!(machine::load(&mut b, &state), Err(StateError::Mismatch(_))));
    // With the header's hardware in place first, it can.
    let wanted = slots::machine_settings(&header.machine, &defaults);
    assert_eq!((wanted.machine, wanted.sound.gus.enabled), (Adapter::Cga, false));
    hardware.apply(&mut b, &wanted);
    machine::load(&mut b, &state).unwrap();
    assert!(b.bus.gus.is_none() && b.bus.sb.as_ref().unwrap().config.model == rust_dos::sb::SbModel::SbPro2);
    assert_eq!(b.bus.vga.adapter, Adapter::Cga);

    // The memory size stays libretro's to refuse.
    assert_eq!(slots::refusal(&header, 16), None);
    assert!(slots::refusal(&header, 8).is_some(), "a 16 MB state on an 8 MB machine");
}

#[test]
fn a_load_that_fails_takes_back_the_hardware_it_put_in_place() {
    use rust_dos::savestate::slots;
    fix_time();
    let dir = scratch("roll_back", &[]);
    let defaults = rust_dos::config::Settings::default();
    let (mut cpu, mut hardware) = configured_machine(&dir, &defaults);
    run_ms(&mut cpu);
    let (old, before) = (hardware.clone(), machine::save(&cpu));

    // The state's hardware: CGA and no Ultrasound. Its state is cut
    // short, so the load fails after the hardware changed.
    let mut theirs = defaults.clone();
    theirs.machine = Adapter::Cga;
    theirs.sound.gus.enabled = false;
    let (other, _) = configured_machine(&dir, &theirs);
    let state = machine::save(&other);
    let wanted = slots::machine_settings(&slots::machine_text(&theirs), &defaults);
    hardware.apply(&mut cpu, &wanted);
    assert!(cpu.bus.gus.is_none());
    assert_eq!(machine::load(&mut cpu, &state[..state.len() - 20]), Err(StateError::Truncated));

    machine::roll_back(&mut cpu, &mut hardware, &old, &defaults, &before);
    assert_eq!(hardware, old);
    assert!(cpu.bus.gus.is_some(), "the Ultrasound is back");
    assert_eq!(cpu.bus.vga.adapter, old.video.adapter);
    assert!(machine::save(&cpu) == before, "the machine is as it was");
}

#[test]
fn rewind_goes_back_through_a_running_machine_in_small_steps() {
    use rust_dos::savestate::rewind::History;
    fix_time();
    let dir = scratch("rewind", &[("DOTS.COM", &dots_program())]);
    let mut cpu = sound_machine_in(&dir);
    cpu.pending_command = Some("DOTS".to_string());
    let mut history = History::new(usize::MAX);
    let mut states = Vec::new();
    let mut screens = Vec::new();
    for n in 0..8 {
        for _ in 0..500 {
            run_ms(&mut cpu);
        }
        let state = machine::save(&cpu);
        history.push(n, state.clone());
        states.push(state);
        screens.push(screen(&cpu));
    }
    let whole = states[0].len();
    let deltas = history.bytes() - whole;
    // A few bytes changed each half second: the steps take next to nothing.
    assert!(deltas < 7 * 1000, "7 steps take {} bytes, a state {}", deltas, whole);
    let complete = ".".repeat(40);
    assert!(screens[7].contains(&complete), "DOTS finished printing");
    assert!(!screens[0].contains(&complete), "DOTS was still printing");
    for n in (0..7).rev() {
        let (at, state) = history
            .step_back()
            .unwrap_or_else(|| panic!("missing step {n}"));
        assert_eq!(at, n as u64, "step {n}");
        assert!(state == states[n].as_slice(), "step back to {}", n);
        if n == 3 || n == 0 {
            machine::load(&mut cpu, state).unwrap();
            assert!(machine::save(&cpu) == states[n], "reload step {n}");
            assert_eq!(screen(&cpu), screens[n], "display at step {n}");
        }
    }
    assert!(history.step_back().is_none());
    // Replaying the remaining seven half seconds must finish the line.
    for _ in 0..3500 {
        run_ms(&mut cpu);
    }
    assert_eq!(screen(&cpu), screens[7]);
}

/// The devices' entries in DOS's file table keep the time they were
/// opened at when a load writes the table again, so a loaded machine's
/// memory is the saved one's whenever the load happens.
#[test]
fn a_load_keeps_the_time_stamps_of_the_devices_open_files() {
    use rust_dos::disk::{SFT_AUX, SFT_CON, SFT_PRN};
    use rust_dos::dos_files::{ENTRY_SIZE, entry_address};
    fix_time();
    let dir = scratch("device_times", &[]);
    let mut cpu = machine_in(&dir);
    let entries = |cpu: &Cpu| -> Vec<u8> {
        let mut bytes = Vec::new();
        for sft in [SFT_AUX, SFT_CON, SFT_PRN] {
            let at = entry_address(&cpu.bus, sft);
            bytes.extend((0..ENTRY_SIZE).map(|i| cpu.bus.read_8(at + i)));
        }
        bytes
    };
    let saved_entries = entries(&cpu);
    let state = machine::save(&cpu);

    // Loaded a minute later.
    let later = NaiveDate::from_ymd_opt(1995, 4, 11).unwrap().and_hms_opt(12, 35, 56).unwrap();
    rust_dos::hosttime::fix(Some(later));
    machine::load(&mut cpu, &state).unwrap();
    rust_dos::dos_files::flush(&mut cpu.bus);
    assert_eq!(entries(&cpu), saved_entries);
}

#[test]
fn a_check_files_record_names_the_files_a_program_wrote_after_the_save() {
    use rust_dos::savestate::media::{self, Medium};
    use rust_dos::savestate::slots;
    fix_time();
    let dir = scratch("contents", &[("GAME.EXE", b"the game"), ("CONFIG.DAT", b"sound=1")]);
    let lower = scratch("contents_lower", &[("LEVEL1.DAT", b"level one")]);
    let upper = scratch("contents_upper", &[]);
    let mut cpu = machine_in(&dir);
    let overlay = rust_dos::disk::MountOptions { overlay: Some(upper.clone()), ..Default::default() };
    cpu.bus.disk.mount(3, &lower, overlay, false).unwrap();
    // The state goes on C:, which its record leaves out.
    let path = dir.join("contents.state");
    let record = |cpu: &Cpu| {
        let mut media = media::of(cpu);
        media::add_contents(cpu, &mut media, &path, |_| true);
        media
    };
    let drive = |media: &[Medium], key: &str| media.iter().find(|m| m.drive == key).cloned().unwrap();
    let saved = record(&cpu);
    let names = |m: &Medium| m.files.as_ref().unwrap().iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(names(&drive(&saved, "C")), ["CONFIG.DAT", "GAME.EXE"]);
    assert_eq!(names(&drive(&saved, "D")), ["LEVEL1.DAT"], "D: as it shows its files, through the overlay");
    assert!(media::differences(&saved, &record(&cpu)).is_empty());
    // A state in the folder below D:'s overlay is left out of D:'s record,
    // though D: is read through the overlay.
    let below = lower.join("below.state");
    fs::write(&below, b"a state").unwrap();
    fs::write(lower.join("below.C.img"), b"a booted system's disk").unwrap();
    fs::write(lower.join("below.disk1.img"), b"a disk of the game").unwrap();
    let mut beside = media::of(&cpu);
    media::add_contents(&cpu, &mut beside, &below, |m| m.drive == "D");
    assert_eq!(names(&drive(&beside, "D")), ["LEVEL1.DAT", "below.disk1.img"]);
    for name in ["below.state", "below.C.img", "below.disk1.img"] {
        fs::remove_file(lower.join(name)).unwrap();
    }

    // The header keeps the record, and the slot file's header reads back
    // whole.
    let mut header = slots::header(&cpu, &rust_dos::config::Settings::default(), None);
    header.media = Some(saved.clone());
    slots::write_file(&path, &slots::encode(&header, b"picture", &machine::save(&cpu))).unwrap();
    fs::write(dir.join("contents.C.img"), b"a booted system's disk").unwrap();
    assert_eq!(slots::read_file_header(&path).unwrap().media.as_deref(), Some(&saved[..]));
    assert!(media::differences(&saved, &record(&cpu)).is_empty(), "the state's own files aren't on the record");
    let shown = slots::reply_header(&header);
    assert_eq!(shown["media"][0]["files_recorded"], 2, "{}", shown);
    assert!(shown["media"][0].get("files").is_none());

    // The program saves its game, changes its configuration, and writes
    // over a level on D:, which goes to the overlay's folder.
    let handle = dos(&mut cpu, 0x3C00, 0, 0, "C:\\SAVE1.SAV").unwrap();
    dos(&mut cpu, 0x4000, handle, 4, "save").unwrap();
    dos(&mut cpu, 0x3E00, handle, 0, "").unwrap();
    let handle = dos(&mut cpu, 0x3D01, 0, 0, "C:\\CONFIG.DAT").unwrap();
    dos(&mut cpu, 0x4000, handle, 7, "sound=0").unwrap();
    dos(&mut cpu, 0x3E00, handle, 0, "").unwrap();
    let handle = dos(&mut cpu, 0x3D01, 0, 0, "D:\\LEVEL1.DAT").unwrap();
    dos(&mut cpu, 0x4000, handle, 3, "LEV").unwrap();
    dos(&mut cpu, 0x3E00, handle, 0, "").unwrap();
    assert_eq!(fs::read(lower.join("LEVEL1.DAT")).unwrap(), b"level one", "the folder below isn't written");

    let d = media::differences(&saved, &record(&cpu));
    assert_eq!(
        d,
        [
            "drive C: file CONFIG.DAT: its contents differ from when it was saved",
            "drive C: file SAVE1.SAV: new since the save",
            "drive D: file LEVEL1.DAT: its contents differ from when it was saved",
        ]
    );
    // A save without check_files has no contents in its record, and a
    // check_files load of it says the drives weren't checked.
    let plain = media::of(&cpu);
    assert!(plain.iter().all(|m| !media::has_contents(m)));
    let unchecked = media::unrecorded(&plain, |_| false);
    assert_eq!(unchecked.len(), 2, "{:?}", unchecked);
    assert!(unchecked[0].starts_with("drive C: wasn't checked"), "{}", unchecked[0]);
    assert!(media::unrecorded(&saved, |_| false).is_empty());
}
