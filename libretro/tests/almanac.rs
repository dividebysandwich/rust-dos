//! Games looked up in the almanac as their content is loaded
//! (src/almanac.rs), against a stand-in for it on a local port, with a
//! frontend that has a gamepad and no OpenGL. Each test runs on a thread
//! of its own, which the core's state is per.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use rust_dos_libretro::ffi::*;
use rust_dos_libretro::*;

// ----------------------------------------------------------------------
// The almanac
// ----------------------------------------------------------------------

/// The lookups the stand-in got, as the core sent them, in upper case: the
/// files' names are in lower case there.
static LOOKUPS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Start the stand-in, once. It knows the programs named KNOWN*.COM: their
/// game runs on a 386, with a gamepad mapping. That of TOUCH*.COM has
/// settings for a touchscreen alone, which the device has, and that of
/// BOTH*.COM has them and a 386.
fn almanac() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        // SAFETY: every test here starts with this, and no core runs yet.
        unsafe {
            std::env::set_var("RUST_DOS_ALMANAC_API", api);
            std::env::set_var("RUST_DOS_TOUCHSCREEN", "true");
        }
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || answer(stream));
            }
        });
    });
}

fn answer(mut stream: TcpStream) {
    let mut request = String::new();
    let mut part = [0; 4096];
    // Up to the end of the body that the headers announce.
    let whole = |request: &str| {
        let (head, body) = request.split_once("\r\n\r\n")?;
        let head = head.to_ascii_lowercase();
        let length = head.split_once("content-length:");
        let length = length.map_or(0, |(_, rest)| {
            let line = rest.lines().next().unwrap_or_default();
            line.trim().parse().unwrap()
        });
        (body.len() >= length).then_some(())
    };
    while whole(&request).is_none() {
        match stream.read(&mut part) {
            Ok(n) if n > 0 => request.push_str(&String::from_utf8_lossy(&part[..n])),
            _ => return,
        }
    }
    let body = if request.contains("POST /games/lookup") {
        let asked = request.to_ascii_uppercase();
        LOOKUPS.lock().unwrap().push(asked.clone());
        if asked.contains("SLOW") {
            std::thread::sleep(std::time::Duration::from_secs(20));
        }
        match asked.contains("KNOWN") {
            true => {
                r#"[{"game":"known","name":"Known Game","version_id":7,
                     "version_label":"1.0","hash_matches":1,"name_matches":0}]"#
            }
            false if asked.contains("TOUCH") => {
                r#"[{"game":"touch","name":"Touch Game","version_id":8,
                     "version_label":"1.0","hash_matches":1,"name_matches":0}]"#
            }
            false if asked.contains("BOTH") => {
                r#"[{"game":"both","name":"Both Game","version_id":9,
                     "version_label":"1.0","hash_matches":1,"name_matches":0}]"#
            }
            false => "[]",
        }
    } else if request.contains("/games/touch/") {
        r#"{"source":{"kind":"none"},"settings":[],
            "touch":{"direct_touch":"on","touch_hold":"right","later":1}}"#
    } else if request.contains("/games/both/") {
        r#"{"source":{"kind":"consensus","reports":3},
            "settings":[{"section":"emulator","key":"cpu","value":"386"}],
            "touch":{"direct_touch":"on"}}"#
    } else {
        r#"{"source":{"kind":"consensus","reports":3},
            "settings":[{"section":"emulator","key":"cpu","value":"386"}],
            "gamepad":["x=space Jump"]}"#
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close",
        body.len()
    );
    let _ = stream.write_all(format!("{head}\r\n\r\n{body}").as_bytes());
}

/// How often it was asked about the program `name`.
fn lookups(name: &str) -> usize {
    let all = LOOKUPS.lock().unwrap();
    all.iter().filter(|request| request.contains(name)).count()
}

// ----------------------------------------------------------------------
// The frontend
// ----------------------------------------------------------------------

