//! Microsoft-compatible DOS mouse driver state.
//!
//! The driver is exposed to DOS code via INT 33h. Coordinates are always
//! expressed in "virtual" units (the driver's coordinate system), which by
//! convention is the pixel grid of the current video mode for graphics modes
//! and 8x the character grid for text modes. The SDL event loop converts host
//! mouse positions into these units before storing them in MouseState.

/// The PS/2 pointing device the BIOS offers through INT 15h AH=C2h, which
/// the same motion and buttons move: packets of the motion since the last
/// one and the buttons, which the BIOS's IRQ 12 handler (INT 74h) hands to
/// the handler a program installed (AX=C207h), as Windows' mouse driver
/// has it do.
pub struct Ps2Mouse {
    /// Reporting (AX=C200h BH=1).
    pub enabled: bool,
    /// The handler's far address (AX=C207h), segment and offset; 0:0 is
    /// none.
    pub handler: (u16, u16),
    /// Reports per second (AX=C202h), the resolution (AX=C203h, 0-3) and
    /// 2:1 scaling (AX=C206h).
    pub rate: u16,
    pub resolution: u8,
    pub scaling: bool,
    /// The motion not reported yet, in counts (pixels, down positive), and
    /// the buttons last reported.
    pub dx: i32,
    pub dy: i32,
    pub reported_buttons: u8,
    /// Where the pointer was put last (`MouseState::set_position`), whose
    /// moves count whole, where the INT 33h cursor stops at its window.
    last_position: Option<(i32, i32)>,
    /// When the next report may go, in emulated microseconds.
    pub next_report: u64,
    /// A command to the mouse (through the controller's D4h) waiting for
    /// its parameter: F3h (rate) or E8h (resolution).
    pending_command: Option<u8>,
    /// The bytes of the report the BIOS's IRQ 12 handler has read so far.
    packet: Vec<u8>,
}

impl Ps2Mouse {
    /// The state after a reset (AX=C201h): off, 100 reports a second, 4
    /// counts per millimetre, 1:1, with its handler kept.
    fn reset(&mut self) {
        self.enabled = false;
        self.rate = 100;
        self.resolution = 2;
        self.scaling = false;
    }
}

impl Default for Ps2Mouse {
    fn default() -> Self {
        let mut ps2 = Self {
            enabled: false,
            handler: (0, 0),
            rate: 0,
            resolution: 0,
            scaling: false,
            dx: 0,
            dy: 0,
            reported_buttons: 0,
            last_position: None,
            next_report: 0,
            pending_command: None,
            packet: Vec::new(),
        };
        ps2.reset();
        ps2
    }
}

crate::state_fields!(Ps2Mouse {
    enabled, handler, rate, resolution, scaling, dx, dy, reported_buttons, last_position, next_report,
    pending_command, packet,
});

/// Mouse button bits used by INT 33h.
pub const BUTTON_LEFT: u8 = 0x01;
pub const BUTTON_RIGHT: u8 = 0x02;
pub const BUTTON_MIDDLE: u8 = 0x04;

pub struct MouseState {
    /// True once software resets or enables the driver (INT 33h AX=0000h/0020h/0021h).
    pub installed: bool,
    /// Balanced show/hide counter. Cursor is drawn when this is 0.
    pub hide_counter: i32,
    /// Current cursor position in virtual units.
    pub x: i32,
    pub y: i32,
    /// Bit mask of currently pressed buttons (see BUTTON_* constants).
    pub buttons: u8,

    /// Clipping window the driver keeps the cursor inside.
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    /// Which ranges the program set (AX=0007h, AX=0008h) since the last
    /// reset or mode change (see `video_mode_set`).
    pub range_set: RangeSet,

    /// Press / release counters read by AH=05/06. Indexed by button number.
    pub press_count: [u16; 3],
    pub press_x: [i32; 3],
    pub press_y: [i32; 3],
    pub release_count: [u16; 3],
    pub release_x: [i32; 3],
    pub release_y: [i32; 3],

    /// Accumulated deltas in mickeys, read-and-clear via AH=0Bh.
    pub mickey_x: i16,
    pub mickey_y: i16,
    /// The parts of a mickey counted but not reported yet, in
    /// `MICKEY_FRACTION`ths, so slow motions add up instead of being lost.
    pub mickey_accum_x: i32,
    pub mickey_accum_y: i32,
    /// Mickeys for a virtual pixel of motion, across and down (see
    /// `mickeys_per_unit`).
    pub mickey_scale: (f64, f64),

    /// User-installed event callback (AH=0Ch). Invoked by the main loop
    /// when any event bit in `pending_callback_events` also appears in
    /// `callback_mask` and the callback vector is non-null.
    pub callback_mask: u16,
    pub callback_cs: u16,
    pub callback_ip: u16,
    /// Event bits that have fired since we last dispatched to the user
    /// callback. Bit layout matches the AX=000C mask convention:
    ///   bit 0 = motion, bit 1 = L-press, bit 2 = L-release,
    ///   bit 3 = R-press, bit 4 = R-release,
    ///   bit 5 = M-press, bit 6 = M-release.
    pub pending_callback_events: u16,
    /// Where two fields used to be saved; kept so older states load.
    unused: UnusedMickeys,
    /// The parts of a pixel a captured mouse moved that the cursor hasn't
    /// yet (see `move_by`).
    rest_x: f64,
    rest_y: f64,
    /// The PS/2 pointing device of the BIOS.
    pub ps2: Ps2Mouse,
    /// The motion a serial mouse hasn't reported yet, in pixels (down
    /// positive).
    pub serial_dx: i32,
    pub serial_dy: i32,
    /// All the motion so far, in pixels (down positive), wrapping: the
    /// mouse's counts, which nothing takes away, for DirectInput's
    /// relative axes.
    pub motion: (i32, i32),
    /// When, in emulated nanoseconds, a program last called the driver
    /// (INT 33h), and last asked it for motion rather than where the
    /// cursor is (AX=000Bh): whether a program follows the cursor, for
    /// capturing the host's mouse by itself (`mouse_capture`).
    pub last_call_ns: Option<u64>,
    pub last_relative_ns: Option<u64>,
    /// Where the mouse is as a joystick while a program steers with its
    /// motion, and when that was last noted (`note_steering`,
    /// `stick_position`). The place is how far along the range it is,
    /// from 0 to 1 across and down, so a new screen mode, which gives the
    /// range another size, leaves the stick pushed as far as it was.
    /// Saved in a section of its own (bus/state.rs).
    pub steered: Option<((f64, f64), u64)>,
    /// The graphics cursor the program defined (INT 33h AX=0009h) since
    /// the last reset, or `None` for the driver's arrow. Saved in a
    /// section of its own (bus/state.rs).
    pub graphics_cursor: Option<GraphicsCursor>,
    /// The cursor in text modes (INT 33h AX=000Ah). Saved in a section of
    /// its own (bus/state.rs).
    pub text_cursor: TextCursor,
}

/// The mouse driver's cursor in text modes (INT 33h AX=000Ah).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextCursor {
    /// The cell under the cursor shows its character and attribute (the
    /// attribute in the high byte) ANDed with `screen` and XORed with
    /// `cursor`.
    Software { screen: u16, cursor: u16 },
    /// The CRTC's cursor, on scan lines `first` to `last` of the cell.
    Hardware { first: u8, last: u8 },
}

impl Default for TextCursor {
    /// The driver's after a reset: the cell's character as it is, its
    /// attribute's colour bits inverted, and its intensity and blink bits
    /// cleared.
    fn default() -> Self {
        TextCursor::Software { screen: 0x77FF, cursor: 0x7700 }
    }
}

