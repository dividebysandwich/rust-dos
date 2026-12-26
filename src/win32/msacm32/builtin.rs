//! The drivers built in: Windows 98 SE's PCM converter, which is part
//! of its MSACM32.DLL, and its two ADPCM codecs, `imaadp32.acm` and
//! `msadp32.acm`, whose decoders are here (`adpcm`) in place of their
//! DLLs. Each is a driver as Windows lists it: acmDriverEnum gives its
//! HACMDRIVERID, acmDriverDetails what its DriverProc says of itself,
//! acmDriverOpen opens it, and a stream of its handle converts with it.
//! Warhammer 40,000: Chaos Gate looks for "Microsoft ADPCM" in the long
//! names of the drivers listed, and plays no sound without it.
//!
//! Windows lists the PCM converter, which MSACM32 adds before the
//! drivers it finds, then the codecs in the order setup writes them into
//! SYSTEM.INI's `[drivers32]` (`imaadpcm` before `msadpcm`). The drivers
//! a program installed come after them (`drivers`), but not one of the
//! codecs' aliases: the codec here is listed in its place. Such a DLL,
//! Windows' own or Wine's, still converts what the codec here can't,
//! such as encoding, when a function given no driver asks the installed
//! drivers.

use super::adpcm::{IMA_ADPCM, MS_ADPCM};
use super::{MAX_SIZE_FORMAT, WAVE_FORMAT_PCM};

/// What a driver does (ACMDRIVERDETAILS's fdwSupport): convert from one
/// format tag to another, or within one, filter, or work with sound
/// hardware.
pub(super) const SUPPORT_CODEC: u32 = 1;
pub(super) const SUPPORT_CONVERTER: u32 = 2;
pub(super) const SUPPORT_FILTER: u32 = 4;
pub(super) const SUPPORT_HARDWARE: u32 = 8;

/// ACMDRIVERDETAILS: its size in Unicode, its fields before the strings,
/// and the lengths of its strings, in characters.
pub(super) const DETAILS_W_SIZE: u32 = 1800;
pub(super) const DETAILS_HEAD: usize = 40;
pub(super) const DETAILS_STRINGS: [usize; 5] = [32, 128, 80, 128, 512];

/// A driver built in. Its handle (HACMDRIVERID) is the same in every
/// process, as Windows 98 keeps its drivers in shared memory.
pub(super) struct Builtin {
    pub id: u32,
    /// Its alias in SYSTEM.INI's `[drivers32]`; the PCM converter has
    /// none.
    pub alias: &'static str,
    /// ACMDRIVERDETAILS's wPid, vdwACM, vdwDriver and fdwSupport.
    pub product: u16,
    pub acm_version: u32,
    pub version: u32,
    pub support: u32,
    /// Its format tags, in its order, with the number of standard
    /// formats of each and the tag's size and name, as its
    /// `ACMDM_FORMATTAG_DETAILS` gives them.
    pub tags: &'static [Tag],
    /// szShortName, szLongName, szCopyright, szLicensing and szFeatures.
    pub names: [&'static str; 5],
}

/// A format tag of a driver built in.
pub(super) struct Tag {
    pub tag: u16,
    pub standard_formats: u32,
    pub size: u32,
    pub name: &'static str,
}

/// The handles of the drivers built in. They are below the first
/// stream's (`FIRST_STREAM`), so no handle that MSACM32 hands out
/// later, counting up from there, can be one of them.
pub(super) const PCM_ID: u32 = 0x0ABF_FF00;
pub(super) const IMA_ID: u32 = 0x0ABF_FF01;
pub(super) const MS_ID: u32 = 0x0ABF_FF02;

/// Microsoft's id (wMid) and the products' (wPid), from mmreg.h.
const MM_MICROSOFT: u16 = 1;
const MM_MSFT_ACM_MSADPCM: u16 = 33;
const MM_MSFT_ACM_IMAADPCM: u16 = 34;
const MM_MSFT_ACM_PCM: u16 = 38;

/// The versions the codecs give, of the ACM they were made for (3.50)
/// and their own (4.00); the PCM converter gives MSACM32's, 4.03.
const CODEC_ACM_VERSION: u32 = 0x0332_0000;
const CODEC_VERSION: u32 = 0x0400_0000;
const PCM_VERSION: u32 = 0x0403_0000;

/// The codecs' copyright line. They are rust-dos's own code, so it isn't
/// the line that Windows' codecs give.
const COPYRIGHT: &str = "Part of rust-dos, free software under the GNU GPL";

const PCM: Tag = Tag {
    tag: WAVE_FORMAT_PCM,
    standard_formats: 16,
    size: 16,
    name: "PCM",
};

/// The drivers built in, in the order Windows 98 SE lists them. What
/// each says of itself is what the DriverProcs of MSACM32.DLL's PCM
/// converter, `imaadp32.acm` and `msadp32.acm` 4.03.1998 write in
/// `ACMDM_DRIVER_DETAILS`, with the names of their resources, which
/// programs look for, but not their copyright; none has a licensing
/// text, a filter or an icon.
pub(super) static BUILTINS: [Builtin; 3] = [
    Builtin {
        id: PCM_ID,
        alias: "",
        product: MM_MSFT_ACM_PCM,
        acm_version: PCM_VERSION,
        version: PCM_VERSION,
        support: SUPPORT_CONVERTER,
        tags: &[PCM],
        names: [
            "MS-PCM",
            "Microsoft PCM Converter",
            COPYRIGHT,
            "",
            "Converts frequency and bits per sample of PCM audio data.",
        ],
    },
    Builtin {
        id: IMA_ID,
        alias: "msacm.imaadpcm",
        product: MM_MSFT_ACM_IMAADPCM,
        acm_version: CODEC_ACM_VERSION,
        version: CODEC_VERSION,
        support: SUPPORT_CODEC,
        tags: &[
            PCM,
            Tag {
                tag: IMA_ADPCM,
                standard_formats: 8,
                size: 20,
                name: "IMA ADPCM",
            },
        ],
        names: [
            "Microsoft IMA ADPCM",
            "Microsoft IMA ADPCM CODEC",
            COPYRIGHT,
            "",
            "Compresses and decompresses IMA ADPCM audio data.",
        ],
    },
    Builtin {
        id: MS_ID,
        alias: "msacm.msadpcm",
        product: MM_MSFT_ACM_MSADPCM,
        acm_version: CODEC_ACM_VERSION,
        version: CODEC_VERSION,
        support: SUPPORT_CODEC,
        tags: &[
            PCM,
            Tag {
                tag: MS_ADPCM,
                standard_formats: 8,
                size: MAX_SIZE_FORMAT,
                name: "Microsoft ADPCM",
            },
        ],
        // The names are Windows' own, word for word, since programs find
        // a codec by them: Warhammer 40,000: Chaos Gate looks for
        // "Microsoft ADPCM" in the long name, and plays no sound when no
        // driver has it. Don't reword them.
        names: [
            "MS-ADPCM",
            "Microsoft ADPCM CODEC",
            COPYRIGHT,
            "",
            "Compresses and decompresses Microsoft ADPCM audio data.",
        ],
    },
];

/// The driver built in whose handle (HACMDRIVERID) is `id`.
pub(super) fn get(id: u32) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.id == id)
}

