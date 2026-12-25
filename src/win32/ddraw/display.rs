//! The display as DirectDraw has it: the modes it offers and sets, the
//! object that has exclusive mode, the card's video memory that surfaces
//! take their pixels from, and each process's view of that memory.
//!
//! A mode DirectDraw sets is one the display adapter has (`screen`):
//! one of the VESA BIOS's, or of DirectDraw's own sizes, or on a Banshee
//! or Voodoo3 the card's own. While it is set the display is
//! DirectDraw's: GDI draws on its picture in that mode
//! (`screen::gdi_mode`), and USER32 doesn't put the desktop back when a
//! window shows. RestoreDisplayMode, the release of the object that set
//! the mode and the end of the process give the screen back: the
//! desktop's mode again, repainted, or text mode when there is no
//! desktop. So does the end of exclusive mode (SetCooperativeLevel with
//! DDSCL_NORMAL), unless the object ever set its cooperative level
//! through IDirectDraw, the first interface: then the mode stays, as on
//! Windows (Wine's tests show it), and GDI draws on it with its own
//! palette in the DAC again (`leave_exclusive`). Glide on a Banshee or
//! Voodoo3 takes the display the same way (`take`, `give_back`), and
//! GDI's drawing on the screen goes nowhere then.
//!
//! Video memory is the adapter's: the VESA BIOS's 4 MB, or the card's
//! 16 MB, which its 3D engine draws into. The picture on the screen is
//! at its start (the desktop, or the mode's primary surface and the rest
//! of its flip chain); the other surfaces in video memory take blocks of
//! the rest. A mode change takes all of them back, and the surfaces in it
//! are lost until restored. A process that uses DirectDraw has the whole
//! of video memory mapped in its shared arena, where the linear frame
//! buffer (or the card's BAR1) is, so that Lock gives it the pixels
//! themselves.

use super::surface::{DDSCAPS_3DDEVICE, MEM_VIDEO, Surface};
use super::{DD_OK, DDERR_INVALIDMODE, DDERR_OUTOFVIDEOMEMORY, current_pid, state};
use crate::cpu::Cpu;
use crate::win32::memory::{MEM_MAPPED, PAGE, PAGE_READWRITE, SHARED, SYSTEM, USER, WRITABLE};
use crate::win32::screen::{self, Mode};
use crate::win32::user32::sysparams::{display_changed, display_mode};

/// Where a process's view of video memory goes, if that is free.
const VIEW_AT: u32 = 0x9FC0_0000;

/// What blocks of video memory are aligned to: more than the 16 bytes
/// the card's 3D engine needs of a buffer's address.
const ALIGN: u32 = 64;

/// The owner of a mode Glide set (`take`), which no DirectDraw object
/// is.
pub const GLIDE: u32 = u32::MAX;

/// The owner of the VGA's mode a DisplayDibWindow set (`take_vga`).
pub const DISPDIB: u32 = u32::MAX - 1;
/// The Win16 system VM took the VGA through the VDD (`take_vdd`).
const VDD: u32 = u32::MAX - 2;
/// A task took the VGA through the Win16 DISPDIB entry points.
const DISPDIB16: u32 = u32::MAX - 3;
pub const VDD_SAVED: u16 = 154;
const LEAVING_SAVED: u16 = 232;
const DISPDIB16_SAVED: u16 = 160;

#[derive(Clone, Debug, Default)]
pub struct Display {
    /// The mode DirectDraw set: width, height and bits a pixel; all 0
    /// while the display is the desktop's.
    pub mode: (u32, u32, u32),
    /// The DirectDraw object that set it (`GLIDE` for Glide), and the
    /// one in exclusive mode.
    pub mode_owner: u32,
    pub exclusive: u32,
    /// The blocks of video memory surfaces have: offset and length, in
    /// order.
    pub blocks: Vec<(u32, u32)>,
    /// The processes' views of video memory: process id and address.
    pub views: Vec<(u32, u32)>,
    /// When the last flip of the primary surface shows, by the clock's
    /// nanoseconds.
    pub flip_at: u64,
    /// The buffer that flip takes off the screen, or that a flip refused
    /// since was to show (`flip_refused_to`): its offset in video memory,
    /// and until when the flip holds surfaces, by the clock's nanoseconds.
    leaving: crate::savestate::Since<{ LEAVING_SAVED }, (u32, u64)>,
    /// The polls of that flip, or of the 3D-only card's pending swap,
    /// that found it still to show: calls of Flip, GetFlipStatus or Lock.
    pub flip_polls: Polls,
    /// The Win16 task that took the display through VDD or DISPDIB, so its
    /// exit can give the screen back even if it did not restore it.
    vdd_tid: crate::savestate::Since<{ VDD_SAVED }, u32>,
    /// Matched begin/end calls keep the raw display until the last end.
    dispdib_depth: crate::savestate::Since<{ DISPDIB16_SAVED }, u32>,
}

/// Failed polls in a row of something the display does at a frame, by
/// one thread.
#[derive(Clone, Debug, Default)]
pub struct Polls {
    /// The thread that polled, and when it last did: `Cpu::executed` and
    /// `Win32::calls`.
    thread: u32,
    executed: u64,
    calls: u64,
    /// The polls in a row, each the next call of a built-in function by
    /// any thread after the one before, and no more than `POLL_GAP`
    /// instructions after it.
    count: u32,
}

/// Polls in a row after which a thread is taken to be doing nothing but
/// polling.
const POLLS: u32 = 16;
/// Instructions between two polls of one loop, at most.
const POLL_GAP: u64 = 2_000;

