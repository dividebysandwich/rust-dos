//! A whole machine's state: the CPU's section, then the bus's (bus/state.rs),
//! in the order they are read back.

use super::{Reader, Result, State, Writer, owners};
use crate::cpu::Cpu;
use std::sync::OnceLock;

const CPU_VERSION: u16 = 5;
/// The CPU versions this rust-dos loads: its own, 4, whose secondary
/// COMMAND.COMs have no environment of their own
/// (`command_com::ENVIRONMENT_SAVED`) and which doesn't have where a
/// service waits (`cpu::WAITS_SAVED`), and 3, whose batch frames don't keep
/// the ECHO a CALLed file began with (`batch::Frame::echo_before`).
const CPU_LOADS: [u16; 3] = [3, 4, CPU_VERSION];
const ENV_VERSION: u16 = 1;
const SEP_VERSION: u16 = 1;
const SSE_VERSION: u16 = 1;
const K6_VERSION: u16 = 1;
const IDLE_VERSION: u16 = 1;
const RC_VERSION: u16 = 1;
const PROG_VERSION: u16 = 1;
const CRLF_VERSION: u16 = crate::batch::TRANSIENT_SAVED;
/// The CRLF versions this rust-dos loads: its own, and 1, without
/// COMMAND.COM's transient part (`batch::CrLf::reloaded`).
const CRLF_LOADS: [u16; 2] = [1, CRLF_VERSION];
const ANSI_VERSION: u16 = 1;

/// The machine's state, between batches.
pub fn save(cpu: &Cpu) -> Vec<u8> {
    save_into(cpu, Vec::new())
}

/// The same, for a file (owners.rs).
pub fn save_to_file(cpu: &Cpu) -> Vec<u8> {
    let mut w = Writer::reusing(Vec::new());
    write(cpu, &mut w, true);
    w.buf
}

/// `save`, written into `buf`'s memory (`Writer::reusing`): rewind
/// gives it the memory of a state it is done with.
pub fn save_into(cpu: &Cpu, buf: Vec<u8>) -> Vec<u8> {
    let mut w = Writer::reusing(buf);
    write(cpu, &mut w, false);
    w.buf
}

/// The bytes `save` writes, and the parts they are made of: each
/// section, and in the bus's sections each device (`SOUN.sb`, `CORE.pic`),
/// with its range of the bytes. For telling which device two states
/// differ in.
pub fn save_parts(cpu: &Cpu) -> (Vec<u8>, Vec<(String, std::ops::Range<usize>)>) {
    let mut w = Writer::labelled();
    write(cpu, &mut w, false);
    let parts = w.parts();
    (w.buf, parts)
}

fn write(cpu: &Cpu, w: &mut Writer, to_file: bool) {
    cpu.bus.save_state(w);
    w.section(b"CPU ", CPU_VERSION, |w| cpu.save(w));
    w.section(b"ENV ", ENV_VERSION, |w| cpu.env_injector.save(w));
    w.section(b"SEP ", SEP_VERSION, |w| cpu.sysenter.save(w));
    w.section(b"SSE ", SSE_VERSION, |w| cpu.sse.save(w));
    w.section(b"K6  ", K6_VERSION, |w| cpu.k6.save(w));
    w.section(b"IDLE", IDLE_VERSION, |w| cpu.os_idles.save(w));
    w.section(b"RC  ", RC_VERSION, |w| cpu.rc_resume.save(w));
    w.section(b"PROG", PROG_VERSION, |w| cpu.shell_program.save(w));
    w.section(b"CRLF", CRLF_VERSION, |w| cpu.batch.crlf.save(w));
    w.section(b"ANSI", ANSI_VERSION, |w| cpu.ansi.save(w));
    owners::save(cpu, w, to_file);
}

/// Load a state `save` wrote into the machine, between batches. A state
/// that can't be loaded (damaged, of a machine with another amount of
/// memory, or with a drive that can't be mounted) leaves the machine as it
/// was. Files open in the state that are gone stay closed, which the log
/// tells.
pub fn load(cpu: &mut Cpu, data: &[u8]) -> Result<()> {
    let before = save(cpu);
    let discs = cpu.bus.disk.files_on_discs();
    cpu.bus.disk.keep_replaced();
    let loaded = load_sections(cpu, data);
    if loaded.is_ok() {
        cpu.bus.disk.drop_replaced();
    } else {
        cpu.bus.disk.put_drives_back();
        // Folders a debugger load asked for are the failed state's, not
        // the machine's from before: a load that failed ahead of the DOS
        // section didn't take them.
        cpu.bus.disk.folders_from_state.clear();
        cpu.bus.disk.overlays_from_state.clear();
        // Nor are the copies of disks beside its file (`disks::offer_copies`).
        cpu.bus.disk.copies_from = None;
        cpu.bus.disk.held_discs = discs;
        cpu.bus.disk.owners_from_state = None;
        // And the machine's own state is no one else's.
        cpu.bus.disk.foreign_state = false;
        load_sections(cpu, &before).expect("the state the machine was in loads back");
    }
    if loaded.is_ok() {
        // The settings' variables, whatever the state's environment has.
        cpu.apply_env_rules();
        // The session's count of running programs goes with the state's
        // machine: one, if a program runs in it.
        cpu.programs.running = u32::from(!cpu.program.is_empty());
        cpu.ended_itself = false;
        cpu.client_aborted = false;
        // A line that waits in someone else's state sets nothing that a
        // batch file can't.
        if let Some(crate::shell::ShellWait::Settings { requests, .. }) = &mut cpu.shell_wait
            && cpu.actor == crate::host_guard::Actor::Guest
        {
            requests.retain(|(section, key, value)| {
                crate::config::guest_may_set(section, key, value)
            });
        }
    }
    cpu.forget_caches();
    cpu.bus.after_load();
    if loaded.is_ok() {
        crate::win32::user32::progman::restore_desktop_view(cpu);
        // A state saved at a HLT goes on waiting there, as the machine
        // that saved it did, whatever the mouse of the machine before.
        crate::exec::mark_halt_mouse(cpu);
    }
    for path in loaded.as_ref().map_or(&[][..], Vec::as_slice) {
        cpu.bus.log_string(&format!("[STATE] {} was open and can't be opened again", path));
    }
    loaded.map(drop)
}

