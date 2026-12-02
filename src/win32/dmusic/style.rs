//! Styles' patterns and the composition engine of DMSTYLE.DLL: what a
//! segment's style, chord and command tracks play.
//!
//! A style holds parts, each a measure or more of notes written as music
//! values (a chord position, a scale offset and accidentals in an
//! octave) in up to 32 variations, and patterns, each a groove range and
//! an embellishment with references to parts on performance channels.
//! A segment's style track names the style, its command track the groove
//! level and embellishments, and its chord track the chords. For each
//! measure the engine picks the pattern whose groove range holds the
//! groove level, for each of its parts a variation that fits the chord,
//! and turns the part's notes into MIDI notes through the chord and its
//! scale, as the part's play mode says. A command that asks for an
//! embellishment or another groove level ends the pattern playing, and
//! the next one starts there. A motif is a pattern that a segment of its
//! own (IDirectMusicStyle::GetMotif) plays once, over the chord the
//! primary segment has where it starts.
//!
//! What this leaves out of Windows' engine: the random ranges of a
//! note's time, duration and velocity (bTimeRange and the others), which
//! play at their middle values, inversions, a pattern's chord rhythm,
//! and the transitions a variation is written for (DMUS_VARIATIONF_DEST_).
//! A segment's composition is made when it starts to play, and its
//! repeats play the same notes.

use super::Desc;
use super::files::{Ev, PPQ, Timed};
use super::riff::{Chunk, i32_at, items, u16_at, u32_at};

/// The W32 version whose states keep styles' patterns and segments'
/// chord, command, style and motif tracks.
pub const STYLES_SAVED: u16 = 135;

/// A note of a part (DMUS_IO_STYLENOTE).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// Its grid in the part, the variations it plays in, its duration in
    /// ticks and its offset from the grid.
    pub grid: i32,
    pub variations: u32,
    pub duration: i32,
    pub offset: i16,
    pub value: u16,
    pub velocity: u8,
    /// Its DMUS_PLAYMODE_ flags, or DMUS_PLAYMODE_NONE for the part's.
    pub play_mode: u8,
}

/// A curve of a part (DMUS_IO_STYLECURVE).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    pub grid: i32,
    pub variations: u32,
    pub duration: i32,
    pub reset_duration: i32,
    pub offset: i16,
    pub from: i16,
    pub to: i16,
    pub reset: i16,
    pub kind: u8,
    pub shape: u8,
    pub cc: u8,
    pub flags: u8,
}

/// A part of a style (DMUS_IO_STYLEPART): its GUID, time signature,
/// each variation's choices (DMUS_VARIATIONF_), length in measures, play
/// mode, notes and curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub id: [u8; 16],
    pub sig: (u8, u8, u16),
    pub choices: Vec<u32>,
    pub measures: u16,
    pub play_mode: u8,
    pub notes: Vec<Note>,
    pub curves: Vec<Curve>,
}

/// A pattern's reference to a part (DMUS_IO_PARTREF): the part, the
/// performance channel it plays on, the lock that makes parts take the
/// same variation, the subchord level and how its variation is picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartRef {
    pub part: [u8; 16],
    pub pchannel: u32,
    pub lock: u8,
    pub level: u8,
    pub random: u8,
}

/// A pattern of a style (DMUS_IO_PATTERN): its name, time signature,
/// groove range, embellishment (DMUS_EMBELLISHT_), length in measures
/// and parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pattern {
    pub name: String,
    pub sig: (u8, u8, u16),
    pub groove: (u8, u8),
    pub embellishment: u16,
    pub measures: u16,
    pub parts: Vec<PartRef>,
}

/// A chord's subchord (DMUS_IO_SUBCHORD): the chord's notes from its
/// root and the scale's from its root (bit 0 the root, 24 bits), the
/// levels it is for, and the roots (0 to 23).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubChord {
    pub chord: u32,
    pub scale: u32,
    pub levels: u32,
    pub chord_root: u8,
    pub scale_root: u8,
}

/// C major, DirectMusic's chord where a segment has none.
fn c_major() -> SubChord {
    SubChord {
        chord: 0x91,
        scale: super::content::MAJOR,
        levels: 0xFFFF_FFFF,
        chord_root: 0,
        scale_root: 0,
    }
}

/// The time signature of a style's or a pattern's header.
fn sig_at(d: &[u8]) -> Option<(u8, u8, u16)> {
    Some((*d.first()?, *d.get(1)?, u16_at(d, 2)?))
}

/// A style's parts ("part" lists) and patterns ("pttn" lists).
pub fn style_parts(riff: &Chunk) -> (Vec<Part>, Vec<Pattern>) {
    let parts = riff
        .children()
        .filter(|c| c.is_list() && c.form == *b"part")
        .filter_map(|c| part(&c))
        .collect();
    let patterns = riff
        .children()
        .filter(|c| c.is_list() && c.form == *b"pttn")
        .filter_map(|c| pattern(&c))
        .collect();
    (parts, patterns)
}

