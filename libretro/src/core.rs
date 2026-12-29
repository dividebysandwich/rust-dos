//! The machine as the frontend runs it: one frame of emulated time for
//! each `retro_run`, its picture and sound handed over, and the
//! frontend's keyboard, mouse and gamepads fed in.

use std::collections::{HashMap, VecDeque};
use rust_dos::hostfs as fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rust_dos::audio;
use rust_dos::auto_pad::AutoPad;
use rust_dos::boot::{Startup, StartupItem};
use rust_dos::config_ui::osk::{self, Osk};
use rust_dos::config_ui::{ConfigUi, Frontend, UiKey};
use rust_dos::cpu::Cpu;
use rust_dos::disk::{DRIVE_C, DriveKind, MountOptions, Picked};
use rust_dos::exec::{self, NoHook};
use rust_dos::frontend_dirs;
use rust_dos::frontendlag::FrontendLag;
use rust_dos::hardware::{self, Hardware};
use rust_dos::joystick::{PadMode, PadState};
use rust_dos::keyboard;
use rust_dos::keylayout::Layout;
use rust_dos::mount::MountSpec;
use rust_dos::mouse::{BUTTON_LEFT, BUTTON_RIGHT};
use rust_dos::render::cards::CardsGl;
use rust_dos::render::host::{Card, no_opengl, wants_opengl};
use rust_dos::speedrange::{Front, GameSpeed};
use rust_dos::stats::{FrameTimes, Stats};
use rust_dos::timer::{CpuSpeed, PIT_HZ, Pacer};
use rust_dos::touch::{Direct, Hold};
use rust_dos::video::compose::Composition;
use rust_dos::video::{self, Frame};

use crate::almanac::{self, Lookup, Start};
use crate::content::{self, Base, Dirs};
use crate::ffi::*;
use crate::gl::RefusalNote;
use crate::host::{self, Machine};
use crate::keys;
use crate::memmap::Published;
use crate::options::{self, Values};
use crate::touchscreen::{Hand, HandInput};
use crate::{Callbacks, KeyEvent};

/// The frames the core hands over a second.
pub const FPS: f64 = 60.0;
/// Frames after which a picture that stands still is handed over again at
/// the latest: a frontend that made its video driver anew meanwhile, as
/// for full screen, has none to show.
const RESEND_FRAMES: u64 = 30;
/// Frames after which a picture that changed, and stands still since, is
/// handed over again first. The wait doubles each time, up to
/// `RESEND_FRAMES`. RetroArch's threaded video drops a picture it gets
/// while it still draws the one before, without a word, and a frame that
/// says nothing changed doesn't bring it back.
const FIRST_RESEND_FRAMES: u64 = 3;
/// The picture's largest size: the S3's 1600x1200.
pub const MAX_SIZE: (u32, u32) = (1600, 1200);
/// How long a key that started the content counts as held, in frames.
const HELD_FRAMES: u64 = 20;
/// The settings window: no window of its own to scale, but the host's
/// files to mount.
const LIBRETRO: Frontend = Frontend { window: false, host_files: true, osk: true };
/// Frames the text cursor shows, then doesn't.
const BLINK_FRAMES: u64 = 30;

/// How many frames' time a frame runs through the waits of a game's keys.
const AUTOINPUT_FAST_FRAMES: u64 = 8;

/// The devices the gamepad ports can have. A frontend gives a port that
/// the player never set `RETRO_DEVICE_JOYPAD`: the first port then finds
/// out what the game plays with (`AutoPad`), the second is a joystick.
pub const DEVICE_DEFAULT: u32 = RETRO_DEVICE_JOYPAD;
pub const DEVICE_KEYS: u32 = retro_device_subclass(RETRO_DEVICE_JOYPAD, 0);
pub const DEVICE_GAMEPORT: u32 = retro_device_subclass(RETRO_DEVICE_JOYPAD, 1);

/// The buttons down on the gamepads and the mouse, and the finger on the
/// screen, as the frontend has them.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pads: [u16; 2],
    mouse: u8,
    touched: bool,
    fingers: i16,
}

impl Held {
    fn now(cb: &Callbacks) -> Held {
        let pad = |port| {
            let down = |id: &u32| cb.input(port, RETRO_DEVICE_JOYPAD, 0, *id) != 0;
            (0..16).filter(down).fold(0u16, |b, id| b | 1 << id)
        };
        let pointer = |id| cb.input(0, RETRO_DEVICE_POINTER, 0, id);
        Held {
            pads: [pad(0), pad(1)],
            mouse: mouse_buttons(cb),
            touched: pointer(RETRO_DEVICE_ID_POINTER_PRESSED) != 0,
            fingers: pointer(RETRO_DEVICE_ID_POINTER_COUNT),
        }
    }

    /// Whether something is down that wasn't `before`.
    fn pressed_since(self, before: Held) -> bool {
        let pads = [0, 1].map(|port| self.pads[port] & !before.pads[port]);
        pads != [0, 0] || self.mouse & !before.mouse != 0 || self.touched && !before.touched
    }
}

/// The frontend's mouse buttons that are down, a bit for each.
fn mouse_buttons(cb: &Callbacks) -> u8 {
    [
        RETRO_DEVICE_ID_MOUSE_LEFT,
        RETRO_DEVICE_ID_MOUSE_RIGHT,
        RETRO_DEVICE_ID_MOUSE_MIDDLE,
    ]
    .iter()
    .enumerate()
    .filter(|&(_, &id)| cb.input(0, RETRO_DEVICE_MOUSE, 0, id) != 0)
    .fold(0u8, |b, (i, _)| b | 1 << i)
}

/// What a port's gamepad does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PadPlay {
    /// Nothing is in the port.
    None,
    /// The game port's joystick.
    Joystick,
    /// Its mapping: the game's own, or the keyboard layout.
    Mapping,
    /// The keyboard layout while the game doesn't read the game port, and
    /// the joystick while it does, with the layout's keys on the buttons
    /// that a joystick doesn't have.
    Either,
}

/// The frontend's buttons in the order of `padmap::INPUTS`.
const PAD_ORDER: [u32; 16] = [
    RETRO_DEVICE_ID_JOYPAD_UP,
    RETRO_DEVICE_ID_JOYPAD_DOWN,
    RETRO_DEVICE_ID_JOYPAD_LEFT,
    RETRO_DEVICE_ID_JOYPAD_RIGHT,
    RETRO_DEVICE_ID_JOYPAD_B,
    RETRO_DEVICE_ID_JOYPAD_A,
    RETRO_DEVICE_ID_JOYPAD_X,
    RETRO_DEVICE_ID_JOYPAD_Y,
    RETRO_DEVICE_ID_JOYPAD_L,
    RETRO_DEVICE_ID_JOYPAD_R,
    RETRO_DEVICE_ID_JOYPAD_L2,
    RETRO_DEVICE_ID_JOYPAD_R2,
    RETRO_DEVICE_ID_JOYPAD_L3,
    RETRO_DEVICE_ID_JOYPAD_R3,
    RETRO_DEVICE_ID_JOYPAD_SELECT,
    RETRO_DEVICE_ID_JOYPAD_START,
];

/// Where the frontend's disk control is: the drive whose disks it changes,
/// and the disk it picked while the drive was open.
#[derive(Debug, Default)]
pub struct DiskControl {
    /// The drive of the content's disks. Without it, the disk control is
    /// where `Core::follow_disks` says.
    pub drive: Option<u8>,
    /// The drive it had last, and the bus's `last_disc_drive` then.
    pub followed: Option<u8>,
    pub used: Option<u8>,
    /// The drive while the frontend has it open: another that the game
    /// reads meanwhile doesn't take its place.
    pub open: Option<u8>,
    /// What is mounted there, by which `Core::disk_drive` finds the drive
    /// once it has another letter.
    pub path: Option<PathBuf>,
    pub ejected: bool,
    /// The index picked, and the image that was there.
    pub pending: Option<(usize, Option<PathBuf>)>,
    /// Images from the frontend that no drive has yet, which come after the
    /// drive's own.
    pub loaded: Vec<PathBuf>,
    /// The images that the player loaded into the drives, which the machine
    /// after a reset may have too: a state of this one can name them.
    pub given: Vec<MountSpec>,
    /// Places `add_image_index` made for images yet to come.
    pub placeholders: usize,
}

pub struct Core {
    pub ui: ConfigUi,
    pub m: Machine,
    /// The content, and the options it was started with, for a reset.
    pub content: Option<PathBuf>,
    pub disk: DiskControl,
    pub memmap: Published,
    /// Whether a card of the machine, or of the machine the game's
    /// profile gives it, draws with the frontend's OpenGL
    /// (`rust_dos::render::host::wants_opengl`).
    pub opengl: bool,
    /// Whether the player knows that the frontend refused its OpenGL.
    refusal: RefusalNote,
    /// The save states' buffer size, once asked for.
    pub state_size: usize,
    stats: Stats,
    last_frame: Option<(Instant, FrameTimes)>,
    /// How late the frontend's sound buffer says the machine is, and the
    /// speed held in the game, kept for its next start.
    lag: FrontendLag,
    speed: GameSpeed,
    /// A state was loaded since the last frame (`rebase`), and the frontend
    /// ran the last frame ahead of its time.
    jumped: bool,
    raced: bool,
    /// The time the frame spent in the frontend, handing over its sound
    /// and picture: with audio sync or vsync, it waits there.
    frontend: Duration,
    /// The video card's picture, rendered where it changed, and with the
    /// cursors and the settings window on top, as handed over.
    picture: Frame,
    screen: Frame,
    composition: Composition,
    /// `screen` as a frontend without OpenGL gets it, in which frame
    /// (`frames`) it was handed over last, if the frontend shows it, and
    /// after how many more it is again though it stands still.
    xrgb: Vec<u32>,
    xrgb_shown: Option<u64>,
    xrgb_resend: u64,
    /// Whether the frontend takes `video_dupe`, once asked: RetroArch logs
    /// every time it is.
    can_dupe: Option<bool>,
    /// The size of the picture handed over: the 3dfx card's OpenGL
    /// picture's while it is shown, else `screen`'s.
    shown: Option<(u32, u32)>,
    /// Whether OpenGL drew the 3dfx card's picture last frame.
    voodoo_gl_shown: bool,
    /// Whether `picture` is the one colour it is while the ToadForce's
    /// picture comes from the GPU: the next frame drawn from card memory
    /// draws all of it.
    toadforce_blank: bool,
    /// The size and aspect the frontend was told, and the largest size.
    geometry: Option<retro_game_geometry>,
    max_size: (u32, u32),
    /// Emulated time at the end of the frame running, in PIT ticks, and
    /// the sixtieths of a tick left over.
    target_ticks: u64,
    tick_rem: u64,
    /// The keys the game's profile presses as it starts (autoinput.rs).
    autoinput: Option<rust_dos::autoinput::AutoInput>,
    /// The mappings at work on the ports as keyboard: the game's gamepad
    /// mapping on the first, else the shared keyboard layout
    /// (`PadMapping::keyboard`), and the action wheel while it is open.
    padmaps: [Option<rust_dos::padmap::PadMapper>; 2],
    /// The keyboard layout, without and with the right stick as the mouse.
    keyboard_pads: [rust_dos::padmap::PadMapping; 2],
    wheel_view: Option<rust_dos::padmap::WheelView>,
    /// The on-screen keyboard, which the first port's Select and R held
    /// open (`pad_keyboard_hold`), and whether a touch or a click on it
    /// holds a key.
    osk: Osk,
    osk_click: bool,
    /// The pointer pressed at the last frame: only a touch or a click
    /// that starts on a key of the on-screen keyboard presses it.
    touched: bool,
    frames: u64,
    cursor_visible: bool,
    /// Whether the settings window was open in the last frame.
    window_was_open: bool,
    /// Keys the machine has down, by the frontend's key code.
    held: HashMap<u32, (u8, bool)>,
    /// The devices in the gamepad ports, and their buttons last frame.
    pub ports: [u32; 2],
    pads: [u16; 2],
    auto_pad: AutoPad,
    /// The first pad's buttons held since it moved the settings window or
    /// the on-screen keyboard: the B that closed it isn't one for the game.
    window_buttons: u16,
    mouse_buttons: u8,
    touch: Touch,
    /// Whether it is a finger or the mouse that plays.
    hand: Hand,
    /// The fingers on the touchscreen in the last frame, those outside
    /// the picture included, where the frontend counts them.
    fingers: i16,
    pointer_down: bool,
    exit_sent: bool,
    /// The game waits for the almanac, or for the player's word on it.
    pub(crate) lookup: Option<Lookup>,
    /// The frame at which the window opened with a question of its own.
    asked_at: u64,
}

/// A directory the frontend names, if it does.
fn directory(cb: &Callbacks, cmd: u32) -> Option<PathBuf> {
    let mut dir: *const std::ffi::c_char = std::ptr::null();
    // SAFETY: the directory calls take a `const char **`.
    let ok = unsafe { cb.env(cmd, &mut dir as *mut _ as *mut std::ffi::c_void) };
    (ok && !dir.is_null()).then(|| {
        let dir = unsafe { std::ffi::CStr::from_ptr(dir) };
        PathBuf::from(dir.to_string_lossy().into_owned())
    })
}

