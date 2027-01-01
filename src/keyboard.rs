use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::keylayout::{Layout, Mods, Typed, compose, spacing_accent};

/// Keystrokes the BIOS keyboard buffer at 40:1E holds.
pub const BIOS_BUFFER_KEYS: usize = 15;

/// Send a key's make or break code to the keyboard controller, with the E0
/// prefix of the extended keys.
fn send_scan(bus: &mut Bus, scan: u8, extended: bool) {
    if extended {
        bus.kbc.push_scancodes(&[0xE0, scan]);
    } else {
        bus.kbc.push_scancodes(&[scan]);
    }
    bus.sync_keyboard_irq();
}

/// Deliver a key press: queue its keystroke for BIOS INT 16h readers, as
/// the BIOS translates `(scan << 8) | ascii` under the Shift, Ctrl and Alt
/// state at 40:17h, and send the make code to the keyboard controller for
/// programs that read port 60h or install their own INT 09h ISR.
pub fn deliver_key_down(bus: &mut Bus, code: u16, extended: bool) {
    let scan = (code >> 8) as u8;
    if bios_keystrokes(bus) {
        send_scan(bus, scan, extended);
        return;
    }
    // The BIOS buffer holds 15 keystrokes; when it's full (a program that
    // reads the keyboard itself never empties it) new ones are dropped.
    let keystroke = bios_keystroke(scan, code as u8, bus.read_8(0x0417));
    let queued = push_keystroke(bus, keystroke);
    made(bus, scan, queued as usize);
    send_scan(bus, scan, extended);
}

/// The keystroke the BIOS keyboard handler stores for the make code `scan`
/// of a key whose character is `ascii`, with the Shift (bits 0-1), Ctrl
/// (bit 2) and Alt (bit 3) state `flags`: Alt and Ctrl combinations and
/// shifted function keys have codes of their own. Ctrl with a letter is
/// the letter's control character, wherever the layout has the letter.
pub fn bios_keystroke(scan: u8, ascii: u8, flags: u8) -> u16 {
    let key = |scan: u8, ascii: u8| (scan as u16) << 8 | ascii as u16;
    let letter = ascii.is_ascii_alphabetic();
    if flags & 0x08 != 0 {
        return match scan {
            0x02..=0x0D => key(scan + 0x76, 0),
            0x3B..=0x44 => key(scan + 0x2D, 0),
            0x57 | 0x58 => key(scan + 0x34, 0),
            0x0F => key(0xA5, 0),
            0x39 => key(scan, ascii),
            0x47 => key(0x97, 0),
            0x48 => key(0x98, 0),
            0x49 => key(0x99, 0),
            0x4B => key(0x9B, 0),
            0x4D => key(0x9D, 0),
            0x4F => key(0x9F, 0),
            0x50 => key(0xA0, 0),
            0x51 => key(0xA1, 0),
            0x52 => key(0xA2, 0),
            0x53 => key(0xA3, 0),
            _ => key(scan, 0),
        };
    }
    if flags & 0x04 != 0 {
        return match scan {
            _ if letter => key(scan, ascii & 0x1F),
            0x03 => key(scan, 0),
            0x07 => key(scan, 0x1E),
            0x0C => key(scan, 0x1F),
            0x1A => key(scan, 0x1B),
            0x1B => key(scan, 0x1D),
            0x2B => key(scan, 0x1C),
            0x1C => key(scan, 0x0A),
            0x0E => key(scan, 0x7F),
            0x0F => key(0x94, 0),
            0x3B..=0x44 => key(scan + 0x23, 0),
            0x57 | 0x58 => key(scan + 0x32, 0),
            0x47 => key(0x77, 0),
            0x48 => key(0x8D, 0),
            0x49 => key(0x84, 0),
            0x4B => key(0x73, 0),
            0x4D => key(0x74, 0),
            0x4F => key(0x75, 0),
            0x50 => key(0x91, 0),
            0x51 => key(0x76, 0),
            0x52 => key(0x92, 0),
            0x53 => key(0x93, 0),
            _ => key(scan, ascii),
        };
    }
    if flags & 0x03 != 0 {
        return match scan {
            0x3B..=0x44 => key(scan + 0x19, 0),
            0x57 | 0x58 => key(scan + 0x30, 0),
            0x0F => key(scan, 0),
            _ => key(scan, ascii),
        };
    }
    match scan {
        // F11 and F12 came with the enhanced keyboard, and their
        // keystrokes don't have their scan codes.
        0x57 | 0x58 => key(scan + 0x2E, 0),
        _ => key(scan, ascii),
    }
}

/// Deliver a key release: the break code (scan code | 80h). Games that track
/// held keys (arrow-key movement, etc.) need these to know when the key
/// stops being pressed.
pub fn deliver_key_up(bus: &mut Bus, scan: u8, extended: bool) {
    if scan != 0 {
        send_scan(bus, scan | 0x80, extended);
    }
}

/// Deliver a make code without touching the INT 16h buffer (modifier keys
/// like Shift produce make/break codes but no buffered keystroke).
pub fn deliver_scan_only(bus: &mut Bus, scan: u8, extended: bool) {
    send_scan(bus, scan, extended);
}

/// A key of `KEYS` going down (`down`) or up, typing `ascii` (0: what the
/// layout makes of it), as `key_event` has it.
pub fn apply_key(bus: &mut Bus, key: PcKey, ascii: u8, down: bool) {
    key_event(bus, key.scan, key.extended, down, (ascii != 0).then_some(ascii));
}

/// The keyboard as the BIOS and KEYB see it: the layout the keys type in,
/// the keys held, and the accent a dead key left for the next letter.
#[derive(Clone, Debug)]
pub struct KeyboardState {
    pub layout: &'static Layout,
    /// One bit for each key held, by `key_id`.
    held: [u64; 8],
    /// The keys that went down since `take_pressed` last read them, the
    /// same way.
    pressed: [u64; 8],
    /// Of `pressed`, the keys that were up when they went down: a key the
    /// keyboard repeats while it is held isn't one.
    struck: [u64; 8],
    dead: Option<char>,
    /// The keystrokes last queued for INT 16h that the BIOS's keyboard
    /// interrupt (INT 09h) hasn't run for since (`drop_unseen_keys`).
    unseen: usize,
    /// The make codes sent to the keyboard controller and the keystrokes
    /// each queued, oldest first: the BIOS's keyboard interrupt moves them
    /// into its buffer as it takes the make code (`bios_took_scan`).
    made: std::collections::VecDeque<Made>,
    /// The CPU read the make code of `made`'s first entry from the keyboard
    /// controller, and the BIOS's keyboard interrupt hasn't handled it yet.
    /// Once IRQ 1 is out of service, a program's own handler took it
    /// without passing it on, and its keystrokes go (`forget_taken_key`).
    read: bool,
    /// The next make code the CPU reads is the BIOS's keyboard interrupt's
    /// under a V86 monitor, which reads it on the way out (`int09`).
    bios_reads: bool,
    /// Windows' 386 enhanced mode runs (`bios::windows_keyboard`): its
    /// keyboard driver hands each virtual machine its keys through the
    /// keyboard controller, and the machine's BIOS makes its keystrokes
    /// from the scan codes in its own buffer, as a booted system's does.
    pub windows: bool,
    /// The key the keyboard repeats while it is held, and when (`typematic`).
    repeat: Option<Repeat>,
    /// How often the program asked for the keyboard: INT 16h's read and
    /// status calls and reads of port 60h, which an input script's
    /// `wait_poll` waits for. A count of this run, not saved in states.
    pub polls: u64,
}

/// A make code sent to the keyboard controller, and the keystrokes queued
/// for it and after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Made {
    /// How many keystrokes the make code queued.
    count: u8,
    /// The make code, 0 when a state from before it was kept didn't say.
    scan: u8,
    /// How many keystrokes with no make code (`queue_keystroke`) were
    /// queued after the make code's and before the next make code's.
    after: u8,
}

impl Made {
    /// The keystrokes queued for the make code and after it.
    fn keystrokes(&self) -> usize {
        self.count as usize + self.after as usize
    }
}

crate::state_fields!(Made { count, scan, after });

/// The key a keyboard repeats: the one that went down last, while it is
/// held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Repeat {
    scan: u8,
    extended: bool,
    /// What the host said it typed, which each repeat types again.
    host_char: Option<u8>,
    /// When the next make code goes out, in PIT ticks.
    at: u64,
}