fn part(list: &Chunk) -> Option<Part> {
    let h = list.find(b"prth")?.data;
    let choices = (0..32).map(|i| u32_at(h, 4 + 4 * i).unwrap_or(0)).collect();
    let notes = list
        .find(b"note")
        .map(|n| {
            items(n.data)
                .filter_map(|i| {
                    Some(Note {
                        grid: i32_at(i, 0)?,
                        variations: u32_at(i, 4)?,
                        duration: i32_at(i, 8)?,
                        offset: u16_at(i, 12)? as i16,
                        value: u16_at(i, 14)?,
                        velocity: *i.get(16)?,
                        play_mode: *i.get(21)?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let curves = list
        .find(b"crve")
        .map(|c| {
            items(c.data)
                .filter_map(|i| {
                    Some(Curve {
                        grid: i32_at(i, 0)?,
                        variations: u32_at(i, 4)?,
                        duration: i32_at(i, 8)?,
                        reset_duration: i32_at(i, 12)?,
                        offset: u16_at(i, 16)? as i16,
                        from: u16_at(i, 18)? as i16,
                        to: u16_at(i, 20)? as i16,
                        reset: u16_at(i, 22)? as i16,
                        kind: *i.get(24)?,
                        shape: *i.get(25)?,
                        cc: *i.get(26)?,
                        flags: *i.get(27)?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Part {
        id: h.get(132..148)?.try_into().ok()?,
        sig: sig_at(h)?,
        choices,
        measures: u16_at(h, 148)?.max(1),
        play_mode: *h.get(150)?,
        notes,
        curves,
    })
}

fn pattern(list: &Chunk) -> Option<Pattern> {
    let h = list.find(b"ptnh")?.data;
    let name = list
        .find_list(b"UNFO")
        .and_then(|u| u.find(b"UNAM"))
        .map(|n| super::riff::wide_string(n.data))
        .unwrap_or_default();
    let parts = list
        .children()
        .filter(|c| c.is_list() && c.form == *b"pref")
        .filter_map(|p| {
            let r = p.find(b"prfc")?.data;
            // DirectX 6's reference has no channel of its own: the
            // logical part is the channel.
            let logical = u16_at(r, 16)? as u32;
            Some(PartRef {
                part: r.get(..16)?.try_into().ok()?,
                pchannel: u32_at(r, 24).unwrap_or(logical),
                lock: *r.get(18)?,
                level: *r.get(19)?,
                random: *r.get(21)?,
            })
        })
        .collect();
    Some(Pattern {
        name,
        sig: sig_at(h)?,
        groove: (*h.get(4)?, *h.get(5)?),
        embellishment: u16_at(h, 6)?,
        measures: u16_at(h, 8)?.max(1),
        parts,
    })
}

/// A chord track ("cord"): a chord at each "crdb" chunk's time.
pub fn chord_track(cord: &Chunk) -> Vec<Timed> {
    let mut out = Vec::new();
    for c in cord.children().filter(|c| c.is(b"crdb")) {
        let d = c.data;
        let Some(size) = u32_at(d, 0).map(|s| s as usize) else {
            continue;
        };
        let Some(mt) = i32_at(d, 4 + 32) else {
            continue;
        };
        let at = 4 + size;
        let (Some(count), Some(sub)) = (u32_at(d, at), u32_at(d, at + 4)) else {
            continue;
        };
        let subs = (0..count as usize)
            .filter_map(|i| {
                let s = d.get(at + 8 + i * sub as usize..)?;
                Some(SubChord {
                    chord: u32_at(s, 0)?,
                    scale: u32_at(s, 4)?,
                    levels: u32_at(s, 12)?,
                    chord_root: *s.get(16)?,
                    scale_root: *s.get(17)?,
                })
            })
            .collect();
        out.push(Timed {
            mt,
            ev: Ev::Chord { subs },
        });
    }
    out
}

/// A command track ("cmnd", DMUS_IO_COMMAND items).
pub fn command_track(data: &[u8]) -> Vec<Timed> {
    items(data)
        .filter_map(|i| {
            Some(Timed {
                mt: i32_at(i, 0)?,
                ev: Ev::Command {
                    command: *i.get(7)?,
                    groove: *i.get(8)?,
                },
            })
        })
        .collect()
}

/// A style track ("sttr"): the reference ("DMRF") of the style at each
/// "strf" list's time ("stmp").
pub fn style_track(sttr: &Chunk) -> Vec<Timed> {
    sttr.children()
        .filter(|c| c.is_list() && c.form == *b"strf")
        .filter_map(|strf| {
            let mt = strf.find(b"stmp").and_then(|t| i32_at(t.data, 0))?;
            let desc = reference(&strf.find_list(b"DMRF")?);
            Some(Timed {
                mt,
                ev: Ev::StyleRef { desc, style: 0 },
            })
        })
        .collect()
}

/// A reference to an object ("DMRF"): the description a loader finds it
/// by, from its header ("refh") and the chunks its flags name.
pub fn reference(dmrf: &Chunk) -> Desc {
    use super::{DMUS_OBJ_CATEGORY, DMUS_OBJ_FILENAME, DMUS_OBJ_NAME, DMUS_OBJ_OBJECT};
    let mut d = Desc::default();
    if let Some(h) = dmrf.find(b"refh")
        && let (Some(class), Some(valid)) = (h.data.get(..16), u32_at(h.data, 16))
    {
        d.class.copy_from_slice(class);
        d.valid = valid | super::DMUS_OBJ_CLASS;
    }
    let wide = |id: &[u8; 4]| dmrf.find(id).map(|c| super::riff::wide_string(c.data));
    if let Some(g) = dmrf.find(b"guid").and_then(|g| g.data.get(..16)) {
        d.object.copy_from_slice(g);
    } else {
        d.valid &= !DMUS_OBJ_OBJECT;
    }
    match wide(b"name") {
        Some(n) => d.name = n,
        None => d.valid &= !DMUS_OBJ_NAME,
    }
    match wide(b"file") {
        Some(f) => d.file = f,
        None => d.valid &= !DMUS_OBJ_FILENAME,
    }
    match wide(b"catg") {
        Some(c) => d.category = c,
        None => d.valid &= !DMUS_OBJ_CATEGORY,
    }
    if let Some(v) = dmrf.find(b"vers")
        && let (Some(ms), Some(ls)) = (u32_at(v.data, 0), u32_at(v.data, 4))
    {
        d.version = (ms, ls);
    } else {
        d.valid &= !super::DMUS_OBJ_VERSION;
    }
    // Only what finds the object.
    d.valid &= DMUS_OBJ_OBJECT
        | super::DMUS_OBJ_CLASS
        | DMUS_OBJ_NAME
        | DMUS_OBJ_CATEGORY
        | DMUS_OBJ_FILENAME
        | super::DMUS_OBJ_FULLPATH
        | super::DMUS_OBJ_VERSION;
    d
}

/// DMUS_PLAYMODE_ flags.
const KEY_ROOT: u8 = 1;
const CHORD_ROOT: u8 = 2;
const SCALE_INTERVALS: u8 = 4;
const CHORD_INTERVALS: u8 = 8;
const PLAYMODE_NONE: u8 = 16;

/// The notes of a pattern of 24 bits from `root`, the lowest first:
/// those of a chord or a scale over two octaves.
fn tones(pattern: u32, root: i32) -> Vec<i32> {
    (0..24)
        .filter(|i| pattern & (1 << i) != 0)
        .map(|i| root + i)
        .collect()
}

/// The `n`th of the notes `of`, which repeat an octave up past the last
/// one of the first octave (from `root`).
fn nth(of: &[i32], root: i32, n: i32) -> i32 {
    let octave: Vec<i32> = of.iter().copied().filter(|&t| t < root + 12).collect();
    if octave.is_empty() {
        return root + 12 * (n / 12);
    }
    let len = octave.len() as i32;
    octave[n.rem_euclid(len) as usize] + 12 * n.div_euclid(len)
}

/// The note `steps` notes of the scale above `from`, the first step
/// going to the scale's next note when `from` isn't one of its notes.
fn up_scale(scale: &[i32], scale_root: i32, from: i32, steps: i32) -> i32 {
    // The scale's notes in every octave, as pitch classes from its root.
    let classes: Vec<i32> = scale
        .iter()
        .map(|t| (t - scale_root).rem_euclid(12))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if classes.is_empty() {
        return from + steps;
    }
    let in_scale = |n: i32| classes.contains(&(n - scale_root).rem_euclid(12));
    let mut note = from;
    for _ in 0..steps {
        note += 1;
        while !in_scale(note) {
            note += 1;
        }
    }
    note
}

/// The MIDI note of the music value `value` in the play mode `mode`
/// (DMUS_PLAYMODE_), over the subchord `c`; None if it isn't one.
///
/// A music value is an octave, a chord position, a scale offset and
/// accidentals, a nibble each, the last signed. With chord intervals the
/// chord position picks a note of the chord, and the scale offset goes up
/// the scale from it; with scale intervals alone the chord position
/// counts two notes of the scale, as the notes of a triad lie. The root
/// is the chord's or the key's (the scale's), and the octave counts 12
/// from MIDI note 0. A fixed note's value is its MIDI note, from the
/// root that its mode names.
pub fn midi_note(value: u16, mode: u8, c: &SubChord) -> Option<u8> {
    let root = if mode & CHORD_ROOT != 0 {
        c.chord_root as i32
    } else if mode & KEY_ROOT != 0 {
        c.scale_root as i32
    } else {
        0
    };
    let note = if mode & (SCALE_INTERVALS | CHORD_INTERVALS) == 0 {
        value as i32 + root
    } else {
        let octave = (value >> 12) as i32;
        let position = ((value >> 8) & 0xF) as i32;
        let offset = ((value >> 4) & 0xF) as i32;
        let accidentals = ((value & 0xF) as i32 ^ 8) - 8;
        let scale_root = c.scale_root as i32;
        let scale = tones(c.scale, scale_root);
        let base = if mode & CHORD_INTERVALS != 0 {
            let chord = tones(c.chord, root);
            let tone = nth(&chord, root, position);
            if mode & SCALE_INTERVALS != 0 {
                up_scale(&scale, scale_root, tone, offset)
            } else {
                tone + offset
            }
        } else {
            up_scale(&scale, scale_root, root, position * 2 + offset)
        };
        12 * octave + base + accidentals
    };
    u8::try_from(note).ok().filter(|&n| n < 128)
}

/// The play mode a note plays in.
fn mode_of(n: &Note, p: &Part) -> u8 {
    if n.play_mode & PLAYMODE_NONE != 0 {
        p.play_mode
    } else {
        n.play_mode
    }
}

/// DMUS_VARIATIONF_ flags: the chords a variation is written for.
const VAR_MAJOR: u32 = 0x7F;
const VAR_ROOT_SCALE: u32 = 0x0020_0000;
const VAR_ROOT_FLAT: u32 = 0x0040_0000;
const VAR_ROOT_SHARP: u32 = 0x0080_0000;
const VAR_TRIAD: u32 = 0x0100_0000;
const VAR_6AND7: u32 = 0x0200_0000;
const VAR_COMPLEX: u32 = 0x0400_0000;
const VAR_DISABLED: u32 = 0x8000_0000;

/// The DMUS_VARIATIONF_ flags of the chord `c`: its degree in the scale
/// and its kind (major, minor, other), where its root lies (on the
/// scale, a semitone below one of its notes or above), and how many
/// notes it has.
fn chord_flags(c: &SubChord) -> u32 {
    // The scale's notes as pitch classes from its root, so that the
    // degree counts from the key's tonic (I) in every key.
    let scale_root = c.scale_root as i32;
    let classes: Vec<i32> = tones(c.scale, scale_root)
        .iter()
        .map(|t| (t - scale_root).rem_euclid(12))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let root = c.chord_root as i32;
    let degree = |n: i32| {
        let class = (n - scale_root).rem_euclid(12);
        classes.iter().position(|&x| x == class)
    };
    let (position, place) = if let Some(d) = degree(root) {
        (d, VAR_ROOT_SCALE)
    } else if let Some(d) = degree(root + 1) {
        (d, VAR_ROOT_FLAT)
    } else if let Some(d) = degree(root - 1) {
        (d, VAR_ROOT_SHARP)
    } else {
        (0, VAR_ROOT_SCALE)
    };
    let position = position.min(6) as u32;
    let kind = if c.chord & (1 << 4) != 0 {
        0
    } else if c.chord & (1 << 3) != 0 {
        7
    } else {
        14
    };
    let notes = (c.chord & 0xFFF).count_ones();
    let size = match notes {
        0..=3 => VAR_TRIAD,
        4 => VAR_6AND7,
        _ => VAR_COMPLEX,
    };
    (VAR_MAJOR & (1 << position)) << kind | place | size
}

/// The variations of `part` that may play over the chord `c`: those
/// written for it, else those written for any chord, else the first.
fn fitting(part: &Part, c: &SubChord) -> Vec<u32> {
    let want = chord_flags(c);
    let usable = |v: &&u32| **v & VAR_DISABLED == 0;
    let all: Vec<(u32, u32)> = part
        .choices
        .iter()
        .enumerate()
        .filter(|(_, v)| usable(v))
        .map(|(i, &v)| (i as u32, v))
        .collect();
    let fit = |mask: u32| -> Vec<u32> {
        all.iter()
            .filter(|(_, v)| v & want & mask == want & mask)
            .filter(|(_, v)| v & 0x001F_FFFF != 0)
            .map(|&(i, _)| i)
            .collect()
    };
    let exact = fit(0x001F_FFFF | 0x00E0_0000 | 0x0700_0000);
    if !exact.is_empty() {
        return exact;
    }
    let any = fit(0);
    if !any.is_empty() {
        return any;
    }
    vec![0]
}

/// DMUS_VARIATIONT_ ways of picking a variation.
const SEQUENTIAL: u8 = 0;
const RANDOM_START: u8 = 2;
const NO_REPEAT: u8 = 3;

/// A random number generator that a state can carry (xorshift32).
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Random {
        Random(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// A number below `n` (at least 1).
    pub fn below(&mut self, n: usize) -> usize {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as usize) % n.max(1)
    }
}

/// Ticks of a measure, a beat and a grid of the time signature `sig`.
pub fn lengths(sig: (u8, u8, u16)) -> (i32, i32, i32) {
    let (beats, beat, grids) = sig;
    let beat_len = (PPQ * 4 / beat.max(1) as i32).max(1);
    (
        beat_len * beats.max(1) as i32,
        beat_len,
        (beat_len / grids.max(1) as i32).max(1),
    )
}

/// The ticks of the grid `grid` from its part's start.
fn grid_time(sig: (u8, u8, u16), grid: i32) -> i32 {
    let (_, beat, step) = lengths(sig);
    let grids = sig.2.max(1) as i32;
    grid.div_euclid(grids) * beat + grid.rem_euclid(grids) * step
}

/// DMUS_COMMANDT_ commands and DMUS_EMBELLISHT_ embellishments.
const COMMAND_FILL: u8 = 1;
const COMMAND_INTRO: u8 = 2;
const COMMAND_BREAK: u8 = 3;
const COMMAND_END: u8 = 4;
const COMMAND_END_AND_INTRO: u8 = 5;
const EMB_FILL: u16 = 1;
const EMB_BREAK: u16 = 2;
const EMB_INTRO: u16 = 4;
const EMB_END: u16 = 8;
pub const EMB_MOTIF: u16 = 16;

/// The embellishment a command asks for, if any.
fn embellishment(command: u8) -> Option<u16> {
    match command {
        COMMAND_FILL => Some(EMB_FILL),
        COMMAND_INTRO => Some(EMB_INTRO),
        COMMAND_BREAK => Some(EMB_BREAK),
        COMMAND_END => Some(EMB_END),
        COMMAND_END_AND_INTRO => Some(EMB_END | EMB_INTRO),
        _ => None,
    }
}

/// What a segment's tracks give the engine: its chords and commands in
/// time order.
#[derive(Default)]
pub struct Score {
    pub chords: Vec<(i32, Vec<SubChord>)>,
    pub commands: Vec<(i32, u8, u8)>,
}

impl Score {
    pub fn of(events: &[Timed]) -> Score {
        let mut s = Score::default();
        for e in events {
            match &e.ev {
                Ev::Chord { subs } => s.chords.push((e.mt, subs.clone())),
                Ev::Command { command, groove } => s.commands.push((e.mt, *command, *groove)),
                _ => {}
            }
        }
        s.chords.sort_by_key(|c| c.0);
        s.commands.sort_by_key(|c| c.0);
        s
    }

    /// The subchord of the level `level` at `mt`.
    fn chord(&self, mt: i32, level: u8) -> SubChord {
        let at = self.chords.partition_point(|c| c.0 <= mt);
        let subs = match at {
            0 => self.chords.first(),
            n => self.chords.get(n - 1),
        };
        let Some((_, subs)) = subs else {
            return c_major();
        };
        let bit = 1u32.checked_shl(level as u32).unwrap_or(0);
        subs.iter()
            .find(|s| s.levels & bit != 0)
            .or_else(|| subs.first())
            .cloned()
            .unwrap_or_else(c_major)
    }

    /// The groove level at `mt`, and the embellishment a command at
    /// exactly `mt` asks for. A command that isn't a groove has groove
    /// level 0 (DMUS_IO_COMMAND) and leaves the level as it was.
    fn command(&self, mt: i32) -> (u8, Option<u16>) {
        let at = self.commands.partition_point(|c| c.0 <= mt);
        let grooves = |c: &(i32, u8, u8)| (c.2 != 0).then_some(c.2);
        let groove = self.commands[..at]
            .iter()
            .rev()
            .find_map(grooves)
            .or_else(|| self.commands.iter().find_map(grooves))
            .unwrap_or(1);
        let emb = self
            .commands
            .iter()
            .filter(|c| c.0 == mt)
            .find_map(|c| embellishment(c.1));
        (groove, emb)
    }

    /// The time of the first command after `mt` that changes what plays
    /// while the groove level is `groove`: one that asks for an
    /// embellishment or sets another groove level. The pattern playing
    /// ends there.
    fn next_change(&self, mt: i32, groove: u8) -> Option<i32> {
        self.commands
            .iter()
            .find(|c| {
                c.0 > mt && (embellishment(c.1).is_some() || (c.2 != 0 && c.2 != groove))
            })
            .map(|c| c.0)
    }
}

/// The pattern to play from `mt`, with `left` ticks left: one whose
/// groove range holds the groove level and that has the embellishment
/// asked for, one that fits in what is left if there is any.
fn choose_pattern<'a>(
    patterns: &'a [Pattern],
    score: &Score,
    mt: i32,
    left: i32,
    rng: &mut Random,
) -> Option<&'a Pattern> {
    let (groove, emb) = score.command(mt);
    let normal = |p: &&Pattern| p.embellishment & EMB_MOTIF == 0;
    let in_groove = |p: &&Pattern| p.groove.0 <= groove && groove <= p.groove.1;
    let mut candidates: Vec<&Pattern> = match emb {
        Some(e) => patterns
            .iter()
            .filter(normal)
            .filter(in_groove)
            .filter(|p| p.embellishment & e != 0)
            .collect(),
        None => Vec::new(),
    };
    if candidates.is_empty() {
        candidates = patterns
            .iter()
            .filter(normal)
            .filter(in_groove)
            .filter(|p| p.embellishment == 0)
            .collect();
    }
    if candidates.is_empty() {
        // The nearest groove range of the patterns without embellishment.
        let distance = |p: &Pattern| {
            if groove < p.groove.0 {
                p.groove.0 - groove
            } else {
                groove.saturating_sub(p.groove.1)
            }
        };
        let plain = patterns
            .iter()
            .filter(normal)
            .filter(|p| p.embellishment == 0);
        let best = plain.clone().map(distance).min()?;
        candidates = plain.filter(|p| distance(p) == best).collect();
    }
    let fits: Vec<&Pattern> = candidates
        .iter()
        .copied()
        .filter(|p| p.measures as i32 * lengths(p.sig).0 <= left)
        .collect();
    let from = if fits.is_empty() { candidates } else { fits };
    Some(from[rng.below(from.len())])
}

/// The variation of the part reference `r` of `part` over the chord `c`,
/// by its way of picking, after `last`.
fn choose_variation(
    part: &Part,
    r: &PartRef,
    c: &SubChord,
    last: Option<u32>,
    rng: &mut Random,
) -> u32 {
    let fit = fitting(part, c);
    let next_after = |l: u32| fit.iter().copied().find(|&v| v > l).unwrap_or(fit[0]);
    match (r.random, last) {
        (SEQUENTIAL, None) => fit[0],
        (SEQUENTIAL | RANDOM_START, Some(l)) => next_after(l),
        (NO_REPEAT, Some(l)) if fit.len() > 1 => {
            let others: Vec<u32> = fit.iter().copied().filter(|&v| v != l).collect();
            others[rng.below(others.len())]
        }
        _ => fit[rng.below(fit.len())],
    }
}

/// The notes and curves the style's patterns play from `start` to `end`
/// over the score, picked by `rng`.
pub fn compose(
    parts: &[Part],
    patterns: &[Pattern],
    score: &Score,
    start: i32,
    end: i32,
    rng: &mut Random,
) -> Vec<Timed> {
    let mut out = Vec::new();
    // The variation each reference (pattern, its index) played last.
    let mut last: Vec<((usize, usize), u32)> = Vec::new();
    let mut mt = start;
    while mt < end {
        // A command that changes what plays ends the pattern there.
        let (groove, _) = score.command(mt);
        let stop = score
            .next_change(mt, groove)
            .map_or(end, |next| next.min(end));
        let Some(p) = choose_pattern(patterns, score, mt, stop - mt, rng) else {
            break;
        };
        let pattern_index = patterns
            .iter()
            .position(|q| std::ptr::eq(q, p))
            .unwrap_or(0);
        let length = (p.measures as i32 * lengths(p.sig).0).clamp(1, stop - mt);
        // The lock ID's high bit marks the part whose variation the
        // others of its lock take (DMUS_IO_PARTREF), so it picks first.
        let mut order: Vec<usize> = (0..p.parts.len()).collect();
        order.sort_by_key(|&i| p.parts[i].lock & 0x80 == 0);
        let mut locked: Vec<(u8, u32)> = Vec::new();
        for ri in order {
            let r = &p.parts[ri];
            let Some(part) = parts.iter().find(|q| q.id == r.part) else {
                continue;
            };
            let chord = score.chord(mt, r.level);
            let key = (pattern_index, ri);
            let previous = last.iter().find(|l| l.0 == key).map(|l| l.1);
            let lock_id = r.lock & 0x7F;
            let lock = locked.iter().find(|l| lock_id != 0 && l.0 == lock_id);
            let variation = match lock {
                Some(&(_, v)) => v,
                None => choose_variation(part, r, &chord, previous, rng),
            };
            if lock_id != 0 && lock.is_none() {
                locked.push((lock_id, variation));
            }
            match last.iter_mut().find(|l| l.0 == key) {
                Some(l) => l.1 = variation,
                None => last.push((key, variation)),
            }
            play_part(part, r, variation, score, mt, length, end, &mut out);
        }
        mt += length;
    }
    out
}

/// The notes of the motif `motif` from `start` to `end`, over the chords
/// of `score`, as a pattern of the groove level.
pub fn compose_motif(
    parts: &[Part],
    motif: &Pattern,
    score: &Score,
    start: i32,
    end: i32,
    rng: &mut Random,
) -> Vec<Timed> {
    let pattern = Pattern {
        embellishment: 0,
        groove: (0, u8::MAX),
        ..motif.clone()
    };
    compose(parts, &[pattern], score, start, end, rng)
}

/// The notes and curves of the variation `variation` of `part`, played
/// for `r` from `mt` for `length` ticks, before `end`. A part shorter
/// than its pattern plays again from its start.
#[allow(clippy::too_many_arguments)]
fn play_part(
    part: &Part,
    r: &PartRef,
    variation: u32,
    score: &Score,
    mt: i32,
    length: i32,
    end: i32,
    out: &mut Vec<Timed>,
) {
    let bit = 1u32.checked_shl(variation).unwrap_or(0);
    let part_len = (part.measures as i32 * lengths(part.sig).0).max(1);
    let mut from = 0;
    while from < length {
        for n in part.notes.iter().filter(|n| n.variations & bit != 0) {
            let grid = grid_time(part.sig, n.grid);
            if grid < 0 || grid >= part_len || from + grid >= length {
                continue;
            }
            let at = mt + from + grid;
            let time = at + n.offset as i32;
            if at >= end || n.velocity == 0 {
                continue;
            }
            let chord = score.chord(at, r.level);
            if let Some(note) = midi_note(n.value, mode_of(n, part), &chord) {
                out.push(Timed {
                    mt: time.max(0),
                    ev: Ev::Note {
                        pchannel: r.pchannel,
                        note,
                        velocity: n.velocity.min(127),
                        duration: n.duration.max(1),
                    },
                });
            }
        }
        for c in part.curves.iter().filter(|c| c.variations & bit != 0) {
            let grid = grid_time(part.sig, c.grid);
            if grid < 0 || grid >= part_len || from + grid >= length {
                continue;
            }
            let at = mt + from + grid;
            if at < end {
                curve(c, r.pchannel, at + c.offset as i32, out);
            }
        }
        from += part_len;
    }
}

/// DMUS_CURVET_ types, the instant shape and DMUS_CURVE_RESET.
const CURVE_PB: u8 = 3;
const CURVE_CC: u8 = 4;
const CURVE_MAT: u8 = 5;
const CURVE_PAT: u8 = 6;
const SHAPE_INSTANT: u8 = 1;
const CURVE_RESET: u8 = 1;

/// A curve's messages from `mt`: its value from start to end in steps
/// of a sixteenth of a beat, as a sequence track's curves play.
fn curve(c: &Curve, pchannel: u32, mt: i32, out: &mut Vec<Timed>) {
    let message = |v: i32| -> Option<Vec<u8>> {
        Some(match c.kind {
            CURVE_PB => {
                let v = v.clamp(0, 0x3FFF);
                vec![0xE0, (v & 0x7F) as u8, (v >> 7) as u8]
            }
            CURVE_CC => vec![0xB0, c.cc & 0x7F, v.clamp(0, 127) as u8],
            CURVE_MAT => vec![0xD0, v.clamp(0, 127) as u8],
            CURVE_PAT => vec![0xA0, c.cc & 0x7F, v.clamp(0, 127) as u8],
            _ => return None,
        })
    };
    let mut push = |at: i32, v: i32| {
        if let Some(bytes) = message(v) {
            out.push(Timed {
                mt: at.max(0),
                ev: Ev::Midi { pchannel, bytes },
            });
        }
    };
    let (from, to) = (c.from as i32, c.to as i32);
    let duration = c.duration.max(0);
    let steps = if c.shape == SHAPE_INSTANT {
        0
    } else {
        (duration / (PPQ / 16)).clamp(0, 64)
    };
    if steps == 0 {
        push(mt, to);
    } else {
        for s in 0..=steps {
            push(mt + duration * s / steps, from + (to - from) * s / steps);
        }
    }
    if c.flags & CURVE_RESET != 0 {
        push(mt + duration + c.reset_duration.max(0), c.reset as i32);
    }
}

crate::state_fields!(Note {
    grid,
    variations,
    duration,
    offset,
    value,
    velocity,
    play_mode
});
crate::state_fields!(Curve {
    grid,
    variations,
    duration,
    reset_duration,
    offset,
    from,
    to,
    reset,
    kind,
    shape,
    cc,
    flags
});
crate::state_fields!(Part {
    id,
    sig,
    choices,
    measures,
    play_mode,
    notes,
    curves
});
crate::state_fields!(PartRef {
    part,
    pchannel,
    lock,
    level,
    random
});
crate::state_fields!(Pattern {
    name,
    sig,
    groove,
    embellishment,
    measures,
    parts
});
crate::state_fields!(SubChord {
    chord,
    scale,
    levels,
    chord_root,
    scale_root
});

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn list(id: &[u8; 4], form: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
        let mut data = form.to_vec();
        for c in children {
            data.extend_from_slice(c);
        }
        chunk(id, &data)
    }

    /// Items as DirectMusic writes them: their size, then each.
    fn sized(size: usize, items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = (size as u32).to_le_bytes().to_vec();
        for i in items {
            let mut i = i.clone();
            i.resize(size, 0);
            out.extend(i);
        }
        out
    }

    fn sub(chord: u32, root: u8) -> SubChord {
        SubChord {
            chord,
            scale: super::super::content::MAJOR,
            levels: 1,
            chord_root: root,
            scale_root: 0,
        }
    }

    #[test]
    fn music_values_become_notes_of_the_chord_and_scale() {
        let c = sub(0x91, 0);
        // Chord and scale intervals from the chord's root: the chord's
        // notes, steps of the scale above them, and accidentals.
        assert_eq!(midi_note(0x6000, 14, &c), Some(72));
        assert_eq!(midi_note(0x6010, 14, &c), Some(74));
        assert_eq!(midi_note(0x5200, 14, &c), Some(67));
        assert_eq!(midi_note(0x520F, 14, &c), Some(66));
        assert_eq!(midi_note(0x5300, 14, &c), Some(72));
        // Fixed notes are their MIDI notes, from the root their mode
        // names.
        assert_eq!(midi_note(60, 0, &c), Some(60));
        assert_eq!(midi_note(60, 2, &sub(0x91, 2)), Some(62));
        // D minor in C major: chord intervals, and the scale above D.
        let d = sub(0x89, 2);
        assert_eq!(midi_note(0x5100, 10, &d), Some(65));
        assert_eq!(midi_note(0x5010, 6, &d), Some(64));
        // Scale intervals alone count two scale notes a chord position.
        assert_eq!(midi_note(0x4100, 5, &d), Some(52));
        assert_eq!(midi_note(0xB000, 14, &c), None);
    }

    #[test]
    fn variations_fit_the_chord_they_are_written_for() {
        let mut part = Part {
            choices: vec![0x2000_0000; 32],
            ..Part::default()
        };
        // Variation 1 plays over major chords on I, triads; variation 2
        // over minor chords on II; variation 3 over any chord.
        part.choices[1] = 1 | VAR_ROOT_SCALE | VAR_TRIAD;
        part.choices[2] = (2 << 7) | VAR_ROOT_SCALE | VAR_TRIAD;
        part.choices[3] = 0x3FFF_FFFF;
        assert_eq!(fitting(&part, &sub(0x91, 0)), [1, 3]);
        assert_eq!(fitting(&part, &sub(0x89, 2)), [2, 3]);
        // A chord no variation is written for takes any of those written
        // for some chord.
        part.choices[3] = 0x2000_0000;
        assert_eq!(fitting(&part, &sub(0x91, 7)), [1, 2]);
    }

    #[test]
    fn a_chords_degree_counts_from_the_keys_tonic() {
        // D major in D major is the I chord, and E minor its II.
        let d = SubChord {
            scale_root: 2,
            ..sub(0x91, 2)
        };
        assert_eq!(chord_flags(&d), 1 | VAR_ROOT_SCALE | VAR_TRIAD);
        let e = SubChord {
            scale_root: 2,
            ..sub(0x89, 4)
        };
        assert_eq!(chord_flags(&e), (2 << 7) | VAR_ROOT_SCALE | VAR_TRIAD);
    }

    #[test]
    fn commands_that_are_not_grooves_keep_the_groove_level() {
        let measure = 4 * PPQ;
        let score = Score {
            chords: Vec::new(),
            commands: vec![
                (0, 0, 2),
                (measure, COMMAND_FILL, 0),
                (2 * measure, 0, 2),
                (3 * measure, 0, 3),
            ],
        };
        assert_eq!(score.command(measure), (2, Some(EMB_FILL)));
        assert_eq!(score.command(2 * measure), (2, None));
        // The fill and the new groove level end the pattern playing; the
        // same groove level again doesn't.
        assert_eq!(score.next_change(0, 2), Some(measure));
        assert_eq!(score.next_change(measure, 2), Some(3 * measure));
    }

    /// A style of two patterns at groove levels 1 and 2, each playing one
    /// part on channel 5: C (chord position 0) in the first, the chord's
    /// third in the second, in variation 0 and E's octave in variation 1.
    fn style_file() -> Vec<u8> {
        let part = |guid: u8, value: u16| {
            let mut h = vec![4, 4, 4, 0];
            for v in 0..32u32 {
                h.extend(if v < 2 { 0x3FFF_FFFFu32 } else { 0x2000_0000 }.to_le_bytes());
            }
            h.extend([guid; 16]);
            h.extend(1u16.to_le_bytes());
            h.extend([14, 0, 0, 0]);
            let note = |grid: i32, var: u32, value: u16| {
                let mut n = grid.to_le_bytes().to_vec();
                n.extend(var.to_le_bytes());
                n.extend(100i32.to_le_bytes());
                n.extend(0i16.to_le_bytes());
                n.extend(value.to_le_bytes());
                n.extend([90, 0, 0, 0, 0, 16]);
                n
            };
            let notes = sized(
                22,
                &[
                    note(0, 1, value),
                    note(4, 2, value + 0x1000),
                    note(8, 3, value),
                ],
            );
            list(
                b"LIST",
                b"part",
                &[chunk(b"prth", &h), chunk(b"note", &notes)],
            )
        };
        let pattern = |name: &str, groove: u8, guid: u8| {
            let mut h = vec![4, 4, 4, 0, groove, groove, 0, 0];
            h.extend(1u16.to_le_bytes());
            let mut r = vec![guid; 16];
            r.extend(5u16.to_le_bytes());
            r.extend([0, 0, 100, 0]);
            let unam: Vec<u8> = name.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            list(
                b"LIST",
                b"pttn",
                &[
                    chunk(b"ptnh", &h),
                    list(b"LIST", b"UNFO", &[chunk(b"UNAM", &unam)]),
                    list(b"LIST", b"pref", &[chunk(b"prfc", &r)]),
                ],
            )
        };
        let mut styh = vec![4, 4, 4, 0, 0, 0, 0, 0];
        styh.extend(100.0f64.to_le_bytes());
        list(
            b"RIFF",
            b"DMST",
            &[
                chunk(b"styh", &styh),
                part(1, 0x5000),
                part(2, 0x5100),
                pattern("One", 1, 1),
                pattern("Two", 2, 2),
            ],
        )
    }

    #[test]
    fn a_style_file_gives_its_parts_and_patterns() {
        let data = style_file();
        let riff = super::super::riff::parse(&data).unwrap();
        let (parts, patterns) = style_parts(&riff);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].id, [1; 16]);
        assert_eq!(parts[0].sig, (4, 4, 4));
        assert_eq!(parts[0].play_mode, 14);
        assert_eq!(parts[1].notes.len(), 3);
        assert_eq!(
            parts[1].notes[1],
            Note {
                grid: 4,
                variations: 2,
                duration: 100,
                offset: 0,
                value: 0x6100,
                velocity: 90,
                play_mode: 16,
            }
        );
        assert_eq!(patterns.len(), 2);
        assert_eq!(patterns[1].name, "Two");
        assert_eq!(patterns[1].groove, (2, 2));
        assert_eq!(
            patterns[1].parts,
            [PartRef {
                part: [2; 16],
                pchannel: 5,
                lock: 0,
                level: 0,
                random: 0,
            }]
        );
    }

    #[test]
    fn the_groove_level_picks_the_pattern_and_the_chord_its_notes() {
        let data = style_file();
        let riff = super::super::riff::parse(&data).unwrap();
        let (parts, patterns) = style_parts(&riff);
        let mut score = Score::of(&[
            Timed {
                mt: 0,
                ev: Ev::Command {
                    command: 0,
                    groove: 2,
                },
            },
            Timed {
                mt: 0,
                ev: Ev::Chord {
                    subs: vec![sub(0x89, 2)],
                },
            },
        ]);
        let measure = 4 * PPQ;
        let mut rng = Random::new(1);
        let notes = |out: Vec<Timed>| -> Vec<(i32, u8)> {
            out.iter()
                .filter_map(|t| match t.ev {
                    Ev::Note {
                        pchannel: 5, note, ..
                    } => Some((t.mt, note)),
                    _ => None,
                })
                .collect()
        };
        // Two measures of pattern Two, a variation each: D minor's third
        // (F) at the first grid and the third beat, or an octave up at the
        // second beat and the third.
        let got = notes(compose(&parts, &patterns, &score, 0, 2 * measure, &mut rng));
        assert_eq!(got.len(), 4);
        for (i, half) in got.chunks(2).enumerate() {
            let start = i as i32 * measure;
            let first = [(start, 65), (start + 2 * PPQ, 65)];
            let second = [(start + PPQ, 77), (start + 2 * PPQ, 65)];
            assert!(half == first || half == second, "{half:?}");
        }
        // Groove level 1 plays pattern One over C major's root.
        score.commands[0].2 = 1;
        score.chords.clear();
        let got = notes(compose(&parts, &patterns, &score, 0, measure, &mut rng));
        assert!(got.iter().all(|&(_, n)| n == 60), "{got:?}");
    }

    #[test]
    fn motifs_play_only_as_motifs() {
        let data = style_file();
        let riff = super::super::riff::parse(&data).unwrap();
        let (parts, mut patterns) = style_parts(&riff);
        patterns[1].embellishment = EMB_MOTIF;
        let score = Score {
            chords: vec![(0, vec![sub(0x89, 2)])],
            commands: vec![(0, 0, 2)],
        };
        let measure = 4 * PPQ;
        let mut rng = Random::new(1);
        let notes = |out: Vec<Timed>| -> Vec<u8> {
            out.iter()
                .filter_map(|t| match t.ev {
                    Ev::Note { note, .. } => Some(note),
                    _ => None,
                })
                .collect()
        };
        // Groove level 2 finds no pattern but the motif, so pattern One
        // plays: D minor's root.
        let got = notes(compose(&parts, &patterns, &score, 0, measure, &mut rng));
        assert!(!got.is_empty() && got.iter().all(|&n| n == 62), "{got:?}");
        // The motif plays its own part over the chord.
        let got = notes(compose_motif(
            &parts,
            &patterns[1],
            &score,
            0,
            measure,
            &mut rng,
        ));
        assert!(!got.is_empty(), "{got:?}");
        assert!(got.iter().all(|&n| n == 65 || n == 77), "{got:?}");
    }
}
