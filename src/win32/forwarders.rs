//! DLLs of the built-in Windows whose every export forwards to another
//! DLL. Windows 95 and 98 ship older C runtimes in the system directory
//! beside MSVCRT.DLL: CRTDLL.DLL, the one Windows NT 3.1 and its tools
//! came with, MSVCRT20.DLL (Visual C++ 2), which Windows 95's own
//! MFC30.DLL uses, and MSVCRT40.DLL (Visual C++ 4). Programs and DLLs
//! built with those compilers import them: Microsoft's Reality Lab DLLs,
//! which Warhammer: Shadow of the Horned Rat brings, import
//! MSVCRT20.DLL, and Diablo's STORM.DLL imports CRTDLL.DLL.
//!
//! Each is a file in the system directory (dll_files.rs) whose exports
//! are forwarders to the built-in MSVCRT.DLL's. Windows' own three are C
//! runtimes of their own, with their own heap and file table. The loader
//! loads these as any DLL file, follows their forwarders and loads
//! MSVCRT.DLL for them, so GetModuleHandle and GetModuleFileName know
//! each DLL by its own name. Their functions share MSVCRT's state, its
//! heap and its files, which a program only notices when it hands a FILE
//! or a block from one runtime to the other and expects it refused.
//!
//! They export what MSVCRT.DLL exports by name. CRTDLL.DLL also has names
//! of its own (`own`): `__GetMainArgs`, the runtime's variables, such as
//! `_environ_dll`, and `_stat` and `_fstat`, whose `struct _stat` is 32
//! bytes with a 16-bit st_dev and st_rdev, where MSVCRT's is 36. The
//! built-in MSVCRT.DLL has these functions, and the variables it lacks
//! itself, for CRTDLL.DLL alone. MSVCRT20.DLL also has Visual C++ 2's
//! iostream classes, which the built-in MSVCRT.DLL carries for it and
//! MSVCIRT.DLL (msvcrt/iostream.rs); CRTDLL and MSVCRT40 leave them out.
//! MSVCIRT.DLL, the iostream library of Visual C++ 4.2 and later, forwards
//! those classes and its own copy of the C++ `exception` class, a small
//! part of the names of Windows 98 SE's file, under the ordinals that file
//! gives them. A program that imports one of the functions left out, or one
//! MSVCRT.DLL doesn't have, such as the iostream classes Visual C++ 4.0 put
//! in MSVCRT40.DLL, or the `logic_error` class and the iostream members
//! MSVCIRT.DLL has and the built-in classes don't, gets a stub for it that
//! ends the program when called and names the function, as an import of a
//! built-in DLL's missing function does (`loader::bind_imports`).

use super::loader::SYSTEM_DIR;
use super::stubs::{DLLS, find_dll};
use super::version::WindowsVersion;
use crate::bus::Bus;
use rust_dos_pe as pe;

/// A DLL that forwards every export to the built-in DLL `to`.
pub struct Forwarder {
    /// Its file name.
    pub name: &'static str,
    /// Where it asks to be loaded.
    pub base: u32,
    /// The built-in DLL its exports go to.
    pub to: &'static str,
    /// Exports of its own names, each with the name in `to` it goes to.
    /// One of them also wins over an export of `to` with its name.
    pub own: &'static [(&'static str, &'static str)],
    /// Whether it has the old iostream classes.
    pub iostream: Iostream,
    /// Its export list, `ordinals/<dll>.txt`, as Windows has the DLL:
    /// then it exports only the functions and variables the list names,
    /// under their ordinals there. Without one it exports them numbered
    /// from 1 in the order of their names.
    pub ordinals: Option<&'static str>,
    /// Whether the built-in Windows 98 shows the file and the built-in
    /// Windows 95 doesn't.
    pub windows_98: bool,
    /// Whether a DLL of its name in the `windows_dll_folder` folder is
    /// loaded in its place, the system directory then showing no file of it
    /// (dll_files.rs): MSVCIRT.DLL forwards a small part of the exports of
    /// Windows 98 SE's, and the folder's, such as Wine's, can have them
    /// all. The files of CRTDLL.DLL, MSVCRT20.DLL and MSVCRT40.DLL show
    /// even where the folder has a DLL of their name.
    pub folder_first: bool,
}