impl Default for KeyboardState {
    fn default() -> Self {
        Self {
            layout: Layout::us(),
            held: [0; 8],
            pressed: [0; 8],
            struck: [0; 8],
            dead: None,
            unseen: 0,
            made: Default::default(),
            read: false,
            bios_reads: false,
            windows: false,
            repeat: None,
            polls: 0,
        }
    }
}

/// Whether the BIOS's keyboard interrupt makes the keystrokes, in the
/// buffer in the BIOS data area (`BiosBuffer`): on a booted system, and
/// while Windows' 386 enhanced mode runs. Otherwise they come from the
/// host's key events, queued in `Bus::keyboard_buffer` until the BIOS's
/// keyboard interrupt takes their make code and moves them into its buffer
/// (`bios_took_scan`), where programs that chain to it look for the
/// keystroke it made (HX's Win32 console). INT 16h and DOS read that buffer
/// first, then the keystrokes in the queue that wait for no make code
/// (`typed_keystrokes`). A make code that a program's own handler takes
/// without passing it on has its keystrokes thrown away, as a PC's BIOS
/// never makes them (`forget_taken_key`).
pub fn bios_keystrokes(bus: &Bus) -> bool {
    bus.boot.is_some() || bus.kbd.windows
}

/// How many make codes' keystroke counts `KeyboardState::made` keeps, for
/// a program that leaves them unread in the keyboard controller.
const MADE_KEPT: usize = 32;

/// Queue a keystroke the host typed with no make code (a character typed
/// as Alt and the keypad type it, or input piped in), for the BIOS's
/// buffer; false when the buffer would be full, and the keystroke is
/// dropped. The last make code's entry counts it, so the keystrokes of a
/// make code a program's handler took are still found before it
/// (`drop_first_made`).
pub fn queue_keystroke(bus: &mut Bus, key: u16) -> bool {
    if !push_keystroke(bus, key) {
        return false;
    }
    if let Some(last) = bus.kbd.made.back_mut() {
        last.after = last.after.saturating_add(1);
    }
    true
}

/// `queue_keystroke` for a keystroke the host typed while the machine
/// runs: it stands for a key that came with IRQ 1. When the PICs would
/// pass IRQ 1 on (unmasked, nothing of the same or higher priority in
/// service: Intel 8259A data sheet, interrupt mask register and priority
/// resolver) and IF is set, that IRQ ends a HLT the CPU waits in (Intel
/// SDM Vol. 2A, HLT), so a program that waits for keys with STI; HLT (the
/// shell's PAUSE and CHOICE, EDIT) sees it at once rather than at the
/// next timer tick, and it counts as an interrupt taken
/// (`Cpu::interrupts_taken`). Otherwise the HLT goes on until the next
/// interrupt; a real request would stay latched and end a later HLT at
/// once (#4031).
pub fn queue_typed_keystroke(cpu: &mut crate::cpu::Cpu, key: u16) -> bool {
    let queued = queue_keystroke(&mut cpu.bus, key);
    let irq = cpu.get_cpu_flag(crate::cpu::CpuFlags::IF) && cpu.bus.pic.would_take(1);
    if queued && irq {
        cpu.interrupts_taken += 1;
        if cpu.state == crate::cpu::CpuState::Halted {
            cpu.state = crate::cpu::CpuState::Running;
        }
    }
    queued
}

/// Queue a keystroke for the BIOS's buffer; false when the buffer would be
/// full, and the keystroke is dropped.
fn push_keystroke(bus: &mut Bus, key: u16) -> bool {
    if queued_keystrokes(bus) >= BIOS_BUFFER_KEYS {
        return false;
    }
    bus.keyboard_buffer.push_back(key);
    true
}

/// The keystrokes waiting for INT 16h.
pub fn queued_keystrokes(bus: &mut Bus) -> usize {
    if bios_keystrokes(bus) {
        return BiosBuffer::keys(bus).len();
    }
    forget_taken_key(bus);
    BiosBuffer::keys(bus).len() + bus.keyboard_buffer.len()
}

/// The make code `scan` sent to the keyboard controller queued `count`
/// keystrokes. Past `MADE_KEPT` its keystrokes go again, as those of a key
/// that a full BIOS buffer has no room for: none of the make codes before
/// it has been read.
fn made(bus: &mut Bus, scan: u8, count: usize) {
    if bus.kbd.made.len() >= MADE_KEPT {
        for _ in 0..count {
            bus.keyboard_buffer.pop_back();
        }
        bus.kbd.unseen = bus.kbd.unseen.saturating_sub(count);
        return;
    }
    bus.kbd.made.push_back(Made {
        count: count as u8,
        scan,
        after: 0,
    });
}

/// Take `made`'s first entry, which the BIOS's keyboard interrupt handled
/// or which goes: how many keystrokes it queued.
fn pop_made(bus: &mut Bus) -> Option<u8> {
    bus.kbd.read = false;
    bus.kbd.made.pop_front().map(|made| made.count)
}

/// `pop_made` for the make code `scan`, if the first entry is its own (or
/// doesn't say, from an old state). One past `MADE_KEPT` has none.
fn pop_made_of(bus: &mut Bus, scan: u8) -> Option<u8> {
    let first = bus.kbd.made.front()?.scan;
    (first == scan || first == 0).then(|| pop_made(bus))?
}

/// The CPU read `byte` from the keyboard controller's output buffer (port
/// 60h). A make code read while the one before it is still read and
/// unhandled finds that one taken by a program's own handler: its
/// keystrokes go. The make code read now is `made`'s first entry's, and
/// the BIOS's keyboard interrupt handles it, or a program's handler takes
/// it, before IRQ 1 goes out of service. Another byte (a break code, a
/// prefix, the controller's or the keyboard's reply) changes nothing.
pub fn keyboard_byte_read(bus: &mut Bus, byte: u8) {
    // Whatever byte it is, the BIOS's read under a V86 monitor took it.
    let bios = std::mem::take(&mut bus.kbd.bios_reads);
    if bios_keystrokes(bus) || byte == 0 || byte >= 0x80 {
        return;
    }
    let next = bus.kbd.made.get(bus.kbd.read as usize).map(|m| m.scan);
    if next != Some(byte) {
        return;
    }
    if bus.kbd.read {
        drop_first_made(bus);
    }
    if bios {
        // The BIOS's keyboard interrupt under a V86 monitor: its
        // keystrokes stay queued for INT 16h.
        pop_made(bus);
        return;
    }
    bus.kbd.read = !bus.kbd.made.is_empty();
}

/// The BIOS's keyboard interrupt under a V86 monitor reads the make code
/// on its way out (`interrupts::int09`): the next one read is its. When a
/// program's handler that chains to it read the make code already, the
/// BIOS reads that one again, and handles it now.
pub fn bios_reads_next(bus: &mut Bus) {
    if bus.kbc.holds_keyboard_byte() {
        bus.kbd.bios_reads = true;
    } else if bus.kbd.read {
        pop_made(bus);
    }
}

/// A program's own keyboard handler took the make code read last and
/// returned without passing it to the BIOS's: IRQ 1 is out of service, and
/// the BIOS's keyboard interrupt never handled it. On a PC nothing made its
/// keystrokes, so they go. Druid's installer reads the install path's Enter
/// that way and then starts SETSOUND, which mustn't find the Enter. While
/// IRQ 1 is in service, the make code may still be on its way to the BIOS
/// (a handler that chains), and its keystrokes stay.
///
/// The same goes for the entries of make codes that a program took without
/// `keyboard_byte_read` knowing them (one that has the controller not
/// translate the scan codes): with no byte left in the controller, no entry
/// has one to come.
fn forget_taken_key(bus: &mut Bus) {
    if bus.pic.master.isr & 1 << 1 != 0 {
        return;
    }
    if bus.kbd.read {
        drop_first_made(bus);
    }
    if bus.kbc.pending() == 0 {
        while !bus.kbd.made.is_empty() {
            drop_first_made(bus);
        }
    }
}

/// Throw away `made`'s first entry's keystrokes: the last ones queued
/// since its make code are the entries' and those with no make code queued
/// after them, its first entry's at the front of those.
fn drop_first_made(bus: &mut Bus) {
    let queued: usize = bus.kbd.made.iter().map(Made::keystrokes).sum();
    let Some(count) = pop_made(bus) else { return };
    let len = bus.keyboard_buffer.len();
    let start = len.saturating_sub(queued);
    let end = (start + count as usize).min(len);
    bus.keyboard_buffer.drain(start..end);
    // Those among the last `unseen` aren't there to drop any more.
    let unseen_from = len.saturating_sub(bus.kbd.unseen);
    bus.kbd.unseen -= end.saturating_sub(start.max(unseen_from));
}