impl Polls {
    /// The thread `thread` polled and found the display not done yet,
    /// with `Cpu::executed` at `executed` and `Win32::calls` at `calls`:
    /// whether it has done next to nothing else for `POLLS` polls, with
    /// no other built-in function called in between by any thread. A
    /// loop like that does the same until the frame the display waits
    /// for, so the caller can make the thread wait for that frame instead
    /// of running each poll (a game calling Flip without waiting until
    /// it succeeds makes hundreds of calls a millisecond). A loop that
    /// does more while it waits, such as filling its sound buffer or
    /// reading its messages, keeps every poll.
    pub fn failed(&mut self, thread: u32, executed: u64, calls: u64) -> bool {
        let close = self.thread == thread
            && calls == self.calls.wrapping_add(1)
            && executed.saturating_sub(self.executed) <= POLL_GAP;
        self.count = if close {
            self.count.saturating_add(1)
        } else {
            1
        };
        self.thread = thread;
        self.executed = executed;
        self.calls = calls;
        self.count >= POLLS
    }
}

/// Until when the last flip of the primary surface is still to show, by
/// the clock's nanoseconds, while it is. On an S3 that is for as long as it
/// holds its buffer.
pub fn flip_pending(cpu: &mut Cpu) -> Option<u64> {
    if flips_as_s3(cpu) {
        return leaving(cpu).map(|(_, until)| until);
    }
    let at = state(cpu).display.flip_at;
    (at.div_ceil(1000) > cpu.bus.clock.now_micros()).then_some(at)
}

/// Until when a call that waits for the last flip waits, where that is to
/// show until `until`. S3's drivers find a flip done a frame after it was
/// made, or as a retrace ends that they have seen (`flip_refused`), which a
/// call that waits from before the retrace does. With none pending the wait
/// is for another card's swap or for the display (`picture_pending`).
pub fn flip_awaited(cpu: &mut Cpu, until: u64) -> u64 {
    if !flips_as_s3(cpu) {
        return until;
    }
    let Some((offset, end)) = leaving(cpu) else {
        return until;
    };
    let (timing, now) = timing(cpu);
    let next = timing.next_display(now);
    if timing.next_retrace(now) >= next {
        return until;
    }
    *state(cpu).display.leaving = (offset, end.min(next));
    until.min(next + crate::timer::PICTURE_TAKEN_NS)
}

/// A call was refused for the last flip. S3's drivers let a program that
/// asks over and over through as the retrace ends, and one that asks before
/// the retrace and next after it only a whole frame after the flip
/// (`fixtures/probe-flip-pending`, parts 11 and 12). So a call in the
/// retrace is what lets the flip be done as that ends. A program that asks
/// for the first time in it goes on sooner here than on the cards.
pub fn flip_refused(cpu: &mut Cpu) {
    if !flips_as_s3(cpu) {
        return;
    }
    let (timing, now) = timing(cpu);
    let (retrace, end) = (timing.next_retrace(now), timing.next_display(now));
    if retrace >= end
        && let Some((offset, until)) = leaving(cpu)
        // Not a flip made in this retrace: that is held for a whole frame.
        && until < retrace
    {
        *state(cpu).display.leaving = (offset, until.min(end));
    }
}

/// The Voodoo3's driver refused a flip to the buffer at `offset` of video
/// memory, with one still to show: from then on it holds that buffer, and
/// no longer the one that is still on the screen, unless that has
/// DDSCAPS_3DDEVICE (`fixtures/probe-flip-chains`).
pub fn flip_refused_to(cpu: &mut Cpu, offset: u32) {
    if let Some((_, until)) = leaving(cpu) {
        *state(cpu).display.leaving = (offset, until);
    }
}

/// When the display has taken its picture of the last flip of the primary
/// surface, by the clock's nanoseconds, while it hasn't: a few
/// microseconds after the flip shows. A flip that waits for the last one
/// waits until then, since it changes the screen at once and would take
/// the last one's picture away. No call fails for it: to the program, the
/// flip has shown.
pub fn picture_pending(cpu: &mut Cpu) -> Option<u64> {
    let taken = state(cpu).display.flip_at + crate::timer::PICTURE_TAKEN_NS;
    (taken.div_ceil(1000) > cpu.bus.clock.now_micros()).then_some(taken)
}

/// The primary surface flipped at the retrace: that shows from the next
/// frame, and takes the buffer at `offset` of video memory off the screen
/// when the next retrace begins. For a flip made during a retrace that is
/// the one after it on the Voodoo3, a whole frame later
/// (`fixtures/probe-flip-pending`). The ToadForce lets go of the buffer as
/// this retrace ends: no card like it was probed, and the longer wait
/// would cost a game a frame. On an S3 it is a frame at most
/// (`flip_awaited`). A flip that `copies` a buffer in system memory to the
/// screen is done when it returns, there and on the Voodoo3
/// (`fixtures/probe-flip-chains`).
pub fn flipped(cpu: &mut Cpu, offset: u32, copies: bool) {
    let (timing, now) = timing(cpu);
    let at = timing.next_display(now);
    let until = if copies && (flips_as_s3(cpu) || screen::is_card(cpu)) {
        0
    } else if flips_as_s3(cpu) {
        now + timing.frame_ns()
    } else if screen::is_card(cpu) {
        timing.next_retrace(now)
    } else {
        timing.next_retrace(now).min(at)
    };
    let display = &mut state(cpu).display;
    display.flip_at = at;
    *display.leaving = (offset, until);
    display.flip_polls = Default::default();
}

/// No flip is still to show: its picture is gone.
pub fn forget_flip(cpu: &mut Cpu) {
    let display = &mut state(cpu).display;
    display.flip_at = 0;
    *display.leaving = (0, 0);
}

