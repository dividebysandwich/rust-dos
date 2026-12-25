//! The memory of icons and cursors. A 16-bit program's icon or cursor
//! handle is a global block's on Windows: a CURSORSHAPE, then the AND mask
//! and the image, which the program may change in place, and what is
//! drawn next has the change (fixtures/probe-win16-cursor-memory). Sierra's
//! SCI games make their pointers so: they load one cursor and write each
//! picture into it (EcoQuest 2). Every global memory call takes the
//! handle, and the ones that lock it give the same pointer (`curcall.c`
//! there).
//!
//! USER32 keeps icons in its own tables here. One gets a block when a
//! program first locks its handle, and what the program wrote there goes
//! to the icon when the block is unlocked or the icon is used. The mouse's
//! pointer shows it once it is set anew or shown again (`cursor_shown`).

use super::{global, handles};
use crate::cpu::Cpu;
use crate::win32::gdi32::surface::{Surface, Target, ddb_stride};
use crate::win32::user32::resource::{self, Icon};

/// The W32 version whose saves have the blocks (`State::shapes`).
pub const SHAPES_SAVED: u16 = 251;

/// A CURSORSHAPE: the hot spot, the size, the bytes a row of the AND mask
/// (words), the planes and the bits a pixel (bytes).
const HEADER: usize = 12;
/// The hot spot's part of it.
const HOTSPOT: usize = 4;

/// The block of an icon or cursor.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    /// The 16-bit handle of the icon, 0 once it is destroyed, and the
    /// block's.
    icon: u16,
    block: u16,
    /// The icon's size and format, as the block was made with them. The
    /// program may write others there, which stay in the block.
    format: Vec<u8>,
    /// What the block held when it and the icon were the same.
    bytes: Vec<u8>,
}

crate::state_fields!(Shape {
    icon,
    block,
    format,
    bytes
});

impl Shape {
    /// Whether the icon, whose block would hold `bytes`, is still the one
    /// this block was made for.
    fn is_of(&self, bytes: &[u8]) -> bool {
        self.format == bytes[HOTSPOT..HEADER]
            && self.bytes[..HOTSPOT] == bytes[..HOTSPOT]
            && self.bytes[HEADER..] == bytes[HEADER..]
    }
}

/// The icon or cursor the handle `h` is, unless it is a global block's.
fn icon(cpu: &mut Cpu, h: u16) -> Option<Icon> {
    let handle = handles::icon32(h);
    if handle == h as u32 || global::get(cpu, h).is_some() {
        return None;
    }
    resource::icon(cpu, handle)
}

/// The bitmaps of `ic` and the rows its block has of each: the AND mask,
/// with the image under it where there is no color bitmap.
fn parts(ic: &Icon) -> Vec<(u32, usize)> {
    let h = ic.height.max(0) as usize;
    match ic.color {
        0 => vec![(ic.mask, 2 * h)],
        color => vec![(ic.mask, h), (color, h)],
    }
}

/// What the block of `ic` holds.
fn contents(cpu: &mut Cpu, ic: &Icon) -> Option<Vec<u8>> {
    let mut bits = Vec::new();
    let mut depth = 1;
    for (bitmap, rows) in parts(ic) {
        let s = Surface::load_all(cpu, Target::Bitmap(bitmap))?;
        depth = s.bpp;
        let row = ddb_stride(ic.width, s.bpp);
        for y in 0..rows {
            bits.extend_from_slice(s.data.get(y * s.stride..)?.get(..row)?);
        }
    }
    let words = [
        ic.hotspot.0,
        ic.hotspot.1,
        ic.width,
        ic.height,
        ddb_stride(ic.width, 1) as i32,
    ];
    let mut bytes = Vec::with_capacity(HEADER + bits.len());
    for w in words {
        bytes.extend_from_slice(&(w as u16).to_le_bytes());
    }
    bytes.extend_from_slice(&[1, depth as u8]);
    bytes.append(&mut bits);
    Some(bytes)
}