/// How many of the keystrokes at the front of the queue are typed as far
/// as INT 16h and DOS can tell: those behind them belong to a make code
/// that the BIOS's keyboard interrupt hasn't taken yet, or were queued
/// after it. On a PC that interrupt makes the keystroke, so neither service
/// returns a key before IRQ 1 came and the program's INT 09h handler passed
/// it on, and none comes while IRQ 1 is masked
/// (fixtures/probe-keystroke-irq1). Rebel Assault II relies on it: paused,
/// it waits for a key in DOS with a handler that only chains, and then has
/// the handler keep the keys itself. The Space that ends the pause would
/// start the next one if DOS returned it before the handler saw it.
fn typed_keystrokes(bus: &Bus) -> usize {
    let waiting: usize = bus.kbd.made.iter().map(Made::keystrokes).sum();
    bus.keyboard_buffer.len().saturating_sub(waiting)
}

/// The BIOS's keyboard interrupt took the scan code `scan` from the
/// keyboard controller: a make code's keystrokes go into its buffer, as
/// the BIOS makes them there.
pub fn bios_took_scan(bus: &mut Bus, scan: u8) {
    if bios_keystrokes(bus) || scan == 0 || scan >= 0x80 {
        return;
    }
    if scan == 0x53 && bus.read_8(FLAGS) & 0x0C == 0x0C {
        // Ctrl+Alt+Del: a warm boot, as `bios_key` has it.
        bus.guest_write_16(RESET_FLAG, 0x1234);
        bus.reset_requested = true;
    }
    let Some(count) = pop_made_of(bus, scan) else { return };
    for _ in 0..count {
        let Some(&key) = bus.keyboard_buffer.front() else { break };
        if !BiosBuffer::push(bus, key) {
            break;
        }
        bus.keyboard_buffer.pop_front();
    }
}

/// The built-in DOS's keyboard interrupt (`bios::DOS_KBD_HANDLER`) handed
/// the scan code it read to INT 15h AH=4Fh, which left a scan code in AL
/// and CF set for the BIOS to go on with it. A make code the hook let
/// through has its keystrokes moved into the BIOS's buffer, as before; one
/// it took (CF clear) has them thrown away, since a PC's BIOS makes no
/// keystroke from a key its intercept took. A hook that hands back another
/// scan code (a key remapper) has the BIOS make the keystroke of that one,
/// in place of those the host queued for the key read. Under a V86 monitor
/// the keystrokes stay queued for INT 16h, which reads them from there.
pub fn bios_intercepted(cpu: &mut Cpu) {
    bios_saw_keys(&mut cpu.bus);
    if cpu.guest_v86() {
        // The BIOS handled the make code it read, if it read one
        // (`keyboard_byte_read`); its keystrokes stay queued. A break
        // code's interrupt leaves the entries of make codes not read yet.
        if cpu.bus.kbd.read {
            pop_made(&mut cpu.bus);
        }
        return;
    }
    let scan = cpu.get_al();
    // A state loaded between the read and the call doesn't say what was
    // read: the hook's scan code stands for it.
    let read = cpu.bus.kbc.keyboard_byte_read().unwrap_or(scan);
    if !cpu.get_cpu_flag(crate::cpu::CpuFlags::CF) {
        bios_dropped_scan(&mut cpu.bus, read);
    } else if scan == read {
        bios_took_scan(&mut cpu.bus, scan);
    } else {
        bios_dropped_scan(&mut cpu.bus, read);
        bios_key(&mut cpu.bus, scan);
    }
}

/// The intercept took the make code `scan`: the keystrokes it queued never
/// reach the BIOS's buffer.
fn bios_dropped_scan(bus: &mut Bus, scan: u8) {
    if bios_keystrokes(bus) || scan == 0 || scan >= 0x80 {
        return;
    }
    let Some(count) = pop_made_of(bus, scan) else { return };
    for _ in 0..count {
        if bus.keyboard_buffer.pop_front().is_none() {
            break;
        }
    }
}

/// Take the next keystroke from where the BIOS keeps them.
pub fn take_keystroke(bus: &mut Bus) -> Option<u16> {
    if let Some(key) = BiosBuffer::pop(bus) {
        return Some(key);
    }
    if bios_keystrokes(bus) {
        return None;
    }
    forget_taken_key(bus);
    if typed_keystrokes(bus) == 0 {
        return None;
    }
    bus.keyboard_buffer.pop_front()
}

/// `take_keystroke` for the built-in Windows, which reads the keyboard
/// itself: a key that went down has its keystroke with it, whether IRQ 1
/// has come for its make code or not.
pub fn take_pressed_keystroke(bus: &mut Bus) -> Option<u16> {
    if let Some(key) = take_keystroke(bus) {
        return Some(key);
    }
    if bios_keystrokes(bus) {
        return None;
    }
    let key = bus.keyboard_buffer.pop_front()?;
    took_waiting(bus, 0);
    Some(key)
}

/// The queue's keystroke `i` of those that wait for a make code was taken
/// before the BIOS's keyboard interrupt came for it: that make code has one
/// keystroke less to move, or one less after its own.
fn took_waiting(bus: &mut Bus, mut i: usize) {
    for made in &mut bus.kbd.made {
        if i < made.keystrokes() {
            let of = if i < made.count as usize { &mut made.count } else { &mut made.after };
            *of -= 1;
            return;
        }
        i -= made.keystrokes();
    }
}

/// Whether `take_pressed_keystroke` would do more than return None: a
/// keystroke waits, whether IRQ 1 has come for its make code or not, or a
/// make code read may have its keystrokes forgotten (`forget_taken_key`).
/// It changes nothing.
pub fn keystroke_waiting(bus: &mut Bus) -> bool {
    BiosBuffer::peek(bus).is_some()
        || !bios_keystrokes(bus) && (bus.kbd.read || !bus.keyboard_buffer.is_empty())
}

/// The next keystroke, left where it is.
pub fn peek_keystroke(bus: &mut Bus) -> Option<u16> {
    match BiosBuffer::peek(bus) {
        Some(key) => Some(key),
        None if bios_keystrokes(bus) => None,
        None => {
            forget_taken_key(bus);
            bus.keyboard_buffer.front().copied().filter(|_| typed_keystrokes(bus) > 0)
        }
    }
}

/// Put a keystroke back in front of the others.
pub fn unget_keystroke(bus: &mut Bus, key: u16) {
    if bios_keystrokes(bus) || BiosBuffer::peek(bus).is_some() {
        BiosBuffer::push_front(bus, key);
    } else {
        bus.keyboard_buffer.push_front(key);
    }
}

/// Take out the first keystroke `pick` chooses, wherever it waits, and
/// whether IRQ 1 has come for its make code or not: the shell looks for
/// Ctrl+C between two batch lines.
pub fn take_keystroke_where(bus: &mut Bus, pick: impl Fn(u16) -> bool) -> Option<u16> {
    let mut keys = BiosBuffer::keys(bus);
    if let Some(i) = keys.iter().position(|&k| pick(k)) {
        let key = keys.remove(i);
        BiosBuffer::set(bus, &keys);
        return Some(key);
    }
    if bios_keystrokes(bus) {
        return None;
    }
    forget_taken_key(bus);
    let i = bus.keyboard_buffer.iter().position(|&k| pick(k))?;
    if let Some(waiting) = i.checked_sub(typed_keystrokes(bus)) {
        took_waiting(bus, waiting);
    }
    bus.keyboard_buffer.remove(i)
}

/// Throw the keystrokes typed ahead away.
pub fn clear_keystrokes(bus: &mut Bus) {
    BiosBuffer::clear(bus);
    bus.keyboard_buffer.clear();
    for made in &mut bus.kbd.made {
        (made.count, made.after) = (0, 0);
    }
}

/// Start over with no keystrokes waiting and the BIOS's buffer where the
/// BIOS sets it up (a new machine, or Windows starting or ending).
pub fn reset_keystrokes(bus: &mut Bus) {
    BiosBuffer::reset(bus);
    bus.keyboard_buffer.clear();
    bus.kbd.made.clear();
    bus.kbd.read = false;
    bus.kbd.bios_reads = false;
    bus.kbd.unseen = 0;
}

