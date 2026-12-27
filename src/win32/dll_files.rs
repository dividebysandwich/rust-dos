//! The built-in DLLs as files in the system directory, C:\WINDOWS\SYSTEM,
//! as Windows has its DLLs there: programs and setups that look for a DLL
//! by its file (open it, GetFileAttributes, FindFirstFile) find the ones
//! LoadLibrary would load, GLIDE2X.DLL and GLIDE3X.DLL with a 3dfx
//! card. MPROFILE.EXE, Xenocracy's hardware profiler, opens
//! C:\WINDOWS\SYSTEM\GLIDE2X.DLL to tell whether the machine has Glide.
//!
//! Each file is a PE image of the DLL: its headers, sections and export
//! directory as the DLL is mapped in a process, with the functions the
//! version of Windows has, and the version resource GetFileVersionInfo
//! gives for it. DOS shows them in the directory (disk/system_files.rs);
//! a file of the same name on the drive wins over one, and writing to
//! one makes such a file.
//!
//! CRTDLL.DLL, MSVCRT20.DLL and MSVCRT40.DLL are there too, as files
//! whose exports forward to MSVCRT.DLL (forwarders.rs), which the loader
//! loads as any DLL file.
//!
//! So are the 16-bit system modules (win16/builtin.rs), all of them in
//! the system directory as on Windows 95 and 98: KRNL386.EXE, USER.EXE,
//! GDI.EXE, MMSYSTEM.DLL and the others, each an NE file with the
//! module's name, its exports and a version resource. AAPLAY.DLL, the
//! Autodesk Animator player, looks for MMSYSTEM.DLL there with OpenFile.
//! Loading one, by its name or its path, binds the built-in module.
//!
//! Which DLLs are there is the loader's call (`loader::builtin_for`), so
//! LoadLibrary and the files agree. They follow the settings: `sync` runs
//! when the settings are applied, as a program starts and after a save
//! state loads.
//!
//! The Windows directory, C:\WINDOWS, has the programs of Windows that
//! are built in the same way: NOTEPAD.EXE (user32/notepad.rs), which
//! setups run to show a readme, WRITE.EXE (also notepad.rs), which they
//! run to show an RTF readme, REGEDIT.EXE (regedit.rs), which they run
//! to import a registration file, WINHELP.EXE and WINHLP32.EXE
//! (user32/winhelp/program.rs), which a shortcut runs to open a help
//! file, and RUNDLL32.EXE (rundll32.rs), which a shortcut runs to call a
//! function of a DLL. The system directory has REGSVR32.EXE
//! (regsvr32.rs), which setups run to register a DLL, the files of
//! DirectX whose work the built-in DLLs do (directx_files.rs), which
//! DirectX's setups compare with theirs, and the two ADPCM codecs built
//! into MSACM32 (msacm32/codec_files.rs), which Crimson Skies' setup
//! looks for.
//!
//! C:\Program Files\Accessories has WORDPAD.EXE, the same program as
//! WRITE.EXE, which the registry opens .rtf, .doc and .wri files with
//! (`show_wordpad`). From Windows 98 on, C:\Program Files\Internet
//! Explorer has IEXPLORE.EXE (iexplore.rs), which setups find through its
//! App Paths key (`show_iexplore`).
//!
//! C:\WINDOWS\FONTS shows too: every Windows has it, and setups copy
//! their fonts into it without making it. From the start of a program,
//! it has the files of Arial, Times New Roman and Courier New that
//! Windows 98 has there, which programs with a rasterizer of their own
//! read (`show_fonts`).
//!
//! C:\WINDOWS\INF shows as well, empty: Windows keeps its INF files
//! there, and SETUPAPI copies a setup's into it (SetupCopyOEMInfA) and
//! looks for them there.
//!
//! C:\WINDOWS\SYSTEM\IOSUBSYS shows empty too. Windows' I/O supervisor
//! loads the drivers of the disk and CD drives from there (Windows 95
//! DDK, "Device Driver Loading"), and the copy protection of Chrome:
//! SpecForce copies a driver into it without making it (#5530). Windows
//! 98 SE has 16 drivers there. The built-in Windows has none of them and
//! loads none.
//!
//! WIN.INI and SYSTEM.INI show too, which every Windows has in its
//! directory (`INI_FILES`). Rally Challenge's setup copies WIN.INI to
//! start its own INI file, and tries again forever while it isn't there.
//! Each has the sections a Windows 98 SE install starts it with and no
//! keys: the profile functions find each key missing and give its
//! default, as they did without the file, and list the sections. Writing
//! a key makes the file the drive's, as writing to any of these files
//! does.

