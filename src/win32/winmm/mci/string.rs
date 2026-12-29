//! MCI's command strings (mciSendStringA): a verb, a device's name and
//! the verb's keywords, made into the command they stand for, and what
//! it returns made into text. And the errors' texts
//! (mciGetErrorStringA).
//!
//! A device's name is an alias or the name a device was opened by, or a
//! device type or file that the command opens for itself (auto-open):
//! such a device closes when the command is done, or when its play
//! ends, and can't take "notify".

use super::*;
use crate::win32::task::{self, Next, Task};

/// What follows a keyword.
#[derive(Clone, Copy)]
enum Arg {
    /// Nothing: the keyword is a flag.
    None,
    /// A number, colon-separated bytes ("2:30:00") as one.
    Int(Field),
    /// A string.
    Str(Field),
    /// The item of MCI_STATUS or MCI_GETDEVCAPS.
    Item(u32),
    /// A value of a field.
    Value(Field, u32),
    /// A time format's name, or its number.
    TimeFormat,
    /// Four numbers: a rectangle's left, top, width and height.
    Rect,
}

/// The fields of `Parms` the keywords set.
#[derive(Clone, Copy)]
enum Field {
    From,
    To,
    Track,
    Number,
    Tempo,
    Port,
    Audio,
    Type,
    Alias,
    FormatTag,
    Channels,
    SamplesPerSec,
    BitsPerSample,
    /// A digitalvideo device's window: its style, parent, handle, how it
    /// shows and its caption; a DC.
    Style,
    Parent,
    Hwnd,
    CmdShow,
    WindowText,
    Hdc,
    /// MCI_SETVIDEO's and MCI_SETAUDIO's value.
    Value,
    /// A value the device works out itself (waveaudio's bytes a second
    /// and alignment, its input and output), or that rust-dos doesn't
    /// use (MCI_BREAK's key).
    Ignored,
}

/// A keyword: its words, the flag it sets, and what follows it. Of two
/// that start alike, the longer comes first.
type Keyword = (&'static [&'static str], u32, Arg);

const COMMON: &[Keyword] = &[
    (&["notify"], MCI_NOTIFY, Arg::None),
    (&["wait"], MCI_WAIT, Arg::None),
    (&["test"], MCI_TEST, Arg::None),
];

const OPEN: &[Keyword] = &[
    (&["type"], MCI_OPEN_TYPE, Arg::Str(Field::Type)),
    (&["alias"], MCI_OPEN_ALIAS, Arg::Str(Field::Alias)),
    (&["shareable"], MCI_OPEN_SHAREABLE, Arg::None),
];

/// OPEN with digitalvideo's own keywords. waveaudio and sequencer don't
/// know them (fixtures/probe-mciavi-keywords).
const OPEN_VIDEO: &[Keyword] = &[
    (&["type"], MCI_OPEN_TYPE, Arg::Str(Field::Type)),
    (&["alias"], MCI_OPEN_ALIAS, Arg::Str(Field::Alias)),
    (&["shareable"], MCI_OPEN_SHAREABLE, Arg::None),
    (
        &["style", "child"],
        video::MCI_DGV_OPEN_WS,
        Arg::Value(Field::Style, 0x4000_0000),
    ),
    (
        &["style", "popup"],
        video::MCI_DGV_OPEN_WS,
        Arg::Value(Field::Style, 0x8000_0000),
    ),
    (
        &["style", "overlapped"],
        video::MCI_DGV_OPEN_WS,
        Arg::Value(Field::Style, 0x00CF_0000),
    ),
    (&["style"], video::MCI_DGV_OPEN_WS, Arg::Int(Field::Style)),
    (
        &["parent"],
        video::MCI_DGV_OPEN_PARENT,
        Arg::Int(Field::Parent),
    ),
    (&["nostatic"], video::MCI_DGV_OPEN_NOSTATIC, Arg::None),
];

const PLAY: &[Keyword] = &[
    (&["from"], MCI_FROM, Arg::Int(Field::From)),
    (&["to"], MCI_TO, Arg::Int(Field::To)),
];

/// MCI_PLAY's, which digitalvideo has more of: MCIAVI's "window",
/// "fullscreen" and "fullscreen by 2" too, which MCIQTZ takes as well.
/// The other devices take only `PLAY`'s.
const PLAY_VIDEO: &[Keyword] = &[
    (&["from"], MCI_FROM, Arg::Int(Field::From)),
    (&["to"], MCI_TO, Arg::Int(Field::To)),
    (&["repeat"], 0x0001_0000, Arg::None),
    (&["reverse"], 0x0002_0000, Arg::None),
    (&["window"], video::MCI_MCIAVI_PLAY_WINDOW, Arg::None),
    (
        &["fullscreen", "by", "2"],
        video::MCI_MCIAVI_PLAY_FULLBY2,
        Arg::None,
    ),
    (
        &["fullscreen"],
        video::MCI_MCIAVI_PLAY_FULLSCREEN,
        Arg::None,
    ),
];

/// digitalvideo's MCI_SETVIDEO: the palette the pictures are drawn
/// with ("palette handle to"), and whether they show.
const SETVIDEO: &[Keyword] = &[
    (
        &["palette", "handle"],
        video::MCI_DGV_SETVIDEO_ITEM,
        Arg::Item(video::MCI_DGV_SETVIDEO_PALHANDLE),
    ),
    (
        &["to"],
        video::MCI_DGV_SETVIDEO_VALUE,
        Arg::Int(Field::Value),
    ),
    (&["on"], MCI_SET_ON, Arg::None),
    (&["off"], MCI_SET_OFF, Arg::None),
];

