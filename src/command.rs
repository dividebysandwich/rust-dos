use crate::cpu::Cpu;
use crate::host_guard::{Actor, OUTSIDE};
use crate::disk::{DRIVE_C, DriveKind, drive_letter, drive_name, parse_drive_prefix};
use crate::mount::{
    MOUNT_USAGE, MountCmd, MountSpec, PathContext, display_host_path, parse_dos_mount_tokens,
    tokenize,
};
use crate::video::{print_cp437, print_host_text, print_string};
use std::fmt::Write;

pub trait ShellCommand {
    /// `args` contains everything after the command name (e.g., "FILE.TXT" for "TYPE FILE.TXT")
    fn execute(&self, cpu: &mut Cpu, args: &str);
}

/// The built-in commands, by name.
static COMMANDS: &[(&str, &(dyn ShellCommand + Sync))] = &[
    ("DIR", &DirCommand),
    ("LS", &LsCommand),
    ("VER", &VerCommand),
    ("VERSION", &VerCommand),
    ("TYPE", &TypeCommand),
    ("CLS", &ClsCommand),
    ("EXIT", &ExitCommand),
    ("HISTORY", &crate::cmdline::history::HistoryCommand),
    ("CD", &CdCommand),
    ("CHDIR", &CdCommand),
    ("ECHO", &EchoCommand),
    ("REM", &RemCommand),
    ("GOTO", &GotoCommand),
    ("CALL", &CallCommand),
    ("SHIFT", &ShiftCommand),
    ("IF", &IfCommand),
    ("FOR", &ForCommand),
    ("PAUSE", &PauseCommand),
    ("VERIFY", &VerifyCommand),
    ("BREAK", &BreakCommand),
    ("CHOICE", &ChoiceCommand),
    ("PROMPT", &PromptCommand),
    ("COPY", &crate::file_commands::CopyCommand),
    ("DEL", &crate::file_commands::DelCommand),
    ("ERASE", &crate::file_commands::DelCommand),
    ("REN", &crate::file_commands::RenCommand),
    ("RENAME", &crate::file_commands::RenCommand),
    ("MD", &crate::file_commands::MdCommand),
    ("MKDIR", &crate::file_commands::MdCommand),
    ("RD", &crate::file_commands::RdCommand),
    ("RMDIR", &crate::file_commands::RdCommand),
    ("VOL", &crate::file_commands::VolCommand),
    ("KEYB", &KeybCommand),
    ("DATE", &crate::time_commands::DateCommand),
    ("TIME", &crate::time_commands::TimeCommand),
    ("MOUNT", &MountCommand),
    ("IMGMOUNT", &MountCommand),
    ("REMOUNT", &RemountCommand),
    ("SUBST", &SubstCommand),
    ("MAKEIMG", &crate::makeimg_command::MakeImgCommand),
    ("COMMIT", &crate::commit_command::CommitCommand),
    ("PATCHONCE", &crate::patch_once::PatchOnceCommand),
    ("SET", &SetCommand),
    ("PATH", &PathCommand),
    ("DOSCONFIG", &DosConfigCommand),
    ("LOADHIGH", &LoadHighCommand),
    ("LH", &LoadHighCommand),
    ("MIXER", &crate::mixer_command::MixerCommand),
    ("MEM", &crate::mem_command::MemCommand),
    ("BOOT", &crate::boot_command::BootCommand),
    ("LAN", &crate::lan_command::LanCommand),
    ("MORE", &crate::filter_commands::MoreCommand),
    ("EDIT", &crate::edit::EditCommand),
    ("RC", &crate::rc_command::RcCommand),
    ("FIND", &crate::filter_commands::FindCommand),
    ("SORT", &crate::filter_commands::SortCommand),
    ("AWEUTIL", &crate::aweutil::AweUtilCommand),
];

/// Where a command that stands for a program looks for a program of its
/// name first, which then runs instead.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProgramFirst {
    /// In the current directory only: DOSBox has the command as a
    /// program on Z:, the first directory of its PATH.
    Here,
    /// In the current directory and the PATH: MS-DOS has the command as a
    /// program in C:\DOS, which a normal install puts last on its PATH.
    OnPath,
}

/// The commands that stand for programs DOSBox has on Z: or MS-DOS in
/// C:\DOS, or Windows in C:\WINDOWS (WIN, PROGMAN) (`z_program`), and
/// where a program of their name comes first.
static Z_PROGRAMS: &[(&str, &(dyn ShellCommand + Sync), ProgramFirst)] = &[
    (
        "CONFIG",
        &crate::config_command::ConfigCommand,
        ProgramFirst::Here,
    ),
    (
        "MODE",
        &crate::mode_command::ModeCommand,
        ProgramFirst::OnPath,
    ),
    ("WIN", &WinCommand, ProgramFirst::OnPath),
    ("PROGMAN", &WinCommand, ProgramFirst::OnPath),
];

/// `command` (a name, with .COM or not) as one of `Z_PROGRAMS`, unless a
/// program of the name comes first: one in the current directory always
/// does (a game's CONFIG.EXE, its setup), and one in a directory of the
/// PATH does for the commands MS-DOS has as programs (a MODE.COM there).
///
/// `args` are the command's arguments.
fn z_program(
    cpu: &Cpu,
    command: &str,
    args: &str,
) -> Option<&'static (dyn ShellCommand + Sync)> {
    let name = command
        .strip_suffix(".COM")
        .or_else(|| command.strip_suffix(".com"))
        .unwrap_or(command);
    let &(found_name, program, first) = Z_PROGRAMS
        .iter()
        .find(|(n, _, _)| n.eq_ignore_ascii_case(name))?;
    // WIN and PROGMAN are the built-in Windows': without it they are
    // unknown commands. In a batch file they only run the program they
    // name, as a game's own does (Hell Cab's GAME.BAT: `win hellcab`):
    // alone (an old AUTOEXEC.BAT that ends in WIN) they are unknown there,
    // since the list they open would be in the way. (`dispatching`: a
    // batch line runs, its last one too, after which no line waits and
    // `is_active` is false.)
    if matches!(found_name, "WIN" | "PROGMAN") {
        let in_batch = cpu.batch.dispatching || cpu.batch.is_active();
        if !cpu.bus.win32.enabled || (in_batch && win_program(args).is_none()) {
            return None;
        }
    }
    // `find_program` gives a program in the current directory without a
    // directory in front.
    let found = crate::exec::find_program(cpu, command)
        .is_some_and(|path| first == ProgramFirst::OnPath || !path.contains(['\\', '/', ':']));
    (!found).then_some(program)
}

/// The names of the built-in commands, and of those that stand for
/// programs (`Z_PROGRAMS`).
pub(crate) fn names(cpu: &Cpu) -> impl Iterator<Item = &'static str> {
    // WIN and PROGMAN are there with the built-in Windows only.
    let windows = cpu.bus.win32.enabled;
    let programs = Z_PROGRAMS
        .iter()
        .map(|&(name, _, _)| name)
        .filter(move |name| windows || !matches!(*name, "WIN" | "PROGMAN"));
    COMMANDS.iter().map(|&(name, _)| name).chain(programs)
}

/// The built-in command called `name`, in any case.
fn builtin(name: &str) -> Option<&'static (dyn ShellCommand + Sync)> {
    COMMANDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, command)| command)
}

/// Whether the built-in `name` runs the command line in its arguments. A
/// program started that way gets the blanks at the end of the line too
/// (fixtures/probe-dos-command-line).
pub fn runs_a_line(name: &str) -> bool {
    ["CALL", "IF", "FOR", "LH", "LOADHIGH"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// Whether `name`, without quotes, runs a built-in command whatever files
/// there are. Those that stand for programs (`Z_PROGRAMS`: CONFIG, WIN)
/// don't count: a program of the name in the current folder comes first.
pub fn is_builtin(name: &str) -> bool {
    builtin(name).is_some()
}

/// The command name at the start of a command line, and the rest of the
/// line after it, as COMMAND.COM splits them. The name ends at a space or
/// tab, or at one of `/ = , ;` (DIR/W, PATH=C:\DOS), which the rest begins
/// with. A built-in's name also ends at `.`, `\` or `:`, so CD.., CD\ and
/// ECHO. work, while GAME.EXE and C:\GAME stay a program's name. Text in
/// double quotes is part of the name, spaces included, as COMMAND.COM in
/// Windows 95 and 98 takes it (`"C:\Program Files\Game\GAME.EXE" -x`),
/// and so is what follows the closing quote up to the name's end
/// (`"C:\Program Files"\GAME.EXE`). The name keeps its quotes, which a
/// batch file's %0 has too: `unquote` gives the program's name. A name
/// with quotes is never a built-in's, and only a drive (`"D:"`) runs
/// (`CommandDispatcher::dispatch`).
pub fn split_command(line: &str) -> (&str, &str) {
    split_name(line, true)
}

/// `split_command`, where a built-in's name ends at `.`, `\` or `:` only
/// with `builtins`: LOADHIGH's program is never a built-in, so
/// `LH KEYB.COM "x"` runs KEYB.COM.
fn split_name(line: &str, builtins: bool) -> (&str, &str) {
    let line = line.trim_start_matches([' ', '\t', ',', ';', '=']);
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            ' ' | '\t' | '/' | '=' | ',' | ';' => return (&line[..i], &line[i..]),
            '.' | '\\' | ':' if builtins && builtin(&line[..i]).is_some() => {
                return (&line[..i], &line[i..]);
            }
            _ => {}
        }
    }
    (line, "")
}

