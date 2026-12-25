//! COPY, REN, DEL, TYPE, MD, RD and redirections with names in double
//! quotes, against what Windows 98 SE printed and made for the same lines
//! (`fixtures/probe-quoted-names`).

use rust_dos::cpu::Cpu;
use rust_dos::disk::MountOptions;
use rust_dos::diskimage::DiskImage;
use rust_dos::exec::run_command_line;
use std::path::PathBuf;

const RESULTS: &str =
    include_str!("../../fixtures/probe-quoted-names/results-win98se-86box.txt");
const FILES: &str = include_str!("../../fixtures/probe-quoted-names/files.bat");

/// Lines that rust-dos takes otherwise than Windows 98 SE, as the probe's
/// README says.
const OTHERWISE: &[&str] = &[
    // A folder's name may end in a backslash.
    r#"COPY "My File.txt" "My Folder\""#,
    r#"COPY A.TXT "No Folder\""#,
    r"COPY A.TXT MYFOLD~1\",
    r#"COPY A.TXT "MYFOLD~1\""#,
    r#"COPY A.TXT "My Folder"\"#,
    r"COPY MYFOLD~1\ .",
    r#"COPY "My Folder\" ."#,
    r#"RD "Empty Folder\""#,
    r#"RD "Empty Folder"\"#,
    // Without quotes, names are MS-DOS's.
    "REN A.TXT New Name.txt",
    r"COPY *.TXT MYFOLD~1",
    r"COPY MYFOLD~1\*.* .",
    "COPY MYFILE~1.TXT MYFOLD~1",
    "COPY a.txt c.txt",
    "COPY *.TXT ALL",
    "COPY *.TXT/B ALL",
    "REN *.TXT *.BAK",
    // A '/' in quotes stands for a '\', also where Windows 98 SE doesn't
    // find a file by it.
    r#"TYPE "My Folder/C.TXT""#,
    r#"TYPE "./A.TXT""#,
    r#"COPY "My Folder/C.TXT" D.TXT"#,
    r#"COPY "My Folder/*.*" ."#,
    r#"COPY A.TXT "My Folder/""#,
    r#"DEL "My Folder/C.TXT""#,
    r#"DEL "My Folder/*.*""#,
    r#"DEL "./A.TXT""#,
    r#"REN "My Folder/C.TXT" D.TXT"#,
    r#"REN "My Folder/C.TXT" "Empty Folder/C.TXT""#,
    r#"TYPE "My Folder/""#,
    // A blank more or less in a message.
    r#"COPY "" C.TXT"#,
    r#"TYPE "My Folder""#,
    r#"DEL """#,
    "COPY A.TXT / C.TXT",
    // Odd corners of COPY.
    r#"COPY "NUL" C.TXT"#,
    "COPY +A.TXT C.TXT",
    "COPY A.TXT,,C.TXT",
    "COPY A.TXT+,, ",
    "COPY NONE.TXT+NIL.TXT",
    "COPY *.TXT CON",
    r#"COPY "A.TXT" "My Folder/*.BAK""#,
    r#"COPY "My Folder" "New Folder\*.*""#,
    // CD, and a file to read that isn't there.
    "CD My Folder",
    r#"CD "My Folder" X"#,
    r#"TYPE <"No File.txt""#,
    r#"SORT <"No File.txt""#,
];

/// Lines that differ on a host folder only, whose files come in the order
/// of their names and not in the one they were made in.
const OTHERWISE_ON_A_FOLDER: &[&str] = &[
    r#"COPY "*.txt" "My Folder""#,
    r#"COPY *.TXT "My Folder""#,
    r#"COPY "A*.*" "B*.*""#,
    r#"REN *.TXT "New *.txt""#,
];

/// Lines that differ on a disk image only: without quotes, a new name is
/// cut to 8.3 there.
const OTHERWISE_ON_AN_IMAGE: &[&str] =
    &["COPY A.TXT LongerName.text", "ECHO x>LongerName.text"];

/// A line of the probe: what it printed, and the files after it.
struct Case {
    line: &'static str,
    printed: Vec<String>,
    files: Vec<String>,
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut in_files = false;
    for text in RESULTS.lines().take_while(|text| *text != "done") {
        let numbered = text
            .strip_prefix('[')
            .and_then(|rest| rest.split_once("] "))
            .filter(|(number, _)| number.parse::<u32>().is_ok());
        if let Some((_, line)) = numbered {
            cases.push(Case { line, printed: Vec::new(), files: Vec::new() });
            in_files = false;
            continue;
        }
        let case = cases.last_mut().unwrap();
        if text == "---" {
            in_files = true;
        } else if in_files {
            // Without the 8.3 name between the name and the text.
            let (name, rest) = text.trim_start().rsplit_once(" (").unwrap();
            let (_, contents) = rest.split_once(')').unwrap();
            case.files.push(format!("{name}{contents}"));
        } else if let Some(row) = text.strip_prefix("CON:") {
            // The screen's text came before the count of files.
            let count = case.printed.len() - 1;
            case.printed.insert(count, row.to_string());
        } else if !text.starts_with("LPT1:") && !text.starts_with("COM1:") {
            case.printed.push(text.trim_end().to_string());
        }
    }
    for case in &mut cases {
        case.files.sort();
    }
    cases
}

