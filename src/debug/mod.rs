//! Remote debug / control interface.
//!
//! An HTTP + WebSocket server (see `server.rs`) runs on its own thread with
//! a private tokio runtime. It never touches the emulator directly: requests
//! are sent to the main thread through an mpsc channel and executed by
//! `DebugHub::poll` once per frame, and data flows back through oneshot
//! replies, broadcast channels, and a shared frame snapshot.

pub mod heat;
pub mod journal;
pub mod keys;
pub mod pm;
pub mod profile;
pub mod server;
pub mod trace;
pub mod win32;
pub mod win9x;

mod capture;
mod coverage;
mod dispatch;
mod events;
mod input;
mod overrides;
mod record;
mod run;
mod state;
mod status;
mod wait;

use std::collections::{HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::{broadcast, oneshot, watch};

use journal::{Journal, Kind, Stamp};

use crate::config_ui::UiKey;
use crate::cpu::Cpu;
use crate::video::{self, VideoMode};
use keys::PcKey;
pub use pm::{parse_addr, parse_hex};
use pm::Spot;
pub(crate) use input::keys_for_char;
pub use record::{WindowInput, parse_script};
pub(crate) use status::stop_fields;
pub use status::{folders_json, regs_json};
use trace::{TraceEntry, TraceRing};

/// The log lines `/api/log` keeps: some minutes of a game's, with the
/// built-in Windows' calls collapsed (src/win32/trace.rs).
const LOG_RING_CAPACITY: usize = 50_000;

/// State shared between the emulator thread and the server thread.
pub struct Shared {
    /// How long a request waits for a command that reads or writes big
    /// files (`server::FILE_TIMEOUT`, less in a test).
    file_timeout: Duration,
    /// Latest composited frame (the screen with its cursors). Only kept up
    /// to date while a screen stream is subscribed.
    pub frame: Mutex<video::Frame>,
    /// Bumped whenever `frame` changes.
    pub frame_seq: AtomicU64,
    pub screen_subscribers: AtomicUsize,
    /// The memory heatmap's latest message (`heat.rs`), its number, and
    /// the streams that want it: the writes are watched only while one
    /// does.
    pub heat: Mutex<Arc<[u8]>>,
    pub heat_seq: AtomicU64,
    pub heat_subscribers: AtomicUsize,
    /// The written address ranges of the heatmap's last message.
    pub heat_ranges: Mutex<Vec<(usize, usize)>>,
    /// Events kept nowhere: log lines and video mode changes. What the
    /// machine and the debugger did is in `journal`.
    pub events: broadcast::Sender<Arc<str>>,
    /// JSON trace batches (one per frame while subscribed).
    pub trace: broadcast::Sender<Arc<str>>,
    /// Mixed audio, 44.1 kHz stereo s16, interleaved.
    pub audio: broadcast::Sender<Arc<[i16]>>,
    pub log: Mutex<VecDeque<LogLine>>,
    /// The number of the last log line (they count from 1).
    pub log_n: watch::Sender<u64>,
    pub start_time: Instant,
    /// The journal, which only the emulator thread appends to, and the
    /// sequence number of its last entry, which readers wait on.
    pub journal: Mutex<Journal>,
    pub journal_seq: watch::Sender<u64>,
    /// This process, so that a client can tell another took the port.
    pub instance: u64,
    /// The next request number (`req`).
    pub next_req: AtomicU64,
    /// The request the emulator thread is carrying out, which log lines
    /// name as their cause.
    pub current: Mutex<Option<(u64, Option<Arc<str>>)>>,
    /// Set once the emulator shut down: requests get 503.
    pub closed: AtomicBool,
    /// HTTP requests and event streams in flight, which the shutdown
    /// gives a moment to finish.
    pub busy: AtomicUsize,
}

#[derive(Clone, serde::Serialize)]
pub struct LogLine {
    /// The line's number, counting from 1.
    pub n: u64,
    pub t_ms: u64,
    /// The journal's last entry when the line was written.
    pub at: u64,
    /// The request being carried out, if the line came from one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    pub line: String,
}

impl LogLine {
    /// The line as the event streams send it: `{"type":"log",...}`.
    pub fn event_json(&self) -> String {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        v["type"] = "log".into();
        v.to_string()
    }
}

impl Shared {
    pub fn new(start_time: Instant) -> Self {
        Self::with_capacity(start_time, journal::CAPACITY)
    }

    pub fn with_capacity(start_time: Instant, capacity: usize) -> Self {
        Self {
            file_timeout: server::FILE_TIMEOUT,
            frame: Mutex::new(video::Frame::new(video::SCREEN_WIDTH, video::SCREEN_HEIGHT)),
            frame_seq: AtomicU64::new(0),
            screen_subscribers: AtomicUsize::new(0),
            heat: Mutex::new(Arc::from([] as [u8; 0])),
            heat_seq: AtomicU64::new(0),
            heat_subscribers: AtomicUsize::new(0),
            heat_ranges: Mutex::new(Vec::new()),
            events: broadcast::channel(1024).0,
            trace: broadcast::channel(64).0,
            audio: broadcast::channel(256).0,
            // It grows as lines come: room for all of them at the start
            // would take megabytes no log may need.
            log: Mutex::new(VecDeque::new()),
            log_n: watch::channel(0).0,
            start_time,
            journal: Mutex::new(Journal::new(capacity)),
            journal_seq: watch::channel(0).0,
            instance: getrandom::u64().unwrap_or_else(|_| {
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
            }),
            next_req: AtomicU64::new(1),
            current: Mutex::new(None),
            closed: AtomicBool::new(false),
            busy: AtomicUsize::new(0),
        }
    }

    fn emit(&self, v: Value) {
        if self.events.receiver_count() > 0 {
            let _ = self.events.send(Arc::from(v.to_string()));
        }
    }

    /// The instance as clients see it: 16 hex digits (a JSON number would
    /// lose bits in JavaScript).
    pub fn instance_hex(&self) -> String {
        format!("{:016x}", self.instance)
    }

    /// Add a line to the log, numbered, with the journal position and the
    /// request being carried out.
    pub fn log_line(&self, line: &str) {
        self.log_line_at(self.start_time.elapsed().as_millis() as u64, line);
    }

    /// `log_line` of a line logged `t_ms` ms after the start.
    pub fn log_line_at(&self, t_ms: u64, line: &str) {
        let at = *self.journal_seq.borrow();
        let (cause, request_id) = self.current.lock().ok().and_then(|c| c.clone()).map_or((None, None), |(r, t)| (Some(r), t));
        let entry = {
            let Ok(mut log) = self.log.lock() else { return };
            let n = log.back().map_or(0, |l| l.n) + 1;
            if log.len() >= LOG_RING_CAPACITY {
                log.pop_front();
            }
            let entry = LogLine { n, t_ms, at, cause, request_id: request_id.map(|t| t.to_string()), line: line.to_string() };
            log.push_back(entry.clone());
            entry
        };
        self.log_n.send_replace(entry.n);
        if self.events.receiver_count() > 0 {
            let _ = self.events.send(Arc::from(entry.event_json()));
        }
    }

    /// Wait up to `limit` for the requests and streams in flight to finish,
    /// so that they get to send what the shutdown told them.
    pub fn drain(&self, limit: Duration) {
        let until = Instant::now() + limit;
        while self.busy.load(Ordering::Acquire) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        // The last responses' bytes are on their way.
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What the hub tells about the journal with every answer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meta {
    pub state_seq: u64,
    pub stop_seq: Option<u64>,
    /// The journal's last entry.
    pub last: u64,
    /// The last entry this request caused, if it caused any.
    pub seq: Option<u64>,
    /// The operation this request started, if it started one.
    pub op: Option<u64>,
}

/// A reply with the journal's state at the time.
pub struct Answer {
    pub reply: Reply,
    pub meta: Meta,
}

pub enum Reply {
    Json(Value),
    Frame(video::Frame),
    /// Trace entries, the cursor for the next page (`TraceQuery::since`)
    /// and how many entries after the requested cursor were overwritten.
    /// `truncated`: `limit` left out entries the query asked for (with
    /// `since`, the page stopped before the newest entry).
    Trace { entries: Vec<TraceEntry>, next: u64, dropped: u64, truncated: bool },
    Bytes { addr: usize, segoff: Option<(u16, u32)>, data: Vec<u8> },
    /// What code coverage recorded, for the server to format.
    Coverage(Box<coverage::CoveragePage>),
    Error(u16, String),
    /// An error whose body has fields beside its message (`error`).
    ErrorJson(u16, Value),
}

impl Reply {
    fn bad(msg: impl Into<String>) -> Self {
        Reply::Error(400, msg.into())
    }
}

pub struct Request {
    pub cmd: Cmd,
    pub reply: oneshot::Sender<Answer>,
    /// The request's number (`req`), unique in this process.
    pub req: u64,
    /// The client's `X-Request-Id`, copied into the entries it causes.
    pub tag: Option<Arc<str>>,
    /// `If-State-Seq`: carry the request out only if the machine is still
    /// stopped in the state of that entry.
    pub if_state: Option<u64>,
}

/// The request being carried out, and what it did to the journal.
#[derive(Clone, Debug, Default)]
struct Ctx {
    req: u64,
    tag: Option<Arc<str>>,
    /// The last entry it caused.
    seq: Option<u64>,
    /// The operation it started.
    op: Option<u64>,
}

/// What a request needs of the machine to be carried out (`DebugHub::check`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    /// Paused (or held by the settings window): deterministic mode takes
    /// changes to the machine only then.
    Paused,
    /// Paused with no step or run pending, and with `input_ok` false, no
    /// input still to be typed: a strict-match save (false) or load (true).
    Quiescent { input_ok: bool },
    /// Still stopped in the state of entry N (`If-State-Seq`).
    State(u64),
}

#[derive(Deserialize, Default, Debug)]
pub struct TraceQuery {
    pub from_ms: Option<f64>,
    pub to_ms: Option<f64>,
    pub last_ms: Option<f64>,
    pub last_n: Option<usize>,
    pub limit: Option<usize>,
    /// Only entries whose CS equals this (hex).
    pub cs: Option<String>,
    /// Skip entries executing in the BIOS segment (F000), except HLE traps.
    #[serde(default)]
    pub no_bios: bool,
    /// Output format for the HTTP layer (`text` or `json`).
    pub format: Option<String>,
    /// Only entries recorded after this cursor (an earlier reply's `next`),
    /// oldest first, up to `limit`.
    pub since: Option<u64>,
}

pub enum Cmd {
    /// `/api/status`. With `reset_peak`, `audio.peak` goes back to 0
    /// after the reply has its value, so no sound falls between the read
    /// and the reset. Without it, the peak keeps growing.
    Status { reset_peak: bool },
    Stats,
    Underruns,
    /// The host's frames after the first `after` (`/api/frames`).
    Frames { after: u64 },
    Screenshot { shader: bool },
    ScreenText,
    /// The picture's hash, as `wait_frame` compares it.
    FrameHash,
    TraceQuery(TraceQuery),
    /// `count`: record that many more instructions, then stop.
    TraceControl { enabled: Option<bool>, clear: bool, stream_max: Option<usize>, count: Option<u64> },
    /// Turn the port log on or off, empty it or size it (`/api/ports`).
    PortsControl { enabled: Option<bool>, clear: bool, capacity: Option<usize>, ports: Option<(u16, u16)> },
    /// The port log's accesses to ports `from..=to`, reads or writes or
    /// both, the last `last_n`.
    PortsQuery { from: u16, to: u16, write: Option<bool>, last_n: usize },
    Input { events: Vec<InputEvent>, wait: bool },
    InputClear,
    Pause,
    /// `until_ms`: pause once emulated time reaches that many
    /// milliseconds since power-on (deterministic mode only).
    Resume { until: Option<String>, until_ms: Option<u64> },
    /// Resume until the queued wait with this label ends: `after_ms`
    /// after the millisecond it was met in, or at once if it timed out or
    /// was dropped from the queue (deterministic mode only). `until_ms`
    /// stops it first if it comes first.
    ResumeToWait { label: String, after_ms: u64, until_ms: Option<u64> },
    Step { count: u64 },
    /// Step, but run a call, interrupt, loop or repeated string instruction
    /// through to the instruction after it.
    StepOver,
    WaitPause,
    RebootShell,
    Reboot,
    GetRegs,
    /// The FPU, MMX and SSE registers.
    GetFpu,
    SetRegs(Map<String, Value>),
    /// Change the x87 FPU's registers.
    SetFpu(overrides::FpuWrite),
    ReadMem { addr: String, len: usize },
    /// Write `data` at an address; with `expect`, only if the bytes there
    /// match it.
    WriteMem { addr: String, data: Vec<u8>, expect: Option<Vec<u8>> },
    /// `bits`: decode as 16 or 32-bit code instead of the address's
    /// segment's size (or, for a linear or physical address, the running
    /// code's).
    Disasm { addr: Option<String>, count: usize, bits: Option<u32> },
    ListBreakpoints,
    /// A breakpoint; with `once` it goes once it stops the machine.
    AddBreakpoint { addr: String, once: bool },
    RemoveBreakpoint(Option<String>),
    ListWatchpoints,
    /// Pause when the 1, 2 or 4 bytes at an address change.
    AddWatchpoint { addr: String, len: u8 },
    RemoveWatchpoint(Option<String>),
    ListOverrides,
    /// Arm an override at an address: the machine stops there, before the
    /// instruction, for a client to run the function in its place.
    AddOverride {
        addr: String,
        ret: overrides::Ret,
        pop: u32,
        code: Option<Vec<u8>>,
        name: Option<String>,
    },
    RemoveOverride(Option<String>),
    /// Answer the override the machine is stopped at.
    CompleteOverride(overrides::Complete),
    /// Call a guest function from a stop, and stop when it returns.
    Call(overrides::Call),
    /// Pause after the CPU raises one of these exceptions (bit n = vector
    /// n), or switches between real and protected mode.
    BreakOn {
        exceptions: Option<u32>,
        clear_exceptions: Option<u32>,
        mode_switch: Option<bool>,
        program_start: Option<bool>,
        program_exit: Option<bool>,
    },
    /// Run a command line at the DOS prompt, as typed, and answer once it
    /// started a program: stopped at its entry point with `stop_at_entry`.
    /// With `queue`, a busy prompt takes it after what keeps it busy.
    Run { command: String, stop_at_entry: bool, queue: bool },
    Ivt,
    Gdt,
    Ldt,
    Idt,
    Tss,
    PageWalk(String),
    Xms,
    Net,
    Serial,
    /// The printer; `eject` ends the job and waits for its files.
    Printer { eject: bool },
    Exceptions,
    /// The built-in Windows's processes, modules, threads and handles.
    Win32,
    /// A booted Windows 95 or 98's processes and their modules.
    Win9x,
    /// The module of a booted Windows 9x process (the current one when
    /// `process` is None) that holds a linear address.
    Win9xResolve { addr: String, process: Option<String> },
    /// Set the level of the log's trace of its calls (`windows_call_log`).
    Win32Trace(rust_dos::config::Win32Trace),
    /// DirectDraw's display mode and surfaces.
    Win32Ddraw,
    /// The pages of the running address space that are in the built-in
    /// Windows's page file, as at most `limit` ranges.
    Win32PageFile {
        limit: usize,
    },
    /// Have the ToadForce record what it is given to draw into the new
    /// file `path`, until `flips` page flips or with 0 until told to
    /// end; with no `path`, end the recording.
    ToadForceCapture { path: Option<String>, flips: u32 },
    /// A DirectDraw surface's pixels; `keyed` makes those its source blit
    /// key matches transparent.
    Win32Surface { id: u32, keyed: bool },
    Gus,
    Sound,
    Awe32,
    /// The VGA DAC: all 256 entries, and its index registers.
    VgaDac,
    /// A host gamepad that the front end makes (an SDL virtual gamepad),
    /// with these inputs held (`padmap::INPUTS` bits); `None` unplugs it.
    /// The front end carries it out (`next_host_pad_request`).
    HostPad { held: Option<u32> },
    /// The host's keyboard holding these keys, by SDL's scan code names,
    /// with the others let go: key events the front end takes as the
    /// window's own (`next_host_keys_request`), hotkeys included.
    HostKeys { held: Vec<String> },
    Drives,
    Mount {
        drive: String,
        path: String,
        kind: Option<String>,
        label: Option<String>,
        read_only: bool,
        images: Vec<String>,
        /// The folder for the drive's changes (`-overlay DIR`).
        overlay: Option<String>,
    },
    Unmount { drive: String },
    SwapImages,
    /// Copy what a booted system changed on its shared host folders'
    /// disks into the folders.
    SyncShared,
    /// Save the machine to a save state file, or load one, which the front
    /// end does: it takes each from `next_state_request` and answers it
    /// with `state_done`. A `strict_match` save or load is
    /// done only while paused, and its load must match this machine and
    /// resets the debugger.
    /// A `check_files` save records the files on the writable drives,
    /// and a `check_files` load compares them (savestate/media.rs).
    /// A load's `folders` takes the state's folder drives it names (by
    /// number, 2 for C:) as mounted from those host folders instead, and
    /// its `overlays` puts their overlays in those folders
    /// (savestate/overlays.rs).
    SaveState { path: String, strict_match: bool, check_files: bool },
    LoadState {
        path: String,
        strict_match: bool,
        check_files: bool,
        folders: Vec<(u8, String)>,
        overlays: Vec<(u8, String)>,
    },
    /// Change the CPU speed (`cycles`) as the settings window does, which
    /// the front end does (`next_speed_request`).
    Speed { cycles: String },
    /// Change the frame rate cap (`fps_cap`) as the settings window
    /// does, which the front end does (`next_speed_request`).
    FpsCap { cap: rust_dos::frame_cap::Cap },
    /// Turn the emulator off: the front end leaves its loop, and the
    /// journal ends with `shutdown`.
    Quit,
    /// Start or stop a profile (`/api/profile`).
    ProfileControl(profile::Control),
    /// Whether a profile runs.
    ProfileStatus,
    /// The profile's report.
    ProfileGet { query: rust_dos::profile::report::Query, format: profile::Format },
    /// Write the running address space to `dir`, as `name.json` and
    /// `name.bin`, only the pages in `ranges` if any are given.
    DumpMemory { dir: String, name: String, ranges: Vec<String> },
    /// Arm an entry capture (`capture.rs`).
    CaptureArm(CapturePlan),
    /// End the entry capture.
    CaptureDisarm,
    /// The entry capture's state.
    CaptureStatus,
    /// Turn code coverage on or off (`None`: leave it), after forgetting
    /// what it recorded if `clear`. Turned on, it records only while CR3
    /// holds `cr3` (its page directory's address), if given; turned off
    /// and cleared, it forgets that filter too.
    CoverageSet {
        enabled: Option<bool>,
        clear: bool,
        cr3: Option<u32>,
    },
    /// What code coverage recorded, at most `limit` entries or ranges.
    CoverageGet {
        filter: coverage::CoverageFilter,
        format: coverage::CoverageFormat,
        limit: usize,
    },
}

/// An entry capture as `POST /api/capture` asks for it, its addresses
/// not yet resolved.
#[derive(Debug)]
pub struct CapturePlan {
    pub dir: String,
    /// Each entry's address and its own limit, if it has one.
    pub entries: Vec<(String, Option<u32>)>,
    pub cr3: Option<String>,
    pub max_per_entry: u32,
    pub max_total: u64,
    pub stack_bytes: u32,
    pub ranges: Vec<String>,
}

/// A save state to save or load, which the front end carries out
/// (`DebugHub::next_state_request`) and answers (`DebugHub::state_done`).
pub struct StateRequest {
    pub load: bool,
    pub path: PathBuf,
    /// Asked for with `strict_match` (see `next_state_request`).
    pub strict_match: bool,
    /// Asked for with `check_files`: record or compare the files on the
    /// writable drives.
    pub check_files: bool,
    /// A load's folder drives to take as mounted from other host folders
    /// (see `Cmd::LoadState`).
    pub folders: Vec<(u8, PathBuf)>,
    /// A load's drives whose overlays go in these folders (see
    /// `Cmd::LoadState`).
    pub overlays: Vec<(u8, PathBuf)>,
    ctx: Ctx,
    if_state: Option<u64>,
    reply: oneshot::Sender<Answer>,
}

/// A setting the front end changes for a remote client.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingChange {
    /// The CPU speed, as `cycles` takes it.
    Cycles(String),
    /// The frame rate cap, checked as the configuration's `fps_cap`.
    FpsCap(rust_dos::frame_cap::Cap),
}

/// A CPU speed or frame rate cap to change to, which the front end
/// carries out (`DebugHub::next_speed_request`) and answers
/// (`DebugHub::speed_done`).
pub struct SpeedRequest {
    pub change: SettingChange,
    ctx: Ctx,
    if_state: Option<u64>,
    reply: oneshot::Sender<Answer>,
}

/// A change to the virtual host gamepad (`/api/host/pad`), which the
/// front end carries out (`DebugHub::next_host_pad_request`) and answers
/// (`DebugHub::host_pad_done`).
pub struct HostPadRequest {
    /// The inputs to hold (`padmap::INPUTS` bits), or `None` to unplug
    /// the pad.
    pub held: Option<u32>,
    ctx: Ctx,
    reply: oneshot::Sender<Answer>,
}

/// Keys for the host's keyboard to hold (`/api/host/keys`), which the
/// front end carries out (`DebugHub::next_host_keys_request`) and answers
/// (`DebugHub::host_keys_done`).
pub struct HostKeysRequest {
    /// The keys, by SDL's scan code names; the others are let go.
    pub held: Vec<String>,
    ctx: Ctx,
    reply: oneshot::Sender<Answer>,
}

/// Why the emulator turned off, for the `shutdown` entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShutdownReason {
    /// `POST /api/control/quit`.
    Quit,
    /// The machine ran EXIT.
    Exit,
    /// The window was closed.
    Window,
    /// The process `--exit-with-parent` watches ended.
    Parent,
}