/// The buffer that the last flip of the primary surface takes off the
/// screen, by its offset in video memory, and until when, by the clock's
/// nanoseconds, while it hasn't. On the Voodoo3, Lock goes through again
/// once the retrace has begun (`fixtures/probe-flip-pending`).
pub fn leaving(cpu: &mut Cpu) -> Option<(u32, u64)> {
    let (offset, until) = *state(cpu).display.leaving;
    (until.div_ceil(1000) > cpu.bus.clock.now_micros()).then_some((offset, until))
}

/// Until when the last flip of the primary surface is still to show for a
/// call that would be refused for it, by the clock's nanoseconds. On the
/// Voodoo3 it has shown once the retrace has begun, as for Lock
/// (`leaving`).
pub fn flip_unshown(cpu: &mut Cpu) -> Option<u64> {
    if screen::is_card(cpu) {
        return leaving(cpu).map(|(_, until)| until);
    }
    flip_pending(cpu)
}

/// Whether the display card's driver never refuses a flip at the retrace
/// of the chain whose front buffer is `front` while others are still to
/// show, whatever its flags, and finds them done in GetFlipStatus.
///
/// The Voodoo3's does so for a chain made with DDSCAPS_3DDEVICE at 16 bits,
/// and holds every surface in video memory while a flip is still to show
/// (`surface::held_by_flip`). It queues the flips: three in a row return at
/// once, and the fourth waits until the first has shown. For any other
/// chain, made without that cap or at 8 or 32 bits, it refuses the second
/// flip as the ViRGE's does (`fixtures/probe-flip-chains`). Here the queue
/// holds one, and the second waits: the display goes over to a flip's
/// buffer at once, so of two flips in a frame it would never show the
/// first. An attached back buffer's caps don't count.
///
/// The Banshee does as the Voodoo3 does, and the ToadForce, which stands
/// for GeForce-class cards, refuses no flip of any chain. Neither was
/// probed: that is a judgement, as the Voodoo3 is the nearest card that
/// was.
pub fn flips_always_wait(cpu: &Cpu, front: &Surface) -> bool {
    let queued = front.caps[0] & DDSCAPS_3DDEVICE != 0 && front.format.bits == 16;
    screen::is_toadforce(cpu) || screen::is_card(cpu) && queued
}

/// Whether flips go as S3's drivers have them. They hold the buffer that is
/// still on the screen from everything that writes to it, for a frame, and
/// make a flip with DDFLIP_NOVSYNC as any other. The Trio64's and the
/// ViRGE's were probed (`fixtures/probe-flip-pending`). On the other cards
/// that refuse a second flip, none of which was, nothing else waits.
pub fn flips_as_s3(cpu: &Cpu) -> bool {
    use crate::video::adapter::Adapter;
    matches!(*cpu.bus.vga.adapter, Adapter::S3 | Adapter::S3Virge)
}

/// The running thread polled for the pending flip of the primary
/// surface and found it still to show: whether it only polls
/// (`Polls::failed`).
pub fn flip_poll_failed(cpu: &mut Cpu) -> bool {
    let thread = crate::win32::user32::current_tid(cpu);
    let (executed, calls) = (cpu.executed, cpu.bus.win32.calls);
    state(cpu)
        .display
        .flip_polls
        .failed(thread, executed, calls)
}

/// Whether DirectDraw (or Glide) has the display: GDI draws on the
/// picture in its mode, or nowhere for Glide (`screen::gdi_mode`).
pub fn owns_display(cpu: &mut Cpu) -> bool {
    state(cpu).display.mode.0 != 0
}

/// Put the desktop on the screen if it isn't there yet, before a surface
/// takes video memory, also for a console program, whose DOS screen then
/// goes. On Windows the desktop has its mode before any program starts.
/// Here the first window that shows sets it, or what else brings the
/// desktop up (`paint::ensure_desktop`), and that clears the memory of a
/// VESA adapter with whatever a program has put there. Before it an S3's
/// frame buffer isn't enabled: reads give FFh and writes go nowhere.
pub fn ensure_mode(cpu: &mut Cpu) {
    if !owns_display(cpu) {
        crate::win32::user32::paint::ensure_desktop(cpu);
    }
}

/// Whether a running program but `ending` (0 for none) has a surface in
/// video memory, the primary one included, which is lost without a word
/// to the program if the display goes to text mode and back.
pub fn holds_surfaces(cpu: &Cpu, ending: u32) -> bool {
    let win32 = &cpu.bus.win32;
    let runs = |pid: u32| pid != ending && win32.processes.iter().any(|p| p.id == pid);
    win32.ddraw.objects.iter().flatten().any(|o| {
        (o.surface.as_ref()).is_some_and(|s| s.memory == MEM_VIDEO && !s.lost.get()) && runs(o.pid)
    })
}

/// The mode DirectDraw set, which is the screen's (USER32's
/// `sysparams::display_mode`): width, height and bits a pixel. None
/// while the display is the desktop's, or Glide's.
pub fn screen_mode(cpu: &Cpu) -> Option<(u32, u32, u32)> {
    let display = &cpu.bus.win32.ddraw.display;
    let own = display.mode_owner != GLIDE && !raw_vga_has_display(display.mode_owner);
    (display.mode.0 != 0 && own).then_some(display.mode)
}

/// The modes DirectDraw offers, as width, height and bits a pixel,
/// using the display driver's list.
pub fn modes(cpu: &Cpu) -> Vec<(u32, u32, u32)> {
    screen::modes_at_sizes(cpu, &screen::SIZES)
}

