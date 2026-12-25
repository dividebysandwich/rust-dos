//! COPY, REN, DEL, TYPE, MD, RD and redirections with names in double
//! quotes, against what Windows 98 SE printed and made for the same lines
//! (`fixtures/probe-quoted-names`).

use rust_dos::cpu::Cpu;
use rust_dos::disk::MountOptions;
use rust_dos::diskimage::DiskImage;
use rust_dos::exec::run_command_line;
use std::path::PathBuf;

const RESULTS: &[u8] =
    include_bytes!("../../fixtures/probe-quoted-names/results-win98se-86box.txt");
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
    "COPY *.TXT LPT1",
    "COPY *.TXT COM1",
    "COPY *.TXT/B ALL",
    "REN *.TXT *.BAK",
    "REN MY*.* YOUR*.*",
    "REN A*.TXT C*.TXT",
    "DEL LongerN*.text",
    "DEL My*",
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
    // Outside quotes a '/' separates folders too, where Windows 98 SE
    // starts a switch.
    "TYPE A.TXT/X",
    r#"MD "New Folder"/X"#,
    "COPY A.TXT/BC.TXT",
    "REN A.TXT/X B.TXT",
    "ECHO x>N.TXT/y",
    "ECHO x>/N.TXT",
    "DEL A.TXT/X",
    r#"RD "Empty Folder"/X"#,
    "DEL MYFOLD~1/C.TXT",
    "MD MYFOLD~1/SUB",
    "ECHO x>MYFOLD~1/N.TXT",
    "COPY /QQ A.TXT C.TXT",
    // A blank more or less in a message.
    r#"COPY "" C.TXT"#,
    r#"DEL """#,
    "COPY A.TXT / C.TXT",
    // IF looks before the output file is made.
    "IF NOT EXIST L.TXT ECHO y >L.TXT",
    "IF EXIST NONE.TXT ECHO y >L.TXT",
    // The file after '>' keeps its text until a built-in has read it.
    "TYPE A.TXT >A.TXT",
    "SORT <A.TXT >A.TXT",
    // Questions, which rust-dos's commands don't ask.
    "DEL *.*",
    r#"DEL "*""#,
    r#"DEL "My Folder""#,
    r#"DEL "My Folder\*.*""#,
    "DEL A.TXT /P",
    // It would refuse this one, which says that it wants none.
    "DEL *.TXT /Q",
    r#"COPY /-Y A.TXT "My File.txt""#,
    // Odd corners of COPY.
    "COPY /AX A.TXT C.TXT",
    "COPY /VX A.TXT C.TXT",
    "COPY /YX A.TXT C.TXT",
    "COPY /-X A.TXT C.TXT",
    r#"COPY A.TXT+"My File.txt" A+B.txt"#,
    r#"COPY A.TXT+"A+B.txt" "A+B.txt""#,
    r#"COPY "My File.txt"+A.TXT A.TXT"#,
    r#"COPY "NUL" C.TXT"#,
    "COPY +A.TXT C.TXT",
    "COPY A.TXT,,C.TXT",
    "COPY A.TXT+,, ",
    "COPY NONE.TXT+NIL.TXT",
    "COPY *.TXT CON",
    r#"COPY "A.TXT" "My Folder/*.BAK""#,
    r#"COPY "My Folder" "New Folder\*.*""#,
    r#"COPY *.TXT "My Folder" >L.TXT"#,
    "COPY EMPTY.TXT+A.TXT A.TXT",
    // CD.
    "CD My Folder",
    r#"CD "My Folder" X"#,
    // FOR's commands run on a running machine only: batch_tests has them.
    "FOR %A IN (1 2) DO ECHO %A >L.TXT",
    r#"FOR %A IN (A.TXT) DO DEL %A >"No Folder\L.TXT""#,
    // This message ends in a full stop here.
    "CALL NONE.BAT >L.TXT",
    // With nothing to read from, SORT waits for the keyboard. The probe
    // answers it.
    r#"SORT <"""#,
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

