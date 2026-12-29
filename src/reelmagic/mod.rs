//! The ReelMagic MPEG-1 card in the machine (`reelmagic` in `[emulator]`).
//! `crates/reelmagic` has the card and what its driver does; this brings
//! it a program's calls, files and memory, and the machine's time.
//!
//! Programs find the driver as they did Sigma's: INT 2Fh AH=98h
//! (`multiplex`) says where its folder is, they run FMPDRV.EXE from there,
//! and then look through the interrupts from 80h up for the one whose
//! handler begins with the driver's name. The FMPDRV.EXE on Z: is
//! rust-dos's own (driver.rs), and it is also what runs when a program
//! starts one of that name from a disc: Sigma's drives a card's ports,
//! which aren't there.

mod driver;

use crate::bus::Bus;
use crate::cpu::{Cpu, CpuFlags};
use crate::disk::FileData;
use crate::video::film::Shown;
use rust_dos_reelmagic::driver::{Call, Driver, Event, Host, Next};
use rust_dos_savestate::{Reader, Result, State, Writer};
use std::collections::HashMap;

pub use driver::FILE_NAME;

/// What the driver answers for its version: 1.11, as INT 2Fh gives it.
const VERSION: u16 = 0x0111;

/// The card, its driver's state, and the program that uses it.
#[derive(Default)]
pub struct ReelMagic {
    driver: Driver,
    /// The PSP of the program that last opened a film or installed a
    /// routine: its films go with it.
    owner: u16,
    /// Where the driver's code is that sends the events, and which of a
    /// program's calls it is in: the stack there, to go back to.
    stack: u16,
    /// A call unloads the driver, once its events are sent.
    unloads: bool,
    /// The open films' files, by name.
    files: HashMap<String, FileData>,
    /// The film as it shows now (`video::film`).
    pub(crate) shown: Option<Shown>,
}

impl ReelMagic {
    /// Whether events wait for a moment when the program can take them.
    #[inline]
    pub fn wants_program(&self) -> bool {
        self.driver.has_events() && !self.driver.busy()
    }

    pub fn is_silent(&self) -> bool {
        self.driver.is_silent()
    }

    pub fn sound(&mut self, now: u64, out: &mut [(f32, f32)]) {
        self.driver.sound(now, out);
    }

    pub fn next_event(&self) -> Option<u64> {
        self.driver.next_turn()
    }
}

impl State for ReelMagic {
    fn save(&self, w: &mut Writer) {
        self.driver.save(w);
        self.owner.save(w);
        self.stack.save(w);
        self.unloads.save(w);
    }

    fn load(&mut self, r: &mut Reader) -> Result<()> {
        *self = ReelMagic::default();
        self.driver.load(r)?;
        self.owner.load(r)?;
        self.stack.load(r)?;
        self.unloads.load(r)
    }
}

/// The machine, for the driver: files and real-mode memory.
struct Machine<'a> {
    bus: &'a mut Bus,
    files: &'a mut HashMap<String, FileData>,
}

fn linear(pointer: u32) -> u32 {
    (pointer >> 16) * 16 + (pointer & 0xFFFF)
}

impl Machine<'_> {
    fn file(&mut self, name: &str) -> Option<&FileData> {
        if !self.files.contains_key(name) {
            let data = self.bus.disk.file_data(name)?;
            self.files.insert(name.to_string(), data);
        }
        self.files.get(name)
    }
}

impl Host for Machine<'_> {
    fn name(&mut self, pointer: u32, counted: bool) -> String {
        let at = linear(pointer);
        let bytes = if counted {
            let mut name = vec![0; self.bus.guest_read_8(at) as usize];
            self.bus.guest_read_bytes(at + 1, &mut name);
            name
        } else {
            self.bus.guest_read_asciiz(at, 128)
        };
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let name = crate::dosstr::from_bytes(&bytes[..end]);
        // The program may change its folder while the film plays.
        let name = self.bus.disk.qualify_path(&name).unwrap_or(name);
        // Another disc may be in the drive since a film of this name was
        // open, or the file written again.
        self.files.remove(&name);
        name
    }

    fn exists(&mut self, name: &str) -> bool {
        self.file(name).is_some()
    }

    fn read(&mut self, name: &str, at: u64, len: usize) -> Vec<u8> {
        let Some(file) = self.file(name) else {
            return Vec::new();
        };
        let mut data = vec![0; len];
        let read = file.read_at(at, &mut data).unwrap_or(0);
        data.truncate(read);
        data
    }

    fn buffer(&mut self, buffer: u32, offset: u32, len: usize) -> Vec<u8> {
        if buffer >> 16 == 2 {
            let block = self.bus.xms.memory(buffer as u16, offset, len);
            return self.bus.ram().get(block).unwrap_or_default().to_vec();
        }
        let mut data = vec![0; len.min(0x10_0000)];
        self.bus
            .guest_read_bytes((buffer << 4).wrapping_add(offset), &mut data);
        data
    }
}

