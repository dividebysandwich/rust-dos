//! DMLOADER.DLL: the loader, which makes DirectMusic's objects of files,
//! memory and OLE32's streams on global memory (files.rs), finds files
//! in the search directory of their class, and keeps what it made in its
//! cache, holding a reference on each, so that a second GetObject gives
//! the same object.
//!
//! The GUID of the default collection gives the General MIDI
//! instruments. Objects a file only refers to (a style's or a band's in
//! a segment) can be registered through ScanDirectory.

use super::files::{self, Content};
use super::guids::*;
use super::{
    DESC_MEM_DATA, DESC_MEM_LENGTH, DESC_SIZE, DESC_STREAM, DMUS_OBJ_CLASS, DMUS_OBJ_DATE,
    DMUS_OBJ_FILENAME, DMUS_OBJ_FULLPATH, DMUS_OBJ_LOADED, DMUS_OBJ_MEMORY, DMUS_OBJ_NAME,
    DMUS_OBJ_OBJECT, DMUS_OBJ_STREAM, Desc, E_INVALIDARG, E_POINTER, Kind, LOADER, S_FALSE, S_OK,
    add, dmus_e, drop_ref, give_new, hold, object_of, read_u64, read_wide, state, this_of,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::com::{self, Guid};

pub const SCANS_SAVED: u16 = 190;
pub const SCAN_CLASSES_SAVED: u16 = 191;

pub const DMUS_E_UNSUPPORTED_STREAM: u32 = dmus_e(0x150);
pub const DMUS_E_LOADER_NOCLASSID: u32 = dmus_e(0x180);
pub const DMUS_E_LOADER_BADPATH: u32 = dmus_e(0x181);
pub const DMUS_E_LOADER_FAILEDOPEN: u32 = dmus_e(0x182);
pub const DMUS_E_LOADER_FORMATNOTSUPPORTED: u32 = dmus_e(0x183);
pub const DMUS_E_LOADER_OBJECTNOTFOUND: u32 = dmus_e(0x185);
const DMUS_E_LOADER_NOFILENAME: u32 = dmus_e(0x186);

/// The most a file can have that the loader, or Load from a program's
/// stream, reads.
pub(super) const MAX_FILE: usize = 32 << 20;

/// An object in the cache: its id, class, GUID, file (full path, upper
/// case) and name.
#[derive(Clone, Debug, Default)]
pub struct Cached {
    pub id: u32,
    pub class: [u8; 16],
    pub object: [u8; 16],
    pub file: String,
    pub name: String,
}

/// The loader: search directories by class, the cache, the classes
/// whose objects it doesn't cache, and the descriptions SetObject gave.
#[derive(Clone, Debug, Default)]
pub struct Loader {
    pub dirs: Vec<([u8; 16], String)>,
    pub cache: Vec<Cached>,
    pub uncached: Vec<[u8; 16]>,
    pub known: Vec<Desc>,
    pub scanned: Since<SCANS_SAVED, Vec<Desc>>,
    pub scan_classes: Since<SCAN_CLASSES_SAVED, Vec<[u8; 16]>>,
}

impl Loader {
    pub fn held(&self) -> Vec<u32> {
        self.cache.iter().map(|c| c.id).collect()
    }

    /// Whether it caches objects of `class`.
    fn caches(&self, class: &[u8; 16]) -> bool {
        !self
            .uncached
            .iter()
            .any(|c| c == class || *c == GUID_ALL_TYPES.0)
    }

    /// The search directory for `class`.
    fn dir(&self, class: &[u8; 16]) -> Option<&str> {
        self.dirs
            .iter()
            .find(|d| d.0 == *class)
            .or_else(|| self.dirs.iter().find(|d| d.0 == GUID_ALL_TYPES.0))
            .map(|d| d.1.as_str())
    }
}

/// CoCreateInstance of the loader.
pub fn create(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    let id = add(
        cpu,
        Kind::Loader {
            l: Loader::default(),
        },
    );
    give_new(cpu, id, iid, out)
}

fn loader(cpu: &mut Cpu, id: u32) -> Option<&mut Loader> {
    match &mut state(cpu).get_mut(id)?.kind {
        Kind::Loader { l } => {
            // Version 190 kept the descriptions but not the class list.
            if l.scan_classes.0.is_empty() {
                for desc in &l.scanned.0 {
                    if !l.scan_classes.0.contains(&desc.class) {
                        l.scan_classes.0.push(desc.class);
                    }
                }
            }
            Some(l)
        }
        _ => None,
    }
}

/// The loader `this` is.
fn this_loader(cpu: &mut Cpu, this: u32) -> Option<u32> {
    this_of(cpu, this, LOADER)
}

/// Whether a class GUID stands for all classes.
fn all(class: &[u8; 16]) -> bool {
    *class == GUID_ALL_TYPES.0
}

/// The bytes of the file `path`, or None if it can't be read.
fn read_file(cpu: &mut Cpu, path: &str) -> Option<Vec<u8>> {
    use crate::win32::kernel32;
    let handle = kernel32::open_handle(cpu, path, 0x8000_0000, 1, 3).ok()?;
    let mut data = Vec::new();
    loop {
        match kernel32::read_file(cpu, handle, 0x10000) {
            Ok(chunk) if !chunk.is_empty() && data.len() < MAX_FILE => data.extend(chunk),
            Ok(_) => break,
            Err(_) => {
                crate::win32::object::close(cpu, handle);
                return None;
            }
        }
    }
    crate::win32::object::close(cpu, handle);
    Some(data)
}

/// The object of the content `c`: its id.
pub(super) fn make(cpu: &mut Cpu, c: Content) -> u32 {
    match c {
        Content::Segment(data) => super::segment::new_segment(cpu, data),
        Content::Collection(list) => super::core::new_collection(cpu, list),
        Content::Band(inst) => super::content::new_band(cpu, inst),
        Content::Style {
            tempo,
            sig,
            bands,
            parts,
            patterns,
        } => {
            let mut list = Vec::new();
            for (desc, inst) in bands {
                let band = super::content::new_band(cpu, inst);
                if let Some(o) = state(cpu).get_mut(band) {
                    o.desc.merge(&desc);
                }
                list.push((desc.name, band));
            }
            add(
                cpu,
                Kind::Style {
                    s: super::content::Style {
                        tempo,
                        sig,
                        bands: list,
                        parts: Since(parts),
                        patterns: Since(patterns),
                    },
                },
            )
        }
        Content::ChordMap(scale) => add(cpu, Kind::ChordMap { scale }),
    }
}

/// IDirectMusicLoader::GetObject(this, desc, iid, out).
pub fn get_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = this_loader(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if at == 0 || out == 0 || iid == 0 {
        return Some(E_POINTER);
    }
    com::write_out(cpu, out, 0);
    // Windows 98 SE takes DMUS_OBJECTDESC of DirectX 6.1's size only.
    if !cpu.bus.guest_probe(at, DESC_SIZE as usize, false) || cpu.bus.guest_read_32(at) != DESC_SIZE
    {
        return Some(E_INVALIDARG);
    }
    let iid = Guid::read(cpu, iid)?;
    let d = Desc::read(cpu, at);
    if d.valid & DMUS_OBJ_CLASS == 0 {
        return Some(DMUS_E_LOADER_NOCLASSID);
    }
    Some(match find(cpu, id, d, at) {
        Ok(obj) => give_new(cpu, obj, &iid, out),
        Err(e) => e,
    })
}

/// The object the loader `id` has or reads for the description `d`, at
/// `at` in the program's memory where it reads streams and memory (0 for
/// neither), with a reference for the caller: its id, or the error.
fn find(cpu: &mut Cpu, id: u32, mut d: Desc, at: u32) -> Result<u32, u32> {
    // What SetObject said of the object adds to what the program gives.
    let l = loader(cpu, id).ok_or(E_INVALIDARG)?;
    let scan_class = l.scan_classes.0.contains(&d.class)
        || l.scanned.0.iter().any(|k| k.class == d.class);
    let all_with_scans = all(&d.class) && !l.scan_classes.0.is_empty();
    let scanned = l
        .scanned
        .0
        .iter()
        .find(|k| d.class == k.class && same(k, &d));
    let from_scan = scanned.is_some();
    let known = scanned.or_else(|| {
        l.known
            .iter()
            .find(|k| (!(scan_class || all_with_scans) || d.class == k.class) && same(k, &d))
    });
    let known = known.cloned();
    if let Some(k) = known {
        let mut merged = k;
        if from_scan && d.valid & DMUS_OBJ_FILENAME != 0 {
            merged.valid &= !DMUS_OBJ_FULLPATH;
            merged.valid |= d.valid & DMUS_OBJ_FULLPATH;
        }
        merged.merge(&d);
        d = merged;
    }
    // A file's full path, from the search directory of its class.
    let path = (d.valid & DMUS_OBJ_FILENAME != 0).then(|| {
        if d.valid & DMUS_OBJ_FULLPATH != 0 {
            crate::win32::kernel32::full_path(cpu, &d.file)
        } else {
            let dir = loader(cpu, id)
                .and_then(|l| l.dir(&d.class).map(str::to_string))
                .unwrap_or_default();
            let joined = if dir.is_empty() {
                d.file.clone()
            } else {
                format!("{}\\{}", dir.trim_end_matches('\\'), d.file)
            };
            crate::win32::kernel32::full_path(cpu, &joined)
        }
        .to_ascii_uppercase()
    });
    // The cache, by GUID, file or name.
    let cached = loader(cpu, id)
        .ok_or(E_INVALIDARG)?
        .cache
        .iter()
        .find(|c| {
            ((all(&d.class) && !all_with_scans) || c.class == d.class)
                && ((d.valid & DMUS_OBJ_OBJECT != 0 && c.object == d.object)
                    || path.as_ref().is_some_and(|p| *p == c.file)
                    || (d.valid & DMUS_OBJ_NAME != 0
                        && d.valid & (DMUS_OBJ_FILENAME | DMUS_OBJ_OBJECT) == 0
                        && !d.name.is_empty()
                        && c.name.eq_ignore_ascii_case(&d.name)))
        })
        .map(|c| c.id);
    if let Some(obj) = cached {
        hold(cpu, obj);
        return Ok(obj);
    }
    let (fdesc, content) =
        if d.valid & DMUS_OBJ_OBJECT != 0 && d.object == GUID_DEFAULT_GM_COLLECTION.0 {
            (Desc::default(), Content::Collection(files::gm_collection()))
        } else {
            let data = if let Some(p) = &path {
                match read_file(cpu, p) {
                    Some(data) => data,
                    None => return Err(DMUS_E_LOADER_FAILEDOPEN),
                }
            } else if d.valid & DMUS_OBJ_STREAM != 0 {
                let stream = if at == 0 {
                    0
                } else {
                    cpu.bus.guest_read_32(at + DESC_STREAM)
                };
                if stream == 0 {
                    return Err(E_POINTER);
                }
                match super::stream_data(cpu, stream) {
                    Some(data) => data,
                    // A program's own stream, which only Load and
                    // ParseDescriptor read through its Read.
                    None => return Err(super::E_NOTIMPL),
                }
            } else if d.valid & DMUS_OBJ_MEMORY != 0 {
                if at == 0 {
                    return Err(E_POINTER);
                }
                let len = read_u64(cpu, at + DESC_MEM_LENGTH).min(MAX_FILE as u64) as usize;
                let from = cpu.bus.guest_read_32(at + DESC_MEM_DATA);
                if from == 0 || !cpu.bus.guest_probe(from, len, false) {
                    return Err(E_POINTER);
                }
                let mut data = vec![0; len];
                cpu.bus.guest_read_bytes(from, &mut data);
                data
            } else {
                return Err(if scan_class || all_with_scans {
                    DMUS_E_LOADER_NOFILENAME
                } else {
                    DMUS_E_LOADER_OBJECTNOTFOUND
                });
            };
            match files::class_of(&data) {
                Some(class) if all(&d.class) || class == d.class => {}
                Some(_) => return Err(DMUS_E_UNSUPPORTED_STREAM),
                None => return Err(DMUS_E_LOADER_FORMATNOTSUPPORTED),
            }
            match files::read(&data) {
                Some(r) => r,
                None => return Err(DMUS_E_UNSUPPORTED_STREAM),
            }
        };
    let obj = make(cpu, content);
    find_styles(cpu, id, obj);
    // Its description: what the file says, the class, and the file's
    // name as the program gave it.
    let mut desc = fdesc;
    desc.valid |= DMUS_OBJ_CLASS | DMUS_OBJ_LOADED;
    if d.valid & DMUS_OBJ_FILENAME != 0 {
        desc.file = d.file.clone();
        desc.valid |= DMUS_OBJ_FILENAME;
    }
    if d.valid & DMUS_OBJ_OBJECT != 0 && desc.valid & DMUS_OBJ_OBJECT == 0 {
        desc.object = d.object;
        desc.valid |= DMUS_OBJ_OBJECT;
    }
    if let Some(o) = state(cpu).get_mut(obj) {
        o.desc = desc.clone();
    }
    let class = files_class(cpu, obj);
    if let Some(l) = loader(cpu, id)
        && l.caches(&class)
    {
        l.cache.push(Cached {
            id: obj,
            class,
            object: desc.object,
            file: path.unwrap_or_default(),
            name: desc.name.clone(),
        });
        hold(cpu, obj);
    }
    Ok(obj)
}

/// The styles the style tracks of the object `obj` (a segment) refer
/// to, as the loader `id` finds them, which the tracks hold.
pub(super) fn find_styles(cpu: &mut Cpu, id: u32, obj: u32) {
    for (track, index, desc) in super::segment::unfound_styles(cpu, obj) {
        let Ok(found) = find(cpu, id, desc, 0) else {
            continue;
        };
        // A reference whose class isn't a style's finds no style.
        if matches!(
            state(cpu).get(found).map(|o| &o.kind),
            Some(Kind::Style { .. })
        ) {
            super::segment::found_style(cpu, track, index, found);
        } else {
            drop_ref(cpu, found);
        }
    }
}

/// The class of the object `id`, as its description has it.
fn files_class(cpu: &mut Cpu, id: u32) -> [u8; 16] {
    let class = match state(cpu).get(id).map(|o| &o.kind) {
        Some(Kind::Segment { .. }) => CLSID_SEGMENT,
        Some(Kind::Collection { .. }) => CLSID_COLLECTION,
        Some(Kind::Band { .. }) => CLSID_BAND,
        Some(Kind::Style { .. }) => CLSID_STYLE,
        Some(Kind::ChordMap { .. }) => CLSID_CHORD_MAP,
        _ => com::GUID_NULL,
    };
    class.0
}

/// Resolve a registered filename through the same guest directory
/// rules as GetObject.
fn registration_path(cpu: &mut Cpu, id: u32, desc: &Desc) -> Option<String> {
    let path = if desc.valid & DMUS_OBJ_FULLPATH != 0 {
        desc.file.clone()
    } else {
        match loader(cpu, id)?.dir(&desc.class) {
            Some(dir) => format!("{}\\{}", dir.trim_end_matches('\\'), desc.file),
            None => desc.file.clone(),
        }
    };
    Some(crate::win32::kernel32::full_path(cpu, &path))
}

fn same_path(a: &Desc, b: &Desc) -> bool {
    a.class == b.class
        && a.valid & b.valid & DMUS_OBJ_FILENAME != 0
        && a.file.eq_ignore_ascii_case(&b.file)
}

/// Whether two descriptions are of one object: by GUID, or else by file
/// or name.
fn same(a: &Desc, b: &Desc) -> bool {
    if a.valid & b.valid & DMUS_OBJ_OBJECT != 0 {
        return a.object == b.object;
    }
    if a.valid & b.valid & DMUS_OBJ_FILENAME != 0 {
        return a.file.eq_ignore_ascii_case(&b.file);
    }
    a.valid & b.valid & DMUS_OBJ_NAME != 0 && a.name.eq_ignore_ascii_case(&b.name)
}

/// IDirectMusicLoader::SetObject(this, desc): what the loader is to know
/// of an object, to find it by.
pub fn set_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = this_loader(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if args[1] == 0 || !cpu.bus.guest_probe(args[1], DESC_SIZE as usize, false) {
        return Some(E_POINTER);
    }
    let d = Desc::read(cpu, args[1]);
    let l = loader(cpu, id)?;
    if d.valid & DMUS_OBJ_FILENAME != 0 && !l.scan_classes.0.is_empty() {
        let path = registration_path(cpu, id, &d)?;
        if let Some(mut found) = read_file(cpu, &path).and_then(|f| files::describe(&f, &d.class)) {
            found.merge(&d);
            found.file = path;
            found.valid |= DMUS_OBJ_FILENAME | DMUS_OBJ_FULLPATH;
            let registered = &mut loader(cpu, id)?.scanned.0;
            registered.retain(|d| !same_path(d, &found));
            registered.insert(0, found);
            return Some(S_OK);
        }
    }
    let l = loader(cpu, id)?;
    match l.known.iter_mut().find(|k| same(k, &d)) {
        Some(k) => k.merge(&d),
        None => l.known.push(d),
    }
    Some(S_OK)
}

/// The characters of a path (MAX_PATH).
const MAX_PATH: usize = 260;

/// IDirectMusicLoader::SetSearchDirectory(this, class, path, clear):
/// S_FALSE when it already is the directory.
pub fn set_search_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, class, path, clear] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = this_loader(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let Some(class) = Guid::read(cpu, class) else {
        return Some(E_POINTER);
    };
    let dir = if path == 0 {
        crate::win32::kernel32::full_path(cpu, ".")
    } else {
        read_wide(cpu, path, MAX_PATH)
    };
    if !crate::win32::kernel32::is_directory(cpu, &dir) {
        return Some(DMUS_E_LOADER_BADPATH);
    }
    let full = crate::win32::kernel32::full_path(cpu, &dir);
    let cwd = crate::win32::kernel32::full_path(cpu, ".");
    let l = loader(cpu, id)?;
    let same = l
        .dirs
        .iter()
        .any(|d| d.0 == class.0 && d.1.eq_ignore_ascii_case(&full));
    if clear != 0 {
        if l.scan_classes.0.is_empty() {
            clear_cache_of(cpu, id, &class.0);
        } else {
            // A search-path change removes unloaded registrations.
            // Objects already loaded from those paths stay cached.
            let cached = &l.cache;
            l.scanned.0.retain(|d| {
                if !all(&class.0) && d.class != class.0 {
                    return true;
                }
                let filename = if d.file.contains('\\') {
                    d.file.clone()
                } else {
                    format!("{}\\{}", cwd.trim_end_matches('\\'), d.file)
                };
                cached
                    .iter()
                    .any(|c| c.class == d.class && c.file.eq_ignore_ascii_case(&filename))
            });
        }
    }
    if same {
        return Some(S_FALSE);
    }
    let l = loader(cpu, id)?;
    l.dirs.retain(|d| d.0 != class.0);
    l.dirs.push((class.0, full));
    Some(S_OK)
}

