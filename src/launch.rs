//! A configuration's `[launch]` section: the program a game starts with
//! and the installer that puts it there, from which rust-dos writes the
//! commands that install the game the first time and start it every time.
//!
//! ```ini
//! [launch]
//! game=C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE
//! installer=D:\SETUP.EXE
//! ```
//!
//! starts the game with these commands, after the `[autoexec]` lines if
//! the file has any:
//!
//! ```text
//! D:
//! CD \
//! IF NOT EXIST C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE SETUP.EXE
//! C:
//! CD \PROGRA~1\MICROS~1\MONSTE~1
//! MONSTER.EXE
//! ```
//!
//! The installer runs in its own folder, as when it is started from
//! there, and the game in its. A batch file, or a name without an
//! extension, is started with `CALL`, so the commands after it run.
//! `args=` follows the game's program on its line, `installer_args=` the
//! installer on its, and `exit=true` adds `EXIT`, which closes rust-dos
//! when the game ends. Without `installer=`, the game is started as it is.
//!
//! With `installer=` and an empty `game=`, or none, the game's program
//! isn't known yet: the commands run the installer alone, at every start,
//! and the patches wait until `game=` says where the game is.
//!
//! Each `patch=` line names a patch to run once, after the installer and
//! before the game, in the order of the lines:
//!
//! ```ini
//! installer=D:\SETUP.EXE
//! patch=D:\PATCH1.EXE
//! patch=D:\PATCH2.EXE /S
//! game=C:\GAME\GAME.EXE
//! ```
//!
//! makes these commands, where `PATCHONCE` (`patch_once`) knows which
//! patches have run and starts the others from their own folders:
//!
//! ```text
//! PATCHONCE C:\GAME\GAME.EXE
//! D:
//! CD \
//! IF NOT EXIST C:\GAME\GAME.EXE SETUP.EXE
//! PATCHONCE C:\GAME\GAME.EXE D:\PATCH1.EXE
//! PATCHONCE C:\GAME\GAME.EXE D:\PATCH2.EXE /S
//! C:
//! CD \GAME
//! GAME.EXE
//! ```
//!
//! `folder=` names the folder the game runs in, for a game whose program
//! sits elsewhere: Prehistorik's `TITUS.BAT` goes to `C:\PREH` and starts
//! `..\CDRUN PREH.SQZ` there. The commands change to that folder and
//! start the program by its full path, so `game=C:\CDRUN.COM`,
//! `folder=C:\PREH` and `args=PREH.SQZ` make `C:`, `CD \PREH` and
//! `C:\CDRUN.COM PREH.SQZ`.
//!
//! The paths are DOS paths with their drive. Their folders and files may
//! have long names with spaces, which the commands put in double quotes,
//! as COMMAND.COM in Windows 95 and 98 takes them:
//!
//! ```text
//! IF NOT EXIST "C:\PROGRAM FILES\MAXIS\THE SIMS\SIMS.EXE" SETUP.EXE
//! C:
//! CD "\PROGRAM FILES\MAXIS\THE SIMS"
//! SIMS.EXE
//! ```
//!
//! A path without a space, short names such as `PROGRA~1` included, makes
//! the same commands without quotes. Only a program named after a built-in
//! command (`EDIT.COM`) gets them all the same, as the shell would run the
//! command otherwise. Characters that the command line reads as
//! redirection, or as the end of a path, are an error, with what to write
//! in their place.

use crate::disk::{DiskController, drive_letter};

/// A `[launch]` section, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    /// The game's program, a DOS path with its drive, in upper case.
    /// Empty when it isn't known yet, and only the installer runs.
    pub game: String,
    /// The installer, a DOS path with its drive, in upper case.
    pub installer: Option<String>,
    /// What follows the installer on its line.
    pub installer_args: Option<String>,
    /// The patches, each run once between the installer and the game, in
    /// this order.
    pub patches: Vec<Patch>,
    /// The folder the game runs in, a DOS path with its drive, in upper
    /// case, when it isn't the program's own.
    pub folder: Option<String>,
    /// What follows the game's program on its line.
    pub args: Option<String>,
    /// Whether rust-dos closes when the game ends.
    pub exit: bool,
}

/// A `patch=` line: a program that patches the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    /// The program, a DOS path with its drive, in upper case.
    pub program: String,
    /// What follows it on its line.
    pub args: Option<String>,
}

impl std::fmt::Display for Patch {
    /// As a `patch=` line and `PATCHONCE` have it: the path in quotes when
    /// it holds a space.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&quoted(&self.program))?;
        match &self.args {
            Some(args) => write!(f, " {}", args),
            None => Ok(()),
        }
    }
}