impl crate::savestate::State for TextCursor {
    fn save(&self, w: &mut crate::savestate::Writer) {
        let (kind, a, b) = match *self {
            TextCursor::Software { screen, cursor } => (0u8, screen, cursor),
            TextCursor::Hardware { first, last } => (1, first as u16, last as u16),
        };
        crate::savestate::State::save(&(kind, a, b), w);
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        let mut v = (0u8, 0u16, 0u16);
        crate::savestate::State::load(&mut v, r)?;
        *self = match v {
            (0, screen, cursor) => TextCursor::Software { screen, cursor },
            (1, first, last) => TextCursor::Hardware { first: first as u8, last: last as u8 },
            _ => {
                return Err(crate::savestate::StateError::Invalid(
                    "a text cursor it doesn't know".into(),
                ));
            }
        };
        Ok(())
    }
}

/// A graphics cursor a program defined (INT 33h AX=0009h). The driver
/// ANDs the screen with `screen` and XORs `cursor` in: a 16-bit word a
/// row, its leftmost pixel in bit 15. The hot spot is the pixel at the
/// cursor's position, from the bitmap's top-left corner (-16 to 16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GraphicsCursor {
    pub screen: [u16; 16],
    pub cursor: [u16; 16],
    pub hot_x: i16,
    pub hot_y: i16,
}

crate::state_fields!(GraphicsCursor { screen, cursor, hot_x, hot_y });

impl Default for MouseState {
    fn default() -> Self {
        Self::new()
    }
}

impl MouseState {
    pub fn new() -> Self {
        MouseState {
            installed: false,
            hide_counter: 1, // hidden until software asks to show
            x: 0,
            y: 0,
            buttons: 0,
            min_x: 0,
            max_x: 639,
            min_y: 0,
            max_y: 199,
            range_set: RangeSet::default(),
            press_count: [0; 3],
            press_x: [0; 3],
            press_y: [0; 3],
            release_count: [0; 3],
            release_x: [0; 3],
            release_y: [0; 3],
            mickey_x: 0,
            mickey_y: 0,
            mickey_accum_x: 0,
            mickey_accum_y: 0,
            mickey_scale: TEXT_MICKEY_SCALE,
            callback_mask: 0,
            callback_cs: 0,
            callback_ip: 0,
            pending_callback_events: 0,
            unused: UnusedMickeys,
            rest_x: 0.0,
            rest_y: 0.0,
            ps2: Ps2Mouse::default(),
            serial_dx: 0,
            serial_dy: 0,
            motion: (0, 0),
            last_call_ns: None,
            last_relative_ns: None,
            steered: None,
            graphics_cursor: None,
            text_cursor: TextCursor::default(),
        }
    }

    /// Whether a program uses the driver at `now_ns`: it has an event
    /// handler, or called the driver in the last two seconds, or steers
    /// with the mouse's motion.
    pub fn in_use(&self, now_ns: u64) -> bool {
        self.installed && (self.callback_mask != 0 || recent(self.last_call_ns, now_ns, 2_000_000_000))
            || self.moves_by_motion(now_ns)
    }

    /// A program steers with the mouse's motion at `now_ns` without
    /// asking the driver for it: the built-in Windows says so for a
    /// program that takes the mouse through DirectInput, or hides the
    /// cursor and takes the capture, reads DirectInput's mouse or keeps
    /// putting the cursor back with SetCursorPos
    /// (`user32::input::steers_with_mouse`). `in_use` and
    /// `moves_by_motion` hold for a second after.
    pub fn note_steering(&mut self, now_ns: u64) {
        self.last_relative_ns = Some(now_ns);
        let at = self
            .steered_at(now_ns)
            .unwrap_or_else(|| self.along_range(self.x, self.y));
        self.steered = Some((at, now_ns));
    }

    /// `steered`'s place while the program steers: until a second after
    /// the last note, or until the built-in Windows shows the cursor again
    /// (`user32::input::poll`). The second covers the calls that a program
    /// makes after a state was loaded, until it is known to steer again.
    pub fn steered_at(&self, now_ns: u64) -> Option<(f64, f64)> {
        let (at, since) = self.steered?;
        recent(Some(since), now_ns, 1_000_000_000).then_some(at)
    }

    /// Where the mouse is as a joystick (`joysticktype=mouse`): the
    /// cursor's place. While a program steers with the motion
    /// (`note_steering`), it is where the mouse itself has gone since
    /// that began: Jane's F-15 puts the cursor back in the middle for
    /// every picture, which would centre the stick.
    pub fn stick_position(&self, now_ns: u64) -> (i32, i32) {
        self.steered_at(now_ns)
            .map_or((self.x, self.y), |at| self.in_range(at))
    }

    /// The first and the last place the mouse can be at on a screen of
    /// `w` x `h`, across and down, which are the ends of its travel as a
    /// joystick: the screen's edges, or the range's where it ends before
    /// them. The range is smaller than the screen where a program sets it
    /// so (AX=0007h, AX=0008h), and where a mode is set without the BIOS,
    /// which the driver doesn't see: a Hercules card's 720x348 graphics
    /// come with the text mode's 640x200, and measured by the picture the
    /// stick would stop at 57% of its way down. A range that holds the
    /// cursor at one place leaves the whole screen as the travel, on
    /// which that place is where it is on the picture.
    pub fn stick_travel(&self, (w, h): (i32, i32)) -> [(i32, i32); 2] {
        let axis = |min: i32, max: i32, size: i32| {
            let (first, last) = (min.max(0), max.min(size - 1));
            if first < last {
                (first, last)
            } else {
                (0, size - 1)
            }
        };
        [
            axis(self.min_x, self.max_x, w),
            axis(self.min_y, self.max_y, h),
        ]
    }

    /// The mouse itself went to (`x`, `y`): the joystick of
    /// `stick_position` goes along.
    fn steer_to(&mut self, x: i32, y: i32) {
        let to = self.along_range(x, y);
        if let Some((at, _)) = &mut self.steered {
            *at = to;
        }
    }

    /// How far along the range (`x`, `y`) is, from 0 to 1 on each axis.
    fn along_range(&self, x: i32, y: i32) -> (f64, f64) {
        let axis = |at: i32, min: i32, max: i32| {
            f64::from(at.clamp(min, max) - min) / f64::from((max - min).max(1))
        };
        (
            axis(x, self.min_x, self.max_x),
            axis(y, self.min_y, self.max_y),
        )
    }

    /// The place in the range that is `along_range` of it.
    fn in_range(&self, (x, y): (f64, f64)) -> (i32, i32) {
        let axis =
            |along: f64, min: i32, max: i32| min + (along * f64::from(max - min)).round() as i32;
        (
            axis(x, self.min_x, self.max_x),
            axis(y, self.min_y, self.max_y),
        )
    }

    /// Whether the program reads the mouse's motion (AX=000Bh), as games
    /// steering with the mouse do: the cursor at the edge of the screen
    /// then doesn't mean it left.
    pub fn moves_by_motion(&self, now_ns: u64) -> bool {
        recent(self.last_relative_ns, now_ns, 1_000_000_000)
    }

    /// Size of the virtual screen the host pointer spans: 640 wide in the
    /// 320-pixel modes like the Microsoft driver, the mode's height, or the
    /// cursor range when the program set a larger one (AX=0007h/0008h), as
    /// games that halve the coordinates do. Ranges of 2048 and up are left
    /// alone; they stand for relative movement rather than a screen.
    ///
    /// In a mode narrower than the driver's 640, an x range from 0 that
    /// ends within 32 pixels of the mode's width counts the mode's pixels
    /// instead (see `counts_pixels`).
    ///
    /// `shown_rows` is how many of the mode's rows the picture shows, which
    /// a program can change from the mode's height through the CRTC: the
    /// height is then those rows, since the driver's y counts the mode's
    /// rows whatever the CRTC shows. Knights of Xentar sets mode 12h and
    /// shows 400 of its 480 rows; with the mode's 480 over the picture's
    /// 400, a pointer on "Start a new game" reached the game 20% lower, on
    /// "Exit to MSDOS". A y range of the whole mode (0 to its height - 1),
    /// which the driver's reset and a mode set give, doesn't widen it.
    pub fn virtual_extent(&self, (w, h): (usize, usize), shown_rows: usize) -> (i32, i32) {
        let (driver_w, driver_h) = driver_extent((w, h));
        let range = |max: i32, size: i32| if max < 2048 { size.max(max + 1) } else { size };
        let x = if self.counts_pixels(w as i32, driver_w) {
            w as i32
        } else {
            range(self.max_x, driver_w)
        };
        let shown_h = shown_rows as i32;
        let y = if self.spans_mode_rows(driver_h) {
            shown_h
        } else {
            range(self.max_y, shown_h)
        };
        (x, y)
    }

