use super::super::edit::has_key;
use super::super::{
    changed_keys, changed_values, complete_text, parse, set_keys, update_profile, update_text,
};
use super::*;

fn config(text: &str) -> Config {
    parse(text, Path::new("/cfg"), None)
}

fn read(text: &str) -> Settings {
    Settings::from_config(&config(text))
}

fn line(section: Section, key: &str, value: &str) -> String {
    format!("[{}]\n{key}={value}\n", section.name())
}

/// The value of `key`, as a file has it.
fn raw(settings: &Settings, section: Section, key: &str) -> Option<String> {
    entries(settings, None).into_iter().find(|e| (e.0, e.1) == (section, key)).unwrap().2
}

/// What `lines` says of `key`.
fn said(settings: &Settings, section: Section, key: &str) -> Option<String> {
    lines(settings, None).into_iter().find(|e| (e.0, e.1) == (section, key)).unwrap().2
}

/// A value of `key` that isn't its default.
fn another(section: Section, key: &str, default: Option<&str>) -> Option<String> {
    const VALUES: [&str; 36] = [
        "true", "false", "on", "off", "none", "auto", "1", "2", "3", "7", "15", "50", "120", "240",
        "300", "386", "512", "1024", "8250", "98se", "crt", "cga", "6.22", "midnight", "software",
        "never", "nullmodem:lan", "02:00:00:00:00:01", "a4", "F9", "red", "de-DE", "800x600",
        "medium", "all", "x",
    ];
    let more = ["opengl", "exact", "fast", "new", "sb2", "opl2", "nearest", "ask", "one", "left"];
    let more = more.into_iter().chain(["rain", "mono", "zeros", "real", "us", "de", "gm", "4x"]);
    let more = more.chain(["5", "6", "10", "220", "240", "260", "388", "nfl-football-win31-ticks"]);
    // And the words with which the warning about a wrong value says the
    // right ones: "invalid gl_api 'x' (auto, desktop or es)".
    let warned = config(&line(section, key, "default-of-nothing")).warnings.join(" ");
    let words = warned.split(|c: char| !c.is_ascii_alphanumeric() && !"_.-:".contains(c));
    let mut values = VALUES.into_iter().chain(more).chain(words).filter(|value| !value.is_empty());
    let found = values.find(|value| {
        let config = config(&line(section, key, value));
        let value = raw(&Settings::from_config(&config), section, key);
        config.warnings.is_empty() && config.errors.is_empty() && value.as_deref() != default
    });
    found.map(str::to_string)
}

#[test]
fn every_setting_reads_default() {
    let mut unknown = Vec::new();
    for (section, key, default) in entries(&Settings::default(), None) {
        // A setting that takes any text takes the word for one, unless it
        // is listed. An unlisted colour would lose the terminal's.
        let any = config(&line(section, key, "default-of-nothing"));
        if any.warnings.is_empty() && any.errors.is_empty() {
            assert!(word_is_value(section, key), "{key} takes any text");
        }

        let Some(other) = another(section, key, default.as_deref()) else {
            unknown.push(key);
            continue;
        };
        let word = default_word(section, key);
        for word in [word.to_string(), word.to_uppercase()] {
            let text = line(section, key, &other) + &line(section, key, &word);
            let config = config(&text);
            assert!(config.warnings.is_empty(), "{text}{:?}", config.warnings);
            let settings = Settings::from_config(&config);
            assert_eq!(settings, Settings::default(), "{text}");
            assert!(settings.follows_default(&[(section.name(), key)]), "{key}");
            assert!(config.says_default(section.name(), key), "{key}");
        }
        // A line after it counts again.
        let text = line(section, key, word) + &line(section, key, &other);
        assert_ne!(raw(&read(&text), section, key), default, "{text}");
        assert!(!config(&text).says_default(section.name(), key), "{text}");
    }
    assert!(unknown.is_empty(), "`another` has no value for {unknown:?}");
}

