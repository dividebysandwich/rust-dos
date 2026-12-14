//! GOG's installs of DOS games: their `goggame-*.info` says how GOG's
//! launcher runs DOSBox, with which configuration files, in which
//! directory. Without one, the folder's `dosbox*.conf` files are read.

use super::{Imported, dosbox, host_path};
use serde_json::Value;
use crate::hostfs as fs;
use std::path::{Path, PathBuf};

/// The `goggame-*.info` of the install in `dir`: there, in its `app`
/// folder, or in a folder up to three levels below.
pub fn find_info(dir: &Path) -> Option<PathBuf> {
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..4 {
        let mut next = Vec::new();
        for d in &level {
            let Ok(entries) = fs::read_dir(d) else { continue };
            let mut entries: Vec<_> = entries.into_iter().map(|e| e.path).collect();
            entries.sort();
            if let Some(info) = entries.iter().find(|p| is_info(p)) {
                return Some(info.clone());
            }
            next.extend(entries.into_iter().filter(|p| fs::is_dir(p)));
        }
        level = next;
    }
    None
}

fn is_info(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    name.starts_with("goggame-") && name.ends_with(".info") && fs::is_file(path)
}

/// The DOSBox configuration files of a folder without a GOG info file, in
/// the order DOSBox reads them: GOG's installs start the game with the
/// settings of `dosboxGame.conf` and the commands of
/// `dosboxGame_single.conf` (its other files set up multiplayer or run the
/// game's setup). A folder with a single file has that.
fn conf_files(dir: &Path) -> Vec<PathBuf> {
    let confs: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.path)
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            name.starts_with("dosbox") && name.ends_with(".conf")
        })
        .collect();
    match confs.iter().find(|p| p.to_string_lossy().to_ascii_lowercase().ends_with("_single.conf")) {
        Some(single) => with_base(single),
        None if confs.len() == 1 => confs,
        None => Vec::new(),
    }
}

/// A configuration file of GOG's that adds commands to another's
/// settings (`dosboxGame_single.conf` to `dosboxGame.conf`): both, the
/// settings first. Any other file alone.
pub fn with_base(conf: &Path) -> Vec<PathBuf> {
    let name = conf.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let base = name.rsplit_once('_').map(|(stem, _)| conf.with_file_name(format!("{}.conf", stem)));
    match base.filter(|b| fs::is_file(b) && b.as_path() != conf) {
        Some(base) => vec![base, conf.to_path_buf()],
        None => vec![conf.to_path_buf()],
    }
}

/// Where DOSBox may have run for a folder's configuration: GOG's DOSBOX
/// folder in it, the folder itself, or one up to four levels above it, as
/// collections such as eXoDOS keep each game's configuration in a folder
/// of its own and run DOSBox from their root.
fn bases(dir: &Path) -> Vec<PathBuf> {
    let mut bases = vec![dir.join("DOSBOX"), dir.to_path_buf()];
    bases.extend(dir.ancestors().skip(1).take(4).map(Path::to_path_buf));
    bases
}

/// The name of the game whose DOSBox configuration is in `dir`: the
/// folder's, or its parent's for a folder named after the platform
/// (`Tommy's Manor (1989)\MS-DOS`), as collections sorted by game and
/// then by platform keep the game's files.
fn game_name(dir: &Path) -> String {
    let own = |dir: &Path| dir.file_name().map(|n| n.to_string_lossy().into_owned());
    match own(dir) {
        Some(name) if is_platform_name(&name) => dir.parent().and_then(own).unwrap_or(name),
        Some(name) => name,
        None => "Game".to_string(),
    }
}

/// Whether a folder's name is that of a platform, which collections put
/// each game's files for under the game's own folder.
fn is_platform_name(name: &str) -> bool {
    const PLATFORMS: &[&str] = &[
        "ms-dos",
        "msdos",
        "dos",
        "pc",
        "pc-dos",
        "ibm pc",
        "dosbox",
        "windows",
        "win3x",
        "windows 3.x",
    ];
    PLATFORMS.iter().any(|p| name.eq_ignore_ascii_case(p))
}

/// Import the game in `dir`: a GOG install, or a folder with DOSBox
/// configuration files.
pub fn import(dir: &Path, home: Option<&Path>) -> Result<Imported, String> {
    match find_info(dir) {
        Some(info) => import_info(&info, home),
        None => {
            let confs = conf_files(dir);
            if confs.is_empty() {
                return Err(format!("{}: no GOG game or DOSBox configuration to start it with", dir.display()));
            }
            import_confs(&confs, &bases(dir), &game_name(dir), &[], home, dir)
        }
    }
}