/// The command name `name` from `split_command` without its quotes:
/// `"C:\Program Files"\GAME.EXE` is `C:\Program Files\GAME.EXE`.
pub fn unquote(name: &str) -> std::borrow::Cow<'_, str> {
    if name.contains('"') {
        name.replace('"', "").into()
    } else {
        name.into()
    }
}

/// Runs the built-in commands.
#[derive(Default)]
pub struct CommandDispatcher;

impl CommandDispatcher {
    pub fn new() -> Self {
        Self
    }

    /// Run `command` if it is a built-in, with `args` as `split_command`
    /// left them. Returns true if the command was found and executed,
    /// false otherwise.
    pub fn dispatch(&self, cpu: &mut Cpu, command: &str, args: &str) -> bool {
        // A name in quotes is a program's or a drive's: Windows 98's
        // COMMAND.COM says "Bad command or file name" for `"ECHO" hi`
        // and `"CD"`, and switches to D: for `"D:"`.
        let quoted = command.contains('"');
        let name = unquote(command);
        let command = &*name;
        // "D:" switches the current drive
        if let (Some(drive), "") = parse_drive_prefix(command) {
            if cpu.bus.disk.is_mounted(drive) {
                cpu.bus.disk.set_current_drive(drive);
            } else {
                print_string(cpu, "Invalid drive specification\r\n");
            }
            return true;
        }
        if quoted {
            return false;
        }
        // "PATH=C:\DOS" is PATH with its argument after the '='.
        if let Some((name, value)) = command.split_once('=')
            && name.eq_ignore_ascii_case("PATH")
        {
            PathCommand.execute(cpu, &format!("{} {}", value, args));
            return true;
        }
        let Some(cmd) = builtin(command).or_else(|| z_program(cpu, command, args)) else {
            return false;
        };
        // ECHO prints its text as it is, spaces and all, which batch files
        // indent their menus with.
        let raw = command.eq_ignore_ascii_case("ECHO") || command.eq_ignore_ascii_case("REM");
        let args = match raw {
            true => args,
            false if runs_a_line(command) => args.trim_start(),
            false => args.trim(),
        };
        cmd.execute(cpu, args);
        true
    }
}

// --- Command Implementations ---

/// What DIR's switches ask for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DirSwitches {
    /// /W: the names alone, five to a line.
    pub wide: bool,
    /// /P: a key after each screenful.
    pub pause: bool,
    /// /B: the names alone, one to a line, without the header and totals.
    pub bare: bool,
}

/// DIR's switches and the path it lists, the first one given ("" for the
/// current directory). A switch may follow the path or another switch
/// without a space (DIR\GAMES/W/P), and /-W, /-P and /-B turn theirs off
/// again, as in MS-DOS 6.22. The switches it doesn't know are left out.
/// Text in double quotes is part of the path, spaces and slashes
/// included, and the quotes are left out: Windows 98's COMMAND.COM lists
/// `DIR "C:\Program Files"`, as it runs a quoted program's name.
pub fn parse_dir_args(args: &str) -> (DirSwitches, String) {
    let mut switches = DirSwitches::default();
    let mut path: Option<String> = None;
    // Each word, split at spaces and tabs outside quotes, then at each
    // slash outside quotes: the path, then its switches.
    let mut words = Vec::new();
    let mut word = vec![String::new()];
    let mut quoted = false;
    for c in args.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                words.push(std::mem::replace(&mut word, vec![String::new()]));
            }
            '/' if !quoted => word.push(String::new()),
            _ => word.last_mut().expect("a word has a part").push(c),
        }
    }
    words.push(word);
    for word in words {
        let mut parts = word.into_iter();
        if let Some(first) = parts.next().filter(|p| !p.is_empty())
            && path.is_none()
        {
            path = Some(first);
        }
        for switch in parts {
            let (on, name) = match switch.strip_prefix('-') {
                Some(name) => (false, name),
                None => (true, switch.as_str()),
            };
            match name.to_ascii_uppercase().as_str() {
                "W" => switches.wide = on,
                "P" => switches.pause = on,
                "B" => switches.bare = on,
                _ => {}
            }
        }
    }
    (switches, path.unwrap_or_default())
}

/// Columns DIR /W prints a name in, and names to a line.
const DIR_WIDE_COLUMN: usize = 15;
const DIR_WIDE_NAMES: usize = 5;

struct DirCommand;
impl ShellCommand for DirCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        // DIR [d:][path][pattern] [/W] [/P] [/B]
        let (switches, arg) = parse_dir_args(args);
        let Some((drive, mut spec)) = search_spec(cpu, &arg) else {
            print_string(cpu, "Invalid drive specification\r\n");
            return;
        };
        // Directories + hidden + system
        let mut listed = cpu.bus.disk.list_directory(&spec, 0x16);
        let missed = match &listed {
            Ok(entries) => entries.is_empty(),
            Err(error) => *error != 0x05,
        };
        if missed {
            // A path that DOS's 8.3 names don't find, by its long names:
            // on a disk image they can't find "Square Soft, Inc", which
            // Windows 98 SE's COMMAND.COM lists on its FAT disk
            // (fixtures/probe-host-aliases). CD and IF EXIST look again
            // by long names too.
            let was = cpu.bus.disk.set_long_name_call(true);
            if let Some((_, long_spec)) = search_spec(cpu, &arg) {
                let again = cpu.bus.disk.list_directory(&long_spec, 0x16);
                if again.as_ref().is_ok_and(|entries| !entries.is_empty()) {
                    spec = long_spec;
                    listed = again;
                }
            }
            cpu.bus.disk.set_long_name_call(was);
        }
        cpu.bus.log_listing_notes();
        let letter = drive_letter(drive);

        let mut lines = Vec::new();
        let directory = cpu.bus.disk.qualify_directory(&spec).unwrap_or_default();
        if !switches.bare {
            let label = cpu.bus.disk.volume_label(drive).unwrap_or_default();
            if label.is_empty() {
                lines.push(format!(" Volume in drive {} has no label", letter));
            } else {
                lines.push(format!(" Volume in drive {} is {}", letter, label));
            }
            lines.push(format!(" Directory of {}", directory));
            lines.push(String::new());
        }
        // /B leaves out the directory it continues in.
        let continuing = (!switches.bare).then_some(directory);

        let entries = match listed {
            Ok(entries) if !entries.is_empty() => entries,
            failed => {
                // A host folder the host won't list (`list_directory`).
                let message =
                    if matches!(failed, Err(0x05)) { "Access denied" } else { "File not found" };
                lines.push(message.to_string());
                show_dir(cpu, lines, switches.pause, continuing);
                return;
            }
        };

        if switches.bare {
            let names = entries.iter().filter(|e| e.filename != "." && e.filename != "..");
            lines.extend(names.map(|e| e.filename.clone()));
            // A directory with nothing in it but . and ..
            if lines.is_empty() {
                lines.push("File not found".to_string());
            }
            show_dir(cpu, lines, switches.pause, continuing);
            return;
        }

        let mut file_count = 0;
        let mut total_bytes = 0u64;
        let mut wide_line = String::new();
        for (i, entry) in entries.iter().enumerate() {
            if !entry.is_dir {
                file_count += 1;
                total_bytes += entry.size as u64;
            }
            if switches.wide {
                // NAME.EXT, a directory as [NAME.EXT], in columns of 15.
                let name = if entry.is_dir {
                    format!("[{}]", entry.filename)
                } else {
                    entry.filename.clone()
                };
                let _ = write!(wide_line, "{:<width$}", name, width = DIR_WIDE_COLUMN);
                if (i + 1) % DIR_WIDE_NAMES == 0 || i + 1 == entries.len() {
                    lines.push(wide_line.trim_end().to_string());
                    wide_line.clear();
                }
                continue;
            }

            let (stem, ext) = match entry.filename.split_once('.') {
                Some((s, e)) if !s.is_empty() => (s, e),
                _ => (entry.filename.as_str(), ""),
            };
            // MS-DOS puts <DIR> at the left of the size column
            let size_str = if entry.is_dir {
                format!("{:<14}", "<DIR>")
            } else {
                format_size(entry.size as u64)
            };
            let timestamp = if entry.dos_date == 0 {
                String::new()
            } else {
                format_dos_timestamp(entry.dos_date, entry.dos_time)
            };
            let line = format!("{:<8} {:<3} {:>14} {}", stem, ext, size_str, timestamp);
            lines.push(line.trim_end().to_string());
        }

        // Summary Footer
        let free_bytes = cpu
            .bus
            .disk
            .get_disk_free_space(drive + 1)
            .map(|(spc, free, bps, _)| spc as u64 * free as u64 * bps as u64)
            .unwrap_or(0);
        lines.push(format!("{:>9} file(s) {:>14} bytes", file_count, format_size(total_bytes)));
        lines.push(format!("{:>24} bytes free", format_size(free_bytes)));
        show_dir(cpu, lines, switches.pause, continuing);
    }
}

/// DIR's lines, a screenful at a time with /P.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirPages {
    /// The lines not shown yet.
    pub lines: Vec<String>,
    /// The directory listed, for the "(continuing ...)" line that begins
    /// each screenful after the first; None for /B.
    pub continuing: Option<String>,
}

