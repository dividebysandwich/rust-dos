//! The settings window: a semi-transparent panel over the picture, opened
//! with Ctrl+F12 or the DOSCONFIG command. It changes the settings, mounts,
//! swaps and unmounts drives, and saves both to the configuration file.
//!
//! It knows nothing of SDL, the browser or the machine: the frontend feeds
//! it keys, typed text and clicks, and carries out what it asks for through
//! `Host`. What the frontend doesn't have (`Frontend`) isn't offered.

mod achievements;
mod almanac;
mod autoexec;
mod browser;
mod cheats;
mod dialog;
mod badge;
mod disc_game;
pub use disc_game::{DiscAnswer, DiscGame, DiscJob, DiscRequest};
use disc_game::{DiscRow, DiscView};
mod almanac_box;
mod consent_box;
pub use almanac_box::{AlmanacAnswer, AlmanacQuestion};
mod installer_game;
use installer_game::{InstallerField, InstallerView};
mod draw;
pub use draw::{zoom, zoomed};
mod drives;
mod games;
mod glide;
mod glide_box;
mod help;
pub mod hotkey_help;
mod host;
mod hotkeys_page;
mod image;
mod installed;
mod input;
mod insert_disc;
mod item;
mod known_good;
mod launch;
mod manual;
mod origin;
pub mod osd;
pub mod osk;
mod outside_box;
pub mod pad;
mod pad_editor;
mod perf;
mod render;
mod rooms;
mod sc55;
mod phonebook;
mod scenes;
mod setup;
pub mod sound_viz;
mod states;
mod values;
pub mod wheel;

use autoexec::AutoexecEditor;
use browser::Browser;
use dialog::{Field, MountDialog, TextField};
use draw::{Layout, Rgb};
pub use draw::cp437;
use games::{GameDialog, GameField};
use image::{ImageDialog, ImageField};
use rooms::{RoomBrowser, RoomButton, RoomField};
use almanac::AlmanacView;
use phonebook::PhoneList;
use scenes::SceneList;
pub use manual::Layer;
pub use states::SlotView;
pub use host::Host;
use item::{Input, Item};
use values::cycle;

use crate::games::{GameEntry, ProfileLayer};

use crate::config::{PauseInSettings, SettingKey, Settings};
use crate::disk::{DriveInfo, DriveKind};
use crate::mixer::{CHANNELS, Channel};
use crate::mount::contract_home;
use crate::video::Frame;
use std::path::PathBuf;

/// A key the window acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiKey {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Esc,
    Tab,
    BackTab,
    /// The page before or after, from any field of a page: Ctrl+Left and
    /// Right, Ctrl+Page Up and Down. Dialogs take Tab and Shift+Tab as
    /// their next and previous field and leave these alone.
    PrevPage,
    NextPage,
    Backspace,
    Delete,
    Insert,
    /// F2 or Ctrl+S.
    Save,
    /// Show or hide the performance overlay (Ctrl+Shift+F12).
    Overlay,
    /// Show or hide the help on what is under the cursor (F1).
    Help,
    /// Save and exit the BIOS setup (F10).
    F10,
    /// Run the program behind the Mixer or Stats page, or pause it: a
    /// gamepad's Space there (Start, or the RetroPad's Y).
    RunGame,
    Char(char),
}

/// A layer scaled for a screenshot: its generation and size, and the frame.
type ScaledLayer = ((u64, (u32, u32)), Frame);

/// What the frontend has that some of the settings need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frontend {
    /// A window of its own, which can be scaled and made fullscreen.
    pub window: bool,
    /// The host's files: drives are mounted from its directories and
    /// images, and a SoundFont is picked from them. Without them (in the
    /// browser), the frontend picks disk images itself (`Host::choose_image`).
    pub host_files: bool,
    /// The on-screen keyboard (osk.rs), which the first gamepad opens.
    pub osk: bool,
}

impl Frontend {
    /// The rust-dos program.
    pub const DESKTOP: Frontend = Frontend { window: true, host_files: true, osk: true };
}

/// What a system booted from a disk image has of the drives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BootView {
    /// The drive its CD-ROM drive shows, if it has one.
    pub cd_drive: Option<u8>,
    /// The drives whose host directories it has as hard disks, with their
    /// BIOS units.
    pub shared: Vec<(u8, u8)>,
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Games,
    States,
    Drives,
    Display,
    Emulator,
    Hotkeys,
    Sound,
    Mixer,
    Network,
    Serial,
    Cheats,
    Achievements,
    Vr,
    Stats,
}

