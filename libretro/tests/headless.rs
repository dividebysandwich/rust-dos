//! The core as a frontend runs it: loaded with content (or none), run
//! frame by frame, typed at, saved and loaded, with its disks changed and
//! its memory map read. A frontend of stubs keeps what the core hands it.
//! Each test runs on a thread of its own, which the core's state is per.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;

use rust_dos_libretro::ffi::*;
use rust_dos_libretro::*;

#[derive(Default)]
struct Frontend {
    system: CString,
    save: CString,
    /// The folder its file browser starts in, if it has one.
    roms: Option<CString>,
    /// The core options, and a value handed out, kept alive.
    variables: HashMap<String, CString>,
    options_changed: bool,
    keyboard: Option<retro_keyboard_event_t>,
    disks: Option<&'static retro_disk_control_ext_callback>,
    /// The memory map: each region's start, length and pointer.
    memory_map: Vec<(usize, usize, *const u8)>,
    shutdown: bool,
    messages: Vec<String>,
    geometry: Option<retro_game_geometry>,
    /// The last picture, and the sound frames handed over.
    width: u32,
    height: u32,
    pixels: Vec<u32>,
    /// The frames that said the picture is still the last one, and
    /// whether the frontend throws the pictures away now, as run-ahead
    /// does.
    dupes: usize,
    hidden: bool,
    /// Whether it lacks the call that says so (GET_AUDIO_VIDEO_ENABLE).
    never_says_hidden: bool,
    /// Whether it drops what it gets without a word, as RetroArch's
    /// threaded video does while it draws, and how often it was asked
    /// whether it takes `dupes`.
    busy: bool,
    dupes_asked: usize,
    audio_frames: usize,
    input: HashMap<(u32, u32, u32, u32), i16>,
    /// The folder `test://` paths are in, for a frontend with a VFS, and
    /// the calls made to it.
    vfs_root: Option<PathBuf>,
    vfs_calls: usize,
    /// The hardware rendering contexts asked for, none of which it has.
    hw_render_requests: Vec<u32>,
    /// The core's callback for the sound buffer's level.
    sound_status: Option<retro_audio_buffer_status_callback_t>,
    /// What it asks for a state for.
    state_context: i32,
    /// How much longer the core works in each frame: it counts the time
    /// that it asks for the input in.
    work: std::time::Duration,
    /// The context of the video driver it has, and whether it can switch to
    /// another for the core, where it answers GET_PREFERRED_HW_RENDER.
    preferred_hw_render: Option<(u32, bool)>,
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
            RETRO_ENVIRONMENT_GET_CAN_DUPE => {
                with(|fe| fe.dupes_asked += 1);
                *(data as *mut bool) = true;
                true
            }
            RETRO_ENVIRONMENT_GET_AUDIO_VIDEO_ENABLE => {
                if with(|fe| fe.never_says_hidden) {
                    return false;
                }
                *(data as *mut i32) = if with(|fe| fe.hidden) { 2 } else { 3 };
                true
            }
            RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY => {
                *(data as *mut *const c_char) = with(|fe| fe.system.as_ptr());
                true
            }
            RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY => {
                *(data as *mut *const c_char) = with(|fe| fe.save.as_ptr());
                true
            }
            RETRO_ENVIRONMENT_GET_FILE_BROWSER_START_DIRECTORY => {
                let roms = with(|fe| fe.roms.as_ref().map(|dir| dir.as_ptr()));
                *(data as *mut *const c_char) = roms.unwrap_or(ptr::null());
                true
            }
            RETRO_ENVIRONMENT_GET_VARIABLE => {
                let var = &mut *(data as *mut retro_variable);
                let key = CStr::from_ptr(var.key).to_string_lossy().into_owned();
                match with(|fe| fe.variables.get(&key).map(|v| v.as_ptr())) {
                    Some(value) => {
                        var.value = value;
                        true
                    }
                    None => false,
                }
            }
            RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE => {
                *(data as *mut bool) = with(|fe| std::mem::take(&mut fe.options_changed));
                true
            }
            RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION => {
                *(data as *mut u32) = 2;
                true
            }
            RETRO_ENVIRONMENT_SET_KEYBOARD_CALLBACK => {
                let cb = &*(data as *const retro_keyboard_callback);
                with(|fe| fe.keyboard = cb.callback);
                true
            }
            RETRO_ENVIRONMENT_GET_DISK_CONTROL_INTERFACE_VERSION => {
                *(data as *mut u32) = 1;
                true
            }
            RETRO_ENVIRONMENT_SET_DISK_CONTROL_EXT_INTERFACE => {
                let disks = &*(data as *const retro_disk_control_ext_callback);
                with(|fe| fe.disks = Some(disks));
                true
            }
            RETRO_ENVIRONMENT_SET_MEMORY_MAPS => {
                let map = &*(data as *const retro_memory_map);
                let descriptors = std::slice::from_raw_parts(map.descriptors, map.num_descriptors as usize);
                let regions = descriptors.iter().map(|d| (d.start, d.len, (d.ptr as *const u8).add(d.offset))).collect();
                with(|fe| fe.memory_map = regions);
                true
            }
            RETRO_ENVIRONMENT_SET_GEOMETRY => {
                let geometry = *(data as *const retro_game_geometry);
                with(|fe| fe.geometry = Some(geometry));
                true
            }
            RETRO_ENVIRONMENT_SHUTDOWN => {
                with(|fe| fe.shutdown = true);
                true
            }
            RETRO_ENVIRONMENT_GET_MESSAGE_INTERFACE_VERSION => {
                *(data as *mut u32) = 1;
                true
            }
            RETRO_ENVIRONMENT_SET_MESSAGE_EXT => {
                let msg = &*(data as *const retro_message_ext);
                let text = CStr::from_ptr(msg.msg).to_string_lossy().into_owned();
                with(|fe| fe.messages.push(text));
                true
            }
            RETRO_ENVIRONMENT_GET_VFS_INTERFACE => {
                let info = &mut *(data as *mut retro_vfs_interface_info);
                if with(|fe| fe.vfs_root.is_none()) || info.required_interface_version > 3 {
                    return false;
                }
                info.iface = &raw const vfs::INTERFACE as *mut retro_vfs_interface;
                true
            }
            RETRO_ENVIRONMENT_SET_AUDIO_BUFFER_STATUS_CALLBACK => {
                let status = &*(data as *const retro_audio_buffer_status_callback);
                with(|fe| fe.sound_status = status.callback);
                true
            }
            RETRO_ENVIRONMENT_GET_SAVESTATE_CONTEXT => {
                *(data as *mut i32) = with(|fe| fe.state_context);
                true
            }
            RETRO_ENVIRONMENT_SET_HW_RENDER => {
                let hw = &*(data as *const retro_hw_render_callback);
                with(|fe| fe.hw_render_requests.push(hw.context_type));
                false
            }
            RETRO_ENVIRONMENT_GET_PREFERRED_HW_RENDER => {
                let Some((own, switches)) = with(|fe| fe.preferred_hw_render) else {
                    return false;
                };
                *(data as *mut u32) = own;
                switches
            }
            RETRO_ENVIRONMENT_GET_LOG_INTERFACE => false,
            _ => true,
        }
    }
}

unsafe extern "C" fn video(data: *const c_void, width: u32, height: u32, pitch: usize) {
    if data.is_null() {
        with(|fe| {
            // RetroArch draws the last picture again at the size given here,
            // for its screenshots.
            assert_eq!((width, height, pitch), (fe.width, fe.height, fe.width as usize * 4));
            fe.dupes += 1;
        });
        return;
    }
    if with(|fe| fe.hidden || fe.busy) {
        return;
    }
    assert_eq!(pitch, width as usize * 4);
    let pixels = unsafe { std::slice::from_raw_parts(data as *const u32, (width * height) as usize) };
    with(|fe| {
        fe.width = width;
        fe.height = height;
        fe.pixels = pixels.to_vec();
    });
}

unsafe extern "C" fn audio_sample(_left: i16, _right: i16) {}

unsafe extern "C" fn audio_batch(_data: *const i16, frames: usize) -> usize {
    with(|fe| fe.audio_frames += frames);
    frames
}

unsafe extern "C" fn input_poll() {
    std::thread::sleep(with(|fe| fe.work));
}

unsafe extern "C" fn input_state(port: u32, device: u32, index: u32, id: u32) -> i16 {
    with(|fe| fe.input.get(&(port, device, index, id)).copied().unwrap_or(0))
}