/// The global block of the icon or cursor `h`, made if it has none yet;
/// `h` itself if it isn't one.
pub fn block(cpu: &mut Cpu, h: u16) -> u16 {
    let Some(ic) = icon(cpu, h) else {
        return h;
    };
    changed(cpu, h);
    // The icon as `changed` left it.
    let ic = icon(cpu, h).unwrap_or(ic);
    let Some(bytes) = contents(cpu, &ic).filter(|_| !cpu.bus.guest_faulted()) else {
        return h;
    };
    let shapes = &cpu.bus.win32.win16.shapes;
    if let Some(s) = shapes.iter().find(|s| s.icon == h) {
        if s.is_of(&bytes) {
            return s.block;
        }
        // Another icon has the handle now.
        forget(cpu, h);
    }
    // The blocks of the icons that were destroyed go now.
    while cpu.bus.win32.win16.shapes.iter().any(|s| s.icon == 0) {
        forget(cpu, 0);
    }
    let block = global::alloc(cpu, global::GMEM_MOVEABLE, bytes.len() as u32, 0, false);
    let Some(a) = global::get(cpu, block) else {
        return h;
    };
    let base = a.base;
    // Written in the Win16 process, where `changed` reads it.
    if !cpu.bus.guest_probe(base, bytes.len(), true) || !super::poke(cpu, base, &bytes) {
        // The call runs again once the page is there.
        global::free(cpu, block);
        return h;
    }
    let shape = Shape {
        icon: h,
        block,
        format: bytes[HOTSPOT..HEADER].to_vec(),
        bytes,
    };
    cpu.bus.win32.win16.shapes.push(shape);
    block
}

/// The handle of the icon or cursor whose block `block` is, or `block`.
pub fn handle(cpu: &Cpu, block: u16) -> u16 {
    let shapes = &cpu.bus.win32.win16.shapes;
    let shape = shapes.iter().find(|s| s.block == block && s.icon != 0);
    shape.map_or(block, |s| s.icon)
}

/// GlobalReAlloc of the block `old` gave `new`, or 0: the handle that the
/// program gets, the icon's if it was an icon's block, which has its
/// picture in `new`.
pub fn moved(cpu: &mut Cpu, old: u16, new: u16) -> u16 {
    let shapes = &mut cpu.bus.win32.win16.shapes;
    match shapes.iter_mut().find(|s| s.block == old && new != 0) {
        Some(s) => {
            s.block = new;
            s.icon
        }
        None => new,
    }
}

/// The icon or cursor that `h` is the handle, the block or the selector of.
fn owner(cpu: &mut Cpu, h: u16) -> Option<u32> {
    let h = match global::handle_of(cpu, h) {
        0 => h,
        block => handle(cpu, block),
    };
    icon(cpu, h).map(|_| handles::icon32(h))
}

/// GlobalFree destroys the icon or cursor `h`, one that LoadCursor gave
/// and the system's too (`curcall.c`). Whether it is one.
pub fn free(cpu: &mut Cpu, h: u16) -> bool {
    let owner = owner(cpu, h);
    if let Some(handle) = owner {
        resource::free_memory(cpu, handle);
    }
    owner.is_some()
}

/// FreeResource destroys the icon or cursor `h` as DestroyCursor does,
/// which keeps one that LoadCursor gave (`curcall.c`). Whether it is one.
pub fn free_resource(cpu: &mut Cpu, h: u16) -> bool {
    let owner = owner(cpu, h);
    if let Some(handle) = owner {
        resource::destroy_icon(cpu, &[handle]);
    }
    owner.is_some()
}

/// The block of the icon `h` goes.
fn forget(cpu: &mut Cpu, h: u16) {
    let shapes = &mut cpu.bus.win32.win16.shapes;
    if let Some(i) = shapes.iter().position(|s| s.icon == h) {
        let block = shapes.swap_remove(i).block;
        global::free(cpu, block);
    }
}

/// The icon or cursor `handle` is destroyed, maybe by another process than
/// the Win16 one, which frees the block later. A new icon may get the
/// handle.
pub fn destroyed(cpu: &mut Cpu, handle: u32) {
    let h = handles::icon16(handle);
    let shapes = &mut cpu.bus.win32.win16.shapes;
    if let Some(s) = shapes.iter_mut().find(|s| s.icon == h) {
        s.icon = 0;
    }
}

/// The global block with the selector `sel` is freed: it is no icon's now.
pub fn freed(state: &mut super::State, sel: u16) {
    let shapes = &mut state.shapes;
    shapes.retain(|s| global::handle_to_sel(s.block) != sel);
}

