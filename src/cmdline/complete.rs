//! Tab and Shift+Tab at the prompt, as in DOSBox: the name being typed
//! completed to each name that fits in turn. The command a line begins
//! with completes to the programs here first, then the built-in
//! commands, the programs on the PATH and the other files and
//! directories, but to a built-in typed in full first of all; the words
//! after it to the files and directories (only the directories after
//! CD, MD and RD; a CD's Joliet names only where the command opens the
//! file, `opens`), the variables after SET, and a variable after a '%'.

use crate::cpu::Cpu;
use crate::dosstr;

/// Where Tab left the line at the prompt.
#[derive(Clone, Debug)]
pub struct Completion {
    /// The line before the cursor as Tab left it: Tab again on it goes on
    /// to the next name, on any other line it starts over.
    line: Vec<u8>,
    /// Where the name being completed begins in it.
    start: usize,
    /// The names that fit, and the one in the line.
    names: Vec<String>,
    index: usize,
}

/// Tab (`forward`) or Shift+Tab for the line before the cursor, `typed`:
/// it with the name being typed completed to the first (Shift+Tab: last)
/// name that fits (`candidates`). Tab again goes on to the next one,
/// Shift+Tab back to the one before. None when no name fits.
pub fn complete(cpu: &mut Cpu, typed: &[u8], forward: bool) -> Option<Vec<u8>> {
    let mut completion = match cpu.shell_completion.take() {
        Some(mut completion) if completion.line == typed => {
            let count = completion.names.len();
            completion.index = (if forward { completion.index + 1 } else { completion.index + count - 1 }) % count;
            completion
        }
        _ => {
            let (start, names) = candidates(cpu, typed);
            let index = if forward { 0 } else { names.len().checked_sub(1)? };
            Completion { line: Vec::new(), start, names, index }
        }
    };
    let mut line = typed[..completion.start].to_vec();
    line.extend(dosstr::to_bytes(completion.names.get(completion.index)?));
    completion.line = line.clone();
    cpu.shell_completion = Some(completion);
    Some(line)
}

/// Where the name being typed at the end of `typed` begins, and the names
/// that complete it, in the order Tab goes through them.
pub fn candidates(cpu: &Cpu, typed: &[u8]) -> (usize, Vec<String>) {
    // The command after the last pipe.
    let segment = typed.iter().rposition(|&b| b == b'|').map_or(0, |i| i + 1);
    let word = typed.iter().rposition(|&b| matches!(b, b' ' | b'|' | b'<' | b'>')).map_or(0, |i| i + 1).max(segment);
    // A variable: after an odd '%' in the word.
    let percents: Vec<usize> = typed[word..].iter().enumerate().filter(|&(_, &b)| b == b'%').map(|(i, _)| word + i).collect();
    if percents.len() % 2 == 1 {
        let start = percents[percents.len() - 1] + 1;
        let prefix = dosstr::from_bytes(&typed[start..]);
        let names = variables(cpu, &prefix).into_iter().map(|n| format!("{}%", n)).collect();
        return (start, names);
    }
    let start = typed[word..].iter().rposition(|&b| matches!(b, b'\\' | b'/' | b':')).map_or(word, |i| word + i + 1);
    // The command word ends where `split_command` ends it, so a switch
    // attached to it (`dir/w`) leaves the built-in's name.
    let before = dosstr::from_bytes(&typed[segment..word]);
    let (command, rest) = crate::command::split_command(&before);
    let command = (!command.is_empty()).then_some(command);
    let name = dosstr::from_bytes(&typed[word..]);
    let is =
        |names: &[&str]| command.is_some_and(|c| names.iter().any(|n| c.eq_ignore_ascii_case(n)));
    let names = match command {
        // The command itself, unless it has a path.
        // As in DOSBox, the programs here first, so Tab on an empty line
        // gives a game's own program; then the built-ins, the programs on
        // the PATH, and the directories and other files here.
        None if start == word => {
            let (mut names, others): (Vec<String>, Vec<String>) = files(cpu, &name, false)
                .into_iter()
                .partition(|n| is_program(n));
            // A program here again on the PATH (C:\ is on it) only once.
            let stems: Vec<String> = names.iter().map(|p| stem(p).to_ascii_uppercase()).collect();
            names.extend(
                crate::command::names(cpu)
                    .filter(|n| starts_with(n, &name))
                    .map(str::to_string),
            );
            names.extend(path_programs(cpu, &name).into_iter().filter(|p| !stems.contains(&p.to_ascii_uppercase())));
            names.extend(others);
            // A built-in typed in full stays first, so Tab keeps it and no
            // program here is suggested after it.
            if let Some(i) = names.iter().position(|n| {
                n.eq_ignore_ascii_case(&name) && crate::command::names(cpu).any(|c| c == n)
            }) {
                let exact = names.remove(i);
                names.insert(0, exact);
            }
            dedup(names)
        }
        None => files(cpu, &name, false),
        Some(_) if is(&["CD", "CHDIR", "MD", "MKDIR", "RD", "RMDIR"]) => files(cpu, &name, true),
        Some(_) if is(&["SET"]) && rest.trim().is_empty() => variables(cpu, &name),
        Some(_) if opens(&is, rest) => files(cpu, &name, false),
        Some(_) => listed_files(cpu, &name),
    };
    (start, names)
}

