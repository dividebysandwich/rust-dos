//! Resources USER loads: strings, icons and cursors, bitmaps, and
//! accelerator tables; and icons and cursors made from bits.
//!
//! An icon or cursor is a mask bitmap and a color bitmap of GDI's. A
//! monochrome one has no color bitmap: its mask is twice as high, the
//! AND mask over the XOR one, as on Windows. The system's icons and
//! cursors (LoadIconA and LoadCursorA with no module) are drawn here, as
//! there is no USER.EXE to take them from.

use super::message::{WM_CHAR, WM_COMMAND, WM_KEYDOWN, WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSKEYDOWN};
use super::{
    ERROR_INVALID_ACCEL_HANDLE, ERROR_INVALID_CURSOR_HANDLE, ERROR_INVALID_ICON_HANDLE,
    ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY, ERROR_RESOURCE_NAME_NOT_FOUND, FALSE, TRUE,
    current_pid, read_words, set_error, user, write_words,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::gdi32::surface::{Surface, Target};
use crate::win32::gdi32::{self, bitmap};
use crate::win32::kernel32;
use crate::win32::task::{self, Next, Task};

const RT_CURSOR: u32 = 1;
const RT_BITMAP: u32 = 2;
const RT_ICON: u32 = 3;
const RT_STRING: u32 = 6;
const RT_ACCELERATOR: u32 = 9;
const RT_GROUP_CURSOR: u32 = 12;
const RT_GROUP_ICON: u32 = 14;

const IMAGE_BITMAP: u32 = 0;
const IMAGE_ICON: u32 = 1;
const IMAGE_CURSOR: u32 = 2;

const LR_MONOCHROME: u32 = 0x0001;
const LR_COPYDELETEORG: u32 = 0x0008;
const LR_LOADFROMFILE: u32 = 0x0010;
const LR_LOADTRANSPARENT: u32 = 0x0020;
const LR_DEFAULTSIZE: u32 = 0x0040;
const LR_LOADMAP3DCOLORS: u32 = 0x1000;
const LR_CREATEDIBSECTION: u32 = 0x2000;
const LR_SHARED: u32 = 0x8000;

/// Where icon and accelerator table handles start, and how far apart
/// they are.
const ICON_BASE: u32 = 0x0001_0000;
const ACCEL_BASE: u32 = 0x0003_0000;
const STEP: u32 = 4;

/// An icon or cursor.
#[derive(Clone, Debug, Default)]
pub struct Icon {
    pub width: i32,
    pub height: i32,
    pub cursor: bool,
    pub hotspot: (i32, i32),
    /// The AND mask (and under it the XOR one, without a color bitmap),
    /// and the color bitmap or 0.
    pub mask: u32,
    pub color: u32,
    /// Loaded as a shared resource (LoadIconA, LR_SHARED): it stays, and
    /// DestroyIcon leaves it. The module it came from, and the name as
    /// name_key gives it.
    pub shared: bool,
    pub module: u32,
    pub name: String,
    /// The process that made it, or 0 for the system's.
    pub pid: u32,
    /// An animated cursor's steps, in the order it shows them; empty for
    /// one that isn't animated. The first step's picture is the cursor's
    /// own (`width` to `color`), and steps that show the same frame share
    /// its bitmaps.
    pub steps: Since<ANI_CURSORS, Vec<AniStep>>,
}

/// The W32 section's version that added animated cursors.
pub const ANI_CURSORS: u16 = 90;

/// A step of an animated cursor: the picture it shows, and for how long,
/// in jiffies (sixtieths of a second) as an .ANI file gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AniStep {
    pub width: i32,
    pub height: i32,
    pub hotspot: (i32, i32),
    pub mask: u32,
    pub color: u32,
    pub jiffies: u32,
}

impl Icon {
    /// The picture of step `step` of an animated cursor as an icon of its
    /// own, without steps; the icon itself for one that isn't animated,
    /// whatever the step. None past an animated cursor's last step.
    pub fn step(&self, step: u32) -> Option<Icon> {
        if self.steps.is_empty() {
            return Some(self.clone());
        }
        let s = *self.steps.get(step as usize)?;
        Some(Icon {
            width: s.width,
            height: s.height,
            hotspot: s.hotspot,
            mask: s.mask,
            color: s.color,
            steps: Since(Vec::new()),
            ..self.clone()
        })
    }

    /// Its bitmaps, each once: those of its steps too.
    fn bitmaps(&self) -> Vec<u32> {
        let mut all = vec![self.mask, self.color];
        for s in self.steps.iter() {
            all.extend([s.mask, s.color]);
        }
        let mut seen = Vec::new();
        for b in all {
            if b != 0 && !seen.contains(&b) {
                seen.push(b);
            }
        }
        seen
    }
}

/// An entry of an accelerator table, as ACCEL has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accel {
    pub virt: u8,
    pub key: u16,
    pub cmd: u16,
}

const FVIRTKEY: u8 = 0x01;
const FSHIFT: u8 = 0x04;
const FCONTROL: u8 = 0x08;
const FALT: u8 = 0x10;

/// The icon or cursor `handle`.
pub fn icon(cpu: &mut Cpu, handle: u32) -> Option<Icon> {
    let i = handle.checked_sub(ICON_BASE)?;
    if i % STEP != 0 {
        return None;
    }
    user(cpu).icons.get((i / STEP) as usize)?.clone()
}

/// The hot spot of the icon or cursor `handle` changed in the memory a
/// 16-bit program has of it.
pub(crate) fn set_hotspot(cpu: &mut Cpu, handle: u32, hotspot: (i32, i32)) {
    let i = (handle.wrapping_sub(ICON_BASE) / STEP) as usize;
    if let Some(Some(ic)) = user(cpu).icons.get_mut(i) {
        ic.hotspot = hotspot;
    }
}

/// A new icon or cursor takes the first free slot, but never the slot of
/// the cursor that is set. A program can destroy that cursor
/// (DestroyCursor, SetSystemCursor) while its handle stays the one set,
/// with its picture on the screen. A new cursor in its slot would get
/// the same handle, and SetCursor, which changes nothing for the handle
/// that is set (`cursor::set`), would go on showing the old picture.
fn add_icon(cpu: &mut Cpu, icon: Icon) -> u32 {
    let current = user(cpu).input.cursor_handle;
    let icons = &mut user(cpu).icons;
    let free = icons
        .iter()
        .enumerate()
        .position(|(i, ic)| ic.is_none() && ICON_BASE + STEP * i as u32 != current);
    let i = match free {
        Some(i) => i,
        None => {
            icons.push(None);
            icons.len() - 1
        }
    };
    icons[i] = Some(icon);
    ICON_BASE + STEP * i as u32
}

/// Make a bitmap of GDI's a stock one, which stays when its process
/// ends.
fn keep(cpu: &mut Cpu, handle: u32) {
    if let Some(o) = gdi32::gdi(cpu).get_mut(handle) {
        o.stock = true;
    }
}

/// An icon or cursor of `w` by `h` from its pixels: None is transparent,
/// a color is drawn, a COLORREF or one of `Surface::marked_color`. `mono`
/// makes a monochrome one.
fn icon_of(
    cpu: &mut Cpu,
    w: i32,
    h: i32,
    mono: bool,
    pixel: &dyn Fn(i32, i32) -> Option<u32>,
) -> Icon {
    let mask = bitmap::new_ddb(cpu, w, if mono { 2 * h } else { h }, 1);
    let color = if mono {
        0
    } else {
        let depth = gdi32::dc::device_depth(cpu) as u16;
        bitmap::new_ddb(cpu, w, h, depth)
    };
    if let Some(mut m) = Surface::load_all(cpu, Target::Bitmap(mask)) {
        for y in 0..h {
            for x in 0..w {
                let p = pixel(x, y);
                m.put(x, y, p.is_none() as u32);
                if mono {
                    let white = p.is_some_and(|c| c & 0xFF_FFFF == 0xFF_FFFF);
                    m.put(x, y + h, white as u32);
                }
            }
        }
        m.store(cpu);
    }
    if color != 0
        && let Some(mut c) = Surface::load_all(cpu, Target::Bitmap(color))
    {
        for y in 0..h {
            for x in 0..w {
                if let Some(rgb) = pixel(x, y) {
                    let v = c.value_of_marked(rgb);
                    c.put(x, y, v);
                }
            }
        }
        c.store(cpu);
    }
    Icon {
        width: w,
        height: h,
        mask,
        color,
        pid: current_pid(cpu),
        ..Icon::default()
    }
}

/// The arrow cursor: X black, . white.
const ARROW: [&str; 19] = [
    "X",
    "XX",
    "X.X",
    "X..X",
    "X...X",
    "X....X",
    "X.....X",
    "X......X",
    "X.......X",
    "X........X",
    "X.....XXXXX",
    "X..X..X",
    "X.X X..X",
    "XX  X..X",
    "X    X..X",
    "     X..X",
    "      X..X",
    "      X..X",
    "       XX",
];

/// The hand cursor, over links: X black, . white.
const HAND: [&str; 21] = [
    "    XX",
    "   X..X",
    "   X..X",
    "   X..X",
    "   X..X",
    "   X..XXX",
    "   X..X..XXX",
    "   X..X..X..XX",
    "XX X..X..X..X.X",
    "X..X........X..X",
    "X...X..........X",
    " X.............X",
    "  X............X",
    "  X...........X",
    "   X..........X",
    "   X.........X",
    "    X........X",
    "    X........X",
    "     X......X",
    "     X......X",
    "     XXXXXXXX",
];

/// The pixel of a picture in characters at (`x`, `y`).
fn art(lines: &[&str], x: i32, y: i32) -> Option<u32> {
    let row = lines.get(y as usize)?;
    match row.as_bytes().get(x as usize)? {
        b'X' => Some(0),
        b'.' => Some(0xFF_FFFF),
        _ => None,
    }
}

