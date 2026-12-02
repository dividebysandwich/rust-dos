//! The command line as the program's arguments: on Windows, a path with
//! a backslash before its closing quote keeps it (`windows_args`).

/// The program's arguments, as clap parses them: the standard library's
/// split of the command line, except on Windows where an argument has a
/// quote in it (`windows_args`).
pub(crate) fn args() -> Vec<std::ffi::OsString> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    #[cfg(windows)]
    if args
        .iter()
        .skip(1)
        .any(|a| a.as_encoded_bytes().contains(&b'"'))
    {
        return windows_args();
    }
    args
}

/// The command line split again with backslashes as plain characters
/// (`split_plain`). Windows' C runtime rules, which the standard library
/// follows, take `\"` as a quote inside the argument, so cmd's or
/// PowerShell's `-d "D:\games\doom\" --no-config` gives -d
/// `D:\games\doom" --no-config`, and the options after it are lost. A
/// quote in an argument almost always comes from that: a folder's path
/// typed or pasted with its last backslash. Split this way, -d gets
/// `D:\games\doom\` and the options stay options. A quote can't be put
/// into an argument with `\"` then, only with `""` inside quotes.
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
    split_plain(line)
        .iter()
        .map(|arg| std::ffi::OsString::from_wide(arg))
        .collect()
}

/// Split the UTF-16 command line `line` into arguments as Windows' C
/// runtime does, but with no escaping by backslashes: spaces and tabs
/// outside quotes end an argument, a quote starts or ends a quoted part,
/// and `""` inside a quoted part is a quote in the argument.
#[cfg_attr(not(windows), allow(dead_code))]
fn split_plain(line: &[u16]) -> Vec<Vec<u16>> {
    const QUOTE: u16 = b'"' as u16;
    let mut args = Vec::new();
    let mut arg = Vec::new();
    // Whether there is an argument, which may be empty (`""`).
    let mut in_arg = false;
    let mut quoted = false;
    let mut at = 0;
    while at < line.len() {
        let c = line[at];
        at += 1;
        match c {
            QUOTE if quoted && line.get(at) == Some(&QUOTE) => {
                arg.push(QUOTE);
                at += 1;
            }
            QUOTE => {
                quoted = !quoted;
                in_arg = true;
            }
            0x20 | 0x09 if !quoted => {
                if in_arg {
                    args.push(std::mem::take(&mut arg));
                    in_arg = false;
                }
            }
            c => {
                arg.push(c);
                in_arg = true;
            }
        }
    }
    if in_arg {
        args.push(arg);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::split_plain;

    fn split(line: &str) -> Vec<String> {
        let wide: Vec<u16> = line.encode_utf16().collect();
        split_plain(&wide)
            .iter()
            .map(|a| String::from_utf16(a).unwrap())
            .collect()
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
}
