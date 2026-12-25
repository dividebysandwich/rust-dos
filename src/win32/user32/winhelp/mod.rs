//! WinHelp: the help viewer WinHelpA opens on a program's .HLP file.
//!
//! Windows runs WINHELP.EXE for it; here the viewer is built in, after
//! Wine's winhlp32 (LGPL-2.1+), whose file reading `hlpfile` ports. Its
//! window (class MS_WINHELP) has Windows 98's menu bar for a Windows
//! 3.1 help file (File, Edit, Bookmark, Options, Help) and a row of
//! buttons, Contents, Back and the browse buttons << and >>, over the
//! topic (MS_WINTOPIC), which scrolls. Of the menus' commands, Exit,
//! Keep Help on Top and Version work; the others are grayed. A click on
//! a jump goes to its topic; a click on a popup link shows its topic in
//! a window of its own (MS_WINPOPUP) until the next click or key.
//!
//! What the viewer keeps is in `Help`, out of save states: a viewer
//! open when a state is saved is an empty window after it is loaded.
//!
//! C:\WINDOWS\WINHELP.EXE and WINHLP32.EXE open a help file in the same
//! viewer, for a command line or a shortcut that names one (`program`).
//!
//! Wine's winhelp.c is under the LGPL 2.1 or later: Copyright 1996 Ulrich
//! Schmid, 2002 Sylvain Petreolle, 2002, 2008 Eric Pouech, 2004 Ken
//! Belleau, 2008 Kirill K. Smirnov.

pub mod hlpfile;
pub mod layout;
pub mod program;

use std::collections::HashMap;

use hlpfile::{HelpFile, Target};
use layout::{Layout, Measure};

use crate::cpu::Cpu;
use crate::win32::gdi32::{self, Rect};
use crate::win32::kernel32;
use crate::win32::nls;
use crate::win32::task::{self, Next, Task};
use crate::win32::user32::{
    DLL, address_of, bytes_at, current_tid, defwnd, paint, string_at, text, user,
};

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const CW_USEDEFAULT: u32 = 0x8000_0000;
const SW_SHOWNORMAL: u32 = 1;
const SW_SHOWNA: u32 = 8;
const SW_RESTORE: u32 = 9;
const SB_VERT: u32 = 1;
const SIF_RANGE: u32 = 0x01;
const SIF_PAGE: u32 = 0x02;
const SIF_POS: u32 = 0x04;
const SIF_DISABLENOSCROLL: u32 = 0x08;
const COLOR_WINDOW: u32 = 5;
const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const MB_OK: u32 = 0x0000;
const MB_ICONINFORMATION: u32 = 0x0040;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_SETFOCUS: u32 = 0x0007;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_KEYDOWN: u32 = 0x0100;
const WM_COMMAND: u32 = 0x0111;
const WM_VSCROLL: u32 = 0x0115;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_CAPTURECHANGED: u32 = 0x0215;
const MA_NOACTIVATE: u32 = 3;
const HTCLIENT: u32 = 1;

const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_BACK: u32 = 0x08;

/// WinHelpA's commands.
const HELP_CONTEXT: u32 = 0x0001;
const HELP_QUIT: u32 = 0x0002;
const HELP_CONTENTS: u32 = 0x0003;
const HELP_SETCONTENTS: u32 = 0x0005;
const HELP_CONTEXTPOPUP: u32 = 0x0008;
const HELP_COMMAND: u32 = 0x0102;
const HELP_HELPONHELP: u32 = 0x0004;
const HELP_SETPOPUP_POS: u32 = 0x000D;
const HELP_WM_HELP: u32 = 0x000C;
const HELP_KEY: u32 = 0x0101;
const HELP_PARTIALKEY: u32 = 0x0105;
/// The flag a training card's call adds to its command.
const HELP_TCARD: u32 = 0x8000;

/// The viewer's classes, as the system's classes register them.
pub const FRAME_CLASS: &str = "MS_WINHELP";
pub const TOPIC_CLASS: &str = "MS_WINTOPIC";
pub const POPUP_CLASS: &str = "MS_WINPOPUP";

/// The application the viewer's windows belong to for WM_ACTIVATEAPP,
/// in place of a thread id. On Windows the viewer is WINHLP32.EXE, a
/// program of its own, so a program whose window gives the activation to
/// the viewer's gets WM_ACTIVATEAPP, with the viewer's thread in lParam,
/// and DirectDraw gives up the screen of a program in exclusive mode
/// (#3220). The built-in viewer makes its windows on the caller's thread,
/// so `input::app_of` tells them apart by this. No thread has this id.
pub const APP: u32 = 0xFFFF_4850;

/// Whether `hwnd` is the viewer's frame or its popup.
///
/// Only the system's classes are the viewer's. A copy of the real
/// WINHLP32.EXE registers MS_WINHELP itself, and is a program like any
/// other, whose accelerators work.
pub fn is_viewer_frame(state: &super::State, hwnd: u32) -> bool {
    state
        .window(hwnd)
        .and_then(|w| state.classes.get(w.class as usize)?.as_ref())
        .is_some_and(|c| c.system && (c.name == FRAME_CLASS || c.name == POPUP_CLASS))
}

/// Whether `hwnd` is a top-level window of the viewer: its frame, a
/// popup, or a window that one of them owns, such as the message box of
/// Version Information, which is WINHLP32's on Windows too.
pub fn is_viewer_window(state: &super::State, hwnd: u32) -> bool {
    let mut h = hwnd;
    // A chain of owners has no loop, but each step is a window more.
    for _ in 0..=state.windows.len() {
        let Some(w) = state.window(h) else {
            return false;
        };
        if is_viewer_frame(state, h) {
            return true;
        }
        h = w.owner;
    }
    false
}

/// The buttons: label and command, in order, and their size.
const BUTTONS: [&str; 4] = ["&Contents", "&Back", "&<<", "&>>"];
const ID_CONTENTS: u32 = 1;
const ID_BACK: u32 = 2;
const ID_PREVIOUS: u32 = 3;
const ID_NEXT: u32 = 4;
const ID_TOPIC: u32 = 100;
/// The menu bar's commands.
const ID_OPEN: u32 = 1101;
const ID_PRINT: u32 = 1102;
const ID_EXIT: u32 = 1103;
const ID_COPY: u32 = 1201;
const ID_ANNOTATE: u32 = 1202;
const ID_DEFINE: u32 = 1301;
/// Keep Help on Top's choices, in their order.
const ID_ON_TOP_DEFAULT: u32 = 1401;
const ID_ON_TOP: u32 = 1402;
const ID_NOT_ON_TOP: u32 = 1403;
const ID_HISTORY: u32 = 1404;
const ID_FONT_SMALL: u32 = 1405;
const ID_FONT_NORMAL: u32 = 1406;
const ID_FONT_LARGE: u32 = 1407;
const ID_SYSTEM_COLORS: u32 = 1408;
const ID_VERSION: u32 = 1501;
const BUTTON_WIDTH: i32 = 64;
const BUTTON_HEIGHT: i32 = 22;
/// The height of the row of buttons.
const BAR: i32 = BUTTON_HEIGHT + 6;
/// The space around a topic's text.
const MARGIN: i32 = 6;
/// The width a popup's text is laid out in.
const POPUP_WIDTH: i32 = 360;
/// A jump's colour.
const GREEN: u32 = 0x00_8000;
/// The cursor over a link.
const IDC_HAND: u32 = 32649;