/// The display's mode as programs see it: width, height, bits a pixel
/// and bytes a line. The desktop's when DirectDraw hasn't set one.
pub fn current(cpu: &mut Cpu) -> (u32, u32, u32, u32) {
    let (w, h, bpp) = state(cpu).display.mode;
    if w != 0 && state(cpu).display.mode_owner != VDD {
        let pitch = screen::mode(cpu).map_or(w * bpp / 8, |m| m.pitch);
        return (w, h, bpp, pitch);
    }
    let d = screen::desktop(cpu);
    (d.width, d.height, d.bpp, d.pitch)
}

/// The bytes of video memory the picture on the screen takes.
fn screen_len(cpu: &mut Cpu) -> u32 {
    let (_, h, _, pitch) = current(cpu);
    pitch * h
}

/// Set the mode `w` x `h` x `bpp` for the DirectDraw object `owner`.
/// The surfaces in video memory are lost. A mode set while Glide has the
/// display ends Glide's, as `give_back` does, and exclusive mode resumes
/// as there (`resume_exclusive`).
pub fn set_mode(cpu: &mut Cpu, owner: u32, w: u32, h: u32, bpp: u32) -> u32 {
    let from_glide = glide_has_display(cpu);
    let from_another = screen_mode(cpu).is_none();
    if !modes(cpu).contains(&(w, h, bpp)) || set(cpu, owner, w, h, bpp, 60).is_none() {
        return DDERR_INVALIDMODE;
    }
    if from_glide {
        resume_exclusive(cpu);
    }
    // With an S3 ViRGE's driver on Windows 98 SE, a minimized game that
    // comes back has its mode again, with the palette of its primary
    // surface in the DAC before it calls anything
    // (fixtures/probe-ddraw-exclusive-palette). Here, as with 3dfx's
    // driver, it finds the desktop's mode (#4204) and has to set its
    // own, so the palette goes there now: Restore doesn't show it. Two
    // more cases take this path. After RestoreDisplayMode on a
    // high-colour desktop Windows 98 SE has the system palette until the
    // game sets its own. After Glide it hasn't been probed, and the DAC
    // gets what `give_back` shows then. A raw VGA mode, not probed
    // either, ends exclusive mode (`take_raw_vga`), so the system palette
    // stays unless the program took exclusive mode again.
    if from_another && bpp == 8 && state(cpu).display.exclusive == owner {
        super::directdraw::show_primary_palette(cpu, owner);
    }
    DD_OK
}

/// Set the mode for `owner`, any the adapter has: the surfaces in video
/// memory are lost, and the mouse moves over the picture. Unless it is
/// Glide's, the screen takes the mode's size (`display_changed`).
fn set(cpu: &mut Cpu, owner: u32, w: u32, h: u32, bpp: u32, hz: u32) -> Option<Mode> {
    let old = display_mode(cpu);
    // Whether the mode is on the screen, and not the text screen or a
    // picture that DirectDraw's or the desktop's palette isn't for.
    let on = screen_mode(cpu).is_some() || !owns_display(cpu) && cpu.bus.win32.user.desktop;
    let colors = (on && old.2 == 8 && bpp == 8).then(|| screen::colors(cpu));
    // Before the mode set, which clears the new picture's part of video
    // memory. If the adapter has no such mode, the textures stay in
    // system memory, where they work as well.
    super::surface::video_memory_to_change(cpu);
    let mode = screen::set_mode_at(cpu, w, h, bpp, hz)?;
    super::surface::video_memory_lost(cpu);
    let display = &mut state(cpu).display;
    display.blocks.clear();
    display.mode = (w, h, bpp);
    display.mode_owner = owner;
    *display.vdd_tid = 0;
    *display.dispdib_depth = 0;
    // From one mode of 256 colours to another, the DAC keeps its colours.
    // Windows writes those that DirectDraw or GDI put there last again,
    // so it replaces any that the program wrote through the ports. From a
    // mode of more colours the DAC gets the system palette, even if the
    // primary surface has a palette still. So it is on Windows 98 SE with
    // an S3 ViRGE's driver (fixtures/probe-ddraw-exclusive-palette).
    if let Some(colors) = colors {
        screen::set_colors(cpu, 0, &colors);
    } else if owner != GLIDE {
        crate::win32::gdi32::palette::show_system_palette(cpu);
    }
    display_changed(cpu, old);
    // A mode DirectDraw changed has every window to paint again, with
    // its frame and an erase, as Windows 98 SE gives them
    // (tests/win32/data/win98-ddraw-erase-order.c); setting the mode the
    // screen has gives nothing to paint. Glide's picture isn't GDI's.
    if owner != GLIDE && display_mode(cpu) != old {
        crate::win32::user32::paint::redraw_screen(cpu);
    }
    // After `display_changed`, which keeps the mouse on the screen as
    // Windows sees it: a mode Glide set can be larger.
    let mouse = &mut cpu.bus.mouse;
    (mouse.min_x, mouse.max_x, mouse.min_y, mouse.max_y) = (0, w as i32 - 1, 0, h as i32 - 1);
    Some(mode)
}

/// A DOS program that had the screen ended (dosvm.rs). A mode that
/// DirectDraw set and that is still the display's, as its program
/// hasn't taken the deactivation that the DOS program's start gave it
/// yet (`user32::input::dos_program_starts`), gives way to the desktop's,
/// with its surfaces in video memory lost (`restore`): on Windows 98 SE
/// the DOS program's window took the screen from it in the desktop's mode
/// (fixtures/probe-dos-child-suspended, `dosscr.c`). The VGA's own modes
/// (`raw_vga_has_display`) stay as they are. Glide's mode is set again,
/// as what Windows 98 SE does with it hasn't been probed (#4218).
pub fn after_dos_program(cpu: &mut Cpu) {
    let owner = state(cpu).display.mode_owner;
    if owner == GLIDE {
        crate::win32::glide::hw::display_again(cpu);
    } else if owns_display(cpu) && !raw_vga_has_display(owner) {
        restore(cpu);
    }
}

