//! What a state says about who gave its machine what: the drives as they
//! were mounted, and what the machine could mount again (host_guard.rs).
//!
//! A state file goes from hand to hand, so that list counts only in the
//! session that wrote it, which knows it by a code over it with a number
//! that no other has and that is written nowhere. Any other state gets
//! the rights of the drives that it mounts, and none for what it only
//! names.
//!
//! While the player is at the prompt, the line that waits there runs as
//! the player's. So the code of a state that goes into a file is over all
//! of it then. A libretro front end takes a state each frame, for rewind
//! and run-ahead, and doesn't say which ones it writes: for those, the
//! code is over the list alone, and once a program has run, which could
//! have changed the file, the prompt of an earlier state is the program's.

use super::{Reader, Result, State, Writer};
use crate::cpu::Cpu;
use crate::host_guard::Actor;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::sync::OnceLock;

pub(super) const TAG: &[u8; 4] = b"OWNS";
const VERSION: u16 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owners {
    /// The drives, by number: the mount as the state has it, and whether a
    /// batch file or a program mounted it.
    pub mounts: Vec<(u8, String, bool)>,
    /// The drives' own views (`layerN:/`): the root of each, and the
    /// folders or the archive that it shows, by which another run has it.
    pub views: Vec<(String, String, String)>,
    /// What else the machine could mount: `HostGuard::unmounted_roots`.
    pub roots: Vec<(String, u8, bool)>,
    /// Whether a program had run, and whose the line was that ran last.
    pub guest_ran: bool,
    pub guest_acts: bool,
    /// Whether the code is over the whole state.
    pub whole: bool,
    /// Whether this session wrote the state. Not saved.
    pub ours: bool,
}

crate::state_fields!(Owners { mounts, views, roots, guest_ran, guest_acts, whole } skip { ours });

thread_local! {
    /// For the tests: another number is another session.
    static SESSION: Cell<u8> = const { Cell::new(0) };
    /// Whether a program ran in this session, in any machine.
    static GUEST_RAN: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn guest_runs() {
    GUEST_RAN.set(true);
}

#[cfg(test)]
pub(crate) fn as_another_session<T>(run: impl FnOnce() -> T) -> T {
    let before = SESSION.replace(SESSION.get() + 1);
    let result = run();
    SESSION.set(before);
    result
}

impl Owners {
    /// Whether nothing in the state runs as the player's any more: a
    /// program runs, or its line. What is typed after one is no one's.
    fn is_guests(&self) -> bool {
        self.guest_ran && self.guest_acts
    }

    /// Whether the prompt is as this session saved it. `foreign`: a
    /// libretro front end gave the state.
    pub fn has_our_prompt(&self, foreign: bool) -> bool {
        let unchanged = self.is_guests() || self.whole || !foreign || !GUEST_RAN.get();
        self.ours && unchanged
    }

    /// The code of this session for the list as it is saved, `list`, in the
    /// state that has `before` in front of it. How long that is always
    /// counts: a state joined to another one is neither.
    fn code(&self, list: &[u8], before: &[u8]) -> Option<[u8; 32]> {
        let state = if self.whole { before } else { &[] };
        code(before.len(), state, list)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn random_key() -> Option<[u8; 32]> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).ok().map(|()| key)
}

/// The browser gives no random numbers here, and the clock does: a file
/// was made before the moment it takes, and there are no folders to reach.
#[cfg(target_arch = "wasm32")]
fn random_key() -> Option<[u8; 32]> {
    let mut key = [0; 32];
    crate::net::fill_random(&mut key);
    Some(key)
}

/// The code of this session for `state` and `list`, None on a host without
/// random numbers: no state is this session's then.
fn code(at: usize, state: &[u8], list: &[u8]) -> Option<[u8; 32]> {
    static KEY: OnceLock<Option<[u8; 32]>> = OnceLock::new();
    let key = (*KEY.get_or_init(random_key))?;
    // HMAC-SHA256.
    let part = |pad: u8, data: &[&[u8]]| -> [u8; 32] {
        let mut block = [pad; 64];
        block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        let mut hash = Sha256::new().chain_update(block);
        data.iter().for_each(|data| hash.update(data));
        hash.finalize().into()
    };
    // The lengths say where the one ends and the other starts.
    let [at, len] = [at, state.len()].map(|n| (n as u64).to_le_bytes());
    let inner = part(0x36, &[&[SESSION.get()], &at, &len, state, list]);
    Some(part(0x5C, &[&inner]))
}

/// The last section. `to_file`: the state goes into one.
pub(super) fn save(cpu: &Cpu, w: &mut Writer, to_file: bool) {
    let mut owners = Owners {
        guest_ran: cpu.guest_ran,
        guest_acts: cpu.actor == Actor::Guest,
        ..Owners::default()
    };
    owners.whole = to_file && !owners.is_guests();
    cpu.bus.disk.save_owners(&mut owners);
    let mut data = Writer::new();
    owners.save(&mut data);
    let code = owners.code(&data.buf, &w.buf).unwrap_or_default();
    w.section(TAG, VERSION, |w| {
        w.bytes(&code);
        w.bytes(&data.buf);
    });
}

/// What the state `data` has of it, wherever its section is. None for a
/// state from before the section, or where it can't be read.
pub(crate) fn find(data: &[u8]) -> Option<Owners> {
    let mut at = 0;
    loop {
        let header = data.get(at..at + 10)?;
        let len = u32::from_le_bytes(header[6..10].try_into().unwrap()) as usize;
        let body = data.get(at + 10..(at + 10).checked_add(len)?)?;
        let before = &data[..at];
        at += 10 + len;
        if &header[..4] != TAG {
            continue;
        }
        if u16::from_le_bytes(header[4..6].try_into().unwrap()) != VERSION {
            return None;
        }
        let (saved, body) = body.split_at_checked(32)?;
        let mut owners = Owners::default();
        owners.load(&mut Reader::new(body)).ok()?;
        let code = owners.code(body, before);
        owners.ours = code.is_some_and(|code| code == saved);
        return Some(owners);
    }
}

/// Past the section, which `find` has read already.
pub(super) fn skip(r: &mut Reader) -> Result<()> {
    r.section(TAG, VERSION).map(drop)
}
