//! The core's options, which the frontend shows in its menu. Most are the
//! configuration file's settings: their first value, `default`, leaves the
//! setting to rust-dos.conf (and its default), and the others go over it
//! as lines of configuration text. The rest are the core's own.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CString, c_char, c_void};
use std::ptr;
use std::rc::Rc;

use crate::ffi::*;
use rust_dos::config::Win32Locale;
use rust_dos::keylayout::LAYOUTS;
use rust_dos::touch::Touch;
use rust_dos::video::vesa_setup::COMMON_MODES;
use rust_dos::win32::identity::ToadForceIdentity;

/// Where an option's value goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// A setting of the configuration file: its section and key.
    Config(&'static str, &'static str),
    /// The core's own.
    Core,
}

struct Definition {
    key: &'static str,
    desc: &'static str,
    info: &'static str,
    category: &'static str,
    target: Target,
    /// The values and what the menu calls them; the first is the default.
    values: Vec<(String, String)>,
}

const CATEGORIES: [(&str, &str, &str); 5] = [
    ("system", "System", "The processor, memory and DOS."),
    ("video", "Video", "The display adapter and the picture."),
    ("audio", "Audio", "The sound cards."),
    ("input", "Input", "The keyboard, mouse and joysticks."),
    (
        "advanced",
        "Advanced",
        "What few games need: the sound cards' ports, IRQs and DMA channels, the ToadForce's \
         memory, gamma and identity, and the built-in Windows' color depth.",
    ),
];

/// The prefix of the options' keys, as the frontend keeps them.
const PREFIX: &str = "rust_dos_";

/// The keys the built-in Windows' options had before 1.11.0, and the one
/// the almanac's had in development builds of 1.11.1, with the keys that
/// took their place, as the settings did (`config::OLD_NAMES`). A
/// frontend keeps an option's value under its key, so the core declares
/// the old keys too, hidden from the menu, and moves a value the player
/// chose under one to the new key (`read`).
const OLD_KEYS: [(&str, &str); 6] = [
    ("win32", "builtin_windows"),
    ("win32_version", "windows_version"),
    ("win32_locale", "windows_locale"),
    ("win32_desktop", "windows_resolution"),
    ("win32_depth", "windows_color_depth"),
    ("almanac", "almanac_auto_lookup"),
];

fn values(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|&(v, l)| (v.to_string(), l.to_string())).collect()
}

/// `default` (the configuration file's), then `list`.
fn configured(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = values(&[("default", "rust-dos.conf's")]);
    all.extend(values(list));
    all
}

/// The OS images the Boot OS option offers, found as the options are
/// declared (`declare`).
static OS_IMAGES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Off, then the OS images by name, as many as the frontend shows.
fn os_values() -> Vec<(String, String)> {
    let mut all = values(&[("none", "Off")]);
    let names = OS_IMAGES.lock().unwrap_or_else(|e| e.into_inner());
    all.extend(names.iter().take(RETRO_NUM_CORE_OPTION_VALUES_MAX - 2).map(|n| (n.clone(), n.to_ascii_uppercase())));
    all
}

const ON_OFF: [(&str, &str); 2] = [("true", "On"), ("false", "Off")];

