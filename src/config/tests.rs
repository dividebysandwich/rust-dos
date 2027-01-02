use super::*;
use super::edit::has_key;
use super::settings::entries;
use crate::disk::DriveKind;
use crate::diskio::{DiskSpeed, NoiseMode};
use crate::joystick::JoystickType;
use crate::lpt_dac::LptDacType;
use crate::mixer::{Channel, ChorusPreset, ReverbPreset, SbFilter};
use crate::video::composite::CompositeSettings;
use crate::video::shader::{CrtSettings, Upscaler};

fn scratch(name: &str) -> PathBuf {
    let dir = std::path::absolute(PathBuf::from("target/test_config_unit").join(name)).unwrap();
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn run_lock_is_off_on_or_a_directory() {
    let home = Path::new("/home/u");
    let get = |value: &str| {
        parse(&format!("[emulator]\nrun_lock={}\n", value), Path::new("/cfg"), Some(home))
    };
    assert_eq!(get("off").run_lock, Some(RunLockSetting::Off));
    assert_eq!(get("on").run_lock, None);
    assert_eq!(get("~/locks").run_lock, Some(RunLockSetting::Dir(home.join("locks"))));
    let relative = Some(RunLockSetting::Dir(Path::new("/cfg").join("locks")));
    assert_eq!(get("\"locks\"").run_lock, relative);
    assert!(get("off").warnings.is_empty());
    assert!(get("\"\"").warnings.iter().any(|w| w.contains("invalid run_lock")));
}

/// `builtin_windows` is auto by default, on demand; true and false, in any
/// of a yes or no's forms, are always and never; and the file writes back
/// what it read.
#[test]
fn win32_is_auto_true_or_false() {
    let read = |text: &str| parse(text, Path::new("/cfg"), None);
    let get = |value: &str| read(&format!("[emulator]\nbuiltin_windows={}\n", value));
    assert_eq!(Settings::from_config(&read("")).win32, Win32Mode::Auto);
    assert_eq!(get("auto").win32, Some(Win32Mode::Auto));
    assert_eq!(get("AUTO").win32, Some(Win32Mode::Auto));
    assert_eq!(get("true").win32, Some(Win32Mode::On));
    assert_eq!(get("on").win32, Some(Win32Mode::On));
    assert_eq!(get("false").win32, Some(Win32Mode::Off));
    assert_eq!(get("0").win32, Some(Win32Mode::Off));
    let bad = get("sometimes");
    assert_eq!(bad.win32, None);
    let warning = "invalid builtin_windows 'sometimes' (auto, true or false)";
    assert!(bad.warnings.iter().any(|w| w.contains(warning)), "{:?}", bad.warnings);
    let pairs = [
        (Win32Mode::Auto, Win32Mode::Off, "builtin_windows=default"),
        (Win32Mode::On, Win32Mode::Off, "builtin_windows=true"),
        (Win32Mode::Off, Win32Mode::On, "builtin_windows=false"),
    ];
    for (mode, other, line) in pairs {
        let settings = Settings { win32: mode, ..Settings::default() };
        let baseline = Settings { win32: other, ..Settings::default() };
        let text = update_text("", &baseline, &settings, &[], None);
        assert!(text.lines().any(|s| s == line), "missing {line} in {text}");
        assert_eq!(Settings::from_config(&read(&text)).win32, mode, "{text}");
    }
}

/// The renderer setting of configuration text, and its warnings.
fn renderer_of(text: &str) -> (Renderer, Vec<String>) {
    let config = parse(text, Path::new("/cfg"), None);
    (Settings::from_config(&config).renderer, config.warnings)
}

#[test]
fn renderer_is_auto_opengl_or_software() {
    check_choices(
        "emulator",
        "renderer",
        &[
            ("opengl", Renderer::OpenGl),
            ("software", Renderer::Software),
            ("auto", Renderer::Auto),
        ],
        |s| s.renderer,
    );
    assert_eq!(renderer_of("[emulator]\nrenderer= OpenGL \n").0, Renderer::OpenGl);
    for value in ["", "gl", "on", "vulkan"] {
        let (got, warnings) = renderer_of(&format!("[emulator]\nrenderer={value}\n"));
        assert_eq!(got, Renderer::Auto, "{value}");
        assert!(warnings.iter().any(|w| w.contains("invalid renderer")), "{value}");
    }
    // Without the setting every card draws with OpenGL where it can:
    // `auto` for the 3dfx cards and for a ToadForce.
    let settings = Settings::from_config(&parse("", Path::new("/cfg"), None));
    assert_eq!(settings.renderer, Renderer::Auto);
    assert_eq!(settings.voodoo_renderer(), Renderer::Auto);
    assert_eq!(settings.toadforce_renderer(), Renderer::Auto);
}

#[test]
fn auto_draws_the_3dfx_cards_with_opengl_where_the_window_has_it() {
    use crate::voodoo::Renderer as V;
    // What draws a 3dfx card for the text's renderer, where the window
    // has OpenGL 3.2 or hasn't.
    let drawn = |text: &str, window_gl: bool| {
        let config = parse(&format!("[emulator]\n{text}\n"), Path::new("/cfg"), None);
        assert!(config.errors.is_empty(), "{text}: {:?}", config.errors);
        Settings::from_config(&config).voodoo_renderer().resolve(window_gl)
    };
    // `auto`, the default: OpenGL in a window that has it, the
    // rasterizer without OpenGL.
    for text in ["", "renderer=auto", "voodoo_renderer=auto"] {
        assert_eq!(drawn(text, true), V::OpenGl, "{text}");
        assert_eq!(drawn(text, false), V::Software, "{text}");
    }
    // The pair an earlier settings window wrote by default reads as
    // `auto`.
    let old_default = "voodoo_renderer=software\ntoadforce_renderer=auto";
    assert_eq!(drawn(old_default, true), V::OpenGl);
    // `opengl` asks for OpenGL wherever it is.
    for text in ["renderer=opengl", "voodoo_renderer=opengl"] {
        assert_eq!(drawn(text, true), V::OpenGl, "{text}");
        assert_eq!(drawn(text, false), V::Software, "{text}");
    }
    // `software` named in the file keeps the rasterizer, also with a
    // `toadforce_renderer=auto` line after `renderer=software`.
    let software = ["renderer=software", "voodoo_renderer=software"];
    for text in software.into_iter().chain(["renderer=software\ntoadforce_renderer=auto"]) {
        for window_gl in [true, false] {
            assert_eq!(drawn(text, window_gl), V::Software, "{text}");
        }
    }
}

/// The configuration of `[emulator]` lines.
fn emulator(lines: &str) -> Config {
    parse(&format!("[emulator]\n{lines}"), Path::new("/cfg"), None)
}

/// Whether `errors` has the one for lines that ask for two renderers,
/// and it names `lines` and the line to write.
fn names_two_renderers(errors: &[String], lines: &[&str]) -> bool {
    errors.iter().any(|e| {
        e.contains("ask for two renderers")
            && e.contains("renderer=opengl or renderer=software")
            && lines.iter().all(|line| e.contains(line))
    })
}

#[test]
fn one_old_renderer_line_gives_its_own_value() {
    let get = |line: &str| {
        let config = emulator(&format!("{line}\n"));
        assert!(config.errors.is_empty(), "{line}: {:?}", config.errors);
        Settings::from_config(&config).renderer
    };
    assert_eq!(get("voodoo_renderer=auto"), Renderer::Auto);
    assert_eq!(get("voodoo_renderer=software"), Renderer::Software);
    assert_eq!(get("voodoo_renderer=opengl"), Renderer::OpenGl);
    assert_eq!(get("toadforce_renderer=auto"), Renderer::Auto);
    assert_eq!(get("toadforce_renderer=opengl"), Renderer::OpenGl);
    assert_eq!(get("toadforce_renderer=software"), Renderer::Software);
    // The old values are checked as before.
    let (_, warnings) = renderer_of("[emulator]\nvoodoo_renderer=gl\n");
    let invalid = |w: &String| w.contains("invalid voodoo_renderer");
    assert!(warnings.iter().any(invalid), "{warnings:?}");
    let (_, warnings) = renderer_of("[emulator]\ntoadforce_renderer=gl\n");
    let invalid = |w: &String| w.contains("invalid toadforce_renderer");
    assert!(warnings.iter().any(invalid), "{warnings:?}");
}

#[test]
fn both_old_renderer_lines_agree_or_are_an_error() {
    use crate::toadforce::Renderer as T;
    use crate::voodoo::Renderer as V;
    let pair = |v: V, t: T| {
        emulator(&format!("voodoo_renderer={}\ntoadforce_renderer={}\n", v.name(), t.name()))
    };
    // The pairs that agree, `auto` with either value. The ones the
    // settings window of an earlier rust-dos wrote by default and for
    // OpenGL for the ToadForce alone give `auto`, which now draws the
    // 3dfx cards with OpenGL where the window has it: that window wrote
    // `voodoo_renderer=software` whether or not it was chosen.
    let agree = [
        (V::Software, T::Auto, Renderer::Auto),
        (V::Software, T::OpenGl, Renderer::Auto),
        (V::OpenGl, T::Auto, Renderer::OpenGl),
        (V::Auto, T::Auto, Renderer::Auto),
        (V::Auto, T::OpenGl, Renderer::OpenGl),
        (V::Auto, T::Software, Renderer::Software),
        (V::Software, T::Software, Renderer::Software),
        (V::OpenGl, T::OpenGl, Renderer::OpenGl),
    ];
    for (v, t, renderer) in agree {
        let config = pair(v, t);
        assert!(config.errors.is_empty(), "{v:?} {t:?}: {:?}", config.errors);
        assert_eq!(Settings::from_config(&config).renderer, renderer, "{v:?} {t:?}");
    }
    // The 3dfx cards on OpenGL with the ToadForce in software: an error
    // that names both lines.
    let config = pair(V::OpenGl, T::Software);
    let lines = ["line 2 (voodoo_renderer=opengl)", "line 3 (toadforce_renderer=software)"];
    assert!(names_two_renderers(&config.errors, &lines), "{:?}", config.errors);
    // The software 3dfx cards with an OpenGL ToadForce draw as `auto`
    // does, with the warning that names it.
    let config = pair(V::Software, T::OpenGl);
    let deprecated = |w: &String| w.contains("deprecated") && w.ends_with("renderer=auto");
    assert!(config.warnings.iter().any(deprecated), "{:?}", config.warnings);
    // The order of the lines doesn't matter.
    let config = emulator("toadforce_renderer=software\nvoodoo_renderer=opengl\n");
    assert_eq!(config.errors.len(), 1, "{:?}", config.errors);
    // A file without them has no errors.
    assert!(emulator("renderer=opengl\n").errors.is_empty());
    assert!(emulator("").errors.is_empty());
}

#[test]
fn the_old_renderer_lines_are_deprecated() {
    let deprecated = |w: &String| w.contains("deprecated") && w.contains("will stop working");
    // One warning, which names every old line and the value they give.
    let config = emulator("voodoo_renderer=software\nscale=2\ntoadforce_renderer=auto\n");
    let warnings: Vec<_> = config.warnings.iter().filter(|w| deprecated(w)).collect();
    assert_eq!(warnings.len(), 1, "{:?}", config.warnings);
    let warning = warnings[0];
    assert!(warning.contains("line 2 (voodoo_renderer=software)"), "{warning}");
    assert!(warning.contains("line 4 (toadforce_renderer=auto)"), "{warning}");
    assert!(warning.ends_with("one line renderer=auto"), "{warning}");
    let config = emulator("toadforce_renderer=opengl\n");
    assert!(config.warnings.iter().any(|w| deprecated(w) && w.ends_with("renderer=opengl")));
    // `renderer` alone has no warning.
    assert!(emulator("renderer=software\n").warnings.is_empty());
}

#[test]
fn a_later_renderer_line_wins_over_old_lines_and_the_other_way() {
    // A `renderer` line takes back what the old lines before it said.
    let text = "[emulator]\nvoodoo_renderer=opengl\ntoadforce_renderer=software\nrenderer=auto\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.errors.is_empty(), "{:?}", config.errors);
    assert_eq!(Settings::from_config(&config).renderer, Renderer::Auto);
    // An old line after it gives its card's value, the other card's from
    // `renderer`, and the two must agree. `renderer=auto` asks for each
    // card's default, as no line does: one old line after it gives its
    // own value.
    let get = |text: &str| renderer_of(&format!("[emulator]\n{text}")).0;
    assert_eq!(get("renderer=auto\nvoodoo_renderer=opengl\n"), Renderer::OpenGl);
    assert_eq!(get("renderer=auto\nvoodoo_renderer=software\n"), Renderer::Software);
    assert_eq!(get("renderer=auto\ntoadforce_renderer=software\n"), Renderer::Software);
    assert_eq!(get("renderer=opengl\ntoadforce_renderer=auto\n"), Renderer::OpenGl);
    // `auto` agrees with `software`, which keeps the 3dfx cards on the
    // processor (`Config::renderer`).
    assert_eq!(get("renderer=software\ntoadforce_renderer=auto\n"), Renderer::Software);
    let config = emulator("renderer=opengl\ntoadforce_renderer=software\n");
    let lines = ["line 2 (renderer=opengl)", "line 3 (toadforce_renderer=software)"];
    assert!(names_two_renderers(&config.errors, &lines), "{:?}", config.errors);
    let config = emulator("renderer=software\nvoodoo_renderer=opengl\n");
    let lines = ["line 3 (voodoo_renderer=opengl)", "line 2 (renderer=software)"];
    assert!(names_two_renderers(&config.errors, &lines), "{:?}", config.errors);
}

#[test]
fn a_configuration_file_that_asks_for_two_renderers_does_not_load() {
    let dir = scratch("two_renderers");
    let path = dir.join("rust-dos.conf");
    fs::write(&path, "[emulator]\nvoodoo_renderer=opengl\ntoadforce_renderer=software\n").unwrap();
    let error = load(Some(&path), &dir, None, None, None).unwrap_err();
    assert!(error.starts_with(&format!("{}: ", path.display())), "{error}");
    let lines = ["line 2 (voodoo_renderer=opengl)", "line 3 (toadforce_renderer=software)"];
    assert!(names_two_renderers(&[error], &lines));
    // Found without --config, too.
    let error = load(None, &dir, None, None, None).unwrap_err();
    assert!(error.contains("ask for two renderers"), "{error}");
    // The old lines that agree load, with the warning.
    fs::write(&path, "[emulator]\nvoodoo_renderer=software\ntoadforce_renderer=auto\n").unwrap();
    let config = load(Some(&path), &dir, None, None, None).unwrap();
    assert!(config.warnings.iter().any(|w| w.contains("deprecated")), "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config).renderer, Renderer::Auto);
}

#[test]
fn a_configuration_file_has_the_reg_file_beside_it() {
    let dir = scratch("config_reg");
    let path = dir.join("game.conf");
    fs::write(&path, "[emulator]\nbuiltin_windows=true\n").unwrap();
    let config = load(Some(&path), &dir, None, None, None).unwrap();
    assert_eq!(config.registry, None);
    let reg = "REGEDIT4\r\n\r\n[HKEY_LOCAL_MACHINE\\Software\\Game]\r\n\"CD\"=\"C:\\\\GAME\"\r\n";
    fs::write(dir.join("game.reg"), reg).unwrap();
    let config = load(Some(&path), &dir, None, None, None).unwrap();
    assert_eq!(config.registry.as_deref(), Some(reg));
    // Another configuration in the folder has none.
    fs::write(dir.join("other.conf"), "[emulator]\nbuiltin_windows=true\n").unwrap();
    let config = load(Some(&dir.join("other.conf")), &dir, None, None, None).unwrap();
    assert_eq!(config.registry, None);
    // One that is there but can't be read is a warning.
    fs::create_dir(dir.join("other.reg")).unwrap();
    let config = load(Some(&dir.join("other.conf")), &dir, None, None, None).unwrap();
    assert_eq!(config.registry, None);
    assert!(config.warnings.iter().any(|w| w.contains("other.reg")), "{:?}", config.warnings);
}

#[test]
fn a_game_profile_s_renderer_replaces_the_base_one() {
    let dir = scratch("profile_renderer");
    let base = |renderer| Settings { renderer, ..Settings::default() };
    let prepare = |base: &Settings, own: &str| {
        let text = format!("[emulator]\n{own}\n[autoexec]\nGAME.EXE\n");
        crate::games::prepare("game", base, &text, &dir, None)
    };
    let renderer = |base: &Settings, own: &str| prepare(base, own).unwrap().settings.renderer;
    let (auto, software, opengl) =
        (base(Renderer::Auto), base(Renderer::Software), base(Renderer::OpenGl));
    // The profile's old lines give its own value, which replaces the
    // base's for both cards, whatever the base's is: they are never put
    // together with the base's.
    for base in [&auto, &software, &opengl] {
        let name = base.renderer;
        assert_eq!(renderer(base, "voodoo_renderer=opengl"), Renderer::OpenGl, "{name:?}");
        assert_eq!(renderer(base, "voodoo_renderer=software"), Renderer::Software, "{name:?}");
        assert_eq!(renderer(base, "toadforce_renderer=software"), Renderer::Software, "{name:?}");
        assert_eq!(renderer(base, "toadforce_renderer=auto"), Renderer::Auto, "{name:?}");
        let pair = "voodoo_renderer=software\ntoadforce_renderer=opengl";
        assert_eq!(renderer(base, pair), Renderer::Auto, "{name:?}");
        // Its `renderer`, `auto` too, replaces the base's, and without a
        // line the base's stays.
        assert_eq!(renderer(base, "renderer=software"), Renderer::Software, "{name:?}");
        assert_eq!(renderer(base, "renderer=auto"), Renderer::Auto, "{name:?}");
        assert_eq!(renderer(base, "scale=2"), name);
    }
    // The warning names the profile's own value, the one the game draws
    // with.
    let warnings = prepare(&opengl, "toadforce_renderer=auto").unwrap().warnings;
    let named = |w: &String| {
        w.contains("line 2 (toadforce_renderer=auto)") && w.ends_with("one line renderer=auto")
    };
    assert!(warnings.iter().any(named), "{warnings:?}");

    // The profile's own lines asking for two renderers: the game doesn't
    // start, and the error names the profile and its lines.
    let error = match prepare(&auto, "voodoo_renderer=opengl\ntoadforce_renderer=software") {
        Err(error) => error,
        Ok(_) => panic!("the profile's lines ask for two renderers"),
    };
    assert!(error.starts_with("The profile game: "), "{error}");
    let lines = ["line 2 (voodoo_renderer=opengl)", "line 3 (toadforce_renderer=software)"];
    assert!(names_two_renderers(&[error], &lines));
}

#[test]
fn a_profile_over_a_base_file_with_old_lines_launches_with_its_own() {
    // A configuration file of an earlier rust-dos, the 3dfx cards on
    // OpenGL, under a profile that has them in software: the profile's
    // value, as main had it for the 3dfx cards.
    let dir = scratch("profile_over_old_lines");
    let path = dir.join("rust-dos.conf");
    fs::write(&path, "[emulator]\nvoodoo_renderer=opengl\ntoadforce_renderer=auto\n").unwrap();
    let base = Settings::from_config(&load(Some(&path), &dir, None, None, None).unwrap());
    assert_eq!(base.renderer, Renderer::OpenGl);
    let text = "[emulator]\nvoodoo_renderer=software\n[autoexec]\nGAME.EXE\n";
    let prepared = crate::games::prepare("game", &base, text, &dir, None).unwrap();
    assert_eq!(prepared.settings.renderer, Renderer::Software);
    assert_eq!(prepared.settings.voodoo_renderer(), crate::voodoo::Renderer::Software);
}

#[test]
fn a_profile_warns_of_settings_together_as_they_are_over_the_base() {
    let dir = scratch("profile_memsize");
    // The base's Pentium II takes 256 MB, which the profile's memsize
    // alone, with the default processor, would warn of.
    let base = Settings { cpu: Some(crate::cpu::CpuModel::PentiumII), ..Settings::default() };
    let text = "[emulator]\nmemsize=256\n[autoexec]\nGAME.EXE\n";
    let alone = parse(text, &dir, None);
    assert!(alone.warnings.iter().any(|w| w.starts_with("memsize")), "{:?}", alone.warnings);
    let prepared = crate::games::prepare("game", &base, text, &dir, None).unwrap();
    assert!(!prepared.warnings.iter().any(|w| w.contains("memsize")), "{:?}", prepared.warnings);
    // Over a processor that doesn't take it, the warning is there.
    let base = Settings { cpu: Some(crate::cpu::CpuModel::I486), ..Settings::default() };
    let prepared = crate::games::prepare("game", &base, text, &dir, None).unwrap();
    let warned = |w: &String| w.contains("memsize 256 MB");
    assert!(prepared.warnings.iter().any(warned), "{:?}", prepared.warnings);
}

#[test]
fn saving_a_file_with_the_old_renderer_lines_writes_renderer_in_their_place() {
    let settings = |text: &str| Settings::from_config(&parse(text, Path::new("/cfg"), None));
    let old_lines = |text: &str| text.lines().filter(|l| l.contains("_renderer")).count();
    // What the settings window of an earlier rust-dos saved: every
    // setting, both old lines among them.
    let original = "[emulator]\nmachine=svga\nvoodoo_renderer=opengl\nvoodoo_scale=2\n\
                    toadforce_renderer=auto\n";
    let file = settings(original);
    assert_eq!(file.renderer, Renderer::OpenGl);

    // Every setting saved, with another one changed: one `renderer` line,
    // where the last old line was, and the setting as it was.
    let changed = Settings { scale: 3, ..file.clone() };
    let all = complete_text(original, Path::new("/cfg"), &file, &changed, &[], None);
    assert_eq!(old_lines(&all), 0, "{all}");
    assert!(all.contains("voodoo_scale=2\nrenderer=opengl\n"), "{all}");
    assert_eq!(settings(&all).renderer, Renderer::OpenGl);
    assert_eq!(settings(&all).scale, 3);
    assert!(parse(&all, Path::new("/cfg"), None).warnings.is_empty());

    // The renderer changed in the window, every setting saved or only
    // what changed.
    let changed = Settings { renderer: Renderer::Software, ..file.clone() };
    for saved in [
        complete_text(original, Path::new("/cfg"), &file, &changed, &[], None),
        update_text(original, &file, &changed, &[], None),
    ] {
        assert_eq!(old_lines(&saved), 0, "{saved}");
        assert_eq!(saved.matches("renderer=").count(), 1, "{saved}");
        assert_eq!(settings(&saved).renderer, Renderer::Software, "{saved}");
    }

    // A game profile's own old line, with another change saved.
    let profile = "[emulator]\nvoodoo_renderer=opengl\n";
    let file = settings(profile);
    let changed = Settings { scale: 3, ..file.clone() };
    let saved = update_text(profile, &file, &changed, &[], None);
    assert_eq!(old_lines(&saved), 0, "{saved}");
    assert!(saved.contains("\nrenderer=opengl\n"), "{saved}");

    // A profile's lone old line over a base with another renderer: the
    // settings have the layers' value, and the line is saved with the
    // profile's own, so the base's isn't pinned into it.
    let profile = "[emulator]\ntoadforce_renderer=auto\n";
    let layered = Settings { renderer: Renderer::Auto, ..Settings::default() };
    let over_opengl = Settings { renderer: Renderer::OpenGl, ..layered.clone() };
    for file in [&layered, &over_opengl] {
        let changed = Settings { scale: 3, ..file.clone() };
        let saved = update_text(profile, file, &changed, &[], None);
        assert_eq!(old_lines(&saved), 0, "{saved}");
        assert!(saved.contains("\nrenderer=auto\n"), "{saved}");
    }
    // Picked in the window: the value picked.
    let changed = Settings { renderer: Renderer::Software, ..over_opengl.clone() };
    let saved = update_text(profile, &over_opengl, &changed, &[], None);
    assert_eq!(old_lines(&saved), 0, "{saved}");
    assert!(saved.contains("\nrenderer=software\n"), "{saved}");
}

#[test]
fn settings_write_renderer_and_not_the_old_names() {
    let settings = Settings { renderer: Renderer::OpenGl, ..Settings::default() };
    let written = update_text("", &Settings::default(), &settings, &[], None);
    assert!(written.contains("renderer=opengl"), "{written}");
    assert_eq!(written.matches("renderer").count(), 1, "{written}");
    let keys: Vec<_> = entries(&settings, None).into_iter().map(|(_, key, _)| key).collect();
    assert!(keys.contains(&"renderer"));
    assert!(!keys.iter().any(|k| RENDERER_OLD_NAMES.contains(k)));
}

#[test]
fn config_set_of_an_old_renderer_line_replaces_the_renderer() {
    let set = |settings: &Settings, lines: &[(&str, &str)]| {
        let entries: Vec<_> = lines
            .iter()
            .map(|(key, value)| ("emulator".to_string(), key.to_string(), value.to_string()))
            .collect();
        with_entries(settings, &entries, Path::new("/cfg"), None)
    };
    let deprecated = |warnings: &[String], value: &str| {
        let warning = format!("one line renderer={value}");
        warnings.iter().any(|w| w.contains("deprecated") && w.ends_with(&warning))
    };
    // A set line is a layer over the settings: its value replaces
    // theirs, with the deprecation warning that names it.
    let software = Settings { renderer: Renderer::Software, ..Settings::default() };
    let (new, warnings) = set(&software, &[("voodoo_renderer", "opengl")]);
    assert_eq!(new.renderer, Renderer::OpenGl);
    assert!(deprecated(&warnings, "opengl"), "{warnings:?}");
    let opengl = Settings { renderer: Renderer::OpenGl, ..Settings::default() };
    let (new, warnings) = set(&opengl, &[("toadforce_renderer", "software")]);
    assert_eq!(new.renderer, Renderer::Software);
    assert!(deprecated(&warnings, "software"), "{warnings:?}");
    assert!(!warnings.iter().any(|w| w.contains("two renderers")), "{warnings:?}");
    // Other settings leave the renderer.
    let (new, _) = set(&opengl, &[("scale", "2")]);
    assert_eq!(new.renderer, Renderer::OpenGl);
    // Set lines that ask for two renderers together aren't taken.
    let two = [("voodoo_renderer", "opengl"), ("toadforce_renderer", "software")];
    let (new, warnings) = set(&software, &two);
    assert_eq!(new.renderer, Renderer::Software);
    assert!(warnings.iter().any(|w| w.contains("two renderers")), "{warnings:?}");
}

/// Without its line taken out, the profile would keep the value it had
/// when the player left the setting to the configuration.
#[test]
fn a_profile_leaves_a_setting_to_the_configuration_again() {
    let home = None;
    let text = "# mine\n[emulator]\ncycles=10000\nvoodoo_renderer=opengl\nems=false\n\n\
                [autoexec]\nKEEN\n";
    let keys = [("emulator", "cycles"), ("emulator", "renderer")];
    assert_eq!(set_keys(text), [("emulator", "renderer"), keys[0], ("emulator", "ems")]);
    let base = Settings::from_config(&parse("[emulator]\ncycles=3000\n", Path::new("/"), home));
    let playing = crate::games::prepare("keen", &base, text, Path::new("/"), home).unwrap();
    let settings = with_keys_of(&playing.settings, &base, &keys, home);
    assert_eq!(settings.cycles, base.cycles);
    assert_eq!(settings.renderer, base.renderer);
    assert!(!settings.ems);
    let saved = update_profile(text, &playing.settings, &settings, &keys, home);
    assert_eq!(set_keys(&saved), [("emulator", "ems")], "{saved}");
    assert!(saved.starts_with("# mine\n") && saved.ends_with("[autoexec]\nKEEN\n"), "{saved}");
    // The next start follows a change to the configuration.
    let base = Settings::from_config(&parse("[emulator]\ncycles=7777\n", Path::new("/"), home));
    let again = crate::games::prepare("keen", &base, &saved, Path::new("/"), home).unwrap();
    assert_eq!(again.settings.cycles, base.cycles);
}

/// Reading a file leaves out a card on another's ports, which the
/// settings window only warns of: R on any row turned the card off.
#[test]
fn taking_a_setting_leaves_cards_that_clash_as_they_are() {
    let cycles = crate::timer::CpuSpeed::Fixed(10_000);
    let mut settings = Settings { cycles, ..Settings::default() };
    settings.sound.gus.enabled = true;
    settings.sound.gus.base = settings.sound.sb.base;
    settings.sound.adlibgold_installed = true;
    settings.sound.adlibgold.base = settings.sound.sb.base;
    let mut base = Settings::default();
    base.sound.gus.enabled = false;
    let new = with_keys_of(&settings, &base, &[("emulator", "cycles")], None);
    let mut expected = settings.clone();
    expected.cycles = base.cycles;
    assert_eq!(new, expected);
    // The cards' own settings are taken like any other.
    let keys = [("sound", "gus"), ("sound", "adlibgold")];
    let new = with_keys_of(&settings, &base, &keys, None);
    assert!(!new.sound.gus.enabled && !new.sound.adlibgold_installed);
}

/// A game's CONFIG -SET would otherwise leave the modem without the
/// configuration file's numbers.
#[test]
fn config_set_keeps_the_phonebook() {
    let file = parse("[phonebook]\n555-0199 = base.example\n", Path::new("/cfg"), None);
    let entries = [("emulator".to_string(), "scale".to_string(), "2".to_string())];
    let (new, _) = with_entries(&Settings::from_config(&file), &entries, Path::new("/cfg"), None);
    assert_eq!(new.scale, 2);
    let addresses: Vec<_> = new.serial.phonebook.iter().map(|e| e.address.as_str()).collect();
    assert_eq!(addresses, ["base.example:23"]);
}

#[test]
fn toadforce_scale_is_1_to_4_and_1_by_default() {
    let get = |text: &str| parse(text, Path::new("/cfg"), None);
    assert_eq!(Settings::from_config(&get("")).toadforce_scale, 1);
    let two = get("[emulator]\ntoadforce_scale=2\n");
    assert_eq!(Settings::from_config(&two).toadforce_scale, 2);
    for value in ["0", "5", "off"] {
        let config = get(&format!("[emulator]\ntoadforce_scale={value}\n"));
        assert_eq!(config.toadforce_scale, None, "{value}");
        let warned = |w: &String| w.contains("invalid toadforce_scale");
        assert!(config.warnings.iter().any(warned), "{value}");
    }
}

#[test]
fn toadforce_gamma_is_off_or_a_glide_gamma() {
    let get = |value: &str| {
        let text = format!("[emulator]\ntoadforce_gamma={}\n", value);
        parse(&text, Path::new("/cfg"), None)
    };
    assert_eq!(get("off").toadforce_gamma, Some(None));
    assert_eq!(get("OFF").toadforce_gamma, Some(None));
    assert_eq!(get("1.3").toadforce_gamma, Some(Some(1.3)));
    assert_eq!(get("2").toadforce_gamma, Some(Some(2.0)));
    for value in ["", "0", "2.5", "on", "-1"] {
        let config = get(value);
        assert_eq!(config.toadforce_gamma, None, "{value}");
        let warned = |w: &String| w.contains("invalid toadforce_gamma");
        assert!(config.warnings.iter().any(warned), "{value}");
    }
    let settings = Settings::from_config(&parse("", Path::new("/cfg"), None));
    assert_eq!(settings.toadforce_gamma, None);
}

#[test]
fn toadforce_identity_is_a_preset_or_the_cards_own() {
    use crate::win32::identity::ToadForceIdentity;
    let get = |value: &str| {
        let text = format!("[emulator]\ntoadforce_identity={}\n", value);
        parse(&text, Path::new("/cfg"), None)
    };
    assert_eq!(get("toadforce").toadforce_identity, Some(ToadForceIdentity::Own));
    assert_eq!(get("GeForce4_MX").toadforce_identity, Some(ToadForceIdentity::GeForce4Mx));
    for value in ["", "own", "geforce4", "radeon"] {
        let config = get(value);
        assert_eq!(config.toadforce_identity, None, "{value}");
        let warned = |w: &String| w.contains("invalid toadforce_identity");
        assert!(config.warnings.iter().any(warned), "{value}");
    }
    let settings = Settings::from_config(&parse("", Path::new("/cfg"), None));
    assert_eq!(settings.toadforce_identity, ToadForceIdentity::GeForce4Mx, "the default");
}

#[test]
fn toadforce_memory_is_one_of_the_cards_sizes() {
    let get = |value: &str| {
        let text = format!("[emulator]\ntoadforce_memory={}\n", value);
        parse(&text, Path::new("/cfg"), None)
    };
    for megabytes in [32, 64, 128] {
        let config = get(&megabytes.to_string());
        assert_eq!(config.toadforce_memory, Some(megabytes));
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    }
    // 4128 MB is 32 MB more than 32 bits of bytes hold.
    for value in ["0", "48", "256", "4128", "64MB"] {
        let config = get(value);
        assert_eq!(config.toadforce_memory, None, "{value}");
        let warned = |w: &String| w.contains("invalid toadforce_memory");
        assert!(config.warnings.iter().any(warned), "{value}");
    }
}

#[test]
fn a_toadforce_without_cpu_has_a_pentium_iii() {
    use crate::cpu::CpuModel;
    let settings = |text: &str| Settings::from_config(&parse(text, Path::new("/cfg"), None));
    let card = settings("[emulator]\nmachine=svga_toadforce\n");
    assert_eq!((card.cpu, card.cpu_model()), (None, CpuModel::PentiumIII));
    assert_eq!(card.cpu_model().auto_least(), 150_000);
    assert_eq!(card.cpu_lines(), ["[CONFIG] A Pentium III (the default with a ToadForce)"]);
    // Not written to the configuration, so it follows a later card.
    let text = update_text("", &Settings::default(), &card, &[], None);
    assert!(text.contains("machine=svga_toadforce") && !text.contains("cpu="), "{text}");
    let other = settings("");
    assert_eq!((other.cpu, other.cpu_model()), (None, CpuModel::I486));
    assert_eq!(other.cpu_lines(), ["[CONFIG] A 486 (the default)"]);

    // A set model wins, with a line where it is older than the card's
    // games expect, and none from a Pentium II on.
    let set = settings("[emulator]\nmachine=svga_toadforce\ncpu=486\n");
    assert_eq!((set.cpu, set.cpu_model()), (Some(CpuModel::I486), CpuModel::I486));
    assert_eq!(set.cpu_model().auto_least(), 0);
    let lines = set.cpu_lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].contains("expect a Pentium II or better"), "{lines:?}");
    assert!(lines[1].ends_with("without the cpu line the machine has a Pentium III"), "{lines:?}");
    let set = settings("[emulator]\nmachine=svga_toadforce\ncpu=pentium_ii\n");
    assert_eq!(set.cpu_model(), CpuModel::PentiumII);
    assert_eq!(set.cpu_lines(), ["[CONFIG] A Pentium II (cpu)"]);
    assert_eq!(settings("[emulator]\ncpu=386\n").cpu_lines().len(), 1);
}