impl Core {
    /// The machine set up for `content` (None: the prompt), with the core
    /// options `options`, the disk `initial_image` of a list in its drive.
    /// With `asks`, its game may be looked up in the almanac.
    pub fn new(
        content: Option<PathBuf>,
        cb: &Callbacks,
        options: Values,
        initial_image: Option<(usize, PathBuf)>,
        asks: bool,
    ) -> Result<Box<Core>, String> {
        let fallback = content.as_deref().and_then(Path::parent).map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let system = directory(cb, RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY);
        // What paths in the configurations can start with. RetroArch says
        // nothing of the second while it isn't set in its settings.
        let roms = directory(cb, RETRO_ENVIRONMENT_GET_FILE_BROWSER_START_DIRECTORY);
        frontend_dirs::set(frontend_dirs::SYSTEM, system.clone());
        frontend_dirs::set(frontend_dirs::ROMS, roms);
        let own_folder = system.is_some();
        let system = system.unwrap_or_else(|| fallback.clone());
        let save = directory(cb, RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY).unwrap_or_else(|| system.clone());
        let dirs = Dirs::new(system, save);
        // The AWE32's ROM, as frontends keep BIOS files.
        rust_dos::awe32::rom::add_search_dir(dirs.sys.clone());
        rust_dos::awe32::rom::add_search_dir(dirs.system.clone());
        // The Sound Canvas's, in a sc55-roms (or DOSBox's soundcanvas-roms)
        // folder of either.
        rust_dos::sc55::rom::add_search_dir(dirs.sys.clone());
        rust_dos::sc55::rom::add_search_dir(dirs.system.clone());
        // The MT-32's, in a mt32-roms folder of either.
        rust_dos::mt32::add_search_dir(dirs.sys.clone());
        rust_dos::mt32::add_search_dir(dirs.system.clone());
        // The user's own Ultrasound software, in an ultrasnd folder.
        rust_dos::ultrasnd::add_search_dir(dirs.sys.clone());
        rust_dos::ultrasnd::add_search_dir(dirs.system.clone());
        if let Err(e) = fs::create_dir_all(dirs.drive_c()) {
            cb.log(RETRO_LOG_WARN, &format!("{}: {}", dirs.drive_c().display(), e));
        }
        let base = Base::load(&dirs);
        content::add_os_dirs(&dirs.system);
        // Without a system folder, the file is in the content's folder, so
        // it can be the game's. Some frontends give that folder themselves.
        let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        // Every folder is in a drive's root, so that says nothing.
        let games = content.is_some().then(|| real(&fallback)).filter(|games| games.parent().is_some());
        let beside_game = games.is_some_and(|games| real(&base.file).starts_with(games));
        if own_folder && beside_game {
            cb.log(RETRO_LOG_INFO, &format!("{}: in the game's folder, so its hostaccess, phonebook, print_command, open_with and mt32lib aren't used", base.file.display()));
        }
        let own_file = (own_folder && !beside_game).then_some(base.file.as_path());
        let own_base = own_file.is_some();
        rust_dos::config::set_host_code(own_file, content::home().as_deref());
        let shaders = dirs.data.join(rust_dos::render::SHADERS_FOLDER);
        let refusal = RefusalNote::open(&dirs.data);
        // Nor does the machine answer for the player (almanac.rs).
        let own = [base.file.clone(), dirs.data.join("asked"), RefusalNote::file(&dirs.data)];
        rust_dos::own_files::protect(&own, &[dirs.games()], &[shaders]);
        let plan = content::plan(content.as_deref(), &dirs, options.boot(), options.boot_os())?;
        let (mut settings, mut warnings) =
            content::settings(&base, &options, plan.overlay.as_ref())?;
        let conf = (&base, own_base);
        let start =
            Start::of(&plan, content.as_deref(), conf, &options, &settings, &dirs, asks);
        if let Some(note) = &start.kept {
            settings = content::frontend_settings(note.over(&settings));
        }
        let home = content::home();
        let (memory, opengl) = match &plan.profile {
            Some(p) => {
                let prepared =
                    rust_dos::games::prepare(&p.id, &settings, &p.text, &p.dir, home.as_deref())?;
                let opengl = wants_opengl(&settings) || wants_opengl(&prepared.settings);
                (prepared.settings.memory(), opengl)
            }
            None => (settings.memory(), wants_opengl(&settings)),
        };

        let mut cpu = Cpu::with_memory(plan.c_root.clone(), memory.mb);
        // No window to ask in (`glide_box`).
        cpu.bus.glide.tell = rust_dos::voodoo::overlay::Tell::Notice;
        let log = *cb;
        cpu.bus.log_hook = Some(Box::new(move |line: &str| {
            let level = if line.contains("Warning") {
                RETRO_LOG_WARN
            } else if line.starts_with("[SPEED]") {
                // What a report of a game that runs badly needs.
                RETRO_LOG_INFO
            } else {
                RETRO_LOG_DEBUG
            };
            log.log(level, line);
        }));
        memory.tell(&mut cpu.bus);
        // The sources' last seconds, which the settings window's Mixer
        // page plays over again while the game waits.
        cpu.bus.mixer.keep_history(true);
        // Printouts go in the core's folder in the save directory.
        cpu.bus.printer_dir = Some(dirs.data.join("printouts"));
        warnings.extend(hardware::configure(&mut cpu, &settings, Layout::us()));
        // The prompt's history, beside the printouts.
        cpu.shell_history.set_home(Some(dirs.data.join("shell_history.txt")));
        rust_dos::cmdline::configure(&mut cpu, &settings.shell);

        // rust-dos.conf's drives, those of the configuration beside the
        // content, then the content's own.
        let content_c = plan.c_root != dirs.drive_c() || plan.mounts.iter().any(|s| s.drive == DRIVE_C);
        let config = base.config();
        if config.empty_c && !content_c {
            cpu.bus.shell_unmount(DRIVE_C)?;
        }
        let mounts: Vec<(MountSpec, bool)> = config
            .drives
            .into_iter()
            .filter(|s| !(s.drive == DRIVE_C && content_c))
            .map(|s| {
                let replace = s.drive == DRIVE_C;
                (s, replace)
            })
            .collect();
        let own = plan.overlay.iter().flat_map(content::overlay_drives);
        let own: Vec<MountSpec> = own.chain(plan.mounts.iter().cloned()).collect();
        let theirs = mounts.len();
        let mounts = mounts.into_iter().chain(own.iter().cloned().map(|s| (s, true)));
        // A drive that can't be set up stops the start, as the program's
        // does: a game would otherwise run without its CD and end at once.
        for (at, (spec, replace)) in mounts.enumerate() {
            let _off = (at >= theirs).then(|| rust_dos::games::off_other_shares(&own, &[]));
            // rust-dos.conf can have the content's image too, on the letter
            // that the player gave it.
            if at >= theirs {
                rust_dos::games::make_way(&mut cpu, &spec, &own[..at - theirs]);
            }
            if let Err(e) = cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts.clone(), replace) {
                let key = rust_dos::disk::drive_key(spec.drive);
                let path = spec.path.display();
                return Err(format!("Drive {}: can't be set up from {}: {}", key, path, e));
            }
        }
        cpu.bus.config_dir = Some(base.dir().to_path_buf());
        for note in &plan.notes {
            cpu.bus.log_string(&format!("[CONFIG] {}", note));
        }
        for warning in &warnings {
            cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
        }
        cpu.bus.set_cycles_per_ms(settings.cycles.initial_cycles());