#[derive(Default)]
struct Frontend {
    system: CString,
    save: CString,
    variables: HashMap<String, CString>,
    keyboard: Option<retro_keyboard_event_t>,
    messages: Vec<String>,
    /// The first port's buttons, and the left mouse button.
    buttons: u16,
    clicks: bool,
    /// The right mouse button, and how far the mouse has moved since the
    /// core last asked: some frontends' drivers forget it then.
    right_click: bool,
    motion: i16,
    /// The gamepad's right stick, to the right.
    stick: i16,
    /// A finger is on the middle of the picture.
    finger: bool,
    hw_render_requests: usize,
    /// An option changed since the core last asked.
    options_changed: bool,
    /// What the state being saved is for (GET_SAVESTATE_CONTEXT).
    state_context: i32,
}

thread_local! {
    static FRONTEND: RefCell<Frontend> = RefCell::new(Frontend::default());
}

fn with<R>(f: impl FnOnce(&mut Frontend) -> R) -> R {
    FRONTEND.with(|fe| f(&mut fe.borrow_mut()))
}

unsafe extern "C" fn environment(cmd: u32, data: *mut c_void) -> bool {
    unsafe {
        match cmd {
            RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY => {
                *(data as *mut *const c_char) = with(|fe| fe.system.as_ptr());
            }
            RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY => {
                *(data as *mut *const c_char) = with(|fe| fe.save.as_ptr());
            }
            RETRO_ENVIRONMENT_GET_VARIABLE => {
                let var = &mut *(data as *mut retro_variable);
                let key = CStr::from_ptr(var.key).to_string_lossy().into_owned();
                let value = with(|fe| fe.variables.get(&key).map(|v| v.as_ptr()));
                var.value = value.unwrap_or(ptr::null());
                return value.is_some();
            }
            RETRO_ENVIRONMENT_SET_VARIABLE => {
                let var = &*(data as *const retro_variable);
                let key = CStr::from_ptr(var.key).to_string_lossy().into_owned();
                set_option(&key, &CStr::from_ptr(var.value).to_string_lossy());
            }
            RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE => {
                *(data as *mut bool) = with(|fe| std::mem::take(&mut fe.options_changed));
            }
            RETRO_ENVIRONMENT_GET_SAVESTATE_CONTEXT => {
                *(data as *mut i32) = with(|fe| fe.state_context);
            }
            RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION => *(data as *mut u32) = 2,
            RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK => {
                let cb = &*(data as *const retro_keyboard_callback);
                with(|fe| fe.keyboard = cb.callback);
            }
            RETRO_ENVIRONMENT_GET_MESSAGE_INTERFACE_VERSION => *(data as *mut u32) = 1,
            RETRO_ENVIRONMENT_SET_MESSAGE_EXT => {
                let msg = &*(data as *const retro_message_ext);
                let text = CStr::from_ptr(msg.msg).to_string_lossy().into_owned();
                with(|fe| fe.messages.push(text));
            }
            RETRO_ENVIRONMENT_SET_HW_RENDER => {
                with(|fe| fe.hw_render_requests += 1);
                return false;
            }
            RETRO_ENVIRONMENT_SET_PIXEL_FORMAT => {}
            _ => return false,
        }
    }
    true
}

unsafe extern "C" fn video(_data: *const c_void, _width: u32, _height: u32, _pitch: usize) {}

unsafe extern "C" fn audio_sample(_left: i16, _right: i16) {}

unsafe extern "C" fn audio_batch(_data: *const i16, frames: usize) -> usize {
    frames
}

unsafe extern "C" fn input_poll() {}

unsafe extern "C" fn input_state(port: u32, device: u32, index: u32, id: u32) -> i16 {
    let pad = port == 0 && device == RETRO_DEVICE_JOYPAD && id < 16;
    let click = port == 0 && device == RETRO_DEVICE_MOUSE && id == RETRO_DEVICE_ID_MOUSE_LEFT;
    if port == 0 && device == RETRO_DEVICE_MOUSE {
        match id {
            RETRO_DEVICE_ID_MOUSE_X => return with(|fe| std::mem::take(&mut fe.motion)),
            RETRO_DEVICE_ID_MOUSE_RIGHT => return with(|fe| fe.right_click) as i16,
            _ => {}
        }
    }
    let right = (RETRO_DEVICE_INDEX_ANALOG_RIGHT, RETRO_DEVICE_ID_ANALOG_X);
    if port == 0 && device == RETRO_DEVICE_ANALOG && (index, id) == right {
        return with(|fe| fe.stick);
    }
    // On Linux, RetroArch gives a right click as two fingers.
    let down = [
        RETRO_DEVICE_ID_POINTER_PRESSED,
        RETRO_DEVICE_ID_POINTER_COUNT,
    ];
    if port == 0 && device == RETRO_DEVICE_POINTER && down.contains(&id) {
        return with(|fe| fe.right_click || index == 0 && fe.finger) as i16;
    }
    (pad && with(|fe| fe.buttons >> id & 1 != 0) || click && with(|fe| fe.clicks)) as i16
}