/// The section `lines` describes, with what is wrong with it: warnings for
/// lines that are left out, and errors that keep it from starting the
/// game. None when it names neither a game nor an installer, or has an
/// error, so that it makes no commands.
pub fn parse(lines: &[(String, String)]) -> (Option<Launch>, Vec<String>, Vec<String>) {
    let mut launch = Launch::default();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    for (key, value) in lines {
        match key.as_str() {
            "game" if value.is_empty() => launch.game.clear(),
            "game" => match dos_path(value) {
                Ok(path) => launch.game = path,
                Err(e) => errors.push(format!("[launch] game: {}", e)),
            },
            "installer" if value.is_empty() => launch.installer = None,
            "installer" => match dos_path(value) {
                Ok(path) => launch.installer = Some(path),
                Err(e) => errors.push(format!("[launch] installer: {}", e)),
            },
            "installer_args" => {
                launch.installer_args = Some(value.clone()).filter(|v| !v.is_empty());
            }
            "patch" if value.is_empty() => {}
            "patch" => match patch(value) {
                Ok(patch) if launch.patches.contains(&patch) => warnings.push(format!(
                    "[launch] patch {} is there twice: it runs once",
                    patch
                )),
                Ok(patch) => launch.patches.push(patch),
                Err(e) => errors.push(format!("[launch] patch: {}", e)),
            },
            "folder" if value.is_empty() => launch.folder = None,
            "folder" => match dos_folder(value) {
                Ok(path) => launch.folder = Some(path),
                Err(e) => errors.push(format!("[launch] folder: {}", e)),
            },
            "args" => launch.args = Some(value.clone()).filter(|v| !v.is_empty()),
            "exit" => match crate::config::parse_bool(value) {
                Some(on) => launch.exit = on,
                None => warnings.push(format!("[launch] invalid exit '{}' (true or false)", value)),
            },
            _ => warnings.push(format!("[launch] unknown setting '{}'", key)),
        }
    }
    if launch.installer_args.is_some() && launch.installer.is_none() && errors.is_empty() {
        warnings.push("[launch] installer_args without installer= does nothing".to_string());
    }
    let (_, _, name) = split_or_empty(&launch.game);
    let tested = launch.installer.is_some() || !launch.patches.is_empty();
    if tested && !name.is_empty() && !name.contains('.') {
        errors.push(format!(
            "[launch] game: {} needs its extension (.EXE) for the install test",
            launch.game
        ));
        return (None, warnings, errors);
    }
    if launch.game.is_empty() && launch.installer.is_none() && errors.is_empty() {
        if !lines.is_empty() {
            errors.push(
                "[launch] has no game= (the program that starts the game), and no installer= to \
                 run without it"
                    .to_string(),
            );
        }
        return (None, warnings, errors);
    }
    if !errors.is_empty() {
        return (None, warnings, errors);
    }
    if launch.game.is_empty() && !launch.patches.is_empty() {
        warnings.push(
            "[launch] has no game= yet: its patches run at the first start after you put the \
             game's program there"
                .to_string(),
        );
    }
    (Some(launch), warnings, errors)
}

/// The installer, its arguments and the patches of the section `lines`,
/// whatever else is wrong with it. An error for a `patch=` line that
/// doesn't read, which the section that takes this one's place would lose.
pub(crate) fn setup_of(lines: &[(String, String)]) -> Result<Launch, String> {
    let mut launch = Launch::default();
    for (key, value) in lines {
        match key.as_str() {
            "installer" => launch.installer = dos_path(value).ok(),
            "installer_args" => {
                launch.installer_args = Some(value.clone()).filter(|v| !v.is_empty());
            }
            "patch" if value.is_empty() => {}
            "patch" => match patch(value) {
                Ok(patch) => launch.patches.push(patch),
                Err(e) => return Err(format!("[launch] patch: {}", e)),
            },
            _ => {}
        }
    }
    Ok(launch)
}

/// `value` as a DOS path to a file: with its drive and a backslash after
/// it, forward slashes made backslashes, in upper case.
pub fn dos_path(value: &str) -> Result<String, String> {
    let path = checked(value, r"C:\GAME\GAME.EXE")?;
    if path.ends_with('\\') {
        return Err(format!(
            "'{}' is a folder: name the program in it, such as {}GAME.EXE",
            value.trim(),
            path
        ));
    }
    Ok(path)
}

/// What a `patch=` line `value` starts. A path may hold spaces, as
/// `installer=`'s may, so the program ends at the first `.EXE`, `.COM` or
/// `.BAT` that a space or the end of the line follows, and the rest is its
/// arguments. Quotes around the path say where it ends too, for a folder
/// named like a program (`"D:\OLD.EXE FILES\PATCH.EXE" /S`).
///
/// A redirection or a pipe among the arguments is an error: the command
/// line takes it for `PATCHONCE`'s own, so the patch would run without it
/// and be noted without it.
fn patch(value: &str) -> Result<Patch, String> {
    let value = value.trim();
    let (path, args) = match value.strip_prefix('"') {
        Some(rest) => match rest.split_once('"') {
            Some((path, args)) if args.is_empty() || args.starts_with(char::is_whitespace) => {
                (path, args)
            }
            Some(_) => {
                return Err(format!(
                    "'{}' needs a space between the path's closing quote and the arguments",
                    value
                ));
            }
            None => return Err(format!("'{}' lacks the quote that ends the path", value)),
        },
        None => value.split_at(program_end(value).unwrap_or(value.len())),
    };
    let program = dos_path(path)?;
    if !is_program(&program) {
        return Err(format!(
            "'{}' names no program: write its full DOS path with its extension (.EXE, .COM or \
             .BAT) and its arguments after a space, such as D:\\PATCH.EXE /S",
            value
        ));
    }
    let args = args.trim();
    if crate::exec::take_redirections(args).0 != args {
        return Err(format!(
            "'{}' has a '<', '>' or '|' in its arguments: put the command in a batch file beside \
             the patch and name that",
            value
        ));
    }
    Ok(Patch { program, args: (!args.is_empty()).then(|| args.to_string()) })
}

/// Where the program's path at the start of `line` ends, which may hold
/// spaces: after the first name of a program that a space or the end of
/// the line follows.
fn program_end(line: &str) -> Option<usize> {
    line.char_indices()
        .filter(|(_, c)| c.is_whitespace())
        .map(|(at, _)| at)
        .chain([line.len()])
        .find(|&end| is_program(&line[..end]))
}

