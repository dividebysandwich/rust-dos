//! The DirectDraw object: DirectDrawCreate(Ex) and CoCreateInstance make
//! it, and IDirectDraw, 2, 4 and 7 are its interfaces. It holds the
//! cooperative level the program set; the display's mode and exclusive
//! mode are the system's (`display.rs`). Its methods that make surfaces,
//! palettes and clippers are in their modules.

use super::com::{self, CLASS_E_NOAGGREGATION, Guid};
use super::{
    DD_OK, DDERR_ALREADYINITIALIZED, DDERR_EXCLUSIVEMODEALREADYSET, DDERR_HWNDALREADYSET,
    DDERR_INVALIDDIRECTDRAWGUID, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS, DDERR_NOEXCLUSIVEMODE,
    DDERR_NOFOCUSWINDOW, DDERR_NOHWND, DDERR_NOTINITIALIZED, DDERR_UNSUPPORTED,
    DDERR_VERTICALBLANKINPROGRESS, DDERR_WRONGMODE, IID_DD7, Object, V_DD1, V_DD7, display, state,
    surface, voodoo,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::task::{self, Next, Task};
use crate::win32::thread::{self, Wait};
use crate::win32::user32;

/// What the DirectDraw object has of its own.
#[derive(Clone, Debug, Default)]
pub struct DirectDraw {
    /// Made by CoCreateInstance, it needs Initialize first.
    pub initialized: bool,
    /// The cooperative level's flags, 0 until one is set, and its window
    /// and focus window.
    pub level: u32,
    pub hwnd: u32,
    pub focus: u32,
    /// The mode the program set and found after a mode change of
    /// another object's: whether TestCooperativeLevel says so.
    pub mode_changed: bool,
    /// The 3dfx device's (`voodoo.rs`), whose display is the add-on
    /// card.
    pub card: bool,
    /// The window procedure of the window of exclusive mode, `hwnd`,
    /// while DirectDraw's own (`window_proc`) is in front of it; else 0.
    pub proc: u32,
    /// A cooperative level was set through IDirectDraw, the first
    /// interface: from then on the end of exclusive mode leaves the mode
    /// as it is (`display::leave_exclusive`), as Wine's DDRAW_SCL_DDRAW1.
    pub level_v1: bool,
    /// The window of exclusive mode gave the activation to another
    /// program's: the display went back to the desktop's mode and the
    /// window was minimized unless the level has DDSCL_NOWINDOWCHANGES
    /// (`WINDOW_DEACTIVATE`), until the window is active and not
    /// minimized again. Restore fails with DDERR_WRONGMODE meanwhile, and
    /// the primary surface's palette stays out of the DAC.
    pub deactivated: Since<{ super::DEACTIVATED_SAVED }, bool>,
    /// The mode its SetDisplayMode set, until RestoreDisplayMode or
    /// `display::leave_exclusive` gives it back; (0, 0, 0) for none.
    /// It is kept while the window is away, and set again when the window
    /// comes back (`WINDOW_REACTIVATE`).
    pub own_mode: Since<{ super::OWN_MODE_SAVED }, (u32, u32, u32)>,
}

pub const DDSCL_FULLSCREEN: u32 = 0x1;
pub const DDSCL_NOWINDOWCHANGES: u32 = 0x4;
pub const DDSCL_NORMAL: u32 = 0x8;
pub const DDSCL_EXCLUSIVE: u32 = 0x10;
const DDSCL_SETFOCUSWINDOW: u32 = 0x80;
const DDSCL_SETDEVICEWINDOW: u32 = 0x100;
const DDSCL_CREATEDEVICEWINDOW: u32 = 0x200;

/// The DirectDraw object `this` is an interface of, and that interface's
/// vtable: an error if it is none or hasn't been initialized.
pub fn ddraw_of(cpu: &mut Cpu, this: u32) -> Result<(usize, u32), u32> {
    let (vtable, id) = super::this(cpu, this).ok_or(DDERR_INVALIDOBJECT)?;
    let d = state(cpu)
        .object(id)
        .and_then(|o| o.ddraw.as_ref())
        .ok_or(DDERR_INVALIDOBJECT)?;
    if !d.initialized {
        return Err(DDERR_NOTINITIALIZED);
    }
    Ok((vtable, id))
}

pub fn ddraw(cpu: &mut Cpu, id: u32) -> Option<&mut DirectDraw> {
    state(cpu).object_mut(id)?.ddraw.as_mut()
}

/// A device GUID's pointer: NULL, or DDCREATE_HARDWAREONLY or
/// DDCREATE_EMULATIONONLY, is the display, and so is GUID_NULL, which
/// programs that keep the GUID DirectDrawEnumerate gave in a structure
/// pass for the display's NULL (Incoming does); the 3dfx device's GUID
/// is the add-on card, if the machine has one. Whether it is the card.
fn check_device(cpu: &mut Cpu, guid: u32) -> Result<bool, u32> {
    if guid <= 2 {
        return Ok(false);
    }
    match Guid::read(cpu, guid) {
        Some(g) if g == Guid::default() => Ok(false),
        Some(g) if voodoo::is_device(cpu, &g) => Ok(true),
        Some(_) => Err(DDERR_INVALIDDIRECTDRAWGUID),
        None => Err(DDERR_INVALIDPARAMS),
    }
}

/// Whether the DirectDraw object `id` is the 3dfx device's.
pub fn is_card(cpu: &mut Cpu, id: u32) -> bool {
    ddraw(cpu, id).is_some_and(|d| d.card)
}

/// The object in exclusive mode on the display or on the card.
fn exclusive_of(cpu: &mut Cpu, card: bool) -> u32 {
    let s = state(cpu);
    if card {
        s.card.exclusive
    } else {
        s.display.exclusive
    }
}

/// A new DirectDraw object, of the card's device if `card`.
pub fn new_ddraw(cpu: &mut Cpu, initialized: bool, card: bool) -> u32 {
    super::add_object(
        cpu,
        Object {
            ddraw: Some(DirectDraw {
                initialized,
                card,
                ..DirectDraw::default()
            }),
            ..Object::default()
        },
    )
}

/// DirectDrawCreate(guid, out, outer).
pub fn direct_draw_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [guid, out, outer] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if outer != 0 {
        return Some(CLASS_E_NOAGGREGATION);
    }
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let card = hr!(check_device(cpu, guid));
    let id = new_ddraw(cpu, true, card);
    Some(super::give(cpu, id, V_DD1, out))
}

/// DirectDrawCreateEx(guid, out, iid, outer): only IDirectDraw7.
pub fn direct_draw_create_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [guid, out, iid, outer] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    if outer != 0 {
        return Some(CLASS_E_NOAGGREGATION);
    }
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if Guid::read(cpu, iid) != Some(IID_DD7) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let card = hr!(check_device(cpu, guid));
    let id = new_ddraw(cpu, true, card);
    Some(super::give(cpu, id, V_DD7, out))
}

/// CoCreateInstance's DirectDraw: one that needs Initialize.
pub fn create_instance(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    let Some(vtable) = super::vtable_for(V_DD1, iid) else {
        com::write_out(cpu, out, 0);
        return com::E_NOINTERFACE;
    };
    let id = new_ddraw(cpu, false, false);
    let hr = super::give(cpu, id, vtable, out);
    if hr != DD_OK {
        super::destroy(cpu, id);
    }
    hr
}

/// Initialize(this, guid).
pub fn initialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, id)) = super::this(cpu, args[0]) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let card = hr!(check_device(cpu, args[1]));
    let Some(d) = ddraw(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    if d.initialized {
        return Some(DDERR_ALREADYINITIALIZED);
    }
    d.initialized = true;
    d.card = card;
    Some(DD_OK)
}

/// The DirectDraw object `id` goes: the display it had is given back,
/// and what it made is left without it. Its surfaces lose their memory.
pub fn destroyed(cpu: &mut Cpu, id: u32) {
    let device = made_device_window(cpu, id);
    subclass(cpu, id, 0);
    if let Some(device) = device {
        free_device_window(cpu, device);
    }
    display::object_gone(cpu, id);
    voodoo::object_gone(cpu, id);
    let made = state(cpu).ids(|o| o.owner == id);
    for object in made {
        surface::orphan(cpu, object);
        if let Some(o) = state(cpu).object_mut(object) {
            o.owner = 0;
        }
    }
}

/// Methods the display doesn't have.
pub fn unsupported(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DDERR_UNSUPPORTED)
}

/// Compact(this).
pub fn compact(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    hr!(ddraw_of(cpu, args[0]));
    Some(DD_OK)
}

// The cooperative level and the display mode.