/// A chosen value stays in what is written, so another default leaves it,
/// and of an unchosen one nothing is written that the next default could
/// differ from.
#[test]
fn a_chosen_default_is_written_and_an_unchosen_one_says_default() {
    let default = Settings::default();
    for (section, key, value) in entries(&default, None) {
        let word = default_word(section, key);
        assert_eq!(said(&default, section, key).as_deref(), Some(word), "{key}");
        let Some(value) = value else { continue };

        let mut chosen = default.clone();
        chosen.choose(&[(section.name(), key)]);
        // The word itself, where it is the default's value.
        if value == word {
            assert_eq!(said(&chosen, section, key).as_deref(), Some(word));
            continue;
        }
        assert_ne!(chosen, default, "{key}");
        assert_eq!(said(&chosen, section, key), Some(value.clone()), "{key}");
        assert_eq!(changed_keys(&chosen, &default, None), [(section.name(), key)]);
        assert!(changed_values(&chosen, &default, None).is_empty(), "{key}");
        let text = update_text("", &default, &chosen, &[], None);
        assert!(text.contains(&format!("{key}={value}\n")), "{key}: {text}");
        assert_eq!(read(&text), chosen, "{text}");
        // Back to nobody's choice.
        let back = update_profile(&text, &chosen, &default, &[], None);
        assert!(back.contains(&format!("{key}={word}\n")), "{key}: {back}");
        assert_eq!(read(&back), default, "{back}");
        assert_eq!(chosen.at_default(&[(section.name(), key)], None), default, "{key}");
    }
}

/// A game's profile over the main configuration over the default, as
/// starting a game layers them (`games::prepare_with_launcher`).
#[test]
fn a_profile_goes_over_the_configuration_and_that_over_the_default() {
    let default = Settings::default();
    let over = |main: &str, profile: &str| {
        read(&(update_text("", &default, &read(main), &[], None) + profile))
    };
    for (section, key, value) in entries(&default, None) {
        let Some(other) = another(section, key, value.as_deref()) else { continue };
        let other = line(section, key, &other);
        let follows = line(section, key, default_word(section, key));
        let keys = [(section.name(), key)];

        // A profile without the line leaves the configuration's value.
        assert_eq!(over(&other, ""), read(&other), "{key}");
        // One that says `default` stands over it, and one with a value
        // over a configuration that says `default`.
        assert_eq!(over(&other, &follows), default, "{key}");
        assert_eq!(over(&follows, &other), read(&other), "{key}");
        assert!(over(&follows, "").follows_default(&keys), "{key}");

        // The default's value by name is a choice in each of them.
        let Some(value) = value.filter(|value| value != default_word(section, key)) else { continue };
        let chosen = line(section, key, &value);
        assert!(!over(&other, &chosen).follows_default(&keys), "{key}");
        assert!(!over(&chosen, "").follows_default(&keys), "{key}");
        assert!(over(&chosen, &follows).follows_default(&keys), "{key}");
    }
}

#[test]
fn a_line_that_sets_nothing_chooses_nothing() {
    let settings = read("[emulator]\ncycles=quick\nfpu=exact\n");
    assert!(settings.follows_default(&[("emulator", "cycles")]));
    assert!(!settings.follows_default(&[("emulator", "fpu")]));
    let unknown = config("[emulator]\nno_such_setting=default\n");
    assert_eq!(unknown.warnings.len(), 1, "{:?}", unknown.warnings);
}

#[test]
fn default_takes_back_the_lines_of_older_names() {
    use crate::video::shader::Upscaler;
    let renderer = config("[emulator]\nvoodoo_renderer=opengl\nrenderer=default\n");
    assert_eq!(renderer.renderer(), None);
    assert_eq!(renderer.renderer_over(crate::config::Renderer::OpenGl), Default::default());
    let look = read("[emulator]\nshader=xbrz\nupscaler=default\n");
    assert_eq!(look.upscaler, Upscaler::None);
    assert!(look.follows_default(&[("emulator", "upscaler")]));
    let (_, old, new) = OLD_NAMES[0];
    let other = another(Section::Emulator, new, raw_default(new).as_deref()).unwrap();
    let old_word = read(&format!("[emulator]\n{new}={other}\n{old}=default\n"));
    assert_eq!(old_word, Settings::default());
}

fn raw_default(key: &str) -> Option<String> {
    raw(&Settings::default(), Section::Emulator, key)
}

