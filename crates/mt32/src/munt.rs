//! munt's library and the synthesizer it plays.

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use libloading::Library;

use crate::Mt32Model;

/// Frames munt renders at a time.
const BLOCK: usize = 64;

/// Directories a frontend adds to those looked in for the ROMs.
static SEARCH_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Look for `mt32-roms` in `dir` too, before the usual places.
pub fn add_search_dir(dir: PathBuf) {
    let mut dirs = SEARCH_DIRS.lock().unwrap_or_else(|e| e.into_inner());
    if !dirs.contains(&dir) {
        dirs.push(dir);
    }
}

/// Where the ROMs are looked for without an `mt32roms` setting: the
/// frontend's directories, rust-dos's own, DOSBox Staging's, and where
/// Linux packages of munt's ROM data put them. Last comes the folder that
/// rust-dos up to 1.11 took for Staging's on Windows and macOS: its log
/// named it, so ROMs may be there.
pub fn default_rom_dirs() -> Vec<PathBuf> {
    let frontend = SEARCH_DIRS.lock().unwrap_or_else(|e| e.into_inner());
    let mut dirs: Vec<PathBuf> = frontend.iter().map(|dir| dir.join("mt32-roms")).collect();
    drop(frontend);
    if let Some(user) = rust_dos_hostdirs::user_dir() {
        dirs.push(user.join("mt32-roms"));
    }
    if let Some(staging) = rust_dos_hostdirs::dosbox_staging_dir() {
        dirs.push(staging.join("mt32-roms"));
    }
    if cfg!(unix) {
        dirs.push(PathBuf::from("/usr/share/mt32-rom-data"));
        dirs.push(PathBuf::from("/usr/local/share/mt32-rom-data"));
    }
    if let Some(config) = rust_dos_hostdirs::config_dir() {
        let dir = config.join("dosbox").join("mt32-roms");
        // On Linux it is Staging's own.
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

// ---------------------------------------------------------------------------
// The library's C interface (mt32emu/c_interface/c_interface.h).

type Context = *mut c_void;

#[repr(C)]
struct RomInfo {
    control_rom_id: *const c_char,
    control_rom_description: *const c_char,
    control_rom_sha1_digest: *const c_char,
    pcm_rom_id: *const c_char,
    pcm_rom_description: *const c_char,
    pcm_rom_sha1_digest: *const c_char,
}

/// The first version of munt's report handler interface: the callbacks it
/// makes. The ones left out (None) get munt's own handling.
#[repr(C)]
struct ReportHandlerV0 {
    get_version_id: Option<extern "C" fn(ReportHandler) -> c_int>,
    // The va_list is passed as a pointer on every host rust-dos builds for;
    // it is never looked at.
    print_debug: Option<extern "C" fn(*mut c_void, *const c_char, *mut c_void)>,
    on_error_control_rom: Option<extern "C" fn(*mut c_void)>,
    on_error_pcm_rom: Option<extern "C" fn(*mut c_void)>,
    show_lcd_message: Option<extern "C" fn(*mut c_void, *const c_char)>,
    on_midi_message_played: Option<extern "C" fn(*mut c_void)>,
    on_midi_queue_overflow: Option<extern "C" fn(*mut c_void) -> c_int>,
    on_midi_system_realtime: Option<extern "C" fn(*mut c_void, u8)>,
    on_device_reset: Option<extern "C" fn(*mut c_void)>,
    on_device_reconfig: Option<extern "C" fn(*mut c_void)>,
    on_new_reverb_mode: Option<extern "C" fn(*mut c_void, u8)>,
    on_new_reverb_time: Option<extern "C" fn(*mut c_void, u8)>,
    on_new_reverb_level: Option<extern "C" fn(*mut c_void, u8)>,
    on_poly_state_changed: Option<extern "C" fn(*mut c_void, u8)>,
    on_program_changed: Option<extern "C" fn(*mut c_void, u8, *const c_char, *const c_char)>,
}

/// `mt32emu_report_handler_i`: a union of pointers to the interface's
/// versions, of which rust-dos gives the first.
#[repr(C)]
#[derive(Clone, Copy)]
struct ReportHandler {
    v0: *const ReportHandlerV0,
}

extern "C" fn report_version(_: ReportHandler) -> c_int {
    0
}

extern "C" fn print_debug(_: *mut c_void, _: *const c_char, _: *mut c_void) {}

/// What the MT-32 shows on its display: the messages games send it
/// ("Insert Buckazoid" and the like).
extern "C" fn show_lcd_message(instance: *mut c_void, message: *const c_char) {
    if instance.is_null() || message.is_null() {
        return;
    }
    // SAFETY: `instance` is the `Mutex` of the `Mt32` that created the
    // context, which outlives it; munt passes a NUL-terminated string.
    let lcd = unsafe { &*(instance as *const Mutex<Option<String>>) };
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy().trim().to_string();
    if let Ok(mut lcd) = lcd.lock() {
        *lcd = Some(text);
    }
}

static REPORT_HANDLER: ReportHandlerV0 = ReportHandlerV0 {
    get_version_id: Some(report_version),
    print_debug: Some(print_debug),
    on_error_control_rom: None,
    on_error_pcm_rom: None,
    show_lcd_message: Some(show_lcd_message),
    on_midi_message_played: None,
    on_midi_queue_overflow: None,
    on_midi_system_realtime: None,
    on_device_reset: None,
    on_device_reconfig: None,
    on_new_reverb_mode: None,
    on_new_reverb_time: None,
    on_new_reverb_level: None,
    on_poly_state_changed: None,
    on_program_changed: None,
};

/// The library's functions rust-dos calls.
struct Api {
    version: unsafe extern "C" fn() -> *const c_char,
    create_context: unsafe extern "C" fn(ReportHandler, *mut c_void) -> Context,
    free_context: unsafe extern "C" fn(Context),
    // By their bytes: munt opens a path in the system's code page, which
    // on Windows has no name for many folders, such as a user's own.
    identify_rom_data: unsafe extern "C" fn(*mut RomInfo, *const u8, usize, *const c_char) -> c_int,
    add_rom_data: unsafe extern "C" fn(Context, *const u8, usize, *const c_char) -> c_int,
    set_stereo_output_samplerate: unsafe extern "C" fn(Context, f64),
    open_synth: unsafe extern "C" fn(Context) -> c_int,
    close_synth: unsafe extern "C" fn(Context),
    play_msg: unsafe extern "C" fn(Context, u32) -> c_int,
    play_sysex: unsafe extern "C" fn(Context, *const u8, u32) -> c_int,
    render_float: unsafe extern "C" fn(Context, *mut f32, u32),
}

impl Api {
    /// Look the functions up in `lib`.
    fn load(lib: &Library) -> Result<Self, String> {
        // SAFETY: the types are those of the declarations in munt's
        // c_interface.h, which has kept them since version 2.5.
        unsafe {
            macro_rules! f {
                ($name:literal) => {
                    *lib.get($name).map_err(|e| format!("libmt32emu has no {}: {}", String::from_utf8_lossy($name), load_error(e)))?
                };
            }
            Ok(Api {
                version: f!(b"mt32emu_get_library_version_string"),
                create_context: f!(b"mt32emu_create_context"),
                free_context: f!(b"mt32emu_free_context"),
                identify_rom_data: f!(b"mt32emu_identify_rom_data"),
                add_rom_data: f!(b"mt32emu_add_rom_data"),
                set_stereo_output_samplerate: f!(b"mt32emu_set_stereo_output_samplerate"),
                open_synth: f!(b"mt32emu_open_synth"),
                close_synth: f!(b"mt32emu_close_synth"),
                play_msg: f!(b"mt32emu_play_msg"),
                play_sysex: f!(b"mt32emu_play_sysex"),
                render_float: f!(b"mt32emu_render_float"),
            })
        }
    }
}

/// Where the library is looked for without an `mt32lib` setting, in this
/// order. By its name alone, Windows and macOS would look in the current
/// folder too, which can be a game's, and a file there would run in
/// rust-dos: there they are full paths. Linux looks for a name in its
/// library folders only.
fn libraries() -> Vec<PathBuf> {
    // The program's own folder, or the frontend's.
    let program = rust_dos_hostdirs::exe_dir();
    if cfg!(target_os = "windows") {
        // munt's own build names it after its major version, as the Windows
        // packages of rust-dos ship it.
        let names = ["mt32emu-2.dll", "mt32emu.dll", "libmt32emu-2.dll", "libmt32emu.dll"];
        let system = std::env::var_os("SystemRoot").map(|dir| Path::new(&dir).join("System32"));
        let dirs: Vec<PathBuf> = program.into_iter().chain(system).collect();
        names.iter().flat_map(|name| dirs.iter().map(move |dir| dir.join(name))).collect()
    } else if cfg!(target_os = "macos") {
        // Beside the program, in its bundle, and where Homebrew (on Apple
        // silicon and on Intel) and MacPorts put it.
        let names = ["libmt32emu.dylib", "libmt32emu.2.dylib"];
        let bundle = program.as_ref().and_then(|dir| Some(dir.parent()?.join("Frameworks")));
        let package = ["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"];
        let package = package.iter().map(PathBuf::from);
        let dirs: Vec<PathBuf> = program.into_iter().chain(bundle).chain(package).collect();
        names.iter().flat_map(|name| dirs.iter().map(move |dir| dir.join(name))).collect()
    } else {
        vec!["libmt32emu.so.2".into(), "libmt32emu.so".into()]
    }
}

/// Load the library at `path`. On Windows the libraries it needs come
/// from its own folder first.
fn load_library(path: &Path) -> Result<Library, String> {
    // SAFETY: loading runs the library's initializers, which munt's are
    // fine with.
    #[cfg(windows)]
    let loaded = unsafe {
        use libloading::os::windows;
        windows::Library::load_with_flags(path, windows::LOAD_WITH_ALTERED_SEARCH_PATH)
    }
    .map(Library::from);
    // SAFETY: as above.
    #[cfg(not(windows))]
    let loaded = unsafe { Library::new(path) };
    loaded.map_err(load_error)
}

/// Load libmt32emu: from `path` (`mt32lib`), or from where it is
/// installed (`libraries`).
fn open_library(path: Option<&Path>) -> Result<Library, String> {
    if let Some(path) = path {
        return load_library(path).map_err(|e| format!("{}: {}", path.display(), e));
    }
    let mut last = String::new();
    // One that is there but can't be loaded is the one to tell of, if no
    // other loads: Homebrew's for the Mac's other processor, say.
    let mut broken = None;
    for library in libraries() {
        let there = library.is_absolute() && library.exists();
        match load_library(&library) {
            Ok(lib) => return Ok(lib),
            Err(e) if there => {
                broken.get_or_insert_with(|| format!("{}: {}", library.display(), e));
            }
            Err(e) => last = e,
        }
    }
    if let Some(broken) = broken {
        return Err(broken);
    }
    Err(format!("munt's libmt32emu isn't installed ({})", last))
}

/// Why loading failed, as the system said it: libloading's own message is
/// only "dlopen failed" and keeps the system's reason as its source.
fn load_error(e: libloading::Error) -> String {
    match std::error::Error::source(&e) {
        Some(reason) => reason.to_string(),
        None => e.to_string(),
    }
}

/// A ROM munt identified: its id, e.g. "ctrl_mt32_1_07" or "pcm_cm32l".
struct Rom {
    id: String,
    path: PathBuf,
}

/// munt's ids for the files looked at, by path, size and time: the
/// settings window asks often, and a frontend's folder can hold many
/// other ROMs.
type Ids = HashMap<PathBuf, (u64, Option<SystemTime>, Vec<String>)>;
static IDS: Mutex<Option<Ids>> = Mutex::new(None);

/// The ROMs in `dir` that munt knows.
fn identify_roms(api: &Api, dir: &Path) -> Result<Vec<Rom>, String> {
    let listing = std::fs::read_dir(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let mut roms = Vec::new();
    // The ROMs and their halves are 32 KB to 1 MB, each a power of two:
    // what can't be one isn't read.
    let rom_sized = |len: u64| len.is_power_of_two() && (32 << 10..=1 << 20).contains(&len);
    for entry in listing.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !(meta.is_file() && rom_sized(meta.len())) {
            continue;
        }
        let (len, modified) = (meta.len(), meta.modified().ok());
        let mut known = IDS.lock().unwrap_or_else(|e| e.into_inner());
        let known = known.get_or_insert_with(HashMap::new);
        if let Some((l, m, ids)) = known.get(&path)
            && (*l, *m) == (len, modified)
        {
            roms.extend(ids.iter().map(|id| Rom {
                id: id.clone(),
                path: path.clone(),
            }));
            continue;
        }
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        let mut info = RomInfo {
            control_rom_id: std::ptr::null(),
            control_rom_description: std::ptr::null(),
            control_rom_sha1_digest: std::ptr::null(),
            pcm_rom_id: std::ptr::null(),
            pcm_rom_description: std::ptr::null(),
            pcm_rom_sha1_digest: std::ptr::null(),
        };
        // SAFETY: a valid out-structure and a buffer of the length given;
        // the ids point into the library's static tables.
        let rc = unsafe {
            (api.identify_rom_data)(&mut info, data.as_ptr(), data.len(), std::ptr::null())
        };
        let mut ids = Vec::new();
        for id in [info.control_rom_id, info.pcm_rom_id] {
            if rc >= 0 && !id.is_null() {
                // SAFETY: a NUL-terminated string of the library's.
                ids.push(unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned());
            }
        }
        roms.extend(ids.iter().map(|id| Rom {
            id: id.clone(),
            path: path.clone(),
        }));
        known.insert(path, (len, modified, ids));
    }
    roms.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(roms)
}

/// The control and PCM ROM to play `model` with. Halves of ROMs (the
/// `_a`/`_b` and `_l`/`_h` dumps) aren't put together.
fn pick_roms(roms: &[Rom], model: Mt32Model) -> Result<(&Rom, &Rom), String> {
    // The MT-32's own ROMs before the CM-32L's, the versions games were
    // written for first.
    const MT32: [&str; 9] = [
        "ctrl_mt32_1_07",
        "ctrl_mt32_1_06",
        "ctrl_mt32_1_05",
        "ctrl_mt32_1_04",
        "ctrl_mt32_bluer",
        "ctrl_mt32_2_07",
        "ctrl_mt32_2_06",
        "ctrl_mt32_2_04",
        "ctrl_mt32_2_03",
    ];
    const CM32L: [&str; 3] = ["ctrl_cm32l_1_02", "ctrl_cm32l_1_00", "ctrl_cm32ln_1_00"];
    let pair = |controls: &[&str], pcm: &str| {
        let control = controls.iter().find_map(|id| roms.iter().find(|r| r.id == *id))?;
        let pcm = roms.iter().find(|r| r.id == pcm)?;
        Some((control, pcm))
    };
    let found = match model {
        Mt32Model::Mt32 => pair(&MT32, "pcm_mt32"),
        Mt32Model::Cm32l => pair(&CM32L, "pcm_cm32l"),
        Mt32Model::Auto => pair(&CM32L, "pcm_cm32l").or_else(|| pair(&MT32, "pcm_mt32")),
    };
    found.ok_or_else(|| {
        let what = match model {
            Mt32Model::Mt32 => "an MT-32 control and PCM ROM",
            Mt32Model::Cm32l => "a CM-32L control and PCM ROM",
            Mt32Model::Auto => "a control and PCM ROM of the MT-32 or the CM-32L",
        };
        if roms.is_empty() {
            format!("no ROMs munt knows; it needs {}", what)
        } else {
            let ids: Vec<&str> = roms.iter().map(|r| r.id.as_str()).collect();
            format!("{} needed, found {}", what, ids.join(", "))
        }
    })
}

/// The ROMs to play with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// munt's id of the control ROM, e.g. "ctrl_mt32_1_07".
    control_id: String,
    control: PathBuf,
    pcm: PathBuf,
}

impl Found {
    /// The module the ROMs are of.
    pub fn module(&self) -> &'static str {
        if self.control_id.starts_with("ctrl_cm32l") {
            "CM-32L"
        } else {
            "MT-32"
        }
    }
}

