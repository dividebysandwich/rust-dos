//! The PATCHONCE command: it runs a patch of a game the first time only.
//! A configuration's `patch=` lines make these commands (launch.rs):
//!
//! ```text
//! PATCHONCE C:\GAME\GAME.EXE
//! PATCHONCE C:\GAME\GAME.EXE D:\PATCH1.EXE
//! PATCHONCE C:\GAME\GAME.EXE D:\PATCH2.EXE /S
//! ```
//!
//! The patches that were started stand in a text file beside the game's
//! program (`LIST`), read and written as DOS files are, so it works the
//! same on a folder, a disk image and an overlay, in every front end:
//!
//! ```text
//! GAME.EXE: D:\PATCH1.EXE
//! GAME.EXE: D:\PATCH2.EXE /S
//! ```
//!
//! The file goes with the game's folder: a game installed again into an
//! emptied folder gets its patches again. Where an uninstaller leaves the
//! file behind, the command without a patch, before the installer, takes
//! out the lines of the programs that are gone. Several configurations can
//! start programs in one folder (QUAKE.EXE and GLQUAKE.EXE): a patch that
//! ran for one of them doesn't run for another, and one whose program
//! isn't there yet leaves the lines of the others.
//!
//! A patch is noted before it starts. One that restarts the machine would
//! otherwise run again after each restart, without end. The note goes
//! again if the patch can't be loaded, as nothing of it ran.

use crate::command::{ShellCommand, WHITESPACE, first_quoted_word_in, unquote};
use crate::cpu::Cpu;
use crate::disk::DiskController;
use crate::launch;
use crate::video::print_string;

/// The file that lists the patches that were started, in the folder of
/// the game's program.
pub const LIST: &str = "RDPATCH.TXT";

/// The start of `LIST`, by which it is known from a file of the game's.
const OURS: &str = "rust-dos wrote this file.";

/// `LIST` before its first patch. No line of it reads as a patch's
/// (`noted`).
const HEADER: &str = "rust-dos wrote this file. It lists the patches that rust-dos started for\r\n\
the game in this folder, from the patch= lines in its configuration's\r\n\
[launch] section, each after the name of the game's program. Each of\r\n\
them runs once. To run one again, delete its line below. To run all of\r\n\
them again, delete this file.\r\n\
\r\n";

const HELP: &str = "Runs a patch of a game the first time only.\r\n\
\r\n\
PATCHONCE game [patch [arguments]]\r\n\
\r\n\
\x20 game   the game's program, such as C:\\GAME\\GAME.EXE\r\n\
\x20 patch  the patch's program, such as D:\\PATCH.EXE\r\n\
\r\n\
Nothing runs while the game's program isn't there. The patches that ran\r\n\
are listed in RDPATCH.TXT in the game's folder: to run one again, delete\r\n\
its line there. Without a patch, the game's patches are taken off the\r\n\
list if its program is gone. The patch= lines of [launch] make these\r\n\
commands.\r\n";

pub struct PatchOnceCommand;

impl ShellCommand for PatchOnceCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let (game, rest) = first_quoted_word_in(args, WHITESPACE);
        let (patch, args) = first_quoted_word_in(rest, WHITESPACE);
        if game.is_empty() || game == "/?" {
            return print_string(cpu, HELP);
        }
        let paths = launch::dos_path(&unquote(game)).and_then(|game| {
            let patch = (!patch.is_empty()).then(|| launch::dos_path(&unquote(patch)));
            Ok((game, patch.transpose()?))
        });
        let result = match paths {
            Ok((game, None)) => forget(cpu, &game),
            Ok((game, Some(patch))) => run(cpu, &game, &patch, args.trim()),
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            cpu.bus.log_string(&format!("[LAUNCH] {}", e));
            print_string(cpu, &format!("{}\r\n", e));
        }
    }
}

/// What the file `LIST` of a game holds.
enum List {
    None,
    /// The patches that were started, under the header.
    Ours(String),
    /// Something that rust-dos didn't write.
    Other,
}

/// Run `call` on the machine's drives as it finds names: with long names
/// for `long`, which a path such as `C:\Program Files\Game` takes on a
/// disk image.
fn on_disk<R>(cpu: &mut Cpu, long: bool, call: impl FnOnce(&mut DiskController) -> R) -> R {
    match long {
        true => cpu.bus.disk.long_name_call(call),
        false => call(&mut cpu.bus.disk),
    }
}

/// The file `name` beside the program `game`, a full DOS path.
fn beside(game: &str, name: &str) -> String {
    let (drive, folder, _) = launch::split(game);
    format!("{}{}\\{}", drive, folder.trim_end_matches('\\'), name)
}

fn read_list(cpu: &mut Cpu, long: bool, path: &str) -> List {
    let data = on_disk(cpu, long, |disk| {
        disk.is_file(path)
            .then(|| disk.file_data(path)?.read().ok().map(|data| data.to_vec()))
    });
    match data {
        None => List::None,
        Some(data) => {
            let text = data.map(|data| crate::dosstr::from_bytes(&data));
            text.filter(|text| text.starts_with(OURS))
                .map_or(List::Other, List::Ours)
        }
    }
}