/// A frontend's VFS over a folder: `test://a/b` is `<vfs_root>/a/b`. As
/// Android's SAF, it can't rename, and its seek answers 0.
mod vfs {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};

    pub static INTERFACE: retro_vfs_interface = retro_vfs_interface {
        get_path: Some(get_path),
        open: Some(open),
        close: Some(close),
        size: Some(size),
        tell: Some(tell),
        seek: Some(seek),
        read: Some(read),
        write: Some(write),
        flush: Some(flush),
        remove: Some(remove),
        rename: Some(rename),
        truncate: Some(truncate),
        stat: Some(stat),
        mkdir: Some(mkdir),
        opendir: Some(opendir),
        readdir: Some(readdir),
        dirent_get_name: Some(dirent_get_name),
        dirent_is_dir: Some(dirent_is_dir),
        closedir: Some(closedir),
    };

    struct Dir {
        entries: Vec<(CString, bool)>,
        /// The entry readdir is at, plus one.
        at: usize,
    }

    /// The host path of a `test://` path.
    unsafe fn host(path: *const c_char) -> PathBuf {
        let path = unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned();
        let rest = path.strip_prefix("test://").unwrap_or_else(|| panic!("{} isn't a test:// path", path));
        with(|fe| {
            fe.vfs_calls += 1;
            fe.vfs_root.clone().unwrap().join(rest)
        })
    }

    unsafe fn file<'a>(stream: *mut retro_vfs_file_handle) -> &'a mut fs::File {
        unsafe { &mut *(stream as *mut fs::File) }
    }

    unsafe extern "C" fn get_path(_stream: *mut retro_vfs_file_handle) -> *const c_char {
        ptr::null()
    }

    unsafe extern "C" fn open(path: *const c_char, mode: u32, _hints: u32) -> *mut retro_vfs_file_handle {
        let path = unsafe { host(path) };
        let mut options = fs::OpenOptions::new();
        match mode {
            RETRO_VFS_FILE_ACCESS_READ => options.read(true),
            RETRO_VFS_FILE_ACCESS_WRITE => options.write(true).create(true).truncate(true),
            m if m == RETRO_VFS_FILE_ACCESS_READ_WRITE | RETRO_VFS_FILE_ACCESS_UPDATE_EXISTING => options.read(true).write(true),
            RETRO_VFS_FILE_ACCESS_READ_WRITE => options.read(true).write(true).create(true).truncate(true),
            m => panic!("access {}", m),
        };
        match options.open(path) {
            Ok(file) => Box::into_raw(Box::new(file)) as *mut retro_vfs_file_handle,
            Err(_) => ptr::null_mut(),
        }
    }

    unsafe extern "C" fn close(stream: *mut retro_vfs_file_handle) -> i32 {
        drop(unsafe { Box::from_raw(stream as *mut fs::File) });
        0
    }

    unsafe extern "C" fn size(stream: *mut retro_vfs_file_handle) -> i64 {
        unsafe { file(stream) }.metadata().map_or(-1, |m| m.len() as i64)
    }

    unsafe extern "C" fn tell(stream: *mut retro_vfs_file_handle) -> i64 {
        unsafe { file(stream) }.stream_position().map_or(-1, |p| p as i64)
    }

    unsafe extern "C" fn seek(stream: *mut retro_vfs_file_handle, offset: i64, whence: i32) -> i64 {
        let to = match whence {
            RETRO_VFS_SEEK_POSITION_START => SeekFrom::Start(offset as u64),
            RETRO_VFS_SEEK_POSITION_CURRENT => SeekFrom::Current(offset),
            _ => SeekFrom::End(offset),
        };
        unsafe { file(stream) }.seek(to).map_or(-1, |_| 0)
    }

    unsafe extern "C" fn read(stream: *mut retro_vfs_file_handle, s: *mut c_void, len: u64) -> i64 {
        let buf = unsafe { std::slice::from_raw_parts_mut(s as *mut u8, len as usize) };
        unsafe { file(stream) }.read(buf).map_or(-1, |n| n as i64)
    }

    unsafe extern "C" fn write(stream: *mut retro_vfs_file_handle, s: *const c_void, len: u64) -> i64 {
        let buf = unsafe { std::slice::from_raw_parts(s as *const u8, len as usize) };
        unsafe { file(stream) }.write(buf).map_or(-1, |n| n as i64)
    }

    unsafe extern "C" fn flush(stream: *mut retro_vfs_file_handle) -> i32 {
        unsafe { file(stream) }.flush().map_or(-1, |_| 0)
    }

    unsafe extern "C" fn remove(path: *const c_char) -> i32 {
        let path = unsafe { host(path) };
        let done = if path.is_dir() { fs::remove_dir(path) } else { fs::remove_file(path) };
        done.map_or(-1, |_| 0)
    }

    unsafe extern "C" fn rename(_old: *const c_char, _new: *const c_char) -> i32 {
        -1
    }

    unsafe extern "C" fn truncate(stream: *mut retro_vfs_file_handle, length: i64) -> i64 {
        unsafe { file(stream) }.set_len(length as u64).map_or(-1, |_| 0)
    }

    unsafe extern "C" fn stat(path: *const c_char, size: *mut i32) -> i32 {
        let Ok(meta) = fs::metadata(unsafe { host(path) }) else { return 0 };
        if !size.is_null() {
            unsafe { *size = meta.len() as i32 };
        }
        RETRO_VFS_STAT_IS_VALID | if meta.is_dir() { RETRO_VFS_STAT_IS_DIRECTORY } else { 0 }
    }

    unsafe extern "C" fn mkdir(dir: *const c_char) -> i32 {
        let path = unsafe { host(dir) };
        if path.exists() {
            return -2;
        }
        fs::create_dir(path).map_or(-1, |_| 0)
    }

    unsafe extern "C" fn opendir(dir: *const c_char, _hidden: bool) -> *mut retro_vfs_dir_handle {
        let Ok(read) = fs::read_dir(unsafe { host(dir) }) else { return ptr::null_mut() };
        let entries = read
            .flatten()
            .map(|e| (CString::new(e.file_name().to_string_lossy().as_bytes()).unwrap(), e.path().is_dir()))
            .collect();
        Box::into_raw(Box::new(Dir { entries, at: 0 })) as *mut retro_vfs_dir_handle
    }

    unsafe fn dir<'a>(dirstream: *mut retro_vfs_dir_handle) -> &'a mut Dir {
        unsafe { &mut *(dirstream as *mut Dir) }
    }

    unsafe extern "C" fn readdir(dirstream: *mut retro_vfs_dir_handle) -> bool {
        let dir = unsafe { dir(dirstream) };
        dir.at += 1;
        dir.at <= dir.entries.len()
    }

    unsafe extern "C" fn dirent_get_name(dirstream: *mut retro_vfs_dir_handle) -> *const c_char {
        let dir = unsafe { dir(dirstream) };
        dir.entries[dir.at - 1].0.as_ptr()
    }

    unsafe extern "C" fn dirent_is_dir(dirstream: *mut retro_vfs_dir_handle) -> bool {
        let dir = unsafe { dir(dirstream) };
        dir.entries[dir.at - 1].1
    }

    unsafe extern "C" fn closedir(dirstream: *mut retro_vfs_dir_handle) -> i32 {
        drop(unsafe { Box::from_raw(dirstream as *mut Dir) });
        0
    }
}

/// A folder for a test, on disk (the build's target folder).
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-headless").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The core set up by the stub frontend, with the options `options`, but
/// no content yet.
fn start(dir: &Path, options: &[(&str, &str)]) {
    with(|fe| {
        fe.system = CString::new(dir.join("system").to_string_lossy().as_bytes()).unwrap();
        fe.save = CString::new(dir.join("saves").to_string_lossy().as_bytes()).unwrap();
        // A fixed speed and the interpreter, for runs that come out the
        // same every time.
        // Nothing is looked up in the almanac, or asked about it
        // (almanac.rs beside this).
        let fixed = [
            ("rust_dos_cycles", "3000"),
            ("rust_dos_core", "normal"),
            ("rust_dos_almanac_auto_lookup", "off"),
        ];
        for (key, value) in fixed.iter().chain(options) {
            fe.variables.insert(key.to_string(), CString::new(*value).unwrap());
        }
    });
    retro_set_environment(environment);
    retro_set_video_refresh(video);
    retro_set_audio_sample(audio_sample);
    retro_set_audio_sample_batch(audio_batch);
    retro_set_input_poll(input_poll);
    retro_set_input_state(input_state);
    retro_init();
}

/// Load `content` (None: none), as the frontend does.
fn load(content: Option<&Path>) -> bool {
    let path = content.map(|p| CString::new(p.to_string_lossy().as_bytes()).unwrap());
    let info = path.as_ref().map(|path| retro_game_info {
        path: path.as_ptr(),
        data: ptr::null(),
        size: 0,
        meta: ptr::null(),
    });
    unsafe { retro_load_game(info.as_ref().map_or(ptr::null(), |i| i as *const _)) }
}

fn run(frames: usize) {
    for _ in 0..frames {
        retro_run();
    }
}

fn stop() {
    retro_unload_game();
    retro_deinit();
}

/// A program in mode 13h that fills one more of its 200 rows with colour
/// 15 for each key.
const ROW_A_KEY: &[u8] = &[
    0xB8, 0x13, 0x00, 0xCD, 0x10, 0xB8, 0x00, 0xA0, 0x8E, 0xC0, 0x31, 0xFF, // mode, ES:DI
    0x30, 0xE4, 0xCD, 0x16, 0xB0, 0x0F, 0xB9, 0x40, 0x01, 0xF3, 0xAA, 0xEB, 0xF3,
];

/// The rows of the frontend's 640x400 picture that are white from side to
/// side: the first ones.
fn white_rows() -> usize {
    with(|fe| {
        assert_eq!((fe.width, fe.height), (640, 400));
        let white = |row: &[u32]| row.iter().all(|&p| p & 0xFC_FCFC == 0xFC_FCFC);
        let rows = fe.pixels.as_chunks::<640>().0.iter().take_while(|row| white(&row[..])).count();
        let other = fe.pixels.iter().skip(rows * 640).position(|&p| p != 0);
        assert_eq!(other.map(|at| (at, fe.pixels[rows * 640 + at])), None, "black after {rows} rows");
        rows
    })
}

/// A picture that stands still isn't handed over again but now and then,
/// and one that changed is, though the frontend threw away the frame that
/// changed it.
#[test]
fn a_still_picture_is_told_as_one_and_a_change_is_never_lost() {
    let dir = scratch("still");
    fs::write(dir.join("ROWS.COM"), ROW_A_KEY).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("ROWS.COM"))));
    // (With the notices over the picture gone.)
    run(600);
    assert_eq!(white_rows(), 0);
    with(|fe| fe.dupes = 0);
    run(60);
    let dupes = with(|fe| fe.dupes);
    assert!((56..60).contains(&dupes), "{dupes} of 60 frames");
    // A frontend that can't say it hides a frame shows them all.
    with(|fe| (fe.dupes, fe.never_says_hidden) = (0, true));
    run(60);
    let dupes = with(|fe| fe.dupes);
    assert!((56..60).contains(&dupes), "{dupes} of 60 frames without the call");
    with(|fe| fe.never_says_hidden = false);
    type_text("a");
    assert_eq!(white_rows(), 2);
    with(|fe| fe.hidden = true);
    type_text("a");
    assert_eq!(white_rows(), 2, "the frontend saw none of it");
    with(|fe| fe.hidden = false);
    run(1);
    assert_eq!(white_rows(), 4);
    assert_eq!(with(|fe| fe.dupes_asked), 1, "RetroArch logs each time it is asked");
    stop();
}

/// The frontend isn't left for half a second with the picture from before
/// one that it dropped.
#[test]
fn a_changed_picture_that_the_frontend_dropped_comes_again_soon() {
    let dir = scratch("dropped");
    fs::write(dir.join("ROWS.COM"), ROW_A_KEY).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("ROWS.COM"))));
    run(600);
    with(|fe| fe.busy = true);
    type_text("a");
    assert_eq!(white_rows(), 0, "the frontend dropped it");
    with(|fe| fe.busy = false);
    run(12);
    assert_eq!(white_rows(), 2);
    stop();
}

/// A program in mode 13h that shows the mouse driver's pointer and waits
/// for keys.
#[rustfmt::skip]
const SHOW_POINTER: &[u8] = &[
    0xB8, 0x13, 0x00, 0xCD, 0x10, // mov ax, 13h; int 10h
    0x31, 0xC0, 0xCD, 0x33,       // xor ax, ax; int 33h
    0xB8, 0x01, 0x00, 0xCD, 0x33, // mov ax, 1; int 33h
    0x30, 0xE4, 0xCD, 0x16,       // key: xor ah, ah; int 16h
    0xEB, 0xFA,                   // jmp key
];

/// The rows under a cursor are drawn anew every frame, but a cursor that
/// stands still changes nothing.
#[test]
fn a_still_picture_with_a_pointer_on_it_is_told_as_one() {
    let dir = scratch("still-pointer");
    fs::write(dir.join("POINTER.COM"), SHOW_POINTER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("POINTER.COM"))));
    run(600);
    assert!(with(|fe| fe.pixels.contains(&0xFF_FFFF)), "the pointer shows");
    let before = picture_hash();
    with(|fe| fe.dupes = 0);
    run(60);
    let dupes = with(|fe| fe.dupes);
    assert!((56..60).contains(&dupes), "{dupes} of 60 frames");
    set_input(0, RETRO_DEVICE_MOUSE, 0, RETRO_DEVICE_ID_MOUSE_X, 9);
    run(2);
    assert_ne!(picture_hash(), before, "the pointer moved");
    stop();
}

/// Type `text` on the frontend's keyboard, a key a frame.
fn type_text(text: &str) {
    let keyboard = with(|fe| fe.keyboard).expect("the core takes the keyboard");
    for c in text.chars() {
        let keycode = match c {
            '\r' => key::RETURN,
            c => c.to_ascii_lowercase() as u32,
        };
        let shift = if c.is_ascii_uppercase() { RETROKMOD_SHIFT } else { 0 };
        if shift != 0 {
            unsafe { keyboard(true, key::LSHIFT, 0, shift) };
        }
        unsafe { keyboard(true, keycode, c as u32, shift) };
        run(2);
        unsafe { keyboard(false, keycode, 0, shift) };
        if shift != 0 {
            unsafe { keyboard(false, key::LSHIFT, 0, 0) };
        }
        run(2);
    }
}

fn picture_hash() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    with(|fe| (fe.width, fe.height, &fe.pixels).hash(&mut hasher));
    hasher.finish()
}

fn with_ram<T>(read: impl FnOnce(&[u8]) -> T) -> T {
    let size = retro_get_memory_size(RETRO_MEMORY_SYSTEM_RAM);
    let data = retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM) as *const u8;
    assert!(!data.is_null(), "the core must still expose system RAM");
    let ram = unsafe { std::slice::from_raw_parts(data, size) };
    read(ram)
}

fn bios_ticks() -> u32 {
    with_ram(|ram| u32::from_le_bytes(ram[0x46c..0x470].try_into().unwrap()))
}

fn memory_hash() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    with_ram(|ram| ram.hash(&mut hasher));
    hasher.finish()
}

