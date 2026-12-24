//! What a state says about who gave its machine what: the drives as they
//! were mounted, and what the machine could mount again (host_guard.rs).
//!
//! A state file goes from hand to hand, so that list counts only in the
//! session that wrote it, which knows it by a code over it with a number
//! that no other has. Any other state gets the rights of the drives that
//! it mounts, and none for what it only names.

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
    /// Whether this session wrote the state. Not saved.
    pub ours: bool,
}

crate::state_fields!(Owners { mounts, views, roots, guest_ran, guest_acts } skip { ours });

thread_local! {
    /// For the tests: another number is another session.
    static SESSION: Cell<u8> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn as_another_session<T>(run: impl FnOnce() -> T) -> T {
    let before = SESSION.replace(SESSION.get() + 1);
    let result = run();
    SESSION.set(before);
    result
}

/// The code of this session for `data`, None on a host without random
/// numbers: no state is this session's then.
fn code(data: &[u8]) -> Option<[u8; 32]> {
    static KEY: OnceLock<Option<[u8; 32]>> = OnceLock::new();
    let key = (*KEY.get_or_init(|| {
        let mut key = [0; 32];
        getrandom::fill(&mut key).ok().map(|()| key)
    }))?;
    // HMAC-SHA256.
    let part = |pad: u8, data: &[u8]| -> [u8; 32] {
        let mut block = [pad; 64];
        block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        Sha256::new()
            .chain_update(block)
            .chain_update(data)
            .finalize()
            .into()
    };
    let inner = part(0x36, &[&[SESSION.get()], data].concat());
    Some(part(0x5C, &inner))
}

pub(super) fn save(cpu: &Cpu, w: &mut Writer) {
    let mut owners = Owners {
        guest_ran: cpu.guest_ran,
        guest_acts: cpu.actor == Actor::Guest,
        ..Owners::default()
    };
    cpu.bus.disk.save_owners(&mut owners);
    let mut data = Writer::new();
    owners.save(&mut data);
    let code = code(&data.buf).unwrap_or_default();
    w.section(TAG, VERSION, |w| {
        w.bytes(&code);
        w.bytes(&data.buf);
    });
}

/// What the state `data` has of it, wherever its section is. None for a
/// state from before the section, or where it can't be read.
pub(super) fn find(data: &[u8]) -> Option<Owners> {
    let mut at = 0;
    loop {
        let header = data.get(at..at + 10)?;
        let len = u32::from_le_bytes(header[6..10].try_into().unwrap()) as usize;
        let body = data.get(at + 10..(at + 10).checked_add(len)?)?;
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
        owners.ours = code(body).is_some_and(|code| code == saved);
        return Some(owners);
    }
}

/// Past the section, which `find` has read already.
pub(super) fn skip(r: &mut Reader) -> Result<()> {
    r.section(TAG, VERSION).map(drop)
}