        let saved_drives = host::mounted_drives(&cpu);
        options::machine_changed(&settings, &options);
        let blank = Frame::new(video::SCREEN_WIDTH, video::SCREEN_HEIGHT);
        let speed = GameSpeed::new(Front::Libretro, Some(&dirs.data));
        let mut core = Box::new(Core {
            ui: ConfigUi::for_frontend(LIBRETRO),
            m: Machine {
                pacer: Pacer::for_settings(&settings, Instant::now()),
                hardware: Hardware::of(&settings),
                saved: settings.clone(),
                settings,
                cpu,
                dirs,
                base,
                own_base,
                options,
                overlay: plan.overlay.clone(),
                profile: plan.profile.clone(),
                game: None,
                choose: None,
                confirm_launch: None,
                saved_drives,
                notices: Vec::new(),
                memory_hint: None,
                file_hint: None,
                program_closed: false,
                kept: None,
                kept_pad: None,
                game_touch: Default::default(),
                names_program: start.possible,
                consent_said: None,
                almanac_said: None,
            },
            content,
            disk: DiskControl { drive: plan.disk_drive, ..DiskControl::default() },
            memmap: Published::default(),
            opengl,
            refusal,
            state_size: 0,
            stats: Stats::new(),
            last_frame: None,
            lag: FrontendLag::default(),
            speed,
            jumped: false,
            raced: false,
            frontend: Duration::ZERO,
            picture: blank.clone(),
            screen: blank,
            composition: Composition::default(),
            xrgb: Vec::new(),
            xrgb_shown: None,
            xrgb_resend: FIRST_RESEND_FRAMES,
            can_dupe: None,
            shown: None,
            voodoo_gl_shown: false,
            toadforce_blank: false,
            geometry: None,
            max_size: MAX_SIZE,
            target_ticks: 0,
            tick_rem: 0,
            autoinput: None,
            padmaps: [None, None],
            keyboard_pads: [false, true].map(rust_dos::padmap::PadMapping::keyboard),
            wheel_view: None,
            osk: Osk::default(),
            osk_click: false,
            touched: false,
            frames: 0,
            cursor_visible: true,
            window_was_open: false,
            held: HashMap::new(),
            ports: [DEVICE_DEFAULT; 2],
            pads: [0; 2],
            auto_pad: AutoPad::default(),
            window_buttons: 0,
            mouse_buttons: 0,
            touch: Touch::default(),
            hand: Hand::default(),
            fingers: 0,
            pointer_down: false,
            exit_sent: false,
            lookup: start.lookup,
            asked_at: 0,
        });
        if core.lookup.as_ref().is_some_and(Lookup::is_skippable) {
            core.m.notices.push(almanac::WAITS.to_string());
        }
        if let Some(note) = start.kept {
            core.m.play_kept(note);
        }
        // What is mounted there now, before anything moves it.
        core.disk_drive();
        core.boot(&plan);
        if let Some((index, path)) = initial_image {
            core.put_back(index, &path);
        }
        Ok(core)
    }

    /// Start DOS: the shell, the box with what the machine has, then
    /// rust-dos.conf's `[autoexec]`, C:\AUTOEXEC.BAT and what the content
    /// asks for.
    fn boot(&mut self, plan: &content::Plan) {
        let m = &mut self.m;
        let content = match &self.content {
            Some(path) => path.file_name().map_or(path.display().to_string(), |n| n.to_string_lossy().into_owned()),
            None => "none".to_string(),
        };
        let mut notes = vec![("Content: ".to_string(), content)];
        if fs::is_file(&m.base.file) {
            notes.push(("Config file: ".to_string(), rust_dos::mount::display_host_path(&m.base.file)));
        }
        notes.extend(rust_dos::boot::drive_c_note(&m.cpu.bus.disk));
        // A reboot runs the commands again, the game a profile starts not.
        let mut commands = vec![
            match m.own_base {
                true => StartupItem::HostLines(m.base.config().autoexec.clone()),
                false => StartupItem::Lines(m.base.config().autoexec.clone()),
            },
            StartupItem::BatchFile("C:\\AUTOEXEC.BAT".to_string()),
        ];
        if plan.profile.is_none() {
            let mut lines = plan.commands.clone();
            if let Some(name) = &plan.program {
                let disk = &m.cpu.bus.disk;
                let drive = rust_dos::disk::DRIVE_C;
                lines.extend(rust_dos::launch::program_commands(disk, drive, name));
            }
            commands.push(StartupItem::Lines(lines));
        }
        m.cpu.startup = Startup {
            notes,
            update: None,
            commands,
            settings_key: Some("Ctrl+F12 or L3+R3".to_string()),
            ..Default::default()
        };
        m.cpu.start_dos();
        if let Some(overlay) = &plan.overlay {
            m.show_metadata(&overlay.file, m.settings.known_good_notice);
        }
        if let Some(profile) = &plan.profile {
            // One with launch configurations offers them first.
            if rust_dos::games::launch_choices(&profile.dir, &profile.text).is_some() {
                m.choose = Some(profile.id.clone());
                // The frontend can load a state of the game before that.
                let home = content::home();
                let (base, dir) = (&m.settings, &profile.dir);
                let id = &profile.id;
                let prepared =
                    rust_dos::games::prepare(id, base, &profile.text, dir, home.as_deref());
                if let Ok(mut prepared) = prepared {
                    rust_dos::games::set_saves_overlays(&mut prepared, id, &m.dirs.saves());
                    m.cpu.bus.disk.guard.give_drives(&prepared.drives);
                    m.cpu.bus.disk.guard.give_drives(&prepared.boots);
                }
            } else if let Err(e) = m.start_game(&profile.id, &profile.text, &profile.dir) {
                m.warn(&e);
                m.notices.push(e);
            }
        }
        self.target_ticks = m.cpu.bus.clock.now_ticks();
    }

    /// Run one frame: the input, a sixtieth of a second of emulated time,
    /// then the sound and the picture for the frontend. Or nothing, if it
    /// is true: the machine is to be set up again first, with settings that
    /// its game just got.
    pub fn run_frame(&mut self, cb: &Callbacks) -> bool {
        let frame_start = Instant::now();
        // Only a range goes by how late the machine is (`set_frontend_lag`).
        // Working that out costs a slow device time in each frame.
        if matches!(self.m.settings.cycles, CpuSpeed::Range(_)) {
            self.tell_lateness(cb, frame_start);
        } else if crate::watches_sound_buffer() {
            crate::watch_sound_buffer(cb, false);
            self.lag = FrontendLag::default();
            self.m.pacer.set_frontend_lag(None, Duration::ZERO, Duration::ZERO);
        }
        if let Some((start, times)) = self.last_frame {
            self.stats.record(&self.m.cpu.bus, FrameTimes { wall: frame_start - start, ..times });
        }
        if options::updated(cb.env) {
            let values = options::read(cb.env);
            if values != self.m.options {
                self.m.options_changed(values);
                // The player can turn lookups off there while a game waits.
                if !self.m.settings.almanac.is_on() {
                    self.drop_lookup();
                }
            }
        }
        self.poll_input(cb);
        if self.step_lookup() {
            return true;
        }

        // Emulated time is counted in instructions (see timer.rs); each
        // frame runs to the next sixtieth of a second. The machine waits
        // while the settings window is open, but for its Mixer page, and
        // while its game is looked up.
        let waiting = self.ui.pauses_machine() || self.lookup.is_some();
        let fast = !waiting && !self.ui.is_open() && self.autoinput_step();
        let m = &mut self.m;
        m.cpu.bus.apply_freezes();
        m.cpu.bus.set_fps_cap(m.settings.fps_cap);
        let batch_end = if m.cpu.bus.exit_requested || waiting {
            self.target_ticks = m.cpu.bus.clock.now_ticks();
            self.tick_rem = 0;
            m.cpu.bus.clock.icount
        } else {
            // Through the waits of the game's keys, several frames' time.
            self.tick_rem += PIT_HZ * if fast { AUTOINPUT_FAST_FRAMES } else { 1 };
            self.target_ticks += self.tick_rem / FPS as u64;
            self.tick_rem %= FPS as u64;
            let end = m.cpu.bus.clock.icount_at(self.target_ticks);
            m.cpu.bus.past_blanking(end)
        };
        m.cpu.bus.start_batch(batch_end);
        let clock = &m.cpu.bus.clock;
        let (icount, stalled, idle) = (clock.icount, clock.stalled, clock.idle);
        // The instructions the dynamic recompiler's code runs, of all.
        let translated = m.cpu.dynrec.counts().executed;
        let batch_start = Instant::now();
        exec::run_batch(&mut m.cpu, &mut NoHook, false);
        let exec_time = batch_start.elapsed();
        let translated = m.cpu.dynrec.counts().executed.saturating_sub(translated);
        let clock = &m.cpu.bus.clock;
        let halted = clock.idle - idle;
        let executed = clock.icount - icount - halted - (clock.stalled - stalled);

        self.after_batch(cb);
        // Two drives read between the frontend's looks both count.
        if self.disk.used != self.m.cpu.bus.last_disc_drive {
            self.follow_disks();
        }

        // The sound of the frame; while the machine waits, silence for the
        // frontend to go on at its pace, or on the settings window's Mixer
        // page the sources' last seconds played over again.
        let m = &mut self.m;
        m.cpu.bus.mixer.set_play_preview(self.ui.previews_mixer());
        let mut samples = audio::pump_audio(&mut m.cpu.bus, waiting);
        let frames = (rust_dos::opl::RATE as f64 / FPS) as usize;
        if waiting || fast {
            let preview = if waiting { m.cpu.bus.mixer.preview(frames) } else { None };
            samples = preview.unwrap_or_else(|| vec![0; frames * 2]);
        }
        if m.cpu.bus.mixer.muted {
            samples.fill(0);
        }
        let audio_start = Instant::now();
        cb.audio(&samples);
        let audio_wait = audio_start.elapsed();
        self.frontend = audio_wait;

        m.cpu.bus.flush_log();
        let render_start = Instant::now();
        self.render(cb);
        let render = render_start.elapsed();
        let m = &mut self.m;
        self.memmap.refresh(&mut m.cpu.bus, cb.env);
        m.notices.extend(m.cpu.bus.printer_notices());
        // What the machine was kept from on this computer.
        for (refused, shown) in m.cpu.bus.net.take_refused() {
            m.cpu.bus.log_string(&format!("[NET] {refused}"));
            m.notices.extend(shown.then_some(refused));
        }
        // The machine's notices, such as the built-in Windows starting on
        // demand, as the program's OSD shows them.
        let (sound, wanted) = (&mut m.hardware.sound, &m.settings.sound);
        let machine = rust_dos::sound::take_notices(&mut m.cpu, sound, wanted);
        // Sentences: a long message is shown in parts (`message_parts`).
        m.notices.extend(
            machine
                .into_iter()
                .map(|(title, detail)| format!("{title}. {detail}")),
        );
        // A program lacks memory: once for each time the hint shows.
        // Or it uses more than there is, which is told once a session.
        let hint = rust_dos::win32::memory_hint::shown(&m.cpu);
        let paging = rust_dos::win32::memory_hint::take_paging(&mut m.cpu);
        if let Some(hint) = hint.filter(|_| m.memory_hint.is_none()).or(paging) {
            let (problem, answer) = (hint.problem(), hint.answer());
            let place = m.memory_place(hint.next.is_none());
            m.notices.push(format!("{problem}. {answer} in {place}, then restart the game"));
        }
        m.memory_hint = hint;
        // And while its error box is open after it couldn't write a file,
        // or once it has ended.
        let file = rust_dos::file_trouble::shown(&m.cpu).map(str::to_string);
        let news = file.clone().filter(|_| m.file_hint != file);
        m.file_hint = file;
        for hint in [news, m.cpu.bus.file_trouble.ended.take()].into_iter().flatten() {
            m.notices.push(hint.replace('\n', ". "));
        }
        m.cpu.bus.disk.close_idle_files();
        let plays = m.game.as_ref().map(|game| game.id.as_str());
        let now = Instant::now();
        let bus = &mut m.cpu.bus;
        let told = self.speed.frame(plays, &m.settings, &m.hardware, &mut m.pacer, bus, now);
        m.notices.extend(told.map(|(title, text)| format!("{title}. {text}")));
        for notice in m.notices.drain(..) {
            cb.message(&notice);
        }

        // The frontend's waits are neither the machine's work nor time
        // taken from it: the frame's work is what's left.
        let busy = frame_start.elapsed().saturating_sub(self.frontend);
        let overhead = busy.saturating_sub(exec_time);
        if let Some(cycles) = m.pacer.end_cpu_frame(&mut m.cpu, executed, exec_time, overhead) {
            let before = m.cpu.bus.clock.cycles_per_ms();
            m.cpu.bus.set_cycles_per_ms(cycles);
            // What the frontend still had to catch up says nothing of the
            // new speed. A load's follows the host by small steps.
            if cycles.abs_diff(before) > before / 20 {
                self.lag.forget();
            }
        }
        let render = render.saturating_sub(self.frontend - audio_wait);
        let code = m.cpu.dynrec.counts();
        let times = FrameTimes {
            wall: busy,
            busy,
            render,
            executed,
            translated,
            halted,
            blocks: code.live_blocks,
            code_bytes: code.code_bytes,
        };
        self.last_frame = Some((frame_start, times));
        false
    }

    /// Before a frame that starts at `frame_start`: how late the frames
    /// before it left the machine.
    fn tell_lateness(&mut self, cb: &Callbacks, frame_start: Instant) {
        if !crate::watches_sound_buffer() {
            crate::watch_sound_buffer(cb, true);
        }
        // A machine that waits, or runs through a game's own keys, isn't
        // late, whatever the buffer says. Nor is one that a state was
        // loaded into: with run-ahead, that is before each frame, and only
        // the estimate holds the speed.
        let jumped = std::mem::take(&mut self.jumped);
        let waits = self.ui.pauses_machine() || self.autoinput.is_some();
        let pace = crate::pace(cb);
        let runs = !jumped && !waits && !pace.holds;
        // The display is the same after a fast forward or slow motion.
        if !pace.holds && !pace.races {
            self.lag.shown_at(pace.display);
        }
        let fill = crate::sound_fill().filter(|_| runs);
        // Nor does it run any slower while it waits for the host's disk.
        let blocked = self.m.pacer.take_blocked();
        let late = self.last_frame.and_then(|(start, times)| {
            let since = (frame_start - start).saturating_sub(blocked);
            self.lag.frame(since, times.wall.saturating_sub(blocked), fill)
        });
        if std::mem::replace(&mut self.raced, pace.races) {
            self.lag.raced();
        }
        self.m.pacer.set_frontend_lag(late, self.lag.owes(), self.lag.lost());
    }

    /// The content is closed or starts again: keep the speed held in its
    /// game.
    pub fn keep_speed(&mut self) {
        self.speed.end(&self.m.pacer, &mut self.m.cpu.bus);
    }

    /// Press the game's next key, once its program has started: whether
    /// the machine may run fast through a wait.
    fn autoinput_step(&mut self) -> bool {
        let m = &mut self.m;
        if self.autoinput.is_none()
            && let Some(started) = m.game.as_mut().and_then(|g| g.take_input(&m.cpu))
        {
            self.autoinput = Some(started);
        }
        let Some(input) = &mut self.autoinput else { return false };
        match input.step(&mut m.cpu) {
            rust_dos::autoinput::Status::Done => {
                self.autoinput = None;
                false
            }
            rust_dos::autoinput::Status::Busy { fast_forward } => fast_forward,
        }
    }

    /// What the machine asked for while it ran: the settings window, a
    /// changed mixer, a game ended, changed hardware, and turning off.
    fn after_batch(&mut self, cb: &Callbacks) {
        // DOSCONFIG asks for the settings window.
        if std::mem::take(&mut self.m.cpu.bus.config_ui_requested) && !self.ui.is_open() {
            self.toggle_settings();
        }
        // WIN, or a setup typed at the prompt that installed programs and
        // has ended: the Games page shows them.
        let setup_list = self.m.settings.win32_setup_list;
        let open = self.ui.is_open();
        let request = rust_dos::win32::installed::take_request(&mut self.m.cpu, setup_list, open);
        // Only the desktop program remembers installs: with the setting
        // off (`Request::Remember`) there is nothing to do.
        if let Some(rust_dos::win32::installed::Request::Show(added)) = request {
            self.toggle_settings();
            self.ui.show_installed(&mut self.m, &added);
        }
        // MIXER changed the mixer: the settings have it, to show and save.
        let m = &mut self.m;
        if std::mem::take(&mut m.cpu.bus.mixer_changed) {
            m.settings.mixer = m.cpu.bus.mixer.settings();
            self.ui.sync_mixer(m.settings.mixer);
        }
        // Display Properties picked the Windows desktop's depth: the
        // settings have it, to show and save.
        if rust_dos::hardware::take_depth_pick(&mut m.cpu, &mut m.settings) {
            self.ui.sync_win32_depth(m.settings.win32_depth);
        }
        // CONFIG -SET asked for settings: they are applied as the window's
        // are, and the batch file waiting for them goes on.
        let requests = rust_dos::shell::take_settings(&mut m.cpu);
        if !requests.is_empty() {
            let dir = m.cpu.bus.config_dir.clone().unwrap_or_else(|| PathBuf::from("."));
            let home = rust_dos::hostdirs::home_dir();
            let (new, warnings) =
                rust_dos::config::with_entries(&m.settings, &requests, &dir, home.as_deref());
            for warning in warnings {
                m.warn(&format!("CONFIG -SET: {}", warning));
            }
            match rust_dos::config_ui::Host::apply(m, &new) {
                Ok(note) => m.notices.extend(note),
                Err(e) => m.warn(&format!("CONFIG -SET: {}", e)),
            }
        }
        // A launched game that has ended: the settings from before it come
        // back.
        if !self.ui.is_open()
            && let Some(ended) = m.game.take_if(|g| g.done(&m.cpu))
        {
            let name = ended.name.clone();
            if let Some(mut input) = self.autoinput.take() {
                input.stop(&mut m.cpu);
            }
            // After a tool of the game's, the ways to start it again.
            if ended.choose_after {
                m.choose = Some(ended.id.clone());
            }
            m.end_game(ended);
            m.notices.push(format!("{} has ended", name));
        }
        let confirm_launch = m.confirm_launch.take();
        // The ways to start a game come after its settings.
        let looks_up = self.lookup.is_some();
        let choose = m.choose.take_if(|_| !looks_up);
        // A game launched while a program runs: the window asks whether
        // to close it.
        if let Some(id) = confirm_launch {
            if !self.ui.is_open() {
                self.toggle_settings();
            }
            self.ui.confirm_game_launch(&id);
        }
        // A game launched with ways to start it: the window offers them.
        if let Some(id) = choose {
            if !self.ui.is_open() {
                self.toggle_settings();
            }
            if !self.ui.show_launch(&id, &self.m) {
                self.ui.close();
            }
        }
        let m = &mut self.m;
        if let Some(notice) = self.ui.take_notice() {
            m.notices.push(notice);
        }
        // Processor and sound changes wait for the running program to end.
        if !self.ui.is_open() && m.cpu.shell_idle() && m.hardware.differs(&m.settings) {
            let settings = m.settings.clone();
            for warning in m.hardware.apply(&mut m.cpu, &settings) {
                m.warn(&warning);
            }
        }
        // A MIDI module's ROMs, put in place while the window named their
        // folder.
        let open = self.ui.is_open();
        if std::mem::replace(&mut self.window_was_open, open) && !open {
            let sound = &mut m.hardware.sound;
            rust_dos::sound::look_for_module(&mut m.cpu, sound, &m.settings.sound);
        }
        if self.ui.is_open() {
            self.ui.poll(&mut self.m);
        }
        // EXIT at the prompt turns the machine off, and the frontend closes
        // the content.
        if self.m.cpu.bus.exit_requested && !self.exit_sent {
            self.exit_sent = true;
            // SAFETY: SHUTDOWN takes no data.
            unsafe { cb.env(RETRO_ENVIRONMENT_SHUTDOWN, std::ptr::null_mut()) };
        }
    }

    /// Render the video card's picture where it changed, put the cursors
    /// and the settings window on top, and hand it to the frontend.
    fn render(&mut self, cb: &Callbacks) {
        self.frames += 1;
        let show_pointer = self.touch_settings().direct != Some(Direct::Hidden) || self.ui.is_open();
        let bus = &mut self.m.cpu.bus;
        if self.frames.is_multiple_of(BLINK_FRAMES) {
            self.cursor_visible = !self.cursor_visible;
            // Blinking characters keep the cursor's time.
            bus.vga.set_blink(self.cursor_visible);
        }
        // The 3dfx card's picture from its memory, unless OpenGL draws it
        // and nothing is drawn over it that mixes with it.
        let voodoo_picture = !self.voodoo_gl_shown
            || self.ui.is_open()
            || self.ui.overlay_shown()
            || self.wheel_view.is_some()
            || self.osk.is_open()
            || self.m.settings.monochrome.phosphor().is_some();
        if let Some(v) = &mut bus.voodoo {
            v.set_software_picture(voodoo_picture);
        }
        // The frontend refused its OpenGL as the content was loaded, or
        // wasn't asked for it then, and the player chose a card or a
        // renderer since.
        if !crate::gl::granted() {
            let way_out = crate::gl::way_out();
            // `renderer=auto` tells the player of a refusal once, and not
            // again before OpenGL has drawn. That the content has to be
            // loaded again comes whenever it does.
            let refused = crate::gl::refused();
            let at_auto = !refused || !self.refusal.is_told();
            let (toadforce, voodoo) =
                (self.m.settings.toadforce_renderer(), self.m.settings.voodoo_renderer());
            no_opengl(bus, Card::ToadForce, toadforce, way_out, at_auto);
            no_opengl(bus, Card::Voodoo, voodoo, way_out, at_auto);
            if refused && at_auto && bus.cpu_draws_told.contains(&Some(true)) {
                self.refusal.set_told(true);
            }
        } else if self.refusal.is_told() && crate::gl::with_screen(|_| ()).is_some() {
            self.refusal.set_told(false);
        }
        // The GPU draws a ToadForce's triangles where the frontend has
        // OpenGL, and shows its picture from its own copy unless
        // something drawn over it mixes with it.
        let toadforce_renderer = self.m.settings.toadforce_renderer();
        let dir = Some(self.m.dirs.data.as_path());
        let scale = self.m.settings.toadforce_scale;
        crate::gl::with_screen(|s| s.cards.run_toadforce(bus, toadforce_renderer, scale, dir));
        let toadforce_memory = self.ui.is_open()
            || self.ui.overlay_shown()
            || self.wheel_view.is_some()
            || self.osk.is_open()
            || self.m.settings.monochrome.phosphor().is_some();
        let toadforce =
            crate::gl::with_screen(|s| s.cards.toadforce_picture(bus, !toadforce_memory)).flatten();
        // The CRTC picks up the Start Address the program flipped to at the
        // vertical retraces that passed.
        bus.sync_display();
        let voodoo_settings = self.m.settings.voodoo;
        let renderer = self.m.settings.voodoo_renderer();
        let dir = Some(self.m.dirs.data.as_path());
        // The frontend shares its context with no other thread.
        let game = self.content.as_deref().unwrap_or(Path::new("")).to_string_lossy();
        let voodoo_gl = crate::gl::with_screen(|s| {
            s.cards.compile_between(&game);
            s.cards.run_voodoo(bus, renderer, &voodoo_settings, dir)
        })
        .is_some_and(|run| run.shown);
        if !voodoo_gl
            && !voodoo_picture
            && let Some(v) = &mut bus.voodoo
        {
            v.set_software_picture(true);
            bus.sync_display();
        }
        self.voodoo_gl_shown = voodoo_gl;
        let (width, height) = video::frame_size(bus);
        let resized = self.picture.resize(width, height);
        if resized {
            bus.vga.request_repaint();
        }
        let height = height as usize;
        let changed = if toadforce.is_some() {
            // Card memory isn't drawn, and what the card drew stays
            // marked for the frame that is. The machine's picture is one
            // colour meanwhile, so that the cursors and messages drawn
            // over it are all that differs from it: those are what is
            // drawn over the GPU's picture. No cursor has the colour.
            if resized || !std::mem::replace(&mut self.toadforce_blank, true) {
                self.picture.fill([1, 2, 3, 0]);
                0..height
            } else {
                0..0
            }
        } else {
            if std::mem::take(&mut self.toadforce_blank) {
                bus.vga.request_repaint();
            }
            if bus.vga.dirty {
                let rows = video::render_screen_rows(&mut self.picture, bus);
                bus.vga.clear_dirty();
                rows
            } else {
                0..0
            }
        };
        // Only the rows that changed, or have or had something drawn over
        // them, are composed and handed over again. A card's picture that
        // the GPU has is laid under all of `screen`.
        let on_gpu = voodoo_gl || toadforce.is_some();
        let film = bus.sync_film().is_some() && !on_gpu;
        let covered = on_gpu
            || film
            || self.ui.is_open()
            || self.ui.overlay_shown()
            || self.wheel_view.is_some()
            || self.osk.is_open();
        let over = if covered {
            0..height
        } else {
            video::overlay::cursor_rows(&self.picture, bus, self.cursor_visible)
        };
        let mono = self.m.settings.monochrome;
        let rows = self.composition.restore(&mut self.screen, &self.picture, changed, over, mono);
        // (The picture is all there at half the size only where nothing
        // goes over it.)
        self.screen.doubled &= !covered && !video::overlay::draws_cursors(bus);
        if film {
            video::film::draw(&mut self.screen, bus);
        }
        video::overlay::draw_cursors_with_pointer(
            &mut self.screen,
            bus,
            self.cursor_visible,
            show_pointer,
        );
        video::mono::apply_rows(&mut self.screen, mono, rows.clone());
        if self.ui.is_open() {
            self.ui.set_mixer_status(bus.mixer.muted, bus.mixer.take_peaks());
        }
        if self.ui.is_open() || self.ui.overlay_shown() {
            self.ui.set_stats(self.stats.view());
        }
        // The frontend shows the picture with its selected display ratio.
        let (w, h) = (self.screen.width.max(1) as f64, self.screen.height.max(1) as f64);
        let tall = self.m.settings.aspect.dimensions().map_or(1.0, |(rw, rh)| w * rh as f64 / (rw as f64 * h));
        self.ui.set_display((1.0, tall), false);
        // The frontend's scale is unknown here: auto leaves the size as it
        // is, and ui_scale sets it.
        let size = (self.screen.width as usize, self.screen.height as usize);
        self.ui.set_zoom(rust_dos::config_ui::zoom(size, (1.0, 1.0), self.m.settings.ui_scale));
        self.ui.draw(&mut self.screen);
        self.ui.draw_overlay(&mut self.screen);
        if let Some(view) = &self.wheel_view {
            rust_dos::config_ui::zoomed(&mut self.screen, self.ui.zoom(), |screen| {
                rust_dos::config_ui::wheel::draw(screen, view)
            });
        }
        self.osk.draw(&mut self.screen, self.ui.zoom());

        // With the frontend's OpenGL, the picture is drawn into its
        // framebuffer; before it made a context, the last one stays.
        if crate::gl::granted() {
            let base = on_gpu.then_some(&self.picture);
            let presented =
                crate::gl::with_screen(|s| s.present(&self.screen, rows, base, toadforce.as_ref()));
            let Some((w, h)) = presented else {
                cb.video_dupe(self.screen.width, self.screen.height);
                return;
            };
            self.shown = Some((w, h));
            self.set_geometry(cb);
            let video_start = Instant::now();
            cb.video_hw(w, h);
            self.frontend += video_start.elapsed();
            return;
        }
        let width = self.screen.width as usize;
        let size = width * height;
        let rows = if self.xrgb.len() == size { rows } else { 0..height };
        self.xrgb.resize(size, 0);
        let band = rows.start * width..rows.end * width;
        let pixels = &self.screen.rgba.as_chunks::<4>().0[band.clone()];
        // The rows under a cursor or a message are composed every frame,
        // most often with the pixels they had.
        let mut same = true;
        for (out, &[r, g, b, _]) in self.xrgb[band].iter_mut().zip(pixels) {
            let pixel = u32::from_be_bytes([0, r, g, b]);
            same &= *out == pixel;
            *out = pixel;
        }
        self.shown = None;
        let told = self.set_geometry(cb);
        let (w, h) = (self.screen.width, self.screen.height);
        // A frame the frontend doesn't show, as run-ahead's, leaves the
        // one before it on the screen, though this one's pixels count as
        // handed over here.
        let shows = cb.shows_video();
        if !same || told || !shows {
            self.xrgb_shown = None;
        }
        let still = self.xrgb_shown.is_some_and(|at| self.frames - at < self.xrgb_resend);
        let video_start = Instant::now();
        if still && *self.can_dupe.get_or_insert_with(|| cb.can_dupe()) {
            cb.video_dupe(w, h);
        } else {
            cb.video(&self.xrgb, w, h);
            self.xrgb_resend = match self.xrgb_shown {
                Some(_) => (self.xrgb_resend * 2).min(RESEND_FRAMES),
                None => FIRST_RESEND_FRAMES,
            };
            self.xrgb_shown = shows.then_some(self.frames);
        }
        self.frontend += video_start.elapsed();
    }

    /// The frontend draws with OpenGL for the core (`gl.rs`): the largest
    /// picture is the 3D card's at its OpenGL scale. A ToadForce can have
    /// a 3dfx card beside it, and either's picture may be the larger. A
    /// larger mode's comes with a new size (`set_geometry`).
    pub fn hardware_rendering(&mut self) {
        let settings = &self.m.settings;
        let mut scale = settings.voodoo.scale;
        if settings.machine.is_toadforce() {
            scale = scale.max(settings.toadforce_scale);
        }
        self.max_size = (MAX_SIZE.0.max(800 * scale), MAX_SIZE.1.max(600 * scale));
    }

    /// Tell the frontend the picture's size and shape when they change:
    /// whether they did.
    fn set_geometry(&mut self, cb: &Callbacks) -> bool {
        let geometry = self.geometry_now();
        if self.geometry == Some(geometry) {
            return false;
        }
        self.geometry = Some(geometry);
        if geometry.base_width > self.max_size.0 || geometry.base_height > self.max_size.1 {
            // The frontend may make its video driver again for the larger
            // picture, and take its context away within this call, while
            // the machine is busy and `context_destroy` can't reach it. The
            // pixels of a ToadForce or a 3dfx card that only the GPU has
            // are read back into card memory before that, and the next
            // frame links the card to the renderer of the context there
            // is then.
            CardsGl::unlink(&mut self.m.cpu.bus);
            self.max_size = (self.max_size.0.max(geometry.base_width), self.max_size.1.max(geometry.base_height));
            let geometry = self.geometry_now();
            let mut av = retro_system_av_info {
                geometry,
                timing: retro_system_timing { fps: FPS, sample_rate: rust_dos::opl::RATE as f64 },
            };
            // SAFETY: SET_SYSTEM_AV_INFO takes a retro_system_av_info.
            unsafe { cb.env(crate::ffi::RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, &mut av as *mut _ as *mut std::ffi::c_void) };
            return true;
        }
        let mut geometry = geometry;
        // SAFETY: SET_GEOMETRY takes a retro_game_geometry.
        unsafe { cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, &mut geometry as *mut _ as *mut std::ffi::c_void) };
        true
    }

    /// The picture's size and shape now: the selected target ratio, or
    /// square pixels when no fixed ratio is selected.
    pub fn geometry_now(&self) -> retro_game_geometry {
        let (w, h) = self.shown.unwrap_or((self.screen.width, self.screen.height));
        let (w, h) = (w.max(1), h.max(1));
        let aspect_ratio = self.m.settings.aspect.ratio(w as f32 / h as f32);
        retro_game_geometry { base_width: w, base_height: h, max_width: self.max_size.0, max_height: self.max_size.1, aspect_ratio }
    }

    /// Emulated time goes on from where it is: after a state was loaded.
    pub fn rebase(&mut self) {
        self.target_ticks = self.m.cpu.bus.clock.now_ticks();
        self.tick_rem = 0;
        self.jumped = true;
        self.m.pacer.rebase(&mut self.m.cpu.bus, Instant::now());
        self.m.cpu.bus.vga.request_repaint();
        self.memmap.forget();
        self.match_held_keys();
    }

    // ------------------------------------------------------------------
    // The settings window
    // ------------------------------------------------------------------

    /// Open or close the settings window (Ctrl+F12, DOSCONFIG, L3+R3).
    pub fn toggle_settings(&mut self) {
        if self.ui.is_open() {
            self.ui.close();
        } else {
            // The keys held stay held for nobody.
            self.release_input();
            let current = self.m.settings.clone();
            let file = self.m.config_path();
            self.ui.open(&current, Some(file), &self.m);
            // The Start Menu is read when the Games page shows.
            self.ui.read_installed(&mut self.m);
        }
    }

    /// Open the settings window for a question of the core's own.
    pub(crate) fn open_question(&mut self) {
        if !self.ui.is_open() {
            self.toggle_settings();
        }
        self.asked_at = self.frames;
        // A click or a touch that began before the question is no answer.
        self.pointer_down = true;
    }

    /// Show the running game's manuals (Ctrl+Shift+M), or hide them.
    pub fn toggle_manuals(&mut self) {
        if self.ui.is_open() {
            self.ui.close();
            return;
        }
        self.toggle_settings();
        if let Err(e) = self.ui.show_manuals(&self.m) {
            self.ui.close();
            self.m.notices.push(e);
        }
    }

    /// Put the next disk in the drives mounted from lists of them.
    pub fn swap_images(&mut self) {
        let messages = self.m.cpu.bus.swap_images();
        if messages.is_empty() {
            self.m.notices.push("No drive has more than one disk".to_string());
        }
        self.m.notices.extend(messages);
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

    fn poll_input(&mut self, cb: &Callbacks) {
        cb.input_poll();
        let mut events = crate::take_keys();
        // What started the content in the frontend's menu can still be
        // held, and answers nothing.
        let asks = self.ui.asks_consent() || self.ui.asks_almanac_settings();
        if self.lookup.is_some() && asks && self.frames < self.asked_at + HELD_FRAMES {
            events.clear();
        }
        if self.lookup.as_ref().is_some_and(Lookup::is_skippable) {
            return self.skip_lookup(cb, &events);
        }
        for event in events {
            self.key(event);
        }
        self.pads(cb);
        self.mouse(cb);
    }

    /// What is down, for the machine that takes this one's place: what
    /// answered a question isn't for the game, until it is let go
    /// (`keep_held`).
    pub fn held(&self) -> Held {
        Held {
            pads: self.pads,
            mouse: self.mouse_buttons,
            touched: self.touched,
            fingers: self.fingers,
        }
    }

    pub fn keep_held(&mut self, held: Held) {
        self.pads = held.pads;
        self.window_buttons = held.pads[0];
        self.mouse_buttons = held.mouse;
        self.touched = held.touched;
        self.fingers = held.fingers;
    }

    /// Another machine takes this one's place, and is set up while this one
    /// is still there. It needs what one machine at a time has: the saves
    /// of the game (`games::SavesLock`), and the network's ports, where the
    /// game hosts a LAN or the modem takes calls. The network's thread has
    /// let go of them once it is dropped.
    pub fn make_way(&mut self) {
        drop(std::mem::take(&mut self.m.cpu.bus.net));
        if let Some(game) = &mut self.m.game {
            game.saves_lock = None;
        }
    }

    /// Any key or button, a click or a touch ends the wait for the almanac.
    /// The game sees none of them, nor a button until it is let go.
    fn skip_lookup(&mut self, cb: &Callbacks, events: &[KeyEvent]) {
        let (before, now) = (self.held(), Held::now(cb));
        self.keep_held(now);
        let pressed = self.frames > 0 && now.pressed_since(before);
        let typed = self.frames >= HELD_FRAMES && events.iter().any(|e| e.down);
        if (pressed || typed)
            && let Some(lookup) = &mut self.lookup
        {
            lookup.skip();
        }
    }

    /// A key went down or up on the frontend's keyboard.
    pub fn key(&mut self, e: KeyEvent) {
        // Whoever takes the key, a button that comes with it isn't the
        // gamepad's: the Enter that starts a game in the settings window
        // would be one more in the game. (A key held repeats: only the first
        // is a press.)
        if e.down && !self.held.contains_key(&e.keycode) && keys::pc_scan(e.keycode).is_some() {
            self.auto_pad.key_down();
        }
        // The gamepad mapping's editor takes the PC's keys a button
        // presses as they are pressed, Enter and Esc ending it, before
        // the core's own keys: Ctrl+F4 is a key a button can press, not
        // a disk swap, as in the program.
        if self.ui.capturing_pad_keys() {
            if e.down
                && let Some((scan, extended)) = keys::pc_scan(e.keycode)
            {
                self.ui.pad_key_pressed(scan, extended);
            }
            return;
        }
        let ctrl = e.modifiers & RETROKMOD_CTRL != 0;
        let shift = e.modifiers & RETROKMOD_SHIFT != 0;
        if e.down && ctrl && e.keycode == key::F12 {
            if shift {
                if let Some(message) = self.ui.overlay_key() {
                    self.m.notices.push(message.to_string());
                }
            } else {
                self.toggle_settings();
            }
            return;
        }
        if e.down && ctrl && e.keycode == key::F4 {
            self.swap_images();
            return;
        }
        // Ctrl+Shift+M: the running game's manuals, over the picture.
        if e.down && ctrl && shift && e.keycode == key::M {
            self.toggle_manuals();
            return;
        }
        if self.ui.is_open() {
            let character = char::from_u32(e.character).filter(|_| e.character != 0);
            if e.down
                && let Some(key) = keys::ui_key(e.keycode, character, ctrl, shift)
            {
                self.ui.key(key, &mut self.m);
                self.finish_program_close();
            }
            return;
        }
        if e.down
            && let Some(mut input) = self.autoinput.take()
        {
            // The player takes over from the game's keys.
            input.stop(&mut self.m.cpu);
        }
        let bus = &mut self.m.cpu.bus;
        if e.down {
            if let Some((scan, extended)) = keys::pc_scan(e.keycode) {
                keyboard::key_event(bus, scan, extended, true, None);
                self.held.insert(e.keycode, (scan, extended));
            }
        } else if let Some((scan, extended)) = self.held.remove(&e.keycode) {
            keyboard::key_event(bus, scan, extended, false, None);
        }
    }

    /// Release frontend input sequences immediately after Y closes a
    /// running program, before the next frame can advance the new game.
    fn finish_program_close(&mut self) {
        if !std::mem::take(&mut self.m.program_closed) {
            return;
        }
        if let Some(mut input) = self.autoinput.take() {
            input.stop(&mut self.m.cpu);
        }
        for mapper in &mut self.padmaps {
            if let Some(mut mapper) = mapper.take() {
                mapper.release(&mut self.m.cpu.bus);
            }
        }
        self.m.cpu.bus.joystick.set_pad(0, None);
    }

    /// After a state was loaded (RetroArch's rewind loads one each frame):
    /// the machine holds the keys it was saved with, whose key-ups the
    /// frontend may never send, as a key let go while rewinding came up
    /// for an older machine. So it holds what the frontend's keyboard
    /// holds: the keys the frontend doesn't hold go up, those it holds
    /// stay down or go down again. The buttons go up as in
    /// `release_input`; the pads' mappings press what the pads still
    /// hold at the next frame. No PC has an equivalent: this is the
    /// core's choice, so that a player who let go of a direction while
    /// rewinding stops, and one who still holds it goes on.
    fn match_held_keys(&mut self) {
        let held: Vec<(u32, (u8, bool))> = self.held.drain().collect();
        self.release_input();
        let keys: Vec<(u8, bool)> = held.iter().map(|&(_, key)| key).collect();
        let bus = &mut self.m.cpu.bus;
        keyboard::release_all_but(bus, &keys);
        // A key the machine holds already stays down without a second
        // make code (`keyboard::key_event`).
        for (keycode, (scan, extended)) in held {
            keyboard::key_event(bus, scan, extended, true, None);
            self.held.insert(keycode, (scan, extended));
        }
    }

    /// Let go of every key and button, so no game is left with Ctrl or a
    /// fire button held down.
    pub fn release_input(&mut self) {
        // The pads' mappings first: a mouse button one holds is then up
        // already below, and isn't let go a second time.
        for mapper in self.padmaps.iter_mut().flatten() {
            mapper.release(&mut self.m.cpu.bus);
        }
        let bus = &mut self.m.cpu.bus;
        for (_, (scan, extended)) in self.held.drain() {
            keyboard::key_event(bus, scan, extended, false, None);
        }
        // The on-screen keyboard's key too, with the modifiers it took:
        // they aren't in `held`.
        for out in self.osk.release_held() {
            if let osk::Out::Key { scan, extended, down } = out {
                keyboard::key_event(bus, scan, extended, down, None);
            }
        }
        for button in 0..3 {
            if bus.mouse.buttons & (1 << button) != 0 {
                bus.mouse.button_up(button);
            }
        }
        self.mouse_buttons = 0;
        self.touch = Touch::default();
        self.wheel_view = None;
    }

    /// What the gamepad in `port` does. The player's choice of a device
    /// wins, then a game's mapping, then `pad` of the configuration.
    fn pad_play(&self, port: usize) -> PadPlay {
        match (self.ports[port], port) {
            (DEVICE_KEYS, _) => PadPlay::Mapping,
            (DEVICE_GAMEPORT, _) | (DEVICE_DEFAULT, 1) => PadPlay::Joystick,
            (DEVICE_DEFAULT, _) => {
                let mapped = self.m.pad_mapping().is_some();
                match self.m.settings.joystick.pad {
                    _ if mapped => PadPlay::Mapping,
                    PadMode::Joystick => PadPlay::Joystick,
                    PadMode::Keys => PadPlay::Mapping,
                    PadMode::Auto => PadPlay::Either,
                }
            }
            _ => PadPlay::None,
        }
    }

    /// The gamepads: the game port's joysticks, or keys, and the settings
    /// window's keys while it is open.
    fn pads(&mut self, cb: &Callbacks) {
        const L3_R3: u16 = 1 << RETRO_DEVICE_ID_JOYPAD_L3 | 1 << RETRO_DEVICE_ID_JOYPAD_R3;
        // A port that presses keys plays with the game's gamepad mapping
        // on the first port, and with the keyboard layout otherwise: the
        // first port's with the right stick as the mouse if `analog_mouse`
        // says so, unless the player turned Direct touch on, which replaces
        // that mouse, as in `mouse`.
        let plays = [0, 1].map(|port| self.pad_play(port));
        let analog_mouse = self.m.options.analog_mouse() && !self.m.options.touch().taps();
        for (port, &play) in plays.iter().enumerate() {
            let wanted = match (play, port, self.m.pad_mapping()) {
                (PadPlay::None | PadPlay::Joystick, _, _) => None,
                (PadPlay::Mapping, 0, Some(mapping)) => Some(mapping),
                _ => Some(&self.keyboard_pads[(port == 0 && analog_mouse) as usize]),
            };
            if wanted != self.padmaps[port].as_ref().map(|m| m.mapping()) {
                let new = wanted.cloned().map(rust_dos::padmap::PadMapper::new);
                if let Some(mut old) = std::mem::replace(&mut self.padmaps[port], new) {
                    old.release(&mut self.m.cpu.bus);
                }
            }
        }
        self.wheel_view = None;
        let mut osk_kept = false;
        for (port, &play) in plays.iter().enumerate() {
            let has_joystick = matches!(play, PadPlay::Joystick | PadPlay::Either);
            let buttons = (0..16).filter(|&id| cb.input(port as u32, RETRO_DEVICE_JOYPAD, 0, id) != 0).fold(0u16, |b, id| b | 1 << id);
            let before = std::mem::replace(&mut self.pads[port], buttons);
            let pressed = buttons & !before;
            // Those that may press keys. `AutoPad` sees them at every frame,
            // also while the pad isn't the game's.
            let own = match (port, self.ports[port]) {
                (0, DEVICE_DEFAULT) => self.auto_pad.press(buttons.into()) as u16,
                _ => buttons,
            };
            let analog = |index, id| cb.input(port as u32, RETRO_DEVICE_ANALOG, index, id) as f32 / 32768.0;
            let axes = [
                analog(RETRO_DEVICE_INDEX_ANALOG_LEFT, RETRO_DEVICE_ID_ANALOG_X),
                analog(RETRO_DEVICE_INDEX_ANALOG_LEFT, RETRO_DEVICE_ID_ANALOG_Y),
                analog(RETRO_DEVICE_INDEX_ANALOG_RIGHT, RETRO_DEVICE_ID_ANALOG_X),
                analog(RETRO_DEVICE_INDEX_ANALOG_RIGHT, RETRO_DEVICE_ID_ANALOG_Y),
            ];
            // The on-screen keyboard first: while it is open, or a hold of
            // Select and R has just opened or closed it, the first pad is
            // its own, and the game and the settings window see none of it.
            // The second pad rests then too, as it does in the program and
            // while the settings window is open.
            if port == 0 {
                osk_kept = self.osk_pad(buttons, axes);
            }
            if osk_kept {
                if port == 0 {
                    self.window_buttons = buttons;
                }
                if let Some(mapper) = &mut self.padmaps[port] {
                    mapper.release(&mut self.m.cpu.bus);
                }
                if has_joystick {
                    self.m.cpu.bus.joystick.set_pad(port, Some(PadState::default()));
                }
                continue;
            }
            if port == 0 && buttons & L3_R3 == L3_R3 && pressed & L3_R3 != 0 {
                self.toggle_settings();
                self.window_buttons = buttons;
                continue;
            }
            // The gamepad mapping's editor, finding a button's row, has the
            // first pad's presses: they move nothing else in the window.
            let found = port == 0 && self.ui.pad_inputs(pad_snapshot(buttons, axes).inputs());
            if self.ui.is_open() {
                if port == 0 {
                    self.window_buttons = buttons;
                }
                // Select is half of the hold that opens the on-screen
                // keyboard: the other buttons do nothing in the window
                // while it is down.
                if port == 0 && !found && buttons & (1 << RETRO_DEVICE_ID_JOYPAD_SELECT) == 0 {
                    self.pad_ui(pressed);
                }
                if has_joystick {
                    self.m.cpu.bus.joystick.set_pad(port, Some(PadState::default()));
                }
                continue;
            }
            // The game gets none that were held for the settings window or
            // the on-screen keyboard until they are let go, nor one let go
            // at this frame, which can still be in `own`.
            let mut kept = 0;
            if port == 0 {
                kept = self.window_buttons;
                self.window_buttons &= buttons;
            }
            let mut snapshot = pad_snapshot(own & !kept, axes);
            let mut joystick = pad_snapshot(buttons & !kept, axes).joystick();
            if play == PadPlay::Either {
                let read = self.m.cpu.bus.joystick.take_read();
                if self.auto_pad.plays_joystick(read) {
                    snapshot = snapshot.without_joystick(self.m.cpu.bus.joystick.shape(0).1);
                } else {
                    // Plugged in, so that a game finds it, and at rest.
                    joystick = PadState::default();
                }
            }
            match play {
                PadPlay::Joystick => {
                    self.m.cpu.bus.joystick.set_pad(port, Some(joystick));
                }
                PadPlay::Mapping | PadPlay::Either => {
                    if snapshot.inputs() != 0
                        && let Some(mut input) = self.autoinput.take()
                    {
                        input.stop(&mut self.m.cpu);
                    }
                    // Scaled as `mouse` scales the frontend's mouse: by its
                    // speed, to the picture's pixels, and by the settings'
                    // mouse sensitivity.
                    let speed = self.m.options.mouse_speed();
                    let (sx, sy) = video::overlay::frame_motion_to_mouse(
                        &self.m.cpu.bus,
                        &self.screen,
                        (speed, speed),
                    );
                    let scale = self.m.settings.mouse_motion(sx, sy);
                    let mapper =
                        self.padmaps[port].as_mut().expect("a mapping for a port that presses keys");
                    mapper.set_stick_mouse_scale(scale);
                    let wheel = mapper.update(&mut self.m.cpu.bus, &snapshot);
                    if port == 0 {
                        self.wheel_view = wheel;
                    }
                    let joystick = match play {
                        PadPlay::Either => Some(joystick),
                        _ => mapper.joystick(),
                    };
                    self.m.cpu.bus.joystick.set_pad(port, joystick);
                }
                PadPlay::None => self.m.cpu.bus.joystick.set_pad(port, None),
            }
        }
    }

    /// The first port's buttons and sticks on the on-screen keyboard:
    /// whether it keeps them from the game and the settings window.
    fn osk_pad(&mut self, buttons: u16, axes: [f32; 4]) -> bool {
        let target = self.osk_target();
        self.osk.set_layout(self.m.cpu.bus.kbd.layout);
        let inputs = pad_snapshot(buttons, axes).inputs();
        let hold = self.m.settings.pad_keyboard_hold;
        let outs = self.osk.update(inputs, hold, target, Instant::now());
        self.osk_out(outs);
        self.osk.keeps_pad()
    }

    /// Where a key of the on-screen keyboard goes.
    fn osk_target(&self) -> osk::Target {
        if self.ui.is_open() { osk::Target::Ui } else { osk::Target::Machine }
    }

    /// Carry out what the on-screen keyboard asks for.
    fn osk_out(&mut self, outs: Vec<osk::Out>) {
        for out in outs {
            match out {
                osk::Out::Key { scan, extended, down } => {
                    if down && let Some(mut input) = self.autoinput.take() {
                        // The player takes over from the game's keys.
                        input.stop(&mut self.m.cpu);
                    }
                    keyboard::key_event(&mut self.m.cpu.bus, scan, extended, down, None);
                }
                osk::Out::Ui(key) => {
                    // The pad plays the keyboard: its keys are the pad's
                    // (`ConfigUi::pad_key`).
                    self.ui.pad_key(key, &mut self.m);
                    self.finish_program_close();
                }
            }
        }
    }

    /// The gamepad's buttons in the settings window: the D-pad moves, A
    /// picks, B goes back, L and R go through the pages.
    fn pad_ui(&mut self, pressed: u16) {
        let map = [
            (RETRO_DEVICE_ID_JOYPAD_UP, UiKey::Up),
            (RETRO_DEVICE_ID_JOYPAD_DOWN, UiKey::Down),
            (RETRO_DEVICE_ID_JOYPAD_LEFT, UiKey::Left),
            (RETRO_DEVICE_ID_JOYPAD_RIGHT, UiKey::Right),
            (RETRO_DEVICE_ID_JOYPAD_A, UiKey::Enter),
            (RETRO_DEVICE_ID_JOYPAD_START, UiKey::Enter),
            (RETRO_DEVICE_ID_JOYPAD_B, UiKey::Esc),
            (RETRO_DEVICE_ID_JOYPAD_L, UiKey::BackTab),
            (RETRO_DEVICE_ID_JOYPAD_R, UiKey::Tab),
            (RETRO_DEVICE_ID_JOYPAD_X, UiKey::Save),
            // Space on the Mixer and Stats pages: runs the game behind
            // them, or pauses it.
            (RETRO_DEVICE_ID_JOYPAD_Y, UiKey::RunGame),
        ];
        for (id, key) in map {
            if pressed & (1 << id) != 0 && self.ui.is_open() {
                self.ui.pad_key(key, &mut self.m);
            }
        }
    }

    /// How a finger plays now (`Machine::touch`). Where only the game's
    /// settings say that it is tapped, a mouse that moves goes on as one, or
    /// the right stick where the player made it the mouse.
    fn touch_settings(&self) -> rust_dos::touch::Touch {
        match self.m.options.touch().direct {
            None if self.hand.is_mouse() => Default::default(),
            _ => self.m.touch(),
        }
    }

    /// The mouse, and the right stick as one with `analog_mouse`; in the
    /// settings window, the pointer.
    fn mouse(&mut self, cb: &Callbacks) {
        let speed = self.m.options.mouse_speed();
        let mouse = |id| cb.input(0, RETRO_DEVICE_MOUSE, 0, id);
        // Read once: some of RetroArch's drivers clear the motion then, and
        // run-ahead plays the last value read again.
        let moved = (mouse(RETRO_DEVICE_ID_MOUSE_X), mouse(RETRO_DEVICE_ID_MOUSE_Y));
        let clicked = mouse_buttons(cb);
        let mut dx = moved.0 as f64 * speed;
        let mut dy = moved.1 as f64 * speed;
        let mut buttons = clicked;
        let mut stick_used = false;
        // Unless the first port's mapping moves it by the right stick
        // itself, while the settings window is closed.
        let stick_mapped = !self.ui.is_open()
            && self.padmaps[0].as_ref().is_some_and(|m| m.mapping().stick_mouse);
        if self.m.options.analog_mouse() && self.ports[0] != RETRO_DEVICE_NONE {
            let stick = |id| cb.input(0, RETRO_DEVICE_ANALOG, RETRO_DEVICE_INDEX_ANALOG_RIGHT, id) as f64 / 32768.0;
            let (x, y) = (stick(RETRO_DEVICE_ID_ANALOG_X), stick(RETRO_DEVICE_ID_ANALOG_Y));
            // A dead zone, then up to 8 pixels a frame.
            let curve = |v: f64| if v.abs() < 0.15 { 0.0 } else { v * v.abs() * 8.0 };
            let pad = self.pads[0];
            let left = pad & (1 << RETRO_DEVICE_ID_JOYPAD_R2) != 0;
            let right = pad & (1 << RETRO_DEVICE_ID_JOYPAD_L2) != 0;
            stick_used = curve(x) != 0.0 || curve(y) != 0.0 || left || right;
            if !stick_mapped {
                dx += curve(x) * speed;
                dy += curve(y) * speed;
                buttons |= left as u8 | (right as u8) << 1;
            }
        }
        // A touch or a click on a key of the on-screen keyboard presses
        // it, and holds it until it is let go; the game and the settings
        // window don't see it.
        let pointer = |id| cb.input(0, RETRO_DEVICE_POINTER, 0, id) as i32;
        let touched = pointer(RETRO_DEVICE_ID_POINTER_PRESSED) != 0;
        let was_touched = std::mem::replace(&mut self.touched, touched);
        let touch_began = touched && !was_touched;
        // RetroArch on Android and iOS reports no press for a finger on the
        // border around the picture, but counts it.
        let fingers = cb.input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_COUNT);
        let fingers_before = std::mem::replace(&mut self.fingers, fingers);
        let slid_in = fingers_before > 0;
        let mut on_osk = false;
        if self.osk.is_open() || self.osk_click {
            let (w, h) = (self.screen.width as i32, self.screen.height as i32);
            let x = (pointer(RETRO_DEVICE_ID_POINTER_X) + 0x7FFF) * w / 0xFFFE;
            let y = (pointer(RETRO_DEVICE_ID_POINTER_Y) + 0x7FFF) * h / 0xFFFE;
            on_osk = self.osk.covers((x, y));
            let target = self.osk_target();
            if touch_began && !self.osk_click && self.osk.hit((x, y)) {
                self.osk_click = true;
                let outs = self.osk.click((x, y), true, target);
                self.osk_out(outs);
                self.pointer_down = true;
            } else if !touched && self.osk_click {
                self.osk_click = false;
                let outs = self.osk.click((x, y), false, target);
                self.osk_out(outs);
            }
            if self.osk_click {
                buttons &= !1;
            }
        }
        self.hand.step(HandInput {
            moves: moved != (0, 0),
            clicks: clicked != 0,
            stick: stick_used,
            taps: !self.touch.taps.is_empty(),
            down: touched || fingers > 0,
            at: (pointer(RETRO_DEVICE_ID_POINTER_X), pointer(RETRO_DEVICE_ID_POINTER_Y)),
        });
        let touch = self.touch_settings();
        if touch.taps() && !self.ui.is_open() {
            // Ignore delayed mouse clicks synthesized by the frontend.
            dx = 0.0;
            dy = 0.0;
            let began = (touch_began && !slid_in && !on_osk).then(|| {
                (
                    pointer(RETRO_DEVICE_ID_POINTER_X),
                    pointer(RETRO_DEVICE_ID_POINTER_Y),
                )
            });
            let second = cb.input(0, RETRO_DEVICE_POINTER, 1, RETRO_DEVICE_ID_POINTER_PRESSED);
            let second = second != 0;
            let pressed = (touched && !self.osk_click, second);
            let place = |index| {
                let at = |id| cb.input(0, RETRO_DEVICE_POINTER, index, id) as i32;
                (at(RETRO_DEVICE_ID_POINTER_X), at(RETRO_DEVICE_ID_POINTER_Y))
            };
            // A finger that is counted but not pressed is on the border: a
            // drag that leaves the picture hasn't ended.
            let first = touched || fingers > second as i16;
            self.touch.places = [
                (first && !self.osk_click).then(|| place(0)),
                (second || fingers > 1).then(|| place(1)),
            ];
            self.touch.fewer = fingers < fingers_before;
            self.touch.hold_right = touch.hold == Some(Hold::Right);
            buttons = self.touch.poll(&mut self.m.cpu.bus, &self.screen, began, pressed);
        } else {
            self.touch = Touch::default();
        }
        let before = std::mem::replace(&mut self.mouse_buttons, buttons);

        if self.ui.is_open() {
            let pressed = pointer(RETRO_DEVICE_ID_POINTER_PRESSED) != 0 || buttons & 1 != 0;
            let was = std::mem::replace(&mut self.pointer_down, pressed);
            if pressed && !was {
                let (w, h) = (self.screen.width as i32, self.screen.height as i32);
                let x = (pointer(RETRO_DEVICE_ID_POINTER_X) + 0x7FFF) * w / 0xFFFE;
                let y = (pointer(RETRO_DEVICE_ID_POINTER_Y) + 0x7FFF) * h / 0xFFFE;
                self.ui.click(x, y, &mut self.m);
            }
            for (id, notches) in [(RETRO_DEVICE_ID_MOUSE_WHEELUP, 1), (RETRO_DEVICE_ID_MOUSE_WHEELDOWN, -1)] {
                if mouse(id) != 0 && self.ui.is_open() {
                    self.ui.wheel(notches, &mut self.m);
                }
            }
            return;
        }
        let bus = &mut self.m.cpu.bus;
        if dx != 0.0 || dy != 0.0 {
            let (dx, dy) = video::overlay::frame_motion_to_mouse(bus, &self.screen, (dx, dy));
            let (dx, dy) = self.m.settings.mouse_motion(dx, dy);
            bus.mouse.move_by(dx, dy);
        }
        for button in 0..3 {
            let (was, is) = (before & (1 << button) != 0, buttons & (1 << button) != 0);
            if is && !was {
                bus.mouse.button_down(button);
            } else if was && !is {
                bus.mouse.button_up(button);
            }
        }
    }

    // ------------------------------------------------------------------
    // Disk control
    // ------------------------------------------------------------------

    /// The drives that the disk control can have where the content is no
    /// floppy or CD: the CD and floppy drives with several images to change
    /// between, such as those that a profile's `[drives]` mounts from a
    /// list, or those with one if none has more.
    fn drives_with_disks(&self) -> Vec<u8> {
        let bus = &self.m.cpu.bus;
        let drives = bus.disc_drives();
        let several = |d: &u8| bus.disk.images(*d).is_some_and(|(list, _)| list.len() > 1);
        let lists: Vec<_> = drives.iter().copied().filter(several).collect();
        if lists.is_empty() { drives } else { lists }
    }

    /// Of those drives, the one that was mounted, read or changed last. One
    /// that isn't among them leaves the disk control with the one it had.
    fn follow_disks(&mut self) -> Option<u8> {
        let drives = self.drives_with_disks();
        let last = self.m.cpu.bus.last_disc_drive;
        let had = |drive: Option<u8>| drive.filter(|d| drives.contains(d));
        self.disk.used = last;
        self.disk.followed =
            had(last).or(had(self.disk.followed)).or(drives.first().copied());
        self.disk.followed
    }

    /// The disk control's drive: the one of the content's disks, or else
    /// the one of `follow_disks`, which stays while the frontend has it
    /// open. The content's goes by the letter that it has now: the settings
    /// window and REMOUNT can give it another, which it loses as a game
    /// ends. Another image that was mounted in its place counts as it.
    pub fn disk_drive(&mut self) -> Option<u8> {
        let Some(drive) = self.disk.drive else {
            let disk = &self.m.cpu.bus.disk;
            let open = self.disk.open.filter(|&d| disk.images(d).is_some());
            return open.or_else(|| self.follow_disks());
        };
        let mounted = host::mounted_drives(&self.m.cpu);
        let was = self.disk.path.as_ref();
        if mounted.get(&drive).map(|spec| &spec.path) == was {
            return Some(drive);
        }
        let moved = mounted.iter().find(|(_, spec)| Some(&spec.path) == was);
        let drive = moved.map_or(drive, |(&to, _)| to);
        self.disk.drive = Some(drive);
        if let Some(spec) = mounted.get(&drive) {
            self.disk.path = Some(spec.path.clone());
        }
        Some(drive)
    }

    /// The images of the disk control's drive, by the names that people know
    /// them by, and which is in. Those the frontend loaded and hasn't put in
    /// yet come after them.
    pub fn disk_images(&mut self) -> (Vec<PathBuf>, usize) {
        let discs = self.disk_drive().and_then(|d| self.m.cpu.bus.disk.discs(d));
        let (mut images, at) = discs.map_or((Vec::new(), 0), |discs| (discs.images, discs.at));
        images.extend(self.disk.loaded.iter().cloned());
        (images, at)
    }

    /// Take the image `path` from the frontend, for the end of the list. One
    /// of the kind of the content's drive joins its images. Another is kept
    /// until the frontend puts it in, since only then it is known to open.
    pub fn add_disk_image(&mut self, path: &Path) -> Result<(), String> {
        let kind = disk_kind(path)?;
        let own = self.disk_drive().filter(|_| self.disk.drive.is_some());
        let disk = &mut self.m.cpu.bus.disk;
        if let Some(drive) = own.filter(|&d| disk.drive_kind(d) == Some(kind)) {
            return disk.add_image(drive, path);
        }
        let path = fs::canonicalize(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        self.disk.loaded.push(path);
        Ok(())
    }

    /// Take the image at `index` out of the disk control's list, or a place
    /// that has none yet.
    pub fn remove_disk_image(&mut self, index: usize) -> Result<(), String> {
        let count = self.disk_images().0.len();
        let in_drive = count - self.disk.loaded.len();
        match self.disk_drive() {
            Some(drive) if index < in_drive => self.m.cpu.bus.disk.remove_image(drive, index),
            _ if index < count => {
                self.disk.loaded.remove(index - in_drive);
                Ok(())
            }
            _ => {
                self.disk.placeholders = self.disk.placeholders.saturating_sub(1);
                Ok(())
            }
        }
    }

    /// Have the frontend pick the disk at `index` for when it closes the
    /// drive. The list can change until then, so the pick is by its name.
    pub fn pick_disk(&mut self, index: usize) {
        self.disk.open = self.disk_drive();
        self.disk.pending = Some((index, self.disk_images().0.get(index).cloned()));
    }

    /// The frontend closed the drive: the disk that it picked goes in.
    /// Returns what changed, if anything.
    pub fn close_disk_drive(&mut self) -> Result<Option<String>, String> {
        // The first disk of a machine without any needs no picking.
        let picks = self.disk.pending.is_some();
        if !picks && self.disk_drive().is_none() && !self.disk.loaded.is_empty() {
            self.pick_disk(0);
        }
        let open = self.disk.open.take();
        let Some((index, picked)) = self.disk.pending.take() else { return Ok(None) };
        if let Some(path) = &picked
            && let Some(at) = self.disk.loaded.iter().position(|loaded| loaded == path)
        {
            self.disk.loaded.remove(at);
            return self.put_in(open, path).map(Some);
        }
        let own = self.disk.drive.is_some();
        let Some(drive) = (if own { self.disk_drive() } else { open }) else { return Ok(None) };
        let images = self.m.cpu.bus.disk.discs(drive).map_or(Vec::new(), |discs| discs.images);
        let at = match &picked {
            Some(path) if images.get(index) != Some(path) => {
                images.iter().position(|image| image == path)
            }
            _ => Some(index),
        };
        match at {
            Some(at) => self.m.cpu.bus.select_image(drive, at),
            None => Err("The disk isn't in the drive's list any more".to_string()),
        }
    }

    /// Put the image `path`, which the player loaded in the frontend, in a
    /// drive of its kind: the one that has it among its images, or the disk
    /// control's drive `open`, or another with images. They stay in the
    /// drive's list. Without such a drive, a floppy goes in A: and a CD in
    /// the CD-ROM drive, or on the first free letter from D: on.
    fn put_in(&mut self, open: Option<u8>, path: &Path) -> Result<String, String> {
        let kind = disk_kind(path)?;
        let bus = &mut self.m.cpu.bus;
        let mut drives: Vec<_> = open.into_iter().chain(self.disk.followed).collect();
        drives.extend(bus.disc_drives());
        drives.retain(|&d| bus.disk.images(d).is_some() && bus.disk.drive_kind(d) == Some(kind));
        let has = |d: &u8| {
            bus.disk.discs(*d).is_some_and(|discs| discs.images.iter().any(|image| image == path))
        };
        let listed = drives.iter().copied().find(has).or(drives.first().copied());
        let drive = listed.or_else(|| match kind {
            DriveKind::Floppy => Some(0),
            _ => {
                let cds = bus.disk.drives_of_kind(DriveKind::CdRom);
                let free = || (3..26).find(|&d| bus.disk.drive_kind(d).is_none());
                bus.booted_cd_drive().or(cds.first().copied()).or_else(free)
            }
        });
        let drive = drive.ok_or("No drive letter is free")?;
        let opts = MountOptions { kind, ..MountOptions::default() };
        let told = if listed.is_some() {
            bus.insert_disc(drive, path, Picked::Named)?
        } else {
            bus.mount_drive(drive, path, opts.clone(), true)?;
            let name = path.file_name().unwrap_or(path.as_os_str());
            format!("{} has {}", rust_dos::disk::drive_name(drive), name.display())
        };
        self.disk.given.push(MountSpec { drive, path: path.to_path_buf(), opts });
        Ok(told)
    }

    /// Let this machine have the images that the player loaded into the one
    /// before it (`DiskControl::given`).
    pub fn give_disks(&mut self, given: Vec<MountSpec>) {
        self.m.cpu.bus.disk.guard.give_drives(&given);
        self.disk.given = given;
    }

    /// Put the disk `path` in, the frontend's number `index` of a list, if a
    /// drive of the disk control's has it there.
    fn put_back(&mut self, index: usize, path: &Path) {
        let real = fs::canonicalize(path).ok();
        let drives = self.disk.drive.map_or_else(|| self.drives_with_disks(), |drive| vec![drive]);
        let bus = &mut self.m.cpu.bus;
        let has = |drive: &u8| {
            let discs = bus.disk.discs(*drive);
            let image = discs.as_ref().and_then(|discs| discs.images.get(index));
            image.is_some_and(|image| image == path || Some(image) == real.as_ref())
        };
        if let Some(drive) = drives.into_iter().find(has) {
            let _ = bus.select_image(drive, index);
            // Also where the disk was in already.
            bus.last_disc_drive = Some(drive);
        }
    }

    /// The disk that is in the disk control's drive, for the core that
    /// starts again in this one's place (`put_back`).
    pub fn disk_in(&mut self) -> Option<(usize, PathBuf)> {
        let discs = self.disk_drive().and_then(|d| self.m.cpu.bus.disk.discs(d))?;
        Some((discs.at, discs.current().to_path_buf()))
    }
}