impl ShutdownReason {
    /// The exit code rust-dos exits with.
    pub fn exit_code(self) -> u8 {
        match self {
            ShutdownReason::Parent => crate::parent_watch::EXIT_CODE,
            ShutdownReason::Quit | ShutdownReason::Exit | ShutdownReason::Window => 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Input events (the public JSON schema)
// ---------------------------------------------------------------------------

#[derive(Deserialize, Debug, Clone)]
// A field the event doesn't have is refused: dropping it would send other
// input than the client asked for ("modifiers" for "mods" pressed the key
// without Alt).
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputEvent {
    Key {
        key: Option<String>,
        scancode: Option<u8>,
        ascii: Option<u8>,
        #[serde(default)]
        action: KeyAction,
        #[serde(default)]
        mods: Vec<String>,
        hold_ms: Option<u64>,
        /// With `scancode`: an extended key (E0h before its scan code),
        /// as the window's right Ctrl or arrow keys are.
        #[serde(default)]
        extended: bool,
    },
    Type {
        text: String,
        delay_ms: Option<u64>,
    },
    Mouse {
        #[serde(default)]
        action: MouseAction,
        x: Option<i32>,
        y: Option<i32>,
        dx: Option<f64>,
        dy: Option<f64>,
        button: Option<String>,
        #[serde(default)]
        coords: Coords,
        hold_ms: Option<u64>,
        /// How long the pointer rests where the event moved it before a
        /// `click` or `down` presses the button (`DEFAULT_SETTLE_MS`);
        /// 0 presses at once.
        settle_ms: Option<u64>,
    },
    /// The debug client's gamepad, the first pad while it has sent one:
    /// `inputs` are names of `padmap::INPUTS` (`a`, `start`,
    /// `lstick_left`...), pressed, held down or let go.
    Pad {
        inputs: Vec<String>,
        #[serde(default)]
        action: KeyAction,
        hold_ms: Option<u64>,
    },
    Wait {
        ms: u64,
    },
    /// Put the next image in every drive mounted from a list of images,
    /// or in `drive`'s alone (a letter, or a drive number), as Ctrl+F4
    /// and `/api/drive/swap` do, at this point of the input: in
    /// deterministic mode, at an input point.
    Swap {
        drive: Option<String>,
    },
    /// What a player's Ctrl+F4 does: the next disc of a list or a set, or
    /// the small window that asks for one. The front end does it, at its
    /// next look: not at an input point.
    NextDisc,
    /// Wait until an instruction at linear address `lin` (CS base plus
    /// EIP) is about to run, with `code`'s bytes there if given.
    WaitAddress {
        lin: String,
        code: Option<String>,
        timeout_ms: Option<u64>,
        label: Option<String>,
    },
    /// Wait until the text screen shows `text`, in row `row` if given.
    WaitText {
        text: String,
        row: Option<usize>,
        timeout_ms: Option<u64>,
        label: Option<String>,
    },
    /// Wait until the video mode or the picture's size changes, or with
    /// `width` and `height`, until the picture has that size.
    WaitMode {
        width: Option<u32>,
        height: Option<u32>,
        timeout_ms: Option<u64>,
        label: Option<String>,
    },
    /// Wait until the picture's hash (`/api/frame/hash`) is `hash`.
    WaitFrame {
        hash: String,
        timeout_ms: Option<u64>,
        label: Option<String>,
    },
    /// Wait until the program asks for the keyboard or the mouse.
    WaitPoll {
        device: PollDevice,
        timeout_ms: Option<u64>,
        label: Option<String>,
    },
}

/// What `wait_poll` waits for the program to ask: the keyboard (INT 16h's
/// read and status calls, or a read of port 60h) or the mouse (any INT
/// 33h call).
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PollDevice {
    Keyboard,
    Mouse,
}

#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum KeyAction {
    #[default]
    Press,
    Down,
    Up,
}

#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MouseAction {
    #[default]
    Move,
    Down,
    Up,
    Click,
}

/// Coordinate system for mouse positions. `screen` = pixels of the 640x400
/// screenshot (what a client looking at `/api/screenshot` sees); `virtual`
/// = the INT 33h driver's own coordinates.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Coords {
    #[default]
    Screen,
    Virtual,
}

