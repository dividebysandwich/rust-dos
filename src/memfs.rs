//! Read-only directory trees held in memory, for the drives that have no
//! host directory behind them: Z:, the built-in Ultrasound drive, and CD
//! images, whose trees point at the files' sectors on the disc.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

/// The contents of a file: built into the program, or made at startup.
pub type Bytes = Cow<'static, [u8]>;

/// A file of the tree.
#[derive(Clone, Debug)]
pub enum Node {
    /// Contents held in memory.
    Bytes(Bytes),
    /// A file on the CD image of the drive.
    Extent(crate::cdrom::Extent),
    /// A file whose contents are fetched when it is first read.
    Fetched(Rc<Fetched>),
}

impl Node {
    /// Length in bytes.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> u64 {
        match self {
            Node::Bytes(data) => data.len() as u64,
            Node::Extent(extent) => extent.size as u64,
            Node::Fetched(file) => file.len(),
        }
    }
}

/// Fetches a file's contents by its key, or None if it can't.
pub type Fetch = Rc<dyn Fn(&str) -> Option<Vec<u8>>>;

/// A file whose contents come from elsewhere the first time it is read,
/// and stay in memory from then on: the browser version's server
/// directories, whose files are downloaded as programs open them. Its
/// size and DOS time and date are known before that, so listings don't
/// fetch it.
pub struct Fetched {
    size: u64,
    pub time: u16,
    pub date: u16,
    /// What `fetch` is asked for: the file's path on the server.
    key: String,
    fetch: Fetch,
    data: OnceCell<Bytes>,
}

impl Fetched {
    pub fn new(key: &str, size: u64, time: u16, date: u16, fetch: Fetch) -> Self {
        Fetched {
            size,
            time,
            date,
            key: key.to_string(),
            fetch,
            data: OnceCell::new(),
        }
    }

    /// The contents, fetched now if they haven't been. A fetch that fails
    /// is tried again at the next read.
    ///
    /// The contents are leaked, to stay in memory as long as the program
    /// runs, so that each open handle shares them: with `Bytes::Owned`,
    /// each read of the contents would copy the whole file. Their memory
    /// isn't given back when the drive is unmounted, which the browser
    /// version does only when the user ejects it.
    pub fn data(&self) -> Option<Bytes> {
        if let Some(data) = self.data.get() {
            return Some(data.clone());
        }
        let fetched = (self.fetch)(&self.key)?;
        let data: &'static [u8] = Box::leak(fetched.into_boxed_slice());
        Some(self.data.get_or_init(|| Bytes::Borrowed(data)).clone())
    }

    /// The contents, if they were fetched already.
    pub fn fetched(&self) -> Option<&[u8]> {
        self.data.get().map(|data| &data[..])
    }

    /// The size the fetched contents have, or before then the size the
    /// file was listed with.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> u64 {
        self.data.get().map_or(self.size, |data| data.len() as u64)
    }

    pub fn key(&self) -> &str {
        &self.key
    }
}

impl std::fmt::Debug for Fetched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Fetched({}, {} bytes)", self.key, self.size)
    }
}

/// Paths are upper case, relative to the root and without a leading
/// backslash ("ULTRASND\MIDI\ACPIANO.PAT"); the root itself is "".
#[derive(Clone, Debug, Default)]
pub struct MemFs {
    files: BTreeMap<String, Node>,
    /// Every directory but the root, with its record on the CD if it has
    /// one (its date and hidden flag); the others show the drive's
    /// default date.
    dirs: BTreeMap<String, Option<crate::cdrom::Extent>>,
    /// The root directory's record on the CD.
    root: Option<crate::cdrom::Extent>,
    /// The long names of the entries that have one, by their paths: a
    /// CD's Joliet names, which Windows shows.
    long: BTreeMap<String, String>,
}