/// Why the MT-32 can't play. As text, all of it, for the log; `short` and
/// `state` are what the window has room for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// munt's library isn't there or can't be used.
    Library(String),
    /// No folder has a ROM munt knows.
    NoRoms(String),
    /// There are ROMs, but no control and PCM ROM of the model.
    NoPair(String),
    /// munt refuses the ROMs, or doesn't start with them.
    Refused(String),
}

impl Problem {
    /// One line for the player.
    pub fn short(&self) -> &'static str {
        match self {
            Problem::Library(_) => "MT-32: munt's library is missing or can't be used",
            Problem::NoRoms(_) => "No MT-32 ROMs found",
            Problem::NoPair(_) => "MT-32: a ROM of the chosen model is missing",
            Problem::Refused(_) => "The MT-32 ROMs can't be used",
        }
    }

    /// What the ROMs' row says in place of the module found.
    pub fn state(&self) -> &'static str {
        match self {
            Problem::Library(_) => "no munt library",
            Problem::NoRoms(_) => "none found",
            Problem::NoPair(_) => "incomplete",
            Problem::Refused(_) => "unusable",
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (Problem::Library(text)
        | Problem::NoRoms(text)
        | Problem::NoPair(text)
        | Problem::Refused(text)) = self;
        f.write_str(text)
    }
}