use super::forwarders;
use super::loader::{self, FONTS_DIR, INF_DIR, IOSUBSYS_DIR, SYSTEM_DIR, WINDOWS_DIR};
use super::stubs::{self, DLLS};
use super::version::WindowsVersion;
use crate::bus::Bus;
use crate::memfs::Bytes;
use crate::win16::builtin as builtin16;

/// WIN.INI and SYSTEM.INI as the Windows directory shows them: the
/// sections Windows 98 SE's setup writes, without their keys.
const INI_FILES: [(&str, &str); 2] = [
    (
        "WIN.INI",
        "[windows]\r\n\r\n[Desktop]\r\n\r\n[intl]\r\n\r\n[fonts]\r\n\r\n\
         [extensions]\r\n\r\n[mci extensions]\r\n\r\n[ports]\r\n",
    ),
    (
        "SYSTEM.INI",
        "[boot]\r\n\r\n[386Enh]\r\n\r\n[drivers]\r\n\r\n[mci]\r\n\r\n\
         [drivers32]\r\n\r\n[boot.description]\r\n",
    ),
];

/// Whether the built-in DLL `name` has no file in the system directory, and
/// no version for the functions that ask for a file's: URLMON.DLL and
/// CTL3D32.DLL. The built-in ones lack functions, and a setup that found
/// Windows 98 SE's version of the file here would leave its own copy out,
/// which the loader takes before the built-in one
/// (`loader::supplied_wins`).
pub(super) fn has_no_file(name: &str) -> bool {
    [super::urlmon::DLL.name, super::ctl3d32::DLL.name].contains(&name)
}

/// The built-in DLLs there are, by their places in `DLLS`.
fn present(bus: &Bus) -> Vec<usize> {
    if !bus.win32.shown() {
        return Vec::new();
    }
    (0..DLLS.len())
        .filter(|&i| !has_no_file(DLLS[i].name))
        .filter(|&i| loader::builtin_for(bus, DLLS[i].name) == Some(i))
        .collect()
}

/// The files of the built-in MSACM32's codecs (msacm32/codec_files.rs)
/// there are: none while the `windows_dll_folder` folder's MSACM32 replaces
/// the built-in one, and none of a name the folder has. OpenDriver loads a
/// codec as LoadLibrary does, which looks on the disks before the folder
/// (`loader::load_module`), so a file shown here would be loaded in place
/// of the folder's codec, and it has no DriverProc.
fn codecs(bus: &Bus) -> Vec<&'static str> {
    if !bus.win32.shown() || loader::builtin_for(bus, super::msacm32::DLL.name).is_none() {
        return Vec::new();
    }
    super::msacm32::codec_files::NAMES
        .into_iter()
        .filter(|name| loader::guest_file(bus, name).is_none())
        .collect()
}

/// The forwarder files there are of Windows `version` (forwarders.rs):
/// none while the built-in Windows is hidden, and none of a name the
/// `windows_dll_folder` folder has that gives way to the folder's DLL
/// (`Forwarder::folder_first`). LoadLibrary looks on the disks before the
/// folder (`loader::load_module`), so a file shown here would be loaded
/// in place of the folder's DLL.
fn forwarder_files(bus: &Bus, version: WindowsVersion) -> Vec<&'static str> {
    if !bus.win32.shown() {
        return Vec::new();
    }
    forwarders::of(version)
        .filter(|f| !f.folder_first || loader::guest_file(bus, f.name).is_none())
        .map(|f| f.name)
        .collect()
}