/// The kind of drive that the floppy or CD image `path` goes in.
fn disk_kind(path: &Path) -> Result<DriveKind, String> {
    let _opening = rust_dos::beside::Opening::as_around();
    match rust_dos::diskimage::detect(path, DriveKind::HardDisk)? {
        rust_dos::diskimage::ImageKind::Floppy => Ok(DriveKind::Floppy),
        rust_dos::diskimage::ImageKind::Cd => Ok(DriveKind::CdRom),
        rust_dos::diskimage::ImageKind::HardDisk => {
            Err("Hard disk images don't change".to_string())
        }
    }
}

/// The frames after a touch in which a second finger still makes it a
/// right-click: with the touch's own frame, 100 ms.
const SECOND_FINGER_FRAMES: u8 = 5;
/// The fewest frames a touch holds a button. A program that reads the
/// buttons' state (INT 33h AX=0003h) sees only a press that lasts until
/// it next looks. Four frames, 67 ms, are longer than a tick of the
/// BIOS's timer (55 ms), so one that looks once a tick sees every tap.
const PRESS_FRAMES: u8 = 4;
/// The most taps kept, the one at work among them. A tap takes six frames
/// to play, longer than the quickest taps are apart, above all where the
/// host is too slow for 60 frames a second. Without a limit the clicks
/// would go on well after the last tap.
const MAX_TAPS: usize = 4;
/// A tap this many frames (300 ms) after the start of the one before, and
/// this near it (a fortieth of the picture each way, in the frontend's
/// units), goes to the same place. The built-in Windows takes two clicks
/// for a double-click only within 2 pixels, closer than a finger lands.
const DOUBLE_TAP_FRAMES: u8 = 18;
const DOUBLE_TAP_DISTANCE: i32 = 65534 / 40;
/// A finger drags once it is further than this from where it came down,
/// across or down. The core can't tell how large the screen is, only where
/// in the picture the finger is. On a 5.5-inch screen, a fortieth of a 4:3
/// picture is 2.3 mm across and 1.7 mm down: more than the 1.3 mm (8 dp)
/// that Android lets a tap slip, and little for a selection box.
const DRAG_DISTANCE: i32 = 65534 / 40;
/// The frames (500 ms) after which a finger that stays where it is clicks
/// right, where the player chose that for a long press.
const LONG_PRESS_FRAMES: u8 = 30;