/// The ROMs for `model` in `rom_dir`, or else in the first of
/// `default_rom_dirs` that has them.
fn find_with(api: &Api, rom_dir: Option<&Path>, model: Mt32Model) -> Result<Found, Problem> {
    let identify = |dir: &Path| identify_roms(api, dir);
    match rom_dir {
        Some(dir) => find_in(&[dir.to_path_buf()], true, model, identify),
        None => find_in(&default_rom_dirs(), false, model, identify),
    }
}

/// The ROMs for `model` in the first of `dirs` that has them, by what
/// `identify` knows in each. A folder that can't be read is a problem to
/// tell only where the user named it (`named`).
fn find_in(
    dirs: &[PathBuf],
    named: bool,
    model: Mt32Model,
    identify: impl Fn(&Path) -> Result<Vec<Rom>, String>,
) -> Result<Found, Problem> {
    let mut problems = Vec::new();
    let mut any = false;
    for dir in dirs {
        match identify(dir) {
            Ok(roms) => match pick_roms(&roms, model) {
                Ok((control, pcm)) => {
                    return Ok(Found {
                        control_id: control.id.clone(),
                        control: control.path.clone(),
                        pcm: pcm.path.clone(),
                    });
                }
                Err(e) => {
                    any |= !roms.is_empty();
                    problems.push(format!("{}: {}", dir.display(), e));
                }
            },
            Err(e) if named => problems.push(e),
            // A default directory that isn't there.
            Err(_) => {}
        }
    }
    if any {
        return Err(Problem::NoPair(problems.join("; ")));
    }
    if problems.is_empty() {
        let tried: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        problems.push(format!(
            "no MT-32 ROMs (mt32roms), looked in {}",
            tried.join(", ")
        ));
    }
    Err(Problem::NoRoms(problems.join("; ")))
}