/// Low-level queued input, applied by the main loop at frame boundaries.
pub(crate) enum LowInput {
    KeyDown { key: PcKey, ascii: u8 },
    /// A character no key types, as Alt and the keypad type it.
    Char(u8),
    KeyUp { key: PcKey },
    MouseTo { x: i32, y: i32, coords: Coords },
    MouseRel { dx: f64, dy: f64 },
    Button { idx: usize, down: bool },
    /// The debug client's gamepad: the bits of `padmap::INPUTS` going
    /// down or up.
    Pad { inputs: u32, down: bool },
    /// The next image in every drive with a list of images, or in this
    /// drive's alone (`InputEvent::Swap`).
    Swap { drive: Option<u8> },
    /// The front end's Ctrl+F4 (`InputEvent::NextDisc`).
    NextDisc,
    Wait(Duration),
    /// A wait for an event in the machine (`wait::Until`).
    Until(Box<wait::Until>),
    /// Input from the window while `--record-input` records it in
    /// deterministic mode: it waits in the queue for the next input point,
    /// as a script's input does.
    Window(record::WindowInput),
    /// The end of input request `req`: its events before this one are
    /// delivered (`input_delivered`).
    End { req: u64 },
    /// The end of the script `--input-script` names.
    ScriptEnd,
}