/// The word at `address` of the memory map, as RetroAchievements reads it.
fn map_word(address: usize) -> Option<u16> {
    with(|fe| {
        let &(start, _, ptr) = fe.memory_map.iter().find(|(start, len, _)| (*start..start + len).contains(&address))?;
        let at = unsafe { ptr.add(address - start) };
        Some(unsafe { u16::from_le_bytes([*at, *at.add(1)]) })
    })
}

/// A program that puts BEEFh at offset 200h of its segment, then waits
/// there for ever.
const MARKER: &[u8] = &[0xC7, 0x06, 0x00, 0x02, 0xEF, 0xBE, 0xEB, 0xFE];

#[test]
fn without_content_it_starts_at_the_prompt() {
    let dir = scratch("prompt");
    start(&dir, &[]);
    assert!(load(None));
    run(120);
    with(|fe| {
        assert_eq!((fe.width, fe.height), (640, 400));
        assert!(fe.pixels.iter().any(|&p| p != 0), "something on the screen");
        // 735 frames of sound a frame: 44100 Hz at 60 frames a second.
        let expected = 735 * 120;
        assert!(fe.audio_frames.abs_diff(expected) <= 120, "{} sound frames", fe.audio_frames);
    });
    assert!(dir.join("saves/rust-dos/drive_c").is_dir(), "an empty C:");
    assert_eq!(retro_get_memory_size(RETRO_MEMORY_SYSTEM_RAM), 16 << 20);
    assert!(!retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM).is_null());

    // Typing at the prompt changes what it shows.
    let before = picture_hash();
    type_text("VER\r");
    run(30);
    assert_ne!(picture_hash(), before);
    stop();
}

#[test]
fn without_the_frontend_s_opengl_the_3dfx_card_is_drawn_in_software() {
    let dir = scratch("voodoo_gl");
    start(&dir, &[("rust_dos_voodoo", "true"), ("rust_dos_voodoo_renderer", "opengl")]);
    assert!(load(None));
    // An OpenGL 3.2 core context, then any of 3.0 or later, then OpenGL
    // ES 3.0.
    let asked = [RETRO_HW_CONTEXT_OPENGL_CORE, RETRO_HW_CONTEXT_OPENGL, RETRO_HW_CONTEXT_OPENGLES3];
    assert_eq!(with(|fe| fe.hw_render_requests.clone()), asked);
    run(120);
    with(|fe| {
        assert_eq!((fe.width, fe.height), (640, 400));
        assert!(fe.pixels.iter().any(|&p| p != 0), "something on the screen");
    });
    // The setting asks for OpenGL, so the screen says once why it isn't
    // drawn with that.
    assert_eq!(told_of_the_cpu(), 1, "{:?}", with(|fe| fe.messages.clone()));
    stop();
}

/// RetroArch's setting that lets it switch its video driver is named only
/// where it is off and would help. Where RetroArch may switch, has an
/// OpenGL driver that is too old, or doesn't say, the message has no way
/// out that would do nothing.
#[test]
fn a_refused_opengl_names_the_setting_that_kept_it() {
    let dir = scratch("voodoo_switch");
    for (preferred, named) in [
        (Some((RETRO_HW_CONTEXT_VULKAN, false)), true),
        (Some((RETRO_HW_CONTEXT_NONE, false)), true),
        (Some((RETRO_HW_CONTEXT_VULKAN, true)), false),
        (Some((RETRO_HW_CONTEXT_OPENGL, false)), false),
        (None, false),
    ] {
        with(|fe| {
            fe.messages.clear();
            fe.preferred_hw_render = preferred;
        });
        start(&dir, &[("rust_dos_voodoo", "true"), ("rust_dos_voodoo_renderer", "opengl")]);
        assert!(load(None));
        run(2);
        let messages = with(|fe| fe.messages.clone());
        assert_eq!(told_of_the_cpu(), 1, "{preferred:?}: {messages:?}");
        let setting = "RetroArch's Settings > Core > Allow Cores to Switch the Video Driver";
        let names = |m: &String| m.contains(setting) && m.contains("load the game again");
        assert_eq!(messages.iter().any(names), named, "{preferred:?}: {messages:?}");
        // RetroArch cuts off what doesn't fit in two lines.
        assert!(messages.iter().all(|m| m.len() <= 120), "{messages:?}");
        stop();
    }
}

/// A reset can't ask the frontend for its OpenGL: content loaded with the
/// software renderer, and reset with the OpenGL one, was refused nothing.
#[test]
fn a_reset_with_another_renderer_says_to_load_the_game_again() {
    for renderer in ["opengl", "auto"] {
        reset_from_software_to(renderer);
    }
}

fn reset_from_software_to(renderer: &str) {
    let dir = scratch(&format!("voodoo_reset_{renderer}"));
    with(|fe| fe.messages.clear());
    start(&dir, &[("rust_dos_voodoo", "true"), ("rust_dos_voodoo_renderer", "software")]);
    with(|fe| fe.preferred_hw_render = Some((RETRO_HW_CONTEXT_VULKAN, false)));
    assert!(load(None));
    run(2);
    assert_eq!(told_of_the_cpu(), 0, "{:?}", with(|fe| fe.messages.clone()));
    let renderer = CString::new(renderer).unwrap();
    with(|fe| fe.variables.insert("rust_dos_voodoo_renderer".into(), renderer));
    retro_reset();
    run(2);
    assert!(with(|fe| fe.hw_render_requests.is_empty()));
    let messages = with(|fe| fe.messages.clone());
    assert_eq!(told_of_the_cpu(), 1, "{messages:?}");
    assert!(messages.iter().any(|m| m.contains("Load the game again")), "{messages:?}");
    assert!(!messages.iter().any(|m| m.contains("Switch the Video Driver")), "{messages:?}");
    stop();
}

/// The note that the player was told is also kept in a save folder that
/// only the frontend can open, as on Android.
#[test]
fn a_refused_opengl_is_noted_in_a_folder_the_frontend_keeps() {
    let dir = scratch("voodoo_vfs_told");
    let root = with_vfs(&dir);
    let note = root.join("saves/rust-dos/opengl-refused");
    fs::create_dir_all(note.parent().unwrap()).unwrap();
    for told in [1, 0] {
        with(|fe| fe.messages.clear());
        start(&dir, &[("rust_dos_voodoo", "true")]);
        with(|fe| fe.save = CString::new("test://saves").unwrap());
        assert!(load(None));
        run(3);
        assert_eq!(told_of_the_cpu(), told, "{:?}", with(|fe| fe.messages.clone()));
        stop();
        assert!(note.exists());
    }
}

/// How many messages say that the CPU draws the 3dfx card.
fn told_of_the_cpu() -> usize {
    let told = |m: &&String| m.starts_with("The CPU draws the 3dfx card's 3D");
    with(|fe| fe.messages.iter().filter(told).count())
}

#[test]
fn the_default_3dfx_renderer_asks_for_the_frontend_s_opengl() {
    let dir = scratch("voodoo_auto");
    start(&dir, &[("rust_dos_voodoo", "true")]);
    assert!(load(None));
    let asked = [RETRO_HW_CONTEXT_OPENGL_CORE, RETRO_HW_CONTEXT_OPENGL, RETRO_HW_CONTEXT_OPENGLES3];
    assert_eq!(with(|fe| fe.hw_render_requests.clone()), asked);
    stop();
}

/// The default settles for the CPU where the frontend refuses its OpenGL.
/// The player is told at the first start and not at the next ones, as long
/// as the core's note of it is there.
#[test]
fn a_refused_opengl_is_told_once_at_the_default() {
    let dir = scratch("voodoo_auto_told");
    let note = dir.join("saves/rust-dos/opengl-refused");
    for (told, name) in [(1, "first start"), (0, "second start"), (1, "without the note")] {
        with(|fe| fe.messages.clear());
        start(&dir, &[("rust_dos_voodoo", "true")]);
        assert!(load(None));
        run(3);
        assert_eq!(told_of_the_cpu(), told, "{name}: {:?}", with(|fe| fe.messages.clone()));
        stop();
        assert!(note.exists(), "{name}");
        if name == "second start" {
            fs::remove_file(&note).unwrap();
        }
    }
}

#[test]
fn with_the_software_3dfx_renderer_the_frontend_s_opengl_is_not_asked_for() {
    let dir = scratch("voodoo_software");
    start(&dir, &[("rust_dos_voodoo", "true"), ("rust_dos_voodoo_renderer", "software")]);
    assert!(load(None));
    assert!(with(|fe| fe.hw_render_requests.is_empty()));
    stop();
}

#[test]
fn a_program_given_as_content_runs_and_is_where_achievements_look() {
    let dir = scratch("program");
    fs::create_dir_all(dir.join("game")).unwrap();
    fs::write(dir.join("game/MARKER.COM"), MARKER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("game/MARKER.COM"))));
    run(180);
    // The game's memory starts 120h bytes below its PSP, so its segment's
    // 200h is at 320h.
    let regions: Vec<usize> = with(|fe| fe.memory_map.iter().map(|r| r.0).collect());
    assert_eq!(regions, [0, 0x100000, 0x200000]);
    assert_eq!(map_word(0x320), Some(0xBEEF));
    stop();
}

#[test]
fn a_known_good_configuration_beside_the_content_is_told() {
    let dir = scratch("known-good");
    let game = dir.join("game");
    fs::create_dir_all(&game).unwrap();
    fs::write(game.join("MARKER.COM"), MARKER).unwrap();
    let meta = "[configuration]\nknown_good=true\nauthor=Jane Doe\n";
    fs::write(game.join("rust-dos.meta"), meta).unwrap();
    let autoexec = "[autoexec]\nMARKER\n";
    let off = "[emulator]\nknown_good_notice=false\n";
    // A program loaded by its name, with the settings of the
    // configuration beside it, and the folder, whose profile starts it.
    for (conf, content, told) in [
        ("[emulator]\nscale=2\n", "game/MARKER.COM", true),
        (autoexec, "game/MARKER.COM", true),
        (off, "game/MARKER.COM", false),
        (autoexec, "game", true),
    ] {
        fs::write(game.join("rust-dos.conf"), conf).unwrap();
        with(|fe| fe.messages.clear());
        start(&dir, &[]);
        assert!(load(Some(&dir.join(content))));
        run(2);
        let messages = with(|fe| fe.messages.clone());
        let notice = "Known-good configuration: Revision 1.0.0 by Jane Doe";
        let count = messages.iter().filter(|m| *m == notice).count();
        assert_eq!(count, told as usize, "{content} with {conf:?}: {messages:?}");
        stop();
    }
}

#[test]
fn save_states_come_back_as_they_were() {
    let dir = scratch("states");
    fs::write(dir.join("MARKER.COM"), MARKER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("MARKER.COM"))));
    run(60);
    let size = retro_serialize_size();
    assert!(size > 16 << 20, "the memory is in it");
    let mut state = vec![0u8; size];
    let saved_ticks = bios_ticks();
    assert!(unsafe { retro_serialize(state.as_mut_ptr() as *mut c_void, size) });
    run(30);
    let after = memory_hash();
    assert_ne!(bios_ticks(), saved_ticks, "the BIOS clock must advance");
    assert!(unsafe { retro_unserialize(state.as_ptr() as *const c_void, size) });
    assert_eq!(bios_ticks(), saved_ticks, "rewind the clock");
    run(30);
    assert_eq!(memory_hash(), after, "the same 30 frames again");
    assert!(!unsafe { retro_unserialize([0u8; 64].as_ptr() as *const c_void, 64) });
    assert_eq!(memory_hash(), after, "bad input changed RAM");
    stop();
}

/// The BIOS's shift flags (40:17h): 02h left Shift, 04h Ctrl.
fn shift_flags() -> u8 {
    with_ram(|ram| ram[0x417])
}