fn key_id(scan: u8, extended: bool) -> usize {
    (scan & 0x7F) as usize | (extended as usize) << 8
}

impl KeyboardState {
    /// The keys held, a bit for each by its scan code, and 256 on for the
    /// extended ones (E0).
    pub fn held_keys(&self) -> [u64; 8] {
        self.held
    }

    /// The keys that went down since this was last called, also those
    /// that went up again since, the way `held_keys` has them; and of
    /// those, the ones that were up when they went down, without the
    /// keyboard's repeats of a key held.
    pub fn take_pressed(&mut self) -> ([u64; 8], [u64; 8]) {
        (std::mem::take(&mut self.pressed), std::mem::take(&mut self.struck))
    }

    /// Whether a key went down since `take_pressed` was last called.
    pub fn has_pressed(&self) -> bool {
        self.pressed.iter().any(|&w| w != 0)
    }

    fn is_held(&self, id: usize) -> bool {
        self.held[id / 64] & 1 << (id % 64) != 0
    }

    fn set_held(&mut self, id: usize, down: bool) {
        if down {
            if !self.is_held(id) {
                self.struck[id / 64] |= 1 << (id % 64);
            }
            self.held[id / 64] |= 1 << (id % 64);
            self.pressed[id / 64] |= 1 << (id % 64);
        } else {
            self.held[id / 64] &= !(1 << (id % 64));
        }
    }
}

/// The keyboard's lights: bit 0 Scroll Lock, bit 1 Num Lock, bit 2 Caps
/// Lock; as the system set them, or else as the BIOS's flags have the
/// locks.
pub fn lock_lights(bus: &Bus) -> u8 {
    bus.kbc.lights.unwrap_or_else(|| bus.read_8(FLAGS) >> 4 & 0x07)
}

/// BDA 40:17h: the shift keys and locks.
const FLAGS: usize = 0x0417;
/// BDA 40:18h: the left Ctrl and Alt and the lock keys held.
const FLAGS2: usize = 0x0418;
/// BDA 40:96h: the right Ctrl and Alt held, and an enhanced keyboard.
const FLAGS3: usize = 0x0496;
pub const ENHANCED_KEYBOARD: u8 = 0x10;

fn set_bit(byte: &mut u8, bit: u8, on: bool) {
    if on {
        *byte |= bit;
    } else {
        *byte &= !bit;
    }
}

/// A key of the PC keyboard went down (again, when held) or up: its set-1
/// scan code `scan`, with `extended` for the keys that send E0 first (the
/// grey keys, right Ctrl and Alt, keypad Enter and /). The BIOS's state
/// follows: Shift, Ctrl and Alt at 40:17h, the left and right ones apart
/// at 40:18h and 40:96h, and the locks. A key that types something queues
/// its keystroke for INT 16h: `host_char` when the host says what it typed
/// (code page 437), else what the layout makes of it, with a dead key's
/// accent on it. AltGr (the right Alt) types a layout's third level as a
/// plain character; with nothing there it is Alt. Every key sends its make
/// or break code to the keyboard controller, for programs that read the
/// keyboard themselves.
///
/// The keyboard repeats a held key by itself, as a PC's does: the last
/// key to go down sends its make code again after the typematic delay and
/// then at the typematic rate (`typematic`), until it comes up or another
/// key goes down. A key going down again while it is held, as the host's
/// own key repeat sends it, changes nothing.
pub fn key_event(bus: &mut Bus, scan: u8, extended: bool, down: bool, host_char: Option<u8>) {
    let id = key_id(scan, extended);
    if down {
        if bus.kbd.is_held(id) {
            return;
        }
        let at = bus.clock.now_ticks() + typematic_delay_ticks(bus.kbc.typematic);
        bus.kbd.repeat = Some(Repeat {
            scan,
            extended,
            host_char,
            at,
        });
        bus.reschedule_timers();
    } else if bus
        .kbd
        .repeat
        .is_some_and(|r| key_id(r.scan, r.extended) == id)
    {
        bus.kbd.repeat = None;
    }
    key_change(bus, scan, extended, down, host_char);
}

/// How long a key is held before the keyboard repeats it, in PIT ticks:
/// 250 ms times one more than bits 5-6 of the typematic byte.
pub fn typematic_delay_ticks(typematic: u8) -> u64 {
    let quarters = 1 + (typematic >> 5 & 3) as u64;
    crate::timer::mul_div(quarters, crate::timer::PIT_HZ, 4)
}

/// The time between two repeats, in PIT ticks: (8 + A) * 2^B * 4.17 ms,
/// with A bits 0-2 and B bits 3-4 of the typematic byte, from 33.3 ms
/// (30 a second) to 500 ms (2 a second).
pub fn typematic_period_ticks(typematic: u8) -> u64 {
    let units = (8 + (typematic & 7) as u64) << (typematic >> 3 & 3);
    crate::timer::mul_div(units * 417, crate::timer::PIT_HZ, 100_000)
}

/// When the keyboard sends its next repeat, in PIT ticks.
pub fn typematic_at(bus: &Bus) -> Option<u64> {
    bus.kbd.repeat.map(|r| r.at)
}

/// The keyboard's repeat came due: the held key's make code (and its
/// keystroke) again, and the next one a period later.
pub fn typematic(bus: &mut Bus) {
    let now = bus.clock.now_ticks();
    let Some(repeat) = bus.kbd.repeat.filter(|r| r.at <= now) else {
        return;
    };
    let period = typematic_period_ticks(bus.kbc.typematic);
    // A machine that ran far behind (a state loaded, a long stall) sends
    // one repeat for the time it lost, as a keyboard waiting on a busy
    // controller does.
    let next = (repeat.at + period).max(now + 1);
    bus.kbd.repeat = Some(Repeat { at: next, ..repeat });
    key_change(bus, repeat.scan, repeat.extended, true, repeat.host_char);
}

/// A key went down (again, when the keyboard repeats it) or up, as
/// `key_event` has it.
fn key_change(bus: &mut Bus, scan: u8, extended: bool, down: bool, host_char: Option<u8>) {
    let id = key_id(scan, extended);
    // A booted system's BIOS makes the keystrokes of the scan codes
    // itself, in its keyboard interrupt (`bios_scan`), as the BIOS of a
    // virtual machine of Windows' 386 enhanced mode does.
    if bios_keystrokes(bus) {
        bus.kbd.set_held(id, down);
        send_scan(bus, if down { scan } else { scan | 0x80 }, extended);
        return;
    }
    let repeat = down && bus.kbd.is_held(id);
    bus.kbd.set_held(id, down);
    let (mut flags, mut flags2, mut flags3) = (bus.read_8(FLAGS), bus.read_8(FLAGS2), bus.read_8(FLAGS3));
    let modifier = match (scan, extended) {
        (0x2A, false) => {
            set_bit(&mut flags, 0x02, down);
            true
        }
        (0x36, false) => {
            set_bit(&mut flags, 0x01, down);
            true
        }
        (0x1D, _) => {
            if extended { set_bit(&mut flags3, 0x04, down) } else { set_bit(&mut flags2, 0x01, down) }
            set_bit(&mut flags, 0x04, flags2 & 0x01 != 0 || flags3 & 0x04 != 0);
            true
        }
        (0x38, _) => {
            if extended { set_bit(&mut flags3, 0x08, down) } else { set_bit(&mut flags2, 0x02, down) }
            set_bit(&mut flags, 0x08, flags2 & 0x02 != 0 || flags3 & 0x08 != 0);
            true
        }
        (0x3A | 0x45 | 0x46, false) => {
            let bit = match scan {
                0x3A => 0x40,
                0x45 => 0x20,
                _ => 0x10,
            };
            set_bit(&mut flags2, bit, down);
            if down && !repeat {
                flags ^= bit;
            }
            true
        }
        _ => false,
    };
    bus.write_8(FLAGS, flags);
    bus.write_8(FLAGS2, flags2);
    bus.write_8(FLAGS3, flags3);
    if !down {
        send_scan(bus, scan | 0x80, extended);
        return;
    }
    if modifier {
        made(bus, scan, 0);
        send_scan(bus, scan, extended);
        return;
    }
    // Insert switches the BIOS's insert mode.
    if scan == 0x52 && (extended || (flags & 0x20 == 0) == (flags & 0x03 == 0)) && !repeat {
        bus.write_8(FLAGS, flags ^ 0x80);
    }

    let mods = Mods { shift: flags & 0x03 != 0, caps: flags & 0x40 != 0, num: flags & 0x20 != 0, altgr: flags3 & 0x08 != 0 };
    let (typed, on_altgr) = match host_char {
        // A character typed with AltGr held is one the host's layout has
        // there.
        Some(c) => (Typed::Char(c), mods.altgr && c >= 0x20),
        None => bus.kbd.layout.translate(scan, extended, mods),
    };
    // A character typed with AltGr is no Alt (or Ctrl, which some hosts
    // send with it) combination.
    let flags = if on_altgr { flags & !0x0C } else { flags };
    let combination = flags & 0x0C != 0;
    let mut keystrokes: Vec<u16> = Vec::new();
    match typed {
        Typed::Dead(accent) if !combination => {
            // A second dead key types the first accent and waits with its own.
            if let Some(previous) = bus.kbd.dead.replace(accent) {
                keystrokes.push(bios_keystroke(0, spacing_accent(previous), 0));
            }
        }
        Typed::Dead(_) => keystrokes.push(bios_keystroke(scan, 0, flags)),
        Typed::Char(c) => {
            match bus.kbd.dead.take() {
                Some(accent) if !combination => match compose(accent, c) {
                    Some(composed) => keystrokes.push(bios_keystroke(scan, composed, flags)),
                    None if c == b' ' => keystrokes.push(bios_keystroke(scan, spacing_accent(accent), flags)),
                    None => {
                        keystrokes.push(bios_keystroke(0, spacing_accent(accent), 0));
                        keystrokes.push(bios_keystroke(scan, c, flags));
                    }
                },
                _ => keystrokes.push(bios_keystroke(scan, c, flags)),
            }
        }
        Typed::None => keystrokes.push(bios_keystroke(scan, 0, flags)),
    }
    let mut queued = 0;
    for keystroke in keystrokes {
        // The BIOS buffer holds 15 keystrokes; when it's full (a program
        // that reads the keyboard itself never empties it) new ones are
        // dropped.
        if push_keystroke(bus, keystroke) {
            bus.kbd.unseen += 1;
            queued += 1;
        }
    }
    made(bus, scan, queued);
    send_scan(bus, scan, extended);
}

