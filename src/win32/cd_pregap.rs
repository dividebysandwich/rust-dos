//! How a program reads the first track's pregap of a CD whose image
//! doesn't keep it, with `cd_pregap=auto`.
//!
//! Most images leave the pregap out and don't say what the disc holds
//! there. With the real disc, a drive returns what is there, and neither
//! answer below stands for anything else than the sectors that the image
//! lost. The choice goes by the program that reads them: SafeDisc's loader
//! names its version in the program's file (`safedisc::Mark`), and the
//! module comment there says what is known of the versions' discs. For
//! those whose discs are taken to hold data, the sectors fail as ones a
//! drive can't read, since zeros would be wrong data. For the others, and
//! for every other program, they read as zeros.
//!
//! The answer belongs to the process that sends the command and not to
//! the drive or the disc, so it holds whichever drive the disc is in and
//! whenever it is changed, and another program gets its own.

use crate::cdrom::image::MissingPregap;
use crate::cdrom::protection::safedisc::Mark;
use crate::cpu::Cpu;

/// A process that sent commands to a disc whose image lacks the pregap.
#[derive(Clone, Debug)]
pub(super) struct Reader {
    /// The mark in its program's file.
    mark: Option<Mark>,
    /// Whether the log has said what it gets.
    told: bool,
}

/// How the sectors of a first pregap that the disc's image lacks read for
/// the running process.
pub(super) fn missing(cpu: &mut Cpu) -> MissingPregap {
    let mark = match &super::process(cpu).cd_pregap {
        Some(reader) => reader.mark,
        None => {
            let mark = mark(cpu);
            super::process(cpu).cd_pregap = Some(Reader { mark, told: false });
            mark
        }
    };
    match mark.is_some_and(Mark::has_pregap_data) {
        true => MissingPregap::Unreadable,
        false => MissingPregap::Zeros,
    }
}

/// The mark in the running process's file.
fn mark(cpu: &Cpu) -> Option<Mark> {
    let process = super::running(cpu)?;
    let file = cpu.bus.disk.program_data(&process.path)?.read().ok()?;
    Mark::of(&file)
}

/// Say once in the log what the running process, which read such a pregap
/// from the disc in `drive`, gets and why.
pub(super) fn log(cpu: &mut Cpu, drive: u8) {
    let process = super::process(cpu);
    let Some(reader) = process.cd_pregap.as_mut().filter(|r| !r.told) else {
        return;
    };
    reader.told = true;
    let name = &process.name;
    let why = match reader.mark {
        Some(mark) if mark.has_pregap_data() => format!(
            "{name} has {mark}, and discs of SafeDisc 2.80 and later are taken to hold data \
             there, which this image lost, so those sectors read as errors"
        ),
        Some(mark) => format!(
            "{name} has {mark}, and discs before SafeDisc 2.80 are taken to be empty there, so \
             those sectors read as zeros"
        ),
        None => format!(
            "{name} has no mark of SafeDisc, so those sectors read as zeros. If the program \
             then crashes or asks for its disc, try cd_pregap=unreadable"
        ),
    };
    let letter = crate::disk::drive_letter(drive);
    cpu.bus.log_string(&format!(
        "[CD] {letter}: the image doesn't keep the first track's pregap (cd_pregap=auto): {why}"
    ));
}
