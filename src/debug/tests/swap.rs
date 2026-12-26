//! The `swap` input event: the next disc of a drive's list, at its point
//! of the input.

use super::{Cmd, entries_of, machine, reply};
use crate::cpu::Cpu;
use crate::debug::DebugHub;
use rust_dos::disk::{DriveKind, MountOptions};
use serde_json::{Value, json};

#[path = "../../../tests/common/cdimage/mod.rs"]
mod cdimage;

const D: u8 = 3;

/// A machine at the prompt with D: a CD-ROM drive of two discs, the
/// first in.
fn two_discs(name: &str) -> (Box<Cpu>, DebugHub) {
    let (mut cpu, hub) = machine(name);
    // In the test process's folder, which goes with it, as unit tests'
    // files do (`test_dir`), not in the checkout's target folder.
    let dir = crate::test_dir::path(&format!("debug-swap-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let one = dir.join("disc1.iso");
    let two = dir.join("disc2.iso");
    std::fs::write(
        &one,
        cdimage::iso("DISC1", &[cdimage::file("ONE.TXT", b"one")]),
    )
    .unwrap();
    std::fs::write(
        &two,
        cdimage::iso("DISC2", &[cdimage::file("TWO.TXT", b"two")]),
    )
    .unwrap();
    let opts = MountOptions {
        kind: DriveKind::CdRom,
        more_images: vec![two],
        ..Default::default()
    };
    cpu.bus.mount_drive(D, &one, opts, false).unwrap();
    assert_eq!(cpu.bus.disk.volume_label(D).as_deref(), Some("DISC1"));
    (cpu, hub)
}

/// Send `events` as one batch and deliver them.
fn send(cpu: &mut Cpu, hub: &mut DebugHub, events: Value) -> Result<Value, (u16, String)> {
    let events = serde_json::from_value(events).unwrap();
    let sent = reply(
        cpu,
        hub,
        Cmd::Input {
            events,
            wait: false,
        },
    );
    hub.process_input(cpu);
    sent
}

/// A swap in a batch puts the second disc in, which DOS then reads, and
/// the journal tells it. A swap of every drive goes round to the first.
#[test]
fn a_swap_event_puts_the_next_disc_in() {
    let (mut cpu, mut hub) = two_discs("next");
    send(&mut cpu, &mut hub, json!([{"type": "swap", "drive": "D"}])).unwrap();
    assert_eq!(cpu.bus.disk.volume_label(D).as_deref(), Some("DISC2"));
    assert!(cpu.bus.disk.is_file("D:\\TWO.TXT"));
    assert!(!cpu.bus.disk.is_file("D:\\ONE.TXT"));
    let swapped = entries_of(&hub, "images_swapped");
    assert_eq!(swapped.len(), 1, "{swapped:?}");
    assert_eq!(swapped[0]["drive"], "D");
    // Caused by its batch, whose input_queued entry has the request.
    let queued = entries_of(&hub, "input_queued");
    assert_eq!(swapped[0]["cause"], queued[0]["cause"]);
    assert!(swapped[0]["cause"].as_u64().is_some(), "{swapped:?}");
    let message = swapped[0]["messages"][0].as_str().unwrap();
    assert!(message.contains("2 of 2"), "{message}");

    send(&mut cpu, &mut hub, json!([{"type": "swap"}])).unwrap();
    assert_eq!(cpu.bus.disk.volume_label(D).as_deref(), Some("DISC1"));
    assert_eq!(entries_of(&hub, "images_swapped")[1]["drive"], Value::Null);
}

/// The swap waits for the events before it: a wait holds it back.
#[test]
fn a_swap_comes_after_the_wait_before_it() {
    let (mut cpu, mut hub) = two_discs("after_wait");
    let events = json!([{"type": "wait", "ms": 1000}, {"type": "swap", "drive": "D"}]);
    send(&mut cpu, &mut hub, events).unwrap();
    assert_eq!(
        cpu.bus.disk.volume_label(D).as_deref(),
        Some("DISC1"),
        "still waiting"
    );
    assert!(entries_of(&hub, "images_swapped").is_empty());
}

/// A drive that isn't one refuses the batch, and nothing is swapped.
#[test]
fn a_swap_of_no_drive_is_refused() {
    let (mut cpu, mut hub) = two_discs("refused");
    let events = json!([{"type": "key", "key": "a"}, {"type": "swap", "drive": "DD"}]);
    let (code, error) = send(&mut cpu, &mut hub, events).unwrap_err();
    assert_eq!(code, 400);
    assert!(
        error.contains("events[1]") && error.contains("'DD'"),
        "{error}"
    );
    assert_eq!(cpu.bus.disk.volume_label(D).as_deref(), Some("DISC1"));
}

/// `next_disc` is the front end's to do, as a player's Ctrl+F4 is: the
/// event changes nothing itself, and the front end hears of it once.
#[test]
fn a_next_disc_event_goes_to_the_front_end() {
    let (mut cpu, mut hub) = two_discs("next_disc");
    assert!(!hub.take_next_disc());
    send(&mut cpu, &mut hub, json!([{"type": "next_disc"}])).unwrap();
    assert!(entries_of(&hub, "images_swapped").is_empty());
    assert!(hub.take_next_disc());
    assert!(!hub.take_next_disc());
}