/// SetCooperativeLevel(this, hwnd, flags).
///
/// What Windows 98 SE's DirectDraw takes and returns here is from
/// `fixtures/probe-ddraw-coop-level` (#4172), with DirectX 8.0a, whose
/// results are the same through IDirectDraw, 2, 4 and 7. The built-in
/// Windows reports DirectX 9.0c, so it follows DirectX 8.0a where
/// DirectX 6.1, Windows 98 SE's own, differs:
///
/// - DDSCL_SETFOCUSWINDOW goes alone or with DDSCL_NOWINDOWCHANGES
///   (DirectX 6.1 fails the second with DDERR_INVALIDPARAMS), or with
///   DDSCL_CREATEDEVICEWINDOW, DDSCL_EXCLUSIVE and DDSCL_FULLSCREEN,
///   and then also with DDSCL_NOWINDOWCHANGES, DDSCL_MULTITHREADED,
///   DDSCL_FPUSETUP, DDSCL_ALLOWMODEX, DDSCL_ALLOWREBOOT or DDSCL_NORMAL;
///   the other sets tried fail with DDERR_INVALIDPARAMS. The code takes
///   any flag added but DDSCL_SETDEVICEWINDOW; the sets no probe tried
///   are in #4216.
/// - With DDSCL_CREATEDEVICEWINDOW, `hwnd` is the focus window with
///   DDSCL_SETFOCUSWINDOW (DDERR_NOHWND for none), and otherwise has to
///   be NULL (DDERR_INVALIDPARAMS), the focus window set by an earlier
///   call (DDERR_NOFOCUSWINDOW for none). Without exclusive full-screen
///   mode, or with DDSCL_SETDEVICEWINDOW, it fails with
///   DDERR_INVALIDPARAMS.
/// - DDSCL_SETFOCUSWINDOW while the object is in exclusive mode fails
///   with DDERR_HWNDALREADYSET.
pub fn set_cooperative_level(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, hwnd, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(ddraw_of(cpu, this));
    let card = is_card(cpu, id);
    let exclusive = exclusive_of(cpu, card);
    let v1 = vtable == V_DD1;
    let window = |cpu: &mut Cpu, hwnd: u32| cpu.bus.win32.user.is_window(hwnd);
    let create = flags & DDSCL_CREATEDEVICEWINDOW != 0;
    if flags & DDSCL_SETFOCUSWINDOW != 0 {
        let with_device = DDSCL_CREATEDEVICEWINDOW | DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN;
        let alone = flags & !DDSCL_NOWINDOWCHANGES == DDSCL_SETFOCUSWINDOW;
        if !alone && (flags & with_device != with_device || flags & DDSCL_SETDEVICEWINDOW != 0) {
            return Some(DDERR_INVALIDPARAMS);
        }
        if !alone && hwnd == 0 {
            return Some(DDERR_NOHWND);
        }
        if exclusive == id {
            return Some(DDERR_HWNDALREADYSET);
        }
        if !window(cpu, hwnd) {
            return Some(DDERR_INVALIDPARAMS);
        }
        if let Some(d) = ddraw(cpu, id) {
            d.focus = hwnd;
            d.level_v1 |= v1;
        }
        if alone {
            return Some(DD_OK);
        }
    } else if create {
        // With DDSCL_SETDEVICEWINDOW it fails, as 391h does: the probe
        // tried the two together only with DDSCL_SETFOCUSWINDOW.
        let device = flags & DDSCL_SETDEVICEWINDOW != 0;
        if flags & DDSCL_EXCLUSIVE == 0 || device || hwnd != 0 {
            return Some(DDERR_INVALIDPARAMS);
        }
        let focus = ddraw(cpu, id).map_or(0, |d| d.focus);
        if !window(cpu, focus) {
            return Some(DDERR_NOFOCUSWINDOW);
        }
    }
    // The window the level is for: with DDSCL_CREATEDEVICEWINDOW,
    // DirectDraw's device window, which is made below once the level is
    // known to be good; until then the focus window stands for it.
    let hwnd = if create {
        ddraw(cpu, id).map_or(0, |d| d.focus)
    } else {
        hwnd
    };
    // Windows sets exclusive mode for DDSCL_FULLSCREEN, DDSCL_EXCLUSIVE
    // and DDSCL_NORMAL together, and normal mode for DDSCL_FULLSCREEN
    // with DDSCL_NORMAL. DDSCL_EXCLUSIVE without DDSCL_FULLSCREEN fails,
    // with DDSCL_NORMAL or without it. Current Wine's ddrawmodes test
    // (testcooperativelevels_normal) checks this on Windows; the 1.2.3
    // copy in tests/conformance predates those checks. Need for Speed:
    // Porsche Unleashed's DirectX 7 driver sets all three.
    if flags & (DDSCL_NORMAL | DDSCL_EXCLUSIVE) == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if flags & DDSCL_EXCLUSIVE != 0 && flags & DDSCL_FULLSCREEN == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if flags & DDSCL_SETDEVICEWINDOW != 0 && flags & DDSCL_CREATEDEVICEWINDOW == 0 && hwnd == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    if flags & DDSCL_EXCLUSIVE != 0 {
        if !window(cpu, hwnd) {
            return Some(DDERR_INVALIDPARAMS);
        }
        if exclusive != 0 && exclusive != id {
            return Some(DDERR_EXCLUSIVEMODEALREADYSET);
        }
        if card {
            state(cpu).card.exclusive = id;
        } else {
            state(cpu).display.exclusive = id;
            // Back in exclusive mode in a mode that stayed, the primary
            // surface's palette is the DAC's again in place of GDI's.
            if exclusive != id {
                show_primary_palette(cpu, id);
            }
        }
    } else {
        if hwnd != 0 && !window(cpu, hwnd) {
            return Some(DDERR_INVALIDPARAMS);
        }
        if card {
            // The card's mode ends with exclusive mode.
            voodoo::end_exclusive(cpu, id);
        } else if exclusive == id {
            // Through IDirectDraw2 and later, the mode the object set
            // ends with exclusive mode, unless it ever set a level
            // through IDirectDraw.
            let restore = !v1 && ddraw(cpu, id).is_some_and(|d| !d.level_v1);
            display::leave_exclusive(cpu, id, restore);
        }
    }
    // Leaving exclusive mode, Windows 98 SE's SetCooperativeLevel takes
    // the window the object had out of the topmost ones (SetWindowPos
    // with HWND_NOTOPMOST, SWP_NOMOVE, SWP_NOSIZE and SWP_NOACTIVATE),
    // unless the new level has DDSCL_NOWINDOWCHANGES. A card isn't the
    // desktop's display, and DirectDraw never changes its window.
    let left = !card && exclusive == id && flags & DDSCL_EXCLUSIVE == 0;
    let old = ddraw(cpu, id).map_or(0, |d| d.hwnd);
    let exclusive = flags & DDSCL_EXCLUSIVE != 0;
    // DDSCL_CREATEDEVICEWINDOW on the display: the level's window is a
    // device window that DirectDraw makes (`WINDOW_CREATE`), or the one
    // the object made before. Windows moves, shows and activates
    // nothing else for it: the focus window keeps its place and the
    // activation. A 3dfx card's object doesn't change its windows, so
    // its level is for the focus window.
    if create && !card {
        if let Some(device) = made_device_window(cpu, id) {
            record_level(cpu, id, flags, device, v1);
            return Some(DD_OK);
        }
        let vars = vec![WINDOW_CREATE, id, flags, v1 as u32, 0];
        let scratch = DEVICE_CLASS.len() as u32 + 1;
        return task::start(cpu, task::DD_ACTIVATE, vars, scratch);
    }
    record_level(cpu, id, flags, hwnd, v1);
    // The window of exclusive mode covers the screen and, while it is the
    // foreground window, is shown and topmost, as after a mode change
    // (`cover_screen`); then it becomes the active one, and gets the
    // focus, as with SetActiveWindow. Wine's ddraw tests
    // (test_window_style) find the rectangle and the style on Windows
    // after SetCooperativeLevel alone, also when the level is set again.
    // A 3dfx card's object doesn't move, show or raise the window, and
    // only activates it.
    if exclusive && flags & DDSCL_NOWINDOWCHANGES == 0 {
        let place = if card {
            None
        } else {
            fullscreen_vars(cpu, id, WINDOW_EXCLUSIVE)
        };
        if let Some(vars) = place {
            return task::start(cpu, task::DD_ACTIVATE, vars, 0);
        }
        let user = &cpu.bus.win32.user;
        let top = user.top_level(hwnd);
        if !user.is_active(top) {
            return task::start(cpu, task::DD_ACTIVATE, vec![WINDOW_ACTIVATE, top], 0);
        }
    }
    let user = &cpu.bus.win32.user;
    if left && flags & DDSCL_NOWINDOWCHANGES == 0 && user.is_window(old) {
        let top = user.top_level(old);
        return task::start(cpu, task::DD_ACTIVATE, vec![WINDOW_NOTOPMOST, top], 0);
    }
    Some(DD_OK)
}

/// Record the level `flags` that the object `id` set through an
/// interface of IDirectDraw if `v1`, with `hwnd` its window: DirectDraw's
/// procedure goes in front of the window's in exclusive mode, and a
/// device window the object made for its last level goes when the new
/// level is for another window.
fn record_level(cpu: &mut Cpu, id: u32, flags: u32, hwnd: u32, v1: bool) {
    let exclusive = flags & DDSCL_EXCLUSIVE != 0;
    let device = made_device_window(cpu, id).filter(|&w| w != hwnd);
    // With a device window that DirectDraw made, its procedure goes in
    // front of the focus window's (`activation_window`).
    let watched = match ddraw(cpu, id) {
        Some(d) if flags & DDSCL_CREATEDEVICEWINDOW != 0 => d.focus,
        _ => hwnd,
    };
    subclass(cpu, id, if exclusive { watched } else { 0 });
    if let Some(d) = ddraw(cpu, id) {
        d.level = flags;
        d.hwnd = hwnd;
        d.level_v1 |= v1;
        // A window that gave up the screen (`app_step`) has nothing to
        // come back to out of exclusive mode.
        if !exclusive {
            *d.deactivated = false;
        }
    }
    if let Some(device) = device {
        free_device_window(cpu, device);
    }
}

/// The device window `device` that DirectDraw made goes. Windows 98 SE's
/// DirectDraw destroys it, and DestroyWindow activates its owner, the
/// focus window, if it was the active window: a click activates it, as
/// its procedure answers WM_MOUSEACTIVATE with MA_ACTIVATE
/// (`fixtures/probe-ddraw-device-window`). It is freed here without
/// messages, as its procedure hands every message to DefWindowProcA and
/// the object, which goes in Release too, has no task to call
/// DestroyWindow from; the
/// owner is activated as DestroyWindow's ActivateOtherWindow would, when
/// its thread next looks for messages.
fn free_device_window(cpu: &mut Cpu, device: u32) {
    user32::input::pass_activation_on(cpu, device);
    user32::window::free_window(cpu, device);
}

/// The window whose procedure DirectDraw's goes in front of in exclusive
/// mode, and whose activation it follows (`app_activation`): the focus
/// window when DirectDraw made the level's device window, as Windows 98
/// SE's DirectDraw replaces the focus window's procedure then and the
/// device window's is its class's (`fixtures/probe-ddraw-device-window`);
/// otherwise the level's window.
fn activation_window(d: &DirectDraw) -> u32 {
    if d.level & DDSCL_CREATEDEVICEWINDOW != 0 {
        d.focus
    } else {
        d.hwnd
    }
}

/// The class and the title of the device window that
/// DDSCL_CREATEDEVICEWINDOW makes.
const DEVICE_CLASS: &str = "DirectDrawDeviceWnd";