/// The ROMs `Mt32::open` would play with, or why it can't.
pub fn find(
    rom_dir: Option<&Path>,
    model: Mt32Model,
    lib: Option<&Path>,
) -> Result<Found, Problem> {
    let library = open_library(lib).map_err(Problem::Library)?;
    let api = Api::load(&library).map_err(Problem::Library)?;
    find_with(&api, rom_dir, model)
}

/// What `find` was asked and answered lately, and when: the settings window
/// asks every frame, and munt reads each file to know it. While a game's
/// profile has ROMs of its own, the window asks for the main
/// configuration's too, so one answer isn't enough.
struct Lately {
    when: std::time::Instant,
    rom_dir: Option<PathBuf>,
    model: Mt32Model,
    lib: Option<PathBuf>,
    answer: Result<Found, Problem>,
}
static LATELY: Mutex<Vec<Lately>> = Mutex::new(Vec::new());

/// `find`, its answer kept for a couple of seconds.
pub fn find_cached(
    rom_dir: Option<&Path>,
    model: Mt32Model,
    lib: Option<&Path>,
) -> Result<Found, Problem> {
    let mut lately = LATELY.lock().unwrap_or_else(|e| e.into_inner());
    lately.retain(|l| l.when.elapsed() < std::time::Duration::from_secs(2));
    let asked = |l: &&Lately| {
        l.rom_dir.as_deref() == rom_dir && l.model == model && l.lib.as_deref() == lib
    };
    if let Some(l) = lately.iter().find(asked) {
        return l.answer.clone();
    }
    let answer = find(rom_dir, model, lib);
    lately.push(Lately {
        when: std::time::Instant::now(),
        rom_dir: rom_dir.map(Path::to_path_buf),
        model,
        lib: lib.map(Path::to_path_buf),
        answer: answer.clone(),
    });
    answer
}