/// Direct touch: the pointer goes where a finger comes down, and the
/// button is pressed in a later frame, as programs that act on a button
/// only after they have seen the pointer over it need. A finger that moves
/// takes the pointer along with the left button down.
///
/// What the fingers do (`follow`) is kept apart from what the mouse does
/// for it (`play`): a tap can be over before its button goes down, or
/// begin while the tap before it still holds one.
#[derive(Default)]
struct Touch {
    /// The taps not played to their end, the one at work first. The
    /// fingers on the screen are the last one's, unless it is `lifted`.
    taps: VecDeque<Tap>,
    /// Where the last tap began, and how many frames ago.
    last: Option<((i32, i32), u8)>,
    /// Where the first and the second finger are in this frame, if they are
    /// on the screen: in the picture or on the border around it.
    places: [Option<(i32, i32)>; 2],
    /// `places` in the last frame.
    before: [Option<(i32, i32)>; 2],
    /// The frontend counts fewer fingers than in the last frame.
    fewer: bool,
    /// A long press clicks right. Otherwise it holds the left button.
    hold_right: bool,
}

#[derive(Default)]
struct Tap {
    /// Where it clicks, as the frontend gives it: where the first finger
    /// came down, or the place of the tap before for a double tap.
    at: (i32, i32),
    /// Where the first finger came down.
    down: (i32, i32),
    /// Where it has dragged to, once it has moved far enough.
    to: Option<(i32, i32)>,
    /// The place of a drag that the pointer is at, and for how many frames.
    dragged: Option<((i32, i32), u8)>,
    /// The frames since then, counted until `button` is known.
    age: u8,
    /// The button it presses, once the fingers have shown which.
    button: Option<u8>,
    /// All its fingers are up.
    lifted: bool,
    /// The pointer has been put there.
    placed: bool,
    /// The frames its button has been down.
    held: u8,
}