/// DirectX's files that the system directory shows in place of what the
/// built-in DLLs do (directx_files.rs): none while the built-in Windows
/// is hidden, and no NAT helper of a name the `windows_dll_folder` folder
/// has. LoadLibrary looks on the disks before the folder
/// (`loader::load_module`), so a helper shown here would be loaded in
/// place of the folder's DLL, such as Wine's DPNHPAST.DLL, and it lacks
/// that DLL's exports. Nor is a helper there while the folder's DPNET
/// replaces the built-in one, as the codec files go with MSACM32: the
/// helper's exports jump into the built-in DPNET, which its import of
/// DPNET.DLL would then leave out of the process. The other files stay
/// as main shows them: a DirectX setup reads their versions (#3535), and
/// what it does with a folder's files of their names hasn't been checked.
fn directx(bus: &Bus, version: WindowsVersion) -> Vec<&'static str> {
    if !bus.win32.shown() {
        return Vec::new();
    }
    let dpnet = loader::builtin_for(bus, super::dpnet::DLL.name).is_some();
    super::directx_files::names(version)
        .into_iter()
        .filter(|name| {
            !super::directx_files::is_nat_helper(name)
                || (dpnet && loader::guest_file(bus, name).is_none())
        })
        .collect()
}

/// Show the built-in DLLs there are in the system directory, of the version
/// of Windows the programs see, and the built-in programs and INI files in
/// the Windows directory; none while the built-in Windows is off. While it
/// waits to start on demand (`builtin_windows=auto`, `shown` false), its
/// programs are there only for DOS's EXEC and the shell
/// (`set_exec_programs`): `C:\WINDOWS\NOTEPAD` starts it, and no directory
/// or file of its shows to DOS programs.
pub fn sync(bus: &mut Bus) {
    // WordPad's place depends on the drive, so it is looked for also when
    // the files are the same: a save state's C: can be another one, or
    // have other DOS names.
    show_wordpad(bus);
    show_iexplore(bus);
    let version = super::version::shown(&bus.win32);
    let waits = bus.win32.enabled && !bus.win32.shown();
    let entries = super::dpnet::nathelp::entries(bus);
    let wanted = (
        version,
        present(bus),
        codecs(bus),
        directx(bus, version),
        forwarder_files(bus, version),
        entries,
        waits,
    );
    if bus.win32.dll_files.as_ref() == Some(&wanted) {
        return;
    }
    let shown = bus.win32.shown();
    let mut files: Vec<_> = wanted
        .1
        .iter()
        .map(|&i| (DLLS[i].name.to_string(), stubs::file(i, version).into()))
        .collect();
    let regsvr32: Option<(String, Bytes)> = bus
        .win32
        .enabled
        .then(|| ("REGSVR32.EXE".to_string(), super::regsvr32::file(bus).into()));
    let programs = if bus.win32.enabled { programs(bus) } else { Vec::new() };
    if shown {
        files.extend(regsvr32.clone());
        files.extend(
            forwarders::of(version)
                .filter(|f| wanted.4.contains(&f.name))
                .map(|f| (f.name.to_string(), forwarders::file(f, version).into())),
        );
        files.extend(builtin16::MODULES.iter().enumerate().map(|(i, def)| {
            let resource = super::verdll::builtin16_version(def.file, version);
            (def.file.to_string(), builtin16::file(i, &resource).into())
        }));
        files.extend(wanted.3.iter().map(|&name| {
            let file = super::directx_files::file(name, version, entries);
            (name.to_string(), file.into())
        }));
        files.extend(
            super::msacm32::codec_files::files(version)
                .into_iter()
                .filter(|(name, _)| wanted.2.contains(&name.as_str()))
                .map(|(name, file)| (name, file.into())),
        );
    }
    bus.disk.set_system_files(SYSTEM_DIR, files);
    let exec_only = if waits {
        let at = |dir: &str, (name, data): (String, Bytes)| (format!("{dir}\\{name}"), data);
        let mut exec_only: Vec<_> =
            programs.iter().cloned().map(|p| at(WINDOWS_DIR, p)).collect();
        exec_only.extend(regsvr32.map(|p| at(SYSTEM_DIR, p)));
        exec_only
    } else {
        Vec::new()
    };
    bus.disk.set_exec_programs(exec_only);
    let mut windows = Vec::new();
    if shown {
        windows = programs;
        windows.extend(
            INI_FILES
                .iter()
                .map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())),
        );
    }
    bus.disk.set_system_files(WINDOWS_DIR, windows);
    bus.disk.show_system_dir(FONTS_DIR, shown);
    bus.disk.show_system_dir(INF_DIR, shown);
    bus.disk.show_system_dir(IOSUBSYS_DIR, shown);
    if !shown {
        hide_fonts(bus);
    }
    bus.win32.dll_files = Some(wanted);
}