const PAGES: [Page; 14] = [
    Page::Games,
    Page::States,
    Page::Drives,
    Page::Display,
    Page::Emulator,
    Page::Hotkeys,
    Page::Sound,
    Page::Mixer,
    Page::Network,
    Page::Serial,
    Page::Cheats,
    Page::Achievements,
    Page::Vr,
    Page::Stats,
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Drives => "Drives",
            Page::Display => "Display",
            Page::Emulator => "Emulator",
            Page::Hotkeys => "Hotkeys",
            Page::Sound => "Sound",
            Page::Mixer => "Mixer",
            Page::Network => "Network",
            Page::Serial => "Ports",
            Page::Games => "Games",
            Page::States => "States",
            Page::Cheats => "Cheats",
            Page::Achievements => "Achievements",
            Page::Vr => "VR",
            Page::Stats => "Stats",
        }
    }

    fn items(self) -> &'static [Item] {
        use Item::*;
        match self {
            Page::Drives
            | Page::Games
            | Page::States
            | Page::Cheats
            | Page::Achievements
            | Page::Stats
            | Page::Hotkeys => &[],
            Page::Vr => &[
                VrMode, VrScene, VrScreenFit, VrQuality, VrAmbientOcclusion, VrMsaa, VrScreenGlow, VrControllers, VrSpatialAudio,
                VrCenter, VrSceneScale, VrSeat(0), VrSeat(1), VrSeat(2), VrSeatTurn, VrKeyboard, VrMarkKeyboard, VrTime, VrTimeSpeed, VrLatitude,
                VrWeather, VrWeatherSound, VrLightning, Vfx1, Vfx1Port, Vfx1Stereo, Vfx1SwapEyes,
                Vfx1ViewSize, Vfx1Steer, Vfx1StereoBios,
                VrResolution, VrFoveation, VrRefresh, VrGraphics,
            ],
            Page::Display => &[
                Scale, Fullscreen, Aspect, Vrr, UiScale, FpsCap, Filter, Upscaler, Shader,
                CrtCurvature, CrtGlow, Monochrome, MonitorEffects, Composite, CompositeEra,
            ],
            // From what players change most to what they rarely touch.
            Page::Emulator => &[
                // Speed and rewind, changed while playing.
                Cycles,
                AutoFps,
                AutoBusyOs,
                Rewind,
                RewindMemory,
                RewindInterval,
                // The controls.
                MouseSensitivity,
                MouseAutocapture,
                PadMode,
                PadMouse,
                PadButtons,
                Joystick,
                Deadzone,
                KeyboardLayout,
                // Settings known to work, for a game that doesn't.
                AlmanacFetch,
                AlmanacReport,
                GameFixes,
                BypassWrappers,
                // The machine a game needs: video and 3D cards, processor,
                // memory and the built-in Windows.
                Machine,
                Renderer,
                Voodoo,
                VoodooMemory,
                VoodooScale,
                // Above the row it shows from 2x up, so that the rows a
                // key or a click goes to stay where they are.
                ToadForceScale,
                VoodooScaleShader,
                VoodooMsaa,
                VoodooDither,
                VoodooAnisotropy,
                VoodooTextureSampling,
                VoodooGamma,
                VoodooGlideFile,
                VoodooOverlay,
                PowerVr,
                PowerVrFilter,
                ReelMagic,
                VeriteRisc,
                VeriteMhz,
                VeriteRom,
                VeriteIrq,
                ToadForceMemory,
                ToadForceGamma,
                ToadForceIdentity,
                VesaModes,
                VesaMemory,
                Cpu,
                Core,
                Fpu,
                Memsize,
                Win32,
                Win32Version,
                Win32Locale,
                Win32Desktop,
                Win32Depth,
                Win32SetupList,
                // Recording.
                CaptureDir,
                RecordUi,
                RecordShader,
                // DOS's setup, then the drives.
                Autoexec,
                Ems,
                Umb,
                DosHigh,
                Dpmi,
                DosVersion,
                AnsiSys,
                CdSpeed,
                HardDiskSpeed,
                FloppyDiskSpeed,
                IdeHardDisks,
                BootCdrom,
                FloppyController,
                // How the window and the shell behave, set once.
                PauseInSettings,
                Priority,
                MouseMenuHold,
                PadMenuHold,
                PadKeyboardHold,
                MouseCaptureMessages,
                KnownGoodNotice,
                ShellSuggestions,
                ShellColors,
                SaveShellHistory,
                Post,
                PortableMode,
                // What goes online as rust-dos or a game starts.
                VersionCheck,
                Almanac,
            ],
            Page::Sound => &[
                SbType, SbPorts, Cms, Awe32Rom, Awe32Download, Awe32Ram, Opl, Gus, GusPorts, GusDrive, UltraDir, Midi,
                Sc55Roms, Sc55Model, Sc55Download, SoundFont, Mt32Roms, Mt32Model, MidiPort, LptDac, TandySound,
                Pit2GateAtStart, HardDiskNoise, FloppyDiskNoise,
            ],
            Page::Mixer => &[
                Volume(Channel::Master),
                Volume(Channel::Speaker),
                Volume(Channel::Sb),
                Volume(Channel::Fm),
                Volume(Channel::Gus),
                Volume(Channel::Midi),
                Volume(Channel::CdAudio),
                Volume(Channel::DiskNoise),
                Volume(Channel::LptDac),
                Volume(Channel::Tandy),
                Volume(Channel::Monitor),
                Volume(Channel::Awe),
                Volume(Channel::Modem),
                Volume(Channel::Windows),
                Volume(Channel::AdlibGold),
                Volume(Channel::Cms),
                Volume(Channel::ReelMagic),
                SpeakerFilter,
                SbFilter,
                SbCoupling,
                Reverb,
                ReverbMix,
                Chorus,
                ChorusMix,
                AudioBlocksize,
                AudioPrebuffer,
            ],
            Page::Network => {
                &[Online, Relay, Rooms, Player, Ipx, IpxIrq, IpxFrame, Ne2000, NicBase, NicIrq, MacAddr, Lan, LanHost, Room, Password]
            }
            Page::Serial => &[
                SerialPort(0),
                SerialIrq(0),
                SerialPort(1),
                SerialIrq(1),
                SerialPort(2),
                SerialIrq(2),
                SerialPort(3),
                SerialIrq(3),
                Uart,
                MouseType,
                ModemListen,
                ModemTelnet,
                Phonebook,
                PrinterOutput,
                PrinterPaper,
                PrinterDpi,
                PrinterMultipage,
                PrinterTimeout,
            ],
        }
    }
}


