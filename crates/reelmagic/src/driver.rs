//! What the card's driver, FMPDRV.EXE, does for a program: its calls, its
//! handles and their items, and the events it sends to a routine of the
//! program's.
//!
//! A call has a command in BH, a handle in BL, a function or an item in CX
//! and a value in DX:AX, and gives a result in DX:AX and an error in BX.
//! The behaviour is that of version 1.11, the one most games came with.

use crate::film::{Film, Picture};
use crate::keys::Keys;
use crate::{TICKS, fcode, keys};
use rust_dos_savestate::state_fields;
use std::collections::{BTreeMap, VecDeque};

/// A film's state, item 204h.
pub const PAUSED: u32 = 1;
pub const STOPPED: u32 = 2;
pub const PLAYING: u32 = 4;

/// The events, and what each one's value is.
pub mod event {
    /// Read ahead: the film has gone on to another place, or has used the
    /// bytes of the program's buffer up to item 302h. No value.
    pub const READ_AHEAD: u8 = 1;
    /// The film's bytes from here on are wanted: the routine sets the
    /// items 303h, 304h and 307h.
    pub const DATA: u8 = 2;
    /// The film goes on from this byte.
    pub const MOVED: u8 = 3;
    /// A film opens; the open call's value. An answer other than 0 refuses.
    pub const OPENING: u8 = 4;
    pub const CLOSING: u8 = 5;
    /// The film stopped; the state it was in.
    pub const STOPPED: u8 = 7;
}

/// The items, as far as the driver itself uses them.
mod item {
    pub const KIND: u16 = 0x202;
    pub const STATE: u16 = 0x204;
    pub const POSITION: u16 = 0x206;
    pub const KEY: u16 = 0x210;
    pub const READ_AHEAD_AT: u16 = 0x302;
    pub const BUFFER_OFFSET: u16 = 0x303;
    pub const BUFFER_SIZE: u16 = 0x304;
    pub const BUFFER: u16 = 0x307;
    pub const SIZE: u16 = 0x403;
    pub const SOURCE_AT: u16 = 0x406;
    pub const SOURCE_SIZE: u16 = 0x407;
    pub const PLACE: u16 = 0x408;
    pub const PLACE_SIZE: u16 = 0x409;
    pub const HIGH_COLOUR: u16 = 0x40A;
    pub const LOW_COLOUR: u16 = 0x40B;
    pub const INDEX_IGNORED: u16 = 0x40C;
    pub const INDEX: u16 = 0x40D;
    pub const ORDER: u16 = 0x40E;
}

mod error {
    /// DOS's error 2 for the file, with 100h.
    pub const NO_FILE: u16 = 0x102;
    pub const KIND_OF_OPEN: u16 = 0x200;
    pub const HANDLE: u16 = 0x300;
    pub const COMMAND: u16 = 0x500;
    pub const ITEM: u16 = 0x700;
    /// The film has no items of this hundred.
    pub const ITEMS: u16 = 0x800;
    pub const READ_ONLY: u16 = 0x900;
    pub const NO_ROUTINE: u16 = 0xD00;
}

/// What happens at a film's end: the low byte of play's function.
mod at_end {
    pub const PAUSE: u8 = 1;
    pub const KEEP: u8 = 2;
    pub const REPEAT: u8 = 4;
    pub const CLOSE: u8 = 5;
}

/// How often the films are looked after while one plays.
const TURN: u64 = TICKS / 120;

/// How much of a file is read at a time.
const PIECE: usize = 32 << 10;

/// How many of those a playing film gets in one turn, far more than one
/// needs. A damaged film, whose packs are all due at once, would be read
/// and decoded to its end at the first turn.
const MOST_PIECES: usize = 8;

/// A program that brings the bytes itself is asked for more while fewer
/// than this wait: what a film takes in some 50 ms.
const LOW: usize = 8 << 10;

/// The largest cut-out of a film, and the smallest window it shows in.
const MOST: (u32, u32) = (352, 288);
const LEAST: (u32, u32) = (24, 16);