impl Forwarder {
    /// The export of `to` that its export `name` goes to.
    fn target(&self, name: &'static str) -> &'static str {
        let own = self.own.iter().find(|(own, _)| *own == name);
        own.map_or(name, |(_, target)| target)
    }
}

/// Which of the old iostream library's exports of the built-in MSVCRT.DLL
/// a forwarder has (msvcrt/iostream.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Iostream {
    /// None of them.
    Without,
    /// Them besides the C runtime, as MSVCRT20.DLL, but for the standard
    /// streams and the members of their classes, `istream_withassign`
    /// and `ostream_withassign`: the built-in MSVCRT.DLL has them as
    /// Windows 98 SE's MSVCIRT.DLL lays them out, and MSVCRT20.DLL's
    /// weren't probed.
    With,
    /// Them and the C++ `exception` class alone, as MSVCIRT.DLL, which
    /// has a copy of that class of its own: laid out and behaving as
    /// MSVCRT.DLL's, but with a vtable of its own, where the forwarded
    /// `??_7exception@@6B@` is MSVCRT.DLL's (fixtures/probe-msvcirt-
    /// streams).
    Only,
}

/// CRTDLL.DLL's `_stat` and `_fstat`, its startup function and its names
/// for the runtime's variables. The built-in MSVCRT.DLL shares its
/// variables with it, so `__argc_dll`, `__argv_dll` and `_pgmptr_dll` have
/// their values before `__GetMainArgs`, which fills them in on Windows.
static CRTDLL_OWN: &[(&str, &str)] = &[
    ("_HUGE_dll", "_HUGE"),
    ("__GetMainArgs", "__GetMainArgs"),
    ("__argc_dll", "__argc"),
    ("__argv_dll", "__argv"),
    ("__mb_cur_max_dll", "__mb_cur_max"),
    ("_acmdln_dll", "_acmdln"),
    ("_aexit_rtn_dll", "_aexit_rtn_dll"),
    ("_basemajor_dll", "_basemajor_dll"),
    ("_baseminor_dll", "_baseminor_dll"),
    ("_baseversion_dll", "_baseversion_dll"),
    ("_commode_dll", "_commode"),
    ("_cpumode_dll", "_cpumode_dll"),
    ("_daylight_dll", "_daylight"),
    ("_environ_dll", "_environ"),
    ("_fileinfo_dll", "_fileinfo"),
    ("_fmode_dll", "_fmode"),
    ("_fstat", "_fstat_crtdll"),
    ("_osmajor_dll", "_osmajor_dll"),
    ("_osminor_dll", "_osminor_dll"),
    ("_osmode_dll", "_osmode_dll"),
    ("_osver_dll", "_osver"),
    ("_osversion_dll", "_osversion_dll"),
    ("_pctype_dll", "_pctype"),
    ("_pgmptr_dll", "_pgmptr"),
    ("_pwctype_dll", "_pwctype"),
    ("_stat", "_stat_crtdll"),
    ("_sys_nerr_dll", "_sys_nerr"),
    ("_timezone_dll", "_timezone"),
    ("_winmajor_dll", "_winmajor"),
    ("_winminor_dll", "_winminor"),
    ("_winver_dll", "_winver"),
];

