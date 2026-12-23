//! The hint that a machine with more memory may help: what the frontends
//! show while a program's message box says it hasn't enough, or shows an
//! error just after the machine's memory ran out under it, for a while
//! when it keeps reading pages back from the page file, and as a program
//! ends with a failure code just after the memory ran out.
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
    /// Whether the program runs, but uses more memory than the machine
    /// has, so that it reads pages back from the page file.
    pub paging: bool,
}

/// How long `Paging` counts the pages read back for, in nanoseconds of
/// the machine's time, and how many of them in that time show that a
/// program uses more memory than there is: 4 MB in 5 seconds. A program
/// that only starts, or comes back from another one, reads fewer.
const WINDOW: u64 = 5_000_000_000;
const MANY: u64 = 1024;

/// The pages read back from the page file since a moment, and whether
/// the session had its hint for them. It isn't in save states, and a
/// load keeps only that the hint was given (`over_reset`). The next
/// session starts with a new one (`create_process_from`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Paging {
    /// The start of the window, and `PagingCounts::ins` then.
    since: u64,
    ins: u64,
    /// Whether the hint for them was given.
    told: bool,
}

impl Paging {
    /// What stays of it over `Win32::reset`, which a state's load goes
    /// through and which zeroes `PagingCounts`: whether the hint was
    /// given. The count starts again.
    pub(super) fn over_reset(self) -> Paging {
        Paging {
            told: self.told,
            ..Paging::default()
        }
    }

    /// Whether to give the hint at `now`, with `ins` pages read back as
    /// `PagingCounts::ins` counts them: once a session.
    fn heavy(&mut self, now: u64, ins: u64) -> bool {
        if self.told {
            return false;
        }
        // A new window, also should the clock have gone back.
        if self.since == 0 || now < self.since || now - self.since >= WINDOW {
            (self.since, self.ins) = (now, ins);
        }
        self.told = ins - self.ins >= MANY;
        self.told
    }
}

impl Hint {
    /// The hint for a machine of `has` MB with a `cpu`: None when no
    /// machine has more.
    fn new(has: usize, cpu: CpuModel) -> Option<Hint> {
        let next = SIZES.into_iter().find(|&mb| mb > has)?;
        Some(Hint {
            has,
            next: (next <= cpu.max_memsize()).then_some(next),
            paging: false,
        })
    }

    /// What is wrong, in a line.
    pub fn problem(&self) -> String {
        let has = format!("This PC has {} MB of memory", self.has);
        if self.paging {
            has + ", and the game uses more than that"
        } else {
            has
        }
    }