/// What the driver needs of the machine.
pub trait Host {
    /// The name at the real-mode address `pointer`, up to its 0 or, if
    /// `counted`, of the length its first byte gives.
    fn name(&mut self, pointer: u32, counted: bool) -> String;
    /// Whether there is a file of this name.
    fn exists(&mut self, name: &str) -> bool;
    /// Up to `len` bytes of the file from `at` on; none at its end.
    fn read(&mut self, name: &str, at: u64, len: usize) -> Vec<u8>;
    /// The bytes of a program's buffer: its segment, or 20000h and an XMS
    /// handle, the offset in it and the size. Fewer, if the memory ends.
    fn buffer(&mut self, buffer: u32, offset: u32, len: usize) -> Vec<u8>;
}

/// A call, as its registers have it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Call {
    pub command: u8,
    pub handle: u8,
    pub function: u16,
    pub value: u32,
}

/// An event, and the program's routine that takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub code: u8,
    pub handle: u8,
    pub value: u32,
    pub routine: Routine,
}
state_fields!(Event {
    code,
    handle,
    value,
    routine
});

/// What comes next for a call: an event to send first, or its result and
/// error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Event(Event),
    Done(u32, u16),
}

/// The routine a program has installed for events: its address, and how it
/// takes them (command 0Bh's function).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Routine {
    pub address: u32,
    pub form: u16,
}
state_fields!(Routine { address, form });

/// A film as it shows: what of it, where in the VGA mode's pixels (the
/// whole screen if the size is 0), and by which keys.
pub struct View<'a> {
    pub picture: &'a Picture,
    pub serial: (u8, u64),
    pub keys: Keys,
    pub source: (u32, u32, u32, u32),
    pub place: (u32, u32),
    pub size: (u32, u32),
}

#[derive(Default)]
struct Handle {
    film: Film,
    /// The file it is in, or none if the program brings its bytes.
    file: Option<String>,
    /// The program's routine for its events.
    routine: Option<Routine>,
    items: BTreeMap<u16, u32>,
    state: u32,
    /// What happens at the end, and the state play was called in.
    end: u8,
    before: u32,
    /// Pictures still to step on.
    steps: u32,
    /// The program has been asked for bytes.
    asked: bool,
    /// The place in the film at which it is told to read ahead.
    ahead_at: Option<u64>,
    closing: bool,
}
state_fields!(Handle {
    film,
    file,
    routine,
    items,
    state,
    end,
    before,
    steps,
    asked,
    ahead_at,
    closing
});

impl Handle {
    fn item(&self, item: u16) -> u32 {
        self.items
            .get(&item)
            .copied()
            .or(default(item))
            .unwrap_or(0)
    }

    /// How far the film is, item 206h. Crime Patrol, Drug Wars and Entity
    /// time what the player can hit by it, so it has to go with the picture
    /// shown. It is what the card has been given: all packs due by now by
    /// their own time (ISO/IEC 11172-1, system_clock_reference), some 0.3 s
    /// ahead of the picture in those games' films. Sigma's driver counts
    /// what it has read, which is ahead of this by up to its own buffer.
    fn position(&self) -> u32 {
        self.film.position() as u32
    }
}

/// An item's value before anyone sets it; none for one that can't be set.
fn default(item: u16) -> Option<u32> {
    Some(match item {
        0x207 => 0x0001_0001,
        item::KEY => fcode::DEFAULT_KEY,
        0x208 | 0x302..=0x305 | 0x307 | 0x402 | item::SOURCE_AT..=item::LOW_COLOUR => 0,
        item::INDEX_IGNORED => 0xFF00,
        item::INDEX => 0,
        item::ORDER => keys::ON_TOP,
        // The volumes, which change nothing yet.
        0x502 | 0x504 | 0x507 | 0x509 => 0,
        0x503 => 0x0064_0064,
        0x505 | 0x506 => 100,
        0x508 => 1,
        0x510 => 6000,
        _ => return None,
    })
}