/// digitalvideo's MCI_SETAUDIO: whether the sound plays.
const SETAUDIO: &[Keyword] = &[
    (&["on"], MCI_SET_ON, Arg::None),
    (&["off"], MCI_SET_OFF, Arg::None),
];

/// digitalvideo's MCI_WINDOW: the window, how it shows, its caption.
const WINDOW: &[Keyword] = &[
    (
        &["handle", "default"],
        video::MCI_DGV_WINDOW_HWND,
        Arg::Value(Field::Hwnd, 0),
    ),
    (&["handle"], video::MCI_DGV_WINDOW_HWND, Arg::Int(Field::Hwnd)),
    (
        &["state", "hide"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 0),
    ),
    (
        &["state", "minimize"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 6),
    ),
    (
        &["state", "restore"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 9),
    ),
    (
        &["state", "show", "maximized"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 3),
    ),
    (
        &["state", "show", "minimized"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 2),
    ),
    (
        &["state", "show", "min", "noactive"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 7),
    ),
    (
        &["state", "show", "na"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 8),
    ),
    (
        &["state", "show", "noactivate"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 4),
    ),
    (
        &["state", "show", "normal"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 1),
    ),
    (
        &["state", "show"],
        video::MCI_DGV_WINDOW_STATE,
        Arg::Value(Field::CmdShow, 5),
    ),
    (
        &["text"],
        video::MCI_DGV_WINDOW_TEXT,
        Arg::Str(Field::WindowText),
    ),
];

/// digitalvideo's MCI_PUT and MCI_WHERE: which rectangle, and MCI_PUT's.
const PUT: &[Keyword] = &[
    (&["source"], video::MCI_DGV_PUT_SOURCE, Arg::None),
    (&["destination"], video::MCI_DGV_PUT_DESTINATION, Arg::None),
    (&["frame"], 0x0008_0000, Arg::None),
    (&["video"], 0x0010_0000, Arg::None),
    (&["window"], video::MCI_DGV_PUT_WINDOW, Arg::None),
    (&["client"], video::MCI_DGV_PUT_CLIENT, Arg::None),
    (&["at"], video::MCI_DGV_RECT, Arg::Rect),
];

/// MPEGVideo's put, which hasn't AVIVideo's "client".
const PUT_MPEG: &[Keyword] = &[
    (&["source"], video::MCI_DGV_PUT_SOURCE, Arg::None),
    (&["destination"], video::MCI_DGV_PUT_DESTINATION, Arg::None),
    (&["frame"], 0x0008_0000, Arg::None),
    (&["video"], 0x0010_0000, Arg::None),
    (&["window"], video::MCI_DGV_PUT_WINDOW, Arg::None),
    (&["at"], video::MCI_DGV_RECT, Arg::Rect),
];

const WHERE: &[Keyword] = &[
    (&["source"], video::MCI_DGV_PUT_SOURCE, Arg::None),
    (&["destination"], video::MCI_DGV_PUT_DESTINATION, Arg::None),
    (&["frame"], 0x0008_0000, Arg::None),
    (&["video"], 0x0010_0000, Arg::None),
    (&["window"], video::MCI_DGV_PUT_WINDOW, Arg::None),
    (&["max"], 0x0040_0000, Arg::None),
];

/// digitalvideo's MCI_UPDATE and MCI_REALIZE.
const UPDATE: &[Keyword] = &[
    (&["hdc"], video::MCI_DGV_UPDATE_HDC, Arg::Int(Field::Hdc)),
    (&["at"], video::MCI_DGV_RECT, Arg::Rect),
    (&["paint"], 0x0004_0000, Arg::None),
];

const REALIZE: &[Keyword] = &[
    (&["normal"], video::MCI_DGV_REALIZE_NORM, Arg::None),
    (&["background"], video::MCI_DGV_REALIZE_BKGD, Arg::None),
];

/// digitalvideo's MCI_STEP.
const STEP: &[Keyword] = &[
    (&["by"], 0x0002_0000, Arg::Int(Field::Number)),
    (&["reverse"], 0x0001_0000, Arg::None),
];

const SEEK: &[Keyword] = &[
    (&["to", "start"], MCI_SEEK_TO_START, Arg::None),
    (&["to", "end"], MCI_SEEK_TO_END, Arg::None),
    (&["to"], MCI_TO, Arg::Int(Field::To)),
];