/// The viewer task's kinds, its first variable.
const K_OPEN: u32 = 0;
const K_SHOW: u32 = 1;
const K_PAINT: u32 = 2;
const K_SIZE: u32 = 3;
const K_SCROLL: u32 = 4;
const K_POPUP: u32 = 5;
const K_CLOSE_POPUP: u32 = 6;
const K_QUIT: u32 = 7;
const K_FOCUS: u32 = 8;
const K_ON_TOP: u32 = 9;
const K_VERSION: u32 = 10;
const K_REVEAL: u32 = 11;

/// The viewer's timer that shows its window and brings it to the front,
/// with the ShowWindow command added to the id. WinHelpA sets it, so
/// that the window comes up a while after the call, once the caller
/// waits for its messages, as WINHLP32's does on Windows 98 SE.
/// WINHLP32 is a program of its own, which has to start, or to take the
/// request, before it shows the window, so the window goes in front of
/// the caller's even when the caller raises and activates its own after
/// the call. Interstate '76's setup does that once it is back from its
/// Help button's handler, after one more pass of its message loop. A
/// timer's message comes only when the queue has no other but the
/// caller's WM_PAINT (`is_in_viewer`), and not before REVEAL_DELAY. The
/// delay is a guess at how long WINHLP32 takes to start, not a
/// measurement. A window another thread made is shown inside WinHelpA
/// (`show_step`). The ids fit in 16 bits, since a Win16 caller's message
/// loop keeps only those of a WM_TIMER's wParam.
const REVEAL_TIMER: u32 = 0x5200;
const REVEAL_DELAY: u32 = 100;
const WM_TIMER: u32 = 0x0113;

/// Whether the window `hwnd` is in the viewer: its frame, its popup, a
/// window that one of them owns or a child of one. On Windows the viewer
/// is a program of its own, whose windows show in front of a caller that
/// always paints too (fixtures/probe-winhelp-busy-caller). Here the caller's
/// message queue gives these windows' WM_PAINTs and timers before the
/// caller's own WM_PAINTs (`message::take_message`). The viewer is told by
/// its class: a loaded state has its windows and their timers, but no
/// `Viewer`.
pub(super) fn is_in_viewer(state: &super::State, hwnd: u32) -> bool {
    is_viewer_window(state, state.top_level(hwnd))
}

/// The first window in the viewer that the thread `tid` has to paint.
pub(super) fn window_to_paint(state: &super::State, tid: u32) -> Option<u32> {
    let mut viewers = state
        .top_levels()
        .into_iter()
        .filter(|&h| is_viewer_window(state, h));
    viewers.find_map(|h| super::message::paint_window(state, tid, h))
}

/// The scratch space of the task: strings, a PAINTSTRUCT, a SCROLLINFO.
const SCRATCH: u32 = 256;
const S_TEXT: u32 = 32;
const S_INFO: u32 = 160;

/// What the viewer keeps.
#[derive(Debug, Default)]
pub struct Help {
    pub viewer: Option<Viewer>,
    /// Where HELP_SETPOPUP_POS put the next popup, on the screen.
    popup_at: Option<(i32, i32)>,
}

/// The open viewer.
#[derive(Debug)]
pub struct Viewer {
    frame: u32,
    topic: u32,
    popup: u32,
    path: String,
    file: HelpFile,
    page: usize,
    /// The topic Contents goes to, if the program set one.
    contents: Option<usize>,
    /// The topics shown before, for Back.
    history: Vec<usize>,
    scroll: i32,
    layout: Layout,
    /// The width the topic was laid out in.
    width: i32,
    popup_layout: Layout,
    /// The fonts of the file's fonts, made when they are first used.
    fonts: Vec<u32>,
    /// The pictures, read when first shown.
    pictures: HashMap<u16, Option<Shown>>,
}

/// A picture read for showing: its size, and where its packed DIB and
/// the bits after the DIB's header are in memory.
#[derive(Clone, Copy, Debug)]
struct Shown {
    width: i32,
    height: i32,
    at: u32,
    bits: u32,
}

fn viewer(cpu: &mut Cpu) -> Option<&mut Viewer> {
    user(cpu).help.viewer.as_mut()
}

/// The file `name`, read whole.
fn read_file(cpu: &mut Cpu, name: &str) -> Option<Vec<u8>> {
    let at = kernel32::alloc_pages(cpu, name.len() as u32 + 1)?;
    let mut bytes = name.as_bytes().to_vec();
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
    let read = kernel32::read_whole_file(cpu, at);
    kernel32::free_pages(cpu, at);
    let (data, size) = read??;
    let mut out = vec![0u8; size as usize];
    cpu.bus.guest_read_bytes(data, &mut out);
    kernel32::free_pages(cpu, data);
    Some(out)
}

