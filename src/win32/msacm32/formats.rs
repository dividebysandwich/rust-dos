//! acmFormatEnum and acmFormatTagEnum for the drivers built in
//! (`builtin`): the standard formats of the PCM converter in Windows'
//! MSACM32 and of the two ADPCM codecs Windows 95 and 98 install, and
//! their format tags, which the callback gets one at a time, as the code
//! of MSACM32 4.03.1998 and of `msadp32.acm` and `imaadp32.acm` lists
//! them. Enemy Nations looks for MS ADPCM of its sounds' rate this way,
//! and plays 8-bit sound without the ADPCM codec if it isn't found.
//!
//! Windows asks each codec for its formats one by one
//! (`ACMDM_FORMAT_DETAILS`) and gives the callback those that match the
//! flags; the codecs fill in each format and MSACM32 names it. The
//! callback is the program's code, so the enumeration is a task.

use super::adpcm::{IMA_ADPCM, MS_ADPCM};
use super::builtin::{self, BUILTINS, Builtin};
use super::drivers::{OP_FORMAT_ENUM, OP_FORMAT_TAG_ENUM, put_wide};
use super::{ACMERR_NOTPOSSIBLE, Given, MAX_SIZE_FORMAT, WAVE_FORMAT_PCM};
use crate::cpu::Cpu;
use crate::win32::kernel32::virtual_memory::allows;
use crate::win32::task::{self, Next, Task};
use crate::win32::winmm::{MMSYSERR_INVALFLAG, MMSYSERR_INVALPARAM, MMSYSERR_NOERROR};

/// acmFormatEnum's flags: those that say which fields of the format at
/// `pwfx` the formats listed have to match, and the others.
const ENUM_TAG: u32 = 0x0001_0000;
const ENUM_CHANNELS: u32 = 0x0002_0000;
const ENUM_RATE: u32 = 0x0004_0000;
const ENUM_BITS: u32 = 0x0008_0000;
const ENUM_CONVERT: u32 = 0x0010_0000;
const ENUM_SUGGEST: u32 = 0x0020_0000;
const ENUM_HARDWARE: u32 = 0x0040_0000;
const ENUM_INPUT: u32 = 0x0080_0000;
const ENUM_OUTPUT: u32 = 0x0100_0000;
const ENUM_FLAGS: u32 = 0x01FF_0000;

/// ACMFORMATDETAILS: its size in ANSI and in Unicode, its fields and the
/// characters of a format's name.
const DETAILS_A_SIZE: u32 = 0x98;
const DETAILS_W_SIZE: u32 = 0x118;
const DETAILS_INDEX: u32 = 4;
const DETAILS_TAG: u32 = 8;
const DETAILS_SUPPORT: u32 = 0x0C;
const DETAILS_FORMAT: u32 = 0x10;
const DETAILS_FORMAT_SIZE: u32 = 0x14;
const DETAILS_NAME: u32 = 0x18;
const NAME_CHARS: usize = 128;

/// The rates of every codec's standard formats, and the bits of PCM's.
const RATES: [u32; 4] = [8000, 11025, 22050, 44100];
const PCM_BITS: [u16; 2] = [8, 16];

/// MS ADPCM's standard coefficients, which its formats carry.
const MS_COEFFICIENTS: [(i16, i16); 7] = [
    (256, 0),
    (512, -256),
    (0, 0),
    (192, 64),
    (240, 0),
    (460, -208),
    (392, -232),
];