const STATUS: &[Keyword] = &[
    (&["length"], MCI_STATUS_ITEM, Arg::Item(MCI_STATUS_LENGTH)),
    // digitalvideo's.
    (
        &["window", "handle"],
        MCI_STATUS_ITEM,
        Arg::Item(video::MCI_DGV_STATUS_HWND),
    ),
    (
        &["palette", "handle"],
        MCI_STATUS_ITEM,
        Arg::Item(video::MCI_DGV_STATUS_HPAL),
    ),
    (
        &["window", "visible"],
        MCI_STATUS_ITEM,
        Arg::Item(video::MCI_DGV_STATUS_WINDOW_VISIBLE),
    ),
    (
        &["window", "minimized"],
        MCI_STATUS_ITEM,
        Arg::Item(video::MCI_DGV_STATUS_WINDOW_MINIMIZED),
    ),
    (
        &["window", "maximized"],
        MCI_STATUS_ITEM,
        Arg::Item(video::MCI_DGV_STATUS_WINDOW_MAXIMIZED),
    ),
    (
        &["position"],
        MCI_STATUS_ITEM,
        Arg::Item(MCI_STATUS_POSITION),
    ),
    (
        &["number", "of", "tracks"],
        MCI_STATUS_ITEM,
        Arg::Item(MCI_STATUS_NUMBER_OF_TRACKS),
    ),
    (&["mode"], MCI_STATUS_ITEM, Arg::Item(MCI_STATUS_MODE)),
    (
        &["media", "present"],
        MCI_STATUS_ITEM,
        Arg::Item(MCI_STATUS_MEDIA_PRESENT),
    ),
    (
        &["time", "format"],
        MCI_STATUS_ITEM,
        Arg::Item(MCI_STATUS_TIME_FORMAT),
    ),
    (&["ready"], MCI_STATUS_ITEM, Arg::Item(MCI_STATUS_READY)),
    (
        &["current", "track"],
        MCI_STATUS_ITEM,
        Arg::Item(MCI_STATUS_CURRENT_TRACK),
    ),
    (&["type"], MCI_STATUS_ITEM, Arg::Item(0x4001)),
    (&["tempo"], MCI_STATUS_ITEM, Arg::Item(0x4002)),
    (&["port"], MCI_STATUS_ITEM, Arg::Item(0x4003)),
    (&["slave"], MCI_STATUS_ITEM, Arg::Item(0x4007)),
    (&["master"], MCI_STATUS_ITEM, Arg::Item(0x4008)),
    (&["offset"], MCI_STATUS_ITEM, Arg::Item(0x4009)),
    (&["division", "type"], MCI_STATUS_ITEM, Arg::Item(0x400A)),
    (&["start"], MCI_STATUS_START, Arg::None),
    (&["track"], MCI_TRACK, Arg::Int(Field::Track)),
    // waveaudio's.
    (&["format", "tag"], MCI_STATUS_ITEM, Arg::Item(0x4001)),
    (&["channels"], MCI_STATUS_ITEM, Arg::Item(0x4002)),
    (&["samplespersec"], MCI_STATUS_ITEM, Arg::Item(0x4003)),
    (&["bytespersec"], MCI_STATUS_ITEM, Arg::Item(0x4004)),
    (&["alignment"], MCI_STATUS_ITEM, Arg::Item(0x4005)),
    (&["bitspersample"], MCI_STATUS_ITEM, Arg::Item(0x4006)),
    (&["level"], MCI_STATUS_ITEM, Arg::Item(0x4007)),
    (&["input"], MCI_STATUS_ITEM, Arg::Item(0x0040_0000)),
    (&["output"], MCI_STATUS_ITEM, Arg::Item(0x0080_0000)),
];

const SET: &[Keyword] = &[
    (&["time", "format"], MCI_SET_TIME_FORMAT, Arg::TimeFormat),
    (&["door", "open"], MCI_SET_DOOR_OPEN, Arg::None),
    (&["door", "closed"], MCI_SET_DOOR_CLOSED, Arg::None),
    (
        &["audio", "all"],
        MCI_SET_AUDIO,
        Arg::Value(Field::Audio, 0),
    ),
    (
        &["audio", "left"],
        MCI_SET_AUDIO,
        Arg::Value(Field::Audio, 1),
    ),
    (
        &["audio", "right"],
        MCI_SET_AUDIO,
        Arg::Value(Field::Audio, 2),
    ),
    (&["video"], MCI_SET_VIDEO, Arg::None),
    (&["on"], MCI_SET_ON, Arg::None),
    (&["off"], MCI_SET_OFF, Arg::None),
    (&["tempo"], 0x0001_0000, Arg::Int(Field::Tempo)),
    (
        &["port", "mapper"],
        0x0002_0000,
        Arg::Value(Field::Port, 65535),
    ),
    (
        &["port", "none"],
        0x0002_0000,
        Arg::Value(Field::Port, 65533),
    ),
    (&["port"], 0x0002_0000, Arg::Int(Field::Port)),
    // waveaudio's (MCI_WAVE_SET_*, MCI_WAVE_INPUT and _OUTPUT).
    (
        &["format", "tag", "pcm"],
        0x0001_0000,
        Arg::Value(Field::FormatTag, 1),
    ),
    (&["format", "tag"], 0x0001_0000, Arg::Int(Field::FormatTag)),
    (&["channels"], 0x0002_0000, Arg::Int(Field::Channels)),
    (
        &["samplespersec"],
        0x0004_0000,
        Arg::Int(Field::SamplesPerSec),
    ),
    (&["bytespersec"], 0x0008_0000, Arg::Int(Field::Ignored)),
    (&["alignment"], 0x0010_0000, Arg::Int(Field::Ignored)),
    (
        &["bitspersample"],
        0x0020_0000,
        Arg::Int(Field::BitsPerSample),
    ),
    (&["any", "input"], 0x0400_0000, Arg::None),
    (&["any", "output"], 0x0800_0000, Arg::None),
    (&["input"], 0x0040_0000, Arg::Int(Field::Ignored)),
    (&["output"], 0x0080_0000, Arg::Int(Field::Ignored)),
];

const CAPABILITY: &[Keyword] = &[
    (
        &["can", "record"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_CAN_RECORD),
    ),
    (
        &["has", "audio"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_HAS_AUDIO),
    ),
    (
        &["has", "video"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_HAS_VIDEO),
    ),
    (
        &["device", "type"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_DEVICE_TYPE),
    ),
    (
        &["uses", "files"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_USES_FILES),
    ),
    (
        &["compound", "device"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_COMPOUND_DEVICE),
    ),
    (
        &["can", "eject"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_CAN_EJECT),
    ),
    (
        &["can", "play"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_CAN_PLAY),
    ),
    (
        &["can", "save"],
        MCI_GETDEVCAPS_ITEM,
        Arg::Item(MCI_GETDEVCAPS_CAN_SAVE),
    ),
    // waveaudio's.
    (&["inputs"], MCI_GETDEVCAPS_ITEM, Arg::Item(0x4001)),
    (&["outputs"], MCI_GETDEVCAPS_ITEM, Arg::Item(0x4002)),
];

