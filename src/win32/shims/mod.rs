//! Compatibility shims: API behaviours of an older Windows that some
//! programs need and Windows 98 no longer has. The built-in Windows behaves
//! as Windows 98 does for every program but those a game fix names
//! (`game_fixes::Kind::Shims`) and, with the `windows_shims` setting,
//! every program a run starts: each of them gets a set of [`Shim`]s when it
//! starts, which lives on its process, or for a Win16 program on its task
//! (`win16::Task16::shims`), so other programs keep Windows 98's behaviour.
//! The 16-bit programs share one process, whose shims are the setting's: of
//! a game fix's shims, only those checked on the task change what a Win16
//! program finds: [`Shim::Win31Version`], [`Shim::Win31Ticks`],
//! [`Shim::Win31FileDialog`], [`Shim::Win31DibCosts`],
//! [`Shim::Win31ResourceCosts`], [`Shim::Win31PaletteAtDestroy`],
//! [`Shim::FastWindowTimers`], which is checked on a Win32 process too,
//! and [`Shim::Win31Vmm`], which a task starting with it gives the whole
//! Win16 process until it ends, as it is the machine's on Windows 3.1.
//!
//! A shim is checked at the functions whose behaviour it changes, where
//! a comment points back here. The sets of the systems the shims come
//! from are in their own files, which say what the system did:
//! [`win31::WIN31`] for programs made for Windows 3.1, and
//! [`win32s::WIN32S`] for programs made for Win32s on Windows 3.1, which
//! has Windows 3.1's too. A shim that keeps state keeps it on the
//! process, in its system's folder (`win31/gdi_heap.rs`).
//!
//! To add a shim: a variant of [`Shim`] with the next bit, its check in
//! the function it changes, a test that runs a program with and without
//! it (`tests/win32/win32_shims_tests.rs`), the system's set, and its row
//! in `docs/compatibility-shims.md`, which agents read before they write a
//! fix (`tests::the_catalogue_lists_every_shim` checks it).

pub mod win31;
pub mod win32s;

/// The W32 section's version that added each process's shims.
pub const SHIMS_SAVED: u16 = 93;

/// An API behaviour that differs from Windows 98's for some programs.
/// The value is the shim's bit in a [`Shims`] set and in save states:
/// don't renumber them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Shim {
    /// GlobalFlags gives every block a lock count of 0, as Win32s's did
    /// ([`win32s`]); GlobalLock and GlobalUnlock still count.
    GlobalFlagsWithoutLockCount = 0,
    /// TOOLHELP's SystemHeapInfo gives a Win32 process a GDI heap of its
    /// own, where each bitmap's object leads to its device BITMAP, which
    /// BitBlt then draws from ([`win31`]). Without the shim, a program finds
    /// 16-bit programs' bitmaps in GDI's data segment in the same way.
    Win31GdiHeap = 1,
    /// UTLinearToSelectorOffset gives an address in a region of the
    /// program's memory a selector of the region's own tiled ones, as
    /// Win32s's did ([`win32s`]), not that of a 32 KB block.
    UtRegionSelectors = 2,
    /// A Win16 task finds Windows 3.10, as on Windows 3.1 ([`win31`]),
    /// not 3.95 (4.0 from INT 2Fh AX=1600h): from KERNEL's GetVersion and
    /// INT 2Fh AX=1600h. Only a Win16 program's own task has it: the
    /// 16-bit calls of a Win32 program don't.
    Win31Version = 3,
    /// Windows 3.1's VMM, for programs that run their own code at level
    /// 0 ([`win31`]): the LDT's alias, VMM's pages and page directory
    /// at 80000000h, and one set of debug registers for every task. A
    /// Win16 task that starts with it gives them to the Win16 process,
    /// all its tasks, until the process ends (`win16::task::win31_vmm`).
    Win31Vmm = 4,
    /// GetTickCount, GetCurrentTime and GetSystemMSecCount give a Win16
    /// task Windows 3.1's time, which moves on once a tick of the PC's
    /// timer, every 54.925 ms, not every millisecond, and so do its
    /// messages' times, GetMessageTime and its timers' callbacks. Its
    /// timers come at those ticks ([`win31`]).
    Win31Ticks = 5,
    /// The old-style file dialog gives a Win16 task Windows 3.1's: the
    /// File name box and the program's lpstrFile have its file name in
    /// lower case ([`win31`]). Windows 98 shows the name as the program
    /// gave it, and leaves lpstrFile in upper case after Cancel.
    Win31FileDialog = 6,
    /// SetDIBits, CreateDIBitmap, SetDIBitsToDevice and StretchDIBits
    /// of a Win16 task, into the display's format, take Windows for
    /// Workgroups 3.11's time with S3's Trio64 driver, where each colour
    /// of the DIB's table is matched to the DC's palette on every call on
    /// a desktop of 256 colours ([`win31`], `win31::dib_costs`).
    Win31DibCosts = 7,
    /// KERNEL's FindResource, SizeofResource, LoadResource and
    /// LockResource of a Win16 task take Windows for Workgroups 3.11's
    /// time; LoadResource of a non-discardable resource of 8,100 bytes or
    /// more is charged some 7 ms on a 486 for reading it again, as the
    /// probe's loop took ([`win31`], `win16::resource`).
    Win31ResourceCosts = 8,
    /// A window timer comes when its own period has passed since the
    /// program took its last message, 10 ms at the least, as in rust-dos
    /// 1.11, not at Windows 98's ticks, 55 ms apart
    /// (`user32::message::timer_due`). WM_MOUSEHOVER, the caret and
    /// animation controls with ACS_TIMER go by it too. No older Windows
    /// had it, so it is in no set. The setting `window_timers=fast`, the
    /// default, does the same for every program
    /// (`win32::has_fast_window_timers`). A Win16 task with
    /// [`Shim::Win31Ticks`] keeps Windows 3.1's.
    FastWindowTimers = 9,
    /// When a Win16 task destroys the foreground window, not a popup
    /// with an owner, and that window has a palette, DEFAULT_PALETTE
    /// becomes the foreground palette also when the next window has a
    /// palette, as on Windows 3.1 ([`win31`], `user32::palette`). Windows
    /// 98 leaves the destroyed window's palette in front then.
    Win31PaletteAtDestroy = 10,
}