    /// Whether the y range is a mode's whole height, `driver_h` rows (0
    /// to `driver_h` - 1), as the driver's reset and a mode set give it.
    fn spans_mode_rows(&self, driver_h: i32) -> bool {
        (self.min_y, self.max_y) == (0, driver_h - 1)
    }

    /// Whether `virtual_screen` leaves out rows of the y range on `bus`:
    /// the range is the mode's whole height and the CRTC shows fewer
    /// rows (see `virtual_extent`). The host's pointer then reaches the
    /// rows shown, and the range's rows past them are out of its reach.
    pub fn leaves_out_rows(&self, bus: &crate::bus::Bus) -> bool {
        let mode_rows = screen_size(bus).1;
        crate::win32::user32::cursor::pointer_screen(&bus.win32).is_none()
            && self.spans_mode_rows(mode_rows as i32)
            && shown_rows(bus) < mode_rows
    }

    /// Whether the x range says the program counts the pixels of a mode
    /// `w` wide, which the driver counts as `driver_w` (640 for 320): it
    /// starts at 0 and ends within 32 pixels of `w`. Dark Sun 2 sets x
    /// 0-319 in mode 13h and draws its cursor at the driver's x. The host
    /// pointer then spans the mode's width, so the right half of the
    /// picture doesn't pin the cursor at the edge, and a captured mouse
    /// moves it as far as the pointer moves over the picture. DOSBox-X
    /// rounds a range this close to the mode's width to it as well
    /// (Daggerfall sets 0-310 in a 320-wide mode).
    fn counts_pixels(&self, w: i32, driver_w: i32) -> bool {
        w < driver_w && self.min_x == 0 && (w - 32..=w).contains(&(self.max_x + 1))
    }

    /// The virtual screen of `bus`'s current video mode (see
    /// `virtual_extent`, `screen_size` and `shown_rows`). While the
    /// built-in Windows has the mouse it is Windows' screen instead
    /// (`cursor::pointer_screen`): the driver's 640 across a 320-wide
    /// DirectDraw mode would pin the cursor at the right edge from the
    /// middle of the picture on, and a Voodoo3's desktop leaves the VGA's
    /// text mode set, whose screen isn't the one shown.
    pub fn virtual_screen(&self, bus: &crate::bus::Bus) -> (i32, i32) {
        crate::win32::user32::cursor::pointer_screen(&bus.win32)
            .unwrap_or_else(|| self.virtual_extent(screen_size(bus), shown_rows(bus)))
    }

    /// Forget the program's event handler (AX=000Ch), whose code is gone
    /// once the shell is back.
    pub fn remove_callback(&mut self) {
        self.callback_mask = 0;
        self.callback_cs = 0;
        self.callback_ip = 0;
        self.pending_callback_events = 0;
    }

    /// Reset state to "just installed" defaults (INT 33h AX=0000h/0021h).
    pub fn reset(&mut self, screen_w: i32, screen_h: i32) {
        self.installed = true;
        self.hide_counter = 1;
        self.x = screen_w / 2;
        self.y = screen_h / 2;
        self.buttons = 0;
        self.min_x = 0;
        self.max_x = screen_w - 1;
        self.min_y = 0;
        self.max_y = screen_h - 1;
        self.range_set = RangeSet::default();
        self.press_count = [0; 3];
        self.press_x = [0; 3];
        self.press_y = [0; 3];
        self.release_count = [0; 3];
        self.release_x = [0; 3];
        self.release_y = [0; 3];
        self.mickey_x = 0;
        self.mickey_y = 0;
        self.mickey_accum_x = 0;
        self.mickey_accum_y = 0;
        // The handler's address stays, without events: AX=0014h gives it
        // back on Windows 98 SE (fixtures/probe-dpmi-mouse).
        self.callback_mask = 0;
        self.pending_callback_events = 0;
        self.graphics_cursor = None;
        self.text_cursor = TextCursor::default();
    }

    /// Move the cursor, clamped to the clipping window, and accumulate
    /// AH=0Bh mickey deltas at `mickey_scale`.
    pub fn set_position(&mut self, x: i32, y: i32) {
        if let Some((last_x, last_y)) = self.ps2.last_position.replace((x, y)) {
            self.ps2.dx += x - last_x;
            self.ps2.dy += y - last_y;
            self.serial_dx += x - last_x;
            self.serial_dy += y - last_y;
            self.motion.0 = self.motion.0.wrapping_add(x - last_x);
            self.motion.1 = self.motion.1.wrapping_add(y - last_y);
        }
        self.steer_to(x, y);
        let new_x = x.clamp(self.min_x, self.max_x);
        let new_y = y.clamp(self.min_y, self.max_y);
        let dx = new_x - self.x;
        let dy = new_y - self.y;
        self.add_mickeys(dx, dy);

        if dx != 0 || dy != 0 {
            self.pending_callback_events |= 0x01; // motion
        }

        self.x = new_x;
        self.y = new_y;
    }

    /// A program set a video mode through INT 10h (AH=00h, VBE function 02h,
    /// or a text font load, AH=11h AL=10h-1Fh), whose screen is `w` x `h`
    /// (see `driver_screen`). Drivers that hook INT 10h, CuteMouse's and
    /// DOSBox's among them, set the cursor ranges to the new screen, so a
    /// range left from the mode before doesn't stretch the virtual screen:
    /// Conqueror A.D. 1086 sets 0-479 in its 640x480 menus and reads 0-199
    /// in its 320x200 battles without setting the range again. The cursor
    /// stays where it is, inside the new range, as in DOSBox (CuteMouse
    /// centres it).
    ///
    /// A VESA mode change keeps each range the program set since the last
    /// reset or mode change (`range_set`), and gives the other the new
    /// screen: Down by the Laituri sets x 0-1280 and y 0-960 in text mode,
    /// then VESA mode 101h, sets no range after it and draws its cursor at
    /// half the driver's position. DOSBox keeps the range at every VESA
    /// mode set; a range nobody set is the default for the old screen,
    /// which the new mode's size replaces here. Each axis counts on its
    /// own: an axis the program didn't set holds only that old default.
    ///
    /// With `ModeSet::Same` (the mode number, VBE mode and screen are those
    /// from before the call) the program's range stays: Dark Sun 2 sets
    /// x 0-319 in mode 13h, sets mode 13h again and draws its cursor at
    /// the driver's x, which a reset to 0-639 would take off the screen.
    /// CuteMouse and DOSBox reset the range on this call too, and with
    /// that reset Dark Sun 2's cursor leaves the screen. Microsoft's 1986
    /// programmer's reference only says a mode set hides the cursor and
    /// picks the virtual screen for the new mode.
    ///
    /// Either way the cursor is hidden (the show/hide counter goes back to
    /// 1), as both drivers do, so a program shows it again in the new mode.
    /// The host pointer's last position was in the old screen's units: the
    /// next one starts the PS/2 and serial motion afresh rather than
    /// counting a change of scale as a move.
    pub fn video_mode_set(&mut self, (w, h): (i32, i32), change: ModeSet) {
        self.hide_counter = 1;
        self.ps2.last_position = None;
        let keep = match change {
            ModeSet::Same => return,
            ModeSet::Vesa => self.range_set,
            ModeSet::Standard => RangeSet::default(),
        };
        if !keep.x {
            self.min_x = 0;
            self.max_x = w - 1;
        }
        if !keep.y {
            self.min_y = 0;
            self.max_y = h - 1;
        }
        self.range_set = RangeSet::default();
        let (x, y) = (self.x, self.y);
        self.warp(x, y);
    }