const DEFAULT_HOLD_MS: u64 = 50;

/// How long a `click` or `down` that moves the pointer lets it rest there
/// before the press: a real mouse is over a button for frames before it
/// clicks it, and programs that act on a button only once they have seen
/// the pointer over it (MtG BattleMage's menus, #3035) miss a press that
/// comes with the move.
const DEFAULT_SETTLE_MS: u64 = 50;

/// Remote input for the settings window while it is open.
pub enum UiInput {
    /// A key: what it is in the window, if anything, and the PC key, for
    /// the gamepad mapping's editor taking keys (`capturing_pad_keys`).
    Key { window: Option<UiKey>, scan: u8, extended: bool },
    /// A left click at a screenshot (frame) pixel.
    Click(i32, i32),
}

// ---------------------------------------------------------------------------
// Main-thread side
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum PauseReason {
    Request,
    Breakpoint,
    Step,
    Exception,
    ModeSwitch,
    Watchpoint,
    ProgramStart,
    ProgramExit,
    /// Deterministic mode starts paused.
    Startup,
    /// A resume's `until_ms` reached.
    Time,
    /// A save state was loaded while paused: the machine is stopped in
    /// another state.
    Load,
    /// At an armed override's entry.
    Override,
    /// A call back (`/api/overrides/call`) returned.
    CallReturn,
    /// The wait that a resume's `until_wait` named ended, `after_ms` ago.
    Wait,
}