/// MCI_INFO's, of the devices other than AVIVideo.
const INFO: &[Keyword] = &[
    (&["product"], MCI_INFO_PRODUCT, Arg::None),
    (&["file"], MCI_INFO_FILE, Arg::None),
    (&["upc"], MCI_INFO_MEDIA_UPC, Arg::None),
    (&["identity"], MCI_INFO_MEDIA_IDENTITY, Arg::None),
];

/// AVIVideo's MCI_INFO keywords, with "version", which has
/// MCI_INFO_MEDIA_UPC's bit.
const INFO_AVI: &[Keyword] = &[
    (&["product"], MCI_INFO_PRODUCT, Arg::None),
    (&["file"], MCI_INFO_FILE, Arg::None),
    (&["version"], video::MCI_INFO_VERSION, Arg::None),
    (&["window", "text"], video::MCI_DGV_INFO_TEXT, Arg::None),
    (
        &["usage"],
        video::MCI_DGV_INFO_ITEM,
        Arg::Item(video::MCI_DGV_INFO_USAGE),
    ),
];

/// Every device's MCI_INFO keywords, which a command is parsed with
/// before its device is known: `send_string` reads them again with the
/// device's own.
const INFO_ANY: &[Keyword] = &[
    (&["product"], MCI_INFO_PRODUCT, Arg::None),
    (&["file"], MCI_INFO_FILE, Arg::None),
    (&["upc"], MCI_INFO_MEDIA_UPC, Arg::None),
    (&["identity"], MCI_INFO_MEDIA_IDENTITY, Arg::None),
    (&["version"], video::MCI_INFO_VERSION, Arg::None),
    (&["window", "text"], video::MCI_DGV_INFO_TEXT, Arg::None),
    (
        &["usage"],
        video::MCI_DGV_INFO_ITEM,
        Arg::Item(video::MCI_DGV_INFO_USAGE),
    ),
];

const SYSINFO: &[Keyword] = &[
    (&["quantity"], MCI_SYSINFO_QUANTITY, Arg::None),
    (&["open"], MCI_SYSINFO_OPEN, Arg::None),
    (&["name"], MCI_SYSINFO_NAME, Arg::Int(Field::Number)),
    (&["installname"], MCI_SYSINFO_INSTALLNAME, Arg::None),
];

const CUE: &[Keyword] = &[
    (&["input"], 0x0040_0000, Arg::None),
    (&["output"], 0x0080_0000, Arg::None),
];

/// MCI_BREAK's keywords: "on" and the virtual key that breaks a wait,
/// "off" for none (MCI_BREAK_KEY and MCI_BREAK_OFF, as Microsoft's
/// "break command" lists them). WINMM keeps the key itself, which
/// rust-dos doesn't use (`super::device_command`). Gunman Chronicles
/// sets it with "break ... on" at every start (#4207).
const BREAK: &[Keyword] = &[
    (&["on"], 0x0100, Arg::Int(Field::Ignored)),
    (&["off"], 0x0400, Arg::None),
];

/// The verbs: their commands and keywords.
const VERBS: &[(&str, u32, &[Keyword])] = &[
    ("open", MCI_OPEN, OPEN),
    ("close", MCI_CLOSE, &[]),
    ("play", MCI_PLAY, PLAY_VIDEO),
    ("seek", MCI_SEEK, SEEK),
    ("stop", MCI_STOP, &[]),
    ("pause", MCI_PAUSE, &[]),
    ("resume", MCI_RESUME, &[]),
    ("status", MCI_STATUS, STATUS),
    ("set", MCI_SET, SET),
    ("capability", MCI_GETDEVCAPS, CAPABILITY),
    ("info", MCI_INFO, INFO_ANY),
    ("sysinfo", MCI_SYSINFO, SYSINFO),
    ("break", MCI_BREAK, BREAK),
    ("cue", MCI_CUE, CUE),
    ("record", MCI_RECORD, PLAY),
    ("save", MCI_SAVE, &[]),
    ("load", MCI_LOAD, &[]),
    ("delete", MCI_DELETE, PLAY),
    ("step", MCI_STEP, STEP),
    ("window", video::MCI_WINDOW, WINDOW),
    ("put", video::MCI_PUT, PUT),
    ("where", video::MCI_WHERE, WHERE),
    ("update", video::MCI_UPDATE, UPDATE),
    ("realize", video::MCI_REALIZE, REALIZE),
    ("setvideo", video::MCI_SETVIDEO, SETVIDEO),
    ("setaudio", video::MCI_SETAUDIO, SETAUDIO),
    ("spin", MCI_SPIN, &[]),
    ("sound", MCI_SOUND, &[]),
];

/// MCI_SOUND: a system sound, by its name in WIN.INI's [sounds].
const MCI_SOUND: u32 = 0x0812;

/// The words of a command string; a quoted one may have spaces.
fn words(text: &str) -> Result<Vec<String>, u32> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_ascii_whitespace()).is_some() {}
        let Some(&c) = chars.peek() else {
            return Ok(out);
        };
        let mut word = String::new();
        if c == '"' {
            chars.next();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some(c) => word.push(c),
                    None => return Err(MCIERR_NO_CLOSING_QUOTE),
                }
            }
            if chars.peek().is_some_and(|c| !c.is_ascii_whitespace()) {
                return Err(MCIERR_EXTRA_CHARACTERS);
            }
        } else {
            while let Some(c) = chars.next_if(|c| !c.is_ascii_whitespace()) {
                word.push(c);
            }
        }
        out.push(word);
    }
}