/// The pixel of the system's cursor `id` at (`x`, `y`), and its hot spot.
fn cursor_pixel(id: u32, x: i32, y: i32) -> Option<u32> {
    let black = Some(0);
    let white = Some(0xFF_FFFF);
    match id {
        // IDC_IBEAM.
        32513 => {
            let bar = x == 15 && (2..30).contains(&y);
            let serif = (y == 1 || y == 30) && (12..19).contains(&x) && x != 15;
            (bar || serif).then_some(0)
        }
        // IDC_CROSS.
        32515 => ((x == 15 && y < 31) || (y == 15 && x < 31)).then_some(0),
        // IDC_SIZEWE, IDC_SIZENS, IDC_SIZEALL: lines with ends.
        32644 => (y == 15 && (4..28).contains(&x)
            || (x - 4).abs() + (y - 15).abs() < 4 && x >= 4
            || (x - 27).abs() + (y - 15).abs() < 4 && x <= 27)
            .then_some(0),
        32645 => (x == 15 && (4..28).contains(&y)
            || (y - 4).abs() + (x - 15).abs() < 4 && y >= 4
            || (y - 27).abs() + (x - 15).abs() < 4 && y <= 27)
            .then_some(0),
        32646 => {
            ((x == 15 && (2..30).contains(&y)) || (y == 15 && (2..30).contains(&x))).then_some(0)
        }
        // IDC_WAIT: an hourglass.
        32514 => {
            let (cx, top, bottom) = (15, 4, 27);
            if y == top || y == bottom {
                return ((8..23).contains(&x)).then_some(0);
            }
            if !(top..bottom).contains(&y) {
                return None;
            }
            let half = (y - 15).abs().max(1) * 7 / 11;
            if (x - cx).abs() == half {
                black
            } else if (x - cx).abs() < half {
                white
            } else {
                None
            }
        }
        // IDC_NO: a ring.
        32648 => {
            let d = ((x - 15) * (x - 15) + (y - 15) * (y - 15)) as f64;
            (d.sqrt() > 9.0 && d.sqrt() < 12.0 || (x - y).abs() < 2 && (6..25).contains(&x))
                .then_some(0)
        }
        // IDC_HAND: a pointing hand.
        32649 => art(&HAND, x, y),
        _ => art(&ARROW, x, y),
    }
}

/// The hot spot of the system's cursor `id`.
fn cursor_hotspot(id: u32) -> (i32, i32) {
    match id {
        32513 | 32514 | 32515 | 32644 | 32645 | 32646 | 32648 => (15, 15),
        32649 => (5, 0),
        _ => (0, 0),
    }
}

/// The question mark of IDI_QUESTION, which `icon_pixel` puts at
/// (10, 3) in the icon's balloon, in blue. Its sides, stem and dot are 3
/// pixels wide, as the "i" of IDI_ASTERISK is, and the top of its hook
/// and the gap above the dot are 2 pixels high.
const QUESTION_MARK: [&str; 16] = [
    "   .....",
    " .........",
    "...     ...",
    "...     ...",
    "        ...",
    "       ...",
    "      ...",
    "     ...",
    "    ...",
    "    ...",
    "    ...",
    "",
    "",
    "    ...",
    "    ...",
    "    ...",
];

/// Whether (`x`, `y`) is in the speech balloon of IDI_QUESTION and
/// IDI_ASTERISK: an oval over the top of the icon, with a tail that
/// points down from the middle of its bottom.
fn in_balloon(x: i32, y: i32) -> bool {
    // An oval 29 pixels wide and 23 high, centred on (15, 11).
    let (dx, dy) = (2 * x - 30, 2 * y - 22);
    let body = dx * dx * 23 * 23 + dy * dy * 29 * 29 < 29 * 29 * 23 * 23;
    let tail = (20..=28).contains(&y) && (12 + (y - 20) / 2..=20 - (y - 20) / 2).contains(&x);
    body || tail
}

/// The pixel of the speech balloon at (`x`, `y`), as Windows 95 and 98
/// draw their question and information icons: white, with a black edge
/// and a grey shadow below and to the right. `mark` gives the pixels of
/// the blue mark in it.
fn balloon(x: i32, y: i32, mark: bool) -> Option<u32> {
    if !in_balloon(x, y) {
        return in_balloon(x - 2, y - 2).then_some(0x80_8080);
    }
    let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .any(|(dx, dy)| !in_balloon(x + dx, y + dy));
    Some(if edge {
        0
    } else if mark {
        0xFF_0000
    } else {
        0xFF_FFFF
    })
}

/// The pixel of the system's icon `id` at (`x`, `y`).
fn icon_pixel(id: u32, x: i32, y: i32) -> Option<u32> {
    let disc = |color: u32| {
        let d = (x - 15) * (x - 15) + (y - 15) * (y - 15);
        if d < 13 * 13 {
            Some(color)
        } else if d < 14 * 14 {
            Some(0)
        } else {
            None
        }
    };
    match id {
        // IDI_HAND: a red disc with a white cross.
        32513 => {
            let cross = ((x - y).abs() < 2 || (x + y - 30).abs() < 2) && (8..23).contains(&x);
            if cross && disc(0).is_some() {
                Some(0xFF_FFFF)
            } else {
                disc(0x00_00FF)
            }
        }
        // IDI_QUESTION: a speech balloon with a question mark.
        32514 => balloon(x, y, art(&QUESTION_MARK, x - 10, y - 3).is_some()),
        // IDI_ASTERISK: a speech balloon with an "i".
        32516 => {
            let mark = (14..=16).contains(&x) && ((3..6).contains(&y) || (8..19).contains(&y));
            balloon(x, y, mark)
        }
        // IDI_EXCLAMATION: a yellow triangle with a mark.
        32515 => {
            let half = (y - 2) / 2;
            if !(2..30).contains(&y) || (x - 15).abs() > half {
                return None;
            }
            let mark = (x - 15).abs() < 2 && ((9..21).contains(&y) || (24..27).contains(&y));
            Some(if mark || (x - 15).abs() == half || y == 29 {
                0
            } else {
                0x00_FFFF
            })
        }
        // IDI_APPLICATION, IDI_WINLOGO: a window.
        _ => {
            if !(2..30).contains(&x) || !(4..28).contains(&y) {
                return None;
            }
            Some(if x == 2 || x == 29 || y == 4 || y == 27 {
                0
            } else if y < 9 {
                0x80_0000
            } else {
                0xFF_FFFF
            })
        }
    }
}

/// The standard arrow cursor's id.
pub const IDC_ARROW: u32 = 32512;

/// The system's cursor `id` (IDC_ARROW and the rest): made the first
/// time it is asked for.
pub fn system_cursor(cpu: &mut Cpu, id: u32) -> u32 {
    system_image(cpu, id, true)
}

/// The handle of the system cursor `id` if it was made already, else 0:
/// for code that has no `Cpu` to make one. USER makes the cursors of its
/// own classes as it starts (`class::register_system`).
pub fn made_system_cursor(state: &super::State, id: u32) -> u32 {
    made_system_image(state, id, true).unwrap_or(0)
}

/// The handle of the system icon or cursor `id`, if it was made already.
fn made_system_image(state: &super::State, id: u32, cursor: bool) -> Option<u32> {
    let key = format!("#{id}");
    state
        .icons
        .iter()
        .position(|i| {
            i.as_ref()
                .is_some_and(|i| i.module == 0 && i.name == key && i.cursor == cursor && i.shared)
        })
        .map(|i| ICON_BASE + STEP * i as u32)
}

fn system_image(cpu: &mut Cpu, id: u32, cursor: bool) -> u32 {
    system_image_said(cpu, id, cursor).0
}

/// A cursor of 32x32 made of `pixel`'s colors, as COLORREFs (None where
/// the screen shows), with its hot spot, for the running process: its
/// handle.
pub(crate) fn cursor_of(
    cpu: &mut Cpu,
    hotspot: (i32, i32),
    pixel: &dyn Fn(i32, i32) -> Option<u32>,
) -> u32 {
    let ic = icon_of(cpu, 32, 32, false, pixel);
    let pid = current_pid(cpu);
    add_icon(
        cpu,
        Icon {
            cursor: true,
            hotspot,
            pid,
            ..ic
        },
    )
}

/// `system_image`, and whether it was made before.
fn system_image_said(cpu: &mut Cpu, id: u32, cursor: bool) -> (u32, bool) {
    if let Some(handle) = made_system_image(user(cpu), id, cursor) {
        return (handle, true);
    }
    let key = format!("#{id}");
    let mut ic = if cursor {
        let mut ic = icon_of(cpu, 32, 32, true, &|x, y| cursor_pixel(id, x, y));
        ic.hotspot = cursor_hotspot(id);
        ic
    } else {
        icon_of(cpu, 32, 32, false, &|x, y| icon_pixel(id, x, y))
    };
    if !cursor {
        ic.hotspot = (16, 16);
    }
    keep(cpu, ic.mask);
    if ic.color != 0 {
        keep(cpu, ic.color);
    }
    ic.cursor = cursor;
    ic.shared = true;
    ic.name = key;
    ic.pid = 0;
    (add_icon(cpu, ic), false)
}

/// SetSystemCursor(cursor, id): the system's cursor `id` (an OCR_ value,
/// as LoadCursor and LoadImage take it) takes the picture of `cursor`,
/// and `cursor` is destroyed, as Windows 98 does. Every handle of the
/// system's cursor shows the new picture, the screen too if it is the
/// cursor set. FALSE for an id that isn't one of the system's cursors
/// and for a handle that isn't a cursor's.
pub fn set_system_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, id) = (args[0], args[1]);
    super::init(cpu);
    if !is_system_cursor(id) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let Some(ic) = icon(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_CURSOR_HANDLE);
        return Some(FALSE);
    };
    let system = system_image(cpu, id, true);
    if system == handle {
        return Some(TRUE);
    }
    // A shared cursor stays, so the system's gets copies of its bitmaps;
    // another one's bitmaps become the system's. An animated one's steps
    // come with them.
    let new = if ic.shared {
        with_copied_bitmaps(cpu, &ic)
    } else {
        let i = ((handle - ICON_BASE) / STEP) as usize;
        user(cpu).icons[i] = None;
        crate::win16::shapes::destroyed(cpu, handle);
        ic
    };
    for b in new.bitmaps() {
        keep(cpu, b);
    }
    let i = ((system - ICON_BASE) / STEP) as usize;
    let Some(old) = user(cpu).icons[i].clone() else {
        return Some(FALSE);
    };
    user(cpu).icons[i] = Some(Icon {
        width: new.width,
        height: new.height,
        hotspot: new.hotspot,
        mask: new.mask,
        color: new.color,
        steps: new.steps,
        ..old.clone()
    });
    for b in old.bitmaps() {
        if let Some(o) = gdi32::gdi(cpu).get_mut(b) {
            o.stock = false;
        }
        gdi32::delete_object_now(cpu, b);
    }
    if user(cpu).input.cursor_handle == system {
        super::cursor::refresh(cpu);
    }
    Some(TRUE)
}

/// `ic` with copies of its bitmaps: steps of an animated cursor that
/// share a frame share its copy.
fn with_copied_bitmaps(cpu: &mut Cpu, ic: &Icon) -> Icon {
    let copies: Vec<(u32, u32)> = ic
        .bitmaps()
        .into_iter()
        .map(|b| (b, copy_bitmap(cpu, b)))
        .collect();
    let copy = |b: u32| copies.iter().find(|c| c.0 == b).map_or(0, |c| c.1);
    let mut new = ic.clone();
    new.mask = copy(ic.mask);
    new.color = copy(ic.color);
    for s in new.steps.iter_mut() {
        s.mask = copy(s.mask);
        s.color = copy(s.color);
    }
    new
}