crate::state_fields!(DirPages { lines, continuing });

const PAUSE_PROMPT: &str = "Press any key to continue . . .";

/// Print DIR's lines: all of them, or with /P (unless the output goes to a
/// file) a screenful, and the shell waits for a key for the next.
fn show_dir(cpu: &mut Cpu, lines: Vec<String>, pause: bool, continuing: Option<String>) {
    if !pause || cpu.stdout_capture.is_some() {
        for line in &lines {
            print_string(cpu, &format!("{}\r\n", line));
        }
        return;
    }
    let pages = DirPages { lines, continuing };
    if let Some(rest) = dir_page(cpu, pages, 0) {
        crate::shell::enter_wait(cpu, crate::shell::ShellWait::Dir(rest));
    }
}

/// Print the lines that fit on the screenful below the `used` rows: two
/// rows fewer than the text mode has, the second last for "Press any key
/// to continue . . .", which is printed if lines are left. A line as long
/// as the row wraps, as MORE counts it. What is left to show, if anything.
fn dir_page(cpu: &mut Cpu, mut pages: DirPages, mut used: usize) -> Option<DirPages> {
    let rows = crate::filter_commands::screen_rows(cpu)
        .saturating_sub(2)
        .max(1);
    let cols = crate::filter_commands::screen_cols(cpu);
    let mut shown = 0;
    for line in &pages.lines {
        let height = line.len() / cols + 1;
        if shown > 0 && used + height > rows {
            break;
        }
        print_string(cpu, &format!("{}\r\n", line));
        used += height;
        shown += 1;
    }
    pages.lines.drain(..shown);
    if pages.lines.is_empty() {
        return None;
    }
    print_string(cpu, PAUSE_PROMPT);
    Some(pages)
}

/// A key while DIR /P waits: the next screenful, after the line saying
/// which directory it continues. What is left after it, if anything.
pub fn dir_key(cpu: &mut Cpu, pages: DirPages) -> Option<DirPages> {
    print_string(cpu, "\r\n");
    let mut used = 0;
    if let Some(directory) = &pages.continuing {
        let line = format!("(continuing {})", directory);
        print_string(cpu, &format!("{}\r\n", line));
        used = line.len() / crate::filter_commands::screen_cols(cpu) + 1;
    }
    dir_page(cpu, pages, used)
}

/// The drive and search spec that DIR and LS list for a path: everything
/// in the directory it names (the current one if it names none), or the
/// files matching it. None if its drive isn't mounted.
fn search_spec(cpu: &Cpu, arg: &str) -> Option<(u8, String)> {
    let (drive_spec, rest) = parse_drive_prefix(arg);
    let drive = drive_spec.unwrap_or(cpu.bus.disk.get_current_drive());
    if !cpu.bus.disk.is_mounted(drive) {
        return None;
    }
    let letter = drive_letter(drive);
    let spec = if rest.is_empty() {
        format!("{}:*.*", letter)
    } else if rest.ends_with('\\') || cpu.bus.disk.is_directory(arg) {
        format!("{}:{}\\*.*", letter, rest.trim_end_matches('\\'))
    } else {
        format!("{}:{}", letter, rest)
    };
    Some((drive, spec))
}

const LS_USAGE: &str = concat!(
    "Lists the files and directories in wide format.\r\n",
    "\r\n",
    "LS [/A] [pattern|path ...]\r\n",
    "\r\n",
    "  pattern  file names, with the wildcards * and ?\r\n",
    "  path     a directory to list the contents of\r\n",
    "  /A       also list hidden and system files\r\n",
    "\r\n",
    "Directories are shown in blue, programs and batch files (*.COM, *.EXE,\r\n",
    "*.BAT) in green.\r\n",
);

/// LS [/A] [pattern|path ...]: the names in a directory in as many
/// columns as fit, as DOSBox Staging's LS lists them. Directories come
/// first, in blue capitals; the files follow in lower case, programs and
/// batch files in green.
struct LsCommand;
impl ShellCommand for LsCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let mut all = false;
        let mut patterns = Vec::new();
        for arg in args.split_whitespace() {
            match arg.to_ascii_lowercase().as_str() {
                "/?" | "-?" | "-h" | "--help" => {
                    print_string(cpu, LS_USAGE);
                    return;
                }
                "/a" | "-a" => all = true,
                _ if arg.starts_with('/') => {
                    print_string(cpu, &format!("Invalid switch - {}\r\n", arg));
                    return;
                }
                _ => patterns.push(arg),
            }
        }
        // Only the last part of a path can have wildcards.
        for pattern in &patterns {
            let wildcard = pattern.find(['*', '?']);
            if wildcard.is_some_and(|w| pattern.rfind(['\\', '/']).is_some_and(|sep| sep > w)) {
                print_string(cpu, &format!("Unhandled wildcard pattern - {}\r\n", pattern));
                return;
            }
        }
        if patterns.is_empty() {
            patterns.push("");
        }

        let search_attr = if all { 0x16 } else { 0x10 };
        let mut entries = Vec::new();
        for pattern in patterns {
            let Some((_, mut spec)) = search_spec(cpu, pattern) else {
                continue;
            };
            // "C*" is "C*.*", as in DOSBox.
            if !spec.rsplit(['\\', ':']).next().is_some_and(|name| name.contains('.')) {
                spec.push_str(".*");
            }
            if let Ok(found) = cpu.bus.disk.list_directory(&spec, search_attr) {
                entries.extend(found.into_iter().filter(|e| e.filename != "." && e.filename != ".."));
            }
        }
        if entries.is_empty() {
            print_string(cpu, "No files or subdirectories to display\r\n");
            return;
        }
        entries.sort_by_key(|e| (!e.is_dir, e.filename.to_ascii_uppercase()));
        // Patterns that overlap find some names twice.
        entries.dedup_by(|a, b| a.is_dir == b.is_dir && a.filename.eq_ignore_ascii_case(&b.filename));

        let widths: Vec<usize> = entries.iter().map(|e| e.filename.len() + LS_SEPARATION).collect();
        let columns = ls_columns(&widths, LS_SCREEN_COLS);
        for (i, entry) in entries.iter().enumerate() {
            let (name, attr) = if entry.is_dir {
                (entry.filename.to_ascii_uppercase(), 0x09)
            } else {
                let name = entry.filename.to_ascii_lowercase();
                let program = [".com", ".exe", ".bat"].iter().any(|ext| name.ends_with(ext));
                (name, if program { 0x0A } else { 0x07 })
            };
            print_cp437(cpu, name.as_bytes(), attr);
            let column = i % columns.len();
            if column + 1 == columns.len() || i + 1 == entries.len() {
                print_string(cpu, "\r\n");
            } else {
                print_string(cpu, &" ".repeat(columns[column] - name.len()));
            }
        }
    }
}

/// Spaces at least between LS's columns.
const LS_SEPARATION: usize = 2;
/// The shell's text mode is 80 columns wide.
const LS_SCREEN_COLS: usize = 80;

/// The widths of the columns LS fills row by row with names `widths` wide
/// (separation included): as many as fit in a line shorter than the
/// screen, so the line never wraps.
fn ls_columns(widths: &[usize], screen_cols: usize) -> Vec<usize> {
    let most = ((screen_cols - 1) / (LS_SEPARATION + 1)).min(widths.len());
    for count in (2..=most).rev() {
        let mut columns = vec![0; count];
        for (i, &width) in widths.iter().enumerate() {
            columns[i % count] = columns[i % count].max(width);
        }
        if columns.iter().sum::<usize>() < screen_cols {
            return columns;
        }
    }
    vec![widths.iter().copied().max().unwrap_or(0)]
}

/// "MM-DD-YY  HH:MMa" from packed DOS date and time words.
fn format_dos_timestamp(date: u16, time: u16) -> String {
    let (year, month, day) = (1980 + (date >> 9), (date >> 5) & 0x0F, date & 0x1F);
    let (hour, minute) = (time >> 11, (time >> 5) & 0x3F);
    let (hour12, suffix) = match hour {
        0 => (12, 'a'),
        1..=11 => (hour, 'a'),
        12 => (12, 'p'),
        _ => (hour - 12, 'p'),
    };
    format!(
        "{:02}-{:02}-{:02}  {:>2}:{:02}{}",
        month,
        day,
        year % 100,
        hour12,
        minute,
        suffix
    )
}

/// Format u64 as string with commas (e.g. 1,024)
pub(crate) fn format_size(n: u64) -> String {
    let s = n.to_string();
    let mut result = String::new();
    for (count, c) in s.chars().rev().enumerate() {
        if count > 0 && count % 3 == 0 {
            result.push(',');
        }
        result.push(c);
    }
    result.chars().rev().collect()
}

struct VerCommand;
impl ShellCommand for VerCommand {
    fn execute(&self, cpu: &mut Cpu, _args: &str) {
        let version = env!("CARGO_PKG_VERSION");
        let dos = cpu.bus.dos_version.name();
        print_string(cpu, &format!("Rust-DOS v{}\r\nReported DOS version {}\r\n", version, dos));
    }
}

struct TypeCommand;
impl ShellCommand for TypeCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let target = args.trim();
        if target.is_empty() {
            print_string(cpu, "Required parameter missing\r\n");
            return;
        }

        match cpu.bus.disk.file_data(target) {
            Some(file) => match file.read() {
                Ok(bytes) => {
                    crate::video::print_console(cpu, &type_text(&bytes));
                    if cpu.bus.console_cursor().0 != 0 {
                        print_string(cpu, "\r\n");
                    }
                }
                Err(_) => print_string(cpu, "Error reading file\r\n"),
            },
            None => print_string(cpu, "File not found\r\n"),
        }
    }
}

