//! ExtractIconA, ExtractIconExA and ExtractIconExW: the icons of a
//! program, a DLL or an icon file, made into USER's icons.
//!
//! The file is found as SearchPathA finds it. A PE or NE file's icons are
//! its icon groups (RT_GROUP_ICON) in the order of its resource table,
//! which in a PE file has the named groups first and then the numbered
//! ones from the lowest; an .ICO file is one icon. Index n is the n-th
//! icon, and a negative index other than -1 starts at the group whose
//! number is minus it. Of each group the image is picked as LoadIcon
//! picks it, for a large icon (SM_CXICON by SM_CYICON) or a small one
//! (SM_CXSMICON by SM_CYSMICON), and made into an icon as
//! CreateIconFromResourceEx makes one. The built-in DLLs aren't files:
//! they have no icons here.
//!
//! What the functions return, and which array ExtractIconEx counts, are
//! as in Wine's ExtractIconExW and ExtractIconW.

use crate::cpu::Cpu;
use crate::win32::{kernel32, user32};
use std::collections::HashMap;

/// RT_ICON and RT_GROUP_ICON.
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

/// GetSystemMetrics' SM_CXICON, SM_CYICON, SM_CXSMICON and SM_CYSMICON.
const SM_CXICON: u32 = 11;
const SM_CYICON: u32 = 12;
const SM_CXSMICON: u32 = 49;
const SM_CYSMICON: u32 = 50;

/// The version of the icon format CreateIconFromResourceEx takes.
const ICON_VERSION: u32 = 0x3_0000;

/// The size of a GRPICONDIR's header and of each of its entries.
const GROUP_HEADER: usize = 6;
const GROUP_ENTRY: usize = 14;

/// What a file has, as far as its icons go.
enum Source {
    /// There is no such file, or it can't be read.
    Missing,
    /// It is neither a PE or NE file nor an icon file.
    NotIcons,
    Icons(FileIcons),
}

/// The icons of a file.
#[derive(Default)]
struct FileIcons {
    /// Each icon group: its number (None for a named one) and its
    /// directory (GRPICONDIR).
    groups: Vec<(Option<u16>, Vec<u8>)>,
    /// The images (RT_ICON) the directories name, by number.
    images: HashMap<u16, Vec<u8>>,
}

impl FileIcons {
    /// Where the icons asked for by `index` start: None if there is no
    /// such icon.
    fn start(&self, index: i32) -> Option<usize> {
        if index < 0 {
            let id = index.unsigned_abs();
            self.groups
                .iter()
                .position(|(n, _)| n.is_some_and(|n| n as u32 == id))
        } else {
            let index = index as usize;
            (index < self.groups.len()).then_some(index)
        }
    }
}

/// The icons of the file `name`.
fn read(cpu: &mut Cpu, name: &str) -> Source {
    if name.is_empty() {
        return Source::Missing;
    }
    let Some(path) = kernel32::search_file(cpu, name) else {
        return Source::Missing;
    };
    let Ok((file, _, _)) = kernel32::read_path(cpu, &path) else {
        return Source::Missing;
    };
    match parse(&file) {
        Some(icons) => Source::Icons(icons),
        None => Source::NotIcons,
    }
}

/// The icons of the file `file`: None if it is neither a PE or NE file
/// nor an icon file. A PE or NE file without icons has none.
fn parse(file: &[u8]) -> Option<FileIcons> {
    if rust_dos_pe::is_pe(file) {
        return Some(pe_icons(file).unwrap_or_default());
    }
    if rust_dos_ne::is_ne(file) {
        return Some(ne_icons(file).unwrap_or_default());
    }
    ico_icons(file)
}

/// The icon groups and images of a PE file, of each one's first
/// language.
fn pe_icons(file: &[u8]) -> Option<FileIcons> {
    use rust_dos_pe::ResId;
    let image = rust_dos_pe::Image::load(file).ok()?;
    let mut icons = FileIcons::default();
    let mut named = Vec::new();
    for r in image.resources().ok()? {
        let ResId::Id(kind) = r.kind else {
            continue;
        };
        let start = r.rva as usize;
        let end = start.checked_add(r.size as usize);
        let Some(data) = end.and_then(|end| image.data.get(start..end)) else {
            continue;
        };
        match (kind, &r.name) {
            (RT_GROUP_ICON, ResId::Id(id)) => {
                if !icons.groups.iter().any(|(n, _)| *n == Some(*id)) {
                    icons.groups.push((Some(*id), data.to_vec()));
                }
            }
            (RT_GROUP_ICON, ResId::Name(name)) => {
                if !named.contains(name) {
                    named.push(name.clone());
                    icons.groups.push((None, data.to_vec()));
                }
            }
            (RT_ICON, ResId::Id(id)) => {
                icons.images.entry(*id).or_insert_with(|| data.to_vec());
            }
            _ => {}
        }
    }
    Some(icons)
}

