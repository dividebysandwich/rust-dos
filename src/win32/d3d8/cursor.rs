//! A device's own cursor: SetCursorProperties' image, SetCursorPosition
//! and ShowCursor. In full screen Direct3D itself draws it into the
//! picture on the screen, as neither the Voodoo3 nor the ToadForce has a
//! cursor for it (D3DCAPS8's CursorCaps is 0). Direct3D 9's devices take
//! the same calls and get the same behaviour, which wasn't probed for them
//! (#5638).
//!
//! What Windows 98 SE does in full screen with DirectX 8.0a and 9.0c on a
//! Voodoo3 (fixtures/probe-d3d8-cursor):
//!
//! - The image is on the screen alone. The back buffer never has it, and
//!   GetFrontBuffer's copy does.
//! - ShowCursor shows and hides it at once, and SetCursorProperties
//!   changes it at once. SetCursorPosition moves it at once with
//!   D3DCURSOR_IMMEDIATE_UPDATE, and without at the next Present, or
//!   earlier where one of the other two draws it anew.
//! - It starts in the middle of the mode and follows neither the mouse
//!   nor USER32's SetCursorPos.
//! - Only pixels of alpha 255 show, with nothing mixed.
//! - ShowCursor and SetCursorProperties set Windows' own cursor to none,
//!   ShowCursor only once there is an image. One that the program sets
//!   later is there beside the device's. (This is DirectX 9.0c, which the
//!   built-in Windows 98 has. ShowCursor of 8.0a leaves Windows' cursor.)
//!
//! In a window the cursor is Windows' own: SetCursorProperties makes one
//! of 32x32 of the image, ShowCursor sets it, and none in its place, as
//! SetCursor does, and the cursor counts as shown while it is the one set.
//! SetCursorPosition is SetCursorPos, in the screen's pixels and at once,
//! or nothing before there is an image, and for the last place again while
//! the mouse is there.
//!
//! The front ends draw it over each frame, as they do Windows' cursor
//! (`video::overlay`), so that no picture is read back from a renderer on
//! the GPU for it.

use super::{D3D_OK, D3DERR_INVALIDCALL, copy, device, resource, state};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::screen;
use crate::win32::user32::cursor::{self, CursorImage, PIXEL_KEEP, PIXEL_SET};
use crate::win32::user32::{input, resource as shapes};

/// The W32 version whose states have the devices' cursors.
pub const CURSORS_SAVED: u16 = 258;

/// D3DCURSOR_IMMEDIATE_UPDATE.
const IMMEDIATE_UPDATE: u32 = 1;

/// A device's cursor. Whether a full-screen one is shown is the device's
/// `cursor_shown`.
#[derive(Clone, Debug, Default)]
pub struct DeviceCursor {
    /// The device's id.
    device: u32,
    image: CursorImage,
    /// Where its hot spot is, in the mode's pixels, and where it is the
    /// next time the cursor is drawn (`presented`). In a window `next` is
    /// the last place SetCursorPosition was given, or the middle of the
    /// screen before the first (#5640).
    at: (i32, i32),
    next: (i32, i32),
    /// A windowed device's: Windows' cursor made of the image, or 0.
    handle: u32,
}

crate::state_fields!(DeviceCursor {
    device,
    image,
    at,
    next,
    handle
});

/// The mode of the device `id`: its own in full screen, the desktop's in
/// a window, and whether it is in a window.
fn mode(cpu: &mut Cpu, id: u32) -> ((i32, i32), bool) {
    let p = device::get(cpu, id)
        .map(|d| d.params.clone())
        .unwrap_or_default();
    if p.get(device::PP_WINDOWED) == Some(&0) {
        return (
            (p[device::PP_WIDTH] as i32, p[device::PP_HEIGHT] as i32),
            false,
        );
    }
    let (w, h, ..) = crate::win32::ddraw::display::current(cpu);
    ((w as i32, h as i32), true)
}

/// The cursor of the device `id`, in the middle of the mode `size` if the
/// device had none.
fn of(cpu: &mut Cpu, id: u32, size: (i32, i32)) -> &mut DeviceCursor {
    let cursors = &mut *state(cpu).cursors;
    let i = cursors
        .iter()
        .position(|c| c.device == id)
        .unwrap_or_else(|| {
            let at = (size.0 / 2, size.1 / 2);
            cursors.push(DeviceCursor {
                device: id,
                at,
                next: at,
                ..Default::default()
            });
            cursors.len() - 1
        });
    &mut cursors[i]
}

