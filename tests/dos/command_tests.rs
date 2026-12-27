use rust_dos::command::{CommandDispatcher, DirSwitches, parse_dir_args, split_command, unquote};
use rust_dos::cpu::Cpu;
use rust_dos::shell::{ShellWait, feed_wait, take_key};
use rust_dos::disk::{DriveKind, MountOptions};
use rust_dos::diskimage::DiskImage;
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str, dirs: &[&str]) -> PathBuf {
    let base = PathBuf::from("target/test_command").join(name);
    let _ = fs::remove_dir_all(&base);
    for d in dirs {
        fs::create_dir_all(base.join(d)).unwrap();
    }
    // As the program shows host paths: without Windows' `\\?\`.
    rust_dos::hostfs::canonicalize_plain(&base).unwrap()
}

/// Run a shell command line and return what it printed. A row ends where
/// the printing did: the spaces the command printed stay, so a line that
/// wrapped at a space joins up again without the rows' line breaks.
fn run(cpu: &mut Cpu, line: &str) -> String {
    clear_screen(cpu);
    let (command, args) = split_command(line);
    assert!(
        CommandDispatcher::new().dispatch(cpu, command, args),
        "{} is not a built-in",
        command
    );
    screen(cpu)
}

fn clear_screen(cpu: &mut Cpu) {
    for b in cpu.bus.vga.vram_text.iter_mut() {
        *b = 0;
    }
    cpu.bus.set_console_cursor(0, 0);
}

