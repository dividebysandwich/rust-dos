//! Where the outlines of Arial, Times New Roman and Courier New come
//! from, as Wine finds its fonts: the real fonts where they are there,
//! else the Liberation fonts that ship with the emulator. The setting
//! `windows_fonts` picks the places:
//!
//! - `auto` (the default): the emulated C:'s `C:\WINDOWS\FONTS`, where a
//!   game or the user may have put Windows' own files, then the host's
//!   fonts folder on Windows (`%WINDIR%\Fonts`) and macOS
//!   (`/System/Library/Fonts/Supplemental`, `/Library/Fonts`). The web
//!   and libretro builds, and the program on other systems, look on C:
//!   alone.
//! - `liberation`: the Liberation fonts alone.
//! - a host folder: that folder's files.
//!
//! Each of the twelve fonts (each face regular, bold, italic and bold
//! italic) is looked for on its own, by its file's name as Windows and
//! macOS have it, in any case. One that isn't found, isn't a TrueType
//! font GDI can draw, or is of another family or style, is drawn from
//! the Liberation font of its style, so a folder with only arial.ttf in
//! it gives the regular Arial and nothing else. Whatever draws a
//! character, it moves on by Windows 98's width (`truetype.bin`), so
//! text takes the same room with every font.
//!
//! A deterministic run doesn't read the host's fonts folder, which would
//! make its pictures depend on the machine it runs on. The emulated C:
//! and a folder the configuration names are inputs of the run like the
//! game's own files. A machine made without settings, as the tests make
//! them, draws with Liberation alone.
//!
//! The fonts are looked for as a program of the built-in Windows starts,
//! which finds their files in C:\WINDOWS\FONTS as on Windows 98
//! (`font_files`), or the first time GDI draws or measures text in one
//! of the faces, or lists the faces: a DOS program, or a Windows
//! installed on the emulated machine, never reads a font file. The files
//! read outlast the program; a font drawn from Liberation for want of
//! one is looked for again by the next program
//! (`Outlines::for_next_program`), as a setup may have copied its file
//! to C:\WINDOWS\FONTS. A file read from outside is untrusted: it goes
//! through the parser that reads a program's own font files
//! (`Ttf::parse`), and one it refuses falls back.

use std::cell::OnceCell;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::bus::Bus;
use crate::config::Win32Fonts;
use crate::cpu::Cpu;
use crate::memfs::Bytes;

use super::truetype;
use super::ttf::Ttf;
use super::unhinted;

/// The largest font file read, in bytes. Windows 98's are under 400 KB;
/// modern Windows' Arial is about 1 MB.
const MOST_BYTES: u64 = 32 << 20;

/// The fonts' file names on Windows, in `truetype::style`'s order:
/// 8.3 names, which the emulated C: finds too.
const WINDOWS_NAMES: [&str; 12] = [
    "arial.ttf",
    "arialbd.ttf",
    "ariali.ttf",
    "arialbi.ttf",
    "times.ttf",
    "timesbd.ttf",
    "timesi.ttf",
    "timesbi.ttf",
    "cour.ttf",
    "courbd.ttf",
    "couri.ttf",
    "courbi.ttf",
];

/// The same files' names on macOS.
const MAC_NAMES: [&str; 12] = [
    "Arial.ttf",
    "Arial Bold.ttf",
    "Arial Italic.ttf",
    "Arial Bold Italic.ttf",
    "Times New Roman.ttf",
    "Times New Roman Bold.ttf",
    "Times New Roman Italic.ttf",
    "Times New Roman Bold Italic.ttf",
    "Courier New.ttf",
    "Courier New Bold.ttf",
    "Courier New Italic.ttf",
    "Courier New Bold Italic.ttf",
];

/// The families' names, as a font file's name table has them.
const FAMILIES: [&str; 3] = ["Arial", "Times New Roman", "Courier New"];

/// The outlines one of the twelve fonts is drawn with.
pub struct Outline {
    pub ttf: Ttf,
    /// 0 for the Liberation font, else a hash of the file's bytes: the
    /// glyphs drawn from it are kept by this (`font::Key`).
    pub id: u64,
    /// The style of a Liberation font.
    liberation: Option<usize>,
    /// Where it was read: the file's path, or "Liberation".
    pub from: String,
}

impl std::fmt::Debug for Outline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Outline({})", self.from)
    }
}

