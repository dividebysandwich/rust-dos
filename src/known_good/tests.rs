use super::*;

const CONF: &str = "\
# Validated with the CD version.
[emulator]
cpu=pentium
cycles=20000
fullscreen=true
memsize=16

[sound]
sbtype=sbpro2

[drives]
c=C:\\Games\\Quake

[gamepad]
a=space

[autoexec]
c:
quake.exe
";

fn list(text: &str) -> Vec<(String, String)> {
    canonical(text, Path::new(""))
}

fn get<'a>(list: &'a [(String, String)], key: &str) -> Option<&'a str> {
    list.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

#[test]
fn the_canonical_settings_leave_out_preferences_paths_and_defaults() {
    let list = list(CONF);
    assert_eq!(get(&list, "emulator.cpu"), Some("pentium"));
    assert_eq!(get(&list, "emulator.cycles"), Some("20000"));
    assert_eq!(get(&list, "emulator.memsize"), Some("16"));
    assert_eq!(get(&list, "sound.sbtype"), Some("sbpro2"));
    assert_eq!(get(&list, "autoexec.001"), Some("c:"));
    assert_eq!(get(&list, "autoexec.002"), Some("quake.exe"));
    // The drive by its letter and type, not where the host keeps it.
    let drive = get(&list, "drives.C").expect("the drive");
    assert!(!drive.contains("Games"), "{drive}");
    // A front-end preference and [gamepad] don't count.
    assert_eq!(get(&list, "emulator.fullscreen"), None);
    assert!(list.iter().all(|(k, _)| !k.starts_with("gamepad")));
    // Nor does a setting left at its default.
    assert_eq!(get(&list, "emulator.core"), None);
    let mut sorted = list.clone();
    sorted.sort();
    assert_eq!(list, sorted);
}

/// A file that rust-dos 1.11.0 wrote whole has `cd_pregap=zeros`, the
/// default then, which was left out of the known-good settings recorded
/// for it. With another default since, it is no change to warn of.
#[test]
fn a_default_that_an_older_version_wrote_out_is_no_change() {
    let whole = include_str!("../config/whole-1.11.0.conf");
    assert!(whole.lines().any(|line| line == "cd_pregap=zeros"));
    assert_eq!(get(&list(whole), "emulator.cd_pregap"), None);
    // One that somebody chose counts.
    let chosen = list("[emulator]\ncd_pregap=zeros\n");
    assert_eq!(get(&chosen, "emulator.cd_pregap"), Some("zeros"));
}

#[test]
fn comments_order_defaults_and_other_paths_keep_the_hash() {
    let other = "\
[sound]
sbtype=sbpro2
[emulator]
memsize=16
; written out at its default
core=auto
cycles=20000
cpu=pentium
fullscreen=false
mouse_sensitivity=150
[network]
lan=discover
[drives]
c=D:\\Elsewhere\\Quake
[autoexec]
c:
# a comment and a blank line run nothing

  quake.exe
";
    assert_eq!(
        get(&list(other), "emulator.core"),
        None,
        "core=auto must be the default for this test"
    );
    assert_eq!(hash(&list(CONF)), hash(&list(other)));
    assert_ne!(
        hash(&list(CONF)),
        hash(&list(&CONF.replace("cycles=20000", "cycles=30000")))
    );
    assert_ne!(
        hash(&list(CONF)),
        hash(&list(&CONF.replace("quake.exe", "quake.exe -nosound")))
    );
}

