//! The two cascaded 8259A programmable interrupt controllers of an AT.
//!
//! The master handles IRQ 0-7 at ports 20h/21h, the slave IRQ 8-15 at ports
//! A0h/A1h, and the slave's output drives the master's IRQ 2. Programs
//! initialize them with ICW1-ICW4 (the vector base comes from ICW2: 08h and
//! 70h after the BIOS), mask lines with OCW1, acknowledge interrupts with an
//! EOI (OCW2), and read the request or in-service register (OCW3).
//!
//! Devices raise edge-triggered requests with `Pic::raise`, as the PC's
//! 8259s are programmed, and withdraw one whose line drops before the CPU
//! takes it with `Pic::lower`. Protected-mode DOS extenders that don't remap the
//! PIC read the in-service register to tell IRQ 0-7 from CPU exceptions at
//! the same vectors, so the ISR bits are set at acknowledge time as on
//! hardware.

/// The IRQ of the master that the slave is wired to.
const CASCADE: u8 = 2;

/// One 8259A.
#[derive(Clone, Debug)]
pub struct Pic8259 {
    /// Interrupt request register: lines waiting to be delivered.
    pub irr: u8,
    /// Interrupt mask register (OCW1): 1 = line disabled.
    pub imr: u8,
    /// In-service register: delivered, not yet acknowledged with an EOI.
    pub isr: u8,
    /// Vector of line 0 (ICW2, low 3 bits clear).
    pub base: u8,
    /// Which initialization word the next data port write is: 0 when the
    /// chip is initialized, otherwise 2, 3 or 4.
    init_step: u8,
    /// ICW1 said an ICW4 follows.
    icw4_needed: bool,
    /// ICW1 said this is the only 8259 (no ICW3).
    single: bool,
    /// ICW4: automatic end of interrupt.
    pub aeoi: bool,
    /// OCW3: port 20h/A0h reads return the ISR instead of the IRR.
    read_isr: bool,
}

impl Pic8259 {
    fn new(base: u8, imr: u8) -> Self {
        Self {
            irr: 0,
            imr,
            isr: 0,
            base,
            init_step: 0,
            icw4_needed: false,
            single: false,
            aeoi: false,
            read_isr: false,
        }
    }

    /// The line this chip would signal now, given the lines requesting
    /// (`requests`): unmasked, and of higher priority (lower number) than
    /// every line in service.
    fn highest(&self, requests: u8) -> Option<u8> {
        let requests = requests & !self.imr;
        if requests == 0 {
            return None;
        }
        let line = requests.trailing_zeros() as u8;
        if self.isr != 0 && self.isr.trailing_zeros() as u8 <= line {
            return None;
        }
        Some(line)
    }

    fn acknowledge(&mut self, line: u8) {
        self.irr &= !(1 << line);
        if !self.aeoi {
            self.isr |= 1 << line;
        }
    }

    /// Write to the command port (20h/A0h): ICW1, OCW2 or OCW3.
    fn write_command(&mut self, value: u8) {
        if value & 0x10 != 0 {
            // ICW1 starts initialization: the mask and in-service state are
            // cleared and the data port expects ICW2.
            self.icw4_needed = value & 0x01 != 0;
            self.single = value & 0x02 != 0;
            self.imr = 0;
            self.isr = 0;
            self.irr = 0;
            self.aeoi = false;
            self.read_isr = false;
            self.init_step = 2;
        } else if value & 0x08 != 0 {
            // OCW3: select the register command port reads return.
            if value & 0x02 != 0 {
                self.read_isr = value & 0x01 != 0;
            }
        } else {
            // OCW2: end of interrupt, optionally with rotation (which we
            // treat as a plain EOI).
            match value >> 5 {
                // Non-specific: the highest priority line in service.
                0b001 | 0b101 => self.isr &= self.isr.wrapping_sub(1),
                // Specific: the line in bits 0-2.
                0b011 | 0b111 => self.isr &= !(1 << (value & 0x07)),
                _ => {}
            }
        }
    }

    /// Write to the data port (21h/A1h): the next ICW during
    /// initialization, OCW1 (the mask) otherwise.
    fn write_data(&mut self, value: u8) {
        match self.init_step {
            2 => {
                self.base = value & 0xF8;
                self.init_step = if !self.single {
                    3
                } else if self.icw4_needed {
                    4
                } else {
                    0
                };
            }
            3 => {
                // ICW3: the cascade wiring, which is fixed on an AT.
                self.init_step = if self.icw4_needed { 4 } else { 0 };
            }
            4 => {
                self.aeoi = value & 0x02 != 0;
                self.init_step = 0;
            }
            _ => self.imr = value,
        }
    }

    fn read_command(&self, requests: u8) -> u8 {
        if self.read_isr { self.isr } else { requests }
    }
}

/// The master and slave 8259A.
#[derive(Clone, Debug)]
pub struct Pic {
    pub master: Pic8259,
    pub slave: Pic8259,
}

impl Default for Pic {
    fn default() -> Self {
        Self::new()
    }
}