fn definitions() -> Vec<Definition> {
    let config = |section, key| Target::Config(section, key);
    let mut cycles = configured(&[
        ("auto", "Auto (as much as the game's frames show it needs)"),
        ("max", "Max (as fast as the host goes)"),
    ]);
    cycles.extend(
        [300, 1000, 3000, 5000, 8000, 10_000, 15_000, 20_000, 30_000, 40_000, 50_000, 60_000, 80_000, 100_000, 150_000, 200_000]
            .map(|n| (n.to_string(), format!("{} cycles", n))),
    );
    let mut layouts = configured(&[("auto", "Auto (US)")]);
    layouts.extend(LAYOUTS.iter().map(|l| (l.code.to_string(), format!("{} ({})", l.name, l.code))));
    let mut locales = configured(&[]);
    locales.extend(Win32Locale::ALL.map(|l| (l.name().to_string(), l.describe())));
    let mut sb_bases = configured(&[]);
    sb_bases.extend(rust_dos::sb::SbConfig::BASES.map(|b| (format!("{b:X}"), format!("{b:X}h"))));
    // Off, then 0.1 to 2.0 in tenths, as `toadforce_gamma` takes them.
    let mut toadforce_gammas = configured(&[("off", "Off")]);
    toadforce_gammas.extend((1..=20).map(|tenths| {
        let gamma = format!("{}.{}", tenths / 10, tenths % 10);
        (gamma.clone(), gamma)
    }));
    let mut extra_vesa_modes = configured(&[]);
    extra_vesa_modes.extend(COMMON_MODES.map(|v| (v.to_string(), v.replace(',', ", "))));
    let mut toadforce_identities = configured(&[]);
    toadforce_identities.extend(
        ToadForceIdentity::ALL.map(|i| (i.name().to_string(), i.describe().to_string())),
    );
    vec![
        Definition {
            key: "machine",
            desc: "Display adapter",
            info: "The graphics card programs see. Changes when no program runs.",
            category: "video",
            target: config("emulator", "machine"),
            values: configured(&[
                ("svga", "SVGA (VGA with VESA modes)"),
                ("svga_s3", "S3 Trio64 (for booted Windows)"),
                ("svga_s3virge", "S3 ViRGE (Direct3D in booted Windows)"),
                ("svga_s3virgevx", "S3 ViRGE/VX (Direct3D in booted Windows)"),
                ("svga_verite", "Rendition Vérité (DOS games' Vérité versions)"),
                ("svga_voodoo3", "3dfx Voodoo3 (Direct3D and OpenGL in booted Windows)"),
                ("svga_banshee", "3dfx Voodoo Banshee (Direct3D and OpenGL in booted Windows)"),
                ("svga_ati_3drage", "ATI 3D RAGE (Direct3D and ATI3DCIF in booted Windows)"),
                ("svga_ati_3drage2", "ATI 3D RAGE II (Direct3D and ATI3DCIF in booted Windows)"),
                ("svga_toadforce", "ToadForce (64 MB, for Windows programs run without Windows)"),
                ("svga_et4000", "Tseng ET4000 (HiColor, VBE 1.2)"),
                ("vga", "VGA"),
                ("ega", "EGA"),
                ("cga", "CGA"),
                ("tandy", "Tandy 1000"),
                ("pcjr", "PCjr"),
                ("hercules", "Hercules"),
            ]),
        },
        Definition {
            key: "verite_risc",
            desc: "Vérité RISC",
            info: "Emulated runs the microcode programs load into the Rendition Vérité, as the card does: every Vérité game, the 3D Blaster PCI's CGL games included. Commands only carries out Speedy3D's commands without it: faster, for Tomb Raider and vQuake. Changes when no program runs.",
            category: "video",
            target: config("emulator", "verite_risc"),
            values: configured(&[("lle", "Emulated"), ("hle", "Commands only")]),
        },
        Definition {
            key: "aspect",
            desc: "Fixed aspect ratio",
            info: "Expand the picture to the selected display ratio without cropping, or keep its native pixel ratio.",
            category: "video",
            target: config("emulator", "aspect"),
            values: configured(&[("none", "Native pixels"), ("4:3", "4:3"), ("5:4", "5:4"), ("16:10", "16:10"), ("16:9", "16:9")]),
        },
        Definition {
            key: "fps_cap",
            desc: "Frame rate cap",
            info: "The most frames a second a program may show, on any card: a program that could draw more waits for its turn, which spares the host the frames nobody sees. Auto: 60, and a program that waits for the display's retrace shows a frame at each, also at 72, 75 or 85 Hz. A number holds every program to it. Auto unless rust-dos.conf sets it.",
            category: "video",
            target: config("emulator", "fps_cap"),
            values: configured(&[
                ("auto", "Auto"),
                ("off", "Off"),
                ("30", "30"),
                ("50", "50"),
                ("60", "60"),
                ("72", "72"),
                ("75", "75"),
                ("120", "120"),
                ("144", "144"),
                ("240", "240"),
            ]),
        },
        Definition {
            key: "voodoo",
            desc: "3dfx Voodoo",
            info: "A 3dfx Voodoo Graphics card for Glide games.",
            category: "video",
            target: config("emulator", "voodoo"),
            values: configured(&ON_OFF),
        },
        // The key of the setting's old name, which frontends keep the
        // option's value under.
        Definition {
            key: "voodoo_renderer",
            desc: "3D renderer",
            info: "Auto and OpenGL draw the 3dfx card's picture and the ToadForce's triangles with the frontend's OpenGL video driver (gl or glcore), the 3dfx card at the 3dfx scale; they take effect when content is loaded, and without that driver the software renderer draws. Software draws them on the processor, with the cards' exact pixels. The ToadForce needs desktop OpenGL 3.2 or OpenGL ES 3.0.",
            category: "video",
            target: config("emulator", "renderer"),
            values: configured(&[("auto", "Auto"), ("software", "Software"), ("opengl", "OpenGL")]),
        },
        Definition {
            key: "voodoo_scale",
            desc: "3dfx OpenGL scale",
            info: "How many times the 3dfx card's resolution OpenGL draws at.",
            category: "video",
            target: config("emulator", "voodoo_scale"),
            values: configured(&[("1", "1x"), ("2", "2x"), ("3", "3x"), ("4", "4x")]),
        },
        Definition {
            key: "voodoo_msaa",
            desc: "3dfx OpenGL antialiasing",
            info: "Multisampling of the 3dfx card's triangles drawn with OpenGL.",
            category: "video",
            target: config("emulator", "voodoo_msaa"),
            values: configured(&[("off", "Off"), ("2", "2x"), ("4", "4x"), ("8", "8x")]),
        },
        Definition {
            key: "voodoo_dither",
            desc: "3dfx OpenGL dithering",
            info: "On dithers the 3dfx card's OpenGL picture to 16 bits as the card does, where the game turns dithering on, so it has the card's dot pattern. Off keeps 8 bits a colour: a smoother picture without the pattern.",
            category: "video",
            target: config("emulator", "voodoo_dither"),
            values: configured(&ON_OFF),
        },
        Definition {
            key: "toadforce_memory",
            desc: "ToadForce memory",
            info: "The megabytes of video memory the ToadForce has (Display adapter set to \
                   ToadForce). Changes when no program runs.",
            category: "advanced",
            target: config("emulator", "toadforce_memory"),
            values: configured(&[("32", "32 MB"), ("64", "64 MB"), ("128", "128 MB")]),
        },
        Definition {
            key: "toadforce_scale",
            desc: "ToadForce OpenGL scale",
            info: "How many times the ToadForce's resolution OpenGL draws at. The picture is at \
                   1x while something is drawn over it, such as the settings window.",
            category: "video",
            target: config("emulator", "toadforce_scale"),
            values: configured(&[("1", "1x"), ("2", "2x"), ("3", "3x"), ("4", "4x")]),
        },
        Definition {
            key: "toadforce_gamma",
            desc: "ToadForce gamma",
            info: "A gamma the ToadForce's 16- and 32-bit pictures are shown with, after the \
                   game's own. Off shows the game's own.",
            category: "advanced",
            target: config("emulator", "toadforce_gamma"),
            values: toadforce_gammas,
        },
        Definition {
            key: "toadforce_identity",
            desc: "ToadForce identity",
            info: "The card Windows programs are told the ToadForce is. Some games give a card \
                   they don't know a slow renderer or none, so by default it says it is a \
                   GeForce4 MX 440; its features stay the ToadForce's. Changes when no \
                   program runs.",
            category: "advanced",
            target: config("emulator", "toadforce_identity"),
            values: toadforce_identities,
        },
        Definition {
            key: "extra_vesa_modes",
            desc: "Extra VESA modes",
            info: "Modes larger than 1024x768 that DOS programs find. Auto gives the SVGA \
                   1280x1024 and 1600x1200. Try None if a game stops at its start or draws a \
                   garbled picture. Sizes work with the SVGA, ToadForce, Voodoo3 and Banshee as \
                   the display adapter. Changes when no program runs.",
            category: "video",
            target: config("emulator", "extra_vesa_modes"),
            values: extra_vesa_modes,
        },
        Definition {
            key: "vesa_memory",
            desc: "VESA memory",
            info: "The megabytes of video memory of the VESA modes. With Auto, games are \
                   told 4 MB, or more where an added mode needs it, and a mode larger than \
                   1024x768 has room for three pictures while it is set. Changes when no \
                   program runs.",
            category: "advanced",
            target: config("emulator", "vesa_memory"),
            values: configured(&[
                ("auto", "Auto"),
                ("4", "4 MB"),
                ("8", "8 MB"),
                ("16", "16 MB"),
                ("32", "32 MB"),
                ("64", "64 MB"),
            ]),
        },
        Definition {
            key: "almanac_auto_lookup",
            desc: "Automatic almanac lookup",
            info: "Whether starting a game sends its program's name, size and checksums to almanac.rust-dos.com, to find settings, a gamepad mapping and touch settings that players reported. Rust-DOS asks before it uses them. Left to rust-dos.conf, and with nothing there, the first game asks you.",
            category: "system",
            target: config("emulator", "almanac_auto_lookup"),
            values: configured(&[("ask", "On, asks before it changes settings"), ("off", "Off")]),
        },
        Definition {
            key: "cycles",
            desc: "CPU speed",
            info: "Instructions a millisecond. Max runs as fast as the host goes; auto gives a \
                   game as much as makes its frames come faster, up to the display's refresh rate. \
                   A speed or a range (such as auto 10000-60000) in a game's profile goes before \
                   this: type it in the settings window (Ctrl+F12 or L3+R3) while the game plays, \
                   and save it with F2. For content without a profile, such as a program or a \
                   disk image, it counts only with this option at its default.",
            category: "system",
            target: config("emulator", "cycles"),
            values: cycles,
        },
        Definition {
            key: "cpu",
            desc: "Processor",
            info: "The processor programs see.",
            category: "system",
            target: config("emulator", "cpu"),
            values: configured(&[
                ("386", "386"),
                ("486", "486DX"),
                ("pentium", "Pentium"),
                ("pentium_mmx", "Pentium MMX"),
                ("k6_2", "AMD K6-2"),
                ("pentium_pro", "Pentium Pro"),
                ("pentium_ii", "Pentium II"),
                ("pentium_iii", "Pentium III"),
            ]),
        },
        Definition {
            key: "core",
            desc: "CPU core",
            info: "Auto is the dynamic recompiler, or the slower interpreter where the device can't run it.",
            category: "system",
            target: config("emulator", "core"),
            values: configured(&[
                ("auto", "Auto"),
                ("dynamic", "Dynamic recompiler"),
                ("normal", "Interpreter"),
            ]),
        },
        Definition {
            key: "memsize",
            desc: "Memory (restart)",
            info: "RAM in MB, up to 64 MB on a 386, 128 MB on a 486, 256 MB on a Pentium and 512 MB \
                   on a Pentium MMX or later. Without a size here or in rust-dos.conf, 16 MB up to \
                   a Pentium, 32 MB with a Pentium MMX, K6-2 or Pentium Pro, 64 MB with a Pentium \
                   II and 128 MB with a Pentium III or a ToadForce; with Built-in Windows On, or \
                   in a game whose profile says windows=builtin, 64 MB at least. Takes effect \
                   when the content is started again.",
            category: "system",
            target: config("emulator", "memsize"),
            values: configured(&[
                ("4", "4 MB"),
                ("8", "8 MB"),
                ("16", "16 MB"),
                ("32", "32 MB"),
                ("64", "64 MB"),
                ("128", "128 MB"),
                ("256", "256 MB"),
                ("512", "512 MB"),
            ]),
        },
        Definition {
            key: "ems",
            desc: "Expanded memory (EMS)",
            info: "Changes when no program runs.",
            category: "system",
            target: config("emulator", "ems"),
            values: configured(&ON_OFF),
        },
        Definition {
            key: "umb",
            desc: "Upper memory blocks",
            info: "Changes when no program runs.",
            category: "system",
            target: config("emulator", "umb"),
            values: configured(&ON_OFF),
        },
        Definition {
            key: "dpmi",
            desc: "DPMI host",
            info: "The DOS Protected Mode Interface that DOS extenders use.",
            category: "system",
            target: config("emulator", "dpmi"),
            values: configured(&ON_OFF),
        },
        Definition {
            key: "builtin_windows",
            desc: "Built-in Windows",
            info: "Rust-DOS's own Windows, which runs Windows 95, 98 and 3.1 programs started at \
                   the DOS prompt. Auto starts it when a Windows program runs; Off runs a Windows \
                   program's DOS stub instead. A game whose profile says windows=builtin has it \
                   on while it plays. Changes when no program runs.",
            category: "system",
            target: config("emulator", "builtin_windows"),
            values: configured(&[
                ("auto", "Auto (for Windows programs)"),
                ("true", "On"),
                ("false", "Off"),
            ]),
        },
        Definition {
            key: "windows_version",
            desc: "Windows version",
            info: "The version the built-in Windows says it is. Under 95 a program that needs a \
                   function Windows 98 added doesn't start. Most games were tested under 98 SE. \
                   Takes effect for the next Windows program that starts when none runs.",
            category: "system",
            target: config("emulator", "windows_version"),
            values: configured(&[("95", "95"), ("98", "98"), ("98se", "98 SE")]),
        },
        Definition {
            key: "windows_locale",
            desc: "Windows language",
            info: "The language edition of Windows 98 the built-in Windows is. A program made \
                   for another language's Windows needs it to show its text. Takes effect for \
                   the next Windows program that starts when none runs.",
            category: "system",
            target: config("emulator", "windows_locale"),
            values: locales,
        },
        Definition {
            key: "windows_resolution",
            desc: "Windows resolution",
            info: "The size of the built-in Windows' desktop; auto is 800x600. A game that fills \
                   the screen only in a 640x480 window needs 640x480. Takes effect for the next \
                   Windows program that starts when none runs.",
            category: "system",
            target: config("emulator", "windows_resolution"),
            values: configured(&[
                ("auto", "Auto (800x600)"),
                ("640x480", "640x480"),
                ("800x600", "800x600"),
                ("1024x768", "1024x768"),
            ]),
        },
        Definition {
            key: "windows_color_depth",
            desc: "Windows color depth",
            info: "The depth of the built-in Windows' desktop; auto is the display adapter's own, \
                   True Color on most. A game that needs 256 colors needs 8-bit. Takes effect for \
                   the next Windows program that starts when none runs.",
            category: "advanced",
            target: config("emulator", "windows_color_depth"),
            values: configured(&[
                ("auto", "Auto (the display adapter's)"),
                ("8", "8-bit, 256 colors"),
                ("16", "16-bit High Color"),
                ("24", "24-bit True Color"),
                ("32", "32-bit True Color"),
            ]),
        },
        Definition {
            key: "dos_version",
            desc: "DOS version",
            info: "The version of DOS programs are told.",
            category: "system",
            target: config("emulator", "dos_version"),
            values: configured(&[("5.00", "5.00"), ("6.22", "6.22"), ("7.00", "7.00"), ("7.10", "7.10")]),
        },
        Definition {
            key: "sbtype",
            desc: "Sound Blaster",
            info: "Changes when no program runs. The AWE32's instruments need its ROM, awe32.raw, in the \
                   frontend's system directory.",
            category: "audio",
            target: config("sound", "sbtype"),
            values: configured(&[
                ("sb16", "Sound Blaster 16"),
                ("awe32", "Sound Blaster AWE32"),
                ("sbpro2", "Sound Blaster Pro 2"),
                ("sbpro1", "Sound Blaster Pro"),
                ("sb2", "Sound Blaster 2.0"),
                ("gb", "Game Blaster (CMS)"),
                ("none", "None"),
            ]),
        },
        Definition {
            key: "sbbase",
            desc: "Sound Blaster port",
            info: "The Sound Blaster's I/O port, as its BLASTER variable gives it to programs. \
                   Changes when no program runs.",
            category: "advanced",
            target: config("sound", "sbbase"),
            values: sb_bases,
        },
        Definition {
            key: "sbirq",
            desc: "Sound Blaster IRQ",
            info: "The Sound Blaster's interrupt. Changes when no program runs.",
            category: "advanced",
            target: config("sound", "irq"),
            values: configured(&[
                ("2", "2"),
                ("3", "3"),
                ("5", "5"),
                ("7", "7"),
                ("9", "9"),
                ("10", "10"),
                ("11", "11"),
                ("12", "12"),
                ("15", "15"),
            ]),
        },
        Definition {
            key: "sbdma",
            desc: "Sound Blaster DMA",
            info: "The Sound Blaster's 8-bit DMA channel. Changes when no program runs.",
            category: "advanced",
            target: config("sound", "dma"),
            values: configured(&[("0", "0"), ("1", "1"), ("3", "3")]),
        },
        Definition {
            key: "sbhdma",
            desc: "Sound Blaster high DMA",
            info: "The 16-bit DMA channel of the Sound Blaster 16 and AWE32. Changes when no \
                   program runs.",
            category: "advanced",
            target: config("sound", "hdma"),
            values: configured(&[("5", "5"), ("6", "6"), ("7", "7")]),
        },
        Definition {
            key: "opl",
            desc: "FM synthesizer",
            info: "The OPL chip of the AdLib and the Sound Blasters.",
            category: "audio",
            target: config("sound", "opl"),
            values: configured(&[
                ("auto", "Auto (two OPL2s on an SB Pro, else OPL3)"),
                ("opl3", "OPL3"),
                ("opl2", "OPL2 (AdLib)"),
                ("dualopl2", "Two OPL2s (SB Pro 1)"),
            ]),
        },
        Definition {
            key: "gus",
            desc: "Gravis Ultrasound",
            info: "Changes when no program runs.",
            category: "audio",
            target: config("sound", "gus"),
            values: configured(&ON_OFF),
        },
        Definition {
            key: "gusbase",
            desc: "Gravis Ultrasound port",
            info: "The Ultrasound's I/O port, as its ULTRASND variable gives it to programs. \
                   Changes when no program runs.",
            category: "advanced",
            target: config("sound", "gusbase"),
            values: configured(&[
                ("210", "210h"),
                ("220", "220h"),
                ("240", "240h"),
                ("250", "250h"),
                ("260", "260h"),
            ]),
        },
        Definition {
            key: "gusirq",
            desc: "Gravis Ultrasound IRQ",
            info: "The Ultrasound's interrupt. Changes when no program runs.",
            category: "advanced",
            target: config("sound", "gusirq"),
            values: configured(&[
                ("2", "2"),
                ("3", "3"),
                ("5", "5"),
                ("7", "7"),
                ("11", "11"),
                ("12", "12"),
                ("15", "15"),
            ]),
        },
        Definition {
            key: "gusdma",
            desc: "Gravis Ultrasound DMA",
            info: "The Ultrasound's DMA channel. Changes when no program runs.",
            category: "advanced",
            target: config("sound", "gusdma"),
            values: configured(&[("1", "1"), ("3", "3"), ("5", "5"), ("6", "6"), ("7", "7")]),
        },
        Definition {
            key: "midisynth",
            desc: "MIDI synthesizer",
            info: "What plays the music sent to the MPU-401. A SoundFont is set in rust-dos.conf, \
                   in the rust-dos folder of the frontend's system directory. The MT-32's ROMs go in a \
                   mt32-roms folder there, the Sound Canvas's in a sc55-roms folder.",
            category: "audio",
            target: config("sound", "midisynth"),
            values: configured(&[
                ("auto", "Auto"),
                ("soundfont", "SoundFont"),
                ("gus", "Ultrasound patches"),
                ("mt32", "Roland MT-32 (munt)"),
                ("sc55", "Roland Sound Canvas SC-55"),
                ("none", "None"),
            ]),
        },
        Definition {
            key: "keyboard_layout",
            desc: "Keyboard layout",
            info: "The layout DOS types with, as KEYB would set it.",
            category: "input",
            target: config("emulator", "keyboard_layout"),
            values: layouts,
        },
        Definition {
            key: "joysticktype",
            desc: "Game port",
            info: "What the game port has: the gamepads of ports 1 and 2 as joysticks.",
            category: "input",
            target: config("joystick", "joysticktype"),
            values: configured(&[
                ("auto", "Auto"),
                ("4axis", "One joystick with 4 axes"),
                ("2axis", "Two joysticks"),
                ("none", "None"),
            ]),
        },
        Definition {
            key: "mouse_speed",
            desc: "Mouse speed",
            info: "How far the DOS mouse moves for the host's.",
            category: "input",
            target: Target::Core,
            values: values(&[
                ("1.0", "1x"),
                ("1.5", "1.5x"),
                ("2.0", "2x"),
                ("3.0", "3x"),
                ("0.25", "0.25x"),
                ("0.5", "0.5x"),
                ("0.75", "0.75x"),
            ]),
        },
        Definition {
            key: "direct_touch",
            desc: "Direct touch",
            info: "For a touchscreen: the pointer goes where you tap. Good for adventures, \
                   strategy and management games. Tap to left-click, move the finger to drag, tap \
                   with two fingers to right-click. Leave it off for games that steer by the \
                   mouse's motion, such as shooters, and for a booted Windows. Replaces relative \
                   mouse input. Automatic does what the game's profile says or what you took from \
                   the almanac, and is off otherwise.",
            category: "input",
            target: Target::Core,
            values: values(&[
                ("auto", "Automatic"),
                ("off", "Off"),
                ("on", "On"),
                ("hidden", "On, hide pointer"),
            ]),
        },
        Definition {
            key: "touch_hold",
            desc: "Direct touch: long press",
            info: "What a finger that stays in its place does with Direct touch on. Right click \
                   presses the right button after half a second, for games that give orders with \
                   it. The left button then goes down only when the finger moves or lifts. \
                   Automatic does what the game's profile or the almanac says, and holds the left \
                   button otherwise.",
            category: "input",
            target: Target::Core,
            values: values(&[
                ("auto", "Automatic"),
                ("left", "Hold the left button"),
                ("right", "Right click"),
            ]),
        },
        Definition {
            key: "analog_mouse",
            desc: "Right stick moves the mouse",
            info: "The right analog stick of the gamepad in port 1 moves the mouse, with L2 and R2 its buttons.",
            category: "input",
            target: Target::Core,
            values: values(&[("false", "Off"), ("true", "On")]),
        },
        Definition {
            key: "printer",
            desc: "Printer",
            info: "An Epson printer on LPT1 for programs to print to. Printouts go to the rust-dos folder \
                   of the frontend's save directory, in printouts; a job ends after 3 seconds without printing.",
            category: "system",
            target: config("printer", "output"),
            values: configured(&[
                ("pdf", "PDF documents"),
                ("png", "PNG pictures"),
                ("file", "File (as sent)"),
                ("none", "None"),
            ]),
        },
        Definition {
            key: "boot_os",
            desc: "Boot OS",
            info: "Start a game's zip, .dosz or folder in an operating system installed on a hard disk image \
                   in the system folder's rust-dos/os folder: the image as C:, its changes kept \
                   for each game apart, and the game as D:. A game with a configuration of its own runs as that says.",
            category: "system",
            target: Target::Core,
            values: os_values(),
        },
        Definition {
            key: "boot",
            desc: "Boot disk images",
            info: "Start a floppy or hard disk image given as content from its boot sector (BOOT) \
                   rather than at the DOS prompt with it as a drive.",
            category: "system",
            target: Target::Core,
            values: values(&[("false", "Off"), ("true", "On")]),
        },
    ]
}