impl Bus {
    /// Put the card in or take it out, and with it the driver's file on Z:.
    pub fn configure_reelmagic(&mut self, on: bool) {
        if self.reelmagic.is_some() != on {
            self.audio_catch_up();
            self.reelmagic = on.then(Box::default);
            self.vga.mark_dirty_full();
            self.refresh_irq();
        }
        if on {
            self.disk.add_virtual_file(FILE_NAME, driver::program());
        } else {
            self.disk.remove_virtual_file(FILE_NAME);
        }
    }

    /// `act` with the card's driver and the machine it needs, at the
    /// present. None without the card. A film that stops, ends or moves
    /// to another place in it has been heard up to here.
    fn with_reelmagic<T>(
        &mut self,
        act: impl FnOnce(&mut Driver, u64, &mut Machine) -> T,
    ) -> Option<T> {
        self.audio_catch_up();
        let mut card = self.reelmagic.take()?;
        let now = self.clock.now_ticks();
        let mut machine = Machine {
            bus: self,
            files: &mut card.files,
        };
        let result = act(&mut card.driver, now, &mut machine);
        self.reelmagic = Some(card);
        self.refresh_irq();
        self.clock.schedule(self.next_event());
        Some(result)
    }

    /// Look after the films that play (`service_timers`).
    pub(crate) fn reelmagic_service(&mut self) {
        self.with_reelmagic(|driver, now, machine| driver.advance(now, machine));
    }

    /// Take the film's picture over, for `video::film` to draw. Returns
    /// whether there is one, and what tells it from others.
    pub fn sync_film(&mut self) -> Option<(u8, u64)> {
        let card = self.reelmagic.as_mut()?;
        let view = card.driver.view();
        let serial = view.as_ref().map(|v| v.serial);
        crate::video::film::update(&mut card.shown, view);
        serial
    }

    /// The program `psp` has ended: its films close.
    pub(crate) fn reelmagic_program_ended(&mut self, psp: u16) {
        if self.reelmagic.as_ref().is_none_or(|c| c.owner != psp) {
            return;
        }
        self.audio_catch_up();
        if let Some(card) = &mut self.reelmagic {
            card.driver.program_ended();
            card.unloads = false;
            card.files.clear();
            card.owner = 0;
            self.refresh_irq();
        }
    }
}

/// INT 2Fh AH=98h, which Sigma's device driver answers from the moment the
/// machine has the card: AL 0 gives a setting (BX says which), 1 sets one,
/// 2 and 3 say where the driver FMPDRV.EXE is.
pub fn multiplex(cpu: &mut Cpu) {
    match cpu.ax() as u8 {
        0x00 => {
            let answer = match cpu.bx() {
                // The mark that the card is there.
                0 => 0x524D,
                1 => VERSION,
                // It plays films.
                4 => 1,
                // Its port, its DMA channel and interrupt line (Sigma's
                // defaults), and its loudness settings.
                2 => 0x260,
                5 => 7,
                6 => 11,
                0x10..=0x1D => 100,
                0x1F => 0x200,
                0x20 => 0x113,
                _ => 0,
            };
            cpu.set_ax(answer);
        }
        // The driver's folder, with a backslash at its end: at DX:AX, or
        // copied to DX:BX.
        0x02 => {
            let at = 0xF0000 + crate::bios::REELMAGIC_PATH as usize;
            cpu.bus.write_rom(at, driver::FOLDER);
            cpu.set_dx(0xF000);
            cpu.set_ax(crate::bios::REELMAGIC_PATH);
        }
        0x03 => {
            let at = cpu.get_physical_addr(cpu.dx(), cpu.bx()) as u32;
            // CX includes the zero at the end. FMPLOAD leaves anything in
            // it, and 0 and 1 set no limit.
            let path = &driver::FOLDER[..driver::FOLDER.len() - 1];
            let room = match cpu.cx() as usize {
                0 | 1 => path.len(),
                cx => path.len().min(cx - 1),
            };
            cpu.bus.guest_write_bytes(at, &path[..room]);
            cpu.bus.guest_write_8(at + room as u32, 0);
            cpu.set_ax(0);
        }
        // The loudness that a program sets isn't kept.
        0x01 => cpu.set_ax(100),
        // Return to Zork asks 1Eh. It gets the 1 that RMDEV.SYS 1.11 gives
        // to all of these.
        0x05..=0xFF => cpu.set_ax(1),
        _ => cpu.set_ax(0),
    }
}