pub static FORWARDERS: &[Forwarder] = &[
    Forwarder {
        name: "CRTDLL.DLL",
        base: 0xBF4C_0000,
        to: "MSVCRT.DLL",
        own: CRTDLL_OWN,
        iostream: Iostream::Without,
        ordinals: None,
        windows_98: false,
        folder_first: false,
    },
    Forwarder {
        name: "MSVCRT20.DLL",
        base: 0xBF54_0000,
        to: "MSVCRT.DLL",
        own: &[],
        iostream: Iostream::With,
        ordinals: None,
        windows_98: false,
        folder_first: false,
    },
    Forwarder {
        name: "MSVCRT40.DLL",
        base: 0xBF56_0000,
        to: "MSVCRT.DLL",
        own: &[],
        iostream: Iostream::Without,
        ordinals: None,
        windows_98: false,
        folder_first: false,
    },
    // The iostream library of Visual C++ 4.2 and later, which Windows 98
    // SE has in its system directory (4.20.0.6164); DirectX 9's
    // PSISDECD.DLL imports it. The built-in Windows 98 first edition
    // shows it too and Windows 95 doesn't, which no probe backs (#4854).
    Forwarder {
        name: "MSVCIRT.DLL",
        base: 0xBF2C_0000,
        to: "MSVCRT.DLL",
        own: &[],
        iostream: Iostream::Only,
        ordinals: Some(include_str!("ordinals/msvcirt_dll.txt")),
        windows_98: true,
        folder_first: true,
    },
];

/// The forwarders whose files Windows `version` has.
pub fn of(version: WindowsVersion) -> impl Iterator<Item = &'static Forwarder> {
    FORWARDERS
        .iter()
        .filter(move |f| !f.windows_98 || version.is_98())
}

/// Whether the module file at `path` is one of these files as the
/// system directory shows it, rather than a DLL of the same name that a
/// program put on the drive.
pub(super) fn is_shown(bus: &Bus, path: &str) -> bool {
    let Some((dir, name)) = path.rsplit_once('\\') else {
        return false;
    };
    dir.eq_ignore_ascii_case(SYSTEM_DIR)
        && FORWARDERS.iter().any(|f| f.name.eq_ignore_ascii_case(name))
        && bus.disk.is_system_entry(path)
}

/// RT_VERSION, the version resource's name, and the language it is in.
const RT_VERSION: u16 = 16;
const VS_VERSION_INFO: u16 = 1;
const LANG_ENGLISH_US: u16 = 0x0409;

/// The file of the forwarder `f` as `version` of Windows has it: every
/// function and variable the built-in DLL it forwards to exports by name
/// under that version, but for CRTDLL's own and, unless `f` has them, the
/// iostream classes, with `f.own`'s in the place of those of their names,
/// numbered from 1 in the order of their names, and its version resource.
pub fn file(f: &Forwarder, version: WindowsVersion) -> Vec<u8> {
    let target = DLLS[find_dll(f.to).expect("a forwarder's DLL is built in")];
    let module = f.to.strip_suffix(".DLL").unwrap_or(f.to);
    let apis = target
        .apis
        .iter()
        .filter(|a| a.ordinal != 0 && super::version::exports(version, target.name, a.name))
        .map(|a| a.name);
    let vars = target
        .vars
        .iter()
        .filter(|v| v.ordinal != 0)
        .map(|v| v.name);
    let mut names: Vec<&str> = apis
        .chain(vars)
        .filter(|name| !super::msvcrt::is_crtdlls(name))
        .filter(|name| match f.iostream {
            Iostream::Without => !super::msvcrt::is_iostream(name),
            Iostream::With => !name.contains("_withassign@@"),
            Iostream::Only => {
                super::msvcrt::is_iostream(name)
                    || super::msvcrt::class_of(name) == Some("exception")
            }
        })
        .chain(f.own.iter().map(|(name, _)| *name))
        .collect();
    names.sort_unstable();
    names.dedup();
    let numbered: Vec<(u16, &str)> = match f.ordinals {
        Some(list) => names
            .into_iter()
            .filter_map(|name| Some((listed_ordinal(list, name)?, name)))
            .collect(),
        None => (1..).zip(names).collect(),
    };
    let mut b = pe::Builder::dll(f.base, f.name);
    b.time_stamp(super::stubs::time_stamp(f.name));
    for (ordinal, name) in numbered {
        let to = f.target(name);
        b.export_forward(Some(name), ordinal, &format!("{module}.{to}"));
    }
    let resource = super::verdll::builtin_version(f.name, version);
    b.resource(RT_VERSION, VS_VERSION_INFO, LANG_ENGLISH_US, &resource);
    b.build()
}