/// A running MT-32.
pub struct Mt32 {
    api: Api,
    context: Context,
    /// The message on the display, until it is taken. munt keeps the
    /// address of the mutex, which the Arc doesn't move.
    lcd: Arc<Mutex<Option<String>>>,
    /// The control and PCM ROM, which munt doesn't copy and refers to for
    /// as long as the context lives.
    roms: [Vec<u8>; 2],
    /// A block of rendered frames (left, right interleaved) and how many
    /// were used.
    block: [f32; BLOCK * 2],
    at: usize,
    /// What plays, for the log: library version, model and ROMs.
    description: String,
    // Dropped last: the functions above live in it.
    _lib: Library,
}

// SAFETY: the context is only ever used from the thread that owns the
// `Mt32`, one call at a time; munt keeps no thread-local state.
unsafe impl Send for Mt32 {}

impl Mt32 {
    /// Start an MT-32 of `model` with the ROMs in `rom_dir` (or the first of
    /// `default_rom_dirs` with ROMs), at `rate` frames a second, from the
    /// library at `lib` or the system's.
    pub fn open(
        rom_dir: Option<&Path>,
        model: Mt32Model,
        lib: Option<&Path>,
        rate: u32,
    ) -> Result<Self, Problem> {
        let library = open_library(lib).map_err(Problem::Library)?;
        let api = Api::load(&library).map_err(Problem::Library)?;
        // SAFETY: returns a static string.
        let version = unsafe { CStr::from_ptr((api.version)()) }.to_string_lossy().into_owned();

        let found = find_with(&api, rom_dir, model)?;
        let name = found.module();
        let Found {
            control_id,
            control,
            pcm,
        } = found;
        let read = |rom: &Path| {
            std::fs::read(rom).map_err(|e| Problem::Refused(format!("{}: {}", rom.display(), e)))
        };
        let roms = [read(&control)?, read(&pcm)?];

        let lcd: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let handler = ReportHandler { v0: &REPORT_HANDLER };
        // SAFETY: the handler is static and the instance data (the mutex in
        // the Arc) lives as long as the context, which Drop frees first.
        let context = unsafe { (api.create_context)(handler, Arc::as_ptr(&lcd) as *mut c_void) };
        if context.is_null() {
            let text = "libmt32emu couldn't make a synthesizer".to_string();
            return Err(Problem::Refused(text));
        }
        let mut synth = Mt32 {
            api,
            context,
            lcd,
            roms,
            block: [0.0; BLOCK * 2],
            at: BLOCK,
            description: String::new(),
            _lib: library,
        };
        for (rom, data) in [&control, &pcm].into_iter().zip(&synth.roms) {
            // SAFETY: a live context, and a buffer of the length given that
            // `synth` keeps until Drop has freed the context.
            let rc = unsafe {
                let (data, len) = (data.as_ptr(), data.len());
                (synth.api.add_rom_data)(synth.context, data, len, std::ptr::null())
            };
            if rc < 0 {
                let text = format!("{}: libmt32emu refused it (error {})", rom.display(), rc);
                return Err(Problem::Refused(text));
            }
        }
        // SAFETY: a live context.
        unsafe { (synth.api.set_stereo_output_samplerate)(synth.context, rate as f64) };
        let rc = unsafe { (synth.api.open_synth)(synth.context) };
        if rc != 0 {
            // SAFETY: never opened, only freed by Drop.
            let text = format!("libmt32emu couldn't start the synthesizer (error {})", rc);
            return Err(Problem::Refused(text));
        }
        synth.description = format!(
            "{} ({}) from {} with munt {}",
            name,
            control_id.trim_start_matches("ctrl_"),
            control.parent().unwrap_or(Path::new("")).display(),
            version
        );
        Ok(synth)
    }

