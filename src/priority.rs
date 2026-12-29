//! The process's priority on a Windows host (`priority`).
//!
//! With more busy threads than processors, Windows lets each run in turn,
//! and a thread that waited gets its processor only at its next turn, a
//! tenth of a second later or more. The emulation waits for short work of
//! other threads several times in each frame, above all for the graphics
//! driver's own thread at each swap of the window's buffers. MechCommander
//! runs at a tenth of its speed for seconds that way, with next to nothing
//! to calculate.
//!
//! Above normal priority, the emulator's threads run as soon as they have
//! work. It is the class of the whole process that has to go up: with only
//! the emulation's and the sound's threads raised, the driver's still
//! waits. Programs of normal priority get what is left, which on a host
//! with several processors is most of it.
//!
//! Other hosts keep their priority: raising it needs rights there that a
//! player's programs don't have.

/// When the emulator runs above normal priority (`priority`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    /// While a program runs and is played: `Run::played`.
    #[default]
    Auto,
    Normal,
    /// Whenever a program runs, in the background too.
    Above,
}

impl Priority {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Normal, Self::Above];

    /// The value written in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Normal => "normal",
            Self::Above => "above",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|p| p.name() == value)
    }

    /// As the settings window shows it.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Auto => "auto: higher while you play",
            Self::Normal => "normal",
            Self::Above => "higher whenever a program runs",
        }
    }

    /// Whether the process runs above normal priority as `run` is.
    pub fn above(self, run: Run) -> bool {
        match self {
            Self::Auto => !run.waiting && run.played(),
            Self::Normal => false,
            Self::Above => !run.waiting,
        }
    }
}

/// How the emulator runs at the moment.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    /// The machine stands still: paused, or in the settings window.
    pub waiting: bool,
    /// The window has the keyboard, so it is in front and not minimised.
    pub in_front: bool,
    /// The machine keeps to the clock on the wall. Fast forward,
    /// `--unpaced` and `--deterministic` take all the host has or play for
    /// nobody.
    pub real_time: bool,
    /// The debug server listens: a script or a tool runs the program.
    pub remote: bool,
}

impl Run {
    /// Whether somebody plays, as far as the emulator can tell.
    fn played(self) -> bool {
        self.in_front && self.real_time && !self.remote
    }
}

/// The process's priority class, changed only when it has to be.
#[derive(Debug, Default)]
pub struct HostPriority {
    /// Whether the last class set here is the one above normal.
    above: bool,
}

impl HostPriority {
    /// Run above normal priority, or at normal priority again. A class
    /// that the process got from outside, from what started it or in the
    /// Task Manager, stays. Programs started from here run at normal
    /// priority either way: Windows hands down only a class below that.
    pub fn set(&mut self, above: bool) {
        if above != self.above && host::change(self.above, above) {
            self.above = above;
        }
    }
}

#[cfg(windows)]
mod host {
    use windows_sys::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetPriorityClass, NORMAL_PRIORITY_CLASS,
        SetPriorityClass,
    };

    fn class(above: bool) -> u32 {
        if above {
            ABOVE_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        }
    }

    /// Change the class, if the process still has the one of `from`.
    pub(super) fn change(from: bool, to: bool) -> bool {
        // SAFETY: the pseudo handle of this process is always valid.
        unsafe {
            let process = GetCurrentProcess();
            GetPriorityClass(process) == class(from) && SetPriorityClass(process, class(to)) != 0
        }
    }
}

#[cfg(not(windows))]
mod host {
    pub(super) fn change(_from: bool, _to: bool) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYED: Run = Run {
        waiting: false,
        in_front: true,
        real_time: true,
        remote: false,
    };

    /// A raised priority takes processor time from the player's other
    /// programs, so `auto` has it only while somebody plays.
    #[test]
    fn auto_is_above_normal_only_while_somebody_plays() {
        assert!(Priority::Auto.above(PLAYED));
        for run in [
            Run {
                waiting: true,
                ..PLAYED
            },
            Run {
                in_front: false,
                ..PLAYED
            },
            Run {
                real_time: false,
                ..PLAYED
            },
            Run {
                remote: true,
                ..PLAYED
            },
        ] {
            assert!(!Priority::Auto.above(run), "{run:?}");
        }
    }

    #[test]
    fn a_set_priority_goes_by_the_program_running_alone() {
        let away = Run {
            in_front: false,
            real_time: false,
            remote: true,
            ..PLAYED
        };
        assert!(Priority::Above.above(away));
        assert!(!Priority::Above.above(Run {
            waiting: true,
            ..PLAYED
        }));
        assert!(!Priority::Normal.above(PLAYED));
    }

    /// The class goes up and back down, a program started meanwhile has
    /// normal priority, and a class set from outside stays. (One test, as
    /// the class is the whole test process's.)
    #[cfg(windows)]
    #[test]
    fn the_process_goes_up_and_down_and_its_children_stay_normal() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess,
            GetPriorityClass, NORMAL_PRIORITY_CLASS, SetPriorityClass,
        };
        // SAFETY: the handles are this process's and a live child's.
        let class = |handle| unsafe { GetPriorityClass(handle) };
        let own = || class(unsafe { GetCurrentProcess() });
        // SAFETY: as above.
        let give = |class| unsafe { SetPriorityClass(GetCurrentProcess(), class) };
        if own() != NORMAL_PRIORITY_CLASS {
            return;
        }
        let mut host = HostPriority::default();
        host.set(true);
        let raised = own();
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let handed_down = class(child.as_raw_handle() as _);
        child.kill().unwrap();
        child.wait().unwrap();
        host.set(false);
        let lowered = own();
        give(BELOW_NORMAL_PRIORITY_CLASS);
        host.set(true);
        let given = own();
        give(NORMAL_PRIORITY_CLASS);
        assert_eq!(raised, ABOVE_NORMAL_PRIORITY_CLASS);
        assert_eq!(handed_down, NORMAL_PRIORITY_CLASS);
        assert_eq!(lowered, NORMAL_PRIORITY_CLASS);
        assert_eq!(given, BELOW_NORMAL_PRIORITY_CLASS);
    }
}