impl PauseReason {
    fn name(self) -> &'static str {
        match self {
            PauseReason::Request => "request",
            PauseReason::Breakpoint => "breakpoint",
            PauseReason::Step => "step",
            PauseReason::Exception => "exception",
            PauseReason::ModeSwitch => "mode_switch",
            PauseReason::Watchpoint => "watchpoint",
            PauseReason::ProgramStart => "program_start",
            PauseReason::ProgramExit => "program_exit",
            PauseReason::Startup => "startup",
            PauseReason::Time => "time",
            PauseReason::Load => "load",
            PauseReason::Override => "override",
            PauseReason::CallReturn => "call_return",
            PauseReason::Wait => "wait",
        }
    }
}

/// The breakpoint that stopped the machine: the user breakpoint there, if
/// one is (and whether it was a one-shot one), and the target of a resume
/// `until` or a step-over, if it was one. The two can be kept apart, one
/// by physical and one by linear address, at the same instruction.
#[derive(Clone, Copy)]
struct BreakpointHit {
    user: Option<Spot>,
    once: bool,
    target: Option<Spot>,
}

/// Memory the debugger watches: `len` bytes at `spot`, which held `value`
/// when last looked at.
struct Watch {
    spot: Spot,
    len: u8,
    value: u32,
}

/// A `run` operation waiting for its program to start, or with
/// `stop_at_entry` to stop there. Its command line is a batch line marked
/// with `op`; `before` is `cpu.programs.started` as the shell took it,
/// None until then.
struct RunWait {
    before: Option<u64>,
    stop_at_entry: bool,
    op: u64,
}

impl Watch {
    /// The value there now. A watchpoint on a page that moves is read
    /// through its address space's tables whichever runs: a page that
    /// goes out to the page file or comes back keeps its bytes, so
    /// neither changes the value. One whose process has ended holds its
    /// value until the hook drops it (`drop_ended_spots`).
    fn read(&self, cpu: &Cpu) -> u32 {
        self.spot.value(cpu, self.len).unwrap_or(self.value)
    }
}

pub struct DebugHub {
    rx: Option<mpsc::Receiver<Request>>,
    /// The request that ended the front end's wait for one
    /// (`wait_for_request`), which `poll` takes before the channel's.
    woken: Option<Request>,
    shared: Option<Arc<Shared>>,