/// A text file as TYPE shows it: up to its end of file mark (^Z), with its
/// lines ending in CR LF even where the file has LF alone.
fn type_text(bytes: &[u8]) -> Vec<u8> {
    let end = bytes.iter().position(|&b| b == 0x1A).unwrap_or(bytes.len());
    let mut text = Vec::with_capacity(end);
    for (i, &b) in bytes[..end].iter().enumerate() {
        if b == b'\n' && (i == 0 || bytes[i - 1] != b'\r') {
            text.push(b'\r');
        }
        text.push(b);
    }
    text
}

struct ClsCommand;
/// MS-DOS 6.22's COMMAND.COM prints no CR LF after CLS: the prompt, or
/// the next line a batch file echoes, comes on the top line.
fn after_cls(cpu: &mut Cpu) {
    cpu.batch.crlf.command_ran = false;
    cpu.batch.crlf.null_line = true;
}

impl ShellCommand for ClsCommand {
    fn execute(&self, cpu: &mut Cpu, _args: &str) {
        // Redirected to a file, MS-DOS's COMMAND.COM writes ANSI.SYS's
        // ESC[2J there, and the screen stays as it is.
        if let Some(captured) = cpu.stdout_capture.as_mut() {
            captured.extend_from_slice(b"\x1B[2J");
        } else {
            crate::video::console_clear(cpu);
        }
        after_cls(cpu);
    }
}

/// EXIT: back from a secondary COMMAND.COM to the program that started it,
/// or, at the top-level prompt, quit rust-dos.
struct ExitCommand;
impl ShellCommand for ExitCommand {
    fn execute(&self, cpu: &mut Cpu, _args: &str) {
        if let Some(dispatch) = cpu.secondary.as_mut() {
            dispatch.exit = true;
            return;
        }
        cpu.bus
            .log_string("[SHELL] Exiting Emulator via command...");
        cpu.bus.flush_log();
        cpu.bus.exit_requested = true;
    }
}

struct SetCommand;
impl ShellCommand for SetCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let args = args.trim_start();
        match args.split_once('=') {
            Some((name, value)) => {
                if !cpu.set_env(name.trim(), value) {
                    print_string(cpu, "Out of environment space\r\n");
                }
            }
            None if args.trim().is_empty() => {
                let lines: Vec<String> = cpu
                    .environment
                    .iter()
                    .map(|(name, value)| format!("{}={}\r\n", name, value))
                    .collect();
                for line in lines {
                    print_string(cpu, &line);
                }
            }
            None => print_string(cpu, "Syntax error\r\n"),
        }
    }
}

struct PathCommand;
impl ShellCommand for PathCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let path = args.trim().trim_start_matches('=').trim();
        match path {
            "" => {
                let text = match cpu.get_env("PATH") {
                    Some(p) => format!("PATH={}\r\n", p),
                    None => "No Path\r\n".to_string(),
                };
                print_string(cpu, &text);
            }
            // "PATH ;" clears the search path.
            ";" => {
                cpu.set_env("PATH", "");
            }
            _ => {
                if !cpu.set_env("PATH", &path.to_ascii_uppercase()) {
                    print_string(cpu, "Out of environment space\r\n");
                }
            }
        }
    }
}

/// WIN and PROGMAN: the built-in Windows has no desktop to start, so
/// they open the settings window's Games page at the programs Windows
/// setups installed (win32::installed). `WIN PROGRAM` runs the program,
/// leaving out the switches before it (`/3`, `/S`, `:`). A real WIN.COM
/// or PROGMAN.EXE on the PATH runs instead.
struct WinCommand;
impl ShellCommand for WinCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        match win_program(args) {
            Some(program) => run_from_win(cpu, program, args),
            None => cpu.bus.installed.requested = true,
        }
    }
}

/// Run the command line `line` that WIN got, as WIN.COM of Windows for
/// Workgroups 3.11 does (fixtures/probe-win-program): a name without an
/// extension is a .COM file's, in the current folder or one of the PATH,
/// else an .EXE file's and then a .BAT file's, and the batch file that
/// called WIN goes on afterwards. A batch file that runs already isn't
/// started again, which is rust-dos's own rule: a GAME.BAT with `win game`
/// and no GAME.EXE would go on for ever here. `given` is all of WIN's
/// arguments, for the almanac's question before the program starts.
fn run_from_win(cpu: &mut Cpu, line: &str, given: &str) {
    let (command, args) = split_name(line, false);
    let name = unquote(command).into_owned();
    let file = name.rsplit(['\\', '/', ':']).next().unwrap_or(&name);
    let extensions: &[&str] = match file.contains('.') {
        true => &[""],
        false => &[".COM", ".EXE", ".BAT"],
    };
    let found = extensions
        .iter()
        .map(|extension| format!("{name}{extension}"))
        .find(|name| crate::exec::find_program(cpu, name).is_some());
    let running = found.as_ref().is_some_and(|found| {
        found.to_ascii_uppercase().ends_with(".BAT") && batch_file_runs(cpu, found)
    });
    if let Some(found) = found.as_ref().filter(|_| cpu.stdout_capture.is_none())
        && crate::almanac::ask_first(cpu, &format!("WIN {}", given.trim()), found)
    {
        return;
    }
    // No file: a command of rust-dos's own, such as EDIT, which is a
    // program on a PC.
    let ours = builtin(command).is_some() || z_program(cpu, command, args).is_some();
    match found {
        Some(found) if !running => crate::exec::call(cpu, &format!("\"{found}\"{args}")),
        None if ours => crate::exec::call(cpu, line),
        _ => {
            // The message stays on the screen, whatever WIN's output was
            // redirected to.
            cpu.stdout_capture = None;
            crate::exec::bad_command(cpu);
        }
    }
}

/// Whether the batch file that `name` finds runs already.
fn batch_file_runs(cpu: &Cpu, name: &str) -> bool {
    let file = crate::exec::find_program(cpu, name);
    let path = file.and_then(|file| cpu.bus.disk.qualify_path(&file));
    path.is_some_and(|path| cpu.batch.runs(&path))
}

/// The program WIN's arguments `args` name, after WIN.COM's switches;
/// None for none.
fn win_program(args: &str) -> Option<&str> {
    let mut rest = args.trim();
    while rest.starts_with(['/', ':']) {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        rest = rest[end..].trim_start();
    }
    (!rest.is_empty()).then_some(rest)
}

/// DOSCONFIG: open the settings window, as Ctrl+F12 does.
struct DosConfigCommand;
impl ShellCommand for DosConfigCommand {
    fn execute(&self, cpu: &mut Cpu, _args: &str) {
        cpu.bus.config_ui_requested = true;
    }
}

/// LOADHIGH (LH): run a program in upper memory, where a TSR stays out of
/// conventional memory. DOS's /L and /S switches are taken and ignored.
struct LoadHighCommand;
impl ShellCommand for LoadHighCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let mut rest = args.trim_start();
        while rest.starts_with('/') {
            rest = rest.split_once(char::is_whitespace).map_or("", |(_, r)| r.trim_start());
        }
        // The program's name ends where the prompt ends a program's, and
        // keeps its quotes as there: a batch file's %0 has them.
        let (program, program_args) = split_name(rest, false);
        if unquote(program).is_empty() {
            print_string(cpu, "Required parameter missing\r\n");
            return;
        }
        if cpu.bus.umb.is_none() {
            print_string(cpu, "No upper memory (umb=false): loading the program low\r\n");
        }
        if !crate::exec::run_program(cpu, program, program_args, true) {
            crate::exec::bad_command(cpu);
        }
    }
}

/// ECHO [ON|OFF|text]: turn the echo of batch lines on or off, show
/// whether it is, or print the text. ECHO. (or ECHO: and the like) prints
/// the text after the dot, an empty line if there is none.
struct EchoCommand;
impl ShellCommand for EchoCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        // The character after ECHO separates it from the text: a space, or
        // a dot and the like, with which ECHO. prints an empty line.
        if let Some(text) = args.strip_prefix(['.', ':', ',', ';', '=', '\\', '[', ']', '+', '(']) {
            print_string(cpu, &format!("{}\r\n", text));
            return;
        }
        let text = args.strip_prefix([' ', '\t']).unwrap_or(args);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            let state = if cpu.batch.echo { "on" } else { "off" };
            print_string(cpu, &format!("ECHO is {}\r\n", state));
            return;
        }
        match trimmed.to_ascii_uppercase().as_str() {
            "ON" => cpu.batch.echo = true,
            "OFF" => cpu.batch.echo = false,
            _ => print_string(cpu, &format!("{}\r\n", text)),
        }
    }
}

/// REM: a comment, which does nothing.
struct RemCommand;
impl ShellCommand for RemCommand {
    fn execute(&self, _cpu: &mut Cpu, _args: &str) {}
}

/// GOTO label: go on after the line `:label` in the batch file running,
/// or end it if it has none. At the prompt it does nothing.
struct GotoCommand;
impl ShellCommand for GotoCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        if !cpu.batch.running() {
            return;
        }
        let label = args.split_whitespace().next().unwrap_or("");
        if !cpu.batch.goto(label) {
            print_string(cpu, "Label not found\r\n");
            cpu.batch.end_file();
        }
    }
}