/// Whether the last name of `path` has the extension of a program that
/// the prompt runs (`exec::find_program`).
fn is_program(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && ["EXE", "COM", "BAT"].iter().any(|e| extension.eq_ignore_ascii_case(e))
    })
}

/// `value` as a DOS path to a folder, as `dos_path` reads a file's,
/// without the backslash at its end unless it is the root (`C:\`).
pub fn dos_folder(value: &str) -> Result<String, String> {
    let path = checked(value, r"C:\GAME")?;
    match path.trim_end_matches('\\') {
        drive if drive.len() == 2 => Ok(format!("{}\\", drive)),
        folder => Ok(folder.to_string()),
    }
}

/// `value` as a full DOS path, forward slashes made backslashes, in upper
/// case; an error, with `example` of a full path, for one that isn't, or
/// that holds a character the commands can't take.
fn checked(value: &str, example: &str) -> Result<String, String> {
    let path = value.trim().trim_matches('"').replace('/', "\\").to_ascii_uppercase();
    let bytes = path.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return Err(format!("'{}' isn't a full DOS path, such as {}", value.trim(), example));
    }
    // Spaces go in quotes, but a tab or a line break would split the line.
    if path.contains(|c: char| c.is_whitespace() && c != ' ') {
        return Err(format!("'{}' has a tab or a line break: write spaces", value.trim()));
    }
    // The drive's colon is the only one a full path holds.
    if let Some(c) = path[2..].chars().find(|c| r#"*?"<>|:"#.contains(*c)) {
        return Err(format!(
            "'{}' has a '{}', which file names can't hold: write the name as DIR shows it",
            value.trim(),
            c
        ));
    }
    // Long names may hold these and short names can't. Commands that
    // don't read quotes take `,;=` for the end of a word and `+` for
    // COPY's joining of files, so the short name works everywhere.
    if let Some(c) = path[2..].chars().find(|c| ",;=+[]".contains(*c)) {
        return Err(format!(
            "'{}' has a '{}', which DOS names can't hold: write the short name of the \
             folder or file that holds it, as DIR at the rust-dos prompt shows it",
            value.trim(),
            c
        ));
    }
    Ok(path)
}

/// `CALL ` before the program `name` when it is a batch file, or may be
/// one (it has no extension), so that the commands after it run: a batch
/// file started without it ends the commands.
fn call(name: &str) -> &'static str {
    let batch = match name.rsplit_once('.') {
        Some((_, extension)) => extension.eq_ignore_ascii_case("BAT"),
        None => true,
    };
    if batch { "CALL " } else { "" }
}

/// `text` as the batch lines read it back: they take `%` for the start of
/// a variable, and `%%` for `%`.
fn literal(text: &str) -> String {
    text.replace('%', "%%")
}

/// `text` in double quotes when it holds a space, so that the command
/// line reads it as one word; else as it is, so that a path of short
/// names makes the commands it always did.
fn quoted(text: &str) -> String {
    if text.contains(' ') { format!("\"{}\"", text) } else { text.to_string() }
}

/// The batch lines that start the program file `name`, as the host has
/// the name, in the root of the drive `drive`, a mounted host folder.
///
/// A name with a blank goes by its DOS name, which a batch file that runs
/// itself again by its `%0` can put anywhere on a line. So does one with a
/// letter beyond ASCII, which the prompt has as a code page 437 byte and
/// the folder doesn't match, or with a quote, which no quotes keep.
pub fn program_commands(disk: &DiskController, drive: u8, name: &str) -> Vec<String> {
    let letter = drive_letter(drive);
    let alias = if name.is_ascii() && !name.contains([' ', '\t', '"']) {
        None
    } else {
        // The file may be newer than what the drive last read.
        disk.look_again();
        disk.long_names(&format!("{letter}:\\")).and_then(|names| {
            // A path typed on the host's command line may have another
            // case than the file.
            names
                .iter()
                .find(|(long, _)| long == name)
                .or_else(|| {
                    names
                        .iter()
                        .find(|(long, _)| long.eq_ignore_ascii_case(name))
                })
                .map(|(_, short)| short.clone())
        })
    };
    let program = program_line(alias.as_deref().unwrap_or(name));
    vec![format!("{letter}:"), "CD \\".to_string(), program]
}

/// The batch line that starts the program file `name`, in the current
/// folder or by its path. A host's file name may hold what the shell
/// takes for the end of the program's name or for something else: a space
/// or `=` (`Setup (1).exe`, `A=B.EXE`), a built-in's name, alone or
/// before the dot (`EDIT`, `EDIT.EXE`), a redirection, or the `@` that
/// hides a batch line's echo. Such a name goes in quotes, which keep it
/// whole and never name a built-in. Any other goes without, so that a
/// batch file's `%0` has quotes only where the name needs them.
fn program_line(name: &str) -> String {
    literal(&command_name(name))
}

/// `program_line` for a command line that isn't read as a batch line,
/// where `%` stands for itself.
fn command_name(name: &str) -> String {
    // `@` and a label's `:` count at the start of a batch line only. The
    // shell's own readers say what the rest of the name does.
    let whole = !name.starts_with(['@', ':'])
        && crate::exec::take_redirections(name).0 == name
        && crate::command::split_command(name) == (name, "")
        && !crate::command::is_builtin(name);
    if whole { name.to_string() } else { format!("\"{}\"", name) }
}