/// The drivers built in, or only `only`.
fn drivers_of(only: Option<&'static Builtin>) -> impl Iterator<Item = &'static Builtin> {
    BUILTINS
        .iter()
        .filter(move |b| only.is_none_or(|o| o.id == b.id))
}

/// The formats listed, in order: (codec, format tag, index), of every
/// driver built in or of `only`. For a tag, Windows lists the formats
/// of the codec with the most standard formats of that tag, the first of
/// those with as many; without one, all the formats of each codec.
fn formats(tag: u16, only: Option<&'static Builtin>) -> Vec<(&'static Builtin, u16, u32)> {
    let mut chosen: Option<(&'static Builtin, u32)> = None;
    let mut all = Vec::new();
    for codec in drivers_of(only) {
        for t in codec.tags {
            let count = t.standard_formats;
            if tag == 0 {
                all.extend((0..count).map(|i| (codec, t.tag, i)));
            } else if t.tag == tag && chosen.is_none_or(|(_, most)| count > most) {
                chosen = Some((codec, count));
            }
        }
    }
    match chosen {
        Some((codec, count)) => (0..count).map(|i| (codec, tag, i)).collect(),
        None => all,
    }
}

/// What a codec's `ACMDM_FORMATTAG_DETAILS` fills in of an
/// ACMFORMATTAGDETAILS: the tag's place in the codec's list, the tag,
/// its size, what the codec supports, its standard formats and its name;
/// and the codec's handle (HACMDRIVERID).
pub(super) struct TagDetails {
    pub index: u32,
    pub tag: u16,
    pub size: u32,
    pub support: u32,
    pub standard_formats: u32,
    pub name: &'static str,
    pub driver: u32,
}

/// The format tags of every driver built in, or of `only`, in the order
/// MSACM32 asks the drivers (`builtin::BUILTINS`). The sizes and names
/// are what the code of MSACM32's PCM converter, `msadp32.acm` and
/// `imaadp32.acm` 4.03.1998 and the codecs' string resources give; MS
/// ADPCM's 50 bytes are the largest (`MAX_SIZE_FORMAT`).
fn tags(only: Option<&'static Builtin>) -> impl Iterator<Item = TagDetails> {
    drivers_of(only).flat_map(|codec| {
        codec.tags.iter().zip(0..).map(|(t, index)| TagDetails {
            index,
            tag: t.tag,
            size: t.size,
            support: codec.support,
            standard_formats: t.standard_formats,
            name: t.name,
            driver: codec.id,
        })
    })
}

/// The format tag of no format: acmFormatTagDetails's largest of all.
const WAVE_FORMAT_UNKNOWN: u16 = 0;

/// acmFormatTagDetails by tag: with no driver MSACM32 asks the drivers
/// in their order, with one (`only`) that one. For a tag, the first
/// codec that has it answers, so PCM is the PCM converter's with no
/// driver; for the largest tag (`largest` with WAVE_FORMAT_UNKNOWN), the
/// largest answer wins, the first of those as large. None for a tag no
/// codec here has.
pub(super) fn tag_details(
    only: Option<&'static Builtin>,
    tag: u16,
    largest: bool,
) -> Option<TagDetails> {
    if largest && tag == WAVE_FORMAT_UNKNOWN {
        return tags(only).reduce(|most, t| if t.size > most.size { t } else { most });
    }
    tags(only).find(|t| t.tag == tag)
}

/// acmFormatTagDetails by index, which only a driver's handle allows:
/// its tag `index`, None past its last.
pub(super) fn tag_at(driver: &'static Builtin, index: u32) -> Option<TagDetails> {
    tags(Some(driver)).find(|t| t.index == index)
}

/// The tags acmFormatTagEnum lists: those of `only`, or with no driver
/// each tag once, from the first driver that has it, as MSACM32
/// 4.03.1998 passes over a tag that a driver before has.
fn listed_tags(only: Option<&'static Builtin>) -> Vec<TagDetails> {
    let mut listed: Vec<TagDetails> = Vec::new();
    for t in tags(only) {
        if !listed.iter().any(|l| l.tag == t.tag) {
            listed.push(t);
        }
    }
    listed
}

/// An ACMFORMATTAGDETAILS's numbers, before the tag's name, and the
/// characters of the name.
const TAG_DETAILS_NUMBERS: u32 = 24;
const FORMATTAG_CHARS: u32 = 48;

/// The size of an ACMFORMATTAGDETAILS, in Unicode or ANSI.
pub(super) fn tag_details_size(wide: bool) -> u32 {
    TAG_DETAILS_NUMBERS + FORMATTAG_CHARS * if wide { 2 } else { 1 }
}

/// Write `found` as an ACMFORMATTAGDETAILS at `at`, in Unicode or ANSI,
/// its cbStruct its size.
pub(super) fn put_tag_details(cpu: &mut Cpu, at: u32, found: &TagDetails, wide: bool) {
    let numbers = [
        tag_details_size(wide),
        found.index,
        found.tag as u32,
        found.size,
        found.support,
        found.standard_formats,
    ];
    let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
    cpu.bus.guest_write_bytes(at, &bytes);
    let name = at + TAG_DETAILS_NUMBERS;
    if wide {
        put_wide(cpu, name, found.name, FORMATTAG_CHARS as usize);
    } else {
        let mut text = found.name.as_bytes().to_vec();
        text.push(0);
        cpu.bus.guest_write_bytes(name, &text);
    }
}

/// The bytes of an ADPCM block of `channels` at `rate`, as both ADPCM
/// codecs size it: 256 a channel, and as many times that as 11,000 goes
/// into a rate above 11,025.
fn block_align(channels: u16, rate: u32) -> u16 {
    let bytes = 256 * channels;
    if rate > 11025 {
        bytes * (rate / 11000) as u16
    } else {
        bytes
    }
}

/// The standard format `index` of `tag`, as its codec fills it in: PCM's
/// go by rate, then bits, then channels; ADPCM's by rate, then channels.
/// None for a tag no codec here has.
fn standard_format(tag: u16, index: u32) -> Option<Vec<u8>> {
    let channels = (index % 2) as u16 + 1;
    let mut wfx = Vec::new();
    let put = |wfx: &mut Vec<u8>, rate: u32, align: u16, bits: u16, average: u32| {
        wfx.extend(tag.to_le_bytes());
        wfx.extend(channels.to_le_bytes());
        wfx.extend(rate.to_le_bytes());
        wfx.extend(average.to_le_bytes());
        wfx.extend(align.to_le_bytes());
        wfx.extend(bits.to_le_bytes());
    };
    match tag {
        WAVE_FORMAT_PCM => {
            let rate = RATES[(index / 4) as usize];
            let bits = PCM_BITS[(index / 2 % 2) as usize];
            let align = bits / 8 * channels;
            put(&mut wfx, rate, align, bits, rate * align as u32);
        }
        MS_ADPCM | IMA_ADPCM => {
            let rate = RATES[(index / 2) as usize];
            let align = block_align(channels, rate);
            // A block's header: 7 bytes a channel for MS ADPCM, with two
            // samples; 4 for IMA ADPCM, with one.
            let (header, first) = if tag == MS_ADPCM { (7, 2) } else { (4, 1) };
            let samples = (align - header * channels) * 8 / (4 * channels) + first;
            let average = rate * align as u32 / samples as u32;
            put(&mut wfx, rate, align, 4, average);
            if tag == MS_ADPCM {
                wfx.extend(32u16.to_le_bytes());
                wfx.extend(samples.to_le_bytes());
                wfx.extend((MS_COEFFICIENTS.len() as u16).to_le_bytes());
                for (a, b) in MS_COEFFICIENTS {
                    wfx.extend(a.to_le_bytes());
                    wfx.extend(b.to_le_bytes());
                }
            } else {
                wfx.extend(2u16.to_le_bytes());
                wfx.extend(samples.to_le_bytes());
            }
        }
        _ => return None,
    }
    Some(wfx)
}

/// A format's name, as MSACM32 names those whose codec leaves the name
/// empty, as these do: "22,050 Hz, 4 Bit, Mono". Windows takes the
/// separators from WIN.INI's `[Intl]` (sThousand, sList); these are
/// their defaults.
fn name(rate: u32, bits: u16, channels: u16) -> String {
    let layout = if channels == 1 { "Mono" } else { "Stereo" };
    let (thousands, rest) = (rate / 1000, rate % 1000);
    format!("{thousands},{rest:03} Hz, {bits} Bit, {layout}")
}

/// The task's variables, after the function (`OP_FORMAT_ENUM`): the
/// next format to try, the program's ACMFORMATDETAILS, the callback, its
/// instance, the flags, Unicode or not, the channels, rate and bits the
/// formats have to match, the format tag (0 for all) and the driver
/// built in whose formats are listed (0 for all).
const V_NEXT: usize = 1;
const V_DETAILS: usize = 2;
const V_CALLBACK: usize = 3;
const V_INSTANCE: usize = 4;
const V_FLAGS: usize = 5;
const V_WIDE: usize = 6;
const V_CHANNELS: usize = 7;
const V_RATE: usize = 8;
const V_BITS: usize = 9;
const V_TAG: usize = 10;
const V_DRIVER: usize = 11;

/// acmFormatEnumA(driver, details, callback, instance, flags): Windows'
/// MSACM32 checks the callback and the ANSI structure, then makes the
/// Unicode call with a structure of its own.
pub(super) fn format_enum_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, details, callback, _, _] = args else {
        unreachable!()
    };
    if !allows(cpu, callback, 1, false) || !details_whole(cpu, details, DETAILS_A_SIZE) {
        return Some(MMSYSERR_INVALPARAM);
    }
    format_enum(cpu, args, false)
}