/// CALL command: run a batch file and come back to the one running, as
/// running it from a batch line without CALL never does.
struct CallCommand;
impl ShellCommand for CallCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        crate::exec::call(cpu, args);
    }
}

/// SHIFT: move the batch file's parameters down by one, %1 to %0 and so on.
struct ShiftCommand;
impl ShellCommand for ShiftCommand {
    fn execute(&self, cpu: &mut Cpu, _args: &str) {
        cpu.batch.shift();
    }
}

/// IF [NOT] ERRORLEVEL n command, IF [NOT] EXIST file command, IF [NOT]
/// string1==string2 command: run the command if the condition holds (or,
/// with NOT, doesn't). ERRORLEVEL n holds for an exit code of n or more,
/// and strings compare in their case. As in COMMAND.COM, commas,
/// semicolons and equals signs separate the words of ERRORLEVEL and EXIST
/// as spaces do: id's installers test `IF ERRORLEVEL == 1`. EXIST's path
/// may hold spaces in double quotes, as COMMAND.COM in Windows 95 and 98
/// takes `IF NOT EXIST "C:\Program Files\Game\GAME.EXE" SETUP.EXE`.
struct IfCommand;
impl ShellCommand for IfCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let (not, rest) = match keyword(args, "NOT") {
            Some(rest) => (true, rest),
            None => (false, args),
        };
        let condition = if let Some(rest) = keyword_in(rest, "ERRORLEVEL", IF_DELIMITERS) {
            let (number, command) = first_word_in(rest, IF_DELIMITERS);
            number.parse::<u16>().ok().map(|n| (cpu.errorlevel as u16 >= n, command))
        } else if let Some(rest) = keyword_in(rest, "EXIST", IF_DELIMITERS) {
            let (name, command) = first_quoted_word_in(rest, IF_DELIMITERS);
            Some((file_exists(cpu, name), command))
        } else if let Some((left, right)) = rest.split_once("==") {
            let (right, command) = first_word(right);
            Some((left.trim() == right, command))
        } else {
            None
        };
        match condition {
            Some((holds, command)) if !command.trim().is_empty() => {
                if holds != not {
                    crate::exec::run_command_line(cpu, command);
                }
            }
            _ => print_string(cpu, "Syntax error\r\n"),
        }
    }
}

/// What separates words on a command line.
pub(crate) const WHITESPACE: &[char] = &[' ', '\t'];
/// What separates the words of IF ERRORLEVEL and IF EXIST.
const IF_DELIMITERS: &[char] = &[' ', '\t', ',', ';', '='];

/// The rest of `text` after the word `word` (in any case) and the
/// whitespace after it, if it begins with them.
fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    keyword_in(text, word, WHITESPACE)
}

/// `keyword`, with words separated by any of `delimiters`.
fn keyword_in<'a>(text: &'a str, word: &str, delimiters: &[char]) -> Option<&'a str> {
    let text = text.trim_start_matches(delimiters);
    let rest = text.get(word.len()..)?;
    (text[..word.len()].eq_ignore_ascii_case(word) && rest.starts_with(delimiters))
        .then(|| rest.trim_start_matches(delimiters))
}

/// The first word of `text` and the rest after it.
fn first_word(text: &str) -> (&str, &str) {
    first_word_in(text, WHITESPACE)
}

/// The first argument of `args` as a path. A part in double quotes may
/// hold spaces, and the quotes go: COMMAND.COM in Windows 95 and 98 takes
/// `MD "New Folder"` and `RD "C:\Program Files\Old"`.
pub fn path_argument(args: &str) -> Option<String> {
    let mut path = String::new();
    let mut quoted = false;
    for c in args.trim_start().chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => break,
            c => path.push(c),
        }
    }
    (!path.is_empty()).then_some(path)
}

/// `first_word`, with words separated by any of `delimiters`.
fn first_word_in<'a>(text: &'a str, delimiters: &[char]) -> (&'a str, &'a str) {
    let text = text.trim_start_matches(delimiters);
    text.split_once(delimiters).unwrap_or((text, ""))
}

/// `first_word_in`, where a delimiter between double quotes is part of
/// the word, which keeps its quotes: `"C:\Program Files\A.EXE" X` is
/// `"C:\Program Files\A.EXE"` and `X`.
pub(crate) fn first_quoted_word_in<'a>(text: &'a str, delimiters: &[char]) -> (&'a str, &'a str) {
    let text = text.trim_start_matches(delimiters);
    let mut quoted = false;
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            c if !quoted && delimiters.contains(&c) => {
                return (&text[..i], &text[i + c.len_utf8()..]);
            }
            _ => {}
        }
    }
    (text, "")
}

/// Whether IF EXIST finds `name`: a file, or one matching its wildcards.
/// `dir\NUL` exists when the directory does, which batch files test
/// directories with. Its quotes, whole or in part, go. A name without
/// wildcards that DOS's 8.3 names don't find is looked for again by long
/// names, as COMMAND.COM in Windows 95 and 98 finds `"C:\Program
/// Files\Game\GAME.EXE"` on a disk image too.
fn file_exists(cpu: &mut Cpu, name: &str) -> bool {
    let name = &*name.replace('"', "");
    let disk = &mut cpu.bus.disk;
    exists_in(disk, name)
        || (!name.contains(['*', '?']) && disk.long_name_call(|disk| exists_in(disk, name)))
}

/// `file_exists`, as the call running on `disk` finds names.
fn exists_in(disk: &crate::disk::DiskController, name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if upper == "NUL" || upper.ends_with("\\NUL") || upper.ends_with(":NUL") {
        let dir = &name[..name.len() - 3];
        return match dir.trim_end_matches('\\') {
            "" => true,
            d if d.ends_with(':') => {
                parse_drive_prefix(d).0.is_some_and(|drive| disk.is_mounted(drive))
            }
            d => disk.is_directory(d),
        };
    }
    if name.contains(['*', '?']) {
        disk.matching_files(name).is_ok_and(|files| !files.is_empty())
    } else {
        disk.is_file(name)
    }
}

/// What VERIFY and BREAK do with their argument, as MS-DOS 6.22's
/// COMMAND.COM does: none shows the flag (`NAME is on`), ON or OFF (any
/// case, after spaces or an =) sets it, anything else is refused, and /?
/// shows the usage.
fn on_off_command(
    cpu: &mut Cpu,
    args: &str,
    name: &str,
    help: &str,
    get: fn(&mut Cpu) -> bool,
    set: fn(&mut Cpu, bool),
) {
    let arg = args
        .trim_start_matches([' ', '\t', '='])
        .trim_end_matches([' ', '\t']);
    match arg.to_ascii_uppercase().as_str() {
        "" => {
            let state = if get(cpu) { "on" } else { "off" };
            print_string(cpu, &format!("{} is {}\r\n", name, state));
        }
        "ON" => set(cpu, true),
        "OFF" => set(cpu, false),
        "/?" => print_string(cpu, help),
        _ => print_string(cpu, "Must specify ON or OFF\r\n"),
    }
}

/// Whether the DOS flag byte at `offset` of DOS's data segment is on.
fn dos_flag(cpu: &mut Cpu, offset: u16) -> bool {
    cpu.bus
        .guest_read_8(crate::dos_data::address(offset) as u32)
        & 1
        != 0
}

/// Set the DOS flag byte at `offset` of DOS's data segment, as INT 21h's
/// functions that set it do.
fn set_dos_flag(cpu: &mut Cpu, offset: u16, on: bool) {
    cpu.bus
        .guest_write_8(crate::dos_data::address(offset) as u32, on as u8);
}

/// VERIFY [ON|OFF]: DOS's verify flag, which INT 21h AH=2Eh and 54h set
/// and get.
struct VerifyCommand;
impl ShellCommand for VerifyCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        const HELP: &str = "Tells MS-DOS whether to verify that your files are written correctly to a\r\n\
            disk.\r\n\r\nVERIFY [ON | OFF]\r\n\r\n\
            Type VERIFY without a parameter to display the current VERIFY setting.\r\n";
        let get = |cpu: &mut Cpu| dos_flag(cpu, crate::dos_data::VERIFY_FLAG);
        let set = |cpu: &mut Cpu, on| set_dos_flag(cpu, crate::dos_data::VERIFY_FLAG, on);
        on_off_command(cpu, args, "VERIFY", HELP, get, set);
    }
}

/// BREAK [ON|OFF]: DOS's Ctrl+Break check flag, which INT 21h AX=3300h
/// to 3302h get and set.
struct BreakCommand;
impl ShellCommand for BreakCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        const HELP: &str = "Sets or clears extended CTRL+C checking.\r\n\r\nBREAK [ON | OFF]\r\n\r\n\
            Type BREAK without a parameter to display the current BREAK setting.\r\n";
        let get = |cpu: &mut Cpu| dos_flag(cpu, crate::dos_data::BREAK_FLAG);
        let set = |cpu: &mut Cpu, on| set_dos_flag(cpu, crate::dos_data::BREAK_FLAG, on);
        on_off_command(cpu, args, "BREAK", HELP, get, set);
    }
}

