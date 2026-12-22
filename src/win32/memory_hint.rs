//! The hint that a machine with more memory may help: what the frontends
//! show while a program's message box says it hasn't enough, or as it
//! ends after the machine's memory ran out under it.
//!
//! A program words this for a real PC ("close other programs", "change
//! your virtual memory settings"), and the player of an emulated one has
//! a simpler answer, the `memsize` setting. The hint only adds to what
//! the program shows. It changes nothing the program sees.

use crate::cpu::{Cpu, CpuModel};

/// The sizes the hint names, in MB. The first is what most Windows 98
/// games asked for: with 32 MB, Midtown Madness starts but already pages
/// at its menu.
const SIZES: [usize; 4] = [64, 128, 256, 512];

/// More memory for the machine, as a hint has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint {
    /// The machine's memory, in MB.
    pub has: usize,
    /// The next size up, or None where the processor takes no more and a
    /// later one would.
    pub next: Option<usize>,
}

impl Hint {
    /// The hint for a machine of `has` MB with a `cpu`: None when no
    /// machine has more.
    fn new(has: usize, cpu: CpuModel) -> Option<Hint> {
        let next = SIZES.into_iter().find(|&mb| mb > has)?;
        Some(Hint {
            has,
            next: (next <= cpu.max_memsize()).then_some(next),
        })
    }

    /// What is wrong, in a line.
    pub fn problem(&self) -> String {
        format!("This PC has {} MB of memory", self.has)
    }

    /// What to change, in a line.
    pub fn answer(&self) -> String {
        match self.next {
            Some(mb) => format!("If the game needs more, set Memory to {mb} MB or higher"),
            None => "If the game needs more, pick a later CPU, then more Memory".to_string(),
        }
    }
}

/// The hint for this machine.
fn hint(cpu: &Cpu) -> Option<Hint> {
    Hint::new(cpu.bus.ram().len() >> 20, cpu.model)
}

/// The hint to show now: a message box about too little memory
/// (`about_memory`) is on the screen.
pub fn shown(cpu: &Cpu) -> Option<Hint> {
    super::user32::dialog::memory_box_open(&cpu.bus.win32.user)
        .then(|| hint(cpu))
        .flatten()
}

/// The running program asked for memory that the machine's RAM and page
/// file together haven't room for. Some programs try how much they can
/// get and go on with less, so this alone shows nothing.
pub(super) fn ran_out(cpu: &mut Cpu) {
    let id = super::process(cpu).id;
    cpu.bus.win32.short_of_memory = Some(id);
}

/// Whether a message box of the running program is about too little
/// memory: its text says so, or it is an error (`error`) after the
/// machine's memory ran out.
pub(super) fn about_memory(cpu: &mut Cpu, text: &[u8], error: bool) -> bool {
    let id = super::process(cpu).id;
    says_short(text) || error && cpu.bus.win32.short_of_memory == Some(id)
}

/// The process `id` ends with the exit code `code`: a failure after the
/// machine's memory ran out gets the hint as a notice.
pub(super) fn ended(cpu: &mut Cpu, id: u32, code: u32) {
    if cpu.bus.win32.short_of_memory != Some(id) {
        return;
    }
    cpu.bus.win32.short_of_memory = None;
    if code != 0
        && let Some(hint) = hint(cpu)
    {
        cpu.bus.notices.push((hint.problem(), hint.answer()));
    }
}

/// Memory that isn't the machine's RAM, which the text may be about.
const OTHER_MEMORY: [&str; 8] = [
    "video memory",
    "texture memory",
    "graphics memory",
    "display memory",
    "conventional memory",
    "expanded memory",
    "memory card",
    "video ram",
];

/// What a text says of memory when there is too little of it.
/// "insufficent" is Midtown Madness's spelling.
const SHORT: [&str; 17] = [
    "insufficient",
    "insufficent",
    "not enough",
    "n't enough",
    "not have enough",
    "n't have enough",
    "out of",
    "low on",
    "low memory",
    "more memory",
    "more ram",
    "require",
    "at least",
    "need",
    "allocat",
    "too little",
    "ran out",
];

/// Whether `text` says, in English, that there is too little memory.
fn says_short(text: &[u8]) -> bool {
    let mut text = String::from_utf8_lossy(text).to_lowercase();
    for other in OTHER_MEMORY {
        text = text.replace(other, " ");
    }
    // Sentence by sentence: "Out of disk space. Memory check passed."
    text.split(['.', '!', '\n']).any(|sentence| {
        let memory = sentence
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| word == "memory" || word == "ram");
        memory && SHORT.iter().any(|short| sentence.contains(short))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts that programs show for too little memory get the hint,
    /// and those about other memory or another problem don't.
    #[test]
    fn tells_too_little_memory_from_other_problems() {
        for text in [
            "Your computer currently has insufficent virtual memory to run this game.",
            "Out of memory",
            "Not enough memory to load the level!",
            "This game requires at least 32 MB of RAM.",
            "Memory allocation of 1309694 bytes failed!!",
            "You don't have enough\tmemory. Close some programs.",
        ] {
            assert!(says_short(text.as_bytes()), "{text}");
        }
        for text in [
            "",
            "You are out or nearly out of disk space right now.",
            "More video memory required for this screen resolution.",
            "It doesn't have enough video memory and needs at least two MBs of video memory.",
            "Not enough conventional memory.",
            "The instruction referenced memory at 0x00000000.",
            "This program requires DirectX 6.",
            "Out of disk space. Memory is fine.",
        ] {
            assert!(!says_short(text.as_bytes()), "{text}");
        }
    }

    /// The hint names a size the processor takes, a later processor where
    /// it takes no more, and nothing at the most there is.
    #[test]
    fn names_a_size_the_machine_can_have() {
        let next = |mb, cpu| Hint::new(mb, cpu).map(|h| h.next);
        assert_eq!(next(16, CpuModel::Pentium), Some(Some(64)));
        assert_eq!(next(32, CpuModel::Pentium), Some(Some(64)));
        assert_eq!(next(64, CpuModel::PentiumII), Some(Some(128)));
        assert_eq!(next(64, CpuModel::I386), Some(None));
        assert_eq!(next(512, CpuModel::PentiumIII), None);
    }
}
