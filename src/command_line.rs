//! The command line as the program's arguments: on Windows, a path with
//! a backslash before its closing quote keeps it (`windows_args`).

/// The program's arguments, as clap parses them: the standard library's
/// split of the command line, except on Windows where an argument is a
/// path that took its closing quote (`took_closing_quote`,
/// `windows_args`).
pub(crate) fn args() -> Vec<std::ffi::OsString> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    #[cfg(windows)]
    if args
        .iter()
        .skip(1)
        .any(|a| took_closing_quote(a.as_encoded_bytes()))
    {
        return windows_args();
    }
    args
}

/// Whether `arg`, as Windows' C runtime rules split the command line, is
/// a quoted path whose last backslash took its closing quote
/// (`windows_args`): its first quote comes right after a character of
/// the path, and ends the argument or comes before the space that the
/// options after it would have been split at, as in
/// `D:\games\doom" --no-config`. A quote put into an argument on purpose
/// with `\"`, as scripts, Rust's and Python's process calls and
/// PowerShell 7.3 and later pass one, starts a quoted word (`FIND
/// "text"`, `say "hi"`) or sits inside a word (`x="y"`), so such a
/// command line keeps the C runtime's split. Quotes and blanks are ASCII,
/// which `arg`'s encoded bytes keep as they are.
#[cfg_attr(not(windows), allow(dead_code))]
fn took_closing_quote(arg: &[u8]) -> bool {
    let Some(at) = arg.iter().position(|&b| b == b'"') else {
        return false;
    };
    at > 0
        && !matches!(arg[at - 1], b' ' | b'\t')
        && matches!(arg.get(at + 1), None | Some(b' ' | b'\t'))
}

/// The command line split again argument by argument (`split`). Windows'
/// C runtime rules, which the standard library follows, take `\"` as a
/// quote inside the argument, so cmd's or Windows PowerShell's `-d
/// "D:\games\doom\" --no-config` gives -d `D:\games\doom" --no-config`,
/// and the options after it are lost. A path can't hold a quote, so the
/// value of an option that takes a host path is split with backslashes
/// as plain characters: -d gets `D:\games\doom\` and the options stay
/// options. Every other argument keeps the C runtime's rules, so `run
/// PROG "say \"hi\""` on the same line still passes `say "hi"`, unless
/// they end it as a path that took its closing quote, as in `run DIR
/// "C:\"`: then it is split as a path too.
#[cfg(windows)]
fn windows_args() -> Vec<std::ffi::OsString> {
    use std::os::windows::ffi::OsStringExt;
    // SAFETY: GetCommandLineW returns the process's command line, a
    // string that ends in a 0 and lives as long as the process.
    let line = unsafe {
        let start = windows_sys::Win32::System::Environment::GetCommandLineW();
        let mut len = 0;
        while *start.add(len) != 0 {
            len += 1;
        }
        std::slice::from_raw_parts(start, len)
    };
    let command = command();
    split(line, &mut Shape::new(&command))
        .iter()
        .map(|arg| std::ffi::OsString::from_wide(arg))
        .collect()
}

/// The command line's definition, built so that its arguments' value
/// counts and subcommands are filled in.
#[cfg_attr(not(windows), allow(dead_code))]
fn command() -> clap::Command {
    let mut command = <crate::args::Args as clap::CommandFactory>::command();
    command.build();
    command
}

/// How an argument is split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rules {
    /// A host path's: backslashes are plain characters.
    Path,
    /// The C runtime's: backslashes before a quote are halved, and an
    /// odd one out makes the quote part of the argument.
    Runtime,
}