impl Shim {
    /// Every shim, in the order of their bits.
    pub const ALL: &[Shim] = &[
        Shim::GlobalFlagsWithoutLockCount,
        Shim::Win31GdiHeap,
        Shim::UtRegionSelectors,
        Shim::Win31Version,
        Shim::Win31Vmm,
        Shim::Win31Ticks,
        Shim::Win31FileDialog,
        Shim::Win31DibCosts,
        Shim::Win31ResourceCosts,
        Shim::FastWindowTimers,
        Shim::Win31PaletteAtDestroy,
    ];

    /// What the shim does, in a few words, for the log.
    pub fn describe(self) -> &'static str {
        match self {
            Shim::GlobalFlagsWithoutLockCount => "GlobalFlags without the lock count",
            Shim::Win31GdiHeap => "Windows 3.1's GDI heap",
            Shim::UtRegionSelectors => "UTLinearToSelectorOffset with region selectors",
            Shim::Win31Version => "Windows 3.1's version, 3.10",
            Shim::Win31Vmm => {
                "Windows 3.1's VMM: the LDT's alias, VMM's pages, one set of debug registers"
            }
            Shim::Win31Ticks => {
                "Windows 3.1's GetTickCount, in steps of 54.925 ms, timeGetTime 4390 ms ahead"
            }
            Shim::Win31FileDialog => "Windows 3.1's file dialog, the name in lower case",
            Shim::Win31DibCosts => "Windows 3.1's time for SetDIBits and its family",
            Shim::Win31ResourceCosts => "Windows 3.1's time for KERNEL's resource functions",
            Shim::FastWindowTimers => "window timers at their own periods, from 10 ms",
            Shim::Win31PaletteAtDestroy => "Windows 3.1's palette once a window is destroyed",
        }
    }

    /// Whether the shim is checked on a Win16 task alone
    /// (`win16::Task16::shims`): a Win32 program given it finds nothing
    /// of it, so the log doesn't say it gets it.
    pub fn is_task_only(self) -> bool {
        matches!(
            self,
            Shim::Win31Version
                | Shim::Win31Vmm
                | Shim::Win31Ticks
                | Shim::Win31FileDialog
                | Shim::Win31DibCosts
                | Shim::Win31ResourceCosts
                | Shim::Win31PaletteAtDestroy
        )
    }

    /// Whether a Win16 task finds the shim when a game fix gives it to its
    /// program: those checked on a task alone, and `FastWindowTimers`,
    /// which is checked on the thread that a timer belongs to.
    pub fn is_for_tasks(self) -> bool {
        self.is_task_only() || self == Shim::FastWindowTimers
    }

    const fn bit(self) -> u32 {
        1 << self as u8
    }
}

/// A set of shims, one bit each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shims {
    bits: u32,
}

impl Shims {
    /// No shims: Windows 98's behaviour.
    pub const NONE: Shims = Shims { bits: 0 };

    /// The set of `shims`.
    pub const fn of(shims: &[Shim]) -> Shims {
        let mut bits = 0;
        let mut i = 0;
        while i < shims.len() {
            bits |= shims[i].bit();
            i += 1;
        }
        Shims { bits }
    }

    /// Whether the set has `shim`.
    pub fn has(self, shim: Shim) -> bool {
        self.bits & shim.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.bits == 0
    }

    /// The shims of both sets.
    pub const fn union(self, other: Shims) -> Shims {
        Shims {
            bits: self.bits | other.bits,
        }
    }