/// A rewind loads a state saved while a key was held, after the player
/// let go of that key and pressed another: the machine must hold what
/// the frontend holds, or the game goes on with the key the player let
/// go, as Prehistorik's hero walked on after a rewind.
#[test]
fn a_loaded_state_holds_the_keys_the_frontend_holds() {
    let dir = scratch("held-keys");
    fs::write(dir.join("MARKER.COM"), MARKER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("MARKER.COM"))));
    run(60);
    let keyboard = with(|fe| fe.keyboard).expect("the core takes the keyboard");
    unsafe { keyboard(true, key::LSHIFT, 0, RETROKMOD_SHIFT) };
    run(2);
    assert_eq!(shift_flags() & 0x06, 0x02, "Shift held");
    let size = retro_serialize_size();
    let mut state = vec![0u8; size];
    assert!(unsafe { retro_serialize(state.as_mut_ptr() as *mut c_void, size) });
    unsafe { keyboard(false, key::LSHIFT, 0, 0) };
    unsafe { keyboard(true, key::LCTRL, 0, RETROKMOD_CTRL) };
    run(2);
    assert_eq!(shift_flags() & 0x06, 0x04, "Ctrl held in place of Shift");
    assert!(unsafe { retro_unserialize(state.as_ptr() as *const c_void, size) });
    run(2);
    assert_eq!(shift_flags() & 0x06, 0x04, "Shift, let go, went up; Ctrl, held, went down again");
    unsafe { keyboard(false, key::LCTRL, 0, 0) };
    run(2);
    assert_eq!(shift_flags() & 0x06, 0, "Ctrl's key-up reached the machine");
    stop();
}

/// A zip archive of `files`, stored.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut data, mut central) = (Vec::new(), Vec::new());
    for &(name, contents) in files {
        let offset = data.len() as u32;
        let header = |sig: u32| {
            let mut h = sig.to_le_bytes().to_vec();
            h.extend([20, 0, 0, 0, 0, 0]);
            h.extend([0x00, 0x60, 0x21, 0x2A]);
            h.extend([0; 4]);
            h.extend((contents.len() as u32).to_le_bytes());
            h.extend((contents.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend([0, 0]);
            h
        };
        data.extend(header(0x0403_4B50));
        data.extend(name.as_bytes());
        data.extend(contents);
        let mut entry = vec![0x50, 0x4B, 0x01, 0x02, 20, 0];
        entry.extend(&header(0)[4..]);
        entry.extend([0; 10]);
        entry.extend(offset.to_le_bytes());
        entry.extend(name.as_bytes());
        central.extend(entry);
    }
    let at = data.len() as u32;
    data.extend(&central);
    data.extend([0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0]);
    data.extend((files.len() as u16).to_le_bytes());
    data.extend((files.len() as u16).to_le_bytes());
    data.extend((central.len() as u32).to_le_bytes());
    data.extend(at.to_le_bytes());
    data.extend([0, 0]);
    data
}

#[test]
fn an_archive_is_a_game_made_once_and_launched() {
    let dir = scratch("zip");
    fs::write(dir.join("Marker Game.zip"), zip(&[("MARKER.COM", MARKER), ("README.TXT", b"hello")])).unwrap();
    for _ in 0..2 {
        start(&dir, &[]);
        assert!(load(Some(&dir.join("Marker Game.zip"))));
        run(180);
        assert_eq!(map_word(0x320), Some(0xBEEF), "the game runs");
        stop();
    }
    let games: Vec<String> = fs::read_dir(dir.join("saves/rust-dos/games"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(games, ["marker-game.conf"], "its profile, and no folder");
}

/// Paths can start with the frontend's folders by name: in rust-dos.conf,
/// and in a game's own configuration, whose profile keeps the names for the
/// same game on another computer.
#[test]
fn a_configuration_names_the_frontend_s_folders() {
    let dir = scratch("frontend-folders");
    fs::create_dir_all(dir.join("system/rust-dos")).unwrap();
    fs::create_dir_all(dir.join("roms/tools")).unwrap();
    fs::write(dir.join("roms/tools/MARKER.COM"), MARKER).unwrap();
    let base = dir.join("system/rust-dos/rust-dos.conf");
    fs::write(&base, "[drives]\nE=${RETROARCH_ROMS}/tools\n").unwrap();
    let game = "[game]\nmanual=${RETROARCH_ROMS}/Manuals/game.pdf|Rules\n\
                [sound]\nsoundfont=${RETROARCH_SYSTEM}/General.sf2\n\
                [autoexec]\nE:\nMARKER\n";
    let files: [(&str, &[u8]); 2] = [("README.TXT", b"x"), ("rust-dos.conf", game.as_bytes())];
    fs::write(dir.join("Game.zip"), zip(&files)).unwrap();
    with(|fe| {
        let roms = dir.join("roms");
        fe.roms = Some(CString::new(roms.to_string_lossy().as_bytes()).unwrap());
    });
    start(&dir, &[]);
    assert!(load(Some(&dir.join("Game.zip"))));
    run(180);
    assert_eq!(map_word(0x320), Some(0xBEEF), "the program in the file browser's folder runs");
    stop();
    let profile = fs::read_to_string(dir.join("saves/rust-dos/games/game.conf")).unwrap();
    for line in [
        "manual=${RETROARCH_ROMS}/Manuals/game.pdf|Rules",
        "soundfont=${RETROARCH_SYSTEM}/General.sf2",
    ] {
        assert!(profile.lines().any(|l| l == line), "{line}: {profile}");
    }
}

/// GAME.conf beside GAME.dosz, which has the archive as C:
/// before its commands, and moves it to D:.
#[test]
fn a_configuration_beside_a_dosz_can_remount_the_archive() {
    let dir = scratch("dosz-remount");
    fs::write(dir.join("Marker.dosz"), zip(&[("MARKER.COM", MARKER)])).unwrap();
    fs::write(dir.join("Marker.conf"), "[dosbox]\nmachine=vga\n[autoexec]\nremount c d\nd:\nmarker\n").unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("Marker.dosz"))));
    run(180);
    assert_eq!(map_word(0x320), Some(0xBEEF), "the game runs from D:");
    stop();
    let profile = fs::read_to_string(dir.join("saves/rust-dos/games/marker.conf")).unwrap();
    assert!(profile.contains("\nD="), "{}", profile);
    assert!(!profile.contains("\nC="), "{}", profile);
}

/// A program that keeps reading keys (INT 16h), putting the last at
/// offset 200h of its segment.
const KEY_READER: &[u8] = &[0xB4, 0x00, 0xCD, 0x16, 0xA3, 0x00, 0x02, 0xEB, 0xF7];

/// Run frames until the program has read `key` (scan code and character).
fn read_key(key: u16) -> bool {
    for _ in 0..600 {
        run(1);
        if map_word(0x320) == Some(key) {
            return true;
        }
    }
    false
}

fn set_input(port: u32, device: u32, index: u32, id: u32, value: i16) {
    with(|fe| fe.input.insert((port, device, index, id), value));
}

/// A program that reads the mouse driver's state (INT 33h AX=0003h) once
/// a tick of the BIOS's timer, and keeps what it saw with a button down in
/// the BIOS's area for programs: the buttons at 4F0h, the position at
/// 4F2h and 4F4h.
#[rustfmt::skip]
const MOUSE_READER: &[u8] = &[
    0x31, 0xC0,             // xor ax, ax
    0x8E, 0xD8,             // mov ds, ax
    0xCD, 0x33,             // int 33h
    0xA0, 0x6C, 0x04,       // tick: mov al, [046Ch]
    0x3A, 0x06, 0x6C, 0x04, // wait: cmp al, [046Ch]
    0x74, 0xFA,             // je wait
    0xB8, 0x03, 0x00,       // mov ax, 3
    0xCD, 0x33,             // int 33h
    0x84, 0xDB,             // test bl, bl
    0x74, 0xEE,             // jz tick
    0x88, 0x1E, 0xF0, 0x04, // mov [04F0h], bl
    0x89, 0x0E, 0xF2, 0x04, // mov [04F2h], cx
    0x89, 0x16, 0xF4, 0x04, // mov [04F4h], dx
    0xEB, 0xE0,             // jmp tick
];

/// What `MOUSE_READER` saw last: the buttons and the position.
fn mouse_seen() -> (u8, i32, i32) {
    let word = |ram: &[u8], at: usize| u16::from_le_bytes([ram[at], ram[at + 1]]) as i32;
    with_ram(|ram| (ram[0x4F0], word(ram, 0x4F2), word(ram, 0x4F4)))
}

/// A program that looks at the buttons 18 times a second missed taps
/// whose press lasted a frame.
#[test]
fn a_program_that_reads_the_mouse_once_a_tick_sees_every_tap() {
    let dir = scratch("direct-touch");
    fs::create_dir_all(dir.join("game")).unwrap();
    fs::write(dir.join("game/MOUSE.COM"), MOUSE_READER).unwrap();
    start(&dir, &[("rust_dos_direct_touch", "on")]);
    assert!(load(Some(&dir.join("game/MOUSE.COM"))));
    run(180);
    let finger = |index, down| {
        set_input(0, RETRO_DEVICE_POINTER, index, RETRO_DEVICE_ID_POINTER_PRESSED, down);
    };
    // Each tap is somewhere else, and at another point of the tick.
    for tap in 0..24i32 {
        let (x, y) = ((-30000 + tap * 2500) as i16, (28000 - tap * 2300) as i16);
        let button = if tap % 3 == 2 { 2 } else { 1 };
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_X, x);
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_Y, y);
        finger(0, 1);
        run(1);
        if button == 2 {
            finger(1, 1);
            run(1);
        }
        finger(0, 0);
        finger(1, 0);
        run(12 + tap as usize % 4);
        // The text screen is 640x200 to the driver.
        let on = |v: i16, size: i32| (v as i32 + 32767) * size / 65534;
        let (buttons, seen_x, seen_y) = mouse_seen();
        assert_eq!(buttons, button, "tap {tap}");
        assert!((seen_x - on(x, 640)).abs() <= 8, "tap {tap}: x {seen_x}");
        assert!((seen_y - on(y, 200)).abs() <= 8, "tap {tap}: y {seen_y}");
    }
    stop();
}

/// A drag, as a selection box needs it: the program sees the button go
/// down where the finger did, and the pointer where the finger went.
/// Without it, the pointer stayed where the finger came down.
#[test]
fn a_program_sees_a_finger_drag() {
    let dir = scratch("direct-touch-drag");
    fs::write(dir.join("MOUSE.COM"), MOUSE_READER).unwrap();
    start(&dir, &[("rust_dos_direct_touch", "on")]);
    assert!(load(Some(&dir.join("MOUSE.COM"))));
    run(180);
    let finger = |x: i16, down: i16| {
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_X, x);
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_PRESSED, down);
    };
    // The places that the program sees with the button down.
    let mut seen = Vec::new();
    for x in (-20000..=19000).step_by(1000) {
        finger(x, 1);
        run(1);
        let (buttons, x, _) = mouse_seen();
        if buttons != 0 && seen.last() != Some(&x) {
            seen.push(x);
        }
    }
    finger(0, 0);
    run(15);
    let on = |v: i32| (v + 32767) * 640 / 65534;
    assert!((seen[0] - on(-20000)).abs() <= 8, "{seen:?}");
    assert!(seen.len() > 5 && seen.is_sorted(), "{seen:?}");
    let (buttons, x, _) = mouse_seen();
    assert_eq!(buttons, 1);
    assert!((x - on(19000)).abs() <= 8, "ended at {x}");
    stop();
}