/// The folder of WordPad on Windows 95 and 98.
pub(super) const ACCESSORIES_DIR: &str = "C:\\Program Files\\Accessories";

/// Show WORDPAD.EXE in its folder where C: has that, which the boot makes
/// (`boot::accessories`); none while the built-in Windows doesn't show.
pub(super) fn show_wordpad(bus: &mut Bus) {
    let mut files = Vec::new();
    if bus.win32.shown() {
        let file = super::user32::notepad::write_file(bus).into();
        files.push(("WORDPAD.EXE".to_string(), file));
    }
    bus.disk.set_long_system_files(ACCESSORIES_DIR, files);
}

/// Take WORDPAD.EXE away, until `show_wordpad`.
pub(super) fn hide_wordpad(bus: &mut Bus) {
    bus.disk.set_long_system_files(ACCESSORIES_DIR, Vec::new());
}

/// Show IEXPLORE.EXE in its folder where C: has that, which the boot makes
/// (`boot::internet_explorer`): from Windows 98 on, while the built-in
/// Windows shows.
pub(super) fn show_iexplore(bus: &mut Bus) {
    let mut files = Vec::new();
    if bus.win32.shown() && super::version::shown(&bus.win32).is_98() {
        let file = super::iexplore::file(bus).into();
        files.push(("IEXPLORE.EXE".to_string(), file));
    }
    bus.disk.set_long_system_files(super::iexplore::DIR, files);
}

/// Take IEXPLORE.EXE away, until `show_iexplore`.
pub(super) fn hide_iexplore(bus: &mut Bus) {
    bus.disk.set_long_system_files(super::iexplore::DIR, Vec::new());
}

/// Take the font files `show_fonts` shows away from C:\WINDOWS\FONTS,
/// which stays as `sync` shows it.
pub fn hide_fonts(bus: &mut Bus) {
    bus.disk.set_system_files(FONTS_DIR, Vec::new());
}

/// Show the font files of Arial, Times New Roman and Courier New
/// (`outlines::font_files`) and Windows 98's standard 96-DPI `.FON` files
/// (`font::system_raster_font_files`) in C:\WINDOWS\FONTS, as a program
/// starts: the fonts are looked for then, so a machine that runs no
/// program of the built-in Windows reads none.
pub fn show_fonts(bus: &mut Bus) {
    if !bus.win32.shown() {
        return;
    }
    let mut files = super::gdi32::outlines::font_files(bus);
    files.extend(super::gdi32::font::system_raster_font_files());
    bus.disk.set_system_files(FONTS_DIR, files);
}

/// The built-in programs of the Windows directory: Explorer, Notepad,
/// Write, RegEdit, RunDLL32 and WinHelp.
fn programs(bus: &Bus) -> Vec<(String, Bytes)> {
    let mut programs = vec![
        ("EXPLORER.EXE".to_string(), super::explorer::file().into()),
        (
            "NOTEPAD.EXE".to_string(),
            super::user32::notepad::file(bus).into(),
        ),
        (
            "WRITE.EXE".to_string(),
            super::user32::notepad::write_file(bus).into(),
        ),
        ("REGEDIT.EXE".to_string(), super::regedit::file(bus).into()),
        (
            "RUNDLL32.EXE".to_string(),
            super::rundll32::file(bus).into(),
        ),
    ];
    let help = super::user32::winhelp::program::file(bus);
    programs.extend(
        super::user32::winhelp::program::FILES
            .iter()
            .map(|name| (name.to_string(), help.clone().into())),
    );
    programs
}

