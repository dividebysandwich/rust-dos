//! rust-dos in the browser: the emulator as a WebAssembly module, which the
//! page in `www/` runs one animation frame at a time the way the rust-dos
//! program's main loop runs its window. The page brings the keyboard, the
//! mouse, the sound and the drives: C: is a hard disk image held in
//! memory, which the page keeps in the browser's storage. The settings
//! window (Ctrl+F12, DOSCONFIG) is the rust-dos program's, drawn over the
//! screen.

mod archive_drives;
mod dir_drives;
mod sevenz;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rust_dos::audio::{self, AudioOutput};
use rust_dos::autoinput::{self, AutoInput};
use rust_dos::boot::{Startup, StartupItem};
use rust_dos::config::{self, Filter, Settings};
use rust_dos::config_ui::osd::Osd;
use rust_dos::config_ui::{ConfigUi, Frontend, Host, UiKey};
use rust_dos::cpu::Cpu;
use rust_dos::disk::{self, DRIVE_C, DriveInfo, DriveKind, MountOptions, drive_letter};
use rust_dos::diskimage::{self, DiskImage, MemoryImage};
use rust_dos::exec::{self, NoHook};
use rust_dos::games::{self, ActiveGame, GameEntry, NewGame};
use rust_dos::hardware::Hardware;
use rust_dos::savestate::{self, slots};
use rust_dos::joystick::PadState;
use rust_dos::keylayout::{Layout, LayoutSetting};
use rust_dos::keyboard::{self, MOD_ALT, MOD_CTRL, MOD_LSHIFT, MOD_RSHIFT, PcKey};
use rust_dos::stats::{FrameTimes, Stats};
use rust_dos::mount::MountSpec;
use rust_dos::timer::{CpuSpeed, Pacer};
use rust_dos::video::mono::Monochrome;
use rust_dos::video::shader::{self, Glsl, Shader, Upscaler};
use rust_dos::video::{self, Frame};
use archive_drives::{ArchiveDrives, is_drive_warning};
use dir_drives::{Change, DirDrive, Fetch, Kept, Server, Upper};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_time::{Duration, Instant};

/// C:'s image, as the drive list and downloads name it.
const C_IMAGE: &str = "C.IMG";
/// The configuration file, as the settings window names it. The page keeps
/// its text.
const CONFIG_FILE: &str = "rust-dos.conf";
/// The settings window has no window or files of the host's to offer here.
const BROWSER: Frontend = Frontend { window: false, host_files: false, osk: false };
/// How often the text cursor blinks.
const BLINK: Duration = Duration::from_millis(500);
/// The Caps Lock key's scan code, and its bit at 40:17h.
const CAPS_LOCK_SCAN: u8 = 0x3A;
const CAPS_LOCK_ON: u8 = 0x40;
/// The key between left Shift and Z on 102-key keyboards, which
/// `keyboard::KEYS` doesn't have: \ and | on the US layout.
const INTL_BACKSLASH: PcKey = PcKey { scan: 0x56, ascii: b'\\', shifted: b'|', modifier: 0, extended: false };

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn log(line: &str);
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// The WebGL 2 shaders of the look (`Machine::shader`), the upscaler
/// (`Machine::upscaler`), the upscaler's pass or the look over an
/// upscaler's picture (`crt-upscaled`) `name`: vertex, then fragment.
/// Nothing for a name that isn't one. The CRT looks read the texture's
/// mipmap.
#[wasm_bindgen]
pub fn shader_program(name: &str) -> Vec<String> {
    if let Some(look) = name.strip_suffix("-upscaled") {
        let sources = Shader::parse(look)
            .and_then(|look| shader::upscaled_look_sources(look, Glsl::Es300));
        return sources.map_or(Vec::new(), |(vertex, fragment)| vec![vertex, fragment]);
    }
    if let Some((upscaler, pass)) = name.split_once('-') {
        let pass = match pass {
            "corners" => shader::UpscalerPass::Corners,
            "resolve" => shader::UpscalerPass::Resolve,
            "display" => shader::UpscalerPass::Display,
            _ => return Vec::new(),
        };
        let sources = Upscaler::parse(upscaler)
            .and_then(|upscaler| shader::upscaler_pass_sources(upscaler, pass, Glsl::Es300));
        return sources.map_or(Vec::new(), |(vertex, fragment)| vec![vertex, fragment]);
    }
    if let Some((vertex, fragment)) =
        Upscaler::parse(name).and_then(|upscaler| shader::upscaler_sources(upscaler, Glsl::Es300))
    {
        return vec![vertex, fragment];
    }
    match Shader::parse(name) {
        Some(look) => {
            let (vertex, fragment) = shader::sources(look, Glsl::Es300);
            vec![vertex, fragment]
        }
        None => Vec::new(),
    }
}

/// The sound on its way to the page, which plays it with Web Audio.
#[derive(Default)]
struct Sound {
    /// Frames the page has waiting to be played.
    queued: usize,
    /// Samples (44.1 kHz stereo, interleaved) for the page to take.
    out: Vec<i16>,
}

/// The page's Web Audio output as the emulator's sound device.
struct PageAudio(Rc<RefCell<Sound>>);

impl AudioOutput for PageAudio {
    fn name(&self) -> &str {
        "browser"
    }

    fn queued_frames(&self) -> usize {
        let sound = self.0.borrow();
        sound.queued + sound.out.len() / 2
    }

    fn queue(&mut self, samples: &[i16]) -> Result<(), String> {
        self.0.borrow_mut().out.extend_from_slice(samples);
        Ok(())
    }

    /// 40 ms, as the page's frames come less evenly than a window's.
    fn target_frames(&self) -> usize {
        rust_dos::opl::RATE as usize / 25
    }
}

/// The configuration file's text as the page keeps it, and the settings it
/// has, which saving writes the changes from.
struct Saved {
    text: String,
    settings: Settings,
}

/// What the settings window leaves for the page to do.
#[derive(Default)]
struct Requests {
    /// The configuration file's text, saved and not kept by the page yet.
    config: Option<String>,
    /// A disk image to pick for a drive, or for whichever suits it (-1).
    image: Option<i32>,
    /// The game profiles changed, for the page to keep.
    games: bool,
    /// The save states saved or emptied, by key, for the page to keep.
    states: std::collections::BTreeSet<String>,
}

/// What a slot's message says of the state in it: when it was saved,
/// and in which program.
fn describe_state(header: &slots::Header) -> String {
    match header.program.as_str() {
        "" => header.saved.clone(),
        program => format!("{}, {}", header.saved, program),
    }
}

/// `text` from its first `[section]` header on, as `config::parse` takes
/// a header: a whole line in brackets. An override laid over the
/// configuration starts there, so lines before it can't fall into the
/// last section of the text below, such as `[autoexec]`.
fn from_first_section(text: &str) -> &str {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            return &text[at..];
        }
        at += line.len();
    }
    ""
}

/// The problems of a configuration text's own lines, and its `[drives]`,
/// which the browser has no host directories for, unless `archive` says
/// that an archive's images are mounted (`ArchiveDrives`), which tells of
/// its drives' problems itself. The problems of the settings together
/// (memsize for the CPU, the sound cards' ports) have no line, and are
/// found once the texts are laid over each other.
fn own_warnings(config: &config::Config, archive: bool) -> Vec<String> {
    let mut warnings: Vec<String> = config
        .warnings
        .iter()
        .filter(|w| w.starts_with("line ") && !(archive && is_drive_warning(w)))
        .cloned()
        .collect();
    if !archive && !config.drives.is_empty() {
        warnings.push(
            "[drives]: there are no host directories in the browser; add files to C: instead"
                .into(),
        );
    }
    warnings
}

/// The emulated PC, as the page sees it.
#[wasm_bindgen]
pub struct Machine {
    cpu: Box<Cpu>,
    /// The settings in effect (or waiting, see `Hardware`).
    settings: Settings,
    hardware: Hardware,
    saved: Saved,
    /// The settings window (Ctrl+F12, DOSCONFIG), and what it asked of the
    /// page.
    ui: ConfigUi,
    requests: Requests,
    /// The `[autoexec]` lines of the configuration and of each override.
    autoexec: Vec<Vec<String>>,
    warnings: Vec<String>,
    pacer: Pacer,
    sound: Rc<RefCell<Sound>>,
    /// The video card's picture, rendered where it changed.
    picture: Frame,
    /// Persistent composition, including current overlay coverage.
    screen: Frame,
    /// RGBA snapshot last published to the page.
    next: Frame,
    composition: video::compose::Composition,
    upscaler_input: shader::UpscalerInput,
    upscaler_overlay: bool,
    /// Whether `screen` has been composed once, so the page has a
    /// picture to keep.
    composed: bool,
    /// What the hotkeys did, over the picture, and whether the machine is
    /// paused (Alt+Pause).
    osd: Osd,
    paused: bool,
    /// The text `type_text` types, a key at a time as the program reads
    /// them.
    typing: Option<AutoInput>,
    /// The emulated time `type_next` last saw: a save state loaded since
    /// takes the clock back.
    typed_at: u64,
    /// Whether the page draws with WebGL 2, which the CRT shaders need.
    shaders: bool,
    cursor_visible: bool,
    last_blink: Instant,
    /// Keys pressed on the machine and not released yet, by
    /// `KeyboardEvent.code`.
    held: HashMap<String, PcKey>,
    /// The disk image `begin_image` started, for `mount_image`.
    staged: Option<MemoryImage>,
    /// The `?zip=` archives whose `[drives]` are mounted, the last one
    /// the one being set up (`plan_archive_drives`).
    archives: Vec<ArchiveDrives>,
    /// The drives that directories on the server are (`mount_dir`), and
    /// archives' folders that keep their changes as they do.
    dir_drives: BTreeMap<u8, DirDrive>,
    /// Whether `boot` started the machine.
    started: bool,
    /// The changes of server directories' drives taken out since the
    /// page last took them (`take_dir_changes`), by the drives' scopes.
    dir_changes: Vec<(String, Change)>,
    /// The game profiles the page keeps, by id, and the game launched and
    /// not ended yet.
    games: BTreeMap<String, String>,
    game: Option<ActiveGame>,
    /// The save states the page keeps (slot files, see savestate/slots.rs)
    /// by `<game or dos>/<slot>`, and the slot the hotkeys use.
    states: BTreeMap<String, Vec<u8>>,
    slot: u8,
    /// What the settings window's Stats page shows, and the last frame's
    /// start and times for it.
    stats: Stats,
    last_frame: Option<(Instant, FrameTimes)>,
}

