//! The machine-wide run lock as the emulator takes it (crates/runlock has
//! the protocol). Every run takes it shared unless told not to, so a
//! measurement that holds it exclusive runs alone. The default take is
//! best-effort: where the directory can't be written, rust-dos says so in
//! one line and runs without the lock. A run that asks for the lock with
//! `--run-lock`, `--run-lock-exclusive` or `--run-lock-wait` fails
//! instead.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use rust_dos::config::RunLockSetting;
use rust_dos_runlock::{self as runlock, Error, Mode, Request, Taken};

use crate::args::Args;

/// Takes the lock as `args` and the configuration file's `setting` say,
/// before any window or device opens. A wait ends early, with
/// [`crate::parent_watch::EXIT_CODE`], when `parent_gone` goes up
/// (`--exit-with-parent`). Ok(None) when the run goes without it;
/// Err(code) when rust-dos is to exit with `code`, having said why.
pub(crate) fn take(
    args: &Args,
    setting: Option<&RunLockSetting>,
    parent_gone: Option<Arc<AtomicBool>>,
) -> Result<Option<Taken>, i32> {
    let explicit =
        args.run_lock.is_some() || args.run_lock_exclusive || args.run_lock_wait.is_some();
    if args.no_run_lock || (!explicit && setting == Some(&RunLockSetting::Off)) {
        return Ok(None);
    }
    let Some(dir) = dir(args, setting) else {
        if explicit {
            eprintln!(
                "run-lock: no profile directory to keep the run lock in: give --run-lock DIR"
            );
            return Err(1);
        }
        eprintln!("run-lock: no profile directory to keep the run lock in; running without it");
        return Ok(None);
    };
    let mode = if args.run_lock_exclusive {
        Mode::Exclusive
    } else {
        Mode::Shared
    };
    let request = Request {
        wait: args
            .run_lock_wait
            .filter(|&secs| secs > 0)
            .map(Duration::from_secs),
        cancel: parent_gone,
        ..Request::new(mode, "rust-dos")
    };
    let start = Instant::now();
    let mut waited = false;
    let taken = runlock::take(&dir, &request, |holders| {
        waited = true;
        eprintln!(
            "run-lock: waiting for the {} lock in {}{}",
            mode.as_str(),
            dir.display(),
            if holders.is_empty() {
                String::new()
            } else {
                format!(": {}", runlock::list(holders))
            }
        );
    });
    match taken {
        Ok(taken) => {
            if waited {
                eprintln!(
                    "run-lock: got the {} lock after {}s",
                    mode.as_str(),
                    start.elapsed().as_secs()
                );
            }
            if let Taken::Held(hold) = &taken {
                export(hold.env());
            }
            Ok(Some(taken))
        }
        Err(Error::Cancelled { .. }) => {
            eprintln!(
                "[EXIT] The process watched (--exit-with-parent) ended while rust-dos \
                 waited for the run lock: quitting"
            );
            Err(crate::parent_watch::EXIT_CODE.into())
        }
        Err(e @ Error::Io { .. }) if !explicit => {
            eprintln!("run-lock: running without the run lock: {}", e);
            Ok(None)
        }
        Err(e) => {
            eprintln!("run-lock: {}", e);
            Err(e.exit_code())
        }
    }
}

/// Passes the hold on to the programs rust-dos starts (the printer's
/// commands, say), so that one of them that takes the lock inherits it.
fn export(vars: [(&'static str, std::ffi::OsString); 2]) {
    for (key, value) in vars {
        // SAFETY: called from the main thread at startup, before the
        // threads that could read the environment start (the debug
        // server's, the sound's, the printer's). The one thread that may
        // run already, --exit-with-parent's watch, only waits on a
        // process handle and reads no environment.
        unsafe { std::env::set_var(key, value) };
    }
}

/// Records the debug server in the hold's record, for status and for
/// the scripts that find a run by it.
pub(crate) fn record_server(
    taken: &mut Option<Taken>,
    server: Option<(String, std::net::SocketAddr)>,
) {
    if let (Some(Taken::Held(hold)), Some((instance, addr))) = (taken.as_mut(), server)
        && let Err(e) = hold.set_debug_server(Some(instance), Some(addr.to_string()))
    {
        eprintln!("run-lock: can't record the debug server: {}", e);
    }
}

/// Keeps the programs in the machine from the debug servers on this
/// computer: this run's, and those that the lock's records name.
pub(crate) fn keep_machine_from_servers(
    args: &Args,
    setting: Option<&RunLockSetting>,
    own: Option<std::net::SocketAddr>,
) {
    let dir = dir(args, setting);
    rust_dos::net::outgoing::keep_from_debug_servers(move || {
        let holders = dir.as_deref().map(runlock::holders);
        let holders = holders.and_then(Result::ok).unwrap_or_default();
        server_ports(own, &holders)
    });
}

/// The ports of this run's debug server and of the other runs'.
fn server_ports(own: Option<std::net::SocketAddr>, holders: &[runlock::Holder]) -> Vec<u16> {
    let others = holders
        .iter()
        .filter_map(|holder| holder.record.debug_server.as_deref()?.parse().ok());
    own.into_iter()
        .chain(others)
        .map(|addr: std::net::SocketAddr| addr.port())
        .collect()
}

/// The directory to lock: `--run-lock`'s, the configuration file's,
/// RUST_DOS_RUN_LOCK_DIR, or the profile directory's `run-lock`.
fn dir(args: &Args, setting: Option<&RunLockSetting>) -> Option<PathBuf> {
    args.run_lock
        .clone()
        .or_else(|| match setting {
            Some(RunLockSetting::Dir(dir)) => Some(dir.clone()),
            _ => None,
        })
        .or_else(runlock::default_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The machine is kept from the server of another run too.
    #[test]
    fn the_ports_are_this_runs_and_the_other_runs() {
        let holder = |server: &str| {
            let record = serde_json::json!({
                "protocol": 2, "mode": "shared", "state": "holding", "pid": 1,
                "program": "rust-dos", "asked": 0, "debug_server": server,
            });
            let record = serde_json::from_value(record).unwrap();
            runlock::Holder { file: "x".into(), record }
        };
        let holders = [holder("127.0.0.1:8086"), holder("[::1]:9000")];
        let own = "127.0.0.1:5000".parse().unwrap();
        assert_eq!(server_ports(Some(own), &holders), [5000, 8086, 9000]);
        assert!(server_ports(None, &[]).is_empty());
    }
}