/// IDirectMusicLoader::ScanDirectory(this, class, extension, log).
/// Register matching file descriptions for EnumObject and GetObject.
pub fn scan_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, class, extension, log] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = this_loader(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let Some(class) = Guid::read(cpu, class) else {
        return Some(E_POINTER);
    };
    if extension == 0 {
        return Some(E_POINTER);
    }
    if !matches!(
        class,
        CLSID_SEGMENT | CLSID_COLLECTION | CLSID_BAND | CLSID_STYLE | CLSID_CHORD_MAP
    ) {
        return Some(com::REGDB_E_CLASSNOTREG);
    }
    let extension = read_wide(cpu, extension, MAX_PATH);
    let l = loader(cpu, id)?;
    if !l.scan_classes.0.contains(&class.0) {
        l.scan_classes.0.insert(0, class.0);
    }
    let search_dir = l.dir(&class.0).map(str::to_string);
    let dir = search_dir
        .clone()
        .unwrap_or_else(|| crate::win32::kernel32::full_path(cpu, "."));
    let pattern = format!("*.{extension}");
    let found = crate::win32::kernel32::path::find_entries(cpu, &dir, &pattern);
    cpu.bus.log_listing_notes();
    let mut scanned = Vec::new();
    for entry in found.unwrap_or_default() {
        if entry.attributes & 0x10 != 0 {
            continue;
        }
        let file = format!("{}\\{}", dir.trim_end_matches('\\'), entry.name);
        let registered_name = if search_dir.is_some() {
            file.as_str()
        } else {
            entry.name.as_str()
        };
        if loader(cpu, id)?
            .scanned
            .0
            .iter()
            .any(|k| k.class == class.0 && k.file.eq_ignore_ascii_case(registered_name))
        {
            continue;
        }
        let Some(mut desc) = read_file(cpu, &file).and_then(|data| files::describe(&data, &class.0))
        else {
            continue;
        };
        desc.file = registered_name.to_string();
        desc.valid |= DMUS_OBJ_FILENAME | DMUS_OBJ_FULLPATH | DMUS_OBJ_DATE;
        desc.date = crate::win32::convert::dos_to_ticks(entry.date, entry.time).unwrap_or(0);
        scanned.push(desc);
    }
    let result = if scanned.is_empty() { S_FALSE } else { S_OK };

    // An earlier SetObject may name the same object at another path.
    // Once scanned, the registration uses the directory entry.
    if !scanned.is_empty() {
        let known = loader(cpu, id)?.known.clone();
        let duplicates: Vec<_> = known
            .iter()
            .enumerate()
            .filter_map(|(i, k)| {
                if k.class != class.0 || k.valid & DMUS_OBJ_FILENAME == 0 {
                    return None;
                }
                let path = registration_path(cpu, id, k)?;
                let desc = read_file(cpu, &path).and_then(|data| files::describe(&data, &k.class))?;
                scanned.iter().any(|d| same(d, &desc)).then_some(i)
            })
            .collect();
        let l = loader(cpu, id)?;
        for i in duplicates.into_iter().rev() {
            l.known.remove(i);
        }
        l.scanned.0.splice(..0, scanned);
    }
    if log != 0 {
        let file = read_wide(cpu, log, MAX_PATH);
        let classes = loader(cpu, id)?.scan_classes.0.clone();
        write_scan_cache(cpu, &file, classes);
    }
    Some(result)
}