/// The BIOS's keyboard interrupt ran: the keystrokes queued are ones it
/// handled.
pub fn bios_saw_keys(bus: &mut Bus) {
    bus.kbd.unseen = 0;
}

/// Forget the keystrokes the BIOS's keyboard interrupt never ran for: keys
/// typed into a program that reads the keyboard itself and doesn't pass
/// them on (Windows, many games), which on a PC never reach the BIOS's
/// buffer, so the shell doesn't take them as typed at its prompt once the
/// program ends. Keys typed ahead through the BIOS stay.
pub fn drop_unseen_keys(bus: &mut Bus) {
    let keep = bus.keyboard_buffer.len().saturating_sub(bus.kbd.unseen);
    bus.keyboard_buffer.truncate(keep);
    bus.kbd.unseen = 0;
    bus.kbd.made.clear();
    bus.kbd.read = false;
    bus.kbd.bios_reads = false;
}

/// Let go of every key the machine holds, as the host takes the keyboard
/// away: their break codes, and Shift, Ctrl and Alt up. The locks stay.
pub fn release_all(bus: &mut Bus) {
    release_all_but(bus, &[]);
}

/// `release_all`, but for the keys of `keep` (scan code, extended), which
/// stay down without a break code. A front end calls it after a state
/// replaced the machine (a rewind, a state loaded), whose keys are those
/// held when the state was saved, with the keys the host holds now, and
/// then presses those the state didn't hold.
pub fn release_all_but(bus: &mut Bus, keep: &[(u8, bool)]) {
    for id in 0..512 {
        if bus.kbd.is_held(id) && !keep.iter().any(|&(scan, extended)| key_id(scan, extended) == id) {
            key_event(bus, (id & 0x7F) as u8, id >= 256, false, None);
        }
    }
    bus.kbd.dead = None;
}

// The keys by name, for input that doesn't come from the SDL window (the
// debug server's, the browser's). Scan codes mirror the window's
// (`sdl_keys.rs` in the rust-dos program).

/// A PC key: set-1 scan code, unshifted/shifted ASCII, and — for modifier
/// keys — the BIOS shift-flag bit it controls at 0040:0017. Extended keys
/// (the grey cursor block, right Ctrl/Alt, keypad Enter and /) send an E0
/// prefix before their scan code.
#[derive(Clone, Copy, Debug)]
pub struct PcKey {
    pub scan: u8,
    pub ascii: u8,
    pub shifted: u8,
    pub modifier: u8,
    pub extended: bool,
}

/// The same key: its scan code, extended or not.
impl PartialEq for PcKey {
    fn eq(&self, other: &Self) -> bool {
        self.scan == other.scan && self.extended == other.extended
    }
}
impl Eq for PcKey {}

pub const MOD_RSHIFT: u8 = 0x01;
pub const MOD_LSHIFT: u8 = 0x02;
pub const MOD_CTRL: u8 = 0x04;
pub const MOD_ALT: u8 = 0x08;

const fn k(scan: u8, ascii: u8, shifted: u8) -> PcKey {
    PcKey { scan, ascii, shifted, modifier: 0, extended: false }
}

/// An extended key.
const fn x(scan: u8, ascii: u8) -> PcKey {
    PcKey { scan, ascii, shifted: ascii, modifier: 0, extended: true }
}

const fn m(scan: u8, modifier: u8) -> PcKey {
    PcKey { scan, ascii: 0, shifted: 0, modifier, extended: false }
}

/// An extended modifier (right Ctrl, right Alt).
const fn mx(scan: u8, modifier: u8) -> PcKey {
    PcKey { scan, ascii: 0, shifted: 0, modifier, extended: true }
}