/// Import the game GOG's launcher runs as the primary task of `info`.
fn import_info(info: &Path, home: Option<&Path>) -> Result<Imported, String> {
    let text = fs::read_to_string(info).map_err(|e| format!("{}: {}", info.display(), e))?;
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {}", info.display(), e))?;
    let install = info.parent().unwrap_or(Path::new("."));
    let name = json["name"].as_str().unwrap_or("Game").to_string();
    let tasks = json["playTasks"].as_array().cloned().unwrap_or_default();
    let runs_dosbox = |task: &&Value| task["path"].as_str().is_some_and(|p| p.to_ascii_lowercase().ends_with("dosbox.exe"));
    let found = tasks
        .iter()
        .filter(runs_dosbox)
        .find(|t| t["isPrimary"].as_bool() == Some(true))
        .or_else(|| tasks.iter().find(runs_dosbox));
    let Some(task) = found else {
        return import_windows(info, install, name, &tasks);
    };
    let working_dir = host_path(install, task["workingDir"].as_str().unwrap_or(""));
    let args = crate::mount::tokenize(task["arguments"].as_str().unwrap_or(""))?;
    let copies = support_copies(install);
    let (mut confs, mut commands) = (Vec::new(), Vec::new());
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_ascii_lowercase().as_str() {
            "-conf" => confs.extend(
                args.next()
                    .map(|p| or_support_copy(host_path(&working_dir, p), &copies)),
            ),
            "-c" => commands.extend(args.next().filter(|c| !c.eq_ignore_ascii_case("exit")).cloned()),
            _ => {}
        }
    }
    if confs.is_empty() {
        confs = conf_files(install);
    }
    import_confs(&confs, &[working_dir, install.to_path_buf()], &name, &commands, home, install)
}

/// The folders GOG Galaxy copies into an install after it downloads one:
/// the `supportData` actions of the install's `goggame-*.script` files
/// (the game's and those of its DLC), each a folder of the product's
/// support data (`gog-support\<product id>`, such as its `app` folder
/// with the DOSBox configuration files) and the folder of the install it
/// goes to (`{app}`, the install itself). gogdl, the downloader Heroic
/// uses, runs no script and leaves the files in `gog-support`. Empty
/// without a script.
fn support_copies(install: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut scripts: Vec<PathBuf> = fs::read_dir(install)
        .into_iter()
        .flatten()
        .map(|e| e.path)
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            name.starts_with("goggame-") && name.ends_with(".script") && fs::is_file(p)
        })
        .collect();
    scripts.sort();
    let mut copies = Vec::new();
    for script in scripts {
        let Some(json) = fs::read_to_string(&script)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        else {
            continue;
        };
        let Some(product) = json["productId"].as_str() else {
            continue;
        };
        let support = host_path(install, &format!("gog-support/{product}"));
        let actions = json["actions"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        copies.extend(
            actions
                .iter()
                .map(|action| &action["install"])
                .filter(|install| install["action"].as_str() == Some("supportData"))
                .map(|install| &install["arguments"])
                .filter(|args| args["type"].as_str() == Some("folder"))
                .filter_map(|args| {
                    let source = args["source"].as_str()?.strip_prefix("{supportDir}")?;
                    let target = args["target"].as_str()?.strip_prefix("{app}")?;
                    // What follows the placeholder starts with a slash,
                    // which `host_path` would take for the root on Linux
                    // and macOS.
                    let relative = |p: &str| p.trim_start_matches(['/', '\\']).to_string();
                    Some((
                        host_path(&support, &relative(source)),
                        host_path(install, &relative(target)),
                    ))
                }),
        );
    }
    copies
}

/// The file at `path`, or, while it isn't there, its copy in the support
/// data that GOG Galaxy would have put there (`support_copies`).
fn or_support_copy(path: PathBuf, copies: &[(PathBuf, PathBuf)]) -> PathBuf {
    if fs::is_file(&path) {
        return path;
    }
    copies
        .iter()
        .find_map(|(source, target)| {
            let rel = path.strip_prefix(target).ok()?;
            let copy = host_path(source, &rel.to_string_lossy());
            fs::is_file(&copy).then_some(copy)
        })
        .unwrap_or(path)
}