/// The options' values, by key without the prefix.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(BTreeMap<String, String>);

impl Values {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.0.insert(key.to_string(), value.to_string());
    }

    /// The configuration text the values make: a line for each setting not
    /// left to rust-dos.conf.
    pub fn config_text(&self) -> String {
        let mut sections: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for def in definitions() {
            let Target::Config(section, key) = def.target else { continue };
            match self.get(def.key) {
                None | Some("default") => {}
                // Only what the option offers.
                Some(value) if def.values.iter().any(|(v, _)| v == value) => {
                    sections.entry(section).or_default().push(format!("{}={}", key, value))
                }
                Some(value) if key == "aspect" => {
                    if let Some(aspect) = rust_dos::config::AspectRatio::parse(value) {
                        sections.entry(section).or_default().push(format!("{}={}", key, aspect.name()));
                    }
                }
                Some(_) => {}
            }
        }
        sections.iter().map(|(section, lines)| format!("[{}]\n{}\n", section, lines.join("\n"))).collect()
    }

    pub fn mouse_speed(&self) -> f64 {
        self.get("mouse_speed").and_then(|v| v.parse().ok()).filter(|s: &f64| *s > 0.0).unwrap_or(1.0)
    }

    pub fn analog_mouse(&self) -> bool {
        self.get("analog_mouse") == Some("true")
    }

    /// What the player chose for a touchscreen. An option on *Automatic*
    /// leaves its setting open.
    pub fn touch(&self) -> Touch {
        let mut touch = Touch::default();
        for key in ["direct_touch", "touch_hold"] {
            let _ = touch.set(key, self.get(key).unwrap_or_default());
        }
        touch
    }

    /// The OS image to start games in.
    pub fn boot_os(&self) -> Option<&str> {
        self.get("boot_os").filter(|v| !v.is_empty() && *v != "none")
    }

    pub fn boot(&self) -> bool {
        self.get("boot") == Some("true")
    }
}

