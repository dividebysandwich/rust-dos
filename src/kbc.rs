//! The 8042 keyboard controller at ports 60h and 64h.
//!
//! Scan code bytes from the keyboard queue up and enter the output buffer
//! one at a time: each byte raises IRQ 1 (when the command byte enables it)
//! and stays at port 60h until the CPU reads it, then the next one moves
//! in a little later (`KBD_BYTE_TICKS`), as the keyboard sends it: a
//! handler that reads port 60h and chains to the BIOS's, which reads it
//! again, both see the same byte. Programs with their own INT 09h handler
//! therefore see every byte of a burst of key events, including the E0
//! prefixes of the extended keys.
//! The PS/2 mouse's bytes (the auxiliary device's) come the same way, with
//! status bit 5 set and IRQ 12, after the keyboard's.
//!
//! The controller also owns the A20 gate and the CPU reset line through its
//! output port (command D1h), which DOS extenders and HIMEM-style code use.

use std::collections::VecDeque;

/// Command byte bits.
const CMD_KBD_IRQ: u8 = 0x01;
const CMD_AUX_IRQ: u8 = 0x02;
const CMD_SYSTEM_FLAG: u8 = 0x04;
const CMD_KBD_DISABLED: u8 = 0x10;
const CMD_AUX_DISABLED: u8 = 0x20;
const CMD_TRANSLATE: u8 = 0x40;

/// Output port bits.
pub const OUT_RESET: u8 = 0x01;
pub const OUT_A20: u8 = 0x02;

/// How long after the CPU read a keyboard byte the next one enters the
/// output buffer, in PIT ticks: about 0.3 ms.
pub const KBD_BYTE_TICKS: u64 = 358;

/// The typematic rate and delay a keyboard starts with, and sets again
/// at reset and with F5h and F6h: 10.9 characters a second after 500 ms.
pub const TYPEMATIC_DEFAULT: u8 = 0x2B;

/// Status register bits.
const STATUS_OBF: u8 = 0x01;
const STATUS_SYSTEM: u8 = 0x04;
const STATUS_COMMAND: u8 = 0x08;
const STATUS_UNLOCKED: u8 = 0x10;
const STATUS_AUX: u8 = 0x20;

/// What the controller asks the rest of the machine to do after a port
/// write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// The A20 gate changed to this state.
    pub a20: Option<bool>,
    /// The CPU reset line was pulsed.
    pub reset: bool,
    /// A byte for the mouse (command D4h), which answers with `push_aux`.
    pub aux: Option<u8>,
}

pub struct Kbc {
    /// Bytes waiting for the output buffer, oldest first.
    queue: VecDeque<u8>,
    /// The output buffer (port 60h) when full.
    output: Option<u8>,
    /// What port 60h reads when the output buffer is empty: the last byte.
    last: u8,
    pub command_byte: u8,
    pub output_port: u8,
    /// A controller command waiting for its parameter at port 60h.
    pending_command: Option<u8>,
    /// A keyboard command waiting for its parameter (ED, F3).
    pending_kbd: Option<u8>,
    /// The last write went to port 64h (status bit 3).
    last_was_command: bool,
    /// A byte just entered the output buffer and IRQ 1 should fire.
    irq: bool,
    /// Bytes from the mouse waiting for the output buffer, oldest first.
    aux: VecDeque<u8>,
    /// The byte in the output buffer came from the mouse (status bit 5).
    output_aux: bool,
    /// A mouse byte just entered the output buffer and IRQ 12 should fire.
    aux_irq: bool,
    /// The CPU read a keyboard byte: the next one waits until `release`.
    held: bool,
    /// The keyboard byte the CPU last took from the output buffer, if it
    /// took one since the machine started or a state was loaded.
    keyboard_read: Option<u8>,
    /// How many of the bytes at the front of `queue` answer a command, the
    /// controller's or the keyboard's, rather than come from a key.
    replies: usize,
    /// The byte in the output buffer answers a command.
    output_reply: bool,
    /// The keyboard's lights as the system last set them (command ED):
    /// bit 0 Scroll Lock, bit 1 Num Lock, bit 2 Caps Lock.
    pub lights: Option<u8>,
    /// The keyboard's typematic rate and delay, as command F3h's parameter
    /// byte has them (`keyboard::typematic_delay_ticks`).
    pub typematic: u8,
}