    /// What to change, in a line.
    pub fn answer(&self) -> String {
        match (self.paging, self.next) {
            (true, Some(mb)) => format!("Set Memory to {mb} MB or higher"),
            (true, None) => "Pick a later CPU, then more Memory".to_string(),
            (false, Some(mb)) => format!("If the game needs more, set Memory to {mb} MB or higher"),
            (false, None) => {
                "If the game needs more, pick a later CPU, then more Memory".to_string()
            }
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

/// The hint to show for a while from now on, as the programs read many
/// pages back from the page file (`Paging`): given once a session.
/// Frontends ask once a frame while they can show it.
pub fn take_paging(cpu: &mut Cpu) -> Option<Hint> {
    cpu.bus.win32.pool.as_ref()?;
    let (now, ins) = (cpu.bus.clock.now_ns(), cpu.bus.win32.paging.ins);
    let paging = cpu.bus.win32.paging_hint.heavy(now, ins);
    hint(cpu)
        .filter(|_| paging)
        .map(|hint| Hint { paging, ..hint })
}

/// Whether `hint`, which `take_paging` gave, still holds: the programs
/// haven't ended, and the machine has the memory it names. Another game
/// can start with more while the hint shows.
pub fn paging_holds(cpu: &Cpu, hint: &Hint) -> bool {
    cpu.bus.win32.pool.is_some() && cpu.bus.ram().len() >> 20 == hint.has
}

/// How long after the machine's memory ran out under a program an error
/// box or a failed end of it counts as due to that, in emulated
/// nanoseconds. Some programs try as they start how much they can get
/// and go on with less, and what goes wrong with those later has another
/// cause.
const SOON: u64 = 10_000_000_000;

/// Whether the RAM and the page file had no room, up to `SOON` ago, for
/// what the process at `index` asked for (`Memory::ran_short`). False
/// when there is no such process.
fn just_ran_short(cpu: &Cpu, index: usize) -> bool {
    let process = cpu.bus.win32.processes.get(index);
    process
        .and_then(|p| p.memory.short_at())
        .is_some_and(|at| cpu.bus.clock.now_ns().saturating_sub(at) < SOON)
}

/// Whether a message box of the running program is about too little
/// memory: its text says so, or it is an error (`error`) just after the
/// machine's memory ran out.
pub(super) fn about_memory(cpu: &Cpu, text: &[u8], error: bool) -> bool {
    says_short(text) || error && just_ran_short(cpu, cpu.bus.win32.running)
}

/// The process at `index`, if there is one, ends with the exit code
/// `code`: a failure just after the machine's memory ran out gets the
/// hint as a notice.
pub(super) fn ended(cpu: &mut Cpu, index: usize, code: u32) {
    if code != 0
        && just_ran_short(cpu, index)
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
    let text = String::from_utf8_lossy(text)
        .to_lowercase()
        .replace("\r\n", "\n");
    // Sentence by sentence: "Out of disk space. Memory check passed." A
    // blank line ends one too, and a single line break doesn't, since
    // many programs break their lines themselves.
    text.split("\n\n")
        .flat_map(|part| part.split(['.', '!']))
        .any(|sentence| {
            let words: Vec<&str> = sentence.split_whitespace().collect();
            let mut sentence = words.join(" ");
            for other in OTHER_MEMORY {
                sentence = sentence.replace(other, " ");
            }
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
            "This game requires at least 32 megabytes\r\nof RAM to run.",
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
            "Out of disk space\r\n\r\nMemory is fine",
            "It doesn't have enough video\nmemory.",
        ] {
            assert!(!says_short(text.as_bytes()), "{text}");
        }
    }

    /// The hint for a program that pages is given once, after many pages
    /// were read back in a short time, and not for as many over a long
    /// one.
    #[test]
    fn many_pages_read_back_give_the_hint_once() {
        const SECOND: u64 = 1_000_000_000;
        let mut paging = Paging::default();
        for second in 1..100 {
            assert!(
                !paging.heavy(second * SECOND, 7000 + second * 100),
                "{second}"
            );
        }
        assert!(paging.heavy(100 * SECOND, 20_000));
        assert!(!paging.heavy(101 * SECOND, 40_000));
        assert!(!paging.heavy(200 * SECOND, 900_000));
    }

    /// A state's load, which goes through `Win32::reset` to a machine of
    /// another time, starts the count again and doesn't bring back a hint
    /// that the session has had.
    #[test]
    fn a_loaded_state_doesnt_bring_the_hint_back() {
        const SECOND: u64 = 1_000_000_000;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let heavy = |cpu: &mut Cpu, second: u64, ins: u64| {
            cpu.bus.win32.paging_hint.heavy(second * SECOND, ins)
        };
        assert!(!heavy(&mut cpu, 100, 5000));
        cpu.bus.win32.reset();
        assert!(!heavy(&mut cpu, 101, 0));
        assert!(heavy(&mut cpu, 102, MANY));
        cpu.bus.win32.reset();
        assert!(!heavy(&mut cpu, 50, 0));
        assert!(!heavy(&mut cpu, 51, MANY));
    }

    /// The hint for paging holds until the last program ends or the
    /// machine gets another size of memory.
    #[test]
    fn the_paging_hint_ends_with_the_programs_and_the_memory_it_names() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let has = cpu.bus.ram().len() >> 20;
        let hint = Hint::new(has, CpuModel::Pentium).expect("a hint");
        assert!(!paging_holds(&cpu, &hint), "no program runs");
        cpu.bus.win32.pool = super::super::memory::Pool::take(&mut cpu.bus, 0x40_0000);
        assert!(paging_holds(&cpu, &hint));
        let other = Hint {
            has: has * 2,
            ..hint
        };
        assert!(!paging_holds(&cpu, &other));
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

    /// An error box and a failed end are put down to the memory only just
    /// after it ran out. An end with no process there, as when the last
    /// one went with the program it served, says nothing.
    #[test]
    fn errors_count_only_just_after_the_memory_ran_out() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        ended(&mut cpu, 0, 1);
        cpu.bus.win32.processes.push(Default::default());
        ended(&mut cpu, 0, 1);
        assert!(!about_memory(&cpu, b"Error 12", true));
        assert!(cpu.bus.notices.is_empty());

        crate::win32::with_process(&mut cpu, |p, bus| p.memory.ran_short(bus));
        assert!(about_memory(&cpu, b"Error 12", true));
        assert!(!about_memory(&cpu, b"Error 12", false));
        ended(&mut cpu, 0, 0);
        assert!(cpu.bus.notices.is_empty());
        ended(&mut cpu, 0, 1);
        assert_eq!(cpu.bus.notices.len(), 1);

        let cycles_per_ms = cpu.bus.clock.cycles_per_ms() as u64;
        cpu.bus.clock.icount += SOON / 1_000_000 * cycles_per_ms;
        assert!(!about_memory(&cpu, b"Error 12", true));
        ended(&mut cpu, 0, 1);
        assert_eq!(cpu.bus.notices.len(), 1);
    }
}