/// The C strings of the options, as the frontend is handed them, kept for
/// as long as it may look at them.
struct Declared {
    _strings: Vec<CString>,
    categories: Vec<retro_core_option_v2_category>,
    definitions: Vec<retro_core_option_v2_definition>,
    variables: Vec<retro_variable>,
}

thread_local! {
    /// The options as they were handed over, by the OS images in them. The
    /// core can stay in memory from one content to the next (almanac.rs),
    /// and a frontend may still look at those it got before.
    static DECLARED: RefCell<Vec<(Vec<String>, Rc<Declared>)>> = const { RefCell::new(Vec::new()) };
}

/// The options with the OS images that there are now.
fn declared_now() -> Rc<Declared> {
    let images = OS_IMAGES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    DECLARED.with_borrow_mut(|all| {
        if let Some((_, before)) = all.iter().find(|(with, _)| *with == images) {
            return Rc::clone(before);
        }
        let new = Rc::new(declared());
        all.push((images, Rc::clone(&new)));
        new
    })
}

fn declared() -> Declared {
    let mut strings = Vec::new();
    let mut c = |s: &str| {
        let s = CString::new(s).expect("option text without NUL");
        let p = s.as_ptr();
        strings.push(s);
        p
    };
    let mut categories: Vec<retro_core_option_v2_category> = CATEGORIES
        .iter()
        .map(|&(key, desc, info)| retro_core_option_v2_category { key: c(key), desc: c(desc), info: c(info) })
        .collect();
    categories.push(retro_core_option_v2_category { key: ptr::null(), desc: ptr::null(), info: ptr::null() });
    let mut defs = Vec::new();
    let mut variables = Vec::new();
    for def in definitions() {
        let none = retro_core_option_value { value: ptr::null(), label: ptr::null() };
        let mut values = [none; RETRO_NUM_CORE_OPTION_VALUES_MAX];
        for (slot, (value, label)) in values.iter_mut().zip(def.values.iter()) {
            *slot = retro_core_option_value { value: c(value), label: c(label) };
        }
        let key = format!("{}{}", PREFIX, def.key);
        defs.push(retro_core_option_v2_definition {
            key: c(&key),
            desc: c(def.desc),
            desc_categorized: ptr::null(),
            info: c(def.info),
            info_categorized: ptr::null(),
            category_key: c(def.category),
            values,
            default_value: c(&def.values[0].0),
        });
        // Version 0: "Description; first|second|...", the first the default.
        let list: Vec<&str> = def.values.iter().map(|(v, _)| v.as_str()).collect();
        variables.push(retro_variable { key: c(&key), value: c(&format!("{}; {}", def.desc, list.join("|"))) });
        // The option's old key, with its values, for version 2 only:
        // version 0 can't hide an option (`declare`).
        if let Some(&(old, _)) = OLD_KEYS.iter().find(|&&(_, new)| new == def.key) {
            let mut values = [none; RETRO_NUM_CORE_OPTION_VALUES_MAX];
            for (slot, (value, label)) in values.iter_mut().zip(def.values.iter()) {
                *slot = retro_core_option_value { value: c(value), label: c(label) };
            }
            defs.push(retro_core_option_v2_definition {
                key: c(&format!("{}{}", PREFIX, old)),
                desc: c(def.desc),
                desc_categorized: ptr::null(),
                info: c(def.info),
                info_categorized: ptr::null(),
                category_key: c(def.category),
                values,
                default_value: c(&def.values[0].0),
            });
        }
    }
    let none = retro_core_option_value { value: ptr::null(), label: ptr::null() };
    defs.push(retro_core_option_v2_definition {
        key: ptr::null(),
        desc: ptr::null(),
        desc_categorized: ptr::null(),
        info: ptr::null(),
        info_categorized: ptr::null(),
        category_key: ptr::null(),
        values: [none; RETRO_NUM_CORE_OPTION_VALUES_MAX],
        default_value: ptr::null(),
    });
    variables.push(retro_variable { key: ptr::null(), value: ptr::null() });
    Declared { _strings: strings, categories, definitions: defs, variables }
}