#[derive(Default)]
pub struct Driver {
    handles: BTreeMap<u8, Handle>,
    /// What handle 0's items are: a new film's.
    defaults: BTreeMap<u16, u32>,
    /// The routine a new film has.
    routine: Option<Routine>,
    /// The film whose pictures the card shows: it has one channel.
    channel: Option<u8>,
    /// Events to send, and the one the program's routine is at.
    events: VecDeque<Event>,
    current: Option<Event>,
    /// The results of the calls that haven't returned. A program's routine
    /// calls the driver too, so there may be one within another.
    results: Vec<(u32, u16)>,
    /// The film the outermost call opens.
    opening: Option<u8>,
    /// When the films are looked after next.
    turn: Option<u64>,
    /// How many films were opened, which tells the pictures of one from
    /// those of the next with its handle.
    opened: u64,
}
state_fields!(Driver {
    handles,
    defaults,
    routine,
    channel,
    events,
    current,
    results,
    opening,
    turn,
    opened
});

/// How often an opening film's program is asked for more bytes until its
/// kind is known.
const LOOKS: u64 = 64 << 10;

impl Driver {
    /// Whether a call hasn't returned.
    pub fn busy(&self) -> bool {
        !self.results.is_empty()
    }

    /// Whether events wait to be sent.
    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    /// The program that used it has ended.
    pub fn program_ended(&mut self) {
        *self = Driver {
            opened: self.opened,
            ..Driver::default()
        };
    }

    /// When the films want to be looked after next (`advance`).
    pub fn next_turn(&self) -> Option<u64> {
        self.turn
    }

    /// Carry out a call, up to the first event it sends.
    pub fn call(&mut self, now: u64, call: Call, host: &mut dyn Host) -> Next {
        self.advance(now, host);
        let result = self.carry_out(now, call, host);
        self.plan(now);
        self.results.push(result);
        self.go_on()
    }

    /// Send the events that wait, outside a call.
    pub fn send_events(&mut self) -> Next {
        self.results.push((0, 0));
        self.go_on()
    }

    /// The program's routine has returned from the event with `answer`.
    pub fn answered(&mut self, now: u64, answer: u16, host: &mut dyn Host) -> Next {
        if let Some(event) = self.current.take() {
            self.take_answer(now, event, answer, host);
        }
        self.go_on()
    }

    fn go_on(&mut self) -> Next {
        // A call from the routine itself sends nothing: the call around it
        // does, once the routine has returned.
        if self.results.len() == 1 {
            if let Some(event) = self.events.pop_front() {
                self.current = Some(event);
                return Next::Event(event);
            }
            self.opening = None;
        }
        let (result, error) = self.results.pop().unwrap_or_default();
        Next::Done(result, error)
    }

    fn send(&mut self, code: u8, handle: u8, value: u32) {
        if let Some(routine) = self.handles.get(&handle).and_then(|h| h.routine) {
            self.events.push_back(Event {
                code,
                handle,
                value,
                routine,
            });
        }
    }

    fn take_answer(&mut self, now: u64, event: Event, answer: u16, host: &mut dyn Host) {
        let id = event.handle;
        let Some(h) = self.handles.get_mut(&id) else {
            return;
        };
        match event.code {
            event::OPENING if answer != 0 => {
                self.handles.remove(&id);
                self.events.retain(|e| e.handle != id);
                if self.opening == Some(id)
                    && let Some(result) = self.results.first_mut()
                {
                    *result = (0, error::KIND_OF_OPEN);
                }
            }
            event::DATA => {
                h.asked = false;
                // A jump while the program was asked makes it the wrong
                // place: it is asked again.
                if event.value as u64 == h.film.wants() {
                    let size = h.item(item::BUFFER_SIZE) as usize;
                    let (buffer, offset) = (h.item(item::BUFFER), h.item(item::BUFFER_OFFSET));
                    h.film.feed(&host.buffer(buffer, offset, size));
                }
                h.ahead_at = Some(match h.item(item::READ_AHEAD_AT) {
                    0 => 0,
                    used => event.value as u64 + used as u64,
                });
                let looks = !h.film.look() && h.film.wants() < LOOKS;
                self.read_ahead(id, false);
                if self.opening == Some(id) && looks {
                    self.ask(id);
                }
                self.advance(now, host);
            }
            event::CLOSING => {
                self.handles.remove(&id);
            }
            _ => {}
        }
    }