/// The device window the object `id` made for its level
/// (DDSCL_CREATEDEVICEWINDOW), if it has one.
fn made_device_window(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let d = ddraw(cpu, id)?;
    let (level, hwnd) = (d.level, d.hwnd);
    if level & DDSCL_CREATEDEVICEWINDOW == 0 {
        return None;
    }
    let user = &cpu.bus.win32.user;
    let w = user.window(hwnd)?;
    let class = user.classes.get(w.class as usize)?.as_ref()?;
    let ours = class.instance == super::DLL.base && class.name.eq_ignore_ascii_case(DEVICE_CLASS);
    ours.then_some(hwnd)
}

/// Register the device window's class for the running process, if it
/// hasn't been. On Windows 98 SE it is DDRAW's (its instance and its
/// procedure), with CS_DBLCLKS, 4 extra bytes for each window, the black
/// brush and no cursor or icon (`fixtures/probe-ddraw-coop-level`).
fn register_device_class(cpu: &mut Cpu) {
    use user32::class::{self, CS_DBLCLKS, Class};
    user32::init(cpu);
    let pid = user32::current_pid(cpu);
    let registered = user32::user(cpu).classes.iter().flatten().any(|c| {
        !c.system
            && c.pid == pid
            && c.instance == super::DLL.base
            && c.name.eq_ignore_ascii_case(DEVICE_CLASS)
    });
    if registered {
        return;
    }
    let black = crate::win32::gdi32::get_stock_object(cpu, &[crate::win32::gdi32::BLACK_BRUSH]);
    let state = user32::user(cpu);
    let atom = class::atom(state, DEVICE_CLASS);
    let made = Some(Class {
        atom,
        name: DEVICE_CLASS.to_string(),
        style: CS_DBLCLKS,
        proc: window_proc_address(),
        wnd_extra: 4,
        instance: super::DLL.base,
        background: black.unwrap_or(0),
        pid,
        ..Class::default()
    });
    match state.classes.iter().position(|c| c.is_none()) {
        Some(i) => state.classes[i] = made,
        None => state.classes.push(made),
    }
}

/// What DirectDraw's window task does to the window of exclusive mode.
const WINDOW_ACTIVATE: u32 = 0;
const WINDOW_FULLSCREEN: u32 = 1;
const WINDOW_NOTOPMOST: u32 = 2;
const WINDOW_EXCLUSIVE: u32 = 3;
const WINDOW_DEVICE: u32 = 4;
/// The window of exclusive mode loses the activation to another
/// program's, or has it back (`app_step`).
const WINDOW_DEACTIVATE: u32 = 5;
const WINDOW_REACTIVATE: u32 = 6;
/// SetCooperativeLevel with DDSCL_CREATEDEVICEWINDOW makes the device
/// window (`device_step`).
const WINDOW_CREATE: u32 = 7;
/// The step of `WINDOW_EXCLUSIVE` after SetActiveWindow.
const ACTIVATED: u16 = 20;
/// The step of `WINDOW_DEVICE` after SetForegroundWindow.
const FOCUSED: u16 = 21;
/// The step after the WM_DISPLAYCHANGE of `NOTICE` went out.
const NOTIFIED: u16 = 22;
/// The steps of `WINDOW_CREATE` after CreateWindowExA and ShowWindow.
const DEVICE_MADE: u16 = 23;
const DEVICE_SHOWN: u16 = 24;
/// The steps of `WINDOW_CREATE` after SetActiveWindow activated the
/// device window, and the focus window again.
const DEVICE_ACTIVE: u16 = 25;
const FOCUS_ACTIVE: u16 = 26;

/// DirectDraw's task on the window of exclusive mode, which returns
/// DD_OK: SetCooperativeLevel makes it the active one
/// (`WINDOW_ACTIVATE`, the window), SetDisplayMode makes it cover the
/// screen (`WINDOW_FULLSCREEN`, the window, the screen's width and
/// height, the focus window), as DirectDraw's MakeFullscreen does on
/// Windows 98 when the mode changes, and leaving exclusive mode takes it
/// out of the topmost windows (`WINDOW_NOTOPMOST`, the window).
/// SetCooperativeLevel's exclusive mode does what a mode change does and
/// then activates the window (`WINDOW_EXCLUSIVE`, with the variables of
/// `WINDOW_FULLSCREEN`).
///
/// After the resize, Windows 98 SE's MakeFullscreen goes on only if the
/// focus window is the foreground one: it shows the window if it is
/// hidden (ShowWindow with SW_SHOW), makes it topmost (SetWindowPos with
/// HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE and SWP_NOACTIVATE), and restores
/// it if it is maximized (SW_RESTORE). It asks for the foreground window
/// once, before the three. WarGames never shows its window itself:
/// hidden, the window isn't under the cursor, so the mouse's clicks went
/// to the desktop and the game's menus didn't answer them.
///
/// Direct3D 8's CreateDevice of full screen first makes the focus window
/// the foreground one (`WINDOW_DEVICE`, the device window, 0, 0, the
/// focus window) with SetForegroundWindow. Wine's d3d8 tests
/// (test_wndproc) find on Windows the focus window sent WM_SETFOCUS by
/// CreateDevice when another window was the foreground one, and no
/// message at all when it was already, which SetWindowPos wouldn't
/// give: it sends WM_WINDOWPOSCHANGING whatever it changes. Then the task
/// covers the screen with the device window as `WINDOW_FULLSCREEN` does,
/// with the focus window in `FILTERED`, which Reset's task has from its
/// start.
pub fn activate_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match (t.step, t.var(0)) {
        (0, WINDOW_DEVICE) => {
            let focus = [t.var(4)];
            Next::call(
                user32::address_of(cpu, "SetForegroundWindow"),
                &focus,
                FOCUSED,
            )
        }
        (FOCUSED, _) => match device_vars(cpu, t.var(1), t.var(4)) {
            Some(vars) => {
                t.vars = vars;
                t.step = 0;
                window_step(cpu, t, value)
            }
            None => Next::Done(DD_OK),
        },
        (_, WINDOW_DEACTIVATE | WINDOW_REACTIVATE) => app_step(cpu, t, value),
        (_, WINDOW_CREATE) => device_step(cpu, t, value),
        _ => window_step(cpu, t, value),
    }
}

/// The variables of `WINDOW_CREATE` after the kind: the DirectDraw
/// object, the level's flags, whether it was set through IDirectDraw,
/// and the device window once it is made.
const DEVICE_ID: usize = 1;
const DEVICE_FLAGS: usize = 2;
const DEVICE_V1: usize = 3;
const DEVICE_HWND: usize = 4;
/// How many times `WINDOW_CREATE` gave the activation to the device
/// window and back.
const DEVICE_TURNS: usize = 5;

/// SetCooperativeLevel's device window (DDSCL_CREATEDEVICEWINDOW), which
/// returns DD_OK. On Windows 98 SE it is a window of the thread that
/// called, of the class `DEVICE_CLASS` with the same title, a popup
/// (WS_POPUP, WS_VISIBLE and WS_CLIPSIBLINGS) and topmost, that covers
/// the screen and is owned by the focus window, which ends the call as
/// the foreground and active window (`fixtures/probe-ddraw-coop-level`).
/// So it is made hidden and shown with SW_SHOWNA, and the level is
/// recorded. When the focus window is the foreground one,
/// SetCooperativeLevel then gives the activation and the focus to the
/// device window and back to the focus window's top-level window, twice:
/// the focus window gets WM_NCACTIVATE, WM_ACTIVATE and WM_KILLFOCUS for
/// the device window, then WM_NCACTIVATE, WM_ACTIVATE and WM_SETFOCUS
/// from it, with DirectX 6.1, 8.0a and 9.0c
/// (`fixtures/probe-ddraw-device-window`). Windows also sends it
/// WM_WINDOWPOSCHANGING and WM_WINDOWPOSCHANGED, and a WM_KILLFOCUS and
/// WM_SETFOCUS naming itself after each turn, which this doesn't
/// (#4216). The device window follows the mode as the window of
/// exclusive mode does, and goes when the object leaves the level
/// (`record_level`) or goes itself (`destroyed`).
fn device_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    use user32::window::{SW_SHOWNA, WS_CLIPSIBLINGS, WS_EX_TOPMOST, WS_POPUP};
    let id = t.var(DEVICE_ID);
    match t.step {
        0 => {
            register_device_class(cpu);
            let mut name = DEVICE_CLASS.as_bytes().to_vec();
            name.push(0);
            cpu.bus.guest_write_bytes(t.scratch, &name);
            let (w, h) = user32::sysparams::screen_size(cpu);
            let focus = ddraw(cpu, id).map_or(0, |d| d.focus);
            // With DDSCL_NOWINDOWCHANGES it isn't topmost.
            let changes = t.var(DEVICE_FLAGS) & DDSCL_NOWINDOWCHANGES == 0;
            let args = [
                if changes { WS_EX_TOPMOST } else { 0 },
                t.scratch,
                t.scratch,
                WS_POPUP | WS_CLIPSIBLINGS,
                0,
                0,
                w as u32,
                h as u32,
                focus,
                0,
                super::DLL.base,
                0,
            ];
            Next::call(
                user32::address_of(cpu, "CreateWindowExA"),
                &args,
                DEVICE_MADE,
            )
        }
        DEVICE_MADE => {
            if value == 0 {
                // The level stays the one the object had: exclusive mode,
                // which SetCooperativeLevel took before it started this
                // task, goes back unless that level had it. What Windows
                // returns and keeps here hasn't been probed (#4216).
                let had = ddraw(cpu, id).is_some_and(|d| d.level & DDSCL_EXCLUSIVE != 0);
                if !had {
                    display::leave_exclusive(cpu, id, false);
                }
                return Next::Done(com::E_OUTOFMEMORY);
            }
            t.vars[DEVICE_HWND] = value;
            Next::call(
                user32::address_of(cpu, "ShowWindow"),
                &[value, SW_SHOWNA],
                DEVICE_SHOWN,
            )
        }
        DEVICE_SHOWN => {
            // The level is whole before the turns run the program's
            // window procedure, which may call DirectDraw.
            let (flags, v1) = (t.var(DEVICE_FLAGS), t.var(DEVICE_V1) != 0);
            record_level(cpu, id, flags, t.var(DEVICE_HWND), v1);
            t.step = FOCUS_ACTIVE;
            device_step(cpu, t, value)
        }
        FOCUS_ACTIVE if t.var(DEVICE_TURNS) < 2 => {
            // The probe's focus window was the foreground one; what
            // Windows does when it isn't, or when the device window is
            // another thread's, hasn't been probed (#4216). Another
            // thread's device window shares its owner's input queue, and
            // each turn would wait for the focus window's thread.
            let device = t.var(DEVICE_HWND);
            let focus = ddraw(cpu, id).map_or(0, |d| d.focus);
            let user = &cpu.bus.win32.user;
            let top = user.top_level(focus);
            let thread = |hwnd| user.window(hwnd).map(|w| w.tid);
            if focus == 0
                || !user.is_window(device)
                || user.foreground_window() != top
                || thread(device) != thread(top)
            {
                return Next::Done(DD_OK);
            }
            Next::call(
                user32::address_of(cpu, "SetActiveWindow"),
                &[device],
                DEVICE_ACTIVE,
            )
        }
        DEVICE_ACTIVE => {
            t.set(DEVICE_TURNS, t.var(DEVICE_TURNS) + 1);
            let focus = ddraw(cpu, id).map_or(0, |d| d.focus);
            let top = [cpu.bus.win32.user.top_level(focus)];
            Next::call(
                user32::address_of(cpu, "SetActiveWindow"),
                &top,
                FOCUS_ACTIVE,
            )
        }
        _ => Next::Done(DD_OK),
    }
}