/// How the program `path`, a full DOS path, is started from its own
/// folder, as typed at the prompt: the lines that go to its drive and to
/// its folder, and its name.
pub(crate) fn from_its_folder(path: &str) -> [String; 3] {
    let (drive, folder, name) = split(path);
    [drive.to_string(), format!("CD {}", quoted(folder)), command_name(name)]
}

/// `split`, for a path that may be empty.
fn split_or_empty(path: &str) -> (&str, &str, &str) {
    if path.len() < 3 { ("", "", "") } else { split(path) }
}

/// The drive (`C:`), the folder (`\GAMES\DOOM`, `\` for the root) and the
/// file's name of the full DOS path `path`.
pub(crate) fn split(path: &str) -> (&str, &str, &str) {
    let (drive, rest) = path.split_at(2);
    match rest.rfind('\\') {
        Some(0) => (drive, "\\", &rest[1..]),
        Some(at) => (drive, &rest[..at], &rest[at + 1..]),
        None => (drive, "\\", rest),
    }
}

impl Launch {
    /// Whether this starts what `other` does: the same program in the same
    /// folder with the same arguments. What sets the game up before, the
    /// installer and the patches, may differ.
    pub fn starts_as(&self, other: &Launch) -> bool {
        self.game == other.game
            && self.folder == other.folder
            && self.args == other.args
            && self.exit == other.exit
    }

    /// Take the patches of `had`, the section this one replaces, and the
    /// installer's arguments if both have the same installer.
    pub fn keep_setup(&mut self, had: &Launch) {
        self.patches.clone_from(&had.patches);
        if self.installer == had.installer {
            self.installer_args.clone_from(&had.installer_args);
        }
    }

    /// The commands that install the game if its program isn't there and
    /// then start it. Without a game yet, those that run the installer,
    /// after which the prompt stays, whatever `exit` says of the game.
    pub fn commands(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.game.is_empty() {
            if let Some(installer) = &self.installer {
                let (drive, folder, name) = split(installer);
                let run = format!("{}{}", call(name), program_line(name));
                lines.push(drive.to_string());
                lines.push(format!("CD {}", quoted(&literal(folder))));
                lines.push(match &self.installer_args {
                    Some(args) => format!("{} {}", run, args),
                    None => run,
                });
            }
            return lines;
        }
        let game = quoted(&literal(&self.game));
        // A game that is gone gets its patches again after the installer.
        if !self.patches.is_empty() {
            lines.push(format!("PATCHONCE {}", game));
        }
        if let Some(installer) = &self.installer {
            let (drive, folder, name) = split(installer);
            lines.push(drive.to_string());
            lines.push(format!("CD {}", quoted(&literal(folder))));
            let run = format!("IF NOT EXIST {} {}{}", game, call(name), program_line(name));
            lines.push(match &self.installer_args {
                Some(args) => format!("{} {}", run, args),
                None => run,
            });
        }
        for patch in &self.patches {
            let program = quoted(&literal(&patch.program));
            let run = format!("PATCHONCE {} {}", game, program);
            lines.push(match &patch.args {
                Some(args) => format!("{} {}", run, args),
                None => run,
            });
        }
        // The game runs in its own folder, by its name, unless `folder`
        // names another: there, by its full path.
        let (drive, folder) = match self.runs_elsewhere() {
            Some(other) => other.split_at(2),
            None => {
                let (drive, folder, _) = split(&self.game);
                (drive, folder)
            }
        };
        lines.push(drive.to_string());
        lines.push(format!("CD {}", quoted(&literal(folder))));
        lines.push(self.game_command());
        if self.exit {
            lines.push("EXIT".to_string());
        }
        lines
    }

    /// The line of `commands` that starts the game.
    pub fn game_command(&self) -> String {
        let (_, _, name) = split(&self.game);
        let program = if self.runs_elsewhere().is_some() { &self.game } else { name };
        let program = format!("{}{}", call(name), program_line(program));
        match &self.args {
            Some(args) => format!("{} {}", program, args),
            None => program,
        }
    }

    /// The folder the game runs in, from `folder`, when it isn't the one
    /// that holds the game's program.
    fn runs_elsewhere(&self) -> Option<&str> {
        let folder = self.folder.as_deref()?;
        let (drive, own, _) = split(&self.game);
        (folder != format!("{}{}", drive, own)).then_some(folder)
    }

    /// The game's program's name and its arguments: the command the games
    /// list shows.
    pub fn command(&self) -> String {
        let (_, _, name) = split(&self.game);
        match &self.args {
            Some(args) => format!("{} {}", name, args),
            None => name.to_string(),
        }
    }