/// Undo a load that failed after a state's hardware was put in place
/// (`Hardware::apply`): the hardware goes back to `old`, as `settings`
/// had it, and the machine to `before`, which `save` took before the
/// hardware changed.
pub fn roll_back(cpu: &mut Cpu, hardware: &mut crate::hardware::Hardware, old: &crate::hardware::Hardware, settings: &crate::config::Settings, before: &[u8]) {
    if hardware != old {
        for warning in hardware.apply(cpu, &old.settings(settings)) {
            cpu.bus.log_string(&format!("[STATE] {}", warning));
        }
    }
    load_sections(cpu, before).expect("the state the machine was in loads back");
    cpu.forget_caches();
    cpu.bus.after_load();
}

fn load_sections(cpu: &mut Cpu, data: &[u8]) -> Result<Vec<String>> {
    let mut r = Reader::new(data);
    // Before the drives and the files that are opened by it.
    let owners = owners::find(data);
    cpu.bus.disk.owners_from_state = owners.clone();
    let lost = cpu.bus.load_state(&mut r)?;
    cpu.load(&mut r.section_of(b"CPU ", &CPU_LOADS)?)?;
    // A state from before the record was saved has none: its variables count as the guest's.
    if r.next_is(b"ENV ") {
        cpu.env_injector.load(&mut r.section(b"ENV ", ENV_VERSION)?)?;
    } else {
        cpu.env_injector.forget();
    }
    // A state from before the Pentium II has no SYSENTER MSRs: they were 0.
    if r.next_is(b"SEP ") {
        cpu.sysenter.load(&mut r.section(b"SEP ", SEP_VERSION)?)?;
    } else {
        cpu.sysenter = [0; 3];
    }
    // A state from before the Pentium III has no SSE state: the registers
    // were as after a reset.
    if r.next_is(b"SSE ") {
        cpu.sse.load(&mut r.section(b"SSE ", SSE_VERSION)?)?;
    } else {
        cpu.sse = crate::cpu::Sse::default();
    }
    // A state from before the K6-2 has none of its MSRs: they were 0.
    if r.next_is(b"K6  ") {
        cpu.k6.load(&mut r.section(b"K6  ", K6_VERSION)?)?;
    } else {
        cpu.k6 = crate::cpu::K6Msrs::default();
    }
    // A state from before `cycles=auto` noted an idle loop has none seen.
    if r.next_is(b"IDLE") {
        cpu.os_idles.load(&mut r.section(b"IDLE", IDLE_VERSION)?)?;
    } else {
        cpu.os_idles = false;
    }
    // A state from before RC has none waiting to come back.
    if r.next_is(b"RC  ") {
        cpu.rc_resume.load(&mut r.section(b"RC  ", RC_VERSION)?)?;
    } else {
        cpu.rc_resume = None;
    }
    // A state from before the shell noted its program has none noted.
    if r.next_is(b"PROG") {
        cpu.shell_program
            .load(&mut r.section(b"PROG", PROG_VERSION)?)?;
    } else {
        cpu.shell_program = 0;
    }
    // A state from before the shell's CR LFs followed COMMAND.COM's prints
    // none before the next prompt.
    if r.next_is(b"CRLF") {
        cpu.batch
            .crlf
            .load(&mut r.section_of(b"CRLF", &CRLF_LOADS)?)?;
    } else {
        cpu.batch.crlf = Default::default();
    }
    // A state from before the console took ANSI.SYS's sequences writes in
    // light grey.
    if r.next_is(b"ANSI") {
        cpu.ansi.load(&mut r.section(b"ANSI", ANSI_VERSION)?)?;
    } else {
        cpu.ansi = Default::default();
    }
    if r.next_is(owners::TAG) {
        owners::skip(&mut r)?;
    }
    // In a state of this session the player is still at the prompt, and in
    // any other a program may have run.
    let foreign = cpu.bus.disk.foreign_state;
    match owners.filter(|owners| owners.has_our_prompt(foreign)) {
        Some(owners) => {
            cpu.guest_ran = owners.guest_ran;
            cpu.actor = match owners.guest_acts {
                true => crate::host_guard::Actor::Guest,
                false => crate::host_guard::Actor::Host,
            };
        }
        None => cpu.guest_runs(),
    }
    // Less than a section's header left: a state cut short.
    if !r.is_empty() && r.take(10).is_err() {
        return Err(super::StateError::Truncated);
    }
    Ok(lost)
}