/// The text on the screen, as `run` returns it.
fn screen(cpu: &Cpu) -> String {
    cpu.bus
        .vga
        .vram_text
        .chunks(160)
        .take(25)
        .map(|row| {
            row.iter()
                .step_by(2)
                .map(|&b| b as char)
                .collect::<String>()
                .trim_end_matches('\0')
                .replace('\0', " ")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

#[test]
fn drive_letter_switches_drives() {
    let base = scratch("switch", &["c", "d"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();

    assert_eq!(run(&mut cpu, "d:"), "");
    assert_eq!(cpu.bus.disk.get_current_drive(), 3);
    assert_eq!(run(&mut cpu, "Q:"), "Invalid drive specification");
    assert_eq!(cpu.bus.disk.get_current_drive(), 3);
    run(&mut cpu, "Z:");
    assert_eq!(cpu.bus.disk.get_current_drive(), 25);
}

#[test]
fn dosconfig_asks_for_the_settings_window() {
    let base = scratch("dosconfig", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    assert!(!cpu.bus.config_ui_requested);
    assert_eq!(run(&mut cpu, "dosconfig"), "");
    assert!(cpu.bus.config_ui_requested);
}

#[test]
fn drives_keep_their_mount_options() {
    let base = scratch("options", &["c", "floppy"]);
    let mut cpu = Cpu::new(base.join("c"));
    let opts = MountOptions { kind: DriveKind::Floppy, label: Some("disk 1".into()), read_only: true, ..Default::default() };
    cpu.bus.mount_drive(0, &base.join("floppy"), opts.clone(), false).unwrap();
    let info = cpu.bus.disk.drive_info(0).unwrap();
    // The label as given, not as DOS shows it.
    let mount = info.mount.unwrap();
    assert_eq!((info.label.as_str(), mount.path, mount.opts), ("DISK 1", base.join("floppy"), opts));
    assert_eq!(cpu.bus.disk.drive_info(2).unwrap().mount.unwrap().opts, MountOptions::default());
    assert!(cpu.bus.disk.drive_info(25).unwrap().mount.is_none());
}

#[test]
fn mount_takes_a_host_folder_named_in_code_page_437() {
    // `MOUNT E ...\Über` typed at the prompt, or queued from a
    // configuration's [autoexec]: the Ü is 9Ah on the DOS side.
    let base = scratch("mount_cp437", &["c", "\u{DC}ber"]);
    let mut cpu = Cpu::new(base.join("c"));
    let host = format!("MOUNT E \"{}\"", base.join("\u{DC}ber").display());
    let line = rust_dos::dosstr::from_bytes(&rust_dos::dosstr::encode_cp437(&host));
    let (command, args) = split_command(&line);
    assert!(CommandDispatcher::new().dispatch(&mut cpu, command, args));
    assert_eq!(cpu.bus.disk.drive_kind(4), Some(DriveKind::HardDisk));
}

#[test]
fn mount_takes_a_host_folder_with_a_letter_code_page_437_lacks() {
    // `MOUNT E ...\Bjørn` from a configuration's [autoexec]: code page 437
    // has no ø, so the line carries its Latin-1 byte F8h, which MOUNT
    // reads back as ø when ° (F8h in code page 437) names nothing.
    let base = scratch("mount_latin1", &["c", "Bj\u{F8}rn"]);
    let mut cpu = Cpu::new(base.join("c"));
    let host = format!("MOUNT E \"{}\"", base.join("Bj\u{F8}rn").display());
    let line = rust_dos::dosstr::from_bytes(&rust_dos::dosstr::encode_cp437(&host));
    let (command, args) = split_command(&line);
    assert!(CommandDispatcher::new().dispatch(&mut cpu, command, args));
    assert_eq!(cpu.bus.disk.drive_kind(4), Some(DriveKind::HardDisk));
}

#[test]
fn mount_shows_host_paths_in_code_page_437() {
    // The Ü of a host folder `Über` shows as code page 437's Ü (9Ah) in
    // MOUNT's messages and its list, and a character code page 437 lacks
    // as '?': the Latin-1 ø too, not as the glyph of its byte (°).
    let folders = ["c", "\u{DC}ber", "Euro \u{20AC}", "Bj\u{F8}rn"];
    let base = scratch("mount_cp437_shown", &folders);
    let mut cpu = Cpu::new(base.join("c"));
    let host = format!("MOUNT E \"{}\"", base.join("\u{DC}ber").display());
    let line = rust_dos::dosstr::from_bytes(&rust_dos::dosstr::encode_cp437(&host));
    let shown = run(&mut cpu, &line).replace('\n', "");
    // The host's separator: '\' on Windows, '/' elsewhere.
    let sep = std::path::MAIN_SEPARATOR;
    assert!(shown.ends_with(&format!("{sep}\u{9A}ber")), "{:?}", shown);
    let euro = base.join("Euro \u{20AC}");
    cpu.bus.mount_drive(5, &euro, MountOptions::default(), false).unwrap();
    let bjorn = base.join("Bj\u{F8}rn");
    cpu.bus.mount_drive(6, &bjorn, MountOptions::default(), false).unwrap();
    let listing = run(&mut cpu, "MOUNT").replace('\n', "");
    assert!(listing.contains(&format!("{sep}\u{9A}ber")), "{:?}", listing);
    assert!(listing.contains(&format!("{sep}Euro ?")), "{:?}", listing);
    assert!(listing.contains(&format!("{sep}Bj?rn")), "{:?}", listing);
}

#[test]
fn mount_lists_mounts_and_unmounts() {
    let base = scratch("mount", &["c", "floppy", "cd"]);
    let mut cpu = Cpu::new(base.join("c"));

    let out = run(
        &mut cpu,
        &format!(
            "MOUNT a {} floppy -label disk1",
            base.join("floppy").display()
        ),
    );
    assert!(out.starts_with("Drive A: is mounted as floppy"), "{}", out);
    assert_eq!(cpu.bus.disk.drive_kind(0), Some(DriveKind::Floppy));
    assert_eq!(cpu.bus.read_16(0x0410) & 1, 1);

    let out = run(&mut cpu, &format!("MOUNT a {}", base.join("cd").display()));
    assert_eq!(out, "Drive A: is already mounted");

    let out = run(
        &mut cpu,
        &format!("mount D \"{}\" -t cdrom", base.join("cd").display()),
    );
    assert!(out.starts_with("Drive D: is mounted as cdrom"), "{}", out);

    // Long host paths wrap at 80 columns, so compare the unwrapped text.
    let listing = run(&mut cpu, "MOUNT").replace('\n', "");
    let floppy = format!(
        "A:    floppy  DISK1       {}",
        base.join("floppy").display()
    );
    assert!(listing.contains(&floppy), "{}", listing);
    let cd = format!(
        "D:    cdrom   RUSTDOS     {} (read-only)",
        base.join("cd").display()
    );
    assert!(listing.contains(&cd), "{}", listing);
    assert!(listing.contains("C:    hdd     RUSTDOS"), "{}", listing);
    assert!(
        listing.ends_with("Z:    virtual RUSTDOS     (built-in)"),
        "{}",
        listing
    );

    assert_eq!(run(&mut cpu, "MOUNT -u a"), "Drive A: has been unmounted");
    assert!(!cpu.bus.disk.is_mounted(0));
    assert_eq!(cpu.bus.read_16(0x0410) & 1, 0);
    assert_eq!(run(&mut cpu, "MOUNT -u z"), "Drive Z: cannot be unmounted");

    let out = run(&mut cpu, "MOUNT e");
    assert!(out.starts_with("Missing host directory"), "{}", out);
    let out = run(&mut cpu, &format!("MOUNT e {} zip", base.display()));
    assert!(out.starts_with("Unknown option 'zip'"), "{}", out);
    let out = run(
        &mut cpu,
        &format!("MOUNT e {}", base.join("nope").display()),
    );
    assert!(
        out.replace('\n', "").ends_with("nope isn't there"),
        "{}",
        out
    );
}

#[test]
fn unmount_c_releases_the_old_folder_before_mounting_another() {
    let base = scratch("replace_c", &["old", "DOS Files"]);
    fs::write(base.join("old/MARK.TXT"), "original").unwrap();
    fs::write(base.join("DOS Files/MARK.TXT"), "replacement").unwrap();
    let mut cpu = Cpu::new(base.join("old"));
    let mount = format!("MOUNT C \"{}\"", base.join("DOS Files").display());

    assert!(run(&mut cpu, &mount).contains("MOUNT -u C"));
    assert_eq!(run(&mut cpu, "TYPE C:\\MARK.TXT"), "original");
    let handle = cpu.bus.disk.open_file("C:\\MARK.TXT", 0, 0).unwrap();
    assert_eq!(run(&mut cpu, "MOUNT -u C"), "Drive C: has been unmounted");
    assert_eq!(run(&mut cpu, "CD"), "Z:\\");
    assert!(cpu.bus.disk.read_file(handle, 1).is_err());
    assert_eq!(run(&mut cpu, "TYPE C:\\MARK.TXT"), "File not found - C:\\MARK.TXT");
    // What stops a mount on the empty C: isn't what was on it.
    let file = base.join("old/MARK.TXT");
    let out = run(&mut cpu, &format!("{mount} -overlay \"{}\"", file.display()));
    assert!(!out.contains("is mounted") && !out.contains("MOUNT -u C"), "{out}");
    assert!(run(&mut cpu, &mount).starts_with("Drive C: is mounted"));
    run(&mut cpu, "C:");
    assert_eq!(run(&mut cpu, "TYPE MARK.TXT"), "replacement");
    assert_eq!(fs::read_to_string(base.join("old/MARK.TXT")).unwrap(), "original");
}

#[test]
fn cd_is_per_drive() {
    let base = scratch("cd", &["c/CSUB", "d/SUB"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();

    assert_eq!(run(&mut cpu, "CD D:\\SUB"), "");
    assert_eq!(cpu.bus.disk.get_current_drive(), 2);
    assert_eq!(run(&mut cpu, "CD"), "C:\\");
    assert_eq!(run(&mut cpu, "CD D:"), "D:\\SUB");
    assert_eq!(run(&mut cpu, "CD CSUB"), "");
    assert_eq!(run(&mut cpu, "CD"), "C:\\CSUB");
    assert_eq!(run(&mut cpu, "CD NOPE"), "Invalid directory");
    assert_eq!(run(&mut cpu, "CD Q:"), "Invalid drive specification");
}

#[test]
fn dir_lists_any_drive() {
    let base = scratch("dir", &["c", "d/SUB"]);
    fs::write(base.join("d/SUB/readme.txt"), b"hello").unwrap();
    fs::write(base.join("d/SUB/game.exe"), vec![0u8; 1234]).unwrap();
    fs::write(base.join("d/SUB/Long File Name.txt"), b"x").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    let opts = MountOptions {
        kind: DriveKind::Floppy,
        label: Some("DATA".to_string()),
        read_only: false,
        ..Default::default()
    };
    cpu.bus
        .mount_drive(3, &base.join("d"), opts, false)
        .unwrap();

    let out = run(&mut cpu, "DIR D:\\SUB\\*.TXT");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], " Volume in drive D is DATA");
    assert_eq!(lines[1], " Directory of D:\\SUB");
    assert!(
        lines[3].starts_with("LONGFI~1 TXT              1 "),
        "{}",
        lines[3]
    );
    assert!(
        lines[4].starts_with("README   TXT              5 "),
        "{}",
        lines[4]
    );
    assert_eq!(lines[5].trim(), "2 file(s)              6 bytes");
    // Two 512-byte clusters used on an empty 1.44 MB floppy + the SUB dir
    assert_eq!(lines[6].trim(), "1,454,592 bytes free");

    let out = run(&mut cpu, "DIR D:\\SUB");
    assert!(out.contains("GAME     EXE          1,234"), "{}", out);
    assert!(out.contains("\n.            <DIR>\n"), "{}", out);

    let out = run(&mut cpu, "DIR Z:");
    assert!(out.contains("COMMAND  COM"), "{}", out);

    assert_eq!(run(&mut cpu, "DIR Q:"), "Invalid drive specification");
    assert!(run(&mut cpu, "DIR D:\\SUB\\*.BAT").ends_with("File not found"));
}

#[test]
fn dir_switches_follow_the_path_or_each_other() {
    let (switches, path) = parse_dir_args("D:\\GAMES/W/P");
    assert_eq!(path, "D:\\GAMES");
    assert!(switches.wide && switches.pause && !switches.bare);
    let (switches, path) = parse_dir_args("/p *.EXE /W /-p /b /o:n /a");
    assert_eq!(path, "*.EXE");
    assert_eq!(switches, DirSwitches { wide: true, pause: false, bare: true });
}

#[test]
fn dir_takes_a_quoted_path() {
    // Windows 98 SE's COMMAND.COM lists `DIR "C:\PRB\N\Square Soft, Inc"`
    // (a probe in 86Box), and a switch may follow the closing quote.
    let (switches, path) = parse_dir_args("\"C:\\Program Files\\Square Soft, Inc\"/B");
    assert_eq!(path, "C:\\Program Files\\Square Soft, Inc");
    assert!(switches.bare);
    let (switches, path) = parse_dir_args("/w C:\\\"Program Files\"\\GAME");
    assert_eq!(path, "C:\\Program Files\\GAME");
    assert!(switches.wide);

    let base = scratch("dir_quoted", &["c", "d/Square Soft, Inc/Game Dir"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    let out = run(&mut cpu, "DIR \"D:\\Square Soft, Inc\"");
    assert!(out.contains("GAMEDI~1     <DIR>"), "{}", out);
    assert!(!out.contains("File not found"), "{}", out);
    let out = run(&mut cpu, "DIR \"D:\\Square Soft, Inc\" /B");
    assert_eq!(out.trim(), "GAMEDI~1", "{}", out);
}

#[test]
fn dir_takes_a_quoted_long_path_on_a_disk_image() {
    // DOS's 8.3 names can't find "Square Soft, Inc" on a FAT disk, where
    // the probe in fixtures/probe-host-aliases listed it: DIR looks again
    // by long names, as CD does.
    let base = scratch("dir_quoted_image", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    let image = DiskImage::blank_hard_disk("long.img", 8 << 20, None).unwrap();
    cpu.bus.mount_disk_image(3, image, MountOptions::default()).unwrap();
    for folder in [r"D:\Square Soft, Inc", r"D:\Square Soft, Inc\Game Dir"] {
        cpu.bus.disk.long_name_call(|disk| disk.create_directory(folder)).unwrap();
    }
    let out = run(&mut cpu, "DIR \"D:\\Square Soft, Inc\"");
    assert!(out.contains("GAMEDI~1     <DIR>"), "{}", out);
    assert!(!out.contains("File not found"), "{}", out);
    let out = run(&mut cpu, "DIR \"D:\\Square Soft, Inc\" /B");
    assert_eq!(out.trim(), "GAMEDI~1", "{}", out);
    // A pattern that matches nothing there still finds nothing.
    let out = run(&mut cpu, "DIR \"D:\\Square Soft, Inc\\*.EXE\"");
    assert!(out.ends_with("File not found"), "{}", out);
}

/// D: with MANY, which holds SUB and 30 files.
fn many_files(name: &str) -> Box<Cpu> {
    let base = scratch(name, &["c", "d/MANY/SUB"]);
    for i in 1..=30 {
        fs::write(base.join(format!("d/MANY/file{:02}.txt", i)), b"x").unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    cpu
}

#[test]
fn dir_wide_lists_five_names_to_a_line() {
    let mut cpu = many_files("dir_wide");
    let out = run(&mut cpu, "DIR D:\\MANY /W");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[1], " Directory of D:\\MANY");
    // ".", "..", SUB and 30 files: 33 names on 7 lines.
    let names = &lines[3..10];
    for line in &names[..6] {
        for column in (15..75).step_by(15) {
            let (before, at) = line.split_at(column);
            assert!(before.ends_with(' ') && !at.starts_with(' '), "{:?}", line);
        }
        assert!(line.len() > 60 && line.len() <= 74, "{:?}", line);
    }
    assert_eq!(names[6].split_whitespace().count(), 3, "{:?}", names[6]);
    check_wide_names(names.iter().copied());
    assert_eq!(lines[10].trim(), "30 file(s)             30 bytes");
    assert!(lines[11].ends_with(" bytes free"), "{}", lines[11]);
    assert_eq!(lines.len(), 12);
}

fn check_wide_names<'a>(lines: impl Iterator<Item = &'a str>) {
    let mut names: Vec<_> = lines.flat_map(str::split_whitespace).collect();
    names.sort_unstable();
    let mut expected: Vec<_> = (1..=30).map(|i| format!("FILE{i:02}.TXT")).collect();
    expected.extend(["[.]", "[..]", "[SUB]"].map(String::from));
    expected.sort_unstable();
    assert_eq!(names, expected);
}

#[test]
fn dir_bare_lists_the_names_alone() {
    let mut cpu = many_files("dir_bare");
    let out = run(&mut cpu, "DIR D:\\MANY\\FILE0*.TXT /B");
    let mut lines: Vec<_> = out.lines().collect();
    lines.sort_unstable();
    let expected: Vec<_> = (1..=9).map(|i| format!("FILE0{i}.TXT")).collect();
    assert_eq!(lines, expected);
}

#[test]
fn dir_pauses_after_each_screenful() {
    let mut cpu = many_files("dir_pause");
    // 3 header lines, 33 entries and 2 totals: 23 lines on the first
    // screen, the 25 rows' less two, then the prompt.
    let out = run(&mut cpu, "DIR D:\\MANY /P");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 24, "{}", out);
    assert_eq!(lines[0], " Volume in drive D is RUSTDOS");
    assert_eq!(lines[23], "Press any key to continue . . .");
    assert!(matches!(cpu.shell_wait, Some(ShellWait::Dir(_))));

    // The rest after a key, below a line saying which directory.
    clear_screen(&mut cpu);
    assert!(take_key(&mut cpu, b' ' as u16));
    assert!(cpu.shell_wait.is_none());
    let out = screen(&cpu);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "");
    assert_eq!(lines[1], "(continuing D:\\MANY)");
    assert_eq!(lines.len(), 2 + 13 + 2, "{}", out);
    assert!(lines[16].ends_with(" bytes free"), "{}", out);
}

#[test]
fn dir_wide_pauses_by_the_text_modes_rows() {
    let mut cpu = many_files("dir_wide_pause");
    // A text mode of 10 rows: 8 lines a screenful.
    cpu.bus.write_8(0x0484, 9);
    let out = run(&mut cpu, "DIR/W/P D:\\MANY");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 9, "{}", out);
    assert!(lines[7].starts_with("FILE"), "{}", out);
    assert_eq!(lines[8], "Press any key to continue . . .");
    let first_page = lines[3..8].iter().copied();

    clear_screen(&mut cpu);
    assert!(take_key(&mut cpu, b'x' as u16));
    let out = screen(&cpu);
    let lines: Vec<&str> = out.lines().collect();
    // The continuing line, 2 lines of names and the totals.
    assert_eq!(lines[1], "(continuing D:\\MANY)");
    assert_eq!(lines.len(), 6, "{}", out);
    assert!(lines[4].ends_with(" bytes"), "{}", out);
    check_wide_names(first_page.chain(lines[2..4].iter().copied()));
    assert!(cpu.shell_wait.is_none());
}

#[test]
fn dir_pauses_by_the_rows_its_lines_wrap_to() {
    let mut cpu = many_files("dir_pause_40");
    // Every line: the first screenful on 80 columns, and the rest.
    let first = run(&mut cpu, "DIR D:\\MANY /P");
    let Some(ShellWait::Dir(rest)) = cpu.shell_wait.take() else {
        panic!("no wait")
    };
    let rest = rest.lines.iter().map(String::as_str);
    let all: Vec<&str> = first.lines().take(23).chain(rest).collect();
    // 40 columns: a line longer than 39 takes two rows of the 23 a
    // screenful has.
    cpu.bus.write_16(0x044A, 40);
    run(&mut cpu, "DIR D:\\MANY /P");
    let Some(ShellWait::Dir(pages)) = &cpu.shell_wait else {
        panic!("no wait")
    };
    let shown = all.len() - pages.lines.len();
    let rows = |lines: &[&str]| lines.iter().map(|l| l.len() / 40 + 1).sum::<usize>();
    assert!(rows(&all[..shown]) <= 23, "{:?}", &all[..shown]);
    assert!(rows(&all[..shown + 1]) > 23, "{:?}", &all[..shown]);
    assert!(shown < 23, "{}", shown);
}

#[test]
fn dir_pause_takes_redirected_input_to_its_end() {
    let mut cpu = many_files("dir_pause_input");
    run(&mut cpu, "DIR D:\\MANY /P");
    clear_screen(&mut cpu);
    // A key from the input, then its end: both screens after the first.
    cpu.bus.write_8(0x0484, 9);
    feed_wait(&mut cpu, b"x");
    assert!(cpu.shell_wait.is_none());
    let out = screen(&cpu);
    assert!(out.contains("Press any key to continue . . ."), "{}", out);
    assert!(out.trim_end().ends_with(" bytes free"), "{}", out);
}

#[test]
fn dir_bare_of_an_empty_directory_finds_nothing() {
    let mut cpu = many_files("dir_bare_empty");
    let out = run(&mut cpu, "DIR D:\\MANY\\SUB /B");
    assert_eq!(out.trim_end(), "File not found");
}

#[test]
fn ls_lists_names_in_columns() {
    let base = scratch("ls", &["c", "d/GAMES", "d/docs", "d/MANY"]);
    for name in ["readme.txt", "setup.exe", "install.bat", "config.sys", "cdrom.com", "notes"] {
        fs::write(base.join("d").join(name), b"x").unwrap();
    }
    fs::write(base.join("d/GAMES/doom.exe"), b"x").unwrap();
    for i in 1..=8 {
        fs::write(base.join(format!("d/MANY/file{:02}.txt", i)), b"x").unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    let attr = |cpu: &Cpu, row: usize, col: usize| cpu.bus.vga.vram_text[(row * 80 + col) * 2 + 1];

    // Directories first in capitals, then the files in lower case, as
    // many to a line as fit. Each column is as wide as its longest name.
    assert_eq!(
        run(&mut cpu, "LS D:"),
        "DOCS       GAMES  MANY  cdrom.com  config.sys  install.bat  notes  readme.txt\n\
         setup.exe"
    );
    assert_eq!(attr(&cpu, 0, 0), 0x09, "directories are blue");
    assert_eq!(attr(&cpu, 0, 24), 0x0A, "programs are green");
    assert_eq!(attr(&cpu, 0, 35), 0x07, "other files are gray");
    assert_eq!(attr(&cpu, 0, 47), 0x0A, "batch files are green");
    assert_eq!(attr(&cpu, 1, 0), 0x0A);

    // Twelve-column names, six to a line and filled row by row.
    assert_eq!(
        run(&mut cpu, "ls d:\\many"),
        "file01.txt  file02.txt  file03.txt  file04.txt  file05.txt  file06.txt\n\
         file07.txt  file08.txt"
    );

    assert_eq!(run(&mut cpu, "ls d:\\games"), "doom.exe");
    run(&mut cpu, "D:");
    run(&mut cpu, "CD GAMES");
    assert_eq!(run(&mut cpu, "ls"), "doom.exe");
    assert!(run(&mut cpu, "ls ..").starts_with("DOCS       GAMES  MANY"));
    // "c*" is "c*.*", and names two patterns both find are listed once.
    assert_eq!(run(&mut cpu, "ls d:\\c*"), "cdrom.com  config.sys");
    assert_eq!(run(&mut cpu, "ls d:\\*.exe d:\\s*"), "setup.exe");
    assert!(run(&mut cpu, "LS Z:").contains("command.com"));

    assert_eq!(run(&mut cpu, "ls d:*.zip"), "No files or subdirectories to display");
    assert_eq!(run(&mut cpu, "ls /x"), "Invalid switch - /x");
    assert_eq!(run(&mut cpu, "ls d:\\g*\\doom.exe"), "Unhandled wildcard pattern - d:\\g*\\doom.exe");
    assert!(run(&mut cpu, "ls /?").starts_with("Lists the files and directories"));
}

#[test]
fn type_reads_drive_qualified_paths() {
    let base = scratch("type", &["c", "d/SUB"]);
    fs::write(base.join("d/SUB/a.txt"), b"line one\nline two").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus
        .mount_drive(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();

    assert_eq!(run(&mut cpu, "TYPE D:\\SUB\\A.TXT"), "line one\nline two");
    assert_eq!(run(&mut cpu, "TYPE D:\\SUB\\NONE.TXT"), "File not found - D:\\SUB\\NONE.TXT");
}

#[test]
fn autoexec_lines_queue_before_autoexec_bat() {
    let base = scratch("autoexec", &["c"]);
    fs::write(
        base.join("c/AUTOEXEC.BAT"),
        "@ECHO OFF\r\nREM setup\r\n\r\nGAME\r\n",
    )
    .unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus.disk.set_current_drive(25); // AUTOEXEC.BAT is found on C: regardless

    cpu.queue_host_lines(["MOUNT A floppy", "  ", "rem comment", "A:"]);
    assert!(cpu.queue_batch_file("C:\\AUTOEXEC.BAT"));
    assert_eq!(cpu.batch.pending_lines(), ["MOUNT A floppy", "rem comment", "A:", "@ECHO OFF", "REM setup", "GAME"]);
}

#[test]
fn mixer_sets_volumes_and_shows_the_table() {
    let mut cpu = Cpu::new(scratch("mixer", &["c"]).join("c"));
    let out = run(&mut cpu, "MIXER x30 opl 150 pcspeaker d-6 r40");
    assert!(out.starts_with("Channel"), "{}", out);
    let opl = out.lines().find(|l| l.starts_with("OPL")).unwrap();
    assert!(opl.contains(" 150:150") && opl.contains("+3.52"), "{}", opl);
    assert!(opl.contains("Stereo") && opl.contains("30"), "crossfeed on every stereo channel: {}", opl);
    let speaker = out.lines().find(|l| l.starts_with("PCSPEAKER")).unwrap();
    assert!(speaker.contains("  50:50") && speaker.contains("Mono") && speaker.contains("40"), "{}", speaker);
    // The volumes and the reverb that came on are the settings', for the
    // frontend to take over.
    let settings = cpu.bus.mixer.settings();
    assert_eq!(settings.level(rust_dos::mixer::Channel::Fm), 150);
    assert_eq!(settings.reverb, rust_dos::mixer::ReverbPreset::Medium);
    assert!(std::mem::take(&mut cpu.bus.mixer_changed));
    assert_eq!(cpu.bus.mixer.reverb_send(rust_dos::mixer::Channel::Speaker), 0.4);
}

#[test]
fn mixer_noshow_prints_nothing_and_errors_say_why() {
    let mut cpu = Cpu::new(scratch("mixer_noshow", &["c"]).join("c"));
    assert_eq!(run(&mut cpu, "MIXER sb reverse /noshow"), "");
    assert!(cpu.bus.mixer.reverse(rust_dos::mixer::Channel::Sb));
    assert!(!cpu.bus.mixer_changed, "line-out isn't a setting");
    assert_eq!(run(&mut cpu, "MIXER disney 50"), "MIXER: Channel DISNEY is not active");
    assert!(run(&mut cpu, "MIXER /?").starts_with("Displays or changes the sound mixer settings."));
}

#[test]
fn command_names_end_where_command_com_ends_them() {
    assert_eq!(split_command("DIR /W"), ("DIR", " /W"));
    assert_eq!(split_command("DIR/W"), ("DIR", "/W"));
    assert_eq!(split_command("cd.."), ("cd", ".."));
    assert_eq!(split_command("CD\\GAMES"), ("CD", "\\GAMES"));
    assert_eq!(split_command("ECHO."), ("ECHO", "."));
    assert_eq!(split_command("echo  two spaces"), ("echo", "  two spaces"));
    assert_eq!(split_command("PATH=C:\\DOS"), ("PATH", "=C:\\DOS"));
    // Programs keep their dots, backslashes and colons.
    assert_eq!(split_command("GAME.EXE -x"), ("GAME.EXE", " -x"));
    assert_eq!(split_command("CDPLAYER.EXE"), ("CDPLAYER.EXE", ""));
    assert_eq!(split_command("C:\\GAMES\\GO.BAT 1"), ("C:\\GAMES\\GO.BAT", " 1"));
    assert_eq!(split_command("D:"), ("D:", ""));
    assert_eq!(split_command("  VER"), ("VER", ""));
    // Text in quotes is part of the name, spaces included, and so is
    // what follows the closing quote. The name keeps its quotes, which
    // `unquote` takes off.
    assert_eq!(
        split_command("\"C:\\Program Files\\Game\\GAME.EXE\" -x"),
        ("\"C:\\Program Files\\Game\\GAME.EXE\"", " -x")
    );
    assert_eq!(
        split_command("\"C:\\Program Files\"\\GO.BAT 1"),
        ("\"C:\\Program Files\"\\GO.BAT", " 1")
    );
    assert_eq!(split_command("\"GO.BAT\"x y"), ("\"GO.BAT\"x", " y"));
    assert_eq!(split_command("\"C:\\No End"), ("\"C:\\No End", ""));
    assert_eq!(split_command("\"ECHO\".x"), ("\"ECHO\".x", ""));
    assert_eq!(unquote("\"C:\\Program Files\"\\GO.BAT"), "C:\\Program Files\\GO.BAT");
}

#[test]
fn the_last_program_is_kept_with_its_full_path() {
    // The almanac looks a game's program up at its next start, when the
    // folder it was started in isn't the current one.
    let base = scratch("last_program_path", &["c/GAME"]);
    // INT 20h: a program that ends at once.
    fs::write(base.join("c/GAME/PLAY.COM"), [0xCD, 0x20]).unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    rust_dos::exec::run_command_line(&mut cpu, "CD GAME");
    rust_dos::exec::run_command_line(&mut cpu, "play");
    let last = cpu.almanac.last_program.as_deref();
    assert_eq!(last, Some("C:\\GAME\\PLAY.COM"));
}

#[test]
fn a_program_named_in_quotes_runs_from_a_long_path() {
    // A player types the program's long path in quotes, as Windows 98's
    // COMMAND.COM takes it.
    let base = scratch("quoted_program", &["c/Program Files/My Game"]);
    // INT 20h: a program that ends at once.
    fs::write(base.join("c/Program Files/My Game/PLAY.COM"), [0xCD, 0x20]).unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "\"C:\\Program Files\\My Game\\PLAY.COM\" /x");
    assert_eq!(screen(&cpu), "");
    let loaded = |cpu: &Cpu| {
        cpu.almanac
            .last_program
            .as_deref()
            .is_some_and(|path| path.to_ascii_uppercase().ends_with("\\PLAY.COM"))
    };
    assert!(loaded(&cpu), "{:?}", cpu.almanac.last_program);
    // Without the quotes the name ends at the space.
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "C:\\Program Files\\My Game\\PLAY.COM");
    assert_eq!(screen(&cpu), "Bad command or file name.");
    // Windows 98's COMMAND.COM joins what follows the closing quote to
    // the name.
    cpu.almanac.last_program = None;
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "\"C:\\Program Files\\My Game\"\\PLAY.COM x");
    assert_eq!(screen(&cpu), "");
    assert!(loaded(&cpu), "{:?}", cpu.almanac.last_program);
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "\"C:\\Program Files\\My Game\\PLAY.COM\"x y");
    assert_eq!(screen(&cpu), "Bad command or file name.");
    // `""` alone does nothing there, and `"" X` names no program.
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "\"\"");
    assert_eq!(screen(&cpu), "");
    rust_dos::exec::run_command_line(&mut cpu, "\"\" PLAY");
    assert_eq!(screen(&cpu), "Bad command or file name.");
    // A built-in's name in quotes is no built-in there, but a drive's is.
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "\"ECHO\" hi");
    assert_eq!(screen(&cpu), "Bad command or file name.");
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "\"C:\"");
    assert_eq!(screen(&cpu), "");
    // A line that starts with a switch names nothing to run.
    rust_dos::exec::run_command_line(&mut cpu, "/W");
    assert_eq!(screen(&cpu), "");

    // LOADHIGH takes a name in quotes too.
    let mut cpu = Cpu::new(base.join("c"));
    clear_screen(&mut cpu);
    rust_dos::exec::run_command_line(&mut cpu, "LH \"C:\\Program Files\\My Game\\PLAY.COM\" /x");
    assert!(!screen(&cpu).contains("Bad command"), "{}", screen(&cpu));
    assert!(loaded(&cpu), "{:?}", cpu.almanac.last_program);

    // LOADHIGH's program is never a built-in, so a name that starts
    // with one keeps its extension, quotes in its arguments or not.
    fs::write(base.join("c/MEM.COM"), [0xCD, 0x20]).unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    rust_dos::exec::run_command_line(&mut cpu, "LH MEM.COM \"a b\"");
    let at = cpu.get_physical_addr(cpu.current_psp, 0x80);
    let tail: Vec<u8> = (0..cpu.bus.read_8(at) as usize)
        .map(|n| cpu.bus.read_8(at + 1 + n))
        .collect();
    assert_eq!(String::from_utf8_lossy(&tail), " \"a b\"");
}