/// WinHelpA(hwnd, file, command, data).
pub fn win_help(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (file, command, data) = (args[1], args[2] & !HELP_TCARD, args[3]);
    if command == HELP_QUIT {
        return match viewer(cpu) {
            Some(v) if v.frame != 0 => {
                let frame = v.frame;
                task::start(cpu, task::WINHELP, vec![K_QUIT, frame], 0)
            }
            _ => Some(1),
        };
    }
    // HELP_SETPOPUP_POS only places the next popup: it shows nothing.
    if command == HELP_SETPOPUP_POS {
        user(cpu).help.popup_at = Some((data as i16 as i32, (data >> 16) as i16 as i32));
        return Some(1);
    }
    if matches!(command, HELP_COMMAND | HELP_HELPONHELP) {
        return Some(1);
    }
    let name = if file == 0 {
        None
    } else {
        string_at(cpu, file)
    };
    let Some(name) = name else {
        return Some(0);
    };
    // "file>window" names a window of the file's.
    let name = name.split('>').next().unwrap_or("").trim().to_string();
    let loaded = viewer(cpu).is_some_and(|v| v.path.eq_ignore_ascii_case(&name));
    if !loaded {
        let Some(data) = read_file(cpu, &name) else {
            return Some(0);
        };
        let Ok(help) = HelpFile::parse(data) else {
            return Some(0);
        };
        let old = user(cpu).help.viewer.take();
        let (frame, topic, popup) = old
            .as_ref()
            .map_or((0, 0, 0), |v| (v.frame, v.topic, v.popup));
        if let Some(old) = old {
            free(cpu, old);
        }
        user(cpu).help.viewer = Some(Viewer {
            frame,
            topic,
            popup,
            path: name,
            fonts: vec![0; help.fonts.len()],
            file: help,
            page: 0,
            contents: None,
            history: Vec::new(),
            scroll: 0,
            layout: Layout::default(),
            width: -1,
            popup_layout: Layout::default(),
            pictures: HashMap::new(),
        });
    }
    // HELP_KEY and HELP_PARTIALKEY name a keyword of the file's index.
    let keyword = match command {
        HELP_KEY | HELP_PARTIALKEY if data != 0 => bytes_at(cpu, data),
        _ => None,
    };
    let acp = nls::ansi(cpu);
    let v = viewer(cpu)?;
    let contents = v.contents.unwrap_or_else(|| v.file.contents());
    let page = match command {
        HELP_CONTEXT => v.file.page_by_map(data).unwrap_or(contents),
        // The keyword's topic. WinHelp offers a keyword of several
        // topics, or one it doesn't have, in its Search dialog, which
        // the viewer lacks: it shows the first topic, or the contents.
        HELP_KEY | HELP_PARTIALKEY => keyword
            .and_then(|k| {
                let lower = |b| text::ansi_case(acp, b, false);
                v.file.pages_by_keyword(&k, lower).first().copied()
            })
            .unwrap_or(contents),
        HELP_CONTEXTPOPUP => {
            let page = v.file.page_by_map(data).unwrap_or(contents);
            return show_popup(cpu, page);
        }
        HELP_WM_HELP => {
            // `data` is the program's list of control ids and their
            // context numbers, ended by a 0; the window is the control.
            let id = user(cpu).window(args[0]).map_or(0, |w| w.id);
            let number = (0..1024)
                .map(|i| {
                    let at = data.wrapping_add(i * 8);
                    (cpu.bus.guest_read_32(at), cpu.bus.guest_read_32(at + 4))
                })
                .take_while(|&(c, _)| c != 0)
                .find(|&(c, _)| c == id)
                .map(|(_, n)| n);
            let v = viewer(cpu)?;
            return match number.and_then(|n| v.file.page_by_map(n)) {
                Some(page) => show_popup(cpu, page),
                None => Some(1),
            };
        }
        HELP_SETCONTENTS => {
            v.contents = v.file.page_by_map(data);
            // A file new to the open window shows its contents there:
            // the topic it showed was the old file's.
            if loaded || v.frame == 0 {
                return Some(1);
            }
            v.contents.unwrap_or_else(|| v.file.contents())
        }
        _ => contents,
    };
    if loaded && v.page != page {
        let old = v.page;
        v.history.push(old);
    }
    v.page = page;
    v.scroll = 0;
    v.width = -1;
    let kind = if v.frame == 0 { K_OPEN } else { K_SHOW };
    // Another file in the open viewer: its window takes the file's title.
    let retitle = !loaded as u32;
    task::start(cpu, task::WINHELP, vec![kind, 0, retitle], SCRATCH)
}

/// Show the topic `page` in a popup, where HELP_SETPOPUP_POS put it or
/// at the mouse.
fn show_popup(cpu: &mut Cpu, page: usize) -> Option<u32> {
    let (x, y) = match user(cpu).help.popup_at.take() {
        Some(at) => at,
        None => user(cpu).input.cursor,
    };
    let vars = vec![K_POPUP, page as u32, x as u32, y as u32];
    task::start(cpu, task::WINHELP, vars, SCRATCH)
}

/// Give back what the viewer `v` made.
fn free(cpu: &mut Cpu, v: Viewer) {
    for font in v.fonts {
        if font != 0 {
            gdi32::delete_object(cpu, &[font]);
        }
    }
    for p in v.pictures.into_values().flatten() {
        kernel32::free_pages(cpu, p.at);
    }
}

/// lfHeight of a font of `half_points`, at 96 pixels an inch and rounded:
/// Windows 98 SE's WinHelp draws text of 14 points 19 pixels to the em. A
/// font without a size, as the links in the help of Activision's Atari
/// 2600 Action Pack have, gets lfHeight 0, GDI's default height, as wide
/// as Windows draws them (#5254, fixtures/probe-winhelp-font-size).
fn font_height(half_points: u8) -> i32 {
    match half_points {
        0 => 0,
        n => -((n as i32 * 2 + 1) / 3),
    }
}

/// The font of the file's font `n`, made if it isn't yet.
fn font(cpu: &mut Cpu, n: u16) -> u32 {
    let Some(v) = viewer(cpu) else {
        return 0;
    };
    let n = n as usize;
    if let Some(&f) = v.fonts.get(n)
        && f != 0
    {
        return f;
    }
    let Some(f) = v.file.fonts.get(n).cloned() else {
        return 0;
    };
    // The faces Windows 98 substitutes for Windows 3.0's.
    let face = match f.face.to_ascii_lowercase().as_str() {
        "helv" => "MS Sans Serif",
        "helvetica" => "Arial",
        "tms rmn" => "MS Serif",
        "times" => "Times New Roman",
        _ => f.face.as_str(),
    };
    let family = match f.family {
        1 => 0x30,
        2 => 0x10,
        3 => 0x20,
        4 => 0x40,
        5 => 0x50,
        _ => 0,
    };
    let height = font_height(f.half_points);
    let weight = if f.bold { 700 } else { 400 };
    let mut log = gdi32::font::logfont(height, 0, weight, 0, family, face);
    log[20] = f.italic as u8;
    log[21] = f.underline as u8;
    log[22] = f.strike as u8;
    let handle = gdi32::add(
        cpu,
        gdi32::Kind::Font {
            font: gdi32::Font { log },
        },
    );
    if let Some(v) = viewer(cpu)
        && let Some(slot) = v.fonts.get_mut(n)
    {
        *slot = handle;
    }
    handle
}

/// Measuring text on a DC in the file's fonts.
struct Gdi<'a> {
    cpu: &'a mut Cpu,
    hdc: u32,
}

impl Measure for Gdi<'_> {
    fn width(&mut self, n: u16, text: &[u8]) -> i32 {
        let f = font(self.cpu, n);
        gdi32::dc::select_object(self.cpu, &[self.hdc, f]);
        gdi32::font::text_extent(self.cpu, self.hdc, text).map_or(0, |e| e.0)
    }

    fn height(&mut self, n: u16) -> (i32, i32) {
        let f = font(self.cpu, n);
        gdi32::dc::select_object(self.cpu, &[self.hdc, f]);
        gdi32::font::metrics(self.cpu, self.hdc).map_or((16, 13), |m| (m.height, m.ascent))
    }
}

/// The picture `n`, its DIB put in memory the first time.
fn picture(cpu: &mut Cpu, n: u16) -> Option<Shown> {
    let v = viewer(cpu)?;
    if let Some(p) = v.pictures.get(&n) {
        return *p;
    }
    let white = 0xFF_FFFF;
    let read = v.file.picture(n, white).and_then(|p| {
        let at = kernel32::alloc_pages(cpu, p.dib.len() as u32)?;
        cpu.bus.guest_write_bytes(at, &p.dib);
        let colors = p
            .dib
            .get(32..36)
            .map_or(0, |c| u32::from_le_bytes(c.try_into().unwrap_or([0; 4])));
        Some(Shown {
            width: p.width,
            height: p.height,
            at,
            bits: at + 40 + 4 * colors,
        })
    });
    viewer(cpu)?.pictures.insert(n, read);
    read
}

