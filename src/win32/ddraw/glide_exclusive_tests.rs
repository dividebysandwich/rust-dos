//! Tests of DirectDraw's exclusive mode around Glide's use of a Voodoo3's
//! display (`take`, `give_back`, `resume_exclusive`), as Test Drive 4
//! uses them (#3325): exclusive mode, Glide, grSstControl giving the
//! display back, then an 8-bit mode and a palette through the same
//! DirectDraw object.

use super::*;
use crate::exec::{NoHook, run_batch};
use crate::video::adapter::{Adapter, VideoSetup};
use crate::voodoo::Board;
use crate::win32::ddraw::directdraw::{
    DDSCL_EXCLUSIVE, DDSCL_FULLSCREEN, DDSCL_NORMAL, DirectDraw, set_display_mode,
};
use crate::win32::ddraw::palette::Palette;
use crate::win32::ddraw::{
    DDERR_NOEXCLUSIVEMODE, Object, V_DD1, V_PALETTE, V_SURFACE1, add_object, iface,
};
use rust_dos_pe::{self as pe, Builder};

const BASE: u32 = 0x40_0000;
const FULL: u32 = DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN;
/// CreatePalette's DDPCAPS_8BIT.
const DDPCAPS_8BIT: u32 = 0x4;

/// A machine with a Voodoo3 as its display, in a Win32 program that
/// only spins.
fn machine(test: &str) -> Box<Cpu> {
    let mut b = Builder::exe(BASE);
    b.subsystem(pe::SUBSYSTEM_CONSOLE);
    let flags = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let code = b.section(".text", &[0xEB, 0xFE], flags);
    b.entry(code);
    let dir = crate::test_dir::path(&format!("ddraw-glide-exclusive-{test}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("T.EXE"), b.build()).unwrap();
    let mut cpu = Cpu::new(dir);
    crate::video::bios::install(
        &mut cpu.bus,
        VideoSetup {
            adapter: Adapter::Voodoo3,
            ..Default::default()
        },
    );
    cpu.bus.configure_voodoo(Some(Board::Voodoo3));
    cpu.bus.win32.enabled = true;
    cpu.host_console = Some(Default::default());
    cpu.load_shell();
    assert!(cpu.load_executable("T.EXE", None));
    for _ in 0..400 {
        cpu.bus.start_batch(cpu.bus.clock.icount + 100_000);
        run_batch(&mut cpu, &mut NoHook, false);
        if cpu.cr0 & 0x8000_0001 == 0x8000_0001 && cpu.eip() == BASE + code {
            cpu.bus.guest_paging = Some(cpu.guest_paging(true));
            return cpu;
        }
    }
    panic!("the program didn't start, at {:X}", cpu.eip());
}

/// A DirectDraw object of the display at the cooperative `level`.
fn ddraw(cpu: &mut Cpu, level: u32) -> u32 {
    add_object(
        cpu,
        Object {
            ddraw: Some(DirectDraw {
                initialized: true,
                level,
                ..Default::default()
            }),
            ..Default::default()
        },
    )
}

/// Glide's mode is Windows' screen on a Voodoo3, as 3dfx's Glide 2 sets
/// it through DirectDraw (fixtures/probe-glide-screen): Game, Net &
/// Match! places its pointer by GetSystemMetrics, and with the desktop's
/// 800x600 there it couldn't reach the right and bottom fifth of its
/// 640x480 menu. A smaller mode than the desktop's and a larger one.
#[test]
fn glides_mode_is_the_size_of_windows_screen() {
    use crate::win32::gdi32::surface;
    use crate::win32::user32::sysparams::{self, display_mode, screen_size};
    let mut cpu = machine("screen-size");
    let desktop = (800, 600, 16);
    sysparams::set_display_mode(&mut cpu, Some(desktop));
    assert_eq!(display_mode(&cpu), desktop);
    for (w, h) in [(640, 480), (1024, 768)] {
        take(&mut cpu, w, h, 16, 60).unwrap();
        let (sw, sh) = (w as i32, h as i32);
        assert_eq!(screen_size(&cpu), (sw, sh));
        assert_eq!(surface::screen(&cpu).0, sw);
        let mouse = &cpu.bus.mouse;
        assert_eq!((mouse.max_x, mouse.max_y), (sw - 1, sh - 1));
        assert!(crate::win32::screen::gdi_mode(&cpu).is_none(), "GDI draws");
        give_back(&mut cpu);
        assert_eq!(display_mode(&cpu), desktop);
    }
}

/// A game with DirectDraw menus in the size and depth of its Glide mode:
/// the screen's mode stays the same as the menus' takes the display from
/// Glide's, but GDI's windows weren't on Glide's picture, so they have to
/// paint again.
#[test]
fn the_windows_paint_again_in_a_mode_like_glides() {
    use crate::win32::gdi32::Rect;
    use crate::win32::user32::{self, DESKTOP, Window, sysparams, window};
    let mut cpu = machine("repaint");
    sysparams::set_display_mode(&mut cpu, Some((800, 600, 16)));
    user32::paint::ensure_desktop(&mut cpu);
    let rect = Rect::new(0, 0, 640, 480);
    let user = user32::user(&mut cpu);
    let hwnd = user
        .new_window(Window {
            tid: 1,
            style: window::WS_VISIBLE,
            parent: DESKTOP,
            rect,
            client: rect,
            ..Window::default()
        })
        .unwrap();
    user.window_mut(DESKTOP).unwrap().children.push(hwnd);
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    let to_paint = |cpu: &Cpu| !cpu.bus.win32.user.window(hwnd).unwrap().update.is_empty();
    assert!(!to_paint(&cpu), "Glide's picture isn't GDI's");
    assert_eq!(set_mode(&mut cpu, dd, 640, 480, 16), DD_OK);
    assert!(to_paint(&cpu));
}

#[test]
fn exclusive_mode_resumes_when_glide_gives_the_display_back() {
    let mut cpu = machine("resume");
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    assert_eq!(state(&mut cpu).display.exclusive, 0, "Glide's display");
    give_back(&mut cpu);
    assert_eq!(state(&mut cpu).display.exclusive, dd);

    // The palette of the 8-bit mode set then goes in the DAC whole.
    assert_eq!(set_mode(&mut cpu, dd, 640, 480, 8), DD_OK);
    let entries: Vec<u8> = (0..256u32)
        .flat_map(|i| [i as u8, 255 - i as u8, 0x40, 0])
        .collect();
    let pal = add_object(
        &mut cpu,
        Object {
            owner: dd,
            palette: Some(Palette {
                caps: DDPCAPS_8BIT,
                entries,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let pal = iface(&mut cpu, pal, V_PALETTE);
    super::super::palette::show(&mut cpu, pal);
    let want = super::super::palette::colors(&mut cpu, pal).unwrap();
    assert_eq!(crate::win32::screen::colors(&cpu), want);
}

/// A primary surface of the DirectDraw object `dd` in the mode `w` x `h`
/// x `bpp`, in video memory, with the palette interface `palette` (0
/// for none): its id.
fn primary(cpu: &mut Cpu, dd: u32, (w, h, bpp): (u32, u32, u32), palette: u32) -> u32 {
    let format = super::super::Format {
        bits: bpp,
        ..Default::default()
    };
    add_object(
        cpu,
        Object {
            owner: dd,
            surface: Some(super::super::surface::Surface {
                caps: [super::super::surface::DDSCAPS_PRIMARYSURFACE, 0, 0, 0],
                width: w,
                height: h,
                pitch: w * bpp / 8,
                format,
                memory: super::super::surface::MEM_VIDEO,
                palette,
                ..Default::default()
            }),
            ..Default::default()
        },
    )
}

/// Restore on the surface `id`.
fn restore_primary(cpu: &mut Cpu, id: u32) -> Option<u32> {
    let this = iface(cpu, id, V_SURFACE1);
    super::super::surface::restore(cpu, &[this])
}

/// Apache Longbow (#3765): exclusive mode and an 8-bit mode with its
/// primary surface and palette, Glide's display over them, then
/// grSstControl giving the display back. The display has the primary's
/// mode again, its palette in the DAC, and Restore brings it back.
#[test]
fn the_display_takes_the_primarys_mode_again_when_glide_gives_it_back() {
    let mut cpu = machine("primary");
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    assert_eq!(set_mode(&mut cpu, dd, 640, 480, 8), DD_OK);
    let entries: Vec<u8> = (0..256u32)
        .flat_map(|i| [i as u8, 0x20, 255 - i as u8, 0])
        .collect();
    let pal = add_object(
        &mut cpu,
        Object {
            owner: dd,
            palette: Some(Palette {
                caps: DDPCAPS_8BIT,
                entries,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let pal = iface(&mut cpu, pal, V_PALETTE);
    let surface = primary(&mut cpu, dd, (640, 480, 8), pal);
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    assert!(state(&mut cpu).surface(surface).unwrap().lost.get());
    give_back(&mut cpu);
    assert!(!glide_has_display(&mut cpu));
    assert_eq!(state(&mut cpu).display.mode, (640, 480, 8));
    assert_eq!(state(&mut cpu).display.mode_owner, dd);
    assert_eq!(state(&mut cpu).display.exclusive, dd);
    assert_eq!(current(&mut cpu).2, 8);
    let want = super::super::palette::colors(&mut cpu, pal).unwrap();
    assert_eq!(crate::win32::screen::colors(&cpu), want);
    assert_eq!(restore_primary(&mut cpu, surface), Some(DD_OK));
}

/// A primary made in the desktop's mode, which the object didn't set:
/// the desktop's mode comes back, repainted, as without a primary, and
/// Restore finds the primary's mode in it.
#[test]
fn a_primary_in_the_desktops_mode_gets_the_desktop_back() {
    let mut cpu = machine("desktop-primary");
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    let d = crate::win32::screen::desktop(&cpu);
    let surface = primary(&mut cpu, dd, (d.width, d.height, d.bpp), 0);
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    give_back(&mut cpu);
    assert!(!glide_has_display(&mut cpu));
    assert_eq!(state(&mut cpu).display.mode, (0, 0, 0));
    assert_eq!(state(&mut cpu).display.exclusive, dd);
    assert_eq!(restore_primary(&mut cpu, surface), Some(DD_OK));
}

#[test]
fn exclusive_mode_resumes_when_a_mode_ends_glides_display() {
    let mut cpu = machine("mode");
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    assert_eq!(set_mode(&mut cpu, dd, 640, 480, 8), DD_OK);
    assert_eq!(state(&mut cpu).display.exclusive, dd);
}

#[test]
fn an_object_that_took_exclusive_mode_meanwhile_keeps_it() {
    let mut cpu = machine("meanwhile");
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    let other = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = other;
    give_back(&mut cpu);
    assert_eq!(state(&mut cpu).display.exclusive, other);
}

/// The object that has exclusive mode again when Glide's display ends
/// keeps any other from setting a mode over it, as in exclusive mode.
#[test]
fn another_object_sets_no_mode_over_glides_display() {
    let mut cpu = machine("other");
    let dd = ddraw(&mut cpu, FULL);
    state(&mut cpu).display.exclusive = dd;
    let other = ddraw(&mut cpu, DDSCL_NORMAL);
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    let this = iface(&mut cpu, other, V_DD1);
    let hr = set_display_mode(&mut cpu, &[this, 640, 480, 8]);
    assert_eq!(hr, Some(DDERR_NOEXCLUSIVEMODE));
    assert!(glide_has_display(&mut cpu));
    assert_eq!(state(&mut cpu).display.exclusive, 0);
}

#[test]
fn an_object_that_left_exclusive_mode_stays_out_of_it() {
    let mut cpu = machine("left");
    ddraw(&mut cpu, DDSCL_NORMAL);
    take(&mut cpu, 640, 480, 16, 60).unwrap();
    give_back(&mut cpu);
    assert_eq!(state(&mut cpu).display.exclusive, 0);
}