/// acmFormatEnumW(driver, details, callback, instance, flags).
pub(super) fn format_enum_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !details_whole(cpu, args[1], DETAILS_W_SIZE) {
        return Some(MMSYSERR_INVALPARAM);
    }
    format_enum(cpu, args, true)
}

/// Whether the program may write the structure at `at`, whose cbStruct
/// has to be at least `size`.
fn details_whole(cpu: &mut Cpu, at: u32, size: u32) -> bool {
    if !allows(cpu, at, 4, true) {
        return false;
    }
    let cb = cpu.bus.guest_read_32(at);
    cb >= size && allows(cpu, at, cb, true)
}

/// acmFormatEnum with the structure checked: the checks of Windows 98
/// SE's MSACM32 in its order, then the formats of the codecs built in
/// (`formats`) that match the format at `pwfx` in the fields the flags
/// name. The callback gets each until it returns FALSE, and the
/// function returns MMSYSERR_NOERROR, also when no format matched.
///
/// Windows fills `pwfx` with each format it tries, so it holds the last
/// one when the call returns, and the Unicode structure with each, the
/// ANSI one with each it gives the callback. The format at `pwfx` has
/// to have room for the largest format of the driver the program
/// opened, or without one for the largest format acmMetrics gives
/// (`MAX_SIZE_FORMAT`, 50 bytes, as on Windows 98 SE), for the A and W
/// functions (`fixtures/probe-acm-check-order`). Windows 98 SE wants it
/// for any format and for PCM ones asked for with WFORMATTAG, CONVERT or
/// SUGGEST, tried with 50-byte drivers and with none; other flags, and
/// those with smaller drivers, weren't tried and are checked the same
/// way. And fdwSupport has to be 0. With
/// ACM_FORMATENUMF_WFORMATTAG, the tag at `pwfx` must be dwFormatTag. A
/// driver built in that the program opened lists its own formats. A
/// driver it installed isn't asked, opened or not (issue 2773), and the
/// flags that convert, suggest or ask for wave devices aren't here:
/// those enumerations are ACMERR_NOTPOSSIBLE.
fn format_enum(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let &[driver, details, callback, instance, flags] = args else {
        unreachable!()
    };
    let given = match super::given(cpu, driver) {
        Ok(given) => given,
        Err(e) => return Some(e),
    };
    if !allows(cpu, callback, 1, false) {
        return Some(MMSYSERR_INVALPARAM);
    }
    let devices = ENUM_INPUT | ENUM_OUTPUT;
    if flags & !ENUM_FLAGS != 0 || (flags & ENUM_HARDWARE != 0 && flags & devices == 0) {
        return Some(MMSYSERR_INVALFLAG);
    }
    let only = match given {
        Given::Nothing => None,
        Given::Builtin(b) => Some(b),
        Given::Installed => return Some(ACMERR_NOTPOSSIBLE),
    };
    let format = cpu.bus.guest_read_32(details + DETAILS_FORMAT);
    let room = cpu.bus.guest_read_32(details + DETAILS_FORMAT_SIZE);
    let largest = only.map_or(MAX_SIZE_FORMAT, |b| b.max_format_size());
    if room < largest || !allows(cpu, format, room, true) {
        return Some(MMSYSERR_INVALPARAM);
    }
    if cpu.bus.guest_read_32(details + DETAILS_SUPPORT) != 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let tag = cpu.bus.guest_read_16(format);
    if flags & ENUM_TAG != 0
        && (tag == 0 || cpu.bus.guest_read_32(details + DETAILS_TAG) != tag as u32)
    {
        return Some(MMSYSERR_INVALPARAM);
    }
    let unsupported = ENUM_CONVERT | ENUM_SUGGEST | ENUM_HARDWARE | ENUM_INPUT | ENUM_OUTPUT;
    if flags & unsupported != 0 {
        return Some(ACMERR_NOTPOSSIBLE);
    }
    let vars = vec![
        OP_FORMAT_ENUM,
        0,
        details,
        callback,
        instance,
        flags,
        wide as u32,
        cpu.bus.guest_read_16(format + 2) as u32,
        cpu.bus.guest_read_32(format + 4),
        cpu.bus.guest_read_16(format + 14) as u32,
        if flags & ENUM_TAG != 0 { tag as u32 } else { 0 },
        only.map_or(0, |b| b.id),
    ];
    task::start(cpu, task::MSACM32, vars, 0)
}