/// The desktop's mode changed (ChangeDisplaySettings): unless
/// DirectDraw has the display, the surfaces in video memory are lost,
/// as the desktop's picture may now cover them.
pub fn desktop_changed(cpu: &mut Cpu) {
    if owns_display(cpu) {
        return;
    }
    super::surface::video_memory_to_change(cpu);
    super::surface::video_memory_lost(cpu);
    state(cpu).display.blocks.clear();
}

/// Take the display for Glide on a Banshee or Voodoo3: the mode `w` x
/// `h` x `bpp` (any the adapter has) at `hz` is set and its picture is
/// at the start of video memory, which is Glide's until `give_back`. A
/// mode DirectDraw set ends, and its surfaces in video memory are lost;
/// GDI draws nowhere. The object in exclusive mode leaves it, and has it
/// again when Glide's display ends (`resume_exclusive`), unless another
/// object takes exclusive mode meanwhile. None if the adapter has no
/// such mode, and nothing changes then.
pub fn take(cpu: &mut Cpu, w: u32, h: u32, bpp: u32, hz: u32) -> Option<Mode> {
    let mode = set(cpu, GLIDE, w, h, bpp, hz)?;
    state(cpu).display.exclusive = 0;
    Some(mode)
}

/// Take the display for DISPDIB (`user32::dispdib`), which puts the
/// VGA in its 320-pixel mode of `h` lines itself: the mode DirectDraw
/// or Glide set ends, the surfaces in video memory are lost, and GDI
/// draws nowhere until `restore`. Windows' screen is the desktop's, as
/// DISPDIB's mode is the VGA's and not the display driver's. So it
/// keeps its size, and programs get no WM_DISPLAYCHANGE, unless
/// DirectDraw had set a mode: then it takes the desktop's size again
/// and the windows are told (`display_changed`), as `restore` expects
/// that size at the end.
pub fn take_vga(cpu: &mut Cpu, w: u32, h: u32) {
    take_raw_vga(cpu, (w, h, 8), DISPDIB, 0);
}

/// The Win16 task `tid` takes the VGA through DISPDIB's DisplayDib (the
/// raw form, with no bitmap): the 320-pixel mode of `height` lines, set
/// as for DisplayDibWindow. A begin while the task has it already only
/// counts one more end to wait for, and keeps the mode.
pub(crate) fn begin_win16_dispdib(cpu: &mut Cpu, height: u32, tid: u32) {
    if win16_dispdib_owner(cpu) == Some(tid) {
        let depth = &mut state(cpu).display.dispdib_depth;
        **depth = depth.saturating_add(1);
        return;
    }
    take_raw_vga(cpu, (320, height, 8), DISPDIB16, tid);
    *state(cpu).display.dispdib_depth = 1;
    crate::win32::user32::dispdib::set_vga_mode(cpu, height);
}

/// Match an end to a begin from the task that owns the Win16 DISPDIB
/// session. Its final end gives the screen back to the desktop.
pub(crate) fn end_win16_dispdib(cpu: &mut Cpu, tid: u32) {
    if win16_dispdib_owner(cpu) != Some(tid) {
        return;
    }
    let depth = &mut state(cpu).display.dispdib_depth;
    **depth = depth.saturating_sub(1);
    if **depth == 0 {
        restore(cpu);
    }
}

/// The thread of the Win16 task that has the VGA through DISPDIB's
/// 16-bit entry points (`begin_win16_dispdib`), if one has it.
pub(crate) fn win16_dispdib_owner(cpu: &Cpu) -> Option<u32> {
    let display = &cpu.bus.win32.ddraw.display;
    (display.mode_owner == DISPDIB16).then_some(*display.vdd_tid)
}

fn take_raw_vga(cpu: &mut Cpu, mode: (u32, u32, u32), owner: u32, tid: u32) {
    let old = display_mode(cpu);
    super::surface::video_memory_to_change(cpu);
    super::surface::video_memory_lost(cpu);
    let display = &mut state(cpu).display;
    display.blocks.clear();
    display.mode = mode;
    display.mode_owner = owner;
    *display.vdd_tid = tid;
    *display.dispdib_depth = 0;
    display.exclusive = 0;
    display_changed(cpu, old);
}

/// The VDD hands the display to the Win16 task. Unlike DISPDIB, the
/// program will set its own graphics mode, and GDI must not paint
/// while it does that.
pub fn take_vdd(cpu: &mut Cpu, tid: u32) {
    take_raw_vga(cpu, (640, 400, 8), VDD, tid);
    screen::set_text_mode(cpu);
}

/// A Win16 task that still owns the raw display has ended.
pub fn end_win16_vga(cpu: &mut Cpu, tid: u32) {
    let display = &cpu.bus.win32.ddraw.display;
    if matches!(display.mode_owner, VDD | DISPDIB16) && *display.vdd_tid == tid {
        restore(cpu);
    }
}

/// Whether Windows' display driver is displaced by raw VGA access.
pub fn raw_vga_has_display(owner: u32) -> bool {
    matches!(owner, DISPDIB | VDD | DISPDIB16)
}

/// Whether DISPDIB has the display (`take_vga`).
pub fn vga_taken(cpu: &mut Cpu) -> bool {
    state(cpu).display.mode_owner == DISPDIB
}

/// Whether the display is the one Glide took (`take`), which a mode
/// DirectDraw sets ends as well as `give_back`.
pub fn glide_has_display(cpu: &mut Cpu) -> bool {
    state(cpu).display.mode_owner == GLIDE
}