impl Pic {
    /// The state the BIOS leaves: vectors 08h and 70h, and every line of
    /// the master enabled (programs expect their IRQ to work without
    /// unmasking it), the slave's lines masked.
    pub fn new() -> Self {
        Self {
            master: Pic8259::new(0x08, 0x00),
            slave: Pic8259::new(0x70, 0xFF),
        }
    }

    /// Request `irq` (0-15), edge-triggered.
    pub fn raise(&mut self, irq: u8) {
        if irq < 8 {
            self.master.irr |= 1 << irq;
        } else {
            self.slave.irr |= 1 << (irq - 8);
        }
    }

    /// Whether `irq` is requested or in service.
    pub fn busy(&self, irq: u8) -> bool {
        let (chip, bit) = if irq < 8 { (&self.master, irq) } else { (&self.slave, irq - 8) };
        (chip.irr | chip.isr) & (1 << bit) != 0
    }

    /// Whether a request on `irq` would be delivered now: its line isn't
    /// masked, and no line of the same or a higher priority is in service,
    /// on its chip and, for a slave line, at the cascade.
    pub fn would_take(&self, irq: u8) -> bool {
        if irq < 8 {
            return self.master.highest(1 << irq) == Some(irq);
        }
        self.master.highest(1 << CASCADE) == Some(CASCADE)
            && self.slave.highest(1 << (irq - 8)) == Some(irq - 8)
    }

    /// Whether no line of the same or a higher priority than `irq` is in
    /// service, as `would_take` asks, whether or not `irq` is masked.
    pub fn outranks_service(&self, irq: u8) -> bool {
        let first = |isr: u8| isr.trailing_zeros() as u8;
        if irq < 8 {
            return first(self.master.isr) > irq;
        }
        first(self.master.isr) > CASCADE && first(self.slave.isr) > irq - 8
    }

    /// Withdraw a request for `irq` that hasn't been delivered.
    pub fn lower(&mut self, irq: u8) {
        if irq < 8 {
            self.master.irr &= !(1 << irq);
        } else {
            self.slave.irr &= !(1 << (irq - 8));
        }
    }

    /// Requests of the master, including the slave's output on the cascade
    /// line.
    fn master_requests(&self) -> u8 {
        let mut requests = self.master.irr;
        if self.slave.highest(self.slave.irr).is_some() {
            requests |= 1 << CASCADE;
        }
        requests
    }

    /// The IRQ (0-15) the CPU would receive now.
    pub fn pending(&self) -> Option<u8> {
        let line = self.master.highest(self.master_requests())?;
        if line != CASCADE {
            return Some(line);
        }
        self.slave.highest(self.slave.irr).map(|l| l + 8)
    }

    /// The CPU takes interrupt `irq`: it goes in service (on both chips for
    /// a slave line). Returns its vector.
    pub fn acknowledge(&mut self, irq: u8) -> u8 {
        if irq < 8 {
            self.master.acknowledge(irq);
            self.master.base | irq
        } else {
            self.slave.acknowledge(irq - 8);
            self.master.acknowledge(CASCADE);
            self.slave.base | (irq - 8)
        }
    }

    /// Vector of `irq` with the current programming.
    pub fn vector(&self, irq: u8) -> u8 {
        if irq < 8 { self.master.base | irq } else { self.slave.base | (irq - 8) }
    }

    pub fn write(&mut self, port: u16, value: u8) {
        match port {
            0x20 => self.master.write_command(value),
            0x21 => self.master.write_data(value),
            0xA0 => self.slave.write_command(value),
            _ => self.slave.write_data(value),
        }
    }

    pub fn read(&self, port: u16) -> u8 {
        match port {
            0x20 => self.master.read_command(self.master_requests()),
            0x21 => self.master.imr,
            0xA0 => self.slave.read_command(self.slave.irr),
            _ => self.slave.imr,
        }
    }
}

crate::state_fields!(Pic8259 { irr, imr, isr, base, init_step, icw4_needed, single, aeoi, read_isr });
crate::state_fields!(Pic { master, slave });

#[cfg(test)]
mod tests {
    use super::Pic;

    /// IRQ 12 gets through only with its slave line and the cascade
    /// unmasked and nothing of the same or a higher priority in service:
    /// a request held back by any of these would not reach the CPU.
    #[test]
    fn would_take_follows_masks_and_service() {
        let mut pic = Pic::new();
        assert!(!pic.would_take(12), "the slave's lines start masked");
        pic.slave.imr &= !(1 << 4);
        assert!(pic.would_take(12));
        pic.master.imr |= 1 << 2;
        assert!(!pic.would_take(12), "the cascade masked");
        pic.master.imr &= !(1 << 2);
        pic.master.isr = 1 << 1;
        assert!(!pic.would_take(12), "IRQ 1 in service on the master");
        assert!(!pic.outranks_service(12));
        pic.master.isr = 0;
        pic.slave.isr = 1 << 3;
        assert!(!pic.would_take(12), "IRQ 11 in service on the slave");
        pic.slave.isr = 1 << 5;
        assert!(pic.would_take(12), "IRQ 13 is lower");
        assert!(pic.would_take(0));
        pic.master.imr |= 1;
        assert!(!pic.would_take(0));
    }
}