    /// The section as a configuration file writes it, ending in a blank
    /// line.
    pub fn to_section(&self) -> String {
        let mut text = "[launch]\n".to_string();
        let given = [
            ("game", Some(&self.game)),
            ("folder", self.folder.as_ref()),
            ("installer", self.installer.as_ref()),
            ("installer_args", self.installer_args.as_ref()),
            ("args", self.args.as_ref()),
        ];
        for (key, value) in given {
            if let Some(value) = value {
                let value = crate::config::on_its_line(value);
                text.push_str(&format!("{}={}\n", key, value));
            }
        }
        for patch in &self.patches {
            let value = crate::config::on_its_line(&patch.to_string());
            text.push_str(&format!("patch={}\n", value));
        }
        if self.exit {
            text.push_str("exit=true\n");
        }
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// The shell takes the whole of a dropped file's name for the
    /// program: a second download is `Setup (1).exe`, and `EDIT.EXE` is
    /// the file and not the built-in EDIT.
    #[test]
    fn a_host_file_name_is_one_command() {
        for name in [
            "DOOM.EXE",
            "My Setup (1).exe",
            "A=B.EXE",
            "A,B;C.EXE",
            "100%.EXE",
            "%PATH%.EXE",
            "EDIT.EXE",
            "Copy.of.Game.exe",
            "@GAME.EXE",
            ":GAME.EXE",
            "A>B.EXE",
            "A<B.EXE",
            "A|B.EXE",
        ] {
            // As the shell reads a batch line it runs.
            let mut batch = crate::batch::Batch::default();
            batch.append_lines([program_line(name)], crate::host_guard::Actor::Guest);
            let line = batch.next_line(&[]).expect("a line to run").text;
            assert_eq!(crate::exec::split_pipes(&line), [&*line], "{name}");
            let (command, redirect) = crate::exec::take_redirections(&line);
            assert_eq!(redirect, crate::exec::Redirections::default(), "{name}");
            let (program, rest) = crate::command::split_command(&command);
            assert_eq!(crate::command::unquote(program), name, "{line}");
            assert_eq!(rest, "", "{line}");
        }
        // Quotes only where the name needs them.
        assert_eq!(program_line("DOOM.EXE"), "DOOM.EXE");
        assert_eq!(program_line("100%.EXE"), "100%%.EXE");
    }

    /// Each value stays on its line, whatever a shortcut's arguments hold.
    #[test]
    fn a_line_break_in_the_arguments_doesnt_end_their_line() {
        let launch = Launch {
            game: "C:\\GAME.EXE".to_string(),
            args: Some("-a\r\n\n[drives]\nE=/other".to_string()),
            ..Default::default()
        };
        let text = launch.to_section();
        assert_eq!(text, "[launch]\ngame=C:\\GAME.EXE\nargs=-a   [drives] E=/other\n\n");
    }

    /// A name that a command line would split, or that code page 437
    /// changes, goes by its DOS name.
    #[test]
    fn a_host_program_starts_by_a_name_that_dos_finds() {
        let dir = std::path::PathBuf::from("target/test_launch_program");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let names = [
            ("My Setup (1).exe", "MYSETU~1.EXE"),
            ("Müller.exe", "MLLER~1.EXE"),
            ("LongProgram.exe", "LongProgram.exe"),
            ("A=B.EXE", "\"A=B.EXE\""),
            ("EDIT.EXE", "\"EDIT.EXE\""),
        ];
        for (name, _) in names {
            std::fs::write(dir.join(name), "MZ").unwrap();
        }
        let disk = DiskController::new(dir);
        for (name, line) in names {
            let commands = program_commands(&disk, crate::disk::DRIVE_C, name);
            assert_eq!(commands, ["C:", "CD \\", line]);
            assert!(disk.is_program_file(&crate::command::unquote(line)), "{line}");
        }
    }

    #[test]
    fn installs_then_starts() {
        let (launch, warnings, errors) = parse(&lines(&[
            ("game", r"C:\Progra~1\Micros~1\Monste~1\Monster.EXE"),
            ("installer", r"D:\SETUP.EXE"),
        ]));
        assert!(warnings.is_empty() && errors.is_empty(), "{warnings:?} {errors:?}");
        assert_eq!(
            launch.unwrap().commands(),
            [
                "D:",
                r"CD \",
                r"IF NOT EXIST C:\PROGRA~1\MICROS~1\MONSTE~1\MONSTER.EXE SETUP.EXE",
                "C:",
                r"CD \PROGRA~1\MICROS~1\MONSTE~1",
                "MONSTER.EXE",
            ]
        );
    }

    /// A game or an installer named after a built-in command is the file,
    /// and not the command, also without its extension.
    #[test]
    fn a_built_ins_name_is_the_file() {
        let (launch, _, _) = parse(&lines(&[
            ("game", r"C:\GAME\EDIT.COM"),
            ("installer", r"D:\COPY.BAT"),
            ("args", "-x"),
        ]));
        assert_eq!(
            launch.unwrap().commands(),
            [
                "D:",
                r"CD \",
                r#"IF NOT EXIST C:\GAME\EDIT.COM CALL "COPY.BAT""#,
                "C:",
                r"CD \GAME",
                r#""EDIT.COM" -x"#,
            ]
        );
        let (launch, _, _) = parse(&lines(&[("game", r"C:\GAME\EDIT")]));
        assert_eq!(launch.unwrap().commands()[2], r#"CALL "EDIT""#);
    }

    #[test]
    fn installer_in_a_folder_runs_there() {
        let (launch, _, _) = parse(&lines(&[
            ("game", r"C:\RALLY95.EXE"),
            ("installer", "d:/setup/install.exe"),
            ("args", "-window"),
            ("exit", "true"),
        ]));
        assert_eq!(
            launch.unwrap().commands(),
            [
                "D:",
                r"CD \SETUP",
                r"IF NOT EXIST C:\RALLY95.EXE INSTALL.EXE",
                "C:",
                r"CD \",
                "RALLY95.EXE -window",
                "EXIT",
            ]
        );
    }

    #[test]
    fn without_an_installer_only_starts() {
        let (launch, _, _) = parse(&lines(&[("game", r"C:\GAMES\DOOM\DOOM.EXE")]));
        let launch = launch.unwrap();
        assert_eq!(launch.commands(), ["C:", r"CD \GAMES\DOOM", "DOOM.EXE"]);
        assert_eq!(launch.command(), "DOOM.EXE");
    }

    #[test]
    fn batch_files_are_called() {
        // So that EXIT, after the batch file, runs: a batch file started
        // without CALL ends the commands. A name without an extension may
        // be one.
        for (game, line) in [(r"C:\GAME\RUN.BAT", "CALL RUN.BAT"), (r"C:\GAME\RUN", "CALL RUN")] {
            let (launch, _, _) = parse(&lines(&[("game", game), ("exit", "true")]));
            assert_eq!(launch.unwrap().commands()[2..], [line, "EXIT"]);
        }
    }

    #[test]
    fn a_batch_installer_is_called() {
        // Without CALL the installer's batch file would end the commands,
        // and the game wouldn't start after the install.
        let (launch, _, _) =
            parse(&lines(&[("game", r"C:\GAME\GAME.EXE"), ("installer", r"D:\INSTALL.BAT")]));
        assert_eq!(
            launch.unwrap().commands()[2],
            r"IF NOT EXIST C:\GAME\GAME.EXE CALL INSTALL.BAT"
        );
    }

    #[test]
    fn a_percent_sign_stays_in_the_path() {
        // The batch lines read %...% as a variable, and %% as %.
        let (launch, _, _) = parse(&lines(&[("game", r"C:\100%\GAME.EXE")]));
        assert_eq!(launch.unwrap().commands(), ["C:", r"CD \100%%", "GAME.EXE"]);
    }

    #[test]
    fn long_names_with_spaces_go_in_quotes() {
        let (launch, warnings, errors) = parse(&lines(&[
            ("game", r"C:\Program Files\Maxis\The Sims\Sims.exe"),
            ("installer", r"D:\SETUP.EXE"),
        ]));
        assert!(warnings.is_empty() && errors.is_empty(), "{warnings:?} {errors:?}");
        let launch = launch.unwrap();
        assert_eq!(
            launch.commands(),
            [
                "D:",
                r"CD \",
                r#"IF NOT EXIST "C:\PROGRAM FILES\MAXIS\THE SIMS\SIMS.EXE" SETUP.EXE"#,
                "C:",
                r#"CD "\PROGRAM FILES\MAXIS\THE SIMS""#,
                "SIMS.EXE",
            ]
        );
        assert_eq!(launch.command(), "SIMS.EXE");
    }

    #[test]
    fn short_and_long_names_mix() {
        let (launch, _, errors) = parse(&lines(&[
            ("game", r"C:\PROGRA~1\Maxis\The Sims\SIMS.EXE"),
            ("installer", r"D:\SETUP.EXE"),
        ]));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            launch.unwrap().commands()[2..],
            [
                r#"IF NOT EXIST "C:\PROGRA~1\MAXIS\THE SIMS\SIMS.EXE" SETUP.EXE"#,
                "C:",
                r#"CD "\PROGRA~1\MAXIS\THE SIMS""#,
                "SIMS.EXE",
            ]
        );
    }

    #[test]
    fn program_and_installer_names_with_spaces_go_in_quotes() {
        let (launch, _, errors) = parse(&lines(&[
            ("game", r"C:\My Game\Run Me.bat"),
            ("installer", r"D:\Install Me.exe"),
            ("args", "-x"),
        ]));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            launch.unwrap().commands(),
            [
                "D:",
                r"CD \",
                r#"IF NOT EXIST "C:\MY GAME\RUN ME.BAT" "INSTALL ME.EXE""#,
                "C:",
                r#"CD "\MY GAME""#,
                r#"CALL "RUN ME.BAT" -x"#,
            ]
        );
    }

