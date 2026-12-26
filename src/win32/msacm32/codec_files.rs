//! The files of the two ACM codecs built in (`builtin`), MSADP32.ACM and
//! IMAADP32.ACM, shown in the system directory (dll_files.rs) as
//! Windows 98 SE has them there. The ACM codecs built in do their work,
//! so a program that looks for the file finds what a real machine has.
//!
//! Crimson Skies' setup looks for MSADP32.ACM in the system directory
//! with GetFileAttributes. Without it, the setup says that the machine
//! has no ADPCM support and tells the player to install it from the CD.
//!
//! Each file is a DLL whose version resource has the real codec's version
//! and file type, with the strings of the other built-in files, and no
//! code: no entry point, as the real ones have none, and no DriverProc.
//! The ACM doesn't load them: SYSTEM.INI's `[drivers32]` and the registry
//! name no ACM driver unless a program's setup adds one (drivers.rs),
//! and the codecs built in answer without a DLL. Windows 98 SE's other
//! codecs (GSM 6.10, CCITT G.711, the others) have no decoder here, so
//! their files aren't shown.
//!
//! The two aren't shown either while the `windows_dll_folder` folder's
//! MSACM32 replaces the built-in one, or the folder has a codec of their
//! name (`dll_files::codecs`): the loader looks on the disks before the
//! folder, so a file shown here would be what OpenDriver loads in place of
//! the folder's codec.

use crate::win32::verdll;
use crate::win32::version::WindowsVersion;
use rust_dos_pe::{self as pe, Builder};

/// Where each codec is based, as Windows 98 SE's are.
const CODECS: [(&str, u32); 2] = [("MSADP32.ACM", 0x75D8_0000), ("IMAADP32.ACM", 0x75DA_0000)];

/// The codecs' files' names.
pub(in crate::win32) const NAMES: [&str; 2] = [CODECS[0].0, CODECS[1].0];

/// RT_VERSION, the version resource's name, and the language it is in.
const RT_VERSION: u16 = 16;
const VS_VERSION_INFO: u16 = 1;
const LANG_ENGLISH_US: u16 = 0x0409;

/// The files, by name, as the system directory shows them under
/// `windows`.
pub(in crate::win32) fn files(windows: WindowsVersion) -> Vec<(String, Vec<u8>)> {
    CODECS
        .iter()
        .map(|&(name, base)| (name.to_string(), codec(name, base, windows)))
        .collect()
}

fn codec(name: &str, base: u32, windows: WindowsVersion) -> Vec<u8> {
    let mut b = Builder::dll(base, name);
    // A section of data, so the image has a body besides its resources.
    let flags = pe::SCN_INITIALIZED_DATA | pe::SCN_READ;
    b.section(".data", &[0; 4], flags);
    let version = verdll::acm_codec_version(name, windows);
    b.resource(RT_VERSION, VS_VERSION_INFO, LANG_ENGLISH_US, &version);
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use verdll::Resource;

    /// The file version (MS, LS), the dwFileOS, and the dwFileType and
    /// dwFileSubtype of the version resource of `file`.
    fn version_of(file: &[u8]) -> ((u32, u32), u32, (u32, u32)) {
        let resource = verdll::find_resource(file).unwrap();
        assert!(matches!(resource, Resource::Unicode(_)));
        let node = verdll::parse(&resource).unwrap();
        let at = |i: usize| u32::from_le_bytes(node.value[i..i + 4].try_into().unwrap());
        ((at(8), at(12)), at(32), (at(36), at(40)))
    }

    /// Windows 98 SE's MSADP32.ACM and IMAADP32.ACM are 4.03.1998, an
    /// installable driver (VFT_DRV, VFT2_DRV_INSTALLABLE) of
    /// VOS_DOS_WINDOWS32 (10004h).
    #[test]
    fn the_codecs_have_windows_98s_version() {
        let shown = files(WindowsVersion::Win98Se);
        let names: Vec<_> = shown.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["MSADP32.ACM", "IMAADP32.ACM"]);
        for (name, file) in &shown {
            let wanted = ((0x0004_0003, 0x0000_07CE), 0x0001_0004, (3, 8));
            assert_eq!(version_of(file), wanted, "{name}");
        }
        let (_, file) = &files(WindowsVersion::Win95)[0];
        assert_eq!(version_of(file).0, (0x0004_0000, 0x0000_03B6));
    }
}