/// Lay the topic of page `page` out `width` wide, measuring with a DC
/// of `hwnd`.
fn lay_out(cpu: &mut Cpu, hwnd: u32, page: usize, width: i32) -> Layout {
    let Some(v) = viewer(cpu) else {
        return Layout::default();
    };
    let pars = v.file.paragraphs(page);
    let hdc = paint::get_dc(cpu, &[hwnd]).unwrap_or(0);
    if hdc == 0 {
        return Layout::default();
    }
    let first = font(cpu, 0);
    let old = gdi32::dc::select_object(cpu, &[hdc, first]).unwrap_or(0);
    let sizes = |cpu: &mut Cpu, n: u16| picture(cpu, n).map(|p| (p.width, p.height));
    let mut known: HashMap<u16, Option<(i32, i32)>> = HashMap::new();
    for par in &pars {
        for item in &par.items {
            if let hlpfile::Item::Picture(n, _) = item {
                known.entry(*n).or_insert_with(|| sizes(cpu, *n));
            }
        }
    }
    let mut measure = Gdi { cpu, hdc };
    let l = layout::layout(&pars, width, MARGIN, &mut measure, &mut |n| {
        known.get(&n).copied().flatten()
    });
    if old != 0 {
        gdi32::dc::select_object(cpu, &[hdc, old]);
    }
    paint::release_dc(cpu, &[hwnd, hdc]);
    l
}

/// The client size of `hwnd`.
fn client(cpu: &mut Cpu, hwnd: u32) -> (i32, i32) {
    user(cpu)
        .window(hwnd)
        .map_or((0, 0), |w| (w.client.width(), w.client.height()))
}

/// Lay the topic shown out again if the topic window's width changed,
/// and keep the scroll position in range.
fn refresh(cpu: &mut Cpu) {
    let Some(v) = viewer(cpu) else {
        return;
    };
    let (topic, page, laid) = (v.topic, v.page, v.width);
    let (w, h) = client(cpu, topic);
    // A minimized window has no width to lay the topic out in.
    if w != laid && w > 0 {
        let l = lay_out(cpu, topic, page, w);
        let Some(v) = viewer(cpu) else {
            return;
        };
        v.layout = l;
        v.width = w;
    }
    let Some(v) = viewer(cpu) else {
        return;
    };
    let most = (v.layout.height - h).max(0);
    v.scroll = v.scroll.clamp(0, most);
}

/// Write the topic's SCROLLINFO at `at` for SetScrollInfo.
fn scroll_info(cpu: &mut Cpu, at: u32) {
    let (topic, height, scroll) =
        viewer(cpu).map_or((0, 0, 0), |v| (v.topic, v.layout.height, v.scroll));
    let (_, h) = client(cpu, topic);
    let mask = SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL;
    let words = [
        28,
        mask,
        0,
        height.max(1) as u32 - 1,
        h.max(0) as u32,
        scroll as u32,
        0,
    ];
    for (i, w) in words.iter().enumerate() {
        cpu.bus.guest_write_32(at + i as u32 * 4, *w);
    }
}

/// Go to the topic `page`: Back comes back to the one shown.
fn go(cpu: &mut Cpu, page: usize) -> Option<u32> {
    let v = viewer(cpu)?;
    if page != v.page {
        let old = v.page;
        v.history.push(old);
    }
    v.page = page;
    v.scroll = 0;
    v.width = -1;
    task::start(cpu, task::WINHELP, vec![K_SHOW, 1], SCRATCH)
}

/// The viewer's task.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        K_OPEN => open_step(cpu, t, value),
        K_SHOW => show_step(cpu, t),
        K_PAINT => paint_step(cpu, t, value),
        K_SIZE => match t.step {
            0 => {
                let topic = viewer(cpu).map_or(0, |v| v.topic);
                if topic == 0 {
                    return Next::Done(0);
                }
                let (w, h) = (t.var(1), t.var(2) as i32);
                let args = [topic, 0, BAR as u32, w, (h - BAR).max(0) as u32, 1];
                Next::call(address_of(cpu, "MoveWindow"), &args, 1)
            }
            _ => Next::Done(0),
        },
        K_SCROLL => match t.step {
            0 => {
                let at = t.scratch + S_INFO;
                scroll_info(cpu, at);
                let topic = t.var(1);
                Next::call(
                    address_of(cpu, "SetScrollInfo"),
                    &[topic, SB_VERT, at, 1],
                    1,
                )
            }
            1 if t.var(2) != 0 => {
                Next::call(address_of(cpu, "InvalidateRect"), &[t.var(1), 0, 1], 2)
            }
            _ => Next::Done(0),
        },
        K_POPUP => popup_step(cpu, t, value),
        K_CLOSE_POPUP => match t.step {
            0 if t.var(2) != 0 => Next::call(address_of(cpu, "ReleaseCapture"), &[], 1),
            0 | 1 => Next::call(address_of(cpu, "DestroyWindow"), &[t.var(1)], 2),
            _ => Next::Done(0),
        },
        K_QUIT => match t.step {
            0 => Next::call(address_of(cpu, "DestroyWindow"), &[t.var(1)], 1),
            _ => Next::Done(1),
        },
        // REVEAL_TIMER: the timer killed, the window shown with
        // `t.var(2)`, and in front.
        K_REVEAL => match t.step {
            0 => {
                let id = REVEAL_TIMER + t.var(2);
                Next::call(address_of(cpu, "KillTimer"), &[t.var(1), id], 1)
            }
            1 => Next::call(address_of(cpu, "ShowWindow"), &[t.var(1), t.var(2)], 2),
            2 => Next::call(address_of(cpu, "SetForegroundWindow"), &[t.var(1)], 3),
            _ => Next::Done(0),
        },
        K_FOCUS => match t.step {
            0 => Next::call(address_of(cpu, "SetFocus"), &[t.var(1)], 1),
            _ => Next::Done(0),
        },
        // Keep Help on Top: the window above the others, or back among
        // them, as `t.var(2)` says.
        K_ON_TOP => match t.step {
            0 => {
                let after = if t.var(2) != 0 {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let args = [t.var(1), after, 0, 0, 0, 0, flags];
                Next::call(address_of(cpu, "SetWindowPos"), &args, 1)
            }
            _ => Next::Done(0),
        },
        K_VERSION => match t.step {
            0 => {
                // The Version Information box, laid out as Windows 98
                // SE's, with the version its WinHelp gives, a line of our
                // own in place of the copyright, and the file's title.
                let (text, caption) = (t.scratch + S_TEXT, t.scratch);
                write_str(cpu, caption, "Version Information", 32);
                let about = format!(
                    "Windows Help\n4.10.1998\n\
                     Part of rust-dos, free software under the GNU GPL\n\n{}",
                    title(cpu)
                );
                write_str(cpu, text, &about, (SCRATCH - S_TEXT) as usize);
                let args = [t.var(1), text, caption, MB_OK | MB_ICONINFORMATION];
                Next::call(address_of(cpu, "MessageBoxA"), &args, 1)
            }
            _ => Next::Done(0),
        },
        _ => Next::Done(0),
    }
}