/// (name, key). Names are matched case-insensitively.
const KEYS: &[(&str, PcKey)] = &[
    ("a", k(0x1E, b'a', b'A')),
    ("b", k(0x30, b'b', b'B')),
    ("c", k(0x2E, b'c', b'C')),
    ("d", k(0x20, b'd', b'D')),
    ("e", k(0x12, b'e', b'E')),
    ("f", k(0x21, b'f', b'F')),
    ("g", k(0x22, b'g', b'G')),
    ("h", k(0x23, b'h', b'H')),
    ("i", k(0x17, b'i', b'I')),
    ("j", k(0x24, b'j', b'J')),
    ("k", k(0x25, b'k', b'K')),
    ("l", k(0x26, b'l', b'L')),
    ("m", k(0x32, b'm', b'M')),
    ("n", k(0x31, b'n', b'N')),
    ("o", k(0x18, b'o', b'O')),
    ("p", k(0x19, b'p', b'P')),
    ("q", k(0x10, b'q', b'Q')),
    ("r", k(0x13, b'r', b'R')),
    ("s", k(0x1F, b's', b'S')),
    ("t", k(0x14, b't', b'T')),
    ("u", k(0x16, b'u', b'U')),
    ("v", k(0x2F, b'v', b'V')),
    ("w", k(0x11, b'w', b'W')),
    ("x", k(0x2D, b'x', b'X')),
    ("y", k(0x15, b'y', b'Y')),
    ("z", k(0x2C, b'z', b'Z')),
    ("0", k(0x0B, b'0', b')')),
    ("1", k(0x02, b'1', b'!')),
    ("2", k(0x03, b'2', b'@')),
    ("3", k(0x04, b'3', b'#')),
    ("4", k(0x05, b'4', b'$')),
    ("5", k(0x06, b'5', b'%')),
    ("6", k(0x07, b'6', b'^')),
    ("7", k(0x08, b'7', b'&')),
    ("8", k(0x09, b'8', b'*')),
    ("9", k(0x0A, b'9', b'(')),
    ("minus", k(0x0C, b'-', b'_')),
    ("equals", k(0x0D, b'=', b'+')),
    ("leftbracket", k(0x1A, b'[', b'{')),
    ("rightbracket", k(0x1B, b']', b'}')),
    ("backslash", k(0x2B, b'\\', b'|')),
    ("semicolon", k(0x27, b';', b':')),
    ("quote", k(0x28, b'\'', b'"')),
    ("comma", k(0x33, b',', b'<')),
    ("period", k(0x34, b'.', b'>')),
    ("slash", k(0x35, b'/', b'?')),
    ("backquote", k(0x29, b'`', b'~')),
    ("space", k(0x39, b' ', b' ')),
    ("enter", k(0x1C, 0x0D, 0x0D)),
    ("return", k(0x1C, 0x0D, 0x0D)),
    ("backspace", k(0x0E, 0x08, 0x08)),
    ("tab", k(0x0F, 0x09, 0x09)),
    ("escape", k(0x01, 0x1B, 0x1B)),
    ("esc", k(0x01, 0x1B, 0x1B)),
    ("f1", k(0x3B, 0, 0)),
    ("f2", k(0x3C, 0, 0)),
    ("f3", k(0x3D, 0, 0)),
    ("f4", k(0x3E, 0, 0)),
    ("f5", k(0x3F, 0, 0)),
    ("f6", k(0x40, 0, 0)),
    ("f7", k(0x41, 0, 0)),
    ("f8", k(0x42, 0, 0)),
    ("f9", k(0x43, 0, 0)),
    ("f10", k(0x44, 0, 0)),
    ("f11", k(0x57, 0, 0)),
    ("f12", k(0x58, 0, 0)),
    ("up", x(0x48, 0)),
    ("down", x(0x50, 0)),
    ("left", x(0x4B, 0)),
    ("right", x(0x4D, 0)),
    ("home", x(0x47, 0)),
    ("end", x(0x4F, 0)),
    ("pageup", x(0x49, 0)),
    ("pagedown", x(0x51, 0)),
    ("insert", x(0x52, 0)),
    ("delete", x(0x53, 0)),
    ("kp0", k(0x52, b'0', b'0')),
    ("kp1", k(0x4F, b'1', b'1')),
    ("kp2", k(0x50, b'2', b'2')),
    ("kp3", k(0x51, b'3', b'3')),
    ("kp4", k(0x4B, b'4', b'4')),
    ("kp5", k(0x4C, b'5', b'5')),
    ("kp6", k(0x4D, b'6', b'6')),
    ("kp7", k(0x47, b'7', b'7')),
    ("kp8", k(0x48, b'8', b'8')),
    ("kp9", k(0x49, b'9', b'9')),
    ("kpperiod", k(0x53, b'.', b'.')),
    ("kpplus", k(0x4E, b'+', b'+')),
    ("kpminus", k(0x4A, b'-', b'-')),
    ("kpmultiply", k(0x37, b'*', b'*')),
    ("kpdivide", x(0x35, b'/')),
    ("kpenter", x(0x1C, 0x0D)),
    ("lshift", m(0x2A, MOD_LSHIFT)),
    ("shift", m(0x2A, MOD_LSHIFT)),
    ("rshift", m(0x36, MOD_RSHIFT)),
    ("ctrl", m(0x1D, MOD_CTRL)),
    ("lctrl", m(0x1D, MOD_CTRL)),
    ("rctrl", mx(0x1D, MOD_CTRL)),
    ("alt", m(0x38, MOD_ALT)),
    ("lalt", m(0x38, MOD_ALT)),
    ("ralt", mx(0x38, MOD_ALT)),
    // The names .dosz packages' DOS.YML files use.
    ("leftshift", m(0x2A, MOD_LSHIFT)),
    ("rightshift", m(0x36, MOD_RSHIFT)),
    ("leftctrl", m(0x1D, MOD_CTRL)),
    ("rightctrl", mx(0x1D, MOD_CTRL)),
    ("leftalt", m(0x38, MOD_ALT)),
    ("rightalt", mx(0x38, MOD_ALT)),
    ("grave", k(0x29, b'`', b'~')),
    ("capslock", k(0x3A, 0, 0)),
    ("numlock", k(0x45, 0, 0)),
    ("scrolllock", k(0x46, 0, 0)),
    ("printscreen", x(0x37, 0)),
    // The 102nd key, beside left Shift on keyboards outside the US. Last,
    // so that typing a backslash uses the main one.
    ("extra_lt_gt", k(0x56, b'\\', b'|')),
];

pub fn lookup(name: &str) -> Option<PcKey> {
    let lower = name.to_ascii_lowercase();
    KEYS.iter().find(|(n, _)| *n == lower).map(|(_, key)| *key)
}

/// Names of `KEYS` that another name of the same key stands for: the
/// names a gamepad mapping is written with are DOS.YML's.
const ALIASES: [&str; 11] =
    ["return", "esc", "lshift", "shift", "rshift", "ctrl", "lctrl", "rctrl", "alt", "lalt", "ralt"];

/// Every PC key, once each, by the name a gamepad mapping writes it with:
/// `leftctrl` for left Ctrl, `escape` for Esc.
pub fn key_names() -> impl Iterator<Item = &'static str> {
    KEYS.iter().map(|(name, _)| *name).filter(|name| !ALIASES.contains(name) && *name != "grave")
}

/// The name of the key with set-1 scan code `scan` (an E0 key's if
/// `extended`), as `key_names` has it.
pub fn key_name(scan: u8, extended: bool) -> Option<&'static str> {
    key_names().find(|name| {
        lookup(name).is_some_and(|key| key.scan == scan && key.extended == extended)
    })
}

/// Map a character to (key, needs_shift) for typing text.
pub fn char_to_key(c: char) -> Option<(PcKey, bool)> {
    match c {
        '\n' | '\r' => return lookup("enter").map(|key| (key, false)),
        '\t' => return lookup("tab").map(|key| (key, false)),
        '\x08' => return lookup("backspace").map(|key| (key, false)),
        '\x1b' => return lookup("escape").map(|key| (key, false)),
        _ => {}
    }
    if !c.is_ascii() || c.is_ascii_control() {
        return None;
    }
    let b = c as u8;
    // Only the printable main-block keys; the keypad duplicates would
    // otherwise shadow digits and operators.
    KEYS.iter()
        .filter(|(n, _)| !n.starts_with("kp"))
        .find_map(|(_, key)| {
            if key.ascii == b {
                Some((*key, false))
            } else if key.shifted == b && key.shifted != key.ascii {
                Some((*key, true))
            } else {
                None
            }
        })
}

/// A step of typing a character (`keys_for_char`).
#[derive(Clone, Copy, Debug)]
pub enum TypeStep {
    Down { key: PcKey, ascii: u8 },
    Up { key: PcKey },
    /// A character no key types, as Alt and the keypad type it: a
    /// keystroke with no scan code (`queue_keystroke`).
    Char(u8),
}

/// The keys that type `c` in `layout`: its key with Shift and AltGr as it
/// needs them. A character the layout has on no key (or only as a dead
/// key's accent) is typed as the US keyboard types it, or else as Alt and
/// the keypad type any.
pub fn keys_for_char(c: char, layout: &crate::keylayout::Layout, out: &mut Vec<TypeStep>) -> Result<(), String> {
    let special = match c {
        '\n' | '\r' => Some("enter"),
        '\t' => Some("tab"),
        '\x08' => Some("backspace"),
        '\x1b' => Some("escape"),
        _ => None,
    };
    if let Some(name) = special {
        let key = lookup(name).expect("a key in the table");
        out.push(TypeStep::Down { key, ascii: 0 });
        out.push(TypeStep::Up { key });
        return Ok(());
    }
    let byte = crate::keylayout::cp437(c).ok_or_else(|| format!("cannot type character {:?}", c))?;
    let (key, shift, altgr, ascii) = match layout.reverse(byte) {
        Some((scan, shift, altgr)) => {
            (PcKey { scan, ascii: byte, shifted: byte, modifier: 0, extended: false }, shift, altgr, byte)
        }
        None => match char_to_key(c) {
            Some((key, shift)) => (key, shift, false, if shift { key.shifted } else { key.ascii }),
            None => {
                out.push(TypeStep::Char(byte));
                return Ok(());
            }
        },
    };
    let modifiers: Vec<PcKey> = [(shift, "lshift"), (altgr, "ralt")]
        .into_iter()
        .filter(|&(on, _)| on)
        .map(|(_, name)| lookup(name).expect("a key in the table"))
        .collect();
    for &m in &modifiers {
        out.push(TypeStep::Down { key: m, ascii: 0 });
    }
    out.push(TypeStep::Down { key, ascii });
    out.push(TypeStep::Up { key });
    for &m in modifiers.iter().rev() {
        out.push(TypeStep::Up { key: m });
    }
    Ok(())
}

pub fn names() -> Vec<&'static str> {
    KEYS.iter().map(|(n, _)| *n).collect()
}