    /// Put the cursor at (`x`, `y`) within the range, as the program asks
    /// with INT 33h AX=0004h, or by setting a range the cursor is outside
    /// of. The mouse didn't move: a driver counts no mickeys and calls no
    /// event handler for it. The Incredible Machine 2 sets the position
    /// with interrupts off and then calls its own handler, which enables
    /// them before it marks itself busy; a motion event there enters the
    /// handler again on its own stack, and it returns into garbage.
    pub fn warp(&mut self, x: i32, y: i32) {
        self.x = x.clamp(self.min_x, self.max_x);
        self.y = y.clamp(self.min_y, self.max_y);
    }

    /// Move the cursor by (`dx`, `dy`) virtual pixels, as a captured mouse
    /// does: the mickeys count all of the motion, at the edges of the
    /// clipping window too, where the cursor stops, so a game that turns
    /// with the mouse keeps turning.
    pub fn move_by(&mut self, dx: f64, dy: f64) {
        self.rest_x += dx;
        self.rest_y += dy;
        let (dx, dy) = (self.rest_x.trunc() as i32, self.rest_y.trunc() as i32);
        self.rest_x -= dx as f64;
        self.rest_y -= dy as f64;
        if dx == 0 && dy == 0 {
            return;
        }
        self.ps2.dx += dx;
        self.ps2.dy += dy;
        self.ps2.last_position = None;
        self.serial_dx += dx;
        self.serial_dy += dy;
        self.motion.0 = self.motion.0.wrapping_add(dx);
        self.motion.1 = self.motion.1.wrapping_add(dy);
        if let Some((at, _)) = self.steered {
            let (x, y) = self.in_range(at);
            self.steer_to(x.saturating_add(dx), y.saturating_add(dy));
        }
        self.add_mickeys(dx, dy);
        self.pending_callback_events |= 0x01; // motion
        self.x = (self.x + dx).clamp(self.min_x, self.max_x);
        self.y = (self.y + dy).clamp(self.min_y, self.max_y);
    }

    /// Count the mickeys of a motion of (`dx`, `dy`) virtual pixels at
    /// `mickey_scale` (see `mickeys_per_unit`).
    fn add_mickeys(&mut self, dx: i32, dy: i32) {
        let steps = |d: i32, scale: f64| (d as f64 * scale * MICKEY_FRACTION as f64).round() as i32;
        self.mickey_accum_x = self.mickey_accum_x.saturating_add(steps(dx, self.mickey_scale.0));
        self.mickey_accum_y = self.mickey_accum_y.saturating_add(steps(dy, self.mickey_scale.1));
        let emit_x = self.mickey_accum_x / MICKEY_FRACTION;
        let emit_y = self.mickey_accum_y / MICKEY_FRACTION;
        self.mickey_accum_x -= emit_x * MICKEY_FRACTION;
        self.mickey_accum_y -= emit_y * MICKEY_FRACTION;

        self.mickey_x = self.mickey_x.wrapping_add(
            emit_x.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        );
        self.mickey_y = self.mickey_y.wrapping_add(
            emit_y.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        );
    }

    /// Record a button-down event at the current cursor position.
    pub fn button_down(&mut self, button: usize) {
        if button >= 3 {
            return;
        }
        let mask = 1u8 << button;
        self.buttons |= mask;
        self.press_count[button] = self.press_count[button].wrapping_add(1);
        self.press_x[button] = self.x;
        self.press_y[button] = self.y;
        // Event-mask bits: L-press=1<<1, R-press=1<<3, M-press=1<<5.
        self.pending_callback_events |= 1u16 << (1 + 2 * button as u16);
    }

    /// Record a button-up event at the current cursor position.
    pub fn button_up(&mut self, button: usize) {
        if button >= 3 {
            return;
        }
        let mask = 1u8 << button;
        self.buttons &= !mask;
        self.release_count[button] = self.release_count[button].wrapping_add(1);
        self.release_x[button] = self.x;
        self.release_y[button] = self.y;
        // Event-mask bits: L-release=1<<2, R-release=1<<4, M-release=1<<6.
        self.pending_callback_events |= 1u16 << (2 + 2 * button as u16);
    }
}

/// The screen the driver's coordinates cover in the current video mode:
/// the mode's pixels in a graphics mode, and 8 a character in a text mode
/// whatever its font (640x200 for 80x25, 640x400 for 80x50), which
/// programs divide by 8 for the column and row.
///
/// The mode is the display adapter's (`Bus::adapter_display_size`),
/// which the driver learns from the BIOS, also while a Voodoo Graphics
/// shows its own picture of another size. Lands of Lore 2 in its 3dfx
/// mode keeps VESA mode 100h (640x400) set, draws 640x480 on the Voodoo
/// and puts its pointer at the driver's y times 480/400. The host's
/// pointer has to span the driver's 400 rows over the Voodoo's 480 for
/// that pointer to stay under it.
pub fn screen_size(bus: &crate::bus::Bus) -> (usize, usize) {
    match crate::video::text::geometry(bus) {
        Some(text) => (text.cols * 8, text.rows * 8),
        None => bus.adapter_display_size(),
    }
}

/// How many of the mode's rows (`screen_size`'s height) the picture
/// shows. In the VGA's graphics modes a program can show fewer through
/// the CRTC (`Vga::graphics_size`): Knights of Xentar shows 400 of mode
/// 12h's 480. A CRTC that shows more rows than the mode has, as a
/// 320x240 "mode X" does in mode 13h, counts as the mode's height: the
/// driver's y doesn't reach the rows past it unless the program sets a
/// range, which `MouseState::virtual_extent` then takes. Elsewhere, and
/// while a 3dfx card shows its own picture or a Banshee's desktop, it is
/// the mode's height (see `screen_size` for Lands of Lore 2).
pub fn shown_rows(bus: &crate::bus::Bus) -> usize {
    use crate::video::VideoMode;
    let mode_rows = screen_size(bus).1;
    let banshee_desktop = bus.banshee().is_some_and(|b| b.extended());
    if banshee_desktop || bus.voodoo_output() {
        return mode_rows;
    }
    match bus.video_mode {
        VideoMode::Graphics320x200
        | VideoMode::Ega320x200
        | VideoMode::Ega640x200
        | VideoMode::Ega640x350
        | VideoMode::Ega640x350Mono
        | VideoMode::Vga640x480
        | VideoMode::Vga640x480Mono => bus.vga.graphics_size().1.min(mode_rows),
        _ => mode_rows,
    }
}

/// The screen a reset (INT 33h AX=0000h) or a mode set gives the cursor:
/// `screen_size`, at least 640 wide, the Microsoft driver's width for the
/// 320-pixel modes.
pub fn driver_screen(bus: &crate::bus::Bus) -> (i32, i32) {
    driver_extent(screen_size(bus))
}

/// A screen of `w` x `h` as the driver counts it: at least 640 wide.
fn driver_extent((w, h): (usize, usize)) -> (i32, i32) {
    ((w as i32).max(640), h as i32)
}

/// Write the driver's INT 33h handler into DOS's data segment: the
/// emulator's service trap and an IRET (`dos_data::write_driver_code`).
pub fn install_entry(bus: &mut crate::bus::Bus) {
    let at = crate::dos_data::address(crate::dos_data::MOUSE_ENTRY);
    bus.load_bytes(at, &[0xFE, 0x38, 0x33, 0xCF]);
}