/// RetroArch on Android reports no press for a finger on the black border,
/// but counts it, and gives its place as the picture's edge. The drag ended
/// where the finger left the picture, short of the edge.
#[test]
fn a_drag_off_the_picture_goes_on_at_its_edge() {
    let dir = scratch("direct-touch-drag-border");
    fs::write(dir.join("MOUSE.COM"), MOUSE_READER).unwrap();
    start(&dir, &[("rust_dos_direct_touch", "on")]);
    assert!(load(Some(&dir.join("MOUSE.COM"))));
    run(180);
    let finger = |x: i16, pressed: i16, count: i16| {
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_X, x);
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_PRESSED, pressed);
        set_input(0, RETRO_DEVICE_POINTER, 0, RETRO_DEVICE_ID_POINTER_COUNT, count);
    };
    for x in [0, 20000] {
        finger(x, 1, 1);
        run(15);
    }
    finger(32767, 0, 1);
    run(15);
    let (buttons, x, _) = mouse_seen();
    assert_eq!(buttons, 1);
    assert!(x >= 639 - 8, "the pointer is at {x}");
    // Once it lifts, the next tap is a tap of its own.
    finger(32767, 0, 0);
    run(15);
    finger(-20000, 1, 1);
    run(2);
    finger(-20000, 0, 0);
    run(15);
    let on = (-20000 + 32767) * 640 / 65534;
    let (_, x, _) = mouse_seen();
    assert!((x - on).abs() <= 8, "the tap is at {x}");
    stop();
}

/// RetroArch on Android reports a finger that slides in from the black
/// border as pressed once it is in the picture, and that clicked at the
/// picture's edge.
#[test]
fn a_finger_that_slides_into_the_picture_does_not_click() {
    let dir = scratch("direct-touch-border");
    fs::write(dir.join("MOUSE.COM"), MOUSE_READER).unwrap();
    start(&dir, &[("rust_dos_direct_touch", "on")]);
    assert!(load(Some(&dir.join("MOUSE.COM"))));
    run(180);
    let pointer = |id, value| set_input(0, RETRO_DEVICE_POINTER, 0, id, value);
    // On the border for a few frames first, then straight down inside.
    for (border, clicked) in [(5, 0), (0, 1)] {
        pointer(RETRO_DEVICE_ID_POINTER_COUNT, 1);
        run(border);
        pointer(RETRO_DEVICE_ID_POINTER_PRESSED, 1);
        run(15);
        pointer(RETRO_DEVICE_ID_POINTER_PRESSED, 0);
        pointer(RETRO_DEVICE_ID_POINTER_COUNT, 0);
        run(15);
        assert_eq!(mouse_seen().0, clicked, "{border} frames on the border");
    }
    stop();
}

/// Direct touch replaces the right stick's mouse on a port played as
/// keyboard too: R2, that mouse's left button, still clicked there.
#[test]
fn direct_touch_replaces_the_right_stick_s_mouse_on_a_port_as_keyboard() {
    let dir = scratch("direct-touch-stick");
    fs::write(dir.join("MOUSE.COM"), MOUSE_READER).unwrap();
    for (direct_touch, clicked) in [("off", 1), ("on", 0)] {
        let options = [
            ("rust_dos_direct_touch", direct_touch),
            ("rust_dos_analog_mouse", "true"),
        ];
        start(&dir, &options);
        assert!(load(Some(&dir.join("MOUSE.COM"))));
        let keys = retro_device_subclass(RETRO_DEVICE_JOYPAD, 0);
        retro_set_controller_port_device(0, keys);
        run(180);
        set_input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_R2, 1);
        run(12);
        set_input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_R2, 0);
        run(12);
        assert_eq!(mouse_seen().0, clicked, "direct touch {direct_touch}");
        stop();
    }
}

fn button(id: u32, down: bool) {
    set_input(0, RETRO_DEVICE_JOYPAD, 0, id, down as i16);
}

const GAMEPAD_AS_KEYBOARD: u32 = retro_device_subclass(RETRO_DEVICE_JOYPAD, 0);
const GAME_PORT_JOYSTICK: u32 = retro_device_subclass(RETRO_DEVICE_JOYPAD, 1);

/// Doom's menu couldn't be opened with the gamepad of a port that the
/// player hadn't set, for which a frontend says `RETRO_DEVICE_JOYPAD`. A
/// device the player chose wins over the configuration's `pad`.
#[test]
fn the_first_port_presses_keys_where_the_game_reads_no_joystick() {
    let dir = scratch("port-auto-keys");
    fs::create_dir_all(dir.join("system/rust-dos")).unwrap();
    fs::write(dir.join("KEYS.COM"), KEY_READER).unwrap();
    for (pad, device, keys) in [
        ("auto", RETRO_DEVICE_JOYPAD, true),
        ("keys", RETRO_DEVICE_JOYPAD, true),
        ("joystick", RETRO_DEVICE_JOYPAD, false),
        ("joystick", GAMEPAD_AS_KEYBOARD, true),
        ("keys", GAME_PORT_JOYSTICK, false),
    ] {
        let conf = format!("[joystick]\npad={pad}\n");
        fs::write(dir.join("system/rust-dos/rust-dos.conf"), conf).unwrap();
        start(&dir, &[]);
        assert!(load(Some(&dir.join("KEYS.COM"))));
        retro_set_controller_port_device(0, device);
        run(180);
        for (id, key) in [
            (RETRO_DEVICE_ID_JOYPAD_SELECT, 0x011B),
            (RETRO_DEVICE_ID_JOYPAD_START, 0x1C0D),
            (RETRO_DEVICE_ID_JOYPAD_DOWN, 0x5000),
        ] {
            button(id, true);
            run(10);
            button(id, false);
            run(10);
            let read = map_word(0x320) == Some(key);
            assert_eq!(read, keys, "pad={pad}, device {device}, button {id}");
        }
        stop();
    }
}

/// A program that reads joystick A once a tick of the BIOS's timer, as a
/// game does, with the port's byte once X has dropped at 4F0h and the reads
/// X took at 4F2h, and keeps the last key pressed at 4F4h. It leaves the
/// port alone while the byte at 4F6h isn't 0, as a game may in its menu.
#[rustfmt::skip]
const JOYSTICK_READER: &[u8] = &[
    0x31, 0xC0,             // xor ax, ax
    0x8E, 0xD8,             // mov ds, ax
    0xB4, 0x01,             // tick: mov ah, 1
    0xCD, 0x16,             // int 16h
    0x74, 0x07,             // jz stick
    0xB4, 0x00,             // mov ah, 0
    0xCD, 0x16,             // int 16h
    0xA3, 0xF4, 0x04,       // mov [04F4h], ax
    0x80, 0x3E, 0xF6, 0x04, 0x00, // stick: cmp byte [04F6h], 0
    0x75, 0x13,             // jne time
    0xBA, 0x01, 0x02,       // mov dx, 201h
    0xEE,                   // out dx, al
    0x31, 0xC9,             // xor cx, cx
    0x41,                   // read: inc cx
    0xEC,                   // in al, dx
    0xA8, 0x01,             // test al, 1
    0x75, 0xFA,             // jnz read
    0x89, 0x0E, 0xF2, 0x04, // mov [04F2h], cx
    0xA2, 0xF0, 0x04,       // mov [04F0h], al
    0xA0, 0x6C, 0x04,       // time: mov al, [046Ch]
    0x3A, 0x06, 0x6C, 0x04, // wait: cmp al, [046Ch]
    0x74, 0xFA,             // je wait
    0xEB, 0xCE,             // jmp tick
];

/// A game that plays with the joystick still has it on a port the player
/// hadn't set, and the buttons no joystick has press their keys: Esc opens
/// its menu.
#[test]
fn the_first_port_is_the_joystick_of_a_game_that_reads_it() {
    let dir = scratch("port-auto-joystick");
    fs::write(dir.join("JOY.COM"), JOYSTICK_READER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("JOY.COM"))));
    retro_set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
    run(180);
    let seen = || {
        with_ram(|ram| {
            let word = |at: usize| u16::from_le_bytes([ram[at], ram[at + 1]]);
            (ram[0x4F0] & 0x10 == 0, word(0x4F2), word(0x4F4))
        })
    };
    let (fire, centre, _) = seen();
    assert!(!fire && centre > 100, "at rest: {centre} reads");
    button(RETRO_DEVICE_ID_JOYPAD_LEFT, true);
    button(RETRO_DEVICE_ID_JOYPAD_B, true);
    run(20);
    let (fire, left, key) = seen();
    assert!(fire && left < centre / 4, "pushed left: {left} reads, {centre} at rest");
    assert_ne!(key, 0x4B00, "the joystick presses no cursor key");
    assert_eq!(shift_flags() & 0x04, 0, "nor Ctrl");
    button(RETRO_DEVICE_ID_JOYPAD_LEFT, false);
    button(RETRO_DEVICE_ID_JOYPAD_B, false);
    button(RETRO_DEVICE_ID_JOYPAD_SELECT, true);
    run(20);
    assert_eq!(seen().2, 0x011B, "Select is Esc");
    button(RETRO_DEVICE_ID_JOYPAD_SELECT, false);
    // Port 2 is a joystick too, and each of two has two buttons: X keeps its
    // key. The first alone has four, X the last.
    const SHIFT: u8 = 0x02;
    let top = || {
        let fourth = with_ram(|ram| ram[0x4F0] & 0x80 == 0);
        (fourth, shift_flags() & SHIFT)
    };
    button(RETRO_DEVICE_ID_JOYPAD_X, true);
    run(20);
    assert_eq!(top(), (false, SHIFT), "beside another joystick");
    retro_set_controller_port_device(1, RETRO_DEVICE_NONE);
    run(20);
    assert_eq!(top(), (true, 0), "alone");
    stop();
}

/// Whether the game that `JOYSTICK_READER` is leaves the port alone.
fn leave_the_port(alone: bool) {
    let ram = retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM) as *mut u8;
    // SAFETY: the machine's RAM, which nothing else uses between frames.
    unsafe { *ram.add(0x4F6) = alone as u8 };
}

/// A button held while the game turns to the joystick or away from it is
/// let go on the side it leaves, and a state loaded then leaves no key
/// down.
#[test]
fn a_button_held_moves_between_the_keys_and_the_joystick() {
    let dir = scratch("port-auto-switch");
    fs::write(dir.join("JOY.COM"), JOYSTICK_READER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("JOY.COM"))));
    retro_set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
    run(180);
    const CTRL: u8 = 0x04;
    let fire = || with_ram(|ram| ram[0x4F0] & 0x10 == 0);
    button(RETRO_DEVICE_ID_JOYPAD_B, true);
    run(20);
    assert_eq!((fire(), shift_flags() & CTRL), (true, 0), "the joystick's button");
    leave_the_port(true);
    run(100);
    assert_eq!(shift_flags() & CTRL, CTRL, "Ctrl in the menu");
    leave_the_port(false);
    run(60);
    assert_eq!((fire(), shift_flags() & CTRL), (true, 0), "the joystick's again");
    leave_the_port(true);
    run(100);
    assert_eq!(shift_flags() & CTRL, CTRL);
    let size = retro_serialize_size();
    let mut state = vec![0u8; size];
    assert!(unsafe { retro_serialize(state.as_mut_ptr() as *mut c_void, size) });
    button(RETRO_DEVICE_ID_JOYPAD_B, false);
    run(5);
    assert_eq!(shift_flags() & CTRL, 0, "let go");
    assert!(unsafe { retro_unserialize(state.as_ptr() as *const c_void, size) });
    run(5);
    assert_eq!(shift_flags() & CTRL, 0, "the state's Ctrl goes up");
    stop();
}

/// Many games look for a joystick once, as they start, and play without one
/// for good if there is none. The pad presses keys then, and still has to be
/// found: X's reads, kept at 4F2h, are a centred stick's. Then the program
/// reads keys as `KEY_READER` does.
#[rustfmt::skip]
const JOYSTICK_LOOK: &[u8] = &[
    0xBA, 0x01, 0x02,       // mov dx, 201h
    0xEE,                   // out dx, al
    0x31, 0xC9,             // xor cx, cx
    0x41,                   // read: inc cx
    0xEC,                   // in al, dx
    0xA8, 0x01,             // test al, 1
    0x75, 0xFA,             // jnz read
    0x1E,                   // push ds
    0x31, 0xC0,             // xor ax, ax
    0x8E, 0xD8,             // mov ds, ax
    0x89, 0x0E, 0xF2, 0x04, // mov [04F2h], cx
    0x1F,                   // pop ds
    0xB4, 0x00,             // key: mov ah, 0
    0xCD, 0x16,             // int 16h
    0xA3, 0x00, 0x02,       // mov [0200h], ax
    0xEB, 0xF7,             // jmp key
];