/// The variables of `WINDOW_DEACTIVATE` and `WINDOW_REACTIVATE` after the
/// kind and the window: the DirectDraw object, the procedure the message
/// goes on to, and the message with its wParam and lParam. `FILTERED`
/// stays 0.
const APP_ID: usize = 2;
const APP_PROC: usize = 3;
const APP_MSG: usize = 4;
const APP_WP: usize = 6;
const APP_LP: usize = 7;
/// The wParam and lParam of the WM_DISPLAYCHANGE that `WINDOW_REACTIVATE`
/// has to send; 0 for none.
const APP_NOTICE: usize = 8;

/// DirectDraw's procedure took WM_ACTIVATEAPP for the window of
/// exclusive mode; the task returns what the program's procedure does.
///
/// Losing the activation to another program's window
/// (`WINDOW_DEACTIVATE`), Windows 98 SE's DirectDraw gives the screen
/// back to the desktop's mode, so the surfaces in video memory are lost,
/// and minimizes the window without activating another (ShowWindow with
/// SW_SHOWMINNOACTIVE), which stays topmost. Then the program's
/// procedure gets the message. While the window is minimized, Restore
/// fails with DDERR_WRONGMODE, and a WM_ACTIVATEAPP that gives it the
/// activation back doesn't reach the program (`window_proc`).
///
/// Once it is active and not minimized again (`WINDOW_REACTIVATE`),
/// DirectDraw makes the window cover the screen (SetWindowPos with
/// SWP_NOZORDER and SWP_NOACTIVATE) and topmost (HWND_TOPMOST,
/// SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE), and then the program's
/// procedure gets WM_ACTIVATEAPP. In between the program's mode is set
/// again, and the windows get WM_DISPLAYCHANGE once the window covers the
/// screen. Its surfaces stay lost until it restores them.
/// `fixtures/probe-ddraw-deactivate` found this on Windows 98 SE with an
/// S3 Trio64, a ViRGE and three setups of a Voodoo3 (#3220, #4204).
///
/// In exclusive mode in the desktop's mode, which the object didn't set,
/// GDI gets the screen and its palette back, and every window is painted
/// again whatever the depth (`display::leave_exclusive` repaints only on
/// a palette device), and the primary surface's palette goes back in the
/// DAC on `WINDOW_REACTIVATE`, as SetCooperativeLevel puts it there.
/// With DDSCL_NOWINDOWCHANGES the window stays where it is: the flag
/// keeps DirectDraw from minimizing or restoring the window on
/// activation (DirectX 7's SetCooperativeLevel). The mode changes and
/// WM_DISPLAYCHANGE are the same (`probe-ddraw-deactivate`).
///
/// With a device window that DirectDraw made, the window here is the
/// focus window (`activation_window`). Losing the activation, the focus
/// window is minimized, and the device window hidden and given the
/// desktop's size; once the focus window is restored and active again,
/// the device window is shown, and the focus window keeps the place the
/// program gave it (`fixtures/probe-ddraw-device-window`).
///
/// A full-screen Direct3D 8 device's focus window is minimized too when a
/// DOS program takes the activation, though the device sets its level
/// with DDSCL_NOWINDOWCHANGES, and is left where it is on its return:
/// Windows 98 SE with DirectX 8.0a does that
/// (fixtures/probe-dos-child-suspended, `dosscr.c`). Another window's
/// activation, which no probe has shown, leaves it where it is, as the
/// built-in Windows has no taskbar to restore it from. There the program's
/// procedure gets no WM_SIZE and no WM_KILLFOCUS, though the window is
/// minimized; here ShowWindow sends the one and the deactivation the
/// other.
///
/// After a DOS program, Windows 98 SE's DirectDraw set the program's
/// mode again as its window was restored, at 640x480x16 on an S3 card
/// and on a Voodoo3 (`dosscr.c`), and so does `WINDOW_REACTIVATE` here
/// (`display::own_mode_again`), whatever the card.
fn app_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    use user32::window::{
        HWND_TOPMOST, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    };
    const SW_SHOWMINNOACTIVE: u32 = 7;
    let hwnd = t.var(1);
    let id = t.var(APP_ID);
    let moves = ddraw(cpu, id).is_some_and(|d| d.level & DDSCL_NOWINDOWCHANGES == 0);
    let queue = cpu.bus.win32.user.window_queue(hwnd);
    let minimizes = moves
        || crate::win32::dosvm::deactivated_by_dos(&cpu.bus.win32, queue)
            && crate::win32::d3d8::device::full_screen_on(cpu, id);
    let deliver = |cpu: &Cpu, t: &Task, next: u16| {
        let args = [
            t.var(APP_PROC),
            hwnd,
            t.var(APP_MSG),
            t.var(APP_WP),
            t.var(APP_LP),
        ];
        Next::call(user32::address_of(cpu, "CallWindowProcA"), &args, next)
    };
    match (t.step, t.var(0)) {
        (0, WINDOW_DEACTIVATE) => {
            if let Some(d) = ddraw(cpu, id) {
                *d.deactivated = true;
            }
            let window = if minimizes { "minimized" } else { "kept" };
            cpu.bus.log_string(&format!(
                "[DDRAW] Window {hwnd:08X} of exclusive mode lost the activation: \
                 the desktop's mode back, the window {window}"
            ));
            // The windows get the WM_DISPLAYCHANGE of the desktop's mode
            // before this one is minimized and gets WM_ACTIVATEAPP, as in
            // `probe-ddraw-deactivate`'s and `dosscr.c`'s logs.
            let (_, notice) = user32::sysparams::holding_notice(cpu, |cpu| {
                if state(cpu).display.mode_owner == id {
                    display::restore(cpu);
                } else {
                    crate::win32::gdi32::palette::show_system_palette(cpu);
                    user32::paint::redraw_screen(cpu);
                }
            });
            if let Some((wparam, lparam)) = notice {
                let message = [
                    user32::message::HWND_BROADCAST,
                    user32::sysparams::WM_DISPLAYCHANGE,
                    wparam,
                    lparam,
                ];
                let notify = user32::address_of(cpu, "SendNotifyMessageA");
                return Next::call(notify, &message, 6);
            }
            t.step = 6;
            app_step(cpu, t, value)
        }
        (6, WINDOW_DEACTIVATE) => {
            if !minimizes || !cpu.bus.win32.user.is_window(hwnd) {
                return deliver(cpu, t, 2);
            }
            Next::call(
                user32::address_of(cpu, "ShowWindow"),
                &[hwnd, SW_SHOWMINNOACTIVE],
                1,
            )
        }
        (1, WINDOW_DEACTIVATE) => match made_device_window(cpu, id) {
            Some(device) => {
                Next::call(user32::address_of(cpu, "ShowWindow"), &[device, SW_HIDE], 4)
            }
            None => deliver(cpu, t, 2),
        },
        // The device window, hidden, takes the desktop's size, as the
        // focus window would without one.
        (4, WINDOW_DEACTIVATE) => match made_device_window(cpu, id) {
            Some(device) => {
                let (w, h) = user32::sysparams::screen_size(cpu);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let args = [device, 0, 0, 0, w as u32, h as u32, flags];
                Next::call(user32::address_of(cpu, "SetWindowPos"), &args, 5)
            }
            None => deliver(cpu, t, 2),
        },
        (5, WINDOW_DEACTIVATE) => deliver(cpu, t, 2),
        (0, WINDOW_REACTIVATE) => {
            cpu.bus.log_string(&format!(
                "[DDRAW] Window {hwnd:08X} of exclusive mode is active again"
            ));
            crate::win32::dosvm::window_back(&mut cpu.bus.win32, queue);
            // The windows get WM_DISPLAYCHANGE once the window covers the
            // screen, before it gets WM_ACTIVATEAPP, as in
            // `probe-ddraw-deactivate`'s logs.
            let (_, notice) =
                user32::sysparams::holding_notice(cpu, |cpu| display::own_mode_again(cpu, id));
            if let Some((wparam, lparam)) = notice {
                t.set(APP_NOTICE, wparam);
                t.set(APP_NOTICE + 1, lparam);
            }
            t.step = 10;
            app_step(cpu, t, value)
        }
        (10, WINDOW_REACTIVATE) => {
            show_primary_palette(cpu, id);
            if !moves {
                t.step = 2;
                return app_step(cpu, t, value);
            }
            // With a device window that DirectDraw made, the focus window
            // stays where the program put it, and the device window,
            // hidden as the activation left, covers the screen and is
            // shown again.
            let (window, next) = match made_device_window(cpu, id) {
                Some(device) => (device, 8),
                None => (hwnd, 1),
            };
            let (w, h) = user32::sysparams::screen_size(cpu);
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let args = [window, 0, 0, 0, w as u32, h as u32, flags];
            Next::call(user32::address_of(cpu, "SetWindowPos"), &args, next)
        }
        (8, WINDOW_REACTIVATE) => match made_device_window(cpu, id) {
            Some(device) => {
                let args = [device, SW_SHOWNA];
                Next::call(user32::address_of(cpu, "ShowWindow"), &args, 2)
            }
            None => {
                t.step = 2;
                app_step(cpu, t, value)
            }
        },
        (1, WINDOW_REACTIVATE) => {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let args = [hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags];
            Next::call(user32::address_of(cpu, "SetWindowPos"), &args, 2)
        }
        (2, WINDOW_REACTIVATE) if t.var(APP_NOTICE) != 0 => {
            let message = [
                user32::message::HWND_BROADCAST,
                user32::sysparams::WM_DISPLAYCHANGE,
                t.var(APP_NOTICE),
                t.var(APP_NOTICE + 1),
            ];
            let notify = user32::address_of(cpu, "SendNotifyMessageA");
            Next::call(notify, &message, 9)
        }
        (2 | 9, WINDOW_REACTIVATE) => deliver(cpu, t, 3),
        _ => Next::Done(value),
    }
}