/// Give back the display Glide took, as grSstControl and grSstWinClose
/// do. The DirectDraw object whose cooperative level is still exclusive
/// and full-screen has exclusive mode again (`resume_exclusive`), and
/// the display its primary surface's mode, the one that object set,
/// with the primary's palette in the DAC: its primary is lost, as
/// Glide's mode took the video memory, and Restore can bring it back.
/// The display is the desktop's mode again, repainted, or text mode
/// when there is no desktop, without such an object or primary, when
/// the primary has the desktop's mode (Restore finds that too), when
/// the object's window has given the screen to another program's
/// (`directdraw::app_step` keeps the desktop's mode then), or when the
/// mode's picture would cover Glide's textures.
///
/// On a real Banshee or Voodoo3 a program never gets here with both
/// open: 3dfx's Glide 2 takes exclusive mode on the program's window
/// through a DirectDraw object of its own, so the program's own
/// exclusive mode fails while Glide is open, and grSstWinOpen fails
/// while the program has it (fixtures/probe-glide-control-ddraw).
/// rust-dos lets both have the display and moves it between them as the
/// program asks. Apache Longbow deactivates Glide at a mission's end and
/// restores its 8-bit menus' primary without setting their mode again
/// (#3765).
pub fn give_back(cpu: &mut Cpu) {
    if !glide_has_display(cpu) {
        return;
    }
    let id = match state(cpu).display.exclusive {
        0 => resumable(cpu),
        id => id,
    };
    // Glide's textures on the card start above both the desktop's
    // picture and Glide's own (`glide::hw::banshee_floor`, #441), so a
    // mode whose picture is larger can't come back over them. Glide's
    // picture is the display's now.
    let d = screen::desktop(cpu);
    let room = screen_len(cpu).max(d.pitch * d.height);
    let fits = |&(w, h, bpp): &(u32, u32, u32)| w * h * bpp.div_ceil(8) <= room;
    let desktop = (d.width, d.height, d.bpp);
    let away = super::directdraw::ddraw(cpu, id).is_some_and(|o| *o.deactivated);
    let primary = primary_of(cpu, id).filter(|&(mode, _)| {
        !away && mode != desktop && fits(&mode) && modes(cpu).contains(&mode)
    });
    let set_again = primary.is_some_and(|((w, h, bpp), _)| set(cpu, id, w, h, bpp, 60).is_some());
    if !set_again {
        restore(cpu);
    }
    resume_exclusive(cpu);
    // Back in exclusive mode in its own mode, the primary's palette is
    // the DAC's again, as SetCooperativeLevel and the window's return
    // to the screen (`directdraw::app_step`) put it there.
    if let Some((_, palette)) = primary.filter(|&(_, p)| set_again && p != 0) {
        super::palette::show(cpu, palette);
    }
}

/// The mode of the primary surface of the DirectDraw object `id`, the
/// one the display had when the object made it (width, height and bits
/// a pixel), and the interface of its palette, 0 if none. None for no
/// object (0), or one without a primary.
fn primary_of(cpu: &mut Cpu, id: u32) -> Option<((u32, u32, u32), u32)> {
    if id == 0 {
        return None;
    }
    let state = state(cpu);
    let primary =
        state.ids(|o| o.owner == id && o.surface.as_ref().is_some_and(|s| s.is_primary()));
    let s = state.surface(*primary.first()?)?;
    Some(((s.width, s.height, s.format.bits), s.palette))
}

/// The DirectDraw object `id` has the screen again after a DOS program or
/// another program's window took it: the mode it set is set again, with
/// its primary surface's palette, as Windows 98 SE's DirectDraw does when
/// the window is restored (fixtures/probe-dos-child-suspended,
/// `dosscr.c`, and fixtures/probe-ddraw-deactivate). Nothing changes for
/// an object that set none, or that has set one meanwhile.
pub fn own_mode_again(cpu: &mut Cpu, id: u32) {
    let mode = super::directdraw::ddraw(cpu, id).map_or((0, 0, 0), |d| *d.own_mode);
    let (w, h, bpp) = mode;
    if w == 0 || state(cpu).display.mode_owner == id && display_mode(cpu) == mode {
        return;
    }
    let palette = primary_of(cpu, id).map_or(0, |(_, p)| p);
    if set(cpu, id, w, h, bpp, 60).is_some() && palette != 0 {
        super::palette::show(cpu, palette);
    }
}

/// After Glide had the display (`take`), the display's DirectDraw object
/// whose cooperative level is still exclusive and full-screen has
/// exclusive mode again, unless another object took it meanwhile. The
/// program never left exclusive mode: Glide only had the screen for a
/// while. Test Drive 4 sets exclusive mode, opens Glide, and after
/// grSstControl gives the display back sets an 8-bit mode and a palette
/// through that object. The palette's colours then go in the DAC, as in
/// exclusive mode, and not through GDI's system palette (#3325).
fn resume_exclusive(cpu: &mut Cpu) {
    if state(cpu).display.exclusive == 0 {
        let id = resumable(cpu);
        state(cpu).display.exclusive = id;
    }
}

/// The display's DirectDraw object that has exclusive mode again when
/// Glide's display ends (`resume_exclusive`): the only one whose
/// cooperative level is exclusive and full-screen, or 0.
fn resumable(cpu: &mut Cpu) -> u32 {
    use super::directdraw::{DDSCL_EXCLUSIVE, DDSCL_FULLSCREEN};
    const FULL: u32 = DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN;
    let ids = state(cpu).ids(|o| {
        o.ddraw
            .as_ref()
            .is_some_and(|d| !d.card && d.level & FULL == FULL)
    });
    match ids[..] {
        [id] => id,
        _ => 0,
    }
}

