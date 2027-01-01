//! How a program reads the first track's pregap of a CD whose image
//! doesn't keep it, with `cd_pregap=auto`.
//!
//! Most images leave the pregap out and don't say what the disc holds
//! there. The program that reads it does: it is the loader of SafeDisc,
//! which names its version in the program's file (`safedisc::Mark`). The
//! discs of the later versions hold data there, so zeros are a wrong
//! answer for them, and those sectors fail as ones a drive can't read.
//! Those of the earlier versions are taken to be empty there, which reads
//! as zeros, and so are every other program's.
//!
//! The answer belongs to the process that sends the command and not to
//! the drive or the disc, so it holds whichever drive the disc is in and
//! whenever it is changed, and another program gets its own. A process
//! whose file has no mark takes that of the nearest one that started it
//! and still runs, as a protection's helper does.

use crate::cdrom::image::MissingPregap;
use crate::cdrom::protection::safedisc::Mark;
use crate::cpu::Cpu;

/// A process that sent commands to a disc whose image lacks the pregap.
#[derive(Clone, Debug)]
pub(super) struct Reader {
    /// The program with the mark, or the process's own.
    name: String,
    mark: Option<Mark>,
    /// Whether the log has said what it gets.
    told: bool,
}

/// How many processes up from the one that reads are looked at.
const CHAIN: usize = 8;

/// How the sectors of a first pregap that the disc's image lacks read for
/// the running process.
pub(super) fn missing(cpu: &mut Cpu) -> MissingPregap {
    if super::process(cpu).cd_pregap.is_none() {
        let reader = reader(cpu);
        super::process(cpu).cd_pregap = Some(reader);
    }
    let mark = super::process(cpu).cd_pregap.as_ref().and_then(|r| r.mark);
    match mark.is_some_and(Mark::has_pregap_data) {
        true => MissingPregap::Unreadable,
        false => MissingPregap::Zeros,
    }
}

/// The mark the running process goes by, from its file or from that of
/// the nearest process that started it.
fn reader(cpu: &Cpu) -> Reader {
    let process = super::running(cpu).expect("a process runs");
    let mut reader = Reader {
        name: process.name.clone(),
        mark: None,
        told: false,
    };
    let mut next = Some(process);
    for _ in 0..CHAIN {
        let Some(process) = next else { break };
        let file = cpu
            .bus
            .disk
            .program_data(&process.path)
            .and_then(|data| data.read().ok());
        if let Some(mark) = file.and_then(|file| Mark::of(&file)) {
            reader.name = process.name.clone();
            reader.mark = Some(mark);
            break;
        }
        let parent = process.parent;
        next = cpu
            .bus
            .win32
            .processes
            .iter()
            .find(|p| parent != 0 && p.id == parent);
    }
    reader
}

/// Say once in the log what the running process, which read such a pregap
/// from the disc in `drive`, gets and why.
pub(super) fn log(cpu: &mut Cpu, drive: u8) {
    let Some(reader) = super::process(cpu).cd_pregap.as_mut().filter(|r| !r.told) else {
        return;
    };
    reader.told = true;
    let name = &reader.name;
    let why = match reader.mark {
        Some(mark) if mark.has_pregap_data() => format!(
            "{name} has {mark}, whose discs hold data there that this image lost, so those \
             sectors read as errors"
        ),
        Some(mark) => format!(
            "{name} has {mark}, whose discs are taken to be empty there, so those sectors \
             read as zeros"
        ),
        None => format!(
            "{name} has no mark of SafeDisc that tells what its disc holds there, so those \
             sectors read as zeros. If the program then crashes or asks for its disc, try \
             cd_pregap=unreadable"
        ),
    };
    let letter = crate::disk::drive_letter(drive);
    cpu.bus.log_string(&format!(
        "[CD] {letter}: the image doesn't keep the first track's pregap (cd_pregap=auto): {why}"
    ));
}