    #[test]
    fn install_test_needs_the_extension() {
        for line in [("installer", r"D:\SETUP.EXE"), ("patch", r"D:\PATCH.EXE")] {
            let (launch, _, errors) = parse(&lines(&[("game", r"C:\GAME\GAME"), line]));
            assert!(launch.is_none() && errors[0].contains("extension"), "{errors:?}");
        }
    }

    /// The commands of a game with everything between its installer and
    /// its start: the installer's arguments, and the patches in the order
    /// of their lines, wherever these stand.
    #[test]
    fn patches_run_between_the_installer_and_the_game() {
        let (launch, warnings, errors) = parse(&lines(&[
            ("patch", r"D:\PATCH1.EXE"),
            ("game", r"C:\My Game\GAME.EXE"),
            ("installer", r"D:\SETUP.EXE"),
            ("installer_args", "/S"),
            ("patch", r"d:/my patches/100%.exe /S -dir C:\X"),
        ]));
        assert!(warnings.is_empty() && errors.is_empty(), "{warnings:?} {errors:?}");
        assert_eq!(
            launch.unwrap().commands(),
            [
                r#"PATCHONCE "C:\MY GAME\GAME.EXE""#,
                "D:",
                r"CD \",
                r#"IF NOT EXIST "C:\MY GAME\GAME.EXE" SETUP.EXE /S"#,
                r#"PATCHONCE "C:\MY GAME\GAME.EXE" D:\PATCH1.EXE"#,
                r#"PATCHONCE "C:\MY GAME\GAME.EXE" "D:\MY PATCHES\100%%.EXE" /S -dir C:\X"#,
                "C:",
                r#"CD "\MY GAME""#,
                "GAME.EXE",
            ]
        );
    }