/// The icon groups and images of an NE file.
fn ne_icons(file: &[u8]) -> Option<FileIcons> {
    use rust_dos_ne::ResId;
    let module = rust_dos_ne::Module::parse(file).ok()?;
    let mut icons = FileIcons::default();
    for t in &module.resources {
        let ResId::Int(kind) = t.type_id else {
            continue;
        };
        for r in &t.resources {
            let Ok(data) = module.resource_data(file, r) else {
                continue;
            };
            let id = match r.id {
                ResId::Int(id) => Some(id),
                ResId::Name(_) => None,
            };
            match (kind, id) {
                (RT_GROUP_ICON, id) => icons.groups.push((id, data.to_vec())),
                (RT_ICON, Some(id)) => {
                    icons.images.entry(id).or_insert_with(|| data.to_vec());
                }
                _ => {}
            }
        }
    }
    Some(icons)
}

/// An .ICO file as one icon group: its directory (ICONDIR) with each
/// entry's offset in the file made the number of its image, as a group's
/// entry has it. None if it isn't an icon file.
fn ico_icons(file: &[u8]) -> Option<FileIcons> {
    let word = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?));
    let dword = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if word(0)? != 0 || word(2)? != 1 {
        return None;
    }
    let count = word(4)?;
    if count == 0 {
        return None;
    }
    let mut icons = FileIcons::default();
    let mut dir = file[..GROUP_HEADER].to_vec();
    for i in 0..count {
        let e = GROUP_HEADER + 16 * i as usize;
        let (len, offset) = (dword(e + 8)? as usize, dword(e + 12)? as usize);
        let bits = file.get(offset..offset.checked_add(len)?)?;
        let id = i + 1;
        dir.extend_from_slice(file.get(e..e + 12)?);
        dir.extend_from_slice(&id.to_le_bytes());
        icons.images.insert(id, bits.to_vec());
    }
    icons.groups.push((None, dir));
    Some(icons)
}

/// Bytes copied into new pages of the process: their address, which the
/// caller frees with `kernel32::free_pages`. None if there is no room.
fn copy_in(cpu: &mut Cpu, bytes: &[u8]) -> Option<u32> {
    let at = kernel32::alloc_pages(cpu, bytes.len().max(1) as u32)?;
    cpu.bus.guest_write_bytes(at, bytes);
    Some(at)
}

/// Whether the icon image `bits` has all that CreateIconFromResourceEx
/// reads of it: its header, color table, and XOR and AND bits. The image
/// is copied into pages only as long as it is, and a read past their end
/// can find no page there, which would raise a page fault in the program
/// that called.
fn image_fits(bits: &[u8]) -> bool {
    image_size(bits).is_none_or(|need| bits.len() as u64 >= need)
}

/// The bytes that CreateIconFromResourceEx reads of the icon image
/// `bits`: None if it reads no more than the image's first 40 bytes,
/// as for one shorter than that or a header it doesn't take.
fn image_size(bits: &[u8]) -> Option<u64> {
    let word = |at: usize| Some(u16::from_le_bytes(bits.get(at..at + 2)?.try_into().ok()?));
    let dword = |at: usize| Some(u32::from_le_bytes(bits.get(at..at + 4)?.try_into().ok()?));
    if bits.len() < 40 {
        return None;
    }
    let header = dword(0)?;
    // Width, height, bits per pixel, colors used, a color's size, and
    // the bit fields' masks after a BITMAPINFOHEADER.
    let (width, height, bpp, used, entry, masks) = match header {
        12 => (
            word(4)? as i16 as i64,
            word(6)? as i16 as i64,
            word(10)? as u64,
            0,
            3,
            0,
        ),
        40.. => (
            dword(4)? as i32 as i64,
            dword(8)? as i32 as i64,
            word(14)? as u64,
            dword(32)? as u64,
            4,
            if dword(16)? == 3 && header < 52 { 12 } else { 0 },
        ),
        _ => return None,
    };
    let table = if bpp <= 8 {
        let max = 1u64 << bpp;
        if used == 0 || used > max { max } else { used }
    } else {
        0
    };
    let (w, h) = (width.max(0) as u64, (height / 2).unsigned_abs());
    let stride = |bpp: u64| (w * bpp).div_ceil(32) * 4;
    let rows = (stride(bpp) + stride(1)).saturating_mul(h);
    Some((header as u64 + table * entry + masks).saturating_add(rows))
}