#[wasm_bindgen]
impl Machine {
    /// A machine set up as the configuration file text `text` (in
    /// rust-dos.conf's format) has it. There are no host directories for
    /// `[drives]` to mount: the page mounts C: (`format_c`, `mount_image`)
    /// before `boot`. Each of `overrides`, in the same format, is laid over
    /// it in turn for this visit only (a `?zip=` archive's rust-dos.conf,
    /// the page address's settings): saving from the settings window keeps
    /// them out of the text it saves. Each one's `[autoexec]` lines run
    /// after the ones before, as a list of their own, so that a batch file
    /// started without `CALL` in one doesn't end the next. When `folders`
    /// has a DOS path for an override (`C:\PQ3`, the archive's directory),
    /// its lines start there, as a game package's start in the package's
    /// root (GAME-PACKAGES.md). `warnings` has
    /// the problems of the text's own lines and of the settings together:
    /// the page asks `config_warnings` for each override's lines, to name
    /// where they came from.
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str, overrides: Vec<String>, folders: Vec<String>) -> Machine {
        let own = config::parse(text, Path::new("/"), None);
        let mut autoexec = vec![own.autoexec.clone()];
        let mut combined = text.to_string();
        for (i, layer) in overrides.iter().enumerate() {
            let layer = from_first_section(layer);
            let lines = config::parse(layer, Path::new("/"), None).autoexec;
            autoexec.push(match folders.get(i).and_then(|f| f.split_at_checked(2)) {
                Some((drive, path)) if !lines.is_empty() && drive.ends_with(':') => {
                    let start = [format!("@{drive}"), format!("@CD {}", path.trim())];
                    start.into_iter().chain(lines).collect()
                }
                _ => lines,
            });
            combined.push('\n');
            combined.push_str(layer);
        }
        let over = combined.get(text.len()..).unwrap_or("");
        let config = config::parse(&combined, Path::new("/"), None).as_main(over);
        let settings = Settings::from_config(&config);
        let mut warnings = own_warnings(&own, false);
        warnings.extend(config.warnings.iter().filter(|w| !w.starts_with("line ")).cloned());
        let memory = settings.memory();
        let mut cpu = Cpu::with_memory(PathBuf::from("/"), memory.mb);
        memory.tell(&mut cpu.bus);
        // (The browser has no recompiler: every core is the interpreter.)
        // With auto the page hands over what the browser's layout types.
        warnings.extend(rust_dos::hardware::configure(&mut cpu, &settings, Layout::us()));
        // The history stays in the page: there is nowhere to keep it.
        rust_dos::cmdline::configure(&mut cpu, &settings.shell);
        for warning in &warnings {
            cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
        }
        let sound = Rc::new(RefCell::new(Sound::default()));
        cpu.bus.audio_device = Some(Box::new(PageAudio(sound.clone())));
        // The sources' last seconds, which the settings window's Mixer
        // page plays over again while the program waits.
        cpu.bus.mixer.keep_history(true);
        cpu.bus.set_cycles_per_ms(settings.cycles.initial_cycles());
        let blank = Frame::new(video::SCREEN_WIDTH, video::SCREEN_HEIGHT);
        Machine {
            pacer: Pacer::for_settings(&settings, Instant::now()),
            cpu,
            hardware: Hardware::of(&settings),
            saved: Saved { text: text.to_string(), settings: settings.clone() },
            settings,
            ui: ConfigUi::for_frontend(BROWSER),
            requests: Requests::default(),
            autoexec,
            warnings,
            sound,
            picture: blank.clone(),
            screen: blank.clone(),
            next: blank,
            composition: video::compose::Composition::default(),
            upscaler_input: shader::UpscalerInput::default(),
            upscaler_overlay: false,
            composed: false,
            osd: Osd::new(),
            paused: false,
            typing: None,
            typed_at: 0,
            shaders: false,
            cursor_visible: true,
            last_blink: Instant::now(),
            held: HashMap::new(),
            staged: None,
            archives: Vec::new(),
            dir_drives: BTreeMap::new(),
            started: false,
            dir_changes: Vec::new(),
            games: BTreeMap::new(),
            game: None,
            states: BTreeMap::new(),
            slot: 1,
            stats: Stats::new(),
            last_frame: None,
        }
    }

    /// Problems with the configuration.
    pub fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }

    /// The problems of the lines of the configuration text `text`, with
    /// line numbers in it. Settings before its first `[section]` are among
    /// them: as an override, `new` leaves them out. With `archive`, the
    /// text is a `?zip=` archive's, whose `[drives]` lines
    /// `mount_archive_drives` tells of instead.
    pub fn config_warnings(text: &str, archive: bool) -> Vec<String> {
        own_warnings(&config::parse(text, Path::new("/"), None), archive)
    }

    /// The commands that the override `text` runs when the machine starts,
    /// as `new` takes them: its `[autoexec]` and its `[launch]`. The page
    /// shows them to a player who came by a link on another site.
    pub fn config_commands(text: &str) -> Vec<String> {
        config::parse(from_first_section(text), Path::new("/"), None).autoexec
    }

    /// The selected fixed display ratio, or `none` for native pixels.
    pub fn aspect(&self) -> String {
        self.settings.aspect.name().to_string()
    }

    /// Whether to scale the picture up smoothly (`filter=linear`).
    pub fn smooth(&self) -> bool {
        self.settings.filter == Filter::Linear
    }

    /// How to scale the picture up: `sharp`, `hard` or `linear`
    /// (`filter`).
    pub fn filter(&self) -> String {
        self.settings.filter.name().to_string()
    }

    /// The CRT look to draw the picture with (`shader`, see
    /// `shader_program`): its name, or "none" where the page can't.
    pub fn shader(&self) -> String {
        self.shown_shader().name().to_string()
    }

    /// What scales the native picture 2x first (`upscaler`, see
    /// `shader_program`): its name, or "none" where the page can't.
    pub fn upscaler(&self) -> String {
        self.shown_upscaler().name().to_string()
    }

    /// How far the tube of the CRT look shown bends, across and down
    /// (`u_curvature`, see `Shader::curvature`).
    pub fn shader_curvature(&self) -> Vec<f32> {
        self.shown_shader().curvature(self.settings.crt).to_vec()
    }

    /// How much light spreads around bright parts in the look shown
    /// (`u_glow`, see `Shader::glow`).
    pub fn shader_glow(&self) -> f32 {
        self.shown_shader().glow(self.settings.crt)
    }

    /// Whether the monitor is monochrome (`monochrome`): the picture comes
    /// in its phosphor's colour, and the CRT looks leave out their colour
    /// mask.
    pub fn mono(&self) -> bool {
        self.settings.monochrome != Monochrome::Off
    }

    /// Whether the page draws with WebGL 2, which the CRT shaders and the
    /// upscalers need. Without it, one in the configuration is a warning.
    pub fn set_shaders_available(&mut self, available: bool) {
        self.shaders = available;
        let Settings { shader, upscaler, .. } = &self.settings;
        let wanted = [
            (*shader != Shader::None).then(|| format!("shader={}", shader.name())),
            (*upscaler != Upscaler::None).then(|| format!("upscaler={}", upscaler.name())),
        ];
        for wanted in wanted.into_iter().flatten().filter(|_| !available) {
            let warning = format!("{wanted} needs WebGL 2, which this browser doesn't have");
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
            self.warnings.push(warning);
        }
    }

    /// The screen position at (`u`, `v`), 0 to 1 across and down the
    /// canvas, bent as the CRT shader bends the picture: x and y in screen
    /// pixels, outside the screen on the black around a curved one.
    pub fn frame_point(&self, u: f32, v: f32) -> Vec<f32> {
        let (u, v) = self.shown_shader().warp(self.settings.crt, u, v);
        vec![u * self.screen.width as f32, v * self.screen.height as f32]
    }

    /// Send the emulator's log to the browser console.
    pub fn log_to_console(&mut self) {
        self.cpu.bus.log_hook = Some(Box::new(log));
    }

    /// Start DOS: the shell, with a box above its first prompt that has
    /// `notes` under the emulator's name, then the `[autoexec]` lines of
    /// the configuration and of its overrides, C:\AUTOEXEC.BAT and the
    /// command lines `commands`. A disk image mounted with -boot (a
    /// `?zip=` archive's `[drives]`) boots in place of C:\AUTOEXEC.BAT, as
    /// in the program (`boot::after_autoexec`), unless there are
    /// `commands` or `game` says a game profile is launched next, which
    /// run in DOS, as a game launched in the program does. Returns what
    /// the visitor is told of that: why the drive doesn't boot.
    pub fn boot(&mut self, notes: Vec<String>, commands: Vec<String>, game: bool) -> Option<String> {
        let notes = notes.into_iter().map(|note| (note, String::new())).collect();
        let mut items: Vec<StartupItem> =
            self.autoexec.iter().cloned().map(StartupItem::Lines).collect();
        let skip = !commands.is_empty() || game;
        let (item, mut told) = rust_dos::boot::after_autoexec(&mut self.cpu, skip);
        if let Some(warning) = &told {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
        } else if skip && let Some(drive) = self.cpu.bus.disk.boot_drive() {
            let why = if commands.is_empty() { "?game=" } else { "?run=" };
            told = Some(format!(
                "drive {} isn't booted: {why} runs in DOS; BOOT starts the drive's system",
                disk::drive_name(drive)
            ));
        }
        items.push(item);
        items.push(StartupItem::Lines(commands));
        self.cpu.startup = Startup {
            notes,
            update: None,
            commands: items,
            ..Default::default()
        };
        self.cpu.start_dos();
        self.started = true;
        self.pacer = Pacer::for_settings(&self.settings, Instant::now());
        told
    }

    /// Type `line` at the DOS prompt, once the shell is back there.
    pub fn run_command(&mut self, line: &str) {
        self.cpu.queue_batch_lines([line]);
    }

    /// Run the machine up to the wall clock, then render its screen and
    /// hand over its sound (`take_sound`). `queued` is the sound the page
    /// has waiting to be played, in stereo frames at 44.1 kHz. Returns
    /// whether the screen changed.
    pub fn run_frame(&mut self, queued: u32) -> bool {
        let frame_start = Instant::now();
        // The page's frames come with the display's refresh: the time
        // between them is the emulator's to take.
        if let Some((start, times)) = self.last_frame {
            self.stats.record(&self.cpu.bus, FrameTimes { wall: frame_start - start, ..times });
        }
        self.sound.borrow_mut().queued = queued as usize;

        // Emulated time is counted in instructions (see timer.rs), so
        // however long the page's frames are, timer interrupts land on the
        // right instructions. The machine waits while the settings window
        // is open, but for its Mixer page.
        let cpu = &mut self.cpu;
        let batch_start = Instant::now();
        let waiting = self.ui.pauses_machine() || self.paused;
        // The values frozen on the Cheats page, as the program left them.
        cpu.bus.apply_freezes();
        let batch_end = if cpu.bus.exit_requested || waiting {
            cpu.bus.clock.icount
        } else {
            let end = self.pacer.batch_end(&cpu.bus.clock, batch_start);
            cpu.bus.past_blanking(end)
        };
        cpu.bus.start_batch(batch_end);
        let (icount, stalled, idle) = (cpu.bus.clock.icount, cpu.bus.clock.stalled, cpu.bus.clock.idle);
        exec::run_batch(cpu, &mut NoHook, false);
        let exec_time = batch_start.elapsed();
        let clock = &cpu.bus.clock;
        let halted = clock.idle - idle;
        let executed = clock.icount - icount - halted - (clock.stalled - stalled);
        if !waiting {
            self.type_next();
        }

        // DOSCONFIG asks for the settings window.
        if std::mem::take(&mut self.cpu.bus.config_ui_requested) && !self.ui.is_open() {
            self.toggle_settings();
        }
        // WIN, or a setup typed at the prompt that installed programs and
        // has ended: the Games page shows them.
        let setup_list = self.settings.win32_setup_list;
        let open = self.ui.is_open();
        let request = rust_dos::win32::installed::take_request(&mut self.cpu, setup_list, open);
        // Only the desktop program remembers installs: with the setting
        // off (`Request::Remember`) there is nothing to do.
        if let Some(rust_dos::win32::installed::Request::Show(added)) = request {
            self.toggle_settings();
            self.with_ui(|ui, host| ui.show_installed(host, &added));
        }
        // MIXER changed the mixer: the settings have it, to show and save.
        if std::mem::take(&mut self.cpu.bus.mixer_changed) {
            self.settings.mixer = self.cpu.bus.mixer.settings();
            self.ui.sync_mixer(self.settings.mixer);
        }
        // Display Properties picked the Windows desktop's depth: the
        // settings have it, to show and save.
        if rust_dos::hardware::take_depth_pick(&mut self.cpu, &mut self.settings) {
            self.ui.sync_win32_depth(self.settings.win32_depth);
        }
        // A launched game that has ended: the settings from before it come
        // back.
        if !self.ui.is_open()
            && let Some(ended) = self.game.take_if(|g| g.done(&self.cpu))
        {
            let name = ended.name.clone();
            self.with_ui(|_, host| host.end_game(ended));
            self.osd.show(format!("{} has ended: your settings are back", name));
        }
        if let Some(notice) = self.ui.take_notice() {
            self.osd.show(notice);
        }
        // What the machine has to say, such as of MIDI that nothing plays.
        let sound = &mut self.hardware.sound;
        for (title, detail) in
            rust_dos::sound::take_notices(&mut self.cpu, sound, &self.settings.sound)
        {
            self.osd.notify(title, detail, true);
        }
        // Processor and sound changes wait for the running program to end.
        if !self.ui.is_open() && self.cpu.shell_idle() && self.hardware.differs(&self.settings) {
            for warning in self.hardware.apply(&mut self.cpu, &self.settings) {
                self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
            }
        }

        self.cpu.bus.mixer.set_play_preview(self.ui.previews_mixer());
        audio::pump_audio(&mut self.cpu.bus, waiting);
        self.cpu.bus.flush_log();
        let render_start = Instant::now();
        let changed = self.render();
        let render = render_start.elapsed();

        let overhead = frame_start.elapsed().saturating_sub(exec_time);
        if let Some(cycles) =
            self.pacer.end_cpu_frame(&mut self.cpu, executed, exec_time, overhead)
        {
            self.cpu.bus.set_cycles_per_ms(cycles);
        }
        let busy = frame_start.elapsed();
        // The browser has no recompiler: the interpreter runs everything.
        let times = FrameTimes { wall: busy, busy, render, executed, halted, ..FrameTimes::default() };
        self.last_frame = Some((frame_start, times));
        changed
    }

    /// The sound rendered since the last call, 44.1 kHz stereo: the left
    /// channel's samples, then the right's.
    pub fn take_sound(&mut self) -> Vec<f32> {
        let mut sound = self.sound.borrow_mut();
        let frames = sound.out.len() / 2;
        let mut planar = vec![0.0; frames * 2];
        for (i, [left, right]) in sound.out.as_chunks::<2>().0.iter().enumerate() {
            planar[i] = *left as f32 / 32768.0;
            planar[frames + i] = *right as f32 / 32768.0;
        }
        sound.out.clear();
        planar
    }

    /// The screen's size in pixels.
    pub fn screen_width(&self) -> u32 {
        self.screen.width
    }

    pub fn screen_height(&self) -> u32 {
        self.screen.height
    }

    /// Where the screen's pixels are in the module's memory, RGBA, as the
    /// canvas's `ImageData` takes them.
    pub fn screen_pixels(&self) -> *const u8 {
        self.screen.rgba.as_ptr()
    }

    /// Compose the current picture for an immediate settings redraw without
    /// advancing the emulated machine.
    pub fn refresh_picture(&mut self) {
        self.render();
    }

    /// Native input for the upscaler; the canvas keeps the composed screen's size.
    pub fn shader_width(&self) -> u32 {
        self.upscaler_input.source.width
    }

    /// Height of the native input; the composed screen uses `screen_height`.
    pub fn shader_height(&self) -> u32 {
        self.upscaler_input.source.height
    }

    /// RGBA pixels for `shader_width() * shader_height()`. Read them from
    /// the current WASM memory buffer.
    pub fn shader_pixels(&self) -> *const u8 {
        self.upscaler_input.source.rgba.as_ptr()
    }

    /// Revision of the native shader input, independent of overlays.
    pub fn shader_revision(&self) -> u32 {
        self.upscaler_input.source_revision()
    }

    /// Pointer to x/y/width/height source rectangles at `shader_revision`.
    pub fn shader_damage(&self) -> *const u32 {
        self.upscaler_input.source_damage().rects().as_ptr().cast()
    }

    /// Number of source rectangles, with four u32 values each.
    pub fn shader_damage_count(&self) -> u32 {
        self.upscaler_input.source_damage().rects().len() as u32
    }

    /// Revision of the composed overlay texture.
    pub fn shader_overlay_revision(&self) -> u32 {
        self.upscaler_input.overlay_revision()
    }

    /// First changed row at the current overlay revision.
    pub fn shader_overlay_top(&self) -> u32 {
        self.upscaler_input.overlay_rows().start as u32
    }

    /// End of the changed band at the current overlay revision.
    pub fn shader_overlay_bottom(&self) -> u32 {
        self.upscaler_input.overlay_rows().end as u32
    }

    /// RGBA overlay pixels for `screen_width() * screen_height()`. Read
    /// them from the current WASM memory buffer when the overlay is visible.
    pub fn shader_overlay_pixels(&self) -> *const u8 {
        self.upscaler_input.overlay.rgba.as_ptr()
    }

    /// Whether `shader_overlay_pixels()` contains visible overlay pixels.
    pub fn shader_overlay_visible(&self) -> bool {
        self.upscaler_overlay
    }

    /// Emulated instructions per millisecond, as the speed setting or the
    /// host's speed makes them.
    pub fn cycles(&self) -> u32 {
        self.cpu.bus.clock.cycles_per_ms()
    }

    /// The drives read or written since the last call: bit n for drive n.
    pub fn take_drive_activity(&mut self) -> u32 {
        std::mem::take(&mut self.cpu.bus.drives_active)
    }

    /// Whether EXIT turned the machine off.
    pub fn exit_requested(&self) -> bool {
        self.cpu.bus.exit_requested
    }

    // ------------------------------------------------------------------
    // Hotkeys
    // ------------------------------------------------------------------

    /// Pause the machine or resume it (Alt+Pause). Returns whether it is
    /// paused.
    pub fn toggle_pause(&mut self) -> bool {
        self.set_paused(!self.paused);
        self.paused
    }

    /// Pause the machine or resume it, if it isn't already.
    pub fn set_paused(&mut self, paused: bool) {
        if paused == self.paused {
            return;
        }
        self.paused = paused;
        if paused {
            self.release_input();
            self.osd.show_lasting("Paused (Alt+Pause resumes)");
        } else {
            self.osd.clear_lasting();
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The program DOS runs, as it was started (`KEEN4E.EXE`), or "" at
    /// the prompt.
    pub fn program(&self) -> String {
        self.cpu.program.clone()
    }

    /// Type `text` on the machine's keyboard after what it is typing
    /// already, a key at a time as the program reads them, with the keys
    /// the keyboard layout has its characters on. A line break is Enter.
    /// Characters no key types are left out.
    pub fn type_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let steps = text.chars().map(autoinput::Step::Type);
        match &mut self.typing {
            Some(typing) => typing.push(steps),
            None => self.typing = Some(AutoInput::new(steps.collect())),
        }
    }

    /// Whether `type_text` has keys still to type.
    pub fn typing(&self) -> bool {
        self.typing.is_some()
    }

    /// Slow the CPU down by a tenth or speed it up (Ctrl+F11 and
    /// Ctrl+Shift+F11), but for in the settings window, which has the
    /// speed on its Emulator page.
    pub fn step_speed(&mut self, faster: bool) {
        if self.ui.is_open() {
            return;
        }
        let mut new = self.settings.clone();
        new.cycles = self.settings.cycles.stepped(self.cpu.bus.clock.cycles_per_ms(), faster);
        let _ = self.with_ui(|_, host| host.apply(&new));
        self.osd.show(match new.cycles {
            CpuSpeed::Max => "CPU speed max".to_string(),
            CpuSpeed::Fixed(n) => format!("CPU speed {} cycles", n),
            CpuSpeed::Auto(n) if n == CpuSpeed::default().initial_cycles() => "CPU speed auto".to_string(),
            CpuSpeed::Auto(n) => format!("CPU speed auto, at least {} cycles", n),
            CpuSpeed::Range(r) => format!("CPU speed auto, {} to {} cycles", r.minimum(), r.ideal()),
        });
    }

    /// The picture as a PNG image: as the screen shows it, with the cursors,
    /// a monochrome monitor's colour, and the settings window and the
    /// performance overlay while they show, but without the messages at
    /// the top.
    pub fn screenshot_png(&mut self) -> Vec<u8> {
        let mut frame = self.picture.clone();
        video::overlay::draw_cursors(&mut frame, &self.cpu.bus, self.cursor_visible);
        video::mono::apply(&mut frame, self.settings.monochrome);
        self.ui.draw(&mut frame);
        self.ui.draw_overlay(&mut frame);
        rust_dos::capture::png::encode(&frame).unwrap_or_default()
    }

    /// Show or hide the performance overlay (Ctrl+Shift+F12).
    pub fn toggle_overlay(&mut self) {
        if let Some(message) = self.ui.overlay_key() {
            self.osd.show(message);
        }
    }

    /// Run the machine fast while Alt+F12 is held, or at its speed again.
    pub fn set_fast_forward(&mut self, on: bool) {
        if on == self.pacer.fast_forward() || (on && self.paused) {
            return;
        }
        self.pacer.set_fast_forward(on, &self.cpu.bus.clock, Instant::now());
        self.cpu.bus.mixer.fast_forward = on;
        if on {
            self.osd.show_lasting("Fast forward");
        } else {
            self.osd.clear_lasting();
        }
    }

    /// The page's sound is off or on (its Sound button, Ctrl+F8), for the
    /// mixer to show; with `announce`, on the screen too.
    pub fn set_muted(&mut self, muted: bool, announce: bool) {
        self.cpu.bus.mixer.muted = muted;
        if announce {
            self.osd.show(if muted { "Sound off (Ctrl+F8)" } else { "Sound on" });
        }
    }

    /// A save state the page kept, by its key, for the slots.
    pub fn put_state(&mut self, key: &str, data: Vec<u8>) {
        self.states.insert(key.to_string(), data);
    }

    /// The keys of the save states saved or emptied since the last call,
    /// for the page to keep (`state_data`) or forget.
    pub fn take_state_changes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.requests.states).into_iter().collect()
    }

    /// The keys of the save states there are, for an export (saves.js).
    pub fn state_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.states.keys().cloned().collect();
        keys.sort();
        keys
    }

    /// The save state of a key, if there is one.
    pub fn state_data(&self, key: &str) -> Option<Vec<u8>> {
        self.states.get(key).cloned()
    }

    /// The save state hotkeys: save to the current slot (Ctrl+F1, 1), load
    /// it (Ctrl+F2, 2), or pick the next or, with `back`, the previous
    /// (Ctrl+F3, 3).
    pub fn state_hotkey(&mut self, action: u8, back: bool) {
        if self.ui.is_open() {
            return;
        }
        let slot = self.slot;
        let message = match action {
            1 => self.with_ui(|_, host| host.save_slot(slot)).unwrap_or_else(|e| format!("Slot {} can't be saved: {}", slot, e)),
            2 => match self.with_ui(|_, host| host.load_slot(slot)) {
                Ok(message) => {
                    self.release_input();
                    message
                }
                Err(e) => format!("Slot {} can't be loaded: {}", slot, e),
            },
            _ => {
                let next = if back { (slot + slots::SLOTS - 2) % slots::SLOTS + 1 } else { slot % slots::SLOTS + 1 };
                self.slot = next;
                let key = self.with_ui(|_, host| host.state_key(next));
                match self.states.get(&key).and_then(|data| slots::read_header(data).ok()) {
                    Some((header, _, _)) => format!("Slot {}: {}", self.slot, describe_state(&header)),
                    None => format!("Slot {}: empty", self.slot),
                }
            }
        };
        self.osd.show(message);
    }

    // ------------------------------------------------------------------
    // The settings window
    // ------------------------------------------------------------------

    /// Open the settings window on the save states (Ctrl+F9).
    pub fn show_states(&mut self) {
        if !self.ui.is_open() {
            self.toggle_settings();
        }
        self.with_ui(|ui, host| ui.show_states(&*host));
    }

    /// Open or close the settings window (Ctrl+F12). It takes the keyboard
    /// and the mouse: the page sends them with `settings_key`,
    /// `settings_click` and `settings_wheel` while it is open.
    pub fn toggle_settings(&mut self) {
        if self.ui.is_open() {
            self.ui.close();
        } else {
            let current = self.settings.clone();
            // While a game plays, F2 saves to its profile.
            let file = match &self.game {
                Some(game) => format!("games/{}.conf", game.id),
                None => CONFIG_FILE.to_string(),
            };
            self.with_ui(|ui, host| {
                ui.open(&current, Some(PathBuf::from(file)), &*host);
                // The Start Menu is read when the Games page shows.
                ui.read_installed(host);
            });
        }
    }

    /// The game profiles the page keeps, as JSON: an object of their texts
    /// by id.
    pub fn set_games(&mut self, json: &str) {
        self.games = serde_json::from_str(json).unwrap_or_default();
    }

    /// The game profiles, as `set_games` takes them, if the settings window
    /// changed them since the last call, for the page to keep.
    pub fn take_saved_games(&mut self) -> Option<String> {
        std::mem::take(&mut self.requests.games).then(|| serde_json::to_string(&self.games).unwrap_or_default())
    }

    /// Launch the game `query` names (its id or its name) at startup: its
    /// settings, and the commands that start it, after the startup
    /// commands.
    pub fn launch_game(&mut self, query: &str) -> Result<(), JsError> {
        let entries: Vec<GameEntry> = self.games.iter().map(|(id, text)| games::entry(id, text)).collect();
        let id = games::find(&entries, query).map(|g| g.id.clone()).ok_or_else(|| JsError::new(&format!("No game called {}", query)))?;
        let message = self.with_ui(|ui, host| {
            if host.program_running() {
                if !ui.is_open() {
                    let settings = host.settings.clone();
                    ui.open(&settings, None, &*host);
                }
                ui.confirm_game_launch(&id);
                Ok(None)
            } else {
                host.start_game(&id).map(Some)
            }
        }).map_err(|e: String| JsError::new(&e))?;
        if let Some(message) = message {
            self.osd.show(message);
        }
        Ok(())
    }

    /// Whether the settings window is open, which DOSCONFIG can do too.
    pub fn settings_open(&self) -> bool {
        self.ui.is_open()
    }

    /// A key went down while the settings window is open: `key` is its
    /// `KeyboardEvent.key`, and `ctrl` whether Ctrl is held other than for
    /// AltGr.
    pub fn settings_key(&mut self, key: &str, ctrl: bool, shift: bool) {
        if let Some(key) = ui_key(key, ctrl, shift) {
            self.with_ui(|ui, host| ui.key(key, host));
        }
    }

    /// A click at (`x`, `y`) on the screen, in its pixels, while the
    /// settings window is open.
    pub fn settings_click(&mut self, x: f64, y: f64) {
        self.with_ui(|ui, host| ui.click(x as i32, y as i32, host));
    }

    /// The mouse wheel turned `notches` over the settings window, up if
    /// more than 0.
    pub fn settings_wheel(&mut self, notches: i32) {
        self.with_ui(|ui, host| ui.wheel(notches, host));
    }

    /// The disk image the settings window asked the page to pick since the
    /// last call: for that drive, or -1 for whichever suits the image.
    /// `mount_image` puts it in.
    pub fn take_image_request(&mut self) -> Option<i32> {
        self.requests.image.take()
    }

    /// The configuration file's text, if the settings window saved the
    /// settings into it since the last call, for the page to keep.
    pub fn take_saved_config(&mut self) -> Option<String> {
        self.requests.config.take()
    }

    // ------------------------------------------------------------------
    // Keyboard and mouse
    // ------------------------------------------------------------------

    /// A key went down on the page, as its `KeyboardEvent` has it: `code`
    /// is the key, `key` what it types with the keyboard layout, and
    /// `alt_graph` whether AltGr is held. Returns whether the machine took
    /// the key, which the page then keeps from the browser.
    pub fn key_down(&mut self, code: &str, key: &str, alt_graph: bool) -> bool {
        // The paused machine takes no keys.
        if self.paused {
            return true;
        }
        // The player takes over from `type_text`.
        self.stop_typing();
        let bus = &mut self.cpu.bus;
        if code == "CapsLock" {
            if !self.held.contains_key(code) {
                keyboard::deliver_scan_only(bus, CAPS_LOCK_SCAN, false);
                let flags = bus.read_8(0x0417);
                bus.write_8(0x0417, flags ^ CAPS_LOCK_ON);
                let caps = PcKey { scan: CAPS_LOCK_SCAN, ascii: 0, shifted: 0, modifier: 0, extended: false };
                self.held.insert(code.to_string(), caps);
            }
            return true;
        }
        // A layout of the machine's own types the characters itself, from
        // where the keys are, AltGr (the right Alt) and all.
        let own_layout = self.settings.keyboard_layout != LayoutSetting::Auto;
        // With the browser's layout, AltGr is there to type characters
        // with, not as Alt.
        if key == "AltGraph" && !own_layout {
            return false;
        }
        let Some(pc) = pc_key(code) else {
            return false;
        };
        if own_layout {
            if !(pc.modifier != 0 && self.held.contains_key(code)) {
                keyboard::apply_key(bus, pc, 0, true);
                self.held.insert(code.to_string(), pc);
            }
            return true;
        }
        if pc.modifier != 0 {
            if !self.held.contains_key(code) {
                keyboard::apply_key(bus, pc, 0, true);
                self.held.insert(code.to_string(), pc);
            }
            return true;
        }
        // The browser's repeats of a held key change nothing: the
        // machine's keyboard repeats it itself (`keyboard::key_event`).
        let flags = bus.read_8(0x0417);
        let ascii = typed_char(pc, code, key, flags);
        if alt_graph && ascii != 0 {
            // The character AltGr typed, not an Alt or Ctrl combination.
            bus.write_8(0x0417, flags & !(MOD_CTRL | MOD_ALT));
            keyboard::apply_key(bus, pc, ascii, true);
            bus.write_8(0x0417, flags);
        } else {
            keyboard::apply_key(bus, pc, ascii, true);
        }
        self.held.insert(code.to_string(), pc);
        true
    }

    /// A key went up on the page. Only keys the machine saw go down come
    /// up for it.
    pub fn key_up(&mut self, code: &str) -> bool {
        let Some(pc) = self.held.remove(code) else {
            return false;
        };
        if pc.scan == CAPS_LOCK_SCAN {
            keyboard::deliver_key_up(&mut self.cpu.bus, pc.scan, false);
        } else {
            keyboard::apply_key(&mut self.cpu.bus, pc, 0, false);
        }
        true
    }

    /// Let go of every key and mouse button, as the page loses the
    /// keyboard, so no game is left with Ctrl or a fire button held down.
    pub fn release_input(&mut self) {
        let codes: Vec<String> = self.held.keys().cloned().collect();
        for code in codes {
            self.key_up(&code);
        }
        let flags = self.cpu.bus.read_8(0x0417);
        self.cpu.bus.write_8(0x0417, flags & !(MOD_LSHIFT | MOD_RSHIFT | MOD_CTRL | MOD_ALT));
        for button in 0..3 {
            if self.cpu.bus.mouse.buttons & (1 << button) != 0 {
                self.cpu.bus.mouse.button_up(button);
            }
        }
    }

    /// Whether a program has the mouse driver in use, for the page to
    /// capture the mouse.
    pub fn mouse_installed(&self) -> bool {
        self.cpu.bus.mouse.installed
    }

    /// Whether the page hides the browser's pointer over the picture, as
    /// the rust-dos program does with the host's
    /// (`video::overlay::hides_host_pointer`): the built-in Windows'
    /// cursor is drawn where the mouse is, or a program hid Windows'
    /// cursor. The settings window keeps the browser's.
    pub fn hides_pointer(&self) -> bool {
        !self.ui.is_open() && video::overlay::hides_host_pointer(&self.cpu.bus)
    }

    /// Whether holding the right button still opens the settings window
    /// (`mouse_menu_hold`).
    pub fn mouse_menu_hold(&self) -> bool {
        self.settings.mouse_menu_hold
    }

    /// The mouse moved to (`x`, `y`) on the screen, in its pixels.
    /// The captured mouse moved by (`dx`, `dy`) screen pixels: the driver's
    /// cursor stops at the edges, but its mickeys don't.
    pub fn mouse_move_by(&mut self, dx: f64, dy: f64) {
        let (dx, dy) = video::overlay::frame_motion_to_mouse(&self.cpu.bus, &self.screen, (dx, dy));
        let (dx, dy) = self.settings.mouse_motion(dx, dy);
        self.cpu.bus.mouse.move_by(dx, dy);
    }

    pub fn mouse_move(&mut self, x: f64, y: f64) {
        let (vx, vy) = video::overlay::frame_to_mouse(&self.cpu.bus, &self.screen, (x as i32, y as i32));
        self.cpu.bus.mouse.set_position(vx, vy);
    }

    /// The gamepad in `slot` (0 or 1) for the game port, as the Gamepad
    /// API has it with the standard mapping: `axes` its left and right
    /// sticks' x and y, and `buttons` bits 0-3 for A, B, X and Y and 4-7
    /// for the D-pad's up, down, left and right. Not `connected`, the slot
    /// is empty. At rest while the machine waits.
    pub fn set_gamepad(&mut self, slot: u8, connected: bool, axes: Vec<f32>, buttons: u32) {
        let pad = connected.then(|| {
            if self.paused || self.ui.pauses_machine() {
                return PadState::default();
            }
            let axis = |i: usize| axes.get(i).copied().filter(|a| a.is_finite()).unwrap_or(0.0);
            PadState { axes: [axis(0), axis(1), axis(2), axis(3)], buttons: buttons as u16 }
        });
        self.cpu.bus.joystick.set_pad(slot as usize, pad);
    }

    /// A mouse button (`MouseEvent.button`: 0 left, 1 middle, 2 right)
    /// went down or up.
    pub fn mouse_button(&mut self, button: u8, down: bool) {
        let index = match button {
            0 => 0,
            2 => 1,
            1 => 2,
            _ => return,
        };
        if down {
            self.cpu.bus.mouse.button_down(index);
        } else {
            self.cpu.bus.mouse.button_up(index);
        }
    }

    // ------------------------------------------------------------------
    // Drives
    // ------------------------------------------------------------------

    /// Make C: a new, empty hard disk of `megabytes` MB, in place of what
    /// was there.
    pub fn format_c(&mut self, megabytes: u32) -> Result<(), JsError> {
        let disk = DiskImage::blank_hard_disk(C_IMAGE, (megabytes as u64) << 20, Some(disk::DEFAULT_LABEL))
            .map_err(|e| JsError::new(&e))?;
        self.cpu.bus.mount_disk_image(DRIVE_C, disk, MountOptions::default()).map_err(|e| JsError::new(&e))
    }

    /// Start a disk or CD image of `size` bytes, zeros until `write_image`
    /// fills them in, for `mount_image`. `stored` is how many bytes the
    /// page knows it will fill in one piece at a time (C: as the browser
    /// keeps it), or 0: the module's memory grows for them at once.
    pub fn begin_image(&mut self, size: f64, stored: f64) {
        self.staged = Some(MemoryImage::new(size as u64));
        make_room(stored as u64);
    }

    /// Fill in bytes of the image `begin_image` started, from `offset` on.
    pub fn write_image(&mut self, offset: f64, data: &[u8]) -> Result<(), JsError> {
        let image = self.staged.as_mut().ok_or_else(|| JsError::new("No image started"))?;
        if data.len() > diskimage::CHUNK {
            make_room(data.len() as u64);
        }
        match image.write_at(offset as u64, data) {
            true => Ok(()),
            false => Err(JsError::new("Past the end of the image")),
        }
    }

    /// Mount the image `begin_image` started as `drive` (0 is A:), in place
    /// of what is there. `name` is its file name, which with the contents
    /// tells what kind of image it is unless `kind` ("floppy", "hdd" or
    /// "cdrom") says.
    pub fn mount_image(&mut self, drive: u8, name: &str, kind: &str) -> Result<(), JsError> {
        let data = self.staged.take().ok_or_else(|| JsError::new("No image started"))?;
        let kind = match kind {
            "floppy" => DriveKind::Floppy,
            "cdrom" => DriveKind::CdRom,
            _ => DriveKind::HardDisk,
        };
        let opts = MountOptions { kind, ..MountOptions::default() };
        self.cpu.bus.mount_memory_image(drive, name, data, opts).map_err(|e| JsError::new(&e))?;
        self.drives_changed(&format!("{} is in drive {}:", name, drive_letter(drive)));
        Ok(())
    }

    /// Read the `[drives]` of the rust-dos.conf `text` of the `?zip=`
    /// archive `name`, whose files are `paths` (`/`-separated, from the
    /// archive's top, where the configuration file is), followed by the
    /// folders it lists, each with a `/` at the end. Returns the
    /// indices in `paths` of the files the drives need, which the page
    /// hands over with `add_archive_file` before `mount_archive_drives`:
    /// the images the lines name, and the files beside a CUE sheet.
    pub fn plan_archive_drives(&mut self, name: &str, text: &str, paths: Vec<String>) -> Vec<u32> {
        let (drives, wanted) = ArchiveDrives::plan(name, text, &paths);
        self.archives.push(drives);
        wanted.into_iter().map(|i| i as u32).collect()
    }

    /// The drive letters that the automount folder of a `?zip=` archive
    /// with the files and folders `paths` (as `plan_archive_drives` takes
    /// them) takes, which a `?dir=` directory is then not given.
    pub fn automount_drives(paths: Vec<String>) -> Vec<u8> {
        archive_drives::automount_drives(&paths).into_iter().collect()
    }

    /// The contents of the archive's file `path`, one that
    /// `plan_archive_drives` or `more_archive_files` asked for, with its
    /// DOS `time` and `date` in the archive.
    pub fn add_archive_file(&mut self, path: &str, data: Vec<u8>, time: u16, date: u16) {
        if let Some(drives) = self.archives.last() {
            drives.add(path, data, (time, date));
        }
    }

    /// The indices in `plan_archive_drives`'s paths of more files the
    /// drives need, now that those it asked for are here (an image that
    /// is a CUE sheet by its contents needs its tracks). The page hands
    /// these over too, and asks again until none is left.
    pub fn more_archive_files(&mut self) -> Vec<u32> {
        let Some(drives) = self.archives.last_mut() else {
            return Vec::new();
        };
        drives.more().into_iter().map(|i| i as u32).collect()
    }

    /// The archive's folders that `plan_archive_drives` makes drives of
    /// (`/`-separated, from its top), whose changes the page keeps
    /// (`keep_archive_folder`).
    pub fn archive_folders(&self) -> Vec<String> {
        self.archives.last().map_or_else(Vec::new, ArchiveDrives::folders)
    }

    /// The changes the page keeps by `scope` for the archive's folder
    /// `folder` (one of `archive_folders`): each [path, contents or null
    /// for a folder, date in milliseconds since 1970], as `mount_dir`
    /// takes them. Its drive starts with them, and `take_dir_changes`
    /// gives its changes by `scope`, as a server directory's.
    pub fn keep_archive_folder(&mut self, folder: &str, scope: &str, saved: js_sys::Array) {
        let saved = kept_of(&saved);
        if let Some(drives) = self.archives.last_mut() {
            drives.keep(folder, scope, saved);
        }
    }

    /// Mount the drives that `plan_archive_drives` read, in place of what
    /// is in them. Returns JSON: `mounted`, a message for each drive;
    /// `taken`, the paths of the archive's files that the drives took,
    /// which aren't copied to C:; `dirs`, the folder drives whose changes
    /// the page keeps, each {drive, scope}; and `warnings`, for
    /// the lines that can't be used, the drives that couldn't be mounted
    /// among them.
    pub fn mount_archive_drives(&mut self) -> String {
        // The drives that an earlier archive's images are in.
        let held: std::collections::BTreeSet<u8> = match self.archives.split_last() {
            Some((_, earlier)) => earlier.iter().flat_map(|a| a.drives.iter().copied()).collect(),
            None => return "{}".to_string(),
        };
        let Some(drives) = self.archives.last_mut() else { return "{}".to_string() };
        let had_boot = self.cpu.bus.disk.boot_drive();
        let out = drives.mount(&mut self.cpu, &held, &self.dir_drives.keys().copied().collect());
        let mut warnings = drives.warnings.clone();
        // A drive mounted with -boot boots when the machine starts: on a
        // running one, it waits for BOOT.
        if self.started
            && let Some(drive) = self.cpu.bus.disk.boot_drive().filter(|&d| Some(d) != had_boot)
        {
            warnings.push(format!(
                "drive {} isn't booted: -boot applies when the machine starts; BOOT starts \
                 the drive's system",
                disk::drive_name(drive)
            ));
        }
        let mut dirs = Vec::new();
        for (drive, dir) in out.dirs {
            self.drop_dir(drive);
            dirs.push(serde_json::json!({ "drive": drive, "scope": dir.scope }));
            self.dir_drives.insert(drive, dir);
        }
        if let Some(last) = out.messages.last() {
            let last = last.clone();
            self.drives_changed(&last);
        }
        serde_json::json!({
            "mounted": out.messages,
            "taken": out.taken,
            "dirs": dirs,
            "warnings": warnings,
        })
        .to_string()
    }

    /// Take the disk out of `drive`.
    pub fn unmount(&mut self, drive: u8) -> Result<(), JsError> {
        self.cpu.bus.unmount_drive(drive).map_err(|e| JsError::new(&e))?;
        self.drop_dir(drive);
        self.drives_changed(&format!("Drive {}: is empty", drive_letter(drive)));
        Ok(())
    }

    /// The mounted drives, as JSON: for each its letter, type (as
    /// `DriveKind::name` has it), label, image file name, size in bytes and
    /// whether it is read-only.
    pub fn drives(&self) -> String {
        let disk = &self.cpu.bus.disk;
        let drives: Vec<_> = disk
            .mounted_drives()
            .into_iter()
            .map(|info| {
                let size = disk.bios_image(info.drive).map_or(0, |image| image.sectors() * diskimage::SECTOR_SIZE as u64);
                serde_json::json!({
                    "drive": info.drive,
                    "letter": info.letter().to_string(),
                    "kind": info.kind.name(),
                    "label": info.label,
                    // A server directory's is the page's to show.
                    "image": info
                        .image
                        .filter(|_| !self.dir_drives.contains_key(&info.drive))
                        .map(|path| self.image_name(&path)),
                    "size": size,
                    "read_only": info.read_only,
                })
            })
            .collect();
        serde_json::Value::from(drives).to_string()
    }

    /// An image's name as the drives show it: an archive's by its file
    /// name, as a picked image's.
    fn image_name(&self, path: &Path) -> String {
        match self.archives.iter().find_map(|drives| drives.shown(path)) {
            Some(shown) => shown.rsplit('/').next().unwrap_or_default().to_string(),
            None => path.display().to_string(),
        }
    }

    /// Whether an image of `bytes` bytes has the size of a floppy disk's,
    /// which is what makes it one.
    pub fn is_floppy_size(bytes: f64) -> bool {
        diskimage::floppy_geometry(bytes as u64).is_some()
    }

    /// Bytes in each piece of an image, as `written_chunks` and
    /// `image_chunk` count them.
    pub fn chunk_size() -> u32 {
        diskimage::CHUNK as u32
    }

    /// The pieces of `drive`'s image written since the last call, by
    /// number, for the page to save.
    pub fn written_chunks(&self, drive: u8) -> Vec<u32> {
        self.cpu.bus.disk.bios_image(drive).map_or_else(Vec::new, |image| {
            image.take_written().into_iter().map(|i| i as u32).collect()
        })
    }

    /// The size in bytes of `drive`'s image, if it is a disk image held in
    /// memory (else 0).
    pub fn image_size(&self, drive: u8) -> f64 {
        let image = self.cpu.bus.disk.bios_image(drive);
        image.and_then(|image| image.memory().map(|memory| memory.len() as f64)).unwrap_or(0.0)
    }

    /// The piece `index` of `drive`'s image, or nothing if it is zeros.
    pub fn image_chunk(&self, drive: u8, index: u32) -> Option<Vec<u8>> {
        let image = self.cpu.bus.disk.bios_image(drive)?;
        let memory = image.memory()?;
        memory.chunk(index as usize).map(<[u8]>::to_vec)
    }

    /// The DOS paths on C: of the files at the relative paths `paths`
    /// ("Keen 4/KEEN4E.EXE"): each name in a directory made an 8.3 name
    /// with the others there, as host directories' long names are (see
    /// `disk::short_names`), so the same files always get the same names.
    pub fn dos_paths(paths: Vec<String>) -> Vec<String> {
        let split = |path: &str| -> Vec<String> {
            path.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").map(str::to_string).collect()
        };
        // Each directory's entries, by the directory's path.
        let mut dirs: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
        for path in &paths {
            let parts = split(path);
            for depth in 0..parts.len() {
                let entries = dirs.entry(parts[..depth].to_vec()).or_default();
                if !entries.contains(&parts[depth]) {
                    entries.push(parts[depth].clone());
                }
            }
        }
        let mut short: HashMap<(Vec<String>, String), String> = HashMap::new();
        for (dir, mut entries) in dirs {
            entries.sort_by_key(|name| name.to_ascii_uppercase());
            for (name, dos) in entries.iter().zip(disk::short_names(&entries)) {
                short.insert((dir.clone(), name.clone()), dos);
            }
        }
        paths
            .iter()
            .map(|path| {
                let parts = split(path);
                (0..parts.len())
                    .map(|depth| short[&(parts[..depth].to_vec(), parts[depth].clone())].as_str())
                    .collect::<Vec<_>>()
                    .join("\\")
            })
            .collect()
    }

    /// Put a file on C: at the DOS path `path` (see `dos_paths`), dated
    /// `time` and `date` as DOS dates files, making the directories on its
    /// way and replacing a file that is there. `long` is the relative path
    /// that `path` was made from ("Keen 4/KEEN4E.EXE"): the file and the
    /// directories keep the DOS names `path` gives them, and Windows
    /// programs see the names `long` gives them where these differ, case
    /// included. A `long` with another number of names than `path` gives
    /// none.
    pub fn put_file(
        &mut self,
        path: &str,
        long: &str,
        data: &[u8],
        time: u16,
        date: u16,
    ) -> Result<(), JsError> {
        let volume = self.cpu.bus.disk.fat_volume(DRIVE_C).ok_or_else(|| JsError::new("C: is not a disk image"))?;
        let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
        // The names as `dos_paths` takes them apart.
        let longs: Vec<&str> = long
            .split(['/', '\\'])
            .filter(|p| !p.is_empty() && *p != "." && *p != "..")
            .collect();
        let longs = if longs.len() == parts.len() {
            longs
        } else {
            parts.clone()
        };
        if data.len() > diskimage::CHUNK
            && let Some(image) = self.cpu.bus.disk.bios_image(DRIVE_C)
        {
            // The module never gives memory back, so make no more room
            // than C: can still take up: the file may not fit on it.
            make_room(unused_bytes(&image).min(data.len() as u64));
        }
        volume
            .put_file_as(&parts, &longs, data, time, date)
            .map_err(|code| {
                JsError::new(&match code {
                    0x27 => format!("C: is full: no room for {}", path),
                    0x03 => format!("C:\\{}: not a name DOS takes", path),
                    _ => format!("C:\\{}: can't be written (DOS error {:02X}h)", path, code),
                })
            })
    }

    /// The size, time and date of the file at the DOS path `path` on C:
    /// (as `put_file` takes it), or nothing if there is no file there.
    pub fn file_stamp(&self, path: &str) -> Option<Vec<u32>> {
        let volume = self.cpu.bus.disk.fat_volume(DRIVE_C)?;
        let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return None;
        }
        match volume.find(&parts) {
            Ok(entry) if !entry.is_dir() => {
                Some(vec![entry.size, u32::from(entry.time), u32::from(entry.date)])
            }
            _ => None,
        }
    }

    /// Every file and directory on C:, as JSON (saves.js):
    /// `[{path, long, dir, size, time, date}]`, each path a DOS path as
    /// `put_file` takes it and `long` the same path with the long names
    /// where there are, as `put_file`'s `long`, a directory before what
    /// it holds. A directory that can't be read has an `error` and none of
    /// what it holds.
    pub fn c_files(&self) -> Result<String, JsError> {
        let volume = self.cpu.bus.disk.fat_volume(DRIVE_C).ok_or_else(|| JsError::new("C: is not a disk image"))?;
        let mut out = Vec::new();
        let mut dirs = vec![(Vec::<String>::new(), Vec::<String>::new())];
        while let Some((dir, long_dir)) = dirs.pop() {
            let parts: Vec<&str> = dir.iter().map(String::as_str).collect();
            let entries = match volume.list(&parts) {
                Ok(entries) => entries,
                Err(code) => {
                    out.push(serde_json::json!({
                        "path": dir.join("\\"),
                        "long": long_dir.join("/"),
                        "dir": true,
                        "error": format!("C:\\{} can't be read (DOS error {:02X}h)", dir.join("\\"), code),
                    }));
                    continue;
                }
            };
            for entry in entries {
                if entry.name == "." || entry.name == ".." {
                    continue;
                }
                let mut path = dir.clone();
                path.push(entry.name.clone());
                let mut long = long_dir.clone();
                long.push(entry.long_name.clone().unwrap_or_else(|| entry.name.clone()));
                out.push(serde_json::json!({
                    "path": path.join("\\"),
                    "long": long.join("/"),
                    "dir": entry.is_dir(),
                    "size": entry.size,
                    "time": entry.time,
                    "date": entry.date,
                }));
                if entry.is_dir() {
                    dirs.push((path, long));
                }
            }
        }
        Ok(serde_json::Value::from(out).to_string())
    }

    /// The contents of the file at the DOS path `path` on C:, or nothing
    /// if there is no file there.
    pub fn read_c_file(&self, path: &str) -> Option<Vec<u8>> {
        let volume = self.cpu.bus.disk.fat_volume(DRIVE_C)?;
        let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
        let entry = volume.find(&parts).ok().filter(|entry| !entry.is_dir() && !parts.is_empty())?;
        let mut data = vec![0; entry.size as usize];
        let read = volume.read(&entry, 0, &mut data).ok()?;
        (read == data.len()).then_some(data)
    }

    /// Delete the file at the DOS path `path` on C:, or with `dir` the
    /// empty directory there.
    pub fn remove_c(&mut self, path: &str, dir: bool) -> Result<(), JsError> {
        self.remove_on_c(path, dir).map_err(|message| JsError::new(&message))
    }

    /// `remove_c`, with the reason it failed as text.
    fn remove_on_c(&mut self, path: &str, dir: bool) -> Result<(), String> {
        let volume = self.cpu.bus.disk.fat_volume(DRIVE_C).ok_or("C: is not a disk image")?;
        let parts: Vec<&str> = path.split('\\').filter(|p| !p.is_empty()).collect();
        let result = if dir { volume.rmdir(&parts) } else { volume.remove(&parts) };
        result.map_err(|code| format!("C:\\{} can't be deleted (DOS error {:02X}h)", path, code))
    }

    /// Mount the directory on a web server that `index` lists (the text of
    /// its rust-dos-index.json, see `mount_listing`) as the drive `drive`,
    /// named `label` (`dir_drives`). Its files are downloaded as programs
    /// open them: `fetch` is called with a file's path in the index and
    /// gives its contents as a Uint8Array, or null if they couldn't be
    /// downloaded, before it returns. The drive's changes are those the
    /// page kept by `scope` (the directory's address): `saved` lists them,
    /// each as [path, contents or null for a folder, date in milliseconds
    /// since 1970]. Returns the number of files.
    pub fn mount_dir(
        &mut self,
        drive: u8,
        label: &str,
        index: &str,
        fetch: js_sys::Function,
        scope: &str,
        saved: js_sys::Array,
    ) -> Result<u32, JsError> {
        let fetch: Fetch = Rc::new(move |path: &str| {
            let data = fetch.call1(&JsValue::NULL, &JsValue::from_str(path)).ok()?;
            data.dyn_ref::<js_sys::Uint8Array>()
                .map(js_sys::Uint8Array::to_vec)
        });
        let saved = kept_of(&saved);
        let count = self
            .mount_listing(drive, label, index, fetch, scope, saved)
            .map_err(|e| JsError::new(&e))?;
        self.drives_changed(&format!("{} is drive {}:", label, drive_letter(drive)));
        Ok(count as u32)
    }

    /// The changes to the server directories' drives since the last call,
    /// for the page to keep: each [scope, key, path, contents, date], the
    /// key the path in lower case, which the page keeps it by, contents
    /// and date null for a folder, and path null where the entry is gone.
    pub fn take_dir_changes(&mut self) -> js_sys::Array {
        let mut changes = std::mem::take(&mut self.dir_changes);
        for dir in self.dir_drives.values() {
            changes.extend(dir.upper.changes().into_iter().map(|c| (dir.scope.clone(), c)));
        }
        changes
            .into_iter()
            .map(|(scope, change)| {
                let (name, data, time) = match change.now {
                    None => (JsValue::NULL, JsValue::NULL, JsValue::NULL),
                    Some(Kept { name, file: None }) => (name.into(), JsValue::NULL, JsValue::NULL),
                    Some(Kept { name, file: Some((data, time)) }) => (
                        name.into(),
                        js_sys::Uint8Array::from(&data[..]).into(),
                        time.into(),
                    ),
                };
                js_sys::Array::of5(&scope.into(), &change.key.into(), &name, &data, &time)
            })
            .collect()
    }

    /// What the server directory's drive `drive` has changed now, files
    /// and folders: each [path, contents, date], contents and date null
    /// for a folder, as `mount_dir` takes them. Empty for a drive that
    /// isn't a server directory's.
    pub fn dir_entries(&self, drive: u8) -> js_sys::Array {
        let Some(dir) = self.dir_drives.get(&drive) else {
            return js_sys::Array::new();
        };
        dir.upper
            .entries()
            .into_iter()
            .map(|entry| {
                let (data, time) = match entry.file {
                    None => (JsValue::NULL, JsValue::NULL),
                    Some((data, time)) => (js_sys::Uint8Array::from(&data[..]).into(), time.into()),
                };
                js_sys::Array::of3(&entry.name.into(), &data, &time)
            })
            .collect()
    }

    /// Put `entries` ([path, contents or null for a folder, date in
    /// milliseconds since 1970], as `mount_dir` takes them) in place of
    /// what programs changed on the server directory's drive `drive`, and
    /// mount it again over the same files of the server. The next
    /// `take_dir_changes` gives the differences for the page to keep.
    /// Mounting the drive again closes the files programs have open on it
    /// (`dir_files_open`).
    pub fn dir_replace(&mut self, drive: u8, entries: js_sys::Array) -> Result<(), JsError> {
        let entries = kept_of(&entries);
        self.replace_dir(drive, entries)
            .map_err(|e| JsError::new(&e))?;
        self.drives_changed(&format!(
            "{}: has the imported changes",
            drive_letter(drive)
        ));
        Ok(())
    }

    /// How many files programs have open on the drive `drive`, which
    /// `dir_replace` would close.
    pub fn dir_files_open(&self, drive: u8) -> u32 {
        self.cpu.bus.disk.files_open_on(drive) as u32
    }

    /// Whether the contents of the file at `path` in the index of the
    /// directory in `drive` are here already: true for no such file or
    /// drive, which has nothing to fetch.
    pub fn dir_has(&self, drive: u8, path: &str) -> bool {
        self.dir_drives.get(&drive).is_none_or(|dir| dir.server.has(path))
    }

    /// The contents of the file at `path` in the index of the directory
    /// in `drive`, which the page fetched before a program opened it.
    /// Returns whether they were taken.
    pub fn dir_put(&mut self, drive: u8, path: &str, data: Vec<u8>) -> bool {
        self.dir_drives.get(&drive).is_some_and(|dir| dir.server.put(path, data))
    }

    /// How many files of the directory in `drive` had to be downloaded
    /// when a program opened them.
    pub fn dir_fetched(&self, drive: u8) -> u32 {
        self.dir_drives.get(&drive).map_or(0, |dir| dir.server.fetched())
    }
}

