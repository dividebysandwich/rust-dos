//! Program Manager's group windows. On Windows 98 SE a visible list
//! view inside the folder follows DDE changes, and activating an item
//! opens its shortcut (fixtures/probe-progman-items). Use COMCTL32's
//! list view for drawing, hit testing and selection. Its parent owns
//! the image list, shared from the control's point of view.

use super::{Window, address_of, class, ddeml, defwnd, message, resource, user, window};
use crate::cpu::Cpu;
use crate::win32::comctl32::{self, imagelist, listview};
use crate::win32::gdi32::Rect;
use crate::win32::shell32::progman;

// DeleteGroup returns before the client dispatches this message.
// A later CreateGroup may already have reused the same window.
const CHECK_DELETED: u32 = message::WM_APP + 1;
const UPDATE_ITEMS: u32 = message::WM_APP + 2;
const VIEW: &str = "SHELLDLL_DefView";
const HOST: &str = "ATL Shell Embedding";
const LIST: &str = "SysListView32";

fn child(cpu: &mut Cpu, parent: u32, name: &str) -> Option<u32> {
    let state = user(cpu);
    state
        .window(parent)?
        .children
        .iter()
        .copied()
        .find(|&hwnd| class::is_class(state, hwnd, name))
}

fn list_of(cpu: &mut Cpu, folder: u32) -> Option<u32> {
    let view = child(cpu, folder, VIEW)?;
    let host = child(cpu, view, HOST)?;
    child(cpu, host, LIST)
}

pub(crate) fn is_host(cpu: &Cpu, hwnd: u32) -> bool {
    let state = &cpu.bus.win32.user;
    state.window(hwnd).is_some_and(|w| {
        w.proc == super::progman::proc_address(cpu) && class::is_class(state, hwnd, HOST)
    })
}

/// The Win98 SE Web View switches from the top strip to the side
/// panel at 400 pixels inside its border. The panel takes 30% of
/// that width, including on a short view (order-win98se-86box.txt).
fn bounds(name: &str, width: i32, height: i32) -> Rect {
    let (left, top, right, bottom) = match name {
        VIEW => (0, 95, 0, 20),
        HOST => {
            let side = ((width - 4) * 3 + 5) / 10;
            if width - 4 < 400 {
                (2, 34, 2, 2)
            } else {
                (2 + side, 2, 2, 2)
            }
        }
        _ => (0, 0, 0, 0),
    };
    Rect::sized(
        left,
        top,
        (width - left - right).max(0),
        (height - top - bottom).max(0),
    )
}

#[test]
fn web_view_uses_its_width_and_rounds_the_panel_to_the_nearest_pixel() {
    for (width, height, x, y) in [
        (403, 319, 2, 34),
        (404, 319, 122, 2),
        (407, 319, 123, 2),
        (504, 78, 152, 2),
        (222, 319, 2, 34),
    ] {
        let r = bounds(HOST, width, height);
        assert_eq!((r.left, r.top), (x, y));
    }
}

fn make_view(cpu: &mut Cpu, folder: u32) -> Option<u32> {
    let w = user(cpu).window(folder)?;
    let (tid, pid) = (w.tid, w.pid);
    let mut area = w.client;
    let proc = super::progman::proc_address(cpu);
    let mut parent = folder;
    for (name, style) in [(VIEW, 0x56010000), (HOST, 0x50000000), (LIST, 0x56000240)] {
        let rect = bounds(name, area.width(), area.height());
        area = rect;
        // Explorer owns these controls. Dispatch the list through
        // USER so it does not pin COMCTL32 in the DDE client.
        let hwnd = window::new_system(
            user(cpu),
            name,
            proc,
            Window {
                parent,
                tid,
                pid,
                rect,
                client: rect,
                style,
                ..Window::default()
            },
        );
        if hwnd == 0 {
            return None;
        }
        if name == LIST {
            listview::init_system(cpu, hwnd, parent, style, 0);
        }
        parent = hwnd;
    }
    Some(parent)
}

pub(super) fn opened(cpu: &mut Cpu, folder: u32) {
    let proc = super::progman::proc_address(cpu);
    if let Some(w) = user(cpu).window_mut(folder) {
        w.proc = proc;
        w.style |= window::WS_CLIPCHILDREN;
        // A DDE reply can arrive before Explorer has made the list.
        message::post_window_notification(cpu, folder, UPDATE_ITEMS, 0, 0);
    }
}

fn lookup(cpu: &Cpu, dir: &str) -> Option<u32> {
    ddeml::folder_window(cpu, &crate::dosstr::to_bytes(dir.rsplit('\\').next()?))
}