/// Any other setting's colour by the name `default` is the terminal's.
#[test]
fn a_colour_called_default_is_the_terminals() {
    let flag = read("[shell]\nflag_color=default\n");
    assert_eq!(raw(&flag, Section::Shell, "flag_color").as_deref(), Some("default"));
    assert_ne!(flag, Settings::default());
    assert_eq!(read("[shell]\nflag_color=red\nflag_color=\n"), Settings::default());
}

/// A file that rust-dos 1.11.0's settings window saved, with every
/// setting: the machine runs with the same values before and after this
/// rust-dos saves it, and nobody chose those that equal the default.
#[test]
fn a_file_1_11_0_wrote_whole_keeps_its_values() {
    let plain = include_str!("whole-1.11.0.conf");
    let used = plain
        .replace("cycles=auto", "cycles=20000")
        .replace("machine=svga\n", "machine=svga_s3\n")
        .replace("master=100", "master=70")
        .replace("windows_version=95", "windows_version=98se");
    for text in [plain, &used] {
        let before = config(text);
        assert!(before.errors.is_empty(), "{:?}", before.errors);
        let warnings = before.warnings.clone();
        let mut raw_before = entries(&Settings::from_config(&before), None);
        // The one default that is another since: the file's `zeros` was
        // nobody's choice, and follows it.
        let pregap = raw_before.iter_mut().find(|e| e.1 == "cd_pregap").unwrap();
        assert_eq!(pregap.2.replace("auto".to_string()).as_deref(), Some("zeros"));
        let loaded = Settings::from_config(&before.as_main(""));
        assert_eq!(entries(&loaded, None), raw_before);
        assert!(loaded.chosen.0.is_empty(), "{:?}", loaded.chosen);

        let saved = complete_text(text, Path::new("/cfg"), &loaded, &loaded, &[], None);
        let after = config(&saved);
        assert!(after.warnings.len() <= warnings.len(), "{:?}", after.warnings);
        assert_eq!(entries(&Settings::from_config(&after), None), raw_before);
        // It needs no `as_main` any more, and saving again changes nothing.
        assert_eq!(Settings::from_config(&after), loaded);
        let again = complete_text(&saved, Path::new("/cfg"), &loaded, &loaded, &[], None);
        assert_eq!(again, saved);

        let file: Vec<String> = saved.lines().map(str::to_string).collect();
        for (section, key, value) in lines(&loaded, None) {
            let word = value.as_deref() == Some(DEFAULT) && !word_is_value(section, key);
            let says = format!("{key}={DEFAULT}");
            assert!(!word || file.contains(&says), "{key}: {saved}");
            let unwritten = default_is_empty(section, key) && value.as_deref() == Some("");
            assert_eq!(has_key(&file, section, key), !unwritten, "{key}: {saved}");
        }
    }

    // Chosen after the file, it stays.
    let over = "[emulator]\ncd_pregap=zeros\n";
    let chosen = Settings::from_config(&config(&format!("{plain}\n{over}")).as_main(over));
    assert_eq!(chosen.disk.cd_pregap, crate::diskio::CdPregap::Zeros);

    // One setting saved on its own leaves the others unchosen too.
    let loaded = Settings::from_config(&config(plain).as_main(""));
    let louder = Settings { scale: 3, ..loaded.clone() };
    let saved = update_text(plain, &loaded, &louder, &[], None);
    let saved = update_text(&saved, &louder, &loaded, &[], None);
    assert!(saved.contains("scale=default\n") && saved.contains("aspect=none\n"), "{saved}");
    assert_eq!(Settings::from_config(&config(&saved).as_main("")), loaded);

    // Lines laid over it say what somebody chose.
    let over = "[emulator]\nfpu=exact\n";
    let layered = config(&format!("{plain}\n{over}")).as_main(over);
    let layered = Settings::from_config(&layered);
    assert_eq!(changed_keys(&layered, &loaded, None), [("emulator", "fpu")]);
}