    /// Tell the program to read ahead where the film has come to the place
    /// for it, or in any case with `now`.
    fn read_ahead(&mut self, id: u8, now: bool) {
        if let Some(h) = self.handles.get_mut(&id)
            && let Some(at) = h.ahead_at
            && (now || h.film.position() >= at)
        {
            h.ahead_at = None;
            self.send(event::READ_AHEAD, id, 0);
        }
    }

    /// Ask the program for the film's next bytes.
    fn ask(&mut self, id: u8) {
        if self.handles.get(&id).is_some_and(|h| !h.asked) {
            self.read_ahead(id, true);
        }
        let Some(h) = self.handles.get_mut(&id) else {
            return;
        };
        if h.asked {
            return;
        }
        if h.routine.is_none() {
            // Nobody will bring any.
            h.film.feed(&[]);
            return;
        }
        h.asked = true;
        let wants = h.film.wants() as u32;
        self.send(event::DATA, id, wants);
    }

    /// Look after the films: give them the bytes they need by `now`, and
    /// do what happens where one has ended.
    pub fn advance(&mut self, now: u64, host: &mut dyn Host) {
        let ids: Vec<u8> = self.handles.keys().copied().collect();
        for id in ids {
            let Some(h) = self.handles.get_mut(&id) else {
                continue;
            };
            if h.closing || (h.state != PLAYING && h.steps == 0) {
                continue;
            }
            let (mut low, mut pieces) = (false, 0);
            loop {
                let hungry = if h.steps > 0 {
                    let waits = !h.film.step(now);
                    if !waits {
                        h.steps -= 1;
                    }
                    waits || (h.steps == 0 && h.film.advance(now))
                } else {
                    h.film.advance(now)
                };
                if !hungry {
                    if h.steps > 0 {
                        continue;
                    }
                    break;
                }
                let Some(file) = &h.file else {
                    h.film.hold(now);
                    low = true;
                    break;
                };
                if h.steps == 0 {
                    if pieces == MOST_PIECES {
                        break;
                    }
                    pieces += 1;
                }
                let bytes = host.read(file, h.film.wants(), PIECE);
                h.film.feed(&bytes);
            }
            low |= h.film.ahead() < LOW;
            let ended = h.state == PLAYING && h.film.ends_at().is_some_and(|end| end <= now);
            let asks = low && h.file.is_none() && !h.film.fed();
            self.read_ahead(id, false);
            if asks {
                self.ask(id);
            }
            if ended {
                self.ended(now, id);
            }
        }
        self.plan(now);
    }

    /// Set the next turn, if a film goes on.
    fn plan(&mut self, now: u64) {
        let busy = |h: &Handle| h.state == PLAYING || h.steps > 0;
        let turn = (now / TURN + 1) * TURN;
        self.turn = self.handles.values().any(busy).then_some(turn);
    }

    fn ended(&mut self, now: u64, id: u8) {
        let Some(h) = self.handles.get_mut(&id) else {
            return;
        };
        let state = match h.end {
            at_end::CLOSE => return self.close(now, id),
            at_end::REPEAT => PLAYING,
            at_end::KEEP => h.before,
            at_end::PAUSE => PAUSED,
            _ => STOPPED,
        };
        if state == PLAYING {
            // To the film's end from now on.
            h.film.stop_at(None);
            self.jump(now, id, 0);
        } else {
            self.send(event::STOPPED, id, PLAYING);
            self.rest(now, id, state);
        }
    }