impl Touch {
    /// The buttons to hold this frame. `began` is where the first finger
    /// came down in this frame, if it did, and `fingers` whether the
    /// first and the second are down in the picture.
    fn poll(
        &mut self,
        bus: &mut rust_dos::bus::Bus,
        frame: &Frame,
        began: Option<(i32, i32)>,
        fingers: (bool, bool),
    ) -> u8 {
        self.follow(began, fingers);
        self.play(bus, frame)
    }

    /// The fingers: a new tap, or how the last one goes on. A finger that
    /// starts no tap is ignored until it lifts.
    fn follow(&mut self, began: Option<(i32, i32)>, (first, second): (bool, bool)) {
        // Once the first of several fingers lifts, the frontend can give the
        // second as the first: it is where the second was.
        let before = std::mem::replace(&mut self.before, self.places);
        let replaced = match (before, self.places) {
            ([Some(one), Some(other)], [Some(finger), next]) if next.is_none() || self.fewer => {
                apart(finger, other) < apart(finger, one)
            }
            _ => false,
        };
        // Whether the finger that began the last tap is on the screen.
        let stays = (first || self.places[0].is_some()) && !replaced;
        if let Some((_, age)) = &mut self.last {
            *age = age.saturating_add(1);
        }
        if let Some(at) = began
            && self.taps.back().is_none_or(|tap| tap.lifted)
            && self.taps.len() < MAX_TAPS
        {
            let down = at;
            let at = match self.last {
                Some((last, age)) if age <= DOUBLE_TAP_FRAMES && is_double_tap(last, at) => last,
                _ => at,
            };
            self.last = Some((at, 0));
            self.taps.push_back(Tap {
                at,
                down,
                ..Tap::default()
            });
        }
        let Some(tap) = self.taps.back_mut().filter(|tap| !tap.lifted) else {
            return;
        };
        if stays && let Some(finger) = self.places[0] {
            tap.drag(finger);
        }
        if tap.button.is_none() {
            // The second finger first: a quick tap's can come down in the
            // frame the first one lifts in.
            if second {
                tap.button = Some(BUTTON_RIGHT);
            } else if !stays {
                tap.button = Some(BUTTON_LEFT);
            } else if self.hold_right && tap.to.is_none() {
                if tap.age > LONG_PRESS_FRAMES {
                    tap.button = Some(BUTTON_RIGHT);
                }
            } else if tap.age > SECOND_FINGER_FRAMES {
                tap.button = Some(BUTTON_LEFT);
            }
            tap.age += 1;
        }
        tap.lifted = match tap.button {
            Some(BUTTON_RIGHT) => !(first || second),
            // The left button is the first finger's alone.
            _ => !stays,
        };
    }