    pub paused: bool,
    step_budget: Option<u64>,
    breakpoints: HashSet<Spot>,
    temp_breakpoint: Option<Spot>,
    /// Where the machine resumed and hasn't run the instruction yet, the
    /// last one last: it runs without a stop at its breakpoint, so that
    /// going on from one doesn't stop there again. More than one when an
    /// interrupt came first and the machine stopped in its handler.
    resumed: Vec<run::Resumed>,
    /// The one of them that the last instruction the hook saw was, and
    /// `Cpu::exceptions` then.
    went_on: Option<(run::Resumed, u64)>,
    /// Whether a breakpoint, the run-to target, an override or a call
    /// back is set, as `begin_batch` found them: the per-instruction hook
    /// looks for none of them otherwise. Only requests, which come between
    /// batches, set them.
    stops_armed: bool,
    /// Whether the hook has to see every instruction of the batch, not
    /// only those the stops can be at, as `begin_batch` found it.
    every_instruction: bool,
    /// Where in a page the breakpoints, the run-to target and the
    /// overrides are, as `begin_batch` found them. (A call back's return
    /// is looked for by itself, before this.) A stop that goes during a
    /// batch leaves its bit set, which only costs a look.
    stop_offsets: crate::exec::PageOffsets,
    pause_hit: Option<PauseReason>,
    /// The pause request that stopped the machine (reason `request`).
    pause_by: Option<u64>,
    breakpoint_hit: Option<BreakpointHit>,
    /// The breakpoints that go once they stop the machine.
    once: HashSet<Spot>,
    /// The control request whose operation is under way.
    current_op: Option<u64>,
    /// The request being carried out.
    cur: Option<Ctx>,
    /// `cpu.programs.started` and `.ended` as the journal last told them.
    told_starts: u64,
    told_ends: u64,
    /// The last `program_started` entry.
    last_start_seq: Option<u64>,
    /// A quit request came in: the front end turns the emulator off.
    quit: Option<Ctx>,
    /// Window input reached the machine in this stop (`host_input`).
    host_input_told: bool,
    /// Exceptions (bit n = vector n) and mode switches to pause after, and
    /// the counts of them last seen.
    break_exceptions: u32,
    break_mode_switch: bool,
    seen_exceptions: u64,
    seen_mode_switches: u64,
    watchpoints: Vec<Watch>,
    /// Function overrides, and the calls back their clients make.
    overrides: overrides::Overrides,
    /// The watchpoint that stopped the machine: where it is, its length,
    /// and the value before and after.
    watch_hit: Option<(Spot, u8, u32, u32)>,
    /// Whether a breakpoint, a run-to target or a watchpoint is kept by
    /// linear address (`Spot::Lin`), as the last batch began, and
    /// `cpu.programs.processes_ended` as the hook last saw it: those of a
    /// process that ends go with it.
    lin_kept: bool,
    seen_processes_ended: u64,
    /// The linear addresses of the breakpoints kept for a process of a
    /// booted Windows 9x (`Spot::Process`), as the last batch began, and
    /// where its KERNEL32 keeps what tells which process is current.
    process_lins: Vec<u32>,
    win9x: Option<win9x::Kernel>,
    /// Pause at the entry point of every program DOS starts, and after
    /// every program ends; `start_once` pauses at the next one's only.
    break_program_start: bool,
    break_program_exit: bool,
    start_once: bool,
    /// The entry point of the program just started, while the machine
    /// runs to it.
    start_breakpoint: Option<usize>,
    /// `cpu.programs.started` and `.ended` as last seen.
    seen_starts: u64,
    seen_ends: u64,
    /// A `run` command waiting for its program to start.
    run_wait: Option<RunWait>,
    /// The `paused` entry the machine is stopped in, kept here once the
    /// ring has dropped it.
    stop_entry: Option<Value>,

    trace: TraceRing,
    trace_enabled: bool,
    /// Stop recording once the trace's total reaches this.
    trace_until: Option<u64>,
    trace_stream_max: usize,
    trace_stream_cursor: u64,
    tracing_now: bool,
    batch_t_us: u64,

    input: VecDeque<LowInput>,
    input_wait_until: Option<Instant>,
    /// In deterministic mode: the date and time the clock started at.
    /// Input is then delivered by `feed_input` at emulated times, and its
    /// waits end in emulated time (`input_wait_ns`).
    pub deterministic: Option<chrono::NaiveDateTime>,
    /// What draws the window, as the `[DISPLAY]` log line says: OpenGL's
    /// version, graphics chip and vendor, or SDL's renderer.
    pub display: String,
    /// The OpenGL the window got (`display_gl`), or None where SDL's
    /// renderer draws it.
    pub display_gl: Option<rust_dos::render::context::WindowGl>,
    /// The address the server listens on, port 0 resolved.
    addr: Option<SocketAddr>,
    input_wait_ns: Option<u64>,
    /// The event an input script waits for (`wait_address` ...), and the
    /// address of a `wait_address`, which the per-instruction hook looks
    /// for.
    waiting: Option<wait::Waiting>,
    wait_address: Option<wait::AddressWait>,
    /// `--record-input`: the window's input, written as a script.
    recorder: Option<record::Recorder>,
    /// The window's input at the front of the queue, until it goes in.
    window_pending: Option<record::WindowInput>,
    /// Pause once emulated time reaches this (`until_ms`).
    stop_at_ns: Option<u64>,
    /// Pause once the wait with this label ends (`until_wait`), and what
    /// the stop tells of it.
    wait_stop: Option<wait::WaitStop>,
    wait_stop_hit: Option<Value>,
    key_stall_frames: u32,
    /// While the settings window is open, remote input goes to it
    /// (`take_ui_input`) instead of to the machine.
    pub divert: bool,
    /// While Alt+F11 rewinds, the front end loads a state every few frames,
    /// which the journal hears about only once rewinding ends: until then
    /// `If-State-Seq` and strict-match requests are refused.
    pub rewinding: bool,
    ui_input: Vec<UiInput>,
    /// Where the remote mouse is, for clicks on the settings window.
    ui_pointer: (i32, i32),
    /// Ctrl+F12 came in: open or close the settings window.
    hotkey: bool,
    /// `next_disc` came in: do what Ctrl+F4 does.
    next_disc: bool,
    /// Changes to the virtual host gamepad, for the front end.
    host_pad_requests: Vec<HostPadRequest>,
    /// Keys for the host's keyboard to hold, for the front end.
    host_keys_requests: Vec<HostKeysRequest>,
    /// Ctrl+Shift+S came in: show or hide the sound visualizer.
    sound_viz_key: bool,
    /// reboot_shell closed the program: the front end releases its part.
    closed_program: bool,
    /// Save states to save or load, for the front end.
    state_requests: Vec<StateRequest>,
    speed_requests: Vec<SpeedRequest>,
    /// Shift, Ctrl and Alt bits (as at 40:17h) the remote client holds.
    remote_mods: u8,
    /// Keys the remote client holds down on the machine.
    remote_held: Vec<PcKey>,
    /// The debug client's gamepad, once it has sent one: the bits of
    /// `padmap::INPUTS` it holds (`remote_pad`).
    remote_pad: Option<u32>,