/// SetCursorProperties(this, x, y, surface): the cursor's image and hot
/// spot. The image is A8R8G8B8, its sides powers of two and no larger
/// than the mode's, with the hot spot in it; another one is refused and
/// the cursor stays as it was. The pixels are copied: what is drawn into
/// the surface later doesn't show.
pub fn set_cursor_properties(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, x, y, surface] = args[..] else {
        return Some(D3DERR_INVALIDCALL);
    };
    let id = hr!(device::this_id(cpu, this));
    let (surface, s) = hr!(resource::surface_of(cpu, surface));
    let (size, windowed) = mode(cpu, id);
    let fits = |side: u32, most: i32| side.is_power_of_two() && side <= most as u32;
    if s.format != resource::FMT_A8R8G8B8
        || !fits(s.width, size.0)
        || !fits(s.height, size.1)
        || x >= s.width
        || y >= s.height
    {
        return Some(D3DERR_INVALIDCALL);
    }
    let Some(argb) = copy::surface_argb(cpu, surface) else {
        return Some(D3DERR_INVALIDCALL);
    };
    // The colors are the mode's.
    let narrow = crate::win32::ddraw::display::current(cpu).2 == 16;
    let pixel = |p: u32| {
        let c = if narrow {
            screen::from_565(screen::to_565(p))
        } else {
            p
        };
        match p >> 24 {
            0xFF => PIXEL_SET | (c & 0xFF) << 16 | c & 0xFF00 | (c >> 16) & 0xFF,
            _ => PIXEL_KEEP,
        }
    };
    let mut image = CursorImage {
        width: s.width as i32,
        height: s.height as i32,
        hotspot: (x as i32, y as i32),
        pixels: argb.into_iter().map(pixel).collect(),
        steps: Since(Vec::new()),
    };
    let mut handle = 0;
    if windowed {
        image = for_windows(&image);
        handle = shapes::cursor_of(cpu, image.hotspot, &|x, y| {
            let p = image.pixel(x, y);
            (p != PIXEL_KEEP).then_some(p & 0xFF_FFFF)
        });
    }
    let c = of(cpu, id, size);
    c.image = image;
    c.at = c.next;
    let old = std::mem::replace(&mut c.handle, handle);
    if let Some(d) = device::get(cpu, id) {
        d.cursor_set = true;
    }
    if !windowed {
        cursor::set(cpu, 0);
    }
    if old != 0 {
        if cpu.bus.win32.user.input.cursor_handle == old {
            cursor::set(cpu, handle);
        }
        shapes::destroy_icon(cpu, &[old]);
    }
    Some(D3D_OK)
}

/// `image` as Windows 98 has it for its own cursor: 32x32.
fn for_windows(image: &CursorImage) -> CursorImage {
    const SIDE: i32 = 32;
    let (w, h) = (image.width, image.height);
    let from = |i: i32| image.pixel(i % SIDE * w / SIDE, i / SIDE * h / SIDE);
    CursorImage {
        width: SIDE,
        height: SIDE,
        hotspot: (image.hotspot.0 * SIDE / w, image.hotspot.1 * SIDE / h),
        pixels: (0..SIDE * SIDE).map(from).collect(),
        steps: Since(Vec::new()),
    }
}

/// SetCursorPosition(this, x, y, flags): the hot spot's place, in the
/// mode's pixels. In full screen Direct3D 8's two are unsigned: one past
/// the mode, as a negative one is, becomes the last column or row.
/// Direct3D 9's are signed (its reference, IDirect3DDevice9::
/// SetCursorPosition). That the image then goes where they say, partly
/// off the picture, is read into the type; no probe shows it (#5638).
pub fn set_cursor_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, x, y, flags] = args[..] else {
        return Some(0);
    };
    if let Ok(id) = device::this_id(cpu, this) {
        let (size, windowed) = mode(cpu, id);
        if windowed {
            if !device::get(cpu, id).is_some_and(|d| d.cursor_set) {
                return Some(0);
            }
            // The last place again while the mouse is there gives no
            // WM_MOUSEMOVE, as SetCursorPos does: a program that answers
            // each of them with the mouse's place would never draw.
            let to = (x as i32, y as i32);
            let there = cpu.bus.win32.user.input.cursor == to;
            let last = std::mem::replace(&mut of(cpu, id, size).next, to);
            if !(there && last == to) {
                input::set_cursor_pos(cpu, &[x, y]);
            }
            return Some(0);
        }
        let nine = device::get(cpu, id).is_some_and(|d| d.nine.is_some());
        let kept = |at: u32, side: i32| at.min(side as u32 - 1) as i32;
        // Farther out, an image smaller than the mode is off it all the same.
        let free = |at: u32, side: i32| (at as i32).clamp(-side, 2 * side);
        let c = of(cpu, id, size);
        c.next = match nine {
            true => (free(x, size.0), free(y, size.1)),
            false => (kept(x, size.0), kept(y, size.1)),
        };
        if flags & IMMEDIATE_UPDATE != 0 {
            c.at = c.next;
        }
    }
    Some(0)
}