/// A number of a command string: decimal, or up to four bytes with
/// colons between them.
fn number(word: &str) -> Result<u32, u32> {
    let parts: Vec<&str> = word.split(':').collect();
    if parts.len() > 4
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(MCIERR_BAD_INTEGER);
    }
    if parts.len() == 1 {
        return word.parse().map_err(|_| MCIERR_BAD_INTEGER);
    }
    let mut value = 0u32;
    for (k, p) in parts.iter().enumerate() {
        let b: u32 = p.parse().map_err(|_| MCIERR_BAD_INTEGER)?;
        if b > 255 {
            return Err(MCIERR_BAD_INTEGER);
        }
        value |= b << (8 * k);
    }
    Ok(value)
}

/// The time formats' names.
const TIME_FORMATS: &[(&[&str], u32)] = &[
    (&["milliseconds"], 0),
    (&["ms"], 0),
    (&["hms"], 1),
    (&["msf"], 2),
    (&["frames"], 3),
    (&["smpte", "24"], 4),
    (&["smpte", "25"], 5),
    (&["smpte", "30", "drop"], 7),
    (&["smpte", "30"], 6),
    (&["bytes"], 8),
    (&["samples"], 9),
    (&["tmsf"], 10),
    (&["song", "pointer"], 0x4001),
];

/// The name of a time format.
fn time_format_name(format: u32) -> String {
    match TIME_FORMATS.iter().find(|&&(_, f)| f == format && f != 0) {
        Some((words, _)) => words.join(" "),
        None if format == 0 => "milliseconds".to_string(),
        None => format.to_string(),
    }
}

/// Whether `words` start with the keyword's words.
fn starts_with(words: &[String], keyword: &[&str]) -> bool {
    words.len() >= keyword.len()
        && keyword
            .iter()
            .zip(words)
            .all(|(k, w)| w.eq_ignore_ascii_case(k))
}

/// The flags and parameters of the words after the device's name.
fn parse(mut rest: &[String], table: &[Keyword], p: &mut Parms) -> Result<u32, u32> {
    let mut flags = 0;
    while !rest.is_empty() {
        let Some(&(kw, flag, arg)) = table
            .iter()
            .chain(COMMON)
            .find(|(kw, _, _)| starts_with(rest, kw))
        else {
            return Err(MCIERR_UNRECOGNIZED_KEYWORD);
        };
        if flags & flag != 0 && !matches!(arg, Arg::Item(_)) {
            return Err(MCIERR_DUPLICATE_FLAGS);
        }
        flags |= flag;
        rest = &rest[kw.len()..];
        let set = |p: &mut Parms, field: Field, v: u32| match field {
            Field::From => p.from = v,
            Field::To => p.to = v,
            Field::Track => p.track = v,
            Field::Number => p.number = v,
            Field::Tempo => p.tempo = v,
            Field::Port => p.port = v,
            Field::Audio => p.audio = v,
            Field::FormatTag => p.format_tag = v,
            Field::Channels => p.channels = v,
            Field::SamplesPerSec => p.samples_per_sec = v,
            Field::BitsPerSample => p.bits_per_sample = v,
            Field::Style => p.style = v,
            Field::Parent => p.parent = v,
            Field::Hwnd => p.hwnd = v,
            Field::CmdShow => p.cmd_show = v,
            Field::Hdc => p.hdc = v,
            Field::Value => p.value = v,
            Field::Type | Field::Alias | Field::WindowText | Field::Ignored => {}
        };
        match arg {
            Arg::None => {}
            Arg::Item(item) => {
                if p.item != 0 && p.item != item {
                    return Err(MCIERR_FLAGS_NOT_COMPATIBLE);
                }
                p.item = item;
            }
            Arg::Value(field, v) => set(p, field, v),
            Arg::Int(field) => {
                let Some(word) = rest.first() else {
                    return Err(MCIERR_MISSING_PARAMETER);
                };
                set(p, field, number(word)?);
                rest = &rest[1..];
            }
            Arg::Str(field) => {
                let Some(word) = rest.first() else {
                    return Err(MCIERR_MISSING_STRING_ARGUMENT);
                };
                match field {
                    Field::Type => p.open_type = word.clone(),
                    Field::WindowText => p.window_text = word.clone(),
                    _ => p.alias = word.clone(),
                }
                rest = &rest[1..];
            }
            Arg::Rect => {
                if rest.len() < 4 {
                    return Err(MCIERR_MISSING_PARAMETER);
                }
                for (value, word) in p.rect.iter_mut().zip(rest) {
                    // A rectangle's numbers may be negative.
                    *value = match word.strip_prefix('-') {
                        Some(w) => -(number(w)? as i32),
                        None => number(word)? as i32,
                    };
                }
                rest = &rest[4..];
            }
            Arg::TimeFormat => {
                if let Some(&(words, f)) = TIME_FORMATS.iter().find(|(w, _)| starts_with(rest, w)) {
                    p.time_format = f;
                    rest = &rest[words.len()..];
                } else if let Some(word) = rest.first() {
                    p.time_format = number(word).map_err(|_| MCIERR_BAD_CONSTANT)?;
                    rest = &rest[1..];
                } else {
                    return Err(MCIERR_MISSING_PARAMETER);
                }
            }
        }
    }
    Ok(flags)
}

