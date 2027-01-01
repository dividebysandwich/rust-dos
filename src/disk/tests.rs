use super::*;
use crate::hostfs::tests::link_folder;
use std::fs;

/// PSP that owns the files the tests open.
pub(super) const PSP: u16 = 0x1000;

/// A fresh scratch directory for one test, deleted with the test
/// process's folder.
pub(super) fn scratch(name: &str) -> PathBuf {
    let dir = crate::test_dir::path("disk").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn cdrom() -> MountOptions {
    MountOptions {
        kind: DriveKind::CdRom,
        ..Default::default()
    }
}

#[test]
fn parse_drive_prefix_handles_letters_and_non_ascii() {
    assert_eq!(parse_drive_prefix("d:\\X"), (Some(3), "\\X"));
    assert_eq!(parse_drive_prefix("FILE.TXT"), (None, "FILE.TXT"));
    assert_eq!(parse_drive_prefix("\u{FFFD}:X"), (None, "\u{FFFD}:X"));
    assert_eq!(parse_drive_prefix("é"), (None, "é"));
    assert_eq!(parse_drive_prefix(""), (None, ""));
}

#[test]
fn a_name_ending_in_a_slash_is_told_from_a_root() {
    assert!(ends_in_separator(r"C:\DOMINUS\DATA\"));
    assert!(ends_in_separator("C:/DOMINUS/DATA/"));
    assert!(ends_in_separator(r"DATA\"));
    assert!(ends_in_separator(r"C:DATA\"));
    assert!(!ends_in_separator(r"C:\"));
    assert!(!ends_in_separator("/"));
    assert!(!ends_in_separator("C:"));
    assert!(!ends_in_separator(r"C:\DATA"));
    assert!(!ends_in_separator(""));
}

/// The host folder is left as it was by a create or an open of a name
/// that ends in a slash: path not found, and no file named after the
/// folder (Dominus's installer, through PKUNZIP).
#[test]
fn create_and_open_refuse_a_name_ending_in_a_slash() {
    let base = scratch("trailing_slash");
    fs::create_dir_all(base.join("EXD")).unwrap();
    fs::write(base.join("EXF.TXT"), b"file").unwrap();
    let mut disk = DiskController::new(base.clone());

    assert_eq!(disk.create_file(r"C:\NEWD\", PSP), Err(0x03));
    assert_eq!(disk.create_file("C:/DOMINUS/DATA/", PSP), Err(0x03));
    assert_eq!(disk.create_new_file(r"C:\EXD\", PSP), Err(0x03));
    assert_eq!(disk.create_file(r"C:\EXF.TXT\", PSP), Err(0x03));
    assert_eq!(disk.open_file(r"C:\EXF.TXT\", 0, PSP), Err(0x03));
    assert_eq!(disk.open_file(r"C:\NEWD\", 2, PSP), Err(0x03));
    assert!(!base.join("NEWD").exists());
    assert!(!base.join("DOMINUS").exists());
    assert_eq!(fs::read(base.join("EXF.TXT")).unwrap(), b"file");
}

/// COMMAND's `ECHO X > A:\NEWR\` makes no NEWR on MS-DOS 6.22, and
/// `ECHO Y > A:\EXF.TXT\` leaves the file as it was; a redirection's
/// file and COPY's are written whole (`write_whole_file`).
#[test]
fn a_whole_file_isnt_written_by_a_name_ending_in_a_slash() {
    let base = scratch("trailing_slash_whole");
    fs::write(base.join("EXF.TXT"), b"ORIG").unwrap();
    let mut disk = DiskController::new(base.clone());

    assert_eq!(disk.write_whole_file(r"C:\NEWR\", b"X", None), Err(0x03));
    assert_eq!(disk.write_whole_file(r"C:\EXF.TXT\", b"Y", None), Err(0x03));
    assert!(!base.join("NEWR").exists());
    assert_eq!(fs::read(base.join("EXF.TXT")).unwrap(), b"ORIG");
}

/// `>>` adds to what the file has, in place of the ^Z it ends with.
#[test]
fn an_append_goes_after_what_the_file_has() {
    let base = scratch("append");
    let mut disk = DiskController::new(base.clone());
    for (had, has) in [(&b"one\x1A"[..], "onetwo"), (b"one", "onetwo"), (b"", "two")] {
        fs::write(base.join("A.TXT"), had).unwrap();
        assert_eq!(disk.append_to_file(r"C:\A.TXT", b"two"), Ok(()));
        assert_eq!(fs::read_to_string(base.join("A.TXT")).unwrap(), has);
    }
    // More than one write call takes.
    assert_eq!(disk.append_to_file(r"C:\A.TXT", &[b'x'; 100_000]), Ok(()));
    assert_eq!(fs::read(base.join("A.TXT")).unwrap().len(), 100_003);
}

/// A frontend that keeps what it is given, as a C stream does, and finds
/// the disk full only when it is asked to write it out.
struct Late;

struct LateFile(std::io::Cursor<Vec<u8>>);

impl Read for LateFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for LateFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::StorageFull.into())
    }
}

impl Seek for LateFile {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

impl hostfs::Handle for LateFile {
    fn len(&mut self) -> std::io::Result<u64> {
        Ok(self.0.get_ref().len() as u64)
    }

    fn set_len(&mut self, len: u64) -> std::io::Result<()> {
        self.0.get_mut().resize(len as usize, 0);
        Ok(())
    }
}

/// Its one file is `A.TXT`.
impl hostfs::Backend for Late {
    fn open(&self, _path: &Path, _mode: hostfs::Mode) -> std::io::Result<Box<dyn hostfs::Handle>> {
        Ok(Box::new(LateFile(std::io::Cursor::new(b"old".to_vec()))))
    }

    fn metadata(&self, path: &Path) -> std::io::Result<hostfs::Meta> {
        let (is_dir, len) = match hostfs::layer_path(path).as_str() {
            "" => (true, 0),
            "A.TXT" => (false, 3),
            _ => return Err(std::io::ErrorKind::NotFound.into()),
        };
        Ok(hostfs::Meta {
            is_dir,
            len,
            modified: None,
            readonly: false,
        })
    }

    fn read_dir(&self, _path: &Path) -> std::io::Result<Vec<hostfs::Listed>> {
        Ok(vec![hostfs::Listed {
            name: "A.TXT".into(),
            is_dir: false,
            len: None,
        }])
    }

    fn create_dir(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }

    fn remove_file(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }

    fn remove_dir(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }

    fn rename(&self, _from: &Path, _to: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
}

/// An append that never reaches the disk fails: the shell says so, where
/// the text would be gone without a word.
#[test]
fn an_append_that_isnt_written_out_fails() {
    let layer = hostfs::add_layer(std::sync::Arc::new(Late));
    let mut disk = DiskController::new(layer.root().to_path_buf());
    assert_eq!(disk.append_to_file(r"C:\A.TXT", b"x"), Err(0x05));
}

/// A file that is replaced (`replace_whole_file`) is whole at any time,
/// but one that a program has open changes for its handle too.
#[test]
fn a_replaced_file_changes_for_an_open_handle() {
    let base = scratch("replace_open");
    fs::write(base.join("A.INI"), b"old").unwrap();
    let mut disk = DiskController::new(base.clone());
    assert_eq!(disk.replace_whole_file(r"C:\A.INI", b"new"), Ok(()));
    assert_eq!(fs::read(base.join("A.INI")).unwrap(), b"new");
    let file = disk.open_file(r"C:\A.INI", 0, PSP).unwrap();
    assert_eq!(disk.replace_whole_file(r"C:\A.INI", b"newer"), Ok(()));
    assert_eq!(disk.read_file(file, 10).unwrap(), b"newer");
    disk.close_file(file);
    let left: Vec<_> = fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["A.INI"]);
}

#[test]
fn a_device_name_may_end_in_a_colon() {
    assert_eq!(char_device("NUL"), Some(CharDevice::Nul));
    assert_eq!(char_device("nul:"), Some(CharDevice::Nul));
    assert_eq!(char_device("C:\\GAMES\\CON:"), Some(CharDevice::Con));
    assert_eq!(char_device("lpt1:"), Some(CharDevice::Prn));
    assert_eq!(char_device("COM2: "), Some(CharDevice::Com2));
    assert_eq!(char_device("D:NUL"), Some(CharDevice::Nul));
    assert_eq!(char_device("C:"), None);
    assert_eq!(char_device("NULL:"), None);
    assert_eq!(char_device("NUL::"), None);

    // INT 21h opens the device, and its file table entry is named for it
    // alone, as when it is opened as "NUL".
    let mut disk = DiskController::new(scratch("device_colon"));
    let h = disk.open_file("nul:", 1, PSP).unwrap();
    assert_eq!(disk.handle_device(h), Some(CharDevice::Nul));
    assert_eq!(&disk.sft_entry(h).unwrap().name, b"NUL        ");
    assert!(disk.open_file("EMMXXXX0:", 0, PSP).is_err());
    disk.emm_device = true;
    let h = disk.open_file("EMMXXXX0:", 0, PSP).unwrap();
    assert_eq!(disk.handle_device(h), Some(CharDevice::Emm));
    assert_eq!(&disk.sft_entry(h).unwrap().name, b"EMMXXXX0   ");
}

/// Windows drops the dots a name starts with before it makes the short
/// name. Names with a dot first are numbered after the others, so the
/// names that host drives gave before they listed them stay the same:
/// "gitignore old.txt" keeps GITIGN~1.TXT beside ".gitignore".
#[test]
fn names_starting_with_a_dot_get_short_names_after_the_others() {
    let names = [
        ".256",
        "..foo",
        ".a.b",
        ".gitignore",
        ".gitignore2",
        "256",
        "gitignore old.txt",
    ];
    assert_eq!(
        short_names(&names),
        [
            "256~1",
            "FOO~1",
            "A~1.B",
            "GITIGN~1",
            "GITIGN~2",
            "256",
            "GITIGN~1.TXT"
        ]
    );
}

/// Windows 98 SE turns each of + , ; = [ ] into "_", in the start of
/// the name, its extension and its first character, and drops spaces
/// (fixtures/probe-host-aliases, results-commas-win98se-86box.txt). Each
/// name is alone in its folder there.
#[test]
fn characters_an_8_3_name_may_not_have_become_underscores() {
    let probed = [
        ("Square Soft, Inc", "SQUARE~1"),
        ("x, y", "X_Y~1"),
        ("a,b", "A_B~1"),
        ("c+d", "C_D~1"),
        ("e;f", "E_F~1"),
        ("g=h", "G_H~1"),
        ("i[j]", "I_J_~1"),
        (",lead", "_LEAD~1"),
        ("a,b.txt", "A_B~1.TXT"),
        ("Note, two.doc", "NOTE_T~1.DOC"),
        ("q.t,x", "Q~1.T_X"),
    ];
    for (long, alias) in probed {
        assert_eq!(short_names(&[long]), [alias], "{long}");
    }
    // main's rule, which DOSBox launchers' names follow, drops them.
    assert_eq!(dosbox_short_names(&["x, y"]), ["XY~1"]);
}

/// A host folder's entries with those characters are found by the
/// aliases Windows gives them, and by those main gave them.
#[test]
fn names_with_underscored_characters_are_found_by_their_aliases() {
    let base = scratch("underscored_names");
    fs::create_dir_all(base.join("Square Soft, Inc/Game Dir")).unwrap();
    fs::write(base.join("Square Soft, Inc/Game Dir/q.t,x"), b"q").unwrap();
    fs::create_dir_all(base.join("x, y")).unwrap();
    fs::write(base.join("x, y/Note, two.doc"), b"n").unwrap();
    let disk = DiskController::new(base.clone());

    let q = disk.resolve_path(r"C:\SQUARE~1\GAMEDI~1\Q~1.T_X").unwrap();
    assert!(q.ends_with("Square Soft, Inc/Game Dir/q.t,x"));
    let note = disk.resolve_path(r"C:\X_Y~1\NOTE_T~1.DOC").unwrap();
    assert!(note.ends_with("x, y/Note, two.doc"));
    let names: Vec<String> =
        disk.list_directory(r"C:\*.*", 0x10).unwrap().into_iter().map(|e| e.filename).collect();
    assert!(names.contains(&"X_Y~1".to_string()), "{names:?}");
    // main's aliases of the same entries.
    let old = disk.resolve_path(r"C:\XY~1\NOTETW~1.DOC").unwrap();
    assert!(old.ends_with("x, y/Note, two.doc"));
    let _ = fs::remove_dir_all(base);
}

/// Long names get the first ~N that makes a whole 8.3 name no other
/// entry has, as Windows 98 SE's GetShortPathNameA gives them for files
/// made in this order (fixtures/probe-host-aliases): the number counts
/// per start and extension together.
#[test]
fn long_names_get_windows_short_names() {
    let names = [
        "Day Of The Tentacle.BIN",
        "Day Of The Tentacle.cue",
        "readme.txt",
        "Cargo.toml",
        "two.dots.txt",
        "ABCDEF~1.TXT",
        "abcdefghij.txt",
    ];
    assert_eq!(
        short_names(&names),
        [
            "DAYOFT~1.BIN",
            "DAYOFT~1.CUE",
            "README.TXT",
            "CARGO~1.TOM",
            "TWODOT~1.TXT",
            "ABCDEF~1.TXT",
            "ABCDEF~2.TXT",
        ]
    );
    let demise = [
        "DEMISE Internet Server.exe",
        "DemiseAnim.ocx",
        "DemiseBmp.dll",
        "DemisePatch.exe",
        "DemiseSec.dll",
    ];
    assert_eq!(
        short_names(&demise),
        ["DEMISE~1.EXE", "DEMISE~1.OCX", "DEMISE~1.DLL", "DEMISE~2.EXE", "DEMISE~2.DLL"]
    );
}

/// DOSBox's rule, which host folders followed before Windows', counts
/// ~N per start of the name whatever the extension. DOSBox's
/// configurations and programs installed before may name files by it.
#[test]
fn dosbox_short_names_count_per_start() {
    let names = ["Day Of The Tentacle.BIN", "Day Of The Tentacle.cue", "abcdefghij.txt"];
    assert_eq!(dosbox_short_names(&names), ["DAYOFT~1.BIN", "DAYOFT~2.CUE", "ABCDEF~1.TXT"]);
}

/// Programs see Windows' aliases, and a path or a search by the alias
/// DOSBox's rule gave still finds the file, as one installed under
/// rust-dos before Windows' rule may have kept it: Demise's registry
/// names DemiseAnim.ocx by an alias made that way.
#[test]
fn host_files_are_found_by_long_and_short_name() {
    let base = scratch("short_names");
    fs::create_dir_all(base.join("CD")).unwrap();
    fs::write(base.join("CD/Day Of The Tentacle.BIN"), b"bin").unwrap();
    fs::write(base.join("CD/Day Of The Tentacle.cue"), b"cue").unwrap();
    let mut disk = DiskController::new(base.clone());

    let cue = disk.resolve_path(r"C:\CD\DAYOFT~1.CUE").unwrap();
    assert!(cue.ends_with("CD/Day Of The Tentacle.cue"));
    let bin = disk.resolve_path(r"\cd\day of the tentacle.bin").unwrap();
    assert!(bin.ends_with("CD/Day Of The Tentacle.BIN"));
    let names: Vec<String> = disk
        .list_directory(r"C:\CD\*.*", 0x10)
        .unwrap()
        .into_iter()
        .map(|e| e.filename)
        .collect();
    assert_eq!(names, ["..", ".", "DAYOFT~1.BIN", "DAYOFT~1.CUE"]);
    // Without the directory attribute, files alone.
    let files: Vec<String> =
        disk.list_directory(r"C:\CD\*.*", 0).unwrap().into_iter().map(|e| e.filename).collect();
    assert_eq!(files, ["DAYOFT~1.BIN", "DAYOFT~1.CUE"]);

    // DOSBox's alias of the cue sheet finds it, by its path and by a
    // search, which lists it by the alias it has.
    let old = disk.resolve_path(r"C:\CD\DAYOFT~2.CUE").unwrap();
    assert!(old.ends_with("CD/Day Of The Tentacle.cue"));
    let found: Vec<String> = disk
        .list_directory(r"C:\CD\DAYOFT~2.CUE", 0)
        .unwrap()
        .into_iter()
        .map(|e| e.filename)
        .collect();
    assert_eq!(found, ["DAYOFT~1.CUE"]);
    let h = disk.open_file(r"C:\CD\DAYOFT~2.CUE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 3).unwrap(), b"cue");
    // The Win32 and LFN calls that match names themselves find it too.
    assert_eq!(
        disk.old_alias_entry(r"C:\CD", "DAYOFT~2.CUE"),
        Some(("Day Of The Tentacle.cue".to_string(), "DAYOFT~1.CUE".to_string()))
    );
}

/// DOSBox's aliases are numbered once, when the run first reads the
/// folder, as DOSBox's cache numbers them: ABCDEF~4.TXT is "Abcdef d.txt"
/// after "Abcdef 0.zip" is made too, where DOSBox's rule over the names the
/// folder has then would give it to "Abcdef c.txt".
#[test]
fn dosbox_aliases_keep_their_numbers_when_a_name_is_made() {
    let base = scratch("dosbox_alias_numbers");
    for name in ["Abcdef a.dat", "Abcdef b.txt", "Abcdef c.txt", "Abcdef d.txt"] {
        fs::write(base.join(name), name.as_bytes()).unwrap();
    }
    let mut disk = DiskController::new(base.clone());
    assert!(disk.resolve_path(r"C:\ABCDEF~4.TXT").unwrap().ends_with("Abcdef d.txt"));
    disk.long_name_call(|disk| {
        let made = disk.create_file(r"C:\Abcdef 0.zip", PSP).unwrap();
        disk.close_file(made);
    });
    assert_eq!(alias_in(&disk, r"C:\", "Abcdef 0.zip"), "ABCDEF~1.ZIP");
    assert!(disk.resolve_path(r"C:\ABCDEF~4.TXT").unwrap().ends_with("Abcdef d.txt"));
}

/// Where an alias is an entry's by Windows' rule and another's by
/// DOSBox's, it is the entry Windows gives it: "Abcdef c.txt" is
/// ABCDEF~2.TXT by Windows' rule, which DOSBox's gives "Abcdef b.txt".
/// ABCDEF~3.TXT, DOSBox's name for "Abcdef c.txt", finds it.
#[test]
fn an_alias_both_rules_make_is_windows_entry() {
    let base = scratch("alias_conflict");
    for name in ["Abcdef a.dat", "Abcdef b.txt", "Abcdef c.txt"] {
        fs::write(base.join(name), name.as_bytes()).unwrap();
    }
    let disk = DiskController::new(base.clone());
    let at = |alias: &str| disk.resolve_path(&format!(r"C:\{alias}")).unwrap();
    assert!(at("ABCDEF~1.DAT").ends_with("Abcdef a.dat"));
    assert!(at("ABCDEF~1.TXT").ends_with("Abcdef b.txt"));
    assert!(at("ABCDEF~2.TXT").ends_with("Abcdef c.txt"));
    // DOSBox's names that Windows' rule gives no entry.
    assert!(at("ABCDEF~3.TXT").ends_with("Abcdef c.txt"));
    let files: Vec<String> =
        disk.list_directory(r"C:\ABCDEF~2.TXT", 0).unwrap().into_iter().map(|e| e.filename).collect();
    assert_eq!(files, ["ABCDEF~2.TXT"]);
}

/// A name that starts with a dot is a long name on Windows 95, with a
/// short name made from what follows the dot. Myth: The Fallen Lords
/// keeps its 256-color collections in "tags\local\.256", and its 1.3
/// patch copies that folder by listing the one above it. The files of
/// the host and of Rust-DOS itself stay out of sight.
#[test]
fn a_host_name_starting_with_a_dot_is_listed() {
    let base = scratch("dot_names");
    fs::create_dir_all(base.join("TAGS/.256")).unwrap();
    fs::create_dir_all(base.join("TAGS/BINA")).unwrap();
    fs::write(base.join("TAGS/.256/ingo"), b"art").unwrap();
    for private in [
        ".rust-dos-deleted",
        ".DS_Store",
        "._BINA",
        ".SAVE.rust-dos-partial",
    ] {
        fs::write(base.join("TAGS").join(private), b"x").unwrap();
    }
    let mut disk = DiskController::new(base.clone());

    let names: Vec<String> = disk
        .list_directory(r"C:\TAGS\*.*", 0x10)
        .unwrap()
        .into_iter()
        .map(|e| e.filename)
        .collect();
    assert_eq!(names, ["..", ".", "256~1", "BINA"]);
    assert!(disk.is_file(r"C:\TAGS\.256\INGO"));
    assert!(disk.is_file(r"C:\TAGS\256~1\INGO"));
    assert!(
        disk.resolve_path(r"C:\TAGS\256~1")
            .unwrap()
            .ends_with("TAGS/.256")
    );
    assert!(!disk.is_file(r"C:\TAGS\.DS_Store"));
    assert!(!disk.is_file(r"C:\TAGS\.rust-dos-deleted"));
    assert!(disk.open_file(r"C:\TAGS\._BINA", 0, PSP).is_err());
}

/// The host's own files are out of reach by any name and any call: in a
/// folder that holds nothing else, in another case, and to create,
/// rename, delete or change. An overlay's list of deleted names stays
/// as Rust-DOS wrote it.
#[test]
fn the_hosts_own_files_cant_be_reached_by_name() {
    let base = scratch("dot_private");
    fs::create_dir_all(base.join("ONLY")).unwrap();
    fs::write(base.join("ONLY/.DS_Store"), b"finder").unwrap();
    fs::write(base.join(".rust-dos-deleted"), b"list").unwrap();
    fs::write(base.join("GAME.DAT"), b"data").unwrap();
    let mut disk = DiskController::new(base.clone());

    assert!(!disk.is_file(r"C:\ONLY\.DS_Store"));
    assert!(disk.open_file(r"C:\ONLY\.DS_Store", 0, PSP).is_err());
    assert!(!disk.is_file(r"C:\.RUST-DOS-DELETED"));
    assert!(disk.create_file(r"C:\.rust-dos-deleted", PSP).is_err());
    assert!(disk.create_file(r"C:\.Rust-Dos-Deleted", PSP).is_err());
    assert!(disk.create_file(r"C:\ONLY\.ds_store", PSP).is_err());
    assert!(
        disk.rename_file(r"C:\GAME.DAT", r"C:\.rust-dos-deleted")
            .is_err()
    );
    assert!(disk.rename_file(r"C:\GAME.DAT", r"C:\.DS_Store").is_err());
    assert!(disk.delete_file(r"C:\.rust-dos-deleted").is_err());
    assert!(
        disk.set_file_attribute(r"C:\.rust-dos-deleted", 0x01)
            .is_err()
    );
    assert!(disk.create_directory(r"C:\.Trashes").is_err());
    // The Windows host's own short name for the list, where the volume
    // makes them.
    assert!(!disk.is_file(r"C:\RUST-D~1"));
    assert!(disk.open_file(r"C:\RUST-D~1", 0, PSP).is_err());
    assert_eq!(fs::read(base.join(".rust-dos-deleted")).unwrap(), b"list");
    assert_eq!(fs::read(base.join("ONLY/.DS_Store")).unwrap(), b"finder");
    assert!(base.join("GAME.DAT").is_file());
}

/// A dot that ends a name leaves its extension empty, as DOS packs it:
/// Menzoberranzan opens its palette as "COLORS.", the file COLORS. The
/// root is a verbatim path on Windows (`\\?\`), where the host keeps the
/// dot and finds nothing.
#[test]
fn a_dot_that_ends_a_name_leaves_its_extension_empty() {
    let base = scratch("trailing_dot");
    fs::create_dir_all(base.join("GAME")).unwrap();
    fs::write(base.join("COLORS"), b"palette").unwrap();
    fs::write(base.join("GAME/INIT"), b"init").unwrap();
    let mut disk = DiskController::new(base.clone());

    let h = disk.open_file("COLORS.", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"palette");
    disk.close_file(h);
    let h = disk.open_file(r"C:\GAME.\INIT.", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"init");
    disk.close_file(h);
    assert!(disk.is_file("colors."));
    assert_eq!(disk.get_file_attribute("COLORS."), Ok(0x20));
    assert_eq!(disk.qualify_path("COLORS.").as_deref(), Some(r"C:\COLORS"));

    // A file created by such a name gets the name without the dot.
    let h = disk.create_file("NEW.", PSP).unwrap();
    disk.close_file(h);
    assert!(base.join("NEW").is_file());
    assert_eq!(disk.open_file("MISSING.", 0, PSP), Err(0x02));

    // So do a directory made and a file renamed by such a name.
    disk.create_directory("SAVES.").unwrap();
    assert!(base.join("SAVES").is_dir());
    disk.rename_file("NEW", r"SAVES\MOVED.").unwrap();
    assert!(base.join("SAVES/MOVED").is_file());
    assert!(disk.is_file(r"SAVES\MOVED"));

    // "." and ".." padded with spaces are still themselves.
    assert_eq!(disk.qualify_path(r"GAME\.. \COLORS").as_deref(), Some(r"C:\COLORS"));
    assert_eq!(disk.qualify_path(r"GAME\. \INIT").as_deref(), Some(r"C:\GAME\INIT"));
}

/// DOS's calls cut each part of a path to 8.3, as DOS packs a name into
/// a directory entry's 8 and 3 characters. Redguard opens
/// "SYSTEM\MM_SLIDER.GXA", which is MM_SLIDE.GXA on its disc and in the
/// folder its setup makes. A Win32 call takes the name as it is.
#[test]
fn dos_calls_cut_long_names_to_8_3() {
    let base = scratch("cut_8_3");
    fs::create_dir_all(base.join("SAVEGAME")).unwrap();
    fs::write(base.join("MM_SLIDE.GXA"), b"slider").unwrap();
    fs::write(base.join("SAVEGAME/SAVE.DAT"), b"save").unwrap();
    fs::write(base.join("level0_Final.dat"), b"long").unwrap();
    fs::write(base.join("LEVEL0_F.DAT"), b"cut").unwrap();
    let mut disk = DiskController::new(base.clone());

    let h = disk.open_file("MM_SLIDER.GXA", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"slider");
    disk.close_file(h);
    // The extension is cut to three characters, and a directory on the
    // way is cut as well.
    assert!(disk.is_file("mm_slide.gxa1"));
    assert!(disk.is_file(r"C:\SAVEGAMES\SAVE.DAT"));
    assert!(disk.is_directory(r"C:\SAVEGAMES"));
    // A host entry of the whole name is found by it first, before the
    // one of the name it cuts to, as DOS's calls make a file by its long
    // name (`new_entry_name`).
    let h = disk.open_file("level0_Final.dat", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"long");
    disk.close_file(h);
    // A long-name call doesn't cut.
    assert_eq!(
        disk.long_name_call(|d| d.open_file("MM_SLIDER.GXA", 0, PSP)),
        Err(0x02)
    );
    assert!(!disk.long_name_call(|d| d.is_file(r"C:\SAVEGAMES\SAVE.DAT")));
}

/// DOS's rename and MKDIR cut the new name to 8.3 too: a file or
/// directory of the cut name is there already (05h), as on DOS, rather
/// than a second entry being made beside it, which the opens that cut
/// names would then miss. A long-name call makes the whole name.
#[test]
fn dos_rename_and_mkdir_find_the_cut_name_taken() {
    let base = scratch("cut_8_3_taken");
    fs::create_dir_all(base.join("SAVEGAME")).unwrap();
    fs::write(base.join("MM_SLIDE.GXA"), b"slider").unwrap();
    fs::write(base.join("NEW.TMP"), b"new").unwrap();
    let mut disk = DiskController::new(base.clone());

    assert_eq!(disk.rename_file("NEW.TMP", "MM_SLIDER.GXA"), Err(0x05));
    assert_eq!(disk.create_directory("SAVEGAMES"), Err(0x05));
    assert!(!base.join("MM_SLIDER.GXA").exists());
    assert!(!base.join("SAVEGAMES").exists());

    assert_eq!(
        disk.long_name_call(|d| d.rename_file("NEW.TMP", "MM_SLIDER.GXA")),
        Ok(())
    );
    assert_eq!(
        disk.long_name_call(|d| d.create_directory("SAVEGAMES")),
        Ok(())
    );
}

/// A host file whose name ends in a dot, as builds that kept the dot
/// made for "SAVE.", is still found by that name.
#[test]
fn a_host_name_that_ends_in_a_dot_is_found_without_it() {
    let base = scratch("host_trailing_dot");
    // A verbatim path on Windows, which keeps the dot.
    let host = fs::canonicalize(&base).unwrap();
    fs::write(host.join("SAVE."), b"save").unwrap();
    let mut disk = DiskController::new(base.clone());

    let h = disk.open_file("SAVE.", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"save");
    disk.close_file(h);
    assert!(disk.is_file("save"));
}

/// Spaces that end the name before its dot pad its 8 characters, as DOS
/// packs it: Dune CD's installer makes its launcher as "dune    .bat",
/// and the launcher opens it as "dune.bat". A long-name call keeps them,
/// as Windows does.
#[test]
fn spaces_before_the_extension_pad_the_name() {
    let base = scratch("padded_name");
    let mut disk = DiskController::new(base.clone());

    disk.create_directory("DUNECD").unwrap();
    let h = disk.create_file(r"C:\DUNECD\dune    .bat", PSP).unwrap();
    disk.write_file(h, b"@echo off").unwrap();
    disk.close_file(h);
    assert!(base.join("DUNECD/DUNE.BAT").is_file());
    assert!(!base.join("DUNECD/dune    .bat").exists());

    let h = disk.open_file(r"C:\DUNECD\dune.bat", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"@echo off");
    disk.close_file(h);
    assert!(disk.is_file(r"DUNECD\DUNE .BAT"));
    assert_eq!(
        disk.qualify_path(r"C:\DUNECD\dune    .bat").as_deref(),
        Some(r"C:\DUNECD\DUNE.BAT")
    );
    // A search pattern is packed the same way (`pattern_fields`).
    let found = disk.list_directory(r"C:\DUNECD\dune    .*", 0).unwrap();
    assert!(found.iter().any(|e| e.filename == "DUNE.BAT"));

    // So do a directory made and a file renamed by such a name.
    disk.create_directory("SAVES   .DIR").unwrap();
    assert!(base.join("SAVES.DIR").is_dir());
    disk.rename_file(r"DUNECD\DUNE.BAT", r"SAVES.DIR\GAME  .SAV")
        .unwrap();
    assert!(base.join("SAVES.DIR/GAME.SAV").is_file());

    // Spaces inside the name stay, and a name of spaces is no name.
    assert_eq!(
        disk.qualify_path("A B .TXT").as_deref(),
        Some(r"C:\A B.TXT")
    );
    assert_eq!(disk.qualify_path("   .TXT").as_deref(), Some(r"C:\   .TXT"));

    // A long name keeps them.
    let h = disk
        .long_name_call(|d| d.create_file(r"C:\read me .txt", PSP))
        .unwrap();
    disk.close_file(h);
    assert!(base.join("read me .txt").is_file());
    // Nor does a long-name call find it by "read me.txt": that is
    // another name on Windows.
    assert!(!disk.long_name_call(|d| d.is_file(r"C:\read me.txt")));
}

/// A host file whose name has spaces before its extension, as builds that
/// kept them made for "dune    .bat", is still found by its DOS name.
#[test]
fn a_host_name_padded_before_its_extension_is_found_without_the_spaces() {
    let base = scratch("host_padded_name");
    fs::write(base.join("dune    .bat"), b"launcher").unwrap();
    let mut disk = DiskController::new(base.clone());

    let h = disk.open_file("DUNE.BAT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"launcher");
    disk.close_file(h);
    assert!(disk.is_file("dune    .bat"));
}

/// MKDIR and a rename meet such a host entry as opens do: the name is
/// taken, and no second entry is made beside it to hide it.
#[test]
fn a_host_name_padded_before_its_extension_is_taken() {
    let base = scratch("host_padded_taken");
    fs::create_dir(base.join("saves   .dir")).unwrap();
    fs::write(base.join("saves   .dir/game.sav"), b"save").unwrap();
    fs::write(base.join("dune    .bat"), b"launcher").unwrap();
    fs::write(base.join("OTHER.BAT"), b"other").unwrap();
    let mut disk = DiskController::new(base.clone());

    assert_eq!(disk.create_directory("SAVES.DIR"), Err(0x05));
    assert!(!base.join("SAVES.DIR").exists());
    assert!(disk.is_file(r"SAVES.DIR\GAME.SAV"));

    assert_eq!(disk.rename_file("OTHER.BAT", "DUNE.BAT"), Err(0x05));
    assert!(base.join("OTHER.BAT").is_file());
    assert!(!base.join("DUNE.BAT").exists());
}

#[test]
fn each_drive_has_its_own_current_directory() {
    let base = scratch("cwd");
    fs::create_dir_all(base.join("c/GAMES")).unwrap();
    fs::create_dir_all(base.join("d/DATA")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();

    assert!(disk.set_current_directory("GAMES"));
    assert!(disk.set_current_directory("D:\\DATA"));
    assert_eq!(disk.get_current_drive(), DRIVE_C);
    assert_eq!(disk.get_current_directory(), "GAMES");
    assert_eq!(disk.get_current_directory_of(3).unwrap(), "DATA");

    fs::write(base.join("d/DATA/f.txt"), b"x").unwrap();
    let resolved = disk.resolve_path("D:F.TXT").unwrap();
    assert!(resolved.ends_with("DATA/f.txt"));
    assert_eq!(disk.qualify_directory("D:*.*").as_deref(), Some("D:\\DATA"));
    assert_eq!(disk.qualify_directory("\\*.*").as_deref(), Some("C:\\"));
}

#[test]
fn closing_a_program_resets_every_drive_to_its_root_and_c() {
    let base = scratch("reset_cwd");
    fs::create_dir_all(base.join("c/GAMES")).unwrap();
    fs::create_dir_all(base.join("d/DATA")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("d"), MountOptions::default(), false).unwrap();
    assert!(disk.set_current_directory("GAMES"));
    assert!(disk.set_current_directory("D:\\DATA"));
    disk.set_current_drive(3);

    disk.reset_current_directories();

    assert_eq!(disk.get_current_drive(), DRIVE_C);
    assert_eq!(disk.get_current_directory_of(DRIVE_C).as_deref(), Some(""));
    assert_eq!(disk.get_current_directory_of(3).as_deref(), Some(""));

    // An empty C: has nothing to start in.
    disk.empty_drive_c();
    disk.reset_current_directories();
    assert_eq!(disk.get_current_drive(), DRIVE_Z);
}

#[test]
fn unmounted_and_reserved_drives() {
    let base = scratch("reserved");
    let mut disk = DiskController::new(base.clone());
    assert!(disk.resolve_path("E:\\X").is_none());
    assert_eq!(disk.set_current_drive(4), LASTDRIVE);
    assert_eq!(disk.get_current_drive(), DRIVE_C);
    assert!(
        disk.mount(DRIVE_Z, &base, MountOptions::default(), true)
            .is_err()
    );
    assert!(disk.unmount(DRIVE_C).is_err());
    assert!(disk.unmount(DRIVE_Z).is_err());
    assert!(disk.unmount(4).is_err());
    assert!(
        disk.mount(3, &base.join("missing"), MountOptions::default(), false)
            .is_err()
    );
}

#[test]
fn mkdir_with_drive_prefix_lands_on_that_drive() {
    let base = scratch("mkdir");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("d")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();

    disk.create_directory("D:NEWDIR").unwrap();
    disk.create_directory("D:\\ROOTDIR").unwrap();
    assert!(base.join("d/NEWDIR").is_dir());
    assert!(base.join("d/ROOTDIR").is_dir());
    assert!(!base.join("c/D:NEWDIR").exists());

    // Error 0x10 only applies to the target drive's current directory.
    assert!(disk.set_current_directory("D:\\NEWDIR"));
    assert_eq!(disk.remove_directory("D:\\NEWDIR"), Err(0x10));
    fs::create_dir_all(base.join("c/NEWDIR")).unwrap();
    assert_eq!(disk.remove_directory("C:\\NEWDIR"), Ok(()));
}

#[test]
fn read_only_media_rejects_writes() {
    let base = scratch("readonly");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("cd/SUB")).unwrap();
    fs::write(base.join("cd/DATA.DAT"), b"cd data").unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("cd"), cdrom(), false).unwrap();

    assert_eq!(disk.create_file("D:\\NEW.TXT", PSP), Err(0x05));
    assert_eq!(disk.open_file("D:\\DATA.DAT", 1, PSP), Err(0x05));
    assert_eq!(disk.create_directory("D:\\X"), Err(0x05));
    assert_eq!(disk.remove_directory("D:\\SUB"), Err(0x05));
    assert_eq!(disk.set_file_attribute("D:\\DATA.DAT", 0), Err(0x05));
    assert_eq!(disk.get_file_attribute("D:\\DATA.DAT"), Ok(0x21));

    // Mode 2 is downgraded: reads work, writes fail.
    let h = disk.open_file("D:\\DATA.DAT", 2, PSP).unwrap();
    assert_eq!(disk.read_file(h, 7).unwrap(), b"cd data");
    assert_eq!(disk.write_file(h, b"x"), Err(0x05));
    assert!(!base.join("cd/NEW.TXT").exists());
    assert_eq!(fs::read(base.join("cd/DATA.DAT")).unwrap(), b"cd data");

    let entries = disk.list_directory("D:\\*.*", 0x10).unwrap();
    assert!(entries.iter().all(|e| e.attr & 0x01 != 0));
}

#[test]
fn an_overlay_keeps_the_directory_as_it_was() {
    let base = scratch("overlay");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("game/saves")).unwrap();
    fs::write(base.join("game/GAME.CFG"), b"old").unwrap();
    fs::write(base.join("game/saves/slot1.sav"), b"one").unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions { overlay: Some(base.join("upper")), ..MountOptions::default() };
    disk.mount(3, &base.join("game"), opts, false).unwrap();
    let info = disk.drive_info(3).unwrap();
    assert_eq!(info.root.as_deref(), Some(fs::canonicalize(base.join("game")).unwrap().as_path()));
    assert_eq!(info.overlay.as_deref(), Some(base.join("upper").as_path()));

    let h = disk.open_file(r"D:\GAME.CFG", 2, PSP).unwrap();
    assert_eq!(disk.write_file(h, b"new"), Ok(3));
    disk.close_file(h);
    let h = disk.create_file(r"D:\SAVES\SLOT2.SAV", PSP).unwrap();
    disk.write_file(h, b"two").unwrap();
    disk.close_file(h);
    disk.delete_file(r"D:\SAVES\SLOT1.SAV").unwrap();
    disk.create_directory(r"D:\NEW").unwrap();
    disk.rename_file(r"D:\SAVES\SLOT2.SAV", r"D:\NEW\SLOT2.SAV").unwrap();

    let h = disk.open_file(r"D:\GAME.CFG", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 3).unwrap(), b"new");
    let names = |disk: &DiskController, spec: &str| -> Vec<String> {
        disk.list_directory(spec, 0x10).unwrap().into_iter().map(|e| e.filename).collect()
    };
    assert!(names(&disk, r"D:\SAVES\*.*").iter().all(|n| n.starts_with('.')));
    assert_eq!(names(&disk, r"D:\NEW\SLOT*.*"), ["SLOT2.SAV"]);
    // The directory as it was.
    assert_eq!(fs::read(base.join("game/GAME.CFG")).unwrap(), b"old");
    assert_eq!(fs::read(base.join("game/saves/slot1.sav")).unwrap(), b"one");
    assert_eq!(fs::read_dir(base.join("game")).unwrap().count(), 2);
    assert_eq!(fs::read(base.join("upper/GAME.CFG")).unwrap(), b"new");
    assert_eq!(fs::read(base.join("upper/NEW/SLOT2.SAV")).unwrap(), b"two");
}

/// Windows 9x matches names without regard to case, so a folder or a
/// file deleted on an overlay drive and made again by a long-name call in
/// another case is the one deleted, made new: the folder is empty and the
/// file has nothing in it.
#[test]
fn an_overlay_name_made_again_in_another_case_is_new() {
    let base = scratch("overlay_case");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("game/Data Files")).unwrap();
    fs::write(base.join("game/Data Files/X.BIN"), b"old").unwrap();
    fs::write(base.join("game/Read Me.txt"), b"old").unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions {
        overlay: Some(base.join("upper")),
        ..MountOptions::default()
    };
    disk.mount(3, &base.join("game"), opts, false).unwrap();

    disk.delete_file(r"D:\DATA FILES\X.BIN").unwrap();
    disk.remove_directory(r"D:\DATA FILES").unwrap();
    disk.long_name_call(|d| d.create_directory(r"D:\data files"))
        .unwrap();
    let listed = disk.list_directory(r"D:\DATAFI~1\*.*", 0x10).unwrap();
    let names: Vec<String> = listed.into_iter().map(|e| e.filename).collect();
    assert_eq!(names, ["..", "."]);
    assert!(!disk.is_file(r"D:\data files\X.BIN"));

    disk.delete_file(r"D:\READ ME.TXT").unwrap();
    let h = disk
        .long_name_call(|d| d.open_or_create(r"D:\read me.txt", 2, PSP, true))
        .unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"");
    disk.close_file(h);
    let longs = disk.long_names(r"D:\").unwrap();
    let longs: Vec<&str> = longs.iter().map(|(long, _)| long.as_str()).collect();
    assert_eq!(longs, ["data files", "read me.txt"]);
    assert_eq!(
        fs::read(base.join("game/Data Files/X.BIN")).unwrap(),
        b"old"
    );
    assert_eq!(fs::read(base.join("game/Read Me.txt")).unwrap(), b"old");
}

#[test]
fn an_archive_is_a_drive_with_its_changes_beside_it() {
    let base = scratch("archive");
    fs::create_dir_all(base.join("c")).unwrap();
    let zip = crate::archive::zip::tests::zip(&[
        ("Game/GAME.EXE", b"MZ game", true),
        ("Game/SAVES/SLOT1.SAV", b"one", false),
    ]);
    fs::write(base.join("game.zip"), &zip).unwrap();
    let mut disk = DiskController::new(base.join("c"));

    // Without a folder for its changes, it is read-only.
    disk.mount(3, &base.join("game.zip"), MountOptions::default(), false).unwrap();
    assert!(disk.drive_info(3).unwrap().read_only);
    assert_eq!(disk.create_file(r"D:\NEW.TXT", PSP), Err(0x05));

    let opts = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    disk.mount(3, &base.join("game.zip"), opts, true).unwrap();
    let info = disk.drive_info(3).unwrap();
    assert!(!info.read_only);
    assert_eq!(info.root.as_deref(), Some(fs::canonicalize(base.join("game.zip")).unwrap().as_path()));
    let h = disk.open_file(r"D:\GAME.EXE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"MZ game");
    disk.close_file(h);
    let h = disk.open_file(r"D:\SAVES\SLOT1.SAV", 2, PSP).unwrap();
    disk.write_file(h, b"ONE").unwrap();
    disk.close_file(h);
    disk.delete_file(r"D:\GAME.EXE").unwrap();
    let names: Vec<String> = disk.list_directory(r"D:\*.*", 0x10).unwrap().into_iter().map(|e| e.filename).collect();
    assert_eq!(names, ["SAVES"]);
    assert_eq!(fs::read(base.join("saves/SAVES/SLOT1.SAV")).unwrap(), b"ONE");
    assert_eq!(fs::read(base.join("game.zip")).unwrap(), zip, "the archive as it was");
}

#[test]
fn a_patched_file_is_what_dos_reads_and_writes() {
    let base = scratch("archive_patch");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::write(base.join("game.dosz"), crate::archive::zip::tests::zip(&[("GAME.EXE", b"MZ protected", false)])).unwrap();
    let mut patch = b"PATCH".to_vec();
    patch.extend([0, 0, 3, 0, 9]);
    patch.extend(b"cracked!!");
    patch.extend(b"EOF");
    fs::write(base.join("game.dosc"), crate::archive::zip::tests::zip(&[("GAME.EXE", &patch, false)])).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    disk.mount(3, &base.join("game.dosz"), opts, false).unwrap();
    let h = disk.open_file(r"D:\GAME.EXE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 32).unwrap(), b"MZ cracked!!");
    disk.close_file(h);
    // Written to, it goes to the saves as it reads.
    let h = disk.open_file(r"D:\GAME.EXE", 2, PSP).unwrap();
    disk.write_file(h, b"MZ").unwrap();
    disk.close_file(h);
    assert_eq!(fs::read(base.join("saves/GAME.EXE")).unwrap(), b"MZ cracked!!");
}

#[test]
fn a_path_into_an_archive_mounts_what_is_there() {
    let base = scratch("archive_path");
    fs::create_dir_all(base.join("c")).unwrap();
    let zip = crate::archive::zip::tests::zip(&[
        ("Game/GAME.EXE", b"MZ game", false),
        ("Game/CD/DATA.DAT", b"cd data", false),
        ("Game/DISKS/disk1.img", &vec![0u8; 368_640], false),
        ("Game/DISKS/disk2.img", &vec![0u8; 368_640], false),
    ]);
    fs::write(base.join("game.zip"), &zip).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game.zip/CD"), cdrom(), false).unwrap();
    let h = disk.open_file(r"D:\DATA.DAT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"cd data");
    assert!(disk.list_directory(r"D:\GAME.EXE", 0).unwrap().is_empty(), "only the folder");
    // In any case, as DOSBox configurations name them.
    disk.mount(5, &base.join("game.zip/cd"), MountOptions::default(), false).unwrap();
    let h = disk.open_file(r"F:\DATA.DAT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"cd data");
    let list = MountOptions { more_images: vec![base.join("game.zip/DISKS/disk2.img")], ..MountOptions::default() };
    disk.mount(numbered_drive(0), &base.join("game.zip/DISKS/DISK1.IMG"), list, false).unwrap();
    let archive = fs::canonicalize(base.join("game.zip")).unwrap();
    let info = disk.drive_info(numbered_drive(0)).unwrap();
    assert_eq!(info.image, Some(archive.join("DISKS/DISK1.IMG")));
    assert_eq!(info.images, [archive.join("DISKS/DISK1.IMG"), archive.join("DISKS/disk2.img")]);
    let elsewhere = MountOptions { more_images: vec![base.join("c/disk2.img")], ..MountOptions::default() };
    assert!(disk.mount(numbered_drive(1), &base.join("game.zip/DISKS/disk2.img"), elsewhere, false).is_err());
    assert!(disk.mount(4, &base.join("game.zip/NONE"), MountOptions::default(), false).is_err());
}

#[test]
fn a_cue_sheet_in_an_archive_mounts_its_disc() {
    let base = scratch("archive_cue");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("disc")).unwrap();
    fs::write(base.join("disc/DATA.DAT"), b"on the disc").unwrap();
    let folder = CdImage::from_folder(
        crate::cdrom::folder::build(&base.join("disc"), "GAMECD", &Default::default()).unwrap(),
        &base.join("disc"),
    )
    .unwrap();
    let mut iso = Vec::new();
    for lba in 0..folder.leadout() {
        let mut sector = [0u8; crate::cdrom::DATA_SECTOR];
        folder.read_data(lba, &mut sector).unwrap();
        iso.extend_from_slice(&sector);
    }
    let cue = b"FILE \"GAME.ISO\" BINARY\r\n  TRACK 01 MODE1/2048\r\n    INDEX 01 00:00:00\r\n";
    // With the record of the pregap that disc-archiver writes beside one.
    let sectors = (iso.len() / crate::cdrom::DATA_SECTOR) as u32;
    let record = crate::cdrom::pregap_record::json(sectors, &[(-150, -1, "failed")]);
    let zip = crate::archive::zip::tests::zip(&[
        ("Game/CD/GAME.CUE", cue, false),
        ("Game/CD/GAME.ISO", &iso, false),
        ("Game/CD/GAME.pregap.json", record.as_bytes(), true),
    ]);
    fs::write(base.join("game.zip"), &zip).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game.zip/CD/GAME.CUE"), MountOptions::default(), false).unwrap();
    let mut sector = [0u8; crate::cdrom::DATA_SECTOR];
    let pregap = disk.cd_image(3).unwrap().read_data(1u32.wrapping_neg(), &mut sector);
    assert!(pregap.is_err(), "the record says that the sector doesn't read");
    let info = disk.drive_info(3).unwrap();
    assert_eq!((info.kind, info.label.as_str()), (DriveKind::CdRom, "GAMECD"));
    let h = disk.open_file(r"D:\DATA.DAT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 32).unwrap(), b"on the disc");
}

/// A package of a configuration and its game's one disc, which the game
/// is installed from: C: is the package's files, and D: the disc in it
/// (Road Rash as a 7z). Elsewhere the archive is its disc.
#[test]
fn an_archive_of_one_cd_image_is_its_files_as_c() {
    let base = scratch("archive_one_cd");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("disc")).unwrap();
    fs::write(base.join("disc/SETUP.DAT"), b"on the disc").unwrap();
    let built = crate::cdrom::folder::build(&base.join("disc"), "GAMECD", &Default::default());
    let folder = CdImage::from_folder(built.unwrap(), &base.join("disc")).unwrap();
    let mut iso = Vec::new();
    for lba in 0..folder.leadout() {
        let mut sector = [0u8; crate::cdrom::DATA_SECTOR];
        folder.read_data(lba, &mut sector).unwrap();
        iso.extend_from_slice(&sector);
    }
    let files = [("rust-dos.conf", &b"[drives]\n"[..], false), ("Disks/GAME.ISO", &iso, true)];
    let package = base.join("game.zip");
    fs::write(&package, crate::archive::zip::tests::zip(&files)).unwrap();

    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &package.join("Disks/GAME.ISO"), MountOptions::default(), false).unwrap();
    let saves = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    let c = MountSpec { drive: DRIVE_C, path: package.clone(), opts: saves.clone() };
    assert!(disk.others_with(&c).is_empty(), "D:'s disc isn't C:'s image");
    let as_cd = disk.mount(DRIVE_C, &package, cdrom(), true);
    assert_eq!(as_cd.unwrap_err(), "Drive C: can't be a CD-ROM");
    disk.mount(DRIVE_C, &package, saves, true).unwrap();
    assert_eq!(disk.drive_info(DRIVE_C).unwrap().kind, DriveKind::HardDisk);
    assert!(disk.open_file(r"C:\DISKS\GAME.ISO", 0, PSP).is_ok());
    let made = disk.create_file(r"C:\SAVE.DAT", PSP).unwrap();
    disk.close_file(made);
    assert!(base.join("saves/SAVE.DAT").is_file(), "what C: gets goes to the saves");
    let h = disk.open_file(r"D:\SETUP.DAT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 32).unwrap(), b"on the disc");

    disk.mount(4, &package, MountOptions::default(), false).unwrap();
    assert_eq!(disk.drive_info(4).unwrap().kind, DriveKind::CdRom);
}

#[test]
fn an_archive_of_a_clonecd_image_mounts_its_descriptor() {
    let names = |files: &[&str]| files.iter().map(|f| f.to_string()).collect::<Vec<_>>();
    let clonecd = names(&["CD/GAME.CCD", "CD/GAME.IMG", "CD/GAME.SUB"]);
    assert_eq!(archive_image(&clonecd).as_deref(), Some("CD/GAME.CCD"));
    // DiscImageCreator writes a CUE sheet of the tracks beside it.
    let both = names(&["game.ccd", "game.cue", "game.img", "game (Track 1).bin"]);
    assert_eq!(archive_image(&both).as_deref(), Some("game.cue"));
}

#[test]
fn an_archive_of_a_disk_image_mounts_the_image() {
    let base = scratch("archive_image");
    fs::create_dir_all(base.join("c")).unwrap();
    let zip = crate::archive::zip::tests::zip(&[("booter.img", &vec![0u8; 368_640], true), ("README.TXT", b"hi", false)]);
    fs::write(base.join("booter.zip"), &zip).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    disk.mount(numbered_drive(0), &base.join("booter.zip"), opts, false).unwrap();
    let info = disk.drive_info(numbered_drive(0)).unwrap();
    let archive = fs::canonicalize(base.join("booter.zip")).unwrap();
    assert_eq!(info.image, Some(archive.join("booter.img")));
    assert!(!info.read_only);
    // Its changes go to a delta file in the folder for them, made at
    // the first write; the image isn't copied out.
    assert_eq!(info.overlay, Some(base.join("saves/booter.img.rdelta")));
    assert!(!base.join("saves/booter.img.rdelta").exists());
    let image = disk.bios_image(numbered_drive(0)).unwrap();
    image.write(10, &[0xAB; 512]).unwrap();
    assert!(base.join("saves/booter.img.rdelta").exists());
    assert!(!base.join("saves/booter.img").exists());
    assert_eq!(fs::read(base.join("booter.zip")).unwrap(), zip);
    // Mounted again, the change is there.
    let opts = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    disk.mount(numbered_drive(0), &base.join("booter.zip"), opts, true).unwrap();
    let mut sector = [0u8; 512];
    disk.bios_image(numbered_drive(0)).unwrap().read(10, &mut sector).unwrap();
    assert_eq!(sector, [0xAB; 512]);
}

#[test]
fn an_archive_of_a_vhd_mounts_the_vhd() {
    let base = scratch("archive_vhd");
    fs::create_dir_all(base.join("c")).unwrap();
    let vhd = crate::vhd::make_dynamic(8 << 20, 2 << 20);
    let zip = crate::archive::zip::tests::zip(&[("STORE.VHD", &vhd, true)]);
    fs::write(base.join("store.dosz"), &zip).unwrap();
    assert_eq!(archive_hard_disk(&base.join("store.dosz")), Some("STORE.VHD".to_string()));
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    disk.mount(numbered_drive(3), &base.join("store.dosz"), opts, false).unwrap();
    let image = disk.bios_image(numbered_drive(3)).unwrap();
    assert_eq!(image.sectors(), (8 << 20) / 512);
    image.write(5000, &[0xCD; 512]).unwrap();
    assert!(base.join("saves/STORE.VHD.rdelta").exists());
    assert_eq!(fs::read(base.join("store.dosz")).unwrap(), zip);
    let mut sector = [0u8; 512];
    image.read(5000, &mut sector).unwrap();
    assert_eq!(sector, [0xCD; 512]);
}

/// An image copied out whole into the folder for an archive's changes,
/// as before delta files, is the one written to.
#[test]
fn an_image_copied_out_before_stays_the_one() {
    let base = scratch("archive_image_copied");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("saves")).unwrap();
    let zip = crate::archive::zip::tests::zip(&[("booter.img", &vec![0u8; 368_640], true)]);
    fs::write(base.join("booter.zip"), &zip).unwrap();
    fs::write(base.join("saves/booter.img"), vec![0x11u8; 368_640]).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions { overlay: Some(base.join("saves")), ..MountOptions::default() };
    disk.mount(numbered_drive(0), &base.join("booter.zip"), opts, false).unwrap();
    let image = disk.bios_image(numbered_drive(0)).unwrap();
    assert_eq!(image.delta_path(), None);
    image.write(0, &[0x22; 512]).unwrap();
    assert_eq!(fs::read(base.join("saves/booter.img")).unwrap()[..2], [0x22, 0x22]);
}

/// With -overlay, a hard disk image is left as it is: one image is
/// under each game's changes.
#[test]
fn an_image_under_an_overlay_keeps_as_it_is() {
    let base = scratch("image_overlay");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let before = fs::read(base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    for (game, text) in [("one", b"first game".as_slice()), ("two", b"second game")] {
        let opts = MountOptions { overlay: Some(base.join(game)), ..MountOptions::default() };
        disk.mount(3, &base.join("base.img"), opts, true).unwrap();
        let h = disk.create_file(r"D:\GAME.TXT", PSP).unwrap();
        disk.write_file(h, text).unwrap();
        disk.close_file(h);
        assert!(base.join(game).join("base.img.rdelta").exists());
    }
    assert_eq!(fs::read(base.join("base.img")).unwrap(), before, "the image as it was");
    for (game, text) in [("one", b"first game".as_slice()), ("two", b"second game")] {
        let opts = MountOptions { overlay: Some(base.join(game)), ..MountOptions::default() };
        disk.mount(3, &base.join("base.img"), opts, true).unwrap();
        let h = disk.open_file(r"D:\GAME.TXT", 0, PSP).unwrap();
        assert_eq!(disk.read_file(h, 32).unwrap(), text);
        disk.close_file(h);
    }
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true).unwrap();
    assert!(disk.open_file(r"D:\GAME.TXT", 0, PSP).is_err());
}

/// The delta file beside a hard disk image holds the disk's changes: a
/// read-only mount shows them, and -inplace leaves them out and says so.
#[test]
fn the_delta_file_beside_an_image_is_its_disk() {
    let base = scratch("image_beside");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    let image = base.join("base.img");
    blank.copy_to(&image).unwrap();
    let before = fs::read(&image).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &image, MountOptions::default(), true).unwrap();
    disk.bios_image(3).unwrap().write(5000, &[0xCD; 512]).unwrap();
    let sector = |disk: &DiskController| {
        let mut sector = [0u8; 512];
        disk.bios_image(3).unwrap().read(5000, &mut sector).unwrap();
        sector
    };

    let ro = MountOptions { read_only: true, ..MountOptions::default() };
    disk.mount(3, &image, ro, true).unwrap();
    assert_eq!(sector(&disk), [0xCD; 512]);
    assert!(disk.bios_image(3).unwrap().write(5000, &[1; 512]).is_err());

    crate::diskdelta::take_notes();
    let in_place = MountOptions { in_place: true, ..MountOptions::default() };
    disk.mount(3, &image, in_place, true).unwrap();
    assert_eq!(disk.bios_image(3).unwrap().delta_path(), None);
    assert_eq!(sector(&disk), before[5000 * 512..5001 * 512]);
    let notes = crate::diskdelta::take_notes();
    assert!(notes.iter().any(|n| n.contains("-inplace leaves out")), "{:?}", notes);
    assert_eq!(fs::read(&image).unwrap(), before, "the image as it was");
}

#[test]
fn names_padded_with_spaces_are_found_and_opened() {
    let base = scratch("pattern_padding");
    fs::write(base.join("LH66.RLE"), b"x").unwrap();
    let mut disk = DiskController::new(base);
    for spec in ["lh66.rle    ", "LH66    .RLE", "LH66.RLEX", "C:\\LH66.RLE  "] {
        let found = disk.list_directory(spec, 0).unwrap();
        assert_eq!(found.len(), 1, "{spec:?}");
        assert_eq!(found[0].filename, "LH66.RLE");
    }
    assert!(disk.list_directory("LH66.R  ", 0).unwrap().is_empty());
    assert!(disk.is_file("lh66.rle    "));
    let h = disk.open_file("C:\\LH66.RLE  ", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 1).unwrap(), b"x");
}

#[test]
fn opening_a_missing_file_does_not_create_it() {
    let base = scratch("open_missing");
    fs::create_dir_all(base.join("c")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    for mode in [0, 1, 2] {
        assert_eq!(disk.open_file("C:\\PROBE.PAT", mode, PSP), Err(0x02));
    }
    assert!(!base.join("c/PROBE.PAT").exists());
    assert!(disk.create_file("C:\\PROBE.PAT", PSP).is_ok());
    assert!(base.join("c/PROBE.PAT").exists());
}

#[test]
fn unmount_and_remount_close_only_their_own_files() {
    let base = scratch("handles");
    for d in ["c", "c2", "d"] {
        fs::create_dir_all(base.join(d)).unwrap();
        fs::write(base.join(d).join("F.TXT"), b"1").unwrap();
    }
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("d"), MountOptions::default(), false)
        .unwrap();
    let hc = disk.open_file("C:\\F.TXT", 0, PSP).unwrap();
    let hd = disk.open_file("D:\\F.TXT", 0, PSP).unwrap();
    assert_eq!(disk.handle_drive(hd), Some(3));

    disk.mount(DRIVE_C, &base.join("c2"), MountOptions::default(), true)
        .unwrap();
    assert!(disk.read_file(hc, 1).is_err());
    assert!(disk.read_file(hd, 1).is_ok());

    disk.set_current_drive(3);
    disk.unmount(3).unwrap();
    assert!(disk.read_file(hd, 1).is_err());
    assert_eq!(disk.get_current_drive(), DRIVE_C);
}

#[test]
fn file_table_entries_are_reused_and_closed_with_their_last_reference() {
    let base = scratch("handle_reuse");
    fs::write(base.join("F.TXT"), b"1").unwrap();
    let mut disk = DiskController::new(base);
    let first = disk.open_file("F.TXT", 0, PSP).unwrap();
    assert_eq!(first, FIRST_FILE);
    let a = disk.open_file("F.TXT", 0, PSP).unwrap();
    // A second handle for it: the file stays open until both close.
    assert!(disk.add_ref(a));
    assert!(disk.close_file(a));
    assert_eq!(disk.read_file(a, 1).unwrap(), b"1");
    assert!(disk.close_file(a));
    assert!(!disk.close_file(a));
    assert_eq!(disk.open_file("Z:\\COMMAND.COM", 0, PSP), Ok(a));
    assert_eq!(disk.handle_drive(a), Some(DRIVE_Z));

    // The standard devices stay open, whatever closes them.
    assert!(disk.close_file(SFT_CON));
    assert_eq!(disk.handle_device(SFT_CON), Some(CharDevice::Con));

    // A process's FCB files close when it ends; its other files are
    // closed through its handles.
    let child = 0x2000;
    let f = disk.open_file("F.TXT", 0, child).unwrap();
    disk.set_fcb(f);
    assert!(!disk.inheritable(f));
    disk.close_fcb_files(child);
    assert!(!disk.is_open(f));
    assert_eq!(disk.read_file(first, 1).unwrap(), b"1");
    let entry = disk.sft_entry(first).unwrap();
    assert_eq!((&entry.name, entry.refs, entry.size, entry.owner), (b"F       TXT", 1, 1, PSP));
}

#[test]
fn floppy_free_space_tracks_usage() {
    let base = scratch("floppy");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("a")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let floppy = MountOptions {
        kind: DriveKind::Floppy,
        ..Default::default()
    };
    disk.mount(0, &base.join("a"), floppy, false).unwrap();

    let (_, empty_free, _, total) = disk.get_disk_free_space(1).unwrap();
    assert_eq!(empty_free, total);
    // Another program's file in the folder, which changed just now, shows
    // within `TRUST`.
    fs::write(base.join("a/SAVE.DAT"), vec![0u8; 1024]).unwrap();
    disk.host_dirs.expire();
    let (spc, free, bps, _) = disk.get_disk_free_space(1).unwrap();
    assert_eq!((spc, bps), (1, 512));
    assert_eq!(free, total - 2);
    assert_eq!(disk.get_disk_free_space(5), Err(0x0F));
}

/// The built-in Windows sees 3.75 GB free on an empty folder hard disk,
/// in 4 KB clusters, which drops as files are written, while DOS keeps
/// its 1 GB disk of 16 KB clusters.
#[test]
fn windows_sees_a_larger_hard_disk() {
    let base = scratch("windows_hd");
    fs::create_dir_all(base.join("c")).unwrap();
    let disk = DiskController::new(base.join("c"));
    assert_eq!(disk.windows_free_space(3), Ok((8, 0xF_0000, 512, 0xF_0000)));

    fs::write(base.join("c/SETUP.DAT"), vec![0u8; 16 * 1024]).unwrap();
    disk.host_dirs.expire();
    assert_eq!(
        disk.windows_free_space(3),
        Ok((8, 0xF_0000 - 4, 512, 0xF_0000))
    );
    assert_eq!(disk.get_disk_free_space32(3), Ok((32, 65_517, 512, 65_518)));
    assert_eq!(disk.windows_free_space(5), Err(0x0F));
}

/// A folder of `folders` folders with `files` files of a cluster each,
/// mounted as C:.
fn drive_of(name: &str, folders: u64, files: u64) -> (PathBuf, DiskController) {
    let base = scratch(name);
    for d in 0..folders {
        let dir = base.join(format!("c/D{d}"));
        fs::create_dir_all(&dir).unwrap();
        for f in 0..files {
            fs::write(dir.join(format!("F{f}")), [0u8; 4096]).unwrap();
        }
    }
    let disk = DiskController::new(base.join("c"));
    (base, disk)
}

/// The free clusters that the built-in Windows and DOS see on C:.
fn free_on_c(disk: &DiskController) -> (u32, u32) {
    let windows = disk.windows_free_space(3).unwrap();
    (windows.1, disk.get_disk_free_space32(3).unwrap().1)
}

/// Mounting a whole disk of the host (#4285): its files aren't all
/// counted for the free space, which took minutes and held the machine at
/// DIR's last line. Past a number of folders or files the count stops for
/// good, and the drive has a fixed amount in use.
#[test]
fn a_drive_with_too_many_files_is_not_counted() {
    use super::host_dir::{COUNTED_FILES, COUNTED_FOLDERS};
    for (name, folders, files) in [
        ("large_folders", COUNTED_FOLDERS * 3, 0),
        ("large_files", 10, COUNTED_FILES),
        ("large_flat", 1, COUNTED_FILES * 3),
    ] {
        let (_, disk) = drive_of(name, folders, files);
        // 64 MB in use.
        assert_eq!(free_on_c(&disk), (0xF_0000 - 0x4000, 65_518 - 0x1000));
        let work = disk.free_space_work();
        assert!(work.0 <= COUNTED_FOLDERS + 1, "{name}: {work:?}");
        // One folder of many files isn't statted to its end, on a host
        // whose listing has no sizes (not Windows).
        assert!(work.1 <= COUNTED_FILES + 1, "{name}: {work:?}");
        disk.host_dirs.expire();
        assert_eq!(free_on_c(&disk), (0xF_0000 - 0x4000, 65_518 - 0x1000));
        assert_eq!(disk.free_space_work(), work, "{name}");
    }
    // One folder less is counted.
    let (_, disk) = drive_of("counted_folders", COUNTED_FOLDERS, 1);
    let used = 2 * COUNTED_FOLDERS as u32;
    assert_eq!(free_on_c(&disk), (0xF_0000 - used, 65_518 - used));
}

/// Sierra's installer takes a drive whose free space doesn't drop as it
/// writes for a compressed one. On a drive too large to count, what the
/// guest writes, grows, moves and deletes changes the free space by what
/// it takes, and nothing else is looked at.
#[test]
fn free_space_moves_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (base, mut disk) = drive_of("large_moves", COUNTED_FOLDERS * 3, 1);
    // A file open for writing before the drive was found to be large.
    let early = disk.create_file("C:\\EARLY.DAT", PSP).unwrap();
    let (empty, dos) = free_on_c(&disk);
    let work = disk.free_space_work();
    disk.write_file(early, &[1; 4096]).unwrap();
    assert_eq!(free_on_c(&disk).0, empty - 1);
    assert!(disk.close_file(early));

    // A new file, written in two parts.
    disk.create_directory("C:\\SETUP").unwrap();
    let file = disk.create_file("C:\\SETUP\\TEST.DAT", PSP).unwrap();
    assert_eq!(free_on_c(&disk).0, empty - 2);
    disk.write_file(file, &[1; 0x4000]).unwrap();
    assert_eq!(free_on_c(&disk).0, empty - 6);
    disk.write_file(file, &[1; 0x4000]).unwrap();
    assert_eq!(free_on_c(&disk), (empty - 10, dos - 4));
    assert!(disk.close_file(file));

    // Its folder under another name holds it still.
    disk.rename_file("C:\\SETUP", "C:\\GAME").unwrap();
    assert_eq!(free_on_c(&disk).0, empty - 10);
    disk.rename_file("C:\\GAME\\TEST.DAT", "C:\\TEST.DAT").unwrap();
    assert_eq!(free_on_c(&disk).0, empty - 10);
    disk.delete_file("C:\\TEST.DAT").unwrap();
    disk.remove_directory("C:\\GAME").unwrap();
    assert_eq!(free_on_c(&disk).0, empty - 1);

    // A file that was there before.
    disk.delete_file("C:\\D1\\F0").unwrap();
    disk.delete_file("C:\\EARLY.DAT").unwrap();
    assert_eq!(free_on_c(&disk).0, empty + 1);
    assert_eq!(disk.free_space_work().0, work.0, "no folder is listed");

    // Mounted again, it is looked at again.
    let (path, options) = (base.join("c"), MountOptions::default());
    disk.mount(2, &path, options, true).unwrap();
    assert_eq!(free_on_c(&disk), (empty, dos));
}

/// Once a program deleted more than the 64 MB that a drive too large to
/// count has in use, what is written next still makes the free space drop.
#[test]
fn free_space_drops_after_large_deletes_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (base, mut disk) = drive_of("large_deletes", COUNTED_FOLDERS * 3, 0);
    let old = fs::File::create(base.join("c/OLD.DAT")).unwrap();
    old.set_len(80 << 20).unwrap();
    drop(old);
    free_on_c(&disk);
    disk.delete_file("C:\\OLD.DAT").unwrap();
    let (windows, dos) = free_on_c(&disk);
    let file = disk.create_file("C:\\NEW.DAT", PSP).unwrap();
    disk.write_file(file, &[1; 0x4000]).unwrap();
    assert_eq!(free_on_c(&disk), (windows - 4, dos - 1));
    assert!(disk.close_file(file));
}

/// A DOS program that deletes "save.dat" and makes it again makes
/// SAVE.DAT, and a host that folds case then has a file by both names. A
/// file may also be renamed to its own name in another case, or to its
/// alias. On a drive too large to count, each file counts once.
#[test]
fn a_name_in_another_case_counts_once_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (base, mut disk) = drive_of("large_names", COUNTED_FOLDERS * 3, 0);
    fs::write(base.join("c/save.dat"), [0u8; 4096]).unwrap();
    let before = free_on_c(&disk).0;

    // DOS makes it as SAVE.DAT.
    disk.delete_file("C:\\SAVE.DAT").unwrap();
    let file = disk.create_file("C:\\SAVE.DAT", PSP).unwrap();
    disk.write_file(file, &[1; 0x3000]).unwrap();
    assert!(disk.close_file(file));
    assert_eq!(free_on_c(&disk).0, before - 2);

    disk.long_name_call(|d| d.rename_file("C:\\SAVE.DAT", "C:\\Save.dat"))
        .unwrap();
    assert_eq!(free_on_c(&disk).0, before - 2);

    let long = "C:\\Third file.txt";
    let file = disk.long_name_call(|d| d.create_file(long, PSP)).unwrap();
    disk.write_file(file, &[1; 0x1000]).unwrap();
    assert!(disk.close_file(file));
    assert_eq!(free_on_c(&disk).0, before - 3);
    disk.long_name_call(|d| d.rename_file(long, "C:\\THIRDF~1.TXT"))
        .unwrap();
    assert_eq!(free_on_c(&disk).0, before - 3);

    // The host is asked about each of them again.
    disk.host_dirs.forget();
    assert_eq!(free_on_c(&disk).0, before - 3);
    disk.delete_file("C:\\SAVE.DAT").unwrap();
    disk.delete_file("C:\\THIRDF~1.TXT").unwrap();
    assert_eq!(free_on_c(&disk).0, before + 1);
}

/// A file renamed while a program has it open for writing goes on counting
/// as it grows, on a drive too large to count.
#[test]
fn a_file_renamed_while_open_grows_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (_, mut disk) = drive_of("large_open_rename", COUNTED_FOLDERS * 3, 0);
    let before = free_on_c(&disk).0;
    let file = disk.create_file("C:\\SETUP.TMP", PSP).unwrap();
    disk.write_file(file, &[1; 0x1000]).unwrap();
    disk.rename_file("C:\\SETUP.TMP", "C:\\SETUP.DAT").unwrap();
    assert_eq!(free_on_c(&disk).0, before - 1);
    disk.write_file(file, &[1; 0x2000]).unwrap();
    assert_eq!(free_on_c(&disk).0, before - 3);
    assert!(disk.close_file(file));
    assert_eq!(free_on_c(&disk).0, before - 3);
}

/// A second drive on a folder too large to count, as SUBST D: C:\ makes or
/// a mount of a game's folder as its CD, leaves the free space of the
/// first as it is.
#[test]
fn a_second_drive_on_a_folder_too_large_to_count_leaves_the_first() {
    use super::host_dir::COUNTED_FOLDERS;
    let (base, mut disk) = drive_of("large_twice", COUNTED_FOLDERS * 3, 0);
    let before = free_on_c(&disk).0;
    let file = disk.create_file("C:\\NEW.DAT", PSP).unwrap();
    disk.write_file(file, &[1; 0x2000]).unwrap();
    assert!(disk.close_file(file));
    disk.mount(3, &base.join("c"), cdrom(), false).unwrap();
    assert_eq!(free_on_c(&disk).0, before - 2);
}

/// Loading a state leaves the host's files as they are, so what a program
/// wrote on a drive too large to count is still in use after it, as on a
/// drive that is counted.
#[test]
fn a_state_load_keeps_what_was_written_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (_, mut disk) = drive_of("large_state", COUNTED_FOLDERS * 3, 0);
    let before = free_on_c(&disk).0;
    let file = disk.create_file("C:\\TEST.DAT", PSP).unwrap();
    disk.write_file(file, &[1; 0x2000]).unwrap();
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    disk.write_file(file, &[1; 0x1000]).unwrap();
    disk.load_state(&mut crate::savestate::Reader::new(&w.buf))
        .unwrap();
    assert_eq!(free_on_c(&disk).0, before - 3);
    // The file is open where the state had it, at 8 KB.
    disk.write_file(file, &[1; 0x2000]).unwrap();
    assert_eq!(free_on_c(&disk).0, before - 4);
    assert!(disk.close_file(file));
}

/// A file put where the guest deleted one before, by giving its folder's
/// name to another folder, counts once as it grows, on a drive too large
/// to count.
#[test]
fn a_folder_in_place_of_a_deleted_one_counts_once_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (base, mut disk) = drive_of("large_replace", COUNTED_FOLDERS * 3, 0);
    for (name, len) in [("GAME", 0x3000), ("NEW", 0x5000)] {
        let dir = base.join("c").join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("F"), vec![0u8; len]).unwrap();
    }
    let before = free_on_c(&disk).0;
    disk.delete_file("C:\\GAME\\F").unwrap();
    disk.remove_directory("C:\\GAME").unwrap();
    assert_eq!(free_on_c(&disk).0, before + 4);
    disk.rename_file("C:\\NEW", "C:\\GAME").unwrap();
    assert_eq!(free_on_c(&disk).0, before + 4);

    // From five clusters to one, and then gone.
    let file = disk.create_file("C:\\GAME\\F", PSP).unwrap();
    disk.write_file(file, &[1; 0x1000]).unwrap();
    assert!(disk.close_file(file));
    assert_eq!(free_on_c(&disk).0, before + 8);
    disk.delete_file("C:\\GAME\\F").unwrap();
    assert_eq!(free_on_c(&disk).0, before + 9);
}

/// A state that doesn't load leaves the free space of a drive too large to
/// count as it was, though the load had mounted its folder anew.
#[test]
fn a_failed_load_keeps_what_was_written_on_a_drive_too_large_to_count() {
    use super::host_dir::COUNTED_FOLDERS;
    let (base, mut disk) = drive_of("large_failed_load", COUNTED_FOLDERS * 3, 0);
    let before = free_on_c(&disk).0;
    let file = disk.create_file("C:\\NEW.DAT", PSP).unwrap();
    disk.write_file(file, &[1; 0x2000]).unwrap();
    assert!(disk.close_file(file));

    disk.keep_replaced();
    disk.mount(2, &base.join("c"), MountOptions::default(), true)
        .unwrap();
    disk.put_drives_back();
    assert_eq!(free_on_c(&disk).0, before - 2);
}

/// Files the guest makes on a drive that was counted never make it too
/// large to count, however many. Mounted again, the folder is judged by
/// all of them.
#[test]
fn new_files_count_when_the_folder_is_mounted_again() {
    use super::host_dir::COUNTED_FILES;
    let (base, mut disk) = drive_of("grows_files", 1, COUNTED_FILES);
    let before = free_on_c(&disk).0;
    for n in 0..COUNTED_FILES * 5 {
        let file = disk.create_file(&format!("C:\\D0\\N{n}"), PSP).unwrap();
        assert!(disk.close_file(file));
    }
    assert_eq!(free_on_c(&disk).0, before);
    disk.mount(2, &base.join("c"), MountOptions::default(), true)
        .unwrap();
    assert_eq!(free_on_c(&disk).0, 0xF_0000 - 0x4000);
}

/// A drive on a folder above that of a counted one, asked for its free
/// space for the first time, is judged by the files that the guest made in
/// the folder below too, and not only once that one's count is taken
/// again, which goes by the host's clock: two deterministic runs would
/// differ.
#[test]
fn new_files_below_count_for_the_drive_above() {
    use super::host_dir::COUNTED_FILES;
    let (base, mut disk) = drive_of("grows_below", 1, COUNTED_FILES);
    disk.mount(3, &base.join("c/D0"), MountOptions::default(), false)
        .unwrap();
    disk.get_disk_free_space32(4).unwrap();
    disk.windows_free_space(4).unwrap();
    for n in 0..COUNTED_FILES * 5 {
        let file = disk.create_file(&format!("D:\\N{n}"), PSP).unwrap();
        assert!(disk.close_file(file));
    }
    assert_eq!(free_on_c(&disk).0, 0xF_0000 - 0x4000);
}

/// A drive that was counted goes on being counted as a program installs
/// many times more than is counted at first, so that its free space
/// doesn't jump in the middle.
#[test]
fn a_counted_drive_may_grow_past_the_limit() {
    use super::host_dir::COUNTED_FOLDERS;
    let (_, mut disk) = drive_of("grows", COUNTED_FOLDERS - 1, 0);
    let before = free_on_c(&disk).0;
    let more = 5 * COUNTED_FOLDERS;
    for d in 0..more {
        disk.create_directory(&format!("C:\\NEW{d}")).unwrap();
    }
    assert_eq!(free_on_c(&disk).0, before - more as u32);
}

/// The built-in Windows counts a CD in clusters of 16 sectors, as many
/// as fill the volume its primary descriptor gives, none of them free:
/// Windows 98 SE gives Drakan's disc of 199641 sectors as 16 sectors of
/// 2048 bytes, 0 free and 12477 in all. DOS keeps single sectors.
#[test]
fn windows_counts_a_cd_in_32_kb_clusters() {
    let base = scratch("windows_cd");
    let mut disk = DiskController::new(base.clone());
    let mut disc = crate::cdrom::iso9660::joliet_disc();
    let pvd = 16 * 2048;
    disc[pvd + 80..pvd + 84].copy_from_slice(&199_641u32.to_le_bytes());
    disk.mount_memory_image(3, "DRAKAN.ISO", disc.into(), cdrom())
        .unwrap();
    assert_eq!(disk.windows_free_space(4), Ok((16, 0, 2048, 12477)));
    assert_eq!(disk.get_disk_free_space32(4), Ok((1, 0, 2048, 0xFFFF)));

    // A folder's disc holds its files.
    fs::create_dir_all(base.join("e")).unwrap();
    fs::write(base.join("e/DATA.BIN"), vec![0u8; 64 * 2048]).unwrap();
    disk.mount(4, &base.join("e"), cdrom(), false).unwrap();
    let (spc, free, bps, total) = disk.windows_free_space(5).unwrap();
    assert_eq!((spc, free, bps), (16, 0, 2048));
    assert!((4..=5).contains(&total), "{total}");
}

/// A file on a CD image can't have its attributes changed: access
/// denied, which Drakan's CD check asks of its icon on the disc. A name
/// the disc hasn't is not found, and one in a directory the disc hasn't
/// is path not found, to getting attributes and setting them alike.
#[test]
fn a_cd_image_file_denies_new_attributes() {
    let mut disk = DiskController::new(scratch("cd_attributes"));
    let disc = crate::cdrom::iso9660::joliet_disc();
    disk.mount_memory_image(3, "JOLIET.ISO", disc.into(), cdrom())
        .unwrap();
    assert_eq!(disk.set_file_attribute("D:\\README.TXT", 0), Err(0x05));
    assert_eq!(disk.set_file_attribute("D:\\PROGRAM_", 0), Err(0x05));
    assert_eq!(disk.set_file_attribute("D:\\NONE.TXT", 0), Err(0x02));
    assert_eq!(disk.set_file_attribute("D:\\NODIR\\A.TXT", 0), Err(0x03));
    assert_eq!(disk.get_file_attribute("D:\\NONE.TXT"), Err(0x02));
    assert_eq!(disk.get_file_attribute("D:\\NODIR\\A.TXT"), Err(0x03));
}

/// DOS sees a folder hard disk as 1 GB of 16 KB clusters, all free when
/// empty, and never less than 512 MB free however much the folder holds:
/// more than Perfect Assassin's LARGE install (360,857,188 bytes) needs.
#[test]
fn dos_free_space_stays_between_512_mb_and_1_gb() {
    use super::search::hard_disk_free as free;
    const MB_512: u64 = 0x8000;
    const DROP: u64 = 65_518 - MB_512;
    assert_eq!(free(0), 65_518);
    assert_eq!(free(1), 65_517);
    // The lowest it gets, exactly 512 MB, and back up on the next cluster
    // to all but one cluster: only an empty folder shows the whole disk.
    assert_eq!(free(DROP), MB_512 as u32);
    assert_eq!(free(DROP + 1), 65_517);
    for used in (1..40 * MB_512).step_by(1_234) {
        let f = free(used) as u64;
        assert!((MB_512..65_518).contains(&f), "{used}: {f}");
        assert!(f * 16384 > 360_857_188, "{used}: {f}");
    }
}

/// The built-in Windows's free space of a folder hard disk stays between
/// 2.75 GB and 3.75 GB in 4 KB clusters, below 4 GB, however much the
/// folder holds, and drops by each cluster written: room for Silent Hill
/// 2's 2.2 GB install whatever the folder holds already (#3171).
#[test]
fn windows_free_space_stays_between_2_75_and_3_75_gb() {
    use super::search::windows_hard_disk_free as free;
    const GB: u64 = 1 << 18;
    assert_eq!(free(0), 0xF_0000);
    assert_eq!(free(1), 0xF_0000 - 1);
    assert_eq!(free(GB - 1), 0xB_0001);
    assert_eq!(free(GB), 0xF_0000);
    for used in (0..20 * GB).step_by(12_345) {
        let f = free(used) as u64;
        assert!((0xB_0001..=0xF_0000).contains(&f), "{used}: {f}");
    }
}

#[test]
fn a_and_b_are_always_floppies() {
    let base = scratch("floppy_letters");
    for d in ["c", "a", "b", "e"] {
        fs::create_dir_all(base.join(d)).unwrap();
    }
    fs::write(base.join("game.iso"), b"").unwrap();
    let mut disk = DiskController::new(base.join("c"));
    assert_eq!(disk.floppy_units(), 0);

    // B: alone makes two units, the first one empty.
    disk.mount(1, &base.join("b"), MountOptions::default(), false).unwrap();
    assert_eq!(disk.drive_kind(1), Some(DriveKind::Floppy));
    assert_eq!(disk.floppy_units(), 2);
    let hdd = MountOptions { kind: DriveKind::HardDisk, read_only: true, ..Default::default() };
    disk.mount(0, &base.join("a"), hdd.clone(), false).unwrap();
    let info = disk.drive_info(0).unwrap();
    assert_eq!((info.kind, info.read_only), (DriveKind::Floppy, true));
    // The mount stays as asked for, for the configuration file.
    assert_eq!(info.mount.unwrap().opts, hdd);
    disk.unmount(1).unwrap();
    assert_eq!(disk.floppy_units(), 1);

    assert!(disk.mount(1, &base.join("b"), cdrom(), false).unwrap_err().contains("floppy"));
    assert!(disk.mount(1, &base.join("game.iso"), MountOptions::default(), false).is_err());
    assert!(!disk.is_mounted(1));

    // Other letters keep the type they are given.
    disk.mount(4, &base.join("e"), MountOptions::default(), false).unwrap();
    assert_eq!(disk.drive_kind(4), Some(DriveKind::HardDisk));
}

#[test]
fn floppies_have_a_1_44_mb_diskette_layout() {
    let floppy = DriveKind::Floppy.layout();
    assert_eq!((floppy.sectors_per_fat, floppy.first_dir_sector(), floppy.first_data_sector()), (9, 19, 33));
    assert_eq!((floppy.total_sectors(), floppy.cylinders(), floppy.fs_type()), (2880, 80, b"FAT12   "));
    // The BPB of a DOS-formatted 1.44 MB diskette.
    assert_eq!(
        floppy.bpb()[..0x15],
        [0x00, 0x02, 0x01, 0x01, 0x00, 0x02, 0xE0, 0x00, 0x40, 0x0B, 0xF0, 0x09, 0x00, 0x12, 0x00, 0x02, 0x00, 0, 0, 0, 0]
    );
    assert_eq!(floppy.bpb()[0x15..], [0; 10]);

    // A hard disk is a 1 GB FAT16 partition, as FORMAT makes one, on a
    // BIOS that translates it to 64 heads.
    let hdd = DriveKind::HardDisk.layout();
    assert_eq!((hdd.sectors_per_fat, hdd.fs_type()), (256, b"FAT16   "));
    assert_eq!(hdd.first_data_sector(), 1 + 2 * 256 + 32);
    assert_eq!(hdd.total_sectors(), 545 + 32 * 65_518);
    assert!(hdd.total_sectors() <= 2 * 1024 * 1024);
    assert_eq!((hdd.heads, hdd.cylinders()), (64, 521));
    let bpb = hdd.bpb();
    assert_eq!((bpb[0x08], bpb[0x09], bpb[0x0A]), (0, 0, 0xF8));
    assert_eq!(u32::from_le_bytes(bpb[0x15..0x19].try_into().unwrap()), hdd.total_sectors());
}

#[test]
fn disks_mounted_by_number_are_the_bioses_alone() {
    let base = scratch("numbered");
    // A blank hard disk, and floppies without a file system.
    fs::write(base.join("blank.img"), vec![0u8; 16 * 63 * 512 * 4]).unwrap();
    fs::write(base.join("booter1.img"), vec![0u8; 368_640]).unwrap();
    fs::write(base.join("booter2.img"), vec![0u8; 368_640]).unwrap();
    fs::create_dir_all(base.join("dir")).unwrap();
    fs::create_dir_all(base.join("c")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let image = |name: &str| base.join(name);
    let list = MountOptions { more_images: vec![image("booter2.img")], ..MountOptions::default() };

    // Lettered drives need a file system; numbered ones take the sectors.
    assert!(disk.mount(3, &image("blank.img"), MountOptions::default(), false).is_err());
    disk.mount(numbered_drive(2), &image("blank.img"), MountOptions::default(), false).unwrap();
    disk.mount(numbered_drive(0), &image("booter1.img"), list, false).unwrap();
    let hdd = disk.bios_image(numbered_drive(2)).unwrap();
    assert_eq!((hdd.is_floppy(), hdd.geometry().heads, hdd.geometry().cylinders), (false, 16, 4));
    assert_eq!(disk.drive_kind(numbered_drive(0)), Some(DriveKind::Floppy));
    assert!(disk.bios_image(numbered_drive(0)).unwrap().is_floppy());

    // DOS doesn't have them; they take images only, and each once.
    assert_eq!(disk.mounted_drives().len(), 2, "C: and Z:");
    assert_eq!(disk.numbered_drives().iter().map(DriveInfo::name).collect::<Vec<_>>(), ["0", "2"]);
    assert!(disk.mount(numbered_drive(3), &base.join("dir"), MountOptions::default(), false).is_err());
    let twice = disk.mount(numbered_drive(3), &image("blank.img"), MountOptions::default(), false);
    assert!(twice.unwrap_err().contains("already mounted as 2"));
    assert!(disk.swap_image(numbered_drive(0)).unwrap().unwrap().starts_with("Drive 0 disk 2 of 2"));
    // Disk control picks any of them, and adds to and takes from them.
    fs::write(base.join("booter3.img"), vec![0u8; 368_640]).unwrap();
    disk.add_image(numbered_drive(0), &image("booter3.img")).unwrap();
    assert!(disk.add_image(numbered_drive(0), &image("booter3.img")).is_err(), "each image once");
    assert_eq!(disk.images(numbered_drive(0)).map(|(list, i)| (list.len(), i)), Some((3, 1)));
    assert!(disk.select_image(numbered_drive(0), 2).unwrap().unwrap().starts_with("Drive 0 disk 3 of 3"));
    assert_eq!(disk.select_image(numbered_drive(0), 2), Ok(None));
    assert!(disk.select_image(numbered_drive(0), 3).is_err());
    assert!(disk.remove_image(numbered_drive(0), 2).is_err(), "it is in");
    disk.remove_image(numbered_drive(0), 0).unwrap();
    assert_eq!(disk.images(numbered_drive(0)).map(|(list, i)| (list.len(), i)), Some((2, 1)));
    assert!(disk.images(DRIVE_C).is_none());

    // Floppy unit 00h is disk 0 before A:; hard disk 80h is disk 2,
    // and the hard disk drives follow in the units left.
    assert_eq!((disk.floppy_units(), disk.floppy_unit(0), disk.floppy_unit(1)), (1, numbered_drive(0), 1));
    assert_eq!(disk.hard_disk_units(|_| true), [numbered_drive(2), DRIVE_C]);
    assert_eq!(disk.hard_disk_units(|d| disk.bios_image(d).is_some()), [numbered_drive(2)]);
    disk.unmount(numbered_drive(2)).unwrap();
    disk.mount(numbered_drive(3), &image("blank.img"), MountOptions::default(), false).unwrap();
    assert_eq!(disk.hard_disk_units(|_| true), [DRIVE_C, numbered_drive(3)]);
    assert_eq!(disk.hard_disk_units(|d| disk.bios_image(d).is_some()), [numbered_drive(3)]);
}

#[test]
fn volume_label_comes_from_the_searched_drive() {
    let base = scratch("label");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("d")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions {
        kind: DriveKind::CdRom,
        label: Some("gamecd_disk1".to_string()),
        read_only: false,
        ..Default::default()
    };
    disk.mount(3, &base.join("d"), opts, false).unwrap();

    let c = disk.find_directory_entry("*.*", 0, 0x08).unwrap();
    assert_eq!((c.filename.as_str(), c.attr), ("RUSTDOS", 0x08));
    let d = disk.find_directory_entry("D:\\*.*", 0, 0x08).unwrap();
    assert_eq!(d.filename, "GAMECD_D.ISK");
    assert_eq!(disk.volume_label(3).unwrap(), "GAMECD_DISK");
}

/// A label SetVolumeLabelA set stands in for the mount's, in DOS's
/// search too, and a state's labels replace it: none gives back the
/// mount's.
#[test]
fn a_set_label_is_shown_and_kept_by_a_state() {
    let base = scratch("set_label");
    fs::create_dir_all(base.join("c")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.set_volume_label(DRIVE_C, "GAMES");
    assert_eq!(disk.volume_label(DRIVE_C).unwrap(), "GAMES");
    let c = disk.find_directory_entry("*.*", 0, 0x08).unwrap();
    assert_eq!(c.filename, "GAMES");
    let labels = disk.set_labels();
    assert_eq!(labels, [(DRIVE_C, "GAMES".to_string())]);

    disk.restore_set_labels(&[]);
    assert_eq!(disk.volume_label(DRIVE_C).unwrap(), "RUSTDOS");
    disk.restore_set_labels(&labels);
    assert_eq!(disk.volume_label(DRIVE_C).unwrap(), "GAMES");
}

#[test]
fn creating_a_file_that_exists_empties_it_once_the_handle_is_used() {
    let base = scratch("create_truncates");
    fs::write(base.join("SAVE.DAT"), b"a long old save").unwrap();
    fs::write(base.join("KEEP.DAT"), b"kept").unwrap();
    fs::write(base.join("EMPTY.DAT"), b"old").unwrap();
    let mut disk = DiskController::new(base.clone());

    // Create, write something shorter, close: only the new bytes.
    let h = disk.create_file("C:\\SAVE.DAT", PSP).unwrap();
    assert_eq!(disk.seek_file(h, 0, 2), Ok(0));
    assert_eq!(disk.write_file(h, b"new"), Ok(3));
    disk.close_file(h);
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"new");
    // Closed at once: empty.
    let h = disk.create_file("C:\\EMPTY.DAT", PSP).unwrap();
    disk.close_file(h);
    assert_eq!(fs::read(base.join("EMPTY.DAT")).unwrap(), b"");
    // Until the program uses the handle, the old bytes are kept, so a
    // crash between the create and the write loses nothing.
    let h = disk.create_file("C:\\KEEP.DAT", PSP).unwrap();
    assert_eq!(fs::read(base.join("KEEP.DAT")).unwrap(), b"kept");
    assert_eq!(disk.read_file(h, 10), Ok(Vec::new()));
    assert_eq!(fs::read(base.join("KEEP.DAT")).unwrap(), b"");
    disk.close_file(h);
    // Opened again by name, the file is empty, and stays as the second
    // handle writes it.
    fs::write(base.join("KEEP.DAT"), b"kept").unwrap();
    let created = disk.create_file("C:\\KEEP.DAT", PSP).unwrap();
    let again = disk.open_file("C:\\KEEP.DAT", 0x02, PSP).unwrap();
    assert_eq!(disk.write_file(again, b"xy"), Ok(2));
    disk.close_file(again);
    disk.close_file(created);
    assert_eq!(fs::read(base.join("KEEP.DAT")).unwrap(), b"xy");
    // A create the program got no handle for leaves the file alone.
    let h = disk.create_file("C:\\KEEP.DAT", PSP).unwrap();
    disk.close_unused(h);
    assert_eq!(fs::read(base.join("KEEP.DAT")).unwrap(), b"xy");

    // The same on a disk image.
    let blank = DiskImage::from_memory("F.IMA", MemoryImage::new(1_474_560), true, None, false).unwrap();
    fat::format(&blank, 0, 2880, None).unwrap();
    let bytes = blank.memory().unwrap().clone();
    disk.mount_memory_image(0, "DISK1.IMA", bytes, MountOptions::default()).unwrap();
    let h = disk.create_file("A:\\SAVE.DAT", PSP).unwrap();
    disk.write_file(h, b"a long old save").unwrap();
    disk.close_file(h);
    let h = disk.create_file("A:\\SAVE.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"new"), Ok(3));
    disk.close_file(h);
    assert!(matches!(disk.file_data("A:\\SAVE.DAT").map(|f| f.read()), Some(Ok(d)) if &d[..] == b"new"));

    // Deleted or renamed on the image before the handle is used: the
    // file is emptied first, and closing the handle later leaves a file
    // made in the freed entry alone.
    let h = disk.create_file("A:\\SAVE.DAT", PSP).unwrap();
    disk.delete_file("A:\\SAVE.DAT").unwrap();
    let other = disk.create_file("A:\\OTHER.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(other, b"other"), Ok(5));
    disk.close_file(other);
    disk.close_file(h);
    assert!(matches!(disk.file_data("A:\\OTHER.DAT").map(|f| f.read()), Some(Ok(d)) if &d[..] == b"other"));
    let h = disk.create_file("A:\\OTHER.DAT", PSP).unwrap();
    disk.rename_file("A:\\OTHER.DAT", "A:\\MOVED.DAT").unwrap();
    disk.close_file(h);
    assert!(matches!(disk.file_data("A:\\MOVED.DAT").map(|f| f.read()), Some(Ok(d)) if d.is_empty()));
}

#[test]
fn a_save_state_keeps_a_created_file_waiting_to_be_emptied() {
    let base = scratch("create_state");
    fs::write(base.join("SAVE.DAT"), b"old save").unwrap();
    let mut disk = DiskController::new(base.clone());
    let h = disk.create_file("C:\\SAVE.DAT", PSP).unwrap();
    // Saving leaves the old bytes on disk.
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"old save");
    // Loaded back, the handle still empties the file when used.
    let mut loaded = DiskController::new(base.clone());
    let lost = loaded.load_state(&mut crate::savestate::Reader::new(&w.buf)).unwrap();
    assert!(lost.is_empty());
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"old save");
    assert_eq!(loaded.write_file(h, b"new"), Ok(3));
    loaded.close_file(h);
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"new");
}

#[test]
fn an_aborted_program_keeps_the_file_its_create_left_unused() {
    let base = scratch("create_abort");
    fs::write(base.join("SAVE.DAT"), b"old save").unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.create_file("C:\\SAVE.DAT", PSP).unwrap();
    disk.close_all_files();
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"old save");
}

#[test]
fn a_create_empties_the_file_for_a_handle_opened_before_it() {
    let base = scratch("create_shared");
    fs::write(base.join("SAVE.DAT"), b"old save").unwrap();
    let mut disk = DiskController::new(base.clone());
    let before = disk.open_file("C:\\SAVE.DAT", 0x02, PSP).unwrap();
    let created = disk.create_file("C:\\SAVE.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(before, b"new"), Ok(3));
    disk.close_file(before);
    disk.close_file(created);
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"new");
    // A whole-file write by name empties first, not after.
    let created = disk.create_file("C:\\SAVE.DAT", PSP).unwrap();
    disk.write_whole_file("C:\\SAVE.DAT", b"copied", None).unwrap();
    disk.close_file(created);
    assert_eq!(fs::read(base.join("SAVE.DAT")).unwrap(), b"copied");
}

#[test]
fn unmounting_empties_a_created_file_waiting_for_its_first_use() {
    let base = scratch("create_unmount");
    fs::create_dir_all(base.join("D")).unwrap();
    fs::write(base.join("D").join("CFG.DAT"), b"old config").unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.mount(3, &base.join("D"), MountOptions::default(), false).unwrap();
    disk.create_file("D:\\CFG.DAT", PSP).unwrap();
    disk.unmount(3).unwrap();
    assert_eq!(fs::read(base.join("D").join("CFG.DAT")).unwrap(), b"");
}

#[test]
fn a_read_only_file_opened_for_writing_is_access_denied() {
    let base = scratch("read_only_open");
    let save = base.join("SAVE.DAT");
    fs::write(&save, b"old").unwrap();
    let writable = fs::metadata(&save).unwrap().permissions();
    let mut perms = writable.clone();
    perms.set_readonly(true);
    fs::set_permissions(&save, perms).unwrap();
    // Root on Unix writes read-only files anyway: nothing to check.
    let root = fs::OpenOptions::new().write(true).open(&save).is_ok();
    let mut disk = DiskController::new(base.clone());
    // Reading is fine; writing is access denied (05h), as on a FAT
    // disk.
    let results = [
        disk.open_file("C:\\SAVE.DAT", 0, PSP).map(|_| ()),
        disk.open_file("C:\\SAVE.DAT", 1, PSP).map(|_| ()),
        disk.open_file("C:\\SAVE.DAT", 2, PSP).map(|_| ()),
        disk.create_file("C:\\SAVE.DAT", PSP).map(|_| ()),
    ];
    // Put the attribute back first, so a failure leaves a file the
    // next run can delete.
    fs::set_permissions(&save, writable).unwrap();
    if !root {
        assert_eq!(results, [Ok(()), Err(0x05), Err(0x05), Err(0x05)]);
    }
}

#[test]
fn a_missing_file_or_folder_on_a_host_drive() {
    let base = scratch("missing_open");
    fs::write(base.join("SAVE.DAT"), b"old").unwrap();
    let mut disk = DiskController::new(base.clone());
    // A missing file in a folder that's there is file not found (02h);
    // a missing folder on the way, or a file used as one, is path not
    // found (03h), as in DOS.
    assert_eq!(disk.open_file("C:\\NONE.DAT", 2, PSP), Err(0x02));
    assert_eq!(disk.open_file("C:\\NODIR\\SAVE.DAT", 0, PSP), Err(0x03));
    assert_eq!(disk.create_file("C:\\NODIR\\SAVE.DAT", PSP), Err(0x03));
    assert_eq!(disk.open_file("C:\\SAVE.DAT\\X.DAT", 0, PSP), Err(0x03));
    assert_eq!(disk.create_file("C:\\SAVE.DAT\\X.DAT", PSP), Err(0x03));
}

#[test]
fn a_file_on_an_image_is_found_by_its_long_name() {
    let mut disk = DiskController::new(scratch("long-on-image"));
    let c = DiskImage::blank_hard_disk("C.IMG", 8 << 20, None).unwrap();
    disk.mount_disk_image(DRIVE_C, c, MountOptions::default()).unwrap();
    disk.long_name_call(|d| d.create_directory(r"C:\My Game")).unwrap();
    let h = disk.long_name_call(|d| d.create_file(r"C:\My Game\Run Me.exe", PSP)).unwrap();
    disk.close_file(h);
    // DOS's 8.3 names don't find it; its long name does, as its DOS path.
    assert!(!disk.is_file(r"C:\MY GAME\RUN ME.EXE"));
    assert_eq!(
        disk.fat_file_by_long_name(r"C:\MY GAME\RUN ME.EXE").as_deref(),
        Some(r"C:\MYGAME~1\RUNME~1.EXE")
    );
    assert!(disk.is_file(r"C:\MYGAME~1\RUNME~1.EXE"));
    // A folder, or a name that isn't there, isn't a file.
    assert_eq!(disk.fat_file_by_long_name(r"C:\MY GAME"), None);
    assert_eq!(disk.fat_file_by_long_name(r"C:\MY GAME\NONE.EXE"), None);
}

#[test]
fn loading_an_empty_c_hides_the_current_host_folder() {
    let base = scratch("empty_c");
    fs::write(base.join("MARK.TXT"), b"original").unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.empty_drive_c();
    disk.set_current_drive(DRIVE_Z);
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);

    let mut loaded = DiskController::new(base.clone());
    assert!(loaded.is_file("C:\\MARK.TXT"));
    loaded.load_state(&mut crate::savestate::Reader::new(&w.buf)).unwrap();
    assert_eq!(loaded.get_current_drive(), DRIVE_Z);
    assert_eq!(loaded.drive_kind(DRIVE_C), Some(DriveKind::Virtual));
    assert!(!loaded.is_file("C:\\MARK.TXT"));
    assert!(loaded.create_file("C:\\NEW.TXT", PSP).is_err());
    assert_eq!(fs::read(base.join("MARK.TXT")).unwrap(), b"original");
}

#[test]
fn loading_c_without_a_host_path_keeps_an_image_in_memory() {
    let mut disk = DiskController::new(scratch("memory_c"));
    let image = DiskImage::blank_hard_disk("C.IMG", 8 << 20, None).unwrap();
    disk.mount_disk_image(DRIVE_C, image, MountOptions::default()).unwrap();
    let handle = disk.create_file("C:\\MARK.TXT", PSP).unwrap();
    disk.close_file(handle);
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);

    disk.load_state(&mut crate::savestate::Reader::new(&w.buf)).unwrap();
    assert!(disk.is_file("C:\\MARK.TXT"));
}

#[test]
fn images_held_in_memory() {
    let mut disk = DiskController::new(scratch("memimage"));
    // A hard disk made for C:, and files put on it.
    let c = DiskImage::blank_hard_disk("C.IMG", 8 << 20, Some("web")).unwrap();
    disk.mount_disk_image(DRIVE_C, c, MountOptions::default()).unwrap();
    disk.fat_volume(DRIVE_C).unwrap().put_file(&["GAMES", "KEEN", "KEEN1.EXE"], b"MZ", 0, 0x5021).unwrap();
    assert!(disk.is_file("C:\\GAMES\\KEEN\\KEEN1.EXE") && disk.is_directory("C:\\GAMES"));
    let info = disk.drive_info(DRIVE_C).unwrap();
    assert_eq!((info.kind, info.label.as_str(), info.read_only), (DriveKind::HardDisk, "WEB", false));
    assert!(info.mount.is_none() && info.root.is_none());

    // A floppy image's bytes as A:, written through DOS.
    let blank = DiskImage::from_memory("F.IMG", MemoryImage::new(1_474_560), true, None, false).unwrap();
    fat::format(&blank, 0, 2880, None).unwrap();
    let bytes = blank.memory().unwrap().clone();
    disk.mount_memory_image(0, "DISK1.IMA", bytes.clone(), MountOptions::default()).unwrap();
    assert_eq!(disk.drive_kind(0), Some(DriveKind::Floppy));
    disk.bios_image(0).unwrap().take_written();
    let h = disk.create_file("A:\\SAVE.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"saved"), Ok(5));
    disk.close_file(h);
    assert!(!disk.bios_image(0).unwrap().take_written().is_empty());
    assert!(matches!(disk.file_data("A:\\SAVE.DAT").map(|f| f.read()), Some(Ok(d)) if &d[..] == b"saved"));

    // Not a CD in a floppy drive or as C:, nor junk anywhere.
    let cd = MountOptions { kind: DriveKind::CdRom, ..MountOptions::default() };
    assert!(disk.mount_memory_image(1, "B.ISO", bytes.clone(), cd.clone()).is_err());
    assert!(disk.mount_memory_image(DRIVE_C, "C.ISO", bytes, cd).is_err());
    assert!(disk.mount_memory_image(3, "junk.dat", vec![1; 5000].into(), MountOptions::default()).is_err());
    assert!(!disk.is_mounted(3) && disk.is_file("C:\\GAMES\\KEEN\\KEEN1.EXE"));
}

#[test]
fn drives_held_in_memory() {
    let base = scratch("memory");
    let mut disk = DiskController::new(base);
    let mut files = MemFs::new();
    files.insert("GUS\\MIDI\\PIANO.PAT", &b"0123456789"[..]);
    files.insert("GUS\\README.TXT", &b"hi"[..]);
    disk.mount_memory(23, files.clone(), "patches").unwrap();
    assert!(disk.mount_memory(23, files.clone(), "again").is_err());
    assert!(disk.mount_memory(DRIVE_C, files.clone(), "c").is_err());
    assert!(disk.mount_memory(DRIVE_Z, files, "z").is_err());
    let info = disk.drive_info(23).unwrap();
    assert_eq!((info.kind, info.root, info.label.as_str(), info.read_only), (DriveKind::Virtual, None, "PATCHES", true));

    // Directories, with their dot entries and only when asked for.
    let names = |disk: &DiskController, spec: &str, attr: u16| -> Vec<(String, u8)> {
        disk.list_directory(spec, attr).unwrap().into_iter().map(|e| (e.filename, e.attr)).collect()
    };
    assert_eq!(names(&disk, "X:\\*.*", 0x10), [("GUS".to_string(), 0x11)]);
    assert!(names(&disk, "X:\\*.*", 0).is_empty());
    assert_eq!(
        names(&disk, "X:\\GUS\\*.*", 0x10),
        [("..".to_string(), 0x10), (".".to_string(), 0x10), ("MIDI".to_string(), 0x11), ("README.TXT".to_string(), 0x21)]
    );
    assert_eq!(names(&disk, "X:\\GUS\\MIDI\\*.PAT", 0), [("PIANO.PAT".to_string(), 0x21)]);
    assert_eq!(disk.list_directory("X:\\NOPE\\*.*", 0).err(), Some(0x03));
    assert_eq!(disk.get_file_attribute("X:\\GUS"), Ok(0x11));
    assert_eq!(disk.get_file_attribute("X:\\GUS\\README.TXT"), Ok(0x21));
    assert_eq!(disk.get_file_attribute("X:\\GUS\\NOPE.TXT"), Err(0x02));
    assert!(disk.is_directory("X:\\GUS\\MIDI") && !disk.is_directory("X:\\GUS\\README.TXT"));
    assert!(disk.is_file("x:/gus/readme.txt") && !disk.is_file("X:\\GUS"));

    // Relative to the drive's current directory.
    assert!(disk.set_current_directory("X:\\GUS\\MIDI"));
    assert!(!disk.set_current_directory("X:\\GUS\\README.TXT"));
    assert_eq!(disk.get_current_directory_of(23).as_deref(), Some("GUS\\MIDI"));
    assert_eq!(disk.qualify_path("X:PIANO.PAT").as_deref(), Some("X:\\GUS\\MIDI\\PIANO.PAT"));
    assert!(matches!(disk.file_data("X:..\\README.TXT"), Some(FileData::Memory(d)) if &d[..] == b"hi"));

    // Read-only files, read from where the last read ended.
    let h = disk.open_file("X:PIANO.PAT", 2, PSP).unwrap();
    assert_eq!(disk.handle_drive(h), Some(23));
    assert_eq!(disk.read_file(h, 4).unwrap(), b"0123");
    assert_eq!(disk.read_file(h, 2).unwrap(), b"45");
    assert_eq!(disk.read_file(h, 100).unwrap(), b"6789");
    assert_eq!(disk.read_file(h, 1).unwrap(), b"");
    assert_eq!(disk.seek_file(h, -3, 2), Ok(7));
    assert_eq!(disk.position(h), Some(7));
    assert_eq!(disk.read_file(h, 5).unwrap(), b"789");
    assert_eq!(disk.seek_file(h, 20, 0), Ok(20));
    assert_eq!(disk.read_file(h, 1).unwrap(), b"");
    assert_eq!(disk.seek_file(h, -21, 1), Err(0x19));
    assert_eq!(disk.write_file(h, b"x"), Err(0x05));
    assert_eq!(disk.file_time(h), Ok((MEMORY_TIME, MEMORY_DATE)));
    assert_eq!(disk.open_file("X:PIANO.PAT", 1, PSP), Err(0x05));
    assert_eq!(disk.open_file("X:NOPE.PAT", 0, PSP), Err(0x02));
    assert_eq!(disk.open_file("X:\\NOPE\\PIANO.PAT", 0, PSP), Err(0x03));
    assert_eq!(disk.open_file("X:\\GUS", 0, PSP), Err(0x05));
    assert_eq!(disk.create_file("X:NEW.PAT", PSP), Err(0x05));
    assert_eq!(disk.create_directory("X:\\NEW"), Err(0x05));

    disk.unmount(23).unwrap();
    assert!(disk.read_file(h, 1).is_err());
    assert!(!disk.is_file("X:\\GUS\\README.TXT"));
}

#[test]
fn cd_directories_show_their_records() {
    let mut disk = DiskController::new(scratch("dir-records"));
    let record = |time: u16, hidden| crate::cdrom::Extent { lba: 20, size: 2048, time, date: 0x1F5F, hidden };
    let mut files = MemFs::new();
    files.insert_dir_record("", record(1 << 11, false));
    files.insert_dir_record("DATA", record(2 << 11, false));
    files.insert_dir_record("DATA\\SECRET", record(3 << 11, true));
    files.insert("DATA\\SECRET\\KEY.DAT", &b"key"[..]);
    files.insert("DATA\\PLAIN\\A.DAT", &b"a"[..]);
    disk.mount_memory(23, files, "disc").unwrap();

    let times = |spec: &str, attr: u16| -> Vec<(String, u8, u16)> {
        disk.list_directory(spec, attr).unwrap().into_iter().map(|e| (e.filename, e.attr, e.dos_time)).collect()
    };
    // ".." has the parent's record (the root's), "." the directory's own;
    // a directory without a record shows the drive's default.
    assert_eq!(
        times("X:\\DATA\\*.*", 0x10),
        [("..".to_string(), 0x10, 1 << 11), (".".to_string(), 0x10, 2 << 11), ("PLAIN".to_string(), 0x11, MEMORY_TIME)]
    );
    // A hidden directory is listed only when hidden entries are asked for.
    assert_eq!(times("X:\\DATA\\S*.*", 0x12), [("SECRET".to_string(), 0x13, 3 << 11)]);
    assert_eq!(disk.get_file_attribute("X:\\DATA\\SECRET"), Ok(0x13));
    assert_eq!(times("X:\\DATA\\SECRET\\*.*", 0x10)[..2], [("..".to_string(), 0x10, 2 << 11), (".".to_string(), 0x10, 3 << 11)]);
    let plain = disk.list_directory("X:\\DATA\\PLAIN\\*.*", 0x10).unwrap();
    assert_eq!((plain[0].dos_time, plain[0].dos_date), (2 << 11, 0x1F5F));
    assert_eq!((plain[1].dos_time, plain[1].dos_date), (MEMORY_TIME, MEMORY_DATE));
}

/// Names for Tab: on a disc whose primary names lost their extensions,
/// each file goes by its Joliet name where that is an 8.3 name an
/// ordinary DOS open finds it by, and by its DOS name where only that
/// fits what was typed. A file whose primary name has a '_' for a
/// character ISO 9660 doesn't allow there, as a disc that is otherwise
/// ordinary can have, keeps its DOS name WIN_95.EXE, which has its
/// extension: a program run as "WIN-95.EXE" would keep that name, which
/// FindFirst doesn't find. Its Joliet name still opens it. DIR keeps
/// the primary names.
#[test]
fn completion_lists_the_joliet_names_dos_opens() {
    let mut disk = DiskController::new(scratch("mangled_joliet"));
    let disc = crate::cdrom::iso9660::mangled_joliet_disc();
    disk.mount_memory_image(3, "MANGLED.ISO", disc.into(), cdrom())
        .unwrap();
    let names = |spec: &str, attr: u16| -> Vec<String> {
        let mut names: Vec<String> = disk
            .list_directory_by_open_names(spec, attr)
            .unwrap()
            .into_iter()
            .map(|e| e.filename)
            .filter(|n| n != "." && n != "..")
            .collect();
        names.sort();
        names
    };
    // INSTALL_'s Joliet name TAKEN.TXT opens TAKEN.TXT, another file,
    // and "nsenglishres.dll" isn't 8.3: both keep their DOS names. So do
    // DATA_1 (Joliet "DATA") and WIN_95.EXE, whose extensions are their
    // Joliet names'.
    assert_eq!(
        names("D:\\*.*", 0x16),
        [
            "DATA_1",
            "INSTALL_",
            "NSENGLIS.DLL",
            "README.TXT",
            "ROLAND.INI",
            "SETUP.EXE",
            "TAKEN.TXT",
            "WIN_95.EXE"
        ]
    );
    assert_eq!(
        names("D:\\*.*", 0x06),
        [
            "INSTALL_",
            "NSENGLIS.DLL",
            "README.TXT",
            "ROLAND.INI",
            "SETUP.EXE",
            "TAKEN.TXT",
            "WIN_95.EXE"
        ]
    );
    assert_eq!(names("D:\\SE*.*", 0x16), ["SETUP.EXE"]);
    assert_eq!(names("D:\\SETUP.E*", 0x16), ["SETUP.EXE"]);
    assert_eq!(names("D:\\DATA\\G*.*", 0x16), ["GAME.EXE"]);
    assert_eq!(names("D:\\DATA_1\\*.*", 0x16), ["GAME.EXE"]);
    // The DOS name, where only it fits.
    assert_eq!(names("D:\\SETUP_*.*", 0x16), ["SETUP_44"]);
    assert_eq!(names("D:\\README3*.*", 0x16), ["README34"]);
    assert_eq!(names("D:\\WIN*.*", 0x16), ["WIN_95.EXE"]);
    assert_eq!(names("D:\\WIN-*.*", 0x16), Vec::<String>::new());
    // Each name offered opens the file it stands for.
    let h = disk.open_file("D:\\SETUP.EXE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), [30; 4]);
    let h = disk.open_file("D:\\DATA\\GAME.EXE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), [36; 4]);
    let h = disk.open_file("D:\\TAKEN.TXT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), [34; 4]);
    let h = disk.open_file("D:\\WIN-95.EXE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), [37; 4]);
    // DIR and FindFirst keep the primary names.
    let mut listed: Vec<String> = disk
        .list_directory("D:\\*.*", 0x16)
        .unwrap()
        .into_iter()
        .map(|e| e.filename)
        .collect();
    listed.sort();
    assert_eq!(
        listed,
        [
            "DATA_1",
            "INSTALL_",
            "NSENGLIS.DLL",
            "README34",
            "ROLAND.INI",
            "SETUP_44",
            "TAKEN.TXT",
            "WIN_95.EXE"
        ]
    );
}

/// On a UDF bridge disc, an ordinary open finds LONGNAME.DOC by its UDF
/// name "B&W.DOC", but the DOS name has the same extension, so Tab
/// offers the DOS name, as DIR lists it. (A long name with another
/// extension is offered from the same long names, which
/// `completion_lists_the_joliet_names_dos_opens` checks.)
#[test]
fn completion_keeps_a_udf_discs_dos_names_with_their_extensions() {
    let mut disk = DiskController::new(scratch("completion_udf"));
    let disc = crate::cdrom::iso9660::udf_bridge_disc(1);
    disk.mount_memory_image(3, "UDF.ISO", disc.into(), cdrom())
        .unwrap();
    let names = |spec: &str| -> Vec<String> {
        let entries = disk.list_directory_by_open_names(spec, 0x16).unwrap();
        entries.into_iter().map(|e| e.filename).collect()
    };
    assert_eq!(names("D:\\B*.*"), Vec::<String>::new());
    assert_eq!(names("D:\\LONG*.*"), ["LONGNAME.DOC"]);
    let h = disk.open_file("D:\\B&W.DOC", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), [35; 4]);
}

/// On discs with no entry an ordinary open finds by an 8.3 long name
/// other than its DOS name (ISO 9660 without Joliet, whose opens don't
/// take long names, and a Joliet disc whose primary names are whole),
/// completion lists what DIR lists.
#[test]
fn completion_lists_dir_names_on_other_discs() {
    for (name, disc) in [
        ("PRIMARY.ISO", crate::cdrom::iso9660::primary_iso_disc()),
        ("JOLIET.ISO", crate::cdrom::iso9660::joliet_disc()),
    ] {
        let mut disk = DiskController::new(scratch("completion_other_discs"));
        disk.mount_memory_image(3, name, disc.into(), cdrom())
            .unwrap();
        for spec in [
            "D:\\*.*",
            "D:\\N*.*",
            "D:\\PROGRAM_\\*.*",
            "D:\\INSTALLD\\*.*",
        ] {
            let listed = |by_open: bool| -> Option<Vec<String>> {
                let entries = if by_open {
                    disk.list_directory_by_open_names(spec, 0x16)
                } else {
                    disk.list_directory(spec, 0x16)
                };
                let mut names: Vec<String> =
                    entries.ok()?.into_iter().map(|e| e.filename).collect();
                names.sort();
                Some(names)
            };
            assert_eq!(listed(true), listed(false), "{name} {spec}");
        }
    }
}

#[test]
fn a_joliet_cd_has_long_names() {
    let mut disk = DiskController::new(scratch("joliet"));
    let disc = crate::cdrom::iso9660::joliet_disc();
    disk.mount_memory_image(3, "JOLIET.ISO", disc.into(), cdrom())
        .unwrap();
    // A CD image with Joliet names, which GetVolumeInformationA reports
    // with FS_UNICODE_STORED_ON_DISK.
    assert!(disk.cd_image(3).is_some());
    assert_eq!(disk.cd_long_names(3), Some(LongNames::Joliet));

    // DOS lists the primary tree's names.
    let listed: Vec<String> = disk
        .list_directory("D:\\*.*", 0x10)
        .unwrap()
        .into_iter()
        .map(|e| e.filename)
        .collect();
    assert!(listed.contains(&"NSENGLIS.DLL".to_string()), "{:?}", listed);
    assert!(
        !listed.iter().any(|name| name.contains("nsenglish")),
        "{:?}",
        listed
    );
    // Windows programs get the Joliet names for them, and open them by
    // those.
    let long = disk.long_names("D:\\").unwrap();
    let pair = |long: &str, short: &str| (long.to_string(), short.to_string());
    assert!(
        long.contains(&pair("nsenglishres.dll", "NSENGLIS.DLL")),
        "{:?}",
        long
    );
    assert!(
        long.contains(&pair("DOSONLY.BAT", "DOSONLY.BAT")),
        "{:?}",
        long
    );
    let inside = disk.long_names("D:\\Program Files").unwrap();
    assert_eq!(*inside, [pair("setup.ini", "SETUP.INI")]);
    assert!(disk.is_file("D:\\nsenglishres.dll"));
    assert!(disk.is_file("d:\\program files\\Setup.ini"));
    assert!(disk.is_directory("D:\\Program Files"));
    // A name that is neither: a Win32 call doesn't find it, and DOS's
    // calls cut it to the 8.3 name NSENGLIS.DLL, which is there.
    assert!(!disk.long_name_call(|d| d.is_file("D:\\nsenglish.dll")));
    assert!(disk.is_file("D:\\nsenglish.dll"));
    let h = disk.open_file("D:\\NSEnglishRes.dll", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), [30; 5]);
    assert!(disk.set_current_directory("D:\\Program Files"));
    assert_eq!(
        disk.get_current_directory_of(3).as_deref(),
        Some("PROGRAM_")
    );
    assert!(disk.is_file("D:setup.ini"));
}

/// A Windows installer can open the primary ISO name on a disc without
/// Joliet. DOS still lists and opens the generated short name.
#[test]
fn a_primary_iso_cd_keeps_its_long_names_for_windows() {
    let mut disk = DiskController::new(scratch("primary_iso_long_names"));
    let disc = crate::cdrom::iso9660::primary_iso_disc();
    disk.mount_memory_image(3, "PRIMARY.ISO", disc.into(), cdrom())
        .unwrap();
    assert_eq!(disk.cd_long_names(3), Some(LongNames::Primary));

    let long = r"D:\InstallData\SETUP.INI";
    let short = r"D:\INSTAL~1\SETUP.INI";
    let names = disk.list_directory(r"D:\*.*", 0x10).unwrap();
    assert!(names.iter().any(|entry| entry.filename == "INSTAL~1"));
    assert!(!names.iter().any(|entry| entry.filename == "INSTALLDATA"));
    let alias = disk.open_file(short, 0, PSP).unwrap();
    assert_eq!(disk.read_file(alias, 8).unwrap(), [33; 7]);
    // The same spelling follows the old DOS cutoff for an ordinary DOS
    // open, but names INSTALLDATA when opened through the Windows path.
    let dos = disk.open_file(long, 0, PSP).unwrap();
    assert_eq!(disk.read_file(dos, 8).unwrap(), [37; 5]);

    let entries = disk.long_names("D:\\").unwrap();
    assert!(entries.contains(&("INSTALLDATA".to_string(), "INSTAL~1".to_string())));
    let handle = disk.long_name_call(|disk| disk.open_file(long, 0, PSP)).unwrap();
    assert_eq!(disk.read_file(handle, 8).unwrap(), [33; 7]);
}

/// On a UDF bridge disc without Joliet, Windows 98 lists the UDF name
/// "B&W.DOC" as its own short name (fixtures/probe-cd-udf-names), so an
/// ordinary DOS open finds it, as a Win16 program's open does, where the
/// primary tree has LONGNAME.DOC.
#[test]
fn a_udf_cd_opens_its_udf_names_in_dos_calls() {
    let mut disk = DiskController::new(scratch("udf_names"));
    let disc = crate::cdrom::iso9660::udf_bridge_disc(1);
    disk.mount_memory_image(3, "UDF.ISO", disc.into(), cdrom())
        .unwrap();
    assert_eq!(disk.cd_long_names(3), Some(LongNames::Udf));
    let primary = disk.open_file(r"D:\LONGNAME.DOC", 0, PSP).unwrap();
    let expected = disk.read_file(primary, 8).unwrap();
    let udf = disk.open_file(r"D:\B&W.DOC", 0, PSP).unwrap();
    assert_eq!(disk.read_file(udf, 8).unwrap(), expected);
}

/// The built-in Windows gives a CD image's label as Windows 98's CDFS
/// does, from the Joliet descriptor on a Joliet disc, where DOS has the
/// primary descriptor's cut to 11 characters. A label the mount names
/// is DOS's and Windows' both.
#[test]
fn a_cd_gives_windows_its_own_label() {
    let mut disk = DiskController::new(scratch("cd_win32_label"));
    let disc = crate::cdrom::iso9660::joliet_disc();
    disk.mount_memory_image(3, "JOLIET.ISO", disc.clone().into(), cdrom())
        .unwrap();
    assert_eq!(disk.volume_label(3).as_deref(), Some("NETSTORM"));
    assert_eq!(disk.win32_volume_label(3).as_deref(), Some("NetStorm Data"));

    let named = MountOptions {
        label: Some("Games".to_string()),
        ..cdrom()
    };
    disk.mount_memory_image(3, "JOLIET.ISO", disc.into(), named)
        .unwrap();
    assert_eq!(disk.volume_label(3).as_deref(), Some("GAMES"));
    assert_eq!(disk.win32_volume_label(3).as_deref(), Some("GAMES"));
}

#[test]
fn z_drive_is_only_used_when_named() {
    let base = scratch("zdrive");
    fs::write(base.join("HOST.TXT"), b"x").unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.set_current_drive(DRIVE_Z);
    assert!(disk.is_virtual_file("COMMAND.COM"));
    assert!(!disk.is_virtual_file("C:\\COMMAND.COM"));
    let host = disk.list_directory("C:\\*.*", 0x10).unwrap();
    assert!(host.iter().any(|e| e.filename == "HOST.TXT"));
    let z = disk.list_directory("*.*", 0x10).unwrap();
    assert_eq!(z.len(), 1);
    assert_eq!(z[0].filename, "COMMAND.COM");
}

/// Sets a folder's modification time to one in 2020, as a game folder
/// installed earlier has it, so that `HostDirCache` keeps its entries.
/// Always the same time, as a coarse clock gives a folder changed twice
/// in a tick.
fn age(dir: &Path) {
    let mut options = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_WRITE_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS (to open a
        // folder).
        options.access_mode(0x100).custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    options.read(true);
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    options.open(dir).unwrap().set_modified(at).unwrap();
}

#[test]
fn host_folder_entries_are_kept_until_the_folder_changes() {
    let root = scratch("host_dir_cache");
    fs::create_dir(root.join("DATA")).unwrap();
    fs::write(root.join("DATA").join("RGN001.GFF"), b"x").unwrap();
    age(&root.join("DATA"));
    age(&root);
    let disk = DiskController::new(root.clone());
    let data = disk.resolve_path(r"C:\DATA").unwrap();
    assert!(disk.is_file(r"C:\DATA\RGN001.GFF"));
    assert!(disk.host_dirs.dirs.borrow().contains_key(&data), "an old folder is kept");

    // Another program adds a file, and the folder's time moves: the time
    // is checked again after `TRUST`, and the folder read again with it.
    fs::write(data.join("Long Name.txt"), b"x").unwrap();
    disk.host_dirs.expire();
    assert!(disk.is_file(r"C:\DATA\LONGNA~1.TXT"));

    // The folder changed within the last two seconds: kept for `TRUST`
    // alone, as a change in the same tick of the clock wouldn't move its
    // time. Then it is read again, though its time stays.
    let reads = disk.host_dirs.reads.get();
    assert!(disk.is_file(r"C:\DATA\RGN001.GFF"));
    assert_eq!(
        disk.host_dirs.reads.get(),
        reads,
        "a recent folder is kept for a while"
    );
    disk.host_dirs.expire();
    assert!(disk.is_file(r"C:\DATA\RGN001.GFF"));
    assert_eq!(
        disk.host_dirs.reads.get(),
        reads + 1,
        "and read again after it"
    );
}

#[test]
fn a_full_host_folder_cache_drops_the_folder_looked_at_longest_ago() {
    // More folders than are kept, each looked up through DATA: DATA and
    // the root are looked at on every lookup and stay, and the folder
    // looked at first goes.
    let root = scratch("host_dir_cache_full");
    fs::create_dir(root.join("DATA")).unwrap();
    for i in 0..80 {
        let dir = root.join("DATA").join(format!("D{i:02}"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("F.DAT"), b"x").unwrap();
        age(&dir);
    }
    age(&root.join("DATA"));
    age(&root);
    let disk = DiskController::new(root.clone());
    for i in 0..80 {
        assert!(disk.is_file(&format!(r"C:\DATA\D{i:02}\F.DAT")));
    }
    let data = disk.resolve_path(r"C:\DATA").unwrap();
    let dirs = disk.host_dirs.dirs.borrow();
    assert!(dirs.contains_key(&data), "the folder every path goes through stays");
    assert!(dirs.contains_key(&data.join("D79")), "the last folder looked at stays");
    assert!(!dirs.contains_key(&data.join("D00")), "the first folder looked at goes");
}

#[test]
fn host_folders_are_read_again_after_the_guest_changes_one() {
    let root = scratch("host_dir_cache_guest");
    fs::write(root.join("OLD.DAT"), b"x").unwrap();
    age(&root);
    let mut disk = DiskController::new(root.clone());
    assert!(disk.is_file(r"C:\OLD.DAT"));
    let host_root = disk.resolve_path(r"C:\").unwrap();
    assert!(disk.host_dirs.dirs.borrow().contains_key(&host_root));

    // Each change through DOS is seen at once, even where the folder's
    // time comes out the same: set back after each.
    disk.rename_file(r"C:\OLD.DAT", r"C:\NEW.DAT").unwrap();
    age(&root);
    assert!(!disk.is_file(r"C:\OLD.DAT"));
    assert!(disk.is_file(r"C:\NEW.DAT"));

    let handle = disk.create_file(r"C:\MADE.DAT", PSP).unwrap();
    disk.close_file(handle);
    age(&root);
    assert!(disk.is_file(r"C:\MADE.DAT"));

    disk.delete_file(r"C:\MADE.DAT").unwrap();
    age(&root);
    assert!(!disk.is_file(r"C:\MADE.DAT"));

    disk.create_directory(r"C:\SAVES").unwrap();
    age(&root);
    assert!(disk.is_directory(r"C:\SAVES"));
    disk.remove_directory(r"C:\SAVES").unwrap();
    age(&root);
    assert!(!disk.is_directory(r"C:\SAVES"));
}

/// The names FindFirst and FindNext give for `spec`, until the end.
fn find_all(disk: &DiskController, spec: &str) -> Vec<String> {
    (0..).map_while(|i| disk.find_directory_entry(spec, i, 0x16).ok()).map(|e| e.filename).collect()
}

#[test]
fn find_next_goes_on_from_the_listing_find_first_made() {
    let root = scratch("find_next_kept");
    for name in ["A.DAT", "B.DAT", "C.DAT", "Long Name.txt"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    fs::create_dir(root.join("SUB")).unwrap();
    age(&root);
    let disk = DiskController::new(root.clone());
    let listed: Vec<String> = disk.list_directory(r"C:\*.*", 0x16).unwrap().into_iter().map(|e| e.filename).collect();
    assert_eq!(listed, ["A.DAT", "B.DAT", "C.DAT", "LONGNA~1.TXT", "SUB"]);
    assert_eq!(find_all(&disk, r"C:\*.*"), listed);
    assert_eq!(disk.host_dirs.searches.borrow().len(), 1, "kept for FindNext");
    // FindNext spells the pattern as the DTA keeps it.
    assert_eq!(disk.find_directory_entry(r"C:\*.dat", 0, 0x16).unwrap().filename, "A.DAT");
    assert_eq!(disk.find_directory_entry(r"C:\????????.DAT", 1, 0x16).unwrap().filename, "B.DAT");
    assert_eq!(disk.host_dirs.searches.borrow().len(), 2, "one search per pattern");

    // Another program adds a file mid-search: the folder's time moves,
    // and the next FindNext lists it again. The new file takes a slot
    // after the last, as on a FAT disk, so the search finds it last.
    assert_eq!(disk.find_directory_entry(r"C:\*.*", 0, 0x16).unwrap().filename, "A.DAT");
    fs::write(root.join("AA.DAT"), b"x").unwrap();
    let rest: Vec<String> = (1..)
        .map_while(|i| disk.find_directory_entry(r"C:\*.*", i, 0x16).ok())
        .map(|e| e.filename)
        .collect();
    assert_eq!(rest, ["B.DAT", "C.DAT", "LONGNA~1.TXT", "SUB", "AA.DAT"]);
}

/// A search whose attributes take the label besides other entries finds
/// it in the root of a folder drive as on a disk, and FindNext goes on
/// from the listing FindFirst made, as for any other search.
#[test]
fn a_search_that_takes_the_label_finds_it_in_the_root_only() {
    let base = scratch("label_and_files");
    let root = base.join("c");
    fs::create_dir_all(root.join("SUB")).unwrap();
    fs::write(root.join("A.DAT"), b"x").unwrap();
    fs::write(root.join("SUB").join("B.DAT"), b"x").unwrap();
    age(&root);
    age(&root.join("SUB"));
    let mut disk = DiskController::new(root.clone());
    let find = |disk: &DiskController, spec: &str, attr: u16| -> Vec<String> {
        (0..)
            .map_while(|i| disk.find_directory_entry(spec, i, attr).ok())
            .map(|e| e.filename)
            .collect()
    };

    assert_eq!(find(&disk, r"C:\*.*", 0x0E), ["RUSTDOS", "A.DAT"]);
    assert_eq!(
        disk.host_dirs.searches.borrow().len(),
        1,
        "kept for FindNext"
    );
    assert_eq!(find(&disk, r"C:\RUSTDOS", 0x0E), ["RUSTDOS"]);
    assert_eq!(find(&disk, r"C:\SUB\*.*", 0x0E), ["B.DAT"]);
    assert_eq!(find(&disk, r"C:\SUB\*.*", 0x08), ["RUSTDOS"]);

    // A label with a character above 7Fh across its 8th byte.
    fs::create_dir_all(base.join("d")).unwrap();
    let opts = MountOptions {
        label: Some("ABCDEFG\u{e9}XY".to_string()),
        ..Default::default()
    };
    disk.mount(3, &base.join("d"), opts, false).unwrap();
    assert!(find(&disk, r"D:\*.*", 0).is_empty());
    assert_eq!(find(&disk, r"D:\*.*", 0x08), ["ABCDEFG\u{e9}.XY"]);
}

#[test]
fn find_next_sees_the_guest_s_changes_mid_search() {
    let root = scratch("find_next_guest");
    for name in ["A.DAT", "B.DAT", "C.DAT"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    age(&root);
    let mut disk = DiskController::new(root.clone());
    // A program deleting what it finds gets the next file, as DOS gives
    // it: the deleted file's slot stays where it was on a disk.
    assert_eq!(disk.find_directory_entry(r"C:\*.DAT", 0, 0).unwrap().filename, "A.DAT");
    disk.delete_file(r"C:\A.DAT").unwrap();
    age(&root);
    assert_eq!(disk.find_directory_entry(r"C:\*.DAT", 1, 0).unwrap().filename, "B.DAT");

    // A write changes the size a search reports.
    let handle = disk.open_file(r"C:\C.DAT", 2, PSP).unwrap();
    assert_eq!(disk.find_directory_entry(r"C:\C.DAT", 0, 0).unwrap().size, 1);
    disk.write_file(handle, b"longer").unwrap();
    disk.close_file(handle);
    age(&root);
    // B.DAT was in slot 1, so FindNext goes on from slot 2.
    let found = disk.find_directory_entry(r"C:\*.DAT", 2, 0).unwrap();
    assert_eq!((found.filename.as_str(), found.size), ("C.DAT", 6));

    // Copying what it finds into another folder, as an installer does,
    // keeps the search of the source.
    fs::create_dir(root.join("DEST")).unwrap();
    age(&root);
    assert_eq!(disk.find_directory_entry(r"C:\*.DAT", 0, 0).unwrap().filename, "B.DAT");
    let handle = disk.create_file(r"C:\DEST\B.DAT", PSP).unwrap();
    disk.write_file(handle, b"x").unwrap();
    disk.close_file(handle);
    let source = disk.resolve_path(r"C:\").unwrap();
    assert!(disk.host_dirs.searches.borrow().iter().any(|s| s.key.dir == source), "kept");
    assert_eq!(disk.find_directory_entry(r"C:\*.DAT", 1, 0).unwrap().filename, "C.DAT");
}

/// Ultima VII's U7.EXE empties GAMEDAT for a new game with FindFirst and
/// FindNext, deleting each file it finds, and then removes the folder.
/// On a disk every file is found, as deleting one leaves its slot where
/// it was; in a host folder, changed within `RECENT` all the while, the
/// search goes on after the last entry found that is still there.
#[test]
fn a_program_deleting_each_file_it_finds_finds_them_all() {
    let root = scratch("find_next_delete_all");
    fs::create_dir(root.join("GAMEDAT")).unwrap();
    let names: Vec<String> = (0..20).map(|i| format!("U7IREG{i:02X}")).collect();
    for name in &names {
        fs::write(root.join("GAMEDAT").join(name), b"x").unwrap();
    }
    let mut disk = DiskController::new(root.clone());
    let spec = r"C:\GAMEDAT\*.*";
    let mut found = Vec::new();
    let mut next = 0;
    while let Ok((entry, after)) = disk.find_entry_from(spec, next, 0) {
        disk.delete_file(&format!(r"C:\GAMEDAT\{}", entry.filename))
            .unwrap();
        found.push(entry.filename);
        next = after;
    }
    assert_eq!(found, names);
    disk.remove_directory(r"C:\GAMEDAT").unwrap();

    // A file the guest deletes before the search reaches it isn't found,
    // and a file added takes the first slot a deleted file left, as on a
    // FAT disk, or one after the last.
    fs::create_dir(root.join("D")).unwrap();
    for name in ["A", "B", "C", "D"] {
        fs::write(root.join("D").join(name), b"x").unwrap();
    }
    let spec = r"C:\D\*.*";
    let (a, next) = disk.find_entry_from(spec, 0, 0).unwrap();
    assert_eq!(a.filename, "A");
    disk.delete_file(r"C:\D\B").unwrap();
    fs::write(root.join("D").join("E"), b"x").unwrap();
    fs::write(root.join("D").join("F"), b"x").unwrap();
    let rest: Vec<String> =
        std::iter::successors(disk.find_entry_from(spec, next, 0).ok(), |(_, next)| {
            disk.find_entry_from(spec, *next, 0).ok()
        })
        .map(|(entry, _)| entry.filename)
        .collect();
    assert_eq!(rest, ["E", "C", "D", "F"]);
}

/// DOS renames a file in its directory slot, so a search that found it
/// doesn't find it again under its new name, and one that hasn't reached
/// it yet finds it there.
#[test]
fn a_program_renaming_each_file_it_finds_finds_each_once() {
    let root = scratch("find_next_rename");
    for name in ["A", "B", "C", "D"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    let mut disk = DiskController::new(root.clone());
    let spec = r"C:\*.*";
    let mut found = Vec::new();
    let mut next = 0;
    while let Ok((entry, after)) = disk.find_entry_from(spec, next, 0) {
        if entry.filename == "A" {
            // Not reached yet: found under its new name.
            disk.rename_file(r"C:\D", r"C:\0D").unwrap();
        }
        let to = format!(r"C:\Z{}", entry.filename);
        disk.rename_file(&format!(r"C:\{}", entry.filename), &to)
            .unwrap();
        found.push(entry.filename);
        next = after;
        assert!(found.len() < 10, "found again: {found:?}");
    }
    assert_eq!(found, ["A", "B", "C", "0D"]);
}

/// The rest of a search from slot `next`: each entry's name and size.
fn find_rest(disk: &DiskController, spec: &str, next: usize) -> Vec<(String, u32)> {
    std::iter::successors(disk.find_entry_from(spec, next, 0).ok(), |(_, next)| {
        disk.find_entry_from(spec, *next, 0).ok()
    })
    .map(|(entry, _)| (entry.filename, entry.size))
    .collect()
}

/// The paths of the host statted while `f` ran.
fn host_stats<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = hostfs::host_calls().0;
    let out = f();
    (out, hostfs::host_calls().0 - before)
}

fn sized(entries: &[(&str, u32)]) -> Vec<(String, u32)> {
    entries.iter().map(|&(name, size)| (name.to_string(), size)).collect()
}

/// A program emptying a folder with FindFirst and FindNext (Ultima VII for
/// a new game, 175 files) made each FindNext stat every file left, which
/// held the host for half a second. A FindNext after a delete stats what
/// it needs whatever the folder holds, on a folder and on an overlay of
/// one, and so does one after a file the program leaves.
#[test]
fn a_find_next_after_a_delete_does_not_stat_every_file_left() {
    let (_base, mut disk) = overlay_drive("find_next_stats");
    for drive in ["C:", "D:"] {
        disk.create_directory(&format!(r"{drive}\GAMEDAT")).unwrap();
        for i in 0..60 {
            let name = format!(r"{drive}\GAMEDAT\U7IREG{i:02X}");
            let handle = disk.create_file(&name, PSP).unwrap();
            disk.close_file(handle);
        }
        let spec = format!(r"{drive}\GAMEDAT\*.*");
        let (first, mut next) = disk.find_entry_from(&spec, 0, 0).unwrap();
        disk.delete_file(&format!(r"{drive}\GAMEDAT\{}", first.filename)).unwrap();
        for i in 1..60 {
            let (found, stats) = host_stats(|| disk.find_entry_from(&spec, next, 0));
            let (entry, after) = found.unwrap();
            assert_eq!(entry.filename, format!("U7IREG{i:02X}"));
            assert!(stats < 20, "{drive}: find {i} statted {stats} paths");
            next = after;
            if i % 3 != 0 {
                disk.delete_file(&format!(r"{drive}\GAMEDAT\{}", entry.filename)).unwrap();
            }
        }
        assert!(disk.find_entry_from(&spec, next, 0).is_err());
        assert_eq!(find_rest(&disk, &spec, 0).len(), 19, "{drive}: the files left");
    }
}

/// The look-ups CreateFileA makes for the file it opens, in one call
/// (`Look`), and the open.
fn open_as_win32(disk: &mut DiskController, name: &str) -> Result<u16, u8> {
    disk.start_look();
    let opened = if disk.is_directory(name) {
        Err(0x05)
    } else {
        let _ = (disk.is_file(name), disk.file_key(name));
        disk.open_file(name, 0, PSP)
    };
    disk.end_look();
    opened
}

/// The Art of Magic opens 3,500 files in its loading, and each open asked
/// the host three times about the file before it opened it, twice that on
/// an overlay, where a stat looks above and then below. An open asks once,
/// and so does an attribute call.
#[test]
fn an_open_asks_the_host_about_its_file_once() {
    let (base, mut disk) = overlay_drive("open_stats");
    fs::create_dir_all(base.join("c/DATA/ART")).unwrap();
    fs::write(base.join("c/DATA/ART/ART.PAK"), b"x").unwrap();
    // (the drive's file, host calls of an open, of an attribute call): the
    // overlay's open looks above and below by itself.
    for (name, open, attr) in [
        (r"C:\DATA\ART\ART.PAK", 1, 1),
        (r"D:\DATA\ART\ART.PAK", 4, 2),
    ] {
        assert!(disk.is_file(name), "{name}: its folders are kept now");
        let (sft, stats) = host_stats(|| open_as_win32(&mut disk, name));
        disk.close_file(sft.unwrap());
        assert_eq!(stats, open, "{name}: an open");
        let (sft, stats) = host_stats(|| disk.open_file(name, 0, PSP));
        disk.close_file(sft.unwrap());
        assert_eq!(stats, open, "{name}: DOS's open");
        let (found, stats) = host_stats(|| disk.get_file_attribute(name));
        assert_eq!(found, Ok(0x20));
        assert_eq!(stats, attr, "{name}: an attribute call");
    }
}

/// What a call found of a file is gone when the call ends, so the next one
/// sees what another program did to it at once: a file deleted, made a
/// folder, or made read-only.
#[test]
fn a_look_ends_with_its_call() {
    let (base, mut disk) = overlay_drive("look_ends");
    fs::write(base.join("c/A.DAT"), b"x").unwrap();
    for (name, host) in [
        (r"C:\A.DAT", "c/A.DAT"),
        (r"D:\DATA\ART\ART.PAK", "game/DATA/ART/ART.PAK"),
    ] {
        let host = base.join(host);
        let sft = open_as_win32(&mut disk, name).unwrap();
        disk.close_file(sft);

        let mut access = fs::metadata(&host).unwrap().permissions();
        access.set_readonly(true);
        fs::set_permissions(&host, access.clone()).unwrap();
        assert_eq!(disk.get_file_attribute(name), Ok(0x21), "{name}: read-only");
        #[allow(clippy::permissions_set_readonly_false)]
        access.set_readonly(false);
        fs::set_permissions(&host, access).unwrap();
        assert_eq!(disk.get_file_attribute(name), Ok(0x20), "{name}: writable again");

        fs::remove_file(&host).unwrap();
        assert_eq!(open_as_win32(&mut disk, name), Err(0x02), "{name}: deleted");
        fs::create_dir(&host).unwrap();
        assert_eq!(open_as_win32(&mut disk, name), Err(0x05), "{name}: a folder now");
        assert_eq!(disk.get_file_attribute(name), Ok(0x10));
    }
}

/// A call that changes what it looked up sees the change: a file it made,
/// one it deleted. And one call that takes a name as DOS cuts it, and then
/// as a long name, finds each its own.
#[test]
fn a_look_sees_the_calls_own_changes() {
    let (base, mut disk) = overlay_drive("look_changes");
    for name in [r"C:\NEW.DAT", r"D:\DATA\NEW.DAT"] {
        disk.start_look();
        assert!(!disk.is_file(name));
        let sft = disk.create_file(name, PSP).unwrap();
        assert!(disk.is_file(name), "{name}: made");
        disk.close_file(sft);
        disk.delete_file(name).unwrap();
        assert!(!disk.is_file(name), "{name}: deleted");
        disk.end_look();
    }

    fs::write(base.join("c/MM_SLIDE.GXA"), b"x").unwrap();
    disk.host_dirs.expire();
    disk.start_look();
    assert!(disk.is_file(r"C:\MM_SLIDER.GXA"), "DOS cuts the name");
    assert!(!disk.long_name_call(|disk| disk.is_file(r"C:\MM_SLIDER.GXA")));
    assert!(disk.is_file(r"C:\MM_SLIDER.GXA"));
    disk.end_look();
}

/// What the guest does to a folder it searches shows in the FindNexts that
/// follow, with the new sizes: files created, written, deleted and made
/// again, renamed, or not renamed as the name is taken.
#[test]
fn find_next_has_the_sizes_of_the_files_the_guest_changed() {
    let (base, mut disk) = overlay_drive("find_next_changes");
    fs::create_dir(base.join("c/W")).unwrap();
    disk.create_directory(r"D:\W").unwrap();
    let write = |disk: &mut DiskController, name: &str, len: usize| {
        let handle = disk.create_file(name, PSP).unwrap();
        disk.write_file(handle, &vec![b'x'; len]).unwrap();
        disk.close_file(handle);
    };
    for dir in [r"C:\W", r"D:\W"] {
        for name in ["A", "B", "C", "D", "E", "F"] {
            write(&mut disk, &format!(r"{dir}\{name}"), 1);
        }
        let spec = format!(r"{dir}\*.*");
        let at = |name: &str| format!(r"{dir}\{name}");
        let (a, next) = disk.find_entry_from(&spec, 0, 0).unwrap();
        assert_eq!((a.filename.as_str(), a.size), ("A", 1));

        // Created: in the first slot free, which is after the last here.
        write(&mut disk, &at("NEW"), 2);
        // Deleted and made again before the next FindNext.
        disk.delete_file(&at("B")).unwrap();
        write(&mut disk, &at("B"), 3);
        // Renamed.
        disk.rename_file(&at("C"), &at("C2")).unwrap();
        // Onto a name that is there: access denied, and both stay.
        assert_eq!(disk.rename_file(&at("D"), &at("E")), Err(0x05));
        let all = [("B", 3), ("C2", 1), ("D", 1), ("E", 1), ("F", 1), ("NEW", 2)];
        assert_eq!(find_rest(&disk, &spec, next), sized(&all), "{dir}");

        // Written through a handle that stays open.
        let handle = disk.open_file(&at("E"), 2, PSP).unwrap();
        disk.write_file(handle, b"longer").unwrap();
        disk.delete_file(&at("A")).unwrap();
        let rest = [("B", 3), ("C2", 1), ("D", 1), ("E", 6), ("F", 1), ("NEW", 2)];
        assert_eq!(find_rest(&disk, &spec, next), sized(&rest), "{dir}");
        disk.write_file(handle, b" still").unwrap();
        disk.delete_file(&at("B")).unwrap();
        let rest = [("C2", 1), ("D", 1), ("E", 12), ("F", 1), ("NEW", 2)];
        assert_eq!(find_rest(&disk, &spec, next), sized(&rest), "{dir}");
        disk.close_file(handle);

        // A file whose time the guest set, through a handle still open.
        let handle = disk.open_file(&at("F"), 2, PSP).unwrap();
        disk.set_file_time(handle, 0x6000, 0x2A21).unwrap();
        disk.delete_file(&at("D")).unwrap();
        let (f, _) = disk.find_entry_from(&spec, 5, 0).unwrap();
        assert_eq!((f.filename.as_str(), f.dos_time, f.dos_date), ("F", 0x6000, 0x2A21));

        // Written after it was renamed, through a handle from before.
        disk.rename_file(&at("F"), &at("F2")).unwrap();
        let rest = [("C2", 1), ("E", 12), ("F2", 1), ("NEW", 2)];
        assert_eq!(find_rest(&disk, &spec, next), sized(&rest), "{dir}");
        disk.write_file(handle, b"longer").unwrap();
        let rest = [("C2", 1), ("E", 12), ("F2", 6), ("NEW", 2)];
        assert_eq!(find_rest(&disk, &spec, next), sized(&rest), "{dir}");
        disk.close_file(handle);
    }
}

/// A file or folder that another program changes while the guest changes
/// others shows as it is once `TRUST` is over, at the next FindNext, in a
/// folder changed lately and in one whose time stays.
#[test]
fn find_next_has_another_program_s_changes_after_a_while() {
    let root = scratch("find_next_other_program");
    for name in ["A", "B", "C", "D"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    let mut disk = DiskController::new(root.clone());
    let spec = r"C:\*.*";
    for aged in [false, true] {
        fs::write(root.join("D"), b"x").unwrap();
        fs::write(root.join("A"), b"x").unwrap();
        if aged {
            age(&root);
        }
        let (a, next) = disk.find_entry_from(spec, 0, 0).unwrap();
        assert_eq!(a.filename, "A");
        // The guest's write doesn't move the folder's time.
        fs::write(root.join("D"), b"four").unwrap();
        let handle = disk.open_file(r"C:\B", 1, PSP).unwrap();
        disk.write_file(handle, b"two").unwrap();
        disk.close_file(handle);
        let (b, _) = disk.find_entry_from(spec, next, 0).unwrap();
        assert_eq!((b.filename.as_str(), b.size), ("B", 3));
        disk.host_dirs.expire();
        let rest = [("B", 3), ("C", 1), ("D", 4)];
        assert_eq!(find_rest(&disk, spec, next), sized(&rest), "aged: {aged}");
    }
}

/// A search that goes on tells the entries it had by their host names: a
/// file that another program makes and that gets the alias of one gone
/// has its own size, and a folder named as the volume label, which the
/// search doesn't take, isn't listed as a second label.
#[test]
fn find_next_takes_no_entry_for_another_of_its_name() {
    let root = scratch("find_next_names");
    fs::create_dir(root.join("RUSTDOS")).unwrap();
    for name in ["A", "B", "Long name one.txt"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    let mut disk = DiskController::new(root.clone());
    let spec = r"C:\*.*";
    let (_, next) = disk.find_entry_from(spec, 0, 0).unwrap();
    fs::remove_file(root.join("Long name one.txt")).unwrap();
    disk.delete_file(r"C:\B").unwrap();
    // The folder is read with the first file gone, so its alias is free.
    assert!(!disk.exists(r"C:\LONGNA~1.TXT"));
    fs::write(root.join("Long name two.txt"), b"longer").unwrap();
    assert_eq!(find_rest(&disk, spec, next), sized(&[("LONGNA~1.TXT", 6)]));

    let find = |disk: &DiskController, next: usize| -> Vec<(String, usize)> {
        std::iter::successors(disk.find_entry_from(spec, next, 0x0E).ok(), |(_, next)| {
            disk.find_entry_from(spec, *next, 0x0E).ok()
        })
        .map(|(entry, next)| (entry.filename, next))
        .collect()
    };
    let (label, next) = disk.find_entry_from(spec, 0, 0x0E).unwrap();
    assert_eq!((label.filename.as_str(), label.attr), ("RUSTDOS", 0x08));
    disk.delete_file(r"C:\A").unwrap();
    assert_eq!(find(&disk, next), [("LONGNA~1.TXT".to_string(), 3)]);
}

/// The host isn't asked about each entry again either for a folder made
/// just before it is searched, or for the subfolders a search for files
/// doesn't take.
#[test]
fn a_find_next_in_a_new_folder_does_not_stat_every_entry() {
    let root = scratch("find_next_new_folder");
    let mut disk = DiskController::new(root);
    for i in 0..30 {
        disk.create_directory(&format!(r"C:\SUB{i:02}")).unwrap();
        let handle = disk.create_file(&format!(r"C:\FILE{i:02}"), PSP).unwrap();
        disk.close_file(handle);
    }
    let (_, mut next) = disk.find_entry_from(r"C:\*.*", 0, 0).unwrap();
    for i in 1..30 {
        let (found, stats) = host_stats(|| disk.find_entry_from(r"C:\*.*", next, 0));
        let (entry, after) = found.unwrap();
        assert_eq!(entry.filename, format!("FILE{i:02}"));
        assert!(stats < 20, "find {i} statted {stats} paths");
        next = after;
    }
}

/// Two searches of one folder each see the changes made during the other,
/// and a search goes on after a save state is loaded, with a folder that
/// changed since it was saved.
#[test]
fn two_searches_of_a_folder_and_a_loaded_state_see_its_changes() {
    let root = scratch("find_next_two");
    for name in ["A.DAT", "B.DAT", "C.DAT", "D.TXT"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    let mut disk = DiskController::new(root.clone());
    let (all, dat) = (r"C:\*.*", r"C:\*.DAT");
    let (_, next_all) = disk.find_entry_from(all, 0, 0).unwrap();
    let (_, next_dat) = disk.find_entry_from(dat, 0, 0).unwrap();
    disk.delete_file(r"C:\B.DAT").unwrap();
    let (c, next_dat) = disk.find_entry_from(dat, next_dat, 0).unwrap();
    assert_eq!(c.filename, "C.DAT");
    let handle = disk.open_file(r"C:\C.DAT", 1, PSP).unwrap();
    disk.write_file(handle, b"longer").unwrap();
    disk.close_file(handle);
    assert_eq!(find_rest(&disk, all, next_all), sized(&[("C.DAT", 6), ("D.TXT", 1)]));
    assert_eq!(find_rest(&disk, dat, next_dat), sized(&[]));

    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    fs::write(root.join("D.TXT"), b"four").unwrap();
    disk.load_state(&mut crate::savestate::Reader::new(&w.buf)).unwrap();
    // The search is listed afresh: slot 1 is the second file left.
    assert_eq!(find_rest(&disk, all, next_all), sized(&[("C.DAT", 6), ("D.TXT", 4)]));
}

#[test]
fn a_kept_folder_is_checked_again_after_a_while() {
    let root = scratch("host_dir_cache_trust");
    fs::write(root.join("GAME.EXE"), b"x").unwrap();
    age(&root);
    let disk = DiskController::new(root.clone());
    assert!(disk.is_file(r"C:\GAME.EXE"));
    let host_root = disk.resolve_path(r"C:\").unwrap();
    assert!(disk.host_dirs.dirs.borrow().contains_key(&host_root), "a small folder is kept too");

    // Another program adds a file and the folder's time moves. The time
    // isn't checked again within `TRUST`.
    fs::write(root.join("SAVE.DAT"), b"x").unwrap();
    let reads = disk.host_dirs.reads.get();
    assert!(disk.is_file(r"C:\GAME.EXE"));
    assert_eq!(disk.host_dirs.reads.get(), reads);

    // Then it is: the time moved, and the folder is read again.
    disk.host_dirs.expire();
    assert!(disk.is_file(r"C:\GAME.EXE"));
    assert_eq!(disk.host_dirs.reads.get(), reads + 1);
}

/// A drive with a write overlay over a game's folder, as a game profile
/// mounts it: `game` below, `upper` above, both aged.
fn overlay_drive(name: &str) -> (PathBuf, DiskController) {
    let base = scratch(name);
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("game/DATA/ART")).unwrap();
    fs::write(base.join("game/DATA/ART/ART.PAK"), b"x").unwrap();
    fs::write(base.join("game/DATA/ART/OLD.TGA"), b"x").unwrap();
    for dir in ["game/DATA/ART", "game/DATA", "game"] {
        age(&base.join(dir));
    }
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions {
        overlay: Some(base.join("upper")),
        ..MountOptions::default()
    };
    disk.mount(3, &base.join("game"), opts, false).unwrap();
    age(&base.join("upper"));
    (base, disk)
}

/// MechCommander looks for loose files before it reads its packs, several
/// hundred in a mission's load, each three folders down from the game's
/// own: on an overlay drive, each of those looks read every folder on the
/// path again (#1359). They are kept as a host folder's are.
#[test]
fn an_overlay_drives_folders_are_kept_until_they_change() {
    let (_, disk) = overlay_drive("overlay_dir_cache");
    let art = disk.resolve_path(r"D:\DATA\ART").unwrap();
    assert!(disk.is_file(r"D:\DATA\ART\ART.PAK"));
    assert!(!disk.is_file(r"D:\DATA\ART\MR_BKGD.TGA"));
    assert!(
        disk.host_dirs.dirs.borrow().contains_key(&art),
        "an old folder is kept"
    );

    let reads = disk.host_dirs.reads.get();
    for _ in 0..3 {
        assert!(disk.is_file(r"D:\DATA\ART\ART.PAK"));
        assert!(!disk.is_file(r"D:\DATA\ART\MR_BKGD.TGA"));
    }
    assert_eq!(disk.host_dirs.reads.get(), reads, "no folder is read again");
    disk.host_dirs.expire();
    assert!(disk.is_file(r"D:\DATA\ART\ART.PAK"));
    assert_eq!(
        disk.host_dirs.reads.get(),
        reads,
        "nor once its time is checked"
    );
}

/// Another program's change to an overlay drive's folder, below or above,
/// moves that folder's time, and the folder is read again once its time
/// is checked.
#[test]
fn an_overlay_drives_folder_is_read_again_after_another_program_changes_it() {
    let (base, mut disk) = overlay_drive("overlay_dir_cache_other");
    assert!(disk.is_file(r"D:\DATA\ART\OLD.TGA"));
    fs::remove_file(base.join("game/DATA/ART/OLD.TGA")).unwrap();
    disk.host_dirs.expire();
    assert!(!disk.is_file(r"D:\DATA\ART\OLD.TGA"), "deleted below");

    // A file the guest made goes above; another program deletes it there.
    let h = disk.create_file(r"D:\DATA\ART\NEW.TGA", PSP).unwrap();
    disk.close_file(h);
    assert!(disk.is_file(r"D:\DATA\ART\NEW.TGA"));
    disk.host_dirs.expire();
    assert!(disk.is_file(r"D:\DATA\ART\NEW.TGA"));
    fs::remove_file(base.join("upper/DATA/ART/NEW.TGA")).unwrap();
    disk.host_dirs.expire();
    assert!(!disk.is_file(r"D:\DATA\ART\NEW.TGA"), "deleted above");
}

/// A host file's length is kept between the guest's questions
/// (`HostFile::len`), and follows what the guest writes or cuts through
/// any handle.
#[test]
fn a_host_files_length_follows_the_guests_writes_through_any_handle() {
    let root = scratch("host_file_len");
    let mut disk = DiskController::new(root.clone());
    let a = disk.create_file(r"C:\TEMP.FIT", PSP).unwrap();
    assert_eq!(disk.file_size(a), Some(0));
    disk.write_file(a, b"12345").unwrap();
    assert_eq!(disk.file_size(a), Some(5));
    disk.seek_file(a, 2, 0).unwrap();
    disk.write_file(a, b"x").unwrap();
    assert_eq!(disk.file_size(a), Some(5), "a write inside it");
    disk.seek_file(a, 0, 2).unwrap();
    disk.write_file(a, b"678").unwrap();
    assert_eq!(disk.file_size(a), Some(8));

    // Another handle on the same file writes past its end, then cuts it.
    let b = disk.open_file(r"C:\TEMP.FIT", 2, PSP).unwrap();
    disk.seek_file(b, 10, 0).unwrap();
    disk.write_file(b, b"ab").unwrap();
    assert_eq!(disk.file_size(a), Some(12));
    disk.set_file_size(b, 3).unwrap();
    assert_eq!(disk.file_size(a), Some(3));
    disk.seek_file(a, 0, 2).unwrap();
    disk.write_file(a, b"z").unwrap();
    assert_eq!(disk.file_size(b), Some(4));
    assert_eq!(fs::metadata(root.join("TEMP.FIT")).unwrap().len(), 4);
}

#[test]
fn a_name_missing_from_a_kept_folder_is_looked_for_again() {
    let root = scratch("host_dir_cache_unmoved");
    // A folder that reads as empty rules no name out (one the host can't
    // list reads so too), so this one has a file.
    fs::write(root.join("GAME.EXE"), b"x").unwrap();
    age(&root);
    let mut disk = DiskController::new(root.clone());
    assert!(!disk.is_file(r"C:\PATCH.DAT"));
    let host_root = disk.resolve_path(r"C:\").unwrap();
    assert!(disk.host_dirs.dirs.borrow().contains_key(&host_root));

    // Another program adds a file and the folder's time stays where it
    // was, as on FAT under Windows or after an unpacker restores it. A
    // name looked for in vain less than `TRUST` ago is still missing,
    // without the folder being read again: it comes back uppercased, as a
    // name to create, and is neither a file nor a folder nor opened,
    // without asking the host (which would find it by the uppercased name
    // on Windows). Then it is looked for again.
    fs::write(root.join("Patch.dat"), b"x").unwrap();
    age(&root);
    let name = |disk: &DiskController| {
        let path = disk.resolve_path(r"C:\PATCH.DAT").unwrap();
        path.file_name().unwrap().to_owned()
    };
    assert_eq!(name(&disk), "PATCH.DAT");
    assert!(!disk.is_file(r"C:\PATCH.DAT") && !disk.is_directory(r"C:\PATCH.DAT"));
    assert_eq!(disk.open_file(r"C:\PATCH.DAT", 0, PSP), Err(0x02));
    disk.host_dirs.expire();
    assert_eq!(name(&disk), "Patch.dat");
    assert!(disk.is_file(r"C:\PATCH.DAT"));
    let handle = disk.open_file(r"C:\PATCH.DAT", 0, PSP).unwrap();
    disk.close_file(handle);
    // A name not looked for before, which the read less than `TRUST` ago
    // lacked, is missing too, and is looked for again after that.
    fs::write(root.join("Other.dat"), b"x").unwrap();
    age(&root);
    assert!(!disk.is_file(r"C:\OTHER.DAT"));
    disk.host_dirs.expire();
    assert!(disk.is_file(r"C:\OTHER.DAT"));
    // A search for one name looks it up the same way.
    let list = |disk: &DiskController, spec: &str| -> Vec<String> {
        disk.list_directory(spec, 0).unwrap().into_iter().map(|e| e.filename).collect()
    };
    assert!(list(&disk, r"C:\PATCH2.DAT").is_empty());
    fs::write(root.join("PATCH2.DAT"), b"x").unwrap();
    age(&root);
    assert!(list(&disk, r"C:\PATCH2.DAT").is_empty());
    disk.host_dirs.expire();
    assert_eq!(list(&disk, r"C:\PATCH2.DAT"), ["PATCH2.DAT"]);

    // A wildcard search lists the folder as it is.
    fs::write(root.join("PATCH3.DAT"), b"x").unwrap();
    age(&root);
    assert_eq!(list(&disk, r"C:\PATCH*.DAT"), ["PATCH.DAT", "PATCH2.DAT", "PATCH3.DAT"]);
}

/// Polaris SnoCross looks for thousands of texture files a folder lacks in
/// one load, each name once or twice: the folder is read once for them
/// all within `TRUST`, and once more after it.
#[test]
fn many_names_a_folder_lacks_read_it_once() {
    let root = scratch("host_dir_cache_many_missing");
    fs::write(root.join("GAME.EXE"), b"x").unwrap();
    age(&root);
    let disk = DiskController::new(root.clone());
    assert!(disk.is_file(r"C:\GAME.EXE"));
    disk.host_dirs.expire();
    let reads = disk.host_dirs.reads.get();
    for i in 0..100 {
        assert!(!disk.is_file(&format!(r"C:\TEX{i}.IMG")));
        assert!(disk.list_directory(&format!(r"C:\TEX{i}_S.IMG"), 0).unwrap().is_empty());
    }
    assert_eq!(disk.host_dirs.reads.get(), reads + 1);
    disk.host_dirs.expire();
    assert!(!disk.is_file(r"C:\TEX0.IMG"));
    assert_eq!(disk.host_dirs.reads.get(), reads + 2);
}

/// A call that makes a file or folder unless one is there finds one that
/// another program made within `TRUST` of a miss: OPEN_ALWAYS opens it,
/// with its bytes, and MKDIR fails.
#[test]
fn a_create_looks_again_for_a_name_a_recent_read_lacked() {
    let root = scratch("host_dir_cache_look_again");
    fs::write(root.join("GAME.EXE"), b"x").unwrap();
    age(&root);
    let mut disk = DiskController::new(root.clone());
    assert!(!disk.is_file(r"C:\SAVE.DAT"));
    assert!(!disk.is_directory(r"C:\SAVES"));
    fs::write(root.join("SAVE.DAT"), b"old").unwrap();
    fs::create_dir(root.join("SAVES")).unwrap();
    age(&root);
    assert!(!disk.is_file(r"C:\SAVE.DAT"));
    disk.look_again();
    assert!(disk.is_file(r"C:\SAVE.DAT"));
    let handle = disk.open_file(r"C:\SAVE.DAT", 2, PSP).unwrap();
    assert_eq!(disk.read_file(handle, 16).unwrap(), b"old");
    disk.close_file(handle);
    assert_eq!(disk.create_directory(r"C:\SAVES"), Err(0x05));
}

#[test]
fn a_file_another_program_made_after_a_miss_isn_t_made_again() {
    let root = scratch("host_dir_cache_create");
    age(&root);
    let mut disk = DiskController::new(root.clone());
    assert!(!disk.is_file(r"C:\SCORES.DAT"));
    assert!(!disk.is_file(r"C:\CONFIG.DAT"));

    // Another program makes both files within `TRUST` of the misses, and
    // the folder's time stays. The guest's creates find them, rather than
    // making a second file of each in capitals beside them (on a host
    // that tells cases apart).
    fs::write(root.join("Scores.dat"), b"old").unwrap();
    fs::write(root.join("Config.dat"), b"old").unwrap();
    age(&root);
    assert_eq!(disk.create_new_file(r"C:\SCORES.DAT", PSP), Err(0x50));
    let handle = disk.create_file(r"C:\CONFIG.DAT", PSP).unwrap();
    disk.write_file(handle, b"new").unwrap();
    disk.close_file(handle);
    let mut names: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Config.dat", "Scores.dat"]);
    assert_eq!(fs::read(root.join("Config.dat")).unwrap(), b"new");
}

#[test]
fn a_create_over_an_existing_file_keeps_the_folders() {
    let root = scratch("host_dir_cache_recreate");
    fs::write(root.join("CONFIG.DAT"), b"x").unwrap();
    age(&root);
    let mut disk = DiskController::new(root.clone());
    assert!(disk.is_file(r"C:\CONFIG.DAT"));
    let changes = disk.host_dirs.changes.get();
    let handle = disk.create_file(r"C:\CONFIG.DAT", PSP).unwrap();
    disk.close_file(handle);
    assert_eq!(disk.host_dirs.changes.get(), changes, "no name was added");
    let handle = disk.create_file(r"C:\NEW.DAT", PSP).unwrap();
    disk.close_file(handle);
    assert_ne!(disk.host_dirs.changes.get(), changes);
}

/// A folder of `files` one-byte files named 0B.WAV, 1B.WAV, ... in a new
/// scratch folder `name`, which is C:, and C:'s root set back. WAVES's own
/// time is recent, as an installer copying into it keeps it.
fn waves_folder(name: &str, files: usize) -> (PathBuf, PathBuf) {
    let root = scratch(name);
    let waves = root.join("WAVES");
    fs::create_dir(&waves).unwrap();
    for i in 0..files {
        fs::write(waves.join(format!("{i}B.WAV")), b"x").unwrap();
    }
    age(&root);
    (root, waves)
}

/// Counting an overlay drive's free space takes each file's size from
/// its folder's listing, as it does on a plain folder, so no file is
/// statted where the host lists sizes (Windows), and the count is the
/// plain folder's (#3400).
#[test]
fn free_space_of_an_overlay_drive_takes_sizes_from_the_listings() {
    let base = scratch("overlay_free_space");
    fs::create_dir_all(base.join("c")).unwrap();
    for game in ["game", "plain"] {
        fs::create_dir_all(base.join(game).join("saves")).unwrap();
        fs::write(base.join(game).join("GAME.EXE"), [0; 5000]).unwrap();
        fs::write(base.join(game).join("saves/slot1.sav"), [0; 9000]).unwrap();
    }
    let mut disk = DiskController::new(base.join("c"));
    let opts = MountOptions { overlay: Some(base.join("upper")), ..MountOptions::default() };
    disk.mount(3, &base.join("game"), opts, false).unwrap();
    disk.mount(4, &base.join("plain"), MountOptions::default(), false).unwrap();
    // A file above, written through the drive.
    let h = disk.create_file(r"D:\SAVES\SLOT2.SAV", PSP).unwrap();
    disk.write_file(h, &[0; 3000]).unwrap();
    disk.close_file(h);
    let h = disk.create_file(r"E:\SAVES\SLOT2.SAV", PSP).unwrap();
    disk.write_file(h, &[0; 3000]).unwrap();
    disk.close_file(h);
    disk.host_dirs.forget();

    let (folders, stats, ..) = disk.free_space_work();
    let overlay = disk.windows_free_space(4).unwrap();
    let (after_folders, after_stats, ..) = disk.free_space_work();
    assert_eq!(after_folders - folders, 2, "the root and SAVES");
    if cfg!(windows) {
        assert_eq!(after_stats, stats, "no file statted");
    }
    assert_eq!(overlay, disk.windows_free_space(5).unwrap(), "as the plain folder");
}

/// An installer asks for each file before it copies it (Fields of Fire's
/// setup 2,000 times a second): a name a recent folder lacks is looked up
/// without reading the folder again, until `TRUST` has passed or the guest
/// has changed something.
#[test]
fn a_name_polled_in_a_recent_folder_reads_it_once() {
    let (root, waves) = waves_folder("recent_folder_polled", 50);
    let mut disk = DiskController::new(root.clone());
    let wanted = r"C:\WAVES\37C.WAV";
    assert!(!disk.is_file(wanted));
    let reads = disk.host_dirs.reads.get();
    for _ in 0..20 {
        assert!(!disk.is_file(wanted) && !disk.is_directory(wanted));
        assert_eq!(disk.open_file(wanted, 0, PSP), Err(0x02));
    }
    assert_eq!(
        disk.host_dirs.reads.get(),
        reads,
        "the folder isn't read again"
    );

    // The guest's own file shows at once.
    let handle = disk.create_file(wanted, PSP).unwrap();
    disk.close_file(handle);
    assert!(disk.is_file(wanted));

    // Another program's files show within `TRUST`, whether a lookup
    // missed their names or not, as in a folder whose time is old.
    assert!(!disk.is_file(r"C:\WAVES\38C.WAV"));
    fs::write(waves.join("38C.WAV"), b"x").unwrap();
    fs::write(waves.join("39C.WAV"), b"x").unwrap();
    fs::write(waves.join("Other Name.wav"), b"x").unwrap();
    assert!(!disk.is_file(r"C:\WAVES\38C.WAV") && !disk.is_file(r"C:\WAVES\39C.WAV"));
    disk.host_dirs.expire();
    assert!(disk.is_file(r"C:\WAVES\38C.WAV") && disk.is_file(r"C:\WAVES\39C.WAV"));
    assert!(disk.is_file(r"C:\WAVES\OTHERN~1.WAV"));
}

/// The free space of a folder drive drops as a file is written (Sierra's
/// installer depends on it), counting the file written again but not its
/// folder, which an installer asks after each block it writes.
#[test]
fn free_space_counts_again_only_the_file_written() {
    let (root, waves) = waves_folder("free_space_written", 50);
    let mut disk = DiskController::new(root.clone());
    let free = |disk: &DiskController| disk.windows_free_space(3).unwrap().1;
    let before = free(&disk);
    let counts = disk.host_dirs.counts.get();
    let handle = disk.create_file(r"C:\WAVES\NEW.WAV", PSP).unwrap();
    assert_eq!(free(&disk), before, "an empty file takes no cluster");
    for written in 1..=3 {
        disk.write_file(handle, &[0; 4096]).unwrap();
        assert_eq!(free(&disk), before - written, "a 4 KB cluster each");
    }
    disk.close_file(handle);
    disk.rename_file(r"C:\WAVES\NEW.WAV", r"C:\WAVES\RENAMED.WAV")
        .unwrap();
    assert_eq!(free(&disk), before - 3);
    disk.delete_file(r"C:\WAVES\RENAMED.WAV").unwrap();
    assert_eq!(free(&disk), before);
    assert_eq!(
        disk.host_dirs.counts.get(),
        counts,
        "no folder was counted again"
    );

    // A folder the guest makes is counted, with a cluster for itself.
    disk.create_directory(r"C:\WAVES\SUB").unwrap();
    assert_eq!(free(&disk), before - 1);

    // A file another program writes in the recent folder shows within
    // `TRUST`, when the folder is counted again.
    fs::write(waves.join("HOST.WAV"), [0; 8192]).unwrap();
    disk.host_dirs.expire();
    assert_eq!(free(&disk), before - 3);
}

/// A folder counted again while the guest still writes a file in it
/// counts what was written: NTFS's listing may give the size the file
/// had before, so the file is statted (`DiskController::dir_usage`).
#[test]
fn free_space_counts_a_file_still_open_when_its_folder_is_counted_again() {
    let (root, _) = waves_folder("free_space_open_file", 50);
    let mut disk = DiskController::new(root.clone());
    let free = |disk: &DiskController| disk.windows_free_space(3).unwrap().1;
    let before = free(&disk);
    let handle = disk.create_file(r"C:\WAVES\NEW.WAV", PSP).unwrap();
    for _ in 0..3 {
        disk.write_file(handle, &[0; 4096]).unwrap();
    }
    assert_eq!(free(&disk), before - 3);
    let counts = disk.host_dirs.counts.get();
    disk.host_dirs.expire();
    assert_eq!(free(&disk), before - 3, "the open file keeps its size");
    assert!(
        disk.host_dirs.counts.get() > counts,
        "the recent folder was counted again"
    );
    disk.close_file(handle);
    assert_eq!(free(&disk), before - 3);
}

/// FindFirstFileA and GetFileAttributesExA ask for one name, which a
/// listing filtered by it (`list_directory_where`) looks up as a path is:
/// the folder isn't read again for a name a recent read lacked.
#[test]
fn a_search_for_one_name_looks_it_up_as_a_path_does() {
    let (root, waves) = waves_folder("search_one_name", 50);
    fs::write(waves.join("Long Name.wav"), b"long").unwrap();
    let disk = DiskController::new(root.clone());
    let find = |name: &str| -> Vec<String> {
        let keep = |long: &str, short: &str| {
            long.eq_ignore_ascii_case(name) || short.eq_ignore_ascii_case(name)
        };
        let wanted = NameFilter {
            keep: &keep,
            name: Some(name),
        };
        // "." and ".." aren't listed, as `keep` doesn't take them.
        let listed = disk
            .list_directory_where(r"C:\WAVES\*.*", 0x16, &wanted)
            .unwrap();
        listed.into_iter().map(|e| e.filename).collect()
    };
    assert_eq!(find("long name.WAV"), ["LONGNA~1.WAV"]);
    assert_eq!(find("LONGNA~1.WAV"), ["LONGNA~1.WAV"]);
    assert_eq!(find("7B.WAV"), ["7B.WAV"]);
    assert!(find("37C.WAV").is_empty());
    let reads = disk.host_dirs.reads.get();
    for _ in 0..20 {
        assert!(find("37C.WAV").is_empty());
    }
    assert_eq!(
        disk.host_dirs.reads.get(),
        reads,
        "the folder isn't read again"
    );

    // A file another program made shows within `TRUST`, whether a search
    // missed its name or not.
    fs::write(waves.join("Added Later.wav"), b"x").unwrap();
    assert!(find("Added Later.wav").is_empty());
    disk.host_dirs.expire();
    assert_eq!(find("Added Later.wav"), ["ADDEDL~1.WAV"]);
}

#[test]
fn a_state_whose_cd_image_moved_says_the_image_is_gone() {
    let base = scratch("moved_cue_state");
    fs::create_dir_all(base.join("c")).unwrap();
    fs::create_dir_all(base.join("disc")).unwrap();
    fs::write(base.join("disc/DATA.DAT"), b"on the disc").unwrap();
    let folder = CdImage::from_folder(
        crate::cdrom::folder::build(&base.join("disc"), "GAMECD", &Default::default()).unwrap(),
        &base.join("disc"),
    )
    .unwrap();
    let mut iso = Vec::new();
    for lba in 0..folder.leadout() {
        let mut sector = [0u8; crate::cdrom::DATA_SECTOR];
        folder.read_data(lba, &mut sector).unwrap();
        iso.extend_from_slice(&sector);
    }
    fs::create_dir_all(base.join("cd")).unwrap();
    fs::write(base.join("cd/GAME.ISO"), &iso).unwrap();
    fs::write(
        base.join("cd/GAME.CUE"),
        b"FILE \"GAME.ISO\" BINARY\r\n  TRACK 01 MODE1/2048\r\n    INDEX 01 00:00:00\r\n",
    )
    .unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("cd/GAME.CUE"), cdrom(), false)
        .unwrap();
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    // Windows won't move the files while the image is open.
    drop(disk);
    let load = || {
        DiskController::new(base.join("c"))
            .load_state(&mut crate::savestate::Reader::new(&w.buf))
            .map(|_| ())
    };
    assert_eq!(
        load(),
        Ok(()),
        "a fresh machine mounts the disc as the state has it"
    );

    // The sheet moved with its track: the load names the sheet.
    fs::rename(base.join("cd"), base.join("moved")).unwrap();
    let e = load().unwrap_err();
    assert!(
        matches!(e, crate::savestate::StateError::Media(_)),
        "{:?}",
        e
    );
    let message = e.to_string();
    assert!(
        message.starts_with(
            "the saved state's drives can't be mounted here: drive D: can't be mounted: "
        ),
        "{}",
        message
    );
    assert!(
        message.ends_with("GAME.CUE isn't there (moved or deleted since the state was saved?)"),
        "{}",
        message
    );

    // The sheet is there, its track isn't.
    fs::create_dir_all(base.join("cd")).unwrap();
    fs::copy(base.join("moved/GAME.CUE"), base.join("cd/GAME.CUE")).unwrap();
    let e = load().unwrap_err();
    assert!(
        matches!(e, crate::savestate::StateError::Media(_)),
        "{:?}",
        e
    );
    let message = e.to_string();
    assert!(
        message.ends_with("GAME.ISO not found (moved or deleted since the state was saved?)"),
        "{}",
        message
    );
}

#[test]
fn system_files_show_in_a_directory_the_drive_lacks() {
    let base = scratch("system-files");
    let mut disk = DiskController::new(base.clone());
    let files = vec![("DDRAW.DLL".to_string(), Bytes::from(&b"MZddraw"[..]))];
    disk.set_system_files("C:\\WINDOWS\\SYSTEM", files);
    let names = |disk: &DiskController, spec: &str, attr: u16| -> Vec<String> {
        disk.list_directory(spec, attr)
            .unwrap()
            .into_iter()
            .map(|e| e.filename)
            .collect()
    };
    // The directories on the way, and the file, as DOS sees them.
    assert!(names(&disk, "C:\\*.*", 0x10).contains(&"WINDOWS".to_string()));
    assert_eq!(
        names(&disk, "C:\\WINDOWS\\*.*", 0x10),
        ["..", ".", "SYSTEM"]
    );
    assert_eq!(names(&disk, "C:\\WINDOWS\\SYSTEM\\*.DLL", 0), ["DDRAW.DLL"]);
    assert_eq!(
        disk.get_file_attribute("C:\\WINDOWS\\SYSTEM\\DDRAW.DLL"),
        Ok(0x20)
    );
    assert_eq!(disk.get_file_attribute("C:\\WINDOWS"), Ok(0x10));
    assert!(disk.set_current_directory("C:\\WINDOWS\\SYSTEM"));
    let h = disk.open_file("DDRAW.DLL", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"MZddraw");
    disk.close_file(h);
    // Deleting it or setting its attributes changes nothing.
    assert_eq!(disk.delete_file("DDRAW.DLL"), Ok(()));
    assert_eq!(disk.set_file_attribute("DDRAW.DLL", 0x01), Ok(()));
    assert!(disk.is_file("DDRAW.DLL"));
    assert_eq!(disk.create_directory("C:\\WINDOWS\\SYSTEM"), Err(0x05));
    assert!(!base.join("WINDOWS").exists());
    // A file that isn't there is not found, its directory being there:
    // Iron Helix's installer opens one before it makes it.
    assert_eq!(disk.open_file("C:\\WINDOWS\\SYSTEM\\MINE.DLL", 1, PSP), Err(0x02));
    assert_eq!(disk.open_file("C:\\WINDOWS\\WIN.INI", 0, PSP), Err(0x02));
    // The directory isn't a file to open or make.
    assert_eq!(disk.open_file("C:\\WINDOWS\\SYSTEM", 0, PSP), Err(0x05));
    assert_eq!(disk.create_file("C:\\WINDOWS\\SYSTEM", PSP), Err(0x05));
    assert_eq!(disk.write_whole_file("C:\\WINDOWS\\SYSTEM", b"x", None), Err(0x05));
    assert!(!base.join("WINDOWS").exists());
    // A file made there makes the directories on the drive.
    let h = disk
        .create_file("C:\\WINDOWS\\SYSTEM\\MINE.DLL", PSP)
        .unwrap();
    disk.close_file(h);
    assert!(base.join("WINDOWS/SYSTEM/MINE.DLL").is_file());
    assert_eq!(
        names(&disk, "C:\\WINDOWS\\SYSTEM\\*.DLL", 0),
        ["MINE.DLL", "DDRAW.DLL"]
    );
    // One of the drive's own wins.
    fs::write(base.join("WINDOWS/SYSTEM/DDRAW.DLL"), b"own").unwrap();
    disk.host_dirs.forget();
    assert_eq!(
        names(&disk, "C:\\WINDOWS\\SYSTEM\\DDRAW.DLL", 0),
        ["DDRAW.DLL"]
    );
    assert_eq!(
        disk.get_file_attribute("C:\\WINDOWS\\SYSTEM\\DDRAW.DLL"),
        Ok(0x20)
    );
    let h = disk
        .open_file("C:\\WINDOWS\\SYSTEM\\DDRAW.DLL", 0, PSP)
        .unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"own");
    disk.close_file(h);
    // None shown, none there.
    disk.set_system_files("C:\\WINDOWS\\SYSTEM", Vec::new());
    assert!(!disk.is_file("C:\\WINDOWS\\SYSTEM\\OTHER.DLL"));
}

/// A directory with a long name shows its system files by its long and
/// its DOS names, lists once, and has none where the drive lacks it.
#[test]
fn system_files_show_in_a_directory_with_a_long_name() {
    let base = scratch("system-files-long");
    let dir = "C:\\Program Files\\Accessories";
    let mut disk = DiskController::new(base.clone());
    let files = || vec![("WORDPAD.EXE".to_string(), Bytes::from(&b"MZwordpad"[..]))];
    disk.set_long_system_files(dir, files());
    assert!(!disk.is_file("C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE"));
    fs::create_dir_all(base.join("Program Files/Accessories")).unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.set_long_system_files(dir, files());
    for path in [
        "C:\\Program Files\\Accessories\\WordPad.exe",
        "C:\\Progra~1\\Access~1\\WORDPAD.EXE",
        "C:\\PROGRA~1\\Accessories\\WORDPAD.EXE",
    ] {
        assert!(disk.is_file(path), "{path}");
        assert_eq!(disk.get_file_attribute(path), Ok(0x20), "{path}");
    }
    assert!(!disk.is_file("C:\\Accessories\\WORDPAD.EXE"));
    assert!(!disk.is_file("C:\\Program Files\\WORDPAD.EXE"));
    let names = |spec: &str| -> Vec<String> {
        let listed = disk.list_directory(spec, 0x10).unwrap();
        listed.into_iter().map(|e| e.filename).collect()
    };
    assert_eq!(names("C:\\*.*"), ["PROGRA~1"]);
    for spec in [
        "C:\\PROGRA~1\\ACCESS~1\\*.EXE",
        "C:\\Program Files\\Accessories\\*.EXE",
    ] {
        assert_eq!(names(spec), ["WORDPAD.EXE"], "{spec}");
    }
    // A file of the drive's wins.
    let own = base.join("Program Files/Accessories/WORDPAD.EXE");
    fs::write(&own, b"own").unwrap();
    let h = disk
        .open_file("C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE", 0, PSP)
        .unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"own");
    disk.close_file(h);
    fs::remove_file(&own).unwrap();
    // A second such directory shows its own files beside the first's,
    // and taking one's away leaves the other's. The folder is made on the
    // host, past the listing of Program Files the disk keeps.
    let ie = "C:\\Program Files\\Internet Explorer";
    fs::create_dir_all(base.join("Program Files/Internet Explorer")).unwrap();
    disk.host_dirs.forget();
    let ie_files = vec![("IEXPLORE.EXE".to_string(), Bytes::from(&b"MZie"[..]))];
    disk.set_long_system_files(ie, ie_files);
    for path in [
        "C:\\Program Files\\Internet Explorer\\IEXPLORE.EXE",
        "C:\\PROGRA~1\\INTERN~1\\iexplore.exe",
        "C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE",
    ] {
        assert!(disk.is_file(path), "{path}");
    }
    assert!(!disk.is_file("C:\\PROGRA~1\\INTERN~1\\WORDPAD.EXE"));
    // None shown, none there.
    disk.set_long_system_files(dir, Vec::new());
    assert!(!disk.is_file("C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE"));
    assert!(disk.is_file("C:\\PROGRA~1\\INTERN~1\\IEXPLORE.EXE"));
    disk.set_long_system_files(ie, Vec::new());
    assert!(!disk.is_file("C:\\PROGRA~1\\INTERN~1\\IEXPLORE.EXE"));
}

/// Written to, a system file becomes a file of the drive's, as Windows'
/// own files are writable: setups copy their own COMMDLG.DLL over them.
#[test]
fn a_system_file_written_to_becomes_the_drives() {
    let base = scratch("system-files-write");
    let mut disk = DiskController::new(base.clone());
    let file = |name: &str, data: &[u8]| (name.to_string(), Bytes::from(data.to_vec()));
    let files = vec![
        file("DDRAW.DLL", b"MZddraw"),
        file("DSOUND.DLL", b"MZdsound"),
        file("D3D.DLL", b"MZd3d"),
    ];
    disk.set_system_files("C:\\WINDOWS\\SYSTEM", files);
    let system = base.join("WINDOWS/SYSTEM");
    // Opened for writing, it starts as a copy.
    let h = disk
        .open_file("C:\\WINDOWS\\SYSTEM\\DDRAW.DLL", 2, PSP)
        .unwrap();
    assert_eq!(disk.write_file(h, b"XY"), Ok(2));
    disk.close_file(h);
    assert_eq!(fs::read(system.join("DDRAW.DLL")).unwrap(), b"XYddraw");
    // Made, it starts empty.
    let h = disk
        .create_file("C:\\WINDOWS\\SYSTEM\\DSOUND.DLL", PSP)
        .unwrap();
    disk.close_file(h);
    assert_eq!(fs::read(system.join("DSOUND.DLL")).unwrap(), b"");
    // Renamed, the new name gets a copy and the shown one stays.
    let d3d = "C:\\WINDOWS\\SYSTEM\\D3D.DLL";
    let old = "C:\\WINDOWS\\SYSTEM\\OLD.DLL";
    assert_eq!(disk.rename_file(d3d, old), Ok(()));
    assert_eq!(fs::read(system.join("OLD.DLL")).unwrap(), b"MZd3d");
    assert!(disk.is_file(d3d));
    // A file renamed to its name takes its place.
    let h = disk.create_file("C:\\NEW.DLL", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"new"), Ok(3));
    disk.close_file(h);
    assert_eq!(disk.rename_file("C:\\NEW.DLL", d3d), Ok(()));
    assert_eq!(fs::read(system.join("D3D.DLL")).unwrap(), b"new");
    // The directory stays one.
    assert_eq!(disk.create_file("C:\\WINDOWS\\SYSTEM", PSP), Err(0x05));
}

#[test]
fn system_files_show_in_two_directories() {
    let base = scratch("system-files-two");
    let mut disk = DiskController::new(base.clone());
    let dll = vec![("DDRAW.DLL".to_string(), Bytes::from(&b"MZddraw"[..]))];
    let exe = vec![("NOTEPAD.EXE".to_string(), Bytes::from(&b"MZnotepad"[..]))];
    disk.set_system_files("C:\\WINDOWS\\SYSTEM", dll);
    disk.set_system_files("C:\\WINDOWS", exe);
    let names = |disk: &DiskController, spec: &str, attr: u16| -> Vec<String> {
        disk.list_directory(spec, attr)
            .unwrap()
            .into_iter()
            .map(|e| e.filename)
            .collect()
    };
    // The Windows directory has its file and the system directory.
    assert_eq!(
        names(&disk, "C:\\WINDOWS\\*.*", 0x10),
        ["..", ".", "NOTEPAD.EXE", "SYSTEM"]
    );
    assert_eq!(names(&disk, "C:\\WINDOWS\\*.EXE", 0), ["NOTEPAD.EXE"]);
    assert_eq!(names(&disk, "C:\\WINDOWS\\SYSTEM\\*.*", 0), ["DDRAW.DLL"]);
    assert_eq!(
        disk.get_file_attribute("C:\\WINDOWS\\NOTEPAD.EXE"),
        Ok(0x20)
    );
    let h = disk.open_file("C:\\WINDOWS\\NOTEPAD.EXE", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 16).unwrap(), b"MZnotepad");
    disk.close_file(h);
    assert_eq!(disk.remove_directory("C:\\WINDOWS"), Err(0x05));
    // Taking one directory's files away leaves the other's.
    disk.set_system_files("C:\\WINDOWS\\SYSTEM", Vec::new());
    assert!(!disk.is_file("C:\\WINDOWS\\SYSTEM\\DDRAW.DLL"));
    assert!(!disk.is_directory("C:\\WINDOWS\\SYSTEM"));
    assert!(disk.is_file("C:\\WINDOWS\\NOTEPAD.EXE"));
    assert_eq!(
        names(&disk, "C:\\WINDOWS\\*.*", 0x10),
        ["..", ".", "NOTEPAD.EXE"]
    );
    disk.set_system_files("C:\\WINDOWS", Vec::new());
    assert!(!disk.is_directory("C:\\WINDOWS"));
    assert!(!base.join("WINDOWS").exists());
}

/// A directory shown with no files, as C:\WINDOWS\FONTS is: it is there,
/// listed in its parent and empty, until a setup copies a font into it,
/// which makes it on the drive (#2835). Taken away, it goes.
#[test]
fn a_system_directory_shows_with_no_files() {
    let base = scratch("system-dir-empty");
    let mut disk = DiskController::new(base.clone());
    let exe = vec![("NOTEPAD.EXE".to_string(), Bytes::from(&b"MZnotepad"[..]))];
    disk.set_system_files("C:\\WINDOWS", exe);
    disk.show_system_dir("C:\\WINDOWS\\FONTS", true);
    let names = |disk: &DiskController, spec: &str| -> Vec<String> {
        disk.list_directory(spec, 0x10)
            .unwrap()
            .into_iter()
            .map(|e| e.filename)
            .collect()
    };
    assert!(disk.is_directory("C:\\WINDOWS\\FONTS"));
    assert_eq!(disk.get_file_attribute("C:\\WINDOWS\\FONTS"), Ok(0x10));
    assert_eq!(
        names(&disk, "C:\\WINDOWS\\*.*"),
        ["..", ".", "NOTEPAD.EXE", "FONTS"]
    );
    assert_eq!(names(&disk, "C:\\WINDOWS\\FONTS\\*.*"), ["..", "."]);
    assert!(!base.join("WINDOWS").exists());
    let h = disk
        .create_file("C:\\WINDOWS\\FONTS\\ARIALN.TTF", PSP)
        .unwrap();
    assert_eq!(disk.write_file(h, b"ttf"), Ok(3));
    disk.close_file(h);
    assert_eq!(
        fs::read(base.join("WINDOWS").join("FONTS").join("ARIALN.TTF")).unwrap(),
        b"ttf"
    );
    // Taken away, one the drive hasn't goes; one it has stays.
    disk.show_system_dir("C:\\WINDOWS\\FONTS", false);
    assert!(disk.is_directory("C:\\WINDOWS\\FONTS"));
    disk.show_system_dir("C:\\WINDOWS\\HELP", true);
    assert!(disk.is_directory("C:\\WINDOWS\\HELP"));
    // Files shown there and taken away again leave it shown.
    let help = vec![("A.HLP".to_string(), Bytes::from(&b"?_"[..]))];
    disk.set_system_files("C:\\WINDOWS\\HELP", help);
    disk.set_system_files("C:\\WINDOWS\\HELP", Vec::new());
    assert!(disk.is_directory("C:\\WINDOWS\\HELP"));
    disk.show_system_dir("C:\\WINDOWS\\HELP", false);
    assert!(!disk.is_directory("C:\\WINDOWS\\HELP"));
}

#[test]
fn system_files_on_a_disk_image() {
    let base = scratch("system-files-fat");
    let mut disk = DiskController::new(base.clone());
    let blank =
        DiskImage::from_memory("F.IMA", MemoryImage::new(1_474_560), true, None, false).unwrap();
    fat::format(&blank, 0, 2880, None).unwrap();
    let bytes = blank.memory().unwrap().clone();
    disk.mount_memory_image(0, "DISK1.IMA", bytes, MountOptions::default())
        .unwrap();
    let files = vec![
        ("DDRAW.DLL".to_string(), Bytes::from(&b"MZddraw"[..])),
        ("DSOUND.DLL".to_string(), Bytes::from(&b"MZdsound"[..])),
    ];
    disk.set_system_files(r"A:\WINDOWS\SYSTEM", files);
    // FindFirst and FindNext, by the path in other cases and forms.
    let spec = r"a:\windows\.\system\*.dll";
    let found: Vec<String> = (0..)
        .map_while(|i| disk.find_directory_entry(spec, i, 0).ok())
        .map(|e| e.filename)
        .collect();
    assert_eq!(found, ["DDRAW.DLL", "DSOUND.DLL"]);
    assert_eq!(disk.find_directory_entry(spec, 2, 0).err(), Some(0x12));
    assert!(disk.is_file(r"A:\WINDOWS\SYSTEM32\..\SYSTEM\DSOUND.DLL"));
    assert!(disk.is_directory(r"A:\WINDOWS\SYSTEM\"));
    assert!(!disk.is_file(r"C:\WINDOWS\SYSTEM\DDRAW.DLL"));
    assert_eq!(disk.remove_directory(r"A:\WINDOWS"), Err(0x05));
    assert_eq!(disk.open_file(r"A:\WINDOWS\SYSTEM\MINE.DLL", 0, PSP), Err(0x02));
    assert_eq!(disk.get_file_attribute(r"A:\WINDOWS\SYSTEM\MINE.DLL"), Err(0x02));
    assert_eq!(disk.set_file_attribute(r"A:\WINDOWS\SYSTEM\MINE.DLL", 0), Err(0x02));
    assert_eq!(disk.delete_file(r"A:\WINDOWS\SYSTEM\MINE.DLL"), Err(0x02));
    assert_eq!(disk.delete_file(r"A:\WINDOWS\SYSTEM"), Err(0x02));
    assert_eq!(disk.rename_file(r"A:\WINDOWS\SYSTEM\MINE.DLL", r"A:\MINE.DLL"), Err(0x02));
    // A directory made there makes those on the way on the image, and
    // they can't go while the files are in them.
    disk.create_directory(r"A:\WINDOWS\SYSTEM\SUB").unwrap();
    assert!(disk.real_is_directory(r"A:\WINDOWS\SYSTEM\SUB"));
    assert_eq!(disk.remove_directory(r"A:\WINDOWS\SYSTEM\SUB"), Ok(()));
    assert_eq!(disk.remove_directory(r"A:\WINDOWS\SYSTEM"), Err(0x05));
    let listed = disk.list_directory(r"A:\WINDOWS\SYSTEM\*.*", 0x10).unwrap();
    let names: Vec<&str> = listed.iter().map(|e| e.filename.as_str()).collect();
    assert_eq!(names, [".", "..", "DDRAW.DLL", "DSOUND.DLL"]);
    // Opened for writing, one becomes a file of the image's.
    let h = disk
        .open_file(r"A:\WINDOWS\SYSTEM\DDRAW.DLL", 1, PSP)
        .unwrap();
    disk.close_file(h);
    assert!(disk.real_is_file(r"A:\WINDOWS\SYSTEM\DDRAW.DLL"));
}

#[test]
fn an_open_system_file_reads_as_the_files_shown() {
    let base = scratch("system-files-state");
    let mut disk = DiskController::new(base.clone());
    let shown = |data: &'static [u8]| vec![("DDRAW.DLL".to_string(), Bytes::from(data))];
    disk.set_system_files(r"C:\WINDOWS\SYSTEM", shown(b"MZ95"));
    let h = disk
        .open_file(r"C:\WINDOWS\SYSTEM\DDRAW.DLL", 0, PSP)
        .unwrap();
    assert_eq!(disk.read_file(h, 2).unwrap(), b"MZ");
    // A save state opens it again by its path, where it was.
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    let mut loaded = DiskController::new(base.clone());
    loaded.set_system_files(r"C:\WINDOWS\SYSTEM", shown(b"MZ95"));
    let lost = loaded
        .load_state(&mut crate::savestate::Reader::new(&w.buf))
        .unwrap();
    assert!(lost.is_empty());
    // Then the state's version of Windows shows other files.
    loaded.set_system_files(r"C:\WINDOWS\SYSTEM", shown(b"MZ98"));
    assert_eq!(loaded.read_file(h, 2).unwrap(), b"98");
}

#[test]
fn a_created_long_name_keeps_its_case_and_a_short_one_is_uppercased() {
    let root = scratch("create_keeps_long_case");
    let mut disk = DiskController::new(root.clone());
    for name in [r"C:\level0_Final.dat", r"C:\readme.txt"] {
        let handle = disk.create_file(name, PSP).unwrap();
        disk.close_file(handle);
    }
    disk.rename_file(r"C:\README.TXT", r"C:\Read Me First.txt").unwrap();
    let mut names: Vec<String> =
        fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["Read Me First.txt", "level0_Final.dat"]);
    // Opening it again in another case finds it, as on Windows.
    assert!(disk.is_file(r"C:\LEVEL0_FINAL.DAT"));
}

/// A directory's name keeps its case by the rule a file's follows: a long
/// one from any call, an 8.3 one from a long-name call only. DOS's own
/// calls uppercase an 8.3 name, of a directory or a file; a long-name
/// call (`long_name_call`) keeps it as given, as Windows 9x's VFAT does.
#[test]
fn a_long_name_call_keeps_the_case_of_an_8_3_name() {
    let root = scratch("long_name_call_case");
    let mut disk = DiskController::new(root.clone());
    disk.create_directory(r"C:\Program Files").unwrap();
    disk.create_directory(r"C:\saves").unwrap();
    disk.long_name_call(|disk| disk.create_directory(r"C:\Program Files\Base"))
        .unwrap();
    let handle = disk.create_file(r"C:\dos.cfg", PSP).unwrap();
    disk.close_file(handle);
    let handle = disk
        .long_name_call(|disk| disk.create_file(r"C:\config.cfg", PSP))
        .unwrap();
    disk.close_file(handle);
    disk.long_name_call(|disk| disk.rename_file(r"C:\CONFIG.CFG", r"C:\Old.cfg"))
        .unwrap();
    let listed = |dir: &Path| {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    assert_eq!(listed(&root), ["DOS.CFG", "Old.cfg", "Program Files", "SAVES"]);
    assert_eq!(listed(&root.join("Program Files")), ["Base"]);
    // The call ended, so the next one is DOS's again.
    let handle = disk.create_file(r"C:\after.txt", PSP).unwrap();
    disk.close_file(handle);
    assert!(listed(&root).contains(&"AFTER.TXT".to_string()));
}

/// A long-name call may give a name only another case, as MoveFileA does
/// on Windows 9x; DOS's rename still finds the name taken.
#[test]
fn a_long_name_call_renames_a_name_to_another_case() {
    let root = scratch("long_name_call_recase");
    let mut disk = DiskController::new(root.clone());
    let handle = disk
        .long_name_call(|disk| disk.create_file(r"C:\config.cfg", PSP))
        .unwrap();
    disk.close_file(handle);
    assert_eq!(disk.rename_file(r"C:\config.cfg", r"C:\CONFIG.CFG"), Err(0x05));
    disk.long_name_call(|disk| disk.rename_file(r"C:\config.cfg", r"C:\Config.cfg"))
        .unwrap();
    let names: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["Config.cfg"]);
    assert!(disk.is_file(r"C:\CONFIG.CFG"));
}

/// On a FAT disk image, a long-name call renames a file to a long name
/// and to its own name in another case, writing the long name entries as
/// VFAT does on Windows 9x. DOS's rename still finds a name taken in
/// another case (05h), and drops a long name.
#[test]
fn a_long_name_call_renames_on_a_disk_image() {
    let base = scratch("image_long_rename");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    let handle = disk.create_file(r"D:\CONFIG.CFG", PSP).unwrap();
    disk.write_file(handle, b"cfg").unwrap();
    disk.close_file(handle);
    let listed = |disk: &DiskController| -> Vec<(String, Option<String>)> {
        let (_, volume, _) = disk.locate_fat(r"D:\").unwrap();
        volume
            .list(&[])
            .unwrap()
            .into_iter()
            .map(|e| (e.name, e.long_name))
            .collect()
    };
    let named = |name: &str, long: Option<&str>| vec![(name.to_string(), long.map(str::to_string))];

    assert_eq!(
        disk.rename_file(r"D:\CONFIG.CFG", r"D:\config.cfg"),
        Err(0x05)
    );
    disk.long_name_call(|disk| disk.rename_file(r"D:\CONFIG.CFG", r"D:\config.cfg"))
        .unwrap();
    assert_eq!(listed(&disk), named("CONFIG.CFG", Some("config.cfg")));
    disk.long_name_call(|disk| disk.rename_file(r"D:\config.cfg", r"D:\Saved Config.cfg"))
        .unwrap();
    assert_eq!(
        listed(&disk),
        named("SAVEDC~1.CFG", Some("Saved Config.cfg"))
    );
    let handle = disk.open_file(r"D:\SAVEDC~1.CFG", 0, PSP).unwrap();
    assert_eq!(disk.read_file(handle, 16).unwrap(), b"cfg");
    disk.close_file(handle);

    disk.rename_file(r"D:\SAVEDC~1.CFG", r"D:\PLAIN.CFG")
        .unwrap();
    assert_eq!(listed(&disk), named("PLAIN.CFG", None));
}

/// A long-name call renames a file to its own alias, as Windows 98 SE
/// does (checked in 86Box): on a disk image the entry keeps the DOS name
/// THIRDF~1.TXT and gets long name entries holding it, and on a host
/// drive the file is named THIRDF~1.TXT. Its bytes stay.
#[test]
fn a_long_name_call_renames_a_file_to_its_own_alias() {
    let base = scratch("own_alias_rename");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    for drive in ["C:", "D:"] {
        let long = format!(r"{drive}\Third file.txt");
        let alias = format!(r"{drive}\THIRDF~1.TXT");
        let handle = disk
            .long_name_call(|disk| disk.create_file(&long, PSP))
            .unwrap();
        disk.write_file(handle, b"third").unwrap();
        disk.close_file(handle);
        disk.long_name_call(|disk| disk.rename_file(&long, &alias))
            .unwrap();
        let handle = disk.open_file(&alias, 0, PSP).unwrap();
        assert_eq!(disk.read_file(handle, 16).unwrap(), b"third", "{drive}");
        disk.close_file(handle);
    }
    let (_, volume, _) = disk.locate_fat(r"D:\").unwrap();
    let listed: Vec<(String, Option<String>)> = volume
        .list(&[])
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.long_name))
        .collect();
    assert_eq!(
        listed,
        [("THIRDF~1.TXT".to_string(), Some("THIRDF~1.TXT".to_string()))]
    );
    let names: Vec<String> = fs::read_dir(base.join("c"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["THIRDF~1.TXT"]);
}

/// DOS's rename (INT 21h AH=56h) of a file to its own alias finds the
/// new name taken, by the file itself, and fails (05h), on a host folder
/// as on a disk image, whose entry has the name. On a Windows host the
/// alias is the host's own short name of the file too. The file keeps
/// its long name.
#[test]
fn a_dos_rename_of_a_file_to_its_own_alias_is_refused() {
    let base = scratch("own_alias_dos_rename");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    for drive in ["C:", "D:"] {
        let long = format!(r"{drive}\Third file.txt");
        let alias = format!(r"{drive}\THIRDF~1.TXT");
        let handle = disk
            .long_name_call(|disk| disk.create_file(&long, PSP))
            .unwrap();
        disk.close_file(handle);
        assert_eq!(disk.rename_file(&alias, &alias), Err(0x05), "{drive}");
        let kept = disk.long_name_call(|disk| disk.is_file(&long));
        assert!(kept, "{drive}");
    }
    let names: Vec<String> = fs::read_dir(base.join("c"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["Third file.txt"]);
}

/// A handle open on a file of a disk image goes on writing to it after a
/// long-name rename moves its entry to other slots, and the long name
/// entries that took the slots it left stay as they are.
#[test]
fn a_handle_follows_a_file_a_long_name_rename_moves() {
    let base = scratch("image_long_rename_open");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    let handle = disk.create_file(r"D:\SLOT.SAV", PSP).unwrap();
    disk.write_file(handle, b"first ").unwrap();
    // The volume label is in front of the entry, so the long name can't
    // go there: the entry moves.
    disk.long_name_call(|disk| disk.rename_file(r"D:\SLOT.SAV", r"D:\A saved game slot.sav"))
        .unwrap();
    disk.write_file(handle, b"second").unwrap();
    disk.close_file(handle);

    let (_, volume, _) = disk.locate_fat(r"D:\").unwrap();
    let listed: Vec<(String, Option<String>)> = volume
        .list(&[])
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.long_name))
        .collect();
    assert_eq!(
        listed,
        [(
            "ASAVED~1.SAV".to_string(),
            Some("A saved game slot.sav".to_string())
        )]
    );
    let handle = disk.open_file(r"D:\ASAVED~1.SAV", 0, PSP).unwrap();
    assert_eq!(disk.read_file(handle, 32).unwrap(), b"first second");
    disk.close_file(handle);
}

/// A file a long-name call creates over its bytes, by its long name, is
/// emptied for a DOS open by its alias, as on Windows 9x, where both
/// names find one directory entry: on a disk image and on a host drive.
#[test]
fn a_create_by_long_name_empties_the_file_its_alias_opens() {
    let base = scratch("one_file_settle");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    for drive in ["C:", "D:"] {
        let long = format!(r"{drive}\Saved game one.dat");
        let handle = disk
            .long_name_call(|disk| disk.create_file(&long, PSP))
            .unwrap();
        disk.write_file(handle, b"old data").unwrap();
        disk.close_file(handle);
        let names = disk.long_names(&format!(r"{drive}\")).unwrap();
        let (_, short) = names.iter().find(|(name, _)| name == "Saved game one.dat").unwrap();
        let alias = format!(r"{drive}\{short}");
        assert_eq!(short, "SAVEDG~1.DAT");

        let created = disk
            .long_name_call(|disk| disk.create_file(&long, PSP))
            .unwrap();
        let opened = disk.open_file(&alias, 0, PSP).unwrap();
        assert_eq!(disk.read_file(opened, 16).unwrap(), b"", "{drive}");
        assert_eq!(disk.handle_key(opened), disk.handle_key(created));
        disk.close_file(opened);
        disk.close_file(created);
    }
}

/// An open file keeps telling itself apart by the file after a rename
/// moves it: on a disk image a long name that moves the entry to other
/// slots, on a host drive a rename to another folder (Windows hosts
/// don't rename a folder with a file open in it). The new names find
/// it.
#[test]
fn an_open_file_is_the_file_its_new_name_names_after_a_rename() {
    let base = scratch("one_file_rename");
    fs::create_dir_all(base.join("c").join("SAVES")).unwrap();
    fs::write(base.join("c").join("SAVES").join("SLOT.SAV"), b"slot").unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();

    let handle = disk.create_file(r"D:\SLOT.SAV", PSP).unwrap();
    disk.write_file(handle, b"slot").unwrap();
    let before = disk.handle_key(handle);
    // The volume label is in front of the entry, so the long name can't
    // go there: the entry moves.
    disk.long_name_call(|disk| disk.rename_file(r"D:\SLOT.SAV", r"D:\A saved game slot.sav"))
        .unwrap();
    assert_ne!(disk.handle_key(handle), before);
    assert_eq!(disk.handle_key(handle), Some(disk.file_key(r"D:\ASAVED~1.SAV")));
    let long = disk.long_name_call(|disk| disk.file_key(r"D:\a saved game slot.sav"));
    assert_eq!(disk.handle_key(handle), Some(long));
    disk.close_file(handle);

    let handle = disk.open_file(r"C:\SAVES\SLOT.SAV", 0, PSP).unwrap();
    disk.rename_file(r"C:\SAVES\SLOT.SAV", r"C:\OLD.SAV").unwrap();
    assert_eq!(disk.handle_key(handle), Some(disk.file_key(r"C:\OLD.SAV")));
    assert_ne!(disk.handle_key(handle), Some(disk.file_key(r"C:\SAVES\SLOT.SAV")));
    disk.close_file(handle);
}

/// A drive's current directory renamed, or a directory above it, as
/// Windows 98 SE does it (checked in 86Box with INT 21h AH=56h and
/// AX=7156h in a DOS box and MoveFileA): the rename succeeds, the current
/// directory keeps its names (AH=47h gives them), and a name relative to
/// it then names nothing (03h). A long-name rename gives the renamed
/// folder a new alias, so a current directory that named it by its old
/// one names nothing either; a rename that changes only the case of a
/// name keeps its alias, and the current directory names the folder
/// still. On a host folder (C:) and a disk image (D:).
#[test]
fn a_renamed_current_directory_names_nothing() {
    let base = scratch("rename_current_dir");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    for (drive, letter) in [(2u8, "C:"), (3, "D:")] {
        let at = |path: &str| format!("{letter}\\{path}");
        let current = |disk: &DiskController| disk.get_current_directory_of(drive).unwrap();
        let renamed = |disk: &mut DiskController, dir: &str, from: &str, to: &str| {
            assert!(disk.set_current_directory(&at(dir)), "{letter} {dir}");
            disk.rename_file(&at(from), &at(to)).unwrap();
            assert_eq!(current(disk), dir.to_ascii_uppercase(), "{letter} {from}");
            let made = disk.create_file(&format!("{letter}HERE.TXT"), PSP);
            assert_eq!(made, Err(0x03), "{letter} {from}");
            assert!(disk.set_current_directory(&at("")));
        };
        for dir in ["CWT", r"CWT\D1", r"CWT\D1\SUB", r"CWT\D2", r"CWT\D2\SUB"] {
            disk.create_directory(&at(dir)).unwrap();
        }
        renamed(&mut disk, r"CWT\D1\SUB", r"CWT\D1\SUB", r"CWT\D1\SUBX");
        renamed(&mut disk, r"CWT\D2\SUB", r"CWT\D2", r"CWT\D3");

        // By long names: DOS keeps the current directory by its aliases.
        disk.long_name_call(|disk| {
            for dir in ["CWW", r"CWW\Parent two", r"CWW\Parent two\Sub"] {
                disk.create_directory(&at(dir)).unwrap();
            }
            assert!(disk.set_current_directory(&at(r"CWW\Parent two\Sub")));
            disk.rename_file(&at(r"CWW\Parent two"), &at(r"CWW\Parent moved"))
                .unwrap();
        });
        assert_eq!(current(&disk), r"CWW\PARENT~1\SUB", "{letter}");
        let made = disk.create_file(&format!("{letter}HERE.TXT"), PSP);
        assert_eq!(made, Err(0x03), "{letter} after a long-name rename");

        disk.long_name_call(|disk| {
            for dir in [r"CWW\Case dir", r"CWW\Case dir\Sub"] {
                disk.create_directory(&at(dir)).unwrap();
            }
            assert!(disk.set_current_directory(&at(r"CWW\Case dir\Sub")));
            disk.rename_file(&at(r"CWW\Case dir"), &at(r"CWW\CASE DIR"))
                .unwrap();
        });
        let here = disk.create_file(&format!("{letter}HERE.TXT"), PSP).unwrap();
        disk.close_file(here);
        let found = disk.long_name_call(|disk| disk.is_file(&at(r"CWW\CASE DIR\SUB\HERE.TXT")));
        assert!(found, "{letter} after a rename of the case");
        assert!(disk.set_current_directory(&at("")));

        // So does a rename to its alias: "Sixth folder" renamed to
        // SIXTHF~1 keeps the DOS name SIXTHF~1 (MoveFileA on Windows 98
        // SE, checked in 86Box).
        disk.long_name_call(|disk| {
            for dir in [r"CWW\Sixth folder", r"CWW\Sixth folder\Sub"] {
                disk.create_directory(&at(dir)).unwrap();
            }
            assert!(disk.set_current_directory(&at(r"CWW\Sixth folder\Sub")));
            disk.rename_file(&at(r"CWW\Sixth folder"), &at(r"CWW\SIXTHF~1"))
                .unwrap();
        });
        assert_eq!(current(&disk), r"CWW\SIXTHF~1\SUB", "{letter}");
        let here = disk.create_file(&format!("{letter}HERE.TXT"), PSP).unwrap();
        disk.close_file(here);
        let found = disk.is_file(&at(r"CWW\SIXTHF~1\SUB\HERE.TXT"));
        assert!(found, "{letter} after a rename to the alias");
        assert!(disk.set_current_directory(&at("")));
    }
}

/// A host folder keeps its alias when a folder is made next to it, as on
/// Windows 98 SE (checked in 86Box): "Parent a" made beside "Parent two"
/// (PARENT~1) gets PARENT~2, so the current directory, kept as
/// CWW\PARENT~1, names "Parent two" still, and nothing once it is renamed.
#[test]
fn a_new_host_folder_takes_a_free_alias() {
    let base = scratch("current_dir_alias_taken");
    fs::create_dir_all(base.join("CWW").join("Parent two")).unwrap();
    let mut disk = DiskController::new(base.clone());
    assert!(disk.set_current_directory(r"C:\CWW\PARENT~1"));
    disk.long_name_call(|disk| disk.create_directory(r"C:\CWW\Parent a"))
        .unwrap();
    assert_eq!(alias_in(&disk, r"C:\CWW", "Parent a"), "PARENT~2");
    let alias = disk.resolve_path(r"C:\CWW\PARENT~1").unwrap();
    assert_eq!(alias.file_name().unwrap(), "Parent two");
    assert_eq!(disk.get_current_directory_of(2).unwrap(), r"CWW\PARENT~1");
    let here = disk.create_file("C:HERE.TXT", PSP).unwrap();
    disk.close_file(here);
    let cww = base.join("CWW");
    assert!(cww.join("Parent two").join("HERE.TXT").is_file());
    assert!(!cww.join("Parent a").join("HERE.TXT").exists());

    disk.long_name_call(|disk| disk.rename_file(r"C:\CWW\Parent two", r"C:\CWW\Parent moved"))
        .unwrap();
    assert_eq!(disk.create_file("C:THERE.TXT", PSP), Err(0x03));
}

/// The DOS name of the entry `long` of the directory `dir`.
fn alias_in(disk: &DiskController, dir: &str, long: &str) -> String {
    let names = disk.long_names(dir).unwrap();
    let found = names.iter().find(|(name, _)| name == long);
    found
        .map(|(_, short)| short.clone())
        .unwrap_or_else(|| panic!("{long} isn't in {dir}: {names:?}"))
}

/// Entries keep their aliases as on Windows 98 SE (checked in 86Box with
/// MoveFileA, CreateDirectoryA and GetShortPathNameA), on a host folder
/// (C:) as on a disk image (D:): the folder made first keeps ~1 when
/// another that sorts before it is made; a renamed folder gets the first
/// alias free, its own held, and the alias it had names nothing; a folder
/// made then takes the freed one; a rename that changes only the case
/// keeps the alias; a deleted file's alias is free for the next; and a
/// renamed folder's entries keep theirs.
#[test]
fn entries_keep_their_aliases_until_renamed() {
    let base = scratch("stable_aliases");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    for letter in ["C:", "D:"] {
        let hst = format!(r"{letter}\HST");
        let at = |path: &str| format!(r"{hst}\{path}");
        let alias = |disk: &DiskController, dir: &str, long: &str| {
            let dir = if dir.is_empty() { hst.clone() } else { at(dir) };
            alias_in(disk, &dir, long)
        };
        disk.long_name_call(|disk| {
            disk.create_directory(&hst).unwrap();
            disk.create_directory(&at("Parent zeta")).unwrap();
            disk.create_directory(&at("Parent alpha")).unwrap();
        });
        assert_eq!(alias(&disk, "", "Parent zeta"), "PARENT~1", "{letter}");
        assert_eq!(alias(&disk, "", "Parent alpha"), "PARENT~2", "{letter}");

        disk.long_name_call(|disk| disk.rename_file(&at("Parent zeta"), &at("Parent moved")))
            .unwrap();
        assert_eq!(alias(&disk, "", "Parent moved"), "PARENT~3", "{letter}");
        assert_eq!(alias(&disk, "", "Parent alpha"), "PARENT~2", "{letter}");
        assert!(!disk.is_directory(&at("PARENT~1")), "{letter}");

        disk.long_name_call(|disk| disk.create_directory(&at("Parent again")))
            .unwrap();
        assert_eq!(alias(&disk, "", "Parent again"), "PARENT~1", "{letter}");
        for name in ["PARENT ALPHA", "Parent alpha"] {
            let from = disk.long_names(&hst).unwrap();
            let (from, _) = from.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).unwrap();
            disk.long_name_call(|disk| disk.rename_file(&at(from), &at(name)))
                .unwrap();
            assert_eq!(alias(&disk, "", name), "PARENT~2", "{letter} {name}");
        }

        disk.long_name_call(|disk| {
            let made = disk.create_file(&at("Gone file.txt"), PSP).unwrap();
            disk.close_file(made);
            disk.delete_file(&at("Gone file.txt")).unwrap();
            let made = disk.create_file(&at("Gone file two.txt"), PSP).unwrap();
            disk.close_file(made);
        });
        assert_eq!(alias(&disk, "", "Gone file two.txt"), "GONEFI~1.TXT", "{letter}");

        disk.long_name_call(|disk| {
            disk.create_directory(&at("Box")).unwrap();
            for name in [r"Box\Saved game b.dat", r"Box\Saved game a.dat"] {
                let made = disk.create_file(&at(name), PSP).unwrap();
                disk.close_file(made);
            }
            disk.rename_file(&at("Box"), &at("Crate")).unwrap();
        });
        assert_eq!(alias(&disk, "Crate", "Saved game a.dat"), "SAVEDG~2.DAT", "{letter}");
        assert_eq!(alias(&disk, "Crate", "Saved game b.dat"), "SAVEDG~1.DAT", "{letter}");
    }
}

/// A state keeps the aliases of host folders that differ from those made
/// afresh from their names: "Parent moved", renamed from "Parent two",
/// is PARENT~2 in the run from the state too, and PARENT~1 names nothing.
#[test]
fn a_loaded_state_keeps_the_aliases_of_host_folders() {
    let base = scratch("aliases_state");
    fs::create_dir_all(base.join("CWW").join("Parent two")).unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.long_name_call(|disk| disk.rename_file(r"C:\CWW\Parent two", r"C:\CWW\Parent moved"))
        .unwrap();
    assert_eq!(alias_in(&disk, r"C:\CWW", "Parent moved"), "PARENT~2");
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    let mut loaded = DiskController::new(base.clone());
    // The bus's ALIA section (bus/state.rs).
    loaded.aliases_from_state = Some(disk.saved_aliases());
    let lost = loaded
        .load_state(&mut crate::savestate::Reader::new(&w.buf))
        .unwrap();
    assert!(lost.is_empty());
    assert_eq!(alias_in(&loaded, r"C:\CWW", "Parent moved"), "PARENT~2");
    assert!(!loaded.is_directory(r"C:\CWW\PARENT~1"));
}

/// A state saved after a folder is removed, before its parent is read
/// again, keeps the parent's aliases: "Parent two" keeps PARENT~2 once
/// "Parent alpha" (PARENT~1) is gone, in the run from the state as in the
/// run that saved it, though aliases made afresh would give it PARENT~1.
#[test]
fn a_state_saved_before_the_folder_is_read_again_keeps_its_aliases() {
    let base = scratch("aliases_state_unread");
    for name in ["Parent alpha", "Parent two"] {
        fs::create_dir_all(base.join("CWW").join(name)).unwrap();
    }
    let mut disk = DiskController::new(base.clone());
    assert_eq!(alias_in(&disk, r"C:\CWW", "Parent two"), "PARENT~2");
    disk.long_name_call(|disk| disk.remove_directory(r"C:\CWW\Parent alpha"))
        .unwrap();
    let saved = disk.saved_aliases();
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    assert_eq!(alias_in(&disk, r"C:\CWW", "Parent two"), "PARENT~2");
    let mut loaded = DiskController::new(base.clone());
    loaded.aliases_from_state = Some(saved);
    let lost = loaded
        .load_state(&mut crate::savestate::Reader::new(&w.buf))
        .unwrap();
    assert!(lost.is_empty());
    assert_eq!(alias_in(&loaded, r"C:\CWW", "Parent two"), "PARENT~2");
}

/// An entry whose own name is an alias ("FOURTH~1.TXT") renamed to a long
/// name holds that name as any alias is held, on a host folder as the FAT
/// driver does it: the new name is FOURTH~2.TXT.
#[test]
fn a_tilde_name_renamed_holds_its_alias() {
    let base = scratch("tilde_rename");
    fs::create_dir_all(base.join("HST")).unwrap();
    fs::write(base.join("HST").join("FOURTH~1.TXT"), b"x").unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.long_name_call(|disk| {
        disk.rename_file(r"C:\HST\FOURTH~1.TXT", r"C:\HST\Fourth file.txt")
    })
    .unwrap();
    assert_eq!(alias_in(&disk, r"C:\HST", "Fourth file.txt"), "FOURTH~2.TXT");
}

/// A state loaded keeps the folder its current directory names, as the
/// run that saved it kept it: a rename of the folder then leaves the
/// current directory naming nothing in both.
#[test]
fn a_loaded_state_keeps_the_folder_of_its_current_directory() {
    let base = scratch("current_dir_state");
    fs::create_dir_all(base.join("CWW").join("Parent two").join("Sub")).unwrap();
    let mut disk = DiskController::new(base.clone());
    assert!(disk.set_current_directory(r"C:\CWW\PARENT~1\SUB"));
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    let mut loaded = DiskController::new(base.clone());
    let lost = loaded
        .load_state(&mut crate::savestate::Reader::new(&w.buf))
        .unwrap();
    assert!(lost.is_empty());
    loaded
        .long_name_call(|disk| disk.rename_file(r"C:\CWW\Parent two", r"C:\CWW\Parent moved"))
        .unwrap();
    assert_eq!(
        loaded.get_current_directory_of(2).unwrap(),
        r"CWW\PARENT~1\SUB"
    );
    assert_eq!(loaded.create_file("C:HERE.TXT", PSP), Err(0x03));
}

/// A file open on one disk of a list stays open when the next goes in, and
/// a file in the same directory slot of the other disk is another file.
#[test]
fn files_in_one_slot_of_two_disks_of_a_list_are_two_files() {
    let base = scratch("one_file_swap");
    fs::create_dir_all(base.join("c")).unwrap();
    for name in ["one.img", "two.img"] {
        let blank = DiskImage::blank_hard_disk(name, 8 << 20, None).unwrap();
        blank.copy_to(&base.join(name)).unwrap();
    }
    let mut disk = DiskController::new(base.join("c"));
    let list = MountOptions { more_images: vec![base.join("two.img")], ..MountOptions::default() };
    disk.mount(3, &base.join("one.img"), list, true).unwrap();

    let first = disk.create_file(r"D:\FIRST.DAT", PSP).unwrap();
    disk.swap_image(3).unwrap().unwrap();
    let second = disk.create_file(r"D:\SECOND.DAT", PSP).unwrap();
    assert_ne!(disk.handle_key(first), disk.handle_key(second));
    disk.close_file(second);
    disk.close_file(first);
}

/// The bytes of the file `name`.
fn read_all(disk: &mut DiskController, name: &str) -> Vec<u8> {
    let h = disk.open_file(name, 0, PSP).unwrap();
    let data = disk.read_file(h, 4096).unwrap();
    disk.close_file(h);
    data
}

/// The long names in the folder `dir`, sorted.
fn long_listed(disk: &DiskController, dir: &str) -> Vec<String> {
    let names = disk.long_names(dir).unwrap();
    let mut names: Vec<String> = names.iter().map(|(long, _)| long.clone()).collect();
    names.sort();
    names
}

/// Drive D: of `base`, with `Config.cfg` ("cfg") and `Saves\Slot1.sav`
/// ("one") at its root, renames `Config.cfg` and `Saves` to their own
/// names in another case by long-name calls, as MoveFileA and msvcrt's
/// rename make them. Windows 9x renames the entry in place: the file
/// keeps what is in it, and the folder what it holds. DOS's own rename
/// (INT 21h 56h) finds the name taken and answers 05h.
fn recase_on(disk: &mut DiskController) {
    assert_eq!(
        disk.rename_file(r"D:\Config.cfg", r"D:\CONFIG.CFG"),
        Err(0x05)
    );
    disk.long_name_call(|d| d.rename_file(r"D:\Config.cfg", r"D:\config.CFG"))
        .unwrap();
    disk.long_name_call(|d| d.rename_file(r"D:\Saves", r"D:\SAVES"))
        .unwrap();
    recased(disk);
}

/// What `recase_on` leaves.
fn recased(disk: &mut DiskController) {
    assert_eq!(long_listed(disk, r"D:\"), ["SAVES", "config.CFG"]);
    assert_eq!(read_all(disk, r"D:\config.cfg"), b"cfg");
    assert_eq!(read_all(disk, r"D:\Saves\Slot1.sav"), b"one");
    assert_eq!(long_listed(disk, r"D:\SAVES")[0], "Slot1.sav");
}

/// The files `recase_on` renames, in the host folder `dir`.
fn recase_files(dir: &Path) {
    fs::create_dir_all(dir.join("Saves")).unwrap();
    fs::write(dir.join("Config.cfg"), b"cfg").unwrap();
    fs::write(dir.join("Saves/Slot1.sav"), b"one").unwrap();
}

#[test]
fn a_host_folder_renames_a_name_to_another_case_in_place() {
    let base = scratch("recase_host");
    fs::create_dir_all(base.join("c")).unwrap();
    recase_files(&base.join("game"));
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game"), MountOptions::default(), false)
        .unwrap();
    recase_on(&mut disk);
    let mut names: Vec<String> = fs::read_dir(base.join("game"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["SAVES", "config.CFG"]);
}

/// On an overlay drive, the entries are renamed above, whether they were
/// only below (`Config.cfg`) or partly above (`Saves`, which has a file
/// of its own above), and what is below stays as it was.
#[test]
fn an_overlay_renames_a_name_to_another_case_in_place() {
    let base = scratch("recase_overlay");
    fs::create_dir_all(base.join("c")).unwrap();
    recase_files(&base.join("game"));
    let opts = || MountOptions {
        overlay: Some(base.join("upper")),
        ..MountOptions::default()
    };
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game"), opts(), false).unwrap();
    let h = disk
        .long_name_call(|d| d.create_file(r"D:\Saves\Slot2.sav", PSP))
        .unwrap();
    disk.write_file(h, b"two").unwrap();
    disk.close_file(h);
    recase_on(&mut disk);
    assert_eq!(long_listed(&disk, r"D:\SAVES"), ["Slot1.sav", "Slot2.sav"]);
    assert_eq!(read_all(&mut disk, r"D:\SAVES\SLOT2.SAV"), b"two");
    assert_eq!(fs::read(base.join("game/Config.cfg")).unwrap(), b"cfg");
    assert_eq!(fs::read(base.join("game/Saves/Slot1.sav")).unwrap(), b"one");

    // Renamed back, the names are the ones below again.
    disk.long_name_call(|d| d.rename_file(r"D:\config.CFG", r"D:\Config.cfg"))
        .unwrap();
    assert_eq!(long_listed(&disk, r"D:\"), ["Config.cfg", "SAVES"]);
    assert_eq!(read_all(&mut disk, r"D:\CONFIG.CFG"), b"cfg");
    disk.long_name_call(|d| d.rename_file(r"D:\Config.cfg", r"D:\config.CFG"))
        .unwrap();

    // Again, from the upper folder and its list of deleted names.
    drop(disk);
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game"), opts(), false).unwrap();
    recased(&mut disk);
}

/// An archive below matches names in any case on every host, as a folder
/// does only on Windows and macOS.
#[test]
fn an_archive_drive_renames_a_name_to_another_case_in_place() {
    let base = scratch("recase_archive");
    fs::create_dir_all(base.join("c")).unwrap();
    let zip = crate::archive::zip::tests::zip(&[
        ("Config.cfg", b"cfg", false),
        ("Saves/Slot1.sav", b"one", false),
    ]);
    fs::write(base.join("game.zip"), &zip).unwrap();
    let opts = || MountOptions {
        overlay: Some(base.join("saves")),
        ..MountOptions::default()
    };
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game.zip"), opts(), false)
        .unwrap();
    recase_on(&mut disk);
    drop(disk);
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("game.zip"), opts(), false)
        .unwrap();
    recased(&mut disk);
    assert_eq!(
        fs::read(base.join("game.zip")).unwrap(),
        zip,
        "the archive as it was"
    );
}

/// Where the host's own file pointer of the host file open at `sft` is,
/// asked of the host.
fn host_pointer(disk: &DiskController, sft: u16) -> u64 {
    let OpenData::Host(file, _) = &disk.open_files[&sft].data else {
        panic!("not a host file")
    };
    (&file.file).stream_position().unwrap()
}

#[test]
fn a_host_file_position_kept_without_asking_the_host_follows_its_pointer() {
    let base = scratch("host_position");
    fs::write(base.join("DATA.PAK"), b"0123456789").unwrap();
    let mut disk = DiskController::new(base.clone());
    let h = disk.open_file(r"C:\DATA.PAK", 0x02, PSP).unwrap();
    let other = disk.open_file(r"C:\DATA.PAK", 0x00, PSP).unwrap();
    let check = |disk: &DiskController, sft: u16, at: u64| {
        assert_eq!(disk.position(sft), Some(at));
        assert_eq!(host_pointer(disk, sft), at);
    };
    check(&disk, h, 0);
    assert_eq!(disk.read_file(h, 4).unwrap(), b"0123");
    check(&disk, h, 4);
    // A seek to where the pointer is, as a program that saves and
    // restores the position does, and one from there by nothing.
    assert_eq!(disk.seek_file(h, 4, 0), Ok(4));
    assert_eq!(disk.seek_file(h, 0, 1), Ok(4));
    check(&disk, h, 4);
    assert_eq!(disk.write_file(h, b"ab"), Ok(2));
    check(&disk, h, 6);
    // Each handle has a pointer of its own.
    check(&disk, other, 0);
    assert_eq!(disk.read_file(other, 6).unwrap(), b"0123ab");
    check(&disk, other, 6);
    check(&disk, h, 6);
    assert_eq!(disk.seek_file(h, -1, 2), Ok(9));
    check(&disk, h, 9);
    // Cutting the file leaves the pointer past its end, and a read there
    // reads nothing and moves nothing.
    assert_eq!(disk.set_file_size(h, 3), Ok(()));
    check(&disk, h, 9);
    assert_eq!(disk.read_file(h, 4).unwrap(), b"");
    check(&disk, h, 9);
    // A seek before the start fails and leaves the pointer.
    assert_eq!(disk.seek_file(h, -20, 1), Err(0x19));
    check(&disk, h, 9);
    assert_eq!(disk.seek_file(h, 1, 0), Ok(1));
    assert_eq!(disk.read_file(h, 4).unwrap(), b"12");
    check(&disk, h, 3);
}

/// A file the guest wrote and closed opens again through the handle that
/// wrote it (`ClosedFiles`): Dark Omen's setup opens each file it copies
/// again at once to set its time, and a new host open of a file just
/// written costs milliseconds where a virus scanner looks at it (#1804).
/// The open sees the file as written, from its start.
#[test]
fn a_file_just_written_opens_again_through_its_handle() {
    let base = scratch("closed_reopen");
    let mut disk = DiskController::new(base.clone());
    let h = disk.create_file(r"C:\GAME.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"written"), Ok(7));
    disk.close_file(h);
    assert_eq!(disk.host_dirs.closed.len(), 1);
    let h = disk.open_file(r"C:\game.dat", 0x02, PSP).unwrap();
    assert_eq!(disk.host_dirs.closed.len(), 0);
    assert_eq!(disk.position(h), Some(0));
    assert_eq!(disk.read_file(h, 16).unwrap(), b"written");
    assert_eq!(disk.write_file(h, b"!"), Ok(1));
    disk.close_file(h);
    assert_eq!(fs::read(base.join("GAME.DAT")).unwrap(), b"written!");
    // Opened again by a create, whose emptying shows on the host.
    let h = disk.create_file(r"C:\GAME.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"new"), Ok(3));
    disk.close_file(h);
    assert_eq!(fs::read(base.join("GAME.DAT")).unwrap(), b"new");
}

/// A kept handle serves only an open with the same access: a read-only
/// open can't write through it, and a write-only one can't read.
#[test]
fn a_kept_handle_serves_only_the_access_it_has() {
    let base = scratch("closed_access");
    let mut disk = DiskController::new(base.clone());
    let h = disk.create_file(r"C:\SAVE.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"abc"), Ok(3));
    disk.close_file(h);
    let h = disk.open_file(r"C:\SAVE.DAT", 0x00, PSP).unwrap();
    assert_eq!(disk.host_dirs.closed.len(), 0);
    assert_eq!(disk.write_file(h, b"x"), Err(0x05));
    assert_eq!(disk.read_file(h, 8).unwrap(), b"abc");
    disk.close_file(h);
    // Write-only, closed, and opened read/write: a new host handle.
    let h = disk.open_file(r"C:\SAVE.DAT", 0x01, PSP).unwrap();
    assert_eq!(disk.write_file(h, b"d"), Ok(1));
    disk.close_file(h);
    assert_eq!(disk.host_dirs.closed.len(), 1);
    let h = disk.open_file(r"C:\SAVE.DAT", 0x02, PSP).unwrap();
    assert_eq!(disk.host_dirs.closed.len(), 0);
    assert_eq!(disk.read_file(h, 8).unwrap(), b"dbc");
    disk.close_file(h);
    // Opened read/write and only read, it isn't kept: there is nothing
    // new in the file for the host to look at.
    assert_eq!(disk.host_dirs.closed.len(), 0);
}

/// A kept handle is closed a second after the guest closed the file,
/// once a frame, though the guest makes no more file calls.
#[test]
fn a_kept_handle_closes_when_the_guest_goes_quiet() {
    let base = scratch("closed_idle");
    let mut disk = DiskController::new(base.clone());
    let h = disk.create_file(r"C:\LOG.TXT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"done"), Ok(4));
    disk.close_file(h);
    disk.close_idle_files();
    assert_eq!(disk.host_dirs.closed.len(), 1);
    disk.host_dirs.closed.age();
    disk.close_idle_files();
    assert_eq!(disk.host_dirs.closed.len(), 0);
    // The open then asks the host, and finds the file as written.
    let h = disk.open_file(r"C:\LOG.TXT", 0x02, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), b"done");
    disk.close_file(h);
}

/// A file another program changed after the guest closed it isn't opened
/// through the kept handle, and a file made read-only isn't opened for
/// writing through it.
#[test]
fn a_kept_handle_isnt_used_for_a_file_changed_since() {
    let base = scratch("closed_changed");
    let mut disk = DiskController::new(base.clone());
    let h = disk.create_file(r"C:\A.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"guest"), Ok(5));
    disk.close_file(h);
    fs::remove_file(base.join("A.DAT")).unwrap();
    fs::write(base.join("A.DAT"), b"another program").unwrap();
    disk.host_dirs.expire();
    let h = disk.open_file(r"C:\A.DAT", 0x02, PSP).unwrap();
    assert_eq!(disk.read_file(h, 32).unwrap(), b"another program");
    disk.close_file(h);

    let h = disk.open_file(r"C:\A.DAT", 0x02, PSP).unwrap();
    assert_eq!(disk.write_file(h, b"A"), Ok(1));
    disk.close_file(h);
    assert_eq!(disk.host_dirs.closed.len(), 1);
    disk.set_file_attribute(r"C:\A.DAT", 0x01).unwrap();
    assert_eq!(disk.open_file(r"C:\A.DAT", 0x02, PSP), Err(0x05));
    assert_eq!(disk.host_dirs.closed.len(), 0);
    disk.set_file_attribute(r"C:\A.DAT", 0x00).unwrap();
}

/// A file the guest closed and then deletes or renames goes on the host
/// at once, as does its folder: the handle kept is closed first, so the
/// name is free again for the next create.
#[test]
fn a_closed_file_deletes_and_renames_with_its_folder() {
    let base = scratch("closed_delete");
    let mut disk = DiskController::new(base.clone());
    disk.create_directory(r"C:\DIR").unwrap();
    let h = disk.create_file(r"C:\DIR\F.TMP", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"1"), Ok(1));
    disk.close_file(h);
    disk.delete_file(r"C:\DIR\F.TMP").unwrap();
    assert!(!base.join("DIR").join("F.TMP").exists());
    let h = disk.create_file(r"C:\DIR\F.TMP", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"2"), Ok(1));
    disk.close_file(h);
    disk.rename_file(r"C:\DIR\F.TMP", r"C:\DIR\G.TMP").unwrap();
    let h = disk.create_file(r"C:\DIR\F.TMP", PSP).unwrap();
    disk.close_file(h);
    assert_eq!(fs::read(base.join("DIR").join("G.TMP")).unwrap(), b"2");
    disk.delete_file(r"C:\DIR\F.TMP").unwrap();
    disk.delete_file(r"C:\DIR\G.TMP").unwrap();
    disk.remove_directory(r"C:\DIR").unwrap();
    assert!(!base.join("DIR").exists());
    assert_eq!(disk.host_dirs.closed.len(), 0);
}

/// Closing every file, as before a boot or a reload of the shell, closes
/// the handles kept of the files the guest closed too: a booted system
/// writes its disks without the file calls that would close them.
#[test]
fn closing_every_file_closes_the_kept_handles() {
    let base = scratch("closed_all");
    let mut disk = DiskController::new(base.clone());
    let h = disk.create_file(r"C:\KEPT.DAT", PSP).unwrap();
    assert_eq!(disk.write_file(h, b"kept"), Ok(4));
    disk.close_file(h);
    assert_eq!(disk.host_dirs.closed.len(), 1);
    disk.close_all_files();
    assert_eq!(disk.host_dirs.closed.len(), 0);
    assert_eq!(fs::read(base.join("KEPT.DAT")).unwrap(), b"kept");
}

/// On a disk image, a long-name call (a Win32 call) creates, opens,
/// lists, stats, changes and deletes files and directories by their long
/// names, as Windows 9x's VFAT does, and makes names with the long name
/// entries they need. It doesn't cut a name to 8.3. DOS's own calls keep
/// to 8.3 names.
#[test]
fn a_long_name_call_finds_and_makes_long_names_on_a_disk_image() {
    use crate::fat::tests::{dir_by_spec, root_by_spec};
    let base = scratch("image_long_names");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("base.img", 8 << 20, Some("BASE")).unwrap();
    blank.copy_to(&base.join("base.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("base.img"), MountOptions::default(), true)
        .unwrap();
    let volume = disk.fat_volume(DRIVE_D).unwrap();
    let named = |name: &str, long: Option<&str>| (name.to_string(), long.map(str::to_string));

    // A name with spaces isn't an 8.3 name.
    assert_eq!(disk.create_file(r"D:\Saved game.dat", PSP), Err(0x03));
    assert_eq!(disk.create_directory(r"D:\My Saves"), Err(0x03));
    disk.long_name_call(|disk| disk.create_directory(r"D:\My Saves"))
        .unwrap();
    let handle = disk
        .long_name_call(|disk| disk.create_file(r"D:\my saves\Saved game.dat", PSP))
        .unwrap();
    disk.write_file(handle, b"one").unwrap();
    disk.close_file(handle);

    disk.long_name_call(|disk| {
        assert!(disk.is_directory(r"D:\MY SAVES"));
        assert!(disk.exists(r"D:\My Saves\saved GAME.dat"));
        let handle = disk
            .open_file(r"D:\My Saves\saved GAME.dat", 0, PSP)
            .unwrap();
        assert_eq!(disk.read_file(handle, 16).unwrap(), b"one");
        disk.close_file(handle);
        // By the alias too.
        assert!(disk.is_file(r"D:\MYSAVE~1\SAVEDG~1.DAT"));
    });
    let handle = disk.open_file(r"D:\MYSAVE~1\SAVEDG~1.DAT", 0, PSP).unwrap();
    assert_eq!(disk.read_file(handle, 16).unwrap(), b"one");
    disk.close_file(handle);
    assert!(!disk.exists(r"D:\My Saves"));

    // DOS cuts LongFilename.txt to LONGFILE.TXT; a long-name call names
    // another file by it.
    let handle = disk.create_file(r"D:\LONGFILE.TXT", PSP).unwrap();
    disk.close_file(handle);
    assert!(disk.exists(r"D:\LongFilename.txt"));
    assert!(!disk.long_name_call(|disk| disk.exists(r"D:\LongFilename.txt")));
    let handle = disk
        .long_name_call(|disk| disk.create_new_file(r"D:\LongFilename.txt", PSP))
        .unwrap();
    disk.close_file(handle);

    let names = |dir: &str| -> Vec<(String, String)> {
        disk.long_names(dir).unwrap().iter().cloned().collect()
    };
    let pair = |long: &str, short: &str| (long.to_string(), short.to_string());
    assert_eq!(
        names(r"D:\"),
        [
            pair("My Saves", "MYSAVE~1"),
            pair("LONGFILE.TXT", "LONGFILE.TXT"),
            pair("LongFilename.txt", "LONGFI~1.TXT"),
        ]
    );
    assert_eq!(
        names(r"D:\My Saves"),
        [
            pair(".", "."),
            pair("..", ".."),
            pair("Saved game.dat", "SAVEDG~1.DAT")
        ]
    );
    assert_eq!(
        root_by_spec(&volume),
        [
            named("MYSAVE~1", Some("My Saves")),
            named("LONGFILE.TXT", None),
            named("LONGFI~1.TXT", Some("LongFilename.txt")),
        ]
    );
    let saves = volume.find_long(&["My Saves"]).unwrap();
    assert_eq!(
        dir_by_spec(&volume, saves.cluster),
        [
            named(".", None),
            named("..", None),
            named("SAVEDG~1.DAT", Some("Saved game.dat")),
        ]
    );

    let file = r"D:\My Saves\Saved game.dat";
    disk.long_name_call(|disk| {
        disk.set_file_attribute(file, 0x21).unwrap();
        assert_eq!(disk.get_file_attribute(file), Ok(0x21));
        let listed: Vec<String> = disk
            .list_directory(r"D:\My Saves\*.*", 0x16)
            .unwrap()
            .into_iter()
            .map(|e| e.filename)
            .collect();
        assert_eq!(listed, [".", "..", "SAVEDG~1.DAT"]);
        assert!(disk.set_current_directory(r"D:\My Saves"));
    });
    assert_eq!(
        disk.get_current_directory_of(DRIVE_D).as_deref(),
        Some("MYSAVE~1")
    );
    disk.long_name_call(|disk| {
        assert_eq!(disk.delete_file(file), Err(0x05));
        disk.set_file_attribute(file, 0x20).unwrap();
        disk.delete_file(file).unwrap();
        assert_eq!(disk.remove_directory(r"D:\My Saves"), Err(0x10));
        assert!(disk.set_current_directory(r"D:\"));
        disk.remove_directory(r"D:\My Saves").unwrap();
        assert!(!disk.exists(r"D:\My Saves"));
    });

    // A whole-file write, as CopyFileA's, makes a long name, in a folder
    // that is there: it makes none, as on a host folder.
    disk.long_name_call(|disk| {
        let missing = disk.write_whole_file(r"D:\New Folder\Copied file.txt", b"copy", None);
        assert_eq!(missing, Err(0x03));
        assert!(!disk.exists(r"D:\New Folder"));
        disk.create_directory(r"D:\New Folder").unwrap();
        disk.write_whole_file(r"D:\New Folder\Copied file.txt", b"copy", None)
            .unwrap();
        let data = disk.file_data(r"D:\new folder\copied FILE.TXT").unwrap();
        assert_eq!(&*data.read().unwrap(), b"copy");
    });
    let mut root = root_by_spec(&volume);
    root.sort();
    assert_eq!(
        root,
        [
            named("LONGFILE.TXT", None),
            named("LONGFI~1.TXT", Some("LongFilename.txt")),
            named("NEWFOL~1", Some("New Folder")),
        ]
    );
}

#[test]
fn a_missing_c_folder_is_not_made_and_lists_as_path_not_found() {
    let base = scratch("missing_c");
    let missing = base.join("drives").join("c");
    let disk = DiskController::new(missing.clone());
    assert!(!base.join("drives").exists(), "nothing is created");
    assert_eq!(disk.find_directory_entry(r"C:\*.*", 0, 0x16).err(), Some(0x03));
}

/// A host whose folders can't be listed: its root is a folder, and
/// listing any folder is refused, as Windows refuses a folder whose ACL
/// denies the user.
struct Unlistable;

impl hostfs::Backend for Unlistable {
    fn open(&self, _path: &Path, _mode: hostfs::Mode) -> std::io::Result<Box<dyn hostfs::Handle>> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
    fn metadata(&self, _path: &Path) -> std::io::Result<hostfs::Meta> {
        Ok(hostfs::Meta { is_dir: true, len: 0, modified: None, readonly: false })
    }
    fn read_dir(&self, _path: &Path) -> std::io::Result<Vec<hostfs::Listed>> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
    fn create_dir(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
    fn remove_file(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
    fn remove_dir(&self, _path: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
    fn rename(&self, _from: &Path, _to: &Path) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
}

#[test]
fn a_host_folder_that_cannot_be_listed_is_access_denied_with_a_warning() {
    let layer = hostfs::add_layer(std::sync::Arc::new(Unlistable));
    let disk = DiskController::new(layer.root().to_path_buf());
    // A wildcard search and a search for one name both fail, rather than
    // find an empty folder.
    assert_eq!(disk.find_directory_entry(r"C:\*.*", 0, 0x16).err(), Some(0x05));
    assert_eq!(disk.find_directory_entry(r"C:\GAME.EXE", 0, 0x16).err(), Some(0x05));
    let notes = disk.take_listing_notes();
    assert_eq!(notes.len(), 1, "one warning for the folder: {:?}", notes);
    assert!(notes[0].contains("can't be listed"), "{:?}", notes);
    assert!(disk.take_listing_notes().is_empty());
}

/// DOS's opens stop when its table of `FILES` entries is full, and a
/// Win32 open then takes an entry past it, which has no copy in DOS
/// memory to bring up to date.
#[test]
fn a_win32_open_goes_past_dos_s_full_table() {
    let base = scratch("win32_files");
    fs::write(base.join("DATA.BIN"), b"data").unwrap();
    let mut disk = DiskController::new(base);
    for _ in FIRST_FILE..FILES {
        disk.open_file("DATA.BIN", 0x40, PSP).unwrap();
    }
    assert_eq!(disk.open_file("DATA.BIN", 0x40, PSP), Err(0x04));
    disk.take_dirty();
    let sft = disk.win32_open_call(|disk| disk.open_file("DATA.BIN", 0x40, PSP));
    assert_eq!(sft, Ok(FILES));
    disk.seek_file(FILES, 2, 0).unwrap();
    assert_eq!(disk.take_dirty(), (0, 0));
    disk.close_file(FILES);
    assert_eq!(disk.take_dirty(), (0, 0));
    // The call ended, and DOS's opens keep to the table.
    assert_eq!(disk.open_file("DATA.BIN", 0x40, PSP), Err(0x04));
}

/// A save state keeps a Win32 open past DOS's full table: loaded, the
/// file is open again in the same entry.
#[test]
fn a_save_state_keeps_a_win32_open_past_dos_s_table() {
    let base = scratch("win32_files_state");
    fs::write(base.join("DATA.BIN"), b"data").unwrap();
    let mut disk = DiskController::new(base.clone());
    for _ in FIRST_FILE..FILES {
        disk.open_file("DATA.BIN", 0x40, PSP).unwrap();
    }
    let sft = disk.win32_open_call(|disk| disk.open_file("DATA.BIN", 0x40, PSP));
    assert_eq!(sft, Ok(FILES));
    disk.seek_file(FILES, 2, 0).unwrap();
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    let mut loaded = DiskController::new(base);
    let lost = loaded.load_state(&mut crate::savestate::Reader::new(&w.buf)).unwrap();
    assert!(lost.is_empty(), "{:?}", lost);
    assert_eq!(loaded.position(FILES), Some(2));
    assert_eq!(loaded.read_file(FILES, 4).unwrap(), b"ta");
}

/// A host file the guest makes and writes has the machine's time
/// (`hosttime::now`), as a deterministic run fixes it, while it is open
/// and after it is closed, not the host's: the host would stamp it with
/// its own clock, so two runs would see other times (#3206).
#[test]
fn a_written_host_file_has_the_machines_time() {
    use chrono::TimeZone;
    let base = scratch("written_time");
    let mut disk = DiskController::new(base.clone());
    let at = chrono::NaiveDate::from_ymd_opt(2004, 9, 15).unwrap().and_hms_opt(12, 0, 4).unwrap();
    crate::hosttime::fix(Some(at));
    let handle = disk.create_file(r"C:\CACHE.DAT", PSP).unwrap();
    disk.write_file(handle, b"data").unwrap();
    // 12:00:04 on 15 September 2004.
    let dos = (12 << 11 | 2, (2004 - 1980) << 9 | 9 << 5 | 15);
    assert_eq!(disk.file_time(handle), Ok(dos));
    // A search lists it with that time too, before the host file has it.
    let listed = disk.list_directory(r"C:\*.*", 0).unwrap();
    let found = listed.iter().find(|e| e.filename == "CACHE.DAT").unwrap();
    assert_eq!((found.dos_time, found.dos_date), dos);
    disk.close_file(handle);
    crate::hosttime::fix(None);
    let host = fs::metadata(base.join("CACHE.DAT")).unwrap();
    let local = chrono::Local.from_local_datetime(&at).unwrap();
    assert_eq!(host.modified().unwrap(), std::time::SystemTime::from(local));
    #[cfg(any(windows, target_vendor = "apple"))]
    assert_eq!(host.created().unwrap(), std::time::SystemTime::from(local));
}

/// A file written whole with no time given, as an FCB's create or
/// EDIT's save writes it, has the machine's time, as on a disk image,
/// not the host's (#3206).
#[test]
fn a_file_written_whole_has_the_machines_time() {
    use chrono::TimeZone;
    let base = scratch("whole_time");
    let mut disk = DiskController::new(base.clone());
    let at = chrono::NaiveDate::from_ymd_opt(2004, 9, 15).unwrap().and_hms_opt(12, 0, 4).unwrap();
    crate::hosttime::fix(Some(at));
    disk.write_whole_file(r"C:\NOTES.TXT", b"data", None).unwrap();
    crate::hosttime::fix(None);
    let host = fs::metadata(base.join("NOTES.TXT")).unwrap();
    let local = chrono::Local.from_local_datetime(&at).unwrap();
    assert_eq!(host.modified().unwrap(), std::time::SystemTime::from(local));
    #[cfg(any(windows, target_vendor = "apple"))]
    assert_eq!(host.created().unwrap(), std::time::SystemTime::from(local));
}

/// A file a process wrote through an FCB it never closed is stamped with
/// the machine's time as the process ends and DOS closes it.
#[test]
fn an_fcb_file_closed_at_exit_has_the_machines_time() {
    use chrono::TimeZone;
    let base = scratch("fcb_exit_time");
    let mut disk = DiskController::new(base.clone());
    let at = chrono::NaiveDate::from_ymd_opt(2004, 9, 15).unwrap().and_hms_opt(12, 0, 4).unwrap();
    crate::hosttime::fix(Some(at));
    let handle = disk.create_file(r"C:\FCB.DAT", PSP).unwrap();
    disk.set_fcb(handle);
    disk.write_file(handle, b"data").unwrap();
    disk.close_fcb_files(PSP);
    crate::hosttime::fix(None);
    let host = fs::metadata(base.join("FCB.DAT")).unwrap();
    let local = chrono::Local.from_local_datetime(&at).unwrap();
    assert_eq!(host.modified().unwrap(), std::time::SystemTime::from(local));
}

/// A file in a folder mounted as a CD is on the same sectors wherever
/// the folder is on the host: its place, which a CD drive's timing goes
/// by, comes from its path in the folder, and a run's timing doesn't
/// change with the host's path (the determinism tests' folder has the
/// test process's number in it).
#[test]
fn a_folder_cd_puts_its_files_where_their_names_in_it_say() {
    let mut places = Vec::new();
    for folder in ["cd", "a-folder-with-a-longer-name/below/cd"] {
        let base = scratch("cd_place").join(folder);
        fs::create_dir_all(base.join("DATA")).unwrap();
        fs::write(base.join("DATA").join("BIG.DAT"), [7; 9000]).unwrap();
        fs::write(base.join("DATA").join("OTHER.DAT"), [7; 9000]).unwrap();
        let mut disk = DiskController::new(scratch("cd_place_c"));
        disk.mount(3, &base, cdrom(), false).unwrap();
        let by_path = disk.cd_file_sectors(r"D:\DATA\BIG.DAT", 4096, 4096);
        let h = disk.open_file(r"D:\DATA\BIG.DAT", 0, PSP).unwrap();
        assert_eq!(disk.cd_open_sectors(h, 4096, 4096), by_path, "{}", folder);
        let other = disk.cd_file_sectors(r"D:\DATA\OTHER.DAT", 4096, 4096);
        places.push((by_path.expect("on the disc"), other.expect("on the disc")));
    }
    assert_eq!(places[0], places[1]);
    // Each file has a place of its own: FNV-1a of the path in the folder.
    let fnv = |name: &[u8]| (super::drives::fnv1a(name) % 330_000) as i64;
    assert_eq!(places[0].0, (fnv(b"DATA\\BIG.DAT") + 2, 2), "bytes 4096 to 8191: sectors 2 and 3");
    assert_eq!(places[0].1, (fnv(b"DATA\\OTHER.DAT") + 2, 2));
    assert_ne!(places[0].0, places[0].1);
    assert_eq!(super::drives::fnv1a(b"a"), 0xAF63_DC4C_8601_EC8C, "FNV-1a's own test vector");
}

#[test]
fn remove_directory_for_win32_keeps_empty_host_root_and_clears_other_drive_cwd() {
    let base_c = scratch("rmdir_win32_c");
    let base_d = scratch("rmdir_win32_d");
    fs::create_dir_all(base_c.join("SUBC")).unwrap();
    let mut disk = DiskController::new(base_c.clone());
    disk.mount(3, &base_d, MountOptions::default(), false).unwrap();

    // Removing an empty host drive's root must fail with access denied
    // instead of deleting the mount directory on the host.
    assert_eq!(disk.remove_directory_for_win32("D:\\"), Err(0x05));
    assert!(base_d.exists());

    // DOS remove_directory still enforces per-drive current directories.
    assert!(disk.set_current_directory("C:\\SUBC"));
    disk.set_current_drive(3);
    assert_eq!(disk.remove_directory("C:\\SUBC"), Err(0x10));

    // Win32's path removes it once D: is current and clears C:'s stale dir.
    assert_eq!(disk.remove_directory_for_win32("C:\\SUBC"), Ok(Some(DRIVE_C)));
    assert!(!base_c.join("SUBC").exists());
    assert_eq!(disk.get_current_directory_of(DRIVE_C).as_deref(), Some(""));

    // Removing an ancestor of a deleted child clears the stale subtree too.
    fs::create_dir_all(base_c.join("PAR/CHD")).unwrap();
    assert!(disk.set_current_directory("C:\\PAR\\CHD"));
    disk.set_current_drive(3);
    assert_eq!(disk.remove_directory_for_win32("C:\\PAR\\CHD"), Ok(Some(DRIVE_C)));
    // Simulate C:'s dir still pointing under PAR when PAR is removed.
    assert!(disk.set_current_directory("C:\\PAR"));
    fs::create_dir_all(base_c.join("PAR/SUB")).unwrap();
    assert!(disk.set_current_directory("C:\\PAR\\SUB"));
    fs::remove_dir(base_c.join("PAR/SUB")).unwrap();
    assert_eq!(disk.remove_directory_for_win32("C:\\PAR"), Ok(Some(DRIVE_C)));
    assert_eq!(disk.get_current_directory_of(DRIVE_C).as_deref(), Some(""));

    // Non-ASCII multi-byte UTF-8 current_dir straddling dos_form.len() must not panic.
    fs::create_dir_all(base_c.join("A")).unwrap();
    fs::create_dir_all(base_c.join("Ä/SUB")).unwrap();
    assert!(disk.set_current_directory("C:\\Ä\\SUB"));
    disk.set_current_drive(3);
    assert_eq!(disk.remove_directory_for_win32("C:\\A"), Ok(None));
    assert!(!base_c.join("A").exists());
}

#[test]
fn remove_directory_for_win32_works_on_fat_image_long_names() {
    let base = scratch("rmdir_win32_fat");
    fs::create_dir_all(base.join("c")).unwrap();
    let blank = DiskImage::blank_hard_disk("fat.img", 8 << 20, Some("FAT")).unwrap();
    blank.copy_to(&base.join("fat.img")).unwrap();
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("fat.img"), MountOptions::default(), true)
        .unwrap();
    disk.long_name_call(|d| d.create_directory(r"D:\My Folder"))
        .unwrap();
    disk.long_name_call(|d| assert!(d.set_current_directory(r"D:\My Folder")));
    disk.set_current_drive(DRIVE_C);

    // Works directly without an outer long_name_call and clears D:'s dir.
    assert_eq!(disk.remove_directory_for_win32(r"D:\My Folder"), Ok(Some(DRIVE_D)));
    assert!(!disk.long_name_call(|d| d.exists(r"D:\My Folder")));
    assert_eq!(disk.get_current_directory_of(DRIVE_D).as_deref(), Some(""));
    assert_eq!(disk.remove_directory_for_win32(r"D:\"), Err(0x05));
}

/// A drive of fetched files (the browser version's server directories)
/// lists each file with the size and date it was given, without fetching
/// it, fetches it once when it is first opened, and gives the handle its
/// date. A fetch that fails leaves the file unopened, and is tried again.
#[test]
fn fetched_files_are_fetched_when_first_opened() {
    use crate::memfs::{Fetch, Fetched, MemFs, Node};
    let fetches = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let fail = Rc::new(Cell::new(true));
    let fetch: Fetch = {
        let (fetches, fail) = (fetches.clone(), fail.clone());
        Rc::new(move |key: &str| {
            fetches.borrow_mut().push(key.to_string());
            (!fail.get()).then(|| format!("contents of {key}").into_bytes())
        })
    };
    let mut files = MemFs::new();
    let (time, date) = (0x7000, 0x1AAC);
    let key = "Saves/Game One.sav";
    files.insert_node(
        r"SAVES\GAMEON~1.SAV",
        Node::Fetched(Rc::new(Fetched::new(key, 23, time, date, fetch))),
    );
    files.set_long_name(r"SAVES\GAMEON~1.SAV", "Game One.sav");
    let mut disk = DiskController::new(scratch("fetched_files"));
    disk.mount_memory(3, files, "PQ3").unwrap();

    let listed = disk.list_directory(r"D:\SAVES\*.*", 0x16).unwrap();
    let file = listed
        .iter()
        .find(|e| e.filename == "GAMEON~1.SAV")
        .unwrap();
    assert_eq!((file.size, file.dos_time, file.dos_date), (23, time, date));
    assert!(
        fetches.borrow().is_empty(),
        "listing fetched {:?}",
        fetches.borrow()
    );

    assert_eq!(disk.open_file(r"D:\SAVES\GAMEON~1.SAV", 0, PSP), Err(0x02));
    fail.set(false);
    let h = disk.open_file(r"D:\SAVES\GAMEON~1.SAV", 0, PSP).unwrap();
    assert_eq!(
        disk.read_file(h, 64).unwrap(),
        b"contents of Saves/Game One.sav"
    );
    assert_eq!(disk.file_time(h), Ok((time, date)));
    assert!(disk.close_file(h));
    let h = disk.open_file(r"D:\SAVES\GAMEON~1.SAV", 0, PSP).unwrap();
    assert_eq!(disk.read_file(h, 8).unwrap(), b"contents");
    assert_eq!(
        *fetches.borrow(),
        [key, key],
        "fetched again after it was fetched"
    );
    // Read-only, as the other drives held in memory are.
    assert_eq!(disk.open_file(r"D:\SAVES\GAMEON~1.SAV", 1, PSP), Err(0x05));
}

/// Where C: is the program's own folder, as after a double click on it, a
/// program can read rust-dos's files there and can't change them in any
/// way, through an overlay's upper folder neither.
#[test]
fn programs_cannot_change_rust_doss_own_files() {
    let base = scratch("own_files");
    let app = base.join("app");
    fs::create_dir_all(app.join("SUB")).unwrap();
    fs::write(app.join("RUST-DOS.EXE"), b"program").unwrap();
    fs::write(app.join("MUNT.DLL"), b"library").unwrap();
    fs::write(app.join("OTHER.TXT"), b"other").unwrap();
    let configs = [app.join("rust-dos.conf")];
    let games = [app.join("games")];
    let states = [app.join("STATES"), app.join("folders")];
    fs::create_dir_all(app.join("STATES/dos")).unwrap();
    fs::create_dir_all(app.join("STATES/empty")).unwrap();
    fs::write(app.join("STATES/dos/slot1.state"), b"state").unwrap();
    crate::own_files::with_protected(&app.join("RUST-DOS.EXE"), &configs, &games, &states, || {
        let mut disk = DiskController::new(base.clone());
        for name in ["C:\\APP\\RUST-DOS.EXE", "C:\\APP\\MUNT.DLL"] {
            assert_eq!(disk.create_file(name, PSP), Err(0x05), "{name}");
            assert_eq!(disk.open_file(name, 1, PSP), Err(0x05), "{name}");
            assert_eq!(disk.delete_file(name), Err(0x05), "{name}");
            assert_eq!(disk.rename_file(name, "C:\\APP\\X.BIN"), Err(0x05), "{name}");
            assert_eq!(disk.rename_file("C:\\APP\\OTHER.TXT", name), Err(0x05), "{name}");
            assert_eq!(disk.write_whole_file(name, b"x", None), Err(0x05), "{name}");
            // To read, or to read and write as programs do that only read.
            for mode in [0, 2] {
                let file = disk.open_file(name, mode, PSP).unwrap();
                assert!(disk.close_file(file));
            }
        }
        // Ones that aren't there yet, and the folder.
        assert_eq!(disk.create_file("C:\\APP\\NEW.DLL", PSP), Err(0x05));
        assert_eq!(disk.rename_file("C:\\APP\\OTHER.TXT", "C:\\APP\\NEW.DLL"), Err(0x05));
        assert_eq!(disk.rename_file("C:\\APP", "C:\\OLD"), Err(0x05));
        assert_eq!(disk.rename_file("C:\\APP\\SUB", "C:\\APP\\GAMES"), Err(0x05));
        disk.long_name_call(|disk| {
            assert_eq!(disk.create_file("C:\\APP\\rust-dos.conf", PSP), Err(0x05));
        });
        // The rest of the folder is the program's to use.
        let file = disk.create_file("C:\\APP\\SAVE.DAT", PSP).unwrap();
        assert!(disk.close_file(file));
        disk.create_directory("C:\\APP\\GAMES").unwrap();
        // A state names the drives that loading it mounts: it is there to
        // read, and nothing goes in or takes the folders' names.
        disk.long_name_call(|disk| {
            let state = "C:\\APP\\STATES\\DOS\\slot1.state";
            let file = disk.open_file(state, 0, PSP).unwrap();
            assert!(disk.close_file(file));
            assert_eq!(disk.open_file(state, 1, PSP), Err(0x05));
            assert_eq!(disk.write_whole_file(state, b"x", None), Err(0x05));
            assert_eq!(disk.delete_file(state), Err(0x05));
            assert_eq!(disk.rename_file(state, "C:\\APP\\X.BIN"), Err(0x05));
            assert_eq!(disk.rename_file("C:\\APP\\SAVE.DAT", state), Err(0x05));
            assert_eq!(disk.create_file("C:\\APP\\STATES\\DOS\\slot2.state", PSP), Err(0x05));
        });
        assert_eq!(disk.rename_file("C:\\APP\\STATES\\DOS", "C:\\APP\\OLD"), Err(0x05));
        assert_eq!(disk.rename_file("C:\\APP\\SUB", "C:\\APP\\STATES\\KEEN"), Err(0x05));
        assert_eq!(disk.rename_file("C:\\APP\\SUB", "C:\\APP\\FOLDERS"), Err(0x05));
        assert!(disk.create_directory("C:\\APP\\STATES\\KEEN").is_err());
        assert!(disk.create_directory("C:\\APP\\FOLDERS").is_err());
        assert_eq!(disk.remove_directory("C:\\APP\\STATES\\EMPTY"), Err(0x05));

        // But no game's profile, a new one or a line more in one there is.
        let profile = "C:\\APP\\GAMES\\game.conf";
        fs::write(base.join("app/GAMES/game.conf"), b"[game]\n").unwrap();
        disk.long_name_call(|disk| {
            assert_eq!(disk.create_file("C:\\APP\\GAMES\\new.conf", PSP), Err(0x05));
            assert_eq!(disk.open_file(profile, 1, PSP), Err(0x05));
            assert_eq!(disk.write_whole_file(profile, b"x", None), Err(0x05));
            assert_eq!(disk.delete_file(profile), Err(0x05));
        });
        disk.delete_file("C:\\APP\\OTHER.TXT").unwrap();

        // Through a drive whose changes go to the folder.
        let options = MountOptions { overlay: Some(app.clone()), ..MountOptions::default() };
        disk.mount(4, &app.join("SUB"), options, false).unwrap();
        assert!(disk.create_file("E:\\NEW.DLL", PSP).is_err());
        let file = disk.create_file("E:\\NEW.TXT", PSP).unwrap();
        assert!(disk.close_file(file));
        // And as a disk of raw sectors.
        let options = MountOptions { kind: DriveKind::Floppy, ..MountOptions::default() };
        let refused = disk.mount(0, &app.join("MUNT.DLL"), options, false).unwrap_err();
        assert!(refused.contains("own files"), "{refused}");
    });
    assert_eq!(fs::read(app.join("RUST-DOS.EXE")).unwrap(), b"program");
    assert_eq!(fs::read(app.join("MUNT.DLL")).unwrap(), b"library");
    assert_eq!(fs::read(app.join("STATES/dos/slot1.state")).unwrap(), b"state");
    assert!(!app.join("NEW.DLL").exists() && !app.join("rust-dos.conf").exists());
}

/// While a link isn't followed, a program still makes files with a `~` in
/// their names, as Word does. The log names the link once, for a drive
/// with an overlay too.
#[test]
fn a_hidden_link_hides_nothing_else() {
    let base = scratch("hidden_link");
    for folder in ["c/DOCS", "outside"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    if !link_folder(&base.join("outside"), &base.join("c/LINK")) {
        return;
    }
    for overlay in [None, Some(base.join("upper"))] {
        let mut disk = DiskController::new(base.join("c"));
        let options = MountOptions { overlay, ..MountOptions::default() };
        disk.mount(DRIVE_C, &base.join("c"), options.clone(), true).unwrap();
        assert!(disk.open_file("C:\\LINK\\A.TXT", 0, PSP).is_err());
        let file = disk.create_file("C:\\DOCS\\~WRL0001.TMP", PSP).unwrap();
        assert!(disk.close_file(file));
        let notes = disk.take_listing_notes();
        let named = notes.iter().filter(|note| note.contains("LINK leads outside")).count();
        assert_eq!(named, 1, "{options:?}: {notes:?}");
    }
}

/// A link in a folder that the machine writes doesn't make one writable
/// that it only reads, and one in the folder of a drive's changes, which
/// can come with a game, leads nowhere else either.
#[test]
fn a_link_gives_no_more_rights() {
    let base = scratch("link_rights");
    for folder in ["c/EMPTY", "c/UP", "music", "docs"] {
        fs::create_dir_all(base.join(folder)).unwrap();
        fs::write(base.join(folder).join("A.TXT"), folder).unwrap();
    }
    let linked = link_folder(&base.join("music"), &base.join("c/MUSIC"))
        && link_folder(&base.join("docs"), &base.join("c/UP/DOCS"));
    if !linked {
        return;
    }
    let mut disk = DiskController::new(base.join("c"));
    let read_only = MountOptions { read_only: true, ..MountOptions::default() };
    disk.mount(12, &base.join("music"), read_only, false).unwrap();
    assert!(disk.open_file("M:\\A.TXT", 0, PSP).is_ok());
    assert!(disk.open_file("C:\\MUSIC\\A.TXT", 0, PSP).is_err());
    assert!(disk.delete_file("C:\\MUSIC\\A.TXT").is_err());

    let options = MountOptions { overlay: Some(base.join("c/UP")), ..MountOptions::default() };
    let empty = base.join("c/EMPTY");
    let options = disk.guard.check_mount(4, &empty, options).unwrap();
    disk.mount(4, &empty, options, false).unwrap();
    assert!(disk.open_file("E:\\DOCS\\A.TXT", 0, PSP).is_err());
    assert!(disk.create_file("E:\\DOCS\\NEW.TXT", PSP).is_err());
    assert_eq!(fs::read_dir(base.join("docs")).unwrap().count(), 1);
}

/// The drive's own view of its folder (`layerN:/`), named before the
/// folder was listed, shows no link that isn't followed.
#[test]
fn a_drives_view_is_listed_before_it_is_mounted() {
    let base = scratch("view_link");
    fs::create_dir_all(base.join("c/SUB")).unwrap();
    fs::create_dir_all(base.join("outside")).unwrap();
    if !link_folder(&base.join("outside"), &base.join("c/SUB/LINK")) {
        return;
    }
    let mut disk = DiskController::new(base.join("c"));
    let options = MountOptions { overlay: Some(base.join("up")), ..MountOptions::default() };
    disk.mount(DRIVE_C, &base.join("c"), options, true).unwrap();
    let view = disk.host_root(DRIVE_C).unwrap().join("SUB").join("LINK");
    let checked = disk.guard.check_mount(4, &view, MountOptions::default());
    assert!(checked.is_err() || disk.mount(4, &view, checked.unwrap(), false).is_err());
}

/// A game's drives aren't the machine's any more once another's are, and
/// what a link led to goes with them.
#[test]
fn a_link_to_a_drive_that_is_forgotten_is_hidden() {
    let base = scratch("forgotten_link");
    for folder in ["c", "letters"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    fs::write(base.join("letters/A.TXT"), "a").unwrap();
    if !link_folder(&base.join("letters"), &base.join("c/LETTERS")) {
        return;
    }
    let mut disk = DiskController::new(base.join("c"));
    disk.mount(3, &base.join("letters"), MountOptions::default(), false).unwrap();
    assert!(disk.open_file("C:\\LETTERS\\A.TXT", 0, PSP).is_ok());
    disk.unmount(3).unwrap();
    assert!(disk.open_file("C:\\LETTERS\\A.TXT", 0, PSP).is_ok());
    disk.forget_unmounted();
    assert!(disk.open_file("C:\\LETTERS\\A.TXT", 0, PSP).is_err());
}

/// A link in a drive's folder is followed only into what the machine was
/// given: the others aren't there, by any of their names, and nothing is
/// made behind them.
#[test]
fn links_out_of_the_drives_are_not_followed() {
    let base = scratch("links");
    for folder in ["c/GAME", "outside", "given"] {
        fs::create_dir_all(base.join(folder)).unwrap();
        fs::write(base.join(folder).join("A.TXT"), folder).unwrap();
    }
    let link = |to: &str, name: &str| link_folder(&base.join(to), &base.join("c").join(name));
    if !link("outside", "OUTSIDELINK") || !link("given", "GIVEN") || !link("c/GAME", "INSIDE") {
        return;
    }
    let mut disk = DiskController::new(base.join("c"));
    disk.guard.give(&base.join("given"), crate::host_guard::Access::Write);
    let check = |disk: &mut DiskController, drive: &str| {
        let open = |disk: &mut DiskController, name: &str| {
            disk.open_file(&format!("{drive}:\\{name}\\A.TXT"), 0, PSP)
        };
        for name in ["INSIDE", "GIVEN"] {
            let file = open(disk, name).unwrap();
            assert!(disk.close_file(file), "{drive} {name}");
        }
        for name in ["OUTSID~1", "OUTSIDEL", "OUTSIDELINK"] {
            assert!(open(disk, name).is_err(), "{drive} {name}");
            let new = format!("{drive}:\\{name}\\NEW.TXT");
            assert!(disk.create_file(&new, PSP).is_err(), "{drive} {name}");
        }
        disk.long_name_call(|disk| {
            assert!(open(disk, "OUTSIDELINK").is_err(), "{drive}");
            let new = format!("{drive}:\\OUTSIDELINK\\NEW.TXT");
            assert!(disk.create_file(&new, PSP).is_err(), "{drive}");
        });
    };
    check(&mut disk, "C");
    let options = MountOptions { overlay: Some(base.join("upper")), ..MountOptions::default() };
    disk.mount(4, &base.join("c"), options, false).unwrap();
    check(&mut disk, "E");
    assert_eq!(fs::read_dir(base.join("outside")).unwrap().count(), 1);

    // As the player asks.
    disk.guard.set_anywhere(true);
    let mut disk = DiskController::new(base.join("c"));
    disk.guard.set_anywhere(true);
    let file = disk.open_file("C:\\OUTSID~1\\A.TXT", 0, PSP).unwrap();
    assert!(disk.close_file(file));
}

/// A state that isn't the user's own, as the RetroArch core's files can be,
/// mounts what the machine was given and nothing else of the host.
#[test]
fn a_foreign_state_mounts_only_what_the_machine_was_given() {
    let base = scratch("foreign_state");
    for folder in ["c/CD", "other"] {
        fs::create_dir_all(base.join(folder)).unwrap();
    }
    let saved = |folder: &str| {
        let mut disk = DiskController::new(base.join("c"));
        disk.mount(4, &base.join(folder), MountOptions::default(), false).unwrap();
        let mut w = crate::savestate::Writer::new();
        disk.save_state(&mut w);
        w.buf
    };
    let load = |state: &[u8], foreign: bool, given: Option<&str>| {
        let mut disk = DiskController::new(base.join("c"));
        disk.foreign_state = foreign;
        if let Some(folder) = given {
            disk.guard.give(&base.join(folder), crate::host_guard::Access::Write);
        }
        let done = disk.load_state(&mut crate::savestate::Reader::new(state));
        done.map(|_| ()).map_err(|e| (e.to_string(), disk.is_mounted(4)))
    };
    assert_eq!(load(&saved("c/CD"), true, None), Ok(()));
    let other = saved("other");
    let (message, mounted) = load(&other, true, None).unwrap_err();
    assert!(message.contains("mount it in the settings window") && !mounted, "{message}");
    assert_eq!(load(&other, true, Some("other")), Ok(()));
    assert_eq!(load(&other, false, None), Ok(()), "the user's own");

    // One without the `-ro` that the machine has the folder with.
    let mut disk = DiskController::new(base.join("c"));
    let read_only = MountOptions { read_only: true, ..MountOptions::default() };
    disk.mount(4, &base.join("other"), read_only, false).unwrap();
    disk.foreign_state = true;
    disk.load_state(&mut crate::savestate::Reader::new(&other)).unwrap();
    assert!(disk.drive_info(4).unwrap().read_only);
    assert!(disk.guard.check_write(&base.join("other")).is_err());

    // And one whose drive keeps its changes where the machine's own did.
    let mut disk = DiskController::new(base.join("c"));
    let overlay = MountOptions { overlay: Some(base.join("up")), ..MountOptions::default() };
    disk.mount(4, &base.join("other"), overlay, false).unwrap();
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    disk.unmount(4).unwrap();
    disk.foreign_state = true;
    disk.load_state(&mut crate::savestate::Reader::new(&w.buf)).unwrap();
    assert!(disk.is_mounted(4));

    // The same for the disc of a file that is open on one that is no longer
    // in the drive: the file is lost.
    for disc in ["c/ONE.ISO", "other/ONE.ISO"] {
        fs::write(base.join(disc), crate::cdrom::iso9660::primary_iso_disc()).unwrap();
        let mut disk = DiskController::new(base.join("c"));
        disk.mount(3, &base.join(disc), cdrom(), false).unwrap();
        disk.open_file(ON_BOTH_DISCS, 0, PSP).unwrap();
        disk.unmount(3).unwrap();
        let state = state_with_discs(&disk);
        for (foreign, lost) in [(true, disc.starts_with("other")), (false, false)] {
            let mut disk = DiskController::new(base.join("c"));
            disk.foreign_state = foreign;
            let files = load_with_discs(&mut disk, state.clone());
            assert_eq!(!files.is_empty(), lost, "{disc}, foreign: {foreign}");
        }
    }
}

/// Two discs with the same names and label, and other bytes in
/// SETUP.INI (`ON_BOTH_DISCS`): seven of 33 on the first, of 44 on the
/// second.
fn two_discs() -> (Vec<u8>, Vec<u8>) {
    let first = crate::cdrom::iso9660::primary_iso_disc();
    let mut second = first.clone();
    let at = second.windows(7).position(|bytes| bytes == [33; 7]).unwrap();
    second[at..at + 7].fill(44);
    (first, second)
}

const ON_BOTH_DISCS: &str = r"D:\INSTAL~1\SETUP.INI";

/// A state of `disk`, and what the bus's ODSC section keeps (bus/state.rs).
fn state_with_discs(disk: &DiskController) -> (Vec<u8>, Vec<SavedDisc>) {
    let mut w = crate::savestate::Writer::new();
    disk.save_state(&mut w);
    (w.buf, disk.saved_discs())
}

/// Load a state `state_with_discs` made into `disk`: the files it lost.
fn load_with_discs(
    disk: &mut DiskController,
    (state, discs): (Vec<u8>, Vec<SavedDisc>),
) -> Vec<String> {
    disk.discs_from_state = Some(discs);
    disk.load_state(&mut crate::savestate::Reader::new(&state)).unwrap()
}

/// A file open on a CD image reads on when another image is mounted over
/// it, when the drive is unmounted and once its disc is back, as Windows
/// 98 SE's files do after a change and back (fixtures/probe-cd-change).
/// SWAT 3's installer reads its own SETUP.EXE on disc 1 after disc 2 was
/// in. Two discs' files of one name are two files. A state keeps the disc
/// of such a file, and names the file as lost once the image is gone.
#[test]
fn files_open_on_a_cd_image_outlive_a_change_of_the_disc() {
    let base = scratch("cd_change");
    let (first, second) = two_discs();
    let discs = [("one.iso", first), ("two.iso", second)];
    for (name, bytes) in &discs {
        fs::write(base.join(name), bytes).unwrap();
    }
    let put = |disk: &mut DiskController, name: &str| {
        disk.mount(3, &base.join(name), cdrom(), true).unwrap();
    };
    let name = ON_BOTH_DISCS;

    let mut disk = DiskController::new(base.clone());
    put(&mut disk, "one.iso");
    let kept = disk.open_file(name, 0, PSP).unwrap();
    assert!(!disk.disc_out(kept));
    assert_eq!(disk.read_file(kept, 2).unwrap(), [33; 2]);
    put(&mut disk, "two.iso");
    assert_eq!(disk.read_file(kept, 2).unwrap(), [33; 2]);
    let other = disk.open_file(name, 0, PSP).unwrap();
    assert_eq!(disk.read_file(other, 8).unwrap(), [44; 7]);
    assert_ne!(disk.handle_key(kept), disk.handle_key(other));
    assert!(disk.disc_out(kept) && !disk.disc_out(other));
    assert_eq!(disk.handle_attributes(kept), Some(1));
    disk.close_file(other);

    let mut loaded = DiskController::new(base.clone());
    let lost = load_with_discs(&mut loaded, state_with_discs(&disk));
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(loaded.position(kept), Some(4));
    assert_eq!(loaded.read_file(kept, 8).unwrap(), [33; 3]);

    disk.unmount(3).unwrap();
    assert_eq!(disk.read_file(kept, 2).unwrap(), [33; 2]);
    let without = state_with_discs(&disk);
    put(&mut disk, "one.iso");
    assert_eq!(disk.read_file(kept, 8).unwrap(), [33; 1]);
    assert!(state_with_discs(&disk).1.is_empty());
    disk.close_file(kept);

    fs::remove_file(base.join("one.iso")).unwrap();
    let mut loaded = DiskController::new(base.clone());
    let lost = load_with_discs(&mut loaded, without);
    assert_eq!(lost, [name]);
    assert_eq!(loaded.position(kept), None);
}

/// A state finds a disc that was in an archive by its path there: the
/// layer the mount read it through is gone, and may be another archive's
/// in the next run. The disc mounted again from its archive is the one
/// the file is on.
#[test]
fn a_state_finds_an_open_files_disc_in_its_archive() {
    let base = scratch("cd_change_archive");
    let (first, second) = two_discs();
    for (name, bytes) in [("one.zip", &first), ("two.zip", &second)] {
        let zip = crate::archive::zip::tests::zip(&[("GAME.ISO", bytes, false)]);
        fs::write(base.join(name), zip).unwrap();
    }
    let mut disk = DiskController::new(base.clone());
    disk.mount(3, &base.join("one.zip"), cdrom(), true).unwrap();
    let kept = disk.open_file(ON_BOTH_DISCS, 0, PSP).unwrap();
    disk.mount(3, &base.join("two.zip"), cdrom(), true).unwrap();
    assert!(disk.disc_out(kept));

    let mut loaded = DiskController::new(base.clone());
    let lost = load_with_discs(&mut loaded, state_with_discs(&disk));
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(loaded.read_file(kept, 8).unwrap(), [33; 7]);

    disk.mount(3, &base.join("one.zip"), cdrom(), true).unwrap();
    assert!(!disk.disc_out(kept));
    assert!(state_with_discs(&disk).1.is_empty());
}

/// Load a state of `disk` into `loaded`, with the discs that joined its
/// drives, as the bus does (bus/state.rs).
fn load_with_joined(disk: &DiskController, loaded: &mut DiskController) -> Vec<String> {
    let state = state_with_discs(disk);
    loaded.joined_from_state = disk.saved_joined();
    load_with_discs(loaded, state)
}

/// Discs that joined a drive's (`set_images`) leave its mount, which the
/// configuration keeps, as it was, also in a state loaded in another run.
/// The state has the one that is in, a file open on another, and the rest
/// to change to but for those that are gone.
#[test]
fn a_state_keeps_the_discs_that_joined_a_drive() {
    let base = scratch("joined_discs");
    let (first, second) = two_discs();
    for (name, bytes) in [("one.iso", &first), ("two.iso", &second), ("three.iso", &first)] {
        fs::write(base.join(name), bytes).unwrap();
    }
    let discs = ["one.iso", "two.iso", "three.iso"].map(|name| base.join(name));
    let mut disk = DiskController::new(base.clone());
    let opts = MountOptions { label: Some("MINE".into()), ..cdrom() };
    disk.mount(3, &discs[0], opts, true).unwrap();
    let mount = |disk: &DiskController| disk.drive_info(3).unwrap().mount;
    let asked = mount(&disk);
    assert!(disk.saved_joined().is_empty());
    let kept = disk.open_file(ON_BOTH_DISCS, 0, PSP).unwrap();
    disk.set_images(3, &discs).unwrap();
    assert!(!disk.is_list(3));
    disk.select_image(3, 1).unwrap();
    assert_ne!(disk.volume_label(3).as_deref(), Some("MINE"), "the label is disc one's");
    assert_eq!(mount(&disk), asked);

    let mut loaded = DiskController::new(base.clone());
    let lost = load_with_joined(&disk, &mut loaded);
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(loaded.read_file(kept, 8).unwrap(), [33; 7]);
    assert_eq!(loaded.images(3).unwrap().1, 1);
    assert_eq!(loaded.images(3).unwrap().0.len(), 3);
    assert_eq!(mount(&loaded), asked);
    assert!(!loaded.is_list(3));

    // Into the machine that saved it, with another of them in since.
    let state = (state_with_discs(&disk), disk.saved_joined());
    disk.select_image(3, 2).unwrap();
    disk.joined_from_state = state.1;
    load_with_discs(&mut disk, state.0);
    assert_eq!(disk.images(3).unwrap().1, 1);
    assert_eq!(mount(&disk), asked);

    // One that isn't in is gone.
    fs::remove_file(&discs[2]).unwrap();
    let mut loaded = DiskController::new(base.clone());
    load_with_joined(&disk, &mut loaded);
    assert_eq!((loaded.images(3).unwrap().0.len(), loaded.images(3).unwrap().1), (2, 1));
    assert_eq!(mount(&loaded), asked);
}

/// A disc put in a drive that is mounted from an archive is in the state by
/// its own path: the archive's image has one of this run's only.
#[test]
fn a_state_keeps_a_disc_put_in_an_archives_drive() {
    let base = scratch("joined_archive");
    let (first, second) = two_discs();
    let zip = crate::archive::zip::tests::zip(&[("GAME.ISO", &first, false)]);
    fs::write(base.join("one.zip"), zip).unwrap();
    fs::write(base.join("two.iso"), &second).unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.mount(3, &base.join("one.zip"), cdrom(), true).unwrap();
    let asked = disk.drive_info(3).unwrap().mount;
    let own = disk.images(3).unwrap().0[0].clone();
    disk.set_images(3, &[own, base.join("two.iso")]).unwrap();

    for (at, bytes) in [(1, [44; 7]), (0, [33; 7])] {
        disk.select_image(3, at).unwrap();
        let mut loaded = DiskController::new(base.clone());
        load_with_joined(&disk, &mut loaded);
        let file = loaded.open_file(ON_BOTH_DISCS, 0, PSP).unwrap();
        assert_eq!(loaded.read_file(file, 8).unwrap(), bytes);
        assert_eq!(loaded.drive_info(3).unwrap().mount, asked);
        // Both are there to change to, the archive's own among them.
        assert_eq!(loaded.images(3).unwrap().0.len(), 2);
        loaded.select_image(3, 1 - at).unwrap();
        assert!(!loaded.is_list(3));
    }
}

/// Two floppies called alike (`Disk 1/GAME.IMG`, `Disk 2/GAME.IMG`) keep
/// their changes apart in the drive's overlay folder: neither is set aside
/// for the other's when they are changed. The second is in the list that
/// the drive was mounted from, or joined the first.
#[test]
fn floppies_called_alike_keep_their_changes_apart() {
    let base = scratch("joined_alike");
    let images = ["Disk 1", "Disk 2"].map(|folder| base.join(folder).join("GAME.IMG"));
    for (image, byte) in images.iter().zip([1u8, 2]) {
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(image, vec![byte; 368_640]).unwrap();
    }
    for saves in ["list", "joined"].map(|name| base.join(name)) {
        let more_images = if saves.ends_with("list") { vec![images[1].clone()] } else { vec![] };
        let opts =
            MountOptions { overlay: Some(saves.clone()), more_images, ..MountOptions::default() };
        change_between(&base, &images, opts);
        assert!(saves.join("GAME.IMG.rdelta").exists());
        assert!(saves.join("GAME.IMG.2.rdelta").exists());
    }
}

/// Mount the first of `images` with `opts`, write to both, and find both
/// writes again.
fn change_between(base: &Path, images: &[PathBuf], opts: MountOptions) {
    let drive = numbered_drive(0);
    let mut disk = DiskController::new(base.to_path_buf());
    disk.mount(drive, &images[0], opts, false).unwrap();
    disk.set_images(drive, images).unwrap();
    let write = |disk: &DiskController, byte: u8| {
        disk.bios_image(drive).unwrap().write(10, &[byte; 512]).unwrap();
    };
    write(&disk, 0xA1);
    disk.select_image(drive, 1).unwrap();
    write(&disk, 0xA2);
    for (at, byte) in [(0, 0xA1), (1, 0xA2)] {
        disk.select_image(drive, at).unwrap();
        let mut sector = [0u8; 512];
        disk.bios_image(drive).unwrap().read(10, &mut sector).unwrap();
        assert_eq!(sector, [byte; 512]);
    }
}

/// A program can have a file open on the floppy that is no longer in the
/// drive: what it writes there and what goes to the one with the same name
/// that is in now are kept apart, whichever is written first.
#[test]
fn a_file_open_on_a_floppy_keeps_its_changes_from_another_of_that_name() {
    let base = scratch("alike_open");
    let images = ["Disk 1", "Disk 2"].map(|folder| base.join(folder).join("GAME.IMG"));
    let spec = crate::makeimg::ImageSpec {
        preset: crate::makeimg::preset("fd_360kb"),
        ..Default::default()
    };
    let plan = crate::makeimg::plan(&spec).unwrap();
    for image in &images {
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        crate::makeimg::write(image, &plan, false).unwrap();
        let mut disk = DiskController::new(base.clone());
        disk.mount(0, image, MountOptions::default(), false)
            .unwrap();
        let file = disk.create_file("A:\\SAVE.DAT", PSP).unwrap();
        disk.write_file(file, b"none").unwrap();
        disk.close_file(file);
    }
    for (saves, first_is_first) in [("one", true), ("two", false)] {
        let mut disk = DiskController::new(base.clone());
        let overlay = Some(base.join(saves));
        let more_images = vec![images[1].clone()];
        let opts = MountOptions {
            overlay,
            more_images,
            ..MountOptions::default()
        };
        disk.mount(0, &images[0], opts, false).unwrap();
        let on_first = disk.open_file("A:\\SAVE.DAT", 2, PSP).unwrap();
        disk.select_image(0, 1).unwrap();
        let on_second = disk.open_file("A:\\SAVE.DAT", 2, PSP).unwrap();
        let mut writes = [(on_first, b"1st "), (on_second, b"2nd ")];
        if !first_is_first {
            writes.reverse();
        }
        for (file, bytes) in writes {
            assert_eq!(disk.write_file(file, bytes), Ok(4), "{saves}");
            disk.close_file(file);
        }
        for (at, bytes) in [(0, b"1st "), (1, b"2nd ")] {
            disk.select_image(0, at).unwrap();
            assert_eq!(read_all(&mut disk, "A:\\SAVE.DAT"), bytes, "{saves}");
        }
    }
}

/// A file that stays open on a floppy while another is in the drive is on
/// the same disk as the files made there once it is back: what both write
/// is there, in the image and in a delta file.
#[test]
fn a_floppy_that_comes_back_is_the_disk_of_its_open_files() {
    let base = scratch("comes_back");
    let spec = crate::makeimg::ImageSpec {
        preset: crate::makeimg::preset("fd_360kb"),
        ..Default::default()
    };
    let plan = crate::makeimg::plan(&spec).unwrap();
    let images = ["disk1.img", "disk2.img"].map(|name| base.join(name));
    for image in &images {
        crate::makeimg::write(image, &plan, false).unwrap();
    }
    for overlay in [None, Some(base.join("saves"))] {
        let mut disk = DiskController::new(base.clone());
        let opts = MountOptions {
            overlay,
            more_images: vec![images[1].clone()],
            ..MountOptions::default()
        };
        disk.mount(0, &images[0], opts, false).unwrap();
        let first = disk.create_file("A:\\FIRST.DAT", PSP).unwrap();
        assert_eq!(disk.write_file(first, &[1; 1500]), Ok(1500));
        disk.select_image(0, 1).unwrap();
        disk.select_image(0, 0).unwrap();
        let second = disk.create_file("A:\\SECOND.DAT", PSP).unwrap();
        assert_eq!(disk.write_file(second, &[2; 1500]), Ok(1500));
        assert_eq!(disk.write_file(first, &[1; 1500]), Ok(1500));
        disk.close_file(second);
        disk.close_file(first);
        disk.select_image(0, 1).unwrap();
        disk.select_image(0, 0).unwrap();
        assert_eq!(read_all(&mut disk, "A:\\FIRST.DAT"), [1u8; 3000]);
        assert_eq!(read_all(&mut disk, "A:\\SECOND.DAT"), [2u8; 1500]);
    }
}

/// An image in an archive has the name that another on the host has: the
/// changes of that one aren't set aside for it.
#[test]
fn an_archives_floppy_leaves_the_changes_of_one_called_alike() {
    let base = scratch("alike_archive");
    let image = base.join("GAME.IMG");
    fs::write(&image, vec![1; 368_640]).unwrap();
    let inside = vec![2; 368_640];
    let zip = crate::archive::zip::tests::zip(&[("GAME.IMG", &inside, true)]);
    fs::write(base.join("game.zip"), zip).unwrap();
    let drive = numbered_drive(0);
    let opts = MountOptions {
        overlay: Some(base.join("saves")),
        ..MountOptions::default()
    };
    let mounted = |path: &Path| {
        let mut disk = DiskController::new(base.clone());
        disk.mount(drive, path, opts.clone(), false).unwrap();
        disk
    };
    let sector = |disk: &DiskController| {
        let mut sector = [0u8; 512];
        disk.bios_image(drive)
            .unwrap()
            .read(10, &mut sector)
            .unwrap();
        sector[0]
    };
    let write = |disk: &DiskController, byte: u8| {
        disk.bios_image(drive)
            .unwrap()
            .write(10, &[byte; 512])
            .unwrap();
    };
    write(&mounted(&image), 0xA1);
    let archive = mounted(&base.join("game.zip"));
    assert_eq!(sector(&archive), 2);
    write(&archive, 0xA2);
    drop(archive);
    assert_eq!(sector(&mounted(&image)), 0xA1);
    assert_eq!(sector(&mounted(&base.join("game.zip"))), 0xA2);
    assert_eq!(fs::read_dir(base.join("saves")).unwrap().count(), 2);
}

/// Before each had a file of its own, the changes of two floppies called
/// alike went to one: it is that of the disk written last, and the other's
/// was set aside, or both were. Each finds its own again, whichever goes in
/// first, and one whose file is deleted then starts again.
#[test]
fn changes_of_floppies_called_alike_are_still_found() {
    use crate::diskdelta::Delta;
    let base = scratch("alike_before");
    let images = ["Disk 1", "Disk 2"].map(|folder| base.join(folder).join("GAME.IMG"));
    for (image, byte) in images.iter().zip([1u8, 2]) {
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(image, vec![byte; 368_640]).unwrap();
    }
    let drive = numbered_drive(0);
    let cases = [([0, 1], false), ([1, 0], false), ([0, 1], true), ([1, 0], true)];
    for (n, (order, both)) in cases.into_iter().enumerate() {
        let saves = base.join(n.to_string());
        let plain = saves.join("GAME.IMG.rdelta");
        let write = |image: &PathBuf, byte: u8| {
            let delta = Delta::open(&hostfs::canonicalize(image).unwrap(), &plain, false).unwrap();
            delta.write_at(5120, &[byte; 512]).unwrap();
        };
        write(&images[0], 0xA1);
        // This sets the first's aside.
        write(&images[1], 0xA2);
        if both {
            let first = hostfs::canonicalize(&images[0]).unwrap();
            Delta::open(&first, &plain, false).unwrap();
            assert!(!plain.exists());
        }
        assert_eq!(fs::read_dir(&saves).unwrap().count(), 2);
        // Each alone, as a player mounts them in two runs.
        let read = |at: usize| {
            let mut disk = DiskController::new(base.clone());
            let opts = MountOptions { overlay: Some(saves.clone()), ..MountOptions::default() };
            disk.mount(drive, &images[at], opts, false).unwrap();
            let mut sector = [0u8; 512];
            disk.bios_image(drive).unwrap().read(10, &mut sector).unwrap();
            assert!(sector.iter().all(|&byte| byte == sector[0]));
            sector[0]
        };
        for at in order {
            assert_eq!(read(at), [0xA1, 0xA2][at]);
        }
        assert_eq!(fs::read_dir(&saves).unwrap().count(), 2);
        assert!(plain.exists() && saves.join("GAME.IMG.2.rdelta").exists());
        fs::remove_file(&plain).unwrap();
        fs::remove_file(saves.join("GAME.IMG.2.rdelta")).unwrap();
        assert_eq!(order.map(read), order.map(|at| at as u8 + 1));
    }
}

/// Whether a drive boots is told and saved with its mount, also once other
/// images joined its own.
#[test]
fn a_drive_that_discs_joined_can_be_made_the_one_that_boots() {
    let base = scratch("joined_boot");
    let (first, second) = two_discs();
    fs::write(base.join("one.iso"), &first).unwrap();
    fs::write(base.join("two.iso"), &second).unwrap();
    let mut disk = DiskController::new(base.clone());
    disk.mount(3, &base.join("one.iso"), cdrom(), true).unwrap();
    disk.set_images(3, &["one.iso", "two.iso"].map(|name| base.join(name))).unwrap();
    for boots in [true, false] {
        disk.set_boots(3, boots);
        assert_eq!(disk.drive_info(3).unwrap().mount.unwrap().opts.boot, boots);
    }
}

/// A state loaded into the machine that saved it takes the disc from the
/// file the machine has open there, without reading the image again: one
/// held in memory has no path to read it from.
#[test]
fn a_state_takes_an_open_files_disc_from_the_machine() {
    let base = scratch("cd_change_memory");
    let (first, second) = two_discs();
    let mut disk = DiskController::new(base.clone());
    disk.mount_memory_image(3, "ONE.ISO", first.into(), cdrom()).unwrap();
    let kept = disk.open_file(ON_BOTH_DISCS, 0, PSP).unwrap();
    assert_eq!(disk.read_file(kept, 2).unwrap(), [33; 2]);
    disk.mount_memory_image(3, "TWO.ISO", second.into(), cdrom()).unwrap();
    let state = state_with_discs(&disk);
    assert_eq!(disk.read_file(kept, 8).unwrap(), [33; 5]);

    let (bytes, discs) = &state;
    let lost = load_with_discs(&mut disk, (bytes.clone(), discs.clone()));
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(disk.position(kept), Some(2));
    assert_eq!(disk.read_file(kept, 8).unwrap(), [33; 5]);

    // A load that failed after it closed the file: `savestate::load` goes
    // back with what was open before.
    let held = disk.files_on_discs();
    disk.close_file(kept);
    disk.held_discs = held;
    let lost = load_with_discs(&mut disk, state);
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(disk.read_file(kept, 8).unwrap(), [33; 5]);
}