/// The interrupt whose handler is the driver's, as programs look for it,
/// and the segment it is in.
fn resident(bus: &mut Bus) -> Option<(u8, u16)> {
    (0x80..=0xFF).find_map(|vector: u8| {
        let entry = bus.guest_read_32(vector as u32 * 4);
        let mut start = [0; driver::MARK_END];
        bus.guest_read_bytes(linear(entry), &mut start);
        driver::is_marked(&start).then_some((vector, (entry >> 16) as u16))
    })
}

/// A service of the driver's code (`driver.rs`).
pub fn service(cpu: &mut Cpu, service: u8) {
    if cpu.bus.reelmagic.is_none() {
        // A state's or a program's own copy, without the card.
        cpu.set_cpu_flag(CpuFlags::CF, false);
        return;
    }
    let next = match service {
        crate::bios::SERVICE_REELMAGIC_LOAD => return load(cpu),
        crate::bios::SERVICE_REELMAGIC_CALL => {
            let call = Call {
                command: (cpu.bx() >> 8) as u8,
                handle: cpu.bx() as u8,
                function: cpu.cx(),
                value: (cpu.dx() as u32) << 16 | cpu.ax() as u32,
            };
            if matches!(call.command, 0x01 | 0x0B)
                && let Some(card) = &mut cpu.bus.reelmagic
            {
                card.owner = cpu.current_psp;
            }
            if call.command == 0x0D
                && let Some(card) = &mut cpu.bus.reelmagic
            {
                card.unloads = true;
            }
            cpu.bus
                .with_reelmagic(|driver, now, machine| driver.call(now, call, machine))
        }
        crate::bios::SERVICE_REELMAGIC_EVENTS => {
            cpu.bus.with_reelmagic(|driver, _, _| driver.send_events())
        }
        _ => {
            let answer = cpu.ax();
            if let Some(card) = &cpu.bus.reelmagic {
                cpu.set_sp(card.stack);
            }
            cpu.bus
                .with_reelmagic(|driver, now, machine| driver.answered(now, answer, machine))
        }
    };
    match next {
        Some(Next::Event(event)) => send(cpu, event),
        Some(Next::Done(result, error)) => {
            cpu.set_ax(result as u16);
            cpu.set_dx((result >> 16) as u16);
            cpu.set_bx(error);
            cpu.set_cpu_flag(CpuFlags::CF, false);
            unload(cpu);
        }
        None => cpu.set_cpu_flag(CpuFlags::CF, false),
    }
}

/// Set the program's routine up to be called with `event`, by the far call
/// that comes next in the driver's code. How it takes the event is what it
/// was installed with: 2000h, words on the stack that stay there; 1000h,
/// the same in the other order, which it takes off; else in registers.
fn send(cpu: &mut Cpu, event: Event) {
    let stack = cpu.sp();
    let Some(card) = &mut cpu.bus.reelmagic else {
        return;
    };
    card.stack = stack;
    let Event {
        code,
        handle,
        value,
        routine,
    } = event;
    let mut words = [
        code as u16,
        handle as u16,
        value as u16,
        (value >> 16) as u16,
    ];
    match routine.form & 0x3000 {
        0x2000 => words.iter().rev().for_each(|&word| cpu.push(word)),
        0x1000 => {
            words[2..].reverse();
            words.iter().for_each(|&word| cpu.push(word));
        }
        _ => {
            cpu.set_bx((code as u16) << 8 | handle as u16);
            cpu.set_ax(words[2]);
            cpu.set_dx(words[3]);
        }
    }
    let at = cpu.get_physical_addr(cpu.cs(), driver::ROUTINE) as u32;
    cpu.bus.guest_write_32(at, routine.address);
    cpu.set_cpu_flag(CpuFlags::CF, true);
}

/// Take the driver out if the call that ends here asked for it. The
/// routine may still have called it until now.
fn unload(cpu: &mut Cpu) {
    if let Some(card) = &mut cpu.bus.reelmagic
        && card.unloads
        && !card.driver.busy()
    {
        card.unloads = false;
        if let Some(at) = resident(&mut cpu.bus) {
            take_out(&mut cpu.bus, at);
        }
    }
}