/// An open of `name` with a keyword that OPEN lacks: `rest` read with the
/// device's own keywords. On Windows 98 SE a "new" without its alias and a
/// device that isn't found come before the keyword's error
/// (fixtures/probe-mciavi-keywords). Which of the two is first isn't
/// probed.
///
/// waveaudio and sequencer refuse the keywords. cdaudio's error without a
/// CD drive comes before any keyword's. With a drive it isn't probed, and
/// rust-dos takes the words.
fn parse_device_open(name: &str, rest: &[String], p: &mut Parms) -> Result<u32, u32> {
    // The word after `key`, which isn't itself the value of another.
    let after = |key: &str| {
        let mut words = rest.iter();
        while let Some(word) = words.next() {
            if word.eq_ignore_ascii_case(key) {
                return words.next();
            }
            if word.eq_ignore_ascii_case("alias") || word.eq_ignore_ascii_case("type") {
                words.next();
            }
        }
        None
    };
    if name.eq_ignore_ascii_case("new") && after("alias").is_none() {
        return Err(MCIERR_NEW_REQUIRES_ALIAS);
    }
    let kind = match after("type") {
        Some(given) => type_of_name(given),
        None => match name.split_once('!') {
            Some((given, _)) => type_of_name(given),
            None => type_of_name(name).or_else(|| type_of_file(name)),
        },
    };
    match kind {
        None => Err(MCIERR_INVALID_DEVICE_NAME),
        Some(MCI_DEVTYPE_WAVEFORM_AUDIO | MCI_DEVTYPE_SEQUENCER) => {
            Err(MCIERR_UNRECOGNIZED_KEYWORD)
        }
        Some(_) => parse(rest, OPEN_VIDEO, p),
    }
}

/// The text of what a command returned.
fn return_text(p: &Parms) -> Option<String> {
    let [b0, b1, b2, b3] = p.ret.to_le_bytes();
    Some(match p.ret_kind {
        Ret::None => return None,
        Ret::Int => p.ret.to_string(),
        Ret::Bool => if p.ret != 0 { "true" } else { "false" }.to_string(),
        Ret::Constant => constant_name(p.ret).map_or_else(|| p.ret.to_string(), str::to_string),
        Ret::TimeFormat => time_format_name(p.ret),
        Ret::Colon3 => format!("{:02}:{:02}:{:02}", b0, b1, b2),
        Ret::Colon4 => format!("{:02}:{:02}:{:02}:{:02}", b0, b1, b2, b3),
        Ret::Text => p.text.clone(),
        Ret::Rect => {
            let [l, t, w, h] = p.rect;
            format!("{l} {t} {w} {h}")
        }
    })
}

/// The names of the constants commands return.
pub(crate) fn constant_name(value: u32) -> Option<&'static str> {
    Some(match value {
        524 => "not ready",
        525 => "stopped",
        526 => "playing",
        527 => "recording",
        528 => "seeking",
        529 => "paused",
        530 => "open",
        513 => "vcr",
        514 => "videodisc",
        515 => "overlay",
        516 => "cdaudio",
        517 => "dat",
        518 => "scanner",
        519 => "animation",
        520 => "digitalvideo",
        521 => "other",
        522 => "waveaudio",
        523 => "sequencer",
        1088 => "audio",
        1089 => "other",
        1216 => "PPQN",
        1217 => "SMPTE 24 Frame",
        1218 => "SMPTE 25 Frame",
        1219 => "SMPTE 30 Drop Frame",
        1220 => "file",
        1221 => "midi",
        1222 => "smpte",
        _ => return None,
    })
}

/// mciSendStringA(command, return, size, callback window).
pub fn mci_send_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, ret, size, hwnd] = args else {
        unreachable!()
    };
    if at == 0 {
        return Some(MCIERR_MISSING_COMMAND_STRING);
    }
    let text = read_string(cpu, at, 1024)?;
    // The bytes the call read, with the NUL that ended them: `read_string`
    // makes a char of each byte, whose UTF-8 is longer when the byte is
    // above 7Fh.
    let command = Some((at, text.chars().count() as u32 + 1));
    with_calls(cpu, |cpu| {
        send_string(cpu, &text, command, ret, size, hwnd, 0)
    })
}