/// The player, or the core, sets the core option `key`.
fn set_option(key: &str, value: &str) {
    with(|fe| {
        let value = CString::new(value).unwrap();
        fe.variables.insert(key.to_string(), value);
        fe.options_changed = true;
    });
}

/// A folder for a test, with a program `name` that runs for ever: its
/// bytes differ from every other's, as the core keeps answers by them.
fn scratch(name: &str) -> (PathBuf, PathBuf) {
    almanac();
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-almanac");
    let dir = target.join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("game")).unwrap();
    let file = dir.join("game").join(format!("{name}.COM"));
    fs::write(&file, [&[0xEB, 0xFE], name.as_bytes()].concat()).unwrap();
    (dir, file)
}

/// Load `content` in a frontend with its folders in `dir`, whose player has
/// a rust-dos.conf with the `[emulator]` lines `conf`.
fn load(dir: &Path, content: &Path, conf: Option<&str>) {
    let system = dir.join("system");
    fs::create_dir_all(system.join("rust-dos")).unwrap();
    if let Some(lines) = conf {
        fs::write(own_conf(dir), format!("[emulator]\n{lines}\n")).unwrap();
    }
    with(|fe| {
        let c = |path: PathBuf| CString::new(path.to_string_lossy().as_bytes()).unwrap();
        fe.system = c(system);
        fe.save = c(dir.join("saves"));
        fe.messages.clear();
        for (key, value) in [("rust_dos_cycles", "3000"), ("rust_dos_core", "normal")] {
            fe.variables
                .insert(key.into(), CString::new(value).unwrap());
        }
    });
    retro_set_environment(environment);
    retro_set_video_refresh(video);
    retro_set_audio_sample(audio_sample);
    retro_set_audio_sample_batch(audio_batch);
    retro_set_input_poll(input_poll);
    retro_set_input_state(input_state);
    retro_init();
    let path = CString::new(content.to_string_lossy().as_bytes()).unwrap();
    let info = retro_game_info {
        path: path.as_ptr(),
        data: ptr::null(),
        size: 0,
        meta: ptr::null(),
    };
    assert!(unsafe { retro_load_game(&info) });
}

fn own_conf(dir: &Path) -> PathBuf {
    dir.join("system/rust-dos/rust-dos.conf")
}

fn stop() {
    retro_unload_game();
    retro_deinit();
}

fn run(frames: usize) {
    for _ in 0..frames {
        retro_run();
    }
}

/// Press a button of the gamepad for a few frames.
fn press(id: u32) {
    with(|fe| fe.buttons = 1 << id);
    run(3);
    with(|fe| fe.buttons = 0);
    run(3);
}

/// The BIOS's timer ticks.
fn ticks() -> u32 {
    let ram = retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM) as *const u8;
    let at = unsafe { std::slice::from_raw_parts(ram.add(0x46C), 4) };
    u32::from_le_bytes(at.try_into().unwrap())
}

/// The machine's state, saved for `context`.
fn saved_state(context: i32) -> Vec<u8> {
    with(|fe| fe.state_context = context);
    let mut state = vec![0u8; retro_serialize_size()];
    assert!(unsafe { retro_serialize(state.as_mut_ptr().cast(), state.len()) });
    state
}

fn load_state(state: &[u8]) {
    assert!(unsafe { retro_unserialize(state.as_ptr().cast(), state.len()) });
}

/// Whether emulated time goes on.
fn runs() -> bool {
    let before = ticks();
    run(30);
    ticks() != before
}