impl Machine {
    /// Press or let go of the next key of `type_text`'s, once the program
    /// has read the one before. A save state loaded since the last key
    /// ends the typing, as the player pressing a key does: its waits
    /// belong to the clock from before.
    fn type_next(&mut self) {
        let now = self.cpu.bus.clock.now_ns();
        let back = now < self.typed_at;
        self.typed_at = now;
        if back {
            self.stop_typing();
        } else if let Some(typing) = &mut self.typing
            && typing.step(&mut self.cpu) == autoinput::Status::Done
        {
            self.typing = None;
        }
    }

    /// Stop typing `type_text`'s text, letting go of the keys it holds.
    fn stop_typing(&mut self) {
        if let Some(mut typing) = self.typing.take() {
            typing.stop(&mut self.cpu);
        }
    }

    /// Mount the files that `index` lists as `drive` (see `mount_dir`),
    /// each fetched with `fetch` when it is first read, with the changes
    /// `saved` over them. The index is JSON:
    ///
    /// ```json
    /// {"files": [{"path": "Saves/Game One.sav", "size": 1234,
    ///             "time": "1993-05-12T14:30:00"}],
    ///  "dirs": ["Empty Dir"]}
    /// ```
    ///
    /// Paths are relative, with `/` between names; long names get DOS
    /// names as a folder's do on the host, and stay the long names Windows
    /// programs see. `time` is the local time the file was last changed,
    /// which DOS shows. `dirs` lists the directories with no files in
    /// them, which the files' paths don't make. Returns the number of
    /// files.
    fn mount_listing(
        &mut self,
        drive: u8,
        label: &str,
        index: &str,
        fetch: Fetch,
        scope: &str,
        saved: Vec<Kept>,
    ) -> Result<usize, String> {
        let index: serde_json::Value =
            serde_json::from_str(index).map_err(|e| format!("The index isn't JSON: {e}"))?;
        let files = index
            .get("files")
            .and_then(|f| f.as_array())
            .ok_or("The index has no \"files\" list")?;
        let mut listed = Vec::new();
        for (i, file) in files.iter().enumerate() {
            let path = file.get("path").and_then(|p| p.as_str());
            let size = file.get("size").and_then(|s| s.as_u64());
            let (Some(path), Some(size)) = (path, size) else {
                return Err(format!("File {} of the index has no path or size", i + 1));
            };
            let stamp = file
                .get("time")
                .and_then(|t| t.as_str())
                .map_or((0, DOS_EPOCH), dos_stamp);
            listed.push((path.to_string(), size, stamp));
        }
        let dirs: Vec<String> = match index.get("dirs") {
            Some(dirs) => dirs
                .as_array()
                .ok_or("The index's \"dirs\" isn't a list")?
                .iter()
                .map(|d| {
                    d.as_str()
                        .map(str::to_string)
                        .ok_or("The index's \"dirs\" has an entry that isn't a path")
                })
                .collect::<Result<_, _>>()?,
            None => Vec::new(),
        };
        let server = Server::new(listed, dirs, fetch);
        let count = server.len();
        let mut dir = DirDrive::new(scope, server, Upper::restored(saved));
        dir.opts.label = Some(label.to_string());
        self.mount_dir_drive(drive, &dir)?;
        self.drop_dir(drive);
        self.dir_drives.insert(drive, dir);
        Ok(count)
    }