/// The machine's setting, and the fonts read for it so far.
#[derive(Debug)]
pub struct Outlines {
    setting: Win32Fonts,
    fonts: [Option<Rc<Outline>>; 12],
    /// The font found for each East Asian code page (`EAST_ASIAN`), or
    /// Some(None) where there was none.
    east_asian: [Option<Option<Rc<Outline>>>; 4],
    /// The outlines made of the running program's own fonts for their
    /// East Asian characters, by the font (`east_asian`).
    added: Vec<(Rc<Ttf>, Rc<Outline>)>,
    /// The names no font has that the log has told of (`missing`).
    missing: Vec<String>,
}

impl Default for Outlines {
    /// Liberation alone: a machine set up from settings gets theirs
    /// (`set`).
    fn default() -> Self {
        Self {
            setting: Win32Fonts::Liberation,
            fonts: Default::default(),
            east_asian: Default::default(),
            added: Vec::new(),
            missing: Vec::new(),
        }
    }
}

impl Outlines {
    /// Take the setting `setting`. A change forgets the fonts read, which
    /// are looked for again as they are next drawn with.
    pub fn set(&mut self, setting: &Win32Fonts) {
        if *setting != self.setting {
            *self = Self {
                setting: setting.clone(),
                fonts: Default::default(),
                east_asian: Default::default(),
                added: Vec::new(),
                missing: Vec::new(),
            };
        }
    }

    /// Whether the log has still to tell that no font has the name `face`:
    /// once for each name, and for the first 100 of a program.
    pub fn missing(&mut self, face: &str) -> bool {
        let tell = self.missing.len() < 100 && !self.missing.iter().any(|f| f == face);
        if tell {
            self.missing.push(face.to_string());
        }
        tell
    }

    /// The setting and the fonts as the next program finds them, taken
    /// from the machine as a program ends. The files read are kept, and
    /// a font drawn from Liberation for want of a file is looked for
    /// again: a setup may have copied Windows' file to C:\WINDOWS\FONTS
    /// since.
    pub fn for_next_program(&mut self) -> Self {
        let mut next = std::mem::take(self);
        // The fonts the program added go with it.
        next.added.clear();
        next.missing.clear();
        if next.setting != Win32Fonts::Liberation {
            for font in &mut next.fonts {
                if font.as_ref().is_some_and(|o| o.id == 0) {
                    *font = None;
                }
            }
            for font in &mut next.east_asian {
                if matches!(font, Some(None)) {
                    *font = None;
                }
            }
        }
        next
    }
}

thread_local! {
    /// The Liberation fonts, each read when first drawn with.
    static LIBERATION: [OnceCell<Option<Rc<Outline>>>; 12] =
        const { [const { OnceCell::new() }; 12] };
}

/// The Liberation font of the style `style`; None only if the bundled
/// file couldn't be read, which a unit test rules out.
pub fn liberation(style: usize) -> Option<Rc<Outline>> {
    LIBERATION.with(|fonts| {
        fonts
            .get(style)?
            .get_or_init(|| {
                let ttf = Ttf::parse(truetype::outlines(style).to_vec(), 0)?;
                Some(Rc::new(Outline {
                    ttf,
                    id: 0,
                    liberation: Some(style),
                    from: "Liberation".to_string(),
                }))
            })
            .clone()
    })
}

/// The outlines the font `style` is drawn with on this machine, looked
/// for the first time it is asked for. The log gets a line naming the
/// file.
pub fn of(cpu: &mut Cpu, style: usize) -> Option<Rc<Outline>> {
    of_bus(&mut cpu.bus, style)
}

/// `of`, for the machine's bus.
fn of_bus(bus: &mut Bus, style: usize) -> Option<Rc<Outline>> {
    if let Some(o) = bus.win32.outlines.fonts.get(style)?.clone() {
        return Some(o);
    }
    let found = find(bus, style);
    let o = found.or_else(|| liberation(style))?;
    let name = FAMILIES[style / 4];
    let kind = ["", " Bold", " Italic", " Bold Italic"][style % 4];
    let line = format!("[W32] GDI: {name}{kind} is drawn from {}", o.from);
    bus.log_string(&line);
    bus.win32.outlines.fonts[style] = Some(o.clone());
    Some(o)
}