/// Run frames, as the frontend would paint them, until `done`.
fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..1000 {
        if done() {
            return;
        }
        run(1);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("not within 10 s: {what}");
}

fn told(text: &str) -> bool {
    with(|fe| fe.messages.iter().any(|m| m.contains(text)))
}

const UP: u32 = RETRO_DEVICE_ID_JOYPAD_UP;
const DOWN: u32 = RETRO_DEVICE_ID_JOYPAD_DOWN;
const YES: u32 = RETRO_DEVICE_ID_JOYPAD_A;
const BACK: u32 = RETRO_DEVICE_ID_JOYPAD_B;

/// Go on from the question whether games may be looked up: its line is
/// selected first, then "Go on".
fn agree() {
    press(DOWN);
    press(YES);
}

/// Wait until the almanac's answer has shown as a question, which has no
/// message: the machine still stands still a while after the answer.
fn question_shows(name: &str) {
    // How many lookups of each program had their question before.
    static ANSWERED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let before = {
        let mut answered = ANSWERED.lock().unwrap();
        answered.push(name.to_string());
        answered.iter().filter(|n| *n == name).count() - 1
    };
    wait_for("the lookup", || lookups(name) > before);
    for _ in 0..50 {
        run(1);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!runs(), "the game waits for the player");
}

// ----------------------------------------------------------------------
// The tests
// ----------------------------------------------------------------------

/// The first game asks whether games may be looked up, and nothing is sent
/// before the player agrees. A yes is kept, and the settings the player
/// takes come back with the next start, which sends nothing.
#[test]
fn a_program_gets_the_almanac_s_settings_after_two_questions() {
    let (dir, file) = scratch("KNOWN1");
    load(&dir, &file, None);
    run(30);
    assert!(!runs(), "it waits for the player");
    assert_eq!(lookups("KNOWN1"), 0);
    agree();
    assert!(told("Looking up settings"));
    question_shows("KNOWN1");
    press(YES);
    assert!(runs(), "it plays");
    assert!(told("With Known Game's settings"));
    stop();
    let asked = fs::read_to_string(dir.join("saves/rust-dos/asked")).unwrap();
    assert!(asked.contains("almanac_auto_lookup=ask"), "{asked}");
    let kept = fs::read_to_string(dir.join("saves/rust-dos/almanac-answers")).unwrap();
    assert!(kept.contains("emulator.cpu=386"), "{kept}");
    assert!(kept.contains("gamepad.x=space Jump"), "{kept}");
    load(&dir, &file, None);
    assert!(runs());
    assert!(told("With Known Game's settings"));
    assert_eq!(lookups("KNOWN1"), 1);
    stop();
}

/// What the almanac says of a finger on a touchscreen counts once the
/// player has said yes, in the starts after that too, and never over the
/// player's own core option.
#[test]
fn a_program_is_played_by_touch_as_the_almanac_says() {
    let (dir, file) = scratch("TOUCH1");
    // It keeps the mouse driver's buttons at 4F0h while one is down.
    #[rustfmt::skip]
    let reader = [
        0x31, 0xC0,             // xor ax, ax
        0x8E, 0xD8,             // mov ds, ax
        0xCD, 0x33,             // int 33h
        0xB8, 0x03, 0x00,       // read: mov ax, 3
        0xCD, 0x33,             // int 33h
        0x08, 0x1E, 0xF0, 0x04, // or [04F0h], bl
        0xEB, 0xF5,             // jmp read
    ];
    fs::write(&file, reader).unwrap();
    let tapped = |frames| {
        run(180);
        with(|fe| fe.finger = true);
        run(frames);
        with(|fe| fe.finger = false);
        run(20);
        let ram = retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM) as *const u8;
        // SAFETY: the machine's memory is a megabyte and more.
        unsafe { *ram.add(0x4F0) }
    };
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    question_shows("TOUCH1");
    press(YES);
    assert_eq!(tapped(3), 1);
    stop();
    let kept = fs::read_to_string(dir.join("saves/rust-dos/almanac-answers")).unwrap();
    for line in ["touch.direct_touch=on", "touch.touch_hold=right"] {
        assert!(kept.lines().any(|l| l == line), "{line} in {kept}");
    }
    // A tap and a long press, the left button and the right one.
    for (option, frames, buttons) in [("auto", 3, 1), ("auto", 45, 2), ("off", 3, 0)] {
        set_option("rust_dos_direct_touch", option);
        load(&dir, &file, None);
        assert_eq!(tapped(frames), buttons, "{option}, {frames} frames");
        stop();
    }
    assert_eq!(lookups("TOUCH1"), 1);
}