#[test]
fn a_game_that_looks_for_a_joystick_once_finds_a_centred_one() {
    let dir = scratch("port-auto-look");
    fs::write(dir.join("LOOK.COM"), JOYSTICK_LOOK).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("LOOK.COM"))));
    retro_set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
    run(180);
    let reads = with_ram(|ram| u16::from_le_bytes([ram[0x4F2], ram[0x4F3]]));
    // 10 at one end of its travel and 450 at the other (joystick.rs).
    assert!((150..310).contains(&reads), "{reads} reads");
    button(RETRO_DEVICE_ID_JOYPAD_DOWN, true);
    assert!(read_key(0x5000), "one look doesn't make the pad the joystick");
    stop();
}

/// A frontend that plays the RetroPad's A with the PC's X, and hands the
/// core the key as well: typing an x must not hold Alt. (RetroArch hands
/// over the button alone, or the key alone while Game Focus is on.)
#[test]
fn a_key_that_moves_the_first_port_presses_no_other() {
    let dir = scratch("port-auto-keyboard");
    fs::write(dir.join("KEYS.COM"), KEY_READER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("KEYS.COM"))));
    retro_set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
    run(180);
    let keyboard = with(|fe| fe.keyboard).expect("the core takes the keyboard");
    const ALT: u8 = 0x08;
    unsafe { keyboard(true, b'x' as u32, b'x' as u32, 0) };
    button(RETRO_DEVICE_ID_JOYPAD_A, true);
    for frame in 0..20 {
        run(1);
        assert_eq!(shift_flags() & ALT, 0, "frame {frame}");
    }
    assert_eq!(map_word(0x320), Some(0x2D78), "an x is typed");
    unsafe { keyboard(false, b'x' as u32, 0, 0) };
    button(RETRO_DEVICE_ID_JOYPAD_A, false);
    run(5);
    // A gamepad's A is Alt, also when a key goes down with it later.
    button(RETRO_DEVICE_ID_JOYPAD_A, true);
    run(5);
    assert_eq!(shift_flags() & ALT, ALT);
    button(RETRO_DEVICE_ID_JOYPAD_A, false);
    run(5);
    assert_eq!(shift_flags() & ALT, 0);
    unsafe { keyboard(true, b'y' as u32, b'y' as u32, 0) };
    button(RETRO_DEVICE_ID_JOYPAD_A, true);
    run(5);
    assert_eq!(shift_flags() & ALT, ALT, "with a y");
    stop();
}

/// A key that closes the settings window, from a frontend that hands the
/// core its button as well: Start was Enter in the game then.
#[test]
fn a_key_that_closes_the_settings_window_presses_no_button_s_key() {
    let dir = scratch("port-auto-window-key");
    fs::write(dir.join("KEYS.COM"), KEY_READER).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("KEYS.COM"))));
    retro_set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
    run(180);
    let keyboard = with(|fe| fe.keyboard).expect("the core takes the keyboard");
    for down in [true, false] {
        button(RETRO_DEVICE_ID_JOYPAD_L3, down);
        button(RETRO_DEVICE_ID_JOYPAD_R3, down);
        run(3);
    }
    unsafe { keyboard(true, key::ESCAPE, 0, 0) };
    button(RETRO_DEVICE_ID_JOYPAD_START, true);
    run(20);
    assert_ne!(map_word(0x320), Some(0x1C0D), "the key's Start");
    unsafe { keyboard(false, key::ESCAPE, 0, 0) };
    button(RETRO_DEVICE_ID_JOYPAD_START, false);
    run(5);
    // The window is closed: the gamepad's Start is Enter.
    button(RETRO_DEVICE_ID_JOYPAD_START, true);
    assert!(read_key(0x1C0D));
    stop();
}

/// B closes the settings window, and was Ctrl, a shot in many games, while
/// it was still held.
#[test]
fn the_button_that_closes_the_settings_window_stays_out_of_the_game() {
    let dir = scratch("port-auto-window");
    fs::write(dir.join("KEYS.COM"), KEY_READER).unwrap();
    const CTRL: u8 = 0x04;
    for device in [RETRO_DEVICE_JOYPAD, GAMEPAD_AS_KEYBOARD] {
        start(&dir, &[]);
        assert!(load(Some(&dir.join("KEYS.COM"))));
        retro_set_controller_port_device(0, device);
        run(180);
        for down in [true, false] {
            button(RETRO_DEVICE_ID_JOYPAD_L3, down);
            button(RETRO_DEVICE_ID_JOYPAD_R3, down);
            run(3);
        }
        button(RETRO_DEVICE_ID_JOYPAD_B, true);
        run(10);
        assert_eq!(shift_flags() & CTRL, 0, "device {device}: B closes the window");
        button(RETRO_DEVICE_ID_JOYPAD_B, false);
        run(3);
        button(RETRO_DEVICE_ID_JOYPAD_B, true);
        run(5);
        assert_eq!(shift_flags() & CTRL, CTRL, "device {device}: B is Ctrl again");
        button(RETRO_DEVICE_ID_JOYPAD_B, false);
        run(3);
        stop();
    }
}

/// A .dosz's DOS.YML: keys typed as it starts, and a gamepad mapping with
/// an action wheel, on the first port as the player left it and as
/// keyboard.
#[test]
fn a_package_s_keys_and_gamepad_mapping_play() {
    for device in [RETRO_DEVICE_JOYPAD, GAMEPAD_AS_KEYBOARD] {
        package_with_a_mapping(device);
    }
}

fn package_with_a_mapping(device: u32) {
    let dir = scratch(&format!("dos-yml-input-{device}"));
    let yml = b"run_path: C:\\KEYS.COM\r\nrun_input: (WAIT:100)b\r\ninput_pad_x: space Jump\r\ninput_pad_l: wheel\r\ninput_wheel_1: a Ay\r\ninput_wheel_2: c Cee\r\n";
    fs::write(dir.join("Keys.dosz"), zip(&[("KEYS.COM", KEY_READER), ("DOS.YML", yml)])).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("Keys.dosz"))));
    assert!(read_key(0x3062), "the package's b is typed");
    retro_set_controller_port_device(0, device);
    set_input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_X, 1);
    assert!(read_key(0x3920), "X is the space bar");
    set_input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_X, 0);
    // The wheel, opened with L and pointed at its second item (right).
    set_input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_L, 1);
    set_input(0, RETRO_DEVICE_ANALOG, RETRO_DEVICE_INDEX_ANALOG_LEFT, RETRO_DEVICE_ID_ANALOG_X, 32767);
    run(10);
    let picture = with(|fe| (fe.width, fe.height, fe.pixels.clone()));
    let mut ppm = format!("P6 {} {} 255\n", picture.0, picture.1).into_bytes();
    for p in &picture.2 {
        ppm.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    fs::write(dir.join("wheel.ppm"), ppm).unwrap();
    set_input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_L, 0);
    set_input(0, RETRO_DEVICE_ANALOG, RETRO_DEVICE_INDEX_ANALOG_LEFT, RETRO_DEVICE_ID_ANALOG_X, 0);
    assert!(read_key(0x2E63), "the wheel's second item, c");
    stop();
}

#[test]
fn the_disks_of_a_playlist_change_through_disk_control() {
    let dir = scratch("disks");
    // Two formatted floppies, as MAKEIMG would make them.
    let spec = rust_dos::makeimg::ImageSpec { preset: rust_dos::makeimg::preset("fd_1440kb"), ..Default::default() };
    let floppy = rust_dos::makeimg::plan(&spec).unwrap();
    for name in ["one.img", "two.img"] {
        rust_dos::makeimg::write(&dir.join(name), &floppy, true).unwrap();
    }
    fs::write(dir.join("game.m3u"), "one.img\ntwo.img\n").unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("game.m3u"))));
    run(30);
    let disks = with(|fe| fe.disks).expect("disk control");
    unsafe {
        assert_eq!((disks.get_num_images)(), 2);
        assert_eq!((disks.get_image_index)(), 0);
        assert!(!(disks.set_image_index)(1), "the drive is closed");
        assert!((disks.set_eject_state)(true));
        assert!((disks.set_image_index)(1));
        assert!((disks.set_eject_state)(false));
        assert_eq!((disks.get_image_index)(), 1);
        let mut label = [0 as c_char; 64];
        assert!((disks.get_image_label)(1, label.as_mut_ptr(), label.len()));
        assert_eq!(CStr::from_ptr(label.as_ptr()).to_str().unwrap(), "two.img");
    }
    run(2);
    assert!(with(|fe| fe.messages.iter().any(|m| m.contains("disk 2 of 2"))), "{:?}", with(|fe| fe.messages.clone()));
    stop();
}

/// The frontend's disk control stays with the content's disks when the
/// player gives their drive another letter. Saved there (F2), they are on
/// the content's own letter at the next start.
#[test]
fn the_disk_control_follows_a_drive_that_moves() {
    let dir = scratch("disks-move");
    let preset = rust_dos::makeimg::preset("fd_1440kb");
    let spec = rust_dos::makeimg::ImageSpec { preset, ..Default::default() };
    let floppy = rust_dos::makeimg::plan(&spec).unwrap();
    let [one, two] = ["one.img", "two.img"].map(|name| dir.join(name));
    for image in [&one, &two] {
        rust_dos::makeimg::write(image, &floppy, true).unwrap();
    }
    fs::write(dir.join("game.m3u"), "one.img\ntwo.img\n").unwrap();
    let conf = format!("[drives]\nB=\"{}\" \"{}\" floppy\n", one.display(), two.display());
    fs::create_dir_all(dir.join("system/rust-dos")).unwrap();
    fs::write(dir.join("system/rust-dos/rust-dos.conf"), conf).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("game.m3u"))), "B: has the same disks");
    run(120);
    let disks = with(|fe| fe.disks).expect("disk control");
    unsafe {
        assert_eq!((disks.get_num_images)(), 2);
        type_text("REMOUNT A B\r");
        run(60);
        assert_eq!((disks.get_num_images)(), 2, "on B: now");
        assert!((disks.set_eject_state)(true));
        assert!((disks.set_image_index)(1));
        assert!((disks.set_eject_state)(false));
        assert_eq!((disks.get_image_index)(), 1);
    }
    stop();
}

/// The formatted floppies `names` in `dir`, as MAKEIMG makes them.
fn floppies(dir: &Path, names: &[&str]) {
    let preset = rust_dos::makeimg::preset("fd_1440kb");
    let spec = rust_dos::makeimg::ImageSpec { preset, ..Default::default() };
    let floppy = rust_dos::makeimg::plan(&spec).unwrap();
    for name in names {
        rust_dos::makeimg::write(&dir.join(name), &floppy, true).unwrap();
    }
}

/// An ISO 9660 disc with nothing in its root directory.
fn empty_iso() -> Vec<u8> {
    let both = |n: u32| [n.to_le_bytes(), n.to_be_bytes()].concat();
    let record = |name: u8| {
        let mut r = vec![34, 0];
        r.extend(both(18));
        r.extend(both(2048));
        r.extend([99, 1, 1, 0, 0, 0, 0, 2, 0, 0, 1, 0, 0, 1, 1, name]);
        r
    };
    let mut iso = vec![0; 20 * 2048];
    iso[16 * 2048..][..7].copy_from_slice(b"\x01CD001\x01");
    iso[16 * 2048 + 80..][..8].copy_from_slice(&both(20));
    iso[16 * 2048 + 128..][..4].copy_from_slice(&[0, 8, 8, 0]);
    iso[16 * 2048 + 156..][..34].copy_from_slice(&record(0));
    iso[17 * 2048..][..7].copy_from_slice(b"\xFFCD001\x01");
    iso[18 * 2048..][..68].copy_from_slice(&[record(0), record(1)].concat());
    iso
}