/// What the window says of hardware changes waiting for the running
/// program to end, the video setup in place being `video`: a monitor that
/// changed alone has changed on the screen already.
pub fn pending_note(video: crate::video::adapter::VideoSetup, new: &Settings) -> &'static str {
    let setup = new.video_setup();
    if setup != video && setup.adapter == video.adapter {
        "The picture changed; programs see the monitor once the running program ends"
    } else {
        "Takes effect when the running program ends"
    }
}


/// What a file browser is picking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    MountPath,
    SoundFont,
    /// The 3D scene, a glTF file.
    VrScene,
    /// The directory with the MT-32's ROMs.
    Mt32Roms,
    /// The AWE32's ROM file.
    Awe32Rom,
    /// A Vérité board's ROM dump.
    VeriteRom,
    /// The directory with the Sound Canvas's ROMs.
    Sc55Roms,
    /// A game set up for DOSBox, to import.
    ImportGame,
    /// Where a new disk image goes.
    ImagePath,
    /// The disc to put in a drive (insert_disc.rs).
    Disc,
    /// The archive a game came in, for RetroAchievements.
    AchievementsArchive,
    /// A document or picture, one of a game's manuals.
    Manual,
    /// The folder a mounted drive's changes go to.
    OverlayPath,
    /// The folder with a game's disc images, to make its profile from.
    DiscFolder,
    /// A game's installer, to make its profile from, and the folder it
    /// installs into.
    InstallerFile,
    InstallFolder,
}

struct Status {
    text: String,
    error: bool,
}

/// A setting's values listed over the page, for one to be picked.
struct Popup {
    /// The setting, or the field of a row of several.
    item: Item,
    /// The settings with each value (`Item::choices`), the one selected,
    /// the first one shown and how many the last frame showed.
    choices: Vec<Settings>,
    /// What the list says of each, where the setting's value doesn't say
    /// it (the hotkeys' custom profiles).
    labels: Option<Vec<String>>,
    selected: usize,
    scroll: usize,
    visible: usize,
}

/// Something on the window a click acts on.
#[derive(Clone, Copy, Debug)]
enum Target {
    Tab(Page),
    /// A row of the page's list (absolute, not scrolled).
    Row(usize),
    /// The ◄ or ► of a setting.
    Step(usize, isize),
    /// A setting's value, which a click changes as Enter does, and the
    /// button of a field of a row of several (`Item::fields`).
    Button(usize),
    RowField(usize, usize),
    Key(UiKey),
    Field(Field),
    GameField(GameField),
    ImageField(ImageField),
    BrowserRow(usize),
    /// A drive's button over the listing (Windows).
    BrowserDrive(usize),
    /// A line of the `[autoexec]` editor.
    EditorLine(usize),
    /// A row of the gamepad mapping's editor, or of its list of actions.
    PadRow(usize),
    /// A row of the room browser, a control of its prompt, and a button of
    /// the room this instance hosts.
    RoomRow(usize),
    RoomField(RoomField),
    RoomButton(RoomButton),
    /// The room browser's tab of the rooms online (or on this network).
    RoomsOnline(bool),
    /// A line of the VR page's scene list.
    SceneRow(usize),
    PhoneRow(usize),
    /// A line of the almanac's list.
    AlmanacRow(usize),
    /// A line of the profile made from a game's disc images.
    DiscRow(DiscRow),
    /// A control of the profile made from an installer file.
    InstallerField(InstallerField),
    /// A value of the popup list, and the rest of it.
    PopupRow(usize),
    Popup,
    /// The help's text.
    Help,
}

struct Hit {
    row: usize,
    col: usize,
    width: usize,
    target: Target,
}