/// Whether `arg`'s value is a host path: its value is a `PathBuf`, or
/// it has a path's value hint (as -d, whose value may also be a disk
/// image, has).
#[cfg_attr(not(windows), allow(dead_code))]
fn takes_path(arg: &clap::Arg) -> bool {
    use clap::ValueHint;
    arg.get_value_parser().type_id() == std::any::TypeId::of::<std::path::PathBuf>()
        || matches!(
            arg.get_value_hint(),
            ValueHint::AnyPath
                | ValueHint::FilePath
                | ValueHint::DirPath
                | ValueHint::ExecutablePath
        )
}

#[cfg_attr(not(windows), allow(dead_code))]
fn rules_of(arg: &clap::Arg) -> Rules {
    if takes_path(arg) {
        Rules::Path
    } else {
        Rules::Runtime
    }
}

/// Where the arguments split so far leave clap's parse, which says how
/// the next one is split. It follows clap's rules for the options, the
/// subcommands and the positional arguments that `args.rs` defines, and
/// rust-dos-lock's (`crates/runlock/src/cli.rs`) for `lock`'s arguments,
/// which clap passes on as they are.
#[cfg_attr(not(windows), allow(dead_code))]
struct Shape<'a> {
    command: &'a clap::Command,
    /// The program's name, which is a path, comes next.
    program: bool,
    /// The value of an option comes next, split with these rules; for
    /// an option whose value may be left out (`true`), only if it
    /// doesn't start with `-`.
    value: Option<(Rules, bool)>,
    /// After `--`: every word is a positional argument.
    positionals_only: bool,
    /// The positional arguments taken in this (sub)command.
    positional: usize,
    /// Every argument left is split with these rules: those of a
    /// trailing list, such as `run`'s command.
    rest: Option<Rules>,
    /// In `lock`: whether its first word (shared, exclusive or status)
    /// has come.
    lock: Option<bool>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl<'a> Shape<'a> {
    fn new(command: &'a clap::Command) -> Self {
        Self {
            command,
            program: true,
            value: None,
            positionals_only: false,
            positional: 0,
            rest: None,
            lock: None,
        }
    }

    fn long(&self, name: &str) -> Option<&'a clap::Arg> {
        self.command.get_arguments().find(|a| {
            a.get_long() == Some(name) || a.get_all_aliases().is_some_and(|all| all.contains(&name))
        })
    }

    fn short(&self, c: char) -> Option<&'a clap::Arg> {
        self.command.get_arguments().find(|a| {
            a.get_short() == Some(c)
                || a.get_all_short_aliases()
                    .is_some_and(|all| all.contains(&c))
        })
    }

    /// The positional argument that the next word not taken as an
    /// option or a subcommand is.
    fn next_positional(&self) -> Option<&'a clap::Arg> {
        let mut positionals: Vec<&clap::Arg> = self.command.get_positionals().collect();
        positionals.sort_by_key(|a| a.get_index());
        let mut taken = self.positional;
        for arg in positionals {
            let many = arg.get_num_args().is_some_and(|n| n.max_values() > 1);
            if taken == 0 || many {
                return Some(arg);
            }
            taken -= 1;
        }
        None
    }

    /// For a cluster of short options such as `-lt` or `-dC:\x` (without
    /// its `-`): the first option that takes a value, and whether the
    /// value is attached to it.
    fn short_with_value(&self, cluster: &str) -> Option<(&'a clap::Arg, bool)> {
        for (at, c) in cluster.char_indices() {
            let arg = self.short(c)?;
            if arg.get_num_args().is_some_and(|n| n.takes_values()) {
                return Some((arg, at + c.len_utf8() < cluster.len()));
            }
        }
        None
    }

    /// Whether the word that starts with `start` (as `rules` says) is the
    /// next positional argument's value though it starts with `-`: as
    /// clap takes it when that argument allows hyphen values, as `run`'s
    /// command does, and the word names an option that this (sub)command
    /// doesn't have (`-x`, or `-dC:\x`, whose `C` isn't a short option).
    fn hyphen_value(&self, start: &str, whole: bool) -> bool {
        let Some(flags) = start.strip_prefix('-') else {
            return false;
        };
        // `-` alone is a positional argument, and `--` ends the options.
        if whole && (flags.is_empty() || flags == "-") {
            return false;
        }
        if !self
            .next_positional()
            .is_some_and(|a| a.is_allow_hyphen_values_set() && !a.is_last_set())
        {
            return false;
        }
        // A backslash is no option's name and no short option.
        match flags.strip_prefix('-') {
            Some(long) => match long.split_once('=') {
                Some((name, _)) => self.long(name).is_none(),
                None => !whole || self.long(long).is_none(),
            },
            None => !whole || flags.chars().any(|c| self.short(c).is_none()),
        }
    }

    /// The rules for the next argument, from `start`: its characters up
    /// to its first backslash, without quotes, where `whole` says that
    /// it has no backslash. An option's or a subcommand's name has none,
    /// so `start` tells `--log=` or `-d` with a value attached.
    fn rules(&self, start: &str, whole: bool) -> Rules {
        if self.program {
            return Rules::Path;
        }
        if let Some(rules) = self.rest {
            return rules;
        }
        if let Some((rules, optional)) = self.value
            && !(optional && start.starts_with('-'))
        {
            return rules;
        }
        if self.lock.is_some() {
            // rust-dos-lock's path, --dir's, comes as a word of its own.
            return Rules::Runtime;
        }
        if !self.positionals_only && !self.hyphen_value(start, whole) {
            if let Some(option) = start.strip_prefix("--") {
                return match option.split_once('=') {
                    Some((name, _)) => self.long(name).map_or(Rules::Runtime, rules_of),
                    None => Rules::Runtime,
                };
            }
            if let Some(cluster) = start.strip_prefix('-')
                && !cluster.is_empty()
            {
                return match self.short_with_value(cluster) {
                    Some((arg, true)) => rules_of(arg),
                    _ => Rules::Runtime,
                };
            }
            if whole && self.positional == 0 && self.command.find_subcommand(start).is_some() {
                return Rules::Runtime;
            }
        }
        self.next_positional().map_or(Rules::Runtime, rules_of)
    }

    /// Take `arg`, the argument just split.
    fn take(&mut self, arg: &str) {
        if std::mem::take(&mut self.program) || self.rest.is_some() {
            return;
        }
        if let Some((_, optional)) = self.value.take()
            && !(optional && arg.starts_with('-'))
        {
            return;
        }
        if let Some(mode_given) = self.lock {
            // As rust-dos-lock's parse: the mode, then its options, and
            // the command after `--` or from the first word that isn't
            // an option.
            match arg {
                _ if !mode_given => self.lock = Some(true),
                "--dir" => self.value = Some((Rules::Path, false)),
                "--wait" | "--name" => self.value = Some((Rules::Runtime, false)),
                s if s != "--" && s.starts_with('-') => {}
                _ => self.rest = Some(Rules::Runtime),
            }
            return;
        }
        let (start, whole) = arg
            .split_once('\\')
            .map_or((arg, true), |(s, _)| (s, false));
        if !self.positionals_only && !self.hyphen_value(start, whole) {
            if arg == "--" {
                self.positionals_only = true;
                return;
            }
            if let Some(option) = arg.strip_prefix("--") {
                if !option.contains('=')
                    && let Some(arg) = self.long(option)
                    && let Some(n) = arg.get_num_args()
                    && n.takes_values()
                {
                    self.value = Some((rules_of(arg), n.min_values() == 0));
                }
                return;
            }
            if let Some(cluster) = arg.strip_prefix('-')
                && !cluster.is_empty()
            {
                if let Some((arg, false)) = self.short_with_value(cluster) {
                    let optional = arg.get_num_args().is_some_and(|n| n.min_values() == 0);
                    self.value = Some((rules_of(arg), optional));
                }
                return;
            }
            if self.positional == 0
                && let Some(sub) = self.command.find_subcommand(arg)
            {
                self.command = sub;
                if sub.get_name() == "lock" {
                    self.lock = Some(false);
                }
                return;
            }
        }
        if let Some(positional) = self.next_positional()
            && positional.is_trailing_var_arg_set()
        {
            self.rest = Some(rules_of(positional));
        }
        self.positional += 1;
    }
}