/// The variable of `WINDOW_FULLSCREEN` with Direct3D 8's focus window,
/// whose messages DirectDraw's procedure in front of it
/// (`window_proc`) passes to DefWindowProc while the task runs; 0 for
/// none.
const FILTERED: usize = 5;

/// The variables of `WINDOW_FULLSCREEN` with the wParam and lParam of the
/// WM_DISPLAYCHANGE that SetDisplayMode or RestoreDisplayMode sends once
/// the window is placed (`sysparams::send_notice`); 0 for none. Windows
/// 98 SE sends it after the window's WM_WINDOWPOSCHANGED and WM_SIZE
/// (fixtures/probe-display-change-sent).
const NOTICE: usize = 6;

/// Whether a task of Direct3D 8's device changes its windows with `hwnd`
/// its focus window (`FILTERED`). The task counts while its call into
/// the program hasn't returned: one its thread didn't come back from, as
/// when a window procedure ended the thread, is over.
fn filtering(cpu: &mut Cpu, hwnd: u32) -> bool {
    task::any_running(cpu, task::DD_ACTIVATE, |vars| {
        vars.get(FILTERED) == Some(&hwnd)
    })
}

fn window_step(cpu: &mut Cpu, t: &mut Task, _: u32) -> Next {
    use user32::window::{
        HWND_NOTOPMOST, HWND_TOPMOST, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, WS_MAXIMIZE, WS_VISIBLE,
    };
    let hwnd = t.var(1);
    let style = cpu.bus.win32.user.window(hwnd).map_or(0, |w| w.style);
    let z_order = |after: u32, next: u16| {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let args = [hwnd, after, 0, 0, 0, 0, flags];
        Next::call(user32::address_of(cpu, "SetWindowPos"), &args, next)
    };
    // The window placed: the windows are told of the new mode, and
    // SetCooperativeLevel's task goes on to activate it.
    let placed = |cpu: &Cpu, t: &mut Task| {
        if t.var(NOTICE) != 0 {
            let message = [
                user32::message::HWND_BROADCAST,
                user32::sysparams::WM_DISPLAYCHANGE,
                t.var(NOTICE),
                t.var(NOTICE + 1),
            ];
            t.set(NOTICE, 0);
            let notify = user32::address_of(cpu, "SendNotifyMessageA");
            Next::call(notify, &message, NOTIFIED)
        } else if t.var(0) == WINDOW_EXCLUSIVE && !cpu.bus.win32.user.is_active(hwnd) {
            Next::call(
                user32::address_of(cpu, "SetActiveWindow"),
                &[hwnd],
                ACTIVATED,
            )
        } else {
            Next::Done(DD_OK)
        }
    };
    match (t.step, t.var(0)) {
        (0, WINDOW_ACTIVATE) => Next::call(user32::address_of(cpu, "SetActiveWindow"), &[hwnd], 1),
        (0, WINDOW_NOTOPMOST) => z_order(HWND_NOTOPMOST, 1),
        (_, WINDOW_ACTIVATE | WINDOW_NOTOPMOST) | (ACTIVATED, _) => Next::Done(DD_OK),
        (0, _) => {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let args = [hwnd, 0, 0, 0, t.var(2), t.var(3), flags];
            Next::call(user32::address_of(cpu, "SetWindowPos"), &args, 1)
        }
        (NOTIFIED, _) => placed(cpu, t),
        (1, _) if cpu.bus.win32.user.foreground_window() != t.var(4) => placed(cpu, t),
        (1, _) if style & WS_VISIBLE == 0 => {
            Next::call(user32::address_of(cpu, "ShowWindow"), &[hwnd, SW_SHOW], 2)
        }
        (1 | 2, _) => z_order(HWND_TOPMOST, 3),
        (3, _) if style & WS_MAXIMIZE != 0 => Next::call(
            user32::address_of(cpu, "ShowWindow"),
            &[hwnd, SW_RESTORE],
            9,
        ),
        _ => placed(cpu, t),
    }
}

/// Put DirectDraw's window procedure in front of the procedure of
/// `window` for the object `id`, or with `window` 0 take it away from the
/// window it is in front of. A procedure the program set since stays.
fn subclass(cpu: &mut Cpu, id: u32, window: u32) {
    let ours = window_proc_address();
    let Some(d) = ddraw(cpu, id) else {
        return;
    };
    let (old, original) = (activation_window(d), d.proc);
    if original != 0 {
        if old == window {
            return;
        }
        match cpu.bus.win32.user.window_mut(old) {
            Some(w) if w.proc == ours => w.proc = original,
            // The program's procedure in front of ours passes messages
            // on to it, which passes them on to the window's own.
            Some(_) => {
                let pid = super::current_pid(cpu);
                let chained = &mut state(cpu).chained;
                chained.retain(|c| c.1 != old);
                chained.push((pid, old, original));
            }
            None => {}
        }
        if let Some(d) = ddraw(cpu, id) {
            d.proc = 0;
        }
    }
    if window == 0 {
        return;
    }
    // Ours may still be behind the program's, from an object gone.
    let chained = &mut state(cpu).chained;
    if let Some(i) = chained.iter().position(|c| c.1 == window) {
        let (_, _, original) = chained.remove(i);
        if let Some(d) = ddraw(cpu, id) {
            d.proc = original;
        }
        return;
    }
    // Another DirectDraw object's may be in front of it already.
    let Some(w) = cpu.bus.win32.user.window_mut(window) else {
        return;
    };
    if w.proc != ours {
        let original = std::mem::replace(&mut w.proc, ours);
        if let Some(d) = ddraw(cpu, id) {
            d.proc = original;
        }
    }
}

/// The address of `window_proc`'s stub.
fn window_proc_address() -> u32 {
    let index = super::DLL
        .apis
        .iter()
        .position(|a| a.name == "DDrawWndProc")
        .expect("DirectDraw's window procedure");
    crate::win32::stubs::stub_address(super::dll_index(), index)
}

/// DirectDraw's window procedure (hwnd, message, wparam, lparam), in
/// front of the procedure of the window of exclusive mode: it passes the
/// messages on to the window's own.
///
/// A device of Direct3D 8's in full screen has its DirectDraw object's
/// exclusive mode on the focus window, so this procedure is Direct3D's
/// in front of the focus window's from CreateDevice until the device is
/// released, as Wine's d3d8 tests (test_wndproc) find on Windows. While
/// the device changes its windows (`activate_step`) it passes the focus
/// window's messages to DefWindowProc instead, all but
/// WM_DISPLAYCHANGE, as Wine's wined3d does (`device_process_message`):
/// test_wndproc finds the program's procedure gets none of the others
/// on Windows. DefWindowProcA is every window's: Windows 98's USER has
/// no Unicode windows (RegisterClassW and CreateWindowExW fail there).
pub fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const WM_DISPLAYCHANGE: u32 = 0x7E;
    let hwnd = args[0];
    if args[1] != WM_DISPLAYCHANGE && filtering(cpu, hwnd) {
        let default = user32::address_of(cpu, "DefWindowProcA");
        let call = [default, hwnd, args[1], args[2], args[3]];
        return user32::message::call_window_proc(cpu, &call);
    }
    let original = state(cpu)
        .objects
        .iter()
        .flatten()
        .filter_map(|o| o.ddraw.as_ref())
        .find(|d| d.proc != 0 && activation_window(d) == hwnd)
        .map(|d| d.proc)
        .or_else(|| {
            let chained = &state(cpu).chained;
            chained.iter().find(|c| c.1 == hwnd).map(|c| c.2)
        });
    let target = original.unwrap_or_else(|| user32::address_of(cpu, "DefWindowProcA"));
    if let Some(r) = app_activation(cpu, target, args) {
        return r;
    }
    let call = [target, hwnd, args[1], args[2], args[3]];
    user32::message::call_window_proc(cpu, &call)
}