/// The font files C:\WINDOWS\FONTS shows, as every Windows 98 has them
/// there, for the programs that read them as files, by their names in
/// capitals. Programs that draw their text with their own TrueType
/// rasterizer open them: Civilization: Call to Power opens ARIAL.TTF and
/// ARIALBD.TTF with its FreeType 1, and goes on with a broken font if
/// they aren't there (#3552). Each is the file GDI draws its font with
/// (`of`): the file it read, kept for the emulator's run, or for a font
/// drawn from Liberation, Liberation's without its hinting (`unhinted`),
/// which a 1990s rasterizer reads. A file of the name that the emulated
/// C: has, the one GDI read where it read the font there, wins over the
/// one shown (`DiskController::set_system_files`). Should a program
/// delete it, the copy shows, as GDI goes on drawing the font from it.
pub fn font_files(bus: &mut Bus) -> Vec<(String, Bytes)> {
    (0..WINDOWS_NAMES.len())
        .filter_map(|style| {
            let o = of_bus(bus, style)?;
            let data = if o.id == 0 {
                unhinted::liberation(style)
            } else {
                kept(&o)
            };
            Some((WINDOWS_NAMES[style].to_ascii_uppercase(), Bytes::Borrowed(data)))
        })
        .collect()
}

impl Outline {
    /// Whether it is a font of Liberation's, which stand in for Arial,
    /// Times New Roman and Courier New.
    pub fn is_liberation(&self) -> bool {
        self.liberation.is_some()
    }
}

/// The font file that GetFontData gives for the font drawn from `o`: the
/// one it was read from, or for Liberation the one without its hinting
/// that C:\WINDOWS\FONTS shows (`font_files`).
pub fn file(o: &Outline) -> &[u8] {
    match o.liberation {
        Some(style) => unhinted::liberation(style),
        None => &o.ttf.data,
    }
}

/// The bytes of the font file `o` was read from, kept for the rest of
/// the run: each program's C:\WINDOWS\FONTS shows them without a copy.
fn kept(o: &Outline) -> &'static [u8] {
    thread_local! {
        static KEPT: std::cell::RefCell<std::collections::HashMap<u64, &'static [u8]>> =
            Default::default();
    }
    KEPT.with(|kept| {
        *kept
            .borrow_mut()
            .entry(o.id)
            .or_insert_with(|| Box::leak(o.ttf.data.clone().into_boxed_slice()))
    })
}

/// The font `style` from the places the setting names, the first that
/// has a file GDI can draw of its family and style.
fn find(bus: &mut Bus, style: usize) -> Option<Rc<Outline>> {
    match bus.win32.outlines.setting.clone() {
        Win32Fonts::Liberation => None,
        Win32Fonts::Folder(dir) => from_host(&dir, style),
        Win32Fonts::Auto => from_drive(bus, style).or_else(|| {
            if crate::deterministic::active() {
                return None;
            }
            host_folders().iter().find_map(|dir| from_host(dir, style))
        }),
    }
}

/// The font `style` from the emulated C:'s fonts folder: a file the
/// drive has there, not one the machine shows (`font_files`).
fn from_drive(bus: &mut Bus, style: usize) -> Option<Rc<Outline>> {
    use crate::win32::kernel32::path::WINDOWS;
    let path = format!("{WINDOWS}\\FONTS\\{}", WINDOWS_NAMES[style].to_uppercase());
    let data = bus.disk.own_file_data(&path)?;
    if data.size().ok()? > MOST_BYTES {
        return None;
    }
    let bytes = data.read().ok()?.into_owned();
    outline(style, bytes, path)
}

/// The host's fonts folders `auto` looks in after the emulated C:, in
/// that order: none but on the program for Windows and macOS.
fn host_folders() -> Vec<PathBuf> {
    #[cfg(all(feature = "sdl", windows))]
    {
        let windir = std::env::var_os("WINDIR")
            .or_else(|| std::env::var_os("SystemRoot"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        vec![windir.join("Fonts")]
    }
    #[cfg(all(feature = "sdl", target_os = "macos"))]
    {
        vec![
            PathBuf::from("/System/Library/Fonts/Supplemental"),
            PathBuf::from("/Library/Fonts"),
        ]
    }
    #[cfg(not(all(feature = "sdl", any(windows, target_os = "macos"))))]
    {
        Vec::new()
    }
}

/// The font `style` from the host folder `dir`: the file of its Windows
/// or its macOS name, in any case.
fn from_host(dir: &Path, style: usize) -> Option<Rc<Outline>> {
    let names = [WINDOWS_NAMES[style], MAC_NAMES[style]];
    let entries = std::fs::read_dir(dir).ok()?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            names.iter().any(|n| n.eq_ignore_ascii_case(&name))
        })
        .map(|e| e.path())
        .collect();
    // The Windows name first, as the order of `names` has it.
    paths.sort_by_key(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        name.as_deref() != Some(WINDOWS_NAMES[style])
    });
    paths.into_iter().find_map(|path| {
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MOST_BYTES {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        outline(style, bytes, path.display().to_string())
    })
}