/// The path after the environment of a program that the prompt starts has
/// 8.3 names, as on Windows 98 SE (fixtures/probe-dos-command-line).
#[test]
fn a_program_finds_its_path_in_8_3_names() {
    let base = scratch("short_program_path", &["My Folder"]);
    fs::write(base.join("My Folder/LONGTAIL.COM"), [0xCD, 0x20]).unwrap();
    let mut cpu = Cpu::new(base);
    rust_dos::exec::run_command_line(&mut cpu, "\"My Folder\\LONGTAIL\" -a");
    let psp = cpu.get_physical_addr(cpu.current_psp, 0);
    let environment = cpu.bus.read_16(psp + 0x2C);
    let at = cpu.get_physical_addr(environment, 0);
    let block: Vec<u8> = (0..1024).map(|n| cpu.bus.read_8(at + n)).collect();
    let end = block.windows(2).position(|w| w == [0, 0]).unwrap() + 4;
    let path = block[end..].split(|&b| b == 0).next().unwrap();
    assert_eq!(String::from_utf8_lossy(path), "C:\\MYFOLD~1\\LONGTAIL.COM");
}

/// A program's command tail is what follows its name, blanks before and
/// after the arguments too, as on Windows 98 SE
/// (fixtures/probe-dos-command-line).
#[test]
fn a_program_gets_its_arguments_as_they_were_typed() {
    let base = scratch("raw_command_tail", &["c"]).join("c");
    fs::write(base.join("T.COM"), [0xCD, 0x20]).unwrap();
    for (line, given) in [
        ("T", ""),
        ("T -a b", " -a b"),
        ("T   -a  b  ", "   -a  b  "),
        ("\"T\"  -a", "  -a"),
        ("T/x", "/x"),
        ("T,a", ",a"),
        ("T   ", "   "),
        ("T >X -b", "  -b"),
        ("T -a <NUL >X", " -a  "),
        ("T|T", ""),
        ("T -a | T", " -a "),
        ("CALL T  -a  ", "  -a  "),
        ("LH T /x", " /x"),
        ("LH T   -a  ", "   -a  "),
        ("IF EXIST T.COM T  -a  ", "  -a  "),
    ] {
        let mut cpu = Cpu::new(base.clone());
        rust_dos::exec::run_command_line(&mut cpu, line);
        let at = cpu.get_physical_addr(cpu.current_psp, 0x80);
        let tail: Vec<u8> = (0..cpu.bus.read_8(at) as usize)
            .map(|n| cpu.bus.read_8(at + 1 + n))
            .collect();
        assert_eq!(String::from_utf8_lossy(&tail), given, "{line}");
    }
}