/// Tell the frontend the options: version 2 where it has it, its
/// categories where it shows them, else the plain variables.
pub fn declare(env: retro_environment_t) {
    let mut dir: *const c_char = ptr::null();
    // SAFETY: GET_SYSTEM_DIRECTORY takes a `const char **`.
    if unsafe { env(RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY, &mut dir as *mut _ as *mut c_void) } && !dir.is_null() {
        let system = unsafe { std::ffi::CStr::from_ptr(dir) }.to_string_lossy().into_owned();
        crate::content::add_os_dirs(std::path::Path::new(&system));
        let mut names: Vec<String> = Vec::new();
        for (name, _) in rust_dos::os_images::list() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        *OS_IMAGES.lock().unwrap_or_else(|e| e.into_inner()) = names;
    }
    let declared = declared_now();
    let mut version = 0u32;
    let asked = &mut version as *mut u32 as *mut c_void;
    // SAFETY: the calls' data is what libretro.h says they take, and lives
    // in `DECLARED` for as long as the thread does.
    unsafe {
        if !env(RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION, asked) {
            version = 0;
        }
        if version >= 2 {
            let options = retro_core_options_v2 {
                categories: declared.categories.as_ptr(),
                definitions: declared.definitions.as_ptr(),
            };
            // A frontend of version 2 takes the options whatever the call
            // returns, which only says whether it shows the categories
            // (libretro.h). The plain variables after them would replace
            // them, and with them the old keys.
            env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2, &options as *const _ as *mut c_void);
            hide_old_keys(env);
            declare_display(env);
            return;
        }
        env(RETRO_ENVIRONMENT_SET_VARIABLES, declared.variables.as_ptr() as *mut c_void);
    }
}

thread_local! {
    /// Whether the frontend has the old keys (`OLD_KEYS`) as options, which
    /// it can then set (`move_old_values`).
    static OLD_KEYS_DECLARED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Hide the old keys (`OLD_KEYS`) from the menu, whatever the cards: the
/// new keys are the options the player sets.
fn hide_old_keys(env: retro_environment_t) {
    OLD_KEYS_DECLARED.with(|d| d.set(true));
    for (old, _) in OLD_KEYS {
        let key = CString::new(format!("{}{}", PREFIX, old)).unwrap();
        let display = retro_core_option_display { key: key.as_ptr(), visible: false };
        // SAFETY: SET_CORE_OPTIONS_DISPLAY takes a retro_core_option_display,
        // which the frontend reads during the call.
        unsafe {
            env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY, &display as *const _ as *mut c_void);
        }
    }
}

/// The cards and parts of the machine that have options of their own,
/// which the menu shows only while they are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cards {
    toadforce: bool,
    verite: bool,
    /// A Voodoo3 or Banshee as the display adapter, and the add-on card.
    voodoo_adapter: bool,
    voodoo_add_on: bool,
    /// A Sound Blaster or Game Blaster at a port; one with an IRQ and DMA;
    /// one with a 16-bit DMA channel.
    sb_port: bool,
    sb_irq: bool,
    sb_high_dma: bool,
    gus: bool,
    win32: bool,
}

impl Cards {
    /// With every card, which shows every option.
    const ALL: Cards = Cards {
        toadforce: true,
        verite: true,
        voodoo_adapter: true,
        voodoo_add_on: true,
        sb_port: true,
        sb_irq: true,
        sb_high_dma: true,
        gus: true,
        win32: true,
    };

    /// Those the machine's settings have.
    pub fn of(s: &rust_dos::config::Settings) -> Cards {
        let sound = &s.sound;
        Cards {
            toadforce: s.machine.is_toadforce(),
            verite: s.machine.is_verite(),
            voodoo_adapter: s.machine.voodoo_board().is_some(),
            voodoo_add_on: s.voodoo.enabled,
            sb_port: sound.sb_installed || sound.game_blaster,
            sb_irq: sound.sb_installed,
            sb_high_dma: sound.sb_installed && sound.sb.model.is_sb16(),
            gus: sound.gus.enabled,
            win32: s.win32 != rust_dos::config::Win32Mode::Off,
        }
    }

    /// With the options set to other than `default` over these: they
    /// are what the machine gets once the frontend's menu closes.
    fn with_options(mut self, values: &Values) -> Cards {
        let set = |key| values.get(key).filter(|v| *v != "default");
        if let Some(machine) = set("machine") {
            self.toadforce = machine == "svga_toadforce";
            self.verite = machine == "svga_verite";
            self.voodoo_adapter = matches!(machine, "svga_voodoo3" | "svga_banshee");
        }
        if let Some(on) = set("voodoo") {
            self.voodoo_add_on = on == "true";
        }
        if let Some(model) = set("sbtype") {
            self.sb_port = model != "none";
            self.sb_irq = !matches!(model, "none" | "gb");
            self.sb_high_dma = matches!(model, "sb16" | "awe32");
        }
        if let Some(on) = set("gus") {
            self.gus = on == "true";
        }
        if let Some(mode) = set("builtin_windows") {
            self.win32 = mode != "false";
        }
        self
    }