/// The font file `bytes`, read at `from`, as the outlines of the font
/// `style`: None unless it is a TrueType font GDI can draw, of the
/// style's family, bold and italic as the style is.
fn outline(style: usize, bytes: Vec<u8>, from: String) -> Option<Rc<Outline>> {
    let id = hash_of(&bytes);
    let ttf = Ttf::parse(bytes, 0)?;
    let (bold, italic) = (style & 1 != 0, style & 2 != 0);
    if !ttf.face.eq_ignore_ascii_case(FAMILIES[style / 4])
        || (ttf.weight >= 600) != bold
        || ttf.italic != italic
    {
        return None;
    }
    Some(Rc::new(Outline {
        ttf,
        id,
        liberation: None,
        from,
    }))
}

/// The East Asian code pages, in `Outlines::east_asian`'s order: each
/// one's number, its bit of a FONTSIGNATURE's code pages, and the files
/// of the fonts that Windows 98 of its language has for it.
const EAST_ASIAN: [(u32, u32, &[&str]); 4] = [
    (932, 1 << 17, &["MSGOTHIC.TTC", "MSMINCHO.TTC"]),
    (936, 1 << 18, &["SIMSUN.TTC", "SIMSUN.TTF", "SIMHEI.TTF"]),
    (949, 1 << 19, &["GULIM.TTC", "BATANG.TTC", "GULIM.TTF"]),
    (950, 1 << 20, &["MINGLIU.TTC", "MINGLIU.TTF"]),
];

/// The font of the text whose East Asian characters are drawn: its face,
/// weight and slant, which pick among the program's own fonts.
pub struct Asked<'a> {
    pub face: &'a str,
    pub weight: i32,
    pub italic: bool,
}

/// The TrueType font that draws the characters of the East Asian code
/// page `page` that a font lacks. The program's own fonts come first,
/// those it added (`AddFontResource`, in `added`) that have the code
/// page: the one of the face, weight and slant `asked` for, as GDI
/// realizes an added font (`font::added_truetype`), else the first.
/// They are looked at on each call, so a font added or removed since
/// counts, and a program's fonts never draw the next program's text.
/// Else Windows' own file for the code page in the emulated C:'s
/// C:\WINDOWS\FONTS, looked for the first time it is asked for and not
/// with the setting `liberation`. None where there is neither: `cjk`
/// draws those characters then. The log gets a line naming the font.
pub fn east_asian(
    cpu: &mut Cpu,
    page: u32,
    asked: &Asked,
    added: &[Rc<Ttf>],
) -> Option<Rc<Outline>> {
    let i = EAST_ASIAN.iter().position(|&(p, ..)| p == page)?;
    let (_, bit, names) = EAST_ASIAN[i];
    let own: Vec<&Rc<Ttf>> = added.iter().filter(|t| t.code_pages & bit != 0).collect();
    let pick = own
        .iter()
        .filter(|t| t.face.eq_ignore_ascii_case(asked.face))
        .min_by_key(|t| ((t.weight - asked.weight).abs(), t.italic != asked.italic))
        .or(own.first());
    if let Some(o) = pick.and_then(|t| added_outline(cpu, page, t)) {
        return Some(o);
    }
    if let Some(found) = &cpu.bus.win32.outlines.east_asian[i] {
        return found.clone();
    }
    let found = if cpu.bus.win32.outlines.setting == Win32Fonts::Liberation {
        None
    } else {
        names
            .iter()
            .find_map(|name| east_asian_file(cpu, name, bit))
    };
    if let Some(o) = &found {
        let line = format!("[W32] GDI: code page {page} is drawn from {}", o.from);
        cpu.bus.log_string(&line);
    }
    cpu.bus.win32.outlines.east_asian[i] = Some(found.clone());
    found
}

/// The outlines of the program's font `t`, made the first time the code
/// page `page` is drawn from it, and kept until the program ends.
fn added_outline(cpu: &mut Cpu, page: u32, t: &Rc<Ttf>) -> Option<Rc<Outline>> {
    let kept = &cpu.bus.win32.outlines.added;
    if let Some((_, o)) = kept.iter().find(|(k, _)| Rc::ptr_eq(k, t)) {
        return Some(o.clone());
    }
    let ttf = Ttf::parse(t.data.clone(), t.index)?;
    let o = Rc::new(Outline {
        id: hash_of_font(&t.data, t.index),
        ttf,
        liberation: None,
        from: format!("the program's font {}", t.full_name),
    });
    let line = format!("[W32] GDI: code page {page} is drawn from {}", o.from);
    cpu.bus.log_string(&line);
    cpu.bus.win32.outlines.added.push((t.clone(), o.clone()));
    Some(o)
}