/// What DirectDraw's procedure does with the message `args` when the
/// activation leaves the program or comes back to it (`app_step`), for
/// the window of the desktop's display's object in exclusive full-screen
/// mode; None to pass it on to `target` as it is.
///
/// WM_ACTIVATEAPP with wParam FALSE starts `WINDOW_DEACTIVATE`. Once the
/// window gave up the screen, a WM_ACTIVATEAPP with wParam TRUE while it
/// is minimized is taken and goes no further; Windows 98 SE activates
/// the minimized window when the other program's closes, and the
/// program's procedure gets nothing but WM_ACTIVATE then. A WM_SIZE that
/// isn't SIZE_MINIMIZED, while the window is the active one, posts it a
/// WM_ACTIVATEAPP with wParam TRUE, unless one is in the queue already,
/// as one comes after the window is restored there, and that one, or one
/// while the window isn't minimized, starts `WINDOW_REACTIVATE`.
fn app_activation(cpu: &mut Cpu, target: u32, args: &[u32]) -> Option<Option<u32>> {
    use user32::message::{WM_ACTIVATEAPP, WM_SIZE};
    const SIZE_MINIMIZED: u32 = 1;
    let [hwnd, msg, wp, lp] = args[..] else {
        return None;
    };
    if msg != WM_ACTIVATEAPP && msg != WM_SIZE {
        return None;
    }
    let id = state(cpu).display.exclusive;
    let d = ddraw(cpu, id)?;
    let full = DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN;
    if d.card || activation_window(d) != hwnd || d.level & full != full {
        return None;
    }
    let deactivated = *d.deactivated;
    let user = &cpu.bus.win32.user;
    let iconic = user
        .window(hwnd)
        .is_some_and(|w| w.style & user32::window::WS_MINIMIZE != 0);
    let in_front = user.input.foreground == user.window_queue(hwnd);
    let start = |cpu: &mut Cpu, kind: u32| {
        let vars = vec![kind, hwnd, id, target, msg, 0, wp, lp];
        Some(task::start(cpu, task::DD_ACTIVATE, vars, 0))
    };
    match msg {
        WM_ACTIVATEAPP if wp == 0 && !deactivated => start(cpu, WINDOW_DEACTIVATE),
        WM_ACTIVATEAPP if wp != 0 && deactivated && iconic => Some(Some(0)),
        // Not for a window that becomes its queue's active one behind another
        // program's, whose WM_ACTIVATEAPP comes too (user32's
        // `focus_step`): the display stays that program's until this one is
        // in front. No probe has tried it on Windows.
        WM_ACTIVATEAPP if wp != 0 && deactivated && in_front => {
            if let Some(d) = ddraw(cpu, id) {
                *d.deactivated = false;
            }
            start(cpu, WINDOW_REACTIVATE)
        }
        WM_SIZE if wp != SIZE_MINIMIZED && deactivated && user.is_active(user.top_level(hwnd)) => {
            // One posted message is enough: a second WM_SIZE before it is
            // taken, from a program that sizes its window as it is
            // restored, would give the program a second WM_ACTIVATEAPP.
            let posted = user.queues.iter().any(|q| {
                q.posted
                    .iter()
                    .any(|m| m.hwnd == hwnd && m.message == WM_ACTIVATEAPP)
            });
            if !posted {
                let post = [hwnd, WM_ACTIVATEAPP, 1, 0];
                user32::message::post_message(cpu, &post);
            }
            None
        }
        _ => None,
    }
}

/// TestCooperativeLevel(this).
pub fn test_cooperative_level(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(ddraw_of(cpu, args[0]));
    let card = is_card(cpu, id);
    let exclusive = exclusive_of(cpu, card);
    let Some(d) = ddraw(cpu, id) else {
        return Some(DDERR_INVALIDOBJECT);
    };
    let wants_exclusive = d.level & DDSCL_EXCLUSIVE != 0;
    let changed = d.mode_changed;
    Some(if wants_exclusive && exclusive != id {
        DDERR_NOEXCLUSIVEMODE
    } else if !wants_exclusive && exclusive != 0 {
        DDERR_EXCLUSIVEMODEALREADYSET
    } else if changed {
        DDERR_WRONGMODE
    } else {
        DD_OK
    })
}

/// How a mode change of DirectDraw's tells the windows of the new mode.
#[derive(Clone, Copy)]
enum ModeNotice {
    /// WM_DISPLAYCHANGE goes to the windows before the call returns
    /// (`cover_screen`), as Windows 98 SE's SetDisplayMode and
    /// RestoreDisplayMode send it (fixtures/probe-display-change-sent).
    /// The call can start a task.
    Sent,
    /// WM_DISPLAYCHANGE is posted (`sysparams::display_changed`), for a
    /// caller that goes on after the call and can't wait for a task.
    Posted,
}

/// Run `f`, which changes the display's mode, telling the windows as
/// `how` says: `f`'s result, and the WM_DISPLAYCHANGE held back for
/// `cover_screen` (`sysparams::holding_notice`).
fn changing_mode<R>(
    cpu: &mut Cpu,
    how: ModeNotice,
    f: impl FnOnce(&mut Cpu) -> R,
) -> (R, Option<(u32, u32)>) {
    match how {
        ModeNotice::Sent => user32::sysparams::holding_notice(cpu, f),
        ModeNotice::Posted => (f(cpu), None),
    }
}

/// SetDisplayMode(this, width, height, bpp), and IDirectDraw2's with
/// the refresh rate and flags after them.
pub fn set_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_mode_telling(cpu, args, ModeNotice::Sent)
}

/// `set_display_mode` for Direct3D 8's device, which sets its mode of
/// full screen in the middle of CreateDevice and Reset
/// (`d3d8::device::build_into`), where no task can start: the
/// WM_DISPLAYCHANGE is posted. When Windows 98 SE gives it in those
/// calls hasn't been probed (#3831).
pub fn set_display_mode_posted(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    set_mode_telling(cpu, args, ModeNotice::Posted)
}

/// `set_display_mode`'s work, the windows told as `how` says.
fn set_mode_telling(cpu: &mut Cpu, args: &[u32], how: ModeNotice) -> Option<u32> {
    let (_, id) = hr!(ddraw_of(cpu, args[0]));
    let (w, h, bpp) = (args[1], args[2], args[3]);
    if is_card(cpu, id) {
        let refresh = args.get(4).copied().unwrap_or(0);
        return Some(voodoo::set_mode(cpu, id, w, h, bpp, refresh));
    }
    let exclusive = display::exclusive_owner(cpu);
    if exclusive != 0 && exclusive != id {
        return Some(DDERR_NOEXCLUSIVEMODE);
    }
    let set = |cpu: &mut Cpu| display::set_mode(cpu, id, w, h, bpp);
    let (hr, notice) = changing_mode(cpu, how, set);
    if hr != DD_OK {
        return Some(hr);
    }
    for other in state(cpu).ids(|o| o.ddraw.is_some()) {
        if let Some(d) = ddraw(cpu, other) {
            d.mode_changed = other != id;
            if other == id {
                *d.own_mode = (w, h, bpp);
            }
        }
    }
    cover_screen(cpu, id, notice)
}

/// The display's mode changed for the object `id`: its window of
/// exclusive mode is made to cover the screen, and while the focus
/// window is the foreground one shown, topmost and not maximized
/// (`activate_step`), unless it was set with DDSCL_NOWINDOWCHANGES. Then
/// the windows get the WM_DISPLAYCHANGE of `notice`, if there is one
/// (`NOTICE`). DD_OK.
fn cover_screen(cpu: &mut Cpu, id: u32, notice: Option<(u32, u32)>) -> Option<u32> {
    match fullscreen_vars(cpu, id, WINDOW_FULLSCREEN) {
        Some(mut vars) => {
            if let Some((wparam, lparam)) = notice {
                vars.resize(NOTICE, 0);
                vars.extend([wparam, lparam]);
            }
            task::start(cpu, task::DD_ACTIVATE, vars, 0)
        }
        None => user32::sysparams::send_notice(cpu, notice),
    }
}

/// The variables of the task `kind` (`WINDOW_FULLSCREEN` or
/// `WINDOW_EXCLUSIVE`) that makes the window of the object `id` cover the
/// screen, or None when it would change nothing, the level doesn't ask
/// for it, or there is no such object.
fn fullscreen_vars(cpu: &mut Cpu, id: u32, kind: u32) -> Option<Vec<u32>> {
    let d = ddraw(cpu, id)?;
    // MakeFullscreen asks whether the focus window is the foreground
    // one. A level without a device window makes the window of exclusive
    // mode the focus window as well.
    let device_window = DDSCL_SETDEVICEWINDOW | DDSCL_CREATEDEVICEWINDOW;
    let focus = if d.level & device_window != 0 { d.focus } else { d.hwnd };
    let (level, hwnd) = (d.level, d.hwnd);
    if level & DDSCL_EXCLUSIVE == 0 || level & DDSCL_NOWINDOWCHANGES != 0 {
        return None;
    }
    window_vars(cpu, hwnd, focus, kind)
}

/// The variables of the task `kind` that makes the window `hwnd` cover
/// the screen, the focus window being `focus`, or None when it would
/// change nothing.
fn window_vars(cpu: &mut Cpu, hwnd: u32, focus: u32, kind: u32) -> Option<Vec<u32>> {
    use user32::window::{WS_EX_TOPMOST, WS_MAXIMIZE, WS_VISIBLE};
    let (w, h) = user32::sysparams::screen_size(cpu);
    let user = &cpu.bus.win32.user;
    let (top, focus) = (user.top_level(hwnd), user.top_level(focus));
    let screen = crate::win32::gdi32::Rect::new(0, 0, w, h);
    // The task would change nothing: the window covers the screen, and
    // either the focus window isn't the foreground one, or the window is
    // shown, not maximized, and topmost at the top of the z-order
    // already.
    let done = user.window(top).is_none_or(|win| {
        let placed = win.style & (WS_VISIBLE | WS_MAXIMIZE) == WS_VISIBLE
            && win.ex_style & WS_EX_TOPMOST != 0
            && user.top_levels().first() == Some(&top);
        win.rect == screen && (placed || user.foreground_window() != focus)
    });
    if done {
        return None;
    }
    Some(vec![kind, top, w as u32, h as u32, focus])
}

/// Direct3D 8's device of full screen has the mode it asked for: its
/// device window `window` is made to cover the screen, and while the
/// focus window `focus` is the foreground one shown, topmost and not
/// maximized, as DirectDraw does with its window of exclusive mode
/// (`activate_step`). CreateDevice (`activate`) first activates the
/// focus window. Wine's d3d8 tests (test_window_style) find the device
/// window's rectangle the screen's on Windows after CreateDevice, shown
/// and topmost, and the focus window's style and rectangle as they
/// were; test_wndproc has the device window sent WM_WINDOWPOSCHANGING,
/// WM_MOVE and WM_SIZE. A game that made its window at another size
/// before it took a larger mode has the mouse's messages of the whole
/// screen only then. DD_OK.
pub fn cover_screen_with(cpu: &mut Cpu, window: u32, focus: u32, activate: bool) -> Option<u32> {
    let vars = if activate {
        Some(vec![WINDOW_DEVICE, window, 0, 0, focus])
    } else {
        device_vars(cpu, window, focus)
    };
    match vars {
        Some(vars) => task::start(cpu, task::DD_ACTIVATE, vars, 0),
        None => Some(DD_OK),
    }
}