impl MemFs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a file, and the directories on its way.
    pub fn insert(&mut self, path: &str, data: impl Into<Bytes>) {
        self.insert_node(path, Node::Bytes(data.into()));
    }

    /// Add a file of either kind, and the directories on its way.
    pub fn insert_node(&mut self, path: &str, node: Node) {
        let path = path.trim_start_matches('\\').to_ascii_uppercase();
        self.insert_parents(&path);
        self.files.insert(path, node);
    }

    /// Take a file out; its directories stay.
    pub fn remove(&mut self, path: &str) {
        let path = path.trim_start_matches('\\').to_ascii_uppercase();
        self.files.remove(&path);
        self.long.remove(&path);
    }

    /// Add a directory, which may stay empty.
    pub fn insert_dir(&mut self, path: &str) {
        self.insert_dir_with(path, None);
    }

    /// Add a directory with its record on the CD, which gives it the date
    /// and hidden flag it shows in listings. "" sets the root's record.
    pub fn insert_dir_record(&mut self, path: &str, record: crate::cdrom::Extent) {
        self.insert_dir_with(path, Some(record));
    }

    fn insert_dir_with(&mut self, path: &str, record: Option<crate::cdrom::Extent>) {
        let path = path.trim_start_matches('\\').to_ascii_uppercase();
        self.insert_parents(&path);
        if path.is_empty() {
            self.root = record.or(self.root);
        } else {
            let known = self.dirs.entry(path).or_default();
            *known = record.or(*known);
        }
    }

    /// The CD record `insert_dir_record` gave the directory at `path` ("" for
    /// the root).
    pub fn dir_record(&self, path: &str) -> Option<crate::cdrom::Extent> {
        if path.is_empty() {
            self.root
        } else {
            self.dirs.get(path).copied().flatten()
        }
    }

    /// Give the file or directory at `path` the long name `name`, which
    /// Windows programs see it by besides its DOS name.
    pub fn set_long_name(&mut self, path: &str, name: &str) {
        let path = path.trim_start_matches('\\').to_ascii_uppercase();
        self.long.insert(path, name.to_string());
    }

    /// The long name of the file or directory at `path`, if it has one.
    pub fn long_name(&self, path: &str) -> Option<&str> {
        self.long.get(path).map(String::as_str)
    }

    /// What directory `dir` holds, as (long name, DOS name): an entry
    /// without a long name has its DOS name for both.
    pub fn long_names(&self, dir: &str) -> Vec<(String, String)> {
        self.list(dir)
            .into_iter()
            .map(|(name, _)| {
                let long = self.long_name(&Self::join(dir, name)).unwrap_or(name);
                (long.to_string(), name.to_string())
            })
            .collect()
    }

    /// The path in DOS names, as the tree keeps it, of the path whose
    /// components are `components`: each one the DOS name of an entry in
    /// any case, or its long name in any case. A component that names
    /// nothing is kept uppercased, so that a path that isn't there stays
    /// one.
    pub fn resolve(&self, components: &[&str]) -> String {
        self.resolve_cut(components, false)
    }

    /// `resolve`, and with `cut`, a component that names nothing is
    /// looked for again cut to 8.3, as DOS's calls name a file: DOS cuts
    /// "MM_SLIDER.GXA" to MM_SLIDE.GXA (`fat::canonical_name`).
    pub fn resolve_cut(&self, components: &[&str], cut: bool) -> String {
        self.resolve_names(components, cut, true)
    }

    /// Resolve an ordinary DOS path without consulting the long names.
    pub(crate) fn resolve_short(&self, components: &[&str]) -> String {
        self.resolve_names(components, true, false)
    }

    fn resolve_names(&self, components: &[&str], cut: bool, use_long: bool) -> String {
        let mut path = String::new();
        for component in components {
            let upper = Self::join(&path, &component.to_ascii_uppercase());
            let known = |p: &String| self.files.contains_key(p) || self.is_dir(p);
            let long = || {
                if !use_long || self.long.is_empty() {
                    None
                } else {
                    self.find_long(&path, component)
                }
            };
            let short = || {
                if !cut {
                    return None;
                }
                let name = crate::fat::canonical_name(component)?;
                Some(Self::join(&path, &name)).filter(|p| *p != upper && known(p))
            };
            path = if known(&upper) {
                upper
            } else {
                long().or_else(short).unwrap_or(upper)
            };
        }
        path
    }

    /// The path of the entry of the directory `dir` whose long name is
    /// `name` in any case.
    fn find_long(&self, dir: &str, name: &str) -> Option<String> {
        let lower = name.to_lowercase();
        let same = |path: &String| {
            self.long_name(path)
                .is_some_and(|l| l.to_lowercase() == lower)
        };
        self.list(dir)
            .into_iter()
            .map(|(child, _)| Self::join(dir, child))
            .find(same)
    }

    /// The entries of the directory `dir` that `resolve` finds by their
    /// long names, as (DOS name, long name): of the entries whose long
    /// names are the same but for case, the first, as `find_long` takes
    /// it, where that long name is no entry's DOS name in any case. One
    /// pass, for a directory of thousands of entries.
    pub fn found_by_long_name(&self, dir: &str) -> Vec<(String, String)> {
        let entries = self.list(dir);
        let dos_names: HashSet<&str> = entries.iter().map(|&(name, _)| name).collect();
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for (name, _) in entries {
            let Some(long) = self.long_name(&Self::join(dir, name)) else {
                continue;
            };
            if seen.insert(long.to_lowercase())
                && !dos_names.contains(long.to_ascii_uppercase().as_str())
            {
                found.push((name.to_string(), long.to_string()));
            }
        }
        found
    }

    /// The path of the entry `name` of the directory `dir`.
    fn join(dir: &str, name: &str) -> String {
        if dir.is_empty() {
            name.to_string()
        } else {
            format!("{}\\{}", dir, name)
        }
    }

    fn insert_parents(&mut self, path: &str) {
        for (i, _) in path.match_indices('\\') {
            self.dirs.entry(path[..i].to_string()).or_default();
        }
    }

    pub fn file(&self, path: &str) -> Option<&Node> {
        self.files.get(path)
    }

    pub fn is_dir(&self, path: &str) -> bool {
        path.is_empty() || self.dirs.contains_key(path)
    }

    /// What directory `dir` holds, by name: each file with its contents,
    /// each directory with None.
    pub fn list(&self, dir: &str) -> Vec<(&str, Option<&Node>)> {
        /// The name of `path` if it is directly in the directory `prefix`.
        fn child<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
            path.strip_prefix(prefix).filter(|name| !name.contains('\\'))
        }
        let prefix = if dir.is_empty() { String::new() } else { format!("{}\\", dir) };
        let dirs = self.dirs.range(prefix.clone()..).map(|(d, _)| d).take_while(|d| d.starts_with(&prefix));
        let files = self.files.range(prefix.clone()..).take_while(|(f, _)| f.starts_with(&prefix));
        let mut entries: Vec<(&str, Option<&Node>)> = dirs
            .filter_map(|d| child(d, &prefix).map(|name| (name, None)))
            .chain(files.filter_map(|(f, data)| child(f, &prefix).map(|name| (name, Some(data)))))
            .collect();
        entries.sort_by_key(|&(name, _)| name);
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fetched file is fetched once, and each read after that shares
    /// the same bytes instead of copying them.
    #[test]
    fn fetched_contents_are_shared() {
        let count = Rc::new(std::cell::Cell::new(0));
        let fetch: Fetch = {
            let count = count.clone();
            Rc::new(move |_: &str| {
                count.set(count.get() + 1);
                Some(vec![7; 1000])
            })
        };
        let file = Fetched::new("BIG.DAT", 1000, 0, 0x21, fetch);
        let (first, second) = (file.data().unwrap(), file.data().unwrap());
        assert!(
            matches!(first, Bytes::Borrowed(_)),
            "a read copies the file"
        );
        assert_eq!(first.as_ptr(), second.as_ptr());
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn files_make_their_directories() {
        let mut fs = MemFs::new();
        fs.insert("ULTRASND\\MIDI\\acpiano.pat", &b"piano"[..]);
        fs.insert("\\ULTRASND\\ULTRASND.INI", b"ini".to_vec());
        fs.insert("COMMAND.COM", &b""[..]);

        assert!(fs.is_dir("") && fs.is_dir("ULTRASND") && fs.is_dir("ULTRASND\\MIDI"));
        assert!(!fs.is_dir("ULTRASND\\ULTRASND.INI") && !fs.is_dir("MIDI"));
        assert!(matches!(fs.file("ULTRASND\\MIDI\\ACPIANO.PAT"), Some(Node::Bytes(d)) if &d[..] == b"piano"));
        assert!(fs.file("ULTRASND\\MIDI").is_none());

        let names = |dir| fs.list(dir).iter().map(|&(n, d)| (n.to_string(), d.is_some())).collect::<Vec<_>>();
        assert_eq!(names(""), [("COMMAND.COM".to_string(), true), ("ULTRASND".to_string(), false)]);
        assert_eq!(names("ULTRASND"), [("MIDI".to_string(), false), ("ULTRASND.INI".to_string(), true)]);
        assert_eq!(names("ULTRASND\\MIDI"), [("ACPIANO.PAT".to_string(), true)]);
        assert!(names("NOWHERE").is_empty());
    }

    #[test]
    fn directories_keep_their_records() {
        let record = |time, hidden| crate::cdrom::Extent { lba: 20, size: 2048, time, date: 0x1F5F, hidden };
        let mut fs = MemFs::new();
        fs.insert_dir_record("", record(0x5000, false));
        fs.insert_dir_record("\\data", record(0x6000, false));
        fs.insert_dir_record("DATA\\LEVELS", record(0x6001, true));
        // Adding what is inside a directory with a record keeps the record.
        fs.insert("DATA\\LEVELS\\ONE.LVL", &b""[..]);
        fs.insert_dir("DATA");
        fs.insert("SOUND\\BOOM.VOC", &b""[..]);

        assert_eq!(fs.dir_record(""), Some(record(0x5000, false)));
        assert_eq!(fs.dir_record("DATA"), Some(record(0x6000, false)));
        assert_eq!(fs.dir_record("DATA\\LEVELS"), Some(record(0x6001, true)));
        assert_eq!(fs.dir_record("SOUND"), None);
        assert_eq!(fs.dir_record("DATA\\LEVELS\\ONE.LVL"), None);
        assert!(fs.is_dir("DATA") && fs.is_dir("SOUND"));
        assert_eq!(MemFs::new().dir_record(""), None);
    }

    /// `found_by_long_name` gives what `resolve` finds by a long name:
    /// not a long name that is a DOS name, of its own entry or another
    /// one, and only the first of two the same but for case.
    #[test]
    fn found_by_long_name_is_what_resolve_finds() {
        let mut fs = MemFs::new();
        let entries = [
            ("DATA_1\\GAME_01", Some("GAME.EXE")),
            ("INSTALL_", Some("taken.txt")),
            // The Kelvin sign is "k" in lower case.
            ("KELVIN_1", Some("\u{212A}elvin.txt")),
            ("KELVIN_2", Some("kelvin.TXT")),
            ("NOLONG.TXT", None),
            ("README.TXT", Some("ReadMe.txt")),
            ("SETUP_44", Some("SETUP.EXE")),
            ("SETUP_45", Some("Setup.exe")),
            ("TAKEN.TXT", Some("Taken Before.txt")),
        ];
        for (path, long) in entries {
            fs.insert(path, &b""[..]);
            if let Some(long) = long {
                fs.set_long_name(path, long);
            }
        }
        fs.set_long_name("DATA_1", "Data");
        let found = |dir: &str| -> Vec<(String, String)> {
            let mut found = fs.found_by_long_name(dir);
            found.sort();
            found
        };
        let pair = |dos: &str, long: &str| (dos.to_string(), long.to_string());
        assert_eq!(
            found(""),
            [
                pair("DATA_1", "Data"),
                pair("KELVIN_1", "\u{212A}elvin.txt"),
                pair("SETUP_44", "SETUP.EXE"),
                pair("TAKEN.TXT", "Taken Before.txt"),
            ]
        );
        assert_eq!(found("DATA_1"), [pair("GAME_01", "GAME.EXE")]);
        // Each entry with a long name: resolve finds it by that name just
        // when found_by_long_name lists it, or when it is its DOS name.
        for (path, long) in entries.iter().filter_map(|&(p, l)| Some((p, l?))) {
            let (dir, name) = path.rsplit_once('\\').unwrap_or(("", path));
            let mut components: Vec<&str> = dir.split('\\').filter(|c| !c.is_empty()).collect();
            components.push(long);
            let listed = found(dir).contains(&pair(name, long));
            let own_dos_name = long.to_ascii_uppercase() == name;
            let resolved = fs.resolve_cut(&components, true) == path;
            assert_eq!(resolved, listed || own_dos_name, "{path} {long}");
        }
        assert_eq!(fs.resolve_cut(&["data"], true), "DATA_1");
    }

    /// A tree without long names, as a CD without Joliet's: DOS's calls
    /// find a name longer than 8.3 by the name they cut it to, in a
    /// directory on the way too, and other calls don't.
    #[test]
    fn dos_calls_find_names_cut_to_8_3() {
        let mut fs = MemFs::new();
        fs.insert("SAVEGAME\\MM_SLIDE.GXA", &b"slider"[..]);

        let path = ["savegames", "mm_slider.gxa"];
        assert_eq!(fs.resolve_cut(&path, true), "SAVEGAME\\MM_SLIDE.GXA");
        assert_eq!(fs.resolve_cut(&path, false), "SAVEGAMES\\MM_SLIDER.GXA");
        assert_eq!(fs.resolve(&path), "SAVEGAMES\\MM_SLIDER.GXA");
        // A cut name that isn't there either stays the whole name.
        assert_eq!(fs.resolve_cut(&["MISSING_NAME.DAT"], true), "MISSING_NAME.DAT");
    }
}