/// A program plays with what the player took before while the almanac is
/// asked about touch settings that didn't count then, and without them if
/// the player wants none now.
#[test]
fn touch_settings_that_waited_dont_cost_the_others() {
    let (dir, file) = scratch("BOTH1");
    set_option("rust_dos_direct_touch", "off");
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    question_shows("BOTH1");
    press(YES);
    assert!(runs());
    stop();
    let kept = || fs::read_to_string(dir.join("saves/rust-dos/almanac-answers")).unwrap();
    for line in ["emulator.cpu=386", "touch_later.direct_touch=on"] {
        assert!(kept().lines().any(|l| l == line), "{line} in {}", kept());
    }
    let again = |answer, taken: bool| {
        set_option("rust_dos_direct_touch", "auto");
        load(&dir, &file, None);
        question_shows("BOTH1");
        press(answer);
        assert!(runs());
        assert!(told("With Both Game's settings"));
        stop();
        assert!(kept().contains("emulator.cpu=386"));
        assert_eq!(kept().contains("touch.direct_touch=on"), taken);
        assert_eq!(kept().contains("touch_later."), !taken);
    };
    again(BACK, false);
    // "Not now" is for the session.
    std::thread::scope(|s| s.spawn(|| again(YES, true)).join().unwrap());
    assert_eq!(lookups("BOTH1"), 3);
}

/// "Never for this game" to the touch settings is no word against those
/// that the player took before.
#[test]
fn never_keeps_the_settings_taken_before() {
    let (dir, file) = scratch("BOTH2");
    set_option("rust_dos_direct_touch", "off");
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    question_shows("BOTH2");
    press(YES);
    stop();
    set_option("rust_dos_direct_touch", "auto");
    load(&dir, &file, None);
    question_shows("BOTH2");
    press(DOWN);
    press(DOWN);
    press(YES);
    assert!(runs());
    stop();
    let kept = fs::read_to_string(dir.join("saves/rust-dos/almanac-answers")).unwrap();
    assert!(kept.contains("ask=never"), "{kept}");
    // The frontend was started again.
    std::thread::spawn(move || {
        load(&dir, &file, None);
        assert!(runs());
        assert!(told("With Both Game's settings"));
        stop();
    })
    .join()
    .unwrap();
    assert_eq!(lookups("BOTH2"), 2);
}

/// Load the profile of a game `name` that is tapped, and start it. It is a
/// program that keeps what the mouse driver says (`mouse_seen`).
fn play_a_tapped_game(name: &str) {
    let (dir, file) = scratch(name);
    // It keeps the mouse driver's buttons at 4F0h while one is down, and
    // where the pointer is at 4F2h.
    #[rustfmt::skip]
    let reader = [
        0x31, 0xC0,             // xor ax, ax
        0x8E, 0xD8,             // mov ds, ax
        0xCD, 0x33,             // int 33h
        0xB8, 0x03, 0x00,       // read: mov ax, 3
        0xCD, 0x33,             // int 33h
        0x08, 0x1E, 0xF0, 0x04, // or [04F0h], bl
        0x89, 0x0E, 0xF2, 0x04, // mov [04F2h], cx
        0xEB, 0xF1,             // jmp read
    ];
    fs::write(&file, reader).unwrap();
    let profile = dir.join("game/Mouse.conf");
    let text = format!(
        "[game]\nname=Mouse\n\n[touch]\ndirect_touch=on\n\n[drives]\nC=\".\"\n\n\
         [autoexec]\nC:\n{name}\n"
    );
    fs::write(&profile, text).unwrap();
    load(&dir, &profile, Some("almanac_auto_lookup=off"));
    run(180);
}