/// The system's icons and cursors a program may load.
fn is_system_icon(id: u32) -> bool {
    (32512..=32517).contains(&id)
}

fn is_system_cursor(id: u32) -> bool {
    matches!(id, 32512..=32516 | 32640..=32651)
}

// Icons and cursors from bits.

/// An icon or cursor from its resource's bits at `at` (a cursor's have
/// its hot spot first): None if they aren't a DIB it knows.
fn from_bits(cpu: &mut Cpu, at: u32, size: u32, is_icon: bool) -> Option<Icon> {
    let (hotspot, at) = if is_icon {
        ((0, 0), at)
    } else {
        let w = cpu.bus.guest_read_32(at);
        ((w as u16 as i32, (w >> 16) as u16 as i32), at + 4)
    };
    if size < 40 {
        return None;
    }
    let mut info = bitmap::read_info(cpu, at, 0, 0)?;
    info.height /= 2;
    let (w, h) = (info.width, info.abs_height());
    if w <= 0 || h <= 0 {
        return None;
    }
    let table = if info.bpp <= 8 {
        info.table_len * if info.core { 3 } else { 4 }
    } else {
        0
    };
    let xor_at = at + info.header_size + table;
    let xor = bitmap::read_dib(cpu, &info, xor_at, 0, h as u32)?;
    let mask_info = bitmap::DibInfo {
        width: w,
        height: info.height,
        bpp: 1,
        colors: vec![0, 0xFF_FFFF],
        masks: gdi32::surface::default_masks(1),
        table_len: 2,
        header_size: 40,
        ..bitmap::DibInfo::default()
    };
    let and_at = xor_at + info.stride() as u32 * h as u32;
    let and = bitmap::read_dib(cpu, &mask_info, and_at, 0, h as u32);
    let mono = info.bpp == 1
        && info.colors.first() == Some(&0)
        && info
            .colors
            .get(1)
            .is_some_and(|&c| c & 0xFF_FFFF == 0xFF_FFFF);
    let pixel = |x: i32, y: i32| {
        let transparent = and.as_ref().is_some_and(|a| a.get(x, y) != 0);
        let c = xor.marked_color(xor.get(x, y));
        if transparent && c & 0xFF_FFFF == 0 {
            None
        } else {
            Some(c)
        }
    };
    let mut ic = icon_of(cpu, w, h, mono, &pixel);
    // A pixel of the AND mask with a color under it inverts the screen:
    // its mask bit stays.
    if let Some(a) = and.as_ref()
        && let Some(mut m) = Surface::load_all(cpu, Target::Bitmap(ic.mask))
    {
        for y in 0..h {
            for x in 0..w {
                m.put(x, y, a.get(x, y));
            }
        }
        m.store(cpu);
    }
    ic.cursor = !is_icon;
    ic.hotspot = if is_icon { (w / 2, h / 2) } else { hotspot };
    Some(ic)
}

/// The id of the entry of the icon or cursor directory at `dir` that
/// best fits `cx` by `cy` (0: the default size) on the screen.
fn best_entry(cpu: &mut Cpu, dir: u32, is_icon: bool, cx: i32, cy: i32, flags: u32) -> Option<u32> {
    let want_bpp = if flags & LR_MONOCHROME != 0 { 1 } else { 32 };
    best_entry_of(cpu, dir, is_icon, (cx, cy), want_bpp)
}

/// `best_entry`, with the most bits a pixel that the image should have.
fn best_entry_of(
    cpu: &mut Cpu,
    dir: u32,
    is_icon: bool,
    (cx, cy): (i32, i32),
    want_bpp: i32,
) -> Option<u32> {
    let head = read_words(cpu, dir, 2);
    // GRPICONDIR: reserved and type, then the count in the low half of
    // the second word.
    let count = head[1] & 0xFFFF;
    if cpu.bus.guest_faulted() || count == 0 {
        return None;
    }
    let (cx, cy) = if cx == 0 && cy == 0 {
        if is_icon {
            (super::sysparams::metric(11), super::sysparams::metric(12))
        } else {
            (super::sysparams::metric(13), super::sysparams::metric(14))
        }
    } else {
        (cx, cy)
    };
    let mut best: Option<(i32, i32, u32)> = None;
    for i in 0..count {
        let e = dir + 6 + 14 * i;
        let mut b = [0u8; 14];
        cpu.bus.guest_read_bytes(e, &mut b);
        let (w, h, bpp) = if is_icon {
            let w = if b[0] == 0 { 256 } else { b[0] as i32 };
            let h = if b[1] == 0 { 256 } else { b[1] as i32 };
            let mut bpp = u16::from_le_bytes([b[6], b[7]]) as i32;
            if bpp == 0 {
                bpp = match b[2] {
                    2 => 1,
                    16 => 4,
                    0 => 8,
                    _ => 8,
                };
            }
            (w, h, bpp)
        } else {
            let w = u16::from_le_bytes([b[0], b[1]]) as i32;
            let h = u16::from_le_bytes([b[2], b[3]]) as i32 / 2;
            (w, h, u16::from_le_bytes([b[6], b[7]]) as i32)
        };
        let id = u16::from_le_bytes([b[12], b[13]]) as u32;
        let size_off = (w - cx).abs() + (h - cy).abs();
        let depth_off = if bpp > want_bpp {
            1000 + bpp
        } else {
            want_bpp - bpp
        };
        let better = match best {
            None => true,
            Some((s, d, _)) => size_off < s || (size_off == s && depth_off < d),
        };
        if better {
            best = Some((size_off, depth_off, id));
        }
    }
    best.map(|b| b.2)
}

/// LookupIconIdFromDirectory(dir, icon).
pub fn lookup_icon_id_from_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    lookup_icon_id_from_directory_ex(cpu, &[args[0], args[1], 0, 0, 0])
}

/// LookupIconIdFromDirectoryEx(dir, icon, cx, cy, flags).
pub fn lookup_icon_id_from_directory_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (dir, is_icon, cx, cy, flags) = (
        args[0],
        args[1] != 0,
        args[2] as i32,
        args[3] as i32,
        args[4],
    );
    if dir == 0 {
        return Some(0);
    }
    Some(best_entry(cpu, dir, is_icon, cx, cy, flags).unwrap_or(0))
}

/// CreateIconFromResource(bits, size, icon, version).
pub fn create_icon_from_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_icon_from_resource_ex(cpu, &[args[0], args[1], args[2], args[3], 0, 0, 0])
}

/// CreateIconFromResourceEx(bits, size, icon, version, cx, cy, flags).
pub fn create_icon_from_resource_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (bits, size, is_icon) = (args[0], args[1], args[2] != 0);
    if bits == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    match from_bits(cpu, bits, size, is_icon) {
        Some(ic) => Some(add_icon(cpu, ic)),
        None => {
            if cpu.bus.guest_faulted() {
                return None;
            }
            set_error(cpu, ERROR_INVALID_PARAMETER);
            Some(0)
        }
    }
}

/// Load an icon or cursor from the resources of `module`, the best of
/// its group for `cx` by `cy`: 0 with the error set if it isn't there.
fn load_from_module(
    cpu: &mut Cpu,
    module: u32,
    name: u32,
    is_icon: bool,
    cx: i32,
    cy: i32,
    flags: u32,
) -> Option<u32> {
    load_from_module_said(cpu, module, name, is_icon, cx, cy, flags).map(|(handle, _)| handle)
}

/// How `load_from_module_said` or `load_said` came to the handle it
/// gives.
enum Loaded {
    /// A shared one loaded before.
    Found,
    /// One of the system's made before, or none where the system has no
    /// such one: no lookup in a module (`load_said`).
    System,
    /// No group of that name, with the error the lookup gave.
    NoGroup(u32),
    /// One made now, or another error.
    Other,
}

/// `load_from_module`, and how it came to the handle.
fn load_from_module_said(
    cpu: &mut Cpu,
    module: u32,
    name: u32,
    is_icon: bool,
    cx: i32,
    cy: i32,
    flags: u32,
) -> Option<(u32, Loaded)> {
    let shared = flags & LR_SHARED != 0;
    let key = name_key(cpu, name);
    if shared {
        let found = user(cpu).icons.iter().position(|i| {
            i.as_ref().is_some_and(|i| {
                i.shared && i.module == module && i.name == key && i.cursor != is_icon
            })
        });
        if let Some(i) = found {
            return Some((ICON_BASE + STEP * i as u32, Loaded::Found));
        }
    }
    let group = if is_icon {
        RT_GROUP_ICON
    } else {
        RT_GROUP_CURSOR
    };
    let (dir, _) = match kernel32::resource_data(cpu, module, group, name)? {
        Ok(found) => found,
        Err(code) => {
            set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
            return Some((0, Loaded::NoGroup(code)));
        }
    };
    let failed = |cpu: &mut Cpu| {
        set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
        Some((0, Loaded::Other))
    };
    let Some(id) = best_entry(cpu, dir, is_icon, cx, cy, flags) else {
        return failed(cpu);
    };
    let kind = if is_icon { RT_ICON } else { RT_CURSOR };
    let Ok((bits, size)) = kernel32::resource_data(cpu, module, kind, id)? else {
        return failed(cpu);
    };
    let Some(mut ic) = from_bits(cpu, bits, size, is_icon) else {
        return failed(cpu);
    };
    ic.shared = shared;
    ic.module = module;
    ic.name = key;
    Some((add_icon(cpu, ic), Loaded::Other))
}

/// The bits of the image of `size` by `size` in the group that `icon` came
/// from, and how many bytes they are: the one with the most colours up to
/// `bpp` bits. None if the group has no such size, or the icon came from no
/// group.
fn image_of(cpu: &mut Cpu, icon: &Icon, size: i32, bpp: i32) -> Option<(u32, u32)> {
    if icon.module == 0 || icon.cursor || icon.name.is_empty() {
        return None;
    }
    let group = RT_GROUP_ICON as u16;
    let (dir, _) = kernel32::resource_of_type(cpu, icon.module, group, &icon.name).ok()?;
    let id = best_entry_of(cpu, dir, true, (size, size), bpp)?;
    let (bits, len) = kernel32::resource_data(cpu, icon.module, RT_ICON, id)?.ok()?;
    let info = bitmap::read_info(cpu, bits, 0, 0)?;
    ((info.width, info.abs_height()) == (size, 2 * size)).then_some((bits, len))
}