    /// Where a patch's path ends and its arguments begin.
    #[test]
    fn a_patch_line_is_its_program_and_its_arguments() {
        for (value, program, args) in [
            (r"D:\PATCH.EXE", r"D:\PATCH.EXE", None),
            (r"D:\PATCH.EXE  /S A.EXE", r"D:\PATCH.EXE", Some("/S A.EXE")),
            (r"D:\My Patches\Patch 1.exe /S", r"D:\MY PATCHES\PATCH 1.EXE", Some("/S")),
            (r"D:\V1.2 UP.BAT C:\GAME", r"D:\V1.2 UP.BAT", Some(r"C:\GAME")),
            (r#""D:\OLD.EXE FILES\P.COM" x"#, r"D:\OLD.EXE FILES\P.COM", Some("x")),
            (r#"D:\PATCH.EXE "A>B""#, r"D:\PATCH.EXE", Some(r#""A>B""#)),
        ] {
            let expected = Patch { program: program.into(), args: args.map(str::to_string) };
            assert_eq!(patch(value), Ok(expected), "{value}");
        }
        for (value, part) in [
            (r"PATCH.EXE", "full DOS path"),
            (r"D:\PATCH /S", "extension"),
            (r"D:\PATCH.EXE/S", "after a space"),
            (r"D:\PATCH.ZIP", "extension"),
            (r#""D:\PATCH.EXE"#, "lacks the quote"),
            (r#""D:\PATCH.EXE"/S"#, "needs a space"),
            (r"D:\PATCH.EXE <D:\KEYS.TXT", "batch file"),
            (r"D:\PATCH.EXE /S >NUL", "batch file"),
            (r"D:\PATCH.EXE /S | MORE", "batch file"),
        ] {
            let (launch, _, errors) =
                parse(&lines(&[("game", r"C:\GAME\GAME.EXE"), ("patch", value)]));
            assert!(launch.is_none(), "{value}");
            assert!(errors.len() == 1 && errors[0].contains(part), "{value}: {errors:?}");
        }
    }

    #[test]
    fn lines_that_do_nothing_warn() {
        let (launch, warnings, _) = parse(&lines(&[
            ("game", r"C:\GAME\GAME.EXE"),
            ("installer_args", "/S"),
            ("patch", r"D:\PATCH.EXE"),
            ("patch", r"d:\patch.exe"),
            ("patch", ""),
        ]));
        assert_eq!(launch.unwrap().patches.len(), 1);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn bad_paths_are_errors() {
        for (value, part) in [
            (r"GAME.EXE", "full DOS path"),
            (r"C:\GAME\", "folder"),
            (r"C:\GAME>NUL\GAME.EXE", "can't hold"),
            (r"C:\GAME\A;B.EXE", "short name"),
            (r"C:\MY+GAME\GAME.EXE", "short name"),
            ("C:\\MY\tGAME\\GAME.EXE", "tab"),
        ] {
            let (launch, _, errors) = parse(&lines(&[("game", value)]));
            assert!(launch.is_none(), "{value}");
            assert!(errors.len() == 1 && errors[0].contains(part), "{value}: {errors:?}");
        }
        for section in [[("game", ""), ("args", "-x")], [("game", ""), ("patch", r"D:\P.EXE")]] {
            let (launch, _, errors) = parse(&lines(&section));
            assert!(launch.is_none() && errors[0].contains("no game="), "{errors:?}");
        }
        // The installer doesn't run with a mistake in the game's path.
        let (launch, _, errors) =
            parse(&lines(&[("game", "GAME.EXE"), ("installer", r"D:\SETUP.EXE")]));
        assert!(launch.is_none() && errors[0].contains("full DOS path"), "{errors:?}");
    }

    /// With the game's program not known yet, only the installer runs, from
    /// its folder, and nothing closes rust-dos after it. It was an error,
    /// and rust-dos didn't start (#5758).
    #[test]
    fn without_a_game_yet_only_the_installer_runs() {
        let setup = [
            ("installer", r"D:\Setup Files\INSTALL.BAT"),
            ("installer_args", "/S"),
            ("exit", "true"),
        ];
        let empty = [&[("game", "")], &setup[..]].concat();
        for section in [&setup[..], &empty] {
            let (launch, warnings, errors) = parse(&lines(section));
            assert!(warnings.is_empty() && errors.is_empty(), "{warnings:?} {errors:?}");
            assert_eq!(
                launch.unwrap().commands(),
                ["D:", r#"CD "\SETUP FILES""#, "CALL INSTALL.BAT /S"]
            );
        }
        // The patches need the game's folder: they wait, and it says so.
        let (launch, warnings, errors) =
            parse(&lines(&[("installer", r"D:\SETUP.EXE"), ("patch", r"D:\PATCH.EXE")]));
        assert_eq!(launch.unwrap().commands(), ["D:", r"CD \", "SETUP.EXE"]);
        assert!(errors.is_empty() && warnings[0].contains("patches"), "{warnings:?}");
    }

    /// The configuration runs those commands, and has no game that the
    /// almanac or a report could take the installer for.
    #[test]
    fn a_configuration_without_a_game_yet_has_none() {
        let text = "[autoexec]\nSET A=B\n[launch]\ngame=\ninstaller=D:\\SETUP.EXE\n";
        let config = crate::config::parse(text, std::path::Path::new("/"), None);
        assert!(config.errors.is_empty(), "{:?}", config.errors);
        assert_eq!(config.launch, None);
        assert_eq!(config.installs.unwrap().installer.as_deref(), Some(r"D:\SETUP.EXE"));
        assert_eq!(config.autoexec, ["SET A=B", "D:", r"CD \", "SETUP.EXE"]);
    }

    #[test]
    fn unknown_keys_warn() {
        let (launch, warnings, errors) =
            parse(&lines(&[("game", r"C:\A.EXE"), ("cd", r"\X"), ("exit", "maybe")]));
        assert!(launch.is_some() && errors.is_empty());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn an_empty_section_is_an_error() {
        let config = crate::config::parse("[launch]\n", std::path::Path::new("/"), None);
        assert!(config.launch.is_none());
        assert!(config.errors.iter().any(|e| e.contains("no game=")), "{:?}", config.errors);
    }

    #[test]
    fn section_reads_back() {
        for (game, folder) in [
            (r"C:\SIERRA\OUTPOST2\OUTPOST2.EXE", None),
            (r"C:\PROGRAM FILES\THE GAME\GAME.EXE", None),
            (r"C:\CDRUN.COM", Some(r"C:\PREH")),
            (r"C:\CDRUN.COM", Some(r"C:\")),
        ] {
            let launch = Launch {
                game: game.to_string(),
                folder: folder.map(str::to_string),
                installer: Some(r"D:\SETUP.EXE".to_string()),
                installer_args: Some("/S /D=C:\\GAME".to_string()),
                patches: vec![
                    Patch { program: r"D:\PATCH1.EXE".to_string(), args: None },
                    Patch {
                        program: r"D:\OLD.EXE FILES\PATCH 2.EXE".to_string(),
                        args: Some("/S \"A  B\"".to_string()),
                    },
                ],
                args: Some("-nocd".to_string()),
                exit: true,
            };
            let text = launch.to_section();
            let config = crate::config::parse(&text, std::path::Path::new("/"), None);
            assert_eq!(config.launch.as_ref(), Some(&launch), "{text}");
        }
    }

    #[test]
    fn runs_in_another_folder() {
        // Prehistorik's TITUS.BAT: CD PREH, then ..\CDRUN PREH.SQZ. The
        // game reads its files from C:\PREH, and CDRUN.COM is in C:\.
        let (launch, warnings, errors) = parse(&lines(&[
            ("game", r"C:\CDRUN.COM"),
            ("folder", r"c:/preh/"),
            ("args", "PREH.SQZ"),
            ("exit", "true"),
        ]));
        assert!(warnings.is_empty() && errors.is_empty(), "{warnings:?} {errors:?}");
        let launch = launch.unwrap();
        assert_eq!(launch.folder.as_deref(), Some(r"C:\PREH"));
        assert_eq!(launch.commands(), ["C:", r"CD \PREH", r"C:\CDRUN.COM PREH.SQZ", "EXIT"]);
        assert_eq!(launch.command(), "CDRUN.COM PREH.SQZ");
    }

    #[test]
    fn another_folder_with_an_installer_and_long_names() {
        // The install test looks for the program, the game runs in the
        // folder, by the program's full path, in quotes for its space.
        let (launch, _, errors) = parse(&lines(&[
            ("game", r"C:\My Game\Bin\Run Me.bat"),
            ("folder", r"C:\My Game\Data"),
            ("installer", r"D:\SETUP.EXE"),
        ]));
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            launch.unwrap().commands(),
            [
                "D:",
                r"CD \",
                r#"IF NOT EXIST "C:\MY GAME\BIN\RUN ME.BAT" SETUP.EXE"#,
                "C:",
                r#"CD "\MY GAME\DATA""#,
                r#"CALL "C:\MY GAME\BIN\RUN ME.BAT""#,
            ]
        );
    }

    #[test]
    fn folder_on_another_drive_or_the_root() {
        let commands = |folder: &str| {
            let (launch, _, errors) =
                parse(&lines(&[("game", r"C:\GAME\GAME.EXE"), ("folder", folder)]));
            assert!(errors.is_empty(), "{errors:?}");
            launch.unwrap().commands()
        };
        assert_eq!(commands(r"D:\DATA"), ["D:", r"CD \DATA", r"C:\GAME\GAME.EXE"]);
        assert_eq!(commands(r"C:\"), ["C:", r"CD \", r"C:\GAME\GAME.EXE"]);
        // The program's own folder makes the commands it makes without
        // folder=.
        assert_eq!(commands(r"C:\GAME\"), ["C:", r"CD \GAME", "GAME.EXE"]);
        let (launch, _, _) = parse(&lines(&[("game", r"C:\GAME.EXE"), ("folder", r"C:\")]));
        assert_eq!(launch.unwrap().commands(), ["C:", r"CD \", "GAME.EXE"]);
        // An empty folder= is the program's own.
        let (launch, _, _) = parse(&lines(&[("game", r"C:\GAME\GAME.EXE"), ("folder", "")]));
        assert_eq!(launch.unwrap().commands(), ["C:", r"CD \GAME", "GAME.EXE"]);
    }

    #[test]
    fn bad_folders_are_errors() {
        for (value, part) in [
            (r"PREH", r"such as C:\GAME"),
            (r"..\PREH", "full DOS path"),
            (r"C:\A;B", "short name"),
            (r"C:\A>B", "can't hold"),
        ] {
            let (launch, _, errors) =
                parse(&lines(&[("game", r"C:\CDRUN.COM"), ("folder", value)]));
            assert!(launch.is_none(), "{value}");
            assert!(errors.len() == 1 && errors[0].contains(part), "{value}: {errors:?}");
            assert!(errors[0].starts_with("[launch] folder:"), "{errors:?}");
        }
    }
}