pub(crate) enum Change<'a> {
    Added(&'a str),
    Removed(&'a str),
    Updated,
}

pub(crate) fn changed(cpu: &mut Cpu, dir: &str, change: Change<'_>) {
    if let Some(folder) = lookup(cpu, dir)
        && let Some(list) = list_of(cpu, folder)
        && let Some(lv) = comctl32::state(cpu).listview.lists.get_mut(&list)
    {
        // A second AddItem for a pending link updates it in place.
        // Deleting and re-adding it gives it a new place at the end.
        match change {
            Change::Added(title) => lv.pending_links.push(crate::dosstr::to_bytes(title)),
            Change::Removed(title) => {
                let title = crate::dosstr::to_bytes(title);
                lv.pending_links.retain(|t| !t.eq_ignore_ascii_case(&title));
            }
            Change::Updated => {}
        }
        message::post_window_notification(cpu, folder, UPDATE_ITEMS, 0, 0);
    }
}

pub(crate) fn deleted(cpu: &mut Cpu, dir: &str) {
    if let Some(folder) = lookup(cpu, dir) {
        message::post_window_notification(cpu, folder, CHECK_DELETED, 0, 0);
    }
}

/// Explorer updates its list even while the DDE client sleeps. Give
/// pending updates a turn when the client blocks without pumping.
/// Only service our own folder work, never dispatch client messages.
pub(crate) fn before_wait(cpu: &mut Cpu) {
    let tid = super::current_tid(cpu);
    let state = &cpu.bus.win32.user;
    let Some(queue) = state.queue(tid) else {
        return;
    };
    let mut pending = Vec::new();
    for msg in &queue.posted {
        if msg.message == UPDATE_ITEMS
            && state.window(msg.hwnd).is_some_and(|w| {
                w.proc == super::progman::proc_address(cpu)
                    && class::is_class(state, msg.hwnd, ddeml::FOLDER_CLASS)
            })
            && !pending.contains(&msg.hwnd)
        {
            pending.push(msg.hwnd);
        }
    }
    if !pending.is_empty() {
        user(cpu)
            .queue_mut(tid)
            .posted
            .retain(|msg| msg.message != UPDATE_ITEMS || !pending.contains(&msg.hwnd));
        for folder in pending {
            refresh(cpu, folder);
        }
    }
}

fn refresh(cpu: &mut Cpu, folder: u32) {
    let Some(w) = user(cpu).window(folder) else {
        return;
    };
    let name = crate::dosstr::from_bytes(&w.text);
    if !progman::exists(cpu, &name) {
        return;
    }
    let Some(list) = list_of(cpu, folder).or_else(|| make_view(cpu, folder)) else {
        return;
    };
    let links = progman::items(cpu, &name);
    let images = imagelist::create(cpu, 32, 32, 0x21, links.len() as i32, 4);
    let mut items = Vec::new();
    for (text, icon) in links {
        let hicon = icon.unwrap_or_else(|| resource::load_shared(cpu, 0, 32512, true).unwrap_or(0));
        let image = imagelist::replace_icon(cpu, images, -1, hicon);
        if icon.is_some() {
            resource::destroy_icon(cpu, &[hicon]);
        }
        items.push(listview::Item {
            id: items.len() as u32 + 1,
            text: Some(text),
            image,
            ..listview::Item::default()
        });
    }
    listview::set_shell_items(cpu, list, images, items);
}

pub(super) fn wnd_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, msg, lp) = (args[0], args[1], args[3]);
    if class::is_class(user(cpu), hwnd, LIST) {
        return listview::proc_(cpu, args);
    }
    match msg {
        UPDATE_ITEMS if class::is_class(user(cpu), hwnd, ddeml::FOLDER_CLASS) => {
            refresh(cpu, hwnd);
            return Some(0);
        }
        CHECK_DELETED => {
            if class::is_class(user(cpu), hwnd, ddeml::FOLDER_CLASS)
                && let Some(w) = user(cpu).window(hwnd)
            {
                let name = crate::dosstr::from_bytes(&w.text);
                if !progman::exists(cpu, &name) {
                    return defwnd::def_window_proc(cpu, &[hwnd, message::WM_CLOSE, 0, 0]);
                }
            }
            return Some(0);
        }
        message::WM_SIZE => {
            let name = if class::is_class(user(cpu), hwnd, ddeml::FOLDER_CLASS) {
                VIEW
            } else if class::is_class(user(cpu), hwnd, VIEW) {
                HOST
            } else {
                LIST
            };
            if let Some(child) = child(cpu, hwnd, name) {
                let r = bounds(name, (lp & 0xFFFF) as i32, (lp >> 16) as i32);
                let call = address_of(cpu, "MoveWindow");
                let args = vec![
                    child,
                    r.left as u32,
                    r.top as u32,
                    r.width() as u32,
                    r.height() as u32,
                    1,
                ];
                return defwnd::call_each(cpu, 0, &[(call, args)]);
            }
        }
        message::WM_NOTIFY if lp != 0 && cpu.bus.guest_probe(lp, 12, false) => {
            let list = cpu.bus.guest_read_32(lp);
            let code = cpu.bus.guest_read_32(lp + 8);
            // Enter sends only a header. A double-click reports the
            // actual item hit. Each is followed by LVN_ITEMACTIVATE,
            // which must not open the item a second time.
            if matches!(code, listview::NM_DBLCLK | listview::NM_RETURN)
                && child(cpu, hwnd, LIST) == Some(list)
            {
                let folder = user(cpu).top_level(hwnd);
                let Some(w) = user(cpu).window(folder) else {
                    return Some(0);
                };
                let name = crate::dosstr::from_bytes(&w.text);
                let hit = if code == listview::NM_DBLCLK {
                    if !cpu.bus.guest_probe(lp, 16, false) {
                        return Some(0);
                    }
                    Some(cpu.bus.guest_read_32(lp + 12) as i32)
                } else {
                    None
                };
                if let Some(lv) = comctl32::state(cpu).listview.lists.get(&list) {
                    let item = hit.unwrap_or(lv.focused);
                    if item < 0 || item >= lv.items.len() as i32 {
                        return Some(0);
                    }
                    let text = lv.text_of(item, 0);
                    progman::activate(cpu, &name, &text);
                }
            }
        }
        message::WM_DESTROY => {
            if let Some(list) = child(cpu, hwnd, LIST)
                && let Some(lv) = comctl32::state(cpu).listview.lists.get_mut(&list)
            {
                let images = std::mem::take(&mut lv.himl_normal);
                imagelist::destroy(cpu, images);
            }
        }
        _ => {}
    }
    defwnd::def_window_proc(cpu, args)
}