/// A line of the probe: what the probe set up for it (`run.c`), what it
/// printed, and the files after it.
struct Case {
    line: String,
    setup: Vec<String>,
    printed: Vec<String>,
    files: Vec<String>,
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut in_files = false;
    let results = rust_dos::dosstr::from_bytes(RESULTS);
    for text in results.lines().take_while(|text| *text != "done") {
        let numbered = text
            .strip_prefix('[')
            .and_then(|rest| rest.split_once("] "))
            .filter(|(number, _)| number.parse::<u32>().is_ok());
        if let Some((_, line)) = numbered {
            let line = line.to_string();
            cases.push(Case { line, setup: Vec::new(), printed: Vec::new(), files: Vec::new() });
            in_files = false;
            continue;
        }
        let case = cases.last_mut().unwrap();
        if text == "---" {
            in_files = true;
        } else if text.starts_with('@') {
            case.setup.push(text.to_string());
        } else if in_files {
            // Without the 8.3 name between the name and the text.
            let (name, rest) = text.trim_start().rsplit_once(" (").unwrap();
            let (_, contents) = rest.split_once(')').unwrap();
            case.files.push(format!("{name}{contents}"));
        } else if let Some(row) = text.strip_prefix("CON:") {
            // The screen's text came before the count of files.
            let count = case.printed.len() - 1;
            // `screen` shows a control character as a blank.
            case.printed.insert(count, row.replace("<1A>", " ").trim_end().to_string());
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

/// Make what a line's `@` directive asks for in the current folder, as the
/// probe's `run.c` does. Those about a question's answer change nothing,
/// as rust-dos's commands ask none.
fn set_up(cpu: &mut Cpu, directive: &str) {
    let files: &[(&str, &[u8])] = match directive {
        "@EOF" => &[
            ("MID.TXT", b"one\r\n\x1Atwo\r\n"),
            ("END.TXT", b"end\r\n\x1A"),
            ("ONE.DAT", b"bin\x1Aary\r\n"),
        ],
        "@LONG" => &[("My.Old.File.txt", b"dots\r\n"), ("LongerName.text", b"longer\r\n")],
        "@EMPTY" => &[("EMPTY.TXT", b"")],
        _ => &[],
    };
    let was = cpu.bus.disk.set_long_name_call(true);
    for (name, text) in files {
        cpu.bus.disk.write_whole_file(name, text, None).unwrap();
    }
    cpu.bus.disk.set_long_name_call(was);
    let attribute = match directive.get(..3) {
        Some("@H ") => 0x02,
        Some("@S ") => 0x04,
        Some("@R ") => 0x01,
        _ => return,
    };
    cpu.bus.disk.set_file_attribute(&directive[3..], attribute).unwrap();
}

/// Run the probe's lines on `drive` and return where the result isn't
/// Windows 98 SE's, but for `OTHERWISE` and `otherwise`, and those of them
/// where it is. Without `attributes`, as a host folder has none of DOS's,
/// the lines about a hidden, system or read-only file are left out.
fn differences(
    cpu: &mut Cpu,
    drive: char,
    otherwise: &[&str],
    attributes: bool,
) -> Vec<String> {
    let on_drive = |text: &str| text.replace("C:", &format!("{drive}:"));
    let mut found = Vec::new();
    run_command_line(cpu, &format!("{drive}:"));
    run_command_line(cpu, "MD \\PRB");
    let files = format!("{drive}:\\PRB\\FILES.BAT");
    cpu.bus.disk.write_whole_file(&files, FILES.as_bytes(), None).unwrap();
    let sets_attributes = |setup: &String| ["@H", "@S", "@R"].iter().any(|d| setup.starts_with(d));
    for (i, case) in cases().iter().enumerate() {
        if !attributes && case.setup.iter().any(sets_attributes) {
            continue;
        }
        let dir = format!("{drive}:\\PRB\\W{:03}", i + 1);
        run_command_line(cpu, &format!("MD {dir}"));
        run_command_line(cpu, &format!("CD {dir}"));
        for line in FILES.lines().skip(1) {
            run_command_line(cpu, line);
        }
        for directive in &case.setup {
            set_up(cpu, directive);
        }
        cpu.bus.vga.vram_text.iter_mut().for_each(|b| *b = 0);
        cpu.bus.set_console_cursor(0, 0);
        run_command_line(cpu, &on_drive(&case.line));
        let printed = screen(cpu);
        let mut files = Vec::new();
        list(cpu, &dir, "", &mut files);
        files.sort();
        let expected: Vec<String> = case.printed.iter().map(|text| on_drive(text)).collect();
        let same = printed == expected && files == case.files;
        if same == (OTHERWISE.contains(&&*case.line) || otherwise.contains(&&*case.line)) {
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
    let found = differences(&mut cpu, 'C', OTHERWISE_ON_A_FOLDER, false);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn quoted_names_work_as_on_windows_98_on_a_disk_image() {
    let mut cpu = Cpu::new(scratch("image"));
    let image = DiskImage::blank_hard_disk("quoted.img", 16 << 20, None).unwrap();
    cpu.bus.mount_disk_image(3, image, MountOptions::default()).unwrap();
    let found = differences(&mut cpu, 'D', OTHERWISE_ON_AN_IMAGE, true);
    assert!(found.is_empty(), "{}", found.join("\n"));
}