/// The DLLs the system directory shows and the version of Windows they
/// are of, the codec files it shows (`codecs`), DirectX's files it shows
/// (`directx`), the forwarder files it shows (`forwarder_files`), where
/// the NAT helpers' code jumps into DPNET
/// (`dpnet::nathelp::entries`), which a loaded state's older image of
/// DPNET moves, and whether the built-in Windows waits to start on demand
/// (`sync`).
pub(super) type Shown = (
    WindowsVersion,
    Vec<usize>,
    Vec<&'static str>,
    Vec<&'static str>,
    Vec<&'static str>,
    super::directx_files::NatEntries,
    bool,
);

#[cfg(test)]
mod tests {
    use super::super::verdll::{self, Resource};
    use super::*;
    use rust_dos_ne as ne;

    /// Each 16-bit system module's file is an NE file of the module, with
    /// its exports by name and ordinal and a 16-bit version resource, and
    /// is known as a copy of the module's file.
    #[test]
    fn the_16_bit_files_are_their_modules() {
        for (i, def) in builtin16::MODULES.iter().enumerate() {
            let version = verdll::builtin16_version(def.file, WindowsVersion::Win98Se);
            let file = builtin16::file(i, &version);
            let parsed = ne::Module::parse(&file).unwrap();
            assert_eq!(parsed.name(), def.name);
            assert_eq!(parsed.is_dll(), def.library, "{}", def.file);
            for api in def.apis.iter().filter(|a| a.ordinal != 0) {
                let ordinal = parsed.ordinal_of(api.name);
                assert_eq!(ordinal, Some(api.ordinal), "{}", api.name);
                assert!(parsed.entry(api.ordinal).is_some(), "{}", api.name);
            }
            assert_eq!(builtin16::of_file(&file), Some(i), "{}", def.file);
            let Ok(Resource::Ansi(found)) = verdll::find_resource(&file) else {
                panic!("{} has no 16-bit version resource", def.file);
            };
            // The resource table rounds its size up to its alignment.
            assert_eq!(found[..version.len()], version[..], "{}", def.file);
            let root = verdll::parse(&Resource::Ansi(found)).unwrap();
            assert_eq!(root.key, b"VS_VERSION_INFO");
            // dwFileOS: VOS_DOS_WINDOWS16.
            assert_eq!(root.value[32..36], 0x0001_0001u32.to_le_bytes());
        }
    }

    /// A program's own NE file isn't taken for a system module's.
    #[test]
    fn another_file_is_no_system_module() {
        let mut b = ne::Builder::new("COMMDLG", ne::LIBMODULE);
        b.description("COMMDLG.DLL");
        assert_eq!(builtin16::of_file(&b.build()), None);
    }