#[test]
fn each_difference_is_named() {
    let was = list(CONF);
    let now = list(
        &CONF
            .replace("cycles=20000", "cycles=30000")
            .replace("memsize=16\n", "")
            .replace("sbtype=sbpro2", "sbtype=sbpro2\nirq=5"),
    );
    let differences = differences(&was, &now);
    let default_memsize = defaults()["emulator.memsize"].clone();
    assert_eq!(
        differences,
        vec![
            Difference::Changed {
                key: "emulator.cycles".into(),
                was: "20000".into(),
                now: "30000".into()
            },
            Difference::Removed {
                key: "emulator.memsize".into(),
                was: "16".into(),
                default: default_memsize.clone()
            },
            Difference::Added {
                key: "sound.irq".into(),
                now: "5".into()
            },
        ]
    );
    assert_eq!(differences[0].describe(), "emulator.cycles: 20000 -> 30000");
    assert_eq!(
        differences[1].describe(),
        match default_memsize.as_str() {
            "" => "emulator.memsize: removed (was 16, now the default)".to_string(),
            d => format!("emulator.memsize: removed (was 16, now the default {d})"),
        }
    );
    assert_eq!(differences[2].describe(), "sound.irq: added (5)");
}

/// A configuration and its metadata in a folder of their own.
fn recorded(name: &str, meta: &str) -> std::path::PathBuf {
    let dir = crate::test_dir::path(name);
    std::fs::create_dir_all(&dir).unwrap();
    let conf = dir.join("quake.conf");
    std::fs::write(&conf, CONF).unwrap();
    std::fs::write(dir.join("quake.meta"), meta).unwrap();
    conf
}

#[test]
fn recording_keeps_the_metadata_and_a_change_shows() {
    let conf = recorded(
        "known-good-record",
        "[game]\ntitle=Quake\n\n[configuration]\nauthor=Jane\nrevision=1.2.0\n\
         config_hash=sha256:old\n\n[known_good]\nemulator.cpu=386\n",
    );
    let hash = record(&conf).unwrap();
    let meta_text = std::fs::read_to_string(crate::metadata::path_of(&conf)).unwrap();
    assert!(
        meta_text.starts_with("[game]\ntitle=Quake\n"),
        "{meta_text}"
    );
    assert!(meta_text.contains(&format!("known_good=true\nconfig_hash={hash}\n")));
    assert!(!meta_text.contains("sha256:old") && !meta_text.contains("cpu=386"));
    assert!(meta_text.contains("[known_good]\n") && meta_text.contains("emulator.cpu=pentium\n"));
    let (meta, warnings) = crate::metadata::parse(&meta_text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(meta.known_good);
    assert_eq!(meta.author.as_deref(), Some("Jane"));
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);

    // A comment and a preference change nothing.
    let text = format!(
        "; mine\n{}",
        CONF.replace("fullscreen=true", "fullscreen=false")
    );
    std::fs::write(&conf, text).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);

    std::fs::write(&conf, CONF.replace("cycles=20000", "cycles=30000")).unwrap();
    let Check::Differs(list) = check_file(&conf).unwrap().1 else {
        panic!("no difference")
    };
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].key(), "emulator.cycles");
}

/// `cycles=auto 10000-60000` is recorded whole: another way to write it is
/// the same setting, another range or plain `auto` a changed one, and
/// restoring puts both of its speeds back.
#[test]
fn a_speed_range_is_recorded_compared_and_restored() {
    let conf = recorded("known-good-range", "[game]\ntitle=Quake\n");
    let write = |cycles: &str| {
        let text = CONF.replace("cycles=20000", &format!("cycles={cycles}"));
        std::fs::write(&conf, text).unwrap();
    };
    write("auto 10000-60000");
    record(&conf).unwrap();
    let meta = std::fs::read_to_string(crate::metadata::path_of(&conf)).unwrap();
    assert!(meta.contains("\nemulator.cycles=auto 10000-60000\n"), "{meta}");
    write("AUTO  10000 - 60000");
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);
    for other in ["auto 10000-50000", "auto 12000-60000", "auto"] {
        write(other);
        let Check::Differs(list) = check_file(&conf).unwrap().1 else {
            panic!("{other}: no difference")
        };
        let keys: Vec<&str> = list.iter().map(Difference::key).collect();
        assert_eq!(keys, ["emulator.cycles"], "{other}");
        restore(&conf).unwrap();
        let text = std::fs::read_to_string(&conf).unwrap();
        assert!(text.contains("cycles=auto 10000-60000\n"), "{text}");
        assert_eq!(check_file(&conf).unwrap().1, Check::Matches);
    }
}