/// The display's DirectDraw object in exclusive mode, 0 if none. While
/// Glide has the display, that is the one that has it again when
/// Glide's display ends (`resume_exclusive`), so that no other object
/// sets a mode meanwhile, as none could while it had exclusive mode.
pub fn exclusive_owner(cpu: &mut Cpu) -> u32 {
    let exclusive = state(cpu).display.exclusive;
    if exclusive != 0 || !glide_has_display(cpu) {
        return exclusive;
    }
    resumable(cpu)
}

/// Give the screen back to the desktop, if DirectDraw has it. No
/// object's mode was changed by another one's any more then
/// (TestCooperativeLevel).
pub fn restore(cpu: &mut Cpu) {
    if !owns_display(cpu) {
        return;
    }
    let old = display_mode(cpu);
    super::surface::video_memory_to_change(cpu);
    super::surface::video_memory_lost(cpu);
    let display = &mut state(cpu).display;
    display.blocks.clear();
    display.mode = (0, 0, 0);
    display.mode_owner = 0;
    *display.vdd_tid = 0;
    *display.dispdib_depth = 0;
    super::directdraw::modes_restored(cpu);
    // The desktop window takes the screen's size before it is painted.
    display_changed(cpu, old);
    restore_screen(cpu);
}

/// The screen as it is without DirectDraw: the desktop, or text mode.
fn restore_screen(cpu: &mut Cpu) {
    if cpu.bus.win32.user.desktop {
        crate::win32::user32::paint::restore_desktop(cpu);
    } else {
        screen::set_text_mode(cpu);
        // The desktop may wait for the display
        // (`win32::show_desktop_for`).
        cpu.bus.reschedule_timers();
    }
}

/// Take a block of `len` bytes of video memory: its offset, or the
/// error.
pub fn alloc(cpu: &mut Cpu, len: u32) -> Result<u32, u32> {
    alloc_avoiding(cpu, len, &[])
}

/// `alloc`, with the ranges `avoid` (start and end) kept out of the
/// block as well as the blocks taken.
fn alloc_avoiding(cpu: &mut Cpu, len: u32, avoid: &[(u32, u32)]) -> Result<u32, u32> {
    let floor = screen_len(cpu).next_multiple_of(ALIGN);
    let len = len.max(1).next_multiple_of(ALIGN);
    let size = screen::memory_size(cpu) as u64;
    let display = &mut state(cpu).display;
    let taken = if avoid.is_empty() {
        std::borrow::Cow::Borrowed(&display.blocks[..])
    } else {
        let mut taken = display.blocks.clone();
        taken.extend(avoid.iter().map(|&(start, end)| (start, end - start)));
        taken.sort_unstable();
        std::borrow::Cow::Owned(taken)
    };
    let mut at = floor;
    for &(start, len_taken) in taken.iter() {
        if start >= at && start - at >= len {
            break;
        }
        at = at.max((start + len_taken).next_multiple_of(ALIGN));
    }
    if at as u64 + len as u64 > size {
        return Err(DDERR_OUTOFVIDEOMEMORY);
    }
    let index = display.blocks.partition_point(|&(start, _)| start < at);
    display.blocks.insert(index, (at, len));
    Ok(at)
}

/// Take all the video memory above the picture, up to its end, as a
/// block, with no other block there (`take` emptied the list).
pub fn alloc_rest(cpu: &mut Cpu) -> Result<u32, u32> {
    let floor = screen_len(cpu).next_multiple_of(ALIGN);
    alloc(cpu, screen::memory_size(cpu) - floor)
}

/// Take a block of `len` bytes of video memory that no command a
/// ToadForce has queued reads or draws, for a driver to write past the
/// queue (`screen::write_taken`): a block given back while the commands
/// were queued stays out of it. Its offset, or the error.
pub fn alloc_past_queue(cpu: &mut Cpu, len: u32) -> Result<u32, u32> {
    let retired = cpu.bus.toadforce_retired().to_vec();
    alloc_avoiding(cpu, len, &retired).or_else(|_| {
        // The retired blocks are free again once the queue has run.
        cpu.bus.toadforce_flush();
        alloc(cpu, len)
    })
}

/// Give back the block at `offset`. A ToadForce's queued commands may
/// still read or draw there, so it stays out of `alloc_past_queue`
/// until they have run.
pub fn free(cpu: &mut Cpu, offset: u32) {
    let blocks = &mut state(cpu).display.blocks;
    if let Some(i) = blocks.iter().position(|&(start, _)| start == offset) {
        let (start, len) = blocks.remove(i);
        cpu.bus.toadforce_retire(start, len);
    }
}

/// The free bytes of video memory right after the block at `offset`, up
/// to the next block or the end of video memory: None if no block
/// starts there.
pub fn room_after(cpu: &mut Cpu, offset: u32) -> Option<u32> {
    let size = screen::memory_size(cpu);
    let blocks = &state(cpu).display.blocks;
    let i = blocks.iter().position(|&(start, _)| start == offset)?;
    let end = blocks.get(i + 1).map_or(size, |&(start, _)| start);
    Some(end.saturating_sub(offset + blocks[i].1))
}

/// Make the block at `offset` `len` bytes long where it is, if the
/// memory after it has room (`room_after`): whether it did. The end a
/// shorter block gives back stays out of `alloc_past_queue` until a
/// ToadForce's queued commands have run, as a block `free` gives back
/// does.
pub fn resize(cpu: &mut Cpu, offset: u32, len: u32) -> bool {
    let len = len.max(1).next_multiple_of(ALIGN);
    let Some(room) = room_after(cpu, offset) else {
        return false;
    };
    let blocks = &mut state(cpu).display.blocks;
    let Some(block) = blocks.iter_mut().find(|b| b.0 == offset) else {
        return false;
    };
    let old = block.1;
    if len > old + room {
        return false;
    }
    block.1 = len;
    if len < old {
        cpu.bus.toadforce_retire(offset + len, old - len);
    }
    true
}