/// The codec built in whose alias is `alias`, a driver's in SYSTEM.INI
/// or the registry.
pub(super) fn of_alias(alias: &str) -> Option<&'static Builtin> {
    BUILTINS
        .iter()
        .find(|b| !b.alias.is_empty() && b.alias.eq_ignore_ascii_case(alias))
}

/// The codec that decodes `tag` to PCM; none for PCM, which every codec
/// has as its other side.
pub(super) fn decoder_of(tag: u16) -> Option<&'static Builtin> {
    let decodes = |b: &&Builtin| b.support == SUPPORT_CODEC && b.tags.iter().any(|t| t.tag == tag);
    BUILTINS
        .iter()
        .filter(|_| tag != WAVE_FORMAT_PCM)
        .find(decodes)
}

impl Builtin {
    /// Whether it converts PCM to PCM.
    pub fn converts_pcm(&self) -> bool {
        self.support == SUPPORT_CONVERTER
    }

    /// The largest of its formats' sizes.
    pub fn max_format_size(&self) -> u32 {
        self.tags.iter().map(|t| t.size).max().unwrap_or(0)
    }

    /// Its ACMDRIVERDETAILSW, all of it. The strings are ASCII, the same
    /// in every code page.
    pub fn details_w(&self) -> Vec<u8> {
        let mut d = Vec::with_capacity(DETAILS_W_SIZE as usize);
        d.extend(DETAILS_W_SIZE.to_le_bytes());
        d.extend(*b"audc");
        d.extend(0u32.to_le_bytes());
        d.extend(MM_MICROSOFT.to_le_bytes());
        d.extend(self.product.to_le_bytes());
        let tags = self.tags.len() as u32;
        for word in [self.acm_version, self.version, self.support, tags, 0, 0] {
            d.extend(word.to_le_bytes());
        }
        for (text, chars) in self.names.iter().zip(DETAILS_STRINGS) {
            let mut units: Vec<u16> = text.encode_utf16().collect();
            units.truncate(chars - 1);
            units.resize(chars, 0);
            d.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        }
        debug_assert_eq!(d.len(), DETAILS_W_SIZE as usize);
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codecs_come_after_the_converter() {
        let ids: Vec<u32> = BUILTINS.iter().map(|b| b.id).collect();
        assert_eq!(ids, [PCM_ID, IMA_ID, MS_ID]);
        assert_eq!(decoder_of(MS_ADPCM).unwrap().id, MS_ID);
        assert_eq!(decoder_of(IMA_ADPCM).unwrap().id, IMA_ID);
        assert!(decoder_of(WAVE_FORMAT_PCM).is_none());
        assert_eq!(of_alias("MSACM.msadpcm").unwrap().id, MS_ID);
        assert!(of_alias("msacm.msgsm610").is_none());
        assert!(of_alias("").is_none());
        let d = get(MS_ID).unwrap().details_w();
        assert_eq!(&d[0x0C..0x10], &[1, 0, 33, 0]);
        assert_eq!(&d[0x18..0x20], &[1, 0, 0, 0, 2, 0, 0, 0]);
        let long: Vec<u8> = "Microsoft ADPCM CODEC"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let at = DETAILS_HEAD + 2 * 32;
        assert_eq!(&d[at..at + long.len()], &long[..]);
    }
}