/// The icon of `cx` by `cy` that the group directory `dir` of `icons`
/// has, made as CreateIconFromResourceEx makes it: 0 if there is none.
fn make_icon(cpu: &mut Cpu, icons: &FileIcons, dir: &[u8], cx: i32, cy: i32) -> u32 {
    let count = dir
        .get(4..6)
        .map_or(0, |c| u16::from_le_bytes([c[0], c[1]]) as usize);
    // The directory is cut to the entries it has.
    let Some(dir) = dir.get(..GROUP_HEADER + GROUP_ENTRY * count) else {
        return 0;
    };
    let Some(at) = copy_in(cpu, dir) else {
        return 0;
    };
    let id =
        user32::resource::lookup_icon_id_from_directory_ex(cpu, &[at, 1, cx as u32, cy as u32, 0])
            .unwrap_or(0);
    kernel32::free_pages(cpu, at);
    let Some(bits) = u16::try_from(id).ok().and_then(|id| icons.images.get(&id)) else {
        return 0;
    };
    if !image_fits(bits) {
        return 0;
    }
    let Some(at) = copy_in(cpu, bits) else {
        return 0;
    };
    let args = [
        at,
        bits.len() as u32,
        1,
        ICON_VERSION,
        cx as u32,
        cy as u32,
        0,
    ];
    let icon = user32::resource::create_icon_from_resource_ex(cpu, &args).unwrap_or(0);
    kernel32::free_pages(cpu, at);
    icon
}

/// Make the icons from `start` on, up to `n` of them, of `cx` by `cy`,
/// and store their handles at `out`: how many it made.
fn extract(
    cpu: &mut Cpu,
    icons: &FileIcons,
    start: usize,
    n: usize,
    out: u32,
    (cx, cy): (i32, i32),
) -> u32 {
    let mut made = 0;
    for (i, (_, dir)) in icons.groups.iter().skip(start).take(n).enumerate() {
        let icon = make_icon(cpu, icons, dir, cx, cy);
        cpu.bus.guest_write_32(out + 4 * i as u32, icon);
        if icon != 0 {
            made += 1;
        }
    }
    made
}

fn large() -> (i32, i32) {
    use user32::sysparams::metric;
    (metric(SM_CXICON), metric(SM_CYICON))
}

fn small() -> (i32, i32) {
    use user32::sysparams::metric;
    (metric(SM_CXSMICON), metric(SM_CYSMICON))
}

/// ExtractIconEx for the file `name`: with index -1 the number of icons
/// it has, whatever the arrays are; otherwise those from `index` on, up
/// to `n`, made into the arrays `large` and `small` that aren't NULL,
/// and how many icons it made of the large ones, or of the small ones
/// without a large array, as Wine's ExtractIconExW counts them; for one
/// icon asked for in both arrays, the handles it made of both. None if
/// an array can't be written.
fn extract_icon_ex(
    cpu: &mut Cpu,
    name: &str,
    index: i32,
    large_out: u32,
    small_out: u32,
    n: u32,
) -> Option<u32> {
    let Source::Icons(icons) = read(cpu, name) else {
        return Some(0);
    };
    if index == -1 {
        return Some(icons.groups.len() as u32);
    }
    let Some(start) = icons.start(index) else {
        return Some(0);
    };
    let count = (n as usize).min(icons.groups.len() - start);
    if count == 0 {
        return Some(0);
    }
    for out in [large_out, small_out] {
        if out != 0 && !cpu.bus.guest_probe(out, 4 * count, true) {
            return None;
        }
    }
    user32::init(cpu);
    // Wine makes one icon asked for in both arrays in one call for two
    // sizes, which counts each handle it makes (PrivateExtractIcons).
    if n == 1 && large_out != 0 && small_out != 0 {
        let made = extract(cpu, &icons, start, 1, large_out, large());
        return Some(made + extract(cpu, &icons, start, 1, small_out, small()));
    }
    // Otherwise it fills the small array first: the count is the large
    // one's when there is one.
    let mut made = 0;
    if small_out != 0 {
        made = extract(cpu, &icons, start, count, small_out, small());
    }
    if large_out != 0 {
        made = extract(cpu, &icons, start, count, large_out, large());
    }
    Some(made)
}

