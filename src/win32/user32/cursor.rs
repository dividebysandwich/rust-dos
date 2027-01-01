//! The cursor's picture on the screen. Windows draws the cursor that
//! SetCursor last set over everything at the mouse's place while
//! ShowCursor's count is 0 or more. USER keeps the cursor's pixels here
//! as it is set, so that the front ends can draw it over each frame
//! (`video::overlay`) from the machine's state alone. An animated
//! cursor keeps the pixels of each of its steps, and the step shown is
//! the one the emulated time is at.

use super::resource::{ANI_CURSORS, Icon};
use super::user;
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::gdi32::surface::{Surface, Target};

/// What a pixel of the cursor does to the screen under it: its top byte
/// says how, the rest is the color as a COLORREF (0x00BBGGRR).
pub const PIXEL_KEEP: u32 = 0;
/// The screen's pixel becomes the color (the AND mask's bit is 0).
pub const PIXEL_SET: u32 = 1 << 24;
/// The screen's pixel is XORed with the color (the AND mask's bit is 1
/// and the image's isn't black): white inverts it.
pub const PIXEL_XOR: u32 = 2 << 24;

/// The picture of the cursor that is set, as the screen shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CursorImage {
    pub width: i32,
    pub height: i32,
    /// The pixel that is at the mouse's place.
    pub hotspot: (i32, i32),
    /// The rows, the top first: PIXEL_KEEP, or PIXEL_SET or PIXEL_XOR
    /// with a color.
    pub pixels: Vec<u32>,
    /// An animated cursor's steps, each with its own picture: empty for
    /// one that isn't animated. The picture above is the first step's.
    pub steps: Since<ANI_CURSORS, Vec<CursorStep>>,
}

/// A step of an animated cursor: its picture, which has no steps, and
/// how long it shows, in emulated microseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CursorStep {
    pub micros: u64,
    pub image: CursorImage,
}

crate::state_fields!(CursorImage {
    width,
    height,
    hotspot,
    pixels,
    steps
});
crate::state_fields!(CursorStep { micros, image });

/// `jiffies`, the unit an .ANI file gives its rates in (sixtieths of a
/// second), in microseconds.
fn jiffies_micros(jiffies: u32) -> u64 {
    jiffies as u64 * 1_000_000 / 60
}

impl CursorImage {
    /// What the pixel (`x`, `y`) of the cursor does.
    pub fn pixel(&self, x: i32, y: i32) -> u32 {
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return PIXEL_KEEP;
        }
        self.pixels[(y * self.width + x) as usize]
    }

    /// The picture the cursor shows `micros` of emulated time after it
    /// was set: itself, or the step of an animated cursor that time is
    /// at. The steps follow each other from the first, each for its own
    /// time, and start again after the last. The time being the
    /// machine's, a screenshot at an emulated moment shows the same step
    /// in every run.
    pub fn at(&self, micros: u64) -> &CursorImage {
        let total: u64 = self.steps.iter().map(|s| s.micros).sum();
        if total == 0 {
            return self;
        }
        let mut t = micros % total;
        for s in self.steps.iter() {
            if t < s.micros {
                return &s.image;
            }
            t -= s.micros;
        }
        self
    }
}

/// SetCursor's work: `handle` becomes the cursor (0 for none), and its
/// picture the one the screen shows. The cursor it replaced.
///
/// A cursor other than the current one starts its animation at its
/// first step. Setting the current one again, as programs do on each
/// WM_SETCURSOR, changes nothing and returns at once, as SetCursor's
/// documentation says Windows does: an animation goes on running, as
/// the X server runs Wine's .ANI cursors (render/animcur.c,
/// AnimCurDisplayCursor), and the picture isn't built again.
pub fn set(cpu: &mut Cpu, handle: u32) -> u32 {
    if user(cpu).input.cursor_handle == handle {
        return handle;
    }
    crate::win16::shapes::cursor_shown(cpu, handle);
    let image = image_of(cpu, handle).unwrap_or_default();
    let now = cpu.bus.clock.now_micros();
    let input = &mut user(cpu).input;
    input.cursor_since = Since(now);
    input.cursor_image = image;
    std::mem::replace(&mut input.cursor_handle, handle)
}

/// ShowCursor shows the cursor again. Windows 98 SE then draws what a
/// 16-bit program wrote into its memory, which it does neither at the
/// unlock nor as the cursor is set again or moves
/// (fixtures/probe-win16-cursor-memory, `curshow.c`).
pub fn shown_again(cpu: &mut Cpu) {
    let handle = user(cpu).input.cursor_handle;
    if crate::win16::shapes::cursor_shown(cpu, handle) {
        refresh(cpu);
    }
}