/// The INT 33h vector the driver installs: its handler in low memory
/// (`install_entry`).
pub const fn vector() -> u32 {
    crate::dos_data::far(crate::dos_data::MOUSE_ENTRY)
}

/// ROM trampoline (F000:F200) that runs the INT 33h AX=000Ch event handler
/// the way a mouse driver's IRQ handler does: save the registers, load the
/// event registers, CALL FAR the handler (which returns with RETF), restore
/// the registers and IRET to the interrupted code.
pub const CALLBACK_STUB: usize = 0xFF200;
/// The stub's data: AX, BX, CX, DX, SI, DI for the handler, the handler's
/// far address, then a busy byte the stub has cleared when the handler
/// returns (`bios::SERVICE_MOUSE_CALLBACK_DONE`).
const CALLBACK_DATA: usize = 0xFF240;
const CALLBACK_BUSY: usize = CALLBACK_DATA + 0x10;

/// Write the event handler trampoline into the ROM area.
pub fn install_callback_stub(bus: &mut crate::bus::Bus) {
    let d = (CALLBACK_DATA - 0xF0000) as u16;
    let [b0, b1] = d.to_le_bytes();
    let at = |off: u16| (d + off).to_le_bytes();
    // Extender callback thunks may use 32-bit registers even in real mode.
    let mut code = vec![0x1E, 0x06, 0x66, 0x60]; // push ds; push es; pushad
    code.extend([0x2E, 0xA1, b0, b1]); // mov ax,cs:[d]
    for (modrm, off) in [(0x1E, 2), (0x0E, 4), (0x16, 6), (0x36, 8), (0x3E, 10)] {
        code.extend([0x2E, 0x8B, modrm]); // mov bx/cx/dx/si/di,cs:[d+off]
        code.extend(at(off));
    }
    code.extend([0x2E, 0xFF, 0x1E]); // call far cs:[d+12]
    code.extend(at(12));
    code.extend([0x66, 0x61, 0x07, 0x1F]); // popad; pop es; pop ds
    code.extend([0xFE, 0x39, crate::bios::SERVICE_MOUSE_CALLBACK_DONE]); // not busy
    code.extend([0xCF]); // iret
    bus.write_rom(CALLBACK_STUB, &code);
    clear_callback_busy(bus);
}

/// True while the event handler runs; events stay pending until it returns.
pub fn callback_busy(bus: &crate::bus::Bus) -> bool {
    bus.read_8(CALLBACK_BUSY) != 0
}

/// Forget a handler call that never returned, e.g. after a driver reset.
pub fn clear_callback_busy(bus: &mut crate::bus::Bus) {
    bus.write_rom(CALLBACK_BUSY, &[0]);
}

/// Mouse event callback: INT 33h AX=000C registers a far pointer that the
/// "driver" invokes on the events in its mask. Many Microsoft-mouse
/// compatible games expect button presses to arrive this way rather than
/// via polling AH=03 or AH=05. When an event in the mask is pending, a
/// handler is installed and not still running, enter the ROM stub: it
/// saves the registers and CALL FARs the handler, which returns with
/// RETF. The caller controls IF gating. Returns true when the handler was
/// entered.
///
/// The handler is real-mode code, or a DPMI client's, which the host
/// enters from there (dpmi/mouse.rs). In real mode the stub runs on the
/// program's stack, as an interrupt would. In protected mode it runs only
/// for a client of the built-in DPMI host, which runs it in real mode as
/// it runs the real-mode handler of a hardware interrupt, such as the IRQ
/// a mouse driver's handler runs from, and the client goes on afterwards
/// as it was. ShadowCaster's DOS/4GW code stays in protected mode and
/// reads the mouse only through the handler it installs. Under any other
/// protected-mode system (a DOS extender that switches the processor
/// itself, such as Phar Lap's 286|DOS-Extender without a DPMI host) the
/// driver raises its IRQ instead, as a PS/2 mouse would, and the handler
/// is called from the driver's IRQ handler (`irq_service`) when the
/// system passes the interrupt down to real mode. From then on the driver
/// calls the handler only from its IRQ, in real mode too, as a real
/// driver does: the system's real-mode code that runs with interrupts on,
/// such as Phar Lap's thunk that passes an interrupt down, can't be
/// entered again in the middle of it, which a call between any two of its
/// instructions would do.
pub fn deliver_callback(cpu: &mut crate::cpu::Cpu) -> bool {
    if driver_vector_ours(&cpu.bus) || (!cpu.dos_mode() && !crate::dpmi::can_reflect_interrupt(cpu)) {
        raise_driver_irq(&mut cpu.bus);
        return false;
    }
    if !take_event(cpu) {
        return false;
    }
    if !cpu.dos_mode() {
        let stub = (CALLBACK_STUB - 0xF0000) as u16;
        crate::dpmi::call_device_code(cpu, 0xF000, stub);
        return true;
    }
    enter_stub(cpu);
    true
}

/// The events of the program's mask that wait for its handler, if it has
/// one and it isn't running.
fn handler_due(bus: &crate::bus::Bus) -> u16 {
    let mouse = &bus.mouse;
    let fire = mouse.pending_callback_events & mouse.callback_mask;
    if (mouse.callback_cs == 0 && mouse.callback_ip == 0) || callback_busy(bus) {
        return 0;
    }
    fire
}

/// The IRQ of the driver's handler calls in protected mode: the PS/2
/// mouse's, whose vector (INT 74h) the driver takes over from the BIOS.
const DRIVER_IRQ: u8 = 12;
const DRIVER_VECTOR: usize = 0x74;

/// Whether INT 74h leads to the driver's IRQ handler. Where it has the
/// BIOS's handler, the driver takes it over and lets IRQ 12 through the
/// PICs, as a PS/2 mouse driver does when it loads; it does so the first
/// time it needs the IRQ, so programs that never do keep the BIOS's
/// vector and masks. A program that hooked the vector in real mode, and
/// doesn't pass the interrupt on, gets no request from the driver.
fn take_driver_vector(bus: &mut crate::bus::Bus) -> bool {
    // A state saved by an older build brings its ROM, without the handler.
    let handler = 0xF0000 + crate::bios::MOUSE_IRQ as usize;
    if bus.read_8(handler + 2) != crate::bios::SERVICE_MOUSE_IRQ || bus.read_8(handler) != 0xFE {
        return false;
    }
    if driver_vector_ours(bus) {
        return true;
    }
    let at = DRIVER_VECTOR * 4;
    if driver_vector(bus) != 0xF000_0000 | crate::bios::PS2_HANDLER as u32 {
        return false;
    }
    bus.write_16(at, crate::bios::MOUSE_IRQ);
    bus.write_16(at + 2, 0xF000);
    bus.pic.slave.imr &= !(1 << (DRIVER_IRQ - 8));
    bus.pic.master.imr &= !0x04;
    true
}

/// Give INT 74h back to the BIOS's PS/2 handler if the driver has it, as
/// the shell is loaded again. The shell's load masks IRQ 12 again, and
/// `bios::restore_ivt` leaves vectors into the ROM as they are, so a
/// vector left with the driver would keep the driver from letting the
/// IRQ through again (`take_driver_vector` finds it its own), and the
/// next program's handler would wait for good under the mask. With the
/// BIOS's vector, the driver takes it over again, and unmasks IRQ 12,
/// the first time a program needs it.
pub fn release_driver_vector(bus: &mut crate::bus::Bus) {
    if driver_vector_ours(bus) {
        let at = DRIVER_VECTOR * 4;
        bus.write_16(at, crate::bios::PS2_HANDLER);
        bus.write_16(at + 2, 0xF000);
    }
}

/// INT 74h's vector, segment in the high word.
fn driver_vector(bus: &crate::bus::Bus) -> u32 {
    let at = DRIVER_VECTOR * 4;
    (bus.read_16(at + 2) as u32) << 16 | bus.read_16(at) as u32
}