    /// Mount the layers of `dir` as the drive `drive`.
    fn mount_dir_drive(&mut self, drive: u8, dir: &DirDrive) -> Result<(), String> {
        dir.mount(&mut self.cpu, drive)
    }

    /// Put `entries` in place of the changes the server directory's drive
    /// `drive` has, over the same server files, and mount it again. The
    /// changes it had that the page hasn't taken wait for the next
    /// `take_dir_changes`, and the differences come after them, so the
    /// page keeps what `entries` are. The current directories stay.
    fn replace_dir(&mut self, drive: u8, entries: Vec<Kept>) -> Result<(), String> {
        let old = self
            .dir_drives
            .get(&drive)
            .ok_or_else(|| format!("{}: isn't a server directory's drive", drive_letter(drive)))?;
        let pending = old.upper.changes();
        let scope = old.scope.clone();
        self.dir_changes
            .extend(pending.into_iter().map(|c| (scope.clone(), c)));
        let mut dir = DirDrive::over(
            &scope,
            old.server.clone(),
            Upper::replacing(&old.upper, entries),
        );
        dir.opts = old.opts.clone();
        let current = self.cpu.bus.disk.current_directories();
        self.mount_dir_drive(drive, &dir)?;
        self.cpu.bus.disk.set_current_directories(&current);
        self.dir_drives.insert(drive, dir);
        Ok(())
    }

    /// `drive` is no longer a server directory's: its changes not taken
    /// yet wait for the page's next `take_dir_changes`.
    fn drop_dir(&mut self, drive: u8) {
        if let Some(dir) = self.dir_drives.remove(&drive) {
            let changes = dir.upper.changes();
            self.dir_changes
                .extend(changes.into_iter().map(|c| (dir.scope.clone(), c)));
        }
    }

    /// Hand `action` the settings window, and the machine as its host.
    fn with_ui<T>(&mut self, action: impl FnOnce(&mut ConfigUi, &mut PageHost) -> T) -> T {
        let mut host = PageHost {
            cpu: &mut self.cpu,
            pacer: &mut self.pacer,
            settings: &mut self.settings,
            hardware: &mut self.hardware,
            saved: &mut self.saved,
            requests: &mut self.requests,
            shaders: self.shaders,
            games: &mut self.games,
            game: &mut self.game,
            states: &mut self.states,
            slot: &mut self.slot,
            picture: &self.picture,
            held: &mut self.held,
        };
        action(&mut self.ui, &mut host)
    }

    /// The shader the picture is drawn with.
    fn shown_shader(&self) -> Shader {
        if self.shaders { self.settings.shader } else { Shader::None }
    }

    /// The upscaler the picture is drawn with.
    fn shown_upscaler(&self) -> Upscaler {
        if self.shaders { self.settings.upscaler } else { Upscaler::None }
    }

    /// Show the settings window, if it is open, the drives as they are now,
    /// and what happened to them.
    fn drives_changed(&mut self, message: &str) {
        if self.ui.is_open() {
            self.with_ui(|ui, host| ui.drives_changed(&*host, message));
        }
    }

    /// Render the video card's picture where it changed and put the
    /// cursors and the settings window on top. Returns whether the screen
    /// changed.
    fn render(&mut self) -> bool {
        if self.last_blink.elapsed() >= BLINK {
            self.cursor_visible = !self.cursor_visible;
            self.last_blink = Instant::now();
            // Blinking characters keep the cursor's time.
            self.cpu.bus.vga.set_blink(self.cursor_visible);
        }
        let upscales = self.shown_upscaler() != Upscaler::None;
        let bus = &mut self.cpu.bus;
        // The CRTC picks up the Start Address the program flipped to at the
        // vertical retraces that passed.
        bus.sync_display();
        let (width, height) = video::frame_size(bus);
        if self.picture.resize(width, height) {
            bus.vga.request_repaint();
        }
        let base_rows = if bus.vga.dirty {
            let rows = video::render_screen_rows(&mut self.picture, bus);
            bus.vga.clear_dirty();
            rows
        } else {
            0..0
        };
        self.screen.track_overlays(upscales);
        // A ReelMagic card's film.
        let film = bus.sync_film().is_some();
        let overlay_rows = if film
            || self.ui.is_open()
            || self.ui.overlay_shown()
            || !self.osd.is_empty()
        {
            0..height as usize
        } else {
            video::overlay::cursor_rows(&self.picture, bus, self.cursor_visible)
        };
        let candidates = self.composition.restore(
            &mut self.screen,
            &self.picture,
            base_rows.clone(),
            overlay_rows,
            self.settings.monochrome,
        );
        if film {
            video::film::draw(&mut self.screen, bus);
        }
        video::overlay::draw_cursors(&mut self.screen, bus, self.cursor_visible);
        video::mono::apply_rows(
            &mut self.screen,
            self.settings.monochrome,
            candidates.clone(),
        );
        if self.ui.is_open() {
            self.ui.set_mixer_status(bus.mixer.muted, bus.mixer.take_peaks());
        }
        if self.ui.is_open() || self.ui.overlay_shown() {
            self.ui.set_stats(self.stats.view());
        }
        let size = (self.screen.width as usize, self.screen.height as usize);
        self.ui.set_zoom(rust_dos::config_ui::zoom(size, (1.0, 1.0), self.settings.ui_scale));
        self.ui.draw(&mut self.screen);
        self.ui.draw_overlay(&mut self.screen);
        if !self.osd.is_empty() {
            let osd = &mut self.osd;
            rust_dos::config_ui::zoomed(&mut self.screen, self.ui.zoom(), |screen| {
                osd.draw(screen)
            });
        }
        let same_size =
            (self.next.width, self.next.height) == (self.screen.width, self.screen.height);
        let screen_rows = if !same_size {
            0..height as usize
        } else {
            video::changed_rows_in(
                &self.next.rgba,
                &self.screen.rgba,
                width as usize * 4,
                candidates.clone(),
            )
            .unwrap_or(0..0)
        };
        let shader_changed = if upscales {
            let (visible, shader_changed, _) = self.upscaler_input.prepare_rows(
                &self.screen,
                Some(&self.picture),
                self.settings.monochrome,
                base_rows,
                candidates,
            );
            self.upscaler_overlay = visible;
            shader_changed
        } else {
            self.upscaler_input.invalidate();
            self.upscaler_overlay = false;
            false
        };
        if same_size && screen_rows.is_empty() && self.composed {
            return shader_changed;
        }
        // The persistent composition keeps coverage; this snapshot is
        // only the bytes last published to the page.
        self.next.resize(width, height);
        self.next.copy_rows_from(&self.screen, screen_rows);
        self.composed = true;
        true
    }
}

/// The settings window's way to the machine, and to the page.
struct PageHost<'m> {
    cpu: &'m mut Cpu,
    pacer: &'m mut Pacer,
    settings: &'m mut Settings,
    hardware: &'m mut Hardware,
    saved: &'m mut Saved,
    requests: &'m mut Requests,
    /// Whether the page draws with WebGL 2 (`Machine::set_shaders_available`).
    shaders: bool,
    games: &'m mut BTreeMap<String, String>,
    game: &'m mut Option<ActiveGame>,
    /// The save states, the slot the hotkeys use, and the picture a
    /// state saved now has.
    states: &'m mut BTreeMap<String, Vec<u8>>,
    slot: &'m mut u8,
    picture: &'m Frame,
    held: &'m mut HashMap<String, PcKey>,
}

impl PageHost<'_> {
    /// The key a slot's state has: the game's slots, or the machine's
    /// without one.
    fn state_key(&self, slot: u8) -> String {
        format!("{}/{}", self.game.as_ref().map_or("dos", |g| g.id.as_str()), slot)
    }

    /// Save the machine to slot `slot`. A booted system's state is only
    /// whole with its disks, which the browser's slots don't keep.
    fn save_slot(&mut self, slot: u8) -> Result<String, String> {
        if self.cpu.bus.boot.is_some() {
            return Err("A booted system's state needs its disks, which the browser can't keep with it".to_string());
        }
        let hardware = self.hardware.settings(self.settings);
        let game = self.game.as_ref().map(|g| (g.id.as_str(), g.name.as_str()));
        let header = slots::header(self.cpu, &hardware, game);
        let data = slots::encode(&header, &slots::thumbnail(self.picture), &savestate::machine::save_to_file(self.cpu));
        let key = self.state_key(slot);
        self.states.insert(key.clone(), data);
        self.requests.states.insert(key);
        *self.slot = slot;
        Ok(format!("Saved to slot {}", slot))
    }

    /// Load slot `slot`: the hardware it was saved with first, then the
    /// machine, with the memory size it has. A load that fails
    /// puts back the settings and hardware from before it, and the machine
    /// as it was.
    fn load_slot(&mut self, slot: u8) -> Result<String, String> {
        let data = self.states.get(&self.state_key(slot)).ok_or("empty")?;
        let (header, state) = slots::decode(data)?;
        let hardware = slots::loaded_settings(&header, self.settings)?;
        // A failed `machine::load` puts the machine back by itself; the
        // machine from before is needed only when the hardware changes, to
        // put that back too.
        let (old_settings, old_hardware) = (self.settings.clone(), self.hardware.clone());
        let changes = hardware != old_settings || self.hardware.differs(&hardware);
        let before = changes.then(|| savestate::machine::save(self.cpu));
        if let Err(e) = self.apply(&hardware) {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", e));
        }
        if self.hardware.differs(self.settings) {
            for warning in self.hardware.apply(self.cpu, self.settings) {
                self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
            }
        }
        if let Err(e) = savestate::machine::load(self.cpu, &state) {
            if let Some(before) = before {
                if let Err(e) = self.apply(&old_settings) {
                    self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", e));
                }
                savestate::machine::roll_back(self.cpu, self.hardware, &old_hardware, &old_settings, &before);
            }
            return Err(e.to_string());
        }
        // `loaded_settings` leaves `memsize` unset only where the state's
        // size is the default for its hardware.
        self.cpu.bus.memory_derived = hardware.memsize.is_none();
        // The state's time stamp counter goes on at this machine's speed.
        self.cpu.set_tsc_speed(self.settings.cycles);
        self.pacer.rebase(&mut self.cpu.bus, Instant::now());
        *self.slot = slot;
        Ok(format!("Loaded slot {}: {}", slot, describe_state(&header)))
    }

    /// Launch the game `id`: its settings over these, and the commands that
    /// start it. The browser has no host directories for its drives.
    fn start_game(&mut self, id: &str) -> Result<String, String> {
        if let Some(previous) = self.game.take() {
            self.end_game(previous);
        }
        let text = self.games.get(id).cloned().ok_or_else(|| format!("No game {}", id))?;
        let base = self.settings.clone();
        let prepared = games::prepare(id, &base, &text, Path::new("/"), None)?;
        for warning in &prepared.warnings {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: games/{}.conf: {}", id, warning));
        }
        if !prepared.drives.is_empty() {
            self.cpu.bus.log_string("[CONFIG] Warning: a game's [drives] has no host directories in the browser");
        }
        // The page's settings, Display Properties' pick in them, are what
        // the profile is laid over.
        let kept = self.cpu.bus.win32.depth_picked;
        if let Err(e) = self.apply(&prepared.settings) {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", e));
        }
        if let Some(e) = rust_dos::hardware::resize_memory(self.cpu, &prepared.settings.memory()) {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: games/{}.conf: {}", id, e));
        }
        let saved = rust_dos::hardware::profile_started(
            self.cpu,
            &prepared.settings,
            &self.saved.settings,
            kept,
            prepared.own_win32_depth,
        );
        let programs_before = self.cpu.programs_loaded;
        let registry = prepared.registry.as_deref();
        for warning in games::start(self.cpu, &prepared.install, registry) {
            let line = format!("[CONFIG] Warning: games/{}.conf: {}", id, warning);
            self.cpu.bus.log_string(&line);
        }
        self.cpu.queue_batch_lines(&prepared.autoexec);
        let message = format!("Starting {}", prepared.name);
        // The page presses no keys for a game and maps no gamepad.
        *self.game = Some(ActiveGame {
            to_name: Vec::new(),
            id: id.to_string(),
            name: prepared.name,
            base,
            below: prepared.base,
            saved,
            replaced: Vec::new(),
            programs_before,
            input: None,
            pad: None,
            choose_after: false,
            installs: false,
            saves_lock: None,
            lan: None,
        });
        Ok(message)
    }

    /// A game has ended: the settings from before it.
    fn end_game(&mut self, game: ActiveGame) {
        let mut base = game.base;
        // Display Properties' pick stays (`hardware::keep_depth_pick`).
        rust_dos::hardware::keep_depth_pick(self.cpu, &mut base, self.settings);
        if let Err(e) = self.apply(&base) {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", e));
        }
        if let Some(e) = rust_dos::hardware::resize_memory(self.cpu, &base.memory()) {
            self.cpu.bus.log_string(&format!("[CONFIG] Warning: {}", e));
        }
    }
}