/// The variables of the task that makes Direct3D 8's device window
/// `window` cover the screen, the focus window `focus` in `FILTERED`, or
/// None when it would change nothing.
fn device_vars(cpu: &mut Cpu, window: u32, focus: u32) -> Option<Vec<u32>> {
    let mut vars = window_vars(cpu, window, focus, WINDOW_FULLSCREEN)?;
    vars.resize(FILTERED, 0);
    vars.push(focus);
    Some(vars)
}

/// RestoreDisplayMode(this).
pub fn restore_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    restore_mode_telling(cpu, args, ModeNotice::Sent)
}

/// `restore_display_mode` for Direct3D 8's device, which gives the mode
/// back in the middle of Reset and Release, where no task can start:
/// the WM_DISPLAYCHANGE is posted (`set_display_mode_posted`).
pub fn restore_display_mode_posted(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    restore_mode_telling(cpu, args, ModeNotice::Posted)
}

/// `restore_display_mode`'s work, the windows told as `how` says.
fn restore_mode_telling(cpu: &mut Cpu, args: &[u32], how: ModeNotice) -> Option<u32> {
    let (_, id) = hr!(ddraw_of(cpu, args[0]));
    let card = is_card(cpu, id);
    let exclusive = exclusive_of(cpu, card);
    if exclusive != 0 && exclusive != id {
        return Some(DDERR_NOEXCLUSIVEMODE);
    }
    if card {
        if state(cpu).card.owner == id {
            voodoo::close(cpu);
        }
        return Some(DD_OK);
    }
    // With no mode of DirectDraw's to give back, the window stays as it
    // is.
    let changed = display::owns_display(cpu);
    // While its window is away the object still gets its mode back then
    // (`probe-ddraw-deactivate`).
    if let Some(d) = ddraw(cpu, id).filter(|d| !*d.deactivated) {
        *d.own_mode = (0, 0, 0);
    }
    let (_, notice) = changing_mode(cpu, how, display::restore);
    if !changed {
        return Some(DD_OK);
    }
    cover_screen(cpu, id, notice)
}

/// The desktop's mode is back (`display::restore`): no object's mode
/// was changed by another one's any more (TestCooperativeLevel).
pub(super) fn modes_restored(cpu: &mut Cpu) {
    for other in state(cpu).ids(|o| o.ddraw.is_some()) {
        if let Some(d) = ddraw(cpu, other) {
            d.mode_changed = false;
        }
    }
}

/// Put the palette of the primary surface the object `id` made in the
/// DAC, if it has one and DirectDraw has the display.
fn show_primary_palette(cpu: &mut Cpu, id: u32) {
    let s = state(cpu);
    let pal = s
        .ids(|o| {
            o.owner == id
                && o.surface
                    .as_ref()
                    .is_some_and(|t| t.is_primary() && t.palette != 0)
        })
        .first()
        .and_then(|&p| s.surface(p))
        .map_or(0, |t| t.palette);
    if pal != 0 {
        super::palette::show(cpu, pal);
    }
}

/// GetDisplayMode(this, desc).
pub fn get_display_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, desc] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(ddraw_of(cpu, this));
    if desc == 0 || !cpu.bus.guest_probe(desc, 4, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let size = cpu.bus.guest_read_32(desc);
    if !matches!(size, 108 | 124) {
        return Some(DDERR_INVALIDPARAMS);
    }
    // Windows writes the caller's buffer size, while dwSize reports
    // the structure size associated with the interface version.
    let reported_size = if super::version(vtable) >= 4 { 124 } else { 108 };
    if !cpu.bus.guest_probe(desc, size as usize, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let (w, h, bpp, pitch) = if is_card(cpu, id) {
        voodoo::current(cpu)
    } else {
        display::current(cpu)
    };
    let format = surface::rgb_format(bpp);
    let d = surface::Desc {
        flags: surface::DDSD_HEIGHT
            | surface::DDSD_WIDTH
            | surface::DDSD_PITCH
            | surface::DDSD_PIXELFORMAT
            | surface::DDSD_REFRESHRATE,
        width: w,
        height: h,
        pitch,
        refresh: 0,
        format,
        ..surface::Desc::default()
    };
    d.write(cpu, desc, size);
    cpu.bus.guest_write_32(desc, reported_size);
    Some(DD_OK)
}

// Capabilities.

const DDCAPS_BLT: u32 = 0x40;
const DDCAPS_BLTSTRETCH: u32 = 0x200;
const DDCAPS_GDI: u32 = 0x400;
const DDCAPS_PALETTE: u32 = 0x8000;
const DDCAPS_READSCANLINE: u32 = 0x2_0000;
const DDCAPS_COLORKEY: u32 = 0x40_0000;
const DDCAPS_BLTCOLORFILL: u32 = 0x400_0000;
const DDCAPS_CANCLIP: u32 = 0x2000_0000;
const DDCAPS_CANCLIPSTRETCHED: u32 = 0x4000_0000;
const DDCAPS_CANBLTSYSMEM: u32 = 0x8000_0000;
const DDCAPS2_NOPAGELOCKREQUIRED: u32 = 0x800;
const DDCAPS2_WIDESURFACES: u32 = 0x1000;
const DDCAPS2_CANRENDERWINDOWED: u32 = 0x8_0000;
const DDCAPS2_PRIMARYGAMMA: u32 = 0x2_0000;
const DDCKEYCAPS_DESTBLT: u32 = 0x1;
const DDCKEYCAPS_SRCBLT: u32 = 0x200;
/// Stretching and shrinking in both directions, by whole and other
/// factors, and mirroring.
const DDFXCAPS: u32 =
    0x40 | 0x80 | 0x400 | 0x800 | 0x1000 | 0x2000 | 0x4000 | 0x8000 | 0x1_0000 | 0x2_0000;
const DDPCAPS_8BIT: u32 = 0x4;
const DDPCAPS_PRIMARYSURFACE: u32 = 0x10;

/// The sizes of DDCAPS: DirectX 1's and 2's, 3's, 5's, and 6's and 7's.
/// DirectDraw on Windows 98 SE takes all of them, the first too: Intel
/// RDX's DMIX.DLL asks for its caps in one of 172 bytes.
const CAPS_DX1: u32 = 172;
const CAPS_DX3: u32 = 316;
const CAPS_DX5: u32 = 364;
const CAPS_DX6: u32 = 380;

const DDCAPS_3D: u32 = 0x1;
const DDCAPS_ZBLTS: u32 = 0x8_0000;
const DDCAPS_BLTDEPTHFILL: u32 = 0x1000_0000;
const DDSCAPS_3DDEVICE: u32 = 0x2000;

/// Write a DDCAPS at `at`, of the size its dwSize says: the hardware's
/// (`hal`) or the emulation's, of the display or of the 3dfx device's
/// card (`card`), which has no palettes or GDI. `d3d` is the card
/// Direct3D's HAL draws with on the object, if it has one there: the
/// hardware's caps then say 3D, textures and Z buffers.
fn write_caps(
    cpu: &mut Cpu,
    at: u32,
    hal: bool,
    card: bool,
    d3d: Option<super::d3d::hal::Kind>,
) -> Result<(), u32> {
    if !cpu.bus.guest_probe(at, 4, false) {
        return Err(DDERR_INVALIDPARAMS);
    }
    let size = cpu.bus.guest_read_32(at);
    if ![CAPS_DX1, CAPS_DX3, CAPS_DX5, CAPS_DX6].contains(&size)
        || !cpu.bus.guest_probe(at, size as usize, true)
    {
        return Err(DDERR_INVALIDPARAMS);
    }
    cpu.bus.guest_fill(at + 4, size as usize - 4, 0);
    let mut caps = DDCAPS_BLT
        | DDCAPS_BLTSTRETCH
        | DDCAPS_GDI
        | DDCAPS_PALETTE
        | DDCAPS_COLORKEY
        | DDCAPS_BLTCOLORFILL
        | DDCAPS_CANCLIP
        | DDCAPS_CANCLIPSTRETCHED
        | DDCAPS_CANBLTSYSMEM
        | if hal { DDCAPS_READSCANLINE } else { 0 };
    let mut caps2 = DDCAPS2_NOPAGELOCKREQUIRED | DDCAPS2_WIDESURFACES | DDCAPS2_CANRENDERWINDOWED;
    // The primary surface's gamma control sets the display's ramp
    // (`gamma::set_gamma_ramp`), which the 3dfx device's card has no
    // part in.
    if hal && !card && crate::win32::screen::adapter_has_gamma_ramp(cpu) {
        caps2 |= DDCAPS2_PRIMARYGAMMA;
    }
    let ckey = DDCKEYCAPS_SRCBLT | DDCKEYCAPS_DESTBLT;
    let (total, free) = match (hal, card) {
        (false, _) => (0, 0),
        (true, false) => super::d3d::hal::voodoo::video_memory(cpu),
        (true, true) => voodoo::video_memory(cpu),
    };
    let mut surface_caps = surface::DDSCAPS_BACKBUFFER
        | surface::DDSCAPS_COMPLEX
        | surface::DDSCAPS_FLIP
        | surface::DDSCAPS_FRONTBUFFER
        | surface::DDSCAPS_OFFSCREENPLAIN
        | surface::DDSCAPS_PALETTE
        | surface::DDSCAPS_PRIMARYSURFACE
        | surface::DDSCAPS_SYSTEMMEMORY
        | surface::DDSCAPS_VISIBLE
        | if hal {
            surface::DDSCAPS_VIDEOMEMORY | surface::DDSCAPS_LOCALVIDMEM
        } else {
            0
        };
    let mut palette_caps = DDPCAPS_8BIT | DDPCAPS_PRIMARYSURFACE;
    if card {
        caps &= !(DDCAPS_GDI | DDCAPS_PALETTE);
        caps2 &= !DDCAPS2_CANRENDERWINDOWED;
        surface_caps &= !surface::DDSCAPS_PALETTE;
        palette_caps = 0;
    }
    // A driver with a Direct3D HAL sets DDCAPS_3D, and a program that
    // looks for 3D hardware by that bit (Nocturne's renderers do) finds
    // none without it. Its surface caps have textures with mipmaps, 3D
    // devices and Z buffers, and dwZBufferBitDepths the depths of the Z
    // buffers it makes, as its device description gives them.
    let mut z_depths = 0;
    if hal && let Some(kind) = d3d {
        caps |= DDCAPS_3D | DDCAPS_ZBLTS | DDCAPS_BLTDEPTHFILL;
        surface_caps |= DDSCAPS_3DDEVICE
            | surface::DDSCAPS_ZBUFFER
            | surface::DDSCAPS_TEXTURE
            | surface::DDSCAPS_MIPMAP;
        z_depths = super::d3d::hal::description(kind).z_depths;
    }
    let w = |cpu: &mut Cpu, offset: u32, value: u32| cpu.bus.guest_write_32(at + offset, value);
    w(cpu, 0x04, caps);
    w(cpu, 0x08, caps2);
    w(cpu, 0x0C, ckey);
    w(cpu, 0x10, DDFXCAPS);
    w(cpu, 0x18, palette_caps);
    w(cpu, 0x38, z_depths);
    w(cpu, 0x3C, total);
    w(cpu, 0x40, free);
    w(cpu, 0x60, 4);
    // SRCCOPY's bit among the ROPs, for each kind of blit.
    let rop_word = 4 * (0xCC / 32);
    let rop_bit = 1 << (0xCC % 32);
    w(cpu, 0x64 + rop_word, rop_bit);
    w(cpu, 0x84, surface_caps);
    if size == CAPS_DX1 {
        // DirectX 1's ends before the caps of blits between system and
        // video memory.
        return Ok(());
    }
    for rops in [0xB8, 0xE4, 0x110] {
        w(cpu, rops + rop_word, rop_bit);
    }
    for (caps_at, ckey_at, fx_at) in [
        (0xAC, 0xB0, 0xB4),
        (0xD8, 0xDC, 0xE0),
        (0x104, 0x108, 0x10C),
    ] {
        w(cpu, caps_at, caps);
        w(cpu, ckey_at, ckey);
        w(cpu, fx_at, DDFXCAPS);
    }
    if size >= CAPS_DX5 {
        w(cpu, 0x138, caps2);
    }
    if size >= CAPS_DX6 {
        w(cpu, 0x16C, surface_caps);
    }
    Ok(())
}

/// GetCaps(this, driver caps, emulation caps).
pub fn get_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, hal, hel] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(ddraw_of(cpu, this));
    if hal == 0 && hel == 0 {
        return Some(DDERR_INVALIDPARAMS);
    }
    let card = is_card(cpu, id);
    // The card EnumDevices lists Direct3D's HAL device for.
    let d3d = super::d3d::hal::card(cpu, id).map(|offer| offer.kind);
    if hal != 0 {
        hr!(write_caps(cpu, hal, true, card, d3d));
    }
    if hel != 0 {
        hr!(write_caps(cpu, hel, false, card, d3d));
    }
    Some(DD_OK)
}