/// The 32-bit cursor `handle` is about to show: `changed`. Whether it has
/// a block.
pub fn cursor_shown(cpu: &mut Cpu, handle: u32) -> bool {
    let h = handles::icon16(handle);
    let shapes = &cpu.bus.win32.win16.shapes;
    let has = h != 0 && shapes.iter().any(|s| s.icon == h);
    if has {
        changed(cpu, h);
    }
    has
}

/// Before the icon or cursor `h` is used, and as its block is unlocked:
/// it gets what the program wrote into the block, but for a size and a
/// format, which its picture keeps. The block is read in the Win16
/// process: a cursor that all programs share can be set by another.
pub fn changed(cpu: &mut Cpu, h: u16) {
    if h == 0 {
        return;
    }
    let shapes = &cpu.bus.win32.win16.shapes;
    let Some(shape) = shapes.iter().find(|s| s.icon == h).cloned() else {
        return;
    };
    let (Some(ic), Some(a)) = (icon(cpu, h), global::get(cpu, shape.block)) else {
        return;
    };
    let len = shape.bytes.len();
    // Discarded, or made smaller.
    if a.base == 0 || (a.size as usize) < len {
        return;
    }
    let Some(bytes) = super::peek(cpu, a.base, len) else {
        return;
    };
    if bytes == shape.bytes {
        return;
    }
    let mut at = HEADER;
    for (bitmap, rows) in parts(&ic) {
        let Some(mut s) = Surface::load_all(cpu, Target::Bitmap(bitmap)) else {
            return;
        };
        let row = ddb_stride(ic.width, s.bpp);
        for y in 0..rows {
            let to = s
                .data
                .get_mut(y * s.stride..)
                .and_then(|d| d.get_mut(..row));
            if let (Some(to), Some(from)) = (to, bytes.get(at..at + row)) {
                to.copy_from_slice(from);
            }
            at += row;
        }
        // Through `put`, so the surface knows it changed.
        let v = s.get(0, 0);
        s.put(0, 0, v);
        s.store(cpu);
    }
    let word = |i: usize| i16::from_le_bytes([bytes[i], bytes[i + 1]]) as i32;
    let hotspot = (word(0), word(2));
    resource::set_hotspot(cpu, handles::icon32(h), hotspot);
    let shapes = &mut cpu.bus.win32.win16.shapes;
    if let Some(s) = shapes.iter_mut().find(|s| s.icon == h) {
        s.bytes = bytes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win16::{peek, poke};
    use crate::win32::user32;

    /// The handle of a cursor locks as a CURSORSHAPE, and the cursor has
    /// what the program wrote there. EcoQuest 2 writes its pointer into a
    /// cursor it loaded, and showed the loaded one.
    #[test]
    fn a_cursor_has_the_bits_written_into_its_memory() {
        let mut cpu = crate::win16::flat::tests::alias_machine();
        let cpu = &mut cpu;
        let heap = crate::win16::flat::with_memory(cpu, 1, |m, bus| {
            crate::win32::heap::Heap::create(m, bus, 0, 0x40_0000).unwrap()
        });
        cpu.bus.win32.win16.heap = heap.unwrap();
        let bits = 0x8000;
        cpu.bus.guest_write_bytes(bits, &[0xFF; 256]);
        let args = [0, 3, 7, 32, 32, bits, bits + 128];
        let cursor = resource::create_cursor(cpu, &args).unwrap();
        user32::cursor::set(cpu, cursor);
        let h = handles::icon16(cursor);

        let shape = block(cpu, h);
        assert_ne!(shape, h);
        assert_eq!(block(cpu, h), shape);
        assert_eq!(handle(cpu, shape), h);
        assert_eq!(global::size(cpu, shape), 288);
        let base = global::get(cpu, shape).unwrap().base;
        let header = peek(cpu, base, HEADER).unwrap();
        assert_eq!(header, [3, 0, 7, 0, 32, 0, 32, 0, 4, 0, 1, 1]);

        // Black, white, the screen's own and inverted.
        assert!(poke(cpu, base, &[5, 0]));
        assert!(poke(cpu, base + 12, &[0, 0, 0xFF, 0xFF]));
        assert!(poke(cpu, base + 12 + 128, &[0, 0xFF, 0, 0xFF]));
        // The pointer shows them as ShowCursor shows it again, and not
        // before (`curshow.c`).
        let pixel = |cpu: &Cpu| cpu.bus.win32.user.input.cursor_image.pixel(0, 0);
        let before = pixel(cpu);
        assert_ne!(before, user32::cursor::PIXEL_SET);
        changed(cpu, h);
        user32::cursor::set(cpu, cursor);
        user32::input::show_cursor(cpu, &[0]);
        assert_eq!(pixel(cpu), before);
        user32::input::show_cursor(cpu, &[1]);
        let image = &cpu.bus.win32.user.input.cursor_image;
        assert_eq!(image.hotspot, (5, 7));
        let shown = [0, 8, 16, 24].map(|x| image.pixel(x, 0));
        use user32::cursor::{PIXEL_KEEP, PIXEL_SET, PIXEL_XOR};
        let white = 0xFF_FFFF;
        assert_eq!(
            shown,
            [PIXEL_SET, PIXEL_SET | white, PIXEL_KEEP, PIXEL_XOR | white]
        );

        // A size written there stays, with the same block.
        assert!(poke(cpu, base + 4, &[16, 0]));
        changed(cpu, h);
        assert_eq!(block(cpu, h), shape);
        assert_eq!(peek(cpu, base + 4, 2).unwrap(), [16, 0]);
        // What is written shows as the cursor is set after another too.
        user32::cursor::set(cpu, 0);
        assert!(poke(cpu, base + 12, &[0xFF]));
        user32::cursor::set(cpu, cursor);
        let image = &cpu.bus.win32.user.input.cursor_image;
        assert_eq!(image.pixel(0, 0), PIXEL_KEEP);

        // CopyCursor's instance goes first, which the 32-bit one lacks.
        assert!(poke(cpu, base + 12, &[0xFF; 4]));
        let copy = crate::win16::user::copy_icon(cpu, &[0x1111, h as u32]).unwrap();
        let copy = resource::icon(cpu, handles::icon32(copy as u16)).unwrap();
        assert_eq!(contents(cpu, &copy).unwrap()[12..16], [0xFF; 4]);

        // GlobalReAlloc gives the cursor's handle again, and GlobalFree
        // and FreeResource destroy it.
        let new = global::realloc(cpu, shape, 352, global::GMEM_MOVEABLE);
        assert_eq!(moved(cpu, shape, new), h);
        assert_eq!(block(cpu, h), new);
        let base = global::get(cpu, new).unwrap().base;
        for _ in 0..2 {
            let args = [0, 0, 0, 32, 32, bits, bits + 128];
            let other = resource::create_cursor(cpu, &args).unwrap();
            assert!(free(cpu, handles::icon16(other)));
            assert!(resource::icon(cpu, other).is_none());
        }
        // FreeResource leaves one that LoadCursor gave, GlobalFree doesn't,
        // which takes the selector too.
        let other = resource::create_cursor(cpu, &args).unwrap();
        resource::share(cpu, other);
        let sel = global::handle_to_sel(block(cpu, handles::icon16(other)));
        assert!(free_resource(cpu, handles::icon16(other)));
        assert!(resource::icon(cpu, other).is_some());
        assert!(free(cpu, sel));
        assert!(resource::icon(cpu, other).is_none());
        // Its block, which goes later, is no icon's now.
        let left = global::handle_of(cpu, sel);
        assert_eq!(handle(cpu, left), left);

        // Destroyed: a new cursor that gets the handle has a block of its
        // own, and nothing of the old one's.
        assert!(poke(cpu, base + 12, &[0x5A]));
        user32::cursor::set(cpu, 0);
        resource::destroy_icon(cpu, &[cursor]);
        let again = resource::create_cursor(cpu, &args).unwrap();
        assert_eq!(again, cursor);
        user32::cursor::set(cpu, again);
        let new = block(cpu, h);
        let base = global::get(cpu, new).unwrap().base;
        assert_ne!(peek(cpu, base + 12, 1).unwrap(), [0x5A]);
        assert_eq!(cpu.bus.win32.win16.shapes.len(), 1);

        // A block that the program freed itself isn't read any more.
        let cursor = resource::create_cursor(cpu, &args).unwrap();
        let h = handles::icon16(cursor);
        let shape = block(cpu, h);
        global::free(cpu, shape);
        assert_eq!(handle(cpu, shape), shape);
    }
}