/// Give back the interrupt and the memory of the resident driver.
fn take_out(bus: &mut Bus, (vector, segment): (u8, u16)) {
    bus.guest_write_32(vector as u32 * 4, 0);
    let _ = crate::mcb::free(bus, segment);
}

/// FMPDRV.EXE starts: stay resident on a free interrupt, or with /U take
/// the driver that is resident out. DX gets the message's offset, BL the
/// exit code, and CF says whether to stay.
fn load(cpu: &mut Cpu) {
    let psp = cpu.get_physical_addr(cpu.current_psp, 0) as u32;
    let len = cpu.bus.guest_read_8(psp + 0x80) as usize;
    let mut tail = vec![0; len.min(127)];
    cpu.bus.guest_read_bytes(psp + 0x81, &mut tail);
    let unload = tail.windows(2).any(|w| w.eq_ignore_ascii_case(b"/u"));
    let there = resident(&mut cpu.bus);
    let free = |cpu: &mut Cpu| (0x80..=0xFFu32).find(|v| cpu.bus.guest_read_32(v * 4) == 0);
    let (message, code, stay) = match (there, unload) {
        (Some(at), true) => {
            if let Some(card) = &mut cpu.bus.reelmagic {
                card.unloads = false;
            }
            cpu.bus
                .with_reelmagic(|driver, _, _| driver.program_ended());
            take_out(&mut cpu.bus, at);
            ("unloaded", 0, false)
        }
        (Some(_), false) => ("already", 1, false),
        (None, true) => ("absent", 1, false),
        (None, false) => match free(cpu) {
            Some(vector) => {
                let handler = (cpu.cs() as u32) << 16 | driver::HANDLER as u32;
                cpu.bus.guest_write_32(vector * 4, handler);
                ("loaded", 0, true)
            }
            None => ("full", 1, false),
        },
    };
    cpu.set_dx(driver::offset(message));
    cpu.set_bx(code);
    cpu.set_cpu_flag(CpuFlags::CF, stay);
}

/// Let the program's routine take the events that wait, as an interrupt
/// handler of the driver's would (`exec::deliver_pending`): with interrupts
/// on, and not while DOS is busy, since the routine reads files with it.
/// Events that find no such moment wait for the program's next call.
/// Returns true when the driver's code was entered.
pub fn deliver(cpu: &mut Cpu) -> bool {
    if !cpu
        .bus
        .reelmagic
        .as_ref()
        .is_some_and(|c| c.wants_program())
        || dos_is_busy(cpu)
    {
        return false;
    }
    let reflected = !cpu.dos_mode();
    if reflected && !crate::dpmi::can_reflect_interrupt(cpu) {
        return false;
    }
    let Some((_, segment)) = resident(&mut cpu.bus) else {
        return false;
    };
    let entry = driver::offset("events");
    if reflected {
        crate::dpmi::call_device_code(cpu, segment, entry);
        return true;
    }
    cpu.push(cpu.flags16());
    cpu.push(cpu.cs());
    cpu.push(cpu.ip());
    cpu.set_cs(segment);
    cpu.set_ip(entry);
    cpu.set_cpu_flag(CpuFlags::IF, false);
    cpu.set_cpu_flag(CpuFlags::TF, false);
    true
}

/// Whether DOS is in a call: waiting for a slow drive, in the shell, or
/// by its InDOS flag.
fn dos_is_busy(cpu: &mut Cpu) -> bool {
    let waits = cpu.dos_mode() && cpu.cs() == 0xF000 && cpu.ip() == crate::bios::IO_WAIT;
    let flag = cpu.get_physical_addr(crate::dos_data::SEGMENT, crate::dos_data::INDOS) as u32;
    waits || cpu.at_shell_prompt() || cpu.bus.guest_read_8(flag) != 0
}