/// The first font of the file `name` in the emulated C:'s fonts folder
/// that has the code page of the FONTSIGNATURE bit `bit`.
fn east_asian_file(cpu: &mut Cpu, name: &str, bit: u32) -> Option<Rc<Outline>> {
    use crate::win32::kernel32::path::WINDOWS;
    let path = format!("{WINDOWS}\\FONTS\\{name}");
    let data = cpu.bus.disk.file_data(&path)?;
    if data.size().ok()? > MOST_BYTES {
        return None;
    }
    let bytes = data.read().ok()?.into_owned();
    let ttf = Ttf::first_of_file(&bytes, |t| t.code_pages & bit != 0)?;
    Some(Rc::new(Outline {
        id: hash_of_font(&bytes, ttf.index),
        ttf,
        liberation: None,
        from: path,
    }))
}

/// A hash of a font file's bytes, never 0 (Liberation's `Outline::id`).
fn hash_of(bytes: &[u8]) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish() | 1
}

/// A hash of the font `index` of a file's bytes, never 0.
fn hash_of_font(bytes: &[u8], index: u32) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    index.hash(&mut hasher);
    hasher.finish() | 1
}

#[cfg(test)]
mod tests {
    use super::super::ttf::{Metrics, SizeKey, sample};
    use super::*;