    /// Whether the option `key` (without the prefix) is for something
    /// these have; the options of no card in particular always are.
    fn show(self, key: &str) -> bool {
        match key {
            "verite_risc" => self.verite,
            "toadforce_memory" | "toadforce_scale" | "toadforce_gamma" | "toadforce_identity" => {
                self.toadforce
            }
            "voodoo_scale" | "voodoo_msaa" | "voodoo_dither" => {
                self.voodoo_adapter || self.voodoo_add_on
            }
            "sbbase" => self.sb_port,
            "sbirq" | "sbdma" => self.sb_irq,
            "sbhdma" => self.sb_high_dma,
            "gusbase" | "gusirq" | "gusdma" => self.gus,
            "windows_version" | "windows_locale" | "windows_resolution" | "windows_color_depth" => {
                self.win32
            }
            _ => true,
        }
    }
}

/// The frontend's environment callback, for the display callback, and the
/// cards of the machine as its settings last were, with the options those
/// settings were made with; None before it starts.
static ENV: std::sync::Mutex<Option<retro_environment_t>> = std::sync::Mutex::new(None);
static MACHINE: std::sync::Mutex<Option<(Cards, Values)>> = std::sync::Mutex::new(None);
/// Each card's option as the menu was last told to show it.
static SHOWN: std::sync::Mutex<BTreeMap<&'static str, bool>> =
    std::sync::Mutex::new(BTreeMap::new());

/// The machine's settings changed: what the menu shows follows them.
/// `options` are the options they were made with.
pub fn machine_changed(settings: &rust_dos::config::Settings, options: &Values) {
    let machine = (Cards::of(settings), options.clone());
    *MACHINE.lock().unwrap_or_else(|e| e.into_inner()) = Some(machine);
    // Told now, as the frontend may call back only when an option
    // changes, not when its menu opens.
    if !SHOWN.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        update_display();
    }
}

/// The cards whose options the menu shows: the machine's, under the
/// options changed since its settings were made, which it gets once the
/// frontend's menu closes. An option the settings were made with stays
/// under what is over it, the content's configuration, a game's profile
/// or a saved state, which the settings have already. Before the machine
/// starts, every card under the options.
fn shown_cards(machine: Option<&(Cards, Values)>, values: &Values) -> Cards {
    let Some((cards, made_with)) = machine else {
        return Cards::ALL.with_options(values);
    };
    let mut changed = Values::default();
    for (key, value) in &values.0 {
        if made_with.get(key) != Some(value.as_str()) {
            changed.set(key, value);
        }
    }
    cards.with_options(&changed)
}

/// Tell the frontend which options to show: each card's options only
/// with that card (`Cards::show`). True if any of them changed.
fn update_display() -> bool {
    let Some(env) = *ENV.lock().unwrap_or_else(|e| e.into_inner()) else { return false };
    let machine = MACHINE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let cards = shown_cards(machine.as_ref(), &read(env));
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let mut changed = false;
    for def in definitions() {
        let visible = cards.show(def.key);
        if shown.get(def.key) == Some(&visible) {
            continue;
        }
        shown.insert(def.key, visible);
        changed = true;
        let key = CString::new(format!("{}{}", PREFIX, def.key)).unwrap();
        let display = retro_core_option_display { key: key.as_ptr(), visible };
        // SAFETY: SET_CORE_OPTIONS_DISPLAY takes a retro_core_option_display,
        // which the frontend reads during the call.
        unsafe {
            env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY, &display as *const _ as *mut c_void);
        }
    }
    changed
}

unsafe extern "C" fn update_display_callback() -> bool {
    update_display()
}

/// Hand the frontend the display callback, and show the options as the
/// cards are now.
fn declare_display(env: retro_environment_t) {
    *ENV.lock().unwrap_or_else(|e| e.into_inner()) = Some(env);
    let callback =
        retro_core_options_update_display_callback { callback: Some(update_display_callback) };
    // SAFETY: the call takes a retro_core_options_update_display_callback,
    // which the frontend copies.
    let taken = unsafe {
        env(
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK,
            &callback as *const _ as *mut c_void,
        )
    };
    // A frontend that never calls back would keep the options hidden as
    // they are now: it shows them all.
    if !taken {
        return;
    }
    SHOWN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    update_display();
}

/// The value the frontend has for the option `key` (without the prefix).
fn get(env: retro_environment_t, key: &str) -> Option<String> {
    let key = CString::new(format!("{}{}", PREFIX, key)).unwrap();
    let mut var = retro_variable { key: key.as_ptr(), value: ptr::null() };
    // SAFETY: GET_VARIABLE takes a retro_variable, and gives back a
    // string valid until the next call.
    let found = unsafe { env(RETRO_ENVIRONMENT_GET_VARIABLE, &mut var as *mut _ as *mut c_void) };
    if !found || var.value.is_null() {
        return None;
    }
    let value = unsafe { std::ffi::CStr::from_ptr(var.value as *const c_char) };
    Some(value.to_string_lossy().into_owned())
}

/// Set the option `key` (without the prefix) to `value` in the frontend,
/// which saves it. False if the frontend can't (SET_VARIABLE).
pub fn set(env: retro_environment_t, key: &str, value: &str) -> bool {
    let key = CString::new(format!("{}{}", PREFIX, key)).unwrap();
    let value = CString::new(value).unwrap();
    let var = retro_variable { key: key.as_ptr(), value: value.as_ptr() };
    // SAFETY: SET_VARIABLE takes a retro_variable, which the frontend
    // reads during the call.
    unsafe { env(RETRO_ENVIRONMENT_SET_VARIABLE, &var as *const _ as *mut c_void) }
}

/// The options' values as the frontend has them now.
pub fn read(env: retro_environment_t) -> Values {
    let mut values = Values::default();
    let definitions = definitions();
    for def in &definitions {
        if let Some(value) = get(env, def.key) {
            values.set(def.key, &value);
        }
    }
    move_old_values(env, &definitions, &mut values);
    values
}

/// A value the player chose under an old key (`OLD_KEYS`), where the new
/// key has its default, is the new key's: the core sets the new key to it
/// and the old one back to its default, so the frontend saves it under
/// the new key and the old one no longer counts. A frontend that can't set
/// an option (SET_VARIABLE) keeps it under the old key, and the core takes
/// it from there each time. Nothing tells the player.
///
/// Only where the old keys are options (`hide_old_keys`): RetroArch logs
/// an error for a key that isn't one. A frontend without version 2 of
/// the options starts the new keys at their defaults.
fn move_old_values(env: retro_environment_t, definitions: &[Definition], values: &mut Values) {
    if !OLD_KEYS_DECLARED.with(|d| d.get()) {
        return;
    }
    for (old, new) in OLD_KEYS {
        let Some(def) = definitions.iter().find(|d| d.key == new) else { continue };
        let default = def.values[0].0.as_str();
        if values.get(new).is_some_and(|v| v != default) {
            continue;
        }
        // Only a value the option still offers.
        let Some(value) = get(env, old)
            .filter(|v| v != default && def.values.iter().any(|(offered, _)| offered == v))
        else {
            continue;
        };
        values.set(new, &value);
        if set(env, new, &value) {
            set(env, old, default);
        }
    }
}