impl Host for PageHost<'_> {
    /// The page shows the picture as `aspect`, `filter`, `shader` and
    /// `monochrome` say (see `Machine::aspect`).
    fn apply(&mut self, new: &Settings) -> Result<Option<String>, String> {
        let old = std::mem::replace(self.settings, new.clone());
        // Turning one of the two off needs no WebGL 2, whatever the other is.
        let wanted = new.upscaler != old.upscaler && new.upscaler != Upscaler::None
            || new.shader != old.shader && new.shader != Shader::None;
        if wanted && !self.shaders {
            return Err("CRT shaders and upscalers need WebGL 2, which this browser doesn't have"
                .to_string());
        }
        if new.cycles != old.cycles {
            self.pacer.set_speed(new.cycles);
            self.cpu.set_tsc_speed(new.cycles);
            if let Some(rate) = new.cycles.switched_from(self.cpu.bus.clock.cycles_per_ms()) {
                self.cpu.bus.set_cycles_per_ms(rate);
            }
        }
        if new.auto_fps != old.auto_fps {
            self.pacer.set_auto_fps(new.auto_fps);
        }
        if new.auto_busy_os != old.auto_busy_os {
            self.pacer.set_busy_os(new.auto_busy_os);
        }
        if new.core != old.core {
            self.cpu.core = new.core;
        }
        rust_dos::hardware::apply_win32_depth(self.cpu, new, &old);
        // The version, language and desktop size the settings window's
        // rows pick, which the built-in Windows takes when the next
        // program starts and none runs (`win32::version::start`,
        // `nls::start`), as `apply_running` sets them for the other hosts.
        self.cpu.bus.win32.version = new.win32_version;
        self.cpu.bus.win32.locale = new.win32_locale;
        self.cpu.bus.win32.desktop = new.win32_desktop();
        // This one is for the programs that run too, as Mayday's profile
        // sets it.
        self.cpu.bus.win32.window_timers = new.window_timers;
        // Programs look for the host as they start. The built-in Windows
        // is the machine's (`Hardware::apply`), which waits for the program
        // running to end.
        self.cpu.bus.dpmi.enabled = new.dpmi;
        self.cpu.bus.ide_hard_disks = new.ide_hard_disks;
        self.cpu.bus.boot_cdrom = new.boot_cdrom;
        self.cpu.bus.floppy_controller = new.floppy_controller;
        if new.dos_version != old.dos_version {
            rust_dos::dos_data::set_version(&mut self.cpu.bus, new.dos_version);
        }
        if new.keyboard_layout != old.keyboard_layout {
            self.cpu.bus.kbd.layout = new.keyboard_layout.layout(Layout::us());
        }
        if new.disk != old.disk {
            self.cpu.bus.set_disk_settings(new.disk);
        }
        if new.mixer != old.mixer {
            self.cpu.bus.set_mixer(new.mixer);
        }
        if new.joystick != old.joystick {
            self.cpu.bus.set_joystick(new.joystick);
        }
        if new.shell != old.shell {
            rust_dos::cmdline::configure(self.cpu, &new.shell);
        }
        if new.composite != old.composite {
            self.cpu.bus.vga.set_composite(new.composite);
        }
        self.cpu.bus.set_voodoo_texture_sampling(new.voodoo.texture_sampling);
        if !self.hardware.differs(new) {
            return Ok(None);
        }
        if !self.cpu.shell_idle() {
            return Ok(Some(rust_dos::config_ui::pending_note(self.hardware.video, new).to_string()));
        }
        match self.hardware.apply(self.cpu, new).into_iter().next() {
            Some(problem) => Err(problem),
            None => Ok(None),
        }
    }

    /// Not asked for: without host files, the page picks disk images (see
    /// `choose_image`).
    fn mount(&mut self, spec: MountSpec, _replace: bool) -> Result<PathBuf, String> {
        Err(format!("{}: there are no host files in the browser", spec.path.display()))
    }

    fn unmount(&mut self, drive: u8) -> Result<(), String> {
        self.cpu.bus.unmount_drive(drive)
    }

    fn drives(&self) -> Vec<DriveInfo> {
        self.cpu.bus.disk.mounted_drives()
    }

    /// Write every setting into the configuration file's text, for the page
    /// to keep (`take_saved_config`), or while a game plays, what changed
    /// into its profile's (`take_saved_games`). Its drives are in the
    /// page's hands.
    fn save(&mut self, settings: &Settings, inherit: &[config::SettingKey]) -> Result<(), String> {
        if let Some(game) = self.game.as_mut() {
            let text = self.games.get(&game.id).cloned().unwrap_or_default();
            let text = config::update_profile(&text, &game.saved, settings, inherit, None);
            self.games.insert(game.id.clone(), text);
            game.saved = settings.clone();
            self.requests.games = true;
            return Ok(());
        }
        let saved = &mut *self.saved;
        saved.text = config::complete_text(&saved.text, Path::new("/"), &saved.settings, settings, &[], None);
        saved.settings = settings.clone();
        self.requests.config = Some(saved.text.clone());
        self.cpu.bus.log_string("[CONFIG] Saved the settings");
        Ok(())
    }

    /// The `[autoexec]` of the text `save` writes to.
    fn autoexec(&self) -> Result<Vec<String>, String> {
        Ok(config::autoexec_lines(match self.game.as_ref() {
            Some(game) => self.games.get(&game.id).map_or("", String::as_str),
            None => &self.saved.text,
        }))
    }

    fn save_autoexec(&mut self, lines: &[String]) -> Result<(), String> {
        if let Some(game) = self.game.as_ref() {
            let text = self.games.get(&game.id).cloned().unwrap_or_default();
            self.games.insert(game.id.clone(), config::with_autoexec(&text, lines));
            self.requests.games = true;
            return Ok(());
        }
        self.saved.text = config::with_autoexec(&self.saved.text, lines);
        self.requests.config = Some(self.saved.text.clone());
        self.cpu.bus.log_string("[CONFIG] Saved the [autoexec] commands");
        Ok(())
    }

    fn choose_image(&mut self, drive: Option<u8>) -> Result<(), String> {
        if drive == Some(DRIVE_C) {
            return Err("C: is kept in this browser: Drives on the page downloads or erases it".to_string());
        }
        self.requests.image = Some(drive.map_or(-1, i32::from));
        Ok(())
    }

    fn games(&self) -> Vec<GameEntry> {
        let mut games: Vec<GameEntry> = self.games.iter().map(|(id, text)| games::entry(id, text)).collect();
        games.sort_by_key(|g| g.name.to_lowercase());
        games
    }

    fn active_game(&self) -> Option<String> {
        self.game.as_ref().map(|g| g.id.clone())
    }

    fn profile_layer(&self) -> Option<games::ProfileLayer> {
        let game = self.game.as_ref()?;
        Some(game.layer(self.games.get(&game.id)?))
    }

    fn program_running(&self) -> bool {
        !self.cpu.shell_idle() || self.cpu.batch.is_active() || self.cpu.shell_wait.is_some()
    }

    fn close_program(&mut self) {
        for key in self.held.drain().map(|(_, key)| key) {
            keyboard::key_event(&mut self.cpu.bus, key.scan, key.extended, false, None);
        }
        self.cpu.close_program();
        self.cpu.load_shell();
        // The game ends once the shell is back: with a program running, the
        // memory would stay the game's size (`hardware::resize_memory`).
        if let Some(previous) = self.game.take() {
            self.end_game(previous);
        }
    }

    fn launch_game(&mut self, id: &str) -> Result<String, String> {
        self.start_game(id)
    }

    fn installed_programs(&self) -> Vec<rust_dos::win32::installed::InstalledGroup> {
        self.cpu.bus.installed.groups.clone()
    }

    fn refresh_installed(&mut self) {
        rust_dos::win32::installed::refresh(self.cpu);
    }

    fn start_installed(
        &mut self,
        item: &rust_dos::win32::installed::InstalledItem,
    ) -> Result<String, String> {
        if self.program_running() {
            return Err("A program is running: end it first, then start this one".to_string());
        }
        if !self.cpu.bus.win32.enabled {
            return Err(rust_dos::win32::installed::windows_off(item));
        }
        self.cpu.queue_batch_lines(item.launch().commands());
        Ok(format!("Starting {}", item.title))
    }

    fn add_installed_game(
        &mut self,
        item: &rust_dos::win32::installed::InstalledItem,
        settings: &Settings,
    ) -> Result<(String, String), String> {
        let taken: Vec<String> = self.games.keys().cloned().collect();
        let id = games::slug(&item.title, &taken);
        let base = self.game.as_ref().map_or(&self.saved.settings, |g| &g.base);
        // The drives are the page's, as for a new game.
        let launch = item.launch();
        let text = games::launch_profile_text(&item.title, base, settings, &[], None, &launch)?;
        let profiles: Vec<(GameEntry, String)> = self
            .games
            .iter()
            .map(|(id, text)| (games::entry(id, text), text.clone()))
            .collect();
        if let Some(game) = games::same_launch(&profiles, &text, Path::new("/"), None) {
            return Ok((
                game.id.clone(),
                format!("{} is in your games already", game.name),
            ));
        }
        self.games.insert(id.clone(), text);
        self.requests.games = true;
        Ok((
            id,
            format!("{} is in your games: Enter launches it", item.title),
        ))
    }

    fn create_game(&mut self, new: &NewGame, settings: &Settings) -> Result<String, String> {
        let taken: Vec<String> = self.games.keys().cloned().collect();
        let id = games::slug(&new.name, &taken);
        let base = self.game.as_ref().map_or(&self.saved.settings, |g| &g.base);
        let text = games::profile_text(new, base, settings, &[], None)?;
        self.games.insert(id.clone(), text);
        self.requests.games = true;
        Ok(id)
    }

    fn delete_game(&mut self, id: &str) -> Result<(), String> {
        self.games.remove(id).ok_or_else(|| format!("No game {}", id))?;
        self.requests.games = true;
        Ok(())
    }

    fn current_directory(&self) -> String {
        games::prompt_directory(self.cpu)
    }

    fn memory(&self) -> &[u8] {
        self.cpu.bus.ram()
    }

    fn poke(&mut self, addr: usize, bytes: &[u8]) {
        for (i, &byte) in bytes.iter().enumerate() {
            self.cpu.bus.write_8(addr + i, byte);
        }
    }

    fn freezes(&self) -> Vec<rust_dos::cheats::Freeze> {
        self.cpu.bus.freezes.clone()
    }

    fn set_freezes(&mut self, freezes: Vec<rust_dos::cheats::Freeze>) {
        self.cpu.bus.freezes = freezes;
        self.cpu.bus.apply_freezes();
    }

    fn states_available(&self) -> bool {
        true
    }

    fn states(&self) -> Vec<rust_dos::config_ui::SlotView> {
        (1..=slots::SLOTS)
            .filter_map(|slot| {
                let data = self.states.get(&self.state_key(slot))?;
                let (header, picture, _) = slots::read_header(data).ok()?;
                Some(rust_dos::config_ui::SlotView {
                    slot,
                    header: Some(header),
                    picture: rust_dos::capture::png::decode(picture),
                })
            })
            .collect()
    }

    fn current_slot(&self) -> u8 {
        *self.slot
    }

    fn save_state(&mut self, slot: u8) -> Result<String, String> {
        self.save_slot(slot)
    }

    fn load_state(&mut self, slot: u8) -> Result<String, String> {
        self.load_slot(slot)
    }

    fn delete_state(&mut self, slot: u8) -> Result<(), String> {
        let key = self.state_key(slot);
        self.states.remove(&key);
        self.requests.states.insert(key);
        Ok(())
    }
}

/// The settings window's key for a key press, if it takes it: `key` is the
/// `KeyboardEvent.key`, the key's name or what it types with the keyboard
/// layout.
fn ui_key(key: &str, ctrl: bool, shift: bool) -> Option<UiKey> {
    Some(match key {
        "ArrowLeft" | "PageUp" if ctrl => UiKey::PrevPage,
        "ArrowRight" | "PageDown" if ctrl => UiKey::NextPage,
        "ArrowUp" => UiKey::Up,
        "ArrowDown" => UiKey::Down,
        "ArrowLeft" => UiKey::Left,
        "ArrowRight" => UiKey::Right,
        "PageUp" => UiKey::PageUp,
        "PageDown" => UiKey::PageDown,
        "Home" => UiKey::Home,
        "End" => UiKey::End,
        "Enter" => UiKey::Enter,
        "Escape" => UiKey::Esc,
        "Tab" if shift => UiKey::BackTab,
        "Tab" => UiKey::Tab,
        "Backspace" => UiKey::Backspace,
        "Delete" => UiKey::Delete,
        "Insert" => UiKey::Insert,
        "F1" => UiKey::Help,
        "F2" => UiKey::Save,
        _ if ctrl && key.eq_ignore_ascii_case("s") => UiKey::Save,
        _ if ctrl => return None,
        _ => {
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => UiKey::Char(c),
                _ => return None,
            }
        }
    })
}

/// The key of `keyboard::KEYS` that a `KeyboardEvent.code` names.
fn pc_key(code: &str) -> Option<PcKey> {
    let name = match code {
        "Minus" => "minus",
        "Equal" => "equals",
        "BracketLeft" => "leftbracket",
        "BracketRight" => "rightbracket",
        "Backslash" => "backslash",
        "IntlBackslash" => return Some(INTL_BACKSLASH),
        "Semicolon" => "semicolon",
        "Quote" => "quote",
        "Comma" => "comma",
        "Period" => "period",
        "Slash" => "slash",
        "Backquote" => "backquote",
        "Space" => "space",
        "Enter" => "enter",
        "Backspace" => "backspace",
        "Tab" => "tab",
        "Escape" => "escape",
        "ArrowUp" => "up",
        "ArrowDown" => "down",
        "ArrowLeft" => "left",
        "ArrowRight" => "right",
        "Home" => "home",
        "End" => "end",
        "PageUp" => "pageup",
        "PageDown" => "pagedown",
        "Insert" => "insert",
        "Delete" => "delete",
        "NumpadDecimal" => "kpperiod",
        "NumpadAdd" => "kpplus",
        "NumpadSubtract" => "kpminus",
        "NumpadMultiply" => "kpmultiply",
        "NumpadDivide" => "kpdivide",
        "NumpadEnter" => "kpenter",
        "ShiftLeft" => "lshift",
        "ShiftRight" => "rshift",
        "ControlLeft" => "lctrl",
        "ControlRight" => "rctrl",
        "AltLeft" => "lalt",
        "AltRight" => "ralt",
        // KeyA-KeyZ, Digit0-Digit9, Numpad0-Numpad9 and F1-F12.
        _ => {
            let name = match code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")) {
                Some(name) => name.to_string(),
                None => match code.strip_prefix("Numpad") {
                    Some(digit) => format!("kp{}", digit),
                    None => code.to_string(),
                },
            };
            return keyboard::lookup(&name);
        }
    };
    keyboard::lookup(name)
}

/// The character a key types: what the keyboard layout makes of it
/// (`key`), if code page 437 has it, or else the US layout's.
fn typed_char(pc: PcKey, code: &str, key: &str, flags: u8) -> u8 {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => {
            if let Some(byte) = cp437(c) {
                return byte;
            }
        }
        // The keypad with Num Lock off: cursor keys, which type nothing.
        _ if code.starts_with("Numpad") && code != "NumpadEnter" => return 0,
        _ => {}
    }
    if flags & (MOD_LSHIFT | MOD_RSHIFT) != 0 { pc.shifted } else { pc.ascii }
}

/// The code page 437 character that `c` is, if there is one: the one the
/// VGA font draws for it.
fn cp437(c: char) -> Option<u8> {
    if (' '..='~').contains(&c) {
        return Some(c as u8);
    }
    video::CP437[0x80..].iter().position(|&x| x == c).map(|i| (0x80 + i) as u8)
}

/// The changes of a server directory's drive that the page gives
/// (`mount_dir`, `dir_replace`): [path, contents or null for a folder,
/// date in milliseconds since 1970] each. Entries that aren't are left
/// out.
fn kept_of(entries: &js_sys::Array) -> Vec<Kept> {
    entries
        .iter()
        .filter_map(|entry| {
            let entry = entry.dyn_into::<js_sys::Array>().ok()?;
            let name = entry.get(0).as_string()?;
            let file = entry
                .get(1)
                .dyn_ref::<js_sys::Uint8Array>()
                .map(|data| (data.to_vec(), entry.get(2).as_f64().unwrap_or(0.0)));
            Some(Kept { name, file })
        })
        .collect()
}

/// DOS's date for 1 January 1980, the first day it has.
const DOS_EPOCH: u16 = 0x0021;

/// The DOS time and date of a local time written "1993-05-12T14:30:00" (a
/// space for the T, and leaving out the seconds, will do too): midnight
/// on 1 January 1980 for one that can't be read, and the nearest time DOS
/// has for one out of its range.
fn dos_stamp(text: &str) -> (u16, u16) {
    let numbers: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .map_while(|n| n.parse().ok())
        .collect();
    let (year, month, day) = match numbers[..] {
        [year, month, day, ..] if (1..=12).contains(&month) && (1..=31).contains(&day) => {
            (year, month, day)
        }
        _ => return (0, DOS_EPOCH),
    };
    match year {
        ..1980 => return (0, DOS_EPOCH),
        // 31 December 2107, 23:59:58.
        2108.. => return (0xBF7D, 0xFF9F),
        _ => {}
    }
    let hour = numbers.get(3).copied().unwrap_or(0).min(23);
    let minute = numbers.get(4).copied().unwrap_or(0).min(59);
    let second = numbers.get(5).copied().unwrap_or(0).min(59);
    let date = ((year - 1980) << 9) | (month << 5) | day;
    let time = (hour << 11) | (minute << 5) | (second / 2);
    (time as u16, date as u16)
}

/// Grow the module's memory in one step by what `bytes` of an image
/// need, which it holds in pieces: the allocator keeps memory freed here
/// for the allocations that follow. Without this, each piece grows the
/// memory by itself, and one `memory.grow` takes Chrome about a
/// millisecond, whatever its size. Where there isn't that much memory,
/// the pieces take what there is.
fn make_room(bytes: u64) {
    // Each piece with what the allocator adds to it.
    let room = bytes.div_ceil(diskimage::CHUNK as u64) * (diskimage::CHUNK as u64 + 16);
    let mut memory = Vec::<u8>::new();
    if usize::try_from(room).is_ok_and(|room| memory.try_reserve_exact(room).is_ok()) {
        // An allocation that nothing uses would be optimized away.
        std::hint::black_box(memory.as_mut_ptr());
    }
}