    /// The model, ROM and library that play, for the log.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// A channel message.
    #[inline]
    pub fn message(&mut self, status: u8, d1: u8, d2: u8) {
        let msg = status as u32 | (d1 as u32) << 8 | (d2 as u32) << 16;
        // SAFETY: an open synthesizer.
        unsafe { (self.api.play_msg)(self.context, msg) };
    }

    /// A System Exclusive message, without its F0h and F7h.
    pub fn sysex(&mut self, body: &[u8]) {
        let mut framed = Vec::with_capacity(body.len() + 2);
        framed.push(0xF0);
        framed.extend_from_slice(body);
        framed.push(0xF7);
        // SAFETY: an open synthesizer and a buffer of the length given.
        unsafe { (self.api.play_sysex)(self.context, framed.as_ptr(), framed.len() as u32) };
    }

    /// Silence the notes, as when a program ends. The timbres and patches
    /// programs sent stay, as they do in a real module.
    pub fn notes_off(&mut self) {
        for channel in 0..16u8 {
            self.message(0xB0 | channel, 64, 0);
            self.message(0xB0 | channel, 123, 0);
        }
    }

    /// The message the display shows, once, when it changes.
    pub fn take_lcd_message(&mut self) -> Option<String> {
        self.lcd.lock().ok()?.take()
    }