pub struct ConfigUi {
    frontend: Frontend,
    open: bool,
    page: Page,
    /// Selected row of the page and the first one shown.
    row: usize,
    scroll: usize,
    /// The field of a row of several that Left and Right change.
    field: usize,
    settings: Settings,
    /// The memory the settings gave when they last changed
    /// (`Settings::memory_mb`), to tell when another CPU or display
    /// adapter changes its default.
    memory_mb: usize,
    drives: Vec<DriveInfo>,
    /// What a booted system has of them, while one runs.
    booted: Option<BootView>,
    config_file: Option<PathBuf>,
    // The next launch can use a different layout from this session.
    portable_marker: Option<PathBuf>,
    portable_default: bool,
    home: Option<PathBuf>,
    status: Option<Status>,
    /// The AWE32 ROM's download under way.
    awe32_download: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    /// The Sound Canvas ROMs' download: the set asked about, and the
    /// download once the user agreed to it.
    confirm_sc55: Option<&'static crate::sc55::rom::Romset>,
    /// The status line's text while it says that a MIDI module can't play,
    /// which ROMs put in their folder make untrue.
    module_line: Option<String>,
    sc55_download: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    /// The question before a board's Glide DOS overlay is downloaded,
    /// and the download going on.
    confirm_glide: Option<&'static crate::voodoo::overlay::Overlay>,
    /// The question about a game's own overlay (glide_box.rs).
    glide_box: Option<glide_box::GlideBox>,
    /// The question about a game's drives (outside_box.rs).
    outside_box: Option<outside_box::OutsideBox>,
    /// The question about the almanac's settings (almanac_box.rs).
    almanac_box: Option<almanac_box::AlmanacBox>,
    /// The question before the first request (consent_box.rs).
    consent_box: Option<consent_box::ConsentBox>,
    /// The known-good settings' revision and how the configuration in
    /// use compares with them (`Host::known_good`), and the question
    /// before they are restored.
    known_good: Option<(String, crate::known_good::Check)>,
    confirm_known_good: bool,
    glide_download: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    /// The selected setting's value being typed, or picked from a list.
    edit: Option<TextField>,
    popup: Option<Popup>,
    dialog: Option<MountDialog>,
    /// Making a new disk image.
    image_dialog: Option<ImageDialog>,
    browser: Option<(Browser, Pick)>,
    browser_scroll: usize,
    /// Where the last frame put the panel, and what can be clicked on it.
    layout: Option<Layout>,
    hits: Vec<Hit>,
    /// Rows of the list the last frame showed, for Page Up and Down.
    visible: usize,
    /// What the Mixer page's meters show (`set_mixer_status`): how loud
    /// each source is, falling slowly, and whether the output is muted.
    levels: [f32; CHANNELS],
    muted: bool,
    /// The Games page: the profiles, the one running, a new one being
    /// made, and one asked to be deleted, or reset (`confirm_reset`).
    games: Vec<GameEntry>,
    active_game: Option<String>,
    config_sources: Option<String>,
    /// Where the settings of the game playing come from, and those of them
    /// that the next save leaves to the configuration again (origin.rs).
    profile_layer: Option<ProfileLayer>,
    inherit: Vec<SettingKey>,
    game_dialog: Option<GameDialog>,
    confirm_delete: Option<usize>,
    confirm_reset: bool,
    /// What to tell the user once the window has closed (a game launched).
    notice: Option<String>,
    /// A game's manuals, the one open shown over the picture
    /// (manual.rs), and the layer its page is drawn in where the frontend
    /// has one.
    manual: Option<manual::ManualView>,
    /// The ways to start a game being launched (launch.rs).
    chooser: Option<launch::Chooser>,
    /// The disc to put in a drive, picked over the program (Ctrl+F4).
    insert_disc: Option<insert_disc::InsertDisc>,
    /// A game launch awaiting confirmation to close the running program.
    confirm_launch: Option<launch::PendingLaunch>,
    /// The question about a drive that a running program may need.
    pull: Option<drives::Pull>,
    /// Where the manuals were left, for opening them there again.
    manual_places: manual::Places,
    pixel_scale: (f32, f32),
    /// How many frame pixels each of the overlays' takes (`set_zoom`).
    zoom: usize,
    layered: bool,
    layer: Option<Layer>,
    layer_generation: u64,
    /// The layer scaled for a screenshot or recording (`with_layer`): by
    /// its generation and size.
    layer_scaled: Option<ScaledLayer>,
    /// The Cheats page's search.
    cheats: cheats::Cheats,
    /// The Achievements page.
    achievements: achievements::Achievements,
    /// What the Stats page shows (`set_stats`), and the graphs the last
    /// frame drew as text, drawn over it in pixels.
    stats: Option<crate::stats::StatsView>,
    plots: Vec<Plot>,
    /// Whether the performance overlay shows over the picture while the
    /// window is closed.
    overlay: bool,
    /// Space on the Mixer or Stats page turned the program's running
    /// there the other way from `pause_in_settings`'s, until the page
    /// changes or the window closes.
    run_toggled: bool,
    /// The States page's save or load, waiting for its "please wait" to
    /// show.
    state_job: Option<states::StateJob>,
    /// Whether the sound overlay shows (Ctrl+Shift+A), and what it shows
    /// (`set_sound_view`).
    sound_overlay: bool,
    sound_view: Option<crate::audio::SoundView>,
    /// The States page: the slots, whether there is anywhere to keep
    /// states, and the pictures the last frame drew in pixels (the cell
    /// of their top left corner).
    states: Vec<SlotView>,
    states_available: bool,
    pictures: Vec<((usize, usize), Frame)>,
    /// The programs Windows setups installed (installed.rs), the groups
    /// open, the suggestion of a `[launch]` game, and the icons the last
    /// frame drew, 16 by 16 RGBA at a cell.
    installed: Vec<crate::win32::installed::InstalledGroup>,
    /// `installed` was read since the window opened (`read_installed`).
    installed_read: bool,
    installed_open: Vec<String>,
    /// The pages whose rare rows show under their "More settings" row,
    /// kept until the program quits.
    unfolded: Vec<Page>,
    suggest: Option<installed::Suggest>,
    icons: Vec<((usize, usize), Vec<u8>)>,
    /// The `[autoexec]` commands being edited.
    autoexec: Option<AutoexecEditor>,
    /// A game's gamepad mapping being edited (pad_editor.rs).
    pad_editor: Option<pad_editor::PadEditor>,
    /// The key being handled is one the pad pressed (`pad_key`).
    from_pad: bool,
    /// The LAN's rooms being browsed.
    rooms: Option<RoomBrowser>,
    /// The VR scenes to choose from, rust-dos.com's list of them once
    /// asked for, and the one downloading (scenes.rs).
    scenes: Option<SceneList>,
    scene_catalog: scenes::Catalog,
    /// The modem's phonebook, and rust-dos.com's list of boards once asked
    /// for (phonebook.rs).
    phonebook: Option<PhoneList>,
    phone_catalog: phonebook::Catalog,
    /// The almanac's games and their settings, to fetch from or report to
    /// (almanac.rs).
    almanac: Option<AlmanacView>,
    /// A game's profile being made from its disc images (disc_game.rs).
    disc_game: Option<DiscView>,
    /// One being made from an installer file (installer_game.rs).
    installer_game: Option<InstallerView>,
    /// Whether the host makes both (`Host::makes_disc_games`): the Games
    /// page has a row for each.
    disc_games: bool,
    /// The sound visualizer while it shows (sound_viz.rs).
    sound_viz: Option<sound_viz::SoundViz>,
    /// The front end's hotkeys, which the window's texts name: the
    /// `rust-dos` profile's unless the front end says otherwise
    /// (`set_hotkeys`).
    hotkeys: crate::hotkeys::Hotkeys,
    /// The Hotkeys page: custom profiles, and a rebind under way.
    hotkeys_page: hotkeys_page::HotkeysPage,
    /// The settings as a BIOS setup, while it shows (setup.rs).
    setup: Option<setup::Setup>,
    scene_download: Option<scenes::SceneDownload>,
    /// The help shown over everything (F1).
    help: Option<help::HelpView>,
}