    /// The film goes into a state in which it stands. Stopped, it gives the
    /// screen back to the VGA.
    fn rest(&mut self, now: u64, id: u8, state: u32) {
        let Some(h) = self.handles.get_mut(&id) else {
            return;
        };
        h.state = state;
        h.film.run(now, false);
        if state == STOPPED {
            h.steps = 0;
            h.film.hide();
            if self.channel == Some(id) {
                self.channel = None;
            }
        }
    }

    /// Give the film the card's channel. The one that has it is paused.
    fn take_channel(&mut self, now: u64, id: u8) {
        if let Some(other) = self.channel.replace(id).filter(|&other| other != id)
            && let Some(h) = self.handles.get_mut(&other)
        {
            h.film.hide();
            if h.state == PLAYING {
                self.send(event::STOPPED, other, PLAYING);
                self.rest(now, other, PAUSED);
            }
        }
    }

    /// The film goes on from the byte `at`. The picture it shows now stays
    /// until the first one from there.
    fn jump(&mut self, now: u64, id: u8, at: u32) {
        let Some(h) = self.handles.get_mut(&id) else {
            return;
        };
        if self.channel == Some(id) {
            h.film.sync(now);
        }
        h.film.jump(at as u64);
        h.film.run(now, h.state == PLAYING);
        if h.file.is_none() {
            h.ahead_at = Some(0);
            self.send(event::MOVED, id, at);
            self.read_ahead(id, true);
        }
    }

    fn stop(&mut self, now: u64, id: u8) {
        if let Some(h) = self.handles.get(&id).filter(|h| h.state != STOPPED) {
            self.send(event::STOPPED, id, h.state);
        }
        self.rest(now, id, STOPPED);
    }

    fn close(&mut self, now: u64, id: u8) {
        self.stop(now, id);
        let Some(h) = self.handles.get_mut(&id) else {
            return;
        };
        // The routine may still ask for the film's items.
        if h.file.is_none() && h.routine.is_some() {
            h.closing = true;
            self.send(event::CLOSING, id, 0);
        } else {
            self.handles.remove(&id);
        }
    }

    fn carry_out(&mut self, now: u64, call: Call, host: &mut dyn Host) -> (u32, u16) {
        let Call {
            command,
            handle: id,
            function,
            value,
        } = call;
        match command {
            0x01 => return self.open(now, function, value, host),
            0x09 => return self.set(id, function, value),
            0x0A => return self.get(id, function),
            // A film's own routine, or with handle 0 what new films have.
            0x0B => {
                let routine = (value != 0).then_some(Routine {
                    address: value,
                    form: function,
                });
                match self.handles.get_mut(&id) {
                    Some(h) => h.routine = routine,
                    None if id == 0 => self.routine = routine,
                    None => return (0, error::HANDLE),
                }
                return (0, 0);
            }
            // Unload (what is resident goes too, `reelmagic::service`), and
            // start anew. The films' programs still hear of it.
            0x0D | 0x0E => {
                let open = self.handles.iter().filter(|(_, h)| !h.closing);
                for id in open.map(|(&id, _)| id).collect::<Vec<_>>() {
                    self.close(now, id);
                }
                self.defaults.clear();
                self.routine = None;
                return (0, 0);
            }
            0x10 => return (0, 0),
            0x02..=0x07 => {}
            _ => return (0, error::COMMAND),
        }
        let Some(h) = self.handles.get_mut(&id).filter(|h| !h.closing) else {
            return (0, error::HANDLE);
        };
        let state = h.state;
        let place = match function & 0xF00 {
            0 | 0x200 => value,
            0x400 => h.position().saturating_add(value),
            _ => 0,
        };
        match command {
            0x02 => self.close(now, id),
            0x03 => {
                h.end = function as u8;
                h.before = state;
                h.film.stop_at((place != 0).then_some(place as u64));
                h.state = PLAYING;
                h.steps = 0;
                if state == STOPPED {
                    self.jump(now, id, 0);
                } else {
                    h.film.run(now, true);
                }
                self.take_channel(now, id);
                self.advance(now, host);
            }
            0x04 if state == PLAYING => {
                self.send(event::STOPPED, id, state);
                self.rest(now, id, PAUSED);
            }
            0x05 => self.stop(now, id),
            0x06 => {
                if state == PLAYING {
                    // As if paused and played again, which can't close it.
                    if h.end == at_end::CLOSE {
                        h.end = 0;
                    }
                    self.send(event::STOPPED, id, state);
                } else {
                    h.state = PAUSED;
                    // Where the last play was to stop is no bound here.
                    h.film.stop_at(None);
                }
                self.jump(now, id, place);
                self.advance(now, host);
            }
            0x04 | 0x07 if state == STOPPED => {
                h.state = PAUSED;
                h.film.stop_at(None);
                self.jump(now, id, 0);
                self.take_channel(now, id);
                self.step(now, id, if command == 7 { value.max(1) } else { 1 }, host);
            }
            0x07 => {
                // A film with sound goes on by one picture at least.
                let pictures = value.max(h.film.is_system() as u32);
                if state == PLAYING {
                    self.send(event::STOPPED, id, state);
                }
                self.rest(now, id, PAUSED);
                self.take_channel(now, id);
                self.step(now, id, pictures, host);
            }
            _ => {}
        }
        (0, 0)
    }