/// The names of the disk control's images, and which is in.
fn disk_list() -> (Vec<String>, u32) {
    let disks = with(|fe| fe.disks).expect("disk control");
    let label = |i| unsafe {
        let mut label = [0 as c_char; 64];
        assert!((disks.get_image_label)(i, label.as_mut_ptr(), label.len()));
        CStr::from_ptr(label.as_ptr()).to_str().unwrap().to_string()
    };
    unsafe { ((0..(disks.get_num_images)()).map(label).collect(), (disks.get_image_index)()) }
}

/// Open the drive, pick the disk `index` and close it, as a frontend does.
fn pick_disk(index: u32) -> bool {
    let disks = with(|fe| fe.disks).expect("disk control");
    unsafe {
        (disks.set_eject_state)(true)
            && (disks.set_image_index)(index)
            && (disks.set_eject_state)(false)
    }
}

/// Add the image `path` and put it in, as RetroArch's *Load New Disc* does.
fn load_new_disk(path: &Path) -> bool {
    let disks = with(|fe| fe.disks).expect("disk control");
    let path = CString::new(path.to_string_lossy().as_bytes()).unwrap();
    let info = retro_game_info {
        path: path.as_ptr(),
        data: ptr::null(),
        size: 0,
        meta: ptr::null(),
    };
    unsafe {
        assert!((disks.set_eject_state)(true));
        assert!((disks.add_image_index)());
        let index = (disks.get_num_images)() - 1;
        (disks.replace_image_index)(index, &info)
            && (disks.set_image_index)(index)
            && (disks.set_eject_state)(false)
    }
}

/// The disk control had no disks but a playlist's: those that a profile
/// lists in its `[drives]` changed only with Ctrl+F4 (#5604).
#[test]
fn the_disks_of_a_profile_change_through_disk_control() {
    let dir = scratch("disks-profile");
    floppies(&dir, &["a1.img", "a2.img", "b1.img", "b2.img", "b3.img"]);
    let file = dir.join("Marker.conf");
    let drives = "A=\"a1.img\" \"a2.img\" floppy\nB=\"b1.img\" \"b2.img\" floppy\n";
    fs::write(&file, format!("[drives]\nC=\".\"\n{drives}[autoexec]\nC:\n")).unwrap();
    // Typed keys have no colon, and DIR isn't counted as using the drive.
    fs::write(dir.join("USEA.BAT"), "COPY /Y C:\\USEA.BAT A:\\\r\n").unwrap();
    let list = [dir.join("b3.img"), dir.join("a1.img")].map(|p| p.display().to_string());
    let mount = format!("MOUNT A \"{}\" \"{}\" -t floppy\r\n", list[0], list[1]);
    fs::write(dir.join("LIST.BAT"), format!("MOUNT -u A\r\nMOUNT -u B\r\n{mount}")).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&file)));
    run(120);
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let [a, b] = [["a1.img", "a2.img"], ["b1.img", "b2.img"]].map(|list| names(&list));
    assert_eq!(disk_list(), (b.clone(), 0), "the drive mounted last");
    assert!(pick_disk(1));
    assert_eq!(disk_list(), (b.clone(), 1));
    // The drive used last is the one, but not while another is open.
    let disks = with(|fe| fe.disks).unwrap();
    unsafe { assert!((disks.set_eject_state)(true)) };
    type_text("usea\r");
    run(120);
    assert_eq!(disk_list(), (b.clone(), 1), "open");
    unsafe {
        assert!((disks.set_image_index)(0));
        assert!((disks.set_eject_state)(false));
    }
    assert_eq!(disk_list(), (b.clone(), 0), "changed last");
    type_text("usea\r");
    run(120);
    assert_eq!(disk_list(), (a, 0), "used last");
    // An image is added to that drive's list, or picked in the one that has
    // it.
    assert!(load_new_disk(&dir.join("b3.img")));
    assert_eq!(disk_list(), (names(&["a1.img", "a2.img", "b3.img"]), 2));
    assert!(load_new_disk(&dir.join("b2.img")));
    assert_eq!(disk_list(), (b, 1));
    // A list mounted in play counts as those of the profile.
    type_text("list\r");
    run(300);
    assert_eq!(disk_list(), (names(&["b3.img", "a1.img"]), 0));
    stop();
}

/// An image that the frontend loads goes in a drive of its kind, whatever
/// drive's list it is added to.
#[test]
fn a_floppy_loaded_beside_a_list_of_cds_goes_in_its_own_drive() {
    let dir = scratch("disks-kinds");
    floppies(&dir, &["a1.img", "a2.img"]);
    for name in ["d1.iso", "d2.iso"] {
        fs::write(dir.join(name), empty_iso()).unwrap();
    }
    let file = dir.join("Marker.conf");
    let drives = "[drives]\nC=\".\"\nA=\"a1.img\" floppy\nD=\"d1.iso\" \"d2.iso\"\n";
    fs::write(&file, format!("{drives}[autoexec]\nC:\n")).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&file)));
    run(120);
    let cds = vec!["d1.iso".to_string(), "d2.iso".to_string()];
    assert_eq!(disk_list(), (cds.clone(), 0));
    with(|fe| fe.messages.clear());
    assert!(load_new_disk(&dir.join("a2.img")));
    run(2);
    let told = with(|fe| fe.messages.clone());
    assert!(told.len() == 1 && told[0].starts_with("A:"), "{told:?}");
    let floppies = vec!["a1.img".to_string(), "a2.img".to_string()];
    assert_eq!(disk_list(), (floppies.clone(), 1), "changed last");
    // One that doesn't open leaves the lists as they were.
    let cue = "FILE \"none.bin\" BINARY\nTRACK 01 MODE1/2352\nINDEX 01 00:00:00\n";
    fs::write(dir.join("d3.cue"), cue).unwrap();
    assert!(!load_new_disk(&dir.join("d3.cue")));
    assert_eq!(disk_list(), (floppies, 1));
    // Nor does one that is no disk take a place in them.
    assert!(!load_new_disk(&file));
    assert!(load_new_disk(&dir.join("d2.iso")));
    assert_eq!(disk_list(), (cds, 1));
    stop();
}

/// Without any disk, one that the frontend loads goes in the drive it
/// suits, and the next of its kind joins it.
#[test]
fn disks_loaded_at_the_prompt_go_in_their_drives() {
    let dir = scratch("disks-prompt");
    floppies(&dir, &["a1.img", "a2.img"]);
    fs::write(dir.join("d1.iso"), empty_iso()).unwrap();
    start(&dir, &[]);
    assert!(load(None));
    run(60);
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(disk_list(), (names(&[]), 0));
    assert!(load_new_disk(&dir.join("a1.img")));
    assert_eq!(disk_list(), (names(&["a1.img"]), 0));
    assert!(load_new_disk(&dir.join("d1.iso")));
    assert_eq!(disk_list(), (names(&["d1.iso"]), 0));
    assert!(load_new_disk(&dir.join("a2.img")));
    assert_eq!(disk_list(), (names(&["a1.img", "a2.img"]), 1));
    stop();
}

/// A state from before a reset names the disk that the player loaded. The
/// machine after it has only the content's, and refused the state.
#[test]
fn a_state_with_a_loaded_disk_loads_after_a_reset() {
    let dir = scratch("disks-state");
    fs::create_dir_all(dir.join("game")).unwrap();
    floppies(&dir, &["a1.img", "a2.img"]);
    let file = dir.join("game/Marker.conf");
    fs::write(&file, "[drives]\nC=\".\"\nA=\"../a1.img\" floppy\n[autoexec]\nC:\n").unwrap();
    start(&dir, &[]);
    assert!(load(Some(&file)));
    run(60);
    assert!(load_new_disk(&dir.join("a2.img")));
    run(2);
    let names = vec!["a1.img".to_string(), "a2.img".to_string()];
    assert_eq!(disk_list(), (names.clone(), 1));
    let mut state = vec![0u8; retro_serialize_size()];
    let size = state.len();
    assert!(unsafe { retro_serialize(state.as_mut_ptr() as *mut c_void, size) });
    retro_reset();
    run(60);
    assert_eq!(disk_list(), (names[..1].to_vec(), 0));
    let loaded = unsafe { retro_unserialize(state.as_ptr() as *const c_void, size) };
    assert!(loaded, "{:?}", with(|fe| fe.messages.clone()));
    assert_eq!(disk_list(), (names, 1));
    stop();
}

/// The list can change while the frontend has the drive open. The disk
/// picked in it went in by its number, whatever drive had that by then.
#[test]
fn a_disk_picked_from_a_drive_that_is_gone_stays_out_of_the_others() {
    let dir = scratch("disks-gone");
    floppies(&dir, &["a1.img", "a2.img", "b1.img", "b2.img"]);
    let file = dir.join("Marker.conf");
    let drives = "A=\"a1.img\" \"a2.img\" floppy\nB=\"b1.img\" \"b2.img\" floppy\n";
    fs::write(&file, format!("[drives]\nC=\".\"\n{drives}[autoexec]\nC:\n")).unwrap();
    start(&dir, &[]);
    assert!(load(Some(&file)));
    run(120);
    let disks = with(|fe| fe.disks).expect("disk control");
    unsafe {
        assert!((disks.set_eject_state)(true));
        assert!((disks.set_image_index)(1), "of B:");
        type_text("mount -u b\r");
        run(60);
        assert!(!(disks.set_eject_state)(false));
    }
    assert_eq!(disk_list(), (vec!["a1.img".to_string(), "a2.img".to_string()], 0));
    stop();
}

/// The frontend remembers the disk that was in, and says that it can't be
/// put back where the core doesn't.
#[test]
fn a_profile_starts_with_the_disk_that_the_frontend_remembers() {
    let dir = scratch("disks-remembered");
    floppies(&dir, &["a1.img", "a2.img", "b1.img", "b2.img"]);
    let file = dir.join("Marker.conf");
    let drives = "A=\"a1.img\" \"a2.img\" floppy\nB=\"b1.img\" \"b2.img\" floppy\n";
    fs::write(&file, format!("[drives]\nC=\".\"\n{drives}[autoexec]\nC:\n")).unwrap();
    start(&dir, &[]);
    let disks = with(|fe| fe.disks).expect("disk control");
    // The disk control's drive would be B:.
    for (index, name) in [(0, "a1.img"), (1, "a2.img")] {
        let path = CString::new(dir.join(name).to_string_lossy().as_bytes()).unwrap();
        assert!(unsafe { (disks.set_initial_image)(index, path.as_ptr()) });
        assert!(load(Some(&file)));
        let names = vec!["a1.img".to_string(), "a2.img".to_string()];
        assert_eq!(disk_list(), (names, index));
        retro_unload_game();
    }
    retro_deinit();
}

#[test]
fn changed_options_reach_the_machine() {
    let dir = scratch("options");
    start(&dir, &[("rust_dos_aspect", "none")]);
    assert!(load(None));
    run(10);
    assert_eq!(with(|fe| fe.geometry.map(|g| g.aspect_ratio)), Some(640.0 / 400.0));
    with(|fe| {
        fe.variables.insert("rust_dos_aspect".into(), CString::new("4:3").unwrap());
        fe.options_changed = true;
    });
    run(2);
    assert_eq!(with(|fe| fe.geometry.map(|g| g.aspect_ratio)), Some(4.0 / 3.0));
    with(|fe| {
        fe.variables.insert("rust_dos_aspect".into(), CString::new("16:9").unwrap());
        fe.options_changed = true;
    });
    run(2);
    assert_eq!(with(|fe| fe.geometry.map(|g| g.aspect_ratio)), Some(16.0 / 9.0));
    stop();
}