/// The viewer window's title: the file's, or "Windows Help".
fn title(cpu: &mut Cpu) -> String {
    match viewer(cpu) {
        Some(v) if !v.file.title.is_empty() => v.file.title.clone(),
        Some(_) => "Windows Help".to_string(),
        None => String::new(),
    }
}

fn write_str(cpu: &mut Cpu, at: u32, s: &str, max: usize) {
    let mut b = crate::dosstr::to_bytes(s);
    b.truncate(max - 1);
    b.push(0);
    cpu.bus.guest_write_bytes(at, &b);
}

/// Open the viewer: its window, the topic window, the buttons; then
/// show the topic. The window shows once the caller waits for its
/// messages (REVEAL_TIMER).
fn open_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let instance = DLL.base;
    let class = t.scratch;
    let text = t.scratch + S_TEXT;
    let create = address_of(cpu, "CreateWindowExA");
    match t.step {
        0 => {
            let title = title(cpu);
            write_str(cpu, class, FRAME_CLASS, 32);
            write_str(cpu, text, &title, 128);
            let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            let d = CW_USEDEFAULT;
            let bar = menu_bar(cpu);
            let args = [0, class, text, style, d, d, d, d, 0, bar, instance, 0];
            Next::call(create, &args, 1)
        }
        1 => {
            let Some(v) = viewer(cpu) else {
                return Next::Done(0);
            };
            if value == 0 {
                return Next::Done(0);
            }
            v.frame = value;
            write_str(cpu, class, TOPIC_CLASS, 32);
            let style = WS_CHILD | WS_VISIBLE | WS_VSCROLL;
            let args = [
                0, class, 0, style, 0, BAR as u32, 1, 1, value, ID_TOPIC, instance, 0,
            ];
            Next::call(create, &args, 2)
        }
        2..=5 => {
            let Some(v) = viewer(cpu) else {
                return Next::Done(0);
            };
            if t.step == 2 {
                v.topic = value;
            }
            let frame = v.frame;
            let i = (t.step - 2) as usize;
            write_str(cpu, class, "Button", 32);
            write_str(cpu, text, BUTTONS[i], 32);
            let x = 4 + i as i32 * (BUTTON_WIDTH + 2);
            let style = WS_CHILD | WS_VISIBLE;
            let (w, h) = (BUTTON_WIDTH as u32, BUTTON_HEIGHT as u32);
            let id = ID_CONTENTS + i as u32;
            let args = [
                0, class, text, style, x as u32, 3, w, h, frame, id, instance, 0,
            ];
            Next::call(create, &args, t.step + 1)
        }
        6 => {
            let Some(v) = viewer(cpu) else {
                return Next::Done(0);
            };
            let (frame, topic) = (v.frame, v.topic);
            let (w, h) = client(cpu, frame);
            let args = [topic, 0, BAR as u32, w as u32, (h - BAR).max(0) as u32, 0];
            Next::call(address_of(cpu, "MoveWindow"), &args, 7)
        }
        7 => {
            refresh(cpu);
            let at = t.scratch + S_INFO;
            scroll_info(cpu, at);
            let topic = viewer(cpu).map_or(0, |v| v.topic);
            Next::call(
                address_of(cpu, "SetScrollInfo"),
                &[topic, SB_VERT, at, 1],
                8,
            )
        }
        8 => {
            let frame = viewer(cpu).map_or(0, |v| v.frame);
            // SetTimer with no window would start a timer of the
            // thread's, which nothing kills.
            if frame == 0 {
                return Next::Done(1);
            }
            let args = [frame, REVEAL_TIMER + SW_SHOWNORMAL, REVEAL_DELAY, 0];
            Next::call(address_of(cpu, "SetTimer"), &args, 9)
        }
        _ => Next::Done(1),
    }
}

/// The viewer's menu bar: Windows 98 SE WinHelp's (4.10.1998) for a
/// Windows 3.1 file, as it shows METAL.HLP. Keep Help on Top starts at
/// Default, which is the window's place the file asks for, and the
/// viewer reads none: among the others, as Not On Top.
fn menu_bar(cpu: &mut Cpu) -> u32 {
    use crate::win32::user32::menu::BarItem::{Command, Popup, Separator};
    use crate::win32::user32::menu::{BarItem, MF_CHECKED, MF_GRAYED, build_bar};
    const FILE: [BarItem; 5] = [
        Command(ID_OPEN, "&Open...", MF_GRAYED),
        Separator,
        Command(ID_PRINT, "&Print Topic...", MF_GRAYED),
        Separator,
        Command(ID_EXIT, "E&xit", 0),
    ];
    const EDIT: [BarItem; 3] = [
        Command(ID_COPY, "&Copy\tCtrl+C", MF_GRAYED),
        Separator,
        Command(ID_ANNOTATE, "&Annotate...", MF_GRAYED),
    ];
    const BOOKMARK: [BarItem; 1] = [Command(ID_DEFINE, "&Define...", MF_GRAYED)];
    const ON_TOP: [BarItem; 3] = [
        Command(ID_ON_TOP_DEFAULT, "&Default", MF_CHECKED),
        Command(ID_ON_TOP, "&On Top", 0),
        Command(ID_NOT_ON_TOP, "&Not On Top", 0),
    ];
    const FONT: [BarItem; 3] = [
        Command(ID_FONT_SMALL, "&Small", MF_GRAYED),
        Command(ID_FONT_NORMAL, "&Normal", MF_GRAYED | MF_CHECKED),
        Command(ID_FONT_LARGE, "&Large", MF_GRAYED),
    ];
    const OPTIONS: [BarItem; 4] = [
        Popup("&Keep Help on Top", &ON_TOP),
        Command(ID_HISTORY, "Display &History Window...", MF_GRAYED),
        Popup("&Font", &FONT),
        Command(ID_SYSTEM_COLORS, "Use &System Colors", MF_GRAYED),
    ];
    const HELP: [BarItem; 1] = [Command(ID_VERSION, "&Version...", 0)];
    build_bar(
        cpu,
        &[
            ("&File", &FILE),
            ("&Edit", &EDIT),
            ("Book&mark", &BOOKMARK),
            ("&Options", &OPTIONS),
            ("&Help", &HELP),
        ],
    )
}