    fn step(&mut self, now: u64, id: u8, pictures: u32, host: &mut dyn Host) {
        if let Some(h) = self.handles.get_mut(&id) {
            h.steps = pictures.min(10_000);
            self.advance(now, host);
        }
    }

    fn open(&mut self, now: u64, function: u16, value: u32, host: &mut dyn Host) -> (u32, u16) {
        let refused = (0, error::KIND_OF_OPEN);
        let file = match function & 0xFF {
            1 => {
                let name = host.name(value, function & 0x1000 != 0);
                if function & 0x100 == 0 && !host.exists(&name) {
                    return (0, error::NO_FILE);
                }
                Some(name)
            }
            2 if self.routine.is_some() => None,
            2 => return (0, error::NO_ROUTINE),
            _ => return refused,
        };
        let Some(id) = (1..=255).find(|id| !self.handles.contains_key(id)) else {
            return refused;
        };
        let items = self.defaults.clone();
        let mut h = Handle {
            file,
            routine: self.routine,
            items,
            state: STOPPED,
            ..Handle::default()
        };
        h.film = Film::new(h.item(item::KEY));
        self.opened += 1;
        h.film.serial = self.opened << 32;
        if let Some(file) = &h.file {
            while !h.film.look() {
                let bytes = host.read(file, h.film.wants(), PIECE);
                h.film.feed(&bytes);
            }
        }
        let deferred = function & 0x100 != 0;
        let programs = h.file.is_none();
        self.handles.insert(id, h);
        if programs {
            self.send(event::OPENING, id, value);
            if self.results.is_empty() {
                self.opening = Some(id);
            }
            if !deferred {
                self.jump(now, id, 0);
                self.ask(id);
            }
        }
        (id as u32, 0)
    }

    /// Why the film `id` has no such item, or 0. Handle 0 has a new film's.
    fn no_item(&self, id: u8, item: u16) -> u16 {
        let file = match self.handles.get(&id) {
            Some(h) => h.file.is_some(),
            None if id == 0 => false,
            None => return error::HANDLE,
        };
        match item >> 8 {
            3 if file => error::ITEMS,
            2..=5 => match (item, default(item)) {
                (item::KIND | item::STATE | item::POSITION | item::SIZE, _) => 0,
                (_, Some(_)) => 0,
                _ => error::ITEM,
            },
            _ => error::ITEMS,
        }
    }