/// The steps of acmFormatEnum: try the formats from the next one on and
/// call the callback for one that matches; a callback that returns
/// FALSE ends it.
pub(super) fn enum_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 && value == 0 {
        return Next::Done(MMSYSERR_NOERROR);
    }
    let details = t.var(V_DETAILS);
    let format = cpu.bus.guest_read_32(details + DETAILS_FORMAT);
    let flags = t.var(V_FLAGS);
    let wide = t.var(V_WIDE) != 0;
    let list = formats(t.var(V_TAG) as u16, builtin::get(t.var(V_DRIVER)));
    for (n, &(codec, tag, index)) in list.iter().enumerate().skip(t.var(V_NEXT) as usize) {
        let Some(wfx) = standard_format(tag, index) else {
            continue;
        };
        cpu.bus.guest_write_bytes(format, &wfx);
        let field_16 = |at: usize| u16::from_le_bytes([wfx[at], wfx[at + 1]]) as u32;
        let channels = field_16(2);
        let rate = u32::from_le_bytes([wfx[4], wfx[5], wfx[6], wfx[7]]);
        let bits = field_16(14);
        let text = name(rate, bits as u16, channels as u16);
        if wide {
            put_details(cpu, details, DETAILS_W_SIZE, index, tag, codec.support);
            put_wide(cpu, details + DETAILS_NAME, &text, NAME_CHARS);
        }
        let differs =
            |flag: u32, ours: u32, wanted: usize| flags & flag != 0 && ours != t.var(wanted);
        if differs(ENUM_CHANNELS, channels, V_CHANNELS)
            || differs(ENUM_RATE, rate, V_RATE)
            || differs(ENUM_BITS, bits, V_BITS)
        {
            continue;
        }
        if !wide {
            put_details(cpu, details, DETAILS_A_SIZE, index, tag, codec.support);
            let mut ansi = text.into_bytes();
            ansi.push(0);
            cpu.bus.guest_write_bytes(details + DETAILS_NAME, &ansi);
        }
        t.set(V_NEXT, n as u32 + 1);
        // The callback gets the codec's HACMDRIVERID, which the program
        // can open or ask about.
        let args = [codec.id, details, t.var(V_INSTANCE), codec.support];
        return Next::call(t.var(V_CALLBACK), &args, 1);
    }
    Next::Done(MMSYSERR_NOERROR)
}