#[test]
fn a_cpu_unset_for_a_toadforce_leaves_the_saved_file() {
    use crate::cpu::CpuModel;
    let settings = |text: &str| Settings::from_config(&parse(text, Path::new("/cfg"), None));
    // A file the settings window of an earlier rust-dos saved has
    // cpu=486. When the window unsets it on a change to a ToadForce, the
    // saved file's line says `default`, which is the card's.
    let original = "[emulator]\nmachine=svga\ncpu=486\n";
    let file = settings(original);
    assert!(!file.cpu_below_card());
    let changed = Settings { machine: Adapter::ToadForce, ..file.clone() };
    assert!(changed.cpu_below_card());
    let changed = Settings { cpu: None, ..changed };
    let text = complete_text(original, Path::new("/cfg"), &file, &changed, &[], None);
    assert!(text.contains("\ncpu=default\n") && !text.contains("cpu=486"), "{text}");
    assert_eq!(settings(&text).cpu_model(), CpuModel::PentiumIII);
}

#[test]
fn the_last_line_that_sets_the_upscaler_wins() {
    let read = |lines: &str| {
        let config = parse(&format!("[emulator]\n{lines}"), Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{lines}: {:?}", config.warnings);
        let settings = Settings::from_config(&config);
        (settings.upscaler, settings.shader)
    };
    use Upscaler::Xbrz;
    assert_eq!(read("upscaler=xbrz\nshader=crt\n"), (Xbrz, Shader::Crt));
    assert_eq!(read("shader=crt\nupscaler=XBRZ\n"), (Xbrz, Shader::Crt));
    // `shader=xbrz` sets the upscaler without a look, and a look after it
    // in the same text takes its place.
    assert_eq!(read("shader=xbrz\n"), (Xbrz, Shader::None));
    assert_eq!(read("shader=xbrz\nshader=crt\n"), (Upscaler::None, Shader::Crt));
    assert_eq!(read("shader=crt\nshader=xbrz\n"), (Xbrz, Shader::None));
    assert_eq!(read("shader=xbrz\nupscaler=none\n"), (Upscaler::None, Shader::None));
    assert_eq!(read("upscaler=none\nshader=xbrz\n"), (Xbrz, Shader::None));
    let invalid = parse("[emulator]\nupscaler=hq2x\n", Path::new("/cfg"), None);
    assert_eq!(invalid.upscaler(), None);
    assert!(invalid.warnings[0].contains("invalid upscaler 'hq2x' (none, xbrz or 2xsai)"));
}

#[test]
fn saving_a_file_with_shader_xbrz_writes_the_upscaler() {
    let original = "[emulator]\n# Smooth\nshader = xbrz\nscale=2\n";
    let file = Settings::from_config(&parse(original, Path::new("."), None));
    let crt = Settings { shader: Shader::Crt, ..file.clone() };
    let plain = Settings { upscaler: Upscaler::None, ..file.clone() };
    for changed in [&file, &crt, &plain] {
        for text in [
            update_text(original, &file, changed, &[], None),
            complete_text(original, Path::new("."), &file, changed, &[], None),
        ] {
            assert!(!text.contains("shader = xbrz"), "{text}");
            let saved = Settings::from_config(&parse(&text, Path::new("."), None));
            assert_eq!(
                (saved.upscaler, saved.shader),
                (changed.upscaler, changed.shader),
                "{text}"
            );
        }
    }
    let keys = set_keys(original);
    assert!(keys.contains(&("emulator", "upscaler")) && keys.contains(&("emulator", "shader")));
    // A file that doesn't use the old spelling keeps its lines.
    let own = "[emulator]\nshader=crt\n";
    let file = Settings::from_config(&parse(own, Path::new("."), None));
    assert_eq!(update_text(own, &file, &file, &[], None), own);
}

#[test]
fn version_check_never_is_off_for_good_and_saving_keeps_it() {
    use crate::version_check::Setting;
    let text = "[emulator]\nversion_check=never\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert_eq!(config.version_check, Some(Setting::Never));
    assert!(config.warnings.is_empty());
    let settings = Settings::from_config(&config);
    assert_eq!(settings.version_check, Setting::Never);
    assert!(!settings.version_check.is_on());
    // Saving another change, or every setting, leaves the line as it is.
    let mut changed = settings.clone();
    changed.scale = 3;
    assert!(update_text(text, &settings, &changed, &[], None).contains("version_check=never"));
    let all = complete_text(text, Path::new("/cfg"), &settings, &changed, &[], None);
    assert!(all.contains("version_check=never"));
    // Settings written out from scratch, as a game profile is layered
    // over them, say never too.
    let from_scratch = update_text("", &Settings::default(), &settings, &[], None);
    assert!(from_scratch.contains("version_check=never"));
    // A later line wins, as with every key.
    let twice = "[emulator]\nversion_check=never\nversion_check=true\n";
    let later = parse(twice, Path::new("/cfg"), None);
    assert_eq!(later.version_check, Some(Setting::On));
    let off = parse("[emulator]\nversion_check=false\n", Path::new("/cfg"), None);
    assert_eq!(off.version_check, Some(Setting::Off));
    let invalid = parse("[emulator]\nversion_check=maybe\n", Path::new("/cfg"), None);
    let warned = |w: &String| w.contains("invalid version_check") && w.contains("never");
    assert!(invalid.warnings.iter().any(warned));
}

/// `pause_in_settings` pauses on every page by default (`all`), and so
/// does `true`, which every file saved before `all` holds: F2 writes
/// each setting. `not_mixer_stats` keeps the Mixer and Stats pages
/// running, as `true` did, and `false` never pauses. Each is read back
/// as it was written.
#[test]
fn pause_in_settings_is_all_by_default_and_for_true() {
    use crate::config::PauseInSettings;
    assert_eq!(Settings::default().pause_in_settings, PauseInSettings::All);
    for (value, pause) in [
        ("all", PauseInSettings::All),
        ("ALL", PauseInSettings::All),
        ("true", PauseInSettings::All),
        ("on", PauseInSettings::All),
        ("not_mixer_stats", PauseInSettings::NotMixerOrStats),
        ("false", PauseInSettings::Never),
    ] {
        let text = format!("[emulator]\npause_in_settings={value}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert_eq!(config.pause_in_settings, Some(pause), "{value}");
        assert!(config.warnings.is_empty());
        let settings = Settings::from_config(&config);
        let written = update_text("", &Settings::default(), &settings, &[], None);
        let again = Settings::from_config(&parse(&written, Path::new("/cfg"), None));
        assert_eq!(again.pause_in_settings, pause, "{value} written as {written:?}");
    }
    let invalid = parse("[emulator]\npause_in_settings=some\n", Path::new("/cfg"), None);
    let warned =
        |w: &String| w.contains("invalid pause_in_settings") && w.contains("not_mixer_stats");
    assert!(invalid.warnings.iter().any(warned));
}

/// `priority` reads what it writes, and names its values for one it
/// doesn't know.
#[test]
fn priority_reads_back_each_value_and_warns_of_others() {
    use crate::priority::Priority;
    assert_eq!(Settings::default().priority, Priority::Auto);
    for (value, priority) in
        [("auto", Priority::Auto), ("Normal", Priority::Normal), ("above", Priority::Above)]
    {
        let config = parse(&format!("[emulator]\npriority={value}\n"), Path::new("/cfg"), None);
        assert_eq!(config.priority, Some(priority), "{value}");
        assert!(config.warnings.is_empty());
        let settings = Settings::from_config(&config);
        let written = update_text("", &Settings::default(), &settings, &[], None);
        let again = Settings::from_config(&parse(&written, Path::new("/cfg"), None));
        assert_eq!(again.priority, priority, "{value} written as {written:?}");
    }
    let invalid = parse("[emulator]\npriority=high\n", Path::new("/cfg"), None);
    let warned = |w: &String| w.contains("invalid priority 'high'") && w.contains("above");
    assert!(invalid.warnings.iter().any(warned));
}

#[test]
fn vr_settings_saved_before_auto_are_auto() {
    let old = parse("[vr]\nquality=high\nresolution=100\n", Path::new("/cfg"), None);
    assert_eq!((old.vr.quality, old.vr.resolution), (crate::vr::VrQuality::Auto, None));
    let set = parse("[vr]\nquality=low\nresolution=70\n", Path::new("/cfg"), None);
    assert_eq!((set.vr.quality, set.vr.resolution), (crate::vr::VrQuality::Low, Some(70)));
    let new = parse("[vr]\nquality=high\nresolution=100\nmsaa=auto\n", Path::new("/cfg"), None);
    assert_eq!((new.vr.quality, new.vr.resolution), (crate::vr::VrQuality::High, Some(100)));
}

#[test]
fn portable_user_dir() {
    let exe = scratch("portable");
    let profile = Some(PathBuf::from("/profile/rust-dos"));
    assert_eq!(user_dir_for(None, profile.clone()), profile);
    assert_eq!(user_dir_for(Some(&exe), profile.clone()), profile);
    fs::write(exe.join(FILE_NAME), "").unwrap();
    assert_eq!(user_dir_for(Some(&exe), profile), Some(exe.clone()));
    assert_eq!(user_dir_for(Some(&exe), None), Some(exe));
}

#[test]
fn locate_priority() {
    let base = scratch("locate");
    let cwd = base.join("work");
    let exe = base.join("bin");
    let default = base.join("home/rust-dos/rust-dos.conf");
    fs::create_dir_all(&cwd).unwrap();
    fs::create_dir_all(&exe).unwrap();
    fs::create_dir_all(default.parent().unwrap()).unwrap();
    fs::write(base.join("custom.conf"), "").unwrap();

    // Nothing yet: the default path is where the template goes
    assert_eq!(
        locate(None, &cwd, None, Some(default.clone())),
        Ok(Located::NotFound {
            default: Some(default.clone())
        })
    );

    fs::write(&default, "").unwrap();
    assert_eq!(
        locate(None, &cwd, None, Some(default.clone())),
        Ok(Located::Found(default.clone(), ConfigSource::UserDefault))
    );

    // A file next to the executable beats the per-user one
    fs::write(exe.join(FILE_NAME), "").unwrap();
    assert_eq!(
        locate(None, &cwd, Some(&exe), Some(default.clone())),
        Ok(Located::Found(exe.join(FILE_NAME), ConfigSource::ExeDir))
    );

    fs::write(cwd.join(FILE_NAME), "").unwrap();
    assert_eq!(
        locate(None, &cwd, Some(&exe), Some(default.clone())),
        Ok(Located::Found(
            cwd.join(FILE_NAME),
            ConfigSource::WorkingDir
        ))
    );

    // Started in the folder of one of the user's own files, it is that.
    assert_eq!(
        locate(None, &exe, Some(&exe), Some(default.clone())),
        Ok(Located::Found(exe.join(FILE_NAME), ConfigSource::ExeDir))
    );
    let home = default.parent().unwrap();
    assert_eq!(
        locate(None, home, None, Some(default.clone())),
        Ok(Located::Found(default.clone(), ConfigSource::UserDefault))
    );

    // Relative --config paths are taken from the working directory
    assert_eq!(
        locate(
            Some(Path::new("../custom.conf")),
            &cwd,
            None,
            Some(default.clone())
        ),
        Ok(Located::Found(
            cwd.join("../custom.conf"),
            ConfigSource::CommandLine
        ))
    );
    assert!(locate(Some(Path::new("missing.conf")), &cwd, None, Some(default)).is_err());
}

#[test]
fn parses_sections_drives_and_autoexec() {
    let text = "\u{FEFF}# comment\r\n\
        [Emulator]\r\n\
        scale = 3\r\n\
        cycles = 3000\r\n\
        \r\n\
        [DRIVES]\r\n\
        c = ~/dos\r\n\
        A: = floppy floppy -label disk1\r\n\
        D=\"My CD\" cdrom\r\n\
        E=C:\\Games\\Dos -ro\r\n\
        ; another comment\r\n\
        [autoexec]\r\n\
        @echo off\r\n\
        MOUNT F ~/x\r\n\
        # skipped\r\n\
        D:\r\n";
    let base = Path::new("/cfg");
    let home = Path::new("/home/u");
    let config = parse(text, base, Some(home));
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.scale, Some(3));
    assert_eq!(config.cycles, Some(CpuSpeed::Fixed(3000)));

    let c = config.drive(2).unwrap();
    assert_eq!(c.path, home.join("dos"));
    assert_eq!(c.opts.kind, DriveKind::HardDisk);
    let a = config.drive(0).unwrap();
    assert_eq!(a.path, base.join("floppy"));
    assert_eq!(a.opts.kind, DriveKind::Floppy);
    assert_eq!(a.opts.label.as_deref(), Some("disk1"));
    let d = config.drive(3).unwrap();
    assert_eq!(d.path, base.join("My CD"));
    assert_eq!(d.opts.kind, DriveKind::CdRom);
    let e = config.drive(4).unwrap();
    assert!(e.path.to_string_lossy().ends_with(r"C:\Games\Dos"));
    assert!(e.opts.read_only);

    assert_eq!(config.autoexec, ["@echo off", "MOUNT F ~/x", "D:"]);
}

#[test]
fn problems_become_warnings() {
    let text = "orphan=1\n\
        [emulator]\n\
        scale=0\n\
        colour=blue\n\
        [drives]\n\
        Z=/tmp\n\
        7=/tmp\n\
        D=/one\n\
        D=/two\n\
        E=/x zip\n\
        nonsense\n\
        [modem]\n\
        ignored=1\n";
    let config = parse(text, Path::new("/cfg"), None);
    let joined = config.warnings.join("\n");
    for expected in [
        "line 1: setting outside of a section",
        "line 3: invalid scale '0'",
        "line 4: unknown setting 'colour'",
        "line 6: drive Z: is reserved",
        "line 7: invalid drive letter '7'",
        "line 9: drive D: defined twice",
        "line 10: drive E: Unknown option 'zip'",
        "line 11: expected key=value",
        "line 12: unknown section [modem]",
    ] {
        assert!(
            joined.contains(expected),
            "missing '{}' in:\n{}",
            expected,
            joined
        );
    }
    assert_eq!(config.warnings.len(), 9, "{}", joined);
    assert_eq!(config.drive(3).unwrap().path, Path::new("/two"));
    assert_eq!(config.scale, None);
}

#[test]
fn sound_section() {
    let config = parse(
        "[sound]\nsbtype=sbpro2\nsbbase=240\nirq=5\ndma=3\nopl=opl2\nsoundfont=gm.sf2\ngus=false\n",
        Path::new("/cfg"),
        None,
    );
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let sb = config.sound.card().unwrap();
    assert_eq!((sb.model, sb.base, sb.irq, sb.dma8), (crate::sb::SbModel::SbPro2, 0x240, 5, 3));
    assert_eq!(config.sound.opl, Some(crate::opl::Chip::Opl2));
    assert_eq!(config.sound.soundfont.as_deref(), Some(Path::new("/cfg/gm.sf2")));
    assert_eq!(sb.blaster(), "A240 I5 D3 T4");

    let config = parse("[sound]\nsbtype=none\nirq=4\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.card(), None);
    assert!(config.warnings[0].contains("invalid irq '4'"));
}

/// `sbtype=gb` is a Game Blaster at `sbbase`, with its detection chip
/// and no Sound Blaster; `cms` fits the chips to an SB 2.0 only.
#[test]
fn game_blaster_and_cms_chips() {
    use crate::gameblaster::CmsConfig;
    let config = parse("[sound]\nsbtype=gb\nsbbase=230\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.sound.card(), None);
    assert_eq!(config.sound.cms_chips(), Some(CmsConfig { base: 0x230, detection: true }));
    assert_eq!(config.sound.sb_type_name(), "gb");
    // The Ultrasound can't share its ports.
    let text = "[sound]\nsbtype=gb\nsbbase=240\ngus=true\ngusbase=240\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.warnings[0].contains("Game Blaster"), "{:?}", config.warnings);
    assert!(config.sound.ultrasound().is_none());

    let config = parse("[sound]\nsbtype=sb2\ncms=true\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert!(config.sound.card().is_some());
    assert_eq!(config.sound.cms_chips(), Some(CmsConfig { base: 0x220, detection: false }));

    let config = parse("[sound]\nsbtype=sb2\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.cms_chips(), None);
    // The SB16 has no sockets for them.
    let config = parse("[sound]\nsbtype=sb16\ncms=true\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.cms_chips(), None);
    // A later sbtype replaces the Game Blaster.
    let config = parse("[sound]\nsbtype=gb\nsbtype=sbpro2\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.cms_chips(), None);
    assert!(config.sound.card().is_some());
}

#[test]
fn channel_2_can_start_with_its_gate_high() {
    assert!(!parse("[sound]
", Path::new("/cfg"), None).sound.pit2_gate_at_start);
    let config = parse("[sound]
pit2_gate_at_start=true
", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert!(config.sound.pit2_gate_at_start);
    let config = parse("[sound]
pit2_gate_at_start=maybe
", Path::new("/cfg"), None);
    assert!(!config.sound.pit2_gate_at_start);
    assert!(config.warnings[0].contains("pit2_gate_at_start"), "{:?}", config.warnings);
}

#[test]
fn the_known_good_notice_is_on_unless_a_profile_turns_it_off() {
    let base = Settings::from_config(&parse("", Path::new("/cfg"), None));
    assert!(base.known_good_notice);
    let profile = "[game]\nname=X\n[emulator]\nknown_good_notice=false\n[autoexec]\nX\n";
    let prepared = crate::games::prepare("x", &base, profile, Path::new("/"), None).unwrap();
    assert!(!prepared.settings.known_good_notice);
}

#[test]
fn game_fixes_are_on_unless_turned_off() {
    let settings = Settings::from_config(&parse("[emulator]\n", Path::new("/cfg"), None));
    assert!(settings.game_fixes);
    assert!(settings.game_fixes_off.is_empty());
    let config = parse(
        "[emulator]\ngame_fixes=false\ngame_fixes_off=Jukebox-SB-Mix, microprose-player\n",
        Path::new("/cfg"),
        None,
    );
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let settings = Settings::from_config(&config);
    assert!(!settings.game_fixes);
    assert_eq!(settings.game_fixes_off, ["jukebox-sb-mix", "microprose-player"]);
    // A name no fix has stops the configuration from loading, with the
    // setting and the name in the error.
    // A name that a fix had before still means it.
    let config = parse("[emulator]\ngame_fixes_off=mia-skipped-film-sa\n", Path::new("/cfg"), None);
    assert!(config.errors.is_empty(), "{:?}", config.errors);

    let config = parse("[emulator]\ngame_fixes_off=no-such-fix\n", Path::new("/cfg"), None);
    assert_eq!(config.errors, ["line 2: game_fixes_off: no game fix is called 'no-such-fix'"]);
}

#[test]
fn a_game_fixes_list_allows_only_its_fixes() {
    let settings = Settings::from_config(&parse("[emulator]\n", Path::new("/cfg"), None));
    assert_eq!(settings.game_fixes_only, None);
    let config = parse(
        "[emulator]\ngame_fixes=NFL-Football-Win31-Ticks, whales-voyage-vesa-intro\n",
        Path::new("/cfg"),
        None,
    );
    assert!(config.errors.is_empty() && config.warnings.is_empty(), "{:?}", config.errors);
    let settings = Settings::from_config(&config);
    assert!(settings.game_fixes);
    let listed = ["nfl-football-win31-ticks", "whales-voyage-vesa-intro"];
    assert_eq!(settings.game_fixes_only.as_deref(), Some(&listed.map(String::from)[..]));
    // `none`: a list without a fix.
    let config = parse("[emulator]\ngame_fixes=None\n", Path::new("/cfg"), None);
    assert!(config.errors.is_empty() && config.warnings.is_empty(), "{:?}", config.errors);
    let settings = Settings::from_config(&config);
    assert!(settings.game_fixes);
    assert_eq!(settings.game_fixes_only, Some(Vec::new()));
    // The last line wins whole: `true` after a list allows every fix.
    let text = "[emulator]\ngame_fixes=none\ngame_fixes=true\n";
    assert_eq!(Settings::from_config(&parse(text, Path::new("/cfg"), None)).game_fixes_only, None);
    // A value that names no fix is no list: a warning, and every fix, as
    // without the line. Only `none` allows no fix. (An empty value is the
    // default, `default_word`.)
    for value in [",", "\"\""] {
        let text = format!("[emulator]\ngame_fixes={value}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert!(config.errors.is_empty(), "{value}: {:?}", config.errors);
        assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert!(settings.game_fixes);
        assert_eq!(settings.game_fixes_only, None, "{value}");
    }
    // An unknown name is an error that names the setting and the fix.
    let config = parse(
        "[emulator]\ngame_fixes=whales-voyage-vesa-intro,nfl-football-ticks\n",
        Path::new("/cfg"),
        None,
    );
    assert_eq!(config.errors, ["line 2: game_fixes: no game fix is called 'nfl-football-ticks'"]);
}

#[test]
fn a_game_fixes_list_is_saved_as_a_list() {
    for (only, line) in [
        (Some(vec!["nfl-football-win31-ticks".to_string()]), "game_fixes=nfl-football-win31-ticks"),
        (Some(Vec::new()), "game_fixes=none"),
        (None, ""),
    ] {
        let settings = Settings { game_fixes_only: only.clone(), ..Settings::default() };
        let text = crate::config::update_text("", &Settings::default(), &settings, &[], None);
        let lines = || text.lines().map(|l| l.replace(' ', ""));
        match line {
            "" => assert!(!lines().any(|l| l.starts_with("game_fixes=")), "{text}"),
            _ => assert!(lines().any(|l| l == line), "{line}\n{text}"),
        }
        let again = Settings::from_config(&parse(&text, Path::new("/cfg"), None));
        assert_eq!(again.game_fixes_only, only);
    }
}

#[test]
fn a_dac_on_the_parallel_port() {
    let config = parse("[sound]\nlpt_dac=Disney\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.sound.lpt_dac, LptDacType::Disney);
    let config = parse("[sound]\nlpt_dac=ston1\n", Path::new("/cfg"), None);
    assert_eq!((config.sound.lpt_dac, config.warnings.len()), (LptDacType::None, 1));
}

#[test]
fn ultrasound_settings() {
    let config = parse(
        "[sound]\ngusbase=260\ngusirq=11\ngusdma=6\nultradir=D:\\GUS\nmidisynth=gus\n",
        Path::new("/cfg"),
        None,
    );
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let gus = config.sound.ultrasound().unwrap();
    assert_eq!((gus.base, gus.irq, gus.dma, gus.ultradir().as_str()), (0x260, 11, 6, "D:\\GUS"));
    assert_eq!(gus.ultrasnd(), "260,6,6,11,11");
    assert!(!gus.builtin());
    assert_eq!(config.sound.midisynth, MidiSynth::Gus);

    let config = parse("[sound]\ngus=off\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.ultrasound(), None);

    let config = parse(
        "[sound]\ngusbase=230\ngusirq=4\ngusdma=2\nmidisynth=mt64\ngusdrive=Z\n",
        Path::new("/cfg"),
        None,
    );
    assert_eq!(config.warnings.len(), 5, "{:?}", config.warnings);
    assert_eq!(config.sound.ultrasound(), Some(crate::gus::GusConfig::default()));
}

#[test]
fn mt32_and_host_midi_settings() {
    let text = "[sound]\nmidisynth=mt32\nmt32roms=~/roms\nmt32model=CM-32L\nmt32lib=lib/libmt32emu.so\n";
    let config = parse(text, Path::new("/cfg"), Some(Path::new("/home/u")));
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let sound = &config.sound;
    assert_eq!(sound.midisynth, MidiSynth::Mt32);
    assert_eq!(sound.mt32roms.as_deref(), Some(Path::new("/home/u/roms")));
    assert_eq!(sound.mt32model, Mt32Model::Cm32l);
    assert_eq!(sound.mt32lib.as_deref(), Some(Path::new("/cfg/lib/libmt32emu.so")));

    let config = parse("[sound]\nmidisynth=host\nmidiport=UM-ONE\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!((config.sound.midisynth, config.sound.midiport.as_str()), (MidiSynth::Host, "UM-ONE"));

    let config = parse("[sound]\nmt32model=sc55\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
    assert_eq!(config.sound.mt32model, Mt32Model::Auto);
}

#[test]
fn sound_canvas_settings() {
    let text = "[sound]\nmidisynth=SoundCanvas\nsc55roms=~/sc55\nsc55model=MK1-v1.21\n";
    let config = parse(text, Path::new("/cfg"), Some(Path::new("/home/u")));
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let sound = &config.sound;
    assert_eq!(sound.midisynth, MidiSynth::Sc55);
    assert_eq!(sound.sc55roms.as_deref(), Some(Path::new("/home/u/sc55")));
    assert_eq!(sound.sc55model, "mk1-v1.21");

    let config = parse("[sound]\nsc55model=jv880\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
    assert_eq!(config.sound.sc55model, "auto");
}

#[test]
fn the_builtin_ultrasound_drive() {
    // X:, where ULTRADIR points unless it is set.
    let gus = parse("", Path::new("/cfg"), None).sound.gus;
    assert_eq!((gus.drive, gus.ultradir().as_str(), gus.builtin()), (Some(23), "X:\\ULTRASND", true));
    let gus = parse("[sound]\ngusdrive=u:\n", Path::new("/cfg"), None).sound.gus;
    assert_eq!((gus.drive, gus.ultradir().as_str()), (Some(20), "U:\\ULTRASND"));
    let gus = parse("[sound]\ngusdrive=none\n", Path::new("/cfg"), None).sound.gus;
    assert_eq!((gus.drive, gus.ultradir().as_str(), gus.builtin()), (None, "C:\\ULTRASND", false));
    let gus = parse("[sound]\nultradir=D:\\GUS\n", Path::new("/cfg"), None).sound.gus;
    assert_eq!((gus.drive, gus.ultradir().as_str(), gus.builtin()), (Some(23), "D:\\GUS", false));

    for bad in ["C", "Z", "A:", "XY", ""] {
        let config = parse(&format!("[sound]\ngusdrive={}\n", bad), Path::new("/cfg"), None);
        assert_eq!(config.warnings.len(), 1, "{}: {:?}", bad, config.warnings);
        assert_eq!(config.sound.gus.drive, Some(23));
    }

    // A drive of the user's own on X: wins.
    let config = parse("[sound]\n[drives]\nX=/games\n", Path::new("/cfg"), None);
    assert!(config.warnings[0].contains("gusdrive X:"), "{:?}", config.warnings);
    assert_eq!(config.sound.gus.ultradir(), "C:\\ULTRASND");
    let config = parse("[sound]\ngus=false\n[drives]\nX=/games\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
}

#[test]
fn ultrasound_conflicts_with_the_sound_blaster() {
    let config = parse("[sound]\ngusbase=220\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.ultrasound(), None);
    assert!(config.warnings[0].contains("gusbase 220"), "{:?}", config.warnings);

    let config = parse("[sound]\ngusirq=7\ngusdma=1\n", Path::new("/cfg"), None);
    assert!(config.sound.ultrasound().is_some());
    assert_eq!(config.warnings.len(), 2, "{:?}", config.warnings);

    // Without a Sound Blaster, 220h is free.
    let config = parse("[sound]\nsbtype=none\ngusbase=220\n", Path::new("/cfg"), None);
    assert_eq!(config.sound.ultrasound().map(|g| g.base), Some(0x220));
}

#[test]
fn memsize_range() {
    let config = parse("[emulator]\nmemsize=32\n", Path::new("/cfg"), None);
    assert_eq!(config.memsize, Some(32));
    let config = parse("[emulator]\nmemsize=1024\n", Path::new("/cfg"), None);
    assert_eq!(config.memsize, None);
    assert!(config.warnings[0].contains("invalid memsize '1024'"));
}

#[test]
fn memsize_goes_as_far_as_the_cpu_takes() {
    let config = parse("[emulator]\ncpu=pentium_mmx\nmemsize=512\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config).memsize, Some(512));
    let config = parse("[emulator]\ncpu=pentium\nmemsize=512\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings, ["memsize 512 MB is more than a Pentium takes: 256 MB"]);
    assert_eq!(Settings::from_config(&config).memsize, Some(256));
    // Without a cpu, the default 486's.
    let config = parse("[emulator]\nmemsize=256\n", Path::new("/cfg"), None);
    assert_eq!(Settings::from_config(&config).memsize, Some(128));
    let config = parse("[emulator]\ncpu=386\nmemsize=128\n", Path::new("/cfg"), None);
    assert_eq!(Settings::from_config(&config).memsize, Some(64));
}

#[test]
fn a_game_section_names_the_profile() {
    let config = parse("[game]\nname = Commander Keen 4\n[autoexec]\nKEEN4E\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.game_name.as_deref(), Some("Commander Keen 4"));
    let config = parse("[game]\nname=\ngenre=platform\n", Path::new("/cfg"), None);
    assert_eq!((config.game_name, config.warnings.len()), (None, 2));
    // What the almanac is told of the game.
    let text = "[game]\nyear=1991\npublisher=Apogee\nnotes=Fine\nuuid=0F8FAD5B-D9CB-469F-A165-70867728950E\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.game_year, Some(1991));
    assert_eq!(config.game_publisher.as_deref(), Some("Apogee"));
    assert_eq!(config.game_notes.as_deref(), Some("Fine"));
    assert_eq!(
        config.game_uuid.as_deref(),
        Some("0f8fad5b-d9cb-469f-a165-70867728950e")
    );
    let config = parse("[game]\noverlay=true\nmanual=a.pdf\nmanual=b.png|Map\n", Path::new("/cfg"), None);
    assert!(config.game_overlay && config.warnings.is_empty());
    assert_eq!(config.game_manuals, ["a.pdf", "b.png|Map"]);
}

#[test]
fn memory_settings() {
    let config = parse("[emulator]\nems=off\nUMB=no\ndpmi=false\n", Path::new("/cfg"), None);
    assert_eq!((config.ems, config.umb, config.dpmi), (Some(false), Some(false), Some(false)));
    let settings = Settings::from_config(&config);
    assert!(!settings.ems && !settings.umb && !settings.dpmi);
    let settings = Settings::from_config(&parse("", Path::new("/cfg"), None));
    assert!(settings.ems && settings.umb && settings.dpmi);
    let config = parse("[emulator]\nems=lots\n", Path::new("/cfg"), None);
    assert_eq!((config.ems, config.warnings.len()), (None, 1));
}

#[test]
fn dos_versions() {
    let version = |s: &str| DosVersion::parse(s).map(DosVersion::name);
    assert_eq!(version("5"), Some("5.00".to_string()));
    assert_eq!(version("5.0"), Some("5.00".to_string()));
    assert_eq!(version("7.1"), Some("7.10".to_string()));
    assert_eq!(version("7.10"), Some("7.10".to_string()));
    assert_eq!(version(" 6.22 "), Some("6.22".to_string()));
    for bad in ["", "1.0", "10", "7.", "7.100", "7.x", "seven"] {
        assert_eq!(version(bad), None, "{}", bad);
    }
    assert!(DosVersion::new(7, 10).at_least(7, 0) && !DosVersion::new(6, 22).at_least(7, 0));
    let config = parse("[emulator]\ndos_version=7.1\n", Path::new("/cfg"), None);
    assert_eq!(Settings::from_config(&config).dos_version, DosVersion::new(7, 10));
    assert_eq!(Settings::from_config(&parse("", Path::new("/cfg"), None)).dos_version, DosVersion::new(5, 0));
    let config = parse("[emulator]\ndos_version=12\n", Path::new("/cfg"), None);
    assert_eq!((config.dos_version, config.warnings.len()), (None, 1));
}

#[test]
fn cpu_model() {
    let config = parse("[emulator]\ncpu=386\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, Some(crate::cpu::CpuModel::I386));
    let config = parse("[emulator]\ncpu=Pentium\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, Some(crate::cpu::CpuModel::Pentium));
    let config = parse("[emulator]\ncpu=pentium_pro\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, Some(crate::cpu::CpuModel::PentiumPro));
    let config = parse("[emulator]\ncpu=pentium_ii\nmemsize=512\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, Some(crate::cpu::CpuModel::PentiumII));
    let config = parse("[emulator]\ncpu=pentium_iii\nmemsize=512\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, Some(crate::cpu::CpuModel::PentiumIII));
    assert!(config.warnings.is_empty());
    assert_eq!(Settings::from_config(&config).memsize, Some(512));
    let config = parse("[emulator]\ncpu=K6-2\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, Some(crate::cpu::CpuModel::K6_2));
    let config = parse("[emulator]\ncpu=8086\n", Path::new("/cfg"), None);
    assert_eq!(config.cpu, None);
    assert!(config.warnings[0].contains("invalid cpu '8086'"));
}

#[test]
fn cycles_accepts_max_and_rejects_nonsense() {
    let config = parse("[emulator]\ncycles=Max\n", Path::new("/cfg"), None);
    assert_eq!(config.cycles, Some(CpuSpeed::Max));

    let config = parse("[emulator]\ncycles=fast\n", Path::new("/cfg"), None);
    assert_eq!(config.cycles, None);
    assert_eq!(config.warnings.len(), 1);
    assert!(config.warnings[0].starts_with("line 2: invalid cycles 'fast'"));
}

#[test]
fn core_takes_auto_dynamic_or_normal() {
    let config = parse("[emulator]\ncore=Dynamic\n", Path::new("/cfg"), None);
    assert_eq!(config.core, Some(CoreMode::Dynamic));
    assert_eq!(Settings::from_config(&config).core, CoreMode::Dynamic);
    assert_eq!(Settings::default().core, CoreMode::Auto);

    let config = parse("[emulator]\ncore=fast\n", Path::new("/cfg"), None);
    assert_eq!(config.core, None);
    assert!(config.warnings[0].starts_with("line 2: invalid core 'fast'"), "{:?}", config.warnings);
}

#[test]
fn fpu_takes_exact_or_fast() {
    let config = parse("[emulator]\nfpu=Fast\n", Path::new("/cfg"), None);
    assert_eq!(config.fpu_fast, Some(true));
    assert!(Settings::from_config(&config).fpu_fast);
    assert!(!Settings::default().fpu_fast);

    let config = parse("[emulator]\nfpu=sloppy\n", Path::new("/cfg"), None);
    assert_eq!(config.fpu_fast, None);
    assert!(config.warnings[0].starts_with("line 2: invalid fpu 'sloppy'"), "{:?}", config.warnings);
}

#[test]
fn template_is_all_comments() {
    let config = parse(TEMPLATE, Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert!(config.drives.is_empty());
    assert!(config.autoexec.is_empty());
    assert_eq!(config.scale, None);
    assert_eq!((config.cycles, config.core, config.fpu_fast), (None, None, None));
    assert_eq!((config.ems, config.umb), (None, None));
    assert_eq!((config.fullscreen, config.aspect, config.filter), (None, None, None));
    assert_eq!(config.vrr, None);
    assert_eq!((config.shader, config.monochrome, config.machine), (None, None, None));
    assert_eq!(config.sound, SoundConfig::default());
    assert_eq!(config.mixer, MixerSettings::default());
    assert_eq!(config.joystick, JoystickSettings::default());
}

#[test]
fn display_settings() {
    for (value, scale) in [("Auto", Some(0)), ("3", Some(3)), ("5", None)] {
        let config = parse(&format!("[emulator]\nui_scale={value}\n"), Path::new("/cfg"), None);
        assert_eq!(config.ui_scale, scale);
    }
    let text = "[emulator]\nfullscreen=yes\naspect=5:4\nvrr=on\nfilter=Linear\nshader=CRT\nmonochrome=Amber\ncrt_curvature=0\nCRT_Glow=45%\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!((config.fullscreen, config.aspect, config.filter), (Some(true), Some(AspectRatio::FiveFour), Some(Filter::Linear)));
    assert_eq!(config.vrr, Some(true));
    assert_eq!((config.shader, config.monochrome), (Some(Shader::Crt), Some(Monochrome::Amber)));
    assert_eq!(Settings::from_config(&config).crt, CrtSettings { curvature: 0, glow: 45 });
    for (name, ratio) in [
        ("none", AspectRatio::None), ("4:3", AspectRatio::FourThree), ("5:4", AspectRatio::FiveFour),
        ("16:10", AspectRatio::SixteenTen), ("16:9", AspectRatio::SixteenNine), ("true", AspectRatio::FourThree),
        ("false", AspectRatio::None), ("yes", AspectRatio::FourThree), ("0", AspectRatio::None),
    ] {
        let config = parse(&format!("[emulator]\naspect={}\n", name), Path::new("/cfg"), None);
        assert_eq!(config.aspect, Some(ratio));
    }
    // `nearest`, which every file saved before `sharp` has, reads as it.
    let filters = [
        ("sharp", Filter::Sharp),
        ("Nearest", Filter::Sharp),
        ("hard", Filter::Hard),
        ("linear", Filter::Linear),
    ];
    for (name, filter) in filters {
        let config = parse(&format!("[emulator]\nfilter={}\n", name), Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.filter, Some(filter));
    }
    assert_eq!((Settings::default().filter, Filter::Sharp.name()), (Filter::Sharp, "sharp"));
    let text = "[emulator]\nfullscreen=maybe\nvrr=sometimes\nfilter=blur\nshader=bent\nmonochrome=blue\ncrt_curvature=200\ncrt_glow=lots\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 7, "{:?}", config.warnings);
    assert!(config.warnings[1].contains("invalid vrr 'sometimes'"), "{:?}", config.warnings);
    assert!(config.warnings[6].contains("invalid crt_glow 'lots' (0 to 100)"), "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config), Settings::default());
}

#[test]
fn machine_settings() {
    let config = parse("[emulator]\nmachine=VGAonly\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.machine, Some(Adapter::Vga));
    assert_eq!(parse("[emulator]\nmachine=svga_s3\n", Path::new("/cfg"), None).machine, Some(Adapter::S3));
    assert_eq!(parse("[emulator]\nmachine=svga_et4000\n", Path::new("/cfg"), None).machine, Some(Adapter::Et4000));
    assert_eq!(parse("[emulator]\nmachine=svga_paradise\n", Path::new("/cfg"), None).machine, Some(Adapter::Svga));
    assert_eq!(parse("[emulator]\nmachine=PCjr\n", Path::new("/cfg"), None).machine, Some(Adapter::Pcjr));
    assert_eq!(parse("[emulator]\nmachine=tandy\n", Path::new("/cfg"), None).machine, Some(Adapter::Tandy));
    let config = parse("[emulator]\nmachine=mcga\n", Path::new("/cfg"), None);
    assert_eq!((config.machine, config.warnings.len()), (None, 1));
}

#[test]
fn composite_settings() {
    let config = parse("[emulator]\ncomposite=on\ncomposite_era=NEW\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let settings = Settings::from_config(&config);
    assert_eq!(settings.composite, CompositeSettings { mode: CompositeMode::On, era: CompositeEra::New });
    let config = parse("[emulator]\ncomposite=rgb\ncomposite_era=1985\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 2, "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config).composite, CompositeSettings::default());
}

/// Start with a non-default so even the default has to be written
/// when it comes around. Compare both directions with the spelling
/// a user puts in the file.
fn check_choices<T: std::fmt::Debug + PartialEq>(
    section: &str,
    key: &str,
    choices: &[(&str, T)],
    value: impl Fn(&Settings) -> T,
) {
    let mut before = Settings::default();
    for (name, expected) in choices {
        let line = format!("{key}={name}");
        let text = format!("[{section}]\n{line}\n");
        let config = parse(&text, Path::new("."), None);
        assert!(config.warnings.is_empty(), "{line}: {:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert_eq!(&value(&settings), expected, "{line}");
        let saved = update_text("", &before, &settings, &[], None);
        assert!(
            saved.lines().any(|s| s == line),
            "missing {line} in {saved}"
        );
        let reread = parse(&saved, Path::new("."), None);
        assert!(reread.warnings.is_empty(), "{saved}: {:?}", reread.warnings);
        assert_eq!(&value(&Settings::from_config(&reread)), expected, "{saved}");
        before = settings;
    }
}

#[test]
fn picture_and_startup_choices_keep_their_configuration_names() {
    use crate::post::PostMode;

    check_choices(
        "emulator",
        "shader",
        &[
            ("scanlines", Shader::Scanlines),
            ("aperture", Shader::Aperture),
            ("crt", Shader::Crt),
            ("none", Shader::None),
        ],
        |s| s.shader,
    );
    check_choices(
        "emulator",
        "upscaler",
        &[("xbrz", Upscaler::Xbrz), ("2xsai", Upscaler::Sai), ("none", Upscaler::None)],
        |s| s.upscaler,
    );
    check_choices(
        "emulator",
        "monochrome",
        &[
            ("white", Monochrome::White),
            ("amber", Monochrome::Amber),
            ("green", Monochrome::Green),
            ("off", Monochrome::Off),
        ],
        |s| s.monochrome,
    );
    check_choices(
        "emulator",
        "post",
        &[
            ("quick", PostMode::Quick),
            ("full", PostMode::Full),
            ("off", PostMode::Off),
        ],
        |s| s.post,
    );
}

#[test]
fn joystick_and_parallel_port_choices_keep_their_configuration_names() {
    check_choices(
        "joystick",
        "joysticktype",
        &[
            ("4axis", JoystickType::FourAxis),
            ("2axis", JoystickType::TwoAxis),
            ("mouse", JoystickType::Mouse),
            ("none", JoystickType::None),
            ("auto", JoystickType::Auto),
        ],
        |s| s.joystick.kind,
    );
    check_choices(
        "sound",
        "lpt_dac",
        &[
            ("disney", LptDacType::Disney),
            ("covox", LptDacType::Covox),
            ("none", LptDacType::None),
        ],
        |s| s.sound.lpt_dac,
    );
}

#[test]
fn mixer_effects_keep_their_configuration_names() {
    check_choices(
        "mixer",
        "reverb",
        &[
            ("tiny", ReverbPreset::Tiny),
            ("small", ReverbPreset::Small),
            ("medium", ReverbPreset::Medium),
            ("large", ReverbPreset::Large),
            ("huge", ReverbPreset::Huge),
            ("off", ReverbPreset::Off),
        ],
        |s| s.mixer.reverb,
    );
    check_choices(
        "mixer",
        "chorus",
        &[
            ("light", ChorusPreset::Light),
            ("normal", ChorusPreset::Normal),
            ("strong", ChorusPreset::Strong),
            ("off", ChorusPreset::Off),
        ],
        |s| s.mixer.chorus,
    );
    check_choices(
        "mixer",
        "sb_filter",
        &[("off", SbFilter::Off), ("auto", SbFilter::Auto)],
        |s| s.mixer.sb_filter,
    );
}

#[test]
fn mixer_keys_control_distinct_channels() {
    let text = "[mixer]\nmaster=1\nspeaker=2\nsb=3\nfm=4\ngus=5\nmidi=6\ncdaudio=7\n\
                disknoise=8\nlptdac=9\ntandy=10\nawe32=11\nmonitor=12\nmodem=13\n\
                windows=14\nadlibgold=15\ncms=16\nreelmagic=17\n";
    let config = parse(text, Path::new("."), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let settings = Settings::from_config(&config);
    let saved = update_text("", &Settings::default(), &settings, &[], None);
    for line in text.lines() {
        assert!(
            saved.lines().any(|s| s == line),
            "missing {line} in {saved}"
        );
    }
    for (channel, level) in [
        (Channel::Master, 1),
        (Channel::Speaker, 2),
        (Channel::Sb, 3),
        (Channel::Fm, 4),
        (Channel::Gus, 5),
        (Channel::Midi, 6),
        (Channel::CdAudio, 7),
        (Channel::DiskNoise, 8),
        (Channel::LptDac, 9),
        (Channel::Tandy, 10),
        (Channel::Awe, 11),
        (Channel::Monitor, 12),
        (Channel::Modem, 13),
        (Channel::Windows, 14),
        (Channel::AdlibGold, 15),
        (Channel::Cms, 16),
        (Channel::ReelMagic, 17),
    ] {
        assert_eq!(settings.mixer.level(channel), level, "{channel:?}");
    }
}

#[test]
fn mixer_settings() {
    let text = "[mixer]\nmaster=80\nFM = 150%\ncdaudio=0\nsb=300\nbass=10\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 2, "{:?}", config.warnings);
    assert!(config.warnings[0].starts_with("line 5: sb: invalid volume '300'"), "{:?}", config.warnings);
    assert!(config.warnings[1].starts_with("line 6: unknown setting 'bass'"), "{:?}", config.warnings);
    let mixer = Settings::from_config(&config).mixer;
    let levels = Channel::ALL.map(|channel| mixer.level(channel));
    assert_eq!(levels, [80, 100, 100, 150, 100, 100, 0, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100]);
    assert!(mixer.speaker_filter && mixer.sb_coupling);
    assert_eq!((mixer.sb_filter, mixer.reverb, mixer.chorus), (SbFilter::Auto, ReverbPreset::Off, ChorusPreset::Off));

    assert_eq!((mixer.reverb_mix, mixer.chorus_mix), (50, 50));

    let text = "[mixer]\nspeaker_filter=off\nsb_filter=OFF\nsb_coupling=off\nreverb=Large\nchorus=light\nreverb_mix=80%\nChorus_Mix=0\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let mixer = config.mixer;
    assert!(!mixer.speaker_filter && !mixer.sb_coupling);
    assert_eq!((mixer.sb_filter, mixer.reverb, mixer.chorus), (SbFilter::Off, ReverbPreset::Large, ChorusPreset::Light));
    assert_eq!((mixer.reverb_mix, mixer.chorus_mix), (80, 0));
    let text = "[mixer]\nspeaker_filter=maybe\nsb_filter=sb1\nreverb=hall\nchorus=heavy\nreverb_mix=150\nchorus_mix=wet\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 6, "{:?}", config.warnings);
    assert!(config.warnings[4].contains("reverb_mix: invalid mix '150' (0 to 100)"), "{:?}", config.warnings);
}

#[test]
fn joystick_settings() {
    let text = "[Joystick]\njoysticktype=4AXIS\ndeadzone=25%\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.joystick, JoystickSettings { kind: JoystickType::FourAxis, deadzone: 25, ..Default::default() });
    let text = "[joystick]\njoysticktype=fcs\ndeadzone=95\ntimed=false\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 3, "{:?}", config.warnings);
    assert_eq!(config.joystick, JoystickSettings::default());
    let text = "[joystick]\npad=Keys\npadmouse=true\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!((config.joystick.pad, config.joystick.pad_mouse), (crate::joystick::PadMode::Keys, true));
    let text = "[joystick]\npad=keyboard\npadmouse=maybe\n";
    let config = parse(text, Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 2, "{:?}", config.warnings);
    assert_eq!(config.joystick, JoystickSettings::default());
}

#[test]
fn audio_output_parses_and_saves() {
    use crate::audio::OutputChoice;
    let parsed = |text: &str| Settings::from_config(&parse(text, Path::new("."), None));
    assert_eq!(parsed("").audio_output, OutputChoice::Auto);
    let config = parse("[mixer]\naudio_output=null\n", Path::new("."), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let settings = Settings::from_config(&config);
    assert_eq!(settings.audio_output, OutputChoice::Null);
    let saved = update_text("", &Settings::default(), &settings, &[], None);
    assert!(saved.contains("audio_output=null"), "{}", saved);
    assert_eq!(parsed(&saved).audio_output, OutputChoice::Null);
    let config = parse("[mixer]\naudio_output=dummy\n", Path::new("."), None);
    assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
    assert_eq!(
        Settings::from_config(&config).audio_output,
        OutputChoice::Auto
    );
}

#[test]
fn audio_buffer_parses_and_saves() {
    use crate::audio::AudioBuffer;
    assert_eq!(Settings::from_config(&parse("", Path::new("."), None)).audio_buffer, AudioBuffer::default());
    let config = parse("[mixer]\nblocksize=1024\nprebuffer=10ms\n", Path::new("."), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let settings = Settings::from_config(&config);
    assert_eq!(settings.audio_buffer, AudioBuffer { blocksize: 1024, prebuffer: 10 });
    let saved = update_text("", &Settings::default(), &settings, &[], None);
    assert!(saved.contains("blocksize=1024") && saved.contains("prebuffer=10"), "{}", saved);
    assert_eq!(Settings::from_config(&parse(&saved, Path::new("."), None)).audio_buffer, settings.audio_buffer);
    for line in ["blocksize=500", "blocksize=4096", "blocksize=", "prebuffer=0", "prebuffer=12", "prebuffer=lots"] {
        let config = parse(&format!("[mixer]\n{}\n", line), Path::new("."), None);
        assert_eq!(config.warnings.len(), 1, "{}: {:?}", line, config.warnings);
        assert_eq!(Settings::from_config(&config).audio_buffer, AudioBuffer::default());
    }
}

#[test]
fn gl_api_parses_and_saves() {
    assert_eq!(Settings::default().gl_api, GlApi::Auto);
    check_choices(
        "emulator",
        "gl_api",
        &[
            ("desktop", GlApi::Desktop),
            ("es", GlApi::Es),
            ("auto", GlApi::Auto),
        ],
        |s| s.gl_api,
    );
    let config = parse("[emulator]\ngl_api=vulkan\n", Path::new("."), None);
    assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
    assert!(config.warnings[0].contains("auto, desktop or es"), "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config).gl_api, GlApi::Auto);
}

#[test]
fn mouse_sensitivity_parses_and_saves() {
    assert_eq!(Settings::default().mouse_sensitivity, 1.0);
    assert_eq!(Settings::from_config(&parse("", Path::new("."), None)).mouse_sensitivity, 1.0);
    for value in [0.1, 1.0, 2.35, 5.0, 10.0] {
        let text = format!("[emulator]\nmouse_sensitivity={}\n", value);
        let config = parse(&text, Path::new("."), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert_eq!(settings.mouse_sensitivity, value);
        let saved = update_text("", &Settings::default(), &settings, &[], None);
        assert_eq!(Settings::from_config(&parse(&saved, Path::new("."), None)).mouse_sensitivity, value);
    }
    for value in ["0", "-1", "0.01", "0.099", "10.01", "NaN", "inf", "-inf", "fast", ""] {
        let config = parse(&format!("[emulator]\nmouse_sensitivity={}\n", value), Path::new("."), None);
        assert_eq!(config.warnings.len(), 1, "{}: {:?}", value, config.warnings);
        assert_eq!(Settings::from_config(&config).mouse_sensitivity, 1.0);
    }
}

#[test]
fn mouse_sensitivity_scales_motion_and_preserves_small_movements() {
    assert_eq!(Settings::default().mouse_motion(3.0, -6.0), (3.0, -6.0));
    let settings = Settings { mouse_sensitivity: 10.0, ..Settings::default() };
    assert_eq!(settings.mouse_motion(3.0, -6.0), (30.0, -60.0));
    let settings = Settings { mouse_sensitivity: 0.1, ..Settings::default() };
    let mut mouse = crate::mouse::MouseState::new();
    let before = (mouse.x, mouse.y);
    for _ in 0..100 {
        let (dx, dy) = settings.mouse_motion(0.3, 0.3);
        mouse.move_by(dx, dy);
    }
    assert_eq!((mouse.x - before.0, mouse.y - before.1), (3, 3));
}

/// Settings with every value away from its default.
fn changed_settings() -> Settings {
    let sound = SoundConfig {
        sb: crate::sb::SbConfig { model: crate::sb::SbModel::SbPro2, base: 0x240, irq: 5, dma8: 3, dma16: 6 },
        sb_installed: true,
        game_blaster: false,
        cms: true,
        opl: Some(crate::opl::Chip::DualOpl2),
        awe32rom: Some(PathBuf::from("/home/u/roms/awe32.raw")),
        awe32ram: 2048,
        soundfont: Some(PathBuf::from("/home/u/sf/General User.sf2")),
        gus: crate::gus::GusConfig {
            enabled: true,
            base: 0x260,
            irq: 11,
            dma: 6,
            drive: Some(20),
            ultradir: Some("D:\\GUS".to_string()),
        },
        midisynth: MidiSynth::Gus,
        mt32roms: Some(PathBuf::from("/home/u/roms")),
        mt32model: Mt32Model::Cm32l,
        mt32lib: Some(PathBuf::from("/opt/munt/libmt32emu.so")),
        sc55roms: Some(PathBuf::from("/home/u/sc55")),
        sc55model: "mk2".to_string(),
        midiport: "FLUID".to_string(),
        adlibgold: crate::adlibgold::AdlibGoldConfig { base: 0x380, irq: 5, dma: 3, surround: false },
        adlibgold_installed: true,
        lpt_dac: LptDacType::Disney,
        tandy: crate::sn76489::TandySound::On,
        pit2_gate_at_start: true,
    };
    Settings {
        chosen: Chosen::default(),
        scale: 3,
        fullscreen: true,
        aspect: AspectRatio::FourThree,
        vrr: true,
        ui_scale: 2,
        fps_cap: crate::frame_cap::Cap::Fps(30),
        filter: Filter::Linear,
        gl_api: GlApi::Es,
        upscaler: Upscaler::Xbrz,
        shader: Shader::Crt,
        crt: CrtSettings { curvature: 70, glow: 90 },
        monochrome: Monochrome::Green,
        monitor_effects: crate::video::power::MonitorEffects::On,
        post: crate::post::PostMode::Full,
        composite: CompositeSettings { mode: CompositeMode::On, era: CompositeEra::New },
        machine: Adapter::Vga,
        renderer: Renderer::OpenGl,
        voodoo: crate::voodoo::VoodooSettings {
            enabled: true,
            board: crate::voodoo::Board::Standard,
            texture_sampling: crate::voodoo::TextureSampling::Unfiltered,
            glide_file: crate::voodoo::overlay::GlideFile::Card,
            scale: 3,
            scale_shader: false,
            msaa: 4,
            anisotropy: 8,
            gamma: Some(1.5),
            dither: false,
            gpu_reads: false,
        },
        powervr: Some(crate::powervr::Chip::Pcx2),
        reelmagic: true,
        powervr_filter: crate::powervr::tsp::Filter::Point,
        verite: crate::verite::VeriteSettings {
            risc: crate::verite::Risc::Hle,
            mhz: 50,
            rom: Some(PathBuf::from("/home/u/roms/verite.rom")),
            irq: 5,
        },
        toadforce_memory: 128,
        toadforce_scale: 3,
        toadforce_gamma: Some(1.5),
        toadforce_identity: crate::win32::identity::ToadForceIdentity::Own,
        vesa: crate::video::vesa_setup::VesaSetup {
            modes: crate::video::vesa_setup::VesaSetup::parse_modes("1920x1080,854x480x16")
                .unwrap(),
            memory: Some(32),
        },
        capture_dir: PathBuf::from("/home/u/dos captures"),
        record_ui: true,
        record_shader: true,
        cycles: CpuSpeed::Fixed(3000),
        auto_fps: Some(35),
        auto_busy_os: false,
        cpu: Some(CpuModel::I386),
        core: CoreMode::Dynamic,
        fpu_fast: true,
        memsize: Some(32),
        ems: false,
        umb: false,
        dpmi: false,
        win32: crate::config::Win32Mode::On,
        win32_dlls: None,
        win32_dlls_replace: Vec::new(),
        win32_version: WindowsVersion::Win98Se,
        win32_depth: DesktopDepth::Palette,
        win32_desktop: Some(DesktopSize::Svga),
        win32_locale: Win32Locale::RuRu,
        win32_fonts: Win32Fonts::Liberation,
        win32_indeo3_dither: crate::config::Indeo3Dither::Smooth,
        win32_trace: Win32Trace::Off,
        win32_shims: crate::win32::shims::win32s::WIN32S,
        window_timers: crate::config::WindowTimers::Win98,
        dos_high: false,
        dos_version: DosVersion::new(7, 10),
        ansi_sys: false,
        ide_hard_disks: false,
        boot_cdrom: false,
        floppy_controller: false,
        keyboard_layout: LayoutSetting::Named("gr"),
        mouse_autocapture: false,
        mouse_sensitivity: 2.3,
        mouse_capture_messages: false,
        mouse_menu_hold: false,
        pad_menu_hold: false,
        pad_keyboard_hold: false,
        pause_in_settings: crate::config::PauseInSettings::Never,
        priority: crate::priority::Priority::Normal,
        win32_setup_list: false,
        version_check: crate::version_check::Setting::Off,
        almanac: crate::almanac_note::Setting::Apply,
        rewind: true,
        rewind_memory: 512,
        rewind_interval_ms: 5000,
        idle_skip: false,
        idle_hint: true,
        game_fixes: false,
        game_fixes_only: None,
        game_fixes_off: vec!["jukebox-sb-mix".to_string(), "microprose-dswap".to_string()],
        bypass_wrappers: false,
        known_good_notice: false,
        sound,
        disk: DiskSettings {
            hard_disk_speed: DiskSpeed::Medium,
            floppy_disk_speed: DiskSpeed::Slow,
            hard_disk_noise: NoiseMode::On,
            floppy_disk_noise: NoiseMode::SeekOnly,
            cd_pregap: crate::diskio::CdPregap::Unreadable,
            cd_speed: crate::diskio::CdSpeed::Rated(2),
        },
        mixer: {
            let mut mixer = MixerSettings::default();
            for (i, channel) in Channel::ALL.into_iter().enumerate() {
                mixer.set_level(channel, 10 * i as u16 + 5);
            }
            mixer.speaker_filter = false;
            mixer.sb_filter = SbFilter::Off;
            mixer.reverb = ReverbPreset::Medium;
            mixer.chorus = ChorusPreset::Strong;
            mixer.reverb_mix = 70;
            mixer.chorus_mix = 20;
            mixer
        },
        audio_output: crate::audio::OutputChoice::Null,
        audio_buffer: crate::audio::AudioBuffer { blocksize: 256, prebuffer: 10 },
        joystick: JoystickSettings {
            kind: JoystickType::TwoAxis,
            deadzone: 20,
            pad: crate::joystick::PadMode::Keys,
            pad_mouse: true,
        },
        network: crate::net::NetSettings {
            lan: Some("relay.example.com".into()),
            room: "doom".into(),
            ..Default::default()
        },
        serial: crate::serial::SerialSettings {
            ports: [
                crate::serial::PortType::Empty,
                crate::serial::PortType::NullModem,
                crate::serial::PortType::Mouse,
                crate::serial::PortType::Off,
            ],
            modem_listen: Some("0.0.0.0:2323".parse().unwrap()),
            ..Default::default()
        },
        printer: crate::printer::PrinterSettings {
            output: crate::printer::PrinterOutput::Png,
            paper: crate::printer::Paper::A4,
            docpath: PathBuf::from("/home/u/printouts"),
            device: Some("Office".into()),
            ..Default::default()
        },
        achievements: crate::achievements::AchievementSettings {
            enabled: true,
            username: "Player".to_string(),
            token: "abc123".to_string(),
            hardcore: true,
        },
        shell: crate::cmdline::settings::ShellSettings {
            autosuggest: false,
            history_size: 500,
            palette: crate::cmdline::settings::Palette {
                prompt: crate::cmdline::settings::DosColor(Some(14)),
                ..Default::default()
            },
            ..Default::default()
        },
        vr: crate::vr::VrSettings {
            mode: crate::vr::VrMode::Desktop,
            scene: Some(PathBuf::from("/home/u/rooms/den.glb")),
            controllers: crate::vr::VrControllers::Gamepad,
            spatial_audio: false,
            screen_fit: crate::vr::ScreenFit::Stretch,
            quality: crate::vr::VrQuality::Medium,
            screen_glow: 150,
            scene_scale: 104,
            seat: [-3, 2, 7],
            seat_turn: -5,
            graphics: crate::vr::VrGraphics::Vulkan,
            resolution: Some(80),
            ambient_occlusion: crate::vr::VrSwitch::Off,
            msaa: crate::vr::VrMsaa::Two,
            refresh: Some(90),
            foveation: crate::vr::VrFoveation::High,
            keyboard: crate::vr::VrKeyboard::Marked,
            time: crate::vr::VrTime::At(21 * 60 + 30),
            time_speed: 60,
            latitude: 52,
            weather: crate::vr::VrWeather::Snow,
            weather_sound: 30,
            lightning: false,
        },
        vfx1: crate::vfx1::Vfx1Settings {
            enabled: true,
            port: 0x2A0,
            stereo: crate::vfx1::Vfx1Stereo::Lines,
            swap_eyes: true,
            view_size: 50,
            steer: true,
            stereo_bios: false,
        },
        hotkeys: {
            let mut hotkeys = crate::hotkeys::HotkeySettings::default();
            hotkeys.set("save_state", "Ctrl+Shift+F1, Ctrl+S").unwrap();
            hotkeys.set("mute", "none").unwrap();
            hotkeys
        },
    }
}

fn drive_specs() -> Vec<MountSpec> {
    use crate::disk::MountOptions;
    vec![
        MountSpec { drive: 2, path: "/home/u/dos".into(), opts: MountOptions::default() },
        MountSpec {
            drive: 3,
            path: "/home/u/cd images/game.cue".into(),
            opts: MountOptions { kind: DriveKind::CdRom, label: Some("GAME".into()), read_only: false, ..Default::default() },
        },
        MountSpec {
            drive: 0,
            path: "/home/u/disks/disk 1.img".into(),
            opts: MountOptions {
                kind: DriveKind::Floppy,
                more_images: vec!["/home/u/disks/disk 2.img".into()],
                ..Default::default()
            },
        },
    ]
}

/// The default comes from #4785's timing: at 0.5 s, the captures of a
/// 64 MB Voodoo3 machine made two frames over 33 ms a second; at 2 s the
/// frame times were close to those with rewind off.
#[test]
fn rewind_interval_defaults_to_two_seconds_and_respects_overrides() {
    assert_eq!(Settings::default().rewind_interval_ms, 2000);
    for (text, expected) in [
        ("[emulator]\n", 2000),
        ("[emulator]\nrewind_interval=0.5\n", 500),
        ("[emulator]\nrewind_interval=5\n", 5000),
    ] {
        let config = parse(text, Path::new("."), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).rewind_interval_ms, expected);
    }
}

#[test]
fn voodoo_anisotropy_defaults_to_off_and_respects_overrides() {
    assert_eq!(Settings::default().voodoo.anisotropy, 1);
    for (text, expected) in [
        ("[emulator]\n", 1),
        ("[emulator]\nvoodoo_anisotropy=off\n", 1),
        ("[emulator]\nvoodoo_anisotropy=4\n", 4),
    ] {
        let config = parse(text, Path::new("."), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).voodoo.anisotropy, expected);
    }
}

#[test]
fn voodoo_texture_sampling_parsing_and_default() {
    use crate::voodoo::TextureSampling;
    assert_eq!(Settings::default().voodoo.texture_sampling, TextureSampling::Default);
    for (value, expected) in [("default", TextureSampling::Default), ("Unfiltered", TextureSampling::Unfiltered)] {
        let config = parse(&format!("[emulator]\nvoodoo_texture_sampling={}\n", value), Path::new("."), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).voodoo.texture_sampling, expected);
    }
    let config = parse("[emulator]\nvoodoo_texture_sampling=invalid\n", Path::new("."), None);
    assert_eq!(config.warnings.len(), 1);
    assert_eq!(Settings::from_config(&config).voodoo.texture_sampling, TextureSampling::Default);
}

#[test]
fn voodoo_dither_parsing_and_default() {
    assert!(Settings::default().voodoo.dither);
    for (value, expected) in [("false", false), ("true", true), ("off", false)] {
        let config = parse(&format!("[emulator]\nvoodoo_dither={}\n", value), Path::new("."), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).voodoo.dither, expected);
    }
    let config = parse("[emulator]\nvoodoo_dither=sometimes\n", Path::new("."), None);
    assert_eq!(config.warnings.len(), 1);
    assert!(Settings::from_config(&config).voodoo.dither);
}

#[test]
fn win32_indeo3_dither_parsing_and_default() {
    use crate::config::Indeo3Dither;
    assert_eq!(Settings::default().win32_indeo3_dither, Indeo3Dither::Codec);
    for (value, expected) in [
        ("codec", Indeo3Dither::Codec),
        ("Smooth", Indeo3Dither::Smooth),
    ] {
        let text = format!("[emulator]\nwindows_indeo3_dither={value}\n");
        let config = parse(&text, Path::new("."), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).win32_indeo3_dither, expected);
    }
    let config = parse(
        "[emulator]\nwindows_indeo3_dither=dither\n",
        Path::new("."),
        None,
    );
    assert_eq!(config.warnings.len(), 1);
    assert_eq!(
        Settings::from_config(&config).win32_indeo3_dither,
        Indeo3Dither::Codec
    );
}

#[test]
fn saved_settings_parse_back() {
    let home = Path::new("/home/u");
    let settings = changed_settings();
    let changes: Vec<DriveChange> = drive_specs().into_iter().map(|s| (s.drive, Some(s))).collect();
    let text = update_text(TEMPLATE, &Settings::default(), &settings, &changes, Some(home));
    let config = parse(&text, Path::new("/cfg"), Some(home));
    // The machine's card takes no more VESA modes, which a warning says.
    let toadforce_memory = settings.toadforce_memory << 20;
    let expected = settings.vesa.problems(settings.machine, toadforce_memory);
    assert_eq!(expected.len(), 1);
    assert_eq!(config.warnings, expected, "{text}");
    assert_eq!(Settings::from_config(&config), settings);
    assert_eq!(config.drives, drive_specs());

    // The template's examples and comments stay, each new line right
    // after its example.
    for line in TEMPLATE.lines() {
        assert!(text.contains(line), "lost '{}'", line);
    }
    assert!(text.contains("#scale=2\nscale=3\n"), "{}", text);
    assert!(text.contains("#shader=none\nshader=crt\n"), "{}", text);
    assert!(text.contains("#monochrome=off\nmonochrome=green\n"), "{}", text);
    assert!(text.contains("#machine=svga\nmachine=vga\n"), "{}", text);
    assert!(text.contains("#voodoo_texture_sampling=default\nvoodoo_texture_sampling=unfiltered\n"), "{}", text);
    assert!(text.contains("#voodoo_dither=true\nvoodoo_dither=false\n"), "{}", text);
    assert!(text.contains("#voodoo_readback=gpu\nvoodoo_readback=exact\n"), "{}", text);
    assert!(text.contains("#capture_dir=capture\ncapture_dir=~/dos captures\n"), "{}", text);
    assert!(text.contains("#record_ui=false\nrecord_ui=true\n"), "{}", text);
    assert!(text.contains("#record_shader=false\nrecord_shader=true\n"), "{}", text);
    assert!(text.contains("#master=100\nmaster=5\n"), "{}", text);
    assert!(text.contains("#disknoise=100\ndisknoise=75\n"), "{}", text);
    assert!(text.contains("#joysticktype=auto\njoysticktype=2axis\n"), "{}", text);
    assert!(text.contains("#sbtype=sb16\nsbtype=sbpro2\n"), "{}", text);
    assert!(text.contains("#E=~/dos/images/game.cue\nC=~/dos\nD=\"~/cd images/game.cue\" cdrom -label GAME\n"), "{}", text);
    assert!(text.contains("soundfont=~/sf/General User.sf2\n"), "{}", text);

    // Saving the same again changes nothing.
    assert_eq!(update_text(&text, &settings, &settings, &changes, Some(home)), text);
}

#[test]
fn unchanged_settings_leave_the_file_alone() {
    let settings = changed_settings();
    assert_eq!(update_text(TEMPLATE, &settings, &settings, &[], None), TEMPLATE);
    assert_eq!(update_text("", &settings, &settings, &[], None), "");
    assert_eq!(update_text("[emulator]\nscale=2", &settings, &settings, &[], None), "[emulator]\nscale=2");
}

#[test]
fn existing_lines_change_in_place() {
    let text = "\u{FEFF}[Emulator]\r\nScale = 2\r\ncycles=max\r\n[sound]\r\nsoundfont=gm.sf2\r\n\r\n[drives]\r\nc: = /old\r\n# keep\r\nD=/cd cdrom\r\nd=/cd2\r\n[autoexec]\r\nC:\r\n";
    let sound = SoundConfig { soundfont: Some("gm.sf2".into()), ..SoundConfig::default() };
    let baseline = Settings { scale: 2, sound, ..Settings::default() };
    let settings = Settings { scale: 4, ..Settings::default() };
    let spec = |drive, path: &str| Some(MountSpec { drive, path: path.into(), opts: Default::default() });
    let changes = [(2, spec(2, "/new")), (3, None), (4, spec(4, "/e"))];
    assert_eq!(
        update_text(text, &baseline, &settings, &changes, None),
        // A cleared setting is commented out; a removed drive loses all
        // its lines; a new one goes after the other drives.
        "\u{FEFF}[Emulator]\r\nScale = 4\r\ncycles=max\r\n[sound]\r\n#soundfont=gm.sf2\r\n\r\n[drives]\r\nc: = /new\r\nE=/e\r\n# keep\r\n[autoexec]\r\nC:\r\n"
    );
}

/// Issue 4285: with C: moved to D: and left empty, the next start took the
/// current folder as C: again.
#[test]
fn an_empty_c_is_saved_and_read_back() {
    let settings = Settings::default();
    let spec = |drive, path: &str| {
        Some(MountSpec { drive, path: path.into(), opts: Default::default() })
    };
    let read = |text: &str| parse(text, Path::new("/cfg"), None);
    let moved = [(2, None), (3, spec(3, "/games"))];
    for (text, saved) in [
        ("[drives]\nC=/games\n", "[drives]\nC=\nD=/games\n"),
        ("[drives]\nC = /games\n", "[drives]\nC =\nD=/games\n"),
        ("[drives]\nE=/e\n", "[drives]\nE=/e\nC=\nD=/games\n"),
    ] {
        let now = update_text(text, &settings, &settings, &moved, None);
        assert_eq!(now, saved);
        let config = read(&now);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert!(config.empty_c && config.drive(2).is_none());
        assert_eq!(config.drive(3), spec(3, "/games").as_ref());
        // The player's own folder takes its place.
        let own = update_text(&now, &settings, &settings, &[(2, spec(2, "/own"))], None);
        let config = read(&own);
        assert!(!config.empty_c && config.warnings.is_empty(), "{own}");
        assert_eq!(config.drive(2), spec(2, "/own").as_ref());
    }
    // The last line counts, as for a drive.
    let config = read("[drives]\nC=/games\nC=\n");
    assert!(config.empty_c && config.drives.is_empty() && config.warnings.len() == 1);
    let config = read("[drives]\nC=\nC=/games\n");
    assert!(!config.empty_c && config.drives.len() == 1 && config.warnings.len() == 1);
    // Another drive without a path is a mistake.
    let config = read("[drives]\nD=\n");
    assert!(!config.empty_c && config.warnings.len() == 1);
}

#[test]
fn disks_mounted_by_number_are_saved_by_number() {
    use crate::disk::numbered_drive;
    let settings = Settings::default();
    let spec = |drive, path: &str| Some(MountSpec { drive, path: path.into(), opts: Default::default() });
    let text = "[drives]\nC=/c\n";
    let added = update_text(text, &settings, &settings, &[(numbered_drive(2), spec(numbered_drive(2), "/os.vhd"))], None);
    assert_eq!(added, "[drives]\nC=/c\n2=/os.vhd\n");
    let changed = update_text(&added, &settings, &settings, &[(numbered_drive(2), spec(numbered_drive(2), "/w98.vhd"))], None);
    assert_eq!(changed, "[drives]\nC=/c\n2=/w98.vhd\n");
    assert_eq!(update_text(&changed, &settings, &settings, &[(numbered_drive(2), None)], None), text);
    assert_eq!(parse(&changed, Path::new("/cfg"), None).drives[1].drive, numbered_drive(2));
}

#[test]
fn the_autoexec_section_is_edited_as_written() {
    let text = "\u{FEFF}[emulator]\r\nscale=2\r\n[AUTOEXEC]\r\n# mine\r\nMOUNT D ~/d\r\n\r\nD:\r\n\r\n[sound]\r\nopl=opl3\r\n[autoexec]\r\nDIR\r\n";
    assert_eq!(autoexec_lines(text), ["# mine", "MOUNT D ~/d", "", "D:", "DIR"]);

    // In the first section, the header as written, the later one gone.
    let lines = ["# mine".to_string(), "C:".to_string(), String::new()];
    assert_eq!(
        with_autoexec(text, &lines),
        "\u{FEFF}[emulator]\r\nscale=2\r\n[AUTOEXEC]\r\n# mine\r\nC:\r\n\r\n[sound]\r\nopl=opl3\r\n"
    );
    // Emptied, it stays; without one, it goes at the end.
    assert_eq!(with_autoexec("[autoexec]\nDIR\n", &[]), "[autoexec]\n");
    assert_eq!(with_autoexec("[emulator]\nscale=2\n", &["DIR".to_string()]), "[emulator]\nscale=2\n\n[autoexec]\nDIR\n");
    assert_eq!(with_autoexec("", &["DIR".to_string()]), "[autoexec]\nDIR\n");

    // The template's commented examples are there to edit.
    assert_eq!(autoexec_lines(TEMPLATE).last().map(String::as_str), Some("#CD GAMES"));
}

#[test]
fn missing_sections_go_before_autoexec() {
    let settings = Settings { memsize: Some(8), ..Settings::default() };
    let base = Settings::default();
    let changes = [(3, Some(MountSpec { drive: 3, path: "/d".into(), opts: Default::default() }))];
    assert_eq!(
        update_text("[autoexec]\nDIR\n", &base, &settings, &changes, None),
        "[emulator]\nmemsize=8\n\n[drives]\nD=/d\n\n[autoexec]\nDIR\n"
    );
    assert_eq!(update_text("# mine\n", &base, &settings, &[], None), "# mine\n\n[emulator]\nmemsize=8\n");
    // A second [emulator] block gets the new line.
    assert_eq!(
        update_text("[emulator]\nscale=2\n[sound]\n[emulator]\ncpu=386\n", &base, &settings, &[], None),
        "[emulator]\nscale=2\n[sound]\n[emulator]\ncpu=386\nmemsize=8\n"
    );
}

#[test]
fn save_replaces_the_file() {
    let base = scratch("save");
    let path = base.join(FILE_NAME);
    fs::write(&path, "# my settings\n[emulator]\nscale=2\n").unwrap();
    let before = Settings { scale: 2, ..Settings::default() };
    let settings = Settings { scale: 3, ..Settings::default() };
    save(&path, &before, &settings, &[], None, Saving::Changes).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "# my settings\n[emulator]\nscale=3\n");
    assert_eq!(fs::read_dir(&base).unwrap().count(), 1);

    // A file that has gone missing starts over from the template.
    fs::remove_file(&path).unwrap();
    save(&path, &before, &settings, &[], None, Saving::Changes).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("#scale=2\nscale=3\n"));

    // All of them: the file gets every setting, and parses back to them.
    fs::write(&path, "# my settings\n[emulator]\nscale=2\n").unwrap();
    save(&path, &before, &settings, &[], None, Saving::All).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# my settings\n[emulator]\nscale=3\nfullscreen=default\n"), "{}", text);
    assert!(text.contains("\n[mixer]\nmaster=default\n"), "{}", text);
    assert_eq!(Settings::from_config(&parse(&text, &base, None)), settings);
}

/// The other lines kept the default's values, so the next start took the
/// value just picked for one of those too (`Config::as_main`).
#[test]
fn a_change_saved_into_a_file_1_11_0_wrote_whole_is_a_choice() {
    let path = scratch("save-whole").join(FILE_NAME);
    fs::write(&path, include_str!("whole-1.11.0.conf")).unwrap();
    let read = || {
        let text = fs::read_to_string(&path).unwrap();
        Settings::from_config(&parse(&text, path.parent().unwrap(), None).as_main(""))
    };
    let before = read();
    let mut settings = before.clone();
    settings.choose(&[("emulator", "cycles")]);
    assert_ne!(settings, before);
    save(&path, &before, &settings, &[], None, Saving::Changes).unwrap();
    assert_eq!(read(), settings);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\ncycles=auto\n") && text.contains("\ncore=default\n"), "{text}");
}

#[test]
fn saving_all_fills_in_every_setting() {
    let home = Path::new("/home/u");
    let text = "[emulator]\nscale = 2\ncycles=max\n[sound]\nsoundfont=sf/gm.sf2\n\n[autoexec]\nDIR\n";
    let file = Settings::from_config(&parse(text, Path::new("/cfg"), Some(home)));
    assert_eq!(file.sound.soundfont.as_deref(), Some(Path::new("/cfg/sf/gm.sf2")));
    // The command line asked for more speed, and the window for a
    // shader and no Gravis Ultrasound.
    let baseline = Settings { cycles: CpuSpeed::Fixed(20000), ..file.clone() };
    let mut settings = Settings { shader: Shader::Aperture, ..baseline.clone() };
    settings.sound.gus.enabled = false;
    let saved = complete_text(text, Path::new("/cfg"), &baseline, &settings, &[], Some(home));

    // Every setting has a line, the lines that were there stay as they
    // were written, and the command line's speed isn't kept.
    for (section, key, _) in entries(&settings, Some(home)) {
        // Paths, names and colours at their default have none (the file has
        // a SoundFont).
        let wanted = key == "soundfont" || !super::chosen::default_is_empty(section, key);
        assert_eq!(has_key(&saved.lines().map(str::to_string).collect::<Vec<_>>(), section, key), wanted, "{}\n{}", key, saved);
    }
    assert!(saved.starts_with("[emulator]\nscale = 2\ncycles=max\nfullscreen=default\n"), "{}", saved);
    assert!(saved.contains("shader=aperture\n") && saved.contains("gus=false\n"), "{}", saved);
    assert!(saved.contains("soundfont=sf/gm.sf2\n"), "{}", saved);
    assert!(saved.contains("\n[joystick]\njoysticktype=default\ndeadzone=default\n"), "{}", saved);
    assert!(saved.contains("\n[printer]\noutput=default\n"), "{}", saved);
    assert!(saved.ends_with("\n[autoexec]\nDIR\n"), "{}", saved);
    let config = parse(&saved, Path::new("/cfg"), Some(home));
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config), Settings { cycles: CpuSpeed::Max, ..settings.clone() });

    // Saving again changes nothing; a speed the window changed is saved.
    assert_eq!(complete_text(&saved, Path::new("/cfg"), &settings, &settings, &[], Some(home)), saved);
    let faster = Settings { cycles: CpuSpeed::Fixed(30000), ..settings.clone() };
    let again = complete_text(&saved, Path::new("/cfg"), &settings, &faster, &[], Some(home));
    assert!(again.starts_with("[emulator]\nscale = 2\ncycles=30000\n"), "{}", again);
}

#[test]
fn load_writes_template_once_and_reads_local_files() {
    let base = scratch("load");
    let cwd = base.join("work");
    fs::create_dir_all(&cwd).unwrap();
    let default = base.join("cfg/rust-dos/rust-dos.conf");

    let config = load(None, &cwd, None, Some(default.clone()), None).unwrap();
    assert!(config.created);
    assert_eq!(config.source.as_deref(), Some(default.as_path()));
    assert_eq!(fs::read_to_string(&default).unwrap(), TEMPLATE);

    // Second start uses the (edited) file and doesn't rewrite it
    fs::write(&default, "[emulator]\nscale=2\n").unwrap();
    let config = load(None, &cwd, None, Some(default.clone()), None).unwrap();
    assert!(!config.created);
    assert_eq!(config.scale, Some(2));

    // A file in the working directory wins, with paths relative to it
    fs::write(cwd.join(FILE_NAME), "[drives]\nA=disks/a floppy\nscale=9\n").unwrap();
    let config = load(None, &cwd, None, Some(default.clone()), None).unwrap();
    assert_eq!(config.scale, None);
    assert_eq!(config.drive(0).unwrap().path, cwd.join("disks/a"));
    assert_eq!(config.warnings.len(), 1);
    assert!(config.warnings[0].contains("rust-dos.conf: line 3"));

    assert!(load(Some(Path::new("nope.conf")), &cwd, None, Some(default), None).is_err());
}

#[test]
fn unwritable_default_is_only_a_warning() {
    let base = scratch("unwritable");
    let blocker = base.join("file");
    fs::write(&blocker, "").unwrap();
    // The parent "directory" is a file, so creating it fails
    let config = load(None, &base, None, Some(blocker.join("rust-dos.conf")), None).unwrap();
    assert!(!config.created);
    assert_eq!(config.warnings.len(), 1);
    assert!(config.drives.is_empty());
}

#[test]
fn the_desktop_depth_is_read() {
    for (value, depth) in [
        ("auto", DesktopDepth::Adapter),
        ("8", DesktopDepth::Palette),
        ("16", DesktopDepth::HighColor),
        ("24", DesktopDepth::TrueColor24),
        ("32", DesktopDepth::TrueColor32),
    ] {
        let text = format!("[emulator]\nwindows_color_depth={value}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert_eq!(settings.win32_depth, depth);
        assert_eq!(depth.name(), value);
    }
    for value in ["15", "64", "true"] {
        let text = format!("[emulator]\nwindows_color_depth={value}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert_eq!(config.warnings.len(), 1, "{value}");
    }
}

#[test]
fn the_desktop_size_is_read() {
    for (name, size) in [
        ("640x480", DesktopSize::Vga),
        ("800x600", DesktopSize::Svga),
        ("1024x768", DesktopSize::Xga),
    ] {
        let text = format!("[emulator]\nwindows_resolution={name}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{name}: {:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).win32_desktop(), size, "{name}");
        assert_eq!(size.name(), name);
        assert_eq!(DesktopSize::parse(&name.to_uppercase()), Some(size), "{name}");
    }
    // Without the setting the desktop is the version's: 800x600 under
    // Windows 95, the default version, and under 98 and 98 SE.
    let config = parse("[emulator]\n", Path::new("/cfg"), None);
    assert_eq!(Settings::from_config(&config).win32_desktop, None);
    assert_eq!(Settings::from_config(&config).win32_desktop(), DesktopSize::Svga);
    for (version, size) in [
        ("95", DesktopSize::Svga),
        ("98", DesktopSize::Svga),
        ("98se", DesktopSize::Svga),
    ] {
        let text = format!("[emulator]\nwindows_version={version}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert_eq!(Settings::from_config(&config).win32_desktop(), size, "{version}");
        let text = format!("[emulator]\nwindows_version={version}\nwindows_resolution=1024x768\n");
        let config = parse(&text, Path::new("/cfg"), None);
        let settings = Settings::from_config(&config);
        assert_eq!(settings.win32_desktop(), DesktopSize::Xga, "{version}");
    }
    let config = parse("[emulator]\nwindows_resolution=1280x1024\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 1);
}

/// `auto` is the version's size, also over a size an earlier line set, as
/// a game profile's line stands over the configuration file's; the
/// settings window writes it into a profile whose game picked it.
#[test]
fn an_auto_desktop_size_stands_over_a_set_one() {
    let config = parse("[emulator]\nwindows_resolution=AUTO\n", Path::new("/cfg"), None);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    assert_eq!(config.win32_desktop, Some(None));
    assert_eq!(Settings::from_config(&config).win32_desktop, None);
    let layered = "[emulator]\nwindows_resolution=640x480\n\n[emulator]\nwindows_resolution=auto\n";
    let settings = Settings::from_config(&parse(layered, Path::new("/cfg"), None));
    assert_eq!(settings.win32_desktop, None);
    assert_eq!(settings.win32_desktop(), DesktopSize::Svga);
    // A profile without the line, over a configuration with 640x480:
    // the version's own size writes `default`, which stands over the
    // file's size.
    let base = Settings { win32_desktop: Some(DesktopSize::Vga), ..Settings::default() };
    let picked = Settings { win32_desktop: None, ..base.clone() };
    let profile = update_text("[game]\nname=Test\n", &base, &picked, &[], None);
    assert!(profile.contains("windows_resolution=default"), "{profile}");
    let text = format!("[emulator]\nwindows_resolution=640x480\n\n{profile}");
    let settings = Settings::from_config(&parse(&text, Path::new("/cfg"), None));
    assert_eq!(settings.win32_desktop(), DesktopSize::Svga, "{text}");
}

#[test]
fn the_win32_shims_set_is_read_and_written_back() {
    assert!(Settings::default().win32_shims.is_empty());
    for &(name, set) in crate::win32::shims::SETS {
        let text = format!("[emulator]\nwindows_shims={}\n", name.to_uppercase());
        let config = parse(&text, Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert_eq!(settings.win32_shims, set);
        let written = entries(&settings, None)
            .into_iter()
            .find(|(_, key, _)| *key == "windows_shims")
            .and_then(|(_, _, value)| value);
        assert_eq!(written.as_deref(), Some(name));
    }
    let config = parse("[emulator]\nwindows_shims=win95\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 1);
    assert!(config.warnings[0].contains("win31"), "{:?}", config.warnings);
}

#[test]
fn window_timers_are_fast_unless_the_setting_says_win98() {
    use crate::config::WindowTimers;
    let read = |text: &str| parse(text, Path::new("/cfg"), None);
    let none = read("[emulator]\n");
    assert_eq!(Settings::from_config(&none).window_timers, WindowTimers::Fast);
    for (value, expected) in [("win98", WindowTimers::Win98), ("Fast", WindowTimers::Fast)] {
        let config = read(&format!("[emulator]\nwindow_timers={value}\n"));
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert_eq!(settings.window_timers, expected);
        let written = entries(&settings, None)
            .into_iter()
            .find(|(_, key, _)| *key == "window_timers")
            .and_then(|(_, _, value)| value);
        assert_eq!(written, Some(value.to_ascii_lowercase()));
    }
    let config = read("[emulator]\nwindow_timers=slow\n");
    assert_eq!(config.warnings.len(), 1);
    assert!(config.warnings[0].contains("win98 or fast"), "{:?}", config.warnings);
    assert_eq!(Settings::from_config(&config).window_timers, WindowTimers::Fast);
}

#[test]
fn every_system_locale_is_read_and_written_back() {
    for locale in Win32Locale::ALL {
        let text = format!("[emulator]\nwindows_locale={}\n", locale.name());
        let config = parse(&text, Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        let settings = Settings::from_config(&config);
        assert_eq!(settings.win32_locale, locale);
        let written = entries(&settings, None)
            .into_iter()
            .find(|(_, key, _)| *key == "windows_locale")
            .and_then(|(_, _, value)| value);
        assert_eq!(written.as_deref(), Some(locale.name()));
    }
}

#[test]
fn the_system_locale_is_read() {
    for (value, locale) in [
        ("en-US", Win32Locale::EnUs),
        ("ru-RU", Win32Locale::RuRu),
        ("sr-latn-yu", Win32Locale::SrLatnYu),
        ("de_DE", Win32Locale::DeDe),
        ("RU_ru", Win32Locale::RuRu),
        ("pl-PL", Win32Locale::PlPl),
        ("el-GR", Win32Locale::ElGr),
        ("lt-LT", Win32Locale::LtLt),
        ("ja-JP", Win32Locale::JaJp),
    ] {
        let text = format!("[emulator]\nwindows_locale={value}\n");
        let config = parse(&text, Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(Settings::from_config(&config).win32_locale, locale);
    }
    assert_eq!(Settings::default().win32_locale, Win32Locale::EnUs);
    // Thai is a locale Windows 98 has, but not the built-in.
    let config = parse("[emulator]\nwindows_locale=th-TH\n", Path::new("/cfg"), None);
    assert_eq!(config.warnings.len(), 1);
    assert!(config.warnings[0].contains("ru-RU"), "{:?}", config.warnings);
}

#[test]
fn win32_fonts_takes_auto_liberation_or_a_folder() {
    let fonts = |text: &str| {
        let text = format!("[emulator]\nwindows_fonts={text}\n");
        let config = parse(&text, Path::new("/cfg"), Some(Path::new("/home/u")));
        (Settings::from_config(&config).win32_fonts, config.warnings)
    };
    let folder = |path: PathBuf| (Win32Fonts::Folder(path), vec![]);
    assert_eq!(Settings::default().win32_fonts, Win32Fonts::Auto);
    assert_eq!(fonts("AUTO"), (Win32Fonts::Auto, vec![]));
    assert_eq!(fonts("Liberation"), (Win32Fonts::Liberation, vec![]));
    assert_eq!(fonts("~/fonts"), folder(PathBuf::from("/home/u/fonts")));
    // A relative folder is the configuration file's, as a drive's.
    assert_eq!(fonts("w98"), folder(Path::new("/cfg").join("w98")));
    let absolute = std::env::temp_dir().join("w98 fonts");
    assert_eq!(fonts(&format!("\"{}\"", absolute.display())), folder(absolute));
    // An empty value is a path's default.
    assert_eq!(fonts(""), (Win32Fonts::Auto, vec![]));
    let home = Some(Path::new("/home/u"));
    assert_eq!(
        Win32Fonts::Folder(PathBuf::from("/home/u/fonts")).name(home),
        "~/fonts"
    );
}

#[test]
fn the_win32_dll_folder_and_the_dlls_it_replaces_are_read() {
    let text = "[emulator]\nwindows_dll_folder=~/wine/i386-windows\n\
                windows_replaced_dlls=COMCTL32.DLL, comdlg32\n";
    let config = parse(text, Path::new("/cfg"), Some(Path::new("/home/u")));
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    let settings = Settings::from_config(&config);
    assert_eq!(settings.win32_dlls, Some(PathBuf::from("/home/u/wine/i386-windows")));
    assert_eq!(settings.win32_dlls_replace, ["comctl32", "comdlg32"]);
    let none = Settings::from_config(&parse("[emulator]\nwindows_dll_folder=\n", Path::new("/cfg"), None));
    assert_eq!(none.win32_dlls, None);
}

#[test]
fn the_frame_rate_cap_is_auto_unless_set() {
    use crate::frame_cap::Cap;
    let settings = |text: &str| Settings::from_config(&parse(text, Path::new("/cfg"), None)).fps_cap;
    assert_eq!(Settings::default().fps_cap, Cap::Auto);
    assert_eq!(settings("[emulator]\nscale=2\n"), Cap::Auto);
    assert_eq!(settings("[emulator]\nfps_cap=auto\n"), Cap::Auto);
    assert_eq!(settings("[emulator]\nfps_cap=30\n"), Cap::Fps(30));
    assert_eq!(settings("[emulator]\nfps_cap=240\n"), Cap::Fps(240));
    // off, or 0, under the name and the old one alike.
    for line in ["fps_cap=off", "fps_cap=0", "voodoo_fps_cap=off", "VOODOO_FPS_CAP=Off", "voodoo_fps_cap=0"] {
        assert_eq!(settings(&format!("[emulator]\n{}\n", line)), Cap::Off, "{}", line);
    }
    assert_eq!(settings("[emulator]\nvoodoo_fps_cap=45\n"), Cap::Fps(45));
    for bad in ["fps_cap=9", "fps_cap=241", "fps_cap=fast", "voodoo_fps_cap=1000"] {
        let config = parse(&format!("[emulator]\n{}\n", bad), Path::new("/cfg"), None);
        assert_eq!(config.warnings.len(), 1, "{}", bad);
        assert_eq!(Settings::from_config(&config).fps_cap, Cap::Auto, "{}", bad);
    }
}

#[test]
fn the_old_name_of_the_frame_rate_cap_is_written_under_the_new_one() {
    let text = "[emulator]\n  voodoo_fps_cap = 30\nscale=2\n";
    let before = Settings::from_config(&parse(text, Path::new("/cfg"), None));
    assert_eq!(before.fps_cap, crate::frame_cap::Cap::Fps(30));
    let after = Settings { fps_cap: crate::frame_cap::Cap::Fps(45), ..before.clone() };
    let saved = update_text(text, &before, &after, &[], None);
    assert_eq!(saved, "[emulator]\n  fps_cap = 45\nscale=2\n");
    // Saving all of them adds no second line for it.
    let all = complete_text(text, Path::new("/cfg"), &before, &before, &[], None);
    assert!(all.contains("voodoo_fps_cap = 30") && !all.contains("\nfps_cap"), "{}", all);
    let none = Settings { fps_cap: crate::frame_cap::Cap::Off, ..before.clone() };
    assert!(update_text(text, &before, &none, &[], None).contains("  fps_cap = off\n"));
    let auto = Settings { fps_cap: crate::frame_cap::Cap::Auto, ..before.clone() };
    assert!(update_text(text, &before, &auto, &[], None).contains("  fps_cap = default\n"));
}

/// The memory of a machine whose `memsize` isn't set, for every CPU,
/// with a ToadForce and without.
#[test]
fn memsize_default_comes_from_the_cpu_and_the_card() {
    use crate::cpu::CpuModel::*;
    use crate::video::adapter::Adapter;
    let table = [
        (I386, 16, 64),
        (I486, 16, 128),
        (Pentium, 16, 128),
        (PentiumMmx, 32, 128),
        (K6_2, 32, 128),
        (PentiumPro, 32, 128),
        (PentiumII, 64, 128),
        (PentiumIII, 128, 128),
    ];
    assert_eq!(table.map(|row| row.0), crate::cpu::CpuModel::ALL, "every CPU");
    for (cpu, plain, with_card) in table {
        for adapter in Adapter::ALL {
            let wanted = if adapter == Adapter::ToadForce { with_card } else { plain };
            let auto = Win32Mode::Auto;
            assert_eq!(default_memsize(cpu, adapter, auto), wanted, "{:?} {:?}", cpu, adapter);
            // With the built-in Windows on, no less than 64 MB.
            let on = Settings {
                cpu: Some(cpu),
                machine: adapter,
                win32: Win32Mode::On,
                ..Settings::default()
            };
            assert_eq!(on.memory_mb(), wanted.max(64), "{:?} {:?} Windows", cpu, adapter);
            let settings = Settings { cpu: Some(cpu), machine: adapter, ..Settings::default() };
            assert_eq!(settings.memory_mb(), wanted, "{:?} {:?}", cpu, adapter);
            let memory = settings.memory();
            assert_eq!((memory.mb, memory.derived), (wanted, true));
            // No default is below the 16 MB there was before, or above
            // what the CPU takes.
            assert!((crate::bus::DEFAULT_MEMORY_MB..=cpu.max_memsize()).contains(&wanted));
        }
    }
    // A 386 takes 64 MB, so that is what a ToadForce brings it to.
    assert_eq!(
        default_memsize(I386, Adapter::ToadForce, Win32Mode::Auto),
        I386.max_memsize()
    );

    // From the configuration file.
    let memory = |text: &str| {
        let config = parse(text, Path::new("/cfg"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        Settings::from_config(&config).memory()
    };
    assert_eq!(memory("").mb, 16);
    assert_eq!(memory("").source, "the default for a 486");
    assert_eq!(memory("[emulator]\ncpu=pentium_ii\n").mb, 64);
    assert_eq!(memory("[emulator]\ncpu=pentium_ii\n").source, "the default for a Pentium II");
    assert_eq!(memory("[emulator]\ncpu=pentium_iii\n").mb, 128);
    let toadforce = memory("[emulator]\nmachine=svga_toadforce\n");
    assert_eq!((toadforce.mb, toadforce.derived), (128, true));
    assert_eq!(toadforce.source, "the default for a Pentium III with a ToadForce");
    assert_eq!(memory("[emulator]\nmachine=svga_toadforce\ncpu=386\n").mb, 64);
    let windows = memory("[emulator]\nbuiltin_windows=true\n");
    assert_eq!((windows.mb, windows.derived), (64, true));
    assert_eq!(windows.source, "the default for a 486 with the built-in Windows on");
    for off in ["auto", "false"] {
        assert_eq!(memory(&format!("[emulator]\nbuiltin_windows={off}\n")).mb, 16, "{off}");
    }
}

/// A `memsize` that is set is the memory, above the default or below it,
/// up to what the CPU takes.
#[test]
fn memsize_set_wins_over_the_default() {
    let memory = |text: &str| Settings::from_config(&parse(text, Path::new("/cfg"), None)).memory();
    for (text, mb) in [
        ("[emulator]\ncpu=pentium_iii\nmemsize=256\n", 256),
        ("[emulator]\ncpu=pentium_iii\nmemsize=16\n", 16),
        ("[emulator]\ncpu=pentium_ii\nmemsize=8\n", 8),
        ("[emulator]\nmachine=svga_toadforce\nmemsize=16\n", 16),
        ("[emulator]\nmachine=svga_toadforce\ncpu=pentium_iii\nmemsize=32\n", 32),
        ("[emulator]\nmemsize=16\n", 16),
        ("[emulator]\nbuiltin_windows=true\nmemsize=16\n", 16),
        // Wherever its line is.
        ("[emulator]\nmemsize=24\ncpu=pentium_iii\nmachine=svga_toadforce\n", 24),
        // No further than the CPU takes.
        ("[emulator]\ncpu=386\nmemsize=128\n", 64),
    ] {
        let memory = memory(text);
        assert_eq!((memory.mb, memory.derived), (mb, false), "{}", text);
        assert_eq!(memory.source, "memsize");
    }
}

/// Saving keeps a `memsize` that isn't set out of the file, so the
/// default goes on following the CPU and the display adapter.
#[test]
fn saving_keeps_an_unset_memsize_unset() {
    use crate::cpu::CpuModel;
    let text = "[emulator]\ncpu=pentium_ii\n";
    let file = Settings::from_config(&parse(text, Path::new("/cfg"), None));
    assert_eq!((file.memsize, file.memory_mb()), (None, 64));
    assert_eq!(entries(&file, None).into_iter().find(|e| e.1 == "memsize").unwrap().2, None);

    // Every setting written, another CPU chosen: memsize is `default`,
    // and the file read again gives the new CPU's.
    let changed = Settings { cpu: Some(CpuModel::PentiumIII), ..file.clone() };
    let saved = complete_text(text, Path::new("/cfg"), &file, &changed, &[], None);
    assert!(saved.contains("cpu=pentium_iii\n"), "{}", saved);
    assert!(saved.contains("\nmemsize=default\n"), "{}", saved);
    let again = Settings::from_config(&parse(&saved, Path::new("/cfg"), None));
    assert_eq!((again.memsize, again.memory_mb()), (None, 128));
    // So with only the changes written, and with settings written from
    // nothing, as a game profile is layered over them.
    assert_eq!(update_text(text, &file, &changed, &[], None), "[emulator]\ncpu=pentium_iii\n");
    assert!(!update_text("", &Settings::default(), &changed, &[], None).contains("memsize"));

    // A memsize the window set is written, and Delete in the window makes
    // it `default` again.
    let set = Settings { memsize: Some(32), ..changed.clone() };
    let with_line = complete_text(&saved, Path::new("/cfg"), &changed, &set, &[], None);
    assert!(with_line.contains("\nmemsize=32\n"), "{}", with_line);
    let set_again = Settings::from_config(&parse(&with_line, Path::new("/cfg"), None));
    assert_eq!((set_again.memsize, set_again.memory_mb()), (Some(32), 32));
    let cleared = complete_text(&with_line, Path::new("/cfg"), &set, &changed, &[], None);
    assert!(cleared.contains("\nmemsize=default\n"), "{}", cleared);
    assert_eq!(Settings::from_config(&parse(&cleared, Path::new("/cfg"), None)).memory_mb(), 128);

    // A line of the file's own stays, also when it says what the default
    // would.
    let own = "[emulator]\ncpu=pentium_ii\nmemsize=64\n";
    let file = Settings::from_config(&parse(own, Path::new("/cfg"), None));
    let changed = Settings { cpu: Some(CpuModel::PentiumIII), ..file.clone() };
    let saved = complete_text(own, Path::new("/cfg"), &file, &changed, &[], None);
    assert!(saved.contains("\nmemsize=64\n"), "{}", saved);
    assert_eq!(Settings::from_config(&parse(&saved, Path::new("/cfg"), None)).memory_mb(), 64);
}

#[test]
fn a_code_page_437_file_loads_and_keeps_its_encoding() {
    // A DOSBox configuration in code page 437, a menu of box characters
    // in its [autoexec]: it loads, and the editors write it back in code
    // page 437, so DOSBox still shows the boxes.
    let dir = scratch("cp437");
    let path = dir.join("dosbox.conf");
    fs::write(&path, b"[cpu]\ncycles=max\n[autoexec]\nECHO \xC9\xCD\xBB\n").unwrap();
    let config = load(Some(&path), &dir, None, None, None).unwrap();
    assert_eq!(config.autoexec, ["ECHO ╔═╗"]);
    assert_eq!(load_autoexec(&path).unwrap(), ["ECHO ╔═╗"]);
    save_autoexec(&path, &["ECHO ╔═╗".to_string(), "DIR".to_string()]).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(std::str::from_utf8(&bytes).is_err());
    assert!(bytes.windows(9).any(|w| w == b"ECHO \xC9\xCD\xBB\n"));
}

fn pad_lines(lines: &[(&str, &str)]) -> Vec<(String, String)> {
    lines.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn saving_a_gamepad_mapping_keeps_the_other_lines() {
    let text = "\
[game]
name=Keen
# The pad, as the readme has it
[gamepad]
; jump
X = space Jump
start=enter Menu
x=space Old
padmousespeed=150

[drives]
c=keen
";
    // x changes on the line that counts, start goes, b comes after the
    // section's last line; the rest is as it was.
    let entries = pad_lines(&[
        ("x", "leftctrl+f10 Jump"),
        ("padmousespeed", "150"),
        ("b", "leftalt Fire"),
    ]);
    let expected = "\
[game]
name=Keen
# The pad, as the readme has it
[gamepad]
; jump
X = space Jump
x=leftctrl+f10 Jump
padmousespeed=150
b=leftalt Fire

[drives]
c=keen
";
    let saved = with_gamepad(text, &entries);
    assert_eq!(saved, expected);
    // What parse reads of it is what was saved.
    let read = parse(&saved, Path::new("/games"), None).game_pad;
    let x = read.iter().rev().find(|(k, _)| k == "x").map(|(_, v)| v.as_str());
    assert_eq!(x, Some("leftctrl+f10 Jump"));
    // A value that didn't change leaves its line as it is written.
    let same = pad_lines(&[("x", "space Old"), ("start", "enter Menu"), ("padmousespeed", "150")]);
    assert_eq!(with_gamepad(text, &same), text);
    // Windows line ends stay, and a file without the section gets one.
    let crlf = "[game]\r\nname=Keen\r\n";
    assert_eq!(
        with_gamepad(crlf, &pad_lines(&[("a", "space")])),
        "[game]\r\nname=Keen\r\n\r\n[gamepad]\r\na=space\r\n"
    );
    // A key cleared goes from every line it is on.
    let cleared = with_gamepad(text, &pad_lines(&[("padmousespeed", "150")]));
    assert!(!cleared.lines().any(|l| l.to_ascii_lowercase().starts_with('x')), "{}", cleared);
}

/// `parse` reads a `[gamepad]` line with nothing before its `=` as the
/// empty key, which the editor saves with the others: the line wasn't
/// found again, and each save added another copy of it at the end.
#[test]
fn saving_a_gamepad_mapping_keeps_a_line_without_a_key_once() {
    let text = "[gamepad]\n=stray\nb=space Jump\n";
    let entries = parse(text, Path::new("/games"), None).game_pad;
    assert_eq!(with_gamepad(text, &entries), text);
}

/// A profile without a `[gamepad]` section gets one before `[autoexec]`,
/// which profiles have last: after it, a command added at the end of the
/// file later would be read as a pad's line.
#[test]
fn a_new_gamepad_section_goes_before_the_commands() {
    let text = "[sdl]\nfullscreen=true\n\n[autoexec]\ngame.exe\n";
    let saved = with_gamepad(text, &pad_lines(&[("b", "space Jump")]));
    assert_eq!(
        saved,
        "[sdl]\nfullscreen=true\n\n[gamepad]\nb=space Jump\n\n[autoexec]\ngame.exe\n"
    );
}

/// Each Windows setting under its name from before 1.11.0, as
/// configuration files and game profiles still have them, with a value
/// other than the default.
const WINDOWS_OLD_LINES: [(&str, &str); 12] = [
    ("win32", "true"),
    ("win32_version", "98se"),
    ("win32_depth", "16"),
    ("win32_desktop", "1024x768"),
    ("win32_locale", "ru-RU"),
    ("win32_shims", "win31"),
    ("win32_dlls", "/dlls"),
    ("win32_dlls_replace", "msacm32, comctl32"),
    ("win32_fonts", "liberation"),
    ("win32_indeo3_dither", "smooth"),
    ("win32_setup_list", "false"),
    ("win32_trace", "all"),
];

/// A configuration that sets the Windows settings under their old names
/// gives the same settings as one that sets them under the new names,
/// and each line sets what it did before the rename.
#[test]
fn the_windows_settings_old_names_set_what_the_new_ones_do() {
    let text = |lines: &[(&str, &str)]| {
        let lines: String = lines.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        format!("[emulator]\n{lines}")
    };
    let new_lines: Vec<(&str, &str)> =
        WINDOWS_OLD_LINES.iter().map(|&(old, v)| (renamed("emulator", old), v)).collect();
    // Every old name has a new one.
    for ((old, _), (new, _)) in WINDOWS_OLD_LINES.iter().zip(&new_lines) {
        assert_ne!(old, new);
    }
    let old = parse(&text(&WINDOWS_OLD_LINES), Path::new("/cfg"), None);
    let new = parse(&text(&new_lines), Path::new("/cfg"), None);
    assert!(old.warnings.is_empty(), "{:?}", old.warnings);
    assert!(new.warnings.is_empty(), "{:?}", new.warnings);
    let (old, new) = (Settings::from_config(&old), Settings::from_config(&new));
    assert_eq!(old, new);
    // Each line set its setting: none is left at its default.
    let default = Settings::default();
    assert_eq!(new.win32, Win32Mode::On);
    assert_eq!(new.win32_version, WindowsVersion::Win98Se);
    assert_eq!(new.win32_depth, DesktopDepth::HighColor);
    assert_eq!(new.win32_desktop, Some(DesktopSize::Xga));
    assert_eq!(new.win32_locale, Win32Locale::RuRu);
    assert_eq!(Some(new.win32_shims), crate::win32::shims::by_name("win31"));
    assert_eq!(new.win32_dlls.as_deref(), Some(Path::new("/dlls")));
    assert_eq!(new.win32_dlls_replace, ["msacm32", "comctl32"]);
    assert_ne!(new.win32_fonts, default.win32_fonts);
    assert_ne!(new.win32_indeo3_dither, default.win32_indeo3_dither);
    assert!(!new.win32_setup_list);
    assert_ne!(new.win32_trace, default.win32_trace);
    // Upper case, as for any setting.
    let upper = parse("[emulator]\nWIN32_VERSION=98\n", Path::new("/cfg"), None);
    assert_eq!(Settings::from_config(&upper).win32_version, WindowsVersion::Win98);
}

/// A file with lines under both names: the last line sets the setting,
/// as with two lines of one name.
#[test]
fn the_last_windows_line_wins_under_either_name() {
    let version = |text: &str| {
        let config = parse(text, Path::new("/cfg"), None);
        Settings::from_config(&config).win32_version
    };
    let old_last = "[emulator]\nwindows_version=98\nwin32_version=98se\n";
    let new_last = "[emulator]\nwin32_version=98se\nwindows_version=98\n";
    assert_eq!(version(old_last), WindowsVersion::Win98Se);
    assert_eq!(version(new_last), WindowsVersion::Win98);
    // A bad value names the key as the line wrote it.
    let bad = parse("[emulator]\nwin32_depth=15\n", Path::new("/cfg"), None);
    assert_eq!(bad.warnings.len(), 1);
    assert!(bad.warnings[0].contains("win32_depth"), "{:?}", bad.warnings);
}

/// The settings window writes the new names: a changed setting's old line
/// takes its new name, and a whole file it saves names no old one.
#[test]
fn the_windows_settings_are_saved_under_their_new_names() {
    let text = "[emulator]\nwin32_version = 95\nwin32_trace=all\nscale=2\n";
    let before = Settings::from_config(&parse(text, Path::new("/cfg"), None));
    let mut after = Settings { win32_version: WindowsVersion::Win98Se, ..before.clone() };
    after.choose(&[("emulator", "windows_version")]);
    let saved = update_text(text, &before, &after, &[], None);
    assert_eq!(saved, "[emulator]\nwindows_version = 98se\nwin32_trace=all\nscale=2\n");
    // What it writes reads back as what was saved.
    assert_eq!(Settings::from_config(&parse(&saved, Path::new("/cfg"), None)), after);
    for (_, key, _) in entries(&after, None) {
        assert!(!key.starts_with("win32"), "{key}");
    }
}

/// A file's lines under the settings' old names get the current names:
/// only the key changes, and the comments, blank lines, order, values,
/// spacing and CRLF line breaks stay. A commented-out line and a line of
/// another section stay as they are.
#[test]
fn old_names_become_current_ones_and_nothing_else_changes() {
    let text = "\u{FEFF}# Mine\r\n[emulator]\r\n  Win32_Version = 95 \r\n\r\n; note\r\n\
                #win32_depth=8\r\nwin32_desktop=640x480\r\ncycles=8000\r\n[sound]\r\n\
                win32_trace=all\r\n[emulator]\r\nvoodoo_fps_cap=30";
    let want = "\u{FEFF}# Mine\r\n[emulator]\r\n  windows_version = 95 \r\n\r\n; note\r\n\
                #win32_depth=8\r\nwindows_resolution=640x480\r\ncycles=8000\r\n[sound]\r\n\
                win32_trace=all\r\n[emulator]\r\nfps_cap=30";
    let new = text_with_current_names(text).unwrap();
    assert_eq!(new, want);
    let read = |t: &str| Settings::from_config(&parse(t, Path::new("/cfg"), None));
    assert_eq!(read(&new), read(text));
    assert_eq!(text_with_current_names(&new), None);
    // Code page 437 text keeps its bytes.
    let bytes = b"[emulator]\nwin32_fonts=C:\\Fonts \x81\x94\n".to_vec();
    let new = with_current_names(&bytes).unwrap();
    assert_eq!(new, b"[emulator]\nwindows_fonts=C:\\Fonts \x81\x94\n");
}

/// A setting with lines under both names keeps them, as the last line sets
/// it either way; the other old names in the file still change.
#[test]
fn a_setting_under_both_names_keeps_its_lines() {
    let text = "[emulator]\nwin32_version=95\nwin32_depth=8\nwindows_version=98\n";
    let new = text_with_current_names(text).unwrap();
    assert_eq!(new, "[emulator]\nwin32_version=95\nwindows_color_depth=8\nwindows_version=98\n");
    let read = |t: &str| Settings::from_config(&parse(t, Path::new("/cfg"), None));
    assert_eq!(read(&new), read(text));
    assert_eq!(read(&new).win32_version, WindowsVersion::Win98);
    assert_eq!(text_with_current_names("[emulator]\nwin32=true\nbuiltin_windows=false\n"), None);
}

/// Loading a configuration file rewrites its old names in the file, and
/// reads the same settings. A read-only file, and a test's configuration
/// in a `fixtures` folder, stay as they are and are still read.
#[test]
fn loading_a_file_rewrites_its_old_names_where_it_can() {
    let dir = scratch("rename_on_load");
    let text = "# kept\r\n[emulator]\r\nwin32=true\r\nwin32_version=95\r\n";
    let want = "# kept\r\n[emulator]\r\nbuiltin_windows=true\r\nwindows_version=95\r\n";
    let path = dir.join("game.conf");
    fs::write(&path, text).unwrap();
    let config = load(Some(&path), &dir, None, None, None).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), want);
    let settings = Settings::from_config(&config);
    assert_eq!(settings.win32, Win32Mode::On);
    assert_eq!(settings.win32_version, WindowsVersion::Win95);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);

    let locked = dir.join("locked.conf");
    fs::write(&locked, text).unwrap();
    let mut permissions = fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions.clone()).unwrap();
    let config = load(Some(&locked), &dir, None, None, None).unwrap();
    assert_eq!(fs::read_to_string(&locked).unwrap(), text);
    assert_eq!(Settings::from_config(&config), settings);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&locked, permissions).unwrap();

    let fixtures = dir.join("Fixtures").join("game");
    fs::create_dir_all(&fixtures).unwrap();
    let fixture = fixtures.join("setup.conf");
    fs::write(&fixture, text).unwrap();
    assert!(!rename_in_file(&fixture));
    let config = load(Some(&fixture), &dir, None, None, None).unwrap();
    assert_eq!(fs::read_to_string(&fixture).unwrap(), text);
    assert_eq!(Settings::from_config(&config), settings);
    // A file with nothing to rename isn't written.
    assert!(!rename_in_file(&path));
}

/// A link to a test's configuration in a `fixtures` folder leaves the
/// configuration as it is, as the file written would be the one the link
/// leads to.
#[cfg(unix)]
#[test]
fn a_link_to_a_fixture_leaves_it_as_it_is() {
    let dir = scratch("rename_link");
    let fixtures = dir.join("fixtures");
    fs::create_dir_all(&fixtures).unwrap();
    let fixture = fixtures.join("setup.conf");
    let text = "[emulator]\nwin32_version=95\n";
    fs::write(&fixture, text).unwrap();
    let link = dir.join("setup.conf");
    std::os::unix::fs::symlink(&fixture, &link).unwrap();
    assert!(!rename_in_file(&link));
    assert_eq!(fs::read_to_string(&fixture).unwrap(), text);
}

/// What rust-dos writes into a configuration file has the current names:
/// the settings window's save gives every old line its current name, also
/// those of settings it doesn't change, and so do `output_text`, which
/// profiles are written through, and `replace_file`.
#[test]
fn files_are_written_under_the_current_names() {
    let dir = scratch("written_names");
    let text = "[emulator]\nwin32_version=95\nwin32_trace=all\nscale=2\n";
    let path = dir.join("rust-dos.conf");
    fs::write(&path, text).unwrap();
    let before = Settings::from_config(&parse(text, &dir, None));
    let after = Settings { scale: 3, ..before.clone() };
    save(&path, &before, &after, &[], None, Saving::Changes).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[emulator]\nwindows_version=95\nwindows_call_log=all\nscale=3\n"
    );
    assert_eq!(
        output_text(&dir, text.to_string()),
        "[emulator]\nwindows_version=95\nwindows_call_log=all\nscale=2\n"
    );
    replace_file(&path, b"[emulator]\nwin32_locale=ru-RU\n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "[emulator]\nwindows_locale=ru-RU\n");
}

/// A `rust-dos.conf` found in the current folder may be a game's: its
/// drives keep to the folder, unless the player names it with --config or
/// it is the program's own.
#[test]
fn a_configuration_in_the_current_folder_keeps_to_it() {
    let base = crate::test_dir::path("config").join("foreign");
    let _ = fs::remove_dir_all(&base);
    let game = base.join("game");
    fs::create_dir_all(game.join("CD")).unwrap();
    fs::create_dir_all(base.join("other")).unwrap();
    let text = "[drives]\nD=CD\nE=../other\n[printer]\nopen_with=x\ndocpath=../other\n\
                [network]\nhostaccess=true\n";
    let told = |config: &Config| {
        let of_access = |w: &&String| w.contains("hostaccess is read only from");
        config.warnings.iter().filter(of_access).count()
    };
    fs::write(game.join(FILE_NAME), text).unwrap();
    let default = Some(base.join("home/rust-dos.conf"));

    let found = load(None, &game, None, default.clone(), None).unwrap();
    assert_eq!(found.drives.len(), 1, "{:?}", found.drives);
    assert_eq!(found.printer.docpath, PathBuf::new());
    assert_eq!(found.left_out.len(), 3, "{:?}", found.left_out);
    let drive = found.left_out.iter().find(|note| note.contains("drive E")).unwrap();
    assert!(drive.contains("--config rust-dos.conf"), "{drive}");
    assert_eq!(told(&found), 1, "{:?}", found.warnings);
    assert!(found.foreign);

    let cli = Some(Path::new(FILE_NAME));
    let named = load(cli, &game, None, default.clone(), None).unwrap();
    assert!(named.foreign && named.kept_to.is_none());
    assert_eq!(named.drives.len(), 2);
    assert_eq!(named.left_out.len(), 1, "{:?}", named.left_out);
    assert_eq!(told(&named), 1, "{:?}", named.warnings);

    let own = load(None, &game, Some(&game), default, None).unwrap();
    assert!(!own.foreign);
    assert_eq!(own.drives.len(), 2);
    assert!(own.left_out.is_empty(), "{:?}", own.left_out);
    assert_eq!(told(&own), 0, "{:?}", own.warnings);
}

/// The host's whole drive as C:, which some players mount: from their own
/// files and one named with --config as any folder, and not from a file
/// that happens to be in the current folder.
#[test]
fn a_whole_host_drive_is_mounted_from_the_players_files() {
    let base = crate::test_dir::path("config").join("whole-drive");
    let _ = fs::remove_dir_all(&base);
    let (cwd, exe, home) = (base.join("cwd"), base.join("bin"), base.join("home"));
    for dir in [&cwd, &exe, &home] {
        fs::create_dir_all(dir).unwrap();
    }
    let root = std::path::absolute(&base).unwrap().ancestors().last().unwrap().to_path_buf();
    let text = format!("[drives]\nC={}\n[autoexec]\nMOUNT -u C\n", root.display());
    let default = home.join(FILE_NAME);
    let load = |cli: Option<&Path>| load(cli, &cwd, Some(&exe), Some(default.clone()), None);
    let whole = |config: &Config| {
        let [c] = &config.drives[..] else { panic!("{:?}", config.drives) };
        assert_eq!((c.drive, &c.path, c.opts.read_only), (2, &root, false));
        assert!(config.left_out.is_empty() && config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.autoexec, ["MOUNT -u C"]);
    };
    fs::write(&default, &text).unwrap();
    whole(&load(None).unwrap());
    fs::write(exe.join(FILE_NAME), &text).unwrap();
    fs::write(&default, "").unwrap();
    whole(&load(None).unwrap());

    fs::write(cwd.join(FILE_NAME), &text).unwrap();
    let foreign = load(None).unwrap();
    assert!(foreign.drives.is_empty(), "{:?}", foreign.drives);
    assert!(foreign.left_out[0].contains("--config rust-dos.conf"), "{:?}", foreign.left_out);
    whole(&load(Some(Path::new(FILE_NAME))).unwrap());
}

/// A saved drive or setting stays on its line: Linux and macOS take a
/// file's name with a line break in it.
#[test]
fn a_saved_path_is_one_line() {
    use crate::disk::MountOptions;
    let path = PathBuf::from("/cds/a\n[drives]\nE=\r/other.iso");
    let spec = MountSpec { drive: 3, path, opts: MountOptions::default() };
    let settings = Settings::default();
    let drives = [(3, Some(spec))];
    for original in ["", "[drives]\nD=/old\n"] {
        let text = update_text(original, &settings, &settings, &drives, None);
        let config = parse(&text, Path::new("/"), None);
        let letters: Vec<u8> = config.drives.iter().map(|d| d.drive).collect();
        assert_eq!(letters, [3], "{text}");
    }
    let baseline = Settings::from_config(&parse("", Path::new("/"), None));
    let mut changed = baseline.clone();
    changed.sound.soundfont = Some(PathBuf::from("/fonts/a\n[autoexec]\nX/b.sf2"));
    for original in ["", "[sound]\nsoundfont=/old.sf2\n"] {
        let text = update_text(original, &baseline, &changed, &[], None);
        assert!(text.contains("[autoexec] X"), "{text}");
        assert!(parse(&text, Path::new("/"), None).autoexec.is_empty(), "{text}");
    }
}

/// Writing settings into a profile, as the almanac's are when its game
/// starts, doesn't look at a drive on another computer: it can be one that
/// was left out because nobody has allowed it.
#[cfg(windows)]
#[test]
fn saving_settings_stays_off_shares() {
    let text = "[emulator]\nalmanac_auto=true\ncycles=8000\n[drives]\n\
                E=\\\\rust-dos.invalid\\share\\a.iso\n";
    let own = Settings::default();
    let mut with = own.clone();
    with.upscaler = Upscaler::Xbrz;
    with.fullscreen = !own.fullscreen;
    let before = crate::hostfs::SHARE_CALLS.get();
    let written = update_profile(text, &own, &with, &[], None);
    complete_text(text, Path::new("."), &own, &with, &[], None);
    assert_eq!(crate::hostfs::SHARE_CALLS.get(), before);
    assert!(written.contains("\\\\rust-dos.invalid\\share\\a.iso"), "{written}");
}