/// Video memory for surfaces, and how much of it is free.
pub fn video_memory(cpu: &mut Cpu) -> (u32, u32) {
    let total = screen::memory_size(cpu) - screen_len(cpu);
    let used: u32 = state(cpu).display.blocks.iter().map(|b| b.1).sum();
    (total, total.saturating_sub(used))
}

/// Where the running process sees video memory, mapped there if it
/// isn't yet: None when its address space has no room.
pub fn view(cpu: &mut Cpu) -> Option<u32> {
    let pid = current_pid(cpu);
    if let Some(&(_, at)) = state(cpu).display.views.iter().find(|v| v.0 == pid) {
        return Some(at);
    }
    screen::linear_memory(cpu);
    let lfb = screen::physical_base(cpu);
    let len = screen::memory_size(cpu);
    let at = crate::win32::with_process(cpu, |p, bus| {
        let reserve = |p: &mut crate::win32::Process, at| {
            p.memory
                .reserve_region(at, len, SHARED, SYSTEM, PAGE_READWRITE, MEM_MAPPED)
        };
        let at = reserve(p, Some(VIEW_AT)).or_else(|| reserve(p, None))?;
        for page in 0..len / PAGE {
            let offset = page * PAGE;
            p.memory
                .map(bus, at + offset, lfb + offset, WRITABLE | USER)?;
        }
        Some(at)
    })?;
    cpu.tlb.flush();
    state(cpu).display.views.push((pid, at));
    Some(at)
}

/// The DirectDraw object `id` leaves exclusive mode, if it has it. With
/// `restore_mode`, a mode it set is given back, as RestoreDisplayMode
/// does. GDI has the screen again: in a mode that stays, on a palette
/// device, its system palette goes back in the DAC in place of the
/// program's, as DirectDraw on Windows 95 and 98 has GDI put it there
/// (with SetSystemPaletteUse), and every window is painted again in
/// those colours. In a mode with more colours nothing is painted: on
/// Windows 98 SE the windows have nothing to paint after
/// SetCooperativeLevel with DDSCL_NORMAL
/// (tests/win32/data/win98-ddraw-erase-order.c).
pub fn leave_exclusive(cpu: &mut Cpu, id: u32, restore_mode: bool) {
    let display = &mut state(cpu).display;
    if id == 0 || display.exclusive != id {
        return;
    }
    display.exclusive = 0;
    // A mode that stays on the screen is still the object's, but one that
    // went with its window isn't set again after exclusive mode.
    if let Some(d) = super::directdraw::ddraw(cpu, id)
        && (restore_mode || *d.deactivated)
    {
        *d.own_mode = (0, 0, 0);
    }
    if restore_mode && state(cpu).display.mode_owner == id {
        restore(cpu);
        return;
    }
    if crate::win32::gdi32::palette::palette_device(cpu) {
        crate::win32::gdi32::palette::show_system_palette(cpu);
        crate::win32::user32::paint::redraw_screen(cpu);
    }
}

/// The DirectDraw object `id` goes: what it had of the display goes
/// with it, the mode it set too.
pub fn object_gone(cpu: &mut Cpu, id: u32) {
    leave_exclusive(cpu, id, true);
    if state(cpu).display.mode_owner == id {
        restore(cpu);
    }
}

/// A process ended. Its memory, and its view of video memory with it, is
/// gone already; a mode its objects set is given back.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    state(cpu).display.views.retain(|v| v.0 != pid);
    let owners: Vec<u32> = {
        let s = state(cpu);
        [s.display.mode_owner, s.display.exclusive]
            .into_iter()
            .filter(|&id| s.object(id).is_some_and(|o| o.pid == pid))
            .collect()
    };
    for id in owners {
        object_gone(cpu, id);
    }
}

/// The display's timing now: the frame's lines and the time in it.
pub fn timing(cpu: &mut Cpu) -> (crate::video::crt::CrtTiming, u64) {
    let now = cpu.bus.clock.now_ns();
    (screen::timing(cpu), now)
}

/// Show the picture at `offset` of video memory, from the next frame.
pub fn show(cpu: &mut Cpu, offset: u32) {
    screen::show(cpu, offset);
}

crate::state_fields!(Display {
    mode,
    mode_owner,
    exclusive,
    blocks,
    views,
    flip_at,
    leaving,
    flip_polls,
    vdd_tid,
    dispdib_depth
});

crate::state_fields!(Polls {
    thread,
    executed,
    calls,
    count
});

#[cfg(test)]
#[path = "glide_exclusive_tests.rs"]
mod glide_exclusive_tests;

#[cfg(test)]
#[test]
fn win16_dispdib_keeps_the_first_mode_until_its_last_end() {
    let mut cpu = Cpu::new(crate::test_dir::path("win16-dispdib-nesting"));
    begin_win16_dispdib(&mut cpu, 240, 1);
    begin_win16_dispdib(&mut cpu, 200, 1);
    end_win16_dispdib(&mut cpu, 2);
    end_win16_dispdib(&mut cpu, 1);
    assert_eq!(state(&mut cpu).display.mode, (320, 240, 8));
    end_win16_dispdib(&mut cpu, 1);
    assert_eq!(win16_dispdib_owner(&cpu), None);

    begin_win16_dispdib(&mut cpu, 240, 1);
    begin_win16_dispdib(&mut cpu, 240, 1);
    end_win16_vga(&mut cpu, 1);
    assert_eq!(win16_dispdib_owner(&cpu), None);
}