/// Split the UTF-16 command line `line` into arguments as Windows' C
/// runtime does, except that the arguments that `shape` says are host
/// paths, and those that the C runtime's rules would end as such a path
/// (`took_closing_quote`), take backslashes as plain characters. Spaces
/// and tabs outside quotes end an argument, a quote starts or ends a
/// quoted part, and `""` inside a quoted part is a quote in the
/// argument. In the other arguments, backslashes before a quote are
/// halved, and an odd one out makes the quote part of the argument.
#[cfg_attr(not(windows), allow(dead_code))]
fn split(line: &[u16], shape: &mut Shape) -> Vec<Vec<u16>> {
    let blank = |c: u16| c == 0x20 || c == 0x09;
    let mut args = Vec::new();
    let mut at = 0;
    loop {
        while at < line.len() && blank(line[at]) {
            at += 1;
        }
        if at == line.len() {
            break;
        }
        let (start, whole) = start_of(&line[at..]);
        let rules = shape.rules(&start, whole);
        let (mut arg, mut end) = split_one(line, at, rules);
        let mut text = String::from_utf16_lossy(&arg);
        // An argument that the C runtime's rules end as a path that took
        // its closing quote, as `run DIR "C:\"` gives `C:"`, is split as
        // a path: the same test as the one that sent the whole line here
        // (`took_closing_quote`), which a `\"` put in on purpose fails.
        if rules == Rules::Runtime && took_closing_quote(text.as_bytes()) {
            (arg, end) = split_one(line, at, Rules::Path);
            text = String::from_utf16_lossy(&arg);
        }
        at = end;
        shape.take(&text);
        args.push(arg);
    }
    args
}