/// The mouse's buttons that the game has seen, and where its pointer is.
fn mouse_seen() -> (u8, u16) {
    let ram = retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM) as *const u8;
    // SAFETY: the machine's memory is a megabyte and more.
    let at = |i: usize| unsafe { *ram.add(0x4F0 + i) };
    (at(0), u16::from_le_bytes([at(2), at(3)]))
}

/// A tap in the middle of the picture.
fn tap() {
    with(|fe| fe.finger = true);
    run(3);
    with(|fe| fe.finger = false);
    run(20);
}

/// The right stick that the player made the mouse switches as it is pushed.
/// One that a thumb rests on takes no tap away.
#[test]
fn a_stick_that_rests_off_centre_takes_no_tap() {
    set_option("rust_dos_analog_mouse", "true");
    play_a_tapped_game("STICK1");
    with(|fe| fe.stick = 6553);
    run(30);
    tap();
    assert_eq!(mouse_seen().0, 1);
    stop();
}

/// A computer with a touchscreen has a mouse too. It plays a game that is
/// tapped by its profile, with either button, until a finger comes down.
#[test]
fn a_mouse_plays_a_game_that_is_tapped() {
    let moves = || {
        for _ in 0..10 {
            with(|fe| fe.motion = 10);
            run(1);
        }
        run(10);
    };
    play_a_tapped_game("MOUSE1");
    let (_, start) = mouse_seen();
    moves();
    let (buttons, moved) = mouse_seen();
    assert!(buttons == 0 && moved > start, "{start} {moved}");
    with(|fe| fe.right_click = true);
    run(5);
    with(|fe| fe.right_click = false);
    run(5);
    assert_eq!(mouse_seen(), (2, moved), "where the mouse is");
    moves();
    let (_, further) = mouse_seen();
    assert!(further > moved, "{moved} {further}");
    tap();
    let (buttons, tapped) = mouse_seen();
    assert_eq!(buttons, 3);
    assert!(tapped < further, "in the middle: {tapped} {further}");
    stop();
}

/// Esc's button asks another time, and nothing goes out until then. A no
/// goes into the player's own configuration file, and isn't asked again.
#[test]
fn without_a_yes_nothing_is_sent() {
    let (dir, file) = scratch("KNOWN2");
    load(&dir, &file, Some("scale=2"));
    run(30);
    press(BACK);
    assert!(runs(), "later");
    stop();
    load(&dir, &file, None);
    assert!(runs(), "not in this session");
    stop();
    // The frontend was started again.
    std::thread::spawn(move || {
        load(&dir, &file, None);
        run(30);
        assert!(!runs());
        // The line off, then on.
        press(YES);
        press(DOWN);
        press(YES);
        assert!(runs(), "no");
        stop();
        let conf = fs::read_to_string(own_conf(&dir)).unwrap();
        assert!(conf.contains("almanac_auto_lookup=off"), "{conf}");
        load(&dir, &file, None);
        assert!(runs());
        assert_eq!(
            with(|fe| fe.hw_render_requests),
            3,
            "for the one that asked"
        );
        stop();
    })
    .join()
    .unwrap();
    assert_eq!(lookups("KNOWN2"), 0);
}

/// A game's profile gets the settings and the mapping, and plays with them.
/// Its commands don't say which program is the game: the first start finds
/// out, and the next one looks that up.
#[test]
fn a_profile_gets_the_almanac_s_settings() {
    let (dir, _) = scratch("KNOWN3");
    let profile = dir.join("game/Known.conf");
    let text = "[game]\nname=Known\n\n[drives]\nC=\".\"\n\n[autoexec]\nC:\nKNOWN3\n";
    fs::write(&profile, text).unwrap();
    load(&dir, &profile, Some("almanac_auto_lookup=ask"));
    run(120);
    assert!(runs());
    stop();
    assert_eq!(lookups("KNOWN3"), 0);
    load(&dir, &profile, None);
    question_shows("KNOWN3");
    press(YES);
    assert!(runs());
    stop();
    let kept = fs::read_to_string(&profile).unwrap();
    for line in ["cpu=386", "entry=known", "gamepad.x=space Jump"] {
        assert!(kept.lines().any(|l| l == line), "{line} in {kept}");
    }
    load(&dir, &profile, None);
    assert!(runs());
    assert_eq!(lookups("KNOWN3"), 1);
    stop();
}