/// The bytes of `image`'s pieces that hold only zeros and so take no
/// memory yet: the most that writing to it can add.
fn unused_bytes(image: &DiskImage) -> u64 {
    let Some(memory) = image.memory() else {
        return 0;
    };
    let unused = (0..memory.chunk_count())
        .filter(|&i| memory.chunk(i).is_none())
        .count();
    unused as u64 * diskimage::CHUNK as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_picture(actual: &Frame, expected: &Frame, label: &str) {
        let shape = |f: &Frame| (f.width, f.height, f.rgba.len());
        assert_eq!(
            shape(actual),
            shape(expected),
            "{label} (width, height, bytes)"
        );
        let difference = actual
            .rgba
            .iter()
            .zip(&expected.rgba)
            .position(|(a, b)| a != b);
        assert_eq!(difference, None, "{label} first differing byte");
    }

    #[test]
    fn persistent_composition_matches_full_after_dirty_rows_and_mode_changes() {
        let mut m = Machine::new("[emulator]\nupscaler=xbrz\n", vec![], vec![]);
        m.set_shaders_available(true);
        for step in 0..40 {
            if step % 10 == 0 {
                rust_dos::interrupts::int10::set_mode(
                    &mut m.cpu,
                    if step % 20 == 0 { 3 } else { 0x13 },
                );
            }
            if step % 2 == 0 {
                let address = if step / 10 % 2 == 0 { 0xb8000 } else { 0xa0000 };
                m.cpu.bus.write_8(address + step * 13, (step * 17) as u8);
            }
            m.cursor_visible = step % 2 == 0;
            m.last_blink = Instant::now();
            m.settings.monochrome = Monochrome::ALL[step / 4 % 4];
            m.settings.upscaler = if step % 7 == 0 {
                Upscaler::None
            } else {
                Upscaler::Xbrz
            };
            // A CRT look over the upscaler takes the same input.
            m.settings.shader = if step % 5 == 0 { Shader::Crt } else { Shader::None };
            if step % 3 == 0 {
                m.osd.show("Composition test");
            } else {
                m.osd = Osd::new();
            }
            m.render();
            let mut expected = m.picture.clone();
            video::overlay::draw_cursors(&mut expected, &m.cpu.bus, m.cursor_visible);
            video::mono::apply(&mut expected, m.settings.monochrome);
            m.ui.draw(&mut expected);
            m.ui.draw_overlay(&mut expected);
            m.osd.draw(&mut expected);
            assert_picture(&m.screen, &expected, &format!("step {step} screen"));
            if m.shown_upscaler() == Upscaler::Xbrz {
                let mut reference = shader::UpscalerInput::default();
                reference.prepare(
                    &m.screen,
                    Some(&m.picture),
                    m.settings.monochrome,
                    0..m.screen.height as usize,
                );
                assert_picture(
                    &m.upscaler_input.source,
                    &reference.source,
                    &format!("step {step} source"),
                );
                assert_picture(
                    &m.upscaler_input.overlay,
                    &reference.overlay,
                    &format!("step {step} overlay"),
                );
                assert_eq!(
                    m.shader_damage_count() as usize,
                    m.upscaler_input.source_damage().rects().len(),
                    "step {step}"
                );
                assert_eq!(
                    m.shader_damage(),
                    m.upscaler_input.source_damage().rects().as_ptr().cast(),
                    "step {step}"
                );
            }
        }
    }

    #[test]
    fn the_page_gets_the_shaders_of_each_upscaler_and_its_passes() {
        for name in ["xbrz", "2xsai", "xbrz-corners", "xbrz-resolve", "xbrz-display",
            "2xsai-resolve", "2xsai-display", "none", "crt", "crt-upscaled"] {
            assert_eq!(shader_program(name).len(), 2, "{name}");
        }
        for name in ["2xsai-corners", "none-resolve", "xbrz-other", "hq2x", "none-upscaled"] {
            assert!(shader_program(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn immediate_shader_refresh_prepares_a_new_video_mode() {
        let mut m = Machine::new("[emulator]\nupscaler=xbrz\n", vec![], vec![]);
        m.set_shaders_available(true);
        rust_dos::interrupts::int10::set_mode(&mut m.cpu, 0x13);
        m.refresh_picture();
        assert_eq!((m.shader_width(), m.shader_height()), (320, 200));
        m.settings.upscaler = Upscaler::None;
        rust_dos::interrupts::int10::set_mode(&mut m.cpu, 0x12);
        m.refresh_picture();
        m.settings.upscaler = Upscaler::Xbrz;
        m.refresh_picture();
        assert_eq!((m.shader_width(), m.shader_height()), (640, 480));
        assert!(m.upscaler_input.source.rgba == m.picture.rgba);
    }

    #[test]
    fn xbrz_resumes_with_changed_overlay_at_identical_coverage() {
        let mut m = Machine::new("[emulator]\nupscaler=xbrz\n", vec![], vec![]);
        m.set_shaders_available(true);
        rust_dos::interrupts::int10::set_mode(&mut m.cpu, 0x13);
        m.osd.show("OLD");
        m.render();
        let revision = m.shader_revision();
        let previous = m.upscaler_input.overlay.rgba.clone();
        m.settings.upscaler = Upscaler::None;
        m.osd.show("NEW");
        m.render();
        m.settings.upscaler = Upscaler::Xbrz;
        m.render();
        let mut expected = shader::UpscalerInput::default();
        // Resuming must recover coverage even when RGBA is unchanged.
        assert!(m.screen.rgba == m.next.rgba);
        expected.prepare(
            &m.screen,
            Some(&m.picture),
            m.settings.monochrome,
            0..m.screen.height as usize,
        );
        assert_ne!(expected.overlay.rgba, previous);
        assert_picture(&m.upscaler_input.overlay, &expected.overlay, "resumed overlay");
        assert_eq!(m.shader_revision(), revision);
    }

    /// An error for the CRT look that stays would end `apply` before the
    /// speed of a game whose profile turns the upscaler off.
    #[test]
    fn turning_the_upscaler_off_without_webgl_applies_the_rest() {
        let text = "[emulator]\nupscaler=xbrz\nshader=crt\ncycles=3000\n";
        let mut m = Machine::new(text, vec![], vec![]);
        m.set_shaders_available(false);
        let off = Settings {
            upscaler: Upscaler::None,
            cycles: CpuSpeed::Fixed(9000),
            ..m.settings.clone()
        };
        m.with_ui(|_, host| host.apply(&off)).unwrap();
        assert_eq!(m.cpu.bus.clock.cycles_per_ms(), 9000);
        let on = Settings { upscaler: Upscaler::Xbrz, ..off };
        assert!(m.with_ui(|_, host| host.apply(&on)).is_err());
    }

    #[test]
    fn xbrz_exposes_native_monochrome_input_and_separate_overlays() {
        let mut m = Machine::new("[emulator]\nupscaler=xbrz\nmonochrome=amber\n", vec![], vec![]);
        m.set_shaders_available(true);
        rust_dos::interrupts::int10::set_mode(&mut m.cpu, 0x13);
        m.render();
        assert_eq!((m.screen_width(), m.screen_height()), (640, 400));
        assert_eq!((m.shader_width(), m.shader_height()), (320, 200));
        let mut expected = shader::UpscalerInput::default();
        let overlay = expected
            .prepare(
                &m.screen,
                Some(&m.picture),
                m.settings.monochrome,
                0..m.screen.height as usize,
            )
            .0;
        assert_eq!(m.upscaler_input.source, expected.source);
        assert_eq!(m.shader_pixels(), m.upscaler_input.source.rgba.as_ptr());
        assert_eq!(m.shader_overlay_visible(), overlay);
        let source_revision = m.shader_revision();
        let overlay_revision = m.shader_overlay_revision();
        m.osd.show("Overlay regression");
        m.render();
        assert!(m.shader_overlay_visible());
        assert_eq!(m.shader_revision(), source_revision);
        assert_ne!(m.shader_overlay_revision(), overlay_revision);
        assert_eq!(m.shader_overlay_pixels(), m.upscaler_input.overlay.rgba.as_ptr());
        assert_eq!((m.shader_width(), m.shader_height()), (320, 200));
        m.osd = Osd::new();
        m.render();
        assert_eq!(m.upscaler_input.source, expected.source);
        assert_eq!(m.shader_overlay_visible(), overlay);
        assert_eq!(m.shader_revision(), source_revision);
        assert_eq!((m.upscaler().as_str(), m.shader().as_str()), ("xbrz", "none"));
        m.settings.shader = Shader::Crt;
        m.set_shaders_available(false);
        assert_eq!((m.upscaler().as_str(), m.shader().as_str()), ("none", "none"));
        assert!(m.warnings.iter().any(|w| w.starts_with("shader=crt needs WebGL 2")));
        assert!(m.warnings.iter().any(|w| w.starts_with("upscaler=xbrz needs WebGL 2")));
        assert_eq!(m.screen_pixels(), m.screen.rgba.as_ptr());
    }

    #[test]
    fn keys_by_code() {
        assert_eq!(pc_key("KeyA").map(|k| k.scan), Some(0x1E));
        assert_eq!(pc_key("Digit1").map(|k| k.scan), Some(0x02));
        assert_eq!(pc_key("Numpad7").map(|k| (k.scan, k.extended)), Some((0x47, false)));
        assert_eq!(pc_key("F12").map(|k| k.scan), Some(0x58));
        assert_eq!(pc_key("ArrowLeft").map(|k| (k.scan, k.extended)), Some((0x4B, true)));
        assert_eq!(pc_key("ControlRight").map(|k| (k.modifier, k.extended)), Some((MOD_CTRL, true)));
        assert!(pc_key("MetaLeft").is_none() && pc_key("Fn").is_none());

        let a = pc_key("KeyA").unwrap();
        assert_eq!(typed_char(a, "KeyA", "a", 0), b'a');
        assert_eq!(typed_char(a, "KeyA", "A", MOD_LSHIFT), b'A');
        // A German layout's ö, and a dead key, which types nothing yet.
        let semicolon = pc_key("Semicolon").unwrap();
        assert_eq!(typed_char(semicolon, "Semicolon", "ö", 0), 0x94);
        assert_eq!(typed_char(pc_key("Space").unwrap(), "Space", " ", 0), b' ');
        assert_eq!((cp437('═'), cp437('~'), cp437('€')), (Some(0xCD), Some(b'~'), None));
        assert_eq!(typed_char(semicolon, "Semicolon", "Dead", MOD_LSHIFT), b':');
        let kp8 = pc_key("Numpad8").unwrap();
        assert_eq!(typed_char(kp8, "Numpad8", "8", 0), b'8');
        assert_eq!(typed_char(kp8, "Numpad8", "ArrowUp", 0), 0);
    }

    #[test]
    fn keys_for_the_settings_window() {
        assert_eq!(ui_key("ArrowUp", false, false), Some(UiKey::Up));
        assert_eq!(ui_key("Tab", false, true), Some(UiKey::BackTab));
        assert_eq!(ui_key("Escape", false, false), Some(UiKey::Esc));
        assert_eq!((ui_key("F2", false, false), ui_key("S", true, true)), (Some(UiKey::Save), Some(UiKey::Save)));
        assert_eq!(ui_key("F1", false, false), Some(UiKey::Help));
        // What the layout types, AltGr's too; not Ctrl combinations or
        // keys that type nothing.
        assert_eq!(ui_key("ö", false, false), Some(UiKey::Char('ö')));
        assert_eq!(ui_key("\\", false, false), Some(UiKey::Char('\\')));
        assert_eq!(ui_key(" ", false, false), Some(UiKey::Char(' ')));
        assert_eq!(ui_key("c", true, false), None);
        assert_eq!(ui_key("Dead", false, false), None);
        assert_eq!(ui_key("Shift", false, true), None);
    }

    #[test]
    fn the_page_addresss_settings_apply_but_are_not_saved() {
        let overrides = vec!["[emulator]\nmemsize=32\n".to_string()];
        let m = Machine::new("[emulator]\nmemsize=8\n", overrides, vec![]);
        assert_eq!(m.settings.memsize, Some(32));
        // The settings window saves as `save_settings` does, after a change
        // to something else.
        let mut changed = m.settings.clone();
        changed.sound.opl = Some(rust_dos::opl::Chip::Opl2);
        let text = config::complete_text(&m.saved.text, Path::new("/"), &m.saved.settings, &changed, &[], None);
        let saved = Settings::from_config(&config::parse(&text, Path::new("/"), None));
        assert_eq!(saved.memsize, Some(8));
        assert_eq!(saved.sound.opl, changed.sound.opl);
    }

    #[test]
    fn overrides_apply_in_order_and_each_autoexec_is_a_list_of_its_own() {
        let saved = "[emulator]\nmemsize=8\n[autoexec]\nsetenv\n";
        let archive = "[emulator]\nmemsize=16\n[autoexec]\npq3\n";
        let page = "[emulator]\nmemsize=32\n";
        let overrides = vec![archive.to_string(), page.to_string()];
        let mut m = Machine::new(saved, overrides, vec!["C:\\PQ3".into(), String::new()]);
        assert_eq!(m.settings.memsize, Some(32));
        // A batch file started without CALL ends only its own list, and
        // the archive's commands start in its directory.
        let lists: [&[&str]; 3] = [&["setenv"], &["@C:", "@CD \\PQ3", "pq3"], &[]];
        assert_eq!(m.autoexec, lists);
        // The settings window's [autoexec] page edits the saved text's.
        assert_eq!(m.with_ui(|_, host| host.autoexec()).unwrap(), ["setenv"]);
        assert!(m.warnings().is_empty());
    }

    #[test]
    fn an_override_with_no_autoexec_leaves_the_directory_alone() {
        let archive = "[emulator]\nmemsize=16\n";
        let m = Machine::new("", vec![archive.to_string()], vec!["C:\\PQ3".into()]);
        assert!(m.autoexec.iter().all(Vec::is_empty), "{:?}", m.autoexec);
    }

    #[test]
    fn an_overrides_lines_before_its_first_section_are_left_out() {
        // Joined as they are, the lines before the first header would be
        // lines of the text's [autoexec]. A header with a comment after
        // it isn't one, for config::parse either.
        for archive in [
            "memsize=16\ndeltree c:\n[emulator]\nmemsize=32\n",
            "[emulator] # PQ3\nmemsize=16\n[emulator]\nmemsize=32\n",
            "\u{FEFF}[emulator]\r\nmemsize=32\r\n",
        ] {
            let m = Machine::new("[autoexec]\necho saved\n", vec![archive.to_string()], vec![]);
            assert_eq!(m.autoexec, [vec!["echo saved".to_string()], vec![]], "{archive:?}");
            assert_eq!(m.settings.memsize, Some(32), "{archive:?}");
        }
        let warnings = Machine::config_warnings("memsize=16\ndeltree c:\n[emulator]\n", false);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].starts_with("line 1: "), "{warnings:?}");
    }

    /// The page shows what `config_commands` gives before it runs: nothing
    /// may run that it leaves out.
    #[test]
    fn the_commands_shown_are_those_that_run() {
        for text in [
            "[autoexec]\nCD KEEN\n# a note\n\nKEEN4E\n[sound]\nsbtype=sb2\n",
            "[launch]\ngame=C:\\KEEN\\KEEN4E.EXE\nargs=/x\n",
            "[autoexec]\nECHO hi\r[sound]\nDIR\n",
            "\u{feff}[autoexec]\nVER\n\u{feff}[sound]\nDIR\n[autoexec\u{2028}]\nMEM\n",
            "DIR\n[emulator]\nmemsize=8\n",
        ] {
            let m = Machine::new("", vec![text.to_string()], vec![]);
            assert_eq!(m.autoexec[1], Machine::config_commands(text), "{text:?}");
        }
        let launch = Machine::config_commands("[launch]\ngame=C:\\KEEN\\KEEN4E.EXE\nargs=/x\n");
        assert_eq!(launch, ["C:", "CD \\KEEN", "KEEN4E.EXE /x"]);
    }

    #[test]
    fn an_overrides_line_problems_are_its_own() {
        let archive = "[emulator]\nmemsize=lots\n[drives]\nd=games\n";
        let m = Machine::new("[emulator]\nmemsize=8\n", vec![archive.to_string()], vec![]);
        assert!(m.warnings().is_empty(), "{:?}", m.warnings());
        let warnings = Machine::config_warnings(archive, false);
        assert!(warnings.iter().any(|w| w.starts_with("line 2: ")), "{warnings:?}");
        assert!(warnings.iter().any(|w| w.starts_with("[drives]")), "{warnings:?}");
    }

    /// An empty 1.44 MB floppy, formatted as DOS formats one.
    fn blank_floppy() -> Vec<u8> {
        let mut disk = vec![0u8; 1_474_560];
        let boot: &[(usize, &[u8])] = &[
            (0, &[0xEB, 0x3C, 0x90]),
            (3, b"MSDOS5.0"),
            // 512 bytes a sector, 1 a cluster, 1 reserved, 2 FATs, 224
            // root entries, 2880 sectors, media F0, 9 sectors a FAT, 18 a
            // track, 2 heads.
            (11, &[0x00, 0x02, 1, 1, 0, 2, 224, 0, 0x40, 0x0B, 0xF0, 9, 0, 18, 0, 2, 0]),
            (510, &[0x55, 0xAA]),
        ];
        for (at, bytes) in boot {
            disk[*at..at + bytes.len()].copy_from_slice(bytes);
        }
        for fat in [512, 512 * 10] {
            disk[fat..fat + 3].copy_from_slice(&[0xF0, 0xFF, 0xFF]);
        }
        disk
    }

    #[test]
    fn an_archives_drives_are_mounted_from_its_images() {
        let conf = "[drives]\nA=disks/disk1.img\nD=CD/GAME.CUE\nE=CD\nF=../OUT.IMG\n\
                    C=DISKS/DISK1.IMG\nG=DISKS/NONE.IMG\n";
        // An archive's [drives] lines tell of themselves when mounted.
        let warnings = Machine::config_warnings(conf, true);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(Machine::config_warnings(conf, false).iter().any(|w| w.starts_with("[drives]")));

        let paths: Vec<String> = [
            "GAME.EXE",
            "DISKS/DISK1.IMG",
            "DISKS/DISK2.IMG",
            "CD/GAME.CUE",
            "CD/GAME.BIN",
            "CD/README.TXT",
        ]
        .map(String::from)
        .to_vec();
        let mut m = Machine::new("", vec![], vec![]);
        let wanted = m.plan_archive_drives("GAME.zip", conf, paths.clone());
        let wanted: Vec<&str> = wanted.iter().map(|&i| paths[i as usize].as_str()).collect();
        // The image, and what is beside the CUE sheet; not the other disk.
        assert_eq!(wanted, ["DISKS/DISK1.IMG", "CD/GAME.CUE", "CD/GAME.BIN", "CD/README.TXT"]);

        // An audio CD needs no file system, and finds its BIN beside it.
        let sheet = "FILE \"game.bin\" BINARY\r\n  TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n";
        m.add_archive_file("DISKS/DISK1.IMG", blank_floppy(), 0, 0);
        m.add_archive_file("CD/GAME.CUE", sheet.as_bytes().to_vec(), 0, 0);
        m.add_archive_file("CD/GAME.BIN", vec![0; 2352 * 300], 0, 0);
        m.add_archive_file("CD/README.TXT", b"text".to_vec(), 0, 0);
        let result: serde_json::Value = serde_json::from_str(&m.mount_archive_drives()).unwrap();
        let strings = |key: &str| -> Vec<String> {
            let values = result[key].as_array().unwrap();
            values.iter().map(|v| v.as_str().unwrap().to_string()).collect()
        };
        // E=CD makes a drive of the folder, which keeps its changes.
        assert_eq!(strings("mounted").len(), 3, "{result}");
        assert_eq!(result["dirs"][0]["drive"], 4, "{result}");
        let taken = ["CD/GAME.BIN", "CD/GAME.CUE", "CD/README.TXT", "DISKS/DISK1.IMG"];
        assert_eq!(strings("taken"), taken, "{result}");
        let warnings = strings("warnings");
        // Each names its line.
        for line in ["F=../OUT.IMG", "C=DISKS/DISK1.IMG", "G=DISKS/NONE.IMG"] {
            let start = format!("[drives] {line}: ");
            assert!(warnings.iter().any(|w| w.starts_with(&start)), "{line}: {warnings:?}");
        }
        assert_eq!(warnings.len(), 3, "{warnings:?}");

        let drives: serde_json::Value = serde_json::from_str(&m.drives()).unwrap();
        let drives = drives.as_array().unwrap();
        let drive = |letter: &str| drives.iter().find(|d| d["letter"] == letter).cloned();
        let a = drive("A").expect("A: is mounted");
        assert_eq!((a["kind"].as_str(), a["image"].as_str()), (Some("floppy"), Some("DISK1.IMG")));
        let d = drive("D").expect("D: is mounted");
        assert_eq!((d["kind"].as_str(), d["image"].as_str()), (Some("cdrom"), Some("GAME.CUE")));
        let e = drive("E").expect("E: is the folder CD");
        assert_eq!(e["image"], serde_json::Value::Null);
        assert!(drive("G").is_none());
    }

    /// Plan, add and mount an archive's drives as the page does. Returns
    /// the result's `mounted`, `taken` and `warnings`.
    fn mount_archive(
        m: &mut Machine,
        name: &str,
        conf: &str,
        files: &[(&str, Vec<u8>)],
    ) -> [Vec<String>; 3] {
        let paths: Vec<String> = files.iter().map(|(path, _)| path.to_string()).collect();
        let mut wanted = m.plan_archive_drives(name, conf, paths);
        while !wanted.is_empty() {
            for i in wanted {
                let (path, data) = &files[i as usize];
                m.add_archive_file(path, data.clone(), 0, 0);
            }
            wanted = m.more_archive_files();
        }
        let result: serde_json::Value = serde_json::from_str(&m.mount_archive_drives()).unwrap();
        ["mounted", "taken", "warnings"].map(|key| {
            let values = result[key].as_array().cloned().unwrap_or_default();
            values.iter().map(|v| v.as_str().unwrap().to_string()).collect()
        })
    }

    /// A `[drives]` folder is a drive made from the archive's files there,
    /// as the program makes one from a folder: a CD from `D=CD cdrom`, and
    /// from `E=DATA` a drive that keeps its changes as a `?dir=` drive's.
    /// Their files stay out of C:.
    #[test]
    fn archive_folders_are_drives() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        let files = [
            ("GAME.EXE", b"exe".to_vec()),
            ("CD/README.TXT", b"cd".to_vec()),
            ("DATA/SAVE.DAT", b"save".to_vec()),
        ];
        let [mounted, mut taken, warnings] =
            mount_archive(&mut m, "GAME.zip", "[drives]\nD=CD cdrom\nE=DATA\n", &files);
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(mounted.len(), 2, "{mounted:?}");
        taken.sort();
        assert_eq!(taken, ["CD/README.TXT", "DATA/SAVE.DAT"]);
        let disk = &m.cpu.bus.disk;
        assert_eq!(disk.drive_kind(3), Some(DriveKind::CdRom));
        assert!(disk.is_mounted(4));
        assert!(m.dir_drives.contains_key(&4), "E: keeps its changes");
        assert_eq!(m.dir_drives[&4].scope, "GAME.zip#DATA");
    }

    /// A folder CD's files have the archive's dates, where they would show
    /// the time now, and its folders a time that stays, without which the
    /// drive lists every folder on a path again for each open.
    #[test]
    fn an_archive_folder_cd_has_the_archives_dates() {
        let mut m = Machine::new("", vec![], vec![]);
        let paths = vec!["CD/README.TXT".to_string()];
        let (time, date) = ((14 << 11) | (30 << 5) | 4, (13 << 9) | (5 << 5) | 12);
        for i in m.plan_archive_drives("GAME.zip", "[drives]\nD=CD cdrom\n", paths.clone()) {
            m.add_archive_file(&paths[i as usize], b"cd".to_vec(), time, date);
        }
        m.mount_archive_drives();
        let disk = &mut m.cpu.bus.disk;
        let listed = disk.list_directory(r"D:\*.*", 0x16).unwrap();
        let readme = listed.iter().find(|e| e.filename == "README.TXT").unwrap();
        assert_eq!((readme.dos_time, readme.dos_date), (time, date));
        let h = disk.open_file(r"D:\README.TXT", 0, 0x1000).unwrap();
        assert_eq!(disk.file_time(h), Ok((time, date)));
        let root = disk.host_root(3).unwrap();
        assert!(rust_dos::hostfs::folder_time(root).is_some());
    }

    /// The empty folders the archive lists are on its folder drives, and
    /// one can be a drive: a game that saves in `E:\SAVES` would get a
    /// path that isn't there.
    #[test]
    fn an_archives_empty_folders_are_on_its_drives() {
        let mut m = Machine::new("", vec![], vec![]);
        let paths = ["DATA/GAME.DAT", "DATA/Saves/", "New/"].map(String::from);
        let conf = "[drives]\nE=DATA\nF=NEW\n";
        assert_eq!(m.plan_archive_drives("GAME.zip", conf, paths.to_vec()), [0]);
        m.add_archive_file("DATA/GAME.DAT", b"data".to_vec(), 0, 0);
        let result: serde_json::Value = serde_json::from_str(&m.mount_archive_drives()).unwrap();
        assert_eq!(result["warnings"], serde_json::json!([]), "{result}");
        let disk = &mut m.cpu.bus.disk;
        for path in [r"E:\SAVES\GAME.SAV", r"F:\GAME.SAV"] {
            assert!(disk.create_file(path, 0x1000).is_ok(), "{path}");
        }
        let folders = vec!["automount/e.hd/".to_string()];
        assert_eq!(Machine::automount_drives(folders), [4]);
    }

    /// Two drives of one folder, named in any case, both start with the
    /// changes the page keeps for it, and give theirs by its address: the
    /// second would lose the saves made on it.
    #[test]
    fn two_drives_of_an_archive_folder_have_its_changes() {
        let mut m = Machine::new("", vec![], vec![]);
        let paths = vec!["DATA/GAME.DAT".to_string()];
        let conf = "[drives]\nE=DATA\nF=data\n";
        for i in m.plan_archive_drives("GAME.zip", conf, paths.clone()) {
            m.add_archive_file(&paths[i as usize], b"data".to_vec(), 0, 0);
        }
        let scope = "http://x/game.zip#data/";
        let saved = vec![Kept {
            name: "SAVE.DAT".to_string(),
            file: Some((b"level 3".to_vec(), 0.0)),
        }];
        m.archives.last_mut().unwrap().keep("DATA", scope, saved);
        m.mount_archive_drives();
        for (drive, path) in [(4, r"E:\SAVE.DAT"), (5, r"F:\SAVE.DAT")] {
            assert_eq!(m.dir_drives[&drive].scope, scope);
            let disk = &mut m.cpu.bus.disk;
            let h = disk.open_file(path, 0, 0x1000).unwrap();
            assert_eq!(disk.read_file(h, 64).unwrap(), b"level 3");
        }
    }

    /// A CUE sheet with another extension is read by its contents, as the
    /// program reads it, so it gets its track file.
    #[test]
    fn a_sheet_by_its_contents_gets_its_tracks() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        let sheet = b"FILE \"GAME.BIN\" BINARY\r\n  TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n";
        let files = [
            ("CD/GAME.SHT", sheet.to_vec()),
            ("CD/GAME.BIN", vec![0; 2352 * 300]),
            ("README.TXT", b"text".to_vec()),
        ];
        let [mounted, mut taken, warnings] =
            mount_archive(&mut m, "GAME.zip", "[drives]\nD=CD/GAME.SHT\n", &files);
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(mounted.len(), 1, "{mounted:?}");
        taken.sort();
        assert_eq!(taken, ["CD/GAME.BIN", "CD/GAME.SHT"]);
    }

    /// A disk image mounted with -boot boots after the `[autoexec]` lines,
    /// as in the program, unless `?run=` or `?game=` runs in DOS.
    #[test]
    fn a_boot_drive_boots_at_start() {
        let start = |commands: Vec<String>| {
            let mut m = Machine::new("", vec![], vec![]);
            m.format_c(8).unwrap();
            let files = [("DISK.IMG", blank_floppy())];
            let [_, _, warnings] =
                mount_archive(&mut m, "GAME.zip", "[drives]\nA=DISK.IMG -boot\n", &files);
            assert_eq!(warnings, Vec::<String>::new());
            let told = m.boot(vec![], commands, false);
            let boots = m.cpu.startup.commands.iter().any(|item| {
                matches!(item, StartupItem::Lines(lines) if lines.iter().any(|l| l.starts_with("BOOT -l")))
            });
            (boots, told)
        };
        assert_eq!(start(vec![]), (true, None));
        let (boots, told) = start(vec!["DIR".into()]);
        assert!(!boots);
        assert!(told.unwrap().contains("?run="));
    }

    /// Without `[drives]`, an archive's one image goes in the drive for
    /// its kind, as `D=game.zip` mounts it in the program; a game's data
    /// files with image extensions stay files on C:.
    #[test]
    fn an_archive_without_drives_mounts_its_image() {
        let audio = |bin: &str| {
            format!("FILE \"{bin}\" BINARY\r\n  TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n")
                .into_bytes()
        };
        let game: Vec<(&str, Vec<u8>)> = vec![
            ("GAME/GAME.EXE", b"MZ".to_vec()),
            ("GAME/DATA.BIN", vec![1; 4096]),
            ("GAME/MAPS.IMG", vec![2; 4096]),
            ("GAME/CD/GAME.CUE", audio("GAME.BIN")),
            ("GAME/CD/GAME.BIN", vec![0; 2352 * 300]),
        ];
        let mut m = Machine::new("", vec![], vec![]);
        // No rust-dos.conf.
        let [mounted, taken, warnings] = mount_archive(&mut m, "GAME.zip", "", &game);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(mounted, ["GAME/CD/GAME.CUE from GAME.zip is in drive D:, as the archive's CD image"]);
        assert_eq!(taken, ["GAME/CD/GAME.BIN", "GAME/CD/GAME.CUE"]);
        let drives: serde_json::Value = serde_json::from_str(&m.drives()).unwrap();
        let d = drives.as_array().unwrap().iter().find(|d| d["letter"] == "D").cloned();
        assert_eq!(d.map(|d| d["kind"].clone()), Some("cdrom".into()), "{drives}");

        // A floppy image alone goes in A:; with a rust-dos.conf that has
        // no [drives] too. D: has the first archive's disc, so a second
        // disc goes in E:.
        let floppy = [("DISK1.IMG", blank_floppy()), ("rust-dos.conf", b"[emulator]\n".to_vec())];
        let [mounted, taken, _] = mount_archive(&mut m, "BOOTER.zip", "[emulator]\n", &floppy);
        assert_eq!(mounted, ["DISK1.IMG from BOOTER.zip is in drive A:, as the archive's floppy image"]);
        assert_eq!(taken, ["DISK1.IMG"]);
        let disc = [("ADD.CUE", audio("ADD.BIN")), ("ADD.BIN", vec![0; 2352 * 300])];
        let [mounted, _, _] = mount_archive(&mut m, "ADDON.zip", "", &disc);
        assert_eq!(mounted, ["ADD.CUE from ADDON.zip is in drive E:, as the archive's CD image"]);

        // A [drives] section, even an empty one, picks the drives itself.
        let mut m = Machine::new("", vec![], vec![]);
        let [mounted, taken, warnings] = mount_archive(&mut m, "GAME.zip", "[drives]\n", &game);
        assert!(mounted.is_empty() && taken.is_empty() && warnings.is_empty());
        // Several discs: none, and a warning that names them.
        let two = [
            ("GAME.EXE", b"MZ".to_vec()),
            ("DISC1.CUE", audio("DISC1.BIN")),
            ("DISC1.BIN", vec![0; 2352 * 300]),
            ("DISC2.CUE", audio("DISC2.BIN")),
            ("DISC2.BIN", vec![0; 2352 * 300]),
        ];
        let [mounted, taken, warnings] = mount_archive(&mut m, "TWO.zip", "", &two);
        assert!(mounted.is_empty() && taken.is_empty(), "{mounted:?} {taken:?}");
        assert!(warnings.len() == 1 && warnings[0].contains("(DISC1.CUE, DISC2.CUE)"), "{warnings:?}");
        // A game's .img data file isn't taken for a floppy.
        let data = [("GAME.EXE", b"MZ".to_vec()), ("TILES.IMG", blank_floppy())];
        let [mounted, taken, warnings] = mount_archive(&mut m, "DATA.zip", "", &data);
        assert!(mounted.is_empty() && taken.is_empty() && warnings.is_empty());
        // Nor is a data file in an archive of data, which a game on C:
        // reads.
        let data = [("DATA/WORLD.BIN", vec![0; 2048 * 100]), ("README.TXT", b"hi".to_vec())];
        let [mounted, taken, warnings] = mount_archive(&mut m, "MORE.zip", "", &data);
        assert!(mounted.is_empty() && taken.is_empty() && warnings.is_empty());
        // InstallShield's SETUP.INS is no CD; GOG's GAME.INS beside its
        // GAME.GOG is.
        let gog = [
            ("SETUP.EXE", b"MZ".to_vec()),
            ("SETUP.INS", b"script".to_vec()),
            ("GAME.INS", audio("GAME.GOG")),
            ("GAME.GOG", vec![0; 2352 * 300]),
        ];
        let [mounted, taken, warnings] = mount_archive(&mut m, "GOG.zip", "", &gog);
        assert_eq!(mounted, ["GAME.INS from GOG.zip is in drive D:, as the archive's CD image"]);
        assert_eq!(taken, ["GAME.GOG", "GAME.INS"]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    /// A package's automount folder is read as the program reads it: its
    /// discs in order with their label, its floppies, and its C: in the
    /// first free drive from D:. It beats the automatic pick, and a
    /// [drives] line keeps its letter.
    #[test]
    fn an_archives_automount_folder_mounts_its_drives() {
        let audio = |bin: &str| {
            format!("FILE \"{bin}\" BINARY\r\n  TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n")
                .into_bytes()
        };
        let package: Vec<(&str, Vec<u8>)> = vec![
            ("GAME.EXE", b"MZ".to_vec()),
            // The automatic pick would mount this one.
            ("LOOSE.CUE", audio("LOOSE.BIN")),
            ("LOOSE.BIN", vec![0; 2352 * 300]),
            // The tracks' names are discs' names too.
            ("automount/d1[GAME CD].cue", audio("d1.bin")),
            ("automount/d1.bin", vec![0; 2352 * 300]),
            ("automount/d2.cue", audio("d2.bin")),
            ("automount/d2.bin", vec![0; 2352 * 300]),
            ("automount/a.img", blank_floppy()),
            ("automount/c.img", blank_floppy()),
            ("automount/win98se.vhd", vec![0; 4096]),
            ("automount/win98se.img", vec![0; 4096]),
            ("automount/e/SETUP.EXE", b"MZ".to_vec()),
        ];
        let mut m = Machine::new("", vec![], vec![]);
        let paths: Vec<String> = package.iter().map(|(path, _)| path.to_string()).collect();
        let wanted = m.plan_archive_drives("PKG.zip", "", paths.clone());
        let wanted: Vec<&str> = wanted.iter().map(|&i| paths[i as usize].as_str()).collect();
        // Neither the loose disc nor the system.
        assert_eq!(
            wanted,
            [
                "automount/d1[GAME CD].cue",
                "automount/d1.bin",
                "automount/d2.cue",
                "automount/d2.bin",
                "automount/a.img",
                "automount/c.img",
                "automount/e/SETUP.EXE",
            ]
        );
        m.archives.pop();
        // A ?dir= directory leaves A:, D: and E: to the folder.
        assert_eq!(Machine::automount_drives(paths.clone()), [0, 3, 4]);
        let [mounted, taken, warnings] = mount_archive(&mut m, "PKG.zip", "", &package);
        assert_eq!(
            mounted,
            [
                "automount/a.img from PKG.zip is in drive A:",
                "automount/d1[GAME CD].cue and 1 more from PKG.zip are in drive D:; Ctrl+F4 \
                 changes the disk",
                "automount/e from PKG.zip is drive E:, a CD",
                "automount/c.img from PKG.zip is in drive F:",
            ],
            "{warnings:?}"
        );
        assert_eq!(
            taken,
            [
                "automount/a.img",
                "automount/c.img",
                "automount/d1.bin",
                "automount/d1[GAME CD].cue",
                "automount/d2.bin",
                "automount/d2.cue",
                "automount/e/SETUP.EXE",
            ]
        );
        assert_eq!(
            warnings,
            [
                "automount/c.img is in drive F: because C: is the page's own disk, which the \
                 archive's other files are copied to",
            ]
        );
        let drives: serde_json::Value = serde_json::from_str(&m.drives()).unwrap();
        let drive = |letter: &str| {
            drives.as_array().unwrap().iter().find(|d| d["letter"] == letter).cloned()
        };
        let d = drive("D").expect("D: is mounted");
        assert_eq!(d["kind"], "cdrom");
        assert_eq!(d["label"], "GAME CD");
        assert_eq!(drive("A").map(|a| a["kind"].clone()), Some("floppy".into()));
        assert!(drive("E").is_some(), "{drives}");
        // Ctrl+F4 puts the second disc in.
        let swapped = m.cpu.bus.swap_images_in(Some(3));
        assert!(swapped.iter().any(|s| s.contains("d2.cue")), "{swapped:?}");

        // A [drives] line keeps its letter, and the folder fills the
        // others.
        let mut m = Machine::new("", vec![], vec![]);
        let conf = "[drives]\nD=LOOSE.CUE\n";
        let [mounted, _, warnings] = mount_archive(&mut m, "PKG.zip", conf, &package);
        assert_eq!(mounted.len(), 4, "{mounted:?}");
        assert!(mounted[0].starts_with("LOOSE.CUE from PKG.zip is in drive D:"), "{mounted:?}");
        assert!(
            warnings.iter().any(|w| w.starts_with(
                "automount/d1[GAME CD].cue is left out: rust-dos.conf's [drives] mounts D: itself"
            )),
            "{warnings:?}"
        );
    }

    /// An archive's [drives] line for a drive that a directory on the
    /// server is (`?dir=`) is left out, and the directory stays.
    #[test]
    fn an_archives_drives_leave_a_server_directory_alone() {
        let mut m = Machine::new("", vec![], vec![]);
        let index = r#"{"files": [{"path": "GO.BAT", "size": 2}]}"#;
        assert_eq!(
            m.mount_listing(3, "GAMES", index, Rc::new(|_: &str| None), "s", vec![]),
            Ok(1)
        );
        let paths = vec!["DISK1.IMG".to_string()];
        assert_eq!(
            m.plan_archive_drives("GAME.zip", "[drives]\nD=DISK1.IMG\n", paths),
            [0]
        );
        m.add_archive_file("DISK1.IMG", blank_floppy(), 0, 0);
        let result: serde_json::Value = serde_json::from_str(&m.mount_archive_drives()).unwrap();
        assert_eq!(result["mounted"], serde_json::json!([]), "{result}");
        let warning = result["warnings"][0].as_str().unwrap_or_default();
        assert!(
            warning.starts_with("[drives] D=DISK1.IMG: a directory on the server"),
            "{result}"
        );
        assert!(
            m.cpu.bus.disk.is_file(r"D:\GO.BAT"),
            "the directory is still D:"
        );
    }

    #[test]
    fn an_archives_drives_keep_each_discs_tracks_and_leave_failures_to_c() {
        let audio = |bin: &str| {
            format!("FILE \"{bin}\" BINARY\r\n  TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n")
        };
        let conf = "[drives]\nD=CD/DISC1.CUE CD/DISC2.CUE\nE=CD/BAD.CUE\n\
                    A=DISKS/DISK1.IMG -boot\nB=disks/disk1.img\n";
        let files: Vec<(&str, Vec<u8>)> = vec![
            ("CD/DISC1.CUE", audio("DISC1.BIN").into_bytes()),
            ("CD/DISC1.BIN", vec![0; 2352 * 300]),
            ("CD/DISC2.CUE", audio("DISC2.BIN").into_bytes()),
            ("CD/DISC2.BIN", vec![0; 2352 * 300]),
            ("CD/BAD.CUE", audio("GONE.BIN").into_bytes()),
            ("DISKS/DISK1.IMG", blank_floppy()),
        ];
        let paths: Vec<String> = files.iter().map(|(path, _)| path.to_string()).collect();
        let mut m = Machine::new("", vec![], vec![]);
        let mount = |m: &mut Machine, name: &str, conf: &str, files: &[(&str, Vec<u8>)]| {
            let paths: Vec<String> = files.iter().map(|(path, _)| path.to_string()).collect();
            for i in m.plan_archive_drives(name, conf, paths) {
                let (path, data) = &files[i as usize];
                m.add_archive_file(path, data.clone(), 0, 0);
            }
            let result: serde_json::Value =
                serde_json::from_str(&m.mount_archive_drives()).unwrap();
            let strings = |key: &str| -> Vec<String> {
                let values = result[key].as_array().unwrap();
                values.iter().map(|v| v.as_str().unwrap().to_string()).collect()
            };
            (strings("taken"), strings("warnings"))
        };
        let (taken, warnings) = mount(&mut m, "GAME.zip", conf, &files);
        // The second disc's BIN stays for Ctrl+F4; BAD.CUE, which didn't
        // mount, goes to C:.
        let expected =
            ["CD/DISC1.BIN", "CD/DISC1.CUE", "CD/DISC2.BIN", "CD/DISC2.CUE", "DISKS/DISK1.IMG"];
        assert_eq!(taken, expected, "{paths:?}");
        let has = |start: &str| warnings.iter().any(|w| w.starts_with(start));
        assert!(has("[drives] E=CD/BAD.CUE: "), "{warnings:?}");
        // The same file in another case is the same image.
        assert!(has("[drives] B=disks/disk1.img: "), "{warnings:?}");

        // A later archive doesn't take a drive an earlier one's image is in.
        let addon = [("ADD.CUE", audio("ADD.BIN").into_bytes()), ("ADD.BIN", vec![0; 2352 * 300])];
        let (taken, warnings) = mount(&mut m, "ADDON.zip", "[drives]\nD=ADD.CUE\n", &addon);
        assert!(taken.is_empty(), "{taken:?}");
        assert!(warnings.iter().any(|w| w.starts_with("[drives] D=ADD.CUE: ")), "{warnings:?}");
        let drives = m.drives();
        assert!(drives.contains("DISC1.CUE") && !drives.contains("ADD.CUE"), "{drives}");
    }

    #[test]
    fn the_settings_together_are_checked_once_laid_over_each_other() {
        let page = vec!["[emulator]\nmemsize=128\n".to_string()];
        let m = Machine::new("[emulator]\ncpu=386\n", page, vec![]);
        assert!(m.warnings().iter().any(|w| w.starts_with("memsize 128 MB")), "{:?}", m.warnings());
        // On its own, memsize=256 would be too much for the default CPU.
        let archive = "[emulator]\nmemsize=256\n";
        let m = Machine::new("[emulator]\ncpu=pentium\n", vec![archive.to_string()], vec![]);
        assert!(m.warnings().is_empty(), "{:?}", m.warnings());
        assert!(Machine::config_warnings(archive, false).is_empty());
    }

    #[test]
    fn a_slot_that_fails_to_load_leaves_the_hardware_as_it_was() {
        use rust_dos::video::adapter::Adapter;
        let mut m = Machine::new("", vec![], vec![]);
        let (settings, hardware) = (m.settings.clone(), m.hardware.clone());
        // A state of a CGA machine without an Ultrasound, cut short, so
        // the load fails after the state's hardware is in place.
        let mut theirs = settings.clone();
        theirs.machine = Adapter::Cga;
        theirs.sound.gus.enabled = false;
        let header = slots::header(&m.cpu, &theirs, None);
        let state = savestate::machine::save(&m.cpu);
        let before = state.clone();
        let cut = &state[..state.len() - 20];
        m.states.insert("dos/1".to_string(), slots::encode(&header, &[], cut));

        assert!(m.with_ui(|_, host| host.load_slot(1)).is_err());
        assert_eq!(m.settings, settings);
        assert_eq!(m.hardware, hardware);
        assert_eq!(m.cpu.bus.vga.adapter, hardware.video.adapter);
        assert!(m.cpu.bus.gus.is_some(), "the Ultrasound is back");
        assert!(savestate::machine::save(&m.cpu) == before, "the machine is as it was");
    }

    #[test]
    fn long_names_become_dos_names() {
        let paths = ["Keen 4/KEEN4E.EXE", "Keen 4/Readme first.txt", "Keen 4/Readme second.txt", "autoexec.bat"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            Machine::dos_paths(paths),
            ["KEEN4~1\\KEEN4E.EXE", "KEEN4~1\\README~1.TXT", "KEEN4~1\\README~2.TXT", "AUTOEXEC.BAT"]
        );
    }

    /// Text the page types (the bridge's `type`, bridge.js) goes to the
    /// program reading the keyboard as its keys, and `program` names the
    /// program that starts: the shell runs LOOP.COM, which never ends. A
    /// CR LF is one Enter.
    #[test]
    fn typed_text_starts_a_program_that_program_names() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        // JMP $
        m.put_file("LOOP.COM", "LOOP.COM", &[0xEB, 0xFE], 0, 0x21)
            .unwrap();
        m.boot(vec![], vec![], false);
        assert_eq!(m.program(), "", "at the prompt");
        m.type_text("loop\r\n");
        let mut batches = 0;
        while m.program().is_empty() || m.typing() {
            let end = m.cpu.bus.clock.icount + 10_000;
            m.cpu.bus.start_batch(end);
            exec::run_batch(&mut m.cpu, &mut NoHook, false);
            m.type_next();
            batches += 1;
            assert!(batches < 200_000, "the line is typed and runs");
        }
        assert_eq!(m.program(), "LOOP.COM");
    }

    /// A key the player presses takes over from text the page is typing,
    /// so what is left of it doesn't reach the next program or the prompt.
    #[test]
    fn a_key_pressed_stops_typed_text() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        m.boot(vec![], vec![], false);
        m.type_text("echo left over\n");
        m.type_next();
        assert!(m.typing());
        m.key_down("KeyA", "a", false);
        assert!(!m.typing(), "the typing stopped");
    }

    /// The bridge's pause and resume (bridge.js) say what they want, and
    /// asking twice is no toggle.
    #[test]
    fn set_paused_pauses_once() {
        let mut m = Machine::new("", vec![], vec![]);
        m.set_paused(true);
        m.set_paused(true);
        assert!(m.paused());
        m.set_paused(false);
        assert!(!m.paused());
        assert!(m.toggle_pause(), "Alt+Pause still toggles");
    }

    /// Exporting saves lists C:, reads its files back as they were
    /// written, and restoring an archive's files deletes files and empty
    /// directories (saves.js).
    #[test]
    fn c_files_lists_reads_and_removes_what_put_file_wrote() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        m.put_file("GAME\\SAVES\\SLOT1.SAV", "Game/Saves/Slot 1.sav", b"level 3", 0x5a21, 0x5b34).unwrap();
        m.put_file("GAME\\GAME.EXE", "", &[0x4d; 3000], 0x1000, 0x5b00).unwrap();
        m.put_file("TOP.TXT", "", b"", 0, 0x21).unwrap();
        let files: serde_json::Value = serde_json::from_str(&m.c_files().unwrap()).unwrap();
        // Directories as "path/", files with their size, time and date.
        let mut listed: Vec<String> = files
            .as_array()
            .unwrap()
            .iter()
            .map(|f| match f["dir"].as_bool().unwrap() {
                true => format!("{}/ {}", f["path"].as_str().unwrap(), f["long"].as_str().unwrap()),
                false => format!(
                    "{} {} {} {} {}",
                    f["path"].as_str().unwrap(),
                    f["long"].as_str().unwrap(),
                    f["size"],
                    f["time"],
                    f["date"]
                ),
            })
            .collect();
        listed.sort();
        assert_eq!(
            listed,
            [
                "GAME/ Game",
                "GAME\\GAME.EXE Game/GAME.EXE 3000 4096 23296",
                "GAME\\SAVES/ Game/Saves",
                "GAME\\SAVES\\SLOT1.SAV Game/Saves/Slot 1.sav 7 23073 23348",
                "TOP.TXT TOP.TXT 0 0 33",
            ]
        );
        assert_eq!(m.read_c_file("GAME\\SAVES\\SLOT1.SAV").as_deref(), Some(&b"level 3"[..]));
        assert_eq!(m.read_c_file("GAME\\GAME.EXE"), Some(vec![0x4d; 3000]), "more than a cluster");
        assert_eq!(m.read_c_file("TOP.TXT"), Some(vec![]));
        assert_eq!(m.read_c_file("GAME"), None, "a directory isn't a file");
        assert_eq!(m.read_c_file("GAME\\MISSING"), None);
        assert!(m.remove_on_c("GAME\\SAVES", true).is_err(), "not empty");
        m.remove_c("GAME\\SAVES\\SLOT1.SAV", false).unwrap();
        m.remove_c("GAME\\SAVES", true).unwrap();
        assert_eq!(m.file_stamp("GAME\\SAVES\\SLOT1.SAV"), None);
        assert!(!m.c_files().unwrap().contains("SAVES"));
        assert!(m.c_files().unwrap().contains("GAME.EXE"));
    }

    /// The page tells a file a game changed from the one an archive put
    /// there by its size, time and date (`?zip=`), so `file_stamp` reads
    /// back what `put_file` wrote, and what a later write left.
    #[test]
    fn file_stamp_reads_what_put_file_wrote() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        assert_eq!(m.file_stamp("GAME\\SETUP.CFG"), None, "nothing there yet");
        m.put_file(
            "GAME\\SETUP.CFG",
            "game/setup.cfg",
            b"sound=sb",
            0x5a21,
            0x5b34,
        )
        .unwrap();
        assert_eq!(m.file_stamp("GAME\\SETUP.CFG"), Some(vec![8, 0x5a21, 0x5b34]));
        assert_eq!(m.file_stamp("\\GAME\\SETUP.CFG"), Some(vec![8, 0x5a21, 0x5b34]));
        assert_eq!(m.file_stamp("GAME"), None, "a directory isn't a file");
        assert_eq!(m.file_stamp(""), None);
        assert_eq!(m.file_stamp("GAME\\MISSING.CFG"), None);
        assert_eq!(m.file_stamp("NODIR\\SETUP.CFG"), None);

        m.put_file(
            "GAME\\SETUP.CFG",
            "game/setup.cfg",
            b"sound=sb",
            0x5a21,
            0x5b34,
        )
        .unwrap();
        assert_eq!(m.file_stamp("GAME\\SETUP.CFG"), Some(vec![8, 0x5a21, 0x5b34]));
        assert_eq!(m.file_stamp("\\GAME\\SETUP.CFG"), Some(vec![8, 0x5a21, 0x5b34]));
        assert_eq!(m.file_stamp("GAME"), None, "a directory isn't a file");
        assert_eq!(m.file_stamp("GAME\\MISSING.CFG"), None);
        assert_eq!(m.file_stamp("NODIR\\SETUP.CFG"), None);

        m.put_file(
            "GAME\\SETUP.CFG",
            "game/setup.cfg",
            b"sound=gus,irq=5",
            0x6000,
            0x5b35,
        )
        .unwrap();
        assert_eq!(m.file_stamp("GAME\\SETUP.CFG"), Some(vec![15, 0x6000, 0x5b35]));
    }

    /// `put_file` makes room for no more than C:'s pieces that take no
    /// memory yet. A deleted file's pieces stay in memory, so counting
    /// them would grow the module, for good, by room nothing needs.
    #[test]
    fn unused_bytes_leaves_out_the_pieces_a_deleted_file_had() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        let unused = |m: &Machine| unused_bytes(&m.cpu.bus.disk.bios_image(DRIVE_C).unwrap());
        let empty = unused(&m);
        assert!(empty > 7 << 20, "an empty C: takes next to no memory");
        m.put_file("BIG.BIN", "", &vec![0x4d; 1 << 20], 0, 0x21)
            .unwrap();
        let copied = unused(&m);
        assert!(copied <= empty - (1 << 20), "the file's pieces take memory");
        m.remove_c("BIG.BIN", false).unwrap();
        assert_eq!(unused(&m), copied, "and still do once it is deleted");
    }

    /// A file copied to C: keeps the DOS path the page chose for it, and
    /// Windows programs find it and its directories by their long names.
    /// A long path that doesn't match the DOS path name for name gives no
    /// long names.
    #[test]
    fn put_file_keeps_the_long_names() {
        let mut m = Machine::new("", vec![], vec![]);
        m.format_c(8).unwrap();
        let long = "Police Quest 3/Saved Games/Read me first.txt";
        let dos = &Machine::dos_paths(vec![long.to_string()])[0];
        assert_eq!(dos, "POLICE~1\\SAVEDG~1\\README~1.TXT");
        m.put_file(dos, long, b"hello", 0, 0x5b34).unwrap();
        m.put_file("POLICE~1\\GO.BAT", "Police Quest 3/go.bat", b"x", 0, 0)
            .unwrap();
        m.put_file("ODD.TXT", "Police Quest 3/odd.txt", b"x", 0, 0)
            .unwrap();
        assert_eq!(m.file_stamp(dos), Some(vec![5, 0, 0x5b34]));
        let volume = m.cpu.bus.disk.fat_volume(DRIVE_C).unwrap();
        let found = volume.find_long(&["Police Quest 3", "Saved Games", "Read me first.txt"]);
        assert_eq!(found.unwrap().name, "README~1.TXT");
        let go = volume.find_long(&["Police Quest 3", "go.bat"]).unwrap();
        assert_eq!(
            (go.name.as_str(), go.long_name.as_deref()),
            ("GO.BAT", Some("go.bat"))
        );
        let root = volume.list(&[]).unwrap();
        let odd = root.iter().find(|e| e.name == "ODD.TXT").unwrap();
        assert_eq!(odd.long_name, None);
    }


    /// The fetch of a test's server directory: each file's contents are
    /// `<path>`, and the paths asked for are counted.
    fn test_fetch() -> (Fetch, Rc<RefCell<Vec<String>>>) {
        let fetched = Rc::new(RefCell::new(Vec::<String>::new()));
        let fetch: Fetch = {
            let fetched = fetched.clone();
            Rc::new(move |path: &str| {
                fetched.borrow_mut().push(path.to_string());
                Some(format!("<{path}>").into_bytes())
            })
        };
        (fetch, fetched)
    }

    const TEST_INDEX: &str = r#"{"files": [
        {"path": "PQ3/SIERRA.EXE", "size": 16, "time": "1993-05-12T14:30:08"},
        {"path": "PQ3/Read me first.txt", "size": 25, "time": "2001-02-03 04:05"},
        {"path": "GO.BAT", "size": 8}],
        "dirs": ["PQ3/Saved Games"]}"#;

    /// A server directory's index (`?dir=`) becomes a drive whose DOS
    /// names are those a host folder's long names get, with each file's
    /// size and date from the index, and its contents fetched by their
    /// index path when a program opens it, or not at all when the page
    /// fetched them before.
    #[test]
    fn a_server_directory_is_a_drive() {
        let (fetch, fetched) = test_fetch();
        let mut m = Machine::new("", vec![], vec![]);
        assert_eq!(
            m.mount_listing(3, "PQ3", TEST_INDEX, fetch, "http://x/pq3/", vec![]),
            Ok(3)
        );
        assert!(
            m.mount_listing(4, "X", r#"{"dirs": []}"#, Rc::new(|_: &str| None), "s", vec![])
                .is_err()
        );
        assert!(!m.dir_has(3, "PQ3/SIERRA.EXE"));
        assert!(m.dir_put(3, "PQ3/SIERRA.EXE", b"prefetched".to_vec()));
        assert!(m.dir_has(3, "PQ3/SIERRA.EXE"));
        assert!(
            !m.dir_put(3, "PQ3/SIERRA.EXE", b"again".to_vec()),
            "the first contents stay"
        );
        let disk = &mut m.cpu.bus.disk;
        let listed: Vec<_> = disk
            .list_directory(r"D:\PQ3\*.*", 0x16)
            .unwrap()
            .into_iter()
            .filter(|e| !e.filename.starts_with('.'))
            .map(|e| (e.filename, e.size, e.dos_time, e.dos_date))
            .collect();
        let entry = |name: &str, size, time, date| (name.to_string(), size, time, date);
        assert_eq!(
            listed,
            [
                entry(
                    "README~1.TXT",
                    25,
                    (4 << 11) | (5 << 5),
                    (21 << 9) | (2 << 5) | 3
                ),
                entry("SAVEDG~1", 0, 0, 0x5021),
                // The contents fetched already, with their size.
                entry(
                    "SIERRA.EXE",
                    10,
                    (14 << 11) | (30 << 5) | 4,
                    (13 << 9) | (5 << 5) | 12
                ),
            ]
        );
        assert!(
            fetched.borrow().is_empty(),
            "listing fetched {:?}",
            fetched.borrow()
        );
        let h = disk.open_file(r"D:\PQ3\README~1.TXT", 0, 0x1000).unwrap();
        assert_eq!(disk.read_file(h, 64).unwrap(), b"<PQ3/Read me first.txt>");
        let h = disk.open_file(r"D:\PQ3\SIERRA.EXE", 0, 0x1000).unwrap();
        assert_eq!(disk.read_file(h, 64).unwrap(), b"prefetched");
        assert_eq!(*fetched.borrow(), ["PQ3/Read me first.txt"]);
        assert!(disk.is_directory(r"D:\PQ3\SAVEDG~1"));
        assert_eq!(m.dir_fetched(3), 1);
    }

    /// What a program writes on a server directory's drive goes over the
    /// server's files, and the page gets it to keep: a file made, one
    /// changed (copied up first), a folder made, a file deleted below
    /// (by the list of deleted names) and one renamed. A new visit that
    /// mounts the drive with what the page kept sees the same files, and
    /// has nothing new to keep.
    #[test]
    fn a_server_directorys_changes_are_kept() {
        let (fetch, _) = test_fetch();
        let mut m = Machine::new("", vec![], vec![]);
        m.mount_listing(3, "PQ3", TEST_INDEX, fetch, "http://x/pq3/", vec![])
            .unwrap();
        let disk = &mut m.cpu.bus.disk;
        let h = disk.create_file(r"D:\PQ3\SAVEDG~1\SAVE1.SAV", 0x1000).unwrap();
        disk.write_file(h, b"level 3").unwrap();
        disk.close_file(h);
        let h = disk.open_file(r"D:\GO.BAT", 2, 0x1000).unwrap();
        disk.write_file(h, b"!").unwrap();
        disk.close_file(h);
        disk.create_directory(r"D:\NEW").unwrap();
        disk.delete_file(r"D:\PQ3\README~1.TXT").unwrap();
        disk.rename_file(r"D:\PQ3\SIERRA.EXE", r"D:\PQ3\GAME.EXE").unwrap();

        let mut kept = BTreeMap::new();
        let take = |m: &mut Machine, kept: &mut BTreeMap<String, Kept>| {
            let changes: Vec<_> = std::mem::take(&mut m.dir_changes)
                .into_iter()
                .chain(m.dir_drives.values().flat_map(|d| {
                    d.upper.changes().into_iter().map(|c| (d.scope.clone(), c))
                }))
                .collect();
            for (scope, change) in &changes {
                assert_eq!(scope, "http://x/pq3/");
                match &change.now {
                    Some(saved) => kept.insert(change.key.clone(), saved.clone()),
                    None => kept.remove(&change.key),
                };
            }
            changes.len()
        };
        assert!(take(&mut m, &mut kept) > 0);
        assert_eq!(take(&mut m, &mut kept), 0, "nothing changed since");
        let file = |kept: &BTreeMap<String, Kept>, key: &str| {
            kept.get(key)
                .and_then(|saved| saved.file.as_ref())
                .map(|(data, _)| data.clone())
        };
        assert_eq!(file(&kept, "pq3/saved games/save1.sav").as_deref(), Some(&b"level 3"[..]));
        assert_eq!(file(&kept, "go.bat").as_deref(), Some(&b"!GO.BAT>"[..]));
        assert_eq!(file(&kept, "pq3/game.exe").as_deref(), Some(&b"<PQ3/SIERRA.EXE>"[..]));
        assert!(kept.get("new").is_some_and(|saved| saved.file.is_none()));
        let deleted = String::from_utf8(file(&kept, ".rust-dos-deleted").unwrap()).unwrap();
        let mut deleted: Vec<&str> = deleted.lines().collect();
        deleted.sort();
        assert_eq!(deleted, ["PQ3/Read me first.txt", "PQ3/SIERRA.EXE"]);

        // Ejecting the drive leaves its last changes for the page.
        let disk = &mut m.cpu.bus.disk;
        let h = disk.create_file(r"D:\LAST.TXT", 0x1000).unwrap();
        disk.close_file(h);
        m.unmount(3).unwrap();
        assert_eq!(take(&mut m, &mut kept), 1);
        assert!(kept.contains_key("last.txt"));

        let (fetch, _) = test_fetch();
        let mut again = Machine::new("", vec![], vec![]);
        let saved = kept.values().cloned().collect();
        again
            .mount_listing(3, "PQ3", TEST_INDEX, fetch, "http://x/pq3/", saved)
            .unwrap();
        assert_eq!(take(&mut again, &mut kept), 0, "what was kept is kept already");
        let disk = &mut again.cpu.bus.disk;
        let names = |disk: &mut rust_dos::disk::DiskController, pattern: &str| -> Vec<String> {
            disk.list_directory(pattern, 0x16)
                .unwrap()
                .into_iter()
                .map(|e| e.filename)
                .filter(|name| !name.starts_with('.'))
                .collect()
        };
        assert_eq!(names(disk, r"D:\*.*"), ["GO.BAT", "LAST.TXT", "NEW", "PQ3"]);
        assert_eq!(names(disk, r"D:\PQ3\*.*"), ["GAME.EXE", "SAVEDG~1"]);
        let h = disk.open_file(r"D:\PQ3\SAVEDG~1\SAVE1.SAV", 0, 0x1000).unwrap();
        assert_eq!(disk.read_file(h, 64).unwrap(), b"level 3");
        let h = disk.open_file(r"D:\GO.BAT", 0, 0x1000).unwrap();
        assert_eq!(disk.read_file(h, 64).unwrap(), b"!GO.BAT>");
    }

    /// Imported changes (`replace_dir`) take the place of a running
    /// drive's: the drive shows them at once, a file deleted below by the
    /// imported list of deleted names is gone, the current directory
    /// stays, and the page then gets the differences to keep, after the
    /// program's changes it hadn't taken yet. Without the page's baseline
    /// carried over, it would keep nothing and lose the import at the
    /// next visit.
    #[test]
    fn imported_changes_replace_a_drives() {
        let (fetch, _) = test_fetch();
        let mut m = Machine::new("", vec![], vec![]);
        let saved = vec![Kept {
            name: "PQ3/OLD.SAV".to_string(),
            file: Some((b"old".to_vec(), 0.0)),
        }];
        m.mount_listing(3, "PQ3", TEST_INDEX, fetch, "http://x/pq3/", saved)
            .unwrap();
        let disk = &mut m.cpu.bus.disk;
        assert!(disk.set_current_directory(r"D:\PQ3"));
        let h = disk.create_file(r"D:\MINE.TXT", 0x1000).unwrap();
        assert_eq!(m.dir_files_open(3), 1);
        m.cpu.bus.disk.close_file(h);
        assert_eq!(m.dir_files_open(3), 0);
        let entries = vec![
            Kept {
                name: "PQ3/OLD.SAV".to_string(),
                file: Some((b"old".to_vec(), 0.0)),
            },
            Kept {
                name: "PQ3/Saved Games/SAVE1.SAV".to_string(),
                file: Some((b"imported".to_vec(), 1.0e12)),
            },
            Kept {
                name: ".rust-dos-deleted".to_string(),
                file: Some((b"GO.BAT\n".to_vec(), 1.0e12)),
            },
        ];
        m.replace_dir(3, entries).unwrap();

        let disk = &mut m.cpu.bus.disk;
        assert_eq!(disk.get_current_directory_of(3).as_deref(), Some("PQ3"));
        let h = disk
            .open_file(r"D:\PQ3\SAVEDG~1\SAVE1.SAV", 0, 0x1000)
            .unwrap();
        assert_eq!(disk.read_file(h, 64).unwrap(), b"imported");
        assert!(disk.open_file(r"D:\GO.BAT", 0, 0x1000).is_err());
        assert!(disk.open_file(r"D:\MINE.TXT", 0, 0x1000).is_err());

        let changes: Vec<_> = std::mem::take(&mut m.dir_changes)
            .into_iter()
            .chain(
                m.dir_drives
                    .values()
                    .flat_map(|d| d.upper.changes().into_iter().map(|c| (d.scope.clone(), c))),
            )
            .map(|(_, c)| (c.key, c.now.map(|k| k.name)))
            .collect();
        assert_eq!(
            changes,
            [
                ("mine.txt".to_string(), Some("MINE.TXT".to_string())),
                ("mine.txt".to_string(), None),
                (
                    ".rust-dos-deleted".to_string(),
                    Some(".rust-dos-deleted".to_string())
                ),
                ("pq3/old.sav".to_string(), Some("PQ3/OLD.SAV".to_string())),
                (
                    "pq3/saved games/save1.sav".to_string(),
                    Some("PQ3/Saved Games/SAVE1.SAV".to_string())
                ),
            ]
        );
        assert_eq!(
            m.dir_drives[&3]
                .upper
                .entries()
                .into_iter()
                .map(|k| k.name)
                .collect::<Vec<_>>(),
            [
                ".rust-dos-deleted",
                "PQ3/OLD.SAV",
                "PQ3/Saved Games/SAVE1.SAV"
            ]
        );
    }

    #[test]
    fn index_times_become_dos_times() {
        assert_eq!(
            dos_stamp("1993-05-12T14:30:09"),
            ((14 << 11) | (30 << 5) | 4, (13 << 9) | (5 << 5) | 12)
        );
        assert_eq!(
            dos_stamp("2001-02-03 04:05"),
            ((4 << 11) | (5 << 5), (21 << 9) | (2 << 5) | 3)
        );
        assert_eq!(dos_stamp("1970-01-01T00:00:00"), (0, DOS_EPOCH));
        assert_eq!(dos_stamp("2200-01-01T00:00:00"), (0xBF7D, 0xFF9F));
        assert_eq!(dos_stamp("yesterday"), (0, DOS_EPOCH));
        assert_eq!(dos_stamp("1993-13-01"), (0, DOS_EPOCH));
    }
}