/// mciSendStringA's work, for the command `text`, read from `command`
/// (its address and length with the NUL; mciExecute, whose status
/// returns nothing a loop could poll, gives none): None when the thread
/// waits for a play, or a page isn't there. The function that sent it
/// returns `waited` once that play has ended.
fn send_string(
    cpu: &mut Cpu,
    text: &str,
    command: Option<(u32, u32)>,
    ret: u32,
    size: u32,
    hwnd: u32,
    waited: u32,
) -> Option<u32> {
    if ret != 0 && size != 0 {
        if !cpu.bus.guest_probe(ret, 1, true) {
            return None;
        }
        cpu.bus.guest_write_8(ret, 0);
    }
    let words = match words(text) {
        Ok(w) => w,
        Err(e) => return Some(e),
    };
    let Some(verb) = words.first() else {
        return Some(MCIERR_MISSING_COMMAND_STRING);
    };
    let Some(&(_, msg, table)) = VERBS.iter().find(|(v, _, _)| v.eq_ignore_ascii_case(verb)) else {
        return Some(MCIERR_UNRECOGNIZED_COMMAND);
    };
    let Some(name) = words.get(1) else {
        return Some(MCIERR_MISSING_DEVICE_NAME);
    };
    let mut p = Parms {
        callback: hwnd,
        ..Parms::default()
    };
    let mut flags = match parse(&words[2..], table, &mut p) {
        Ok(f) => f,
        // A keyword that not every open has may be the device's own.
        Err(MCIERR_UNRECOGNIZED_KEYWORD) if msg == MCI_OPEN => {
            p = Parms {
                callback: hwnd,
                ..Parms::default()
            };
            match parse_device_open(name, &words[2..], &mut p) {
                Ok(f) => f,
                Err(e) => return Some(e),
            }
        }
        // An info's keywords are its device's, read again once the
        // device is found, which Windows 98 SE's MCI looks for first
        // (fixtures/probe-mciavi-info-version). INFO_ANY takes "upc"
        // and "version" together, which share a bit, for a duplicate.
        Err(_) if msg == MCI_INFO => 0,
        Err(e) => return Some(e),
    };
    let mut id = 0;
    // Whether the command went to a device that a command of its own
    // opened, which the command leaves open, and as it was if the device's
    // answer is steady. One opened for a command (`auto`) was opened by
    // it, or may close at its end.
    let mut was_open = false;
    let error = match msg {
        MCI_SOUND => {
            // The system sounds play silently (wave.rs's PlaySound), and
            // one that isn't defined plays the default sound.
            if flags & MCI_NOTIFY != 0 {
                post(cpu, hwnd, MCI_NOTIFY_SUCCESSFUL, 0);
            }
            0
        }
        MCI_OPEN => {
            if name.eq_ignore_ascii_case("new") {
                if flags & MCI_OPEN_ALIAS == 0 {
                    return Some(MCIERR_NEW_REQUIRES_ALIAS);
                }
                if flags & MCI_OPEN_SHAREABLE != 0 {
                    return Some(MCIERR_UNSUPPORTED_FUNCTION);
                }
                if flags & MCI_OPEN_TYPE == 0 {
                    return Some(MCIERR_DEVICE_TYPE_REQUIRED);
                }
                // The device gets an empty name, as from
                // mciSendCommand (fixtures/probe-mci-empty-element).
                flags |= MCI_OPEN_ELEMENT;
            } else if name.is_empty() {
                return Some(MCIERR_MISSING_DEVICE_NAME);
            } else if flags & MCI_OPEN_TYPE == 0 && type_of_name(name).is_some() {
                flags |= MCI_OPEN_TYPE;
                p.open_type = name.clone();
            } else {
                flags |= MCI_OPEN_ELEMENT;
                p.element = name.clone();
            }
            open(cpu, flags, &mut p, false)
        }
        MCI_SYSINFO if flags & MCI_SYSINFO_INSTALLNAME != 0 => {
            if name.eq_ignore_ascii_case("all") {
                return Some(MCIERR_CANNOT_USE_ALL);
            }
            let index = find_name(cpu, name);
            install_name(cpu, index, flags, &mut p)
        }
        MCI_SYSINFO => {
            let kind = if name.eq_ignore_ascii_case("all") {
                None
            } else if let Some(t) = type_of_name(name) {
                Some(t)
            } else if let Some(i) = find_name(cpu, name) {
                Some(device(cpu, i).kind)
            } else {
                return Some(MCIERR_INVALID_DEVICE_NAME);
            };
            sysinfo(cpu, kind, flags, &mut p)
        }
        _ if name.eq_ignore_ascii_case("all") => {
            if msg != MCI_CLOSE {
                return Some(MCIERR_CANNOT_USE_ALL);
            }
            close_all(cpu, flags, &mut p);
            0
        }
        _ => {
            let i = match find_name(cpu, name) {
                Some(i) => i,
                None => match auto_open(cpu, name, msg, flags) {
                    Ok(i) => i,
                    Err(e) => return Some(e),
                },
            };
            id = device(cpu, i).id;
            let auto = device(cpu, i).auto;
            was_open = !auto;
            // A play's and an info's keywords are the device's: the
            // play keywords only digitalvideo has are unknown to the
            // others, and so are the info keywords only MCIAVI has.
            // MPEGVideo takes the other devices' info keywords, as
            // MCIQTZ's weren't probed.
            let kind = device(cpu, i).kind;
            let is_video = matches!(kind, video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO);
            let is_avi = kind == video::AVI_VIDEO;
            let own = match msg {
                MCI_PLAY if !is_video => Some(PLAY),
                MCI_INFO if is_avi => Some(INFO_AVI),
                MCI_INFO => Some(INFO),
                video::MCI_PUT if is_video && !is_avi => Some(PUT_MPEG),
                _ => None,
            };
            let check = |table, q: &mut Parms| parse(&words[2..], table, q);
            if let Some(table) = own {
                let mut q = Parms::default();
                match check(table, &mut q) {
                    // The flags and item of the device's own keywords.
                    Ok(f) if msg == MCI_INFO => {
                        flags = f;
                        p.item = q.item;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        // MCIAVI takes the other devices' "upc" and
                        // "identity" as constants it has no use for.
                        let other = check(INFO, &mut Parms::default());
                        let e = if msg == MCI_INFO && is_avi && other.is_ok() {
                            MCIERR_BAD_CONSTANT
                        } else {
                            e
                        };
                        if auto {
                            close_device(cpu, i);
                        }
                        return Some(e);
                    }
                }
            }
            let error = device_command(cpu, i, msg, flags, &mut p);
            // A device opened for the command closes, unless it plays,
            // or the command runs again after a call into USER32
            // (video.rs), which finds the device still open: closing
            // it would destroy the window the command goes on with.
            if auto
                && msg != MCI_CLOSE
                && error != video::NEEDS_CALL
                && let Some(i) = find(cpu, id)
                && busy_until(cpu, i).is_none()
            {
                close_device(cpu, i);
            }
            error
        }
    };
    if error != 0 {
        return Some(error);
    }
    // SYSINFO's answer needs somewhere to go; the others' are dropped.
    if msg == MCI_SYSINFO && ret == 0 {
        return Some(MCIERR_PARAM_OVERFLOW);
    }
    if let Some(text) = return_text(&p)
        && ret != 0
    {
        if text.len() as u32 >= size {
            return Some(MCIERR_PARAM_OVERFLOW);
        }
        write_text(cpu, ret, size, &text)?;
    }
    if wait_for_play(cpu, id, msg, flags, waited) {
        return None;
    }
    // A status of an open device that the device read without changing
    // anything, with no notification: as for mciSendCommandA's
    // (`send_command`), the passes of a loop that polls it see the same
    // answer until an event changes the device. The call read the
    // command's text, and wrote the answer, which the bus notes. Magic:
    // The Gathering's intro asks "status movie mode" in such a loop.
    if msg == MCI_STATUS
        && was_open
        && p.steady
        && flags & MCI_NOTIFY == 0
        && let Some((at, len)) = command
    {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
        crate::idle::reads_also(cpu, at, len);
    }
    Some(0)
}