/// A graph for `draw::plot`.
struct Plot {
    cells: (usize, usize, usize, usize),
    values: Vec<f32>,
    max: f32,
    color: Rgb,
}

impl Default for ConfigUi {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigUi {
    /// The rust-dos program's window.
    pub fn new() -> Self {
        Self::for_frontend(Frontend::DESKTOP)
    }

    /// The hotkeys the front end takes, as `[hotkeys]` binds them, for
    /// the texts that name them.
    pub fn set_hotkeys(&mut self, hotkeys: crate::hotkeys::Hotkeys) {
        self.hotkeys = hotkeys;
    }

    /// The key of `action` as the texts name it, or None if it has none.
    fn hotkey(&self, action: crate::hotkeys::Action) -> Option<String> {
        self.hotkeys.key_text(action)
    }

    pub fn for_frontend(frontend: Frontend) -> Self {
        Self {
            frontend,
            open: false,
            page: Page::Games,
            row: 0,
            scroll: 0,
            field: 0,
            settings: Settings::default(),
            memory_mb: Settings::default().memory_mb(),
            drives: Vec::new(),
            booted: None,
            config_file: None,
            portable_marker: None,
            portable_default: false,
            home: None,
            status: None,
            edit: None,
            popup: None,
            dialog: None,
            image_dialog: None,
            browser: None,
            browser_scroll: 0,
            layout: None,
            hits: Vec::new(),
            visible: 10,
            levels: [0.0; CHANNELS],
            muted: false,
            games: Vec::new(),
            active_game: None,
            config_sources: None,
            profile_layer: None,
            inherit: Vec::new(),
            game_dialog: None,
            confirm_delete: None,
            confirm_reset: false,
            notice: None,
            manual: None,
            chooser: None,
            insert_disc: None,
            confirm_launch: None,
            pull: None,
            manual_places: manual::Places::default(),
            pixel_scale: (1.0, 1.0),
            zoom: 1,
            layered: false,
            layer: None,
            layer_generation: 0,
            layer_scaled: None,
            cheats: cheats::Cheats::default(),
            achievements: achievements::Achievements::default(),
            stats: None,
            plots: Vec::new(),
            overlay: false,
            sound_overlay: false,
            sound_view: None,
            states: Vec::new(),
            states_available: false,
            pictures: Vec::new(),
            installed: Vec::new(),
            installed_read: false,
            installed_open: Vec::new(),
            unfolded: Vec::new(),
            suggest: None,
            icons: Vec::new(),
            autoexec: None,
            pad_editor: None,
            from_pad: false,
            rooms: None,
            scenes: None,
            scene_catalog: scenes::Catalog::default(),
            phonebook: None,
            phone_catalog: phonebook::Catalog::default(),
            almanac: None,
            disc_game: None,
            installer_game: None,
            disc_games: false,
            sound_viz: None,
            hotkeys: crate::hotkeys::HotkeySettings::default().table(),
            hotkeys_page: hotkeys_page::HotkeysPage::default(),
            setup: None,
            scene_download: None,
            help: None,
            awe32_download: None,
            confirm_sc55: None,
            module_line: None,
            sc55_download: None,
            confirm_glide: None,
            glide_box: None,
            outside_box: None,
            almanac_box: None,
            consent_box: None,
            known_good: None,
            confirm_known_good: false,
            glide_download: None,
            run_toggled: false,
            state_job: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether the machine waits while the window is open: on every
    /// page with `pause_in_settings=all` (or `true`), and with
    /// `not_mixer_stats` but for the Mixer and Stats pages, where it
    /// plays on to be heard and measured. Space there runs or stops it
    /// (`runs_on_page`). A manual or a launch's question over the page
    /// pauses it all the same; nothing does with `false`.
    pub fn pauses_machine(&self) -> bool {
        let over = self.manual.is_some()
            || self.chooser.is_some()
            || self.insert_disc.is_some()
            || self.confirm_launch.is_some()
            || self.outside_box.is_some();
        // The program waits for the box's answer whatever the setting.
        let asks = self.almanac_box.is_some() || self.consent_box.is_some();
        if self.open && (self.glide_box.is_some() || asks) {
            return true;
        }
        self.open
            && self.settings.pause_in_settings != PauseInSettings::Never
            && (over || !self.runs_on_page())
    }

    /// Whether the page is one that Space runs the program behind (Mixer
    /// and Stats), as `pause_in_settings` allows.
    fn page_can_run(&self) -> bool {
        matches!(self.page, Page::Mixer | Page::Stats)
            && self.settings.pause_in_settings != PauseInSettings::Never
    }

    /// Whether the program runs behind the Mixer or Stats page: there by
    /// default with `pause_in_settings=not_mixer_stats`, and the other way after
    /// Space.
    pub(super) fn runs_on_page(&self) -> bool {
        self.page_can_run()
            && (self.settings.pause_in_settings == PauseInSettings::NotMixerOrStats)
                != self.run_toggled
    }

    /// Whether the Mixer page plays the sources' last seconds over again
    /// (`Mixer::preview`): while it pauses the program, with nothing over
    /// it, so that a volume being set is heard.
    pub fn previews_mixer(&self) -> bool {
        self.open
            && self.page == Page::Mixer
            && self.pauses_machine()
            && self.manual.is_none()
            && self.chooser.is_none()
            && self.insert_disc.is_none()
            && self.confirm_launch.is_none()
            && self.glide_box.is_none()
            && self.outside_box.is_none()
            && self.almanac_box.is_none()
            && self.consent_box.is_none()
    }

    /// Take the line about a MIDI module's ROMs away once they are there.
    fn poll_module_line(&mut self) {
        let Some(line) = &self.module_line else {
            return;
        };
        let shows = self.status.as_ref().is_some_and(|s| s.text == *line);
        if !shows {
            self.module_line = None;
        } else if values::module_found(&self.settings) {
            self.module_line = None;
            self.status = None;
        }
    }

    /// What the window keeps up to date while it is open, for the frontend
    /// to call every frame: the room browser and the Achievements page.
    pub fn poll(&mut self, host: &mut dyn Host) {
        let open = self.open;
        self.poll_state_job(host);
        // A load closed the window: the rest waits for the next frame, as
        // a download done now would apply the settings from before the
        // load over the machine's.
        if open && !self.open {
            return;
        }
        self.poll_module_line();
        self.poll_rooms(host);
        self.poll_achievements(host);
        self.poll_awe32_download(host);
        self.poll_sc55_download(host);
        self.poll_glide_download(host);
        self.poll_scenes(host);
        self.poll_phonebook();
        self.poll_almanac();
        self.poll_disc_game(host);
    }

    /// Download the AWE32's ROM on a thread of its own, into rust-dos's
    /// directory, where the card finds it.
    fn download_awe32_rom(&mut self) {
        if self.awe32_download.is_some() {
            self.info("The AWE32 ROM is downloading...");
            return;
        }
        let Some(dest) = crate::awe32::rom::download_path() else {
            self.error("There is no directory for rust-dos's files to download the ROM into");
            return;
        };
        let (done, result) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("awe32-rom".to_string()).spawn(move || {
            let _ = done.send(crate::awe32::rom::download(&dest).map(|()| dest));
        });
        match spawned {
            Ok(_) => {
                self.awe32_download = Some(result);
                self.info(format!("Downloading the AWE32 ROM from {}...", crate::awe32::rom::DOWNLOAD_URL));
            }
            Err(e) => self.error(format!("The download didn't start: {}", e)),
        }
    }

    /// The download's result, once it has one: the card gets the ROM.
    fn poll_awe32_download(&mut self, host: &mut dyn Host) {
        let Some(result) = &self.awe32_download else { return };
        let outcome = match result.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("the download stopped".to_string()),
        };
        self.awe32_download = None;
        match outcome {
            Ok(path) => {
                let shown = contract_home(&path, self.home.as_deref());
                self.settings.sound.awe32rom = Some(path);
                self.changed(Item::Awe32Rom, host);
                self.info(format!("The AWE32 ROM is in {}", shown));
                self.row = self.row.min(self.row_count().saturating_sub(1));
            }
            Err(e) => self.error(format!("The AWE32 ROM: {}", e)),
        }
    }

    /// RetroAchievements' account changed outside the window (logging in
    /// gave a token): the settings have it, to show and save.
    pub fn sync_achievements(&mut self, username: &str, token: &str) {
        self.settings.achievements.username = username.to_string();
        self.settings.achievements.token = token.to_string();
    }

    /// Display Properties picked the built-in Windows' desktop depth: the
    /// window shows it as the setting (`Bus::win32_depth_changed`). A
    /// list open has the settings from before, which would take the depth
    /// back if picked from: it closes, as for the mixer (`sync_mixer`).
    pub fn sync_win32_depth(&mut self, depth: crate::config::DesktopDepth) {
        if self.settings.win32_depth != depth {
            self.settings.win32_depth = depth;
            self.popup = None;
        }
    }

    /// The mixer's settings changed outside the window (the MIXER
    /// command): show them as they are now, and change them from there.
    pub fn sync_mixer(&mut self, mixer: crate::mixer::MixerSettings) {
        let before = self.items();
        self.settings.mixer = mixer;
        // An effect turned off takes its mix off the page: the cursor stays
        // on its setting, or on the one above the setting that went. A list
        // open has the mixer as it was.
        if before.get(self.row).is_some() {
            let after = self.items();
            self.row = before[..=self.row].iter().rev().find_map(|i| after.iter().position(|a| a == i)).unwrap_or(0);
        }
        self.row = self.row.min(self.row_count().saturating_sub(1));
        self.popup = None;
    }

    /// What the Stats page and the performance overlay show, for the
    /// frontend to hand over every frame while the window is open or the
    /// overlay shows (`overlay_shown`).
    pub fn set_stats(&mut self, view: crate::stats::StatsView) {
        self.stats = Some(view);
    }

    /// How loud each sound source was since the last frame (see
    /// `Mixer::take_peaks`), and whether the output is muted, for the
    /// Mixer page's meters.
    pub fn set_mixer_status(&mut self, muted: bool, peaks: [f32; CHANNELS]) {
        // The meters fall about 20 dB a second.
        for (level, peak) in self.levels.iter_mut().zip(peaks) {
            *level = peak.max(*level * 0.96);
        }
        self.muted = muted;
    }

    /// Open on the current settings and drives. `config_file` is where
    /// Save writes, if there is a file.
    pub fn open(&mut self, settings: &Settings, config_file: Option<PathBuf>, host: &dyn Host) {
        self.open = true;
        self.installed_read = false;
        self.settings = settings.clone();
        self.memory_mb = settings.memory_mb();
        self.drives = host.drives();
        self.booted = host.booted();
        self.config_file = config_file;
        if Item::PortableMode.available(self.frontend) {
            self.portable_marker = crate::hostdirs::portable_marker().ok();
            self.portable_default = self.portable_marker.as_ref().is_some_and(|p| p.is_file());
        }
        self.home = crate::hostdirs::home_dir();
        self.status = None;
        self.edit = None;
        self.popup = None;
        self.dialog = None;
        self.image_dialog = None;
        self.browser = None;
        self.game_dialog = None;
        self.autoexec = None;
        self.pad_editor = None;
        self.rooms = None;
        self.scenes = None;
        self.phonebook = None;
        self.almanac = None;
        self.disc_game = None;
        self.installer_game = None;
        self.help = None;
        self.put_away_manual();
        self.manual = None;
        self.chooser = None;
        self.insert_disc = None;
        self.confirm_launch = None;
        self.confirm_delete = None;
        self.pull = None;
        self.confirm_sc55 = None;
        self.confirm_glide = None;
        self.confirm_known_good = false;
        self.cheats.edit = None;
        self.achievements.edit = None;
        self.hotkeys_page.cancel();
        self.hotkeys_page.dir = crate::hotkeys::custom_dir();
        self.hotkeys_page.refresh();
        self.cheats.refresh(host);
        self.achievements.edit = None;
        self.achievements.refresh(host);
        self.refresh_games(host);
        self.refresh_states(host);
    }

    /// What the window has to tell the user after it closed, for the
    /// frontend to show over the picture.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn close(&mut self) {
        self.open = false;
        self.run_toggled = false;
        self.state_job = None;
        self.hotkeys_page.cancel();
        self.setup = None;
        self.layout = None;
        self.hits.clear();
        self.put_away_manual();
        self.manual = None;
        self.chooser = None;
        self.insert_disc = None;
        self.confirm_launch = None;
        self.pull = None;
        self.glide_box = None;
        self.outside_box = None;
        self.almanac_box = None;
        self.consent_box = None;
        self.suggest = None;
        self.layer = None;
    }

