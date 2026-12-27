//! Looking a game up in the almanac, on a thread of its own.
//!
//! Only an almanac that `RUST_DOS_ALMANAC_API` names is asked: the player
//! can't be asked yet whether games may be looked up.

use std::cell::RefCell;
use std::path::Path;
use std::thread::JoinHandle;

use rust_dos::almanac::{self, Candidate};

use crate::Callbacks;
use crate::ffi::{RETRO_LOG_INFO, RETRO_LOG_WARN};

type Answer = Result<Vec<Candidate>, String>;

thread_local! {
    static ASKED: RefCell<Option<JoinHandle<Answer>>> = const { RefCell::new(None) };
}

/// Look the program `content` up.
pub fn start(content: &Path) {
    if std::env::var_os(almanac::API_VARIABLE).is_none_or(|api| api.is_empty()) {
        return;
    }
    let content = content.to_path_buf();
    let ask = move || {
        let name = content.file_name().unwrap_or_default().to_string_lossy();
        let bytes = rust_dos::hostfs::read(&content).map_err(|e| e.to_string())?;
        almanac::candidates(&[almanac::file_info(&name, &bytes)], "", false)
    };
    let thread = std::thread::Builder::new().name("almanac".to_string());
    ASKED.with(|asked| *asked.borrow_mut() = thread.spawn(ask).ok());
}

/// The content ends. The frontend can unload the core after this, so its
/// thread has to be over.
pub fn finish(cb: &Callbacks) {
    let Some(asked) = ASKED.with(|asked| asked.borrow_mut().take()) else {
        return;
    };
    match asked.join() {
        Ok(Ok(found)) => {
            let games: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
            cb.log(
                RETRO_LOG_INFO,
                &format!("[ALMANAC] Found: {}", games.join(", ")),
            );
        }
        Ok(Err(e)) => cb.log(RETRO_LOG_WARN, &format!("[ALMANAC] {e}")),
        Err(_) => cb.log(RETRO_LOG_WARN, "[ALMANAC] The lookup failed"),
    }
}