/// The 16 by 16 icon of the group that `icon` came from, if the group has
/// that size. Windows 95 and 98 SE show it in the caption of a window whose
/// class or WM_SETICON gave the big one alone. On a 256-colour desktop 98 SE
/// takes the 16-colour image of two (fixtures/probe-class-icon). The process
/// loads it once for each depth, as a shared icon under a name of its own.
pub fn small_of(cpu: &mut Cpu, icon: &Icon) -> Option<u32> {
    let depth = gdi32::dc::device_depth(cpu);
    let key = format!("{}\u{1}16@{depth}", icon.name);
    let pid = current_pid(cpu);
    let made = user(cpu).icons.iter().position(|i| {
        i.as_ref()
            .is_some_and(|i| i.pid == pid && i.module == icon.module && i.name == key)
    });
    if let Some(i) = made {
        return Some(ICON_BASE + STEP * i as u32);
    }
    let (bits, len) = image_of(cpu, icon, 16, if depth == 8 { 4 } else { 32 })?;
    let mut small = from_bits(cpu, bits, len, true)?;
    small.shared = true;
    small.module = icon.module;
    small.name = key;
    Some(add_icon(cpu, small))
}

/// The 32 by 32 image that `icon` was loaded from, in its own colours: the
/// icon's bitmap has the display's.
pub fn original_colors(cpu: &mut Cpu, icon: &Icon) -> Option<Surface> {
    let (at, _) = image_of(cpu, icon, 32, 32)?;
    let mut info = bitmap::read_info(cpu, at, 0, 0)?;
    info.height /= 2;
    let table = match info.bpp {
        1..=8 => info.table_len * if info.core { 3 } else { 4 },
        _ => 0,
    };
    bitmap::read_dib(cpu, &info, at + info.header_size + table, 0, 32)
}

/// A resource name as a shared icon keeps it to be found by: "#123" for
/// a number, given as one or as that string, and a string in capitals
/// otherwise, as resource names are compared without case. Not the
/// string's address, which a caller may reuse for the next name, as the
/// 16-bit CREATESTRUCT conversion does for each SS_ICON static.
fn name_key(cpu: &mut Cpu, name: u32) -> String {
    match super::Name::read(cpu, name) {
        Some(super::Name::Id(id)) => format!("#{id}"),
        Some(super::Name::Text(text)) => text.to_ascii_uppercase(),
        None => String::new(),
    }
}

/// LoadIconA(module, name).
pub fn load_icon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    load_service(cpu, args[0], args[1], true)
}

/// LoadCursorA(module, name).
pub fn load_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    load_service(cpu, args[0], args[1], false)
}

/// LoadIconA's or LoadCursorA's work (`is_icon` says which), for a
/// function of the built-in Windows that wants an icon or a cursor of
/// `module` (0: the system's) from Rust. It tells an idle proof nothing:
/// only the service the program called says whether the proof can
/// follow it (`idle::pure_call`), and the function calling this one may
/// change more, as a dialog's or a static control's creation does.
pub fn load_shared(cpu: &mut Cpu, module: u32, name: u32, is_icon: bool) -> Option<u32> {
    load_said(cpu, module, name, is_icon).map(|(handle, _)| handle)
}

/// `load_shared`, and how it came to the handle: `Loaded::System` for
/// one of the system's made before, or for none where the system has
/// no such one.
fn load_said(cpu: &mut Cpu, module: u32, name: u32, is_icon: bool) -> Option<(u32, Loaded)> {
    super::init(cpu);
    if module == 0 {
        let system = if is_icon {
            is_system_icon(name)
        } else {
            is_system_cursor(name)
        };
        if name < 0x1_0000 && system {
            let (handle, made_before) = system_image_said(cpu, name, !is_icon);
            let how = if made_before {
                Loaded::System
            } else {
                Loaded::Other
            };
            return Some((handle, how));
        }
        set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
        return Some((0, Loaded::System));
    }
    load_from_module_said(cpu, module, name, is_icon, 0, 0, LR_SHARED)
}

/// LoadIconA or LoadCursorA (`is_icon` says which) of `name` in `module`.
///
/// A call that finds the one it loaded before, or finds none, changes
/// nothing but the last error, which an idle proof follows
/// (`idle::pure_call`), as LoadAcceleratorsA's does when it finds none.
/// Wages of War asks for a cursor it doesn't have in every pass of the
/// loop it waits in while a movie plays, and sets the none it gets
/// (#2615). With a number for a name, such a call read no RAM but its
/// arguments, and for a lookup in a module, the module's headers and
/// its resource section (`idle::reads_also`). A group found that found
/// no memory for its pages may have got some of them
/// (`win16::resource::page_in`), which isn't nothing.
fn load_service(cpu: &mut Cpu, module: u32, name: u32, is_icon: bool) -> Option<u32> {
    let (handle, how) = load_said(cpu, module, name, is_icon)?;
    let number = name < 0x1_0000;
    match how {
        Loaded::System => unchanged(cpu, true),
        Loaded::Found => unchanged(cpu, number),
        Loaded::NoGroup(code) if code != ERROR_NOT_ENOUGH_MEMORY => {
            let reads = if number && *cpu.bus.observe.on {
                kernel32::resource_reads(cpu, module)
            } else {
                None
            };
            unchanged(cpu, reads.is_some());
            for (at, len) in reads.into_iter().flatten() {
                crate::idle::reads_also(cpu, at, len);
            }
        }
        _ => {}
    }
    Some(handle)
}

/// The service running changed nothing but RAM, registers and the last
/// error (`idle::pure_call`), and with `arguments_only`, read no RAM but
/// its arguments and what it names with `idle::reads_also`.
fn unchanged(cpu: &mut Cpu, arguments_only: bool) {
    crate::idle::pure_call(cpu, None);
    if arguments_only {
        crate::idle::reads_arguments(cpu);
    }
}

/// The bits of the packed DIB at `at` (its header and color table
/// first).
fn packed_bits(cpu: &mut Cpu, at: u32) -> Option<(bitmap::DibInfo, u32)> {
    let info = bitmap::read_info(cpu, at, 0, 0)?;
    let mut offset = info.header_size;
    if info.bpp <= 8 {
        offset += info.table_len * if info.core { 3 } else { 4 };
    } else if info.compression == 3 && info.header_size == 40 {
        offset += 12;
    }
    Some((info, at + offset))
}

/// A copy of the DIB header and color table at `at`, with the colors
/// LoadImage's LR_LOADTRANSPARENT and LR_LOADMAP3DCOLORS ask for; None
/// without either flag or without a color table. As LoadImage's
/// documentation has it: LR_LOADMAP3DCOLORS turns the table's
/// RGB(128,128,128), RGB(192,192,192) and RGB(223,223,223) into
/// COLOR_3DSHADOW, COLOR_3DFACE and COLOR_3DLIGHT, and
/// LR_LOADTRANSPARENT turns the table entry of the first pixel (in the
/// first byte of `bits`) into COLOR_WINDOW, or COLOR_3DFACE when
/// LR_LOADMAP3DCOLORS is given too. The documentation says
/// LR_LOADTRANSPARENT takes precedence, so the first pixel's entry is
/// set last: it ends as COLOR_3DFACE even when the scheme's face is one
/// of the three greys, which the mapping would turn into another color
/// if it ran after (as Wine's does). The resource keeps its colors.
fn mapped_colors(
    cpu: &mut Cpu,
    at: u32,
    info: &bitmap::DibInfo,
    bits: u32,
    flags: u32,
) -> Option<Vec<u8>> {
    use super::sysparams::{COLOR_3DLIGHT, COLOR_BTNFACE, COLOR_BTNSHADOW, COLOR_WINDOW};
    let map_3d = flags & LR_LOADMAP3DCOLORS != 0;
    if flags & (LR_LOADTRANSPARENT | LR_LOADMAP3DCOLORS) == 0 || info.bpp > 8 {
        return None;
    }
    let entry = if info.core { 3 } else { 4 };
    let mut data = header_and_table(cpu, at, info);
    let [window, shadow, face, light] =
        [COLOR_WINDOW, COLOR_BTNSHADOW, COLOR_BTNFACE, COLOR_3DLIGHT].map(|i| user(cpu).color(i));
    let first = if flags & LR_LOADTRANSPARENT != 0 {
        Some(u32::from(cpu.bus.guest_read_8(bits)) >> (8 - info.bpp))
    } else {
        None
    };
    // An RGBQUAD or RGBTRIPLE is blue, green, red; a COLORREF red first.
    let bgr = |color: u32| [(color >> 16) as u8, (color >> 8) as u8, color as u8];
    let table = &mut data[info.header_size as usize..];
    if map_3d {
        for color in table.chunks_exact_mut(entry as usize) {
            let to = match color[..3] {
                [128, 128, 128] => shadow,
                [192, 192, 192] => face,
                [223, 223, 223] => light,
                _ => continue,
            };
            color[..3].copy_from_slice(&bgr(to));
        }
    }
    if let Some(first) = first.filter(|&first| first < info.table_len) {
        let i = (first * entry) as usize;
        table[i..i + 3].copy_from_slice(&bgr(if map_3d { face } else { window }));
    }
    Some(data)
}

/// A copy of the DIB header at `at`, which `info` was read from, and its
/// color table.
fn header_and_table(cpu: &mut Cpu, at: u32, info: &bitmap::DibInfo) -> Vec<u8> {
    let entry = if info.core { 3 } else { 4 };
    let len = info.header_size + info.table_len * entry;
    let mut data = vec![0u8; len as usize];
    cpu.bus.guest_read_bytes(at, &mut data);
    data
}

/// A bitmap from the DIB whose header and color table are at `at`: one
/// of GDI's, or a DIB section. Its bits follow the table (a packed DIB)
/// unless `file_bits` says where they are (a bitmap file's bfOffBits).
/// The resource or the file ends at `end`. `flags` are LoadImage's, and
/// `size` its cx and cy: a bitmap is stretched to the width and the
/// height that aren't 0, as Windows stretches it (Wine's BITMAP_Load
/// does the same).
///
/// RLE codes with biSizeImage 0, which GDI refuses, take the size from
/// their bits to `end`: Windows 98 SE's LoadBitmap and LoadImage load
/// such a bitmap (fixtures/probe-rle-size-zero), and Deus Ex's splash
/// screen is one.
fn bitmap_from_dib(
    cpu: &mut Cpu,
    at: u32,
    end: u32,
    file_bits: Option<u32>,
    flags: u32,
    size: (i32, i32),
) -> Option<u32> {
    let Some((info, packed)) = packed_bits(cpu, at) else {
        return if cpu.bus.guest_faulted() {
            None
        } else {
            Some(0)
        };
    };
    let bits = file_bits.unwrap_or(packed);
    let dib_section = flags & LR_CREATEDIBSECTION != 0;
    let codes_size = info.rle_without_size().then(|| end.saturating_sub(bits));
    let mut data = match mapped_colors(cpu, at, &info, bits, flags) {
        Some(data) => data,
        None if codes_size.is_some() => header_and_table(cpu, at, &info),
        None => {
            let h = bitmap_from_parts(cpu, at, &info, bits, dib_section)?;
            return Some(stretched(cpu, h, size));
        }
    };
    if let Some(codes_size) = codes_size {
        // biSizeImage: a BITMAPINFOHEADER's, as only it has RLE codes.
        data[20..24].copy_from_slice(&codes_size.to_le_bytes());
    }
    // GDI reads the header and table from the program's memory. Without
    // room for the copy the load fails, so the program never gets the
    // bitmap's own colors in place of the ones it asked for.
    let Some(copy) = kernel32::alloc_pages(cpu, data.len() as u32) else {
        return Some(0);
    };
    cpu.bus.guest_write_bytes(copy, &data);
    let h = match bitmap::read_info(cpu, copy, 0, 0) {
        Some(info) => bitmap_from_parts(cpu, copy, &info, bits, dib_section),
        None => Some(0),
    };
    kernel32::free_pages(cpu, copy);
    h.map(|h| stretched(cpu, h, size))
}