/// PAUSE: wait for a key. Ctrl+C ends the batch files.
struct PauseCommand;
impl ShellCommand for PauseCommand {
    fn execute(&self, cpu: &mut Cpu, _args: &str) {
        print_string(cpu, PAUSE_PROMPT);
        crate::shell::enter_wait(cpu, crate::shell::ShellWait::Pause);
    }
}

/// CHOICE [/C[:]keys] [/N] [/S] [/T[:]c,nn] [text]: show the text and the
/// keys (Y and N without /C), as in "Continue [Y,N]?", and wait for one
/// of them; the ERRORLEVEL is its position among them, from 1. /N leaves
/// the keys out, /S tells upper from lower case, and /T takes the key c
/// once nn seconds have passed without one.
struct ChoiceCommand;
impl ShellCommand for ChoiceCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        match parse_choice(cpu, args) {
            Ok((choice, text, show_keys)) => {
                let mut prompt = text.to_string();
                if show_keys {
                    let keys: Vec<String> = choice.keys.iter().map(|&k| (k as char).to_string()).collect();
                    prompt.push_str(&format!("[{}]?", keys.join(",")));
                }
                print_string(cpu, &prompt);
                crate::shell::enter_wait(cpu, crate::shell::ShellWait::Choice(choice));
            }
            Err(e) => {
                print_string(cpu, &e);
                cpu.errorlevel = 255;
            }
        }
    }
}

/// The form CHOICE's messages about its switches end with.
const CHOICE_FORM: &str = "    CHOICE [/C[:]choices] [/N] [/S] [/T[:]c,nn] [text]\r\n";

/// CHOICE's switches: the keys to wait for, its text, and whether to show
/// the keys. As MS-DOS's CHOICE.COM reads them: switches before and after
/// the text, a `/` in the text starting one unless the text is in quotes,
/// and the text as typed up to the next switch, its spaces too. Errors
/// are CHOICE.COM's messages, line ends included.
fn parse_choice<'a>(cpu: &Cpu, args: &'a str) -> Result<(crate::shell::Choice, &'a str, bool), String> {
    let mut keys = b"YN".to_vec();
    let (mut case_sensitive, mut show_keys, mut timeout) = (false, true, None);
    let mut text = None;
    let mut rest = args;
    loop {
        rest = rest.trim_start_matches(WHITESPACE);
        let Some(switch) = rest.strip_prefix('/') else {
            if rest.is_empty() {
                break;
            }
            if text.is_some() {
                return Err(format!(
                    "CHOICE: only one prompt string allowed. Expected Form:\r\n{CHOICE_FORM}\r\n"
                ));
            }
            // Quotes keep a `/` in the text and are taken off it.
            let (found, after) = match rest.strip_prefix('"') {
                Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
                None => rest.split_at(rest.find('/').unwrap_or(rest.len())),
            };
            text = Some(found);
            rest = after;
            continue;
        };
        let mut chars = switch.chars();
        let letter = chars.next().map(|c| c.to_ascii_uppercase());
        let value = chars.as_str();
        rest = value;
        match letter {
            Some('N') => show_keys = false,
            Some('S') => case_sensitive = true,
            Some('C') => {
                let value = value.strip_prefix(':').unwrap_or(value);
                let end = value.find([' ', '\t', '/']).unwrap_or(value.len());
                if end == 0 {
                    return Err(
                        "CHOICE: invalid choice switch syntax. Expected form: /C[:]choices\r\n"
                            .into(),
                    );
                }
                keys = crate::dosstr::to_bytes(&value[..end]);
                rest = &value[end..];
            }
            Some('T') => {
                // A key, a comma and one or two digits; a third digit
                // starts the text.
                let value = value.strip_prefix(':').unwrap_or(value);
                let mut chars = value.chars();
                let (key, comma) = (chars.next(), chars.next());
                let after = chars.as_str();
                let digits = after.bytes().take(2).take_while(u8::is_ascii_digit).count();
                let (Some(key), Some(','), 1..) = (key, comma, digits) else {
                    return Err(
                        "CHOICE: Incorrect timeout syntax.  Expected form Tc,nn or T:c,nn\r\n"
                            .into(),
                    );
                };
                let seconds = after[..digits].parse::<u64>().unwrap_or(0);
                timeout = Some((crate::dosstr::to_bytes(&key.to_string())[0], seconds));
                rest = &after[digits..];
            }
            _ => {
                return Err(format!(
                    "Invalid switch on command line. Expected form:\r\n{CHOICE_FORM}\r\n"
                ));
            }
        }
    }
    if !case_sensitive {
        keys.make_ascii_uppercase();
    }
    let mut choice = crate::shell::Choice { keys, case_sensitive, timeout: None };
    if let Some((key, seconds)) = timeout {
        let Some(i) = choice.keys.iter().position(|&k| {
            if case_sensitive {
                k == key
            } else {
                k.eq_ignore_ascii_case(&key)
            }
        }) else {
            return Err(
                "CHOICE: Timeout default not in specified (or default) choices.\r\n".into(),
            );
        };
        let at = cpu.bus.clock.now_ticks() + seconds * crate::timer::PIT_HZ;
        choice.timeout = Some((choice.keys[i], at));
    }
    Ok((choice, text.unwrap_or(""), show_keys))
}

/// KEYB [code[,codepage]]: type in another keyboard layout (keylayout.rs),
/// or show which. The code page is taken and ignored: the text is code page
/// 437. An unknown code sets ERRORLEVEL 1.
struct KeybCommand;
impl ShellCommand for KeybCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let code = args.split([',', ' ', '\t']).next().unwrap_or("").trim();
        if code.is_empty() {
            let layout = cpu.bus.kbd.layout;
            print_string(cpu, &format!("Current keyboard code: {} ({})\r\n", layout.code.to_ascii_uppercase(), layout.name));
            return;
        }
        match crate::keylayout::Layout::by_code(code) {
            Some(layout) => {
                cpu.bus.kbd.layout = layout;
                cpu.errorlevel = 0;
            }
            None => {
                print_string(cpu, "Invalid keyboard code specified\r\n");
                cpu.errorlevel = 1;
            }
        }
    }
}

/// PROMPT [text]: set the prompt, with $ codes (see `shell::render_prompt`);
/// without text, back to $P$G.
struct PromptCommand;
impl ShellCommand for PromptCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        cpu.set_env("PROMPT", args);
    }
}

/// FOR %v IN (set) DO command (%%v in a batch file): run the command once
/// for every member of the set, with the member in place of %v. Members
/// with wildcards stand for the files they match.
struct ForCommand;
impl ShellCommand for ForCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        match for_lines(cpu, args) {
            Some(lines) => cpu.batch.push_for(lines, cpu.actor),
            None => print_string(cpu, "Syntax error\r\n"),
        }
    }
}

/// The command lines a FOR line runs, None if it isn't one.
fn for_lines(cpu: &Cpu, args: &str) -> Option<Vec<String>> {
    let rest = args.trim_start().strip_prefix('%')?;
    let var = rest.chars().next().filter(|c| !c.is_whitespace() && *c != '%')?;
    let variable = format!("%{}", var);
    let rest = keyword(&rest[var.len_utf8()..], "IN")?;
    let rest = rest.strip_prefix('(')?;
    let (set, rest) = rest.split_once(')')?;
    let command = keyword(rest, "DO")?;
    if command.trim().is_empty() {
        return None;
    }
    let mut members = Vec::new();
    for member in set.split([' ', '\t', ',', ';']).filter(|m| !m.is_empty()) {
        if member.contains(['*', '?']) {
            // The files it matches, in the directory it names.
            let dir = member.rfind(['\\', ':']).map_or("", |i| &member[..=i]);
            if let Ok(files) = cpu.bus.disk.matching_files(member) {
                members.extend(files.into_iter().map(|(_, e)| format!("{}{}", dir, e.filename)));
            }
        } else {
            members.push(member.to_string());
        }
    }
    Some(members.iter().map(|m| command.replace(&variable, m)).collect())
}

struct CdCommand;
impl ShellCommand for CdCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        // The path may be in quotes, whole or in part (CD "\Program
        // Files"), as COMMAND.COM in Windows 95 and 98 takes it.
        let path = args.trim().replace('"', "");
        let path = path.trim();
        // "CD" and "CD D:" print the current directory of that drive
        let (drive_spec, rest) = parse_drive_prefix(path);
        if rest.is_empty() {
            let drive = drive_spec.unwrap_or(cpu.bus.disk.get_current_drive());
            match cpu.bus.disk.get_current_directory_of(drive) {
                Some(cwd) => print_string(cpu, &format!("{}:\\{}\r\n", drive_letter(drive), cwd)),
                None => print_string(cpu, "Invalid drive specification\r\n"),
            }
        } else if cpu.bus.disk.set_current_directory(path)
            // A folder that 8.3 names don't find, by its long name, as
            // COMMAND.COM in Windows 95 and 98 finds `CD "\Program Files"`
            // on a disk image too. DOS keeps the folder in DOS names.
            || cpu.bus.disk.long_name_call(|disk| disk.set_current_directory(path))
        {
            let drive = drive_spec.unwrap_or(cpu.bus.disk.get_current_drive());
            crate::dos_data::write_cds(&mut cpu.bus, drive);
        } else {
            print_string(cpu, "Invalid directory\r\n");
        }
    }
}

