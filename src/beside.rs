//! The files that a disk image, a disc or an archive brings along: the disk
//! that it has the changes to, the file with its own changes, the tracks
//! that a sheet names, the archive that another goes over. An image can
//! name any file of the host, and a file beside one can be a link.
//!
//! What opens such a file asks here first (`read`, `write`), and here is
//! kept what was opened, for the guard (host_guard.rs). An `Opening`
//! around it says for whom: the player, or what the machine was given.
//! Without one, a machine's thread opens nothing: a place that forgot to
//! say for whom fails, with a message and a line in the log, and panics in
//! a debug build, as the tests are.

use crate::host_guard::{Access, HostGuard, OUTSIDE};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

#[derive(Clone)]
enum Rule {
    Player,
    /// For a batch file, a program, a game's profile or a state from
    /// elsewhere: what this has.
    Given(HostGuard),
}

struct State {
    rule: Rule,
    opened: Vec<PathBuf>,
    refused: Option<String>,
}

thread_local! {
    static OPENINGS: RefCell<Vec<State>> = const { RefCell::new(Vec::new()) };
    /// Whether there is a machine on this thread, or was one. Without one,
    /// all that is opened is the player's.
    static MACHINE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn machine_starts() {
    MACHINE.set(true);
}

/// While it lives, what is opened on this thread is for whom it says.
pub struct Opening(usize);

impl Opening {
    fn new(rule: Rule) -> Self {
        OPENINGS.with(|openings| {
            let mut openings = openings.borrow_mut();
            openings.push(State {
                rule,
                opened: Vec::new(),
                refused: None,
            });
            Opening(openings.len() - 1)
        })
    }

    /// All, whatever is around it.
    pub fn as_player() -> Self {
        Self::new(Rule::Player)
    }

    /// Only what `guard` has.
    pub fn of_given(guard: &HostGuard) -> Self {
        Self::new(Rule::Given(guard.clone()))
    }

    /// For whom the opening around this one is, or else the player: a
    /// drive that the settings window mounts, or a file that is looked at.
    pub fn as_around() -> Self {
        let around = OPENINGS.with(|all| all.borrow().last().map(|state| state.rule.clone()));
        Self::new(around.unwrap_or(Rule::Player))
    }

    /// Whether what is opened now has to be the machine's.
    pub fn is_of_given() -> bool {
        OPENINGS.with(|all| {
            let all = all.borrow();
            all.last()
                .is_some_and(|state| matches!(state.rule, Rule::Given(_)))
        })
    }

    /// What was opened in it.
    pub fn opened(&self) -> Vec<PathBuf> {
        OPENINGS.with(|all| all.borrow()[self.0].opened.clone())
    }

    /// What was opened in the one that is around now.
    pub fn opened_now() -> Vec<PathBuf> {
        OPENINGS.with(|all| {
            all.borrow()
                .last()
                .map(|state| state.opened.clone())
                .unwrap_or_default()
        })
    }

    /// Why the first file that wasn't opened wasn't.
    pub fn refused(&self) -> Option<String> {
        OPENINGS.with(|all| all.borrow()[self.0].refused.clone())
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        let _ = OPENINGS.try_with(|all| all.borrow_mut().truncate(self.0));
    }
}

fn now<T>(ask: impl FnOnce(&mut State) -> Result<T, String>, path: &Path) -> Result<T, String> {
    OPENINGS.with(|all| match all.borrow_mut().last_mut() {
        Some(state) => ask(state),
        None if !MACHINE.get() => ask(&mut State {
            rule: Rule::Player,
            opened: Vec::new(),
            refused: None,
        }),
        None => {
            let shown = crate::mount::display_host_path(path);
            let why = format!("{shown} isn't opened: rust-dos didn't say for whom (a bug)");
            crate::diskdelta::note(why.clone());
            debug_assert!(false, "{why}");
            Err(why)
        }
    })
}

fn refuse(state: &mut State, path: &Path) -> String {
    let shown = crate::outside_drives::shown(&crate::mount::display_host_path(path));
    let why = format!("{shown} {OUTSIDE}");
    state.refused.get_or_insert_with(|| why.clone());
    why
}

/// Whether `path` may be read.
pub fn may_read(path: &Path) -> Result<(), String> {
    let ask = |state: &mut State| {
        let Rule::Given(guard) = &state.rule else {
            return Ok(());
        };
        match guard.access(path).is_some() {
            true => Ok(()),
            false => Err(refuse(state, path)),
        }
    };
    now(ask, path)
}

/// `path` was opened to read.
pub fn opened(path: &Path) {
    OPENINGS.with(|all| {
        if let Some(state) = all.borrow_mut().last_mut() {
            state.opened.push(path.to_path_buf());
        }
    });
}

/// `may_read`, for one that is opened now.
pub fn read(path: &Path) -> Result<(), String> {
    may_read(path)?;
    opened(path);
    Ok(())
}

/// `open`, and keep what it opened only if it gives something.
pub fn if_taken<T>(open: impl FnOnce() -> Option<T>) -> Option<T> {
    let count = || OPENINGS.with(|all| all.borrow().last().map_or(0, |state| state.opened.len()));
    let before = count();
    let taken = open();
    if taken.is_none() {
        OPENINGS.with(|all| {
            if let Some(state) = all.borrow_mut().last_mut() {
                state.opened.truncate(before);
            }
        });
    }
    taken
}

/// Whether the image `path` itself may be written.
pub fn may_write(path: &Path) -> bool {
    let ask = |state: &mut State| match &state.rule {
        Rule::Player => Ok(()),
        Rule::Given(guard) => guard.check_write(path),
    };
    now(ask, path).is_ok()
}

/// Whether the file `path` of rust-dos's own in the folder `dir`, one with
/// changes, may be read and written: not if a link leads it out of there.
pub fn write(path: &Path, dir: &Path) -> Result<(), String> {
    let ask = |state: &mut State| {
        let Rule::Given(guard) = &state.rule else {
            return Ok(());
        };
        if crate::hostfs::is_layer(path) {
            return Ok(());
        }
        let stays = match (crate::config::resolved(path), crate::config::resolved(dir)) {
            (Some(path), Some(dir)) => path.starts_with(dir),
            _ => false,
        };
        match stays || guard.access(path) == Some(Access::Write) {
            true => Ok(()),
            false => Err(refuse(state, path)),
        }
    };
    now(ask, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `ask` is refused as nobody's: it panics where a debug build
    /// does.
    fn nobodys(ask: impl FnOnce() -> Result<(), String>) -> bool {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(ask)).map_or(true, |r| r.is_err())
    }

    /// Nothing is opened that no drive is opened for: a place that forgets
    /// to say for whom is refused.
    #[test]
    fn nothing_is_opened_for_nobody() {
        let file = Path::new("beside.img");
        assert!(read(file).is_ok(), "no machine is here yet");
        machine_starts();
        assert!(nobodys(|| read(file)) && nobodys(|| write(file, Path::new("."))));
        let player = Opening::as_around();
        assert!(read(file).is_ok());
        assert_eq!(player.opened(), [file]);
        {
            let given = Opening::of_given(&HostGuard::default());
            // One inside it is for the same.
            let inner = Opening::as_around();
            assert!(Opening::is_of_given());
            assert!(read(file).is_err() && inner.refused().is_some());
            drop(inner);
            assert!(given.opened().is_empty());
        }
        assert!(!Opening::is_of_given() && read(file).is_ok());
        assert_eq!(if_taken(|| read(file).err()), None);
        assert_eq!(player.opened().len(), 2);
        drop(player);
        assert!(nobodys(|| read(file)));
    }
}