/// The bitmap `h` stretched to `size`'s width and height where they
/// aren't 0, as LoadImage stretches one. The new bitmap is the one
/// CreateCompatibleBitmap makes in a DC that has `h` selected: a DIB
/// section of its colors, masks and row order (plain rows, as `h` has
/// even from an RLE DIB), or a bitmap of GDI's of its format. `h` itself
/// is deleted. With the size `h` already has, `h` comes back. When the
/// new one can't be made it is 0, and the load fails: the program gets
/// no bitmap rather than one of a size it didn't ask for.
fn stretched(cpu: &mut Cpu, h: u32, size: (i32, i32)) -> u32 {
    let Some((bw, bh)) = gdi32::gdi(cpu).bitmap(h).map(|b| (b.width, b.height)) else {
        return h;
    };
    let w = if size.0 > 0 { size.0 } else { bw };
    let ht = if size.1 > 0 { size.1 } else { bh };
    if (w, ht) == (bw, bh) {
        return h;
    }
    let src = gdi32::dc::create_compatible_dc(cpu, &[0]).unwrap_or(0);
    let dst = gdi32::dc::create_compatible_dc(cpu, &[0]).unwrap_or(0);
    let mut new = 0;
    let selected = src != 0 && gdi32::dc::select_object(cpu, &[src, h]).unwrap_or(0) != 0;
    if selected && dst != 0 {
        let args = [src, w as u32, ht as u32];
        new = bitmap::create_compatible_bitmap(cpu, &args).unwrap_or(0);
        if new != 0 {
            gdi32::dc::select_object(cpu, &[dst, new]);
            stretched_dc(cpu, dst);
            let (w, ht, bw, bh) = (w as u32, ht as u32, bw as u32, bh as u32);
            let a = [dst, 0, 0, w, ht, src, 0, 0, bw, bh, 0x00CC_0020];
            gdi32::draw::stretch_blt(cpu, &a);
        }
    }
    for dc in [src, dst] {
        if dc != 0 {
            gdi32::dc::delete_dc(cpu, &[dc]);
        }
    }
    gdi32::delete_object(cpu, &[h]);
    new
}

/// Set the memory DC `dc` that a copy of another size is drawn into to
/// drop rows and columns (COLORONCOLOR): in a new DC's BLACKONWHITE a
/// shrink merges pixels, and a smaller copy would come out darker.
/// Windows 98 SE's CopyImage of an icon averages them instead
/// (fixtures/probe-enh-metafile, "CopyImage 32 to 16"), a stretch GDI
/// here doesn't have yet (#4574).
fn stretched_dc(cpu: &mut Cpu, dc: u32) {
    gdi32::dc::set_stretch_blt_mode(cpu, &[dc, gdi32::dc::COLORONCOLOR]);
}

/// A bitmap from the DIB header and color table at `at`, which `info`
/// was read from, and its bits at `bits`: one of GDI's, or a DIB
/// section.
fn bitmap_from_parts(
    cpu: &mut Cpu,
    at: u32,
    info: &bitmap::DibInfo,
    bits: u32,
    dib_section: bool,
) -> Option<u32> {
    if dib_section {
        if let Some(h) = bitmap::unpacked_dib_section(cpu, info, bits) {
            return Some(h);
        }
        let h = bitmap::create_dib_section(cpu, &[0, at, 0, 0, 0, 0])?;
        let to = gdi32::gdi(cpu)
            .bitmap(h)
            .and_then(|b| b.dib.as_ref())
            .map_or(0, |d| d.bits);
        if to != 0 {
            // No more than the section's own bits hold.
            let size = if info.image_size != 0 && info.compression != 0 {
                info.image_size.min(info.bits_size())
            } else {
                info.bits_size()
            };
            let mut data = vec![0u8; size as usize];
            cpu.bus.guest_read_bytes(bits, &mut data);
            cpu.bus.guest_write_bytes(to, &data);
        }
        return Some(h);
    }
    // The desktop window, whose DC it is, as GetDC(NULL) makes it: with
    // no DC CreateDIBitmap makes nothing.
    super::init(cpu);
    let screen = super::paint::window_dc(cpu, super::DESKTOP, 0, None);
    // USER makes it on a DC of its own: LoadBitmap's bitmap has the
    // display's depth after SetDIBits of RLE codes into a 1-bit section
    // left the screen's DC making 1-bit bitmaps (`Dc::one_bit`), though
    // CreateDIBitmap on that DC makes a 1-bit one
    // (fixtures/probe-gdi-upload/edge.c).
    let marked = gdi32::gdi(cpu)
        .dc_mut(screen)
        .map(|dc| std::mem::replace(&mut *dc.one_bit, false));
    let h = bitmap::create_di_bitmap(cpu, &[screen, at, 4, bits, at, 0]);
    if let Some(marked) = marked
        && let Some(dc) = gdi32::gdi(cpu).dc_mut(screen)
    {
        *dc.one_bit = marked;
    }
    super::paint::release_dc(cpu, &[0, screen]);
    h
}

/// LoadBitmapA(module, name).
pub fn load_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (module, name) = (args[0], args[1]);
    if module == 0 {
        // The system's bitmaps (OBM_): an empty one of their size.
        let depth = gdi32::dc::device_depth(cpu) as u16;
        let h = bitmap::new_ddb(cpu, 16, 16, depth);
        return Some(h);
    }
    match kernel32::resource_data(cpu, module, RT_BITMAP, name)? {
        Ok((at, len)) => bitmap_from_dib(cpu, at, at.wrapping_add(len), None, 0, (0, 0)),
        Err(_) => {
            set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
            Some(0)
        }
    }
}

/// A file read into pages of the program's memory, for LR_LOADFROMFILE:
/// its address and size, which the caller frees. Some(None) if it can't
/// be read.
fn load_file(cpu: &mut Cpu, name: u32) -> Option<Option<(u32, u32)>> {
    kernel32::read_whole_file(cpu, name)
}

/// An icon or cursor from the .ICO or .CUR file read to `at`, `size`
/// bytes long: the image of its directory whose width is nearest `cx`
/// (32 for 0). The directory has each image's offset where a group has
/// its id, and a cursor's hot spot where an icon's planes and bits are.
/// None if the image isn't all in the file.
fn from_icon_file(cpu: &mut Cpu, at: u32, size: u32, is_icon: bool, cx: i32) -> Option<Icon> {
    if size < 6 {
        return None;
    }
    let count = (cpu.bus.guest_read_16(at + 4) as u32).min((size - 6) / 16);
    let want = if cx == 0 { 32 } else { cx };
    let mut best: Option<(i32, u32)> = None;
    for i in 0..count {
        let w = cpu.bus.guest_read_8(at + 6 + 16 * i) as i32;
        let w = if w == 0 { 256 } else { w };
        let off = (w - want).abs();
        if best.is_none_or(|(o, _)| off < o) {
            best = Some((off, i));
        }
    }
    let e = at + 6 + 16 * best?.1;
    let hot = cpu.bus.guest_read_32(e + 4);
    let len = cpu.bus.guest_read_32(e + 8);
    let offset = cpu.bus.guest_read_32(e + 12);
    if offset.checked_add(len).is_none_or(|end| end > size) {
        return None;
    }
    let mut ic = from_bits(cpu, at + offset, len, true)?;
    if !is_icon {
        ic.cursor = true;
        ic.hotspot = (hot as u16 as i32, (hot >> 16) as u16 as i32);
    }
    Some(ic)
}

/// "RIFF", "ACON" and the chunks of an .ANI file, as little-endian
/// numbers.
const RIFF: u32 = u32::from_le_bytes(*b"RIFF");
const ACON: u32 = u32::from_le_bytes(*b"ACON");
const ANIH: u32 = u32::from_le_bytes(*b"anih");
const RATE: u32 = u32::from_le_bytes(*b"rate");
const SEQ: u32 = u32::from_le_bytes(*b"seq ");
const LIST: u32 = u32::from_le_bytes(*b"LIST");
const FRAM: u32 = u32::from_le_bytes(*b"fram");
const ICON: u32 = u32::from_le_bytes(*b"icon");
/// The flags of an .ANI file's header: its frames are .ICO or .CUR
/// files, and a "seq " chunk orders them.
const AF_ICON: u32 = 1;
const AF_SEQUENCE: u32 = 2;

/// The chunks of a RIFF list from `from` to `end` in `data`: each one's
/// id, and where its data starts and ends. A chunk's data is padded to
/// an even length; one that runs past `end` is cut there.
fn riff_chunks(data: &[u8], from: usize, end: usize) -> Vec<(u32, usize, usize)> {
    let word = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let mut chunks = Vec::new();
    let mut o = from;
    // `o` saturates past a chunk whose length runs off the end; on a
    // 32-bit host (the web build) `o + 8` would then overflow.
    while end.saturating_sub(o) >= 8 {
        let (id, len) = (word(o), word(o + 4) as usize);
        let body = o + 8;
        chunks.push((id, body, body.saturating_add(len).min(end)));
        o = body.saturating_add(len).saturating_add(len & 1);
    }
    chunks
}