/// A game GOG starts without DOSBox: the Windows program of its primary
/// task (or its first that runs one), in the built-in Windows, with the
/// install folder as C: and the Windows baseline settings (a Voodoo3, a
/// Pentium II, 128 MB, automatic cycles and Windows 98 SE, as
/// `make_config` uses). The commands go to the task's working folder, or
/// the program's, and run the program by its DOS names (`short_path`)
/// with the task's arguments.
fn import_windows(
    info: &Path,
    install: &Path,
    name: String,
    tasks: &[Value],
) -> Result<Imported, String> {
    let runs_exe = |task: &&Value| {
        task["type"].as_str().is_none_or(|t| t == "FileTask")
            && task["path"]
                .as_str()
                .is_some_and(|p| p.to_ascii_lowercase().ends_with(".exe"))
    };
    let task = tasks
        .iter()
        .filter(runs_exe)
        .find(|t| t["isPrimary"].as_bool() == Some(true))
        .or_else(|| tasks.iter().find(runs_exe))
        .ok_or_else(|| {
            format!(
                "{}: GOG runs this game with neither DOSBox nor a Windows program",
                info.display()
            )
        })?;
    let program = task["path"].as_str().unwrap_or_default();
    let exe = short_path(install, program).ok_or_else(|| {
        format!(
            "{}: the program {} isn't in the install folder",
            info.display(),
            program
        )
    })?;
    let working = task["workingDir"]
        .as_str()
        .map(str::trim)
        .filter(|w| !w.is_empty() && *w != ".");
    let folder = match working {
        Some(dir) => short_path(install, dir).ok_or_else(|| {
            format!(
                "{}: the working folder {} isn't in the install folder",
                info.display(),
                dir
            )
        })?,
        None => exe
            .rsplit_once('\\')
            .map_or(String::new(), |(dir, _)| dir.to_string()),
    };
    let mut autoexec = vec!["C:".to_string(), format!("CD \\{}", folder)];
    let args = task["arguments"]
        .as_str()
        .map(str::trim)
        .unwrap_or_default();
    autoexec.push(if args.is_empty() {
        format!("\\{}", exe)
    } else {
        format!("\\{} {}", exe, args)
    });
    let c = crate::mount::MountSpec {
        drive: crate::disk::DRIVE_C,
        path: install.to_path_buf(),
        opts: Default::default(),
    };
    let mut imported = Imported {
        name,
        drives: vec![c],
        autoexec,
        windows: Some("builtin".to_string()),
        ..Imported::default()
    };
    // Built-in Windows' baseline: a Voodoo3 gives built-in Glide (over
    // GOG's bundled wrappers like nGlide), a Direct3D HAL and OpenGL ES 3
    // acceleration on mobile and handheld hosts.
    for (key, value) in [
        ("machine", "svga_voodoo3"),
        ("cpu", "pentium_ii"),
        ("memsize", "128"),
        ("cycles", "auto"),
        ("win32_version", "98se"),
    ] {
        imported.set("emulator", key, value);
    }
    Ok(imported)
}

/// The DOS names of the path `rel` (relative, `\` or `/` between parts)
/// in the host folder `root`, as the built-in DOS shows a host folder's
/// files (`disk::short_names`), joined by `\`; None when a part isn't
/// there.
fn short_path(root: &Path, rel: &str) -> Option<String> {
    let mut dir = root.to_path_buf();
    let mut parts = Vec::new();
    for part in rel
        .split(['\\', '/'])
        .filter(|p| !p.is_empty() && *p != ".")
    {
        let mut names: Vec<String> = fs::read_dir(&dir)
            .ok()?
            .into_iter()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort_by_key(|n| n.to_ascii_uppercase());
        let short = crate::disk::short_names(&names);
        let at = names.iter().position(|n| n.eq_ignore_ascii_case(part))?;
        dir.push(&names[at]);
        parts.push(short[at].clone());
    }
    Some(parts.join("\\"))
}

/// Import a DOSBox configuration file (with the settings of the file it
/// adds commands to, see `with_base`), relative to its folder.
pub fn import_conf(conf: &Path, home: Option<&Path>) -> Result<Imported, String> {
    let dir = conf.parent().unwrap_or(Path::new("."));
    let stem = conf.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match stem.to_ascii_lowercase().strip_prefix("dosbox") {
        Some(_) if dir.file_name().is_some() => game_name(dir),
        _ => stem,
    };
    import_confs(&with_base(conf), &bases(dir), &name, &[], home, dir)
}

/// The game's folder `c_root` is C: if the files mount none.
fn import_confs(
    confs: &[PathBuf],
    bases: &[PathBuf],
    name: &str,
    commands: &[String],
    home: Option<&Path>,
    c_root: &Path,
) -> Result<Imported, String> {
    let texts = confs
        .iter()
        .map(|p| {
            fs::read(p)
                .map(|b| crate::dosstr::decode_cp437(&b))
                .map_err(|e| format!("{}: {}", p.display(), e))
        })
        .collect::<Result<Vec<String>, String>>()?;
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut imported = dosbox::import_in(&texts, bases, name, home, Some(c_root));
    imported.autoexec.extend(commands.iter().cloned());
    // The game can't start without its C:.
    if let Some(c) = imported
        .drives
        .iter()
        .find(|d| d.drive == crate::disk::DRIVE_C)
        && !fs::exists(&c.path)
    {
        return Err(format!(
            "{}: the configuration mounts C: from {}, which isn't there",
            name,
            c.path.display()
        ));
    }
    if !imported.autoexec.iter().any(|line| runs_something(line)) {
        start_on_c(&mut imported).map_err(|e| format!("{}: {}", name, e))?;
    }
    Ok(imported)
}