/// The layout is saved by its code; the keys held, the dead key's accent
/// and whether Windows runs as they are. The keys pressed since
/// `take_pressed` start empty. What the machine knows of the queued
/// keystrokes (`unseen`, `made`) goes in a section of its own
/// (`save_queue`).
impl crate::savestate::State for KeyboardState {
    fn save(&self, w: &mut crate::savestate::Writer) {
        self.layout.code.to_string().save(w);
        self.held.save(w);
        self.dead.save(w);
        self.windows.save(w);
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        let mut code = String::new();
        code.load(r)?;
        self.layout = Layout::by_code(&code).unwrap_or(self.layout);
        self.held.load(r)?;
        self.pressed = [0; 8];
        self.struck = [0; 8];
        self.dead.load(r)?;
        self.windows.load(r)
    }
}

/// What the machine knows of the keystrokes queued in
/// `Bus::keyboard_buffer` beyond the queue itself: how many the BIOS's
/// keyboard interrupt hasn't run for (`drop_unseen_keys` throws those away
/// when a program ends), and how many each make code queued
/// (`bios_took_scan`), with its make code and the keystrokes with no make
/// code queued after it, and whether a make code was read and not handled
/// yet (`keyboard_byte_read`). A state saves them in a section of their
/// own, KEYQ, so states saved before it load. Version 1 had only the
/// counts: its entries' make codes are unknown (0), so a program's handler
/// that takes one of them, or a make code queued after them while they
/// wait, leaves its keystrokes queued, as before.
impl KeyboardState {
    pub fn save_queue(&self, w: &mut crate::savestate::Writer) {
        use crate::savestate::State;
        self.unseen.save(w);
        self.made.save(w);
        self.read.save(w);
        self.bios_reads.save(w);
    }

    pub fn load_queue(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        use crate::savestate::State;
        self.unseen.load(r)?;
        if r.version() == Some(1) {
            let mut counts = std::collections::VecDeque::<u8>::new();
            counts.load(r)?;
            self.made = counts
                .into_iter()
                .map(|count| Made {
                    count,
                    ..Made::default()
                })
                .collect();
            self.read = false;
            self.bios_reads = false;
            return Ok(());
        }
        self.made.load(r)?;
        self.read.load(r)?;
        self.bios_reads.load(r)
    }

    /// The key repeating and the typematic byte, which a state saves in a
    /// section of their own, TYPM, so states saved before it load.
    pub fn save_typematic(&self, typematic: u8, w: &mut crate::savestate::Writer) {
        use crate::savestate::State;
        typematic.save(w);
        let repeat = self
            .repeat
            .map(|r| ((r.scan, r.extended), r.host_char, r.at));
        repeat.save(w);
    }

    /// Load what `save_typematic` saved; the typematic byte it returns.
    pub fn load_typematic(
        &mut self,
        r: &mut crate::savestate::Reader,
    ) -> crate::savestate::Result<u8> {
        use crate::savestate::State;
        let mut typematic = 0u8;
        typematic.load(r)?;
        let mut repeat: Option<((u8, bool), Option<u8>, u64)> = None;
        repeat.load(r)?;
        self.repeat = repeat.map(|((scan, extended), host_char, at)| Repeat {
            scan,
            extended,
            host_char,
            at,
        });
        Ok(typematic)
    }

    /// For a state from before `save_typematic`: no key repeats, and the
    /// keyboard has its default rate (returned).
    pub fn forget_typematic(&mut self) -> u8 {
        self.repeat = None;
        crate::kbc::TYPEMATIC_DEFAULT
    }

    /// For a state from before `save_queue`: its queued keystrokes count
    /// as typed ahead, whatever the machine running before the load had
    /// queued.
    pub fn forget_queue(&mut self) {
        self.unseen = 0;
        self.made.clear();
        self.read = false;
        self.bios_reads = false;
    }
}

/// BDA 40:19h: the character code typed so far with Alt and the keypad.
const ALT_KEYPAD: u32 = 0x0419;
/// BDA 40:71h: bit 7 set by Ctrl+Break.
const BREAK_FLAG: u32 = 0x0471;
/// BDA 40:72h: 1234h for a warm boot (Ctrl+Alt+Del).
const RESET_FLAG: u32 = 0x0472;
/// BDA 40:97h: the keyboard's LEDs (bits 0-2: Scroll, Num and Caps Lock).
const LEDS: u32 = 0x0497;

/// What the ROM's keyboard interrupt does after `bios_scan`, in AH.
const AFTER_NOTHING: u8 = 0;
const AFTER_BREAK: u8 = 1;
const AFTER_PRINT_SCREEN: u8 = 2;
const AFTER_PAUSE: u8 = 3;

/// The keyboard buffer of a booted system: the keystrokes between the head
/// (40:1Ah) and the tail (40:1Ch), in the ring from 40:80h to 40:82h, which
/// the BIOS's services reach through the system's memory.
pub struct BiosBuffer;

impl BiosBuffer {
    fn bounds(bus: &mut Bus) -> (u16, u16) {
        let (start, end) = (bus.guest_read_16(0x0480), bus.guest_read_16(0x0482));
        if start < end && end - start >= 4 { (start, end) } else { (0x1E, 0x3E) }
    }

    /// The keystroke at the head, if there is one. Pointers outside the
    /// ring (a program's, or none set up) hold none.
    pub fn peek(bus: &mut Bus) -> Option<u16> {
        let (head, tail) = (bus.guest_read_16(0x041A), bus.guest_read_16(0x041C));
        if head == tail {
            return None;
        }
        let (start, end) = Self::bounds(bus);
        let in_ring = |p: u16| (start..end).contains(&p) && (p - start).is_multiple_of(2);
        if !in_ring(head) || !in_ring(tail) {
            return None;
        }
        Some(bus.guest_read_16(0x0400 + head as u32))
    }

    /// Take the keystroke at the head, if there is one.
    pub fn pop(bus: &mut Bus) -> Option<u16> {
        let key = Self::peek(bus)?;
        let (start, end) = Self::bounds(bus);
        let mut head = bus.guest_read_16(0x041A) + 2;
        if head >= end {
            head = start;
        }
        bus.guest_write_16(0x041A, head);
        Some(key)
    }

    /// Add a keystroke at the tail; false if the buffer is full.
    pub fn push(bus: &mut Bus, key: u16) -> bool {
        let (start, end) = Self::bounds(bus);
        let (head, tail) = (bus.guest_read_16(0x041A), bus.guest_read_16(0x041C));
        let mut next = tail + 2;
        if next >= end {
            next = start;
        }
        if next == head {
            return false;
        }
        bus.guest_write_16(0x0400 + tail as u32, key);
        bus.guest_write_16(0x041C, next);
        true
    }

    /// Add a keystroke at the head, to be taken next; false if the buffer
    /// is full.
    pub fn push_front(bus: &mut Bus, key: u16) -> bool {
        let (start, end) = Self::bounds(bus);
        let (head, tail) = (bus.guest_read_16(0x041A), bus.guest_read_16(0x041C));
        let at = if head <= start { end - 2 } else { head - 2 };
        if at == tail {
            return false;
        }
        bus.guest_write_16(0x0400 + at as u32, key);
        bus.guest_write_16(0x041A, at);
        true
    }

    /// The keystrokes in the buffer, head first.
    pub fn keys(bus: &mut Bus) -> Vec<u16> {
        let (start, end) = Self::bounds(bus);
        let (head, tail) = (bus.guest_read_16(0x041A), bus.guest_read_16(0x041C));
        let in_ring = |p: u16| (start..end).contains(&p) && (p - start).is_multiple_of(2);
        if !in_ring(head) || !in_ring(tail) {
            return Vec::new();
        }
        let mut keys = Vec::new();
        let mut at = head;
        while at != tail {
            keys.push(bus.guest_read_16(0x0400 + at as u32));
            at += 2;
            if at >= end {
                at = start;
            }
        }
        keys
    }

    /// Put `keys` in the buffer in place of what it holds, from its head.
    fn set(bus: &mut Bus, keys: &[u16]) {
        let tail = bus.guest_read_16(0x041C);
        bus.guest_write_16(0x041A, tail);
        for &key in keys {
            Self::push(bus, key);
        }
    }

    /// The BIOS's ring, from 40:1E to 40:3E, empty.
    pub fn reset(bus: &mut Bus) {
        for (at, value) in [(0x041A, 0x1E), (0x041C, 0x1E), (0x0480, 0x1E), (0x0482, 0x3E)] {
            bus.guest_write_16(at, value);
        }
    }