/// Show the topic chosen in the open viewer; `t.var(1)` is set when the
/// viewer itself goes there, so its window is left as it is, and
/// `t.var(2)` when the viewer has a file it didn't have, whose title its
/// window then takes. Otherwise the window comes to the front once the
/// caller waits for its messages (REVEAL_TIMER), or at once if another
/// thread made it.
fn show_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let Some(v) = viewer(cpu) else {
        return Next::Done(0);
    };
    let (frame, topic) = (v.frame, v.topic);
    match t.step {
        0 => {
            refresh(cpu);
            let at = t.scratch + S_INFO;
            scroll_info(cpu, at);
            Next::call(
                address_of(cpu, "SetScrollInfo"),
                &[topic, SB_VERT, at, 1],
                1,
            )
        }
        1 => Next::call(address_of(cpu, "InvalidateRect"), &[topic, 0, 1], 2),
        2 if t.var(1) == 0 => {
            let (iconic, tid) = user(cpu)
                .window(frame)
                .map_or((false, 0), |w| (w.style & 0x2000_0000 != 0, w.tid));
            let show = if iconic { SW_RESTORE } else { SW_SHOWNORMAL };
            // A window another thread made, such as WINHELP.EXE's, is
            // shown now: the caller may bring it to the front, and the
            // thread that made it may be refused that.
            if tid != current_tid(cpu) {
                return Next::call(address_of(cpu, "ShowWindow"), &[frame, show], 6);
            }
            let args = [frame, REVEAL_TIMER + show, REVEAL_DELAY, 0];
            Next::call(address_of(cpu, "SetTimer"), &args, 3)
        }
        2 => Next::call(address_of(cpu, "SetFocus"), &[topic], 5),
        3 if t.var(2) != 0 => {
            let text = t.scratch + S_TEXT;
            let title = title(cpu);
            write_str(cpu, text, &title, 128);
            Next::call(address_of(cpu, "SetWindowTextA"), &[frame, text], 5)
        }
        6 => Next::call(address_of(cpu, "SetForegroundWindow"), &[frame], 3),
        _ => Next::Done(1),
    }
}

/// Paint the topic window or the popup `t.var(1)`.
fn paint_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let hwnd = t.var(1);
    let ps = t.scratch + S_INFO;
    match t.step {
        0 => Next::call(address_of(cpu, "BeginPaint"), &[hwnd, ps], 1),
        1 => {
            if value != 0 {
                draw(cpu, hwnd, value);
            }
            Next::call(address_of(cpu, "EndPaint"), &[hwnd, ps], 2)
        }
        _ => Next::Done(0),
    }
}

/// Draw the topic, or the popup's, on `hdc`.
fn draw(cpu: &mut Cpu, hwnd: u32, hdc: u32) {
    let (w, h) = client(cpu, hwnd);
    paint::fill_color(cpu, hdc, Rect::new(0, 0, w, h), COLOR_WINDOW);
    let Some(v) = viewer(cpu) else {
        return;
    };
    // The layout is lent out for the drawing and put back after it.
    let popup = hwnd == v.popup;
    let (l, scroll) = if popup {
        (std::mem::take(&mut v.popup_layout), 0)
    } else {
        (std::mem::take(&mut v.layout), v.scroll)
    };
    let colors: Vec<u32> = v.file.fonts.iter().map(|f| f.color).collect();
    gdi32::dc::set_bk_mode(cpu, &[hdc, gdi32::dc::TRANSPARENT]);
    let first = font(cpu, 0);
    let old = gdi32::dc::select_object(cpu, &[hdc, first]).unwrap_or(0);
    for (i, r) in l.runs.iter().enumerate() {
        let y = r.y - scroll;
        if y + r.height < 0 || y > h {
            continue;
        }
        let link = r.link.and_then(|i| l.links.get(i));
        let marked = link.is_some_and(|k| k.marked);
        let color = if marked {
            GREEN
        } else {
            colors.get(r.font as usize).copied().unwrap_or(0)
        };
        let f = font(cpu, r.font);
        gdi32::dc::select_object(cpu, &[hdc, f]);
        gdi32::dc::set_text_color(cpu, &[hdc, color]);
        gdi32::font::draw_text(cpu, hdc, (r.x, y), 0, None, &r.text, None);
        if marked {
            // The underline goes on under the spaces up to the link's
            // next word on the line.
            let next = l.runs.get(i + 1);
            let goes_on = next.is_some_and(|n| n.link == r.link && n.x == r.x + r.width);
            let n = r.text.len() - layout::trailing_spaces(&r.text);
            let ink = if goes_on {
                r.width
            } else {
                gdi32::font::text_extent(cpu, hdc, &r.text[..n]).map_or(r.width, |e| e.0)
            };
            let dotted = link.is_some_and(|k| matches!(k.target, Target::Popup { .. }));
            underline(cpu, hdc, r.x, y + r.ascent + 1, ink, dotted);
        }
    }
    if old != 0 {
        gdi32::dc::select_object(cpu, &[hdc, old]);
    }
    for p in &l.pictures {
        let y = p.y - scroll;
        if y + p.height < 0 || y > h {
            continue;
        }
        let Some(pic) = picture(cpu, p.number) else {
            continue;
        };
        let args = [
            hdc,
            p.x as u32,
            y as u32,
            pic.width as u32,
            pic.height as u32,
            0,
            0,
            0,
            pic.height as u32,
            pic.bits,
            pic.at,
            0,
        ];
        gdi32::bitmap::set_di_bits_to_device(cpu, &args);
    }
    if let Some(v) = viewer(cpu) {
        if popup {
            v.popup_layout = l;
        } else {
            v.layout = l;
        }
    }
}

/// A link's underline, `width` long at (`x`, `y`): dotted for a popup.
fn underline(cpu: &mut Cpu, hdc: u32, x: i32, y: i32, width: i32, dotted: bool) {
    let Some(brush) = gdi32::create_solid_brush(cpu, &[GREEN]) else {
        return;
    };
    if dotted {
        for dx in (0..width).step_by(2) {
            paint::fill(cpu, hdc, Rect::sized(x + dx, y, 1, 1), brush);
        }
    } else {
        paint::fill(cpu, hdc, Rect::sized(x, y, width, 1), brush);
    }
    gdi32::delete_object(cpu, &[brush]);
}

/// Show the topic `t.var(1)` in a popup at the screen point (`t.var(2)`,
/// `t.var(3)`), and take the mouse so that the next click closes it.
fn popup_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        // A popup already open goes first.
        0 => match viewer(cpu).map(|v| std::mem::take(&mut v.popup)) {
            Some(old) if old != 0 => Next::call(address_of(cpu, "DestroyWindow"), &[old], 1),
            _ => {
                t.step = 1;
                popup_step(cpu, t, 0)
            }
        },
        1 => {
            let Some(v) = viewer(cpu) else {
                return Next::Done(0);
            };
            let (frame, topic) = (v.frame, v.topic);
            let l = lay_out(cpu, topic, t.var(1) as usize, POPUP_WIDTH);
            let w = (l.width + MARGIN).clamp(MARGIN * 2 + 8, POPUP_WIDTH) + 2;
            let h = l.height + 2;
            if let Some(v) = viewer(cpu) {
                v.popup_layout = l;
            }
            let screen = user(cpu).screen_rect(crate::win32::user32::DESKTOP);
            let x = (t.var(2) as i32 - w / 2).clamp(0, (screen.width() - w).max(0));
            let mut y = t.var(3) as i32 + 12;
            if y + h > screen.height() {
                y = (t.var(3) as i32 - 12 - h).max(0);
            }
            let class = t.scratch;
            write_str(cpu, class, POPUP_CLASS, 32);
            let style = WS_POPUP | WS_BORDER;
            let args = [
                WS_EX_TOPMOST,
                class,
                0,
                style,
                x as u32,
                y as u32,
                w as u32,
                h as u32,
                frame,
                0,
                DLL.base,
                0,
            ];
            Next::call(address_of(cpu, "CreateWindowExA"), &args, 2)
        }
        2 => {
            if value == 0 {
                return Next::Done(0);
            }
            if let Some(v) = viewer(cpu) {
                v.popup = value;
            }
            t.set(4, value);
            Next::call(address_of(cpu, "ShowWindow"), &[value, SW_SHOWNA], 3)
        }
        3 => Next::call(address_of(cpu, "SetCapture"), &[t.var(4)], 4),
        _ => Next::Done(1),
    }
}