/// DirectX 7's DMLC scan file records the classes selected for the cache.
/// On reopening, ScanDirectory still consults the current files.
fn write_scan_cache(cpu: &mut Cpu, file: &str, mut classes: Vec<[u8; 16]>) {
    if file.is_empty() {
        return;
    }
    if !classes.contains(&CLSID_COLLECTION.0) {
        classes.push(CLSID_COLLECTION.0);
    }
    let list_size = 4 + 26 * classes.len() as u32;
    let riff_size = 12 + list_size;
    let mut data = b"RIFF".to_vec();
    data.extend(riff_size.to_le_bytes());
    data.extend(b"DMLCLIST");
    data.extend(list_size.to_le_bytes());
    data.extend(b"clsl");
    for class in classes {
        data.extend(b"clsh");
        data.extend(18u32.to_le_bytes());
        data.extend(16u16.to_le_bytes());
        data.extend(class);
    }

    use crate::win32::kernel32;
    if let Ok(handle) = kernel32::open_handle(cpu, file, 0x4000_0000, 0, 2) {
        let _ = kernel32::write_file(cpu, handle, &data);
        crate::win32::object::close(cpu, handle);
    }
}

/// IDirectMusicLoader::CacheObject(this, object): S_FALSE when it is in
/// the cache.
pub fn cache_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = this_loader(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let Some(obj) = object_of(cpu, args[1]) else {
        return Some(E_POINTER);
    };
    if loader(cpu, id)?.cache.iter().any(|c| c.id == obj) {
        return Some(S_FALSE);
    }
    let class = files_class(cpu, obj);
    let desc = state(cpu).get(obj)?.desc.clone();
    hold(cpu, obj);
    loader(cpu, id)?.cache.push(Cached {
        id: obj,
        class,
        object: desc.object,
        file: String::new(),
        name: desc.name,
    });
    Some(S_OK)
}