fn screen(cpu: &Cpu) -> Vec<String> {
    let mut rows: Vec<String> = cpu
        .bus
        .vga
        .vram_text
        .chunks(160)
        .take(25)
        .map(|row| {
            let text: String = row.iter().step_by(2).map(|&b| b.max(b' ') as char).collect();
            text.trim_end().to_string()
        })
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

/// The files below `dir` by their long names, with their text as the probe
/// shows it.
fn list(cpu: &mut Cpu, dir: &str, shown: &str, files: &mut Vec<String>) {
    let names = cpu.bus.disk.long_names(dir).unwrap();
    for (long, short) in names.iter().filter(|(long, _)| long != "." && long != "..") {
        let path = format!("{dir}\\{short}");
        if cpu.bus.disk.is_directory(&path) {
            files.push(format!("{shown}{long}\\"));
            list(cpu, &path, &format!("{shown}{long}\\"), files);
            continue;
        }
        let data = cpu.bus.disk.file_data(&path).unwrap().read().unwrap();
        let text: String = data
            .iter()
            .map(|&b| match b {
                0..32 => format!("<{b:02X}>"),
                _ => char::from(b).to_string(),
            })
            .collect();
        files.push(format!("{shown}{long}:{text}"));
    }
}

/// Run the probe's lines on `drive` and return where the result isn't
/// Windows 98 SE's, but for `OTHERWISE` and `otherwise`, and those of them
/// where it is.
fn differences(cpu: &mut Cpu, drive: char, otherwise: &[&str]) -> Vec<String> {
    let on_drive = |text: &str| text.replace("C:", &format!("{drive}:"));
    let mut found = Vec::new();
    run_command_line(cpu, &format!("{drive}:"));
    run_command_line(cpu, "MD \\PRB");
    let files = format!("{drive}:\\PRB\\FILES.BAT");
    cpu.bus.disk.write_whole_file(&files, FILES.as_bytes(), None).unwrap();
    for (i, case) in cases().iter().enumerate() {
        let dir = format!("{drive}:\\PRB\\W{:03}", i + 1);
        run_command_line(cpu, &format!("MD {dir}"));
        run_command_line(cpu, &format!("CD {dir}"));
        for line in FILES.lines().skip(1) {
            run_command_line(cpu, line);
        }
        cpu.bus.vga.vram_text.iter_mut().for_each(|b| *b = 0);
        cpu.bus.set_console_cursor(0, 0);
        run_command_line(cpu, &on_drive(case.line));
        let printed = screen(cpu);
        let mut files = Vec::new();
        list(cpu, &dir, "", &mut files);
        files.sort();
        let expected: Vec<String> = case.printed.iter().map(|text| on_drive(text)).collect();
        let same = printed == expected && files == case.files;
        if same == (OTHERWISE.contains(&case.line) || otherwise.contains(&case.line)) {
            let only = |a: &[String], b: &[String]| -> Vec<String> {
                a.iter().filter(|text| !b.contains(text)).cloned().collect()
            };
            found.push(format!(
                "{}\n  printed {printed:?}\n  Windows {expected:?}\n  only here {:?}\n  only Windows {:?}",
                case.line,
                only(&files, &case.files),
                only(&case.files, &files),
            ));
        }
    }
    found
}

fn scratch(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("rust_dos_quoted_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

#[test]
fn quoted_names_work_as_on_windows_98_on_a_folder() {
    let mut cpu = Cpu::new(scratch("folder"));
    let found = differences(&mut cpu, 'C', OTHERWISE_ON_A_FOLDER);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn quoted_names_work_as_on_windows_98_on_a_disk_image() {
    let mut cpu = Cpu::new(scratch("image"));
    let image = DiskImage::blank_hard_disk("quoted.img", 16 << 20, None).unwrap();
    cpu.bus.mount_disk_image(3, image, MountOptions::default()).unwrap();
    let found = differences(&mut cpu, 'D', OTHERWISE_ON_AN_IMAGE);
    assert!(found.is_empty(), "{}", found.join("\n"));
}