/// MOUNT                              list drives
/// MOUNT d path [path ...] [options]  mount a host directory, or disk or CD
///                                    images on the host or a DOS drive
/// MOUNT -u d                         unmount
///
/// DOSBox Staging's command, which took in IMGMOUNT. IMGMOUNT is the same
/// command, for the batch files made for DOSBox (see the `mount` module).
struct MountCommand;
impl ShellCommand for MountCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let cwd = std::env::current_dir().unwrap_or_default();
        let home = crate::hostdirs::home_dir();
        let disk = &cpu.bus.disk;
        let locate = |path: &str| disk.resolve_path(path);
        let guest = cpu.actor == Actor::Guest;
        let _off = guest.then(|| disk.guard.off_other_shares());
        let paths = PathContext {
            base: &cwd,
            config_dir: cpu.bus.config_dir.as_deref(),
            home: home.as_deref(),
            locate: &locate,
            guard: guest.then_some(&disk.guard),
        };
        // Host paths among the words as the host spells them.
        match tokenize(args).and_then(|tokens| parse_dos_mount_tokens(&tokens, &paths)) {
            Ok(MountCmd::List) => {
                print_string(cpu, "Drive Type    Label       Host path\r\n");
                let disk = &cpu.bus.disk;
                for info in disk.all_drives() {
                    let host = match info.root.as_ref().or(info.image.as_ref()) {
                        Some(path) => display_host_path(path),
                        None => "(built-in)".to_string(),
                    };
                    let access = if info.read_only && info.kind != DriveKind::Virtual {
                        " (read-only)".to_string()
                    } else if let Some(dir) = &info.overlay {
                        format!(" (changes in {})", display_host_path(dir))
                    } else {
                        String::new()
                    };
                    let line = format!(
                        "{:<6}{:<7} {:<11} ",
                        info.name(),
                        info.kind.name(),
                        info.label
                    );
                    print_string(cpu, &line);
                    let images = disk_number(info.image_index, info.images.len());
                    print_host_text(cpu, &format!("{}{}{}\r\n", host, images, access));
                }
            }
            Ok(MountCmd::Help) => print_string(cpu, MOUNT_USAGE),
            Ok(MountCmd::Mount(spec)) => mount(cpu, spec),
            Ok(MountCmd::Unmount(drive)) => unmount(cpu, drive),
            Ok(MountCmd::Overlay(drive, dir)) => overlay(cpu, drive, dir),
            Err(e) => {
                print_host_text(cpu, &format!("{}\r\n", e));
                print_string(cpu, MOUNT_USAGE);
            }
        }
    }
}

pub const REMOUNT_USAGE: &str = concat!(
    "Moves a mounted drive to another letter, or\r\n",
    "mounts an operating system by its name.\r\n",
    "\r\n",
    "REMOUNT from to\r\n",
    "REMOUNT os-name to\r\n",
    "\r\n",
    "  REMOUNT C D        the game on C: becomes D:, and C: is left empty\r\n",
    "  REMOUNT WIN98SE C  C: is WIN98SE.IMG (or .VHD) from the OS images\r\n",
    "                     folder; BOOT -l C starts it\r\n",
    "  REMOUNT WIN311 C   C: is WIN311.DOSZ (or .ZIP, or a folder), a\r\n",
    "                     system of files that runs on this DOS\r\n",
);

/// REMOUNT from to, or REMOUNT os-name to
struct RemountCommand;
impl ShellCommand for RemountCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let words: Vec<&str> = args.split_whitespace().collect();
        let [from, to] = words.as_slice() else {
            print_string(cpu, REMOUNT_USAGE);
            print_os_images(cpu);
            return;
        };
        let Some(to) = crate::mount::parse_drive_letter(to) else {
            print_string(cpu, REMOUNT_USAGE);
            return;
        };
        let Some(from) = crate::mount::parse_drive_letter(from) else {
            match crate::os_images::find(from) {
                Some(path) => mount(cpu, MountSpec { drive: to, path, opts: Default::default() }),
                None => {
                    print_string(cpu, &format!("There is no operating system called {}\r\n", from));
                    print_os_images(cpu);
                }
            }
            return;
        };
        match cpu.bus.remount_drive(from, to) {
            Ok(path) => print_host_text(
                cpu,
                &format!(
                    "Drive {} is now {}, from {}\r\n",
                    drive_name(from),
                    drive_name(to),
                    display_host_path(&path)
                ),
            ),
            Err(e) => print_host_text(cpu, &format!("{}\r\n", e)),
        }
    }
}

pub const SUBST_USAGE: &str = concat!(
    "Makes a directory a drive of its own.\r\n",
    "\r\n",
    "SUBST drive: path\r\n",
    "SUBST drive: /D\r\n",
    "\r\n",
    "  SUBST E: C:\\GAMES\\KEEN   E:\\ is C:\\GAMES\\KEEN\r\n",
    "\r\n",
    "If D: is free, make C:\\GAME the root of C: with these commands:\r\n",
    "  REMOUNT C D\r\n",
    "  SUBST C: D:\\GAME\r\n",
    "  C:\r\n",
);

/// SUBST drive: path, or SUBST drive: /D
struct SubstCommand;
impl ShellCommand for SubstCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let words: Vec<&str> = args.split_whitespace().collect();
        let (Some(drive), Some(target)) = (words.first().and_then(|w| crate::mount::parse_drive_letter(w)), words.get(1)) else {
            print_string(cpu, SUBST_USAGE);
            return;
        };
        if target.eq_ignore_ascii_case("/D") {
            match drive {
                DRIVE_C => {
                    cpu.bus.disk.empty_drive_c();
                    cpu.bus.sync_drive_bda();
                    print_string(cpu, "Drive C: is empty\r\n");
                }
                _ => unmount(cpu, drive),
            }
            return;
        }
        // The folder as the drive it is on has it: under its changes, if
        // it keeps them apart.
        let found = cpu.bus.disk.locate(target).filter(|(_, path)| crate::hostfs::is_dir(path));
        let Some((source, path)) = found else {
            print_string(cpu, &format!("Path not found - {}\r\n", target));
            return;
        };
        let Some(info) = cpu.bus.disk.drive_info(source) else { return };
        // C: is always there, and can be another folder; another letter
        // must be free, as in DOS.
        if drive != DRIVE_C && cpu.bus.disk.is_mounted(drive) {
            print_string(cpu, &format!("Drive {} is already in use\r\n", drive_name(drive)));
            return;
        }
        let kind = if info.kind == DriveKind::CdRom { DriveKind::CdRom } else { DriveKind::HardDisk };
        let opts = crate::disk::MountOptions { kind, read_only: info.read_only, ..Default::default() };
        match cpu.bus.mount_drive(drive, &path, opts, drive == DRIVE_C) {
            Ok(_) => print_string(cpu, &format!("Drive {} is {}\r\n", drive_name(drive), target.to_ascii_uppercase())),
            Err(e) => print_string(cpu, &format!("{}\r\n", e)),
        }
    }
}

/// The OS images there are, and where they are looked for.
fn print_os_images(cpu: &mut Cpu) {
    let images = crate::os_images::list();
    if images.is_empty() {
        print_string(cpu, "\r\nNo OS images are in:\r\n");
        for dir in crate::os_images::dirs() {
            print_host_text(cpu, &format!("  {}\r\n", display_host_path(&dir)));
        }
        return;
    }
    print_string(cpu, "\r\nOS images:\r\n");
    for (name, path) in images {
        let files = if crate::os_images::holds_files(&path) { " (files, for C:)" } else { "" };
        let path = display_host_path(&path);
        print_host_text(cpu, &format!("  {:<12} {}{}\r\n", name.to_ascii_uppercase(), path, files));
    }
}

/// " (disk 2 of 3)" for a drive mounted from a list of images.
fn disk_number(index: usize, count: usize) -> String {
    if count > 1 { format!(" (disk {} of {})", index + 1, count) } else { String::new() }
}

/// `spec` as the command line running may mount it: the player's as it
/// is, a batch file's or a program's checked (host_guard.rs).
pub(crate) fn check_mount(cpu: &mut Cpu, spec: MountSpec) -> Result<MountSpec, String> {
    if cpu.actor == Actor::Host {
        return Ok(spec);
    }
    let asked_read_only = spec.opts.read_only || spec.opts.kind == DriveKind::CdRom;
    match cpu.bus.disk.guard.check_mount(spec.drive, &spec.path, spec.opts.clone()) {
        Ok(opts) => {
            if opts.read_only && !asked_read_only {
                let name = drive_name(spec.drive);
                print_string(
                    cpu,
                    &format!("Drive {name} is read-only: -overlay DIR keeps changes in DIR\r\n"),
                );
            }
            Ok(MountSpec { opts, ..spec })
        }
        Err(e) => Err(not_mounted(cpu, &spec, e)),
    }
}