/// 1.11.0 took the word for a fix's name, and didn't start for want of
/// it, and for a relay's, where it joined a room.
#[test]
fn a_saved_file_has_no_word_that_1_11_0_takes_for_a_name() {
    let default = Settings::default();
    let saved = complete_text("", Path::new("/cfg"), &default, &default, &[], None);
    let file: Vec<String> = saved.lines().map(str::to_string).collect();
    for (section, key) in [(Section::Emulator, "game_fixes"), (Section::Network, "lan")] {
        assert!(!has_key(&file, section, key), "{saved}");
    }
    // Written by hand, the word is the fixes' default all the same.
    let fixes = config("[emulator]\ngame_fixes=none\ngame_fixes=default\n");
    assert!(fixes.errors.is_empty() && fixes.warnings.is_empty(), "{:?}", fixes.errors);
    assert_eq!(Settings::from_config(&fixes), default);
    let relay = read("[network]\nlan=default\n").network.lan;
    assert_eq!(relay.as_deref(), Some("default"));
}

/// The line was taken for the user's choice of the setting that replaced
/// it, and the next save pinned that one.
#[test]
fn almanac_auto_off_chooses_nothing() {
    const ALMANAC: [SettingKey; 1] = [("emulator", "almanac_auto_lookup")];
    let loaded = read("[emulator]\nalmanac_auto=false\n");
    assert!(loaded.follows_default(&ALMANAC), "{:?}", loaded.chosen);
    let chosen = read("[emulator]\nalmanac_auto_lookup=ask\nalmanac_auto=false\n");
    assert!(!chosen.follows_default(&ALMANAC));
}

/// The settings have such a card off, as nobody chose it, and the user's
/// line was overwritten.
#[test]
fn a_card_left_out_for_another_s_ports_keeps_its_line() {
    let plain = include_str!("whole-1.11.0.conf");
    let text = plain
        .replace("adlibgold=false", "adlibgold=true")
        .replace("adlibgoldbase=388", "adlibgoldbase=220");
    let loaded = Settings::from_config(&config(&text).as_main(""));
    assert!(!loaded.sound.adlibgold_installed, "the Sound Blaster is on its ports");
    let saved = complete_text(&text, Path::new("/cfg"), &loaded, &loaded, &[], None);
    assert!(saved.contains("adlibgold=true\nadlibgoldbase=220\n"), "{saved}");
    assert!(saved.contains("adlibgolddma=default\n"), "{saved}");
}

#[test]
fn a_short_file_says_what_it_says() {
    let text = "[emulator]\ncycles=auto\nfpu=exact\n";
    let loaded = Settings::from_config(&config(text).as_main(""));
    assert!(!loaded.follows_default(&[("emulator", "cycles")]));
    let saved = complete_text(text, Path::new("/cfg"), &loaded, &loaded, &[], None);
    assert!(saved.contains("cycles=auto\nfpu=exact\n"), "{saved}");
    assert!(saved.contains("\ncore=default\n"), "{saved}");
    assert!(set_keys(&saved).contains(&("emulator", "core")));
}

#[test]
fn a_profile_names_defaults_that_it_doesnt_name() {
    use super::super::with_named_defaults;
    let text = "[emulator]\ncpu=pentium\n";
    let keys = [("emulator", "machine"), ("emulator", "cpu"), ("emulator", "memsize")];
    let settings = read("[emulator]\ncpu=pentium\nmemsize=8\n");
    let named = with_named_defaults(text, &settings, &keys);
    assert_eq!(read(&named), read(text));
    assert!(named.contains("machine=default\n") && !named.contains("memsize"), "{named}");
    // It stands over what the configuration gets later.
    let over = read(&format!("[emulator]\nmachine=tandy\n{named}"));
    assert_eq!(over.machine, Settings::default().machine);
    assert_eq!(with_named_defaults(&named, &settings, &keys), named);
}

/// A profile in code page 437, as DOSBox's often are, stays in it.
#[test]
fn a_profile_that_gets_defaults_keeps_its_encoding() {
    let path = crate::test_dir::path("named-defaults.conf");
    std::fs::write(&path, b"[game]\nname=Caf\x82\n[autoexec]\nCAF\x82\n").unwrap();
    super::super::name_defaults(&path, &Settings::default(), &[("emulator", "machine")]).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let has = |part: &[u8]| saved.windows(part.len()).any(|bytes| bytes == part);
    assert!(has(b"machine=default\n") && has(b"name=Caf\x82\n") && has(b"\nCAF\x82\n"));
}