/// Whether the user changed an option since the last call.
pub fn updated(env: retro_environment_t) -> bool {
    let mut updated = false;
    // SAFETY: GET_VARIABLE_UPDATE takes a bool.
    unsafe { env(RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE, &mut updated as *mut bool as *mut c_void) && updated }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_make_configuration_text() {
        let mut values = Values::default();
        assert_eq!(values.config_text(), "");
        values.set("machine", "default");
        values.set("cycles", "10000");
        values.set("sbtype", "sb2");
        values.set("gus", "false");
        values.set("mouse_speed", "2.0");
        values.set("cpu", "z80");
        assert_eq!(values.config_text(), "[emulator]\ncycles=10000\n[sound]\nsbtype=sb2\ngus=false\n");
        assert_eq!(values.mouse_speed(), 2.0);
        let config = rust_dos::config::parse(&values.config_text(), std::path::Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    }

    /// The Windows language option lists every locale the built-in
    /// Windows has, by name and language, and the settings window's
    /// labels for the ports, as the menu shows them.
    #[test]
    fn the_windows_language_option_lists_every_locale() {
        let defs = definitions();
        let def = |key: &str| defs.iter().find(|d| d.key == key).unwrap_or_else(|| panic!("{key}"));
        let locales = &def("windows_locale").values;
        assert_eq!(locales[0].0, "default");
        let names: Vec<&str> = locales[1..].iter().map(|(v, _)| v.as_str()).collect();
        for name in ["en-US", "ru-RU", "pl-PL", "el-GR", "sr-Latn-YU", "ja-JP", "zh-TW"] {
            assert!(names.contains(&name), "{name} isn't in {names:?}");
        }
        assert_eq!(names.len(), 35, "{names:?}");
        assert!(locales.contains(&("ru-RU".to_string(), "ru-RU Russian".to_string())));
        assert!(def("sbbase").values.contains(&("220".to_string(), "220h".to_string())));
        assert!(def("toadforce_gamma").values.contains(&("1.5".to_string(), "1.5".to_string())));
    }

    /// The menu shows a card's options only with that card: as the
    /// machine has it where its option is `default`, else as the option
    /// says. The options of no card in particular always show.
    #[test]
    fn a_cards_options_show_only_with_that_card() {
        use rust_dos::config::{Settings, Win32Mode};
        use rust_dos::video::adapter::Adapter;
        let none = Values::default();
        // The default machine: SVGA, an SB16 and an Ultrasound, the
        // built-in Windows on demand, no 3D card.
        let plain = Cards::of(&Settings::default());
        for key in ["sbbase", "sbirq", "sbhdma", "gusirq", "windows_locale", "cycles", "machine"] {
            assert!(plain.with_options(&none).show(key), "{key}");
        }
        for key in [
            "toadforce_memory",
            "toadforce_scale",
            "toadforce_identity",
            "verite_risc",
            "voodoo_scale",
        ] {
            assert!(!plain.with_options(&none).show(key), "{key}");
        }

        let toadforce = Cards::of(&Settings { machine: Adapter::ToadForce, ..Settings::default() });
        assert!(toadforce.with_options(&none).show("toadforce_gamma"));
        // The option picks another card over rust-dos.conf's ToadForce.
        let mut values = Values::default();
        values.set("machine", "svga_verite");
        assert!(!toadforce.with_options(&values).show("toadforce_gamma"));
        assert!(toadforce.with_options(&values).show("verite_risc"));
        values.set("machine", "default");
        assert!(toadforce.with_options(&values).show("toadforce_gamma"));

        // A Voodoo3 as the adapter or the add-on card has the 3dfx options.
        values.set("machine", "svga_voodoo3");
        assert!(plain.with_options(&values).show("voodoo_msaa"));
        values.set("machine", "default");
        values.set("voodoo", "true");
        assert!(plain.with_options(&values).show("voodoo_msaa"));

        // A Game Blaster has a port and no IRQ; an SB Pro no 16-bit DMA.
        values.set("sbtype", "gb");
        let cards = plain.with_options(&values);
        assert!(cards.show("sbbase") && !cards.show("sbirq"));
        values.set("sbtype", "sbpro2");
        let cards = plain.with_options(&values);
        assert!(cards.show("sbdma") && !cards.show("sbhdma"));
        values.set("sbtype", "none");
        assert!(!plain.with_options(&values).show("sbbase"));
        values.set("gus", "false");
        assert!(!plain.with_options(&values).show("gusbase"));

        let off = Cards::of(&Settings { win32: Win32Mode::Off, ..Settings::default() });
        assert!(!off.with_options(&none).show("windows_version"));
        values.set("builtin_windows", "auto");
        assert!(off.with_options(&values).show("windows_version"));

        // Before the machine starts, everything shows.
        for def in definitions() {
            assert!(Cards::ALL.show(def.key), "{}", def.key);
        }
    }

    /// An option that a layer over it overrides, such as the content's
    /// own rust-dos.conf, leaves the machine's card shown; an option
    /// changed since the settings were made goes over them.
    #[test]
    fn only_options_changed_since_go_over_the_machine_s_cards() {
        use rust_dos::config::Settings;
        use rust_dos::video::adapter::Adapter;
        let toadforce = Cards::of(&Settings { machine: Adapter::ToadForce, ..Settings::default() });
        let mut made_with = Values::default();
        made_with.set("machine", "svga");
        let machine = (toadforce, made_with.clone());
        // The content's rust-dos.conf picked the ToadForce over the option.
        assert!(shown_cards(Some(&machine), &made_with).show("toadforce_gamma"));
        // The option changed in the menu picks the card the machine gets.
        let mut values = made_with.clone();
        values.set("machine", "svga_verite");
        let cards = shown_cards(Some(&machine), &values);
        assert!(!cards.show("toadforce_gamma") && cards.show("verite_risc"));
        // Before the machine starts, every card under the options.
        assert!(!shown_cards(None, &made_with).show("toadforce_gamma"));
    }

    /// The ports, IRQs and DMA channels, the ToadForce's details and the
    /// Windows color depth are under Advanced.
    #[test]
    fn rare_options_are_under_advanced() {
        let advanced: Vec<&str> = definitions()
            .into_iter()
            .filter(|d| d.category == "advanced")
            .map(|d| d.key)
            .collect();
        let keys = ["sbbase", "sbirq", "sbdma", "sbhdma", "gusbase", "toadforce_identity"];
        for key in keys.into_iter().chain(["windows_color_depth"]) {
            assert!(advanced.contains(&key), "{key}: {advanced:?}");
        }
        assert!(!advanced.contains(&"machine"));
    }

    /// A frontend for the tests: the options it was given, with the values
    /// of its options file, and whether it takes SET_VARIABLE.
    #[derive(Default)]
    struct Frontend {
        file: BTreeMap<String, String>,
        /// Each declared option's values, the default first.
        options: BTreeMap<String, Vec<String>>,
        values: BTreeMap<String, String>,
        hidden: Vec<String>,
        can_set: bool,
        /// Whether SET_CORE_OPTIONS_V2 says it shows no categories, as
        /// RetroArch does with "Core Option Categories" turned off.
        no_categories: bool,
        /// The last value GET_VARIABLE gave, kept until the next call.
        given: Option<CString>,
    }

    thread_local! {
        static FRONTEND: std::cell::RefCell<Frontend> = std::cell::RefCell::default();
    }

    fn text(p: *const c_char) -> String {
        unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }

    unsafe extern "C" fn frontend(cmd: u32, data: *mut c_void) -> bool {
        FRONTEND.with(|f| {
            let mut f = f.borrow_mut();
            match cmd {
                RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION => {
                    unsafe { *(data as *mut u32) = 2 };
                    true
                }
                RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2 => {
                    let options = unsafe { &*(data as *const retro_core_options_v2) };
                    let mut def = options.definitions;
                    while !unsafe { (*def).key }.is_null() {
                        let d = unsafe { &*def };
                        let key = text(d.key);
                        let values: Vec<String> = d
                            .values
                            .iter()
                            .take_while(|v| !v.value.is_null())
                            .map(|v| text(v.value))
                            .collect();
                        assert_eq!(values[0], text(d.default_value), "{key}");
                        let value = f
                            .file
                            .get(&key)
                            .filter(|v| values.contains(v))
                            .cloned()
                            .unwrap_or_else(|| values[0].clone());
                        f.values.insert(key.clone(), value);
                        f.options.insert(key, values);
                        def = unsafe { def.add(1) };
                    }
                    !f.no_categories
                }
                RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY => {
                    let display = unsafe { &*(data as *const retro_core_option_display) };
                    let key = text(display.key);
                    f.hidden.retain(|k| *k != key);
                    if !display.visible {
                        f.hidden.push(key);
                    }
                    true
                }
                RETRO_ENVIRONMENT_GET_VARIABLE => {
                    let var = unsafe { &mut *(data as *mut retro_variable) };
                    let Some(value) = f.values.get(&text(var.key)).cloned() else {
                        panic!("GET_VARIABLE of {}, which isn't an option", text(var.key));
                    };
                    let value = CString::new(value).unwrap();
                    var.value = value.as_ptr();
                    f.given = Some(value);
                    true
                }
                RETRO_ENVIRONMENT_SET_VARIABLE if f.can_set => {
                    let var = unsafe { &*(data as *const retro_variable) };
                    let (key, value) = (text(var.key), text(var.value));
                    let offered = f.options.get(&key).is_some_and(|v| v.contains(&value));
                    if offered {
                        f.values.insert(key, value);
                    }
                    offered
                }
                _ => false,
            }
        })
    }

    /// The frontend after the core declared its options and read them,
    /// twice, with the options file `file`; and the values the core read.
    fn start_frontend(file: &[(&str, &str)], can_set: bool) -> (Frontend, Values, Values) {
        FRONTEND.with(|f| {
            *f.borrow_mut() = Frontend {
                file: file.iter().map(|&(k, v)| (format!("rust_dos_{k}"), v.to_string())).collect(),
                can_set,
                ..Frontend::default()
            }
        });
        declare(frontend);
        let first = read(frontend);
        let again = read(frontend);
        (FRONTEND.with(|f| std::mem::take(&mut *f.borrow_mut())), first, again)
    }

    /// The options file of a player who chose the built-in Windows' and
    /// the almanac's options under their old keys: the frontend has them
    /// under the new keys once the core has read them, and the old keys
    /// back at their defaults, hidden. A choice under a new key stays over
    /// an old one.
    #[test]
    fn values_under_the_old_keys_move_to_the_new_ones() {
        let file = [
            ("win32", "false"),
            ("win32_version", "95"),
            ("win32_depth", "8"),
            ("win32_desktop", "1024x768"),
            ("almanac", "off"),
            ("win32_locale", "ru-RU"),
            ("windows_locale", "ja-JP"),
        ];
        let (frontend, first, again) = start_frontend(&file, true);
        for (key, value) in [
            ("builtin_windows", "false"),
            ("windows_version", "95"),
            ("windows_color_depth", "8"),
            ("windows_resolution", "1024x768"),
            ("almanac_auto_lookup", "off"),
            ("windows_locale", "ja-JP"),
        ] {
            assert_eq!(first.get(key), Some(value), "{key}");
            assert_eq!(frontend.values[&format!("rust_dos_{key}")], value, "{key}");
        }
        assert_eq!(first, again);
        for (old, _) in OLD_KEYS {
            let key = format!("rust_dos_{old}");
            assert!(frontend.hidden.contains(&key), "{key}");
            // The one whose new key has a choice of its own stays.
            let want = if old == "win32_locale" { "ru-RU" } else { "default" };
            assert_eq!(frontend.values[&key], want, "{key}");
            assert_eq!(first.get(old), None, "{old}");
        }
        assert!(first.config_text().contains("builtin_windows=false\n"), "{}", first.config_text());
        assert!(first.config_text().contains("windows_color_depth=8\n"));
    }

    /// A frontend without SET_VARIABLE keeps the values under the old keys,
    /// and the core reads them from there each time, as the new keys'.
    #[test]
    fn without_set_variable_the_old_keys_values_still_count() {
        let file = [("win32_version", "95"), ("win32_desktop", "640x480")];
        let (frontend, first, again) = start_frontend(&file, false);
        assert_eq!(first.get("windows_version"), Some("95"));
        assert_eq!(first.get("windows_resolution"), Some("640x480"));
        assert_eq!(first, again);
        assert_eq!(frontend.values["rust_dos_win32_version"], "95");
        assert_eq!(frontend.values["rust_dos_windows_version"], "default");
    }

    /// A frontend that shows no categories still takes the options of
    /// version 2, with the old keys, so their values move as with
    /// categories.
    #[test]
    fn without_categories_the_old_keys_values_still_move() {
        FRONTEND.with(|f| {
            *f.borrow_mut() = Frontend {
                file: [("rust_dos_win32_version".to_string(), "95".to_string())].into(),
                can_set: true,
                no_categories: true,
                ..Frontend::default()
            }
        });
        declare(frontend);
        let values = read(frontend);
        let frontend = FRONTEND.with(|f| std::mem::take(&mut *f.borrow_mut()));
        assert_eq!(values.get("windows_version"), Some("95"));
        assert_eq!(frontend.values["rust_dos_windows_version"], "95");
        assert_eq!(frontend.values["rust_dos_win32_version"], "default");
        assert!(frontend.hidden.contains(&"rust_dos_win32_version".to_string()));
    }

    /// The core can stay in memory from one content to the next: Boot OS
    /// has the images that are there as each is loaded.
    #[test]
    fn a_new_os_image_is_among_the_options_declared_next() {
        let boot_os = |images: &[&str]| {
            *OS_IMAGES.lock().unwrap() = images.iter().map(|i| i.to_string()).collect();
            let declared = declared_now();
            let text = |p| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy();
            let mut options = declared.variables.iter().filter(|v| !v.key.is_null());
            let option = options.find(|v| text(v.key) == "rust_dos_boot_os").unwrap();
            text(option.value).into_owned()
        };
        assert!(!boot_os(&[]).contains("win98"));
        assert!(boot_os(&["win98"]).ends_with("none|win98"));
        assert!(!boot_os(&[]).contains("win98"));
    }

    #[test]
    fn old_boolean_aspect_values_keep_their_meaning() {
        let mut values = Values::default();
        values.set("aspect", "true");
        assert_eq!(values.config_text(), "[emulator]\naspect=4:3\n");
        values.set("aspect", "false");
        assert_eq!(values.config_text(), "[emulator]\naspect=none\n");
    }

    #[test]
    fn every_option_fits_and_every_value_is_a_setting() {
        for def in definitions() {
            assert!(def.values.len() <= RETRO_NUM_CORE_OPTION_VALUES_MAX, "{}", def.key);
            assert!(CATEGORIES.iter().any(|c| c.0 == def.category), "{}", def.key);
            let Target::Config(section, key) = def.target else { continue };
            for (value, _) in def.values.iter().skip(1) {
                // Memory past the default 486's is for a larger CPU, and
                // a port, IRQ or DMA channel of one sound card may be the
                // other's default.
                let context = match key {
                    "memsize" => "cpu=pentium_mmx\n",
                    "sbbase" | "irq" | "dma" | "hdma" => "gus=false\n",
                    "gusbase" | "gusirq" | "gusdma" => "sbtype=none\n",
                    _ => "",
                };
                let text = format!("[{}]\n{}{}={}\n", section, context, key, value);
                let config = rust_dos::config::parse(&text, std::path::Path::new("/"), None);
                assert!(config.warnings.is_empty(), "{}: {:?}", text, config.warnings);
            }
        }
    }
}