/// Whether `name` begins with `prefix`, in any case.
fn starts_with(name: &str, prefix: &str) -> bool {
    name.len() >= prefix.len() && name.is_char_boundary(prefix.len()) && name[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// `names` without the later of two the same but for case.
fn dedup(names: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    names.into_iter().filter(|n| seen.insert(n.to_ascii_uppercase())).collect()
}

/// The environment's variables beginning with `prefix`, by name.
fn variables(cpu: &Cpu, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = cpu.environment.iter().map(|(n, _)| n.clone()).filter(|n| starts_with(n, prefix)).collect();
    names.sort_by_key(|n| n.to_ascii_uppercase());
    names
}

/// `name` without its extension.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Whether `name` is a program's: .BAT, .COM or .EXE.
fn is_program(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [".BAT", ".COM", ".EXE"].iter().any(|ext| upper.ends_with(ext))
}

/// Whether the word after `rest`, the words that follow the command
/// (`is` tells which), names a file the command opens or runs, and so
/// can be a CD's Joliet name that an open finds, such as "SETUP.EXE" for
/// SETUP_44: any word of TYPE, MORE, FIND, SORT and EDIT, the program of
/// CALL and of LOADHIGH (after its switches), and the file of IF EXIST.
/// Every other word completes to the DOS names (`listed_files`), which
/// every command finds: COPY, DIR, DEL and REN, and programs such as
/// XCOPY or ATTRIB, look the name up with a directory search (FindFirst,
/// `matching_files`), which finds DOS names alone, and so may the
/// command that IF, CALL or FOR runs.
fn opens(is: &dyn Fn(&[&str]) -> bool, rest: &str) -> bool {
    let words: Vec<String> = rest
        .split_whitespace()
        .map(str::to_ascii_uppercase)
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    is(&["EDIT", "FIND", "MORE", "SORT", "TYPE"])
        || (is(&["CALL"]) && words.is_empty())
        || (is(&["LH", "LOADHIGH"]) && words.iter().all(|w| w.starts_with('/')))
        || (is(&["IF"]) && matches!(words[..], ["EXIST"] | ["NOT", "EXIST"]))
}

/// The files and directories beginning with `name` (which may have a
/// path), the programs (.BAT, .COM, .EXE) first, then the others, each in
/// order of name; only the directories with `dirs`. Each is named as an
/// open finds it (`DiskController::list_directory_by_open_names`).
fn files(cpu: &Cpu, name: &str, dirs: bool) -> Vec<String> {
    let mask = mask(name);
    let entries = cpu.bus.disk.list_directory_by_open_names(&mask, 0x16);
    sorted_names(entries, dirs)
}

/// `files`, each named as a directory search finds it, for the words
/// that don't name a file their command opens (`opens`).
fn listed_files(cpu: &Cpu, name: &str) -> Vec<String> {
    let entries = cpu.bus.disk.list_directory(&mask(name), 0x16);
    sorted_names(entries, false)
}

/// The search for the names beginning with `name`: "GA" looks for
/// "GA*.*", "GAME.E" for "GAME.E*".
fn mask(name: &str) -> String {
    if name
        .rsplit(['\\', '/', ':'])
        .next()
        .is_some_and(|n| n.contains('.'))
    {
        format!("{}*", name)
    } else {
        format!("{}*.*", name)
    }
}

/// The names of the entries a search listed as `files` orders them;
/// only the directories with `dirs`.
fn sorted_names(entries: Result<Vec<crate::disk::DosDirEntry>, u8>, dirs: bool) -> Vec<String> {
    let Ok(entries) = entries else {
        return Vec::new();
    };
    let mut names: Vec<(bool, String)> = entries
        .into_iter()
        .filter(|e| e.filename != "." && e.filename != ".." && (e.is_dir || !dirs))
        .map(|e| (e.is_dir || !is_program(&e.filename), e.filename))
        .collect();
    names.sort_by_cached_key(|(other, name)| (*other, name.to_ascii_uppercase()));
    names.into_iter().map(|(_, name)| name).collect()
}

/// The programs in the PATH's directories beginning with `name`, by
/// name, without their extensions.
fn path_programs(cpu: &Cpu, name: &str) -> Vec<String> {
    let Some(path) = cpu.get_env("PATH") else { return Vec::new() };
    let mut names = Vec::new();
    for dir in path.split(';').map(str::trim).filter(|d| !d.is_empty()) {
        let dir = dir.trim_end_matches('\\');
        let spec = format!("{}\\{}*.*", dir, name);
        let Ok(entries) = cpu.bus.disk.list_directory_by_open_names(&spec, 0x06) else {
            continue;
        };
        names.extend(
            entries
                .into_iter()
                .filter(|e| !e.is_dir && is_program(&e.filename))
                .map(|e| stem(&e.filename).to_string()),
        );
    }
    names.sort_by_key(|n| n.to_ascii_uppercase());
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{DriveKind, MountOptions};

    /// On a disc whose primary names lost their extensions, Tab offers
    /// the Joliet names DOS opens, so it finds the disc's programs.
    #[test]
    fn tab_finds_a_mangled_discs_programs_by_their_joliet_names() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let disc = crate::cdrom::iso9660::mangled_joliet_disc();
        let cdrom = MountOptions {
            kind: DriveKind::CdRom,
            ..Default::default()
        };
        cpu.bus
            .disk
            .mount_memory_image(3, "MANGLED.ISO", disc.into(), cdrom)
            .unwrap();
        cpu.bus.disk.set_current_drive(3);

        // "setup" + Tab, as on the disc it came from; SET comes after it.
        assert_eq!(candidates(&cpu, b"setu").1, ["SETUP.EXE"]);
        assert_eq!(candidates(&cpu, b"se").1, ["SETUP.EXE", "SET"]);
        assert_eq!(candidates(&cpu, b"setup.").1, ["SETUP.EXE"]);
        assert_eq!(candidates(&cpu, b"type d:rea").1, ["README.TXT"]);
        assert_eq!(candidates(&cpu, b"data\\").1, ["GAME.EXE"]);
        assert_eq!(candidates(&cpu, b"cd da").1, ["DATA_1"]);
        // COPY, DEL, DIR, LS and REN search for the names they are given,
        // and so do programs such as XCOPY and ATTRIB with FindFirst. A
        // search finds only the DOS names, so "SETUP.EXE" isn't found
        // there. The same goes for these commands with a switch attached,
        // a batch file's or a program's arguments, and the command that
        // IF, CALL or FOR runs: all of them get the DOS names.
        for command in [
            "copy",
            "del",
            "dir",
            "erase",
            "ls",
            "ren",
            "rename",
            "dir/w",
            "copy/b",
            "del/p",
            "xcopy",
            "attrib",
            "pkunzip -d",
            "call x.bat",
            "lh prog",
            "if exist x copy",
            "if errorlevel 1",
            "call type",
            "for %f in (a) do",
        ] {
            let typed = format!("{command} setu");
            assert_eq!(
                candidates(&cpu, typed.as_bytes()).1,
                ["SETUP_44"],
                "{command}"
            );
        }
        assert_eq!(candidates(&cpu, b"copy data_1\\").1, ["GAME_01"]);
        // The commands that open or run the file find the Joliet name.
        for command in [
            "type",
            "more",
            "edit",
            "find \"x\"",
            "sort <",
            "if exist",
            "if not exist",
            "call",
            "lh",
            "lh /l:1",
            "lh/s",
        ] {
            let typed = format!("{command} setu");
            assert_eq!(
                candidates(&cpu, typed.as_bytes()).1,
                ["SETUP.EXE"],
                "{command}"
            );
        }
        let found = cpu.bus.disk.matching_files("SETUP.EXE").unwrap();
        assert!(found.is_empty());
        // Tab on an empty line starts at the program.
        assert_eq!(
            candidates(&cpu, b"").1.first().map(String::as_str),
            Some("SETUP.EXE")
        );
    }
}