/// A game whose changes go to its saves folder, as those of every package
/// do, starts again with the settings, and after a reset: one machine at a
/// time holds the folder.
#[test]
fn a_game_with_saves_starts_with_the_settings() {
    let (dir, _) = scratch("KNOWN7");
    let profile = dir.join("game/Saves.conf");
    let text = "[game]\nname=Saves\noverlay=true\n\n[drives]\nC=\".\"\n\n\
                [launch]\ngame=C:\\KNOWN7.COM\n\n[autoexec]\nC:\nKNOWN7\n";
    fs::write(&profile, text).unwrap();
    load(&dir, &profile, Some("almanac_auto_lookup=ask"));
    question_shows("KNOWN7");
    press(YES);
    assert!(runs());
    assert!(dir.join("saves/rust-dos/saves").is_dir());
    assert!(!told("played already"), "after the question");
    retro_reset();
    assert!(runs());
    assert!(!told("played already"), "after a reset");
    stop();
}

/// Two games' profiles can have the same name in different folders: "Not
/// now" for one says nothing of the other.
#[test]
fn not_now_is_for_one_game() {
    let starts = |name: &str| {
        let (dir, _) = scratch(name);
        let profile = dir.join("game/Game.conf");
        let text = format!(
            "[game]\nname=Game\n\n[drives]\nC=\".\"\n\n\
             [launch]\ngame=C:\\{name}.COM\n\n[autoexec]\nC:\n{name}\n"
        );
        fs::write(&profile, text).unwrap();
        load(&dir, &profile, Some("almanac_auto_lookup=ask"));
        question_shows(name);
        press(BACK);
        assert!(runs());
        stop();
    };
    starts("KNOWN8");
    starts("KNOWN9");
}

/// "Turn off automatic almanac lookup" holds where the player had switched
/// it on with the core option, which goes before rust-dos.conf.
#[test]
fn lookups_are_turned_off_in_the_core_option_too() {
    let (dir, file) = scratch("KNOWNA");
    set_option("rust_dos_almanac_auto_lookup", "ask");
    load(&dir, &file, Some("scale=2"));
    question_shows("KNOWNA");
    for _ in 0..3 {
        press(DOWN);
    }
    press(YES);
    assert!(runs());
    stop();
    let option = with(|fe| fe.variables["rust_dos_almanac_auto_lookup"].clone());
    assert_eq!(option.as_c_str(), c"off");
    load(&dir, &file, None);
    assert!(runs());
    assert_eq!(lookups("KNOWNA"), 1);
    stop();
}

/// The core option that turns lookups off ends the question whether they
/// are allowed.
#[test]
fn the_core_option_ends_the_question() {
    let (dir, file) = scratch("KNOWNB");
    load(&dir, &file, None);
    run(30);
    assert!(!runs());
    set_option("rust_dos_almanac_auto_lookup", "off");
    assert!(runs());
    agree();
    assert_eq!(lookups("KNOWNB"), 0);
    stop();
}

/// "Never for this game" is kept, and "Not now" holds for the session.
#[test]
fn the_player_turns_the_settings_down() {
    let (dir, file) = scratch("KNOWN4");
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    question_shows("KNOWN4");
    press(BACK);
    assert!(runs(), "not now");
    stop();
    load(&dir, &file, None);
    assert!(runs());
    stop();
    std::thread::spawn(move || {
        load(&dir, &file, None);
        question_shows("KNOWN4");
        press(DOWN);
        press(DOWN);
        press(YES);
        assert!(runs(), "never");
        stop();
        load(&dir, &file, None);
        assert!(runs());
        stop();
        let kept = fs::read_to_string(dir.join("saves/rust-dos/almanac-answers")).unwrap();
        assert!(kept.contains("ask=never"), "{kept}");
    })
    .join()
    .unwrap();
    assert_eq!(lookups("KNOWN4"), 2);
}

/// A program that the almanac doesn't know plays at once, and isn't looked
/// up at its next start.
#[test]
fn an_unknown_program_plays() {
    let (dir, file) = scratch("OTHER");
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    wait_for("the game", runs);
    stop();
    load(&dir, &file, None);
    assert!(runs());
    assert_eq!(lookups("OTHER"), 1);
    stop();
}