/// An animated cursor from the .ANI file read to `at`, `size` bytes
/// long, as Windows 98's LoadImage and LoadCursorFromFile load one: a
/// RIFF "ACON" whose "anih" chunk gives the counts of frames and steps,
/// the rate and the flags, whose "LIST fram" holds the frames as "icon"
/// chunks, each an .ICO or .CUR file, and whose "rate" and "seq "
/// chunks may give each step its jiffies and its frame. None for raw
/// frames (no AF_ICON), which Wine doesn't load either, and for a file
/// whose steps show frames it doesn't have.
fn from_ani_file(cpu: &mut Cpu, at: u32, size: u32, is_icon: bool, cx: i32) -> Option<Icon> {
    let mut data = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(at, &mut data);
    let word = |o: usize| {
        data.get(o..o + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    if word(8)? != ACON {
        return None;
    }
    let end = (word(4)? as usize).saturating_add(8).min(data.len());
    let chunks = riff_chunks(&data, 12, end);
    let chunk = |id: u32| chunks.iter().find(|c| c.0 == id).map(|c| (c.1, c.2));
    let (header, header_end) = chunk(ANIH)?;
    if header_end - header < 36 {
        return None;
    }
    let (frames, steps) = (word(header + 4)?, word(header + 8)?);
    let (rate, flags) = (word(header + 28)?, word(header + 32)?);
    if flags & AF_ICON == 0 || frames == 0 {
        return None;
    }
    let steps = if steps == 0 { frames } else { steps };
    let list = chunks
        .iter()
        .find(|c| c.0 == LIST && c.2 - c.1 >= 4 && word(c.1) == Some(FRAM))?;
    let files: Vec<(usize, usize)> = riff_chunks(&data, list.1 + 4, list.2)
        .into_iter()
        .filter(|c| c.0 == ICON)
        .map(|c| (c.1, c.2))
        .take(frames as usize)
        .collect();
    // Each step's frame and jiffies: without a sequence the steps show
    // the frames in order, and without rates each the header's.
    let seq = chunk(SEQ).filter(|_| flags & AF_SEQUENCE != 0);
    let count = match seq {
        Some(_) => steps,
        None => steps.min(files.len() as u32),
    };
    let entry = |list: Option<(usize, usize)>, i: u32| {
        let (from, end) = list?;
        let o = from + 4 * i as usize;
        if o + 4 <= end { word(o) } else { None }
    };
    let plan: Vec<(u32, u32)> = (0..count)
        .map(|i| {
            let frame = if seq.is_some() {
                entry(seq, i)
            } else {
                Some(i)
            };
            let jiffies = entry(chunk(RATE), i).unwrap_or(rate);
            frame.map(|f| (f, jiffies))
        })
        .collect::<Option<_>>()?;
    let mut made: Vec<Option<Icon>> = Vec::new();
    for &(from, end) in &files {
        made.push(from_icon_file(
            cpu,
            at + from as u32,
            (end - from) as u32,
            is_icon,
            cx,
        ));
    }
    let shown = plan
        .iter()
        .all(|&(f, _)| made.get(f as usize).is_some_and(|m| m.is_some()));
    if plan.is_empty() || !shown {
        for ic in made.iter().flatten() {
            for b in ic.bitmaps() {
                gdi32::delete_object_now(cpu, b);
            }
        }
        return None;
    }
    // The frames no step shows go.
    for (i, ic) in made.iter().enumerate() {
        if let Some(ic) = ic
            && !plan.iter().any(|&(f, _)| f as usize == i)
        {
            for b in ic.bitmaps() {
                gdi32::delete_object_now(cpu, b);
            }
        }
    }
    let frame = |f: u32| made[f as usize].as_ref().unwrap();
    let steps = plan
        .iter()
        .map(|&(f, jiffies)| {
            let ic = frame(f);
            AniStep {
                width: ic.width,
                height: ic.height,
                hotspot: ic.hotspot,
                mask: ic.mask,
                color: ic.color,
                jiffies,
            }
        })
        .collect();
    Some(Icon {
        steps: Since(steps),
        ..frame(plan[0].0).clone()
    })
}

/// LoadCursorFromFileA(name): a cursor from a .CUR or .ANI file, as
/// LoadImage loads one at the system's size.
pub fn load_cursor_from_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = LR_LOADFROMFILE | LR_DEFAULTSIZE;
    load_image(cpu, &[0, args[0], IMAGE_CURSOR, 0, 0, flags])
}

/// LoadImageA(module, name, type, cx, cy, flags).
pub fn load_image(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[module, name, kind, cx, cy, flags] = args else {
        unreachable!()
    };
    super::init(cpu);
    let (mut cx, mut cy) = (cx as i32, cy as i32);
    if flags & LR_DEFAULTSIZE != 0 && cx == 0 && cy == 0 && kind != IMAGE_BITMAP {
        let base = if kind == IMAGE_ICON { 11 } else { 13 };
        cx = super::sysparams::metric(base);
        cy = super::sysparams::metric(base + 1);
    }
    if flags & LR_LOADFROMFILE != 0 {
        let Some((at, size)) = load_file(cpu, name)? else {
            return Some(0);
        };
        let result = match kind {
            IMAGE_BITMAP => {
                // A BITMAPFILEHEADER, then the packed DIB.
                let magic = cpu.bus.guest_read_16(at);
                if magic == 0x4D42 && size > 14 {
                    // bfOffBits, where 0 has the bits follow the color
                    // table, as Wine's LoadImage reads it.
                    let offset = cpu.bus.guest_read_32(at + 10);
                    let bits = (offset != 0).then(|| at.wrapping_add(offset));
                    bitmap_from_dib(cpu, at + 14, at + size, bits, flags, (cx, cy))
                } else {
                    Some(0)
                }
            }
            _ => {
                // An .ANI file is a RIFF one, whichever kind is asked for,
                // as Wine's LoadImage has it.
                let is_icon = kind == IMAGE_ICON;
                let made = if size >= 12 && cpu.bus.guest_read_32(at) == RIFF {
                    from_ani_file(cpu, at, size, is_icon, cx)
                } else {
                    from_icon_file(cpu, at, size, is_icon, cx)
                };
                Some(made.map_or(0, |ic| add_icon(cpu, ic)))
            }
        };
        kernel32::free_pages(cpu, at);
        return result;
    }
    match kind {
        IMAGE_BITMAP => {
            if module == 0 {
                // The system's bitmaps are stretched as a module's are.
                let h = load_bitmap(cpu, &[0, name])?;
                return Some(stretched(cpu, h, (cx, cy)));
            }
            match kernel32::resource_data(cpu, module, RT_BITMAP, name)? {
                Ok((at, len)) => {
                    bitmap_from_dib(cpu, at, at.wrapping_add(len), None, flags, (cx, cy))
                }
                Err(_) => {
                    set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
                    Some(0)
                }
            }
        }
        IMAGE_ICON | IMAGE_CURSOR => {
            let is_icon = kind == IMAGE_ICON;
            if module == 0 {
                return load_shared(cpu, 0, name, is_icon);
            }
            load_from_module(cpu, module, name, is_icon, cx, cy, flags)
        }
        _ => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            Some(0)
        }
    }
}

// Icons and cursors made by programs.

/// A bitmap of GDI's that is a copy of `handle`, as a bitmap of GDI's.
pub fn copy_bitmap(cpu: &mut Cpu, handle: u32) -> u32 {
    let Some(b) = gdi32::gdi(cpu).bitmap(handle).cloned() else {
        return 0;
    };
    if b.dib.is_none() {
        // Its rows as they are, which are in the program's memory for a
        // bitmap in Windows 3.1's GDI heap.
        let rows = Surface::load_all(cpu, Target::Bitmap(handle));
        let Some(mut copy) = gdi32::gdi(cpu).bitmap(handle).cloned() else {
            return 0;
        };
        copy.dc = 0;
        *copy.fresh = Vec::new();
        if let Some(rows) = rows {
            copy.bits = rows.data;
        }
        return gdi32::add(cpu, gdi32::Kind::Bitmap { bitmap: copy });
    }
    let bpp = (b.bpp * b.planes).max(1);
    let new = bitmap::new_ddb(cpu, b.width, b.height, bpp);
    let (Some(src), Some(mut dst)) = (
        Surface::load_all(cpu, Target::Bitmap(handle)),
        Surface::load_all(cpu, Target::Bitmap(new)),
    ) else {
        return new;
    };
    for y in 0..b.height {
        for x in 0..b.width {
            let v = dst.value_from(&src, src.get(x, y));
            dst.put(x, y, v);
        }
    }
    dst.store(cpu);
    new
}

/// CreateIcon(module, width, height, planes, bpp, and bits, xor bits).
pub fn create_icon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, w, h, planes, bpp, and, xor] = args else {
        unreachable!()
    };
    let (w, h) = (w as i32, h as i32);
    if w <= 0 || h <= 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let mono = planes as u8 as u32 * bpp as u8 as u32 == 1;
    let ic = if mono {
        let stride = gdi32::surface::ddb_stride(w, 1) * h as usize;
        let mut bits = vec![0u8; 2 * stride];
        cpu.bus.guest_read_bytes(and, &mut bits[..stride]);
        cpu.bus.guest_read_bytes(xor, &mut bits[stride..]);
        let mask = bitmap::new_ddb_with(cpu, w, 2 * h, 1, &bits);
        Icon {
            width: w,
            height: h,
            mask,
            ..Icon::default()
        }
    } else {
        let mask = bitmap::create_bitmap(cpu, &[w as u32, h as u32, 1, 1, and])?;
        let color = bitmap::create_bitmap(cpu, &[w as u32, h as u32, planes, bpp, xor])?;
        Icon {
            width: w,
            height: h,
            mask,
            color,
            ..Icon::default()
        }
    };
    if cpu.bus.guest_faulted() {
        return None;
    }
    let ic = Icon {
        hotspot: (w / 2, h / 2),
        pid: current_pid(cpu),
        ..ic
    };
    Some(add_icon(cpu, ic))
}

/// CreateCursor(module, x hot, y hot, width, height, and bits, xor bits).
pub fn create_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[module, x, y, w, h, and, xor] = args else {
        unreachable!()
    };
    let handle = create_icon(cpu, &[module, w, h, 1, 1, and, xor])?;
    let i = (handle.wrapping_sub(ICON_BASE) / STEP) as usize;
    if let Some(Some(ic)) = user(cpu).icons.get_mut(i) {
        ic.cursor = true;
        ic.hotspot = (x as i32, y as i32);
    }
    Some(handle)
}

/// CreateIconIndirect(info): the bitmaps are copied.
pub fn create_icon_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let w = read_words(cpu, args[0], 5);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let (is_icon, hx, hy, mask, color) = (w[0] != 0, w[1] as i32, w[2] as i32, w[3], w[4]);
    let Some(m) = gdi32::gdi(cpu).bitmap(mask).cloned() else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    let height = if color == 0 { m.height / 2 } else { m.height };
    let ic = Icon {
        width: m.width,
        height,
        cursor: !is_icon,
        hotspot: if is_icon {
            (m.width / 2, height / 2)
        } else {
            (hx, hy)
        },
        mask: copy_bitmap(cpu, mask),
        color: if color != 0 {
            copy_bitmap(cpu, color)
        } else {
            0
        },
        pid: current_pid(cpu),
        ..Icon::default()
    };
    Some(add_icon(cpu, ic))
}