/// Write an ACMFORMATDETAILS's numbers, as the codec's answer leaves
/// them: its size, the format's index, its tag and what the codec
/// supports. pwfx and cbwfx stay the program's.
fn put_details(cpu: &mut Cpu, at: u32, size: u32, index: u32, tag: u16, support: u32) {
    cpu.bus.guest_write_32(at, size);
    cpu.bus.guest_write_32(at + DETAILS_INDEX, index);
    cpu.bus.guest_write_32(at + DETAILS_TAG, tag as u32);
    cpu.bus.guest_write_32(at + DETAILS_SUPPORT, support);
}

/// The task's variables for acmFormatTagEnum, after the function
/// (`OP_FORMAT_TAG_ENUM`): the next tag, the program's
/// ACMFORMATTAGDETAILS, the callback, its instance, Unicode or not, and
/// the driver built in whose tags are listed (0 for all).
const VT_NEXT: usize = 1;
const VT_DETAILS: usize = 2;
const VT_CALLBACK: usize = 3;
const VT_INSTANCE: usize = 4;
const VT_WIDE: usize = 5;
const VT_DRIVER: usize = 6;

pub(super) fn format_tag_enum_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    format_tag_enum(cpu, args, false)
}

pub(super) fn format_tag_enum_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    format_tag_enum(cpu, args, true)
}