/// Whether an `[autoexec]` line does more than set the scene: a line
/// other than a drive change, CD, CLS, ECHO, REM, SET, PATH or PROMPT.
fn runs_something(line: &str) -> bool {
    let command = line.trim_start_matches('@').trim();
    let first = command.split_whitespace().next().unwrap_or("");
    let drive = first.len() == 2 && first.ends_with(':');
    // `CD..`, `ECHO.`, `CD\GAME` and `PATH=C:\` are CD, ECHO and PATH.
    let verb = first
        .split(['.', '\\', '='])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    !(command.is_empty()
        || drive
        || matches!(
            verb.as_str(),
            "cd" | "chdir" | "cls" | "echo" | "rem" | "set" | "path" | "prompt"
        ))
}

/// A configuration that starts no program, as one written for a DOSBox
/// the user runs by hand has it: DOS goes to C:, the game's folder unless
/// the configuration mounts another, and runs the program there when
/// there is just one. Otherwise it waits there, and says that the
/// configuration starts nothing and which programs the folder has. A
/// configuration that goes to another drive or into a folder waits
/// there. Only a configuration without commands or a folder on C: is
/// refused.
fn start_on_c(imported: &mut Imported) -> Result<(), String> {
    let root = imported
        .drives
        .iter()
        .find(|d| d.drive == crate::disk::DRIVE_C)
        .map(|d| d.path.clone())
        .filter(|p| fs::is_dir(p));
    let Some(root) = root else {
        if imported.autoexec.is_empty() {
            return Err("the configuration starts no program".to_string());
        }
        return Ok(());
    };
    let unprefixed = |line: &String| line.trim_start_matches('@').trim().to_ascii_lowercase();
    // The "C:" the importer gives a configuration without commands, or
    // the configuration's own, is kept. A configuration that goes to
    // another drive (a CD's, say) or to a folder of its own is left there.
    let last_drive = imported
        .autoexec
        .iter()
        .map(unprefixed)
        .rfind(|l| l.len() == 2 && l.ends_with(':'));
    let other_drive = match last_drive.as_deref() {
        Some("c:") => false,
        Some(_) => true,
        None => {
            imported.autoexec.push("C:".to_string());
            false
        }
    };
    let moved = other_drive
        || imported
            .autoexec
            .iter()
            .map(unprefixed)
            .any(|l| l.starts_with("cd") || l.starts_with("chdir"));
    let mut programs: Vec<String> = Vec::new();
    if !moved {
        programs = programs_in(&root);
        // The game's program, as a package's is found: setup and install
        // programs beside it don't count.
        if let Some(program) = crate::archive::start_program(&programs) {
            imported.autoexec.push(program);
            return Ok(());
        }
    }
    // The game's name stays out of the command: the shell would take a
    // `%`, `>` or `|` in it as its own.
    imported
        .autoexec
        .push("ECHO The game's configuration starts no program.".to_string());
    if programs.is_empty() {
        imported
            .warnings
            .push("the configuration starts no program".to_string());
    } else {
        let list = programs.join(" ");
        imported
            .autoexec
            .push(format!("ECHO Type the name of one of its programs: {}", list));
        imported.warnings.push(format!(
            "the configuration starts no program: C: has {}",
            list
        ));
    }
    Ok(())
}