/// What to tell where `spec` of a batch file or a program can't be mounted
/// for `refused`: how the player allows it, if it is outside.
pub(crate) fn not_mounted(cpu: &mut Cpu, spec: &MountSpec, refused: String) -> String {
    if cpu.actor == Actor::Host || !refused.ends_with(OUTSIDE) {
        return refused;
    }
    let asked = crate::mount::mount_spec_value(spec, None);
    cpu.bus.log_string(&format!("[DISK] Not mounted: {refused}"));
    // The browser has no folder of the computer to give (`other_folders`).
    if cfg!(target_arch = "wasm32") {
        return format!("{refused}.\r\n{}", other_folders(cpu));
    }
    // Any program can write that file. Its messages scroll away as DOS
    // starts: the player is told over the picture too.
    if cpu.batch.runs_autoexec_bat() {
        cpu.startup.refused.push(spec.path.clone());
        // With a line for a folder that isn't there, the next start fails.
        if !crate::hostfs::is_share(&spec.path) && !crate::hostfs::exists(&spec.path) {
            let path = crate::outside_drives::shown(&display_host_path(&spec.path));
            return format!("{path} isn't there");
        }
        let line = format!("{}={asked}", crate::disk::drive_key(spec.drive));
        let line = crate::outside_drives::shown(&line);
        let file = crate::config::host_code().file;
        let file = file.map_or("your rust-dos.conf".to_string(), |f| display_host_path(&f));
        cpu.bus.notices.push((
            format!("AUTOEXEC.BAT can't mount drive {}", drive_name(spec.drive)),
            format!("If that line is yours, put  {line}  under [drives] in {file}"),
        ));
        let window = settings_window(cpu);
        return format!(
            "{refused}.\r\nIf that line is yours, put this one under [drives] in\r\n{file}:\r\n\
             {line}\r\nOr mount it in {window} under Drives,\r\n\
             where F2 keeps it for the next start"
        );
    }
    format!("{refused}.\r\n{}", other_folders(cpu))
}

/// The settings window, with the key that opens it.
fn settings_window(cpu: &Cpu) -> String {
    match &cpu.startup.settings_key {
        None => "the settings window".to_string(),
        Some(key) => format!("the settings window ({key})"),
    }
}

/// How the player gives the machine a folder that a batch file or a
/// program couldn't use.
pub(crate) fn other_folders(cpu: &Cpu) -> String {
    if cfg!(target_arch = "wasm32") {
        return "The browser has no folders of your computer. Drop files on the page to\r\n\
                put them on C:, or disk and CD images to mount them."
            .to_string();
    }
    let window = settings_window(cpu);
    format!(
        "Batch files, and what is typed once a program has run, can use only\r\n\
         what is in those folders. To use another one, open\r\n\
         {window}: Drives, then \"+ Mount a drive\"."
    )
}

fn mount(cpu: &mut Cpu, spec: MountSpec) {
    let spec = match check_mount(cpu, spec) {
        Ok(spec) => spec,
        Err(e) => return print_host_text(cpu, &format!("{}\r\n", e)),
    };
    // C: is always there; a disk image can take the host directory's place,
    // and anything the empty C: REMOUNT leaves.
    let replace = spec.drive == DRIVE_C
        && (spec.path.is_file() || cpu.bus.disk.drive_kind(DRIVE_C) == Some(DriveKind::Virtual));
    match cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts.clone(), replace) {
        Ok(path) => {
            let kind = cpu.bus.disk.drive_kind(spec.drive).map_or("", DriveKind::name);
            let count = cpu.bus.disk.drive_info(spec.drive).map_or(0, |info| info.images.len());
            let msg = format!(
                "Drive {} is mounted as {} {}{}\r\n",
                drive_name(spec.drive),
                kind,
                display_host_path(&path),
                disk_number(0, count)
            );
            print_host_text(cpu, &msg);
        }
        Err(e) => {
            let e = not_mounted(cpu, &spec, e);
            print_host_text(cpu, &format!("{}\r\n", e));
            if spec.drive == DRIVE_C && !replace && crate::hostfs::is_dir(&spec.path) {
                print_string(
                    cpu,
                    "Run MOUNT -u C, then MOUNT C with the full host path, then C:\r\n",
                );
            }
        }
    }
}

/// The drive mounted as `drive` again, with its changes going to `dir`.
fn overlay(cpu: &mut Cpu, drive: u8, dir: std::path::PathBuf) {
    let info = cpu.bus.disk.drive_info(drive);
    let Some(mut spec) = info.as_ref().filter(|i| i.root.is_some()).and_then(|i| i.mount.clone()) else {
        print_string(cpu, &format!("Drive {} isn't a mounted host directory\r\n", drive_name(drive)));
        return;
    };
    spec.opts.overlay = Some(dir.clone());
    let spec = match check_mount(cpu, spec) {
        Ok(spec) => spec,
        Err(e) => return print_host_text(cpu, &format!("{}\r\n", e)),
    };
    match cpu.bus.mount_drive(drive, &spec.path, spec.opts.clone(), true) {
        Ok(_) => {
            let dir = display_host_path(&dir);
            print_host_text(cpu, &format!("Drive {}'s changes go to {}\r\n", drive_name(drive), dir))
        }
        Err(e) => {
            let e = not_mounted(cpu, &spec, e);
            print_host_text(cpu, &format!("{}\r\n", e))
        }
    }
}

fn unmount(cpu: &mut Cpu, drive: u8) {
    match cpu.bus.shell_unmount(drive) {
        Ok(()) => print_string(cpu, &format!("Drive {} has been unmounted\r\n", drive_name(drive))),
        Err(e) => print_string(cpu, &format!("{}\r\n", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WIN alone opens the list; WIN with a program runs it, WIN.COM's
    /// switches passed over.
    /// WIN is the built-in Windows': with it off it is unknown. In a batch
    /// file it runs the program it names, and is unknown without one (an
    /// old AUTOEXEC.BAT).
    #[test]
    fn win_needs_windows_on_and_a_program_in_a_batch_file() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.enabled = false;
        assert!(z_program(&cpu, "WIN", "").is_none());
        assert!(z_program(&cpu, "WIN", "GAME").is_none());
        cpu.bus.win32.enabled = true;
        assert!(z_program(&cpu, "win", "").is_some());
        assert!(z_program(&cpu, "PROGMAN.COM", "").is_some());
        // As a batch file's last line runs: no line waits any more.
        cpu.batch.push_lines(&["WIN".to_string()]);
        assert!(cpu.batch.next_line(&[]).is_some());
        assert!(!cpu.batch.is_active());
        cpu.batch.dispatching = true;
        assert!(z_program(&cpu, "WIN", "").is_none());
        assert!(z_program(&cpu, "WIN", " /3").is_none());
        assert!(z_program(&cpu, "win", " hellcab").is_some());
    }

    /// The host's whole drive as C:, as some players type it before they
    /// start anything, or have it in their configuration's `[autoexec]`.
    /// Nothing is written there.
    #[test]
    fn mount_makes_a_whole_host_drive_c() {
        let dir = crate::test_dir::path("mount-whole-drive");
        std::fs::create_dir_all(&dir).unwrap();
        let root = std::path::absolute(&dir).unwrap().ancestors().last().unwrap().to_path_buf();
        let lines = ["MOUNT -u C".to_string(), format!("MOUNT C {}", root.display())];
        let whole = |cpu: &Cpu| {
            let drives = cpu.bus.disk.mounted_drives();
            let c = drives.iter().find(|d| d.drive == DRIVE_C).unwrap();
            let there = c.root.as_deref().unwrap();
            assert!(!c.read_only && there.parent().is_none(), "{there:?}");
            assert!(crate::config::is_inside(there, &dir), "{there:?}");
        };
        let mut typed = Cpu::new(dir.clone());
        for line in &lines {
            crate::exec::run_command_line(&mut typed, line);
        }
        whole(&typed);

        let config = format!("[autoexec]\n{}\n", lines.join("\n"));
        let mut own = Cpu::new(dir.clone());
        own.queue_host_lines(crate::config::parse(&config, &dir, None).autoexec);
        while let Some(line) = own.batch.next_line(&[]) {
            own.actor = line.by;
            crate::exec::run_command_line(&mut own, &line.text);
        }
        whole(&own);
    }

    #[test]
    fn win_runs_the_program_it_names() {
        assert_eq!(win_program(""), None);
        assert_eq!(win_program("  /3 :"), None);
        assert_eq!(win_program("SOL.EXE"), Some("SOL.EXE"));
        assert_eq!(
            win_program("/s C:\\GAME\\GAME.EXE -x "),
            Some("C:\\GAME\\GAME.EXE -x")
        );
    }

    #[test]
    fn exist_path_in_quotes_holds_spaces() {
        let line = r#""C:\Program Files\Game\GAME.EXE" SETUP.EXE /S"#;
        assert_eq!(
            first_quoted_word_in(line, IF_DELIMITERS),
            (r#""C:\Program Files\Game\GAME.EXE""#, "SETUP.EXE /S")
        );
        // A part in quotes, then a delimiter after it.
        assert_eq!(
            first_quoted_word_in(r#"C:\"Program Files"\A.EXE,X"#, IF_DELIMITERS),
            (r#"C:\"Program Files"\A.EXE"#, "X")
        );
    }

    #[test]
    fn exist_path_without_quotes_ends_at_a_delimiter() {
        // As before quotes were read: commas, semicolons and equals signs
        // end it too.
        for (line, word, rest) in [
            (r"C:\PROGRA~1\GAME.EXE SETUP.EXE", r"C:\PROGRA~1\GAME.EXE", "SETUP.EXE"),
            ("A.TXT,ECHO X", "A.TXT", "ECHO X"),
            ("=A.TXT;ECHO X", "A.TXT", "ECHO X"),
            ("A.TXT", "A.TXT", ""),
        ] {
            assert_eq!(first_quoted_word_in(line, IF_DELIMITERS), (word, rest), "{line}");
            assert_eq!(first_word_in(line, IF_DELIMITERS), (word, rest), "{line}");
        }
    }
}
