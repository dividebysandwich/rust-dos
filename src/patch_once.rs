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
//! same on a folder, a disk image and an overlay, in every front end. The
//! file goes with the game's folder: a game installed again into an
//! emptied folder gets its patches again. Where an uninstaller leaves the
//! file behind, the command without a patch, before the installer, takes
//! it away, as the game's program is gone.
//!
//! A patch is noted before it starts. One that restarts the machine would
//! otherwise run again after each restart, without end.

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

/// `LIST` before its first patch.
const HEADER: &str = "rust-dos wrote this file. It lists the patches that rust-dos started for\r\n\
this game, from the patch= lines in its configuration's [launch] section.\r\n\
Each of them runs once. To run one again, delete its line below. To run\r\n\
all of them again, delete this file.\r\n\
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
its line there. Without a patch, the list is deleted if the game's\r\n\
program is gone. The patch= lines of [launch] make these commands.\r\n";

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

/// `LIST` beside the program `game`, a full DOS path.
fn list_path(game: &str) -> String {
    let (drive, folder, _) = launch::split(game);
    format!("{}{}\\{}", drive, folder.trim_end_matches('\\'), LIST)
}

fn read_list(cpu: &mut Cpu, long: bool, path: &str) -> List {
    let data = on_disk(cpu, long, |disk| {
        disk.is_file(path).then(|| disk.file_data(path)?.read().ok().map(|data| data.to_vec()))
    });
    match data {
        None => List::None,
        Some(data) => {
            let text = data.map(|data| crate::dosstr::from_bytes(&data));
            text.filter(|text| text.starts_with(OURS)).map_or(List::Other, List::Ours)
        }
    }
}

/// How `game`'s program is found, by DOS names (false) or long ones
/// (true). None when it isn't there.
fn installed(cpu: &mut Cpu, game: &str) -> Option<bool> {
    [false, true].into_iter().find(|&long| on_disk(cpu, long, |disk| disk.is_file(game)))
}

/// Forget the patches of a game that is gone, so that they run again once
/// it is installed again.
fn forget(cpu: &mut Cpu, game: &str) -> Result<(), String> {
    if installed(cpu, game).is_some() {
        return Ok(());
    }
    let path = list_path(game);
    for long in [false, true] {
        if matches!(read_list(cpu, long, &path), List::Ours(_)) {
            return match on_disk(cpu, long, |disk| disk.delete_file(&path)) {
                Ok(()) => {
                    cpu.bus.log_string(&format!("[LAUNCH] {} is gone: {} deleted", game, path));
                    Ok(())
                }
                Err(_) => Err(format!("{} can't be deleted", path)),
            };
        }
    }
    Ok(())
}

/// Start `patch` with `args` from its own folder, unless it was started
/// before or `game` isn't installed. Why it doesn't run, when the player
/// has something to do about it.
fn run(cpu: &mut Cpu, game: &str, patch: &str, args: &str) -> Result<(), String> {
    let Some(long) = installed(cpu, game) else {
        cpu.bus.log_string(&format!("[LAUNCH] {} isn't there: {} doesn't run", game, patch));
        return Ok(());
    };
    let line = launch::Patch {
        program: patch.to_string(),
        args: (!args.is_empty()).then(|| args.to_string()),
    }
    .to_string();
    let path = list_path(game);
    let mut list = match read_list(cpu, long, &path) {
        List::None => HEADER.to_string(),
        List::Ours(text) if text.lines().any(|l| l.trim().eq_ignore_ascii_case(&line)) => {
            return Ok(());
        }
        List::Ours(text) => text,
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
    if !list.ends_with('\n') {
        list.push_str("\r\n");
    }
    list.push_str(&line);
    list.push_str("\r\n");
    let data = crate::dosstr::to_bytes(&list);
    if on_disk(cpu, long, |disk| disk.write_whole_file(&path, &data, None)).is_err() {
        return Err(format!("{} can't be written, so {} doesn't run", path, patch));
    }
    cpu.bus.log_string(&format!("[LAUNCH] Patch {}, noted in {}", line, path));
    let [drive, folder, program] = launch::from_its_folder(patch, args);
    crate::exec::run_command_line(cpu, &drive);
    crate::exec::run_command_line(cpu, &folder);
    // The almanac knows games, and a patch isn't one to ask it about.
    let (name, _) = crate::command::split_command(&program);
    cpu.almanac.cleared = crate::exec::find_program(cpu, name);
    crate::exec::run_command_line(cpu, &program);
    Ok(())
}