/// The programs and batch files in the host folder `root`, by the DOS
/// names the built-in DOS shows them by (`short_path`), sorted.
fn programs_in(root: &Path) -> Vec<String> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.name.to_string_lossy().starts_with('.'))
        .collect();
    entries.sort_by_key(|e| e.name.to_string_lossy().to_ascii_uppercase());
    let names: Vec<String> = entries
        .iter()
        .map(|e| e.name.to_string_lossy().into_owned())
        .collect();
    let short = crate::disk::short_names(&names);
    let mut programs: Vec<String> = entries
        .iter()
        .zip(short)
        .filter(|(e, _)| fs::is_file(&e.path))
        .map(|(_, short)| short)
        .filter(|n| {
            [".EXE", ".COM", ".BAT"]
                .iter()
                .any(|ext| n.to_ascii_uppercase().ends_with(ext))
        })
        .collect();
    programs.sort();
    programs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from("target/test_import_gog").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // As `games::import` gives the folder.
        crate::hostfs::canonicalize_plain(&dir).unwrap()
    }

    #[test]
    fn a_gog_install_is_run_as_its_launcher_runs_it() {
        let dir = scratch("install");
        let game = dir.join("Some Game");
        fs::create_dir_all(game.join("DOSBOX")).unwrap();
        fs::create_dir_all(game.join("cloud_saves")).unwrap();
        fs::write(game.join("goggame-1207658853.info"), r#"{"gameId":"1207658853","name":"Some Game","playTasks":[
            {"category":"document","path":"manual.pdf","type":"FileTask"},
            {"arguments":"-conf \"..\\dosboxGame.conf\" -conf \"..\\dosboxGame_single.conf\" -noconsole -c \"exit\"","isPrimary":true,"path":"DOSBOX\\dosbox.exe","type":"FileTask","workingDir":"DOSBOX"}]}"#).unwrap();
        fs::write(game.join("dosboxGame.conf"), "[cpu]\ncycles=fixed 20000\n").unwrap();
        fs::write(game.join("dosboxGame_single.conf"), "[autoexec]\n@echo off\ncd ..\nmount C \"..\"\nimgmount d \"..\\cloud_saves\\GAME.INS\" -t iso\nc:\ngame\nexit\n").unwrap();
        fs::write(game.join("cloud_saves/game.ins"), "").unwrap();

        assert_eq!(find_info(&dir), Some(game.join("goggame-1207658853.info")));
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.name, "Some Game");
        assert_eq!(imported.drives[0].path, game);
        assert_eq!(imported.drives[1].path, game.join("cloud_saves/game.ins"));
        assert_eq!(imported.autoexec, ["@echo off", "c:", "game"]);
        assert!(imported.settings.iter().any(|(_, k, v)| *k == "cycles" && v == "20000"));
    }

    #[test]
    fn a_gogdl_install_reads_the_configuration_from_its_support_data() {
        // As gogdl installs Warlords II Deluxe: the files the script's
        // supportData action would copy to the install stay in
        // gog-support.
        let game = scratch("gogdl");
        let app = game.join("gog-support/1421600680/app");
        fs::create_dir_all(game.join("DOSBOX")).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::write(
            game.join("goggame-1421600680.info"),
            r#"{"gameId":"1421600680","name":"Warlords II Deluxe","playTasks":[
            {"arguments":"-conf \"..\\dosbox_warlords2.conf\" -conf \"..\\dosbox_warlords2_single.conf\" -noconsole -c \"exit\"",
             "isPrimary":true,"path":"DOSBOX\\dosbox.exe","type":"FileTask","workingDir":"DOSBOX"}]}"#,
        )
        .unwrap();
        fs::write(
            game.join("goggame-1421600680.script"),
            r#"{"actions":[
            {"install":{"action":"supportData","arguments":{"overwrite":true,
             "source":"{supportDir}/app","target":"{app}","type":"folder"}},
             "languages":["*"],"name":"DOSBoxConfig"},
            {"install":{"action":"setRegistry","arguments":{"root":"HKEY_LOCAL_MACHINE",
             "subkey":"Software\\GOG.com\\Games\\1421600680","valueData":"dosbox_warlords2",
             "valueName":"DOSBOXCONF","valueType":"String"}},"name":"DOSBoxConfigLegacy2"}],
            "productId":"1421600680"}"#,
        )
        .unwrap();
        fs::write(
            app.join("dosbox_warlords2.conf"),
            "[cpu]\ncycles=fixed 30000\n",
        )
        .unwrap();
        fs::write(
            app.join("dosbox_warlords2_single.conf"),
            "[autoexec]\n@echo off\nmount c \"..\"\nimgmount d \"..\\game.ins\" -t iso\nc:\nwar2.bat\nexit\n",
        )
        .unwrap();
        fs::write(game.join("game.ins"), "").unwrap();

        let imported = import(&game, None).unwrap();
        assert_eq!(imported.name, "Warlords II Deluxe");
        assert_eq!(imported.drives[0].path, game);
        assert_eq!(imported.drives[1].path, game.join("game.ins"));
        assert_eq!(imported.autoexec, ["@echo off", "c:", "war2.bat"]);
        assert!(
            imported
                .settings
                .iter()
                .any(|(_, k, v)| *k == "cycles" && v == "30000")
        );

        // A file in the install itself, as GOG Galaxy copies it there,
        // goes before the support data's.
        fs::write(
            game.join("dosbox_warlords2.conf"),
            "[cpu]\ncycles=fixed 20000\n",
        )
        .unwrap();
        let imported = import(&game, None).unwrap();
        assert!(
            imported
                .settings
                .iter()
                .any(|(_, k, v)| *k == "cycles" && v == "20000")
        );
    }

    #[test]
    fn a_folder_of_dosbox_files_is_read_without_one() {
        // As GOG's older installs have them, the game in the folder DOSBox
        // was one below.
        let dir = scratch("Descent");
        fs::write(dir.join("dosboxDescent_single.conf"), "[autoexec]\nmount C \"..\\Descent\"\nc:\nDescent.bat\nexit\n").unwrap();
        fs::write(dir.join("dosboxDescent_settings.conf"), "[autoexec]\nmount C \"..\\Descent\"\nc:\nsetup.exe\nexit\n").unwrap();
        fs::write(dir.join("dosboxDescent.conf"), "[cpu]\ncycles=50000\n[autoexec]\n").unwrap();
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.name, "Descent");
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(imported.autoexec, ["c:", "Descent.bat"]);
        assert!(imported.settings.iter().any(|(_, k, v)| *k == "cycles" && v == "50000"));
        // Its setup, from its own file.
        let setup = import_conf(&dir.join("dosboxDescent_settings.conf"), None).unwrap();
        assert_eq!(setup.autoexec, ["c:", "setup.exe"]);
        assert!(import(&scratch("empty"), None).is_err());
    }

    #[test]
    fn a_launcher_menu_keeps_its_code_page_437_characters() {
        // GOG's Warlords II Deluxe draws its menu with ECHO, in box
        // characters of code page 437, which DOSBox prints byte for byte.
        let dir = scratch("menu");
        let single = b"[autoexec]\r\nmount C \"..\\menu\"\r\nc:\r\nECHO \x1B[1;33m\xC9\xCD\xBB\x1B[0m\r\nwar2\r\nexit\r\n";
        fs::write(dir.join("dosboxMenu_single.conf"), single).unwrap();
        fs::write(dir.join("dosboxMenu.conf"), "[cpu]\ncycles=20000\n").unwrap();
        let imported = import(&dir, None).unwrap();
        assert_eq!(
            imported.autoexec,
            ["c:", "ECHO \u{1B}[1;33m╔═╗\u{1B}[0m", "war2"]
        );
        let bytes = crate::dosstr::encode_cp437(&imported.autoexec[1]);
        assert_eq!(bytes, b"ECHO \x1B[1;33m\xC9\xCD\xBB\x1B[0m");
    }

    #[test]
    fn a_gog_windows_game_runs_in_the_built_in_windows() {
        let dir = scratch("windows");
        fs::create_dir_all(dir.join("System Files")).unwrap();
        fs::write(dir.join("System Files/Myth II.exe"), "MZ").unwrap();
        fs::write(
            dir.join("goggame-1207658932.info"),
            r#"{"gameId":"1207658932","name":"Myth II","playTasks":[
            {"category":"document","path":"manual.pdf","type":"FileTask"},
            {"category":"game","isPrimary":true,"path":"System Files\\Myth II.exe",
             "arguments":"-nosound","type":"FileTask","workingDir":""}]}"#,
        )
        .unwrap();
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.name, "Myth II");
        assert_eq!(imported.windows.as_deref(), Some("builtin"));
        assert_eq!(imported.drives.len(), 1);
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(
            imported.autoexec,
            ["C:", r"CD \SYSTEM~1", r"\SYSTEM~1\MYTHII~1.EXE -nosound"]
        );
        let text = imported.profile_text(None);
        assert!(
            text.starts_with("[game]\nname=Myth II\noverlay=true\nwindows=builtin\n"),
            "{}",
            text
        );
        let own = crate::config::parse(&text, Path::new("/"), None);
        assert!(own.warnings.is_empty(), "{:?}", own.warnings);
        assert_eq!(own.game_windows.as_deref(), Some("builtin"));
        assert_eq!(own.machine, Some(crate::video::adapter::Adapter::Voodoo3));
        assert_eq!(own.cpu, Some(crate::cpu::CpuModel::PentiumII));
        assert_eq!(own.memsize, Some(128));
        assert!(matches!(own.cycles, Some(crate::timer::CpuSpeed::Auto(_))));
        assert_eq!(own.win32_version, Some(crate::config::WindowsVersion::Win98Se));
    }

    /// Without a 3D Windows baseline in the imported profile, a GOG Windows
    /// game falls back to SVGA / 486 / 16 MB / Win95: built-in Glide is
    /// absent (so bundled wrappers like nGlide load and fail) and Direct3D
    /// has no HAL.
    #[test]
    fn a_gog_windows_import_prepares_with_voodoo3_and_win98se() {
        let dir = scratch("windows-baseline");
        fs::write(dir.join("CARMA2_HW.EXE"), "MZ").unwrap();
        fs::write(
            dir.join("goggame-1207659963.info"),
            r#"{"gameId":"1207659963","name":"Carmageddon 2","playTasks":[
            {"category":"game","isPrimary":true,"path":"CARMA2_HW.EXE","type":"FileTask"}]}"#,
        )
        .unwrap();
        let imported = import(&dir, None).unwrap();
        let text = imported.profile_text(None);
        let prepared = crate::games::prepare(
            "carmageddon-2",
            &crate::config::Settings::default(),
            &text,
            &dir,
            None,
        )
        .unwrap();
        assert!(prepared.warnings.is_empty(), "{:?}", prepared.warnings);
        assert_eq!(prepared.settings.win32, crate::config::Win32Mode::On);
        assert_eq!(prepared.settings.machine, crate::video::adapter::Adapter::Voodoo3);
        assert!(prepared.settings.voodoo_board().is_some());
        assert!(crate::render::host::wants_opengl(&prepared.settings));
        assert_eq!(prepared.settings.cpu_model(), crate::cpu::CpuModel::PentiumII);
        assert_eq!(prepared.settings.memory_mb(), 128);
        assert!(matches!(prepared.settings.cycles, crate::timer::CpuSpeed::Auto(_)));
        assert_eq!(prepared.settings.win32_version, crate::config::WindowsVersion::Win98Se);
    }

    #[test]
    fn a_gog_windows_game_starts_in_its_working_folder() {
        let dir = scratch("windows-working");
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::create_dir_all(dir.join("Data")).unwrap();
        fs::write(dir.join("bin/game.exe"), "MZ").unwrap();
        fs::write(
            dir.join("goggame-1.info"),
            r#"{"name":"Game","playTasks":[
            {"isPrimary":true,"path":"bin/game.exe","type":"FileTask","workingDir":"Data"}]}"#,
        )
        .unwrap();
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.autoexec, ["C:", r"CD \DATA", r"\BIN\GAME.EXE"]);
        fs::write(
            dir.join("goggame-1.info"),
            r#"{"name":"Game","playTasks":[
            {"isPrimary":true,"path":"missing.exe","type":"FileTask"}]}"#,
        )
        .unwrap();
        assert!(
            import(&dir, None)
                .unwrap_err()
                .contains("missing.exe isn't in the install folder")
        );
        fs::write(
            dir.join("goggame-1.info"),
            r#"{"name":"Game","playTasks":[
            {"isPrimary":true,"path":"readme.txt","type":"FileTask"}]}"#,
        )
        .unwrap();
        assert!(
            import(&dir, None)
                .unwrap_err()
                .contains("neither DOSBox nor a Windows program")
        );
    }

    /// A game's files in a folder named after the platform, under one
    /// named after the game, with a DOSBox-X configuration beside them, as
    /// a collection sorted by game and then by platform keeps them.
    fn platform_folder(name: &str, conf: &str, programs: &[&str]) -> PathBuf {
        let dir = scratch(name).join("Tommy's Manor (1989)").join("MS-DOS");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("dosbox-x.conf"), conf).unwrap();
        fs::write(dir.join("TOMMANOR.DOC"), "").unwrap();
        for program in programs {
            fs::write(dir.join(program), "MZ").unwrap();
        }
        dir
    }

    #[test]
    fn a_platform_folder_is_named_after_the_game() {
        let conf = "[sdl]\noutput=opengl\n[autoexec]\nmount c .\nc:\nTOMMANOR\n";
        let dir = platform_folder("platform-named", conf, &["TOMMANOR.EXE", "TOMMYS.EXE"]);
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.name, "Tommy's Manor (1989)");
        assert_eq!(imported.drives.len(), 1);
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(imported.autoexec, ["c:", "TOMMANOR"]);
        // The same from the configuration file itself.
        let imported = import_conf(&dir.join("dosbox-x.conf"), None).unwrap();
        assert_eq!(imported.name, "Tommy's Manor (1989)");
        // A game's own folder keeps its name.
        let plain = scratch("platform-named-plain").join("TOMMANOR");
        fs::create_dir_all(&plain).unwrap();
        fs::write(plain.join("dosbox.conf"), conf).unwrap();
        assert_eq!(import(&plain, None).unwrap().name, "TOMMANOR");
    }

    #[test]
    fn a_configuration_that_starts_nothing_starts_the_one_program() {
        let conf = "[cpu]\ncycles=3000\n[autoexec]\n@echo off\n";
        let dir = platform_folder("starts-one", conf, &["TOMMANOR.EXE"]);
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(imported.autoexec, ["C:", "@echo off", "TOMMANOR.EXE"]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        // Its setup and install programs beside it don't count.
        let dir = platform_folder(
            "starts-one-of-setup",
            conf,
            &["TOMMANOR.EXE", "SETUP.EXE", "INSTALL.BAT"],
        );
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.autoexec, ["C:", "@echo off", "TOMMANOR.EXE"]);
    }

    #[test]
    fn a_configuration_that_starts_nothing_waits_among_several_programs() {
        // No [autoexec] at all, and a folder of several programs: DOS
        // waits in it and names them, rather than guess.
        let dir = platform_folder(
            "starts-none",
            "[cpu]\ncycles=3000\n",
            &["TOMMANOR.EXE", "TOMMYS.EXE", "BUGS!.EXE"],
        );
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.name, "Tommy's Manor (1989)");
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(
            imported.autoexec,
            [
                "C:",
                "ECHO The game's configuration starts no program.",
                "ECHO Type the name of one of its programs: BUGS!.EXE TOMMANOR.EXE TOMMYS.EXE",
            ]
        );
        assert_eq!(imported.warnings.len(), 1);
        // A folder without programs: DOS waits in it all the same.
        let empty = platform_folder("starts-none-empty", "[cpu]\ncycles=3000\n", &[]);
        let imported = import(&empty, None).unwrap();
        assert_eq!(
            imported.autoexec,
            ["C:", "ECHO The game's configuration starts no program."]
        );
    }

    #[test]
    fn a_configuration_that_goes_to_another_drive_waits_there() {
        let conf = "[autoexec]\nmount d .\nd:\n";
        let dir = platform_folder("starts-on-d", conf, &["TOMMANOR.EXE"]);
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.autoexec.len(), 3, "{:?}", imported.autoexec);
        assert_eq!(imported.autoexec[..2], ["C:", "d:"]);
        assert!(imported.autoexec[2].starts_with("ECHO "), "{:?}", imported.autoexec);
    }

    #[test]
    fn only_some_autoexec_lines_start_nothing() {
        for line in [
            "c:",
            "@C:",
            "cd tommano",
            "CD..",
            "cd\\game",
            "cls",
            "@echo off",
            "ECHO.",
            "rem x",
            "SET BLASTER=A220 I7 D1 T6",
            "path=c:\\;z:\\",
            "PROMPT $p$g",
            "",
        ] {
            assert!(!runs_something(line), "{}", line);
        }
        for line in [
            "TOMMANOR",
            "@TOMMANOR",
            "C:\\GAME\\GO.EXE",
            "call go.bat",
            "cdplayer",
            "SETUP.EXE",
        ] {
            assert!(runs_something(line), "{}", line);
        }
    }

    #[test]
    fn a_game_moved_out_of_its_collection_finds_its_folder() {
        // A collection's configuration, whose MOUNT starts at the
        // collection's root, beside the game's files in a folder of their
        // own: what the end of that path names is C:.
        let conf = concat!(
            "[autoexec]\n@echo off\n",
            "mount c \".\\Collection\\Tommy's Manor (1989)\\MS-DOS\"\n",
            "c:\nchcp 437\ncls\ntommanor.exe\nexit\n",
        );
        let dir = platform_folder("moved", conf, &["TOMMANOR.EXE", "TOMMYS.EXE"]);
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.name, "Tommy's Manor (1989)");
        assert_eq!(imported.drives.len(), 1);
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(
            imported.autoexec,
            ["@echo off", "c:", "cls", "tommanor.exe"]
        );
        // The log says that the path the line gives isn't where the game
        // is: the whole paths tried, the folder used and the end that
        // found it.
        let [warning] = imported.warnings.as_slice() else {
            panic!("{:?}", imported.warnings)
        };
        let written = dir.join("Collection").join("Tommy's Manor (1989)").join("MS-DOS");
        assert!(warning.starts_with("[autoexec] mount c "), "{}", warning);
        assert!(warning.contains(&written.display().to_string()), "{}", warning);
        assert!(
            warning.contains(&format!(
                "; {} is used, found by the path's end Tommy's Manor (1989)\\MS-DOS",
                dir.display()
            )),
            "{}",
            warning
        );
        // In the collection, the whole path is found, and nothing is said.
        let root = dir.parent().unwrap().parent().unwrap();
        let kept = root.join("Collection/Tommy's Manor (1989)/MS-DOS");
        fs::create_dir_all(&kept).unwrap();
        let imported = import(&dir, None).unwrap();
        assert_eq!(imported.drives[0].path, kept);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    }

    #[test]
    fn a_c_drive_that_isnt_there_is_refused() {
        let conf =
            "[autoexec]\nmount c \".\\Collection\\Another Game (1990)\\MS-DOS\\GAME\"\nc:\ngame\n";
        let dir = platform_folder("not-there", conf, &["TOMMANOR.EXE"]);
        let e = import(&dir, None).unwrap_err();
        assert!(
            e.starts_with("Tommy's Manor (1989): the configuration mounts C: from "),
            "{}",
            e
        );
        assert!(e.ends_with("GAME, which isn't there"), "{}", e);
    }
}