    fn get(&self, id: u8, item: u16) -> (u32, u16) {
        let Some(h) = self.handles.get(&id) else {
            // Handle 0's are set and not told.
            return (0, if id == 0 { error::ITEM } else { error::HANDLE });
        };
        let value = match item {
            item::KIND => h.film.kind(),
            item::STATE => h.state,
            item::POSITION => h.position(),
            item::SIZE if !h.items.contains_key(&item) => {
                h.film.video.map_or(0, |v| v.width | v.height << 16)
            }
            _ => h.item(item),
        };
        match self.no_item(id, item) {
            0 => (value, 0),
            error => (0, error),
        }
    }

    /// Set an item of a film's, or with handle 0 what new films have; with
    /// 2000h, what those that are open have too. 1000h lets a change wait
    /// for the ones that belong to it, which nothing here needs.
    fn set(&mut self, id: u8, function: u16, value: u32) -> (u32, u16) {
        let item = function & 0xFFF;
        if matches!(item, item::KIND | item::STATE | item::POSITION) {
            return (0, error::READ_ONLY);
        }
        let error = self.no_item(id, item);
        if error != 0 {
            return (0, error);
        }
        let old = match self.handles.get(&id) {
            // A film with sound doesn't say what it had before.
            Some(h) if h.film.is_system() && item >= 0x400 => 0,
            Some(_) => self.get(id, item).0,
            None => self
                .defaults
                .get(&item)
                .copied()
                .or(default(item))
                .unwrap_or(0),
        };
        let set = |h: &mut Handle| {
            h.items.insert(item, value);
            if item == item::KEY {
                h.film.key = value;
            }
            // Whoever draws the film draws it again.
            if (item::SOURCE_AT..=item::ORDER).contains(&item) {
                h.film.serial += 1;
            }
        };
        if id != 0 {
            self.handles.get_mut(&id).into_iter().for_each(set);
        } else {
            self.defaults.insert(item, value);
            if function & 0x2000 != 0 {
                self.handles.values_mut().for_each(set);
            }
        }
        (old, 0)
    }

    /// The film as it shows over the VGA's picture since the last call or
    /// turn. Looking changes nothing.
    pub fn view(&self) -> Option<View<'_>> {
        let id = self.channel?;
        let h = self.handles.get(&id)?;
        let pair = |v: u32| (v & 0xFFFF, v >> 16);
        let item = |i| h.item(i);
        let size = pair(item(item::PLACE_SIZE));
        let small = |have: u32, least: u32| have != 0 && have < least;
        if item(item::ORDER) == keys::HIDDEN || small(size.0, LEAST.0) || small(size.1, LEAST.1) {
            return None;
        }
        let keys = Keys {
            order: item(item::ORDER),
            high: item(item::HIGH_COLOUR),
            low: item(item::LOW_COLOUR),
            ignored: item(item::INDEX_IGNORED) as u8,
            index: item(item::INDEX) as u8,
        };
        let (at, cut) = (pair(item(item::SOURCE_AT)), pair(item(item::SOURCE_SIZE)));
        let place = pair(item(item::PLACE));
        let picture = h.film.picture()?;
        let part = |at: u32, cut: u32, has: usize, most: u32| {
            let at = at.min(has as u32 - 1);
            let left = (has as u32 - at).min(most);
            (at, if cut == 0 { left } else { cut.min(left) })
        };
        let (x, w) = part(at.0, cut.0, picture.width, MOST.0);
        let (y, h_) = part(at.1, cut.1, picture.height, MOST.1);
        Some(View {
            picture,
            serial: (id, h.film.serial),
            keys,
            source: (x, y, w, h_),
            place,
            size,
        })
    }

    /// Whether no film sounds.
    pub fn is_silent(&self) -> bool {
        self.handles
            .values()
            .all(|h| h.state != PLAYING || h.film.is_silent())
    }

    /// The films' sound up to `now`, added to `out` (`Film::sound`).
    pub fn sound(&mut self, now: u64, out: &mut [(f32, f32)]) {
        let playing = |h: &&mut Handle| h.state == PLAYING;
        self.handles
            .values_mut()
            .filter(playing)
            .for_each(|h| h.film.sound(now, out));
    }
}