#[test]
fn edited_known_good_settings_are_told_apart() {
    let conf = recorded("known-good-edited", "");
    record(&conf).unwrap();
    let file = crate::metadata::path_of(&conf);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        text.replace("emulator.cycles=20000", "emulator.cycles=30000"),
    )
    .unwrap();
    // Even though the configuration now has what [known_good] says.
    std::fs::write(&conf, CONF.replace("cycles=20000", "cycles=30000")).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Edited);
    assert!(restore(&conf).is_err());

    // The hash without its [known_good] section.
    let section = text.find("\n[known_good]").expect("the section");
    std::fs::write(&file, format!("{}\n", &text[..section])).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Edited);

    std::fs::write(&file, "[configuration]\nknown_good=true\n").unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Unrecorded);
}

#[test]
fn restoring_puts_back_what_counts_and_keeps_the_rest() {
    let conf = recorded("known-good-restore", "[configuration]\nrevision=2.0\n");
    record(&conf).unwrap();
    let changed = CONF
        .replace("cycles=20000", "cycles=30000")
        .replace("memsize=16\n", "")
        .replace("fullscreen=true", "fullscreen=false")
        .replace("quake.exe", "quake.exe -nosound")
        .replace("sbtype=sbpro2", "sbtype=sbpro2\nirq=5");
    std::fs::write(&conf, &changed).unwrap();
    let restored = restore(&conf).unwrap();
    let differences = restored.differences.clone();
    assert_eq!(differences.len(), 4, "{differences:?}");
    assert!(by_hand(&differences).is_empty());
    let text = std::fs::read_to_string(&conf).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches, "{text}");
    // The comment, the preference and [gamepad] stay as the player has them.
    assert!(
        text.starts_with("# Validated with the CD version."),
        "{text}"
    );
    assert!(text.contains("fullscreen=false"), "{text}");
    assert!(text.contains("[gamepad]\na=space"), "{text}");
    assert!(
        text.contains("\nquake.exe\n") && !text.contains("-nosound"),
        "{text}"
    );

    // The running settings: what restoring changed, over what they were.
    let mut running = Settings::from_config(&config::parse(&changed, Path::new(""), None));
    running.fullscreen = true;
    // The IRQ added since loses its line rather than getting the default.
    assert!(
        text.lines()
            .all(|l| l.trim() != "irq=5" && !l.starts_with("irq=")),
        "{text}"
    );
    assert_eq!(restored.removed, [("sound", "irq")]);
    // In a game's profile, the configuration below gives it again.
    let below = Settings::from_config(&config::parse("[sound]\nirq=10\n", Path::new(""), None));
    assert_eq!(restored.applied_over(&running, &below).sound.sb.irq, 10);
    let applied = restored.applied_to(&running);
    assert_eq!(applied.cycles.to_string(), "20000");
    assert_eq!(applied.sound.sb.irq, Settings::default().sound.sb.irq);
    assert!(
        applied.fullscreen,
        "a preference the file has another value of stays"
    );
}

#[test]
fn a_changed_drive_is_left_to_change_by_hand() {
    let was = list(CONF);
    let now = list(&CONF.replace("c=C:\\Games\\Quake", "c=C:\\Games\\Quake -ro"));
    let differences = differences(&was, &now);
    assert_eq!(differences.len(), 1);
    assert_eq!(by_hand(&differences).len(), 1);
}