/// A button ends the wait for an almanac that doesn't answer, but not one
/// that was held since the frontend's menu.
#[test]
fn a_button_ends_the_wait() {
    let (dir, file) = scratch("SLOW1");
    with(|fe| fe.buttons = 1 << YES);
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    let since = std::time::Instant::now();
    run(5);
    assert!(told("any button skips"));
    assert!(!runs());
    with(|fe| fe.buttons = 0);
    run(2);
    press(UP);
    assert!(runs());
    let waited = since.elapsed();
    assert!(waited < std::time::Duration::from_secs(3), "{waited:?}");
    stop();
}

/// So does a click.
#[test]
fn a_click_ends_the_wait() {
    let (dir, file) = scratch("SLOW3");
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    run(5);
    assert!(!runs());
    with(|fe| fe.clicks = true);
    run(2);
    with(|fe| fe.clicks = false);
    assert!(runs());
    stop();
}

/// Without an answer the game starts after three seconds, and the next one
/// doesn't wait again.
#[test]
fn a_slow_almanac_holds_one_start_for_three_seconds() {
    let (dir, file) = scratch("SLOW2");
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    wait_for("the game", runs);
    stop();
    load(&dir, &file, None);
    assert!(runs());
    assert_eq!(lookups("SLOW2"), 1);
    stop();
}

/// A state brings a game that runs: what waited is over.
#[test]
fn a_loaded_state_ends_the_wait() {
    let (dir, file) = scratch("KNOWN5");
    load(&dir, &file, None);
    run(5);
    let state = saved_state(RETRO_SAVESTATE_CONTEXT_NORMAL);
    assert!(!runs());
    load_state(&state);
    assert!(runs());
    assert_eq!(lookups("KNOWN5"), 0);
    stop();
}

/// Run-ahead with a second instance shows that one's picture and saves the
/// first one's state for it: the player can't see the first one's question.
/// The second one gets the state before its first frame, and sends nothing.
#[test]
fn run_ahead_s_second_instance_ends_the_wait() {
    let (dir, file) = scratch("KNOWNC");
    load(&dir, &file, None);
    run(1);
    assert!(!runs());
    let state = saved_state(RETRO_SAVESTATE_CONTEXT_RUNAHEAD_SAME_BINARY);
    assert!(runs());
    stop();
    load(&dir, &file, Some("almanac_auto_lookup=ask"));
    load_state(&state);
    assert!(runs());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(lookups("KNOWNC"), 0);
    stop();
}

/// Preemptive frames save a state before each frame, and put the machine
/// back to one at each button pressed: no answer would get through.
#[test]
fn preemptive_frames_end_the_wait() {
    let (dir, file) = scratch("KNOWND");
    load(&dir, &file, None);
    run(1);
    assert!(!runs());
    saved_state(RETRO_SAVESTATE_CONTEXT_RUNAHEAD_SAME_INSTANCE);
    assert!(runs());
    assert_eq!(lookups("KNOWND"), 0);
    stop();
}

/// Games that somebody else set up are left alone: one with settings that
/// were validated, and one sold with a Rust-DOS of its own, with either
/// line. A validated one is asked about again once its settings changed.
#[test]
fn a_validated_or_a_sold_game_is_not_asked_about() {
    let (dir, file) = scratch("KNOWN6");
    let conf = dir.join("game/rust-dos.conf");
    for line in ["version_check=never", "almanac_auto_lookup=never"] {
        fs::write(&conf, format!("[emulator]\n{line}\n")).unwrap();
        load(&dir, &file, Some("almanac_auto_lookup=ask"));
        assert!(runs(), "{line}");
        stop();
    }
    fs::write(&conf, "[emulator]\nmemsize=16\n").unwrap();
    rust_dos::known_good::record(&conf).unwrap();
    load(&dir, &file, None);
    assert!(runs(), "validated");
    stop();
    assert_eq!(lookups("KNOWN6"), 0);
    fs::write(&conf, "[emulator]\nmemsize=32\n").unwrap();
    load(&dir, &file, None);
    question_shows("KNOWN6");
    stop();
}