/// Whether the driver has INT 74h, so calls the handler from its IRQ.
fn driver_vector_ours(bus: &crate::bus::Bus) -> bool {
    driver_vector(bus) == 0xF000_0000 | crate::bios::MOUSE_IRQ as u32
}

/// Request the driver's IRQ for an event the handler waits for.
fn raise_driver_irq(bus: &mut crate::bus::Bus) {
    if handler_due(bus) == 0 || bus.pic.busy(DRIVER_IRQ) || !take_driver_vector(bus) {
        return;
    }
    bus.pic.raise(DRIVER_IRQ);
    bus.refresh_irq();
}

/// The driver's IRQ handler (`bios::MOUSE_IRQ`), in real or virtual-8086
/// mode (under the built-in monitor, or a VCPI client's own): CF set
/// when the IRQ is the PS/2 mouse's, with a byte for the BIOS's handler
/// to read. Otherwise the event handler is entered through the stub, if
/// an event waits for it, and the stub returns to the IRQ handler, which
/// acknowledges the interrupt.
pub fn irq_service(cpu: &mut crate::cpu::Cpu) {
    let ps2 = !cpu.bus.kbc.aux_idle();
    cpu.set_cpu_flag(crate::cpu::CpuFlags::CF, ps2);
    if !ps2 && !cpu.pm() && take_event(cpu) {
        enter_stub(cpu);
    }
}

/// Take the events the handler is due to be called for, and give the stub
/// its registers and address. False if there is no call to make.
fn take_event(cpu: &mut crate::cpu::Cpu) -> bool {
    let fire = handler_due(&cpu.bus);
    if fire == 0 {
        return false;
    }
    // The motion after this call counts for the picture shown now, which
    // a program may have changed without telling the driver: a mode X
    // set through the CRTC's ports, or a 3dfx card's picture turned on.
    update_mickey_scale(&mut cpu.bus);
    let mouse = &mut cpu.bus.mouse;
    // Snapshot and consume the bits we're about to handle.
    mouse.pending_callback_events &= !fire;
    // SI and DI hold the motion counters as they stand, the motion since
    // a program last read them with AX=000Bh, as the Microsoft driver,
    // CuteMouse and DOSBox pass them. BloodNet's handler moves its pointer
    // by them and reads the counters after each move.
    let regs = [
        fire,
        mouse.buttons as u16,
        mouse.x as u16,
        mouse.y as u16,
        mouse.mickey_x as u16,
        mouse.mickey_y as u16,
    ];
    let (handler_cs, handler_ip) = (mouse.callback_cs, mouse.callback_ip);

    let mut data: Vec<u8> = regs.into_iter().chain([handler_ip, handler_cs]).flat_map(u16::to_le_bytes).collect();
    data.push(1); // busy
    cpu.bus.write_rom(CALLBACK_DATA, &data);
    true
}

/// Enter the stub in real mode as an interrupt would, on the stack that
/// runs, to come back to CS:IP.
fn enter_stub(cpu: &mut crate::cpu::Cpu) {
    cpu.push(cpu.flags16());
    cpu.push(cpu.cs());
    cpu.push(cpu.ip());
    cpu.set_cs(0xF000);
    cpu.set_ip((CALLBACK_STUB - 0xF0000) as u16);
    cpu.set_cpu_flag(crate::cpu::CpuFlags::IF, false);
    cpu.set_cpu_flag(crate::cpu::CpuFlags::TF, false);
}

impl MouseState {
    /// Whether the PS/2 device has a report to send at `now` (emulated
    /// microseconds): reporting is on, motion or buttons changed, and its
    /// rate lets it report again.
    pub fn ps2_report_due(&self, now: u64) -> bool {
        let ps2 = &self.ps2;
        ps2.enabled && now >= ps2.next_report && (ps2.dx != 0 || ps2.dy != 0 || self.buttons != ps2.reported_buttons)
    }

    /// The next PS/2 report, its three bytes: the status (the buttons, and
    /// the signs of the motion), X and Y (up positive) of at most 255
    /// counts each; motion beyond that goes in the next.
    pub fn take_ps2_packet(&mut self, now: u64) -> [u8; 3] {
        let ps2 = &mut self.ps2;
        let x = ps2.dx.clamp(-255, 255);
        let y = (-ps2.dy).clamp(-255, 255);
        ps2.dx -= x;
        ps2.dy += y;
        ps2.reported_buttons = self.buttons;
        ps2.next_report = now + 1_000_000 / ps2.rate.max(10) as u64;
        let status = 0x08 | (self.buttons & 0x07) | ((x < 0) as u8) << 4 | ((y < 0) as u8) << 5;
        [status, x as u8, y as u8]
    }

    /// A byte for the PS/2 mouse, sent through the keyboard controller's
    /// command D4h: its answer, an ACK (FAh) and what the command returns.
    pub fn ps2_command(&mut self, byte: u8, now: u64) -> Vec<u8> {
        const ACK: u8 = 0xFA;
        if let Some(command) = self.ps2.pending_command.take() {
            match command {
                0xF3 => self.ps2.rate = byte as u16,
                _ => self.ps2.resolution = byte & 0x03,
            }
            return vec![ACK];
        }
        match byte {
            // Reset: passed its test, a mouse.
            0xFF => {
                self.ps2.reset();
                vec![ACK, 0xAA, 0x00]
            }
            // Defaults.
            0xF6 => {
                self.ps2.reset();
                vec![ACK]
            }
            0xF5 | 0xF4 => {
                self.ps2.enabled = byte == 0xF4;
                vec![ACK]
            }
            0xF3 | 0xE8 => {
                self.ps2.pending_command = Some(byte);
                vec![ACK]
            }
            // Identify: a standard mouse.
            0xF2 => vec![ACK, 0x00],
            // Status: the mode, buttons and scaling, the resolution, the rate.
            0xE9 => {
                let ps2 = &self.ps2;
                let status = (self.buttons & BUTTON_RIGHT != 0) as u8
                    | ((self.buttons & BUTTON_MIDDLE != 0) as u8) << 1
                    | ((self.buttons & BUTTON_LEFT != 0) as u8) << 2
                    | (ps2.scaling as u8) << 4
                    | (ps2.enabled as u8) << 5;
                vec![ACK, status, ps2.resolution, ps2.rate as u8]
            }
            0xE6 | 0xE7 => {
                self.ps2.scaling = byte == 0xE7;
                vec![ACK]
            }
            // Read data: a report now.
            0xEB => {
                let mut answer = vec![ACK];
                answer.extend(self.take_ps2_packet(now));
                answer
            }
            _ => vec![ACK],
        }
    }
}