/// The current cursor's picture is built again from its bitmaps, which
/// SetSystemCursor replaced or `shown_again` found changed, and its
/// animation goes on running.
pub fn refresh(cpu: &mut Cpu) {
    let handle = user(cpu).input.cursor_handle;
    let image = image_of(cpu, handle).unwrap_or_default();
    user(cpu).input.cursor_image = image;
}

/// The picture of the icon or cursor `handle`, with an animated one's
/// steps: None for none, or when one of its bitmaps can't be read.
fn image_of(cpu: &mut Cpu, handle: u32) -> Option<CursorImage> {
    let ic = super::resource::icon(cpu, handle)?;
    let mut image = picture(cpu, &ic)?;
    let mut steps = Vec::with_capacity(ic.steps.len());
    for (n, s) in ic.steps.iter().enumerate() {
        let step = ic.step(n as u32)?;
        steps.push(CursorStep {
            micros: jiffies_micros(s.jiffies),
            image: picture(cpu, &step)?,
        });
    }
    image.steps = Since(steps);
    Some(image)
}

/// The picture of the icon or cursor `ic`, without steps: None when one
/// of its bitmaps can't be read. The screen's pixel is ANDed with the
/// mask and XORed with the image, as DrawIcon does, so the picture keeps
/// which of the two each pixel needs.
fn picture(cpu: &mut Cpu, ic: &Icon) -> Option<CursorImage> {
    let mask = Surface::load_all(cpu, Target::Bitmap(ic.mask))?;
    // Without a color bitmap, the image is the mask's lower half.
    let (color, image_top) = match ic.color {
        0 => (None, ic.height),
        c => (Some(Surface::load_all(cpu, Target::Bitmap(c))?), 0),
    };
    let image = color.as_ref().unwrap_or(&mask);
    let (w, h) = (ic.width.max(0), ic.height.max(0));
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let and = mask.has(x, y) && mask.color_of(mask.get(x, y)) & 0xFF_FFFF != 0;
            let (ix, iy) = (x, y + image_top);
            let xor = if image.has(ix, iy) {
                image.color_of(image.get(ix, iy)) & 0xFF_FFFF
            } else {
                0
            };
            pixels.push(match (and, xor) {
                (false, c) => PIXEL_SET | c,
                (true, 0) => PIXEL_KEEP,
                (true, c) => PIXEL_XOR | c,
            });
        }
    }
    Some(CursorImage {
        width: w,
        height: h,
        hotspot: ic.hotspot,
        pixels,
        steps: Since(Vec::new()),
    })
}

/// The cursor the screen shows at `now` (`Clock::now_micros`), if it
/// shows one: its picture, an animated cursor's step at that time, and
/// where its hot spot is, in the screen's pixels (`screen_size`). It
/// shows while a Win32 program runs with the desktop on the screen, a
/// cursor is set, ShowCursor's count is 0 or more and DirectInput
/// doesn't have the mouse exclusively, which hides it on Windows.
pub fn shown(win32: &crate::win32::Win32, now: u64) -> Option<(&CursorImage, (i32, i32))> {
    let user = &win32.user;
    let input = &user.input;
    let count = super::input::display_cursor_count(win32);
    let shows = has_screen(win32) && user.desktop && count >= 0;
    let since = now.saturating_sub(*input.cursor_since);
    (shows
        && input.cursor_handle != 0
        && !input.cursor_image.pixels.is_empty()
        && !win32.dinput.mouse_taken())
    .then(|| (input.cursor_image.at(since), input.cursor))
}

/// The cursor of a full-screen Direct3D 8 or 9 device, if one shows
/// (`d3d8::cursor`): its picture and where its hot spot is, in the
/// screen's pixels. It shows beside Windows' own.
pub fn device_shown(win32: &crate::win32::Win32) -> Option<(&CursorImage, (i32, i32))> {
    crate::win32::d3d8::cursor::shown(win32).filter(|_| has_screen(win32))
}

/// Whether the pointer is over the bare desktop, which has the arrow on
/// Windows, as its icons' window has it, and not the cursor that a program
/// set for its own windows (fixtures/probe-d3d8-cursor). For a program that
/// took the screen this says no, which no probe asked.
pub fn over_desktop(win32: &crate::win32::Win32) -> bool {
    let state = &win32.user;
    state.desktop
        && win32.ddraw.display.mode.0 == 0
        && !win32.glide_open()
        && super::input::under_cursor(state) == super::DESKTOP
}

/// Whether Windows hides the cursor for a Win32 program while the
/// desktop, a DirectDraw mode or Glide is on the screen: the program
/// brought ShowCursor's count below 0, DirectInput has the mouse
/// exclusively, which hides it too (`shown`), or a full-screen Direct3D
/// 8 or 9 device has a cursor of its own and Windows' is set to none
/// (`d3d8::cursor`). Windows then shows no
/// pointer at all: a program that draws its own cursor shows the only
/// one, where it puts it, which need not be where Windows has the mouse
/// (Test Drive: Off-Road 3's menus draw it lower, #3557).
pub fn hidden(win32: &crate::win32::Win32) -> bool {
    let on_screen = pointer_screen(win32).is_some() || win32.glide_open();
    let replaced =
        win32.user.input.cursor_handle == 0 && crate::win32::d3d8::cursor::has_own(win32);
    let hides = super::input::display_cursor_count(win32) < 0
        || win32.dinput.mouse_taken()
        || replaced;
    has_screen(win32) && on_screen && hides
}