    /// The mouse for the first tap: the pointer goes there, in a later
    /// frame the button goes down, and up again for a frame before the
    /// next tap. A drag leaves the pointer where the button went down for
    /// `PRESS_FRAMES`, then follows the finger, and holds the button for as
    /// long at its end: a program that looks once a tick sees both places.
    fn play(&mut self, bus: &mut rust_dos::bus::Bus, frame: &Frame) -> u8 {
        let Some(tap) = self.taps.front_mut() else {
            return 0;
        };
        if !tap.placed {
            tap.placed = move_pointer(bus, frame, tap.at);
            if !tap.placed {
                self.taps.pop_front();
            }
            return 0;
        }
        let Some(button) = tap.button else {
            return 0;
        };
        let to = tap.to.filter(|_| button == BUTTON_LEFT);
        let shown = match (to, tap.dragged) {
            (None, _) => true,
            (Some(to), Some((place, frames))) => place == to && frames >= PRESS_FRAMES,
            (Some(_), None) => false,
        };
        if tap.lifted && tap.held >= PRESS_FRAMES && shown {
            self.taps.pop_front();
            return 0;
        }
        if let Some(to) = to
            && tap.held >= PRESS_FRAMES
        {
            if let Some((_, frames)) = tap.dragged.filter(|&(place, _)| place == to) {
                tap.dragged = Some((to, frames.saturating_add(1)));
            } else if drag_pointer(bus, frame, to) || tap.lifted {
                // Where another button keeps the pointer from moving, it
                // catches up once that is up, unless the finger has lifted.
                tap.dragged = Some((to, 1));
            }
        }
        tap.held = tap.held.saturating_add(1);
        button
    }
}

impl Tap {
    /// The first finger is at `finger`. Off the picture, it is at the edge
    /// that it was nearest to.
    fn drag(&mut self, finger: (i32, i32)) {
        let last = self.to.unwrap_or(self.down);
        let inside = |v: i32, last: i32| match v {
            POINTER_OUTSIDE if last < 0 => -32767,
            POINTER_OUTSIDE => 32767,
            v => v,
        };
        let finger = (inside(finger.0, last.0), inside(finger.1, last.1));
        let far = |a: i32, b: i32| (a - b).abs() > DRAG_DISTANCE;
        if self.to.is_some() || far(finger.0, self.down.0) || far(finger.1, self.down.1) {
            self.to = Some(finger);
        }
    }
}