    frame_waiters: Vec<(bool, Ctx, oneshot::Sender<Answer>)>,
    /// The video mode and picture size last reported as an event.
    last_mode: Option<(VideoMode, (u32, u32))>,
    frames: u64,
    fps: f64,
    fps_mark: (Instant, u64),
    stats: ExecStats,
    /// What the settings window's Stats page shows, as the front end last
    /// told it.
    frame_stats: Option<rust_dos::stats::StatsView>,
    /// The memory heatmap while a stream wants it.
    heat: Option<heat::Heat>,
    /// The last profile started (`/api/profile`), running or stopped.
    profile: Option<rust_dos::profile::session::Session>,
    /// The entry capture while it is armed, and the last status of the
    /// one before.
    capture: Option<Box<capture::Capture>>,
    capture_last: Option<Value>,
    /// The instructions that ran while code coverage was on.
    coverage: coverage::Coverage,
}

/// Execution speed, measured over windows of about a second of wall time.
struct ExecStats {
    window_start: Instant,
    /// Instructions executed and time spent executing them in the current window.
    executed: u64,
    exec_time: Duration,
    cache_mark: (u64, u64),
    /// Results of the last complete window.
    mips: f64,
    emulated_mips: f64,
    cache_hit_rate: f64,
    total_executed: u64,
}

impl ExecStats {
    fn new() -> Self {
        Self {
            window_start: Instant::now(),
            executed: 0,
            exec_time: Duration::ZERO,
            cache_mark: (0, 0),
            mips: 0.0,
            emulated_mips: 0.0,
            cache_hit_rate: 0.0,
            total_executed: 0,
        }
    }
}

impl DebugHub {
    /// A hub with no server attached. Every hook reduces to a couple of
    /// boolean checks.
    pub fn disabled() -> Self {
        Self::new(None, None, 1)
    }

    fn new(rx: Option<mpsc::Receiver<Request>>, shared: Option<Arc<Shared>>, trace_capacity: usize) -> Self {
        Self {
            rx,
            woken: None,
            shared,
            paused: false,
            step_budget: None,
            breakpoints: HashSet::new(),
            temp_breakpoint: None,
            resumed: Vec::new(),
            went_on: None,
            stops_armed: false,
            every_instruction: false,
            stop_offsets: crate::exec::PageOffsets::NONE,
            pause_hit: None,
            pause_by: None,
            breakpoint_hit: None,
            once: HashSet::new(),
            current_op: None,
            cur: None,
            told_starts: 0,
            told_ends: 0,
            last_start_seq: None,
            quit: None,
            host_input_told: false,
            break_exceptions: 0,
            break_mode_switch: false,
            seen_exceptions: 0,
            seen_mode_switches: 0,
            watchpoints: Vec::new(),
            overrides: overrides::Overrides::default(),
            watch_hit: None,
            lin_kept: false,
            process_lins: Vec::new(),
            win9x: None,
            seen_processes_ended: 0,
            break_program_start: false,
            break_program_exit: false,
            start_once: false,
            start_breakpoint: None,
            seen_starts: 0,
            seen_ends: 0,
            run_wait: None,
            stop_entry: None,
            trace: TraceRing::new(trace_capacity),
            trace_enabled: false,
            trace_until: None,
            trace_stream_max: 1000,
            trace_stream_cursor: 0,
            tracing_now: false,
            batch_t_us: 0,
            input: VecDeque::new(),
            input_wait_until: None,
            deterministic: None,
            input_wait_ns: None,
            waiting: None,
            wait_address: None,
            recorder: None,
            window_pending: None,
            stop_at_ns: None,
            wait_stop: None,
            wait_stop_hit: None,
            key_stall_frames: 0,
            divert: false,
            rewinding: false,
            ui_input: Vec::new(),
            ui_pointer: (0, 0),
            hotkey: false,
            host_pad_requests: Vec::new(),
            host_keys_requests: Vec::new(),
            sound_viz_key: false,
            next_disc: false,
            closed_program: false,
            state_requests: Vec::new(),
            speed_requests: Vec::new(),
            remote_mods: 0,
            remote_held: Vec::new(),
            remote_pad: None,
            frame_waiters: Vec::new(),
            last_mode: None,
            frames: 0,
            fps: 0.0,
            fps_mark: (Instant::now(), 0),
            stats: ExecStats::new(),
            frame_stats: None,
            heat: None,
            profile: None,
            capture: None,
            capture_last: None,
            coverage: coverage::Coverage::default(),
            display: String::new(),
            display_gl: None,
            addr: None,
        }
    }