/// acmFormatTagEnum(driver, details, callback, instance, flags): the
/// callback gets the format tags of the driver the program opened, in
/// its order, or with no driver each tag once (`listed_tags`), until it
/// returns FALSE. Windows 98 SE's MSACM32 checks the callback, the
/// flags, which have to be 0, the structure, whose fdwSupport has to be
/// 0, then the handle. A driver the program installed isn't asked, as
/// in acmFormatEnum (issue 2773): its handle is ACMERR_NOTPOSSIBLE, and
/// with no handle its tags aren't listed.
fn format_tag_enum(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let &[driver, details, callback, instance, flags] = args else {
        unreachable!()
    };
    if !allows(cpu, callback, 1, false) {
        return Some(MMSYSERR_INVALPARAM);
    }
    if flags != 0 {
        return Some(MMSYSERR_INVALFLAG);
    }
    if !details_whole(cpu, details, tag_details_size(wide))
        || cpu.bus.guest_read_32(details + DETAILS_SUPPORT_OF_TAG) != 0
    {
        return Some(MMSYSERR_INVALPARAM);
    }
    let only = match super::given(cpu, driver) {
        Ok(Given::Nothing) => None,
        Ok(Given::Builtin(b)) => Some(b),
        Ok(Given::Installed) => return Some(ACMERR_NOTPOSSIBLE),
        Err(e) => return Some(e),
    };
    let vars = vec![
        OP_FORMAT_TAG_ENUM,
        0,
        details,
        callback,
        instance,
        wide as u32,
        only.map_or(0, |b| b.id),
    ];
    task::start(cpu, task::MSACM32, vars, 0)
}

/// ACMFORMATTAGDETAILS's fdwSupport.
const DETAILS_SUPPORT_OF_TAG: u32 = 0x10;