/// ShowCursor(this, show): whether it was shown. Without an image it does
/// nothing. Else Windows' cursor is the device's or none, whatever the
/// program had set.
pub fn show_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(id) = device::this_id(cpu, args[0]) else {
        return Some(0);
    };
    let Some(d) = device::get(cpu, id) else {
        return Some(0);
    };
    if !d.cursor_set {
        return Some(0);
    }
    let mut was = d.cursor_shown;
    let show = args[1] != 0;
    d.cursor_shown = show;
    let handle = state(cpu)
        .cursors
        .iter()
        .find(|c| c.device == id)
        .map_or(0, |c| c.handle);
    if handle != 0 {
        was = cpu.bus.win32.user.input.cursor_handle == handle;
    } else if show && !was {
        presented(cpu, id);
    }
    cursor::set(cpu, if show { handle } else { 0 });
    Some(was as u32)
}

/// The device `id` presents, or draws its cursor anew: the cursor goes
/// where SetCursorPosition put it.
pub fn presented(cpu: &mut Cpu, id: u32) {
    for c in state(cpu).cursors.iter_mut().filter(|c| c.device == id) {
        c.at = c.next;
    }
}

/// The device `id` is gone, or Reset, after which it has no cursor until
/// the program sets and shows one again.
pub fn forget(cpu: &mut Cpu, id: u32) {
    let cursors = &mut *state(cpu).cursors;
    if let Some(i) = cursors.iter().position(|c| c.device == id) {
        let handle = cursors.remove(i).handle;
        if handle != 0 {
            if input::get_cursor(cpu, &[]) == Some(handle) {
                cursor::set(cpu, 0);
            }
            shapes::destroy_icon(cpu, &[handle]);
        }
    }
    if let Some(d) = device::get(cpu, id) {
        (d.cursor_set, d.cursor_shown) = (false, false);
    }
}

/// A process ended, and its devices are gone from the table: so are their
/// cursors.
pub fn process_ended(state: &mut super::State) {
    let mut cursors = std::mem::take(&mut *state.cursors);
    cursors.retain(|c| state.object(c.device).is_some());
    *state.cursors = cursors;
}

/// The cursor on the screen, if a device that has the screen shows one:
/// its picture and where its hot spot is, in the mode's pixels. A device
/// of a state saved before `CURSORS_SAVED` can show one whose image isn't
/// known until the program sets the next.
pub fn shown(win32: &crate::win32::Win32) -> Option<(&CursorImage, (i32, i32))> {
    own(win32)
        .find(|(_, d)| d.cursor_shown)
        .map(|(c, _)| (&c.image, c.at))
}

/// Whether a device that has the screen was given a cursor, shown or not.
pub fn has_own(win32: &crate::win32::Win32) -> bool {
    own(win32).next().is_some()
}

/// The cursors with an image of the devices that have the screen, with
/// their devices.
fn own(win32: &crate::win32::Win32) -> impl Iterator<Item = (&DeviceCursor, &device::Device)> {
    win32.d3d8.cursors.iter().filter_map(|c| {
        let d = win32.d3d8.object(c.device)?.dev.as_ref()?;
        let front = win32.ddraw.surface(d.front)?;
        let drawn = c.handle == 0 && !c.image.pixels.is_empty();
        (drawn && !front.lost.get()).then_some((c, d))
    })
}

/// Put the cursor the device `id` shows on `pixels`, a copy of the screen
/// in A8R8G8B8, `width` to a row.
pub fn draw(cpu: &mut Cpu, id: u32, pixels: &mut [u32], width: i32) {
    if !device::get(cpu, id).is_some_and(|d| d.cursor_shown) {
        return;
    }
    let now = cpu.bus.clock.now_micros();
    let win32 = &cpu.bus.win32;
    let Some(c) = win32.d3d8.cursors.iter().find(|c| c.device == id) else {
        return;
    };
    // In a window, while Windows' cursor is the device's and shows, which
    // it doesn't over the desktop beside the window.
    let at = match c.handle {
        0 => Some(c.at),
        handle if handle == win32.user.input.cursor_handle && !cursor::over_desktop(win32) => {
            cursor::shown(win32, now).map(|(_, at)| at)
        }
        _ => None,
    };
    let Some(at) = at else {
        return;
    };
    let (left, top) = (at.0 - c.image.hotspot.0, at.1 - c.image.hotspot.1);
    for y in 0..c.image.height {
        for x in 0..c.image.width {
            let p = c.image.pixel(x, y);
            let (x, y) = (left + x, top + y);
            if p == PIXEL_KEEP || !(0..width).contains(&x) || y < 0 {
                continue;
            }
            if let Some(to) = pixels.get_mut((y * width + x) as usize) {
                *to = 0xFF00_0000 | (p & 0xFF) << 16 | p & 0xFF00 | (p >> 16) & 0xFF;
            }
        }
    }
}