/// The argument that starts at `line[at]`, which isn't a blank, split by
/// `rules` as `split` says, and where the line goes on after it.
#[cfg_attr(not(windows), allow(dead_code))]
fn split_one(line: &[u16], mut at: usize, rules: Rules) -> (Vec<u16>, usize) {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    let mut arg = Vec::new();
    let mut quoted = false;
    while at < line.len() {
        let c = line[at];
        at += 1;
        match c {
            BACKSLASH if rules == Rules::Runtime => {
                let mut count = 1;
                while line.get(at) == Some(&BACKSLASH) {
                    count += 1;
                    at += 1;
                }
                if line.get(at) == Some(&QUOTE) {
                    arg.extend(std::iter::repeat_n(BACKSLASH, count / 2));
                    if count % 2 == 1 {
                        arg.push(QUOTE);
                        at += 1;
                    }
                } else {
                    arg.extend(std::iter::repeat_n(BACKSLASH, count));
                }
            }
            QUOTE if quoted && line.get(at) == Some(&QUOTE) => {
                arg.push(QUOTE);
                at += 1;
            }
            QUOTE => quoted = !quoted,
            0x20 | 0x09 if !quoted => break,
            c => arg.push(c),
        }
    }
    (arg, at)
}

/// The start of the argument at the front of `line`, for `Shape::rules`:
/// its characters up to its end or its first backslash, without quotes,
/// and whether it ends before a backslash.
#[cfg_attr(not(windows), allow(dead_code))]
fn start_of(line: &[u16]) -> (String, bool) {
    let mut start = Vec::new();
    let mut quoted = false;
    for &c in line {
        match c {
            0x5C => return (String::from_utf16_lossy(&start), false),
            0x22 => quoted = !quoted,
            0x20 | 0x09 if !quoted => break,
            c => start.push(c),
        }
    }
    (String::from_utf16_lossy(&start), true)
}