    /// A folder of the host for a test, made anew with `files`.
    fn folder(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rust-dos-outlines-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, bytes) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        dir
    }

    #[test]
    fn every_liberation_font_reads_in_its_style() {
        for style in 0..12 {
            let o = liberation(style).unwrap();
            assert_eq!(o.id, 0);
            assert_eq!(o.ttf.weight >= 600, style & 1 != 0, "{style}");
            assert_eq!(o.ttf.italic, style & 2 != 0, "{style}");
        }
    }

    /// A folder with files for some fonts: its regular Arial, in
    /// capitals, is read; a bold Arial that is a regular font, a Times
    /// New Roman that isn't a font, and the fonts with no file, aren't.
    #[test]
    fn each_file_of_a_folder_is_taken_or_left_on_its_own() {
        let arial = sample("Arial", false);
        let dir = folder(
            "folder",
            &[
                ("ARIAL.TTF", &arial),
                ("arialbd.ttf", &arial),
                ("times.ttf", b"not a font"),
            ],
        );
        let regular = from_host(&dir, 0).unwrap();
        assert_ne!(regular.id, 0);
        assert_eq!(regular.ttf.face, "Arial");
        assert!(regular.from.ends_with("ARIAL.TTF"), "{}", regular.from);
        for style in [1, 2, 3, 4, 8] {
            assert!(from_host(&dir, style).is_none(), "{style}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `auto` reads the emulated C:'s C:\WINDOWS\FONTS, and in a
    /// deterministic run nothing of the host's: the fonts C: lacks are
    /// Liberation's. The setting outlasts the end of a program. A machine
    /// without settings, as the tests make them, draws with Liberation
    /// whatever C: has, and so does `liberation`.
    #[test]
    fn auto_reads_c_and_a_deterministic_run_not_the_host() {
        let arial = sample("Arial", false);
        let c = folder("drive", &[("WINDOWS/FONTS/ARIAL.TTF", &arial)]);
        let _mode = crate::deterministic::Deterministic::new(crate::deterministic::default_start());
        let mut cpu = Cpu::new(c.clone());
        assert_eq!(of(&mut cpu, 0).unwrap().id, 0);
        cpu.bus.win32.outlines.set(&Win32Fonts::Auto);
        let drawn = of(&mut cpu, 0).unwrap();
        assert_ne!(drawn.id, 0);
        assert!(drawn.from.ends_with("ARIAL.TTF"), "{}", drawn.from);
        for style in 1..12 {
            assert_eq!(of(&mut cpu, style).unwrap().id, 0, "{style}");
        }
        // The setting and the fonts read outlast the programs. Those drawn
        // from Liberation are looked for again, as a setup may have copied
        // their files since.
        cpu.bus.win32.reset();
        let kept = &cpu.bus.win32.outlines.fonts;
        assert!(kept[0].is_some() && kept[1..].iter().all(Option::is_none));
        assert_eq!(of(&mut cpu, 0).unwrap().id, drawn.id);
        cpu.bus.win32.outlines.set(&Win32Fonts::Liberation);
        assert_eq!(of(&mut cpu, 0).unwrap().id, 0);
        let _ = std::fs::remove_dir_all(&c);
    }

    /// With Liberation, C:\WINDOWS\FONTS shows the twelve files under
    /// Windows' names in capitals, each Liberation's of its style without
    /// its hinting.
    #[test]
    fn the_fonts_folder_shows_liberation_unhinted() {
        let c = folder("shown", &[]);
        let mut cpu = Cpu::new(c.clone());
        let files = font_files(&mut cpu.bus);
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        let upper: Vec<String> = WINDOWS_NAMES.iter().map(|n| n.to_uppercase()).collect();
        assert_eq!(names, upper);
        for (style, (_, data)) in files.iter().enumerate() {
            assert_eq!(&data[..], unhinted::liberation(style), "{style}");
        }
        let _ = std::fs::remove_dir_all(&c);
    }

    /// With `auto`, C:\WINDOWS\FONTS shows the file GDI read each font
    /// from: the emulated C:'s own ARIAL.TTF, which the drive's file
    /// takes the place of while it is there, and Liberation's without its
    /// hinting for the others. GDI reads only the drive's files: the files
    /// shown, which a program opens there, don't count as Windows' own
    /// when the next program's fonts are looked for.
    #[test]
    fn the_drives_fonts_win_and_the_shown_ones_arent_read_back() {
        let arial = sample("Arial", false);
        let c = folder("own", &[("WINDOWS/FONTS/ARIAL.TTF", &arial)]);
        let _mode = crate::deterministic::Deterministic::new(crate::deterministic::default_start());
        let mut cpu = Cpu::new(c.clone());
        cpu.bus.win32.outlines.set(&Win32Fonts::Auto);
        let files = font_files(&mut cpu.bus);
        assert_eq!(files.len(), 12);
        assert_eq!(files[0].0, "ARIAL.TTF");
        assert_eq!(&files[0].1[..], &arial[..]);
        cpu.bus.disk.set_system_files("C:\\WINDOWS\\FONTS", files);
        assert!(!cpu.bus.disk.is_system_entry("C:\\WINDOWS\\FONTS\\ARIAL.TTF"));
        assert!(cpu.bus.disk.is_system_entry("C:\\WINDOWS\\FONTS\\ARIALBD.TTF"));
        let shown = cpu.bus.disk.file_data("C:\\WINDOWS\\FONTS\\ARIALBD.TTF").unwrap();
        assert_eq!(&shown.read().unwrap()[..], unhinted::liberation(1));
        let own = cpu.bus.disk.file_data("C:\\WINDOWS\\FONTS\\ARIAL.TTF").unwrap();
        assert_eq!(&own.read().unwrap()[..], &arial[..]);
        cpu.bus.win32.reset();
        assert_eq!(of(&mut cpu, 1).unwrap().id, 0);
        assert_eq!(of(&mut cpu, 0).unwrap().from, "C:\\WINDOWS\\FONTS\\ARIAL.TTF");
        let _ = std::fs::remove_dir_all(&c);
    }

    /// The bundled file cut short at many places, or with a run of bytes
    /// changed, is refused or drawn, without a panic.
    #[test]
    fn a_broken_font_file_is_refused_or_drawn_without_a_panic() {
        let whole = truetype::outlines(0);
        let s = truetype::at(0, 13, 13);
        let m = Metrics {
            key: SizeKey {
                ppem: 13,
                x_ppem: 13,
                bold: false,
            },
            height: s.height,
            ascent: s.ascent,
            internal: s.internal,
            external: s.external,
            average: s.average,
            max: s.max,
        };
        let mut files: Vec<Vec<u8>> = (0..64)
            .map(|i| whole[..whole.len() * i / 64].to_vec())
            .collect();
        for i in 0..64 {
            let mut b = whole.to_vec();
            let at = b.len() * i / 64;
            let end = (at + 256).min(b.len());
            for x in &mut b[at..end] {
                *x ^= 0xA5;
            }
            files.push(b);
        }
        for bytes in files {
            if let Some(t) = Ttf::parse(bytes, 0) {
                t.draw(&m, |b| Some(b as u32));
            }
        }
    }
}