/// DestroyIcon(icon) and DestroyCursor: a shared one stays.
pub fn destroy_icon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(ic) = icon(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_ICON_HANDLE);
        return Some(FALSE);
    };
    if ic.shared {
        return Some(TRUE);
    }
    free_icon(cpu, args[0], &ic);
    Some(TRUE)
}

/// A 16-bit program frees the memory of the icon or cursor `handle`, which
/// destroys a shared one too.
pub(crate) fn free_memory(cpu: &mut Cpu, handle: u32) {
    if let Some(ic) = icon(cpu, handle) {
        free_icon(cpu, handle, &ic);
    }
}

/// Makes the icon or cursor `handle` one that LoadIcon or LoadCursor gave.
#[cfg(test)]
pub(crate) fn share(cpu: &mut Cpu, handle: u32) {
    let i = ((handle - ICON_BASE) / STEP) as usize;
    user(cpu).icons[i].as_mut().unwrap().shared = true;
}

fn free_icon(cpu: &mut Cpu, handle: u32, ic: &Icon) {
    crate::win16::shapes::destroyed(cpu, handle);
    for b in ic.bitmaps() {
        gdi32::delete_object_now(cpu, b);
    }
    let i = ((handle - ICON_BASE) / STEP) as usize;
    if let Some(slot) = user(cpu).icons.get_mut(i) {
        *slot = None;
    }
}

/// CopyIcon(icon). The copy of an animated cursor is its first step's
/// picture, as GetIconInfo gives it.
pub fn copy_icon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(ic) = icon(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_ICON_HANDLE);
        return Some(0);
    };
    let copy = Icon {
        mask: copy_bitmap(cpu, ic.mask),
        color: if ic.color != 0 {
            copy_bitmap(cpu, ic.color)
        } else {
            0
        },
        shared: false,
        pid: current_pid(cpu),
        steps: Since(Vec::new()),
        ..ic
    };
    Some(add_icon(cpu, copy))
}

/// GetIconInfo(icon, info): copies of its bitmaps.
pub fn get_icon_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(ic) = icon(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_ICON_HANDLE);
        return Some(FALSE);
    };
    let mask = copy_bitmap(cpu, ic.mask);
    let color = if ic.color != 0 {
        copy_bitmap(cpu, ic.color)
    } else {
        0
    };
    let words = [
        !ic.cursor as u32,
        ic.hotspot.0 as u32,
        ic.hotspot.1 as u32,
        mask,
        color,
    ];
    write_words(cpu, args[1], &words);
    Some(TRUE)
}

/// CopyImage(image, type, cx, cy, flags).
pub fn copy_image(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[image, kind, cx, cy, flags] = args else {
        unreachable!()
    };
    let copy = match kind {
        IMAGE_BITMAP => {
            let Some(b) = gdi32::gdi(cpu).bitmap(image).cloned() else {
                return Some(0);
            };
            let (cx, cy) = (cx as i32, cy as i32);
            if (cx == 0 || cx == b.width) && (cy == 0 || cy == b.height) {
                copy_bitmap(cpu, image)
            } else {
                // A copy of another size: stretched.
                let (w, h) = (
                    if cx == 0 { b.width } else { cx },
                    if cy == 0 { b.height } else { cy },
                );
                let new = bitmap::new_ddb(cpu, w, h, (b.bpp * b.planes).max(1));
                let src = gdi32::dc::create_compatible_dc(cpu, &[0])?;
                let dst = gdi32::dc::create_compatible_dc(cpu, &[0])?;
                gdi32::dc::select_object(cpu, &[src, image]);
                gdi32::dc::select_object(cpu, &[dst, new]);
                stretched_dc(cpu, dst);
                let a = [
                    dst,
                    0,
                    0,
                    w as u32,
                    h as u32,
                    src,
                    0,
                    0,
                    b.width as u32,
                    b.height as u32,
                    0x00CC_0020,
                ];
                gdi32::draw::stretch_blt(cpu, &a);
                gdi32::dc::delete_dc(cpu, &[src]);
                gdi32::dc::delete_dc(cpu, &[dst]);
                new
            }
        }
        IMAGE_ICON | IMAGE_CURSOR => copy_icon(cpu, &[image])?,
        _ => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
    };
    if flags & LR_COPYDELETEORG != 0 && copy != 0 {
        if kind == IMAGE_BITMAP {
            gdi32::delete_object(cpu, &[image]);
        } else {
            destroy_icon(cpu, &[image]);
        }
    }
    Some(copy)
}

// Strings.

/// The string `id` of the module's string table, as UTF-16 units.
pub fn string_units(cpu: &mut Cpu, module: u32, id: u32) -> Option<Option<Vec<u16>>> {
    let block = (id >> 4) + 1;
    let (at, size) = match kernel32::resource_data(cpu, module, RT_STRING, block)? {
        Ok(found) => found,
        Err(_) => return Some(None),
    };
    let mut p = at;
    let end = at + size;
    for _ in 0..(id & 15) {
        let len = cpu.bus.guest_read_16(p) as u32;
        p += 2 + 2 * len;
        if p >= end {
            return Some(None);
        }
    }
    let len = cpu.bus.guest_read_16(p) as usize;
    let mut bytes = vec![0u8; 2 * len];
    cpu.bus.guest_read_bytes(p + 2, &mut bytes);
    Some(Some(
        bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect(),
    ))
}

/// LoadStringA(module, id, buffer, size): how many bytes it copied.
pub fn load_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (module, id, buffer, size) = (args[0], args[1] & 0xFFFF, args[2], args[3]);
    let units = string_units(cpu, module, id)?.unwrap_or_default();
    if buffer == 0 {
        return Some(0);
    }
    let bytes = crate::win32::nls::ansi(cpu).encode(&units);
    if size == 0 {
        return Some(0);
    }
    Some(super::copy_out(cpu, buffer, size, &bytes))
}

/// LoadStringW(module, id, buffer, size): Windows 95 has it.
pub fn load_string_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (module, id, buffer, size) = (args[0], args[1] & 0xFFFF, args[2], args[3]);
    let units = string_units(cpu, module, id)?.unwrap_or_default();
    if buffer == 0 || size == 0 {
        return Some(0);
    }
    let n = units.len().min(size as usize - 1);
    let mut bytes: Vec<u8> = units[..n].iter().flat_map(|c| c.to_le_bytes()).collect();
    bytes.extend([0, 0]);
    cpu.bus.guest_write_bytes(buffer, &bytes);
    Some(n as u32)
}

// Accelerator tables.

fn accel_table(cpu: &mut Cpu, handle: u32) -> Option<Vec<Accel>> {
    let i = handle.checked_sub(ACCEL_BASE)?;
    if i % STEP != 0 {
        return None;
    }
    user(cpu).accels.get((i / STEP) as usize)?.clone()
}

fn add_accels(cpu: &mut Cpu, table: Vec<Accel>) -> u32 {
    let accels = &mut user(cpu).accels;
    let i = match accels.iter().position(|a| a.is_none()) {
        Some(i) => i,
        None => {
            accels.push(None);
            accels.len() - 1
        }
    };
    accels[i] = Some(table);
    ACCEL_BASE + STEP * i as u32
}

/// LoadAcceleratorsA(module, name): the table, 8 bytes an entry, the
/// last one marked.
pub fn load_accelerators(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, size) = match kernel32::resource_data(cpu, args[0], RT_ACCELERATOR, args[1])? {
        Ok(found) => found,
        Err(code) => {
            // No table: nothing changes but the last error, which an idle
            // proof can follow (`idle::pure_call`). Railroad Tycoon II asks
            // for one it doesn't have in every pass of its main loop. A
            // table found that found no memory for its pages may have got
            // some of them (`win16::resource::page_in`).
            set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
            if code != ERROR_NOT_ENOUGH_MEMORY {
                crate::idle::pure_call(cpu, None);
            }
            return Some(0);
        }
    };
    let mut table = Vec::new();
    for i in 0..size / 8 {
        let e = at + 8 * i;
        let virt = cpu.bus.guest_read_16(e);
        table.push(Accel {
            virt: virt as u8 & 0x7F,
            key: cpu.bus.guest_read_16(e + 2),
            cmd: cpu.bus.guest_read_16(e + 4),
        });
        if virt & 0x80 != 0 {
            break;
        }
    }
    Some(add_accels(cpu, table))
}

/// CreateAcceleratorTableA(entries, count): ACCEL is 6 bytes.
pub fn create_accelerator_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, count) = (args[0], args[1] as i32);
    if count <= 0 || at == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    if !cpu.bus.guest_probe(at, 6 * count as usize, false) {
        return None;
    }
    let mut bytes = vec![0u8; 6 * count as usize];
    cpu.bus.guest_read_bytes(at, &mut bytes);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let table = bytes
        .chunks(6)
        .map(|c| Accel {
            virt: c[0] & 0x7F,
            key: u16::from_le_bytes([c[2], c[3]]),
            cmd: u16::from_le_bytes([c[4], c[5]]),
        })
        .collect();
    Some(add_accels(cpu, table))
}

/// DestroyAcceleratorTable(table).
pub fn destroy_accelerator_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if accel_table(cpu, args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_ACCEL_HANDLE);
        return Some(FALSE);
    }
    let i = ((args[0] - ACCEL_BASE) / STEP) as usize;
    user(cpu).accels[i] = None;
    Some(TRUE)
}

/// CopyAcceleratorTableA(table, entries, count): how many it copied, or
/// with no buffer how many there are.
pub fn copy_accelerator_table(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(table) = accel_table(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_ACCEL_HANDLE);
        return Some(0);
    };
    if args[1] == 0 {
        return Some(table.len() as u32);
    }
    let n = table.len().min(args[2] as usize);
    let mut bytes = Vec::new();
    for a in table.iter().take(n) {
        bytes.push(a.virt);
        bytes.push(0);
        bytes.extend(a.key.to_le_bytes());
        bytes.extend(a.cmd.to_le_bytes());
    }
    cpu.bus.guest_write_bytes(args[1], &bytes);
    Some(n as u32)
}

const TASK_RESOURCE: u16 = 18;