/// INT 15h AH=C2h, the BIOS's PS/2 pointing device services, AL the
/// function: AH 0 and CF clear, or the error in AH (01h invalid function,
/// 02h invalid input, 05h no handler installed) with CF set.
pub fn ps2_bios(cpu: &mut crate::cpu::Cpu) {
    use iced_x86::Register;
    let bh = cpu.get_reg8(Register::BH);
    let result = match cpu.get_al() {
        // Enable (BH=1) or disable (BH=0) reports. Enabled, the line is
        // unmasked, as a BIOS that found the device leaves it.
        0x00 => match bh {
            0 => {
                cpu.bus.mouse.ps2.enabled = false;
                cpu.bus.mouse.ps2.packet.clear();
                cpu.bus.kbc.flush_aux();
                Ok(())
            }
            1 if cpu.bus.mouse.ps2.handler == (0, 0) => Err(0x05),
            1 => {
                cpu.bus.mouse.ps2.enabled = true;
                if cpu.guest_v86() {
                    // Through the ports, for a V86 monitor that keeps
                    // the machine's masks, as Windows' VPICD does.
                    use crate::bios::PortAccess::Update;
                    cpu.bus.port_accesses.push_back(Update { port: 0xA1, keep: !0x10, set: 0 });
                    cpu.bus.port_accesses.push_back(Update { port: 0x21, keep: !0x04, set: 0 });
                } else {
                    cpu.bus.pic.slave.imr &= !0x10;
                    cpu.bus.pic.master.imr &= !0x04;
                }
                Ok(())
            }
            _ => Err(0x02),
        },
        // Reset: BH the device ID (0, a mouse), BL AAh (passed its test).
        0x01 => {
            cpu.bus.mouse.ps2.reset();
            cpu.bus.mouse.ps2.packet.clear();
            cpu.bus.kbc.flush_aux();
            cpu.set_reg8(Register::BH, 0x00);
            cpu.set_reg8(Register::BL, 0xAA);
            Ok(())
        }
        // Reports per second: 10, 20, 40, 60, 80, 100 or 200.
        0x02 => match [10, 20, 40, 60, 80, 100, 200].get(bh as usize) {
            Some(&rate) => {
                cpu.bus.mouse.ps2.rate = rate;
                Ok(())
            }
            None => Err(0x02),
        },
        // Resolution: 1, 2, 4 or 8 counts per millimetre.
        0x03 if bh <= 3 => {
            cpu.bus.mouse.ps2.resolution = bh;
            Ok(())
        }
        0x03 => Err(0x02),
        // The device type: a mouse.
        0x04 => {
            cpu.set_reg8(Register::BH, 0x00);
            Ok(())
        }
        // Initialize for packets of BH bytes: reset.
        0x05 if (1..=8).contains(&bh) => {
            cpu.bus.mouse.ps2.reset();
            cpu.bus.mouse.ps2.packet.clear();
            cpu.bus.kbc.flush_aux();
            Ok(())
        }
        0x05 => Err(0x02),
        // Status (BH=0): BL the buttons (right bit 0, left bit 2), 2:1
        // scaling and reporting, CL the resolution, DL the rate. BH=1 and
        // 2 set 1:1 and 2:1 scaling.
        0x06 => match bh {
            0 => {
                let mouse = &cpu.bus.mouse;
                let buttons = mouse.buttons;
                let status = (buttons & BUTTON_RIGHT != 0) as u8
                    | ((buttons & BUTTON_MIDDLE != 0) as u8) << 1
                    | ((buttons & BUTTON_LEFT != 0) as u8) << 2
                    | (mouse.ps2.scaling as u8) << 4
                    | (mouse.ps2.enabled as u8) << 5;
                let (resolution, rate) = (mouse.ps2.resolution, mouse.ps2.rate as u8);
                cpu.set_reg8(Register::BL, status);
                cpu.set_reg8(Register::CL, resolution);
                cpu.set_reg8(Register::DL, rate);
                Ok(())
            }
            1 | 2 => {
                cpu.bus.mouse.ps2.scaling = bh == 2;
                Ok(())
            }
            _ => Err(0x02),
        },
        // The handler at ES:BX, which the IRQ 12 handler calls.
        0x07 => {
            cpu.bus.mouse.ps2.handler = (cpu.es(), cpu.bx());
            Ok(())
        }
        _ => Err(0x01),
    };
    cpu.set_reg8(Register::AH, result.err().unwrap_or(0));
    cpu.set_cpu_flag(crate::cpu::CpuFlags::CF, result.is_err());
}

/// The BIOS's IRQ 12 handler (`bios::PS2_HANDLER`) hands the byte it read
/// from port 60h in AL here (`bios::SERVICE_PS2_REPORT`). With the last of
/// a report's three: the status, X and Y in AX, BX and CX, and DX 1 with
/// the program's handler at `bios::PS2_HANDLER_ADDRESS` for it to call;
/// DX 0 otherwise. A report starts with a byte with bit 3 set.
pub fn ps2_report(cpu: &mut crate::cpu::Cpu) {
    let byte = cpu.get_al();
    cpu.set_dx(0);
    let mouse = &mut cpu.bus.mouse;
    if mouse.ps2.packet.is_empty() && byte & 0x08 == 0 {
        return;
    }
    mouse.ps2.packet.push(byte);
    if mouse.ps2.packet.len() < 3 {
        return;
    }
    let packet = std::mem::take(&mut mouse.ps2.packet);
    if !mouse.ps2.enabled || mouse.ps2.handler == (0, 0) {
        return;
    }
    let (status, x, y) = (packet[0] as u16, packet[1] as u16, packet[2] as u16);
    let (segment, offset) = mouse.ps2.handler;
    let at = 0xF0000 + crate::bios::PS2_HANDLER_ADDRESS as usize;
    cpu.bus.write_rom(at, &[offset.to_le_bytes(), segment.to_le_bytes()].concat());
    cpu.set_ax(status);
    cpu.set_bx(x);
    cpu.set_cx(y);
    cpu.set_dx(1);
}

crate::state_fields!(MouseState {
    installed, hide_counter, x, y, buttons, min_x, max_x, min_y, max_y,
    press_count, press_x, press_y, release_count, release_x, release_y,
    mickey_x, mickey_y, mickey_accum_x, mickey_accum_y,
    callback_mask, callback_cs, callback_ip, pending_callback_events,
    unused, rest_x, rest_y, ps2, range_set,
} skip {
    serial_dx, serial_dy, motion, last_call_ns, last_relative_ns, steered, mickey_scale,
    graphics_cursor, text_cursor,
});

/// The steps `mickey_accum_x` and `mickey_accum_y` count in: 1/1024 of a
/// mickey.
const MICKEY_FRACTION: i32 = 1024;

/// Mickeys for a pixel of motion on the picture, the same on both axes,
/// as a mouse counts the same for the same distance either way. The
/// Microsoft driver turns them into its cursor's position at 8 mickeys
/// for 8 pixels across and 16 for 8 down, a ratio made for 200-line
/// screens, so a program that moves its own cursor by them (AX=000Bh)
/// moves it as far down as across, in a 480-line mode too. 2/3 is what
/// Carrier Command needs for its cursor, which moves 1.5 pixels a
/// mickey, to follow the host's pointer in its 320x200 mode.
const MICKEYS_PER_PICTURE_PIXEL: f64 = 2.0 / 3.0;

/// `mickey_scale` on the 80x25 text screen: a virtual screen of 640x200
/// on a picture of 640x400.
const TEXT_MICKEY_SCALE: (f64, f64) = (MICKEYS_PER_PICTURE_PIXEL, MICKEYS_PER_PICTURE_PIXEL * 2.0);

/// Mickeys for a virtual pixel of motion when a virtual screen of
/// `virt` shows on a picture of `picture` pixels: the motion on the
/// picture at `MICKEYS_PER_PICTURE_PIXEL`. A 200-line mode's virtual
/// pixel is two lines of its 400-line picture, so it counts 4/3 of a
/// mickey down and 2/3 across; in a 480-line mode it is one line, 2/3
/// each way.
pub fn mickeys_per_unit(virt: (i32, i32), picture: (u32, u32)) -> (f64, f64) {
    let per = |picture: u32, virt: i32| {
        MICKEYS_PER_PICTURE_PIXEL * picture.max(1) as f64 / virt.max(1) as f64
    };
    (per(picture.0, virt.0), per(picture.1, virt.1))
}

/// Count mickeys for the picture the machine shows now and the virtual
/// screen the driver has (see `mickeys_per_unit`): after a mode set, when
/// a program calls the driver, which may have set a range, before its
/// event handler runs, and after a state is loaded, which doesn't hold
/// the scale.
pub fn update_mickey_scale(bus: &mut crate::bus::Bus) {
    let virt = bus.mouse.virtual_screen(bus);
    let picture = crate::video::frame_size(bus);
    bus.mouse.mickey_scale = mickeys_per_unit(virt, picture);
}

/// Two i16 placeholders in a saved mouse: saved as zeros, read and
/// dropped on load.
struct UnusedMickeys;