    /// The codec files give way to the `windows_dll_folder` folder's
    /// codecs, which OpenDriver would otherwise not reach: a codec the
    /// folder has isn't shown, and neither is either one while the folder's
    /// MSACM32 replaces the built-in one. They follow the folder each time
    /// `sync` runs, as the settings change.
    #[test]
    fn the_codec_files_give_way_to_the_folders() {
        let root = std::env::temp_dir().join(format!("rust-dos-acm-{}", std::process::id()));
        let (drive, folder) = (root.join("c"), root.join("dlls"));
        std::fs::create_dir_all(&drive).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let mut cpu = crate::cpu::Cpu::new(drive);
        cpu.bus.win32.enabled = true;
        let shown = |cpu: &mut crate::cpu::Cpu| {
            sync(&mut cpu.bus);
            ["MSADP32.ACM", "IMAADP32.ACM"]
                .map(|name| cpu.bus.disk.is_file(&format!(r"{SYSTEM_DIR}\{name}")))
        };
        assert_eq!(shown(&mut cpu), [true, true]);
        cpu.bus.win32.guest_dlls = Some(folder.clone());
        std::fs::write(folder.join("imaadp32.acm"), b"MZ").unwrap();
        assert_eq!(shown(&mut cpu), [true, false]);
        std::fs::write(folder.join("msacm32.dll"), b"MZ").unwrap();
        cpu.bus.win32.guest_replace = vec!["msacm32".to_string()];
        assert_eq!(shown(&mut cpu), [false, false]);
        cpu.bus.win32.guest_dlls = None;
        assert_eq!(shown(&mut cpu), [true, true]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The NAT helpers give way to the `windows_dll_folder` folder's DLLs
    /// of their names, which LoadLibrary would otherwise not reach, such
    /// as Wine's DPNHPAST.DLL with its DirectPlayNATHelpCreate, and to
    /// the folder's DPNET.DLL where it replaces the built-in one, whose
    /// functions their exports jump to. DirectX's other files stay, and
    /// the helpers follow the folder each time `sync` runs.
    #[test]
    fn the_directx_files_give_way_to_the_folders() {
        let root = std::env::temp_dir().join(format!("rust-dos-dx-{}", std::process::id()));
        let (drive, folder) = (root.join("c"), root.join("dlls"));
        std::fs::create_dir_all(&drive).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let mut cpu = crate::cpu::Cpu::new(drive);
        cpu.bus.win32.enabled = true;
        // Windows 98 SE, whose DirectX 9.0c has the NAT helpers.
        cpu.bus.win32.version = WindowsVersion::Win98Se;
        cpu.bus.win32.os = WindowsVersion::Win98Se;
        let shown = |cpu: &mut crate::cpu::Cpu| {
            sync(&mut cpu.bus);
            ["DPNHPAST.DLL", "DPNHUPNP.DLL", "D3DIM700.DLL"]
                .map(|name| cpu.bus.disk.is_file(&format!(r"{SYSTEM_DIR}\{name}")))
        };
        assert_eq!(shown(&mut cpu), [true, true, true]);
        cpu.bus.win32.guest_dlls = Some(folder.clone());
        assert_eq!(shown(&mut cpu), [true, true, true]);
        std::fs::write(folder.join("dpnhpast.dll"), b"MZ").unwrap();
        assert_eq!(shown(&mut cpu), [false, true, true]);
        // Only the NAT helpers give way: D3DIM700.DLL stays as on main.
        std::fs::write(folder.join("d3dim700.dll"), b"MZ").unwrap();
        assert_eq!(shown(&mut cpu), [false, true, true]);
        // A replacing DPNET takes both helpers away, and only while the
        // folder has it.
        cpu.bus.win32.guest_replace = vec!["dpnet".to_string()];
        assert_eq!(shown(&mut cpu), [false, true, true]);
        std::fs::write(folder.join("dpnet.dll"), b"MZ").unwrap();
        assert_eq!(shown(&mut cpu), [false, false, true]);
        std::fs::remove_file(folder.join("dpnhpast.dll")).unwrap();
        assert_eq!(shown(&mut cpu), [false, false, true]);
        cpu.bus.win32.guest_replace.clear();
        assert_eq!(shown(&mut cpu), [true, true, true]);
        cpu.bus.win32.guest_dlls = None;
        assert_eq!(shown(&mut cpu), [true, true, true]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A NAT helper the drive's own system directory has, as a game's
    /// DirectX setup puts the real ones there (Devastation's installs
    /// DirectX 8.1's), is the one programs open and LoadLibrary loads: the
    /// stand-in gives way to it, as every shown file does to the drive's,
    /// and the other helper's stand-in stays.
    #[test]
    fn the_drives_own_nat_helper_wins_over_the_stand_in() {
        let root = std::env::temp_dir().join(format!("rust-dos-dpnh-{}", std::process::id()));
        let system = root.join("WINDOWS").join("SYSTEM");
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(system.join("dpnhpast.dll"), b"MZ the drive's own").unwrap();
        let mut cpu = crate::cpu::Cpu::new(root.clone());
        cpu.bus.win32.enabled = true;
        cpu.bus.win32.version = WindowsVersion::Win98Se;
        cpu.bus.win32.os = WindowsVersion::Win98Se;
        sync(&mut cpu.bus);
        let mut read = |name: &str| {
            let path = format!(r"{SYSTEM_DIR}\{name}");
            let handle = cpu.bus.disk.open_file(&path, 0, 0).unwrap();
            let bytes = cpu.bus.disk.read_file(handle, 0x100).unwrap();
            assert!(cpu.bus.disk.close_file(handle));
            bytes
        };
        assert_eq!(read("DPNHPAST.DLL"), b"MZ the drive's own");
        let stand_in = read("DPNHUPNP.DLL");
        assert_eq!(stand_in.len(), 0x100);
        assert_eq!(&stand_in[..2], b"MZ");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Standard Windows 95/98 96-DPI .FON files are shown in C:\WINDOWS\FONTS,
    /// AddFontResourceA / RemoveFontResourceA succeed for them (and for Arial)
    /// by full path and by bare file name without duplicating faces, real files
    /// in CWD or C:\WINDOWS\SYSTEM take precedence over virtual stubs, and
    /// empty/directory/non-font system names are rejected.
    #[test]
    fn system_raster_fonts_are_shown_and_added_by_path_or_bare_name() {
        let root = std::env::temp_dir().join(format!("rust-dos-sysfon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = crate::cpu::Cpu::new(root.clone());
        cpu.bus.win32.enabled = true;
        cpu.bus
            .win32
            .processes
            .push(super::super::Process::default());
        sync(&mut cpu.bus);
        show_fonts(&mut cpu.bus);
        for name in [
            "VGASYS.FON",
            "VGAFIX.FON",
            "VGAOEM.FON",
            "SSERIFE.FON",
            "SERIFE.FON",
            "COURE.FON",
            "SMALLE.FON",
            "SYMBOLE.FON",
            "MODERN.FON",
        ] {
            let path = format!(r"{FONTS_DIR}\{name}");
            assert!(cpu.bus.disk.is_file(&path), "{path} missing");
            let data = cpu.bus.disk.file_data(&path).unwrap().read().unwrap();
            assert!(ne::Module::parse(&data).is_ok(), "{path} is not NE");
        }
        let put = |cpu: &mut crate::cpu::Cpu, s: &str| {
            let addr = 0x2000u32;
            let mut bytes = s.as_bytes().to_vec();
            bytes.push(0);
            cpu.bus.guest_write_bytes(addr, &bytes);
            addr
        };
        for arg in [
            r"C:\WINDOWS\FONTS\sserife.fon",
            "sserife.fon",
            "vgasys.fon",
            "arial.ttf",
        ] {
            let p = put(&mut cpu, arg);
            assert_eq!(
                super::super::gdi32::font::add_font_resource(&mut cpu, &[p]),
                Some(1),
                "AddFontResourceA({arg})"
            );
            assert!(
                cpu.bus.win32.gdi.font_files.is_empty(),
                "shown font {arg} should not be pushed into font_files"
            );
            assert_eq!(
                super::super::gdi32::font::remove_font_resource(&mut cpu, &[p]),
                Some(1),
                "RemoveFontResourceA({arg})"
            );
        }
        // Negative cases: empty string, directories, non-font system files, missing file.
        for bad in [
            "",
            ".",
            "FONTS",
            "SYSTEM",
            "KERNEL32.DLL",
            "WIN.INI",
            "MISSING.FON",
        ] {
            let p = put(&mut cpu, bad);
            assert_eq!(
                super::super::gdi32::font::add_font_resource(&mut cpu, &[p]),
                Some(0),
                "AddFontResourceA({bad}) should fail"
            );
            assert_eq!(
                super::super::gdi32::font::remove_font_resource(&mut cpu, &[p]),
                Some(0),
                "RemoveFontResourceA({bad}) should fail"
            );
        }
        // A real file in C:\WINDOWS\SYSTEM wins over the virtual C:\WINDOWS\FONTS stub,
        // and a second RemoveFontResourceA does not fall through to the virtual stub.
        let sys_dir = root.join("WINDOWS").join("SYSTEM");
        std::fs::create_dir_all(&sys_dir).unwrap();
        std::fs::write(sys_dir.join("SSERIFE.FON"), b"MZ").unwrap();
        let p = put(&mut cpu, "sserife.fon");
        assert_eq!(
            super::super::gdi32::font::add_font_resource(&mut cpu, &[p]),
            Some(1)
        );
        assert_eq!(cpu.bus.win32.gdi.font_files.len(), 1);
        assert_eq!(
            super::super::gdi32::font::remove_font_resource(&mut cpu, &[p]),
            Some(1)
        );
        assert!(cpu.bus.win32.gdi.font_files.is_empty());
        assert_eq!(
            super::super::gdi32::font::remove_font_resource(&mut cpu, &[p]),
            Some(0),
            "second RemoveFontResourceA must not fall through to virtual stub"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