/// TranslateAcceleratorA(hwnd, table, msg): whether a key of the message
/// is in the table, which sends the window its WM_COMMAND.
///
/// A key for the help viewer's windows is none of the program's: the
/// viewer is another process on Windows, whose messages never come to the
/// program's loop. Here they do, and Alt+F4 in the help would close the
/// program where its table has that key (#5262). A window of the program's
/// own that the viewer owns is still the program's.
pub fn translate_accelerator(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, handle, at) = (args[0], args[1], args[2]);
    let Some(table) = accel_table(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_ACCEL_HANDLE);
        return Some(0);
    };
    if at == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let m = read_words(cpu, at, 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let (message, key) = (m[1], m[2]);
    let virt = match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => true,
        WM_CHAR | WM_SYSCHAR => false,
        _ => return Some(0),
    };
    let state = user(cpu);
    if super::winhelp::is_viewer_frame(state, state.top_level(m[0])) {
        return Some(0);
    }
    let input = &state.input;
    let down = |vk: usize| input.keys.get(vk).is_some_and(|&k| k & 0x80 != 0);
    let (shift, ctrl, alt) = (down(0x10), down(0x11), down(0x12));
    let found = table.iter().find(|a| {
        if virt != (a.virt & FVIRTKEY != 0) {
            return false;
        }
        if virt {
            a.key as u32 == key & 0xFFFF
                && (a.virt & FSHIFT != 0) == shift
                && (a.virt & FCONTROL != 0) == ctrl
                && (a.virt & FALT != 0) == alt
        } else {
            a.key as u32 == key & 0xFFFF && ((a.virt & FALT != 0) == (message == WM_SYSCHAR))
        }
    });
    let Some(a) = found.copied() else {
        return Some(0);
    };
    if !user(cpu).is_window(hwnd) {
        set_error(cpu, super::ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    }
    // A command of the window's system menu goes as WM_SYSCOMMAND.
    let system = a.cmd >= 0xF000;
    let msg = if system { WM_SYSCOMMAND } else { WM_COMMAND };
    let wp = a.cmd as u32 | if system { 0 } else { 1 << 16 };
    task::start(cpu, TASK_RESOURCE, vec![hwnd, msg, wp], 0)
}

/// TranslateAcceleratorA's step: the message, then TRUE.
pub fn step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    match t.step {
        0 => super::window::send(cpu, t.var(0), t.var(1), t.var(2), 0, 1),
        _ => Next::Done(TRUE),
    }
}

/// The process `pid` ended: its icons and cursors go.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    let list: Vec<(u32, Icon)> = user(cpu)
        .icons
        .iter()
        .enumerate()
        .filter_map(|(i, ic)| {
            ic.as_ref()
                .filter(|ic| ic.pid == pid && pid != 0)
                .map(|ic| (ICON_BASE + STEP * i as u32, ic.clone()))
        })
        .collect();
    for (handle, ic) in list {
        let i = ((handle - ICON_BASE) / STEP) as usize;
        if let Some(slot) = user(cpu).icons.get_mut(i) {
            *slot = None;
        }
        crate::win16::shapes::destroyed(cpu, handle);
        let _ = ic;
    }
}

crate::state_fields!(Icon {
    width,
    height,
    cursor,
    hotspot,
    mask,
    color,
    shared,
    module,
    name,
    pid,
    steps
});
crate::state_fields!(AniStep {
    width,
    height,
    hotspot,
    mask,
    color,
    jiffies
});
crate::state_fields!(Accel { virt, key, cmd });

#[cfg(test)]
mod tests {
    use super::*;

    /// LoadBitmap's bitmap has the display's depth though SetDIBits of
    /// RLE codes into a 1-bit section left the screen's DC making 1-bit
    /// bitmaps, and the DC keeps doing so, as on Windows 98 SE
    /// (fixtures/probe-gdi-upload/edge.c).
    #[test]
    fn load_bitmap_keeps_the_displays_depth_on_a_marked_dc() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::TrueColor32;
        super::super::paint::ensure_desktop(&mut cpu);
        let screen = super::super::paint::window_dc(&mut cpu, super::super::DESKTOP, 0, None);
        *gdi32::gdi(&mut cpu).dc_mut(screen).unwrap().one_bit = true;
        super::super::paint::release_dc(&mut cpu, &[0, screen]);
        // A packed 8x8 DIB of 8 bits a pixel, two colors.
        let at = 0x1_0000;
        let header = [40u32, 8, 8, 1 | 8 << 16, 0, 64, 0, 0, 2, 0];
        for (i, &w) in header.iter().enumerate() {
            cpu.bus.guest_write_32(at + 4 * i as u32, w);
        }
        cpu.bus.guest_write_32(at + 40, 0);
        cpu.bus.guest_write_32(at + 44, 0xFF_FFFF);
        cpu.bus.guest_write_bytes(at + 48, &[1; 64]);
        let made = bitmap_from_dib(&mut cpu, at, at + 48 + 64, None, 0, (0, 0)).unwrap();
        assert_eq!(gdi32::gdi(&mut cpu).bitmap(made).unwrap().bpp, 32);
        let again = super::super::paint::window_dc(&mut cpu, super::super::DESKTOP, 0, None);
        assert_eq!(again, screen);
        assert!(
            *gdi32::gdi(&mut cpu).dc(again).unwrap().one_bit,
            "the DC stays marked"
        );
    }

    /// At 16 bits a pixel the pixels of an icon's image go as SetDIBits
    /// takes the same bits: a color table's colors a shade darker, those of
    /// 24 and 32 bits cut off, and 5:5:5 ones as they are
    /// (fixtures/probe-dib-to-16bit). Taken as COLORREFs, the deeper ones
    /// would be a shade darker too.
    #[test]
    fn an_icons_image_takes_its_bits_rule_at_16_bits() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.desktop_depth = crate::config::DesktopDepth::HighColor;
        super::super::paint::ensure_desktop(&mut cpu);
        let at = 0x1_0000;
        // 0x66EA is 5:5:5: red 25, green 23, blue 10.
        for (bpp, want) in [(8u32, 0x2B3C), (16, 0xCDCA), (24, 0x333D), (32, 0x333D)] {
            let entries = u32::from(bpp == 8);
            let header = [40u32, 8, 16, 1 | bpp << 16, 0, 0, 0, 0, entries, 0];
            for (i, &w) in header.iter().enumerate() {
                cpu.bus.guest_write_32(at + 4 * i as u32, w);
            }
            // The image, then the mask, which leaves every pixel opaque.
            let color = 0x30_66EAu32.to_le_bytes();
            let mut bits = Vec::new();
            if bpp == 8 {
                // The table's one entry, which every pixel has.
                bits.extend(color);
                bits.extend([0; 64]);
            } else {
                bits.extend(color[..bpp as usize / 8].repeat(64));
            }
            bits.extend([0; 32]);
            cpu.bus.guest_write_bytes(at + 40, &bits);
            let icon = from_bits(&mut cpu, at, 40 + bits.len() as u32, true).unwrap();
            let image = Surface::load_all(&mut cpu, Target::Bitmap(icon.color)).unwrap();
            assert_eq!(image.bpp, 16);
            assert_eq!(image.get(3, 4), want, "{bpp} bits");
        }
    }

    /// LoadBitmap as a program's first call to USER still has the
    /// screen's DC to make its bitmap on: CreateDIBitmap makes nothing
    /// without a DC.
    #[test]
    fn load_bitmap_before_any_other_user_call() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let at = 0x1_0000;
        let header = [40u32, 8, 8, 1 | 8 << 16, 0, 64, 0, 0, 2, 0];
        for (i, &w) in header.iter().enumerate() {
            cpu.bus.guest_write_32(at + 4 * i as u32, w);
        }
        cpu.bus.guest_write_32(at + 40, 0);
        cpu.bus.guest_write_32(at + 44, 0xFF_FFFF);
        cpu.bus.guest_write_bytes(at + 48, &[1; 64]);
        let made = bitmap_from_dib(&mut cpu, at, at + 48 + 64, None, 0, (0, 0)).unwrap();
        assert_ne!(made, 0);
        let depth = gdi32::dc::device_depth(&cpu);
        assert_eq!(
            u32::from(gdi32::gdi(&mut cpu).bitmap(made).unwrap().bpp),
            depth
        );
    }

    /// The count of a directory's entries is its third word: entries
    /// after it aren't looked at, though they'd fit better.
    #[test]
    fn only_the_directorys_entries_count() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let dir = 0x1_0000;
        let mut bytes = vec![0, 0, 1, 0, 1, 0];
        // 32x32 at 4 bits, id 5, then bytes that read as a 32x32 entry
        // at 32 bits, id 9.
        bytes.extend([32, 32, 16, 0, 1, 0, 4, 0, 0xE8, 2, 0, 0, 5, 0]);
        bytes.extend([32, 32, 0, 0, 1, 0, 32, 0, 0xA8, 0x10, 0, 0, 9, 0]);
        for (i, b) in bytes.iter().enumerate() {
            cpu.bus.write_8(dir as usize + i, *b);
        }
        assert_eq!(best_entry(&mut cpu, dir, true, 32, 32, 0), Some(5));
    }

    /// A shared icon is found by the name the string holds, so a string
    /// rewritten in place names another icon, and "#5" names icon 5.
    #[test]
    fn shared_icons_are_found_by_the_names_text() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let at = 0x1_0000;
        let key = |cpu: &mut Cpu, text: &str| {
            for (i, b) in text.bytes().chain([0]).enumerate() {
                cpu.bus.write_8(at as usize + i, b);
            }
            name_key(cpu, at)
        };
        assert_eq!(key(&mut cpu, "#253"), "#253");
        assert_eq!(key(&mut cpu, "#323"), "#323");
        assert_eq!(key(&mut cpu, "Hero"), key(&mut cpu, "HERO"));
        assert_eq!(name_key(&mut cpu, 5), key(&mut cpu, "#5"));
    }

    /// IDI_QUESTION and IDI_ASTERISK, which MB_ICONQUESTION and
    /// MB_ICONINFORMATION show, are white speech balloons with different
    /// blue marks: the question mark's hook is blue where the "i" has
    /// the balloon's white, and the "i"'s stem is blue where the question
    /// mark has a gap.
    #[test]
    fn the_question_icon_has_a_question_mark() {
        let (white, blue) = (Some(0xFF_FFFF), Some(0xFF_0000));
        // The hook's left end, and the gap between the "?" and its dot.
        assert_eq!(icon_pixel(32514, 11, 6), blue);
        assert_eq!(icon_pixel(32516, 11, 6), white);
        assert_eq!(icon_pixel(32514, 15, 14), white);
        assert_eq!(icon_pixel(32516, 15, 14), blue);
        // Both have a dot at the bottom.
        assert_eq!(icon_pixel(32514, 15, 17), blue);
        assert_eq!(icon_pixel(32516, 15, 17), blue);
    }

    /// The balloon has a black edge, a grey shadow to its lower right,
    /// and nothing outside them.
    #[test]
    fn the_balloon_icons_have_an_edge_and_a_shadow() {
        for id in [32514, 32516] {
            assert_eq!(icon_pixel(id, 1, 11), Some(0));
            assert_eq!(icon_pixel(id, 31, 13), Some(0x80_8080));
            assert_eq!(icon_pixel(id, 0, 0), None);
            assert_eq!(icon_pixel(id, 16, 28), Some(0));
        }
    }
}