    /// Empty the buffer.
    pub fn clear(bus: &mut Bus) {
        let tail = bus.guest_read_16(0x041C);
        bus.guest_write_16(0x041A, tail);
    }
}

/// The digit a key of the keypad types with Alt held, for a character code.
fn keypad_digit(scan: u8) -> Option<u8> {
    match scan {
        0x47..=0x49 => Some(scan - 0x47 + 7),
        0x4B..=0x4D => Some(scan - 0x4B + 4),
        0x4F..=0x51 => Some(scan - 0x4F + 1),
        0x52 => Some(0),
        _ => None,
    }
}

/// The keyboard interrupt of a booted system (`bios::KBD_HANDLER`), as a
/// PC's BIOS runs it for the scan code in AL: the shift keys' and the
/// locks' state at 40:17h, 40:18h and 40:96h, and the keystrokes a key
/// types in the buffer (`BiosBuffer`), from the US layout. Ctrl+Alt+Del
/// restarts the machine. AH returns what the ROM does next: call INT 1Bh
/// (Ctrl+Break) or INT 05h (Print Screen), or wait (Pause). DOSBox-X's
/// `IRQ1_Handler` (bios_keyboard.cpp) does the same.
pub fn bios_scan(cpu: &mut Cpu) {
    let code = cpu.get_al();
    let after = bios_key(&mut cpu.bus, code);
    cpu.set_reg8(iced_x86::Register::AH, after);
}

fn bios_key(bus: &mut Bus, code: u8) -> u8 {
    let mut flags = bus.guest_read_8(FLAGS as u32);
    let mut flags2 = bus.guest_read_8(FLAGS2 as u32);
    let mut flags3 = bus.guest_read_8(FLAGS3 as u32);
    let mut leds = bus.guest_read_8(LEDS);
    let e0 = flags3 & 0x02 != 0;
    let e1 = flags3 & 0x01 != 0;
    let (scan, make) = (code & 0x7F, code & 0x80 == 0);
    let mut after = AFTER_NOTHING;
    let mut keystroke: Option<u16> = None;
    let mut pausing = false;
    match code {
        // The keyboard's answers to commands, not keys.
        0x00 | 0xEE | 0xFA | 0xFE | 0xFF => {}
        0xE0 => flags3 |= 0x02,
        0xE1 => flags3 |= 0x01,
        // The shifts the keyboard sends around some grey keys.
        0x2A | 0xAA | 0x36 | 0xB6 if e0 => {}
        0x2A | 0xAA => set_bit(&mut flags, 0x02, make),
        0x36 | 0xB6 => set_bit(&mut flags, 0x01, make),
        // Ctrl, or the first half of Pause (E1 1D 45).
        0x1D | 0x9D => {
            if !e1 {
                if e0 { set_bit(&mut flags3, 0x04, make) } else { set_bit(&mut flags2, 0x01, make) }
                set_bit(&mut flags, 0x04, flags2 & 0x01 != 0 || flags3 & 0x04 != 0);
            }
        }
        0x38 | 0xB8 => {
            if e0 { set_bit(&mut flags3, 0x08, make) } else { set_bit(&mut flags2, 0x02, make) }
            let alt = flags2 & 0x02 != 0 || flags3 & 0x08 != 0;
            set_bit(&mut flags, 0x08, alt);
            // A character code typed on the keypad with Alt comes when Alt
            // is let go.
            if !alt {
                let typed = bus.guest_read_8(ALT_KEYPAD);
                if typed != 0 {
                    keystroke = Some(typed as u16);
                    bus.guest_write_8(ALT_KEYPAD, 0);
                }
            }
        }
        0x3A | 0xBA => {
            if make && flags2 & 0x40 == 0 {
                flags ^= 0x40;
            }
            set_bit(&mut flags2, 0x40, make);
        }
        // Pause (E1 1D 45), or Num Lock.
        0x45 | 0xC5 if e1 => {
            flags3 &= !0x01;
            if make && flags2 & 0x08 == 0 {
                flags2 |= 0x08;
                pausing = true;
                after = AFTER_PAUSE;
            }
        }
        0x45 | 0xC5 => {
            if make && flags2 & 0x20 == 0 {
                flags ^= 0x20;
            }
            set_bit(&mut flags2, 0x20, make);
        }
        // Ctrl+Break (E0 46), or Scroll Lock.
        0x46 if e0 => {
            flags3 &= !0x02;
            bus.guest_write_8(BREAK_FLAG, 0x80);
            BiosBuffer::clear(bus);
            keystroke = Some(0);
            after = AFTER_BREAK;
        }
        0xC6 if e0 => {}
        0x46 | 0xC6 => {
            if make && flags2 & 0x10 == 0 {
                flags ^= 0x10;
            }
            set_bit(&mut flags2, 0x10, make);
        }
        // Print Screen (E0 37), or the keypad's *.
        0x37 if e0 => after = AFTER_PRINT_SCREEN,
        0xB7 if e0 => {}
        _ if !make => {
            if scan == 0x52 {
                flags2 &= !0x80;
            }
        }
        _ => {
            let ctrl_alt = flags & 0x0C == 0x0C;
            if scan == 0x53 && ctrl_alt {
                // Ctrl+Alt+Del: a warm boot.
                bus.guest_write_16(RESET_FLAG, 0x1234);
                bus.reset_requested = true;
            } else if scan == 0x52 && (e0 || (flags & 0x20 == 0) == (flags & 0x03 == 0)) {
                // Insert switches the insert mode.
                if flags2 & 0x80 == 0 {
                    flags ^= 0x80;
                }
                flags2 |= 0x80;
                keystroke = Some(grey_keystroke(scan, e0, flags));
            } else if let (Some(digit), false, true) = (keypad_digit(scan), e0, flags & 0x08 != 0) {
                let typed = bus.guest_read_8(ALT_KEYPAD);
                bus.guest_write_8(ALT_KEYPAD, typed.wrapping_mul(10).wrapping_add(digit));
            } else {
                keystroke = Some(if e0 { grey_keystroke(scan, true, flags) } else { plain_keystroke(scan, flags) });
            }
        }
    }
    if code != 0xE0 {
        flags3 &= !0x02;
    }
    // Any key ends a pause.
    if make && code != 0xE0 && code != 0xE1 && !pausing && !e1 {
        flags2 &= !0x08;
    }
    leds = (leds & !0x07) | (flags >> 4) & 0x07;
    bus.guest_write_8(FLAGS as u32, flags);
    bus.guest_write_8(FLAGS2 as u32, flags2);
    bus.guest_write_8(FLAGS3 as u32, flags3);
    bus.guest_write_8(LEDS, leds);
    if let Some(key) = keystroke {
        BiosBuffer::push(bus, key);
    }
    after
}

/// The keystroke of a key without the E0 prefix, from the US layout, as the
/// BIOS's tables have it.
fn plain_keystroke(scan: u8, flags: u8) -> u16 {
    let mods = Mods { shift: flags & 0x03 != 0, caps: flags & 0x40 != 0, num: flags & 0x20 != 0, altgr: false };
    let ascii = match Layout::us().translate(scan, false, mods).0 {
        Typed::Char(c) => c,
        _ => 0,
    };
    bios_keystroke(scan, ascii, flags)
}

/// The keystroke of a grey key (E0 first): the enhanced keyboard's E0h in
/// place of the character, keypad Enter and / as their own.
fn grey_keystroke(scan: u8, e0: bool, flags: u8) -> u16 {
    let (alt, ctrl) = (flags & 0x08 != 0, flags & 0x04 != 0);
    match scan {
        _ if !e0 => plain_keystroke(scan, flags),
        0x1C if alt => 0xA600,
        0x1C if ctrl => 0xE00A,
        0x1C => 0xE00D,
        0x35 if alt => 0xA400,
        0x35 if ctrl => 0x9500,
        0x35 => 0xE02F,
        _ if alt => bios_keystroke(scan, 0, flags),
        _ if ctrl => bios_keystroke(scan, 0, flags) & 0xFF00 | 0xE0,
        _ => (scan as u16) << 8 | 0xE0,
    }
}

/// Whether Pause still holds a booted system: AH=3 while it does, for the
/// ROM's keyboard interrupt to wait on.
pub fn bios_paused(cpu: &mut Cpu) {
    let paused = cpu.bus.guest_read_8(FLAGS2 as u32) & 0x08 != 0;
    cpu.set_reg8(iced_x86::Register::AH, if paused { AFTER_PAUSE } else { AFTER_NOTHING });
}