/// GetAvailableVidMem(this, caps, total, free).
pub fn get_available_vid_mem(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, caps, total_at, free_at] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(ddraw_of(cpu, this));
    if caps == 0 || !cpu.bus.guest_probe(caps, 4, false) {
        return Some(DDERR_INVALIDPARAMS);
    }
    let texture = cpu.bus.guest_read_32(caps) & surface::DDSCAPS_TEXTURE != 0;
    let (total, free) = if is_card(cpu, id) && texture {
        voodoo::texture_memory(cpu, &[])
    } else if is_card(cpu, id) {
        voodoo::video_memory(cpu)
    } else {
        super::d3d::hal::voodoo::video_memory(cpu)
    };
    if total_at != 0 && !com::write_out(cpu, total_at, total) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if free_at != 0 && !com::write_out(cpu, free_at, free) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(DD_OK)
}

/// GetFourCCCodes(this, count, codes): there are none.
pub fn get_four_cc_codes(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    hr!(ddraw_of(cpu, this));
    if !com::write_out(cpu, count, 0) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(DD_OK)
}

/// GetDeviceIdentifier(this, identifier, flags): DDDEVICEIDENTIFIER, or
/// IDirectDraw7's DDDEVICEIDENTIFIER2 with the WHQL level after it.
pub fn get_device_identifier(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, at, flags] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (vtable, id) = hr!(ddraw_of(cpu, this));
    let size = if vtable == V_DD7 { 1068 } else { 1064 };
    if flags & !1 != 0 || at == 0 || !cpu.bus.guest_probe(at, size, true) {
        return Some(DDERR_INVALIDPARAMS);
    }
    cpu.bus.guest_fill(at, size, 0);
    if is_card(cpu, id)
        && let Some(device) = voodoo::device(cpu)
    {
        // The driver's name and description, and 3dfx's PCI IDs.
        let name = device.name.strip_suffix(b"\0").unwrap_or(device.name);
        cpu.bus.guest_write_bytes(at, name);
        cpu.bus.guest_write_bytes(at + name.len() as u32, b".drv");
        cpu.bus.guest_write_bytes(at + 512, device.description);
        cpu.bus.guest_write_32(at + 1024, 1998);
        cpu.bus.guest_write_32(at + 1028, 4 << 16 | 10);
        let model = voodoo::pci_device(cpu);
        cpu.bus.guest_write_32(at + 1032, 0x121A);
        cpu.bus.guest_write_32(at + 1036, model);
        return Some(DD_OK);
    }
    super::super::identity::write(cpu, at);
    Some(DD_OK)
}

// The display's timing.

/// The timing of the display of the DirectDraw object `id`, and the
/// time now: the add-on card's while the 3dfx device's mode shows, the
/// display adapter's otherwise.
fn timing(cpu: &mut Cpu, id: u32) -> (crate::video::crt::CrtTiming, u64) {
    if is_card(cpu, id)
        && let Some(t) = voodoo::timing(cpu)
    {
        return t;
    }
    display::timing(cpu)
}

/// The display's lines and the line the beam is on, in the mode's
/// lines (a small mode's of the display adapter are shown twice).
fn scan(cpu: &mut Cpu, id: u32) -> (u32, bool) {
    let (t, now) = timing(cpu, id);
    let (line, _) = t.position(now);
    let scale = if is_card(cpu, id) && voodoo::timing(cpu).is_some() {
        1
    } else {
        crate::win32::screen::line_scale(cpu)
    };
    let in_blank = line >= t.display;
    (line / scale, in_blank)
}

/// GetMonitorFrequency(this, out).
pub fn get_monitor_frequency(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(ddraw_of(cpu, args[0]));
    let (timing, _) = timing(cpu, id);
    let hz = timing.hz().round() as u32;
    if !com::write_out(cpu, args[1], hz) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(DD_OK)
}

/// GetScanLine(this, out).
pub fn get_scan_line(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(ddraw_of(cpu, args[0]));
    let (line, in_blank) = scan(cpu, id);
    if !com::write_out(cpu, args[1], line) {
        return Some(DDERR_INVALIDPARAMS);
    }
    Some(if in_blank {
        DDERR_VERTICALBLANKINPROGRESS
    } else {
        DD_OK
    })
}

/// GetVerticalBlankStatus(this, out).
pub fn get_vertical_blank_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (_, id) = hr!(ddraw_of(cpu, args[0]));
    let (timing, now) = timing(cpu, id);
    let blank = timing.status(now) & 0x08 != 0;
    if !com::write_out(cpu, args[1], blank as u32) {
        return Some(DDERR_INVALIDPARAMS);
    }
    if *cpu.bus.observe.on {
        // A proved polling loop can omit passes up to the next change
        // of this bit. Both rising and falling edges are observable.
        let next = if blank {
            timing.next_status_change(now, 0x08)
        } else {
            timing.next_retrace(now)
        };
        let until = cpu.bus.clock.icount_at_ns(next);
        crate::idle::pure_call(cpu, Some(until));
        crate::idle::reads_arguments(cpu);
    }
    Some(DD_OK)
}

const DDWAITVB_BLOCKBEGIN: u32 = 1;
const DDWAITVB_BLOCKBEGINEVENT: u32 = 2;
const DDWAITVB_BLOCKEND: u32 = 4;

/// WaitForVerticalBlank(this, flags, event): the thread waits for the
/// next vertical retrace to begin, or for the next frame's picture to
/// begin after it, and holds the system's lock meanwhile.
pub fn wait_for_vertical_blank(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, flags, _] = args[..] else {
        return Some(DDERR_INVALIDPARAMS);
    };
    let (_, id) = hr!(ddraw_of(cpu, this));
    let (timing, now) = timing(cpu, id);
    let until = match flags {
        DDWAITVB_BLOCKBEGIN => timing.next_retrace(now),
        DDWAITVB_BLOCKEND => timing.next_display(now),
        DDWAITVB_BLOCKBEGINEVENT => return Some(DDERR_UNSUPPORTED),
        _ => return Some(DDERR_INVALIDPARAMS),
    };
    super::system_lock::hold_in_wait(cpu);
    let result = wait_until(cpu, until, DD_OK);
    if result.is_some() {
        let tid = user32::current_tid(cpu);
        super::system_lock::wait_ended(&mut cpu.bus.win32, tid);
    }
    result
}

/// Make the thread wait until the clock's `until` nanoseconds, the
/// method then returning `result`.
pub fn wait_until(cpu: &mut Cpu, until: u64, result: u32) -> Option<u32> {
    let deadline = until.div_ceil(1000);
    if deadline <= cpu.bus.clock.now_micros() {
        return Some(result);
    }
    cpu.set_eax(result);
    thread::block(
        cpu,
        Wait {
            deadline: Some(deadline),
            timeout_result: result,
            ..Wait::default()
        },
    );
    None
}

crate::state_fields!(DirectDraw {
    initialized,
    level,
    hwnd,
    focus,
    mode_changed,
    card,
    proc,
    level_v1,
    deactivated,
    own_mode
});