/// Close the popup, if one is open.
fn close_popup(cpu: &mut Cpu) -> Option<u32> {
    let v = viewer(cpu)?;
    let popup = std::mem::take(&mut v.popup);
    if popup == 0 {
        return Some(0);
    }
    // When another window took the mouse, it keeps it.
    let held = (user(cpu).input.capture == popup) as u32;
    task::start(cpu, task::WINHELP, vec![K_CLOSE_POPUP, popup, held], 0)
}

/// Scroll the topic to `pos`.
fn scroll_to(cpu: &mut Cpu, pos: i32) -> Option<u32> {
    let v = viewer(cpu)?;
    let topic = v.topic;
    let (_, h) = client(cpu, topic);
    let v = viewer(cpu)?;
    let pos = pos.clamp(0, (v.layout.height - h).max(0));
    if pos == v.scroll {
        return Some(0);
    }
    v.scroll = pos;
    task::start(cpu, task::WINHELP, vec![K_SCROLL, topic, 1], SCRATCH)
}

/// The viewer window's procedure.
pub fn frame_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    let ours = viewer(cpu).is_some_and(|v| v.frame == hwnd);
    match msg {
        WM_SIZE if ours => {
            let (w, h) = (lp & 0xFFFF, lp >> 16);
            task::start(cpu, task::WINHELP, vec![K_SIZE, w, h], 0)
        }
        // Also for the empty window a loaded state leaves, which would
        // otherwise stay hidden if the state was saved before it showed.
        WM_TIMER if wp == REVEAL_TIMER + SW_SHOWNORMAL || wp == REVEAL_TIMER + SW_RESTORE => {
            let show = wp - REVEAL_TIMER;
            task::start(cpu, task::WINHELP, vec![K_REVEAL, hwnd, show], 0)
        }
        WM_SETFOCUS if ours => {
            let topic = viewer(cpu).map_or(0, |v| v.topic);
            task::start(cpu, task::WINHELP, vec![K_FOCUS, topic], 0)
        }
        WM_COMMAND if ours => {
            match wp & 0xFFFF {
                ID_EXIT => return task::start(cpu, task::WINHELP, vec![K_QUIT, hwnd], 0),
                id @ ID_ON_TOP_DEFAULT..=ID_NOT_ON_TOP => {
                    use crate::win32::user32::menu::{MF_CHECKED, check_menu_item, get_menu};
                    // The choice checked; Default is Not On Top, as the
                    // menu bar says.
                    let bar = get_menu(cpu, &[hwnd]).unwrap_or(0);
                    for choice in ID_ON_TOP_DEFAULT..=ID_NOT_ON_TOP {
                        let check = if choice == id { MF_CHECKED } else { 0 };
                        check_menu_item(cpu, &[bar, choice, check]);
                    }
                    let on = u32::from(id == ID_ON_TOP);
                    return task::start(cpu, task::WINHELP, vec![K_ON_TOP, hwnd, on], 0);
                }
                ID_VERSION => {
                    return task::start(cpu, task::WINHELP, vec![K_VERSION, hwnd], SCRATCH);
                }
                _ => {}
            }
            let v = viewer(cpu)?;
            let page = match wp & 0xFFFF {
                ID_CONTENTS => Some(v.contents.unwrap_or_else(|| v.file.contents())),
                ID_BACK => {
                    if let Some(p) = v.history.pop() {
                        v.page = p;
                        v.scroll = 0;
                        v.width = -1;
                        return task::start(cpu, task::WINHELP, vec![K_SHOW, 1], SCRATCH);
                    }
                    None
                }
                ID_PREVIOUS => v.file.pages[v.page]
                    .browse_back
                    .and_then(|o| v.file.page_by_offset(o)),
                ID_NEXT => v.file.pages[v.page]
                    .browse_next
                    .and_then(|o| v.file.page_by_offset(o)),
                _ => None,
            };
            // The topic window keeps the focus, for the keys that scroll
            // it: a click leaves it on the button.
            let topic = v.topic;
            match page {
                Some(p) => go(cpu, p),
                None => task::start(cpu, task::WINHELP, vec![K_FOCUS, topic], 0),
            }
        }
        WM_DESTROY => {
            // WINHELP.EXE's viewer ends the program, also as an empty
            // window after a state is loaded, which isn't `ours`.
            program::closed(cpu);
            if !ours {
                return defwnd::def_window_proc(cpu, args);
            }
            if let Some(v) = user(cpu).help.viewer.take() {
                free(cpu, v);
            }
            Some(0)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// The topic window's procedure, and the popup's.
pub fn topic_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    let Some(v) = viewer(cpu) else {
        return defwnd::def_window_proc(cpu, args);
    };
    let popup = v.popup == hwnd;
    let topic = v.topic == hwnd;
    if !popup && !topic {
        return defwnd::def_window_proc(cpu, args);
    }
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = (lp >> 16) as i16 as i32;
    match msg {
        WM_CREATE => Some(0),
        WM_ERASEBKGND => Some(1),
        WM_PAINT => task::start(cpu, task::WINHELP, vec![K_PAINT, hwnd], SCRATCH),
        WM_SIZE if topic => {
            refresh(cpu);
            task::start(cpu, task::WINHELP, vec![K_SCROLL, hwnd, 1], SCRATCH)
        }
        WM_MOUSEACTIVATE if popup => Some(MA_NOACTIVATE),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_KEYDOWN if popup => close_popup(cpu),
        WM_CAPTURECHANGED if popup => close_popup(cpu),
        WM_VSCROLL => {
            let (_, h) = client(cpu, hwnd);
            let v = viewer(cpu)?;
            let line = 16;
            let pos = match wp & 0xFFFF {
                0 => v.scroll - line,
                1 => v.scroll + line,
                2 => v.scroll - h.max(line),
                3 => v.scroll + h.max(line),
                4 | 5 => (wp >> 16) as i32,
                6 => 0,
                7 => v.layout.height,
                _ => v.scroll,
            };
            scroll_to(cpu, pos)
        }
        WM_MOUSEWHEEL => {
            let delta = (wp >> 16) as i16 as i32;
            let pos = v.scroll - delta / 120 * 48;
            scroll_to(cpu, pos)
        }
        // The popup doesn't get the focus: a key goes to the topic window,
        // and closes the popup.
        WM_KEYDOWN if v.popup != 0 => close_popup(cpu),
        WM_KEYDOWN => {
            let (_, h) = client(cpu, hwnd);
            let v = viewer(cpu)?;
            let pos = match wp {
                VK_UP => v.scroll - 16,
                VK_DOWN => v.scroll + 16,
                VK_PRIOR => v.scroll - h,
                VK_NEXT => v.scroll + h,
                VK_HOME => 0,
                VK_END => v.layout.height,
                VK_BACK => {
                    let frame = v.frame;
                    return frame_proc(cpu, &[frame, WM_COMMAND, ID_BACK, 0]);
                }
                _ => return defwnd::def_window_proc(cpu, args),
            };
            scroll_to(cpu, pos)
        }
        // The hand over a link; elsewhere the class's arrow. The popup's
        // links aren't followed, and while it is open the mouse is its
        // own.
        WM_SETCURSOR if topic => {
            if lp & 0xFFFF == HTCLIENT {
                let at = user(cpu).input.cursor;
                let origin = user(cpu).screen_client(hwnd);
                let v = viewer(cpu)?;
                if v.layout
                    .link_at(at.0 - origin.left, at.1 - origin.top + v.scroll)
                    .is_some()
                {
                    let hand = crate::win32::user32::resource::system_cursor(cpu, IDC_HAND);
                    crate::win32::user32::input::set_cursor(cpu, &[hand]);
                    return Some(1);
                }
            }
            defwnd::def_window_proc(cpu, args)
        }
        WM_LBUTTONDOWN => {
            let Some(i) = v.layout.link_at(x, y + v.scroll) else {
                return Some(0);
            };
            let link = v.layout.links[i].clone();
            match link.target {
                Target::Jump { file: None, hash } => match v.file.page_by_hash(hash) {
                    Some(p) => go(cpu, p),
                    None => Some(0),
                },
                Target::Popup { file: None, hash } => {
                    let Some(p) = v.file.page_by_hash(hash) else {
                        return Some(0);
                    };
                    let origin = user(cpu).screen_client(hwnd);
                    let (sx, sy) = (origin.left + x, origin.top + y);
                    let vars = vec![K_POPUP, p as u32, sx as u32, sy as u32];
                    task::start(cpu, task::WINHELP, vars, SCRATCH)
                }
                // Jumps to other files and macros aren't followed.
                _ => Some(0),
            }
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::user32::menu::{self, MF_BYCOMMAND, MF_CHECKED, MF_GRAYED};

    /// A font of the file without a size is as high as GDI's default, not
    /// one pixel: the links in the Atari 2600 Action Pack's help are 15
    /// pixels high on Windows 98 SE (fixtures/probe-winhelp-font-size).
    #[test]
    fn a_font_without_a_size_has_gdis_default_height() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::win32::user32::init(&mut cpu);
        let hdc = gdi32::dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        let mut height = |half_points: u8| {
            let log = gdi32::font::logfont(font_height(half_points), 0, 400, 0, 0x20, "Arial");
            let font = gdi32::Font { log };
            let font = gdi32::add(&mut cpu, gdi32::Kind::Font { font });
            gdi32::dc::select_object(&mut cpu, &[hdc, font]);
            let mut r = Rect::default();
            let flags = text::DT_SINGLELINE | text::DT_CALCRECT;
            text::draw_text_bytes(&mut cpu, hdc, b"Keys", &mut r, flags)
        };
        assert!(height(0) >= 15 && height(0) < 20, "{}", height(0));
        // 14 points: 18.7 pixels.
        assert_eq!(font_height(28), -19);
    }

    /// Windows 98 SE's WinHelp shows File, Edit, Bookmark, Options and
    /// Help over a Windows 3.1 help file's buttons, with these items,
    /// Keep Help on Top and Font submenus of Options. The commands the
    /// viewer carries out are enabled, the others grayed.
    #[test]
    fn the_viewer_has_windows_98s_menu_bar() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::win32::user32::init(&mut cpu);
        let bar = menu_bar(&mut cpu);
        let count = |cpu: &mut Cpu, h| menu::get_menu_item_count(cpu, &[h]).unwrap();
        assert_eq!(count(&mut cpu, bar), 5);
        let subs: Vec<u32> = (0..5)
            .map(|i| menu::get_sub_menu(&mut cpu, &[bar, i]).unwrap())
            .collect();
        let sizes: Vec<u32> = subs.iter().map(|&s| count(&mut cpu, s)).collect();
        assert_eq!(sizes, [5, 3, 1, 4, 1]);
        let on_top = menu::get_sub_menu(&mut cpu, &[subs[3], 0]).unwrap();
        let font = menu::get_sub_menu(&mut cpu, &[subs[3], 2]).unwrap();
        assert_eq!((count(&mut cpu, on_top), count(&mut cpu, font)), (3, 3));
        let state = |cpu: &mut Cpu, id| menu::get_menu_state(cpu, &[bar, id, MF_BYCOMMAND]);
        for id in [ID_EXIT, ID_ON_TOP, ID_NOT_ON_TOP, ID_VERSION] {
            assert_eq!(state(&mut cpu, id), Some(0), "{id} is enabled");
        }
        assert_eq!(state(&mut cpu, ID_ON_TOP_DEFAULT), Some(MF_CHECKED));
        assert_eq!(
            state(&mut cpu, ID_FONT_NORMAL),
            Some(MF_GRAYED | MF_CHECKED)
        );
        let grayed = [
            ID_OPEN,
            ID_PRINT,
            ID_COPY,
            ID_ANNOTATE,
            ID_DEFINE,
            ID_HISTORY,
            ID_FONT_SMALL,
            ID_FONT_LARGE,
            ID_SYSTEM_COLORS,
        ];
        for id in grayed {
            assert_eq!(state(&mut cpu, id), Some(MF_GRAYED), "{id} is grayed");
        }
    }

    /// A program with a class of its own called MS_WINHELP, as the real
    /// WINHLP32.EXE has, isn't the built-in viewer: taken for it, none of
    /// its accelerators would work.
    #[test]
    fn a_programs_own_ms_winhelp_class_isnt_the_viewers() {
        use crate::win32::user32::class::{self, Class};
        use crate::win32::user32::window::Window;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::win32::user32::init(&mut cpu);
        let state = user(&mut cpu);
        let system = class::find_system(state, FRAME_CLASS).unwrap();
        state.classes.push(Some(Class {
            name: FRAME_CLASS.to_string(),
            pid: 1,
            ..Class::default()
        }));
        let own = state.classes.len() as u32 - 1;
        let mut open = |class: u32, owner: u32| {
            let window = Window {
                class,
                owner,
                ..Window::default()
            };
            state.new_window(window).unwrap()
        };
        let (viewer, program) = (open(system, 0), open(own, 0));
        // A window of the program's that has the viewer for its owner.
        let owned = open(own, viewer);
        assert!(is_viewer_window(state, viewer) && is_viewer_frame(state, viewer));
        assert!(!is_viewer_window(state, program) && !is_viewer_frame(state, program));
        assert!(is_viewer_window(state, owned) && !is_viewer_frame(state, owned));
    }
}