/// Saved from the settings window, the option stood in the profile and
/// over the option from then on.
#[test]
fn an_option_changed_while_a_game_plays_stays_out_of_its_profile() {
    let dir = scratch("options-profile");
    let file = dir.join("Marker.conf");
    // Saving writes the old setting's line anew, which shows that it did.
    let profile = "[game]\nname=Marker\n\n[emulator]\nvoodoo_renderer=software\n\n\
                   [drives]\nC=\".\"\n\n[autoexec]\nC:\n";
    fs::write(&file, profile).unwrap();
    start(&dir, &[("rust_dos_aspect", "none")]);
    assert!(load(Some(&file)));
    run(60);
    with(|fe| {
        let aspect = CString::new("4:3").unwrap();
        fe.variables.insert("rust_dos_aspect".into(), aspect);
        fe.options_changed = true;
    });
    run(2);
    let keyboard = with(|fe| fe.keyboard).expect("the core takes the keyboard");
    for (keycode, modifiers) in [(key::F12, RETROKMOD_CTRL), (key::F2, 0)] {
        unsafe { keyboard(true, keycode, 0, modifiers) };
        run(2);
        unsafe { keyboard(false, keycode, 0, modifiers) };
        run(2);
    }
    stop();
    let saved = fs::read_to_string(&file).unwrap();
    assert_eq!(saved, profile.replace("voodoo_renderer", "renderer"));
}

/// Run `frames`, each with its sound buffer `fill` percent full before it
/// and `wait` spent in the frontend after it.
fn run_with_sound(frames: usize, fill: u32, wait: std::time::Duration) {
    if with(|fe| fe.sound_status).is_none() {
        run(1);
    }
    let status = with(|fe| fe.sound_status).expect("the core asks for the sound buffer's level");
    for _ in 0..frames {
        unsafe { status(true, fill, fill < 25) };
        retro_run();
        std::thread::sleep(wait);
    }
}

/// Run-ahead's second instance of the core asks for the sound buffer's level
/// too, and RetroArch tells the one that asked last. The one that plays,
/// whose state the other gets, asks again.
#[test]
fn the_sound_buffer_s_level_comes_back_from_run_ahead_s_second_instance() {
    let dir = scratch("sound-level");
    let file = dir.join("Marker.conf");
    let profile = "[game]\nname=Marker\n\n[emulator]\ncycles=auto 2000-8000\n\n\
                   [drives]\nC=\".\"\n\n[autoexec]\nC:\n";
    fs::write(&file, profile).unwrap();
    start(&dir, &[("rust_dos_cycles", "default")]);
    assert!(load(Some(&file)));
    let save = || {
        let mut state = vec![0u8; retro_serialize_size()];
        assert!(unsafe { retro_serialize(state.as_mut_ptr() as *mut c_void, state.len()) });
    };
    with(|fe| fe.state_context = RETRO_SAVESTATE_CONTEXT_RUNAHEAD_SAME_BINARY);
    run_with_sound(1, 60, std::time::Duration::ZERO);
    // The frontend has the second instance's from here on.
    with(|fe| fe.sound_status = None);
    save();
    assert!(with(|fe| fe.sound_status).is_none(), "it was told in this frame");
    run(1);
    save();
    assert!(with(|fe| fe.sound_status).is_some());
    with(|fe| fe.state_context = RETRO_SAVESTATE_CONTEXT_NORMAL);
    stop();
}

/// Without a range, nothing goes by the sound buffer's level, and the core
/// doesn't ask for it: that costs a slow device time in each frame.
#[test]
fn plain_auto_does_not_ask_for_the_sound_buffer_s_level() {
    let dir = scratch("sound-level-auto");
    start(&dir, &[("rust_dos_cycles", "auto")]);
    assert!(load(None));
    run(60);
    assert!(with(|fe| fe.sound_status).is_none());
    stop();
}

/// A profile's speed range counts with the CPU speed option at its
/// default. The speed held in the game is kept in the save folder, also
/// when the content starts again, and a frontend that is late lowers it.
#[test]
fn a_profile_s_speed_range_holds_what_the_host_does() {
    let dir = scratch("speed-range");
    let profile = "[game]\nname=Marker\n\n[emulator]\ncycles=auto 2000-8000\n\n\
                   [drives]\nC=\".\"\n\n[autoexec]\nC:\n";
    let file = dir.join("Marker.conf");
    fs::write(&file, profile).unwrap();
    start(&dir, &[("rust_dos_cycles", "default")]);
    let ms = std::time::Duration::from_millis;
    let held = || {
        let text = fs::read_to_string(dir.join("saves/rust-dos/held-speeds")).unwrap_or_default();
        let game = text.lines().find(|line| !line.starts_with('#'))?;
        let speed = game.split_once('=')?.1.split(' ').next()?;
        speed.parse::<u32>().ok()
    };
    assert!(load(Some(&file)));
    // Half a minute of play: enough to remember.
    run_with_sound(2400, 60, ms(0));
    retro_reset();
    assert_eq!(held(), Some(8000), "a host that has the time");
    retro_unload_game();
    assert_eq!(held(), Some(8000), "a start that was over at once");

    // The frontend's own work leaves the core too little: each takes 10 ms
    // of a frame, and the speed goes under what was held.
    assert!(load(Some(&file)));
    run_with_sound(120, 60, ms(0));
    with(|fe| fe.work = ms(10));
    run_with_sound(240, 5, ms(10));
    let late = speed().expect("a game plays");
    assert!((2000..8000).contains(&late), "{late}");
    stop();
}

#[test]
fn a_profile_s_windows_settings_reach_the_machine() {
    let dir = scratch("profile-win32");
    fs::write(dir.join("MARKER.COM"), MARKER).unwrap();
    // Settings of the built-in Windows that differ from the defaults. The
    // desktop is 1024x768, since 98 SE alone would make it 800x600.
    let profile = "[game]\nname=Marker\nwindows=builtin\n\n[emulator]\nwindows_version=98se\n\
        windows_color_depth=16\nwindows_resolution=1024x768\n\n[drives]\nC=\".\"\n\n[autoexec]\nC:\nMARKER\n";
    fs::write(dir.join("Marker.conf"), profile).unwrap();
    start(&dir, &[]);
    assert!(load(None));
    run(2);
    let defaults = win32_setup().unwrap();
    stop();
    start(&dir, &[]);
    assert!(load(Some(&dir.join("Marker.conf"))));
    run(120);
    assert_eq!(map_word(0x320), Some(0xBEEF), "the game runs");
    let setup = win32_setup().unwrap();
    assert_eq!(setup, "Win98Se HighColor Xga", "the defaults are {defaults}");
    assert_ne!(setup, defaults);
    stop();
}

#[test]
fn exit_at_the_prompt_ends_the_content() {
    let dir = scratch("exit");
    start(&dir, &[]);
    assert!(load(None));
    run(60);
    type_text("EXIT\r");
    run(30);
    assert!(with(|fe| fe.shutdown));
    stop();
}


/// A test frontend with a VFS over `dir/vfs`, where `test://` paths are.
fn with_vfs(dir: &Path) -> PathBuf {
    let root = dir.join("vfs");
    fs::create_dir_all(&root).unwrap();
    with(|fe| fe.vfs_root = Some(root.clone()));
    root
}

#[test]
fn a_folder_the_frontend_keeps_is_c() {
    let dir = scratch("vfs-folder");
    let root = with_vfs(&dir);
    fs::create_dir_all(root.join("Game")).unwrap();
    fs::write(root.join("Game/MARKER.COM"), MARKER).unwrap();
    fs::write(root.join("Game/README.TXT"), "read me").unwrap();
    fs::write(
        root.join("Game/rust-dos.conf"),
        "[game]\noverlay=false\n[autoexec]\nECHO hello>NEW.TXT\nREN NEW.TXT DONE.TXT\nMD SUB\nCOPY DONE.TXT SUB\\COPY.TXT\nDEL README.TXT\nMARKER\n",
    )
    .unwrap();
    start(&dir, &[]);
    assert!(load(Some(Path::new("test://Game"))));
    run(600);
    assert_eq!(map_word(0x320), Some(0xBEEF), "the game runs");
    let game = root.join("Game");
    assert_eq!(fs::read_to_string(game.join("DONE.TXT")).unwrap().trim(), "hello");
    assert!(!game.join("NEW.TXT").exists(), "renamed by copying");
    assert_eq!(fs::read_to_string(game.join("SUB/COPY.TXT")).unwrap().trim(), "hello");
    assert!(!game.join("README.TXT").exists());
    assert!(with(|fe| fe.vfs_calls) > 0);
    stop();
}

#[test]
fn a_disk_image_the_frontend_keeps_is_read_and_written() {
    let dir = scratch("vfs-image");
    let root = with_vfs(&dir);
    let spec = rust_dos::makeimg::ImageSpec { preset: rust_dos::makeimg::preset("fd_1440kb"), ..Default::default() };
    let floppy = rust_dos::makeimg::plan(&spec).unwrap();
    rust_dos::makeimg::write(&root.join("disk.img"), &floppy, true).unwrap();
    let before = fs::read(root.join("disk.img")).unwrap();
    fs::create_dir_all(dir.join("system/rust-dos")).unwrap();
    fs::write(dir.join("system/rust-dos/rust-dos.conf"), "[autoexec]\nECHO X>A:\\T.TXT\n").unwrap();
    start(&dir, &[]);
    assert!(load(Some(Path::new("test://disk.img"))));
    run(300);
    assert!(with(|fe| fe.vfs_calls) > 0);
    stop();
    let after = fs::read(root.join("disk.img")).unwrap();
    assert_eq!(after.len(), before.len());
    assert!(after != before, "the file is on the disk");
}

#[test]
fn an_archive_the_frontend_keeps_is_read_where_it_is() {
    let dir = scratch("vfs-zip");
    let root = with_vfs(&dir);
    fs::write(root.join("Marker Game.zip"), zip(&[("MARKER.COM", MARKER)])).unwrap();
    start(&dir, &[]);
    assert!(load(Some(Path::new("test://Marker Game.zip"))));
    run(180);
    assert_eq!(map_word(0x320), Some(0xBEEF), "the game runs");
    assert!(!dir.join("saves/rust-dos/games/marker-game").exists(), "not unpacked");
    let profile = fs::read_to_string(dir.join("saves/rust-dos/games/marker-game.conf")).unwrap();
    assert!(profile.contains("C=\"test://Marker Game.zip\""), "{}", profile);
    stop();
}

/// A rust-dos.conf in the content's folder can have come with the game:
/// its commands mount what is in that folder and nothing else.
#[test]
fn a_configuration_beside_the_content_mounts_only_its_own_folder() {
    let dir = scratch("content-conf");
    for folder in ["game/cd", "outside"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    fs::write(dir.join("game/MARKER.COM"), MARKER).unwrap();
    fs::write(dir.join("game/cd/IN.TXT"), "x").unwrap();
    fs::write(dir.join("outside/OUT.TXT"), "x").unwrap();
    let conf = format!(
        "[autoexec]\nMOUNT D \"{}\"\nMOUNT E \"{}\"\n\
         IF EXIST D:\\IN.TXT COPY D:\\IN.TXT C:\\D.TXT\n\
         IF EXIST E:\\OUT.TXT COPY E:\\OUT.TXT C:\\E.TXT\n",
        dir.join("game/cd").display(),
        dir.join("outside").display()
    );
    fs::write(dir.join("game/rust-dos.conf"), conf).unwrap();
    start(&dir, &[]);
    // A frontend set to look for system files beside the content.
    let system = dir.join("game");
    with(|fe| fe.system = CString::new(system.to_string_lossy().as_bytes()).unwrap());
    assert!(load(Some(&dir.join("game/MARKER.COM"))));
    run(180);
    assert_eq!(map_word(0x320), Some(0xBEEF), "the game runs");
    stop();
    assert!(made(&dir, "D.TXT"), "its own folder is mounted");
    assert!(!made(&dir, "E.TXT"));
}

/// Whether a file called `name` is anywhere under `dir`.
fn made(dir: &Path, name: &str) -> bool {
    fs::read_dir(dir).unwrap().flatten().any(|entry| match entry.path().is_dir() {
        true => made(&entry.path(), name),
        false => entry.file_name() == name,
    })
}