/// The ordinal the export list `list` gives `name`.
fn listed_ordinal(list: &str, name: &str) -> Option<u16> {
    list.lines().find_map(|line| {
        let (ordinal, listed) = line.split_once(' ')?;
        (listed == name).then(|| ordinal.parse().ok()).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A forwarder's header has a time stamp, which the loader copies into
    /// the import descriptors bound to it: a descriptor with 0 there reads
    /// as unbound (#3636).
    #[test]
    fn every_forwarder_has_a_time_stamp() {
        for f in FORWARDERS {
            let file = file(f, WindowsVersion::Win98Se);
            let pe = u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()) as usize;
            let stamp = u32::from_le_bytes(file[pe + 8..pe + 12].try_into().unwrap());
            assert_ne!(stamp, 0, "{}", f.name);
        }
    }

    /// Every export of a forwarder is a forwarder to MSVCRT's function
    /// of the same name, or the one `own` gives, and MSVCRT exports each.
    /// CRTDLL's own names are in no other forwarder.
    #[test]
    fn every_export_forwards_to_msvcrt() {
        let msvcrt =
            super::super::stubs::image(find_dll("MSVCRT.DLL").unwrap(), WindowsVersion::Win98Se);
        let msvcrt = msvcrt.exports().unwrap().unwrap();
        for f in FORWARDERS {
            let image = pe::Image::load(&file(f, WindowsVersion::Win98Se)).unwrap();
            assert_eq!(image.headers.image_base, f.base);
            let exports = image.exports().unwrap().unwrap();
            assert_eq!(exports.name, f.name);
            let c_runtime = f.iostream != Iostream::Only;
            assert_eq!(exports.by_name("malloc").is_some(), c_runtime, "{}", f.name);
            for own in ["__GetMainArgs", "_osmajor_dll", "_stat_crtdll"] {
                let there = f.name == "CRTDLL.DLL" && own != "_stat_crtdll";
                assert_eq!(exports.by_name(own).is_some(), there, "{} {own}", f.name);
            }
            for e in &exports.exports {
                let name = e.name.as_deref().unwrap();
                let own = f.own.iter().find(|(own, _)| *own == name);
                let name = own.map_or(name, |(_, target)| target);
                assert_eq!(
                    e.target,
                    pe::ExportTarget::Forwarder(format!("MSVCRT.{name}")),
                    "{}",
                    f.name
                );
                assert!(msvcrt.by_name(name).is_some(), "MSVCRT has no {name}");
            }
        }
    }

    /// CRTDLL.DLL forwards each of the twenty functions Diablo's
    /// STORM.DLL imports from it, under Windows 95 and 98, and those
    /// DirectX 1's DXSETUP.EXE does.
    #[test]
    fn crtdll_has_storms_imports() {
        const STORM: [&str; 20] = [
            "_fullpath",
            "strtoul",
            "toupper",
            "_vsnprintf",
            "_CIpow",
            "qsort",
            "_ftol",
            "memmove",
            "_stricmp",
            "strstr",
            "strpbrk",
            "strtol",
            "_strnicmp",
            "strncmp",
            "_purecall",
            "_strupr",
            "wcslen",
            "wcstombs",
            "setlocale",
            "vsprintf",
        ];
        const DXSETUP: [&str; 11] = [
            "_acmdln_dll",
            "_XcptFilter",
            "_amsg_exit",
            "_except_handler2",
            "_exit",
            "_initterm",
            "__GetMainArgs",
            "exit",
            "_commode_dll",
            "_fmode_dll",
            "_aexit_rtn_dll",
        ];
        let crtdll = FORWARDERS.iter().find(|f| f.name == "CRTDLL.DLL").unwrap();
        for version in [WindowsVersion::Win95, WindowsVersion::Win98Se] {
            let image = pe::Image::load(&file(crtdll, version)).unwrap();
            let exports = image.exports().unwrap().unwrap();
            for name in STORM.iter().chain(&DXSETUP) {
                assert!(exports.by_name(name).is_some(), "{name}, {version:?}");
            }
        }
    }

    /// MSVCRT20.DLL forwards the 31 iostream functions DUKDLL95.DLL, the
    /// Duck video codec DLL of Magic: The Gathering - BattleMage, imports
    /// from it; CRTDLL.DLL and MSVCRT40.DLL have none of the classes.
    #[test]
    fn msvcrt20_has_the_iostream_classes_dukdll95_imports() {
        const DUKDLL95: [&str; 31] = [
            "??2@YAPAXI@Z",
            "??3@YAXPAX@Z",
            "?hex@@YAAAVios@@AAV1@@Z",
            "?dec@@YAAAVios@@AAV1@@Z",
            "?endl@@YAAAVostream@@AAV1@@Z",
            "?ends@@YAAAVostream@@AAV1@@Z",
            "??6ostream@@QAEAAV0@E@Z",
            "??6ostream@@QAEAAV0@PBD@Z",
            "??6ostream@@QAEAAV0@K@Z",
            "??6ostream@@QAEAAV0@H@Z",
            "??6ostream@@QAEAAV0@PBX@Z",
            "??6ostream@@QAEAAV0@G@Z",
            "??6ostream@@QAEAAV0@I@Z",
            "??6ostream@@QAEAAV0@PAVstreambuf@@@Z",
            "?str@strstreambuf@@QAEPADXZ",
            "??0ostrstream@@QAE@PADHH@Z",
            "??1ostrstream@@UAE@XZ",
            "??0ios@@IAE@XZ",
            "??1ios@@UAE@XZ",
            "??0ifstream@@QAE@PBDHH@Z",
            "??1ifstream@@UAE@XZ",
            "?close@ifstream@@QAEXXZ",
            "??0ofstream@@QAE@PBDHH@Z",
            "??1ofstream@@UAE@XZ",
            "?close@ofstream@@QAEXXZ",
            "??0fstream@@QAE@PBDHH@Z",
            "??1fstream@@UAE@XZ",
            "?close@fstream@@QAEXXZ",
            "??0stdiobuf@@QAE@PAU_iobuf@@@Z",
            "??1stdiobuf@@UAE@XZ",
            "?read@istream@@QAEAAV1@PADH@Z",
        ];
        for f in FORWARDERS {
            let image = pe::Image::load(&file(f, WindowsVersion::Win98Se)).unwrap();
            let exports = image.exports().unwrap().unwrap();
            for name in DUKDLL95 {
                let has = exports.by_name(name).is_some();
                // All but `operator new` and `operator delete`, which
                // every one of the three has.
                let class = !matches!(name, "??2@YAPAXI@Z" | "??3@YAXPAX@Z");
                let want = match f.iostream {
                    Iostream::Without => !class,
                    Iostream::With => true,
                    Iostream::Only => class,
                };
                assert_eq!(has, want, "{}: {name}", f.name);
            }
            let cout = exports.by_name("?cout@@3Vostream_withassign@@A").is_some();
            assert_eq!(cout, f.iostream == Iostream::Only, "{}: cout", f.name);
        }
    }

    /// MSVCIRT.DLL forwards the three functions and variables DirectX
    /// 9's PSISDECD.DLL imports from it, `cerr`, `endl` and `operator<<`
    /// of a string, under the ordinals Windows 98 SE's MSVCIRT.DLL gives
    /// them, and each of its exports has the ordinal of its name there.
    #[test]
    fn msvcirt_has_what_psisdecd_imports_under_windows_ordinals() {
        let msvcirt = FORWARDERS.iter().find(|f| f.name == "MSVCIRT.DLL").unwrap();
        let list = msvcirt.ordinals.unwrap();
        let image = pe::Image::load(&file(msvcirt, WindowsVersion::Win98Se)).unwrap();
        let exports = image.exports().unwrap().unwrap();
        for (name, ordinal) in [
            ("?cerr@@3Vostream_withassign@@A", 251),
            ("?endl@@YAAAVostream@@AAV1@@Z", 272),
            ("??6ostream@@QAEAAV0@PBD@Z", 147),
        ] {
            let e = exports.by_name(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(e.ordinal, ordinal, "{name}");
        }
        for e in &exports.exports {
            let name = e.name.as_deref().unwrap();
            assert_eq!(listed_ordinal(list, name), Some(e.ordinal), "{name}");
        }
        assert!(of(WindowsVersion::Win95).all(|f| f.name != "MSVCIRT.DLL"));
        assert!(of(WindowsVersion::Win98Se).any(|f| f.name == "MSVCIRT.DLL"));
    }

    /// MSVCIRT.DLL's version resource is Windows 98 SE's file's,
    /// 4.20.0.6164 (fixtures/probe-msvcirt-streams), which a setup
    /// compares before it replaces the file.
    #[test]
    fn msvcirt_has_windows_98_ses_version() {
        let v = super::super::verdll::builtin_version("MSVCIRT.DLL", WindowsVersion::Win98Se);
        let at = v.windows(4).position(|w| w == 0xFEEF_04BDu32.to_le_bytes()).unwrap();
        let word = |i: usize| u32::from_le_bytes(v[at + i..at + i + 4].try_into().unwrap());
        assert_eq!((word(8), word(12)), (4 << 16 | 20, 6164));
    }

    /// MSVCIRT.DLL forwards its copy of the C++ `exception` class, all
    /// nine exports of it, to MSVCRT.DLL's, under the ordinals Windows 98
    /// SE's MSVCIRT.DLL gives them, so a program that imports the class
    /// from it gets no stub; it leaves out `logic_error`, which MSVCRT.DLL
    /// doesn't have.
    #[test]
    fn msvcirt_forwards_its_exception_class_to_msvcrts() {
        let msvcirt = FORWARDERS.iter().find(|f| f.name == "MSVCIRT.DLL").unwrap();
        let image = pe::Image::load(&file(msvcirt, WindowsVersion::Win98Se)).unwrap();
        let exports = image.exports().unwrap().unwrap();
        for (name, ordinal) in [
            ("??0exception@@QAE@ABQBD@Z", 3),
            ("??0exception@@QAE@ABV0@@Z", 4),
            ("??0exception@@QAE@XZ", 5),
            ("??1exception@@UAE@XZ", 67),
            ("??4exception@@QAEAAV0@ABV0@@Z", 87),
            ("??_7exception@@6B@", 152),
            ("??_Eexception@@UAEPAXI@Z", 200),
            ("??_Gexception@@UAEPAXI@Z", 220),
            ("?what@exception@@UBEPBDXZ", 429),
        ] {
            let e = exports.by_name(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(e.ordinal, ordinal, "{name}");
        }
        assert!(exports.by_name("??0logic_error@@QAE@ABQBD@Z").is_none());
    }

    /// The forwarders' images don't overlap each other or a built-in
    /// DLL's.
    #[test]
    fn forwarders_dont_overlap_the_built_in_dlls() {
        let version = WindowsVersion::Win98Se;
        let mut spans: Vec<(u32, u32, &str)> = (0..DLLS.len())
            .map(|i| {
                let size = super::super::stubs::image(i, version).headers.size_of_image;
                (DLLS[i].base, DLLS[i].base + size, DLLS[i].name)
            })
            .collect();
        for f in FORWARDERS {
            let size = pe::Image::load(&file(f, version))
                .unwrap()
                .headers
                .size_of_image;
            spans.push((f.base, f.base + size, f.name));
        }
        spans.sort();
        for pair in spans.windows(2) {
            let ((_, end, a), (start, _, b)) = (pair[0], pair[1]);
            assert!(
                end <= start,
                "{a} ends at {end:08X}, past {b}'s base {start:08X}"
            );
        }
    }
}