#[test]
fn the_warning_names_the_first_difference_and_how_many_more() {
    let mut meta = crate::metadata::Metadata {
        known_good: true,
        revision: "1.2.0".into(),
        ..Default::default()
    };
    assert!(meta.notice().is_some());
    assert_eq!(meta.warning(Some("Ctrl+F12")), None);
    meta.check = Some(Check::Differs(differences(
        &list(CONF),
        &list(
            &CONF
                .replace("cycles=20000", "cycles=30000")
                .replace("sbpro2", "sbpro1"),
        ),
    )));
    assert_eq!(meta.notice(), None);
    let (title, detail) = meta.warning(Some("Ctrl+F12")).unwrap();
    assert_eq!(
        title,
        "Configuration changed since it was validated (revision 1.2.0)"
    );
    assert_eq!(
        detail,
        "emulator.cycles: 20000 -> 30000 and 1 more. Ctrl+F12 to restore"
    );
    // The libretro core, whose settings window can't restore them.
    assert_eq!(
        meta.warning(None).unwrap().1,
        "emulator.cycles: 20000 -> 30000 and 1 more"
    );
    meta.check = Some(Check::Edited);
    assert_eq!(
        meta.warning(Some("Ctrl+F12")).unwrap().1,
        "The known-good settings were edited"
    );
    meta.check = Some(Check::Matches);
    assert!(meta.notice().is_some());
    assert_eq!(meta.warning(Some("Ctrl+F12")), None);
}

#[test]
fn an_imports_copy_is_not_checked_until_recorded_for_the_profile() {
    let conf = recorded("known-good-copied", "");
    record(&conf).unwrap();
    let file = crate::metadata::path_of(&conf);
    let text = std::fs::read_to_string(&file).unwrap();
    let copy =
        format!("# Copied from the game's package or folder, and replaced on import.\n{text}");
    std::fs::write(&file, copy).unwrap();
    std::fs::write(&conf, CONF.replace("cycles=20000", "cycles=30000")).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Unrecorded);
    record(&conf).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.starts_with("# Copied"), "{text}");
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);
}

/// Known-good settings recorded before 1.11.0 renamed the Windows
/// settings name them `win32`: the configuration still has them, under
/// the old names or the new ones, and restoring keeps them.
#[test]
fn settings_recorded_under_old_names_still_match() {
    let windows = "[emulator]\nwin32=true\nwin32_version=98se\nwin32_depth=16\n";
    let conf_text = CONF.replace("[emulator]\n", windows);
    let conf = recorded("known-good-old-names", "");
    std::fs::write(&conf, &conf_text).unwrap();
    // The list as a rust-dos before 1.11.0 recorded it.
    let old_name = |key: &str| match key {
        "emulator.builtin_windows" => "emulator.win32".to_string(),
        "emulator.windows_version" => "emulator.win32_version".to_string(),
        "emulator.windows_color_depth" => "emulator.win32_depth".to_string(),
        other => other.to_string(),
    };
    let mut old: Vec<(String, String)> =
        list(&conf_text).into_iter().map(|(k, v)| (old_name(&k), v)).collect();
    old.sort();
    assert!(get(&old, "emulator.win32_version").is_some(), "{old:?}");
    let lines: String = old.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let meta = format!(
        "[configuration]\nknown_good=true\nconfig_hash={}\n\n[known_good]\n{lines}",
        hash(&old)
    );
    std::fs::write(crate::metadata::path_of(&conf), meta).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);

    // Under the new names too, as the settings window saves them.
    let renamed = conf_text
        .replace("win32=", "builtin_windows=")
        .replace("win32_version=", "windows_version=")
        .replace("win32_depth=", "windows_color_depth=");
    std::fs::write(&conf, &renamed).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);

    // A change shows alone, and restoring puts back only it.
    std::fs::write(&conf, renamed.replace("cycles=20000", "cycles=30000")).unwrap();
    let Check::Differs(differences) = check_file(&conf).unwrap().1 else {
        panic!("no difference")
    };
    assert_eq!(differences.len(), 1, "{differences:?}");
    assert_eq!(differences[0].key(), "emulator.cycles");
    restore(&conf).unwrap();
    assert_eq!(check_file(&conf).unwrap().1, Check::Matches);
    let text = std::fs::read_to_string(&conf).unwrap();
    assert!(text.contains("windows_version=98se"), "{text}");
}