impl crate::savestate::State for UnusedMickeys {
    fn save(&self, w: &mut crate::savestate::Writer) {
        crate::savestate::State::save(&[0i16; 2], w);
    }
    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        crate::savestate::State::load(&mut [0i16; 2], r)
    }
}

/// Whether the program set the horizontal (AX=0007h) and the vertical
/// (AX=0008h) range since the driver's last reset or mode change.
///
/// A state saves none of it, so states keep their format. Loading one
/// marks both as set: a VESA mode change after it keeps the range, as
/// DOSBox does, and the driver's reset (AX=0000h) or a mode change
/// clears them again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RangeSet {
    pub x: bool,
    pub y: bool,
}

impl crate::savestate::State for RangeSet {
    fn save(&self, _: &mut crate::savestate::Writer) {}
    fn load(&mut self, _: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        *self = RangeSet { x: true, y: true };
        Ok(())
    }
}

/// What a mode set (`MouseState::video_mode_set`) did to the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeSet {
    /// The mode number, VBE mode and screen are those from before.
    Same,
    /// Another mode, a VESA one (100h and up) through VBE function 02h
    /// (INT 10h AX=4F02h).
    Vesa,
    /// Another mode through any other call: AH=00h, a standard mode
    /// through VBE function 02h, a text font load, a Tseng HiColor mode.
    Standard,
}

/// Whether `at` is no longer than `window` nanoseconds before `now`, or
/// after it (a state loaded from earlier).
fn recent(at: Option<u64>, now: u64, window: u64) -> bool {
    at.is_some_and(|at| now.saturating_sub(at) < window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_captured_mouse_keeps_counting_at_the_edge() {
        let mut mouse = MouseState::new();
        mouse.reset(640, 200);
        mouse.set_position(639, 100);
        let before = mouse.mickey_x;
        for _ in 0..10 {
            mouse.move_by(3.0, 0.0);
        }
        assert_eq!(mouse.x, 639, "the cursor stops at the edge");
        assert_eq!(mouse.mickey_x - before, 20, "the mickeys count all 30 pixels");
        assert_ne!(mouse.pending_callback_events & 0x01, 0);

        // Parts of a pixel add up.
        let mut mouse = MouseState::new();
        mouse.reset(640, 200);
        for _ in 0..4 {
            mouse.move_by(0.25, -0.5);
        }
        assert_eq!((mouse.x, mouse.y), (321, 98));
    }

    #[test]
    fn a_warped_cursor_is_no_motion() {
        let mut mouse = MouseState::new();
        mouse.reset(640, 200);
        mouse.warp(700, 50);
        assert_eq!((mouse.x, mouse.y), (639, 50), "the range clamps it");
        assert_eq!((mouse.mickey_x, mouse.mickey_y), (0, 0));
        assert_eq!(mouse.pending_callback_events, 0);
    }

    #[test]
    fn a_mode_set_is_no_ps2_motion() {
        // The host pointer at the bottom of 640x480, then the same spot of
        // a 640x200 screen: a change of scale, which adds no motion.
        let mut mouse = MouseState::new();
        mouse.reset(640, 480);
        mouse.set_position(320, 470);
        mouse.video_mode_set((640, 200), ModeSet::Standard);
        mouse.set_position(320, 196);
        assert_eq!((mouse.ps2.dx, mouse.ps2.dy), (0, 0));
        assert_eq!((mouse.serial_dx, mouse.serial_dy), (0, 0));
        mouse.set_position(320, 198);
        assert_eq!(mouse.ps2.dy, 2, "the moves after it count");
    }

    /// A program that steers changes the screen mode: the stick stays
    /// pushed as far as it was. As a place in the old mode's pixels, a
    /// centred stick would be a third of the way along the new one's.
    #[test]
    fn a_new_mode_leaves_the_joystick_pushed_as_far() {
        let mut mouse = MouseState::new();
        let screen = |mouse: &mut MouseState, w: i32, h: i32| {
            (mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y) = (0, w - 1, 0, h - 1);
            mouse.warp(w / 2, h / 2);
        };
        screen(&mut mouse, 640, 480);
        mouse.note_steering(0);
        screen(&mut mouse, 1024, 768);
        assert_eq!(mouse.stick_position(1), (512, 384));
        mouse.move_by(1000.0, -1000.0);
        mouse.note_steering(2);
        screen(&mut mouse, 640, 480);
        assert_eq!(mouse.stick_position(3), (639, 0));
        assert_eq!((mouse.x, mouse.y), (320, 240), "the cursor put back");
        let later = 1_000_000_002;
        assert_eq!(
            mouse.stick_position(later),
            (320, 240),
            "no longer steering"
        );
    }

    /// The stick's travel is the screen, less what a smaller range keeps
    /// the mouse out of.
    #[test]
    fn a_smaller_range_is_the_joysticks_travel() {
        let mut mouse = MouseState::new();
        mouse.reset(640, 200);
        assert_eq!(mouse.stick_travel((640, 200)), [(0, 639), (0, 199)]);
        assert_eq!(mouse.stick_travel((720, 348)), [(0, 639), (0, 199)]);
        (mouse.min_x, mouse.max_x) = (-32768, 32767);
        (mouse.min_y, mouse.max_y) = (8, 150);
        assert_eq!(mouse.stick_travel((640, 200)), [(0, 639), (8, 150)]);
        (mouse.min_y, mouse.max_y) = (100, 100);
        assert_eq!(mouse.stick_travel((640, 200)), [(0, 639), (0, 199)]);
    }

    /// A mouse saved before the event handler stopped keeping its own
    /// motion snapshot loads, and saves to the same bytes.
    #[test]
    fn a_mouse_keeps_its_saved_layout() {
        use crate::savestate::{Reader, State, Writer};
        let mut mouse = MouseState::new();
        mouse.reset(640, 200);
        mouse.move_by(7.5, -3.0);
        mouse.callback_mask = 0x1F;
        mouse.ps2.rate = 60;

        // The fields in the order older versions saved them, with the
        // event handler's motion snapshot between the pending events and
        // the parts of a pixel.
        let layout = |mouse: &MouseState, snapshot: [i16; 2]| {
            let mut w = Writer::new();
            let m = mouse;
            m.installed.save(&mut w);
            m.hide_counter.save(&mut w);
            m.x.save(&mut w);
            m.y.save(&mut w);
            m.buttons.save(&mut w);
            m.min_x.save(&mut w);
            m.max_x.save(&mut w);
            m.min_y.save(&mut w);
            m.max_y.save(&mut w);
            m.press_count.save(&mut w);
            m.press_x.save(&mut w);
            m.press_y.save(&mut w);
            m.release_count.save(&mut w);
            m.release_x.save(&mut w);
            m.release_y.save(&mut w);
            m.mickey_x.save(&mut w);
            m.mickey_y.save(&mut w);
            m.mickey_accum_x.save(&mut w);
            m.mickey_accum_y.save(&mut w);
            m.callback_mask.save(&mut w);
            m.callback_cs.save(&mut w);
            m.callback_ip.save(&mut w);
            m.pending_callback_events.save(&mut w);
            snapshot.save(&mut w);
            m.rest_x.save(&mut w);
            m.rest_y.save(&mut w);
            m.ps2.save(&mut w);
            w.buf
        };

        let mut w = Writer::new();
        mouse.save(&mut w);
        assert_eq!(w.buf, layout(&mouse, [0, 0]));

        let old = layout(&mouse, [12, -4]);
        let mut loaded = MouseState::new();
        let mut r = Reader::new(&old);
        loaded.load(&mut r).unwrap();
        assert!(r.is_empty());
        assert_eq!(layout(&loaded, [0, 0]), layout(&mouse, [0, 0]));
        // Which ranges the program set isn't saved; a loaded state counts
        // both as set (see `RangeSet`).
        assert_eq!(mouse.range_set, RangeSet::default());
        assert_eq!(loaded.range_set, RangeSet { x: true, y: true });
    }
}