    /// One stereo frame at the rate the synthesizer was opened with, on the
    /// scale of 16-bit samples.
    #[inline]
    pub fn render(&mut self) -> (f32, f32) {
        if self.at == BLOCK {
            // SAFETY: an open synthesizer and room for BLOCK stereo frames.
            unsafe { (self.api.render_float)(self.context, self.block.as_mut_ptr(), BLOCK as u32) };
            self.at = 0;
        }
        let frame = (self.block[self.at * 2] * 32767.0, self.block[self.at * 2 + 1] * 32767.0);
        self.at += 1;
        frame
    }
}

impl Drop for Mt32 {
    fn drop(&mut self) {
        // SAFETY: the context is live until here; closing one that never
        // opened is allowed.
        unsafe {
            (self.api.close_synth)(self.context);
            (self.api.free_context)(self.context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom(id: &str) -> Rom {
        Rom { id: id.to_string(), path: PathBuf::from(id) }
    }

    #[test]
    fn models_pick_their_pairs() {
        let roms = [rom("ctrl_cm32l_1_02"), rom("ctrl_mt32_1_04"), rom("ctrl_mt32_1_07"), rom("pcm_cm32l"), rom("pcm_mt32")];
        let ids = |model| {
            let (c, p) = pick_roms(&roms, model).unwrap();
            (c.id.as_str(), p.id.as_str())
        };
        assert_eq!(ids(Mt32Model::Mt32), ("ctrl_mt32_1_07", "pcm_mt32"));
        assert_eq!(ids(Mt32Model::Cm32l), ("ctrl_cm32l_1_02", "pcm_cm32l"));
        assert_eq!(ids(Mt32Model::Auto), ("ctrl_cm32l_1_02", "pcm_cm32l"));
        // Auto falls back to the MT-32 without a pair of the CM-32L's.
        let roms = [rom("ctrl_mt32_1_04"), rom("pcm_cm32l"), rom("pcm_mt32")];
        assert_eq!(pick_roms(&roms, Mt32Model::Auto).unwrap().0.id, "ctrl_mt32_1_04");
    }

    #[test]
    fn a_control_rom_alone_is_not_enough() {
        let roms = [rom("ctrl_mt32_1_07")];
        let err = pick_roms(&roms, Mt32Model::Mt32).err().unwrap();
        assert!(err.contains("ctrl_mt32_1_07"), "{}", err);
        assert!(pick_roms(&[], Mt32Model::Auto).err().unwrap().contains("no ROMs"));
    }

    /// A folder whose name the system's code page doesn't have, as below a
    /// Windows user's own: munt couldn't open the files by their paths.
    /// Runs where munt's library and ROMs are, as tests/devices does.
    #[test]
    fn roms_play_from_a_folder_named_in_any_letters() {
        let roms = std::env::var_os("RUST_DOS_MT32_ROMS").map(PathBuf::from);
        let found = match find(roms.as_deref(), Mt32Model::Auto, None) {
            Ok(found) => found,
            Err(e) => return eprintln!("skipped, no MT-32: {}", e),
        };
        let name = format!(
            "rust-dos-mt32-{}-J\u{f6}rg-\u{418}\u{433}",
            std::process::id()
        );
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&found.control, dir.join("control.rom")).unwrap();
        std::fs::copy(&found.pcm, dir.join("pcm.rom")).unwrap();
        let problem = Mt32::open(Some(&dir), Mt32Model::Auto, None, 44100).err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(problem, None);
    }

    /// Staging's own folder is searched, and the one rust-dos took for it
    /// before on Windows and macOS, where a player may have put the ROMs.
    #[test]
    fn stagings_folder_and_the_one_searched_before_are_both_there() {
        let dirs = default_rom_dirs();
        let staging = rust_dos_hostdirs::dosbox_staging_dir().map(|d| d.join("mt32-roms"));
        let before = rust_dos_hostdirs::config_dir().map(|d| d.join("dosbox").join("mt32-roms"));
        for dir in [staging, before].into_iter().flatten() {
            let times = dirs.iter().filter(|d| **d == dir).count();
            assert_eq!(times, 1, "{} in {:?}", dir.display(), dirs);
        }
    }

    /// Two settings asked for in turn, as the window does with a game's
    /// profile, each keep their answer.
    #[test]
    fn answers_to_two_questions_are_kept_side_by_side() {
        let libs = ["no-such-munt-1", "no-such-munt-2"].map(Path::new);
        let ask = |lib| find_cached(None, Mt32Model::Auto, Some(lib));
        let first = libs.map(ask);
        assert!(
            first
                .iter()
                .all(|answer| matches!(answer, Err(Problem::Library(_))))
        );
        assert_eq!(libs.map(ask), first);
        let kept = LATELY.lock().unwrap();
        for lib in libs {
            let times = kept
                .iter()
                .filter(|l| l.lib.as_deref() == Some(lib))
                .count();
            assert_eq!(times, 1, "{}", lib.display());
        }
    }

    /// Half a set in the first folder doesn't hide the whole one in the
    /// next, and what is told apart is what the player has to do: find
    /// ROMs, or complete those there.
    #[test]
    fn the_folders_are_searched_in_order_and_the_problem_is_named() {
        let dirs = [
            PathBuf::from("gone"),
            PathBuf::from("half"),
            PathBuf::from("whole"),
        ];
        let identify = |dir: &Path| match dir.to_str().unwrap() {
            "half" => Ok(vec![rom("ctrl_cm32l_1_02")]),
            "whole" => Ok(vec![rom("ctrl_mt32_1_07"), rom("pcm_mt32")]),
            "empty" => Ok(vec![]),
            _ => Err("gone: not there".to_string()),
        };
        let find = |dirs: &[PathBuf], named| find_in(dirs, named, Mt32Model::Auto, identify);
        let found = find(&dirs, false).unwrap();
        assert_eq!(
            (found.module(), found.control_id.as_str()),
            ("MT-32", "ctrl_mt32_1_07")
        );

        let half = find(&dirs[..2], false);
        assert!(matches!(half, Err(Problem::NoPair(text)) if text.contains("ctrl_cm32l_1_02")));
        assert!(matches!(
            find(&[PathBuf::from("empty")], true),
            Err(Problem::NoRoms(_))
        ));
        // The log names a folder that isn't there, default or not.
        for named in [false, true] {
            let gone = find(&dirs[..1], named);
            assert!(matches!(gone, Err(Problem::NoRoms(text)) if text.contains("gone")));
        }
    }
}