/// The screen the host's pointer spans while the built-in Windows has
/// the mouse, a Win32 program running with the desktop or a DirectDraw
/// mode on the screen: Windows' screen (`screen_size`), which the
/// mouse's range covers and in whose pixels programs get the cursor.
/// None otherwise, for the DOS driver's virtual screen, also while a DOS
/// program they started has the screen.
pub fn pointer_screen(win32: &crate::win32::Win32) -> Option<(i32, i32)> {
    let shows = win32.user.desktop || win32.ddraw.display.mode.0 != 0;
    (has_screen(win32) && shows).then(|| screen_size(win32))
}

/// Whether the Windows programs have the screen: one runs, and no DOS
/// program they started does, which has the screen to itself.
fn has_screen(win32: &crate::win32::Win32) -> bool {
    win32.active() && !crate::win32::dosvm::children::has_screen(win32)
}

/// The size of the screen the cursor moves over, in its pixels:
/// DirectDraw's mode while it has the display, else the desktop's, as
/// ChangeDisplaySettings may have set it (`screen::desktop`).
pub fn screen_size(win32: &crate::win32::Win32) -> (i32, i32) {
    let (w, h) = match win32.ddraw.display.mode {
        (0, ..) => crate::win32::screen::desktop_size(win32),
        (w, h, _) => (w, h),
    };
    (w as i32, h as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-pixel picture that sets the screen's pixel to `color`.
    fn dot(color: u32) -> CursorImage {
        CursorImage {
            width: 1,
            height: 1,
            pixels: vec![PIXEL_SET | color],
            ..CursorImage::default()
        }
    }

    /// An animated cursor's steps follow each other in emulated time,
    /// each for its rate in jiffies, and start again after the last.
    /// One that isn't animated shows itself at every time.
    #[test]
    fn the_step_shown_follows_the_emulated_time() {
        let mut ani = dot(1);
        let step = |jiffies, color| CursorStep {
            micros: jiffies_micros(jiffies),
            image: dot(color),
        };
        ani.steps = Since(vec![step(6, 1), step(12, 2), step(3, 3)]);
        let times = [0, 99_999, 100_000, 299_999, 300_000, 349_999, 350_000];
        let shown: Vec<u32> = times
            .iter()
            .map(|&t| ani.at(t).pixel(0, 0) & 0xFF)
            .collect();
        assert_eq!(shown, [1, 1, 2, 2, 3, 3, 1]);
        let still = dot(7);
        assert_eq!(still.at(123_456), &still);
    }

    /// The cursor counts as hidden only while a program runs with the
    /// desktop, a DirectDraw mode or Glide on the screen and
    /// ShowCursor's count is below 0.
    #[test]
    fn a_program_hides_the_cursor_with_a_count_below_zero() {
        let mut win32 = crate::win32::Win32::default();
        win32.user.desktop = true;
        win32.user.input.set_cursor_count(0, -1);
        assert!(!hidden(&win32), "no program runs");
        win32.processes.push(Default::default());
        assert!(hidden(&win32));
        win32.user.input.set_cursor_count(0, 0);
        assert!(!hidden(&win32), "the count is 0");
        win32.user.input.set_cursor_count(0, -1);
        win32.user.desktop = false;
        assert!(!hidden(&win32), "nothing of Windows is on the screen");
        win32.ddraw.display.mode = (640, 480, 16);
        assert!(hidden(&win32), "a DirectDraw mode is on the screen");
        win32.ddraw.display.mode = (0, 0, 0);
        win32.glide.owner = 1;
        assert!(hidden(&win32), "Glide is on the screen");
    }

    /// A DOS program that a Windows program started has the screen and
    /// the mouse: the DirectDraw or Glide mode that comes back after it
    /// neither gives the pointer its size nor hides it.
    #[test]
    fn a_dos_program_has_the_pointer_to_itself() {
        let mut win32 = crate::win32::Win32::default();
        win32.processes.push(Default::default());
        win32.user.input.set_cursor_count(0, -1);
        win32.ddraw.display.mode = (800, 600, 16);
        win32.glide.owner = 1;
        assert_eq!(pointer_screen(&win32), Some((800, 600)));
        assert!(hidden(&win32));
        *win32.dosvm = crate::win32::dosvm::State::test_running();
        assert_eq!(pointer_screen(&win32), None);
        assert!(!hidden(&win32));
    }
}