/// How far `a` is from `b`, across or down, whichever is more.
fn apart(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Whether a tap at `at` is near enough to one at `last`, both inside the
/// picture, to be a double tap's second.
fn is_double_tap(last: (i32, i32), at: (i32, i32)) -> bool {
    let near = |a: i32, b: i32| a.min(b) != POINTER_OUTSIDE && (a - b).abs() <= DOUBLE_TAP_DISTANCE;
    near(last.0, at.0) && near(last.1, at.1)
}

/// Put the pointer where the frontend says a finger is, unless that is
/// outside the picture or something else, such as a gamepad's mapping,
/// holds a mouse button, which would then drag.
fn move_pointer(bus: &mut rust_dos::bus::Bus, frame: &Frame, at: (i32, i32)) -> bool {
    bus.mouse.buttons == 0 && put_pointer(bus, frame, at)
}

/// Put the pointer where the frontend says a finger that drags is, unless
/// something else holds a button besides the finger's left one.
fn drag_pointer(bus: &mut rust_dos::bus::Bus, frame: &Frame, at: (i32, i32)) -> bool {
    bus.mouse.buttons & !BUTTON_LEFT == 0 && put_pointer(bus, frame, at)
}

fn put_pointer(bus: &mut rust_dos::bus::Bus, frame: &Frame, at: (i32, i32)) -> bool {
    let Some(pixel) = touch_position(frame, at) else {
        return false;
    };
    let size = (frame.width, frame.height);
    let (x, y) = video::overlay::position_to_mouse(bus, size, pixel);
    bus.mouse.set_position(x, y);
    true
}

/// What libretro reports for a coordinate outside the viewport.
const POINTER_OUTSIDE: i32 = -32768;

/// The frame's pixel at a place in the viewport. Both endpoints of
/// the range inside it are valid pixels.
fn touch_position(frame: &Frame, (x, y): (i32, i32)) -> Option<(i32, i32)> {
    let pixel = |v: i32, size: u32| {
        if size == 0 || !(-32767..=32767).contains(&v) {
            return None;
        }
        Some(((v + 32767) * size as i32 / 65534).min(size as i32 - 1))
    };
    Some((pixel(x, frame.width)?, pixel(y, frame.height)?))
}

/// A port's RetroPad buttons (bits by `RETRO_DEVICE_ID_JOYPAD_*`) and
/// sticks as a host gamepad, its buttons in `padmap::INPUTS`' order.
fn pad_snapshot(buttons: u16, axes: [f32; 4]) -> rust_dos::padmap::PadSnapshot {
    let mapped = PAD_ORDER
        .iter()
        .enumerate()
        .filter(|(_, id)| buttons & (1 << **id) != 0)
        .fold(0u32, |b, (i, _)| b | 1 << i);
    rust_dos::padmap::PadSnapshot { buttons: mapped, axes, triggers: [0.0; 2] }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: (bool, bool) = (false, false);
    const ONE: (bool, bool) = (true, false);
    const TWO: (bool, bool) = (true, true);

    /// A machine whose mouse driver covers a 640x480 picture.
    fn machine() -> (Box<Cpu>, Frame) {
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.mouse.reset(640, 480);
        cpu.bus.mouse.set_position(100, 100);
        (cpu, Frame::new(640, 480))
    }

    #[test]
    fn a_long_press_holds_left_and_a_contact_from_outside_does_nothing() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        let mut touch = Touch::default();
        assert_eq!(touch.poll(bus, &frame, Some((-32768, 0)), TWO), 0);
        assert_eq!(touch.poll(bus, &frame, None, TWO), 0);
        assert_eq!((bus.mouse.x, bus.mouse.y), (100, 100));
        assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        // A long press: left goes down 100 ms after the finger.
        assert_eq!(touch.poll(bus, &frame, Some((-32767, -32767)), ONE), 0);
        for _ in 0..5 {
            assert_eq!(touch.poll(bus, &frame, None, ONE), 0);
        }
        for _ in 0..20 {
            assert_eq!(touch.poll(bus, &frame, None, ONE), BUTTON_LEFT);
        }
        assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        assert_eq!((bus.mouse.x, bus.mouse.y), (0, 0));
        // Not while something else holds a button: it would drag.
        bus.mouse.button_down(0);
        assert_eq!(touch.poll(bus, &frame, Some((32000, 32000)), ONE), 0);
        assert_eq!((bus.mouse.x, bus.mouse.y), (0, 0));
    }

    #[test]
    fn touch_with_a_second_finger_never_presses_left() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        for delay in [0, 2, 5] {
            let mut touch = Touch::default();
            assert_eq!(touch.poll(bus, &frame, Some((0, 0)), ONE), 0);
            for _ in 0..delay {
                assert_eq!(touch.poll(bus, &frame, None, ONE), 0);
            }
            // Down until both fingers are up, whichever goes first.
            for fingers in [TWO, ONE, ONE, ONE, ONE, (false, true)] {
                assert_eq!(touch.poll(bus, &frame, None, fingers), BUTTON_RIGHT);
            }
            assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        }
    }

    #[test]
    fn a_tap_during_the_press_of_the_one_before_waits_for_it() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        let mut touch = Touch::default();
        assert_eq!(touch.poll(bus, &frame, Some((-32767, -32767)), ONE), 0);
        assert_eq!(touch.poll(bus, &frame, None, UP), BUTTON_LEFT);
        // The first tap's press goes on where it was.
        assert_eq!(
            touch.poll(bus, &frame, Some((32767, 32767)), ONE),
            BUTTON_LEFT
        );
        assert_eq!(touch.poll(bus, &frame, None, UP), BUTTON_LEFT);
        assert_eq!(touch.poll(bus, &frame, None, UP), BUTTON_LEFT);
        assert_eq!((bus.mouse.x, bus.mouse.y), (0, 0));
        assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        // Then the second moves the pointer, and presses a frame later.
        assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        assert_eq!((bus.mouse.x, bus.mouse.y), (639, 479));
        for _ in 0..4 {
            assert_eq!(touch.poll(bus, &frame, None, UP), BUTTON_LEFT);
        }
        assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        assert_eq!(touch.poll(bus, &frame, None, UP), 0);
    }

    #[test]
    fn a_two_finger_tap_clicks_right_however_short_it_is() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        // Both fingers down for a single frame, and the second one down
        // only in the frame the first lifts in.
        for (start, then) in [(TWO, UP), (ONE, (false, true))] {
            let mut touch = Touch::default();
            assert_eq!(touch.poll(bus, &frame, Some((0, 0)), start), 0);
            assert_eq!(touch.poll(bus, &frame, None, then), BUTTON_RIGHT);
            for _ in 0..3 {
                assert_eq!(touch.poll(bus, &frame, None, UP), BUTTON_RIGHT);
            }
            assert_eq!(touch.poll(bus, &frame, None, UP), 0);
        }
    }

    /// The frames of `path`, a finger's place in each, then of a finger
    /// that is up: the buttons and the pointer of every frame.
    fn drag(touch: &mut Touch, path: &[(i32, i32)], after: usize) -> Vec<(u8, i32, i32)> {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        let places = path.iter().map(|&at| Some(at)).chain(vec![None; after]);
        let mut seen = Vec::new();
        for (i, at) in places.enumerate() {
            touch.places = [at, None];
            let began = at.filter(|_| i == 0);
            let buttons = touch.poll(bus, &frame, began, (at.is_some(), false));
            seen.push((buttons, bus.mouse.x, bus.mouse.y));
        }
        seen
    }

    /// The button goes down where the finger did, stays there long enough
    /// to be seen, follows it, and comes up where it lifted. A finger too
    /// quick for that is played to its end all the same.
    #[test]
    fn a_finger_that_moves_drags_from_where_it_came_down() {
        let slow: Vec<_> = (0..40).map(|i| ((i * 800).min(24000), 0)).collect();
        let quick = [(0, 0), (12000, 0), (24000, 0)];
        for path in [&slow[..], &quick[..]] {
            let seen = drag(&mut Touch::default(), path, 20);
            let pressed: Vec<_> = seen.iter().filter(|s| s.0 != 0).collect();
            assert!(pressed.iter().all(|s| s.0 == BUTTON_LEFT));
            assert!(pressed[..4].iter().all(|s| (s.1, s.2) == (320, 240)), "{seen:?}");
            let end = &pressed[pressed.len() - 4..];
            assert!(end.iter().all(|s| (s.1, s.2) == (554, 240)), "{seen:?}");
            assert_eq!(seen.last(), Some(&(0, 554, 240)));
            // One press, not several.
            let downs = seen.windows(2).filter(|w| w[0].0 == 0 && w[1].0 != 0);
            assert_eq!(downs.count(), 1);
        }
    }

    #[test]
    fn a_tap_or_a_long_press_that_slips_stays_in_its_place() {
        for frames in [4, 40] {
            let path: Vec<_> = (0..frames)
                .map(|i| (i * 1600 / frames, -i * 1600 / frames))
                .collect();
            let seen = drag(&mut Touch::default(), &path, 20);
            assert!(seen.iter().any(|s| s.0 == BUTTON_LEFT));
            assert!(seen.iter().all(|s| (s.1, s.2) == (320, 240)), "{seen:?}");
        }
    }

    /// The frontend gives -32768 on the side a finger has left the picture
    /// by. A game that scrolls at the screen's edge needs the edge.
    #[test]
    fn a_drag_off_the_picture_goes_to_its_edge() {
        let mut path = vec![(0, 0), (20000, 3000)];
        path.extend([(POINTER_OUTSIDE, 3000); 20]);
        let seen = drag(&mut Touch::default(), &path, 10);
        assert_eq!(seen.last(), Some(&(0, 639, 261)));
    }

    /// When one of two fingers lifts, the frontend gives the one that stays
    /// as the first, whichever it was: the pointer jumped to the second's
    /// place. The drag goes on only where the first stays.
    #[test]
    fn a_second_finger_does_not_take_over_a_drag() {
        let (second, third) = ((-30000, 0), Some((-20000, 20000)));
        for (stays, next, held) in [
            ((10400, 0), None, BUTTON_LEFT),
            (second, None, 0),
            // With a third finger down, one is second before and after.
            ((10400, 0), third, BUTTON_LEFT),
            (second, third, 0),
        ] {
            let (mut cpu, frame) = machine();
            let bus = &mut cpu.bus;
            let mut touch = Touch::default();
            let mut poll = |began: bool, places: [Option<(i32, i32)>; 2], fewer| {
                (touch.places, touch.fewer) = (places, fewer);
                let fingers = (places[0].is_some(), places[1].is_some());
                let buttons = touch.poll(bus, &frame, places[0].filter(|_| began), fingers);
                (buttons, bus.mouse.x)
            };
            poll(true, [Some((0, 0)), None], false);
            for _ in 0..20 {
                poll(false, [Some((10000, 0)), None], false);
            }
            let dragged = poll(false, [Some((10000, 0)), Some(second)], false);
            assert_eq!(dragged.0, BUTTON_LEFT);
            for i in 0..10 {
                let (buttons, x) = poll(false, [Some(stays), next], i == 0);
                assert_eq!(buttons, held, "{stays:?}, {next:?}");
                assert!((x - dragged.1).abs() <= 4, "{stays:?}, {next:?}: {x}");
            }
        }
    }

    /// RetroArch on Android reports no press for a finger on the border
    /// around the picture, but counts it: the drag ended there. A second
    /// finger that rests on the border doesn't keep the button down.
    #[test]
    fn a_drag_onto_the_border_lasts_until_the_finger_lifts() {
        for rests in [None, Some((-32767, 9000))] {
            let (mut cpu, frame) = machine();
            let bus = &mut cpu.bus;
            let mut touch = Touch::default();
            let mut poll = |began, first, places| {
                touch.places = places;
                let buttons = touch.poll(bus, &frame, began, (first, false));
                (buttons, bus.mouse.x)
            };
            poll(Some((0, 0)), true, [Some((0, 0)), None]);
            for _ in 0..20 {
                poll(None, true, [Some((20000, 0)), None]);
            }
            for _ in 0..10 {
                let seen = poll(None, false, [Some((32767, 0)), rests]);
                assert_eq!(seen, (BUTTON_LEFT, 639), "{rests:?}");
            }
            for _ in 0..10 {
                assert_eq!(poll(None, false, [rests, None]), (0, 639), "{rests:?}");
            }
        }
    }

    /// A button that a gamepad's mapping holds keeps the pointer in its
    /// place. Once it was up, the pointer stayed there until the finger
    /// moved again.
    #[test]
    fn a_drag_catches_up_once_another_button_is_up() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        let mut touch = Touch {
            places: [Some((0, 0)), None],
            ..Touch::default()
        };
        touch.poll(bus, &frame, Some((0, 0)), ONE);
        for _ in 0..20 {
            touch.poll(bus, &frame, None, ONE);
        }
        bus.mouse.button_down(1);
        touch.places = [Some((20000, 0)), None];
        for _ in 0..10 {
            assert_eq!(touch.poll(bus, &frame, None, ONE), BUTTON_LEFT);
            assert_eq!(bus.mouse.x, 320);
        }
        bus.mouse.button_up(1);
        assert_eq!(touch.poll(bus, &frame, None, ONE), BUTTON_LEFT);
        assert_eq!(bus.mouse.x, 515);
    }

    #[test]
    fn a_long_press_clicks_right_where_the_player_chose_that() {
        let presses = |path: &[(i32, i32)]| {
            let mut touch = Touch { hold_right: true, ..Touch::default() };
            let seen = drag(&mut touch, path, 20);
            let mut buttons: Vec<_> = seen.iter().map(|s| s.0).filter(|&b| b != 0).collect();
            buttons.dedup();
            buttons
        };
        assert_eq!(presses(&[(0, 0); 60]), [BUTTON_RIGHT]);
        assert_eq!(presses(&[(0, 0); 20]), [BUTTON_LEFT]);
        let moves: Vec<_> = (0..60).map(|i| (i * 400, 0)).collect();
        assert_eq!(presses(&moves), [BUTTON_LEFT]);
    }

    /// Taps that come faster than they are played keep their places and
    /// their buttons: the last to come replaced the one waiting, and a
    /// two-finger tap that waited clicked left.
    #[test]
    fn quick_taps_all_click_in_order() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        let taps = [
            ((-32767, -32767), ONE),
            ((32767, 32767), TWO),
            ((-32767, 32767), ONE),
        ];
        let frames = taps
            .into_iter()
            .flat_map(|(at, fingers)| [(Some(at), fingers), (None, UP)])
            .chain([(None, UP); 20]);
        let mut touch = Touch::default();
        let (mut before, mut clicks) = (0, Vec::new());
        for (began, fingers) in frames {
            let buttons = touch.poll(bus, &frame, began, fingers);
            if buttons != 0 && before == 0 {
                clicks.push((buttons, bus.mouse.x, bus.mouse.y));
            }
            before = buttons;
        }
        assert_eq!(
            clicks,
            [
                (BUTTON_LEFT, 0, 0),
                (BUTTON_RIGHT, 639, 479),
                (BUTTON_LEFT, 0, 479)
            ]
        );
    }

    #[test]
    fn a_double_tap_clicks_twice_in_one_place() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        // The second tap 8 pixels off. Then one as near, but too late,
        // and one soon, but too far off.
        for (wait, off, same) in [(10, 800, true), (30, 800, false), (10, 5000, false)] {
            let mut touch = Touch::default();
            touch.poll(bus, &frame, Some((0, 0)), ONE);
            let first = (bus.mouse.x, bus.mouse.y);
            for _ in 0..wait {
                touch.poll(bus, &frame, None, UP);
            }
            touch.poll(bus, &frame, Some((off, off)), ONE);
            assert_eq!(touch.poll(bus, &frame, None, UP), BUTTON_LEFT);
            assert_eq!((bus.mouse.x, bus.mouse.y) == first, same, "{wait}, {off}");
        }
        // A finger outside the picture isn't the second tap of one at its
        // edge.
        assert!(!is_double_tap((-32767, 0), (-32768, 0)));
    }

    /// Allegro counts eight of the driver's pixels to one of the screen's:
    /// a touch at the right edge put its pointer an eighth of the way
    /// across.
    #[test]
    fn touch_reaches_the_whole_of_a_wide_range() {
        let (mut cpu, frame) = machine();
        let bus = &mut cpu.bus;
        (bus.mouse.max_x, bus.mouse.max_y) = (640 * 8 - 1, 480 * 8 - 1);
        assert!(move_pointer(bus, &frame, (32767, 32767)));
        assert_eq!((bus.mouse.x / 8, bus.mouse.y / 8), (639, 479));
        assert!(move_pointer(bus, &frame, (0, 0)));
        assert_eq!((bus.mouse.x / 8, bus.mouse.y / 8), (320, 240));
    }

    #[test]
    fn touch_reaches_the_last_pixel_but_not_the_border_outside() {
        let frame = Frame::new(640, 480);
        assert_eq!(touch_position(&frame, (-32767, 32767)), Some((0, 479)));
        assert_eq!(touch_position(&frame, (32767, 0)), Some((639, 240)));
        assert_eq!(touch_position(&frame, (-32768, 0)), None);
        assert_eq!(touch_position(&frame, (0, -32768)), None);
        assert_eq!(touch_position(&Frame::new(0, 0), (0, 0)), None);
    }
}