/// A device that a command names by its type or file and that isn't
/// open: opened for the command.
fn auto_open(cpu: &mut Cpu, name: &str, msg: u32, flags: u32) -> Result<usize, u32> {
    let known = type_of_name(name).is_some()
        || name.contains('!')
        || name.rsplit_once('.').is_some_and(|(_, e)| !e.is_empty());
    if !known {
        return Err(MCIERR_INVALID_DEVICE_NAME);
    }
    if msg == MCI_CLOSE {
        return Err(MCIERR_INVALID_DEVICE_NAME);
    }
    if flags & MCI_NOTIFY != 0 {
        return Err(MCIERR_NOTIFY_ON_AUTO_OPEN);
    }
    let mut p = Parms::default();
    let open_flags = if type_of_name(name).is_some() {
        p.open_type = name.to_string();
        MCI_OPEN_TYPE
    } else {
        p.element = name.to_string();
        MCI_OPEN_ELEMENT
    };
    match open(cpu, open_flags, &mut p, true) {
        0 => find(cpu, p.ret).ok_or(MCIERR_INTERNAL),
        e => Err(e),
    }
}

const MCIERR_MISSING_DEVICE_NAME: u32 = 292;
const MCIERR_DEVICE_TYPE_REQUIRED: u32 = 287;

/// mciExecute(command): mciSendStringA without a return, TRUE when it
/// worked. An error's text comes up in a message box, which has no owner
/// and is named after the command's device (fixtures/probe-mciexecute).
pub fn mci_execute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = read_string(cpu, args[0], 1024)?;
    let error = with_calls(cpu, |cpu| send_string(cpu, &text, None, 0, 0, 0, TRUE))?;
    if error == 0 {
        return Some(TRUE);
    }
    // The box is USER32's: map it in a program that doesn't import it.
    if crate::win32::loader::map_builtin_named(cpu, "USER32.DLL").is_none() {
        return Some(FALSE);
    }
    task::start(cpu, task::MCI_EXECUTE, vec![args[0], error], BOX_SCRATCH)
}

/// The room for `mci_execute`'s two strings, of `BOX_TEXT` bytes each.
const BOX_SCRATCH: u32 = 2 * BOX_TEXT;
const BOX_TEXT: u32 = 512;
const MB_ICONHAND: u32 = 0x10;

/// The task of `mci_execute`'s message box. Its variables are the
/// command's address and the error.
pub fn execute_step(cpu: &mut Cpu, t: &mut Task, _value: u32) -> Next {
    if t.step != 0 {
        return Next::Done(FALSE);
    }
    let command = read_string(cpu, t.var(0), 1024).unwrap_or_default();
    let text = errors::error_string(t.var(1)).unwrap_or_default();
    let (text_at, caption_at) = (t.scratch, t.scratch + BOX_TEXT);
    let device = device_word(&command);
    let written = write_text(cpu, text_at, BOX_TEXT, &text)
        .and_then(|_| write_text(cpu, caption_at, BOX_TEXT, device.unwrap_or("")));
    if written.is_none() {
        return Next::Done(FALSE);
    }
    // Without one, the box is called "Error".
    let caption = if device.is_some() { caption_at } else { 0 };
    let message_box = crate::win32::user32::address_of(cpu, "MessageBoxA");
    Next::call(message_box, &[0, text_at, caption, MB_ICONHAND], 1)
}

/// The second word of a command string, its device, as it stands there but
/// for its quotes: the caption of `mci_execute`'s message box. None if the
/// quote it starts with isn't closed.
fn device_word(command: &str) -> Option<&str> {
    let space = |c: char| c.is_ascii_whitespace();
    let command = command.trim_start_matches(space);
    let rest = command.split_once(space).map_or("", |(_, rest)| rest);
    let rest = rest.trim_start_matches(space);
    match rest.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map(|(device, _)| device),
        None => rest.split(space).next(),
    }
}

/// mciGetErrorStringA(error, text, size): TRUE when the error has a
/// text, also when the buffer has no room for it.
pub fn mci_get_error_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[error, at, size] = args else {
        unreachable!()
    };
    if at == 0 {
        return Some(FALSE);
    }
    let text = errors::error_string(error);
    write_text(cpu, at, size, text.as_deref().unwrap_or_default())?;
    Some(text.is_some() as u32)
}
