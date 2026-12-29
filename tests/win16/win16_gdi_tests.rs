//! Win16's GDI: what Windows 3.1 programs get from its functions on the
//! built-in Windows. The programs are made byte by byte
//! (tests/common/win16).

use crate::win16;

use rust_dos::config::DesktopDepth;
use rust_dos::cpu::CpuModel;
use rust_dos::win32::shims::{Shim, Shims};
use win16::{CODE, Code, program, run, run_command, run_with};

/// USER's ordinals.
const CREATE_WINDOW: u16 = 41;
const SHOW_WINDOW: u16 = 42;
const DESTROY_WINDOW: u16 = 53;
const GET_DC: u16 = 66;
const SELECT_PALETTE: u16 = 282;

/// KERNEL's ordinals.
const GET_MODULE_USAGE: u16 = 48;
const LOAD_LIBRARY: u16 = 95;
const FREE_LIBRARY: u16 = 96;

/// GDI's ordinals.
const ADD_FONT_RESOURCE: u16 = 119;
const REMOVE_FONT_RESOURCE: u16 = 136;
const CREATE_COMPATIBLE_DC: u16 = 52;
const CREATE_FONT: u16 = 56;
const GET_CHAR_ABC_WIDTHS: u16 = 307;
const GET_OUTLINE_TEXT_METRICS: u16 = 308;
const GET_GLYPH_OUTLINE: u16 = 309;
const GET_FONT_DATA: u16 = 311;
const GET_KERNING_PAIRS: u16 = 332;
const CREATE_SCALABLE_FONT_RESOURCE: u16 = 310;
const CREATE_PALETTE: u16 = 360;
const GDI_SELECT_PALETTE: u16 = 361;
const REALIZE_DEFAULT_PALETTE: u16 = 365;
const IS_DC_CURRENT_PALETTE: u16 = 412;

const SW_MINIMIZE: u16 = 6;

/// WS_POPUP | WS_VISIBLE.
const POPUP: u32 = 0x9000_0000;

/// End the program with exit code `fail` unless AX is `value`.
fn expect_ax(code: &mut Code, value: u16, fail: u8) {
    let [lo, hi] = value.to_le_bytes();
    code.emit(&[
        0x3D, lo, hi, // cmp ax,value
        0x74, 0x06, // je over the exit
        0xB0, fail, // mov al,fail
    ])
    .exit_al();
}

/// IsDCCurrentPalette(DI): what AX must be.
fn expect_current(code: &mut Code, value: u16, fail: u8) {
    code.emit(&[0x57]) // push di
        .call("GDI", IS_DC_CURRENT_PALETTE);
    expect_ax(code, value, fail);
}

/// SelectPalette(DI, the palette at [BP+at], background).
fn select(code: &mut Code, at: u8, background: u16) {
    select_with(code, ("USER", SELECT_PALETTE), at, background);
}

/// The function `f` (SelectPalette or GDISelectPalette) of DI, the
/// palette at [BP+at] and `background`.
fn select_with(code: &mut Code, f: (&str, u16), at: u8, background: u16) {
    code.emit(&[
        0x57, // push di
        0xFF, 0x76, at, // push word [bp+at]
    ])
    .push(background)
    .call(f.0, f.1);
}

/// A program of the IsDCCurrentPalette tests: a window, in SI, its DC
/// in DI, and palettes A at [BP+2] and B at [BP], both from the same
/// LOGPALETTE, then the code `steps` adds, and exit code 1.
fn palette_program(steps: impl FnOnce(&mut Code)) -> Vec<u8> {
    let mut code = Code::new();
    let class_at = code.here() + 2;
    code.push_far(0);
    let title_at = code.here() + 2;
    code.push_far(0)
        .push((POPUP >> 16) as u16)
        .push(POPUP as u16)
        .push(0)
        .push(0)
        .push(100)
        .push(50)
        .push(0) // no parent
        .push(0) // no menu
        .push(0) // instance
        .push(0)
        .push(0) // no parameter
        .call("USER", CREATE_WINDOW)
        .emit(&[0x8B, 0xF0]) // mov si,ax
        .emit(&[0x50]) // push ax
        .call("USER", GET_DC)
        .emit(&[0x8B, 0xF8]); // mov di,ax
    let mut palette_at = Vec::new();
    for _ in 0..2 {
        palette_at.push(code.here() + 2);
        code.push_far(0).call("GDI", CREATE_PALETTE).emit(&[0x50]); // push ax
    }
    code.emit(&[0x8B, 0xEC]); // mov bp,sp
    steps(&mut code);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let class = code.here();
    code.emit(b"BUTTON\0");
    let title = code.here();
    code.emit(b"\0");
    // LOGPALETTE: version 300h, 2 entries.
    let palette = code.here();
    code.emit(&[0x00, 0x03, 0x02, 0x00]);
    code.emit(&[0x10, 0x20, 0x30, 0x00, 0x40, 0x50, 0x60, 0x00]);
    code.patch(class_at, class);
    code.patch(title_at, title);
    for at in palette_at {
        code.patch(at, palette);
    }
    program(&code, CODE)
}

/// The program of the IsDCCurrentPalette tests: IsDCCurrentPalette
/// after each SelectPalette of A and B, which must answer TRUE where the
/// palette is the foreground one when `palette`, on a palette device,
/// and never otherwise. Exit code 1 when every answer is right, the
/// failing step's code otherwise.
fn current_palette_program(palette: bool) -> Vec<u8> {
    let foreground = palette as u16;
    palette_program(|code| {
        // The DC has the default palette, and no palette is the
        // foreground one yet.
        expect_current(code, 0, 2);
        // A in the foreground.
        select(code, 2, 0);
        expect_current(code, foreground, 3);
        // B in the background: the DC no longer has the foreground
        // palette.
        select(code, 0, 1);
        expect_current(code, 0, 4);
        // A again, in the background: still the foreground palette.
        select(code, 2, 1);
        expect_current(code, foreground, 5);
        // A handle that isn't a DC.
        code.push(0);
        code.call("GDI", IS_DC_CURRENT_PALETTE);
        expect_ax(code, 0, 6);
    })
}

/// The program of the GDISelectPalette tests: GDISelectPalette of A
/// with wBkg FALSE makes it the foreground palette on any display, and
/// USER's SelectPalette of B then does the same only on a palette
/// device (`palette`). Exit codes as `current_palette_program`'s.
fn gdi_select_palette_program(palette: bool) -> Vec<u8> {
    let gdi = ("GDI", GDI_SELECT_PALETTE);
    palette_program(|code| {
        // With wBkg TRUE, A doesn't become the foreground palette.
        select_with(code, gdi, 2, 1);
        expect_current(code, 0, 2);
        // With wBkg FALSE it does.
        select_with(code, gdi, 2, 0);
        expect_current(code, 1, 3);
        // USER's SelectPalette of B in the foreground.
        select(code, 0, 0);
        expect_current(code, palette as u16, 4);
    })
}

/// IsDCCurrentPalette of the memory DC at [BP-at]: what AX must be.
fn expect_current_at(code: &mut Code, at: u8, value: u16, fail: u8) {
    code.emit(&[0xFF, 0x76, 0u8.wrapping_sub(at)]) // push word [bp-at]
        .call("GDI", IS_DC_CURRENT_PALETTE);
    expect_ax(code, value, fail);
}

/// A memory DC, pushed, so at [BP-at] for the `at` the pushes before it
/// make.
fn push_memory_dc(code: &mut Code) {
    code.push(0).call("GDI", CREATE_COMPATIBLE_DC).emit(&[0x50]); // push ax
}

/// How the window with the foreground palette goes.
#[derive(Clone, Copy)]
enum Gone {
    Destroyed,
    Minimized,
    /// RealizeDefaultPalette (GDI.365) is called on its DC instead.
    DefaultRealized,
}

/// The program of the tests of what becomes of the foreground palette:
/// A selected into the window's DC with USER's SelectPalette, and with
/// GDISelectPalette and wBkg FALSE, which makes it the foreground
/// palette on any display; A selected in the background into a memory
/// DC; then the window goes as `gone` says. After it, on a palette
/// device (`palette`), DEFAULT_PALETTE is the foreground palette, as a
/// new memory DC, which holds it, shows; elsewhere A still is. Exit code
/// 1 when every answer is right, the failing step's code otherwise.
fn palette_gone_program(palette: bool, gone: Gone) -> Vec<u8> {
    palette_program(|code| {
        select(code, 2, 0);
        select_with(code, ("GDI", GDI_SELECT_PALETTE), 2, 0);
        // A memory DC at [BP-2] holding A.
        push_memory_dc(code);
        code.emit(&[0xFF, 0x76, 0xFE, 0xFF, 0x76, 0x02]) // push word [bp-2], [bp+2]
            .push(1)
            .call("GDI", GDI_SELECT_PALETTE);
        expect_current_at(code, 2, 1, 2);
        match gone {
            Gone::Destroyed => {
                code.emit(&[0x56]).call("USER", DESTROY_WINDOW); // push si
            }
            Gone::Minimized => {
                code.emit(&[0x56]) // push si
                    .push(SW_MINIMIZE)
                    .call("USER", SHOW_WINDOW);
            }
            Gone::DefaultRealized => {
                code.emit(&[0x57]) // push di
                    .call("GDI", REALIZE_DEFAULT_PALETTE);
                // Windows 98's returns 0 on a palette device, and what AX
                // happens to hold on another.
                if palette {
                    expect_ax(code, 0, 5);
                }
            }
        }
        expect_current_at(code, 2, !palette as u16, 3);
        // A memory DC at [BP-4], with DEFAULT_PALETTE.
        push_memory_dc(code);
        expect_current_at(code, 4, palette as u16, 4);
    })
}

/// The program of the Hell Cab tests: a window with palette A in the
/// background, and a second window, active, with palette B realized in
/// front. The second one is destroyed, so the first, which has a palette,
/// is active. Exit code 1 when DEFAULT_PALETTE is the foreground palette
/// then, 4 when B still is.
fn window_with_a_palette_next_program() -> Vec<u8> {
    palette_program(|code| {
        select(code, 2, 1);
        code.emit(&[0x57]).call("USER", REALIZE_PALETTE); // push di
        // The second window's class and title, jumped over.
        code.emit(&[0xEB, 0x08]); // jmp over
        let class = code.here();
        code.emit(b"BUTTON\0\0")
            .push_far(class)
            .push_far(class + 7)
            .push((POPUP >> 16) as u16)
            .push(POPUP as u16);
        for v in [100, 100, 8, 8, 0, 0, 0, 0, 0] {
            code.push(v);
        }
        code.call("USER", CREATE_WINDOW)
            .emit(&[0x8B, 0xF0, 0x50]) // mov si,ax; push ax
            .call("USER", GET_DC)
            .emit(&[0x8B, 0xF8]); // mov di,ax
        select(code, 0, 0);
        code.emit(&[0x57]).call("USER", REALIZE_PALETTE); // push di
        // A memory DC at [BP-2] holding B.
        push_memory_dc(code);
        code.emit(&[0xFF, 0x76, 0xFE, 0xFF, 0x76, 0x00]) // push word [bp-2], [bp]
            .push(1)
            .call("GDI", GDI_SELECT_PALETTE);
        expect_current_at(code, 2, 1, 3);
        code.emit(&[0x56]).call("USER", DESTROY_WINDOW); // push si
        expect_current_at(code, 2, 0, 4);
    })
}