/// IDirectMusicLoader::ReleaseObject(this, object): out of the cache;
/// S_FALSE when it isn't in it.
pub fn release_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = this_loader(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if args[1] == 0 {
        return Some(E_POINTER);
    }
    let Some(obj) = object_of(cpu, args[1]) else {
        return Some(E_POINTER);
    };
    let l = loader(cpu, id)?;
    let Some(i) = l.cache.iter().position(|c| c.id == obj) else {
        return Some(S_FALSE);
    };
    l.cache.remove(i);
    drop_ref(cpu, obj);
    Some(S_OK)
}

/// Take the objects of `class` out of the loader `id`'s cache.
fn clear_cache_of(cpu: &mut Cpu, id: u32, class: &[u8; 16]) {
    let Some(l) = loader(cpu, id) else {
        return;
    };
    let (gone, kept): (Vec<Cached>, Vec<Cached>) = l
        .cache
        .drain(..)
        .partition(|c| all(class) || c.class == *class);
    l.cache = kept;
    for c in gone {
        drop_ref(cpu, c.id);
    }
}

/// IDirectMusicLoader::ClearCache(this, class).
pub fn clear_cache(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = this_loader(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let Some(class) = Guid::read(cpu, args[1]) else {
        return Some(E_POINTER);
    };
    clear_cache_of(cpu, id, &class.0);
    Some(S_OK)
}

/// IDirectMusicLoader::EnableCache(this, class, enable): S_FALSE when it
/// already was so. Turning it off clears the cache of the class.
pub fn enable_cache(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(id) = this_loader(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let Some(class) = Guid::read(cpu, args[1]) else {
        return Some(E_POINTER);
    };
    let enable = args[2] != 0;
    let l = loader(cpu, id)?;
    let was = l.caches(&class.0);
    if enable {
        if all(&class.0) {
            l.uncached.clear();
        } else {
            l.uncached.retain(|c| *c != class.0);
        }
    } else {
        if !l.uncached.contains(&class.0) {
            l.uncached.push(class.0);
        }
        clear_cache_of(cpu, id, &class.0);
    }
    Some(if was == enable { S_FALSE } else { S_OK })
}

/// IDirectMusicLoader::EnumObject(this, class, index, desc): the objects
/// of the class the loader knows, in its cache and from SetObject;
/// S_FALSE past the last.
pub fn enum_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, class, index, at] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(id) = this_loader(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let Some(class) = Guid::read(cpu, class) else {
        return Some(E_POINTER);
    };
    if at == 0 || !cpu.bus.guest_probe(at, DESC_SIZE as usize, true) {
        return Some(E_POINTER);
    }
    let l = loader(cpu, id)?.clone();
    if all(&class.0) && !l.scan_classes.0.is_empty() {
        return Some(S_FALSE);
    }
    let mut list: Vec<Desc> = l
        .scanned
        .0
        .into_iter()
        .filter(|d| all(&class.0) || d.class == class.0)
        .collect();
    let scanned_count = list.len();
    for c in l
        .cache
        .iter()
        .filter(|c| all(&class.0) || c.class == class.0)
    {
        if let Some(o) = state(cpu).get(c.id) {
            let mut d = o.desc.clone();
            d.class = c.class;
            d.valid |= DMUS_OBJ_CLASS;
            if let Some(scanned) = list[..scanned_count].iter_mut().find(|k| {
                same_path(k, &d) || (k.class == d.class && k.file.eq_ignore_ascii_case(&c.file))
            }) {
                scanned.valid |= DMUS_OBJ_LOADED;
            } else {
                list.push(d);
            }
        }
    }
    for k in l
        .known
        .iter()
        .filter(|k| all(&class.0) || k.class == class.0)
    {
        if !list.iter().any(|d| same(d, k)) {
            list.push(k.clone());
        }
    }
    let Some(d) = list.get(index as usize) else {
        return Some(S_FALSE);
    };
    let size = cpu.bus.guest_read_32(at);
    cpu.bus.guest_fill(at, DESC_MEM_LENGTH as usize, 0);
    cpu.bus.guest_write_32(at, size);
    d.write(cpu, at);
    Some(S_OK)
}

crate::state_fields!(Cached {
    id,
    class,
    object,
    file,
    name
});
crate::state_fields!(Loader {
    dirs,
    cache,
    uncached,
    known,
    scanned,
    scan_classes
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savestate::{Reader, State, Writer};

    #[test]
    fn a_version_190_loader_restores_its_scan_classes() {
        let scanned: Vec<_> = [CLSID_STYLE, CLSID_SEGMENT, CLSID_STYLE]
            .into_iter()
            .map(|class| Desc {
                class: class.0,
                valid: DMUS_OBJ_CLASS,
                ..Desc::default()
            })
            .collect();
        let old = Loader {
            scanned: Since(scanned),
            ..Loader::default()
        };
        let mut writer = Writer::new();
        writer.section(b"W32 ", SCANS_SAVED, |writer| {
            old.dirs.save(writer);
            old.cache.save(writer);
            old.uncached.save(writer);
            old.known.save(writer);
            old.scanned.save(writer);
        });
        let mut reader = Reader::new(&writer.buf);
        let mut section = reader.section(b"W32 ", SCANS_SAVED).unwrap();
        let mut restored = Loader::default();
        restored.load(&mut section).unwrap();
        assert!(section.is_empty());

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let id = add(&mut cpu, Kind::Loader { l: restored });
        let classes = [CLSID_STYLE.0, CLSID_SEGMENT.0];
        assert_eq!(loader(&mut cpu, id).unwrap().scan_classes.0, classes);
        assert_eq!(loader(&mut cpu, id).unwrap().scan_classes.0, classes);
    }
}