impl Default for Kbc {
    fn default() -> Self {
        Self::new()
    }
}

impl Kbc {
    /// The controller's state for debuggers.
    pub fn debug_json(&self) -> serde_json::Value {
        serde_json::json!({
            "output": self.output.map(|b| format!("{:02X}", b)),
            "output_aux": self.output_aux,
            "queue": self.queue.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>(),
            "aux_queue": self.aux.len(),
            "command_byte": format!("{:02X}", self.command_byte),
            "pending_command": self.pending_command.map(|b| format!("{:02X}", b)),
            "pending_kbd": self.pending_kbd.map(|b| format!("{:02X}", b)),
            "irq": self.irq,
            "typematic": format!("{:02X}", self.typematic),
            "aux_irq": self.aux_irq,
        })
    }

    /// The two bytes an MF2 keyboard answers the identify command (F2h)
    /// with, the first in the low byte: ABh 83h, which the controller
    /// turns into ABh 41h while it translates scan codes. INT 16h AH=0Ah
    /// returns the same word in BX.
    pub fn keyboard_id(&self) -> u16 {
        if self.command_byte & CMD_TRANSLATE != 0 {
            0x41AB
        } else {
            0x83AB
        }
    }

    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            output: None,
            last: 0,
            command_byte: CMD_KBD_IRQ | CMD_AUX_IRQ | CMD_SYSTEM_FLAG | CMD_TRANSLATE,
            output_port: OUT_RESET,
            pending_command: None,
            pending_kbd: None,
            last_was_command: false,
            irq: false,
            aux: VecDeque::new(),
            output_aux: false,
            aux_irq: false,
            held: false,
            keyboard_read: None,
            replies: 0,
            output_reply: false,
            lights: None,
            typematic: TYPEMATIC_DEFAULT,
        }
    }

    /// Queue bytes from the mouse.
    pub fn push_aux(&mut self, bytes: &[u8]) {
        self.aux.extend(bytes);
        self.refill();
    }

    /// Whether no byte from the mouse waits, in the output buffer or
    /// behind it: the mouse can send its next report.
    pub fn aux_idle(&self) -> bool {
        self.aux.is_empty() && !(self.output.is_some() && self.output_aux)
    }

    /// Drop the mouse's bytes not yet in the output buffer.
    pub fn flush_aux(&mut self) {
        self.aux.clear();
    }

    /// Queue scan code bytes from the keyboard.
    pub fn push_scancodes(&mut self, bytes: &[u8]) {
        self.queue.extend(bytes);
        self.refill();
    }

    /// Put a reply in front of the queued scan codes: controller command
    /// results go straight to the output buffer.
    fn reply(&mut self, byte: u8) {
        self.queue.push_front(byte);
        self.replies += 1;
        self.held = false;
        self.refill();
    }

    /// Whether a keyboard byte waits for `release` to enter the output
    /// buffer.
    pub fn holding(&self) -> bool {
        self.held && !self.queue.is_empty()
    }

    /// The keyboard sent its next byte: it enters the output buffer if
    /// that is empty.
    pub fn release(&mut self) {
        self.held = false;
        self.refill();
    }

    /// Let the keyboard send, with IRQ 1 for its bytes, whatever a program
    /// that ended left in the command byte. This is rust-dos's own choice:
    /// MS-DOS leaves a keyboard that a program turned off as it is
    /// (fixtures/probe-keystroke-irq1). A byte that came while the interrupt
    /// was off asks for it now, which a write of the command byte doesn't do
    /// here, nor in 86Box: no other byte comes until it is read.
    pub fn enable_keyboard(&mut self) {
        let waits = self.output.is_some() && !self.output_aux;
        if waits && self.command_byte & CMD_KBD_IRQ == 0 {
            self.irq = true;
        }
        self.command_byte &= !CMD_KBD_DISABLED;
        self.command_byte |= CMD_KBD_IRQ;
        self.refill();
    }

    /// Move the next queued byte into an empty output buffer: the
    /// keyboard's, else the mouse's.
    fn refill(&mut self) {
        if self.output.is_some() {
            return;
        }
        if self.command_byte & CMD_KBD_DISABLED == 0
            && !self.held
            && let Some(byte) = self.queue.pop_front()
        {
            self.output = Some(byte);
            self.output_aux = false;
            self.output_reply = self.replies > 0;
            self.replies = self.replies.saturating_sub(1);
            self.last = byte;
            if self.command_byte & CMD_KBD_IRQ != 0 {
                self.irq = true;
            }
        } else if self.command_byte & CMD_AUX_DISABLED == 0
            && let Some(byte) = self.aux.pop_front()
        {
            self.output = Some(byte);
            self.output_aux = true;
            self.last = byte;
            if self.command_byte & CMD_AUX_IRQ != 0 {
                self.aux_irq = true;
            }
        }
    }

    /// True once per keyboard byte entering the output buffer: raise IRQ 1.
    pub fn take_irq(&mut self) -> bool {
        std::mem::take(&mut self.irq)
    }

    /// True once per mouse byte entering the output buffer: raise IRQ 12.
    pub fn take_aux_irq(&mut self) -> bool {
        std::mem::take(&mut self.aux_irq)
    }

    /// The IRQ the byte in the output buffer requested, while the CPU
    /// hasn't read it: 1 for a keyboard byte, 12 for a mouse byte, if the
    /// command byte enables that interrupt. The controller asks once, as
    /// the byte enters the buffer, and loads no other byte until this one
    /// is read, so a request lost on the way leaves the keyboard silent.
    pub fn output_irq(&self) -> Option<u8> {
        self.output?;
        let (irq, enable) = if self.output_aux {
            (12, CMD_AUX_IRQ)
        } else {
            (1, CMD_KBD_IRQ)
        };
        (self.command_byte & enable != 0).then_some(irq)
    }

    /// Drop the mouse's bytes, the one in the output buffer too, and let
    /// the keyboard's next byte in: the mouse was reset, so nothing reads
    /// what it sent before, and a byte of it left in the output buffer
    /// would keep every keyboard byte out.
    pub fn drop_aux(&mut self) {
        self.aux.clear();
        if self.output.is_some() && self.output_aux {
            self.output = None;
            self.output_aux = false;
            self.aux_irq = false;
            self.refill();
        }
    }

    /// Bytes not yet read by the CPU, including the output buffer.
    pub fn pending(&self) -> usize {
        self.queue.len() + (self.output.is_some() && !self.output_aux) as usize
    }

    /// Whether the output buffer holds a byte a key sent (a scan code, not
    /// a reply to a command), which the next port 60h read takes.
    pub fn holds_keyboard_byte(&self) -> bool {
        self.output.is_some() && !self.output_aux && !self.output_reply
    }

    /// Port 60h read.
    pub fn read_data(&mut self) -> u8 {
        let byte = match self.output.take() {
            Some(byte) => {
                // The keyboard sends its next byte after a while; the
                // mouse's can come at once.
                if !self.output_aux {
                    self.held = true;
                    self.keyboard_read = Some(byte);
                }
                byte
            }
            None => self.last,
        };
        self.output_aux = false;
        self.refill();
        byte
    }

    /// The keyboard byte the CPU last took from the output buffer: what the
    /// BIOS's keyboard interrupt read, whatever an INT 15h AH=4Fh hook it
    /// calls then hands back in AL. None until the CPU takes one.
    pub fn keyboard_byte_read(&self) -> Option<u8> {
        self.keyboard_read
    }

    /// A state was loaded: the keyboard's next byte comes at once, and the
    /// byte the CPU read before is the running machine's, not the state's.
    pub fn after_load(&mut self) {
        self.keyboard_read = None;
        // A state doesn't say which bytes answer commands.
        self.replies = 0;
        self.output_reply = false;
        self.release();
    }

    /// Port 64h read: the status register.
    pub fn read_status(&self) -> u8 {
        let mut status = STATUS_UNLOCKED;
        if self.output.is_some() {
            status |= STATUS_OBF;
            if self.output_aux {
                status |= STATUS_AUX;
            }
        }
        if self.command_byte & CMD_SYSTEM_FLAG != 0 {
            status |= STATUS_SYSTEM;
        }
        if self.last_was_command {
            status |= STATUS_COMMAND;
        }
        status
    }

    /// Port 64h write: a controller command.
    pub fn write_command(&mut self, command: u8) -> Effects {
        self.last_was_command = true;
        let mut effects = Effects::default();
        match command {
            0x20 => self.reply(self.command_byte),
            0x60 | 0xD1 | 0xD2 | 0xD3 | 0xD4 => self.pending_command = Some(command),
            0xA7 => self.command_byte |= CMD_AUX_DISABLED,
            0xA8 => {
                self.command_byte &= !CMD_AUX_DISABLED;
                self.refill();
            }
            0xA9 => self.reply(0x00), // aux interface test: OK
            0xAA => self.reply(0x55), // self test passed
            0xAB => self.reply(0x00), // keyboard interface test: OK
            0xAD => self.command_byte |= CMD_KBD_DISABLED,
            0xAE => {
                self.command_byte &= !CMD_KBD_DISABLED;
                self.refill();
            }
            0xC0 => self.reply(0xBF), // input port: keyboard unlocked, colour
            0xD0 => self.reply(self.output_port),
            // Undocumented A20 commands many chipsets support.
            0xDD => effects.a20 = Some(self.set_output_port(self.output_port & !OUT_A20)),
            0xDF => effects.a20 = Some(self.set_output_port(self.output_port | OUT_A20)),
            0xE0 => self.reply(0x00), // test inputs
            // Pulse output port bits low; bit 0 is the CPU reset line.
            0xF0..=0xFF => effects.reset = command & 0x01 == 0,
            _ => {}
        }
        effects
    }

    /// Set the output port and return the A20 state it selects.
    fn set_output_port(&mut self, value: u8) -> bool {
        self.output_port = value;
        value & OUT_A20 != 0
    }

    /// Port 60h write: a controller command's parameter, or a command to
    /// the keyboard.
    pub fn write_data(&mut self, value: u8) -> Effects {
        self.last_was_command = false;
        let mut effects = Effects::default();
        if let Some(command) = self.pending_command.take() {
            match command {
                0x60 => {
                    self.command_byte = value;
                    self.refill();
                }
                0xD1 => {
                    effects.a20 = Some(self.set_output_port(value));
                    effects.reset = value & OUT_RESET == 0;
                }
                // Write the keyboard's or the mouse's output buffer, as if
                // the byte had come from the device.
                0xD2 => self.reply(value),
                0xD3 => {
                    self.aux.push_front(value);
                    self.refill();
                }
                // D4: a byte for the mouse.
                _ => effects.aux = Some(value),
            }
            return effects;
        }
        if let Some(command) = self.pending_kbd.take() {
            // The parameter of ED (LEDs) or F3 (typematic rate).
            if command == 0xED {
                self.lights = Some(value & 0x07);
            } else {
                self.typematic = value & 0x7F;
            }
            self.reply(0xFA);
            return effects;
        }
        match value {
            0xED | 0xF3 => {
                self.pending_kbd = Some(value);
                self.reply(0xFA);
            }
            0xEE => self.reply(0xEE), // echo
            0xF2 => {
                // Identify: an MF2 keyboard.
                let [first, second] = self.keyboard_id().to_le_bytes();
                self.queue.push_front(second);
                self.queue.push_front(first);
                self.replies += 2;
                self.reply(0xFA);
            }
            // Set the defaults, with the keyboard enabled (F6) or
            // disabled until F4h (F5): the typematic rate among them.
            0xF5 | 0xF6 => {
                self.typematic = TYPEMATIC_DEFAULT;
                self.reply(0xFA);
            }
            0xFF => {
                // Reset: ACK, then self test passed, with the defaults.
                self.typematic = TYPEMATIC_DEFAULT;
                self.queue.push_front(0xAA);
                self.replies += 1;
                self.reply(0xFA);
            }
            _ => self.reply(0xFA),
        }
        effects
    }
}

crate::state_fields!(Kbc {
    queue, output, last, command_byte, output_port, pending_command, pending_kbd, last_was_command, irq,
    aux, output_aux, aux_irq,
} skip { held, keyboard_read, replies, output_reply, lights, typematic });