/// The steps of acmFormatTagEnum: give the callback the next tag, until
/// there are none or it returns FALSE.
pub(super) fn tag_enum_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step == 1 && value == 0 {
        return Next::Done(MMSYSERR_NOERROR);
    }
    let next = t.var(VT_NEXT);
    let Some(found) = listed_tags(builtin::get(t.var(VT_DRIVER)))
        .into_iter()
        .nth(next as usize)
    else {
        return Next::Done(MMSYSERR_NOERROR);
    };
    let details = t.var(VT_DETAILS);
    put_tag_details(cpu, details, &found, t.var(VT_WIDE) != 0);
    t.set(VT_NEXT, next + 1);
    let args = [found.driver, details, t.var(VT_INSTANCE), found.support];
    Next::call(t.var(VT_CALLBACK), &args, 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::msacm32::adpcm::Format;
    use crate::win32::msacm32::builtin::{SUPPORT_CODEC, SUPPORT_CONVERTER};

    #[test]
    fn the_standard_formats_are_the_codecs() {
        assert_eq!(formats(0, None).len(), 64);
        // PCM comes from the converter, which lists it first.
        let pcm = formats(WAVE_FORMAT_PCM, None);
        assert_eq!(pcm.len(), 16);
        assert_eq!(pcm[0].0.id, builtin::PCM_ID);
        assert_eq!(formats(MS_ADPCM, None).len(), 8);
        assert!(formats(0x55, None).is_empty());
        // A codec's own: PCM and its ADPCM, and none of another's.
        let ms = builtin::get(builtin::MS_ID);
        assert_eq!(formats(0, ms).len(), 24);
        assert_eq!(formats(WAVE_FORMAT_PCM, ms)[0].0.id, builtin::MS_ID);
        assert!(formats(IMA_ADPCM, ms).is_empty());
        // 22,050 Hz, 16 bits, stereo: PCM's index 11.
        let wfx = standard_format(WAVE_FORMAT_PCM, 11).unwrap();
        assert_eq!(wfx.len(), 16);
        assert_eq!(&wfx[2..4], &2u16.to_le_bytes());
        assert_eq!(&wfx[8..12], &88200u32.to_le_bytes());
        assert_eq!(&wfx[12..16], &[4, 0, 16, 0]);
        // MS ADPCM, 22,050 Hz mono: blocks of 512 bytes, 1012 samples,
        // 11,155 bytes a second, and the decoders take it.
        let wfx = standard_format(MS_ADPCM, 4).unwrap();
        assert_eq!(wfx.len(), MAX_SIZE_FORMAT as usize);
        assert_eq!(&wfx[8..12], &11155u32.to_le_bytes());
        let (f, rate) = Format::from_wave_format(&wfx).unwrap();
        assert_eq!(
            (f.block_align, f.samples_per_block, rate),
            (512, 1012, 22050)
        );
        let wfx = standard_format(IMA_ADPCM, 5).unwrap();
        let (f, rate) = Format::from_wave_format(&wfx).unwrap();
        assert_eq!(
            (f.channels, f.block_align, f.samples_per_block),
            (2, 1024, 1017)
        );
        assert_eq!(rate, 22050);
        assert_eq!(name(22050, 4, 1), "22,050 Hz, 4 Bit, Mono");
        assert_eq!(name(8000, 16, 2), "8,000 Hz, 16 Bit, Stereo");
    }

    #[test]
    fn the_format_tags_are_the_first_codecs() {
        // The largest: MS ADPCM, the second tag of its codec.
        let ms = tag_details(None, 0, true).unwrap();
        let ms = (ms.index, ms.tag, ms.size, ms.support, ms.standard_formats);
        assert_eq!(ms, (1, MS_ADPCM, MAX_SIZE_FORMAT, SUPPORT_CODEC, 8));
        // PCM is the converter's, which MSACM32 asks first.
        let pcm = tag_details(None, WAVE_FORMAT_PCM, false).unwrap();
        let pcm = (pcm.index, pcm.size, pcm.support, pcm.standard_formats);
        assert_eq!(pcm, (0, 16, SUPPORT_CONVERTER, 16));
        let largest_pcm = tag_details(None, WAVE_FORMAT_PCM, true).unwrap();
        assert_eq!(largest_pcm.support, SUPPORT_CONVERTER);
        let ima = tag_details(None, IMA_ADPCM, true).unwrap();
        assert_eq!((ima.index, ima.size, ima.name), (1, 20, "IMA ADPCM"));
        assert!(tag_details(None, 0x55, false).is_none());
        assert!(tag_details(None, 0, false).is_none());
        // A codec's own tags, by index too.
        let codec = builtin::get(builtin::IMA_ID).unwrap();
        assert_eq!(tag_details(Some(codec), 0, true).unwrap().tag, IMA_ADPCM);
        assert!(tag_details(Some(codec), MS_ADPCM, false).is_none());
        let pcm = tag_details(Some(codec), WAVE_FORMAT_PCM, false).unwrap();
        assert_eq!((pcm.support, pcm.driver), (SUPPORT_CODEC, builtin::IMA_ID));
        assert_eq!(tag_at(codec, 1).unwrap().tag, IMA_ADPCM);
        assert!(tag_at(codec, 2).is_none());
        // acmFormatTagEnum lists each tag once.
        let listed: Vec<(u16, u32)> = listed_tags(None)
            .iter()
            .map(|t| (t.tag, t.driver))
            .collect();
        let wanted = [
            (WAVE_FORMAT_PCM, builtin::PCM_ID),
            (IMA_ADPCM, builtin::IMA_ID),
            (MS_ADPCM, builtin::MS_ID),
        ];
        assert_eq!(listed, wanted);
        assert_eq!(listed_tags(Some(codec)).len(), 2);
    }
}