#[cfg(test)]
mod tests {
    use super::{Shape, command, split as split_by, takes_path, took_closing_quote};

    fn split(line: &str) -> Vec<String> {
        let wide: Vec<u16> = line.encode_utf16().collect();
        let command = command();
        split_by(&wide, &mut Shape::new(&command))
            .iter()
            .map(|a| String::from_utf16(a).unwrap())
            .collect()
    }

    #[test]
    fn only_a_path_that_took_its_closing_quote_is_split_again() {
        // What the C runtime's rules make of `"D:\games\doom\"`, alone or
        // with options after it, and of a drive's root.
        assert!(took_closing_quote(br#"D:\games\doom" --no-config"#));
        assert!(took_closing_quote(br#"D:\my games\doom""#));
        assert!(took_closing_quote(br#"D:""#));
        // Quotes passed on purpose as `\"`: a quoted word, a word with a
        // quoted value, and no quote at all.
        assert!(!took_closing_quote(br#""text""#));
        assert!(!took_closing_quote(br#"say "hi" now"#));
        assert!(!took_closing_quote(br#"x="y z""#));
        assert!(!took_closing_quote(br"D:\games\doom\"));
    }

    #[test]
    fn a_backslash_before_a_closing_quote_stays_in_the_path() {
        // cmd.exe and Windows PowerShell 5.1 both pass this as typed.
        assert_eq!(
            split(
                r#""C:\Program Files\rust-dos\rust-dos.exe" -d "D:\x\Game (1979)\drives\c\" --no-config"#
            ),
            [
                r"C:\Program Files\rust-dos\rust-dos.exe",
                "-d",
                r"D:\x\Game (1979)\drives\c\",
                "--no-config"
            ]
        );
        assert_eq!(
            split(r#"rust-dos -d "C:\dir\\""#),
            ["rust-dos", "-d", r"C:\dir\\"]
        );
    }

    #[test]
    fn quoted_parts_spaces_and_empty_arguments() {
        assert_eq!(
            split(
                r#"rust-dos -d "E:\EXO\Bilingual Adventure (1979)\MS-DOS\drives\c" --config "D:\my games\a.conf""#
            ),
            [
                "rust-dos",
                "-d",
                r"E:\EXO\Bilingual Adventure (1979)\MS-DOS\drives\c",
                "--config",
                r"D:\my games\a.conf"
            ]
        );
        assert_eq!(split("a  \t b\"c d\"e \"\""), ["a", "bc de", ""]);
        // Two quotes inside a quoted part make one.
        assert_eq!(split(r#"run "say ""hi""""#), ["run", r#"say "hi""#]);
    }

    #[test]
    fn a_line_without_quotes_or_backslash_quotes_splits_as_the_c_runtime_does() {
        // What the standard library gives for these, by the C runtime's
        // rules, which only differ where a backslash comes before a quote.
        assert_eq!(
            split(r"rust-dos.exe -d C:\games\doom --scale 2 --log D:\logs\run.log"),
            [
                "rust-dos.exe",
                "-d",
                r"C:\games\doom",
                "--scale",
                "2",
                "--log",
                r"D:\logs\run.log"
            ]
        );
        assert_eq!(
            split(r#"rust-dos.exe -d "C:\a b\c""#),
            ["rust-dos.exe", "-d", r"C:\a b\c"]
        );
        assert_eq!(split("  rust-dos.exe   "), ["rust-dos.exe"]);
    }

    #[test]
    fn a_path_and_an_escaped_quote_in_one_line() {
        assert_eq!(
            split(r#"rust-dos -d "C:\dir\" run PROG "say \"hi\"""#),
            ["rust-dos", "-d", r"C:\dir\", "run", "PROG", r#"say "hi""#]
        );
        assert_eq!(
            split(r#"rust-dos -d "C:\dir\" report --notes "a \"b\"" "D:\game\GAME.EXE""#),
            [
                "rust-dos",
                "-d",
                r"C:\dir\",
                "report",
                "--notes",
                r#"a "b""#,
                r"D:\game\GAME.EXE"
            ]
        );
        // Outside a path, backslashes before a quote are halved.
        assert_eq!(
            split(r#"rust-dos -d "C:\dir\" report --notes "a\\\"b\\" X"#),
            [
                "rust-dos", "-d", r"C:\dir\", "report", "--notes", r#"a\"b\"#, "X"
            ]
        );
    }

    #[test]
    fn paths_dropped_onto_the_program_are_split_as_paths() {
        // Explorer quotes a dropped path with spaces; one that ends in a
        // backslash keeps it, and the options after it stay options.
        assert_eq!(
            split(r#"rust-dos.exe "C:\My Games\Duke 3D\" --scale 2 "D:\cd.iso""#),
            ["rust-dos.exe", r"C:\My Games\Duke 3D\", "--scale", "2", r"D:\cd.iso"]
        );
    }

    #[test]
    fn paths_of_subcommands_and_their_positional_arguments() {
        // report's program, run's -d, unpack's archive and -t, commit's
        // image after `--`; run's command keeps the C runtime's rules,
        // except for a word that they end as a path that took its quote.
        assert_eq!(
            split(r#"rust-dos --log "D:\logs\" report "D:\game\" --name "x \"y\"""#),
            [
                "rust-dos",
                "--log",
                r"D:\logs\",
                "report",
                r"D:\game\",
                "--name",
                r#"x "y""#
            ]
        );
        assert_eq!(
            split(r#"rust-dos run -d "C:\a b\" --cycles 5 FIND "\"x\"" "C:\y\""#),
            [
                "rust-dos", "run", "-d", r"C:\a b\", "--cycles", "5", "FIND", r#""x""#, r"C:\y\"
            ]
        );
        assert_eq!(
            split(r#"rust-dos unpack "D:\set\" -lt "D:\out\" -g "a\"b""#),
            [
                "rust-dos", "unpack", r"D:\set\", "-lt", r"D:\out\", "-g", r#"a"b"#
            ]
        );
        assert_eq!(
            split(r#"rust-dos commit --delta "D:\d\" -- "D:\img\""#),
            ["rust-dos", "commit", "--delta", r"D:\d\", "--", r"D:\img\"]
        );
        // lock's --dir is rust-dos-lock's path; the command after it keeps
        // the C runtime's rules.
        assert_eq!(
            split(r#"rust-dos lock shared --dir "D:\lock\" --name n -- cmd "a \"b\"""#),
            [
                "rust-dos",
                "lock",
                "shared",
                "--dir",
                r"D:\lock\",
                "--name",
                "n",
                "--",
                "cmd",
                r#"a "b""#
            ]
        );
    }

    #[test]
    fn an_argument_that_took_its_closing_quote_is_split_as_a_path() {
        // The C runtime's rules give `C:"` and `C:\A B" /S`, as on a line
        // that splits cleanly; the test that sends the line here sends
        // the argument too. A `\"` put in on purpose stays a quote.
        assert_eq!(
            split(r#"rust-dos run DIR "C:\""#),
            ["rust-dos", "run", "DIR", r"C:\"]
        );
        assert_eq!(
            split(r#"rust-dos -d "C:\d\" run XCOPY "C:\A B\" /S "say \"hi\"""#),
            [
                "rust-dos",
                "-d",
                r"C:\d\",
                "run",
                "XCOPY",
                r"C:\A B\",
                "/S",
                r#"say "hi""#
            ]
        );
        assert_eq!(
            split(r#"rust-dos report --notes "in C:\GAMES\" G"#),
            ["rust-dos", "report", "--notes", r"in C:\GAMES\", "G"]
        );
    }

    #[test]
    fn an_option_that_run_has_not_starts_its_command() {
        // clap takes `-x` as the first word of run's command, which
        // allows hyphen values, so the -d after it is a word of the
        // command and keeps the C runtime's rules.
        assert_eq!(
            split(r#"rust-dos run -x -d "a\"b""#),
            ["rust-dos", "run", "-x", "-d", r#"a"b"#]
        );
    }

    #[test]
    fn values_given_with_equals_or_attached_to_a_short_option() {
        assert_eq!(
            split(r#"rust-dos --dir="C:\dir\" --config="D:\a\b.conf" run "\"x\"""#),
            [
                "rust-dos",
                r"--dir=C:\dir\",
                r"--config=D:\a\b.conf",
                "run",
                r#""x""#
            ]
        );
        assert_eq!(
            split(r#"rust-dos -d"C:\dir\" -c "D:\c\" report --notes="say \"hi\"" G"#),
            [
                "rust-dos",
                r"-dC:\dir\",
                "-c",
                r"D:\c\",
                "report",
                r#"--notes=say "hi""#,
                "G"
            ]
        );
        // An option whose value may be left out takes the next word only
        // when it isn't an option.
        assert_eq!(
            split(r#"rust-dos --debug-server -d "C:\dir\" --exit-with-parent 5 --log "D:\l\""#),
            [
                "rust-dos",
                "--debug-server",
                "-d",
                r"C:\dir\",
                "--exit-with-parent",
                "5",
                "--log",
                r"D:\l\"
            ]
        );
    }

    #[test]
    fn every_argument_that_takes_a_host_path_is_split_as_one() {
        // The arguments read as paths, from args.rs's definitions: a
        // PathBuf, or a String with a path's value_hint, is one with
        // nothing else to change. An argument whose value is named FILE,
        // DIR, FOLDER or PATH, or ends in one of them as clap's default
        // name for a field such as `save_dir` (SAVE_DIR) does, has to be
        // one.
        fn walk(command: &clap::Command, prefix: &str, out: &mut Vec<String>) {
            for arg in command.get_arguments() {
                let named = arg
                    .get_value_names()
                    .and_then(|n| n.first())
                    .is_some_and(|n| {
                        ["FILE", "DIR", "FOLDER", "PATH"]
                            .iter()
                            .any(|p| n.as_str() == *p || n.ends_with(&format!("_{p}")))
                    });
                assert!(
                    !named || takes_path(arg),
                    "{prefix}{} is named as a path but isn't read as one: make it a \
                     PathBuf, or give it a path's value_hint",
                    arg.get_id()
                );
                if takes_path(arg) {
                    out.push(format!("{prefix}{}", arg.get_id()));
                }
            }
            for sub in command.get_subcommands() {
                walk(sub, &format!("{prefix}{} ", sub.get_name()), out);
            }
        }
        let mut paths = Vec::new();
        walk(&command(), "", &mut paths);
        paths.sort();
        assert_eq!(
            paths,
            [
                "commit delta",
                "commit image",
                "config",
                "dir",
                "import",
                "input_script",
                "known-good config",
                "log",
                "make-config config_dir",
                "make-config dir",
                "make-config discs",
                "make-config installed",
                "make-config program",
                "paths",
                "profile",
                "record_input",
                "report program",
                "run dir",
                "run_lock",
                "trace_3d",
                "unpack archive",
                "unpack to",
                "vr_scene",
            ]
        );
    }

    #[test]
    fn make_config_takes_exo_layout_and_its_alias_exo() {
        let profile = |name: &str| {
            let matches =
                command().try_get_matches_from(["rust-dos", "make-config", name, "dir"]).unwrap();
            let (_, sub) = matches.subcommand().unwrap();
            *sub.get_one::<rust_dos::make_config::Profile>("profile").unwrap()
        };
        assert_eq!(profile("exo-layout"), rust_dos::make_config::Profile::Exo);
        assert_eq!(profile("exo"), profile("exo-layout"));
    }
}