    /// The shims in the set, in the order of their bits.
    pub fn iter(self) -> impl Iterator<Item = Shim> {
        Shim::ALL.iter().copied().filter(move |&s| self.has(s))
    }
}

crate::state_fields!(Shims { bits });

/// The sets the `windows_shims` setting names, by their names.
pub const SETS: &[(&str, Shims)] = &[
    ("none", Shims::NONE),
    ("win31", win31::WIN31),
    ("win32s", win32s::WIN32S),
];

/// The set called `name` (any case), for the `windows_shims` setting.
pub fn by_name(name: &str) -> Option<Shims> {
    let name = name.trim();
    SETS.iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|&(_, set)| set)
}

/// The name of `set`, if it is one of [`SETS`].
pub fn name_of(set: Shims) -> Option<&'static str> {
    SETS.iter().find(|&&(_, s)| s == set).map(|&(n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_follow_the_list() {
        for (i, shim) in Shim::ALL.iter().enumerate() {
            assert_eq!(*shim as usize, i, "{shim:?}");
        }
    }

    #[test]
    fn a_set_has_what_it_was_made_of() {
        let set = Shims::of(&[Shim::GlobalFlagsWithoutLockCount]);
        assert!(set.has(Shim::GlobalFlagsWithoutLockCount));
        assert!(!Shims::NONE.has(Shim::GlobalFlagsWithoutLockCount));
        assert!(Shims::NONE.is_empty());
        assert_eq!(Shims::NONE.union(set), set);
        let listed: Vec<_> = set.iter().collect();
        assert_eq!(listed, [Shim::GlobalFlagsWithoutLockCount]);
    }

    #[test]
    fn win32s_has_windows_3_1s_shims() {
        for shim in win31::WIN31.iter() {
            assert!(win32s::WIN32S.has(shim), "{shim:?}");
        }
        assert!(win32s::WIN32S.has(Shim::GlobalFlagsWithoutLockCount));
        assert!(!win31::WIN31.has(Shim::GlobalFlagsWithoutLockCount));
    }

    /// `docs/compatibility-shims.md` is where agents look for a shim before
    /// they write a fix, so a shim missing from its table, or a row whose
    /// place of check, sets or game fixes are out of date, fails here.
    #[test]
    fn the_catalogue_lists_every_shim() {
        let doc = include_str!("../../../docs/compatibility-shims.md");
        // The first table: its header, the separator line, then its rows.
        let mut lines = doc.lines().skip_while(|l| !l.starts_with("| Shim |"));
        assert!(lines.next().is_some(), "the table's header");
        assert!(lines.next().is_some(), "the table's separator line");
        let rows: Vec<Vec<&str>> = lines
            .take_while(|l| l.trim_start().starts_with('|'))
            .map(|l| {
                l.trim()
                    .trim_matches('|')
                    .split(" | ")
                    .map(str::trim)
                    .collect()
            })
            .collect();
        assert_eq!(rows.len(), Shim::ALL.len(), "one row for each shim");
        for &shim in Shim::ALL {
            let name = format!("`{shim:?}`");
            let row = rows
                .iter()
                .find(|r| r[0] == name)
                .unwrap_or_else(|| panic!("no row for {name}"));
            // The last three cells: a description may hold " | ".
            let n = row.len();
            assert!(n >= 5, "the row of {name} has five cells");
            let checked = if shim.is_task_only() {
                "`task`"
            } else if shim.is_for_tasks() {
                "`process`, `task`"
            } else {
                "`process`"
            };
            assert_eq!(row[n - 3], checked, "where {name} is checked");
            let sets: Vec<String> = SETS
                .iter()
                .filter(|&&(_, set)| set.has(shim))
                .map(|&(set_name, _)| format!("`{set_name}`"))
                .collect();
            let sets = if sets.is_empty() {
                "none".to_string()
            } else {
                sets.join(", ")
            };
            assert_eq!(row[n - 2], sets, "sets of {name}");
            let fixes: Vec<String> = crate::game_fixes::FIXES
                .iter()
                .filter(|f| match f.kind {
                    crate::game_fixes::Kind::Shims { shims, .. } => shims.has(shim),
                    _ => false,
                })
                .map(|f| format!("`{}`", f.name))
                .collect();
            let fixes = if fixes.is_empty() {
                "none".to_string()
            } else {
                fixes.join(", ")
            };
            assert_eq!(row[n - 1], fixes, "game fixes of {name}");
        }
    }

    #[test]
    fn sets_go_by_their_names() {
        assert_eq!(by_name("Win31"), Some(win31::WIN31));
        assert_eq!(by_name(" win32s "), Some(win32s::WIN32S));
        assert_eq!(by_name("none"), Some(Shims::NONE));
        assert_eq!(by_name("win95"), None);
        for &(name, set) in SETS {
            assert_eq!(name_of(set), Some(name));
        }
    }
}