#[test]
fn echo_prints_its_text_as_it_is() {
    let base = scratch("echo", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    assert_eq!(run(&mut cpu, "ECHO    1. Play"), "   1. Play");
    assert_eq!(run(&mut cpu, "ECHO."), "");
    assert_eq!(run(&mut cpu, "ECHO.hi"), "hi");
    assert_eq!(run(&mut cpu, "ECHO [x]"), "[x]");
    assert_eq!(run(&mut cpu, "ECHO .x"), ".x");
    assert_eq!(run(&mut cpu, "ECHO"), "ECHO is on");
    // Code page 437 characters (a box corner and an umlaut) print as they are.
    run(&mut cpu, "ECHO \u{C9}\u{84}");
    assert_eq!(&cpu.bus.vga.vram_text[..4], &[0xC9, 0x07, 0x84, 0x07]);
    assert_eq!(run(&mut cpu, "REM nothing"), "");
}

#[test]
fn console_output_takes_ansi_sys_sequences() {
    let base = scratch("ansi", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    // GOG's launcher menus: colours, then back to light grey.
    assert_eq!(
        run(&mut cpu, "ECHO \u{1B}[1;33m\u{1B}[42mA\u{1B}[0mB"),
        "AB"
    );
    assert_eq!(&cpu.bus.vga.vram_text[..4], &[b'A', 0x2E, b'B', 0x07]);
    // The cursor moved, and the rest of a line erased in the colour set.
    run(
        &mut cpu,
        "ECHO xyz\u{1B}[3;5Hp\u{1B}[s\u{1B}[A\u{1B}[2Dq\u{1B}[u\u{1B}[44m\u{1B}[K\u{1B}[0m",
    );
    let cell = |cpu: &Cpu, row: usize, col: usize| {
        let at = (row * 80 + col) * 2;
        (cpu.bus.vga.vram_text[at], cpu.bus.vga.vram_text[at + 1])
    };
    assert_eq!(cell(&cpu, 0, 0), (b'x', 0x07));
    assert_eq!(cell(&cpu, 2, 4), (b'p', 0x07));
    assert_eq!(cell(&cpu, 1, 3), (b'q', 0x07));
    assert_eq!(cell(&cpu, 2, 5), (b' ', 0x17));
    assert_eq!(cell(&cpu, 2, 79), (b' ', 0x17));
    // The screen cleared in the colour set, the cursor home.
    run(&mut cpu, "ECHO \u{1B}[37;41m\u{1B}[2J\u{1B}[0m");
    assert_eq!(cell(&cpu, 24, 79), (b' ', 0x47));
    assert_eq!(cpu.bus.console_cursor(), (0, 1));
    // As ANSI.SYS is there, INT 2Fh AX=1A00h says so.
    cpu.set_ax(0x1A00);
    rust_dos::interrupts::int2f::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x1AFF);
    // With `ansi_sys` off, as on a DOS without ANSI.SYS: the sequence is
    // text, and the installation check says it isn't there.
    cpu.bus.ansi_sys = false;
    run(&mut cpu, "CLS");
    run(&mut cpu, "ECHO \u{1B}[1mA");
    let start = [0x1B, 0x07, b'[', 0x07, b'1', 0x07, b'm', 0x07, b'A', 0x07];
    assert_eq!(&cpu.bus.vga.vram_text[..10], &start);
    cpu.set_ax(0x1A00);
    rust_dos::interrupts::int2f::handle(&mut cpu);
    assert_eq!(cpu.ax(), 0x1A00);
}

#[test]
fn verify_and_break_set_and_show_dos_s_flags() {
    // As MS-DOS 6.22's COMMAND.COM answers.
    let base = scratch("verify_break", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    rust_dos::dos_data::write(&mut cpu.bus);
    for name in ["VERIFY", "BREAK"] {
        assert_eq!(run(&mut cpu, name), format!("{} is off", name));
        assert_eq!(run(&mut cpu, &format!("{} on", name.to_lowercase())), "");
        assert_eq!(run(&mut cpu, name), format!("{} is on", name));
        assert_eq!(run(&mut cpu, &format!("{}=OFF  ", name)), "");
        assert_eq!(run(&mut cpu, name), format!("{} is off", name));
        for bad in ["x", "on;", "on off", "o"] {
            assert_eq!(
                run(&mut cpu, &format!("{} {}", name, bad)),
                "Must specify ON or OFF"
            );
        }
    }
    // The flags are DOS's, as INT 21h AH=54h and AX=3300h tell them.
    run(&mut cpu, "VERIFY ON");
    run(&mut cpu, "BREAK ON");
    cpu.set_ax(0x5400);
    rust_dos::interrupts::int21::handle(&mut cpu);
    assert_eq!(cpu.get_al(), 1);
    cpu.set_ax(0x3300);
    rust_dos::interrupts::int21::handle(&mut cpu);
    assert_eq!(cpu.dx() & 0xFF, 1);
    // AX=3302h sets the flag from DL and gives the old one back.
    cpu.set_ax(0x3302);
    cpu.set_dx(0);
    rust_dos::interrupts::int21::handle(&mut cpu);
    assert_eq!(cpu.dx() & 0xFF, 1);
    assert_eq!(run(&mut cpu, "BREAK"), "BREAK is off");
}

#[test]
fn cd_dot_dot_and_type_stop_at_the_end_of_file_mark() {
    let base = scratch("cddotdot", &["c/sub"]);
    fs::write(base.join("c/sub/a.txt"), b"one\ntwo\x1Ajunk").unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    run(&mut cpu, "CD SUB");
    assert_eq!(run(&mut cpu, "CD"), "C:\\SUB");
    assert_eq!(run(&mut cpu, "TYPE A.TXT"), "one\ntwo");
    run(&mut cpu, "CD..");
    assert_eq!(run(&mut cpu, "CD"), "C:\\");
    run(&mut cpu, "CD\\SUB");
    assert_eq!(run(&mut cpu, "CD"), "C:\\SUB");
}

#[test]
fn copy_copies_files_to_names_and_directories() {
    let base = scratch("copy", &["c/sub", "c/dest"]);
    fs::write(base.join("c/A.TXT"), b"alpha").unwrap();
    fs::write(base.join("c/B.TXT"), b"beta\x1Ajunk").unwrap();
    fs::write(base.join("c/LONG.TXT"), b"a much longer file than alpha").unwrap();
    // A freshly created destination would otherwise have almost the
    // same timestamp even if COPY skipped setting it.
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(base.join("c/A.TXT"))
        .unwrap()
        .set_modified(when)
        .unwrap();
    let mut cpu = Cpu::new(base.join("c"));

    assert_eq!(run(&mut cpu, "COPY A.TXT NEW.TXT"), "        1 file(s) copied");
    assert_eq!(fs::read(base.join("c/NEW.TXT")).unwrap(), b"alpha");
    // Over a longer file only the source's bytes are left.
    run(&mut cpu, "COPY A.TXT LONG.TXT");
    assert_eq!(fs::read(base.join("c/LONG.TXT")).unwrap(), b"alpha");
    // Into a directory, with wildcards, keeping the date and time.
    assert_eq!(run(&mut cpu, "COPY *.TXT DEST"), "A.TXT\nB.TXT\nLONG.TXT\nNEW.TXT\n        4 file(s) copied");
    assert_eq!(fs::read(base.join("c/dest/B.TXT")).unwrap(), b"beta\x1Ajunk", "binary by default");
    let copied = fs::metadata(base.join("c/dest/A.TXT")).unwrap().modified().unwrap();
    assert_eq!(copied, when);
    // A destination with wildcards takes the names.
    run(&mut cpu, "COPY DEST\\*.TXT SUB\\*.BAK");
    assert_eq!(fs::read(base.join("c/sub/A.BAK")).unwrap(), b"alpha");
    // Joining, as text up to the end of file mark.
    assert_eq!(run(&mut cpu, "COPY A.TXT+B.TXT AB.TXT"), "A.TXT\nB.TXT\n        1 file(s) copied");
    assert_eq!(fs::read(base.join("c/AB.TXT")).unwrap(), b"alphabeta\x1A");
    assert_eq!(run(&mut cpu, "COPY A.TXT A.TXT"), "File cannot be copied onto itself\n        0 file(s) copied");
    assert_eq!(fs::read(base.join("c/A.TXT")).unwrap(), b"alpha");
    assert_eq!(run(&mut cpu, "COPY NONE.TXT X.TXT"), "File not found - NONE.TXT\n        0 file(s) copied");
    assert!(!base.join("c/X.TXT").try_exists().unwrap());
    assert_eq!(run(&mut cpu, "COPY A.TXT CON"), "alpha        1 file(s) copied");
    // Joined files get no end of file mark on the screen, an arrow there.
    assert_eq!(
        run(&mut cpu, "COPY A.TXT+B.TXT CON"),
        "A.TXT\nB.TXT\nalphabeta        1 file(s) copied"
    );
    // Files to join that aren't there are passed over without a word.
    assert_eq!(
        run(&mut cpu, "COPY NONE.TXT+NIL.TXT X.TXT"),
        "        0 file(s) copied"
    );
}

#[test]
fn del_ren_md_rd_and_vol() {
    let base = scratch("files", &["c"]);
    for name in ["ONE.TXT", "TWO.TXT", "KEEP.DAT"] {
        fs::write(base.join("c").join(name), name).unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    run(&mut cpu, "REN *.TXT *.BAK");
    for stem in ["ONE", "TWO"] {
        let old = format!("{stem}.TXT");
        assert!(!base.join("c").join(&old).try_exists().unwrap(), "{old}");
        let new = base.join("c").join(format!("{stem}.BAK"));
        assert_eq!(fs::read(new).unwrap(), old.as_bytes(), "{stem}");
    }
    assert_eq!(run(&mut cpu, "REN NONE.X Y.X"), "File not found - NONE.X");
    run(&mut cpu, "DEL *.BAK");
    for name in ["ONE.BAK", "TWO.BAK"] {
        assert!(!base.join("c").join(name).try_exists().unwrap(), "{name}");
    }
    assert_eq!(fs::read(base.join("c/KEEP.DAT")).unwrap(), b"KEEP.DAT");
    assert_eq!(run(&mut cpu, "ERASE *.BAK"), "File not found");

    run(&mut cpu, "MD GAMES");
    assert!(base.join("c/GAMES").is_dir());
    run(&mut cpu, "COPY KEEP.DAT GAMES");
    assert_eq!(run(&mut cpu, "RD GAMES"), "Invalid path, not directory,\nor directory not empty");
    assert_eq!(fs::read(base.join("c/GAMES/KEEP.DAT")).unwrap(), b"KEEP.DAT");
    run(&mut cpu, "DEL GAMES");
    assert_eq!(run(&mut cpu, "RMDIR GAMES"), "");
    assert!(!base.join("c/GAMES").exists());

    assert_eq!(run(&mut cpu, "VOL"), " Volume in drive C is RUSTDOS\n Volume Serial Number is 1234-0002");
    assert_eq!(run(&mut cpu, "VOL Q:"), "Invalid drive specification");
}

#[test]
fn keyb_changes_the_keyboard_layout() {
    let base = scratch("keyb", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    assert_eq!(run(&mut cpu, "KEYB"), "Current keyboard code: US (United States)");
    run(&mut cpu, "KEYB GR,437");
    assert_eq!(cpu.bus.kbd.layout.code, "gr");
    assert_eq!(run(&mut cpu, "KEYB de"), "");
    assert_eq!(run(&mut cpu, "KEYB XX"), "Invalid keyboard code specified");
    assert_eq!((cpu.errorlevel, cpu.bus.kbd.layout.code), (1, "gr"));
}

#[test]
fn history_lists_and_forgets_lines() {
    let base = scratch("history", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    for line in ["dir", "ver", "echo hi"] {
        cpu.shell_history.push(line);
    }
    assert_eq!(run(&mut cpu, "history"), "1  dir\n2  ver\n3  echo hi");
    assert_eq!(run(&mut cpu, "history 2"), "2  ver\n3  echo hi");
    assert_eq!(run(&mut cpu, "history delete 2"), "");
    assert_eq!(run(&mut cpu, "history"), "1  dir\n2  echo hi");
    assert_eq!(run(&mut cpu, "history delete 9"), "Invalid history line number");
    assert_eq!(run(&mut cpu, "history clear"), "");
    assert!(cpu.shell_history.entries().is_empty());
}

#[test]
fn cd_md_and_rd_take_quoted_paths() {
    let base = scratch("quoted", &["c/Program Files/Sub"]);
    let mut cpu = Cpu::new(base.join("c"));
    let cwd = |cpu: &Cpu| cpu.bus.disk.get_current_directory_of(2).unwrap();

    assert_eq!(run(&mut cpu, r#"CD "\Program Files""#), "");
    let program_files = cwd(&cpu);
    assert_ne!(program_files, "");
    assert_eq!(run(&mut cpu, r#"CD "\Program Files"\Sub"#), "", "quotes around a part");
    assert!(cwd(&cpu).ends_with("SUB"), "{}", cwd(&cpu));
    assert_eq!(run(&mut cpu, r#"CD "C:\""#), "");
    assert_eq!(cwd(&cpu), "");

    // A name longer than 8.3 keeps its case on the host, as Windows 9x's
    // VFAT keeps it in the long-name entry.
    assert_eq!(run(&mut cpu, r#"MD "New Folder""#), "");
    assert!(base.join("c/New Folder").is_dir());
    assert_eq!(run(&mut cpu, r#"RD "C:\New Folder""#), "");
    assert!(!base.join("c/New Folder").exists());
    assert_eq!(run(&mut cpu, r#"MD """#), "Required parameter missing");
}

/// DEL takes a path in double quotes, as COMMAND.COM in Windows 95 and
/// 98 does. Age of Empires Gold's setup ends with a batch file that
/// deletes its own copy that way, and loops until the file is gone
/// (#2566).
#[test]
fn del_takes_a_quoted_path() {
    let base = scratch("del_quoted", &["c/WINDOWS/TEMP", "c/Program Files"]);
    fs::write(base.join("c/WINDOWS/TEMP/EBU70BB.EXE"), "x").unwrap();
    fs::write(base.join("c/Program Files/Old File.txt"), "x").unwrap();
    fs::write(base.join("c/Program Files/Two Words.txt"), "x").unwrap();
    fs::write(base.join("c/Program Files/Slash one.txt"), "x").unwrap();
    fs::write(base.join("c/KEEP.TXT"), "x").unwrap();
    let mut cpu = Cpu::new(base.join("c"));

    assert_eq!(run(&mut cpu, r#"DEL "C:\WINDOWS\TEMP\EBU70BB.EXE""#), "");
    assert!(!base.join("c/WINDOWS/TEMP/EBU70BB.EXE").exists());
    assert_eq!(run(&mut cpu, r#"DEL "\Program Files\Old File.txt""#), "");
    assert!(!base.join("c/Program Files/Old File.txt").exists());
    assert_eq!(run(&mut cpu, r#"ERASE "C:\WINDOWS\TEMP\EBU70BB.EXE""#), "File not found");
    // /P is taken before the quoted name and after it.
    assert_eq!(run(&mut cpu, r#"DEL /P "\Program Files\Two Words.txt" /P"#), "");
    assert!(!base.join("c/Program Files/Two Words.txt").exists());
    // A '/' in quotes stands for a '\', and REN moves the file by it.
    assert_eq!(run(&mut cpu, r#"DEL "C:/Program Files/Slash one.txt""#), "");
    assert!(!base.join("c/Program Files/Slash one.txt").exists());
    assert_eq!(
        run(&mut cpu, r#"REN "KEEP.TXT" "WINDOWS/KEEP.TXT""#),
        ""
    );
    assert!(base.join("c/WINDOWS/KEEP.TXT").exists());
    assert_eq!(run(&mut cpu, r#"REN "WINDOWS/KEEP.TXT" "NONE/KEEP.TXT""#), "Path not found");
}

/// DEL never asks, so /Q ("don't ask"), which a player's `[autoexec]` can
/// have from `cmd.exe`, has a meaning here. Windows 98 SE refuses it.
#[test]
fn del_takes_q_and_deletes() {
    let base = scratch("del_q", &["c/OLD"]);
    for name in ["OLD/A.TMP", "OLD/B.TMP", "C.TMP", "D.TMP", "KEEP.TXT"] {
        fs::write(base.join("c").join(name), "x").unwrap();
    }
    let mut cpu = Cpu::new(base.join("c"));
    assert_eq!(run(&mut cpu, r"DEL OLD\*.* /Q"), "");
    assert_eq!(run(&mut cpu, "DEL /q *.TMP"), "");
    let left = |name: &str| base.join("c").join(name).exists();
    assert!(!left("OLD/A.TMP") && !left("OLD/B.TMP") && !left("C.TMP") && !left("D.TMP"));
    assert!(left("KEEP.TXT"));
    assert_eq!(run(&mut cpu, "DEL KEEP.TXT /S"), "Invalid switch - /S");
    assert!(left("KEEP.TXT"));
}

/// Lines with a '/' in a name that isn't in quotes, which rust-dos has
/// always taken for a folder's. Windows 98 SE starts a switch there. Each
/// line has the files it may change, and all others stay.
#[test]
fn a_slash_in_a_name_separates_folders() {
    #[rustfmt::skip]
    const LINES: &[(&str, &[&str], &[&str])] = &[
        // The line, what goes, and what comes.
        ("MD C:/GAME/NEW", &[], &["GAME/NEW/"]),
        ("MD /NEW", &[], &["NEW/"]),
        ("RD GAME/EMPTY", &["GAME/EMPTY/"], &[]),
        ("RD /GONE", &["GONE/"], &[]),
        ("RD GONE /Q", &["GONE/"], &[]),
        ("RD /Q GONE", &["GONE/"], &[]),
        ("MD /A", &[], &[]),
        ("RD GONE /S", &[], &[]),
        ("RD /S/Q GONE", &[], &[]),
        ("DEL C:/GAME/A.TXT", &["GAME/A.TXT"], &[]),
        ("DEL GAME/A.TXT", &["GAME/A.TXT"], &[]),
        ("DEL GAME/P", &["GAME/P"], &[]),
        ("DEL GAME/*.TXT", &["GAME/A.TXT", "GAME/B.TXT"], &[]),
        // As a switch, this would empty the folder.
        ("DEL GAME/Q", &[], &[]),
        ("DEL \"GAME\"/Q", &[], &[]),
        ("DEL GAME/", &["GAME/A.TXT", "GAME/B.TXT", "GAME/C.DAT", "GAME/P"], &[]),
        ("DEL A.TXT/P", &[], &[]),
        ("DEL /GAME", &[], &[]),
        ("DEL GAME /S", &[], &[]),
        ("DEL A.TXT B.TXT", &[], &[]),
        ("DEL /F/Q A.TXT", &["A.TXT"], &[]),
        ("DEL A.TXT /F", &["A.TXT"], &[]),
        ("REN GAME/A.TXT Z.TXT", &["GAME/A.TXT"], &["GAME/Z.TXT"]),
        ("REN A.TXT GAME/Z.TXT", &[], &[]),
        ("REN A.TXT /Z.TXT", &[], &[]),
        ("COPY A.TXT GAME/Z.TXT", &[], &["GAME/Z.TXT"]),
        ("COPY A.TXT GAME/Z", &[], &["GAME/Z"]),
        ("COPY C:/GAME/A.TXT /B X.TXT/B", &[], &["GAME/X.TXT"]),
        ("COPY A.TXT/B GAME/Z.TXT /Q", &[], &["GAME/Z.TXT"]),
        ("COPY A.TXT /GAME/Z.TXT", &[], &[]),
        ("COPY A.TXT GAME /QUIET", &[], &[]),
        ("TYPE GAME/A.TXT", &[], &[]),
    ];
    const FILES: [&str; 6] = ["A.TXT", "B.TXT", "GAME/A.TXT", "GAME/B.TXT", "GAME/C.DAT", "GAME/P"];
    let list = |cpu: &mut Cpu, folder: &str| {
        let entries = cpu.bus.disk.list_directory(&format!("{folder}*.*"), 0x10).unwrap();
        let entries = entries.into_iter().filter(|e| !e.filename.starts_with('.'));
        let name = |dir: bool, name: String| format!("{name}{}", if dir { "/" } else { "" });
        entries.map(|e| name(e.is_dir, e.filename)).collect::<Vec<_>>()
    };
    for on_image in [false, true] {
        for (n, &(line, gone, new)) in LINES.iter().enumerate() {
            let base = scratch(&format!("slash_{on_image}_{n}"), &["c"]);
            let mut cpu = Cpu::new(base.join("c"));
            if on_image {
                let image = DiskImage::blank_hard_disk("slash.img", 16 << 20, None).unwrap();
                cpu.bus.mount_disk_image(3, image, MountOptions::default()).unwrap();
                rust_dos::exec::run_command_line(&mut cpu, "D:");
            }
            for folder in ["GAME", r"GAME\EMPTY", "GONE"] {
                cpu.bus.disk.create_directory(folder).unwrap();
            }
            for file in FILES {
                let path = file.replace('/', "\\");
                cpu.bus.disk.write_whole_file(&path, file.as_bytes(), None).unwrap();
            }
            // A path from the root, from another folder.
            if line.contains("C:/") || matches!(line, "MD /NEW" | "RD /GONE" | "DEL /GAME") {
                cpu.bus.disk.set_current_directory("GAME");
            }
            let printed = run(&mut cpu, &line.replace("C:", if on_image { "D:" } else { "C:" }));
            let mut files = list(&mut cpu, r"\");
            files.extend(list(&mut cpu, r"\GAME\").iter().map(|f| format!("GAME/{f}")));
            files.sort();
            let mut wanted = [&FILES[..], &["GAME/", "GONE/", "GAME/EMPTY/"], new].concat();
            wanted.retain(|file| !gone.contains(file));
            wanted.sort();
            assert_eq!(files, wanted, "{line} (image: {on_image}): {printed}");
            for file in FILES.iter().filter(|file| !gone.contains(file)) {
                let data = cpu.bus.disk.file_data(&format!("\\{}", file.replace('/', "\\")));
                assert_eq!(data.unwrap().read().unwrap(), file.as_bytes(), "{line}: {file}");
            }
            // What a copy or a new name holds.
            let from = if line.contains("GAME/A.TXT") { "GAME/A.TXT" } else { "A.TXT" };
            for file in new.iter().filter(|file| !file.ends_with('/')) {
                let data = cpu.bus.disk.file_data(&format!("\\{}", file.replace('/', "\\")));
                assert_eq!(data.unwrap().read().unwrap(), from.as_bytes(), "{line}: {file}");
            }
            if line.starts_with("TYPE") {
                assert_eq!(printed, "GAME/A.TXT");
            } else if gone.is_empty() && new.is_empty() {
                assert!(!printed.is_empty(), "{line}");
            }
        }
    }
}

/// CLS puts the cursor at the top left, and what is printed next starts
/// there, as MS-DOS's COMMAND.COM has it in a batch file: GOG's launchers
/// clear the screen in `[autoexec]` and then draw their menus.
#[test]
fn output_after_cls_starts_on_the_top_row() {
    let base = scratch("cls_cursor", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    clear_screen(&mut cpu);
    rust_dos::video::print_string(&mut cpu, "one\r\ntwo\r\nthree\r\n");
    let (command, args) = split_command("CLS");
    assert!(CommandDispatcher::new().dispatch(&mut cpu, command, args));
    rust_dos::video::print_string(&mut cpu, "first\r\nsecond");
    let text = screen(&cpu);
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    assert_eq!(lines, ["first", "second"]);
    assert_eq!(cpu.bus.console_cursor(), (6, 1));
}

fn set_mode(cpu: &mut Cpu, mode: u16) {
    cpu.set_ax(mode);
    rust_dos::interrupts::int10::handle(cpu);
}

fn cls(cpu: &mut Cpu) {
    let (command, args) = split_command("CLS");
    assert!(CommandDispatcher::new().dispatch(cpu, command, args));
}

/// The runs of equal bytes (or of equal cells, two bytes) in `len` bytes
/// of memory from `at`, as `cls-probe.c` gives them: (first byte, last
/// byte, value).
fn runs(cpu: &Cpu, at: u32, len: u32, cells: bool) -> Vec<(u32, u32, u16)> {
    let step = if cells { 2 } else { 1 };
    let value = |i: u32| {
        let low = cpu.bus.read_8((at + i) as usize) as u16;
        if cells {
            low | (cpu.bus.read_8((at + i + 1) as usize) as u16) << 8
        } else {
            low
        }
    };
    let mut out: Vec<(u32, u32, u16)> = Vec::new();
    for i in (0..len).step_by(step) {
        match out.last_mut() {
            Some(run) if run.2 == value(i) => run.1 = i + step as u32 - 1,
            _ => out.push((i, i + step as u32 - 1, value(i))),
        }
    }
    out
}

/// CLS in a graphics mode and in a 40-column one, as MS-DOS 6.22's
/// COMMAND.COM clears them (the probe `data/cls-probe.c`, and what it
/// gave on 86Box in `data/cls-probe.txt`). Without ANSI.SYS, it sets a
/// graphics mode again, which clears all of its memory, and in a text mode
/// it blanks the screen the BIOS describes in 07h. With ANSI.SYS, its
/// ESC[2J blanks a graphics mode's screen in colour 0 (MS-DOS 4.0's
/// ANSI.SYS source). Each time the cursor goes home.
#[test]
fn cls_clears_the_screen_of_graphics_and_40_column_modes() {
    let base = scratch("cls_modes", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    let fill = |cpu: &mut Cpu, at: usize, len: usize, cells: bool| {
        for i in 0..len {
            let byte = if !cells {
                0x5A
            } else if i % 2 == 0 {
                b'X'
            } else {
                0x1E
            };
            cpu.bus.write_8(at + i, byte);
        }
        cpu.bus.write_8(0x0450, 10);
        cpu.bus.write_8(0x0451, 5);
    };
    let home = |cpu: &Cpu| (cpu.bus.read_8(0x0450), cpu.bus.read_8(0x0451));
    for ansi in [false, true] {
        cpu.bus.ansi_sys = ansi;
        set_mode(&mut cpu, 0x06);
        fill(&mut cpu, 0xB8000, 0x4000, false);
        cls(&mut cpu);
        let mode6 = if ansi {
            // 100 lines of 80 bytes in each half, the 192 bytes after
            // each left as they were.
            vec![
                (0x0000, 0x1F3F, 0x00),
                (0x1F40, 0x1FFF, 0x5A),
                (0x2000, 0x3F3F, 0x00),
                (0x3F40, 0x3FFF, 0x5A),
            ]
        } else {
            vec![(0x0000, 0x3FFF, 0x00)]
        };
        assert_eq!(
            runs(&cpu, 0xB8000, 0x4000, false),
            mode6,
            "mode 6, ansi_sys {ansi}"
        );
        assert_eq!(home(&cpu), (0, 0));

        set_mode(&mut cpu, 0x13);
        fill(&mut cpu, 0xA0000, 0x10000, false);
        cls(&mut cpu);
        let mode13 = if ansi {
            vec![(0x0000, 0xF9FF, 0x00), (0xFA00, 0xFFFF, 0x5A)]
        } else {
            vec![(0x0000, 0xFFFF, 0x00)]
        };
        assert_eq!(
            runs(&cpu, 0xA0000, 0x10000, false),
            mode13,
            "mode 13h, ansi_sys {ansi}"
        );
        assert_eq!(home(&cpu), (0, 0));

        set_mode(&mut cpu, 0x01);
        fill(&mut cpu, 0xB8000, 0x4000, true);
        cls(&mut cpu);
        let mode1 = vec![(0x0000, 0x07CF, 0x0720), (0x07D0, 0x3FFF, 0x1E58)];
        assert_eq!(
            runs(&cpu, 0xB8000, 0x4000, true),
            mode1,
            "mode 1, ansi_sys {ansi}"
        );
        assert_eq!(home(&cpu), (0, 0));
    }
}

/// CLS without ANSI.SYS in a VESA mode sets that mode again, as the S3
/// BIOS's AH=00h does with the number its BIOS data area holds (69h for
/// mode 101h), and the screen stays in that mode.
#[test]
fn cls_sets_a_vesa_mode_again() {
    let base = scratch("cls_vesa", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    cpu.bus.ansi_sys = false;
    cpu.set_bx(0x0101);
    set_mode(&mut cpu, 0x4F02);
    assert_eq!(cpu.ax(), 0x004F);
    for i in 0..0x1000 {
        cpu.bus.write_8(0xA0000 + i, 0x5A);
    }
    cls(&mut cpu);
    assert_eq!(cpu.bus.video_mode, rust_dos::video::VideoMode::Vesa);
    assert_eq!(cpu.bus.vbe.mode.map(|mode| mode.number), Some(0x0101));
    let cleared: Vec<(u32, u32, u16)> = vec![(0x0000, 0x0FFF, 0x00)];
    assert_eq!(runs(&cpu, 0xA0000, 0x1000, false), cleared);
}

/// CLS redirected to a file writes ANSI.SYS's ESC[2J there, as MS-DOS's
/// COMMAND.COM does when its output isn't the console, and leaves the
/// screen as it is. Redirected to CON, without ANSI.SYS too, it clears
/// the screen, as CON is the console.
#[test]
fn cls_redirected_writes_the_escape_sequence() {
    let base = scratch("cls_redirected", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    clear_screen(&mut cpu);
    rust_dos::video::print_string(&mut cpu, "kept");
    rust_dos::exec::run_command_line(&mut cpu, "CLS > OUT.TXT");
    assert_eq!(fs::read(base.join("c/OUT.TXT")).unwrap(), b"\x1B[2J");
    assert_eq!(screen(&cpu), "kept");
    cpu.bus.ansi_sys = false;
    rust_dos::exec::run_command_line(&mut cpu, "CLS > CON");
    assert_eq!(&cpu.bus.vga.vram_text[..4], &[b' ', 0x07, b' ', 0x07]);
    assert_eq!(cpu.bus.console_cursor(), (0, 0));
}

/// DOS's output goes on at the BIOS's cursor, wherever a program put it:
/// through INT 10h or by writing the BIOS data (BDA 0450h) itself.
#[test]
fn output_goes_on_at_the_cursor_a_program_set() {
    let base = scratch("bios_cursor", &["c"]);
    let mut cpu = Cpu::new(base.join("c"));
    clear_screen(&mut cpu);
    rust_dos::video::print_string(&mut cpu, "a");
    cpu.bus.write_8(0x0450, 10);
    cpu.bus.write_8(0x0451, 2);
    rust_dos::video::print_string(&mut cpu, "b");
    assert_eq!(screen(&cpu), "a\n\n          b");
}

/// The screen's rows as one line: a host path before a phrase can be of any
/// length, and the phrase then goes on in the next row.
pub(crate) fn unbroken(cpu: &Cpu) -> String {
    let cells = cpu.bus.vga.vram_text.iter().step_by(2).take(80 * 25);
    cells
        .map(|&b| if b == 0 { ' ' } else { b as char })
        .collect()
}

/// Press the keys of `line` and Enter, as a player does, and run the
/// machine until the line is done.
fn typed(cpu: &mut Cpu, line: &str) {
    let run = |cpu: &mut Cpu| {
        for _ in 0..20 {
            let end = cpu.bus.clock.icount + 1000;
            cpu.bus.start_batch(end);
            rust_dos::exec::run_batch(cpu, &mut rust_dos::exec::NoHook, false);
        }
    };
    for key in line.bytes().chain([13]) {
        cpu.bus.keyboard_buffer.push_back(key.into());
        run(cpu);
    }
    for _ in 0..50 {
        run(cpu);
    }
    assert!(cpu.bus.keyboard_buffer.is_empty(), "{}", screen(cpu));
}

/// Once a program has run, what is typed can be its: MOUNT, IMGMOUNT, BOOT
/// and MAKEIMG take only what is in the folders the machine was given, and
/// say where the player mounts others. Before that, and in the player's
/// own startup commands, everything is mounted.
#[test]
fn a_programs_mounts_stay_in_the_given_folders() {
    let base = scratch("guest_mounts", &["c/GAME", "outside", "other"]);
    fs::write(base.join("c/HI.COM"), [0xB8, 0x00, 0x4C, 0xCD, 0x21]).unwrap();
    fs::write(base.join("outside/A.TXT"), "outside").unwrap();
    fs::write(base.join("c/GAME/A.TXT"), "game").unwrap();
    let path = |name: &str| format!("\"{}\"", base.join(name).display());
    let bat = format!("@MOUNT F {}\r\n@MOUNT G {}\r\n", path("outside"), path("c/GAME"));
    fs::write(base.join("c/GO.BAT"), bat).unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    let there = |cpu: &Cpu, drive: u8| cpu.bus.disk.is_mounted(drive);

    // A batch file is anyone's, before a program ran too.
    typed(&mut cpu, "GO");
    assert_eq!((there(&cpu, 5), there(&cpu, 6)), (false, true));
    typed(&mut cpu, &format!("MOUNT D {}", path("outside")));
    assert!(there(&cpu, 3) && !cpu.guest_ran, "{}", screen(&cpu));

    typed(&mut cpu, "HI");
    assert!(cpu.guest_ran);
    typed(&mut cpu, &format!("MOUNT E {}", path("other")));
    typed(&mut cpu, &format!("MAKEIMG {} -t fd_360kb", path("other/x.img")));
    let text = unbroken(&cpu);
    assert!(text.contains("the settings window"), "{text}");
    typed(&mut cpu, "Y");
    typed(&mut cpu, &format!("MOUNT D {} -t overlay", path("other")));
    assert!(!there(&cpu, 4) && fs::read_dir(base.join("other")).unwrap().next().is_none());
    assert!(cpu.bus.disk.drive_info(3).unwrap().overlay.is_none());
    // What the player gave before stays theirs to mount again.
    typed(&mut cpu, "MOUNT -u D");
    typed(&mut cpu, &format!("MOUNT E {}", path("outside")));
    typed(&mut cpu, "MOUNT H C:\\GAME");
    assert_eq!((there(&cpu, 3), there(&cpu, 4), there(&cpu, 7)), (false, true, true));
    // The settings window's way, and the player's own startup commands.
    cpu.queue_host_lines([format!("MOUNT D {}", path("other"))]);
    typed(&mut cpu, "REM");
    typed(&mut cpu, "REM");
    assert!(there(&cpu, 3));
}

/// A folder that AUTOEXEC.BAT can't mount is told of over the picture, with
/// the line that mounts it in the configuration; one inside C: is mounted.
#[test]
fn autoexec_bats_refused_mount_says_where_the_line_goes() {
    let base = scratch("autoexec_mount", &["c/GAME", "outside"]);
    let outside = base.join("outside");
    let lines = format!("@MOUNT E {}\r\n@MOUNT F C:\\GAME\r\n", outside.display());
    fs::write(base.join("c/AUTOEXEC.BAT"), lines).unwrap();
    let mut cpu = Cpu::new(base.join("c"));
    cpu.load_shell();
    assert!(cpu.queue_batch_file("C:\\AUTOEXEC.BAT"));
    for _ in 0..400 {
        let end = cpu.bus.clock.icount + 1000;
        cpu.bus.start_batch(end);
        rust_dos::exec::run_batch(&mut cpu, &mut rust_dos::exec::NoHook, false);
    }
    assert!(!cpu.bus.disk.is_mounted(4) && cpu.bus.disk.is_mounted(5));
    let [(title, detail)] = &cpu.bus.notices[..] else { panic!("{:?}", cpu.bus.notices) };
    assert_eq!(title, "AUTOEXEC.BAT can't mount drive E:");
    assert!(detail.contains(&format!("E={}", outside.display())), "{detail}");
    assert!(detail.contains("[drives]"), "{detail}");
}

/// With the whole drive as C:, everything on it stays mountable for a
/// batch file.
#[test]
fn a_whole_drive_as_c_keeps_all_of_it_mountable() {
    let base = scratch("whole_drive", &["GAME"]);
    let root = std::path::absolute(&base).unwrap().ancestors().last().unwrap().to_path_buf();
    let guard = rust_dos::host_guard::HostGuard::default();
    guard.mounted(2, &root, &MountOptions::default(), &[]);
    assert!(guard.check_mount(4, &base.join("GAME"), MountOptions::default()).is_ok());
    assert!(guard.check_mount(4, &root, MountOptions::default()).is_ok());
    #[cfg(windows)]
    for form in ["C:\\", "C:\\.", "c:/", "\\\\?\\C:\\"] {
        let guard = rust_dos::host_guard::HostGuard::default();
        guard.mounted(2, std::path::Path::new(form), &MountOptions::default(), &[]);
        let windows = std::path::Path::new("C:\\Windows");
        assert!(guard.check_mount(4, windows, MountOptions::default()).is_ok(), "{form}");
    }
}

/// The folder that is C: until the configuration's drives are mounted
/// isn't the machine's afterwards, and once a game starts, what is typed
/// can be its profile's keys.
#[test]
fn only_what_is_mounted_is_the_machines_once_dos_starts() {
    let base = scratch("guest_start", &["start", "c", "other"]);
    let mut cpu = Cpu::new(base.join("start"));
    let options = MountOptions::default();
    cpu.bus.mount_drive(2, &base.join("c"), options, true).unwrap();
    let guard = cpu.bus.disk.guard.clone();
    assert!(guard.access(&base.join("start")).is_some());
    cpu.start_dos();
    assert_eq!(guard.access(&base.join("start")), None);
    assert!(guard.access(&base.join("c")).is_some());

    assert!(rust_dos::games::start(&mut cpu, &[], None).is_empty());
    typed(&mut cpu, &format!("MOUNT E \"{}\"", base.join("other").display()));
    let text = unbroken(&cpu);
    assert!(text.contains("the settings window"), "{text}");
    assert!(!cpu.bus.disk.is_mounted(4));
}