    /// Start the server thread and install the log/audio hooks on the bus.
    /// `deterministic` is the clock's start in deterministic mode, which
    /// the journal's `started` entry tells.
    pub fn start(
        cpu: &mut Cpu,
        addr: SocketAddr,
        trace_capacity: usize,
        deterministic: Option<chrono::NaiveDateTime>,
    ) -> Result<Self, String> {
        let shared = Arc::new(Shared::new(cpu.bus.start_time));
        // The lines logged before the server started (the renderer, the
        // configuration's warnings), first and at the times they came. They
        // go in before the server takes requests, so that no client sees
        // the log without them.
        for (t_ms, line) in cpu.bus.take_log_backlog() {
            shared.log_line_at(t_ms, &line);
        }
        let (tx, rx) = mpsc::channel();
        // With port 0 in `addr`, this is the free port the system picked.
        let addr = server::spawn(addr, tx, shared.clone())?;
        if !addr.ip().is_loopback() {
            eprintln!(
                "[DEBUG] WARNING: debug server bound to non-loopback address {}. It has no authentication!",
                addr
            );
        }

        let log_shared = shared.clone();
        cpu.bus.log_hook = Some(Box::new(move |line: &str| log_shared.log_line(line)));
        let audio_tx = shared.audio.clone();
        cpu.bus.audio_hook = Some(Box::new(move |samples: &[i16]| {
            if audio_tx.receiver_count() > 0 {
                let _ = audio_tx.send(Arc::from(samples));
            }
        }));

        // Listening on every address, it is opened at this computer's own.
        let open = match addr.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
            IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
            ip => ip,
        };
        let addr = SocketAddr::new(open, addr.port());
        println!("[DEBUG] Debug server listening on http://{}/", addr);
        let mut hub = Self::new(Some(rx), Some(shared), trace_capacity);
        hub.addr = Some(addr);
        hub.deterministic = deterministic;
        hub.announce(cpu);
        Ok(hub)
    }

    /// The server's instance (as `/api/version` gives it) and address,
    /// when it runs.
    pub fn server(&self) -> Option<(String, SocketAddr)> {
        Some((self.shared.as_ref()?.instance_hex(), self.addr?))
    }

    /// Append the journal's first entry, `started`, and take the program
    /// counts as they are.
    fn announce(&mut self, cpu: &Cpu) {
        let fields = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "build": rust_dos::build_info::json(),
            "api_version": journal::API_VERSION,
            "features": journal::FEATURES,
            "deterministic": self.deterministic.map(|s| s.format("%Y-%m-%d %H:%M:%S").to_string()),
        });
        self.append(cpu, Kind::Started, None, fields);
        self.told_starts = cpu.programs.started;
        self.told_ends = cpu.programs.ended;
    }

    /// A hub with a journal and no server, which takes its requests from
    /// `request` and `handle`.
    #[cfg(test)]
    fn for_tests(cpu: &Cpu) -> Self {
        Self::for_tests_with_sender(cpu).0
    }

    /// `for_tests`, and the sender of its channel, as the server holds it.
    #[cfg(test)]
    fn for_tests_with_sender(cpu: &Cpu) -> (Self, mpsc::Sender<Request>) {
        let shared = Arc::new(Shared::new(Instant::now()));
        let (tx, rx) = mpsc::channel();
        let mut hub = Self::new(Some(rx), Some(shared), 1000);
        hub.announce(cpu);
        (hub, tx)
    }

    /// A request for `cmd` with the next request number, and its answer.
    #[cfg(test)]
    fn request(&self, cmd: Cmd) -> (Request, oneshot::Receiver<Answer>) {
        let req = self.shared.as_ref().map_or(1, |s| s.next_req.fetch_add(1, Ordering::Relaxed));
        let (reply, rx) = oneshot::channel();
        (Request { cmd, reply, req, tag: None, if_state: None }, rx)
    }

    fn emit(&self, v: Value) {
        if let Some(s) = &self.shared {
            s.emit(v);
        }
    }

    // ----- the journal -------------------------------------------------------

    /// Append an entry of `kind` with the object `fields`, caused by
    /// request `cause` (None: the machine or the window). Returns its
    /// sequence number; None without a server, or after the shutdown.
    fn append(&mut self, cpu: &Cpu, kind: Kind, cause: Option<u64>, fields: Value) -> Option<u64> {
        self.append_then(cpu, kind, cause, fields, |_, _| {})
    }

    /// `append`, then `then` with the journal and the entry's number, under
    /// the same lock, so that no reader sees one without the other.
    fn append_then(
        &mut self,
        cpu: &Cpu,
        kind: Kind,
        cause: Option<u64>,
        fields: Value,
        then: impl FnOnce(&mut Journal, u64),
    ) -> Option<u64> {
        let shared = self.shared.as_ref()?;
        let current = cause.and_then(|c| self.cur.as_ref().filter(|ctx| ctx.req == c));
        let fields = match fields {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        let seq = {
            let mut j = shared.journal.lock().ok()?;
            // The request being carried out, or the operation it started.
            let request_id = match current {
                Some(ctx) => ctx.tag.clone(),
                None => cause.and_then(|c| j.op_tag(c)),
            };
            let stamp = Stamp {
                t_ms: shared.start_time.elapsed().as_millis() as u64,
                icount: cpu.executed,
                emu_ns: cpu.bus.clock.now_ns(),
                cause,
                request_id,
                op: self.current_op,
            };
            let seq = j.append(kind, stamp, fields)?;
            then(&mut j, seq);
            seq
        };
        shared.journal_seq.send_replace(seq);
        if let Some(ctx) = self.cur.as_mut().filter(|ctx| Some(ctx.req) == cause) {
            ctx.seq = Some(seq);
        }
        Some(seq)
    }

    /// Append an entry caused by the request being carried out.
    fn record(&mut self, cpu: &Cpu, kind: Kind, fields: Value) -> Option<u64> {
        let cause = self.cur.as_ref().map(|c| c.req);
        self.append(cpu, kind, cause, fields)
    }

    /// Wake the server's waits on the journal after a change that appended
    /// no entry (an operation that ended at an earlier one).
    fn wake(&self) {
        if let Some(shared) = &self.shared {
            shared.journal_seq.send_modify(|_| {});
        }
    }

    fn with_journal<T>(&self, f: impl FnOnce(&mut Journal) -> T) -> Option<T> {
        let shared = self.shared.as_ref()?;
        let mut j = shared.journal.lock().ok()?;
        Some(f(&mut j))
    }

    /// The journal's state for an answer to `ctx`'s request.
    fn meta(&self, ctx: &Ctx) -> Meta {
        let (state_seq, stop_seq, last) = self.with_journal(|j| (j.state_seq, j.stop_seq, j.last())).unwrap_or_default();
        Meta { state_seq, stop_seq, last, seq: ctx.seq, op: ctx.op }
    }

    /// Start carrying out a request: log lines name it from now on.
    fn begin(&mut self, ctx: Ctx) {
        if let Some(shared) = &self.shared
            && let Ok(mut current) = shared.current.lock()
        {
            *current = Some((ctx.req, ctx.tag.clone()));
        }
        self.cur = Some(ctx);
    }

    /// Done with the request being carried out: its context, with what it
    /// did to the journal.
    fn finish(&mut self) -> Ctx {
        if let Some(shared) = &self.shared
            && let Ok(mut current) = shared.current.lock()
        {
            *current = None;
        }
        self.cur.take().unwrap_or_default()
    }

    /// Answer `ctx`'s request with `reply` and the journal's state.
    fn answer(&self, ctx: &Ctx, tx: oneshot::Sender<Answer>, reply: Reply) {
        let _ = tx.send(Answer { reply, meta: self.meta(ctx) });
    }
}

#[cfg(test)]
mod determinism_tests;

#[cfg(test)]
mod tests;