    /// Ask before launching `id` would close the program currently running.
    pub fn confirm_launch(&mut self, id: &str, variant: Option<String>, tool: bool) {
        self.confirm_launch_request(id, variant, tool, true);
    }

    fn confirm_launch_request(&mut self, id: &str, variant: Option<String>, tool: bool, variant_selected: bool) {
        self.chooser = None;
        self.insert_disc = None;
        self.pull = None;
        self.status = None;
        self.confirm_launch = Some(launch::PendingLaunch { id: id.to_string(), variant, tool, variant_selected });
    }

    /// Ask before a game launch without a selected variant would close the
    /// program currently running.
    pub fn confirm_game_launch(&mut self, id: &str) {
        self.confirm_launch_request(id, None, false, false);
    }

    /// Whether a Y/N launch confirmation is waiting for input.
    pub fn awaiting_launch_confirmation(&self) -> bool {
        self.confirm_launch.is_some()
    }

    fn confirm_launch_key(&mut self, key: UiKey, host: &mut dyn Host) {
        match key {
            UiKey::Enter | UiKey::Char('y' | 'Y') => {
                let Some(pending) = self.confirm_launch.take() else { return };
                host.close_program();
                let launch = if pending.variant_selected && host.launch_choices(&pending.id).is_some() {
                    host.launch_variant(&pending.id, pending.variant.as_deref(), pending.tool)
                } else {
                    host.launch_game(&pending.id)
                };
                match launch {
                    Ok(message) => {
                        self.close();
                        self.notice = Some(message);
                    }
                    Err(e) => self.error(e),
                }
            }
            UiKey::Char('n' | 'N') | UiKey::Esc => {
                self.confirm_launch = None;
                self.status = None;
            }
            _ => {}
        }
    }