/// ExtractIconExA(file, index, large, small, n).
pub fn extract_icon_ex_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[file, index, large_out, small_out, n] = args else {
        unreachable!()
    };
    let name = if file == 0 {
        String::new()
    } else {
        user32::string_at(cpu, file)?
    };
    extract_icon_ex(cpu, &name, index as i32, large_out, small_out, n)
}

/// ExtractIconExW(file, index, large, small, n): the file's name in
/// Unicode, in the ANSI code page as the files are named.
pub fn extract_icon_ex_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[file, index, large_out, small_out, n] = args else {
        unreachable!()
    };
    let name = if file == 0 {
        String::new()
    } else {
        wide_string_at(cpu, file)?
    };
    extract_icon_ex(cpu, &name, index as i32, large_out, small_out, n)
}

/// The Unicode string at `at` in the ANSI code page. None if a page
/// isn't there.
fn wide_string_at(cpu: &mut Cpu, at: u32) -> Option<String> {
    let mut units = Vec::new();
    for i in 0..0x8000u32 {
        let unit = cpu.bus.guest_read_16(at + 2 * i);
        if cpu.bus.guest_faulted() {
            return None;
        }
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let bytes = kernel32::wide_to_ansi(cpu, &units);
    Some(crate::dosstr::from_bytes(&bytes))
}

/// ExtractIconA(instance, file, index): the large icon `index` (as
/// ExtractIconEx takes it) of the file, or NULL if it has none there;
/// with index -1 the number of icons it has, NULL for none. A file that
/// is neither a program, a DLL nor an icon file gives 1, and NULL for
/// index -1, as in Wine's ExtractIconW.
pub fn extract_icon_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, file, index] = args else {
        unreachable!()
    };
    let name = if file == 0 {
        String::new()
    } else {
        user32::string_at(cpu, file)?
    };
    let index = index as i32;
    let icons = match read(cpu, &name) {
        Source::Icons(icons) => icons,
        Source::NotIcons if index != -1 => return Some(1),
        _ => return Some(0),
    };
    if index == -1 {
        return Some(icons.groups.len() as u32);
    }
    let Some(start) = icons.start(index) else {
        return Some(0);
    };
    user32::init(cpu);
    let (cx, cy) = large();
    Some(make_icon(cpu, &icons, &icons.groups[start].1, cx, cy))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1-bit icon image of `size` by `size`: its BITMAPINFOHEADER (the
    /// height doubled for the AND mask), two colors, and the XOR and AND
    /// bits.
    fn image(size: u32) -> Vec<u8> {
        let mut b = Vec::new();
        for v in [40, size, size * 2] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&[0; 24]);
        b.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
        let stride = (size as usize).div_ceil(32) * 4;
        b.resize(b.len() + 2 * stride * size as usize, 0);
        b
    }

    /// An .ICO file with a 32 by 32 and a 16 by 16 image is one icon,
    /// whose directory names them by number.
    #[test]
    fn an_icon_file_is_one_icon() {
        let (big, little) = (image(32), image(16));
        let mut file = vec![0, 0, 1, 0, 2, 0];
        let mut offset = 6 + 2 * 16;
        for (size, bits) in [(32u8, &big), (16, &little)] {
            file.extend_from_slice(&[size, size, 2, 0, 1, 0, 1, 0]);
            file.extend_from_slice(&(bits.len() as u32).to_le_bytes());
            file.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += bits.len();
        }
        file.extend_from_slice(&big);
        file.extend_from_slice(&little);
        let icons = parse(&file).unwrap();
        assert_eq!(icons.groups.len(), 1);
        let dir = &icons.groups[0].1;
        assert_eq!(dir.len(), GROUP_HEADER + 2 * GROUP_ENTRY);
        assert_eq!(&dir[GROUP_HEADER + 12..GROUP_HEADER + 14], &[1, 0]);
        assert_eq!(icons.images[&2], little);
        assert_eq!(icons.start(0), Some(0));
        assert_eq!(icons.start(1), None);
    }

    /// A file that is neither a program nor an icon file has no icons to
    /// give; a cut icon file isn't one.
    #[test]
    fn other_files_are_not_icon_files() {
        assert!(parse(b"just some text").is_none());
        assert!(parse(&[0, 0, 1, 0, 1, 0, 32, 32]).is_none());
    }

    /// An image fits if it has the header, colors and bits its header
    /// says it has, and one cut short doesn't.
    #[test]
    fn a_cut_image_does_not_fit() {
        let big = image(32);
        assert_eq!(image_size(&big), Some(big.len() as u64));
        assert!(image_fits(&big));
        assert!(!image_fits(&big[..big.len() - 1]));
        assert!(image_fits(b"short"));
    }
}