/// Make `list` the file `path`, or delete the file for None. Whether that
/// worked.
fn put_list(cpu: &mut Cpu, long: bool, path: &str, list: Option<&str>) -> bool {
    let data = list.map(crate::dosstr::to_bytes);
    let done = on_disk(cpu, long, |disk| match &data {
        Some(data) => disk.write_whole_file(path, data, None),
        None => disk.delete_file(path),
    });
    done.is_ok()
}

/// What a line of `LIST` says: the name of a program beside it, and the
/// patch that was started for that program. A file's name holds no colon,
/// so the first one ends it. None for a line of the header.
fn noted(line: &str) -> Option<(&str, &str)> {
    line.trim().split_once(": ")
}

/// How `game`'s program is found, by DOS names (false) or long ones
/// (true). None when it isn't there.
fn installed(cpu: &mut Cpu, game: &str) -> Option<bool> {
    [false, true]
        .into_iter()
        .find(|&long| on_disk(cpu, long, |disk| disk.is_file(game)))
}

/// Forget the patches of a game that is gone, so that they run again once
/// it is installed again: those noted for a program that isn't in its
/// folder any more. The others in the list ran for a program that still
/// has them.
fn forget(cpu: &mut Cpu, game: &str) -> Result<(), String> {
    if installed(cpu, game).is_some() {
        return Ok(());
    }
    let path = beside(game, LIST);
    let found = [false, true]
        .into_iter()
        .find_map(|long| match read_list(cpu, long, &path) {
            List::Ours(text) => Some((long, text)),
            List::None | List::Other => None,
        });
    let Some((long, text)) = found else {
        return Ok(());
    };
    let mut list = String::new();
    let (mut stay, mut gone) = (false, false);
    for line in text.lines() {
        if let Some((program, _)) = noted(line) {
            if installed(cpu, &beside(game, program)).is_none() {
                gone = true;
                continue;
            }
            stay = true;
        }
        list.push_str(line);
        list.push_str("\r\n");
    }
    if stay && !gone {
        return Ok(());
    }
    if !put_list(cpu, long, &path, stay.then_some(list.as_str())) {
        return Err(format!(
            "{} can't be changed, so {}'s patches don't run again",
            path, game
        ));
    }
    cpu.bus.log_string(&format!(
        "[LAUNCH] {} is gone: its patches are off {}",
        game, path
    ));
    Ok(())
}

/// Start `patch` with `args` from its own folder, unless it was started
/// before or `game` isn't installed. Why it doesn't run, when the player
/// has something to do about it: the list then stays as it was, so that
/// the patch runs at a later start.
fn run(cpu: &mut Cpu, game: &str, patch: &str, args: &str) -> Result<(), String> {
    let Some(long) = installed(cpu, game) else {
        cpu.bus.log_string(&format!(
            "[LAUNCH] {} isn't there: {} doesn't run",
            game, patch
        ));
        return Ok(());
    };
    let line = launch::Patch {
        program: patch.to_string(),
        args: (!args.is_empty()).then(|| args.to_string()),
    }
    .to_string();
    let path = beside(game, LIST);
    let had = match read_list(cpu, long, &path) {
        List::None => None,
        List::Ours(text) => {
            // In the same case, as `[launch]` compares its lines: `-a`
            // and `-A` can be two things to a patch.
            if text.lines().filter_map(noted).any(|(_, had)| had == line) {
                cpu.bus.log_string(&format!(
                    "[LAUNCH] Patch {} doesn't run again: it is in {}",
                    line, path
                ));
                return Ok(());
            }
            Some(text)
        }
        List::Other => {
            return Err(format!(
                "{} isn't rust-dos's list of patches, so {} doesn't run: rename that file",
                path, patch
            ));
        }
    };
    if installed(cpu, patch).is_none() {
        return Err(format!("{} isn't there, so this patch doesn't run", patch));
    }
    let mut list = had.clone().unwrap_or_else(|| HEADER.to_string());
    if !list.ends_with('\n') {
        list.push_str("\r\n");
    }
    let (_, _, program) = launch::split(game);
    list.push_str(&format!("{}: {}\r\n", program, line));
    if !put_list(cpu, long, &path, Some(&list)) {
        // A full disk has lost the old list, or keeps a part of the new.
        put_list(cpu, long, &path, had.as_deref());
        return Err(format!(
            "{} can't be written, so {} doesn't run",
            path, patch
        ));
    }
    cpu.bus
        .log_string(&format!("[LAUNCH] Patch {}, noted in {}", line, path));
    let [drive, folder, program] = launch::from_its_folder(patch);
    crate::exec::run_command_line(cpu, &drive);
    crate::exec::run_command_line(cpu, &folder);
    let tail = match args {
        "" => String::new(),
        args => format!(" {}", args),
    };
    if !crate::exec::call_program(cpu, &program, &tail) {
        put_list(cpu, long, &path, had.as_deref());
        return Err(format!(
            "{} can't be started, so this patch doesn't run",
            patch
        ));
    }
    Ok(())
}