    fn row_count(&self) -> usize {
        match self.page {
            // "+ Mount a drive", and "+ Create a disk image" with the
            // host's files.
            Page::Drives => self.drives.len() + 1 + self.frontend.host_files as usize,
            Page::Games => self.installed_base() + self.installed_rows().len(),
            Page::States => self.states.len(),
            Page::Cheats => self.cheats.rows().len(),
            Page::Achievements => self.achievements.rows(self.active_game.is_some()).len(),
            Page::Stats => 0,
            Page::Hotkeys => self.hotkey_rows().len(),
            _ => self.items().len(),
        }
    }

    /// The page's settings that the frontend has and that mean something
    /// as the settings are: the common ones, then the "More settings"
    /// row with the rare ones under it while the page has them unfolded.
    fn items(&self) -> Vec<Item> {
        let shown = |item: &Item| item.available(self.frontend) && item.shown(&self.settings);
        let (rare, mut items): (Vec<Item>, Vec<Item>) =
            self.page.items().iter().copied().filter(shown).partition(|item| item.rare());
        if !rare.is_empty() {
            items.push(Item::MoreSettings);
            if self.unfolded.contains(&self.page) {
                items.extend(rare);
            }
        }
        items
    }

    /// The rare rows of the page, shown or not, and those of them whose
    /// settings differ from the defaults.
    fn folded_rows(&self) -> (usize, usize) {
        let shown = |item: &&Item| {
            item.rare() && item.available(self.frontend) && item.shown(&self.settings)
        };
        let rows: Vec<Item> = self.page.items().iter().filter(shown).copied().collect();
        let default = Settings::default();
        let changed =
            crate::config::changed_values(&self.settings, &default, self.home.as_deref());
        let differs = |item: &Item| item.keys().iter().any(|key| changed.contains(key));
        (rows.len(), rows.iter().filter(|item| differs(item)).count())
    }