/// The name of the program that EXEC loads for `filename`: any FMPDRV.EXE
/// is the card's own on Z:, with the card in the machine.
pub fn program_to_load(bus: &Bus, filename: &str) -> Option<String> {
    let name = filename.rsplit(['\\', '/', ':']).next()?;
    (bus.reelmagic.is_some() && name.eq_ignore_ascii_case(FILE_NAME))
        .then(|| format!("Z:\\{FILE_NAME}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine with the driver resident at 1000h, a program running at
    /// 2000h, and an event for that program's routine: a film without any
    /// bytes repeats, and each time asks for the first ones.
    fn machine() -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.configure_reelmagic(true);
        cpu.bus.load_bytes(0x10100, &driver::program());
        cpu.bus
            .write_32(0x80 * 4, 0x1000_0000 | driver::HANDLER as u32);
        cpu.bus.with_reelmagic(|driver, now, machine| {
            for (command, handle, function, value) in
                [(0x0B, 0, 0x2000, 1), (0x01, 0, 0x102, 0), (0x03, 1, 4, 0)]
            {
                let call = Call {
                    command,
                    handle,
                    function,
                    value,
                };
                let mut next = driver.call(now, call, machine);
                while let Next::Event(_) = next {
                    next = driver.answered(now, 0, machine);
                }
            }
            driver.advance(now, machine);
        });
        cpu.set_cs(0x2000);
        cpu.set_ip(0x0100);
        cpu.set_ss(0x3000);
        cpu.set_sp(0x0400);
        cpu.set_cpu_flag(CpuFlags::IF, true);
        cpu
    }

    /// The routine reads files, so it isn't called while DOS waits for a
    /// drive; it is right after.
    #[test]
    fn events_wait_while_dos_is_busy() {
        let mut cpu = machine();
        assert!(cpu.bus.reelmagic.as_ref().unwrap().wants_program());
        cpu.set_cs(0xF000);
        cpu.set_ip(crate::bios::IO_WAIT);
        assert!(!deliver(&mut cpu));
        cpu.set_cs(0x2000);
        cpu.set_ip(0x0100);
        let flag = cpu.get_physical_addr(crate::dos_data::SEGMENT, crate::dos_data::INDOS);
        cpu.bus.write_8(flag, 1);
        assert!(!deliver(&mut cpu), "InDOS");
        cpu.bus.write_8(flag, 0);
        assert!(deliver(&mut cpu));
        assert_eq!((cpu.cs(), cpu.ip()), (0x1000, driver::offset("events")));
    }

    /// Command 0Dh takes the driver out of memory, after the program heard
    /// that its film closes.
    #[test]
    fn a_program_unloads_the_driver() {
        let mut cpu = machine();
        cpu.set_bx(0x0D00);
        service(&mut cpu, crate::bios::SERVICE_REELMAGIC_CALL);
        let mut events = 0;
        while cpu.get_cpu_flag(CpuFlags::CF) {
            events += 1;
            assert!(events < 9);
            let vector = cpu.bus.read_32(0x80 * 4);
            assert_ne!(vector, 0, "the routine may call the driver");
            cpu.set_ax(0);
            service(&mut cpu, crate::bios::SERVICE_REELMAGIC_ANSWER);
        }
        assert!(events > 1);
        assert_eq!(cpu.bus.read_32(0x80 * 4), 0);
        let card = cpu.bus.reelmagic.as_ref().unwrap();
        assert!(!card.wants_program() && !card.driver.busy());
    }

    /// A program that ends in its routine during command 0Dh takes the
    /// unload with it: the next program's calls find the driver.
    #[test]
    fn an_unload_ends_with_its_program() {
        let mut cpu = machine();
        cpu.set_bx(0x0D00);
        service(&mut cpu, crate::bios::SERVICE_REELMAGIC_CALL);
        assert!(cpu.get_cpu_flag(CpuFlags::CF), "an event is under way");
        let owner = cpu.bus.reelmagic.as_ref().unwrap().owner;
        cpu.bus.reelmagic_program_ended(owner);
        // Handle 9's state, which it doesn't have.
        cpu.set_bx(0x0A09);
        cpu.set_cx(0x204);
        service(&mut cpu, crate::bios::SERVICE_REELMAGIC_CALL);
        assert_eq!(cpu.bx(), 0x300);
        assert_ne!(cpu.bus.read_32(0x80 * 4), 0);
    }

    #[test]
    fn the_program_has_the_marks_programs_look_for() {
        let program = driver::program();
        let handler = &program[driver::HANDLER as usize - 0x100..];
        assert!(driver::is_marked(handler.first_chunk().unwrap()));
        assert_eq!(&handler[2..13], b"\x09FMPDriver\0");
        assert_eq!(
            &handler[13..],
            [b"\x0DReelMagic(TM)\0", &handler[28..]].concat()
        );
        // The jump goes over them.
        assert_eq!(handler[1] as usize + 2, driver::MARK_END);
        assert_ne!(&program[..2], b"MZ", "a COM file, whatever its name");
    }
}