/// Windows 98 SE leaves the palette of a destroyed window in front when
/// the next window has a palette too; Windows for Workgroups 3.11 doesn't
/// (fixtures/probe-close-palette). Hell Cab, made for Windows 3.1, is black
/// and white after its intro with Windows 98's: its game fix gives its task
/// the shim, and no other program gets it.
#[test]
fn hell_cab_gets_windows_3_1_s_palette_once_a_window_is_destroyed() {
    let mut game = window_with_a_palette_next_program();
    game.resize(375_246, 0);
    let mut other = game.clone();
    other.push(0);
    for (test, file, fixes, win31, want) in [
        ("palette_hell_cab", &game, true, false, 1),
        ("palette_hell_cab_off", &game, false, false, 4),
        ("palette_hell_cab_size", &other, true, false, 4),
        ("palette_hell_cab_win31", &other, true, true, 1),
    ] {
        let (exit, log) = run_command(test, file.clone(), "HELLCAB.EXE", "", |cpu, base| {
            cpu.bus.win32.depth = DesktopDepth::Palette;
            cpu.bus.game_fixes = fixes;
            if win31 {
                cpu.bus.win32.shims = Shims::of(&[Shim::Win31PaletteAtDestroy]);
            }
            std::fs::write(base.join("HELLCAB.EXE"), file).unwrap();
        });
        assert_eq!(exit, want, "{test}\n{log}");
        let fixed = log.contains("[game fix] hell-cab-win31-palette");
        assert_eq!(fixed, test == "palette_hell_cab", "{test}\n{log}");
    }
}