/// Whether `RUST_DOS_STATE_CHAOS` is set (to anything but 0): then every
/// batch starts by saving the machine and loading it back (`reload`), so
/// that the tests, run so, fail where a device saves or loads its state
/// wrongly, a cache isn't worked out again after a load, or open files
/// don't open again as they were. (Fields left out of a state stay as they
/// are in a reload; the tests that load into a fresh machine find those.)
pub fn chaos() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUST_DOS_STATE_CHAOS").is_some_and(|v| v != "0"))
}

/// Save the machine and load the state back into it. The FM chip and the
/// MIDI synthesizer, which a state can't hold, go on as they were, as does
/// the sound rendered so far: a load into the machine that saved changes
/// nothing else a program would notice.
pub fn reload(cpu: &mut Cpu) {
    let state = save(cpu);
    load_sections(cpu, &state).expect("a machine loads the state it saved");
    cpu.forget_caches();
    cpu.bus.after_reload();
}

#[cfg(test)]
mod tests {
    use super::super::owners::as_another_session;
    use super::*;
    use std::path::Path;

    #[test]
    fn whether_the_system_idles_goes_into_the_state() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.os_idles = true;
        let (state, parts) = save_parts(&cpu);
        cpu.os_idles = false;
        load(&mut cpu, &state).unwrap();
        assert!(cpu.os_idles);
        // A state from before the section (the last then) has none seen.
        let idle = parts.iter().find(|(name, _)| name == "IDLE").expect("the section").1.clone();
        let rc = parts.iter().find(|(name, _)| name == "RC").expect("RC's section").1.clone();
        assert_eq!(idle.end, rc.start);
        load(&mut cpu, &state[..idle.start]).unwrap();
        assert!(!cpu.os_idles);
    }

    /// The stack the machines below get, a quarter of a test thread's.
    const SMALL_STACK: usize = 512 << 10;

    /// A machine booted from a hard disk image whose boot sector waits
    /// for a key, with nothing else on it.
    fn booted() -> Box<Cpu> {
        use crate::diskimage::{DiskImage, SECTOR_SIZE};
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(1000);
        cpu.load_shell();
        let disk = DiskImage::blank_hard_disk("boot.img", 8 << 20, None).unwrap();
        let mut mbr = [0u8; SECTOR_SIZE];
        disk.read(0, &mut mbr).unwrap();
        // STI; XOR AH, AH; INT 16h; JMP $
        mbr[..7].copy_from_slice(&[0xFB, 0x30, 0xE4, 0xCD, 0x16, 0xEB, 0xFE]);
        disk.write(0, &mbr).unwrap();
        cpu.bus.mount_disk_image(2, disk, Default::default()).unwrap();
        crate::exec::run_command_line(&mut cpu, "BOOT -l C");
        for _ in 0..50 {
            let end = cpu.bus.clock.icount + 1000;
            cpu.bus.start_batch(end);
            crate::exec::run_batch(&mut cpu, &mut crate::exec::NoHook, false);
        }
        assert!(cpu.bus.boot.is_some(), "the image booted");
        cpu
    }

    /// Machines are made, booted, saved and loaded on a quarter of the
    /// stack a test thread has: with the machine moved by value (160 KB
    /// with its bus) a few kilobytes more in a device overflowed a
    /// 2 MB test thread doing this (#1196).
    #[test]
    fn machines_are_made_saved_and_loaded_on_a_small_stack() {
        std::thread::Builder::new()
            .stack_size(SMALL_STACK)
            .spawn(|| {
                use crate::savestate::disks;
                let dir = crate::test_dir::path("small-stack");
                let file = dir.join("booted.state");
                // A state of a booted system, with its disk beside it, loaded
                // into two other booted machines, as a front end loads a
                // slot.
                let first = booted();
                let state = save(&first);
                disks::save_copies(&first, &file).unwrap();
                let mut second = booted();
                let mut third = booted();
                for cpu in [&mut second, &mut third] {
                    disks::offer_copies(cpu, &file);
                    let loaded = load(cpu, &state);
                    disks::withdraw(cpu);
                    loaded.unwrap();
                    assert!(cpu.bus.boot.is_some());
                }
                drop((first, second, third));
                let _ = std::fs::remove_dir_all(&dir);
            })
            .unwrap()
            .join()
            // An overflow aborts the test binary instead of failing here.
            .expect("the machines ran");
    }

    /// A front end's state that can't be mounted leaves the machine as it
    /// was, though the machine has a drive that a state couldn't mount.
    #[test]
    fn a_refused_state_leaves_the_machine_its_own_drives() {
        let dir = crate::test_dir::path("refused-state");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["c", "mine", "other"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let machine = |folder: &str| {
            let mut cpu = Cpu::new(dir.join("c"));
            let options = crate::disk::MountOptions::default();
            cpu.bus.mount_drive(4, &dir.join(folder), options, false).unwrap();
            cpu
        };
        let state = as_another_session(|| save(&machine("other")));
        let mut cpu = machine("mine");
        // Mounted, but not the machine's to mount again.
        cpu.bus.disk.guard = Default::default();
        cpu.bus.disk.foreign_state = true;
        assert!(load(&mut cpu, &state).is_err());
        let drive = cpu.bus.disk.drive_info(4).unwrap().mount.unwrap();
        assert!(drive.path.ends_with("mine"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// After each load, refused or not, the machine has the rights of the
    /// drives that are mounted then.
    #[test]
    fn a_load_leaves_the_rights_of_the_drives() {
        use crate::host_guard::Access;
        let dir = crate::test_dir::path("refused-rights");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["c/sub", "mine", "other", "gone"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let machine = |folders: &[&str]| {
            let mut cpu = Cpu::new(dir.join("c"));
            for (drive, folder) in (4..).zip(folders) {
                let options = crate::disk::MountOptions::default();
                cpu.bus.mount_drive(drive, &dir.join(folder), options, false).unwrap();
            }
            cpu
        };
        let state = save(&machine(&["other", "gone"]));
        std::fs::remove_dir_all(dir.join("gone")).unwrap();
        let mut cpu = machine(&["mine"]);
        let rights = |cpu: &Cpu| {
            let write = |folder: &&str| {
                cpu.bus.disk.guard.access(&dir.join(folder)) == Some(Access::Write)
            };
            ["c", "mine", "other"].into_iter().filter(write).collect::<Vec<_>>()
        };
        // Refused before it comes to a drive, after one, and again.
        load(&mut cpu, &state[..state.len() / 50]).unwrap_err();
        assert_eq!(rights(&cpu), ["c", "mine"]);
        for _ in 0..2 {
            load(&mut cpu, &state).unwrap_err();
            assert_eq!(rights(&cpu), ["c", "mine"]);
        }
        // One that loads: the rights go with the drives, and come back with
        // them as the player rewinds.
        let mine = save(&cpu);
        load(&mut cpu, &save(&machine(&["other"]))).unwrap();
        assert_eq!(rights(&cpu), ["c", "other"]);
        load(&mut cpu, &state).unwrap_err();
        assert_eq!(rights(&cpu), ["c", "other"]);
        load(&mut cpu, &mine).unwrap();
        assert_eq!(rights(&cpu), ["c", "mine"]);
        // A libretro frontend's: a folder in one the machine has, then one
        // that it hasn't, whether or not a drive was replaced before.
        for (folders, loads) in [
            (&["c/sub"][..], true),
            (&["other"], false),
            (&["c", "other"], false),
        ] {
            let state = as_another_session(|| save(&machine(folders)));
            cpu.bus.disk.foreign_state = true;
            assert_eq!(load(&mut cpu, &state).is_ok(), loads, "{folders:?}");
            assert_eq!(rights(&cpu), ["c"], "{folders:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The drive of the floppies below, which have no DOS file system.
    const UNIT_0: u8 = crate::disk::numbered_drive(0);

    /// The bytes of a 360 KB booter disk full of `byte`, whose boot sector
    /// waits for a key.
    fn booter(byte: u8) -> Vec<u8> {
        let mut bytes = vec![byte; 368_640];
        // STI; XOR AH, AH; INT 16h; JMP $
        bytes[..7].copy_from_slice(&[0xFB, 0x30, 0xE4, 0xCD, 0x16, 0xEB, 0xFE]);
        bytes[510..512].copy_from_slice(&[0x55, 0xAA]);
        bytes
    }

    /// A machine booted from the first of the floppies at `paths`.
    fn booted_from(paths: &[&Path], opts: crate::disk::MountOptions) -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(1000);
        cpu.load_shell();
        let more_images = paths[1..].iter().map(|path| path.to_path_buf()).collect();
        let opts = crate::disk::MountOptions { more_images, ..opts };
        cpu.bus.mount_drive(UNIT_0, paths[0], opts, false).unwrap();
        crate::exec::run_command_line(&mut cpu, "BOOT -l A");
        for _ in 0..50 {
            let end = cpu.bus.clock.icount + 1000;
            cpu.bus.start_batch(end);
            crate::exec::run_batch(&mut cpu, &mut crate::exec::NoHook, false);
        }
        assert!(cpu.bus.boot.is_some(), "the image booted");
        cpu
    }

    /// Load `state` with the disks beside `file`, as a slot is.
    fn load_with_disks(cpu: &mut Cpu, state: &[u8], file: &Path) -> Result<()> {
        crate::savestate::disks::offer_copies(cpu, file);
        let loaded = load(cpu, state);
        crate::savestate::disks::withdraw(cpu);
        loaded
    }

    /// Sector 100 of the disk that is in the drive.
    fn sector(cpu: &Cpu) -> u8 {
        let mut sector = [0u8; 512];
        cpu.bus.disk.bios_image(UNIT_0).unwrap().read(100, &mut sector).unwrap();
        sector[0]
    }

    /// Write sector 100 of the disk that is in the drive.
    fn write_sector(cpu: &Cpu, byte: u8) {
        cpu.bus.disk.bios_image(UNIT_0).unwrap().write(100, &[byte; 512]).unwrap();
    }

    /// The copy of a floppy that a state has goes back into that floppy's
    /// image only: with another in the drive, alone or in a list, the load
    /// is refused, and no image on the host changes. A copy of the image
    /// takes it, as the image was mounted or as the state has it.
    #[test]
    fn a_states_floppy_goes_only_into_its_own_image() {
        let dir = crate::test_dir::path("state-floppies");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("slot.state");
        let [one, two, copy, saved] =
            ["disk1.img", "disk2.img", "copy.img", "saved.img"].map(|name| dir.join(name));
        std::fs::write(&one, booter(1)).unwrap();
        for image in [&two, &copy] {
            std::fs::write(image, booter(2)).unwrap();
        }
        let on_host = |image: &Path| std::fs::read(image).unwrap()[100 * 512];
        let opts = crate::disk::MountOptions::default;

        // Saved with disk 2 in, after a change.
        let mut first = booted_from(&[&one, &two], opts());
        first.bus.disk.select_image(UNIT_0, 1).unwrap();
        first.bus.disk.keep_journals(true);
        write_sector(&first, 0xA2);
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        std::fs::copy(&two, &saved).unwrap();
        write_sector(&first, 0xA3);
        drop(first);

        // A new run that has only disk 1.
        let mut other = booted_from(&[&one], opts());
        let refused = load_with_disks(&mut other, &state, &file).unwrap_err().to_string();
        assert!(refused.contains("disk1.img") && refused.contains("disk2.img"), "{refused}");
        assert_eq!((on_host(&one), on_host(&two), sector(&other)), (1, 0xA3, 1));
        drop(other);

        // Nor is a third disk that is where disk 2 was. The machine goes on
        // with the disk it had in, and with what it wrote to it.
        let three = dir.join("disk3.img");
        std::fs::write(&three, booter(3)).unwrap();
        let mut list = booted_from(&[&one, &three], opts());
        write_sector(&list, 0xC1);
        load_with_disks(&mut list, &state, &file).unwrap_err();
        assert_eq!(list.bus.disk.images(UNIT_0).unwrap().1, 0);
        assert_eq!((on_host(&one), on_host(&three), sector(&list)), (0xC1, 3, 0xC1));
        // Loading goes on working.
        let own = save(&list);
        write_sector(&list, 0xC2);
        load(&mut list, &own).unwrap();
        assert_eq!(on_host(&one), 0xC1);
        drop(list);
        std::fs::write(&one, booter(1)).unwrap();

        // The images in the other order: disk 2 is found, and goes back.
        let mut turned = booted_from(&[&two, &one], opts());
        load_with_disks(&mut turned, &state, &file).unwrap();
        assert_eq!(turned.bus.disk.images(UNIT_0).unwrap().1, 0);
        assert_eq!((on_host(&one), on_host(&two), sector(&turned)), (1, 0xA2, 0xA2));
        drop(turned);

        // A copy of disk 2 as it was mounted, maybe the player's clean one:
        // only once disk 2 itself isn't there any more.
        let mut moved = booted_from(&[&copy], opts());
        load_with_disks(&mut moved, &state, &file).unwrap_err();
        assert_eq!((on_host(&copy), sector(&moved)), (2, 2));
        std::fs::rename(&two, dir.join("away.img")).unwrap();
        load_with_disks(&mut moved, &state, &file).unwrap();
        assert_eq!((on_host(&copy), sector(&moved)), (0xA2, 0xA2));
        // One as the state has it isn't written to.
        let time = || std::fs::metadata(&saved).unwrap().modified().unwrap();
        let before = time();
        let mut same = booted_from(&[&saved], opts());
        load_with_disks(&mut same, &state, &file).unwrap();
        assert_eq!((time(), sector(&same)), (before, 0xA2));
        drop((moved, same));

        // Any image takes it with its changes in a new delta file, and
        // stays as it is. Once the file has changes, they are kept.
        let scratch = || crate::disk::MountOptions { overlay: Some(dir.join("scratch")), ..opts() };
        let mut over = booted_from(&[&three], scratch());
        load_with_disks(&mut over, &state, &file).unwrap();
        assert_eq!((on_host(&three), sector(&over)), (3, 0xA2));
        write_sector(&over, 0xD1);
        drop(over);
        let mut over = booted_from(&[&three], scratch());
        load_with_disks(&mut over, &state, &file).unwrap_err();
        assert_eq!(sector(&over), 0xD1);
        drop(over);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A load that is refused after it changed other drives puts them back
    /// as they were: a folder that the system has as a disk, with what was
    /// written to it, and an image that the state has in another drive.
    #[test]
    fn a_refused_load_puts_the_drives_back() {
        use crate::disk::{DriveKind, MountOptions};
        let dir = crate::test_dir::path("refused-load");
        std::fs::create_dir_all(dir.join("shared")).unwrap();
        std::fs::write(dir.join("shared/README.TXT"), b"shared").unwrap();
        let file = dir.join("slot.state");
        let [one, two, disc] = ["disk1.img", "disk2.img", "game.img"].map(|name| dir.join(name));
        std::fs::write(&one, booter(1)).unwrap();
        std::fs::write(&two, booter(2)).unwrap();
        crate::diskimage::DiskImage::blank_hard_disk("game.img", 8 << 20, None)
            .unwrap()
            .copy_to(&disc)
            .unwrap();
        let hard_disk = || MountOptions { kind: DriveKind::HardDisk, ..Default::default() };

        // The state has the image in F:, and no E:.
        let mut first = booted_from(&[&two], Default::default());
        first.bus.mount_drive(5, &disc, hard_disk(), false).unwrap();
        write_sector(&first, 0xA2);
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        drop(first);

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_cycles_per_ms(1000);
        cpu.load_shell();
        cpu.bus.mount_drive(3, &dir.join("shared"), hard_disk(), false).unwrap();
        cpu.bus.mount_drive(4, &disc, hard_disk(), false).unwrap();
        cpu.bus.mount_drive(UNIT_0, &one, Default::default(), false).unwrap();
        crate::exec::run_command_line(&mut cpu, "BOOT -l A");
        assert!(cpu.bus.boot.is_some(), "the image booted");
        let shared = cpu.bus.disk.bios_image(3).expect("the folder is a disk");
        shared.write(200, &[0xE1; 512]).unwrap();
        load_with_disks(&mut cpu, &state, &file).unwrap_err();
        let now = cpu.bus.disk.bios_image(3).unwrap();
        assert!(std::rc::Rc::ptr_eq(&shared, &now));
        let mut sector = [0u8; 512];
        now.read(200, &mut sector).unwrap();
        assert_eq!(sector, [0xE1; 512]);
        assert!(cpu.bus.disk.images(4).is_some() && cpu.bus.disk.images(5).is_none());
        drop((shared, now, cpu));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A refused load leaves no disk made of a folder that the system
    /// doesn't have as one, though the state's did.
    #[test]
    fn a_refused_load_leaves_a_folder_a_folder() {
        let dir = crate::test_dir::path("refused-folder");
        std::fs::create_dir_all(dir.join("shared")).unwrap();
        std::fs::write(dir.join("shared/README.TXT"), b"shared").unwrap();
        let file = dir.join("slot.state");
        let [one, two] = ["disk1.img", "disk2.img"].map(|name| dir.join(name));
        std::fs::write(&one, booter(1)).unwrap();
        std::fs::write(&two, booter(2)).unwrap();
        let folder = |cpu: &mut Cpu| {
            let kind = crate::disk::DriveKind::HardDisk;
            let opts = crate::disk::MountOptions { kind, ..Default::default() };
            cpu.bus.mount_drive(3, &dir.join("shared"), opts, false).unwrap();
        };
        let mut first = Cpu::new(std::path::PathBuf::from("."));
        first.bus.set_cycles_per_ms(1000);
        first.load_shell();
        folder(&mut first);
        first.bus.mount_drive(UNIT_0, &two, Default::default(), false).unwrap();
        crate::exec::run_command_line(&mut first, "BOOT -l A");
        assert!(first.bus.disk.bios_image(3).is_some(), "the folder is a disk");
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        drop(first);

        let mut cpu = booted_from(&[&one], Default::default());
        folder(&mut cpu);
        assert!(cpu.bus.disk.bios_image(3).is_none());
        load_with_disks(&mut cpu, &state, &file).unwrap_err();
        assert!(cpu.bus.disk.bios_image(3).is_none());
        drop(cpu);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A state of a write-protected disk doesn't replace what was written
    /// to its image since.
    #[test]
    fn a_state_of_a_write_protected_disk_replaces_nothing() {
        let dir = crate::test_dir::path("state-protected");
        std::fs::create_dir_all(&dir).unwrap();
        let (file, image) = (dir.join("slot.state"), dir.join("disk.img"));
        std::fs::write(&image, booter(1)).unwrap();
        let opts = |read_only| crate::disk::MountOptions { read_only, ..Default::default() };
        let first = booted_from(&[&image], opts(true));
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        drop(first);
        let mut cpu = booted_from(&[&image], opts(false));
        load_with_disks(&mut cpu, &state, &file).unwrap();
        write_sector(&cpu, 0xD1);
        drop(cpu);
        let mut cpu = booted_from(&[&image], opts(false));
        load_with_disks(&mut cpu, &state, &file).unwrap_err();
        assert_eq!(sector(&cpu), 0xD1);
        drop(cpu);

        // Nor in its delta file, which has a number from a state before.
        let boot = |read_only| {
            let overlay = Some(dir.join("saves"));
            booted_from(&[&image], crate::disk::MountOptions { overlay, ..opts(read_only) })
        };
        crate::savestate::disks::delete_copies(&file);
        let first = boot(false);
        write_sector(&first, 0xD2);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        drop(first);
        let first = boot(true);
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        drop(first);
        // It comes back where the disk is as it was.
        let mut cpu = boot(true);
        load_with_disks(&mut cpu, &state, &file).unwrap();
        assert_eq!(sector(&cpu), 0xD2);
        drop(cpu);
        write_sector(&boot(false), 0xD3);
        let mut cpu = boot(true);
        load_with_disks(&mut cpu, &state, &file).unwrap_err();
        assert_eq!(sector(&cpu), 0xD3);
        drop(cpu);
        let mut cpu = boot(false);
        load_with_disks(&mut cpu, &state, &file).unwrap_err();
        assert_eq!(sector(&cpu), 0xD3);
        drop(cpu);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two setups over one image, each with its own overlay folder: a state
    /// of the first doesn't replace what the second changed. The first's
    /// folder takes its state again after it was moved, and the second
    /// doesn't, though it was moved in the same way.
    #[test]
    fn a_state_doesnt_replace_another_setups_changes() {
        let dir = crate::test_dir::path("state-setups");
        std::fs::create_dir_all(dir.join("games")).unwrap();
        let file = dir.join("slot.state");
        std::fs::write(dir.join("games/base.img"), booter(1)).unwrap();
        let boot = |games: &str, saves: &str| {
            let games = dir.join(games);
            let overlay = Some(games.join(saves));
            let opts = crate::disk::MountOptions { overlay, ..Default::default() };
            booted_from(&[&games.join("base.img")], opts)
        };
        let first = boot("games", "one");
        write_sector(&first, 0xC1);
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        write_sector(&first, 0xC2);
        drop(first);
        let second = boot("games", "two");
        write_sector(&second, 0xC3);
        drop(second);

        let two = dir.join("games/two/base.img.rdelta");
        let before = std::fs::read(&two).unwrap();
        let mut second = boot("games", "two");
        let refused = load_with_disks(&mut second, &state, &file).unwrap_err().to_string();
        assert!(refused.contains("one") && refused.contains("two"), "{refused}");
        assert_eq!(sector(&second), 0xC3);
        drop(second);
        assert_eq!(std::fs::read(&two).unwrap(), before);

        std::fs::rename(dir.join("games"), dir.join("moved")).unwrap();
        let mut second = boot("moved", "two");
        load_with_disks(&mut second, &state, &file).unwrap_err();
        assert_eq!(sector(&second), 0xC3);
        drop(second);
        // As in a folder that was renamed too.
        std::fs::rename(dir.join("moved/one"), dir.join("moved/other")).unwrap();
        for saves in ["other", "new"] {
            let mut cpu = boot("moved", saves);
            load_with_disks(&mut cpu, &state, &file).unwrap();
            assert_eq!(sector(&cpu), 0xC1);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two images of one name in a drive's list share a delta file: the
    /// state's is taken, and the file isn't set aside as another disk's.
    #[test]
    fn a_state_finds_its_image_among_two_of_one_name() {
        let dir = crate::test_dir::path("state-namesakes");
        let images = ["one", "two"].map(|sub| dir.join(sub).join("disk.img"));
        for (n, image) in images.iter().enumerate() {
            std::fs::create_dir_all(image.parent().unwrap()).unwrap();
            std::fs::write(image, booter(n as u8 + 1)).unwrap();
        }
        let overlay = Some(dir.join("saves"));
        let opts = crate::disk::MountOptions { overlay, ..Default::default() };
        let mut cpu = booted_from(&[&images[0], &images[1]], opts);
        cpu.bus.disk.select_image(UNIT_0, 1).unwrap();
        cpu.bus.disk.keep_journals(true);
        write_sector(&cpu, 0xC1);
        let file = dir.join("slot.state");
        let state = save(&cpu);
        crate::savestate::disks::save_copies(&cpu, &file).unwrap();
        write_sector(&cpu, 0xC2);
        load_with_disks(&mut cpu, &state, &file).unwrap();
        assert_eq!(sector(&cpu), 0xC1);
        assert_eq!(std::fs::read_dir(dir.join("saves")).unwrap().count(), 1);
        drop(cpu);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A setup whose delta file another run made in the meantime doesn't
    /// count as one without changes, for a state that has none either.
    #[test]
    fn a_state_doesnt_replace_what_another_run_wrote() {
        let dir = crate::test_dir::path("state-runs");
        std::fs::create_dir_all(&dir).unwrap();
        let (file, image) = (dir.join("slot.state"), dir.join("base.img"));
        std::fs::write(&image, booter(1)).unwrap();
        let boot = |saves: &str| {
            let overlay = Some(dir.join(saves));
            booted_from(&[&image], crate::disk::MountOptions { overlay, ..Default::default() })
        };
        let first = boot("one");
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        drop(first);
        let mut cpu = boot("two");
        write_sector(&boot("two"), 0xC3);
        load_with_disks(&mut cpu, &state, &file).unwrap_err();
        drop(cpu);
        assert_eq!(sector(&boot("two")), 0xC3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A floppy whose changes go to an overlay folder comes back with a
    /// state in a new run, from a file and from an archive, and neither is
    /// written to.
    #[test]
    fn a_floppy_under_an_overlay_comes_back_with_a_state() {
        let dir = crate::test_dir::path("state-floppy-overlay");
        std::fs::create_dir_all(&dir).unwrap();
        let bytes = booter(1);
        let zip = crate::archive::zip::tests::zip(&[("GAME.IMG", &bytes, true)]);
        for (name, bytes) in [("game.img", &bytes), ("game.zip", &zip)] {
            let (image, file) = (dir.join(name), dir.join(name).with_extension("state"));
            std::fs::write(&image, bytes).unwrap();
            let overlay = Some(dir.join(format!("{name}-saves")));
            let opts = || {
                let overlay = overlay.clone();
                crate::disk::MountOptions { overlay, ..Default::default() }
            };
            let first = booted_from(&[&image], opts());
            write_sector(&first, 0xB1);
            let state = save(&first);
            crate::savestate::disks::save_copies(&first, &file).unwrap();
            write_sector(&first, 0xB2);
            drop(first);
            let mut second = booted_from(&[&image], opts());
            assert_eq!(sector(&second), 0xB2);
            load_with_disks(&mut second, &state, &file).unwrap();
            assert_eq!(sector(&second), 0xB1);
            drop(second);
            assert_eq!(&std::fs::read(&image).unwrap(), bytes);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A booted game's second floppy, which joined the first in its drive,
    /// goes back into its own image with a state in a run that has only the
    /// first. The first joins it there as well.
    #[test]
    fn a_floppy_that_joined_a_booted_one_goes_back_into_its_own_image() {
        let dir = crate::test_dir::path("joined-floppies");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("slot.state");
        let images = ["disk1.img", "disk2.img"].map(|name| dir.join(name));
        for (image, byte) in images.iter().zip([1u8, 2]) {
            std::fs::write(image, booter(byte)).unwrap();
        }
        let on_host = |image: usize| std::fs::read(&images[image]).unwrap()[100 * 512];
        let mut first = booted_from(&[&images[0]], Default::default());
        first.bus.disk.set_images(UNIT_0, &images).unwrap();
        first.bus.disk.select_image(UNIT_0, 1).unwrap();
        first.bus.disk.keep_journals(true);
        write_sector(&first, 0xA2);
        let state = save(&first);
        crate::savestate::disks::save_copies(&first, &file).unwrap();
        write_sector(&first, 0xA3);
        drop(first);

        let mut second = booted_from(&[&images[0]], Default::default());
        load_with_disks(&mut second, &state, &file).unwrap();
        assert_eq!((on_host(0), on_host(1)), (1, 0xA2));
        let (listed, at) = second.bus.disk.images(UNIT_0).unwrap();
        assert_eq!((listed.len(), at), (2, 1));
        drop(second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_state_without_rc_has_none_to_come_back() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.rc_resume = Some(Default::default());
        let (state, parts) = save_parts(&cpu);
        cpu.rc_resume = None;
        load(&mut cpu, &state).unwrap();
        assert!(cpu.rc_resume.is_some());
        let rc = parts.iter().find(|(name, _)| name == "RC").expect("the section").1.clone();
        load(&mut cpu, &state[..rc.start]).unwrap();
        assert!(cpu.rc_resume.is_none());
    }

    #[test]
    fn a_state_keeps_the_program_the_shell_started() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.shell_program = 0x1234;
        let (state, parts) = save_parts(&cpu);
        cpu.shell_program = 0;
        load(&mut cpu, &state).unwrap();
        assert_eq!(cpu.shell_program, 0x1234);
        let found = parts.iter().find(|(name, _)| name == "PROG");
        let program = found.expect("the section").1.clone();
        load(&mut cpu, &state[..program.start]).unwrap();
        assert_eq!(cpu.shell_program, 0);
    }

    #[test]
    fn a_state_keeps_whether_the_prompt_comes_after_a_cr_lf() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.batch.crlf.command_ran = true;
        *cpu.batch.crlf.reloaded = true;
        *cpu.batch.crlf.transient = Some(0x94C6);
        let (state, parts) = save_parts(&cpu);
        cpu.batch.crlf = Default::default();
        load(&mut cpu, &state).unwrap();
        assert!(cpu.batch.crlf.command_ran);
        assert!(*cpu.batch.crlf.reloaded);
        assert_eq!(*cpu.batch.crlf.transient, Some(0x94C6));
        // A state from before the section (the last then) has none.
        let section = |name: &str| {
            let found = parts.iter().find(|(n, _)| n == name);
            found.expect("the section").1.clone()
        };
        let crlf = section("CRLF");
        assert_eq!(crlf.end, section("ANSI").start);
        load(&mut cpu, &state[..crlf.start]).unwrap();
        assert!(!cpu.batch.crlf.command_ran);
    }

    #[test]
    fn a_state_keeps_the_console_s_colours() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.ansi.attr = 0x1E;
        let (state, parts) = save_parts(&cpu);
        cpu.ansi = Default::default();
        load(&mut cpu, &state).unwrap();
        assert_eq!(cpu.ansi.attr, 0x1E);
        // A state from before the section has none, nor what came later.
        let section = |tag: &str| {
            let found = parts.iter().find(|(name, _)| name == tag);
            found.expect("the section").1.clone()
        };
        let ansi = section("ANSI");
        assert_eq!(ansi.end, section("OWNS").start);
        load(&mut cpu, &state[..ansi.start]).unwrap();
        assert_eq!(cpu.ansi.attr, 0x07);
    }
}