    /// Show the page's rare rows under its "More settings" row, or fold
    /// them away, the cursor staying on that row.
    fn set_unfolded(&mut self, unfolded: bool) {
        self.unfolded.retain(|&page| page != self.page);
        if unfolded {
            self.unfolded.push(self.page);
        }
        if let Some(row) = self.items().iter().position(|&i| i == Item::MoreSettings) {
            self.row = row;
        }
    }

    fn item(&self) -> Option<Item> {
        self.items().get(self.row).copied()
    }

    fn info(&mut self, text: impl Into<String>) {
        self.status = Some(Status { text: text.into(), error: false });
    }

    fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status { text: text.into(), error: true });
    }

}

/// The columns `hints` take with `gap` columns between them.
fn hints_width(hints: &[(&str, &str, UiKey)], gap: usize) -> usize {
    let words: usize = hints.iter().map(|(key, action, _)| key.chars().count() + 1 + action.len()).sum();
    words + gap * hints.len().saturating_sub(1)
}

/// The keys of the hint that changes the page.
const PAGE_KEYS: &str = "Tab/Shift+Tab";

/// Drops hints, rightmost first, until they fit in `width` columns at the
/// narrow gap, keeping the first one and the ones every page shares (Tab,
/// F2, F1 and above all Esc), so a crowded page still shows how to leave.
/// The page's hint gives up its Shift+Tab first, before any hint goes.
fn fit_hints(hints: &mut Vec<(&str, &str, UiKey)>, width: usize) {
    use UiKey::*;
    if hints_width(hints, 1) > width
        && let Some(hint) = hints.iter_mut().find(|h| h.0 == PAGE_KEYS)
    {
        hint.0 = "Tab";
    }
    while hints_width(hints, 1) > width {
        let Some(at) = (1..hints.len()).rev().find(|&i| !matches!(hints[i].2, Esc | Help | Tab | Save)) else {
            break;
        };
        hints.remove(at);
    }
}

/// `text` shortened to `width` columns, with "..." in the middle, keeping
/// more of the end (a path's file name).
fn fit(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return text.to_string();
    }
    if width <= 3 {
        return chars[..width].iter().collect();
    }
    let head = (width - 3) / 3;
    let tail = width - 3 - head;
    format!(
        "{}...{}",
        chars[..head].iter().collect::<String>(),
        chars[chars.len() - tail..].iter().collect::<String>()
    )
}

#[cfg(test)]
mod tests;

/// Whether a drive is a disk image a system can boot from.
/// Whether a booted system gets `info`'s host directory as a hard disk:
/// D: to Y:, unless mounted with `-noshare`, and C: with `-share`.
fn shareable(info: &DriveInfo) -> bool {
    let share = info.mount.as_ref().and_then(|m| m.opts.share);
    info.kind == DriveKind::HardDisk && info.root.is_some() && share.unwrap_or((3..25).contains(&info.drive))
}

fn bootable(info: &DriveInfo) -> bool {
    info.image.is_some() && matches!(info.kind, DriveKind::HardDisk | DriveKind::Floppy)
}