/// Run the program of `palette_gone_program` on a desktop of 256 colours
/// and on one of more: its exit code must be 1.
fn check_palette_gone(test: &str, gone: Gone) {
    let (exit, log) = run_with(test, palette_gone_program(true, gone), |cpu, _| {
        cpu.bus.win32.depth = DesktopDepth::Palette;
    });
    assert_eq!(exit, 1, "{log}");
    let deep = format!("{test}_deep");
    let (exit, log) = run(&deep, palette_gone_program(false, gone));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn destroying_the_window_with_the_foreground_palette_makes_the_default_one_foreground() {
    // Windows 98 SE's DestroyWindow of the active window, which selected
    // a palette on a palette device, calls USER's function at segment
    // 11, 195Eh, once the next window is active. When none is, or it
    // has no palette, that calls RealizeDefaultPalette on the screen,
    // which makes DEFAULT_PALETTE the foreground palette (PDEVICE+A4h).
    // On a desktop of more colours it does nothing, and the palette
    // selected with GDISelectPalette stays the foreground one.
    check_palette_gone("palette_destroyed", Gone::Destroyed);
}

#[test]
fn minimizing_the_window_with_the_foreground_palette_makes_the_default_one_foreground() {
    // ShowWindow's minimizing of a top-level window that selected a
    // palette calls the same function, with the window activated next;
    // a minimized active window keeps no palette.
    check_palette_gone("palette_minimized", Gone::Minimized);
}

#[test]
fn realize_default_palette_makes_the_default_palette_foreground_on_a_palette_device() {
    // GDI.365, RealizeDefaultPalette(hdc): Windows 98 SE's (GDI.EXE
    // segment 2 at 1942h) sets the device's foreground palette to
    // DEFAULT_PALETTE and returns 0 on a device with RC_PALETTE, and
    // does nothing on another.
    check_palette_gone("realize_default_palette", Gone::DefaultRealized);
}

#[test]
fn is_dc_current_palette_tells_whether_the_dc_has_the_foreground_palette() {
    // GDI.412, IsDCCurrentPalette(hdc), which Video for Windows 1.1's
    // DrawDib calls on a 256-colour display: Windows 98's compares the
    // DC's palette with the one GDISelectPalette last selected in the
    // foreground, which USER's SelectPalette does for a DC of the active
    // window without bForceBackground.
    let (exit, log) = run_with(
        "is_dc_current_palette",
        current_palette_program(true),
        |cpu, _| {
            cpu.bus.win32.depth = DesktopDepth::Palette;
        },
    );
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn is_dc_current_palette_is_false_without_a_palette_device() {
    // USER's SelectPalette selects a palette in the foreground only on a
    // palette device, so on a desktop of more colours no DC has the
    // foreground palette.
    let (exit, log) = run("is_dc_current_palette_deep", current_palette_program(false));
    assert_eq!(exit, 1, "{log}");
}

#[test]
fn gdi_select_palette_selects_in_the_foreground_on_any_display() {
    // GDI.361, GDISelectPalette(hdc, hpal, wBkg): Windows 98 SE's keeps
    // the palette as its device's foreground one whenever wBkg is
    // FALSE. USER's SelectPalette passes FALSE only on a palette device.
    let (exit, log) = run_with(
        "gdi_select_palette",
        gdi_select_palette_program(true),
        |cpu, _| {
            cpu.bus.win32.depth = DesktopDepth::Palette;
        },
    );
    assert_eq!(exit, 1, "{log}");
    let (exit, log) = run("gdi_select_palette_deep", gdi_select_palette_program(false));
    assert_eq!(exit, 1, "{log}");
}

/// CreateScalableFontResource(0, fot, ttf, path), with a NULL `path`
/// unless `path`, AX checked against `value`: where to patch the offsets
/// of `fot`, `ttf` and `path`.
fn create_scalable(code: &mut Code, path: bool, value: u16, fail: u8) -> Vec<u16> {
    let mut at = Vec::new();
    code.push(0);
    for _ in 0..2 + path as usize {
        at.push(code.here() + 2);
        code.push_far(0);
    }
    if !path {
        code.push(0).push(0);
    }
    code.call("GDI", CREATE_SCALABLE_FONT_RESOURCE);
    expect_ax(code, value, fail);
    at
}

#[test]
fn create_scalable_font_resource_fails_for_a_file_that_isnt_truetype() {
    // GDI.310, which Encarta 97's setup (a 16-bit Wise installer) calls
    // for the font it copies. The built-in GDI hands it to GDI32's
    // CreateScalableFontResourceA, which, as Windows 98 SE's does, fails
    // for a TrueType file that isn't there and for one that isn't
    // TrueType, and writes no .FOT either way. Exit code 1 when both fail
    // and the program goes on.
    let mut code = Code::new();
    let missing = create_scalable(&mut code, false, 0, 2);
    let not_truetype = create_scalable(&mut code, false, 0, 3);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let fot = code.here();
    code.emit(b"Q.FOT\0");
    let none = code.here();
    code.emit(b"NONE.TTF\0");
    let text = code.here();
    code.emit(b"F.TTF\0");
    for (at, ttf) in [(missing, none), (not_truetype, text)] {
        code.patch(at[0], fot);
        code.patch(at[1], ttf);
    }
    let mut folder = None;
    let (exit, log) = run_with(
        "create_scalable_font_resource",
        program(&code, CODE),
        |_, dir| {
            std::fs::write(dir.join("F.TTF"), b"not a font").unwrap();
            folder = Some(dir.to_path_buf());
        },
    );
    assert_eq!(exit, 1, "{log}");
    assert!(!folder.unwrap().join("Q.FOT").exists());
}

/// A program that calls CreateScalableFontResource(0, "Q.FOT", ttf, path)
/// twice for SUB\F.TTF, a TrueType file of the family "Quick Face": the
/// first call must return TRUE and the second FALSE, as the .FOT is
/// there already. Exit code 1 when both answer so, and the .FOT must
/// name the file as `ttf` gives it.
fn scalable_truetype(test: &str, ttf: &[u8], path: &[u8]) {
    let mut code = Code::new();
    let first = create_scalable(&mut code, true, 1, 2);
    let again = create_scalable(&mut code, true, 0, 3);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let fot_at = code.here();
    code.emit(b"Q.FOT\0");
    let ttf_at = code.here();
    code.emit(ttf).emit(b"\0");
    let path_at = code.here();
    code.emit(path).emit(b"\0");
    for at in [first, again] {
        for (at, to) in at.into_iter().zip([fot_at, ttf_at, path_at]) {
            code.patch(at, to);
        }
    }
    let mut folder = None;
    let (exit, log) = run_with(test, program(&code, CODE), |_, dir| {
        let sub = dir.join("SUB");
        std::fs::create_dir(&sub).unwrap();
        let font = rust_dos::win32::gdi32::sample_truetype("Quick Face");
        std::fs::write(sub.join("F.TTF"), font).unwrap();
        folder = Some(dir.to_path_buf());
    });
    assert_eq!(exit, 1, "{log}");
    let fot = std::fs::read(folder.unwrap().join("Q.FOT")).unwrap();
    assert_eq!(&fot[..2], b"MZ");
    let has = |s: &[u8]| fot.windows(s.len()).any(|w| w == s);
    assert!(has(&[ttf, b"\0"].concat()), "the .FOT names the file");
    assert!(has(b"Quick Face\0"), "the .FOT has the font's family");
}

#[test]
fn create_scalable_font_resource_writes_the_fot_of_a_truetype_file() {
    // The file named bare, in the folder the fourth argument gives, as
    // Encarta 97's setup has it.
    scalable_truetype("create_scalable_truetype", b"F.TTF", b"SUB");
}

#[test]
fn create_scalable_font_resource_takes_an_empty_path_as_none() {
    // The documentation asks for a NULL path or an empty one when the
    // file is named with its full path.
    scalable_truetype("create_scalable_empty_path", b"C:\\SUB\\F.TTF", b"");
}

#[test]
fn get_outline_text_metrics_answers_0_for_the_system_font() {
    // GDI.308, which Authorware's runtime (Civilization II's
    // Civilopedia) calls for each font it sets up. A new memory DC has
    // the System font, a raster font, which Windows answers 0 for, for
    // the size (no buffer) and for a buffer, which it leaves alone.
    // Exit code 1 when the DC is made, both answer 0 and the buffer's
    // first word is as it was.
    let mut code = Code::new();
    code.push(0)
        .call("GDI", CREATE_COMPATIBLE_DC)
        .emit(&[0x8B, 0xF8]) // mov di,ax
        .emit(&[0x0B, 0xC0, 0x75, 0x06]) // or ax,ax; jnz over the exit
        .emit(&[0xB0, 0x05])
        .exit_al();
    code.emit(&[0x57]).push(0).push(0).push(0); // di, 0, NULL
    code.call("GDI", GET_OUTLINE_TEXT_METRICS);
    expect_ax(&mut code, 0, 2);
    // A buffer in the static data, at 40h: mov word [40h],0BEEFh
    code.emit(&[0xC7, 0x06, 0x40, 0x00, 0xEF, 0xBE]);
    code.emit(&[0x57]).push(0x80).emit(&[0x1E]).push(0x40);
    code.call("GDI", GET_OUTLINE_TEXT_METRICS);
    expect_ax(&mut code, 0, 3);
    code.emit(&[0x81, 0x3E, 0x40, 0x00, 0xEF, 0xBE]) // cmp word [40h],0BEEFh
        .emit(&[0x74, 0x06, 0xB0, 0x04, 0xB4, 0x4C, 0xCD, 0x21]);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("get_outline_text_metrics", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// What a program that trusts GetRasterizerCaps goes on to call, in Arial
/// 24 pixels to the em, as Windows 98 SE answers it
/// (fixtures/probe-rasterizer-caps). Exit code 1 when all is as there.
#[test]
fn a_truetype_font_has_outlines_widths_and_pairs() {
    let mut code = Code::new();
    // "Arial" at 40h, and at 50h the identity matrix.
    for (at, word) in [
        (0x40u8, 0x7241u16),
        (0x42, 0x6169),
        (0x44, 0x006C),
        (0x52, 1),
        (0x5E, 1),
    ] {
        let [lo, hi] = word.to_le_bytes();
        code.emit(&[0xC7, 0x06, at, 0x00, lo, hi]); // mov word [at],word
    }
    for at in [0x50u8, 0x54, 0x56, 0x58, 0x5A, 0x5C] {
        code.emit(&[0xC7, 0x06, at, 0x00, 0, 0]);
    }
    code.push(0)
        .call("GDI", CREATE_COMPATIBLE_DC)
        .emit(&[0x8B, 0xF8, 0x57]); // mov di,ax; push di
    code.push(-24i16 as u16).push(0).push(0).push(0).push(400);
    for _ in 0..8 {
        code.push(0);
    }
    code.emit(&[0x1E]).push(0x40).call("GDI", CREATE_FONT);
    code.emit(&[0x50]).call("GDI", SELECT_OBJECT);
    // GetCharABCWidths(di, 'A', 'A', 60h): 0, then the box's 15.
    code.emit(&[0x57]).push(0x41).push(0x41);
    code.emit(&[0x1E]).push(0x60);
    code.call("GDI", GET_CHAR_ABC_WIDTHS);
    expect_ax(&mut code, 1, 2);
    // GetGlyphOutline(di, 'A', GGO_BITMAP, 70h, 0, NULL, 50h).
    code.emit(&[0x57])
        .push(0x41)
        .push(1)
        .emit(&[0x1E])
        .push(0x70);
    code.push(0)
        .push(0)
        .push(0)
        .push(0)
        .emit(&[0x1E])
        .push(0x50);
    code.call("GDI", GET_GLYPH_OUTLINE);
    expect_ax(&mut code, 68, 3);
    code.emit(&[0xA1, 0x72, 0x00]); // mov ax,[72h]: gmBlackBoxY
    expect_ax(&mut code, 17, 4);
    code.emit(&[0xA1, 0x62, 0x00, 0x2B, 0x06, 0x70, 0x00]); // B less the box
    expect_ax(&mut code, 0, 5);
    // GetFontData(di, "head", 0, NULL, 0), then with a buffer and size 0.
    let head = |code: &mut Code, buffer: bool| {
        code.emit(&[0x57]).push(0x6461).push(0x6568).push(0).push(0);
        if buffer {
            code.emit(&[0x1E]).push(0x70);
        } else {
            code.push(0).push(0);
        }
        code.push(0).push(0).call("GDI", GET_FONT_DATA);
    };
    head(&mut code, false);
    expect_ax(&mut code, 54, 6);
    head(&mut code, true);
    expect_ax(&mut code, 0, 7);
    // GetKerningPairs(di, 1, 70h): the first pair starts at A0h.
    code.emit(&[0x57]).push(1).emit(&[0x1E]).push(0x70);
    code.call("GDI", GET_KERNING_PAIRS);
    expect_ax(&mut code, 1, 8);
    code.emit(&[0xA1, 0x70, 0x00]);
    expect_ax(&mut code, 0xA0, 9);
    // GetOutlineTextMetrics(di, 0, NULL): the structure's 72h bytes and
    // "Arial", "Arial", "Regular" and "Arial".
    code.emit(&[0x57]).push(0).push(0).push(0);
    code.call("GDI", GET_OUTLINE_TEXT_METRICS);
    expect_ax(&mut code, 0x72 + 26, 10);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run("truetype_font_answers", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// GDI's printing ordinals.
const PAT_BLT: u16 = 29;
const ESCAPE: u16 = 38;
const CREATE_DC: u16 = 53;
const DELETE_DC: u16 = 68;
const START_DOC: u16 = 377;
const END_DOC: u16 = 378;
const START_PAGE: u16 = 379;
const END_PAGE: u16 = 380;
const SET_ABORT_PROC: u16 = 381;

/// Where the printing test's abort procedure counts its calls, in the
/// program's data segment below its stack.
const ABORT_CALLS: u16 = 0x10;

/// Escape's codes.
const NEWFRAME: u16 = 1;
const STARTDOC: u16 = 10;
const ENDDOC: u16 = 11;

/// End the program with exit code `fail` unless AX is above 0.
fn expect_positive(code: &mut Code, fail: u8) {
    code.emit(&[
        0x85, 0xC0, // test ax,ax
        0x7F, 0x06, // jg over the exit
        0xB0, fail, // mov al,fail
    ])
    .exit_al();
}

/// The program of the printing test: the printer's DC from CreateDC, the
/// size of its paper from Escape(GETPHYSPAGESIZE) in a POINT of 16-bit
/// words, a document of one page with a black square at the corner of
/// its printable area, one printed with Windows 3.0's escapes with the
/// square further right, a blank one whose abort procedure returns
/// TRUE and counts its calls, one at EndPage and one at EndDoc as on
/// Windows 98, and one whose abort procedure returns FALSE at its first
/// EndPage, which aborts it after that blank page. Exit code 1 when
/// every call worked, the failing step's otherwise.
fn printing_program() -> Vec<u8> {
    let mut code = Code::new();
    let mut strings = Vec::new();
    for _ in 0..3 {
        strings.push(code.here() + 2);
        code.push_far(0);
    }
    code.push(0)
        .push(0) // no DEVMODE
        .call("GDI", CREATE_DC)
        .emit(&[0x8B, 0xF8]); // mov di,ax
    expect_positive(&mut code, 2);
    code.emit(&[0x83, 0xEC, 0x04]) // sub sp,4
        .emit(&[0x8B, 0xF4]) // mov si,sp
        .emit(&[0x57]) // push di
        .push(12) // GETPHYSPAGESIZE
        .push(0)
        .push(0)
        .push(0) // no input
        .emit(&[0x16, 0x56]) // push ss; push si
        .call("GDI", ESCAPE);
    expect_positive(&mut code, 3);
    code.emit(&[0x8B, 0x04]); // mov ax,[si]
    expect_ax(&mut code, 1700, 4);
    code.emit(&[0x8B, 0x44, 0x02]); // mov ax,[si+2]
    expect_ax(&mut code, 2200, 5);
    // DOCINFO on the stack: its size, the document's name, no output.
    code.push(0).push(0);
    let name_at = code.here() + 2;
    code.push_far(0)
        .push(10)
        .emit(&[0x8B, 0xDC]) // mov bx,sp
        .emit(&[0x57, 0x16, 0x53]) // push di; push ss; push bx
        .call("GDI", START_DOC);
    expect_positive(&mut code, 6);
    code.emit(&[0x57]).call("GDI", START_PAGE);
    expect_positive(&mut code, 7);
    code.emit(&[0x57])
        .push(0)
        .push(0)
        .push(100)
        .push(100)
        .push(0)
        .push(0x42) // BLACKNESS
        .call("GDI", PAT_BLT);
    code.emit(&[0x57]).call("GDI", END_PAGE);
    expect_positive(&mut code, 8);
    code.emit(&[0x57]).call("GDI", END_DOC);
    expect_positive(&mut code, 9);
    // Escape(STARTDOC), the page with no StartPage, NEWFRAME, ENDDOC.
    code.emit(&[0x57]).push(STARTDOC).push(8);
    let escape_name_at = code.here() + 2;
    code.push_far(0).push(0).push(0).call("GDI", ESCAPE);
    expect_positive(&mut code, 10);
    code.emit(&[0x57])
        .push(200)
        .push(0)
        .push(100)
        .push(100)
        .push(0)
        .push(0x42) // BLACKNESS
        .call("GDI", PAT_BLT);
    for (escape, fail) in [(NEWFRAME, 11), (ENDDOC, 12)] {
        code.emit(&[0x57])
            .push(escape)
            .push(0)
            .push(0)
            .push(0)
            .push(0)
            .push(0)
            .call("GDI", ESCAPE);
        expect_positive(&mut code, fail);
    }
    // An abort procedure that counts its calls at SS:ABORT_CALLS, in
    // the program's data segment, and says to go on.
    code.emit(&[0x57]);
    let count_proc_at = code.here() + 2;
    code.push_far(0).call("GDI", SET_ABORT_PROC);
    expect_positive(&mut code, 18);
    code.push(0).push(0);
    let name3_at = code.here() + 2;
    code.push_far(0)
        .push(10)
        .emit(&[0x8B, 0xDC]) // mov bx,sp
        .emit(&[0x57, 0x16, 0x53]) // push di; push ss; push bx
        .call("GDI", START_DOC);
    expect_positive(&mut code, 19);
    code.emit(&[0x57]).call("GDI", START_PAGE);
    expect_positive(&mut code, 20);
    code.emit(&[0x57]).call("GDI", END_PAGE);
    expect_positive(&mut code, 21);
    code.emit(&[0x57]).call("GDI", END_DOC);
    expect_positive(&mut code, 22);
    let [lo, hi] = ABORT_CALLS.to_le_bytes();
    code.emit(&[0x36, 0xA1, lo, hi]); // mov ax,[ss:ABORT_CALLS]
    expect_ax(&mut code, 2, 23);
    // An abort procedure that says to stop.
    code.emit(&[0x57]);
    let proc_at = code.here() + 2;
    code.push_far(0).call("GDI", SET_ABORT_PROC);
    expect_positive(&mut code, 13);
    code.push(0).push(0);
    let name2_at = code.here() + 2;
    code.push_far(0)
        .push(10)
        .emit(&[0x8B, 0xDC]) // mov bx,sp
        .emit(&[0x57, 0x16, 0x53]) // push di; push ss; push bx
        .call("GDI", START_DOC);
    expect_positive(&mut code, 14);
    code.emit(&[0x57]).call("GDI", START_PAGE);
    expect_positive(&mut code, 15);
    // EndPage returns SP_APPABORT, and the document is gone.
    code.emit(&[0x57]).call("GDI", END_PAGE);
    expect_ax(&mut code, 0xFFFE, 16);
    code.emit(&[0x57]).call("GDI", END_PAGE);
    expect_ax(&mut code, 0xFFFF, 17);
    code.emit(&[0x57]).call("GDI", DELETE_DC);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let mut texts = Vec::new();
    let names: [&[u8]; 5] = [
        b"RUSTDOS\0",
        b"rust-dos Printer\0",
        b"LPT1:\0",
        b"One page\0",
        b"Escapes\0",
    ];
    for s in names {
        texts.push(code.here());
        code.emit(s);
    }
    for (at, text) in strings.iter().zip(&texts) {
        code.patch(*at, *text);
    }
    code.patch(name_at, texts[3]);
    code.patch(name2_at, texts[3]);
    code.patch(name3_at, texts[3]);
    code.patch(escape_name_at, texts[4]);
    // The abort procedure: FALSE, its two words taken off.
    let abort_proc = code.here();
    code.emit(&[0x31, 0xC0, 0xCA, 0x04, 0x00]); // xor ax,ax; retf 4
    code.patch(proc_at, abort_proc);
    // The counting one: TRUE, after one more call.
    let count_proc = code.here();
    code.emit(&[0x36, 0xFF, 0x06, lo, hi]) // inc word [ss:ABORT_CALLS]
        .emit(&[0xB8, 0x01, 0x00, 0xCA, 0x04, 0x00]); // mov ax,1; retf 4
    code.patch(count_proc_at, count_proc);
    program(&code, CODE)
}

/// The Win16 runner drops the machine and joins the printer thread
/// before returning. Check each whole sheet, in any file order.
fn printed_squares(test: &str, program: Vec<u8>) -> Vec<Option<usize>> {
    let mut dir = std::path::PathBuf::new();
    let (exit, log) = run_with(test, program, |cpu, folder| {
        dir = configure_printer(cpu, folder, true);
    });
    assert_eq!(exit, 1, "{log}");
    let mut squares = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "png") {
            continue;
        }
        let file = std::fs::File::open(&path).unwrap();
        let decoder = png::Decoder::new(std::io::BufReader::new(file));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        reader.finish().unwrap();
        assert_eq!((info.width, info.height), (1700, 2200), "{path:?}");
        assert_eq!(info.color_type, png::ColorType::Grayscale, "{path:?}");
        assert_eq!(info.bit_depth, png::BitDepth::Eight, "{path:?}");

        // At 200 dpi the quarter-inch margin adds 50 pixels to each
        // origin. PatBlt draws a 100 by 100 square or leaves a blank
        // sheet when the program makes no drawing calls.
        let left = pixels.iter().position(|&p| p == 0).map(|i| i % 1700);
        let mut marked = [255; 1700];
        if let Some(x) = left {
            assert!(matches!(x, 50 | 250), "{path:?} first black pixel at x={x}");
            marked[x..x + 100].fill(0);
        }
        let white = [255; 1700];
        for (y, row) in pixels.as_chunks::<1700>().0.iter().enumerate() {
            let expected = if (50..150).contains(&y) {
                &marked
            } else {
                &white
            };
            assert!(row == expected, "{path:?} unexpected pixels in row {y}");
        }
        squares.push(left);
    }
    squares.sort_unstable();
    squares
}

#[test]
fn a_win16_program_prints_on_the_printer() {
    assert_eq!(
        printed_squares("print16", printing_program()),
        [None, None, Some(50), Some(250)]
    );
}

/// COMMDLG's ordinals, KERNEL's GlobalLock, and PrintDlg's flags.
const PRINT_DLG: u16 = 20;
const COMM_DLG_EXTENDED_ERROR: u16 = 26;
const GLOBAL_LOCK: u16 = 18;
const PD_RETURNDC: u16 = 0x0100;
const PD_RETURNDEFAULT: u16 = 0x0400;

/// End the program with exit code `fail` if AX is 0.
fn expect_nonzero(code: &mut Code, fail: u8) {
    code.emit(&[
        0x85, 0xC0, // test ax,ax
        0x75, 0x06, // jnz over the exit
        0xB0, fail, // mov al,fail
    ])
    .exit_al();
}

/// A PRINTDLG of Windows 3.1 (52 bytes) on the stack at SI, zeroed, with
/// its size and `flags`; then PrintDlg of it.
fn call_print_dlg(code: &mut Code, flags: u16) {
    let [lo, hi] = flags.to_le_bytes();
    code.emit(&[0x83, 0xEC, 0x34]) // sub sp,52
        .emit(&[0x8B, 0xF4]) // mov si,sp
        .emit(&[0x16, 0x07]) // push ss; pop es
        .emit(&[0x8B, 0xFE]) // mov di,si
        .emit(&[0xB9, 0x1A, 0x00]) // mov cx,26
        .emit(&[0x31, 0xC0, 0xFC, 0xF3, 0xAB]) // xor ax,ax; cld; rep stosw
        .emit(&[0xC7, 0x04, 0x34, 0x00]) // mov word [si],52
        .emit(&[0xC7, 0x44, 0x0C, lo, hi]) // mov word [si+12],flags
        .emit(&[0x16, 0x56]) // push ss; push si
        .call("COMMDLG", PRINT_DLG);
}

/// The program of the PrintDlg test: PrintDlg with PD_RETURNDEFAULT and
/// PD_RETURNDC gives TRUE, a DEVMODE, a DEVNAMES whose driver is the
/// printer's own (RUSTDOS, as a Windows 3.1 program gets its printer's
/// driver), and the printer's DC, which prints a page with a black
/// square. Exit code 1 when every call worked, the failing step's
/// otherwise.
fn print_dlg_program() -> Vec<u8> {
    let mut code = Code::new();
    call_print_dlg(&mut code, PD_RETURNDEFAULT | PD_RETURNDC);
    expect_ax(&mut code, 1, 2);
    code.emit(&[0x8B, 0x44, 0x06]); // mov ax,[si+6]: hDevMode
    expect_nonzero(&mut code, 3);
    code.emit(&[0x8B, 0x44, 0x08]); // mov ax,[si+8]: hDevNames
    expect_nonzero(&mut code, 4);
    code.emit(&[0x50]) // push ax
        .call("KERNEL", GLOBAL_LOCK)
        .emit(&[0x8E, 0xC2]) // mov es,dx
        .emit(&[0x8B, 0xD8]) // mov bx,ax
        .emit(&[0x26, 0x8B, 0x07]) // mov ax,es:[bx]: wDriverOffset
        .emit(&[0x01, 0xC3]) // add bx,ax
        .emit(&[0x26, 0x8A, 0x07]) // mov al,es:[bx]
        .emit(&[0x32, 0xE4]); // xor ah,ah
    expect_ax(&mut code, b'R' as u16, 5);
    code.emit(&[0x8B, 0x7C, 0x0A]) // mov di,[si+10]: hDC
        .emit(&[0x8B, 0xC7]); // mov ax,di
    expect_nonzero(&mut code, 6);
    // DOCINFO on the stack: its size, the document's name, no output.
    code.push(0).push(0);
    let name_at = code.here() + 2;
    code.push_far(0)
        .push(10)
        .emit(&[0x8B, 0xDC]) // mov bx,sp
        .emit(&[0x57, 0x16, 0x53]) // push di; push ss; push bx
        .call("GDI", START_DOC);
    expect_positive(&mut code, 7);
    code.emit(&[0x57]).call("GDI", START_PAGE);
    expect_positive(&mut code, 8);
    code.emit(&[0x57])
        .push(0)
        .push(0)
        .push(100)
        .push(100)
        .push(0)
        .push(0x42) // BLACKNESS
        .call("GDI", PAT_BLT);
    code.emit(&[0x57]).call("GDI", END_PAGE);
    expect_positive(&mut code, 9);
    code.emit(&[0x57]).call("GDI", END_DOC);
    expect_positive(&mut code, 10);
    code.emit(&[0x57]).call("GDI", DELETE_DC);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let name = code.here();
    code.emit(b"PrintDlg\0");
    code.patch(name_at, name);
    program(&code, CODE)
}

/// The printer's settings for the tests: PNG pictures at 200 dots an
/// inch on Letter paper, into the folder `prints` of the test's, emptied
/// first; or no printer.
fn configure_printer(
    cpu: &mut rust_dos::cpu::Cpu,
    folder: &std::path::Path,
    png: bool,
) -> std::path::PathBuf {
    let dir = folder.join("prints");
    let _ = std::fs::remove_dir_all(&dir);
    let output = if png {
        rust_dos::printer::PrinterOutput::Png
    } else {
        rust_dos::printer::PrinterOutput::None
    };
    let settings = rust_dos::printer::PrinterSettings {
        output,
        dpi: 200,
        paper: rust_dos::printer::Paper::Letter,
        docpath: dir.clone(),
        ..Default::default()
    };
    cpu.bus.configure_printer(&settings, folder);
    dir
}

/// COMMDLG's PrintDlg gives a Windows 3.1 program the default printer
/// and its DC, which prints.
#[test]
fn print_dlg_gives_a_win16_program_the_printer() {
    assert_eq!(
        printed_squares("print_dlg16", print_dlg_program()),
        [Some(50)]
    );
}

/// With no printer, COMMDLG's PrintDlg fails, and CommDlgExtendedError
/// says PDERR_NODEFAULTPRN.
#[test]
fn print_dlg_tells_a_win16_program_there_is_no_printer() {
    let mut code = Code::new();
    call_print_dlg(&mut code, PD_RETURNDEFAULT | PD_RETURNDC);
    expect_ax(&mut code, 0, 2);
    code.call("COMMDLG", COMM_DLG_EXTENDED_ERROR);
    expect_ax(&mut code, 0x1008, 3);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let (exit, log) = run_with("print_dlg16_none", program(&code, CODE), |cpu, folder| {
        configure_printer(cpu, folder, false);
    });
    assert_eq!(exit, 1, "{}", log);
}

#[test]
fn dirdib_draws_in_the_callers_packed_dib_only_with_the_driver_present() {
    check_packed_dib_driver("DIRDIB", "DIB");
}

#[test]
fn dib_draws_in_the_callers_packed_dib_only_with_the_driver_present() {
    check_packed_dib_driver("DIB", "DIRDIB");
}

/// A packed DIB on the stack holds two RGBQUADs and 32 bottom-up
/// rows of 32 bytes. Drawing red at (0,0) writes index 1 in the last
/// row, and DeleteDC leaves that memory with the caller.
/// See fixtures/probe-win16-dib-driver.
fn check_packed_dib_driver(driver_name: &str, other_driver: &str) {
    let mut code = packed_dib_buffer();
    let at = push_packed_dib_driver(&mut code);
    code.emit(&[0x8B, 0xF8]); // mov di,ax
    expect_positive(&mut code, 2);
    let during = code.here() + 2;
    code.push_far(0).call("KERNEL", 47); // GetModuleHandle
    expect_positive(&mut code, 15);
    code.emit(&[0x57]).call("GDI", 462); // IsGDIObject
    expect_ax(&mut code, 7, 10);
    code.emit(&[0x57]).push(7).push(9).call("GDI", 51); // CreateCompatibleBitmap
    expect_positive(&mut code, 11);
    code.emit(&[0x50, 0x57, 0x50]).call("GDI", 45); // SelectObject
    expect_ax(&mut code, 0, 12);
    code.call("GDI", 69); // DeleteObject
    expect_ax(&mut code, 1, 13);
    for (cap, value, fail) in [
        (8, 32, 3),
        (10, 32, 4),
        (12, 8, 5),
        (24, 256, 6),
        (38, 9913, 14),
    ] {
        code.emit(&[0x57]).push(cap).call("GDI", 80); // GetDeviceCaps
        expect_ax(&mut code, value, fail);
    }
    code.emit(&[0x57])
        .push(0)
        .push(0)
        .push(0)
        .push(255)
        .call("GDI", 31); // SetPixel
    expect_ax(&mut code, 255, 7);
    code.emit(&[0x57]).call("GDI", 68); // DeleteDC
    expect_ax(&mut code, 1, 8);
    let after = code.here() + 2;
    code.push_far(0).call("KERNEL", 47);
    expect_ax(&mut code, 0, 16);
    code.emit(&[0x8B, 0x84, 0x10, 0x04]); // mov ax,[si+1040]
    expect_ax(&mut code, 1, 9);
    code.emit(&[0xB0, 1]).exit_al();
    code.patch(at, code.here());
    code.emit(driver_name.as_bytes()).emit(&[0]);
    code.patch(during, code.here());
    code.patch(after, code.here());
    code.emit(b"DIB\0");
    let exe = program(&code, CODE);
    let test = driver_name.to_ascii_lowercase();
    let file = format!("{driver_name}.DRV");
    let (exit, log) = run(&format!("{test}_missing"), exe.clone());
    assert_eq!(exit, 2, "{log}");
    let mut driver = Code::new();
    driver.emit(&[0xB8, 1, 0, 0xCB]); // LibMain returns TRUE
    let (exit, log) = run_with(&format!("{test}_empty"), exe.clone(), |_, base| {
        let image = win16::library("DIB", &driver, &[]);
        std::fs::write(base.join(&file), image).unwrap();
    });
    assert_eq!(exit, 2, "{log}");
    let exports = [("ENABLE", 0), ("DISABLE", 0), ("BITBLT", 0), ("PIXEL", 0)];
    let image = win16::library("DIB", &driver, &exports);
    let (exit, log) = run_with(&format!("{test}_other"), exe.clone(), |_, base| {
        std::fs::write(base.join(format!("{other_driver}.DRV")), &image).unwrap();
    });
    assert_eq!(exit, 2, "{log}");
    let (exit, log) = run_with(&format!("{test}_present"), exe, |_, base| {
        std::fs::write(base.join(&file), &image).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

fn packed_dib_buffer() -> Code {
    let mut code = Code::new();
    code.emit(&[
        0x81, 0xEC, 0x30, 0x04, // sub sp,1072
        0x8B, 0xF4, // mov si,sp
        0x16, 0x07, // push ss; pop es
        0x8B, 0xFE, // mov di,si
        0x33, 0xC0, // xor ax,ax
        0xB9, 0x18, 0x02, // mov cx,536
        0xFC, 0xF3, 0xAB, // cld; rep stosw
    ]);
    for (offset, value) in [(0, 40), (4, 32), (8, 32), (12, 1), (14, 8), (32, 2), (46, 255)] {
        code.emit(&[0xC7, 0x44, offset, value, 0]); // mov word [si+offset],value
    }
    code
}

fn push_packed_dib_driver(code: &mut Code) -> u16 {
    push_packed_context(code, CREATE_DC)
}

fn push_packed_context(code: &mut Code, ordinal: u16) -> u16 {
    let patch = code.here() + 2;
    code.push_far(0)
        .push(0)
        .push(0)
        .push(0)
        .push(0)
        .emit(&[0x16, 0x56]) // push ss; push si
        .call("GDI", ordinal);
    patch
}

#[test]
fn a_live_dirdib_context_can_supply_dib_by_its_resident_name() {
    check_live_packed_driver("DIRDIB", "DIB", false, 1);
    check_live_packed_driver("DIB", "DIRDIB", false, 0);
    check_live_packed_driver("DIRDIB", "DIB", true, 1);
    check_live_packed_driver("DIB", "DIRDIB", true, 2);
}

fn check_live_packed_driver(
    first: &str,
    second: &str,
    both_files: bool,
    loaded_for_second: usize,
) {
    let mut code = packed_dib_buffer();
    let first_name = push_packed_dib_driver(&mut code);
    expect_positive(&mut code, 2);
    code.emit(&[0x50]); // Save the first HDC across the second CreateDC.
    let second_name = push_packed_dib_driver(&mut code);
    if loaded_for_second != 0 {
        expect_positive(&mut code, 3);
        code.emit(&[0x50]).call("GDI", 68); // Delete the second context.
        expect_ax(&mut code, 1, 4);
    } else {
        expect_ax(&mut code, 0, 3);
    }
    code.call("GDI", 69); // DeleteObject also accepts a packed context.
    expect_ax(&mut code, 1, 5);
    code.emit(&[0xB0, 1]).exit_al();
    code.patch(first_name, code.here());
    code.emit(first.as_bytes()).emit(&[0]);
    code.patch(second_name, code.here());
    code.emit(second.as_bytes()).emit(&[0]);

    let file = format!("{first}.DRV");
    let name = format!("packed_live_{}_{both_files}", first.to_ascii_lowercase());
    let (exit, log) = run_with(&name, program(&code, CODE), |_, base| {
        let mut driver = Code::new();
        driver.emit(&[0xB8, 1, 0, 0xCB]); // LibMain returns TRUE
        let wep = driver.here();
        driver.emit(&[0xB8, 1, 0, 0xCA, 2, 0]); // WEP returns TRUE and pops its argument
        let exports = [
            ("ENABLE", 0),
            ("DISABLE", 0),
            ("BITBLT", 0),
            ("PIXEL", 0),
            ("WEP", wep),
        ];
        let image = win16::library("DIB", &driver, &exports);
        std::fs::write(base.join(&file), &image).unwrap();
        if both_files {
            std::fs::write(base.join(format!("{second}.DRV")), &image).unwrap();
        }
    });
    assert_eq!(exit, 1, "{log}");
    let modules = loaded_for_second.max(1);
    assert_eq!(
        log.matches("Calling DIB's entry point").count(),
        modules,
        "{log}"
    );
    assert_eq!(log.matches("Calling a WEP").count(), modules, "{log}");
}

#[test]
fn same_name_packed_contexts_share_a_driver_reference() {
    check_shared_packed_driver(CREATE_DC);
    check_shared_packed_driver(153); // CreateIC
}

fn check_shared_packed_driver(second_ordinal: u16) {
    let mut code = packed_dib_buffer();
    let first = push_packed_dib_driver(&mut code);
    expect_positive(&mut code, 2);
    code.emit(&[0x50]);
    let second = push_packed_context(&mut code, second_ordinal);
    expect_positive(&mut code, 3);
    code.emit(&[0x50]);
    let mut file_pointers = Vec::new();
    for (count, failure, delete) in [(1, 4, 69), (1, 6, 68), (0, 8, 0)] {
        file_pointers.push(code.here() + 2);
        code.push_far(0).call("KERNEL", 47); // GetModuleHandle
        code.emit(&[0x50]).call("KERNEL", 48); // GetModuleUsage
        expect_ax(&mut code, count, failure);
        if delete != 0 {
            code.call("GDI", delete);
            expect_ax(&mut code, 1, failure + 1);
        }
    }
    code.emit(&[0xB0, 1]).exit_al();
    code.patch(first, code.here());
    code.patch(second, code.here());
    code.emit(b"DIB\0");
    for patch in file_pointers {
        code.patch(patch, code.here());
    }
    code.emit(b"DIB.DRV\0");

    let name = format!("packed_shared_{second_ordinal}");
    let (exit, log) = run_with(&name, program(&code, CODE), |_, base| {
        let mut driver = Code::new();
        driver.emit(&[0xB8, 1, 0, 0xCB]); // LibMain returns TRUE
        let wep = driver.here();
        driver.emit(&[0xB8, 1, 0, 0xCA, 2, 0]); // WEP returns TRUE and pops its argument
        let exports = [
            ("ENABLE", 0),
            ("DISABLE", 0),
            ("BITBLT", 0),
            ("PIXEL", 0),
            ("WEP", wep),
        ];
        let image = win16::library("DIB", &driver, &exports);
        std::fs::write(base.join("DIB.DRV"), image).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert_eq!(log.matches("Calling a WEP").count(), 1, "{log}");
}

#[test]
fn dib_does_not_create_a_context_when_the_driver_rejects_initialization() {
    check_rejected_packed_driver(false);
}

#[test]
fn a_rejected_dib_import_leaves_no_driver_context_or_wep() {
    check_rejected_packed_driver(true);
}

fn check_rejected_packed_driver(reject_import: bool) {
    let mut code = packed_dib_buffer();
    let driver_name = push_packed_dib_driver(&mut code);
    expect_ax(&mut code, 0, 2);
    let module_name = code.here() + 2;
    code.push_far(0).call("KERNEL", 47); // GetModuleHandle
    expect_ax(&mut code, 0, 3);
    let import_name = code.here() + 2;
    code.push_far(0).call("KERNEL", 47);
    expect_ax(&mut code, 0, 4);
    code.emit(&[0xB0, 1]).exit_al();
    code.patch(driver_name, code.here());
    code.emit(b"DIB\0");
    code.patch(module_name, code.here());
    code.emit(b"DIB.DRV\0");
    code.patch(import_name, code.here());
    code.emit(b"BAD.DLL\0");

    let name = format!("packed_rejected_driver_{reject_import}");
    let (exit, log) = run_with(&name, program(&code, CODE), |_, base| {
        let mut driver = Code::new();
        if reject_import {
            driver.call("BAD", 1).emit(&[0xB8, 1, 0, 0xCB]);
            let mut import = Code::new();
            import.emit(&[0x33, 0xC0, 0xCB]); // LibMain returns FALSE
            let wep = import.here();
            import.emit(&[0xB8, 1, 0, 0xCA, 2, 0]);
            let image = win16::library("BAD", &import, &[("ENTRY", 0), ("WEP", wep)]);
            std::fs::write(base.join("BAD.DLL"), image).unwrap();
        } else {
            driver.emit(&[0x33, 0xC0, 0xCB]); // LibMain returns FALSE
        }
        let wep = driver.here();
        driver.emit(&[0xB8, 1, 0, 0xCA, 2, 0]); // WEP returns TRUE and pops its argument
        let exports = [
            ("ENABLE", 0),
            ("DISABLE", 0),
            ("BITBLT", 0),
            ("PIXEL", 0),
            ("WEP", wep),
        ];
        let image = win16::library("DIB", &driver, &exports);
        std::fs::write(base.join("DIB.DRV"), image).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert_eq!(
        log.contains("Calling DIB's entry point"),
        !reject_import,
        "{log}"
    );
    assert_eq!(
        log.contains("Calling BAD's entry point"),
        reject_import,
        "{log}"
    );
    assert_eq!(
        log.matches("Calling a WEP").count(),
        usize::from(!reject_import),
        "{log}"
    );
}

#[test]
fn dib_leaves_no_context_or_wep_when_enable_rejects_the_query() {
    check_rejected_packed_query(CREATE_DC, 1);
    check_rejected_packed_query(153, 0x8001); // CreateIC
}

fn check_rejected_packed_query(ordinal: u16, style: u16) {
    let mut code = packed_dib_buffer();
    let driver_name = push_packed_context(&mut code, ordinal);
    expect_ax(&mut code, 0, 2);
    let module_name = code.here() + 2;
    code.push_far(0).call("KERNEL", 47);
    expect_ax(&mut code, 0, 3);
    code.emit(&[0x8B, 0x44, 46]); // mov ax,[si+46]
    expect_ax(&mut code, 0x5AFF, 4); // Enable wrote the high byte.
    code.emit(&[0xB0, 1]).exit_al();
    code.patch(driver_name, code.here());
    code.emit(b"DIB\0");
    code.patch(module_name, code.here());
    code.emit(b"DIB.DRV\0");

    let name = format!("packed_rejected_query_{ordinal}");
    let (exit, log) = run_with(&name, program(&code, CODE), |_, base| {
        let mut driver = Code::new();
        driver.emit(&[0xB8, 1, 0, 0xCB]); // LibMain returns TRUE
        let enable = driver.here();
        let [lo, hi] = style.to_le_bytes();
        driver.emit(&[
            0x55, 0x8B, 0xEC, // push bp; mov bp,sp
            0xB8, 1, 0, // mov ax,1
            0x81, 0x7E, 0x12, lo, hi, // cmp word [bp+18],style
            0x75, 18, // jne done
            0xC4, 0x7E, 20, // les di,[bp+20] (GDIINFO)
            0x26, 0xC7, 0x05, 0, 0, // mov word es:[di],0
            0xC4, 0x7E, 6, // les di,[bp+6] (the caller's DIB)
            0x26, 0xC6, 0x45, 47, 0x5A, // mov byte es:[di+47],5Ah
            0x33, 0xC0, // xor ax,ax
            0x5D, 0xCA, 18, 0, // pop bp; retf 18
        ]);
        let wep = driver.here();
        driver.emit(&[0xB8, 1, 0, 0xCA, 2, 0]);
        let exports = [
            ("ENABLE", enable),
            ("DISABLE", 0),
            ("BITBLT", 0),
            ("PIXEL", 0),
            ("WEP", wep),
        ];
        let image = win16::library("DIB", &driver, &exports);
        std::fs::write(base.join("DIB.DRV"), image).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("Calling DIB's entry point"), "{log}");
    assert!(!log.contains("Calling a WEP"), "{log}");
}

/// USER's GetTickCount and RealizePalette; GDI's CreateCompatibleBitmap,
/// SetDIBits, CreateDIBitmap and SetDIBitsToDevice.
const GET_TICK_COUNT: u16 = 13;
const REALIZE_PALETTE: u16 = 283;
const CREATE_COMPATIBLE_BITMAP: u16 = 51;
const SET_DI_BITS: u16 = 440;
const CREATE_DI_BITMAP: u16 = 442;
const SET_DI_BITS_TO_DEVICE: u16 = 443;
const STRETCH_DI_BITS: u16 = 439;
const CREATE_BITMAP: u16 = 48;

/// Where `dib_cost_program` keeps its count of calls left: an offset in
/// DS.
const LEFT: u8 = 0x30;

/// The call `dib_cost_program` times.
#[derive(Clone, Copy)]
enum DibCall {
    /// SetDIBits into a 1x1 bitmap compatible with the screen.
    Set,
    /// CreateDIBitmap without CBM_INIT.
    Create,
    /// SetDIBitsToDevice to the screen.
    ToDevice,
    /// StretchDIBits to the screen at 1:1, SRCCOPY.
    Stretch,
    /// SetDIBits of a 1x1 DIB of uncompressed 8-bit bits into a 1x1
    /// monochrome bitmap from CreateBitmap.
    SetMono,
}

/// The colour table of fixtures/probe-gdi-upload's cal.c (`make_table`):
/// black, white, and a ramp with none of the default palette's colours,
/// as red, green and blue.
fn probe_colors() -> Vec<[u8; 3]> {
    (0..256u32)
        .map(|i| match i {
            0 => [0, 0, 0],
            1 => [255, 255, 255],
            _ => [i as u8, (i ^ 0x31) as u8, (255 - i) as u8],
        })
        .collect()
}

/// A 1x1 RLE8 DIB with `probe_colors`: its BITMAPINFO and its codes;
/// with `raw`, of uncompressed 8-bit bits.
fn probe_dib(raw: bool) -> (Vec<u8>, Vec<u8>) {
    let codes = if raw {
        vec![2, 0, 0, 0]
    } else {
        vec![1, 2, 0, 0, 0, 1]
    };
    let mut info = Vec::new();
    for v in [40u32, 1, 1] {
        info.extend(v.to_le_bytes());
    }
    info.extend(1u16.to_le_bytes());
    info.extend(8u16.to_le_bytes());
    for v in [u32::from(!raw), codes.len() as u32, 0, 0, 0, 0] {
        info.extend(v.to_le_bytes());
    }
    for [r, g, b] in probe_colors() {
        info.extend([b, g, r, 0]);
    }
    (info, codes)
}

/// A program that makes `call` `times` times on the screen's DC (with a
/// palette of `probe_colors` selected and realized when `palette`) with
/// `probe_dib`, and ends with the milliseconds that took (GetTickCount).
fn dib_cost_program(call: DibCall, palette: bool, times: u8) -> Vec<u8> {
    let mut code = Code::new();
    let mut logpal_at = Vec::new();
    let (mut info_at, mut bits_at) = (Vec::new(), Vec::new());
    code.push(0).call("USER", GET_DC).emit(&[0x8B, 0xF8]); // mov di,ax: the screen's DC
    if palette {
        logpal_at.push(code.here() + 2);
        code.push_far(0)
            .call("GDI", CREATE_PALETTE)
            .emit(&[0x57, 0x50]) // push di; push ax
            .push(0)
            .call("USER", SELECT_PALETTE)
            .emit(&[0x57]) // push di
            .call("USER", REALIZE_PALETTE);
    }
    if matches!(call, DibCall::SetMono) {
        code.push(1).push(1).push(1).push(1).push_far(0); // 1x1, 1 plane, 1 bit
        code.call("GDI", CREATE_BITMAP);
    } else {
        code.emit(&[0x57]) // push di
            .push(1)
            .push(1)
            .call("GDI", CREATE_COMPATIBLE_BITMAP);
    }
    code.emit(&[0x8B, 0xF0]) // mov si,ax
        .call("USER", GET_TICK_COUNT)
        .emit(&[0x50]) // push ax
        .emit(&[0xC7, 0x06, LEFT, 0, times, 0]); // mov word [LEFT],times
    let top = code.here();
    match call {
        DibCall::Set | DibCall::SetMono => {
            code.emit(&[0x57, 0x56]).push(0).push(1); // hdc, hbm, start, lines
            far(&mut code, &mut bits_at);
            far(&mut code, &mut info_at);
            code.push(0).call("GDI", SET_DI_BITS);
        }
        DibCall::Create => {
            code.emit(&[0x57]); // hdc
            far(&mut code, &mut info_at);
            code.push(0).push(0).push(0).push(0); // no CBM_INIT, no bits
            far(&mut code, &mut info_at);
            code.push(0).call("GDI", CREATE_DI_BITMAP);
        }
        DibCall::ToDevice => {
            code.emit(&[0x57]); // hdc
            for v in [0, 0, 1, 1, 0, 0, 0, 1] {
                code.push(v); // x, y, width, height, source x, y, start, lines
            }
            far(&mut code, &mut bits_at);
            far(&mut code, &mut info_at);
            code.push(0).call("GDI", SET_DI_BITS_TO_DEVICE);
        }
        DibCall::Stretch => {
            code.emit(&[0x57]); // hdc
            for v in [0, 0, 1, 1, 0, 0, 1, 1] {
                code.push(v); // x, y, width, height, source x, y, width, height
            }
            far(&mut code, &mut bits_at);
            far(&mut code, &mut info_at);
            code.push(0).push(0x00CC).push(0x0020); // DIB_RGB_COLORS, SRCCOPY
            code.call("GDI", STRETCH_DI_BITS);
        }
    }
    code.emit(&[0xFF, 0x0E, LEFT, 0]); // dec word [LEFT]
    let back = i8::try_from(i32::from(top) - i32::from(code.here()) - 2).unwrap();
    code.emit(&[0x75, back as u8]) // jnz top
        .call("USER", GET_TICK_COUNT)
        .emit(&[0x59, 0x2B, 0xC1]) // pop cx; sub ax,cx
        .exit_al();
    let (info, codes) = probe_dib(matches!(call, DibCall::SetMono));
    let info_offset = code.here();
    code.emit(&info);
    let bits_offset = code.here();
    code.emit(&codes);
    let logpal_offset = code.here();
    code.emit(&0x300u16.to_le_bytes())
        .emit(&256u16.to_le_bytes());
    for [r, g, b] in probe_colors() {
        code.emit(&[r, g, b, 0]);
    }
    for (list, offset) in [
        (info_at, info_offset),
        (bits_at, bits_offset),
        (logpal_at, logpal_offset),
    ] {
        for at in list {
            code.patch(at, offset);
        }
    }
    program(&code, CODE)
}

/// `push_far` of an offset to patch later, where `list` keeps it.
fn far(code: &mut Code, list: &mut Vec<u16>) {
    list.push(code.here() + 2);
    code.push_far(0);
}

/// The milliseconds `dib_cost_program` took on a 486 at its speed
/// (13,569 instructions a ms), on a desktop of 256 colours, or of 16 bits
/// a pixel when `deep`, the program given `shims`.
fn dib_cost_ms(test: &str, call: DibCall, palette: bool, times: u8, shims: Shims) -> u8 {
    dib_cost_ms_at(test, call, palette, times, shims, false)
}

fn dib_cost_ms_at(
    test: &str,
    call: DibCall,
    palette: bool,
    times: u8,
    shims: Shims,
    deep: bool,
) -> u8 {
    let (ms, log) = run_with(test, dib_cost_program(call, palette, times), |cpu, _| {
        cpu.model = CpuModel::I486;
        cpu.bus.set_cycles_per_ms(13_569);
        cpu.bus.win32.shims = shims;
        cpu.bus.win32.depth = if deep {
            DesktopDepth::HighColor
        } else {
            DesktopDepth::Palette
        };
    });
    assert!(!log.contains("unimplemented"), "{log}");
    ms
}

/// Windows 3.1's DIB costs (`Shim::Win31DibCosts`).
const DIB_COSTS: Shims = Shims::of(&[Shim::Win31DibCosts]);

/// On Windows for Workgroups 3.11 a 486DX2-66 took 7.47 ms for a
/// SetDIBits of a 1x1 RLE8 DIB with 256 colours, matching each colour to
/// the default palette, where Windows 98 SE took 0.25 ms; with a palette
/// of the table's colours realized in the DC it compares each with the
/// palette's entries up to its own, some 44 ms a call
/// (fixtures/probe-gdi-upload, `486-trio64-w16-wfw311.txt`). On a
/// desktop of 16 bits a pixel the call took 0.47 ms
/// (`486-trio64-w16-16-wfw311.txt`). Without the shim the calls take
/// Windows 98's time, about 1 ms here.
#[test]
fn windows_3_1_s_set_dibits_matches_the_colour_table_each_call() {
    let set = DibCall::Set;
    let ms = dib_cost_ms("dib_win31_set", set, false, 10, DIB_COSTS);
    assert!(
        (72..=78).contains(&ms),
        "{ms} ms for ten calls with the shim"
    );
    let ms = dib_cost_ms("dib_98_set", set, false, 10, Shims::NONE);
    assert!(ms <= 15, "{ms} ms for ten calls without the shim");
    let ms = dib_cost_ms("dib_win31_set_palette", set, true, 5, DIB_COSTS);
    assert!(
        (214..=226).contains(&ms),
        "{ms} ms for five calls through the palette"
    );
    let ms = dib_cost_ms("dib_98_set_palette", set, true, 5, Shims::NONE);
    assert!(
        ms <= 10,
        "{ms} ms for five calls through the palette without the shim"
    );
    let ms = dib_cost_ms_at("dib_win31_set_deep", set, false, 10, DIB_COSTS, true);
    assert!(
        (4..=6).contains(&ms),
        "{ms} ms for ten calls on a desktop of 16 bits a pixel"
    );
}

/// Windows for Workgroups 3.11's CreateDIBitmap without CBM_INIT took
/// 0.12 to 0.55 ms with no bits (`make_dib_empty_` of
/// `w31-486-trio64-w16-8-wfw311.txt`), and 7.07 ms in other cases of the
/// same run (`*_create_empty`, #4731); Windows 98's 0.49 ms, which
/// rust-dos doesn't charge, and the shim adds nothing. Its
/// SetDIBitsToDevice of RLE8 codes to the window took the conversion's
/// time and 111 ns a pixel more than the blit.
#[test]
fn windows_3_1_s_set_dibits_to_device_converts_and_create_dibitmap_does_not() {
    let ms = dib_cost_ms("dib_win31_create", DibCall::Create, false, 10, DIB_COSTS);
    assert!(ms <= 2, "{ms} ms for ten CreateDIBitmap with the shim");
    let ms = dib_cost_ms("dib_98_create", DibCall::Create, false, 10, Shims::NONE);
    assert!(ms <= 2, "{ms} ms for ten CreateDIBitmap without the shim");
    let ms = dib_cost_ms("dib_win31_device", DibCall::ToDevice, false, 10, DIB_COSTS);
    assert!(
        (72..=80).contains(&ms),
        "{ms} ms for ten SetDIBitsToDevice with the shim"
    );
    let ms = dib_cost_ms("dib_98_device", DibCall::ToDevice, false, 10, Shims::NONE);
    assert!(
        ms <= 15,
        "{ms} ms for ten SetDIBitsToDevice without the shim"
    );
}

/// StretchDIBits converts the DIB as SetDIBits does on Windows for
/// Workgroups 3.11 and, on a desktop of 256 colours, matches its colour
/// table to the palette a second time: 15.0 ms for a 16x16 DIB of 256
/// colours to the window, where SetDIBitsToDevice took 7.60 ms
/// (`rgb8_part_stretch_window_whole_16x16` and
/// `rgb8_part_to_window_whole_16x16` of `v-486-trio64-w16-8-wfw311.txt`);
/// Windows 98's took about 0.3 ms.
#[test]
fn windows_3_1_s_stretch_dibits_converts_and_matches_twice() {
    let call = DibCall::Stretch;
    let ms = dib_cost_ms("dib_win31_stretch", call, false, 10, DIB_COSTS);
    assert!(
        (145..=155).contains(&ms),
        "{ms} ms for ten StretchDIBits with the shim"
    );
    let ms = dib_cost_ms("dib_98_stretch", call, false, 10, Shims::NONE);
    assert!(ms <= 15, "{ms} ms for ten StretchDIBits without the shim");
}

/// GDI's BitBlt, StretchBlt and SelectObject (CreateBitmap is above).
const BIT_BLT: u16 = 34;
const STRETCH_BLT: u16 = 35;
const SELECT_OBJECT: u16 = 45;

#[test]
fn stretch_blt_gives_back_gdi32s_rows_and_widths() {
    // ROWS16.EXE on Windows 98 SE (fixtures/probe-enh-metafile,
    // results-rows16-win98se-86box.txt): between two monochrome bitmaps,
    // "rows16 mono to mono: 4x6 4 ... 5x6 1 ...; BitBlt 4x5 1", the
    // values Win32's StretchBlt gives, where a BOOL of 1 would lose them.
    let mut code = Code::new();
    code.emit(&[0x8B, 0xEC]); // mov bp,sp
    // Memory DCs at [BP-2] (the source) and [BP-4], each with a
    // monochrome bitmap of 12 by 12.
    for at in [0xFE, 0xFC] {
        push_memory_dc(&mut code);
        code.push(12)
            .push(12)
            .push(1)
            .push(1)
            .push(0)
            .push(0) // no bits
            .call("GDI", CREATE_BITMAP)
            .emit(&[0xFF, 0x76, at]) // push word [bp+at]
            .emit(&[0x50]) // push ax
            .call("GDI", SELECT_OBJECT);
    }
    // 4 by 5 from (1, 1) stretched to `w` by `h`, then copied at its size.
    for (w, h, answer, fail) in [(4, 6, 4, 2), (5, 6, 1, 3)] {
        code.emit(&[0xFF, 0x76, 0xFC]) // push word [bp-4]
            .push(0)
            .push(0)
            .push(w)
            .push(h)
            .emit(&[0xFF, 0x76, 0xFE]) // push word [bp-2]
            .push(1)
            .push(1)
            .push(4)
            .push(5)
            .push(0x00CC)
            .push(0x0020) // SRCCOPY
            .call("GDI", STRETCH_BLT);
        expect_ax(&mut code, answer, fail);
    }
    code.emit(&[0xFF, 0x76, 0xFC]) // push word [bp-4]
        .push(0)
        .push(0)
        .push(4)
        .push(5)
        .emit(&[0xFF, 0x76, 0xFE]) // push word [bp-2]
        .push(1)
        .push(1)
        .push(0x00CC)
        .push(0x0020) // SRCCOPY
        .call("GDI", BIT_BLT);
    expect_ax(&mut code, 1, 4);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let (exit, log) = run("blit_answers16", program(&code, CODE));
    assert_eq!(exit, 1, "{log}");
}

/// SetDIBits of uncompressed bits into a monochrome bitmap took Windows
/// for Workgroups 3.11 0.51 ms for a 1x1 DIB of 256 colours on the 486
/// (`mono_rgb8_set_1x1` of `v-486-trio64-w16-8-wfw311.txt`), matching
/// each colour to black or white; Windows 98 SE took 0.27 ms
/// (`mono_set_rgb8_nodc_1x1` of `m-486-trio64-w16-8.txt`).
#[test]
fn windows_3_1_s_set_dibits_into_a_monochrome_bitmap() {
    let call = DibCall::SetMono;
    let ms = dib_cost_ms("dib_win31_mono", call, false, 50, DIB_COSTS);
    assert!(
        (24..=28).contains(&ms),
        "{ms} ms for fifty SetDIBits with the shim"
    );
    let ms = dib_cost_ms("dib_98_mono", call, false, 50, Shims::NONE);
    assert!(ms <= 18, "{ms} ms for fifty SetDIBits without the shim");
}

/// A font of version 2.0 without glyphs worth drawing: one character, 20h,
/// `height` pixels high, of the face "Zourier".
fn small_font(height: u8) -> Vec<u8> {
    let mut d = vec![0u8; 0x7E];
    d[0..2].copy_from_slice(&0x200u16.to_le_bytes());
    d[0x44] = 10; // dfPoints
    d[0x4A] = height - 2; // dfAscent
    d[0x53..0x55].copy_from_slice(&400u16.to_le_bytes());
    d[0x56] = 8; // dfPixWidth
    d[0x58] = height;
    d[0x5B] = 8; // dfAvgWidth
    d[0x5D] = 8; // dfMaxWidth
    d[0x5F] = 0x20; // dfFirstChar and dfLastChar
    d[0x60] = 0x20;
    d[0x63] = 2; // dfWidthBytes
    let bits = d.len() as u16;
    for at in [0x76, 0x7A] {
        d[at] = 8; // the widths of 20h and of the end, then their bits
        d[at + 2..at + 4].copy_from_slice(&bits.to_le_bytes());
    }
    d.extend(vec![0x80; 2 * height as usize]);
    let face = d.len() as u32;
    d[0x69..0x6D].copy_from_slice(&face.to_le_bytes());
    d[0x71..0x75].copy_from_slice(&u32::from(bits).to_le_bytes());
    d.extend(b"Zourier\0");
    let size = d.len() as u32;
    d[2..6].copy_from_slice(&size.to_le_bytes());
    d
}

/// Chessmaster 4000 Turbo loads its .FON files with LoadLibrary and gives
/// AddFontResource their handles in the low word of the name. As on Windows
/// 98 SE (fixtures/probe-font-module), that adds the file's fonts, 1 for the
/// file added again, and GDI holds the module once for each time. Exit code
/// 1 when all is as there.
#[test]
fn a_font_file_is_added_by_its_modules_handle() {
    let mut code = Code::new();
    // DI is the module, whose usage must be `value`.
    let usage = |code: &mut Code, value: u16, fail: u8| {
        code.emit(&[0x57]).call("KERNEL", GET_MODULE_USAGE);
        expect_ax(code, value, fail);
    };
    let by_module = |code: &mut Code, ordinal: u16, value: u16, fail: u8| {
        code.push(0).emit(&[0x57]).call("GDI", ordinal);
        expect_ax(code, value, fail);
    };
    let mut names = vec![code.here() + 2];
    code.push_far(0)
        .call("KERNEL", LOAD_LIBRARY)
        .emit(&[0x8B, 0xF8]); // mov di,ax
    by_module(&mut code, ADD_FONT_RESOURCE, 2, 2);
    usage(&mut code, 2, 3);
    by_module(&mut code, ADD_FONT_RESOURCE, 1, 4);
    usage(&mut code, 3, 5);
    by_module(&mut code, REMOVE_FONT_RESOURCE, 1, 6);
    // The file's name takes away what its module's handle added.
    names.push(code.here() + 2);
    code.push_far(0).call("GDI", REMOVE_FONT_RESOURCE);
    expect_ax(&mut code, 1, 7);
    by_module(&mut code, REMOVE_FONT_RESOURCE, 0, 8);
    usage(&mut code, 1, 9);
    // GDI's hold outlasts the program's.
    by_module(&mut code, ADD_FONT_RESOURCE, 2, 10);
    code.emit(&[0x57]).call("KERNEL", FREE_LIBRARY);
    usage(&mut code, 1, 11);
    by_module(&mut code, REMOVE_FONT_RESOURCE, 1, 12);
    usage(&mut code, 0, 13);
    // No module at all.
    code.push(0).push(0).call("GDI", ADD_FONT_RESOURCE);
    expect_ax(&mut code, 0, 14);
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let name = code.here();
    code.emit(b"C:\\Z.FON\0");
    for at in names {
        code.patch(at, name);
    }
    let mut fon = rust_dos_ne::Builder::new("Z", rust_dos_ne::LIBMODULE);
    for (id, height) in [(1, 13), (2, 16)] {
        let id = rust_dos_ne::ResId::Int(id);
        fon.resource(rust_dos_ne::ResId::Int(8), id, 0, &small_font(height));
    }
    let (exit, log) = run_with("font_module", program(&code, CODE), |_, base| {
        std::fs::write(base.join("Z.FON"), fon.build()).unwrap();
    });
    assert_eq!(exit, 1, "{log}");
}

/// The module of one of Windows' own font files gives 1, and GDI holds it
/// once for each time, as on Windows 98 SE (fixtures/probe-font-module).
/// Taken away as often as it was added, it gives 0: a program that calls
/// RemoveFontResource until it fails never ended here. Windows 98 SE gives
/// 1 once more and loses the font. Exit code 1 when all is as described.
#[test]
fn a_font_file_of_windows_is_counted_by_its_modules_handle() {
    let mut code = Code::new();
    let at = code.here() + 2;
    code.push_far(0)
        .call("KERNEL", LOAD_LIBRARY)
        .emit(&[0x8B, 0xF8]); // mov di,ax
    // The module's usage after each call, counted from the one before.
    code.emit(&[0x57]).call("KERNEL", GET_MODULE_USAGE);
    code.emit(&[0x8B, 0xF0]); // mov si,ax
    let steps = [
        (ADD_FONT_RESOURCE, 1, 1),
        (ADD_FONT_RESOURCE, 1, 2),
        (REMOVE_FONT_RESOURCE, 1, 1),
        (REMOVE_FONT_RESOURCE, 1, 0),
        (REMOVE_FONT_RESOURCE, 0, 0),
    ];
    for (i, (ordinal, value, usage)) in steps.into_iter().enumerate() {
        let fail = 2 + 2 * i as u8;
        code.push(0).emit(&[0x57]).call("GDI", ordinal);
        expect_ax(&mut code, value, fail);
        code.emit(&[0x57])
            .call("KERNEL", GET_MODULE_USAGE)
            .emit(&[0x2B, 0xC6]); // sub ax,si
        expect_ax(&mut code, usage, fail + 1);
    }
    code.emit(&[0xB0, 0x01]).exit_al(); // mov al,1
    let name = code.here();
    code.emit(b"C:\\WINDOWS\\FONTS\\COURE.FON\0");
    code.patch(at, name);
    let (exit, log) = run_with("own_font_module", program(&code, CODE), |_, _| {});
    assert_eq!(exit, 1, "{log}");
}

/// Both Win16 setters reject invalid data without taking its block.
/// A valid block is both the metafile and its bits, plays a record,
/// and is freed by DeleteMetaFile. See probe-win16-metafile-bits.
#[test]
fn win16_metafile_bits_keep_the_global_handle() {
    const GLOBAL_ALLOC: u16 = 15;
    const GLOBAL_UNLOCK: u16 = 19;
    const GLOBAL_SIZE: u16 = 20;
    const GET_PIXEL: u16 = 83;
    const PLAY_META_FILE: u16 = 123;
    const DELETE_META_FILE: u16 = 127;
    const GET_META_FILE_BITS: u16 = 159;
    const PICTURE: [u16; 19] = [
        1, 9, 0x300, 15, 0, 0, 7, 0, 0, // mtSize ends inside the pixel record
        7, 0, 0x041f, 0xff, 0, 4, 3, // SetPixel(3, 4, red)
        3, 0, 0, // EOF
    ];

    for (name, setter) in [("metafile_bits", 160), ("metafile_bits_better", 196)] {
        let mut code = Code::new();
        code.push(0x42) // GMEM_MOVEABLE | GMEM_ZEROINIT
            .push(0)
            .push((PICTURE.len() * 2) as u16)
            .call("KERNEL", GLOBAL_ALLOC);
        expect_nonzero(&mut code, 2);
        code.emit(&[0x50, 0x8B, 0xEC]); // push ax; mov bp,sp
        code.emit(&[0xFF, 0x76, 0x00]).call("GDI", setter); // push [bp]
        expect_ax(&mut code, 0, 3);
        code.emit(&[0xFF, 0x76, 0x00]).call("KERNEL", GLOBAL_LOCK);
        // Copy the known WMF from CS into the locked block at DX:AX.
        code.emit(&[0x8E, 0xC2, 0x8B, 0xF8, 0xBE]); // mov es,dx; mov di,ax; mov si,imm
        let image_at = code.here();
        code.emit(&[0, 0, 0xB9, PICTURE.len() as u8, 0]); // offset; mov cx,19
        code.emit(&[0xFC, 0x2E, 0xF3, 0xA5]); // cld; rep movsw from CS
        code.emit(&[0xFF, 0x76, 0x00]).call("KERNEL", GLOBAL_UNLOCK);
        for (ordinal, fail) in [(setter, 4), (GET_META_FILE_BITS, 5)] {
            code.emit(&[0xFF, 0x76, 0x00]).call("GDI", ordinal);
            code.emit(&[0x3B, 0x46, 0x00, 0x74, 0x06, 0xB0, fail]) // cmp ax,[bp]; je
                .exit_al();
        }
        // The global heap also recognizes other low bits of the same handle.
        code.emit(&[0x8B, 0x46, 0x00, 0x24, 0xF8, 0x0C, 0x04, 0x50]);
        // mov ax,[bp]; and al,0xf8; or al,4; push ax
        code.push(0).emit(&[0xFF, 0x76, 0xFE]).call("GDI", PLAY_META_FILE);
        expect_ax(&mut code, 0, 11);
        code.emit(&[0xFF, 0x76, 0xFE]).call("GDI", setter);
        code.emit(&[0x3B, 0x46, 0xFE, 0x74, 0x06, 0xB0, 12]) // cmp ax,[bp-2]; je
            .exit_al();
        code.push(0).call("USER", GET_DC);
        expect_nonzero(&mut code, 6);
        code.emit(&[0x8B, 0xF8, 0x57, 0xFF, 0x76, 0xFE]) // mov di,ax; push di; push [bp-2]
            .call("GDI", PLAY_META_FILE);
        expect_ax(&mut code, 1, 7);
        code.emit(&[0x57]).push(3).push(4).call("GDI", GET_PIXEL);
        expect_ax(&mut code, 0xff, 8);
        code.emit(&[0xFF, 0x76, 0xFE]).call("GDI", DELETE_META_FILE);
        expect_ax(&mut code, 1, 9);
        code.emit(&[0xFF, 0x76, 0x00]).call("KERNEL", GLOBAL_SIZE);
        expect_ax(&mut code, 0, 10);
        code.emit(&[0xB0, 1]).exit_al();
        let image = code.here();
        for word in PICTURE {
            code.emit(&word.to_le_bytes());
        }
        code.patch(image_at, image);
        let (exit, log) = run(name, program(&code, CODE));
        assert_eq!(exit, 1, "{name}: {log}");
    }
}
