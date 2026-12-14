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

fn make_view(cpu: &mut Cpu, folder: u32) -> Option<u32> {
    // new_system skips CreateWindow's class loading. The installer
    // needn't import the DLL that supplies ListViewWndProc itself.
    crate::win32::loader::map_builtin_named(cpu, "COMCTL32.DLL")?;
    let w = user(cpu).window(folder)?;
    let (tid, pid) = (w.tid, w.pid);
    let rect = Rect::sized(0, 0, w.client.width(), w.client.height());
    let proc = super::progman::proc_address(cpu);
    let mut parent = folder;
    // The host gives the list the whole client area. The shell's
    // optional Web View decoration isn't implemented.
    for (name, style) in [(VIEW, 0x56010000), (HOST, 0x50000000), (LIST, 0x56000240)] {
        let wnd_proc = if name == LIST {
            comctl32::address_of("ListViewWndProc")
        } else {
            proc
        };
        let hwnd = window::new_system(
            user(cpu),
            name,
            wnd_proc,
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
    let w = user(cpu).window_mut(folder)?;
    w.proc = proc;
    w.style |= window::WS_CLIPCHILDREN;
    Some(parent)
}

pub(super) fn opened(cpu: &mut Cpu, folder: u32) {
    if list_of(cpu, folder)
        .or_else(|| make_view(cpu, folder))
        .is_some()
    {
        // Leave the contents to the message pump. A DDE reply can
        // arrive while the control still shows the previous count.
        message::post_window_notification(cpu, folder, UPDATE_ITEMS, 0, 0);
    }
}

fn lookup(cpu: &Cpu, dir: &str) -> Option<u32> {
    ddeml::folder_window(cpu, &crate::dosstr::to_bytes(dir.rsplit('\\').next()?))
}

pub(crate) fn changed(cpu: &mut Cpu, dir: &str) {
    if let Some(folder) = lookup(cpu, dir)
        && list_of(cpu, folder).is_some()
    {
        message::post_window_notification(cpu, folder, UPDATE_ITEMS, 0, 0);
    }
}

pub(crate) fn deleted(cpu: &mut Cpu, dir: &str) {
    if let Some(folder) = lookup(cpu, dir)
        && list_of(cpu, folder).is_some()
    {
        message::post_window_notification(cpu, folder, CHECK_DELETED, 0, 0);
    }
}

fn refresh(cpu: &mut Cpu, folder: u32, list: u32) {
    let Some(w) = user(cpu).window(folder) else {
        return;
    };
    let name = crate::dosstr::from_bytes(&w.text);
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
    match msg {
        UPDATE_ITEMS => {
            if let Some(list) = list_of(cpu, hwnd) {
                refresh(cpu, hwnd, list);
            }
            return Some(0);
        }
        CHECK_DELETED => {
            if list_of(cpu, hwnd).is_some()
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
                let call = address_of(cpu, "MoveWindow");
                return defwnd::call_each(
                    cpu,
                    0,
                    &[(call, vec![child, 0, 0, lp & 0xFFFF, lp >> 16, 1])],
                );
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
